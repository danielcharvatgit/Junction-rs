//! Ordering the applications offered for a link.

/// How many recently used applications are remembered.
pub const MAX_RECENT: usize = 10;

/// The keys of the options to show, in order: `own` (Junction itself) is left
/// out, the recently used ones come first (most recent first), the others keep
/// their order. Duplicates are shown once.
pub fn order(candidates: &[String], recent: &[String], own: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(candidates.len());
    let available = |key: &String| key != own && candidates.contains(key);
    for key in recent.iter().filter(|key| available(key)) {
        if !out.contains(key) {
            out.push(key.clone());
        }
    }
    for key in candidates.iter().filter(|key| *key != own) {
        if !out.contains(key) {
            out.push(key.clone());
        }
    }
    out
}

/// The recently used list after `key` was used: `key` first, at most
/// [`MAX_RECENT`] entries, no duplicates.
pub fn remember(recent: &[String], key: &str) -> Vec<String> {
    std::iter::once(key.to_owned())
        .chain(recent.iter().filter(|k| *k != key).cloned())
        .take(MAX_RECENT)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn recent_first_and_own_left_out() {
        let candidates = v(&["firefox", "junction", "chrome", "brave"]);
        assert_eq!(
            order(&candidates, &v(&["brave", "gone", "junction"]), "junction"),
            v(&["brave", "firefox", "chrome"])
        );
        assert_eq!(
            order(&candidates, &[], "junction"),
            v(&["firefox", "chrome", "brave"])
        );
        assert_eq!(
            order(&candidates, &v(&["chrome", "brave"]), "none"),
            v(&["chrome", "brave", "firefox", "junction"])
        );
        assert_eq!(
            order(&v(&["a", "b", "a"]), &v(&["b", "b"]), ""),
            v(&["b", "a"])
        );
        assert!(order(&[], &v(&["a"]), "x").is_empty());
    }

    #[test]
    fn remember_moves_to_front() {
        assert_eq!(remember(&v(&["a", "b", "c"]), "c"), v(&["c", "a", "b"]));
        assert_eq!(remember(&[], "a"), v(&["a"]));
        let many: Vec<String> = (0..20).map(|i| i.to_string()).collect();
        let after = remember(&many, "x");
        assert_eq!(after.len(), MAX_RECENT);
        assert_eq!(after[0], "x");
        assert_eq!(after[1], "0");
    }
}
