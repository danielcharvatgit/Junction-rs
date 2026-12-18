//! Drawing the chooser window.

use eframe::egui::{self, Key};

use super::{close_id, entry_id, Choice, Chooser};
use crate::settings::Settings;
use crate::ui::app::Action;
use crate::ui::menu::main_menu;
use crate::ui::nav::Focus;
use crate::ui::tile::{tile, TileIcon, TILE_SIZE, TILE_SPACING};

impl Chooser {
    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings, keyboard: bool) -> Action {
        let mut action = Action::None;
        let entry_id = entry_id();
        let popup_open = egui::Popup::is_any_open(ui.ctx());

        if keyboard && !popup_open {
            self.navigate(ui.ctx());
            let entry_focused = ui.memory(|m| m.has_focus(entry_id));
            action = self.handle_keys(ui, entry_focused);
        } else {
            self.pending.clear();
        }

        egui::Panel::bottom("bar")
            .frame(egui::Frame::NONE.inner_margin(12))
            .show(ui, |ui| {
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                ui.horizontal(|ui| {
                    let menu =
                        ui.menu_button("☰", |ui| main_menu(ui, settings, Some(&self.location)));
                    if let Some(inner) = menu.inner {
                        if inner != Action::None {
                            action = inner;
                        }
                    }
                    self.menu_id = Some(menu.response.id);
                    menu.response.on_hover_text("Main Menu");

                    if self.resource.scheme == "http" {
                        ui.label("⚠").on_hover_text(
                            "This site has no security. An attacker could see any information \
                             you send, or control the content that you see.",
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if close_button(ui).on_hover_text("Close").clicked() {
                            action = Action::Done;
                        }
                        let width = ui.available_width();
                        let edit = if self.resource.is_file() {
                            // Files can't be edited, but can still be selected.
                            let mut text = self.location.as_str();
                            ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .id(entry_id)
                                    .hint_text("Location")
                                    .desired_width(width)
                                    .align(egui::Align2::CENTER_CENTER),
                            )
                        } else {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.location)
                                    .id(entry_id)
                                    .hint_text("Enter a link")
                                    .desired_width(width)
                                    .align(egui::Align2::CENTER_CENTER),
                            )
                        };
                        // Enter in the entry opens the selected application.
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            let close = !ui.input(|i| i.modifiers.command);
                            let selected = self.focus_back_tile();
                            action = self.activate(selected, close);
                        }
                    });
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            if self.choices.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(format!(
                        "No application found to open\n{}",
                        self.resource.content_type
                    ));
                });
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                let tile_action = self.grid(ui, settings.show_app_names);
                if tile_action != Action::None {
                    action = tile_action;
                }
            });
        });

        action
    }

    fn grid(&mut self, ui: &mut egui::Ui, show_names: bool) -> Action {
        let mut action = Action::None;
        let available = ui.available_width();
        let n = self.choices.len();
        self.columns = (((available + TILE_SPACING) / (TILE_SIZE + TILE_SPACING)).floor() as usize)
            .clamp(1, 5)
            .min(n);
        let rows = n.div_ceil(self.columns);
        let grid_height = rows as f32 * TILE_SIZE + (rows.saturating_sub(1)) as f32 * TILE_SPACING;
        let free = ui.available_height() - grid_height;
        if free > 0.0 {
            ui.add_space(free / 2.0);
        }

        let command = ui.input(|i| i.modifiers.command);
        // An open menu has the focus instead.
        let show_focus = self.keyboard_used && !egui::Popup::is_any_open(ui.ctx());
        let scroll_to = if std::mem::take(&mut self.scroll_to_focus) {
            self.focused_tile()
        } else {
            None
        };
        for row in 0..rows {
            let start = row * self.columns;
            let end = (start + self.columns).min(n);
            let count = end - start;
            let row_width = count as f32 * TILE_SIZE + (count - 1) as f32 * TILE_SPACING;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = TILE_SPACING;
                ui.add_space(((available - row_width) / 2.0).max(0.0) - TILE_SPACING);
                for index in start..end {
                    let (name, subtitle, icon, actions) = match &self.choices[index] {
                        Choice::App(app) => (
                            app.name.clone(),
                            app.subtitle.clone(),
                            app.icon.clone(),
                            app.actions
                                .iter()
                                .map(|a| (a.id.clone(), a.name.clone()))
                                .collect::<Vec<_>>(),
                        ),
                        Choice::ShowInFolder(_) => {
                            ("Open Location".to_owned(), None, None, Vec::new())
                        }
                    };
                    let tile_icon = match (&self.choices[index], &icon) {
                        (Choice::ShowInFolder(_), _) => TileIcon::Glyph("📁", 64.0),
                        (_, Some(path)) => TileIcon::File(path),
                        _ => TileIcon::Placeholder,
                    };
                    let tooltip = match (&self.choices[index], &subtitle) {
                        (Choice::ShowInFolder(_), _) => "View File in File Manager".to_owned(),
                        (Choice::App(_), Some(subtitle)) => format!("{name} — {subtitle}"),
                        (Choice::App(_), None) => name.clone(),
                    };
                    let response = tile(
                        ui,
                        egui::Id::unique(("junction-tile", index)),
                        &name,
                        subtitle.as_deref(),
                        tile_icon,
                        show_focus && self.focused_tile() == Some(index),
                        show_names,
                    )
                    .on_hover_text(tooltip);

                    if scroll_to == Some(index) {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        self.focus.set(Focus::Tile(index));
                        action = self.activate(index, !command);
                    } else if response.middle_clicked() {
                        action = self.activate(index, false);
                    }
                    if !actions.is_empty() {
                        response.context_menu(|ui| {
                            for (id, label) in &actions {
                                if ui.button(label).clicked() {
                                    action = self.activate_action(index, id);
                                    ui.close();
                                }
                            }
                        });
                    }
                }
            });
            if row + 1 < rows {
                ui.add_space(TILE_SPACING - ui.spacing().item_spacing.y);
            }
        }
        action
    }
}

/// A round button with a painted "×" (no font has a reliable glyph for it).
fn close_button(ui: &mut egui::Ui) -> egui::Response {
    let size = egui::Vec2::splat(ui.spacing().interact_size.y);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let response = ui.interact(rect, close_id(), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
    let visuals = ui.style().interact(&response);
    ui.painter()
        .circle_filled(rect.center(), rect.width() / 2.0, visuals.weak_bg_fill);
    let r = rect.width() * 0.18;
    let c = rect.center();
    let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
    ui.painter()
        .line_segment([c + egui::vec2(-r, -r), c + egui::vec2(r, r)], stroke);
    ui.painter()
        .line_segment([c + egui::vec2(-r, r), c + egui::vec2(r, -r)], stroke);
    response
}
