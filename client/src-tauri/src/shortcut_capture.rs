//! Temporarily route macOS symbolic hotkeys to the foreground remote view.
//! Carbon owns the process-wide mode stack. Only the owning window may pop it.
use std::{cell::RefCell, ffi::c_void};
use tauri::Manager;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn PushSymbolicHotKeyMode(options: u32) -> *mut c_void;
    fn PopSymbolicHotKeyMode(token: *mut c_void);
}

thread_local! {
    static OWNER: RefCell<Option<(String, *mut c_void)>> = const { RefCell::new(None) };
}

pub fn release(label: &str) {
    OWNER.with_borrow_mut(|owner| {
        if owner.as_ref().is_some_and(|(name, _)| name == label) {
            let (_, token) = owner.take().unwrap();
            unsafe { PopSymbolicHotKeyMode(token) };
        }
    });
}

#[tauri::command]
pub fn set_shortcut_capture(app: tauri::AppHandle, label: String, on: bool) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if !on {
            release(&label);
            return;
        }
        let Some(window) = handle.get_webview_window(&label) else {
            return;
        };
        if !window.is_focused().unwrap_or(false) {
            return;
        }
        OWNER.with_borrow_mut(|owner| {
            if owner.as_ref().is_some_and(|(name, _)| name == &label) {
                return;
            }
            if let Some((_, token)) = owner.take() {
                unsafe { PopSymbolicHotKeyMode(token) };
            }
            // kHIHotKeyModeAllDisabledExceptUniversalAccess
            let token = unsafe { PushSymbolicHotKeyMode(2) };
            if !token.is_null() {
                *owner = Some((label, token));
            }
        });
    })
    .map_err(|err| err.to_string())
}
