//! Native window services. The subclass only queues work, never re-enters GPUI.
use crate::config::{self, Launch, Request};
use async_channel::Sender;
use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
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
fn running_app(pid: u32) -> io::Result<(OwnedHandle, PathBuf)> {
    unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let process = OwnedHandle::from_raw_handle(handle);
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        if QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((process, OsString::from_wide(&path[..len as usize]).into()))
    }
}

fn addon_update<'a>(current: &'a Path, previous: &Path) -> Option<&'a Path> {
    fn version(dir: &Path) -> Option<[u32; 3]> {
        let mut parts = dir.file_name()?.to_str()?.split('.');
        let numbers = [
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ];
        parts.next().is_none().then_some(numbers)
    }
    let exe = OsStr::new("rustynotes.exe");
    let dir = current.parent()?;
    let root = dir.parent()?;
    if !current.file_name()?.eq_ignore_ascii_case(exe)
        || !previous.file_name()?.eq_ignore_ascii_case(exe)
        || !root
            .file_name()?
            .eq_ignore_ascii_case(OsStr::new("rustynotes"))
        || !root
            .as_os_str()
            .eq_ignore_ascii_case(previous.parent()?.parent()?.as_os_str())
    {
        return None;
    }
    (dir.file_name()? == env!("CARGO_PKG_VERSION") && version(dir)? > version(previous.parent()?)?)
        .then_some(root)
}

// A standalone copy outside this installation must never take over or close it.
fn same_install(current: &Path, previous: &Path) -> bool {
    if current
        .as_os_str()
        .eq_ignore_ascii_case(previous.as_os_str())
    {
        return true;
    }
    if current
        .with_file_name("hypernotes.exe")
        .as_os_str()
        .eq_ignore_ascii_case(previous.as_os_str())
        && current
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(OsStr::new("rustynotes.exe")))
    {
        return true;
    }
    // RustyFiles unpacks versions side by side before switching installed.json.
    // An abandoned or rolled-back update must not displace a working copy.
    #[derive(serde::Deserialize)]
    struct Installed {
        version: String,
        exe: String,
    }
    addon_update(current, previous)
        .and_then(|root| std::fs::read(root.join("installed.json")).ok())
        .and_then(|bytes| serde_json::from_slice::<Installed>(&bytes).ok())
        .is_some_and(|app| {
            app.version == env!("CARGO_PKG_VERSION")
                && app.exe.eq_ignore_ascii_case("rustynotes.exe")
        })
}

pub fn acquire(
    home: &Path,
    args: &[String],
    request: &Request,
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
        let instance = Instance(guard, wide(&id));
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
        if matches!(request, Request::Restart(expected) if *expected != pid) {
            return Err("Another RustyNotes profile owns this window. Restart cancelled.".into());
        }
        let uninstall = *request == Request::Uninstall;
        let mut restart = matches!(request, Request::Restart(_)).then_some(pid);
        let mut takeover = None;
        if !matches!(request, Request::Quit | Request::Restart(_)) {
            let current = std::env::current_exe().map_err(|e| e.to_string())?;
            if let Ok((process, path)) = running_app(pid) {
                let same = same_install(&current, &path);
                if uninstall && !same {
                    return Ok(None);
                }
                if same
                    && (uninstall || !current.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
                {
                    // Keep the profile mutex alive across the handoff. Only one
                    // launcher may inherit it after the old window disappears.
                    let lock =
                        CreateMutexW(null(), 0, wide(format!("Local\\{id}-handoff")).as_ptr());
                    if lock.is_null() {
                        return Err(io::Error::last_os_error().to_string());
                    }
                    let in_progress = GetLastError() == ERROR_ALREADY_EXISTS;
                    let lock = OwnedHandle::from_raw_handle(lock);
                    if in_progress {
                        return Err("RustyNotes is already restarting. Try again shortly.".into());
                    }
                    takeover = Some((process, lock));
                    restart = Some(pid);
                }
            } else if uninstall {
                return Err("Could not verify the running installation.".into());
            }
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
            uninstall,
            look_path: crate::look::host_path(),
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
        if let Some((process, _lock)) = takeover {
            let timeout = if uninstall { 3500 } else { 10000 };
            let mut status = 0;
            if WaitForSingleObject(process.as_raw_handle(), timeout) != WAIT_OBJECT_0
                || GetExitCodeProcess(process.as_raw_handle(), &mut status) == 0
                || status != 0
            {
                return Err("RustyNotes could not confirm a clean shutdown. Check the previous window and try again.".into());
            }
            if !uninstall {
                return Ok(Some(instance));
            }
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
    #[serde(default)]
    uninstall: bool,
    #[serde(default)]
    look_path: Option<PathBuf>,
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
        WM_HOTKEY if matches!(wp, 1 | 2) => dispatch(Request::Hotkey),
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
                        l.request = if wire.uninstall {
                            Request::Uninstall
                        } else {
                            Request::Restart(pid)
                        };
                    }
                    l.look_path = wire.look_path.filter(|p| {
                        p.is_absolute() && p.file_name() == Some(OsStr::new("look.json"))
                    });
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

pub(crate) fn hotkey(spec: &str) -> Option<(u32, u32)> {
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
    hotkey_id: i32,
    instance: Instance,
    small_icon: HICON,
}
impl Native {
    pub fn apply_window_icons(&self, window: HWND) {
        // The resident editor owns both icons for the lifetime of Preferences.
        for size in [ICON_BIG, ICON_SMALL] {
            unsafe {
                let icon = SendMessageW(self.hwnd, WM_GETICON, size as usize, 0);
                if icon != 0 {
                    SendMessageW(window, WM_SETICON, size as usize, icon);
                }
            }
        }
    }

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
                error = Some(format!(
                    "Hotkey {spec} unavailable. Open Preferences (Ctrl+,)."
                ))
            }
        }
        Ok((
            Self {
                hwnd,
                hotkey_id: 1,
                instance,
                small_icon,
            },
            error,
        ))
    }
    // Reserve the replacement before releasing the working shortcut.
    pub fn reserve_hotkey(&self, spec: &str) -> Result<(), String> {
        if spec.is_empty() {
            return Ok(());
        }
        let (mods, key) = hotkey(spec).ok_or("Invalid shortcut.")?;
        if unsafe { RegisterHotKey(self.hwnd, 3 - self.hotkey_id, mods, key) } == 0 {
            return Err(format!("{spec} is unavailable. Try another shortcut."));
        }
        Ok(())
    }

    pub fn finish_hotkey(&mut self, saved: bool) {
        let next = 3 - self.hotkey_id;
        unsafe {
            UnregisterHotKey(self.hwnd, if saved { self.hotkey_id } else { next });
        }
        if saved {
            self.hotkey_id = next;
        }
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
                rf_glass::shown(self.hwnd as isize);
            }
        }
    }
    pub fn pin(&self, pin: bool) -> bool {
        Self::pin_window(self.hwnd, pin)
    }
    pub fn pin_window(hwnd: HWND, pin: bool) -> bool {
        unsafe {
            SetWindowPos(
                hwnd,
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
            UnregisterHotKey(self.hwnd, 2);
            RemoveWindowSubclass(self.hwnd, Some(subclass), 1);
            SendMessageW(self.hwnd, WM_SETICON, ICON_SMALL as usize, 0);
            DestroyIcon(self.small_icon);
        }
    }
}

/// RustyFiles atomically renames look.json into place. A directory subscription
/// survives each replacement. The stop event also wakes an idle watcher.
pub struct LookWatch(OwnedHandle);
impl Drop for LookWatch {
    fn drop(&mut self) {
        unsafe {
            SetEvent(self.0.as_raw_handle());
        }
    }
}

// A standalone launch can precede the first creation of the add-ons folder.
// Subscribe to directory names in its parent only until that folder exists.
fn subscribe_look_directory(dir: &Path, cancel: &OwnedHandle) -> HANDLE {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FindCloseChangeNotification, FindFirstChangeNotificationW,
    };
    let path = wide(dir);
    let subscribe = || unsafe {
        FindFirstChangeNotificationW(
            path.as_ptr(),
            0,
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
        )
    };
    let mut changes = subscribe();
    while changes == INVALID_HANDLE_VALUE
        && io::Error::last_os_error().kind() == io::ErrorKind::NotFound
    {
        let Some(parent) = dir.parent() else { break };
        let created = unsafe {
            FindFirstChangeNotificationW(wide(parent).as_ptr(), 0, FILE_NOTIFY_CHANGE_DIR_NAME)
        };
        if created == INVALID_HANDLE_VALUE {
            break;
        }
        let handles = [cancel.as_raw_handle(), created];
        let waiting = !dir.is_dir();
        let notified = !waiting
            || unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) }
                == WAIT_OBJECT_0 + 1;
        unsafe {
            FindCloseChangeNotification(created);
        }
        if !notified {
            break;
        }
        changes = subscribe();
    }
    changes
}

pub fn watch_look(
    path: PathBuf,
) -> io::Result<(LookWatch, async_channel::Receiver<crate::look::Look>)> {
    use windows_sys::Win32::Storage::FileSystem::{
        FindCloseChangeNotification, FindNextChangeNotification,
    };
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?.to_owned();
    let stop = unsafe {
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(event)
    };
    let cancel = stop.try_clone()?;
    let (tx, rx) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("RustyFiles look".into())
        .spawn(move || {
            let changes = subscribe_look_directory(&dir, &cancel);
            let handles = [cancel.as_raw_handle(), changes];
            loop {
                // Read after subscribing and rearm before reading to close both races.
                if let Some(look) = crate::look::Look::read(&path)
                    && tx.send_blocking(look).is_err()
                {
                    break;
                }
                if changes == INVALID_HANDLE_VALUE
                    || unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) }
                        != WAIT_OBJECT_0 + 1
                    || unsafe { FindNextChangeNotification(changes) } == 0
                {
                    break;
                }
            }
            if changes != INVALID_HANDLE_VALUE {
                unsafe {
                    FindCloseChangeNotification(changes);
                }
            }
        })?;
    Ok((LookWatch(stop), rx))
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

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Keep a startup entry that belongs to another installation of the app.
pub fn remove_startup(home: &Path) -> io::Result<bool> {
    let mut value = vec![0u16; 32768];
    let mut size = (value.len() * 2) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide(config::profile_name(home)).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match code {
        ERROR_FILE_NOT_FOUND => return Ok(true),
        ERROR_SUCCESS => {}
        _ => return Err(io::Error::from_raw_os_error(code as i32)),
    }
    let command = String::from_utf16_lossy(&value[..size as usize / 2]);
    let Some(path) = command
        .trim_end_matches('\0')
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix("\" --resident"))
    else {
        return Ok(false);
    };
    if !same_install(&std::env::current_exe()?, Path::new(path)) {
        return Ok(false);
    }
    set_startup(home, false)?;
    Ok(true)
}

pub fn enable_startup(home: &Path) -> io::Result<()> {
    set_startup(home, true)
}

fn set_startup(home: &Path, enabled: bool) -> io::Result<()> {
    let key = wide(RUN_KEY);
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
fn handoff_requires_an_older_sibling_version() {
    let root = Path::new(r"C:\addons\rustynotes");
    let current = root.join(env!("CARGO_PKG_VERSION")).join("rustynotes.exe");
    assert_eq!(
        addon_update(&current, &root.join(r"0.0.9\rustynotes.exe")),
        Some(root)
    );
    for other in [
        r"C:\addons\rustynotes\99.0.0\rustynotes.exe",
        r"C:\addons\rustynotes\0.0.9\other.exe",
        r"C:\addons\rustynotes\local\rustynotes.exe",
        r"D:\addons\rustynotes\0.0.9\rustynotes.exe",
    ] {
        assert_eq!(addon_update(&current, Path::new(other)), None);
    }
    assert!(same_install(&current, &current));
    assert!(same_install(
        &current,
        &current.with_file_name("hypernotes.exe")
    ));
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
