//! Validated TOML configuration stored at %APPDATA%\boop\config.toml.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::hotkeys::{Hotkey, HotkeyAction};

pub const CONFIG_VERSION: u32 = 1;
pub const DEFAULT_SIZE: u32 = 360;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub character: CharacterConfig,
    pub overlay: OverlayConfig,
    pub input: InputConfig,
    pub hotkeys: HotkeyConfig,
    pub audio: AudioConfig,
    pub behavior: BehaviorConfig,
    pub performance: PerformanceConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            character: CharacterConfig::default(),
            overlay: OverlayConfig::default(),
            input: InputConfig::default(),
            hotkeys: HotkeyConfig::default(),
            audio: AudioConfig::default(),
            behavior: BehaviorConfig::default(),
            performance: PerformanceConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterConfig {
    /// Base edge length of the square character canvas in pixels.
    pub size: u32,
    /// Multiplier applied to `size`.
    pub scale: f32,
    pub opacity: f32,
    pub breathing: bool,
    pub blinking: bool,
    pub animation_speed: f32,
    pub mouse_sensitivity: f32,
    /// Multiplier applied to the character's mouse_range.
    pub mouse_range_scale: f32,
    pub key_press_ms: u32,
}

impl Default for CharacterConfig {
    fn default() -> Self {
        Self {
            size: DEFAULT_SIZE,
            scale: 1.0,
            opacity: 1.0,
            breathing: true,
            blinking: true,
            animation_speed: 1.0,
            mouse_sensitivity: 1.0,
            mouse_range_scale: 1.0,
            key_press_ms: 140,
        }
    }
}

impl CharacterConfig {
    pub fn rendered_size(&self) -> u32 {
        ((self.size as f32 * self.scale).round() as u32).clamp(96, 1024)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    pub visible: bool,
    pub always_on_top: bool,
    pub click_through: bool,
    pub locked: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// Device name of the preferred monitor; empty means automatic.
    pub monitor: String,
    /// Keep the window in the taskbar so capture tools list it reliably.
    pub show_in_taskbar: bool,
    pub show_mic_indicator: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            visible: true,
            always_on_top: true,
            click_through: false,
            locked: false,
            x: None,
            y: None,
            monitor: String::new(),
            show_in_taskbar: true,
            show_mic_indicator: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputConfig {
    pub keyboard: bool,
    pub mouse: bool,
    /// Minimum mouse movement (raw counts) that counts as activity.
    pub mouse_threshold: u32,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            keyboard: true,
            mouse: true,
            mouse_threshold: 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub toggle_overlay: String,
    pub toggle_click_through: String,
    pub toggle_microphone: String,
    pub cycle_animation: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            toggle_overlay: HotkeyAction::ToggleOverlay.default_binding().into(),
            toggle_click_through: HotkeyAction::ToggleClickThrough.default_binding().into(),
            toggle_microphone: HotkeyAction::ToggleMicrophone.default_binding().into(),
            cycle_animation: HotkeyAction::CycleAnimation.default_binding().into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub enabled: bool,
    pub muted: bool,
    /// Selected microphone name; empty uses the system default.
    pub device: String,
    pub sensitivity: f32,
    /// Noise gate threshold on the normalized 0..1 level.
    pub noise_gate: f32,
    /// 0 = snappy, 1 = very smooth.
    pub smoothing: f32,
    pub mouth_speed: f32,
    pub mouth_min: u8,
    pub mouth_max: u8,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            muted: false,
            device: String::new(),
            sensitivity: 1.5,
            noise_gate: 0.08,
            smoothing: 0.45,
            mouth_speed: 1.0,
            mouth_min: 1,
            mouth_max: 3,
        }
    }
}

impl AudioConfig {
    pub fn reaction_active(&self) -> bool {
        self.enabled && !self.muted
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BehaviorConfig {
    pub idle_timeout_secs: f32,
    pub drowsy_secs: f32,
    pub debounce_ms: u32,
    pub hold_ms: u32,
    pub cooldown_ms: u32,
    pub sleep_enabled: bool,
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            idle_timeout_secs: 90.0,
            drowsy_secs: 10.0,
            debounce_ms: 40,
            hold_ms: 900,
            cooldown_ms: 200,
            sleep_enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerformanceConfig {
    pub max_fps: u32,
    pub idle_fps: u32,
    pub power_saving: bool,
    pub log_level: String,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            max_fps: 60,
            idle_fps: 8,
            power_saving: false,
            log_level: "info".into(),
        }
    }
}

pub const LOG_LEVELS: [&str; 6] = ["off", "error", "warn", "info", "debug", "trace"];

fn clamp_f(v: &mut f32, lo: f32, hi: f32, default: f32) {
    *v = if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    };
}

fn truncate(s: &mut String, max: usize) {
    if s.chars().count() > max {
        *s = s.chars().take(max).collect();
    }
}

impl Config {
    /// Clamp every value into its supported range.
    pub fn validate(&mut self) {
        let d = Config::default();
        self.version = CONFIG_VERSION;

        let c = &mut self.character;
        c.size = c.size.clamp(128, 1024);
        clamp_f(&mut c.scale, 0.5, 2.0, d.character.scale);
        clamp_f(&mut c.opacity, 0.1, 1.0, d.character.opacity);
        clamp_f(
            &mut c.animation_speed,
            0.25,
            3.0,
            d.character.animation_speed,
        );
        clamp_f(
            &mut c.mouse_sensitivity,
            0.1,
            5.0,
            d.character.mouse_sensitivity,
        );
        clamp_f(
            &mut c.mouse_range_scale,
            0.0,
            3.0,
            d.character.mouse_range_scale,
        );
        c.key_press_ms = c.key_press_ms.clamp(40, 600);

        let o = &mut self.overlay;
        match (o.x, o.y) {
            (Some(x), Some(y)) => {
                o.x = Some(x.clamp(-100_000, 100_000));
                o.y = Some(y.clamp(-100_000, 100_000));
            }
            _ => {
                o.x = None;
                o.y = None;
            }
        }
        truncate(&mut o.monitor, 128);

        self.input.mouse_threshold = self.input.mouse_threshold.clamp(0, 100);

        for action in HotkeyAction::ALL {
            let binding = action.binding_mut(&mut self.hotkeys);
            let trimmed = binding.trim();
            if trimmed.is_empty() {
                binding.clear();
                continue;
            }
            *binding = match Hotkey::parse(trimmed) {
                Ok(hk) => hk.to_string(),
                Err(_) => action.default_binding().to_string(),
            };
        }

        let a = &mut self.audio;
        truncate(&mut a.device, 256);
        clamp_f(&mut a.sensitivity, 0.1, 10.0, d.audio.sensitivity);
        clamp_f(&mut a.noise_gate, 0.0, 0.8, d.audio.noise_gate);
        clamp_f(&mut a.smoothing, 0.0, 1.0, d.audio.smoothing);
        clamp_f(&mut a.mouth_speed, 0.25, 3.0, d.audio.mouth_speed);
        a.mouth_max = a.mouth_max.clamp(1, 3);
        a.mouth_min = a.mouth_min.clamp(1, a.mouth_max);

        let b = &mut self.behavior;
        clamp_f(
            &mut b.idle_timeout_secs,
            5.0,
            3600.0,
            d.behavior.idle_timeout_secs,
        );
        clamp_f(&mut b.drowsy_secs, 1.0, 300.0, d.behavior.drowsy_secs);
        b.debounce_ms = b.debounce_ms.clamp(0, 1000);
        b.hold_ms = b.hold_ms.clamp(100, 5000);
        b.cooldown_ms = b.cooldown_ms.clamp(0, 5000);

        let p = &mut self.performance;
        p.max_fps = p.max_fps.clamp(10, 60);
        p.idle_fps = p.idle_fps.clamp(1, 30).min(p.max_fps);
        p.log_level = p.log_level.trim().to_ascii_lowercase();
        if !LOG_LEVELS.contains(&p.log_level.as_str()) {
            p.log_level = d.performance.log_level;
        }
    }

    /// Parse TOML, salvaging valid sections when some values have the wrong type.
    pub fn from_toml(text: &str) -> Result<Config, String> {
        let mut cfg = match toml::from_str::<Config>(text) {
            Ok(cfg) => cfg,
            Err(err) => {
                let table: toml::Table = text.parse().map_err(|_| err.to_string())?;
                salvage(&table)
            }
        };
        cfg.validate();
        Ok(cfg)
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn load_from(path: &Path) -> Config {
        match fs::read_to_string(path) {
            Ok(text) => match Config::from_toml(&text) {
                Ok(cfg) => cfg,
                Err(_) => {
                    tracing::warn!("config file is invalid; using defaults");
                    let _ = fs::copy(path, path.with_extension("toml.bak"));
                    Config::default()
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Config::default(),
            Err(e) => {
                tracing::warn!("could not read config: {}", e.kind());
                Config::default()
            }
        }
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut clean = self.clone();
        clean.validate();
        let text = clean
            .to_toml()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp, path)?;
        }
        Ok(())
    }
}

/// Merge each valid field from `table` onto the defaults.
fn salvage(table: &toml::Table) -> Config {
    let mut base = match toml::Value::try_from(Config::default()) {
        Ok(toml::Value::Table(t)) => t,
        _ => return Config::default(),
    };
    for (section, value) in table {
        let (Some(toml::Value::Table(dst)), toml::Value::Table(src)) =
            (base.get(section).cloned(), value)
        else {
            continue;
        };
        let mut dst = dst;
        for (key, v) in src {
            let mut candidate = base.clone();
            let mut sec = dst.clone();
            sec.insert(key.clone(), v.clone());
            candidate.insert(section.clone(), toml::Value::Table(sec.clone()));
            if toml::Value::Table(candidate).try_into::<Config>().is_ok() {
                dst = sec;
            } else {
                tracing::warn!("ignoring invalid config field {section}.{key}");
            }
        }
        base.insert(section.clone(), toml::Value::Table(dst));
    }
    toml::Value::Table(base).try_into().unwrap_or_default()
}

pub fn app_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("boop")
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_already_valid() {
        let mut c = Config::default();
        c.validate();
        assert_eq!(c, Config::default());
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let mut c = Config::default();
        c.character.size = 5;
        c.character.scale = 99.0;
        c.character.opacity = f32::NAN;
        c.audio.sensitivity = -3.0;
        c.audio.noise_gate = 4.0;
        c.audio.mouth_min = 9;
        c.audio.mouth_max = 2;
        c.behavior.idle_timeout_secs = 0.0;
        c.performance.max_fps = 500;
        c.performance.idle_fps = 0;
        c.performance.log_level = "loud".into();
        c.overlay.x = Some(10);
        c.overlay.y = None;
        c.validate();
        assert_eq!(c.character.size, 128);
        assert_eq!(c.character.scale, 2.0);
        assert_eq!(c.character.opacity, 1.0);
        assert_eq!(c.audio.sensitivity, 0.1);
        assert_eq!(c.audio.noise_gate, 0.8);
        assert_eq!(c.audio.mouth_max, 2);
        assert_eq!(c.audio.mouth_min, 2);
        assert_eq!(c.behavior.idle_timeout_secs, 5.0);
        assert_eq!(c.performance.max_fps, 60);
        assert_eq!(c.performance.idle_fps, 1);
        assert_eq!(c.performance.log_level, "info");
        assert_eq!(c.overlay.x, None);
    }

    #[test]
    fn hotkeys_are_normalized() {
        let mut c = Config::default();
        c.hotkeys.toggle_overlay = "alt+ctrl+p".into();
        c.hotkeys.toggle_microphone = "nonsense".into();
        c.hotkeys.cycle_animation = "  ".into();
        c.validate();
        assert_eq!(c.hotkeys.toggle_overlay, "Ctrl+Alt+P");
        assert_eq!(c.hotkeys.toggle_microphone, "Ctrl+Alt+M");
        assert_eq!(c.hotkeys.cycle_animation, "");
    }

    #[test]
    fn partial_toml_uses_defaults() {
        let c = Config::from_toml("[character]\nsize = 500\n").unwrap();
        assert_eq!(c.character.size, 500);
        assert_eq!(c.audio, AudioConfig::default());
    }

    #[test]
    fn wrong_types_are_salvaged() {
        let c = Config::from_toml(
            "[character]\nsize = \"big\"\nopacity = 0.5\n[overlay]\nx = 40\ny = 50\n",
        )
        .unwrap();
        assert_eq!(c.character.size, DEFAULT_SIZE);
        assert_eq!(c.character.opacity, 0.5);
        assert_eq!(c.overlay.x, Some(40));
    }

    #[test]
    fn round_trip_and_disk() {
        let mut c = Config::default();
        c.overlay.x = Some(-200);
        c.overlay.y = Some(300);
        c.audio.device = "Mic".into();
        let text = c.to_toml().unwrap();
        assert_eq!(Config::from_toml(&text).unwrap(), c);

        let dir = std::env::temp_dir().join(format!("boop-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        c.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path), c);
        fs::write(&path, "this is = = broken").unwrap();
        assert_eq!(Config::load_from(&path), Config::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn config_path_ends_with_boop() {
        let p = config_path();
        assert!(p.ends_with(Path::new("boop").join("config.toml")));
    }
}
