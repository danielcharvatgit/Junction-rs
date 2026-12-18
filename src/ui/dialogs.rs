//! About, keyboard shortcuts and preferences windows (port of `about.js`
//! and `ShortcutsWindow.blp`).
//!
//! Each is its own native window (an egui immediate viewport): the window
//! manager draws its title bar and close button. Escape closes it too.

use eframe::egui::{self, Key, Modifiers};

use crate::platform::{self, Browser};
use crate::settings::{BrowserMode, ColorScheme, Settings};
use crate::{NAME, VERSION};

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}

pub fn debug_info() -> String {
    let os_release = platform::os_release();
    #[cfg(target_os = "linux")]
    let flatpak = platform::linux::flatpak_version()
        .map(|v| format!("flatpak {v}\n"))
        .unwrap_or_default();
    #[cfg(not(target_os = "linux"))]
    let flatpak = String::new();
    let argv: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    format!(
        "{NAME}:
version {VERSION}
argv {argv}
cwd {cwd}

Powered by:
egui {egui}
{flatpak}
Environment:
OS {os_name} {os_version}
$XDG_DATA_DIRS {xdg_data_dirs}
$PATH {path}
$FLATPAK_ID {flatpak_id}
$XDG_CURRENT_DESKTOP {desktop}
$XDG_SESSION_TYPE {session}",
        argv = argv.join(" "),
        egui = "0.38",
        os_name = os_release.get("NAME").cloned().unwrap_or_default(),
        os_version = os_release.get("VERSION").cloned().unwrap_or_default(),
        xdg_data_dirs = env("XDG_DATA_DIRS"),
        path = env("PATH"),
        flatpak_id = env("FLATPAK_ID"),
        desktop = env("XDG_CURRENT_DESKTOP"),
        session = env("XDG_SESSION_TYPE"),
    )
}

/// Show a dialog window while `*open`; Escape, Ctrl+W or the window's
/// close button set it to false.
fn dialog(
    ctx: &egui::Context,
    key: &str,
    title: &str,
    size: [f32; 2],
    open: &mut bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let id = egui::ViewportId::from_hash_of(("junction-dialog", key));
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_app_id(crate::APP_ID)
        .with_inner_size(size)
        .with_min_inner_size([280.0, 200.0]);
    let mut add_contents = Some(add_contents);
    let close = ctx.show_viewport_immediate(id, builder, |ui, class| {
        let close = ui.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Escape)
                || i.consume_key(Modifiers::COMMAND, Key::W)
                || i.viewport().close_requested()
        });
        if let Some(add_contents) = add_contents.take() {
            if class == egui::ViewportClass::EmbeddedWindow {
                // The backend can't open windows: egui shows it inside.
                add_contents(ui);
            } else {
                egui::CentralPanel::default().show(ui, add_contents);
            }
        }
        close
    });
    if close {
        *open = false;
    }
}

pub fn about(ctx: &egui::Context, open: &mut bool) {
    dialog(
        ctx,
        "about",
        &format!("About {NAME}"),
        [440.0, 600.0],
        open,
        |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::Image::from_bytes(
                            "bytes://re.sonny.Junction.svg",
                            super::APP_ICON_SVG,
                        )
                        .fit_to_exact_size(egui::vec2(96.0, 96.0)),
                    );
                    ui.heading(NAME);
                    ui.label("Sonny Piers");
                    ui.label(format!("Version {VERSION}"));
                    ui.hyperlink_to("Website", "https://junction.sonny.re");
                    ui.hyperlink_to(
                        "Report an Issue",
                        "https://github.com/sonnyp/Junction/issues",
                    );
                });
                ui.separator();
                egui::Grid::new("credits").num_columns(2).show(ui, |ui| {
                    for (title, people) in [
                        ("Developers", &["Sonny Piers https://sonny.re"][..]),
                        (
                            "Designers",
                            &[
                                "Sonny Piers https://sonny.re",
                                "Tobias Bernard <tbernard@gnome.org>",
                            ][..],
                        ),
                        ("Artists", &["Tobias Bernard <tbernard@gnome.org>"][..]),
                        (
                            "Contributors",
                            &["Patrick Decat https://github.com/pdecat"][..],
                        ),
                    ] {
                        ui.strong(title);
                        ui.vertical(|ui| {
                            for person in people {
                                ui.label(*person);
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.label("© 2021-2024 Sonny Piers");
                ui.hyperlink_to(
                    "GNU General Public License, version 3 or later",
                    "https://www.gnu.org/licenses/gpl-3.0.html",
                );
                egui::CollapsingHeader::new("Troubleshooting").show(ui, |ui| {
                    let info = debug_info();
                    if ui.button("Copy debug info").clicked() {
                        ui.ctx().copy_text(info.clone());
                    }
                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .show(ui, |ui| {
                            ui.monospace(info);
                        });
                });
            });
        },
    );
}

const SHORTCUTS: &[(&str, &str)] = &[
    (
        "Escape / Ctrl+W",
        "Discard and close (closes a dialog window)",
    ),
    ("Ctrl+C", "Copy to Clipboard"),
    ("← →", "Next/previous application, or window element"),
    ("↑ ↓", "Move between applications and window elements"),
    ("Tab / Shift+Tab", "Next/previous element"),
    ("Return / Space", "Open with selected application"),
    (
        "Ctrl+Return / Ctrl+Space",
        "Open with selected application and stay active",
    ),
    (
        "Ctrl+Click / Middle Click",
        "Open with application and stay active",
    ),
    ("Right Click", "Application actions (e.g. private window)"),
    ("1…9", "Open with application at position"),
    ("Ctrl+?", "Keyboard Shortcuts"),
    ("Ctrl+Q", "Quit"),
];

pub fn shortcuts(ctx: &egui::Context, open: &mut bool) {
    dialog(
        ctx,
        "shortcuts",
        "Keyboard Shortcuts",
        [560.0, 400.0],
        open,
        |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("shortcuts")
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        for (keys, description) in SHORTCUTS {
                            ui.monospace(*keys);
                            ui.label(*description);
                            ui.end_row();
                        }
                    });
            });
        },
    );
}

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
            egui::ScrollArea::vertical().show(ui, |ui| {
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
            });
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
pub fn web_targets(browsers: &[Browser]) -> Vec<(String, String)> {
    let mut targets = Vec::new();
    for browser in browsers {
        targets.push((browser.app.key.clone(), browser.app.name.clone()));
        for (key, name) in &browser.profiles {
            targets.push((key.clone(), format!("{} — {name}", browser.app.name)));
        }
    }
    targets
}
