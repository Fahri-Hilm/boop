//! Sprite compositing and adaptive frame scheduling.

use std::time::Duration;

use crate::animation::{Eyes, Pose, PropMode, GLOW_STEPS, TRANSITION_STEPS};
use crate::characters::{Pack, Skin};
use crate::config::Backdrop;
use crate::input::{Button, BUTTONS};

pub const CANVAS: f32 = 1024.0;
pub const DEFAULT_MOUSE_RANGE: f32 = 24.0;

macro_rules! layer {
    ($name:literal) => {
        include_bytes!(concat!("../assets/characters/fj/", $name, ".png")) as &'static [u8]
    };
}

// Defines `optional_layer!` for desk mode layers that may be absent.
include!(concat!(env!("OUT_DIR"), "/optional_layers.rs"));

pub const ICON_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app_icon.png"));
const CHARACTER_TOML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/character.toml"));

macro_rules! layers {
    ($($v:ident => $n:literal,)* @optional { $($ov:ident => $on:ident,)* }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(usize)]
        enum Layer { $($v,)* $($ov,)* Accessory }

        const LAYERS: &[(Layer, &str, &[u8])] = &[
            $((Layer::$v, $n, layer!($n)),)*
            $((Layer::$ov, stringify!($on), optional_layer!($on)),)*
            (Layer::Accessory, "accessory", &[]),
        ];
    };
}

layers! {
    Body => "body",
    EyesOpen => "eyes_open",
    EyesHalf => "eyes_half",
    EyesClosed => "eyes_closed",
    Mouth0 => "mouth_0",
    Mouth1 => "mouth_1",
    Mouth2 => "mouth_2",
    Mouth3 => "mouth_3",
    Sleep => "sleep",
    Desk => "desk",
    Keyboard => "keyboard",
    HandKeyboard => "hand_keyboard",
    HandKeyboardPress => "hand_keyboard_press",
    Mouse => "mouse",
    HandMouse => "hand_mouse",
    FingerA => "finger_a",
    FingerAPress => "finger_a_press",
    FingerWs => "finger_ws",
    FingerWsPress => "finger_ws_press",
    FingerD => "finger_d",
    FingerDPress => "finger_d_press",
    FingerLeft => "finger_left",
    FingerLeftPress => "finger_left_press",
    FingerRight => "finger_right",
    FingerRightPress => "finger_right_press",
    KeyW => "key_w_lit",
    KeyA => "key_a_lit",
    KeyS => "key_s_lit",
    KeyD => "key_d_lit",
    MouseLeftLit => "mouse_left_lit",
    MouseRightLit => "mouse_right_lit",
    FingerSPress => "finger_s_press",
    FingerSpace => "finger_space",
    FingerSpacePress => "finger_space_press",
    KeySpace => "key_space_lit",
    FingerShift => "finger_shift",
    FingerShiftPress => "finger_shift_press",
    KeyShift => "key_shift_lit",
    EyesLeft => "eyes_left",
    EyesRight => "eyes_right",
    EyesFocus => "eyes_focus",
    Sweat => "sweat",
    MouthYawn => "mouth_yawn",
    @optional {
        DeskClean => desk_clean,
        WristCover => wrist_cover,
        WheelBase => wheel_base,
        Wheel => wheel,
        DriveArms => drive_arms,
        DriveHands => drive_hands,
        PadArms => pad_arms,
        Pad => pad,
        PadSticks => pad_sticks,
        PadLit => pad_lit,
        PadHands => pad_hands,
    }
}

/// Highlight sprite for each `Button`.
const LIT: [Layer; BUTTONS] = [
    Layer::MouseLeftLit,
    Layer::MouseRightLit,
    Layer::KeyW,
    Layer::KeyA,
    Layer::KeyS,
    Layer::KeyD,
    Layer::KeySpace,
    Layer::KeyShift,
];

pub fn mouse_range() -> f32 {
    static RANGE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *RANGE.get_or_init(|| parse_mouse_range(&String::from_utf8_lossy(CHARACTER_TOML)))
}

/// Leniently extract `mouse_range` from character metadata.
pub fn parse_mouse_range(text: &str) -> f32 {
    mouse_range_in(text, toml::from_str::<toml::Value>(text).ok().as_ref())
}

/// Same as `parse_mouse_range`, reusing an already parsed document.
pub(crate) fn mouse_range_in(text: &str, doc: Option<&toml::Value>) -> f32 {
    fn find(v: &toml::Value) -> Option<f64> {
        match v {
            toml::Value::Table(t) => {
                if let Some(m) = t.get("mouse_range") {
                    let n = match m {
                        toml::Value::Integer(i) => Some(*i as f64),
                        toml::Value::Float(f) => Some(*f),
                        toml::Value::String(s) => s.trim().trim_end_matches("px").trim().parse().ok(),
                        _ => None,
                    };
                    if n.is_some() {
                        return n;
                    }
                }
                t.values().find_map(find)
            }
            toml::Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }

    let parsed = doc.and_then(find);
    let value = parsed.or_else(|| {
        text.lines().find_map(|line| {
            let line = line.split('#').next()?.trim();
            let (k, v) = line.split_once(['=', ':'])?;
            let key = k.trim().trim_matches(['"', '\'']);
            if key.rsplit('.').next()? != "mouse_range" {
                return None;
            }
            let v = v.trim().trim_matches(['"', '\'', ',', ';']).trim();
            let num: String = v
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            num.parse::<f64>().ok()
        })
    });
    match value {
        Some(v) if v.is_finite() && v >= 0.0 => (v as f32).min(256.0),
        _ => DEFAULT_MOUSE_RANGE,
    }
}

pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub fn decode_png(bytes: &[u8]) -> Result<Rgba, String> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let expand = |src: &[u8], n: usize, f: fn(&[u8]) -> [u8; 4]| {
        let mut out = Vec::with_capacity(src.len() / n * 4);
        for p in src.chunks_exact(n) {
            out.extend_from_slice(&f(p));
        }
        out
    };
    let data = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => expand(&buf, 3, |p| [p[0], p[1], p[2], 255]),
        png::ColorType::Grayscale => expand(&buf, 1, |p| [p[0], p[0], p[0], 255]),
        png::ColorType::GrayscaleAlpha => expand(&buf, 2, |p| [p[0], p[0], p[0], p[1]]),
        png::ColorType::Indexed => return Err("unsupported indexed png".into()),
    };
    Ok(Rgba {
        width: info.width,
        height: info.height,
        data,
    })
}

/// Stored pixels of one sprite row: columns `x0..x1` starting at `offset` in `Sprite::px`.
#[derive(Clone, Copy, Default)]
struct Span {
    offset: u32,
    x0: u32,
    x1: u32,
}

/// Premultiplied BGRA sprite cropped to its visible bounds.
/// Each row only stores the span between its first and last visible pixel.
#[derive(Default, Clone)]
struct Sprite {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    px: Box<[u32]>,
    rows: Box<[Span]>,
}

impl Sprite {
    /// Pixels at local columns `lx` and `lx + 1` of row `ly`, or 0 outside the stored content.
    #[inline(always)]
    fn pair(&self, lx: i32, ly: i32) -> (u32, u32) {
        if ly < 0 || ly >= self.h {
            return (0, 0);
        }
        let r = self.rows[ly as usize];
        let i = lx - r.x0 as i32;
        let len = (r.x1 - r.x0) as i32;
        let o = r.offset as usize;
        if i >= 0 && i + 1 < len {
            let s = &self.px[o + i as usize..o + i as usize + 2];
            (s[0], s[1])
        } else if len == 0 || i < -1 || i >= len {
            (0, 0)
        } else if i == -1 {
            (0, self.px[o])
        } else {
            (self.px[o + i as usize], 0)
        }
    }

    #[cfg(test)]
    fn at(&self, lx: i32, ly: i32) -> u32 {
        self.pair(lx, ly).0
    }
}

#[inline]
fn mul8(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

/// Apply `mul8` to all four channels of a packed pixel. `k` must be at most 255.
#[inline]
fn fade(p: u32, k: u32) -> u32 {
    let rb = (p & 0x00FF_00FF) * k + 0x0080_0080;
    let ag = ((p >> 8) & 0x00FF_00FF) * k + 0x0080_0080;
    let rb = ((rb + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let ag = (ag + ((ag >> 8) & 0x00FF_00FF)) & 0xFF00_FF00;
    rb | ag
}

/// `a / 255.0` for every alpha value.
const ALPHA_K: [f32; 256] = {
    let mut t = [0.0; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i as f32 / 255.0;
        i += 1;
    }
    t
};

#[inline(always)]
fn premul_f(p: &[u8]) -> [f32; 4] {
    let a = p[3];
    if a == 0 {
        return [0.0; 4];
    }
    let k = ALPHA_K[a as usize];
    [p[0] as f32 * k, p[1] as f32 * k, p[2] as f32 * k, a as f32]
}

/// Equivalent to `v.round().clamp(0.0, 255.0) as u32` without a libm call.
#[inline(always)]
fn round_byte(v: f32) -> u32 {
    if v >= 254.5 {
        return 255;
    }
    if !(v >= 0.5) {
        return 0;
    }
    let i = v as u32;
    i + (v - i as f32 >= 0.5) as u32
}

#[inline(always)]
fn pack_px(acc: [f32; 4]) -> u32 {
    let a = round_byte(acc[3]);
    if a == 0 {
        return 0;
    }
    let r = round_byte(acc[0]).min(a);
    let g = round_byte(acc[1]).min(a);
    let b = round_byte(acc[2]).min(a);
    (a << 24) | (r << 16) | (g << 8) | b
}

/// Coverage of source pixels by one output pixel along an axis.
#[derive(Clone, Copy)]
struct Cover {
    i0: usize,
    off: usize,
    len: usize,
}

fn covers(d0: i32, n: i32, scale: f32, src: usize) -> (Vec<Cover>, Vec<f32>) {
    let mut out = Vec::with_capacity(n as usize);
    let mut weights = Vec::with_capacity(n as usize * (scale as usize + 2));
    for o in 0..n {
        let t = (d0 + o) as f32;
        let a = t * scale;
        let b = (t + 1.0) * scale;
        let i0 = a.floor() as usize;
        let i1 = (b.ceil() as usize).min(src);
        let off = weights.len();
        for i in i0..i1 {
            weights.push((b.min(i as f32 + 1.0) - a.max(i as f32)).max(0.0));
        }
        out.push(Cover { i0, off, len: weights.len() - off });
    }
    (out, weights)
}

/// Scale a full-canvas RGBA image to `size`x`size` premultiplied BGRA, cropped to content.
fn build_sprite(img: &Rgba, size: u32) -> Sprite {
    let (sw, sh) = (img.width as usize, img.height as usize);
    if sw == 0 || sh == 0 || size == 0 {
        return Sprite::default();
    }
    let mut minx = sw;
    let mut miny = sh;
    let mut maxx = 0;
    let mut maxy = 0;
    // Visible horizontal extent of each source row.
    let mut extents = vec![(0u32, 0u32); sh];
    for (y, row) in img.data.chunks_exact(sw * 4).take(sh).enumerate() {
        let Some(first) = row.chunks_exact(4).position(|p| p[3] != 0) else { continue };
        let last = row.chunks_exact(4).rposition(|p| p[3] != 0).unwrap_or(first) + 1;
        extents[y] = (first as u32, last as u32);
        minx = minx.min(first);
        maxx = maxx.max(last);
        miny = miny.min(y);
        maxy = y + 1;
    }
    if minx >= maxx || miny >= maxy {
        return Sprite::default();
    }

    let sx = sw as f32 / size as f32;
    let sy = sh as f32 / size as f32;
    let dx0 = ((minx as f32 / sx).floor() as i32 - 1).max(0);
    let dy0 = ((miny as f32 / sy).floor() as i32 - 1).max(0);
    let dx1 = ((maxx as f32 / sx).ceil() as i32 + 1).min(size as i32);
    let dy1 = ((maxy as f32 / sy).ceil() as i32 + 1).min(size as i32);
    let w = dx1 - dx0;
    let h = dy1 - dy0;
    let wu = w as usize;

    let mut px: Vec<u32> = Vec::with_capacity(wu * h as usize / 2);
    let mut rows = vec![Span::default(); h as usize].into_boxed_slice();
    let mut line = vec![0u32; wu];
    let mut store = |oy: usize, line: &mut [u32], from: usize, to: usize| {
        let seg = &line[from..to];
        if let Some(f) = seg.iter().position(|&p| p != 0) {
            let l = seg.iter().rposition(|&p| p != 0).unwrap_or(f) + 1;
            rows[oy] = Span { offset: px.len() as u32, x0: (from + f) as u32, x1: (from + l) as u32 };
            px.extend_from_slice(&seg[f..l]);
        }
        line[from..to].fill(0);
    };

    let src_row = |y: usize| &img.data[y * sw * 4..(y + 1) * sw * 4];

    if sx > 1.0 || sy > 1.0 {
        let (cols, xw) = covers(dx0, w, sx, sw);
        let mut yw: Vec<f32> = Vec::with_capacity(sy as usize + 2);
        for oy in 0..h {
            let ty = (dy0 + oy) as f32;
            let y0 = ty * sy;
            let y1 = (ty + 1.0) * sy;
            let iy0 = y0.floor() as usize;
            let iy1 = (y1.ceil() as usize).min(sh);
            yw.clear();
            let (mut lo, mut hi) = (sw, 0usize);
            for yy in iy0..iy1 {
                yw.push((y1.min(yy as f32 + 1.0) - y0.max(yy as f32)).max(0.0));
                let (a, b) = extents[yy];
                if a < b {
                    lo = lo.min(a as usize);
                    hi = hi.max(b as usize);
                }
            }
            if lo >= hi {
                continue;
            }
            // Only output columns overlapping visible source pixels can be nonzero.
            let from = cols.partition_point(|c| c.i0 + c.len <= lo);
            let to = cols.partition_point(|c| c.i0 < hi);
            if from >= to {
                continue;
            }
            for ox in from..to {
                let c = cols[ox];
                let ws = &xw[c.off..c.off + c.len];
                let mut acc = [0.0f32; 4];
                for (j, &wy) in yw.iter().enumerate() {
                    let yy = iy0 + j;
                    let (a, b) = extents[yy];
                    let xa = c.i0.max(a as usize);
                    let xb = (c.i0 + c.len).min(b as usize);
                    if xa >= xb {
                        continue;
                    }
                    let row = &src_row(yy)[xa * 4..xb * 4];
                    let wsub = &ws[xa - c.i0..xb - c.i0];
                    for (p, &wx) in row.chunks_exact(4).zip(wsub) {
                        if p[3] == 0 {
                            continue;
                        }
                        let wgt = wy * wx;
                        let s = premul_f(p);
                        acc[0] += s[0] * wgt;
                        acc[1] += s[1] * wgt;
                        acc[2] += s[2] * wgt;
                        acc[3] += s[3] * wgt;
                    }
                }
                if acc[3] <= 0.0 {
                    continue;
                }
                // Summed in the original order so results stay bit-identical.
                let mut total = 0.0f32;
                for &wy in &yw {
                    for &wx in ws {
                        total += wy * wx;
                    }
                }
                if total > 0.0 {
                    for v in &mut acc {
                        *v /= total;
                    }
                }
                line[ox] = pack_px(acc);
            }
            store(oy as usize, &mut line, from, to);
        }
    } else {
        let taps: Vec<(usize, usize, f32)> = (0..w)
            .map(|ox| {
                let tx = (dx0 + ox) as f32;
                let fx = ((tx + 0.5) * sx - 0.5).clamp(0.0, (sw - 1) as f32);
                let x0 = fx as usize;
                (x0, (x0 + 1).min(sw - 1), fx - x0 as f32)
            })
            .collect();
        // Premultiplied copies of the two source rows in use.
        let base = minx.saturating_sub(1);
        let end = (maxx + 1).min(sw);
        let mut cache = [vec![[0.0f32; 4]; end - base], vec![[0.0f32; 4]; end - base]];
        let mut tags = [usize::MAX; 2];
        for oy in 0..h {
            let ty = (dy0 + oy) as f32;
            let fy = ((ty + 0.5) * sy - 0.5).clamp(0.0, (sh - 1) as f32);
            let y0 = fy as usize;
            let y1 = (y0 + 1).min(sh - 1);
            let ay = fy - y0 as f32;
            let (e0, e1) = (extents[y0], extents[y1]);
            let (mut lo, mut hi) = (sw, 0usize);
            for (a, b) in [e0, e1] {
                if a < b {
                    lo = lo.min(a as usize);
                    hi = hi.max(b as usize);
                }
            }
            if lo >= hi {
                continue;
            }
            let (s0, s1) = (y0 & 1, y1 & 1);
            for (slot, y) in [(s0, y0), (s1, y1)] {
                if tags[slot] != y {
                    tags[slot] = y;
                    let row = &src_row(y)[base * 4..end * 4];
                    for (d, p) in cache[slot].iter_mut().zip(row.chunks_exact(4)) {
                        *d = premul_f(p);
                    }
                }
            }
            let (r0, r1) = (&cache[s0], &cache[s1]);
            let from = taps.partition_point(|t| t.1 < lo);
            let to = taps.partition_point(|t| t.0 < hi);
            if from >= to {
                continue;
            }
            for ox in from..to {
                let (x0, x1, ax) = taps[ox];
                let (a, b, c, d) = (r0[x0 - base], r0[x1 - base], r1[x0 - base], r1[x1 - base]);
                if a[3] == 0.0 && b[3] == 0.0 && c[3] == 0.0 && d[3] == 0.0 {
                    continue;
                }
                let mut out = [0.0; 4];
                for i in 0..4 {
                    let top = a[i] + (b[i] - a[i]) * ax;
                    let bot = c[i] + (d[i] - c[i]) * ax;
                    out[i] = top + (bot - top) * ay;
                }
                line[ox] = pack_px(out);
            }
            store(oy as usize, &mut line, from, to);
        }
    }
    Sprite { x: dx0, y: dy0, w, h, px: px.into_boxed_slice(), rows }
}

/// Resize an RGBA image to a square premultiplied BGRA buffer (used for icons).
pub fn scale_icon(img: &Rgba, size: u32) -> Vec<u32> {
    let sprite = build_sprite(img, size);
    let mut out = vec![0u32; (size * size) as usize];
    blit(&mut out, size as i32, &sprite, 0, 0);
    out
}

/// Head-and-shoulders thumbnail of a character as premultiplied BGRA.
/// Only the few layers visible in a portrait are decoded.
pub fn portrait(pack: &Pack, skin: Skin, size: u32) -> Option<Vec<u32>> {
    let load = |l: Layer| -> Option<(Rgba, bool)> {
        let (_, name, bytes) = LAYERS[l as usize];
        if let Some(img) = pack.layer(name).and_then(|b| decode_png(&b).ok()) {
            if img.width > 0 && img.height > 0 && img.width <= 4096 && img.height <= 4096 {
                return Some((img, true));
            }
        }
        if bytes.is_empty() {
            return None;
        }
        decode_png(bytes).ok().map(|img| (img, false))
    };
    // Crop to the head and shoulders of the 1024 canvas.
    let crop = |img: &Rgba| {
        let (w, h) = (img.width as usize, img.height as usize);
        let (x0, y0) = (w * 22 / 100, 0);
        let (cw, ch) = ((w * 56 / 100).max(1), (h * 56 / 100).max(1));
        let mut data = Vec::with_capacity(cw * ch * 4);
        for y in y0..y0 + ch {
            let s = (y * w + x0) * 4;
            data.extend_from_slice(&img.data[s..s + cw * 4]);
        }
        Rgba { width: cw as u32, height: ch as u32, data }
    };
    let (mut body, own) = load(Layer::Body)?;
    if let Some(t) = skin.color() {
        let mask = if own { decode_png(LAYERS[Layer::Body as usize].2).ok().map(|b| hoodie_mask(&b)) } else { None };
        let m = mask.as_deref().filter(|m| m.len() * 4 == body.data.len());
        tint_outfit(&mut body, if own { pack.outfit } else { None }, t, m, pack.skin);
    }
    let mut out = vec![0u32; (size * size) as usize];
    blit(&mut out, size as i32, &build_sprite(&crop(&body), size), 0, 0);
    drop(body);
    for l in [Layer::EyesOpen, Layer::Mouth0, Layer::Accessory] {
        if let Some((img, _)) = load(l) {
            blit(&mut out, size as i32, &build_sprite(&crop(&img), size), 0, 0);
        }
    }
    Some(out)
}

#[inline]
fn over(dst: u32, src: u32) -> u32 {
    let sa = src >> 24;
    if sa == 255 || dst == 0 {
        return src;
    }
    let inv = 255 - sa;
    let rb = dst & 0x00FF_00FF;
    let ag = (dst >> 8) & 0x00FF_00FF;
    let rb = ((rb * inv + 0x0080_0080) >> 8) & 0x00FF_00FF;
    let ag = ((ag * inv + 0x0080_0080) >> 8) & 0x00FF_00FF;
    src.wrapping_add(rb | (ag << 8))
}

/// Visit the clipped visible span of every sprite row.
#[inline(always)]
fn for_spans(dst: &mut [u32], size: i32, s: &Sprite, ox: i32, oy: i32, mut f: impl FnMut(&mut [u32], &[u32])) {
    let x0 = s.x + ox;
    let y0 = s.y + oy;
    let cy0 = y0.max(0);
    let cy1 = (y0 + s.h).min(size);
    if cy0 >= cy1 || x0 >= size || x0 + s.w <= 0 {
        return;
    }
    let spans = &s.rows[(cy0 - y0) as usize..(cy1 - y0) as usize];
    for (i, &r) in spans.iter().enumerate() {
        let left = x0 + r.x0 as i32;
        let a = left.max(0);
        let b = (x0 + r.x1 as i32).min(size);
        if a >= b {
            continue;
        }
        let n = (b - a) as usize;
        let so = r.offset as usize + (a - left) as usize;
        let d = ((cy0 + i as i32) * size + a) as usize;
        f(&mut dst[d..d + n], &s.px[so..so + n]);
    }
}

fn blit(dst: &mut [u32], size: i32, s: &Sprite, ox: i32, oy: i32) {
    for_spans(dst, size, s, ox, oy, |out, src| {
        for (d, &p) in out.iter_mut().zip(src) {
            if p != 0 {
                *d = over(*d, p);
            }
        }
    });
}

fn blit_faded(dst: &mut [u32], size: i32, s: &Sprite, ox: i32, oy: i32, alpha: u32) {
    if alpha == 255 {
        return blit(dst, size, s, ox, oy);
    }
    for_spans(dst, size, s, ox, oy, |out, src| {
        for (d, &p) in out.iter_mut().zip(src) {
            if p != 0 {
                *d = over(*d, fade(p, alpha));
            }
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub pose: Pose,
    pub backdrop: Backdrop,
    pub mic_indicator: bool,
}

/// Glow step at which a key highlight reaches full opacity.
const GLOW_FULL: u8 = (GLOW_STEPS as u32 * 5).div_ceil(8) as u8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Resolved {
    sleeping: bool,
    eyes: Eyes,
    mouth: u8,
    yawn: bool,
    sweat: bool,
    key_pressed: bool,
    breath: i32,
    sway: i32,
    mx: i32,
    my: i32,
    buttons: u8,
    glow: [u8; BUTTONS],
    prop: PropMode,
    prev_prop: PropMode,
    transition: u8,
    steer: i8,
    sx: i32,
    sy: i32,
    pad_lit: bool,
    backdrop: Backdrop,
    mic_indicator: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Core,
    Keyboard,
    Driving,
    Gamepad,
}

fn group(l: Layer) -> Group {
    use Layer::*;
    match l {
        Body | EyesOpen | EyesHalf | EyesClosed | Mouth0 | Mouth1 | Mouth2 | Mouth3 | Sleep | EyesLeft | EyesRight
        | EyesFocus | Sweat | MouthYawn | Accessory => Group::Core,
        DeskClean | WristCover | WheelBase | Wheel | DriveArms | DriveHands => Group::Driving,
        PadArms | Pad | PadSticks | PadLit | PadHands => Group::Gamepad,
        _ => Group::Keyboard,
    }
}

fn needed(l: Layer, prop: PropMode) -> bool {
    match (group(l), prop) {
        (Group::Core, _) => true,
        (Group::Keyboard, PropMode::Keyboard | PropMode::Auto) => true,
        (Group::Driving, PropMode::Driving) => true,
        (Group::Gamepad, PropMode::Gamepad) => true,
        (_, PropMode::Gamepad) => matches!(l, Layer::DeskClean | Layer::WristCover),
        _ => false,
    }
}

fn is_skin_layer(l: Layer) -> bool {
    use Layer::*;
    matches!(
        l,
        HandKeyboard | HandKeyboardPress | HandMouse | FingerA | FingerAPress | FingerWs | FingerWsPress | FingerD
            | FingerDPress | FingerLeft | FingerLeftPress | FingerRight | FingerRightPress | FingerSPress | FingerSpace
            | FingerSpacePress | FingerShift | FingerShiftPress | DriveArms | DriveHands | PadArms | PadHands
    )
}

fn lum(r: f32, g: f32, b: f32) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

const SKIN_REF: f32 = 0.3 * 217.0 + 0.59 * 136.0 + 0.11 * 83.0;
const CLOTH_REF: f32 = 225.0;

fn tint_skin(img: &mut Rgba, skin: [u8; 3]) {
    for p in img.data.chunks_exact_mut(4) {
        if p[3] == 0 {
            continue;
        }
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        let w = ((r - b - 25.0) / 35.0).clamp(0.0, 1.0);
        if w <= 0.0 {
            continue;
        }
        let k = lum(r, g, b) / SKIN_REF;
        for c in 0..3 {
            let v = p[c] as f32;
            p[c] = (v + (skin[c] as f32 * k - v) * w).clamp(0.0, 255.0) as u8;
        }
    }
}

/// Recolor hoodie pixels. `base` is the outfit color currently in the image.
fn tint_outfit(img: &mut Rgba, base: Option<[u8; 3]>, target: [u8; 3], mask: Option<&[u8]>, skin: Option<[u8; 3]>) {
    let w = img.width as usize;
    let start = (img.height as f32 * 0.27) as usize * w;
    let base_l = base.map(|c| lum(c[0] as f32, c[1] as f32, c[2] as f32).max(1.0));
    let skin = skin.map(|c| (c, lum(c[0] as f32, c[1] as f32, c[2] as f32).max(1.0)));
    let Some(region) = img.data.get_mut(start * 4..) else { return };
    for (j, p) in region.chunks_exact_mut(4).enumerate() {
        if p[3] == 0 {
            continue;
        }
        let mv = mask.map_or(255, |m| m[start + j]);
        if mv == 0 || (mv == MASK_FILL && base.is_none()) {
            continue;
        }
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        let l = lum(r, g, b);
        let (k, weight) = match (base, base_l) {
            (Some(c), Some(bl)) => {
                let k = l / bl;
                if k < 0.2 {
                    continue;
                }
                let dist = |c: [u8; 3], k: f32| {
                    (r - c[0] as f32 * k).abs() + (g - c[1] as f32 * k).abs() + (b - c[2] as f32 * k).abs()
                };
                let d = dist(c, k);
                if let Some((s, sl)) = skin {
                    if dist(s, l / sl) < d * 0.8 {
                        continue;
                    }
                }
                let weight = if mv == MASK_FILL {
                    (1.0 - (d - 12.0) / 16.0).clamp(0.0, 1.0)
                } else {
                    (1.0 - (d - 40.0) / 40.0).clamp(0.0, 1.0)
                };
                (k, weight)
            }
            _ => {
                if l < 55.0 || r - b > 62.0 {
                    continue;
                }
                (l / CLOTH_REF, 1.0)
            }
        };
        if weight <= 0.0 {
            continue;
        }
        for c in 0..3 {
            let v = p[c] as f32;
            p[c] = (v + (target[c] as f32 * k - v) * weight).clamp(0.0, 255.0) as u8;
        }
    }
}

/// Marks areas covered by the default character's chain and neck, which other characters fill with cloth.
const MASK_FILL: u8 = 128;

fn hoodie_mask(img: &Rgba) -> Vec<u8> {
    let w = img.width as usize;
    let h = img.height as usize;
    let start = (img.height as f32 * 0.27) as usize * w;
    let (fx0, fx1) = (w * 400 / 1024, w * 615 / 1024);
    let (fy0, fy1) = (h * 285 / 1024, h * 630 / 1024);
    let mut out = vec![0u8; img.data.len() / 4];
    for (i, (m, p)) in out.iter_mut().zip(img.data.chunks_exact(4)).enumerate().skip(start) {
        if p[3] == 0 {
            continue;
        }
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        if r - b < 64.0 && lum(r, g, b) > 50.0 {
            *m = 255;
        } else if (fx0..fx1).contains(&(i % w)) && (fy0..fy1).contains(&(i / w)) {
            *m = MASK_FILL;
        }
    }
    out
}

fn composite(dst: &mut Rgba, src: &Rgba) {
    if dst.width != src.width || dst.height != src.height {
        return;
    }
    for (d, s) in dst.data.chunks_exact_mut(4).zip(src.data.chunks_exact(4)) {
        let sa = s[3] as u32;
        if sa == 0 {
            continue;
        }
        if sa == 255 {
            d.copy_from_slice(s);
            continue;
        }
        let da = d[3] as u32;
        // Weights in units of 1/(255*255) so the result never exceeds 255.
        let sw = sa * 255;
        let dw = da * (255 - sa);
        let total = sw + dw;
        for c in 0..3 {
            d[c] = ((s[c] as u32 * sw + d[c] as u32 * dw + total / 2) / total).min(255) as u8;
        }
        d[3] = ((total + 127) / 255) as u8;
    }
}

/// Droop the head for a sleeping pose.
fn droop(img: &Rgba) -> Rgba {
    let (w, h) = (img.width as usize, img.height as usize);
    let k = h as f32 / CANVAS;
    let mut data = vec![0u8; img.data.len()];
    for y in 0..h {
        let fy = y as f32 / k;
        let t = ((470.0 - fy) / 170.0).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        let dy = (22.0 * t * k) as i32;
        let dx = (-14.0 * t * ((400.0 - fy) / 300.0).clamp(0.0, 1.0) * k) as i32;
        let sy = y as i32 - dy;
        if sy < 0 {
            continue;
        }
        // Copy the overlapping part of the shifted source row in one go.
        let x0 = dx.max(0) as usize;
        let x1 = (w as i32 + dx.min(0)).max(0) as usize;
        if x0 >= x1 {
            continue;
        }
        let s = (sy as usize * w + (x0 as i32 - dx) as usize) * 4;
        let d = (y * w + x0) * 4;
        let n = (x1 - x0) * 4;
        data[d..d + n].copy_from_slice(&img.data[s..s + n]);
    }
    Rgba { width: img.width, height: img.height, data }
}

fn blit_rotated(dst: &mut [u32], size: i32, s: &Sprite, cx: f32, cy: f32, deg: f32, oy: i32) {
    if s.w == 0 {
        return;
    }
    let (sin, cos) = deg.to_radians().sin_cos();
    let corners = [(s.x, s.y), (s.x + s.w, s.y), (s.x, s.y + s.h), (s.x + s.w, s.y + s.h)];
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in corners {
        let (dx, dy) = (x as f32 - cx, y as f32 - cy);
        let rx = cx + dx * cos - dy * sin;
        let ry = cy + dx * sin + dy * cos;
        x0 = x0.min(rx);
        x1 = x1.max(rx);
        y0 = y0.min(ry);
        y1 = y1.max(ry);
    }
    let xa = (x0.floor() as i32).max(0);
    let xb = (x1.ceil() as i32).min(size);
    if xa >= xb {
        return;
    }
    for y in (y0.floor() as i32).max(-oy)..(y1.ceil() as i32).min(size - oy) {
        let dy = y as f32 + 0.5 - cy;
        let (dys, dyc) = (dy * sin, dy * cos);
        let row = ((y + oy) * size) as usize;
        let out_row = &mut dst[row..row + size as usize];
        for x in xa..xb {
            let dx = x as f32 + 0.5 - cx;
            let fx = cx + dx * cos + dys - 0.5;
            let fy = cy - dx * sin + dyc - 0.5;
            let (ix, iy) = (floor_i32(fx), floor_i32(fy));
            let (lx, ly) = (ix - s.x, iy - s.y);
            if lx < -1 || ly < -1 || lx >= s.w || ly >= s.h {
                continue;
            }
            let (q0, q1) = s.pair(lx, ly);
            let (q2, q3) = s.pair(lx, ly + 1);
            let q = [q0, q1, q2, q3];
            if q[0] | q[1] | q[2] | q[3] == 0 {
                continue;
            }
            let out = if q[0] == q[1] && q[0] == q[2] && q[0] == q[3] {
                q[0]
            } else {
                let (ax, ay) = (((fx - ix as f32) * 256.0) as u32, ((fy - iy as f32) * 256.0) as u32);
                let wts = [(256 - ax) * (256 - ay), ax * (256 - ay), (256 - ax) * ay, ax * ay];
                // Two 32-bit lanes per u64: blue/red and green/alpha.
                let (mut rb, mut ga) = (0x8000_0000_8000u64, 0x8000_0000_8000u64);
                for i in 0..4 {
                    let p = q[i] as u64;
                    let wt = wts[i] as u64;
                    rb += ((p & 0xFF) | ((p & 0xFF_0000) << 16)) * wt;
                    ga += (((p >> 8) & 0xFF) | ((p >> 24) << 32)) * wt;
                }
                let b = (rb >> 16) as u32 & 0xFF;
                let r = (rb >> 48) as u32 & 0xFF;
                let g = (ga >> 16) as u32 & 0xFF;
                let a = (ga >> 48) as u32 & 0xFF;
                (a << 24) | (r << 16) | (g << 8) | b
            };
            if out != 0 {
                let d = &mut out_row[x as usize];
                *d = over(*d, out);
            }
        }
    }
}

/// `v.floor() as i32` for values well inside the i32 range.
#[inline(always)]
fn floor_i32(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) > v { i - 1 } else { i }
}

pub struct Renderer {
    size: u32,
    sprites: Vec<Option<Sprite>>,
    buffer: Vec<u32>,
    scratch: Vec<u32>,
    /// Cached character layer reused while only the background animates.
    layer_cache: Vec<u32>,
    cached: Option<Resolved>,
    last: Option<Resolved>,
    /// Prop whose layers are exclusively loaded.
    loaded: Option<PropMode>,
    pack: Pack,
    skin: Skin,
}

impl Renderer {
    #[cfg(test)]
    pub fn new(size: u32) -> Self {
        Self::with_pack(size, crate::characters::load(crate::characters::DEFAULT_CHARACTER), Skin::Original)
    }

    pub fn with_pack(size: u32, pack: Pack, skin: Skin) -> Self {
        let mut r = Self {
            size: 0,
            sprites: Vec::new(),
            buffer: Vec::new(),
            scratch: Vec::new(),
            layer_cache: Vec::new(),
            cached: None,
            last: None,
            loaded: None,
            pack,
            skin,
        };
        r.resize(size);
        r
    }

    pub fn set_character(&mut self, pack: Pack, skin: Skin) {
        if pack.id == self.pack.id && skin == self.skin {
            return;
        }
        self.pack = pack;
        self.skin = skin;
        let size = self.size;
        self.size = 0;
        self.resize(size);
    }

    pub fn resize(&mut self, size: u32) {
        if size == self.size {
            return;
        }
        self.size = size;
        // Release the previous buffers before building new sprites.
        self.sprites.clear();
        self.sprites.resize(LAYERS.len(), None);
        self.scratch = Vec::new();
        self.layer_cache = Vec::new();
        let n = (size * size) as usize;
        if self.buffer.len() != n {
            self.buffer = Vec::new();
            self.buffer = vec![0; n];
        } else {
            self.buffer.fill(0);
        }
        self.ensure(None, true);
        self.cached = None;
        self.last = None;
        self.loaded = None;
    }

    fn source(&self, l: Layer) -> Option<(Rgba, bool)> {
        let (_, name, bytes) = LAYERS[l as usize];
        if let Some(b) = self.pack.layer(name) {
            match decode_png(&b) {
                Ok(img) if img.width > 0 && img.height > 0 && img.width <= 4096 && img.height <= 4096 => return Some((img, true)),
                Ok(_) => tracing::warn!("layer {name} has an unsupported size"),
                Err(e) => tracing::warn!("failed to decode custom layer {name}: {e}"),
            }
        }
        if bytes.is_empty() {
            return None;
        }
        match decode_png(bytes) {
            Ok(img) => Some((img, false)),
            Err(e) => {
                tracing::error!("failed to decode layer {:?}: {}", l, e);
                None
            }
        }
    }

    /// Decode the layers needed for `prop`. Core layers are built once per resize.
    fn ensure(&mut self, prop: Option<PropMode>, core: bool) {
        let size = self.size;
        let target = self.skin.color();
        let wrist_color = target.or(self.pack.outfit);
        if core {
            let mut mask: Option<Vec<u8>> = None;
            if target.is_some() && !self.pack.is_default() {
                mask = decode_png(LAYERS[Layer::Body as usize].2).ok().map(|b| hoodie_mask(&b));
            }
            let derive_sleep = !self.pack.is_default() && self.pack.layer("sleep").is_none();
            let mut sleep_src: Option<Rgba> = None;
            for &(l, _, _) in LAYERS {
                if group(l) != Group::Core || (derive_sleep && l == Layer::Sleep) {
                    continue;
                }
                let sprite = match self.source(l) {
                    Some((mut img, own)) => {
                        if let Some(t) = target {
                            if matches!(l, Layer::Body | Layer::Sleep) {
                                let m = mask.as_deref().filter(|m| m.len() * 4 == img.data.len());
                                let base = if own { self.pack.outfit } else { None };
                                tint_outfit(&mut img, base, t, if own { m } else { None }, if own { self.pack.skin } else { None });
                            }
                        }
                        if derive_sleep {
                            match l {
                                Layer::Body => sleep_src = Some(Rgba { width: img.width, height: img.height, data: img.data.clone() }),
                                Layer::EyesClosed | Layer::Mouth0 | Layer::Accessory => {
                                    if let Some(s) = &mut sleep_src {
                                        composite(s, &img);
                                    }
                                }
                                _ => {}
                            }
                        }
                        build_sprite(&img, size)
                    }
                    None => Sprite::default(),
                };
                self.sprites[l as usize] = Some(sprite);
            }
            if let Some(src) = sleep_src {
                let mut s = droop(&src);
                drop(src);
                if let Ok(mut z) = decode_png(LAYERS[Layer::Sleep as usize].2) {
                    let w = z.width as usize;
                    let k = w as f32 / CANVAS;
                    let keep_x = (0..w).take_while(|&x| (x as f32 / k) < 362.0).count();
                    for (y, row) in z.data.chunks_exact_mut(w.max(1) * 4).enumerate() {
                        let from = if (y as f32 / k) < 190.0 { keep_x } else { 0 };
                        for p in row[from * 4..].chunks_exact_mut(4) {
                            p[3] = 0;
                        }
                    }
                    composite(&mut s, &z);
                }
                self.sprites[Layer::Sleep as usize] = Some(build_sprite(&s, size));
            }
        }
        let Some(prop) = prop else { return };
        for &(l, _, _) in LAYERS {
            if group(l) == Group::Core || self.sprites[l as usize].is_some() || !needed(l, prop) {
                continue;
            }
            let sprite = match self.source(l) {
                Some((mut img, own)) => {
                    if !own {
                        if let (true, Some(skin)) = (is_skin_layer(l), self.pack.skin) {
                            tint_skin(&mut img, skin);
                        }
                        if let (Layer::WristCover, Some(c)) = (l, wrist_color) {
                            tint_outfit(&mut img, None, c, None, None);
                        }
                    }
                    build_sprite(&img, size)
                }
                None => Sprite::default(),
            };
            self.sprites[l as usize] = Some(sprite);
        }
    }

    /// Free prop layers that are no longer shown.
    fn release_unused(&mut self, prop: PropMode) {
        for &(l, _, _) in LAYERS {
            if !needed(l, prop) {
                self.sprites[l as usize] = None;
            }
        }
    }

    pub fn invalidate(&mut self) {
        self.last = None;
    }

    fn resolve(&self, f: &Frame) -> Resolved {
        let k = self.size as f32 / CANVAS;
        let sc = |v: i16| (v as f32 * k).round() as i32;
        let p = f.pose;
        // Auto renders exactly like Keyboard.
        let norm = |m: PropMode| if m == PropMode::Auto { PropMode::Keyboard } else { m };
        let prop = norm(p.prop);
        let prev_prop = if p.transition > 0 { norm(p.prev_prop) } else { prop };
        let shows = |m: PropMode| prop == m || prev_prop == m;
        let kb = shows(PropMode::Keyboard);
        let drive = shows(PropMode::Driving);
        let pad = shows(PropMode::Gamepad);
        let key_pressed = p.key_pressed && kb;
        let mut buttons = if kb { p.buttons } else { 0 };
        if key_pressed {
            // These fingers are already pressed while the hand is down.
            buttons &= !(Button::A.bit() | Button::D.bit() | Button::Shift.bit() | Button::S.bit());
        }
        let mut glow = [0; BUTTONS];
        if kb {
            for (g, &v) in glow.iter_mut().zip(&p.glow) {
                // Glow is fully opaque from this step on.
                *g = v.min(GLOW_FULL);
            }
        }
        let yawn = p.yawn && !p.sleeping;
        Resolved {
            sleeping: p.sleeping,
            eyes: if p.sleeping { Eyes::Closed } else { p.eyes },
            mouth: if p.sleeping || yawn { 0 } else { p.mouth.min(3) },
            yawn,
            sweat: p.sweat && !p.sleeping,
            key_pressed,
            breath: sc(p.breath),
            sway: sc(p.sway),
            mx: if kb { sc(p.mouse_x) } else { 0 },
            my: if kb { sc(p.mouse_y) } else { 0 },
            buttons,
            glow,
            prop,
            prev_prop,
            transition: p.transition,
            steer: if drive { p.steer } else { 0 },
            sx: if pad { sc(p.stick_x as i16) } else { 0 },
            sy: if pad { sc(p.stick_y as i16) } else { 0 },
            pad_lit: pad && p.pad_lit,
            backdrop: f.backdrop,
            mic_indicator: f.mic_indicator,
        }
    }

    /// Composite the frame if the visual state changed. Returns true when redrawn.
    #[cfg(test)]
    pub fn render(&mut self, frame: &Frame) -> bool {
        self.render_with(frame, None)
    }

    pub fn render_with(&mut self, frame: &Frame, bg: Option<&crate::backdrop::Backdrop>) -> bool {
        let r = self.resolve(frame);
        if self.last == Some(r) {
            return false;
        }
        self.last = Some(r);
        if r.transition > 0 {
            self.ensure(Some(r.prop), false);
            self.ensure(Some(r.prev_prop), false);
            self.loaded = None;
        } else if self.loaded != Some(r.prop) {
            self.ensure(Some(r.prop), false);
            self.release_unused(r.prop);
            self.scratch = Vec::new();
            self.loaded = Some(r.prop);
        }
        let size = self.size as i32;
        // Isolate the character layer while the background animates, and during
        // transitions over an opaque backdrop so the light sweep stays on the character.
        let opaque_under = r.backdrop.rgb().is_some() || bg.is_some_and(|b| b.has_background());
        let cache = bg.is_some_and(|b| b.animated()) || (r.transition > 0 && opaque_under);
        match bg {
            // A background that covers the whole buffer makes clearing it redundant.
            Some(bg) if bg.covers(self.buffer.len()) => bg.paint_background(&mut self.buffer),
            _ => {
                let fill = match r.backdrop.rgb() {
                    Some([red, g, b]) => 0xFF00_0000 | ((red as u32) << 16) | ((g as u32) << 8) | b as u32,
                    None => 0,
                };
                self.buffer.fill(fill);
                if let Some(bg) = bg {
                    if bg.has_background() {
                        bg.paint_background(&mut self.buffer);
                    }
                }
            }
        }
        if cache {
            if self.cached == Some(r) {
                blend(&mut self.buffer, &self.layer_cache, 255);
                self.finish(bg, &r);
                return true;
            }
            self.layer_cache.clear();
            self.layer_cache.resize(self.buffer.len(), 0);
            std::mem::swap(&mut self.buffer, &mut self.layer_cache);
        } else if !self.layer_cache.is_empty() {
            self.layer_cache = Vec::new();
            self.cached = None;
        }
        let k = self.size as f32 / CANVAS;
        let sprites = &self.sprites;
        let buf = &mut self.buffer;
        let get = |l: Layer| sprites[l as usize].as_ref();
        let put = |buf: &mut [u32], l: Layer, x: i32, y: i32| {
            if let Some(s) = get(l) {
                blit(buf, size, s, x, y);
            }
        };
        let (bx, by) = (r.sway, r.breath);

        if r.sleeping {
            put(buf, Layer::Sleep, bx, by);
        } else {
            put(buf, Layer::Body, bx, by);
            let eyes = match r.eyes {
                Eyes::Open => Layer::EyesOpen,
                Eyes::Half => Layer::EyesHalf,
                Eyes::Closed => Layer::EyesClosed,
                Eyes::Left => Layer::EyesLeft,
                Eyes::Right => Layer::EyesRight,
                Eyes::Focus => Layer::EyesFocus,
            };
            put(buf, eyes, bx, by);
            let mouth = if r.yawn {
                Layer::MouthYawn
            } else {
                [Layer::Mouth0, Layer::Mouth1, Layer::Mouth2, Layer::Mouth3][r.mouth as usize]
            };
            put(buf, mouth, bx, by);
            put(buf, Layer::Accessory, bx, by);
            if r.sweat {
                put(buf, Layer::Sweat, bx, by);
            }
        }

        let desk = |buf: &mut [u32], prop: PropMode| {
            if matches!(prop, PropMode::Driving | PropMode::Gamepad) {
                put(buf, Layer::WristCover, bx, by);
                put(buf, Layer::DeskClean, 0, 0);
            } else {
                put(buf, Layer::Desk, 0, 0);
            }
        };
        desk(buf, r.prop);
        let scene = |buf: &mut [u32], prop: PropMode, oy: i32| {
            match prop {
                PropMode::Driving => {
                    put(buf, Layer::DriveArms, 0, oy);
                    put(buf, Layer::WheelBase, 0, oy);
                    let (cx, cy) = (512.0 * k, 836.0 * k);
                    for l in [Layer::Wheel, Layer::DriveHands] {
                        if let Some(s) = get(l) {
                            if r.steer == 0 {
                                blit(buf, size, s, 0, oy);
                            } else {
                                blit_rotated(buf, size, s, cx, cy, r.steer as f32, oy);
                            }
                        }
                    }
                }
                PropMode::Gamepad => {
                    let bob = if r.pad_lit { (2.0 * k).round() as i32 } else { 0 };
                    put(buf, Layer::PadArms, 0, oy);
                    put(buf, Layer::Pad, 0, oy + bob);
                    put(buf, Layer::PadSticks, r.sx, oy + bob + r.sy);
                    if r.pad_lit {
                        put(buf, Layer::PadLit, 0, oy + bob);
                    }
                    put(buf, Layer::PadHands, 0, oy + bob);
                }
                PropMode::Keyboard | PropMode::Auto => {
                    put(buf, Layer::Keyboard, 0, oy);
                    put(buf, Layer::Mouse, r.mx, r.my + oy);
                    let lit = |b: Button| {
                        let g = r.glow[b as usize].min(GLOW_STEPS) as u32;
                        (g * 255 * 8 / (GLOW_STEPS as u32 * 5)).min(255)
                    };
                    for b in Button::ALL {
                        let a = lit(b);
                        if a > 0 {
                            let mouse = b.bit() & Button::MOUSE_MASK != 0;
                            let (ox, my) = if mouse { (r.mx, r.my) } else { (0, 0) };
                            if let Some(s) = get(LIT[b as usize]) {
                                blit_faded(buf, size, s, ox, my + oy, a);
                            }
                        }
                    }
                    put(buf, if r.key_pressed { Layer::HandKeyboardPress } else { Layer::HandKeyboard }, 0, oy);
                    let on = |mask: u8| r.buttons & mask != 0;
                    let pick = |down: bool, rest: Layer, press: Layer| if down { press } else { rest };
                    put(buf, pick(r.key_pressed || on(Button::A.bit()), Layer::FingerA, Layer::FingerAPress), 0, oy);
                    let middle = if on(Button::W.bit()) {
                        Layer::FingerWsPress
                    } else if on(Button::S.bit()) || r.key_pressed {
                        Layer::FingerSPress
                    } else {
                        Layer::FingerWs
                    };
                    put(buf, middle, 0, oy);
                    put(buf, pick(r.key_pressed || on(Button::D.bit()), Layer::FingerD, Layer::FingerDPress), 0, oy);
                    put(buf, pick(on(Button::Space.bit()), Layer::FingerSpace, Layer::FingerSpacePress), 0, oy);
                    put(buf, pick(r.key_pressed || on(Button::Shift.bit()), Layer::FingerShift, Layer::FingerShiftPress), 0, oy);
                    put(buf, Layer::HandMouse, r.mx, r.my + oy);
                    put(buf, pick(on(Button::MouseLeft.bit()), Layer::FingerLeft, Layer::FingerLeftPress), r.mx, r.my + oy);
                    put(buf, pick(on(Button::MouseRight.bit()), Layer::FingerRight, Layer::FingerRightPress), r.mx, r.my + oy);
                }
            }
        };

        if r.transition == 0 {
            scene(buf, r.prop, 0);
        } else {
            // Old props sink away while the new ones rise in with a small overshoot.
            let t = r.transition as f32 / TRANSITION_STEPS as f32;
            let drop = 90.0 * k;
            let out_t = (t / 0.5).min(1.0);
            let in_t = ((t - 0.3) / 0.7).clamp(0.0, 1.0);
            let scratch = &mut self.scratch;
            scratch.resize(buf.len(), 0);
            if out_t < 1.0 {
                scratch.fill(0);
                scene(scratch, r.prev_prop, (drop * out_t * out_t) as i32);
                blend(buf, scratch, ((1.0 - out_t) * 255.0) as u32);
            }
            if in_t > 0.0 {
                let c = 1.7;
                let u = in_t - 1.0;
                let ease = 1.0 + (c + 1.0) * u * u * u + c * u * u;
                scratch.fill(0);
                scene(scratch, r.prop, (drop * (1.0 - ease)) as i32);
                blend(buf, scratch, ((in_t * 2.0).min(1.0) * 255.0) as u32);
            }
            sweep(buf, size, t);
        }

        if cache {
            std::mem::swap(&mut self.buffer, &mut self.layer_cache);
            self.cached = Some(r);
            blend(&mut self.buffer, &self.layer_cache, 255);
        }
        self.finish(bg, &r);
        true
    }

    fn finish(&mut self, bg: Option<&crate::backdrop::Backdrop>, r: &Resolved) {
        if let Some(bg) = bg {
            // Keep the character and desk inside the frame.
            let outside = match r.backdrop.rgb() {
                Some([red, g, b]) if !bg.covers(self.buffer.len()) => {
                    0xFF00_0000 | ((red as u32) << 16) | ((g as u32) << 8) | b as u32
                }
                _ => 0,
            };
            bg.clip_to_border(&mut self.buffer, outside);
            bg.paint_border(&mut self.buffer);
        }
        if r.mic_indicator {
            draw_indicator(&mut self.buffer, self.size as i32);
        }
    }

    pub fn pixels(&self) -> &[u32] {
        &self.buffer
    }
}

fn blend(dst: &mut [u32], src: &[u32], alpha: u32) {
    if alpha == 0 {
        return;
    }
    if alpha >= 255 {
        for (d, &p) in dst.iter_mut().zip(src) {
            if p != 0 {
                *d = over(*d, p);
            }
        }
        return;
    }
    for (d, &p) in dst.iter_mut().zip(src) {
        if p != 0 {
            *d = over(*d, fade(p, alpha));
        }
    }
}

/// A gold light sweep across the desk during mode transitions.
fn sweep(buf: &mut [u32], size: i32, t: f32) {
    let s = size as f32;
    let y0 = (s * 0.66) as i32;
    let y1 = (s * 0.99) as i32;
    let center = -0.2 * s + t * 1.4 * s;
    let half = (s * 0.06).max(2.0);
    let strength = (t * std::f32::consts::PI).sin();
    for y in y0..y1.min(size) {
        let cx = center + (y - y0) as f32 * 0.4;
        let xa = ((cx - half) as i32).max(0);
        let xb = ((cx + half) as i32).min(size);
        for x in xa..xb {
            let i = (y * size + x) as usize;
            let d = buf[i];
            if d >> 24 < 200 {
                continue;
            }
            let f = 1.0 - ((x as f32 - cx).abs() / half);
            let a = (f * strength * 150.0) as u32;
            if a == 0 {
                continue;
            }
            let src = (a << 24) | (mul8(0xF0, a) << 16) | (mul8(0xD0, a) << 8) | mul8(0x70, a);
            buf[i] = over(d, src);
        }
    }
}

fn draw_indicator(buf: &mut [u32], size: i32) {
    let radius = (size as f32 * 0.022).max(3.0);
    let cx = size as f32 - radius * 2.0;
    let cy = radius * 2.0;
    let outer = radius + 1.5;
    let x0 = (cx - outer).floor().max(0.0) as i32;
    let x1 = ((cx + outer).ceil() as i32).min(size);
    let y0 = (cy - outer).floor().max(0.0) as i32;
    let y1 = ((cy + outer).ceil() as i32).min(size);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let cov = (outer - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let inner = (radius - d).clamp(0.0, 1.0);
            let mix = |o: f32, i: f32| o + (i - o) * inner;
            let a = (cov * 255.0) as u32;
            let r = mul8(mix(40.0, 222.0) as u32, a);
            let g = mul8(mix(34.0, 178.0) as u32, a);
            let b = mul8(mix(30.0, 72.0) as u32, a);
            let src = (a << 24) | (r << 16) | (g << 8) | b;
            let i = (y * size + x) as usize;
            buf[i] = over(buf[i], src);
        }
    }
}

/// Adaptive frame scheduling: up to `max_fps` while animating, `idle_fps` otherwise.
#[derive(Debug, Clone, Copy)]
pub struct Scheduler {
    pub max_fps: u32,
    pub idle_fps: u32,
}

impl Scheduler {
    pub fn interval(&self, busy: bool, visible: bool) -> Duration {
        let fps = if !visible {
            2
        } else if busy {
            self.max_fps.clamp(1, 60)
        } else {
            self.idle_fps.clamp(1, self.max_fps.clamp(1, 60))
        };
        Duration::from_secs_f64(1.0 / fps as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scale a full-canvas RGBA image to `size`x`size` premultiplied BGRA, cropped to content.
    fn reference_sprite(img: &Rgba, size: u32) -> (i32, i32, i32, i32, Vec<u32>) {
        let (sw, sh) = (img.width as usize, img.height as usize);
        let mut minx = sw;
        let mut miny = sh;
        let mut maxx = 0;
        let mut maxy = 0;
        for y in 0..sh {
            let row = &img.data[y * sw * 4..(y + 1) * sw * 4];
            for x in 0..sw {
                if row[x * 4 + 3] != 0 {
                    minx = minx.min(x);
                    maxx = maxx.max(x + 1);
                    miny = miny.min(y);
                    maxy = maxy.max(y + 1);
                }
            }
        }
        if minx >= maxx || miny >= maxy {
            return (0, 0, 0, 0, Vec::new());
        }

        let sx = sw as f32 / size as f32;
        let sy = sh as f32 / size as f32;
        let dx0 = ((minx as f32 / sx).floor() as i32 - 1).max(0);
        let dy0 = ((miny as f32 / sy).floor() as i32 - 1).max(0);
        let dx1 = ((maxx as f32 / sx).ceil() as i32 + 1).min(size as i32);
        let dy1 = ((maxy as f32 / sy).ceil() as i32 + 1).min(size as i32);
        let w = dx1 - dx0;
        let h = dy1 - dy0;
        let mut px = vec![0u32; (w * h) as usize];

        let sample = |x: usize, y: usize| -> [f32; 4] {
            let i = (y * sw + x) * 4;
            let a = img.data[i + 3] as f32;
            if a == 0.0 {
                return [0.0; 4];
            }
            let k = a / 255.0;
            [
                img.data[i] as f32 * k,
                img.data[i + 1] as f32 * k,
                img.data[i + 2] as f32 * k,
                a,
            ]
        };

        let downscale = sx > 1.0 || sy > 1.0;
        for oy in 0..h {
            let ty = (dy0 + oy) as f32;
            for ox in 0..w {
                let tx = (dx0 + ox) as f32;
                let acc = if downscale {
                    let x0 = tx * sx;
                    let x1 = (tx + 1.0) * sx;
                    let y0 = ty * sy;
                    let y1 = (ty + 1.0) * sy;
                    let ix0 = x0.floor() as usize;
                    let ix1 = (x1.ceil() as usize).min(sw);
                    let iy0 = y0.floor() as usize;
                    let iy1 = (y1.ceil() as usize).min(sh);
                    let mut acc = [0.0f32; 4];
                    let mut total = 0.0;
                    for yy in iy0..iy1 {
                        let wy = (y1.min(yy as f32 + 1.0) - y0.max(yy as f32)).max(0.0);
                        for xx in ix0..ix1 {
                            let wgt = wy * (x1.min(xx as f32 + 1.0) - x0.max(xx as f32)).max(0.0);
                            total += wgt;
                            let s = sample(xx, yy);
                            acc[0] += s[0] * wgt;
                            acc[1] += s[1] * wgt;
                            acc[2] += s[2] * wgt;
                            acc[3] += s[3] * wgt;
                        }
                    }
                    if total > 0.0 {
                        for c in &mut acc {
                            *c /= total;
                        }
                    }
                    acc
                } else {
                    let fx = ((tx + 0.5) * sx - 0.5).clamp(0.0, (sw - 1) as f32);
                    let fy = ((ty + 0.5) * sy - 0.5).clamp(0.0, (sh - 1) as f32);
                    let x0 = fx as usize;
                    let y0 = fy as usize;
                    let x1 = (x0 + 1).min(sw - 1);
                    let y1 = (y0 + 1).min(sh - 1);
                    let ax = fx - x0 as f32;
                    let ay = fy - y0 as f32;
                    let (a, b, c, d) = (sample(x0, y0), sample(x1, y0), sample(x0, y1), sample(x1, y1));
                    let mut out = [0.0; 4];
                    for i in 0..4 {
                        let top = a[i] + (b[i] - a[i]) * ax;
                        let bot = c[i] + (d[i] - c[i]) * ax;
                        out[i] = top + (bot - top) * ay;
                    }
                    out
                };
                let a = acc[3].round().clamp(0.0, 255.0) as u32;
                if a == 0 {
                    continue;
                }
                let r = (acc[0].round().clamp(0.0, 255.0) as u32).min(a);
                let g = (acc[1].round().clamp(0.0, 255.0) as u32).min(a);
                let b = (acc[2].round().clamp(0.0, 255.0) as u32).min(a);
                px[(oy * w + ox) as usize] = (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
        (dx0, dy0, w, h, px)
    }

    fn dense(s: &Sprite) -> Vec<u32> {
        let mut out = Vec::with_capacity((s.w * s.h) as usize);
        for y in 0..s.h {
            for x in 0..s.w {
                out.push(s.at(x, y));
            }
        }
        out
    }

    #[test]
    fn sprite_builder_matches_reference() {
        let (w, h) = (97u32, 83u32);
        let mut data = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as i32 - 45, y as i32 - 40);
                let d = dx * dx + dy * dy;
                if d < 900 && (x + y) % 11 != 0 {
                    let i = ((y * w + x) * 4) as usize;
                    data[i..i + 4].copy_from_slice(&[(x * 7) as u8, (y * 5) as u8, (x ^ y) as u8, (255 - d / 4) as u8]);
                }
            }
        }
        let img = Rgba { width: w, height: h, data };
        for size in [1, 16, 40, 90, 97, 150, 211] {
            let s = build_sprite(&img, size);
            let (x, y, rw, rh, px) = reference_sprite(&img, size);
            assert_eq!((s.x, s.y, s.w, s.h), (x, y, rw, rh), "size {size}");
            assert_eq!(dense(&s), px, "size {size}");
        }
        let body = decode_png(LAYERS[Layer::Body as usize].2).unwrap();
        let s = build_sprite(&body, 120);
        assert_eq!(dense(&s), reference_sprite(&body, 120).4);
        assert!(s.px.len() < (s.w * s.h) as usize);
    }

    #[test]
    fn fast_pixel_helpers_are_exact() {
        for i in 0..200_000 {
            let v = i as f32 * 0.00137 - 3.0;
            assert_eq!(round_byte(v), v.round().clamp(0.0, 255.0) as u32, "{v}");
        }
        for i in 0..256 {
            for v in [i as f32 + 0.5, f32::from_bits((i as f32 + 0.5).to_bits() - 1)] {
                assert_eq!(round_byte(v), v.round().clamp(0.0, 255.0) as u32, "{v}");
            }
        }
        assert_eq!(round_byte(f32::NAN), 0);
        for k in 0..=255 {
            for c in (0..=255u32).step_by(3) {
                let p = (c << 24) | ((255 - c) << 16) | ((c / 2) << 8) | (c ^ 0x5A);
                let f = |sh: u32| mul8((p >> sh) & 0xFF, k) << sh;
                assert_eq!(fade(p, k), f(24) | f(16) | f(8) | f(0));
            }
        }
        for i in -2000..2000 {
            let v = i as f32 * 0.173;
            assert_eq!(floor_i32(v), v.floor() as i32);
        }
    }

    #[test]
    fn clipped_blit_matches_reference() {
        let body = decode_png(LAYERS[Layer::Body as usize].2).unwrap();
        let size = 64;
        let s = build_sprite(&body, size as u32);
        let px = dense(&s);
        for (ox, oy) in [(0, 0), (-20, 7), (25, -30), (70, 0)] {
            let mut a = vec![0xFF20_4060u32; (size * size) as usize];
            let mut b = a.clone();
            blit_faded(&mut a, size, &s, ox, oy, 100);
            for y in 0..s.h {
                for x in 0..s.w {
                    let (dx, dy) = (s.x + ox + x, s.y + oy + y);
                    let p = px[(y * s.w + x) as usize];
                    if p != 0 && (0..size).contains(&dx) && (0..size).contains(&dy) {
                        let i = (dy * size + dx) as usize;
                        b[i] = over(b[i], fade(p, 100));
                    }
                }
            }
            assert_eq!(a, b);
        }
    }

    #[test]
    fn animated_background_reuses_layer_cache() {
        let size = 96;
        let mut bg = crate::backdrop::Backdrop::new();
        bg.configure(crate::backdrop::BackgroundKind::Grid, "", 0.2, crate::backdrop::BorderStyle::Classic, size);
        let mut r = Renderer::new(size);
        let f = Frame { pose: Pose::default(), backdrop: Backdrop::Green, mic_indicator: true };
        assert!(r.render_with(&f, Some(&bg)));
        let first = r.pixels().to_vec();
        r.invalidate();
        assert!(r.render_with(&f, Some(&bg)));
        assert_eq!(first, r.pixels());
        let mut fresh = Renderer::new(size);
        fresh.render_with(&f, Some(&bg));
        assert_eq!(first, fresh.pixels());
    }

    #[test]
    fn invisible_state_changes_do_not_redraw() {
        let mut r = Renderer::new(96);
        let mut f = Frame { pose: Pose::default(), backdrop: Backdrop::Transparent, mic_indicator: false };
        f.pose.glow[0] = GLOW_FULL;
        f.pose.key_pressed = true;
        assert!(r.render(&f));
        f.pose.glow[0] = GLOW_STEPS;
        f.pose.buttons = Button::A.bit() | Button::S.bit();
        f.pose.steer = 10;
        f.pose.pad_lit = true;
        assert!(!r.render(&f));
        let g = GLOW_FULL as u32;
        assert!((g * 255 * 8 / (GLOW_STEPS as u32 * 5)) >= 255);
    }

    #[test]
    fn mouse_range_parsing() {
        assert_eq!(parse_mouse_range(""), 24.0);
        assert_eq!(parse_mouse_range("mouse_range = 40"), 40.0);
        assert_eq!(parse_mouse_range("[mouse]\nmouse_range = 48.5"), 48.5);
        assert_eq!(parse_mouse_range("[mouse]\nmouse_range = \"30px\""), 30.0);
        assert_eq!(parse_mouse_range("broken [[[\nmouse_range = 12 # c"), 12.0);
        assert_eq!(parse_mouse_range("mouse_range = -5"), 24.0);
        assert_eq!(parse_mouse_range("other = 3"), 24.0);
    }

    #[test]
    fn layers_are_indexed_in_order() {
        for (i, (l, _, _)) in LAYERS.iter().enumerate() {
            assert_eq!(*l as usize, i);
        }
    }

    #[test]
    fn premultiplied_blend() {
        assert_eq!(over(0, 0x8040_2010), 0x8040_2010);
        assert_eq!(over(0xFF00_0000, 0xFFFF_FFFF), 0xFFFF_FFFF);
        let out = over(0xFFFF_FFFF, 0x8000_0000);
        assert_eq!(out >> 24, 0xFF);
        assert!((0x7E..=0x80).contains(&(out & 0xFF)));
    }

    #[test]
    fn redraws_only_on_change() {
        let mut r = Renderer::new(128);
        let mut f = Frame { pose: Pose::default(), backdrop: Backdrop::Transparent, mic_indicator: false };
        assert!(r.render(&f));
        assert!(!r.render(&f));
        assert!(r.pixels().iter().any(|p| p >> 24 != 0));
        for &p in r.pixels() {
            let a = p >> 24;
            assert!(((p >> 16) & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && (p & 0xFF) <= a);
        }
        f.pose.mouth = 2;
        assert!(r.render(&f));
        f.backdrop = Backdrop::Green;
        assert!(r.render(&f));
        assert_eq!(r.pixels()[0], 0xFF00_FF00);
    }

    #[test]
    fn click_effects_render() {
        let mut r = Renderer::new(256);
        let mut f = Frame { pose: Pose::default(), backdrop: Backdrop::Transparent, mic_indicator: false };
        r.render(&f);
        let before = r.pixels().to_vec();
        f.pose.buttons = Button::MOUSE_MASK | Button::KEY_MASK;
        f.pose.glow = [GLOW_STEPS; BUTTONS];
        assert!(r.render(&f));
        assert_ne!(before, r.pixels());
        for &p in r.pixels() {
            let a = p >> 24;
            assert!(((p >> 16) & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && (p & 0xFF) <= a);
        }
    }

    #[test]
    fn props_and_transitions_render() {
        let mut r = Renderer::new(160);
        let mut f = Frame { pose: Pose::default(), backdrop: Backdrop::Transparent, mic_indicator: false };
        r.render(&f);
        let kb = r.pixels().to_vec();
        f.pose.prop = PropMode::Driving;
        f.pose.prev_prop = PropMode::Keyboard;
        f.pose.transition = TRANSITION_STEPS / 2;
        assert!(r.render(&f));
        f.pose.transition = 0;
        f.pose.steer = 20;
        assert!(r.render(&f));
        assert_ne!(kb, r.pixels());
        assert!(r.sprites[Layer::Keyboard as usize].is_none());
        f.pose.prop = PropMode::Gamepad;
        f.pose.pad_lit = true;
        f.pose.stick_x = 8;
        assert!(r.render(&f));
        for &p in r.pixels() {
            let a = p >> 24;
            assert!(((p >> 16) & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && (p & 0xFF) <= a);
        }
    }

    #[test]
    fn characters_and_skins_render() {
        let all = crate::characters::list();
        let other = all.iter().find(|c| c.id != crate::characters::DEFAULT_CHARACTER).unwrap();
        let mut r = Renderer::with_pack(128, crate::characters::load(&other.id), Skin::Original);
        let mut f = Frame { pose: Pose::default(), backdrop: Backdrop::Transparent, mic_indicator: false };
        r.render(&f);
        let before = r.pixels().to_vec();
        f.pose.sleeping = true;
        r.render(&f);
        assert!(r.sprites[Layer::Sleep as usize].as_ref().unwrap().w > 0);
        f.pose.sleeping = false;
        r.set_character(crate::characters::load(&other.id), Skin::Crimson);
        r.render(&f);
        assert_ne!(before, r.pixels());
    }

    #[test]
    fn scheduler_rates() {
        let s = Scheduler { max_fps: 120, idle_fps: 8 };
        assert!(s.interval(true, true) >= Duration::from_micros(16_600));
        assert_eq!(s.interval(false, true), Duration::from_millis(125));
        assert_eq!(s.interval(true, false), Duration::from_millis(500));
    }
}
