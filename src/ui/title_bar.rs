//! The custom title bar of the frameless window: icon, title, minimize / close, drag to move.

use egui::{Align, Layout, RichText, Sense, TextureHandle, ViewportCommand};

use super::style::{ACCENT, TEXT};

pub const HEIGHT: f32 = 36.0;

pub fn show(ui: &mut egui::Ui, icon: Option<&TextureHandle>, title: &str) {
    let ctx = ui.ctx().clone();

    // The whole bar drags the window; the buttons are added on top and take their own clicks.
    let bar = ui.max_rect();
    let drag = ui.interact(bar, ui.id().with("drag"), Sense::click_and_drag());
    if drag.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    ui.horizontal_centered(|ui| {
        ui.add_space(12.0);
        if let Some(icon) = icon {
            ui.add(egui::Image::new(icon).fit_to_exact_size(egui::vec2(18.0, 18.0)));
        }
        ui.add_space(-2.0);
        ui.label(RichText::new(title).size(10.0).color(egui::Color32::from_rgb(0xB8, 0xB8, 0xB8)));

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(8.0);
            let button = |ui: &mut egui::Ui, text: &str| {
                let response = ui.add_sized(
                    [30.0, 27.0],
                    egui::Button::new(RichText::new(text).size(15.0).color(TEXT)).frame(false),
                );
                if response.hovered() {
                    ui.painter().text(
                        response.rect.center(),
                        egui::Align2::CENTER_CENTER,
                        text,
                        egui::FontId::proportional(15.0),
                        ACCENT,
                    );
                }
                response
            };
            if button(ui, "×").clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            if button(ui, "—").clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        });
    });
}
