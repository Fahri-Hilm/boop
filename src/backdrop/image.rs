//! Still and animated image loading through GDI+ with a WIC fallback (WebP and others).

use std::ptr::{null, null_mut};

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::GENERIC_READ;
use windows_sys::Win32::Graphics::GdiPlus as gp;
use windows_sys::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};

use super::com::{check, com_call, guid, wide, Com, ComInit, Raw};

const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const MAX_DIMENSION: u32 = 32_768;
const MAX_PIXELS: u64 = 120_000_000;
const MAX_ANIM_FRAMES: u32 = 120;
const MAX_ANIM_BYTES: usize = 8 * 1024 * 1024;

pub struct ImageFrame {
    pub pixels: Vec<u32>,
    pub delay: f32,
}

pub struct Image {
    pub frames: Vec<ImageFrame>,
    pub index: usize,
    elapsed: f32,
}

impl Image {
    pub fn load(path: &str, size: u32) -> Result<Image, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("cannot open image: {e}"))?;
        if !meta.is_file() {
            return Err("image path is not a file".into());
        }
        if meta.len() == 0 {
            return Err("image file is empty".into());
        }
        let wpath = wide(path);
        let mut head = [0u8; 4];
        let have_head = {
            use std::io::Read;
            std::fs::File::open(path)
                .and_then(|mut f| f.read_exact(&mut head))
                .is_ok()
        };
        let is_gif = have_head && &head[..3] == b"GIF";
        let is_jpeg = have_head && head[..2] == [0xFF, 0xD8];
        let still = |pixels| vec![ImageFrame { pixels, delay: 0.0 }];
        let frames = if is_gif {
            load_gdiplus(&wpath, size).or_else(|e| load_wic(&wpath, size).map(still).map_err(|w| format!("{e}; {w}")))
        } else {
            // WIC streams the crop and scale without materializing a full-size copy.
            load_wic(&wpath, size)
                .map(|px| {
                    still(orient(
                        px,
                        size as usize,
                        if is_jpeg { jpeg_orientation(path) } else { 1 },
                    ))
                })
                .or_else(|w| load_gdiplus(&wpath, size).map_err(|e| format!("{w}; {e}")))
        }
        .map_err(|e| format!("unsupported or corrupt image ({e})"))?;
        Ok(Image {
            frames,
            index: 0,
            elapsed: 0.0,
        })
    }

    pub fn animated(&self) -> bool {
        self.frames.len() > 1
    }

    pub fn current(&self) -> &[u32] {
        &self.frames[self.index].pixels
    }

    /// Seconds until the next animation frame is due.
    pub fn remaining(&self) -> f32 {
        (self.frames[self.index].delay - self.elapsed).max(0.0)
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.animated() {
            return false;
        }
        self.elapsed += dt.min(1.0);
        let start = self.index;
        while self.elapsed >= self.frames[self.index].delay {
            self.elapsed -= self.frames[self.index].delay;
            self.index = (self.index + 1) % self.frames.len();
        }
        self.index != start
    }
}

fn validate_dims(w: u32, h: u32) -> Result<(), String> {
    if w == 0 || h == 0 {
        return Err("image has zero size".into());
    }
    if w > MAX_DIMENSION || h > MAX_DIMENSION || (w as u64) * (h as u64) > MAX_PIXELS {
        return Err(format!("image is too large ({w}x{h})"));
    }
    Ok(())
}

/// Centered square crop (x, y, side) for cover fitting.
fn cover_crop(w: u32, h: u32) -> (u32, u32, u32) {
    let side = w.min(h);
    ((w - side) / 2, (h - side) / 2, side)
}

// ---------------------------------------------------------------- GDI+

fn gp_check(status: gp::Status, what: &str) -> Result<(), String> {
    if status == gp::Ok {
        Ok(())
    } else {
        Err(format!("{what} failed ({status})"))
    }
}

struct GdiPlus(usize);

impl GdiPlus {
    fn start() -> Result<GdiPlus, String> {
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        let mut token = 0usize;
        gp_check(
            unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) },
            "GdiplusStartup",
        )?;
        Ok(GdiPlus(token))
    }
}

impl Drop for GdiPlus {
    fn drop(&mut self) {
        unsafe { gp::GdiplusShutdown(self.0) };
    }
}

struct GpBitmap(*mut gp::GpBitmap);

impl GpBitmap {
    fn img(&self) -> *mut gp::GpImage {
        self.0 as *mut gp::GpImage
    }

    fn dims(&self) -> Result<(u32, u32), String> {
        let (mut w, mut h) = (0u32, 0u32);
        unsafe {
            gp_check(gp::GdipGetImageWidth(self.img(), &mut w), "GdipGetImageWidth")?;
            gp_check(gp::GdipGetImageHeight(self.img(), &mut h), "GdipGetImageHeight")?;
        }
        validate_dims(w, h)?;
        Ok((w, h))
    }

    /// Read a property item's raw bytes.
    fn property(&self, id: u32) -> Option<Vec<u8>> {
        unsafe {
            let mut len = 0u32;
            if gp::GdipGetPropertyItemSize(self.img(), id, &mut len) != gp::Ok {
                return None;
            }
            let len = len as usize;
            if len < std::mem::size_of::<gp::PropertyItem>() || len > 16 * 1024 * 1024 {
                return None;
            }
            let mut buf = vec![0u64; len.div_ceil(8)];
            let item = buf.as_mut_ptr() as *mut gp::PropertyItem;
            if gp::GdipGetPropertyItem(self.img(), id, len as u32, item) != gp::Ok {
                return None;
            }
            let (ptr, n) = ((*item).value as *const u8, (*item).length as usize);
            let base = buf.as_ptr() as usize;
            let start = ptr as usize;
            if ptr.is_null() || start < base || start + n > base + buf.len() * 8 {
                return None;
            }
            Some(std::slice::from_raw_parts(ptr, n).to_vec())
        }
    }
}

impl Drop for GpBitmap {
    fn drop(&mut self) {
        unsafe { gp::GdipDisposeImage(self.img()) };
    }
}

struct GpGraphics(*mut gp::GpGraphics);
impl Drop for GpGraphics {
    fn drop(&mut self) {
        unsafe { gp::GdipDeleteGraphics(self.0) };
    }
}

struct GpAttrs(*mut gp::GpImageAttributes);
impl Drop for GpAttrs {
    fn drop(&mut self) {
        unsafe { gp::GdipDisposeImageAttributes(self.0) };
    }
}

fn load_gdiplus(path: &[u16], size: u32) -> Result<Vec<ImageFrame>, String> {
    let _gdiplus = GdiPlus::start()?;
    unsafe {
        let mut raw = null_mut();
        gp_check(
            gp::GdipCreateBitmapFromFile(path.as_ptr(), &mut raw),
            "GdipCreateBitmapFromFile",
        )?;
        if raw.is_null() {
            return Err("GDI+ returned no bitmap".into());
        }
        let src = GpBitmap(raw);
        src.dims()?;

        let mut count = 0u32;
        let time_dim = gp::FrameDimensionTime;
        if gp::GdipImageGetFrameCount(src.img(), &time_dim, &mut count) != gp::Ok {
            count = 1;
        }
        let frame_bytes = size as usize * size as usize * 4;
        let animate = count > 1 && count <= MAX_ANIM_FRAMES && frame_bytes * count as usize <= MAX_ANIM_BYTES;

        if count <= 1 {
            apply_orientation(&src);
        }

        let mut attrs = null_mut();
        gp_check(gp::GdipCreateImageAttributes(&mut attrs), "GdipCreateImageAttributes")?;
        let attrs = GpAttrs(attrs);
        gp::GdipSetImageAttributesWrapMode(attrs.0, gp::WrapModeTileFlipXY, 0, 0);

        let delays: Vec<f32> = if animate {
            src.property(gp::PropertyTagFrameDelay)
                .map(|b| {
                    (0..b.len() / 4)
                        .map(|i| {
                            let cs = u32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
                            if cs < 2 {
                                0.1
                            } else {
                                (cs as f32 / 100.0).min(10.0)
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let total = if animate { count } else { 1 };
        let mut frames = Vec::with_capacity(total as usize);
        for i in 0..total {
            if animate && gp::GdipImageSelectActiveFrame(src.img(), &time_dim, i) != gp::Ok {
                break;
            }
            match render_gp(&src, &attrs, size) {
                Ok(pixels) => frames.push(ImageFrame {
                    pixels,
                    delay: delays.get(i as usize).copied().unwrap_or(0.1),
                }),
                Err(e) if frames.is_empty() => return Err(e),
                Err(_) => break,
            }
        }
        if frames.is_empty() {
            return Err("image has no decodable frames".into());
        }
        Ok(frames)
    }
}

unsafe fn apply_orientation(src: &GpBitmap) {
    let Some(b) = src.property(gp::PropertyTagOrientation) else {
        return;
    };
    if b.len() < 2 {
        return;
    }
    let flip = match u16::from_le_bytes([b[0], b[1]]) {
        2 => gp::RotateNoneFlipX,
        3 => gp::Rotate180FlipNone,
        4 => gp::Rotate180FlipX,
        5 => gp::Rotate90FlipX,
        6 => gp::Rotate90FlipNone,
        7 => gp::Rotate270FlipX,
        8 => gp::Rotate270FlipNone,
        _ => return,
    };
    gp::GdipImageRotateFlip(src.img(), flip);
}

unsafe fn render_gp(src: &GpBitmap, attrs: &GpAttrs, size: u32) -> Result<Vec<u32>, String> {
    let (w, h) = src.dims()?;
    let (cx, cy, side) = cover_crop(w, h);
    // Crop into its own bitmap so the resampler cannot bleed in pixels from outside.
    let cropped = if w != h {
        let mut raw = null_mut();
        gp_check(
            gp::GdipCloneBitmapAreaI(
                cx as i32,
                cy as i32,
                side as i32,
                side as i32,
                PIXEL_FORMAT_32BPP_PARGB,
                src.0,
                &mut raw,
            ),
            "GdipCloneBitmapAreaI",
        )?;
        if raw.is_null() {
            return Err("GDI+ returned no cropped bitmap".into());
        }
        Some(GpBitmap(raw))
    } else {
        None
    };
    let source = cropped.as_ref().unwrap_or(src);
    let n = size as usize;
    let mut out = vec![0u32; n * n];
    {
        let mut raw = null_mut();
        gp_check(
            gp::GdipCreateBitmapFromScan0(
                size as i32,
                size as i32,
                (size * 4) as i32,
                PIXEL_FORMAT_32BPP_PARGB,
                out.as_mut_ptr() as *const u8,
                &mut raw,
            ),
            "GdipCreateBitmapFromScan0",
        )?;
        if raw.is_null() {
            return Err("GDI+ returned no target bitmap".into());
        }
        let dst = GpBitmap(raw);
        let mut g = null_mut();
        gp_check(
            gp::GdipGetImageGraphicsContext(dst.img(), &mut g),
            "GdipGetImageGraphicsContext",
        )?;
        if g.is_null() {
            return Err("GDI+ returned no graphics context".into());
        }
        let g = GpGraphics(g);
        gp::GdipSetInterpolationMode(g.0, gp::InterpolationModeHighQualityBicubic);
        gp::GdipSetPixelOffsetMode(g.0, gp::PixelOffsetModeHalf);
        gp_check(
            gp::GdipDrawImageRectRectI(
                g.0,
                source.img(),
                0,
                0,
                size as i32,
                size as i32,
                0,
                0,
                side as i32,
                side as i32,
                gp::UnitPixel,
                attrs.0,
                0,
                null_mut(),
            ),
            "GdipDrawImageRectRectI",
        )?;
    }
    Ok(out)
}

// ---------------------------------------------------------------- WIC

const CLSID_WIC_IMAGING_FACTORY: GUID = guid(0xcacaf262_9370_4615_a13b_9f5539da4c0a);
const IID_WIC_IMAGING_FACTORY: GUID = guid(0xec5ec8a9_c395_4314_9c77_54d7a935ff70);
const WIC_FORMAT_32BPP_PBGRA: GUID = guid(0x6fddc324_4e03_4bfe_b185_3d77768dc910);

#[repr(C)]
struct WicRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn load_wic(path: &[u16], size: u32) -> Result<Vec<u32>, String> {
    let _com = ComInit::new(COINIT_APARTMENTTHREADED as u32)?;
    unsafe {
        let factory = Com::create("WIC factory", |out| {
            CoCreateInstance(
                &CLSID_WIC_IMAGING_FACTORY,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_WIC_IMAGING_FACTORY,
                out,
            )
        })?;
        let decoder = Com::create("WIC decoder", |out| {
            com_call!(
                &factory,
                3,
                fn(*const u16, *const GUID, u32, i32, *mut Raw),
                path.as_ptr(),
                null(),
                GENERIC_READ,
                0,
                out
            )
        })?;
        let frame = Com::create("WIC frame", |out| com_call!(&decoder, 13, fn(u32, *mut Raw), 0, out))?;

        let (mut w, mut h) = (0u32, 0u32);
        check(
            com_call!(&frame, 3, fn(*mut u32, *mut u32), &mut w, &mut h),
            "WIC GetSize",
        )?;
        validate_dims(w, h)?;

        let converter = Com::create("WIC converter", |out| com_call!(&factory, 10, fn(*mut Raw), out))?;
        check(
            com_call!(
                &converter,
                8,
                fn(Raw, *const GUID, i32, Raw, f64, i32),
                frame.raw(),
                &WIC_FORMAT_32BPP_PBGRA,
                0,
                null_mut(),
                0.0,
                0
            ),
            "WIC convert",
        )?;

        let (cx, cy, side) = cover_crop(w, h);
        let rect = WicRect {
            x: cx as i32,
            y: cy as i32,
            w: side as i32,
            h: side as i32,
        };
        let clipper = Com::create("WIC clipper", |out| com_call!(&factory, 12, fn(*mut Raw), out))?;
        check(
            com_call!(&clipper, 8, fn(Raw, *const WicRect), converter.raw(), &rect),
            "WIC clip",
        )?;

        let scaler = Com::create("WIC scaler", |out| com_call!(&factory, 11, fn(*mut Raw), out))?;
        let mode = if side > size { 3 } else { 1 }; // Fant for downscaling, Linear for upscaling.
        check(
            com_call!(&scaler, 8, fn(Raw, u32, u32, i32), clipper.raw(), size, size, mode),
            "WIC scale",
        )?;

        let n = size as usize;
        let mut out = vec![0u32; n * n];
        check(
            com_call!(
                &scaler,
                7,
                fn(*const WicRect, u32, u32, *mut u8),
                null(),
                size * 4,
                size * size * 4,
                out.as_mut_ptr() as *mut u8
            ),
            "WIC CopyPixels",
        )?;
        Ok(out)
    }
}

/// Read the EXIF orientation tag from a JPEG header; 1 when absent.
fn jpeg_orientation(path: &str) -> u16 {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(path) else { return 1 };
    let mut buf = Vec::with_capacity(f.metadata().map_or(0, |m| m.len().min(128 * 1024)) as usize);
    if f.take(128 * 1024).read_to_end(&mut buf).is_err() || !buf.starts_with(&[0xFF, 0xD8]) {
        return 1;
    }
    let mut i = 2;
    while i + 4 <= buf.len() && buf[i] == 0xFF {
        let marker = buf[i + 1];
        let len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;
        if len < 2 || marker == 0xDA {
            break;
        }
        let seg = &buf[i + 4..(i + 2 + len).min(buf.len())];
        if marker == 0xE1 && seg.starts_with(b"Exif\0\0") {
            return exif_orientation(&seg[6..]).unwrap_or(1);
        }
        i += 2 + len;
    }
    1
}

fn exif_orientation(t: &[u8]) -> Option<u16> {
    let le = match t.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |o: usize| -> Option<u16> {
        let b: [u8; 2] = t.get(o..o + 2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let b: [u8; 4] = t.get(4..8)?.try_into().ok()?;
    let ifd = (if le {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    }) as usize;
    let count = u16_at(ifd)? as usize;
    for e in 0..count.min(512) {
        let o = ifd + 2 + e * 12;
        if u16_at(o)? == 0x0112 {
            return u16_at(o + 8);
        }
    }
    None
}

/// Apply an EXIF orientation to a square image.
fn orient(mut src: Vec<u32>, n: usize, o: u16) -> Vec<u32> {
    if !(2..=8).contains(&o) || n == 0 {
        return src;
    }
    // Flips and half turns can be applied in place.
    match o {
        2 => {
            for row in src.chunks_exact_mut(n) {
                row.reverse();
            }
            return src;
        }
        3 => {
            src.reverse();
            return src;
        }
        4 => {
            for y in 0..n / 2 {
                let (top, bottom) = src.split_at_mut((n - 1 - y) * n);
                top[y * n..y * n + n].swap_with_slice(&mut bottom[..n]);
            }
            return src;
        }
        _ => {}
    }
    let mut out = vec![0u32; n * n];
    let m = n - 1;
    let (ox, dx, dy): (isize, isize, isize) = {
        let (ni, mi) = (n as isize, m as isize);
        // Source index of (0, 0) and its step per output column and row.
        match o {
            5 => (0, ni, 1),
            6 => (mi * ni, -ni, 1),
            7 => (mi * ni + mi, -ni, -1),
            _ => (mi, ni, -1),
        }
    };
    for (y, row) in out.chunks_exact_mut(n).enumerate() {
        let mut s = ox + dy * y as isize;
        for d in row {
            *d = src[s as usize];
            s += dx;
        }
    }
    out
}

#[cfg(test)]
pub(crate) fn load_wic_for_test(path: &str, size: u32) -> Result<Vec<u32>, String> {
    load_wic(&wide(path), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orient_matches_reference() {
        for n in [1usize, 2, 5] {
            let src: Vec<u32> = (0..(n * n) as u32).collect();
            let m = n - 1;
            for o in 1..=8u16 {
                let got = orient(src.clone(), n, o);
                for y in 0..n {
                    for x in 0..n {
                        let (sx, sy) = match o {
                            2 => (m - x, y),
                            3 => (m - x, m - y),
                            4 => (x, m - y),
                            5 => (y, x),
                            6 => (y, m - x),
                            7 => (m - y, m - x),
                            8 => (m - y, x),
                            _ => (x, y),
                        };
                        assert_eq!(got[y * n + x], src[sy * n + sx], "o={o} n={n}");
                    }
                }
            }
        }
    }
}
