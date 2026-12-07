# Simple Injector v1.1 — Rust 2024 / egui

A Rust (edition 2024) desktop app for Windows that keeps a list of Roblox FastFlags and writes
their boolean / 32-bit integer values into the running `RobloxPlayerBeta.exe`, then tells you
which flags were applied and which were not. (Ported from the C++20 / Qt 6 version; features and
behavior are unchanged, the GUI now uses [egui](https://github.com/emilk/egui).)

## Features

- Add flags from pasted JSON or from a `.json` file (the app reports how many entries were skipped).
- A sortable, filterable table: sort by any column header, filter by name / value / status,
  **edit values in place** (double-click or `F2`), delete with `Delete`, copy with `Ctrl+C`
  (multi-select with `Ctrl` / `Shift`), export to a file.
- **Per-flag STATUS column**: `— Pending` (not applied yet, or the value was edited since),
  `✓ Applied`, `✗ Failed` (hover for the reason). "Only show failed flags" filter; sorting by
  STATUS puts failures first. Editing a flag resets its status; losing the Roblox connection or
  attaching to a new process clears all statuses.
- **Read-back verification**: after every write the value is read back with `ReadProcessMemory`.
  A flag counts as applied only if the read-back matches.
- **Version check**: the running Roblox version (`version-<hex>`, from the executable's path) is
  compared with the version the offsets table was generated for. On a mismatch the app warns, asks
  before a manual Apply, and postpones Auto Apply until newer offsets are downloaded.
- **Offsets provenance**: entry count, version, network vs. cache, persistent download errors.
  A **Refresh** button, a refresh every 15 minutes, and one right after attaching when versions differ.
- Cheap Roblox detection and Auto Apply exactly once per newly attached process.
- Flags and settings are saved atomically (temp file + rename).
- The window follows the screen size (never overflows small or scaled displays) and is resized
  with the grip in the bottom-right corner.

## Build

Requires Rust 1.85+ (edition 2024). On Windows:

```
cargo build --release
```

The binary is `target/release/SimpleInjector.exe` (icon and version info are embedded by `build.rs`).
Other systems can build and run the tests, but writing process memory is Windows-only.

## Source layout

```
src/
  main.rs
  lib.rs
  core/                  Logic with no UI / Windows dependency; unit-tested
    json_io.rs             parse / read / write JSON atomically
    app_storage.rs         data folder (%LOCALAPPDATA%\SimpleInjector) + legacy "ez" migration
    flags/                 name (prefix handling), value (parsing), store, table (view-model)
    offsets/               lookup, header_parser, cache, version
    apply/                 memory (ProcessMemory trait), status, applier
  platform/              The Roblox process (windows-sys)
    probe.rs               ProcessProbe trait + ProcessStatus (tests use a fake probe)
    roblox_process.rs      finds / opens the process, reads and writes memory
    monitor.rs             polls a probe and reports status changes
  services/
    offsets_service.rs     downloads (manual / periodic, worker thread) + cache + version
  ui/                    egui: app (main window), add_flag_dialog, title_bar, style, dialogs, window_sizing
resources/               icon (app.ico, app.png)
```

Dependency rule: `ui` → `services` / `platform` / `core`; `core` knows nothing about the UI or
Windows. Process memory goes through the `ProcessMemory` trait and the process through
`ProcessProbe`, so the tests use fakes. `OffsetsService` is tested against a local TCP server.

## Tests

```
cargo test --lib
```

None of the tests needs Roblox or Windows.
