//! The window for exporting the current sound and its variations.

use crate::app::clock_seed;
use crate::cue_controls::CueSettings;
use crate::dialogs::{Answer, Dialog};
use crate::export::{Depth, Export, Format, file_name};
use crate::ungine::content_path;
use ambiton_core::cue::{Cue, cue_batch};
use ambiton_core::patch::Patch;
use ambiton_core::variation::batch;
use eframe::egui::{self, Slider};
use serde::{Deserialize, Serialize, Serializer};
use std::path::PathBuf;

const MOST_FILES: usize = 500;

const LONGEST_LOOP_SECONDS: f32 = 60.0;
const RATES: [(u32, &str); 3] = [(44_100, "44.1 kHz"), (48_000, "48 kHz"), (96_000, "96 kHz")];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    pub count: usize,
    /// How far variations stray from the current sound, in percent.
    variation: f32,
    format: Format,
    #[serde(serialize_with = "readable_path")]
    folder: Option<PathBuf>,
    pub cue: CueSettings,
}

/// JSON cannot hold every path of Linux. Forgetting such a folder is better than
/// failing to save all settings.
pub fn readable_path<S: Serializer>(
    path: &Option<PathBuf>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    path.as_ref()
        .and_then(|path| path.to_str())
        .serialize(serializer)
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            count: 10,
            variation: 40.0,
            format: Format::default(),
            folder: None,
            cue: CueSettings::default(),
        }
    }
}

impl ExportSettings {
    /// Brings values from an edited or damaged file back into range.
    pub fn sanitized(mut self) -> Self {
        self.count = self.count.clamp(1, MOST_FILES);
        self.variation = self.variation.clamp(0.0, 100.0);
        self.cue = self.cue.sanitized();
        self.format.loop_seconds = self.format.loop_seconds.clamp(1.0, LONGEST_LOOP_SECONDS);
        if !RATES
            .iter()
            .any(|(rate, _)| *rate == self.format.sample_rate)
        {
            self.format.sample_rate = Format::default().sample_rate;
        }
        self
    }
}

pub struct ExportWindow {
    open: bool,
    pub settings: ExportSettings,
    dialog: Option<Dialog>,
    running: Option<Export>,
    message: String,
    /// Where the chosen folder lies in an Ungine project, if it does.
    content_path: Option<String>,
}

impl ExportWindow {
    pub fn new(settings: ExportSettings) -> Self {
        Self {
            open: false,
            settings,
            dialog: None,
            running: None,
            message: String::new(),
            content_path: None,
        }
    }

    /// Keeps the last message, which may be an error nobody has seen yet.
    pub fn open(&mut self) {
        self.open = true;
        self.look_for_project();
    }

    pub fn show(&mut self, ctx: &egui::Context, patch: &Patch) {
        self.poll();
        if self.dialog.is_some() || self.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut open = self.open;
        egui::Window::new("Export")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos([330.0, 120.0])
            .show(ctx, |ui| {
                ui.set_width(430.0);
                ui.add_enabled_ui(self.running.is_none(), |ui| {
                    self.controls(ui, patch);
                });
                ui.separator();
                self.actions(ui, patch);
            });
        self.open = open;
    }

    fn poll(&mut self) {
        match self.dialog.as_ref().map(Dialog::answer) {
            Some(Answer::Chosen(folder)) => {
                *self.folder_mut() = Some(folder);
                self.dialog = None;
                self.look_for_project();
            }
            Some(Answer::Cancelled) => self.dialog = None,
            Some(Answer::Open) | None => {}
        }
        if let Some(result) = self.running.as_ref().and_then(Export::result) {
            self.message = match result {
                Ok(0) => "Cancelled. No files were written.".into(),
                Ok(count) => format!("Wrote {count} {}.", files(count)),
                Err(e) => format!("Export stopped: {e:#}"),
            };
            self.running = None;
        }
    }

    /// The folder that the current kind of export writes to.
    fn folder_mut(&mut self) -> &mut Option<PathBuf> {
        if self.settings.cue.enabled {
            &mut self.settings.cue.folder
        } else {
            &mut self.settings.folder
        }
    }

    fn look_for_project(&mut self) {
        let folder = self.settings.cue.folder.as_deref();
        self.content_path = folder.and_then(content_path);
    }

    fn controls(&mut self, ui: &mut egui::Ui, patch: &Patch) {
        let is_loop = patch.category.is_sustained();
        let as_cue = self.settings.cue.enabled;
        let choice = egui::Checkbox::new(
            &mut self.settings.cue.enabled,
            "Export as Ungine Sound Cue (.ucue)",
        );
        let choice = ui
            .add_enabled(self.dialog.is_none(), choice)
            .on_hover_text("One file for the game engine that plays the variations by chance");
        if choice.changed() {
            self.message.clear();
        }
        ui.add_space(6.0);
        egui::Grid::new("export settings")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                let count = if as_cue {
                    self.settings.cue.show(ui, patch);
                    self.settings.cue.count
                } else {
                    ui.label("Files");
                    ui.add(Slider::new(&mut self.settings.count, 1..=MOST_FILES).logarithmic(true));
                    ui.end_row();
                    self.settings.count
                };

                ui.label("Variation");
                ui.add_enabled(
                    count > 1,
                    Slider::new(&mut self.settings.variation, 0.0..=100.0)
                        .fixed_decimals(0)
                        .suffix("%"),
                );
                ui.end_row();

                if is_loop {
                    ui.label("Length");
                    ui.add(
                        Slider::new(
                            &mut self.settings.format.loop_seconds,
                            1.0..=LONGEST_LOOP_SECONDS,
                        )
                        .fixed_decimals(0)
                        .suffix(" s"),
                    )
                    .on_hover_text("The files repeat without a seam");
                    ui.end_row();
                }

                ui.label("Quality");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.settings.format.depth, Depth::Bits16, "16 bit");
                    ui.selectable_value(&mut self.settings.format.depth, Depth::Bits24, "24 bit");
                    ui.separator();
                    for (rate, name) in RATES {
                        ui.selectable_value(&mut self.settings.format.sample_rate, rate, name);
                    }
                });
                ui.end_row();

                ui.label("Channels");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.settings.format.stereo, true, "Stereo");
                    ui.selectable_value(&mut self.settings.format.stereo, false, "Mono")
                        .on_hover_text("For sounds a game engine places in 3D");
                });
                ui.end_row();

                ui.label("Folder");
                ui.horizontal(|ui| {
                    let choose = egui::Button::new("Choose…");
                    if ui.add_enabled(self.dialog.is_none(), choose).clicked() {
                        self.dialog = Some(Dialog::folder(self.folder_mut().as_deref()));
                    }
                    let text = match self.folder_mut() {
                        Some(folder) => folder.display().to_string(),
                        None => "not chosen yet".into(),
                    };
                    let text = match &self.content_path {
                        Some(path) if as_cue => path.clone(),
                        _ => text,
                    };
                    ui.add(egui::Label::new(text).truncate());
                });
                ui.end_row();
            });
        if as_cue {
            ui.weak(self.settings.cue.explanation(patch));
            return;
        }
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
        let (text, problem) = self.button(patch);
        let button = egui::Button::new(egui::RichText::new(text).size(16.0));
        if ui.add_enabled(problem.is_none(), button).clicked() {
            self.start(patch);
        }
        if let Some(problem) = problem {
            ui.colored_label(ui.visuals().warn_fg_color, problem);
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
    }

    /// The text of the export button, and what is still missing.
    fn button(&self, patch: &Patch) -> (String, Option<&'static str>) {
        if !self.settings.cue.enabled {
            let count = self.settings.count;
            let problem = self.settings.folder.is_none();
            let text = format!("Export {count} {}", files(count));
            return (text, problem.then_some("Choose a folder first."));
        }
        let name = self.settings.cue.file_name(patch);
        let problem = if name.is_none() {
            Some("Please choose another name.")
        } else if self.settings.cue.folder.is_none() {
            Some("Choose a folder inside the Content folder of your Ungine project.")
        } else if self.content_path.is_none() {
            Some("This folder is not inside the Content folder of an Ungine project.")
        } else {
            None
        };
        let name = name.unwrap_or_else(|| "cue".into());
        (format!("Export {name}.ucue"), problem)
    }

    fn start(&mut self, patch: &Patch) {
        let settings = &self.settings;
        let amount = settings.variation / 100.0;
        let export = if settings.cue.enabled {
            let (Some(folder), Some(name)) =
                (settings.cue.folder.clone(), settings.cue.file_name(patch))
            else {
                return;
            };
            let cue = Cue::new(
                patch.category,
                settings.cue.priority,
                settings.cue.max_instances,
            );
            let patches = cue_batch(patch, amount, settings.cue.count, clock_seed());
            Export::start(patches, folder, name, settings.format, Some(cue))
        } else {
            let Some(folder) = settings.folder.clone() else {
                return;
            };
            let patches = batch(patch, amount, settings.count, clock_seed());
            let name = file_name(patch.variant_name());
            Export::start(patches, folder, name, settings.format, None)
        };
        self.message.clear();
        self.running = Some(export);
    }
}

fn files(count: usize) -> &'static str {
    if count == 1 { "file" } else { "files" }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn an_unreadable_folder_name_does_not_lose_the_other_settings() {
        let settings = ExportSettings {
            count: 33,
            folder: Some(std::ffi::OsString::from_vec(vec![b'a', 0xff]).into()),
            ..ExportSettings::default()
        };
        let text = serde_json::to_string(&settings).unwrap();
        let read: ExportSettings = serde_json::from_str(&text).unwrap();
        assert_eq!((read.count, read.folder), (33, None));
    }
}
