//! Command line: arguments, `--help` and `--list`.

use crate::platform::{self, Launcher};
use crate::resource::read_resource;
use crate::settings::Settings;
use crate::{NAME, VERSION};

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    /// Print what the chooser would offer.
    List(Vec<String>),
    /// Open the resources, or the welcome window without any.
    Open(Vec<String>),
    /// Nothing to do.
    Exit,
    UnknownOption(String),
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Command {
    let mut resources = Vec::new();
    let mut service = false;
    let mut list = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => resources.extend(args.by_ref()),
            "-h" | "--help" => return Command::Help,
            "-v" | "--version" => return Command::Version,
            "-l" | "--list" => list = true,
            "--terminate_after_init" | "--terminate-after-init" => return Command::Exit,
            // Was used by D-Bus activation / background autostart in the
            // GTK version; there is nothing to do without a resource.
            "--gapplication-service" => service = true,
            other if other.starts_with('-') && other.len() > 1 => {
                return Command::UnknownOption(arg)
            }
            _ => resources.push(arg),
        }
    }
    if list {
        Command::List(resources)
    } else if service && resources.is_empty() {
        Command::Exit
    } else {
        Command::Open(resources)
    }
}

/// The `--help` text.
pub fn help() -> String {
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

/// `--list`: show what the chooser would offer, for debugging.
pub fn print_options(resources: &[String]) {
    let settings = Settings::load();
    for input in resources {
        let resource = read_resource(input);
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
            if let Launcher::Exec { exec, .. } = &app.launcher {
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
    use super::*;

    #[test]
    fn help_starts_with_name_and_version() {
        let help = help();
        assert_eq!(help.lines().next(), Some("Junction Rust 1.13.2"));
        assert!(help.contains("\n  junction-rs [OPTION…] [URI…]\n"));
        assert!(help.contains("\nJunction Rust lets you choose"));
    }

    fn parsed(args: &[&str]) -> Command {
        parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn arguments() {
        let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parsed(&[]), Command::Open(vec![]));
        assert_eq!(parsed(&["a", "-"]), Command::Open(strings(&["a", "-"])));
        assert_eq!(parsed(&["a", "--help"]), Command::Help);
        assert_eq!(parsed(&["-v", "--nope"]), Command::Version);
        assert_eq!(
            parsed(&["a", "-l", "b"]),
            Command::List(strings(&["a", "b"]))
        );
        assert_eq!(
            parsed(&["a", "--", "--help", "--"]),
            Command::Open(strings(&["a", "--help", "--"]))
        );
        assert_eq!(parsed(&["--gapplication-service"]), Command::Exit);
        assert_eq!(
            parsed(&["--gapplication-service", "a"]),
            Command::Open(strings(&["a"]))
        );
        assert_eq!(parsed(&["--terminate_after_init", "a"]), Command::Exit);
        assert_eq!(
            parsed(&["--nope", "--help"]),
            Command::UnknownOption("--nope".to_owned())
        );
    }
}
