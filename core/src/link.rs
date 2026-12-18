//! Understanding a link that was typed, opened or shared.

use crate::uri::{unmangle, unwrap_junction, uri_scheme};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The link to open, e.g. `https://example.org/a`.
    pub location: String,
    /// Lowercase URI scheme, e.g. `https`.
    pub scheme: String,
    /// `x-scheme-handler/<scheme>`.
    pub content_type: String,
}

impl Link {
    pub fn is_web(&self) -> bool {
        matches!(self.scheme.as_str(), "http" | "https")
    }
}

/// Find the link in some text: a link itself, `x-junction://<link>`, a bare
/// domain (`example.org/a` → `https://example.org/a`) or text shared from
/// another app that contains a web link somewhere ("Look: https://x.org").
/// None if there is no link.
pub fn classify(input: &str) -> Option<Link> {
    let input = unmangle(unwrap_junction(input.trim()));
    if input.is_empty() {
        return None;
    }
    let location = if input.contains(char::is_whitespace) {
        first_web_link(&input)?
    } else if uri_scheme(&input).is_some() && !looks_like_host_port(&input) {
        input
    } else if looks_like_domain(&input) {
        format!("https://{input}")
    } else {
        return None;
    };
    let scheme = uri_scheme(&location)?.to_ascii_lowercase();
    Some(Link {
        content_type: format!("x-scheme-handler/{scheme}"),
        location,
        scheme,
    })
}

/// The first `http://` or `https://` word of a text, without the
/// punctuation that usually follows a link in a sentence.
fn first_web_link(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|word| {
        let start = word
            .find("https://")
            .or_else(|| word.find("http://"))
            .or_else(|| {
                let lower = word.to_ascii_lowercase();
                lower.find("https://").or_else(|| lower.find("http://"))
            })?;
        let link =
            word[start..].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '"', '\'', '>']);
        (!link.ends_with("://")).then(|| link.to_owned())
    })
}

/// `localhost:8080` and `example.org:443/x` parse as a URI scheme, but are hosts.
fn looks_like_host_port(input: &str) -> bool {
    let Some((_, rest)) = input.split_once(':') else {
        return false;
    };
    let port = rest.split(['/', '?', '#']).next().unwrap_or("");
    !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())
}

/// `example.org`, `example.org/a?b`, `localhost:8080`.
fn looks_like_domain(input: &str) -> bool {
    let host = input.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    let valid = host
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '.'));
    valid && (host.contains('.') || host.eq_ignore_ascii_case("localhost"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(input: &str) -> Option<String> {
        classify(input).map(|link| link.location)
    }

    #[test]
    fn links_are_kept() {
        let link = classify("  https://example.org/a?b#c \n").unwrap();
        assert_eq!(link.location, "https://example.org/a?b#c");
        assert_eq!(link.scheme, "https");
        assert_eq!(link.content_type, "x-scheme-handler/https");
        assert!(link.is_web());

        let link = classify("mailto:someone@example.org").unwrap();
        assert_eq!(link.scheme, "mailto");
        assert!(!link.is_web());

        assert_eq!(classify("HTTP://X.org").unwrap().scheme, "http");
    }

    #[test]
    fn junction_links_are_unwrapped() {
        assert_eq!(
            location("x-junction://https://example.org"),
            Some("https://example.org".into())
        );
        assert_eq!(
            location("x-junction://https:0//example.org"),
            Some("https://example.org".into())
        );
    }

    #[test]
    fn domains_get_https() {
        assert_eq!(location("example.org"), Some("https://example.org".into()));
        assert_eq!(
            location("www.example.org/a/b?c=1"),
            Some("https://www.example.org/a/b?c=1".into())
        );
        assert_eq!(
            location("localhost:8080/x"),
            Some("https://localhost:8080/x".into())
        );
        assert_eq!(
            location("example.org:443"),
            Some("https://example.org:443".into())
        );
    }

    #[test]
    fn shared_text() {
        assert_eq!(
            location("Look at this: https://example.org/a, it's nice."),
            Some("https://example.org/a".into())
        );
        assert_eq!(location("(see http://x.org)"), Some("http://x.org".into()));
        assert_eq!(
            location("two https://a.org https://b.org"),
            Some("https://a.org".into())
        );
        assert_eq!(location("no link in here"), None);
        assert_eq!(location("broken https:// link"), None);
    }

    #[test]
    fn not_links() {
        assert_eq!(location(""), None);
        assert_eq!(location("   "), None);
        assert_eq!(location("hello"), None);
        assert_eq!(location(".org"), None);
        assert_eq!(location("example."), None);
        assert_eq!(location("a_b.org"), None);
    }
}
