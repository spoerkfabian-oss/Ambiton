//! The window for exporting the current sound and its variations.

use crate::app::clock_seed;
use crate::dialogs::{Answer, Dialog};
use crate::export::{Depth, Export, Format, file_name};
use ambiton_core::patch::Patch;
use ambiton_core::variation::batch;
use eframe::egui::{self, Slider};
use std::path::PathBuf;

const MOST_FILES: usize = 500;

pub struct ExportWindow {
    open: bool,
    count: usize,
    /// How far variations stray from the current sound, in percent.
    variation: f32,
    format: Format,
    folder: Option<PathBuf>,
    dialog: Option<Dialog>,
    running: Option<Export>,
    message: String,
}

impl Default for ExportWindow {
    fn default() -> Self {
        Self {
            open: false,
            count: 10,
            variation: 40.0,
            format: Format {
                sample_rate: 48_000,
                depth: Depth::Bits24,
                stereo: true,
                loop_seconds: 8.0,
            },
            folder: None,
            dialog: None,
            running: None,
            message: String::new(),
        }
    }
}

impl ExportWindow {
    /// Keeps the last message, which may be an error nobody has seen yet.
    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn show(&mut self, ctx: &egui::Context, patch: &Patch) {
        self.poll();
        if self.dialog.is_some() || self.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut open = self.open;
        egui::Window::new("Export WAV files")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos([330.0, 120.0])
            .show(ctx, |ui| {
                ui.set_width(430.0);
                ui.add_enabled_ui(self.running.is_none(), |ui| {
                    self.settings(ui, patch.category.is_sustained());
                });
                ui.separator();
                self.actions(ui, patch);
            });
        self.open = open;
    }

    fn poll(&mut self) {
        match self.dialog.as_ref().map(Dialog::answer) {
            Some(Answer::Chosen(folder)) => {
                self.folder = Some(folder);
                self.dialog = None;
            }
            Some(Answer::Cancelled) => self.dialog = None,
            Some(Answer::Open) | None => {}
        }
        if let Some(result) = self.running.as_ref().and_then(Export::result) {
            self.message = match result {
                Ok(count) => format!("Wrote {count} {}.", files(count)),
                Err(e) => format!("Export stopped: {e:#}"),
            };
            self.running = None;
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui, is_loop: bool) {
        egui::Grid::new("export settings")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                ui.label("Files");
                ui.add(Slider::new(&mut self.count, 1..=MOST_FILES).logarithmic(true));
                ui.end_row();

                ui.label("Variation");
                ui.add_enabled(
                    self.count > 1,
                    Slider::new(&mut self.variation, 0.0..=100.0)
                        .fixed_decimals(0)
                        .suffix("%"),
                );
                ui.end_row();

                if is_loop {
                    ui.label("Length");
                    ui.add(
                        Slider::new(&mut self.format.loop_seconds, 1.0..=60.0)
                            .fixed_decimals(0)
                            .suffix(" s"),
                    )
                    .on_hover_text("The files repeat without a seam");
                    ui.end_row();
                }

                ui.label("Quality");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.format.depth, Depth::Bits16, "16 bit");
                    ui.selectable_value(&mut self.format.depth, Depth::Bits24, "24 bit");
                    ui.separator();
                    for (rate, name) in
                        [(44_100, "44.1 kHz"), (48_000, "48 kHz"), (96_000, "96 kHz")]
                    {
                        ui.selectable_value(&mut self.format.sample_rate, rate, name);
                    }
                });
                ui.end_row();

                ui.label("Channels");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.format.stereo, true, "Stereo");
                    ui.selectable_value(&mut self.format.stereo, false, "Mono")
                        .on_hover_text("For sounds a game engine places in 3D");
                });
                ui.end_row();

                ui.label("Folder");
                ui.horizontal(|ui| {
                    let choose = egui::Button::new("Choose…");
                    if ui.add_enabled(self.dialog.is_none(), choose).clicked() {
                        self.dialog = Some(Dialog::folder(self.folder.as_deref()));
                    }
                    let text = match &self.folder {
                        Some(folder) => folder.display().to_string(),
                        None => "not chosen yet".into(),
                    };
                    ui.add(egui::Label::new(text).truncate());
                });
                ui.end_row();
            });
        ui.weak(
            "The first file is the current sound, the others are new variations \
             each time. \
             Existing files are kept.",
        );
    }

    fn actions(&mut self, ui: &mut egui::Ui, patch: &Patch) {
        if let Some(export) = &self.running {
            let (done, total) = export.progress();
            ui.add(
                egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                    .text(format!("{done} of {total}")),
            );
            if ui.button("Cancel").clicked() {
                export.cancel();
            }
            return;
        }
        let text = format!("Export {} {}", self.count, files(self.count));
        let button = egui::Button::new(egui::RichText::new(text).size(16.0));
        let clicked = ui
            .add_enabled(self.folder.is_some(), button)
            .on_disabled_hover_text("Choose a folder first")
            .clicked();
        if clicked && let Some(folder) = &self.folder {
            self.message.clear();
            self.running = Some(Export::start(
                batch(patch, self.variation / 100.0, self.count, clock_seed()),
                folder.clone(),
                file_name(patch.variant_name()),
                self.format,
            ));
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
    }
}

fn files(count: usize) -> &'static str {
    if count == 1 { "file" } else { "files" }
}
