//! egui settings window. Created on demand and released when closed.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use egui::{Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect as ERect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::animation::{AnimationOverride, PropMode, EXTRA_MODES_ENABLED};
use crate::backdrop::{BackgroundKind, BorderStyle};
use crate::characters::{CharacterInfo, Skin};
use crate::system::UpdateState;
use crate::audio::{AudioLevels, AudioStatus};
use crate::behavior::State;
use crate::config::{Backdrop, Config, HotkeyConfig, OverlayConfig};
use crate::hotkeys::{self, Hotkey, HotkeyAction, HotkeyIssue};
use crate::i18n::Language;
use crate::overlay::{default_position, monitor_for, Monitor, Rect};
use crate::ui_backend::{self, FrameInput, KeyCapture};

#[path = "ui_widgets.rs"]
mod widgets;
use widgets::{theme, Backdrops};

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
    pub characters: Arc<Vec<CharacterInfo>>,
    pub gamepad: bool,
    pub startup: bool,
    pub update: UpdateState,
    pub background_error: Option<String>,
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
            characters: Arc::new(Vec::new()),
            gamepad: false,
            startup: false,
            update: UpdateState::Idle,
            background_error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiCommand {
    RefreshDevices,
    SetPreview(bool),
    SuspendHotkeys(bool),
    OpenPacks,
    ReloadPacks,
    SetStartup(bool),
    CheckUpdates,
    DownloadUpdate,
    InstallUpdate,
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
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.extreme_bg_color = SUNKEN;
    v.faint_bg_color = CARD;
    v.code_bg_color = SUNKEN;
    v.hyperlink_color = GOLD_SOFT;
    v.warn_fg_color = GOLD_SOFT;
    v.error_fg_color = BAD;
    v.selection.bg_fill = WOOD.lerp_to_gamma(GOLD, 0.3);
    v.selection.stroke = Stroke::new(1.0_f32, GOLD_SOFT);
    v.slider_trailing_fill = true;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.indent_has_left_vline = true;

    let r = CornerRadius::same(7);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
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
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.expansion = 0.0;
    }

    style.visuals = v;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 5.0);
    style.spacing.slider_width = 220.0;
    style.spacing.slider_rail_height = 6.0;
    style.spacing.interact_size = Vec2::new(40.0, ROW_H);
    style.spacing.indent = 16.0;
    style.spacing.menu_margin = Margin::same(6);
    style.spacing.tooltip_width = 320.0;
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 6.0;
    scroll.floating_width = 4.0;
    scroll.floating_allocated_width = 10.0;
    scroll.bar_inner_margin = 0.0;
    scroll.bar_outer_margin = 3.0;
    scroll.foreground_color = true;
    scroll.dormant_handle_opacity = 0.22;
    scroll.active_handle_opacity = 0.35;
    scroll.interact_handle_opacity = 0.6;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.0;
    scroll.interact_background_opacity = 0.0;
    style.spacing.scroll = scroll;
    style.interaction.tooltip_delay = 0.35;
    style.interaction.selectable_labels = false;
    for (ts, font) in style.text_styles.iter_mut() {
        font.size = match ts {
            egui::TextStyle::Heading => 22.0,
            egui::TextStyle::Small => 12.0,
            egui::TextStyle::Monospace => 12.5,
            _ => 14.0,
        };
    }
    ctx.set_style(style);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

    fn description(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            Tab::Dashboard => s.desc_dashboard,
            Tab::Character => s.desc_character,
            Tab::Input => s.desc_input,
            Tab::Audio => s.desc_audio,
            Tab::Overlay => s.desc_overlay,
            Tab::Performance => s.desc_performance,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Tab::Dashboard => Icon::Dashboard,
            Tab::Character => Icon::Person,
            Tab::Input => Icon::Keyboard,
            Tab::Audio => Icon::Mic,
            Tab::Overlay => Icon::Window,
            Tab::Performance => Icon::Gauge,
        }
    }
}

struct SettingsApp {
    bridge: SharedBridge,
    wake: Arc<dyn Fn() + Send + Sync>,
    tab: Tab,
    rebinding: Option<HotkeyAction>,
    hotkey_msg: Option<(HotkeyAction, HotkeyIssue)>,
    logo: Option<egui::TextureHandle>,
    thumbs: Thumbs,
    backdrops: Backdrops,
    /// Background file chosen through the modal picker during this frame.
    picked: Option<String>,
}

// ---------------------------------------------------------------------------
// Character thumbnails
// ---------------------------------------------------------------------------

enum Thumb {
    Pending,
    Ready(egui::TextureHandle),
    Failed,
}

type ThumbResult = (String, Option<egui::ColorImage>);

/// Lazily generated character portraits. Decoding happens on a short-lived worker thread.
#[derive(Default)]
struct Thumbs {
    list: Option<Arc<Vec<CharacterInfo>>>,
    items: Vec<(String, Thumb)>,
    queue: Vec<String>,
    worker: Option<mpsc::Receiver<ThumbResult>>,
    size: u32,
}

fn thumb_image(id: &str, size: u32) -> Option<egui::ColorImage> {
    let pack = crate::characters::load(id);
    let px = crate::render::portrait(&pack, Skin::Original, size)?;
    let n = size as usize;
    if px.len() != n * n {
        return None;
    }
    let radius = size as f32 * 0.14;
    let mut pixels = Vec::with_capacity(px.len());
    for y in 0..n {
        // A soft vertical gradient behind the portrait.
        let t = y as f32 / size as f32;
        let bg = [0x4A as f32 - 0x1C as f32 * t, 0x3A as f32 - 0x14 as f32 * t, 0x2E as f32 - 0x0E as f32 * t];
        for x in 0..n {
            let p = px[y * n + x];
            let a = (p >> 24) as f32 / 255.0;
            let src = [((p >> 16) & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, (p & 0xFF) as f32];
            // Antialiased rounded-corner mask.
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let dx = (radius - fx).max(fx - (size as f32 - radius)).max(0.0);
            let dy = (radius - fy).max(fy - (size as f32 - radius)).max(0.0);
            let m = if dx > 0.0 && dy > 0.0 { (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            let c = |i: usize| ((src[i] + bg[i] * (1.0 - a)).min(255.0) * m) as u8;
            pixels.push(Color32::from_rgba_premultiplied(c(0), c(1), c(2), (255.0 * m) as u8));
        }
    }
    Some(egui::ColorImage { size: [n, n], pixels })
}

impl Thumbs {
    fn sync(&mut self, ctx: &egui::Context, list: &Arc<Vec<CharacterInfo>>) {
        if !self.list.as_ref().is_some_and(|l| Arc::ptr_eq(l, list)) {
            self.clear();
            self.list = Some(list.clone());
            self.size = ((88.0 * ctx.pixels_per_point()).round() as u32).clamp(88, 176);
        }
        if let Some(rx) = &self.worker {
            let mut done = Vec::new();
            let finished = loop {
                match rx.try_recv() {
                    Ok(r) => done.push(r),
                    Err(mpsc::TryRecvError::Empty) => break false,
                    Err(mpsc::TryRecvError::Disconnected) => break true,
                }
            };
            for (id, img) in done {
                self.store(ctx, &id, img);
            }
            if finished {
                self.worker = None;
                // Anything the worker never delivered falls back to a placeholder.
                for (id, t) in &mut self.items {
                    if matches!(t, Thumb::Pending) && !self.queue.contains(id) {
                        *t = Thumb::Failed;
                    }
                }
            }
        }
    }

    fn clear(&mut self) {
        self.items.clear();
        self.queue.clear();
        self.worker = None;
    }

    fn store(&mut self, ctx: &egui::Context, id: &str, img: Option<egui::ColorImage>) {
        if let Some((_, t)) = self.items.iter_mut().find(|(k, _)| k == id) {
            *t = match img {
                Some(img) => Thumb::Ready(ctx.load_texture(format!("thumb_{id}"), img, egui::TextureOptions::LINEAR)),
                None => Thumb::Failed,
            };
        }
    }

    /// The portrait for `id`, requesting it on first use.
    fn get(&mut self, id: &str) -> Option<egui::TextureId> {
        if let Some((_, t)) = self.items.iter().find(|(k, _)| k == id) {
            return match t {
                Thumb::Ready(h) => Some(h.id()),
                _ => None,
            };
        }
        self.items.push((id.to_owned(), Thumb::Pending));
        self.queue.push(id.to_owned());
        None
    }

    /// Start the worker for newly requested portraits and keep polling until it finishes.
    fn flush(&mut self, ctx: &egui::Context) {
        if self.worker.is_none() && !self.queue.is_empty() {
            let jobs = std::mem::take(&mut self.queue);
            let size = self.size;
            let (tx, rx) = mpsc::channel();
            let spawned = std::thread::Builder::new().name("boop-thumbs".into()).spawn(move || {
                for id in jobs {
                    let img = thumb_image(&id, size);
                    if tx.send((id, img)).is_err() {
                        break;
                    }
                }
            });
            if spawned.is_ok() {
                self.worker = Some(rx);
            } else {
                for (_, t) in &mut self.items {
                    if matches!(t, Thumb::Pending) {
                        *t = Thumb::Failed;
                    }
                }
            }
        }
        if self.worker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    #[cfg(test)]
    fn load_all_now(&mut self, ctx: &egui::Context, list: &Arc<Vec<CharacterInfo>>) {
        self.sync(ctx, list);
        for c in list.iter() {
            self.get(&c.id);
            let img = thumb_image(&c.id, self.size);
            self.store(ctx, &c.id, img);
        }
        self.queue.clear();
    }
}

// ---------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------

const ROW_H: f32 = 28.0;
const SIDEBAR_W: f32 = 184.0;

fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

fn text(ui: &Ui, s: &str, size: f32, color: Color32) -> Arc<egui::Galley> {
    ui.painter().layout_no_wrap(s.to_owned(), font(size), color)
}

fn wrapped(ui: &Ui, s: &str, size: f32, color: Color32, width: f32) -> Arc<egui::Galley> {
    ui.painter().layout(s.to_owned(), font(size), color, width.max(1.0))
}

/// A single line of text, cut off with an ellipsis when it doesn't fit.
fn line(ui: &Ui, s: &str, size: f32, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), font(size), color);
    job.wrap = egui::text::TextWrapping { max_width: width.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.painter().layout_job(job)
}

fn paint_text(ui: &Ui, pos: Pos2, g: Arc<egui::Galley>) {
    ui.painter().galley(pos, g, theme::TEXT);
}

fn paint_centered(ui: &Ui, center: Pos2, g: Arc<egui::Galley>) {
    let pos = center - g.size() / 2.0;
    paint_text(ui, pos, g);
}

fn panel_rect(p: &egui::Painter, r: ERect, radius: u8, fill: Color32, stroke: Stroke) {
    p.rect(r, CornerRadius::same(radius), fill, stroke, StrokeKind::Inside);
}

fn clickable(ui: &mut Ui, size: Vec2) -> (ERect, Response) {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
}

fn hot(resp: &Response) -> bool {
    resp.hovered() || resp.has_focus()
}

/// Fill and outline for a selectable tile.
fn tile_style(selected: bool, resp: &Response) -> (Color32, Stroke) {
    use theme::*;
    if selected {
        let fill = if hot(resp) { WOOD_DARK.lerp_to_gamma(WOOD, 0.45) } else { WOOD_DARK };
        (fill, Stroke::new(1.5_f32, GOLD))
    } else if resp.is_pointer_button_down_on() {
        (WOOD_DARK, Stroke::new(1.0_f32, WOOD_LIGHT))
    } else if hot(resp) {
        (HOVER, Stroke::new(1.0_f32, WOOD_LIGHT))
    } else {
        (TILE, Stroke::new(1.0_f32, LINE))
    }
}

fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    card_with(ui, title, |_| {}, add);
}

fn card_with(ui: &mut Ui, title: &str, action: impl FnOnce(&mut Ui), add: impl FnOnce(&mut Ui)) {
    let r = egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0_f32, theme::LINE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 20.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_height(20.0);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 15.0), Sense::hover());
                ui.painter().rect_filled(bar, CornerRadius::same(2), theme::GOLD);
                ui.label(RichText::new(title).color(theme::GOLD_SOFT).size(15.0));
                ui.with_layout(Layout::right_to_left(Align::Center), action);
            });
            ui.add_space(2.0);
            add(ui);
        })
        .response
        .rect;
    // A faint highlight along the top edge gives the card some depth.
    if r.width() > 40.0 && ui.is_rect_visible(r) {
        let top = ERect::from_min_max(Pos2::new(r.left() + 12.0, r.top() + 1.0), Pos2::new(r.right() - 12.0, r.top() + 2.0));
        widgets::hgradient(ui.painter(), top, theme::GOLD.gamma_multiply(0.22), Color32::TRANSPARENT);
    }
    ui.add_space(6.0);
}

fn section_label(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).color(theme::MUTED).size(12.5));
}

fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, theme::LINE));
}

fn hint(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Label::new(RichText::new(text).color(theme::MUTED).small()).wrap())
}

fn error_text(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Label::new(RichText::new(text).color(theme::BAD).small()).wrap())
}

fn note(ui: &mut Ui, text: &str) {
    egui::Frame::new()
        .fill(theme::TILE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 15.0), Sense::hover());
                draw_icon(ui.painter(), Icon::Info, r.center(), 13.0, theme::GOLD);
                hint(ui, text);
            });
        });
}

fn status_color(ok: Option<bool>) -> Color32 {
    match ok {
        Some(true) => theme::GOOD,
        Some(false) => theme::BAD,
        None => theme::DIM,
    }
}

fn label_width(total: f32) -> f32 {
    (total * 0.28).clamp(120.0, 170.0)
}

/// A labelled form row with a shared label column.
fn row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let lw = label_width(ui.available_width());
    ui.horizontal(|ui| {
        let g = wrapped(ui, label, 14.0, theme::TEXT, lw);
        let (r, _) = ui.allocate_exact_size(Vec2::new(lw, g.size().y.max(ROW_H)), Sense::hover());
        let y = r.center().y - g.size().y / 2.0;
        paint_text(ui, Pos2::new(r.left(), y), g);
        add(ui)
    })
    .inner
}

fn trim_number(n: f64, _: std::ops::RangeInclusive<usize>) -> String {
    let s = format!("{n:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn slider_widget(ui: &mut Ui, s: egui::Slider<'_>) {
    let value_w = 78.0;
    let gap = ui.spacing().item_spacing.x;
    let w = (ui.available_width() - value_w - gap).clamp(60.0, 460.0);
    ui.spacing_mut().slider_width = w;
    ui.spacing_mut().interact_size.x = value_w;
    ui.add(s);
}

fn slider<N: egui::emath::Numeric>(ui: &mut Ui, label: &str, v: &mut N, range: std::ops::RangeInclusive<N>, suffix: &str) {
    row(ui, label, |ui| slider_widget(ui, egui::Slider::new(v, range).suffix(suffix).custom_formatter(trim_number)));
}

fn percent_slider(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>) {
    let mut pct = (*v * 100.0).round();
    let before = pct;
    slider(ui, label, &mut pct, range, "%");
    if pct != before {
        *v = pct / 100.0;
    }
}

fn combo(id: &str, width: f32, selected: impl Into<egui::WidgetText>) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id).width(width).selected_text(selected).truncate()
}

fn paint_switch(ui: &Ui, r: ERect, id: egui::Id, on: bool, hovered: bool) {
    use theme::*;
    let t = ui.ctx().animate_bool_with_time(id, on, 0.12);
    let p = ui.painter();
    let off = if hovered { HOVER } else { SUNKEN };
    let on_fill = if hovered { GOLD_SOFT } else { GOLD };
    let fill = off.lerp_to_gamma(on_fill, t);
    let edge = (if hovered { WOOD_LIGHT } else { DIM }).lerp_to_gamma(on_fill, t);
    panel_rect(p, r, (r.height() / 2.0) as u8, fill, Stroke::new(1.0_f32, edge));
    let rad = r.height() / 2.0 - 3.5;
    let x0 = r.left() + r.height() / 2.0;
    let x1 = r.right() - r.height() / 2.0;
    let knob = MUTED.lerp_to_gamma(INK, t);
    p.circle_filled(Pos2::new(egui::lerp(x0..=x1, t), r.center().y), rad, knob);
}

const SWITCH: Vec2 = Vec2::new(34.0, 19.0);

/// A switch followed by a label and an optional description.
fn toggle_with(ui: &mut Ui, v: &mut bool, label: &str, desc: Option<&str>) -> Response {
    let width = ui.available_width();
    let indent = SWITCH.x + 10.0;
    let title = wrapped(ui, label, 14.0, theme::TEXT, width - indent);
    let sub = desc.map(|d| wrapped(ui, d, 12.0, theme::MUTED, width - indent));
    let body = title.size().y + sub.as_ref().map_or(0.0, |g| g.size().y + 1.0);
    let h = (body + 6.0).max(26.0);
    let (r, mut resp) = clickable(ui, Vec2::new(width, h));
    if resp.clicked() {
        *v = !*v;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *v, label));
    if ui.is_rect_visible(r) {
        let top = r.center().y - body / 2.0;
        let sw = ERect::from_min_size(Pos2::new(r.left(), top + (title.size().y.min(18.0) - SWITCH.y) / 2.0), SWITCH);
        let sw = if sub.is_none() { ERect::from_center_size(Pos2::new(sw.center().x, r.center().y), SWITCH) } else { sw };
        paint_switch(ui, sw, resp.id, *v, hot(&resp));
        let th = title.size().y;
        paint_text(ui, Pos2::new(r.left() + indent, top), title);
        if let Some(g) = sub {
            paint_text(ui, Pos2::new(r.left() + indent, top + th + 1.0), g);
        }
    }
    resp
}

fn toggle(ui: &mut Ui, v: &mut bool, label: &str) -> Response {
    toggle_with(ui, v, label, None)
}

fn toggle_desc(ui: &mut Ui, v: &mut bool, label: &str, desc: &str) -> Response {
    toggle_with(ui, v, label, Some(desc))
}

/// A bordered toggle tile with the switch on the right.
fn toggle_tile(ui: &mut Ui, rect: ERect, id: egui::Id, v: &mut bool, label: &str, desc: Option<&str>) -> Response {
    let mut resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *v = !*v;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *v, label));
    if ui.is_rect_visible(rect) {
        let hovered = hot(&resp);
        let base = if *v { theme::TILE.lerp_to_gamma(theme::WOOD_DARK, 0.35) } else { theme::TILE };
        let fill = if hovered { theme::HOVER } else { base };
        let edge = if hovered { theme::WOOD_LIGHT } else if *v { theme::GOLD.gamma_multiply(0.4) } else { theme::LINE };
        panel_rect(ui.painter(), rect, 9, fill, Stroke::new(1.0_f32, edge));
        let tw = rect.width() - 24.0 - SWITCH.x - 10.0;
        let title = wrapped(ui, label, 14.0, theme::TEXT, tw);
        let sub = desc.map(|d| wrapped(ui, d, 12.0, theme::MUTED, tw));
        let body = title.size().y + sub.as_ref().map_or(0.0, |g| g.size().y + 2.0);
        let top = rect.center().y - body / 2.0;
        let th = title.size().y;
        paint_text(ui, Pos2::new(rect.left() + 12.0, top), title);
        if let Some(g) = sub {
            paint_text(ui, Pos2::new(rect.left() + 12.0, top + th + 2.0), g);
        }
        let sw = ERect::from_center_size(Pos2::new(rect.right() - 12.0 - SWITCH.x / 2.0, rect.center().y), SWITCH);
        paint_switch(ui, sw, id.with("sw"), *v, hovered);
    }
    resp
}

fn toggle_tile_height(ui: &Ui, width: f32, label: &str, desc: Option<&str>) -> f32 {
    let tw = width - 24.0 - SWITCH.x - 10.0;
    let mut h = wrapped(ui, label, 14.0, theme::TEXT, tw).size().y;
    if let Some(d) = desc {
        h += wrapped(ui, d, 12.0, theme::MUTED, tw).size().y + 2.0;
    }
    (h + 18.0).max(40.0)
}

/// Lay out `n` equal-width cells in a grid. `height` measures a cell at the given width.
fn grid(ui: &mut Ui, n: usize, min_w: f32, max_cols: usize, gap: f32, height: impl Fn(&Ui, usize, f32) -> f32) -> Vec<ERect> {
    if n == 0 {
        return Vec::new();
    }
    let width = ui.available_width();
    let fit = (((width + gap) / (min_w + gap)).floor() as usize).clamp(1, max_cols.max(1)).min(n);
    // Balance the rows so the last one isn't left with a single cell.
    let rows = n.div_ceil(fit);
    let cols = n.div_ceil(rows);
    let cw = (width - gap * (cols - 1) as f32) / cols as f32;
    let mut heights = Vec::with_capacity(rows);
    for r in 0..rows {
        let mut h: f32 = 0.0;
        for i in r * cols..((r + 1) * cols).min(n) {
            h = h.max(height(ui, i, cw));
        }
        heights.push(h);
    }
    let total = heights.iter().sum::<f32>() + gap * (rows - 1) as f32;
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
    let mut out = Vec::with_capacity(n);
    let mut y = area.top();
    for (r, h) in heights.into_iter().enumerate() {
        for c in 0..cols {
            if r * cols + c >= n {
                break;
            }
            out.push(ERect::from_min_size(Pos2::new(area.left() + c as f32 * (cw + gap), y), Vec2::new(cw, h)));
        }
        y += h + gap;
    }
    out
}

fn toggle_grid(ui: &mut Ui, salt: &str, min_w: f32, max_cols: usize, items: &mut [(&mut bool, &str, Option<&str>)]) {
    let mut cells = grid(ui, items.len(), min_w, max_cols, 8.0, |ui, i, w| toggle_tile_height(ui, w, items[i].1, items[i].2));
    // Let a lone last tile fill its row.
    let right = cells.iter().map(|c| c.right()).fold(f32::MIN, f32::max);
    if let Some(last) = cells.last_mut() {
        last.max.x = right;
    }
    let base = ui.id().with(salt);
    for (i, (cell, (v, label, desc))) in cells.into_iter().zip(items.iter_mut()).enumerate() {
        toggle_tile(ui, cell, base.with(i), v, label, *desc);
    }
}

fn cell_response(ui: &mut Ui, r: ERect, salt: impl std::hash::Hash, label: &str, selected: bool) -> Response {
    let resp = ui.interact(r, ui.id().with(salt), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), selected, label));
    resp
}

fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let g = text(ui, label, 14.0, theme::INK);
    let (r, resp) = clickable(ui, Vec2::new(g.size().x + 28.0, ROW_H));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let fill = if hot(&resp) { theme::GOLD_SOFT } else { theme::GOLD };
    panel_rect(ui.painter(), r, 7, fill, Stroke::new(1.0_f32, theme::GOLD_SOFT));
    paint_centered(ui, r.center(), g);
    resp
}

fn link_button(ui: &mut Ui, label: &str) -> Response {
    let g = text(ui, label, 12.5, theme::GOLD_SOFT);
    let (r, resp) = clickable(ui, g.size() + Vec2::new(12.0, 4.0));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    if hot(&resp) {
        ui.painter().rect_filled(r, CornerRadius::same(6), theme::HOVER);
    }
    paint_centered(ui, r.center(), g);
    resp
}

/// A selectable chip sized to its label.
fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let g = text(ui, label, 14.0, theme::TEXT);
    let (r, resp) = clickable(ui, Vec2::new(g.size().x + 24.0, ROW_H));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), selected, label));
    let (fill, stroke) = tile_style(selected, &resp);
    panel_rect(ui.painter(), r, 7, fill, stroke);
    paint_centered(ui, r.center(), g);
    resp
}

fn check_badge(p: &egui::Painter, c: Pos2, radius: f32) {
    p.circle_filled(c, radius, theme::GOLD);
    draw_check(p, c, radius * 0.55, Stroke::new(1.8_f32, theme::SUNKEN));
}

fn draw_check(p: &egui::Painter, c: Pos2, s: f32, stroke: Stroke) {
    p.add(egui::Shape::line(
        vec![c + Vec2::new(-s, 0.05 * s), c + Vec2::new(-0.3 * s, 0.75 * s), c + Vec2::new(s, -0.7 * s)],
        stroke,
    ));
}

fn draw_lock(p: &egui::Painter, c: Pos2, color: Color32) {
    let shackle = ERect::from_min_max(c + Vec2::new(-2.8, -6.0), c + Vec2::new(2.8, 1.0));
    p.rect_stroke(shackle, CornerRadius::same(3), Stroke::new(1.4_f32, color), StrokeKind::Middle);
    let body = ERect::from_min_max(c + Vec2::new(-4.5, -1.0), c + Vec2::new(4.5, 6.0));
    p.rect_filled(body, CornerRadius::same(2), color);
}

fn badge_size(ui: &Ui, label: &str) -> Vec2 {
    Vec2::new(text(ui, label, 11.5, theme::GOLD_SOFT).size().x + 30.0, 20.0)
}

fn paint_badge(ui: &Ui, r: ERect, label: &str) {
    panel_rect(ui.painter(), r, 10, theme::BADGE, Stroke::new(1.0_f32, theme::WOOD_DARK));
    draw_lock(ui.painter(), Pos2::new(r.left() + 11.0, r.center().y), theme::GOLD);
    let g = text(ui, label, 11.5, theme::GOLD_SOFT);
    let y = r.center().y - g.size().y / 2.0;
    paint_text(ui, Pos2::new(r.left() + 21.0, y), g);
}

/// A small padlock pill for features that are not available yet.
fn locked_badge(ui: &mut Ui, label: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(badge_size(ui, label), Sense::hover());
    paint_badge(ui, r, label);
    resp
}

fn pill(ui: &mut Ui, label: &str, dot: Color32, fill: Color32, edge: Color32, sense: Sense) -> Response {
    let g = text(ui, label, 12.0, theme::TEXT);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 32.0, 24.0), sense);
    panel_rect(ui.painter(), r, 12, fill, Stroke::new(1.0_f32, edge));
    let c = Pos2::new(r.left() + 12.0, r.center().y);
    ui.painter().circle_filled(c, 5.5, dot.gamma_multiply(0.22));
    ui.painter().circle_filled(c, 3.2, dot);
    let y = r.center().y - g.size().y / 2.0;
    paint_text(ui, Pos2::new(r.left() + 21.0, y), g);
    resp
}

#[derive(Clone, Copy)]
enum Icon {
    Dashboard,
    Person,
    Keyboard,
    Mic,
    Window,
    Gauge,
    Info,
    Wheel,
    Pad,
    Power,
    Globe,
}

/// Small line icons drawn with primitives, so no icon assets are needed.
fn draw_icon(p: &egui::Painter, icon: Icon, c: Pos2, size: f32, color: Color32) {
    let u = size / 16.0;
    let at = |x: f32, y: f32| c + Vec2::new(x * u, y * u);
    let st = Stroke::new(1.5_f32, color);
    let bx = |x0: f32, y0: f32, x1: f32, y1: f32, r: u8| {
        p.rect_stroke(ERect::from_min_max(at(x0, y0), at(x1, y1)), CornerRadius::same(r), st, StrokeKind::Middle);
    };
    let seg = |x0: f32, y0: f32, x1: f32, y1: f32| {
        p.line_segment([at(x0, y0), at(x1, y1)], st);
    };
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32| {
        let pts = (0..=12)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / 12.0).to_radians();
                at(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        p.add(egui::Shape::line(pts, st));
    };
    match icon {
        Icon::Dashboard => {
            bx(-6.5, -6.5, -1.5, -1.5, 1);
            bx(1.5, -6.5, 6.5, -1.5, 1);
            bx(-6.5, 1.5, -1.5, 6.5, 1);
            bx(1.5, 1.5, 6.5, 6.5, 1);
        }
        Icon::Person => {
            p.circle_stroke(at(0.0, -3.0), 3.2 * u, st);
            arc(0.0, 7.5, 6.0, 180.0, 360.0);
        }
        Icon::Keyboard => {
            bx(-7.5, -5.0, 7.5, 5.0, 2);
            for x in [-4.5, -1.5, 1.5, 4.5] {
                p.circle_filled(at(x, -1.8), 0.9 * u, color);
            }
            seg(-3.5, 2.0, 3.5, 2.0);
        }
        Icon::Mic => {
            bx(-2.5, -7.0, 2.5, 2.0, 3);
            arc(0.0, -0.5, 5.0, 0.0, 180.0);
            seg(0.0, 4.5, 0.0, 7.5);
        }
        Icon::Window => {
            bx(-7.0, -6.0, 7.0, 6.0, 2);
            seg(-7.0, -2.0, 7.0, -2.0);
            p.rect_filled(ERect::from_min_max(at(0.5, 0.5), at(5.0, 4.0)), CornerRadius::same(1), color);
        }
        Icon::Gauge => {
            arc(0.0, 3.0, 7.0, 180.0, 360.0);
            seg(0.0, 3.0, 3.5, -1.5);
            seg(-7.0, 5.5, 7.0, 5.5);
        }
        Icon::Info => {
            p.circle_stroke(c, 6.5 * u, st);
            seg(0.0, -0.5, 0.0, 3.5);
            p.circle_filled(at(0.0, -3.2), 1.0 * u, color);
        }
        Icon::Wheel => {
            p.circle_stroke(c, 7.0 * u, st);
            p.circle_filled(c, 1.8 * u, color);
            seg(-7.0, 0.0, 7.0, 0.0);
            seg(0.0, 0.0, 0.0, 7.0);
        }
        Icon::Pad => {
            bx(-7.5, -4.5, 7.5, 4.5, 4);
            seg(-5.0, 0.0, -1.5, 0.0);
            seg(-3.25, -1.75, -3.25, 1.75);
            p.circle_filled(at(3.0, -1.0), 1.0 * u, color);
            p.circle_filled(at(4.8, 1.2), 1.0 * u, color);
        }
        Icon::Power => {
            arc(0.0, 0.5, 6.0, -50.0, 230.0);
            seg(0.0, -7.0, 0.0, -0.5);
        }
        Icon::Globe => {
            p.circle_stroke(c, 6.5 * u, st);
            seg(-6.5, 0.0, 6.5, 0.0);
            let pts = (0..16)
                .map(|i| {
                    let a = i as f32 / 16.0 * std::f32::consts::TAU;
                    at(2.8 * a.cos(), 6.5 * a.sin())
                })
                .collect();
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.2_f32, color)));
        }
    }
}

fn nav_item(ui: &mut Ui, icon: Icon, label: &str, selected: bool, height: f32) -> Response {
    use theme::*;
    let (r, resp) = clickable(ui, Vec2::new(ui.available_width(), height));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    let p = ui.painter();
    let (fg, ic) = if selected {
        p.add(widgets::rounded_gradient(r, 8.0, WOOD_DARK.lerp_to_gamma(WOOD, 0.35), WOOD_DARK.gamma_multiply(0.3)));
        let bar = ERect::from_min_size(Pos2::new(r.left() + 3.0, r.top() + 9.0), Vec2::new(3.0, r.height() - 18.0));
        p.rect_filled(bar, CornerRadius::same(2), GOLD);
        (TEXT, GOLD_SOFT)
    } else if hot(&resp) {
        p.rect_filled(r, CornerRadius::same(8), HOVER);
        (TEXT, TEXT)
    } else {
        (MUTED, MUTED)
    };
    draw_icon(p, icon, Pos2::new(r.left() + 22.0, r.center().y), 16.0, ic);
    let g = line(ui, label, 14.0, fg, r.width() - 46.0);
    let y = r.center().y - g.size().y / 2.0;
    paint_text(ui, Pos2::new(r.left() + 40.0, y), g);
    resp
}

fn paint_portrait(ui: &Ui, r: ERect, tex: Option<egui::TextureId>, name: &str) {
    match tex {
        Some(t) => {
            let uv = ERect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ui.painter().image(t, r, uv, Color32::WHITE);
        }
        None => {
            ui.painter().rect_filled(r, CornerRadius::same((r.width() * 0.14) as u8), theme::RAISED);
            let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            let g = text(ui, &initial, r.height() * 0.4, theme::GOLD_SOFT);
            paint_centered(ui, r.center(), g);
        }
    }
}

fn mic_active(cfg: &Config, st: &Status) -> bool {
    cfg.audio.enabled && !cfg.audio.muted && st.audio.is_running()
}

fn restore_defaults(cfg: &mut Config) {
    *cfg = Config { language: cfg.language, ..Config::default() };
}

impl SettingsApp {
    fn new(bridge: SharedBridge, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { bridge, wake, tab: Tab::Dashboard, rebinding: None, hotkey_msg: None, logo: None, thumbs: Thumbs::default(), backdrops: Backdrops::default(), picked: None }
    }

    fn go(&mut self, t: Tab, cmds: &mut Vec<UiCommand>) {
        if self.tab == t {
            return;
        }
        self.tab = t;
        if self.rebinding.take().is_some() {
            cmds.push(UiCommand::SuspendHotkeys(false));
        }
        if t == Tab::Audio {
            cmds.push(UiCommand::RefreshDevices);
        }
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
        self.thumbs.sync(ctx, &status.characters);
        let shown_tab = self.tab;
        if self.rebinding.is_none() {
            let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6];
            for (t, k) in Tab::ALL.into_iter().zip(keys) {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, k)) {
                    self.go(t, &mut cmds);
                }
            }
        }

        egui::TopBottomPanel::top("header")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin::symmetric(18, 10)))
            .show(ctx, |ui| {
                let full = ui.max_rect().expand2(Vec2::new(18.0, 10.0));
                let mut back = ui.painter().clone();
                back.set_clip_rect(full);
                widgets::hgradient(&back, full, theme::PANEL.lerp_to_gamma(theme::WOOD_DARK, 0.55), theme::PANEL);
                let edge = ERect::from_min_max(Pos2::new(full.left(), full.bottom() - 1.0), full.max);
                widgets::hgradient(&back, edge, theme::GOLD.gamma_multiply(0.6), theme::LINE);
                ui.horizontal(|ui| {
                    if self.logo.is_none() {
                        if let Ok(img) = crate::render::decode_png(crate::render::ICON_PNG) {
                            let px = crate::render::scale_icon(&img, 64);
                            let rgba: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect();
                            let ci = egui::ColorImage::from_rgba_premultiplied([64, 64], &rgba);
                            self.logo = Some(ctx.load_texture("logo", ci, egui::TextureOptions::LINEAR));
                        }
                    }
                    if let Some(t) = &self.logo {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                        widgets::glow(&back, r.center(), 28.0, theme::GOLD.gamma_multiply(0.25));
                        widgets::cover(ui.painter(), t.id(), r, 7);
                    }
                    ui.label(RichText::new("boop").color(theme::GOLD).size(24.0).strong());
                    ui.label(RichText::new(s.by_author).color(theme::MUTED).size(13.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let resp = if mic_active(&cfg, &status) {
                            pill(ui, s.mic_on, theme::GOLD_SOFT, theme::WOOD_DARK, theme::GOLD, Sense::click())
                        } else {
                            pill(ui, s.mic_off, theme::DIM, theme::TILE, theme::LINE, Sense::click())
                        };
                        if hot(&resp) {
                            ui.painter().rect_stroke(resp.rect, CornerRadius::same(12), Stroke::new(1.0_f32, theme::GOLD_SOFT), StrokeKind::Inside);
                        }
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(s.open_audio).clicked() {
                            self.go(Tab::Audio, &mut cmds);
                        }
                    });
                });
            });

        egui::SidePanel::left("tabs")
            .exact_width(SIDEBAR_W)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin::symmetric(10, 12)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                // Tighten the navigation on short windows so it never runs into the footer.
                let nav_h = ((ui.available_height() - 190.0) / 6.0 - 4.0).clamp(26.0, 36.0);
                for (i, t) in Tab::ALL.into_iter().enumerate() {
                    let resp = nav_item(ui, t.icon(), t.label(lang), self.tab == t, nav_h);
                    if resp.on_hover_text(format!("Ctrl+{}", i + 1)).clicked() {
                        self.go(t, &mut cmds);
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let w = ui.available_width();
                    let (r, resp) = clickable(ui, Vec2::new(w, 32.0));
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, s.quit_boop));
                    let hovered = hot(&resp);
                    let fg = if hovered { theme::BAD } else { theme::MUTED };
                    panel_rect(
                        ui.painter(),
                        r,
                        8,
                        if hovered { theme::HOVER } else { theme::TILE },
                        Stroke::new(1.0_f32, if hovered { theme::BAD } else { theme::LINE }),
                    );
                    draw_icon(ui.painter(), Icon::Power, Pos2::new(r.left() + 20.0, r.center().y), 14.0, fg);
                    let g = line(ui, s.quit_boop, 13.5, fg, w - 42.0);
                    let y = r.center().y - g.size().y / 2.0;
                    paint_text(ui, Pos2::new(r.left() + 36.0, y), g);
                    if resp.clicked() {
                        cmds.push(UiCommand::Quit);
                    }
                    hint(ui, s.autosave_hint);
                    divider(ui);
                    let (seg, _) = ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::hover());
                    panel_rect(ui.painter(), seg, 7, theme::TILE, Stroke::new(1.0_f32, theme::LINE));
                    let half = seg.width() / Language::ALL.len() as f32;
                    for (i, l) in Language::ALL.into_iter().enumerate() {
                        let r = ERect::from_min_size(seg.min + Vec2::new(half * i as f32, 0.0), Vec2::new(half, ROW_H)).shrink(2.0);
                        let selected = cfg.language == l;
                        let resp = cell_response(ui, r, ("language", i), l.native_name(), selected);
                        if selected {
                            panel_rect(ui.painter(), r, 5, theme::WOOD_DARK, Stroke::new(1.0_f32, theme::GOLD));
                        } else if hot(&resp) {
                            ui.painter().rect_filled(r, CornerRadius::same(5), theme::HOVER);
                        }
                        let g = line(ui, l.short_name(), 12.5, if selected { theme::TEXT } else { theme::MUTED }, r.width() - 6.0);
                        paint_centered(ui, r.center(), g);
                        if resp.on_hover_text(l.native_name()).clicked() {
                            cfg.language = l;
                        }
                    }
                    ui.allocate_ui_with_layout(Vec2::new(w, 16.0), Layout::left_to_right(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        draw_icon(ui.painter(), Icon::Globe, r.center(), 13.0, theme::MUTED);
                        section_label(ui, s.language);
                    });
                });
            });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG)).show(ctx, |ui| {
            egui::ScrollArea::vertical().id_salt(self.tab).auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin { left: 20, right: 14, top: 16, bottom: 16 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                        panel_rect(ui.painter(), r, 10, theme::GOLD.gamma_multiply(0.12), Stroke::new(1.0_f32, theme::GOLD.gamma_multiply(0.3)));
                        draw_icon(ui.painter(), self.tab.icon(), r.center(), 20.0, theme::GOLD_SOFT);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.heading(RichText::new(self.tab.label(cfg.language)).color(theme::TEXT));
                            ui.label(RichText::new(self.tab.description(cfg.language)).color(theme::MUTED).size(13.0));
                        });
                    });
                    ui.add_space(14.0);
                    match self.tab {
                        Tab::Dashboard => self.dashboard(ui, &mut cfg, &status, &mut cmds),
                        Tab::Character => self.character(ui, &mut cfg, &status, &mut cmds),
                        Tab::Input => self.input(ui, &mut cfg, &status, &mut cmds),
                        Tab::Audio => self.audio(ui, &mut cfg, &status, &mut cmds),
                        Tab::Overlay => self.overlay(ui, &mut cfg, &status),
                        Tab::Performance => self.performance(ui, &mut cfg, &status),
                    }
                });
            });
        });

        self.thumbs.flush(ctx);
        if cfg.language != before.language || self.tab != shown_tab {
            ctx.request_repaint();
        }

        let audio_on = cfg.audio.enabled;
        let picked = self.picked.take();
        if cfg != before || !cmds.is_empty() || picked.is_some() {
            cfg.validate();
            let mut b = lock(&self.bridge);
            if let Some(path) = picked {
                // The modal picker blocks this frame, so keep changes made meanwhile.
                let mut latest = b.config.clone();
                latest.overlay.background = cfg.overlay.background;
                latest.overlay.background_path = path;
                latest.validate();
                b.config = latest;
                b.ui_dirty = true;
            } else if cfg != before {
                b.config = cfg;
                b.ui_dirty = true;
            }
            b.commands.extend(cmds);
            drop(b);
            (self.wake)();
        }

        let refresh = match self.tab {
            Tab::Audio if audio_on || status.preview || status.audio.is_running() => Duration::from_millis(50),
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

    fn dashboard(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status, cmds: &mut Vec<UiCommand>) {
        let lang = cfg.language;
        let s = lang.strings();
        let mut jump = None;
        let info = current_character(st, &cfg.character.pack);
        let name = info.map_or("FJ_Dev", |c| c.name.as_str());
        let tex = info.and_then(|c| self.thumbs.get(&c.id));
        let (banner, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 108.0), Sense::hover());
        let p = ui.painter().clone();
        p.add(widgets::rounded_gradient(banner, 14.0, theme::WOOD_DARK.lerp_to_gamma(theme::WOOD, 0.3), theme::CARD));
        p.rect_stroke(banner, CornerRadius::same(14), Stroke::new(1.0_f32, theme::GOLD.gamma_multiply(0.35)), StrokeKind::Inside);
        let hero = banner.shrink(12.0);
        let pic = ERect::from_min_size(hero.min, Vec2::splat(hero.height()));
        widgets::glow(&p.with_clip_rect(banner.shrink(1.0)), pic.center(), 80.0, theme::GOLD.gamma_multiply(0.22));
        paint_portrait(ui, pic, tex, name);
        p.rect_stroke(pic, CornerRadius::same(12), Stroke::new(1.5_f32, theme::GOLD.gamma_multiply(0.7)), StrokeKind::Inside);

        let btn_w = text(ui, s.customize, 14.0, theme::TEXT).size().x + 28.0;
        let btn_r = ERect::from_min_size(Pos2::new(hero.right() - btn_w - 4.0, hero.center().y - ROW_H / 2.0), Vec2::new(btn_w, ROW_H));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("customize").max_rect(btn_r));
        if primary_button(&mut child, s.customize).clicked() {
            jump = Some(Tab::Character);
        }

        let x = pic.right() + 16.0;
        let tw = btn_r.left() - x - 12.0;
        let caption = line(ui, s.character, 11.5, theme::GOLD, tw);
        let title = line(ui, name, 21.0, theme::TEXT, tw);
        let sub = line(ui, &format!("{} · {}", cfg.character.skin.label(lang), cfg.character.prop.label(lang)), 12.5, theme::MUTED, tw);
        paint_text(ui, Pos2::new(x, hero.top() + 1.0), caption);
        paint_text(ui, Pos2::new(x, hero.top() + 16.0), title);
        paint_text(ui, Pos2::new(x, hero.top() + 44.0), sub);
        let state = line(ui, st.state.label(lang), 12.5, theme::GOLD_SOFT, tw - 14.0);
        let dot = Pos2::new(x + 4.0, hero.top() + 72.0);
        p.circle_filled(dot, 5.5, theme::GOOD.gamma_multiply(0.22));
        p.circle_filled(dot, 3.2, theme::GOOD);
        paint_text(ui, Pos2::new(x + 14.0, hero.top() + 64.0), state);
        ui.add_space(6.0);

        card(ui, s.status, |ui| {
            let pad = if EXTRA_MODES_ENABLED {
                let v = if !cfg.input.gamepad_enabled { s.off } else if st.gamepad { s.gamepad_connected } else { s.gamepad_missing };
                (v, (cfg.input.gamepad_enabled && st.gamepad).then_some(true))
            } else {
                (s.in_development, None)
            };
            let mic_ok = match &st.audio {
                AudioStatus::Running(_) => Some(true),
                AudioStatus::Error(_) => Some(false),
                _ => None,
            };
            let mut mic = st.audio.label(lang);
            if cfg.audio.enabled && cfg.audio.muted {
                mic.push_str(s.muted_suffix);
            }
            let cells: [(&str, &str, Option<bool>); 8] = [
                (s.overlay, if cfg.overlay.visible { s.visible } else { s.hidden }, cfg.overlay.visible.then_some(true)),
                (s.behavior, st.state.label(lang), Some(true)),
                (s.desk_mode, cfg.character.prop.label(lang), None),
                (s.animation, cfg.character.animation_override.label(lang), None),
                (s.keyboard, if st.keyboard_on { s.monitored } else { s.off }, st.keyboard_on.then_some(true)),
                (s.mouse, if st.mouse_on { s.monitored } else { s.off }, st.mouse_on.then_some(true)),
                (s.microphone, &mic, mic_ok),
                (s.gamepad, pad.0, pad.1),
            ];
            let rects = grid(ui, cells.len(), 150.0, 4, 6.0, |_, _, _| 44.0);
            for (r, (k, v, ok)) in rects.into_iter().zip(cells) {
                status_tile(ui, r, k, v, ok);
            }
        });
        card(ui, s.quick_toggles, |ui| {
            toggle_grid(
                ui,
                "quick",
                190.0,
                3,
                &mut [
                    (&mut cfg.overlay.visible, s.show_overlay, None),
                    (&mut cfg.overlay.click_through, s.click_through, None),
                    (&mut cfg.overlay.always_on_top, s.always_on_top, None),
                    (&mut cfg.audio.enabled, s.mic_reaction, None),
                    (&mut cfg.input.keyboard_enabled, s.monitor_keyboard, None),
                    (&mut cfg.input.mouse_enabled, s.monitor_mouse, None),
                ],
            );
        });
        let mut details = false;
        card_with(
            ui,
            s.resource_summary,
            |ui| details = link_button(ui, s.view_performance).clicked(),
            |ui| stats(ui, &st.perf, lang),
        );
        if details {
            jump = Some(Tab::Performance);
        }
        card(ui, s.app_and_updates, |ui| {
            self.updates(ui, st, lang, cmds);
            let mut startup = st.startup;
            toggle_grid(
                ui,
                "app",
                240.0,
                2,
                &mut [(&mut startup, s.start_with_windows, None), (&mut cfg.app.check_updates, s.check_updates_auto, None)],
            );
            if startup != st.startup {
                cmds.push(UiCommand::SetStartup(startup));
            }
        });
        if let Some(t) = jump {
            self.go(t, cmds);
        }
    }

    fn updates(&mut self, ui: &mut Ui, st: &Status, lang: Language, cmds: &mut Vec<UiCommand>) {
        let s = lang.strings();
        egui::Frame::new()
            .fill(theme::TILE)
            .stroke(Stroke::new(1.0_f32, theme::LINE))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let busy = matches!(st.update, UpdateState::Checking | UpdateState::Downloading);
                let action = match &st.update {
                    UpdateState::Available(_) => Some((s.update_download, UiCommand::DownloadUpdate)),
                    UpdateState::Ready => Some((s.update_install, UiCommand::InstallUpdate)),
                    _ => None,
                };
                let bw = |l: &str| text(ui, l, 14.0, theme::TEXT).size().x + 28.0;
                let buttons = bw(s.check_updates) + action.map_or(0.0, |(l, _)| bw(l) + 8.0);
                let total = ui.available_width();
                let stacked = total - buttons < 220.0;
                let info_w = if stacked { total } else { total - buttons - 12.0 };
                let info = |ui: &mut Ui| {
                    ui.vertical(|ui| {
                        ui.set_width(info_w);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(format!("boop · {} {}", s.version, env!("CARGO_PKG_VERSION"))).size(15.0));
                        let (msg, color) = match &st.update {
                            UpdateState::Idle => (s.update_idle.to_owned(), theme::MUTED),
                            UpdateState::Checking => (s.update_checking.to_owned(), theme::MUTED),
                            UpdateState::UpToDate => (s.update_latest.to_owned(), theme::GOOD),
                            UpdateState::Available(v) => (lang.update_available(v), theme::GOLD_SOFT),
                            UpdateState::Downloading => (s.update_downloading.to_owned(), theme::MUTED),
                            UpdateState::Ready => (s.update_ready.to_owned(), theme::GOLD_SOFT),
                            UpdateState::Failed(e) => (lang.update_failed(e), theme::BAD),
                        };
                        let r = ui.add(egui::Label::new(RichText::new(msg).color(color).small()).wrap());
                        if let UpdateState::Failed(e) = &st.update {
                            r.on_hover_text(e.as_str());
                        }
                    });
                };
                let mut actions = |ui: &mut Ui| {
                    if let Some((label, cmd)) = action {
                        if primary_button(ui, label).clicked() {
                            cmds.push(cmd);
                        }
                    }
                    if ui.add_enabled(!busy, egui::Button::new(s.check_updates)).clicked() {
                        cmds.push(UiCommand::CheckUpdates);
                    }
                };
                if stacked {
                    info(ui);
                    ui.horizontal_wrapped(actions);
                } else {
                    ui.horizontal(|ui| {
                        info(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| actions(ui));
                    });
                }
            });
    }

    fn position_editor(ui: &mut Ui, cfg: &mut Config, st: &Status) {
        let s = cfg.language.strings();
        let (mut x, mut y) = match (cfg.overlay.x, cfg.overlay.y) {
            (Some(x), Some(y)) => (x, y),
            _ => st.position,
        };
        row(ui, s.position, |ui| {
            let a = ui.add_sized([78.0, ROW_H], egui::DragValue::new(&mut x).prefix("X  ").speed(1.0));
            let b = ui.add_sized([78.0, ROW_H], egui::DragValue::new(&mut y).prefix("Y  ").speed(1.0));
            if a.changed() || b.changed() {
                cfg.overlay.x = Some(x);
                cfg.overlay.y = Some(y);
            }
            if ui.button(s.reset).on_hover_text(s.reset_position_hint).clicked() {
                cfg.overlay.x = None;
                cfg.overlay.y = None;
            }
        });
    }

    fn character(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status, cmds: &mut Vec<UiCommand>) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.character_and_skin, |ui| {
            let current = current_character(st, &cfg.character.pack).map(|c| c.id.clone());
            let list = &st.characters;
            let cells = grid(ui, list.len(), 70.0, 12, 8.0, |_, _, w| w.min(84.0) + 24.0);
            for (r, c) in cells.into_iter().zip(list.iter()) {
                let selected = current.as_deref() == Some(c.id.as_str());
                let resp = cell_response(ui, r, ("char", &c.id), &c.name, selected);
                if ui.is_rect_visible(r) {
                    let (fill, stroke) = tile_style(selected, &resp);
                    panel_rect(ui.painter(), r, 10, fill, stroke);
                    let side = r.height() - 24.0 - 10.0;
                    let pic = ERect::from_min_size(Pos2::new(r.center().x - side / 2.0, r.top() + 6.0), Vec2::splat(side));
                    let tex = self.thumbs.get(&c.id);
                    paint_portrait(ui, pic, tex, &c.name);
                    if selected {
                        check_badge(ui.painter(), pic.right_top() + Vec2::new(-6.0, 6.0), 7.5);
                    }
                    let color = if selected { theme::GOLD_SOFT } else { theme::TEXT };
                    let g = line(ui, &c.name, 12.5, color, r.width() - 8.0);
                    let elided = g.elided;
                    paint_centered(ui, Pos2::new(r.center().x, r.bottom() - 14.0), g);
                    if elided {
                        resp.clone().on_hover_text(c.name.as_str());
                    }
                }
                if resp.clicked() {
                    cfg.character.pack = c.id.clone();
                }
            }

            divider(ui);
            skin_picker(ui, &mut cfg.character.skin, lang);
            divider(ui);

            ui.horizontal_wrapped(|ui| {
                section_label(ui, s.custom_packs);
                ui.add_space(4.0);
                if ui.button(s.open_packs).clicked() {
                    cmds.push(UiCommand::OpenPacks);
                }
                // Portraits are regenerated once the reloaded list arrives.
                if ui.button(s.reload_packs).clicked() {
                    cmds.push(UiCommand::ReloadPacks);
                }
            });
            hint(ui, s.packs_hint);
        });

        card(ui, s.reactions, |ui| {
            let c = &mut cfg.character;
            toggle_grid(
                ui,
                "reactions",
                260.0,
                2,
                &mut [
                    (&mut c.intense_reactions, s.intense_reactions, Some(s.intense_reactions_desc)),
                    (&mut c.idle_animations, s.idle_animations, Some(s.idle_animations_desc)),
                    (&mut c.breathing, s.breathing, Some(s.breathing_desc)),
                    (&mut c.blinking, s.blinking, Some(s.blinking_desc)),
                ],
            );
            if c.animation_override != AnimationOverride::Auto {
                note(ui, s.reactions_hint);
            }
        });

        card(ui, s.desk_mode, |ui| {
            desk_modes(ui, &mut cfg.character.prop, lang);
            if EXTRA_MODES_ENABLED {
                toggle(ui, &mut cfg.character.transitions, s.transitions);
                hint(ui, s.desk_mode_hint);
            }
        });

        card(ui, s.appearance, |ui| {
            slider(ui, s.size, &mut cfg.overlay.size, OverlayConfig::SIZE_RANGE.0..=OverlayConfig::SIZE_RANGE.1, " px");
            slider(ui, s.scale, &mut cfg.overlay.scale, OverlayConfig::SCALE_RANGE.0..=OverlayConfig::SCALE_RANGE.1, "×");
            percent_slider(ui, s.opacity, &mut cfg.overlay.opacity, 10.0..=100.0);
            Self::position_editor(ui, cfg, st);
            hint(ui, &lang.final_size(cfg.overlay.pixel_size()));
        });
        card(ui, s.animation, |ui| {
            row(ui, s.animation_mode, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for m in AnimationOverride::ALL {
                        if chip(ui, m.label(lang), cfg.character.animation_override == m).clicked() {
                            cfg.character.animation_override = m;
                        }
                    }
                });
            });
            hint(ui, s.animation_mode_hint);
            slider(ui, s.animation_speed, &mut cfg.character.animation_speed, 0.25..=3.0, "×");
        });
        card(ui, s.sleep, |ui| {
            toggle_desc(ui, &mut cfg.character.sleep_enabled, s.sleep_enabled, s.sleep_desc);
            ui.add_enabled_ui(cfg.character.sleep_enabled, |ui| {
                for (label, v, range) in [
                    (s.drowsy_after, &mut cfg.character.idle_timeout_secs, 5.0..=3600.0),
                    (s.drowsy_duration, &mut cfg.character.drowsy_secs, 1.0..=600.0),
                ] {
                    row(ui, label, |ui| {
                        slider_widget(
                            ui,
                            egui::Slider::new(v, range)
                                .logarithmic(true)
                                .suffix(s.seconds_suffix)
                                .custom_formatter(|n, _| format!("{n:.0}")),
                        )
                    });
                }
            });
        });
    }

    fn input(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status, cmds: &mut Vec<UiCommand>) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.input_monitoring, |ui| {
            toggle_grid(
                ui,
                "input",
                220.0,
                2,
                &mut [
                    (&mut cfg.input.keyboard_enabled, s.react_keyboard, None),
                    (&mut cfg.input.mouse_enabled, s.react_mouse, None),
                ],
            );
            ui.add_enabled_ui(cfg.input.mouse_enabled, |ui| {
                slider(ui, s.mouse_sensitivity, &mut cfg.input.mouse_sensitivity, 0.1..=5.0, "×");
                row(ui, s.mouse_threshold, |ui| {
                    slider_widget(ui, egui::Slider::new(&mut cfg.input.mouse_threshold, 0.0..=100.0).custom_formatter(trim_number));
                });
                hint(ui, &format!("{} {}", s.mouse_threshold_hint, lang.mouse_range(st.mouse_range)));
            });
            if EXTRA_MODES_ENABLED {
                toggle(ui, &mut cfg.input.gamepad_enabled, s.react_gamepad);
            } else {
                locked_row(ui, s.react_gamepad, lang);
            }
            divider(ui);
            section_label(ui, s.hand_animation);
            toggle_desc(ui, &mut cfg.input.finger_clicks, s.finger_clicks, s.finger_clicks_desc);
            ui.add_enabled_ui(cfg.input.finger_clicks, |ui| {
                ui.indent("click_effects", |ui| {
                    toggle_desc(ui, &mut cfg.input.click_effects, s.click_effects, s.click_effects_desc);
                });
            });
            note(ui, s.input_privacy);
        });
        card(ui, s.global_hotkeys, |ui| {
            toggle(ui, &mut cfg.hotkeys.enabled, s.enable_hotkeys);
            hint(ui, s.hotkey_hint);
            let conflicts = hotkeys::find_conflicts(&cfg.hotkeys);
            let total = ui.available_width();
            let clear_w = text(ui, s.clear, 14.0, theme::TEXT).size().x + 24.0;
            let key_w = (total * 0.32).clamp(130.0, 190.0);
            let lw = (total - key_w - clear_w - 16.0).max(100.0);
            for action in HotkeyAction::ALL {
                let available = action.available();
                ui.horizontal(|ui| {
                    let color = if available { theme::TEXT } else { theme::DIM };
                    let g = wrapped(ui, action.label(lang), 14.0, color, lw);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(lw, g.size().y.max(ROW_H)), Sense::hover());
                    let y = r.center().y - g.size().y / 2.0;
                    paint_text(ui, Pos2::new(r.left(), y), g);
                    if !available {
                        locked_badge(ui, s.in_development).on_hover_text(s.locked_mode_hint);
                        return;
                    }
                    let binding = action.binding(&cfg.hotkeys);
                    let capturing = self.rebinding == Some(action);
                    let (label, fg) = if capturing {
                        (s.press_shortcut, theme::GOLD_SOFT)
                    } else if binding.is_empty() {
                        (s.no_binding, theme::MUTED)
                    } else {
                        (binding, theme::TEXT)
                    };
                    let (kr, resp) = clickable(ui, Vec2::new(key_w, ROW_H));
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
                    let (fill, stroke) = if capturing {
                        (theme::WOOD_DARK, Stroke::new(1.5_f32, theme::GOLD_SOFT))
                    } else if hot(&resp) {
                        (theme::HOVER, Stroke::new(1.0_f32, theme::GOLD))
                    } else {
                        (theme::SUNKEN, Stroke::new(1.0_f32, theme::WOOD_DARK))
                    };
                    panel_rect(ui.painter(), kr, 7, fill, stroke);
                    let caps = !capturing && !binding.is_empty() && widgets::keycaps(ui.painter(), kr, binding, hot(&resp));
                    if !caps {
                        let g = line(ui, label, 13.5, fg, key_w - 12.0);
                        paint_centered(ui, kr.center(), g);
                    }
                    if resp.clicked() {
                        self.hotkey_msg = None;
                        if capturing {
                            self.rebinding = None;
                            cmds.push(UiCommand::SuspendHotkeys(false));
                        } else {
                            self.rebinding = Some(action);
                            cmds.push(UiCommand::SuspendHotkeys(true));
                        }
                    }
                    let empty = action.binding(&cfg.hotkeys).is_empty();
                    if ui.add_enabled(!empty, egui::Button::new(s.clear).min_size(Vec2::new(clear_w, ROW_H))).clicked() {
                        action.binding_mut(&mut cfg.hotkeys).clear();
                    }
                });
                if !available {
                    continue;
                }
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
                    error_text(ui, &e);
                }
            }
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
            toggle_desc(ui, &mut cfg.audio.enabled, s.enable_mic, s.enable_mic_desc);
            ui.add_enabled_ui(cfg.audio.enabled, |ui| {
                ui.indent("mute", |ui| toggle_desc(ui, &mut cfg.audio.muted, s.mute, s.mute_desc));
            });
            divider(ui);
            row(ui, s.input_device, |ui| {
                let current = if cfg.audio.device.is_empty() { s.system_default } else { cfg.audio.device.as_str() };
                let rw = text(ui, s.refresh, 14.0, theme::TEXT).size().x + 24.0;
                let w = (ui.available_width() - rw - 8.0).clamp(120.0, 420.0);
                let mut next = None;
                combo("mic_device", w, current).show_ui(ui, |ui| {
                    if ui.selectable_label(cfg.audio.device.is_empty(), s.system_default).clicked() {
                        next = Some(String::new());
                    }
                    for d in &st.devices {
                        if ui.selectable_label(&cfg.audio.device == d, d).clicked() {
                            next = Some(d.clone());
                        }
                    }
                });
                if let Some(d) = next {
                    cfg.audio.device = d;
                }
                if ui.button(s.refresh).clicked() {
                    cmds.push(UiCommand::RefreshDevices);
                }
            });
            if !cfg.audio.device.is_empty() && !st.devices.contains(&cfg.audio.device) {
                error_text(ui, s.device_missing);
            }
            let ok = match &st.audio {
                AudioStatus::Running(_) => Some(true),
                AudioStatus::Error(_) => Some(false),
                _ => None,
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, status_color(ok));
                let color = if ok == Some(false) { theme::BAD } else { theme::MUTED };
                ui.add(egui::Label::new(RichText::new(st.audio.label(lang)).color(color).small()).wrap());
            });
        });

        card(ui, s.input_level, |ui| {
            level_meter(ui, st.levels.level, st.levels.envelope, cfg.audio.noise_gate);
            hint(ui, s.noise_gate_hint);
            ui.horizontal(|ui| {
                mouth_preview(ui, st.mouth);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(lang.mouth_opening(st.mouth));
                    let clicked = if st.preview {
                        primary_button(ui, s.stop_mouth_test).clicked()
                    } else {
                        ui.button(s.test_mouth).clicked()
                    };
                    if clicked {
                        cmds.push(UiCommand::SetPreview(!st.preview));
                    }
                    hint(ui, s.mouth_test_hint);
                });
            });
        });

        card(ui, s.response, |ui| {
            slider(ui, s.sensitivity, &mut cfg.audio.sensitivity, 0.1..=20.0, "×");
            slider(ui, s.noise_gate, &mut cfg.audio.noise_gate, 0.0..=0.9, "");
            slider(ui, s.smoothing, &mut cfg.audio.smoothing, 0.0..=1.0, "");
            slider(ui, s.mouth_speed, &mut cfg.audio.mouth_speed, 0.0..=1.0, "");
            slider(ui, s.min_opening, &mut cfg.audio.mouth_min, 1..=3, "");
            slider(ui, s.max_opening, &mut cfg.audio.mouth_max, 1..=3, "");
            if cfg.audio.mouth_min > cfg.audio.mouth_max {
                cfg.audio.mouth_max = cfg.audio.mouth_min;
            }
            note(ui, s.audio_privacy);
        });
    }

    fn overlay(&mut self, ui: &mut Ui, cfg: &mut Config, st: &Status) {
        let lang = cfg.language;
        let s = lang.strings();
        card(ui, s.window, |ui| {
            let o = &mut cfg.overlay;
            toggle_grid(
                ui,
                "window",
                260.0,
                2,
                &mut [
                    (&mut o.visible, s.show_overlay, Some(s.show_overlay_desc)),
                    (&mut o.always_on_top, s.always_on_top_long, Some(s.always_on_top_desc)),
                    (&mut o.click_through, s.click_through_long, Some(s.click_through_desc)),
                    (&mut o.lock_position, s.lock_position, Some(s.lock_position_desc)),
                    (&mut o.mic_indicator, s.mic_indicator, Some(s.mic_indicator_desc)),
                ],
            );
        });
        card(ui, s.frame_and_background, |ui| {
            section_label(ui, s.border);
            let cells = grid(ui, BorderStyle::ALL.len(), 150.0, 3, 8.0, |_, _, _| 48.0);
            for (r, b) in cells.into_iter().zip(BorderStyle::ALL) {
                let label = border_label(b, lang);
                let selected = cfg.overlay.border == b;
                let resp = cell_response(ui, r, ("border", b as u8), label, selected);
                let (fill, stroke) = tile_style(selected, &resp);
                panel_rect(ui.painter(), r, 9, fill, stroke);
                let sw = ERect::from_center_size(Pos2::new(r.left() + 26.0, r.center().y), Vec2::splat(30.0));
                paint_border_sample(ui.painter(), sw, b);
                let g = wrapped(ui, label, 13.5, theme::TEXT, r.width() - 60.0);
                let y = r.center().y - g.size().y / 2.0;
                paint_text(ui, Pos2::new(r.left() + 50.0, y), g);
                if resp.clicked() {
                    cfg.overlay.border = b;
                }
            }

            ui.add_space(4.0);
            section_label(ui, s.background);
            let cells = grid(ui, BackgroundKind::ALL.len(), 100.0, 6, 8.0, |_, _, _| 86.0);
            for (r, k) in cells.into_iter().zip(BackgroundKind::ALL) {
                let label = background_label(k, lang);
                let selected = cfg.overlay.background == k;
                let resp = cell_response(ui, r, ("bg", k as u8), label, selected);
                let (fill, stroke) = tile_style(selected, &resp);
                panel_rect(ui.painter(), r, 9, fill, stroke);
                let sw = ERect::from_min_max(r.min + Vec2::splat(6.0), Pos2::new(r.right() - 6.0, r.bottom() - 28.0));
                match self.backdrops.get(ui.ctx(), k) {
                    Some(t) => widgets::cover(ui.painter(), t, sw, 6),
                    None => paint_background_sample(ui.painter(), sw, k),
                }
                let tag = if k.needs_file() {
                    Some(s.bg_file_tag)
                } else if k.is_animated() {
                    Some(s.bg_live)
                } else {
                    None
                };
                if let Some(tag) = tag {
                    let g = text(ui, tag, 10.5, theme::TEXT);
                    let tr = ERect::from_min_size(sw.min + Vec2::splat(4.0), g.size() + Vec2::new(8.0, 2.0));
                    ui.painter().rect_filled(tr, CornerRadius::same(4), Color32::from_black_alpha(170));
                    paint_centered(ui, tr.center(), g);
                }
                if selected {
                    check_badge(ui.painter(), sw.right_top() + Vec2::new(-9.0, 9.0), 7.0);
                }
                let g = line(ui, label, 12.5, if selected { theme::GOLD_SOFT } else { theme::TEXT }, r.width() - 8.0);
                paint_centered(ui, Pos2::new(r.center().x, r.bottom() - 14.0), g);
                if resp.clicked() {
                    cfg.overlay.background = k;
                }
            }

            let kind = cfg.overlay.background;
            if kind.needs_file() {
                ui.add_space(2.0);
                row(ui, s.bg_file, |ui| {
                    if ui.button(s.choose_file).clicked() {
                        if let Some(path) = crate::backdrop::pick_file_in(kind, lang) {
                            cfg.overlay.background_path = path.clone();
                            self.picked = Some(path);
                        }
                    }
                    let path = &cfg.overlay.background_path;
                    let name = std::path::Path::new(path)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| s.no_file.to_owned());
                    let r = ui.add(egui::Label::new(RichText::new(name).color(theme::MUTED)).truncate());
                    if !path.is_empty() {
                        r.on_hover_text(path.as_str());
                    }
                });
            }
            if kind != BackgroundKind::None {
                percent_slider(ui, s.background_dim, &mut cfg.overlay.background_dim, 0.0..=80.0);
            }
            if let Some(e) = &st.background_error {
                // An empty selection is already explained next to the file button.
                if !(e == "no file selected" && cfg.overlay.background_path.is_empty()) {
                    error_text(ui, lang.background_error(e, kind == BackgroundKind::Video)).on_hover_text(e.as_str());
                }
            }
            if kind.is_animated() {
                hint(ui, s.background_hint);
            }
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
                row(ui, s.monitor, |ui| {
                    let w = ui.available_width().min(320.0);
                    combo("monitor", w, name(current, &st.monitors[current])).show_ui(ui, |ui| {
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
                row(ui, s.snap_to, |ui| {
                    let corners = [
                        (s.top_left, w.x, w.y, 0.0, 0.0),
                        (s.top_right, w.right() - size, w.y, 1.0, 0.0),
                        (s.bottom_left, w.x, w.bottom() - size, 0.0, 1.0),
                        (s.bottom_right, w.right() - size, w.bottom() - size, 1.0, 1.0),
                    ];
                    let cw = ((ui.available_width() - 6.0) / 2.0).min(157.0);
                    let (area, _) = ui.allocate_exact_size(Vec2::new(cw * 2.0 + 6.0, ROW_H * 2.0 + 6.0), Sense::hover());
                    for (i, (label, cx, cy, fx, fy)) in corners.into_iter().enumerate() {
                        let r = ERect::from_min_size(area.min + Vec2::new(fx * (cw + 6.0), fy * (ROW_H + 6.0)), Vec2::new(cw, ROW_H));
                        let here = cfg.overlay.x == Some(cx) && cfg.overlay.y == Some(cy);
                        let resp = cell_response(ui, r, ("corner", i), label, here);
                        let (fill, stroke) = tile_style(here, &resp);
                        let p = ui.painter();
                        panel_rect(p, r, 7, fill, stroke);
                        let screen = ERect::from_center_size(Pos2::new(r.left() + 17.0, r.center().y), Vec2::new(16.0, 12.0));
                        p.rect_stroke(screen, CornerRadius::same(2), Stroke::new(1.0_f32, theme::MUTED), StrokeKind::Inside);
                        let dot = ERect::from_min_size(screen.min + Vec2::new(2.0 + fx * 7.0, 2.0 + fy * 4.0), Vec2::new(5.0, 4.0));
                        p.rect_filled(dot, CornerRadius::ZERO, theme::GOLD_SOFT);
                        let g = line(ui, label, 13.0, theme::TEXT, r.width() - 38.0);
                        let ty = r.center().y - g.size().y / 2.0;
                        paint_text(ui, Pos2::new(r.left() + 32.0, ty), g);
                        if resp.clicked() {
                            cfg.overlay.x = Some(cx);
                            cfg.overlay.y = Some(cy);
                        }
                    }
                });
            }
        });
        card(ui, s.screen_capture, |ui| {
            toggle_desc(ui, &mut cfg.overlay.capture_friendly, s.capture_friendly, s.capture_hint);
            divider(ui);
            row(ui, s.backdrop, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for b in Backdrop::ALL {
                        let label = b.label(lang);
                        let selected = cfg.overlay.backdrop == b;
                        let g = text(ui, label, 13.5, theme::TEXT);
                        let (r, resp) = clickable(ui, Vec2::new(g.size().x + 40.0, ROW_H));
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, label));
                        let (fill, stroke) = tile_style(selected, &resp);
                        panel_rect(ui.painter(), r, 7, fill, stroke);
                        let c = Pos2::new(r.left() + 15.0, r.center().y);
                        match b.rgb() {
                            Some([cr, cg, cb]) => {
                                ui.painter().circle_filled(c, 6.0, Color32::from_rgb(cr, cg, cb));
                            }
                            None => checker(ui.painter(), ERect::from_center_size(c, Vec2::splat(12.0))),
                        }
                        let y = r.center().y - g.size().y / 2.0;
                        paint_text(ui, Pos2::new(r.left() + 28.0, y), g);
                        if resp.clicked() {
                            cfg.overlay.backdrop = b;
                        }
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
            stats(ui, &st.perf, lang);
            hint(ui, &lang.logic_rate(st.perf.tick_hz, st.perf.target_fps));
        });
        card(ui, s.performance_settings, |ui| {
            toggle_desc(ui, &mut cfg.performance.power_saving, s.power_saving, s.power_saving_hint);
            slider(ui, s.max_fps, &mut cfg.performance.max_fps, 15..=60, "");
            slider(ui, s.idle_fps, &mut cfg.performance.idle_fps, 1..=30, "");
        });
        card(ui, s.diagnostic_log, |ui| {
            row(ui, s.log_level, |ui| {
                let mut next = None;
                combo("log_level", 160.0, lang.log_level(&cfg.log_level)).show_ui(ui, |ui| {
                    for l in ["off", "error", "warn", "info", "debug", "trace"] {
                        if ui.selectable_label(cfg.log_level == l, lang.log_level(l)).clicked() {
                            next = Some(l);
                        }
                    }
                });
                if let Some(l) = next {
                    cfg.log_level = l.to_owned();
                }
            });
            egui::Frame::new()
                .fill(theme::SUNKEN)
                .stroke(Stroke::new(1.0_f32, theme::LINE))
                .inner_margin(Margin::same(10))
                .corner_radius(CornerRadius::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let logs = crate::logging::recent();
                    if logs.is_empty() {
                        hint(ui, s.log_empty);
                    } else {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        egui::ScrollArea::vertical().id_salt("logs").max_height(160.0).stick_to_bottom(true).show(ui, |ui| {
                            for line in logs {
                                ui.add(egui::Label::new(RichText::new(line).monospace().color(theme::MUTED)).selectable(true).wrap());
                            }
                        });
                    }
                });
        });
        card(ui, s.reset_section, |ui| {
            hint(ui, s.restore_defaults_hint);
            let g = text(ui, s.restore_defaults, 14.0, theme::TEXT);
            let (r, resp) = clickable(ui, Vec2::new(g.size().x + 28.0, ROW_H));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, s.restore_defaults));
            let hovered = hot(&resp);
            panel_rect(
                ui.painter(),
                r,
                7,
                if hovered { theme::HOVER } else { theme::RAISED },
                Stroke::new(1.0_f32, if hovered { theme::BAD } else { theme::WOOD_DARK }),
            );
            paint_centered(ui, r.center(), g);
            if resp.clicked() {
                restore_defaults(cfg);
                self.hotkey_msg = None;
            }
        });
    }
}

fn current_character<'a>(st: &'a Status, id: &str) -> Option<&'a CharacterInfo> {
    // A missing pack falls back to the default character.
    st.characters
        .iter()
        .find(|c| c.id == id)
        .or_else(|| st.characters.iter().find(|c| c.id == crate::characters::DEFAULT_CHARACTER))
}

fn status_tile(ui: &mut Ui, r: ERect, name: &str, value: &str, ok: Option<bool>) {
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(8), theme::TILE);
    p.circle_filled(Pos2::new(r.left() + 13.0, r.top() + 14.0), 3.5, status_color(ok));
    let k = line(ui, name, 11.5, theme::MUTED, r.width() - 32.0);
    paint_text(ui, Pos2::new(r.left() + 23.0, r.top() + 7.0), k);
    let v = line(ui, value, 13.5, theme::TEXT, r.width() - 20.0);
    let elided = v.elided;
    paint_text(ui, Pos2::new(r.left() + 10.0, r.top() + 22.0), v);
    if elided {
        ui.interact(r, ui.id().with(("status", name)), Sense::hover()).on_hover_text(value);
    }
}

fn skin_picker(ui: &mut Ui, skin: &mut Skin, lang: Language) {
    let s = lang.strings();
    let hover_id = ui.id().with("skin_hover");
    let hovered: Option<usize> = ui.data(|d| d.get_temp(hover_id)).flatten();
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 18.0), Layout::left_to_right(Align::Center), |ui| {
        section_label(ui, s.skin);
        ui.label(RichText::new(skin.label(lang)).color(theme::GOLD_SOFT).size(13.0));
        if let Some(h) = hovered.and_then(|i| Skin::ALL.get(i)).filter(|h| **h != *skin) {
            ui.label(RichText::new(format!("/ {}", h.label(lang))).color(theme::MUTED).size(13.0));
        }
    });
    let mut now = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, sk) in Skin::ALL.into_iter().enumerate() {
            let (r, resp) = clickable(ui, Vec2::splat(34.0));
            let selected = *skin == sk;
            let label = sk.label(lang);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, label));
            let c = r.center();
            let p = ui.painter();
            let rad = if hot(&resp) && !selected { 12.5 } else { 11.5 };
            let ink = match sk.color() {
                Some([cr, cg, cb]) => {
                    p.circle_filled(c, rad, Color32::from_rgb(cr, cg, cb));
                    p.circle_stroke(c, rad, Stroke::new(1.0_f32, Color32::from_white_alpha(40)));
                    let luma = cr as u32 * 3 + cg as u32 * 6 + cb as u32;
                    if luma > 1500 { theme::SUNKEN } else { theme::TEXT }
                }
                None => {
                    // Original: a two-tone swatch of the default look.
                    p.circle_filled(c, rad, theme::WOOD_LIGHT);
                    let half = (0..=12)
                        .map(|k| {
                            let a = std::f32::consts::FRAC_PI_4 + std::f32::consts::PI * k as f32 / 12.0;
                            c + Vec2::angled(a) * rad
                        })
                        .collect();
                    p.add(egui::Shape::convex_polygon(half, Color32::from_rgb(0x4E, 0x4E, 0x56), Stroke::NONE));
                    p.circle_stroke(c, rad, Stroke::new(1.0_f32, Color32::from_white_alpha(40)));
                    theme::TEXT
                }
            };
            if selected {
                p.circle_stroke(c, 15.5, Stroke::new(2.0_f32, theme::GOLD_SOFT));
                draw_check(p, c, 5.0, Stroke::new(2.0_f32, ink));
            } else if hot(&resp) {
                p.circle_stroke(c, 15.5, Stroke::new(1.0_f32, theme::MUTED));
            }
            if resp.hovered() {
                now = Some(i);
                resp.show_tooltip_text(label);
            }
            if resp.clicked() {
                *skin = sk;
            }
        }
    });
    if now != hovered {
        ui.data_mut(|d| d.insert_temp(hover_id, now));
        ui.ctx().request_repaint();
    }
}

fn mode_icon(m: PropMode) -> Icon {
    match m {
        PropMode::Keyboard | PropMode::Auto => Icon::Keyboard,
        PropMode::Driving => Icon::Wheel,
        PropMode::Gamepad => Icon::Pad,
    }
}

fn desk_modes(ui: &mut Ui, prop: &mut PropMode, lang: Language) {
    let s = lang.strings();
    if EXTRA_MODES_ENABLED {
        ui.horizontal_wrapped(|ui| {
            for m in PropMode::ALL.into_iter().filter(|m| !m.is_locked()) {
                if chip(ui, m.label(lang), *prop == m).clicked() {
                    *prop = m;
                }
            }
        });
        return;
    }
    let modes = [PropMode::Keyboard, PropMode::Driving, PropMode::Gamepad];
    let badge = badge_size(ui, s.in_development);
    let min_w = (badge.x + 20.0).max(150.0);
    let cells = grid(ui, modes.len(), min_w, 3, 8.0, |_, _, _| 54.0);
    for (r, m) in cells.into_iter().zip(modes) {
        let label = m.label(lang);
        if m.is_locked() {
            let resp = ui.interact(r, ui.id().with(("mode", m as u8)), Sense::hover());
            let p = ui.painter();
            panel_rect(p, r, 9, theme::LOCKED, Stroke::new(1.0_f32, theme::LINE));
            draw_icon(p, mode_icon(m), Pos2::new(r.left() + 20.0, r.top() + 17.0), 15.0, theme::DIM);
            let g = line(ui, label, 13.5, theme::DIM, r.width() - 44.0);
            let y = r.top() + 17.0 - g.size().y / 2.0;
            paint_text(ui, Pos2::new(r.left() + 35.0, y), g);
            let b = ERect::from_min_size(Pos2::new(r.left() + 10.0, r.bottom() - badge.y - 6.0), badge);
            paint_badge(ui, b, s.in_development);
            resp.on_hover_cursor(egui::CursorIcon::NotAllowed).on_hover_text(s.locked_mode_hint);
        } else {
            let selected = *prop == m;
            let resp = cell_response(ui, r, ("mode", m as u8), label, selected);
            let (fill, stroke) = tile_style(selected, &resp);
            let p = ui.painter();
            panel_rect(p, r, 9, fill, stroke);
            draw_icon(p, mode_icon(m), Pos2::new(r.left() + 20.0, r.top() + 17.0), 15.0, theme::GOLD_SOFT);
            let g = line(ui, label, 13.5, theme::TEXT, r.width() - 44.0);
            let y = r.top() + 17.0 - g.size().y / 2.0;
            paint_text(ui, Pos2::new(r.left() + 35.0, y), g);
            if selected {
                let c = Pos2::new(r.left() + 20.0, r.bottom() - 16.0);
                check_badge(ui.painter(), c, 7.0);
                let g = line(ui, s.selected, 12.0, theme::GOLD_SOFT, r.width() - 44.0);
                let y = c.y - g.size().y / 2.0;
                paint_text(ui, Pos2::new(r.left() + 35.0, y), g);
            }
            if resp.clicked() {
                *prop = m;
            }
        }
    }
}

/// A disabled option with the in-development badge beside it.
fn locked_row(ui: &mut Ui, label: &str, lang: Language) {
    let s = lang.strings();
    ui.horizontal_wrapped(|ui| {
        let (r, _) = ui.allocate_exact_size(SWITCH, Sense::hover());
        panel_rect(ui.painter(), r, 9, theme::LOCKED, Stroke::new(1.0_f32, theme::LINE));
        ui.painter().circle_filled(Pos2::new(r.left() + r.height() / 2.0, r.center().y), r.height() / 2.0 - 3.5, theme::DIM);
        ui.add_space(2.0);
        ui.label(RichText::new(label).color(theme::DIM)).on_hover_text(s.locked_mode_hint);
        locked_badge(ui, s.in_development).on_hover_text(s.locked_mode_hint);
    });
}

fn border_label(b: BorderStyle, lang: Language) -> &'static str {
    let s = lang.strings();
    match b {
        BorderStyle::None => s.border_none,
        BorderStyle::Classic => s.border_classic,
        BorderStyle::Glow => s.border_glow,
    }
}

fn background_label(k: BackgroundKind, lang: Language) -> &'static str {
    let s = lang.strings();
    match k {
        BackgroundKind::None => s.bg_none,
        BackgroundKind::Image => s.bg_image,
        BackgroundKind::Video => s.bg_video,
        BackgroundKind::Aurora => s.bg_aurora,
        BackgroundKind::Embers => s.bg_embers,
        BackgroundKind::Grid => s.bg_grid,
    }
}

fn checker(p: &egui::Painter, r: ERect) {
    p.rect_filled(r, CornerRadius::ZERO, Color32::from_gray(0x50));
    let h = r.size() / 2.0;
    p.rect_filled(ERect::from_min_size(r.min, h), CornerRadius::ZERO, Color32::from_gray(0x80));
    p.rect_filled(ERect::from_min_size(r.min + h, h), CornerRadius::ZERO, Color32::from_gray(0x80));
}

fn paint_border_sample(p: &egui::Painter, r: ERect, b: BorderStyle) {
    use theme::*;
    p.rect_filled(r, CornerRadius::same(5), SUNKEN);
    match b {
        BorderStyle::None => {
            p.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.0_f32, DIM), StrokeKind::Inside);
            p.line_segment([r.left_bottom() + Vec2::new(7.0, -7.0), r.right_top() + Vec2::new(-7.0, 7.0)], Stroke::new(1.2_f32, DIM));
        }
        BorderStyle::Classic => {
            p.rect_stroke(r, CornerRadius::same(5), Stroke::new(4.0_f32, WOOD), StrokeKind::Inside);
            p.rect_stroke(r.shrink(4.0), CornerRadius::same(2), Stroke::new(1.2_f32, GOLD), StrokeKind::Inside);
        }
        BorderStyle::Glow => {
            p.rect_stroke(r, CornerRadius::same(5), Stroke::new(5.0_f32, GOLD.gamma_multiply(0.25)), StrokeKind::Inside);
            p.rect_stroke(r.shrink(1.5), CornerRadius::same(4), Stroke::new(1.5_f32, GOLD_SOFT), StrokeKind::Inside);
        }
    }
}

fn paint_background_sample(p: &egui::Painter, r: ERect, k: BackgroundKind) {
    let cr = CornerRadius::same(6);
    let c = r.center();
    let at = |x: f32, y: f32| Pos2::new(r.left() + r.width() * x, r.top() + r.height() * y);
    match k {
        BackgroundKind::None => {
            p.rect_filled(r, cr, theme::SUNKEN);
            checker(p, ERect::from_center_size(c, Vec2::splat(16.0)));
        }
        BackgroundKind::Image => {
            p.rect_filled(r, cr, Color32::from_rgb(0x34, 0x3A, 0x40));
            let o = c + Vec2::new(8.0, 3.0);
            p.add(egui::Shape::convex_polygon(
                vec![o + Vec2::new(-14.0, 9.0), o + Vec2::new(-4.0, -5.0), o + Vec2::new(6.0, 9.0)],
                theme::MUTED,
                Stroke::NONE,
            ));
            p.add(egui::Shape::convex_polygon(
                vec![o + Vec2::new(-2.0, 9.0), o + Vec2::new(6.0, -1.0), o + Vec2::new(14.0, 9.0)],
                theme::DIM,
                Stroke::NONE,
            ));
            p.circle_filled(o + Vec2::new(9.0, -8.0), 3.0, theme::GOLD_SOFT);
        }
        BackgroundKind::Video => {
            p.rect_filled(r, cr, Color32::from_rgb(0x34, 0x3A, 0x40));
            let o = c + Vec2::new(8.0, 3.0);
            p.add(egui::Shape::convex_polygon(
                vec![o + Vec2::new(-6.0, -9.0), o + Vec2::new(9.0, 0.0), o + Vec2::new(-6.0, 9.0)],
                theme::MUTED,
                Stroke::NONE,
            ));
        }
        BackgroundKind::Aurora => {
            p.rect_filled(r, cr, Color32::from_rgb(0x12, 0x1C, 0x2C));
            for (i, col) in [Color32::from_rgb(0x3C, 0xC8, 0x9A), Color32::from_rgb(0x5A, 0x8C, 0xE0), Color32::from_rgb(0x9A, 0x6C, 0xD8)].into_iter().enumerate() {
                let pts = (0..=10)
                    .map(|j| {
                        let x = 0.06 + 0.88 * j as f32 / 10.0;
                        at(x, 0.45 + i as f32 * 0.14 + (x * 7.0 + i as f32).sin() * 0.1)
                    })
                    .collect();
                p.add(egui::Shape::line(pts, Stroke::new(3.0_f32, col.gamma_multiply(0.8))));
            }
        }
        BackgroundKind::Embers => {
            p.rect_filled(r, cr, Color32::from_rgb(0x26, 0x16, 0x12));
            for (x, y, s) in [(0.15, 0.75, 2.0), (0.3, 0.55, 1.5), (0.45, 0.8, 2.4), (0.55, 0.35, 1.6), (0.68, 0.62, 2.2), (0.8, 0.3, 1.4), (0.86, 0.78, 1.8), (0.38, 0.3, 1.2)] {
                p.circle_filled(at(x, y), s, Color32::from_rgb(0xF0, 0x96, 0x3C));
            }
        }
        BackgroundKind::Grid => {
            p.rect_filled(r, cr, Color32::from_rgb(0x1E, 0x12, 0x2C));
            let col = Stroke::new(1.0_f32, Color32::from_rgb(0xD0, 0x5C, 0xC8));
            let horizon = 0.45;
            p.circle_filled(at(0.62, 0.3), 6.0, Color32::from_rgb(0xF0, 0xA0, 0x50));
            p.rect_filled(ERect::from_min_max(at(0.0, horizon), r.max), CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 }, Color32::from_rgb(0x1E, 0x12, 0x2C));
            for y in [horizon, 0.62, 0.82] {
                p.line_segment([at(0.04, y), at(0.96, y)], col);
            }
            for i in -3..=3 {
                let f = i as f32;
                p.line_segment([at(0.5 + f * 0.05, horizon), at(0.5 + f * 0.14, 0.95)], col);
            }
        }
    }
}

fn stats(ui: &mut Ui, perf: &PerfStats, lang: Language) {
    let s = lang.strings();
    let target = perf.target_fps.max(1) as f32;
    let load = |f: f32| if f > 0.8 { theme::BAD } else if f > 0.5 { theme::GOLD } else { theme::GOOD };
    let cpu = perf.cpu / 10.0;
    let ram = perf.ram_mb / 256.0;
    let frame = perf.frame_ms / (1000.0 / target);
    let items = [
        ("CPU", format!("{:.1}%", perf.cpu), cpu, load(cpu)),
        ("RAM", format!("{:.0} MB", perf.ram_mb), ram, load(ram)),
        ("FPS", format!("{:.0}", perf.fps), perf.fps / target, theme::GOLD),
        (s.frame_time, format!("{:.2} ms", perf.frame_ms), frame, load(frame)),
    ];
    let cells = grid(ui, items.len(), 110.0, 4, 8.0, |_, _, _| 68.0);
    for (r, (name, value, frac, color)) in cells.into_iter().zip(items) {
        panel_rect(ui.painter(), r, 9, theme::SUNKEN, Stroke::new(1.0_f32, theme::LINE));
        let k = line(ui, name, 12.0, theme::MUTED, r.width() - 24.0);
        paint_text(ui, r.min + Vec2::new(12.0, 8.0), k);
        let v = line(ui, &value, 18.0, theme::GOLD_SOFT, r.width() - 24.0);
        paint_text(ui, r.min + Vec2::new(12.0, 26.0), v);
        let track = ERect::from_min_max(Pos2::new(r.left() + 12.0, r.bottom() - 12.0), Pos2::new(r.right() - 12.0, r.bottom() - 8.0));
        widgets::bar(ui.painter(), track, frac, color);
    }
}

fn level_meter(ui: &mut Ui, level: f32, envelope: f32, gate: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    widgets::level_meter(ui.painter(), rect, level, envelope, gate);
}

fn mouth_preview(ui: &mut Ui, mouth: u8) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(96.0, 76.0), Sense::hover());
    let p = ui.painter();
    panel_rect(p, rect, 10, theme::SUNKEN, Stroke::new(1.0_f32, theme::LINE));
    let c = rect.center();
    let h = [3.0, 10.0, 20.0, 32.0][mouth.min(3) as usize];
    let w = [40.0, 36.0, 40.0, 44.0][mouth.min(3) as usize];
    let m = ERect::from_center_size(c, Vec2::new(w, h));
    p.rect_filled(m, CornerRadius::same((h / 2.0) as u8), theme::WOOD);
    p.rect_stroke(m, CornerRadius::same((h / 2.0) as u8), Stroke::new(1.5_f32, theme::GOLD), StrokeKind::Inside);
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

    fn preview_status() -> Status {
        Status {
            monitors: crate::overlay::monitors(),
            characters: Arc::new(crate::characters::list()),
            keyboard_on: true,
            mouse_on: true,
            audio: AudioStatus::Running("Microphone".into()),
            devices: vec!["Microphone".into()],
            levels: AudioLevels { level: 0.4, envelope: 0.3, mouth: 2 },
            mouth: 2,
            perf: PerfStats { cpu: 0.1, ram_mb: 18.0, fps: 8.0, tick_hz: 8.0, frame_ms: 0.4, target_fps: 8 },
            update: UpdateState::UpToDate,
            mouse_range: 12.0,
            ..Default::default()
        }
    }

    fn dump_tabs(d: &std::path::Path, config: Config, status: Status, prefix: &str, w: u32, h: u32) {
        let chars = status.characters.clone();
        let bridge = Arc::new(Mutex::new(Bridge { config, ui_dirty: false, status, commands: Vec::new() }));
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut app = SettingsApp::new(bridge, Arc::new(|| {}));
        app.thumbs.load_all_now(&ctx, &chars);
        let mut raster = ui_backend::Rasterizer::new();
        let names = ["dashboard", "character", "input", "audio", "overlay", "performance"];
        for (t, n) in Tab::ALL.into_iter().zip(names) {
            app.tab = t;
            for _ in 0..3 {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w as f32, h as f32))),
                    ..Default::default()
                };
                let out = ctx.run(raw, |ctx| {
                    app.frame(ctx, FrameInput { captures: Vec::new() });
                });
                raster.update_textures(&out.textures_delta);
                let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
                raster.paint(w as usize, h as usize, theme::BG, &prims, out.pixels_per_point);
                raster.free_textures(&out.textures_delta);
            }
            let px: Vec<u32> = raster.buf.iter().map(|p| p | 0xFF00_0000).collect();
            crate::preview::save(d, &format!("{prefix}{n}"), w, h, &px);
        }
    }

    #[test]
    #[ignore]
    fn dump_ui_previews() {
        let Some(d) = crate::preview::dir() else { return };
        let mut config = Config::default();
        config.overlay.border = BorderStyle::Classic;
        config.overlay.background = BackgroundKind::Aurora;
        dump_tabs(&d, config, preview_status(), "ui_", 1000, 760);
    }

    /// Full-height pages in both languages for checking layout.
    #[test]
    #[ignore]
    fn dump_layout_checks() {
        let Some(d) = crate::preview::dir() else { return };
        for (lang, tag) in [(Language::English, "en"), (Language::Indonesian, "id")] {
            let mut config = Config { language: lang, ..Config::default() };
            config.overlay.border = BorderStyle::Classic;
            config.overlay.background = BackgroundKind::Video;
            config.overlay.background_path = "C:\\Videos\\a rather long background video file name.mp4".into();
            config.character.skin = Skin::Ocean;
            let mut st = preview_status();
            st.update = UpdateState::Available("0.5.0".into());
            st.background_error = Some("video decoding failed".into());
            st.hotkey_errors = vec![(HotkeyAction::ToggleOverlay, HotkeyIssue::InUse)];
            dump_tabs(&d, config.clone(), st.clone(), &format!("{tag}_"), 900, 1900);
            dump_tabs(&d, config, st, &format!("{tag}_min_"), 760, 2300);
        }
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

    #[test]
    fn text_stays_inside_the_window() {
        fn collect(shape: &egui::Shape, out: &mut Vec<(ERect, String)>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                egui::Shape::Text(t) if !t.galley.text().is_empty() => {
                    out.push((ERect::from_min_size(t.pos, t.galley.size()), t.galley.text().to_owned()));
                }
                _ => {}
            }
        }
        for language in Language::ALL {
            for width in [760.0, 900.0] {
                let mut config = Config { language, ..Config::default() };
                config.overlay.background = BackgroundKind::Image;
                let bridge = Arc::new(Mutex::new(Bridge {
                    config,
                    ui_dirty: false,
                    status: Status {
                        monitors: crate::overlay::monitors(),
                        characters: Arc::new(vec![CharacterInfo { id: "fj".into(), name: "FJ_Dev".into() }]),
                        update: UpdateState::Available("9.9.9".into()),
                        ..Default::default()
                    },
                    commands: Vec::new(),
                }));
                let ctx = egui::Context::default();
                apply_theme(&ctx);
                let mut app = SettingsApp::new(bridge.clone(), Arc::new(|| {}));
                for t in Tab::ALL {
                    app.tab = t;
                    let mut texts = Vec::new();
                    for _ in 0..2 {
                        let raw = egui::RawInput {
                            screen_rect: Some(ERect::from_min_size(Pos2::ZERO, Vec2::new(width, 3000.0))),
                            ..Default::default()
                        };
                        let out = ctx.run(raw, |ctx| {
                            app.frame(ctx, FrameInput { captures: Vec::new() });
                        });
                        texts.clear();
                        out.shapes.iter().for_each(|s| collect(&s.shape, &mut texts));
                    }
                    for (r, s) in texts {
                        assert!(r.right() <= width - 8.0, "{language:?} {t:?} at {width}: {s:?} ends at {}", r.right());
                    }
                }
                assert!(!lock(&bridge).ui_dirty, "rendering must not mutate config");
            }
        }
    }

    #[test]
    fn navigation_shortcuts_and_idle_repaint() {
        let bridge = Arc::new(Mutex::new(Bridge {
            config: Config::default(),
            ui_dirty: false,
            status: Status::default(),
            commands: Vec::new(),
        }));
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut app = SettingsApp::new(bridge.clone(), Arc::new(|| {}));
        let mut time = 0.0;
        let mut run = |app: &mut SettingsApp, events: Vec<egui::Event>| {
            time += 1.0;
            let raw = egui::RawInput {
                screen_rect: Some(ERect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 680.0))),
                time: Some(time),
                events,
                ..Default::default()
            };
            ctx.run(raw, |ctx| {
                app.frame(ctx, FrameInput { captures: Vec::new() });
            })
        };
        run(&mut app, Vec::new());
        let key = egui::Event::Key { key: egui::Key::Num4, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::CTRL };
        run(&mut app, vec![key]);
        assert_eq!(app.tab, Tab::Audio);
        assert!(lock(&bridge).commands.contains(&UiCommand::RefreshDevices));
        // An idle settings page settles instead of repainting continuously.
        run(&mut app, Vec::new());
        let out = run(&mut app, Vec::new());
        assert!(out.viewport_output[&egui::ViewportId::ROOT].repaint_delay > Duration::ZERO);
    }

    #[test]
    fn switch_toggles_on_click() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let mut on = false;
        let frame = |events: Vec<egui::Event>, on: &mut bool| {
            let raw = egui::RawInput {
                screen_rect: Some(ERect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
                events,
                ..Default::default()
            };
            let mut rect = ERect::NOTHING;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    rect = toggle_desc(ui, on, "Switch", "Description").rect;
                });
            });
            rect
        };
        let at = frame(Vec::new(), &mut on).center();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(at)], &mut on);
        frame(vec![button(true)], &mut on);
        frame(vec![button(false)], &mut on);
        assert!(on);
    }

    #[test]
    fn restoring_defaults_keeps_language() {
        let mut cfg = Config { language: Language::Indonesian, ..Config::default() };
        cfg.overlay.size = 500;
        cfg.character.skin = Skin::Rose;
        restore_defaults(&mut cfg);
        assert_eq!(cfg, Config { language: Language::Indonesian, ..Config::default() });
    }

    #[test]
    fn thumbnails_load_lazily_and_settle() {
        let ctx = egui::Context::default();
        let list = Arc::new(vec![CharacterInfo { id: "fj".into(), name: "FJ_Dev".into() }]);
        let mut t = Thumbs::default();
        t.sync(&ctx, &list);
        assert!(t.items.is_empty());
        assert!(t.get("fj").is_none());
        t.flush(&ctx);
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while t.worker.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
            t.sync(&ctx, &list);
        }
        assert!(t.worker.is_none());
        assert!(t.get("fj").is_some());
    }
}
