use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct LocalLibrary {
    pub(crate) macros: Vec<LocalMacro>,
    pub(crate) profiles: Vec<LocalProfile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct LocalMacro {
    pub(crate) name: String,
    pub(crate) default_delay_ms: u16,
    pub(crate) steps: Vec<MacroStep>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum MacroStep {
    Key(String),
    Delay(u16),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct LocalProfile {
    pub(crate) name: String,
    /// Registry id of the model this profile was captured from (None for
    /// profiles saved before model identity was recorded).
    #[serde(default)]
    pub(crate) model_id: Option<String>,
    pub(crate) effect_mode: u8,
    pub(crate) brightness: u8,
    pub(crate) polling_rate: String,
    pub(crate) latency: String,
    pub(crate) sleep_raw: u8,
    pub(crate) mac_mode: u8,
    pub(crate) colors: Vec<(u8, u32)>,
    pub(crate) raw_performance: Vec<u8>,
    pub(crate) raw_lighting: Vec<u8>,
    pub(crate) raw_layers: Vec<Vec<u8>>,
    pub(crate) raw_rgb: Vec<u8>,
}

fn library_path() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let root = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Library/Application Support"))
        .ok_or_else(|| "HOME is not set; cannot locate the local profile library.".to_string())?;

    #[cfg(target_os = "windows")]
    let root = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| {
            "APPDATA is not set; cannot locate the local profile library.".to_string()
        })?;

    #[cfg(target_os = "linux")]
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| {
            "No config directory is available for the local profile library.".to_string()
        })?;

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| {
            "No config directory is available for the local profile library.".to_string()
        })?;

    Ok(root.join("MCHOSE Control").join("library.json"))
}

impl LocalLibrary {
    pub(crate) fn load() -> Result<Self, String> {
        let path = library_path()?;
        Self::load_from_path(&path)
    }

    fn load_from_path(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(parsed) => Ok(parsed),
                Err(error) => {
                    if let Some(parsed) = Self::load_backup(path) {
                        return Ok(parsed);
                    }
                    Err(format!(
                        "Could not parse local library {}: {error}",
                        path.display()
                    ))
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(Self::load_backup(path).unwrap_or_default())
            }
            Err(error) => Err(format!(
                "Could not read local library {}: {error}",
                path.display()
            )),
        }
    }

    fn load_backup(path: &Path) -> Option<Self> {
        let backup = path.with_extension("json.bak");
        let bytes = fs::read(backup).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub(crate) fn save(&self) -> Result<(), String> {
        let path = library_path()?;
        self.save_to_path(&path)
    }

    fn save_to_path(&self, path: &Path) -> Result<(), String> {
        use std::io::Write;
        let parent = path
            .parent()
            .ok_or_else(|| "Local library path has no parent directory.".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create local library directory: {error}"))?;
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("Could not encode local library: {error}"))?;

        let tmp_path = path.with_extension("json.tmp");
        let backup_path = path.with_extension("json.bak");
        {
            let mut file = fs::File::create(&tmp_path).map_err(|error| {
                format!(
                    "Could not create temporary library {}: {error}",
                    tmp_path.display()
                )
            })?;
            file.write_all(&bytes).map_err(|error| {
                format!(
                    "Could not write temporary library {}: {error}",
                    tmp_path.display()
                )
            })?;
            file.sync_all().map_err(|error| {
                format!(
                    "Could not flush temporary library {}: {error}",
                    tmp_path.display()
                )
            })?;
        }
        if path.exists() {
            fs::copy(path, &backup_path).map_err(|error| {
                format!(
                    "Could not back up local library {} to {}: {error}",
                    path.display(),
                    backup_path.display()
                )
            })?;
        }
        // std::fs::rename replaces an existing destination on both Unix and
        // Windows, so no pre-rename delete (which would leave a window with
        // neither file present) is needed.
        fs::rename(&tmp_path, path)
            .map_err(|error| format!("Could not save local library {}: {error}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let id = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mchose-local-library-test-{}-{id}-{label}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create test dir");
            Self(path)
        }

        fn library_path(&self) -> PathBuf {
            self.0.join("library.json")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn library_with_macro(name: &str) -> LocalLibrary {
        LocalLibrary {
            macros: vec![LocalMacro {
                name: name.to_string(),
                default_delay_ms: 50,
                steps: vec![MacroStep::Key("B".to_string())],
            }],
            profiles: Vec::new(),
        }
    }

    fn write_library(path: &Path, library: &LocalLibrary) {
        fs::write(path, serde_json::to_vec_pretty(library).unwrap()).unwrap();
    }

    #[test]
    fn load_falls_back_to_backup_when_primary_is_missing() {
        let dir = TestDir::new("missing-primary");
        let path = dir.library_path();
        let backup = path.with_extension("json.bak");
        write_library(&backup, &library_with_macro("SavedBeforeRename"));

        let loaded = LocalLibrary::load_from_path(&path).unwrap();
        assert_eq!(loaded.macros.len(), 1);
        assert_eq!(loaded.macros[0].name, "SavedBeforeRename");
    }

    #[test]
    fn load_falls_back_to_backup_when_primary_is_corrupt() {
        let dir = TestDir::new("corrupt-primary");
        let path = dir.library_path();
        let backup = path.with_extension("json.bak");
        fs::write(&path, b"{not json").unwrap();
        write_library(&backup, &library_with_macro("BackupMacro"));

        let loaded = LocalLibrary::load_from_path(&path).unwrap();
        assert_eq!(loaded.macros[0].name, "BackupMacro");
    }

    #[test]
    fn load_returns_default_when_primary_and_backup_are_missing() {
        let dir = TestDir::new("all-missing");
        let loaded = LocalLibrary::load_from_path(&dir.library_path()).unwrap();
        assert!(loaded.macros.is_empty());
        assert!(loaded.profiles.is_empty());
    }

    #[test]
    fn load_keeps_model_id_optional_for_legacy_profiles() {
        let json = r#"{
            "macros": [],
            "profiles": [{
                "name": "Legacy",
                "effect_mode": 1,
                "brightness": 3,
                "polling_rate": "1000",
                "latency": "standard",
                "sleep_raw": 0,
                "mac_mode": 0,
                "colors": [],
                "raw_performance": [],
                "raw_lighting": [],
                "raw_layers": [],
                "raw_rgb": []
            }]
        }"#;
        let parsed: LocalLibrary = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.profiles.len(), 1);
        assert_eq!(parsed.profiles[0].model_id, None);
    }

    #[test]
    fn save_replaces_primary_and_keeps_previous_version_as_backup() {
        let dir = TestDir::new("save");
        let path = dir.library_path();
        let first = library_with_macro("First");
        let second = library_with_macro("Second");

        first.save_to_path(&path).unwrap();
        second.save_to_path(&path).unwrap();

        let primary = LocalLibrary::load_from_path(&path).unwrap();
        assert_eq!(primary.macros[0].name, "Second");
        let backup_path = path.with_extension("json.bak");
        let backup: LocalLibrary =
            serde_json::from_slice(&fs::read(&backup_path).unwrap()).unwrap();
        assert_eq!(backup.macros[0].name, "First");
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn save_propagates_backup_failure_without_replacing_primary() {
        let dir = TestDir::new("backup-failure");
        let path = dir.library_path();
        let original = library_with_macro("Original");
        write_library(&path, &original);

        // A directory at the backup path makes fs::copy fail deterministically.
        let backup_path = path.with_extension("json.bak");
        fs::create_dir(&backup_path).unwrap();

        let error = library_with_macro("Replacement")
            .save_to_path(&path)
            .expect_err("backup failure must abort the save");
        assert!(error.contains("Could not back up local library"));
        let loaded = LocalLibrary::load_from_path(&path).unwrap();
        assert_eq!(loaded.macros[0].name, "Original");
    }
}
