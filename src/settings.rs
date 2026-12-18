//! Persistent user settings (replaces the GSettings schema).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::log;
use crate::APP_ID;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorScheme {
    #[default]
    System,
    Light,
    Dark,
}

/// How a browser with several profiles is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BrowserMode {
    /// One option per profile (ask which profile to use).
    #[default]
    Profiles,
    /// A single option, the browser picks the profile.
    BrowserOnly,
    /// Don't offer this browser.
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    /// Show the application (browser, profile, web app) name under its icon.
    pub show_app_names: bool,
    pub color_scheme: ColorScheme,
    /// Per browser (desktop id) profile mode.
    pub browsers: BTreeMap<String, BrowserMode>,
    /// Options (target keys, see `platform::App::key`) never offered.
    pub hidden: BTreeSet<String>,
    /// Open web links (http/https) directly with this target, without asking.
    /// `x-junction://` links always ask.
    pub web_default: Option<String>,
    /// Offer installed web apps (PWAs) for web links.
    pub show_web_apps: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_app_names: true,
            color_scheme: ColorScheme::default(),
            browsers: BTreeMap::new(),
            hidden: BTreeSet::new(),
            web_default: None,
            show_web_apps: false,
        }
    }
}

impl Settings {
    pub fn browser_mode(&self, desktop_id: &str) -> BrowserMode {
        self.browsers.get(desktop_id).copied().unwrap_or_default()
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join(APP_ID).join("settings.json"))
    }

    /// Load settings; missing or invalid files give the defaults.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                log::warn(&format!("Ignoring invalid {}: {err}", path.display()));
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        let result = (|| -> std::io::Result<()> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
            // Write atomically so a crash never leaves a truncated file.
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, json)?;
            std::fs::rename(&tmp, &path)
        })();
        if let Err(err) = result {
            log::warn(&format!("Could not save {}: {err}", path.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_names_shown_by_default() {
        assert!(Settings::default().show_app_names);
        assert!(
            serde_json::from_str::<Settings>("{}")
                .unwrap()
                .show_app_names
        );
        // An explicit choice is kept.
        let off: Settings = serde_json::from_str(r#"{"show-app-names":false}"#).unwrap();
        assert!(!off.show_app_names);
    }

    #[test]
    fn roundtrip_and_defaults() {
        let mut s = Settings {
            show_app_names: true,
            color_scheme: ColorScheme::Dark,
            ..Default::default()
        };
        s.browsers
            .insert("firefox.desktop".into(), BrowserMode::BrowserOnly);
        s.hidden.insert("firefox.desktop#abc.default".into());
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(
            json,
            r#"{"show-app-names":true,"color-scheme":"dark","browsers":{"firefox.desktop":"browser-only"},"hidden":["firefox.desktop#abc.default"],"web-default":null,"show-web-apps":false}"#
        );
        assert_eq!(s.browser_mode("firefox.desktop"), BrowserMode::BrowserOnly);
        assert_eq!(s.browser_mode("chrome.desktop"), BrowserMode::Profiles);
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
        assert_eq!(
            serde_json::from_str::<Settings>("{}").unwrap(),
            Settings::default()
        );
    }
}
