//! egui settings window. It exists only while it is open.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Dashboard,
    Character,
    Input,
    Audio,
    Overlay,
    Performance,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::Dashboard,
        Tab::Character,
        Tab::Input,
        Tab::Audio,
        Tab::Overlay,
        Tab::Performance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Dashboard => "Dasbor",
            Tab::Character => "Karakter",
            Tab::Input => "Input & Pintasan",
            Tab::Audio => "Audio",
            Tab::Overlay => "Overlay",
            Tab::Performance => "Performa",
        }
    }
}

#[cfg(windows)]
pub use platform::SettingsHost;

#[cfg(windows)]
mod platform {
    use super::Tab;
    use crate::animation::{demo_mouth, AnimationOverride};
    use crate::assets::{self, CHARACTER_NAME};
    use crate::audio::AudioStatus;
    use crate::config::{Config, HotkeyConfig, LOG_LEVELS};
    use crate::hotkeys::{self, Hotkey, HotkeyAction};
    use crate::state::{Bridge, Status, UiCommand};
    use crate::WINDOW_TITLE;
    use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{self, Sender};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    const CREAM: Color32 = Color32::from_rgb(250, 243, 226);
    const PAPER: Color32 = Color32::from_rgb(255, 250, 238);
    const LINEN: Color32 = Color32::from_rgb(240, 228, 203);
    const SAGE: Color32 = Color32::from_rgb(126, 156, 118);
    const SAGE_DARK: Color32 = Color32::from_rgb(86, 116, 82);
    const SAGE_LIGHT: Color32 = Color32::from_rgb(214, 226, 200);
    const WOOD: Color32 = Color32::from_rgb(150, 104, 66);
    const WOOD_LIGHT: Color32 = Color32::from_rgb(214, 178, 136);
    const BARK: Color32 = Color32::from_rgb(74, 52, 36);
    const CLAY: Color32 = Color32::from_rgb(184, 92, 64);
    const HONEY: Color32 = Color32::from_rgb(222, 170, 84);

    enum HostMsg {
        Open,
        Stop,
    }

    /// Lazily starts a UI thread on first use. The settings window and its
    /// resources are created when opened and dropped when closed.
    pub struct SettingsHost {
        bridge: Arc<Bridge>,
        tx: Option<Sender<HostMsg>>,
        thread: Option<JoinHandle<()>>,
    }

    impl SettingsHost {
        pub fn new(bridge: Arc<Bridge>) -> Self {
            Self {
                bridge,
                tx: None,
                thread: None,
            }
        }

        pub fn open(&mut self) {
            if self.bridge.ui_open.swap(true, Ordering::AcqRel) {
                self.bridge.ui_focus.store(true, Ordering::Release);
                return;
            }
            self.bridge.ui_close.store(false, Ordering::Release);
            if self.tx.is_none() {
                let (tx, rx) = mpsc::channel();
                let bridge = self.bridge.clone();
                let spawned = std::thread::Builder::new()
                    .name("boop-settings".into())
                    .spawn(move || {
                        while let Ok(HostMsg::Open) = rx.recv() {
                            let b = bridge.clone();
                            let res =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    run_window(b)
                                }));
                            match res {
                                Ok(Ok(())) => {}
                                Ok(Err(e)) => {
                                    tracing::error!("settings window failed: {e}");
                                    crate::win::show_error(
                                        "Jendela pengaturan tidak dapat dibuka.",
                                    );
                                }
                                Err(_) => tracing::error!("settings window panicked"),
                            }
                            bridge.ui_open.store(false, Ordering::Release);
                            bridge.wake();
                        }
                    });
                match spawned {
                    Ok(t) => {
                        self.tx = Some(tx);
                        self.thread = Some(t);
                    }
                    Err(e) => {
                        tracing::error!("could not start settings thread: {e}");
                        self.bridge.ui_open.store(false, Ordering::Release);
                        return;
                    }
                }
            }
            if let Some(tx) = &self.tx {
                if tx.send(HostMsg::Open).is_err() {
                    self.bridge.ui_open.store(false, Ordering::Release);
                }
            }
        }
    }

    impl Drop for SettingsHost {
        fn drop(&mut self) {
            self.bridge.ui_close.store(true, Ordering::Release);
            if let Some(tx) = self.tx.take() {
                let _ = tx.send(HostMsg::Stop);
            }
            if let Some(t) = self.thread.take() {
                let start = Instant::now();
                while !t.is_finished() && start.elapsed() < Duration::from_secs(2) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if t.is_finished() {
                    let _ = t.join();
                }
            }
        }
    }

    fn run_window(bridge: Arc<Bridge>) -> eframe::Result {
        let mut viewport = egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size([860.0, 620.0])
            .with_min_inner_size([680.0, 480.0]);
        if let Ok(icon) = assets::icon() {
            viewport = viewport.with_icon(Arc::new(egui::IconData {
                rgba: icon.pixels,
                width: icon.width,
                height: icon.height,
            }));
        }
        let options = eframe::NativeOptions {
            viewport,
            centered: true,
            run_and_return: true,
            event_loop_builder: Some(Box::new(|builder| {
                use winit::platform::windows::EventLoopBuilderExtWindows;
                builder.with_any_thread(true);
            })),
            ..Default::default()
        };
        eframe::run_native(
            WINDOW_TITLE,
            options,
            Box::new(move |cc| {
                apply_theme(&cc.egui_ctx);
                // Creating the winit loop replaces raw input registration; reclaim it.
                bridge.wake();
                bridge.send(UiCommand::RefreshAudio);
                Ok(Box::new(SettingsApp::new(bridge)))
            }),
        )
    }

    fn apply_theme(ctx: &egui::Context) {
        ctx.set_theme(egui::ThemePreference::Light);
        let mut v = egui::Visuals::light();
        v.panel_fill = CREAM;
        v.window_fill = PAPER;
        v.window_stroke = Stroke::new(1.0_f32, WOOD_LIGHT);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = PAPER;
        v.faint_bg_color = LINEN;
        v.code_bg_color = LINEN;
        v.hyperlink_color = SAGE_DARK;
        v.warn_fg_color = Color32::from_rgb(160, 104, 30);
        v.error_fg_color = CLAY;
        v.selection.bg_fill = SAGE_LIGHT;
        v.selection.stroke = Stroke::new(1.0_f32, SAGE_DARK);
        v.slider_trailing_fill = true;

        let r = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = PAPER;
        w.noninteractive.weak_bg_fill = PAPER;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, WOOD_LIGHT);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, BARK);
        w.noninteractive.corner_radius = r;
        w.inactive.bg_fill = LINEN;
        w.inactive.weak_bg_fill = LINEN;
        w.inactive.bg_stroke = Stroke::new(1.0_f32, WOOD_LIGHT);
        w.inactive.fg_stroke = Stroke::new(1.5_f32, BARK);
        w.inactive.corner_radius = r;
        w.hovered.bg_fill = SAGE_LIGHT;
        w.hovered.weak_bg_fill = SAGE_LIGHT;
        w.hovered.bg_stroke = Stroke::new(1.0_f32, SAGE);
        w.hovered.fg_stroke = Stroke::new(1.5_f32, BARK);
        w.hovered.corner_radius = r;
        w.active.bg_fill = SAGE;
        w.active.weak_bg_fill = SAGE;
        w.active.bg_stroke = Stroke::new(1.0_f32, SAGE_DARK);
        w.active.fg_stroke = Stroke::new(1.5_f32, BARK);
        w.active.corner_radius = r;
        w.open.bg_fill = SAGE_LIGHT;
        w.open.weak_bg_fill = SAGE_LIGHT;
        w.open.bg_stroke = Stroke::new(1.0_f32, SAGE);
        w.open.fg_stroke = Stroke::new(1.0_f32, BARK);
        w.open.corner_radius = r;

        ctx.all_styles_mut(|style| {
            style.visuals = v.clone();
            style.spacing.item_spacing = Vec2::new(10.0, 8.0);
            style.spacing.button_padding = Vec2::new(12.0, 6.0);
            style.spacing.slider_width = 220.0;
            style.spacing.interact_size.y = 24.0;
            for (ts, font) in style.text_styles.iter_mut() {
                font.size = match ts {
                    egui::TextStyle::Heading => 21.0,
                    egui::TextStyle::Small => 11.5,
                    _ => 14.5,
                };
            }
        });
    }

    struct SettingsApp {
        bridge: Arc<Bridge>,
        tab: Tab,
        hotkey_drafts: [String; 4],
        hotkey_seen: HotkeyConfig,
        recording: Option<HotkeyAction>,
        preview_test: Option<Instant>,
        opened: Instant,
    }

    impl SettingsApp {
        fn new(bridge: Arc<Bridge>) -> Self {
            let hk = bridge.lock().config.hotkeys.clone();
            let drafts = HotkeyAction::ALL.map(|a| a.binding(&hk).to_string());
            Self {
                bridge,
                tab: Tab::Dashboard,
                hotkey_drafts: drafts,
                hotkey_seen: hk,
                recording: None,
                preview_test: None,
                opened: Instant::now(),
            }
        }
    }

    impl eframe::App for SettingsApp {
        fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            if self.bridge.ui_close.load(Ordering::Acquire) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if self.bridge.ui_focus.swap(false, Ordering::AcqRel) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }

            let (original, status) = {
                let s = self.bridge.lock();
                (s.config.clone(), s.status.clone())
            };
            let mut cfg = original.clone();
            let was_recording = self.recording.is_some();
            let mic_live = cfg.audio.reaction_active() && self.bridge.audio.is_running();

            egui::SidePanel::left("nav")
                .exact_width(178.0)
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(LINEN)
                        .inner_margin(Margin::same(14)),
                )
                .show(ctx, |ui| {
                    ui.label(RichText::new("boop").size(30.0).strong().color(WOOD));
                    ui.label(RichText::new("oleh FJ_Dev").small().color(WOOD));
                    ui.add_space(16.0);
                    for tab in Tab::ALL {
                        let selected = self.tab == tab;
                        let text =
                            RichText::new(tab.label()).color(if selected { PAPER } else { BARK });
                        let btn = egui::Button::new(text)
                            .fill(if selected {
                                SAGE_DARK
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(ui.available_width(), 34.0));
                        if ui.add(btn).clicked() {
                            self.tab = tab;
                            self.recording = None;
                        }
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        if ui.button("Keluar dari boop").clicked() {
                            self.bridge.send(UiCommand::Quit);
                        }
                        ui.add_space(6.0);
                        mic_badge(ui, mic_live);
                    });
                });

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(CREAM)
                        .inner_margin(Margin::same(20)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(RichText::new(self.tab.label()).strong().color(WOOD));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if mic_live {
                                mic_badge(ui, true);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .id_salt(self.tab.label())
                        .auto_shrink([false, false])
                        .show(ui, |ui| match self.tab {
                            Tab::Dashboard => self.dashboard(ui, &mut cfg, &status),
                            Tab::Character => self.character(ui, &mut cfg, &status),
                            Tab::Input => self.input(ui, &mut cfg, &status),
                            Tab::Audio => self.audio(ui, &mut cfg, &status),
                            Tab::Overlay => self.overlay(ui, &mut cfg, &status),
                            Tab::Performance => self.performance(ui, &mut cfg, &status),
                        });
                });

            let recording = self.recording.is_some();
            if recording != was_recording {
                self.bridge.send(UiCommand::SuspendHotkeys(recording));
            }

            if cfg != original {
                cfg.validate();
                let mut s = self.bridge.lock();
                s.config = cfg;
                s.config_dirty = true;
                drop(s);
                self.bridge.wake();
            }

            let refresh = if self.tab == Tab::Audio { 33 } else { 250 };
            ctx.request_repaint_after(Duration::from_millis(refresh));
        }
    }

    fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
        egui::Frame::new()
            .fill(PAPER)
            .stroke(Stroke::new(1.0_f32, WOOD_LIGHT))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).strong().size(16.0).color(SAGE_DARK));
                ui.add_space(4.0);
                add(ui);
            });
        ui.add_space(10.0);
    }

    fn row(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).color(WOOD));
            ui.label(value.into());
        });
    }

    fn hint(ui: &mut egui::Ui, text: &str) {
        ui.label(RichText::new(text).small().color(WOOD));
    }

    fn dot(ui: &mut egui::Ui, color: Color32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 5.0, color);
    }

    fn mic_badge(ui: &mut egui::Ui, active: bool) {
        let (fill, text, color) = if active {
            (SAGE_LIGHT, "Mikrofon aktif", SAGE_DARK)
        } else {
            (PAPER, "Mikrofon mati", WOOD_LIGHT)
        };
        egui::Frame::new()
            .fill(fill)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    dot(ui, color);
                    ui.label(RichText::new(text).small());
                });
            });
    }

    fn toggle(ui: &mut egui::Ui, value: &mut bool, label: &str) {
        ui.checkbox(value, label);
    }

    fn slider<N: egui::emath::Numeric>(
        ui: &mut egui::Ui,
        value: &mut N,
        range: std::ops::RangeInclusive<N>,
        label: &str,
        suffix: &str,
    ) {
        ui.add(egui::Slider::new(value, range).text(label).suffix(suffix));
    }

    fn position_controls(ui: &mut egui::Ui, cfg: &mut Config) {
        let (mut x, mut y) = (cfg.overlay.x.unwrap_or(0), cfg.overlay.y.unwrap_or(0));
        ui.add_enabled_ui(!cfg.overlay.locked, |ui| {
            ui.horizontal(|ui| {
                ui.label("Posisi");
                let a = ui.add(egui::DragValue::new(&mut x).prefix("X: ").speed(1.0));
                let b = ui.add(egui::DragValue::new(&mut y).prefix("Y: ").speed(1.0));
                if a.changed() || b.changed() {
                    cfg.overlay.x = Some(x);
                    cfg.overlay.y = Some(y);
                }
            });
        });
        if cfg.overlay.locked {
            hint(ui, "Posisi sedang dikunci.");
        }
    }

    fn animation_picker(ui: &mut egui::Ui, bridge: &Bridge, current: AnimationOverride) {
        ui.horizontal_wrapped(|ui| {
            for mode in AnimationOverride::ALL {
                if ui.selectable_label(current == mode, mode.label()).clicked() {
                    bridge.send(UiCommand::SetAnimation(mode));
                }
            }
        });
    }

    impl SettingsApp {
        fn dashboard(&mut self, ui: &mut egui::Ui, cfg: &mut Config, st: &Status) {
            let audio = self.bridge.audio.info();
            card(ui, "Status", |ui| {
                row(
                    ui,
                    "Overlay:",
                    if cfg.overlay.visible {
                        "Tampil"
                    } else {
                        "Tersembunyi"
                    },
                );
                row(ui, "Karakter:", CHARACTER_NAME);
                row(ui, "Perilaku:", st.behavior.label());
                row(ui, "Animasi:", st.animation.label());
                let onoff = |en: bool, ok: bool| match (en, ok) {
                    (false, _) => "nonaktif",
                    (true, true) => "aktif",
                    (true, false) => "gagal",
                };
                row(
                    ui,
                    "Input:",
                    format!(
                        "Keyboard {}, mouse {}",
                        onoff(cfg.input.keyboard, st.keyboard_ok),
                        onoff(cfg.input.mouse, st.mouse_ok)
                    ),
                );
                let mic = if cfg.audio.enabled && cfg.audio.muted {
                    "Dibisukan".to_string()
                } else {
                    audio.status.label()
                };
                row(ui, "Mikrofon:", mic);
            });
            card(ui, "Tombol cepat", |ui| {
                ui.columns(2, |cols| {
                    toggle(&mut cols[0], &mut cfg.overlay.visible, "Tampilkan overlay");
                    toggle(&mut cols[0], &mut cfg.overlay.click_through, "Tembus klik");
                    toggle(&mut cols[0], &mut cfg.overlay.locked, "Kunci posisi");
                    toggle(&mut cols[1], &mut cfg.audio.enabled, "Reaksi mikrofon");
                    toggle(&mut cols[1], &mut cfg.input.keyboard, "Lacak keyboard");
                    toggle(&mut cols[1], &mut cfg.input.mouse, "Lacak mouse");
                });
                toggle(ui, &mut cfg.performance.power_saving, "Mode hemat daya");
            });
            card(ui, "Ringkasan sumber daya", |ui| {
                let m = st.metrics;
                ui.horizontal(|ui| {
                    stat(ui, "CPU", format!("{:.1}%", m.cpu_percent));
                    stat(ui, "RAM", format!("{:.0} MB", m.ram_mb));
                    stat(ui, "FPS", format!("{:.0}", m.fps));
                    stat(ui, "Waktu frame", format!("{:.2} ms", m.frame_ms));
                });
            });
        }

        fn character(&mut self, ui: &mut egui::Ui, cfg: &mut Config, st: &Status) {
            card(ui, "Tampilan", |ui| {
                row(ui, "Karakter aktif:", CHARACTER_NAME);
                slider(ui, &mut cfg.character.size, 128..=1024, "Ukuran", " px");
                slider(ui, &mut cfg.character.scale, 0.5..=2.0, "Skala", "×");
                hint(
                    ui,
                    &format!("Ukuran akhir: {} px", cfg.character.rendered_size()),
                );
                let mut pct = (cfg.character.opacity * 100.0).round();
                if ui
                    .add(
                        egui::Slider::new(&mut pct, 10.0..=100.0)
                            .text("Opasitas")
                            .suffix("%"),
                    )
                    .changed()
                {
                    cfg.character.opacity = pct / 100.0;
                }
                position_controls(ui, cfg);
            });
            card(ui, "Animasi", |ui| {
                animation_picker(ui, &self.bridge, st.animation);
                toggle(ui, &mut cfg.character.breathing, "Animasi bernapas");
                toggle(ui, &mut cfg.character.blinking, "Berkedip");
                slider(
                    ui,
                    &mut cfg.character.animation_speed,
                    0.25..=3.0,
                    "Kecepatan animasi",
                    "×",
                );
                slider(
                    ui,
                    &mut cfg.character.key_press_ms,
                    40..=600,
                    "Durasi tekan tombol",
                    " ms",
                );
                slider(
                    ui,
                    &mut cfg.character.mouse_sensitivity,
                    0.1..=5.0,
                    "Sensitivitas gerak mouse",
                    "×",
                );
                slider(
                    ui,
                    &mut cfg.character.mouse_range_scale,
                    0.0..=3.0,
                    "Jangkauan mouse",
                    "×",
                );
                hint(
                    ui,
                    &format!("Jangkauan dasar karakter: {:.0} px", st.mouse_range),
                );
            });
            card(ui, "Perilaku", |ui| {
                toggle(
                    ui,
                    &mut cfg.behavior.sleep_enabled,
                    "Mengantuk dan tidur saat diam",
                );
                ui.add_enabled_ui(cfg.behavior.sleep_enabled, |ui| {
                    ui.add(
                        egui::Slider::new(&mut cfg.behavior.idle_timeout_secs, 5.0..=3600.0)
                            .logarithmic(true)
                            .text("Waktu diam sebelum mengantuk")
                            .suffix(" dtk"),
                    );
                    slider(
                        ui,
                        &mut cfg.behavior.drowsy_secs,
                        1.0..=300.0,
                        "Lama mengantuk",
                        " dtk",
                    );
                });
                slider(
                    ui,
                    &mut cfg.behavior.debounce_ms,
                    0..=1000,
                    "Debounce",
                    " ms",
                );
                slider(
                    ui,
                    &mut cfg.behavior.hold_ms,
                    100..=5000,
                    "Tahan status",
                    " ms",
                );
                slider(
                    ui,
                    &mut cfg.behavior.cooldown_ms,
                    0..=5000,
                    "Jeda ulang",
                    " ms",
                );
            });
        }

        fn input(&mut self, ui: &mut egui::Ui, cfg: &mut Config, st: &Status) {
            card(ui, "Pelacakan input", |ui| {
                toggle(ui, &mut cfg.input.keyboard, "Lacak aktivitas keyboard");
                toggle(ui, &mut cfg.input.mouse, "Lacak gerakan mouse");
                slider(
                    ui,
                    &mut cfg.input.mouse_threshold,
                    0..=100,
                    "Ambang gerak mouse",
                    "",
                );
                hint(
                    ui,
                    "boop hanya mendeteksi adanya aktivitas. Tombol yang ditekan dan teks yang diketik tidak pernah disimpan.",
                );
            });

            if cfg.hotkeys != self.hotkey_seen {
                self.hotkey_seen = cfg.hotkeys.clone();
                self.hotkey_drafts = HotkeyAction::ALL.map(|a| a.binding(&cfg.hotkeys).to_string());
            }
            self.capture_hotkey(ui.ctx(), cfg);

            card(ui, "Pintasan global", |ui| {
                toggle(ui, &mut cfg.hotkeys.enabled, "Aktifkan pintasan global");
                let mut draft_cfg = cfg.hotkeys.clone();
                for (i, a) in HotkeyAction::ALL.iter().enumerate() {
                    *a.binding_mut(&mut draft_cfg) = self.hotkey_drafts[i].clone();
                }
                let local = hotkeys::detect_conflicts(&draft_cfg);

                for (i, action) in HotkeyAction::ALL.into_iter().enumerate() {
                    ui.label(RichText::new(action.label()).color(WOOD));
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.hotkey_drafts[i])
                                .desired_width(200.0)
                                .hint_text("Nonaktif"),
                        );
                        if resp.changed() {
                            let text = self.hotkey_drafts[i].trim().to_string();
                            if text.is_empty() {
                                action.binding_mut(&mut cfg.hotkeys).clear();
                            } else if let Ok(hk) = Hotkey::parse(&text) {
                                *action.binding_mut(&mut cfg.hotkeys) = hk.to_string();
                            }
                        }
                        if resp.lost_focus() {
                            if let Ok(hk) = Hotkey::parse(&self.hotkey_drafts[i]) {
                                self.hotkey_drafts[i] = hk.to_string();
                            }
                        }
                        let rec = self.recording == Some(action);
                        if ui
                            .button(if rec { "Tekan kombinasi..." } else { "Rekam" })
                            .clicked()
                        {
                            self.recording = if rec { None } else { Some(action) };
                        }
                        if ui.button("Hapus").clicked() {
                            self.hotkey_drafts[i].clear();
                            action.binding_mut(&mut cfg.hotkeys).clear();
                        }
                    });
                    let conflict = local
                        .iter()
                        .find(|c| c.action == action)
                        .or_else(|| st.hotkey_conflicts.iter().find(|c| c.action == action));
                    if let Some(c) = conflict {
                        ui.label(RichText::new(c.message()).small().color(CLAY));
                    }
                    ui.add_space(4.0);
                }
                if ui.button("Kembalikan bawaan").clicked() {
                    cfg.hotkeys = HotkeyConfig::default();
                    self.hotkey_drafts = HotkeyAction::ALL.map(|a| a.default_binding().to_string());
                }
                hint(
                    ui,
                    "Contoh: Ctrl+Alt+O. Kosongkan untuk menonaktifkan satu pintasan.",
                );
            });
            self.hotkey_seen = cfg.hotkeys.clone();
        }

        fn capture_hotkey(&mut self, ctx: &egui::Context, cfg: &mut Config) {
            let Some(action) = self.recording else { return };
            let pressed = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            let Some((key, m)) = pressed else { return };
            if key == egui::Key::Escape && m.is_none() {
                self.recording = None;
                return;
            }
            let mut parts = Vec::new();
            if m.ctrl {
                parts.push("Ctrl".to_string());
            }
            if m.alt {
                parts.push("Alt".to_string());
            }
            if m.shift {
                parts.push("Shift".to_string());
            }
            parts.push(key_token(key));
            if let Ok(hk) = Hotkey::parse(&parts.join("+")) {
                let text = hk.to_string();
                *action.binding_mut(&mut cfg.hotkeys) = text.clone();
                let idx = HotkeyAction::ALL
                    .iter()
                    .position(|a| *a == action)
                    .unwrap_or(0);
                self.hotkey_drafts[idx] = text;
                self.recording = None;
            }
        }

        fn audio(&mut self, ui: &mut egui::Ui, cfg: &mut Config, st: &Status) {
            let info = self.bridge.audio.info();
            let out = self.bridge.audio.output();

            card(ui, "Perangkat mikrofon", |ui| {
                ui.horizontal(|ui| {
                    toggle(ui, &mut cfg.audio.enabled, "Aktifkan reaksi mikrofon");
                    ui.add_enabled_ui(cfg.audio.enabled, |ui| {
                        toggle(ui, &mut cfg.audio.muted, "Bisukan");
                    });
                });
                ui.horizontal(|ui| {
                    let default_label = "Bawaan sistem";
                    let selected = if cfg.audio.device.is_empty() {
                        default_label.to_string()
                    } else {
                        cfg.audio.device.clone()
                    };
                    egui::ComboBox::from_id_salt("mic_device")
                        .width(320.0)
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut cfg.audio.device,
                                String::new(),
                                default_label,
                            );
                            for d in &info.devices {
                                ui.selectable_value(&mut cfg.audio.device, d.clone(), d);
                            }
                        });
                    if ui.button("Muat ulang").clicked() {
                        self.bridge.send(UiCommand::RefreshAudio);
                    }
                });
                ui.horizontal(|ui| {
                    let c = match info.status {
                        AudioStatus::Running => SAGE_DARK,
                        AudioStatus::Recovering(_) => CLAY,
                        AudioStatus::Starting => HONEY,
                        AudioStatus::Disabled => WOOD_LIGHT,
                    };
                    dot(ui, c);
                    ui.label(info.status.label());
                });
                if !info.active_device.is_empty() {
                    hint(ui, &format!("{} · {}", info.active_device, info.format));
                }
                hint(
                    ui,
                    "Audio diproses secara lokal dan tidak pernah direkam, disimpan, atau dikirim.",
                );
            });

            card(ui, "Level masukan", |ui| {
                level_meter(ui, out.level, out.envelope, cfg.audio.noise_gate);
                hint(ui, "Garis cokelat menandai ambang kebisingan. Batang hijau adalah level yang dihaluskan.");
            });

            card(ui, "Respons mulut", |ui| {
                ui.add(
                    egui::Slider::new(&mut cfg.audio.sensitivity, 0.1..=10.0)
                        .logarithmic(true)
                        .text("Sensitivitas")
                        .suffix("×"),
                );
                slider(
                    ui,
                    &mut cfg.audio.noise_gate,
                    0.0..=0.8,
                    "Ambang kebisingan",
                    "",
                );
                slider(ui, &mut cfg.audio.smoothing, 0.0..=1.0, "Penghalusan", "");
                slider(
                    ui,
                    &mut cfg.audio.mouth_speed,
                    0.25..=3.0,
                    "Kecepatan mulut",
                    "×",
                );
                let before_max = cfg.audio.mouth_max;
                slider(ui, &mut cfg.audio.mouth_min, 1..=3, "Bukaan minimum", "");
                slider(ui, &mut cfg.audio.mouth_max, 1..=3, "Bukaan maksimum", "");
                if cfg.audio.mouth_min > cfg.audio.mouth_max {
                    if cfg.audio.mouth_max != before_max {
                        cfg.audio.mouth_min = cfg.audio.mouth_max;
                    } else {
                        cfg.audio.mouth_max = cfg.audio.mouth_min;
                    }
                }
            });

            card(ui, "Pratinjau mulut", |ui| {
                let testing = self
                    .preview_test
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                let level = if testing {
                    let d = demo_mouth(self.opened.elapsed().as_secs_f64());
                    if d == 0 {
                        0
                    } else {
                        d.clamp(cfg.audio.mouth_min, cfg.audio.mouth_max)
                    }
                } else if st.mouth_test {
                    st.mouth
                } else {
                    out.mouth
                };
                ui.horizontal(|ui| {
                    mouth_preview(ui, level);
                    ui.vertical(|ui| {
                        ui.label(format!("Bukaan mulut: {level} / 3"));
                        if ui.button("Uji animasi mulut").clicked() {
                            self.preview_test = Some(Instant::now());
                            self.bridge.send(UiCommand::MouthTest);
                        }
                        hint(
                            ui,
                            "Mulut bergerak mengikuti volume suara, bukan kata yang diucapkan.",
                        );
                    });
                });
            });
        }

        fn overlay(&mut self, ui: &mut egui::Ui, cfg: &mut Config, st: &Status) {
            card(ui, "Jendela overlay", |ui| {
                toggle(ui, &mut cfg.overlay.visible, "Tampilkan overlay");
                toggle(ui, &mut cfg.overlay.always_on_top, "Selalu di atas");
                toggle(ui, &mut cfg.overlay.click_through, "Tembus klik");
                hint(
                    ui,
                    "Saat tembus klik nonaktif, seret karakter untuk memindahkannya.",
                );
                toggle(ui, &mut cfg.overlay.locked, "Kunci posisi");
                toggle(
                    ui,
                    &mut cfg.overlay.show_mic_indicator,
                    "Tampilkan indikator mikrofon di overlay",
                );
            });
            card(ui, "Posisi dan monitor", |ui| {
                position_controls(ui, cfg);
                ui.horizontal(|ui| {
                    ui.label("Monitor");
                    let current = st
                        .current_monitor
                        .and_then(|i| st.monitors.get(i).map(|m| m.label(i)))
                        .unwrap_or_else(|| "Otomatis".into());
                    ui.add_enabled_ui(!cfg.overlay.locked, |ui| {
                        egui::ComboBox::from_id_salt("monitor")
                            .width(280.0)
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                for (i, m) in st.monitors.iter().enumerate() {
                                    if ui
                                        .selectable_label(st.current_monitor == Some(i), m.label(i))
                                        .clicked()
                                    {
                                        self.bridge.send(UiCommand::MoveToMonitor(i));
                                    }
                                }
                            });
                    });
                });
                if ui
                    .add_enabled(!cfg.overlay.locked, egui::Button::new("Atur ulang posisi"))
                    .clicked()
                {
                    self.bridge.send(UiCommand::ResetPosition);
                }
            });
            card(ui, "Penangkapan layar", |ui| {
                toggle(ui, &mut cfg.overlay.show_in_taskbar, "Tampilkan di taskbar");
                hint(
                    ui,
                    "Biarkan aktif agar aplikasi perekam seperti TikTok Live Studio mudah menemukan jendela boop.",
                );
            });
        }

        fn performance(&mut self, ui: &mut egui::Ui, cfg: &mut Config, st: &Status) {
            let m = st.metrics;
            card(ui, "Penggunaan sumber daya", |ui| {
                ui.horizontal(|ui| {
                    stat(ui, "CPU", format!("{:.1}%", m.cpu_percent));
                    stat(ui, "RAM", format!("{:.0} MB", m.ram_mb));
                    stat(ui, "FPS", format!("{:.0}", m.fps));
                    stat(ui, "Waktu frame", format!("{:.2} ms", m.frame_ms));
                });
                row(
                    ui,
                    "Laju pembaruan:",
                    format!("{:.0} / {} per detik", m.tick_rate, m.target_fps),
                );
                row(
                    ui,
                    "Memori sprite:",
                    format!("{:.1} MB", st.sprite_memory_mb),
                );
                hint(ui, "FPS menghitung frame yang benar-benar digambar ulang.");
            });
            card(ui, "Pengaturan performa", |ui| {
                toggle(ui, &mut cfg.performance.power_saving, "Mode hemat daya");
                hint(ui, "Mode hemat daya membatasi animasi hingga 30 FPS dan menurunkan laju saat diam.");
                slider(
                    ui,
                    &mut cfg.performance.max_fps,
                    10..=60,
                    "FPS maksimum",
                    "",
                );
                let max_idle = cfg.performance.max_fps.min(30);
                slider(
                    ui,
                    &mut cfg.performance.idle_fps,
                    1..=max_idle,
                    "FPS saat diam",
                    "",
                );
                ui.horizontal(|ui| {
                    ui.label("Level log");
                    egui::ComboBox::from_id_salt("log_level")
                        .selected_text(cfg.performance.log_level.clone())
                        .show_ui(ui, |ui| {
                            for l in LOG_LEVELS {
                                ui.selectable_value(
                                    &mut cfg.performance.log_level,
                                    l.to_string(),
                                    l,
                                );
                            }
                        });
                });
            });
            if ui.button("Kembalikan semua pengaturan ke bawaan").clicked() {
                *cfg = Config::default();
            }
        }
    }

    fn key_token(key: egui::Key) -> String {
        use egui::Key::*;
        match key {
            ArrowLeft => "Left".into(),
            ArrowRight => "Right".into(),
            ArrowUp => "Up".into(),
            ArrowDown => "Down".into(),
            OpenBracket => "LeftBracket".into(),
            CloseBracket => "RightBracket".into(),
            Backtick => "Backquote".into(),
            Plus => "Equals".into(),
            other => other.name().to_string(),
        }
    }

    fn stat(ui: &mut egui::Ui, label: &str, value: String) {
        egui::Frame::new()
            .fill(LINEN)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_min_width(90.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).small().color(WOOD));
                    ui.label(RichText::new(value).size(18.0).strong().color(SAGE_DARK));
                });
            });
    }

    fn level_meter(ui: &mut egui::Ui, level: f32, envelope: f32, gate: f32) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), egui::Sense::hover());
        let p = ui.painter();
        let r = CornerRadius::same(8);
        p.rect_filled(rect, r, LINEN);
        let fill = |v: f32| {
            let mut f = rect;
            f.set_width(rect.width() * v.clamp(0.0, 1.0));
            f
        };
        p.rect_filled(fill(level), r, HONEY);
        let mut env = fill(envelope);
        env = env.shrink2(Vec2::new(0.0, 6.0));
        p.rect_filled(env, CornerRadius::same(4), SAGE_DARK);
        let gx = rect.left() + rect.width() * gate.clamp(0.0, 1.0);
        p.line_segment(
            [
                egui::pos2(gx, rect.top() - 2.0),
                egui::pos2(gx, rect.bottom() + 2.0),
            ],
            Stroke::new(2.0_f32, WOOD),
        );
    }

    fn mouth_preview(ui: &mut egui::Ui, level: u8) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(110.0, 80.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(
            rect,
            CornerRadius::same(14),
            Color32::from_rgb(244, 214, 186),
        );
        let c = rect.center();
        if level == 0 {
            p.line_segment(
                [c - Vec2::new(18.0, 0.0), c + Vec2::new(18.0, 0.0)],
                Stroke::new(3.0_f32, BARK),
            );
        } else {
            let h = 6.0 + level as f32 * 9.0;
            let w = 34.0 - (3 - level.min(3)) as f32 * 3.0;
            let m = egui::Rect::from_center_size(c, Vec2::new(w, h));
            p.rect_filled(
                m,
                CornerRadius::same((h / 2.0) as u8),
                Color32::from_rgb(140, 62, 52),
            );
        }
    }
}
