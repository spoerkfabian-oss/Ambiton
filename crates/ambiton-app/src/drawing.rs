//! Pictures of the current sound.

use crate::app::{ACCENT, MUTED};
use crate::preview::Preview;
use ambiton_core::spectrum::{FLOOR_DB, HIGHEST_HZ, LOWEST_HZ};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// Level at the top of the spectrum, in dB. Even loud noise stays well below 0.
const TOP_DB: f32 = -10.0;

pub fn waveform(ui: &mut egui::Ui, size: Vec2, preview: &Preview) {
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

    let length = if preview.is_loop {
        format!("{:.0} s loop", preview.seconds)
    } else {
        format!("{:.2} s", preview.seconds)
    };
    let peak_db = 20.0 * preview.peak.max(1.0e-5).log10();
    // On its own background, because loud sounds fill the whole picture.
    let text = format!("{length}   peak {peak_db:.1} dBFS");
    let text = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::LIGHT_GRAY);
    let corner = rect.right_top() + Vec2::new(-10.0, 6.0);
    let place = Align2::RIGHT_TOP.anchor_size(corner, text.size());
    painter.rect_filled(place.expand(4.0), 4.0, Color32::from_black_alpha(190));
    painter.galley(place.min, text, Color32::LIGHT_GRAY);
}

pub fn spectrum(ui: &mut egui::Ui, size: Vec2, preview: &Preview) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_gray(16));

    for (hz, name) in [(100.0, "100 Hz"), (1_000.0, "1k"), (10_000.0, "10k")] {
        let across = f32::ln(hz / LOWEST_HZ) / f32::ln(HIGHEST_HZ / LOWEST_HZ);
        let x = rect.left() + across * rect.width();
        painter.vline(x, rect.y_range(), Stroke::new(1.0, Color32::from_gray(38)));
        painter.text(
            Pos2::new(x + 4.0, rect.top() + 6.0),
            Align2::LEFT_TOP,
            name,
            FontId::proportional(11.0),
            MUTED,
        );
    }

    let width = rect.width() / preview.bands.len().max(1) as f32;
    for (i, &db) in preview.bands.iter().enumerate() {
        let level = ((db - FLOOR_DB) / (TOP_DB - FLOOR_DB)).clamp(0.0, 1.0);
        let x = rect.left() + i as f32 * width;
        let top = rect.bottom() - level * (rect.height() - 24.0);
        let bar = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + width, rect.bottom()));
        painter.rect_filled(bar, 0.0, ACCENT.gamma_multiply(0.75));
    }
}
