//! The dark theme shared by the main window and the dialogs.

use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x17, 0x17, 0x1B);
pub const BORDER: Color32 = Color32::from_rgb(0x3E, 0x3E, 0x46);
pub const TEXT: Color32 = Color32::from_rgb(0xEE, 0xEE, 0xF2);
pub const GOOD: Color32 = Color32::from_rgb(0x6B, 0xE3, 0x92);
pub const BAD: Color32 = Color32::from_rgb(0xFF, 0x70, 0x70);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xC0, 0x5A);
pub const DIM: Color32 = Color32::from_rgb(0xA6, 0xA6, 0xB0);
pub const HINT: Color32 = Color32::from_rgb(0x8E, 0x8E, 0x98);
pub const PENDING: Color32 = Color32::from_rgb(0xBC, 0xBC, 0xC6);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x6B);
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
        v.extreme_bg_color = Color32::from_rgb(0x0F, 0x0F, 0x12); // text edits
        v.faint_bg_color = Color32::from_rgb(0x20, 0x20, 0x26);
        v.selection.bg_fill = Color32::from_rgb(0x57, 0x25, 0x2A);
        v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xC9, 0xC9, 0xC9));
        v.text_edit_bg_color = Some(Color32::from_rgb(0x0F, 0x0F, 0x12));

        let button_fill = Color32::from_rgb(0x2A, 0x2A, 0x31);
        let button_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x50, 0x50, 0x5A));
        v.widgets.noninteractive.bg_fill = BACKGROUND;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x44, 0x44, 0x4C));
        v.widgets.noninteractive.corner_radius = radius;
        v.widgets.inactive.bg_fill = button_fill;
        v.widgets.inactive.weak_bg_fill = button_fill;
        v.widgets.inactive.bg_stroke = button_stroke;
        v.widgets.inactive.corner_radius = radius;
        v.widgets.hovered.bg_fill = Color32::from_rgb(0x44, 0x2B, 0x30);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x44, 0x2B, 0x30);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xA8, 0x4E, 0x4E));
        v.widgets.hovered.corner_radius = radius;
        v.widgets.active.bg_fill = Color32::from_rgb(0x70, 0x22, 0x26);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x70, 0x22, 0x26);
        v.widgets.active.corner_radius = radius;
    });
}
