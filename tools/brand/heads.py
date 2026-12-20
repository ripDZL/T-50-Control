"""Android head renderer for the T-50 Control logo (tools/brand).

Ray-marches a signed-distance head built from simple shapes (no external art),
shades it, and returns luminance that brand.py dithers into the bitmap look.
"""
import numpy as np

def length(v):
    return np.sqrt((v * v).sum(-1))

def ell(p, c, r):
    q = (p - np.array(c)) / np.array(r)
    k0 = length(q)
    k1 = length(q / np.array(r))
    return k0 * (k0 - 1.0) / np.maximum(k1, 1e-6)

def sph(p, c, r):
    return length(p - np.array(c)) - r

def smin(a, b, k):
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b * (1 - h) + a * h - k * h * (1 - h)

def smax(a, b, k):
    return -smin(-a, -b, k)

def torus_x(p, c, R, r):
    q = p - np.array(c)
    a = np.sqrt(q[..., 1] ** 2 + q[..., 2] ** 2) - R
    return np.sqrt(a * a + q[..., 0] ** 2) - r

def cyl_x(p, c, r, h):
    q = p - np.array(c)
    d = np.stack([np.sqrt(q[..., 1] ** 2 + q[..., 2] ** 2) - r, np.abs(q[..., 0]) - h], -1)
    return np.minimum(np.maximum(d[..., 0], d[..., 1]), 0) + length(np.maximum(d, 0))

def capsule(p, a, b, r):
    a, b = np.array(a), np.array(b)
    pa, ba = p - a, b - a
    h = np.clip((pa * ba).sum(-1) / (ba * ba).sum(), 0, 1)[..., None]
    return length(pa - ba * h) - r

def box(p, c, b):
    q = np.abs(p - np.array(c)) - np.array(b)
    return length(np.maximum(q, 0)) + np.minimum(q.max(-1), 0)

def head(p, opts):
    x = p[..., 0]
    d = ell(p, (0, 0.30, -0.06), (0.66, 0.74, 0.80))
    d = smin(d, ell(p, (0, -0.18, 0.16), (0.50, 0.62, 0.56)), 0.18)
    d = smin(d, ell(p, (0, -0.52, 0.18), (0.40, 0.30, 0.44)), 0.14)
    d = smin(d, ell(p, (0, -0.70, 0.40), (0.17, 0.12, 0.15)), 0.08)
    for s in (-1, 1):
        d = smin(d, ell(p, (s * 0.30, -0.16, 0.38), (0.20, 0.16, 0.20)), 0.08)
    d = smin(d, ell(p, (0, 0.10, 0.55), (0.43, 0.09, 0.15)), 0.07)
    d = smin(d, ell(p, (0, -0.10, 0.68), (0.075, 0.18, 0.11)), 0.05)
    d = smin(d, ell(p, (0, -0.25, 0.74), (0.09, 0.06, 0.08)), 0.04)
    d = smin(d, ell(p, (0, -0.40, 0.62), (0.15, 0.035, 0.07)), 0.03)
    d = smin(d, ell(p, (0, -0.47, 0.60), (0.14, 0.04, 0.07)), 0.03)
    for s in (-1, 1):
        d = smax(d, -sph(p, (s * 0.19, -0.02, 0.60), 0.12), 0.05)
        d = np.minimum(d, sph(p, (s * 0.19, -0.02, 0.52), 0.10))
    # neck with cable bundle
    d = smin(d, capsule(p, (0, -0.7, -0.08), (0, -1.7, -0.16), 0.28), 0.12)
    for dx, dz in ((0.20, -0.36), (0.07, -0.42), (-0.08, -0.41), (-0.21, -0.35)):
        d = np.minimum(d, capsule(p, (dx * 0.8, -0.50, dz + 0.06), (dx * 1.3, -1.75, dz - 0.10), 0.06))
    # neck rings
    for y in (-0.92, -1.12):
        q = p - np.array([0, y, -0.11])
        a = np.sqrt(q[..., 0] ** 2 + q[..., 2] ** 2) - 0.29
        d = np.minimum(d, np.sqrt(a * a + q[..., 1] ** 2) - 0.035)
    # side seam (both sides)
    seam = np.abs(p[..., 2] + 0.22 - 0.25 * p[..., 1]) - 0.012
    d = np.maximum(d, -np.maximum(seam, 0.33 - np.abs(x)))
    # brow-to-crown seam
    seam2 = np.abs(length(p[..., :] * np.array([0, 1, 1]) - np.array([0, 0.3, -0.06])) - 0.70) - 0.01
    d = np.maximum(d, -np.maximum(seam2, np.abs(x) - 0.62))
    # ear mechanism on both sides
    for s in (-1, 1):
        c = (s * 0.64, -0.04, -0.10)
        d = smax(d, -cyl_x(p, c, 0.26, 0.10), 0.02)
        d = np.minimum(d, cyl_x(p, (s * 0.60, -0.04, -0.10), 0.24, 0.05))
        d = np.minimum(d, torus_x(p, (s * 0.67, -0.04, -0.10), 0.20, 0.045))
        d = np.minimum(d, torus_x(p, (s * 0.71, -0.04, -0.10), 0.12, 0.035))
        d = np.minimum(d, sph(p, (s * 0.72, -0.04, -0.10), 0.06))
        for k in range(6):
            a = k * np.pi / 3
            d = np.minimum(d, sph(p, (s * 0.69, -0.04 + 0.16 * np.sin(a), -0.10 + 0.16 * np.cos(a)), 0.022))
    if opts.get("cutaway"):
        cut = box(p, (0.0, 0.78, -0.25), (0.9, 0.32, 0.42))
        d = smax(d, -cut, 0.02)
        # inside: stacked scroll wheels on an axle
        inner = cyl_x(p, (0, 0.52, -0.22), 0.05, 0.5)
        for k, xx in enumerate((-0.32, -0.16, 0.0, 0.16, 0.32)):
            w = cyl_x(p, (xx, 0.52, -0.22), 0.26 - 0.03 * abs(k - 2), 0.05)
            # ridges
            ang = np.arctan2(p[..., 1] - 0.52, p[..., 2] + 0.22)
            w = w + 0.012 * (np.sin(ang * 28) > 0)
            inner = np.minimum(inner, w)
        cavity = np.maximum(ell(p, (0, 0.30, -0.06), (0.58, 0.66, 0.72)), box(p, (0.0, 0.70, -0.25), (0.95, 0.42, 0.50)))
        d = np.maximum(d, -cavity)
        d = np.minimum(d, inner)
    return d

def rot(yaw, pitch, roll=0.0):
    cy, sy, cp, sp = np.cos(yaw), np.sin(yaw), np.cos(pitch), np.sin(pitch)
    cr, sr = np.cos(roll), np.sin(roll)
    ry = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    rx = np.array([[1, 0, 0], [0, cp, -sp], [0, sp, cp]])
    rz = np.array([[cr, -sr, 0], [sr, cr, 0], [0, 0, 1]])
    return ry @ rx @ rz

def render(n, yaw=0.0, pitch=0.0, roll=0.0, view=(-1.25, 1.25, -1.6, 0.9), opts=None, light=(-0.6, 0.7, 0.6)):
    """Returns n x n luminance in 0..1 (1 = paper) and a coverage mask."""
    opts = opts or {}
    x0, x1, y0, y1 = view
    u = np.linspace(x0, x1, n)
    v = np.linspace(y1, y0, n)
    U, V = np.meshgrid(u, v)
    R = rot(yaw, pitch, roll)
    ro = np.stack([U, V, np.full_like(U, 4.0)], -1) @ R  # world = R^T view
    rd = np.broadcast_to(np.array([0, 0, -1.0]) @ R, ro.shape)
    t = np.zeros(U.shape)
    hit = np.zeros(U.shape, bool)
    for _ in range(140):
        p = ro + rd * t[..., None]
        dd = head(p, opts)
        hit |= dd < 1e-3
        t = np.where(hit, t, t + dd * 0.9)
        if (t > 9).all():
            break
    hit &= t < 9
    p = ro + rd * t[..., None]
    e = 1.5e-3
    nrm = np.stack([head(p + np.array(o) * e, opts) - head(p - np.array(o) * e, opts)
                    for o in ((1, 0, 0), (0, 1, 0), (0, 0, 1))], -1)
    nrm /= np.maximum(length(nrm)[..., None], 1e-9)
    L = np.array(light, float); L /= np.linalg.norm(L); L = L @ R
    vdir = -rd
    diff = np.clip((nrm * L).sum(-1), 0, 1)
    hvec = L + vdir; hvec = hvec / length(hvec)[..., None]
    spec = np.clip((nrm * hvec).sum(-1), 0, 1) ** 40
    rim = (1 - np.clip((nrm * vdir).sum(-1), 0, 1)) ** 3
    ao = np.ones(U.shape)
    for k in range(1, 6):
        h = 0.03 * k
        ao -= (h - head(p + nrm * h, opts)) * (0.5 ** k) * 6
    ao = np.clip(ao, 0, 1)
    lum = 0.10 + 0.75 * diff * ao + 0.25 * spec + 0.18 * rim
    lum = np.clip(lum * (0.55 + 0.45 * ao), 0, 1)
    return np.where(hit, lum, 1.0), hit
