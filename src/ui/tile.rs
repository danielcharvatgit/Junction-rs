//! Application tile.

use std::path::Path;

use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Vec2};

use super::focus_ring;

pub const TILE_SIZE: f32 = 134.0;
pub const TILE_SPACING: f32 = 12.0;
const TILE_RADIUS: u8 = 18;
const ICON_SIZE: f32 = 92.0;

pub enum TileIcon<'a> {
    File(&'a Path),
    /// A glyph drawn with the UI font (e.g. an emoji).
    Glyph(&'a str, f32),
    /// No icon: show the first letter of the name.
    Placeholder,
}

pub fn tile(
    ui: &mut egui::Ui,
    id: egui::Id,
    name: &str,
    subtitle: Option<&str>,
    icon: TileIcon,
    selected: bool,
    show_name: bool,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(TILE_SIZE), Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    let visuals = ui.visuals();

    let background = if selected {
        Some(visuals.selection.bg_fill.gamma_multiply(0.45))
    } else if response.hovered() {
        Some(visuals.widgets.hovered.weak_bg_fill)
    } else {
        None
    };
    if let Some(fill) = background {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(TILE_RADIUS), fill);
    }
    if selected {
        focus_ring::paint(ui.painter(), rect, TILE_RADIUS, visuals);
    }

    // Profile names are always shown: same icon, different profile.
    let lines: Vec<&str> = [show_name.then_some(name), subtitle]
        .into_iter()
        .flatten()
        .collect();
    let label_height = 18.0 * lines.len() as f32 + if lines.is_empty() { 0.0 } else { 4.0 };
    let icon_size = ICON_SIZE - 12.0 * lines.len() as f32;
    let content_height = icon_size + label_height;
    let top = rect.center().y - content_height / 2.0;
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.center().x, top + icon_size / 2.0),
        Vec2::splat(icon_size),
    );

    match icon {
        TileIcon::File(path) => {
            let uri = format!("file://{}", path.display());
            egui::Image::new(uri)
                .fit_to_exact_size(Vec2::splat(icon_size))
                .paint_at(ui, icon_rect);
        }
        TileIcon::Glyph(glyph, size) => {
            ui.painter().text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                glyph,
                egui::FontId::proportional(size),
                visuals.text_color(),
            );
        }
        TileIcon::Placeholder => {
            let inner = icon_rect.shrink(8.0);
            ui.painter()
                .rect_filled(inner, CornerRadius::same(16), placeholder_color(name));
            let letter: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
            ui.painter().text(
                inner.center(),
                egui::Align2::CENTER_CENTER,
                letter,
                egui::FontId::proportional(40.0),
                Color32::WHITE,
            );
        }
    }

    let mut y = icon_rect.bottom() + 4.0;
    for (i, line) in lines.iter().enumerate() {
        let color = if i == 0 && show_name {
            visuals.text_color()
        } else {
            visuals.weak_text_color()
        };
        let galley = ui.painter().layout(
            truncate(line, 16),
            egui::FontId::proportional(if i == 0 && show_name { 14.0 } else { 12.5 }),
            color,
            TILE_SIZE - 8.0,
        );
        let pos = egui::pos2(rect.center().x - galley.size().x / 2.0, y);
        y += galley.size().y + 2.0;
        ui.painter().galley(pos, galley, color);
    }

    response
}

fn truncate(name: &str, max_chars: usize) -> String {
    if name.chars().count() <= max_chars {
        name.to_owned()
    } else {
        let mut s: String = name.chars().take(max_chars - 1).collect();
        s.push('…');
        s
    }
}

/// A stable color per application name.
fn placeholder_color(name: &str) -> Color32 {
    const COLORS: [Color32; 6] = [
        Color32::from_rgb(0x35, 0x84, 0xe4),
        Color32::from_rgb(0x2e, 0xc2, 0x7e),
        Color32::from_rgb(0xe6, 0x61, 0x00),
        Color32::from_rgb(0x91, 0x41, 0xac),
        Color32::from_rgb(0xc0, 0x1c, 0x28),
        Color32::from_rgb(0x98, 0x6a, 0x44),
    ];
    let hash = name
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    COLORS[hash % COLORS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates() {
        assert_eq!(truncate("Firefox", 14), "Firefox");
        assert_eq!(truncate("A very long application name", 10), "A very lo…");
    }
}
