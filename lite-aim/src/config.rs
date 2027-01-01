use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::crosshair::Crosshair;
use serde::{Deserialize, Serialize};

pub const VALORANT_HFOV_DEG: f32 = 103.0;
pub const VALORANT_YAW_DEG_PER_COUNT: f64 = 0.07;
pub const DEFAULT_SENSITIVITY: f32 = 0.35;
pub const DEFAULT_MOUSE_DPI: u32 = 800;
pub const MIN_DPI: u32 = 100;
pub const MAX_DPI: u32 = 16000;
pub const SENS_STEP: f32 = 0.01;
pub const SENS_STEP_FAST: f32 = 0.05;
pub const MIN_SENS: f32 = 0.01;
pub const MAX_SENS: f32 = 10.0;
pub const ROUND_DURATION_SECS: f32 = 60.0;
pub const EYE_HEIGHT: f32 = 1.7;
pub const TARGET_PLANE_Z: f32 = -10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FpsCap {
    Uncapped,
    Cap100,
    Cap240,
}

impl FpsCap {
    pub fn cycle(&mut self) {
        *self = match self {
            FpsCap::Uncapped => FpsCap::Cap100,
            FpsCap::Cap100 => FpsCap::Cap240,
            FpsCap::Cap240 => FpsCap::Uncapped,
        };
    }

    pub fn limit(self) -> Option<u32> {
        match self {
            FpsCap::Uncapped => None,
            FpsCap::Cap100 => Some(100),
            FpsCap::Cap240 => Some(240),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FpsCap::Uncapped => "Uncapped",
            FpsCap::Cap100 => "100",
            FpsCap::Cap240 => "240",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrosshairStyle {
    Dot,
    Cross,
    DotCross,
    Custom,
}

impl CrosshairStyle {
    pub fn cycle(&mut self, has_custom: bool) {
        *self = match self {
            CrosshairStyle::Dot => CrosshairStyle::Cross,
            CrosshairStyle::Cross => CrosshairStyle::DotCross,
            CrosshairStyle::DotCross if has_custom => CrosshairStyle::Custom,
            CrosshairStyle::DotCross | CrosshairStyle::Custom => CrosshairStyle::Dot,
        };
    }

    pub fn label(self) -> &'static str {
        match self {
            CrosshairStyle::Dot => "Dot",
            CrosshairStyle::Cross => "Cross",
            CrosshairStyle::DotCross => "Dot+Cross",
            CrosshairStyle::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TargetColor {
    #[default]
    Default,
    Yellow,
    Red,
    Purple,
}

impl TargetColor {
    pub fn cycle(&mut self) {
        *self = match self {
            TargetColor::Default => TargetColor::Yellow,
            TargetColor::Yellow => TargetColor::Red,
            TargetColor::Red => TargetColor::Purple,
            TargetColor::Purple => TargetColor::Default,
        };
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            TargetColor::Default => [0, 229, 255],
            TargetColor::Yellow => [255, 225, 40],
            TargetColor::Red => [255, 55, 65],
            TargetColor::Purple => [185, 85, 255],
        }
    }

    pub fn tracking_hit_rgb(self) -> [u8; 3] {
        match self {
            TargetColor::Default => [255, 145, 45],
            TargetColor::Yellow => [110, 255, 140],
            TargetColor::Red => [255, 225, 60],
            TargetColor::Purple => [80, 255, 235],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TargetColor::Default => "Default",
            TargetColor::Yellow => "Yellow",
            TargetColor::Red => "Red",
            TargetColor::Purple => "Purple",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub fov_x_deg: f32,
    pub sensitivity: f32,
    pub mouse_dpi: u32,
    pub show_crosshair: bool,
    pub crosshair_style: CrosshairStyle,
    pub crosshair_code: Option<String>,
    pub true_stretch: bool,
    pub target_color: TargetColor,
    pub fps_cap: FpsCap,
    pub fullscreen: bool,
    pub sound_enabled: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            fov_x_deg: VALORANT_HFOV_DEG,
            sensitivity: DEFAULT_SENSITIVITY,
            mouse_dpi: DEFAULT_MOUSE_DPI,
            show_crosshair: true,
            crosshair_style: CrosshairStyle::Dot,
            crosshair_code: None,
            true_stretch: false,
            target_color: TargetColor::Default,
            fps_cap: FpsCap::Uncapped,
            fullscreen: true,
            sound_enabled: true,
        }
    }
}

/// Resolves `config.json` alongside the running executable, independent of CWD.
pub fn config_file_path() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            return dir.join("config.json");
        }
    }
    PathBuf::from("config.json")
}

impl AppConfig {
    pub fn custom_crosshair(&self) -> Option<Crosshair> {
        self.crosshair_code.as_deref().and_then(Crosshair::parse)
    }

    pub fn apply_crosshair(&mut self, ch: Crosshair) {
        self.crosshair_code = Some(ch.code());
        self.crosshair_style = CrosshairStyle::Custom;
        self.show_crosshair = true;
    }

    pub fn sanitize(&mut self) {
        if self.custom_crosshair().is_none() {
            self.crosshair_code = None;
            if self.crosshair_style == CrosshairStyle::Custom {
                self.crosshair_style = CrosshairStyle::Dot;
            }
        }
        if !self.fov_x_deg.is_finite() {
            self.fov_x_deg = VALORANT_HFOV_DEG;
        }
        self.fov_x_deg = self.fov_x_deg.clamp(60.0, 140.0);

        if !self.sensitivity.is_finite() {
            self.sensitivity = DEFAULT_SENSITIVITY;
        }
        self.sensitivity = ((self.sensitivity * 100.0).round() / 100.0).clamp(MIN_SENS, MAX_SENS);
        self.mouse_dpi = self.mouse_dpi.clamp(MIN_DPI, MAX_DPI);
    }

    pub fn load() -> Self {
        let path = config_file_path();
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        let raw = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(_) => return Self::default(),
        };

        match serde_json::from_str::<AppConfig>(&raw) {
            Ok(mut cfg) => {
                cfg.sanitize();
                cfg
            }
            Err(err) => {
                eprintln!(
                    "warn: corrupted config file '{}': {err}; using defaults.",
                    path.display()
                );
                Self::default()
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = config_file_path();
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }

        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);

        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
        }

        if let Err(_rename_err) = fs::rename(&tmp_path, path) {
            if path.exists() {
                fs::remove_file(path)?;
            }
            fs::rename(&tmp_path, path)?;
        }

        Ok(())
    }

    /// Exact Valorant eDPI (`mouse_dpi * sensitivity`).
    pub fn edpi(&self) -> f32 {
        self.mouse_dpi as f32 * self.sensitivity
    }

    /// Exact Valorant cm/360: `(360 * 2.54) / (DPI * sensitivity * 0.07)`.
    pub fn cm_per_360(&self) -> f64 {
        (360.0 * 2.54)
            / (self.mouse_dpi as f64 * self.sensitivity as f64 * VALORANT_YAW_DEG_PER_COUNT)
    }

    pub fn adjust_sensitivity(&mut self, delta: f32) {
        let next = self.sensitivity + delta;
        self.sensitivity = ((next * 100.0).round() / 100.0).clamp(MIN_SENS, MAX_SENS);
    }

    pub fn adjust_dpi(&mut self, delta: i32) {
        let next = (self.mouse_dpi as i64 + delta as i64).clamp(MIN_DPI as i64, MAX_DPI as i64);
        self.mouse_dpi = next as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("lite_aim_cfg_test_{label}_{nanos}.json"))
    }

    #[test]
    fn valorant_cm_per_360_matches_reference() {
        let mut cfg = AppConfig::default();

        // 800 DPI @ 0.35 sens => 280 eDPI => 46.653 cm/360
        cfg.mouse_dpi = 800;
        cfg.sensitivity = 0.35;
        assert!((cfg.edpi() - 280.0).abs() < 1e-3);
        assert!((cfg.cm_per_360() - 46.65306).abs() < 1e-3);

        // 400 DPI @ 0.70 sens => identical 46.653 cm/360
        cfg.mouse_dpi = 400;
        cfg.sensitivity = 0.70;
        assert!((cfg.cm_per_360() - 46.65306).abs() < 1e-3);

        // 1400 DPI @ 0.20 sens => identical 46.653 cm/360
        cfg.mouse_dpi = 1400;
        cfg.sensitivity = 0.20;
        assert!((cfg.edpi() - 280.0).abs() < 1e-3);
        assert!((cfg.cm_per_360() - 46.65306).abs() < 1e-3);
    }

    #[test]
    fn config_roundtrip_sanitize_and_corrupt_fallback() {
        let path = unique_temp_path("roundtrip");
        let mut cfg = AppConfig::default();
        assert!(cfg.fullscreen);
        assert_eq!(cfg.target_color, TargetColor::Default);

        cfg.target_color.cycle();
        assert_eq!(cfg.target_color, TargetColor::Yellow);
        cfg.target_color.cycle();
        assert_eq!(cfg.target_color, TargetColor::Red);
        cfg.target_color.cycle();
        assert_eq!(cfg.target_color, TargetColor::Purple);
        cfg.target_color.cycle();
        assert_eq!(cfg.target_color, TargetColor::Default);
        cfg.target_color = TargetColor::Purple;

        cfg.adjust_sensitivity(0.01);
        assert!((cfg.sensitivity - 0.36).abs() < 1e-5);
        cfg.adjust_sensitivity(0.004);
        assert!((cfg.sensitivity - 0.36).abs() < 1e-5);
        cfg.adjust_sensitivity(0.05);
        assert!((cfg.sensitivity - 0.41).abs() < 1e-5);
        cfg.adjust_dpi(400);
        assert_eq!(cfg.mouse_dpi, 1200);
        cfg.crosshair_style.cycle(false);
        cfg.fps_cap.cycle();
        cfg.fullscreen = false;
        cfg.sound_enabled = false;

        cfg.save_to(&path).expect("save config");
        let loaded = AppConfig::load_from(&path);
        assert!((loaded.sensitivity - 0.41).abs() < 1e-5);
        assert_eq!(loaded.mouse_dpi, 1200);
        assert_eq!(loaded.crosshair_style, CrosshairStyle::Cross);
        assert_eq!(loaded.target_color, TargetColor::Purple);
        assert_eq!(loaded.fps_cap, FpsCap::Cap100);
        assert!(!loaded.fullscreen);
        assert!(!loaded.sound_enabled);

        let ch = Crosshair::parse("0;P;c;5;h;0;0l;3;1b;0").unwrap();
        cfg.apply_crosshair(ch);
        cfg.true_stretch = true;
        cfg.save_to(&path).unwrap();
        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.custom_crosshair(), Some(ch));
        assert_eq!(loaded.crosshair_style, CrosshairStyle::Custom);
        assert!(loaded.true_stretch);

        // 3-decimal input rounds cleanly to 2 decimal places
        fs::write(&path, r#"{"sensitivity": 0.356}"#).expect("write 3-dec sens");
        let rounded = AppConfig::load_from(&path);
        assert!(!rounded.true_stretch);
        assert!(rounded.crosshair_code.is_none());
        assert!((rounded.sensitivity - 0.36).abs() < 1e-5);

        // Corrupt JSON falls back cleanly to defaults
        fs::write(&path, "{broken").expect("write corrupt");
        let fallback = AppConfig::load_from(&path);
        assert_eq!(fallback.mouse_dpi, DEFAULT_MOUSE_DPI);
        assert!((fallback.sensitivity - DEFAULT_SENSITIVITY).abs() < 1e-5);

        // Out-of-range values are sanitized
        fs::write(
            &path,
            r#"{"fov_x_deg": 500.0, "sensitivity": -2.0, "mouse_dpi": 999999}"#,
        )
        .expect("write out of range");
        let sanitized = AppConfig::load_from(&path);
        assert_eq!(sanitized.fov_x_deg, 140.0);
        assert_eq!(sanitized.sensitivity, MIN_SENS);
        assert_eq!(sanitized.mouse_dpi, MAX_DPI);

        let _ = fs::remove_file(&path);
    }
}
