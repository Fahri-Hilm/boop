//! State shared between the overlay runtime and the settings window.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::animation::AnimationOverride;
use crate::audio::AudioShared;
use crate::behavior::BehaviorState;
use crate::config::Config;
use crate::hotkeys::HotkeyConflict;
use crate::metrics::Metrics;
use crate::overlay::Monitor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiCommand {
    RefreshAudio,
    MouthTest,
    SetAnimation(AnimationOverride),
    ResetPosition,
    MoveToMonitor(usize),
    SuspendHotkeys(bool),
    Quit,
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub behavior: BehaviorState,
    pub animation: AnimationOverride,
    pub metrics: Metrics,
    pub monitors: Vec<Monitor>,
    pub current_monitor: Option<usize>,
    pub hotkey_conflicts: Vec<HotkeyConflict>,
    pub keyboard_ok: bool,
    pub mouse_ok: bool,
    pub mouth: u8,
    pub mouth_test: bool,
    pub sprite_memory_mb: f32,
    pub mouse_range: f32,
}

pub struct Shared {
    pub config: Config,
    pub config_dirty: bool,
    pub status: Status,
    pub commands: Vec<UiCommand>,
}

pub struct Bridge {
    inner: Mutex<Shared>,
    pub audio: Arc<AudioShared>,
    wake: Box<dyn Fn() + Send + Sync>,
    pub ui_open: AtomicBool,
    pub ui_focus: AtomicBool,
    pub ui_close: AtomicBool,
}

impl Bridge {
    pub fn new(
        config: Config,
        audio: Arc<AudioShared>,
        wake: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Shared {
                config,
                config_dirty: false,
                status: Status::default(),
                commands: Vec::new(),
            }),
            audio,
            wake,
            ui_open: AtomicBool::new(false),
            ui_focus: AtomicBool::new(false),
            ui_close: AtomicBool::new(false),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn wake(&self) {
        (self.wake)();
    }

    pub fn send(&self, cmd: UiCommand) {
        self.lock().commands.push(cmd);
        self.wake();
    }

    pub fn is_ui_open(&self) -> bool {
        self.ui_open.load(Ordering::Acquire)
    }
}
