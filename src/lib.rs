//! Simple Injector: stores Roblox FastFlags and writes them into the running client.
//!
//! * `core`      - pure logic (flags, offsets, applying, JSON I/O); no UI, unit-testable.
//! * `platform`  - the Roblox process (Windows APIs) and its monitor.
//! * `services`  - network access (the offsets table).
//! * `ui`        - the egui application.

pub mod core;
pub mod platform;
pub mod services;
pub mod ui;
