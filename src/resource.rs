//! Understanding what Junction was asked to open (port of `readResource`
//! and `parse` from `util.js`).

use std::path::{Path, PathBuf};

use crate::platform;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    /// Human readable location (path or URI) shown in the entry.
    pub location: String,
    /// URI scheme, e.g. `file`, `https`, `mailto`.
    pub scheme: String,
    /// MIME type, or `x-scheme-handler/<scheme>` for non-file URIs.
    pub content_type: String,
}

impl Resource {
    pub fn is_file(&self) -> bool {
        self.scheme == "file"
    }

    pub fn is_web(&self) -> bool {
        matches!(self.scheme.as_str(), "http" | "https")
    }
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Expand a leading `~` into the home directory.
pub fn expand_tilde(input: &str) -> Option<PathBuf> {
    match input.strip_prefix("~/") {
        // `~/` is the home directory itself (no trailing slash, like the JS).
        Some("") => Some(home_dir()),
        Some(rest) => Some(home_dir().join(rest)),
        None => (input == "~").then(home_dir),
    }
}

use junction_core::uri::unmangle;
pub use junction_core::uri::{percent_decode, percent_encode_path, unwrap_junction, uri_scheme};

/// `file:///foo%20bar` -> `/foo bar`
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // Skip an optional host ("file://localhost/etc").
    let path = if rest.starts_with('/') {
        rest
    } else {
        &rest[rest.find('/')?..]
    };
    let path = path.split(['?', '#']).next().unwrap_or(path);
    Some(PathBuf::from(percent_decode(path)))
}

pub fn path_to_file_uri(path: &Path) -> String {
    format!("file://{}", percent_encode_path(&path.to_string_lossy()))
}

/// Turn what the user typed into the entry into a URI string
/// (port of `parse()` from `util.js`).
pub fn to_uri(input: &str) -> String {
    if let Some(path) = expand_tilde(input) {
        return path_to_file_uri(&path);
    }
    if input.starts_with('/') {
        return path_to_file_uri(Path::new(input));
    }
    if uri_scheme(input).is_none() {
        // Relative path (e.g. from the command line).
        if let Ok(cwd) = std::env::current_dir() {
            return path_to_file_uri(&cwd.join(input));
        }
    }
    input.to_owned()
}

/// Figure out what the resource is and its content type.
pub fn read_resource(input: &str) -> Resource {
    let input = unmangle(unwrap_junction(input));

    let path = if let Some(path) = expand_tilde(&input) {
        Some(path)
    } else if input.starts_with('/') {
        Some(PathBuf::from(&input))
    } else if input.starts_with("file:") {
        file_uri_to_path(&input)
    } else if uri_scheme(&input).is_none() {
        std::env::current_dir().ok().map(|cwd| cwd.join(&input))
    } else {
        None
    };

    match path {
        Some(path) => {
            let path = normalize(&path);
            let mut location = path.to_string_lossy().into_owned();
            if let Some(real) = platform::document_portal_real_path(&location) {
                location = real;
            }
            Resource {
                content_type: content_type_for_path(Path::new(&location)),
                location,
                scheme: "file".to_owned(),
            }
        }
        None => {
            let scheme = uri_scheme(&input).unwrap_or("file").to_ascii_lowercase();
            Resource {
                content_type: format!("x-scheme-handler/{scheme}"),
                location: input,
                scheme,
            }
        }
    }
}

/// Remove trailing slashes and `.` components without touching symlinks.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        out.push("/");
    }
    out
}

/// Guess the MIME type of a local file.
pub fn content_type_for_path(path: &Path) -> String {
    let Ok(metadata) = std::fs::metadata(path) else {
        return "application/octet-stream".to_owned();
    };
    if metadata.is_dir() {
        return "inode/directory".to_owned();
    }
    if let Some(mime) = mime_guess::from_path(path).first() {
        return mime.essence_str().to_owned();
    }
    if metadata.len() == 0 {
        return "application/x-zerosize".to_owned();
    }
    if looks_like_text(path) {
        "text/plain".to_owned()
    } else {
        "application/octet-stream".to_owned()
    }
}

fn looks_like_text(path: &Path) -> bool {
    use std::io::Read;
    let mut buf = [0u8; 1024];
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(n) = file.read(&mut buf) else {
        return false;
    };
    let buf = &buf[..n];
    if buf.contains(&0) {
        return false;
    }
    match std::str::from_utf8(buf) {
        Ok(_) => true,
        // A multi-byte character may be cut at the end of the buffer.
        Err(err) => err.error_len().is_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> String {
        home_dir().to_string_lossy().into_owned()
    }

    #[test]
    fn to_uri_like_js_parse() {
        assert_eq!(to_uri("~"), format!("file://{}", home()));
        assert_eq!(to_uri("~/"), format!("file://{}", home()));
        assert_eq!(to_uri("~/foo"), format!("file://{}/foo", home()));
        assert_eq!(to_uri("/"), "file:///");
        assert_eq!(to_uri("/foo/"), "file:///foo/");
        assert_eq!(to_uri("/foo"), "file:///foo");
        assert_eq!(to_uri("/foo/bar"), "file:///foo/bar");
        assert_eq!(to_uri("/foo bar"), "file:///foo%20bar");
        // RFC 3986 unreserved/sub-delim characters stay as they are.
        assert_eq!(to_uri("/a-b_c.d~e+f"), "file:///a-b_c.d~e+f");
        assert_eq!(to_uri("/ü#?"), "file:///%C3%BC%23%3F");
        assert_eq!(to_uri("mailto:foo@bar.com"), "mailto:foo@bar.com");
        assert_eq!(to_uri("http://example.com"), "http://example.com");
        assert_eq!(
            to_uri("http://example.com/query?q=random%2Fword"),
            "http://example.com/query?q=random%2Fword"
        );
    }

    fn res(location: &str, scheme: &str, content_type: &str) -> Resource {
        Resource {
            location: location.into(),
            scheme: scheme.into(),
            content_type: content_type.into(),
        }
    }

    #[test]
    fn read_resources_like_js() {
        assert_eq!(read_resource("/"), res("/", "file", "inode/directory"));
        assert_eq!(
            read_resource("x-junction:///"),
            res("/", "file", "inode/directory")
        );
        assert_eq!(
            read_resource("file:///"),
            res("/", "file", "inode/directory")
        );
        for input in [
            "/etc/os-release",
            "file:///etc/os-release",
            "x-junction:///etc/os-release",
            "x-junction://file:///etc/os-release",
            "x-junction://file:0//etc/os-release",
        ] {
            assert_eq!(
                read_resource(input),
                res("/etc/os-release", "file", "text/plain"),
                "{input}"
            );
        }
        assert_eq!(
            read_resource("x-junction://~"),
            res(&home(), "file", "inode/directory")
        );
        assert_eq!(read_resource("x-junction://~/").location, home());
        assert_eq!(
            read_resource("https://example.com/"),
            res("https://example.com/", "https", "x-scheme-handler/https")
        );
        assert_eq!(
            read_resource("x-junction://http://example.com/foobar?hello=world"),
            res(
                "http://example.com/foobar?hello=world",
                "http",
                "x-scheme-handler/http"
            )
        );
        assert_eq!(
            read_resource("x-junction://https:0//example.com/"),
            res("https://example.com/", "https", "x-scheme-handler/https")
        );
        assert_eq!(
            read_resource("mailto:foo@bar.com"),
            res("mailto:foo@bar.com", "mailto", "x-scheme-handler/mailto")
        );
        let not_found = format!("/tmp/I-DO-NOT-EXIST-{}", std::process::id());
        assert_eq!(
            read_resource(&not_found),
            res(&not_found, "file", "application/octet-stream")
        );
    }

    #[test]
    fn file_uris() {
        assert_eq!(
            file_uri_to_path("file:///a%20b"),
            Some(PathBuf::from("/a b"))
        );
        assert_eq!(
            file_uri_to_path("file://localhost/etc"),
            Some(PathBuf::from("/etc"))
        );
        assert_eq!(file_uri_to_path("https://x"), None);
        assert_eq!(percent_decode("%E2%9C%93%zz"), "✓%zz");
    }

    #[test]
    fn schemes() {
        assert_eq!(uri_scheme("https://a"), Some("https"));
        assert_eq!(uri_scheme("mailto:x@y"), Some("mailto"));
        assert_eq!(uri_scheme("C:\\foo"), None);
        assert_eq!(uri_scheme("foo/bar"), None);
        assert_eq!(uri_scheme("1abc:x"), None);
        // Shortest valid scheme (a single letter is taken as a Windows drive).
        assert_eq!(uri_scheme("ab:x"), Some("ab"));
        // All of RFC 3986's extra scheme characters.
        assert_eq!(uri_scheme("svn+ssh://host"), Some("svn+ssh"));
        assert_eq!(uri_scheme("x-junction://~"), Some("x-junction"));
        assert_eq!(uri_scheme("a.b:c"), Some("a.b"));
        assert_eq!(uri_scheme("a_b:c"), None);
    }

    #[test]
    fn is_file() {
        assert!(read_resource("/").is_file());
        assert!(!read_resource("https://example.com/").is_file());
        assert!(!read_resource("mailto:a@b.c").is_file());
    }
}
