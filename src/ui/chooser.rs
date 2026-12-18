//! The application chooser (port of `window.js` / `window.blp`).

use std::path::PathBuf;

use eframe::egui::{self, Key, Modifiers};

use super::nav::{Focus, FocusState, Nav};
use super::tile::{tile, TileIcon, TILE_SIZE, TILE_SPACING};
use super::{main_menu, Action};
use crate::log;
use crate::platform::{self, App};
use crate::resource::{read_resource, Resource};
use crate::settings::Settings;

/// One tile in the chooser.
#[allow(clippy::large_enum_variant)] // a handful of values, never moved in hot paths
enum Choice {
    App(App),
    /// "Open Location": reveal the file in the file manager.
    ShowInFolder(PathBuf),
}

fn web_location(resource: &Resource, location: &str) -> String {
    let trimmed = location.trim();
    let is_web = matches!(resource.scheme.as_str(), "http" | "https");
    if is_web
        && !trimmed.is_empty()
        && !trimmed.starts_with(['/', '~'])
        && crate::resource::uri_scheme(trimmed).is_none()
    {
        format!("https://{trimmed}")
    } else {
        location.to_owned()
    }
}

/// Id of the location entry.
fn entry_id() -> egui::Id {
    egui::Id::unique("junction-entry")
}

/// Id of the close button.
fn close_id() -> egui::Id {
    egui::Id::unique("junction-close")
}

pub struct Chooser {
    resource: Resource,
    /// The (possibly edited) location in the entry.
    location: String,
    choices: Vec<Choice>,
    /// Keyboard focus: a tile or one of the window elements.
    focus: FocusState,
    /// Navigation keys taken from the input, applied in the next `show`.
    pending: Vec<Nav>,
    /// Id of the menu button, known once it was shown.
    menu_id: Option<egui::Id>,
    /// Show the focus highlight only once the keyboard is used,
    /// like GTK's focus-visible.
    keyboard_used: bool,
    columns: usize,
    error: Option<String>,
}

impl Chooser {
    pub fn new(input: &str, settings: &Settings) -> Self {
        Self::from_resource(read_resource(input), settings)
    }

    /// The browser chooser without a location, shown when Junction is the
    /// default browser and is started without a link.
    pub fn web(settings: &Settings) -> Self {
        Self::from_resource(
            Resource {
                location: String::new(),
                scheme: "https".to_owned(),
                content_type: "x-scheme-handler/https".to_owned(),
            },
            settings,
        )
    }

    fn from_resource(resource: Resource, settings: &Settings) -> Self {
        log::debug(&format!("{resource:?}"));

        let mut choices: Vec<Choice> =
            platform::applications_for(&resource.content_type, &resource.location, settings)
                .into_iter()
                .map(Choice::App)
                .collect();
        if resource.is_file()
            && !["inode/directory", "application/octet-stream"]
                .contains(&resource.content_type.as_str())
        {
            choices.push(Choice::ShowInFolder(PathBuf::from(&resource.location)));
        }

        Self::with_choices(resource, choices)
    }

    fn with_choices(resource: Resource, choices: Vec<Choice>) -> Self {
        Self {
            location: resource.location.clone(),
            focus: FocusState::new(choices.len()),
            resource,
            choices,
            pending: Vec::new(),
            menu_id: None,
            keyboard_used: false,
            columns: 1,
            error: None,
        }
    }

    /// Recompute the options after settings changed.
    pub fn reload(&mut self, settings: &Settings) {
        let location = std::mem::take(&mut self.location);
        let focus = self.focus.clone();
        let keyboard_used = self.keyboard_used;
        *self = Self::from_resource(self.resource.clone(), settings);
        self.location = location;
        self.focus = focus;
        self.keyboard_used = keyboard_used;
    }

    /// The focused tile, if a tile has the focus.
    fn focused_tile(&self) -> Option<usize> {
        match self.focus.focus {
            Focus::Tile(index) if index < self.choices.len() => Some(index),
            _ => None,
        }
    }

    /// Take the navigation keys (arrows, Tab, Shift+Tab) out of the raw
    /// input before egui sees them, so egui's own focus navigation doesn't
    /// interfere. Left/Right stay with the location entry while they move
    /// its text cursor.
    pub fn take_nav_keys(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let entry_focused = ctx.memory(|m| m.has_focus(entry_id()));
        let text_len = self.location.chars().count();
        let caret = || {
            egui::TextEdit::load_state(ctx, entry_id())
                .and_then(|state| state.cursor.char_range())
                .map(|range| (range.primary.index.0, range.secondary.index.0))
        };
        let pending = &mut self.pending;
        raw.events.retain(|event| {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let nav = match key {
                Key::Tab if modifiers.is_none() => Nav::Next,
                Key::Tab if modifiers.shift_only() => Nav::Previous,
                Key::ArrowLeft if modifiers.is_none() => Nav::Left,
                Key::ArrowRight if modifiers.is_none() => Nav::Right,
                Key::ArrowUp if modifiers.is_none() => Nav::Up,
                Key::ArrowDown if modifiers.is_none() => Nav::Down,
                _ => return true,
            };
            if entry_focused && matches!(nav, Nav::Left | Nav::Right) {
                // Leave the entry only from the start / end of the text.
                let at_edge = match caret() {
                    Some((a, b)) if a == b => {
                        (nav == Nav::Left && a == 0) || (nav == Nav::Right && a >= text_len)
                    }
                    Some(_) => false,
                    None => true,
                };
                if !at_edge {
                    return true;
                }
            }
            pending.push(nav);
            false
        });
    }

    /// Apply the pending navigation keys and move egui's focus accordingly.
    fn navigate(&mut self, ctx: &egui::Context) {
        // Follow focus changes made with the mouse.
        let egui_focus = ctx.memory(|m| m.focused());
        let current = match egui_focus {
            Some(id) if id == entry_id() => Some(Focus::Entry),
            Some(id) if id == close_id() => Some(Focus::Close),
            Some(id) if Some(id) == self.menu_id => Some(Focus::Menu),
            _ => None,
        };
        match current {
            Some(focus) if focus != self.focus.focus => self.focus.set(focus),
            // A window element lost the focus (e.g. clicked away).
            None if self.focused_tile().is_none()
                && self.pending.is_empty()
                && egui_focus.is_none()
                && !self.choices.is_empty() =>
            {
                let tile = self.focus_back_tile();
                self.focus.set(Focus::Tile(tile));
            }
            _ => {}
        }

        if self.pending.is_empty() {
            return;
        }
        let n = self.choices.len();
        let columns = self.columns;
        let mut entered_entry_from = None;
        for nav in std::mem::take(&mut self.pending) {
            let before = self.focus.focus;
            self.focus.apply(nav, n, columns);
            if self.focus.focus == Focus::Entry && before != Focus::Entry {
                entered_entry_from = Some(nav);
            }
        }
        self.keyboard_used = true;

        match self.focus.focus {
            Focus::Tile(_) => ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            }),
            Focus::Menu => {
                if let Some(id) = self.menu_id {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            }
            Focus::Close => ctx.memory_mut(|m| m.request_focus(close_id())),
            Focus::Entry => {
                ctx.memory_mut(|m| m.request_focus(entry_id()));
                if let Some(nav) = entered_entry_from {
                    // Coming from the left: caret at the start, else at the end.
                    let index = if nav == Nav::Right {
                        0
                    } else {
                        self.location.chars().count()
                    };
                    let mut state = egui::TextEdit::load_state(ctx, entry_id()).unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(index),
                        )));
                    state.store(ctx, entry_id());
                }
            }
        }
    }

    /// The tile that has, or last had, the focus.
    fn focus_back_tile(&self) -> usize {
        self.focus.last_tile(self.choices.len())
    }

    /// The location to open: a link typed without a scheme into the browser
    /// chooser (e.g. `example.com`) is a web link, not a local file.
    fn launch_location(&self) -> String {
        web_location(&self.resource, &self.location)
    }

    /// Open choice `index`. Returns `Action::Done` when the chooser should close.
    fn activate(&mut self, index: usize, close_on_success: bool) -> Action {
        let result = match self.choices.get(index) {
            Some(Choice::App(app)) => app.launch(&self.launch_location()),
            Some(Choice::ShowInFolder(path)) => platform::show_in_folder(path),
            None => return Action::None,
        };
        self.finish(result, close_on_success)
    }

    fn activate_action(&mut self, index: usize, action_id: &str) -> Action {
        let result = match self.choices.get(index) {
            Some(Choice::App(app)) => app.launch_action(action_id, &self.launch_location()),
            _ => return Action::None,
        };
        self.finish(result, true)
    }

    fn finish(&mut self, result: Result<(), String>, close_on_success: bool) -> Action {
        match result {
            Ok(()) => {
                self.error = None;
                if close_on_success {
                    Action::Done
                } else {
                    Action::None
                }
            }
            Err(err) => {
                log::warn(&err);
                self.error = Some(err);
                Action::None
            }
        }
    }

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

    fn handle_keys(&mut self, ui: &egui::Ui, entry_focused: bool) -> Action {
        let n = self.choices.len();
        let mut action = Action::None;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape)
                || i.consume_key(Modifiers::COMMAND, Key::W)
            {
                action = Action::Done;
            }
        });
        if action != Action::None || entry_focused || n == 0 {
            return action;
        }

        let focused_tile = self.focused_tile();
        let mut activate: Option<(usize, bool)> = None;
        let mut copy = false;
        ui.input_mut(|i| {
            // egui turns Ctrl+C into a Copy event rather than a key press.
            copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            // On the menu and close buttons Enter/Space click the button.
            if let Some(tile) = focused_tile {
                for key in [Key::Enter, Key::Space] {
                    if i.consume_key(Modifiers::NONE, key) {
                        activate = Some((tile, true));
                    } else if i.consume_key(Modifiers::COMMAND, key) {
                        activate = Some((tile, false));
                    }
                }
            }
            const DIGITS: [Key; 9] = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
                Key::Num9,
            ];
            for (index, key) in DIGITS.into_iter().enumerate() {
                if index < n && i.consume_key(Modifiers::NONE, key) {
                    activate = Some((index, true));
                }
            }
        });

        if copy {
            ui.ctx().copy_text(self.location.clone());
        }
        match activate {
            Some((index, close)) => {
                self.focus.set(Focus::Tile(index));
                self.activate(index, close)
            }
            None => Action::None,
        }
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
                        self.keyboard_used && self.focused_tile() == Some(index),
                        show_names,
                    )
                    .on_hover_text(tooltip);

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
    if response.has_focus() {
        // Keyboard focus, like the entry's focus outline.
        ui.painter().circle_stroke(
            rect.center(),
            rect.width() / 2.0 - 0.5,
            ui.visuals().selection.stroke,
        );
    }
    let r = rect.width() * 0.18;
    let c = rect.center();
    let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
    ui.painter()
        .line_segment([c + egui::vec2(-r, -r), c + egui::vec2(r, r)], stroke);
    ui.painter()
        .line_segment([c + egui::vec2(-r, r), c + egui::vec2(r, -r)], stroke);
    response
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::platform::Launcher;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    pub fn test_chooser(names: &[&str], location: &str) -> Chooser {
        let choices = names
            .iter()
            .map(|name| {
                Choice::App(App {
                    id: format!("{name}.desktop"),
                    key: format!("{name}.desktop"),
                    name: (*name).to_owned(),
                    subtitle: None,
                    icon: None,
                    actions: Vec::new(),
                    // Harmless when activated.
                    launcher: Launcher::Exec {
                        exec: "true %u".to_owned(),
                        desktop_file: None,
                        icon_name: None,
                        terminal: false,
                        working_dir: None,
                    },
                })
            })
            .collect();
        let resource = Resource {
            location: location.to_owned(),
            scheme: "https".to_owned(),
            content_type: "x-scheme-handler/https".to_owned(),
        };
        Chooser::with_choices(resource, choices)
    }

    struct State {
        chooser: Chooser,
        settings: Settings,
        action: Action,
    }

    fn harness(chooser: Chooser) -> Harness<'static, State> {
        let mut h = Harness::builder()
            .with_size(egui::vec2(772.0, 218.0))
            .build_ui_state(
                |ui, state: &mut State| {
                    let action = state.chooser.show(ui, &mut state.settings, true);
                    if action != Action::None {
                        state.action = action;
                    }
                },
                State {
                    chooser,
                    settings: Settings::default(),
                    action: Action::None,
                },
            );
        h.run();
        h
    }

    /// Press a key the way eframe delivers it: through `take_nav_keys`
    /// (the app's raw input hook), then one frame.
    fn press(h: &mut Harness<'static, State>, modifiers: Modifiers, key: Key) {
        let ctx = h.ctx.clone();
        let mut raw = egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                },
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers,
                },
                egui::Event::ModifiersChanged(Modifiers::NONE),
            ],
            ..Default::default()
        };
        h.state_mut().chooser.take_nav_keys(&ctx, &mut raw);
        h.input_mut().events.extend(raw.events);
        h.step();
        h.run();
    }

    fn focus(h: &Harness<'static, State>) -> Focus {
        h.state().chooser.focus.focus
    }

    fn egui_focus(h: &Harness<'static, State>) -> Option<egui::Id> {
        h.ctx.memory(|m| m.focused())
    }

    #[test]
    fn left_right_cycle_tiles() {
        let mut h = harness(test_chooser(&["A", "B", "C"], "https://x.org"));
        assert_eq!(focus(&h), Focus::Tile(0));
        for expected in [1, 2, 0] {
            press(&mut h, Modifiers::NONE, Key::ArrowRight);
            assert_eq!(focus(&h), Focus::Tile(expected));
        }
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert_eq!(focus(&h), Focus::Tile(2));
        assert!(h.state().chooser.keyboard_used);
        assert_eq!(h.state().action, Action::None);
    }

    #[test]
    fn up_down_and_window_elements() {
        let location = "https://x.org";
        let mut h = harness(test_chooser(&["A", "B"], location));
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        assert_eq!(focus(&h), Focus::Menu);
        assert_eq!(egui_focus(&h), h.state().chooser.menu_id);
        assert!(h.state().chooser.menu_id.is_some());

        // Into the entry: the caret starts at the beginning and Right moves
        // it through the text before leaving to the close button.
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        assert_eq!(focus(&h), Focus::Entry);
        assert_eq!(egui_focus(&h), Some(entry_id()));
        for _ in 0..location.chars().count() {
            press(&mut h, Modifiers::NONE, Key::ArrowRight);
            assert_eq!(focus(&h), Focus::Entry);
        }
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        assert_eq!(focus(&h), Focus::Close);
        assert_eq!(egui_focus(&h), Some(close_id()));
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        assert_eq!(focus(&h), Focus::Menu);
        // Left from the menu wraps to the close button.
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert_eq!(focus(&h), Focus::Close);

        // Back to the tile that had the focus.
        press(&mut h, Modifiers::NONE, Key::ArrowUp);
        assert_eq!(focus(&h), Focus::Tile(1));
        assert_eq!(egui_focus(&h), None);
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        assert_eq!(focus(&h), Focus::Close);
        assert_eq!(h.state().action, Action::None);
    }

    #[test]
    fn left_from_close_enters_entry_at_the_end() {
        let location = "https://x.org";
        let mut h = harness(test_chooser(&["A"], location));
        h.state_mut().chooser.focus.set(Focus::Close);
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert_eq!(focus(&h), Focus::Entry);
        // Left moves the caret first.
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert_eq!(focus(&h), Focus::Entry);
        let caret = egui::TextEdit::load_state(&h.ctx, entry_id())
            .and_then(|s| s.cursor.char_range())
            .map(|r| r.primary.index.0);
        assert_eq!(caret, Some(location.chars().count() - 1));
    }

    #[test]
    fn tab_and_shift_tab() {
        let mut h = harness(test_chooser(&["A", "B", "C"], "https://x.org"));
        let forward = [
            Focus::Tile(1),
            Focus::Tile(2),
            Focus::Menu,
            Focus::Entry,
            Focus::Close,
            Focus::Tile(0),
        ];
        for expected in forward {
            press(&mut h, Modifiers::NONE, Key::Tab);
            assert_eq!(focus(&h), expected);
        }
        let backward = [
            Focus::Close,
            Focus::Entry,
            Focus::Menu,
            Focus::Tile(2),
            Focus::Tile(1),
            Focus::Tile(0),
        ];
        for expected in backward {
            press(&mut h, Modifiers::SHIFT, Key::Tab);
            assert_eq!(focus(&h), expected);
        }
        assert_eq!(h.state().action, Action::None);
    }

    #[test]
    fn enter_activates_the_focused_tile() {
        let mut h = harness(test_chooser(&["A", "B"], "https://x.org"));
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(h.state().action, Action::Done);
        assert_eq!(h.state().chooser.error, None);
    }

    #[test]
    fn enter_on_close_button_closes() {
        let mut h = harness(test_chooser(&["A", "B"], "https://x.org"));
        press(&mut h, Modifiers::SHIFT, Key::Tab);
        assert_eq!(focus(&h), Focus::Close);
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(h.state().action, Action::Done);
    }

    /// One frame with these raw events, filtered like eframe's input hook.
    fn send(h: &mut Harness<'static, State>, events: Vec<egui::Event>) {
        let ctx = h.ctx.clone();
        let mut raw = egui::RawInput {
            events,
            ..Default::default()
        };
        h.state_mut().chooser.take_nav_keys(&ctx, &mut raw);
        h.input_mut().events.extend(raw.events);
        h.step();
        h.run();
    }

    fn entry_text(h: &Harness<'static, State>) -> String {
        h.state().chooser.location.clone()
    }

    #[test]
    fn other_events_reach_the_entry() {
        let mut h = harness(test_chooser(&["A", "B"], "x.org"));
        press(&mut h, Modifiers::SHIFT, Key::Tab);
        press(&mut h, Modifiers::SHIFT, Key::Tab);
        assert_eq!(focus(&h), Focus::Entry);
        // Text and non-navigation keys are left alone.
        send(&mut h, vec![egui::Event::Text("/a".to_owned())]);
        assert_eq!(entry_text(&h), "x.org/a");
        let backspace = |pressed| egui::Event::Key {
            key: Key::Backspace,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        send(&mut h, vec![backspace(true), backspace(false)]);
        assert_eq!(entry_text(&h), "x.org/");
        assert_eq!(focus(&h), Focus::Entry);
    }

    #[test]
    fn selected_text_keeps_left_right_in_the_entry() {
        let mut h = harness(test_chooser(&["A"], "x.org"));
        h.state_mut().chooser.focus.set(Focus::Close);
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert_eq!(focus(&h), Focus::Entry);
        // Select everything: the caret is at the end, but Right only
        // collapses the selection.
        let mut state = egui::TextEdit::load_state(&h.ctx, entry_id()).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(5),
            )));
        state.store(&h.ctx, entry_id());
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        assert_eq!(focus(&h), Focus::Entry);
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        assert_eq!(focus(&h), Focus::Close);
    }

    #[test]
    fn mouse_focus_is_followed() {
        let mut h = harness(test_chooser(&["A", "B"], "x.org"));
        h.get_by_role(egui::Role::TextInput).click();
        h.run();
        assert_eq!(focus(&h), Focus::Entry);
        // The keys now edit the text instead of moving between tiles.
        press(&mut h, Modifiers::NONE, Key::ArrowLeft);
        assert_eq!(focus(&h), Focus::Entry);
        h.get_by_label("☰").focus();
        h.run();
        assert_eq!(focus(&h), Focus::Menu);
        // Focus lost (e.g. clicked away): back to the last tile.
        h.ctx
            .memory_mut(|m| m.surrender_focus(h.state().chooser.menu_id.unwrap()));
        h.run();
        assert_eq!(focus(&h), Focus::Tile(0));
    }

    #[test]
    fn no_navigation_while_keyboard_is_disabled() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(772.0, 218.0))
            .build_ui_state(
                |ui, state: &mut State| {
                    // As when a dialog window is open.
                    let _ = state.chooser.show(ui, &mut state.settings, false);
                },
                State {
                    chooser: test_chooser(&["A", "B"], "x.org"),
                    settings: Settings::default(),
                    action: Action::None,
                },
            );
        h.run();
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
        press(&mut h, Modifiers::NONE, Key::Tab);
        assert_eq!(focus(&h), Focus::Tile(0));
        assert!(h.state().chooser.pending.is_empty());
    }

    #[test]
    fn ctrl_enter_keeps_the_chooser_open() {
        let mut h = harness(test_chooser(&["A", "B"], "x.org"));
        press(&mut h, Modifiers::COMMAND, Key::Enter);
        assert_eq!(h.state().action, Action::None);
        assert_eq!(h.state().chooser.error, None);
        press(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(h.state().action, Action::Done);
    }

    #[test]
    fn focus_after_fewer_tiles() {
        // A reload can leave fewer tiles than the focused index.
        let mut state = FocusState::new(5);
        state.set(Focus::Tile(4));
        state.apply(Nav::Next, 2, 2);
        assert_eq!(state.focus, Focus::Menu);
        let mut state = FocusState::new(5);
        state.set(Focus::Tile(4));
        state.set(Focus::Menu);
        state.apply(Nav::Up, 2, 2);
        assert_eq!(state.focus, Focus::Tile(1));
    }

    #[test]
    fn typed_links_without_scheme_are_web_links() {
        let web = Chooser::web(&Settings::default()).resource;
        assert_eq!(web_location(&web, "example.com"), "https://example.com");
        assert_eq!(
            web_location(&web, " example.com/a "),
            "https://example.com/a"
        );
        assert_eq!(web_location(&web, "http://x.org"), "http://x.org");
        assert_eq!(web_location(&web, "mailto:a@b.c"), "mailto:a@b.c");
        assert_eq!(web_location(&web, ""), "");
        assert_eq!(web_location(&web, "/etc/hosts"), "/etc/hosts");
        // Files are left alone.
        let file = crate::resource::read_resource("/etc/os-release");
        assert_eq!(web_location(&file, "os-release"), "os-release");
    }

    #[test]
    fn empty_web_chooser() {
        let chooser = Chooser::web(&Settings::default());
        assert_eq!(chooser.location, "");
        assert_eq!(chooser.resource.content_type, "x-scheme-handler/https");
        assert!(!chooser.resource.is_file());
    }
}
