"""Build the aligned boop character layers from assets/characters/fj/source.jpg."""
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets" / "characters" / "fj"
N = 1024
INK = (38, 24, 20, 255)

src_img = Image.open(OUT / "source.jpg").convert("RGB").resize((N, N), Image.LANCZOS)
src = np.asarray(src_img).astype(np.float32)
R, G, B = src[..., 0], src[..., 1], src[..., 2]
YY, XX = np.mgrid[0:N, 0:N]


def poly(points, blur=0.0):
    s = 4
    m = Image.new("L", (N * s, N * s), 0)
    ImageDraw.Draw(m).polygon([(x * s, y * s) for x, y in points], fill=255)
    m = m.resize((N, N), Image.LANCZOS)
    if blur:
        m = m.filter(ImageFilter.GaussianBlur(blur))
    return np.asarray(m).astype(np.float32) / 255


def ellipse(box, blur=0.0):
    s = 4
    m = Image.new("L", (N * s, N * s), 0)
    ImageDraw.Draw(m).ellipse([v * s for v in box], fill=255)
    m = m.resize((N, N), Image.LANCZOS)
    if blur:
        m = m.filter(ImageFilter.GaussianBlur(blur))
    return np.asarray(m).astype(np.float32) / 255


def morph(mask, size, grow=True):
    im = Image.fromarray((np.clip(mask, 0, 1) * 255).astype(np.uint8))
    f = ImageFilter.MaxFilter(size) if grow else ImageFilter.MinFilter(size)
    return np.asarray(im.filter(f)).astype(np.float32) / 255


def blur(mask, r):
    im = Image.fromarray((np.clip(mask, 0, 1) * 255).astype(np.uint8))
    return np.asarray(im.filter(ImageFilter.GaussianBlur(r))).astype(np.float32) / 255


def rgba(rgb, alpha):
    out = np.dstack([np.clip(rgb, 0, 255), np.clip(alpha, 0, 1) * 255]).astype(np.uint8)
    out[out[..., 3] == 0] = 0
    return Image.fromarray(out, "RGBA")


def inpaint(rgb, hole, box, iters=400):
    """Fill `hole` inside `box` using only nearby skin-coloured pixels."""
    x0, y0, x1, y1 = box
    orig = rgb[y0:y1, x0:x1]
    reg = orig.copy()
    h = hole[y0:y1, x0:x1] > 0.05
    r, g, b = orig[..., 0], orig[..., 1], orig[..., 2]
    known = (~h) & (r > 165) & (r - b > 80) & (g > 95)
    fill = ~known
    reg[fill] = reg[known].mean(axis=0)
    for _ in range(iters):
        p = np.pad(reg, ((1, 1), (1, 1), (0, 0)), mode="edge")
        avg = (p[:-2, 1:-1] + p[2:, 1:-1] + p[1:-1, :-2] + p[1:-1, 2:]) / 4
        reg[fill] = avg[fill]
    out = rgb.copy()
    sub = out[y0:y1, x0:x1]
    sub[h] = reg[h]
    return out


def painter():
    s = 4
    im = Image.new("RGBA", (N * s, N * s), (0, 0, 0, 0))
    return im, ImageDraw.Draw(im), s


def finish(im):
    return im.resize((N, N), Image.LANCZOS)


def curve(pts, n=24):
    (ax, ay), (bx, by), (cx, cy) = pts
    t = np.linspace(0, 1, n)[:, None]
    p = (1 - t) ** 2 * np.array([ax, ay]) + 2 * (1 - t) * t * np.array([bx, by]) + t ** 2 * np.array([cx, cy])
    return [tuple(v) for v in p]


def stroke(d, s, pts, width=3.0, fill=INK):
    q = [(x * s, y * s) for x, y in pts]
    d.line(q, fill=fill, width=int(width * s), joint="curve")
    r = width * s / 2
    for x, y in (q[0], q[-1]):
        d.ellipse([x - r, y - r, x + r, y + r], fill=fill)


# ---------------------------------------------------------------- cutout
pink = np.minimum(B - G, (R - G) * 0.5)
bg = np.clip((pink - 2) / 14, 0, 1)
fg = 1 - bg
fg = morph(fg, 3, grow=False)
fg = blur(fg, 0.6)

# Remove pink spill near the silhouette edge.
edge = (blur(fg, 3) < 0.98) & (fg > 0)
clean = src.copy()
spill = edge & (B > G - 4) & (R > G)
clean[..., 0][spill] = np.minimum(R[spill], G[spill] + 18)
clean[..., 2][spill] = np.minimum(B[spill], G[spill] + 6)

# ---------------------------------------------------------------- hands
skin = ((R - B) > 45) & (R > 120) & (G > 70) & (R - G > 25) & (G - B > 15)


def hand_mask(outline, box):
    region = poly(outline)
    s = (skin & (region > 0.5)).astype(np.float32)
    s = morph(morph(s, 5), 5, grow=False)
    s = morph(morph(s, 3, grow=False), 3)
    # include the dark outline around the fingers
    grown = morph(s, 7)
    dark = ((R < 120) & (G < 90)).astype(np.float32)
    m = np.maximum(s, grown * dark)
    m = morph(morph(m, 3), 3, grow=False)
    m = np.minimum(blur(m, 0.7), fg)
    return m


kb_outline = [(150, 760), (165, 715), (200, 685), (235, 678), (265, 695), (285, 718), (320, 726),
              (365, 724), (395, 745), (430, 780), (452, 812), (452, 836), (425, 836), (420, 865),
              (385, 885), (300, 885), (250, 875), (225, 830), (225, 805), (180, 790), (155, 775)]
ms_outline = [(670, 860), (680, 815), (700, 780), (730, 760), (755, 740), (770, 710), (810, 688),
              (850, 695), (880, 725), (890, 760), (870, 795), (875, 840), (875, 880), (845, 910),
              (790, 930), (720, 920), (690, 885)]
hand_kb = hand_mask(kb_outline, None)
hand_ms = hand_mask(ms_outline, None)

# Trim desk pixels that were picked up beside the thumb.
beside_thumb = poly([(404, 760), (470, 760), (470, 845), (452, 845), (451, 826), (447, 815), (435, 805),
                     (433, 793), (425, 783), (413, 771)])
hand_kb = hand_kb * (1 - beside_thumb)

# ---------------------------------------------------------------- face
eye_l = poly([(418, 228), (440, 218), (470, 217), (490, 224), (499, 236), (480, 247), (450, 249), (428, 241)])
eye_r = poly([(535, 236), (545, 223), (565, 217), (595, 218), (615, 228), (604, 241), (580, 249), (552, 247)])
eyes_hole = morph(np.maximum(eye_l, eye_r), 5)
mouth_hole = ellipse((482, 315, 553, 328))

face = inpaint(clean, eyes_hole, (405, 205, 630, 265), 600)
face = inpaint(face, mouth_hole, (465, 305, 570, 335), 300)
# add a little skin grain so patches are not flat
rng = np.random.default_rng(7)
grain = rng.normal(0, 2.2, (N, N, 1))
patched = np.maximum(eyes_hole, mouth_hole)[..., None]
face = face + grain * patched

# ---------------------------------------------------------------- body
DESK_Y = 779
body_a = fg.copy()
body_a[DESK_Y + 2:] = 0
body_rgb = face.copy()

# Fill behind the wrists so moving hands never reveal a hole.
# The keyboard hand only moves its fingers, so the original wrist stays behind it.
# Behind the mouse hand, keep an inset copy of the forearm so small shifts stay covered.
# The forearm stays on the body; the moving hand fades in over the wrist.
fade = np.clip((YY - 735) / 30, 0, 1)
hand_ms = hand_ms * fade

# Extend the torso below the desk line to cover breathing offsets.
for y in range(DESK_Y + 2, DESK_Y + 16):
    body_rgb[y, 330:720] = body_rgb[DESK_Y - 1, 330:720]
    body_a[y, 330:720] = body_a[DESK_Y - 1, 330:720]

# ---------------------------------------------------------------- eyes
eyes_a = blur(eyes_hole, 1.2)
eyes_open = rgba(clean, np.maximum(eyes_hole, eyes_a))

lid_rgb = face


def eye_layer(kind):
    base = rgba(lid_rgb, np.maximum(eyes_hole, eyes_a))
    im, d, s = painter()
    for (x0, x1, top, bot) in ((424, 494, 222, 245), (540, 610, 222, 245)):
        cx = (x0 + x1) / 2
        if kind == "closed":
            stroke(d, s, curve([(x0 + 2, 233), (cx, 248), (x1 - 2, 233)]), 3.2)
            stroke(d, s, curve([(x0 + 12, 228), (cx, 236), (x1 - 12, 228)]), 1.4, (150, 86, 52, 200))
    if kind == "half":
        half = eyes_open.copy()
        cover = np.zeros((N, N), np.float32)
        for (x0, x1) in ((418, 500), (534, 616)):
            cx = (x0 + x1) / 2
            pts = curve([(x0, 234), (cx, 226), (x1, 234)])
            cover = np.maximum(cover, poly(pts + [(x1, 210), (x0, 210)]))
            stroke(d, s, curve([(x0 + 6, 234), (cx, 227), (x1 - 6, 234)]), 3.4)
        lid = rgba(lid_rgb, cover * eyes_hole)
        half.alpha_composite(lid)
        half.alpha_composite(finish(im))
        return half
    base.alpha_composite(finish(im))
    return base


eyes_half = eye_layer("half")
eyes_closed = eye_layer("closed")

# ---------------------------------------------------------------- mouth
mouth_a = np.maximum(mouth_hole, blur(mouth_hole, 1.0))
mouth_0 = rgba(clean, mouth_a)


def mouth_layer(w, h):
    base = rgba(face, mouth_a)
    im, d, s = painter()
    cx, cy = 517, 321
    top = curve([(cx - w, cy), (cx, cy - 3), (cx + w, cy)])
    bot = curve([(cx + w, cy), (cx, cy + h * 2), (cx - w, cy)])
    shape = [(x * s, y * s) for x, y in top + bot]
    d.polygon(shape, fill=(92, 30, 30, 255))
    if h >= 5:
        t = [(x * s, y * s) for x, y in curve([(cx - w * 0.8, cy + 0.5), (cx, cy - 1.5), (cx + w * 0.8, cy + 0.5)])
             + curve([(cx + w * 0.7, cy + 2.5), (cx, cy + 4), (cx - w * 0.7, cy + 2.5)])]
        d.polygon(t, fill=(245, 238, 228, 255))
    if h >= 7:
        d.ellipse([(cx - w * 0.45) * s, (cy + h * 0.55) * s, (cx + w * 0.45) * s, (cy + h * 0.98) * s],
                  fill=(196, 86, 84, 255))
    stroke(d, s, top + bot, 2.2)
    base.alpha_composite(finish(im))
    return base


mouths = [mouth_0, mouth_layer(20, 3.5), mouth_layer(22, 6.5), mouth_layer(24, 10)]

# ---------------------------------------------------------------- sleep
sleep_img = rgba(body_rgb, body_a)
sleep_img.alpha_composite(eyes_closed)
sleep_img.alpha_composite(mouth_0)
sa = np.asarray(sleep_img).astype(np.float32)
# Smoothly lower and tilt the head; the torso stays put.
w = np.clip((470 - YY) / 170, 0, 1)
w = w * w * (3 - 2 * w)
dy = 22 * w
dx = 14 * w * np.clip((400 - YY) / 300, 0, 1)
sy = np.clip((YY - dy).astype(int), 0, N - 1)
sx = np.clip((XX - dx).astype(int), 0, N - 1)
sleep = Image.fromarray(sa[sy, sx].astype(np.uint8), "RGBA")
im, d, s = painter()
for (x, y, z) in ((670, 150, 16), (700, 105, 22), (738, 52, 28)):
    pts = [(x + z, y), (x, y), (x + z, y + z), (x, y + z)]
    stroke(d, s, pts, z * 0.34, (40, 30, 28, 255))
    stroke(d, s, pts, z * 0.18, (255, 226, 150, 255))
sleep.alpha_composite(finish(im))

# ---------------------------------------------------------------- desk
desk_top = [(150, DESK_Y), (874, DESK_Y), (960, 975), (64, 975)]
top_m = poly(desk_top)
front_m = poly([(64, 975), (960, 975), (960, 1008), (64, 1008)])
wood = np.zeros((N, N, 3), np.float32)
t = np.clip((YY - DESK_Y) / (975 - DESK_Y), 0, 1)[..., None]
c0, c1 = np.array([122, 64, 36]), np.array([160, 92, 52])
wood[:] = c0 * (1 - t) + c1 * t
noise = rng.normal(0, 1, (N, 64))
noise = np.asarray(Image.fromarray(((noise + 3) * 40).clip(0, 255).astype(np.uint8)).resize((N, N), Image.BICUBIC)).astype(np.float32)
wood += ((noise - 120) / 8)[..., None]
for gy in (812, 858, 910):
    line = np.abs(YY - (gy + 3 * np.sin(XX / 90 + gy))) < 1.0
    wood[line] *= 0.82
wood[front_m > 0] = (92, 48, 28)
desk_a = np.maximum(top_m, front_m)
desk = rgba(wood, desk_a)
im, d, s = painter()
outline = [(150, DESK_Y), (874, DESK_Y), (960, 975), (960, 1008), (64, 1008), (64, 975), (150, DESK_Y)]
stroke(d, s, outline, 3, (40, 22, 14, 255))
stroke(d, s, [(64, 975), (960, 975)], 2.5, (60, 32, 18, 255))
stroke(d, s, [(70, 972), (954, 972)], 1.5, (196, 128, 80, 160))
desk.alpha_composite(finish(im))

# soft contact shadows on the desk
sh = np.maximum(ellipse((130, 950, 700, 990), 6), ellipse((690, 930, 830, 965), 6)) * 0.35 * top_m
desk.alpha_composite(rgba(np.zeros((N, N, 3)), sh))

# ---------------------------------------------------------------- keyboard
kb_poly = poly([(205, 818), (655, 826), (662, 834), (686, 940), (686, 968), (672, 980), (150, 970),
                (134, 958), (132, 930), (196, 826)])
kb_rgb = clean.copy()
occl = morph(hand_kb, 11) * (kb_poly > 0)
# Clone keys from the unobstructed right side, following the keyboard perspective.
shift = 210
ys, xs = np.nonzero(occl > 0.1)
for y, x in zip(ys, xs):
    sx_ = x + shift
    while sx_ < 460 and occl[y, sx_] > 0.1:
        sx_ += 30
    sx_ = min(sx_, 600)
    sy_ = int(round(y + (sx_ - x) * 0.018))
    kb_rgb[y, x] = clean[min(sy_, N - 1), sx_]
# neutralise leftover pink on the keyboard rim
kr, kg, kb_ = kb_rgb[..., 0], kb_rgb[..., 1], kb_rgb[..., 2]
tint = (kb_poly > 0) & (kb_ - kg > 0) & (kr - kg > 12)
kb_rgb[..., 0][tint] = kg[tint] + 6
kb_rgb[..., 2][tint] = kg[tint] + 4
# Remove skin tones left on the keyboard's top rim.
rim = (kb_poly > 0) & (YY < 834) & (XX < 470) & (kb_rgb[..., 0] - kb_rgb[..., 2] > 25)
rim_ref = np.median(kb_rgb[825:828, 470:520].reshape(-1, 3), axis=0)
kb_rgb[rim] = rim_ref
keyboard = rgba(kb_rgb, kb_poly)

# ---------------------------------------------------------------- mouse
mouse_shape = ellipse((694, 812, 812, 958))
im, d, s = painter()
d.ellipse([694 * s, 812 * s, 812 * s, 958 * s], fill=(58, 58, 64, 255), outline=(22, 22, 26, 255), width=3 * s)
d.ellipse([708 * s, 830 * s, 770 * s, 930 * s], fill=(78, 78, 84, 255))
mouse = finish(im)
visible = mouse_shape * (1 - morph(hand_ms, 7)) * fg
mrgb = clean.copy()
mt = (mrgb[..., 2] - mrgb[..., 1] > 0) & (mrgb[..., 0] - mrgb[..., 1] > 12)
mrgb[..., 0][mt] = mrgb[..., 1][mt] + 4
mrgb[..., 2][mt] = mrgb[..., 1][mt] + 6
mouse.alpha_composite(rgba(mrgb, visible))
im, d, s = painter()
stroke(d, s, [(758, 830), (758, 925)], 2, (24, 24, 28, 255))
d.rounded_rectangle([752 * s, 860 * s, 764 * s, 890 * s], radius=5 * s, fill=(30, 30, 34, 255))
mouse.alpha_composite(finish(im))

# ---------------------------------------------------------------- hand layers
def hand_img(mask):
    h = clean.copy()
    return rgba(h, mask)


hand_keyboard = hand_img(hand_kb)
hand_mouse = hand_img(hand_ms)

# Press: bend the fingers downward while the wrist stays fixed.
hk = np.asarray(hand_keyboard).astype(np.float32)
bend = np.clip((YY - 760) / 110, 0, 1)
py = np.clip((YY - 9 * bend).astype(int), 0, N - 1)
press = hk[py, XX].copy()
hand_keyboard_press = Image.fromarray(press.astype(np.uint8), "RGBA")

# ---------------------------------------------------------------- individual fingers
def split_finger(hand, outline, root, tip, depth=14):
    """Cut one finger out of `hand` and return (rest, pressed, mask)."""
    arr = np.asarray(hand).astype(np.float32)
    region = poly(outline)
    ramp = np.clip((YY - root) / 14, 0, 1)
    m = region * ramp
    rest = arr.copy()
    rest[..., 3] = arr[..., 3] * m
    # Pressed: the finger bends down from its root and darkens slightly.
    t = np.clip((YY - root) / (tip - root), 0, 1)
    sy = np.clip((YY - depth * t).astype(int), 0, N - 1)
    pressed = rest[sy, XX].copy()
    pressed[..., :3] *= (1 - 0.16 * t)[..., None]
    return (Image.fromarray(rest.astype(np.uint8), "RGBA"),
            Image.fromarray(pressed.astype(np.uint8), "RGBA"), region * (YY >= root + 14))


def without(hand, masks):
    arr = np.asarray(hand).astype(np.float32)
    cut = np.maximum.reduce(masks)
    arr[..., 3] *= 1 - cut
    return Image.fromarray(arr.astype(np.uint8), "RGBA")


# The whole scene is mirrored at the end so the character is right-handed.
# In the final image D is on the viewer's left, A on the right and W below S.
kb_fingers = {
    "finger_shift": ([(224, 790), (264, 790), (270, 812), (282, 840), (290, 878), (250, 878), (232, 840), (226, 810)], 790, 870),
    "finger_a": ([(264, 790), (306, 790), (318, 820), (330, 860), (330, 890), (300, 890), (290, 878), (282, 840), (270, 812)], 790, 878),
    "finger_ws": ([(306, 790), (352, 790), (362, 820), (372, 860), (372, 892), (334, 892), (330, 860), (318, 820)], 790, 880),
    "finger_d": ([(352, 790), (402, 790), (410, 820), (416, 850), (414, 872), (384, 872), (378, 840), (362, 810)], 790, 862),
}
ms_fingers = {
    "finger_left": ([(728, 815), (768, 815), (760, 840), (754, 880), (750, 916), (716, 916), (718, 880), (722, 840)], 815, 910),
    "finger_right": ([(778, 815), (818, 815), (822, 845), (816, 885), (808, 932), (772, 932), (774, 890), (782, 850)], 815, 925),
}
fingers = {}
kb_masks, ms_masks = [], []
for group, hand, masks in ((kb_fingers, hand_keyboard, kb_masks), (ms_fingers, hand_mouse, ms_masks)):
    for name, (outline, root, tip) in group.items():
        rest, pressed, mask = split_finger(hand, outline, root, tip)
        fingers[name] = rest
        fingers[name + "_press"] = pressed
        masks.append(mask)

def reach(name, new_tip, darken=0.0):
    """Stretch or shorten a keyboard finger so its tip lands at `new_tip`."""
    outline, root, tip = kb_fingers[name]
    src_f = np.asarray(fingers[name]).astype(np.float32)
    k = (tip - root) / (new_tip - root)
    sy = np.where(YY > root, root + (YY - root) * k, YY)
    sy = np.clip(np.round(sy).astype(int), 0, N - 1)
    out = src_f[sy, XX].copy()
    t = np.clip((YY - root) / (new_tip - root), 0, 1)
    out[..., :3] *= (1 - darken * t)[..., None]
    return Image.fromarray(out.astype(np.uint8), "RGBA")


# Fingers rest slightly raised above the WASD keys and reach down onto them when pressed.
kb_poses = {
    "finger_shift": reach("finger_shift", 846),
    "finger_shift_press": reach("finger_shift", 858, 0.12),
    "finger_a": reach("finger_a", 857),
    "finger_a_press": reach("finger_a", 872, 0.12),
    "finger_ws": reach("finger_ws", 859),
    "finger_ws_press": reach("finger_ws", 891, 0.12),
    "finger_s_press": reach("finger_ws", 872, 0.12),
    "finger_d": reach("finger_d", 857),
    "finger_d_press": reach("finger_d", 872, 0.12),
}
fingers.update(kb_poses)

# Thumb for the space bar.
thumb_outline = [(398, 772), (412, 772), (424, 784), (432, 794), (434, 806), (446, 816), (450, 826),
                 (444, 836), (424, 836), (412, 822), (408, 805), (402, 788)]
thumb_rest, _, thumb_mask = split_finger(hand_keyboard, thumb_outline, 772, 834)
kb_fingers["finger_space"] = (thumb_outline, 772, 834)
fingers["finger_space"] = thumb_rest
thumb_poses = {
    "finger_space": reach("finger_space", 840),
    "finger_space_press": reach("finger_space", 848, 0.12),
}
fingers.update(thumb_poses)
kb_masks.append(thumb_mask)

full_kb, full_ms = hand_keyboard, hand_mouse
hand_keyboard = without(full_kb, kb_masks)
hand_mouse = without(full_ms, ms_masks)
# The generic typing pose bends the remaining fingers only.
hk = np.asarray(hand_keyboard).astype(np.float32)
hand_keyboard_press = Image.fromarray(hk[py, XX].astype(np.uint8), "RGBA")

# ---------------------------------------------------------------- keyboard layout
# A standard QWERTY layout turned to face the character.
from PIL import ImageFont

QWERTY = [
    [(c, 1) for c in "`1234567890-="] + [("BKSP", 2)],
    [("TAB", 1.5)] + [(c, 1) for c in "QWERTYUIOP[]"] + [("\\", 1.5)],
    [("CAPS", 1.75)] + [(c, 1) for c in "ASDFGHJKL;'"] + [("ENTER", 2.25)],
    [("SHIFT", 2.25)] + [(c, 1) for c in "ZXCVBNM,./"] + [("SHIFT", 2.75)],
    [("CTRL", 1.25), ("WIN", 1.25), ("ALT", 1.25), ("SPACE", 6.25), ("ALT", 1.25), ("FN", 1.25), ("MENU", 1.25), ("CTRL", 1.25)],
]
# Laid out before mirroring; the final image shows the layout facing the character.
LAYOUT = list(reversed(QWERTY))
UNIT = 44.0
ROW_H = 18.5
TOP = 830.0
ORIGIN_X = 316 - (1.75 + 0.5) * UNIT
KB_LEFT, KB_RIGHT = 160, 660


def kb_x(x, y):
    """Follow the keyboard's perspective."""
    t = (y - 820) / 110
    return 410 + (x - 410) * (0.94 + 0.08 * t)


def key_quad(x0, x1, y0, y1, inset=1.2):
    x0, x1, y0, y1 = x0 + inset, x1 - inset, y0 + inset, y1 - inset
    return [(kb_x(x0, y0), y0), (kb_x(x1, y0), y0), (kb_x(x1, y1), y1), (kb_x(x0, y1), y1)]


def load_font(px):
    try:
        return ImageFont.truetype("segoeuib.ttf", int(px * 4))
    except OSError:
        return ImageFont.load_default()


small_font, mid_font = load_font(8), load_font(11)


def draw_key(d, s, label, quad, lit=False):
    """Every key shares one size and style; only the pressed key is lit."""
    q = [(x * s, y * s) for x, y in quad]
    side = [(x, y + 2.5 * s) for x, y in q]
    d.polygon(side, fill=(170, 116, 28, 255) if lit else (26, 26, 30, 255))
    d.polygon(q, fill=(255, 214, 96, 255) if lit else (70, 68, 72, 255), outline=(22, 20, 22, 255), width=int(1.2 * s))
    cx = sum(p[0] for p in quad) / 4
    cy = min(sum(p[1] for p in quad) / 4, quad[0][1] + ROW_H / 2 - 1.2)
    if label:
        ink = (58, 36, 12, 255) if lit else (168, 164, 160, 255)
        f = mid_font if len(label) == 1 else small_font
        # Pre-flip labels so they read correctly after the scene is mirrored.
        tile = Image.new("RGBA", (80 * s, 24 * s), (0, 0, 0, 0))
        ImageDraw.Draw(tile).text((40 * s, 12 * s), label, font=f, fill=ink, anchor="mm")
        tile = tile.transpose(Image.FLIP_LEFT_RIGHT)
        d._image.alpha_composite(tile, (int((cx - 40) * s), int((cy - 12) * s)))


board, bd, bs = painter()
# Cover the old keys with a clean keyboard bed.
bed = [(212, 828), (642, 830), (664, 930), (166, 924)]
bd.polygon([(x * bs, y * bs) for x, y in bed], fill=(40, 40, 44, 255))
keys = {}
for r, row in enumerate(LAYOUT):
    y0 = TOP + r * ROW_H
    x = ORIGIN_X
    for i, (label, wdt) in enumerate(row):
        x0, x1 = x, x + wdt * UNIT
        x = x1
        if i == 0:
            x0 = KB_LEFT
        # Let the last visible key run to the edge instead of leaving a sliver.
        if x1 > KB_RIGHT - 0.9 * UNIT:
            x1 = KB_RIGHT
            x = KB_RIGHT
        # Clip keys that run past the keyboard edges.
        cx0, cx1 = max(x0, KB_LEFT), min(x1, KB_RIGHT)
        if cx1 - cx0 < 8:
            continue
        y1 = 934 if r == len(LAYOUT) - 1 else y0 + ROW_H
        quad = key_quad(cx0, cx1, y0, y1)
        accent = label in ("W", "A", "S", "D", "SPACE") or (label == "SHIFT" and i == 0)
        draw_key(bd, bs, label if cx1 - cx0 > 20 else "", quad)
        if accent:
            keys[label.lower()] = quad
board = finish(board)
bed_mask = poly(bed)
ba = np.asarray(board).copy()
ba[..., 3] = (ba[..., 3] * bed_mask).astype(np.uint8)
keyboard.alpha_composite(Image.fromarray(ba, "RGBA"))
for name, quad in keys.items():
    im, d, s = painter()
    draw_key(d, s, name.upper(), quad, lit=True)
    lit_key = np.asarray(finish(im)).copy()
    lit_key[..., 3] = (lit_key[..., 3] * bed_mask).astype(np.uint8)
    fingers[f"key_{name}_lit"] = Image.fromarray(lit_key, "RGBA")

# ---------------------------------------------------------------- mouse button highlights
def mouse_button(left, color):
    side = (XX < 757) if left else (XX > 759)
    area = ellipse((697, 815, 809, 955)) * side * np.clip((935 - YY) / 20, 0, 1) * np.clip((YY - 850) / 20, 0, 1)
    shade = np.clip((YY - 860) / 60, 0.35, 1)[..., None]
    rgb = np.zeros((N, N, 3), np.float32) + np.array(color, np.float32)
    rgb = rgb * (0.75 + 0.25 * shade)
    return rgba(rgb, blur(area, 0.8) * 0.85)


fingers["mouse_left_lit"] = mouse_button(True, (255, 196, 70))
fingers["mouse_right_lit"] = mouse_button(False, (96, 190, 255))

layers = {
    "body": rgba(body_rgb, body_a),
    "eyes_open": eyes_open, "eyes_half": eyes_half, "eyes_closed": eyes_closed,
    **{f"mouth_{i}": m for i, m in enumerate(mouths)},
    "sleep": sleep, "desk": desk, "keyboard": keyboard, "mouse": mouse,
    "hand_keyboard": hand_keyboard, "hand_keyboard_press": hand_keyboard_press, "hand_mouse": hand_mouse,
    **fingers,
}
def clear_hidden(img):
    """Zero the RGB of fully transparent pixels so the PNG compresses better."""
    px = np.asarray(img.convert("RGBA")).copy()
    px[px[..., 3] == 0] = 0
    return Image.fromarray(px, "RGBA")


layers = {name: clear_hidden(img.transpose(Image.FLIP_LEFT_RIGHT)) for name, img in layers.items()}
for name, img in layers.items():
    path = OUT / f"{name}.png"
    # Write to a temporary file first so a concurrent build never reads a partial PNG.
    tmp = path.with_name(path.name + ".tmp")
    img.save(tmp, "PNG", optimize=True)
    tmp.replace(path)


def compose(eyes="eyes_open", mouth=0, press=False, off=(0, 0), sleeping=False):
    c = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    if sleeping:
        c.alpha_composite(layers["sleep"])
    else:
        for k in ("body", eyes, f"mouth_{mouth}"):
            c.alpha_composite(layers[k])
    c.alpha_composite(layers["desk"])
    c.alpha_composite(layers["keyboard"])
    c.alpha_composite(layers["mouse"], off)
    c.alpha_composite(layers["hand_keyboard_press" if press else "hand_keyboard"])
    for f in kb_fingers:
        c.alpha_composite(layers[f + "_press" if press else f])
    c.alpha_composite(layers["hand_mouse"], off)
    for f in ms_fingers:
        c.alpha_composite(layers[f], off)
    return c


if __name__ == "__main__":
    head = compose().crop((342, 10, 672, 340)).resize((256, 256), Image.LANCZOS)
    head.save(ROOT / "assets" / "icon.png")
    prev = ROOT / "art_src"
    prev.mkdir(exist_ok=True)
    states = {
        "idle": compose(), "typing": compose(press=True), "mouse": compose(off=(14, 6)),
        "talk": compose(mouth=3), "blink": compose(eyes="eyes_closed"), "sleep": compose(sleeping=True),
    }
    for k, v in states.items():
        bgc = Image.new("RGBA", (N, N), (70, 110, 90, 255))
        bgc.alpha_composite(v)
        bgc.convert("RGB").save(prev / f"composite_preview_{k}.png")
