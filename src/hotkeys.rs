//! Configurable global hotkeys with conflict detection.

use std::fmt;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};

use crate::config::HotkeyConfig;
use crate::i18n::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    ToggleOverlay,
    ToggleClickThrough,
    ToggleMicrophone,
    CycleAnimation,
    CycleMode,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 5] = [
        HotkeyAction::ToggleOverlay,
        HotkeyAction::ToggleClickThrough,
        HotkeyAction::ToggleMicrophone,
        HotkeyAction::CycleAnimation,
        HotkeyAction::CycleMode,
    ];

    /// Whether this action can currently be used.
    pub fn available(self) -> bool {
        self != HotkeyAction::CycleMode || crate::animation::EXTRA_MODES_ENABLED
    }

    pub fn id(self) -> i32 {
        match self {
            HotkeyAction::ToggleOverlay => 1,
            HotkeyAction::ToggleClickThrough => 2,
            HotkeyAction::ToggleMicrophone => 3,
            HotkeyAction::CycleAnimation => 4,
            HotkeyAction::CycleMode => 5,
        }
    }

    pub fn from_id(id: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn label(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            HotkeyAction::ToggleOverlay => s.action_toggle_overlay,
            HotkeyAction::ToggleClickThrough => s.action_toggle_click_through,
            HotkeyAction::ToggleMicrophone => s.action_toggle_microphone,
            HotkeyAction::CycleAnimation => s.action_cycle_animation,
            HotkeyAction::CycleMode => s.action_cycle_mode,
        }
    }

    pub fn binding(self, cfg: &HotkeyConfig) -> &str {
        match self {
            HotkeyAction::ToggleOverlay => &cfg.toggle_overlay,
            HotkeyAction::ToggleClickThrough => &cfg.toggle_click_through,
            HotkeyAction::ToggleMicrophone => &cfg.toggle_microphone,
            HotkeyAction::CycleAnimation => &cfg.cycle_animation,
            HotkeyAction::CycleMode => &cfg.cycle_mode,
        }
    }

    pub fn binding_mut(self, cfg: &mut HotkeyConfig) -> &mut String {
        match self {
            HotkeyAction::ToggleOverlay => &mut cfg.toggle_overlay,
            HotkeyAction::ToggleClickThrough => &mut cfg.toggle_click_through,
            HotkeyAction::ToggleMicrophone => &mut cfg.toggle_microphone,
            HotkeyAction::CycleAnimation => &mut cfg.cycle_animation,
            HotkeyAction::CycleMode => &mut cfg.cycle_mode,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    Empty,
    UnknownKey(String),
    MissingKey,
    MultipleKeys,
    MissingModifier,
}

impl HotkeyError {
    pub fn message(&self, lang: Language) -> String {
        let s = lang.strings();
        match self {
            HotkeyError::Empty => s.hotkey_empty.into(),
            HotkeyError::UnknownKey(k) => lang.unknown_key(k),
            HotkeyError::MissingKey => s.hotkey_missing_key.into(),
            HotkeyError::MultipleKeys => s.hotkey_multiple_keys.into(),
            HotkeyError::MissingModifier => s.hotkey_missing_modifier.into(),
        }
    }
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(Language::English))
    }
}

/// A problem with a binding, localized when it is displayed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyIssue {
    Invalid(HotkeyError),
    Unsupported,
    Conflict(HotkeyAction),
    Taken(Hotkey, HotkeyAction),
    InUse,
}

impl HotkeyIssue {
    pub fn message(&self, lang: Language) -> String {
        let s = lang.strings();
        match self {
            HotkeyIssue::Invalid(e) => e.message(lang),
            HotkeyIssue::Unsupported => s.hotkey_unsupported.into(),
            HotkeyIssue::Conflict(other) => lang.hotkey_conflict(other.label(lang)),
            HotkeyIssue::Taken(hk, other) => lang.hotkey_taken(hk, other.label(lang)),
            HotkeyIssue::InUse => s.hotkey_in_use.into(),
        }
    }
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
];

fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &s[prefix.len()..])
}

fn parse_key(token: &str) -> Option<u32> {
    let bytes = token.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        return Some(bytes[0].to_ascii_uppercase() as u32);
    }
    if let Some(n) = strip_prefix_ignore_case(token, "F").and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    if let Some(n) = strip_prefix_ignore_case(token, "NUM").and_then(|n| n.parse::<u32>().ok()) {
        if n <= 9 {
            return Some(0x60 + n);
        }
    }
    for (alias, vk) in [("ESCAPE", 0x1B), ("RETURN", 0x0D), ("DEL", 0x2E), ("INS", 0x2D)] {
        if token.eq_ignore_ascii_case(alias) {
            return Some(vk);
        }
    }
    NAMED_KEYS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(token))
        .map(|(_, vk)| *vk)
}

pub fn key_name(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some((vk as u8 as char).to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x70 + 1)),
        0x60..=0x69 => Some(format!("Num{}", vk - 0x60)),
        _ => NAMED_KEYS
            .iter()
            .find(|(_, k)| *k == vk)
            .map(|(n, _)| (*n).to_string()),
    }
}

impl Hotkey {
    pub fn parse(text: &str) -> Result<Self, HotkeyError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(HotkeyError::Empty);
        }
        let mut hk = Hotkey {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            vk: 0,
        };
        let mut key = None;
        for raw in text.split('+') {
            let token = raw.trim();
            if token.is_empty() {
                return Err(HotkeyError::UnknownKey("+".into()));
            }
            let is = |names: &[&str]| names.iter().any(|n| token.eq_ignore_ascii_case(n));
            if is(&["ctrl", "control", "ctl"]) {
                hk.ctrl = true;
            } else if is(&["alt", "menu"]) {
                hk.alt = true;
            } else if is(&["shift"]) {
                hk.shift = true;
            } else if is(&["win", "super", "meta", "windows"]) {
                hk.win = true;
            } else {
                let vk = parse_key(token).ok_or_else(|| HotkeyError::UnknownKey(token.into()))?;
                if key.replace(vk).is_some() {
                    return Err(HotkeyError::MultipleKeys);
                }
            }
        }
        hk.vk = key.ok_or(HotkeyError::MissingKey)?;
        let is_function = (0x70..=0x87).contains(&hk.vk);
        if !(hk.ctrl || hk.alt || hk.shift || hk.win) && !is_function {
            return Err(HotkeyError::MissingModifier);
        }
        Ok(hk)
    }

    fn modifiers(&self) -> u32 {
        let mut m = MOD_NOREPEAT;
        if self.ctrl {
            m |= MOD_CONTROL;
        }
        if self.alt {
            m |= MOD_ALT;
        }
        if self.shift {
            m |= MOD_SHIFT;
        }
        if self.win {
            m |= MOD_WIN;
        }
        m
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.win {
            parts.push("Win".into());
        }
        parts.push(key_name(self.vk).unwrap_or_else(|| format!("0x{:X}", self.vk)));
        write!(f, "{}", parts.join("+"))
    }
}

/// Returns pairs of actions that share the same key combination.
pub fn find_conflicts(cfg: &HotkeyConfig) -> Vec<(HotkeyAction, HotkeyAction)> {
    let parsed: Vec<(HotkeyAction, Hotkey)> = HotkeyAction::ALL
        .into_iter()
        .filter(|a| a.available())
        .filter_map(|a| Hotkey::parse(a.binding(cfg)).ok().map(|h| (a, h)))
        .collect();
    let mut out = Vec::new();
    for (i, (a, ha)) in parsed.iter().enumerate() {
        for (b, hb) in &parsed[i + 1..] {
            if ha == hb {
                out.push((*a, *b));
            }
        }
    }
    out
}

/// Check whether `candidate` for `action` collides with another binding.
pub fn conflict_for(cfg: &HotkeyConfig, action: HotkeyAction, candidate: Hotkey) -> Option<HotkeyAction> {
    HotkeyAction::ALL
        .into_iter()
        .filter(|a| *a != action && a.available())
        .find(|a| Hotkey::parse(a.binding(cfg)).ok() == Some(candidate))
}

/// Decide which bindings will be registered. The first occurrence of a duplicate wins.
pub fn plan(cfg: &HotkeyConfig) -> (Vec<(HotkeyAction, Hotkey)>, Vec<(HotkeyAction, HotkeyIssue)>) {
    let mut ok: Vec<(HotkeyAction, Hotkey)> = Vec::new();
    let mut errors = Vec::new();
    if !cfg.enabled {
        return (ok, errors);
    }
    for action in HotkeyAction::ALL {
        let text = action.binding(cfg);
        if !action.available() || text.trim().is_empty() {
            continue;
        }
        match Hotkey::parse(text) {
            Ok(hk) => {
                if let Some((other, _)) = ok.iter().find(|(_, h)| *h == hk) {
                    errors.push((action, HotkeyIssue::Conflict(*other)));
                } else {
                    ok.push((action, hk));
                }
            }
            Err(e) => errors.push((action, HotkeyIssue::Invalid(e))),
        }
    }
    (ok, errors)
}

pub struct HotkeyManager {
    hwnd: HWND,
    registered: Vec<HotkeyAction>,
    errors: Vec<(HotkeyAction, HotkeyIssue)>,
}

impl HotkeyManager {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            registered: Vec::new(),
            errors: Vec::new(),
        }
    }

    pub fn apply(&mut self, cfg: &HotkeyConfig) {
        self.clear();
        let (bindings, mut errors) = plan(cfg);
        for (action, hk) in bindings {
            let res = unsafe { RegisterHotKey(self.hwnd, action.id(), hk.modifiers(), hk.vk) };
            if res != 0 {
                self.registered.push(action);
            } else {
                tracing::warn!("hotkey {} could not be registered", action.id());
                errors.push((action, HotkeyIssue::InUse));
            }
        }
        self.errors = errors;
    }

    pub fn clear(&mut self) {
        for action in self.registered.drain(..) {
            unsafe { UnregisterHotKey(self.hwnd, action.id()) };
        }
        self.errors.clear();
    }

    pub fn errors(&self) -> &[(HotkeyAction, HotkeyIssue)] {
        &self.errors
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn available_count() -> usize {
        HotkeyAction::ALL.into_iter().filter(|a| a.available()).count()
    }

    #[test]
    fn parses_defaults() {
        let cfg = HotkeyConfig::default();
        for a in HotkeyAction::ALL {
            let hk = Hotkey::parse(a.binding(&cfg)).unwrap();
            assert!(hk.ctrl && hk.alt && !hk.shift && !hk.win);
            assert_eq!(hk.to_string(), a.binding(&cfg));
        }
        assert!(find_conflicts(&cfg).is_empty());
        let (ok, err) = plan(&cfg);
        assert_eq!(ok.len(), available_count());
        assert!(err.is_empty());
    }

    #[test]
    fn rejects_invalid() {
        assert_eq!(Hotkey::parse(""), Err(HotkeyError::Empty));
        assert_eq!(Hotkey::parse("O"), Err(HotkeyError::MissingModifier));
        assert_eq!(Hotkey::parse("Ctrl+Alt"), Err(HotkeyError::MissingKey));
        assert_eq!(Hotkey::parse("Ctrl+A+B"), Err(HotkeyError::MultipleKeys));
        assert!(matches!(Hotkey::parse("Ctrl+Foo"), Err(HotkeyError::UnknownKey(_))));
        assert!(Hotkey::parse("F9").is_ok());
        assert!(Hotkey::parse("Ctrl++").is_err());
    }

    #[test]
    fn detects_conflicts_regardless_of_spelling() {
        let mut cfg = HotkeyConfig::default();
        cfg.toggle_microphone = "alt + control + o".into();
        assert_eq!(
            find_conflicts(&cfg),
            vec![(HotkeyAction::ToggleOverlay, HotkeyAction::ToggleMicrophone)]
        );
        let (ok, err) = plan(&cfg);
        assert_eq!(ok.len(), available_count() - 1);
        assert_eq!(err.len(), 1);
        assert_eq!(err[0].0, HotkeyAction::ToggleMicrophone);
    }

    #[test]
    fn conflict_for_ignores_self() {
        let cfg = HotkeyConfig::default();
        let o = Hotkey::parse("Ctrl+Alt+O").unwrap();
        assert_eq!(conflict_for(&cfg, HotkeyAction::ToggleOverlay, o), None);
        assert_eq!(
            conflict_for(&cfg, HotkeyAction::CycleAnimation, o),
            Some(HotkeyAction::ToggleOverlay)
        );
    }

    #[test]
    fn disabled_and_empty_bindings() {
        let mut cfg = HotkeyConfig::default();
        cfg.toggle_overlay.clear();
        cfg.toggle_click_through.clear();
        assert!(find_conflicts(&cfg).is_empty());
        assert_eq!(plan(&cfg).0.len(), available_count() - 2);
        cfg.enabled = false;
        assert!(plan(&cfg).0.is_empty());
    }

    #[test]
    fn ids_roundtrip() {
        for a in HotkeyAction::ALL {
            assert_eq!(HotkeyAction::from_id(a.id()), Some(a));
        }
        assert_eq!(HotkeyAction::from_id(99), None);
    }
}
