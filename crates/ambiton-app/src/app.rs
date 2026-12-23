use crate::audio::Audio;
use crate::preview::{Preview, PreviewWorker};
use crate::update::Updater;
use ambiton_core::patch::{Category, Param, Patch};
use eframe::egui::{
    self, Align2, Button, CentralPanel, Color32, FontId, Key, Panel, Pos2, Rect, RichText, Sense,
    Slider, Stroke, Vec2,
};

const ACCENT: Color32 = Color32::from_rgb(255, 170, 70);
const MUTED: Color32 = Color32::from_gray(150);

pub struct App {
    patch: Patch,
    volume: f32,
    auto_play: bool,
    audio: Result<Audio, String>,
    worker: PreviewWorker,
    preview: Preview,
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
            volume,
            auto_play: true,
            audio: Audio::open(volume),
            worker,
            preview: Preview::default(),
            updater,
        }
    }

    fn play(&mut self) {
        if let Ok(audio) = &mut self.audio {
            audio.controller.play(self.patch);
        }
    }

    fn stop(&mut self) {
        if let Ok(audio) = &mut self.audio {
            audio.controller.stop();
        }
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
                self.patch = Patch {
                    category,
                    ..Patch::default()
                };
                self.worker.request(self.patch);
            }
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
                    changed = true;
                    committed = true;
                }
            }
        });
        ui.add_space(4.0);
        draw_waveform(ui, &self.preview);
        ui.add_space(8.0);

        for param in Param::ALL {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [90.0, 34.0],
                    egui::Label::new(RichText::new(param.name()).size(17.0)),
                );
                ui.spacing_mut().slider_width = ui.available_width() - 70.0;
                ui.spacing_mut().interact_size.y = 34.0;
                let mut percent = self.patch.get(param) * 100.0;
                let slider = Slider::new(&mut percent, 0.0..=100.0)
                    .fixed_decimals(0)
                    .suffix("%")
                    .trailing_fill(true);
                let response = ui.add(slider);
                if response.changed() {
                    self.patch.set(param, percent / 100.0);
                    changed = true;
                    committed |= !response.dragged();
                }
                committed |= response.drag_stopped();
            });
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let play = Button::new(
                RichText::new("Play")
                    .size(20.0)
                    .strong()
                    .color(Color32::BLACK),
            )
            .fill(ACCENT)
            .min_size(Vec2::new(150.0, 48.0));
            if ui.add(play).on_hover_text("Space").clicked() {
                self.play();
            }
            let stop =
                Button::new(RichText::new("Stop").size(18.0)).min_size(Vec2::new(90.0, 48.0));
            if ui.add(stop).clicked() {
                self.stop();
            }
            ui.checkbox(&mut self.auto_play, "Play on change");
        });

        if changed {
            self.worker.request(self.patch);
        }
        if committed && self.auto_play {
            self.play();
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
        }
        // Works while a slider or button has focus, but not while typing a value.
        if !ctx.text_edit_focused()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space))
        {
            self.play();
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
        self.updater.show(ui.ctx());
    }
}

fn draw_waveform(ui: &mut egui::Ui, preview: &Preview) {
    let size = Vec2::new(ui.available_width(), 170.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_gray(16));
    let mid = rect.center().y;
    painter.hline(
        rect.x_range(),
        mid,
        Stroke::new(1.0, Color32::from_gray(50)),
    );

    let width = rect.width() / preview.columns.len().max(1) as f32;
    let half = rect.height() * 0.48;
    for (i, &(lo, hi)) in preview.columns.iter().enumerate() {
        let x = rect.left() + i as f32 * width;
        // At least one pixel tall, so quiet passages stay visible.
        let top = mid - hi * half - 0.5;
        let bottom = mid - lo * half + 0.5;
        let bar = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + width, bottom));
        painter.rect_filled(bar, 0.0, ACCENT);
    }

    let peak_db = 20.0 * preview.peak.max(1.0e-5).log10();
    painter.text(
        rect.right_top() + Vec2::new(-8.0, 6.0),
        Align2::RIGHT_TOP,
        format!("{:.2} s   peak {peak_db:.1} dBFS", preview.seconds),
        FontId::proportional(13.0),
        MUTED,
    );
}
