"""Grain for stone drawn texel by texel (tools/make_haunted_stage.py,
tools/make_crypt_stage.py).

A stone's face is laid in a few tones of its place's ramp: its own value,
its lit arris and shaded foot, its planes, its cracks and pits. Seen whole
at 320 x 240 that reads as clean, smooth shapes. What the grain adds is
what a painter's last pass puts on a block, texel by texel: speckle and
pits a texel or two across, mottling in clusters of two or three, a few
bright flecks, sometimes faint bedding along the course, and small shifts
of hue from texel to texel, all in half steps of the place's own ramp (a
half step is the colour halfway between two neighbouring tones of it) and
its warmer and colder twins. No new hues, and each block keeps its value:
its grain is balanced about nought, so a block is as light as before, only
no longer a flat fill.

Every block has a grain of its own (how much speckle, how coarse its
mottle, how pitted, whether it is bedded), so neighbours differ in grain
as well as in value. A face's arrises and feet take only a sparse grain,
so the edges that tell the blocks apart stay crisp; joints take none.

All of it comes from the generator passed in, so a second run draws the
same grain.
"""
from __future__ import annotations

import numpy as np


def fine_ramp(ramp) -> np.ndarray:
    """A ramp in half steps: each tone, and between each two the colour
    halfway between them (uint8, 2 n - 1 entries; tone k is entry 2 k)."""
    a = np.asarray(ramp, dtype=np.float64)
    out = np.empty((2 * len(a) - 1, 3))
    out[0::2] = a
    out[1::2] = (a[:-1] + a[1:]) / 2
    return np.round(out).astype(np.uint8)


def _cells(rng: np.random.Generator, h: int, w: int, cy: float, cx: float) -> np.ndarray:
    """Value noise, -1 to 1, on a grid `cy` by `cx` texels, joined by
    straight lines (blots a texel or three across, not soft blends)."""
    gh, gw = int(h / cy) + 3, int(w / cx) + 3
    grid = rng.random((gh, gw)) * 2 - 1
    ys = np.arange(h)[:, None] / cy + rng.random()
    xs = np.arange(w)[None, :] / cx + rng.random()
    y0, x0 = ys.astype(int), xs.astype(int)
    fy, fx = ys - y0, xs - x0
    a = grid[y0, x0] * (1 - fx) + grid[y0, x0 + 1] * fx
    b = grid[y0 + 1, x0] * (1 - fx) + grid[y0 + 1, x0 + 1] * fx
    return a * (1 - fy) + b * fy


# A half step's ratio in linear light, about, on these places' ramps (a
# tone is some 1.4 times the light of the one under it).
HALF_STEP = 1.18


def balance(rng: np.random.Generator, v: np.ndarray) -> None:
    """Move mild texels of grain `v` (in place) a half step at a time until
    its light is balanced about nought: in linear light, as the eye and the
    renderer add it, a pit takes more half steps than a fleck gives."""
    flat = v.reshape(-1)
    total = float((HALF_STEP ** flat.astype(float) - 1).sum())
    for i in rng.permutation(flat.size):
        if abs(total) < 0.1:
            break
        sign = -1 if total > 0 else 1
        if abs(flat[i]) <= 1 and abs(flat[i] + sign) <= 1:
            total += HALF_STEP ** (flat[i] + sign) - HALF_STEP ** flat[i]
            flat[i] += sign


def block(rng: np.random.Generator, h: int, w: int, *, scale: int = 1, amount: float = 1.0) -> tuple[np.ndarray, np.ndarray]:
    """The grain of one block's face, h by w texels: (value, hue), each an
    int array. Value is in half steps of the ramp (-5 to +3), balanced
    about nought; hue is -1 (a texel of the colder twin), 0 or +1 (the
    warmer). `scale` 2 for stone drawn at twice the texels a metre (its
    grain two texels a grain, as the rest's is one), or for a floor or a
    vault, seen aslant and so mostly far off. `amount` scales how much of
    the face takes grain."""
    if scale > 1:
        hh, ww = -(-h // scale), -(-w // scale)
        v, c = block(rng, hh, ww, amount=amount)
        v = np.kron(v, np.ones((scale, scale), dtype=np.int64))[:h, :w]
        c = np.kron(c, np.ones((scale, scale), dtype=np.int64))[:h, :w]
        # And a finer speckle over it, a texel at a time, sparser.
        fine = rng.random((h, w))
        v = v + (fine < 0.14 * amount).astype(np.int64) - (fine > 1 - 0.14 * amount).astype(np.int64)
        v = np.clip(v, -5, 3)
        balance(rng, v)
        return v, c
    if h <= 0 or w <= 0:
        return np.zeros((max(h, 0), max(w, 0)), dtype=np.int64), np.zeros((max(h, 0), max(w, 0)), dtype=np.int64)
    # This block's character: how much of each it has.
    speck = rng.uniform(0.32, 0.45) * amount
    mottle = rng.uniform(0.4, 0.75) * amount
    blots = rng.uniform(0.3, 0.6) * amount
    coarse = rng.uniform(1.4, 2.4)
    pits = rng.uniform(0.03, 0.07) * amount
    flecks = rng.uniform(0.008, 0.025) * amount
    scratches = rng.uniform(0.0, 1.0) * amount
    bedded = rng.random() < 0.35
    v = np.zeros((h, w), dtype=np.int64)
    # Mottle: clusters of a texel or three a half step lighter or darker,
    # and over them larger blots, three to six texels across.
    m = _cells(rng, h, w, coarse, coarse * rng.uniform(0.9, 1.5))
    v += (m > 1 - mottle).astype(np.int64) - (m < mottle - 1).astype(np.int64)
    big = rng.uniform(3.0, 5.5)
    m = _cells(rng, h, w, big, big * rng.uniform(1.0, 1.8))
    v += (m > 1 - blots).astype(np.int64) - (m < blots - 1).astype(np.int64)
    # Speckle: single texels a half step off, either way, a few a tone.
    r = rng.random((h, w))
    v += (r < speck).astype(np.int64) - (r > 1 - speck).astype(np.int64)
    v += (r < speck * 0.35).astype(np.int64) - (r > 1 - speck * 0.35).astype(np.int64)
    # And speckle two texels square, which still shows on stone seen far
    # off, where a texel's own speck is lost in the mean of its neighbours.
    two = np.kron(rng.random((-(-h // 2), -(-w // 2))), np.ones((2, 2)))[:h, :w]
    pair = rng.uniform(0.2, 0.3) * amount
    v += (two < pair).astype(np.int64) - (two > 1 - pair).astype(np.int64)
    # Bedding: faint streaks along the course.
    if bedded:
        b = _cells(rng, h, w, rng.uniform(1.2, 2.0), rng.uniform(5.0, 9.0))
        v += (b > 0.55).astype(np.int64) - (b < -0.55).astype(np.int64)
    v = np.clip(v, -2, 2)
    # Scratches: short dark strokes, two to four texels, level or slanting.
    for _ in range(int(rng.poisson(h * w / 160 * scratches))):
        x, y = int(rng.integers(0, w)), int(rng.integers(0, h))
        dx, dy = ((1, 0), (1, 1), (1, -1), (1, 0))[int(rng.integers(0, 4))]
        for _ in range(int(rng.integers(2, 5))):
            if 0 <= x < w and 0 <= y < h:
                v[y, x] = -2
            x, y = x + dx, y + (dy if rng.random() < 0.6 else 0)
    # Pits: a texel a tone and a half deep (now and then two and a half,
    # deep enough that a far mip keeps it as it keeps a joint), its lower
    # right lip catching the light.
    r = rng.random((h, w))
    pit = r < pits
    deep = rng.random((h, w)) < 0.4
    v = np.where(pit, np.where(deep, -5, -3), v)
    lip = np.zeros_like(pit)
    lip[1:, 1:] = pit[:-1, :-1]
    v = np.where(lip & ~pit & (rng.random((h, w)) < 0.6), np.maximum(v, 1), v)
    # Flecks: a bright grain here and there, a tone or more up.
    fleck = (rng.random((h, w)) < flecks) & ~pit
    v = np.where(fleck, np.where(rng.random((h, w)) < 0.4, 3, 2), v)
    # Balanced in light, so the block keeps its value: mild texels (a half
    # step off or none) moved a half step the other way, never past a half
    # step, until the light the grain adds is the light it takes.
    balance(rng, v)
    # Hue: clusters of texels a shade warmer or colder.
    hm = _cells(rng, h, w, rng.uniform(1.2, 2.2), rng.uniform(1.2, 2.2))
    share = rng.uniform(0.25, 0.45) * min(amount, 1.0)
    hue = (hm > 1 - share).astype(np.int64) - (hm < share - 1).astype(np.int64)
    return v, hue


def edge(rng: np.random.Generator, h: int, w: int, *, amount: float = 1.0) -> tuple[np.ndarray, np.ndarray]:
    """The sparse grain of an arris, a foot or a moulding: about a texel in
    four a half step off, now and then a shade warmer or colder."""
    r = rng.random((h, w))
    s = 0.12 * amount
    v = (r < s).astype(np.int64) - (r > 1 - s).astype(np.int64)
    balance(rng, v)
    q = rng.random((h, w))
    hue = (q < 0.12 * amount).astype(np.int64) - (q > 1 - 0.12 * amount).astype(np.int64)
    return v, hue


def face(rng: np.random.Generator, h: int, w: int, *, rim: int = 1, scale: int = 1, amount: float = 1.0) -> tuple[np.ndarray, np.ndarray]:
    """A block's face h by w: full grain inside, sparse grain on its
    outermost `rim` texels (its arrises, its foot, its ends)."""
    v, c = block(rng, h, w, scale=scale, amount=amount)
    ev, ec = edge(rng, h, w, amount=amount)
    ring = np.ones((h, w), dtype=bool)
    if h > 2 * rim and w > 2 * rim:
        ring[rim : h - rim, rim : w - rim] = False
    return np.where(ring, ev, v), np.where(ring, ec, c)
