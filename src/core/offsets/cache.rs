use std::path::Path;

use serde_json::Value;

use super::OffsetMap;
use crate::core::json_io::{JsonObject, read_json_object, write_json_atomically};

const META_KEY: &str = "__meta";
const VERSION_KEY: &str = "version";

/// Loads the offsets cache: the table and the Roblox version it was generated for (empty when
/// unknown). A missing or malformed file gives an empty table.
pub fn load_offsets_cache(path: &Path) -> (OffsetMap, String) {
    let cached = read_json_object(path).unwrap_or_default();

    let version = cached
        .get(META_KEY)
        .and_then(|meta| meta.get(VERSION_KEY))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    let offsets = cached
        .iter()
        .filter(|(key, _)| key.as_str() != META_KEY)
        .filter_map(|(key, value)| {
            let parsed = usize::from_str_radix(value.as_str()?, 16).ok()?;
            (parsed != 0).then(|| (key.clone(), parsed))
        })
        .collect();
    (offsets, version)
}

pub fn save_offsets_cache(path: &Path, offsets: &OffsetMap, version: &str) -> Result<(), String> {
    let mut cache = JsonObject::new();
    for (name, offset) in offsets {
        cache.insert(name.clone(), Value::String(format!("{offset:x}")));
    }
    if !version.is_empty() {
        let mut meta = JsonObject::new();
        meta.insert(VERSION_KEY.to_string(), Value::String(version.to_string()));
        cache.insert(META_KEY.to_string(), Value::Object(meta));
    }
    write_json_atomically(path, &cache)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_offsets_and_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("offsets.json");
        let offsets: OffsetMap = [("A".to_string(), 0x1234), ("B".to_string(), 0xFF)].into();

        save_offsets_cache(&path, &offsets, "version-abc123").unwrap();
        let (loaded, version) = load_offsets_cache(&path);
        assert_eq!(loaded, offsets);
        assert_eq!(version, "version-abc123");
    }

    #[test]
    fn version_is_optional() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("offsets.json");
        let offsets: OffsetMap = [("A".to_string(), 1)].into();
        save_offsets_cache(&path, &offsets, "").unwrap();
        let (loaded, version) = load_offsets_cache(&path);
        assert_eq!(loaded, offsets);
        assert!(version.is_empty());
    }

    #[test]
    fn bad_entries_and_missing_files_are_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("offsets.json");
        std::fs::write(&path, r#"{"A": "10", "B": "zz", "C": 5, "D": "0", "__meta": {"version": "version-1"}}"#).unwrap();
        let (loaded, version) = load_offsets_cache(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded["A"], 0x10);
        assert_eq!(version, "version-1");

        let (empty, version) = load_offsets_cache(&dir.path().join("missing.json"));
        assert!(empty.is_empty() && version.is_empty());
    }
}
