//! The "Add FFlags" dialog: paste a JSON object or import it from a file.

use egui::{Context, FontId, Id, Modal, RichText, TextEdit};

use super::dialogs;
use super::style::ACCENT;
use crate::core::json_io::{JsonObject, parse_json_object};

const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;
const DIALOG_WIDTH: f32 = 480.0;
const EDITOR_HEIGHT: f32 = 280.0;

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
            // A fixed size: sizing the editor from the space left over would make the dialog (which
            // grows to fit its content) one step taller every frame.
            ui.set_width(DIALOG_WIDTH);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("ADD FFLAGS").size(16.0).color(ACCENT));
            });

            egui::ScrollArea::vertical().id_salt("add_flag_text").max_height(EDITOR_HEIGHT).auto_shrink([false, false]).show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.text)
                        .font(FontId::monospace(12.5))
                        .desired_width(f32::INFINITY)
                        .desired_rows(16)
                        .hint_text("Paste a JSON object here...\nExample:\n{\n  \"SomeFlag\": true,\n  \"SomeInt\": 120\n}"),
                );
            });

            let half = (DIALOG_WIDTH - ui.spacing().item_spacing.x) / 2.0;
            ui.horizontal(|ui| {
                if ui.add_sized([half, 34.0], egui::Button::new("ADD")).clicked() {
                    result = self.try_accept();
                }
                if ui.add_sized([half, 34.0], egui::Button::new("CANCEL")).clicked() {
                    result = DialogResult::Cancelled;
                }
            });
            if ui.add_sized([DIALOG_WIDTH, 35.0], egui::Button::new("IMPORT FROM FILE")).clicked() {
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
