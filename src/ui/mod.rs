//! egui user interface.

mod chooser;
mod dialogs;
mod nav;
mod tile;
mod welcome;

use std::collections::VecDeque;

use eframe::egui;

use crate::settings::{ColorScheme, Settings};
use crate::APP_ID;
use chooser::Chooser;

const APP_ICON_PNG: &[u8] = include_bytes!("../../data/icons/re.sonny.Junction.png");
pub const APP_ICON_SVG: &[u8] = include_bytes!("../../data/icons/re.sonny.Junction.svg");

/// Open a web link with the configured default target without showing the
/// chooser. Returns whether it was handled.
fn open_directly(input: &str, settings: &Settings) -> bool {
    let Some(key) = &settings.web_default else {
        return false;
    };
    if input.starts_with("x-junction:") {
        return false;
    }
    let resource = crate::resource::read_resource(input);
    if !matches!(resource.scheme.as_str(), "http" | "https") {
        return false;
    }
    // Look the target up regardless of how browsers are displayed.
    let lookup = Settings {
        browsers: Default::default(),
        hidden: Default::default(),
        ..settings.clone()
    };
    let apps =
        crate::platform::applications_for(&resource.content_type, &resource.location, &lookup);
    match apps.iter().find(|app| &app.key == key) {
        Some(app) => match app.launch(&resource.location) {
            Ok(()) => true,
            Err(err) => {
                crate::log::warn(&err);
                false
            }
        },
        None => {
            crate::log::warn(&format!("Default web target {key} not found, asking"));
            false
        }
    }
}

pub fn run(resources: Vec<String>) -> Result<(), String> {
    let had_resources = !resources.is_empty();
    let settings = Settings::load();
    let resources: Vec<String> = resources
        .into_iter()
        .filter(|r| !open_directly(r, &settings))
        .collect();
    if had_resources && resources.is_empty() {
        return Ok(());
    }
    // Without a link, the default browser shows the browser chooser.
    let default_for_web = !had_resources && crate::platform::is_default_for_web();
    let start = if had_resources {
        Start::Resources(resources)
    } else if default_for_web {
        Start::WebChooser
    } else {
        Start::Welcome
    };
    let welcome = matches!(start, Start::Welcome);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(crate::NAME)
        .with_app_id(APP_ID);
    viewport = if welcome {
        viewport.with_inner_size([480.0, 420.0])
    } else {
        viewport
            .with_inner_size([772.0, 218.0])
            .with_min_inner_size([360.0, 218.0])
    };
    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        crate::NAME,
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(JunctionApp::new(
                &cc.egui_ctx,
                start,
                default_for_web,
            )))
        }),
    )
    .map_err(|err| err.to_string())
}

/// What to show first.
enum Start {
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
    browsers: Option<Vec<crate::platform::Browser>>,
    /// Whether Junction is the default browser (shown on the welcome screen).
    default_for_web: bool,
}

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

impl JunctionApp {
    fn new(ctx: &egui::Context, start: Start, default_for_web: bool) -> Self {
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
}

fn apply_color_scheme(ctx: &egui::Context, scheme: ColorScheme) {
    ctx.set_theme(match scheme {
        ColorScheme::System => egui::ThemePreference::System,
        ColorScheme::Light => egui::ThemePreference::Light,
        ColorScheme::Dark => egui::ThemePreference::Dark,
    });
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

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let _ = frame;
        self.show(ui);
    }
}

impl JunctionApp {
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
    }
}

/// The main menu shared by the welcome and chooser screens.
pub fn main_menu(ui: &mut egui::Ui, settings: &mut Settings, copy_text: Option<&str>) -> Action {
    let mut action = Action::None;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut settings.color_scheme, ColorScheme::System, "🌓 System")
            .on_hover_text("Follow System Style");
        ui.selectable_value(&mut settings.color_scheme, ColorScheme::Light, "☀ Light")
            .on_hover_text("Light Style");
        ui.selectable_value(&mut settings.color_scheme, ColorScheme::Dark, "🌙 Dark")
            .on_hover_text("Dark Style");
    });
    ui.separator();
    if let Some(text) = copy_text {
        ui.checkbox(&mut settings.show_app_names, "Show App Names");
        if ui.button("Copy to Clipboard").clicked() {
            ui.ctx().copy_text(text.to_owned());
            ui.close();
        }
        ui.separator();
    }
    if ui.button("Preferences").clicked() {
        action = Action::ShowPreferences;
        ui.close();
    }
    if ui.button("Keyboard Shortcuts").clicked() {
        action = Action::ShowShortcuts;
        ui.close();
    }
    if ui.button(format!("About {}", crate::NAME)).clicked() {
        action = Action::ShowAbout;
        ui.close();
    }
    action
}

#[cfg(test)]
mod tests {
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
}
