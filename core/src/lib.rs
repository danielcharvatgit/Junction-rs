//! Platform independent core of Junction Rust, shared by the desktop app
//! and the Android app (through JNI).

pub mod link;
pub mod options;
pub mod uri;

/// The name shown to people.
pub const NAME: &str = "Junction Rust";
/// The technical name (package, executable).
pub const TECHNICAL_NAME: &str = "junction-rs";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Shown instead of the "make default" button when Junction Rust is the
/// default browser.
pub const DEFAULT_MESSAGE: &str = "Junction Rust is default for opening links";

/// "Junction Rust 1.13.1"
pub fn name_and_version() -> String {
    format!("{NAME} {VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(NAME, "Junction Rust");
        assert_eq!(TECHNICAL_NAME, "junction-rs");
        assert_eq!(VERSION, "1.13.1");
        assert_eq!(name_and_version(), "Junction Rust 1.13.1");
        assert!(DEFAULT_MESSAGE.starts_with(NAME));
    }
}
