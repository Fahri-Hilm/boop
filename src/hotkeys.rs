//! Configurable global hotkeys with conflict detection.

use std::fmt;

use crate::config::HotkeyConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    ToggleOverlay,
    ToggleClickThrough,
    ToggleMicrophone,
    CycleAnimation,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 4] = [
        HotkeyAction::ToggleOverlay,
        HotkeyAction::ToggleClickThrough,
        HotkeyAction::ToggleMicrophone,
        HotkeyAction::CycleAnimation,
    ];

    pub fn id(self) -> i32 {
        match self {
            HotkeyAction::ToggleOverlay => 1,
            HotkeyAction::ToggleClickThrough => 2,
            HotkeyAction::ToggleMicrophone => 3,
            HotkeyAction::CycleAnimation => 4,
        }
    }

    pub fn from_id(id: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            HotkeyAction::ToggleOverlay => "Tampilkan/sembunyikan overlay",
            HotkeyAction::ToggleClickThrough => "Aktif/nonaktifkan tembus klik",
            HotkeyAction::ToggleMicrophone => "Aktif/nonaktifkan mikrofon",
            HotkeyAction::CycleAnimation => "Ganti mode animasi",
        }
    }

    pub fn default_binding(self) -> &'static str {
        match self {
            HotkeyAction::ToggleOverlay => "Ctrl+Alt+O",
            HotkeyAction::ToggleClickThrough => "Ctrl+Alt+C",
            HotkeyAction::ToggleMicrophone => "Ctrl+Alt+M",
            HotkeyAction::CycleAnimation => "Ctrl+Alt+A",
        }
    }

    pub fn binding(self, cfg: &HotkeyConfig) -> &str {
        match self {
            HotkeyAction::ToggleOverlay => &cfg.toggle_overlay,
            HotkeyAction::ToggleClickThrough => &cfg.toggle_click_through,
            HotkeyAction::ToggleMicrophone => &cfg.toggle_microphone,
            HotkeyAction::CycleAnimation => &cfg.cycle_animation,
        }
    }

    pub fn binding_mut(self, cfg: &mut HotkeyConfig) -> &mut String {
        match self {
            HotkeyAction::ToggleOverlay => &mut cfg.toggle_overlay,
            HotkeyAction::ToggleClickThrough => &mut cfg.toggle_click_through,
            HotkeyAction::ToggleMicrophone => &mut cfg.toggle_microphone,
            HotkeyAction::CycleAnimation => &mut cfg.cycle_animation,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Modifiers {
    pub fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.win
    }

    /// Win32 MOD_* bit flags.
    pub fn win32_flags(self) -> u32 {
        let mut f = 0;
        if self.alt {
            f |= 0x1;
        }
        if self.ctrl {
            f |= 0x2;
        }
        if self.shift {
            f |= 0x4;
        }
        if self.win {
            f |= 0x8;
        }
        f
    }
}

/// A parsed key combination. `vk` is a Windows virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub mods: Modifiers,
    pub vk: u32,
}

const NAMED_KEYS: &[(&str, u32)] = &[
    ("Space", 0x20),
    ("Enter", 0x0D),
    ("Tab", 0x09),
    ("Esc", 0x1B),
    ("Backspace", 0x08),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Pause", 0x13),
    ("Minus", 0xBD),
    ("Equals", 0xBB),
    ("Comma", 0xBC),
    ("Period", 0xBE),
    ("Slash", 0xBF),
    ("Semicolon", 0xBA),
    ("Quote", 0xDE),
    ("Backquote", 0xC0),
    ("LeftBracket", 0xDB),
    ("RightBracket", 0xDD),
    ("Backslash", 0xDC),
];

const ALIASES: &[(&str, &str)] = &[
    ("return", "Enter"),
    ("escape", "Esc"),
    ("ins", "Insert"),
    ("del", "Delete"),
    ("pgup", "PageUp"),
    ("pgdn", "PageDown"),
    ("arrowleft", "Left"),
    ("arrowup", "Up"),
    ("arrowright", "Right"),
    ("arrowdown", "Down"),
    ("-", "Minus"),
    ("=", "Equals"),
    (",", "Comma"),
    (".", "Period"),
    ("/", "Slash"),
    (";", "Semicolon"),
    ("'", "Quote"),
    ("`", "Backquote"),
    ("[", "LeftBracket"),
    ("]", "RightBracket"),
    ("\\", "Backslash"),
];

fn parse_key(token: &str) -> Option<u32> {
    let lower = token.to_ascii_lowercase();
    let mut chars = lower.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as u32);
        }
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|s| s.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    if let Some(n) = lower
        .strip_prefix("numpad")
        .or_else(|| lower.strip_prefix("num"))
        .and_then(|s| s.parse::<u32>().ok())
    {
        if n <= 9 {
            return Some(0x60 + n);
        }
    }
    let canonical = ALIASES
        .iter()
        .find(|(a, _)| *a == lower)
        .map(|(_, c)| *c)
        .unwrap_or(token);
    NAMED_KEYS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(canonical))
        .map(|(_, vk)| *vk)
}

fn key_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).map(String::from).unwrap_or_default(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x60..=0x69 => format!("Numpad{}", vk - 0x60),
        _ => NAMED_KEYS
            .iter()
            .find(|(_, v)| *v == vk)
            .map(|(n, _)| (*n).to_string())
            .unwrap_or_else(|| format!("0x{vk:02X}")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    Empty,
    UnknownKey(String),
    MissingKey,
    MultipleKeys,
    NeedsModifier,
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HotkeyError::Empty => write!(f, "Pintasan kosong"),
            HotkeyError::UnknownKey(k) => write!(f, "Tombol tidak dikenal: {k}"),
            HotkeyError::MissingKey => write!(f, "Tambahkan satu tombol utama"),
            HotkeyError::MultipleKeys => write!(f, "Hanya satu tombol utama yang diizinkan"),
            HotkeyError::NeedsModifier => write!(f, "Gunakan Ctrl, Alt, Shift, atau Win"),
        }
    }
}

impl Hotkey {
    pub fn parse(text: &str) -> Result<Hotkey, HotkeyError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(HotkeyError::Empty);
        }
        let mut mods = Modifiers::default();
        let mut key = None;
        for raw in text.split('+') {
            let token = raw.trim();
            if token.is_empty() {
                return Err(HotkeyError::MissingKey);
            }
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "ctl" => mods.ctrl = true,
                "alt" | "option" => mods.alt = true,
                "shift" => mods.shift = true,
                "win" | "windows" | "super" | "meta" => mods.win = true,
                _ => {
                    let vk = parse_key(token)
                        .ok_or_else(|| HotkeyError::UnknownKey(token.to_string()))?;
                    if key.replace(vk).is_some() {
                        return Err(HotkeyError::MultipleKeys);
                    }
                }
            }
        }
        let vk = key.ok_or(HotkeyError::MissingKey)?;
        let is_function = (0x70..=0x87).contains(&vk);
        if !mods.any() && !is_function {
            return Err(HotkeyError::NeedsModifier);
        }
        Ok(Hotkey { mods, vk })
    }

    pub fn is_reserved(self) -> bool {
        const RESERVED: &[&str] = &[
            "Ctrl+Alt+Delete",
            "Alt+Tab",
            "Alt+F4",
            "Alt+Esc",
            "Ctrl+Esc",
            "Ctrl+Shift+Esc",
            "Win+L",
            "Win+D",
            "Win+E",
            "Win+R",
            "Win+Tab",
        ];
        RESERVED.iter().any(|r| Hotkey::parse(r).ok() == Some(self))
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.mods.ctrl {
            write!(f, "Ctrl+")?;
        }
        if self.mods.alt {
            write!(f, "Alt+")?;
        }
        if self.mods.shift {
            write!(f, "Shift+")?;
        }
        if self.mods.win {
            write!(f, "Win+")?;
        }
        write!(f, "{}", key_name(self.vk))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictKind {
    Invalid(HotkeyError),
    Duplicate(HotkeyAction),
    Reserved,
    InUseBySystem,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyConflict {
    pub action: HotkeyAction,
    pub kind: ConflictKind,
}

impl HotkeyConflict {
    pub fn message(&self) -> String {
        match &self.kind {
            ConflictKind::Invalid(e) => e.to_string(),
            ConflictKind::Duplicate(other) => format!("Bentrok dengan \"{}\"", other.label()),
            ConflictKind::Reserved => "Kombinasi ini dicadangkan oleh Windows".to_string(),
            ConflictKind::InUseBySystem => "Sudah dipakai aplikasi lain".to_string(),
        }
    }
}

/// Result of validating a whole hotkey configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HotkeyPlan {
    pub bindings: Vec<(HotkeyAction, Hotkey)>,
    pub conflicts: Vec<HotkeyConflict>,
}

/// Validate bindings. Empty bindings are treated as disabled.
/// When two actions share a combination, the first one keeps it.
pub fn plan(cfg: &HotkeyConfig) -> HotkeyPlan {
    let mut out = HotkeyPlan::default();
    for action in HotkeyAction::ALL {
        let text = action.binding(cfg).trim();
        if text.is_empty() {
            continue;
        }
        match Hotkey::parse(text) {
            Err(e) => out.conflicts.push(HotkeyConflict {
                action,
                kind: ConflictKind::Invalid(e),
            }),
            Ok(hk) if hk.is_reserved() => out.conflicts.push(HotkeyConflict {
                action,
                kind: ConflictKind::Reserved,
            }),
            Ok(hk) => {
                if let Some((other, _)) = out.bindings.iter().find(|(_, b)| *b == hk) {
                    out.conflicts.push(HotkeyConflict {
                        action,
                        kind: ConflictKind::Duplicate(*other),
                    });
                } else {
                    out.bindings.push((action, hk));
                }
            }
        }
    }
    out
}

pub fn detect_conflicts(cfg: &HotkeyConfig) -> Vec<HotkeyConflict> {
    plan(cfg).conflicts
}

#[cfg(windows)]
pub use platform::HotkeyManager;

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT,
    };

    pub struct HotkeyManager {
        hwnd: HWND,
        registered: Vec<HotkeyAction>,
        conflicts: Vec<HotkeyConflict>,
    }

    impl HotkeyManager {
        pub fn new(hwnd: HWND) -> Self {
            Self {
                hwnd,
                registered: Vec::new(),
                conflicts: Vec::new(),
            }
        }

        pub fn apply(&mut self, cfg: &HotkeyConfig) {
            self.clear();
            let plan = plan(cfg);
            self.conflicts = plan.conflicts;
            if !cfg.enabled {
                return;
            }
            for (action, hk) in plan.bindings {
                let ok = unsafe {
                    RegisterHotKey(
                        self.hwnd,
                        action.id(),
                        hk.mods.win32_flags() | MOD_NOREPEAT,
                        hk.vk,
                    )
                };
                if ok != 0 {
                    self.registered.push(action);
                } else {
                    tracing::warn!("hotkey {hk} for {action:?} could not be registered");
                    self.conflicts.push(HotkeyConflict {
                        action,
                        kind: ConflictKind::InUseBySystem,
                    });
                }
            }
        }

        pub fn conflicts(&self) -> &[HotkeyConflict] {
            &self.conflicts
        }

        pub fn clear(&mut self) {
            for action in self.registered.drain(..) {
                unsafe { UnregisterHotKey(self.hwnd, action.id()) };
            }
        }
    }

    impl Drop for HotkeyManager {
        fn drop(&mut self) {
            self.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_no_conflicts() {
        let cfg = HotkeyConfig::default();
        let p = plan(&cfg);
        assert!(p.conflicts.is_empty());
        assert_eq!(p.bindings.len(), 4);
        assert_eq!(cfg.toggle_overlay, "Ctrl+Alt+O");
        assert_eq!(cfg.toggle_click_through, "Ctrl+Alt+C");
        assert_eq!(cfg.toggle_microphone, "Ctrl+Alt+M");
        assert_eq!(cfg.cycle_animation, "Ctrl+Alt+A");
    }

    #[test]
    fn parsing_is_order_and_case_insensitive() {
        let a = Hotkey::parse("alt + control + o").unwrap();
        let b = Hotkey::parse("Ctrl+Alt+O").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.to_string(), "Ctrl+Alt+O");
        assert_eq!(a.vk, 'O' as u32);
        assert_eq!(a.mods.win32_flags(), 0x3);
    }

    #[test]
    fn duplicate_binding_is_a_conflict() {
        let mut cfg = HotkeyConfig::default();
        cfg.toggle_microphone = "Alt+Ctrl+o".into();
        let c = detect_conflicts(&cfg);
        assert_eq!(
            c,
            vec![HotkeyConflict {
                action: HotkeyAction::ToggleMicrophone,
                kind: ConflictKind::Duplicate(HotkeyAction::ToggleOverlay),
            }]
        );
        assert_eq!(plan(&cfg).bindings.len(), 3);
    }

    #[test]
    fn reserved_and_invalid_bindings_are_reported() {
        let mut cfg = HotkeyConfig::default();
        cfg.toggle_overlay = "Alt+F4".into();
        cfg.toggle_click_through = "C".into();
        cfg.toggle_microphone = "Ctrl+Banana".into();
        cfg.cycle_animation = String::new();
        let p = plan(&cfg);
        assert!(p.bindings.is_empty());
        assert_eq!(p.conflicts.len(), 3);
        assert_eq!(p.conflicts[0].kind, ConflictKind::Reserved);
        assert_eq!(
            p.conflicts[1].kind,
            ConflictKind::Invalid(HotkeyError::NeedsModifier)
        );
    }

    #[test]
    fn function_keys_round_trip() {
        for s in ["F9", "Shift+F12", "Win+Space", "Ctrl+Numpad3", "Alt+PageUp"] {
            assert_eq!(Hotkey::parse(s).unwrap().to_string(), s);
        }
        assert_eq!(Hotkey::parse("Ctrl+Alt"), Err(HotkeyError::MissingKey));
        assert_eq!(Hotkey::parse("Ctrl+A+B"), Err(HotkeyError::MultipleKeys));
    }
}
