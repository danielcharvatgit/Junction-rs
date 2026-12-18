//! egui user interface.

mod app;
mod chooser;
mod dialogs;
mod focus_ring;
mod menu;
mod nav;
mod tile;
mod welcome;

use eframe::egui;

use crate::log;
use crate::platform;
use crate::resource::read_resource;
use crate::settings::Settings;
use crate::APP_ID;
use app::{JunctionApp, Start};

const APP_ICON_PNG: &[u8] = include_bytes!("../../data/icons/cz.junction_rs.Junction_Rs.png");

const APP_ICON_SVG: &[u8] = include_bytes!("../../data/icons/cz.junction_rs.Junction_Rs.svg");
const APP_ICON_URI: &str = "bytes://cz.junction_rs.Junction_Rs.svg";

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
    let default_for_web = !had_resources && platform::is_default_for_web();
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

/// Open a web link with the configured default target without showing the
/// chooser. Returns whether it was handled.
fn open_directly(input: &str, settings: &Settings) -> bool {
    let Some(key) = &settings.web_default else {
        return false;
    };
    if input.starts_with("x-junction:") {
        return false;
    }
    let resource = read_resource(input);
    if !resource.is_web() {
        return false;
    }
    // Look the target up regardless of how browsers are displayed.
    let lookup = Settings {
        browsers: Default::default(),
        hidden: Default::default(),
        ..settings.clone()
    };
    let apps = platform::applications_for(&resource.content_type, &resource.location, &lookup);
    match apps.iter().find(|app| &app.key == key) {
        Some(app) => match app.launch(&resource.location) {
            Ok(()) => true,
            Err(err) => {
                log::warn(&err);
                false
            }
        },
        None => {
            log::warn(&format!("Default web target {key} not found, asking"));
            false
        }
    }
}
