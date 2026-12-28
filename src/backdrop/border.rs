//! Precomputed branded borders and the matching background clip mask.

use super::pixel::*;
use super::BorderStyle;

/// Inputs for shading one border pixel.
struct Shade {
    /// Signed distance inward from the outer edge of the frame, in pixels.
    depth: f32,
    /// Frame thickness in pixels.
    thickness: f32,
    /// Pixel center.
    x: f32,
    y: f32,
    /// Outward normal of the frame edge.
    nx: f32,
    ny: f32,
    /// Overlay size in pixels.
    size: f32,
    /// Scale factor relative to a 320 px overlay.
    unit: f32,
}

/// Declarative description of a border style.
///
/// To add a style, add a `BorderStyle` variant and return a `FrameSpec` for it
/// from `spec`.
struct FrameSpec {
    /// Distance from the overlay edge to the outer frame edge.
    margin: f32,
    /// Outer corner radius.
    radius: f32,
    /// Thickness of the solid frame body.
    thickness: f32,
    /// How far shading may extend outside the outer edge.
    outer_reach: f32,
    /// How far shading may extend inside the inner edge.
    inner_reach: f32,
    /// Depth (from the outer edge) at which the background becomes visible.
    clip_depth: f32,
    /// Returns a straight color and alpha for a pixel.
    shade: fn(&Shade) -> (Rgb, f32),
}

fn spec(style: BorderStyle, size: f32) -> Option<FrameSpec> {
    let unit = (size / 320.0).clamp(0.45, 4.0);
    match style {
        BorderStyle::None => None,
        BorderStyle::Classic => {
            let thickness = (size * 0.042).clamp(4.0, 28.0).min(size * 0.2);
            Some(FrameSpec {
                margin: 0.5,
                radius: (size * 0.11).max(thickness * 1.8).min(size * 0.5),
                thickness,
                outer_reach: 1.0,
                inner_reach: 3.0 * unit + 1.0,
                clip_depth: thickness * 0.6,
                shade: classic,
            })
        }
        BorderStyle::Glow => {
            let reach = (size * 0.035).clamp(3.0, 24.0).min(size * 0.15);
            let thickness = (1.6 * unit).max(1.0).min(size * 0.1);
            Some(FrameSpec {
                margin: reach,
                radius: (size * 0.1).min(size * 0.4),
                thickness,
                outer_reach: reach,
                inner_reach: reach * 1.3,
                clip_depth: thickness * 0.5,
                shade: glow,
            })
        }
    }
}

#[inline]
fn band(d: f32, from: f32, to: f32) -> f32 {
    ((d - from + 0.5).clamp(0.0, 1.0)) * ((to - d + 0.5).clamp(0.0, 1.0))
}

fn classic(s: &Shade) -> (Rgb, f32) {
    let t = s.thickness;
    let d = s.depth;
    let body = band(d, 0.0, t);

    // Soft inner shadow just inside the frame.
    if d > t - 0.5 {
        let shadow_len = 3.0 * s.unit + 1.0;
        let k = (1.0 - (d - t).max(0.0) / shadow_len).clamp(0.0, 1.0);
        let shadow = 0.35 * k * k;
        if body <= 0.0 {
            return ([0.0, 0.0, 0.0], shadow);
        }
        let (c, _) = classic_body(s);
        let a = body + shadow * (1.0 - body);
        return (scale(c, body / a.max(1e-4)), a);
    }
    if body <= 0.0 {
        return (CHARCOAL, 0.0);
    }
    (classic_body(s).0, body)
}

fn classic_body(s: &Shade) -> (Rgb, f32) {
    let t = s.thickness;
    let d = s.depth;
    let rim = (t * 0.16).max(1.0);
    let gold_w = (t * 0.14).max(1.0);
    let gold_end = t - (t * 0.08).max(0.6);
    let gold_start = gold_end - gold_w;

    // Light comes from the top-left.
    let light = -(s.nx * 0.6 + s.ny * 0.8);

    // Wood grain running along the frame direction.
    let along = s.x * -s.ny + s.y * s.nx;
    let u = along / s.unit;
    let v = d / s.unit;
    let warp = (u * 0.045).sin() * 1.6 + (u * 0.13 + 1.3).sin() * 0.6;
    let grain = ((v * 0.7 + warp) * 1.4).sin() * 0.5 + 0.5;
    let fine = hash2((u * 0.2) as i32, (v * 1.2) as i32);
    let g = (0.2 + grain * 0.5 + fine * 0.12).clamp(0.0, 1.0);
    let mut wood = if g < 0.5 {
        mix(WOOD_DARK, WOOD, g * 2.0)
    } else {
        mix(WOOD, WOOD_LIGHT, (g - 0.5) * 2.0)
    };

    // Rounded bevel across the wood band.
    let across = ((d - rim) / (gold_start - rim).max(1.0)).clamp(0.0, 1.0);
    let bevel = (across * std::f32::consts::PI).sin();
    let facing = (0.5 - across) * 2.0;
    let lit = 0.78 + 0.28 * bevel + 0.22 * light * (0.4 + 0.6 * facing.abs()) * facing.signum();
    wood = scale(wood, lit.clamp(0.55, 1.35));
    let spec = (light * facing).max(0.0) * bevel;
    wood = mix(wood, OFF_WHITE, (spec * 0.28).min(0.3));

    // Charcoal outer rim with a faint highlight on the lit side.
    let rim_col = mix(
        CHARCOAL,
        OFF_WHITE,
        (light.max(0.0) * 0.16) * (1.0 - (d / rim).clamp(0.0, 1.0)),
    );
    let mut c = mix(rim_col, wood, (d - rim + 0.5).clamp(0.0, 1.0));

    // Gold inner line with a diagonal sheen.
    let sheen = ((s.x + s.y) / s.size * std::f32::consts::PI * 2.0).sin() * 0.5 + 0.5;
    let gold = mix(GOLD, GOLD_LIGHT, (0.25 + 0.5 * sheen + 0.25 * light).clamp(0.0, 1.0));
    let gm = band(d, gold_start, gold_end);
    c = mix(c, gold, gm);

    // Thin dark lip on the very inside.
    c = mix(c, CHARCOAL, (d - gold_end + 0.5).clamp(0.0, 1.0) * 0.85);
    (c, 1.0)
}

fn glow(s: &Shade) -> (Rgb, f32) {
    let t = s.thickness;
    let d = s.depth;
    let reach = (s.size * 0.035).clamp(3.0, 24.0).min(s.size * 0.15);
    let core = band(d, 0.0, t);
    let center = t * 0.5;
    let dist = (d - center).abs();
    let span = if d < center {
        reach + center
    } else {
        reach * 1.3 + center
    };
    let k = (1.0 - dist / span).clamp(0.0, 1.0);
    let halo = k * k * k * 0.55 + (k * k) * 0.12;

    let sheen = ((s.x - s.y) / s.size * std::f32::consts::PI * 1.5).sin() * 0.5 + 0.5;
    let light = -(s.nx * 0.6 + s.ny * 0.8);
    let core_col = mix(GOLD_LIGHT, OFF_WHITE, (0.15 + 0.25 * light.max(0.0)).min(0.4));
    let halo_col = mix(GOLD, GOLD_LIGHT, sheen * 0.6);

    let core_a = core * 0.92;
    let a = core_a + halo * (1.0 - core_a);
    if a <= 0.0 {
        return (halo_col, 0.0);
    }
    (mix(halo_col, core_col, core_a / a), a.min(1.0))
}

/// Signed distance (positive outside) to a rounded rectangle, plus outward normal.
fn rounded_rect(px: f32, py: f32, size: f32, margin: f32, radius: f32) -> (f32, f32, f32) {
    let half = size * 0.5 - margin;
    let cx = px - size * 0.5;
    let cy = py - size * 0.5;
    let r = radius.min(half).max(0.0);
    let qx = cx.abs() - (half - r);
    let qy = cy.abs() - (half - r);
    let sx = if cx < 0.0 { -1.0 } else { 1.0 };
    let sy = if cy < 0.0 { -1.0 } else { 1.0 };
    if qx > 0.0 && qy > 0.0 {
        let len = (qx * qx + qy * qy).sqrt();
        (len - r, sx * qx / len, sy * qy / len)
    } else if qx > qy {
        (qx - r, sx, 0.0)
    } else {
        (qy - r, 0.0, sy)
    }
}

struct Run {
    start: u32,
    offset: u32,
    len: u16,
    opaque: bool,
}

/// Per-row clip information.
struct ClipRow {
    /// Pixels in [outer0, outer1) are at least partially visible.
    outer0: u16,
    outer1: u16,
    /// Pixels in [inner0, inner1) are fully visible.
    inner0: u16,
    inner1: u16,
    /// Offset into `Border::coverage` for the partial pixels of this row.
    cov: u32,
}

pub struct Border {
    size: usize,
    runs: Vec<Run>,
    pixels: Vec<u32>,
    rows: Vec<ClipRow>,
    coverage: Vec<u8>,
}

impl Border {
    pub fn new(style: BorderStyle, size: u32) -> Option<Border> {
        if size == 0 {
            return None;
        }
        let n = size as usize;
        let fs = size as f32;
        let sp = spec(style, fs)?;
        let unit = (fs / 320.0).clamp(0.45, 4.0);

        // Pixels deeper than this inside the square need no evaluation.
        let reach = sp.margin + sp.radius.max(sp.thickness + sp.inner_reach).max(sp.clip_depth) + 2.0;
        let edge = (reach.ceil() as usize).min(n);
        let band_depth =
            ((sp.margin + sp.thickness + sp.inner_reach).max(sp.margin + sp.clip_depth) + 2.0).ceil() as usize;

        let mut runs: Vec<Run> = Vec::new();
        let mut pixels = Vec::new();
        let mut rows = Vec::with_capacity(n);
        let mut coverage = Vec::new();
        let mut row_cov = vec![255u8; n];

        for y in 0..n {
            let py = y as f32 + 0.5;
            let full_row = y < band_depth || y + band_depth >= n;
            row_cov.fill(255);
            let mut open = false;

            let mut x = 0usize;
            while x < n {
                if !full_row && x == edge && n > 2 * edge {
                    open = false;
                    x = n - edge;
                    continue;
                }
                let px = x as f32 + 0.5;
                let (sd, nx, ny) = rounded_rect(px, py, fs, sp.margin, sp.radius);
                let depth = -sd;

                let cov = (depth - sp.clip_depth + 0.5).clamp(0.0, 1.0);
                row_cov[x] = (cov * 255.0).round() as u8;

                let mut p = 0;
                if depth > -sp.outer_reach - 1.0 && depth < sp.thickness + sp.inner_reach + 1.0 {
                    let (c, a) = (sp.shade)(&Shade {
                        depth,
                        thickness: sp.thickness,
                        x: px,
                        y: py,
                        nx,
                        ny,
                        size: fs,
                        unit,
                    });
                    p = premul(c, a.clamp(0.0, 1.0));
                }
                if p != 0 {
                    let opaque = p >> 24 == 255;
                    match runs.last_mut() {
                        Some(r) if open && r.opaque == opaque => r.len += 1,
                        _ => runs.push(Run {
                            start: (y * n + x) as u32,
                            offset: pixels.len() as u32,
                            len: 1,
                            opaque,
                        }),
                    }
                    pixels.push(p);
                    open = true;
                } else {
                    open = false;
                }
                x += 1;
            }

            let outer0 = row_cov.iter().position(|&c| c > 0).unwrap_or(n);
            let outer1 = row_cov.iter().rposition(|&c| c > 0).map_or(outer0, |i| i + 1);
            let (inner0, inner1) = match row_cov.iter().position(|&c| c == 255) {
                Some(i0) => (i0, row_cov.iter().rposition(|&c| c == 255).map_or(i0, |i| i + 1)),
                None => (outer1, outer1),
            };
            let cov = coverage.len() as u32;
            coverage.extend_from_slice(&row_cov[outer0..inner0]);
            coverage.extend_from_slice(&row_cov[inner1..outer1]);
            rows.push(ClipRow {
                outer0: outer0 as u16,
                outer1: outer1 as u16,
                inner0: inner0 as u16,
                inner1: inner1 as u16,
                cov,
            });
        }

        runs.shrink_to_fit();
        pixels.shrink_to_fit();
        coverage.shrink_to_fit();
        Some(Border {
            size: n,
            runs,
            pixels,
            rows,
            coverage,
        })
    }

    /// Copy `src` into `dst`, clipped to the inner area of the frame and dimmed by `k`.
    pub fn paint_clipped(&self, src: &[u32], dst: &mut [u32], k: u32) {
        let n = self.size;
        for ((r, s), d) in self.rows.iter().zip(src.chunks_exact(n)).zip(dst.chunks_exact_mut(n)) {
            let (o0, o1, i0, i1) = (
                r.outer0 as usize,
                r.outer1 as usize,
                r.inner0 as usize,
                r.inner1 as usize,
            );
            d[..o0].fill(0);
            d[o1..].fill(0);
            let left = i0 - o0;
            let cov = &self.coverage[r.cov as usize..];
            let edge = |p: u32, c: u8| {
                let p = if k >= 256 { p } else { dim_px(p, k) };
                scale_px(p, c as u32 + (c as u32 >> 7))
            };
            for i in 0..left {
                d[o0 + i] = edge(s[o0 + i], cov[i]);
            }
            dim_copy(&s[i0..i1], &mut d[i0..i1], k);
            for i in 0..(o1 - i1) {
                d[i1 + i] = edge(s[i1 + i], cov[left + i]);
            }
        }
    }

    /// Clip `dst` in place to the inner area of the frame, filling the outside with `outside`.
    pub fn clip(&self, dst: &mut [u32], outside: u32) {
        let n = self.size;
        for (r, d) in self.rows.iter().zip(dst.chunks_exact_mut(n)) {
            let (o0, o1, i0, i1) = (
                r.outer0 as usize,
                r.outer1 as usize,
                r.inner0 as usize,
                r.inner1 as usize,
            );
            d[..o0].fill(outside);
            d[o1..].fill(outside);
            let left = i0 - o0;
            let cov = &self.coverage[r.cov as usize..];
            let edge = |p: u32, c: u8| {
                let p = scale_px(p, c as u32 + (c as u32 >> 7));
                if outside == 0 { p } else { over(outside, p) }
            };
            for i in 0..left {
                d[o0 + i] = edge(d[o0 + i], cov[i]);
            }
            for i in 0..(o1 - i1) {
                d[i1 + i] = edge(d[i1 + i], cov[left + i]);
            }
        }
    }

    pub fn paint(&self, dst: &mut [u32]) {
        for r in &self.runs {
            let (s, l, o) = (r.start as usize, r.len as usize, r.offset as usize);
            let (d, p) = (&mut dst[s..s + l], &self.pixels[o..o + l]);
            if r.opaque {
                d.copy_from_slice(p);
            } else {
                for (d, &p) in d.iter_mut().zip(p) {
                    *d = over(*d, p);
                }
            }
        }
    }
}
