//! Profiles of Chromium based browsers, from their `Local State` file.

use std::path::Path;

use super::Profile;

pub fn profiles(root: &Path) -> Vec<Profile> {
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
fn parse_local_state(text: &str) -> Vec<(String, String)> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
