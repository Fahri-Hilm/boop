//! Microphone capture and volume-based mouth processing.
//!
//! Samples are reduced to a level inside the capture callback and discarded.
//! Nothing is recorded, stored or transmitted.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

use crate::config::AudioConfig;
use crate::i18n::Language;

/// Processing parameters for the level-to-mouth pipeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceParams {
    pub sensitivity: f32,
    pub noise_gate: f32,
    pub smoothing: f32,
    pub mouth_speed: f32,
    pub mouth_min: u8,
    pub mouth_max: u8,
    pub muted: bool,
}

impl From<&AudioConfig> for VoiceParams {
    fn from(c: &AudioConfig) -> Self {
        Self {
            sensitivity: c.sensitivity,
            noise_gate: c.noise_gate,
            smoothing: c.smoothing,
            mouth_speed: c.mouth_speed,
            mouth_min: c.mouth_min,
            mouth_max: c.mouth_max,
            muted: c.muted,
        }
    }
}

impl Default for VoiceParams {
    fn default() -> Self {
        Self::from(&AudioConfig::default())
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples
        .iter()
        .filter(|s| s.is_finite())
        .map(|&s| (s as f64) * (s as f64))
        .sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// Map a raw RMS value to a normalized 0..1 level.
pub fn normalize(rms: f32, sensitivity: f32) -> f32 {
    if !rms.is_finite() {
        return 0.0;
    }
    (rms.max(0.0) * sensitivity).clamp(0.0, 1.0)
}

/// Gate with hysteresis. Returns the level above the gate, rescaled to 0..1.
pub fn gate(level: f32, threshold: f32, was_open: bool) -> (bool, f32) {
    let close_at = threshold * 0.75;
    let open = if was_open { level > close_at } else { level > threshold };
    if !open {
        return (false, 0.0);
    }
    let span = (1.0 - threshold).max(1e-3);
    (true, ((level - threshold) / span).clamp(0.0, 1.0))
}

/// Envelope follower coefficient for a time constant in seconds.
pub fn coeff(time_constant: f32, dt: f32) -> f32 {
    if time_constant <= 0.0 {
        1.0
    } else {
        1.0 - (-dt / time_constant).exp()
    }
}

/// Map an envelope value to a mouth level within the configured range.
pub fn mouth_level(envelope: f32, min: u8, max: u8) -> u8 {
    if envelope < 0.02 {
        return 0;
    }
    let max = max.clamp(1, 3);
    let min = min.clamp(1, max);
    let steps = (max - min + 1) as f32;
    // Perceptual curve so quiet speech still opens the mouth a little.
    let v = envelope.clamp(0.0, 1.0).sqrt();
    let idx = ((v * steps) as u8).min(max - min);
    min + idx
}

#[derive(Debug, Clone, Default)]
pub struct VoiceProcessor {
    pub params: VoiceParams,
    gate_open: bool,
    level: f32,
    envelope: f32,
    mouth: u8,
    since_change: f32,
}

impl VoiceProcessor {
    pub fn new(params: VoiceParams) -> Self {
        Self {
            params,
            since_change: 1.0,
            ..Default::default()
        }
    }

    pub fn reset(&mut self) {
        self.gate_open = false;
        self.level = 0.0;
        self.envelope = 0.0;
        self.mouth = 0;
        self.since_change = 1.0;
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn envelope(&self) -> f32 {
        self.envelope
    }

    pub fn mouth(&self) -> u8 {
        self.mouth
    }

    pub fn process(&mut self, rms_value: f32, dt: f32) -> u8 {
        let p = self.params;
        self.level = normalize(rms_value, p.sensitivity);
        let (open, gated) = gate(self.level, p.noise_gate, self.gate_open);
        self.gate_open = open;

        let s = p.smoothing.clamp(0.0, 1.0);
        let attack = 0.005 + 0.06 * s;
        let release = 0.03 + 0.30 * s;
        let tc = if gated > self.envelope { attack } else { release };
        self.envelope += (gated - self.envelope) * coeff(tc, dt);
        if self.envelope < 1e-4 {
            self.envelope = 0.0;
        }

        if p.muted {
            self.mouth = 0;
            self.since_change = 1.0;
            return 0;
        }

        let target = mouth_level(self.envelope, p.mouth_min, p.mouth_max);
        self.since_change += dt;
        let interval = 0.02 + (1.0 - p.mouth_speed.clamp(0.0, 1.0)) * 0.16;
        if target != self.mouth && self.since_change >= interval {
            // Move at most one step at a time for smoother motion, except opening from closed.
            self.mouth = if self.mouth == 0 {
                p.mouth_min.clamp(1, 3).min(target)
            } else if target > self.mouth {
                self.mouth + 1
            } else if self.mouth - 1 < p.mouth_min {
                0
            } else {
                self.mouth - 1
            };
            self.since_change = 0.0;
        }
        self.mouth
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    ModuleStopped,
    NotFound,
    UnsupportedFormat,
    Disconnected,
    OpenFailed,
    /// Message reported by the audio backend.
    Backend(String),
}

impl AudioError {
    pub fn message(&self, lang: Language) -> &str {
        let s = lang.strings();
        match self {
            AudioError::ModuleStopped => s.audio_stopped,
            AudioError::NotFound => s.audio_not_found,
            AudioError::UnsupportedFormat => s.audio_unsupported,
            AudioError::Disconnected => s.audio_disconnected,
            AudioError::OpenFailed => s.audio_open_failed,
            AudioError::Backend(e) => e,
        }
    }
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message(Language::English))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioStatus {
    Disabled,
    Starting,
    /// Device name; empty when the backend could not provide one.
    Running(String),
    Error(AudioError),
}

impl AudioStatus {
    pub fn label(&self, lang: Language) -> String {
        let s = lang.strings();
        match self {
            AudioStatus::Disabled => s.off.into(),
            AudioStatus::Starting => s.audio_starting.into(),
            AudioStatus::Running(name) => {
                let name = if name.is_empty() { s.microphone } else { name.as_str() };
                format!("{}: {name}", s.audio_active)
            }
            AudioStatus::Error(e) => format!("{}: {}", s.audio_error, e.message(lang)),
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self, AudioStatus::Running(_))
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AudioLevels {
    pub level: f32,
    pub envelope: f32,
    pub mouth: u8,
}

struct Shared {
    level: AtomicU32,
    envelope: AtomicU32,
    mouth: AtomicU8,
    /// Milliseconds since `epoch` of the last processed block.
    heartbeat: AtomicU64,
    failed: AtomicBool,
    epoch: Instant,
    params: Mutex<VoiceParams>,
    params_gen: AtomicU64,
    status: Mutex<AudioStatus>,
    devices: Mutex<Vec<String>>,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn publish(&self, p: &VoiceProcessor) {
        self.level.store(p.level().to_bits(), Ordering::Relaxed);
        self.envelope.store(p.envelope().to_bits(), Ordering::Relaxed);
        let prev = self.mouth.swap(p.mouth(), Ordering::Relaxed);
        if prev != p.mouth() {
            (self.wake)();
        }
    }

    fn silence(&self) {
        self.level.store(0f32.to_bits(), Ordering::Relaxed);
        self.envelope.store(0f32.to_bits(), Ordering::Relaxed);
        if self.mouth.swap(0, Ordering::Relaxed) != 0 {
            (self.wake)();
        }
    }

    fn beat(&self) {
        self.heartbeat
            .store(self.epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    fn set_status(&self, s: AudioStatus) {
        *lock(&self.status) = s;
        (self.wake)();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

enum Command {
    Configure { enabled: bool, device: String },
    Refresh,
    Quit,
}

pub struct AudioEngine {
    shared: Arc<Shared>,
    tx: Sender<Command>,
    thread: Option<JoinHandle<()>>,
    current: (bool, String),
}

impl AudioEngine {
    pub fn start(cfg: &AudioConfig, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            level: AtomicU32::new(0),
            envelope: AtomicU32::new(0),
            mouth: AtomicU8::new(0),
            heartbeat: AtomicU64::new(0),
            failed: AtomicBool::new(false),
            epoch: Instant::now(),
            params: Mutex::new(VoiceParams::from(cfg)),
            params_gen: AtomicU64::new(0),
            status: Mutex::new(AudioStatus::Disabled),
            devices: Mutex::new(Vec::new()),
            wake: Box::new(wake),
        });
        let (tx, rx) = mpsc::channel();
        let s2 = shared.clone();
        let thread = std::thread::Builder::new()
            .name("boop-audio".into())
            .spawn(move || {
                let s3 = s2.clone();
                if catch_unwind(AssertUnwindSafe(|| audio_thread(s2, rx))).is_err() {
                    tracing::error!("audio thread panicked");
                    s3.silence();
                    s3.set_status(AudioStatus::Error(AudioError::ModuleStopped));
                }
            })
            .ok();
        let engine = Self {
            shared,
            tx,
            thread,
            current: (cfg.enabled, cfg.device.clone()),
        };
        let _ = engine.tx.send(Command::Configure {
            enabled: cfg.enabled,
            device: cfg.device.clone(),
        });
        engine
    }

    pub fn configure(&mut self, cfg: &AudioConfig) {
        let params = VoiceParams::from(cfg);
        {
            let mut cur = lock(&self.shared.params);
            if *cur != params {
                *cur = params;
                self.shared.params_gen.fetch_add(1, Ordering::Release);
            }
        }
        if params.muted {
            self.shared.mouth.store(0, Ordering::Relaxed);
        }
        if cfg.enabled != self.current.0 || cfg.device != self.current.1 {
            self.current = (cfg.enabled, cfg.device.clone());
            let _ = self.tx.send(Command::Configure {
                enabled: cfg.enabled,
                device: cfg.device.clone(),
            });
        }
    }

    pub fn refresh_devices(&self) {
        let _ = self.tx.send(Command::Refresh);
    }

    pub fn devices(&self) -> Vec<String> {
        lock(&self.shared.devices).clone()
    }

    pub fn status(&self) -> AudioStatus {
        lock(&self.shared.status).clone()
    }

    /// Same as `status().is_running()` without cloning the device name.
    pub fn is_running(&self) -> bool {
        lock(&self.shared.status).is_running()
    }

    pub fn levels(&self) -> AudioLevels {
        let s = &self.shared;
        AudioLevels {
            level: f32::from_bits(s.level.load(Ordering::Relaxed)),
            envelope: f32::from_bits(s.envelope.load(Ordering::Relaxed)),
            mouth: s.mouth.load(Ordering::Relaxed).min(3),
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Quit);
        if let Some(t) = self.thread.take() {
            // Do not hang shutdown on a stuck audio driver.
            let deadline = Instant::now() + Duration::from_millis(800);
            while !t.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }
}

fn enumerate(host: &cpal::Host) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(name) = d.name() {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

fn find_device(host: &cpal::Host, wanted: &str) -> Option<cpal::Device> {
    if wanted.is_empty() {
        return host.default_input_device();
    }
    host.input_devices()
        .ok()?
        .find(|d| d.name().map(|n| n == wanted).unwrap_or(false))
}

fn open_stream(host: &cpal::Host, wanted: &str, shared: &Arc<Shared>) -> Result<(cpal::Stream, String), AudioError> {
    let device = find_device(host, wanted).ok_or(AudioError::NotFound)?;
    let name = device.name().unwrap_or_default();

    let mut last_err = AudioError::UnsupportedFormat;
    let default = device.default_input_config().ok();
    // Only enumerate fallback formats if the default one cannot be opened.
    let fallbacks = std::iter::once_with(|| {
        device
            .supported_input_configs()
            .map(|list| {
                list.take(16)
                    .map(|range| {
                        let rate = range.max_sample_rate().0.min(48_000).max(range.min_sample_rate().0);
                        range.with_sample_rate(cpal::SampleRate(rate))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    })
    .flatten();
    for cfg in default.into_iter().chain(fallbacks) {
        let format = cfg.sample_format();
        let sc: cpal::StreamConfig = cfg.into();
        let built = match format {
            SampleFormat::F32 => build::<f32>(&device, &sc, shared),
            SampleFormat::F64 => build::<f64>(&device, &sc, shared),
            SampleFormat::I8 => build::<i8>(&device, &sc, shared),
            SampleFormat::I16 => build::<i16>(&device, &sc, shared),
            SampleFormat::I32 => build::<i32>(&device, &sc, shared),
            SampleFormat::I64 => build::<i64>(&device, &sc, shared),
            SampleFormat::U8 => build::<u8>(&device, &sc, shared),
            SampleFormat::U16 => build::<u16>(&device, &sc, shared),
            SampleFormat::U32 => build::<u32>(&device, &sc, shared),
            SampleFormat::U64 => build::<u64>(&device, &sc, shared),
            _ => continue,
        };
        match built {
            Ok(stream) => match stream.play() {
                Ok(()) => return Ok((stream, name)),
                Err(e) => last_err = AudioError::Backend(e.to_string()),
            },
            Err(e) => last_err = AudioError::Backend(e.to_string()),
        }
    }
    Err(last_err)
}

fn build<T>(device: &cpal::Device, cfg: &cpal::StreamConfig, shared: &Arc<Shared>) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = cfg.channels.max(1) as usize;
    let rate = cfg.sample_rate.0.max(1) as f32;
    let window = ((rate * 0.01) as usize).max(1);
    let dt = window as f32 / rate;
    let cb_shared = shared.clone();
    let err_shared = shared.clone();
    let mut gen = shared.params_gen.load(Ordering::Acquire);
    let mut proc = VoiceProcessor::new(*lock(&shared.params));
    proc.reset();
    let mut sum = 0.0f64;
    let mut count = 0usize;

    device.build_input_stream(
        cfg,
        move |data: &[T], _| {
            let g = cb_shared.params_gen.load(Ordering::Acquire);
            if g != gen {
                if let Ok(p) = cb_shared.params.try_lock() {
                    proc.params = *p;
                    gen = g;
                }
            }
            for frame in data.chunks_exact(channels) {
                let mut mono = 0.0f32;
                for &s in frame {
                    mono += f32::from_sample(s);
                }
                mono /= channels as f32;
                if mono.is_finite() {
                    sum += (mono as f64) * (mono as f64);
                }
                count += 1;
                if count >= window {
                    let r = (sum / count as f64).sqrt() as f32;
                    sum = 0.0;
                    count = 0;
                    proc.process(r, dt);
                }
            }
            cb_shared.beat();
            cb_shared.publish(&proc);
        },
        move |err| {
            tracing::warn!("audio stream error: {}", err);
            err_shared.failed.store(true, Ordering::Release);
            err_shared.silence();
        },
        None,
    )
}

fn audio_thread(shared: Arc<Shared>, rx: Receiver<Command>) {
    let host = cpal::default_host();
    let mut enabled = false;
    let mut device = String::new();
    let mut stream: Option<cpal::Stream> = None;
    let mut retry_at = Instant::now();
    let mut backoff = Duration::from_secs(1);
    let mut default_name = String::new();
    let mut last_check = Instant::now();

    *lock(&shared.devices) = enumerate(&host);

    loop {
        let cmd = if !enabled {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else if stream.is_none() {
            // Nothing to watch until the next retry.
            rx.recv_timeout(retry_at.saturating_duration_since(Instant::now()))
        } else {
            rx.recv_timeout(Duration::from_millis(250))
        };
        match cmd {
            Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Command::Refresh) => {
                *lock(&shared.devices) = enumerate(&host);
                if enabled && stream.is_none() {
                    retry_at = Instant::now();
                }
                (shared.wake)();
            }
            Ok(Command::Configure { enabled: e, device: d }) => {
                stream = None;
                shared.silence();
                enabled = e;
                device = d;
                backoff = Duration::from_secs(1);
                retry_at = Instant::now();
                shared.set_status(if enabled { AudioStatus::Starting } else { AudioStatus::Disabled });
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        if !enabled {
            continue;
        }

        if stream.is_some() {
            let now_ms = shared.epoch.elapsed().as_millis() as u64;
            let stalled = now_ms.saturating_sub(shared.heartbeat.load(Ordering::Relaxed)) > 2000;
            let mut lost = shared.failed.swap(false, Ordering::AcqRel) || stalled;
            if !lost && last_check.elapsed() > Duration::from_secs(3) {
                last_check = Instant::now();
                if device.is_empty() {
                    let cur = host.default_input_device().and_then(|d| d.name().ok()).unwrap_or_default();
                    lost = cur != default_name;
                } else {
                    lost = find_device(&host, &device).is_none();
                }
            }
            if lost {
                tracing::warn!("audio input lost; recovering");
                stream = None;
                shared.silence();
                shared.set_status(AudioStatus::Error(AudioError::Disconnected));
                *lock(&shared.devices) = enumerate(&host);
                retry_at = Instant::now() + Duration::from_millis(500);
            }
            continue;
        }

        if Instant::now() < retry_at {
            continue;
        }
        shared.failed.store(false, Ordering::Release);
        shared.beat();
        let result = catch_unwind(AssertUnwindSafe(|| open_stream(&host, &device, &shared)))
            .unwrap_or_else(|_| Err(AudioError::OpenFailed));
        match result {
            Ok((s, name)) => {
                tracing::info!("audio input started");
                stream = Some(s);
                if device.is_empty() {
                    default_name = host.default_input_device().and_then(|d| d.name().ok()).unwrap_or_default();
                }
                last_check = Instant::now();
                backoff = Duration::from_secs(1);
                shared.set_status(AudioStatus::Running(name));
            }
            Err(e) => {
                tracing::warn!("audio input unavailable: {}", e);
                shared.silence();
                shared.set_status(AudioStatus::Error(e));
                retry_at = Instant::now() + backoff;
                backoff = (backoff * 2).min(Duration::from_secs(10));
            }
        }
    }
    drop(stream);
    shared.silence();
}

/// Synthetic mouth preview used by the settings test button.
pub fn preview_level(t: f32) -> f32 {
    let phrase = (t % 2.4) < 1.8;
    if !phrase {
        return 0.0;
    }
    let v = 0.5 + 0.35 * (t * 9.0).sin() + 0.15 * (t * 3.1).sin();
    v.clamp(0.0, 1.0) * 0.12
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> VoiceParams {
        VoiceParams {
            sensitivity: 1.0,
            noise_gate: 0.1,
            smoothing: 0.3,
            mouth_speed: 1.0,
            mouth_min: 1,
            mouth_max: 3,
            muted: false,
        }
    }

    fn feed(p: &mut VoiceProcessor, r: f32, secs: f32) -> u8 {
        for _ in 0..(secs / 0.01) as usize {
            p.process(r, 0.01);
        }
        p.mouth()
    }

    #[test]
    fn rms_values() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[0.5, -0.5, 0.5, -0.5]) - 0.5).abs() < 1e-6);
        assert_eq!(rms(&[f32::NAN, 0.0]), 0.0);
    }

    #[test]
    fn sensitivity_scales_and_clamps() {
        assert!((normalize(0.1, 2.0) - 0.2).abs() < 1e-6);
        assert_eq!(normalize(0.5, 10.0), 1.0);
        assert_eq!(normalize(f32::NAN, 1.0), 0.0);
    }

    #[test]
    fn noise_gate_with_hysteresis() {
        assert_eq!(gate(0.05, 0.1, false), (false, 0.0));
        let (open, v) = gate(0.55, 0.1, false);
        assert!(open);
        assert!((v - 0.5).abs() < 1e-5);
        assert!(gate(0.09, 0.1, true).0);
        assert!(!gate(0.07, 0.1, true).0);
    }

    #[test]
    fn silence_and_noise_keep_mouth_closed() {
        let mut p = VoiceProcessor::new(params());
        assert_eq!(feed(&mut p, 0.0, 0.5), 0);
        assert_eq!(feed(&mut p, 0.08, 0.5), 0);
    }

    #[test]
    fn louder_opens_wider() {
        let mut quiet = VoiceProcessor::new(params());
        let mut loud = VoiceProcessor::new(params());
        let q = feed(&mut quiet, 0.15, 0.6);
        let l = feed(&mut loud, 0.9, 0.6);
        assert_eq!(q, 1);
        assert_eq!(l, 3);
        assert_eq!(feed(&mut loud, 0.0, 1.0), 0);
    }

    #[test]
    fn smoothing_slows_response() {
        let mut fast = VoiceProcessor::new(VoiceParams { smoothing: 0.0, ..params() });
        let mut slow = VoiceProcessor::new(VoiceParams { smoothing: 1.0, ..params() });
        fast.process(0.8, 0.01);
        slow.process(0.8, 0.01);
        assert!(fast.envelope() > slow.envelope());
        assert_eq!(coeff(0.0, 0.01), 1.0);
    }

    #[test]
    fn mouth_range_is_respected() {
        assert_eq!(mouth_level(0.0, 1, 3), 0);
        assert_eq!(mouth_level(0.05, 2, 3), 2);
        assert_eq!(mouth_level(1.0, 1, 2), 2);
        assert_eq!(mouth_level(1.0, 3, 3), 3);
        let mut p = VoiceProcessor::new(VoiceParams { mouth_min: 2, mouth_max: 2, ..params() });
        for i in 0..100 {
            let m = p.process(if i < 50 { 0.9 } else { 0.0 }, 0.01);
            assert!(m == 0 || m == 2);
        }
    }

    #[test]
    fn mouth_speed_limits_changes() {
        let count = |speed: f32| {
            let mut p = VoiceProcessor::new(VoiceParams { mouth_speed: speed, smoothing: 0.0, ..params() });
            let mut changes = 0;
            let mut last = 0;
            for i in 0..200 {
                let r = if (i / 3) % 2 == 0 { 0.9 } else { 0.0 };
                let m = p.process(r, 0.01);
                if m != last {
                    changes += 1;
                    last = m;
                }
            }
            changes
        };
        assert!(count(1.0) > count(0.0));
    }

    #[test]
    fn mute_closes_mouth_but_keeps_meter() {
        let mut p = VoiceProcessor::new(VoiceParams { muted: true, ..params() });
        assert_eq!(feed(&mut p, 0.9, 0.5), 0);
        assert!(p.level() > 0.5);
    }

    #[test]
    fn reset_clears_state() {
        let mut p = VoiceProcessor::new(params());
        feed(&mut p, 0.9, 0.5);
        p.reset();
        assert_eq!(p.mouth(), 0);
        assert_eq!(p.envelope(), 0.0);
    }

    #[test]
    fn preview_signal_is_bounded() {
        for i in 0..300 {
            let v = preview_level(i as f32 * 0.01);
            assert!((0.0..=0.12).contains(&v));
        }
    }
}
