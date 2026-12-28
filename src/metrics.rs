//! Lightweight process resource metrics.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Metrics {
    pub cpu_percent: f32,
    pub ram_mb: f32,
    pub fps: f32,
    pub tick_rate: f32,
    pub frame_ms: f32,
    pub target_fps: u32,
}

pub struct MetricsSampler {
    last_sample: Instant,
    last_cpu: Option<u64>,
    cores: f32,
    frames: u32,
    ticks: u32,
    frame_total: Duration,
    current: Metrics,
}

impl Default for MetricsSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl MetricsSampler {
    pub fn new() -> Self {
        Self {
            last_sample: Instant::now(),
            last_cpu: process_cpu_time(),
            cores: std::thread::available_parallelism()
                .map(|n| n.get() as f32)
                .unwrap_or(1.0),
            frames: 0,
            ticks: 0,
            frame_total: Duration::ZERO,
            current: Metrics::default(),
        }
    }

    pub fn record_tick(&mut self, target_fps: u32) {
        self.ticks += 1;
        self.current.target_fps = target_fps;
    }

    pub fn record_frame(&mut self, spent: Duration) {
        self.frames += 1;
        self.frame_total += spent;
    }

    /// Recompute averages about once per second.
    pub fn sample(&mut self) -> Metrics {
        let elapsed = self.last_sample.elapsed();
        if elapsed < Duration::from_secs(1) {
            return self.current;
        }
        let secs = elapsed.as_secs_f32();
        let cpu = process_cpu_time();
        if let (Some(a), Some(b)) = (self.last_cpu, cpu) {
            // FILETIME units are 100 ns.
            let used = b.saturating_sub(a) as f32 / 10_000_000.0;
            self.current.cpu_percent = (used / secs / self.cores * 100.0).clamp(0.0, 100.0);
        }
        self.last_cpu = cpu;
        self.current.ram_mb = process_memory()
            .map(|b| b as f32 / (1024.0 * 1024.0))
            .unwrap_or(0.0);
        self.current.fps = self.frames as f32 / secs;
        self.current.tick_rate = self.ticks as f32 / secs;
        if self.frames > 0 {
            self.current.frame_ms = self.frame_total.as_secs_f32() * 1000.0 / self.frames as f32;
        }
        self.frames = 0;
        self.ticks = 0;
        self.frame_total = Duration::ZERO;
        self.last_sample = Instant::now();
        self.current
    }
}

#[cfg(windows)]
fn process_cpu_time() -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let z = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    let v = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    (ok != 0).then(|| v(k) + v(u))
}

#[cfg(windows)]
fn process_memory() -> Option<usize> {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        (K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0)
            .then_some(pmc.WorkingSetSize)
    }
}

#[cfg(not(windows))]
fn process_cpu_time() -> Option<u64> {
    None
}

#[cfg(not(windows))]
fn process_memory() -> Option<usize> {
    None
}
