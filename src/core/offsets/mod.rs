//! The offsets table: flag name -> offset of its value, relative to Roblox's main module.

pub mod cache;
pub mod header_parser;
pub mod lookup;
pub mod version;

use std::collections::HashMap;

pub use cache::{load_offsets_cache, save_offsets_cache};
pub use header_parser::parse_offsets_header;
pub use lookup::lookup_offset;
pub use version::{VersionMatch, compare_versions, parse_offsets_version, version_from_image_path};

/// Flag name -> offset of its value, relative to the base address of Roblox's main module.
pub type OffsetMap = HashMap<String, usize>;
