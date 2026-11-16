"""The dream rooms' own surfaces, drawn texel by texel (for
`make_dream_surfaces.py`): coursed stone, flags, boards and plates on a
256-texel square (2 m at 128 texels to the metre) that tiles, written as
values from 0 to 1 that the sky's ramp then colours.

Every piece is drawn as a painter places it: a joint two texels wide and
near black; the top arris of a block or slab caught by the light, a run of
texels two tones over its face; its left end a tone up; its foot and right
end a tone or two down, in shade; its face in a few flat planes, lighter
toward the upper left; neighbouring pieces a tone or two apart, so the
stone can be counted; here and there a chipped corner, a crack, a stain,
or a few pits; and over it all a texel grain, so no face is a flat fill.

NumPy only; seeded, so a second run draws the same.
"""
from __future__ import annotations

import numpy as np

SIZE = 256


def _smooth(rng, h, w, cell):
    """Smooth noise (-1 to 1) over an h x w face, about `cell` texels to a
    blob."""
    gh, gw = max(2, h // cell + 2), max(2, w // cell + 2)
    g = rng.uniform(-1, 1, (gh, gw))
    ys = np.linspace(0, gh - 1.001, h)
    xs = np.linspace(0, gw - 1.001, w)
    y0, x0 = ys.astype(int), xs.astype(int)
    fy, fx = (ys - y0)[:, None], (xs - x0)[None, :]
    fy, fx = fy * fy * (3 - 2 * fy), fx * fx * (3 - 2 * fx)
    a = g[y0][:, x0] * (1 - fx) + g[y0][:, x0 + 1] * fx
    b = g[y0 + 1][:, x0] * (1 - fx) + g[y0 + 1][:, x0 + 1] * fx
    return a * (1 - fy) + b * fy


def _piece(out, rng, x0, y0, w, h, base, *, step, joint=2, worn=False, pits=3, chip=0.5, crack=0.15):
    """One block or slab, its upper left at (x0, y0), w by h with its joint
    (the last `joint` rows and columns), into `out` (wrapping round)."""
    fw, fh = w - joint, h - joint
    v, u = np.mgrid[0:fh, 0:fw]
    un, vn = u / max(fw - 1, 1), v / max(fh - 1, 1)
    n = _smooth(rng, fh, fw, 10) * 0.7 + _smooth(rng, fh, fw, 4) * 0.3
    if worn:
        rim = np.minimum(np.minimum(un, 1 - un) * fw, np.minimum(vn, 1 - vn) * fh) / (0.5 * min(fw, fh))
        lean = (np.clip(rim, 0, 1) - 0.45) * 1.2
    else:
        lean = (1 - un) * 0.35 + (1 - vn) * 0.9 - 0.75
    field = n * 0.9 + lean
    planes = np.select([field > 0.55, field > -0.05, field > -0.6], [1.0, 0.0, -1.0], -2.0)
    face = base + planes * step
    # The top arris lit, two tones over, in runs; the left end a tone up;
    # the foot and the right end in shade.
    top = rng.random(fw) < 0.85
    face[0, top] = base + 3 * step
    face[1, top & (rng.random(fw) < 0.6)] = base + 2 * step
    face[:, 0] = np.maximum(face[:, 0], base + step)
    face[-1, :] = base - 2 * step
    face[-2, :] = np.minimum(face[-2, :], base - step)
    face[:, -1] = np.minimum(face[:, -1], base - 1.5 * step)
    # Pits: two or three dark texels with a lit one under them.
    for _ in range(rng.integers(0, pits + 1)):
        py, px = rng.integers(2, max(3, fh - 3)), rng.integers(2, max(3, fw - 3))
        face[py, px : px + 2] = base - 2.5 * step
        face[py + 1, px] = base + step
    # A chipped corner: the joint's dark bitten into it.
    if rng.random() < chip:
        cy = 0 if rng.random() < 0.5 else fh - 3
        cx = 0 if rng.random() < 0.5 else fw - 3
        face[cy : cy + 3, cx : cx + 3] = np.minimum(face[cy : cy + 3, cx : cx + 3], base - 2.5 * step)
        face[cy + 1, cx + 1] = base - 3 * step
    # A crack wandering down from the top.
    if rng.random() < crack and fw > 8:
        cx = int(rng.integers(3, fw - 3))
        for cy in range(0, int(fh * rng.uniform(0.4, 0.9))):
            face[cy, cx] = base - 3 * step
            if cx + 1 < fw:
                face[cy, cx + 1] = max(face[cy, cx + 1], base + 0.5 * step)
            cx = int(np.clip(cx + rng.integers(-1, 2), 1, fw - 2))
    ys = (y0 + np.arange(h)) % SIZE
    xs = (x0 + np.arange(w)) % SIZE
    out[np.ix_(ys, xs)] = 0.04
    out[np.ix_(ys[:fh], xs[:fw])] = face


def _grain(out, rng, amount):
    """Texel grain over everything but the joints."""
    g = rng.normal(0, amount, out.shape)
    keep = out > 0.06
    out[keep] += g[keep]
    return np.clip(out, 0, 1)


def ashlar(seed, *, course=32, lengths=(40, 72), base=0.55, spread=0.12, step=0.07, pits=3):
    """Coursed blocks in running bond, `course` texels a course."""
    rng = np.random.default_rng(seed)
    out = np.zeros((SIZE, SIZE))
    for row in range(SIZE // course):
        y = row * course
        x = int(rng.integers(0, lengths[0]))
        start = x
        while x < start + SIZE:
            w = int(rng.integers(lengths[0], lengths[1] + 1))
            w = min(w, start + SIZE - x)
            if start + SIZE - x - w < lengths[0] // 2:
                w = start + SIZE - x
            b = base + rng.uniform(-spread, spread)
            _piece(out, rng, x, y, w, course, b, step=step, pits=pits)
            x += w
    return _grain(out, rng, 0.022)


def flags(seed, *, rows=(48, 80), lengths=(56, 112), base=0.55, spread=0.16, step=0.06):
    """Flags in rows of their own depths, each row cut at its own places,
    worn hollow in the middle."""
    rng = np.random.default_rng(seed)
    out = np.zeros((SIZE, SIZE))
    heights = []
    while sum(heights) < SIZE:
        heights.append(int(rng.integers(rows[0], rows[1] + 1)))
    heights[-1] -= sum(heights) - SIZE
    if heights[-1] < rows[0] // 2:
        heights[-2] += heights.pop()
    y = 0
    for h in heights:
        x = int(rng.integers(0, lengths[0]))
        start = x
        while x < start + SIZE:
            w = int(rng.integers(lengths[0], lengths[1] + 1))
            w = min(w, start + SIZE - x)
            if start + SIZE - x - w < lengths[0] // 2:
                w = start + SIZE - x
            b = base + rng.uniform(-spread, spread)
            _piece(out, rng, x, y, w, h, b, step=step, worn=True, pits=4, chip=0.6, crack=0.3)
            x += w
        y += h
    return _grain(out, rng, 0.024)


def boards(seed, *, width=(18, 28), base=0.5, spread=0.1, step=0.07):
    """Upright boards, a dark gap between them, the grain running up each
    in long streaks, a knot or two, a nail head at the rails."""
    rng = np.random.default_rng(seed)
    out = np.zeros((SIZE, SIZE))
    x = 0
    widths = []
    while x < SIZE:
        w = int(rng.integers(width[0], width[1] + 1))
        widths.append(w)
        x += w
    widths[-1] -= x - SIZE
    if widths[-1] < width[0] // 2:
        widths[-2] += widths.pop()
    x = 0
    for w in widths:
        b = base + rng.uniform(-spread, spread)
        fw = w - 2
        streak = _smooth(rng, SIZE, fw, 3)[:, :] * 0.3 + _smooth(rng, SIZE, fw, 1)[:, :] * 0.0
        col = _smooth(np.random.default_rng(int(rng.integers(1 << 30))), 1, fw, 2)[0]
        face = b + np.round((streak * 0.6 + col[None, :] * 0.8) * 2) / 2 * step
        face[:, 0] = b + 1.5 * step
        face[:, -1] = b - 1.5 * step
        for _ in range(rng.integers(0, 3)):
            ky, kx = int(rng.integers(4, SIZE - 8)), int(rng.integers(2, max(3, fw - 4)))
            face[ky : ky + 4, kx : kx + 3] = b - 2 * step
            face[ky + 1 : ky + 3, kx + 1] = b - 3 * step
        for ry in (20, 148):
            face[ry : ry + 2, fw // 2 - 1 : fw // 2 + 1] = b - 3 * step
            face[ry, fw // 2 - 1] = b + 2 * step
        xs = (x + np.arange(w)) % SIZE
        out[:, xs] = 0.04
        out[:, xs[:fw]] = face
        x += w
    return _grain(out, rng, 0.02)


def plates(seed, *, size=64, base=0.5, spread=0.1, step=0.07):
    """Riveted plates on a square grid, each its own tone, a rivet at each
    corner, a lit upper edge and a shaded lower one."""
    rng = np.random.default_rng(seed)
    out = np.zeros((SIZE, SIZE))
    for y in range(0, SIZE, size):
        off = size // 2 if (y // size) % 2 else 0
        for x in range(0, SIZE, size):
            b = base + rng.uniform(-spread, spread)
            _piece(out, rng, x + off, y, size, size, b, step=step, pits=2, chip=0.2, crack=0.0)
            for ry, rx in ((5, 5), (5, size - 9), (size - 9, 5), (size - 9, size - 9)):
                yy, xx = (y + ry) % SIZE, (x + off + rx) % SIZE
                out[yy, xx] = b + 3 * step
                out[(yy + 1) % SIZE, xx] = b - 2 * step
                out[yy, (xx + 1) % SIZE] = b - 1 * step
                out[(yy + 1) % SIZE, (xx + 1) % SIZE] = b - 3 * step
    return _grain(out, rng, 0.02)
