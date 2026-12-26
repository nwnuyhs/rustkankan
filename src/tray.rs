//! 系统托盘。整台电脑上只有一个 RustKanKan 常驻托盘，
//! 它的窗口收起时，新打开的图片直接交给它显示。

use std::path::PathBuf;

/// 用户在托盘上的操作，或别的 RustKanKan 交来的图片。
#[derive(Debug, PartialEq)]
pub enum Event {
    Show,
    Open(PathBuf),
    Pick,
    Options,
    Quit,
}

#[cfg(windows)]
pub use imp::*;

#[cfg(windows)]
mod imp {
    use super::Event;
    use eframe::egui::Context;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
    use std::sync::mpsc::channel;
    use std::sync::{Condvar, Mutex};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, w};

    const CLASS: PCWSTR = w!("RustKanKan.Tray");
    const FROM_ICON: u32 = WM_APP + 1;
    /// 传递图片路径时的标记，避免误认别的程序发来的数据。
    const OPEN: usize = 0x524b_4b31;

    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    static ICON: AtomicIsize = AtomicIsize::new(0);
    static RESTARTED: AtomicU32 = AtomicU32::new(0);
    /// 主窗口收在托盘里，可以接收新图片。
    static HIDDEN: AtomicBool = AtomicBool::new(false);
    static EVENTS: (Mutex<Vec<Event>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());
    static UI: Mutex<Option<Context>> = Mutex::new(None);

    fn send(event: Event) {
        EVENTS.0.lock().unwrap().push(event);
        EVENTS.1.notify_all();
        if let Some(ctx) = &*UI.lock().unwrap() {
            ctx.request_repaint();
        }
    }

    pub fn take() -> Vec<Event> {
        std::mem::take(&mut *EVENTS.0.lock().unwrap())
    }

    /// 还没有主窗口时，等用户在托盘上操作。
    pub fn wait() -> Event {
        let mut events = EVENTS.0.lock().unwrap();
        while events.is_empty() {
            events = EVENTS.1.wait(events).unwrap();
        }
        events.remove(0)
    }

    pub fn attach(ctx: &Context) {
        *UI.lock().unwrap() = Some(ctx.clone());
    }

    pub fn set_hidden(hidden: bool) {
        HIDDEN.store(hidden, SeqCst);
    }

    pub fn running() -> bool {
        WINDOW.load(SeqCst) != 0
    }

    fn resident() -> Option<HWND> {
        // SAFETY: 只查询窗口。
        unsafe { FindWindowW(CLASS, None).ok().filter(|h| !h.is_invalid()) }
    }

    /// 是否已有别的 RustKanKan 常驻托盘。
    pub fn exists() -> bool {
        resident().is_some()
    }

    /// 把图片交给收在托盘里的 RustKanKan；它的窗口正开着时返回 `false`。
    pub fn hand_over(path: Option<&Path>) -> bool {
        let Some(window) = resident() else {
            return false;
        };
        let path = path.map(|p| std::path::absolute(p).unwrap_or_else(|_| p.into()));
        let text: Vec<u16> = path
            .iter()
            .flat_map(|p| p.as_os_str().encode_wide())
            .collect();
        let data = COPYDATASTRUCT {
            dwData: OPEN,
            cbData: (text.len() * 2) as u32,
            lpData: text.as_ptr() as *mut _,
        };
        let mut accepted = 0usize;
        // SAFETY: `data` 和 `text` 在同步发送期间一直有效。
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            // 允许它把窗口显示到最前面
            let _ = AllowSetForegroundWindow(process);
            SendMessageTimeoutW(
                window,
                WM_COPYDATA,
                WPARAM(0),
                LPARAM(&raw const data as isize),
                SMTO_ABORTIFHUNG,
                2000,
                Some(&mut accepted),
            );
        }
        accepted == 1
    }

    /// 显示托盘图标。已有别的 RustKanKan 常驻时返回 `false`。
    pub fn start() -> bool {
        if running() {
            return true;
        }
        if exists() {
            return false;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            // SAFETY: 窗口在本线程创建、处理消息并销毁。
            unsafe {
                let window = create();
                let ok = window.is_some();
                WINDOW.store(window.map_or(0, |h| h.0 as isize), SeqCst);
                let _ = tx.send(ok);
                if !ok {
                    return;
                }
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
        rx.recv().unwrap_or(false)
    }

    /// 去掉托盘图标，并等它真正消失。
    pub fn stop() {
        let window = WINDOW.swap(0, SeqCst);
        if window != 0 {
            // SAFETY: 窗口由托盘线程创建；同步发送，返回时图标已去掉。
            unsafe {
                SendMessageTimeoutW(
                    HWND(window as *mut _),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    2000,
                    None,
                );
            }
        }
    }

    unsafe fn create() -> Option<HWND> {
        unsafe {
            let module: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(handle),
                hInstance: module,
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            // 资源管理器重启后会广播这个消息，需要重新放图标
            RESTARTED.store(RegisterWindowMessageW(w!("TaskbarCreated")), SeqCst);
            let (cx, cy) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            // 1 是 build.rs 写入的程序图标编号
            let icon = LoadImageW(
                Some(module),
                PCWSTR(std::ptr::without_provenance(1)),
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR,
            )
            .map(|h| HICON(h.0))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .ok()?;
            ICON.store(icon.0 as isize, SeqCst);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("RustKanKan"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module),
                None,
            )
            .ok()?;
            // 开机时任务栏可能还没准备好，失败也不要紧，之后会收到 TaskbarCreated
            let _ = Shell_NotifyIconW(NIM_ADD, &icon_data(window));
            Some(window)
        }
    }

    fn icon_data(window: HWND) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: FROM_ICON,
            hIcon: HICON(ICON.load(SeqCst) as *mut _),
            ..Default::default()
        };
        for (to, from) in data.szTip.iter_mut().zip("RustKanKan 看图".encode_utf16()) {
            *to = from;
        }
        data
    }

    unsafe fn menu(window: HWND) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let _ = AppendMenuW(menu, MF_STRING, 1, w!("打开 RustKanKan"));
            let _ = AppendMenuW(menu, MF_STRING, 2, w!("打开图片…"));
            let _ = AppendMenuW(menu, MF_STRING, 3, w!("选项…"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, 4, w!("退出"));
            let _ = SetMenuDefaultItem(menu, 1, 0);
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // 不先激活的话，点别处时菜单不会消失
            let _ = SetForegroundWindow(window);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            let picked = TrackPopupMenu(menu, flags, at.x, at.y, None, window, None).0;
            let _ = DestroyMenu(menu);
            match picked {
                1 => send(Event::Show),
                2 => send(Event::Pick),
                3 => send(Event::Options),
                4 => send(Event::Quit),
                _ => {}
            }
        }
    }

    unsafe extern "system" fn handle(
        window: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            match msg {
                FROM_ICON => {
                    match lparam.0 as u32 {
                        WM_LBUTTONUP => send(Event::Show),
                        WM_RBUTTONUP => menu(window),
                        _ => {}
                    }
                    LRESULT(0)
                }
                WM_COPYDATA if lparam.0 != 0 => {
                    let data = &*(lparam.0 as *const COPYDATASTRUCT);
                    // 只接一次，紧接着的下一张另开窗口
                    if data.dwData != OPEN || !HIDDEN.swap(false, SeqCst) {
                        return LRESULT(0);
                    }
                    let count = data.cbData as usize / 2;
                    if count == 0 || data.lpData.is_null() {
                        send(Event::Show);
                    } else {
                        let text = std::slice::from_raw_parts(data.lpData.cast::<u16>(), count);
                        send(Event::Open(PathBuf::from(OsString::from_wide(text))));
                    }
                    LRESULT(1)
                }
                WM_CLOSE => {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &icon_data(window));
                    let _ = DestroyWindow(window);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ if msg != 0 && msg == RESTARTED.load(SeqCst) => {
                    let _ = Shell_NotifyIconW(NIM_ADD, &icon_data(window));
                    LRESULT(0)
                }
                _ => DefWindowProcW(window, msg, wparam, lparam),
            }
        }
    }
}

#[cfg(not(windows))]
pub use stub::*;

#[cfg(not(windows))]
mod stub {
    use super::Event;
    pub fn take() -> Vec<Event> {
        Vec::new()
    }
    pub fn wait() -> Event {
        Event::Show
    }
    pub fn attach(_: &eframe::egui::Context) {}
    pub fn set_hidden(_: bool) {}
    pub fn running() -> bool {
        false
    }
    pub fn exists() -> bool {
        false
    }
    pub fn hand_over(_: Option<&std::path::Path>) -> bool {
        false
    }
    pub fn start() -> bool {
        false
    }
    pub fn stop() {}
}
