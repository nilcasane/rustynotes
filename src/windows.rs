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

/// RustyFiles' registered Open/Save dialog inherits this process's environment.
/// A custom config directory or instance name selects a different instance group,
/// and multi-instance mode disables forwarding to the running desktop altogether.
/// Call once after reading appearance settings, before GPUI creates any dialogs.
pub fn use_default_picker_session() {
    for key in [
        "RUSTYFILES_CONFIG_DIR",
        "RUSTYFILES_INSTANCE",
        "RUSTYFILES_MULTI_INSTANCE",
    ] {
        // SAFETY: Windows supports process-local environment changes. No registry,
        // parent environment or user profile is modified.
        unsafe { std::env::remove_var(key) };
    }
}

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
pub fn acquire(
    home: &Path,
    args: &[String],
    restart: Option<u32>,
) -> Result<Option<Instance>, String> {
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
        if restart.is_some_and(|expected| expected != pid) {
            return Err("Another RustyNotes profile owns this window. Restart cancelled.".into());
        }
        AllowSetForegroundWindow(pid);
        let mut bytes = toml::to_string(&Wire {
            // Older versions ignore the extra field and handle a normal, save-aware quit.
            args: if restart.is_some() {
                vec!["--quit".into()]
            } else {
                args.to_vec()
            },
            cwd: std::env::current_dir().map_err(|e| e.to_string())?,
            restart,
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
    #[serde(default)]
    cwd: std::path::PathBuf,
    restart: Option<u32>,
}
fn dispatch(request: Request) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(Launch {
            request,
            ..Default::default()
        });
    }
}
fn notification(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: TRAY,
        hIcon: icon,
        ..Default::default()
    };
    let tip = wide("RustyNotes");
    data.szTip[..tip.len()].copy_from_slice(&tip);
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
    tray_icon: usize,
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
                    && let Ok(mut l) = config::parse_at(wire.args, &wire.cwd)
                    && let Some(tx) = EVENTS.get()
                {
                    if let Some(pid) = wire.restart {
                        if pid != std::process::id() || l.request != Request::Quit {
                            return 0;
                        }
                        l.request = Request::Restart(pid);
                    }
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
            Shell_NotifyIconW(NIM_ADD, &notification(hwnd, tray_icon as HICON));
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
    small_icon: HICON,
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
        let small_icon;
        unsafe {
            let _ = RESTART.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            let module = GetModuleHandleW(null());
            // MAKEINTRESOURCEW(1) identifies the icon group in rustynotes.rc.
            let resource = std::ptr::without_provenance::<u16>(1);
            let large_icon = LoadIconW(module, resource);
            // Ask for the small artwork at the shell's scale instead of shrinking the taskbar icon.
            small_icon = LoadImageW(
                module,
                resource,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                0,
            );
            if small_icon.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            if SetWindowSubclass(hwnd, Some(subclass), 1, small_icon as usize) == 0
                || SetPropW(hwnd, instance.1.as_ptr(), std::ptr::dangling_mut()) == 0
            {
                let error = io::Error::last_os_error();
                RemoveWindowSubclass(hwnd, Some(subclass), 1);
                DestroyIcon(small_icon);
                return Err(error.to_string());
            }
            let data = notification(hwnd, small_icon);
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, large_icon as isize);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small_icon as isize);
            if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
                error = Some("Tray unavailable. Run RustyNotes again to show it.".into());
            }
            if !spec.is_empty()
                && !hotkey(spec).is_some_and(|(m, k)| RegisterHotKey(hwnd, 1, m, k) != 0)
            {
                error = Some(format!("Hotkey {spec} unavailable. Edit settings.toml."))
            }
        }
        Ok((
            Self {
                hwnd,
                instance,
                small_icon,
            },
            error,
        ))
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
            Shell_NotifyIconW(NIM_DELETE, &notification(self.hwnd, self.small_icon));
            RemovePropW(self.hwnd, self.instance.1.as_ptr());
            UnregisterHotKey(self.hwnd, 1);
            RemoveWindowSubclass(self.hwnd, Some(subclass), 1);
            SendMessageW(self.hwnd, WM_SETICON, ICON_SMALL as usize, 0);
            DestroyIcon(self.small_icon);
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
fn picker_inherits_default_session() {
    // Exercise environment changes in a child so other tests keep their settings.
    const CHILD: &str = "RUSTYNOTES_PICKER_TEST";
    if std::env::var_os(CHILD).is_none() {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(CHILD, "1")
            .env("RUSTYFILES_CONFIG_DIR", "test-host")
            .env("RUSTYFILES_INSTANCE", "test")
            .env("RUSTYFILES_MULTI_INSTANCE", "1")
            .env("RUSTYNOTES_HOME", "test-notes")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
        return;
    }
    use_default_picker_session();
    assert!(std::env::var_os("RUSTYFILES_CONFIG_DIR").is_none());
    assert!(std::env::var_os("RUSTYFILES_INSTANCE").is_none());
    assert!(std::env::var_os("RUSTYFILES_MULTI_INSTANCE").is_none());
    assert_eq!(config::home().unwrap(), Path::new("test-notes"));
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
