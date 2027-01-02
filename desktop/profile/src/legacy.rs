//! One-time import of the installed 0.5 controller. Never use this path for
//! a user-selected backup, a portable Windows executable or an isolated run.
use std::collections::BTreeMap;
use std::path::Path;

use airhand_link::net::parse_fingerprint;
use airhand_paths::{DesktopPaths, lock_directory, write_new};
use airhand_proto::session::{Codec, QualitySettings, VirtualDisplaySettings};
use anyhow::{Context, Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use toml_edit::{DocumentMut, Item, Table, TableLike};
use zeroize::Zeroizing;

use crate::{Device, Relay, State, ViewStyle, address, devices, storage, timestamp};

#[cfg(test)]
mod tests;

/// Source order is Control, Alt, Meta. The desktop uses its own typed keymaps.
pub type Modifiers = [&'static str; 3];
const IDENTITY: Modifiers = ["Control", "Alt", "Meta"];

#[derive(Default)]
pub struct Preferences {
    pub language: Option<String>,
    pub theme: Option<String>,
    pub multi_display_layout: Option<String>,
    pub windows_modifiers: Option<Modifiers>,
    pub mac_modifiers: BTreeMap<String, Modifiers>,
}

/// Called by installed GUI startup, before preferences load or Profile::load.
/// Resolve the source only under the same lock as first-use profile creation.
pub fn migrate(
    paths: &DesktopPaths,
    save_preferences: impl FnOnce(Preferences) -> Result<()>,
) -> Result<()> {
    migrate_from(&paths.controller, installed_config, save_preferences)
}

fn installed_config() -> Result<Option<String>> {
    #[cfg(unix)]
    {
        airhand_paths::read_legacy_user_config(&airhand_paths::legacy_user_config()?)
    }
    #[cfg(windows)]
    {
        let file = std::env::current_exe()?.with_file_name("config.toml");
        airhand_paths::read_regular(&file, storage::MAX_BYTES as u64)?
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map_err(|_| anyhow!("invalid legacy configuration encoding"))
            })
            .transpose()
    }
}

fn migrate_from(
    dir: &Path,
    read: impl FnOnce() -> Result<Option<String>>,
    save_preferences: impl FnOnce(Preferences) -> Result<()>,
) -> Result<()> {
    let _guard = lock_directory(dir)?;
    let path = dir.join(storage::FILE_NAME);
    if storage::entry_exists(&path)? {
        return Ok(());
    }
    let Some(text) = read()?.map(Zeroizing::new) else {
        return Ok(());
    };
    // toml_edit diagnostics may contain whole source lines, including keys.
    let doc: DocumentMut = text
        .parse()
        .map_err(|_| anyhow!("invalid legacy configuration TOML"))?;
    let Some((state, prefs)) = convert(&doc)? else {
        return Ok(());
    };
    let bytes = state.encode()?;
    // Publish the validated profile last. Each preferences file is independently
    // create-only, so an interrupted import can be retried without overwriting.
    save_preferences(prefs)?;
    write_new(&path, &bytes)
}

fn convert(doc: &DocumentMut) -> Result<Option<(State, Preferences)>> {
    let key = controller_key(doc)?;
    let mut mine = Vec::new();
    if let Some(rows) = doc.get("device") {
        let rows = rows
            .as_array_of_tables()
            .context("invalid legacy devices")?;
        ensure!(
            rows.len() <= devices::MAX_DEVICE_RECORDS,
            "too many legacy devices"
        );
        for row in rows {
            if let Some(code) = device_code(row)? {
                mine.push((row, code));
            }
        }
    }
    // A shared Windows file may contain only other users' records. Never
    // manufacture a new identity for this user's existing paired targets.
    ensure!(
        key.is_some() || mine.is_empty(),
        "legacy controller identity unavailable for saved devices"
    );
    #[cfg(windows)]
    if key.is_none() {
        return Ok(None);
    }
    let (primary, trust) = crate::legacy_relay::primary(doc)?;
    let mut state = State::with_seed(primary)?;
    if let Some(key) = key {
        state.key = *key;
    }
    if let Some(fp) = trust {
        state.remembered.insert(state.selected.clone(), fp);
    }
    additional_relays(doc, &mut state)?;
    let mut prefs = Preferences {
        language: doc
            .get("language")
            .and_then(Item::as_str)
            .map(str::to_owned),
        theme: doc.get("theme").and_then(Item::as_str).map(str::to_owned),
        multi_display_layout: doc
            .get("multi_display_layout")
            .and_then(Item::as_str)
            .map(|value| value.trim().to_ascii_lowercase()),
        windows_modifiers: doc
            .get("windows_modifiers")
            .and_then(|v| modifiers(v, IDENTITY)),
        ..Default::default()
    };
    let sound = doc
        .get("play_remote_sound")
        .and_then(Item::as_bool)
        .unwrap_or(true);
    let mut list = Vec::new();
    for (row, code) in mine {
        let mut d = device(row, code, &state.selected)?;
        d.connection.sound = sound;
        if let (Some(host), Some(item)) = (&d.host_key, row.get("mac_modifiers")) {
            let fallback = if d.swap_ctrl_command {
                ["Meta", "Alt", "Control"]
            } else {
                IDENTITY
            };
            if let Some(map) = modifiers(item, fallback) {
                // 0.5 explicitly supplied mappings override its earlier swap
                // flag, including when every source maps to itself.
                d.swap_ctrl_command = false;
                let previous = prefs.mac_modifiers.insert(host.to_ascii_lowercase(), map);
                ensure!(
                    previous.is_none_or(|old| old == map),
                    "conflicting legacy host key mappings"
                );
            }
        }
        list.push(d);
    }
    let count = list.len();
    state.devices = devices::checked(list)?;
    ensure!(
        state.devices.len() == count,
        "duplicate or excess legacy devices"
    );
    Ok(Some((state, prefs)))
}

fn string<'a>(table: &'a dyn TableLike, key: &str) -> Result<Option<&'a str>> {
    table
        .get(key)
        .map(|v| v.as_str().map(str::trim).context("invalid legacy field"))
        .transpose()
}

fn additional_relays(doc: &DocumentMut, state: &mut State) -> Result<()> {
    if let Some(history) = doc.get("server_trust") {
        let table = history
            .as_table_like()
            .context("invalid legacy relay trust")?;
        let server = address(string(table, "server")?.context("missing trusted relay")?)?;
        if server != state.selected {
            let fp = string(table, "fp")?.context("missing trusted fingerprint")?;
            state.remembered.insert(
                server,
                parse_fingerprint(fp)?.context("empty trusted fingerprint")?,
            );
        }
    }
    if let Some(rows) = doc.get("relay") {
        for row in rows
            .as_array_of_tables()
            .context("invalid legacy relay list")?
        {
            let relay = Relay::new(
                string(row, "name")?.unwrap_or_default(),
                string(row, "server")?.context("missing legacy relay address")?,
                string(row, "fingerprint")?.unwrap_or_default(),
            )?;
            let remembered = string(row, "remembered")?
                .map(|s| parse_fingerprint(s)?.context("empty remembered fingerprint"))
                .transpose()?;
            // 0.6 has one trust record per address. Do not discard a
            // different historical certificate while importing a pin.
            let pin = parse_fingerprint(&relay.fingerprint)?;
            if let (Some(fp), Some(previous)) = (pin, remembered) {
                ensure!(fp == previous, "conflicting legacy relay certificates");
            }
            if let Some(fp) = pin.or(remembered) {
                let old = state.remembered.insert(relay.server.clone(), fp);
                ensure!(
                    old.is_none_or(|previous| previous == fp),
                    "conflicting legacy relay trust"
                );
            }
            state.relays.push(relay);
        }
    }
    Ok(())
}

fn controller_key(doc: &DocumentMut) -> Result<Option<Zeroizing<[u8; 32]>>> {
    let Some(section) = doc.get("controller") else {
        return Ok(None);
    };
    let keys = section
        .get("keys")
        .and_then(Item::as_array)
        .context("invalid legacy controller keys")?;
    ensure!(
        (1..=32).contains(&keys.len()),
        "invalid legacy controller key count"
    );
    for item in keys {
        let text = item
            .as_str()
            .context("invalid legacy controller key")?
            .trim();
        if let Some(key) = open_identity(text)? {
            // Match the old console's first accessible identity exactly.
            return Ok(Some(key));
        }
    }
    Ok(None)
}

fn open_identity(text: &str) -> Result<Option<Zeroizing<[u8; 32]>>> {
    #[cfg(windows)]
    let raw = {
        let Some(bytes) = STANDARD
            .decode(text)
            .ok()
            .and_then(|raw| crate::dpapi::unprotect(&raw, b"airhand console identity v1").ok())
        else {
            return Ok(None);
        };
        Zeroizing::new(bytes)
    };
    #[cfg(unix)]
    let raw = Zeroizing::new(
        STANDARD
            .decode(text)
            .context("invalid legacy controller key encoding")?,
    );
    let key = <[u8; 32]>::try_from(raw.as_slice()).context("invalid legacy controller identity")?;
    Ok(Some(Zeroizing::new(key)))
}

fn device_code(row: &Table) -> Result<Option<String>> {
    let text = string(row, "code")?.context("missing legacy device code")?;
    #[cfg(windows)]
    let code =
        {
            // Even though 0.5 allowed manually entered plaintext here, it does
            // not identify an owner in a machine-wide file. Do not import it.
            let Some(bytes) = STANDARD.decode(text).ok().and_then(|raw| {
                crate::dpapi::unprotect(&raw, b"airhand saved device code v1").ok()
            }) else {
                return Ok(None);
            };
            String::from_utf8(bytes).map_err(|_| anyhow!("invalid legacy device code"))?
        };
    #[cfg(unix)]
    let code = text.to_owned();
    ensure!(devices::valid_code(&code), "invalid legacy device code");
    Ok(Some(code))
}

fn modifiers(item: &Item, defaults: Modifiers) -> Option<Modifiers> {
    let table = item.as_table_like()?;
    let mut result = defaults;
    for (i, source) in IDENTITY.into_iter().enumerate() {
        if let Some(target) = table.get(source).and_then(Item::as_str)
            && let Some(key) = IDENTITY.into_iter().find(|k| *k == target)
        {
            result[i] = key;
        }
    }
    Some(result)
}

fn device(row: &Table, code: String, primary: &str) -> Result<Device> {
    let server = string(row, "server")?
        .filter(|s| !s.is_empty())
        .unwrap_or(primary);
    let mut d = Device {
        server: address(server)?,
        code,
        alias: string(row, "alias")?.map(str::to_owned),
        name: string(row, "name")?.unwrap_or_default().to_owned(),
        os: string(row, "os")?.unwrap_or_default().to_owned(),
        host_key: string(row, "host_key")?.map(str::to_owned),
        resume: string(row, "resume")?
            .map(|text| {
                STANDARD
                    .decode(text)
                    .ok()
                    .and_then(|raw| raw.try_into().ok())
                    .context("invalid legacy resume token")
            })
            .transpose()?,
        last_used: row
            .get("last_used")
            .and_then(|v| {
                v.as_integer()
                    .or_else(|| timestamp::to_unix_millis(v.as_datetime()?))
            })
            .unwrap_or_default(),
        quality: row.get("quality").and_then(quality),
        mouse: string(row, "mouse")?.map(str::to_owned),
        swap_ctrl_command: row
            .get("swap_ctrl_command")
            .and_then(Item::as_bool)
            .unwrap_or(false),
        auto_privacy: row
            .get("auto_privacy")
            .or_else(|| row.get("privacy"))
            .and_then(Item::as_bool)
            .unwrap_or(false),
        auto_host_mute: row
            .get("auto_host_mute")
            .and_then(Item::as_bool)
            .unwrap_or(false),
        view_style: match row
            .get("view_style")
            .and_then(|v| v.get("mode"))
            .and_then(Item::as_str)
        {
            Some("localFit") => Some(ViewStyle::LocalFit),
            Some("native") => Some(ViewStyle::Native),
            _ => None,
        },
        virtual_display: row.get("virtual_display").and_then(|v| {
            Some(VirtualDisplaySettings {
                width: v.get("width")?.as_integer()?.try_into().ok()?,
                height: v.get("height")?.as_integer()?.try_into().ok()?,
                follow: v.get("follow")?.as_bool()?,
                scale: v.get("scale")?.as_integer()?.try_into().ok()?,
            })
        }),
        ..Default::default()
    };
    // A 0.5 resolution cap was fixed, including zero for native. Preserve
    // the legacy mouse string without granting automatic pointer capture.
    d.connection.auto_resolution = d.quality.is_none();
    Ok(d)
}

fn quality(item: &Item) -> Option<QualitySettings> {
    let codec = item.get("codec")?.as_str()?;
    Some(QualitySettings {
        fps: item.get("fps")?.as_integer()?.try_into().ok()?,
        bitrate_kbps: item.get("bitrate_kbps")?.as_integer()?.try_into().ok()?,
        max_short: item.get("max_short")?.as_integer()?.try_into().ok()?,
        adaptive: item.get("adaptive")?.as_bool()?,
        codec: Codec::from_name(codec).or_else(|| Codec::from_name(&codec.to_ascii_lowercase()))?,
        draw_cursor: false,
        video_paused: false,
        riv_video_mask: 0,
    })
}
