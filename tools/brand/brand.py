"""T-50 Control brand assets: the "Open Core" logo, the app icon and the social preview.

Everything is generated: an android head ray-marched by heads.py (no external art),
dithered into a bitmap look, with pink accents on a paper tile.

    pip install numpy pillow
    python tools/brand/brand.py          # from the repo root

Writes app/res/t50-logo.png (800 px logo), app/res/t50.png (256 px icon),
app/res/t50.ico (16-64 px DIB + 256 px PNG, the layout app/src/icon.rs reads) and
docs/social-preview.png (1280x640).
"""
import io, math, os, random, struct, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageChops

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from heads import render  # noqa: E402

S = 1600            # work size (downscaled 2x on save)
CELL = 8            # dither cell at work size -> 4 px at 800
PAPER = (239, 233, 221)
INK = (20, 20, 20)
PINK = (236, 79, 166)
F_MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"
F_BLACK = "/usr/share/fonts/opentype/inter/Inter-Black.otf"
VIEW = (-1.45, 1.45, -1.85, 1.25)

B8 = np.array([[0, 32, 8, 40, 2, 34, 10, 42], [48, 16, 56, 24, 50, 18, 58, 26],
               [12, 44, 4, 36, 14, 46, 6, 38], [60, 28, 52, 20, 62, 30, 54, 22],
               [3, 35, 11, 43, 1, 33, 9, 41], [51, 19, 59, 27, 49, 17, 57, 25],
               [15, 47, 7, 39, 13, 45, 5, 37], [63, 31, 55, 23, 61, 29, 53, 21]]) / 64.0 + 1 / 128

def tone(lum, contrast=1.35, lift=0.0):
    return np.clip((lum - 0.5) * contrast + 0.5 + lift, 0, 1)

def bayer(lum):
    h, w = lum.shape
    th = np.tile(B8, (h // 8 + 1, w // 8 + 1))[:h, :w]
    return lum < th              # True = ink

def head_lum(grid, ss=2, **kw):
    lum, hit = render(grid * ss, view=VIEW, **kw)
    lum = lum.reshape(grid, ss, grid, ss).mean((1, 3))
    hit = hit.reshape(grid, ss, grid, ss).mean((1, 3)) > 0.5
    return lum, hit

def blocks(mask, color):
    """Bool grid -> RGBA layer, one CELL block per True."""
    h, w = mask.shape
    a = np.zeros((h, w, 4), np.uint8)
    a[mask] = (*color, 255)
    return Image.fromarray(a, "RGBA").resize((w * CELL, h * CELL), Image.NEAREST)

def dots(lum, color, cell=CELL * 2):
    """Halftone dots: radius grows with darkness."""
    h, w = lum.shape
    im = Image.new("RGBA", (w * cell, h * cell), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    for y in range(h):
        for x in range(w):
            k = 1 - lum[y, x]
            if k > 0.06:
                r = cell * 0.72 * math.sqrt(k)
                cx, cy = x * cell + cell / 2, y * cell + cell / 2
                d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(*color, 255))
    return im

def tile():
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(im).rounded_rectangle((0, 0, S - 1, S - 1), 120, fill=(*PAPER, 255))
    return im

def sparkle(d, cx, cy, r, fill=PINK):
    pts = [(cx + r * math.cos(t) ** 3, cy + r * math.sin(t) ** 3) for t in np.linspace(0, 2 * math.pi, 120)]
    d.polygon(pts, fill=fill)

def pill(d, x, y, text, size=34, pad=22, fill=None, ink=INK):
    f = ImageFont.truetype(F_MONO, size)
    w = d.textlength(text, font=f)
    h = size + pad
    box = (x, y, x + w + pad * 2, y + h)
    d.rounded_rectangle(box, h / 2, outline=ink, width=5, fill=fill)
    d.text((x + pad, y + pad / 2 - 2), text, font=f, fill=ink)
    return box

def barcode(d, x, y, w, h, seed=50):
    rnd = random.Random(seed)
    cx = x
    while cx < x + w:
        bw = rnd.choice((4, 4, 8, 12, 16))
        if rnd.random() < 0.62:
            d.rectangle((cx, y, cx + bw - 1, y + h), fill=INK)
        cx += bw + rnd.choice((4, 8))

def dither_text(text, size, fade=(0.0, 1.0), rotate=0):
    f = ImageFont.truetype(F_BLACK, size)
    bb = f.getbbox(text)
    t = Image.new("L", (bb[2] + 20, bb[3] + 20), 0)
    ImageDraw.Draw(t).text((10 - bb[0], 10 - bb[1] + 4), text, font=f, fill=255)
    if rotate:
        t = t.rotate(rotate, expand=True)
    g = np.array(t.resize((t.width // CELL, t.height // CELL), Image.BOX)) / 255.0
    ramp = np.linspace(fade[0], fade[1], g.shape[0])[:, None]
    lum = 1 - g * (0.35 + 0.65 * ramp)
    return blocks(bayer(lum) & (g > 0.25), INK)

def ring_text(im, cx, cy, r, text, size=40):
    f = ImageFont.truetype(F_MONO, size)
    n = len(text)
    for i, ch in enumerate(text):
        a = -math.pi / 2 + 2 * math.pi * i / n
        g = Image.new("RGBA", (size * 2, size * 2), (0, 0, 0, 0))
        ImageDraw.Draw(g).text((size // 2, size // 3), ch, font=f, fill=(*INK, 255))
        g = g.rotate(-math.degrees(a) - 90, resample=Image.BICUBIC)
        im.alpha_composite(g, (int(cx + r * math.cos(a) - size), int(cy + r * math.sin(a) - size)))


def outline(hit):
    e = hit.copy()
    for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        e &= np.roll(np.roll(hit, dy, 0), dx, 1)
    return hit & ~e

def place_head(im, lum, hit, x, y, contrast=1.35, lift=-0.08):
    ink = (bayer(tone(lum, contrast, lift)) & hit) | outline(hit)
    im.alpha_composite(blocks(ink, INK), (x, y))



ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
CUT = {"cutaway": 1}


def logo():
    """Full logo, 1600 px work size, saved at 800 px."""
    im = tile(); d = ImageDraw.Draw(im)
    lum, hit = head_lum(180, yaw=-1.12, pitch=0.28, opts=CUT)
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    for i in range(30, 0, -1):
        a = int(255 * (1 - i / 30) ** 1.4)
        r = 12 * i
        gd.ellipse((980 - r, 330 - r, 980 + r, 330 + r), fill=(*PINK, a))
    im.alpha_composite(glow)
    place_head(im, lum, hit, 100, 120, 1.45)
    sparkle(d, 1380, 210, 80); sparkle(d, 1210, 120, 34)
    barcode(d, 360, 1430, 260, 90, seed=3)
    d.rectangle((80, 1440, 300, 1520), fill=PINK)
    d.text((96, 1452), "T-50", font=ImageFont.truetype(F_BLACK, 56), fill=PAPER)
    return im.resize((S // 2, S // 2), Image.BOX)


def icon(size):
    """App icon drawn natively at `size`: tile, pink core glow, dithered head, ink rim.
    Small sizes threshold instead of dithering so the silhouette survives."""
    k = 4                                    # supersample for the vector parts
    W = size * k
    im = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    rim = max(1, round(size / 40)) * k
    d.rounded_rectangle((0, 0, W - 1, W - 1), int(W * 0.22), fill=(*INK, 255))
    d.rounded_rectangle((rim, rim, W - 1 - rim, W - 1 - rim), int(W * 0.22) - rim, fill=(*PAPER, 255))
    glow = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    cx, cy = W * 0.62, W * 0.30
    for i in range(24, 0, -1):
        r = W * 0.017 * i
        gd.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(*PINK, int(255 * (1 - i / 24) ** 1.3)))
    im.alpha_composite(glow)
    im = im.resize((size, size), Image.BOX)
    # head: one ink block per dither cell (2 px at 256, 1 px at 64 and below)
    cell = 2 if size >= 128 else 1
    span = size - 2 * max(1, round(size / 40)) - 2 * max(1, size // 24)
    g = span // cell
    view = (-1.32, 1.12, -1.26, 1.18) if size >= 40 else (-1.22, 1.02, -1.02, 1.22)
    lum, hit = render(g * 3, yaw=-1.15, pitch=0.20, view=view, opts=CUT)
    lum = lum.reshape(g, 3, g, 3).mean((1, 3))
    hit = hit.reshape(g, 3, g, 3).mean((1, 3)) > 0.5
    if size >= 40:
        ink = (bayer(tone(lum, 1.5, -0.10)) & hit) | outline(hit)
    else:
        ink = hit & ((lum < 0.62) | outline(hit))
    layer = np.zeros((g, g, 4), np.uint8)
    layer[ink] = (*INK, 255)
    head = Image.fromarray(layer, "RGBA").resize((g * cell, g * cell), Image.NEAREST)
    off = (size - g * cell) // 2
    im.alpha_composite(head, (off, off))
    return im


def dib(img):
    """32-bit BGRA DIB with an all-zero AND mask, as stored in .ico files."""
    w, h = img.size
    px = np.array(img)[::-1, :, [2, 1, 0, 3]].tobytes()
    mask = bytes(((w + 31) // 32) * 4 * h)
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    return header + px + mask


def write_ico(path, sizes=(16, 20, 24, 32, 40, 48, 64, 256)):
    blobs = []
    for s in sizes:
        im = icon(s)
        if s == 256:
            buf = io.BytesIO(); im.save(buf, "PNG"); blobs.append(buf.getvalue())
            im.save(os.path.join(ROOT, "app", "res", "t50.png"))
        else:
            blobs.append(dib(im))
    off = 6 + 16 * len(sizes)
    out = struct.pack("<HHH", 0, 1, len(sizes))
    for s, b in zip(sizes, blobs):
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(b), off)
        off += len(b)
    with open(path, "wb") as f:
        f.write(out + b"".join(blobs))


def social(logo_img):
    """1280x640 GitHub social preview: logo on the left, name and line on the right."""
    W, H = 1280, 640
    im = Image.new("RGBA", (W, H), (18, 20, 23, 255))
    d = ImageDraw.Draw(im)
    for x in range(0, W, 32):                       # faint dot grid
        for y in range(0, H, 32):
            d.point((x, y), fill=(44, 48, 56, 255))
    im.alpha_composite(logo_img.resize((520, 520), Image.LANCZOS), (60, 60))
    d.text((640, 170), "T-50 Control", font=ImageFont.truetype(F_BLACK, 84), fill=(238, 240, 242))
    f = ImageFont.truetype("/usr/share/fonts/opentype/inter/Inter-Medium.otf", 34)
    for i, line in enumerate(("Open-source app for the", "ZELOTES T-50 gaming mouse.", "Buttons, DPI, lighting, effects.")):
        d.text((644, 290 + i * 48), line, font=f, fill=(201, 205, 211))
    tag, fm = "Rust  \u00b7  Windows  \u00b7  MIT", ImageFont.truetype(F_MONO, 26)
    tw = d.textlength(tag, font=fm)                 # pill sized to the text
    d.rounded_rectangle((644, 470, 644 + 24 + tw + 24, 526), 28, fill=PINK)
    d.text((668, 498), tag, font=fm, fill=(20, 20, 20), anchor="lm")
    return im.convert("RGB")


if __name__ == "__main__":
    res = os.path.join(ROOT, "app", "res")
    lg = logo()
    lg.save(os.path.join(res, "t50-logo.png"))
    write_ico(os.path.join(res, "t50.ico"))
    social(lg).save(os.path.join(ROOT, "docs", "social-preview.png"))
    print("wrote app/res/t50-logo.png, app/res/t50.png, app/res/t50.ico, docs/social-preview.png")
