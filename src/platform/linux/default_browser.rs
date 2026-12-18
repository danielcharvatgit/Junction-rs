//! Being the default web browser (`xdg-mime`, `xdg-settings`).

use super::process::run_sync;
use super::SELF_DESKTOP_ID;

const WEB_TYPES: &[&str] = &[
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
    "text/xml",
    "application/xhtml+xml",
];

/// The URL schemes Junction must handle to count as the default browser.
const WEB_SCHEMES: &[&str] = &["x-scheme-handler/http", "x-scheme-handler/https"];

/// Make Junction the default web browser.
pub fn set_default_for_web() -> bool {
    let mut argv = vec![
        "xdg-mime".to_owned(),
        "default".to_owned(),
        SELF_DESKTOP_ID.to_owned(),
    ];
    argv.extend(WEB_TYPES.iter().map(|t| t.to_string()));
    let mime_ok = run_sync(argv).is_some();
    // Not supported on every desktop; the xdg-mime call is what matters.
    let _ = run_sync(vec![
        "xdg-settings".into(),
        "set".into(),
        "default-web-browser".into(),
        SELF_DESKTOP_ID.into(),
    ]);
    mime_ok
}

/// Whether Junction is the default handler for web links (http and https).
pub fn is_default_for_web() -> bool {
    let answers: Vec<Option<String>> = WEB_SCHEMES
        .iter()
        .map(|t| {
            run_sync(vec![
                "xdg-mime".into(),
                "query".into(),
                "default".into(),
                (*t).to_owned(),
            ])
            .map(|out| String::from_utf8_lossy(&out).into_owned())
        })
        .collect();
    all_handled_by_self(&answers)
}

/// `answers`: the `xdg-mime query default` output per scheme, `None` if the
/// query failed. True only if every scheme names Junction.
fn all_handled_by_self(answers: &[Option<String>]) -> bool {
    !answers.is_empty()
        && answers
            .iter()
            .all(|a| a.as_deref().map(str::trim) == Some(SELF_DESKTOP_ID))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_for_web_decision() {
        let me = || Some("cz.junction_rs.Junction_Rs.desktop\n".to_owned());
        assert!(all_handled_by_self(&[me(), me()]));
        assert!(!all_handled_by_self(&[
            me(),
            Some("firefox.desktop\n".to_owned())
        ]));
        assert!(!all_handled_by_self(&[me(), None]));
        assert!(!all_handled_by_self(&[Some(String::new()), me()]));
        assert!(!all_handled_by_self(&[]));
    }
}
