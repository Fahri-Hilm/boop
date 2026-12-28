//! Sprite compositing and adaptive frame scheduling.

use std::time::Duration;

use crate::animation::{Eyes, Pose, GLOW_STEPS};
use crate::config::Backdrop;
use crate::input::Button;

pub const CANVAS: f32 = 1024.0;
pub const DEFAULT_MOUSE_RANGE: f32 = 24.0;

macro_rules! layer {
    ($name:literal) => {
        include_bytes!(concat!("../assets/characters/fj/", $name, ".png")) as &'static [u8]
    };
}

pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const CHARACTER_TOML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/character.toml"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum Layer {
    Body,
    EyesOpen,
    EyesHalf,
    EyesClosed,
    Mouth0,
    Mouth1,
    Mouth2,
    Mouth3,
    Sleep,
    Desk,
    Keyboard,
    HandKeyboard,
    HandKeyboardPress,
    Mouse,
    HandMouse,
    FingerA,
    FingerAPress,
    FingerWs,
    FingerWsPress,
    FingerD,
    FingerDPress,
    FingerLeft,
    FingerLeftPress,
    FingerRight,
    FingerRightPress,
    KeyW,
    KeyA,
    KeyS,
    KeyD,
}

const LAYERS: [(Layer, &[u8]); 29] = [
    (Layer::Body, layer!("body")),
    (Layer::EyesOpen, layer!("eyes_open")),
    (Layer::EyesHalf, layer!("eyes_half")),
    (Layer::EyesClosed, layer!("eyes_closed")),
    (Layer::Mouth0, layer!("mouth_0")),
    (Layer::Mouth1, layer!("mouth_1")),
    (Layer::Mouth2, layer!("mouth_2")),
    (Layer::Mouth3, layer!("mouth_3")),
    (Layer::Sleep, layer!("sleep")),
    (Layer::Desk, layer!("desk")),
    (Layer::Keyboard, layer!("keyboard")),
    (Layer::HandKeyboard, layer!("hand_keyboard")),
    (Layer::HandKeyboardPress, layer!("hand_keyboard_press")),
    (Layer::Mouse, layer!("mouse")),
    (Layer::HandMouse, layer!("hand_mouse")),
    (Layer::FingerA, layer!("finger_a")),
    (Layer::FingerAPress, layer!("finger_a_press")),
    (Layer::FingerWs, layer!("finger_ws")),
    (Layer::FingerWsPress, layer!("finger_ws_press")),
    (Layer::FingerD, layer!("finger_d")),
    (Layer::FingerDPress, layer!("finger_d_press")),
    (Layer::FingerLeft, layer!("finger_left")),
    (Layer::FingerLeftPress, layer!("finger_left_press")),
    (Layer::FingerRight, layer!("finger_right")),
    (Layer::FingerRightPress, layer!("finger_right_press")),
    (Layer::KeyW, layer!("key_w_lit")),
    (Layer::KeyA, layer!("key_a_lit")),
    (Layer::KeyS, layer!("key_s_lit")),
    (Layer::KeyD, layer!("key_d_lit")),
];

/// Glow centres in canvas pixels, indexed by `Button`.
const GLOW_AT: [(f32, f32); 6] = [
    (734.0, 918.0),
    (790.0, 932.0),
    (356.0, 904.0),
    (310.0, 904.0),
    (356.0, 938.0),
    (404.0, 904.0),
];

pub fn mouse_range() -> f32 {
    parse_mouse_range(&String::from_utf8_lossy(CHARACTER_TOML))
}

/// Leniently extract `mouse_range` from character metadata.
pub fn parse_mouse_range(text: &str) -> f32 {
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

    let parsed = toml::from_str::<toml::Value>(text).ok().and_then(|v| find(&v));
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
    let data = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return Err("unsupported indexed png".into()),
    };
    Ok(Rgba {
        width: info.width,
        height: info.height,
        data,
    })
}

/// Premultiplied BGRA sprite cropped to its visible bounds.
#[derive(Default, Clone)]
struct Sprite {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    px: Vec<u32>,
}

#[inline]
fn mul8(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

/// Scale a full-canvas RGBA image to `size`x`size` premultiplied BGRA, cropped to content.
fn build_sprite(img: &Rgba, size: u32) -> Sprite {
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
    Sprite { x: dx0, y: dy0, w, h, px }
}

/// Resize an RGBA image to a square premultiplied BGRA buffer (used for icons).
pub fn scale_icon(img: &Rgba, size: u32) -> Vec<u32> {
    let sprite = build_sprite(img, size);
    let mut out = vec![0u32; (size * size) as usize];
    blit(&mut out, size as i32, &sprite, 0, 0);
    out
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

fn blit(dst: &mut [u32], size: i32, s: &Sprite, ox: i32, oy: i32) {
    let x0 = s.x + ox;
    let y0 = s.y + oy;
    let cx0 = x0.max(0);
    let cy0 = y0.max(0);
    let cx1 = (x0 + s.w).min(size);
    let cy1 = (y0 + s.h).min(size);
    if cx0 >= cx1 || cy0 >= cy1 {
        return;
    }
    for y in cy0..cy1 {
        let srow = ((y - y0) * s.w + (cx0 - x0)) as usize;
        let drow = (y * size + cx0) as usize;
        let n = (cx1 - cx0) as usize;
        let src = &s.px[srow..srow + n];
        let out = &mut dst[drow..drow + n];
        for (d, &p) in out.iter_mut().zip(src) {
            if p != 0 {
                *d = over(*d, p);
            }
        }
    }
}

fn blit_faded(dst: &mut [u32], size: i32, s: &Sprite, ox: i32, oy: i32, alpha: u32) {
    let x0 = s.x + ox;
    let y0 = s.y + oy;
    for y in y0.max(0)..(y0 + s.h).min(size) {
        for x in x0.max(0)..(x0 + s.w).min(size) {
            let p = s.px[((y - y0) * s.w + (x - x0)) as usize];
            if p == 0 {
                continue;
            }
            let c = |sh: u32| mul8((p >> sh) & 0xFF, alpha) << sh;
            let src = c(24) | c(16) | c(8) | c(0);
            let i = (y * size + x) as usize;
            dst[i] = over(dst[i], src);
        }
    }
}

/// Soft additive glow with an expanding ring while the press is fresh.
fn draw_glow(buf: &mut [u32], size: i32, cx: f32, cy: f32, radius: f32, strength: f32, color: [f32; 3]) {
    let outer = radius * 1.5;
    let ring = radius * (1.5 - 0.7 * strength);
    let ring_w = (radius * 0.12).max(0.8);
    let x0 = (cx - outer).floor().max(0.0) as i32;
    let x1 = ((cx + outer).ceil() as i32).min(size);
    let y0 = (cy - outer).floor().max(0.0) as i32;
    let y1 = ((cy + outer).ceil() as i32).min(size);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let core = (1.0 - d / radius).max(0.0);
            let halo = core * core * 0.85;
            let edge = (1.0 - (d - ring).abs() / ring_w).max(0.0) * 0.55;
            let k = ((halo + edge) * strength).min(1.0);
            if k <= 0.004 {
                continue;
            }
            let i = (y * size + x) as usize;
            let p = buf[i];
            let add = |sh: u32, c: f32| (((p >> sh) & 0xFF) as f32 + c * k).min(255.0) as u32;
            let a = add(24, 255.0);
            let r = add(16, color[0]).min(a);
            let g = add(8, color[1]).min(a);
            let b = add(0, color[2]).min(a);
            buf[i] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub pose: Pose,
    pub backdrop: Backdrop,
    pub mic_indicator: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Resolved {
    sleeping: bool,
    eyes: Eyes,
    mouth: u8,
    key_pressed: bool,
    breath: i32,
    mx: i32,
    my: i32,
    buttons: u8,
    glow: [u8; 6],
    backdrop: Backdrop,
    mic_indicator: bool,
}

pub struct Renderer {
    size: u32,
    sprites: Vec<Sprite>,
    buffer: Vec<u32>,
    last: Option<Resolved>,
}

impl Renderer {
    pub fn new(size: u32) -> Self {
        let mut r = Self {
            size: 0,
            sprites: Vec::new(),
            buffer: Vec::new(),
            last: None,
        };
        r.resize(size);
        r
    }

    pub fn resize(&mut self, size: u32) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.sprites = LAYERS
            .iter()
            .map(|(layer, bytes)| match decode_png(bytes) {
                Ok(img) => build_sprite(&img, size),
                Err(e) => {
                    tracing::error!("failed to decode layer {:?}: {}", layer, e);
                    Sprite::default()
                }
            })
            .collect();
        self.buffer = vec![0; (size * size) as usize];
        self.last = None;
    }

    pub fn invalidate(&mut self) {
        self.last = None;
    }

    fn resolve(&self, f: &Frame) -> Resolved {
        let k = self.size as f32 / CANVAS;
        let sc = |v: i16| (v as f32 * k).round() as i32;
        let p = f.pose;
        Resolved {
            sleeping: p.sleeping,
            eyes: if p.sleeping { Eyes::Closed } else { p.eyes },
            mouth: if p.sleeping { 0 } else { p.mouth.min(3) },
            key_pressed: p.key_pressed,
            breath: sc(p.breath),
            mx: sc(p.mouse_x),
            my: sc(p.mouse_y),
            buttons: p.buttons,
            glow: p.glow,
            backdrop: f.backdrop,
            mic_indicator: f.mic_indicator,
        }
    }

    /// Composite the frame if the visual state changed. Returns true when redrawn.
    pub fn render(&mut self, frame: &Frame) -> bool {
        let r = self.resolve(frame);
        if self.last == Some(r) {
            return false;
        }
        self.last = Some(r);
        let fill = match r.backdrop.rgb() {
            Some([red, g, b]) => 0xFF00_0000 | ((red as u32) << 16) | ((g as u32) << 8) | b as u32,
            None => 0,
        };
        self.buffer.fill(fill);
        let size = self.size as i32;
        let sprites = &self.sprites;
        let buf = &mut self.buffer;
        let mut draw = |l: Layer, x: i32, y: i32| blit(buf, size, &sprites[l as usize], x, y);

        if r.sleeping {
            draw(Layer::Sleep, 0, r.breath);
        } else {
            draw(Layer::Body, 0, r.breath);
            let eyes = match r.eyes {
                Eyes::Open => Layer::EyesOpen,
                Eyes::Half => Layer::EyesHalf,
                Eyes::Closed => Layer::EyesClosed,
            };
            draw(eyes, 0, r.breath);
            let mouth = [Layer::Mouth0, Layer::Mouth1, Layer::Mouth2, Layer::Mouth3][r.mouth as usize];
            draw(mouth, 0, r.breath);
        }
        draw(Layer::Desk, 0, 0);
        draw(Layer::Keyboard, 0, 0);
        draw(Layer::Mouse, r.mx, r.my);
        draw(if r.key_pressed { Layer::HandKeyboardPress } else { Layer::HandKeyboard }, 0, 0);
        let on = |mask: u8| r.buttons & mask != 0;
        let pick = |down: bool, rest: Layer, press: Layer| if down { press } else { rest };
        draw(pick(r.key_pressed || on(Button::A.bit()), Layer::FingerA, Layer::FingerAPress), 0, 0);
        draw(
            pick(r.key_pressed || on(Button::W.bit() | Button::S.bit()), Layer::FingerWs, Layer::FingerWsPress),
            0,
            0,
        );
        draw(pick(r.key_pressed || on(Button::D.bit()), Layer::FingerD, Layer::FingerDPress), 0, 0);
        draw(Layer::HandMouse, r.mx, r.my);
        draw(pick(on(Button::MouseLeft.bit()), Layer::FingerLeft, Layer::FingerLeftPress), r.mx, r.my);
        draw(pick(on(Button::MouseRight.bit()), Layer::FingerRight, Layer::FingerRightPress), r.mx, r.my);

        let k = size as f32 / CANVAS;
        for b in Button::ALL {
            let g = r.glow[b as usize];
            if g == 0 {
                continue;
            }
            let strength = g.min(GLOW_STEPS) as f32 / GLOW_STEPS as f32;
            let (gx, gy) = GLOW_AT[b as usize];
            let mouse = b.bit() & Button::MOUSE_MASK != 0;
            let (ox, oy) = if mouse { (r.mx as f32, r.my as f32) } else { (0.0, 0.0) };
            let color = match b {
                Button::MouseLeft => [255.0, 196.0, 70.0],
                Button::MouseRight => [90.0, 190.0, 255.0],
                _ => [255.0, 190.0, 60.0],
            };
            let radius = (if mouse { 46.0 } else { 40.0 }) * k;
            draw_glow(&mut self.buffer, size, gx * k + ox, gy * k + oy, radius.max(4.0), strength, color);
            let cap = match b {
                Button::W => Some(Layer::KeyW),
                Button::A => Some(Layer::KeyA),
                Button::S => Some(Layer::KeyS),
                Button::D => Some(Layer::KeyD),
                _ => None,
            };
            if let Some(cap) = cap {
                let alpha = ((strength * 1.6).min(1.0) * 255.0) as u32;
                blit_faded(&mut self.buffer, size, &self.sprites[cap as usize], 0, 0, alpha);
            }
        }

        if r.mic_indicator {
            draw_indicator(&mut self.buffer, size);
        }
        true
    }

    pub fn pixels(&self) -> &[u32] {
        &self.buffer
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
        for (i, (l, _)) in LAYERS.iter().enumerate() {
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
        f.pose.glow = [GLOW_STEPS; 6];
        assert!(r.render(&f));
        assert_ne!(before, r.pixels());
        for &p in r.pixels() {
            let a = p >> 24;
            assert!(((p >> 16) & 0xFF) <= a && ((p >> 8) & 0xFF) <= a && (p & 0xFF) <= a);
        }
    }

    #[test]
    fn scheduler_rates() {
        let s = Scheduler { max_fps: 120, idle_fps: 8 };
        assert!(s.interval(true, true) >= Duration::from_micros(16_600));
        assert_eq!(s.interval(false, true), Duration::from_millis(125));
        assert_eq!(s.interval(true, false), Duration::from_millis(500));
    }
}
