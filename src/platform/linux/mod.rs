//! Linux / freedesktop.org implementation.

mod icons;
mod mime;
pub mod profiles;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::desktop_entry::{self, DesktopEntry, ExecContext};

use super::{App, AppAction, Browser, Launcher};
use crate::log;
use crate::settings::{BrowserMode, Settings};

const SELF_DESKTOP_ID: &str = "re.sonny.Junction.desktop";

const EXCLUDED_APPS: &[&str] = &[
    // Exclude self for obvious reason
    SELF_DESKTOP_ID,
    // Braus is similar to Junction
    "com.properlypurple.braus.desktop",
    // SpaceFM handles urls for some reason
    // https://github.com/properlypurple/braus/issues/26
    "spacefm.desktop",
];

/// Same check as `xdp_portal_running_under_flatpak()`.
pub fn running_under_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn env_paths(key: &str) -> Vec<PathBuf> {
    std::env::var_os(key)
        .map(|v| {
            std::env::split_paths(&v)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

fn home() -> PathBuf {
    crate::resource::home_dir()
}

/// `$XDG_DATA_HOME` of the host (Flatpak overrides it inside the sandbox).
pub fn data_home() -> PathBuf {
    env_path("HOST_XDG_DATA_HOME")
        .or_else(|| {
            (!running_under_flatpak())
                .then(|| env_path("XDG_DATA_HOME"))
                .flatten()
        })
        .unwrap_or_else(|| home().join(".local/share"))
}

pub fn config_home() -> PathBuf {
    env_path("HOST_XDG_CONFIG_HOME")
        .or_else(|| {
            (!running_under_flatpak())
                .then(|| env_path("XDG_CONFIG_HOME"))
                .flatten()
        })
        .unwrap_or_else(|| home().join(".config"))
}

/// Data directories in priority order (most important first). Mirrors the
/// `junction` wrapper script of the JS version which added the Flatpak and
/// Snap export directories.
pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![data_home()];
    let mut system = env_paths("XDG_DATA_DIRS");
    if system.is_empty() {
        system = vec!["/usr/local/share".into(), "/usr/share".into()];
    }
    dirs.extend(system);
    if running_under_flatpak() {
        dirs.push("/run/host/usr/local/share".into());
        dirs.push("/run/host/usr/share".into());
    }
    dirs.push(data_home().join("flatpak/exports/share"));
    dirs.push("/var/lib/flatpak/exports/share".into());
    dirs.push("/var/lib/snapd/desktop".into());

    let mut seen = HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs
}

pub fn config_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![config_home()];
    let system = env_paths("XDG_CONFIG_DIRS");
    if system.is_empty() {
        dirs.push("/etc/xdg".into());
    } else {
        dirs.extend(system);
    }
    dirs
}

fn current_desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|v| {
            v.split(':')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Whether `program` exists (absolute path or in `$PATH`).
fn find_program(program: &str) -> bool {
    let path = Path::new(program);
    if path.is_absolute() {
        return path.is_file();
    }
    // The program may only exist on the host, we can't tell from the sandbox.
    if running_under_flatpak() {
        return true;
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

/// All application desktop entries, keyed by desktop id. Entries in more
/// important directories shadow the others.
pub fn desktop_entries() -> HashMap<String, DesktopEntry> {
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

/// Applications that can handle `content_type`, best first.
/// Port of `g_app_info_get_recommended_for_type()` + the filter in window.js.
fn base_applications(content_type: &str, entries: &HashMap<String, DesktopEntry>) -> Vec<App> {
    let associations = mime::Associations::load(&config_dirs(), &data_dirs(), &current_desktops());
    let mime_db = mime::MimeDb::load(&data_dirs());
    let ids = recommended_ids(content_type, entries, &associations, &mime_db);

    let desktops = current_desktops();
    let locales = desktop_entry::current_locales();
    let icons = icons::IconFinder::new(data_dirs());

    ids.into_iter()
        .filter_map(|id| entries.get(&id))
        .filter(|entry| !EXCLUDED_APPS.contains(&entry.id.as_str()))
        .filter(|entry| entry.should_show(&desktops) && entry.try_exec_ok(find_program))
        .map(|entry| app_from_entry(entry, &locales, &icons))
        .collect()
}

/// The options to offer for a resource: applications, expanded into
/// browser profiles and web apps according to the settings.
pub fn applications_for(content_type: &str, location: &str, settings: &Settings) -> Vec<App> {
    let entries = desktop_entries();
    let mut apps = Vec::new();
    for app in base_applications(content_type, &entries) {
        if profiles::family(&app.id).is_none() {
            apps.push(app);
            continue;
        }
        match settings.browser_mode(&app.id) {
            BrowserMode::Hidden => {}
            BrowserMode::BrowserOnly => apps.push(app),
            BrowserMode::Profiles => {
                let profiles = profiles::profiles_for(&app.id);
                if profiles.len() < 2 {
                    apps.push(app);
                } else {
                    apps.extend(profiles.iter().map(|p| profile_app(&app, p)));
                }
            }
        }
    }

    let is_web = matches!(
        content_type,
        "x-scheme-handler/http" | "x-scheme-handler/https"
    );
    if settings.show_web_apps && is_web {
        let locales = desktop_entry::current_locales();
        let icons = icons::IconFinder::new(data_dirs());
        apps.extend(
            profiles::web_apps(entries.values(), &locales)
                .into_iter()
                .filter(|web_app| profiles::web_app_matches(web_app, location))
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

/// One browser profile as an option of its own.
fn profile_app(browser: &App, profile: &profiles::Profile) -> App {
    let mut app = browser.clone();
    app.key = format!("{}#{}", browser.id, profile.key);
    app.subtitle = Some(profile.name.clone());
    if let Launcher::Exec { exec, .. } = &mut app.launcher {
        *exec = profiles::insert_exec_args(exec, &profile.args);
    }
    for action in &mut app.actions {
        action.exec = profiles::insert_exec_args(&action.exec, &profile.args);
    }
    app
}

/// Installed web browsers and their profiles.
pub fn browsers() -> Vec<Browser> {
    let entries = desktop_entries();
    base_applications("x-scheme-handler/https", &entries)
        .into_iter()
        .map(|app| {
            let profiles = if profiles::family(&app.id).is_some() {
                profiles::profiles_for(&app.id)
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

fn recommended_ids(
    content_type: &str,
    entries: &HashMap<String, DesktopEntry>,
    associations: &mime::Associations,
    mime_db: &mime::MimeDb,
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

fn app_from_entry(entry: &DesktopEntry, locales: &[String], icons: &icons::IconFinder) -> App {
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

/// Prefix argv with `flatpak-spawn --host` when sandboxed.
pub fn host_argv(argv: Vec<String>) -> Vec<String> {
    host_argv_with(argv, running_under_flatpak())
}

pub fn host_argv_with(argv: Vec<String>, flatpak: bool) -> Vec<String> {
    if flatpak && argv.first().map(String::as_str) != Some("flatpak-spawn") {
        let mut prefixed = vec!["flatpak-spawn".to_owned(), "--host".to_owned()];
        prefixed.extend(argv);
        prefixed
    } else {
        argv
    }
}

fn terminal_argv() -> Vec<String> {
    if let Ok(terminal) = std::env::var("TERMINAL") {
        if !terminal.is_empty() {
            return vec![terminal, "-e".into()];
        }
    }
    for (program, flag) in [
        ("x-terminal-emulator", "-e"),
        ("kgx", "--"),
        ("gnome-terminal", "--"),
        ("konsole", "-e"),
        ("xfce4-terminal", "-x"),
        ("alacritty", "-e"),
        ("foot", ""),
        ("xterm", "-e"),
    ] {
        if find_program(program) {
            let mut argv = vec![program.to_owned()];
            if !flag.is_empty() {
                argv.push(flag.to_owned());
            }
            return argv;
        }
    }
    vec!["xterm".into(), "-e".into()]
}

/// Spawn a detached process. Returns once it has been started.
pub fn spawn_detached(argv: &[String], working_dir: Option<&Path>) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let (program, args) = argv.split_first().ok_or("Empty command line")?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        // Own process group: not killed along with Junction's terminal.
        .process_group(0);
    if let Some(dir) = working_dir.filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    log::debug(&format!("spawn {argv:?}"));
    let mut child = command
        .spawn()
        .map_err(|err| format!("Could not run {program}: {err}"))?;
    // Reap the child in the background so it doesn't linger as a zombie
    // while Junction keeps running.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Run a command (on the host when sandboxed) and wait for it.
pub fn run_sync(argv: Vec<String>) -> Option<Vec<u8>> {
    let argv = host_argv(argv);
    let (program, args) = argv.split_first()?;
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

pub(crate) fn launch(app: &App, action: Option<&AppAction>, uri: &str) -> Result<(), String> {
    let Launcher::Exec {
        exec,
        desktop_file,
        icon_name,
        terminal,
        working_dir,
    } = &app.launcher
    else {
        return Err("Not an Exec launcher".into());
    };
    let exec = action.map(|a| &a.exec).unwrap_or(exec);
    let ctx = ExecContext {
        uri,
        name: &app.name,
        icon_name: icon_name.as_deref(),
        desktop_file: desktop_file.as_deref(),
    };
    let mut argv = desktop_entry::expand_exec(exec, &ctx)?;
    if *terminal {
        let mut wrapped = terminal_argv();
        wrapped.extend(argv);
        argv = wrapped;
    }
    spawn_detached(&host_argv(argv), working_dir.as_deref())
}

/// Reveal a file in the file manager (FileManager1 D-Bus API, falling back
/// to opening the parent directory).
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    let uri = crate::resource::path_to_file_uri(path);
    let shown = run_sync(vec![
        "gdbus".into(),
        "call".into(),
        "--session".into(),
        "--dest".into(),
        "org.freedesktop.FileManager1".into(),
        "--object-path".into(),
        "/org/freedesktop/FileManager1".into(),
        "--method".into(),
        "org.freedesktop.FileManager1.ShowItems".into(),
        format!("['{}']", uri.replace('\'', "%27")),
        String::new(),
    ]);
    if shown.is_some() {
        return Ok(());
    }
    let parent = path.parent().unwrap_or(path);
    spawn_detached(
        &host_argv(vec![
            "xdg-open".into(),
            crate::resource::path_to_file_uri(parent),
        ]),
        None,
    )
}

const WEB_TYPES: &[&str] = &[
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
    "text/xml",
    "application/xhtml+xml",
];

/// Make Junction the default web browser.
pub fn set_default_for_web() -> bool {
    let mut argv = vec![
        "xdg-mime".to_owned(),
        "default".to_owned(),
        SELF_DESKTOP_ID.to_owned(),
    ];
    argv.extend(WEB_TYPES.iter().map(|t| t.to_string()));
    let mime_ok = run_sync(argv).is_some();
    // Not supported on every desktop; the xdg-mime call is what matters.
    let _ = run_sync(vec![
        "xdg-settings".into(),
        "set".into(),
        "default-web-browser".into(),
        SELF_DESKTOP_ID.into(),
    ]);
    mime_ok
}

/// The URL schemes Junction must handle to count as the default browser.
const WEB_SCHEMES: &[&str] = &["x-scheme-handler/http", "x-scheme-handler/https"];

/// Whether Junction is the default handler for web links (http and https).
pub fn is_default_for_web() -> bool {
    let answers: Vec<Option<String>> = WEB_SCHEMES
        .iter()
        .map(|t| {
            run_sync(vec![
                "xdg-mime".into(),
                "query".into(),
                "default".into(),
                (*t).to_owned(),
            ])
            .map(|out| String::from_utf8_lossy(&out).into_owned())
        })
        .collect();
    all_handled_by_self(&answers)
}

/// `answers`: the `xdg-mime query default` output per scheme, `None` if the
/// query failed. True only if every scheme names Junction.
fn all_handled_by_self(answers: &[Option<String>]) -> bool {
    !answers.is_empty()
        && answers
            .iter()
            .all(|a| a.as_deref().map(str::trim) == Some(SELF_DESKTOP_ID))
}

/// Real path of a document portal file, see
/// <https://github.com/sonnyp/Junction/issues/56>
pub fn document_portal_real_path(path: &str) -> Option<String> {
    let stdout = run_sync(vec!["flatpak".into(), "document-info".into(), path.into()])?;
    String::from_utf8_lossy(&stdout)
        .lines()
        .find_map(|line| line.strip_prefix("origin: "))
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

/// Parse os-release of the host.
pub fn os_release() -> HashMap<String, String> {
    let prefix = if running_under_flatpak() {
        "/run/host"
    } else {
        ""
    };
    let content = std::fs::read_to_string(format!("{prefix}/etc/os-release"))
        .or_else(|_| std::fs::read_to_string(format!("{prefix}/usr/lib/os-release")))
        .unwrap_or_default();
    parse_os_release(&content)
}

pub fn parse_os_release(content: &str) -> HashMap<String, String> {
    let mut map: HashMap<String, String> =
        [("NAME", "Linux"), ("ID", "Linux"), ("PRETTY_NAME", "Linux")]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = desktop_entry::split_exec(value)
            .ok()
            .map(|parts| parts.join(" "))
            .unwrap_or_else(|| value.to_owned());
        map.insert(key.to_owned(), value);
    }
    map
}

/// Debug information for the About window.
pub fn flatpak_version() -> Option<String> {
    let text = std::fs::read_to_string("/.flatpak-info").ok()?;
    let key_file = desktop_entry::KeyFile::parse(&text);
    key_file.string("Instance", "flatpak-version")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_for_web_decision() {
        let me = || Some("re.sonny.Junction.desktop\n".to_owned());
        assert!(all_handled_by_self(&[me(), me()]));
        assert!(!all_handled_by_self(&[
            me(),
            Some("firefox.desktop\n".to_owned())
        ]));
        assert!(!all_handled_by_self(&[me(), None]));
        assert!(!all_handled_by_self(&[Some(String::new()), me()]));
        assert!(!all_handled_by_self(&[]));
    }

    #[test]
    fn host_prefix() {
        let argv = vec!["foo".to_owned(), "--bar".to_owned()];
        assert_eq!(host_argv_with(argv.clone(), false), argv);
        assert_eq!(
            host_argv_with(argv.clone(), true),
            ["flatpak-spawn", "--host", "foo", "--bar"]
        );
        let spawn = vec!["flatpak-spawn".to_owned(), "foo".to_owned()];
        assert_eq!(host_argv_with(spawn.clone(), true), spawn);
    }

    #[test]
    fn os_release_parsing() {
        let m = parse_os_release("# c\nNAME=\"Fedora Linux\"\nVERSION_ID=40\nX='a b'\n");
        assert_eq!(m["NAME"], "Fedora Linux");
        assert_eq!(m["VERSION_ID"], "40");
        assert_eq!(m["X"], "a b");
        assert_eq!(m["ID"], "Linux");
    }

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
        let associations = mime::Associations::parse_all(&[
            "[Default Applications]\ntext/x-rust=c.desktop;\n[Removed Associations]\ntext/plain=a.desktop;\n",
        ]);
        let db = mime::MimeDb::from_parts("text/x-rust text/plain\n", "");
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
