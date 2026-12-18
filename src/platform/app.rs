//! The options offered to the user, whatever the operating system.

use std::path::PathBuf;

use super::os;

/// An extra way to launch an application, e.g. "New Private Window".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppAction {
    pub id: String,
    pub name: String,
    /// Command line template (desktop entry `Exec` syntax).
    pub exec: String,
}

/// How to launch an application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launcher {
    /// A desktop entry `Exec` command line template.
    Exec {
        exec: String,
        /// Path of the desktop file (for `%k`).
        desktop_file: Option<PathBuf>,
        /// `Icon` key (for `%i`).
        icon_name: Option<String>,
        terminal: bool,
        working_dir: Option<PathBuf>,
    },
    /// Let the operating system pick (non-Linux fallback).
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    SystemDefault,
}

/// One option offered to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// Desktop file id, e.g. `org.mozilla.firefox.desktop`.
    pub id: String,
    /// Stable key used in settings: the desktop id, `<desktop id>#<profile>`
    /// for a browser profile or `webapp:<desktop id>` for a web app.
    pub key: String,
    pub name: String,
    /// Shown under the icon even when app names are hidden (profile name).
    pub subtitle: Option<String>,
    /// Resolved icon image file, if any.
    pub icon: Option<PathBuf>,
    pub actions: Vec<AppAction>,
    pub launcher: Launcher,
}

impl App {
    /// Open `location` (as typed in the entry) with this application.
    pub fn launch(&self, location: &str) -> Result<(), String> {
        let uri = location_uri(location);
        match &self.launcher {
            Launcher::Exec { .. } => os::launch(self, None, &uri),
            Launcher::SystemDefault if uri.is_empty() => {
                Err("Nothing to open: enter a location".to_owned())
            }
            Launcher::SystemDefault => open::that_detached(&uri).map_err(|e| e.to_string()),
        }
    }

    /// Open `location` with one of the application's desktop actions.
    pub fn launch_action(&self, action_id: &str, location: &str) -> Result<(), String> {
        let action = self
            .actions
            .iter()
            .find(|a| a.id == action_id)
            .ok_or_else(|| format!("Unknown action {action_id}"))?;
        let uri = location_uri(location);
        os::launch(self, Some(action), &uri)
    }
}

/// A browser and its profiles, for the preferences window.
#[derive(Debug, Clone)]
pub struct Browser {
    pub app: App,
    /// `(target key, profile name)`
    pub profiles: Vec<(String, String)>,
}

/// The URI for a location typed in the entry; an empty entry stays empty so
/// the application starts without a location (not with the current folder).
fn location_uri(location: &str) -> String {
    let location = location.trim();
    if location.is_empty() {
        String::new()
    } else {
        crate::resource::to_uri(location)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_location_has_no_uri() {
        assert_eq!(location_uri(""), "");
        assert_eq!(location_uri("  "), "");
        assert_eq!(location_uri("https://example.com"), "https://example.com");
        assert_eq!(location_uri("/etc/os-release"), "file:///etc/os-release");
    }
}
