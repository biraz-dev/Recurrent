#!/usr/bin/env python3
"""Draw the great wheel that hangs in the dream rooms' sky (`dream_sky.rs`).

The wheel is drawn texel by texel at about the size it is seen (a texel to
a pixel of the 320 x 240 picture, the wheel some 28 degrees across), so its
rings and marks land on whole pixels and stay crisp:

- a core, a small bright disc, ringed;
- eight spokes out to an inner ring, a bead on each;
- a band of marks between two rings: small invented signs, none of them a
  letter of any script, each drawn from a few strokes on a 3 x 5 grid;
- an outer ring with ticks, long and short, and round it twelve small
  discs, each lit a little more than the last, as a moon waxes and wanes;
- thin rays beyond, every other texel (the glow round it is the sky's);
- threads of light dripping down from the lower rim, beads along them,
  thinning out (by the 4 x 4 ordered dither) as they fall.

It is written in values, not colours: the game tints it with the light of
the room you are in. Alpha is all or nothing, never a soft edge.

    python3 tools/make_dream_sky.py

writes crates/zrpg/assets/dream/sky/wheel.png. Standard library, NumPy and
Pillow; seeded, so a second run draws the same wheel.
"""
from __future__ import annotations

import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/zrpg/assets/dream/sky/wheel.png"

# Canvas: the wheel's square, and the threads below it.
SIDE = 144
DRIP = 96
W, H = SIDE, SIDE + DRIP
C = (SIDE - 1) / 2.0
# Values: the core, the lines, what is set back, the halo.
CORE, LINE, BACK, HALO = 1.0, 0.84, 0.64, 0.46

BAYER = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16.0


def draw():
    rng = np.random.default_rng(1913)
    value = np.zeros((H, W))
    yy, xx = np.mgrid[0:H, 0:W]
    dx, dy = xx - C, yy - C
    r = np.hypot(dx, dy)
    ang = np.arctan2(dy, dx)

    def put(mask, v):
        value[mask] = np.maximum(value[mask], v)

    def ring(radius, v, width=0.5):
        put(np.abs(r - radius) <= width, v)

    def dot(x, y, v, rad=0.0):
        xi, yi = int(round(x)), int(round(y))
        if rad <= 0:
            if 0 <= xi < W and 0 <= yi < H:
                value[yi, xi] = max(value[yi, xi], v)
            return
        put((xx - x) ** 2 + (yy - y) ** 2 <= rad * rad, v)

    def line(r0, r1, a, v, every=1):
        n = int((r1 - r0) * 2) + 1
        for k in range(n):
            rr = r0 + (r1 - r0) * k / max(n - 1, 1)
            x, y = C + rr * math.cos(a), C + rr * math.sin(a)
            if every > 1 and int(round(rr)) % every:
                continue
            dot(x, y, v)

    # (The glow round it is the sky's own: its bands bend into rings round
    # the wheel, `dream_sky.wgsl`.)
    # Rays, every other texel, at sixteen bearings and a few between.
    for k in range(16):
        a = k * math.tau / 16 + math.tau / 32
        line(60, 71, a, BACK if k % 2 else LINE, every=2)
    for k in range(8):
        a = k * math.tau / 8
        line(63, 71, a, HALO, every=2)
    # The core.
    put(r <= 4.2, CORE)
    ring(6.5, LINE)
    ring(12, LINE)
    # Spokes, with a bead on each.
    for k in range(8):
        a = k * math.tau / 8
        line(7, 24, a, BACK if k % 2 else LINE)
        dot(C + 17 * math.cos(a), C + 17 * math.sin(a), CORE if k % 2 == 0 else LINE, 1.0)
    ring(24, LINE)
    ring(34, LINE)
    # The band of marks: invented signs, each a few strokes on a 3 x 5 grid.
    signs = 18
    for k in range(signs):
        a = k * math.tau / signs - math.pi / 2
        sx, sy = C + 29 * math.cos(a), C + 29 * math.sin(a)
        grid = np.zeros((5, 3), bool)
        grid[:, 1] = True  # a stem
        for _ in range(int(rng.integers(1, 4))):
            kind = int(rng.integers(0, 4))
            row = int(rng.integers(0, 5))
            if kind == 0:
                grid[row, :] = True  # a bar across
            elif kind == 1:
                side = int(rng.choice([0, 2]))
                grid[row : row + 2, side] = True  # a hook
            elif kind == 2:
                grid[row, 0] = grid[min(row + 1, 4), 2] = True  # a slant
            else:
                grid[0, 0] = grid[0, 2] = True  # forks
        if rng.random() < 0.3:
            grid[2, 1] = False  # a broken stem
        for gy in range(5):
            for gx in range(3):
                if grid[gy, gx]:
                    dot(sx - 1 + gx, sy - 2 + gy, LINE)
    # The outer ring, doubled, and its ticks.
    ring(42, LINE)
    ring(45, BACK)
    for k in range(48):
        a = k * math.tau / 48
        line(45, 48 if k % 4 == 0 else 46.5, a, LINE if k % 4 == 0 else BACK)
    # Twelve small discs round it, waxing and waning.
    for k in range(12):
        a = k * math.tau / 12 - math.pi / 2
        mx, my = C + 54 * math.cos(a), C + 54 * math.sin(a)
        put((xx - mx) ** 2 + (yy - my) ** 2 <= 3.3**2, BACK)
        # The lit part: a disc offset by the phase.
        phase = math.cos(k * math.tau / 12)
        put(((xx - mx - 2.4 * phase) ** 2 + (yy - my) ** 2 <= 2.6**2)
            & ((xx - mx) ** 2 + (yy - my) ** 2 <= 3.3**2), CORE)
    # Threads of light dripping from the lower rim.
    for k in range(9):
        a = math.pi / 2 + (k - 4) * 0.2 + float(rng.uniform(-0.05, 0.05))
        x = int(round(C + 45 * math.cos(a)))
        y0 = int(round(C + 45 * math.sin(a))) + 1
        length = int(rng.integers(40, DRIP + SIDE - y0 - 2))
        bead = int(rng.integers(6, 14))
        for j in range(length):
            y = y0 + j
            fall = j / length
            # Thinning out as it falls: the dither takes more of it.
            if BAYER[y % 4, x % 4] < fall * 0.95:
                continue
            value[y, x] = max(value[y, x], LINE if fall < 0.5 else BACK)
            if j % bead == bead - 1 and fall < 0.8:
                dot(x, y, CORE)
                dot(x - 1, y, BACK)
                dot(x + 1, y, BACK)
    alpha = (value > 0).astype(np.uint8) * 255
    # A warm white, cooler where it is set back: a little hue in the values.
    rgb = np.stack([value, value * 0.97, value * (0.9 + 0.1 * (value < LINE))], axis=-1)
    return np.dstack([(np.clip(rgb, 0, 1) * 255).round().astype(np.uint8), alpha])


def main():
    OUT.parent.mkdir(parents=True, exist_ok=True)
    Image.fromarray(draw(), "RGBA").save(OUT, optimize=True)
    print(f"{OUT.relative_to(ROOT)}: {W} x {H}")


if __name__ == "__main__":
    main()
