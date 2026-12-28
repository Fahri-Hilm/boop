//! Validated TOML configuration stored at `%APPDATA%\boop\config.toml`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::animation::{AnimationOverride, PropMode};
use crate::backdrop::{BackgroundKind, BorderStyle};
use crate::characters::{Skin, DEFAULT_CHARACTER};
use crate::hotkeys::Hotkey;
use crate::i18n::Language;

pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub log_level: String,
    /// User interface language.
    #[serde(default)]
    pub language: Language,
    pub overlay: OverlayConfig,
    pub character: CharacterConfig,
    pub input: InputConfig,
    pub hotkeys: HotkeyConfig,
    pub audio: AudioConfig,
    pub performance: PerformanceConfig,
    pub app: AppConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Check GitHub for a new version on startup.
    pub check_updates: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self { check_updates: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    pub visible: bool,
    pub always_on_top: bool,
    pub click_through: bool,
    pub lock_position: bool,
    /// Screen position. `None` places the overlay at the bottom-right of the primary monitor.
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// Base size in pixels at 100% scale.
    pub size: u32,
    pub scale: f32,
    pub opacity: f32,
    /// Keep the window listed by capture tools (taskbar-visible app window).
    pub capture_friendly: bool,
    /// Optional solid backdrop for capture methods that drop alpha.
    pub backdrop: Backdrop,
    /// Draw a small dot on the overlay while microphone reaction is active.
    pub mic_indicator: bool,
    pub border: BorderStyle,
    pub background: BackgroundKind,
    pub background_path: String,
    /// Darkening applied to the background (0..0.8).
    pub background_dim: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    #[default]
    Transparent,
    Green,
    Blue,
    Magenta,
}

impl Backdrop {
    pub const ALL: [Backdrop; 4] = [
        Backdrop::Transparent,
        Backdrop::Green,
        Backdrop::Blue,
        Backdrop::Magenta,
    ];

    pub fn label(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            Backdrop::Transparent => s.backdrop_transparent,
            Backdrop::Green => s.backdrop_green,
            Backdrop::Blue => s.backdrop_blue,
            Backdrop::Magenta => s.backdrop_magenta,
        }
    }

    pub fn rgb(self) -> Option<[u8; 3]> {
        match self {
            Backdrop::Transparent => None,
            Backdrop::Green => Some([0, 255, 0]),
            Backdrop::Blue => Some([0, 0, 255]),
            Backdrop::Magenta => Some([255, 0, 255]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterConfig {
    pub breathing: bool,
    pub blinking: bool,
    pub animation_speed: f32,
    /// Seconds of inactivity before becoming drowsy.
    pub idle_timeout_secs: f32,
    /// Seconds spent drowsy before sleeping.
    pub drowsy_secs: f32,
    pub sleep_enabled: bool,
    pub animation_override: AnimationOverride,
    pub pack: String,
    pub skin: Skin,
    pub prop: PropMode,
    pub transitions: bool,
    pub intense_reactions: bool,
    pub idle_animations: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputConfig {
    pub keyboard_enabled: bool,
    pub mouse_enabled: bool,
    pub mouse_sensitivity: f32,
    /// Minimum accumulated mouse movement (raw counts) before reacting.
    pub mouse_threshold: f32,
    /// Animate fingers for mouse clicks and the WASD keys.
    pub finger_clicks: bool,
    /// Show a glow when clicking or pressing WASD.
    pub click_effects: bool,
    pub gamepad_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub toggle_overlay: String,
    pub toggle_click_through: String,
    pub toggle_microphone: String,
    pub cycle_animation: String,
    pub cycle_mode: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub enabled: bool,
    pub muted: bool,
    /// Empty string selects the system default input device.
    pub device: String,
    /// Linear gain applied to the RMS level.
    pub sensitivity: f32,
    /// Noise gate threshold on the normalized level (0..1).
    pub noise_gate: f32,
    /// Envelope smoothing amount (0..1).
    pub smoothing: f32,
    /// How quickly the mouth may change shape (0..1).
    pub mouth_speed: f32,
    /// Lowest mouth level used while speaking (1..3).
    pub mouth_min: u8,
    /// Highest mouth level (1..3).
    pub mouth_max: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerformanceConfig {
    pub max_fps: u32,
    pub idle_fps: u32,
    pub power_saving: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            log_level: "info".into(),
            language: Language::default(),
            overlay: OverlayConfig::default(),
            character: CharacterConfig::default(),
            input: InputConfig::default(),
            hotkeys: HotkeyConfig::default(),
            audio: AudioConfig::default(),
            performance: PerformanceConfig::default(),
            app: AppConfig::default(),
        }
    }
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            visible: true,
            always_on_top: true,
            click_through: false,
            lock_position: false,
            x: None,
            y: None,
            size: 320,
            scale: 1.0,
            opacity: 1.0,
            capture_friendly: true,
            backdrop: Backdrop::Transparent,
            mic_indicator: true,
            border: BorderStyle::None,
            background: BackgroundKind::None,
            background_path: String::new(),
            background_dim: 0.15,
        }
    }
}

impl Default for CharacterConfig {
    fn default() -> Self {
        Self {
            breathing: true,
            blinking: true,
            animation_speed: 1.0,
            idle_timeout_secs: 60.0,
            drowsy_secs: 15.0,
            sleep_enabled: true,
            animation_override: AnimationOverride::Auto,
            pack: DEFAULT_CHARACTER.into(),
            skin: Skin::Original,
            prop: PropMode::Keyboard,
            transitions: true,
            intense_reactions: true,
            idle_animations: true,
        }
    }
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            keyboard_enabled: true,
            mouse_enabled: true,
            mouse_sensitivity: 1.0,
            mouse_threshold: 6.0,
            finger_clicks: true,
            click_effects: true,
            gamepad_enabled: true,
        }
    }
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            toggle_overlay: "Ctrl+Alt+O".into(),
            toggle_click_through: "Ctrl+Alt+C".into(),
            toggle_microphone: "Ctrl+Alt+M".into(),
            cycle_animation: "Ctrl+Alt+A".into(),
            cycle_mode: "Ctrl+Alt+D".into(),
        }
    }
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            muted: false,
            device: String::new(),
            sensitivity: 4.0,
            noise_gate: 0.08,
            smoothing: 0.5,
            mouth_speed: 0.6,
            mouth_min: 1,
            mouth_max: 3,
        }
    }
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            max_fps: 60,
            idle_fps: 8,
            power_saving: false,
        }
    }
}

fn clampf(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

impl OverlayConfig {
    pub const SIZE_RANGE: (u32, u32) = (96, 1024);
    pub const SCALE_RANGE: (f32, f32) = (0.5, 2.0);
    pub const OPACITY_RANGE: (f32, f32) = (0.1, 1.0);

    /// Final on-screen pixel size.
    pub fn pixel_size(&self) -> u32 {
        ((self.size as f32 * self.scale).round() as u32).clamp(64, 2048)
    }
}

impl PerformanceConfig {
    pub fn effective_max_fps(&self) -> u32 {
        if self.power_saving {
            self.max_fps.min(30)
        } else {
            self.max_fps
        }
    }

    pub fn effective_idle_fps(&self) -> u32 {
        if self.power_saving {
            self.idle_fps.min(2)
        } else {
            self.idle_fps
        }
    }
}

impl Config {
    /// Clamp every value into its valid range and repair invalid entries.
    pub fn validate(&mut self) {
        self.version = CONFIG_VERSION;
        let lvl = self.log_level.trim().to_ascii_lowercase();
        self.log_level = match lvl.as_str() {
            "off" | "error" | "warn" | "info" | "debug" | "trace" => lvl,
            _ => "info".into(),
        };

        let o = &mut self.overlay;
        o.size = o.size.clamp(OverlayConfig::SIZE_RANGE.0, OverlayConfig::SIZE_RANGE.1);
        o.scale = clampf(o.scale, OverlayConfig::SCALE_RANGE.0, OverlayConfig::SCALE_RANGE.1, 1.0);
        o.opacity = clampf(o.opacity, OverlayConfig::OPACITY_RANGE.0, OverlayConfig::OPACITY_RANGE.1, 1.0);
        o.background_dim = clampf(o.background_dim, 0.0, 0.8, 0.15);
        o.background_path = o.background_path.trim().chars().take(1024).collect();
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

        let c = &mut self.character;
        c.animation_speed = clampf(c.animation_speed, 0.25, 3.0, 1.0);
        c.idle_timeout_secs = clampf(c.idle_timeout_secs, 5.0, 3600.0, 60.0);
        c.drowsy_secs = clampf(c.drowsy_secs, 1.0, 600.0, 15.0);
        // Room for the "user:" prefix plus a full-length folder name.
        c.pack = c.pack.trim().chars().take(260).collect();
        if c.pack.is_empty() {
            c.pack = DEFAULT_CHARACTER.into();
        }
        if c.prop.is_locked() {
            c.prop = PropMode::Keyboard;
        }

        let i = &mut self.input;
        i.mouse_sensitivity = clampf(i.mouse_sensitivity, 0.1, 5.0, 1.0);
        i.mouse_threshold = clampf(i.mouse_threshold, 0.0, 100.0, 6.0);

        let defaults = HotkeyConfig::default();
        let h = &mut self.hotkeys;
        for (value, fallback) in [
            (&mut h.toggle_overlay, defaults.toggle_overlay),
            (&mut h.toggle_click_through, defaults.toggle_click_through),
            (&mut h.toggle_microphone, defaults.toggle_microphone),
            (&mut h.cycle_animation, defaults.cycle_animation),
            (&mut h.cycle_mode, defaults.cycle_mode),
        ] {
            if value.trim().is_empty() {
                value.clear();
                continue;
            }
            *value = match Hotkey::parse(value) {
                Ok(hk) => hk.to_string(),
                Err(_) => fallback,
            };
        }

        let a = &mut self.audio;
        a.device = a.device.trim().chars().take(256).collect();
        a.sensitivity = clampf(a.sensitivity, 0.1, 20.0, 4.0);
        a.noise_gate = clampf(a.noise_gate, 0.0, 0.9, 0.08);
        a.smoothing = clampf(a.smoothing, 0.0, 1.0, 0.5);
        a.mouth_speed = clampf(a.mouth_speed, 0.0, 1.0, 0.6);
        a.mouth_max = a.mouth_max.clamp(1, 3);
        a.mouth_min = a.mouth_min.clamp(1, a.mouth_max);

        let p = &mut self.performance;
        p.max_fps = p.max_fps.clamp(15, 60);
        p.idle_fps = p.idle_fps.clamp(1, 30).min(p.max_fps);
    }

    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        let mut cfg: Config = toml::from_str(text.trim_start_matches('\u{feff}'))?;
        cfg.validate();
        Ok(cfg)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("boop")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn load() -> Config {
    load_from(&config_path())
}

pub fn load_from(path: &Path) -> Config {
    match fs::read_to_string(path) {
        Ok(text) => match Config::from_toml(&text) {
            Ok(cfg) => cfg,
            Err(err) => {
                tracing::warn!("config invalid, using defaults: {}", err.message());
                let backup = path.with_extension("toml.bak");
                let _ = fs::copy(path, backup);
                Config::default()
            }
        },
        Err(_) => Config::default(),
    }
}

pub fn save(cfg: &Config) -> std::io::Result<()> {
    save_to(&config_path(), cfg)
}

pub fn save_to(path: &Path, cfg: &Config) -> std::io::Result<()> {
    let mut cfg = cfg.clone();
    cfg.validate();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = cfg.to_toml();
    if text.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "could not serialize config"));
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let mut cfg = Config::default();
        cfg.validate();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn roundtrip() {
        let mut cfg = Config::default();
        cfg.overlay.x = Some(-200);
        cfg.overlay.y = Some(40);
        cfg.audio.device = "Mic".into();
        let back = Config::from_toml(&cfg.to_toml()).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn language_roundtrips() {
        assert_eq!(Config::default().language, Language::English);
        for (lang, code) in [(Language::English, "en"), (Language::Indonesian, "id")] {
            let cfg = Config { language: lang, ..Config::default() };
            let text = cfg.to_toml();
            assert!(text.contains(&format!("language = \"{code}\"")), "{text}");
            assert_eq!(Config::from_toml(&text).unwrap().language, lang);
        }
    }

    #[test]
    fn partial_config_uses_defaults() {
        let cfg = Config::from_toml("[overlay]\nsize = 400\n").unwrap();
        assert_eq!(cfg.language, Language::English);
        assert_eq!(cfg.overlay.size, 400);
        assert_eq!(cfg.overlay.opacity, 1.0);
        assert_eq!(cfg.hotkeys.toggle_overlay, "Ctrl+Alt+O");
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let cfg = Config::from_toml(
            r#"
log_level = "loud"
[overlay]
size = 99999
scale = 10.0
opacity = 0.0
x = 5
[character]
idle_timeout_secs = 0.0
animation_speed = nan
[audio]
sensitivity = 100.0
noise_gate = -1.0
mouth_min = 3
mouth_max = 2
[performance]
max_fps = 500
idle_fps = 0
"#,
        )
        .unwrap();
        assert_eq!(cfg.log_level, "info");
        assert_eq!(cfg.overlay.size, 1024);
        assert_eq!(cfg.overlay.scale, 2.0);
        assert_eq!(cfg.overlay.opacity, 0.1);
        assert_eq!(cfg.overlay.x, None);
        assert_eq!(cfg.character.idle_timeout_secs, 5.0);
        assert_eq!(cfg.character.animation_speed, 1.0);
        assert_eq!(cfg.audio.sensitivity, 20.0);
        assert_eq!(cfg.audio.noise_gate, 0.0);
        assert_eq!(cfg.audio.mouth_max, 2);
        assert_eq!(cfg.audio.mouth_min, 2);
        assert_eq!(cfg.performance.max_fps, 60);
        assert_eq!(cfg.performance.idle_fps, 1);
    }

    #[test]
    fn locked_desk_modes_fall_back_to_keyboard() {
        for mode in PropMode::ALL {
            let mut cfg = Config::default();
            cfg.character.prop = mode;
            cfg.validate();
            let expected = if mode.is_locked() { PropMode::Keyboard } else { mode };
            assert_eq!(cfg.character.prop, expected);
        }
    }

    #[test]
    fn hotkeys_are_normalized_or_reset() {
        let cfg = Config::from_toml(
            "[hotkeys]\ntoggle_overlay = \"alt+ctrl+p\"\ntoggle_click_through = \"nonsense\"\ntoggle_microphone = \"\"\n",
        )
        .unwrap();
        assert_eq!(cfg.hotkeys.toggle_overlay, "Ctrl+Alt+P");
        assert_eq!(cfg.hotkeys.toggle_click_through, "Ctrl+Alt+C");
        assert_eq!(cfg.hotkeys.toggle_microphone, "");
    }

    #[test]
    fn power_saving_limits_fps() {
        let p = PerformanceConfig {
            power_saving: true,
            ..Default::default()
        };
        assert_eq!(p.effective_max_fps(), 30);
        assert_eq!(p.effective_idle_fps(), 2);
    }

    #[test]
    fn save_and_load_file() {
        let dir = std::env::temp_dir().join(format!("boop-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let mut cfg = Config::default();
        cfg.overlay.click_through = true;
        save_to(&path, &cfg).unwrap();
        save_to(&path, &cfg).unwrap();
        assert_eq!(load_from(&path), cfg);
        fs::write(&path, "this is [not toml").unwrap();
        assert_eq!(load_from(&path), Config::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn config_path_is_in_appdata() {
        let p = config_path();
        assert!(p.ends_with(Path::new("boop").join("config.toml")));
    }
}
