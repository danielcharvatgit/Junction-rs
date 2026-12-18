//! The host system: Flatpak sandbox detection, os-release and the document
//! portal.

use std::collections::HashMap;
use std::path::Path;

use super::process::run_sync;
use crate::platform::desktop_entry::{self, KeyFile};

/// Same check as `xdp_portal_running_under_flatpak()`.
pub fn running_under_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// The Flatpak version when running sandboxed, for the debug information.
pub fn flatpak_version() -> Option<String> {
    let text = std::fs::read_to_string("/.flatpak-info").ok()?;
    let key_file = KeyFile::parse(&text);
    key_file.string("Instance", "flatpak-version")
}

/// Real path of a document portal file, `None` for any other path. See
/// <https://github.com/sonnyp/Junction/issues/56>
pub fn document_portal_real_path(path: &str) -> Option<String> {
    if !is_document_portal_path(path) {
        return None;
    }
    let stdout = run_sync(vec!["flatpak".into(), "document-info".into(), path.into()])?;
    String::from_utf8_lossy(&stdout)
        .lines()
        .find_map(|line| line.strip_prefix("origin: "))
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

/// `/run/user/<uid>/doc/<id>/<name>`: a file exported by the document portal.
fn is_document_portal_path(path: &str) -> bool {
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

fn parse_os_release(content: &str) -> HashMap<String, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_parsing() {
        let m = parse_os_release("# c\nNAME=\"Fedora Linux\"\nVERSION_ID=40\nX='a b'\n");
        assert_eq!(m["NAME"], "Fedora Linux");
        assert_eq!(m["VERSION_ID"], "40");
        assert_eq!(m["X"], "a b");
        assert_eq!(m["ID"], "Linux");
    }

    #[test]
    fn document_portal_paths() {
        assert!(is_document_portal_path("/run/user/1000/doc/abc/file.txt"));
        assert!(!is_document_portal_path("/run/user/abc/doc/abc/file.txt"));
        assert!(!is_document_portal_path("/run/user/1000/doc/abc"));
        assert!(!is_document_portal_path("/home/foo"));
    }
}
