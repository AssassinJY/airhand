//! W3C `KeyboardEvent.code` → USB HID usage 和兼容路径的 PC/AT Set-1 扫描码。
//! 两条路径都按物理键，布局和输入法由被控端决定。

use airhand_dock::HidKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub hid: Option<HidKey>,
    pub win: WinKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WinKey {
    /// (扫描码, 是否 E0 扩展)
    Scan(u16, bool),
    /// 没有稳定扫描码的按键（Pause）
    Vk(u16),
}

// 采集和注入共用物理键表，别名反查时统一返回标准 DOM 名称。
macro_rules! physical_keys {
    ($($name:literal $(| $alias:literal)* => $kind:ident($($arg:literal),+), $hid:expr),+ $(,)?) => {
        pub fn lookup(code: &str) -> Option<Key> {
            use HidKey::{Consumer, Keyboard};
            match code {
                $($name $(| $alias)* => Some(Key { win: WinKey::$kind($($arg),+), hid: $hid }),)+
                _ => None,
            }
        }

        pub fn dom_code(key: WinKey) -> Option<&'static str> {
            match key {
                $(WinKey::$kind($($arg),+) => Some($name),)+
                _ => None,
            }
        }
    }
}

physical_keys! {
    "KeyA" => Scan(0x1e, false), Some(Keyboard(0x04)),
    "KeyB" => Scan(0x30, false), Some(Keyboard(0x05)),
    "KeyC" => Scan(0x2e, false), Some(Keyboard(0x06)),
    "KeyD" => Scan(0x20, false), Some(Keyboard(0x07)),
    "KeyE" => Scan(0x12, false), Some(Keyboard(0x08)),
    "KeyF" => Scan(0x21, false), Some(Keyboard(0x09)),
    "KeyG" => Scan(0x22, false), Some(Keyboard(0x0a)),
    "KeyH" => Scan(0x23, false), Some(Keyboard(0x0b)),
    "KeyI" => Scan(0x17, false), Some(Keyboard(0x0c)),
    "KeyJ" => Scan(0x24, false), Some(Keyboard(0x0d)),
    "KeyK" => Scan(0x25, false), Some(Keyboard(0x0e)),
    "KeyL" => Scan(0x26, false), Some(Keyboard(0x0f)),
    "KeyM" => Scan(0x32, false), Some(Keyboard(0x10)),
    "KeyN" => Scan(0x31, false), Some(Keyboard(0x11)),
    "KeyO" => Scan(0x18, false), Some(Keyboard(0x12)),
    "KeyP" => Scan(0x19, false), Some(Keyboard(0x13)),
    "KeyQ" => Scan(0x10, false), Some(Keyboard(0x14)),
    "KeyR" => Scan(0x13, false), Some(Keyboard(0x15)),
    "KeyS" => Scan(0x1f, false), Some(Keyboard(0x16)),
    "KeyT" => Scan(0x14, false), Some(Keyboard(0x17)),
    "KeyU" => Scan(0x16, false), Some(Keyboard(0x18)),
    "KeyV" => Scan(0x2f, false), Some(Keyboard(0x19)),
    "KeyW" => Scan(0x11, false), Some(Keyboard(0x1a)),
    "KeyX" => Scan(0x2d, false), Some(Keyboard(0x1b)),
    "KeyY" => Scan(0x15, false), Some(Keyboard(0x1c)),
    "KeyZ" => Scan(0x2c, false), Some(Keyboard(0x1d)),
    "Digit1" => Scan(0x02, false), Some(Keyboard(0x1e)),
    "Digit2" => Scan(0x03, false), Some(Keyboard(0x1f)),
    "Digit3" => Scan(0x04, false), Some(Keyboard(0x20)),
    "Digit4" => Scan(0x05, false), Some(Keyboard(0x21)),
    "Digit5" => Scan(0x06, false), Some(Keyboard(0x22)),
    "Digit6" => Scan(0x07, false), Some(Keyboard(0x23)),
    "Digit7" => Scan(0x08, false), Some(Keyboard(0x24)),
    "Digit8" => Scan(0x09, false), Some(Keyboard(0x25)),
    "Digit9" => Scan(0x0a, false), Some(Keyboard(0x26)),
    "Digit0" => Scan(0x0b, false), Some(Keyboard(0x27)),
    "Enter" => Scan(0x1c, false), Some(Keyboard(0x28)),
    "Escape" => Scan(0x01, false), Some(Keyboard(0x29)),
    "Backspace" => Scan(0x0e, false), Some(Keyboard(0x2a)),
    "Tab" => Scan(0x0f, false), Some(Keyboard(0x2b)),
    "Space" => Scan(0x39, false), Some(Keyboard(0x2c)),
    "Minus" => Scan(0x0c, false), Some(Keyboard(0x2d)),
    "Equal" => Scan(0x0d, false), Some(Keyboard(0x2e)),
    "BracketLeft" => Scan(0x1a, false), Some(Keyboard(0x2f)),
    "BracketRight" => Scan(0x1b, false), Some(Keyboard(0x30)),
    "Backslash" => Scan(0x2b, false), Some(Keyboard(0x31)),
    "Semicolon" => Scan(0x27, false), Some(Keyboard(0x33)),
    "Quote" => Scan(0x28, false), Some(Keyboard(0x34)),
    "Backquote" => Scan(0x29, false), Some(Keyboard(0x35)),
    "Comma" => Scan(0x33, false), Some(Keyboard(0x36)),
    "Period" => Scan(0x34, false), Some(Keyboard(0x37)),
    "Slash" => Scan(0x35, false), Some(Keyboard(0x38)),
    "CapsLock" => Scan(0x3a, false), Some(Keyboard(0x39)),
    "F1" => Scan(0x3b, false), Some(Keyboard(0x3a)),
    "F2" => Scan(0x3c, false), Some(Keyboard(0x3b)),
    "F3" => Scan(0x3d, false), Some(Keyboard(0x3c)),
    "F4" => Scan(0x3e, false), Some(Keyboard(0x3d)),
    "F5" => Scan(0x3f, false), Some(Keyboard(0x3e)),
    "F6" => Scan(0x40, false), Some(Keyboard(0x3f)),
    "F7" => Scan(0x41, false), Some(Keyboard(0x40)),
    "F8" => Scan(0x42, false), Some(Keyboard(0x41)),
    "F9" => Scan(0x43, false), Some(Keyboard(0x42)),
    "F10" => Scan(0x44, false), Some(Keyboard(0x43)),
    "F11" => Scan(0x57, false), Some(Keyboard(0x44)),
    "F12" => Scan(0x58, false), Some(Keyboard(0x45)),
    "PrintScreen" => Scan(0x37, true), Some(Keyboard(0x46)),
    "ScrollLock" => Scan(0x46, false), Some(Keyboard(0x47)),
    "Pause" => Vk(0x13), Some(Keyboard(0x48)),
    "Insert" => Scan(0x52, true), Some(Keyboard(0x49)),
    "Home" => Scan(0x47, true), Some(Keyboard(0x4a)),
    "PageUp" => Scan(0x49, true), Some(Keyboard(0x4b)),
    "Delete" => Scan(0x53, true), Some(Keyboard(0x4c)),
    "End" => Scan(0x4f, true), Some(Keyboard(0x4d)),
    "PageDown" => Scan(0x51, true), Some(Keyboard(0x4e)),
    "ArrowRight" => Scan(0x4d, true), Some(Keyboard(0x4f)),
    "ArrowLeft" => Scan(0x4b, true), Some(Keyboard(0x50)),
    "ArrowDown" => Scan(0x50, true), Some(Keyboard(0x51)),
    "ArrowUp" => Scan(0x48, true), Some(Keyboard(0x52)),
    "NumLock" => Scan(0x45, true), Some(Keyboard(0x53)),
    "NumpadDivide" => Scan(0x35, true), Some(Keyboard(0x54)),
    "NumpadMultiply" => Scan(0x37, false), Some(Keyboard(0x55)),
    "NumpadSubtract" => Scan(0x4a, false), Some(Keyboard(0x56)),
    "NumpadAdd" => Scan(0x4e, false), Some(Keyboard(0x57)),
    "NumpadEnter" => Scan(0x1c, true), Some(Keyboard(0x58)),
    "Numpad1" => Scan(0x4f, false), Some(Keyboard(0x59)),
    "Numpad2" => Scan(0x50, false), Some(Keyboard(0x5a)),
    "Numpad3" => Scan(0x51, false), Some(Keyboard(0x5b)),
    "Numpad4" => Scan(0x4b, false), Some(Keyboard(0x5c)),
    "Numpad5" => Scan(0x4c, false), Some(Keyboard(0x5d)),
    "Numpad6" => Scan(0x4d, false), Some(Keyboard(0x5e)),
    "Numpad7" => Scan(0x47, false), Some(Keyboard(0x5f)),
    "Numpad8" => Scan(0x48, false), Some(Keyboard(0x60)),
    "Numpad9" => Scan(0x49, false), Some(Keyboard(0x61)),
    "Numpad0" => Scan(0x52, false), Some(Keyboard(0x62)),
    "NumpadDecimal" => Scan(0x53, false), Some(Keyboard(0x63)),
    "IntlBackslash" => Scan(0x56, false), Some(Keyboard(0x64)),
    "ContextMenu" => Scan(0x5d, true), Some(Keyboard(0x65)),
    "NumpadEqual" => Scan(0x59, false), Some(Keyboard(0x67)),
    "F13" => Scan(0x64, false), Some(Keyboard(0x68)),
    "F14" => Scan(0x65, false), Some(Keyboard(0x69)),
    "F15" => Scan(0x66, false), Some(Keyboard(0x6a)),
    "F16" => Scan(0x67, false), Some(Keyboard(0x6b)),
    "F17" => Scan(0x68, false), Some(Keyboard(0x6c)),
    "F18" => Scan(0x69, false), Some(Keyboard(0x6d)),
    "F19" => Scan(0x6a, false), Some(Keyboard(0x6e)),
    "F20" => Scan(0x6b, false), Some(Keyboard(0x6f)),
    "F21" => Scan(0x6c, false), Some(Keyboard(0x70)),
    "F22" => Scan(0x6d, false), Some(Keyboard(0x71)),
    "F23" => Scan(0x6e, false), Some(Keyboard(0x72)),
    "F24" => Scan(0x76, false), Some(Keyboard(0x73)),
    "NumpadComma" => Scan(0x7e, false), Some(Keyboard(0x85)),
    "IntlRo" => Scan(0x73, false), Some(Keyboard(0x87)),
    "KanaMode" => Scan(0x70, false), Some(Keyboard(0x88)),
    "IntlYen" => Scan(0x7d, false), Some(Keyboard(0x89)),
    "Convert" => Scan(0x79, false), Some(Keyboard(0x8a)),
    "NonConvert" => Scan(0x7b, false), Some(Keyboard(0x8b)),
    "Lang1" => Scan(0xf2, false), Some(Keyboard(0x90)),
    "Lang2" => Scan(0xf1, false), Some(Keyboard(0x91)),
    "ControlLeft" => Scan(0x1d, false), Some(Keyboard(0xe0)),
    "ShiftLeft" => Scan(0x2a, false), Some(Keyboard(0xe1)),
    "AltLeft" => Scan(0x38, false), Some(Keyboard(0xe2)),
    "MetaLeft" | "OSLeft" => Scan(0x5b, true), Some(Keyboard(0xe3)),
    "ControlRight" => Scan(0x1d, true), Some(Keyboard(0xe4)),
    "ShiftRight" => Scan(0x36, false), Some(Keyboard(0xe5)),
    "AltRight" => Scan(0x38, true), Some(Keyboard(0xe6)),
    "MetaRight" | "OSRight" => Scan(0x5c, true), Some(Keyboard(0xe7)),
    "MediaTrackPrevious" => Scan(0x10, true), Some(Consumer(0xb6)),
    "MediaTrackNext" => Scan(0x19, true), Some(Consumer(0xb5)),
    "AudioVolumeMute" => Scan(0x20, true), Some(Consumer(0xe2)),
    "LaunchApp2" => Scan(0x21, true), Some(Consumer(0x192)),
    "MediaPlayPause" => Scan(0x22, true), Some(Consumer(0xcd)),
    "MediaStop" => Scan(0x24, true), Some(Consumer(0xb7)),
    "AudioVolumeDown" => Scan(0x2e, true), Some(Consumer(0xea)),
    "AudioVolumeUp" => Scan(0x30, true), Some(Consumer(0xe9)),
    "BrowserHome" => Scan(0x32, true), Some(Consumer(0x223)),
    "BrowserSearch" => Scan(0x65, true), Some(Consumer(0x221)),
    "BrowserFavorites" => Scan(0x66, true), Some(Consumer(0x22a)),
    "BrowserRefresh" => Scan(0x67, true), Some(Consumer(0x227)),
    "BrowserStop" => Scan(0x68, true), Some(Consumer(0x226)),
    "BrowserForward" => Scan(0x69, true), Some(Consumer(0x225)),
    "BrowserBack" => Scan(0x6a, true), Some(Consumer(0x224)),
    "LaunchApp1" => Scan(0x6b, true), Some(Consumer(0x194)),
    "LaunchMail" => Scan(0x6c, true), Some(Consumer(0x18a)),
    "MediaSelect" => Scan(0x6d, true), Some(Consumer(0x183)),
    // 保留旧语义，不另挂一个电源管理设备。
    "Power" => Scan(0x5e, true), None,
    "Sleep" => Scan(0x5f, true), None,
    "WakeUp" => Scan(0x63, true), None,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_keys_round_trip_across_capture_and_injection() {
        for code in [
            "MetaLeft",
            "MetaRight",
            "ControlLeft",
            "AltRight",
            "Backquote",
            "Digit1",
            "Space",
            "ArrowLeft",
            "ArrowRight",
            "Tab",
            "KeyV",
            "Numpad4",
            "NumLock",
            "Pause",
        ] {
            assert_eq!(lookup(code).and_then(|key| dom_code(key.win)), Some(code));
        }
        assert_eq!(
            lookup("OSLeft").and_then(|key| dom_code(key.win)),
            Some("MetaLeft")
        );
        assert_ne!(lookup("ArrowLeft"), lookup("Numpad4"));
    }

    #[test]
    fn physical_keys_keep_their_location_and_aliases() {
        use HidKey::{Consumer, Keyboard};
        let hid = |code| lookup(code).unwrap().hid;
        assert_eq!(hid("KeyA"), Some(Keyboard(4)));
        assert_eq!(hid("Enter"), Some(Keyboard(0x28)));
        assert_eq!(hid("NumpadEnter"), Some(Keyboard(0x58)));
        assert_eq!(hid("ControlRight"), Some(Keyboard(0xe4)));
        assert_eq!(lookup("OSLeft"), lookup("MetaLeft"));
        assert_eq!(hid("MediaPlayPause"), Some(Consumer(0xcd)));
        assert_eq!(hid("Power"), None);
        assert!(lookup("Unidentified").is_none());
    }
}
