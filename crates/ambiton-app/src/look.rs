//! The look that Ambiton shares with Musiton: flat and square, with one accent colour.
//! Grays and fonts follow `crates/musiton-ui/src/look.rs` of Musiton. The warm accent
//! is Ambiton's own (owner decision).

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    RichText, Shadow, Stroke, Style, TextStyle, Theme, Vec2,
};
use std::sync::Arc;

/// Values, and the buttons used most.
pub const ACCENT: Color32 = Color32::from_rgb(255, 170, 70);
pub const MUTED: Color32 = Color32::from_gray(150);
/// Behind the areas of the window.
pub const BACK: Color32 = Color32::from_gray(12);
/// A hole in an area, such as a picture of the sound.
pub const SUNKEN: Color32 = Color32::from_gray(14);
pub const LINE: Color32 = Color32::from_gray(44);

const SEMIBOLD: &str = "semibold";

pub fn apply(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, set_style);
}

pub fn title(text: &str, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, FontFamily::Name(SEMIBOLD.into())))
}

/// One of the window's areas: a flat box with a thin gap to its neighbours.
pub fn area() -> Frame {
    Frame::new()
        .fill(Color32::from_gray(27))
        .inner_margin(Margin::symmetric(10, 6))
        .outer_margin(Margin::same(1))
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let medium = include_bytes!("../assets/fonts/Inter-Medium.otf");
    let semibold = include_bytes!("../assets/fonts/Inter-SemiBold.otf");
    for (name, bytes) in [("inter", &medium[..]), (SEMIBOLD, &semibold[..])] {
        let data = Arc::new(FontData::from_static(bytes));
        fonts.font_data.insert(name.into(), data);
    }
    let family = fonts.families.entry(FontFamily::Proportional).or_default();
    // The fonts of egui stay behind Inter, for signs that it lacks.
    let mut titles = family.clone();
    titles.insert(0, SEMIBOLD.into());
    family.insert(0, "inter".into());
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), titles);
    fonts
}

fn set_style(style: &mut Style) {
    let gray = Color32::from_gray;
    let v = &mut style.visuals;
    v.panel_fill = gray(27);
    v.window_fill = gray(33);
    v.window_stroke = Stroke::new(1.0, gray(62));
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.extreme_bg_color = gray(16);
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(130),
    };
    v.window_shadow = v.popup_shadow;
    v.selection.bg_fill = Color32::from_rgb(140, 88, 24);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(255, 240, 216));
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    for (state, fill, text) in [
        (&mut w.noninteractive, 27, 200),
        (&mut w.inactive, 43, 222),
        (&mut w.hovered, 58, 255),
        (&mut w.active, 70, 255),
        (&mut w.open, 52, 255),
    ] {
        // Buttons use the weak one, checkboxes and sliders the other.
        state.bg_fill = gray(fill).lerp_to_gamma(gray(text), 0.12);
        state.weak_bg_fill = gray(fill);
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, gray(text));
        state.corner_radius = CornerRadius::ZERO;
        state.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.button_padding = Vec2::new(8.0, 3.0);
    style.spacing.interact_size.y = 22.0;
    for (text, size) in [
        (TextStyle::Small, 10.5),
        (TextStyle::Body, 12.5),
        (TextStyle::Button, 12.5),
    ] {
        style.text_styles.insert(text, FontId::proportional(size));
    }
    let heading = FontId::new(17.0, FontFamily::Name(SEMIBOLD.into()));
    style.text_styles.insert(TextStyle::Heading, heading);
}
