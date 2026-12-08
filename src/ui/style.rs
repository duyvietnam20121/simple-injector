//! The dark theme shared by the main window and the dialogs.

use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x33);
pub const BORDER: Color32 = Color32::from_rgb(0x5C, 0x5C, 0x66);
pub const TEXT: Color32 = Color32::from_rgb(0xF6, 0xF6, 0xF8);
pub const GOOD: Color32 = Color32::from_rgb(0x7C, 0xF0, 0xA3);
pub const BAD: Color32 = Color32::from_rgb(0xFF, 0x82, 0x82);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xCB, 0x6B);
pub const DIM: Color32 = Color32::from_rgb(0xD0, 0xD0, 0xD8);
pub const HINT: Color32 = Color32::from_rgb(0xB6, 0xB6, 0xC0);
pub const PENDING: Color32 = Color32::from_rgb(0xD4, 0xD4, 0xDC);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x7A);
pub const WINDOW_RADIUS: u8 = 12;

pub fn status_color(good: bool) -> Color32 {
    if good { GOOD } else { BAD }
}

/// Fonts: Segoe UI (like the original) with Segoe UI Symbol as a fallback for ✓ ✗ ↻ ⚠ on
/// Windows, Consolas for the JSON editor. Missing files are simply skipped.
fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");

    let mut add = |file: &str, name: &str, family: FontFamily, front: bool| {
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            fonts.font_data.insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
            let list = fonts.families.entry(family).or_default();
            if front {
                list.insert(0, name.to_string());
            } else {
                list.push(name.to_string());
            }
        }
    };
    add("segoeui.ttf", "segoe-ui", FontFamily::Proportional, true);
    add("seguisym.ttf", "segoe-symbols", FontFamily::Proportional, false);
    add("seguisym.ttf", "segoe-symbols", FontFamily::Monospace, false);
    add("consola.ttf", "consolas", FontFamily::Monospace, true);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &Context) {
    install_fonts(ctx);

    ctx.style_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::new(10.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(16.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 10.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.interaction.selectable_labels = false;

        let radius = CornerRadius::same(5);
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = BACKGROUND;
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.window_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = Color32::from_rgb(0x1F, 0x1F, 0x24); // text edits
        v.faint_bg_color = Color32::from_rgb(0x35, 0x35, 0x3C);
        v.selection.bg_fill = Color32::from_rgb(0x74, 0x34, 0x3B);
        v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xC9, 0xC9, 0xC9));
        v.text_edit_bg_color = Some(Color32::from_rgb(0x1F, 0x1F, 0x24));

        let button_fill = Color32::from_rgb(0x42, 0x42, 0x4B);
        let button_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x6A, 0x6A, 0x75));
        v.widgets.noninteractive.bg_fill = BACKGROUND;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x5E, 0x5E, 0x69));
        v.widgets.noninteractive.corner_radius = radius;
        v.widgets.inactive.bg_fill = button_fill;
        v.widgets.inactive.weak_bg_fill = button_fill;
        v.widgets.inactive.bg_stroke = button_stroke;
        v.widgets.inactive.corner_radius = radius;
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x5E, 0x3C, 0x42);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x5E, 0x3C, 0x42);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xD2, 0x68, 0x68));
        v.widgets.hovered.corner_radius = radius;
        v.widgets.active.bg_fill = Color32::from_rgb(0x8A, 0x2E, 0x34);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x8A, 0x2E, 0x34);
        v.widgets.active.corner_radius = radius;
    });
}
