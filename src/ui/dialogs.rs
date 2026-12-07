//! Native message boxes (the equivalent of QMessageBox).

use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

fn show(level: MessageLevel, title: &str, text: &str, buttons: MessageButtons) -> MessageDialogResult {
    MessageDialog::new().set_level(level).set_title(title).set_description(text).set_buttons(buttons).show()
}

pub fn warning(title: &str, text: &str) {
    show(MessageLevel::Warning, title, text, MessageButtons::Ok);
}

pub fn information(title: &str, text: &str) {
    show(MessageLevel::Info, title, text, MessageButtons::Ok);
}

/// A Yes / No warning; true when the user chose Yes.
pub fn confirm_warning(title: &str, text: &str) -> bool {
    matches!(show(MessageLevel::Warning, title, text, MessageButtons::YesNo), MessageDialogResult::Yes)
}
