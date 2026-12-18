//! XDG base directories of the host.

use std::collections::HashSet;
use std::path::PathBuf;

use super::system::running_under_flatpak;
use crate::resource::home_dir;

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn env_paths(key: &str) -> Vec<PathBuf> {
    std::env::var_os(key)
        .map(|v| {
            std::env::split_paths(&v)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

/// `$XDG_DATA_HOME` of the host (Flatpak overrides it inside the sandbox).
pub fn data_home() -> PathBuf {
    env_path("HOST_XDG_DATA_HOME")
        .or_else(|| {
            (!running_under_flatpak())
                .then(|| env_path("XDG_DATA_HOME"))
                .flatten()
        })
        .unwrap_or_else(|| home_dir().join(".local/share"))
}

pub fn config_home() -> PathBuf {
    env_path("HOST_XDG_CONFIG_HOME")
        .or_else(|| {
            (!running_under_flatpak())
                .then(|| env_path("XDG_CONFIG_HOME"))
                .flatten()
        })
        .unwrap_or_else(|| home_dir().join(".config"))
}

/// Data directories in priority order (most important first). Mirrors the
/// `junction` wrapper script of the JS version which added the Flatpak and
/// Snap export directories.
pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![data_home()];
    let mut system = env_paths("XDG_DATA_DIRS");
    if system.is_empty() {
        system = vec!["/usr/local/share".into(), "/usr/share".into()];
    }
    dirs.extend(system);
    if running_under_flatpak() {
        dirs.push("/run/host/usr/local/share".into());
        dirs.push("/run/host/usr/share".into());
    }
    dirs.push(data_home().join("flatpak/exports/share"));
    dirs.push("/var/lib/flatpak/exports/share".into());
    dirs.push("/var/lib/snapd/desktop".into());

    let mut seen = HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs
}

pub fn config_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![config_home()];
    let system = env_paths("XDG_CONFIG_DIRS");
    if system.is_empty() {
        dirs.push("/etc/xdg".into());
    } else {
        dirs.extend(system);
    }
    dirs
}

pub fn current_desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|v| {
            v.split(':')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
