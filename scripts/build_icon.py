"""Build the boop application icon (icon.png and icon.ico).

Usage:
    python scripts/build_icon.py [output_dir]

The output directory defaults to <repo>/assets.
"""

import argparse
import io
import struct
from pathlib import Path

import numpy as np
import resvg_py
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parents[1]

# Brand palette.
CHARCOAL = "#1C1C1E"
OFF_WHITE = "#EEE8DC"
WOOD = "#8B5E3C"
WOOD_DARK = "#5A3D28"
WOOD_LIGHT = "#A8764E"
GOLD = "#D4AF37"
GOLD_LIGHT = "#E6C96A"
GOLD_DEEP = "#8A6A1E"
GOLD_SHINE = "#FBF0C4"

ICO_SIZES = (16, 24, 32, 48, 64, 128, 256)
PNG_SIZE = 512

# Character landmarks in the 1024x1024 source layers.
FACE_X = 507
HEAD_TOP = 20
EYE_Y = 233
EYE_DX = 62

# Design space is 512 units; rendering happens at a higher resolution.
DESIGN = 512


def rgb(hex_color):
    h = hex_color.lstrip("#")
    return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], np.float32) / 255.0


def mix(a, b, t):
    return a + (b - a) * t


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def to_image(arr):
    return Image.fromarray(np.clip(arr * 255.0 + 0.5, 0, 255).astype(np.uint8))


def to_array(img):
    return np.asarray(img.convert("RGBA"), np.float32) / 255.0


def render_svg(body, size, defs=""):
    doc = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" '
        f'viewBox="0 0 {DESIGN} {DESIGN}"><defs>{defs}</defs>{body}</svg>'
    )
    data = resvg_py.svg_to_bytes(svg_string=doc, skip_system_fonts=True)
    return to_array(Image.open(io.BytesIO(data)))


def over(dst, src, opacity=1.0):
    """Composite straight-alpha src onto an opaque RGB dst in place."""
    a = src[..., 3:4] * opacity
    dst *= 1.0 - a
    dst += src[..., :3] * a
    return dst


def tint(dst, color, amount):
    a = amount[..., None]
    dst *= 1.0 - a
    dst += color * a
    return dst


def blur(mask, radius):
    img = Image.fromarray(np.clip(mask * 255.0 + 0.5, 0, 255).astype(np.uint8), "L")
    img = img.filter(ImageFilter.GaussianBlur(radius))
    return np.asarray(img, np.float32) / 255.0


def shift(mask, dx, dy):
    out = np.zeros_like(mask)
    h, w = mask.shape
    dx, dy = int(round(dx)), int(round(dy))
    xs0, xs1 = max(0, -dx), min(w, w - dx)
    ys0, ys1 = max(0, -dy), min(h, h - dy)
    out[ys0 + dy:ys1 + dy, xs0 + dx:xs1 + dx] = mask[ys0:ys1, xs0:xs1]
    return out


def squircle(inset, radius):
    """Rounded square path with softened, continuous-looking corners."""
    a, b = inset, DESIGN - inset
    r = radius
    k = r * 0.36
    return (
        f"M{a + r:.2f},{a:.2f} H{b - r:.2f} "
        f"C{b - k:.2f},{a:.2f} {b:.2f},{a + k:.2f} {b:.2f},{a + r:.2f} "
        f"V{b - r:.2f} "
        f"C{b:.2f},{b - k:.2f} {b - k:.2f},{b:.2f} {b - r:.2f},{b:.2f} "
        f"H{a + r:.2f} "
        f"C{a + k:.2f},{b:.2f} {a:.2f},{b - k:.2f} {a:.2f},{b - r:.2f} "
        f"V{a + r:.2f} "
        f"C{a:.2f},{a + k:.2f} {a + k:.2f},{a:.2f} {a + r:.2f},{a:.2f} Z"
    )


def load_character():
    folder = ROOT / "assets" / "characters" / "fj"
    img = Image.open(folder / "body.png").convert("RGBA")
    for name in ("eyes_open", "mouth_0"):
        img.alpha_composite(Image.open(folder / f"{name}.png").convert("RGBA"))
    return img


class Style:
    """Per-size tuning so small icons stay legible."""

    def __init__(self, target):
        self.target = target
        if target <= 16:
            self.level = 0
        elif target <= 32:
            self.level = 1
        elif target <= 64:
            self.level = 2
        else:
            self.level = 3

        # Margin and rim are in design units; keep the rim at least ~1 px.
        px = DESIGN / target
        self.margin = (0.0, 0.0, px * 0.5, 12.0)[self.level]
        self.rim = (px * 1.1, px * 1.5, px * 2.2, 16.0)[self.level]
        self.radius = (110.0, 112.0, 116.0, 118.0)[self.level]
        # Character scale (design units per source pixel) and cap top position.
        self.scale = (1.3, 1.22, 1.1, 1.04)[self.level]
        self.top = (30.0, 36.0, 46.0, 54.0)[self.level]
        self.detail = self.level >= 3
        if self.level == 0:
            # Snap the eyes onto pixel centres for the 16 px frame.
            self.scale = 2.5 * px / EYE_DX
            eye_y = 9.5 * px
            self.top = eye_y - (EYE_Y - HEAD_TOP) * self.scale


def backdrop(st, n, xx, yy):
    """Warm charcoal-to-wood backdrop with a soft glow behind the head."""
    charcoal, wood, dark, light = map(rgb, (CHARCOAL, WOOD, WOOD_DARK, WOOD_LIGHT))

    # Base gradient from charcoal at the top into warm wood below.
    t = smoothstep(0.0, 1.0, (yy * 0.8 + xx * 0.2) / DESIGN)
    base = mix(charcoal, dark, smoothstep(0.1, 0.6, t)[..., None])
    base = mix(base, wood, (smoothstep(0.45, 1.0, t) * 0.85)[..., None])

    # Halo behind the head lifts the black cap off the background.
    cx, cy = 256.0, st.top + 140 * st.scale
    d = np.hypot(xx - cx, (yy - cy) * 0.95)
    halo = np.exp(-(d / 165.0) ** 2)
    strength = (1.0, 0.95, 0.9, 0.88)[st.level]
    base = mix(base, light, (halo * strength)[..., None])
    core = np.exp(-(d / 120.0) ** 2)
    base = mix(base, rgb(GOLD_LIGHT), (core * (0.38 if st.level < 2 else 0.3))[..., None])

    if st.level >= 2:
        # Faint light rays fanning out from behind the head.
        ang = np.arctan2(yy - cy, xx - cx)
        rays = (np.sin(ang * 14.0) * 0.5 + 0.5) ** 3
        fall = smoothstep(90, 200, d) * (1.0 - smoothstep(220, 360, d))
        base = base + rgb(GOLD_LIGHT) * (rays * fall * 0.05)[..., None]

    # Corner vignette.
    v = np.hypot(xx - 256, yy - 260) / 360.0
    base = mix(base, charcoal, (smoothstep(0.55, 1.05, v) * 0.6)[..., None])

    if st.level >= 2:
        # Faint wood grain.
        rng = np.random.default_rng(7)
        phase = rng.uniform(0, 6.28, 3)
        warp = (np.sin(xx / 70 + phase[0]) * 9 + np.sin(xx / 23 + phase[1]) * 2.5)
        grain = np.sin((yy + warp) / 5.5 + phase[2]) * 0.5 + np.sin((yy + warp * 1.7) / 13.0) * 0.5
        base = base * (1.0 + 0.025 * grain[..., None])

    return np.clip(base, 0, 1).astype(np.float32)


def place_character(char, st, n):
    s = st.scale * n / DESIGN
    # Affine transform mapping output pixels back to source pixels.
    ox = n / 2 - FACE_X * s
    oy = st.top * n / DESIGN - HEAD_TOP * s
    inv = (1 / s, 0, -ox / s, 0, 1 / s, -oy / s)
    placed = char.convert("RGBa").transform((n, n), Image.AFFINE, inv, Image.BICUBIC).convert("RGBA")
    arr = to_array(placed)

    c = arr[..., :3]
    # Gentle grade: a touch more contrast and saturation.
    lum = (c * np.array([0.299, 0.587, 0.114], np.float32)).sum(-1, keepdims=True)
    sat = (1.12, 1.1, 1.08, 1.06)[st.level]
    con = (1.18, 1.14, 1.08, 1.05)[st.level]
    c = lum + (c - lum) * sat
    c = (c - 0.5) * con + 0.5
    arr[..., :3] = np.clip(c, 0, 1)
    return arr


def sparkle(cx, cy, r, fill):
    w = r * 0.18
    return (
        f'<path fill="{fill}" d="M{cx},{cy - r} '
        f'Q{cx + w},{cy - w} {cx + r},{cy} '
        f'Q{cx + w},{cy + w} {cx},{cy + r} '
        f'Q{cx - w},{cy + w} {cx - r},{cy} '
        f'Q{cx - w},{cy - w} {cx},{cy - r} Z"/>'
    )


def render(char, target):
    st = Style(target)
    n = 1024 if target >= 128 else max(256, target * 8)
    k = n / DESIGN
    yy, xx = np.mgrid[0:n, 0:n].astype(np.float32)
    xx = (xx + 0.5) / k
    yy = (yy + 0.5) / k

    m, rim, rad = st.margin, st.rim, st.radius
    outer = squircle(m, rad)
    inner = squircle(m + rim, rad - rim)

    canvas = backdrop(st, n, xx, yy)

    if st.level >= 2:
        # Faint gold ring behind the head.
        cy = st.top + 175 * st.scale
        rr = 196 * st.scale
        ring = render_svg(
            f'<circle cx="256" cy="{cy}" r="{rr}" fill="none" stroke="url(#ring)" stroke-width="2"/>',
            n,
            f'<linearGradient id="ring" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset="0" stop-color="{GOLD_LIGHT}" stop-opacity="0.6"/>'
            f'<stop offset="0.55" stop-color="{GOLD}" stop-opacity="0.15"/>'
            f'<stop offset="1" stop-color="{GOLD}" stop-opacity="0"/></linearGradient>',
        )
        over(canvas, ring)

    figure = place_character(char, st, n)
    fa = figure[..., 3]

    # Drop shadow and a warm rim light around the silhouette.
    shadow = blur(shift(fa, 6 * k, 10 * k), 12 * k)
    tint(canvas, rgb("#120C08"), shadow * 0.55)
    glow = blur(fa, 7 * k)
    tint(canvas, rgb(GOLD_LIGHT), np.clip(glow - fa * 0.5, 0, 1) * (0.35 if st.level else 0.45))

    # Subtle key light across the figure.
    light = np.clip(1.08 - (xx + yy) / (DESIGN * 2) * 0.2, 0.9, 1.1)
    figure[..., :3] = np.clip(figure[..., :3] * light[..., None], 0, 1)
    over(canvas, figure)

    # Soft inner edge lighting on the figure from the upper left.
    edge = np.clip(fa - blur(shift(fa, 3 * k, 4 * k), 2 * k), 0, 1)
    tint(canvas, rgb(GOLD_SHINE), edge * 0.18)

    # Lower vignette so the hoodie settles into the frame.
    low = smoothstep(420, 500, yy)
    tint(canvas, rgb(WOOD_DARK), low * 0.28)

    # Inner shadow cast by the rim.
    inner_mask = render_svg(f'<path d="{inner}" fill="#fff"/>', n)[..., 3]
    inset_shadow = 1.0 - blur(inner_mask, 10 * k)
    tint(canvas, rgb("#0E0A08"), np.clip(inset_shadow * 1.4, 0, 1) * 0.6)

    if st.level >= 2:
        # Soft glossy highlight along the top edge.
        sheen = render_svg(
            '<rect width="512" height="512" fill="url(#sheen)"/>',
            n,
            f'<radialGradient id="sheen" cx="0.3" cy="0" r="0.75">'
            f'<stop offset="0" stop-color="{OFF_WHITE}" stop-opacity="0.16"/>'
            f'<stop offset="1" stop-color="{OFF_WHITE}" stop-opacity="0"/></radialGradient>',
        )
        over(canvas, sheen)

        # Small gold accent.
        ax, ay = 428.0, 88.0
        accent_defs = (
            f'<linearGradient id="acc" x1="0" y1="0" x2="1" y2="1">'
            f'<stop offset="0" stop-color="{GOLD_SHINE}"/>'
            f'<stop offset="0.5" stop-color="{GOLD_LIGHT}"/>'
            f'<stop offset="1" stop-color="{GOLD}"/></linearGradient>'
            f'<radialGradient id="accglow">'
            f'<stop offset="0" stop-color="{GOLD_LIGHT}" stop-opacity="0.45"/>'
            f'<stop offset="1" stop-color="{GOLD}" stop-opacity="0"/></radialGradient>'
        )
        accent = (
            f'<circle cx="{ax}" cy="{ay}" r="44" fill="url(#accglow)"/>'
            + sparkle(ax + 1.5, ay + 2.5, 25, "#00000066")
            + sparkle(ax, ay, 25, "url(#acc)")
        )
        if st.detail:
            # Faceted shading on the main glint.
            accent += (
                f'<path fill="{GOLD_DEEP}" opacity="0.45" d="M{ax},{ay} L{ax + 25},{ay} '
                f'Q{ax + 4.5},{ay + 4.5} {ax},{ay + 25} Z"/>'
                f'<path fill="#FFFFFF" opacity="0.55" d="M{ax},{ay} L{ax},{ay - 25} '
                f'Q{ax - 4.5},{ay - 4.5} {ax - 25},{ay} Z"/>'
            )
            accent += sparkle(ax + 20, ay + 40, 9, "url(#acc)")
            accent += f'<circle cx="{ax - 32}" cy="{ay - 22}" r="2.6" fill="{GOLD_LIGHT}"/>'
        over(canvas, render_svg(accent, n, accent_defs))

    # Gold rim.
    rim_defs = (
        f'<linearGradient id="gold" gradientUnits="userSpaceOnUse" x1="40" y1="20" x2="472" y2="492">'
        f'<stop offset="0" stop-color="{GOLD_SHINE}"/>'
        f'<stop offset="0.14" stop-color="{GOLD_LIGHT}"/>'
        f'<stop offset="0.32" stop-color="{GOLD}"/>'
        f'<stop offset="0.48" stop-color="{GOLD_DEEP}"/>'
        f'<stop offset="0.64" stop-color="{GOLD}"/>'
        f'<stop offset="0.78" stop-color="{GOLD_LIGHT}"/>'
        f'<stop offset="1" stop-color="{GOLD_DEEP}"/></linearGradient>'
        f'<linearGradient id="bevel" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="0.75"/>'
        f'<stop offset="0.5" stop-color="#FFFFFF" stop-opacity="0.1"/>'
        f'<stop offset="1" stop-color="#000000" stop-opacity="0.45"/></linearGradient>'
    )
    # Extend the rim fill past the badge edge so downsampling stays clean.
    rim_path = f"M0,0 H{DESIGN} V{DESIGN} H0 Z {inner}"
    if st.level == 0:
        rim_body = f'<path d="{rim_path}" fill-rule="evenodd" fill="{GOLD}"/>'
        over(canvas, render_svg(rim_body, n))
    elif st.level == 1:
        simple = (
            f'<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="{DESIGN}">'
            f'<stop offset="0" stop-color="{GOLD_LIGHT}"/><stop offset="1" stop-color="{GOLD}"/></linearGradient>'
        )
        over(canvas, render_svg(f'<path d="{rim_path}" fill-rule="evenodd" fill="url(#g)"/>', n, simple))
    else:
        rim_layer = render_svg(f'<path d="{rim_path}" fill-rule="evenodd" fill="url(#gold)"/>', n, rim_defs)
        if st.level >= 2:
            # Rounded metallic profile across the rim width.
            prof = np.clip((blur(inner_mask, rim * 0.5 * k) - 0.05) / 0.45, 0, 1)
            ridge = np.exp(-((prof - 0.45) / 0.22) ** 2)
            shade = 0.82 + 0.3 * ridge
            rim_layer[..., :3] = np.clip(rim_layer[..., :3] * shade[..., None], 0, 1)
        over(canvas, rim_layer)
        if st.level >= 2:
            trim = (
                f'<path d="{squircle(m + 1.0, rad - 1.0)}" fill="none" stroke="url(#bevel)" stroke-width="2"/>'
                f'<path d="{squircle(m + rim - 0.8, rad - rim + 0.8)}" fill="none" stroke="{GOLD_DEEP}" '
                f'stroke-width="1.8" opacity="0.9"/>'
                f'<path d="{squircle(m + rim + 1.4, rad - rim - 1.4)}" fill="none" stroke="{CHARCOAL}" '
                f'stroke-width="3" opacity="0.9"/>'
            )
            if st.detail:
                trim += (
                    f'<path d="{squircle(m + rim + 3.6, rad - rim - 3.6)}" fill="none" stroke="{GOLD_LIGHT}" '
                    f'stroke-width="1" opacity="0.35"/>'
                )
            over(canvas, render_svg(trim, n, rim_defs))

    outer_mask = render_svg(f'<path d="{outer}" fill="#fff"/>', n)[..., 3]

    # The canvas is filled edge to edge, so colour and alpha can be
    # downsampled independently without fringing.
    colour = to_image(canvas).resize((target, target), Image.LANCZOS)
    if target <= 64:
        colour = colour.filter(
            ImageFilter.UnsharpMask(radius=0.8, percent=90 if target <= 32 else 60, threshold=1)
        )
    alpha = Image.fromarray(outer_mask, "F").resize((target, target), Image.BOX)
    a = np.clip(np.asarray(alpha) * 255.0 + 0.5, 0, 255).astype(np.uint8)
    px = np.dstack([np.asarray(colour), a])
    px[a == 0] = 0
    return Image.fromarray(px, "RGBA")


def dib_entry(img):
    """32-bit bottom-up BMP icon entry with an AND mask."""
    w, h = img.size
    px = np.asarray(img, np.uint8)
    bgra = px[::-1, :, [2, 1, 0, 3]].tobytes()
    stride = ((w + 31) // 32) * 4
    mask = np.zeros((h, stride), np.uint8)
    bits = np.packbits(px[::-1, :, 3] == 0, axis=1)
    mask[:, :bits.shape[1]] = bits
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, len(bgra) + mask.nbytes, 0, 0, 0, 0)
    return header + bgra + mask.tobytes()


def png_entry(img):
    buf = io.BytesIO()
    img.save(buf, "PNG", optimize=True)
    return buf.getvalue()


def write_ico(path, frames):
    # PNG entries keep the executable small; build.rs reuses the 64 px frame.
    entries = [png_entry(f) if f.width >= 64 else dib_entry(f) for f in frames]
    offset = 6 + 16 * len(frames)
    directory = b""
    for f, data in zip(frames, entries):
        dim = f.width if f.width < 256 else 0
        directory += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    path.write_bytes(struct.pack("<HHH", 0, 1, len(frames)) + directory + b"".join(entries))


def main(argv=None):
    parser = argparse.ArgumentParser(description="Build the boop app icon.")
    parser.add_argument("output_dir", nargs="?", type=Path, help="output directory (default: assets/)")
    args = parser.parse_args(argv)
    out = args.output_dir or ROOT / "assets"
    out.mkdir(parents=True, exist_ok=True)

    char = load_character()
    render(char, PNG_SIZE).save(out / "icon.png", optimize=True)
    write_ico(out / "icon.ico", [render(char, s) for s in ICO_SIZES])
    print(f"wrote {out / 'icon.png'} and {out / 'icon.ico'}")


if __name__ == "__main__":
    main()
