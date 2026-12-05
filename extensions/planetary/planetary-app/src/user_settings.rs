//! The settings file (`planetary_flight.ron`) written by the F1 menu and read at start.
//!
//! Plain std types only (no engine types), so the file format stays independent of the engine.
//! Every field is optional: `None` means "not set, use the default or the command line".

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// File the flight example reads and the menu writes, in the current directory.
pub const USER_SETTINGS_FILE: &str = "planetary_flight.ron";

/// Saved settings. Runtime fields are editable from the menu; the startup fields are hand-edit
/// only (they need a restart, so the menu lists them read-only).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserSettings {
    pub clouds: Option<bool>,
    /// `low`, `medium` or `high`.
    pub cloud_quality: Option<String>,
    pub atmosphere: Option<bool>,
    pub haze: Option<bool>,
    pub post: Option<bool>,
    pub auto_exposure: Option<bool>,
    pub sun_streaks: Option<bool>,
    pub orbit_detail: Option<bool>,
    pub rt_casters: Option<bool>,
    pub exposure_ev: Option<f32>,
    pub sun_glare: Option<f32>,
    pub sun_size: Option<f32>,
    /// Same tokens as `--sun`.
    pub sun: Option<String>,
    pub lookahead_s: Option<f64>,
    /// Same comma-joined token as `--rt`, for example `shadows,ao,denoise`.
    pub rt: Option<String>,
    // Startup-only values (hand-edited).
    pub dataset: Option<PathBuf>,
    pub topology: Option<String>,
    pub present_mode: Option<String>,
    pub generator: Option<u32>,
    pub relief: Option<f64>,
    pub bathymetry_scale: Option<f64>,
    pub workers: Option<usize>,
}

/// Reads `path`. `Ok(None)` when the file does not exist.
///
/// # Errors
/// A message naming the path when the file cannot be read or parsed.
pub fn load(path: &Path) -> Result<Option<UserSettings>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    ron::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `s` to `path` through a temporary file and a rename, so a crash never leaves a torn
/// file.
///
/// # Errors
/// A message naming the path when the write or the rename fails.
pub fn save(path: &Path, s: &UserSettings) -> Result<(), String> {
    let text = ron::ser::to_string_pretty(s, ron::ser::PrettyConfig::default())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arc-user-settings-{name}"));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn default_round_trips() {
        let text =
            ron::ser::to_string_pretty(&UserSettings::default(), Default::default()).unwrap();
        assert_eq!(
            ron::from_str::<UserSettings>(&text).unwrap(),
            UserSettings::default()
        );
    }

    #[test]
    fn partial_and_unknown_fields_load() {
        let s: UserSettings = ron::from_str("(clouds: Some(false))").unwrap();
        assert_eq!(
            s,
            UserSettings {
                clouds: Some(false),
                ..UserSettings::default()
            }
        );
        let s: UserSettings =
            ron::from_str("(clouds: Some(true), from_the_future: Some(3))").unwrap();
        assert_eq!(s.clouds, Some(true));
    }

    #[test]
    fn malformed_text_is_an_error_naming_the_path() {
        let p = temp_dir("bad").join("bad.ron");
        std::fs::write(&p, "(clouds: Some(").unwrap();
        let e = load(&p).unwrap_err();
        assert!(e.contains("bad.ron"), "{e}");
    }

    #[test]
    fn missing_file_is_none_and_save_round_trips() {
        let d = temp_dir("rt");
        let p = d.join("planetary_flight.ron");
        let _ = std::fs::remove_file(&p);
        assert_eq!(load(&p), Ok(None));
        let s = UserSettings {
            exposure_ev: Some(1.5),
            rt: Some("shadows,ao".into()),
            dataset: Some(PathBuf::from("data/pack")),
            ..UserSettings::default()
        };
        save(&p, &s).unwrap();
        assert_eq!(load(&p).unwrap(), Some(s));
        assert!(
            !d.join("planetary_flight.ron.tmp").exists(),
            "temp file renamed away"
        );
    }
}
