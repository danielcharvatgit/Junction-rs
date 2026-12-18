//! A clearly visible ring around the element that has the keyboard focus.
//!
//! egui's own hint is a slightly different button color. The ring is drawn
//! over whatever widget has the focus, so every window, menu and dialog gets
//! it. Like GTK's focus-visible it appears once the keyboard moves the focus
//! and goes away when the pointer is used.

use eframe::egui::{self, Event, Key, Rect, Stroke, StrokeKind};

/// Thickness of the ring.
pub const WIDTH: f32 = 3.0;
/// Space between a widget and its ring.
const GAP: f32 = 1.0;
const RADIUS: u8 = 8;

fn visible_id() -> egui::Id {
    egui::Id::unique("junction-focus-ring")
}

fn set_visible(ctx: &egui::Context, visible: bool) {
    ctx.data_mut(|d| d.insert_temp(visible_id(), visible));
}

/// The keyboard moved the focus. Only needed for keys taken from the input
/// before egui sees them; [`show`] notices the others.
pub fn keyboard_used(ctx: &egui::Context) {
    set_visible(ctx, true);
}

fn is_visible(ctx: &egui::Context) -> bool {
    let used = ctx.input(|i| i.events.iter().rev().find_map(moves_focus));
    if let Some(keyboard) = used {
        set_visible(ctx, keyboard);
    }
    ctx.data(|d| d.get_temp(visible_id()).unwrap_or(false))
}

/// Scroll to the focused widget when the keyboard moved the focus to it.
/// Call it at the end of a scroll area's contents.
pub fn scroll_to_focus(ui: &egui::Ui) {
    let ctx = ui.ctx();
    let focused = ctx.memory(|m| m.focused());
    let key = ui.scope_id().with("junction-last-focus");
    let last: Option<egui::Id> = ctx.data(|d| d.get_temp(key)).flatten();
    if focused == last {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(key, focused));
    if !is_visible(ctx) {
        return;
    }
    if let Some(response) = focused.and_then(|id| ctx.read_response(id)) {
        // Not for a widget of a popup menu.
        if response.layer_id == ui.layer_id() {
            ui.scroll_to_rect(response.rect.expand(GAP + WIDTH), None);
        }
    }
}

/// Draw the ring of the focused widget, if any. Call it at the end of every
/// window's frame.
pub fn show(ctx: &egui::Context) {
    if !is_visible(ctx) {
        return;
    }
    let Some(response) = ctx
        .memory(|m| m.focused())
        .and_then(|id| ctx.read_response(id))
    else {
        return;
    };
    // The part that isn't scrolled out of view.
    let rect = response.interact_rect;
    if !rect.is_positive() {
        return;
    }
    // Widgets at the edge of the window: keep the whole ring inside.
    let ring = rect.expand(GAP + WIDTH).intersect(ctx.content_rect());
    let layer = egui::LayerId::new(egui::Order::Tooltip, visible_id());
    paint(
        &ctx.layer_painter(layer),
        ring,
        RADIUS,
        &response.ctx.global_style().visuals,
    );
}

/// Draw a ring just inside `rect`.
pub fn paint(painter: &egui::Painter, rect: Rect, radius: u8, visuals: &egui::Visuals) {
    let stroke = Stroke::new(WIDTH, visuals.selection.stroke.color);
    painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
}

/// Whether an input event uses the keyboard (true) or the pointer (false) to
/// move the focus.
fn moves_focus(event: &Event) -> Option<bool> {
    match event {
        Event::Key {
            key: Key::Tab | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown,
            pressed: true,
            ..
        } => Some(true),
        Event::PointerButton { pressed: true, .. } => Some(false),
        _ => None,
    }
}
