//! Junction Rust lets you choose the application to open files and links.

// No console window for release builds on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod cli;
mod log;
mod platform;
mod resource;
mod settings;
mod ui;

use std::process::ExitCode;

use cli::Command;

pub const APP_ID: &str = "cz.junction_rs.Junction_Rs";
pub use junction_core::{NAME, VERSION};

fn main() -> ExitCode {
    match cli::parse(std::env::args().skip(1)) {
        Command::Help => println!("{}", cli::help()),
        Command::Version => println!("{}", junction_core::name_and_version()),
        Command::List(resources) => cli::print_options(&resources),
        Command::Exit => {}
        Command::UnknownOption(option) => {
            eprintln!("Unknown option {option}\n\n{}", cli::help());
            return ExitCode::from(2);
        }
        Command::Open(resources) => {
            if let Err(err) = ui::run(resources) {
                log::warn(&err);
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
