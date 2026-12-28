//! Microphone level processing. Audio is reduced to a single level value
//! locally and is never recorded, stored or transmitted.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::AudioConfig;

/// Base gain that maps typical speech RMS into the 0..1 meter range.
const BASE_GAIN: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcmFormat {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
}

impl PcmFormat {
    pub fn bytes(self) -> usize {
        match self {
            PcmFormat::I8 | PcmFormat::U8 => 1,
            PcmFormat::I16 | PcmFormat::U16 => 2,
            PcmFormat::I32 | PcmFormat::U32 | PcmFormat::F32 => 4,
            PcmFormat::I64 | PcmFormat::U64 | PcmFormat::F64 => 8,
        }
    }

    /// Decode one native-endian sample into -1..1.
    pub fn decode(self, b: &[u8]) -> f32 {
        let v = match self {
            PcmFormat::I8 => b[0] as i8 as f32 / 128.0,
            PcmFormat::U8 => (b[0] as f32 - 128.0) / 128.0,
            PcmFormat::I16 => i16::from_ne_bytes([b[0], b[1]]) as f32 / 32768.0,
            PcmFormat::U16 => (u16::from_ne_bytes([b[0], b[1]]) as f32 - 32768.0) / 32768.0,
            PcmFormat::I32 => i32::from_ne_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
            PcmFormat::U32 => {
                ((u32::from_ne_bytes([b[0], b[1], b[2], b[3]]) as f64 - 2_147_483_648.0)
                    / 2_147_483_648.0) as f32
            }
            PcmFormat::I64 => {
                (i64::from_ne_bytes(eight(b)) as f64 / 9.223_372_036_854_776e18) as f32
            }
            PcmFormat::U64 => {
                ((u64::from_ne_bytes(eight(b)) as f64 - 9.223_372_036_854_776e18)
                    / 9.223_372_036_854_776e18) as f32
            }
            PcmFormat::F32 => f32::from_ne_bytes([b[0], b[1], b[2], b[3]]),
            PcmFormat::F64 => f64::from_ne_bytes(eight(b)) as f32,
        };
        if v.is_finite() {
            v.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }
}

fn eight(b: &[u8]) -> [u8; 8] {
    let mut a = [0; 8];
    a.copy_from_slice(&b[..8]);
    a
}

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

/// Accumulates energy over short windows without keeping any samples.
#[derive(Debug, Clone)]
pub struct LevelMeter {
    channels: usize,
    window_frames: usize,
    sum_sq: f64,
    frames: usize,
    peak: f32,
}

impl LevelMeter {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        let channels = channels.max(1) as usize;
        // 10 ms windows.
        let window_frames = (sample_rate.max(8000) / 100) as usize;
        Self {
            channels,
            window_frames,
            sum_sq: 0.0,
            frames: 0,
            peak: 0.0,
        }
    }

    pub fn window_secs(&self, sample_rate: u32) -> f32 {
        self.window_frames as f32 / sample_rate.max(1) as f32
    }

    /// Feed interleaved PCM bytes; `out` receives (rms, peak) per completed window.
    pub fn feed(&mut self, format: PcmFormat, data: &[u8], mut out: impl FnMut(f32, f32)) {
        let bps = format.bytes();
        let frame_bytes = bps * self.channels;
        for frame in data.chunks_exact(frame_bytes) {
            // Use the loudest channel so single-sided stereo mics still register.
            let mut loudest = 0.0f32;
            for s in frame.chunks_exact(bps) {
                let v = format.decode(s).abs();
                if v > loudest {
                    loudest = v;
                }
            }
            self.sum_sq += (loudest * loudest) as f64;
            self.peak = self.peak.max(loudest);
            self.frames += 1;
            if self.frames >= self.window_frames {
                let r = (self.sum_sq / self.frames as f64).sqrt() as f32;
                out(r, self.peak);
                self.sum_sq = 0.0;
                self.frames = 0;
                self.peak = 0.0;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioParams {
    pub sensitivity: f32,
    pub noise_gate: f32,
    pub smoothing: f32,
    pub mouth_speed: f32,
    pub mouth_min: u8,
    pub mouth_max: u8,
    pub muted: bool,
}

impl From<&AudioConfig> for AudioParams {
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

impl Default for AudioParams {
    fn default() -> Self {
        (&AudioConfig::default()).into()
    }
}

/// Normalize an RMS value into the 0..1 meter range.
pub fn normalized_level(rms: f32, sensitivity: f32) -> f32 {
    if !rms.is_finite() || rms <= 0.0 {
        return 0.0;
    }
    (rms * BASE_GAIN * sensitivity).clamp(0.0, 1.0)
}

/// Remove levels below the gate and rescale the remainder to 0..1.
pub fn apply_gate(level: f32, gate: f32) -> f32 {
    let gate = gate.clamp(0.0, 0.99);
    if level <= gate {
        0.0
    } else {
        ((level - gate) / (1.0 - gate)).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioOutput {
    /// Instantaneous normalized input level.
    pub level: f32,
    /// Smoothed envelope after the noise gate.
    pub envelope: f32,
    pub mouth: u8,
}

/// Noise gate, envelope follower and mouth mapping.
#[derive(Debug, Clone, Default)]
pub struct MouthProcessor {
    envelope: f32,
    mouth: u8,
    since_change: f32,
    gate_open: bool,
}

impl MouthProcessor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn process(&mut self, rms: f32, dt: f32, p: &AudioParams) -> AudioOutput {
        let dt = dt.clamp(0.0, 0.25);
        let level = normalized_level(rms, p.sensitivity);

        // Hysteresis keeps the gate from chattering around the threshold.
        let close_at = p.noise_gate * 0.75;
        self.gate_open = if self.gate_open {
            level > close_at
        } else {
            level > p.noise_gate
        };
        let target = if self.gate_open {
            apply_gate(level, close_at).max(0.02)
        } else {
            0.0
        };

        let speed = p.mouth_speed.clamp(0.25, 3.0);
        let s = p.smoothing.clamp(0.0, 1.0);
        let attack = (0.005 + 0.06 * s) / speed;
        let release = (0.03 + 0.35 * s) / speed;
        let tau = if target > self.envelope {
            attack
        } else {
            release
        };
        let k = 1.0 - (-dt / tau.max(1e-4)).exp();
        self.envelope += (target - self.envelope) * k;
        if target == 0.0 && self.envelope < 0.01 {
            self.envelope = 0.0;
        }

        self.since_change += dt;
        let desired = map_mouth(self.envelope, self.mouth, p.mouth_min, p.mouth_max);
        let min_interval = 0.03 / speed;
        if desired != self.mouth && (self.since_change >= min_interval || self.mouth == 0) {
            self.mouth = desired;
            self.since_change = 0.0;
        }

        AudioOutput {
            level,
            envelope: self.envelope,
            mouth: if p.muted { 0 } else { self.mouth },
        }
    }
}

/// Map an envelope value to a mouth sprite index 0..=3.
pub fn map_mouth(envelope: f32, current: u8, min: u8, max: u8) -> u8 {
    let max = max.clamp(1, 3);
    let min = min.clamp(1, max);
    let open_threshold = if current == 0 { 0.04 } else { 0.02 };
    if envelope < open_threshold {
        return 0;
    }
    let steps = (max - min + 1) as f32;
    // Slight curve so normal speech reaches the middle of the range.
    let shaped = envelope.clamp(0.0, 1.0).sqrt();
    let pos = shaped * steps;
    let mut idx = (pos.floor() as u8).min(max - min);
    if current >= min && current <= max {
        let cur = current - min;
        let hyst = 0.12;
        let near_up = idx > cur && pos < (cur as f32 + 1.0) + hyst;
        let near_down = idx < cur && pos > cur as f32 - hyst;
        if near_up || near_down {
            idx = cur;
        }
    }
    min + idx
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AudioStatus {
    #[default]
    Disabled,
    Starting,
    Running,
    Recovering(String),
}

impl AudioStatus {
    pub fn label(&self) -> String {
        match self {
            AudioStatus::Disabled => "Nonaktif".into(),
            AudioStatus::Starting => "Memulai...".into(),
            AudioStatus::Running => "Aktif".into(),
            AudioStatus::Recovering(e) => format!("Mencoba memulihkan ({e})"),
        }
    }
}

fn store_f(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}
fn load_f(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

/// Lock-free values shared between the audio callback and the rest of the app.
#[derive(Default)]
pub struct AudioShared {
    level: AtomicU32,
    envelope: AtomicU32,
    peak: AtomicU32,
    mouth: AtomicU8,
    #[cfg_attr(not(windows), allow(dead_code))]
    callbacks: AtomicU64,
    #[cfg_attr(not(windows), allow(dead_code))]
    failed: AtomicBool,
    running: AtomicBool,
    sensitivity: AtomicU32,
    noise_gate: AtomicU32,
    smoothing: AtomicU32,
    mouth_speed: AtomicU32,
    mouth_min: AtomicU8,
    mouth_max: AtomicU8,
    muted: AtomicBool,
    info: Mutex<AudioInfo>,
    waker: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

#[derive(Debug, Clone, Default)]
pub struct AudioInfo {
    pub status: AudioStatus,
    pub devices: Vec<String>,
    pub active_device: String,
    pub format: String,
}

impl AudioShared {
    pub fn new(p: AudioParams) -> Self {
        let s = Self::default();
        s.set_params(p);
        s
    }

    pub fn set_params(&self, p: AudioParams) {
        store_f(&self.sensitivity, p.sensitivity);
        store_f(&self.noise_gate, p.noise_gate);
        store_f(&self.smoothing, p.smoothing);
        store_f(&self.mouth_speed, p.mouth_speed);
        self.mouth_min.store(p.mouth_min, Ordering::Relaxed);
        self.mouth_max.store(p.mouth_max, Ordering::Relaxed);
        self.muted.store(p.muted, Ordering::Relaxed);
        if p.muted {
            self.mouth.store(0, Ordering::Relaxed);
        }
    }

    pub fn params(&self) -> AudioParams {
        AudioParams {
            sensitivity: load_f(&self.sensitivity),
            noise_gate: load_f(&self.noise_gate),
            smoothing: load_f(&self.smoothing),
            mouth_speed: load_f(&self.mouth_speed),
            mouth_min: self.mouth_min.load(Ordering::Relaxed),
            mouth_max: self.mouth_max.load(Ordering::Relaxed),
            muted: self.muted.load(Ordering::Relaxed),
        }
    }

    pub fn output(&self) -> AudioOutput {
        AudioOutput {
            level: load_f(&self.level),
            envelope: load_f(&self.envelope),
            mouth: if self.muted.load(Ordering::Relaxed) {
                0
            } else {
                self.mouth.load(Ordering::Relaxed)
            },
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn peak(&self) -> f32 {
        load_f(&self.peak)
    }

    pub fn info(&self) -> AudioInfo {
        self.info.lock().map(|i| i.clone()).unwrap_or_default()
    }

    pub fn set_waker(&self, w: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut g) = self.waker.lock() {
            *g = Some(w);
        }
    }

    #[allow(dead_code)]
    fn publish(&self, o: AudioOutput, peak: f32, waker: Option<&Arc<dyn Fn() + Send + Sync>>) {
        store_f(&self.level, o.level);
        store_f(&self.envelope, o.envelope);
        store_f(&self.peak, peak);
        let prev = self.mouth.swap(o.mouth, Ordering::Relaxed);
        if prev != o.mouth {
            if let Some(w) = waker {
                w();
            }
        }
    }

    #[allow(dead_code)]
    fn silence(&self) {
        store_f(&self.level, 0.0);
        store_f(&self.envelope, 0.0);
        store_f(&self.peak, 0.0);
        self.mouth.store(0, Ordering::Relaxed);
    }

    #[allow(dead_code)]
    fn update_info(&self, f: impl FnOnce(&mut AudioInfo)) {
        if let Ok(mut i) = self.info.lock() {
            f(&mut i);
            self.running
                .store(i.status == AudioStatus::Running, Ordering::Relaxed);
        }
    }
}

/// Exponential backoff for device recovery, in milliseconds.
pub fn retry_delay_ms(attempt: u32) -> u64 {
    (500u64 << attempt.min(5)).min(10_000)
}

#[cfg(windows)]
pub use capture::AudioEngine;

#[cfg(windows)]
mod capture {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    enum Command {
        Configure { enabled: bool, device: String },
        Refresh,
        Shutdown,
    }

    /// Owns a control thread that manages the capture stream.
    pub struct AudioEngine {
        shared: Arc<AudioShared>,
        tx: Sender<Command>,
        thread: Option<JoinHandle<()>>,
        enabled: bool,
        device: String,
    }

    impl AudioEngine {
        pub fn start(cfg: &AudioConfig, waker: Arc<dyn Fn() + Send + Sync>) -> Self {
            let shared = Arc::new(AudioShared::new(cfg.into()));
            shared.set_waker(waker);
            let (tx, rx) = mpsc::channel();
            let s = shared.clone();
            let thread = std::thread::Builder::new()
                .name("boop-audio".into())
                .spawn(move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        control_loop(&s, rx)
                    }));
                    if result.is_err() {
                        s.silence();
                        s.update_info(|i| {
                            i.status = AudioStatus::Recovering("kesalahan internal audio".into())
                        });
                        tracing::error!("audio thread stopped unexpectedly");
                    }
                })
                .ok();
            let _ = tx.send(Command::Configure {
                enabled: cfg.enabled,
                device: cfg.device.clone(),
            });
            Self {
                shared,
                tx,
                thread,
                enabled: cfg.enabled,
                device: cfg.device.clone(),
            }
        }

        pub fn shared(&self) -> &Arc<AudioShared> {
            &self.shared
        }

        pub fn apply(&mut self, cfg: &AudioConfig) {
            self.shared.set_params(cfg.into());
            if cfg.enabled != self.enabled || cfg.device != self.device {
                self.enabled = cfg.enabled;
                self.device = cfg.device.clone();
                self.shared.silence();
                let _ = self.tx.send(Command::Configure {
                    enabled: cfg.enabled,
                    device: cfg.device.clone(),
                });
            }
        }

        pub fn refresh(&self) {
            let _ = self.tx.send(Command::Refresh);
        }
    }

    impl Drop for AudioEngine {
        fn drop(&mut self) {
            let _ = self.tx.send(Command::Shutdown);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    fn list_devices(host: &cpal::Host) -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(devices) = host.input_devices() {
            for d in devices {
                if let Ok(n) = d.name() {
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
            }
        }
        names
    }

    fn find_device(host: &cpal::Host, name: &str) -> Result<cpal::Device, String> {
        if name.is_empty() {
            return host
                .default_input_device()
                .ok_or_else(|| "tidak ada mikrofon".to_string());
        }
        let devices = host
            .input_devices()
            .map_err(|_| "gagal membaca daftar mikrofon".to_string())?;
        for d in devices {
            if d.name().map(|n| n == name).unwrap_or(false) {
                return Ok(d);
            }
        }
        Err("mikrofon terpilih tidak ditemukan".into())
    }

    fn pcm(f: SampleFormat) -> Option<PcmFormat> {
        Some(match f {
            SampleFormat::I8 => PcmFormat::I8,
            SampleFormat::U8 => PcmFormat::U8,
            SampleFormat::I16 => PcmFormat::I16,
            SampleFormat::U16 => PcmFormat::U16,
            SampleFormat::I32 => PcmFormat::I32,
            SampleFormat::U32 => PcmFormat::U32,
            SampleFormat::I64 => PcmFormat::I64,
            SampleFormat::U64 => PcmFormat::U64,
            SampleFormat::F32 => PcmFormat::F32,
            SampleFormat::F64 => PcmFormat::F64,
            _ => return None,
        })
    }

    fn open_stream(
        shared: &Arc<AudioShared>,
        device: &cpal::Device,
    ) -> Result<(cpal::Stream, String), String> {
        let mut candidates = Vec::new();
        if let Ok(c) = device.default_input_config() {
            candidates.push(c);
        }
        if let Ok(list) = device.supported_input_configs() {
            for range in list.take(16) {
                let rate = 48_000u32.clamp(range.min_sample_rate().0, range.max_sample_rate().0);
                candidates.push(range.with_sample_rate(cpal::SampleRate(rate)));
            }
        }
        let mut last_err = "format audio tidak didukung".to_string();
        for cfg in candidates {
            let Some(format) = pcm(cfg.sample_format()) else {
                continue;
            };
            let rate = cfg.sample_rate().0;
            let channels = cfg.channels();
            let mut meter = LevelMeter::new(rate, channels);
            let dt = meter.window_secs(rate);
            let mut proc = MouthProcessor::new();
            let s = shared.clone();
            let waker = shared.waker.lock().ok().and_then(|w| w.clone());
            let err_shared = shared.clone();
            let stream = device.build_input_stream_raw(
                &cfg.config(),
                cfg.sample_format(),
                move |data, _| {
                    s.callbacks.fetch_add(1, Ordering::Relaxed);
                    let params = s.params();
                    meter.feed(format, data.bytes(), |r, peak| {
                        let out = proc.process(r, dt, &params);
                        s.publish(out, peak, waker.as_ref());
                    });
                },
                move |err| {
                    tracing::warn!("audio stream error: {err}");
                    err_shared.failed.store(true, Ordering::Relaxed);
                    err_shared.silence();
                },
                Some(Duration::from_secs(2)),
            );
            match stream {
                Ok(stream) => match stream.play() {
                    Ok(()) => {
                        let desc = format!("{} Hz, {} kanal, {:?}", rate, channels, format);
                        return Ok((stream, desc));
                    }
                    Err(e) => {
                        tracing::warn!("could not start audio stream: {e}");
                        last_err = "gagal memulai mikrofon".into();
                    }
                },
                Err(e) => {
                    tracing::warn!("could not open audio stream: {e}");
                    last_err = "mikrofon tidak dapat dibuka".into();
                }
            }
        }
        Err(last_err)
    }

    fn control_loop(shared: &Arc<AudioShared>, rx: Receiver<Command>) {
        let host = cpal::default_host();
        let mut enabled = false;
        let mut device_name = String::new();
        let mut stream: Option<cpal::Stream> = None;
        let mut attempt = 0u32;
        let mut retry_at = Instant::now();
        let mut last_count = 0u64;
        let mut last_progress = Instant::now();
        let mut last_enum = Instant::now();

        let devices = list_devices(&host);
        shared.update_info(|i| i.devices = devices);

        loop {
            let timeout = if !enabled {
                Duration::from_secs(3600)
            } else if stream.is_some() {
                Duration::from_millis(500)
            } else {
                retry_at.saturating_duration_since(Instant::now())
            };
            match rx.recv_timeout(timeout) {
                Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Command::Refresh) => {
                    let devices = list_devices(&host);
                    shared.update_info(|i| i.devices = devices);
                    last_enum = Instant::now();
                    if enabled && stream.is_none() {
                        attempt = 0;
                        retry_at = Instant::now();
                    }
                }
                Ok(Command::Configure { enabled: e, device }) => {
                    stream = None;
                    shared.silence();
                    enabled = e;
                    device_name = device;
                    attempt = 0;
                    retry_at = Instant::now();
                    shared.update_info(|i| {
                        i.status = if e {
                            AudioStatus::Starting
                        } else {
                            AudioStatus::Disabled
                        };
                        i.active_device.clear();
                        i.format.clear();
                    });
                }
                Err(RecvTimeoutError::Timeout) => {}
            }

            if !enabled {
                continue;
            }

            if stream.is_some() {
                let count = shared.callbacks.load(Ordering::Relaxed);
                if count != last_count {
                    last_count = count;
                    last_progress = Instant::now();
                    attempt = 0;
                }
                let stalled = last_progress.elapsed() > Duration::from_secs(3);
                let mut missing = false;
                if last_enum.elapsed() > Duration::from_secs(5) {
                    last_enum = Instant::now();
                    let devices = list_devices(&host);
                    let active = shared.info().active_device;
                    missing = !device_name.is_empty() && !devices.contains(&active);
                    if device_name.is_empty() {
                        // Follow changes of the system default device.
                        if let Some(def) = host.default_input_device().and_then(|d| d.name().ok()) {
                            if def != active {
                                missing = true;
                            }
                        }
                    }
                    shared.update_info(|i| i.devices = devices);
                }
                if shared.failed.load(Ordering::Relaxed) || stalled || missing {
                    tracing::warn!("microphone stream lost; recovering");
                    stream = None;
                    shared.silence();
                    shared.update_info(|i| {
                        i.status = AudioStatus::Recovering("mikrofon terputus".into());
                        i.active_device.clear();
                    });
                    retry_at = Instant::now() + Duration::from_millis(retry_delay_ms(attempt));
                    attempt += 1;
                }
                continue;
            }

            if Instant::now() < retry_at {
                continue;
            }
            shared.failed.store(false, Ordering::Relaxed);
            let result = find_device(&host, &device_name).and_then(|d| {
                let name = d.name().unwrap_or_default();
                open_stream(shared, &d).map(|(s, f)| (s, f, name))
            });
            match result {
                Ok((s, format, name)) => {
                    tracing::info!("microphone capture started ({format})");
                    stream = Some(s);
                    last_count = shared.callbacks.load(Ordering::Relaxed);
                    last_progress = Instant::now();
                    last_enum = Instant::now();
                    let devices = list_devices(&host);
                    shared.update_info(|i| {
                        i.status = AudioStatus::Running;
                        i.active_device = name;
                        i.format = format;
                        i.devices = devices;
                    });
                }
                Err(e) => {
                    shared.silence();
                    let devices = list_devices(&host);
                    shared.update_info(|i| {
                        i.status = AudioStatus::Recovering(e);
                        i.devices = devices;
                    });
                    retry_at = Instant::now() + Duration::from_millis(retry_delay_ms(attempt));
                    attempt = attempt.saturating_add(1);
                }
            }
        }
        drop(stream);
        shared.silence();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> AudioParams {
        AudioParams {
            sensitivity: 1.0,
            noise_gate: 0.1,
            smoothing: 0.5,
            mouth_speed: 1.0,
            mouth_min: 1,
            mouth_max: 3,
            muted: false,
        }
    }

    fn feed(p: &mut MouthProcessor, rms: f32, secs: f32, prm: &AudioParams) -> AudioOutput {
        let mut o = AudioOutput::default();
        for _ in 0..(secs / 0.01) as usize {
            o = p.process(rms, 0.01, prm);
        }
        o
    }

    #[test]
    fn rms_of_known_signals() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[0.5, -0.5, 0.5, -0.5]) - 0.5).abs() < 1e-6);
        assert_eq!(rms(&[0.0; 16]), 0.0);
    }

    #[test]
    fn decodes_common_formats() {
        assert!((PcmFormat::I16.decode(&16384i16.to_ne_bytes()) - 0.5).abs() < 1e-4);
        assert!((PcmFormat::U16.decode(&32768u16.to_ne_bytes())).abs() < 1e-4);
        assert!((PcmFormat::U8.decode(&[128])).abs() < 1e-4);
        assert!((PcmFormat::I32.decode(&(i32::MIN / 2).to_ne_bytes()) + 0.5).abs() < 1e-4);
        assert_eq!(PcmFormat::F32.decode(&f32::NAN.to_ne_bytes()), 0.0);
        assert!((PcmFormat::F64.decode(&0.25f64.to_ne_bytes()) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn meter_emits_windows_for_stereo_i16() {
        let mut m = LevelMeter::new(48_000, 2);
        let mut data = Vec::new();
        for _ in 0..960 {
            data.extend_from_slice(&0i16.to_ne_bytes());
            data.extend_from_slice(&16384i16.to_ne_bytes());
        }
        let mut outs = Vec::new();
        m.feed(PcmFormat::I16, &data, |r, p| outs.push((r, p)));
        assert_eq!(outs.len(), 2);
        assert!((outs[0].0 - 0.5).abs() < 1e-3);
        assert!((outs[0].1 - 0.5).abs() < 1e-3);
    }

    #[test]
    fn silence_and_noise_keep_mouth_closed() {
        let mut p = MouthProcessor::new();
        assert_eq!(feed(&mut p, 0.0, 0.5, &params()).mouth, 0);
        // 0.01 * 4 = 0.04, below the 0.1 gate.
        assert_eq!(feed(&mut p, 0.01, 0.5, &params()).mouth, 0);
    }

    #[test]
    fn louder_input_opens_mouth_wider() {
        let prm = params();
        let quiet = feed(&mut MouthProcessor::new(), 0.04, 0.5, &prm).mouth;
        let loud = feed(&mut MouthProcessor::new(), 0.3, 0.5, &prm).mouth;
        assert!(quiet >= 1);
        assert_eq!(loud, 3);
        assert!(loud > quiet);
    }

    #[test]
    fn sensitivity_scales_level() {
        assert!(normalized_level(0.05, 2.0) > normalized_level(0.05, 1.0));
        assert_eq!(normalized_level(1.0, 10.0), 1.0);
        assert_eq!(apply_gate(0.1, 0.2), 0.0);
        assert!((apply_gate(0.6, 0.2) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn envelope_is_smoothed_and_releases() {
        let prm = params();
        let mut p = MouthProcessor::new();
        let first = p.process(0.3, 0.01, &prm);
        assert!(first.envelope > 0.0 && first.envelope < 1.0);
        let held = feed(&mut p, 0.3, 1.0, &prm);
        assert!(held.envelope > 0.95);
        let after = p.process(0.0, 0.01, &prm);
        assert!(after.envelope < held.envelope && after.envelope > 0.5);
        let done = feed(&mut p, 0.0, 2.0, &prm);
        assert_eq!(done.mouth, 0);
        assert_eq!(done.envelope, 0.0);
    }

    #[test]
    fn more_smoothing_is_slower() {
        let mut fast = params();
        fast.smoothing = 0.0;
        let mut slow = params();
        slow.smoothing = 1.0;
        let a = MouthProcessor::new().process(0.3, 0.01, &fast).envelope;
        let b = MouthProcessor::new().process(0.3, 0.01, &slow).envelope;
        assert!(a > b);
    }

    #[test]
    fn mouth_speed_changes_response() {
        let mut slow = params();
        slow.mouth_speed = 0.5;
        let mut fast = params();
        fast.mouth_speed = 2.0;
        let a = MouthProcessor::new().process(0.3, 0.01, &slow).envelope;
        let b = MouthProcessor::new().process(0.3, 0.01, &fast).envelope;
        assert!(b > a);
    }

    #[test]
    fn opening_range_is_respected() {
        let mut prm = params();
        prm.mouth_min = 2;
        prm.mouth_max = 2;
        assert_eq!(feed(&mut MouthProcessor::new(), 0.04, 0.5, &prm).mouth, 2);
        assert_eq!(feed(&mut MouthProcessor::new(), 0.5, 0.5, &prm).mouth, 2);
        for i in 0..=100 {
            let m = map_mouth(i as f32 / 100.0, 0, 1, 2);
            assert!(m <= 2);
        }
    }

    #[test]
    fn mute_closes_mouth_but_keeps_meter() {
        let mut prm = params();
        prm.muted = true;
        let o = feed(&mut MouthProcessor::new(), 0.3, 0.5, &prm);
        assert_eq!(o.mouth, 0);
        assert!(o.level > 0.5);
    }

    #[test]
    fn shared_state_round_trips_and_silences() {
        let s = AudioShared::new(params());
        assert_eq!(s.params(), params());
        s.publish(
            AudioOutput {
                level: 0.5,
                envelope: 0.4,
                mouth: 2,
            },
            0.7,
            None,
        );
        assert_eq!(s.output().mouth, 2);
        s.silence();
        assert_eq!(s.output(), AudioOutput::default());
    }

    #[test]
    fn retry_backoff_is_bounded() {
        assert_eq!(retry_delay_ms(0), 500);
        assert_eq!(retry_delay_ms(1), 1000);
        assert_eq!(retry_delay_ms(100), 10_000);
    }
}
