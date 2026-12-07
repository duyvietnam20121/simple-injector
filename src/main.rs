// A GUI program: no console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    simple_injector::ui::run()
}
