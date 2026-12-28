"""Build documentation showcase images from boop preview PNGs.

Usage: python scripts/build_showcase.py <preview_dir> [--out <output_dir>]

Writes characters.png, showcase.png, and ui_<tab>.png to docs/images/ by default.

Generate the previews first with the app's ignored tests:
    BOOP_PREVIEW=<preview_dir> cargo test --release dump_previews -- --ignored
    BOOP_PREVIEW=<preview_dir> cargo test --release dump_ui_previews -- --ignored
"""
import argparse
import io
import math
import random
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont, ImageStat

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs" / "images"

BG = (0x1C, 0x1C, 0x1E)
GOLD = (0xD4, 0xAF, 0x37)
CARD = (38, 37, 39)
CARD_GLOW = (78, 58, 40)
WOOD = (139, 94, 60)
WOOD_DARK = (84, 54, 34)
WOOD_LIGHT = (170, 120, 78)

CHARACTERS = ["fj", "marcus", "kenji", "lukas", "arjun", "amara", "mei", "sofia", "sari"]
NAMES = {"fj": "FJ_Dev"}
REACTIONS = [("react_focus", "Intense Focus"), ("react_yawn", "Idle Yawn"), ("react_look", "Looking Aside")]
SKINS = [("skin_ocean", "Ocean"), ("skin_crimson", "Crimson"), ("skin_violet", "Violet")]
BACKGROUNDS = [("bg_aurora", "Aurora"), ("bg_embers", "Embers"), ("bg_grid", "Retro Grid")]
# (heading, previews, cast a drop shadow)
SHOWCASE = [
    ("Reactions & Idle", REACTIONS, True),
    ("Outfit Skins", SKINS, True),
    ("Animated Backgrounds", BACKGROUNDS, False),
]
UI_TABS = ["dashboard", "character", "input", "audio", "overlay", "performance"]

LANCZOS = Image.Resampling.LANCZOS

# Quantization is kept only when the result stays close to the original.
MIN_PSNR = 36.0
MAX_LOCAL_ERROR = 18.0


def font(size, bold=True):
    names = (["segoeuib.ttf", "arialbd.ttf", "DejaVuSans-Bold.ttf"] if bold
             else ["segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"])
    for name in names:
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            continue
    try:
        return ImageFont.load_default(size)
    except TypeError:
        return ImageFont.load_default()


def load(preview_dir, name):
    with Image.open(preview_dir / f"{name}.png") as img:
        return img.convert("RGBA")


def encode(img):
    buf = io.BytesIO()
    img.save(buf, "PNG", optimize=True)
    return buf.getvalue()


def looks_fine(original, quantized, min_psnr=MIN_PSNR):
    diff = ImageChops.difference(original, quantized.convert("RGB"))
    mse = sum(v ** 2 for v in ImageStat.Stat(diff).rms) / 3
    if mse and 10 * math.log10(255 ** 2 / mse) < min_psnr:
        return False
    # Catch small regions, such as an accent color, that lost their hue.
    small = diff.resize((max(1, diff.width // 16), max(1, diff.height // 16)), Image.Resampling.BOX)
    return max(hi for _, hi in small.getextrema()) <= MAX_LOCAL_ERROR


def save(img, out, name):
    """Write an optimized PNG, quantizing it when that looks fine and saves space."""
    if img.mode == "RGBA" and img.getchannel("A").getextrema()[0] < 255:
        data = encode(img)
    else:
        rgb = img.convert("RGB")
        data = encode(rgb)
        if rgb.getcolors(256) is not None:
            exact = encode(rgb.quantize(256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE))
            data = min(data, exact, key=len)
        else:
            methods = (Image.Quantize.MEDIANCUT, Image.Quantize.MAXCOVERAGE, Image.Quantize.FASTOCTREE)
            palettes = [rgb.quantize(256, method=method) for method in methods]
            # Prefer the smaller undithered result when it is very close to the original.
            candidates = [(q, MIN_PSNR + 3) for q in palettes]
            candidates += [(rgb.quantize(palette=q, dither=Image.Dither.FLOYDSTEINBERG), MIN_PSNR)
                           for q in palettes]
            for q, min_psnr in candidates:
                if looks_fine(rgb, q, min_psnr):
                    data = min(data, encode(q), key=len)
                    break
    path = out / f"{name}.png"
    path.write_bytes(data)
    print(f"wrote {path} ({len(data) / 1024:.0f} KB)")


def wood(size, seed=0):
    """A plank of wood with subtle horizontal grain."""
    w, h = size
    img = Image.new("RGB", size, WOOD)
    d = ImageDraw.Draw(img)
    rng = random.Random(seed)
    for _ in range(max(3, h // 3)):
        y = rng.uniform(0, h)
        amp = rng.uniform(0.3, 1.5)
        phase = rng.uniform(0, math.tau)
        tone = rng.choice([(124, 82, 52), (150, 103, 66), (130, 87, 55)])
        pts = [(x, y + amp * math.sin(x / 40 + phase)) for x in range(0, w + 8, 8)]
        d.line(pts, fill=tone, width=1)
    d.line([(0, 0), (w, 0)], fill=WOOD_LIGHT, width=2)
    d.line([(0, h - 1), (w, h - 1)], fill=WOOD_DARK, width=2)
    return img.convert("RGBA")


def rounded_mask(size, radius):
    # Supersample for smooth corners.
    w, h = size
    mask = Image.new("L", (w * 3, h * 3), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, w * 3 - 1, h * 3 - 1], radius=radius * 3, fill=255)
    return mask.resize(size, LANCZOS)


def paste_rounded(canvas, img, pos, radius):
    canvas.paste(img, pos, rounded_mask(img.size, radius))


def card_fill(size):
    w, h = size
    glow = Image.radial_gradient("L").resize(size, LANCZOS).point(lambda v: int(max(0, 255 - v * 1.6) * 0.8))
    base = Image.new("RGBA", size, CARD + (255,))
    base.paste(Image.new("RGBA", size, CARD_GLOW + (255,)), (0, 0), glow)
    return base


def fit(img, box):
    scale = min(box / img.width, box / img.height)
    size = (max(1, round(img.width * scale)), max(1, round(img.height * scale)))
    return img if size == img.size else img.resize(size, LANCZOS)


def draw_label(canvas, center, text, size=22, max_width=None):
    d = ImageDraw.Draw(canvas)
    f = font(size)
    while max_width and size > 12 and d.textlength(text, font=f) > max_width:
        size -= 1
        f = font(size)
    x, y = center
    d.text((x, y + 2), text, font=f, fill=(40, 26, 16), anchor="mm")
    d.text((x, y), text, font=f, fill=GOLD, anchor="mm")


def card_size(tile):
    return tile + 24, tile + 24 + 52


def draw_card(canvas, pos, preview, label, tile, seed, shadow=True):
    x, y = pos
    w, h = card_size(tile)
    paste_rounded(canvas, wood((w, h), seed), (x, y), 16)
    inner = (w - 6, h - 6)
    paste_rounded(canvas, card_fill(inner), (x + 3, y + 3), 13)

    img = fit(preview, tile)
    ix, iy = x + (w - img.width) // 2, y + 12 + (tile - img.height) // 2
    if shadow:
        s = Image.new("RGBA", img.size, (0, 0, 0, 0))
        s.putalpha(img.getchannel("A").point(lambda a: int(a * 0.4)))
        canvas.alpha_composite(s.filter(ImageFilter.GaussianBlur(8)), (ix + 4, iy + 6))
    canvas.alpha_composite(img, (ix, iy))

    pw, ph = w - 36, 40
    px, py = x + 18, y + h - ph - 12
    plaque = wood((pw, ph), seed + 100)
    dark = Image.new("RGBA", plaque.size, (46, 30, 20, 255))
    plaque = Image.blend(plaque, dark, 0.7)
    paste_rounded(canvas, Image.new("RGBA", (pw + 2, ph + 2), WOOD + (255,)), (px - 1, py - 1), 11)
    paste_rounded(canvas, plaque, (px, py), 10)
    draw_label(canvas, (x + w // 2, py + ph // 2), label, max_width=pw - 20)


def new_canvas(w, h):
    canvas = Image.new("RGBA", (w, h), BG + (255,))
    canvas.alpha_composite(wood((w, 10), 1), (0, 0))
    canvas.alpha_composite(wood((w, 10), 2), (0, h - 10))
    d = ImageDraw.Draw(canvas)
    d.line([(0, 10), (w, 10)], fill=GOLD, width=2)
    d.line([(0, h - 12), (w, h - 12)], fill=GOLD, width=2)
    return canvas


def heading(canvas, y, text, margin):
    d = ImageDraw.Draw(canvas)
    f = font(24)
    d.text((margin, y), text, font=f, fill=GOLD, anchor="lm")
    start = margin + int(d.textlength(text, font=f)) + 16
    length = canvas.width - margin - start
    if length > 0:
        canvas.alpha_composite(wood((length, 4), 3), (start, y - 2))


def character_name(cid):
    return NAMES.get(cid, cid.replace("_", " ").replace("-", " ").title())


def build_characters(preview_dir, out, ids):
    tile, gap, margin = 300, 20, 32
    cw, ch = card_size(tile)
    cols = 3
    rows = math.ceil(len(ids) / cols)
    top = 84
    w = margin * 2 + cols * cw + (cols - 1) * gap
    h = top + rows * ch + (rows - 1) * gap + margin + 8
    canvas = new_canvas(w, h)
    heading(canvas, 50, "Characters", margin)
    for i, cid in enumerate(ids):
        r, c = divmod(i, cols)
        in_row = min(cols, len(ids) - r * cols)
        offset = (cols - in_row) * (cw + gap) // 2
        pos = (margin + offset + c * (cw + gap), top + r * (ch + gap))
        draw_card(canvas, pos, load(preview_dir, f"char_{cid}"), character_name(cid), tile, i)
    save(canvas, out, "characters")


def build_showcase(preview_dir, out):
    tile, gap, margin = 300, 20, 32
    cw, ch = card_size(tile)
    w = margin * 2 + 3 * cw + 2 * gap
    section = 44 + ch + 28
    h = 28 + len(SHOWCASE) * section + 16
    canvas = new_canvas(w, h)
    y = 28
    for s, (title, items, shadow) in enumerate(SHOWCASE):
        heading(canvas, y + 16, title, margin)
        for i, (name, label) in enumerate(items):
            pos = (margin + i * (cw + gap), y + 44)
            draw_card(canvas, pos, load(preview_dir, name), label, tile, 10 + s * 10 + i, shadow)
        y += section
    save(canvas, out, "showcase")


def build_ui(preview_dir, out):
    for tab in UI_TABS:
        name = f"ui_{tab}"
        save(load(preview_dir, name), out, name)


def required_previews():
    return ([f"char_{c}" for c in CHARACTERS]
            + [n for _, items, _ in SHOWCASE for n, _ in items]
            + [f"ui_{t}" for t in UI_TABS])


def main():
    parser = argparse.ArgumentParser(description="Build showcase images in docs/images/ from preview PNGs.")
    parser.add_argument("preview_dir", type=Path, help="directory containing the preview PNGs")
    parser.add_argument("--out", type=Path, default=OUT, help="output directory (default: docs/images)")
    args = parser.parse_args()
    preview_dir, out = args.preview_dir, args.out
    if not preview_dir.is_dir():
        parser.error(f"preview directory not found: {preview_dir}")

    found = sorted(p.stem[len("char_"):] for p in preview_dir.glob("char_*.png"))
    # Custom packs found on the machine that rendered the previews are left out.
    ids = CHARACTERS + [c for c in found if c not in CHARACTERS and not c.startswith("user_")]
    missing = [f"{n}.png" for n in required_previews() if not (preview_dir / f"{n}.png").is_file()]
    if missing:
        print(f"error: missing previews in {preview_dir}: {', '.join(missing)}", file=sys.stderr)
        return 1

    out.mkdir(parents=True, exist_ok=True)
    build_characters(preview_dir, out, ids)
    build_showcase(preview_dir, out)
    build_ui(preview_dir, out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
