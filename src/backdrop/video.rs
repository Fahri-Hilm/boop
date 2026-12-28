//! Looping, muted video playback decoded by Windows Media Foundation on a worker thread.
//!
//! Media Foundation is loaded dynamically so the app still runs on Windows
//! editions that ship without it.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Com::COINIT_MULTITHREADED;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

use super::com::{check, com_call, guid, wide, Com, ComInit, PropVariant, Raw};
use super::pixel::lerp_px;

const MF_VERSION: u32 = 0x0002_0070;
const MFSTARTUP_LITE: u32 = 1;

const ALL_STREAMS: u32 = 0xFFFF_FFFE;
const FIRST_VIDEO_STREAM: u32 = 0xFFFF_FFFC;

const FLAG_ERROR: u32 = 0x1;
const FLAG_END_OF_STREAM: u32 = 0x2;
const FLAG_CURRENT_TYPE_CHANGED: u32 = 0x20;

const MF_MT_MAJOR_TYPE: GUID = guid(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
const MF_MT_SUBTYPE: GUID = guid(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
const MF_MT_FRAME_SIZE: GUID = guid(0x1652c33d_d6b2_4012_b834_72030849a37d);
const MF_MT_FRAME_RATE: GUID = guid(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
const MF_MT_DEFAULT_STRIDE: GUID = guid(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
const MF_MT_MINIMUM_DISPLAY_APERTURE: GUID = guid(0xd7388766_18fe_48c6_a177_ee894867c8c4);
const MF_MT_VIDEO_ROTATION: GUID = guid(0xc380465d_2271_428c_9b83_ecea3b4a85c1);
const MF_MEDIA_TYPE_VIDEO: GUID = guid(0x73646976_0000_0010_8000_00aa00389b71);
const MF_VIDEO_FORMAT_RGB32: GUID = guid(0x00000016_0000_0010_8000_00aa00389b71);
const MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING: GUID = guid(0xfb394f3d_ccf1_42ee_bbb3_f9b845d5681d);
const MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING: GUID = guid(0x0f81da2c_b537_4672_a8b2_a681b17307a3);
const MF_VIDEO_FORMAT_NV12: GUID = guid(0x3231564e_0000_0010_8000_00aa00389b71);
const MF_MT_YUV_MATRIX: GUID = guid(0x3e23d450_2c75_4d25_a00e_b91670d12327);
const MF_MT_VIDEO_NOMINAL_RANGE: GUID = guid(0xc21b8ee5_b956_4071_8daf_325edf5cab11);
const CODECAPI_AV_DEC_NUM_WORKER_THREADS: GUID = guid(0x9561c3e8_ea9e_4435_9b1e_a93e691894d8);
const IID_IMF_SOURCE_READER_EX: GUID = guid(0x7b981cf0_560e_4116_9875_b099895f23d7);
const IID_ICODEC_API: GUID = guid(0x901db4c7_31ce_41a2_85dc_8fa0bf41b8da);
const IID_IMF_2D_BUFFER2: GUID = guid(0x33ae5ea6_4316_436f_8ddd_d73d22f829ec);
const IID_IMF_2D_BUFFER: GUID = guid(0x7dc9d5f9_9ed9_44ec_9bbf_0600bb589fbb);
const GUID_NULL: GUID = guid(0);

/// Minimum spacing between published frames (~30 fps).
const MIN_FRAME_GAP: i64 = 10_000_000 / 30 - 20_000;
const OPEN_TIMEOUT: Duration = Duration::from_millis(2500);

// IMFAttributes vtable indices.
const ATTR_GET_U32: usize = 7;
const ATTR_GET_U64: usize = 8;
const ATTR_GET_GUID: usize = 10;
const ATTR_GET_BLOB: usize = 15;
const ATTR_SET_U32: usize = 21;
const ATTR_SET_U64: usize = 22;
const ATTR_SET_GUID: usize = 24;

// IMFSourceReader vtable indices.
const READER_SET_SELECTION: usize = 4;
const READER_GET_NATIVE_TYPE: usize = 5;
const READER_GET_CURRENT_TYPE: usize = 6;
const READER_SET_CURRENT_TYPE: usize = 7;
const READER_SET_POSITION: usize = 8;
const READER_READ_SAMPLE: usize = 9;

// IMFSample vtable indices (after the 33 IMFAttributes entries).
const SAMPLE_GET_DURATION: usize = 37;
const SAMPLE_CONTIGUOUS: usize = 41;

struct MfApi {
    startup: unsafe extern "system" fn(u32, u32) -> HRESULT,
    shutdown: unsafe extern "system" fn() -> HRESULT,
    create_attributes: unsafe extern "system" fn(*mut Raw, u32) -> HRESULT,
    create_media_type: unsafe extern "system" fn(*mut Raw) -> HRESULT,
    create_reader: unsafe extern "system" fn(*const u16, Raw, *mut Raw) -> HRESULT,
}

fn mf_api() -> Option<&'static MfApi> {
    static API: OnceLock<Option<MfApi>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let load = |name: &str| -> Option<HMODULE> {
            let w = wide(name);
            let h = LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            (!h.is_null()).then_some(h)
        };
        let plat = load("mfplat.dll")?;
        let rw = load("mfreadwrite.dll")?;
        Some(MfApi {
            startup: symbol(plat, c"MFStartup")?,
            shutdown: symbol(plat, c"MFShutdown")?,
            create_attributes: symbol(plat, c"MFCreateAttributes")?,
            create_media_type: symbol(plat, c"MFCreateMediaType")?,
            create_reader: symbol(rw, c"MFCreateSourceReaderFromURL")?,
        })
    })
    .as_ref()
}

/// Resolve an exported function as the function pointer type `F`.
unsafe fn symbol<F: Copy>(module: HMODULE, name: &std::ffi::CStr) -> Option<F> {
    debug_assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<usize>());
    let p = GetProcAddress(module, name.as_ptr() as *const u8)?;
    Some(std::mem::transmute_copy::<_, F>(&p))
}

struct MfSession(&'static MfApi);

impl MfSession {
    fn start() -> Result<MfSession, String> {
        let api = mf_api().ok_or("Windows Media Foundation is not available")?;
        check(unsafe { (api.startup)(MF_VERSION, MFSTARTUP_LITE) }, "MFStartup")?;
        Ok(MfSession(api))
    }
}

impl Drop for MfSession {
    fn drop(&mut self) {
        unsafe { (self.0.shutdown)() };
    }
}

#[derive(Default)]
struct State {
    latest: Vec<u32>,
    fresh: bool,
    started: bool,
    error: Option<String>,
}

struct Shared {
    stop: AtomicBool,
    paused: AtomicBool,
    state: Mutex<State>,
    cv: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    /// Sleep until `deadline`, waking early on stop or pause.
    fn wait_until(&self, deadline: Instant) {
        let mut g = self.lock();
        loop {
            if self.stopped() || self.is_paused() {
                return;
            }
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            g = self
                .cv
                .wait_timeout(g, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn wait_while_paused(&self) {
        let mut g = self.lock();
        while self.is_paused() && !self.stopped() {
            g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn publish(&self, frame: &mut Vec<u32>) {
        let mut g = self.lock();
        std::mem::swap(&mut g.latest, frame);
        g.fresh = true;
        if !g.started {
            g.started = true;
            self.cv.notify_all();
        }
    }

    fn fail(&self, err: String) {
        let mut g = self.lock();
        g.error = Some(err);
        g.started = true;
        self.cv.notify_all();
    }
}

pub enum Poll {
    Idle,
    Frame,
    Failed(String),
}

pub struct Video {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    pub frame: Vec<u32>,
}

impl Video {
    pub fn open(path: &str, size: u32, paused: bool) -> Result<Video, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("cannot open video: {e}"))?;
        if !meta.is_file() {
            return Err("video path is not a file".into());
        }
        if meta.len() == 0 {
            return Err("video file is empty".into());
        }
        if mf_api().is_none() {
            return Err("Windows Media Foundation is not available".into());
        }
        let abs = std::path::absolute(path).map_err(|e| format!("invalid video path: {e}"))?;
        let abs = abs.to_string_lossy().into_owned();

        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(paused),
            state: Mutex::new(State::default()),
            cv: Condvar::new(),
        });
        let worker = shared.clone();
        let thread = std::thread::Builder::new()
            .name("boop-backdrop-video".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&worker, &abs, size)));
                match result {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => worker.fail(e),
                    Err(_) => worker.fail("video decoder crashed".into()),
                }
            })
            .map_err(|e| format!("cannot start video thread: {e}"))?;

        let mut video = Video {
            shared,
            thread: Some(thread),
            frame: Vec::new(),
        };

        // Wait briefly for the first frame so load errors surface immediately.
        {
            let deadline = Instant::now() + OPEN_TIMEOUT;
            let mut g = video.shared.lock();
            while !g.started {
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                g = video
                    .shared
                    .cv
                    .wait_timeout(g, deadline - now)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        }
        if let Poll::Failed(e) = video.poll() {
            return Err(e);
        }
        Ok(video)
    }

    pub fn poll(&mut self) -> Poll {
        let mut g = self.shared.lock();
        if let Some(e) = g.error.take() {
            return Poll::Failed(e);
        }
        if g.fresh && !(self.shared.is_paused() && !self.frame.is_empty()) {
            g.fresh = false;
            std::mem::swap(&mut g.latest, &mut self.frame);
            return Poll::Frame;
        }
        Poll::Idle
    }

    pub fn set_paused(&self, paused: bool) {
        let _g = self.shared.lock();
        self.shared.paused.store(paused, Ordering::Release);
        self.shared.cv.notify_all();
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        {
            let _g = self.shared.lock();
            self.shared.stop.store(true, Ordering::Release);
            self.shared.cv.notify_all();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(shared: &Shared, path: &str, size: u32) -> Result<(), String> {
    let _com = ComInit::new(COINIT_MULTITHREADED as u32)?;
    let session = MfSession::start()?;
    let mut dec = Decoder::open(session.0, path, size)?;

    let n = size as usize;
    let mut scratch = vec![0u32; n * n];
    let mut anchor: Option<(Instant, i64)> = None;
    let mut last_published: Option<i64> = None;
    let mut last_ts: Option<i64> = None;
    let mut frames_in_pass = 0u32;
    let mut empty_reads = 0u32;
    let mut first = true;

    loop {
        if shared.stopped() {
            return Ok(());
        }
        if !first && shared.is_paused() {
            shared.wait_while_paused();
            anchor = None;
            continue;
        }

        let read = dec.read();
        if first && dec.mode != Mode::Basic && !matches!(read, Ok((f, _, _)) if f & FLAG_ERROR == 0) {
            drop(read);
            dec = dec.fallback(session.0, path, size)?;
            continue;
        }
        let (flags, ts, sample) = read?;
        if flags & FLAG_ERROR != 0 {
            return Err("video decoding failed".into());
        }
        if flags & FLAG_CURRENT_TYPE_CHANGED != 0 {
            if let Err(e) = dec.refresh_format() {
                if first && dec.mode != Mode::Basic {
                    drop(sample);
                    dec = dec.fallback(session.0, path, size)?;
                    continue;
                }
                return Err(e);
            }
        }
        if flags & FLAG_END_OF_STREAM != 0 {
            if frames_in_pass == 0 {
                if first && dec.mode != Mode::Basic {
                    drop(sample);
                    dec = dec.fallback(session.0, path, size)?;
                    empty_reads = 0;
                    continue;
                }
                return Err("video contains no decodable frames".into());
            }
            // Hold the last frame for its duration before looping.
            if let (Some((wall, base)), Some(prev)) = (anchor, last_ts) {
                let end = wall + hns(prev.saturating_sub(base).saturating_add(dec.frame_duration));
                shared.wait_until(end.min(Instant::now() + Duration::from_millis(500)));
            }
            dec.rewind()?;
            frames_in_pass = 0;
            anchor = None;
            last_published = None;
            last_ts = None;
            continue;
        }
        let Some(sample) = sample else {
            empty_reads += 1;
            if empty_reads > 1000 {
                if first && dec.mode != Mode::Basic {
                    dec = dec.fallback(session.0, path, size)?;
                    empty_reads = 0;
                    continue;
                }
                return Err("video decoder produced no frames".into());
            }
            continue;
        };
        empty_reads = 0;
        frames_in_pass += 1;

        // Fall back to a synthetic timeline if timestamps are missing or stall.
        let ts = match last_ts {
            Some(prev) if ts <= prev => prev.saturating_add(dec.frame_duration),
            _ => ts,
        };
        last_ts = Some(ts);

        let now = Instant::now();
        let (wall, base) = *anchor.get_or_insert((now, ts));
        let due = wall + hns(ts.saturating_sub(base));
        if due > now + Duration::from_secs(1) || now > due + Duration::from_millis(250) {
            anchor = Some((now, ts));
        } else if due > now {
            shared.wait_until(due);
            if shared.stopped() {
                return Ok(());
            }
        }

        if last_published.is_some_and(|p| ts.saturating_sub(p) < MIN_FRAME_GAP) {
            continue;
        }
        // Don't convert frames the UI has no time to show.
        if !first && shared.lock().fresh && last_published.is_some_and(|p| ts.saturating_sub(p) < 1_200_000) {
            continue;
        }
        scratch.resize(n * n, 0);
        if let Err(e) = dec.convert(&sample, &mut scratch) {
            if first && dec.mode != Mode::Basic {
                drop(sample);
                dec = dec.fallback(session.0, path, size)?;
                anchor = None;
                last_ts = None;
                frames_in_pass = 0;
                continue;
            }
            return Err(e);
        }
        shared.publish(&mut scratch);
        last_published = Some(ts);
        first = false;
    }
}

fn hns(v: i64) -> Duration {
    Duration::from_nanos(v.clamp(0, 36_000_000_000) as u64 * 100)
}

unsafe fn get_u32(a: &Com, key: &GUID) -> Option<u32> {
    let mut v = 0u32;
    (com_call!(a, ATTR_GET_U32, fn(*const GUID, *mut u32), key, &mut v) >= 0).then_some(v)
}

unsafe fn get_u64(a: &Com, key: &GUID) -> Option<u64> {
    let mut v = 0u64;
    (com_call!(a, ATTR_GET_U64, fn(*const GUID, *mut u64), key, &mut v) >= 0).then_some(v)
}

unsafe fn get_guid(a: &Com, key: &GUID) -> Option<GUID> {
    let mut v = GUID_NULL;
    (com_call!(a, ATTR_GET_GUID, fn(*const GUID, *mut GUID), key, &mut v) >= 0).then_some(v)
}

fn same_guid(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

#[repr(C)]
#[derive(Default)]
struct VideoArea {
    off_x_frac: u16,
    off_x: i16,
    off_y_frac: u16,
    off_y: i16,
    cx: i32,
    cy: i32,
}

/// Cap the software decoder's worker threads; this cuts its memory use sharply.
unsafe fn limit_decoder_threads(reader: &Com, threads: u64) {
    let Some(ex) = reader.query(&IID_IMF_SOURCE_READER_EX) else {
        return;
    };
    let mut category = GUID_NULL;
    let Ok(mft) = Com::create("decoder", |o| {
        com_call!(
            &ex,
            16,
            fn(u32, u32, *mut GUID, *mut Raw),
            FIRST_VIDEO_STREAM,
            0,
            &mut category,
            o
        )
    }) else {
        return;
    };
    if let Some(codec) = mft.query(&IID_ICODEC_API) {
        let mut v = PropVariant::zeroed();
        v.vt = 3; // VT_I4
        v.value = threads;
        com_call!(
            &codec,
            9,
            fn(*const GUID, *const PropVariant),
            &CODECAPI_AV_DEC_NUM_WORKER_THREADS,
            &v
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Software decoding to NV12, converted and scaled by us.
    Nv12,
    Advanced,
    Basic,
}

impl Mode {
    fn next(self) -> Option<Mode> {
        match self {
            Mode::Nv12 => Some(Mode::Advanced),
            Mode::Advanced => Some(Mode::Basic),
            Mode::Basic => None,
        }
    }
}

/// Fixed-point (8.8) YUV to RGB coefficients.
#[derive(Clone, Copy, Default)]
struct YuvCoeffs {
    y_off: i32,
    y_mul: i32,
    rv: i32,
    gu: i32,
    gv: i32,
    bu: i32,
}

impl YuvCoeffs {
    fn new(bt709: bool, full: bool) -> Self {
        let (kr, kb) = if bt709 { (0.2126, 0.0722) } else { (0.299, 0.114) };
        let kg = 1.0 - kr - kb;
        let (ys, cs, y_off) = if full {
            (1.0, 1.0, 0)
        } else {
            (255.0 / 219.0, 255.0 / 224.0, 16)
        };
        let f = |v: f64| (v * 256.0).round() as i32;
        YuvCoeffs {
            y_off,
            y_mul: f(ys),
            rv: f(2.0 * (1.0 - kr) * cs),
            gu: f(2.0 * kb * (1.0 - kb) / kg * cs),
            gv: f(2.0 * kr * (1.0 - kr) / kg * cs),
            bu: f(2.0 * (1.0 - kb) * cs),
        }
    }

    #[inline]
    fn rgb(&self, y: i32, u: i32, v: i32) -> u32 {
        let c = (y - self.y_off) * self.y_mul + 128;
        let (d, e) = (u - 128, v - 128);
        let r = ((c + self.rv * e) >> 8).clamp(0, 255) as u32;
        let g = ((c - self.gu * d - self.gv * e) >> 8).clamp(0, 255) as u32;
        let b = ((c + self.bu * d) >> 8).clamp(0, 255) as u32;
        0xFF00_0000 | (r << 16) | (g << 8) | b
    }
}

struct Decoder {
    reader: Com,
    mode: Mode,
    nv12: bool,
    yuv: YuvCoeffs,
    size: usize,
    rotation: u32,
    width: usize,
    height: usize,
    stride: isize,
    frame_duration: i64,
    /// Bilinear taps (index0, index1, weight) along each source axis.
    xs: Vec<(u32, u32, u32)>,
    ys: Vec<(u32, u32, u32)>,
}

impl Decoder {
    fn open(api: &MfApi, path: &str, size: u32) -> Result<Decoder, String> {
        Decoder::open_from(api, path, size, Mode::Nv12)
    }

    fn open_from(api: &MfApi, path: &str, size: u32, start: Mode) -> Result<Decoder, String> {
        let wpath = wide(path);
        let mut last_err = String::from("cannot open video");
        let mut mode = Some(start);
        while let Some(m) = mode {
            match unsafe { Decoder::try_open(api, &wpath, size, m) } {
                Ok(d) => return Ok(d),
                Err(e) => last_err = e,
            }
            mode = m.next();
        }
        Err(last_err)
    }

    /// Reopen with the next, more conservative decoding mode.
    fn fallback(self, api: &MfApi, path: &str, size: u32) -> Result<Decoder, String> {
        let next = self.mode.next().ok_or("video decoding failed")?;
        drop(self);
        Decoder::open_from(api, path, size, next)
    }

    unsafe fn try_open(api: &MfApi, path: &[u16], size: u32, mode: Mode) -> Result<Decoder, String> {
        let advanced = mode == Mode::Advanced;
        let nv12 = mode == Mode::Nv12;
        let attrs = Com::create("MFCreateAttributes", |out| (api.create_attributes)(out, 1))?;
        if !nv12 {
            let key = if advanced {
                &MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING
            } else {
                &MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING
            };
            check(
                com_call!(&attrs, ATTR_SET_U32, fn(*const GUID, u32), key, 1),
                "set video processing",
            )?;
        }
        let subtype = if nv12 {
            &MF_VIDEO_FORMAT_NV12
        } else {
            &MF_VIDEO_FORMAT_RGB32
        };

        let reader = Com::create("open video", |out| (api.create_reader)(path.as_ptr(), attrs.raw(), out))?;
        check(
            com_call!(&reader, READER_SET_SELECTION, fn(u32, i32), ALL_STREAMS, 0),
            "deselect streams",
        )?;
        check(
            com_call!(&reader, READER_SET_SELECTION, fn(u32, i32), FIRST_VIDEO_STREAM, 1),
            "select video stream",
        )?;

        let native = Com::create("video format", |out| {
            com_call!(
                &reader,
                READER_GET_NATIVE_TYPE,
                fn(u32, u32, *mut Raw),
                FIRST_VIDEO_STREAM,
                0,
                out
            )
        })?;
        let rotation = get_u32(&native, &MF_MT_VIDEO_ROTATION).unwrap_or(0) % 360;
        let native_size = get_u64(&native, &MF_MT_FRAME_SIZE).map(|v| ((v >> 32) as u32, v as u32));

        let make_type = |dims: Option<(u32, u32)>| -> Result<Com, String> {
            let t = Com::create("MFCreateMediaType", |out| (api.create_media_type)(out))?;
            check(
                com_call!(
                    &t,
                    ATTR_SET_GUID,
                    fn(*const GUID, *const GUID),
                    &MF_MT_MAJOR_TYPE,
                    &MF_MEDIA_TYPE_VIDEO
                ),
                "set major type",
            )?;
            check(
                com_call!(&t, ATTR_SET_GUID, fn(*const GUID, *const GUID), &MF_MT_SUBTYPE, subtype),
                "set subtype",
            )?;
            if let Some((w, h)) = dims {
                let packed = ((w as u64) << 32) | h as u64;
                check(
                    com_call!(&t, ATTR_SET_U64, fn(*const GUID, u64), &MF_MT_FRAME_SIZE, packed),
                    "set frame size",
                )?;
            }
            Ok(t)
        };
        let set_type = |t: &Com| {
            com_call!(
                &reader,
                READER_SET_CURRENT_TYPE,
                fn(u32, *const u32, Raw),
                FIRST_VIDEO_STREAM,
                null(),
                t.raw()
            )
        };

        // Ask the advanced video processor to downscale for us when worthwhile.
        let mut configured = false;
        if advanced {
            if let Some((w, h)) = native_size {
                // The advanced processor applies the rotation metadata itself.
                let (w, h) = if rotation == 90 || rotation == 270 {
                    (h, w)
                } else {
                    (w, h)
                };
                let short = w.min(h);
                if short > size + size / 4 && w > 0 && h > 0 {
                    let k = size as f64 / short as f64;
                    let tw = (((w as f64 * k).round() as u32) & !1).max(2);
                    let th = (((h as f64 * k).round() as u32) & !1).max(2);
                    let t = make_type(Some((tw, th)))?;
                    configured = set_type(&t) >= 0;
                }
            }
        }
        if !configured {
            let t = make_type(None)?;
            check(set_type(&t), "configure video output")?;
        }

        let mut d = Decoder {
            reader,
            mode,
            nv12,
            yuv: YuvCoeffs::default(),
            size: size as usize,
            rotation: if advanced { 0 } else { rotation },
            width: 0,
            height: 0,
            stride: 0,
            frame_duration: 333_333,
            xs: Vec::new(),
            ys: Vec::new(),
        };
        d.refresh_format()?;
        let threads = if d.width * d.height > 1920 * 1088 { 2 } else { 1 };
        limit_decoder_threads(&d.reader, threads);
        Ok(d)
    }

    fn refresh_format(&mut self) -> Result<(), String> {
        unsafe {
            let t = Com::create("current video format", |out| {
                com_call!(
                    &self.reader,
                    READER_GET_CURRENT_TYPE,
                    fn(u32, *mut Raw),
                    FIRST_VIDEO_STREAM,
                    out
                )
            })?;
            let want = if self.nv12 {
                &MF_VIDEO_FORMAT_NV12
            } else {
                &MF_VIDEO_FORMAT_RGB32
            };
            match get_guid(&t, &MF_MT_SUBTYPE) {
                Some(g) if same_guid(&g, want) => {}
                _ => return Err("video decoder did not provide a usable output format".into()),
            }
            let packed = get_u64(&t, &MF_MT_FRAME_SIZE).ok_or("video has no frame size")?;
            let (w, h) = ((packed >> 32) as usize, (packed & 0xFFFF_FFFF) as usize);
            if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
                return Err(format!("unsupported video size {w}x{h}"));
            }
            self.width = w;
            self.height = h;
            if self.nv12 {
                if w < 2 || h < 2 {
                    return Err("video is too small".into());
                }
                self.stride = get_u32(&t, &MF_MT_DEFAULT_STRIDE).map_or(w as isize, |s| s as i32 as isize);
                let bt709 = match get_u32(&t, &MF_MT_YUV_MATRIX) {
                    Some(1) => true,
                    Some(2) => false,
                    _ => h >= 720,
                };
                let full = get_u32(&t, &MF_MT_VIDEO_NOMINAL_RANGE) == Some(1);
                self.yuv = YuvCoeffs::new(bt709, full);
            } else {
                // RGB output defaults to bottom-up when no stride is given.
                self.stride = get_u32(&t, &MF_MT_DEFAULT_STRIDE).map_or(-(w as isize * 4), |s| s as i32 as isize);
            }
            if let Some(rate) = get_u64(&t, &MF_MT_FRAME_RATE) {
                let (num, den) = ((rate >> 32) as i64, (rate & 0xFFFF_FFFF) as i64);
                if num > 0 && den > 0 {
                    self.frame_duration = (10_000_000 * den / num).clamp(10_000, 10_000_000);
                }
            }

            let (mut ax, mut ay, mut aw, mut ah) = (0usize, 0usize, w, h);
            let mut area = VideoArea::default();
            let mut got = 0u32;
            let hr = com_call!(
                &t,
                ATTR_GET_BLOB,
                fn(*const GUID, *mut u8, u32, *mut u32),
                &MF_MT_MINIMUM_DISPLAY_APERTURE,
                &mut area as *mut VideoArea as *mut u8,
                std::mem::size_of::<VideoArea>() as u32,
                &mut got
            );
            if hr >= 0 && got as usize == std::mem::size_of::<VideoArea>() {
                let (x, y) = (area.off_x.max(0) as usize, area.off_y.max(0) as usize);
                let (cw, ch) = (area.cx.max(0) as usize, area.cy.max(0) as usize);
                if cw > 0 && ch > 0 && x + cw <= w && y + ch <= h {
                    (ax, ay, aw, ah) = (x, y, cw, ch);
                }
            }
            self.build_map(ax, ay, aw, ah);
        }
        Ok(())
    }

    /// Precompute bilinear taps mapping each output axis onto the cropped source.
    fn build_map(&mut self, ax: usize, ay: usize, aw: usize, ah: usize) {
        let n = self.size;
        let side = aw.min(ah);
        let k = side as f32 / n as f32;
        let nv12 = self.nv12;
        let axis = |origin: usize, len: usize| -> Vec<(u32, u32, u32)> {
            let start = (origin + (len - side) / 2) as f32;
            let max = (origin + len - 1) as f32;
            (0..n)
                .map(|i| {
                    if nv12 {
                        // Two taps spread over the pixel footprint, averaged.
                        let c = start + (i as f32 + 0.5) * k;
                        let o = (k * 0.25).max(0.0);
                        let a = (c - o).clamp(origin as f32, max) as u32;
                        let b = (c + o).clamp(origin as f32, max) as u32;
                        return (a, b, 0);
                    }
                    let s = (start + (i as f32 + 0.5) * k - 0.5).clamp(origin as f32, max);
                    let i0 = s as u32;
                    let i1 = (i0 + 1).min(max as u32);
                    (i0, i1, ((s - i0 as f32) * 256.0) as u32)
                })
                .collect()
        };
        self.xs = axis(ax, aw);
        self.ys = axis(ay, ah);
    }

    fn read(&mut self) -> Result<(u32, i64, Option<Com>), String> {
        unsafe {
            let mut index = 0u32;
            let mut flags = 0u32;
            let mut ts = 0i64;
            let mut raw: Raw = null_mut();
            let hr = com_call!(
                &self.reader,
                READER_READ_SAMPLE,
                fn(u32, u32, *mut u32, *mut u32, *mut i64, *mut Raw),
                FIRST_VIDEO_STREAM,
                0,
                &mut index,
                &mut flags,
                &mut ts,
                &mut raw
            );
            let sample = if raw.is_null() {
                None
            } else {
                Some(Com::from_raw(raw, "sample")?)
            };
            check(hr, "read video frame")?;
            if let Some(s) = &sample {
                let mut d = 0i64;
                if com_call!(s, SAMPLE_GET_DURATION, fn(*mut i64), &mut d) >= 0 && d > 0 && d < 10_000_000 {
                    self.frame_duration = d;
                }
            }
            Ok((flags, ts, sample))
        }
    }

    fn rewind(&mut self) -> Result<(), String> {
        let pos = PropVariant::i64(0);
        unsafe {
            check(
                com_call!(
                    &self.reader,
                    READER_SET_POSITION,
                    fn(*const GUID, *const PropVariant),
                    &GUID_NULL,
                    &pos
                ),
                "rewind video",
            )
        }
    }

    fn convert(&self, sample: &Com, out: &mut [u32]) -> Result<(), String> {
        unsafe {
            let buf = Com::create("video buffer", |o| {
                com_call!(sample, SAMPLE_CONTIGUOUS, fn(*mut Raw), o)
            })?;

            if let Some(b2) = buf.query(&IID_IMF_2D_BUFFER2) {
                let (mut scan0, mut pitch, mut start, mut len) = (null_mut::<u8>(), 0i32, null_mut::<u8>(), 0u32);
                let hr = com_call!(
                    &b2,
                    10,
                    fn(i32, *mut *mut u8, *mut i32, *mut *mut u8, *mut u32),
                    1,
                    &mut scan0,
                    &mut pitch,
                    &mut start,
                    &mut len
                );
                if hr >= 0 {
                    let ok = self.in_bounds(scan0, pitch as isize, start, len as usize);
                    if ok {
                        self.blit(scan0, pitch as isize, out);
                    }
                    com_call!(&b2, 4, fn());
                    return if ok {
                        Ok(())
                    } else {
                        Err("video frame buffer is too small".into())
                    };
                }
            }

            if let Some(b1) = buf.query(&IID_IMF_2D_BUFFER) {
                let (mut scan0, mut pitch) = (null_mut::<u8>(), 0i32);
                if com_call!(&b1, 3, fn(*mut *mut u8, *mut i32), &mut scan0, &mut pitch) >= 0 {
                    let ok = !scan0.is_null()
                        && (pitch.unsigned_abs() as usize) >= self.row_bytes()
                        && (!self.nv12 || pitch > 0);
                    if ok {
                        self.blit(scan0, pitch as isize, out);
                    }
                    com_call!(&b1, 4, fn());
                    return if ok {
                        Ok(())
                    } else {
                        Err("invalid video frame buffer".into())
                    };
                }
            }

            let (mut ptr, mut max_len, mut len) = (null_mut::<u8>(), 0u32, 0u32);
            check(
                com_call!(
                    &buf,
                    3,
                    fn(*mut *mut u8, *mut u32, *mut u32),
                    &mut ptr,
                    &mut max_len,
                    &mut len
                ),
                "lock video buffer",
            )?;
            let pitch = self.stride;
            let scan0 = if pitch < 0 && !ptr.is_null() {
                ptr.wrapping_offset(-pitch * (self.height as isize - 1))
            } else {
                ptr
            };
            let ok = self.in_bounds(scan0, pitch, ptr, len as usize);
            if ok {
                self.blit(scan0, pitch, out);
            }
            com_call!(&buf, 4, fn());
            if ok {
                Ok(())
            } else {
                Err("video frame buffer is too small".into())
            }
        }
    }

    fn row_bytes(&self) -> usize {
        if self.nv12 {
            (self.width + 1) & !1
        } else {
            self.width * 4
        }
    }

    fn in_bounds(&self, scan0: *const u8, pitch: isize, start: *const u8, len: usize) -> bool {
        let row = self.row_bytes();
        if scan0.is_null() || start.is_null() || pitch.unsigned_abs() < row {
            return false;
        }
        let lo = start as isize;
        let hi = lo + len as isize;
        let first = scan0 as isize;
        if self.nv12 {
            if pitch <= 0 {
                return false;
            }
            let rows = (self.height + self.height.div_ceil(2)) as isize;
            return first >= lo && first + pitch * (rows - 1) + row as isize <= hi;
        }
        let last = first + pitch * (self.height as isize - 1);
        let (a, b) = if first <= last { (first, last) } else { (last, first) };
        a >= lo && b + row as isize <= hi
    }

    unsafe fn blit_nv12(&self, scan0: *const u8, pitch: isize, out: &mut [u32]) {
        let uv0 = scan0.offset(pitch * self.height as isize);
        let n = self.size;
        let m = n - 1;
        let yuv = self.yuv;
        let sample = |xa: (u32, u32, u32), ya: (u32, u32, u32)| -> u32 {
            let r0 = scan0.offset(pitch * ya.0 as isize);
            let r1 = scan0.offset(pitch * ya.1 as isize);
            let (x0, x1) = (xa.0 as usize, xa.1 as usize);
            let y = (*r0.add(x0) as i32 + *r0.add(x1) as i32 + *r1.add(x0) as i32 + *r1.add(x1) as i32 + 2) >> 2;
            let cx = ((x0 + x1) / 2) & !1;
            let cy = ((ya.0 + ya.1) / 4) as isize;
            let c = uv0.offset(pitch * cy).add(cx);
            yuv.rgb(y, *c as i32, *c.add(1) as i32)
        };
        if self.rotation == 0 {
            for (row, &ya) in out.chunks_exact_mut(n).zip(&self.ys) {
                let r0 = scan0.offset(pitch * ya.0 as isize);
                let r1 = scan0.offset(pitch * ya.1 as isize);
                let uv = uv0.offset(pitch * ((ya.0 + ya.1) / 4) as isize);
                for (o, &xa) in row.iter_mut().zip(&self.xs) {
                    let (x0, x1) = (xa.0 as usize, xa.1 as usize);
                    let y =
                        (*r0.add(x0) as i32 + *r0.add(x1) as i32 + *r1.add(x0) as i32 + *r1.add(x1) as i32 + 2) >> 2;
                    let c = uv.add(((x0 + x1) / 2) & !1);
                    *o = yuv.rgb(y, *c as i32, *c.add(1) as i32);
                }
            }
            return;
        }
        for y in 0..n {
            for x in 0..n {
                let (u, v) = match self.rotation {
                    90 => (y, m - x),
                    180 => (m - x, m - y),
                    270 => (m - y, x),
                    _ => (x, y),
                };
                out[y * n + x] = sample(self.xs[u], self.ys[v]);
            }
        }
    }

    unsafe fn blit(&self, scan0: *const u8, pitch: isize, out: &mut [u32]) {
        if self.nv12 {
            return self.blit_nv12(scan0, pitch, out);
        }
        let px = |x: u32, y: u32| -> u32 {
            let row = scan0.offset(pitch * y as isize) as *const u32;
            row.add(x as usize).read_unaligned() | 0xFF00_0000
        };
        let n = self.size;
        let m = n - 1;
        if self.rotation == 0 {
            let at = |row: *const u32, x: u32| row.add(x as usize).read_unaligned() | 0xFF00_0000;
            for (dst, &(y0, y1, wy)) in out.chunks_exact_mut(n).zip(&self.ys) {
                let r0 = scan0.offset(pitch * y0 as isize) as *const u32;
                let r1 = scan0.offset(pitch * y1 as isize) as *const u32;
                for (o, &(x0, x1, wx)) in dst.iter_mut().zip(&self.xs) {
                    let top = lerp_px(at(r0, x0), at(r0, x1), wx);
                    let bottom = lerp_px(at(r1, x0), at(r1, x1), wx);
                    *o = lerp_px(top, bottom, wy);
                }
            }
            return;
        }
        for y in 0..n {
            for x in 0..n {
                let (u, v) = match self.rotation {
                    90 => (y, m - x),
                    180 => (m - x, m - y),
                    270 => (m - y, x),
                    _ => (x, y),
                };
                let (x0, x1, wx) = self.xs[u];
                let (y0, y1, wy) = self.ys[v];
                let top = lerp_px(px(x0, y0), px(x1, y0), wx);
                let bottom = lerp_px(px(x0, y1), px(x1, y1), wx);
                out[y * n + x] = lerp_px(top, bottom, wy);
            }
        }
    }
}
