"""Build the expression, idle, and driving layers for the boop character.

Pass --only name[,name...] to rebuild just those layers.
"""
import argparse
import io
import math
import sys
from pathlib import Path

import numpy as np
import resvg_py
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets" / "characters" / "fj"
N = 1024
S = 4
INK = (38, 24, 20, 255)


def load(name):
    return Image.open(OUT / f"{name}.png").convert("RGBA")


def painter():
    im = Image.new("RGBA", (N * S, N * S), (0, 0, 0, 0))
    return im, ImageDraw.Draw(im)


def finish(im):
    return im.resize((N, N), Image.LANCZOS)


def pts(p):
    return [(x * S, y * S) for x, y in p]


def box(b):
    return [v * S for v in b]


def stroke(d, p, w=3.0, fill=INK):
    q = pts(p)
    d.line(q, fill=fill, width=int(w * S), joint="curve")
    r = w * S / 2
    for x, y in (q[0], q[-1]):
        d.ellipse([x - r, y - r, x + r, y + r], fill=fill)


def curve(a, b, c, n=24):
    t = np.linspace(0, 1, n)[:, None]
    p = (1 - t) ** 2 * np.array(a) + 2 * (1 - t) * t * np.array(b) + t ** 2 * np.array(c)
    return [tuple(v) for v in p]


def shape(d, p, fill, w=3.0):
    d.polygon(pts(p), fill=fill)
    stroke(d, list(p) + [p[0]], w)


def arr(im):
    return np.asarray(im).astype(np.float32)


def img(a):
    a = np.clip(np.round(a), 0, 255).astype(np.uint8)
    a[a[..., 3] == 0] = 0
    return Image.fromarray(a, "RGBA")


def lum(a):
    return 0.3 * a[..., 0] + 0.59 * a[..., 1] + 0.11 * a[..., 2]


def blur(m, r):
    """Gaussian blur of a float mask in [0, 1]."""
    im = Image.fromarray(np.clip(m * 255, 0, 255).astype(np.uint8), "L")
    return np.asarray(im.filter(ImageFilter.GaussianBlur(r))).astype(np.float32) / 255


def grow(m, k):
    """Dilate (k > 0) or erode (k < 0) a mask, working only on its bounding box."""
    m = np.clip(m, 0, 1)
    ys, xs = np.nonzero(m > 0)
    out = np.zeros_like(m, dtype=np.float32)
    if not len(ys):
        return out
    p = abs(k)
    y0, y1 = max(ys.min() - p, 0), min(ys.max() + p + 1, m.shape[0])
    x0, x1 = max(xs.min() - p, 0), min(xs.max() + p + 1, m.shape[1])
    im = Image.fromarray((m[y0:y1, x0:x1] * 255).astype(np.uint8), "L")
    f = ImageFilter.MaxFilter(k) if k > 0 else ImageFilter.MinFilter(-k)
    out[y0:y1, x0:x1] = np.asarray(im.filter(f)).astype(np.float32) / 255
    return out


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def over(dst, src):
    """Alpha-composite float RGBA arrays (straight alpha)."""
    sa = src[..., 3:4] / 255
    da = dst[..., 3:4] / 255
    oa = sa + da * (1 - sa)
    rgb = (src[..., :3] * sa + dst[..., :3] * da * (1 - sa)) / np.maximum(oa, 1e-6)
    return np.concatenate([rgb, oa * 255], axis=2)


def sample(src, x, y):
    """Bilinear sample of a premultiplied float image."""
    h, w = src.shape[:2]
    x0 = np.floor(x).astype(np.int32)
    y0 = np.floor(y).astype(np.int32)
    fx = (x - x0)[..., None]
    fy = (y - y0)[..., None]
    xa, xb = np.clip(x0, 0, w - 1), np.clip(x0 + 1, 0, w - 1)
    ya, yb = np.clip(y0, 0, h - 1), np.clip(y0 + 1, 0, h - 1)
    top = src[ya, xa] * (1 - fx) + src[ya, xb] * fx
    bot = src[yb, xa] * (1 - fx) + src[yb, xb] * fx
    out = top * (1 - fy) + bot * fy
    outside = (x < 0) | (y < 0) | (x > w - 1) | (y > h - 1)
    out[outside] = 0
    return out


def premul(a):
    p = a.copy()
    p[..., :3] *= p[..., 3:4] / 255
    return p


def unpremul(p):
    a = p.copy()
    a[..., :3] = a[..., :3] / np.maximum(a[..., 3:4] / 255, 1e-6)
    a[a[..., 3] < 0.5] = 0
    return a


def svg(body, defs=""):
    doc = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{N}" height="{N}" viewBox="0 0 {N} {N}">'
           f'<defs>{defs}</defs><g stroke-linejoin="round" stroke-linecap="round">{body}</g></svg>')
    data = resvg_py.svg_to_bytes(svg_string=doc, skip_system_fonts=True)
    return Image.open(io.BytesIO(bytes(data))).convert("RGBA")


def path(d, fill="none", stroke="none", w=0, extra=""):
    return f'<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="{w}" {extra}/>'


def circle(cx, cy, r, fill, stroke="none", w=0, extra=""):
    return f'<circle cx="{cx:.2f}" cy="{cy:.2f}" r="{r:.2f}" fill="{fill}" stroke="{stroke}" stroke-width="{w}" {extra}/>'


def lin(gid, stops, x1=0, y1=0, x2=0, y2=1, user=False):
    u = ' gradientUnits="userSpaceOnUse"' if user else ""
    s = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
    return f'<linearGradient id="{gid}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"{u}>{s}</linearGradient>'


def rad(gid, stops, cx=0.5, cy=0.5, r=0.5, fx=None, fy=None, user=False):
    u = ' gradientUnits="userSpaceOnUse"' if user else ""
    fx = cx if fx is None else fx
    fy = cy if fy is None else fy
    s = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
    return f'<radialGradient id="{gid}" cx="{cx}" cy="{cy}" r="{r}" fx="{fx}" fy="{fy}"{u}>{s}</radialGradient>'


def save(name, im, colors=None):
    a = np.asarray(im.convert("RGBA")).copy()
    if colors:
        vis = a[..., 3] > 0
        ys, xs = np.nonzero(vis)
        if len(ys):
            y0, y1, x0, x1 = ys.min(), ys.max() + 1, xs.min(), xs.max() + 1
            sub = a[y0:y1, x0:x1]
            rgb_ = sub[..., :3].copy()
            vis_ = sub[..., 3] > 0
            # Keep invisible pixels from using up the palette.
            rgb_[~vis_] = np.median(rgb_[vis_], axis=0).astype(np.uint8)
            rgb_im = Image.fromarray(rgb_, "RGB")
            q = rgb_im.quantize(colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).convert("RGB")
            sub[..., :3] = np.asarray(q)
    a[a[..., 3] == 0] = 0
    Image.fromarray(a, "RGBA").save(OUT / f"{name}.png", optimize=True)


QUANT = {"drive_arms": 64, "drive_hands": 96, "wrist_cover": 96,
         "wheel": 160, "wheel_base": 96, "desk_clean": 128}

ONLY = None
if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="Build the extra fj character layers.")
    ap.add_argument("--only", help="comma-separated layer names to rebuild, e.g. eyes_focus,mouth_yawn")
    only_arg = ap.parse_args().only
    if only_arg:
        ONLY = {n.strip() for n in only_arg.split(",") if n.strip()}
        known = {"eyes_left", "eyes_right", "eyes_focus", "sweat", "mouth_yawn", *QUANT}
        if ONLY - known:
            ap.error(f"unknown layers: {', '.join(sorted(ONLY - known))}")

layers = {}
body = arr(load("body"))
eyes = arr(load("eyes_open"))
YY, XX = np.mgrid[0:N, 0:N]

# Eye regions in final coordinates.
EYES = [(408, 490), (525, 607)]
EYE_Y0, EYE_Y1 = 210, 256
LASH = np.array([10, 8, 9], np.float32)
IRIS_RING = np.array([6, 16, 30], np.float32)


def eye_model(x0, x1):
    """Fit the iris circle and the lid contours of one open eye."""
    x0, x1 = x0 - 6, x1 + 6
    sub = eyes[EYE_Y0:EYE_Y1, x0:x1]
    L = lum(sub)
    h, w = L.shape
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    blue = (sub[..., 2] > sub[..., 0] + 30) & (sub[..., 2] > 90)
    c0 = int(round(xx[blue].mean()))
    # Iris outline on the rows where sclera flanks it.
    edge = []
    for y in range(229 - EYE_Y0, 243 - EYE_Y0):
        row = L[y, c0 - 18:c0 + 19]
        dark = np.nonzero(row < 120)[0]
        i, j = dark[0], dark[-1]
        a, b = row[i - 1], row[i]
        edge.append((c0 - 18 + i - 1 + (a - 120) / max(a - b, 1), y))
        a, b = row[j], row[j + 1]
        edge.append((c0 - 18 + j + (120 - a) / max(b - a, 1), y))
    p = np.array(edge)
    A = np.c_[2 * p, np.ones(len(p))]
    k = np.linalg.lstsq(A, (p ** 2).sum(1), rcond=None)[0]
    cx, cy = k[:2]
    r = math.sqrt(k[2] + cx ** 2 + cy ** 2)

    white = (L > 190) & (sub[..., 2] > 170) & (np.abs(xx - cx) > r + 1.5)
    tops, bots = [], []
    for x in range(w):
        ys = np.nonzero(white[:, x])[0]
        if len(ys) < 3:
            continue
        t, b = ys[0], ys[-1]
        l0, l1 = L[t - 1, x], L[t, x]
        if l0 >= 128:
            l0, l1, t = L[t - 2, x], l0, t - 1
        tops.append((x, t - 1 + np.clip((128 - l0) / max(l1 - l0, 1), 0, 1)))
        # Blue separates sclera from skin most clearly.
        B_ = sub[:, x, 2]
        while b + 1 < h - 1 and B_[b + 1] > 160:
            b += 1
        m0, m1 = B_[b], B_[b + 1]
        bots.append((x, b + np.clip((m0 - 160) / max(m0 - m1, 1), 0, 1)))
    # The upper lid also shows above the brighter parts of the iris.
    for x in range(int(cx - r + 4), int(cx + r - 3)):
        for y in range(int(cy - 10), int(cy - 4)):
            l0, l1 = L[y, x], L[y + 1, x]
            if l0 < 40 and l1 > 90:
                tops.append((x, y + np.clip((60 - l0) / (l1 - l0), 0, 1)))
                break
    tops, bots = np.array(tops), np.array(bots)
    cols = np.arange(w, dtype=np.float32)
    # Bridge the iris gap with a rounded curve anchored on both sides.
    left = bots[bots[:, 0] < cx][-3:].mean(0)
    right = bots[bots[:, 0] > cx][:3].mean(0)
    bridge = np.linspace(left[0], right[0], 11)[1:-1]
    s_ = (bridge - left[0]) / (right[0] - left[0])
    mid = left[1] + (right[1] - left[1]) * s_ + 1.5 * 4 * s_ * (1 - s_)
    bfit = np.vstack([bots, np.c_[bridge, mid], np.c_[bridge, mid]])
    top = np.polyval(np.polyfit(tops[:, 0] - cx, tops[:, 1], 4), cols - cx) + 0.4
    bot = np.polyval(np.polyfit(bfit[:, 0] - cx, bfit[:, 1], 3), cols - cx)
    lo, hi = bots[0, 0], bots[-1, 0]
    sclera = np.median(sub[white & (L > 235)][:, :3], axis=0)
    return dict(x0=x0, x1=x1, sub=sub, yy=yy, xx=xx, cx=cx, cy=cy, r=r,
                top=top, bot=bot, lo=lo, hi=hi, sclera=sclera)


EYE_MODELS = [eye_model(x0, x1) for x0, x1 in EYES]


def opening(m, top=None):
    """Antialiased coverage of the eye opening."""
    top = m["top"] if top is None else top
    yy = m["yy"]
    return np.clip(yy - top[None] + 0.5, 0, 1) * np.clip((m["bot"][None] - yy) / 1.6 + 0.5, 0, 1)


def iris_sprite(m):
    """The original iris with the parts hidden behind the lids rebuilt."""
    sub, yy, xx, cx, cy, r = m["sub"], m["yy"], m["xx"], m["cx"], m["cy"], m["r"]
    d = np.hypot(xx - cx, yy - cy)
    col = sub[..., :3].copy()
    blue = (col[..., 2] > col[..., 0] + 40) & (d < r - 3)
    tint = np.median(col[blue], axis=0)
    seen = (smoothstep(m["top"][None] + 0.3, m["top"][None] + 1.1, yy)
            * smoothstep(m["bot"][None] - 0.4, m["bot"][None] - 1.2, yy)
            * smoothstep(r - 1.5, r - 2.5, d))[..., None]
    # Mirror the visible iris into the hidden caps so the texture continues.
    mirror = col.copy()
    for x in range(int(cx - r), int(cx + r) + 2):
        ys = np.nonzero(seen[:, x, 0] > 0.99)[0]
        if len(ys) > 4:
            a, b = ys[0], ys[-1]
            up = np.clip(2 * a - np.arange(a), a, b)
            dn = np.clip(2 * b - np.arange(b + 1, len(col)), a, b)
            mirror[:a, x] = col[up, x]
            mirror[b + 1:, x] = col[dn, x]
        else:
            mirror[:, x] = tint
    filled = col * seen + mirror * (1 - seen)
    ring = smoothstep(r - 3.2, r - 2.2, d)[..., None]
    return filled * (1 - ring) + IRIS_RING * ring


def look(dx):
    out = eyes.copy()
    for m in EYE_MODELS:
        sub, yy, xx, cx, cy, r = m["sub"], m["yy"], m["xx"], m["cx"], m["cy"], m["r"]
        top, bot = m["top"][None], m["bot"][None]
        skin = body[EYE_Y0:EYE_Y1, m["x0"]:m["x1"], :3]
        # Clean sclera with the shifted iris clipped to the opening.
        spr = np.roll(iris_sprite(m), dx, axis=1)
        ia = np.clip(r - np.hypot(xx - (cx + dx), yy - cy) + 0.5, 0, 1)[..., None]
        inner = m["sclera"] * (1 - ia) + spr * ia
        orig = sub[..., :3]
        upper_half = yy < (top + bot) / 2
        # Exterior: lash above, skin with a soft lower-lid shade below.
        shade = np.exp(-((yy - bot - 1.3) ** 2) / 1.5)[..., None]
        below = skin * (1 - shade * np.array([0.10, 0.02, -0.12], np.float32))
        # Keep the dark outer-corner lash where it runs below the opening.
        wedge = (smoothstep(r + 1.5, r + 3, np.abs(xx - cx)) * smoothstep(130, 90, lum(sub)))[..., None]
        below = below * (1 - wedge) + orig * wedge
        above = np.where((lum(sub) < 40)[..., None], orig, LASH)
        outer = np.where(upper_half[..., None], above, below)
        cov = opening(m)[..., None]
        rebuilt = outer * (1 - cov) + inner * cov
        # Repaint the span touched by the old and new iris with one continuous lid edge.
        a0, a1 = min(cx, cx + dx) - r - 0.5, max(cx, cx + dx) + r + 0.5
        span = smoothstep(a0 - 3, a0, xx) * smoothstep(a1 + 3, a1, xx)
        band = smoothstep(top - 2.5, top - 1.5, yy) * smoothstep(bot + 4.5, bot + 2.5, yy)
        wgt = (span * band)[..., None]
        out[EYE_Y0:EYE_Y1, m["x0"]:m["x1"], :3] = orig * (1 - wgt) + rebuilt * wgt
    return img(out)


layers["eyes_left"] = look(-7)
layers["eyes_right"] = look(7)


def focus_eyes():
    """Lowered upper lids that slant toward the nose and replace the original lash line."""
    out = eyes.copy()
    for i, m in enumerate(EYE_MODELS):
        sub, yy, xx = m["sub"], m["yy"], m["xx"]
        skin = body[EYE_Y0:EYE_Y1, m["x0"]:m["x1"], :3]
        cols = np.arange(sub.shape[1], dtype=np.float32)
        sgn = 1 if i == 0 else -1
        outer_x, inner_x = (m["lo"] - 2, m["hi"] + 2) if i == 0 else (m["hi"] + 2, m["lo"] - 2)
        length = abs(inner_x - outer_x)
        u = (cols - outer_x) * sgn
        t = np.clip(u / length, 0, 1)
        # Underside of the new lid, from the outer corner down to the inner corner.
        y_out, y_in = 230.8 - EYE_Y0, 236.2 - EYE_Y0
        lid = y_out + (y_in - y_out) * t ** 1.25 - 1.2 * np.sin(np.pi * t)
        lid = np.where((u > 0) & (u < length), np.maximum(lid, m["top"]), lid)
        # Past the outer corner the stroke tapers into the original corner wedge.
        ext = 6.5
        dip = np.clip(-u / ext, 0, 1)
        thick = (4.2 - 2.4 * t) * smoothstep(length + 2, length - 2, u)
        upper = lid - thick + (thick - 0.4) * dip ** 1.6
        lower = lid + 1.8 * np.sin(np.pi * np.minimum(dip * 1.3, 1)) - 0.4 * dip
        # Coverage of the stroke band [upper, lower].
        stroke_c = np.clip(np.minimum(yy + 0.5, lower[None]) - np.maximum(yy - 0.5, upper[None]), 0, 1)
        stroke_c *= (u > -ext)[None]
        # Everything above the new lid becomes skin; clear the old lash beyond both corners.
        clear = np.where(u < 0, np.where(u > -ext, lower, lid + 2), np.where(u > length, y_in + 1.5, lid))
        cover = np.clip(clear[None] - yy + 0.5, 0, 1)
        # Keep the eyebrow fragments along the top edge of the patch.
        cover *= smoothstep(216 - EYE_Y0, 219 - EYE_Y0, yy)
        # Fill the opening right up to the new lid so no old lash shows beneath it.
        orig = sub[..., :3]
        in_open = (cols >= m["lo"]) & (cols <= m["hi"])
        near = (np.clip(lid[None] + 2.0 - yy, 0, 1) * (yy > upper[None]) * in_open[None]
                * (yy < m["bot"][None] - 1))
        ia = np.clip(m["r"] - np.hypot(xx - m["cx"], yy - m["cy"]) + 0.5, 0, 1)[..., None]
        inner = m["sclera"] * (1 - ia) + iris_sprite(m) * ia
        fill = near[..., None]
        base = orig * (1 - fill) + inner * fill
        # Skin only shows above the middle of the stroke, so the lid edge stays crisp.
        under = (upper + lower) / 2
        cover = np.where((thick > 1)[None] & (u > 0)[None] & (u < length)[None],
                         (yy < under[None]) * smoothstep(216 - EYE_Y0, 219 - EYE_Y0, yy), cover)
        base = base * (1 - cover[..., None]) + skin * cover[..., None]
        res = base * (1 - stroke_c[..., None]) + LASH * stroke_c[..., None]
        out[EYE_Y0:EYE_Y1, m["x0"]:m["x1"], :3] = res
    return img(out)


layers["eyes_focus"] = focus_eyes()

# Sweat drops on the face, clear of the ears.
im, d = painter()
for cx, cy, k in ((590, 186, 0.95), (430, 276, 0.68)):
    drop = curve((cx, cy - 18 * k), (cx + 16 * k, cy + 4 * k), (cx, cy + 12 * k)) + \
        curve((cx, cy + 12 * k), (cx - 16 * k, cy + 4 * k), (cx, cy - 18 * k))
    shape(d, drop, (120, 200, 255, 255), 2.2)
    d.ellipse(box((cx - 4 * k, cy, cx - 1 * k, cy + 6 * k)), fill=(235, 248, 255, 255))
layers["sweat"] = finish(im)

# Yawning mouth, kept between the mustache and the goatee.
yawn = load("mouth_0")
ya = np.asarray(yawn).copy()
ya[..., :3] = body[..., :3].astype(np.uint8)
yawn = Image.fromarray(ya, "RGBA")
cx, cy, rx, ry = 507, 324.2, 13.0, 10.6
oval = f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}"'
yawn.alpha_composite(svg(
    f'{oval} fill="rgb(92,30,30)"/>'
    f'<ellipse cx="{cx}" cy="{cy + ry - 2}" rx="{rx * 0.72}" ry="{ry * 0.62}" fill="rgb(196,86,84)" clip-path="url(#yawn)"/>'
    f'{oval} fill="none" stroke="rgb(38,24,20)" stroke-width="2.4"/>',
    f'<clipPath id="yawn">{oval}/></clipPath>'))
layers["mouth_yawn"] = yawn

if ONLY is not None and ONLY <= set(layers):
    for name in sorted(ONLY):
        save(name, layers[name], QUANT.get(name))
    sys.exit(0)

# ---------------------------------------------------------------- clean desk
desk = arr(load("desk"))
clean = desk.copy()
dl = lum(desk)
# Find the soft shadows left by the keyboard and mouse near the front of the desk.
shadow = np.zeros((N, N), np.float32)
row_ref = np.zeros((N, 3), np.float32)
for y in range(910, 974):
    xs = np.nonzero(desk[y, :, 3] > 250)[0]
    lo, hi = xs[0] + 12, xs[-1] - 12
    sides = np.concatenate([desk[y, lo:lo + 40, :3], desk[y, hi - 30:hi, :3]])
    row_ref[y] = np.median(sides, axis=0)
    ref = lum(row_ref[y])
    shadow[y, lo:hi] = np.clip((ref - dl[y, lo:hi]) / ref, 0, 1)
sm = blur(shadow, 7)
mask = smoothstep(0.025, 0.07, sm)
mask = np.maximum(mask, blur(grow((mask > 0.3).astype(np.float32), 15), 6))
mask[:912] = 0
mask[973:] = 0
# Borrow clean grain from higher up on the desk and match each row's tone.
src_y = np.clip(YY - 70, 0, N - 1)
donor = desk[src_y, XX, :3].copy()
for y in range(912, 973):
    xs = np.nonzero(desk[y, :, 3] > 250)[0]
    lo, hi = xs[0] + 10, xs[-1] - 10
    dref = np.median(donor[y, 200:820], axis=0)
    donor[y] *= row_ref[y] / np.maximum(dref, 1)
    mask[y, :lo] = 0
    mask[y, hi:] = 0
clean[..., :3] = desk[..., :3] * (1 - mask[..., None]) + donor * mask[..., None]
layers["desk_clean"] = img(clean)

# ---------------------------------------------------------------- wrist cover
br, bg, bb, ba = (body[..., i] for i in range(4))
skin_px = (ba > 0) & (br - bb > 50) & (br > 70)
# Original keyboard hand painted on the body over the torso.
hand_zone = (XX > 580) & (XX < 760) & (YY > 718) & (YY < 800)
old = hand_zone & skin_px
# Include the ink outline around the old hand.
old = grow(old.astype(np.float32), 11)
# Continue the torso's right edge downward; the forearm covers the gap beside it.
torso_edge = 700 + 30 * smoothstep(698, 742, YY)
in_torso = 1 - smoothstep(torso_edge - 1.0, torso_edge + 1.0, XX)
core = grow(old, 5)
cover = np.maximum(core, blur(grow(core, 7), 3.0))
# Round off the transition where the torso edge widens over the old hand.
bridge = ((XX > 690) & (YY > 700) & (YY < 800)).astype(np.float32) * smoothstep(700, 712, YY)
cover = np.maximum(cover, bridge)
cover *= in_torso
cover *= (ba > 0) | (bridge > 0)
# Borrow the mirrored left side of the hoodie. The pocket is mirrored exactly and
# the outer cloth is gently stretched so both torso edges line up.
MID = 502
left_edge = 306 + np.clip(YY - 720, 0, 80) * 0.12
anchor = 630
t_out = np.clip((XX - anchor) / np.maximum(torso_edge - anchor, 1), 0, 1)
mx = np.where(XX <= anchor, 2 * MID - XX, (2 * MID - anchor) * (1 - t_out) + left_edge * t_out)
my = np.minimum(YY, 775)
mb = unpremul(sample(premul(body), mx.astype(np.float32), my.astype(np.float32)))
ref_zone = (XX > 600) & (XX < 690) & (YY > 690) & (YY < 715) & ~skin_px
tone = body[ref_zone, :3].mean(0) / np.maximum(mb[ref_zone, :3].mean(0), 1)
cloth = np.median(body[ref_zone, :3], axis=0)
bad = (mb[..., 3] < 120) | ((mb[..., 0] - mb[..., 2]) > 55)
bad = grow(bad.astype(np.float32), 9)
alt = body[np.clip(my - 24, 0, N - 1), np.clip(mx.astype(int) + 36, 0, N - 1)]
alt_ok = (alt[..., 3] > 120) & ((alt[..., 0] - alt[..., 2]) < 55)
fillc = np.where(alt_ok[..., None], alt[..., :3], cloth)
bw = np.maximum(bad, blur(bad, 3))[..., None]
rgb_c = (mb[..., :3] * (1 - bw) + fillc * bw) * tone
# Shade the outer edge of the torso like the original silhouette.
rim = smoothstep(torso_edge - 10, torso_edge, XX)[..., None]
rgb_c = rgb_c * (1 - 0.18 * rim)
wc = np.zeros_like(body)
wc[..., :3] = rgb_c
wc[..., 3] = np.clip(cover, 0, 1) * 255
layers["wrist_cover"] = img(wc)

# ---------------------------------------------------------------- original hand art
SKIN_INK = np.array([52, 26, 12], np.float32)


def composite(names):
    c = load(names[0])
    for n in names[1:]:
        c.alpha_composite(load(n))
    return arr(c)


def clean_hand(a):
    """Drop stray specks and desk-colored fringe from the original hand art."""
    a = a.copy()
    al = a[..., 3] / 255
    solid = (al > 0.5).astype(np.float32)
    # Opening removes hairline specks.
    opened = grow(grow(solid, -5), 7)
    a[..., 3] *= blur(opened, 0.6)
    return a


KB = clean_hand(composite(["hand_keyboard", "finger_shift", "finger_a", "finger_ws", "finger_d", "finger_space"]))


def foreshorten(src, knuckle, direction, k=0.86):
    """Slightly shorten the fingers beyond the knuckles to suggest a grip."""
    d = np.asarray(direction, float)
    d /= np.linalg.norm(d)
    x0, y0, x1, y1 = 540, 660, 900, 900
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    rx, ry = xx - knuckle[0], yy - knuckle[1]
    along = rx * d[0] + ry * d[1]
    # Smoothly ramp into the compressed region.
    ramp = np.clip(along, 0, None)
    src_along = np.where(along > 0, ramp / k, along)
    shift = src_along - along
    out = np.zeros_like(src)
    out[y0:y1, x0:x1] = unpremul(sample(premul(src), xx + d[0] * shift, yy + d[1] * shift))
    return out


KB_GRIP = foreshorten(KB, (705, 790), (-0.35, 0.94))

# Keyboard hand landmarks: forearm runs from the cuff to the wrist.
KB_CUFF = np.array([808.0, 738.0])
KB_WRIST = np.array([764.0, 764.0])
KB_DIR = KB_WRIST - KB_CUFF
KB_DIR /= np.linalg.norm(KB_DIR)
KB_NRM = np.array([-KB_DIR[1], KB_DIR[0]])  # points toward the upper side of the forearm
if KB_NRM[1] > 0:
    KB_NRM = -KB_NRM


def unit(v):
    v = np.asarray(v, float)
    return v / np.linalg.norm(v)


def forearm_texture():
    """Rectified strip of the original forearm skin, indexed by (along, across)."""
    L, W = 64, 96
    u, v = np.meshgrid(np.linspace(-18, 34, L), np.linspace(-1, 1, W), indexing="ij")
    half = 40 - 6 * np.clip((u + 18) / 52, 0, 1)
    x = KB_CUFF[0] + KB_DIR[0] * u + KB_NRM[0] * v * half
    y = KB_CUFF[1] + KB_DIR[1] * u + KB_NRM[1] * v * half
    t = unpremul(sample(premul(KB), x.astype(np.float32), y.astype(np.float32)))
    # Replace any missing samples with the nearest valid skin across the strip.
    for i in range(L):
        ok = np.nonzero(t[i, :, 3] > 240)[0]
        if len(ok):
            idx = np.clip(np.arange(W), ok[0] + 2, ok[-1] - 2)
            t[i] = t[i, idx]
    t[..., 3] = 255
    return t


TEX = forearm_texture()


def skin_detail():
    """Long strip of fine skin detail quilted from the original forearm skin."""
    patch_ = KB[704:760, 784:836, :3]
    low = np.asarray(Image.fromarray(patch_.astype(np.uint8)).filter(ImageFilter.GaussianBlur(4))).astype(np.float32)
    det = np.clip(patch_ - low, -14, 14)
    rng = np.random.default_rng(7)
    H, W = 420, 160
    acc = np.zeros((H, W, 3), np.float32)
    wsum = np.zeros((H, W, 1), np.float32)
    ph, pw = det.shape[:2]
    wy = np.hanning(ph)[:, None]
    wx = np.hanning(pw)[None, :]
    win = (wy * wx)[..., None] + 1e-3
    for y in range(-ph // 2, H, ph // 3):
        for x in range(-pw // 2, W, pw // 3):
            d = det
            if rng.random() < 0.5:
                d = d[::-1]
            if rng.random() < 0.5:
                d = d[:, ::-1]
            yy0, xx0 = y + rng.integers(-6, 7), x + rng.integers(-6, 7)
            ya, yb = max(yy0, 0), min(yy0 + ph, H)
            xa, xb = max(xx0, 0), min(xx0 + pw, W)
            if ya >= yb or xa >= xb:
                continue
            sl = (slice(ya - yy0, yb - yy0), slice(xa - xx0, xb - xx0))
            acc[ya:yb, xa:xb] += d[sl] * win[sl]
            wsum[ya:yb, xa:xb] += win[sl]
    out = acc / np.maximum(wsum, 1e-3) * 1.6
    return np.concatenate([out, np.full((H, W, 1), 255, np.float32)], -1)


DETAIL = skin_detail()


TEX_SOFT = np.asarray(img(TEX).filter(ImageFilter.GaussianBlur(1.5))).astype(np.float32)


def tex_sample(u, v, t):
    """Forearm skin color at distance u along the arm and offset v in [-1, 1]."""
    L, W = TEX.shape[:2]
    vv = (np.clip(v, -1, 1) + 1) / 2 * (W - 1)
    # Stretch the original forearm shading along the new arm.
    uu = 6 + np.clip(t, 0, 1) * (L - 16)
    base = sample(TEX_SOFT, vv.astype(np.float32), uu.astype(np.float32))[..., :3]
    H, Wd = DETAIL.shape[:2]
    du = np.clip(u + 20, 0, H - 1)
    dv = np.clip(v * 60 + Wd / 2, 0, Wd - 1)
    det = sample(DETAIL, dv.astype(np.float32), du.astype(np.float32))[..., :3]
    return base + det


def hand_sprite(src, wrist, direction, back=26, fade=14, round_=0.0):
    """Keep the hand beyond the wrist plane, fading out toward the forearm."""
    s = src.copy()
    dx, dy = XX - wrist[0], YY - wrist[1]
    along = dx * direction[0] + dy * direction[1]
    across = -dx * direction[1] + dy * direction[0]
    # Optionally round off the end of the wrist stub.
    along = along - round_ * (across / 46.0) ** 2
    s[..., 3] *= smoothstep(-back, -back + fade, along)
    return s


def place(src, anchor, dst, angle, scale=1.0, flip=False):
    """Rotate/scale src so that anchor lands on dst. angle in degrees, clockwise."""
    th = math.radians(angle)
    c, s = math.cos(th), math.sin(th)
    ys, xs = np.nonzero(src[..., 3] > 0)
    # Bounding box of the transformed sprite.
    corners = np.array([[xs.min(), ys.min()], [xs.max(), ys.min()], [xs.min(), ys.max()], [xs.max(), ys.max()]], float)
    rel = corners - anchor
    if flip:
        rel[:, 0] *= -1
    R = np.array([[c, -s], [s, c]])
    tc = rel @ R.T * scale + dst
    x0, y0 = np.maximum(np.floor(tc.min(0)).astype(int) - 2, 0)
    x1, y1 = np.minimum(np.ceil(tc.max(0)).astype(int) + 3, N)
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    dx, dy = (xx - dst[0]) / scale, (yy - dst[1]) / scale
    rx = c * dx + s * dy
    ry = -s * dx + c * dy
    if flip:
        rx = -rx
    out = np.zeros((N, N, 4), np.float32)
    out[y0:y1, x0:x1] = unpremul(sample(premul(src), rx + anchor[0], ry + anchor[1]))
    return out


def xform_vec(v, angle, flip=False):
    v = np.array(v, float)
    if flip:
        v[0] *= -1
    th = math.radians(angle)
    c, s = math.cos(th), math.sin(th)
    return np.array([c * v[0] - s * v[1], s * v[0] + c * v[1]])


# Center of the original skin inside each sleeve opening.
CUFFS = {1: np.array([803.0, 742.0]), -1: np.array([201.0, 751.0])}


def blur_f(a, r):
    """Box-approximated blur for arbitrary float fields."""
    k = int(r)
    out = a.astype(np.float32)
    for _ in range(2):
        for ax in (0, 1):
            p = np.pad(out, [(k, k) if i == ax else (0, 0) for i in range(2)], mode="edge")
            c = np.cumsum(p, axis=ax, dtype=np.float64)
            c = np.concatenate([np.zeros_like(np.take(c, [0], axis=ax)), c], axis=ax)
            n = out.shape[ax]
            out = ((np.take(c, np.arange(2 * k + 1, 2 * k + 1 + n), axis=ax)
                    - np.take(c, np.arange(0, n), axis=ax)) / (2 * k + 1)).astype(np.float32)
    return out


def cubic(p0, p1, p2, p3, n=48):
    t = np.linspace(0, 1, n)[:, None]
    return (1 - t) ** 3 * p0 + 3 * (1 - t) ** 2 * t * p1 + 3 * (1 - t) * t ** 2 * p2 + t ** 3 * p3


def forearm(side, wrist, end_dir, w0=65, w1=40, bulge=0, extend=24, lead=40, exit_=60):
    """Textured forearm from the sleeve opening to the wrist."""
    cuff = CUFFS[side]
    wrist = np.asarray(wrist, float)
    end_dir = unit(end_dir)
    # Leave the sleeve heading inward like the original arm, then curve into the wrist.
    span = np.linalg.norm(wrist - cuff)
    straight = unit(wrist - cuff)
    c1 = cuff + unit(straight + np.array([-side * exit_ / 100.0, 0.0])) * span * 0.35
    c2 = wrist - unit(straight * 2 + end_dir) * min(lead, span * 0.3)
    tail = unit(straight + end_dir)
    end = wrist + tail * extend
    line_ = np.vstack([cubic(cuff, c1, c2, wrist), np.linspace(wrist, end, 6)[1:]])
    seg = np.linalg.norm(np.diff(line_, axis=0), axis=1)
    acc = np.concatenate([[0], np.cumsum(seg)])
    total = acc[-1]
    pad_ = w0 + bulge + 8
    x0, y0 = np.maximum((line_.min(0) - pad_).astype(int), 0)
    x1, y1 = np.minimum((line_.max(0) + pad_).astype(int), N)
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    best = np.full(xx.shape, 1e9, np.float32)
    bt = np.zeros(xx.shape, np.float32)
    bs = np.zeros(xx.shape, np.float32)
    for i in range(len(line_) - 1):
        a, b = line_[i], line_[i + 1]
        d = b - a
        ln = np.linalg.norm(d)
        d = d / ln
        qx, qy = xx - a[0], yy - a[1]
        t = np.clip((qx * d[0] + qy * d[1]) / ln, 0, 1)
        ox, oy = qx - t * d[0] * ln, qy - t * d[1] * ln
        dist = np.hypot(ox, oy)
        nx, ny = -d[1], d[0]
        if ny > 0:
            nx, ny = -nx, -ny
        sd = ox * nx + oy * ny
        upd = dist < best
        best[upd] = dist[upd]
        bt[upd] = acc[i] + t[upd] * ln
        bs[upd] = sd[upd]
    tw = max(total - extend, 1)
    tt = np.clip(bt / tw, 0, 1)
    width = w0 + (w1 - w0) * smoothstep(0.0, 1.0, tt) + bulge * np.sin(np.pi * np.clip(tt * 1.5, 0, 1))
    # Signed distance to the forearm silhouette (negative inside).
    sdf = blur_f(best - width, 3)
    # Smooth the along/across coordinates to avoid creases on tight bends.
    bt, bs, width = blur_f(bt, 6), blur_f(bs, 6), blur_f(width, 6)
    alpha = 1 - smoothstep(-0.8, 0.8, sdf)
    v = bs / width
    col = tex_sample(bt, v * 0.92, bt / tw)
    # Gentle shading toward the edges and along the underside.
    edge_sh = smoothstep(-14, 0, sdf)
    col = col * (1 - 0.12 * edge_sh[..., None])
    under = smoothstep(0.0, -0.9, v)
    col = col * (1 - 0.10 * under[..., None])
    lift_ = np.exp(-((v - 0.35) ** 2) / 0.08)
    col = col * (1 + 0.04 * lift_[..., None])
    # Reuse the original sleeve skin near the cuff and blend it into the new arm.
    orig = body[y0:y1, x0:x1, :3]
    ok = blur((skin_px[y0:y1, x0:x1] & (yy < 777)).astype(np.float32), 3)
    ok = smoothstep(0.6, 1.0, ok)
    near = 1 - smoothstep(0, 45, bt)
    wgt = (0.45 * ok * near)[..., None]
    col = col * (1 - wgt) + orig * wgt
    # Faint crease just above the wrist.
    crease = np.exp(-((bt - (tw - 22) - 6 * v) ** 2) / 6) * smoothstep(0.8, 0.1, np.abs(v + 0.1))
    col = col * (1 - 0.12 * crease[..., None])
    ink = smoothstep(-3.0, -1.3, sdf)
    col = col * (1 - ink[..., None]) + SKIN_INK * ink[..., None]
    out = np.zeros((N, N, 4), np.float32)
    out[y0:y1, x0:x1, :3] = col
    out[y0:y1, x0:x1, 3] = alpha * 255
    return out


def arm(side, wrist, angle, scale=1.0, back=24, fade=16, round_=0.0, **kw):
    """Build one arm. Returns (forearm, hand) as float RGBA arrays."""
    flip = side < 0
    sprite = hand_sprite(KB_GRIP, KB_WRIST, KB_DIR, back, fade, round_)
    hand = place(sprite, KB_WRIST, np.asarray(wrist, float), angle, scale, flip)
    d = xform_vec(KB_DIR, angle, flip)
    kw.setdefault("w1", 45 * scale)
    return forearm(side, wrist, d, **kw), hand


# ---------------------------------------------------------------- prop palette
EDGE = "#111114"
CH0, CH1, CH2, CH3 = "#1C1C1E", "#2A2A2F", "#3A3A41", "#4C4C55"
GOLD, GOLD_L, GOLD_D = "#D4AF37", "#E6C96A", "#9C7C22"


def arc(cx, cy, r, a0, a1):
    """SVG arc path; angles in degrees, 0 = right, clockwise."""
    p0 = (cx + r * math.cos(math.radians(a0)), cy + r * math.sin(math.radians(a0)))
    p1 = (cx + r * math.cos(math.radians(a1)), cy + r * math.sin(math.radians(a1)))
    large = 1 if (a1 - a0) % 360 > 180 else 0
    return f"M {p0[0]:.2f} {p0[1]:.2f} A {r:.2f} {r:.2f} 0 {large} 1 {p1[0]:.2f} {p1[1]:.2f}"


def ring(cx, cy, ro, ri):
    return (f"M {cx + ro} {cy} A {ro} {ro} 0 1 0 {cx - ro} {cy} A {ro} {ro} 0 1 0 {cx + ro} {cy} Z "
            f"M {cx + ri} {cy} A {ri} {ri} 0 1 1 {cx - ri} {cy} A {ri} {ri} 0 1 1 {cx + ri} {cy} Z")


def sector(cx, cy, ro, ri, a0, a1):
    def p(r, a):
        return f"{cx + r * math.cos(math.radians(a)):.2f} {cy + r * math.sin(math.radians(a)):.2f}"
    return f"M {p(ro, a0)} A {ro} {ro} 0 0 1 {p(ro, a1)} L {p(ri, a1)} A {ri} {ri} 0 0 0 {p(ri, a0)} Z"


def with_shadow(layer, dx=0, dy=8, r=8, opacity=0.35):
    """Put a soft contact shadow underneath a prop layer."""
    a = arr(layer)
    sh = np.roll(a[..., 3] / 255, (dy, dx), (0, 1))
    sh = blur(sh, r) * opacity
    out = np.zeros_like(a)
    out[..., :3] = (20, 10, 6)
    out[..., 3] = sh * 255
    return img(over(out, a))


# ---------------------------------------------------------------- steering wheel
WX, WY, WR = 512, 836, 126
WI = WR - 27

# Base on the desk, mostly hidden behind the wheel.
defs = lin("wb", [(0, CH2), (1, CH0)]) + lin("wc", [(0, CH3), (0.5, CH1), (1, CH0)], 0, 0, 1, 0)
s = path(f"M {WX - 70} 968 Q {WX - 76} 968 {WX - 72} 958 L {WX - 52} 926 Q {WX - 48} 920 {WX - 40} 920 "
         f"L {WX + 40} 920 Q {WX + 48} 920 {WX + 52} 926 L {WX + 72} 958 Q {WX + 76} 968 {WX + 70} 968 Z",
         "url(#wb)", EDGE, 3)
s += path(f"M {WX - 14} {WY} L {WX + 14} {WY} L {WX + 20} 928 L {WX - 20} 928 Z", "url(#wc)", EDGE, 3)
s += path(f"M {WX - 8} {WY + 50} L {WX - 10} 920", stroke="#5A5A64", w=2)
layers["wheel_base"] = with_shadow(svg(s, defs), 0, 5, 6, 0.4)

defs = (rad("rim", [(0.78, CH0), (0.86, CH2), (0.92, CH3), (1.0, CH0)], WX, WY, WR, user=True)
        + lin("spk", [(0, CH3), (1, CH1)], WX, WY - 40, WX, WY + 60, user=True)
        + rad("hub", [(0, CH3), (0.7, CH1), (1, CH0)], 0.5, 0.5, 0.5, 0.4, 0.35)
        + lin("gld", [(0, GOLD_L), (0.55, GOLD), (1, GOLD_D)], 0, 0, 1, 1))
s = ""
# Spokes: two side spokes and one lower spoke.
for ang in (8, 172, 90):
    t = math.radians(ang)
    ux, uy = math.cos(t), math.sin(t)
    nx, ny = -uy, ux

    def P(r, o):
        return (WX + ux * r + nx * o, WY + uy * r + ny * o)
    w_in, w_out = (20, 13) if ang != 90 else (15, 11)
    q = [P(20, -w_in), P(WI + 6, -w_out), P(WI + 6, w_out), P(20, w_in)]
    s += path("M " + " L ".join(f"{x:.1f} {y:.1f}" for x, y in q) + " Z", "url(#spk)", EDGE, 3)
    a_, b_ = P(46, 0), P(WI - 8, 0)
    s += path(f"M {a_[0]:.1f} {a_[1]:.1f} L {b_[0]:.1f} {b_[1]:.1f}", stroke=GOLD_D, w=2.2)
    if ang != 90:
        for r_, o_ in ((62, -7), (62, 7), (76, 0)):
            x_, y_ = P(r_, o_)
            s += circle(x_, y_, 3.2, CH0, EDGE, 1.2)
# Rim.
s += path(ring(WX, WY, WR, WI), "url(#rim)", EDGE, 3.2, 'fill-rule="evenodd"')
# Leather grips on both sides.
for a0 in (-38, 142):
    s += path(sector(WX, WY, WR - 3, WI + 3, a0, a0 + 76), CH1, EDGE, 1.8)
    s += path(arc(WX, WY, (WR + WI) / 2, a0 + 6, a0 + 70), stroke=GOLD_D, w=1.6, extra='stroke-dasharray="4 5"')
s += path(arc(WX, WY, WR - 7, 222, 262), stroke="#6A6A74", w=3.5, extra='opacity="0.8"')
s += path(arc(WX, WY, WR - 7, 278, 318), stroke="#6A6A74", w=3.5, extra='opacity="0.8"')
# Gold center marker.
s += path(sector(WX, WY, WR - 1.5, WI + 1.5, 265, 275), "url(#gld)", EDGE, 2)
# Hub.
s += circle(WX, WY, 44, "url(#hub)", EDGE, 3.2)
s += circle(WX, WY, 34, "none", GOLD_D, 2)
s += circle(WX, WY, 19, "url(#gld)", EDGE, 2.4)
s += path(f"M {WX} {WY - 10} L {WX + 9} {WY} L {WX} {WY + 10} L {WX - 9} {WY} Z", CH0)
s += circle(WX, WY, 3, GOLD_L)
for ang in (45, 135, 225, 315):
    t = math.radians(ang)
    s += circle(WX + 27 * math.cos(t), WY + 27 * math.sin(t), 2.6, CH0)
layers["wheel"] = svg(s, defs)


def arms_pair(wrist_r, angle, scale, left=None, right=None, **kw):
    """Build both arms; the left arm mirrors the right one around the canvas center."""
    fr, hr = arm(1, wrist_r, angle, scale, **{**kw, **(right or {})})
    fl, hl = arm(-1, (N - wrist_r[0], wrist_r[1]), -angle, scale, **{**kw, **(left or {})})
    return over(fl, fr), over(hl, hr)


# Drive pose: hands grip the sides of the rim. The forearms end under the hands
# and each hand keeps a short rounded wrist stub so turning stays connected.
DRIVE_WRIST = (WX + 152, WY + 10)
fa_, hd_ = arms_pair(DRIVE_WRIST, -8, 0.78, extend=34, back=32, fade=8, round_=18,
                     right={"exit_": 60}, left={"exit_": 40})
layers["drive_arms"] = img(fa_)
layers["drive_hands"] = img(hd_)


for name, im_ in layers.items():
    if ONLY is None or name in ONLY:
        save(name, im_, QUANT.get(name))

if __name__ == "__main__" and ONLY is None:
    prev = ROOT / "art_src"
    prev.mkdir(exist_ok=True)

    def scene(names, path_=None, rot=0):
        c = Image.new("RGBA", (N, N), (60, 90, 80, 255))
        for n in names:
            layer = load(n)
            if rot and n in ("wheel", "drive_hands"):
                layer = layer.rotate(rot, Image.BICUBIC, center=(WX, WY))
            c.alpha_composite(layer)
        if path_:
            c.convert("RGB").save(prev / path_)
        return c

    drive = ["body", "wrist_cover", "eyes_focus", "mouth_yawn", "sweat", "desk_clean", "drive_arms",
             "wheel_base", "wheel", "drive_hands"]
    scene(drive, "x_drive.png")
    sheet = Image.new("RGB", (1200, 272))
    for i, r_ in enumerate((-25, 0, 25)):
        crop = scene(drive, rot=r_).crop((262, 660, 762, 1000)).resize((400, 272), Image.LANCZOS)
        sheet.paste(crop.convert("RGB"), (i * 400, 0))
    sheet.save(prev / "x_drive_rot.png")
