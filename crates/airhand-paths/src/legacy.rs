//! Read the old shared file without creating or changing the old application
//! directory. Only the signed-in Unix account may migrate its own credentials.
use std::{
    fs::OpenOptions,
    io::{ErrorKind, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};

pub fn legacy_user_config() -> Result<PathBuf> {
    let root = dirs::config_dir()
        .filter(|p| p.is_absolute())
        .context("cannot locate legacy user configuration")?;
    let name = if cfg!(target_os = "macos") {
        "app.airhand.client"
    } else {
        "airhand"
    };
    Ok(root.join(name).join("config.toml"))
}

/// 0.5 wrote mode 0600 files. A pre-existing application directory could be
/// 0755, but must not be replaceable by anyone else. Check the opened file
/// descriptor in addition to refusing links, FIFOs and other special files.
pub fn read_legacy_user_config(path: &Path) -> Result<Option<String>> {
    ensure!(path.is_absolute(), "expected absolute legacy path");
    let dir = path.parent().context("invalid legacy path")?;
    let uid = unsafe { libc::geteuid() };
    let meta = match dir.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        meta.is_dir() && meta.uid() == uid && meta.mode() & 0o022 == 0,
        "unsafe legacy configuration directory"
    );
    match path.symlink_metadata() {
        Ok(meta) => ensure!(meta.is_file(), "invalid legacy configuration file"),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.uid() == uid && meta.mode() & 0o077 == 0 && meta.nlink() == 1,
        "expected a private legacy configuration owned by this account"
    );
    const LIMIT: u64 = 32 * 1024 * 1024;
    let mut text = String::new();
    file.take(LIMIT + 1).read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= LIMIT, "legacy configuration too large");
    Ok(Some(text))
}

#[test]
fn only_private_regular_files_are_read() {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old/config.toml");
    assert!(read_legacy_user_config(&path).unwrap().is_none());
    assert!(!path.parent().unwrap().exists());
    crate::write_new(&path, b"private").unwrap();
    assert_eq!(read_legacy_user_config(&path).unwrap().unwrap(), "private");
    let link = dir.path().join("old/link");
    symlink(&path, &link).unwrap();
    assert!(read_legacy_user_config(&link).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(read_legacy_user_config(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"private");
}
