//! The application data folder and the paths of its files.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const FILE_NAMES: [&str; 3] = ["ffs.json", "settings.json", "offsets.json"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths {
    pub directory: PathBuf,
    pub flags: PathBuf,
    pub settings: PathBuf,
    pub offsets: PathBuf,
}

/// Where per-user data lives when no override is given: `%LOCALAPPDATA%` on Windows, with
/// XDG / HOME fallbacks so the logic also works (and is testable) elsewhere.
fn default_root() -> PathBuf {
    let from_env = |key: &str| env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    from_env("LOCALAPPDATA")
        .or_else(|| from_env("XDG_DATA_HOME"))
        .or_else(|| from_env("HOME").map(|home| home.join(".local").join("share")))
        .unwrap_or_else(env::temp_dir)
}

/// Creates `<root>/SimpleInjector` and returns the file paths inside it. Data of the earlier
/// "EZ" version (`<root>/ez`) is copied over, but never over newer files.
pub fn prepare_storage(root_override: Option<&Path>) -> StoragePaths {
    let root = root_override.map(Path::to_path_buf).unwrap_or_else(default_root);
    let directory = root.join("SimpleInjector");
    let _ = fs::create_dir_all(&directory);

    let paths = StoragePaths {
        flags: directory.join("ffs.json"),
        settings: directory.join("settings.json"),
        offsets: directory.join("offsets.json"),
        directory,
    };

    let legacy = root.join("ez");
    for name in FILE_NAMES {
        let new_path = paths.directory.join(name);
        let old_path = legacy.join(name);
        if !new_path.exists() && old_path.exists() {
            let _ = fs::copy(&old_path, &new_path);
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_the_folder_and_paths() {
        let root = tempfile::tempdir().unwrap();
        let paths = prepare_storage(Some(root.path()));
        assert!(paths.directory.is_dir());
        assert_eq!(paths.flags, root.path().join("SimpleInjector").join("ffs.json"));
        assert_eq!(paths.settings.file_name().unwrap(), "settings.json");
        assert_eq!(paths.offsets.file_name().unwrap(), "offsets.json");
    }

    #[test]
    fn migrates_legacy_files_without_overwriting_newer_ones() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("ez");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("ffs.json"), "old flags").unwrap();
        fs::write(legacy.join("settings.json"), "old settings").unwrap();

        let current = root.path().join("SimpleInjector");
        fs::create_dir_all(&current).unwrap();
        fs::write(current.join("settings.json"), "new settings").unwrap();

        let paths = prepare_storage(Some(root.path()));
        assert_eq!(fs::read_to_string(&paths.flags).unwrap(), "old flags");
        assert_eq!(fs::read_to_string(&paths.settings).unwrap(), "new settings");
        assert!(!paths.offsets.exists());
    }
}
