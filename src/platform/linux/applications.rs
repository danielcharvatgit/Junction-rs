//! Which applications, browser profiles and web apps can open a resource.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::browsers::{self, Profile};
use super::icons::IconFinder;
use super::mime::{Associations, MimeDb};
use super::process::find_program;
use super::web_apps;
use super::xdg::{config_dirs, current_desktops, data_dirs};
use super::SELF_DESKTOP_ID;
use crate::platform::desktop_entry::{self, DesktopEntry};
use crate::platform::{is_web_type, App, AppAction, Browser, Launcher};
use crate::settings::{BrowserMode, Settings};

const EXCLUDED_APPS: &[&str] = &[
    // Exclude self for obvious reason
    SELF_DESKTOP_ID,
    // The original Junction
    "re.sonny.Junction.desktop",
    // Braus is similar to Junction
    "com.properlypurple.braus.desktop",
    // SpaceFM handles urls for some reason
    // https://github.com/properlypurple/braus/issues/26
    "spacefm.desktop",
];

/// All application desktop entries, keyed by desktop id. Entries in more
/// important directories shadow the others.
fn desktop_entries() -> HashMap<String, DesktopEntry> {
    let mut entries = HashMap::new();
    for (rank, dir) in data_dirs().into_iter().enumerate() {
        let apps = dir.join("applications");
        collect_desktop_files(&apps, &apps, rank, &mut entries);
    }
    entries
}

fn collect_desktop_files(
    root: &Path,
    dir: &Path,
    rank: usize,
    out: &mut HashMap<String, DesktopEntry>,
) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = read_dir.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_desktop_files(root, &path, rank, out);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }
        // Desktop file id: path relative to applications/, '/' -> '-'.
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let id = relative.to_string_lossy().replace('/', "-");
        if out.contains_key(&id) {
            continue;
        }
        if let Some(entry) = DesktopEntry::load(id.clone(), path, rank) {
            out.insert(id, entry);
        }
    }
}

/// The options to offer for a resource: applications, expanded into
/// browser profiles and web apps according to the settings.
pub fn applications_for(content_type: &str, location: &str, settings: &Settings) -> Vec<App> {
    let entries = desktop_entries();
    let mut apps = Vec::new();
    for app in base_applications(content_type, &entries) {
        if !browsers::is_known(&app) {
            apps.push(app);
            continue;
        }
        match settings.browser_mode(&app.id) {
            BrowserMode::Hidden => {}
            BrowserMode::BrowserOnly => apps.push(app),
            BrowserMode::Profiles => {
                let profiles = browsers::profiles_for(&app);
                if profiles.len() < 2 {
                    apps.push(app);
                } else {
                    apps.extend(profiles.iter().map(|p| profile_app(&app, p)));
                }
            }
        }
    }

    if settings.show_web_apps && is_web_type(content_type) {
        let locales = desktop_entry::current_locales();
        let icons = IconFinder::new(data_dirs());
        apps.extend(
            web_apps::web_apps(entries.values(), &locales)
                .into_iter()
                .filter(|web_app| web_apps::web_app_matches(web_app, location))
                .map(|web_app| App {
                    key: format!("webapp:{}", web_app.desktop_id),
                    icon: web_app.icon_name.as_deref().and_then(|i| icons.find(i)),
                    actions: Vec::new(),
                    launcher: Launcher::Exec {
                        exec: web_app.exec,
                        desktop_file: entries.get(&web_app.desktop_id).map(|e| e.path.clone()),
                        icon_name: web_app.icon_name,
                        terminal: false,
                        working_dir: None,
                    },
                    id: web_app.desktop_id,
                    name: web_app.name,
                    subtitle: Some("Web App".to_owned()),
                }),
        );
    }

    apps.retain(|app| !settings.hidden.contains(&app.key));
    apps
}

/// Installed web browsers and their profiles.
pub fn browsers() -> Vec<Browser> {
    let entries = desktop_entries();
    base_applications("x-scheme-handler/https", &entries)
        .into_iter()
        .map(|app| {
            let profiles = if browsers::is_known(&app) {
                browsers::profiles_for(&app)
                    .into_iter()
                    .map(|p| (format!("{}#{}", app.id, p.key), p.name))
                    .collect()
            } else {
                Vec::new()
            };
            Browser { app, profiles }
        })
        .collect()
}

/// One browser profile as an option of its own.
fn profile_app(browser: &App, profile: &Profile) -> App {
    let mut app = browser.clone();
    app.key = format!("{}#{}", browser.id, profile.key);
    app.subtitle = Some(profile.name.clone());
    if let Launcher::Exec { exec, .. } = &mut app.launcher {
        *exec = desktop_entry::insert_exec_args(exec, &profile.args);
    }
    for action in &mut app.actions {
        action.exec = desktop_entry::insert_exec_args(&action.exec, &profile.args);
    }
    app
}

/// Applications that can handle `content_type`, best first.
/// Port of `g_app_info_get_recommended_for_type()` + the filter in window.js.
fn base_applications(content_type: &str, entries: &HashMap<String, DesktopEntry>) -> Vec<App> {
    let associations = Associations::load(&config_dirs(), &data_dirs(), &current_desktops());
    let mime_db = MimeDb::load(&data_dirs());
    let ids = recommended_ids(content_type, entries, &associations, &mime_db);

    let desktops = current_desktops();
    let locales = desktop_entry::current_locales();
    let icons = IconFinder::new(data_dirs());

    ids.into_iter()
        .filter_map(|id| entries.get(&id))
        .filter(|entry| !EXCLUDED_APPS.contains(&entry.id.as_str()))
        .filter(|entry| entry.should_show(&desktops) && entry.try_exec_ok(find_program))
        .map(|entry| app_from_entry(entry, &locales, &icons))
        .collect()
}

fn recommended_ids(
    content_type: &str,
    entries: &HashMap<String, DesktopEntry>,
    associations: &Associations,
    mime_db: &MimeDb,
) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |id: &str, ids: &mut Vec<String>| {
        if seen.insert(id.to_owned()) {
            ids.push(id.to_owned());
        }
    };

    for mime_type in mime_db.with_parents(content_type) {
        let removed = associations.removed(&mime_type);
        let usable = |id: &&String| {
            !removed.contains(*id)
                && entries
                    .get(*id)
                    .is_some_and(|e| e.is_application() && !e.is_hidden())
        };
        for id in associations.defaults(&mime_type).iter().filter(usable) {
            push(id, &mut ids);
        }
        for id in associations.added(&mime_type).iter().filter(usable) {
            push(id, &mut ids);
        }
        let mut supporting: Vec<(usize, &String)> = entries
            .iter()
            .filter(|(_, e)| e.is_application() && !e.is_hidden())
            .filter(|(_, e)| {
                e.mime_types()
                    .iter()
                    .any(|m| mime_db.unalias(m) == mime_type)
            })
            .filter(|(id, _)| usable(id))
            .map(|(id, e)| (e.dir_rank, id))
            .collect();
        // Like GIO: by data directory, then by id.
        supporting.sort();
        for (_, id) in supporting {
            push(id, &mut ids);
        }
    }
    ids
}

fn app_from_entry(entry: &DesktopEntry, locales: &[String], icons: &IconFinder) -> App {
    let icon_name = entry.get("Icon");
    let icon = icon_name.as_deref().and_then(|name| icons.find(name));
    let actions = entry
        .uri_actions(locales)
        .into_iter()
        .map(|(id, name, exec)| AppAction { id, name, exec })
        .collect();
    App {
        id: entry.id.clone(),
        key: entry.id.clone(),
        name: entry.name(locales),
        subtitle: None,
        icon,
        actions,
        launcher: Launcher::Exec {
            exec: entry.get("Exec").unwrap_or_default(),
            desktop_file: Some(entry.path.clone()),
            icon_name,
            terminal: entry.flag("Terminal"),
            working_dir: entry
                .get("Path")
                .filter(|p| !p.is_empty())
                .map(PathBuf::from),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommendation_order() {
        let mk = |id: &str, mime: &str, dir_rank: usize| {
            let text = format!(
                "[Desktop Entry]\nType=Application\nName={id}\nExec={id} %u\nMimeType={mime}\n"
            );
            let key_file = desktop_entry::KeyFile::parse(&text);
            (
                id.to_owned(),
                DesktopEntry {
                    id: id.to_owned(),
                    path: PathBuf::from(format!("/apps/{id}")),
                    key_file,
                    dir_rank,
                },
            )
        };
        let entries: HashMap<_, _> = [
            mk("a.desktop", "text/plain;", 0),
            mk("b.desktop", "text/x-rust;", 0),
            mk("c.desktop", "text/plain;", 0),
            mk("d.desktop", "image/png;", 0),
            // Same type, found in a less important directory: listed after
            // e.desktop although its id sorts first.
            mk("0-snap.desktop", "image/jpeg;", 2),
            mk("e.desktop", "image/jpeg;", 1),
        ]
        .into_iter()
        .collect();
        let associations = Associations::parse_all(&[
            "[Default Applications]\ntext/x-rust=c.desktop;\n[Removed Associations]\ntext/plain=a.desktop;\n",
        ]);
        let db = MimeDb::from_parts("text/x-rust text/plain\n", "");
        assert_eq!(
            recommended_ids("text/x-rust", &entries, &associations, &db),
            ["c.desktop", "b.desktop"]
        );
        assert_eq!(
            recommended_ids("image/png", &entries, &associations, &db),
            ["d.desktop"]
        );
    }
}
