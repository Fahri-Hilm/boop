#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod animation;
mod audio;
mod behavior;
mod config;
mod hotkeys;
mod i18n;
mod input;
mod logging;
mod overlay;
mod render;
mod tray;
mod ui;
mod ui_backend;
mod win;

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, MsgWaitForMultipleObjects, PeekMessageW, PostMessageW,
    TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT, WM_QUIT,
};

use animation::{AnimationInput, AnimationSettings, Animator};
use audio::{AudioEngine, AudioLevels, VoiceParams, VoiceProcessor};
use behavior::{Behavior, BehaviorSettings, Signals};
use config::Config;
use hotkeys::{HotkeyAction, HotkeyManager};
use overlay::{Overlay, WindowEvent, OVERLAY_CLASS, WM_APP_OPEN_SETTINGS, WM_APP_WAKE};
use render::{Frame, Renderer, Scheduler};
use tray::{Tray, TrayCommand, TrayState};
use ui::{PerfStats, SettingsWindow, Status, UiCommand};

fn main() {
    let Some(_instance) = win::SingleInstance::acquire("Local\\boop_single_instance") else {
        // Ask the running instance to show its settings.
        let class = win::wide(OVERLAY_CLASS);
        unsafe {
            let existing = FindWindowW(class.as_ptr(), null());
            if !existing.is_null() {
                PostMessageW(existing, WM_APP_OPEN_SETTINGS, 0, 0);
            }
        }
        return;
    };

    let cfg = config::load();
    logging::init(&cfg.log_level);
    tracing::info!("boop {} starting", env!("CARGO_PKG_VERSION"));
    win::enable_dpi_awareness();

    let open_settings = std::env::args().any(|a| a == "--settings");
    let language = cfg.language;
    if let Err(e) = run(cfg, open_settings) {
        tracing::error!("fatal: {}", e);
        win::error_box(&language.startup_failed(&e));
        std::process::exit(1);
    }
    tracing::info!("boop stopped");
}

#[derive(Clone)]
struct Waker {
    hwnd: isize,
    pending: Arc<AtomicBool>,
}

impl Waker {
    fn wake(&self) {
        if !self.pending.swap(true, Ordering::AcqRel) {
            unsafe { PostMessageW(self.hwnd as HWND, WM_APP_WAKE, 0, 0) };
        }
    }
}

fn behavior_settings(c: &Config) -> BehaviorSettings {
    BehaviorSettings {
        sleep_enabled: c.character.sleep_enabled,
        idle_timeout: c.character.idle_timeout_secs,
        drowsy_duration: c.character.drowsy_secs,
        ..Default::default()
    }
}

fn animation_settings(c: &Config, mouse_range: f32) -> AnimationSettings {
    AnimationSettings {
        breathing: c.character.breathing,
        blinking: c.character.blinking,
        speed: c.character.animation_speed,
        mouse_range,
        mouse_sensitivity: c.input.mouse_sensitivity,
        mode: c.character.animation_override,
        click_effects: c.input.finger_clicks && c.input.click_effects,
    }
}

struct Perf {
    since: Instant,
    cpu_start: u64,
    frames: u32,
    ticks: u32,
    frame_time: Duration,
    cores: f32,
    stats: PerfStats,
}

impl Perf {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            cpu_start: win::process_cpu_time(),
            frames: 0,
            ticks: 0,
            frame_time: Duration::ZERO,
            cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32,
            stats: PerfStats::default(),
        }
    }

    fn sample(&mut self) {
        let elapsed = self.since.elapsed().as_secs_f32();
        if elapsed < 1.0 {
            return;
        }
        let cpu = win::process_cpu_time();
        let used = cpu.saturating_sub(self.cpu_start) as f32 / 10_000_000.0;
        self.stats.cpu = (used / elapsed / self.cores * 100.0).clamp(0.0, 100.0);
        self.stats.ram_mb = win::process_memory_mb();
        self.stats.fps = self.frames as f32 / elapsed;
        self.stats.tick_hz = self.ticks as f32 / elapsed;
        if self.frames > 0 {
            self.stats.frame_ms = self.frame_time.as_secs_f32() * 1000.0 / self.frames as f32;
        }
        self.since = Instant::now();
        self.cpu_start = cpu;
        self.frames = 0;
        self.ticks = 0;
        self.frame_time = Duration::ZERO;
    }
}

struct App {
    cfg: Config,
    applied: Config,
    // Field order matters for drop: dependents go before the overlay window.
    settings: Option<SettingsWindow>,
    tray: Tray,
    hotkeys: HotkeyManager,
    audio: AudioEngine,
    overlay: Overlay,
    icon: win::Icon,
    renderer: Renderer,
    behavior: Behavior,
    animator: Animator,
    waker: Waker,
    mouse_range: f32,
    input_on: (bool, bool),
    monitors: Vec<overlay::Monitor>,
    perf: Perf,
    preview: Option<(VoiceProcessor, f32)>,
    hotkeys_suspended: bool,
    save_at: Option<Instant>,
    mouse_accum: f32,
    quit: bool,
    resize_at: Option<Instant>,
}

fn run(cfg: Config, open_settings: bool) -> Result<(), String> {
    let icon = win::Icon::from_png(render::ICON_PNG, 32);
    let overlay = Overlay::create(&cfg.overlay, icon.0)?;
    let hwnd = overlay.hwnd();
    let waker = Waker { hwnd: hwnd as isize, pending: Arc::new(AtomicBool::new(false)) };

    let renderer = Renderer::new(overlay.size() as u32);
    let mouse_range = render::mouse_range();
    let mut hotkeys = HotkeyManager::new(hwnd);
    hotkeys.apply(&cfg.hotkeys);
    let input_on = overlay.configure_input(cfg.input.keyboard_enabled, cfg.input.mouse_enabled);
    let tray = Tray::new(hwnd, icon.0, TrayState::default());
    let w = waker.clone();
    let audio = AudioEngine::start(&cfg.audio, move || w.wake());
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0x9E37_79B9);

    let mut app = App {
        behavior: Behavior::new(behavior_settings(&cfg)),
        animator: Animator::new(animation_settings(&cfg, mouse_range), seed),
        applied: cfg.clone(),
        cfg,
        settings: None,
        tray,
        hotkeys,
        audio,
        overlay,
        icon,
        renderer,
        waker,
        mouse_range,
        input_on,
        monitors: overlay::monitors(),
        perf: Perf::new(),
        preview: None,
        hotkeys_suspended: false,
        save_at: None,
        mouse_accum: 0.0,
        quit: false,
        resize_at: None,
    };
    app.draw();
    app.overlay.set_visible(app.cfg.overlay.visible);
    app.sync_tray();
    if open_settings {
        app.open_settings();
    }

    let mut last = Instant::now();
    let mut next = last;
    let mut busy = false;
    let mut msg: MSG = unsafe { std::mem::zeroed() };

    while !app.quit {
        unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    app.quit = true;
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let woken = app.waker.pending.swap(false, Ordering::AcqRel);
        app.handle_events();
        app.sync_settings();
        app.apply_config();
        if app.quit {
            break;
        }

        let now = Instant::now();
        let mut sched = Scheduler {
            max_fps: app.cfg.performance.effective_max_fps(),
            idle_fps: app.cfg.performance.effective_idle_fps(),
        };
        if app.settings.is_some() {
            sched.idle_fps = sched.idle_fps.max(15);
        }
        let visible = app.cfg.overlay.visible || app.settings.is_some();
        let has_input = app.overlay.has_input();
        if (has_input || woken) && !busy && visible {
            // React promptly to new activity without exceeding the max frame rate.
            next = next.min(last + sched.interval(true, true));
        }
        if now >= next {
            let dt = now.duration_since(last).as_secs_f32();
            last = now;
            busy = app.tick(dt);
            let interval = sched.interval(busy, visible);
            app.perf.stats.target_fps = (1.0 / interval.as_secs_f32()).round() as u32;
            next = now + interval;
        }
        app.flush_config(false);

        let wait = next.saturating_duration_since(Instant::now());
        let ms = wait.as_micros().div_ceil(1000) as u32;
        if ms > 0 {
            unsafe { MsgWaitForMultipleObjects(0, null(), 0, ms, QS_ALLINPUT) };
        }
    }

    app.flush_config(true);
    app.settings = None;
    Ok(())
}

impl App {
    fn handle_events(&mut self) {
        for ev in self.overlay.take_events() {
            match ev {
                WindowEvent::Hotkey(id) => match HotkeyAction::from_id(id) {
                    Some(HotkeyAction::ToggleOverlay) => self.cfg.overlay.visible ^= true,
                    Some(HotkeyAction::ToggleClickThrough) => self.cfg.overlay.click_through ^= true,
                    Some(HotkeyAction::ToggleMicrophone) => self.toggle_mic(),
                    Some(HotkeyAction::CycleAnimation) => {
                        self.cfg.character.animation_override = self.cfg.character.animation_override.next();
                    }
                    None => {}
                },
                WindowEvent::Tray(m) => match self.tray.handle(m) {
                    Some(TrayCommand::OpenSettings) => self.open_settings(),
                    Some(TrayCommand::ToggleOverlay) => self.cfg.overlay.visible ^= true,
                    Some(TrayCommand::ToggleClickThrough) => self.cfg.overlay.click_through ^= true,
                    Some(TrayCommand::ToggleMicrophone) => self.toggle_mic(),
                    Some(TrayCommand::Quit) => self.quit = true,
                    None => {}
                },
                WindowEvent::Moved(x, y) => {
                    let (x, y) = self.overlay.set_position(x, y);
                    self.cfg.overlay.x = Some(x);
                    self.cfg.overlay.y = Some(y);
                }
                WindowEvent::DisplayChanged => {
                    self.monitors = overlay::monitors();
                    let (x, y) = self.overlay.position();
                    let p = self.overlay.set_position(x, y);
                    if self.cfg.overlay.x.is_some() {
                        self.cfg.overlay.x = Some(p.0);
                        self.cfg.overlay.y = Some(p.1);
                    }
                    self.renderer.invalidate();
                }
                WindowEvent::OpenSettings => self.open_settings(),
                WindowEvent::TaskbarCreated => self.tray.add(),
                WindowEvent::Close => self.quit = true,
            }
        }
    }

    fn toggle_mic(&mut self) {
        let a = &mut self.cfg.audio;
        if a.enabled && a.muted {
            a.muted = false;
        } else {
            a.enabled = !a.enabled;
        }
    }

    fn mic_active(&self) -> bool {
        self.cfg.audio.enabled && !self.cfg.audio.muted && self.audio.status().is_running()
    }

    fn sync_tray(&mut self) {
        let st = TrayState {
            overlay_visible: self.cfg.overlay.visible,
            click_through: self.cfg.overlay.click_through,
            microphone: self.cfg.audio.enabled && !self.cfg.audio.muted,
            mic_active: self.mic_active(),
            language: self.cfg.language,
        };
        self.tray.update(st);
    }

    fn levels(&self) -> AudioLevels {
        match &self.preview {
            Some((p, _)) => AudioLevels { level: p.level(), envelope: p.envelope(), mouth: p.mouth() },
            None => self.audio.levels(),
        }
    }

    fn status(&self) -> Status {
        Status {
            state: self.behavior.state(),
            audio: self.audio.status(),
            levels: self.levels(),
            mouth: self.animator.pose().mouth,
            devices: self.audio.devices(),
            monitors: self.monitors.clone(),
            position: self.overlay.position(),
            keyboard_on: self.input_on.0,
            mouse_on: self.input_on.1,
            hotkey_errors: self.hotkeys.errors().to_vec(),
            perf: self.perf.stats.clone(),
            preview: self.preview.is_some(),
            mouse_range: self.mouse_range,
        }
    }

    fn open_settings(&mut self) {
        if let Some(s) = &self.settings {
            if !s.is_closed() {
                s.focus();
                return;
            }
        }
        self.settings = None;
        let w = self.waker.clone();
        self.perf.stats.ram_mb = win::process_memory_mb();
        self.settings = Some(SettingsWindow::open(
            self.cfg.clone(),
            self.status(),
            self.icon.0 as isize,
            move || w.wake(),
        ));
    }

    fn sync_settings(&mut self) {
        let Some(s) = &self.settings else { return };
        let closed = s.is_closed();
        let (new_cfg, cmds) = {
            let mut b = ui::lock(s.bridge());
            let c = std::mem::take(&mut b.ui_dirty).then(|| b.config.clone());
            (c, std::mem::take(&mut b.commands))
        };
        if let Some(c) = new_cfg {
            self.cfg = c;
        }
        for cmd in cmds {
            match cmd {
                UiCommand::RefreshDevices => self.audio.refresh_devices(),
                UiCommand::SetPreview(on) => {
                    self.preview = on.then(|| (VoiceProcessor::new(self.preview_params()), 0.0));
                }
                UiCommand::SuspendHotkeys(on) => {
                    self.hotkeys_suspended = on;
                    if on {
                        self.hotkeys.clear();
                    } else {
                        self.hotkeys.apply(&self.cfg.hotkeys);
                        self.applied.hotkeys = self.cfg.hotkeys.clone();
                        self.save_at = Some(Instant::now() + Duration::from_millis(500));
                    }
                }
                UiCommand::Quit => self.quit = true,
            }
        }
        if closed {
            self.settings = None;
            self.preview = None;
            if self.hotkeys_suspended {
                self.hotkeys_suspended = false;
                self.hotkeys.apply(&self.cfg.hotkeys);
            }
            self.flush_config(true);
        }
    }

    fn preview_params(&self) -> VoiceParams {
        VoiceParams { muted: false, ..VoiceParams::from(&self.cfg.audio) }
    }

    fn apply_config(&mut self) {
        if self.cfg == self.applied {
            return;
        }
        self.cfg.validate();
        let old = std::mem::replace(&mut self.applied, self.cfg.clone());
        let new = self.cfg.clone();

        if old.log_level != new.log_level {
            logging::set_level(&new.log_level);
        }
        if old.overlay != new.overlay {
            let resizing = new.overlay.pixel_size() as i32 != self.overlay.size();
            let mut target = new.overlay.clone();
            if resizing && self.settings.is_some() {
                // Debounce sprite rescaling while a slider is being dragged.
                target.size = self.overlay.size() as u32;
                target.scale = 1.0;
                self.resize_at = Some(Instant::now() + Duration::from_millis(150));
            }
            if self.overlay.apply(&target) {
                self.renderer.resize(self.overlay.size() as u32);
                self.renderer.invalidate();
            }
            self.overlay.set_visible(new.overlay.visible);
            if new.overlay.x.is_some() && !self.overlay.is_dragging() {
                let (x, y) = self.overlay.position();
                self.cfg.overlay.x = Some(x);
                self.cfg.overlay.y = Some(y);
                self.applied.overlay.x = Some(x);
                self.applied.overlay.y = Some(y);
            }
        }
        if old.input != new.input {
            self.input_on = self.overlay.configure_input(new.input.keyboard_enabled, new.input.mouse_enabled);
        }
        if old.hotkeys != new.hotkeys && !self.hotkeys_suspended {
            self.hotkeys.apply(&new.hotkeys);
        }
        if old.audio != new.audio {
            self.audio.configure(&new.audio);
            let pp = self.preview_params();
            if let Some((p, _)) = &mut self.preview {
                p.params = pp;
            }
        }
        self.behavior.set_settings(behavior_settings(&new));
        self.animator.set_settings(animation_settings(&new, self.mouse_range));
        self.sync_tray();
        self.save_at = Some(Instant::now() + Duration::from_millis(500));

        if let Some(s) = &self.settings {
            let mut b = ui::lock(s.bridge());
            if !b.ui_dirty {
                b.config = self.cfg.clone();
            }
        }
        self.draw();
    }

    fn flush_config(&mut self, force: bool) {
        if let Some(at) = self.save_at {
            if force || Instant::now() >= at {
                self.save_at = None;
                if let Err(e) = config::save(&self.cfg) {
                    tracing::warn!("could not save config: {}", e);
                }
            }
        }
    }

    fn tick(&mut self, dt: f32) -> bool {
        self.perf.ticks += 1;

        if let Some(at) = self.resize_at {
            if Instant::now() >= at {
                self.resize_at = None;
                self.overlay.apply(&self.cfg.overlay);
                self.renderer.resize(self.overlay.size() as u32);
                self.renderer.invalidate();
            }
        }

        let batch = self.overlay.take_input();
        let keys = if self.cfg.input.keyboard_enabled { batch.key_events } else { 0 };
        let (dx, dy) = if self.cfg.input.mouse_enabled { (batch.dx as f32, batch.dy as f32) } else { (0.0, 0.0) };

        // Accumulate small movements so jitter below the threshold is ignored.
        self.mouse_accum = (self.mouse_accum - dt * 20.0).max(0.0) + dx.abs() + dy.abs();
        let mouse_moving = (dx != 0.0 || dy != 0.0) && self.mouse_accum >= self.cfg.input.mouse_threshold;
        if mouse_moving {
            self.mouse_accum = self.cfg.input.mouse_threshold;
        }

        if let Some((p, t)) = &mut self.preview {
            let steps = ((dt / 0.01).round() as usize).clamp(1, 20);
            for _ in 0..steps {
                *t += 0.01;
                p.process(audio::preview_level(*t), 0.01);
            }
        }
        let levels = self.levels();
        let voice = levels.mouth > 0;

        let mut mask = 0u8;
        if self.cfg.input.finger_clicks {
            if self.cfg.input.keyboard_enabled {
                mask |= input::Button::KEY_MASK;
            }
            if self.cfg.input.mouse_enabled {
                mask |= input::Button::MOUSE_MASK;
            }
        }
        let pressed = batch.pressed & mask;
        let held = batch.held & mask;
        if pressed != 0 {
            self.behavior.wake();
        }
        let state = self.behavior.update(dt, Signals { keyboard: keys > 0, mouse: mouse_moving, voice });
        let woke = self.behavior.take_woke();
        let (mx, my) = if mouse_moving || self.behavior.mouse_active() { (dx, dy) } else { (0.0, 0.0) };
        self.animator.update(
            dt,
            state,
            AnimationInput { key_events: keys, mouse_dx: mx, mouse_dy: my, mouth: levels.mouth, woke, pressed, held },
        );

        self.draw();
        self.perf.sample();
        self.sync_tray();

        if let Some(s) = &self.settings {
            let st = self.status();
            ui::lock(s.bridge()).status = st;
        }

        self.animator.is_busy()
            || state.is_active()
            || self.behavior.keyboard_active()
            || self.behavior.voice_active()
            || levels.envelope > 0.0
            || keys > 0
            || mouse_moving
            || self.preview.is_some()
            || self.resize_at.is_some()
    }

    fn draw(&mut self) {
        if !self.cfg.overlay.visible {
            return;
        }
        let frame = Frame {
            pose: self.animator.pose(),
            backdrop: self.cfg.overlay.backdrop,
            mic_indicator: self.cfg.overlay.mic_indicator && self.mic_active(),
        };
        let t = Instant::now();
        if self.renderer.render(&frame) {
            self.overlay.present(self.renderer.pixels());
            self.perf.frames += 1;
            self.perf.frame_time += t.elapsed();
        }
    }
}
