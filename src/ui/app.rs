//! The application: which screen and dialog windows are open.

use std::collections::VecDeque;

use eframe::egui;

use super::chooser::Chooser;
use super::{dialogs, focus_ring, welcome};
use crate::platform::Browser;
use crate::settings::{ColorScheme, Settings};

/// What a view asks the app to do after a frame.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    None,
    /// The current resource was handled (or dismissed): go to the next one.
    Done,
    ShowAbout,
    ShowShortcuts,
    ShowPreferences,
}

/// What to show first.
pub enum Start {
    Welcome,
    /// Junction is the default browser and was started without a link.
    WebChooser,
    Resources(Vec<String>),
}

/// What the main window currently shows.
enum Screen {
    Welcome,
    Chooser(Box<Chooser>),
}

pub struct JunctionApp {
    settings: Settings,
    screen: Screen,
    /// Further resources passed on the command line, shown one after another.
    queue: VecDeque<String>,
    show_about: bool,
    show_shortcuts: bool,
    show_preferences: bool,
    /// Browsers listed in the preferences, scanned when first opened.
    browsers: Option<Vec<Browser>>,
    /// Whether Junction is the default browser (shown on the welcome screen).
    default_for_web: bool,
}

impl JunctionApp {
    pub fn new(ctx: &egui::Context, start: Start, default_for_web: bool) -> Self {
        let settings = Settings::load();
        apply_color_scheme(ctx, settings.color_scheme);
        Self::with_settings(settings, start, default_for_web)
    }

    fn with_settings(settings: Settings, start: Start, default_for_web: bool) -> Self {
        let mut queue = VecDeque::new();
        let screen = match start {
            Start::Welcome => Screen::Welcome,
            Start::WebChooser => Screen::Chooser(Box::new(Chooser::web(&settings))),
            Start::Resources(resources) => {
                queue = resources.into();
                match queue.pop_front() {
                    Some(first) => Screen::Chooser(Box::new(Chooser::new(&first, &settings))),
                    None => Screen::Welcome,
                }
            }
        };
        Self {
            settings,
            screen,
            queue,
            show_about: false,
            show_shortcuts: false,
            show_preferences: false,
            browsers: None,
            default_for_web,
        }
    }

    fn dialogs_open(&self) -> bool {
        self.show_about || self.show_shortcuts || self.show_preferences
    }

    fn next(&mut self, ctx: &egui::Context) {
        match self.queue.pop_front() {
            Some(next) => {
                self.screen = Screen::Chooser(Box::new(Chooser::new(&next, &self.settings)))
            }
            None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// Settings changed from the UI: apply and persist them.
    fn settings_changed(&mut self, ctx: &egui::Context, before: &Settings) {
        apply_color_scheme(ctx, self.settings.color_scheme);
        self.settings.save();
        let options_changed = self.settings.browsers != before.browsers
            || self.settings.hidden != before.hidden
            || self.settings.show_web_apps != before.show_web_apps;
        if options_changed {
            if let Screen::Chooser(chooser) = &mut self.screen {
                chooser.reload(&self.settings);
            }
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let before = self.settings.clone();

        // Global shortcuts.
        let (quit, shortcuts) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Q),
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::Slash,
                ) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Questionmark),
            )
        });
        if quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if shortcuts {
            self.show_shortcuts = true;
        }

        let dialogs_open = self.dialogs_open();
        // Escape in the main window closes a dialog (one per press), not Junction.
        if dialogs_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if let Some(open) = [
                &mut self.show_preferences,
                &mut self.show_shortcuts,
                &mut self.show_about,
            ]
            .into_iter()
            .find(|open| **open)
            {
                *open = false;
            }
        }
        let action = match &mut self.screen {
            Screen::Welcome => welcome::show(ui, &mut self.settings, &mut self.default_for_web),
            Screen::Chooser(chooser) => chooser.show(ui, &mut self.settings, !dialogs_open),
        };
        match action {
            Action::None => {}
            Action::Done => self.next(&ctx),
            Action::ShowAbout => self.show_about = true,
            Action::ShowShortcuts => self.show_shortcuts = true,
            Action::ShowPreferences => self.show_preferences = true,
        }

        if self.show_about {
            dialogs::about(&ctx, &mut self.show_about);
        }
        if self.show_shortcuts {
            dialogs::shortcuts(&ctx, &mut self.show_shortcuts);
        }

        if self.show_preferences {
            dialogs::preferences(
                &ctx,
                &mut self.show_preferences,
                &mut self.settings,
                &mut self.browsers,
            );
        }

        if self.settings != before {
            self.settings_changed(&ctx, &before);
        }
        focus_ring::show(&ctx);
    }
}

impl eframe::App for JunctionApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Keyboard navigation of the chooser (main window only).
        if raw_input.viewport_id != egui::ViewportId::ROOT
            || self.dialogs_open()
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        if let Screen::Chooser(chooser) = &mut self.screen {
            chooser.take_nav_keys(ctx, raw_input);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

fn apply_color_scheme(ctx: &egui::Context, scheme: ColorScheme) {
    ctx.set_theme(match scheme {
        ColorScheme::System => egui::ThemePreference::System,
        ColorScheme::Light => egui::ThemePreference::Light,
        ColorScheme::Dark => egui::ThemePreference::Dark,
    });
}

#[cfg(test)]
mod tests {
    use super::super::{chooser, menu::main_menu};
    use super::*;
    use egui::{Key, Modifiers, ViewportCommand, ViewportId};
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    fn harness(app: JunctionApp) -> Harness<'static, JunctionApp> {
        let mut h = Harness::builder()
            .with_size(egui::vec2(772.0, 400.0))
            .build_ui_state(|ui, app: &mut JunctionApp| app.show(ui), app);
        h.run();
        h
    }

    fn chooser_app() -> JunctionApp {
        let mut app = JunctionApp::with_settings(Settings::default(), Start::Welcome, false);
        app.screen = Screen::Chooser(Box::new(chooser::tests::test_chooser(
            &["A", "B"],
            "https://x.org",
        )));
        app
    }

    /// Press Escape in one frame; whether Junction asked to close.
    fn escape_closes_app(h: &mut Harness<'static, JunctionApp>) -> bool {
        h.input_mut().events.push(egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        h.step();
        h.output()
            .viewport_output
            .get(&ViewportId::ROOT)
            .is_some_and(|o| o.commands.contains(&ViewportCommand::Close))
    }

    #[test]
    fn escape_closes_each_dialog_only() {
        type Flag = fn(&mut JunctionApp) -> &mut bool;
        let flags: [(Flag, &str); 3] = [
            (|a| &mut a.show_about, "Sonny Piers"),
            (|a| &mut a.show_shortcuts, "Tab / Shift+Tab"),
            (|a| &mut a.show_preferences, "Appearance"),
        ];
        for (flag, text) in flags {
            let mut app = chooser_app();
            // Don't scan the real browsers.
            app.browsers = Some(Vec::new());
            *flag(&mut app) = true;
            let mut h = harness(app);
            assert!(h.query_by_label(text).is_some(), "{text} shown");
            assert!(!escape_closes_app(&mut h));
            h.run();
            assert!(!*flag(h.state_mut()), "{text}: dialog closed");
            assert!(h.query_by_label(text).is_none(), "{text} hidden");
        }
        // Several dialogs: one Escape closes one of them.
        let mut app = chooser_app();
        app.browsers = Some(Vec::new());
        app.show_about = true;
        app.show_shortcuts = true;
        let mut h = harness(app);
        assert!(!escape_closes_app(&mut h));
        h.run();
        let open = [h.state().show_about, h.state().show_shortcuts];
        assert_eq!(open.iter().filter(|o| **o).count(), 1);
        assert!(!escape_closes_app(&mut h));
        h.run();
        assert!(!h.state().show_about && !h.state().show_shortcuts);

        // With no dialog, Escape closes Junction as before.
        let mut h = harness(chooser_app());
        assert!(escape_closes_app(&mut h));
    }

    #[test]
    fn about_and_menu_use_the_new_name() {
        let mut app = chooser_app();
        app.show_about = true;
        let h = harness(app);
        assert!(h.query_by_label("Junction Rust").is_some(), "About heading");
        assert!(h.query_by_label("Junction").is_none(), "old name");

        // The main menu offers "About Junction Rust".
        let mut h = Harness::builder().build_ui(|ui| {
            let mut settings = Settings::default();
            main_menu(ui, &mut settings, None);
        });
        h.run();
        assert!(h.query_by_label("About Junction Rust").is_some());
        assert!(h.query_by_label("About Junction").is_none());
    }

    #[test]
    fn ctrl_question_opens_shortcuts() {
        let mut h = harness(chooser_app());
        h.key_press_modifiers(Modifiers::COMMAND, Key::Questionmark);
        h.run();
        assert!(h.state().show_shortcuts);
    }

    #[test]
    fn welcome_shows_default_message_or_button() {
        let button = welcome::SET_DEFAULT;
        let h = harness(JunctionApp::with_settings(
            Settings::default(),
            Start::Welcome,
            true,
        ));
        assert!(h.query_by_label(welcome::DEFAULT_MESSAGE).is_some());
        assert!(h.query_by_label(button).is_none());

        let h = harness(JunctionApp::with_settings(
            Settings::default(),
            Start::Welcome,
            false,
        ));
        assert!(h.query_by_label(welcome::DEFAULT_MESSAGE).is_none());
        assert!(h.query_by_label(button).is_some());
    }

    #[test]
    fn default_browser_starts_with_the_chooser() {
        let app = JunctionApp::with_settings(Settings::default(), Start::WebChooser, true);
        assert!(matches!(app.screen, Screen::Chooser(_)));
        let app = JunctionApp::with_settings(Settings::default(), Start::Welcome, false);
        assert!(matches!(app.screen, Screen::Welcome));
    }

    /// Tab through a window: every focused widget gets a ring.
    fn check_rings(mut h: Harness<'static, JunctionApp>, what: &str) {
        let color = h.ctx.global_style().visuals.selection.stroke.color;
        let rings = |h: &Harness<'static, JunctionApp>| {
            let is_ring = |s: &egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Rect(r) if r.stroke.width >= 2.0 && r.stroke.color == color);
            h.output().shapes.iter().filter(|s| is_ring(s)).count()
        };
        assert_eq!(rings(&h), 0, "{what}: before any key");
        for step in 0..3 {
            h.key_press(Key::Tab);
            h.run();
            assert!(h.ctx.memory(|m| m.focused()).is_some(), "{what} {step}");
            assert_eq!(rings(&h), 1, "{what} {step}");
        }
    }

    #[test]
    fn welcome_and_dialogs_show_the_focus() {
        let welcome = JunctionApp::with_settings(Settings::default(), Start::Welcome, false);
        check_rings(harness(welcome), "welcome");
        let mut app = chooser_app();
        app.browsers = Some(Vec::new());
        app.show_preferences = true;
        check_rings(harness(app), "preferences");
    }

    /// Rings drawn, and whether each is completely visible.
    fn rings(h: &Harness<'static, JunctionApp>) -> Vec<bool> {
        let color = h.ctx.global_style().visuals.selection.stroke.color;
        let shapes = h.output().shapes.iter();
        shapes
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.stroke.width >= 2.0 && r.stroke.color == color => {
                    Some(s.clip_rect.contains_rect(r.rect))
                }
                _ => None,
            })
            .collect()
    }

    /// The Preferences window with a long list of browsers.
    fn many_browsers() -> JunctionApp {
        use crate::platform::{App, Launcher};
        let browser = |i: usize| Browser {
            app: App {
                id: format!("{i}.desktop"),
                key: format!("{i}.desktop"),
                name: format!("Browser {i}"),
                subtitle: None,
                icon: None,
                actions: Vec::new(),
                launcher: Launcher::SystemDefault,
            },
            profiles: Vec::new(),
        };
        let mut app = chooser_app();
        app.browsers = Some((0..30).map(browser).collect());
        app.show_preferences = true;
        app
    }

    #[test]
    fn long_preferences_scroll_to_the_focus() {
        let mut h = harness(many_browsers());
        for (modifiers, steps) in [(Modifiers::NONE, 36), (Modifiers::SHIFT, 30)] {
            for step in 0..steps {
                h.key_press_modifiers(modifiers, Key::Tab);
                h.run();
                let id = h.ctx.memory(|m| m.focused()).unwrap();
                let widget = h.ctx.read_response(id).unwrap();
                // The title bar of the embedded window is clipped by 1 px.
                let visible = widget.interact_rect.expand(1.0);
                assert!(visible.contains_rect(widget.rect), "{step} is in view");
                assert_eq!(rings(&h), [true], "{step}");
            }
        }
    }

    #[test]
    fn a_long_drop_down_scrolls_to_the_focus() {
        let mut h = harness(many_browsers());
        h.get_by_role(egui::Role::ComboBox).focus();
        h.run();
        h.key_press(Key::Enter);
        h.run();
        for step in 0..30 {
            h.key_press(Key::Tab);
            h.run();
            assert!(egui::Popup::is_any_open(&h.ctx), "{step}");
            assert_eq!(rings(&h), [true], "{step}");
        }
    }

    #[test]
    fn an_open_menu_has_the_only_ring() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(772.0, 400.0))
            .build_ui_state(|ui, app: &mut JunctionApp| app.show(ui), chooser_app());
        h.run();
        let Screen::Chooser(chooser) = &mut h.state_mut().screen else {
            unreachable!()
        };
        let mut raw = egui::RawInput::default();
        raw.events.push(egui::Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        chooser.take_nav_keys(&egui::Context::default(), &mut raw);
        h.run();
        assert_eq!(rings(&h), [true], "the tile");
        h.get_by_label("☰").click();
        h.run();
        for _ in 0..4 {
            h.key_press(Key::Tab);
            h.run();
            assert_eq!(rings(&h), [true]);
        }
    }
}
