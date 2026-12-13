//! One low-level hook per controller process, shared by live sessions.
//! Based on sqlpxc/airhand #170. Only a focused canvas can activate forwarding.
use std::{cell::RefCell, collections::HashSet};
use tauri::{AppHandle, Manager};

#[derive(Default)]
struct Sessions {
    live: HashSet<String>,
    owner: Option<(String, String)>,
    hook: Option<platform::Hook>,
}
thread_local! {
    // All ownership transitions are serialized by the window event thread.
    static SESSIONS: RefCell<Sessions> = RefCell::default();
}

impl Sessions {
    fn ensure_hook(&mut self) -> Result<&mut platform::Hook, String> {
        if self.hook.is_none() {
            self.hook = Some(platform::Hook::install()?);
        }
        Ok(self.hook.as_mut().unwrap())
    }

    fn release(&mut self) {
        if self.owner.take().is_some() {
            if let Some(h) = &self.hook {
                h.disable();
            }
        }
    }

    fn session(&mut self, id: String, live: bool) -> Result<(), String> {
        if live {
            self.live.insert(id);
            self.ensure_hook()?;
        } else {
            self.live.remove(&id);
            if self.owner.as_ref().is_some_and(|(sid, _)| sid == &id) {
                self.release();
            }
            if self.live.is_empty() {
                self.hook.take();
            }
        }
        Ok(())
    }
}

pub fn release(label: &str) {
    SESSIONS.with_borrow_mut(|s| {
        if s.owner.as_ref().is_some_and(|(_, window)| window == label) {
            s.release();
        }
    });
}

pub fn shutdown() {
    SESSIONS.with_borrow_mut(|s| *s = Sessions::default());
}

#[tauri::command]
pub fn set_shortcut_session(app: AppHandle, session: String, live: bool) -> Result<(), String> {
    app.run_on_main_thread(move || {
        SESSIONS.with_borrow_mut(|s| {
            if let Err(error) = s.session(session, live) {
                tracing::warn!(%error,"cannot start keyboard hook");
            }
        })
    })
    .map_err(|e| e.to_string())
}

// A trusted shortcut delivered to the DOM escaped native capture. Repair on
// demand without replacing the worker, channel or held-key state.
#[tauri::command]
pub fn recover_shortcut_hook(app: AppHandle, session: String, label: String) -> Result<(), String> {
    app.run_on_main_thread(move || {
        SESSIONS.with_borrow_mut(|s| {
            if s.owner.as_ref() == Some(&(session, label)) {
                if let Some(h) = s.hook.as_mut() {
                    h.recover();
                }
            }
        })
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_shortcut_capture(
    app: AppHandle,
    session: String,
    label: String,
    on: bool,
    webview: tauri::Webview,
    keys: Option<tauri::ipc::JavaScriptChannelId>,
) -> Result<(), String> {
    let window = if label == crate::CONSOLE {
        app.get_webview_window(&label)
    } else {
        crate::popout::window(&app, &label)
    };
    app.run_on_main_thread(move || {
        SESSIONS.with_borrow_mut(|s| {
            let owner = (session, label);
            if !on {
                if s.owner.as_ref() == Some(&owner) {
                    s.release();
                }
                return;
            }
            let Some(keys) = keys else { return };
            let keys = keys.channel_on(webview);
            let Some(hwnd) = window.and_then(|w| w.hwnd().ok()) else {
                let _ = keys.send(None);
                return;
            };
            if !s.live.contains(&owner.0) {
                let _ = keys.send(None);
                return;
            }
            s.release();
            match s.ensure_hook() {
                Ok(h) => {
                    h.enable(hwnd.0 as usize, keys);
                    s.owner = Some(owner);
                }
                Err(error) => {
                    tracing::warn!(%error,"keyboard hook unavailable");
                }
            }
        })
    })
    .map_err(|e| e.to_string())
}

mod platform {
    use super::{HashSet, RefCell};
    use crate::host::{
        INJECTED,
        keymap::{WinKey, dom_code},
    };
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    };
    use windows::Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    };
    type Edge = (&'static str, bool);
    type Keys = tauri::ipc::Channel<Option<Edge>>;
    enum Work {
        Select(Option<Keys>),
        Edge(Edge),
    }
    struct Route {
        hwnd: usize,
        held: HashSet<&'static str>,
    }
    struct Gate {
        enabled: AtomicBool,
        route: Mutex<Option<Route>>,
        tx: mpsc::Sender<Work>,
    }
    thread_local! {
        static GATE: RefCell<Option<Arc<Gate>>> = const { RefCell::new(None) };
    }
    const REPAIR: u32 = WM_APP + 1;
    pub struct Hook {
        tid: u32,
        gate: Arc<Gate>,
        last_repair: Option<Instant>,
    }

    fn install_hook() -> windows::core::Result<HHOOK> {
        unsafe {
            let module = GetModuleHandleW(None)?;
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), Some(HINSTANCE(module.0)), 0)
        }
    }

    impl Hook {
        pub fn install() -> Result<Self, String> {
            let (tx, rx) = mpsc::channel();
            let gate = Arc::new(Gate {
                enabled: AtomicBool::new(false),
                route: Mutex::new(None),
                tx,
            });
            let worker = gate.clone();
            std::thread::Builder::new()
                .name("remote-shortcuts".into())
                .spawn(move || {
                    let mut keys: Option<Keys> = None;
                    for work in rx {
                        match work {
                            Work::Select(next) => {
                                if let Some(old) = keys.take() {
                                    let _ = old.send(None);
                                }
                                keys = next;
                            }
                            Work::Edge(edge) => {
                                if let Some(keys) = &keys {
                                    if keys.send(Some(edge)).is_err() {
                                        tracing::warn!(
                                            "cannot forward shortcut to the remote view"
                                        );
                                    }
                                }
                            }
                        }
                    }
                    if let Some(old) = keys {
                        let _ = old.send(None);
                    }
                })
                .map_err(|e| e.to_string())?;
            let (ready, started) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("shortcut-hook".into())
                .spawn(move || {
                    let mut msg = MSG::default();
                    unsafe {
                        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    }
                    let mut hook = match install_hook() {
                        Ok(h) => h,
                        Err(e) => {
                            let _ = ready.send(Err(e.to_string()));
                            return;
                        }
                    };
                    GATE.replace(Some(worker));
                    let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                    if ready.send(Ok(tid)).is_ok() {
                        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                            if msg.message == REPAIR {
                                // Install first. If registration fails, keep the old hook.
                                if let Ok(new) = install_hook() {
                                    if unsafe { UnhookWindowsHookEx(hook) }.is_err() {
                                        tracing::debug!(
                                            "keyboard hook already removed or unavailable"
                                        );
                                    }
                                    hook = new;
                                } else {
                                    tracing::warn!("cannot refresh keyboard hook");
                                }
                            } else {
                                unsafe {
                                    DispatchMessageW(&msg);
                                }
                            }
                        }
                    }
                    GATE.take();
                    if unsafe { UnhookWindowsHookEx(hook) }.is_err() {
                        tracing::debug!("keyboard hook already removed or unavailable");
                    }
                })
                .map_err(|e| e.to_string())?;
            let tid = started.recv().map_err(|e| e.to_string())??;
            Ok(Self {
                tid,
                gate,
                last_repair: None,
            })
        }

        pub fn enable(&self, hwnd: usize, keys: Keys) {
            let mut route = self.gate.route.lock().unwrap();
            if self.gate.tx.send(Work::Select(Some(keys))).is_ok() {
                *route = Some(Route {
                    hwnd,
                    held: HashSet::new(),
                });
                self.gate.enabled.store(true, Ordering::Release);
            }
        }
        pub fn disable(&self) {
            self.gate.enabled.store(false, Ordering::Release);
            let mut route = self.gate.route.lock().unwrap();
            if route.take().is_some() {
                let _ = self.gate.tx.send(Work::Select(None));
            }
        }
        pub fn recover(&mut self) {
            if self
                .last_repair
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
            {
                return;
            }
            if unsafe { PostThreadMessageW(self.tid, REPAIR, WPARAM(0), LPARAM(0)) }.is_ok() {
                self.last_repair = Some(Instant::now());
            }
        }
    }

    impl Drop for Hook {
        fn drop(&mut self) {
            self.disable();
            let _ = unsafe { PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
    }

    unsafe extern "system" fn keyboard(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32
            && GATE.with_borrow(|gate| {
                let Some(gate) = gate else { return false };
                if !gate.enabled.load(Ordering::Acquire) {
                    return false;
                }
                // Never wait for a UI transition or IPC in the hook.
                let Ok(mut guard) = gate.route.try_lock() else {
                    return false;
                };
                let Some(route) = guard.as_mut() else {
                    return false;
                };
                let owner = HWND(route.hwnd as _);
                let held = &mut route.held;
                let down = matches!(msg.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                if unsafe { GetForegroundWindow() } != owner {
                    return false;
                }
                let k = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
                let mut info = GUITHREADINFO {
                    cbSize: size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                if unsafe { GetGUIThreadInfo(0, &mut info) }.is_err() {
                    return false;
                }
                if !unsafe { IsChild(owner, info.hwndFocus) }.as_bool() {
                    return false;
                }
                let Some(name) = physical_key(k) else {
                    return false;
                };
                if !down && !held.remove(name) {
                    return false;
                }
                if gate.tx.send(Work::Edge((name, down))).is_err() {
                    return false;
                }
                if down {
                    held.insert(name);
                }
                true
            })
        {
            return LRESULT(1);
        }
        unsafe { CallNextHookEx(None, code, msg, data) }
    }

    fn physical_key(k: &KBDLLHOOKSTRUCT) -> Option<&'static str> {
        // Layout tools may re-emit physical keys. Ignore our own input to
        // prevent feedback, and never treat a Unicode packet as a scan code.
        if k.dwExtraInfo == INJECTED || k.vkCode == 0xe7 {
            return None;
        }
        let key = match k.vkCode {
            0x13 => WinKey::Vk(0x13),          // Pause shares a scan code with NumLock.
            0xa1 => WinKey::Scan(0x36, false), // Right Shift with an IME.
            0x90 => WinKey::Scan(0x45, true),
            _ => WinKey::Scan(k.scanCode as u16, k.flags.contains(LLKHF_EXTENDED)),
        };
        dom_code(key)
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn shortcut_sessions_share_one_hook() {
        // An invalid HWND keeps real desktop input out of this test.
        let mut sessions = super::Sessions::default();
        sessions.session("a".into(), true).unwrap();
        let tid = sessions.hook.as_ref().unwrap().tid;
        let weak = Arc::downgrade(&sessions.hook.as_ref().unwrap().gate);
        sessions.session("b".into(), true).unwrap();
        sessions.session("a".into(), false).unwrap();
        let hook = sessions.hook.as_mut().unwrap();
        assert_eq!(hook.tid, tid);
        let (tx, rx) = mpsc::channel();
        for _ in 0..100 {
            let sender = tx.clone();
            hook.enable(
                usize::MAX,
                Keys::new(move |_| {
                    let _ = sender.send(());
                    Ok(())
                }),
            );
            assert!(hook.gate.enabled.load(Ordering::Acquire));
            hook.disable();
            assert!(!hook.gate.enabled.load(Ordering::Acquire));
            assert!(hook.gate.route.lock().unwrap().is_none());
        }
        drop(tx);
        for _ in 0..100 {
            rx.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        hook.recover();
        let first = hook.last_repair;
        hook.recover();
        assert!(first.is_some());
        assert_eq!(first, hook.last_repair);
        assert_eq!(tid, hook.tid);
        sessions.session("b".into(), false).unwrap();
        assert!(sessions.hook.is_none());
        let until = Instant::now() + Duration::from_secs(2);
        while weak.upgrade().is_some() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn shortcut_scan_codes() {
        for (vk, scan, flags, expected) in [
            (0xa2, 0x1d, 0, Some("ControlLeft")),
            (0xc0, 0x29, 0, Some("Backquote")),
            (0x31, 0x02, 0, Some("Digit1")),
            (0x20, 0x39, 0, Some("Space")),
            (0xa5, 0x38, 1, Some("AltRight")),
            (0xa4, 0x38, 0, Some("AltLeft")),
            (0x20, 0x39, LLKHF_INJECTED.0, Some("Space")),
            (0xc0, 0x29, LLKHF_INJECTED.0, Some("Backquote")),
            (0x14, 0x3a, 0, Some("CapsLock")),
            (0xe7, 0x39, LLKHF_INJECTED.0, None),
            (0, 0, 0, None),
        ] {
            let mut k = KBDLLHOOKSTRUCT {
                vkCode: vk,
                scanCode: scan,
                ..Default::default()
            };
            k.flags.0 = flags;
            assert_eq!(physical_key(&k), expected);
            k.dwExtraInfo = INJECTED;
            assert_eq!(physical_key(&k), None);
        }
    }
}
