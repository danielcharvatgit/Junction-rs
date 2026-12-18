//! Everything that depends on the operating system: finding applications
//! for a content type and launching them.
//!
//! `linux` and `fallback` (Windows, macOS) offer the same functions,
//! re-exported here.

mod app;
// Pure Rust, used on every platform for `Exec` command line templates.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod desktop_entry;
#[cfg(not(target_os = "linux"))]
mod fallback;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(not(target_os = "linux"))]
use fallback as os;
#[cfg(target_os = "linux")]
use linux as os;

pub use app::{App, AppAction, Browser, Launcher};
pub use os::{
    applications_for, browsers, document_portal_real_path, flatpak_version, is_default_for_web,
    os_release, set_default_for_web, show_in_folder,
};

/// Whether a content type stands for web links.
fn is_web_type(content_type: &str) -> bool {
    matches!(
        content_type,
        "x-scheme-handler/http" | "x-scheme-handler/https"
    )
}
