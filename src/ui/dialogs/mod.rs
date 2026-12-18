//! About, keyboard shortcuts and preferences windows.
//!
//! Each is its own native window (an egui immediate viewport): the window
//! manager draws its title bar and close button. Escape closes it too.

mod about;
mod preferences;
mod shortcuts;

pub use about::about;
pub use preferences::preferences;
pub use shortcuts::shortcuts;

use eframe::egui::{self, Key, Modifiers};

use super::focus_ring;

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
            let add_contents = |ui: &mut egui::Ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    add_contents(ui);
                    focus_ring::scroll_to_focus(ui);
                });
            };
            if class == egui::ViewportClass::EmbeddedWindow {
                // The backend can't open windows: egui shows it inside.
                add_contents(ui);
            } else {
                egui::CentralPanel::default().show(ui, add_contents);
            }
        }
        // An embedded window is part of the main one, which draws the ring.
        if class != egui::ViewportClass::EmbeddedWindow {
            focus_ring::show(ui.ctx());
        }
        close
    });
    if close {
        *open = false;
    }
}
