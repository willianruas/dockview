//! Pure configuration persistence in `%APPDATA%\DockView\config.json` (zero `unsafe`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CONFIG_VERSION: u32 = 1;
pub const DEFAULT_WIDTH_LOGICAL_PX: i32 = 260;
pub const MIN_WIDTH_LOGICAL_PX: i32 = 180;
pub const MAX_WIDTH_RATIO: f64 = 0.45;
pub const DEFAULT_OPACITY_PERCENT: u8 = 100;
pub const DEFAULT_MIN_THUMB_LOGICAL_H: i32 = 90;

fn default_opacity_percent() -> u8 {
    DEFAULT_OPACITY_PERCENT
}

fn default_min_thumb_logical_h() -> i32 {
    DEFAULT_MIN_THUMB_LOGICAL_H
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Pt,
    En,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockEdge {
    Left,
    #[default]
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedApp {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockConfig {
    pub version: u32,
    pub edge: DockEdge,
    pub width_logical_px: i32,
    pub monitor_device: Option<String>,
    #[serde(default)]
    pub auto_hide: bool,
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default = "default_opacity_percent")]
    pub opacity_percent: u8,
    #[serde(default = "default_min_thumb_logical_h")]
    pub min_thumb_logical_h: i32,
    #[serde(default = "default_true")]
    pub show_window_titles: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub pinned_apps: Vec<PinnedApp>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            edge: DockEdge::Right,
            width_logical_px: DEFAULT_WIDTH_LOGICAL_PX,
            monitor_device: None,
            auto_hide: false,
            always_on_top: false,
            opacity_percent: DEFAULT_OPACITY_PERCENT,
            min_thumb_logical_h: DEFAULT_MIN_THUMB_LOGICAL_H,
            show_window_titles: true,
            auto_check_updates: true,
            language: Language::Pt,
            pinned_apps: Vec::new(),
        }
    }
}

impl DockConfig {
    /// Clamps `width_logical_px` to valid bounds given the monitor logical width.
    pub fn clamp_width_logical(&mut self, monitor_logical_width: i32) {
        let max_w = ((monitor_logical_width.max(400) as f64) * MAX_WIDTH_RATIO).round() as i32;
        let max_w = max_w.max(MIN_WIDTH_LOGICAL_PX);
        self.width_logical_px = self.width_logical_px.clamp(MIN_WIDTH_LOGICAL_PX, max_w);
    }
}

/// Returns `%APPDATA%\DockView\config.json` if `APPDATA` is available.
pub fn config_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join("DockView").join("config.json"))
}

/// Loads config from an explicit path, falling back cleanly to `DockConfig::default()`
/// if the file is missing or malformed.
pub fn load_config_from(path: &Path) -> DockConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return DockConfig::default();
    };
    let Ok(mut cfg) = serde_json::from_str::<DockConfig>(&raw) else {
        return DockConfig::default();
    };
    if cfg.version != CONFIG_VERSION {
        cfg.version = CONFIG_VERSION;
    }
    if cfg.width_logical_px < MIN_WIDTH_LOGICAL_PX {
        cfg.width_logical_px = DEFAULT_WIDTH_LOGICAL_PX;
    }
    cfg.opacity_percent = cfg.opacity_percent.clamp(60, 100);
    cfg.min_thumb_logical_h = cfg.min_thumb_logical_h.clamp(60, 260);
    cfg
}

/// Atomically writes config as pretty JSON (`config.json.tmp` -> `rename`).
pub fn save_config_to(path: &Path, cfg: &DockConfig) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_path = path.with_file_name("config.json.tmp");
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    fs::write(&tmp_path, json)?;

    // On Windows, `fs::rename` replaces existing destination on modern Rust/Win32
    // via MOVEFILE_REPLACE_EXISTING, making this swap atomic.
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(())
}

pub fn load_config() -> DockConfig {
    config_path()
        .map(|p| load_config_from(&p))
        .unwrap_or_default()
}

pub fn save_config(cfg: &DockConfig) {
    if let Some(path) = config_path() {
        let _ = save_config_to(&path, cfg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("dockview_test_{label}_{nanos}"))
            .join("config.json")
    }

    #[test]
    fn defaults_match_spec() {
        let cfg = DockConfig::default();
        assert_eq!(cfg.version, 1);
        assert_eq!(cfg.edge, DockEdge::Right);
        assert_eq!(cfg.width_logical_px, 260);
        assert_eq!(cfg.monitor_device, None);
    }

    #[test]
    fn missing_file_returns_defaults() {
        let path = unique_temp_path("missing");
        let cfg = load_config_from(&path);
        assert_eq!(cfg, DockConfig::default());
    }

    #[test]
    fn corrupted_json_falls_back_to_defaults() {
        let path = unique_temp_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ invalid json !!!").unwrap();

        let cfg = load_config_from(&path);
        assert_eq!(cfg, DockConfig::default());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn atomic_round_trip_and_overwrite() {
        let path = unique_temp_path("roundtrip");
        let cfg1 = DockConfig {
            version: 1,
            edge: DockEdge::Left,
            width_logical_px: 340,
            monitor_device: Some("\\\\.\\DISPLAY2".to_string()),
            auto_hide: true,
            always_on_top: true,
            opacity_percent: 92,
            min_thumb_logical_h: 130,
            show_window_titles: false,
            auto_check_updates: false,
            language: Language::En,
            pinned_apps: vec![PinnedApp {
                name: "Notepad".to_string(),
                path: r"C:\Windows\System32\notepad.exe".to_string(),
            }],
        };

        save_config_to(&path, &cfg1).unwrap();
        assert!(!path.with_file_name("config.json.tmp").exists());
        assert_eq!(load_config_from(&path), cfg1);

        let cfg2 = DockConfig {
            width_logical_px: 410,
            edge: DockEdge::Right,
            ..cfg1
        };
        save_config_to(&path, &cfg2).unwrap();
        assert!(!path.with_file_name("config.json.tmp").exists());
        assert_eq!(load_config_from(&path), cfg2);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn clamp_width_respects_min_and_max_ratio() {
        let mut cfg = DockConfig {
            width_logical_px: 50,
            ..Default::default()
        };
        cfg.clamp_width_logical(1920);
        assert_eq!(cfg.width_logical_px, MIN_WIDTH_LOGICAL_PX);

        cfg.width_logical_px = 1500;
        cfg.clamp_width_logical(1920);
        assert_eq!(cfg.width_logical_px, 864); // 45% of 1920

        cfg.width_logical_px = 300;
        cfg.clamp_width_logical(1920);
        assert_eq!(cfg.width_logical_px, 300);
    }

    #[test]
    fn legacy_json_without_auto_hide_defaults_to_false() {
        let path = unique_temp_path("legacy_autohide");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"version":1,"edge":"right","width_logical_px":280,"monitor_device":null}"#,
        )
        .unwrap();

        let cfg = load_config_from(&path);
        assert_eq!(cfg.width_logical_px, 280);
        assert!(!cfg.auto_hide);
        assert!(!cfg.always_on_top);
        assert_eq!(cfg.opacity_percent, 100);
        assert_eq!(cfg.min_thumb_logical_h, 90);
        assert!(cfg.show_window_titles);
        assert!(cfg.auto_check_updates);
        assert_eq!(cfg.language, Language::Pt);
        assert!(cfg.pinned_apps.is_empty());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
