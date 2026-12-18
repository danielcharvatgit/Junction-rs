//! URI helpers without any filesystem access (port of parts of `util.js`).

/// The scheme of a URI (RFC 3986: `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ) ":"`).
pub fn uri_scheme(input: &str) -> Option<&str> {
    let (scheme, _) = input.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    // A single letter is most likely a Windows drive ("C:\foo").
    if !first.is_ascii_alphabetic() || scheme.len() < 2 {
        return None;
    }
    chars
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        .then_some(scheme)
}

/// Unwrap `x-junction://<resource>`.
pub fn unwrap_junction(input: &str) -> &str {
    input.strip_prefix("x-junction://").unwrap_or(input)
}

/// GIO used to mangle the inner `://` of `x-junction://` into `:0//`.
pub fn unmangle(input: &str) -> String {
    input.replace("file:0//", "file:///").replace(":0//", "://")
}

/// Percent-decode a URI path (lossy for invalid UTF-8).
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encode a filesystem path for use in a `file://` URI.
pub fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'/'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'='
            | b':'
            | b'@' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemes() {
        assert_eq!(uri_scheme("https://x.org"), Some("https"));
        assert_eq!(uri_scheme("mailto:a@b.c"), Some("mailto"));
        assert_eq!(uri_scheme("web+foo.bar-1:x"), Some("web+foo.bar-1"));
        assert_eq!(uri_scheme("C:\\Windows"), None);
        assert_eq!(uri_scheme("1http://x"), None);
        assert_eq!(uri_scheme("ht tp://x"), None);
        assert_eq!(uri_scheme("/etc/hosts"), None);
        assert_eq!(uri_scheme(":x"), None);
    }

    #[test]
    fn junction_wrapping() {
        assert_eq!(
            unwrap_junction("x-junction://https://x.org"),
            "https://x.org"
        );
        assert_eq!(unwrap_junction("https://x.org"), "https://x.org");
        assert_eq!(
            unmangle(unwrap_junction("x-junction://https:0//x.org")),
            "https://x.org"
        );
        assert_eq!(unmangle("file:0//etc/hosts"), "file:///etc/hosts");
    }

    #[test]
    fn percent_round_trip() {
        let path = "/tmp/a b/ü%#?.txt";
        let encoded = percent_encode_path(path);
        assert_eq!(encoded, "/tmp/a%20b/%C3%BC%25%23%3F.txt");
        assert_eq!(percent_decode(&encoded), path);
        // Invalid escapes are kept as they are.
        assert_eq!(percent_decode("100%zz%"), "100%zz%");
        // An escape at the very end is decoded too.
        assert_eq!(percent_decode("a%41"), "aA");
        assert_eq!(percent_decode("%41"), "A");
    }
}
