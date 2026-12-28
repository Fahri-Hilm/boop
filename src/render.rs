//! Software compositor with cached, scaled, premultiplied BGRA sprites.

use std::time::Duration;

use crate::animation::{Eyes, VisualState};
use crate::assets::{decode_png, RgbaImage, Sprite};
use crate::config::PerformanceConfig;

/// A cropped premultiplied BGRA sprite positioned on a square canvas.
#[derive(Debug, Clone, Default)]
pub struct Bitmap {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[inline]
fn mul255(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

impl Bitmap {
    /// Convert straight RGBA into a cropped premultiplied BGRA bitmap.
    pub fn from_rgba(img: &RgbaImage) -> Bitmap {
        let (w, h) = (img.width as usize, img.height as usize);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        for y in 0..h {
            let row = &img.pixels[y * w * 4..(y + 1) * w * 4];
            for x in 0..w {
                if row[x * 4 + 3] != 0 {
                    x0 = x0.min(x);
                    x1 = x1.max(x + 1);
                    y0 = y0.min(y);
                    y1 = y + 1;
                }
            }
        }
        if x1 <= x0 || y1 <= y0 {
            return Bitmap::default();
        }
        let (cw, ch) = (x1 - x0, y1 - y0);
        let mut bgra = Vec::with_capacity(cw * ch * 4);
        for y in y0..y1 {
            for px in img.pixels[(y * w + x0) * 4..(y * w + x1) * 4]
                .as_chunks::<4>()
                .0
            {
                let a = px[3] as u32;
                bgra.push(mul255(px[2] as u32, a) as u8);
                bgra.push(mul255(px[1] as u32, a) as u8);
                bgra.push(mul255(px[0] as u32, a) as u8);
                bgra.push(px[3]);
            }
        }
        Bitmap {
            x: x0 as i32,
            y: y0 as i32,
            width: cw as u32,
            height: ch as u32,
            bgra,
        }
    }

    #[inline]
    fn at(&self, cx: i32, cy: i32) -> [u32; 4] {
        let x = cx - self.x;
        let y = cy - self.y;
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return [0; 4];
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let p = &self.bgra[i..i + 4];
        [p[0] as u32, p[1] as u32, p[2] as u32, p[3] as u32]
    }

    /// Resample this sprite from a `src` canvas onto a `dst` canvas.
    pub fn scaled(&self, src_w: u32, src_h: u32, dst: u32) -> Bitmap {
        if self.width == 0 || self.height == 0 || dst == 0 {
            return Bitmap::default();
        }
        if src_w == dst && src_h == dst {
            return self.clone();
        }
        let sx = src_w as f32 / dst as f32;
        let sy = src_h as f32 / dst as f32;
        let dx0 = ((self.x as f32 / sx).floor() as i32).max(0);
        let dy0 = ((self.y as f32 / sy).floor() as i32).max(0);
        let dx1 = (((self.x + self.width as i32) as f32 / sx).ceil() as i32).min(dst as i32);
        let dy1 = (((self.y + self.height as i32) as f32 / sy).ceil() as i32).min(dst as i32);
        if dx1 <= dx0 || dy1 <= dy0 {
            return Bitmap::default();
        }
        let (w, h) = ((dx1 - dx0) as usize, (dy1 - dy0) as usize);
        let mut out = vec![0u8; w * h * 4];

        if sx >= 1.0 && sy >= 1.0 {
            // Area-average downsampling.
            let xs: Vec<(i32, i32)> = (dx0..dx1)
                .map(|x| {
                    let a = (x as f32 * sx) as i32;
                    let b = (((x + 1) as f32 * sx) as i32).max(a + 1);
                    (a, b)
                })
                .collect();
            for (j, y) in (dy0..dy1).enumerate() {
                let ya = (y as f32 * sy) as i32;
                let yb = (((y + 1) as f32 * sy) as i32).max(ya + 1);
                for (i, &(xa, xb)) in xs.iter().enumerate() {
                    let mut acc = [0u32; 4];
                    for yy in ya..yb {
                        for xx in xa..xb {
                            let p = self.at(xx, yy);
                            acc[0] += p[0];
                            acc[1] += p[1];
                            acc[2] += p[2];
                            acc[3] += p[3];
                        }
                    }
                    let n = ((xb - xa) * (yb - ya)) as u32;
                    let o = (j * w + i) * 4;
                    for c in 0..4 {
                        out[o + c] = ((acc[c] + n / 2) / n) as u8;
                    }
                }
            }
        } else {
            for (j, y) in (dy0..dy1).enumerate() {
                let fy = ((y as f32 + 0.5) * sy - 0.5).max(0.0);
                let y0 = fy.floor() as i32;
                let ty = fy - y0 as f32;
                for (i, x) in (dx0..dx1).enumerate() {
                    let fx = ((x as f32 + 0.5) * sx - 0.5).max(0.0);
                    let x0 = fx.floor() as i32;
                    let tx = fx - x0 as f32;
                    let (p00, p10, p01, p11) = (
                        self.at(x0, y0),
                        self.at(x0 + 1, y0),
                        self.at(x0, y0 + 1),
                        self.at(x0 + 1, y0 + 1),
                    );
                    let o = (j * w + i) * 4;
                    for c in 0..4 {
                        let top = p00[c] as f32 * (1.0 - tx) + p10[c] as f32 * tx;
                        let bot = p01[c] as f32 * (1.0 - tx) + p11[c] as f32 * tx;
                        out[o + c] = (top * (1.0 - ty) + bot * ty).round() as u8;
                    }
                }
            }
        }
        Bitmap {
            x: dx0,
            y: dy0,
            width: w as u32,
            height: h as u32,
            bgra: out,
        }
    }
}

struct Source {
    bitmap: Bitmap,
    canvas_w: u32,
    canvas_h: u32,
}

/// Layer list in back-to-front order with per-layer offsets.
pub fn layers(v: &VisualState) -> Vec<(Sprite, i32, i32)> {
    let mut out = Vec::with_capacity(8);
    fill_layers(v, &mut out);
    out
}

fn fill_layers(v: &VisualState, out: &mut Vec<(Sprite, i32, i32)>) {
    out.clear();
    if v.sleeping {
        out.push((Sprite::Sleep, 0, v.body_dy));
    } else {
        out.push((Sprite::Body, 0, v.body_dy));
        let eyes = match v.eyes {
            Eyes::Open => Sprite::EyesOpen,
            Eyes::Half => Sprite::EyesHalf,
            Eyes::Closed => Sprite::EyesClosed,
        };
        out.push((eyes, 0, v.body_dy));
        out.push((Sprite::mouth(v.mouth), 0, v.body_dy));
    }
    out.push((Sprite::Desk, 0, 0));
    out.push((Sprite::Keyboard, 0, 0));
    out.push((Sprite::Mouse, v.mouse_dx, v.mouse_dy));
    let hand = if v.key_pressed {
        Sprite::HandKeyboardPress
    } else {
        Sprite::HandKeyboard
    };
    out.push((hand, 0, 0));
    out.push((Sprite::HandMouse, v.mouse_dx, v.mouse_dy));
}

pub struct Renderer {
    sources: Vec<Source>,
    embedded: bool,
    cache: Vec<Bitmap>,
    size: u32,
    frame: Vec<u8>,
    last: Option<VisualState>,
    layer_buf: Vec<(Sprite, i32, i32)>,
}

impl Renderer {
    /// Load the embedded sprites. Only the scaled copies are kept in memory;
    /// resizing decodes the embedded PNGs again.
    pub fn load_embedded(size: u32) -> Result<Renderer, String> {
        let size = size.max(1);
        let cache = Self::decode_embedded(size)?;
        Ok(Renderer {
            sources: Vec::new(),
            embedded: true,
            cache,
            size,
            frame: vec![0; (size * size * 4) as usize],
            last: None,
            layer_buf: Vec::with_capacity(8),
        })
    }

    fn decode_embedded(size: u32) -> Result<Vec<Bitmap>, String> {
        let mut cache = Vec::with_capacity(Sprite::COUNT);
        for s in Sprite::ALL {
            let img = decode_png(s.bytes()).map_err(|e| format!("{s:?}: {e}"))?;
            let src = Bitmap::from_rgba(&img);
            let (w, h) = (img.width, img.height);
            drop(img);
            cache.push(src.scaled(w, h, size));
        }
        Ok(cache)
    }

    pub fn from_images(images: &[RgbaImage], size: u32) -> Renderer {
        let sources = images
            .iter()
            .map(|img| Source {
                bitmap: Bitmap::from_rgba(img),
                canvas_w: img.width,
                canvas_h: img.height,
            })
            .collect();
        Self::with_sources(sources, size)
    }

    fn with_sources(sources: Vec<Source>, size: u32) -> Renderer {
        let mut r = Renderer {
            sources,
            embedded: false,
            cache: Vec::new(),
            size: 0,
            frame: Vec::new(),
            last: None,
            layer_buf: Vec::with_capacity(8),
        };
        r.resize(size);
        r
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    /// Rebuild the scaled sprite cache for a new output size.
    pub fn resize(&mut self, size: u32) {
        let size = size.max(1);
        if size == self.size {
            return;
        }
        if self.embedded {
            self.cache = Vec::new();
            match Self::decode_embedded(size) {
                Ok(cache) => self.cache = cache,
                Err(e) => tracing::error!("could not rescale sprites: {e}"),
            }
        } else {
            self.cache = self
                .sources
                .iter()
                .map(|s| s.bitmap.scaled(s.canvas_w, s.canvas_h, size))
                .collect();
        }
        self.size = size;
        self.frame = vec![0; (size * size * 4) as usize];
        self.last = None;
    }

    pub fn invalidate(&mut self) {
        self.last = None;
    }

    pub fn frame(&self) -> &[u8] {
        &self.frame
    }

    pub fn memory_bytes(&self) -> usize {
        self.frame.len()
            + self.cache.iter().map(|b| b.bgra.len()).sum::<usize>()
            + self
                .sources
                .iter()
                .map(|s| s.bitmap.bgra.len())
                .sum::<usize>()
    }

    /// Composite `state` if it differs from the last frame. Returns true when redrawn.
    pub fn render(&mut self, state: &VisualState) -> bool {
        if self.last.as_ref() == Some(state) {
            return false;
        }
        self.frame.fill(0);
        fill_layers(state, &mut self.layer_buf);
        for &(sprite, dx, dy) in &self.layer_buf {
            if let Some(b) = self.cache.get(sprite as usize) {
                blend(&mut self.frame, self.size, b, dx, dy);
            }
        }
        if state.mic_indicator {
            draw_indicator(&mut self.frame, self.size);
        }
        self.last = Some(*state);
        true
    }
}

/// Premultiplied source-over blend.
pub fn blend(dst: &mut [u8], size: u32, src: &Bitmap, dx: i32, dy: i32) {
    if src.width == 0 || src.height == 0 {
        return;
    }
    let size = size as i32;
    let ox = src.x + dx;
    let oy = src.y + dy;
    let x0 = ox.max(0);
    let y0 = oy.max(0);
    let x1 = (ox + src.width as i32).min(size);
    let y1 = (oy + src.height as i32).min(size);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let span = (x1 - x0) as usize * 4;
    for y in y0..y1 {
        let si = ((y - oy) as usize * src.width as usize + (x0 - ox) as usize) * 4;
        let di = (y as usize * size as usize + x0 as usize) * 4;
        let srow = &src.bgra[si..si + span];
        let drow = &mut dst[di..di + span];
        for (s, d) in srow.as_chunks::<4>().0.iter().zip(drow.chunks_exact_mut(4)) {
            let a = s[3] as u32;
            if a == 0 {
                continue;
            }
            if a == 255 {
                d.copy_from_slice(s);
                continue;
            }
            let inv = 255 - a;
            for c in 0..4 {
                d[c] = (s[c] as u32 + mul255(d[c] as u32, inv)).min(255) as u8;
            }
        }
    }
}

/// Small sage-green dot in the top-right corner showing that the microphone is live.
fn draw_indicator(dst: &mut [u8], size: u32) {
    let r = (size as f32 * 0.018).clamp(3.0, 9.0);
    let cx = size as f32 - r * 2.2;
    let cy = r * 2.2;
    let outer = r + 1.5;
    let lo_x = (cx - outer).floor().max(0.0) as u32;
    let hi_x = ((cx + outer).ceil() as u32).min(size);
    let lo_y = (cy - outer).floor().max(0.0) as u32;
    let hi_y = ((cy + outer).ceil() as u32).min(size);
    for y in lo_y..hi_y {
        for x in lo_x..hi_x {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let cov = (outer - d + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let inner = (r - d + 0.5).clamp(0.0, 1.0);
            // BGR: sage fill with a cream rim.
            let fill = [110.0, 168.0, 122.0];
            let rim = [225.0, 244.0, 252.0];
            let a = (cov * 235.0) as u32;
            let i = ((y * size + x) * 4) as usize;
            let inv = 255 - a;
            for c in 0..3 {
                let col = (rim[c] * (1.0 - inner) + fill[c] * inner) as u32;
                dst[i + c] = (mul255(col, a) + mul255(dst[i + c] as u32, inv)).min(255) as u8;
            }
            dst[i + 3] = (a + mul255(dst[i + 3] as u32, inv)).min(255) as u8;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    Hidden,
    Sleeping,
    Idle,
    Active,
}

/// Chooses how long to wait before the next frame.
#[derive(Debug, Clone)]
pub struct FrameScheduler {
    max_fps: u32,
    idle_fps: u32,
    power_saving: bool,
}

impl FrameScheduler {
    pub fn new(cfg: &PerformanceConfig) -> Self {
        Self {
            max_fps: cfg.max_fps.clamp(1, 60),
            idle_fps: cfg.idle_fps.clamp(1, 60),
            power_saving: cfg.power_saving,
        }
    }

    pub fn configure(&mut self, cfg: &PerformanceConfig) {
        *self = Self::new(cfg);
    }

    pub fn fps(&self, pace: Pace) -> u32 {
        let max = if self.power_saving {
            self.max_fps.min(30)
        } else {
            self.max_fps
        };
        let idle = if self.power_saving {
            self.idle_fps.min(4)
        } else {
            self.idle_fps
        };
        match pace {
            Pace::Active => max,
            Pace::Idle => idle.min(max),
            Pace::Sleeping => (idle / 2).max(1).min(max),
            Pace::Hidden => 2,
        }
    }

    pub fn interval(&self, pace: Pace) -> Duration {
        Duration::from_secs_f64(1.0 / self.fps(pace) as f64)
    }

    /// Interval shortened so a pending event is not missed, but never faster than max FPS.
    pub fn next_delay(&self, pace: Pace, deadline: Option<f64>) -> Duration {
        let base = self.interval(pace);
        let floor = self.interval(Pace::Active);
        match deadline {
            Some(d) if d.is_finite() => base
                .min(Duration::from_secs_f64(d.max(0.0)))
                .max(floor.min(base)),
            _ => base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: [u8; 4]) -> RgbaImage {
        RgbaImage {
            width: w,
            height: h,
            pixels: c
                .iter()
                .copied()
                .cycle()
                .take((w * h * 4) as usize)
                .collect(),
        }
    }

    #[test]
    fn premultiplies_and_crops() {
        let mut img = solid(4, 4, [0, 0, 0, 0]);
        let i = (2 * 4 + 1) * 4;
        img.pixels[i..i + 4].copy_from_slice(&[200, 100, 50, 128]);
        let b = Bitmap::from_rgba(&img);
        assert_eq!((b.x, b.y, b.width, b.height), (1, 2, 1, 1));
        assert_eq!(b.bgra, vec![25, 50, 100, 128]);
    }

    #[test]
    fn draw_order_matches_spec() {
        let order: Vec<Sprite> = layers(&VisualState::default())
            .into_iter()
            .map(|l| l.0)
            .collect();
        assert_eq!(
            order,
            vec![
                Sprite::Body,
                Sprite::EyesOpen,
                Sprite::Mouth0,
                Sprite::Desk,
                Sprite::Keyboard,
                Sprite::Mouse,
                Sprite::HandKeyboard,
                Sprite::HandMouse
            ]
        );
        let sleep = layers(&VisualState {
            sleeping: true,
            ..Default::default()
        });
        assert_eq!(sleep[0].0, Sprite::Sleep);
        assert_eq!(sleep[1].0, Sprite::Desk);
    }

    #[test]
    fn mouse_layers_share_offset() {
        let l = layers(&VisualState {
            mouse_dx: 5,
            mouse_dy: -3,
            ..Default::default()
        });
        assert!(l.contains(&(Sprite::Mouse, 5, -3)));
        assert!(l.contains(&(Sprite::HandMouse, 5, -3)));
    }

    #[test]
    fn redraws_only_on_change() {
        let images: Vec<_> = (0..Sprite::COUNT)
            .map(|_| solid(8, 8, [255, 0, 0, 255]))
            .collect();
        let mut r = Renderer::from_images(&images, 4);
        let s = VisualState::default();
        assert!(r.render(&s));
        assert!(!r.render(&s));
        assert_eq!(&r.frame()[..4], &[0, 0, 255, 255]);
        assert!(r.render(&VisualState { mouth: 1, ..s }));
        r.resize(6);
        assert!(r.render(&s));
        assert_eq!(r.frame().len(), 6 * 6 * 4);
    }

    #[test]
    fn blending_and_clipping() {
        let mut dst = vec![0u8; 2 * 2 * 4];
        let b = Bitmap::from_rgba(&solid(2, 2, [255, 255, 255, 128]));
        blend(&mut dst, 2, &b, 1, 1);
        assert_eq!(&dst[..4], &[0, 0, 0, 0]);
        assert_eq!(&dst[12..16], &[128, 128, 128, 128]);
        blend(&mut dst, 2, &b, 1, 1);
        assert_eq!(dst[15], 192);
    }

    #[test]
    fn scheduler_is_adaptive() {
        let mut cfg = PerformanceConfig::default();
        let s = FrameScheduler::new(&cfg);
        assert_eq!(s.fps(Pace::Active), 60);
        assert!(s.fps(Pace::Idle) < 60);
        assert!(s.fps(Pace::Sleeping) <= s.fps(Pace::Idle));
        assert_eq!(
            s.next_delay(Pace::Idle, Some(0.0)),
            s.interval(Pace::Active)
        );
        cfg.power_saving = true;
        let p = FrameScheduler::new(&cfg);
        assert_eq!(p.fps(Pace::Active), 30);
    }
}
