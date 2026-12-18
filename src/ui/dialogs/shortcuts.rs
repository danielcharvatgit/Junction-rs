//! The Keyboard Shortcuts window.

use eframe::egui;

use super::dialog;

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
        },
    );
}
