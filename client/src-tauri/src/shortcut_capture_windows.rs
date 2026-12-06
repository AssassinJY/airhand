//! Forward shell modifiers only while the remote canvas owns focus.
//! Post ordinary key messages to the focused WebView child so that subsequent
//! physical keys use the same input queue, without activating the local shell.
use std::cell::RefCell;
use tauri::Manager;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

struct Capture {
    label: String,
    hwnd: HWND,
    hook: HHOOK,
}
impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.hook);
        }
    }
}
thread_local! { static OWNER: RefCell<Option<Capture>> = const { RefCell::new(None) }; }

unsafe extern "system" fn keyboard(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        // Left/right Win and left Alt. Leave right Alt (AltGr) to the layout.
        if matches!(key.vkCode, 0x5b | 0x5c | 0xa4)
            && OWNER.with_borrow(|owner| {
                let Some(capture) = owner else { return false };
                if unsafe { GetForegroundWindow() } != capture.hwnd {
                    return false;
                }
                let mut info = GUITHREADINFO {
                    cbSize: size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                if unsafe { GetGUIThreadInfo(0, &mut info) }.is_err()
                    || !unsafe { IsChild(capture.hwnd, info.hwndFocus) }.as_bool()
                {
                    return false;
                }
                let up = matches!(msg.0 as u32, WM_KEYUP | WM_SYSKEYUP);
                let flags = 1
                    | (key.scanCode << 16)
                    | ((key.flags.0 & 1) << 24)
                    | if up { 3 << 30 } else { 0 };
                let vk = if key.vkCode == 0xa4 { 0x12 } else { key.vkCode };
                unsafe {
                    PostMessageW(
                        Some(info.hwndFocus),
                        if up { WM_KEYUP } else { WM_KEYDOWN },
                        WPARAM(vk as usize),
                        LPARAM(flags as isize),
                    )
                }
                .is_ok()
            })
        {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, msg, data) }
}

pub fn release(label: &str) {
    OWNER.with_borrow_mut(|owner| {
        if owner.as_ref().is_some_and(|capture| capture.label == label) {
            owner.take();
        }
    });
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
            if unsafe { GetForegroundWindow() } != hwnd {
                return;
            }
            OWNER.with_borrow_mut(|owner| {
                if owner.as_ref().is_some_and(|c| c.label == label) {
                    return;
                }
                owner.take();
                let module = unsafe { GetModuleHandleW(None) }
                    .ok()
                    .map(|m| HINSTANCE(m.0));
                match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0) } {
                    Ok(hook) => *owner = Some(Capture { label, hwnd, hook }),
                    Err(err) => tracing::warn!("cannot route Windows shortcuts: {err}"),
                }
            });
        })
        .map_err(|e| e.to_string())
}
