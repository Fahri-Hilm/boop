//! Customizable overlay background and branded border.
//!
//! All pixels are premultiplied BGRA `u32` values: `(a << 24) | (r << 16) | (g << 8) | b`.

#[path = "backdrop/border.rs"]
mod border;
#[path = "backdrop/com.rs"]
mod com;
#[path = "backdrop/image.rs"]
mod image;
#[path = "backdrop/pixel.rs"]
mod pixel;
#[path = "backdrop/procedural.rs"]
mod procedural;
#[path = "backdrop/video.rs"]
mod video;

use border::Border;
use image::Image;
use procedural::Procedural;
use video::{Poll, Video};

const MAX_DIM: f32 = 0.8;
const MAX_SIZE: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundKind {
    #[default]
    None,
    Image,
    Video,
    Aurora,
    Embers,
    Grid,
}

impl BackgroundKind {
    pub const ALL: [BackgroundKind; 6] = [
        BackgroundKind::None,
        BackgroundKind::Image,
        BackgroundKind::Video,
        BackgroundKind::Aurora,
        BackgroundKind::Embers,
        BackgroundKind::Grid,
    ];

    pub fn is_animated(self) -> bool {
        matches!(self, Self::Video | Self::Aurora | Self::Embers | Self::Grid)
    }

    pub fn needs_file(self) -> bool {
        matches!(self, Self::Image | Self::Video)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyle {
    #[default]
    None,
    Classic,
    Glow,
}

impl BorderStyle {
    pub const ALL: [BorderStyle; 3] = [BorderStyle::None, BorderStyle::Classic, BorderStyle::Glow];
}

enum Source {
    None,
    Image(Image),
    Video(Video),
    Procedural(Box<Procedural>),
}

pub struct Backdrop {
    configured: bool,
    kind: BackgroundKind,
    path: String,
    dim: f32,
    style: BorderStyle,
    size: u32,
    source: Source,
    /// Upscaled, dimmed cache used only by procedural backgrounds.
    frame: Vec<u32>,
    border: Option<Border>,
    error: Option<String>,
    paused: bool,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self::new()
    }
}

impl Backdrop {
    pub fn new() -> Self {
        Backdrop {
            configured: false,
            kind: BackgroundKind::None,
            path: String::new(),
            dim: 0.0,
            style: BorderStyle::None,
            size: 0,
            source: Source::None,
            frame: Vec::new(),
            border: None,
            error: None,
            paused: false,
        }
    }

    /// Configure. Cheap no-op if nothing changed. Releases previous resources.
    pub fn configure(&mut self, kind: BackgroundKind, path: &str, dim: f32, border: BorderStyle, size: u32) {
        let dim = if dim.is_finite() { dim.clamp(0.0, MAX_DIM) } else { 0.0 };
        let size = size.min(MAX_SIZE);
        let path = if kind.needs_file() { path } else { "" };

        let media_changed = !self.configured || kind != self.kind || size != self.size || path != self.path;
        let border_changed = !self.configured || border != self.style || size != self.size;
        let dim_changed = dim != self.dim;
        if !media_changed && !border_changed && !dim_changed {
            return;
        }

        self.configured = true;
        self.dim = dim;
        self.size = size;

        if border_changed {
            self.style = border;
            self.border = None;
            self.border = Border::new(border, size);
        }

        if media_changed {
            // Release the previous source (and stop any video thread) first.
            self.source = Source::None;
            self.frame = Vec::new();
            self.error = None;
            self.kind = kind;
            self.path = path.to_owned();
            self.load();
        }
        if media_changed || dim_changed {
            self.refresh_frame();
        }
    }

    fn load(&mut self) {
        if self.size == 0 {
            return;
        }
        let result = match self.kind {
            BackgroundKind::None => Ok(Source::None),
            BackgroundKind::Image | BackgroundKind::Video if self.path.trim().is_empty() => {
                Err("no file selected".to_owned())
            }
            BackgroundKind::Image => Image::load(&self.path, self.size).map(Source::Image),
            BackgroundKind::Video => Video::open(&self.path, self.size, self.paused).map(Source::Video),
            kind => Ok(Procedural::new(kind, self.size).map_or(Source::None, |p| Source::Procedural(Box::new(p)))),
        };
        match result {
            Ok(source) => self.source = source,
            Err(e) => self.fail(e),
        }
    }

    fn fail(&mut self, err: String) {
        tracing::warn!(kind = ?self.kind, path = %self.path, "backdrop: {err}");
        self.source = Source::None;
        self.frame = Vec::new();
        self.error = Some(err);
    }

    fn refresh_frame(&mut self) {
        if let Source::Procedural(p) = &mut self.source {
            p.upscale(&mut self.frame, pixel::brightness(self.dim));
        }
    }

    /// Advance animation by dt seconds. Returns true if the background image changed.
    pub fn tick(&mut self, dt: f32) -> bool {
        let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
        let changed = match &mut self.source {
            Source::None => false,
            Source::Video(v) => match v.poll() {
                Poll::Idle => false,
                Poll::Frame => true,
                Poll::Failed(e) => {
                    self.fail(e);
                    return true;
                }
            },
            _ if self.paused => false,
            Source::Image(img) => img.tick(dt),
            Source::Procedural(p) => p.tick(dt),
        };
        if changed && matches!(self.source, Source::Procedural(_)) {
            self.refresh_frame();
        }
        changed
    }

    /// True while an animated background is active.
    pub fn animated(&self) -> bool {
        if self.paused {
            return false;
        }
        match &self.source {
            Source::None => false,
            Source::Image(img) => img.animated(),
            Source::Video(_) | Source::Procedural(_) => true,
        }
    }

    /// Seconds until an animated image's next frame, when that is known in advance.
    pub(crate) fn next_frame_in(&self) -> Option<f32> {
        match &self.source {
            Source::Image(img) if !self.paused && img.animated() => Some(img.remaining()),
            _ => None,
        }
    }

    /// True if a background should be painted.
    pub fn has_background(&self) -> bool {
        !self.pixels_and_gain().0.is_empty()
    }

    /// True if `paint_background` overwrites every pixel of a buffer of length `len`.
    pub(crate) fn covers(&self, len: usize) -> bool {
        let n = self.pixels();
        n != 0 && len == n && self.pixels_and_gain().0.len() == n
    }

    /// Source pixels and the brightness still to apply while painting.
    fn pixels_and_gain(&self) -> (&[u32], u32) {
        match &self.source {
            Source::None => (&[], 256),
            Source::Image(img) => (img.current(), pixel::brightness(self.dim)),
            Source::Video(v) => (&v.frame, pixel::brightness(self.dim)),
            Source::Procedural(_) => (&self.frame, 256),
        }
    }

    fn pixels(&self) -> usize {
        self.size as usize * self.size as usize
    }

    /// Paint the background into buf (size*size). If a border is active, clip the background to the rounded inner area of the border (outside stays transparent). Without a border, fill the whole square.
    pub fn paint_background(&self, buf: &mut [u32]) {
        let n = self.pixels();
        let (src, k) = self.pixels_and_gain();
        if n == 0 || src.len() != n || buf.len() < n {
            return;
        }
        let buf = &mut buf[..n];
        match &self.border {
            Some(b) => b.paint_clipped(src, buf, k),
            None => pixel::dim_copy(src, buf, k),
        }
    }

    /// Clip buf to the inner area of the active border, filling the outside with `outside`.
    pub(crate) fn clip_to_border(&self, buf: &mut [u32], outside: u32) {
        let n = self.pixels();
        if let Some(b) = &self.border {
            if buf.len() >= n {
                b.clip(&mut buf[..n], outside);
            }
        }
    }

    /// Paint the border on top of buf (premultiplied over-blend). No-op for BorderStyle::None.
    pub fn paint_border(&self, buf: &mut [u32]) {
        let n = self.pixels();
        if let Some(b) = &self.border {
            if buf.len() >= n {
                b.paint(&mut buf[..n]);
            }
        }
    }

    /// Error from loading the media, if any.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Pause/resume video decoding when the overlay is hidden.
    pub fn set_paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        if let Source::Video(v) = &self.source {
            v.set_paused(paused);
        }
    }
}

/// Open a native Windows file picker. Returns the chosen path.
#[cfg(test)]
pub fn pick_file(kind: BackgroundKind) -> Option<String> {
    pick_file_in(kind, crate::i18n::Language::English)
}

/// Open a native Windows file picker with localized text.
pub fn pick_file_in(kind: BackgroundKind, lang: crate::i18n::Language) -> Option<String> {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    let s = lang.strings();
    let (name, exts, title) = match kind {
        BackgroundKind::Image => (s.pick_images, "*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.tif;*.tiff", s.pick_image_title),
        BackgroundKind::Video => (s.pick_videos, "*.mp4;*.m4v;*.wmv;*.mov;*.avi;*.mkv;*.webm", s.pick_video_title),
        _ => return None,
    };
    let filter = format!("{name}\0{exts}\0{}\0*.*\0", s.pick_all_files);
    // `wide` appends the final terminator of the double-NUL filter list.
    let filter = com::wide(&filter);
    let title = com::wide(title);
    let mut file = vec![0u16; 32_768];

    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        let fg = GetForegroundWindow();
        if !fg.is_null() && GetWindowThreadProcessId(fg, std::ptr::null_mut()) == GetCurrentThreadId() {
            ofn.hwndOwner = fg;
        }
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    (len > 0).then(|| String::from_utf16_lossy(&file[..len]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, bytes: &[u8]) -> TempFile {
            let p = std::env::temp_dir().join(format!("boop_backdrop_{}_{name}", std::process::id()));
            std::fs::write(&p, bytes).unwrap();
            TempFile(p)
        }
        fn path(&self) -> &str {
            self.0.to_str().unwrap()
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn make_png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&f(x, y));
            }
        }
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(&data).unwrap();
        }
        out
    }

    fn rgb(p: u32) -> (i32, i32, i32) {
        (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32)
    }

    fn assert_premultiplied(buf: &[u32]) {
        for &p in buf {
            let a = (p >> 24) as i32;
            let (r, g, b) = rgb(p);
            assert!(r <= a && g <= a && b <= a, "not premultiplied: {p:08X}");
        }
    }

    #[test]
    fn kinds_report_capabilities() {
        assert_eq!(BackgroundKind::default(), BackgroundKind::None);
        assert!(!BackgroundKind::None.is_animated());
        assert!(BackgroundKind::Video.is_animated() && BackgroundKind::Video.needs_file());
        assert!(!BackgroundKind::Image.is_animated() && BackgroundKind::Image.needs_file());
        assert!(BackgroundKind::Aurora.is_animated() && !BackgroundKind::Aurora.needs_file());
        assert_eq!(BorderStyle::ALL.len(), 3);
        assert!(pick_file(BackgroundKind::Grid).is_none());
    }

    #[test]
    fn none_paints_nothing() {
        let mut b = Backdrop::new();
        b.configure(BackgroundKind::None, "", 0.0, BorderStyle::None, 32);
        assert!(!b.has_background() && !b.animated() && b.error().is_none());
        assert!(!b.tick(1.0));
        let mut buf = vec![7u32; 32 * 32];
        b.paint_background(&mut buf);
        b.paint_border(&mut buf);
        assert!(buf.iter().all(|&p| p == 7));
    }

    #[test]
    fn procedural_backgrounds_animate_at_capped_rate() {
        for kind in [BackgroundKind::Aurora, BackgroundKind::Embers, BackgroundKind::Grid] {
            let size = 96u32;
            let mut b = Backdrop::new();
            b.configure(kind, "", 0.0, BorderStyle::None, size);
            assert!(b.has_background() && b.animated(), "{kind:?}");
            let mut before = vec![0u32; (size * size) as usize];
            b.paint_background(&mut before);
            assert!(before.iter().all(|&p| p >> 24 == 255), "{kind:?}");
            let distinct: std::collections::HashSet<u32> = before.iter().copied().collect();
            assert!(distinct.len() > 32, "{kind:?} looks flat");

            assert!(!b.tick(0.01));
            assert!(!b.tick(0.01));
            assert!(b.tick(0.04));
            assert!(!b.tick(0.0));
            assert!(!b.tick(f32::NAN));

            let mut updates = 0;
            for _ in 0..120 {
                if b.tick(1.0 / 120.0) {
                    updates += 1;
                }
            }
            assert!((15..=21).contains(&updates), "{kind:?}: {updates} updates per second");

            let mut after = vec![0u32; before.len()];
            b.paint_background(&mut after);
            assert_ne!(before, after, "{kind:?} did not animate");

            b.set_paused(true);
            assert!(!b.animated());
            assert!(!b.tick(1.0));
            b.set_paused(false);
            assert!(b.animated());
        }
    }

    #[test]
    fn dim_darkens_and_reconfigure_is_stable() {
        let mut b = Backdrop::new();
        b.configure(BackgroundKind::Grid, "", 0.0, BorderStyle::None, 64);
        let mut bright = vec![0u32; 64 * 64];
        b.paint_background(&mut bright);
        b.configure(BackgroundKind::Grid, "", 0.0, BorderStyle::None, 64);
        let mut same = vec![0u32; 64 * 64];
        b.paint_background(&mut same);
        assert_eq!(bright, same);

        b.configure(BackgroundKind::Grid, "", 5.0, BorderStyle::None, 64);
        let mut dark = vec![0u32; 64 * 64];
        b.paint_background(&mut dark);
        let sum = |v: &[u32]| v.iter().map(|&p| rgb(p).0 as i64).sum::<i64>();
        let ratio = sum(&dark) as f64 / sum(&bright) as f64;
        assert!((0.15..0.25).contains(&ratio), "dim should clamp at 0.8, got {ratio}");
    }

    #[test]
    fn borders_clip_and_blend() {
        for style in [BorderStyle::Classic, BorderStyle::Glow] {
            for size in [16u32, 64, 200] {
                let n = size as usize;
                let mut b = Backdrop::new();
                b.configure(BackgroundKind::Aurora, "", 0.0, style, size);
                let mut buf = vec![0xFFFF_FFFFu32; n * n];
                b.paint_background(&mut buf);
                assert_eq!(buf[0], 0, "{style:?} {size}: corner should be transparent");
                assert_eq!(buf[n * n - 1], 0);
                assert_eq!(buf[(n / 2) * n + n / 2] >> 24, 255);
                assert_premultiplied(&buf);

                let mut frame = vec![0u32; n * n];
                b.paint_border(&mut frame);
                assert_premultiplied(&frame);
                assert_eq!(
                    frame[(n / 2) * n + n / 2],
                    0,
                    "{style:?} {size}: center must stay clear"
                );
                assert!(
                    frame.iter().any(|&p| p >> 24 > 128),
                    "{style:?} {size}: no visible frame"
                );

                let center = buf[(n / 2) * n + n / 2];
                b.paint_border(&mut buf);
                assert_eq!(buf[(n / 2) * n + n / 2], center);
                assert_premultiplied(&buf);
            }
        }
    }

    #[test]
    fn loads_and_cover_crops_png() {
        // Wide image: red side bars around a blue center square.
        let bytes = make_png(120, 40, |x, _| {
            if (40..80).contains(&x) {
                [20, 40, 200, 255]
            } else {
                [220, 10, 10, 255]
            }
        });
        let file = TempFile::new("wide.png", &bytes);
        let mut b = Backdrop::new();
        b.configure(BackgroundKind::Image, file.path(), 0.0, BorderStyle::None, 32);
        assert_eq!(b.error(), None);
        assert!(b.has_background() && !b.animated());
        let mut buf = vec![0u32; 32 * 32];
        b.paint_background(&mut buf);
        for &p in &[buf[0], buf[16 * 32 + 16], buf[32 * 32 - 1]] {
            let (r, g, bl) = rgb(p);
            assert_eq!(p >> 24, 255);
            assert!(
                (r - 20).abs() < 12 && (g - 40).abs() < 12 && (bl - 200).abs() < 12,
                "{p:08X}"
            );
        }

        b.configure(BackgroundKind::Image, file.path(), 0.5, BorderStyle::None, 32);
        b.paint_background(&mut buf);
        assert!((rgb(buf[16 * 32 + 16]).2 - 100).abs() < 8);

        let wic = image::load_wic_for_test(file.path(), 32).unwrap();
        assert!((rgb(wic[0]).2 - 200).abs() < 12);
        assert_eq!(wic[0] >> 24, 255);
    }

    #[test]
    fn png_alpha_is_premultiplied() {
        let bytes = make_png(8, 8, |_, _| [200, 100, 50, 128]);
        let file = TempFile::new("alpha.png", &bytes);
        let mut b = Backdrop::new();
        b.configure(BackgroundKind::Image, file.path(), 0.0, BorderStyle::None, 16);
        assert_eq!(b.error(), None);
        let mut buf = vec![0u32; 256];
        b.paint_background(&mut buf);
        assert_premultiplied(&buf);
        assert!((rgb(buf[0]).0 - 100).abs() < 6, "{:08X}", buf[0]);
        assert_premultiplied(&image::load_wic_for_test(file.path(), 16).unwrap());
    }

    #[test]
    fn bad_media_reports_errors() {
        let junk = TempFile::new("junk.bin", b"definitely not media");
        let empty = TempFile::new("empty.png", b"");
        for kind in [BackgroundKind::Image, BackgroundKind::Video] {
            for path in ["", "Z:\\does\\not\\exist.png", junk.path(), empty.path()] {
                let mut b = Backdrop::new();
                b.configure(kind, path, 0.0, BorderStyle::Classic, 32);
                assert!(b.error().is_some(), "{kind:?} {path}");
                assert!(!b.has_background() && !b.animated());
                b.configure(BackgroundKind::Embers, "", 0.0, BorderStyle::Classic, 32);
                assert!(b.error().is_none() && b.has_background());
            }
        }
    }

    /// Build a tiny uncompressed AVI whose top half is red and bottom half blue.
    fn make_avi(w: u32, h: u32, frames: u32) -> Vec<u8> {
        fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
            let mut v = id.to_vec();
            v.extend_from_slice(&(body.len() as u32).to_le_bytes());
            v.extend_from_slice(body);
            if body.len() % 2 == 1 {
                v.push(0);
            }
            v
        }
        fn list(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
            let mut b = kind.to_vec();
            b.extend_from_slice(body);
            chunk(b"LIST", &b)
        }
        fn u32s(vals: &[u32]) -> Vec<u8> {
            vals.iter().flat_map(|v| v.to_le_bytes()).collect()
        }
        let stride = (w * 3 + 3) & !3;
        let frame_len = stride * h;
        let avih = chunk(
            b"avih",
            &u32s(&[
                50_000,
                frame_len * 20,
                0,
                0x10,
                frames,
                0,
                1,
                frame_len,
                w,
                h,
                0,
                0,
                0,
                0,
            ]),
        );
        let mut strh = b"vidsDIB ".to_vec();
        strh.extend(u32s(&[0, 0, 0, 1, 20, 0, frames, frame_len, 0xFFFF_FFFF, 0]));
        strh.extend_from_slice(&[0, 0, 0, 0]);
        strh.extend_from_slice(&(w as u16).to_le_bytes());
        strh.extend_from_slice(&(h as u16).to_le_bytes());
        let mut strf = u32s(&[40, w, h]);
        strf.extend_from_slice(&[1, 0, 24, 0]);
        strf.extend(u32s(&[0, frame_len, 0, 0, 0, 0]));
        let mut strl = chunk(b"strh", &strh);
        strl.extend(chunk(b"strf", &strf));
        let mut hdrl = avih;
        hdrl.extend(list(b"strl", &strl));

        let mut frame = vec![0u8; frame_len as usize];
        for row in 0..h {
            // DIB rows are stored bottom-up.
            let bgr = if row < h / 2 { [255, 0, 0] } else { [0, 0, 255] };
            for x in 0..w {
                let i = (row * stride + x * 3) as usize;
                frame[i..i + 3].copy_from_slice(&bgr);
            }
        }
        let mut movi = Vec::new();
        let mut idx = Vec::new();
        for _ in 0..frames {
            idx.extend_from_slice(b"00db");
            idx.extend(u32s(&[0x10, movi.len() as u32 + 4, frame_len]));
            movi.extend(chunk(b"00db", &frame));
        }
        let mut body = b"AVI ".to_vec();
        body.extend(list(b"hdrl", &hdrl));
        body.extend(list(b"movi", &movi));
        body.extend(chunk(b"idx1", &idx));
        chunk(b"RIFF", &body)
    }

    #[test]
    fn video_decodes_loops_and_pauses() {
        let file = TempFile::new("clip.avi", &make_avi(64, 48, 6));
        let mut b = Backdrop::new();
        b.configure(BackgroundKind::Video, file.path(), 0.0, BorderStyle::None, 32);
        if b.error()
            .is_some_and(|e| e.contains("Media Foundation is not available"))
        {
            return;
        }
        assert_eq!(b.error(), None);
        let start = std::time::Instant::now();
        let mut updates = 0;
        while updates <= 8 && start.elapsed() < std::time::Duration::from_secs(5) {
            if b.tick(0.005) {
                updates += 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(b.error(), None);
        assert!(b.has_background() && b.animated());
        assert!(updates > 6, "video should keep looping, got {updates} frames");
        let mut buf = vec![0u32; 32 * 32];
        b.paint_background(&mut buf);
        let top = rgb(buf[4 * 32 + 16]);
        let bottom = rgb(buf[28 * 32 + 16]);
        assert!(top.0 > 200 && top.2 < 50, "top {top:?}");
        assert!(bottom.2 > 200 && bottom.0 < 50, "bottom {bottom:?}");

        b.set_paused(true);
        std::thread::sleep(std::time::Duration::from_millis(100));
        b.tick(0.0);
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(!b.tick(0.0));
        b.configure(BackgroundKind::None, "", 0.0, BorderStyle::None, 32);
        assert!(!b.has_background());
    }

    #[test]
    fn odd_sizes_and_short_buffers_are_safe() {
        let mut b = Backdrop::new();
        for size in [0u32, 1, 2, 7] {
            for style in BorderStyle::ALL {
                b.configure(BackgroundKind::Grid, "", f32::NAN, style, size);
                b.tick(0.1);
                let mut buf = vec![0u32; (size * size) as usize];
                b.paint_background(&mut buf);
                b.paint_border(&mut buf);
                let mut short = vec![0u32; 1];
                b.paint_background(&mut short);
                b.paint_border(&mut short);
            }
        }
    }
}
