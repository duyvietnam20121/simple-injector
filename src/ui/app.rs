//! The main window: status, offsets, flag table, actions.
//!
//! The C++ version reacted to Qt signals; here the app polls its services once per frame
//! (`update`) and reacts to what they report. All timers are plain `Instant`s.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, Context, CornerRadius, Frame, Key, Layout, Margin, Modifiers, RichText, Sense,
    Stroke, TextureHandle, ViewportCommand,
};
use egui_extras::{Column, TableBuilder};

use super::add_flag_dialog::{AddFlagDialog, DialogResult};
use super::style::{self, BAD, DIM, GOOD, HINT, PENDING, TEXT, WARN};
use super::window_sizing::{Area, Size, centered_in, fit_to_screen};
use super::{dialogs, title_bar};
use crate::core::apply::{FlagStatus, apply_flags};
use crate::core::app_storage::{StoragePaths, prepare_storage};
use crate::core::flags::{EditOutcome, FlagStore, FlagTable, SortColumn};
use crate::core::json_io::{JsonObject, read_json_object, write_json_atomically};
use crate::core::offsets::{VersionMatch, compare_versions};
use crate::platform::{ProcessMonitor, ProcessState, ProcessStatus, RobloxProcess};
use crate::services::{OffsetsService, Outcome, Source};

const OFFSETS_URL: &str =
    "https://raw.githubusercontent.com/duyvietnam20121/fflags-offset/refs/heads/main/FFlags.hpp";
const MONITOR_INTERVAL: Duration = Duration::from_millis(1500);
const OFFSETS_REFRESH: Duration = Duration::from_secs(15 * 60); // refresh the offsets every 15 minutes
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(150);
const AUTO_APPLY_DELAY: Duration = Duration::from_millis(250);
const AUTO_APPLY_KEY: &str = "auto_apply";
const PREFERRED_SIZE: Size = Size { width: 620.0, height: 720.0 };
const MINIMUM_SIZE: Size = Size { width: 520.0, height: 480.0 };
const ICON_PNG: &[u8] = include_bytes!("../../resources/icons/app.png");

fn app_version() -> String {
    format!("{}.{}", env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"))
}

fn short_version(version: &str) -> &str {
    if version.is_empty() { "?" } else { version }
}

/// Something the table asked for while it was being drawn (applied after drawing).
enum TableAction {
    Click(String, Modifiers),
    StartEdit(String),
    Commit(String, String),
    CancelEdit,
    SortBy(SortColumn),
}

struct Editing {
    name: String,
    buffer: String,
    needs_focus: bool,
}

pub struct SimpleInjectorApp {
    paths: StoragePaths,
    flags: FlagStore,
    settings: JsonObject,
    table: FlagTable,
    offsets: OffsetsService,
    monitor: ProcessMonitor<RobloxProcess>,

    status_text: String,
    status_good: bool,

    search_text: String,
    active_query: String,
    search_changed_at: Option<Instant>,
    failed_only: bool,
    auto_apply: bool,
    pending_auto_apply: bool,
    auto_apply_at: Option<Instant>,
    last_monitor_check: Option<Instant>,

    sort_column: SortColumn,
    sort_ascending: bool,
    selection: BTreeSet<String>,
    anchor: Option<String>,
    editing: Option<Editing>,
    add_dialog: Option<AddFlagDialog>,

    icon: Option<TextureHandle>,
    sized: bool,
}

impl SimpleInjectorApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style::apply(&cc.egui_ctx);

        let icon = eframe::icon_data::from_png_bytes(ICON_PNG).ok().map(|data| {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [data.width as usize, data.height as usize],
                &data.rgba,
            );
            cc.egui_ctx.load_texture("app-icon", image, egui::TextureOptions::LINEAR)
        });

        let paths = prepare_storage(None);
        let mut flags = FlagStore::new(paths.flags.clone());
        flags.load();

        let mut settings = JsonObject::new();
        settings.insert(AUTO_APPLY_KEY.to_string(), false.into());
        if let Some(saved) = read_json_object(&paths.settings) {
            settings = saved;
        }
        let auto_apply = settings.get(AUTO_APPLY_KEY).and_then(|v| v.as_bool()).unwrap_or(false);

        let mut offsets = OffsetsService::new(OFFSETS_URL, paths.offsets.clone());
        offsets.load_cache();
        offsets.refresh();
        offsets.start_auto_refresh(OFFSETS_REFRESH);

        Self {
            paths,
            flags,
            settings,
            table: FlagTable::default(),
            offsets,
            monitor: ProcessMonitor::new(RobloxProcess::new()),
            status_text: "checking for Roblox...".to_string(),
            status_good: false,
            search_text: String::new(),
            active_query: String::new(),
            search_changed_at: None,
            failed_only: false,
            auto_apply,
            pending_auto_apply: false,
            auto_apply_at: None,
            last_monitor_check: None,
            sort_column: SortColumn::Name,
            sort_ascending: true,
            selection: BTreeSet::new(),
            anchor: None,
            editing: None,
            add_dialog: None,
            icon,
            sized: false,
        }
    }

    // ---- Small helpers ----------------------------------------------------------------

    fn set_status(&mut self, message: impl Into<String>, good: bool) {
        self.status_text = message.into();
        self.status_good = good;
    }

    fn version_match(&self) -> VersionMatch {
        if !self.monitor.is_connected() {
            return VersionMatch::Unknown;
        }
        compare_versions(self.offsets.version(), &self.monitor.status().version)
    }

    fn can_apply(&self) -> bool {
        self.monitor.is_connected() && !self.offsets.is_empty() && !self.flags.is_empty()
    }

    fn selected_names(&self) -> Vec<String> {
        self.selection.iter().cloned().collect()
    }

    fn save_flags(&mut self, success_message: impl Into<String>) -> bool {
        match self.flags.save() {
            Ok(()) => {
                self.set_status(success_message, true);
                true
            }
            Err(error) => {
                self.set_status(format!("Could not save flags: {error}"), false);
                false
            }
        }
    }

    fn save_settings(&mut self) {
        if let Err(error) = write_json_atomically(&self.paths.settings, &self.settings) {
            self.set_status(format!("Could not save settings: {error}"), false);
        }
    }

    // ---- User actions -----------------------------------------------------------------

    fn add_flags(&mut self, incoming: &JsonObject) {
        let result = self.flags.merge(incoming);
        if result.added == 0 {
            dialogs::warning("No valid flags", "Only string, number and boolean values are supported.");
            return;
        }
        self.table.prune(&self.flags);
        let message = if result.skipped > 0 {
            format!("Added/updated {} flags · skipped {} invalid entries", result.added, result.skipped)
        } else {
            format!("Added/updated {} flags", result.added)
        };
        self.save_flags(message);
    }

    fn remove_selected(&mut self) {
        let names = self.selected_names();
        if names.is_empty() {
            return;
        }
        let removed = self.flags.remove(&names);
        self.selection.clear();
        self.anchor = None;
        self.editing = None;
        self.table.prune(&self.flags);
        self.save_flags(format!("Removed {removed} flags"));
    }

    fn export_flags(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export flags")
            .set_file_name("fflags.json")
            .add_filter("JSON Files", &["json"])
            .save_file()
        else {
            return;
        };
        match write_json_atomically(&path, &self.flags.to_json()) {
            Ok(()) => self.set_status(format!("Exported {} flags", self.flags.len()), true),
            Err(error) => dialogs::warning("Export failed", &error),
        }
    }

    fn copy_selected(&self, ctx: &Context) {
        let subset = self.flags.subset(&self.selected_names());
        if subset.is_empty() {
            return;
        }
        if let Ok(text) = serde_json::to_string_pretty(&subset) {
            ctx.copy_text(text);
        }
    }

    fn apply_all(&mut self, interactive: bool) {
        if !self.monitor.is_connected() {
            self.set_status("Not connected to Roblox", false);
            return;
        }
        if self.offsets.is_empty() {
            self.set_status("No offsets available; Apply cancelled", false);
            return;
        }

        if self.version_match() == VersionMatch::Mismatch {
            let detail = format!(
                "Roblox is running {} but the offsets belong to {}.",
                short_version(&self.monitor.status().version),
                short_version(self.offsets.version())
            );
            if !interactive {
                // Do not write with offsets that are probably stale: wait for fresh ones and retry.
                self.pending_auto_apply = true;
                self.set_status(format!("Auto Apply postponed: {detail} Checking for newer offsets..."), false);
                self.offsets.refresh();
                return;
            }
            let proceed = dialogs::confirm_warning(
                "Offsets may be outdated",
                &format!("{detail}\n\nWriting to a wrong offset can destabilize Roblox. Continue anyway?"),
            );
            if !proceed {
                return;
            }
        }

        let image_base = self.monitor.status().image_base;
        let report = apply_flags(self.flags.entries(), self.offsets.offsets(), image_base, self.monitor.probe_mut());
        let all_applied = report.total() > 0 && report.failed() == 0;
        self.set_status(report.summary(), all_applied);
        self.table.set_apply_results(report.results);
    }

    // ---- Reactions to services --------------------------------------------------------

    fn on_process_status_changed(&mut self, status: &ProcessStatus) {
        if status.state != ProcessState::Connected {
            self.table.clear_apply_results(); // disconnected: "applied" no longer holds
        }
        match status.state {
            ProcessState::Connected => self.set_status(format!("Connected to Roblox · PID {}", status.pid), true),
            ProcessState::NotRunning => {
                self.pending_auto_apply = false;
                self.auto_apply_at = None;
                self.set_status("Waiting for RobloxPlayerBeta.exe", false);
            }
            ProcessState::AccessDenied => self.set_status(
                format!("Found Roblox but Windows denied access (error {})", status.error_code),
                false,
            ),
            ProcessState::NoModuleBase => {
                self.set_status("Opened Roblox but could not read the main module address", false)
            }
            ProcessState::Unsupported => {
                self.set_status("Writing process memory is supported on Windows only", false)
            }
        }
    }

    fn on_attached(&mut self) {
        self.table.clear_apply_results(); // a new process: the old apply results no longer hold
        // Roblox may have just updated: fetch the latest offsets if the versions differ.
        if self.version_match() == VersionMatch::Mismatch {
            self.offsets.refresh();
        }
        if self.auto_apply {
            // Give Roblox a moment to finish starting up before writing.
            self.auto_apply_at = Some(Instant::now() + AUTO_APPLY_DELAY);
        }
    }

    fn on_offsets_finished(&mut self, outcome: Outcome, detail: &str) {
        let connected = self.monitor.is_connected();
        let was_pending = std::mem::take(&mut self.pending_auto_apply);

        match outcome {
            Outcome::Updated => {
                if connected && self.version_match() == VersionMatch::Mismatch {
                    self.set_status(
                        "Offsets updated but they still do not match the Roblox version. \
                         Wait for the offsets source to catch up with the new Roblox build.",
                        false,
                    );
                } else if was_pending && connected {
                    self.apply_all(false); // the new offsets match: finish the postponed Auto Apply
                } else if connected {
                    self.set_status("Connected to Roblox · offsets updated", true);
                } else {
                    self.set_status("Offsets updated · waiting for Roblox", false);
                }
            }
            Outcome::NetworkError => {
                self.set_status(format!("Could not download offsets, using the cache ({detail})"), false)
            }
            Outcome::EmptyResult | Outcome::TooLarge => {
                self.set_status(format!("The offsets source is unusable: {detail}"), false)
            }
        }
    }

    /// Everything that happens "in the background" between two frames.
    fn poll_services(&mut self) {
        let now = Instant::now();

        if self.last_monitor_check.is_none_or(|last| now.duration_since(last) >= MONITOR_INTERVAL) {
            self.last_monitor_check = Some(now);
            let events = self.monitor.check_now();
            if events.status_changed {
                let status = self.monitor.status().clone();
                self.on_process_status_changed(&status);
            }
            if events.attached {
                self.on_attached();
            }
        }

        self.offsets.tick();
        if let Some((outcome, detail)) = self.offsets.poll() {
            self.on_offsets_finished(outcome, &detail);
        }

        if self.auto_apply_at.is_some_and(|due| now >= due) {
            self.auto_apply_at = None;
            if self.monitor.is_connected() {
                self.apply_all(false);
            }
        }

        if self.search_changed_at.is_some_and(|at| now.duration_since(at) >= SEARCH_DEBOUNCE) {
            self.search_changed_at = None;
            self.active_query = self.search_text.trim().to_string();
        }
    }

    // ---- Drawing ----------------------------------------------------------------------

    /// The window follows the screen (it is not fixed): shrink to fit small screens, centered.
    fn fit_window_once(&mut self, ctx: &Context) {
        if self.sized {
            return;
        }
        let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) else { return };
        self.sized = true;

        let screen = Size { width: monitor.x, height: monitor.y };
        let minimum = fit_to_screen(MINIMUM_SIZE, screen, 0.9);
        let initial = fit_to_screen(PREFERRED_SIZE, screen, 0.9);
        let (x, y) = centered_in(initial, Area { x: 0.0, y: 0.0, width: monitor.x, height: monitor.y });

        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(egui::vec2(minimum.width, minimum.height)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(initial.width, initial.height)));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x, y)));
    }

    fn offsets_line(&self) -> (String, bool) {
        let mut text = format!("Offsets: {} entries", self.offsets.offsets().len());
        if !self.offsets.version().is_empty() {
            text += &format!(" · {}", self.offsets.version());
        }
        let loaded = self.offsets.loaded_at();
        match self.offsets.source() {
            Source::Network => {
                let at = loaded.map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default();
                text += &format!(" · downloaded at {at}");
            }
            Source::Cache => {
                let at = loaded.map(|t| t.format("%m-%d %H:%M").to_string()).unwrap_or_default();
                text += &format!(" · CACHE on disk (saved {at})");
            }
            Source::None => text += " · no data yet",
        }
        if self.offsets.is_refreshing() {
            text += " · updating...";
        }

        let failed = !self.offsets.last_error().is_empty();
        if failed {
            text += &format!("\n⚠ The most recent download failed: {}", self.offsets.last_error());
            if self.offsets.source() == Source::Cache {
                text += " — using the cache; newer flags may be missing";
            }
        }
        (text, failed)
    }

    fn version_line(&self) -> (String, Color32) {
        let (verdict, color) = match self.version_match() {
            VersionMatch::Match => ("✓ match", GOOD),
            VersionMatch::Mismatch => ("⚠ MISMATCH - the offsets may be outdated", WARN),
            VersionMatch::Unknown => ("cannot compare yet", DIM),
        };
        let text = format!(
            "Roblox: {}  ·  Offsets: {}  ·  {verdict}",
            short_version(&self.monitor.status().version),
            short_version(self.offsets.version())
        );
        (text, color)
    }

    fn draw_header_area(&mut self, ui: &mut egui::Ui, shown: usize) {
        ui.label(RichText::new(format!("Status: {}", self.status_text)).size(11.0).color(style::status_color(self.status_good)));

        let (version, version_color) = self.version_line();
        ui.label(RichText::new(version).size(10.0).color(version_color));

        let (offsets_text, offsets_failed) = self.offsets_line();
        ui.horizontal_top(|ui| {
            let button_width = 92.0;
            let label_width = (ui.available_width() - button_width - ui.spacing().item_spacing.x).max(50.0);
            ui.allocate_ui_with_layout(
                egui::vec2(label_width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.add(egui::Label::new(
                        RichText::new(offsets_text).size(10.0).color(if offsets_failed { WARN } else { DIM }),
                    ).wrap());
                },
            );
            let refresh = ui.add_enabled(
                !self.offsets.is_refreshing(),
                egui::Button::new(RichText::new("↻ Refresh").size(11.0)).min_size(egui::vec2(button_width, 26.0)),
            );
            if refresh.on_hover_text("Download the offsets table again now").clicked() {
                self.offsets.refresh();
            }
        });

        let failed = self.table.failed_count(&self.flags);
        let mut count = format!("Saved flags: {}  ·  Showing: {}", self.flags.len(), shown);
        if failed > 0 {
            count += &format!("  ·  Failed: {failed}");
        }
        ui.label(RichText::new(count).size(10.0).color(DIM));

        let width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0;
        ui.horizontal(|ui| {
            if ui.add_sized([width, 34.0], egui::Button::new("Add FFlag")).clicked() {
                self.add_dialog = Some(AddFlagDialog::default());
            }
            if ui.add_sized([width, 34.0], egui::Button::new("Remove selected")).clicked() {
                self.remove_selected();
            }
            if ui.add_sized([width, 34.0], egui::Button::new("Export")).clicked() {
                self.export_flags();
            }
        });

        ui.horizontal(|ui| {
            let checkbox_width = 150.0;
            let search = ui.add_sized(
                [(ui.available_width() - checkbox_width - ui.spacing().item_spacing.x).max(80.0), 30.0],
                egui::TextEdit::singleline(&mut self.search_text)
                    .hint_text("Search by name, value or status...")
                    .margin(egui::vec2(7.0, 7.0)),
            );
            if search.changed() {
                self.search_changed_at = Some(Instant::now());
            }
            if !self.search_text.is_empty() && ui.small_button("✕").on_hover_text("Clear").clicked() {
                self.search_text.clear();
                self.search_changed_at = Some(Instant::now());
            }
            ui.checkbox(&mut self.failed_only, RichText::new("Only show failed flags").size(11.0));
        });
    }

    fn draw_table(&mut self, ui: &mut egui::Ui, rows: &[String]) -> Vec<TableAction> {
        let mut actions = Vec::new();
        let mut editing = self.editing.take();

        let header_label = |ui: &mut egui::Ui, text: &str, column: SortColumn, app: &Self, actions: &mut Vec<TableAction>| {
            let arrow = if app.sort_column == column {
                if app.sort_ascending { " ▲" } else { " ▼" }
            } else {
                ""
            };
            let response = ui.add(
                egui::Label::new(RichText::new(format!("{text}{arrow}")).size(10.5).color(TEXT).strong())
                    .sense(Sense::click()),
            );
            if response.clicked() {
                actions.push(TableAction::SortBy(column));
            }
        };

        let modifiers = ui.input(|i| i.modifiers);
        TableBuilder::new(ui)
            .sense(Sense::click())
            .resizable(true)
            .striped(true)
            .auto_shrink([false, false])
            .max_scroll_height(f32::INFINITY)
            .column(Column::remainder().at_least(120.0).clip(true))
            .column(Column::initial(110.0).at_least(60.0).clip(true))
            .column(Column::initial(190.0).at_least(90.0).clip(true))
            .header(26.0, |mut header| {
                header.col(|ui| header_label(ui, "NAME", SortColumn::Name, self, &mut actions));
                header.col(|ui| header_label(ui, "VALUE", SortColumn::Value, self, &mut actions));
                header.col(|ui| header_label(ui, "STATUS", SortColumn::Status, self, &mut actions));
            })
            .body(|body| {
                body.rows(28.0, rows.len(), |mut row| {
                    let name = &rows[row.index()];
                    let value = self.flags.value(name).unwrap_or_default();
                    let status = self.table.status_of(name);
                    row.set_selected(self.selection.contains(name));

                    row.col(|ui| {
                        ui.add(egui::Label::new(name.as_str()).truncate());
                    });

                    let (_, value_response) = row.col(|ui| match editing.as_mut().filter(|e| &e.name == name) {
                        Some(edit) => {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut edit.buffer)
                                    .desired_width(f32::INFINITY)
                                    .margin(egui::vec2(4.0, 2.0)),
                            );
                            if std::mem::take(&mut edit.needs_focus) {
                                field.request_focus();
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                actions.push(TableAction::CancelEdit);
                            } else if field.lost_focus() {
                                actions.push(TableAction::Commit(edit.name.clone(), edit.buffer.clone()));
                            }
                        }
                        None => {
                            ui.add(egui::Label::new(value).truncate())
                                .on_hover_text("Double-click or press F2 to edit the value");
                        }
                    });

                    let (_, status_response) = row.col(|ui| {
                        let color = match status {
                            FlagStatus::Applied => GOOD,
                            FlagStatus::Pending => PENDING,
                            _ => BAD,
                        };
                        ui.add(egui::Label::new(RichText::new(FlagTable::status_text(status)).color(color)).truncate());
                    });
                    if let Some(result) = self.table.result_of(name).filter(|r| !r.detail.is_empty()) {
                        status_response.on_hover_text(&result.detail);
                    }

                    if value_response.double_clicked() {
                        actions.push(TableAction::StartEdit(name.clone()));
                    } else if row.response().clicked() && editing.is_none() {
                        actions.push(TableAction::Click(name.clone(), modifiers));
                    }
                });
            });

        self.editing = editing;
        actions
    }

    fn handle_click(&mut self, name: String, modifiers: Modifiers, rows: &[String]) {
        if modifiers.shift {
            if let Some(anchor) = self.anchor.clone() {
                let position = |n: &str| rows.iter().position(|r| r == n);
                if let (Some(a), Some(b)) = (position(&anchor), position(&name)) {
                    let (from, to) = (a.min(b), a.max(b));
                    if !modifiers.command {
                        self.selection.clear();
                    }
                    self.selection.extend(rows[from..=to].iter().cloned());
                    return;
                }
            }
        }
        if modifiers.command {
            if !self.selection.remove(&name) {
                self.selection.insert(name.clone());
            }
        } else {
            self.selection.clear();
            self.selection.insert(name.clone());
        }
        self.anchor = Some(name);
    }

    fn apply_table_actions(&mut self, actions: Vec<TableAction>, rows: &[String]) {
        for action in actions {
            match action {
                TableAction::Click(name, modifiers) => self.handle_click(name, modifiers, rows),
                TableAction::StartEdit(name) => {
                    self.selection = BTreeSet::from([name.clone()]);
                    self.anchor = Some(name.clone());
                    let buffer = self.flags.value(&name).unwrap_or_default().to_string();
                    self.editing = Some(Editing { name, buffer, needs_focus: true });
                }
                TableAction::CancelEdit => self.editing = None,
                TableAction::Commit(name, text) => {
                    self.editing = None;
                    let text = text.trim().to_string();
                    if self.table.edit_value(&mut self.flags, &name, &text) == EditOutcome::Changed {
                        self.save_flags(format!("Edited {name} = {text}"));
                    }
                }
                TableAction::SortBy(column) => {
                    if self.sort_column == column {
                        self.sort_ascending = !self.sort_ascending;
                    } else {
                        self.sort_column = column;
                        self.sort_ascending = true;
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context, rows: &[String]) {
        if self.editing.is_some() || ctx.wants_keyboard_input() || self.add_dialog.is_some() {
            return;
        }
        let (copy, delete, edit) = ctx.input(|i| {
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                i.key_pressed(Key::Delete),
                i.key_pressed(Key::F2),
            )
        });
        if copy {
            self.copy_selected(ctx);
        }
        if delete {
            self.remove_selected();
        }
        if edit {
            if let Some(name) = rows.iter().find(|name| self.selection.contains(*name)) {
                let buffer = self.flags.value(name).unwrap_or_default().to_string();
                self.editing = Some(Editing { name: name.clone(), buffer, needs_focus: true });
            }
        }
    }

    fn draw_bottom(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        ui.add_space(4.0);
        ui.label(
            RichText::new("Double-click (or press F2) in the VALUE column to edit · Delete removes the selection")
                .size(10.0)
                .color(HINT),
        );
        ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
            // Size grip: dragging it resizes the frameless window.
            let (grip_rect, grip) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::drag());
            let grip_color = if grip.hovered() { style::ACCENT } else { HINT };
            for step in 1..=3 {
                let offset = step as f32 * 4.0;
                ui.painter().line_segment(
                    [grip_rect.right_bottom() - egui::vec2(offset, 0.0), grip_rect.right_bottom() - egui::vec2(0.0, offset)],
                    Stroke::new(1.0_f32, grip_color),
                );
            }
            if grip.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeSouthEast);
            }
            if grip.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(egui::viewport::ResizeDirection::SouthEast));
            }

            ui.vertical(|ui| {
                ui.with_layout(Layout::top_down(Align::Max), |ui| {
                    let before = self.auto_apply;
                    ui.checkbox(&mut self.auto_apply, RichText::new("Auto Apply when Roblox starts").size(11.0));
                    if before != self.auto_apply {
                        self.settings.insert(AUTO_APPLY_KEY.to_string(), self.auto_apply.into());
                        self.save_settings();
                    }

                    let apply = egui::Button::new(RichText::new("Apply All").size(12.5).strong().color(Color32::WHITE))
                        .fill(Color32::from_rgb(0x86, 0x2A, 0x30))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE0, 0x70, 0x70)))
                        .corner_radius(CornerRadius::same(5));
                    if ui.add_enabled_ui(self.can_apply(), |ui| ui.add_sized([150.0, 34.0], apply)).inner.clicked() {
                        self.apply_all(true);
                    }
                });
            });
        });
    }
}

impl eframe::App for SimpleInjectorApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0] // transparent: the rounded window is painted by `update`
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.fit_window_once(ctx);
        self.poll_services();

        // Rounded, bordered window background (the OS window is transparent and undecorated).
        let window_rect = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::background()).rect(
            window_rect.shrink(0.5),
            CornerRadius::same(style::WINDOW_RADIUS),
            style::BACKGROUND,
            Stroke::new(1.0_f32, style::BORDER),
            egui::StrokeKind::Inside,
        );

        let rows = self.table.rows(&self.flags, &self.active_query, self.failed_only, self.sort_column, self.sort_ascending);
        let version = app_version();

        egui::TopBottomPanel::top("title_bar")
            .exact_height(title_bar::HEIGHT)
            .frame(Frame::NONE.inner_margin(Margin { left: 1, right: 1, top: 1, bottom: 0 }))
            .show(ctx, |ui| title_bar::show(ui, self.icon.as_ref(), &format!("SIMPLE INJECTOR  ·  v{version}")));

        egui::TopBottomPanel::bottom("bottom")
            .frame(Frame::NONE.inner_margin(Margin { left: 20, right: 12, top: 0, bottom: 12 }))
            .show(ctx, |ui| self.draw_bottom(ui, ctx));

        let mut actions = Vec::new();
        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin { left: 20, right: 20, top: 8, bottom: 0 }))
            .show(ctx, |ui| {
                self.draw_header_area(ui, rows.len());
                actions = self.draw_table(ui, &rows);
            });

        self.apply_table_actions(actions, &rows);
        self.handle_shortcuts(ctx, &rows);

        if let Some(dialog) = self.add_dialog.as_mut() {
            match dialog.show(ctx) {
                DialogResult::Open => {}
                DialogResult::Cancelled => self.add_dialog = None,
                DialogResult::Accepted(object) => {
                    self.add_dialog = None;
                    self.add_flags(&object);
                }
            }
        }

        // Keep the timers (monitor, auto refresh, debounce, downloads) ticking while idle.
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.flags.save();
        self.save_settings();
        crate::platform::ProcessProbe::detach(self.monitor.probe_mut());
    }
}

/// Opens the window and runs the application until it is closed.
pub fn run() -> eframe::Result<()> {
    let icon = eframe::icon_data::from_png_bytes(ICON_PNG).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("Simple Injector v{}", app_version()))
        .with_inner_size([PREFERRED_SIZE.width, PREFERRED_SIZE.height])
        .with_min_inner_size([MINIMUM_SIZE.width, MINIMUM_SIZE.height])
        .with_decorations(false)
        .with_transparent(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("Simple Injector", options, Box::new(|cc| Ok(Box::new(SimpleInjectorApp::new(cc)))))
}
