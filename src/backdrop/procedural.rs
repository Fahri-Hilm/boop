//! Built-in procedural animated backgrounds rendered at reduced resolution.

use std::f32::consts::TAU;

use super::pixel::*;
use super::BackgroundKind;

/// Target time between procedural frames (~20 fps).
pub const FRAME_INTERVAL: f32 = 1.0 / 20.0;
/// Tolerance so a host ticking at exactly 20 Hz does not drop frames.
const FRAME_SLACK: f32 = 0.006;

pub struct Procedural {
    scene: Scene,
    res: usize,
    size: usize,
    low: Vec<u32>,
    /// Sampling table shared by both axes: (index0, index1, weight 0..=256).
    taps: Vec<(u16, u16, u16)>,
    /// Two horizontally upscaled source rows.
    rows: [Vec<u32>; 2],
    time: f32,
    pending: f32,
    elapsed: f32,
}

enum Scene {
    Aurora(Aurora),
    Embers(Embers),
    Grid(Grid),
}

#[inline]
fn k256(v: f32) -> u32 {
    (v * 256.0).clamp(0.0, 256.0) as u32
}

#[inline]
fn rgb32(c: Rgb) -> u32 {
    opaque(c) & 0x00FF_FFFF
}

impl Procedural {
    pub fn new(kind: BackgroundKind, size: u32) -> Option<Procedural> {
        let size = size as usize;
        if size == 0 {
            return None;
        }
        let (divisor, cap) = match kind {
            BackgroundKind::Aurora => (4, 96),
            BackgroundKind::Embers => (3, 112),
            BackgroundKind::Grid => (2, 160),
            _ => return None,
        };
        let res = (size / divisor).clamp(32.min(size), cap).min(size).max(1);
        let scene = match kind {
            BackgroundKind::Aurora => Scene::Aurora(Aurora::new(res)),
            BackgroundKind::Embers => Scene::Embers(Embers::new(res)),
            _ => Scene::Grid(Grid::new(res)),
        };
        let taps = (0..size)
            .map(|i| {
                let f = ((i as f32 + 0.5) * res as f32 / size as f32 - 0.5).clamp(0.0, (res - 1) as f32);
                let i0 = f.floor() as usize;
                let i1 = (i0 + 1).min(res - 1);
                (i0 as u16, i1 as u16, ((f - i0 as f32) * 256.0).round() as u16)
            })
            .collect();
        let mut p = Procedural {
            scene,
            res,
            size,
            low: vec![0; res * res],
            taps,
            rows: [vec![0; size], vec![0; size]],
            time: 0.0,
            pending: 0.0,
            elapsed: 0.0,
        };
        p.render_low();
        Some(p)
    }

    /// Advance time. Returns true when a new frame was rendered.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.pending += dt;
        self.elapsed += dt;
        if self.pending < FRAME_INTERVAL - FRAME_SLACK {
            return false;
        }
        let step = self.elapsed.min(0.25);
        self.elapsed = 0.0;
        self.pending = (self.pending - FRAME_INTERVAL).clamp(-FRAME_SLACK, FRAME_INTERVAL * 0.5);
        self.time += step;
        // Keep float precision bounded on very long sessions.
        if self.time > 3600.0 {
            self.time -= 3600.0;
        }
        if let Scene::Embers(e) = &mut self.scene {
            e.step(step);
        }
        self.render_low();
        true
    }

    fn render_low(&mut self) {
        match &mut self.scene {
            Scene::Aurora(a) => a.render(&mut self.low, self.time),
            Scene::Embers(e) => e.render(&mut self.low, self.time),
            Scene::Grid(g) => g.render(&mut self.low, self.time),
        }
    }

    /// Bilinearly upscale the current frame into `out`, applying brightness `k`.
    pub fn upscale(&mut self, out: &mut Vec<u32>, k: u32) {
        let (n, r) = (self.size, self.res);
        out.resize(n * n, 0);
        if r == n {
            dim_copy(&self.low, out, k);
        } else {
            self.resample(out, k);
        }

        // Crisp full-resolution accents on top of the soft upscaled layer.
        match &self.scene {
            Scene::Aurora(a) => a.accents(out, n, self.time, k),
            Scene::Embers(e) => e.accents(out, n, self.time, k),
            Scene::Grid(_) => {}
        }
    }

    fn resample(&mut self, out: &mut [u32], k: u32) {
        let (n, r) = (self.size, self.res);
        let mut cached = [usize::MAX; 2];
        let taps = &self.taps;
        let low = &self.low;
        let rows = &mut self.rows;
        let mut fetch = |rows: &mut [Vec<u32>; 2], src_y: usize| -> usize {
            let slot = src_y & 1;
            if cached[slot] != src_y {
                cached[slot] = src_y;
                let src = &low[src_y * r..src_y * r + r];
                let row = &mut rows[slot][..n];
                if k >= 256 {
                    for (d, &(x0, x1, wx)) in row.iter_mut().zip(taps) {
                        *d = lerp_px(src[x0 as usize], src[x1 as usize], wx as u32);
                    }
                } else {
                    for (d, &(x0, x1, wx)) in row.iter_mut().zip(taps) {
                        *d = dim_px(lerp_px(src[x0 as usize], src[x1 as usize], wx as u32), k);
                    }
                }
            }
            slot
        };
        for (y, dst) in out.chunks_exact_mut(n).enumerate() {
            let (y0, y1, wy) = taps[y];
            let (y0, y1, wy) = (y0 as usize, y1 as usize, wy as u32);
            if wy == 0 || y0 == y1 {
                let s0 = fetch(rows, y0);
                dst.copy_from_slice(&rows[s0]);
            } else if wy == 256 {
                let s1 = fetch(rows, y1);
                dst.copy_from_slice(&rows[s1]);
            } else {
                let s0 = fetch(rows, y0);
                let s1 = fetch(rows, y1);
                lerp_row(&rows[s0], &rows[s1], dst, wy);
            }
        }
    }
}

fn vignette(x: f32, y: f32) -> f32 {
    let dx = x - 0.5;
    let dy = y - 0.5;
    1.0 - 0.55 * smoothstep(0.25, 0.75, (dx * dx + dy * dy).sqrt())
}

/// Draw a soft round light splat into a packed buffer.
fn splat(buf: &mut [u32], n: usize, cx: f32, cy: f32, rad: f32, color: u32, strength: f32) {
    if strength <= 0.004 || rad <= 0.0 {
        return;
    }
    let x0 = (cx - rad).floor().max(0.0) as usize;
    let y0 = (cy - rad).floor().max(0.0) as usize;
    let x1 = ((cx + rad).ceil().max(0.0) as usize).min(n);
    let y1 = ((cy + rad).ceil().max(0.0) as usize).min(n);
    if x0 >= x1 {
        return;
    }
    let inv = 1.0 / (rad * rad);
    let s = strength * 256.0;
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        let dy2 = dy * dy;
        let row = &mut buf[y * n + x0..y * n + x1];
        for (i, px) in row.iter_mut().enumerate() {
            let dx = (x0 + i) as f32 + 0.5 - cx;
            let q = (dx * dx + dy2) * inv;
            if q < 1.0 {
                let f = 1.0 - q;
                let k = (f * f * s) as u32;
                if k > 0 {
                    *px = light(*px, color, k.min(256));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Aurora

struct Curtain {
    height: f32,
    seed: f32,
    speed: f32,
    strength: f32,
    /// Color ramp from the bright base (0) to the fading top.
    ramp: [u32; 32],
}

struct Aurora {
    res: usize,
    base: Vec<u32>,
    curtains: Vec<Curtain>,
    stars: Vec<(f32, f32, f32, f32)>,
}

impl Aurora {
    fn new(res: usize) -> Self {
        let mut base = Vec::with_capacity(res * res);
        for y in 0..res {
            let fy = (y as f32 + 0.5) / res as f32;
            let sky = mix(
                scale(CHARCOAL, 0.45),
                mix(CHARCOAL, WOOD_DARK, 0.45),
                smoothstep(0.15, 1.0, fy),
            );
            for x in 0..res {
                let fx = (x as f32 + 0.5) / res as f32;
                // Distant hills along the bottom.
                let hill = 0.86 + 0.035 * (fx * 5.0 + 1.0).sin() + 0.02 * (fx * 11.0).sin();
                let mut c = scale(sky, vignette(fx, fy));
                let glow = smoothstep(0.55, hill, fy);
                c = add(c, WOOD_LIGHT, glow * glow * 0.16);
                let h = smoothstep(hill - 0.01, hill + 0.015, fy);
                c = mix(c, scale(CHARCOAL, 0.5), h);
                base.push(opaque(c));
            }
        }
        let ramp = |a: Rgb, b: Rgb, c: Rgb| {
            let mut r = [0u32; 32];
            for (i, v) in r.iter_mut().enumerate() {
                let t = i as f32 / 31.0;
                *v = rgb32(if t < 0.3 {
                    mix(a, b, t / 0.3)
                } else {
                    mix(b, c, (t - 0.3) / 0.7)
                });
            }
            r
        };
        let curtains = vec![
            Curtain {
                height: 0.34,
                seed: 0.0,
                speed: 0.20,
                strength: 0.62,
                ramp: ramp(GOLD_LIGHT, GOLD, WOOD_LIGHT),
            },
            Curtain {
                height: 0.50,
                seed: 2.3,
                speed: 0.27,
                strength: 0.78,
                ramp: ramp(GOLD_LIGHT, GOLD, WOOD_LIGHT),
            },
            Curtain {
                height: 0.66,
                seed: 4.6,
                speed: 0.33,
                strength: 0.55,
                ramp: ramp(GOLD, WOOD_LIGHT, WOOD),
            },
        ];
        let mut rng = Rng(0x5EED_A0A0);
        let stars = (0..34)
            .map(|_| {
                (
                    rng.range(0.04, 0.96),
                    rng.range(0.04, 0.7),
                    rng.range(0.0, TAU),
                    rng.range(0.25, 0.8),
                )
            })
            .collect();
        Aurora {
            res,
            base,
            curtains,
            stars,
        }
    }

    fn render(&mut self, out: &mut [u32], t: f32) {
        let r = self.res;
        let rf = r as f32;
        out.copy_from_slice(&self.base);
        for c in &self.curtains {
            let tt = t * c.speed + c.seed;
            for x in 0..r {
                let fx = x as f32 / rf;
                let wave = (fx * 3.1 + tt).sin() * 0.075
                    + (fx * 5.3 - tt * 1.3 + c.seed).sin() * 0.035
                    + (fx * 1.7 + tt * 0.6).sin() * 0.05;
                let center = (c.height + wave) * rf;
                let rays = 0.55
                    + 0.27 * (fx * 21.0 + tt * 2.0 + (fx * 4.0 - tt).sin() * 2.0).sin()
                    + 0.18 * (fx * 8.0 - tt * 1.1).sin();
                let envelope = 0.4 + 0.6 * (0.5 + 0.5 * (fx * 2.2 + tt * 0.8 + c.seed).sin());
                let edge = smoothstep(0.0, 0.12, fx) * smoothstep(1.0, 0.88, fx);
                let amp = (rays * envelope).max(0.0) * c.strength * (0.35 + 0.65 * edge);
                let tall = (0.30 + 0.16 * (0.5 + 0.5 * (fx * 4.4 + tt * 0.9).sin())) * rf;
                let below = (0.045 * rf).max(1.0);
                let y_top = (center - tall).floor().max(0.0) as usize;
                let y_bot = ((center + below).ceil().max(0.0) as usize).min(r);
                if k256(amp) == 0 {
                    continue;
                }
                let inv_tall = 1.0 / tall;
                for y in y_top..y_bot {
                    let d = center - y as f32;
                    if d >= 0.0 {
                        let q = d * inv_tall;
                        let f = (1.0 - q).max(0.0);
                        let w = k256(f * f * amp);
                        if w > 0 {
                            let i = y * r + x;
                            out[i] = light(out[i], c.ramp[((q * 31.0) as usize).min(31)], w);
                        }
                    } else {
                        let f = (1.0 + d / below).max(0.0);
                        let w = k256(f * f * amp);
                        if w > 0 {
                            let i = y * r + x;
                            out[i] = light(out[i], c.ramp[0], w);
                        }
                    }
                }
            }
        }
    }

    fn accents(&self, out: &mut [u32], n: usize, t: f32, k: u32) {
        let nf = n as f32;
        let col = rgb32(OFF_WHITE);
        let rad = (nf / 220.0).max(1.0);
        let dim = k as f32 / 256.0;
        for &(x, y, phase, b) in &self.stars {
            let tw = 0.5 + 0.5 * (t * 1.4 + phase).sin();
            splat(out, n, x * nf, y * nf, rad, col, b * tw * 0.7 * dim);
        }
    }
}

// ---------------------------------------------------------------- Embers

struct Ember {
    x: f32,
    y: f32,
    vy: f32,
    size: f32,
    phase: f32,
    life: f32,
    max_life: f32,
}

struct Embers {
    res: usize,
    base: Vec<u32>,
    embers: Vec<Ember>,
    rng: Rng,
    time: f32,
    ramp: [u32; 16],
}

impl Embers {
    fn new(res: usize) -> Self {
        let mut base = Vec::with_capacity(res * res);
        for y in 0..res {
            let fy = (y as f32 + 0.5) / res as f32;
            for x in 0..res {
                let fx = (x as f32 + 0.5) / res as f32;
                let heat = smoothstep(0.3, 1.05, fy);
                let mut c = mix(scale(CHARCOAL, 0.6), WOOD_DARK, heat * 0.95);
                let dx = (fx - 0.5) * 1.6;
                let core = smoothstep(0.62, 1.08, fy) * (1.0 - dx * dx).max(0.0);
                c = add(c, WOOD_LIGHT, core * 0.6);
                c = add(c, GOLD, core * core * 0.22);
                base.push(opaque(scale(c, 0.35 + 0.65 * vignette(fx, fy * 0.8))));
            }
        }
        let mut ramp = [0u32; 16];
        for (i, v) in ramp.iter_mut().enumerate() {
            let l = i as f32 / 15.0;
            *v = rgb32(if l < 0.3 {
                mix(OFF_WHITE, GOLD_LIGHT, l / 0.3)
            } else {
                mix(GOLD_LIGHT, WOOD_LIGHT, (l - 0.3) / 0.7)
            });
        }
        let mut e = Embers {
            res,
            base,
            embers: Vec::with_capacity(44),
            rng: Rng(0xE3B3_1234),
            time: 0.0,
            ramp,
        };
        for _ in 0..44 {
            let mut em = e.spawn();
            em.y = e.rng.range(0.05, 1.05);
            em.life = em.max_life * (1.0 - em.y).clamp(0.0, 0.95);
            e.embers.push(em);
        }
        e
    }

    fn spawn(&mut self) -> Ember {
        let r = &mut self.rng;
        let depth = r.f32();
        Ember {
            x: r.range(-0.02, 1.02),
            y: r.range(1.0, 1.1),
            vy: 0.05 + depth * 0.13,
            size: 0.5 + depth * 1.7,
            phase: r.range(0.0, TAU),
            life: 0.0,
            max_life: r.range(4.0, 9.0),
        }
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
        if self.time > 3600.0 {
            self.time -= 3600.0;
        }
        let t = self.time;
        let wind = (t * 0.31).sin() * 0.015;
        for i in 0..self.embers.len() {
            let e = &mut self.embers[i];
            e.life += dt;
            e.y -= e.vy * dt;
            e.x += ((t * 0.9 + e.phase).sin() * 0.04 + wind) * dt;
            if e.life >= e.max_life || e.y < -0.05 {
                let n = self.spawn();
                self.embers[i] = n;
            }
        }
    }

    fn look(&self, e: &Ember, t: f32) -> (u32, f32) {
        let life = (e.life / e.max_life).clamp(0.0, 1.0);
        let fade = smoothstep(0.0, 0.08, life) * (1.0 - smoothstep(0.55, 1.0, life));
        let flicker = 0.72 + 0.28 * (t * 7.0 + e.phase * 3.0).sin();
        (self.ramp[((life * 15.0) as usize).min(15)], fade * flicker)
    }

    fn render(&mut self, out: &mut [u32], t: f32) {
        let r = self.res;
        let rf = r as f32;
        out.copy_from_slice(&self.base);

        // Flickering hearth glow rising from the bottom.
        let hearth = rgb32(mix(WOOD_LIGHT, GOLD, 0.35));
        let top = (rf * 0.55) as usize;
        for x in 0..r {
            let fx = x as f32 / rf;
            let flame = 0.5 + 0.3 * (fx * 7.0 + t * 1.7).sin() + 0.2 * (fx * 13.0 - t * 2.3).sin();
            let h = (0.18 + 0.22 * flame) * rf;
            let center = 1.0 - ((fx - 0.5).abs() * 1.5).min(1.0);
            let start = ((rf - h).max(top as f32)) as usize;
            let side = 0.3 + 0.7 * center;
            for y in start..r {
                let q = 1.0 - (rf - y as f32) / h;
                let w = k256(q * q * 0.32 * side);
                if w > 0 {
                    let i = y * r + x;
                    out[i] = light(out[i], hearth, w);
                }
            }
        }

        let s = rf / 128.0;
        for e in &self.embers {
            let (col, a) = self.look(e, t);
            let rad = (e.size * s * 3.0).max(1.6);
            splat(out, r, e.x * rf, e.y * rf, rad, col, a * 0.7);
        }
    }

    fn accents(&self, out: &mut [u32], n: usize, t: f32, k: u32) {
        let nf = n as f32;
        let s = nf / 320.0;
        let dim = k as f32 / 256.0;
        for e in &self.embers {
            let (col, a) = self.look(e, t);
            let rad = ((1.4 + e.size * 1.5) * s).max(1.0);
            splat(out, n, e.x * nf, e.y * nf, rad, col, a * dim);
        }
    }
}

// ---------------------------------------------------------------- Grid

struct GridRow {
    z: f32,
    inv_width: f32,
    fade: f32,
    color: u32,
}

struct Grid {
    res: usize,
    sky: Vec<u32>,
    horizon: usize,
    /// Precomputed intensity of the static vertical grid lines.
    vertical: Vec<u8>,
    rows: Vec<GridRow>,
    glow_side: Vec<u8>,
    stars: Vec<(usize, f32)>,
}

impl Grid {
    fn new(res: usize) -> Self {
        let rf = res as f32;
        let horizon = (rf * 0.5) as usize;
        let mut sky = vec![0u32; res * res];
        let (sun_r, sun_y) = (0.19, 0.33);
        let aa = 1.5 / rf;
        for y in 0..res {
            let fy = (y as f32 + 0.5) / rf;
            for x in 0..res {
                let fx = (x as f32 + 0.5) / rf;
                let c = if y < horizon {
                    let h = fy / 0.5;
                    let mut c = mix(scale(CHARCOAL, 0.5), WOOD_DARK, smoothstep(0.15, 1.0, h) * 0.9);
                    c = add(c, GOLD, smoothstep(0.7, 1.0, h) * 0.14);
                    let (dx, dy) = (fx - 0.5, fy - sun_y);
                    let dist = (dx * dx + dy * dy).sqrt();
                    let halo = (1.0 - (dist - sun_r).max(0.0) / 0.28).max(0.0);
                    c = add(c, WOOD_LIGHT, halo * halo * 0.4);
                    let disc = smoothstep(sun_r + aa, sun_r - aa, dist);
                    if disc > 0.0 {
                        let v = ((fy - (sun_y - sun_r)) / (2.0 * sun_r)).clamp(0.0, 1.0);
                        let mut m = disc;
                        if v > 0.42 {
                            let stripe = (v * 13.0).fract();
                            let gap = (v - 0.42) * 1.05;
                            m *= smoothstep(gap - 0.08, gap + 0.08, stripe);
                        }
                        let sun = mix(mix(OFF_WHITE, GOLD_LIGHT, 0.6), WOOD_LIGHT, v);
                        c = mix(c, scale(sun, 0.82), m);
                    }
                    // Low mountain silhouettes on both sides of the sun.
                    let side = smoothstep(0.12, 0.4, (fx - 0.5).abs());
                    let ridge = 0.5 - side * (0.07 + 0.035 * (fx * 17.0).sin().abs() + 0.02 * (fx * 31.0 + 2.0).sin());
                    let m = smoothstep(ridge - aa, ridge + aa, fy);
                    c = mix(c, scale(CHARCOAL, 0.75), m * side.min(1.0));
                    let rim = (1.0 - ((fy - ridge).abs() / (aa * 1.5))).max(0.0);
                    add(c, GOLD, rim * 0.35 * side)
                } else {
                    let h = (fy - 0.5) / 0.5;
                    let mut c = mix(
                        mix(CHARCOAL, WOOD_DARK, 0.6),
                        scale(CHARCOAL, 0.5),
                        smoothstep(0.0, 0.55, h),
                    );
                    // Faint reflection of the sun on the floor.
                    let refl = (1.0 - (fx - 0.5).abs() / 0.16).max(0.0) * (1.0 - h).max(0.0);
                    c = add(c, GOLD, refl * refl * 0.12);
                    c
                };
                sky[y * res + x] = opaque(scale(c, 0.4 + 0.6 * vignette(fx, fy)));
            }
        }

        let floor_h = (res - horizon).max(1) as f32;
        let mut vertical = vec![0u8; (res - horizon) * res];
        let mut rows = Vec::with_capacity(res - horizon);
        for y in horizon..res {
            let fy = (y - horizon) as f32 / floor_h + 0.02;
            let z = 0.35 / fy;
            let fade = smoothstep(0.0, 0.3, fy);
            let z_per_px = 0.35 / (fy * fy) / floor_h * 2.2;
            rows.push(GridRow {
                z: z * 2.2,
                inv_width: 1.0 / (z_per_px * 1.25).max(1e-4),
                fade,
                color: rgb32(mix(WOOD_LIGHT, GOLD, fade)),
            });
            let spacing = 1.0 / (z * 2.4);
            let px_per_cell = spacing * rf;
            let slope_k = 1.0 / (fy * floor_h);
            for x in 0..res {
                let off = x as f32 + 0.5 - rf * 0.5;
                let u = off / px_per_cell;
                let du = (u - u.round()).abs() * px_per_cell;
                let width = 1.1 + fy * 0.6 + (off.abs() * slope_k).min(4.0) * 0.7;
                let core = (1.0 - du / width).clamp(0.0, 1.0);
                let halo = (1.0 - du / (width * 3.0)).clamp(0.0, 1.0) * 0.18;
                vertical[(y - horizon) * res + x] = ((core.max(halo)) * 255.0) as u8;
            }
        }
        let glow_side = (0..res)
            .map(|x| {
                let fx = x as f32 / rf;
                ((1.0 - (fx - 0.5).abs() * 1.4).max(0.12) * 255.0) as u8
            })
            .collect();
        let mut rng = Rng(0x6121_D00D);
        let stars = (0..28)
            .map(|_| {
                let x = (rng.f32() * rf) as usize % res;
                let y = (rng.f32() * horizon.max(1) as f32 * 0.6) as usize;
                (y * res + x, rng.range(0.0, TAU))
            })
            .collect();
        Grid {
            res,
            sky,
            horizon,
            vertical,
            rows,
            glow_side,
            stars,
        }
    }

    fn render(&mut self, out: &mut [u32], t: f32) {
        let r = self.res;
        out.copy_from_slice(&self.sky);
        let hz = self.horizon;
        let scroll = (t * 0.5).fract();
        let pulse = 0.85 + 0.15 * (t * 1.2).sin();

        let star = rgb32(OFF_WHITE);
        for &(i, p) in &self.stars {
            let tw = 0.5 + 0.5 * (t * 1.1 + p).sin();
            out[i] = light(out[i], star, k256(0.28 * tw));
        }

        let glow = rgb32(GOLD_LIGHT);
        let glow_h = (r as f32 * 0.05).max(2.0);
        for y in hz.saturating_sub(glow_h as usize)..(hz + glow_h as usize).min(r) {
            let d = ((y as f32 - hz as f32).abs() / glow_h).min(1.0);
            let k = k256((1.0 - d) * (1.0 - d) * 0.5 * pulse);
            if k == 0 {
                continue;
            }
            for (px, &s) in out[y * r..y * r + r].iter_mut().zip(&self.glow_side) {
                *px = light(*px, glow, (k * s as u32) >> 8);
            }
        }

        // A brighter wave travelling toward the viewer.
        let wave = (t * 0.35).fract();
        let count = self.rows.len().max(1) as f32;
        for (j, row) in self.rows.iter().enumerate() {
            if row.fade <= 0.0 {
                continue;
            }
            let zz = row.z + scroll;
            let dz = (zz - zz.round()).abs() * row.inv_width;
            let hl = (1.0 - dz).clamp(0.0, 1.0).max((1.0 - dz / 3.0).clamp(0.0, 1.0) * 0.18);
            let hl = (hl * 255.0) as u32;
            let pos = j as f32 / count;
            let boost = 1.0 + 0.6 * (1.0 - ((pos - wave).abs() * 8.0)).max(0.0);
            let gain = (row.fade * 0.72 * pulse * boost * 256.0) as u32;
            if gain == 0 {
                continue;
            }
            let y = hz + j;
            let dst = &mut out[y * r..y * r + r];
            let src = &self.vertical[j * r..j * r + r];
            for (px, &v) in dst.iter_mut().zip(src) {
                let l = hl.max(v as u32);
                if l > 0 {
                    *px = light(*px, row.color, ((l * gain) >> 8).min(256));
                }
            }
        }
    }
}
