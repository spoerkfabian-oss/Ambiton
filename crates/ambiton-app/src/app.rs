use crate::audio::{Audio, Output};
use crate::compare::Compare;
use crate::drawing;
use crate::export_window::ExportWindow;
use crate::history::History;
use crate::look::{self, ACCENT, MUTED};
use crate::presets::Presets;
use crate::preview::{Preview, PreviewWorker};
use crate::profiling::{self, Recording};
use crate::settings::Settings;
use crate::settings_window::SettingsWindow;
use crate::update::Updater;
use ambiton_core::dsp::Rng;
use ambiton_core::factory;
use ambiton_core::patch::{Category, Param, Patch};
use ambiton_core::preset::to_json;
use ambiton_core::variation::randomize;
use eframe::egui::{
    self, Button, CentralPanel, Color32, ColorImage, Key, Modifiers, Panel, RichText, Slider,
    TextureFilter, TextureHandle, TextureOptions, Vec2,
};
use std::path::PathBuf;

/// Name of the settings in the storage of eframe.
const SETTINGS_KEY: &str = "settings";

pub struct App {
    logo: TextureHandle,
    patch: Patch,
    history: History,
    compare: Compare,
    rng: Rng,
    /// The sustained sound that is playing and follows the sliders.
    live: Option<Patch>,
    volume: f32,
    auto_play: bool,
    audio: Result<Audio, String>,
    output: Output,
    settings_window: SettingsWindow,
    /// The setting. `live_recording` is what is running.
    monitoring: bool,
    live_recording: Option<Recording>,
    worker: PreviewWorker,
    preview: Preview,
    presets: Presets,
    export: ExportWindow,
    updater: Updater,
}

impl App {
    /// `preset` is a file to open instead of the last sound. If the program already
    /// records `to_file`, nothing is sent to Timesaver.
    pub fn new(cc: &eframe::CreationContext<'_>, preset: Option<PathBuf>, to_file: bool) -> Self {
        let ctx = &cc.egui_ctx;
        look::apply(ctx);
        let stored = cc.storage.and_then(|s| s.get_string(SETTINGS_KEY));
        let settings = Settings::from_text(&stored.unwrap_or_default());
        // Before the audio and preview threads start, so that they can register. A
        // failure here must not keep the app from starting.
        let live_recording = (settings.monitoring && !to_file)
            .then(Recording::live)
            .and_then(Result::ok);
        profiling::register_thread("Window");
        let mut presets = Presets::default();
        let opened = preset.and_then(|path| presets.open(path));
        let last = settings.sound();
        let patch = opened.unwrap_or(last);
        let mut history = History::default();
        if opened.is_some() {
            // The last sound may not be saved anywhere else.
            history.replace(&last);
        }
        let worker = PreviewWorker::spawn(ctx.clone());
        worker.request(patch);
        let mut updater = Updater::default();
        updater.check_at_start();
        let mut app = Self {
            logo: load_logo(ctx),
            patch,
            history,
            compare: Compare::new(settings.other_sound(), settings.shows_b),
            live: None,
            rng: Rng::new(clock_seed()),
            volume: settings.volume,
            auto_play: settings.auto_play,
            audio: Audio::open(settings.volume, &settings.output),
            output: settings.output,
            settings_window: SettingsWindow::default(),
            monitoring: settings.monitoring,
            live_recording,
            worker,
            preview: Preview::default(),
            presets,
            export: ExportWindow::new(settings.export),
            updater,
        };
        if opened.is_some() && app.auto_play {
            app.play();
        }
        app
    }

    fn play(&mut self) {
        if let Ok(audio) = &mut self.audio
            && audio.controller.play(self.patch)
        {
            self.live = self.patch.category.is_sustained().then_some(self.patch);
        }
    }

    fn stop(&mut self) {
        let heard = match &mut self.audio {
            Ok(audio) => audio.controller.stop(),
            Err(_) => true,
        };
        // If the audio thread is stuck, the sound will go on.
        if heard {
            self.live = None;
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
            && audio.controller.tune(self.patch.params)
        {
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

    fn replace_patch(&mut self, patch: Patch) {
        if patch == self.patch {
            // Not a step for Undo, which would also clear Redo.
            self.play_edit();
            return;
        }
        self.history.replace(&self.patch);
        self.show_patch(patch);
    }

    fn undo(&mut self) {
        if let Some(patch) = self.history.undo(&self.patch) {
            self.show_patch(patch);
        }
    }

    fn redo(&mut self) {
        if let Some(patch) = self.history.redo(&self.patch) {
            self.show_patch(patch);
        }
    }

    /// Switches between sound A and sound B.
    fn switch(&mut self) {
        let mut patch = self.patch;
        self.compare.switch(&mut patch, &mut self.history);
        self.show_patch(patch);
    }

    fn open_audio(&mut self) {
        self.live = None;
        // Closed first, because some devices accept only one stream.
        self.audio = Err("Opening".into());
        self.audio = Audio::open(self.volume, &self.output);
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

    fn categories(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.image((self.logo.id(), Vec2::splat(36.0)));
            ui.label(look::title("Ambiton", 22.0));
        });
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
                self.history.replace(&self.patch);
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
        if ui.add(button("Export…")).clicked() {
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
                self.open_audio();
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
                if ui.button("Settings").clicked() {
                    self.settings_window.open(ui.ctx());
                }
            });
        });
        ui.add_space(4.0);
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let before = self.patch;
        let mut replay = false;
        let mut chosen = None;

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for (i, name) in self.patch.category.variants().iter().enumerate() {
                let selected = usize::from(self.patch.variant) == i;
                let button = Button::selectable(selected, RichText::new(*name).size(15.0))
                    .min_size(Vec2::new(84.0, 32.0));
                if ui.add(button).clicked() {
                    self.patch.variant = i as u8;
                    replay = true;
                }
            }
            chosen = factory_menu(ui, self.patch.category);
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
                if let Some(value) = macro_slider(ui, self.patch.get(param)) {
                    self.patch.set(param, value);
                }
            });
        }

        if self.patch != before {
            self.history.edit(before);
            self.worker.request(self.patch);
            self.follow();
        }
        // A drag or a held arrow key is one step and triggers one sound.
        if self.history.is_editing() && !ui.input(is_holding) {
            self.history.finish_edit(&self.patch);
            replay = true;
        }
        if replay {
            self.play_edit();
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let plain = |text: &str| {
                Button::new(RichText::new(text).size(18.0)).min_size(Vec2::new(80.0, 48.0))
            };
            if big_button(ui, "Play").on_hover_text("Space").clicked() {
                self.play();
            }
            if ui.add(plain("Stop")).clicked() {
                self.stop();
            }
            let tip = "A new sound of this kind (R)";
            if big_button(ui, "Randomize").on_hover_text(tip).clicked() {
                self.randomize();
            }
            let undo = ui.add_enabled(self.history.can_undo(), plain("Undo"));
            if undo
                .on_hover_text("Back to the sound before the last change (Ctrl+Z)")
                .clicked()
            {
                self.undo();
            }
            let redo = ui.add_enabled(self.history.can_redo(), plain("Redo"));
            if redo.on_hover_text("Ctrl+Y").clicked() {
                self.redo();
            }
            ui.checkbox(&mut self.auto_play, "Play on change");
        });
        ui.add_space(4.0);
        self.compare_row(ui);
        // Last, so that it is a step of its own for Undo.
        if let Some(patch) = chosen {
            self.replace_patch(patch);
        }
    }

    fn compare_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // As tall as the buttons, or it would sit above their middle.
            ui.set_min_height(32.0);
            ui.label(RichText::new("Compare").size(15.0));
            for (name, is_b) in [("A", false), ("B", true)] {
                let shown = self.compare.is_b() == is_b;
                let button = Button::selectable(shown, RichText::new(name).size(16.0).strong())
                    .min_size(Vec2::new(44.0, 32.0));
                let response = ui
                    .add(button)
                    .on_hover_text("Switch between two sounds (C)");
                if response.clicked() && !shown {
                    self.switch();
                }
            }
            let (text, other) = if self.compare.is_b() {
                ("Copy to A", "A")
            } else {
                ("Copy to B", "B")
            };
            let differs = self.compare.other().is_none_or(|sound| sound != self.patch);
            let copy = ui.add_enabled(differs, Button::new(text).min_size(Vec2::new(90.0, 32.0)));
            let tip = format!("Makes {other} the same as this sound");
            if copy.on_hover_text(tip).clicked() {
                self.compare.copy_to_other(self.patch);
            }
        });
    }
}

/// A button in the accent colour, lighter under the mouse and darker when pressed.
fn big_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = ACCENT;
        widgets.hovered.weak_bg_fill = ACCENT.lerp_to_gamma(Color32::WHITE, 0.3);
        widgets.active.weak_bg_fill = ACCENT.lerp_to_gamma(Color32::BLACK, 0.2);
        let text = look::title(text, 17.0).color(Color32::BLACK);
        ui.add(Button::new(text).min_size(Vec2::new(140.0, 48.0)))
    })
    .inner
}

/// Offers the ready-made sounds of a category and returns the one that was chosen.
fn factory_menu(ui: &mut egui::Ui, category: Category) -> Option<Patch> {
    factory::presets(category).next()?;
    let mut chosen = None;
    ui.menu_button(RichText::new("Ready-made").size(15.0), |ui| {
        for preset in factory::presets(category) {
            if ui.button(RichText::new(preset.name).size(15.0)).clicked() {
                chosen = Some(preset.patch());
                ui.close();
            }
        }
    });
    chosen
}

impl eframe::App for App {
    /// Called every 30 seconds and on exit.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let settings = Settings {
            volume: self.volume,
            auto_play: self.auto_play,
            output: self.output.clone(),
            export: self.export.settings.clone(),
            monitoring: self.monitoring,
            sound: to_json(&self.patch),
            other_sound: self
                .compare
                .other()
                .as_ref()
                .map_or_else(String::new, to_json),
            shows_b: self.compare.is_b(),
        };
        if let Some(text) = settings.to_text() {
            storage.set_string(SETTINGS_KEY, text);
        }
    }

    /// Shows in the gaps between the areas.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        look::BACK.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        profiling::zone!("Logic");
        if let Some(preview) = self.worker.latest() {
            self.preview = preview;
        }
        if self.audio.as_ref().is_ok_and(Audio::is_lost) {
            self.audio = Err("Output device disconnected".into());
            self.live = None;
        }
        // Sends slider values again that a full queue has refused.
        self.follow();
        if let Some(patch) = self.presets.poll() {
            self.replace_patch(patch);
        }
        if self.presets.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // Works while a slider or button has focus, but not while typing a value.
        if !ctx.text_edit_focused() {
            if ctx.input_mut(|i| take_fresh(i, Key::Space)) {
                if self.live.is_some() {
                    self.stop();
                } else {
                    self.play();
                }
            }
            // The longer shortcut first, because the shorter one ignores Shift.
            let redo_keys = [
                (Modifiers::COMMAND | Modifiers::SHIFT, Key::Z),
                (Modifiers::COMMAND, Key::Y),
            ];
            if redo_keys
                .iter()
                .any(|&(modifiers, key)| ctx.input_mut(|i| i.consume_key(modifiers, key)))
            {
                self.redo();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
                self.undo();
            }
            if ctx.input_mut(|i| take_fresh(i, Key::R)) {
                self.randomize();
            }
            // During a drag, the slider would carry its value over to the other sound.
            if ctx.input_mut(|i| take_fresh(i, Key::C) && !is_holding(i)) {
                self.switch();
            }
        }
        // Notices a lost device even while the user is idle.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        profiling::zone!("Window");
        Panel::bottom("status")
            .frame(look::area())
            .show(ui, |ui| self.status(ui));
        Panel::left("categories")
            .resizable(false)
            .exact_size(210.0)
            .frame(look::area())
            .show(ui, |ui| self.categories(ui));
        CentralPanel::default().frame(look::area()).show(ui, |ui| {
            // Scrolls only in small windows.
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.editor(ui));
        });
        self.export.show(ui.ctx(), &self.patch);
        let output = self.output.clone();
        self.settings_window
            .show(ui.ctx(), &mut self.output, &mut self.monitoring);
        if self.output != output {
            self.open_audio();
        }
        if !self.monitoring {
            self.live_recording = None;
        }
        self.updater.show(ui.ctx());
        profiling::frame_mark!("Frame");
    }
}

fn load_logo(ctx: &egui::Context) -> TextureHandle {
    let icon = crate::icon();
    let size = [icon.width as usize, icon.height as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
    // Drawn much smaller than it is, so it needs smooth shrinking.
    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
    ctx.load_texture("logo", image, options)
}

/// Whether the user is still busy with a slider.
fn is_holding(input: &egui::InputState) -> bool {
    let arrows = [
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::ArrowUp,
        Key::ArrowDown,
    ];
    input.pointer.any_down() || arrows.iter().any(|&key| input.key_down(key))
}

/// Takes a key press from the input. Repeats of a held key are dropped: they
/// would start and stop a sound in turn, or flush the undo history.
fn take_fresh(input: &mut egui::InputState, wanted: Key) -> bool {
    let mut fresh = false;
    input.events.retain(|event| match event {
        egui::Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } if *key == wanted && modifiers.is_none() => {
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
fn macro_slider(ui: &mut egui::Ui, value: f32) -> Option<f32> {
    // The slider rounds to whole percent and calls that a change. Dividing and
    // multiplying by 100 is not exact, so some values would change forever, and
    // each change plays the sound again.
    let shown = (value * 100.0).round();
    let mut percent = shown;
    let slider = Slider::new(&mut percent, 0.0..=100.0)
        .fixed_decimals(0)
        .suffix("%")
        .trailing_fill(true);
    // The filled part of a slider has the colour of a selection.
    // So has the text in its number field while it is typed over.
    ui.visuals_mut().selection.bg_fill = ACCENT;
    ui.visuals_mut().selection.stroke.color = Color32::BLACK;
    ui.add(slider);
    (percent != shown).then_some(percent / 100.0)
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
                    if let Some(new) = macro_slider(ui, value) {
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
