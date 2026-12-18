//! The main menu shared by the welcome and chooser screens.

use eframe::egui;

use super::app::Action;
use crate::settings::{ColorScheme, Settings};

/// Show the menu; `copy_text` is what "Copy to Clipboard" copies.
pub fn main_menu(ui: &mut egui::Ui, settings: &mut Settings, copy_text: Option<&str>) -> Action {
    let mut action = Action::None;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut settings.color_scheme, ColorScheme::System, "🌓 System")
            .on_hover_text("Follow System Style");
        ui.selectable_value(&mut settings.color_scheme, ColorScheme::Light, "☀ Light")
            .on_hover_text("Light Style");
        ui.selectable_value(&mut settings.color_scheme, ColorScheme::Dark, "🌙 Dark")
            .on_hover_text("Dark Style");
    });
    ui.separator();
    if let Some(text) = copy_text {
        ui.checkbox(&mut settings.show_app_names, "Show App Names");
        if ui.button("Copy to Clipboard").clicked() {
            ui.ctx().copy_text(text.to_owned());
            ui.close();
        }
        ui.separator();
    }
    if ui.button("Preferences").clicked() {
        action = Action::ShowPreferences;
        ui.close();
    }
    if ui.button("Keyboard Shortcuts").clicked() {
        action = Action::ShowShortcuts;
        ui.close();
    }
    if ui.button(format!("About {}", crate::NAME)).clicked() {
        action = Action::ShowAbout;
        ui.close();
    }
    action
}
