//! Headless tests of the chooser.

use super::*;
use crate::platform::Launcher;
use crate::ui::focus_ring;
use eframe::egui::{Key, Modifiers};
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
                // As at the end of the app's frame.
                focus_ring::show(ui.ctx());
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

/// The focus rings drawn in the last frame.
fn rings(h: &Harness<'static, State>) -> Vec<egui::Rect> {
    let color = h.ctx.global_style().visuals.selection.stroke.color;
    h.output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(r) if r.stroke.width >= 2.0 && r.stroke.color == color => {
                // Visible: nothing of it is clipped away.
                assert!(clipped.clip_rect.contains_rect(r.rect), "{r:?}");
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_focused_element_has_a_ring() {
    let mut h = harness(test_chooser(&["A", "B"], "https://x.org"));
    assert_eq!(rings(&h), [], "no ring before a key is pressed");
    // Second tile, menu, entry, close button, first tile.
    let mut seen = Vec::new();
    for _ in 0..5 {
        press(&mut h, Modifiers::NONE, Key::Tab);
        let ring = rings(&h);
        assert_eq!(ring.len(), 1, "{:?}", focus(&h));
        if let Some(id) = egui_focus(&h) {
            let widget = h.ctx.read_response(id).unwrap().rect;
            assert!(ring[0].contains_rect(widget), "{:?}", focus(&h));
        }
        assert!(!seen.contains(&ring[0]), "the ring moves");
        seen.push(ring[0]);
    }

    // Using the mouse removes it from the window elements.
    press(&mut h, Modifiers::SHIFT, Key::Tab);
    assert_eq!(focus(&h), Focus::Close);
    assert_eq!(rings(&h).len(), 1);
    h.get_by_role(egui::Role::TextInput).click();
    h.run();
    assert_eq!(focus(&h), Focus::Entry);
    assert_eq!(rings(&h), []);
}

#[test]
fn a_focused_tile_out_of_view_is_scrolled_to() {
    let names = ["A", "B", "C", "D", "E", "F", "G", "H"];
    let mut h = harness(test_chooser(&names, "https://x.org"));
    // Five tiles per row and room for a single row.
    for expected in (1..names.len()).chain((0..names.len() - 1).rev()) {
        let forward = matches!(focus(&h), Focus::Tile(i) if i < expected);
        let modifiers = if forward {
            Modifiers::NONE
        } else {
            Modifiers::SHIFT
        };
        press(&mut h, modifiers, Key::Tab);
        assert_eq!(focus(&h), Focus::Tile(expected));
        // `rings` checks that the ring isn't cut off.
        assert_eq!(rings(&h).len(), 1);
    }
}
