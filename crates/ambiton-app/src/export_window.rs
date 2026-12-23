//! The window for exporting the current sound and its variations.

use crate::app::clock_seed;
use crate::dialogs::{Answer, Dialog};
use crate::export::{Depth, Export, Format, Written, file_name};
use crate::sound_cue::{self, CueSettings};
use ambiton_core::patch::Patch;
use ambiton_core::variation::batch;
use eframe::egui::{self, Slider};
use serde::{Deserialize, Serialize, Serializer};
use std::path::PathBuf;

const MOST_FILES: usize = 500;
const MOST_IN_CUE: usize = 64;
const LONGEST_NAME: usize = 60;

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
    /// Also write an Ungine Sound Cue that plays the files.
    as_cue: bool,
    /// Number of sounds in a cue. Fewer than one would want as loose files.
    cue_count: usize,
    /// Empty means the name of the sound.
    cue_name: String,
    cue: CueSettings,
}

/// JSON cannot hold every path of Linux. Forgetting such a folder is better than
/// failing to save all settings.
fn readable_path<S: Serializer>(path: &Option<PathBuf>, serializer: S) -> Result<S::Ok, S::Error> {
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
            as_cue: false,
            cue_count: 8,
            cue_name: String::new(),
            cue: CueSettings::default(),
        }
    }
}

impl ExportSettings {
    /// Brings values from an edited or damaged file back into range.
    pub fn sanitized(mut self) -> Self {
        self.count = self.count.clamp(1, MOST_FILES);
        self.cue_count = self.cue_count.clamp(1, MOST_IN_CUE);
        self.cue_name = self.cue_name.chars().take(LONGEST_NAME).collect();
        self.cue = self.cue.sanitized();
        self.variation = self.variation.clamp(0.0, 100.0);
        self.format.loop_seconds = self.format.loop_seconds.clamp(1.0, LONGEST_LOOP_SECONDS);
        if !RATES
            .iter()
            .any(|(rate, _)| *rate == self.format.sample_rate)
        {
            self.format.sample_rate = Format::default().sample_rate;
        }
        self
    }

    fn files(&self) -> usize {
        if self.as_cue {
            self.cue_count
        } else {
            self.count
        }
    }

    /// What the files are called, without number and ending.
    fn name(&self, patch: &Patch) -> String {
        if self.as_cue && !self.cue_name.trim().is_empty() {
            file_name(&self.cue_name)
        } else {
            file_name(patch.variant_name())
        }
    }
}

pub struct ExportWindow {
    open: bool,
    pub settings: ExportSettings,
    dialog: Option<Dialog>,
    running: Option<Export>,
    message: String,
}

impl ExportWindow {
    pub fn new(settings: ExportSettings) -> Self {
        Self {
            open: false,
            settings,
            dialog: None,
            running: None,
            message: String::new(),
        }
    }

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
                self.settings.folder = Some(folder);
                self.dialog = None;
            }
            Some(Answer::Cancelled) => self.dialog = None,
            Some(Answer::Open) | None => {}
        }
        if let Some(result) = self.running.as_ref().and_then(Export::result) {
            self.message = match result {
                Ok(Written { sounds, cue: None }) => format!("Wrote {sounds} {}.", files(sounds)),
                Ok(Written {
                    sounds,
                    cue: Some(cue),
                }) => format!("Wrote {cue} with {sounds} {}.", files(sounds)),
                Err(e) => format!("Export stopped: {e:#}"),
            };
            self.running = None;
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, patch: &Patch) {
        egui::Grid::new("export settings")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                let settings = &mut self.settings;
                ui.label("Type");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut settings.as_cue, false, "WAV files");
                    ui.selectable_value(&mut settings.as_cue, true, "Ungine Sound Cue")
                        .on_hover_text("WAV files and a .ucue that plays one of them at random");
                });
                ui.end_row();

                if settings.as_cue {
                    ui.label("Name");
                    ui.add(
                        egui::TextEdit::singleline(&mut settings.cue_name)
                            .hint_text(file_name(patch.variant_name()))
                            .char_limit(LONGEST_NAME),
                    );
                    ui.end_row();
                }

                ui.label("Files");
                let count = if settings.as_cue {
                    Slider::new(&mut settings.cue_count, 1..=MOST_IN_CUE)
                } else {
                    Slider::new(&mut settings.count, 1..=MOST_FILES)
                };
                ui.add(count.logarithmic(true));
                ui.end_row();

                ui.label("Variation");
                ui.add_enabled(
                    self.settings.files() > 1,
                    Slider::new(&mut self.settings.variation, 0.0..=100.0)
                        .fixed_decimals(0)
                        .suffix("%"),
                );
                ui.end_row();

                if patch.category.is_sustained() {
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
                        self.dialog = Some(Dialog::folder(self.settings.folder.as_deref()));
                    }
                    let text = match &self.settings.folder {
                        Some(folder) => folder.display().to_string(),
                        None => "not chosen yet".into(),
                    };
                    ui.add(egui::Label::new(text).truncate());
                });
                ui.end_row();

                if self.settings.as_cue {
                    cue_controls(ui, &mut self.settings.cue, patch.category.is_sustained());
                }
            });
        ui.weak(
            "The first file is the current sound, the others are new variations \
             each time. \
             Existing files are kept.",
        );
        if self.settings.as_cue
            && let Some(folder) = &self.settings.folder
            && !sound_cue::is_in_content(folder)
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "This folder is not inside the Content folder of an Ungine project.",
            );
        }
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
        let count = self.settings.files();
        let name = self.settings.name(patch);
        let text = if self.settings.as_cue {
            format!("Export {}", sound_cue::file_for(&name))
        } else {
            format!("Export {count} {}", files(count))
        };
        let button = egui::Button::new(egui::RichText::new(text).size(16.0));
        let clicked = ui
            .add_enabled(self.settings.folder.is_some(), button)
            .on_disabled_hover_text("Choose a folder first")
            .clicked();
        if clicked && let Some(folder) = &self.settings.folder {
            self.message.clear();
            self.running = Some(Export::start(
                batch(patch, self.settings.variation / 100.0, count, clock_seed()),
                folder.clone(),
                name,
                self.settings.format,
                self.settings.as_cue.then(|| {
                    if patch.category.is_sustained() {
                        self.settings.cue.for_loops()
                    } else {
                        self.settings.cue
                    }
                }),
            ));
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
    }
}

/// How the game plays the sounds of a cue.
fn cue_controls(ui: &mut egui::Ui, cue: &mut CueSettings, is_loop: bool) {
    let lowest = if is_loop { sound_cue::LOOP_PRIORITY } else { 0 };
    let spread = |value| {
        Slider::new(value, 0.0..=sound_cue::LARGEST_SPREAD_PERCENT)
            .fixed_decimals(0)
            .suffix("%")
    };
    ui.label("Random volume");
    ui.add(spread(&mut cue.volume_spread))
        .on_hover_text("How much quieter the game may play a sound");
    ui.end_row();
    ui.label("Random pitch");
    ui.add(spread(&mut cue.pitch_spread))
        .on_hover_text("How much higher or lower the game may play a sound");
    ui.end_row();
    ui.label("Priority");
    let mut priority = cue.priority.max(lowest);
    let slider = ui
        .add(Slider::new(&mut priority, lowest..=255))
        .on_hover_text("When too many sounds play, the lowest numbers stop first");
    if slider.changed() {
        cue.priority = priority;
    }
    ui.end_row();
    ui.label("At once");
    if is_loop {
        ui.label("no limit")
            .on_hover_text("Otherwise a new loop would end an older one for good");
        ui.end_row();
        return;
    }
    ui.add(
        Slider::new(&mut cue.instances, 0..=sound_cue::MOST_INSTANCES).custom_formatter(
            |count, _| match count {
                0.0 => "no limit".into(),
                _ => format!("{count:.0}"),
            },
        ),
    )
    .on_hover_text("How often this cue may sound at the same time");
    ui.end_row();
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
