//! Minimal logging to stderr. Set `JUNCTION_DEBUG=1` for debug messages.

pub fn warn(message: &str) {
    eprintln!("{}: {message}", junction_core::TECHNICAL_NAME);
}

pub fn debug(message: &str) {
    if std::env::var_os("JUNCTION_DEBUG").is_some() {
        eprintln!("{} (debug): {message}", junction_core::TECHNICAL_NAME);
    }
}
