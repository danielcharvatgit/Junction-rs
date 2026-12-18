//! Junction Rust lets you choose the application to open files and links.

// No console window for release builds on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod log;
mod platform;
mod resource;
mod settings;
mod ui;

pub const APP_ID: &str = "re.sonny.Junction";
pub use junction_core::{NAME, VERSION};

/// `--help` text.
fn help() -> String {
    let command = junction_core::TECHNICAL_NAME;
    format!(
        "\
{NAME} {VERSION}

Usage:
  {command} [OPTION…] [URI…]

{NAME} lets you choose the application to open files and links.

Options:
  -h, --help        Show help options
  -v, --version     Show the version
  -l, --list        Print the options offered for each URI and exit
  --terminate_after_init
                    Exit after initialization complete

<https://junction.sonny.re>"
    )
}

fn main() -> std::process::ExitCode {
    let mut resources = Vec::new();
    let mut after_separator = false;
    let mut service = false;
    let mut list = false;
    for arg in std::env::args().skip(1) {
        if after_separator {
            resources.push(arg);
            continue;
        }
        match arg.as_str() {
            "--" => after_separator = true,
            "-h" | "--help" => {
                println!("{}", help());
                return std::process::ExitCode::SUCCESS;
            }
            "-v" | "--version" => {
                println!("{}", junction_core::name_and_version());
                return std::process::ExitCode::SUCCESS;
            }
            "-l" | "--list" => list = true,
            "--terminate_after_init" | "--terminate-after-init" => {
                return std::process::ExitCode::SUCCESS;
            }
            // Was used by D-Bus activation / background autostart in the
            // GTK version; there is nothing to do without a resource.
            "--gapplication-service" => service = true,
            other if other.starts_with('-') && other.len() > 1 => {
                eprintln!("Unknown option {other}\n\n{}", help());
                return std::process::ExitCode::from(2);
            }
            _ => resources.push(arg),
        }
    }

    if list {
        print_options(&resources);
        return std::process::ExitCode::SUCCESS;
    }

    if service && resources.is_empty() {
        return std::process::ExitCode::SUCCESS;
    }

    match ui::run(resources) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            log::warn(&err);
            std::process::ExitCode::FAILURE
        }
    }
}

/// `--list`: show what the chooser would offer, for debugging.
fn print_options(resources: &[String]) {
    let settings = settings::Settings::load();
    for input in resources {
        let resource = resource::read_resource(input);
        println!(
            "{} ({}, {})",
            resource.location, resource.scheme, resource.content_type
        );
        let apps =
            platform::applications_for(&resource.content_type, &resource.location, &settings);
        for (index, app) in apps.iter().enumerate() {
            let subtitle = app
                .subtitle
                .as_ref()
                .map(|s| format!(" — {s}"))
                .unwrap_or_default();
            println!("  {}. {}{subtitle}  [{}]", index + 1, app.name, app.key);
            if let platform::Launcher::Exec { exec, .. } = &app.launcher {
                println!("     exec: {exec}");
            }
            if let Some(icon) = &app.icon {
                println!("     icon: {}", icon.display());
            }
            for action in &app.actions {
                println!("     action {}: {}", action.id, action.name);
            }
        }
        if apps.is_empty() {
            println!("  (no application)");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn help_starts_with_name_and_version() {
        let help = super::help();
        assert_eq!(help.lines().next(), Some("Junction Rust 1.13.1"));
        assert!(help.contains("\n  junction-rs [OPTION…] [URI…]\n"));
        assert!(help.contains("\nJunction Rust lets you choose"));
    }
}
