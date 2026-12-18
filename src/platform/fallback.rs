//! Windows / macOS: minimal support.
//!
//! Web links are offered to the installed browsers (Windows: browsers
//! registered under `StartMenuInternet`; macOS: well-known browser apps).
//! Everything else opens with the system default application.
//! Junction itself is never offered, so being the default browser can't loop.
// TODO: enumerate handlers for files (Windows: OpenWithProgids, macOS:
// LSCopyApplicationURLsForURL) and browser profiles.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::desktop_entry::{self, quote_arg};
use super::{is_web_type, App, AppAction, Browser, Launcher};
use crate::settings::Settings;

fn system_default() -> App {
    App {
        id: "system-default".into(),
        key: "system-default".into(),
        name: "Default Application".into(),
        subtitle: None,
        icon: None,
        actions: Vec::new(),
        launcher: Launcher::SystemDefault,
    }
}

pub fn applications_for(content_type: &str, _location: &str, settings: &Settings) -> Vec<App> {
    let mut apps: Vec<App> = if is_web_type(content_type) {
        installed_browsers()
    } else {
        Vec::new()
    };
    // For web links the system default may be Junction itself: never fall
    // back to it there.
    if apps.is_empty() && !is_web_type(content_type) {
        apps.push(system_default());
    }
    apps.retain(|app| !settings.hidden.contains(&app.key));
    apps
}

pub fn browsers() -> Vec<Browser> {
    installed_browsers()
        .into_iter()
        .map(|app| Browser {
            app,
            profiles: Vec::new(),
        })
        .collect()
}

pub fn show_in_folder(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // explorer returns exit code 1 even on success: don't check it.
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let parent = path.parent().unwrap_or(path);
        open::that_detached(parent).map_err(|e| e.to_string())
    }
}

/// Setting the default browser needs the system settings UI on these
/// platforms; open it.
pub fn set_default_for_web() -> bool {
    #[cfg(target_os = "windows")]
    return open::that_detached("ms-settings:defaultapps").is_ok();
    #[cfg(not(target_os = "windows"))]
    false
}

/// Whether Junction is the default handler for web links (http and https).
pub fn is_default_for_web() -> bool {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let prog_ids: Vec<Option<String>> = ["http", "https"]
            .iter()
            .map(|scheme| {
                RegKey::predef(HKEY_CURRENT_USER)
                    .open_subkey(format!(
                        r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}\UserChoice"
                    ))
                    .and_then(|k| k.get_value::<String, _>("ProgId"))
                    .ok()
            })
            .collect();
        is_junction_prog_ids(&prog_ids)
    }
    #[cfg(not(target_os = "windows"))]
    false
}

/// Whether a `StartMenuInternet` key is Junction itself. Installing over
/// 1.13.1 leaves its "Junction" key, which points at the same program.
#[cfg(any(windows, test))]
fn is_own_client(id: &str) -> bool {
    ["junction-rs", "Junction"]
        .iter()
        .any(|own| id.eq_ignore_ascii_case(own))
}

/// ProgId registered by the Windows installer (packaging/windows/junction-rs.iss.in).
#[allow(dead_code)]
const WINDOWS_PROG_ID: &str = "JunctionRsURL";

#[allow(dead_code)]
fn is_junction_prog_ids(prog_ids: &[Option<String>]) -> bool {
    !prog_ids.is_empty()
        && prog_ids
            .iter()
            .all(|p| p.as_deref() == Some(WINDOWS_PROG_ID))
}

pub fn document_portal_real_path(_path: &str) -> Option<String> {
    None
}

pub fn os_release() -> HashMap<String, String> {
    HashMap::from([("NAME".to_owned(), std::env::consts::OS.to_owned())])
}

pub fn flatpak_version() -> Option<String> {
    None
}

/// Run an `Exec` template.
pub fn launch(app: &App, action: Option<&AppAction>, uri: &str) -> Result<(), String> {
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

/// Build an app whose launcher runs `program args… <url>`.
#[allow(dead_code)]
fn command_app(id: &str, name: &str, program: &str, args: &[&str], icon: Option<PathBuf>) -> App {
    let mut exec = vec![quote_arg(program)];
    exec.extend(args.iter().map(|a| quote_arg(a)));
    exec.push("%u".to_owned());
    App {
        id: id.to_owned(),
        key: id.to_owned(),
        name: name.to_owned(),
        subtitle: None,
        icon,
        actions: Vec::new(),
        launcher: Launcher::Exec {
            exec: exec.join(" "),
            desktop_file: None,
            icon_name: None,
            terminal: false,
            working_dir: None,
        },
    }
}

#[cfg(target_os = "windows")]
fn installed_browsers() -> Vec<App> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let mut apps: Vec<App> = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let Ok(clients) = RegKey::predef(hive).open_subkey(r"SOFTWARE\Clients\StartMenuInternet")
        else {
            continue;
        };
        for id in clients.enum_keys().flatten() {
            if is_own_client(&id) || apps.iter().any(|a| a.id == id) {
                continue;
            }
            let Ok(client) = clients.open_subkey(&id) else {
                continue;
            };
            let name: String = client.get_value("").unwrap_or_else(|_| id.clone());
            let Ok(command) = client
                .open_subkey(r"shell\open\command")
                .and_then(|k| k.get_value::<String, _>(""))
            else {
                continue;
            };
            // The command is usually just the quoted executable path.
            let program = windows_program(&command);
            if !Path::new(&program).exists() {
                continue;
            }
            apps.push(command_app(&id, &name, &program, &[], None));
        }
    }
    apps
}

/// `"C:\Program Files\X\x.exe" --arg` -> `C:\Program Files\X\x.exe`
#[allow(dead_code)]
fn windows_program(command: &str) -> String {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest).to_owned(),
        None => command.split(' ').next().unwrap_or(command).to_owned(),
    }
}

#[cfg(target_os = "macos")]
fn installed_browsers() -> Vec<App> {
    const BROWSERS: &[(&str, &str)] = &[
        ("com.apple.Safari", "Safari"),
        ("com.google.Chrome", "Google Chrome"),
        ("org.mozilla.firefox", "Firefox"),
        ("com.microsoft.edgemac", "Microsoft Edge"),
        ("com.brave.Browser", "Brave Browser"),
        ("org.chromium.Chromium", "Chromium"),
        ("com.vivaldi.Vivaldi", "Vivaldi"),
        ("com.operasoftware.Opera", "Opera"),
        ("app.zen-browser.zen", "Zen"),
        ("org.mozilla.librewolf", "LibreWolf"),
        ("company.thebrowser.Browser", "Arc"),
    ];
    let home = crate::resource::home_dir();
    BROWSERS
        .iter()
        .filter_map(|(id, name)| {
            let bundle = [
                PathBuf::from("/Applications"),
                PathBuf::from("/System/Applications"),
                PathBuf::from("/System/Volumes/Preboot/Cryptexes/App/System/Applications"),
                home.join("Applications"),
            ]
            .into_iter()
            .map(|dir| dir.join(format!("{name}.app")))
            .find(|path| path.is_dir())?;
            Some(command_app(
                id,
                name,
                "open",
                &["-a", &bundle.to_string_lossy()],
                None,
            ))
        })
        .collect()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn installed_browsers() -> Vec<App> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_browser_registrations_are_not_offered() {
        assert!(is_own_client("junction-rs"));
        assert!(is_own_client("junction"));
        assert!(!is_own_client("Firefox-308046B0AF4A39CB"));
    }

    #[test]
    fn junction_prog_ids() {
        let me = || Some("JunctionRsURL".to_owned());
        assert!(is_junction_prog_ids(&[me(), me()]));
        assert!(!is_junction_prog_ids(&[
            me(),
            Some("ChromeHTML".to_owned())
        ]));
        assert!(!is_junction_prog_ids(&[me(), None]));
        assert!(!is_junction_prog_ids(&[]));
    }

    #[test]
    fn windows_programs() {
        assert_eq!(
            windows_program(r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint"#),
            r"C:\Program Files\Mozilla Firefox\firefox.exe"
        );
        assert_eq!(windows_program(r"C:\x\chrome.exe"), r"C:\x\chrome.exe");
    }
}
