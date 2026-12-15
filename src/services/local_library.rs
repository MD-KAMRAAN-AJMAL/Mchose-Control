use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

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

    Ok(root.join("MCHOSE Control").join("library.json"))
}

impl LocalLibrary {
    pub(crate) fn load() -> Result<Self, String> {
        let path = library_path()?;
        match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
                format!("Could not parse local library {}: {error}", path.display())
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!(
                "Could not read local library {}: {error}",
                path.display()
            )),
        }
    }

    pub(crate) fn save(&self) -> Result<(), String> {
        let path = library_path()?;
        let parent = path
            .parent()
            .ok_or_else(|| "Local library path has no parent directory.".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create local library directory: {error}"))?;
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("Could not encode local library: {error}"))?;
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, bytes)
            .map_err(|error| format!("Could not save local library: {error}"))?;
        fs::rename(&temporary, &path)
            .map_err(|error| format!("Could not replace local library: {error}"))
    }
}
