//! The application chooser.
//!
//! This module holds its state and opens the chosen application; `keyboard`
//! moves the focus and `view` draws the window.

mod keyboard;
#[cfg(test)]
pub(super) mod tests;
mod view;

use std::path::PathBuf;

use eframe::egui;

use super::app::Action;
use super::nav::{Focus, FocusState, Nav};
use crate::log;
use crate::platform::{self, App};
use crate::resource::{read_resource, uri_scheme, Resource};
use crate::settings::Settings;

/// One tile in the chooser.
#[allow(clippy::large_enum_variant)] // a handful of values, never moved in hot paths
enum Choice {
    App(App),
    /// "Open Location": reveal the file in the file manager.
    ShowInFolder(PathBuf),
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
    /// The keyboard moved the focus: scroll the focused tile into view.
    scroll_to_focus: bool,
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
            scroll_to_focus: false,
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
}

fn web_location(resource: &Resource, location: &str) -> String {
    let trimmed = location.trim();
    if resource.is_web()
        && !trimmed.is_empty()
        && !trimmed.starts_with(['/', '~'])
        && uri_scheme(trimmed).is_none()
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
