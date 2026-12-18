//! Installed web apps (PWAs).
//!
//! Chromium PWAs are `--app-id=` desktop files, Firefox ones are installed
//! with `firefoxpwa`.

use super::xdg::data_home;
use crate::platform::desktop_entry::{self, DesktopEntry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebApp {
    pub desktop_id: String,
    pub name: String,
    pub icon_name: Option<String>,
    /// `Exec` template that opens the web app at `%u`.
    pub exec: String,
    /// URL prefix the web app handles, when known.
    pub scope: Option<String>,
}

/// Installed web apps. `entries` are all desktop entries.
pub fn web_apps<'a>(
    entries: impl Iterator<Item = &'a DesktopEntry>,
    locales: &[String],
) -> Vec<WebApp> {
    let firefox_pwa_scopes = firefox_pwa_scopes();
    let mut apps: Vec<WebApp> = entries
        .filter(|e| e.is_application() && !e.is_hidden() && !e.flag("NoDisplay"))
        .filter_map(|entry| {
            let exec = entry.get("Exec")?;
            let name = entry.name(locales);
            let icon_name = entry.get("Icon");
            if exec.contains("--app-id=") {
                // Chromium PWA: chrome --profile-directory=Default --app-id=<id>
                let exec = format!(
                    "{} --app-launch-url-for-shortcuts-menu-item=%u",
                    desktop_entry::strip_field_codes(&exec)
                );
                return Some(WebApp {
                    desktop_id: entry.id.clone(),
                    name,
                    icon_name,
                    exec,
                    scope: None,
                });
            }
            // firefoxpwa site launch <ULID> [--protocol %u]
            let parts = desktop_entry::split_exec(&exec).ok()?;
            let launch = parts
                .windows(3)
                .position(|w| w[0].ends_with("firefoxpwa") && w[1] == "site" && w[2] == "launch")?
                + 2;
            let ulid = parts.get(launch + 1)?.clone();
            let program = parts.first()?.clone();
            let exec = format!(
                "{} site launch {} --url %u",
                desktop_entry::quote_arg(&program),
                desktop_entry::quote_arg(&ulid)
            );
            Some(WebApp {
                desktop_id: entry.id.clone(),
                name,
                icon_name,
                exec,
                scope: firefox_pwa_scopes
                    .iter()
                    .find(|(id, _)| *id == ulid)
                    .map(|(_, scope)| scope.clone()),
            })
        })
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Whether a web app should be offered for `url`.
pub fn web_app_matches(app: &WebApp, url: &str) -> bool {
    match &app.scope {
        Some(scope) => url.starts_with(scope.as_str()),
        // Unknown scope (Chromium PWAs): offered for every web link.
        None => true,
    }
}

/// `(ULID, scope)` of Firefox PWAs from firefoxpwa's config.
fn firefox_pwa_scopes() -> Vec<(String, String)> {
    let path = data_home().join("firefoxpwa/config.json");
    std::fs::read_to_string(path)
        .map(|text| parse_firefox_pwa_config(&text))
        .unwrap_or_default()
}

fn parse_firefox_pwa_config(text: &str) -> Vec<(String, String)> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(sites) = json.get("sites").and_then(|s| s.as_object()) else {
        return Vec::new();
    };
    sites
        .iter()
        .filter_map(|(ulid, site)| {
            let manifest = site.get("manifest")?;
            let scope = manifest
                .get("scope")
                .and_then(|s| s.as_str())
                .or_else(|| manifest.get("start_url").and_then(|s| s.as_str()))?;
            Some((ulid.clone(), scope.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn web_app_detection() {
        let mk = |id: &str, text: &str| DesktopEntry {
            id: id.into(),
            path: PathBuf::from(id),
            key_file: desktop_entry::KeyFile::parse(text),
            dir_rank: 0,
        };
        let entries = [
            mk(
                "chrome-abc-Default.desktop",
                "[Desktop Entry]\nType=Application\nName=YouTube\nExec=/opt/google/chrome/google-chrome --profile-directory=Default --app-id=abc\nIcon=chrome-abc-Default\n",
            ),
            mk(
                "FFPWA-01H.desktop",
                "[Desktop Entry]\nType=Application\nName=Element\nExec=/usr/bin/firefoxpwa site launch 01H --protocol %u\n",
            ),
            mk("gedit.desktop", "[Desktop Entry]\nType=Application\nName=Gedit\nExec=gedit %U\n"),
        ];
        let apps = web_apps(entries.iter(), &[]);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "Element");
        assert_eq!(apps[0].exec, "/usr/bin/firefoxpwa site launch 01H --url %u");
        assert_eq!(
            apps[1].exec,
            "/opt/google/chrome/google-chrome --profile-directory=Default --app-id=abc --app-launch-url-for-shortcuts-menu-item=%u"
        );

        let scopes = parse_firefox_pwa_config(
            r#"{"sites":{"01H":{"manifest":{"scope":"https://app.element.io/","start_url":"https://app.element.io/#/home"}}}}"#,
        );
        assert_eq!(
            scopes,
            [("01H".to_owned(), "https://app.element.io/".to_owned())]
        );
        let app = WebApp {
            scope: Some("https://app.element.io/".into()),
            ..apps[0].clone()
        };
        assert!(web_app_matches(&app, "https://app.element.io/#/room"));
        assert!(!web_app_matches(&app, "https://example.com/"));
    }
}
