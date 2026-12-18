//! Profiles of Firefox based browsers: `profiles.ini` (what `about:profiles`
//! shows) and the databases of the new profile manager (`Profile
//! Groups/*.sqlite`, what the toolbar profile menu shows).

use std::collections::HashSet;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use super::Profile;
use crate::log;
use crate::platform::desktop_entry::KeyFile;

/// Profiles from `profiles.ini` and from profile groups. `launch_path` maps a
/// profile folder to the path the browser sees it at.
pub fn profiles(root: &Path, launch_path: impl Fn(&Path) -> PathBuf) -> Vec<Profile> {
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
        .map(|(name, path, is_default)| Profile {
            key: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| name.clone()),
            name,
            args: vec![
                "--profile".to_owned(),
                launch_path(&path).to_string_lossy().into_owned(),
            ],
            is_default,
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
type IniProfile = (String, String, bool, bool);

/// Returns the profiles and the default paths of `[Install…]` sections.
fn parse_profiles_ini(text: &str) -> (Vec<IniProfile>, HashSet<String>) {
    let key_file = KeyFile::parse(text);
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
///
/// Firefox keeps it in WAL mode, which even a reader can only open in a
/// folder it may write to. Junction can't when it runs in its Flatpak
/// sandbox, nor while Firefox has the file locked: read a copy then.
fn read_profile_group(db: &Path) -> Result<Vec<(String, String)>, String> {
    query_profile_group(db, OpenFlags::SQLITE_OPEN_READ_ONLY).or_else(|err| {
        log::debug(&format!("{}: {err}, reading a copy", db.display()));
        let copy = DatabaseCopy::new(db).map_err(|err| err.to_string())?;
        query_profile_group(&copy.database(), OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|err| err.to_string())
    })
}

fn query_profile_group(
    db: &Path,
    access: OpenFlags,
) -> Result<Vec<(String, String)>, rusqlite::Error> {
    let connection = Connection::open_with_flags(db, access | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    connection.busy_timeout(Duration::from_millis(200))?;
    let mut statement = connection.prepare("SELECT name, path FROM Profiles ORDER BY id")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

/// A private temporary copy of a database, removed when dropped.
struct DatabaseCopy(PathBuf);

impl DatabaseCopy {
    fn new(db: &Path) -> std::io::Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("junction-rs-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        // Fails if it exists: never write into somebody else's folder.
        std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
        let copy = Self(folder);
        // Contents only: the original may be read-only.
        std::fs::write(copy.database(), std::fs::read(db)?)?;
        // Changes that are not in the database file yet.
        if let Ok(wal) = std::fs::read(with_suffix(db, "-wal")) {
            std::fs::write(with_suffix(&copy.database(), "-wal"), wal)?;
        }
        Ok(copy)
    }

    fn database(&self) -> PathBuf {
        self.0.join("profiles.sqlite")
    }
}

impl Drop for DatabaseCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(suffix);
    path.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::linux::test_dir::TestDir;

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
        let profiles = profiles(&root, Path::to_path_buf);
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

    /// Firefox's own folder as Junction sees it from its Flatpak sandbox:
    /// a WAL database, no `-shm` file, and nothing can be written.
    fn read_only_group(open: bool) {
        use std::os::unix::fs::PermissionsExt;
        let source = TestDir::new();
        let path = source.path().join("x.sqlite");
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE Profiles (id INTEGER PRIMARY KEY, path TEXT, name TEXT);
                 INSERT INTO Profiles VALUES (1, 'a.default', 'Personal');
                 INSERT INTO Profiles VALUES (2, 'b.gui', 'Work');",
            )
            .unwrap();
        // While Firefox runs, the rows are only in the -wal file.
        let connection = open.then_some(connection);
        let wal = std::fs::read(with_suffix(&path, "-wal")).unwrap_or_default();
        assert_eq!(open, !wal.is_empty());

        let root = TestDir::new();
        root.write("a.default/prefs.js", b"");
        root.write("b.gui/prefs.js", b"");
        root.write("Profile Groups/x.sqlite", &std::fs::read(&path).unwrap());
        if open {
            root.write("Profile Groups/x.sqlite-wal", &wal);
        }
        drop(connection);
        let groups = root.path().join("Profile Groups");
        let mode = |mode| {
            std::fs::set_permissions(&groups, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        let files = || {
            let mut files: Vec<_> = std::fs::read_dir(&groups)
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|path| (std::fs::read(&path).unwrap(), path))
                .collect();
            files.sort();
            files
        };
        let before = files();
        mode(0o555);
        let found = profiles(root.path(), Path::to_path_buf);
        mode(0o755);
        let names: Vec<_> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Personal", "Work"], "Firefox running: {open}");
        assert!(files() == before, "Firefox's files are left alone");
    }

    #[test]
    fn profile_group_in_a_read_only_folder() {
        read_only_group(false);
        read_only_group(true);
    }
}
