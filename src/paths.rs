//! Where Framyne keeps its small JSON settings file, and loading/saving it.
//!
//! The file holds saved connections and history. It never holds passwords.

use crate::store::Store;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "framyne.json";
pub const APP_DIR: &str = "framyne";

/// Per-user configuration directory for the current OS.
/// - Linux: `$XDG_CONFIG_HOME/framyne`, else `$HOME/.config/framyne`
/// - macOS: `$HOME/Library/Application Support/Framyne`
/// - Windows: `%APPDATA%\Framyne`
pub fn config_dir() -> PathBuf {
    if cfg!(target_os = "windows") {
        let base = std::env::var("APPDATA")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".to_string());
        return Path::new(&base).join("Framyne");
    }
    if cfg!(target_os = "macos") {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        return Path::new(&home)
            .join("Library/Application Support")
            .join("Framyne");
    }
    match std::env::var("XDG_CONFIG_HOME") {
        Ok(x) if !x.is_empty() => Path::new(&x).join(APP_DIR),
        _ => {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            Path::new(&home).join(".config").join(APP_DIR)
        }
    }
}

/// Full path of the data file.
pub fn store_file() -> PathBuf {
    config_dir().join(FILE_NAME)
}

/// Reads and decodes the store from `path`. Missing or corrupt files yield a fresh store.
pub fn load_file(path: &Path) -> Store {
    match std::fs::read_to_string(path) {
        Ok(text) => Store::decode_or_new(&text),
        Err(_) => Store::new(),
    }
}

/// Writes the store to `path`, creating the parent directory. Returns false when writing fails.
pub fn save_file(path: &Path, s: &Store) -> bool {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, s.encode()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "framyne-paths-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn paths_save_and_load_the_store_in_a_temporary_directory() {
        let root = temp_dir("save");
        let file = root.join("nested/framyne.json");
        let mut s = Store::new();
        s.save_connection("Studio", "vnc://studio:5900", "studio:5900");
        s.record_history("Studio", "vnc://studio:5900", 42, true);
        assert!(save_file(&file, &s));
        assert!(file.exists());
        let back = load_file(&file);
        assert_eq!(back.connections.len(), 1);
        assert_eq!(back.connections[0].name, "Studio");
        assert_eq!(back.history.len(), 1);
        assert_eq!(back.history[0].at, 42);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn paths_load_file_returns_an_empty_store_for_missing_or_corrupt_files() {
        let root = temp_dir("corrupt");
        let missing = root.join("nope.json");
        assert!(load_file(&missing).connections.is_empty());
        let bad = root.join("bad.json");
        std::fs::write(&bad, "{ not json").unwrap();
        assert!(load_file(&bad).connections.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn paths_config_dir_names_the_platform_directory() {
        let dir = config_dir();
        let text = dir.to_string_lossy().to_string();
        if cfg!(target_os = "windows") {
            assert!(text.ends_with("Framyne") || text == "Framyne");
        } else if cfg!(target_os = "macos") {
            assert!(text.contains("Application Support") || text == "Framyne");
        } else {
            assert!(text.ends_with("/framyne") || text == "framyne");
        }
        assert!(store_file().ends_with(FILE_NAME));
    }
}
