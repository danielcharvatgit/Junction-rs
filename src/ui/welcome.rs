//! Welcome screen (port of `welcome.js` / `welcome.blp`).

use eframe::egui;

use super::app::Action;
use super::menu::main_menu;
use super::{APP_ICON_SVG, APP_ICON_URI};
use crate::log;
use crate::platform;
use crate::settings::Settings;

fn open_url(url: &str) {
    if let Err(err) = open::that_detached(url) {
        log::warn(&format!("Could not open {url}: {err}"));
    }
}

/// Shown instead of the button when Junction Rust is the default browser.
pub use junction_core::DEFAULT_MESSAGE;

/// The button that makes Junction Rust the default browser.
pub const SET_DEFAULT: &str = "Set Junction Rust as default for Web";

pub fn show(ui: &mut egui::Ui, settings: &mut Settings, default_for_web: &mut bool) -> Action {
    let mut action = Action::None;

    egui::Panel::top("welcome-header").show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui
                .button("ℹ")
                .on_hover_text(format!("About {}", crate::NAME))
                .clicked()
            {
                action = Action::ShowAbout;
            }
            let menu = ui.menu_button("☰", |ui| main_menu(ui, settings, None));
            if let Some(inner) = menu.inner {
                if inner != Action::None {
                    action = inner;
                }
            }
        });
    });

    egui::CentralPanel::default().show(ui, |ui| {
        ui.vertical_centered(|ui| {
            let height = 128.0 + 14.0 * 2.0 + 2.0 * ui.spacing().interact_size.y;
            ui.add_space(((ui.available_height() - height) / 2.0).max(0.0));
            ui.add(
                egui::Image::from_bytes(APP_ICON_URI, APP_ICON_SVG)
                    .fit_to_exact_size(egui::vec2(128.0, 128.0)),
            );
            ui.add_space(14.0);
            if ui.link(format!("Test {}", crate::NAME)).clicked() {
                open_url("https://junction.sonny.re/demo");
            }
            ui.add_space(14.0);
            if *default_for_web {
                ui.label(DEFAULT_MESSAGE);
            } else if ui.button(SET_DEFAULT).clicked() {
                let success = platform::set_default_for_web();
                *default_for_web = platform::is_default_for_web();
                open_url(&format!(
                    "https://junction.sonny.re/{}",
                    if success { "success" } else { "error" }
                ));
            }
        });
    });

    action
}
