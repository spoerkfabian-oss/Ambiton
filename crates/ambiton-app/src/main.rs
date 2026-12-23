#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod audio_window;
mod cue_controls;
mod dialogs;
mod drawing;
mod export;
mod export_window;
mod history;
mod presets;
mod preview;
mod settings;
mod ungine;
mod update;

/// Debug builds abort if the audio callback touches the heap.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// The picture of the app. Its source is `assets/icon.svg`.
fn icon() -> eframe::egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).unwrap_or_default()
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Ambiton")
            .with_app_id("ambiton")
            .with_icon(icon())
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([760.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ambiton",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
