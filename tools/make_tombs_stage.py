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

    wall.png       256 x 128   coursed ashlar, two metres of it: a course
                               hidden behind the cornice, a carved band
                               under it, four courses of a sixth of a
                               metre or so down to the skirting's top
                               (`COURSES`: their bed joints lie on the
                               cornice's soffit and the skirting's top, so
                               the trims sit on joints, and on the sill and
                               head of an offering niche, `depth.rs`), and
                               a last course behind the skirting; blocks a
                               quarter to half a metre long, their end
                               joints broken course on course, each drawn
                               by `ashlar` (a lit arris in runs, a shaded
                               foot and end, a face in flat planes, the
                               stone's bedding across it, honeycomb pits,
                               chips) and cut from one of three beds of
                               the quarry (`BEDS`: the main one, a greyer
                               and a rosier, the same values); the carved
                               band (`frieze`) is a rosette and three lotus
                               stems every quarter metre, cut clean
    ground.png     256 x 256   terracotta flags on a grid of a quarter
                               metre, two metres square: squares and
                               oblongs of one to three units, each its own
                               value, worn pale in its middle, its bedding
                               across it, pitted, chipped and cracked, the
                               joints dark
    ceiling.png    256 x 256   slabs of the same sandstone laid across
                               the lane in courses of a quarter metre,
                               a row of five-pointed stars cut into each,
                               most with a little worn gilt left in them
    structure.png  256 x 256   dressed sandstone for the trims, lintels,
                               piers and posts, at twice the texels, drawn
                               as the wall's blocks are: its course under
                               V 0.5 (`MEMBER_BAND`) is what a member
                               shows, its end joints at the heights of the
                               wall's bed joints (`DRUM_ENDS`), so a pier's
                               drums are coursed with the wall beside it
    detail.png     128 x 128   a cell of the wall with a carved panel set
                               into its four courses, under the band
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

# Two other beds of the same quarry, for a block in seven each: one a
# little greyer and cooler, one a little rosier. Same values; the stone
# differs by bed as real sandstone does, never by a separate hue.
GREY_BED = np.array([(int(r * 0.97 + 2), int(g * 0.99 + 2), int(b * 1.04 + 3)) for r, g, b in SANDSTONE], dtype=np.uint8)
ROSE_BED = np.array([(min(255, int(r * 1.02 + 1)), int(g * 0.975), int(b * 0.955)) for r, g, b in SANDSTONE], dtype=np.uint8)
BEDS = (SANDSTONE, GREY_BED, ROSE_BED)
BED_SHARES = np.array([0.72, 0.14, 0.14])

# The wall's courses from the top of its metre: one behind the cornice
# (its bed joint the cornice's soffit, 0.86), a shallow carved band, four
# courses of a sixth of a metre or so, and one behind the skirting (the
# last course's bed is the skirting's top, 0.085). Two of the beds
# between, at 0.6875 and 0.383, are an offering niche's head and sill
# (`depth.rs`, the tombs' `recess_size`): stone you can count, block by
# block, at the game's size.
COURSES = (18, 22, 20, 19, 20, 19, 10)
# The texel rows the two datums fall in: the beds lie on them.
CORNICE_ROW = int(PX * (1 - 0.86))
SKIRT_ROW = int(PX * (1 - 0.085))
assert COURSES[0] - 1 == CORNICE_ROW and sum(COURSES[:-1]) - 1 == SKIRT_ROW, "the beds meet the trims"
assert sum(COURSES[:2]) == round(PX * (1 - 0.6875)) and sum(COURSES[:4]) == round(PX * (1 - 0.383)), "a niche's head and sill"
WALL_VALUES = ((4, 0.08), (5, 0.24), (6, 0.34), (7, 0.24), (8, 0.1))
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


def ashlar(
    s: mason.Sheet,
    x0: int,
    y0: int,
    w: int,
    h: int,
    base: int,
    *,
    worn: float = 0.0,
    strata: float = 1.0,
    pits: int = 4,
    chip: float = 0.5,
    crack: float = 0.15,
    t: int = 1,
) -> None:
    """One block of sandstone drawn as a painter places it, its upper left
    corner at (x0, y0), w by h with its joint (the last `t` rows and
    columns, near black): its top arris caught by the light two and three
    tones over its face, in runs; its left end a tone or two up; its foot
    and right end in shade, two down; its face in three or four flat
    planes, lighter toward the upper left (or, `worn`, a pale hollow worn
    in its middle, as a flag's is); the stone's bedding (`strata`) running
    across it in broken level lines, each a dark groove with a lit lip
    under it, wandering a texel; honeycomb pits weathered into it, clusters
    of two or three dark texels with a lit one under them; maybe a chipped
    corner and a crack. Every mark is two texels or more, never a speck."""
    rng = s.rng
    fw, fh = w - t, h - t
    for k in range(t):
        for x in range(w):
            s.cut(x0 + x, y0 + fh + k, mason.CROSS if x >= fw else mason.JOINT)
        for y in range(fh):
            s.cut(x0 + fw + k, y0 + y)
    # The face: planes of -2, -1, 0 and +1 about the block's value.
    n = mason.smooth(rng, fw, fh, 9 * t) * 0.7 + mason.smooth(rng, fw, fh, 4 * t) * 0.3
    v, u = np.mgrid[0:fh, 0:fw]
    u, v = u / max(fw - 1, 1), v / max(fh - 1, 1)
    if worn > 0:
        rim = np.minimum(np.minimum(u, 1 - u) * fw, np.minimum(v, 1 - v) * fh) / (0.5 * min(fw, fh))
        lean = (rim - 0.45) * 1.5 * worn
    else:
        lean = (1 - u) * 0.35 + (1 - v) * 0.9 - 0.75
    field = n * 0.9 + lean
    planes = np.select([field > 0.55, field > -0.05, field > -0.6], [1, 0, -1], -2)
    face = mason.settle(mason.settle(planes))
    tone = base + face
    # Bedding: broken level lines across the face, a dark groove with a
    # lit lip under it, each wandering a texel up or down along it.
    if fh > 9 * t and strata > 0:
        lines = int(rng.integers(1, 3 + int(fh / (12 * t)))) if rng.random() < strata else 0
        rows = sorted(rng.choice(np.arange(3 * t, fh - 4 * t), size=min(lines, max(fh - 7 * t, 1)), replace=False)) if lines else []
        for r0 in rows:
            r = int(r0)
            x = int(rng.integers(0, 4 * t))
            wobble = mason.smooth(rng, max(fw, 2), 1, 14 * t)[0]
            while x < fw - 2 * t:
                run = int(rng.integers(5, 18)) * t
                for i in range(run):
                    xx = x + i
                    if xx >= fw - 2 * t:
                        break
                    ry = r + int(round(wobble[xx] * 1.4))
                    if 2 * t <= ry < fh - 2 * t:
                        tone[ry, xx] = min(tone[ry, xx], base - 1) - (1 if rng.random() < 0.25 else 0)
                        tone[ry + 1, xx] = max(tone[ry + 1, xx], base + 1)
                x += run + int(rng.integers(3, 12)) * t
    # The arris and the shaded edges.
    def runs(length: int, share: float) -> np.ndarray:
        on = mason.smooth(rng, max(length, 2), 1, 4 * t)[0, :length] > 1 - 2 * share
        return on & (np.roll(on, 1) | np.roll(on, -1))

    hot = runs(fw, 0.45)
    second = runs(fw, 0.55)
    foot2 = runs(fw, 0.5)
    for x in range(fw):
        for k in range(t):
            tone[k, x] = base + (4 if hot[x] else 3)
            tone[fh - 1 - k, x] = base - 2
        if second[x] and fh > 6 * t:
            for k in range(t):
                tone[t + k, x] = max(tone[t + k, x], base + 2)
        if foot2[x] and fh > 8 * t:
            for k in range(t):
                tone[fh - 1 - t - k, x] = min(tone[fh - 1 - t - k, x], base - 1)
    for y in range(t, fh):
        for k in range(t):
            if y < fh - t:
                tone[y, k] = max(tone[y, k], base + 2 - k)
            tone[y, fw - 1 - k] = base - 2
    for y in range(fh):
        for x in range(fw):
            s.put(x0 + x, y0 + y, tone[y, x])
    # Rounded corners.
    for (cx, cy), p in (((0, 0), 0.6), ((fw - 1, fh - 1), 0.5), ((fw - 1, 0), 0.35), ((0, fh - 1), 0.35)):
        if rng.random() < p:
            for i in range(t):
                for j in range(t):
                    s.cut(x0 + cx + (i if cx == 0 else -i), y0 + cy + (j if cy == 0 else -j))
    # Honeycomb weathering: clusters of dark pits, each with a lit texel
    # under it, more of them low on a block.
    for _ in range(int(rng.integers(pits // 2, pits + 1))):
        if fw < 8 * t or fh < 7 * t:
            break
        x = int(rng.integers(2 * t, fw - 4 * t))
        y = int(rng.integers(3 * t, fh - 3 * t))
        shape = [(0, 0), (1, 0)] + ([(0, 1)] if rng.random() < 0.4 else []) + ([(2, 0)] if rng.random() < 0.3 else [])
        for dx, dy in shape:
            for i in range(t):
                for j in range(t):
                    s.put(x0 + x + dx * t + i, y0 + y + dy * t + j, base - 3)
        low = max(dy for _, dy in shape) + 1
        for dx, _ in shape[:2]:
            for i in range(t):
                s.put(x0 + x + dx * t + i, y0 + y + low * t, base + 1)
    # A chip off the top edge or a corner knocked off.
    if rng.random() < chip and fw > 12 * t and fh > 8 * t:
        if rng.random() < 0.5:
            cx = int(rng.integers(3 * t, fw - 7 * t))
            wide = int(rng.integers(3, 6)) * t
            deep = int(rng.integers(1, 3)) * t
            for i in range(wide):
                d = deep if 0 < i < wide - 1 else max(deep - t, t)
                for j in range(d):
                    s.cut(x0 + cx + i, y0 + j)
                s.put(x0 + cx + i, y0 + d, base + 3)
        else:
            size = int(rng.integers(2, 5)) * t
            for i in range(size):
                for j in range(size - i):
                    s.cut(x0 + fw - 1 - i, y0 + fh - 1 - j)
            for i in range(size + 1):
                x, y = x0 + fw - 1 - i, y0 + fh - 1 - (size - i)
                if x0 < x and y0 < y:
                    s.put(x, y, base - 3)
    # A crack: a dark line wandering down from the top, lit along its right.
    if rng.random() < crack and fw > 16 * t and fh > 10 * t:
        x, y = int(rng.integers(4 * t, fw - 4 * t)), t
        dx = int(rng.choice([-1, 1]))
        for _ in range(int(rng.integers(fh // 2, fh))):
            if not (t < x < fw - 2 * t and y < fh - 2 * t):
                break
            s.put(x0 + x, y0 + y, 1)
            if rng.random() < 0.7:
                s.put(x0 + x + 1, y0 + y, base + 1)
            r = rng.random()
            if r < 0.45:
                y += 1
            elif r < 0.8:
                x, y = x + dx, y + 1
            else:
                x += dx


def lay_courses(s: mason.Sheet, heights, lo: int, hi: int, values, *, ramps: mason.Sheet | None = None, t: int = 1, **how) -> None:
    """Lay the sheet in courses of the given heights from its top, blocks
    `lo` to `hi` long breaking joint course on course, each of a value
    drawn from `values` and seldom its neighbour's; `ramps` (if given)
    takes, for each block, which of the sandstone's beds it was cut from
    (`BEDS`)."""
    assert sum(heights) == s.h, (sum(heights), s.h)
    tones = [v for v, _ in values]
    shares = np.array([p for _, p in values])
    shares = shares / shares.sum()
    laid: list[list[int]] = []
    for i in range(len(heights)):
        avoid = list(laid[-1]) if laid else []
        if i == len(heights) - 1 and len(heights) > 1:
            avoid += laid[0]
        laid.append(mason.lay(s.rng, s.w, lo, hi, avoid, 6 * t))
    y = 0
    for h, ends in zip(heights, laid):
        ends = sorted(ends)
        last = None
        for i, e in enumerate(ends):
            nxt = ends[(i + 1) % len(ends)]
            w = (nxt - e - 1) % s.w + 1
            for _ in range(3):
                base = int(s.rng.choice(tones, p=shares))
                if base != last:
                    break
            last = base
            if ramps is not None:
                bed = int(s.rng.choice(len(BEDS), p=BED_SHARES))
                for yy in range(y, y + h):
                    for xx in range(e + 1, e + 1 + w):
                        ramps.t[yy % s.h, xx % s.w] = bed
            ashlar(s, e + 1, y, w, h, base, t=t, **how)
        y += h


def coloured(s: mason.Sheet, beds: mason.Sheet | None, ramp: np.ndarray = None) -> np.ndarray:
    """The sheet's tones in colour: each block in the ramp of the bed it
    was cut from (`BEDS`), or all in `ramp`."""
    t = np.clip(s.t, 0, len(SANDSTONE) - 1)
    if beds is None:
        return (SANDSTONE if ramp is None else ramp)[t]
    out = np.zeros(t.shape + (3,), dtype=np.uint8)
    for i, r in enumerate(BEDS):
        on = beds.t == i
        out[on] = r[t[on]]
    return out


def wall_sheet() -> tuple[mason.Sheet, mason.Sheet]:
    """Coursed ashlar, two metres of it (`COURSES`), and which bed of the
    quarry each block was cut from."""
    s = mason.Sheet(2 * PX, PX, 7103)
    beds = mason.Sheet(2 * PX, PX, 1)
    beds.t[:] = 0
    lay_courses(s, COURSES, 30, 66, WALL_VALUES, ramps=beds, worn=0.0, pits=4, chip=0.55, crack=0.16)
    mason.damp(s, 4, 16)
    frieze(s, beds)
    return s, beds


def frieze(s: mason.Sheet, beds: mason.Sheet) -> None:
    """The shallow course under the cornice is a carved band (`COURSES[1]`),
    cut by one hand round every room at eye level: between two ruled
    grooves, a rosette and then three lotus stems, the middle one budded,
    every 32 texels (so it runs on round the sheet), each cut clean, its
    shaded side dark and its lower lip lit. Here and there a motif is worn
    faint or gone; nothing crosses a joint. Its blocks are all of the
    main bed and plainer than the wall's: a dressed band."""
    rng = s.rng
    top, rows = COURSES[0], COURSES[1]
    beds.t[top : top + rows] = 0
    # A plain dressed face: the band's blocks keep their arris and joints,
    # their faces one flat value each.
    for y in range(top + 2, top + rows - 2):
        for x in range(s.w):
            if not s.joint[y, x] and not s.joint[y, (x + 1) % s.w] and not s.joint[y, x - 1]:
                s.t[y, x] = 7
    field = s.t.copy()
    cut = np.zeros_like(s.joint)
    faint = np.zeros_like(s.joint)
    for y in (top + 3, top + rows - 5):
        cut[y, :] = True
    mid = top + rows // 2 - 1
    yy, xx = np.mgrid[0 : s.h, 0:32] + 0.5
    motif = np.zeros((s.h, 32), dtype=bool)
    r = np.hypot(xx - 8.0, yy - (mid + 0.5))
    motif |= (r > 2.6) & (r < 4.0)
    motif |= r < 1.2
    for x, lo in ((19, mid - 3), (22, mid - 5), (25, mid - 3)):
        motif[lo : mid + 5, x] = True
    motif[mid - 7 : mid - 5, 21:24] = True
    motif[mid + 5, 18:27] = True
    for k in range(s.w // 32):
        roll = rng.random()
        if roll < 0.08:
            continue
        target = faint if roll < 0.25 else cut
        target[:, k * 32 : (k + 1) * 32] |= motif
    cut &= ~s.joint
    faint &= ~s.joint & ~cut
    mason.incise(s, cut, field, 3)
    for y, x_ in zip(*np.nonzero(faint)):
        s.put(x_, y, field[y, x_] - 1)


def ground() -> np.ndarray:
    """Flags on a quarter-metre grid, two metres square: squares and
    oblongs of one to three units, laid so no four meet at a point more
    than seldom, each its own value, worn pale in its middle, the bedding
    of the stone across it, pitted and chipped, the joints dark."""
    n, unit = 2 * PX, PX // 4
    cells = n // unit
    s = mason.Sheet(n, n, 7207)
    rng = s.rng
    taken = np.zeros((cells, cells), dtype=bool)
    sizes = [((2, 2), 5.0), ((2, 1), 3.0), ((1, 2), 3.0), ((3, 2), 2.0), ((2, 3), 2.0), ((1, 1), 1.0), ((3, 1), 0.6), ((1, 3), 0.6)]
    weights = np.array([w for _, w in sizes])
    weights = weights / weights.sum()
    tones = (3, 4, 5, 5, 6, 6, 7, 7, 8, 9)
    for cy in range(cells):
        for cx in range(cells):
            if taken[cy, cx]:
                continue
            for _ in range(40):
                (w, h), _ = sizes[int(rng.choice(len(sizes), p=weights))]
                ys = [(cy + j) % cells for j in range(h)]
                xs = [(cx + i) % cells for i in range(w)]
                if not taken[np.ix_(ys, xs)].any():
                    break
            else:
                w, h = 1, 1
                ys, xs = [cy], [cx]
            taken[np.ix_(ys, xs)] = True
            base = int(rng.choice(tones))
            ashlar(s, cx * unit, cy * unit, w * unit, h * unit, base, worn=1.0, strata=0.6, pits=5, chip=0.6, crack=0.3)
    return np.roll(TERRACOTTA[np.clip(s.t, 0, len(TERRACOTTA) - 1)], (unit // 2, unit // 2), (0, 1))


def star(cx: float, cy: float, size: float) -> np.ndarray:
    """A five-pointed star's texels on a sheet of `PX * 2` square, its middle
    at (cx, cy), its points `size` from the middle."""
    n = 2 * PX
    yy, xx = np.mgrid[0:n, 0:n] + 0.5
    dx, dy = xx - cx, yy - cy
    r = np.hypot(dx, dy)
    a = np.arctan2(dx, -dy)
    # The star's edge: from a point (`size`) to the notch between two.
    k = np.abs(((a / (2 * np.pi / 5)) % 1.0) - 0.5) * 2
    edge = size * (0.42 + 0.58 * k**1.6)
    return r < edge


def ceiling() -> np.ndarray:
    """Slabs laid across the lane, two metres square, eight courses of a
    quarter metre, slabs half a metre to a metre long, each its own value,
    and cut into each a row of stars, as over a king's sleep, every
    half metre, staggered course on course: each a clean five-pointed
    cut, a little gilt still in most of them. The stars are the stone's own
    and the gilt the panels' worn gold: one hue under the fire."""
    s = mason.Sheet(2 * PX, 2 * PX, 7309)
    lay_courses(s, (32,) * 8, 60, 120, ((4, 0.3), (5, 0.4), (6, 0.3)), worn=0.0, strata=0.5, pits=3, chip=0.4, crack=0.2)
    rng = s.rng
    field = s.t.copy()
    cut = np.zeros_like(s.joint)
    gilt = np.zeros_like(s.joint)
    for row in range(8):
        cy = row * 32 + 15.5
        for i in range(4):
            cx = i * 64 + (16 if row % 2 else 48)
            st = star(cx, cy, 8.5)
            if (st & s.joint).any() or rng.random() < 0.06:
                continue
            cut |= st
            if rng.random() < 0.8:
                gilt |= star(cx, cy, 6.5)
    mason.incise(s, cut & ~gilt, field, 3)
    out_t = np.clip(s.t, 0, len(SANDSTONE) - 1)
    out = SANDSTONE[out_t]
    # The gilt left in a star: a lit texel or two toward its upper left,
    # the rest the dull gold, worn through in places.
    wear = mason.smooth(rng, 2 * PX, 2 * PX, 5)
    ys, xs = np.nonzero(gilt)
    for y, x in zip(ys, xs):
        if wear[y, x] < -0.5:
            out[y, x] = SANDSTONE[max(field[y, x] - 2, 0)]
            continue
        lit = 2 if not gilt[y - 1, x] or not gilt[y, x - 1] else 1
        out[y, x] = GILT[lit if wear[y, x] < 0.4 else lit + 1]
    return np.roll(out, (24, 40), (0, 1))


# The heights of the wall's bed joints (the foot of each, from the floor),
# and the columns of the dressed stone's member course where its end
# joints fall for a pier's drums to end on them.
DRUM_BEDS = tuple(1 - sum(COURSES[: i + 1]) / PX for i in range(len(COURSES) - 1))
DRUM_ENDS = tuple(sorted(round(h * 2 * PX) - 1 for h in DRUM_BEDS))


def dressed() -> np.ndarray:
    """Dressed sandstone for the trims and the members, a metre square at
    256 texels a metre, drawn as the wall's blocks are (`ashlar`, at twice
    the texels): five courses of blocks about a quarter metre long. The
    course that ends just under V 0.5 is the one a member shows (the
    mason's `dressed`): clear of every bed joint for a fifth of a metre up
    from there."""
    n = 2 * PX
    s = mason.Sheet(n, n, 3301)
    rng = s.rng
    laid: list[int] = []
    first: list[int] = []
    rows = ((26, 52), (78, 52), (130, 52), (182, 52), (234, 48))
    for i, (y, h) in enumerate(rows):
        avoid = laid + (first if i == len(rows) - 1 else [])
        if i == 1:
            # The member's own course: a pier's drums (U runs up a pier
            # from the floor) end on the wall's bed joints, so its joints
            # run on from the courses beside it (`DRUM_BEDS`).
            ends = list(DRUM_ENDS)
        else:
            ends = sorted(mason.lay(rng, n, 54, 78, avoid + list(DRUM_ENDS) * (i in (0, 2)), 10))
        laid = ends
        first = first or ends
        for j, e in enumerate(ends):
            w = (ends[(j + 1) % len(ends)] - e - 1) % n + 1
            ashlar(s, e + 2, y, w, h, int(rng.choice([5, 6, 6, 7])), pits=4, chip=0.5, crack=0.15, t=2)
    band = int(MEMBER_BAND * n)
    assert s.joint[band].all() and not s.joint[band - 50 : band].all(1).any()
    return SANDSTONE[np.clip(s.t, 0, len(SANDSTONE) - 1)]


def panel(wall_s: mason.Sheet, beds: mason.Sheet) -> np.ndarray:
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
    for h in COURSES[2:-1]:
        for a, b in ((0, x0), (x1, PX - 1)):
            ashlar(s, a + 1, y, b - a, h, int(rng.choice(tones, p=shares)))
        for yy in range(y, y + h):
            s.cut(0, yy, mason.CROSS if yy == y + h - 1 else mason.JOINT)
        y += h
    base = PANEL_TONE
    ashlar(s, x0 + 1, y0 + 1, x1 - x0, y1 - y0, base, strata=0.0, crack=0.0, chip=0.7, pits=3)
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
    side = beds.t[:, :PX].copy()
    side[y0 + 1 : y1 + 1, x0 + 1 : x1 + 1] = 0
    out = np.zeros((PX, PX, 3), dtype=np.uint8)
    for i, r in enumerate(BEDS):
        out[side == i] = r[np.clip(s.t, 0, len(SANDSTONE) - 1)][side == i]
    on = gilt >= 0
    out[on] = GILT[np.clip(gilt[on], 0, len(GILT) - 1)]
    return out


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    stone_wall, beds = wall_sheet()
    wall_px = coloured(stone_wall, beds)
    out = {
        "wall": wall_px,
        "ground": ground(),
        "ceiling": ceiling(),
        "structure": dressed(),
        "detail": panel(stone_wall, beds),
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
