//! Browser profile and installed web app (PWA) detection.
//!
//! * Firefox family: legacy profiles from `profiles.ini` (what
//!   `about:profiles` shows) and the new profile manager's profile groups
//!   (`Profile Groups/*.sqlite`, what the toolbar profile menu shows).
//! * Chromium family: profiles from the `Local State` JSON file.
//! * Web apps: Chromium PWAs (`--app-id=` desktop files) and
//!   Firefox PWAs installed with `firefoxpwa`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::log;
use crate::platform::desktop_entry::{self, DesktopEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Firefox,
    Chromium,
}

/// A known browser and where its profiles live (paths relative to $HOME).
struct BrowserKind {
    family: Family,
    /// Desktop file ids without `.desktop`.
    ids: &'static [&'static str],
    dirs: &'static [&'static str],
    /// Flatpak app id when the browser runs sandboxed: its `~/.var/app/<id>/`
    /// is the sandbox's `~`.
    flatpak: Option<&'static str>,
}

const BROWSERS: &[BrowserKind] = &[
    // Firefox
    BrowserKind {
        family: Family::Firefox,
        ids: &[
            "firefox",
            "firefox-esr",
            "firefox-developer-edition",
            "firefox-nightly",
        ],
        dirs: &[".mozilla/firefox", ".config/mozilla/firefox"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["firefox_firefox"],
        dirs: &[
            "snap/firefox/common/.mozilla/firefox",
            "snap/firefox/common/.config/mozilla/firefox",
        ],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["org.mozilla.firefox"],
        dirs: &[
            ".var/app/org.mozilla.firefox/.mozilla/firefox",
            ".var/app/org.mozilla.firefox/config/mozilla/firefox",
        ],
        flatpak: Some("org.mozilla.firefox"),
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["librewolf"],
        dirs: &[".librewolf", ".config/librewolf/librewolf"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["io.gitlab.librewolf-community"],
        dirs: &[".var/app/io.gitlab.librewolf-community/.librewolf"],
        flatpak: Some("io.gitlab.librewolf-community"),
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["floorp"],
        dirs: &[".floorp"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["one.ablaze.floorp"],
        dirs: &[".var/app/one.ablaze.floorp/.floorp"],
        flatpak: Some("one.ablaze.floorp"),
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["zen", "zen-browser"],
        dirs: &[".zen", ".config/zen"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["app.zen_browser.zen"],
        dirs: &[".var/app/app.zen_browser.zen/.zen"],
        flatpak: Some("app.zen_browser.zen"),
    },
    BrowserKind {
        family: Family::Firefox,
        ids: &["waterfox"],
        dirs: &[".waterfox"],
        flatpak: None,
    },
    // Chromium
    BrowserKind {
        family: Family::Chromium,
        ids: &["google-chrome"],
        dirs: &[".config/google-chrome"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["google-chrome-beta"],
        dirs: &[".config/google-chrome-beta"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["google-chrome-unstable"],
        dirs: &[".config/google-chrome-unstable"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["com.google.Chrome"],
        dirs: &[".var/app/com.google.Chrome/config/google-chrome"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["chromium", "chromium-browser"],
        dirs: &[".config/chromium"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["chromium_chromium"],
        dirs: &["snap/chromium/common/chromium"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["org.chromium.Chromium"],
        dirs: &[".var/app/org.chromium.Chromium/config/chromium"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["io.github.ungoogled_software.ungoogled_chromium"],
        dirs: &[".var/app/io.github.ungoogled_software.ungoogled_chromium/config/chromium"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["brave-browser"],
        dirs: &[".config/BraveSoftware/Brave-Browser"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["brave_brave"],
        dirs: &["snap/brave/current/.config/BraveSoftware/Brave-Browser"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["com.brave.Browser"],
        dirs: &[".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &[
            "microsoft-edge",
            "microsoft-edge-beta",
            "microsoft-edge-dev",
        ],
        dirs: &[".config/microsoft-edge"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["com.microsoft.Edge"],
        dirs: &[".var/app/com.microsoft.Edge/config/microsoft-edge"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["vivaldi-stable", "vivaldi"],
        dirs: &[".config/vivaldi"],
        flatpak: None,
    },
    BrowserKind {
        family: Family::Chromium,
        ids: &["com.vivaldi.Vivaldi"],
        dirs: &[".var/app/com.vivaldi.Vivaldi/config/vivaldi"],
        flatpak: None,
    },
];

/// A browser profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Stable key, unique per browser (profile directory).
    pub key: String,
    pub name: String,
    /// Extra command line arguments that select the profile.
    pub args: Vec<String>,
    pub is_default: bool,
}

fn kind_for(desktop_id: &str) -> Option<&'static BrowserKind> {
    let id = desktop_id.strip_suffix(".desktop").unwrap_or(desktop_id);
    BROWSERS.iter().find(|kind| kind.ids.contains(&id))
}

/// The browser family of a desktop id, if it's a known browser.
pub fn family(desktop_id: &str) -> Option<Family> {
    kind_for(desktop_id).map(|k| k.family)
}

/// Profiles of the browser with the given desktop id.
pub fn profiles_for(desktop_id: &str) -> Vec<Profile> {
    let Some(kind) = kind_for(desktop_id) else {
        return Vec::new();
    };
    let home = crate::resource::home_dir();
    let mut profiles = Vec::new();
    for dir in kind.dirs {
        let root = home.join(dir);
        if !root.is_dir() {
            continue;
        }
        let found = match kind.family {
            Family::Firefox => {
                firefox_profiles(&root, kind.flatpak.map(|id| sandbox_mapper(&home, id)))
            }
            Family::Chromium => chromium_profiles(&root),
        };
        for profile in found {
            if !profiles.iter().any(|p: &Profile| p.key == profile.key) {
                profiles.push(profile);
            }
        }
    }
    profiles
}

/// Maps `~/.var/app/<id>/x` to `~/x`, the path seen inside the sandbox.
fn sandbox_mapper(home: &Path, flatpak_id: &str) -> impl Fn(&Path) -> PathBuf {
    let prefix = home.join(".var/app").join(flatpak_id);
    let home = home.to_owned();
    move |path: &Path| match path.strip_prefix(&prefix) {
        Ok(rest) => home.join(rest),
        Err(_) => path.to_owned(),
    }
}

// ----------------------------------------------------------------------------
// Firefox

/// Profiles from `profiles.ini` and from profile groups.
pub fn firefox_profiles(root: &Path, map_path: Option<impl Fn(&Path) -> PathBuf>) -> Vec<Profile> {
    let mut entries: Vec<(String, PathBuf, bool)> = Vec::new();

    if let Ok(text) = std::fs::read_to_string(root.join("profiles.ini")) {
        let (legacy, default_paths) = parse_profiles_ini(&text);
        for (name, path, relative, default) in legacy {
            let abs = if relative {
                root.join(&path)
            } else {
                PathBuf::from(&path)
            };
            let is_default = default || default_paths.contains(&path);
            entries.push((name, abs, is_default));
        }
    }

    // Profile groups (new profile manager). They take precedence: the GUI
    // name is what the user knows the profile as.
    for db in profile_group_dbs(root) {
        match read_profile_group(&db) {
            Ok(rows) => {
                for (name, path) in rows {
                    let path = PathBuf::from(&path);
                    let abs = if path.is_absolute() {
                        path
                    } else {
                        root.join(path)
                    };
                    match entries.iter_mut().find(|(_, p, _)| same_path(p, &abs)) {
                        Some(entry) => entry.0 = name,
                        None => entries.push((name, abs, false)),
                    }
                }
            }
            Err(err) => log::debug(&format!("{}: {err}", db.display())),
        }
    }

    entries
        .into_iter()
        .filter(|(_, path, _)| path.is_dir())
        .map(|(name, path, is_default)| {
            let launch_path = match &map_path {
                Some(map) => map(&path),
                None => path.clone(),
            };
            Profile {
                key: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone()),
                name,
                args: vec![
                    "--profile".to_owned(),
                    launch_path.to_string_lossy().into_owned(),
                ],
                is_default,
            }
        })
        .collect()
}

fn same_path(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(x), Ok(y)) if x == y
        )
}

/// `(name, path, is_relative, is_default)` of a `profiles.ini` profile.
pub type IniProfile = (String, String, bool, bool);

/// Returns the profiles and the default paths of `[Install…]` sections.
pub fn parse_profiles_ini(text: &str) -> (Vec<IniProfile>, HashSet<String>) {
    let key_file = desktop_entry::KeyFile::parse(text);
    let mut profiles = Vec::new();
    let mut install_defaults = HashSet::new();
    let mut groups = key_file.groups();
    groups.sort();
    for group in groups {
        if group.starts_with("Install") {
            if let Some(path) = key_file.string(&group, "Default") {
                install_defaults.insert(path);
            }
        } else if group.starts_with("Profile") {
            let (Some(name), Some(path)) = (
                key_file.string(&group, "Name"),
                key_file.string(&group, "Path"),
            ) else {
                continue;
            };
            let relative = key_file.raw(&group, "IsRelative").map(str::trim) != Some("0");
            profiles.push((name, path, relative, key_file.boolean(&group, "Default")));
        }
    }
    (profiles, install_defaults)
}

fn profile_group_dbs(root: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(root.join("Profile Groups")) else {
        return Vec::new();
    };
    let mut dbs: Vec<PathBuf> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("sqlite"))
        .collect();
    dbs.sort();
    dbs
}

/// `(name, path)` rows of a profile group database.
pub fn read_profile_group(db: &Path) -> Result<Vec<(String, String)>, rusqlite::Error> {
    use rusqlite::{Connection, OpenFlags};
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(db, flags)?;
    connection.busy_timeout(std::time::Duration::from_millis(200))?;
    let mut statement = connection.prepare("SELECT name, path FROM Profiles ORDER BY id")?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

// ----------------------------------------------------------------------------
// Chromium

pub fn chromium_profiles(root: &Path) -> Vec<Profile> {
    let Ok(text) = std::fs::read_to_string(root.join("Local State")) else {
        return Vec::new();
    };
    parse_local_state(&text)
        .into_iter()
        .filter(|(dir, _)| root.join(dir).is_dir())
        .map(|(dir, name)| Profile {
            is_default: dir == "Default",
            args: vec![format!("--profile-directory={dir}")],
            key: dir,
            name,
        })
        .collect()
}

/// `(directory, display name)` pairs from Chromium's `Local State`.
pub fn parse_local_state(text: &str) -> Vec<(String, String)> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(cache) = json
        .pointer("/profile/info_cache")
        .and_then(|v| v.as_object())
    else {
        return Vec::new();
    };
    let order: Vec<String> = json
        .pointer("/profile/profiles_order")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mut profiles: Vec<(String, String)> = cache
        .iter()
        .map(|(dir, info)| {
            let name = info
                .get("name")
                .and_then(|n| n.as_str())
                .filter(|n| !n.is_empty())
                .unwrap_or(dir)
                .to_owned();
            (dir.clone(), name)
        })
        .collect();
    profiles.sort_by_key(|(dir, _)| {
        (
            order.iter().position(|o| o == dir).unwrap_or(usize::MAX),
            dir.clone(),
        )
    });
    profiles
}

// ----------------------------------------------------------------------------
// Exec manipulation

/// Insert `args` before the location field code (or Flatpak's `@@u`
/// file-forwarding marker), so `firefox %u` becomes
/// `firefox --profile /p %u` and Flatpak wrappers keep working.
pub fn insert_exec_args(exec: &str, args: &[String]) -> String {
    let Ok(parts) = desktop_entry::split_exec(exec) else {
        return exec.to_owned();
    };
    let position = parts
        .iter()
        .position(|p| p.starts_with("@@") || desktop_entry::exec_takes_location(p))
        .unwrap_or(parts.len());
    let mut out: Vec<String> = parts[..position]
        .iter()
        .map(|p| desktop_entry::quote_arg(p))
        .collect();
    out.extend(args.iter().map(|a| desktop_entry::quote_arg(a)));
    out.extend(
        parts[position..]
            .iter()
            .map(|p| desktop_entry::quote_arg(p)),
    );
    out.join(" ")
}

// ----------------------------------------------------------------------------
// Web apps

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
                    strip_field_codes(&exec)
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

fn strip_field_codes(exec: &str) -> String {
    desktop_entry::split_exec(exec)
        .map(|parts| {
            parts
                .iter()
                .filter(|p| !(p.len() == 2 && p.starts_with('%')))
                .map(|p| desktop_entry::quote_arg(p))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|_| exec.to_owned())
}

/// `(ULID, scope)` of Firefox PWAs from firefoxpwa's config.
fn firefox_pwa_scopes() -> Vec<(String, String)> {
    let path = super::data_home().join("firefoxpwa/config.json");
    std::fs::read_to_string(path)
        .map(|text| parse_firefox_pwa_config(&text))
        .unwrap_or_default()
}

pub fn parse_firefox_pwa_config(text: &str) -> Vec<(String, String)> {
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

/// Whether a web app should be offered for `url`.
pub fn web_app_matches(app: &WebApp, url: &str) -> bool {
    match &app.scope {
        Some(scope) => url.starts_with(scope.as_str()),
        // Unknown scope (Chromium PWAs): offered for every web link.
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_ini() {
        let text = "\
[Install4F96D1932A9F858E]
Default=Profiles/work.abc
Locked=1

[Profile1]
Name=work
IsRelative=1
Path=Profiles/work.abc

[Profile0]
Name=default
IsRelative=1
Path=etsganq1.default
Default=1

[Profile2]
Name=external
IsRelative=0
Path=/mnt/profile

[General]
StartWithLastProfile=1
";
        let (profiles, defaults) = parse_profiles_ini(text);
        assert_eq!(
            profiles,
            vec![
                ("default".into(), "etsganq1.default".into(), true, true),
                ("work".into(), "Profiles/work.abc".into(), true, false),
                ("external".into(), "/mnt/profile".into(), false, false),
            ]
        );
        assert!(defaults.contains("Profiles/work.abc"));
    }

    #[test]
    fn firefox_profiles_from_disk() {
        let root = std::env::temp_dir().join(format!("junction-ff-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a.default")).unwrap();
        std::fs::create_dir_all(root.join("Profiles/b.gui")).unwrap();
        std::fs::write(
            root.join("profiles.ini"),
            "[Profile0]\nName=default\nIsRelative=1\nPath=a.default\nDefault=1\n\n[Profile1]\nName=gone\nIsRelative=1\nPath=missing\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("Profile Groups")).unwrap();
        {
            let db = rusqlite::Connection::open(root.join("Profile Groups/x.sqlite")).unwrap();
            db.execute_batch(
                "CREATE TABLE Profiles (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, name TEXT NOT NULL, avatar TEXT NOT NULL, themeId TEXT NOT NULL, themeFg TEXT NOT NULL, themeBg TEXT NOT NULL);
                 INSERT INTO Profiles VALUES (1, 'a.default', 'Personal', '', '', '', '');
                 INSERT INTO Profiles VALUES (2, 'Profiles/b.gui', 'Work', '', '', '', '');",
            )
            .unwrap();
        }
        let profiles = firefox_profiles(&root, None::<fn(&Path) -> PathBuf>);
        let names: Vec<_> = profiles
            .iter()
            .map(|p| (p.name.as_str(), p.key.as_str(), p.is_default))
            .collect();
        assert_eq!(
            names,
            [("Personal", "a.default", true), ("Work", "b.gui", false)]
        );
        assert_eq!(profiles[1].args[0], "--profile");
        assert!(profiles[1].args[1].ends_with("Profiles/b.gui"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sandbox_paths() {
        let map = sandbox_mapper(Path::new("/home/u"), "org.mozilla.firefox");
        assert_eq!(
            map(Path::new(
                "/home/u/.var/app/org.mozilla.firefox/.mozilla/firefox/x"
            )),
            Path::new("/home/u/.mozilla/firefox/x")
        );
        assert_eq!(map(Path::new("/elsewhere")), Path::new("/elsewhere"));
    }

    #[test]
    fn local_state() {
        let text = r#"{"profile":{"info_cache":{
            "Profile 1":{"name":"Work"},
            "Default":{"name":"Personal"},
            "Profile 2":{"name":""}
        },"profiles_order":["Default","Profile 2","Profile 1"]}}"#;
        assert_eq!(
            parse_local_state(text),
            vec![
                ("Default".into(), "Personal".into()),
                ("Profile 2".into(), "Profile 2".into()),
                ("Profile 1".into(), "Work".into()),
            ]
        );
        assert!(parse_local_state("not json").is_empty());
    }

    #[test]
    fn exec_insertion() {
        let args = vec!["--profile".to_owned(), "/home/u/my profile".to_owned()];
        assert_eq!(
            insert_exec_args("firefox %u", &args),
            r#"firefox --profile "/home/u/my profile" %u"#
        );
        assert_eq!(
            insert_exec_args(
                "/usr/bin/flatpak run --branch=stable --command=firefox --file-forwarding org.mozilla.firefox @@u %u @@",
                &args
            ),
            r#"/usr/bin/flatpak run --branch=stable --command=firefox --file-forwarding org.mozilla.firefox --profile "/home/u/my profile" @@u %u @@"#
        );
        assert_eq!(
            insert_exec_args("chrome", &["--profile-directory=Profile 1".to_owned()]),
            r#"chrome "--profile-directory=Profile 1""#
        );
        // Round trip through the Exec parser.
        let exec = insert_exec_args("sh -c \"echo $HOME\" %u", &args);
        assert_eq!(
            desktop_entry::split_exec(&exec).unwrap(),
            [
                "sh",
                "-c",
                "echo $HOME",
                "--profile",
                "/home/u/my profile",
                "%u"
            ]
        );
    }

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

    #[test]
    fn known_browsers() {
        assert_eq!(family("firefox.desktop"), Some(Family::Firefox));
        assert_eq!(family("firefox_firefox.desktop"), Some(Family::Firefox));
        assert_eq!(family("com.google.Chrome.desktop"), Some(Family::Chromium));
        assert_eq!(family("gedit.desktop"), None);
    }
}
