#!/usr/bin/env python3
"""The tombs' own stone, drawn texel by texel.

    python3 tools/make_tombs_stage.py [--preview DIR]

The sealed royal tombs are laid here block by block, at 128 texels a
metre, with the crypt's mason (tools/make_crypt_stage.py: its `stone`,
`courses`, `arch` and `dressed`, which draw every block with a lit arris
along its top and left end, a shaded foot and right end, a face in two or
three flat planes, chips, cracks and pits) but in the tombs' own colours:
a sandstone ramp of twelve (`SANDSTONE`: warm umber joints that reach
near-black, shade that turns red-brown as it darkens, a sand of low
saturation in the middle values, a pale dry cream at the top) and a
terracotta one a shade redder for the floor's flags (`TERRACOTTA`). The
fire is the only warm, saturated colour in the place; the stone takes it.
The one gilded note is the thin gilt line round a carved panel
(`GILT`). Nothing is filtered, scaled or dithered. It writes, under
crates/zrpg/assets/stages/desert-life-sanctuary/:

    wall.png       256 x 128   large coursed ashlar, two metres of it: a
                               course hidden behind the cornice, a shallow
                               course under it and two great ones down to
                               the skirting's top (`COURSES`: their bed
                               joints lie on the cornice's soffit and the
                               skirting's top, so the trims sit on joints,
                               and on the sill and head of an offering
                               niche, `depth.rs`), and a last course behind
                               the skirting; blocks half a metre and more
                               long, their end joints broken course on
                               course; the shallow course is a carved band
                               (`frieze`), a register of signs between two
                               ruled lines, running on round every room
    ground.png     256 x 256   terracotta flags on a grid of a quarter
                               metre, two metres square: squares and
                               oblongs of one to three units, each its own
                               value, worn pale in its middle, chipped and
                               cracked, the joints dark
    ceiling.png    256 x 256   slabs of the same sandstone laid across
                               the lane in courses of a quarter metre,
                               darker than the walls
    structure.png  256 x 256   dressed sandstone for the trims, lintels,
                               piers and posts, at twice the texels (the
                               crypt's mason's `dressed`): its course under
                               V 0.5 (`MEMBER_BAND`) is what a member shows
    detail.png     128 x 128   a cell of the wall with a carved panel set
                               into its two great courses, under the band
                               (`PANEL`): a slab of the same stone with a
                               raised border
                               edged in worn gilt, a sun disc in its head
                               and under it registers of glyphs worn past
                               reading
    arch.png       128 x 128   the stairs' arch: the wall, its doorway
                               ringed by jamb blocks and voussoirs

The output is deterministic: a second run changes nothing. Requires NumPy
and Pillow. The table in crates/zrpg/src/stage_kits.rs is written by
tools/make_stage_kits.py, which knows this stage's files are made here and
reads its trims' band from `OWN_BAND`.
"""
from __future__ import annotations

import argparse
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_crypt_stage as mason  # noqa: E402
import make_stage_kits as kits  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/zrpg/assets/stages/desert-life-sanctuary"
PX = 128

# The tombs' sandstone, dark to light: umber joints near black, shade that
# turns red-brown, sand of low saturation, a dry cream at the top.
SANDSTONE = np.array(
    [
        (12, 8, 7),
        (25, 17, 13),
        (41, 28, 21),
        (59, 42, 31),
        (78, 59, 44),
        (97, 77, 58),
        (116, 95, 73),
        (135, 114, 89),
        (154, 134, 106),
        (173, 154, 124),
        (193, 175, 145),
        (214, 198, 168),
    ],
    dtype=np.uint8,
)
# The floor's terracotta: the same values, a shade redder.
TERRACOTTA = np.array(
    [
        (12, 7, 6),
        (26, 16, 12),
        (43, 27, 20),
        (62, 39, 29),
        (82, 53, 40),
        (101, 68, 52),
        (120, 85, 66),
        (139, 102, 80),
        (157, 120, 96),
        (175, 139, 113),
        (194, 160, 133),
        (213, 182, 155),
    ],
    dtype=np.uint8,
)
# Worn gilt, dark to light: what is left of the gold leaf on a panel's
# border, dulled, a step off the stone round it.
GILT = np.array([(70, 50, 22), (112, 84, 38), (150, 118, 56), (186, 154, 84)], dtype=np.uint8)
assert len(SANDSTONE) == len(TERRACOTTA) == len(mason.RAMP)

# The wall's courses from the top of its metre: one behind the cornice
# (its bed joint the cornice's soffit, 0.86), a shallow course, two great
# ones, and one behind the skirting (the last great course's bed is the
# skirting's top, 0.085). The beds between, at 0.6875 and 0.383, are an
# offering niche's head and sill (`depth.rs`, the tombs' `recess_size`).
COURSES = (18, 22, 39, 39, 10)
# The texel rows the two datums fall in: the beds lie on them.
CORNICE_ROW = int(PX * (1 - 0.86))
SKIRT_ROW = int(PX * (1 - 0.085))
assert COURSES[0] - 1 == CORNICE_ROW and sum(COURSES[:4]) - 1 == SKIRT_ROW, "the beds meet the trims"
WALL_VALUES = ((5, 0.2), (6, 0.4), (7, 0.3), (8, 0.1))
# The band of the dressed stone the trims and members show.
MEMBER_BAND = kits.OWN_BAND["desert-life-sanctuary"]
assert MEMBER_BAND == mason.MEMBER_BAND, "the mason's dressed stone puts its member course there"
# The carved panel in a cell of wall (`detail.png`): the columns of its
# joints either side, the rows of the bed joints over and under it (it
# fills the two great courses; the carved band runs on over it).
PANEL = (27, sum(COURSES[:2]) - 1, 100, SKIRT_ROW)
PANEL_TONE = 7
PANEL_BORDER = 6


def drawn(ramp: np.ndarray, fn, *args):
    """Run one of the mason's drawings in `ramp`'s colours."""
    keep = mason.RAMP
    mason.RAMP = ramp
    try:
        return fn(*args)
    finally:
        mason.RAMP = keep


def wall_sheet() -> mason.Sheet:
    """Large coursed ashlar, two metres of it (`COURSES`)."""
    s = mason.Sheet(2 * PX, PX, 7103)
    mason.courses(s, COURSES, 44, 92, WALL_VALUES, foot=0.7, crack=0.18, chip=0.5, pits=3)
    # A few runs of grime from joints (soot and old seepage), faint.
    mason.damp(s, 5, 22)
    grain(s, 0.07)
    frieze(s)
    return s


def grain(s: mason.Sheet, share: float) -> None:
    """The sandstone's grain: dabs of two texels (side by side, or one over
    the other) a tone darker or lighter than the face they lie on, over
    `share` of it, never on a joint or touching one, never a single speck.
    A block's face then reads as stone at the game's size, not as a flat
    board."""
    rng = s.rng
    near_joint = s.joint.copy()
    for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        near_joint |= np.roll(np.roll(s.joint, dy, 0), dx, 1)
    count = int(s.w * s.h * share / 2)
    for _ in range(count):
        x, y = int(rng.integers(0, s.w)), int(rng.integers(0, s.h))
        dx, dy = (1, 0) if rng.random() < 0.7 else (0, 1)
        if near_joint[y % s.h, x % s.w] or near_joint[(y + dy) % s.h, (x + dx) % s.w]:
            continue
        step = -1 if rng.random() < 0.6 else 1
        for xx, yy in ((x, y), (x + dx, y + dy)):
            s.put(xx, yy, s.get(xx, yy) + step)


def frieze(s: mason.Sheet) -> None:
    """The shallow course under the cornice is a carved band (`COURSES[1]`):
    between two ruled lines, a register of signs cut a tone or two into its
    blocks, short uprights, bars, hooks and open boxes, worn away here and
    there, never across a joint. It runs on round the room at eye level,
    the same band on every wall."""
    rng = s.rng
    top = COURSES[0]
    rows = COURSES[1]
    field = s.t.copy()
    cut = np.zeros_like(s.joint)
    faint = np.zeros_like(s.joint)
    # The ruled lines: three texels in from the course's arris and foot.
    for y in (top + 3, top + rows - 5):
        for x in range(s.w):
            if rng.random() < 0.9:
                faint[y, x] = True
    # The signs between them.
    y0, tall = top + 6, rows - 12
    x = int(rng.integers(0, 4))
    while x < s.w - 4:
        wide = int(rng.choice([2, 3, 3, 4]))
        roll = rng.random()
        if roll < 0.8:
            target = cut if roll < 0.55 else faint
            shape = int(rng.integers(0, 5))
            h = tall if shape != 4 else tall - 3
            for dy in range(h):
                for dx in range(wide):
                    edge = dy in (0, h - 1) or dx in (0, wide - 1)
                    on = (
                        (shape == 0 and dx == wide // 2)
                        or (shape == 1 and (dx == 0 or dy == h - 1))
                        or (shape == 2 and edge)
                        or (shape == 3 and (dy == h // 2 or dx == 0))
                        or (shape == 4 and (dy == 0 or dx == wide - 1))
                    )
                    if on:
                        target[y0 + dy, x + dx] = True
        x += wide + int(rng.choice([2, 2, 3]))
    cut &= ~s.joint
    faint &= ~s.joint & ~cut
    mason.incise(s, cut, field, 2)
    for y, x_ in zip(*np.nonzero(faint)):
        s.put(x_, y, field[y, x_] - 1)


def ground() -> np.ndarray:
    """Flags on a quarter-metre grid, two metres square: squares and
    oblongs of one to three units, laid so no four meet at a point more
    than seldom, each its own value, worn pale in its middle."""
    n, unit = 2 * PX, PX // 4
    cells = n // unit
    s = mason.Sheet(n, n, 7207)
    rng = s.rng
    taken = np.zeros((cells, cells), dtype=bool)
    sizes = [((2, 2), 5.0), ((2, 1), 3.0), ((1, 2), 3.0), ((3, 2), 2.0), ((2, 3), 2.0), ((1, 1), 1.0), ((3, 1), 0.6), ((1, 3), 0.6)]
    weights = np.array([w for _, w in sizes])
    weights = weights / weights.sum()
    tones = (3, 4, 5, 5, 6, 6, 7, 8)
    for cy in range(cells):
        for cx in range(cells):
            if taken[cy, cx]:
                continue
            for _ in range(40):
                (w, h), _ = sizes[int(rng.choice(len(sizes), p=weights))]
                # A slab wraps round the sheet's edge as the floor does.
                ys = [(cy + j) % cells for j in range(h)]
                xs = [(cx + i) % cells for i in range(w)]
                if not taken[np.ix_(ys, xs)].any():
                    break
            else:
                w, h = 1, 1
                ys, xs = [cy], [cx]
            taken[np.ix_(ys, xs)] = True
            base = int(rng.choice(tones))
            mason.stone(s, cx * unit, cy * unit, w * unit, h * unit, base, worn=1.0, foot=0.9, crack=0.3, chip=0.6, pits=4)
    grain(s, 0.05)
    # Laid half a unit off the cells, so no joint runs down the middle or
    # along the edge of a cell, straight down the line of sight.
    return np.roll(TERRACOTTA[np.clip(s.t, 0, len(TERRACOTTA) - 1)], (unit // 2, unit // 2), (0, 1))


def ceiling() -> np.ndarray:
    """Slabs laid across the lane, two metres square: eight courses of a
    quarter metre, slabs half a metre to a metre long, darker than the
    walls, each its own value."""
    s = mason.Sheet(2 * PX, 2 * PX, 7309)
    mason.courses(s, (32,) * 8, 60, 120, ((3, 0.3), (4, 0.4), (5, 0.3)), foot=0.8, crack=0.25, chip=0.4, pits=3, planes=0.8)
    grain(s, 0.05)
    # Off the cells' middles and edges, as the flags are.
    return np.roll(SANDSTONE[np.clip(s.t, 0, len(SANDSTONE) - 1)], (24, 40), (0, 1))


def panel(wall_s: mason.Sheet) -> np.ndarray:
    """A cell of wall with a carved slab set into its two great courses
    (`detail.png`): the wall's first metre, so its courses run on from the
    faces either side, those courses relaid about one slab that fills
    them, joint for joint (`PANEL`). The slab has a raised border edged in
    worn gilt (its inner edge shaded along the top and left, where it
    overhangs the light, lit along the bottom and right), a sun disc cut in
    its head, and under it registers of glyphs worn past reading, fainter
    toward the middle where hands have worn it."""
    s = mason.Sheet(PX, PX, 7411)
    s.t[:] = wall_s.t[:, :PX]
    s.joint[:] = wall_s.joint[:, :PX]
    rng = s.rng
    x0, y0, x1, y1 = PANEL
    tones = [v for v, _ in WALL_VALUES]
    shares = np.array([p for _, p in WALL_VALUES])
    shares = shares / shares.sum()
    y = y0 + 1
    for h in COURSES[2:4]:
        for a, b in ((0, x0), (x1, PX - 1)):
            mason.stone(s, a + 1, y, b - a, h, int(rng.choice(tones, p=shares)), foot=0.7)
        for yy in range(y, y + h):
            s.cut(0, yy, mason.CROSS if yy == y + h - 1 else mason.JOINT)
        y += h
    base = PANEL_TONE
    mason.stone(s, x0 + 1, y0 + 1, x1 - x0, y1 - y0, base, planes=0.5, crack=0.5, chip=0.7, pits=3)
    fx0, fy0, fx1, fy1 = x0 + 1, y0 + 1, x1 - 2, y1 - 2
    b = PANEL_BORDER
    X0, Y0, X1, Y1 = fx0 + b, fy0 + b, fx1 - b, fy1 - b
    face = s.t.copy()
    for yy in range(Y0, Y1 + 1):
        for xx in range(X0, X1 + 1):
            s.put(xx, yy, face[yy, xx] - 1)
    field = s.t.copy()
    shadow = mason.smooth(rng, X1 - X0 + 1, Y1 - Y0 + 1, 6) > -0.2
    for xx in range(X0, X1 + 1):
        s.put(xx, Y0, base - 3)
        if shadow[1, xx - X0]:
            s.put(xx, Y0 + 1, min(field[Y0 + 1, xx], base - 2))
        s.put(xx, Y1, base + 1)
    for yy in range(Y0, Y1 + 1):
        s.put(X0, yy, base - 3)
        if shadow[yy - Y0, 1]:
            s.put(X0 + 1, yy, min(field[yy, X0 + 1], base - 2))
        if yy > Y0:
            s.put(X1, yy, base)
    field = s.t.copy()
    # The gilt: a line along the border's middle, worn through in places.
    gilt = np.full((PX, PX), -1, dtype=np.int64)
    gx0, gy0, gx1, gy1 = fx0 + b // 2, fy0 + b // 2, fx1 - b // 2, fy1 - b // 2
    wear = mason.smooth(rng, PX, PX, 5)
    for xx in range(gx0, gx1 + 1):
        for yy, lit in ((gy0, 2), (gy1, 1)):
            if wear[yy, xx] > -0.45:
                gilt[yy, xx] = lit + (1 if wear[yy, xx] > 0.35 else 0)
    for yy in range(gy0, gy1 + 1):
        for xx, lit in ((gx0, 2), (gx1, 1)):
            if wear[yy, xx] > -0.45:
                gilt[yy, xx] = lit + (1 if wear[yy, xx] > 0.35 else 0)
    cut = np.zeros((PX, PX), dtype=bool)
    # A sun disc in the head of the field: a ring and a boss.
    cx, cy = (X0 + X1) / 2, Y0 + 10.5
    yy, xx = np.mgrid[0:PX, 0:PX] + 0.5
    r = np.hypot(xx - cx, yy - cy)
    cut |= (r > 5.2) & (r < 6.6)
    cut |= r < 2.2
    # Rays either side, short level strokes.
    for side in (-1, 1):
        for k, ry in enumerate((-3, 0, 3)):
            x_a = int(cx + side * 9)
            for i in range(6 - abs(k - 1) * 2):
                cut[int(cy + ry), x_a + side * i] = True
    mason.incise(s, cut, field, 3)
    # Registers of glyphs under it: a ruled line, then short signs, worn.
    cut[:] = False
    faint = np.zeros((PX, PX), dtype=bool)
    mid_x, mid_y = (X0 + X1) / 2, (Y0 + Y1) / 2
    first = int(cy + 11)
    for i in range(6):
        ly = first + 8 * i
        if ly + 5 > Y1 - 3:
            break
        for xx_ in range(X0 + 4, X1 - 3):
            if rng.random() < 0.85:
                faint[ly - 2, xx_] = True
        x = X0 + 5
        while x < X1 - 6:
            wide = int(rng.choice([2, 2, 3, 3, 4]))
            tall = int(rng.choice([3, 4, 4, 5]))
            near = 1.0 - min(1.0, math.hypot((x - mid_x) / (X1 - X0), (ly - mid_y) / (Y1 - Y0)) * 2.2)
            roll = rng.random()
            if roll > 0.25 + 0.45 * near:
                shape = int(rng.integers(0, 4))
                rows = range(ly, ly + tall)
                target = faint if roll < 0.4 + 0.45 * near else cut
                for ry in rows:
                    for rx in range(x, x + wide):
                        edge = ry in (ly, ly + tall - 1) or rx in (x, x + wide - 1)
                        if shape == 0 and (rx == x or ry == ly + tall - 1):
                            target[ry, rx] = True
                        elif shape == 1 and rx == x + wide // 2:
                            target[ry, rx] = True
                        elif shape == 2 and edge and (rx + ry) % 2 == 0:
                            target[ry, rx] = True
                        elif shape == 3 and ry == ly + tall // 2:
                            target[ry, rx] = True
            x += wide + 2
    mason.incise(s, cut, field, 2)
    for gy, gx in zip(*np.nonzero(faint)):
        s.put(gx, gy, field[gy, gx] - 1)
    out = SANDSTONE[np.clip(s.t, 0, len(SANDSTONE) - 1)]
    on = gilt >= 0
    out[on] = GILT[np.clip(gilt[on], 0, len(GILT) - 1)]
    return out


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    stone_wall = wall_sheet()
    wall_px = SANDSTONE[np.clip(stone_wall.t, 0, len(SANDSTONE) - 1)]
    out = {
        "wall": wall_px,
        "ground": ground(),
        "ceiling": ceiling(),
        "structure": drawn(SANDSTONE, mason.dressed),
        "detail": panel(stone_wall),
        "arch": drawn(SANDSTONE, mason.arch, wall_px[:, :PX]),
    }
    for name, pixels in out.items():
        kits.save_png(Image.fromarray(pixels), OUT / f"{name}.png")
        lum = kits.luminance(pixels.astype(float))
        print(f"{name:10s} {pixels.shape[1]} x {pixels.shape[0]}  luminance {lum:.3f}  noise {kits.noise(pixels.astype(float)):.3f}  colours {len(np.unique(pixels.reshape(-1, 3), axis=0))}")
        if a.preview:
            a.preview.mkdir(parents=True, exist_ok=True)
            tiled = np.tile(pixels, (2, 2, 1))
            Image.fromarray(tiled).resize((tiled.shape[1] * 3, tiled.shape[0] * 3), Image.NEAREST).save(a.preview / f"{name}.png")


if __name__ == "__main__":
    main()
