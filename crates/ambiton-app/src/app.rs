use crate::audio::Audio;
use crate::drawing;
use crate::export_window::ExportWindow;
use crate::presets::Presets;
use crate::preview::{Preview, PreviewWorker};
use crate::update::Updater;
use ambiton_core::dsp::Rng;
use ambiton_core::patch::{Category, Param, Patch};
use ambiton_core::variation::randomize;
use eframe::egui::{self, Button, CentralPanel, Color32, Key, Panel, RichText, Slider, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(255, 170, 70);
pub const MUTED: Color32 = Color32::from_gray(150);

/// Sounds that can be brought back with Undo.
const HISTORY: usize = 100;

pub struct App {
    patch: Patch,
    /// Earlier sounds, newest last.
    history: Vec<Patch>,
    /// The sound before the edit in progress, such as a slider being dragged.
    before_edit: Option<Patch>,
    rng: Rng,
    /// The sustained sound that is playing and follows the sliders.
    live: Option<Patch>,
    volume: f32,
    auto_play: bool,
    audio: Result<Audio, String>,
    worker: PreviewWorker,
    preview: Preview,
    presets: Presets,
    export: ExportWindow,
    updater: Updater,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|style| {
            style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.55);
            style.spacing.item_spacing = Vec2::new(10.0, 8.0);
        });
        let patch = Patch::default();
        let volume = 0.8;
        let worker = PreviewWorker::spawn(ctx.clone());
        worker.request(patch);
        let mut updater = Updater::default();
        updater.check_at_start();
        Self {
            patch,
            history: Vec::new(),
            before_edit: None,
            live: None,
            rng: Rng::new(clock_seed()),
            volume,
            auto_play: true,
            audio: Audio::open(volume),
            worker,
            preview: Preview::default(),
            presets: Presets::default(),
            export: ExportWindow::default(),
            updater,
        }
    }

    fn play(&mut self) {
        if let Ok(audio) = &mut self.audio {
            audio.controller.play(self.patch);
            self.live = self.patch.category.is_sustained().then_some(self.patch);
        }
    }

    /// Lets the sustained sound that is playing follow the sliders. Returns false
    /// if there is none, or if it is another sound than the one on screen.
    fn follow(&mut self) -> bool {
        let Some(live) = &mut self.live else {
            return false;
        };
        let sliders_of_live = Patch {
            params: self.patch.params,
            ..*live
        };
        if self.patch != sliders_of_live {
            return false;
        }
        if *live != self.patch
            && let Ok(audio) = &mut self.audio
        {
            audio.controller.tune(self.patch.params);
            *live = self.patch;
        }
        true
    }

    /// After an edit: plays the sound again, unless it is following already.
    fn play_edit(&mut self) {
        if !self.follow() && (self.auto_play || self.live.is_some()) {
            self.play();
        }
    }

    /// Makes Undo able to bring `patch` back.
    fn remember(&mut self, patch: Patch) {
        if self.history.len() == HISTORY {
            self.history.remove(0);
        }
        self.history.push(patch);
    }

    fn replace_patch(&mut self, patch: Patch) {
        self.remember(self.patch);
        self.show_patch(patch);
    }

    fn undo(&mut self) {
        if let Some(patch) = self.history.pop() {
            self.show_patch(patch);
        }
    }

    fn show_patch(&mut self, patch: Patch) {
        self.patch = patch;
        self.worker.request(patch);
        self.play_edit();
    }

    fn randomize(&mut self) {
        let patch = randomize(&self.patch, &mut self.rng);
        self.replace_patch(patch);
    }

    fn stop(&mut self) {
        if let Ok(audio) = &mut self.audio {
            audio.controller.stop();
        }
        self.live = None;
    }

    fn categories(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        ui.label(RichText::new("Ambiton").size(26.0).strong().color(ACCENT));
        ui.add_space(12.0);
        for category in Category::ALL {
            let selected = self.patch.category == category;
            let button = Button::selectable(selected, RichText::new(category.name()).size(16.0))
                .min_size(Vec2::new(ui.available_width(), 40.0));
            let response = ui
                .add_enabled(category.is_available(), button)
                .on_disabled_hover_text("Coming in a later phase");
            if response.clicked() && !selected {
                self.stop();
                self.remember(self.patch);
                self.patch = Patch {
                    category,
                    ..Patch::default()
                };
                self.worker.request(self.patch);
            }
        }
        ui.add_space(12.0);
        ui.separator();
        self.file_buttons(ui);
    }

    fn file_buttons(&mut self, ui: &mut egui::Ui) {
        let size = Vec2::new(ui.available_width(), 32.0);
        let button = |text: &str| Button::new(RichText::new(text).size(15.0)).min_size(size);
        if ui.add(button("Export WAV…")).clicked() {
            self.export.open();
        }
        ui.add_enabled_ui(!self.presets.is_busy(), |ui| {
            if ui.add(button("Save preset…")).clicked() {
                self.presets.save(self.patch);
            }
            if ui.add(button("Load preset…")).clicked() {
                self.presets.load();
            }
        });
        if !self.presets.message.is_empty() {
            ui.colored_label(MUTED, &self.presets.message);
        }
    }

    fn status(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let mut reconnect = false;
            match &self.audio {
                Ok(audio) => {
                    ui.colored_label(MUTED, format!("Audio: {}", audio.description));
                    if audio.dropouts() > 0 {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            format!("Dropouts: {}", audio.dropouts()),
                        );
                    }
                }
                Err(message) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("Audio: {message}"));
                    reconnect = ui.button("Reconnect").clicked();
                }
            }
            if reconnect {
                self.audio = Audio::open(self.volume);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let slider = Slider::new(&mut self.volume, 0.0..=1.0).show_value(false);
                if ui.add(slider).changed()
                    && let Ok(audio) = &self.audio
                {
                    audio.controller.set_volume(self.volume);
                }
                ui.label("Volume");
                ui.separator();
                if ui.button("Check for updates").clicked() {
                    self.updater.check_now();
                }
                ui.colored_label(MUTED, Updater::build_label());
            });
        });
        ui.add_space(4.0);
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let before = self.patch;
        let mut changed = false;
        // Set when an edit is complete, so a drag triggers one sound, not many.
        let mut committed = false;

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (i, name) in self.patch.category.variants().iter().enumerate() {
                let selected = usize::from(self.patch.variant) == i;
                let button = Button::selectable(selected, RichText::new(*name).size(15.0))
                    .min_size(Vec2::new(84.0, 32.0));
                if ui.add(button).clicked() {
                    self.patch.variant = i as u8;
                    changed = !selected;
                    committed = true;
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let height = 170.0;
            let width = ui.available_width() - ui.spacing().item_spacing.x;
            drawing::waveform(ui, Vec2::new(width * 0.6, height), &self.preview);
            drawing::spectrum(ui, Vec2::new(width * 0.4, height), &self.preview);
        });
        ui.add_space(8.0);

        for param in Param::ALL {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [90.0, 34.0],
                    egui::Label::new(
                        RichText::new(self.patch.category.param_name(param)).size(17.0),
                    ),
                );
                ui.spacing_mut().slider_width = ui.available_width() - 70.0;
                ui.spacing_mut().interact_size.y = 34.0;
                let (response, moved) = macro_slider(ui, self.patch.get(param));
                if let Some(value) = moved {
                    self.patch.set(param, value);
                    changed = true;
                    committed |= !response.dragged();
                }
                committed |= response.drag_stopped();
            });
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let big = |text: &str| {
                let text = RichText::new(text).size(20.0).strong();
                Button::new(text.color(Color32::BLACK))
                    .fill(ACCENT)
                    .min_size(Vec2::new(140.0, 48.0))
            };
            let plain = |text: &str| {
                Button::new(RichText::new(text).size(18.0)).min_size(Vec2::new(80.0, 48.0))
            };
            let play = big("Play");
            if ui.add(play).on_hover_text("Space").clicked() {
                self.play();
            }
            if ui.add(plain("Stop")).clicked() {
                self.stop();
            }
            let tip = "A new sound of this kind (R)";
            if ui.add(big("Randomize")).on_hover_text(tip).clicked() {
                self.randomize();
            }
            let undo = ui.add_enabled(!self.history.is_empty(), plain("Undo"));
            if undo
                .on_hover_text("Back to the sound before the last change")
                .clicked()
            {
                self.undo();
            }
            ui.checkbox(&mut self.auto_play, "Play on change");
        });

        if changed {
            self.before_edit.get_or_insert(before);
            self.worker.request(self.patch);
            self.follow();
        }
        if committed && let Some(patch) = self.before_edit.take() {
            self.remember(patch);
        }
        if committed {
            self.play_edit();
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(preview) = self.worker.latest() {
            self.preview = preview;
        }
        if self.audio.as_ref().is_ok_and(Audio::is_lost) {
            self.audio = Err("Output device disconnected".into());
            self.live = None;
        }
        if let Some(patch) = self.presets.poll() {
            self.replace_patch(patch);
        }
        if self.presets.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // Works while a slider or button has focus, but not while typing a value.
        if !ctx.text_edit_focused() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space)) {
                if self.live.is_some() {
                    self.stop();
                } else {
                    self.play();
                }
            }
            if ctx.input_mut(take_fresh_r) {
                self.randomize();
            }
        }
        // Notices a lost device even while the user is idle.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        Panel::bottom("status").show(ui, |ui| self.status(ui));
        Panel::left("categories")
            .resizable(false)
            .exact_size(210.0)
            .show(ui, |ui| self.categories(ui));
        CentralPanel::default().show(ui, |ui| self.editor(ui));
        self.export.show(ui.ctx(), &self.patch);
        self.updater.show(ui.ctx());
    }
}

/// Takes R from the input, without the repeats of a held key: they would flush
/// the undo history.
fn take_fresh_r(input: &mut egui::InputState) -> bool {
    let mut fresh = false;
    input.events.retain(|event| match event {
        egui::Event::Key {
            key: Key::R,
            pressed: true,
            repeat,
            modifiers,
            ..
        } if modifiers.is_none() => {
            fresh |= !repeat;
            false
        }
        _ => true,
    });
    fresh
}

/// Differs from call to call, so chance does not repeat itself.
pub fn clock_seed() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(1, |time| time.as_nanos() as u64)
}

/// A slider for a value in 0..1, shown in percent. Returns the new value only if
/// the user changed it.
fn macro_slider(ui: &mut egui::Ui, value: f32) -> (egui::Response, Option<f32>) {
    // The slider rounds to whole percent and calls that a change. Dividing and
    // multiplying by 100 is not exact, so some values would change forever, and
    // each change plays the sound again.
    let shown = (value * 100.0).round();
    let mut percent = shown;
    let slider = Slider::new(&mut percent, 0.0..=100.0)
        .fixed_decimals(0)
        .suffix("%")
        .trailing_fill(true);
    let response = ui.add(slider);
    let moved = (percent != shown).then_some(percent / 100.0);
    (response, moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_untouched_slider_never_reports_a_change() {
        let ctx = egui::Context::default();
        let mut restless = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for i in 0..=1_000 {
                let mut value = i as f32 / 1_000.0;
                for _ in 0..3 {
                    let (_, moved) = macro_slider(ui, value);
                    if let Some(new) = moved {
                        restless.push((i, new));
                        value = new;
                    }
                }
            }
        });
        output.textures_delta.clear();
        assert!(restless.is_empty(), "{} {restless:?}", restless.len());
    }
}
