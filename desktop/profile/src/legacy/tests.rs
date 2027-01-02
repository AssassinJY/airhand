use super::*;
use crate::{LoadOptions, Profile};
use airhand_link::net::Trust;
use std::fs;
use tempfile::tempdir;

fn sealed_key() -> String {
    #[cfg(windows)]
    let key = crate::dpapi::protect(&[7; 32], b"airhand console identity v1").unwrap();
    #[cfg(unix)]
    let key = [7; 32];
    STANDARD.encode(key)
}

fn code() -> String {
    #[cfg(windows)]
    return STANDARD
        .encode(crate::dpapi::protect(b"234567", b"airhand saved device code v1").unwrap());
    #[cfg(unix)]
    "234567".to_owned()
}

fn config() -> String {
    format!(
        r#"
server = "primary:4433"
server_fp = ""
language = "zh"
theme = "light"
play_remote_sound = false
[server_trust]
server = "primary:4433"
fp = "{tofu}"
[controller]
keys = ["{key}"]
[windows_modifiers]
Meta = "Alt"
Alt = "Control"
[[relay]]
server = "SECONDARY:4433"
name = "Office"
fingerprint = "{pin}"
[[relay]]
server = "third:1234"
remembered = "{other}"
[[device]]
code = "{code}"
alias = "First"
name = "Desk"
os = "Windows"
last_used = 2025-11-08T18:20:30+08:00
resume = "{resume}"
host_key = "{host}"
quality = {{ fps = 60, bitrate_kbps = 4000, max_short = 1080, adaptive = true, codec = "h265" }}
mouse = "game"
auto_privacy = true
auto_host_mute = true
virtual_display = {{ width = 2560, height = 1440, scale = 125, follow = false }}
view_style = {{ mode = "native", percent = 150 }}
[[device]]
server = "secondary:4433"
code = "{code}"
host_key = "{other_host}"
last_used = 1
swap_ctrl_command = true
mac_modifiers = {{ Control = "Alt" }}
"#,
        key = sealed_key(),
        tofu = "ab".repeat(32),
        pin = "cd".repeat(32),
        other = "ef".repeat(32),
        code = code(),
        resume = STANDARD.encode([8; 16]),
        host = "AE".repeat(32),
        other_host = "ef".repeat(32),
    )
}

#[test]
fn installed_upgrade_keeps_identity_trust_and_device_scopes_once() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let source = root.join("old/config.toml");
    let dir = root.join("controller");
    let original = config();
    write_new(&source, original.as_bytes()).unwrap();
    let read = || {
        #[cfg(unix)]
        return airhand_paths::read_legacy_user_config(&source);
        #[cfg(windows)]
        Ok(Some(fs::read_to_string(&source)?))
    };
    migrate_from(&dir, read, |prefs| {
        assert_eq!(prefs.language.as_deref(), Some("zh"));
        assert_eq!(prefs.theme.as_deref(), Some("light"));
        assert_eq!(prefs.windows_modifiers, Some(["Control", "Control", "Alt"]));
        assert_eq!(
            prefs.mac_modifiers[&"ef".repeat(32)],
            ["Alt", "Alt", "Control"]
        );
        Ok(())
    })
    .unwrap();
    assert!(fs::read_to_string(&source).unwrap() == original);
    let open = || Profile::open(dir.clone(), LoadOptions::default()).unwrap();
    let p = open();
    assert!(p.identity.private() == &[7; 32]);
    assert_eq!(p.server, "primary:4433");
    assert_eq!(p.remembered().unwrap(), Some("ab".repeat(32)));
    assert_eq!(p.relays.len(), 3);
    assert!(
        matches!(p.link_for("secondary:4433").unwrap().trust, Trust::Pinned(fp) if fp == [0xcd; 32])
    );
    assert_eq!(p.store.expected("third:1234").unwrap(), Some([0xef; 32]));
    assert_eq!(p.devices.len(), 2);
    let [a, b] = p.devices.as_slice() else {
        unreachable!()
    };
    assert!(a.matches_target("primary:4433", "234567"));
    assert!(b.matches_target("secondary:4433", "234567"));
    assert_eq!(a.host_key, Some("ae".repeat(32)));
    assert_eq!(b.host_key, Some("ef".repeat(32)));
    assert!(a.resume == Some([8; 16]) && b.resume.is_none());
    assert!(a.auto_privacy && a.auto_host_mute && !b.auto_privacy);
    assert!(!a.connection.sound && !a.connection.auto_resolution);
    assert_eq!(a.quality.unwrap().codec, Codec::H265);
    assert_eq!(a.quality.unwrap().max_short, 1080);
    assert_eq!(a.view_style, Some(ViewStyle::Native));
    assert_eq!(a.virtual_display.unwrap().scale, 125);
    assert_eq!(a.last_used, 1_762_597_230_000);
    assert_eq!(a.title(), "First");
    assert_eq!(a.mouse.as_deref(), Some("game"));
    assert_eq!(a.session.mouse, None);
    assert!(!b.swap_ctrl_command);
    let before = fs::read(dir.join(storage::FILE_NAME)).unwrap();
    migrate_from(
        &dir,
        || panic!("already migrated"),
        |_| panic!("already migrated"),
    )
    .unwrap();
    assert!(fs::read(dir.join(storage::FILE_NAME)).unwrap() == before);
    assert_eq!(open().devices, p.devices);
}

#[test]
fn invalid_data_or_a_failed_preferences_write_leaves_no_partial_profile() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("controller");
    let original = config();
    let path = dir.join(storage::FILE_NAME);
    for bad in [
        "server = 'not-a-real-secret".into(),
        original.replace(&"AE".repeat(32), "not-a-real-secret"),
        original.replace(&STANDARD.encode([8; 16]), "not-a-real-secret"),
        original.replace("secondary:4433", "primary:4433"),
        original.replace(&"ef".repeat(32), "bad"),
        original.replace("[controller]", "[unrelated]"),
        original.replace(
            "name = \"Office\"",
            &format!("remembered = '{}'", "01".repeat(32)),
        ),
    ] {
        let err = migrate_from(
            &dir,
            || Ok(Some(bad)),
            |_| panic!("validation came too late"),
        )
        .unwrap_err();
        assert!(!format!("{err:#}").contains("not-a-real-secret"));
        assert!(!path.exists());
    }
    assert!(
        migrate_from(
            &dir,
            || Ok(Some(original.clone())),
            |_| anyhow::bail!("interrupted")
        )
        .is_err()
    );
    assert!(!path.exists());
    migrate_from(&dir, || Ok(Some(original)), |_| Ok(())).unwrap();
    assert!(path.is_file());
}

#[test]
fn historical_trust_is_never_reassigned_to_the_current_relay() {
    let text = config().replace(
        "[server_trust]\nserver = \"primary:4433\"",
        "[server_trust]\nserver = \"old:4433\"",
    );
    let (state, _) = convert(&text.parse().unwrap()).unwrap().unwrap();
    assert_eq!(state.expected("old:4433").unwrap(), Some([0xab; 32]));
    assert_eq!(state.expected(&state.selected).unwrap(), None);
}

#[test]
fn existing_invalid_profile_and_racing_restore_are_never_overwritten() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("controller");
    let path = dir.join(storage::FILE_NAME);
    migrate_from(&dir, || Ok(None), |_| panic!()).unwrap();
    assert!(!path.exists());
    assert!(
        migrate_from(
            &dir,
            || Ok(Some(config())),
            |_| write_new(&path, b"external restore")
        )
        .is_err()
    );
    migrate_from(&dir, || panic!(), |_| panic!()).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"external restore");
}

#[cfg(windows)]
#[test]
fn windows_skips_foreign_opaque_and_plaintext_entries_before_any_metadata() {
    let foreign = STANDARD.encode(crate::dpapi::protect(&[3; 32], b"unrelated domain").unwrap());
    let text = format!(
        "{}\n[[device]]\ncode = '{foreign}'\nhost_key = 'broken'\n[[device]]\ncode = '345678'\n",
        config().replace("keys = [", &format!("keys = ['{foreign}', "))
    );
    let (state, _) = convert(&text.parse().unwrap()).unwrap().unwrap();
    assert!(state.key == [7; 32]);
    assert_eq!(state.devices.len(), 2);
    let other = format!("[controller]\nkeys = ['{foreign}']\n[[device]]\ncode = '{foreign}'\n");
    assert!(convert(&other.parse().unwrap()).unwrap().is_none());
}
