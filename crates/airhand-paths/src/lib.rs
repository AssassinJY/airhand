//! Application data locations. Resolving a path never creates files.

mod desktop;
#[cfg(unix)]
mod legacy;
#[cfg(unix)]
pub use legacy::{legacy_user_config, read_legacy_user_config};
#[cfg(windows)]
pub mod machine;
#[cfg(any(feature = "services", test))]
mod service;
mod storage;

pub use desktop::{DesktopPaths, runtime_dir, user_host_dir};
#[cfg(any(feature = "services", test))]
pub use service::{Service, ServicePaths};
pub use storage::{
    ensure_private_dir, is_link, lock_directory, read_regular, write_atomic, write_new,
};

// The 0.5 macOS updater checks this ID before replacing the app. Together
// with the fork's signing certificate it also keeps the same TCC identity.
#[cfg(target_os = "macos")]
pub const DESKTOP_ID: &str = "app.airhand.client";
#[cfg(not(target_os = "macos"))]
pub const DESKTOP_ID: &str = "app.airhand.desktop";
pub const AWDL_ID: &str = "app.airhand.awdl";
