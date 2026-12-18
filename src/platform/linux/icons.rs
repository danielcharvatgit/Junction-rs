//! Simplified icon theme lookup: user/system `hicolor` theme, the current
//! theme when known, and `pixmaps`.

use std::path::{Path, PathBuf};

const SIZES: &[&str] = &[
    "scalable", "512x512", "256x256", "192x192", "128x128", "96x96", "72x72", "64x64", "48x48",
    "32x32", "24x24", "16x16",
];
const EXTENSIONS: &[&str] = &["svg", "png"];

pub struct IconFinder {
    bases: Vec<PathBuf>,
    themes: Vec<String>,
}

impl IconFinder {
    pub fn new(data_dirs: Vec<PathBuf>) -> Self {
        let mut bases = vec![crate::resource::home_dir().join(".icons")];
        bases.extend(data_dirs.into_iter().map(|d| d.join("icons")));
        let mut themes = Vec::new();
        if let Some(theme) = current_theme() {
            themes.push(theme);
        }
        themes.push("hicolor".to_owned());
        Self { bases, themes }
    }

    /// Resolve an `Icon` key (absolute path or icon name) to a file.
    pub fn find(&self, icon: &str) -> Option<PathBuf> {
        let icon = icon.trim();
        if icon.is_empty() {
            return None;
        }
        if icon.starts_with('/') {
            let path = host_path(Path::new(icon));
            return path.is_file().then_some(path);
        }
        // Some desktop files wrongly include the extension.
        let name = icon
            .strip_suffix(".png")
            .or_else(|| icon.strip_suffix(".svg"))
            .unwrap_or(icon);

        for theme in &self.themes {
            for base in &self.bases {
                let theme_dir = base.join(theme);
                if !theme_dir.is_dir() {
                    continue;
                }
                for size in SIZES {
                    for ext in EXTENSIONS {
                        // Both "<size>/apps" (hicolor) and "apps/<size>" layouts exist.
                        for path in [
                            theme_dir
                                .join(size)
                                .join("apps")
                                .join(format!("{name}.{ext}")),
                            theme_dir
                                .join("apps")
                                .join(size)
                                .join(format!("{name}.{ext}")),
                        ] {
                            if path.is_file() {
                                return Some(path);
                            }
                        }
                    }
                }
            }
        }
        for base in &self.bases {
            let pixmaps = base.with_file_name("pixmaps");
            for ext in EXTENSIONS {
                let path = pixmaps.join(format!("{name}.{ext}"));
                if path.is_file() {
                    return Some(path);
                }
            }
        }
        None
    }
}

/// Icon paths in /usr and /etc must be read through /run/host in Flatpak.
/// See <https://github.com/flatpak/flatpak/issues/2538>
pub fn host_path(path: &Path) -> PathBuf {
    host_path_with(path, super::system::running_under_flatpak())
}

pub fn host_path_with(path: &Path, flatpak: bool) -> PathBuf {
    if flatpak && (path.starts_with("/usr/") || path.starts_with("/etc/")) {
        Path::new("/run/host").join(path.strip_prefix("/").unwrap_or(path))
    } else {
        path.to_owned()
    }
}

/// Icon theme name from GTK settings.ini (cheap, no D-Bus).
fn current_theme() -> Option<String> {
    for version in ["gtk-4.0", "gtk-3.0"] {
        let path = super::xdg::config_home().join(version).join("settings.ini");
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let key_file = crate::platform::desktop_entry::KeyFile::parse(&text);
        if let Some(theme) = key_file.string("Settings", "gtk-icon-theme-name") {
            if !theme.is_empty() && theme != "hicolor" {
                return Some(theme);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_paths() {
        for (path, sandboxed) in [
            ("/usr/share/hello.png", "/run/host/usr/share/hello.png"),
            ("/etc/foo/hello.png", "/run/host/etc/foo/hello.png"),
            ("/home/foo/bar.png", "/home/foo/bar.png"),
            ("/opt/foo/bar.png", "/opt/foo/bar.png"),
        ] {
            assert_eq!(host_path_with(Path::new(path), false), Path::new(path));
            assert_eq!(host_path_with(Path::new(path), true), Path::new(sandboxed));
        }
    }
}
