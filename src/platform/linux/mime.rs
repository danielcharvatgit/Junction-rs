//! `mimeapps.list` associations and the shared-mime-info type hierarchy.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::platform::desktop_entry::{split_list, KeyFile};

/// User/system preferences from `mimeapps.list` files.
#[derive(Debug, Default)]
pub struct Associations {
    defaults: HashMap<String, Vec<String>>,
    added: HashMap<String, Vec<String>>,
    removed: HashMap<String, HashSet<String>>,
}

impl Associations {
    /// Files in precedence order, per the MIME Applications Associations spec.
    pub fn files(
        config_dirs: &[PathBuf],
        data_dirs: &[PathBuf],
        desktops: &[String],
    ) -> Vec<PathBuf> {
        let names: Vec<String> = desktops
            .iter()
            .map(|d| format!("{}-mimeapps.list", d.to_lowercase()))
            .chain(std::iter::once("mimeapps.list".to_owned()))
            .collect();
        let mut files = Vec::new();
        for dir in config_dirs {
            files.extend(names.iter().map(|n| dir.join(n)));
        }
        for dir in data_dirs {
            files.extend(names.iter().map(|n| dir.join("applications").join(n)));
        }
        files
    }

    pub fn load(config_dirs: &[PathBuf], data_dirs: &[PathBuf], desktops: &[String]) -> Self {
        let texts: Vec<String> = Self::files(config_dirs, data_dirs, desktops)
            .iter()
            .filter_map(|f| std::fs::read_to_string(f).ok())
            .collect();
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        Self::parse_all(&refs)
    }

    /// Merge files given in precedence order (most important first).
    pub fn parse_all(texts: &[&str]) -> Self {
        let mut associations = Self::default();
        for text in texts {
            let key_file = KeyFile::parse(text);
            for (group, target) in [
                ("Default Applications", &mut associations.defaults),
                ("Added Associations", &mut associations.added),
            ] {
                for (mime, ids) in key_file_group(&key_file, group) {
                    let list = target.entry(mime).or_default();
                    for id in ids {
                        if !list.contains(&id) {
                            list.push(id);
                        }
                    }
                }
            }
            for (mime, ids) in key_file_group(&key_file, "Removed Associations") {
                associations.removed.entry(mime).or_default().extend(ids);
            }
        }
        associations
    }

    pub fn defaults(&self, mime: &str) -> &[String] {
        self.defaults
            .get(mime)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn added(&self, mime: &str) -> &[String] {
        self.added.get(mime).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn removed(&self, mime: &str) -> HashSet<String> {
        self.removed.get(mime).cloned().unwrap_or_default()
    }
}

fn key_file_group(key_file: &KeyFile, group: &str) -> Vec<(String, Vec<String>)> {
    key_file
        .keys(group)
        .into_iter()
        .map(|key| {
            let ids = key_file
                .raw(group, &key)
                .map(split_list)
                .unwrap_or_default();
            (key, ids)
        })
        .collect()
}

/// MIME type aliases and parent types (`mime/aliases`, `mime/subclasses`).
#[derive(Debug, Default)]
pub struct MimeDb {
    aliases: HashMap<String, String>,
    parents: HashMap<String, Vec<String>>,
}

impl MimeDb {
    pub fn load(data_dirs: &[PathBuf]) -> Self {
        let read = |name: &str| -> String {
            data_dirs
                .iter()
                .rev() // less important first so that important ones win
                .filter_map(|d| std::fs::read_to_string(d.join("mime").join(name)).ok())
                .collect::<Vec<_>>()
                .join("\n")
        };
        Self::from_parts(&read("subclasses"), &read("aliases"))
    }

    pub fn from_parts(subclasses: &str, aliases: &str) -> Self {
        let mut db = Self::default();
        for line in aliases.lines() {
            if let Some((alias, canonical)) = line.split_once(' ') {
                db.aliases
                    .insert(alias.trim().to_owned(), canonical.trim().to_owned());
            }
        }
        for line in subclasses.lines() {
            if let Some((child, parent)) = line.split_once(' ') {
                let parents = db.parents.entry(child.trim().to_owned()).or_default();
                let parent = parent.trim().to_owned();
                if !parents.contains(&parent) {
                    parents.push(parent);
                }
            }
        }
        db
    }

    pub fn unalias<'a>(&'a self, mime: &'a str) -> &'a str {
        self.aliases.get(mime).map(String::as_str).unwrap_or(mime)
    }

    /// The type itself followed by all its ancestors (breadth first).
    /// `text/*` types implicitly derive from `text/plain`.
    pub fn with_parents(&self, mime: &str) -> Vec<String> {
        let mut result = vec![self.unalias(mime).to_owned()];
        let mut i = 0;
        while i < result.len() {
            let current = result[i].clone();
            let mut parents = self.parents.get(&current).cloned().unwrap_or_default();
            if current.starts_with("text/") && current != "text/plain" {
                parents.push("text/plain".to_owned());
            }
            for parent in parents {
                let parent = self.unalias(&parent).to_owned();
                if !result.contains(&parent) {
                    result.push(parent);
                }
            }
            i += 1;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_associations_in_order() {
        let a = Associations::parse_all(&[
            "[Default Applications]\nx-scheme-handler/https=user.desktop;\n[Added Associations]\nimage/png=viewer.desktop;\n",
            "[Default Applications]\nx-scheme-handler/https=system.desktop;user.desktop\n[Removed Associations]\nimage/png=bad.desktop\n",
        ]);
        assert_eq!(
            a.defaults("x-scheme-handler/https"),
            ["user.desktop", "system.desktop"]
        );
        assert_eq!(a.added("image/png"), ["viewer.desktop"]);
        assert!(a.removed("image/png").contains("bad.desktop"));
        assert!(a.defaults("nope").is_empty());
    }

    #[test]
    fn mime_hierarchy() {
        let db = MimeDb::from_parts(
            "application/x-shellscript application/x-executable\napplication/x-shellscript text/plain\n",
            "application/x-sh application/x-shellscript\n",
        );
        assert_eq!(
            db.with_parents("application/x-sh"),
            [
                "application/x-shellscript",
                "application/x-executable",
                "text/plain"
            ]
        );
        assert_eq!(
            db.with_parents("text/x-rust"),
            ["text/x-rust", "text/plain"]
        );
        assert_eq!(db.with_parents("text/plain"), ["text/plain"]);
    }
}
