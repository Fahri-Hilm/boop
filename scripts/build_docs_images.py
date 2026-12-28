"""Render the README, storyboard and concept design images from the character layers."""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[1]
LAYERS = ROOT / "assets" / "characters" / "fj"
OUT = ROOT / "docs" / "images"
OUT.mkdir(parents=True, exist_ok=True)

BG = (28, 28, 30)
PANEL = (37, 37, 40)
CARD = (44, 44, 48)
TEXT = (238, 232, 220)
MUTED = (168, 160, 148)
WOOD = (139, 94, 60)
GOLD = (212, 175, 55)


def font(size, weight=""):
    for name in (f"segoeui{weight}.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            continue
    return ImageFont.load_default()


L = {p.stem: Image.open(p).convert("RGBA") for p in LAYERS.glob("*.png")}


def shifted(img, off):
    c = Image.new("RGBA", img.size, (0, 0, 0, 0))
    c.paste(img, off)
    return c


def compose(eyes="eyes_open", mouth=0, press=False, off=(0, 0), sleep=False):
    c = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    parts = ["sleep"] if sleep else ["body", eyes, f"mouth_{mouth}"]
    for k in parts + ["desk", "keyboard"]:
        c.alpha_composite(L[k])
    c.alpha_composite(shifted(L["mouse"], off))
    c.alpha_composite(L["hand_keyboard_press" if press else "hand_keyboard"])
    for f, down in (("finger_a", "finger_a_press"), ("finger_ws", "finger_s_press"), ("finger_d", "finger_d_press")):
        c.alpha_composite(L[down if press else f])
    c.alpha_composite(L["finger_space"])
    c.alpha_composite(L["finger_shift_press" if press else "finger_shift"])
    c.alpha_composite(shifted(L["hand_mouse"], off))
    for f in ("finger_left", "finger_right"):
        c.alpha_composite(shifted(L[f], off))
    return c


def backdrop(w, h, glow=(0.5, 0.45)):
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    d = np.sqrt(((x / w - glow[0]) * 1.3) ** 2 + (y / h - glow[1]) ** 2)
    g = np.clip(1 - d * 1.6, 0, 1)[..., None] ** 2
    base = np.array(BG, np.float32)
    warm = np.array([92, 66, 40], np.float32)
    img = base * (1 - g) + warm * g
    return Image.fromarray(img.astype(np.uint8)).convert("RGBA")


def paste_char(canvas, ch, size, pos):
    s = ch.resize((size, size), Image.LANCZOS)
    shadow = Image.new("RGBA", s.size, (0, 0, 0, 0))
    shadow.putalpha(s.getchannel("A").point(lambda a: a * 0.45))
    shadow = shadow.filter(ImageFilter.GaussianBlur(14))
    canvas.alpha_composite(shadow, (pos[0] + 8, pos[1] + 12))
    canvas.alpha_composite(s, pos)


def pill(d, xy, text, f, fill=CARD, fg=TEXT, outline=WOOD):
    x, y = xy
    w = d.textlength(text, font=f)
    d.rounded_rectangle([x, y, x + w + 36, y + 44], radius=22, fill=fill, outline=outline, width=2)
    d.text((x + 18, y + 22), text, font=f, fill=fg, anchor="lm")
    return x + w + 48


# Banner
W, H = 1600, 640
grid = Image.new("RGBA", (W, H), (0, 0, 0, 0))
gd = ImageDraw.Draw(grid)
for i in range(0, W, 40):
    gd.line([(i, 0), (i, H)], fill=(255, 255, 255, 10))
for j in range(0, H, 40):
    gd.line([(0, j), (W, j)], fill=(255, 255, 255, 10))
b = backdrop(W, H, (0.74, 0.5))
b.alpha_composite(grid)
d = ImageDraw.Draw(b)
paste_char(b, compose(), 600, (880, 24))
d.text((90, 120), "DESKTOP CHARACTER OVERLAY", font=font(24, "b"), fill=GOLD)
d.text((82, 140), "boop", font=font(190, "b"), fill=TEXT)
d.text((92, 380), "by FJ_Dev", font=font(40, "b"), fill=GOLD)
d.text((92, 440), "Types, moves the mouse, and talks along with you.", font=font(24), fill=MUTED)
x = 92
for t in ("Keyboard", "Mouse", "Microphone", "Windows"):
    x = pill(d, (x, 500), t, font(20, "b"))
d.rectangle([0, H - 8, W, H], fill=GOLD)
b.convert("RGB").save(OUT / "banner.png", optimize=True)

# Storyboard panels
scenes = [
    ("idle", "01", "Idle", "Breathes slowly and blinks now and then.", compose(), None),
    ("typing", "02", "Typing", "The hand presses the keyboard as you type.", compose(press=True), "kb"),
    ("mouse", "03", "Mouse", "The hand and mouse follow your pointer.", compose(off=(12, 4)), "ms"),
    ("talking", "04", "Talking", "The mouth opens with the loudness of your voice.", compose(mouth=3), "mic"),
    ("sleep", "05", "Sleeping", "Gets drowsy and falls asleep after a while of inactivity.", compose(sleep=True), None),
    ("wake", "06", "Waking", "Wakes up instantly on input or sound.", compose(eyes="eyes_half", mouth=1), "wake"),
]
panels = []
for key, num, title, desc, ch, fx in scenes:
    p = backdrop(800, 860, (0.5, 0.42))
    paste_char(p, ch, 680, (60, 20))
    d = ImageDraw.Draw(p)
    k = 680 / 1024
    P = lambda x, y: (60 + x * k, 20 + y * k)
    if fx == "kb":
        cx, cy = P(904, 800)
        for dx, dy in ((1, -0.2), (0.8, -0.8), (0.2, -1)):
            d.line([(cx + dx * 20, cy + dy * 20), (cx + dx * 48, cy + dy * 48)], fill=GOLD, width=5)
    if fx == "ms":
        cx, cy = P(264, 1000)
        d.line([(cx - 70, cy - 6), (cx + 70, cy - 6)], fill=GOLD, width=5)
        d.polygon([(cx - 86, cy - 6), (cx - 66, cy - 18), (cx - 66, cy + 6)], fill=GOLD)
        d.polygon([(cx + 86, cy - 6), (cx + 66, cy - 18), (cx + 66, cy + 6)], fill=GOLD)
    if fx == "mic":
        cx, cy = P(680, 320)
        for i, r in enumerate((24, 42, 60)):
            d.arc([cx - r, cy - r, cx + r, cy + r], -40, 40, fill=GOLD, width=5)
    if fx == "wake":
        cx, cy = P(700, 120)
        d.text((cx, cy), "!", font=font(110, "b"), fill=GOLD, anchor="mm")
    d.rounded_rectangle([24, 716, 776, 836], radius=18, fill=CARD, outline=WOOD, width=2)
    d.text((48, 736), num, font=font(30, "b"), fill=GOLD)
    d.text((104, 736), title, font=font(30, "b"), fill=TEXT)
    d.text((48, 786), desc, font=font(22), fill=MUTED)
    p.convert("RGB").save(OUT / f"story_{key}.png", optimize=True)
    panels.append(p)

sheet = Image.new("RGB", (3 * 400 + 4 * 16, 2 * 430 + 3 * 16), BG)
for i, p in enumerate(panels):
    sheet.paste(p.resize((400, 430), Image.LANCZOS).convert("RGB"), (16 + (i % 3) * 416, 16 + (i // 3) * 446))
sheet.save(OUT / "storyboard.png", optimize=True)

# Palette
colors = [("Charcoal", BG), ("Panel", PANEL), ("Card", CARD), ("Off-white", TEXT), ("Muted", MUTED), ("Wood", WOOD), ("Gold", GOLD), ("Eye blue", (92, 150, 210))]
pal = Image.new("RGB", (1280, 260), BG)
d = ImageDraw.Draw(pal)
for i, (n, c) in enumerate(colors):
    x = 20 + i * 156
    d.rounded_rectangle([x, 20, x + 140, 160], radius=16, fill=c, outline=(80, 78, 80), width=2)
    d.text((x + 70, 186), n, font=font(20, "b"), fill=TEXT, anchor="mm")
    d.text((x + 70, 218), "#%02X%02X%02X" % c, font=font(18), fill=MUTED, anchor="mm")
pal.save(OUT / "concept_palette.png", optimize=True)

# Character sheet: full body plus expressions
cs = backdrop(1400, 760, (0.25, 0.5))
paste_char(cs, compose(), 700, (20, 30))
d = ImageDraw.Draw(cs)
d.text((760, 40), "Expressions", font=font(34, "b"), fill=GOLD)
exprs = [("Neutral", compose()), ("Blink", compose(eyes="eyes_closed")), ("Drowsy", compose(eyes="eyes_half")),
         ("Quiet talk", compose(mouth=1)), ("Talking", compose(mouth=2)), ("Loud talk", compose(mouth=3))]
for i, (n, ch) in enumerate(exprs):
    x, y = 760 + (i % 3) * 205, 110 + (i // 3) * 310
    d.rounded_rectangle([x, y, x + 190, y + 290], radius=16, fill=CARD, outline=WOOD, width=2)
    face = ch.crop((352, 14, 662, 400)).resize((170, 212), Image.LANCZOS)
    cs.alpha_composite(face, (x + 10, y + 14))
    d.text((x + 95, y + 258), n, font=font(20, "b"), fill=TEXT, anchor="mm")
cs.convert("RGB").save(OUT / "concept_character_sheet.png", optimize=True)

# Layer breakdown
order = ["body", "eyes_open", "mouth_2", "desk", "keyboard", "mouse", "hand_keyboard", "hand_mouse"]
lb = Image.new("RGBA", (1400, 820), BG + (255,))
d = ImageDraw.Draw(lb)
for i, n in enumerate(order):
    x, y = 20 + (i % 4) * 345, 20 + (i // 4) * 400
    d.rounded_rectangle([x, y, x + 325, y + 380], radius=16, fill=CARD, outline=WOOD, width=2)
    im = L[n]
    box = im.getchannel("A").getbbox()
    crop = im.crop(box)
    crop.thumbnail((290, 290), Image.LANCZOS)
    lb.alpha_composite(crop, (x + (325 - crop.width) // 2, y + 20 + (290 - crop.height) // 2))
    d.text((x + 162, y + 345), f"{i + 1}. {n}", font=font(22, "b"), fill=TEXT, anchor="mm")
lb.convert("RGB").save(OUT / "concept_layers.png", optimize=True)

def posed(keys=(), eyes="eyes_open", mouth=0, off=(0, 0)):
    c = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    for k in ("body", eyes, f"mouth_{mouth}", "desk", "keyboard"):
        c.alpha_composite(L[k])
    c.alpha_composite(shifted(L["mouse"], off))
    for k in keys:
        if k in ("left", "right"):
            c.alpha_composite(shifted(L[f"mouse_{k}_lit"], off))
        else:
            c.alpha_composite(L[f"key_{k}_lit"])
    c.alpha_composite(L["hand_keyboard"])
    c.alpha_composite(L["finger_a_press" if "a" in keys else "finger_a"])
    mid = "finger_ws_press" if "w" in keys else "finger_s_press" if "s" in keys else "finger_ws"
    c.alpha_composite(L[mid])
    for k in ("d", "space", "shift"):
        c.alpha_composite(L[f"finger_{k}_press" if k in keys else f"finger_{k}"])
    c.alpha_composite(shifted(L["hand_mouse"], off))
    for k in ("left", "right"):
        c.alpha_composite(shifted(L[f"finger_{k}_press" if k in keys else f"finger_{k}"], off))
    return c


# Finger map
fm = Image.new("RGBA", (1400, 760), BG + (255,))
d = ImageDraw.Draw(fm)
d.text((40, 30), "One finger for every move", font=font(36, "b"), fill=GOLD)
moves = [("A", "a", "Ring finger"), ("W", "w", "Middle finger"), ("S", "s", "Middle finger"), ("D", "d", "Index finger"),
         ("Space", "space", "Thumb"), ("Shift", "shift", "Little finger"), ("Left click", "left", "Index finger"),
         ("Right click", "right", "Middle finger")]
for i, (key, k, finger) in enumerate(moves):
    x, y = 40 + (i % 4) * 335, 100 + (i // 4) * 325
    d.rounded_rectangle([x, y, x + 315, y + 305], radius=16, fill=CARD, outline=WOOD, width=2)
    box = (130, 720, 370, 960) if k in ("left", "right") else (400, 730, 720, 940) if k == "space" else (540, 730, 860, 940)
    shot = posed((k,)).crop(box)
    shot.thumbnail((295, 200), Image.LANCZOS)
    fm.alpha_composite(shot, (x + (315 - shot.width) // 2, y + 12 + (200 - shot.height) // 2))
    d.text((x + 157, y + 240), key, font=font(26, "b"), fill=GOLD, anchor="mm")
    d.text((x + 157, y + 276), finger, font=font(20), fill=TEXT, anchor="mm")
fm.convert("RGB").save(OUT / "finger_map.png", optimize=True)

# Animated preview
frames = []
seq = [("w",), ("w", "shift"), ("a", "w"), (), ("d",), ("space",), ("s",), ()]
for i in range(48):
    t = i / 48
    eyes = "eyes_closed" if i in (26, 27) else "eyes_open"
    mouth = [0, 1, 2, 3, 2, 1][i % 6] if 30 <= i < 46 else 0
    off = (int(10 * np.sin(t * 2 * np.pi)), int(4 * np.cos(t * 2 * np.pi)))
    keys = seq[(i // 3) % len(seq)] if i < 24 else ()
    if i in (6, 7, 15, 16):
        keys = keys + ("left",)
    if i in (20, 21):
        keys = keys + ("right",)
    f = backdrop(420, 420)
    f.alpha_composite(posed(keys, eyes, mouth, off).resize((420, 420), Image.LANCZOS))
    frames.append(f.convert("RGB").quantize(128))
frames[0].save(OUT / "preview.gif", save_all=True, append_images=frames[1:], duration=110, loop=0, optimize=True)
