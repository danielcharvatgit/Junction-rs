//! Known browsers and their profiles.

mod chromium;
mod firefox;

use std::path::{Path, PathBuf};

use super::xdg::config_home;
use crate::platform::desktop_entry;
use crate::platform::{App, Launcher};
use crate::resource::home_dir;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Firefox,
    Chromium,
}

/// How a browser was installed. It decides where the profiles are; the
/// desktop file id alone doesn't tell: both the Flatpak and the deb package
/// of Chrome install `com.google.Chrome.desktop`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Packaging {
    Native,
    Snap,
    Flatpak,
}

/// A known browser. Desktop file ids are without `.desktop`.
struct Kind {
    family: Family,
    native: &'static [&'static str],
    /// Desktop file id and profile folders (relative to `~/snap`).
    snap: Option<(&'static str, &'static [&'static str])>,
    /// Flatpak application id, also its desktop file id.
    flatpak: Option<&'static str>,
    /// Profile folders relative to the home directory. A Flatpak has them in
    /// `~/.var/app/<id>`.
    home: &'static [&'static str],
    /// Profile folders relative to `$XDG_CONFIG_HOME`. A Flatpak has them in
    /// `~/.var/app/<id>/config`.
    config: &'static [&'static str],
}

const NONE: Kind = Kind {
    family: Family::Chromium,
    native: &[],
    snap: None,
    flatpak: None,
    home: &[],
    config: &[],
};

const KINDS: &[Kind] = &[
    // Firefox
    Kind {
        family: Family::Firefox,
        native: &[
            "firefox",
            "firefox-esr",
            "firefox-developer-edition",
            "firefox-nightly",
            "org.mozilla.firefox",
        ],
        snap: Some((
            "firefox_firefox",
            &[
                "firefox/common/.mozilla/firefox",
                "firefox/common/.config/mozilla/firefox",
            ],
        )),
        flatpak: Some("org.mozilla.firefox"),
        home: &[".mozilla/firefox"],
        config: &["mozilla/firefox"],
    },
    Kind {
        family: Family::Firefox,
        native: &["librewolf"],
        flatpak: Some("io.gitlab.librewolf-community"),
        home: &[".librewolf"],
        config: &["librewolf/librewolf"],
        ..NONE
    },
    Kind {
        family: Family::Firefox,
        native: &["floorp"],
        flatpak: Some("one.ablaze.floorp"),
        home: &[".floorp"],
        ..NONE
    },
    Kind {
        family: Family::Firefox,
        native: &["zen", "zen-browser"],
        flatpak: Some("app.zen_browser.zen"),
        home: &[".zen"],
        config: &["zen"],
        ..NONE
    },
    Kind {
        family: Family::Firefox,
        native: &["waterfox"],
        flatpak: Some("net.waterfox.waterfox"),
        home: &[".waterfox"],
        ..NONE
    },
    // Chromium
    Kind {
        native: &["google-chrome", "com.google.Chrome"],
        flatpak: Some("com.google.Chrome"),
        config: &["google-chrome"],
        ..NONE
    },
    Kind {
        native: &["google-chrome-beta", "com.google.Chrome.beta"],
        config: &["google-chrome-beta"],
        ..NONE
    },
    Kind {
        native: &["google-chrome-unstable", "com.google.Chrome.unstable"],
        config: &["google-chrome-unstable"],
        ..NONE
    },
    Kind {
        native: &["chromium", "chromium-browser", "org.chromium.Chromium"],
        snap: Some(("chromium_chromium", &["chromium/common/chromium"])),
        flatpak: Some("org.chromium.Chromium"),
        config: &["chromium"],
        ..NONE
    },
    Kind {
        flatpak: Some("io.github.ungoogled_software.ungoogled_chromium"),
        config: &["chromium"],
        ..NONE
    },
    Kind {
        native: &["brave-browser", "brave", "com.brave.Browser"],
        snap: Some((
            "brave_brave",
            &["brave/current/.config/BraveSoftware/Brave-Browser"],
        )),
        flatpak: Some("com.brave.Browser"),
        config: &["BraveSoftware/Brave-Browser"],
        ..NONE
    },
    Kind {
        native: &["brave-browser-beta", "com.brave.Browser.beta"],
        config: &["BraveSoftware/Brave-Browser-Beta"],
        ..NONE
    },
    Kind {
        native: &["brave-browser-nightly", "com.brave.Browser.nightly"],
        config: &["BraveSoftware/Brave-Browser-Nightly"],
        ..NONE
    },
    Kind {
        native: &["microsoft-edge", "com.microsoft.Edge"],
        flatpak: Some("com.microsoft.Edge"),
        config: &["microsoft-edge"],
        ..NONE
    },
    Kind {
        native: &["microsoft-edge-beta", "com.microsoft.Edge.beta"],
        config: &["microsoft-edge-beta"],
        ..NONE
    },
    Kind {
        native: &["microsoft-edge-dev", "com.microsoft.Edge.dev"],
        config: &["microsoft-edge-dev"],
        ..NONE
    },
    Kind {
        native: &["vivaldi-stable", "vivaldi"],
        flatpak: Some("com.vivaldi.Vivaldi"),
        config: &["vivaldi"],
        ..NONE
    },
];

/// Find a browser by its desktop file id and `Exec` template.
fn identify(desktop_id: &str, exec: &str) -> Option<(&'static Kind, Packaging)> {
    let id = desktop_id.strip_suffix(".desktop").unwrap_or(desktop_id);
    let by_flatpak_id = |id: &str| {
        let kind = KINDS.iter().find(|kind| kind.flatpak == Some(id))?;
        Some((kind, Packaging::Flatpak))
    };
    let by_desktop_id = KINDS
        .iter()
        .find_map(|kind| {
            if kind.native.contains(&id) {
                Some((kind, Packaging::Native))
            } else if kind.snap.is_some_and(|(snap_id, _)| snap_id == id) {
                Some((kind, Packaging::Snap))
            } else {
                None
            }
        })
        // A Flatpak started by a wrapper script.
        .or_else(|| by_flatpak_id(id))?;
    match flatpak_run_args(exec) {
        // Also a native desktop file changed to run the Flatpak. The id may
        // have a branch: `<id>//stable`.
        Some(args) => args
            .iter()
            .find_map(|arg| by_flatpak_id(arg.split('/').next().unwrap_or(arg))),
        None => Some(by_desktop_id),
    }
}

/// The arguments of `[env [-u NAME] [VAR=value]…] flatpak … run …`, `None` for
/// other programs.
fn flatpak_run_args(exec: &str) -> Option<Vec<String>> {
    let parts = desktop_entry::split_exec(exec).ok()?;
    let is = |part: &str, name: &str| part.rsplit('/').next() == Some(name);
    let mut parts = parts.into_iter().peekable();
    if parts.next_if(|p| is(p, "env")).is_some() {
        while let Some(option) = parts.next_if(|p| p.starts_with('-') || p.contains('=')) {
            if option == "-u" {
                parts.next();
            }
        }
    }
    if !is(&parts.next()?, "flatpak") {
        return None;
    }
    Some(parts.skip_while(|p| p != "run").skip(1).collect())
}

fn identify_app(app: &App) -> Option<(&'static Kind, Packaging)> {
    match &app.launcher {
        Launcher::Exec { exec, .. } => identify(&app.id, exec),
        Launcher::SystemDefault => None,
    }
}

/// Whether the application is a browser whose profiles can be detected.
pub fn is_known(app: &App) -> bool {
    identify_app(app).is_some()
}

/// Profiles of a browser; empty for other applications.
pub fn profiles_for(app: &App) -> Vec<Profile> {
    identify_app(app)
        .map(|(kind, packaging)| profiles_in(kind, packaging, &home_dir(), &config_home()))
        .unwrap_or_default()
}

/// Every folder the browser may keep its profiles in.
fn profile_roots(kind: &Kind, packaging: Packaging, home: &Path, config: &Path) -> Vec<PathBuf> {
    let (home, config) = match (packaging, kind.snap, kind.flatpak) {
        (Packaging::Snap, Some((_, dirs)), _) => {
            return dirs.iter().map(|dir| home.join("snap").join(dir)).collect()
        }
        (Packaging::Flatpak, _, Some(id)) => {
            let data = flatpak_data(home, id);
            (data.clone(), data.join("config"))
        }
        _ => (home.to_owned(), config.to_owned()),
    };
    let in_home = kind.home.iter().map(|dir| home.join(dir));
    let in_config = kind.config.iter().map(|dir| config.join(dir));
    in_home.chain(in_config).collect()
}

fn profiles_in(kind: &Kind, packaging: Packaging, home: &Path, config: &Path) -> Vec<Profile> {
    let mut profiles: Vec<Profile> = Vec::new();
    for root in profile_roots(kind, packaging, home, config) {
        let found = match kind.family {
            Family::Firefox => firefox::profiles(&root, |path| match kind.flatpak {
                Some(id) if packaging == Packaging::Flatpak => sandbox_path(home, id, path),
                _ => path.to_owned(),
            }),
            Family::Chromium => chromium::profiles(&root),
        };
        for profile in found {
            if !profiles.iter().any(|p| p.key == profile.key) {
                profiles.push(profile);
            }
        }
    }
    profiles
}

/// `~/.var/app/<id>`
fn flatpak_data(home: &Path, id: &str) -> PathBuf {
    home.join(".var/app").join(id)
}

/// The path a Flatpak browser knows its own file by. Persistent dot folders
/// (`~/.var/app/<id>/.mozilla`) appear directly in its home directory, while
/// `config`, `data` and `cache` keep their host path inside the sandbox.
fn sandbox_path(home: &Path, id: &str, path: &Path) -> PathBuf {
    match path.strip_prefix(flatpak_data(home, id)) {
        Ok(rest) if rest.to_string_lossy().starts_with('.') => home.join(rest),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::linux::test_dir::TestDir;

    const CHROME_FLATPAK: &str = "/usr/bin/flatpak run --branch=stable --command=/app/bin/chrome \
                                  --file-forwarding com.google.Chrome @@u %U @@";

    fn packaging(id: &str, exec: &str) -> Option<(Family, Packaging)> {
        identify(id, exec).map(|(kind, packaging)| (kind.family, packaging))
    }

    #[test]
    fn known_browsers() {
        use {Family::*, Packaging::*};
        for (id, exec, expected) in [
            ("firefox.desktop", "firefox %u", Some((Firefox, Native))),
            (
                "firefox_firefox.desktop",
                "/snap/bin/firefox %u",
                Some((Firefox, Snap)),
            ),
            (
                "com.google.Chrome.desktop",
                CHROME_FLATPAK,
                Some((Chromium, Flatpak)),
            ),
            (
                "com.google.Chrome.desktop",
                "/usr/bin/google-chrome-stable %U",
                Some((Chromium, Native)),
            ),
            (
                "com.brave.Browser.desktop",
                "flatpak run com.brave.Browser @@u %U @@",
                Some((Chromium, Flatpak)),
            ),
            (
                "com.brave.Browser.desktop",
                "/usr/bin/brave-browser-stable %U",
                Some((Chromium, Native)),
            ),
            (
                "com.vivaldi.Vivaldi.desktop",
                "my-wrapper %U",
                Some((Chromium, Flatpak)),
            ),
            // Only the program decides, not some argument.
            (
                "floorp.desktop",
                "/bin/true --log /home/u/flatpak run %u",
                Some((Firefox, Native)),
            ),
            // A native desktop file overridden to run the Flatpak.
            (
                "firefox.desktop",
                "env A=b /usr/bin/flatpak run --branch=stable org.mozilla.firefox %u",
                Some((Firefox, Flatpak)),
            ),
            (
                "com.google.Chrome.desktop",
                "flatpak run com.google.Chrome//stable %U",
                Some((Chromium, Flatpak)),
            ),
            (
                "com.google.Chrome.desktop",
                "env -i -u X A=b flatpak run --command chrome com.google.Chrome %U",
                Some((Chromium, Flatpak)),
            ),
            ("gedit.desktop", "gedit %U", None),
            (
                "org.gnome.gedit.desktop",
                "flatpak run org.gnome.gedit",
                None,
            ),
        ] {
            assert_eq!(packaging(id, exec), expected, "{id}: {exec}");
        }
    }

    #[test]
    fn folders_per_packaging() {
        let roots = |id: &str, exec: &str| {
            let (kind, packaging) = identify(id, exec).unwrap();
            profile_roots(kind, packaging, Path::new("/h"), Path::new("/xdg"))
        };
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            roots("firefox.desktop", "firefox %u"),
            paths(&["/h/.mozilla/firefox", "/xdg/mozilla/firefox"])
        );
        assert_eq!(
            roots(
                "org.mozilla.firefox.desktop",
                "flatpak run org.mozilla.firefox"
            ),
            paths(&[
                "/h/.var/app/org.mozilla.firefox/.mozilla/firefox",
                "/h/.var/app/org.mozilla.firefox/config/mozilla/firefox"
            ])
        );
        assert_eq!(
            roots("chromium_chromium.desktop", "/snap/bin/chromium %U"),
            paths(&["/h/snap/chromium/common/chromium"])
        );
        assert_eq!(
            roots("com.google.Chrome.desktop", "google-chrome-stable %U"),
            paths(&["/xdg/google-chrome"])
        );
        assert_eq!(
            roots("com.google.Chrome.desktop", CHROME_FLATPAK),
            paths(&["/h/.var/app/com.google.Chrome/config/google-chrome"])
        );
        assert_eq!(
            roots("microsoft-edge-beta.desktop", "microsoft-edge-beta %U"),
            paths(&["/xdg/microsoft-edge-beta"])
        );
    }

    #[test]
    fn chromium_profiles_of_every_packaging() {
        let dir = TestDir::new();
        let config = dir.path().join("cfg");
        for (id, exec, root) in [
            (
                "com.google.Chrome.desktop",
                "/usr/bin/google-chrome-stable %U",
                "cfg/google-chrome",
            ),
            (
                "com.google.Chrome.desktop",
                CHROME_FLATPAK,
                ".var/app/com.google.Chrome/config/google-chrome",
            ),
            (
                "brave-browser.desktop",
                "brave-browser-stable %U",
                "cfg/BraveSoftware/Brave-Browser",
            ),
            (
                "com.brave.Browser.desktop",
                "flatpak run com.brave.Browser @@u %U @@",
                ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
            ),
            (
                "chromium_chromium.desktop",
                "/snap/bin/chromium %U",
                "snap/chromium/common/chromium",
            ),
        ] {
            // The folder names the installation, so that a mix-up is noticed.
            let state = format!(
                r#"{{"profile":{{"info_cache":{{"Default":{{"name":"{root}"}},"Profile 1":{{"name":"Work"}}}}}}}}"#
            );
            dir.write(&format!("{root}/Local State"), state.as_bytes());
            dir.write(&format!("{root}/Default/Preferences"), b"{}");
            dir.write(&format!("{root}/Profile 1/Preferences"), b"{}");
            let (kind, packaging) = identify(id, exec).unwrap();
            let profiles = profiles_in(kind, packaging, dir.path(), &config);
            let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names, [root, "Work"], "{id}: {exec}");
            assert_eq!(profiles[1].args, ["--profile-directory=Profile 1"]);
        }
    }

    #[test]
    fn sandbox_paths() {
        let map =
            |path: &str| sandbox_path(Path::new("/home/u"), "org.mozilla.firefox", Path::new(path));
        assert_eq!(
            map("/home/u/.var/app/org.mozilla.firefox/.mozilla/firefox/x"),
            Path::new("/home/u/.mozilla/firefox/x")
        );
        // Mounted at the same place in the sandbox.
        let config = "/home/u/.var/app/org.mozilla.firefox/config/mozilla/firefox/x";
        assert_eq!(map(config), Path::new(config));
        assert_eq!(map("/elsewhere"), Path::new("/elsewhere"));
    }
}
