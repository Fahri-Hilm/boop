//! egui settings window. Created on demand and released when closed.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::animation::AnimationOverride;
use crate::audio::{AudioLevels, AudioStatus};
use crate::behavior::State;
use crate::config::{Backdrop, Config, HotkeyConfig, OverlayConfig};
use crate::hotkeys::{self, Hotkey, HotkeyAction, HotkeyIssue};
use crate::i18n::Language;
use crate::overlay::{default_position, monitor_for, Monitor, Rect};
use crate::ui_backend::{self, FrameInput, KeyCapture};

mod theme {
    use egui::Color32;
    pub const BG: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1E);
    pub const PANEL: Color32 = Color32::from_rgb(0x25, 0x25, 0x28);
    pub const CARD: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x30);
    pub const RAISED: Color32 = Color32::from_rgb(0x38, 0x37, 0x3A);
    pub const SUNKEN: Color32 = Color32::from_rgb(0x16, 0x16, 0x18);
    pub const TEXT: Color32 = Color32::from_rgb(0xEE, 0xE8, 0xDC);
    pub const MUTED: Color32 = Color32::from_rgb(0xA8, 0xA0, 0x94);
    pub const WOOD: Color32 = Color32::from_rgb(0x8B, 0x5E, 0x3C);
    pub const WOOD_DARK: Color32 = Color32::from_rgb(0x5A, 0x3D, 0x28);
    pub const WOOD_LIGHT: Color32 = Color32::from_rgb(0xA8, 0x76, 0x4E);
    pub const GOLD: Color32 = Color32::from_rgb(0xD4, 0xAF, 0x37);
    pub const GOLD_SOFT: Color32 = Color32::from_rgb(0xE6, 0xC9, 0x6A);
    pub const GOOD: Color32 = Color32::from_rgb(0x8F, 0xB5, 0x73);
    pub const BAD: Color32 = Color32::from_rgb(0xD9, 0x6B, 0x5A);
}

#[derive(Debug, Clone, Default)]
pub struct PerfStats {
    pub cpu: f32,
    pub ram_mb: f32,
    pub fps: f32,
    pub tick_hz: f32,
    pub frame_ms: f32,
    pub target_fps: u32,
}

#[derive(Debug, Clone)]
pub struct Status {
    pub state: State,
    pub audio: AudioStatus,
    pub levels: AudioLevels,
    pub mouth: u8,
    pub devices: Vec<String>,
    pub monitors: Vec<Monitor>,
    pub position: (i32, i32),
    pub keyboard_on: bool,
    pub mouse_on: bool,
    pub hotkey_errors: Vec<(HotkeyAction, HotkeyIssue)>,
    pub perf: PerfStats,
    pub preview: bool,
    pub mouse_range: f32,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            state: State::Idle,
            audio: AudioStatus::Disabled,
            levels: AudioLevels::default(),
            mouth: 0,
            devices: Vec::new(),
            monitors: Vec::new(),
            position: (0, 0),
            keyboard_on: false,
            mouse_on: false,
            hotkey_errors: Vec::new(),
            perf: PerfStats::default(),
            preview: false,
            mouse_range: 24.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiCommand {
    RefreshDevices,
    SetPreview(bool),
    SuspendHotkeys(bool),
    Quit,
}

pub struct Bridge {
    pub config: Config,
    /// Set when the UI changed `config`.
    pub ui_dirty: bool,
    pub status: Status,
    pub commands: Vec<UiCommand>,
}

pub type SharedBridge = Arc<Mutex<Bridge>>;

pub fn lock(b: &SharedBridge) -> MutexGuard<'_, Bridge> {
    b.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct SettingsWindow {
    thread: Option<JoinHandle<()>>,
    hwnd: Arc<AtomicIsize>,
    done: Arc<AtomicBool>,
    bridge: SharedBridge,
}

impl SettingsWindow {
    pub fn open(
        config: Config,
        status: Status,
        icon: isize,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let bridge = Arc::new(Mutex::new(Bridge {
            config,
            ui_dirty: false,
            status,
            commands: Vec::new(),
        }));
        let hwnd = Arc::new(AtomicIsize::new(0));
        let done = Arc::new(AtomicBool::new(false));
        let (b, h, d) = (bridge.clone(), hwnd.clone(), done.clone());
        let thread = std::thread::Builder::new()
            .name("boop-settings".into())
            .spawn(move || {
                let wake = Arc::new(wake);
                let w2 = wake.clone();
                let h2 = h.clone();
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut app = SettingsApp::new(b, w2);
                    ui_backend::run_window(
                        icon,
                        theme::BG,
                        move |hw| h2.store(hw, Ordering::Release),
                        apply_theme,
                        move |ctx, input| app.frame(ctx, input),
                    )
                }));
                match result {
                    Ok(Err(e)) => tracing::error!("settings window failed: {}", e),
                    Err(_) => tracing::error!("settings window panicked"),
                    Ok(Ok(())) => {}
                }
                h.store(0, Ordering::Release);
                d.store(true, Ordering::Release);
                wake();
            })
            .ok();
        if thread.is_none() {
            done.store(true, Ordering::Release);
        }
        Self { thread, hwnd, done, bridge }
    }

    pub fn is_closed(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    pub fn bridge(&self) -> &SharedBridge {
        &self.bridge
    }

    fn post(&self, msg: u32) {
        let h = self.hwnd.load(Ordering::Acquire);
        if h != 0 {
            unsafe { PostMessageW(h as HWND, msg, 0, 0) };
        }
    }

    pub fn focus(&self) {
        self.post(ui_backend::WM_UI_FOCUS);
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        if let Some(t) = self.thread.take() {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !t.is_finished() && std::time::Instant::now() < deadline {
                self.post(ui_backend::WM_UI_CLOSE);
                std::thread::sleep(Duration::from_millis(10));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }
}

pub fn apply_theme(ctx: &egui::Context) {
    use theme::*;
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0_f32, WOOD);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = SUNKEN;
    v.faint_bg_color = CARD;
    v.code_bg_color = SUNKEN;
    v.hyperlink_color = GOLD_SOFT;
    v.warn_fg_color = GOLD_SOFT;
    v.error_fg_color = BAD;
    v.selection.bg_fill = WOOD;
    v.selection.stroke = Stroke::new(1.0_f32, GOLD_SOFT);
    v.slider_trailing_fill = true;

    let r = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, WOOD_DARK);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.noninteractive.corner_radius = r;
    w.inactive.bg_fill = RAISED;
    w.inactive.weak_bg_fill = RAISED;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, WOOD_DARK);
    w.inactive.fg_stroke = Stroke::new(1.5_f32, TEXT);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = WOOD_DARK;
    w.hovered.weak_bg_fill = WOOD_DARK;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, GOLD);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, TEXT);
    w.hovered.corner_radius = r;
    w.active.bg_fill = WOOD;
    w.active.weak_bg_fill = WOOD;
    w.active.bg_stroke = Stroke::new(1.0_f32, GOLD_SOFT);
    w.active.fg_stroke = Stroke::new(1.5_f32, TEXT);
    w.active.corner_radius = r;
    w.open.bg_fill = WOOD_DARK;
    w.open.weak_bg_fill = WOOD_DARK;
    w.open.bg_stroke = Stroke::new(1.0_f32, WOOD_LIGHT);
    w.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.open.corner_radius = r;

    style.visuals = v;
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.slider_width = 220.0;
    style.spacing.interact_size.y = 24.0;
    for (ts, font) in style.text_styles.iter_mut() {
        font.size = match ts {
            egui::TextStyle::Heading => 20.0,
            egui::TextStyle::Small => 11.5,
            egui::TextStyle::Monospace => 13.0,
            _ => 14.0,
        };
    }
    ctx.set_style(style);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Dashboard,
    Character,
    Input,
    Audio,
    Overlay,
    Performance,
}

impl Tab {
    const ALL: [Tab; 6] = [Tab::Dashboard, Tab::Character, Tab::Input, Tab::Audio, Tab::Overlay, Tab::Performance];

    fn label(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            Tab::Dashboard => s.tab_dashboard,
            Tab::Character => s.tab_character,
            Tab::Input => s.tab_input,
            Tab::Audio => s.tab_audio,
            Tab::Overlay => s.tab_overlay,
            Tab::Performance => s.tab_performance,
        }
    }
}

struct SettingsApp {
    bridge: SharedBridge,
    wake: Arc<dyn Fn() + Send + Sync>,
    tab: Tab,
    rebinding: Option<HotkeyAction>,
    hotkey_msg: Option<(HotkeyAction, HotkeyIssue)>,
}

fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0_f32, theme::WOOD_DARK))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).color(theme::GOLD).strong().size(15.0));
            ui.add_space(4.0);
            add(ui);
        });
    ui.add_space(10.0);
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::MUTED).small());
}

fn dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, color);
}

fn status_row(ui: &mut Ui, name: &str, value: impl Into<String>, ok: Option<bool>) {
    ui.horizontal(|ui| {
        dot(ui, match ok {
            Some(true) => theme::GOOD,
            Some(false) => theme::BAD,
            None => theme::MUTED,
        });
        ui.allocate_ui_with_layout(Vec2::new(120.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(120.0);
            ui.label(RichText::new(name).color(theme::MUTED));
        });
        ui.label(value.into());
    });
}

fn slider<N: egui::emath::Numeric>(ui: &mut Ui, label: &str, v: &mut N, range: std::ops::RangeInclusive<N>, suffix: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(170.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(170.0);
            ui.label(label);
        });
        ui.add(egui::Slider::new(v, range).suffix(suffix).custom_formatter(|n, _| {
            let s = format!("{n:.2}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }));
    });
}

fn toggle(ui: &mut Ui, v: &mut bool, label: &str) {
    ui.checkbox(v, label);
}

fn mic_active(cfg: &Config, st: &Status) -> bool {
    cfg.audio.enabled && !cfg.audio.muted && st.audio.is_running()
}

impl SettingsApp {
    fn new(bridge: SharedBridge, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { bridge, wake, tab: Tab::Dashboard, rebinding: None, hotkey_msg: None }
    }

    fn frame(&mut self, ctx: &egui::Context, input: FrameInput) -> (bool, Duration) {
        let (before, status) = {
            let b = lock(&self.bridge);
            (b.config.clone(), b.status.clone())
        };
        let mut cfg = before.clone();
        let mut cmds = Vec::new();

        for cap in input.captures {
            self.handle_capture(&mut cfg, cap, &mut cmds);
        }
        let lang = cfg.language;
        let s = lang.strings();

        egui::TopBottomPanel::top("header")
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin::symmetric(18, 12)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("boop").color(theme::GOLD).size(24.0).strong());
                    ui.label(RichText::new(s.by_author).color(theme::MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if mic_active(&cfg, &status) {
                            egui::Frame::new()
                                .fill(theme::WOOD_DARK)
                                .stroke(Stroke::new(1.0_f32, theme::GOLD))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(s.mic_on).small());
                                        dot(ui, theme::GOLD_SOFT);
                                    });
                                });
                        } else {
                            ui.label(RichText::new(s.mic_off).color(theme::MUTED).small());
                        }
                    });
                });
            });

        egui::SidePanel::left("tabs")
            .exact_width(170.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin::same(12)))
            .show(ctx, |ui| {
                for t in Tab::ALL {
                    let selected = self.tab == t;
                    let text = RichText::new(t.label(lang)).color(if selected { theme::TEXT } else { theme::MUTED });
                    let btn = egui::Button::new(text)
                        .fill(if selected { theme::WOOD } else { theme::PANEL })
                        .stroke(if selected { Stroke::new(1.0_f32, theme::GOLD) } else { Stroke::NONE })
                        .min_size(Vec2::new(146.0, 32.0));
                    if ui.add(btn).clicked() && self.tab != t {
                        self.tab = t;
                        if self.rebinding.take().is_some() {
                            cmds.push(UiCommand::SuspendHotkeys(false));
                        }
                        if t == Tab::Audio {
                            cmds.push(UiCommand::RefreshDevices);
                        }
                    }
                }
                ui.add_space(12.0);
                hint(ui, s.language);
                egui::ComboBox::from_id_salt("language")
                    .width(146.0)
                    .selected_text(cfg.language.native_name())
                    .show_ui(ui, |ui| {
                        for l in Language::ALL {
                            ui.selectable_value(&mut cfg.language, l, l.native_name());
                        }
                    });
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if ui.add(egui::Button::new(s.quit_boop).min_size(Vec2::new(146.0, 28.0))).clicked() {
                        cmds.push(UiCommand::Quit);
                    }
                    hint(ui, s.autosave_hint);
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin::same(18)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.heading(RichText::new(self.tab.label(cfg.language)).color(theme::TEXT));
                    ui.add_space(8.0);
                    match self.tab {
                        Tab::Dashboard => self.dashboard(ui, &mut cfg, &status),
                        Tab::Character => self.character(ui, &mut cfg, &status),
                        Tab::Input => self.input(ui, &mut cfg, &status, &mut cmds),
                        Tab::Audio => self.audio(ui, &mut cfg, &status, &mut cmds),
                        Tab::Overlay => self.overlay(ui, &mut cfg, &status),
                        Tab::Performance => self.performance(ui, &mut cfg, &status),
                    }
                });
            });

        if cfg.language != before.language {
            ctx.request_repaint();
        }

        if cfg != before || !cmds.is_empty() {
            cfg.validate();
            let mut b = lock(&self.bridge);
            if cfg != before {
                b.config = cfg;
                b.ui_dirty = true;
            }
            b.commands.extend(cmds);
            drop(b);
            (self.wake)();
        }

        let refresh = match self.tab {
            Tab::Audio => Duration::from_millis(50),
            Tab::Dashboard | Tab::Performance => Duration::from_millis(250),
            _ => Duration::from_millis(500),
        };
        (self.rebinding.is_some(), refresh)
    }

    fn handle_capture(&mut self, cfg: &mut Config, cap: KeyCapture, cmds: &mut Vec<UiCommand>) {
        let Some(action) = self.rebinding else { return };
        if cap.vk == 0x1B && !cap.ctrl && !cap.alt && !cap.shift && !cap.win {
            self.rebinding = None;
            cmds.push(UiCommand::SuspendHotkeys(false));
            return;
        }
        let hk = Hotkey { ctrl: cap.ctrl, alt: cap.alt, shift: cap.shift, win: cap.win, vk: cap.vk };
        if hotkeys::key_name(cap.vk).is_none() {
            self.hotkey_msg = Some((action, HotkeyIssue::Unsupported));
            return;
        }
        match Hotkey::parse(&hk.to_string()) {
            Err(e) => self.hotkey_msg = Some((action, HotkeyIssue::Invalid(e))),
            Ok(hk) => {
                if let Some(other) = hotkeys::conflict_for(&cfg.hotkeys, action, hk) {
                    self.hotkey_msg = Some((action, HotkeyIssue::Taken(hk, other)));
                } else {
                    *action.binding_mut(&mut cfg.hotkeys) = hk.to_string();
                    self.hotkey_msg = None;
                    self.rebinding = None;
                    cmds.push(UiCommand::SuspendHotkeys(false));
                }
            }
        }
    }

    fn dashboard(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.status, |ui| {
            status_row(ui, s.overlay, if cfg.overlay.visible { s.visible } else { s.hidden }, cfg.overlay.visible.then_some(true));
            status_row(ui, s.character, "FJ_Dev", Some(true));
            status_row(ui, s.behavior, st.state.label(lang), Some(true));
            status_row(ui, s.animation, cfg.character.animation_override.label(lang), None);
            status_row(ui, s.keyboard, if st.keyboard_on { s.monitored } else { s.off }, st.keyboard_on.then_some(true));
            status_row(ui, s.mouse, if st.mouse_on { s.monitored } else { s.off }, st.mouse_on.then_some(true));
            let mic_ok = match &st.audio {
                AudioStatus::Running(_) => Some(true),
                AudioStatus::Error(_) => Some(false),
                _ => None,
            };
            let mut mic = st.audio.label(lang);
            if cfg.audio.enabled && cfg.audio.muted {
                mic.push_str(s.muted_suffix);
            }
            status_row(ui, s.microphone, mic, mic_ok);
        });
        card(ui, s.quick_toggles, |ui| {
            ui.columns(2, |c| {
                toggle(&mut c[0], &mut cfg.overlay.visible, s.show_overlay);
                toggle(&mut c[0], &mut cfg.overlay.click_through, s.click_through);
                toggle(&mut c[0], &mut cfg.overlay.always_on_top, s.always_on_top);
                toggle(&mut c[1], &mut cfg.audio.enabled, s.mic_reaction);
                toggle(&mut c[1], &mut cfg.input.keyboard_enabled, s.monitor_keyboard);
                toggle(&mut c[1], &mut cfg.input.mouse_enabled, s.monitor_mouse);
            });
        });
        card(ui, s.resource_summary, |ui| {
            ui.horizontal_wrapped(|ui| {
                stat(ui, "CPU", format!("{:.1}%", st.perf.cpu));
                stat(ui, "RAM", format!("{:.0} MB", st.perf.ram_mb));
                stat(ui, "FPS", format!("{:.0}", st.perf.fps));
                stat(ui, s.frame_time, format!("{:.2} ms", st.perf.frame_ms));
            });
        });
    }

    fn position_editor(ui: &mut Ui, cfg: &mut Config, st: &Status) {
        let s = cfg.language.strings();
        let (mut x, mut y) = match (cfg.overlay.x, cfg.overlay.y) {
            (Some(x), Some(y)) => (x, y),
            _ => st.position,
        };
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(170.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(170.0);
                ui.label(s.position);
            });
            let a = ui.add(egui::DragValue::new(&mut x).prefix("X ").speed(1.0));
            let b = ui.add(egui::DragValue::new(&mut y).prefix("Y ").speed(1.0));
            if a.changed() || b.changed() {
                cfg.overlay.x = Some(x);
                cfg.overlay.y = Some(y);
            }
            if ui.button(s.reset).clicked() {
                cfg.overlay.x = None;
                cfg.overlay.y = None;
            }
        });
    }

    fn character(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.appearance, |ui| {
            slider(ui, s.size, &mut cfg.overlay.size, OverlayConfig::SIZE_RANGE.0..=OverlayConfig::SIZE_RANGE.1, " px");
            slider(ui, s.scale, &mut cfg.overlay.scale, OverlayConfig::SCALE_RANGE.0..=OverlayConfig::SCALE_RANGE.1, "x");
            let mut pct = (cfg.overlay.opacity * 100.0).round();
            let before = pct;
            slider(ui, s.opacity, &mut pct, 10.0..=100.0, "%");
            if pct != before {
                cfg.overlay.opacity = pct / 100.0;
            }
            Self::position_editor(ui, cfg, st);
            hint(ui, &lang.final_size(cfg.overlay.pixel_size()));
        });
        card(ui, s.animation, |ui| {
            ui.horizontal(|ui| {
                ui.label(s.animation_mode);
                egui::ComboBox::from_id_salt("anim_mode")
                    .selected_text(cfg.character.animation_override.label(lang))
                    .show_ui(ui, |ui| {
                        for m in AnimationOverride::ALL {
                            ui.selectable_value(&mut cfg.character.animation_override, m, m.label(lang));
                        }
                    });
            });
            slider(ui, s.animation_speed, &mut cfg.character.animation_speed, 0.25..=3.0, "x");
            toggle(ui, &mut cfg.character.breathing, s.breathing);
            toggle(ui, &mut cfg.character.blinking, s.blinking);
        });
        card(ui, s.sleep, |ui| {
            toggle(ui, &mut cfg.character.sleep_enabled, s.sleep_enabled);
            ui.add_enabled_ui(cfg.character.sleep_enabled, |ui| {
                for (label, v, range) in [
                    (s.drowsy_after, &mut cfg.character.idle_timeout_secs, 5.0..=3600.0),
                    (s.drowsy_duration, &mut cfg.character.drowsy_secs, 1.0..=600.0),
                ] {
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(Vec2::new(170.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                            ui.set_min_width(170.0);
                            ui.label(label);
                        });
                        ui.add(
                            egui::Slider::new(v, range)
                                .logarithmic(true)
                                .suffix(s.seconds_suffix)
                                .custom_formatter(|n, _| format!("{n:.0}")),
                        );
                    });
                }
            });
        });
    }

    fn input(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status, cmds: &mut Vec<UiCommand>) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.input_monitoring, |ui| {
            toggle(ui, &mut cfg.input.keyboard_enabled, s.react_keyboard);
            toggle(ui, &mut cfg.input.mouse_enabled, s.react_mouse);
            ui.add_enabled_ui(cfg.input.mouse_enabled, |ui| {
                slider(ui, s.mouse_sensitivity, &mut cfg.input.mouse_sensitivity, 0.1..=5.0, "x");
                slider(ui, s.mouse_threshold, &mut cfg.input.mouse_threshold, 0.0..=100.0, "");
            });
            toggle(ui, &mut cfg.input.finger_clicks, s.finger_clicks);
            ui.add_enabled_ui(cfg.input.finger_clicks, |ui| {
                toggle(ui, &mut cfg.input.click_effects, s.click_effects);
            });
            hint(ui, &lang.mouse_range(st.mouse_range));
            hint(ui, s.input_privacy);
        });
        card(ui, s.global_hotkeys, |ui| {
            toggle(ui, &mut cfg.hotkeys.enabled, s.enable_hotkeys);
            let conflicts = hotkeys::find_conflicts(&cfg.hotkeys);
            for action in HotkeyAction::ALL {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(230.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(230.0);
                        ui.label(action.label(lang));
                    });
                    let binding = action.binding(&cfg.hotkeys).to_string();
                    let capturing = self.rebinding == Some(action);
                    let text = if capturing {
                        s.press_shortcut.to_string()
                    } else if binding.is_empty() {
                        s.no_binding.to_string()
                    } else {
                        binding
                    };
                    if ui.add(egui::Button::new(text).min_size(Vec2::new(150.0, 24.0))).clicked() {
                        self.hotkey_msg = None;
                        if capturing {
                            self.rebinding = None;
                            cmds.push(UiCommand::SuspendHotkeys(false));
                        } else {
                            self.rebinding = Some(action);
                            cmds.push(UiCommand::SuspendHotkeys(true));
                        }
                    }
                    if ui.button(s.clear).clicked() {
                        action.binding_mut(&mut cfg.hotkeys).clear();
                    }
                });
                let mut err = None;
                if let Some((a, m)) = &self.hotkey_msg {
                    if *a == action {
                        err = Some(m.message(lang));
                    }
                }
                if err.is_none() {
                    if let Some((a, b)) = conflicts.iter().find(|(a, b)| *a == action || *b == action) {
                        let other = if *a == action { b } else { a };
                        err = Some(lang.hotkey_conflict(other.label(lang)));
                    }
                }
                if err.is_none() {
                    err = st.hotkey_errors.iter().find(|(a, _)| *a == action).map(|(_, m)| m.message(lang));
                }
                if let Some(e) = err {
                    ui.label(RichText::new(e).color(theme::BAD).small());
                }
            }
            hint(ui, s.hotkey_hint);
            if ui.button(s.restore_hotkeys).clicked() {
                cfg.hotkeys = HotkeyConfig::default();
                self.hotkey_msg = None;
            }
        });
    }

    fn audio(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status, cmds: &mut Vec<UiCommand>) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.microphone, |ui| {
            ui.horizontal(|ui| {
                toggle(ui, &mut cfg.audio.enabled, s.enable_mic);
                ui.add_enabled_ui(cfg.audio.enabled, |ui| toggle(ui, &mut cfg.audio.muted, s.mute));
            });
            ui.horizontal(|ui| {
                let current = if cfg.audio.device.is_empty() { s.system_default.to_string() } else { cfg.audio.device.clone() };
                egui::ComboBox::from_id_salt("mic_device")
                    .width(340.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut cfg.audio.device, String::new(), s.system_default);
                        for d in &st.devices {
                            ui.selectable_value(&mut cfg.audio.device, d.clone(), d);
                        }
                    });
                if ui.button(s.refresh).clicked() {
                    cmds.push(UiCommand::RefreshDevices);
                }
            });
            if !cfg.audio.device.is_empty() && !st.devices.contains(&cfg.audio.device) {
                ui.label(RichText::new(s.device_missing).color(theme::BAD).small());
            }
            let color = if matches!(st.audio, AudioStatus::Error(_)) { theme::BAD } else { theme::MUTED };
            ui.label(RichText::new(st.audio.label(lang)).color(color).small());
        });

        card(ui, s.input_level, |ui| {
            level_meter(ui, st.levels.level, st.levels.envelope, cfg.audio.noise_gate);
            hint(ui, s.noise_gate_hint);
            ui.horizontal(|ui| {
                mouth_preview(ui, st.mouth);
                ui.vertical(|ui| {
                    ui.label(lang.mouth_opening(st.mouth));
                    let label = if st.preview { s.stop_mouth_test } else { s.test_mouth };
                    if ui.button(label).clicked() {
                        cmds.push(UiCommand::SetPreview(!st.preview));
                    }
                    hint(ui, s.mouth_test_hint);
                });
            });
        });

        card(ui, s.response, |ui| {
            slider(ui, s.sensitivity, &mut cfg.audio.sensitivity, 0.1..=20.0, "x");
            slider(ui, s.noise_gate, &mut cfg.audio.noise_gate, 0.0..=0.9, "");
            slider(ui, s.smoothing, &mut cfg.audio.smoothing, 0.0..=1.0, "");
            slider(ui, s.mouth_speed, &mut cfg.audio.mouth_speed, 0.0..=1.0, "");
            slider(ui, s.min_opening, &mut cfg.audio.mouth_min, 1..=3, "");
            slider(ui, s.max_opening, &mut cfg.audio.mouth_max, 1..=3, "");
            if cfg.audio.mouth_min > cfg.audio.mouth_max {
                cfg.audio.mouth_max = cfg.audio.mouth_min;
            }
            hint(ui, s.audio_privacy);
        });
    }

    fn overlay(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.window, |ui| {
            toggle(ui, &mut cfg.overlay.visible, s.show_overlay);
            toggle(ui, &mut cfg.overlay.always_on_top, s.always_on_top_long);
            toggle(ui, &mut cfg.overlay.click_through, s.click_through_long);
            toggle(ui, &mut cfg.overlay.lock_position, s.lock_position);
            toggle(ui, &mut cfg.overlay.mic_indicator, s.mic_indicator);
        });
        card(ui, s.position_and_monitor, |ui| {
            Self::position_editor(ui, cfg, st);
            let size = cfg.overlay.pixel_size() as i32;
            let (x, y) = match (cfg.overlay.x, cfg.overlay.y) {
                (Some(x), Some(y)) => (x, y),
                _ => st.position,
            };
            if !st.monitors.is_empty() {
                let current = monitor_for(&st.monitors, Rect { x, y, w: size, h: size });
                let name = |i: usize, m: &Monitor| lang.monitor_name(i + 1, m.primary, m.bounds.w, m.bounds.h);
                ui.horizontal(|ui| {
                    ui.label(s.monitor);
                    egui::ComboBox::from_id_salt("monitor")
                        .width(260.0)
                        .selected_text(name(current, &st.monitors[current]))
                        .show_ui(ui, |ui| {
                            for (i, m) in st.monitors.iter().enumerate() {
                                if ui.selectable_label(i == current, name(i, m)).clicked() && i != current {
                                    let (nx, ny) = default_position(m, size);
                                    cfg.overlay.x = Some(nx);
                                    cfg.overlay.y = Some(ny);
                                }
                            }
                        });
                });
                let w = st.monitors[current].work;
                ui.horizontal_wrapped(|ui| {
                    let corners = [
                        (s.top_left, w.x, w.y),
                        (s.top_right, w.right() - size, w.y),
                        (s.bottom_left, w.x, w.bottom() - size),
                        (s.bottom_right, w.right() - size, w.bottom() - size),
                    ];
                    for (label, cx, cy) in corners {
                        if ui.button(label).clicked() {
                            cfg.overlay.x = Some(cx);
                            cfg.overlay.y = Some(cy);
                        }
                    }
                });
            }
        });
        card(ui, s.screen_capture, |ui| {
            toggle(ui, &mut cfg.overlay.capture_friendly, s.capture_friendly);
            hint(ui, s.capture_hint);
            ui.horizontal(|ui| {
                ui.label(s.backdrop);
                egui::ComboBox::from_id_salt("backdrop")
                    .selected_text(cfg.overlay.backdrop.label(lang))
                    .show_ui(ui, |ui| {
                        for b in Backdrop::ALL {
                            ui.selectable_value(&mut cfg.overlay.backdrop, b, b.label(lang));
                        }
                    });
            });
            hint(ui, s.backdrop_hint);
        });
    }

    fn performance(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.resource_usage, |ui| {
            ui.horizontal_wrapped(|ui| {
                stat(ui, "CPU", format!("{:.1}%", st.perf.cpu));
                stat(ui, "RAM", format!("{:.0} MB", st.perf.ram_mb));
                stat(ui, "FPS", format!("{:.0}", st.perf.fps));
                stat(ui, s.frame_time, format!("{:.2} ms", st.perf.frame_ms));
            });
            hint(ui, &lang.logic_rate(st.perf.tick_hz, st.perf.target_fps));
        });
        card(ui, s.performance_settings, |ui| {
            toggle(ui, &mut cfg.performance.power_saving, s.power_saving);
            hint(ui, s.power_saving_hint);
            slider(ui, s.max_fps, &mut cfg.performance.max_fps, 15..=60, "");
            slider(ui, s.idle_fps, &mut cfg.performance.idle_fps, 1..=30, "");
        });
        card(ui, s.diagnostic_log, |ui| {
            ui.horizontal(|ui| {
                ui.label(s.log_level);
                egui::ComboBox::from_id_salt("log_level")
                    .selected_text(cfg.log_level.clone())
                    .show_ui(ui, |ui| {
                        for l in ["off", "error", "warn", "info", "debug", "trace"] {
                            ui.selectable_value(&mut cfg.log_level, l.to_string(), l);
                        }
                    });
            });
            egui::Frame::new().fill(theme::SUNKEN).inner_margin(Margin::same(8)).corner_radius(CornerRadius::same(6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_salt("logs").max_height(160.0).stick_to_bottom(true).show(ui, |ui| {
                    for line in crate::logging::recent() {
                        ui.label(RichText::new(line).monospace().small().color(theme::MUTED));
                    }
                });
            });
        });
        if ui.button(s.restore_defaults).clicked() {
            *cfg = Config::default();
        }
    }
}

fn stat(ui: &mut Ui, name: &str, value: String) {
    egui::Frame::new()
        .fill(theme::SUNKEN)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(100.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(name).color(theme::MUTED).small());
                ui.label(RichText::new(value).color(theme::GOLD_SOFT).size(18.0));
            });
        });
}

fn level_meter(ui: &mut Ui, level: f32, envelope: f32, gate: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(5), theme::SUNKEN);
    let mut fill = rect;
    fill.set_width(rect.width() * level.clamp(0.0, 1.0));
    p.rect_filled(fill, CornerRadius::same(5), if level > gate { theme::WOOD_LIGHT } else { theme::WOOD_DARK });
    let mut env = rect;
    env.min.y = rect.max.y - 4.0;
    env.set_width(rect.width() * envelope.clamp(0.0, 1.0));
    p.rect_filled(env, CornerRadius::same(2), theme::GOLD_SOFT);
    let gx = rect.min.x + rect.width() * gate.clamp(0.0, 1.0);
    p.line_segment([egui::pos2(gx, rect.min.y - 2.0), egui::pos2(gx, rect.max.y + 2.0)], Stroke::new(2.0_f32, theme::GOLD));
}

fn mouth_preview(ui: &mut Ui, mouth: u8) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(96.0, 72.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), theme::SUNKEN);
    let c = rect.center();
    let h = [3.0, 10.0, 20.0, 32.0][mouth.min(3) as usize];
    let w = [40.0, 36.0, 40.0, 44.0][mouth.min(3) as usize];
    let m = egui::Rect::from_center_size(c, Vec2::new(w, h));
    p.rect_filled(m, CornerRadius::same((h / 2.0) as u8), theme::WOOD);
    p.rect_stroke(m, CornerRadius::same((h / 2.0) as u8), Stroke::new(1.5_f32, theme::GOLD), egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tabs_render_headless() {
        let mut config = Config::default();
        config.audio.sensitivity = 3.14159;
        config.character.idle_timeout_secs = 61.5;
        config.overlay.opacity = 0.777;
        let bridge = Arc::new(Mutex::new(Bridge {
            config,
            ui_dirty: false,
            status: Status { monitors: crate::overlay::monitors(), ..Default::default() },
            commands: Vec::new(),
        }));
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut app = SettingsApp::new(bridge.clone(), Arc::new(|| {}));
        let mut raster = ui_backend::Rasterizer::new();
        for t in Tab::ALL {
            app.tab = t;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 680.0))),
                ..Default::default()
            };
            let out = ctx.run(raw, |ctx| {
                app.frame(ctx, FrameInput { captures: Vec::new() });
            });
            raster.update_textures(&out.textures_delta);
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            raster.paint(900, 680, theme::BG, &prims, out.pixels_per_point);
            raster.free_textures(&out.textures_delta);
            assert!(raster.buf.iter().any(|&p| p != raster.buf[0]));
        }
        assert!(!lock(&bridge).ui_dirty, "rendering must not mutate config");
    }

    #[test]
    fn all_tabs_render_in_every_language() {
        for language in Language::ALL {
            let bridge = Arc::new(Mutex::new(Bridge {
                config: Config { language, ..Config::default() },
                ui_dirty: false,
                status: Status {
                    audio: AudioStatus::Error(crate::audio::AudioError::NotFound),
                    hotkey_errors: vec![(HotkeyAction::ToggleOverlay, HotkeyIssue::InUse)],
                    ..Default::default()
                },
                commands: Vec::new(),
            }));
            let ctx = egui::Context::default();
            apply_theme(&ctx);
            let mut app = SettingsApp::new(bridge.clone(), Arc::new(|| {}));
            for t in Tab::ALL {
                app.tab = t;
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 680.0))),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    app.frame(ctx, FrameInput { captures: Vec::new() });
                });
            }
            assert!(!lock(&bridge).ui_dirty, "rendering must not mutate config");
        }
    }
}
