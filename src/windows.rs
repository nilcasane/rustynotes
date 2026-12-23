//! Native window services. The subclass only queues work, never re-enters GPUI.
use crate::config::{self, Launch, Request};
use async_channel::Sender;
use std::{
    ffi::OsStr,
    io,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{
        DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Registry::*, Threading::*,
    },
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
const TRAY: u32 = WM_APP + 213;
const COPY: usize = 0x48594e31;
static EVENTS: OnceLock<Sender<Launch>> = OnceLock::new();
static RESTART: OnceLock<u32> = OnceLock::new();
pub fn message(text: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide("RustyNotes").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

pub struct Instance(HANDLE, Vec<u16>);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct Lookup {
    key: *const u16,
    window: HWND,
}
unsafe extern "system" fn find(hwnd: HWND, param: LPARAM) -> i32 {
    // EnumWindows calls synchronously while the stack-allocated Lookup lives.
    unsafe {
        let ctx = &mut *(param as *mut Lookup);
        if !GetPropW(hwnd, ctx.key).is_null() {
            ctx.window = hwnd;
            return 0;
        }
    }
    1
}
pub fn acquire(home: &Path, args: &[String]) -> Result<Option<Instance>, String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    home.to_string_lossy().to_lowercase().hash(&mut hash);
    let id = format!("{}-{:016x}", config::profile_name(home), hash.finish());
    unsafe {
        let guard = CreateMutexW(null(), 0, wide(format!("Local\\{id}")).as_ptr());
        if guard.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        let existing = GetLastError() == ERROR_ALREADY_EXISTS;
        let instance = Instance(guard, wide(id));
        if !existing {
            return Ok(Some(instance));
        }
        let mut ctx = Lookup {
            key: instance.1.as_ptr(),
            window: null_mut(),
        };
        // Only a concurrent second launch may need to wait for the first HWND.
        for _ in 0..100 {
            EnumWindows(Some(find), (&mut ctx as *mut Lookup) as isize);
            if !ctx.window.is_null() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30))
        }
        if ctx.window.is_null() {
            return Err("The running instance is still starting".into());
        }
        let mut pid = 0;
        GetWindowThreadProcessId(ctx.window, &mut pid);
        AllowSetForegroundWindow(pid);
        let mut bytes = toml::to_string(&Wire {
            args: args.to_vec(),
        })
        .map_err(|e| e.to_string())?
        .into_bytes();
        let data = COPYDATASTRUCT {
            dwData: COPY,
            cbData: bytes.len() as u32,
            lpData: bytes.as_mut_ptr().cast(),
        };
        let mut response = 0;
        if SendMessageTimeoutW(
            ctx.window,
            WM_COPYDATA,
            0,
            (&data as *const COPYDATASTRUCT) as isize,
            SMTO_ABORTIFHUNG,
            3000,
            &mut response,
        ) == 0
            || response != 1
        {
            return Err("The running instance could not accept this command".into());
        }
        Ok(None)
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Wire {
    args: Vec<String>,
}
fn dispatch(request: Request) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(Launch {
            request,
            ..Default::default()
        });
    }
}
fn notification(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: TRAY,
        ..Default::default()
    };
    let tip = wide("RustyNotes");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    data.hIcon = unsafe { LoadIconW(GetModuleHandleW(null()), 1usize as _) };
    if data.hIcon.is_null() {
        data.hIcon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
    }
    data
}
fn menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (i, label) in [
            "Show RustyNotes",
            "New note",
            "Search notes",
            "Settings",
            "Quit",
        ]
        .iter()
        .enumerate()
        {
            AppendMenuW(menu, MF_STRING, i + 1, wide(label).as_ptr());
        }
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match choice {
            1 => dispatch(Request::Show),
            2 => dispatch(Request::Create(String::new())),
            3 => dispatch(Request::Search(String::new())),
            4 => dispatch(Request::Preferences),
            5 => dispatch(Request::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_HOTKEY if wp == 1 => dispatch(Request::Toggle),
        WM_COPYDATA if lp != 0 => {
            // Windows marshals the buffer for the duration of this synchronous message.
            let data = unsafe { &*(lp as *const COPYDATASTRUCT) };
            if data.dwData == COPY && !data.lpData.is_null() && data.cbData <= 262144 {
                let b = unsafe {
                    std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize)
                };
                if let Ok(s) = std::str::from_utf8(b)
                    && let Ok(wire) = toml::from_str::<Wire>(s)
                    && let Ok(l) = config::parse(wire.args)
                    && let Some(tx) = EVENTS.get()
                {
                    return tx.try_send(l).is_ok() as isize;
                }
            }
        }
        TRAY => match lp as u32 {
            WM_LBUTTONUP => dispatch(Request::Toggle),
            WM_RBUTTONUP => menu(hwnd),
            _ => {}
        },
        m if Some(&m) == RESTART.get() && m != 0 => unsafe {
            Shell_NotifyIconW(NIM_ADD, &notification(hwnd));
        },
        _ => return unsafe { DefSubclassProc(hwnd, msg, wp, lp) },
    }
    0
}

fn hotkey(spec: &str) -> Option<(u32, u32)> {
    let mut mods = MOD_NOREPEAT;
    let mut key = None;
    for part in spec.split('+') {
        match part.trim().to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "SHIFT" => mods |= MOD_SHIFT,
            "ALT" => mods |= MOD_ALT,
            "WIN" => mods |= MOD_WIN,
            s if key.is_none() => {
                key = Some(match s {
                    "SPACE" => VK_SPACE as u32,
                    _ if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                        s.as_bytes()[0] as u32
                    }
                    _ => {
                        VK_F1 as u32
                            + s.strip_prefix('F')?
                                .parse::<u32>()
                                .ok()
                                .filter(|n| (1..=24).contains(n))?
                            - 1
                    }
                })
            }
            _ => return None,
        }
    }
    if mods == MOD_NOREPEAT {
        return None;
    }
    Some((mods, key?))
}

pub struct Native {
    pub hwnd: HWND,
    instance: Instance,
}
impl Native {
    pub fn install(
        hwnd: HWND,
        instance: Instance,
        tx: Sender<Launch>,
        spec: &str,
    ) -> Result<(Self, Option<String>), String> {
        let _ = EVENTS.set(tx);
        let mut error = None;
        unsafe {
            let _ = RESTART.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            if SetWindowSubclass(hwnd, Some(subclass), 1, 0) == 0
                || SetPropW(hwnd, instance.1.as_ptr(), std::ptr::dangling_mut()) == 0
            {
                return Err(io::Error::last_os_error().to_string());
            }
            let data = notification(hwnd);
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, data.hIcon as isize);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, data.hIcon as isize);
            if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
                error = Some("Tray unavailable. Run RustyNotes again to show it.".into());
            }
            if !spec.is_empty()
                && !hotkey(spec).is_some_and(|(m, k)| RegisterHotKey(hwnd, 1, m, k) != 0)
            {
                error = Some(format!("Hotkey {spec} unavailable. Edit settings.toml."))
            }
        }
        Ok((Self { hwnd, instance }, error))
    }
    pub fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 && IsIconic(self.hwnd) == 0 }
    }
    pub fn show(&self, show: bool) {
        unsafe {
            ShowWindow(
                self.hwnd,
                if !show {
                    SW_HIDE
                } else if IsIconic(self.hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            if show {
                // STARTF_USESHOWWINDOW may override the first ShowWindow call
                // when a launcher starts the resident process hidden.
                if IsWindowVisible(self.hwnd) == 0 {
                    ShowWindow(self.hwnd, SW_SHOW);
                }
                SetForegroundWindow(self.hwnd);
            }
        }
    }
    pub fn pin(&self, pin: bool) -> bool {
        unsafe {
            SetWindowPos(
                self.hwnd,
                if pin { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            ) != 0
        }
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &notification(self.hwnd));
            RemovePropW(self.hwnd, self.instance.1.as_ptr());
            UnregisterHotKey(self.hwnd, 1);
            RemoveWindowSubclass(self.hwnd, Some(subclass), 1);
        }
    }
}

pub fn watch_owner(pid: u32) {
    std::thread::spawn(move || unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            if WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
                dispatch(Request::Quit)
            }
            CloseHandle(h);
        }
    });
}

pub fn startup(home: &Path, enabled: bool) -> io::Result<()> {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide(config::profile_name(home));
    let code = unsafe {
        if enabled {
            let value = wide(format!(
                "\"{}\" --resident",
                std::env::current_exe()?.display()
            ));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr())
        }
    };
    if code == ERROR_SUCCESS || code == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}
#[test]
fn chords() {
    assert_eq!(
        hotkey("Ctrl+Alt+n"),
        Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 78))
    );
    assert!(hotkey("N").is_none());
    assert!(hotkey("Shift+F25").is_none());
}
