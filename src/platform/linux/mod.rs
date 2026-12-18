//! Linux / freedesktop.org implementation.

mod applications;
mod browsers;
mod default_browser;
mod icons;
mod mime;
mod process;
mod system;
#[cfg(test)]
mod test_dir;
mod web_apps;
mod xdg;

pub use applications::{applications_for, browsers};
pub use default_browser::{is_default_for_web, set_default_for_web};
pub use process::{launch, show_in_folder};
pub use system::{document_portal_real_path, flatpak_version, os_release};

const SELF_DESKTOP_ID: &str = "cz.junction_rs.Junction_Rs.desktop";
