//! Windows application runtime that wires the modules together.

use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::animation::{AnimationInput, AnimationOverride, Animator};
use crate::assets;
use crate::audio::AudioEngine;
use crate::behavior::{Activity, Behavior, BehaviorState};
use crate::config::{self, Config};
use crate::hotkeys::{HotkeyAction, HotkeyManager};
use crate::input::{InputFilter, RawInput};
use crate::logging::{self, LogHandle};
use crate::metrics::MetricsSampler;
use crate::overlay::{self, Overlay, OverlayEvent, Rect};
use crate::render::{FrameScheduler, Pace, Renderer};
use crate::state::{Bridge, UiCommand};
use crate::tray::{Tray, TrayCommand, TrayState, WM_TRAY};
use crate::ui::SettingsHost;
use crate::win::{self, wide, Icon, SingleInstance};
use crate::WINDOW_TITLE;

const HOST_CLASS: &str = "boop_host_window";
const WM_WAKE: u32 = WM_APP + 2;
const WM_SHOW_SETTINGS: u32 = WM_APP + 3;

enum HostEvent {
    Hotkey(HotkeyAction),
    Tray(u32),
    TaskbarCreated,
    ShowSettings,
    Quit,
}

struct HostState {
    raw: Option<RawInput>,
    filter: InputFilter,
    events: Vec<HostEvent>,
    taskbar_created: u32,
}

thread_local! {
    static HOST: RefCell<HostState> = RefCell::new(HostState {
        raw: None,
        filter: InputFilter::new(false, false),
        events: Vec::new(),
        taskbar_created: 0,
    });
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let push = |e: HostEvent| HOST.with(|h| h.borrow_mut().events.push(e));
    match msg {
        WM_INPUT => {
            HOST.with(|h| {
                let h = &mut *h.borrow_mut();
                if let Some(raw) = &h.raw {
                    raw.handle(lp, &mut h.filter);
                }
            });
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_HOTKEY => {
            if let Some(a) = HotkeyAction::from_id(wp as i32) {
                push(HostEvent::Hotkey(a));
            }
            0
        }
        WM_TRAY => {
            push(HostEvent::Tray((lp & 0xFFFF) as u32));
            0
        }
        WM_WAKE => 0,
        WM_SHOW_SETTINGS => {
            push(HostEvent::ShowSettings);
            0
        }
        WM_CLOSE => {
            push(HostEvent::Quit);
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wp != 0 {
                push(HostEvent::Quit);
            }
            0
        }
        _ => {
            let tc = HOST.with(|h| h.borrow().taskbar_created);
            if tc != 0 && msg == tc {
                push(HostEvent::TaskbarCreated);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

struct HostWindow(HWND);

impl HostWindow {
    fn new(icon: HICON) -> Result<Self, String> {
        unsafe {
            let hinst = GetModuleHandleW(null());
            let class = wide(HOST_CLASS);
            let title = wide(WINDOW_TITLE);
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(host_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class.as_ptr(),
                hIconSm: icon,
            };
            if RegisterClassExW(&wc) == 0 {
                return Err("RegisterClassExW failed for host".into());
            }
            // A hidden top-level window receives tray, hotkey and raw input messages.
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW failed for host".into());
            }
            let tc = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            HOST.with(|h| h.borrow_mut().taskbar_created = tc);
            Ok(HostWindow(hwnd))
        }
    }
}

impl Drop for HostWindow {
    fn drop(&mut self) {
        HOST.with(|h| h.borrow_mut().raw = None);
        unsafe { DestroyWindow(self.0) };
    }
}

fn waker(hwnd: HWND) -> impl Fn() + Send + Sync + Clone + 'static {
    let addr = hwnd as usize;
    move || unsafe {
        PostMessageW(addr as HWND, WM_WAKE, 0, 0);
    }
}

pub fn run() -> Result<(), String> {
    let Some(_instance) = SingleInstance::acquire() else {
        let class = wide(HOST_CLASS);
        unsafe {
            let other = FindWindowW(class.as_ptr(), null());
            if !other.is_null() {
                PostMessageW(other, WM_SHOW_SETTINGS, 0, 0);
            }
        }
        return Ok(());
    };

    win::enable_dpi_awareness();
    let path = config::config_path();
    let first_run = !path.exists();
    let cfg = Config::load_from(&path);
    let log = logging::init(&config::app_dir(), &cfg.performance.log_level);
    tracing::info!("boop {} starting", env!("CARGO_PKG_VERSION"));

    let icon_img = assets::icon()?;
    let big_icon = Icon::from_rgba(&icon_img, 64).ok_or("could not create window icon")?;
    let small_icon = Icon::from_rgba(&icon_img, 32).ok_or("could not create tray icon")?;
    drop(icon_img);

    let host = HostWindow::new(big_icon.0)?;
    let mut app = App::new(host.0, cfg, big_icon.0, small_icon.0, log)?;
    if first_run {
        app.save();
        app.settings.open();
    }
    app.run_loop();
    app.save();
    tracing::info!("boop exiting");
    drop(app);
    drop(host);
    Ok(())
}

struct App {
    settings: SettingsHost,
    audio: AudioEngine,
    hotkeys: HotkeyManager,
    tray: Tray,
    overlay: Overlay,
    renderer: Renderer,
    scheduler: FrameScheduler,
    behavior: Behavior,
    animator: Animator,
    metrics: MetricsSampler,
    bridge: Arc<Bridge>,
    cfg: Config,
    log: Option<LogHandle>,
    start: Instant,
    last_tick: Instant,
    next_tick: Instant,
    last_housekeeping: Instant,
    save_at: Option<Instant>,
    pace: Pace,
    running: bool,
    mouse_range: f32,
    pending_size: Option<(u32, Instant)>,
    ui_was_open: bool,
}

fn tray_state(cfg: &Config) -> TrayState {
    TrayState {
        overlay_visible: cfg.overlay.visible,
        click_through: cfg.overlay.click_through,
        microphone: cfg.audio.reaction_active(),
    }
}

impl App {
    fn new(
        host: HWND,
        mut cfg: Config,
        icon: HICON,
        tray_icon: HICON,
        log: Option<LogHandle>,
    ) -> Result<App, String> {
        let size = cfg.character.rendered_size();
        let renderer = Renderer::load_embedded(size)?;

        let monitors = overlay::enumerate_monitors();
        let (x, y) = match (cfg.overlay.x, cfg.overlay.y) {
            (Some(x), Some(y)) => overlay::clamp_to_monitors(&monitors, x, y, size as i32),
            _ => overlay::find_monitor(&monitors, &cfg.overlay.monitor)
                .map(|m| overlay::default_position(m, size as i32))
                .unwrap_or((100, 100)),
        };
        cfg.overlay.x = Some(x);
        cfg.overlay.y = Some(y);

        let mut overlay = Overlay::new(x, y, size as i32, icon)?;
        overlay.set_styles(
            cfg.overlay.always_on_top,
            cfg.overlay.click_through,
            cfg.overlay.show_in_taskbar,
        );
        overlay.set_locked(cfg.overlay.locked);
        overlay.set_opacity(cfg.character.opacity);

        HOST.with(|h| {
            let mut h = h.borrow_mut();
            let mut raw = RawInput::new(host);
            raw.apply(cfg.input.keyboard, cfg.input.mouse);
            h.filter.set_enabled(cfg.input.keyboard, cfg.input.mouse);
            h.raw = Some(raw);
        });

        let mut hotkeys = HotkeyManager::new(host);
        hotkeys.apply(&cfg.hotkeys);

        let tray = Tray::new(host, tray_icon, tray_state(&cfg));
        let wake = waker(host);
        let audio = AudioEngine::start(&cfg.audio, Arc::new(wake.clone()));
        let bridge = Bridge::new(cfg.clone(), audio.shared().clone(), Box::new(wake));
        let settings = SettingsHost::new(bridge.clone());

        let mouse_range = assets::mouse_range();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9);
        let now = Instant::now();
        let mut app = App {
            settings,
            audio,
            hotkeys,
            tray,
            overlay,
            renderer,
            scheduler: FrameScheduler::new(&cfg.performance),
            behavior: Behavior::new(cfg.behavior.clone(), 0.0),
            animator: Animator::new(cfg.character.clone(), mouse_range, seed),
            metrics: MetricsSampler::new(),
            bridge,
            cfg,
            log,
            start: now,
            last_tick: now,
            next_tick: now,
            last_housekeeping: now,
            save_at: None,
            pace: Pace::Idle,
            running: true,
            mouse_range,
            pending_size: None,
            ui_was_open: false,
        };
        app.tick();
        app.overlay.set_visible(app.cfg.overlay.visible);
        app.publish_status();
        Ok(app)
    }

    fn run_loop(&mut self) {
        while self.running {
            let now = Instant::now();
            let wait = self.next_tick.saturating_duration_since(now);
            let ms = wait.as_millis().min(1000) as u32;
            unsafe {
                MsgWaitForMultipleObjectsEx(0, null(), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
            self.pump();
            self.handle_events();
            self.sync_from_ui();

            let now = Instant::now();
            if now >= self.next_tick {
                self.tick();
            }
            if now.duration_since(self.last_housekeeping) >= Duration::from_secs(1) {
                self.last_housekeeping = now;
                self.housekeeping();
            }
            if self.save_at.is_some_and(|t| now >= t) {
                self.save();
            }
        }
    }

    fn pump(&mut self) {
        unsafe {
            let mut msg: MSG = zeroed();
            // Bound the batch so a flood of mouse input cannot starve rendering.
            for _ in 0..512 {
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if msg.message == WM_QUIT {
                    self.running = false;
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let input_pending = HOST.with(|h| h.borrow().filter.pending());
        let mouth_changed = self.audio.shared().output().mouth != self.animator.state().mouth
            && self.animator.mode() == AnimationOverride::Auto
            && !self.animator.state().sleeping;
        let voice_wake = self.animator.state().sleeping && self.audio.shared().output().mouth > 0;
        if self.cfg.overlay.visible && (input_pending || mouth_changed || voice_wake) {
            self.expedite();
        }
    }

    /// Bring the next frame forward, without exceeding the maximum frame rate.
    fn expedite(&mut self) {
        let soonest = self.last_tick + self.scheduler.interval(Pace::Active);
        if soonest < self.next_tick {
            self.next_tick = soonest;
        }
    }

    fn handle_events(&mut self) {
        let events = HOST.with(|h| std::mem::take(&mut h.borrow_mut().events));
        for e in events {
            match e {
                HostEvent::Hotkey(a) => match a {
                    HotkeyAction::ToggleOverlay => self.command(TrayCommand::ToggleOverlay),
                    HotkeyAction::ToggleClickThrough => {
                        self.command(TrayCommand::ToggleClickThrough)
                    }
                    HotkeyAction::ToggleMicrophone => self.command(TrayCommand::ToggleMicrophone),
                    HotkeyAction::CycleAnimation => {
                        let m = self.animator.cycle_mode();
                        tracing::info!("animation mode: {m:?}");
                        self.expedite();
                        self.publish_status();
                    }
                },
                HostEvent::Tray(ev) => {
                    if let Some(c) = self.tray.on_message(ev) {
                        self.command(c);
                    }
                }
                HostEvent::TaskbarCreated => self.tray.add(),
                HostEvent::ShowSettings => self.command(TrayCommand::OpenSettings),
                HostEvent::Quit => self.running = false,
            }
        }

        for e in self.overlay.take_events() {
            match e {
                OverlayEvent::Moved(x, y) => {
                    self.cfg.overlay.x = Some(x);
                    self.cfg.overlay.y = Some(y);
                    let mut s = self.bridge.lock();
                    s.config.overlay.x = Some(x);
                    s.config.overlay.y = Some(y);
                }
                OverlayEvent::DragFinished(x, y) => {
                    self.overlay.set_position(x, y);
                    self.store_position();
                }
                OverlayEvent::DisplayChanged => {
                    let before = self.overlay.monitors().to_vec();
                    self.overlay.refresh_monitors();
                    if before.as_slice() != self.overlay.monitors() {
                        self.store_position();
                    }
                }
                OverlayEvent::OpenSettings => self.command(TrayCommand::OpenSettings),
                OverlayEvent::CloseRequested => self.running = false,
            }
        }
    }

    fn command(&mut self, c: TrayCommand) {
        let mut cfg = self.cfg.clone();
        match c {
            TrayCommand::OpenSettings => {
                self.publish_status();
                self.settings.open();
                return;
            }
            TrayCommand::ToggleOverlay => cfg.overlay.visible = !cfg.overlay.visible,
            TrayCommand::ToggleClickThrough => {
                cfg.overlay.click_through = !cfg.overlay.click_through
            }
            TrayCommand::ToggleMicrophone => {
                if cfg.audio.reaction_active() {
                    cfg.audio.enabled = false;
                } else {
                    cfg.audio.enabled = true;
                    cfg.audio.muted = false;
                }
            }
            TrayCommand::Quit => {
                self.running = false;
                return;
            }
        }
        self.apply_config(cfg);
    }

    fn store_position(&mut self) {
        let (x, y) = self.overlay.position();
        let size = self.renderer.size() as i32;
        let monitor = overlay::monitor_for(self.overlay.monitors(), Rect::new(x, y, size, size))
            .map(|i| self.overlay.monitors()[i].name.clone())
            .unwrap_or_default();
        self.cfg.overlay.x = Some(x);
        self.cfg.overlay.y = Some(y);
        self.cfg.overlay.monitor = monitor.clone();
        {
            let mut s = self.bridge.lock();
            s.config.overlay.x = Some(x);
            s.config.overlay.y = Some(y);
            s.config.overlay.monitor = monitor;
        }
        self.schedule_save();
        self.publish_status();
    }

    fn sync_from_ui(&mut self) {
        let (new_cfg, commands) = {
            let mut s = self.bridge.lock();
            let cfg = if s.config_dirty {
                s.config_dirty = false;
                Some(s.config.clone())
            } else {
                None
            };
            (cfg, std::mem::take(&mut s.commands))
        };
        if let Some(cfg) = new_cfg {
            self.apply_config(cfg);
        }
        for c in commands {
            match c {
                UiCommand::RefreshAudio => self.audio.refresh(),
                UiCommand::MouthTest => self.animator.start_mouth_test(3.0),
                UiCommand::SetAnimation(m) => self.animator.set_mode(m),
                UiCommand::ResetPosition => {
                    let size = self.renderer.size() as i32;
                    let ms = self.overlay.monitors();
                    if let Some(m) = overlay::find_monitor(ms, &self.cfg.overlay.monitor) {
                        let (x, y) = overlay::default_position(m, size);
                        self.overlay.set_position(x, y);
                        self.store_position();
                    }
                }
                UiCommand::MoveToMonitor(i) => {
                    let size = self.renderer.size() as i32;
                    let ms = self.overlay.monitors();
                    let (x, y) = self.overlay.position();
                    let from = overlay::monitor_for(ms, Rect::new(x, y, size, size));
                    if let (Some(f), Some(to)) = (from, ms.get(i)) {
                        let (nx, ny) = overlay::relocate(&ms[f], to, x, y, size);
                        self.overlay.set_position(nx, ny);
                        self.store_position();
                    }
                }
                UiCommand::SuspendHotkeys(true) => self.hotkeys.clear(),
                UiCommand::SuspendHotkeys(false) => self.hotkeys.apply(&self.cfg.hotkeys),
                UiCommand::Quit => self.running = false,
            }
            self.expedite();
            self.publish_status();
        }

        let open = self.bridge.is_ui_open();
        if open != self.ui_was_open {
            self.ui_was_open = open;
            self.ensure_input();
            if !open {
                self.hotkeys.apply(&self.cfg.hotkeys);
                self.save();
            }
        }
    }

    fn ensure_input(&self) {
        let (k, m) = (self.cfg.input.keyboard, self.cfg.input.mouse);
        HOST.with(|h| {
            if let Some(raw) = h.borrow_mut().raw.as_mut() {
                raw.ensure(k, m);
            }
        });
    }

    fn apply_config(&mut self, mut new: Config) {
        new.validate();
        let old = std::mem::replace(&mut self.cfg, new);
        let cfg = self.cfg.clone();

        let size = cfg.character.rendered_size();
        if size != self.renderer.size() {
            // Debounce resizing while a slider is being dragged.
            self.pending_size = Some((size, Instant::now() + Duration::from_millis(200)));
        } else {
            self.pending_size = None;
        }
        if cfg.character != old.character {
            self.animator.set_config(cfg.character.clone());
            self.overlay.set_opacity(cfg.character.opacity);
        }

        self.overlay.set_styles(
            cfg.overlay.always_on_top,
            cfg.overlay.click_through,
            cfg.overlay.show_in_taskbar,
        );
        self.overlay.set_locked(cfg.overlay.locked);
        match (cfg.overlay.x, cfg.overlay.y) {
            (Some(x), Some(y)) => {
                if (x, y) != self.overlay.position() && !self.overlay.is_dragging() {
                    self.overlay.set_position(x, y);
                }
            }
            _ => {
                let ms = self.overlay.monitors();
                if let Some(m) = overlay::find_monitor(ms, &cfg.overlay.monitor) {
                    let (x, y) = overlay::default_position(m, self.renderer.size() as i32);
                    self.overlay.set_position(x, y);
                }
            }
        }
        let (x, y) = self.overlay.position();
        self.cfg.overlay.x = Some(x);
        self.cfg.overlay.y = Some(y);

        if cfg.overlay.visible != old.overlay.visible {
            if cfg.overlay.visible {
                self.renderer.invalidate();
            }
            self.overlay.set_visible(cfg.overlay.visible);
        }

        if cfg.input.keyboard != old.input.keyboard || cfg.input.mouse != old.input.mouse {
            HOST.with(|h| {
                let mut h = h.borrow_mut();
                h.filter.set_enabled(cfg.input.keyboard, cfg.input.mouse);
                if let Some(raw) = h.raw.as_mut() {
                    raw.apply(cfg.input.keyboard, cfg.input.mouse);
                }
            });
        }
        if cfg.hotkeys != old.hotkeys {
            self.hotkeys.apply(&cfg.hotkeys);
        }
        if cfg.audio != old.audio {
            self.audio.apply(&cfg.audio);
        }
        if cfg.behavior != old.behavior {
            self.behavior.set_config(cfg.behavior.clone());
        }
        if cfg.performance != old.performance {
            self.scheduler.configure(&cfg.performance);
            if let Some(log) = &self.log {
                log.set_level(&cfg.performance.log_level);
            }
        }

        self.tray.update(tray_state(&self.cfg));
        {
            let mut s = self.bridge.lock();
            if !s.config_dirty {
                s.config = self.cfg.clone();
            }
        }
        self.schedule_save();
        self.expedite();
        self.publish_status();
    }

    fn schedule_save(&mut self) {
        self.save_at = Some(Instant::now() + Duration::from_millis(800));
    }

    fn save(&mut self) {
        self.save_at = None;
        if let Err(e) = self.cfg.save_to(&config::config_path()) {
            tracing::warn!("could not save config: {}", e.kind());
        }
    }

    fn housekeeping(&mut self) {
        self.ensure_input();
        self.overlay.keep_on_top();
        if !self.tray.is_added() {
            self.tray.add();
        }
        self.metrics.sample();
        if self.bridge.is_ui_open() {
            self.publish_status();
        }
    }

    fn publish_status(&mut self) {
        let (kb, ms) = HOST.with(|h| {
            h.borrow()
                .raw
                .as_ref()
                .map(|r| (r.keyboard_active(), r.mouse_active()))
                .unwrap_or((false, false))
        });
        let metrics = self.metrics.sample();
        let (x, y) = self.overlay.position();
        let size = self.renderer.size() as i32;
        let mut s = self.bridge.lock();
        let st = &mut s.status;
        st.behavior = self.behavior.state();
        st.animation = self.animator.mode();
        st.metrics = metrics;
        if st.monitors.as_slice() != self.overlay.monitors() {
            st.monitors = self.overlay.monitors().to_vec();
        }
        st.current_monitor =
            overlay::monitor_for(self.overlay.monitors(), Rect::new(x, y, size, size));
        st.hotkey_conflicts = self.hotkeys.conflicts().to_vec();
        st.keyboard_ok = kb;
        st.mouse_ok = ms;
        st.mouth = self.animator.state().mouth;
        st.mouth_test = self.animator.mouth_test_active();
        st.sprite_memory_mb = self.renderer.memory_bytes() as f32 / (1024.0 * 1024.0);
        st.mouse_range = self.mouse_range;
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        let t = now.duration_since(self.start).as_secs_f64();

        if let Some((size, at)) = self.pending_size {
            if now >= at {
                self.pending_size = None;
                match self.overlay.set_size(size as i32) {
                    Ok(()) => {
                        self.renderer.resize(size);
                        self.store_position();
                    }
                    Err(e) => tracing::warn!("resize failed: {e}"),
                }
            }
        }

        let input = HOST.with(|h| h.borrow_mut().filter.take());
        let audio = self.audio.shared().output();
        let mouth = if self.cfg.audio.reaction_active() {
            audio.mouth
        } else {
            0
        };

        let prev = self.behavior.state();
        let state = self.behavior.update(
            t,
            Activity {
                keyboard: input.key_presses > 0,
                mouse: input.mouse_active(self.cfg.input.mouse_threshold),
                voice: mouth > 0,
            },
        );

        let mic_live = self.cfg.audio.reaction_active()
            && self.cfg.overlay.show_mic_indicator
            && self.audio.shared().is_running();

        let visual = self.animator.update(
            dt,
            AnimationInput {
                behavior: state,
                key_presses: input.key_presses,
                mouse_dx: input.mouse_dx,
                mouse_dy: input.mouse_dy,
                mouth,
                mic_indicator: mic_live,
            },
        );

        if self.cfg.overlay.visible {
            let begin = Instant::now();
            if self.renderer.render(&visual) {
                self.overlay.present(self.renderer.frame());
                self.metrics.record_frame(begin.elapsed());
            }
        }

        self.pace = if !self.cfg.overlay.visible {
            Pace::Hidden
        } else if self.animator.is_busy() || state.is_active() || mouth > 0 {
            Pace::Active
        } else if visual.sleeping || state == BehaviorState::Sleeping {
            Pace::Sleeping
        } else {
            Pace::Idle
        };
        self.metrics.record_tick(self.scheduler.fps(self.pace));

        let mut deadline = self.behavior.next_deadline(t);
        if self.cfg.overlay.visible && !visual.sleeping {
            let a = self.animator.next_event();
            deadline = Some(deadline.map_or(a, |d| d.min(a)));
        }
        if let Some((_, at)) = self.pending_size {
            let d = at.saturating_duration_since(now).as_secs_f64();
            deadline = Some(deadline.map_or(d, |x| x.min(d)));
        }
        self.next_tick = now + self.scheduler.next_delay(self.pace, deadline);

        if self.bridge.is_ui_open() && (prev != state || self.animator.mouth_test_active()) {
            self.publish_status();
        }
    }
}
