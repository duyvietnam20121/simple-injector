//! The egui application: main window, dialogs and styling.

pub mod add_flag_dialog;
pub mod app;
pub mod dialogs;
pub mod style;
pub mod title_bar;
pub mod window_sizing;

pub use app::{SimpleInjectorApp, run};
