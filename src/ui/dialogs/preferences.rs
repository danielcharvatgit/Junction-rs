//! The Preferences window.

use eframe::egui;

use super::dialog;
use crate::platform::{self, Browser};
use crate::settings::{BrowserMode, ColorScheme, Settings};
use crate::ui::focus_ring;

/// Preferences: appearance, browser profiles, web links.
pub fn preferences(
    ctx: &egui::Context,
    open: &mut bool,
    settings: &mut Settings,
    browsers: &mut Option<Vec<Browser>>,
) {
    let browsers = browsers.get_or_insert_with(platform::browsers);
    dialog(
        ctx,
        "preferences",
        "Preferences",
        [520.0, 560.0],
        open,
        |ui| {
            ui.heading("Appearance");
            ui.horizontal(|ui| {
                ui.label("Style");
                ui.selectable_value(&mut settings.color_scheme, ColorScheme::System, "System");
                ui.selectable_value(&mut settings.color_scheme, ColorScheme::Light, "Light");
                ui.selectable_value(&mut settings.color_scheme, ColorScheme::Dark, "Dark");
            });
            ui.checkbox(&mut settings.show_app_names, "Show app names");

            ui.separator();
            ui.heading("Web links");
            let targets = web_targets(browsers);
            let current = settings
                .web_default
                .as_ref()
                .and_then(|key| targets.iter().find(|(k, _)| k == key))
                .map(|(_, label)| label.clone())
                .unwrap_or_else(|| "Ask every time".to_owned());
            ui.horizontal(|ui| {
                let label = ui.label("Open web links in");
                egui::ComboBox::from_id_salt("web-default")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut settings.web_default, None, "Ask every time");
                        for (key, label) in &targets {
                            ui.selectable_value(
                                &mut settings.web_default,
                                Some(key.clone()),
                                label,
                            );
                        }
                        focus_ring::scroll_to_focus(ui);
                    })
                    .response
                    .labelled_by(label.id);
            });
            ui.weak("Links opened with x-junction:// always ask.");
            ui.checkbox(
                &mut settings.show_web_apps,
                "Offer installed web apps (PWAs) for matching links",
            );

            ui.separator();
            ui.heading("Browsers");
            if browsers.is_empty() {
                ui.weak("No web browser found.");
            }
            for browser in browsers.iter() {
                let id = browser.app.id.clone();
                ui.horizontal(|ui| {
                    let mut visible = !settings.hidden.contains(&id);
                    let name = ui.strong(&browser.app.name);
                    if browser.profiles.len() >= 2 {
                        let mut mode = settings.browser_mode(&id);
                        egui::ComboBox::from_id_salt(("browser-mode", &id))
                            .selected_text(mode_label(mode))
                            .show_ui(ui, |ui| {
                                for m in [
                                    BrowserMode::Profiles,
                                    BrowserMode::BrowserOnly,
                                    BrowserMode::Hidden,
                                ] {
                                    ui.selectable_value(&mut mode, m, mode_label(m));
                                }
                            })
                            .response
                            .labelled_by(name.id);
                        if mode == BrowserMode::Profiles {
                            settings.browsers.remove(&id);
                        } else {
                            settings.browsers.insert(id.clone(), mode);
                        }
                    } else if ui.checkbox(&mut visible, "Show").changed() {
                        set_hidden(settings, &id, !visible);
                    }
                });
                if browser.profiles.len() >= 2
                    && settings.browser_mode(&id) == BrowserMode::Profiles
                {
                    ui.indent(("profiles", &id), |ui| {
                        for (key, name) in &browser.profiles {
                            let mut visible = !settings.hidden.contains(key);
                            if ui.checkbox(&mut visible, name).changed() {
                                set_hidden(settings, key, !visible);
                            }
                        }
                    });
                }
            }
            if ui.button("Rescan browsers").clicked() {
                *browsers = platform::browsers();
            }
        },
    );
}

fn set_hidden(settings: &mut Settings, key: &str, hidden: bool) {
    if hidden {
        settings.hidden.insert(key.to_owned());
    } else {
        settings.hidden.remove(key);
    }
}

fn mode_label(mode: BrowserMode) -> &'static str {
    match mode {
        BrowserMode::Profiles => "Ask which profile",
        BrowserMode::BrowserOnly => "Browser only",
        BrowserMode::Hidden => "Hidden",
    }
}

/// `(target key, label)` for every browser and browser profile.
fn web_targets(browsers: &[Browser]) -> Vec<(String, String)> {
    let mut targets = Vec::new();
    for browser in browsers {
        targets.push((browser.app.key.clone(), browser.app.name.clone()));
        for (key, name) in &browser.profiles {
            targets.push((key.clone(), format!("{} — {name}", browser.app.name)));
        }
    }
    targets
}
