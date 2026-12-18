//! Everything that depends on the operating system: finding applications
//! for a content type and launching them.

use std::path::PathBuf;

// Pure Rust, used on every platform for `Exec` command line templates.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod desktop_entry;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub use linux::{
    applications_for, browsers, document_portal_real_path, is_default_for_web, os_release,
    set_default_for_web, show_in_folder,
};

#[cfg(not(target_os = "linux"))]
mod fallback;
#[cfg(not(target_os = "linux"))]
pub use fallback::{
    applications_for, browsers, document_portal_real_path, is_default_for_web, os_release,
    set_default_for_web, show_in_folder,
};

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
            #[cfg(target_os = "linux")]
            Launcher::Exec { .. } => linux::launch(self, None, &uri),
            #[cfg(not(target_os = "linux"))]
            Launcher::Exec { .. } => launch_exec(self, None, &uri),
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
        #[cfg(target_os = "linux")]
        return linux::launch(self, Some(action), &uri);
        #[cfg(not(target_os = "linux"))]
        return launch_exec(self, Some(action), &uri);
    }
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

/// Run an `Exec` template (Windows / macOS; Linux has its own launcher that
/// handles Flatpak and terminals).
#[cfg(not(target_os = "linux"))]
fn launch_exec(app: &App, action: Option<&AppAction>, uri: &str) -> Result<(), String> {
    let Launcher::Exec {
        exec, working_dir, ..
    } = &app.launcher
    else {
        return Err("Not an Exec launcher".into());
    };
    let exec = action.map(|a| &a.exec).unwrap_or(exec);
    let ctx = desktop_entry::ExecContext {
        uri,
        name: &app.name,
        icon_name: None,
        desktop_file: None,
    };
    let argv = desktop_entry::expand_exec(exec, &ctx)?;
    let (program, args) = argv.split_first().ok_or("Empty command line")?;
    let mut command = std::process::Command::new(program);
    command.args(args);
    if let Some(dir) = working_dir {
        command.current_dir(dir);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not run {program}: {err}"))
}

/// `/run/user/<uid>/doc/<id>/<name>`: a file exported by the document portal.
pub fn is_document_portal_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/run/user/") else {
        return false;
    };
    let Some((uid, rest)) = rest.split_once('/') else {
        return false;
    };
    if uid.is_empty() || !uid.bytes().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let Some(rest) = rest.strip_prefix("doc/") else {
        return false;
    };
    matches!(rest.split_once('/'), Some((a, b)) if !a.is_empty() && !b.is_empty())
}

/// A browser and its profiles, for the preferences window.
#[derive(Debug, Clone)]
pub struct Browser {
    pub app: App,
    /// `(target key, profile name)`
    pub profiles: Vec<(String, String)>,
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

    #[test]
    fn document_portal_paths() {
        assert!(is_document_portal_path("/run/user/1000/doc/abc/file.txt"));
        assert!(!is_document_portal_path("/run/user/abc/doc/abc/file.txt"));
        assert!(!is_document_portal_path("/run/user/1000/doc/abc"));
        assert!(!is_document_portal_path("/home/foo"));
    }
}
