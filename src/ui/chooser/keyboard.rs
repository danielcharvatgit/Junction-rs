//! Keyboard navigation of the chooser.

use eframe::egui::{self, Key, Modifiers};

use super::{close_id, entry_id, Chooser};
use crate::ui::app::Action;
use crate::ui::focus_ring;
use crate::ui::nav::{Focus, Nav};

impl Chooser {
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
            focus_ring::keyboard_used(ctx);
            false
        });
    }

    /// Apply the pending navigation keys and move egui's focus accordingly.
    pub(super) fn navigate(&mut self, ctx: &egui::Context) {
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
        self.scroll_to_focus = true;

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

    pub(super) fn handle_keys(&mut self, ui: &egui::Ui, entry_focused: bool) -> Action {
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
}
