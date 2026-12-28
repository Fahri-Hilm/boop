"""Build the additional boop characters.

The faces are derived from the default character's artwork: its head is
cleaned, warped into new shapes and recolored, and its eyes, brows, nose and
mouth are reshaped per character. Hair and accessories are painted with the
same cel shading, ink and grain. Shared hands are tinted at runtime.
"""
import io
import math
import random
import shutil
import sys
from pathlib import Path

import numpy as np
import resvg_py
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "assets" / "characters" / "fj"
OUT = ROOT / "assets" / "characters"
N = 1024
CX = 507
INK = np.array([26.0, 14.0, 10.0], np.float32)
SKIN_REF = np.array([217.0, 136.0, 83.0], np.float32)
REF_LUM = float(0.3 * SKIN_REF[0] + 0.59 * SKIN_REF[1] + 0.11 * SKIN_REF[2])
YY, XX = np.mgrid[0:N, 0:N].astype(np.float32)

# Working region for everything drawn on the head.
HX0, HY0, HW, HH = 267, 0, 480, 600
HY, HX = np.mgrid[HY0:HY0 + HH, HX0:HX0 + HW].astype(np.float32)


def load(name):
    return np.asarray(Image.open(BASE / f"{name}.png").convert("RGBA")).astype(np.float32)


def to_img(a):
    a = np.clip(np.round(a), 0, 255).astype(np.uint8)
    a[a[..., 3] == 0] = 0
    return Image.fromarray(a, "RGBA")


def rgb(h):
    h = h.lstrip("#")
    return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], np.float32)


def lum(a):
    return 0.3 * a[..., 0] + 0.59 * a[..., 1] + 0.11 * a[..., 2]


def mixc(a, b, t):
    return a + (b - a) * t


def blur(m, r):
    if r <= 0:
        return m
    # Pillow cannot blur float images, so blur in 8-bit fixed point.
    lo, hi = float(m.min()), float(m.max())
    if hi - lo < 1e-6:
        return m.copy()
    q = ((m - lo) / (hi - lo) * 255).astype(np.uint8)
    b = np.asarray(Image.fromarray(q).filter(ImageFilter.GaussianBlur(r))).astype(np.float32) / 255
    return b * (hi - lo) + lo


def boxblur(m, r):
    """Separable float box blur."""
    r = int(r)
    if r <= 0:
        return m.copy()
    out = m.astype(np.float32)
    for ax in (0, 1):
        pad = [(0, 0)] * out.ndim
        pad[ax] = (r + 1, r)
        p = np.pad(out, pad, mode="edge")
        c = np.cumsum(p, axis=ax, dtype=np.float64)
        n = out.shape[ax]
        hi = np.take(c, np.arange(2 * r + 1, 2 * r + 1 + n), axis=ax)
        lo = np.take(c, np.arange(0, n), axis=ax)
        out = ((hi - lo) / (2 * r + 1)).astype(np.float32)
    return out


def gblur(m, r):
    k = max(1, int(round(r * 0.8)))
    return boxblur(boxblur(boxblur(m, k), k), k)


def dilate(m, r):
    im = Image.fromarray((np.clip(m, 0, 1) * 255).astype(np.uint8))
    k = int(r) * 2 + 1
    return np.asarray(im.filter(ImageFilter.MaxFilter(k))).astype(np.float32) / 255


def erode(m, r):
    im = Image.fromarray((np.clip(m, 0, 1) * 255).astype(np.uint8))
    k = int(r) * 2 + 1
    return np.asarray(im.filter(ImageFilter.MinFilter(k))).astype(np.float32) / 255


def shift(m, dx, dy):
    out = np.zeros_like(m)
    h, w = m.shape[:2]
    dx, dy = int(round(dx)), int(round(dy))
    ys0, ys1 = max(0, dy), min(h, h + dy)
    xs0, xs1 = max(0, dx), min(w, w + dx)
    out[ys0:ys1, xs0:xs1] = m[ys0 - dy:ys1 - dy, xs0 - dx:xs1 - dx]
    return out


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def sample(img, sx, sy):
    """Bilinear sampling of an HxW or HxWxC array."""
    h, w = img.shape[:2]
    sx = np.clip(sx, 0, w - 1.001)
    sy = np.clip(sy, 0, h - 1.001)
    x0 = sx.astype(np.int32)
    y0 = sy.astype(np.int32)
    fx = sx - x0
    fy = sy - y0
    if img.ndim == 3:
        fx = fx[..., None]
        fy = fy[..., None]
    a = img[y0, x0]
    b = img[y0, x0 + 1]
    c = img[y0 + 1, x0]
    d = img[y0 + 1, x0 + 1]
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy


def fill_holes(val, known, iters=80):
    """Diffuse known values into unknown pixels."""
    val = val.astype(np.float32).copy()
    w = known.astype(np.float32)
    v = val * (w[..., None] if val.ndim == 3 else w)
    # Coarse-to-fine normalized blur fill.
    acc = np.zeros_like(v)
    got = np.zeros_like(w)
    for r in (2, 4, 8, 16, 32, 64):
        bw = gblur(w, r)
        bv = gblur(v, r)
        est = bv / np.maximum(bw, 1e-5)[..., None] if val.ndim == 3 else bv / np.maximum(bw, 1e-5)
        take = (got == 0) & (bw > 0.08)
        acc[take] = est[take]
        got[take] = 1
    out = np.where((w > 0)[..., None] if val.ndim == 3 else (w > 0), val, acc)
    hole = w == 0
    for _ in range(iters // 8):
        sm = gblur(out, 2)
        out[hole] = sm[hole]
    return out


# ---------------------------------------------------------------- source art

BODY = load("body")
BL = lum(BODY)


def make_grain():
    """High-frequency grain lifted from the original cheek."""
    patch = BL[252:300, 528:596]
    g = patch - gblur(patch, 3)
    g = g / (g.std() + 1e-6)
    tile = np.concatenate([g, g[:, ::-1]], 1)
    tile = np.concatenate([tile, tile[::-1]], 0)
    reps = (N // tile.shape[0] + 1, N // tile.shape[1] + 1)
    return np.tile(tile, reps)[:N, :N].astype(np.float32)


GRAIN = make_grain()
HGRAIN = GRAIN[HY0:HY0 + HH, HX0:HX0 + HW]


def noise(seed, scale, shape=(HH, HW)):
    rng = np.random.default_rng(seed)
    h, w = shape
    small = rng.random((h // scale + 2, w // scale + 2)).astype(np.float32)
    im = Image.fromarray(small, "F").resize((w + scale * 2, h + scale * 2), Image.BICUBIC)
    return np.asarray(im)[:h, :w].astype(np.float32)


WOBBLE = noise(5, 12) - 0.5
MOTTLE = noise(9, 20) - 0.5


# ---------------------------------------------------------------- vector helpers

def svg_mask(body, region=True):
    if region:
        x0, y0, w, h = HX0, HY0, HW, HH
    else:
        x0, y0, w, h = 0, 0, N, N
    doc = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x0} {y0} {w} {h}">'
           f'<g fill="#fff" stroke-linejoin="round" stroke-linecap="round">{body}</g></svg>')
    data = resvg_py.svg_to_bytes(svg_string=doc, skip_system_fonts=True)
    im = Image.open(io.BytesIO(bytes(data))).convert("RGBA")
    return np.asarray(im)[..., 3].astype(np.float32) / 255


def P(d):
    return f'<path d="{d}"/>'


def S(d, w):
    return f'<path d="{d}" fill="none" stroke="#fff" stroke-width="{w}"/>'


def E(cx, cy, rx, ry, rot=0):
    t = f' transform="rotate({rot:.1f} {cx:.1f} {cy:.1f})"' if rot else ""
    return f'<ellipse cx="{cx:.1f}" cy="{cy:.1f}" rx="{rx:.1f}" ry="{ry:.1f}"{t}/>'


def C(cx, cy, r):
    return f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}"/>'


def mask(body):
    if not body:
        return np.zeros((HH, HW), np.float32)
    return svg_mask(body)


def shape(d):
    return mask(P(d))


def stroke(d, w):
    return mask(S(d, w))


def spline(pts, closed=False, n=8):
    p = np.asarray(pts, np.float32)
    k = len(p)
    out = []
    rng = range(k) if closed else range(k - 1)
    for i in rng:
        p0 = p[(i - 1) % k] if closed or i > 0 else p[i]
        p1 = p[i]
        p2 = p[(i + 1) % k]
        p3 = p[(i + 2) % k] if closed or i + 2 < k else p2
        for j in range(n):
            t = j / n
            t2, t3 = t * t, t * t * t
            q = 0.5 * ((2 * p1) + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t2 + (-p0 + 3 * p1 - 3 * p2 + p3) * t3)
            out.append(q)
    if not closed:
        out.append(p[-1])
    return np.asarray(out, np.float32)


def poly(pts, closed=True):
    s = "M " + " L ".join(f"{x:.2f} {y:.2f}" for x, y in pts)
    return s + (" Z" if closed else "")


def smooth(pts, closed=True):
    return poly(spline(pts, closed), closed)


def sym(half):
    """Mirror a left-half outline (top center to bottom center)."""
    return list(half) + [(2 * CX - x, y) for x, y in reversed(half[1:-1])]


def taper_d(pts, w, a=0.15, b=0.15, peak=0.5, raw=False):
    """Filled tapered stroke along a spline."""
    s = np.asarray(pts, np.float32) if raw else spline(pts, False, 10)
    d = np.gradient(s, axis=0)
    ln = np.linalg.norm(d, axis=1, keepdims=True) + 1e-6
    nrm = np.stack([-d[:, 1], d[:, 0]], 1) / ln
    seg = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(s, axis=0), axis=1))])
    t = seg / max(seg[-1], 1e-6)
    prof = np.where(t < peak, a + (1 - a) * np.sin(np.clip(t / peak, 0, 1) * math.pi / 2),
                    b + (1 - b) * np.sin(np.clip((1 - t) / (1 - peak), 0, 1) * math.pi / 2))
    hw = (w * 0.5 * prof)[:, None]
    left = s + nrm * hw
    right = s - nrm * hw
    return poly(np.concatenate([left, right[::-1]]))


def T(pts, w, **kw):
    return P(taper_d(pts, w, **kw))


# ---------------------------------------------------------------- layers

class Layer:
    """Premultiplied-free RGBA canvas over the head region."""

    def __init__(self):
        self.c = np.zeros((HH, HW, 3), np.float32)
        self.a = np.zeros((HH, HW), np.float32)

    def paint(self, m, color, opacity=1.0):
        m = np.clip(m * opacity, 0, 1)
        rows = np.where(m.max(1) > 0.002)[0]
        if not len(rows):
            return self
        cols = np.where(m.max(0) > 0.002)[0]
        sl = (slice(rows[0], rows[-1] + 1), slice(cols[0], cols[-1] + 1))
        mm = m[sl]
        color = np.asarray(color, np.float32)
        col = color[sl] if color.ndim == 3 else color
        a = self.a[sl]
        na = mm + a * (1 - mm)
        w = (mm / np.maximum(na, 1e-6))[..., None]
        self.c[sl] = self.c[sl] * (1 - w) + col * w
        self.a[sl] = na
        return self

    def over(self, other):
        return self.paint(other.a, other.c)

    def full(self):
        out = np.zeros((N, N, 4), np.float32)
        out[HY0:HY0 + HH, HX0:HX0 + HW, :3] = self.c
        out[HY0:HY0 + HH, HX0:HX0 + HW, 3] = self.a * 255
        return out


def comp(dst, src):
    """Composite a full RGBA array over another."""
    sa = src[..., 3:4] / 255
    da = dst[..., 3:4] / 255
    na = sa + da * (1 - sa)
    w = sa / np.maximum(na, 1e-6)
    dst[..., :3] = dst[..., :3] * (1 - w) + src[..., :3] * w
    dst[..., 3:4] = na * 255
    return dst


def comp_layer(dst, layer):
    sub = dst[HY0:HY0 + HH, HX0:HX0 + HW]
    src = np.concatenate([layer.c, (layer.a * 255)[..., None]], -1)
    comp(sub, src)
    return dst


def grainy(color, amt=0.035):
    col = np.asarray(color, np.float32)
    g = 1 + HGRAIN * amt * 0.7 + MOTTLE * amt * 0.6
    return col[None, None, :] * g[..., None]


def ink_edge(m, w=3.2):
    """Outline ring around a mask with a slightly uneven weight."""
    b = gblur(m, max(1.0, w * 0.6))
    thr = 0.5 + WOBBLE * 0.12
    outer = smoothstep(thr - 0.36, thr - 0.18, b)
    inner = smoothstep(thr + 0.18, thr + 0.36, b)
    return np.clip(outer - inner, 0, 1) * smoothstep(0.02, 0.08, b)


def skin_rgb(skin, ratio):
    """Recolor a shading ratio with the runtime skin formula, keeping ink dark."""
    col = skin[None, None, :] * ratio[..., None]
    # Keep the darkest linework close to the original ink.
    k = smoothstep(0.42, 0.18, ratio)[..., None]
    return col * (1 - k) + INK[None, None, :] * k


# ---------------------------------------------------------------- torso

def full_mask(pts):
    im = Image.new("L", (N * 2, N * 2), 0)
    ImageDraw.Draw(im).polygon([(x * 2, y * 2) for x, y in pts], fill=255)
    return np.asarray(im.resize((N, N), Image.BOX)).astype(np.float32) / 255


COLLAR = [(434, 392), (444, 406), (460, 421), (480, 429), (507, 434), (534, 429), (552, 420), (568, 405), (578, 392)]


def build_torso():
    """Return the torso luminance, alpha and skin mask with head, neck and chain removed."""
    r, g, b, a = (BODY[..., i] for i in range(4))
    L = BL.copy()
    sat = (r - b) / np.maximum(r, 1)

    # Chain and pendant.
    reg = (XX > 418) & (XX < 598) & (YY > 350) & (YY < 620)
    gold = reg & (r - b > 45) & (g - b > 22) & (r - g < 95) & (r > 60)
    grom = np.zeros_like(gold)
    for ex in (467, 541):
        grom |= ((XX - ex) ** 2 + (YY - 472) ** 2) < 11 ** 2
    gold &= ~grom
    hole = dilate(gold.astype(np.float32), 4) > 0.5
    pend = full_mask([(484, 530), (528, 530), (528, 560), (526, 594), (512, 616), (490, 616), (474, 594), (476, 556)]) > 0.5
    hole |= pend
    hole &= reg
    hole &= ~grom
    t = np.clip((YY - 480) / 150, 0, 1)
    strings = (YY > 476) & ((np.abs(XX - (469 - 4 * t)) <= 6.5) | (np.abs(XX - (540 + 5 * t)) <= 6.5))
    hole &= ~strings

    # Head and neck region.
    collar = spline(COLLAR, False, 6)
    ys_ = np.arange(280, 346, 4, dtype=np.float32)
    hw_ = profile(SRC_PROFILE, ys_) + 5
    right = [(CX + h, y) for h, y in zip(hw_, ys_)]
    left = [(CX - h, y) for h, y in zip(hw_[::-1], ys_[::-1])]
    head_pts = [(340, 0), (680, 0), (680, 284)] + right + [(571, 350), (571, 384)]
    head_pts += [tuple(p) for p in collar[::-1]]
    head_pts += [(440, 384), (440, 350)] + left + [(340, 284)]
    head = full_mask(head_pts)
    headb = head > 0.5

    y0, y1, x0, x1 = 270, 640, 330, 690
    sub = L[y0:y1, x0:x1]
    hs = hole[y0:y1, x0:x1]
    hb = headb[y0:y1, x0:x1]
    ss = strings[y0:y1, x0:x1]
    gs = grom[y0:y1, x0:x1]
    cloth = (sat[y0:y1, x0:x1] < 0.3) & (a[y0:y1, x0:x1] > 200)
    known = ~hs & ~hb & ~ss & ~gs & cloth & (sub > 120)
    filled = fill_holes(sub, known)
    # Restore a little cloth texture in the repaired area.
    filled = filled + GRAIN[y0:y1, x0:x1] * 2.0
    sub[hs & ~hb] = filled[hs & ~hb]

    # Hood interior behind the head.
    rim = spline([(398, 294.5), (420, 293.5), (440, 292), (507, 290), (574, 292), (594, 294), (616, 297.5)], False, 6)
    back = full_mask([tuple(p) for p in rim] + [(620, 360), (600, 450), (414, 450), (394, 360)])
    # Continue the hood interior behind the head.
    inner = 168 - np.clip(YY - 290, 0, 120) * 0.2 + GRAIN * 1.5
    fold = svg_mask(S("M 410 318 Q 440 330 446 370", 3) + S("M 604 318 Q 574 330 568 370", 3), False)
    inner = inner - 30 * fold
    L = L * (1 - head) + inner * head
    alpha = a / 255
    alpha = alpha * (1 - head) + back * head

    # Redraw the collar edge.
    lay = svg_mask(S(poly(collar, False), 3.0), False)
    L = L * (1 - lay) + 50 * lay
    alpha = np.maximum(alpha, lay)

    # Reconnect the V-neck lines that the chain crossed.
    vlines = svg_mask(S("M 446 420 Q 470 452 507 494", 2.0) + S("M 568 420 Q 544 452 507 494", 2.0), False)
    vlines *= hole
    L = L * (1 - vlines * 0.7) + 90 * vlines * 0.7

    # Grommets become part of the outfit.
    L = np.where(grom & (sat > 0.3), L * 1.05, L)

    skin = ((YY > 640) & (a > 0) & (sat > 0.3)).astype(np.float32)
    # Include the dark wrist outlines in the skin region.
    near = dilate(skin, 2) > 0.5
    skin = np.maximum(skin, (near & (YY > 640) & (BL < 90) & (a > 0)).astype(np.float32))
    skin = blur(skin, 0.5)

    # Smooth the wrist boundary at the cuffs and trace a continuous outline.
    cuff = np.maximum(
        smoothstep(128, 140, XX) * smoothstep(280, 266, XX) * smoothstep(670, 680, YY) * smoothstep(756, 742, YY),
        smoothstep(730, 746, XX) * smoothstep(880, 870, XX) * smoothstep(664, 674, YY) * smoothstep(760, 744, YY))
    field = gblur(smoothstep(0.24, 0.5, sat) * (a > 0) * (YY > 640), 1.6)
    clean = smoothstep(0.42, 0.62, field)
    skin = skin * (1 - cuff) + clean * cuff
    edge = smoothstep(0.12, 0.34, field) * smoothstep(0.9, 0.62, field)
    # Only where the wrist meets the sleeve.
    edge = edge * cuff * (a > 200)

    # Lightly smooth the cloth grain so the quantized layer stays compact.
    Ls = gblur(L, 1)
    L = np.where(np.abs(L - Ls) < 8, Ls, L)
    return L, alpha, skin, edge


def torso_for(outfit, skin):
    cloth = outfit[None, None, :] * (TORSO_L / 225.0)[..., None]
    sk = skin[None, None, :] * (BL / REF_LUM)[..., None]
    m = TORSO_SKIN[..., None]
    out = np.zeros((N, N, 4), np.float32)
    out[..., :3] = cloth * (1 - m) + sk * m
    line = mixc(INK, skin * 0.4, 0.45)
    e = (TORSO_CUFF * 0.92)[..., None]
    out[..., :3] = out[..., :3] * (1 - e) + line * e
    out[..., 3] = TORSO_A * 255
    return out


COLLAR_CLIP = svg_mask(P(poly([(x, y - 1.2) for x, y in spline(COLLAR, False, 6)] + [(700, 380), (700, 700), (300, 700), (300, 380)])))


# ---------------------------------------------------------------- clean face

SRC_PROFILE = np.array([
    (80, 0), (86, 40), (100, 72), (120, 96), (145, 110), (175, 116), (200, 115), (230, 111),
    (250, 110), (270, 106), (290, 99), (300, 94), (310, 87), (320, 79), (330, 70), (340, 59),
    (350, 47), (360, 35), (370, 20), (376, 0)], np.float32)


def profile(pts, ys):
    pts = np.asarray(pts, np.float32)
    s = spline(pts, False, 8)
    order = np.argsort(s[:, 0])
    s = s[order]
    return np.interp(ys, s[:, 0], s[:, 1], left=0, right=0).astype(np.float32)


def clean_face():
    """Original face shading with features, facial hair and cap shadow removed."""
    ratio = BL / REF_LUM
    ys = np.arange(N, dtype=np.float32)
    hw = profile(SRC_PROFILE, ys)
    inside = (np.abs(XX - CX) < hw[:, None] - 7) & (YY > 178) & (YY < 350)
    feat = np.zeros((N, N), bool)
    feat |= (YY > 188) & (YY < 256) & (XX > 400) & (XX < 616)
    feat |= (XX > 482) & (XX < 526) & (YY > 232) & (YY < 302)
    feat |= (XX > 456) & (XX < 560) & (YY > 292) & (YY < 360)
    known = inside & ~feat & (ratio > 0.7) & (ratio < 1.12)

    # Separate lit and shadow regions so the cel edge stays crisp.
    sh_edge = np.interp(ys, [80, 140, 180, 240, 270, 300, 330, 360, 380],
                        [470, 436, 420, 421, 425, 438, 458, 488, 506]).astype(np.float32)
    shadow = XX < sh_edge[:, None]
    lit_v = float(np.median(ratio[known & ~shadow]))
    sh_v = float(np.median(ratio[known & shadow]))
    y0, y1, x0, x1 = 60, 400, 370, 650
    sub = ratio[y0:y1, x0:x1]
    out = np.zeros_like(sub)
    for side, base in ((False, lit_v), (True, sh_v)):
        k = known[y0:y1, x0:x1] & (shadow[y0:y1, x0:x1] == side)
        # Gentle large-scale variation from the original painting.
        w = gblur(k.astype(np.float32), 12)
        v = gblur(np.where(k, sub, 0), 12) / np.maximum(w, 1e-4)
        v = base + (v - base) * np.clip(w * 3, 0, 1) * 0.6
        sel = shadow[y0:y1, x0:x1] == side
        out[sel] = v[sel]
    out = gblur(out, 1)
    # Darker rim just inside the outline, as in the original.
    rim = smoothstep(0, 10, (hw[:, None] - np.abs(XX - CX))[y0:y1, x0:x1])
    out = out * (0.93 + 0.07 * rim)
    res = out + GRAIN[y0:y1, x0:x1] * 0.013
    full = np.ones((N, N), np.float32)
    full[y0:y1, x0:x1] = res
    return full


FACE_SRC = clean_face()
TORSO_L, TORSO_A, TORSO_SKIN, TORSO_CUFF = build_torso()


def extract_ear(side):
    """Original ear shading without the earring."""
    ratio = (BL / REF_LUM).copy()
    if side < 0:
        x0, x1 = 364, 408
    else:
        x0, x1 = 606, 652
    y0, y1 = 194, 284
    sub = ratio[y0:y1, x0:x1].copy()
    al = BODY[y0:y1, x0:x1, 3] / 255
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    ex = 392 if side < 0 else 624
    ring = ((xx - ex) ** 2 + (yy - 269) ** 2) < 9.5 ** 2
    known = ~ring & (al > 0.9) & (sub > 0.6)
    f = fill_holes(sub, known)
    sub[ring] = f[ring] + GRAIN[y0:y1, x0:x1][ring] * 0.012
    # Keep only the ear itself, with a clean outline.
    pts = [(404, 206), (388, 198), (374, 204), (370, 222), (373, 244), (380, 262), (388, 274), (398, 277), (406, 270)]
    if side > 0:
        pts = [(2 * CX + 1 - x, y) for x, y in pts]
    d = smooth(pts)
    em = svg_mask(P(d), False)[y0:y1, x0:x1]
    edge = svg_mask(S(d, 3.2), False)[y0:y1, x0:x1]
    inner = erode(em, 3)
    known2 = (inner > 0.5) & ~ring & (al > 0.9) & (sub > 0.55)
    f2 = fill_holes(sub, known2)
    keep = (inner > 0.5) & (al > 0.9)
    keep &= ~((sub < 0.5) & (erode(em, 6) < 0.5))
    sub = np.where(keep, sub, f2 + GRAIN[y0:y1, x0:x1] * 0.012)
    sub = sub * (1 - edge) + 0.1 * edge
    al = np.maximum(em, edge)
    return sub, al, x0, y0


EARS = {s: extract_ear(s) for s in (-1, 1)}


def extract_nose():
    x0, y0, x1, y1 = 486, 234, 522, 298
    src = BL[y0:y1, x0:x1] / REF_LUM
    base = FACE_SRC[y0:y1, x0:x1]
    d = np.clip(src / np.maximum(base, 0.3), 0, 1.2)
    d = np.where(d > 0.95, 1.0, d)
    return d.astype(np.float32), x0, y0


NOSE = extract_nose()


def extract_brow():
    """Texture of the original left eyebrow."""
    x0, y0, x1, y1 = 408, 194, 492, 224
    sub = BL[y0:y1, x0:x1]
    m = smoothstep(110, 60, sub)
    tex = np.clip(sub / 40.0, 0.5, 1.8)
    return m, tex, x0, y0


BROW = extract_brow()


# ---------------------------------------------------------------- eyes source

def eye_features(name):
    """Split an original eye layer into its non-skin features."""
    e = load(name)
    r, g, b, a = (e[..., i] for i in range(4))
    L = lum(e)
    warm = r - b
    # Skin is warm and mid-bright.
    skinness = smoothstep(35, 75, warm) * smoothstep(70, 110, L)
    feat = (1 - skinness) * (a / 255)
    # Drop the stray brow fragment at the top of the patch.
    feat *= smoothstep(216, 220, YY)
    return e, feat


def build_eye_src():
    out = {}
    for n in ("eyes_open", "eyes_closed"):
        out[n] = eye_features(n)
    return out


EYE_SRC = build_eye_src()
SRC_EYE = {-1: (452.0, 234.0), 1: (562.5, 234.0)}


def iris_sprite():
    e = EYE_SRC["eyes_open"][0]
    cx, cy, R = 452, 234, 14
    sub = e[cy - R:cy + R + 1, cx - R:cx + R + 1].copy()
    yy, xx = np.mgrid[-R:R + 1, -R:R + 1].astype(np.float32)
    d = np.sqrt((xx + 0.4) ** 2 + (yy - 0.4) ** 2)
    al = smoothstep(12.8, 11.8, d)
    # Rebuild the parts of the iris hidden by the lids.
    L = lum(sub)
    warm = sub[..., 0] - sub[..., 2]
    bad = ((warm > 20) & (L > 50)) | ((L > 200) & (d > 9)) | (yy < -8) | (yy > 8.5)
    ring = np.where(d[..., None] > 10.5, np.array([10, 14, 20], np.float32), np.array([95, 150, 195], np.float32))
    sub[..., :3] = np.where(bad[..., None], ring, sub[..., :3])
    edge = smoothstep(10.6, 11.6, d)[..., None]
    sub[..., :3] = sub[..., :3] * (1 - edge) + np.array([10, 14, 20], np.float32) * edge
    return sub, al, R


IRIS = iris_sprite()


def sclera_src(side):
    """Original open eye with the iris removed."""
    e, f = EYE_SRC["eyes_open"]
    cx, cy = SRC_EYE[side]
    x0, y0 = int(cx) - 50, int(cy) - 22
    sub = e[y0:y0 + 44, x0:x0 + 100, :3].copy()
    fm = f[y0:y0 + 44, x0:x0 + 100].copy()
    yy, xx = np.mgrid[0:44, 0:100].astype(np.float32)
    L = lum(sub)
    white = (L > 200) & (fm > 0.5)
    d = np.sqrt((xx - 50) ** 2 + (yy - 22.5) ** 2)
    iris = d < 14.5
    # Trace the lid contours column by column.
    top = np.full(100, np.nan)
    bot = np.full(100, np.nan)
    for x in range(100):
        col = np.where((L[:, x] < 90) & (fm[:, x] > 0.5) & (yy[:, x] > 6))[0]
        if len(col):
            top[x] = col[0]
        wcol = np.where(white[:, x] & ~iris[:, x])[0]
        if len(wcol) > 1:
            bot[x] = wcol[-1]
    xs = np.arange(100)
    ok = ~np.isnan(bot)
    lo, hi = xs[ok][0], xs[ok][-1]
    botf = np.interp(xs, xs[ok], bot[ok])
    okt = ~np.isnan(top)
    topf = np.interp(xs, xs[okt], top[okt])
    # Smooth the contours.
    k = np.ones(5) / 5
    botf = np.convolve(np.pad(botf, 2, mode="edge"), k, "valid")
    topf = np.convolve(np.pad(topf, 2, mode="edge"), k, "valid")
    # Remove the small kink in the upper lid near the inner corner.
    inner = (hi - 16, hi - 5) if side < 0 else (lo + 5, lo + 16)
    i0, i1 = inner
    seg = np.linspace(topf[i0], topf[i1], i1 - i0 + 1)
    topf[i0:i1 + 1] = seg
    topf[i0 - 2:i1 + 3] = np.convolve(np.pad(topf[i0 - 4:i1 + 5], 0, mode="edge"), k, "valid")
    span = (xx >= lo - 2) & (xx <= hi + 2)
    interior = (span & (yy >= topf[None, :] + 2) & (yy <= botf[None, :] + 0.5)).astype(np.float32)
    lid = ((fm > 0.3) & (L < 140) & (yy <= topf[None, :] + 6) & (yy >= topf[None, :] - 1) & span).astype(np.float32)
    lid = np.maximum(lid, ((yy >= topf[None, :]) & (yy <= topf[None, :] + 3) & span).astype(np.float32))
    base = sub.copy()
    sclera = np.zeros_like(sub)
    for y in range(44):
        row = white[y] & ~iris[y]
        sclera[y] = np.median(sub[y][row], 0) if row.sum() > 2 else (246, 243, 238)
    fillm = (interior > 0) & (lid == 0)
    repl = fillm & (iris | ~white)
    base[repl] = sclera[repl]
    # Lid shadow on the sclera.
    sh = np.clip(1 - (yy - topf[None, :] - 4) / 5, 0, 1) * fillm
    base = base * (1 - 0.12 * sh[..., None])
    base[lid > 0] = np.minimum(base[lid > 0], 40)
    # Lower lid line.
    low = (span & (np.abs(yy - botf[None, :] - 0.5) < 1.0) & (xx > lo + 4) & (xx < hi - 4)).astype(np.float32)
    base[low > 0] = (60, 40, 32)
    # Keep the original outer corner of the lash line.
    corner = ((fm > 0.4) & (L < 80) & (yy > 6) & (yy < 30)).astype(np.float32)
    corner *= (xx < lo + 6) | (xx > hi - 6)
    alpha = np.maximum.reduce([interior, lid, low, corner])
    base[(corner > 0) & (interior == 0)] = INK
    # The upper lid is redrawn per character; keep the sclera and lower lid.
    body_m = ((interior > 0) | (low > 0)).astype(np.float32)
    body_m *= (yy >= topf[None, :] + 1)
    base[(body_m > 0) & (lid > 0)] = sclera[(body_m > 0) & (lid > 0)] * 0.88
    alpha = blur(body_m, 0.6)
    contour = (topf, botf, lo, hi)
    return base, alpha.astype(np.float32), body_m, contour, x0, y0


SCLERA = {s: sclera_src(s) for s in (-1, 1)}


# ---------------------------------------------------------------- mouth source

def mouth_src(name):
    m = load(name)
    x0, y0, x1, y1 = 466, 310, 548, 358
    sub = m[y0:y1, x0:x1]
    r, g, b, a = (sub[..., i] for i in range(4))
    L = lum(sub)
    warm = (r - b) > 70
    skinness = warm & (L > 105) & (g > r * 0.5)
    feat = ((~skinness) & (a > 128)).astype(np.float32)
    # Keep only the mouth interior region.
    yy, xx = np.mgrid[y0:y1, x0:x1]
    feat *= (np.abs(xx - 506) < 36)
    return sub[..., :3].copy(), feat, x0, y0


MOUTH_SRC = {n: mouth_src(n) for n in ("mouth_1", "mouth_2", "mouth_3", "mouth_yawn")}


# ---------------------------------------------------------------- face model

class Face:
    def __init__(self, **kw):
        self.skin = "#d98853"
        self.top = 92
        self.chin = 376
        self.width = 110
        self.cheek = 104
        self.jaw = 80
        self.chin_w = 30
        self.neck = 58
        self.eye_y = 234
        self.eye_dx = 55
        self.eye_sx = 1.0
        self.eye_sy = 1.0
        self.eye_tilt = 0.0
        self.eye_curve = 0.0
        self.lid = 0.0
        self.iris = "#3d6fb0"
        self.iris_s = 1.0
        self.lash = 0.0
        self.crease = 0.6
        self.brow = "#2a1c16"
        self.brow_w = 12
        self.brow_len = 40
        self.brow_y = 208
        self.brow_arch = 5
        self.brow_tilt = 6
        self.brow_taper = 0.3
        self.nose = "orig"
        self.nose_sx = 1.0
        self.nose_sy = 1.0
        self.nose_y = 290
        self.mouth_y = 321
        self.mouth_w = 30
        self.smile = 0.0
        self.lips = None
        self.lip_u = 0.0
        self.lip_l = 0.0
        self.mouth_fit = 1.0
        self.ear = 1.0
        self.blush = 0.0
        self.freckles = False
        self.cheekbone = 0.0
        self.shadow = 1.0
        self.__dict__.update(kw)
        self.sk = rgb(self.skin)
        self._build_profile()

    def _build_profile(self):
        w, ck, j, c = self.width, self.cheek, self.jaw, self.chin_w
        top, chin = self.top, self.chin
        ey, my = self.eye_y, self.mouth_y
        self.prof = [
            (top, 0), (top + 6, w * 0.36), (top + 20, w * 0.64), (top + 42, w * 0.86), (top + 70, w * 0.98),
            (ey - 20, w), (ey + 20, w * 0.99), (ey + 50, ck), (my - 4, j + (ck - j) * 0.45),
            (my + 16, j), (chin - 16, c + (j - c) * 0.45), (chin - 5, c), (chin, 0)]
        ys = np.arange(HY0, HY0 + HH, dtype=np.float32)
        self.hw = profile(self.prof, ys)

    def half(self, y):
        return float(self.hw[int(np.clip(y - HY0, 0, HH - 1))])

    def outline_pts(self, inset=0.0):
        ys = np.linspace(self.top, self.chin, 90)
        hw = np.maximum(profile(self.prof, ys) - inset, 0)
        left = [(CX - h, y) for h, y in zip(hw, ys)]
        right = [(CX + h, y) for h, y in zip(hw[::-1], ys[::-1])]
        return left + right[1:-1]

    def face_mask(self):
        if not hasattr(self, "_fm"):
            self._fm = shape(poly(self.outline_pts()))
        return self._fm

    def shading(self):
        """Warp the cleaned original face shading into this face."""
        ys = np.arange(HY0, HY0 + HH, dtype=np.float32)
        sy = np.interp(ys, [self.top, self.eye_y, self.mouth_y, self.chin], [80, 234, 321, 376]).astype(np.float32)
        src_hw = profile(SRC_PROFILE, sy)
        t = (HX - CX) / np.maximum(self.hw[:, None], 1)
        t = np.clip(t, -1, 1)
        sx = CX + t * np.maximum(src_hw[:, None] - 4, 0)
        ratio = sample(FACE_SRC, sx, np.broadcast_to(sy[:, None], sx.shape))
        if self.shadow != 1.0:
            ratio = 1 + (ratio - 1) * self.shadow
        return ratio

    def skin_col(self, k=1.0):
        return self.sk * k

    # ---- head
    def neck_layer(self):
        n = self.neck
        n = max(n, 56)
        pts = [(CX - n, 280), (CX - n, 340), (CX - n - 2, 370), (CX - max(n + 6, 68), 392), (CX - 76, 410), (CX - 74, 460),
               (CX + 74, 460), (CX + 76, 410), (CX + max(n + 6, 68), 392), (CX + n + 2, 370), (CX + n, 340), (CX + n, 280)]
        d = smooth(pts)
        m = shape(d)
        ratio = np.full((HH, HW), 0.9, np.float32)
        # Shadow cast by the chin.
        cast = shift(self.face_mask(), 6, 16)
        cast = gblur(cast, 1.0)
        ratio -= 0.18 * cast
        # Side shadow.
        side = shape(smooth([(CX - n - 30, 300), (CX - n + 12, 300), (CX - n + 8, 360), (CX - n - 2, 400), (CX - n - 30, 410)]))
        ratio -= 0.06 * gblur(side, 1.5)
        ratio += HGRAIN * 0.013
        lay = Layer().paint(m, skin_rgb(self.sk, ratio))
        lay.paint(ink_edge(m, 3.0), INK)
        lay.a *= 1 - COLLAR_CLIP
        return lay

    def ears_layer(self):
        lay = Layer()
        for s in (-1, 1):
            sub, al, x0, y0 = EARS[s]
            anchor_src = (398 if s < 0 else 617, 236)
            ax = CX + s * (self.half(self.eye_y) - 2)
            ay = self.eye_y + 2
            k = self.ear
            sx = (HX - ax) / k + anchor_src[0] - x0
            sy = (HY - ay) / k + anchor_src[1] - y0
            valid = (sx >= 0) & (sx < sub.shape[1] - 1) & (sy >= 0) & (sy < sub.shape[0] - 1)
            r = sample(sub, sx, sy)
            a = sample(al, sx, sy) * valid
            lay.paint(a, skin_rgb(self.sk, r))
        return lay

    def head_layer(self):
        m = self.face_mask()
        ratio = self.shading()
        # Eye socket shading.
        for s in (-1, 1):
            ex, ey = CX + s * self.eye_dx, self.eye_y
            d = ((HX - ex) / (36 * self.eye_sx)) ** 2 + ((HY - ey + 2) / (15 * self.eye_sy + 3)) ** 2
            ratio = ratio - 0.07 * smoothstep(1.3, 0.6, d)
        if self.cheekbone:
            s = -1
            pts = [(CX + s * (self.half(276) - 20), 276), (CX + s * (self.half(296) - 26), 296), (CX + s * (self.half(312) - 30), 310)]
            cb = mask(T(pts, 5, a=0.1, b=0.1))
            ratio = ratio - 0.1 * self.cheekbone * cb
        ratio = self.apply_nose(ratio)
        col = skin_rgb(self.sk, ratio)
        if self.blush:
            bm = np.zeros((HH, HW), np.float32)
            for s in (-1, 1):
                d = ((HX - (CX + s * (self.eye_dx + 8))) / 22) ** 2 + ((HY - (self.eye_y + 34)) / 11) ** 2
                bm = np.maximum(bm, smoothstep(1.4, 0.0, d))
            tint = col * np.array([1.04, 0.8, 0.82], np.float32)
            col = mixc(col, tint, (bm * self.blush)[..., None])
        if self.freckles:
            rnd = random.Random(7)
            dots = ""
            for s in (-1, 1):
                for _ in range(11):
                    x = CX + s * rnd.uniform(18, 76)
                    y = self.eye_y + rnd.uniform(22, 40)
                    dots += C(x, y, rnd.uniform(1.0, 1.8))
            fm = mask(dots)
            col = mixc(col, col * np.array([0.78, 0.62, 0.55], np.float32), (fm * 0.8)[..., None])
        lay = Layer().paint(m, col)
        self.ratio = ratio
        return lay

    def outline_layer(self, lay):
        lay.paint(ink_edge(self.face_mask(), 3.6), INK)

    # ---- nose
    def apply_nose(self, ratio):
        d, x0, y0 = NOSE
        # Original nose tip sits near (505, 290).
        sx = (HX - CX) / self.nose_sx + 505 - x0
        sy = (HY - self.nose_y) / self.nose_sy + 290 - y0
        valid = (sx >= 0) & (sx < d.shape[1] - 1) & (sy >= 0) & (sy < d.shape[0] - 1)
        nd = np.where(valid, sample(d, sx, sy), 1.0)
        k = self.nose_sx
        y = self.nose_y
        if self.nose == "orig":
            return ratio * nd
        if self.nose == "long":
            ratio = ratio * nd
            wing = mask(T([(CX - 12 * k, y - 8), (CX - 16 * k, y - 2), (CX - 10 * k, y + 2)], 2.6))
            return ratio * (1 - wing * 0.85)
        if self.nose in ("wide", "soft", "button"):
            ww = {"wide": 22, "soft": 16, "button": 13}[self.nose] * k
            hh = {"wide": 13, "soft": 11, "button": 9}[self.nose]
            top = {"wide": self.eye_y + 8, "soft": self.eye_y + 10, "button": y - 26}[self.nose]
            # Cel shadow along the bridge and under the tip.
            sh = shape(smooth([(CX - 5, top), (CX - 8 * k, y - hh - 6), (CX - ww * 0.75, y - hh), (CX - ww, y - 3),
                               (CX - ww * 0.7, y + 4), (CX, y + 6), (CX + ww * 0.7, y + 4), (CX + ww, y - 3),
                               (CX + ww * 0.4, y - 1), (CX - 1, y - 3), (CX - ww * 0.35, y - hh + 1), (CX - 2, top + 6)]))
            ratio = ratio * (1 - 0.17 * sh)
            hi = mask(E(CX + 3, y - hh * 0.6, ww * 0.28, hh * 0.3))
            ratio = ratio * (1 + 0.07 * gblur(hi, 1))
            lines = ""
            lw = 3.0 if self.nose == "wide" else 2.5
            for s in (-1, 1):
                lines += T([(CX + s * ww * 0.62, y - hh), (CX + s * ww, y - hh * 0.35), (CX + s * ww * 0.72, y + 3),
                            (CX + s * ww * 0.35, y + 2)], lw, a=0.2, b=0.3)
            lines += T([(CX - ww * 0.35, y + 2.5), (CX, y + 5), (CX + ww * 0.35, y + 2.5)], 2.6, a=0.3, b=0.3)
            if self.nose == "soft":
                lines += T([(CX + 2, top + 4), (CX + 6 * k, y - hh - 6), (CX + ww * 0.55, y - hh)], 2.6, a=0.2, b=0.6)
            lm = mask(lines)
            ratio = ratio * (1 - lm * 0.9)
            if self.nose != "soft":
                br = mask(T([(CX - 7, top + 2), (CX - 9 * k, y - hh - 8), (CX - ww * 0.62, y - hh - 1)], 2.2))
                ratio = ratio * (1 - br * 0.35)
            return ratio
        return ratio

    # ---- brows
    def brows_layer(self, lay):
        bm, tex, bx, by = BROW
        col = rgb(self.brow)
        for s in (-1, 1):
            ex = CX + s * self.eye_dx
            o = -s  # toward the nose
            L_ = self.brow_len
            outer = (ex - o * L_ * 1.02, self.brow_y + 4)
            mid = (ex - o * L_ * 0.25, self.brow_y - self.brow_arch)
            inner = (ex + o * L_ * 0.92, self.brow_y + self.brow_tilt)
            pts = spline([outer, mid, inner], False, 12)
            d = taper_d(pts, self.brow_w, a=self.brow_taper * 0.4, b=0.95, peak=0.62, raw=True)
            m = shape(d)
            # Reuse the original brow's painted texture.
            tx = (HX - (ex - 45)) * (bm.shape[1] / 90)
            ty = (HY - (self.brow_y - 15)) * (bm.shape[0] / 30)
            t = sample(tex, np.mod(tx, bm.shape[1] - 1), np.mod(ty, bm.shape[0] - 1))
            t = 0.85 + 0.3 * (t - 1)
            c = col[None, None, :] * t[..., None] * (1 + HGRAIN[..., None] * 0.06)
            lay.paint(m, c)
            lay.paint(ink_edge(m, 1.6) * 0.8, INK * 0.8 + col * 0.2)

    # ---- eyes
    def eye_layer(self, kind):
        lay = Layer()
        for s in (-1, 1):
            self._eye(lay, s, kind)
        return lay

    def _fwd(self, s, u, v):
        """Source eye offset -> destination canvas position."""
        ex, ey = CX + s * self.eye_dx, self.eye_y
        o = -s
        dx = u * self.eye_sx
        dy = v * self.eye_sy
        dy = dy - self.eye_tilt * (-o) * dx / 40
        dy = dy + self.eye_curve * (1 - np.clip((u / 40) ** 2, 0, 1))
        return ex + dx, ey + dy

    def _lash_reach(self, s, x, y, want):
        """Limit how far a lash extends outward so it stays on the visible face."""
        edge = self.half(y) - 5
        vis = getattr(self, "visible", None)
        if vis is not None:
            row = vis[int(np.clip(y - HY0, 0, HH - 1))]
            d = edge
            while d > 0 and row[int(CX + s * d - HX0)] < 0.5:
                d -= 1
            edge = d
        room = (CX + s * edge - x) * s
        return float(np.clip(room, 1.5, want))

    def _eye(self, lay, s, kind):
        base, alpha, interior, contour, x0, y0 = SCLERA[s]
        topf, botf, lo, hi = contour
        ex, ey = CX + s * self.eye_dx, self.eye_y
        o = -s
        hw = (hi - lo) / 2 * self.eye_sx
        # Contour samples ordered from the outer corner to the inner corner.
        cols = np.linspace(lo - 1, hi + 1, 15)
        if s > 0:
            cols = cols[::-1]
        ci = np.clip(cols.astype(int), 0, 99)
        u = cols - 50
        tv = topf[ci] + 1.5 - 22
        bv = botf[ci] - 22
        # Close the corners.
        tv[0] = bv[0] = (tv[1] + bv[1]) / 2
        tv[-1] = bv[-1] = (tv[-2] + bv[-2]) / 2 + 1

        if kind == "closed":
            # Reuse the original closed lid line, warped to this eye.
            e, f = EYE_SRC["eyes_closed"]
            y_a, y_b = int(ey - 30 - HY0), int(ey + 30 - HY0)
            x_a, x_b = int(ex - 60 - HX0), int(ex + 60 - HX0)
            gx, gy = HX[y_a:y_b, x_a:x_b], HY[y_a:y_b, x_a:x_b]
            dx = gx - ex
            uu = dx / self.eye_sx
            dy = gy - ey + self.eye_tilt * (-o) * dx / 40
            dy = dy - self.eye_curve * (1 - np.clip((uu / 40) ** 2, 0, 1))
            sx = uu + 50 + x0
            sy = dy / max(self.eye_sy, 0.9) + 22 + y0
            valid = (sx > x0) & (sx < x0 + 99) & (sy > y0 + 10) & (sy < y0 + 40)
            fm = sample(f, sx, sy) * valid
            L = lum(sample(e[..., :3], sx, sy))
            fm = smoothstep(0.25, 0.7, fm * smoothstep(120, 70, L))
            full = np.zeros((HH, HW), np.float32)
            full[y_a:y_b, x_a:x_b] = fm
            lay.paint(full, INK)
            if self.lash:
                # Attach the closed lash to the outer end of the lid line.
                ys_, xs_ = np.where(fm > 0.5)
                if len(xs_):
                    order = xs_ if s < 0 else -xs_
                    end = order.min()
                    sel = (order >= end + 2) & (order <= end + 6)
                    tx = xs_[sel].mean() + x_a + HX0 + 0.5
                    ty = ys_[sel].mean() + y_a + HY0 + 0.5
                    reach = self._lash_reach(s, tx, ty + 3, 10 * self.lash)
                    lm = mask(T([(tx + o * 4, ty + 1.2), (tx - o * reach * 0.45, ty + 0.3), (tx - o * reach, ty + 3.5)],
                                2.8, a=0.4, b=0.05, peak=0.35))
                    lay.paint(lm, INK)
            return

        lidk = self.lid
        slant = 0.0
        if kind == "half":
            lidk = max(lidk, 0.5)
        if kind == "focus":
            lidk = max(lidk + 0.2, 0.3)
            slant = 0.35
        t = np.linspace(0, 1, len(cols))
        k_ = np.clip(lidk + slant * (t - 0.3), 0, 0.85)
        lv = tv + (bv - tv) * k_
        if kind == "focus":
            bv = bv - (bv - tv) * 0.12
        lx, ly = self._fwd(s, u, lv)
        bx, by = self._fwd(s, u, bv)

        y_a, y_b = int(ey - 40 - HY0), int(ey + 40 - HY0)
        x_a, x_b = int(ex - 65 - HX0), int(ex + 65 - HX0)
        gx, gy = HX[y_a:y_b, x_a:x_b], HY[y_a:y_b, x_a:x_b]
        dx = gx - ex
        uu = dx / self.eye_sx
        dy = gy - ey + self.eye_tilt * (-o) * dx / 40
        dy = dy - self.eye_curve * (1 - np.clip((uu / 40) ** 2, 0, 1))
        vv = dy / self.eye_sy
        sx, sy = uu + 50, vv + 22
        valid = (sx >= 0) & (sx < 99) & (sy >= 0) & (sy < 43)
        col = sample(base, sx, sy)
        opening = list(zip(lx, ly)) + list(zip(bx[::-1], by[::-1]))[1:-1]
        om = shape(smooth(opening))[y_a:y_b, x_a:x_b]
        al = om
        col = np.where(valid[..., None], col, np.array([246, 243, 238], np.float32))
        # Fill any gaps in the warped sclera.
        dark = lum(col) < 150
        col = np.where((dark & (vv < 6))[..., None], np.array([236, 232, 228], np.float32), col)

        spr, ial, R = IRIS
        look = {"left": -0.38, "right": 0.38}.get(kind, 0.0) * hw
        ix, iy = self._fwd(s, 0.0, 1.0)
        ix = ix + look
        k = self.iris_s
        qx = (gx - ix) / k + R
        qy = (gy - iy) / k + R
        qv = (qx >= 0) & (qx < 2 * R) & (qy >= 0) & (qy < 2 * R)
        ic = sample(spr[..., :3], qx, qy)
        ia = sample(ial, qx, qy) * qv
        iL = lum(ic)
        blue = smoothstep(10, 40, ic[..., 2] - ic[..., 0])
        tgt = rgb(self.iris)
        rec = tgt[None, None, :] * (iL / 150.0)[..., None]
        ic = ic * (1 - blue[..., None]) + rec * blue[..., None]
        col = col * (1 - ia[..., None]) + ic * ia[..., None]
        # Shadow under the upper lid.
        lidline = np.interp(gx, lx[::1 if lx[0] < lx[-1] else -1], ly[::1 if lx[0] < lx[-1] else -1])
        shd = np.clip(1 - (gy - lidline) / 6, 0, 1)
        col = col * (1 - 0.18 * shd[..., None])

        full = np.zeros((HH, HW), np.float32)
        full[y_a:y_b, x_a:x_b] = al
        fc = np.zeros((HH, HW, 3), np.float32)
        fc[y_a:y_b, x_a:x_b] = col
        lay.paint(full, fc)

        # Lower lid.
        low = list(zip(bx[2:-2], by[2:-2]))
        lay.paint(mask(T(low, 1.8, a=0.2, b=0.2)), mixc(INK, self.sk, 0.35), 0.9)
        # Upper lid, heavier toward the outer corner like the original.
        up = list(zip(lx, ly))
        ox, oy = up[0]
        ext = 3.0
        if self.lash:
            ext = min(3.0, self._lash_reach(s, ox, oy, 3.0))
        up = [(ox - o * ext, oy + 1.5 * ext / 3)] + up
        lw = 5.6 if self.lash else 4.8
        lay.paint(mask(T(up, lw, a=0.55, b=0.25, peak=0.28)), INK)
        if self.lash:
            ls = self.lash
            # Lashes grow out of the lid line and taper to a point.
            lid = spline(up[1:], False, 6)
            want = 10 * ls
            room = self._lash_reach(s, ox, oy - 7 * ls, want)
            # With little room past the corner, start the wing further in along the lid.
            inset = float(np.clip((want - room) * 1.1, 0, 10))
            dist = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(lid, axis=0), axis=1))])

            def at(d):
                return np.array([np.interp(d, dist, lid[:, 0]), np.interp(d, dist, lid[:, 1])])

            root = at(inset + 13) - (0, 0.4)
            mid_ = at(inset + 7) - (0, 0.9)
            base = at(inset + 3)
            base = np.array([base[0], min(base[1], mid_[1] + 1.2) - 1.2])
            tipx = ox - o * room
            span = abs(tipx - base[0])
            rise = min(7.5 * ls, 3.5 + span * 0.7)
            tip = np.array([tipx, base[1] - rise])
            ctrl = np.array([base[0] + (tipx - base[0]) * 0.6, base[1] - rise * 0.35])
            main = [root, mid_, base, ctrl, tip]
            q = at(inset + 13)
            reach2 = min(6.5 * ls, self._lash_reach(s, q[0], q[1] - 7 * ls, 6.5 * ls))
            rise2 = 6.5 * ls
            second = [at(inset + 18) - (0, 0.4), q - (0, 1.2),
                      (q[0] - o * reach2 * 0.5, q[1] - rise2 * 0.55), (q[0] - o * reach2, q[1] - rise2)]
            lm = mask(T(main, 4.2, a=0.15, b=0.04, peak=0.45) + T(second, 2.8, a=0.15, b=0.04, peak=0.4))
            lay.paint(lm, INK)
        if self.crease and kind != "focus":
            cx_, cy_ = self._fwd(s, u[2:-2], tv[2:-2] - 7 / self.eye_sy)
            cm = mask(T(list(zip(cx_, cy_)), 1.8))
            lay.paint(cm, self.sk * 0.62, self.crease)

    # ---- mouth
    @staticmethod
    def _opening(a):
        """Top and bottom contour of a mouth opening, in canvas coordinates."""
        inside = a > 0.5
        cols = np.where(inside.any(0))[0]
        c0, c1 = cols[0], cols[-1]
        sub = inside[:, c0:c1 + 1]
        top = sub.argmax(0).astype(np.float32) + HY0
        bot = (sub.shape[0] - 1 - sub[::-1].argmax(0)).astype(np.float32) + HY0 + 1
        k = np.ones(5) / 5
        top = np.convolve(np.pad(top, 2, mode="edge"), k, "valid")
        bot = np.convolve(np.pad(bot, 2, mode="edge"), k, "valid")
        xs = np.arange(c0, c1 + 1, dtype=np.float32) + HX0 + 0.5
        return xs, top, bot

    def _open_lips(self, lay, a, lip):
        """Lips wrapped around an open mouth."""
        xs, top, bot = self._opening(a)
        x0, x1 = xs[0] - 0.5, xs[-1] + 0.5
        cx, hw = (x0 + x1) / 2, (x1 - x0) / 2
        u, l = self.lip_u, self.lip_l
        if self.mouth_fit < 1:
            u, l = u * 0.8, l * 0.7
        t = np.linspace(-1, 1, 41)
        X = cx + t * hw
        T_ = np.interp(X, xs, top)
        B_ = np.interp(X, xs, bot)
        mid = (T_ + B_) / 2
        # Upper lip: full across the middle, tapering into the corners, with a cupid's bow.
        env_u = np.clip(1 - np.abs(t) ** 2, 0, 1) ** 0.9
        bow = 1 - 0.32 * np.exp(-(t / 0.13) ** 2) + 0.12 * np.exp(-((np.abs(t) - 0.3) / 0.16) ** 2)
        up_o = T_ - (1.3 + u + 0.4) * env_u * bow - 0.6 * env_u
        up_o = np.minimum(up_o, T_ - 0.9 * np.sqrt(np.clip(1 - t ** 2, 0, 1)))
        # Lower lip: a rounded crescent following the opening.
        env_l = np.clip(1 - np.abs(t) ** 2.4, 0, 1) ** 0.7
        corner = (mid[0] + mid[-1]) / 2
        depth = B_.max() - corner
        bowl = corner + (depth + l + 1.4) * np.clip(1 - np.abs(t) ** 2.3, 0, 1) ** 0.75
        lo_o = np.maximum(bowl, B_ + 0.8 + (l * 0.55) * env_l)
        lo_o = np.convolve(np.pad(lo_o, 2, mode="edge"), np.ones(5) / 5, "valid")
        lo_o = np.maximum(lo_o, B_ + 0.7 * np.sqrt(np.clip(1 - t ** 2, 0, 1)))
        # Close both corners just past the opening.
        left = (x0 - 1.6, mid[0])
        right = (x1 + 1.6, mid[-1])
        upper = [left] + list(zip(X[1:-1], up_o[1:-1])) + [right] + list(zip(X[::-1], mid[::-1]))
        lower = [left] + list(zip(X, mid)) + [right] + list(zip(X[-2:0:-1], lo_o[-2:0:-1]))
        um, lm_ = shape(poly(upper)), shape(poly(lower))
        lay.paint(np.maximum(um, lm_), grainy(lip, 0.04))
        lay.paint(um, grainy(lip * 0.82, 0.04))
        i = 24
        hl = mask(E(X[i], (B_[i] + lo_o[i]) / 2 + 0.6, hw * 0.28, max(0.8, l * 0.18)))
        lay.paint(hl * lm_, mixc(lip, np.array([255, 240, 230], np.float32), 0.35), 0.6)
        if self.mouth_fit < 1:
            return
        sb = lo_o[20]
        sh = mask(T([(cx - hw * 0.4, lo_o[12] + 2.2), (cx, sb + 3.2), (cx + hw * 0.4, lo_o[28] + 2.2)], 2.4))
        lay.paint(sh * (1 - lm_), self.sk * 0.68, 0.7)

    def _yawn_lips(self, lay, a, lip):
        """An even lip ring centered on the yawn opening."""
        ys, xs = np.where(a > 0.5)
        x0, x1 = xs.min() + HX0, xs.max() + HX0 + 1
        y0, y1 = ys.min() + HY0, ys.max() + HY0 + 1
        cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
        rx, ry = (x1 - x0) / 2, (y1 - y0) / 2
        pad = 3.6 if self.mouth_fit >= 1 else 2.8
        ring = mask(E(cx, cy + 0.4, rx + pad, ry + pad + 0.4))
        lay.paint(ring, grainy(lip, 0.04))
        lay.paint(ring * smoothstep(cy + 2, cy - 6, HY), grainy(lip * 0.86, 0.04))

    def mouth_layer(self, level):
        lay = Layer()
        y, w, sm = self.mouth_y, self.mouth_w, self.smile
        lip = rgb(self.lips) if self.lips else mixc(self.sk, rgb("#8a3a30"), 0.3)
        line_pts = [(CX - w, y - sm), (CX - w * 0.5, y - sm * 0.15 + 0.5), (CX, y + 0.5),
                    (CX + w * 0.5, y - sm * 0.15 + 0.5), (CX + w, y - sm)]

        def lips(open_h=0.0, ww=w):
            if self.lip_u <= 0 and self.lip_l <= 0:
                return
            u, l = self.lip_u, self.lip_l
            top = y - open_h * 0.25
            bot = y + open_h
            up = [(CX - ww, y - sm), (CX - ww * 0.45, top - u - 1), (CX - ww * 0.15, top - u - 1.5), (CX, top - u * 0.6),
                  (CX + ww * 0.15, top - u - 1.5), (CX + ww * 0.45, top - u - 1), (CX + ww, y - sm), (CX, top + 1)]
            lo = [(CX - ww * 0.95, y - sm + 1), (CX, bot), (CX + ww * 0.95, y - sm + 1),
                  (CX + ww * 0.45, bot + l), (CX, bot + l * 1.15), (CX - ww * 0.45, bot + l)]
            um, lm_ = shape(smooth(up)), shape(smooth(lo))
            lay.paint(um, grainy(lip * 0.82, 0.04))
            lay.paint(lm_, grainy(lip, 0.04))
            hl = mask(E(CX + ww * 0.15, bot + l * 0.45, ww * 0.28, max(0.8, l * 0.18)))
            lay.paint(hl * lm_, mixc(lip, np.array([255, 240, 230], np.float32), 0.35), 0.6)
            # Soft shadow beneath the lower lip.
            sh = mask(T([(CX - ww * 0.4, bot + l * 1.15 + 2), (CX, bot + l * 1.15 + 3.5), (CX + ww * 0.4, bot + l * 1.15 + 2)], 2.4))
            lay.paint(sh, self.sk * 0.68, 0.7)

        if level == 0:
            lips()
            if self.lip_u <= 0:
                # Subtle upper-lip tone taken from the original mouth shading.
                tone = mask(E(CX, y - 2, w * 0.8, 4))
                lay.paint(gblur(tone, 1.5), self.sk * 0.8, 0.45)
                sh = mask(T([(CX - w * 0.35, y + 8), (CX, y + 10), (CX + w * 0.35, y + 8)], 2.4))
                lay.paint(sh, self.sk * 0.7, 0.8)
            lay.paint(mask(T(line_pts, 3.0, a=0.25, b=0.25)), INK)
            return lay

        # Open mouths follow the original mouth shapes and colors.
        name = "mouth_yawn" if level == "yawn" else f"mouth_{level}"
        src, fm, x0, y0 = MOUTH_SRC[name]
        fit = self.mouth_fit
        if level == "yawn":
            sxk = max(0.95, w / 28) * 1.2
            syk = 1.15
            top = y - 4
            if fit < 1:
                sxk *= 0.56
                syk *= 0.42
                top = y - 4
            # Normalize the source yawn to a fixed 34px footprint.
            ys_, xs_ = np.where(fm > 0.5)
            sw, sh_ = xs_.max() - xs_.min() + 1, ys_.max() - ys_.min() + 1
            scx = (xs_.min() + xs_.max()) / 2
            qx = (HX - CX) / (sxk * 34 / sw) + scx - 0.5
            qy = (HY - top) / (syk * 34 / sh_) + ys_.min()
        else:
            sxk = w / 25
            syk = {1: 1.5, 2: 1.3, 3: 1.3}[level]
            if fit < 1:
                sxk *= 0.92
                syk *= {1: 0.9, 2: 0.85, 3: 0.8}[level]
            qx = (HX - CX) / sxk + 506 - x0
            qy = (HY - y) / syk + 319 - y0
        valid = (qx >= 0) & (qx < src.shape[1] - 1) & (qy >= 0) & (qy < src.shape[0] - 1)
        c = sample(src, qx, qy)
        a = sample(fm, qx, qy) * valid
        a = smoothstep(0.35, 0.65, a)
        if self.lip_u > 0 or self.lip_l > 0:
            if level == "yawn":
                self._yawn_lips(lay, a, lip)
            else:
                self._open_lips(lay, a, lip)
        c = c * (1 + HGRAIN[..., None] * 0.03)
        lay.paint(a, c)
        lay.paint(ink_edge(a, 1.8), INK, 0.8)
        return lay


# ---------------------------------------------------------------- hair painting

def paint_hair(m, color, shadow=None, light=None, strands=None, hi_strands=None, edge=3.4,
               grain=0.05, sh_k=0.72, hi_k=1.25, lay=None, clip_edge=None):
    col = rgb(color) if isinstance(color, str) else color
    lay = lay or Layer()
    base = grainy(col, grain)
    lay.paint(m, base)
    if shadow is not None:
        lay.paint(m * shadow, grainy(col * sh_k, grain))
    if light is not None:
        hc = np.minimum(col * hi_k + 10, 255)
        lay.paint(m * light, grainy(hc, grain))
    if strands is not None:
        lay.paint(m * strands, col * 0.55, 0.85)
    if hi_strands is not None:
        lay.paint(m * hi_strands, np.minimum(col * 1.35 + 14, 255), 0.7)
    if edge:
        e = ink_edge(m, edge)
        if clip_edge is not None:
            e = e * clip_edge
        lay.paint(e, INK)
    return lay


def lock_d(spine, w, tip=0.04):
    """A tapered hair lock along a spine."""
    return taper_d(spine, w, a=0.9, b=tip, peak=0.3)


def hair_mass(base_pts, locks, color, shine=None, extra_lines=(), grain=0.05, sh_k=0.74, hi_k=1.3, edge=3.4):
    """One cohesive hair silhouette built from a cap and overlapping locks."""
    parts = [P(smooth(base_pts))] + [P(lock_d(sp, w)) for sp, w in locks]
    m = mask("".join(parts))
    sh = left_shadow(m, 18, 7)
    clump, lines, his = [], [], []
    for sp, w in locks:
        s = spline(sp, False, 8)
        d = np.gradient(s, axis=0)
        n = np.stack([-d[:, 1], d[:, 0]], 1) / (np.linalg.norm(d, axis=1, keepdims=True) + 1e-6)
        # Shadow on the side of each lock facing away from the light.
        if n[len(n) // 2, 0] > 0:
            n = -n
        off = s + n * (w * 0.28)
        clump.append(P(taper_d(off[3:], w * 0.45, a=0.2, b=0.05, peak=0.4, raw=True)))
        lines.append(P(taper_d((s + n * (w * 0.05))[2:-2], 2.2, a=0.05, b=0.05, raw=True)))
        his.append(P(taper_d((s - n * (w * 0.2))[4:len(s) * 2 // 3], 2.0, a=0.05, b=0.05, raw=True)))
    if clump:
        sh = np.maximum(sh, mask("".join(clump)) * 0.85)
    lines += [T(l, 2.2, a=0.05, b=0.05) for l in extra_lines]
    st = mask("".join(lines))
    hs = mask("".join(his))
    hi = mask(shine) if shine else None
    if hi is not None:
        # Interrupt the shine where locks separate.
        hi = hi * (1 - dilate(st, 2)) * 0.75
    return m, paint_hair(m, color, sh, hi, st, hs, edge=edge, grain=grain, sh_k=sh_k, hi_k=hi_k)


def shine_band(pts, w=10, n=5):
    """A row of short highlight strokes along a curve."""
    s = spline(pts, False, 10)
    d = np.gradient(s, axis=0)
    nrm = np.stack([-d[:, 1], d[:, 0]], 1) / (np.linalg.norm(d, axis=1, keepdims=True) + 1e-6)
    t = np.linspace(0, 1, len(s))
    env = np.sin(t * math.pi) ** 0.7
    # Zigzag lower edge where strands catch the light.
    zig = 0.55 + 0.45 * np.abs(np.sin(t * math.pi * n))
    top = s - nrm * (w * 0.4 * env)[:, None]
    bot = s + nrm * (w * 0.9 * env * zig)[:, None]
    return P(poly(np.concatenate([top, bot[::-1]])))


def left_shadow(m, dx=16, dy=6):
    """Cel shadow along the left/lower side of a shape."""
    s = 1 - shift(m, dx, -dy)
    return gblur(s * m, 0.8)


def strand_set(lines, w=2.4):
    return mask("".join(T(l, w, a=0.1, b=0.1) for l in lines))


def curls_tex(m, seed, spacing=9, r=4.0, w=1.8, density=0.8):
    rnd = random.Random(seed)
    ys, xs = np.where(m > 0.5)
    if not len(ys):
        return np.zeros_like(m)
    out = []
    for y in range(ys.min(), ys.max(), spacing):
        for x in range(xs.min(), xs.max(), spacing):
            jx, jy = x + rnd.uniform(-spacing / 2, spacing / 2), y + rnd.uniform(-spacing / 2, spacing / 2)
            iy, ix = int(np.clip(jy, 0, HH - 1)), int(np.clip(jx, 0, HW - 1))
            if m[iy, ix] < 0.5 or rnd.random() > density:
                continue
            X, Y = jx + HX0, jy + HY0
            rr = r * rnd.uniform(0.7, 1.3)
            a0 = rnd.uniform(0, 360)
            pts = [(X + rr * math.cos(math.radians(a0 + t)), Y + rr * math.sin(math.radians(a0 + t))) for t in (0, 70, 140, 200)]
            out.append(T(pts, w, a=0.2, b=0.2))
    return mask("".join(out))


def cast_shadow(lay, m, face, dx=3, dy=7, k=0.8):
    """Shadow that hair casts onto the face."""
    s = shift(m, dx, dy) * face.face_mask() * (1 - m)
    s = gblur(s, 0.8)
    lay.c = lay.c * (1 - s[..., None] * (1 - k))


# ---------------------------------------------------------------- characters

class Char:
    def __init__(self, key, name, face, outfit):
        self.key, self.name, self.face, self.outfit = key, name, face, outfit
        self.back = None
        self.front = None
        self.facial = None
        self.over = None
        self.accessory = None
        self.ears = True
        self.clip = None


def jag(pts, step=6, amp=2.0, seed=1):
    """Break a smooth outline into small tufts."""
    rnd = random.Random(seed)
    s = spline(pts, True, 12)
    seg = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(s, axis=0), axis=1))])
    t = np.arange(0, seg[-1], step)
    q = np.stack([np.interp(t, seg, s[:, 0]), np.interp(t, seg, s[:, 1])], 1)
    d = np.roll(q, -1, 0) - np.roll(q, 1, 0)
    n = np.stack([-d[:, 1], d[:, 0]], 1) / (np.linalg.norm(d, axis=1, keepdims=True) + 1e-6)
    off = np.array([rnd.uniform(-amp, amp) for _ in q])
    return poly(q + n * off[:, None])


def beard_layer(f, color, depth=8, cheek=300, gap=8, stache=True, seed=1, curly=False, width=1.0):
    w = f.mouth_w
    my = f.mouth_y
    hw = f.half(220)
    outer = []
    for y in np.linspace(214, f.chin, 18):
        h = f.half(y)
        ext = depth * float(smoothstep(300, f.chin, y))
        outer.append((CX - h - 1.5 - ext * 0.35, y + ext))
    outer[-1] = (CX, f.chin + depth)
    inner = [(CX - hw + 11, 214), (CX - f.half(270) + 12, 270), (CX - f.half(cheek) + 22 * width, cheek),
             (CX - w - 14, my - 6), (CX - w - 8, my + 7), (CX - w * 0.6, my + gap + 5), (CX, my + gap + 7)]
    right_outer = [(2 * CX - x, y) for x, y in reversed(outer[:-1])]
    right_inner = [(2 * CX - x, y) for x, y in inner]
    pts = outer + right_outer + right_inner + list(reversed(inner[:-1]))
    m = shape(jag(pts, 5, 1.2, seed))
    if stache:
        st = [(CX - w - 16, my + 4), (CX - w * 0.75, my - 13), (CX - 10, my - 17), (CX, my - 13), (CX + 10, my - 17),
              (CX + w * 0.75, my - 13), (CX + w + 16, my + 4), (CX + w * 0.6, my - 8), (CX, my - 8), (CX - w * 0.6, my - 8)]
        m = np.maximum(m, shape(jag(st, 4, 0.8, seed + 2)))
    sh = left_shadow(m, 12, 7)
    rnd = random.Random(seed)
    if curly:
        tex = curls_tex(m, seed, 6, 2.2, 1.4, 0.75)
        hi = curls_tex(m * (HX > CX - 10) * (1 - sh), seed + 1, 9, 2.0, 1.3, 0.5)
    else:
        lines = []
        for _ in range(40):
            x = CX + rnd.uniform(-hw, hw)
            y = rnd.uniform(260, f.chin)
            lines.append([(x, y), (x + (CX - x) * 0.06, y + 8), (x + (CX - x) * 0.1, y + 15)])
        tex = strand_set(lines, 1.8)
        hi = strand_set(lines[::4], 1.5)
    lay = paint_hair(m, color, sh, None, tex, hi, edge=2.6, grain=0.07)
    return m, lay


def marcus():
    f = Face(skin="#7a4a30", top=96, chin=382, width=116, cheek=114, jaw=98, chin_w=46, neck=66,
             eye_dx=56, eye_sx=0.98, eye_sy=0.95, eye_tilt=1, lid=0.1, iris="#5a3420", iris_s=0.95, crease=0.5,
             brow="#1a1210", brow_w=14, brow_len=40, brow_y=207, brow_arch=3, brow_tilt=4, brow_taper=0.5,
             nose="wide", nose_sx=1.1, nose_sy=0.9, nose_y=290,
             mouth_y=326, mouth_w=33, smile=1.5, lips="#5e3028", lip_u=5, lip_l=7, ear=1.0, mouth_fit=0.8)
    c = Char("marcus", "Marcus", f, "#c8962e")
    hair = "#241b18"
    # High-top fade.
    pts = [(CX - 117, 228), (CX - 120, 170), (CX - 116, 116), (CX - 100, 80), (CX - 60, 64), (CX, 60), (CX + 60, 64),
           (CX + 100, 80), (CX + 116, 116), (CX + 120, 170), (CX + 117, 228), (CX + 106, 228), (CX + 104, 176),
           (CX + 92, 156), (CX + 40, 150), (CX, 152), (CX - 40, 150), (CX - 92, 156), (CX - 104, 176), (CX - 106, 228)]
    m = shape(jag(pts, 4, 1.3, 3))
    sh = left_shadow(m, 20, 6)
    sh = np.maximum(sh, smoothstep(130, 150, HY) * 0.6)
    hi = mask(T([(CX - 50, 80), (CX + 10, 72), (CX + 70, 80)], 16))
    tex = curls_tex(m, 3, 6, 2.3, 1.5, 0.9)
    htex = curls_tex(m * gblur(hi, 3), 4, 5, 2.0, 1.4, 0.9)
    lay = paint_hair(m, hair, sh, gblur(hi, 2) * 0.45, tex, htex, grain=0.08, hi_k=1.5)
    fade = smoothstep(170, 200, HY) * (1 - smoothstep(205, 222, HY)) * m
    lay.paint(fade, grainy(mixc(rgb(hair), f.sk, 0.35), 0.06), 0.6)
    lay.paint(ink_edge(m, 3.4) * smoothstep(165, 175, HY), INK)
    c.front = (m, lay)
    c.facial = beard_layer(f, hair, depth=5, cheek=312, gap=15, seed=5, curly=True, width=0.8)
    return c


def kenji():
    f = Face(skin="#e8c09c", top=94, chin=374, width=102, cheek=98, jaw=72, chin_w=20, neck=54,
             eye_dx=53, eye_sx=1.02, eye_sy=0.78, eye_tilt=5, lid=0.12, iris="#3a2a22", iris_s=0.88, crease=0.0,
             brow="#1c1a1e", brow_w=9, brow_len=38, brow_y=210, brow_arch=2, brow_tilt=2, brow_taper=0.6,
             nose="button", nose_sx=0.95, nose_sy=0.85, nose_y=289,
             mouth_y=322, mouth_w=25, smile=0.5, ear=0.95, cheekbone=0.8)
    c = Char("kenji", "Kenji", f, "#2f4a7a")
    hair = "#2a2a32"
    pts = [(CX - 106, 224), (CX - 116, 170), (CX - 112, 118), (CX - 86, 76), (CX - 36, 54), (CX + 24, 52), (CX + 78, 70),
           (CX + 110, 112), (CX + 116, 168), (CX + 106, 224), (CX + 96, 214), (CX + 94, 168), (CX, 150), (CX - 94, 168), (CX - 96, 214)]
    locks = []
    for x, ln, lean, w in [(-90, 186, -8, 30), (-64, 194, -6, 36), (-36, 198, 0, 38), (-6, 196, 8, 38),
                           (24, 198, 12, 38), (54, 192, 12, 36), (82, 184, 10, 30)]:
        locks.append(([(CX + x * 0.55, 78), (CX + x * 0.85, 120), (CX + x, 160), (CX + x + lean, ln)], w))
    c.front = hair_mass(pts, locks, hair, shine_band([(CX - 60, 106), (CX - 10, 82), (CX + 50, 88), (CX + 84, 114)], 11),
                        grain=0.07, hi_k=1.6)
    return c


def lukas():
    f = Face(skin="#ecc6ae", top=86, chin=390, width=99, cheek=95, jaw=82, chin_w=30, neck=56,
             eye_y=230, eye_dx=54, eye_sx=0.98, eye_sy=1.1, eye_tilt=-1, iris="#4f8a5a", iris_s=0.95, crease=0.8,
             brow="#9a5428", brow_w=10, brow_len=39, brow_y=202, brow_arch=6, brow_tilt=2, brow_taper=0.4,
             nose="long", nose_sx=1.05, nose_sy=1.2, nose_y=296,
             mouth_y=330, mouth_w=30, smile=3, freckles=True, ear=1.12, cheekbone=1.0)
    c = Char("lukas", "Lukas", f, "#3f6e4a")
    hair = "#c0662c"
    pts = [(CX - 103, 218), (CX - 110, 160), (CX - 102, 108), (CX - 72, 70), (CX - 20, 50), (CX + 40, 46), (CX + 90, 66),
           (CX + 114, 116), (CX + 110, 170), (CX + 103, 218), (CX + 93, 208), (CX + 90, 164), (CX + 60, 148),
           (CX, 144), (CX - 56, 148), (CX - 64, 138), (CX - 84, 166), (CX - 93, 208)]
    locks = [([(CX - 60, 120), (CX - 30, 76), (CX + 30, 60), (CX + 90, 84)], 34),
             ([(CX - 62, 132), (CX - 16, 100), (CX + 46, 96), (CX + 104, 132)], 32),
             ([(CX - 62, 142), (CX - 10, 124), (CX + 44, 128), (CX + 84, 154)], 28),
             ([(CX - 60, 146), (CX - 20, 142), (CX + 20, 158)], 20),
             ([(CX - 66, 140), (CX - 84, 110), (CX - 100, 140), (CX - 98, 176)], 22)]
    c.front = hair_mass(pts, locks, hair, shine_band([(CX - 30, 86), (CX + 20, 70), (CX + 70, 80)], 10, 4), grain=0.05)
    return c


def arjun():
    f = Face(skin="#b97a4e", top=92, chin=380, width=112, cheek=110, jaw=92, chin_w=36, neck=62,
             eye_dx=56, eye_sx=1.04, eye_sy=1.1, eye_tilt=2, iris="#4a2a18", iris_s=1.05, crease=0.7,
             brow="#1e1410", brow_w=15, brow_len=42, brow_y=205, brow_arch=5, brow_tilt=5, brow_taper=0.5,
             nose="soft", nose_sx=1.2, nose_sy=1.05, nose_y=291,
             mouth_y=325, mouth_w=30, smile=2, lips="#8a4a3a", lip_u=3.5, lip_l=5, mouth_fit=0.8)
    c = Char("arjun", "Arjun", f, "#2a7a80")
    hair = "#241b1d"
    pts = [(CX - 113, 226), (CX - 124, 170), (CX - 122, 120), (CX - 100, 80), (CX - 60, 54), (CX - 10, 42), (CX + 40, 40),
           (CX + 86, 58), (CX + 118, 98), (CX + 126, 150), (CX + 113, 226), (CX + 102, 226), (CX + 100, 172),
           (CX + 76, 152), (CX + 40, 156), (CX + 6, 146), (CX - 30, 156), (CX - 64, 150), (CX - 92, 168), (CX - 102, 226)]
    locks = []
    for i, x in enumerate((-90, -58, -24, 12, 48, 82)):
        y0 = 56 + abs(x) * 0.4
        locks.append(([(CX + x * 0.5 + 10, y0), (CX + x * 0.8 - 10, y0 + 34), (CX + x + 8, 120), (CX + x - 6, 162 + (i % 2) * 8)], 40))
    c.front = hair_mass(pts, locks, hair, shine_band([(CX - 50, 84), (CX + 10, 64), (CX + 70, 76)], 11), grain=0.07, hi_k=1.7)
    c.facial = beard_layer(f, hair, depth=13, cheek=300, gap=13, seed=8)
    return c


def amara():
    f = Face(skin="#8a5436", top=98, chin=372, width=108, cheek=108, jaw=80, chin_w=24, neck=50,
             eye_dx=55, eye_sx=1.02, eye_sy=1.18, eye_tilt=4, iris="#6a3a1e", iris_s=1.08, lash=1.1, crease=0.6,
             brow="#1a1210", brow_w=7.5, brow_len=38, brow_y=204, brow_arch=9, brow_tilt=3, brow_taper=0.3,
             nose="wide", nose_sx=0.85, nose_sy=0.85, nose_y=289,
             mouth_y=322, mouth_w=28, smile=3, lips="#7a2e34", lip_u=5.5, lip_l=7.5, blush=0.25, ear=0.9, shadow=0.8)
    c = Char("amara", "Amara", f, "#d9644a")
    hair = "#2c1e1a"
    rnd = random.Random(11)
    blobs = [C(CX, 190, 140)]
    ring = []
    for i in range(30):
        a = math.radians(125 + i * 290 / 29)
        rr = rnd.uniform(22, 32)
        x, y = CX + math.cos(a) * 144, 192 + math.sin(a) * 142
        ring.append((x, y, rr))
        blobs.append(C(x, y, rr))
    bm = mask("".join(blobs))
    bm *= smoothstep(336, 330, HY)
    sh = left_shadow(bm, 28, 10)
    sh = np.maximum(sh, smoothstep(240, 300, HY) * 0.8)
    # Clumps of curls with their own shading.
    clump_sh, clump_hi = [], []
    for _ in range(34):
        a = rnd.uniform(0, 2 * math.pi)
        r = rnd.uniform(40, 140)
        x, y = CX + math.cos(a) * r, 190 + math.sin(a) * r
        rr = rnd.uniform(12, 20)
        clump_sh.append(E(x - rr * 0.3, y + rr * 0.4, rr, rr * 0.7))
        if x > CX - 60 and y < 200:
            clump_hi.append(E(x + rr * 0.2, y - rr * 0.3, rr * 0.6, rr * 0.35, -15))
    sh = np.maximum(sh, mask("".join(clump_sh)) * 0.7)
    hi = mask("".join(clump_hi))
    tex = curls_tex(bm, 12, 9, 4.0, 2.0, 0.85)
    htex = curls_tex(bm * dilate(hi, 4), 13, 7, 3.4, 1.8, 0.9)
    c.back = paint_hair(bm, hair, sh, hi * 0.55, tex, htex, grain=0.08, hi_k=1.5)
    fm = shape(jag([(CX - 114, 220), (CX - 122, 140), (CX - 80, 80), (CX, 66), (CX + 80, 80), (CX + 122, 140), (CX + 114, 220),
                    (CX + 102, 210), (CX + 96, 172), (CX + 50, 150), (CX, 146), (CX - 50, 150), (CX - 96, 172), (CX - 102, 210)], 5, 1.4, 4))
    fm = np.minimum(fm, bm)
    edge_clip = dilate(f.face_mask(), 3)
    lay = Layer()
    lay.paint(fm, c.back.c)
    lay.paint(ink_edge(fm, 3.2) * edge_clip, INK)
    c.front = (fm, lay)
    ov = Layer()
    for s in (-1, 1):
        x = CX + s * (f.half(270) + 8)
        d = f"M {x - 11} 290 a 11 11 0 1 0 22 0 a 11 11 0 1 0 -22 0"
        ov.paint(stroke(d, 7), INK)
        ov.paint(stroke(d, 3.6), grainy(rgb("#d8b040"), 0.06))
    c.over = ov
    return c


def mei():
    f = Face(skin="#efd0bc", top=100, chin=366, width=108, cheek=108, jaw=86, chin_w=28, neck=48,
             eye_y=237, eye_dx=55, eye_sx=0.98, eye_sy=1.05, eye_tilt=4, iris="#3c2c28", iris_s=1.1, lash=0.9, crease=0.0,
             brow="#2a2224", brow_w=6, brow_len=34, brow_y=213, brow_arch=3, brow_tilt=0, brow_taper=0.5,
             nose="button", nose_sx=0.8, nose_sy=0.75, nose_y=290,
             mouth_y=320, mouth_w=21, smile=3, lips="#c85a64", lip_u=4, lip_l=5.5, blush=0.4, ear=0.85, shadow=0.75)
    c = Char("mei", "Mei", f, "#8a6cc0")
    hair = "#2e2834"
    back = shape(smooth([(CX - 126, 150), (CX - 136, 300), (CX - 122, 352), (CX, 340), (CX + 122, 352), (CX + 136, 300), (CX + 126, 150), (CX, 60)]))
    c.back = paint_hair(back, rgb(hair) * 0.7, None, None, None, None, grain=0.06)
    pts = [(CX - 128, 344), (CX - 134, 260), (CX - 130, 170), (CX - 110, 104), (CX - 56, 66), (CX, 58), (CX + 56, 66),
           (CX + 110, 104), (CX + 130, 170), (CX + 134, 260), (CX + 128, 344), (CX + 100, 348), (CX + 102, 280),
           (CX + 100, 214), (CX + 92, 194), (CX, 192), (CX - 92, 194), (CX - 100, 214), (CX - 102, 280), (CX - 100, 348)]
    locks = [([(CX + x * 0.5, 80), (CX + x * 0.85, 130), (CX + x, 170), (CX + x + 1, 200)], 26) for x in range(-84, 85, 21)]
    locks += [([(CX - 112, 150), (CX - 120, 230), (CX - 116, 300), (CX - 112, 346)], 26),
              ([(CX + 112, 150), (CX + 120, 230), (CX + 116, 300), (CX + 112, 346)], 26)]
    c.front = hair_mass(pts, locks, hair, shine_band([(CX - 80, 122), (CX - 30, 98), (CX + 30, 96), (CX + 84, 120)], 11, 6),
                        grain=0.07, hi_k=1.6)
    acc = Layer()
    band = stroke(f"M {CX - 138} 236 C {CX - 148} 8 {CX + 148} 8 {CX + 138} 236", 15)
    paint_hair(band, "#ece6da", left_shadow(band, 5, 4), None, None, None, edge=3.0, grain=0.03, sh_k=0.82, lay=acc)
    for s in (-1, 1):
        x = CX + s * 140
        cup = mask(f'<rect x="{x - 17}" y="204" width="34" height="82" rx="14"/>')
        paint_hair(cup, "#ece6da", left_shadow(cup, 8, 4), None, None, None, edge=3.2, grain=0.03, sh_k=0.8, lay=acc)
        pad = mask(f'<rect x="{x - 7}" y="218" width="14" height="54" rx="6"/>')
        paint_hair(pad, "#d4af37", left_shadow(pad, 4, 3), None, None, None, edge=2.0, grain=0.04, lay=acc)
    c.accessory = acc
    return c


def sofia():
    f = Face(skin="#d9a074", top=96, chin=376, width=103, cheek=99, jaw=70, chin_w=16, neck=50,
             eye_dx=54, eye_sx=1.06, eye_sy=1.12, eye_tilt=6, iris="#7a4a22", iris_s=1.05, lash=1.25, crease=0.7,
             brow="#3a2216", brow_w=8, brow_len=40, brow_y=205, brow_arch=9, brow_tilt=4, brow_taper=0.25,
             nose="soft", nose_sx=0.9, nose_sy=0.95, nose_y=289,
             mouth_y=322, mouth_w=27, smile=4, lips="#b0484a", lip_u=5, lip_l=6.5, blush=0.3, ear=0.9, shadow=0.85)
    c = Char("sofia", "Sofia", f, "#8a2e44")
    hair = "#5c3422"
    back = shape(smooth([(CX - 120, 140), (CX - 150, 280), (CX - 140, 400), (CX - 170, 480), (CX - 110, 520), (CX, 440),
                         (CX + 110, 520), (CX + 170, 480), (CX + 140, 400), (CX + 150, 280), (CX + 120, 140), (CX, 56)]))
    c.back = paint_hair(back, rgb(hair) * 0.72, None, None, None, None, grain=0.05)
    pts = [(CX - 112, 250), (CX - 122, 150), (CX - 96, 90), (CX - 40, 60), (CX + 20, 56), (CX + 84, 80), (CX + 120, 140),
           (CX + 112, 250), (CX + 100, 220), (CX + 92, 170), (CX + 50, 150), (CX + 14, 116), (CX - 30, 160), (CX - 80, 176),
           (CX - 98, 220)]
    locks = []
    for s_ in (-1, 1):
        x = CX + s_ * 108
        locks.append(([(x, 150), (x + 22 * s_, 240), (x + 12 * s_, 330), (x + 30 * s_, 410), (x + 16 * s_, 500)], 44))
        locks.append(([(x - 8 * s_, 180), (x + 4 * s_, 270), (x - 2 * s_, 350), (x + 10 * s_, 430), (x + 2 * s_, 470)], 28))
    locks += [([(CX + 14, 100), (CX - 30, 120), (CX - 76, 160), (CX - 104, 220)], 30),
              ([(CX + 16, 100), (CX + 56, 120), (CX + 92, 160), (CX + 106, 220)], 28),
              ([(CX + 10, 70), (CX - 50, 80), (CX - 100, 130), (CX - 112, 190)], 28),
              ([(CX + 20, 68), (CX + 70, 80), (CX + 106, 130), (CX + 114, 190)], 28)]
    c.front = hair_mass(pts, locks, hair, shine_band([(CX - 80, 110), (CX - 40, 82), (CX + 4, 72)], 10, 3) + shine_band([(CX + 30, 74), (CX + 70, 92), (CX + 96, 124)], 9, 3),
                        grain=0.05)
    return c


def sari():
    f = Face(skin="#c98a5c", top=90, chin=384, width=112, cheek=110, jaw=88, chin_w=30, neck=50,
             eye_y=236, eye_dx=54, eye_sx=1.0, eye_sy=1.12, eye_tilt=3, iris="#5a3a24", iris_s=1.1, lash=1.0, crease=0.4,
             brow="#2a1a12", brow_w=7, brow_len=36, brow_y=209, brow_arch=7, brow_tilt=2, brow_taper=0.35,
             nose="button", nose_sx=1.0, nose_sy=0.8, nose_y=289,
             mouth_y=320, mouth_w=25, smile=4, lips="#b85a62", lip_u=4.5, lip_l=6, blush=0.35, shadow=0.8)
    c = Char("sari", "Sari", f, "#4f8a78")
    c.ears = False
    cloth = "#e6d2b8"
    outer = shape(smooth([(CX, 46), (CX + 92, 66), (CX + 142, 140), (CX + 148, 250), (CX + 140, 330), (CX + 190, 420),
                          (CX + 130, 500), (CX, 536), (CX - 130, 500), (CX - 190, 420), (CX - 140, 330), (CX - 148, 250),
                          (CX - 142, 140), (CX - 92, 66)]))
    inner = shape(smooth([(CX, 154), (CX + 72, 168), (CX + 102, 214), (CX + 100, 282), (CX + 72, 338), (CX, 372),
                          (CX - 72, 338), (CX - 100, 282), (CX - 102, 214), (CX - 72, 168)]))
    m = outer * (1 - inner)
    sh = left_shadow(m, 26, 10)
    folds = mask(P(smooth([(CX - 110, 392), (CX, 446), (CX + 110, 392), (CX + 70, 440), (CX, 462), (CX - 70, 440)]))
                 + P(smooth([(CX - 150, 436), (CX, 504), (CX + 150, 436), (CX + 110, 490), (CX, 536), (CX - 110, 490)]))
                 + P(smooth([(CX + 104, 200), (CX + 130, 260), (CX + 120, 340), (CX + 96, 330), (CX + 108, 270)])))
    sh = np.maximum(sh, folds * 0.8)
    hi = mask(T([(CX + 10, 70), (CX + 70, 86), (CX + 116, 140)], 12) + T([(CX - 40, 470), (CX + 20, 480), (CX + 80, 466)], 8))
    st = strand_set([[(CX - 104, 394), (CX, 446), (CX + 108, 394)], [(CX - 146, 438), (CX, 504), (CX + 150, 438)],
                     [(CX - 90, 110), (CX - 20, 84), (CX + 60, 92)], [(CX + 118, 190), (CX + 128, 270), (CX + 116, 340)],
                     [(CX - 118, 210), (CX - 126, 290), (CX - 112, 350)]], 2.6)
    lay = paint_hair(m, cloth, sh, hi * 0.6, st, None, grain=0.03, sh_k=0.84, hi_k=1.06)
    cap = shape(smooth([(CX - 94, 186), (CX - 50, 162), (CX, 152), (CX + 50, 162), (CX + 94, 186), (CX + 50, 172), (CX, 168), (CX - 50, 172)]))
    capm = cap * inner
    paint_hair(capm, "#6a4a5a", left_shadow(capm, 6, 3), None, None, None, edge=2.2, grain=0.04, lay=lay)
    c.front = (np.maximum(m, capm), lay)
    c.clip = outer
    return c


CHARACTERS = [marcus, kenji, lukas, arjun, amara, mei, sofia, sari]
EYES = {"eyes_open": "open", "eyes_half": "half", "eyes_closed": "closed",
        "eyes_left": "left", "eyes_right": "right", "eyes_focus": "focus"}
MOUTHS = {"mouth_0": 0, "mouth_1": 1, "mouth_2": 2, "mouth_3": 3, "mouth_yawn": "yawn"}


def build(c):
    f = c.face
    body = np.zeros((N, N, 4), np.float32)
    if c.back is not None:
        comp_layer(body, c.back)
    comp(body, torso_for(rgb(c.outfit), f.sk))
    head = Layer()
    head.over(f.neck_layer())
    if c.ears:
        head.over(f.ears_layer())
    face = f.head_layer()
    if c.front is not None:
        cast_shadow(face, c.front[0], f)
    f.outline_layer(face)
    head.over(face)
    if c.facial is not None:
        head.over(c.facial[1])
    f.brows_layer(head)
    if c.front is not None:
        head.over(c.front[1])
    if c.over is not None:
        head.over(c.over)
    if c.clip is not None:
        head.a *= np.maximum(c.clip, c.front[1].a)
    comp_layer(body, head)
    vis = f.face_mask().copy()
    if c.front is not None:
        vis = vis * (1 - c.front[1].a)
    f.visible = erode(vis, 3)
    layers = {"body": body}
    for n, k in EYES.items():
        layers[n] = f.eye_layer(k).full()
    for n, k in MOUTHS.items():
        layers[n] = f.mouth_layer(k).full()
    if c.accessory is not None:
        layers["accessory"] = c.accessory.full()
    return layers


def save(a, p):
    """Save as a 256-color palette PNG with a fully transparent background."""
    a = np.clip(np.round(a), 0, 255).astype(np.uint8)
    al = a[..., 3]
    vis = al > 8
    if not vis.any():
        to_img(a).save(p)
        return
    ys, xs = np.where(vis)
    y0, y1, x0, x1 = ys.min(), ys.max() + 1, xs.min(), xs.max() + 1
    sub = a[y0:y1, x0:x1]
    sv = vis[y0:y1, x0:x1]
    opaque = sub[..., 3] > 200
    src = sub[opaque][:, :3] if opaque.sum() > 64 else sub[sv][:, :3]
    # Build the palette from visible pixels only.
    ncol = 160
    strip = Image.fromarray(src.reshape(1, -1, 3) if len(src) < 4096 else src[:len(src) // 1024 * 1024].reshape(-1, 1024, 3), "RGB")
    pal_img = strip.quantize(ncol, method=Image.Quantize.MEDIANCUT, kmeans=2, dither=Image.Dither.NONE)
    pal = np.array(pal_img.getpalette()[:ncol * 3], np.uint8).reshape(-1, 3)
    rgbim = Image.fromarray(np.ascontiguousarray(sub[..., :3]), "RGB")
    idx = np.asarray(rgbim.quantize(palette=pal_img, dither=Image.Dither.NONE)).astype(np.int32)
    idx = np.minimum(idx, len(pal) - 1)
    out = np.zeros((N, N), np.uint8)
    o = (idx + 1).astype(np.uint8)
    o[~sv] = 0
    # Edge pixels: a small set of translucent palette entries.
    edge = sv & (sub[..., 3] <= 200)
    extra = []
    if edge.any():
        ec = sub[edge][:, :3]
        ea = sub[edge][:, 3].astype(np.int32)
        levels = np.array([48, 96, 144, 184])
        lv = np.abs(ea[:, None] - levels[None, :]).argmin(1)
        eimg = Image.fromarray(ec.reshape(1, -1, 3), "RGB")
        epal_img = eimg.quantize(13, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        epal = np.array(epal_img.getpalette()[:13 * 3], np.uint8).reshape(-1, 3)
        ei = np.minimum(np.asarray(eimg.quantize(palette=epal_img, dither=Image.Dither.NONE)).ravel().astype(np.int32), len(epal) - 1)
        base = len(pal) + 1
        for i in range(len(epal)):
            for l in levels:
                extra.append((*epal[i], l))
        o[edge] = (base + ei * 4 + lv).astype(np.uint8)
    out[y0:y1, x0:x1] = o
    table = [(0, 0, 0, 0)] + [(*c, 255) for c in pal] + extra
    q = Image.fromarray(out, "P")
    q.putpalette([int(v) for c in table for v in c], "RGBA")
    q.save(p, optimize=True)


def composite(d, eyes="eyes_open", mouth="mouth_0"):
    out = Image.open(d / "body.png").convert("RGBA")
    for n in (eyes, mouth, "accessory"):
        p = d / f"{n}.png"
        if p.exists():
            out.alpha_composite(Image.open(p).convert("RGBA"))
    return out


def main(only=None):
    keep = {"fj"} | {fn.__name__ for fn in CHARACTERS}
    for d in OUT.iterdir():
        if d.is_dir() and d.name not in keep:
            shutil.rmtree(d)
    results = {}
    for fn in CHARACTERS:
        if only and fn.__name__ not in only:
            continue
        c = fn()
        d = OUT / c.key
        if d.exists():
            shutil.rmtree(d)
        d.mkdir(parents=True)
        layers = build(c)
        for n, a in layers.items():
            save(a, d / f"{n}.png")
        (d / "character.toml").write_text(
            f'name = "{c.name}"\nskin = "{c.face.skin}"\noutfit = "{c.outfit}"\n\n'
            f'[canvas]\nwidth = 1024\nheight = 1024\n\n[mouse]\nmouse_range = 12\n', encoding="utf-8")
        results[c.key] = d
        print(c.key, sum(p.stat().st_size for p in d.iterdir()) // 1024, "KB", flush=True)
    return results


BG = (60, 90, 80, 255)


def tile(im, box, size):
    t = Image.new("RGBA", (box[2] - box[0], box[3] - box[1]), BG)
    t.alpha_composite(im.crop(box))
    return t.resize(size, Image.LANCZOS)


def previews(results):
    items = [composite(BASE)] + [composite(results[k]) for k in results]
    cols, S_ = 3, 400
    rows = (len(items) + cols - 1) // cols
    sheet = Image.new("RGBA", (S_ * cols, S_ * rows), BG)
    for i, p in enumerate(items):
        sheet.alpha_composite(tile(p, (247, 10, 767, 530), (S_, S_)), ((i % cols) * S_, (i // cols) * S_))
    sheet.convert("RGB").save(ROOT / "art_src" / "chars.png")

    picks = [k for k in ("kenji", "sofia", "marcus") if k in results][:2]
    variants = [(e, "mouth_0") for e in EYES] + [("eyes_open", m) for m in MOUTHS][1:]
    tw, th = 240, 220
    sheet = Image.new("RGBA", (tw * 5, th * 2 * len(picks)), BG)
    for r, k in enumerate(picks):
        for i, (e, m) in enumerate(variants):
            p = composite(results[k], e, m)
            sheet.alpha_composite(tile(p, (377, 170, 637, 408), (tw, th)), ((i % 5) * tw, (r * 2 + i // 5) * th))
    sheet.convert("RGB").save(ROOT / "art_src" / "chars_expr.png")


if __name__ == "__main__":
    only = sys.argv[1:] or None
    res = main(only)
    previews(res)
