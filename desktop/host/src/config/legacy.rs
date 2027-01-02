//! One-way import from 0.5.7. Never edit the rollback source. Keep the
//! installer's public checks independent of the hosting account's credentials.
use std::path::Path;

use airhand_link::net::format_fingerprint;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use super::{
    location,
    secret::{self, Kind},
    validate, validate_host,
};

// Rebuild only understood scalars. A shared config can contain credentials,
// devices and comments belonging to *other* users.
fn fields(from: &Table, names: &[&str]) -> Result<Table> {
    let mut out = Table::new();
    for &name in names {
        let Some(item) = from.get(name) else { continue };
        out[name] = if let Some(v) = item.as_str() {
            value(v)
        } else if let Some(v) = item.as_bool() {
            value(v)
        } else if let Some(v) = item.as_integer() {
            value(v)
        } else if let Some(v) = item.as_datetime() {
            value(*v)
        } else {
            anyhow::bail!("invalid legacy host field: {name}");
        };
    }
    Ok(out)
}

/// Validate the public v2 shape with opaque v1 values still in memory.
/// Do not send this intermediate representation to disk or over IPC.
fn layout(text: &str) -> Result<DocumentMut> {
    let old = text
        .parse::<DocumentMut>()
        .map_err(|_| anyhow::anyhow!("invalid legacy config.toml"))?;
    let (primary, tofu) = airhand_profile::legacy_relay::primary(&old)?;
    let mut doc = DocumentMut::new();
    *doc.as_table_mut() = fields(
        old.as_table(),
        &[
            "autostart",
            "usb_keyboard_mouse",
            "privacy_mode",
            "privacy_on_start",
            "privacy_saver",
            "privacy_saver_usb",
            "virtual_display_gpu",
            "lock_on_end",
            "remote_terminal",
            "host_view_only",
            "terminal_shell",
            "prevent_sleep",
            "pause_awdl",
            "update_channel",
            "update_proxy",
            "check_updates",
            "wayland_mode",
            "hw_encoder",
            "vaapi_device",
        ],
    )?;
    let mut relay = Table::new();
    relay["server"] = value(primary.server);
    relay["enabled"] = value(true);
    relay["fingerprint"] = value(&primary.fingerprint);
    if let Some(fp) = tofu {
        relay["tofu"] = value(format_fingerprint(&fp));
    }
    for (name, keys) in [
        ("code", &["code", "secret"][..]),
        ("host", &["key", "pairing", "pairing_locked"][..]),
    ] {
        if let Some(item) = old.get(name) {
            let table = item
                .as_table()
                .context("invalid legacy host or code table")?;
            ensure!(
                table.iter().all(|(key, _)| keys.contains(&key)),
                "unexpected legacy {name} field"
            );
            relay[name] = Item::Table(fields(table, keys)?);
        }
    }
    if let Some(item) = old.get("paired") {
        let peers = item
            .as_array_of_tables()
            .context("invalid legacy paired records")?;
        let mut paired = ArrayOfTables::new();
        for peer in peers {
            paired.push(fields(
                peer,
                &[
                    "key",
                    "name",
                    "since",
                    "wayland_view_token",
                    "wayland_cast_token",
                    "wayland_desktop_token",
                ],
            )?);
        }
        relay["paired"] = Item::ArrayOfTables(paired);
    }
    let reserved = relay.get("code").is_some_and(|c| c.get("code").is_some());
    let paired = relay.contains_key("paired");
    if reserved || paired || relay.contains_key("host") {
        ensure!(
            relay
                .get("host")
                .is_some_and(|host| host.get("key").is_some()),
            "legacy host credentials are missing their identity"
        );
    }
    if reserved || paired {
        ensure!(
            !primary.fingerprint.is_empty() || tofu.is_some(),
            "cannot migrate registered host without matching relay trust"
        );
    }
    doc["relays"] = Item::ArrayOfTables(ArrayOfTables::from_iter([relay]));
    validate::check_fields(&doc)?;
    Ok(doc)
}

#[cfg(any(windows, test))]
pub(crate) fn check_autostart(text: &str) -> Result<bool> {
    layout(text)?
        .get("autostart")
        .and_then(Item::as_bool)
        .context("missing legacy autostart")
}

// The exact 0.5.7 Windows domains. Never try a different purpose, user,
// machine scope, or an unencrypted fallback when DPAPI fails.
#[cfg(windows)]
fn entropy(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::Reclaim => b"airhand control code secret v1",
        Kind::HostKey => b"airhand host identity v1",
        Kind::Pairing => b"airhand pairing code v1",
    }
}

fn convert(text: &str) -> Result<String> {
    let mut doc = layout(text)?;
    let relay = &mut doc["relays"][0];
    let server = relay["server"]
        .as_str()
        .context("invalid host server")?
        .to_owned();
    for (section, key, kind) in [
        ("code", "secret", Kind::Reclaim),
        ("host", "key", Kind::HostKey),
        ("host", "pairing", Kind::Pairing),
    ] {
        let Some(item) = relay.get(section).and_then(|t| t.get(key)) else {
            continue;
        };
        let bytes = STANDARD
            .decode(item.as_str().context("invalid legacy credential")?.trim())
            .map_err(|_| anyhow::anyhow!("invalid legacy credential encoding"))?;
        #[cfg(windows)]
        let bytes = airhand_profile::dpapi::unprotect(&bytes, entropy(kind))?;
        relay[section][key] = value(secret::seal_bytes(&server, &bytes, kind)?);
    }
    let text = doc.to_string();
    // Check the exact bytes that will be published, including v2 decryption,
    // pairing syntax, key lengths and the saved control-code secret.
    validate_host(&text)?;
    Ok(text)
}

fn publish(target: &Path, text: &str) -> Result<()> {
    let migrated = convert(text)?;
    airhand_paths::write_new(target, migrated.as_bytes())
}

/// The installer stages a protected copy inside the already selected host
/// directory. Only the correct hosting account can finish the conversion.
#[cfg(windows)]
pub(crate) fn migrate() -> Result<()> {
    let target = super::path().context("host storage not selected")?;
    let _snapshot = super::writable()?;
    let _guard = location::lock(&target)?;
    if location::text_at(&target)?.is_none()
        && let Some(text) = location::text_at(&target.with_file_name("legacy-config.toml"))?
    {
        publish(&target, &text)?;
    }
    Ok(())
}

/// Run under ensure_file's host lock. A marker outside the host directory
/// prevents a deliberate uninstall/reset from reviving old access grants.
/// If interrupted after publication, the next launch completes the marker.
#[cfg(unix)]
pub(super) fn migrate_user(target: &Path, source: &Path) -> Result<()> {
    let root = target
        .parent()
        .and_then(Path::parent)
        .context("invalid host directory")?;
    let done = root.join(".host-v05-imported");
    if airhand_paths::read_regular(&done, 64)?.is_some() {
        return Ok(());
    }
    if location::text_at(target)?.is_none() {
        let Some(text) = airhand_paths::read_legacy_user_config(source)? else {
            return Ok(());
        };
        publish(target, &text)?;
    }
    airhand_paths::write_new(&done, b"1\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn old() -> String {
        let seal = |bytes: &[u8], _purpose: &[u8]| {
            #[cfg(windows)]
            let bytes = airhand_profile::dpapi::protect(bytes, _purpose).unwrap();
            STANDARD.encode(bytes)
        };
        format!(
            r#"server = "home:4433"
server_fp = ""
autostart = false
lock_on_end = true
remote_terminal = false
host_view_only = true
privacy_mode = false
pause_awdl = true
check_updates = false
update_channel = "prerelease"

[server_trust]
server = "home:4433"
fp = "{}"

[code]
code = 123456
secret = "{}"

[host]
key = "{}"
pairing = "{}"
pairing_locked = true

[[paired]]
key = "{}"
name = "phone"
since = 2026-01-01T00:00:00Z

[controller]
key = "console-secret"
[[relay]]
server = "console-only:4433"
[[device]]
code = "another-account"
"#,
            "ab".repeat(32),
            seal(&[1; 16], b"airhand control code secret v1"),
            seal(&[2; 32], b"airhand host identity v1"),
            seal(b"001234", b"airhand pairing code v1"),
            "45".repeat(32)
        )
    }

    #[test]
    fn rebinds_only_the_primary_host_without_controller_data() {
        let text = convert(&old()).unwrap();
        for hidden in ["console-secret", "console-only", "another-account"] {
            assert!(!text.contains(hidden));
        }
        let (settings, mut hosts) = validate_host(&text).unwrap();
        assert!(settings.lock_on_end && settings.host_view_only && settings.pause_awdl);
        assert!(!settings.autostart && !settings.remote_terminal && !settings.check_updates);
        assert_eq!(settings.update_channel.code(), "prerelease");
        assert_eq!(
            settings.privacy_policy,
            super::super::PrivacyPolicy::Disabled
        );
        assert_eq!(hosts.relays.len(), 1);
        assert!(!hosts.lan.enabled);
        let saved = hosts.relays.remove(0);
        assert_eq!(saved.relay.choice.server, "home:4433");
        assert!(saved.relay.enabled && saved.relay.choice.fingerprint.is_empty());
        let code = saved.code.unwrap();
        assert_eq!(code.code, 123456);
        assert_eq!(code.secret, [1; 16]);
        assert_eq!(saved.security.key, Some([2; 32]));
        let pairs = saved.security.pairing;
        assert!(pairs.locked);
        assert_eq!(pairs.code, "001234");
        assert_eq!(pairs.paired.len(), 1);
        assert_eq!(pairs.paired[0].key, "45".repeat(32));
        assert_eq!(pairs.paired[0].name, "phone");
        assert_eq!(pairs.paired[0].since, 1767225600000);
        let doc: DocumentMut = text.parse().unwrap();
        let relay = &doc["relays"][0];
        assert_eq!(relay["tofu"].as_str().unwrap(), "ab".repeat(32));
        let sealed = relay["host"]["key"].as_str().unwrap();
        assert!(secret::open_bytes("other:4433", sealed, Kind::HostKey).is_err());
        assert!(secret::open_bytes("home:4433", sealed, Kind::Pairing).is_err());
    }

    #[test]
    fn explicit_pin_and_unused_host_survive() {
        let pin = "34".repeat(32);
        let old = format!("server='test:4433'\nserver_fp='{pin}'\nautostart=true\n[code]\n");
        assert!(check_autostart(&old).unwrap());
        let hosts = validate_host(&convert(&old).unwrap()).unwrap().1;
        assert_eq!(hosts.relays[0].relay.choice.fingerprint, pin);
        assert!(hosts.relays[0].security.key.is_none());
        assert!(hosts.relays[0].code.is_none());
    }

    #[test]
    fn installer_can_check_public_settings_but_cannot_validate_secrets() {
        let mut doc: DocumentMut = old().parse().unwrap();
        doc["host"]["key"] = value("not-base64!");
        assert!(!check_autostart(&doc.to_string()).unwrap());
        assert!(convert(&doc.to_string()).is_err());
        doc["autostart"] = value("false");
        assert!(check_autostart(&doc.to_string()).is_err());
    }

    #[test]
    fn invalid_or_ambiguous_input_cannot_publish_or_clobber() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("config.toml");
        let input = old();
        let mut missing_key = input.parse::<DocumentMut>().unwrap();
        missing_key["host"].as_table_mut().unwrap().remove("key");
        for bad in [
            String::new(),
            format!("relays = []\n{input}"),
            format!("{input}\n[lan]\nenabled=true"),
            input.replacen("home:4433", "other:4433", 1),
            input.replace("123456", "99999"),
            input.replace("pairing_locked = true", "pairing_locked = 1"),
            input.replace("secret = ", "secret = 'broken' #"),
            input.replace("pairing = ", "pairing = 'abc' #"),
            input.replace(&"45".repeat(32), "bad"),
            missing_key.to_string(),
        ] {
            assert!(publish(&target, &bad).is_err());
            assert!(!target.exists());
        }
        fs::write(&target, b"existing").unwrap();
        assert!(publish(&target, &input).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"existing");
    }

    #[cfg(unix)]
    #[test]
    fn source_stays_private_and_unchanged_and_reset_is_final() {
        use std::os::unix::fs::MetadataExt;
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("old/config.toml");
        let target = root.path().join("new/host/config.toml");
        let _guard = location::lock(&target).unwrap();
        migrate_user(&target, &source).unwrap();
        assert!(!target.exists());
        airhand_paths::write_new(&source, b"invalid").unwrap();
        assert!(migrate_user(&target, &source).is_err());
        assert!(!target.exists());
        let before = old();
        airhand_paths::write_atomic(&source, before.as_bytes()).unwrap();
        migrate_user(&target, &source).unwrap();
        assert_eq!(target.metadata().unwrap().mode() & 0o777, 0o600);
        assert_eq!(fs::read_to_string(&source).unwrap(), before);
        assert!(validate_host(&fs::read_to_string(&target).unwrap()).is_ok());
        fs::remove_file(&target).unwrap();
        migrate_user(&target, &source).unwrap();
        assert!(!target.exists());
    }
}
