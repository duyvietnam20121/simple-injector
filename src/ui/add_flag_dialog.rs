//! The "Add FFlags" dialog: paste a JSON object or import it from a file.

use egui::{Align, Context, FontId, Id, Layout, Modal, RichText, TextEdit, Vec2};

use super::dialogs;
use super::style::ACCENT;
use crate::core::json_io::{JsonObject, parse_json_object};

const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Default)]
pub struct AddFlagDialog {
    text: String,
}

pub enum DialogResult {
    /// Still open.
    Open,
    Cancelled,
    /// The parsed, non-empty JSON object to merge.
    Accepted(JsonObject),
}

impl AddFlagDialog {
    pub fn show(&mut self, ctx: &Context) -> DialogResult {
        let mut result = DialogResult::Open;

        let modal = Modal::new(Id::new("add_flag_dialog")).show(ctx, |ui| {
            ui.set_min_size(Vec2::new(480.0, 400.0));
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("ADD FFLAGS").size(16.0).color(ACCENT));
            });

            let editor_height = (ui.available_height() - 34.0 - 35.0 - 30.0).max(120.0);
            ui.add_sized(
                [ui.available_width(), editor_height],
                TextEdit::multiline(&mut self.text)
                    .font(FontId::monospace(12.5))
                    .hint_text("Paste a JSON object here...\nExample:\n{\n  \"SomeFlag\": true,\n  \"SomeInt\": 120\n}"),
            );

            let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.add_sized([half, 34.0], egui::Button::new("ADD")).clicked() {
                    result = self.try_accept();
                }
                if ui.add_sized([half, 34.0], egui::Button::new("CANCEL")).clicked() {
                    result = DialogResult::Cancelled;
                }
            });
            if ui.add_sized([ui.available_width(), 35.0], egui::Button::new("IMPORT FROM FILE")).clicked() {
                self.import_from_file();
            }
        });

        if modal.should_close() && matches!(result, DialogResult::Open) {
            result = DialogResult::Cancelled; // Escape or a click outside
        }
        result
    }

    /// Parses the text; problems are shown in a message box and the dialog stays open so the
    /// text is not lost.
    fn try_accept(&self) -> DialogResult {
        match parse_json_object(&self.text) {
            Err(error) => {
                dialogs::warning("Invalid JSON", &error);
                DialogResult::Open
            }
            Ok(object) if object.is_empty() => {
                dialogs::information("No flags", "The JSON object is empty.");
                DialogResult::Open
            }
            Ok(object) => DialogResult::Accepted(object),
        }
    }

    fn import_from_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a JSON file")
            .add_filter("JSON Files", &["json"])
            .pick_file()
        else {
            return;
        };

        if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_IMPORT_BYTES) {
            dialogs::warning("Import failed", "The file is too large (5 MB limit).");
            return;
        }
        match std::fs::read(&path) {
            Ok(bytes) => self.text = String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) => dialogs::warning("Import failed", &error.to_string()),
        }
    }
}
