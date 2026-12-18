//! Desktop entry (`.desktop`) parsing and `Exec` expansion, following the
//! freedesktop.org Desktop Entry Specification.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DESKTOP_GROUP: &str = "Desktop Entry";

/// A parsed key file: group name -> key -> raw (still escaped) value.
#[derive(Debug, Default, Clone)]
pub struct KeyFile {
    groups: HashMap<String, HashMap<String, String>>,
    order: Vec<String>,
}

impl KeyFile {
    pub fn parse(text: &str) -> Self {
        let mut key_file = KeyFile::default();
        let mut current: Option<String> = None;
        for line in text.lines() {
            let line = line.trim_start();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|l| l.trim_end().strip_suffix(']'))
            {
                if !key_file.groups.contains_key(name) {
                    key_file.order.push(name.to_owned());
                }
                key_file.groups.entry(name.to_owned()).or_default();
                current = Some(name.to_owned());
                continue;
            }
            let (Some(group), Some((key, value))) = (current.as_ref(), line.split_once('=')) else {
                continue;
            };
            let group = key_file.groups.get_mut(group).expect("group exists");
            // First occurrence wins, like GKeyFile.
            group
                .entry(key.trim_end().to_owned())
                .or_insert_with(|| value.trim_start().to_owned());
        }
        key_file
    }

    pub fn first_group(&self) -> Option<&str> {
        self.order.first().map(String::as_str)
    }

    /// Group names in file order.
    pub fn groups(&self) -> Vec<String> {
        self.order.clone()
    }

    /// Keys of a group, in no particular order.
    pub fn keys(&self, group: &str) -> Vec<String> {
        self.groups
            .get(group)
            .map(|g| g.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn raw(&self, group: &str, key: &str) -> Option<&str> {
        self.groups.get(group)?.get(key).map(String::as_str)
    }

    pub fn string(&self, group: &str, key: &str) -> Option<String> {
        self.raw(group, key).map(unescape)
    }

    /// Localized string (`Name[cs_CZ]`, `Name[cs]`, then `Name`).
    pub fn locale_string(&self, group: &str, key: &str, locales: &[String]) -> Option<String> {
        locales
            .iter()
            .find_map(|locale| self.string(group, &format!("{key}[{locale}]")))
            .or_else(|| self.string(group, key))
    }

    pub fn boolean(&self, group: &str, key: &str) -> bool {
        matches!(
            self.raw(group, key).map(str::trim),
            Some("true") | Some("1")
        )
    }

    pub fn list(&self, group: &str, key: &str) -> Vec<String> {
        self.raw(group, key).map(split_list).unwrap_or_default()
    }
}

/// Unescape `\s \n \t \r \\` in a value.
pub fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Split a `;`-separated list (honouring `\;`), dropping empty items.
pub fn split_list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(';') => current.push(';'),
                Some(other) => {
                    current.push('\\');
                    current.push(other);
                }
                None => {}
            },
            ';' => items.push(unescape(&std::mem::take(&mut current))),
            _ => current.push(c),
        }
    }
    items.push(unescape(&current));
    items.retain(|s| !s.trim().is_empty());
    items
}

/// Locale names to try, most specific first, from `LC_ALL`/`LC_MESSAGES`/`LANG`.
/// `cs_CZ.UTF-8@euro` -> `cs_CZ@euro`, `cs_CZ`, `cs@euro`, `cs`.
pub fn current_locales() -> Vec<String> {
    let value = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    locale_variants(&value)
}

pub fn locale_variants(value: &str) -> Vec<String> {
    if value.is_empty() || value == "C" || value == "POSIX" {
        return Vec::new();
    }
    let (rest, modifier) = match value.split_once('@') {
        Some((r, m)) => (r, Some(m)),
        None => (value, None),
    };
    let rest = rest.split('.').next().unwrap_or(rest);
    let (lang, country) = match rest.split_once('_') {
        Some((l, c)) => (l, Some(c)),
        None => (rest, None),
    };
    let mut variants = Vec::new();
    if let (Some(c), Some(m)) = (country, modifier) {
        variants.push(format!("{lang}_{c}@{m}"));
    }
    if let Some(c) = country {
        variants.push(format!("{lang}_{c}"));
    }
    if let Some(m) = modifier {
        variants.push(format!("{lang}@{m}"));
    }
    variants.push(lang.to_owned());
    variants
}

/// Split an `Exec` value into arguments, following the quoting rules of the
/// spec (double quotes; `\"`, `` \` ``, `\$`, `\\` escapes inside quotes).
/// Lenient: also accepts single quotes and backslash escapes outside quotes,
/// like GLib's `g_shell_parse_argv` which GIO uses.
pub fn split_exec(exec: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(e @ ('"' | '`' | '$' | '\\')) => current.push(e),
                            Some(other) => {
                                current.push('\\');
                                current.push(other);
                            }
                            None => return Err("Unterminated escape in Exec".into()),
                        },
                        Some(other) => current.push(other),
                        None => return Err("Unterminated quote in Exec".into()),
                    }
                }
            }
            '\'' => {
                in_arg = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(other) => current.push(other),
                        None => return Err("Unterminated quote in Exec".into()),
                    }
                }
            }
            '\\' => {
                in_arg = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            c => {
                in_arg = true;
                current.push(c);
            }
        }
    }
    if in_arg {
        args.push(current);
    }
    Ok(args)
}

/// Quote an argument for a desktop entry `Exec` line.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .chars()
            // '%' must stay bare: quoted field codes are invalid.
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c))
    {
        return arg.to_owned();
    }
    let mut out = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// Whether an `Exec` template accepts a file or URI.
pub fn exec_takes_location(exec: &str) -> bool {
    ["%U", "%u", "%f", "%F"]
        .iter()
        .any(|code| exec.contains(code))
}

/// Insert `args` before the location field code (or Flatpak's `@@u`
/// file-forwarding marker), so `firefox %u` becomes
/// `firefox --profile /p %u` and Flatpak wrappers keep working.
pub fn insert_exec_args(exec: &str, args: &[String]) -> String {
    let Ok(parts) = split_exec(exec) else {
        return exec.to_owned();
    };
    let position = parts
        .iter()
        .position(|p| p.starts_with("@@") || exec_takes_location(p))
        .unwrap_or(parts.len());
    let mut out: Vec<String> = parts[..position].iter().map(|p| quote_arg(p)).collect();
    out.extend(args.iter().map(|a| quote_arg(a)));
    out.extend(parts[position..].iter().map(|p| quote_arg(p)));
    out.join(" ")
}

/// The `Exec` template without its field codes (`%u`, `%i`, …).
pub fn strip_field_codes(exec: &str) -> String {
    split_exec(exec)
        .map(|parts| {
            parts
                .iter()
                .filter(|p| !(p.len() == 2 && p.starts_with('%')))
                .map(|p| quote_arg(p))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|_| exec.to_owned())
}

/// Context for `Exec` field codes.
pub struct ExecContext<'a> {
    pub uri: &'a str,
    pub name: &'a str,
    pub icon_name: Option<&'a str>,
    pub desktop_file: Option<&'a Path>,
}

/// Expand an `Exec` template into argv for one URI.
pub fn expand_exec(exec: &str, ctx: &ExecContext) -> Result<Vec<String>, String> {
    let file_arg = || -> String {
        crate::resource::file_uri_to_path(ctx.uri)
            .map(|p| p.to_string_lossy().into_owned())
            // Non-local URIs are passed as-is, like GIO does.
            .unwrap_or_else(|| ctx.uri.to_owned())
    };

    let mut argv = Vec::new();
    let mut used_location = false;
    for arg in split_exec(exec)? {
        // Codes standing alone may expand to zero or several arguments.
        match arg.as_str() {
            "%i" => {
                if let Some(icon) = ctx.icon_name.filter(|i| !i.is_empty()) {
                    argv.push("--icon".to_owned());
                    argv.push(icon.to_owned());
                }
                continue;
            }
            "%U" | "%u" => {
                // No location: start the application without one.
                if !ctx.uri.is_empty() {
                    argv.push(ctx.uri.to_owned());
                }
                used_location = true;
                continue;
            }
            "%F" | "%f" => {
                if !ctx.uri.is_empty() {
                    argv.push(file_arg());
                }
                used_location = true;
                continue;
            }
            // Deprecated codes standing alone vanish instead of leaving "".
            "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => continue,
            _ => {}
        }

        let mut out = String::new();
        let mut chars = arg.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('%') => out.push('%'),
                Some('u') | Some('U') => {
                    out.push_str(ctx.uri);
                    used_location = true;
                }
                Some('f') | Some('F') => {
                    out.push_str(&file_arg());
                    used_location = true;
                }
                Some('c') => out.push_str(ctx.name),
                Some('k') => {
                    if let Some(path) = ctx.desktop_file {
                        out.push_str(&path.to_string_lossy());
                    }
                }
                // Deprecated (%d %D %n %N %v %m) or unknown codes are removed.
                Some(_) | None => {}
            }
        }
        argv.push(out);
    }

    if argv.is_empty() {
        return Err("Empty Exec".into());
    }
    // Same as GIO: an app without a field code still gets the location.
    if !used_location && !ctx.uri.is_empty() {
        argv.push(ctx.uri.to_owned());
    }
    Ok(argv)
}

/// A parsed application desktop entry.
#[derive(Debug, Clone)]
pub struct DesktopEntry {
    pub id: String,
    pub path: PathBuf,
    pub key_file: KeyFile,
    /// Index of the data directory it was found in (0 = most important).
    /// GIO lists applications per directory in this order.
    pub dir_rank: usize,
}

impl DesktopEntry {
    pub fn load(id: String, path: PathBuf, dir_rank: usize) -> Option<Self> {
        let text = std::fs::read_to_string(&path).ok()?;
        let key_file = KeyFile::parse(&text);
        // The spec mandates [Desktop Entry] to be the first group.
        if key_file.first_group() != Some(DESKTOP_GROUP) {
            return None;
        }
        Some(Self {
            id,
            path,
            key_file,
            dir_rank,
        })
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.key_file.string(DESKTOP_GROUP, key)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.key_file.boolean(DESKTOP_GROUP, key)
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        self.key_file.list(DESKTOP_GROUP, key)
    }

    pub fn name(&self, locales: &[String]) -> String {
        self.key_file
            .locale_string(DESKTOP_GROUP, "Name", locales)
            .unwrap_or_else(|| self.id.trim_end_matches(".desktop").to_owned())
    }

    pub fn is_application(&self) -> bool {
        self.get("Type").as_deref() == Some("Application")
    }

    /// `Hidden=true` means "deleted": it shadows entries with the same id.
    pub fn is_hidden(&self) -> bool {
        self.flag("Hidden")
    }

    pub fn mime_types(&self) -> Vec<String> {
        self.list("MimeType")
    }

    /// Port of `g_app_info_should_show()` plus GIO's `TryExec` check.
    pub fn should_show(&self, current_desktops: &[String]) -> bool {
        if self.flag("NoDisplay") || self.is_hidden() || self.get("Exec").is_none() {
            return false;
        }
        let only = self.list("OnlyShowIn");
        if !only.is_empty() && !only.iter().any(|d| current_desktops.contains(d)) {
            return false;
        }
        let not = self.list("NotShowIn");
        if not.iter().any(|d| current_desktops.contains(d)) {
            return false;
        }
        true
    }

    pub fn try_exec_ok(&self, find: impl Fn(&str) -> bool) -> bool {
        match self.get("TryExec") {
            Some(try_exec) if !try_exec.is_empty() => find(&try_exec),
            _ => true,
        }
    }

    /// Desktop actions whose `Exec` accepts a location.
    pub fn uri_actions(&self, locales: &[String]) -> Vec<(String, String, String)> {
        self.list("Actions")
            .into_iter()
            .filter_map(|action| {
                let group = format!("Desktop Action {action}");
                let exec = self.key_file.string(&group, "Exec")?;
                if !exec_takes_location(&exec) {
                    return None;
                }
                let name = self
                    .key_file
                    .locale_string(&group, "Name", locales)
                    .unwrap_or_else(|| action.clone());
                Some((action, name, exec))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX: &str = "\
# comment
[Desktop Entry]
Version=1.0
Name=Firefox
Name[cs]=Firefox CZ
Exec=firefox %u
Icon=firefox
Type=Application
MimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;
Actions=new-window;new-private-window;profile-manager;

[Desktop Action new-window]
Name=New Window
Exec=firefox --new-window %u

[Desktop Action new-private-window]
Name=New Private Window
Exec=firefox --private-window %u

[Desktop Action profile-manager]
Name=Profile Manager
Exec=firefox --ProfileManager
";

    fn entry(text: &str) -> DesktopEntry {
        DesktopEntry {
            id: "firefox.desktop".into(),
            path: "/usr/share/applications/firefox.desktop".into(),
            key_file: KeyFile::parse(text),
            dir_rank: 0,
        }
    }

    #[test]
    fn parses_entries() {
        let e = entry(FIREFOX);
        assert_eq!(e.name(&[]), "Firefox");
        assert_eq!(e.name(&locale_variants("cs_CZ.UTF-8")), "Firefox CZ");
        assert!(e.is_application());
        assert_eq!(
            e.mime_types(),
            [
                "text/html",
                "x-scheme-handler/http",
                "x-scheme-handler/https"
            ]
        );
        let actions = e.uri_actions(&[]);
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[1].0, "new-private-window");
        assert_eq!(actions[1].1, "New Private Window");
        assert!(e.should_show(&[]));
    }

    #[test]
    fn show_rules() {
        let base = "[Desktop Entry]\nType=Application\nExec=foo\n";
        assert!(!entry(&format!("{base}NoDisplay=true\n")).should_show(&[]));
        assert!(!entry(&format!("{base}Hidden=true\n")).should_show(&[]));
        let gnome = vec!["GNOME".to_owned()];
        assert!(!entry(&format!("{base}OnlyShowIn=KDE;\n")).should_show(&gnome));
        assert!(entry(&format!("{base}OnlyShowIn=KDE;GNOME;\n")).should_show(&gnome));
        assert!(!entry(&format!("{base}NotShowIn=GNOME;\n")).should_show(&gnome));
    }

    #[test]
    fn splits_exec() {
        assert_eq!(split_exec("foo bar  baz").unwrap(), ["foo", "bar", "baz"]);
        assert_eq!(
            split_exec(r#"sh -c "echo \"hi\" \$HOME" 'a b'"#).unwrap(),
            ["sh", "-c", "echo \"hi\" $HOME", "a b"]
        );
        assert!(split_exec("\"unterminated").is_err());
    }

    #[test]
    fn expands_exec_without_location() {
        let ctx = ExecContext {
            uri: "",
            name: "Browser",
            icon_name: None,
            desktop_file: None,
        };
        assert_eq!(expand_exec("firefox %u", &ctx).unwrap(), ["firefox"]);
        assert_eq!(
            expand_exec("chrome --profile-directory=Default %U", &ctx).unwrap(),
            ["chrome", "--profile-directory=Default"]
        );
        assert_eq!(expand_exec("editor %F", &ctx).unwrap(), ["editor"]);
        // No field code: nothing is appended either.
        assert_eq!(
            expand_exec("browser --new", &ctx).unwrap(),
            ["browser", "--new"]
        );
    }

    #[test]
    fn expands_exec() {
        let ctx = ExecContext {
            uri: "file:///tmp/a%20b.txt",
            name: "Editor",
            icon_name: Some("editor"),
            desktop_file: Some(Path::new("/x/editor.desktop")),
        };
        assert_eq!(
            expand_exec("editor %f", &ctx).unwrap(),
            ["editor", "/tmp/a b.txt"]
        );
        assert_eq!(
            expand_exec("editor %U", &ctx).unwrap(),
            ["editor", "file:///tmp/a%20b.txt"]
        );
        assert_eq!(
            expand_exec("editor %d %N %u", &ctx).unwrap(),
            ["editor", "file:///tmp/a%20b.txt"]
        );
        assert_eq!(
            expand_exec("editor %i --name=%c %k 100%%", &ctx).unwrap(),
            [
                "editor",
                "--icon",
                "editor",
                "--name=Editor",
                "/x/editor.desktop",
                "100%",
                "file:///tmp/a%20b.txt"
            ]
        );
        let web = ExecContext {
            uri: "https://example.com/?q=1",
            name: "Browser",
            icon_name: None,
            desktop_file: None,
        };
        assert_eq!(
            expand_exec("browser %i %f", &web).unwrap(),
            ["browser", "https://example.com/?q=1"]
        );
    }

    #[test]
    fn lists_and_escapes() {
        assert_eq!(split_list(r"a;b\;c;;d"), ["a", "b;c", "d"]);
        assert_eq!(unescape(r"a\sb\\c\nd"), "a b\\c\nd");
        assert_eq!(
            locale_variants("sr_RS.UTF-8@latin"),
            ["sr_RS@latin", "sr_RS", "sr@latin", "sr"]
        );
        assert!(locale_variants("C").is_empty());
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
            split_exec(&exec).unwrap(),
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
}
