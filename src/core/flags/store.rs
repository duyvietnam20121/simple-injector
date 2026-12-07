//! The user's saved flags: name -> value text, persisted as JSON.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

use super::{clean_prefix, json_value_to_string};
use crate::core::json_io::{JsonObject, read_json_object, write_json_atomically};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MergeResult {
    pub added: usize,
    pub skipped: usize,
}

#[derive(Debug, Default)]
pub struct FlagStore {
    path: PathBuf,
    /// Sorted by name, so the table has a stable order.
    entries: BTreeMap<String, String>,
}

impl FlagStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path, entries: BTreeMap::new() }
    }

    /// Loads the file; a missing or malformed file gives an empty store. Values that are not
    /// string / number / bool are dropped.
    pub fn load(&mut self) {
        self.entries.clear();
        if let Some(object) = read_json_object(&self.path) {
            for (name, value) in object {
                if let Some(text) = json_value_to_string(&value) {
                    self.entries.insert(name, text);
                }
            }
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let object: JsonObject = self
            .entries
            .iter()
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect();
        write_json_atomically(&self.path, &object)
    }

    pub fn entries(&self) -> &BTreeMap<String, String> {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.entries.get(name).map(String::as_str)
    }

    /// Adds or updates flags (names lose their type prefix). Entries with an unsupported value
    /// type or an empty name are skipped.
    pub fn merge(&mut self, incoming: &JsonObject) -> MergeResult {
        let mut result = MergeResult::default();
        for (key, value) in incoming {
            let name = clean_prefix(key);
            match json_value_to_string(value) {
                Some(text) if !name.is_empty() => {
                    self.entries.insert(name, text);
                    result.added += 1;
                }
                _ => result.skipped += 1,
            }
        }
        result
    }

    /// Changes the value of an existing flag; false when the flag does not exist.
    pub fn set_value(&mut self, name: &str, value: &str) -> bool {
        match self.entries.get_mut(name) {
            Some(slot) => {
                *slot = value.to_string();
                true
            }
            None => false,
        }
    }

    pub fn remove<S: AsRef<str>>(&mut self, names: &[S]) -> usize {
        names.iter().filter(|name| self.entries.remove(name.as_ref()).is_some()).count()
    }

    /// The flags with the given names, as a JSON object (for copy / export).
    pub fn subset<S: AsRef<str>>(&self, names: &[S]) -> JsonObject {
        names
            .iter()
            .filter_map(|name| {
                let name = name.as_ref();
                self.entries.get(name).map(|value| (name.to_string(), Value::String(value.clone())))
            })
            .collect()
    }

    /// All flags as a JSON object (for export).
    pub fn to_json(&self) -> JsonObject {
        self.entries
            .iter()
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn object(value: Value) -> JsonObject {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn merge_cleans_prefixes_and_counts_skips() {
        let mut store = FlagStore::default();
        let result = store.merge(&object(json!({
            "FFlagA": true,
            "DFIntB": 120,
            "C": "text",
            "Bad": null,
            "AlsoBad": [1],
            "FFlag": 1
        })));
        assert_eq!(result, MergeResult { added: 3, skipped: 3 });
        assert_eq!(store.value("A"), Some("true"));
        assert_eq!(store.value("B"), Some("120"));
        assert_eq!(store.value("C"), Some("text"));
        assert_eq!(store.len(), 3);
    }

    #[test]
    fn merge_updates_existing_values() {
        let mut store = FlagStore::default();
        store.merge(&object(json!({"A": 1})));
        store.merge(&object(json!({"A": 2})));
        assert_eq!(store.value("A"), Some("2"));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn set_value_only_touches_existing_flags() {
        let mut store = FlagStore::default();
        store.merge(&object(json!({"A": 1})));
        assert!(store.set_value("A", "5"));
        assert!(!store.set_value("Nope", "5"));
        assert_eq!(store.value("A"), Some("5"));
    }

    #[test]
    fn remove_and_subset() {
        let mut store = FlagStore::default();
        store.merge(&object(json!({"A": 1, "B": 2, "C": 3})));
        let subset = store.subset(&["A", "C", "Missing"]);
        assert_eq!(subset.len(), 2);
        assert_eq!(store.remove(&["A", "Missing"]), 1);
        assert_eq!(store.len(), 2);
        assert!(store.value("A").is_none());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ffs.json");
        let mut store = FlagStore::new(path.clone());
        store.merge(&object(json!({"A": 1, "B": true})));
        store.save().unwrap();

        let mut loaded = FlagStore::new(path);
        loaded.load();
        assert_eq!(loaded.entries(), store.entries());
    }

    #[test]
    fn load_normalises_hand_edited_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ffs.json");
        std::fs::write(&path, r#"{"A": 1, "B": true, "C": null, "D": "x"}"#).unwrap();
        let mut store = FlagStore::new(path);
        store.load();
        assert_eq!(store.len(), 3);
        assert_eq!(store.value("A"), Some("1"));
        assert_eq!(store.value("B"), Some("true"));
    }

    #[test]
    fn load_of_missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = FlagStore::new(dir.path().join("none.json"));
        store.load();
        assert!(store.is_empty());
    }
}
