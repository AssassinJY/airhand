//! Forward shell modifiers only while the remote canvas owns focus.
//! Post ordinary key messages to the focused WebView child so that subsequent
//! physical keys use the same input queue, without activating the local shell.
use std::sync::{Mutex, OnceLock, mpsc};
use tauri::Manager;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

struct Capture {
    label: String,
    hwnd: isize,
}

static OWNER: Mutex<Option<Capture>> = Mutex::new(None);
static HOOK: OnceLock<Result<(), String>> = OnceLock::new();

fn start_hook() -> Result<(), String> {
    let (ready, installed) = mpsc::sync_channel(0);
    std::thread::Builder::new()
        .name("windows-shortcut-hook".into())
        .spawn(move || {
            let module = unsafe { GetModuleHandleW(None) }.ok().map(|m| HINSTANCE(m.0));
            let hook = match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0) } {
                Ok(hook) => hook,
                Err(err) => {
                    let _ = ready.send(Err(err.to_string()));
                    return;
                }
            };
            let _ = ready.send(Ok(()));
            // Low-level hooks run on the thread that installed them. Keep its message
            // pump independent of the WebView/UI thread to avoid hook timeouts.
            let mut message = MSG::default();
            while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                unsafe { DispatchMessageW(&message) };
            }
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        })
        .map_err(|err| err.to_string())?;
    installed.recv().map_err(|err| err.to_string())?
}

unsafe extern "system" fn keyboard(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        // Left/right Win and left Alt. Leave right Alt (AltGr) to the layout.
        if matches!(key.vkCode, 0x5b | 0x5c | 0xa4)
            && (|| {
                let owner = OWNER.lock().unwrap();
                let Some(capture) = owner.as_ref() else {
                    tracing::debug!("shortcut passed to Windows: capture inactive");
                    return false;
                };
                let hwnd = HWND(capture.hwnd as *mut _);
                let foreground = unsafe { GetForegroundWindow() };
                if foreground != hwnd {
                    tracing::debug!(window = %capture.label, ?foreground, expected = ?hwnd, "shortcut passed to Windows: foreground mismatch");
                    return false;
                }
                let mut info = GUITHREADINFO {
                    cbSize: size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                if let Err(error) = unsafe { GetGUIThreadInfo(0, &mut info) } {
                    tracing::debug!(%error, "shortcut passed to Windows: cannot query focus");
                    return false;
                }
                if !unsafe { IsChild(hwnd, info.hwndFocus) }.as_bool() {
                    tracing::debug!(window = %capture.label, focus = ?info.hwndFocus, "shortcut passed to Windows: focus outside WebView");
                    return false;
                }
                let up = matches!(msg.0 as u32, WM_KEYUP | WM_SYSKEYUP);
                let flags = 1
                    | (key.scanCode << 16)
                    | ((key.flags.0 & 1) << 24)
                    | if up { 3 << 30 } else { 0 };
                let vk = if key.vkCode == 0xa4 { 0x12 } else { key.vkCode };
                let posted = unsafe {
                    PostMessageW(
                        Some(info.hwndFocus),
                        if up { WM_KEYUP } else { WM_KEYDOWN },
                        WPARAM(vk as usize),
                        LPARAM(flags as isize),
                    )
                }
                .is_ok();
                tracing::debug!(window = %capture.label, vk, up, posted, "shortcut forwarding result");
                posted
            })()
        {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, msg, data) }
}

pub fn release(label: &str) {
    let mut owner = OWNER.lock().unwrap();
    if owner.as_ref().is_some_and(|capture| capture.label == label) {
        tracing::debug!(window = label, "shortcut capture released");
        owner.take();
    }
}

#[tauri::command]
pub fn set_shortcut_capture(
    app: tauri::AppHandle,
    label: String,
    on: bool,
) -> Result<(), String> {
    let window = app.get_webview_window(&label).ok_or("unknown window")?;
    let handle = app;
    handle
        .run_on_main_thread(move || {
            if !on {
                release(&label);
                return;
            }
            let Ok(hwnd) = window.hwnd() else { return };
            // Activation can still be in flight when the WebView requests capture.
            // Check native foreground and focus when a key actually arrives.
            if let Err(err) = HOOK.get_or_init(start_hook) {
                tracing::warn!("cannot route Windows shortcuts: {err}");
                return;
            }
            tracing::debug!(window = %label, ?hwnd, "shortcut capture enabled");
            *OWNER.lock().unwrap() = Some(Capture { label, hwnd: hwnd.0 as isize });
        })
        .map_err(|e| e.to_string())
}
