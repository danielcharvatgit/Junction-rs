//! The About window.

use eframe::egui;

use super::dialog;
use crate::platform;
use crate::ui::{APP_ICON_SVG, APP_ICON_URI};
use crate::{NAME, VERSION};

pub fn about(ctx: &egui::Context, open: &mut bool) {
    dialog(
        ctx,
        "about",
        &format!("About {NAME}"),
        [440.0, 600.0],
        open,
        |ui| {
            ui.vertical_centered(|ui| {
                ui.add(
                    egui::Image::from_bytes(APP_ICON_URI, APP_ICON_SVG)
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
        },
    );
}

/// What to paste into a bug report.
fn debug_info() -> String {
    let os_release = platform::os_release();
    let flatpak = platform::flatpak_version()
        .map(|v| format!("flatpak {v}\n"))
        .unwrap_or_default();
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

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}
