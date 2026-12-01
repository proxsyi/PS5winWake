//! Windows-only I/O wrapper around `wake_config`'s pure parse/serialize
//! logic: resolves the on-disk path under `%APPDATA%\PS5Wake\` and
//! loads/saves the one-time-learned target there.

use std::path::PathBuf;

use crate::wake_config::{
    SavedTarget, SavedTargetParseError, parse_saved_target, serialize_saved_target,
};

/// Errors loading or saving the on-disk saved target.
#[derive(Debug)]
pub enum WakeConfigIoError {
    NoAppDataEnv,
    Io(std::io::Error),
    Parse(SavedTargetParseError),
}

impl std::fmt::Display for WakeConfigIoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAppDataEnv => write!(f, "APPDATA environment variable is not set"),
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Parse(error) => write!(f, "parse error: {error}"),
        }
    }
}

impl std::error::Error for WakeConfigIoError {}

/// The default on-disk location: `%APPDATA%\PS5Wake\target.cfg`.
pub fn default_config_path() -> Result<PathBuf, WakeConfigIoError> {
    let app_data = std::env::var("APPDATA").map_err(|_| WakeConfigIoError::NoAppDataEnv)?;
    Ok(PathBuf::from(app_data).join("PS5Wake").join("target.cfg"))
}

/// Loads the saved target from `default_config_path()`, returning `None`
/// if no file exists yet (first run, nothing learned).
pub fn load_saved_target() -> Result<Option<SavedTarget>, WakeConfigIoError> {
    let path = default_config_path()?;
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(WakeConfigIoError::Io)?;
    let target = parse_saved_target(&text).map_err(WakeConfigIoError::Parse)?;
    Ok(Some(target))
}

/// Saves the target to `default_config_path()`, creating the directory
/// if needed and overwriting any previous save.
pub fn save_target(target: &SavedTarget) -> Result<PathBuf, WakeConfigIoError> {
    let path = default_config_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(WakeConfigIoError::Io)?;
    }
    std::fs::write(&path, serialize_saved_target(target)).map_err(WakeConfigIoError::Io)?;
    Ok(path)
}
