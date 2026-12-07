//! JSON files: tolerant reads, atomic writes.

use std::fs;
use std::io::Write;
use std::path::Path;

use serde_json::{Map, Value};

pub type JsonObject = Map<String, Value>;

/// Parses `text` as a JSON object. The error is a short English message for the user.
pub fn parse_json_object(text: &str) -> Result<JsonObject, String> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err("The JSON root must be an object: { \"FlagName\": value }".to_string()),
        Err(error) => Err(format!("JSON error at line {}, column {}: {}", error.line(), error.column(), error)),
    }
}

/// Reads a JSON object from `path`; any problem (missing, unreadable, malformed) gives `None`.
pub fn read_json_object(path: &Path) -> Option<JsonObject> {
    let bytes = fs::read(path).ok()?;
    match serde_json::from_slice::<Value>(&bytes).ok()? {
        Value::Object(object) => Some(object),
        _ => None,
    }
}

/// Writes the object (indented) to a temporary sibling file and renames it over `path`, so a
/// crash never leaves a half-written file behind.
pub fn write_json_atomically(path: &Path, object: &JsonObject) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(object).map_err(|e| e.to_string())?;
    bytes.push(b'\n');

    let mut temp_name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    temp_name.push(".tmp");
    let temp_path = path.with_file_name(temp_name);

    let write = || -> std::io::Result<()> {
        let mut file = fs::File::create(&temp_path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, path)
    };
    write().map_err(|error| {
        let _ = fs::remove_file(&temp_path);
        error.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_objects_and_rejects_everything_else() {
        assert_eq!(parse_json_object(r#"{"A": 1}"#).unwrap().len(), 1);
        assert!(parse_json_object("[1,2]").unwrap_err().contains("root must be an object"));
        assert!(parse_json_object("{oops").unwrap_err().starts_with("JSON error"));
    }

    #[test]
    fn round_trips_atomically_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        let mut object = JsonObject::new();
        object.insert("Flag".into(), Value::String("true".into()));

        write_json_atomically(&path, &object).unwrap();
        assert_eq!(read_json_object(&path).unwrap(), object);

        object.insert("Other".into(), Value::Bool(false));
        write_json_atomically(&path, &object).unwrap();
        assert_eq!(read_json_object(&path).unwrap().len(), 2);
        assert!(!dir.path().join("data.json.tmp").exists());
    }

    #[test]
    fn read_falls_back_to_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_json_object(&dir.path().join("missing.json")).is_none());
        let bad = dir.path().join("bad.json");
        fs::write(&bad, "not json").unwrap();
        assert!(read_json_object(&bad).is_none());
        fs::write(&bad, "[1]").unwrap();
        assert!(read_json_object(&bad).is_none());
    }

    #[test]
    fn write_failure_reports_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("no_such_dir").join("x.json");
        assert!(write_json_atomically(&path, &JsonObject::new()).is_err());
    }
}
