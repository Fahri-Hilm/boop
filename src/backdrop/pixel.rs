//! Premultiplied BGRA pixel helpers and the brand palette.

pub type Rgb = [f32; 3];

pub const CHARCOAL: Rgb = [0x1C as f32, 0x1C as f32, 0x1E as f32];
pub const OFF_WHITE: Rgb = [0xEE as f32, 0xE8 as f32, 0xDC as f32];
pub const WOOD: Rgb = [0x8B as f32, 0x5E as f32, 0x3C as f32];
pub const WOOD_DARK: Rgb = [0x5A as f32, 0x3D as f32, 0x28 as f32];
pub const WOOD_LIGHT: Rgb = [0xA8 as f32, 0x76 as f32, 0x4E as f32];
pub const GOLD: Rgb = [0xD4 as f32, 0xAF as f32, 0x37 as f32];
pub const GOLD_LIGHT: Rgb = [0xE6 as f32, 0xC9 as f32, 0x6A as f32];

#[inline]
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
pub fn scale(a: Rgb, k: f32) -> Rgb {
    [a[0] * k, a[1] * k, a[2] * k]
}

#[inline]
pub fn add(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

#[inline]
pub fn byte(v: f32) -> u32 {
    (v + 0.5).clamp(0.0, 255.0) as u32
}

#[inline]
pub fn opaque(c: Rgb) -> u32 {
    0xFF00_0000 | (byte(c[0]) << 16) | (byte(c[1]) << 8) | byte(c[2])
}

/// Premultiplied pixel from a straight color and alpha in 0..1.
#[inline]
pub fn premul(c: Rgb, alpha: f32) -> u32 {
    let a = byte(alpha * 255.0);
    if a == 0 {
        return 0;
    }
    let k = a as f32 / 255.0;
    let r = byte(c[0].clamp(0.0, 255.0) * k).min(a);
    let g = byte(c[1].clamp(0.0, 255.0) * k).min(a);
    let b = byte(c[2].clamp(0.0, 255.0) * k).min(a);
    (a << 24) | (r << 16) | (g << 8) | b
}

/// Scale all four channels by `k` (0..=256).
#[inline]
pub fn scale_px(p: u32, k: u32) -> u32 {
    let rb = (((p & 0x00FF_00FF) * k) >> 8) & 0x00FF_00FF;
    let ag = (((p >> 8) & 0x00FF_00FF) * k) & 0xFF00_FF00;
    rb | ag
}

/// Premultiplied source-over blend.
#[inline]
pub fn over(dst: u32, src: u32) -> u32 {
    let a = src >> 24;
    if a == 255 {
        return src;
    }
    if a == 0 {
        return dst;
    }
    let inv = 256 - (a + (a >> 7));
    add_sat(src, scale_px(dst, inv))
}

/// Per-channel saturating addition of two packed pixels.
#[inline]
pub fn add_sat(a: u32, b: u32) -> u32 {
    let rb = (a & 0x00FF_00FF) + (b & 0x00FF_00FF);
    let ag = ((a >> 8) & 0x00FF_00FF) + ((b >> 8) & 0x00FF_00FF);
    let rb = (rb | (0x0100_0100 - ((rb >> 8) & 0x0001_0001))) & 0x00FF_00FF;
    let ag = (ag | (0x0100_0100 - ((ag >> 8) & 0x0001_0001))) & 0x00FF_00FF;
    rb | (ag << 8)
}

/// Additively light an opaque pixel with `color` (RGB only) scaled by `k` (0..=256).
#[inline]
pub fn light(dst: u32, color: u32, k: u32) -> u32 {
    let c = color & 0x00FF_FFFF;
    let rb = (((c & 0x00FF_00FF) * k) >> 8) & 0x00FF_00FF;
    let g = (((c & 0x0000_FF00) * k) >> 8) & 0x0000_FF00;
    add_sat(dst, rb | g)
}

/// Linear interpolation between two pixels; `t` in 0..=256.
#[inline]
pub fn lerp_px(a: u32, b: u32, t: u32) -> u32 {
    let ia = 256 - t;
    let rb = (((a & 0x00FF_00FF) * ia + (b & 0x00FF_00FF) * t) >> 8) & 0x00FF_00FF;
    let ag = (((a >> 8) & 0x00FF_00FF) * ia + ((b >> 8) & 0x00FF_00FF) * t) & 0xFF00_FF00;
    rb | ag
}

/// `dst[i] = lerp_px(a[i], b[i], t)` for a whole row.
pub fn lerp_row(a: &[u32], b: &[u32], dst: &mut [u32], t: u32) {
    let n = dst.len().min(a.len()).min(b.len());
    let (a, b, dst) = (&a[..n], &b[..n], &mut dst[..n]);
    #[cfg(target_arch = "x86_64")]
    let done = {
        use std::arch::x86_64::*;
        // SAFETY: SSE2 is part of the x86_64 baseline and every access stays within `n`.
        unsafe {
            let zero = _mm_setzero_si128();
            let wb = _mm_set1_epi16(t as i16);
            let wa = _mm_set1_epi16((256 - t) as i16);
            let mut i = 0;
            while i + 4 <= n {
                let pa = _mm_loadu_si128(a.as_ptr().add(i) as *const __m128i);
                let pb = _mm_loadu_si128(b.as_ptr().add(i) as *const __m128i);
                let lo = _mm_add_epi16(
                    _mm_mullo_epi16(_mm_unpacklo_epi8(pa, zero), wa),
                    _mm_mullo_epi16(_mm_unpacklo_epi8(pb, zero), wb),
                );
                let hi = _mm_add_epi16(
                    _mm_mullo_epi16(_mm_unpackhi_epi8(pa, zero), wa),
                    _mm_mullo_epi16(_mm_unpackhi_epi8(pb, zero), wb),
                );
                let out = _mm_packus_epi16(_mm_srli_epi16(lo, 8), _mm_srli_epi16(hi, 8));
                _mm_storeu_si128(dst.as_mut_ptr().add(i) as *mut __m128i, out);
                i += 4;
            }
            i
        }
    };
    #[cfg(not(target_arch = "x86_64"))]
    let done = 0;
    for i in done..n {
        dst[i] = lerp_px(a[i], b[i], t);
    }
}

/// Convert a 0..0.8 dim amount into a 0..=256 brightness factor.
pub fn brightness(dim: f32) -> u32 {
    ((1.0 - dim) * 256.0).round().clamp(0.0, 256.0) as u32
}

#[inline]
pub fn dim_px(p: u32, k: u32) -> u32 {
    let rb = (((p & 0x00FF_00FF) * k) >> 8) & 0x00FF_00FF;
    let g = (((p & 0x0000_FF00) * k) >> 8) & 0x0000_FF00;
    (p & 0xFF00_0000) | rb | g
}

#[inline]
pub fn dim_copy(src: &[u32], dst: &mut [u32], k: u32) {
    if k >= 256 {
        dst.copy_from_slice(src);
        return;
    }
    let n = dst.len().min(src.len());
    let (src, dst) = (&src[..n], &mut dst[..n]);
    #[cfg(target_arch = "x86_64")]
    let done = {
        use std::arch::x86_64::*;
        // SAFETY: SSE2 is part of the x86_64 baseline and every access stays within `n`.
        unsafe {
            let zero = _mm_setzero_si128();
            let k = k as i16;
            // Lanes are B, G, R, A; alpha is scaled by 256 and stays unchanged.
            let w = _mm_set_epi16(256, k, k, k, 256, k, k, k);
            let mut i = 0;
            while i + 4 <= n {
                let p = _mm_loadu_si128(src.as_ptr().add(i) as *const __m128i);
                let lo = _mm_srli_epi16(_mm_mullo_epi16(_mm_unpacklo_epi8(p, zero), w), 8);
                let hi = _mm_srli_epi16(_mm_mullo_epi16(_mm_unpackhi_epi8(p, zero), w), 8);
                _mm_storeu_si128(dst.as_mut_ptr().add(i) as *mut __m128i, _mm_packus_epi16(lo, hi));
                i += 4;
            }
            i
        }
    };
    #[cfg(not(target_arch = "x86_64"))]
    let done = 0;
    for i in done..n {
        dst[i] = dim_px(src[i], k);
    }
}

#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Small deterministic PRNG (xorshift32).
pub struct Rng(pub u32);

impl Rng {
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

#[inline]
pub fn hash2(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841);
    h ^= h >> 13;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 16;
    (h & 0xFFFF) as f32 / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_row_matches_scalar() {
        let mut rng = Rng(7);
        let a: Vec<u32> = (0..37).map(|_| rng.next_u32()).collect();
        let b: Vec<u32> = (0..37).map(|_| rng.next_u32()).collect();
        let mut out = vec![0; 37];
        for t in 0..=256 {
            lerp_row(&a, &b, &mut out, t);
            for i in 0..37 {
                assert_eq!(out[i], lerp_px(a[i], b[i], t));
            }
        }
    }

    #[test]
    fn dim_copy_matches_scalar() {
        let mut rng = Rng(11);
        let src: Vec<u32> = (0..37).map(|_| rng.next_u32()).collect();
        let mut out = vec![0; 37];
        for k in 0..=256 {
            dim_copy(&src, &mut out, k);
            for i in 0..37 {
                assert_eq!(out[i], dim_px(src[i], k));
            }
        }
    }
}
