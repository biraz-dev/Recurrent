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
The gilded notes are the thin gilt line round a carved panel and the
stars overhead (`GILT`); the cool counter to the fire is the ceiling's
night-blue paint (`NIGHT`), and a little worn ochre and faience pigment
stays in the carved band (`OCHRE`, `FAIENCE`). Every surface then takes
the stone's grain (`grit`, as the keep's kit stone carries it: each texel
a little lighter or darker and warmer or cooler than the next, quartz
grains and pits), and sand: in some of the flags' joints, in thin drifts
over them and as dust low on the walls, each in two strengths stepped
through an ordered dither (`dusted`). Nothing is filtered or scaled. It
writes, under crates/zrpg/assets/stages/desert-life-sanctuary/:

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
                               band (`frieze`) carries a design to each of
                               its blocks, fitted to it (rosettes, lotus
                               and bud, water, a winged disc, a cartouche),
                               never the same on two side by side
    ground.png     256 x 256   terracotta flags on a grid of a quarter
                               metre, two metres square: squares and
                               oblongs of one to three units, each its own
                               value, worn pale in its middle, its bedding
                               across it, pitted, chipped and cracked, the
                               joints dark but where sand has lodged
    ceiling.png    256 x 256   slabs laid across the lane in courses of a
                               quarter metre, plastered and painted a
                               night of indigo, strewn with small stars
                               of dull gilt by hand (a loose lattice, each
                               off its place), the paint flaked to grey
                               plaster here and there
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


def _tinted(gain: tuple[float, float, float]) -> np.ndarray:
    """The sandstone's values in another colour: each tone's luma times
    `gain`, so a pigment or a paint keeps the stone's steps."""
    y = SANDSTONE.astype(float) @ [0.3, 0.59, 0.11]
    return np.clip(np.round(y[:, None] * np.array(gain)), 0, 255).astype(np.uint8)


# The pigments left on the carved band, worn and dulled by the dark: a red
# ochre and a faience blue-green, the stone's own values. The ceiling's
# paint, the night over a king's sleep: a deep indigo, low in saturation,
# that the fire turns to a warm dark grey and the cool dusk keeps blue, so
# the vault is the place's cool counter to its fire.
OCHRE = _tinted((1.24, 0.88, 0.72))
FAIENCE = _tinted((0.84, 0.97, 1.0))
NIGHT = _tinted((0.7, 0.78, 1.12))
PIGMENTS = (None, OCHRE, FAIENCE)
# Sand: what the dry air has laid on the flags and low on the walls, a
# pale dust of the stone's own colour, greyed.
SAND = np.array((160, 146, 122), dtype=float)


def grit_field(seed: int, h: int, w: int) -> dict[str, np.ndarray]:
    """The grain of the stone over a sheet `h` by `w`: a value for every
    texel (white noise and two-texel clusters), a warm-cool shift, and
    where a pale grain or a dark pit sits. Fields of one seed agree texel
    for texel where they overlap, so a cell cut from a sheet (a panel, the
    arch) takes the same grain as the sheet."""
    rng = np.random.default_rng(seed)
    white = rng.normal(0.0, 1.0, (h, w))
    clusters = mason.smooth(rng, w, h, 2)
    shift = rng.normal(0.0, 1.0, (h, w))
    specks = rng.random((h, w))
    return {"value": 0.6 * white + 0.7 * clusters, "shift": shift, "specks": specks}


def grit(px: np.ndarray, field: dict[str, np.ndarray], amount: float = 0.085, specks: float = 0.014) -> np.ndarray:
    """Grain laid on a drawn surface, as the keep's stone carries it: every
    texel a little lighter or darker than its neighbour and a shade warmer
    or cooler, pale grains of quartz and dark pits scattered through the
    faces. Joints stay dark (a pale grain never lands in one)."""
    h, w = px.shape[:2]
    f = {k: v[:h, :w] for k, v in field.items()}
    out = px.astype(float) * (1.0 + amount * f["value"])[..., None]
    out[..., 0] *= 1.0 + 0.02 * f["shift"]
    out[..., 2] *= 1.0 - 0.03 * f["shift"]
    luma = px.astype(float) @ [0.3, 0.59, 0.11]
    pale = (f["specks"] < specks) & (luma > 45)
    dark = (f["specks"] > 1.0 - specks * 1.4) & (luma > 30)
    out[pale] = out[pale] * 1.22 + 6
    out[dark] *= 0.6
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


# A 4 x 4 ordered dither, for what is laid on in two strengths (sand, dust).
BAYER = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16.0 + 1 / 32


def dusted(px: np.ndarray, cover: np.ndarray, strengths=(0.22, 0.4)) -> np.ndarray:
    """Lay sand over `px` where `cover` (0 to 1 per texel) says, in two
    fixed strengths stepped through the ordered dither, never a smooth
    alpha: under a third of cover, none; then the first strength; past two
    thirds, the second."""
    h, w = cover.shape
    d = np.tile(BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w]
    step = np.where(cover * 3 > 1 + d, 1, 0) + np.where(cover * 3 > 2 + d, 1, 0)
    a = np.choose(step, (0.0, strengths[0], strengths[1]))[..., None]
    out = px.astype(float) * (1 - a) + SAND * a
    return np.clip(np.round(out), 0, 255).astype(np.uint8)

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
# The blocks' values: most in the middle, but a dark one or a pale one
# often enough that no two stretches of wall read alike.
WALL_VALUES = ((3, 0.05), (4, 0.13), (5, 0.24), (6, 0.27), (7, 0.19), (8, 0.09), (9, 0.03))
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


def coloured(s: mason.Sheet, beds: mason.Sheet | None, ramp: np.ndarray = None, paint: np.ndarray | None = None) -> np.ndarray:
    """The sheet's tones in colour: each block in the ramp of the bed it
    was cut from (`BEDS`), or all in `ramp`; where `paint` names one of
    the `PIGMENTS`, in that pigment's."""
    t = np.clip(s.t, 0, len(SANDSTONE) - 1)
    if beds is None:
        out = (SANDSTONE if ramp is None else ramp)[t]
    else:
        out = np.zeros(t.shape + (3,), dtype=np.uint8)
        for i, r in enumerate(BEDS):
            on = beds.t == i
            out[on] = r[t[on]]
    if paint is not None:
        for i, r in enumerate(PIGMENTS):
            if r is not None:
                on = paint == i
                out[on] = r[t[on]]
    return out


def wall_sheet() -> tuple[mason.Sheet, mason.Sheet, np.ndarray]:
    """Coursed ashlar, two metres of it (`COURSES`), which bed of the
    quarry each block was cut from, and where the carved band keeps its
    paint."""
    s = mason.Sheet(2 * PX, PX, 7103)
    beds = mason.Sheet(2 * PX, PX, 1)
    beds.t[:] = 0
    lay_courses(s, COURSES, 30, 66, WALL_VALUES, ramps=beds, worn=0.0, pits=5, chip=0.6, crack=0.2)
    # Water that once ran down from the joints: streaks a tone darker.
    mason.damp(s, 9, 34)
    paint = frieze(s, beds)
    return s, beds, paint


def dust_cover(h: int, w: int, seed: int) -> np.ndarray:
    """How thick the dust lies low on a wall, 0 to 1 per texel of a sheet
    `h` tall: thickest just over the skirting, thinning upward over a
    course and a half, in drifts along the wall."""
    rng = np.random.default_rng(seed)
    y = np.arange(h)[:, None] / h
    rise = np.clip((y - (SKIRT_ROW - 34) / PX) / (34 / PX), 0, 1)
    drift = mason.smooth(rng, w, h, 18) * 0.35 + mason.smooth(rng, w, h, 5) * 0.2
    return np.clip(rise * 0.85 + drift * rise, 0, 1)


# The carved band's designs, one to a block of it, each drawn to fit its
# block (`w` texels long, its rows of the sheet `h`, about the band's middle
# row `m`), as a mask; with the pigment its cut keeps (`PIGMENTS`).
def _rosettes(rng, w: int, h: int, m: int) -> np.ndarray:
    """A row of rosettes, each a ring and a boss."""
    out = np.zeros((h, w), dtype=bool)
    yy, xx = np.mgrid[0:h, 0:w] + 0.5
    n = max(1, (w - 4) // 11)
    for i in range(n):
        cx = (w / n) * (i + 0.5)
        r = np.hypot(xx - cx, yy - (m + 0.5))
        out |= (r > 3.0) & (r < 4.3)
        out |= r < 1.3
    return out


def _lotus(rng, w: int, h: int, m: int) -> np.ndarray:
    """Open lotus and bud by turns on a ground line."""
    out = np.zeros((h, w), dtype=bool)
    out[m + 5, 2 : w - 2] = True
    x, bud = 4, False
    while x < w - 4:
        if bud:
            out[m - 1 : m + 5, x] = True
            out[m - 3 : m, x - 1 : x + 2] = True
            out[m - 4, x] = True
            x += 5
        else:
            out[m - 2 : m + 5, x] = True
            out[m - 4 : m - 1, x - 2] = True
            out[m - 4 : m - 1, x + 2] = True
            out[m - 5, x - 3] = True
            out[m - 5, x + 3] = True
            out[m - 1, x - 1 : x + 2] = True
            x += 7
        bud = not bud
    return out


def _water(rng, w: int, h: int, m: int) -> np.ndarray:
    """Two lines of water, zigzag."""
    out = np.zeros((h, w), dtype=bool)
    for x in range(2, w - 2):
        ph = x % 6
        dy = ph if ph < 3 else 6 - ph
        out[m - 3 + dy, x] = True
        out[m + 2 + dy, x] = True
    return out


def _winged(rng, w: int, h: int, m: int) -> np.ndarray:
    """A disc with a wing either side, feathered in three rows."""
    out = np.zeros((h, w), dtype=bool)
    yy, xx = np.mgrid[0:h, 0:w] + 0.5
    cx = w / 2
    r = np.hypot(xx - cx, yy - (m + 0.5))
    out |= (r > 2.4) & (r < 3.7)
    reach = int(w / 2) - 3
    for k, (dy, short) in enumerate(((-2, 0), (0, 3), (2, 7))):
        for side in (-1, 1):
            for i in range(5, reach - short):
                if i % 3 != 2 or k == 0:
                    out[m + dy, int(cx + side * i)] = True
    return out


def _cartouche(rng, w: int, h: int, m: int) -> np.ndarray:
    """A ring drawn long about a name, worn past reading."""
    out = np.zeros((h, w), dtype=bool)
    x0, x1, y0, y1 = 3, w - 5, m - 5, m + 5
    out[y0, x0 + 1 : x1] = True
    out[y1, x0 + 1 : x1] = True
    out[y0 + 1 : y1, x0] = True
    out[y0 + 1 : y1, x1] = True
    out[y0 + 2 : y1 - 1, x1 + 2] = True
    x = x0 + 3
    while x < x1 - 4:
        kind = int(rng.integers(0, 4))
        if kind == 0:
            out[m - 3 : m + 3, x] = True
            x += 3
        elif kind == 1:
            out[m - 2 : m + 2, x : x + 3] = True
            out[m - 1 : m + 1, x + 1] = False
            x += 5
        elif kind == 2:
            out[m + 2, x : x + 4] = True
            out[m - 2 : m + 2, x] = True
            out[m - 3, x + 1 : x + 3] = True
            x += 6
        else:
            for i in range(4):
                out[m - 1 + (i % 2), x + i] = True
            x += 6
    return out


DESIGNS = (
    (_rosettes, 1),
    (_lotus, 2),
    (_water, 2),
    (_winged, 1),
    (_cartouche, 1),
)


def frieze(s: mason.Sheet, beds: mason.Sheet) -> np.ndarray:
    """The shallow course under the cornice is a carved band (`COURSES[1]`),
    cut by many hands round every room at eye level: between two ruled
    grooves, each block of it carved with its own design, fitted to the
    block (a row of rosettes, lotus and bud by turns, water, a winged disc,
    a cartouche worn past reading), never the same on two blocks side by
    side, each cut clean, its shaded side dark and its lower lip lit, and
    most still keeping a little of their paint in the cut (a red ochre or
    a faience blue-green) and the grooves a line of ochre. Here and there a
    block is worn faint and its paint gone with it; nothing crosses a
    joint. Its blocks are all of the main bed and plainer than the wall's:
    a dressed band. Returns where the paint is."""
    rng = s.rng
    top, rows = COURSES[0], COURSES[1]
    beds.t[top : top + rows] = 0
    paint = np.zeros(s.t.shape, dtype=np.int64)
    # A plain dressed face: the band's blocks keep their arris and joints,
    # their faces one flat value each.
    for y in range(top + 2, top + rows - 2):
        for x in range(s.w):
            if not s.joint[y, x] and not s.joint[y, (x + 1) % s.w] and not s.joint[y, x - 1]:
                s.t[y, x] = 7
    field = s.t.copy()
    cut = np.zeros_like(s.joint)
    faint = np.zeros_like(s.joint)
    grooves = np.zeros_like(s.joint)
    for y in (top + 3, top + rows - 5):
        grooves[y, :] = True
    cut |= grooves
    mid = top + rows // 2 - 1
    wear = mason.smooth(rng, s.w, s.h, 4)
    # The band's blocks: the runs between the end joints on its middle row.
    ends = [x for x in range(s.w) if s.joint[mid, x]]
    last = None
    for i, e in enumerate(ends):
        w = (ends[(i + 1) % len(ends)] - e - 1) % s.w
        if w < 12:
            continue
        k = int(rng.choice([k for k in range(len(DESIGNS)) if k != last]))
        last = k
        draw, pigment = DESIGNS[k]
        mask = draw(rng, w, s.h, mid)
        target = faint if rng.random() < 0.14 else cut
        for j in range(w):
            x = (e + 1 + j) % s.w
            on = mask[:, j]
            target[on, x] = True
            if target is cut:
                paint[on & (wear[:, x] > -0.35), x] = pigment
    cut &= ~s.joint
    faint &= ~s.joint & ~cut
    paint[s.joint] = 0
    mason.incise(s, cut, field, 3)
    for y, x_ in zip(*np.nonzero(faint)):
        s.put(x_, y, field[y, x_] - 1)
    # The ruled grooves keep a line of ochre, broken where it has flaked.
    paint[grooves & ~s.joint & (wear > -0.2)] = 1
    return paint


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
    # No flag darker than 4: a near-black one read as a hole in the floor.
    tones = (4, 4, 5, 5, 6, 6, 7, 7, 8, 9)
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
    px = TERRACOTTA[np.clip(s.t, 0, len(TERRACOTTA) - 1)]
    px = grit(px, grit_field(7211, n, n), amount=0.09)
    # Sand blown in: pale grit lodged in some of the joints, and thin
    # drifts lying over the flags here and there, two strengths through
    # the dither.
    joint_sand = s.joint & (mason.smooth(rng, n, n, 6) > 0.2) & (rng.random((n, n)) < 0.45)
    px[joint_sand] = np.clip(SAND * 0.78 + rng.normal(0, 6, (int(joint_sand.sum()), 1)), 0, 255).astype(np.uint8)
    drift = np.clip((mason.smooth(rng, n, n, 40) - 0.25) * 1.6 + mason.smooth(rng, n, n, 6) * 0.25, 0, 1)
    px = dusted(px, drift, (0.16, 0.3))
    return np.roll(px, (unit // 2, unit // 2), (0, 1))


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
    quarter metre, slabs half a metre to a metre long, plastered and
    painted as the night over a king's sleep: a deep indigo (`NIGHT`),
    the fire's warm grey where it falls on it and blue in the dusk beyond,
    strewn with small stars of dull gilt by a painter's hand (a loose
    lattice a quarter metre apart, each a little off its place, some
    larger, some only a fleck, some gone). Along the slabs' joints and in
    patches the paint has flaked and shows the grey plaster it was laid
    on, a dark lip where the paint's edge stands. The slab joints stay
    dark: a ceiling that is built, and painted."""
    n = 2 * PX
    s = mason.Sheet(n, n, 7309)
    lay_courses(s, (32,) * 8, 60, 120, ((4, 0.3), (5, 0.4), (6, 0.3)), worn=0.0, strata=0.5, pits=3, chip=0.4, crack=0.2)
    rng = s.rng
    stone = SANDSTONE[np.clip(s.t, 0, len(SANDSTONE) - 1)]
    # The paint: two or three close values of indigo, mottled by the
    # brush and by age, the joints black.
    mottle = mason.smooth(rng, n, n, 4) * 0.6 + mason.smooth(rng, n, n, 2) * 0.4
    tone = np.where(mottle > 0.3, 5, np.where(mottle < -0.55, 3, 4))
    tone = np.where(s.joint, 1, tone)
    painted = NIGHT[tone]
    # Where the paint has flaked: along the joints (the damp worked
    # there) and in a few broad patches.
    near_joint = s.joint.copy()
    for _ in range(3):
        near_joint = near_joint | np.roll(near_joint, 1, 0) | np.roll(near_joint, -1, 0) | np.roll(near_joint, 1, 1) | np.roll(near_joint, -1, 1)
    flake_n = mason.smooth(rng, n, n, 9) + mason.smooth(rng, n, n, 3) * 0.35
    flaked = ((flake_n > 0.86) | (near_joint & (flake_n > 0.68))) & ~s.joint
    # What shows where it has flaked is the pale plaster the paint was
    # laid on, greyed, a value over the paint: never the warm of the stars.
    plaster = _tinted((0.95, 0.95, 0.93))[np.clip(s.t + 1, 0, len(SANDSTONE) - 1)]
    out = np.where(flaked[..., None], plaster, painted)
    # The paint's edge over a flake: a dark lip on the flake's upper and
    # left side, where the paint stands proud of the stone.
    lip = flaked & ~(np.roll(flaked, 1, 0) & np.roll(flaked, 1, 1))
    out[lip & ~s.joint] = NIGHT[1]
    # The stars.
    gilt = np.zeros((n, n), dtype=np.int64) - 1
    yy, xx = np.mgrid[0:n, 0:n] + 0.5
    for row in range(8):
        for i in range(8):
            if rng.random() < 0.1:
                continue
            cx = i * 32 + (8 if row % 2 else 24) + rng.normal(0, 2.4)
            cy = row * 32 + 16 + rng.normal(0, 2.4)
            roll = rng.random()
            if roll < 0.22:
                # A fleck: one bright texel and one dull.
                x, y = int(cx) % n, int(cy) % n
                gilt[y, x] = 2
                gilt[y, (x + 1) % n] = 1
                continue
            size = 3.7 if roll < 0.85 else 5.0
            st = star(cx, cy, size)
            gilt[st] = 1
            # Lit along its upper left.
            up = st & ~np.roll(st, 1, 0)
            left = st & ~np.roll(st, 1, 1)
            gilt[up | left] = 2
            gilt[st & (np.hypot(xx - cx, yy - cy) < 1.0)] = 3
    wear = mason.smooth(rng, n, n, 4)
    on = (gilt >= 0) & ~s.joint & ~flaked & (wear > -0.55)
    out[on] = GILT[np.clip(gilt[on], 0, len(GILT) - 1)]
    out = grit(out, grit_field(7313, n, n), amount=0.07, specks=0.006)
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
    # The same grain as the walls', at the members' own size: two texels
    # of this stone to one of the wall's.
    g = grit_field(7103, PX, 2 * PX)
    g2 = {k: np.repeat(np.repeat(v, 2, 0), 2, 1)[:n, :n] for k, v in g.items()}
    return grit(SANDSTONE[np.clip(s.t, 0, len(SANDSTONE) - 1)], g2)


def panel(wall_s: mason.Sheet, beds: mason.Sheet, paint: np.ndarray) -> np.ndarray:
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
    # The carved band runs on over the panel with its paint.
    t = np.clip(s.t, 0, len(SANDSTONE) - 1)
    band = paint[:, :PX].copy()
    band[y0 + 1 :, :] = 0
    for i, r in enumerate(PIGMENTS):
        if r is not None:
            out[band == i] = r[t[band == i]]
    on = gilt >= 0
    out[on] = GILT[np.clip(gilt[on], 0, len(GILT) - 1)]
    return out


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    stone_wall, beds, paint = wall_sheet()
    # The wall in colour, before its dust and grain: the panel and the
    # arch are cut from its first metre and take the same of both.
    wall_px = coloured(stone_wall, beds, paint=paint)
    # Dust lies on the faces; the joints stay dark, so the courses (and
    # the beds the trims and niches sit on) still read under it.
    dust = np.where(stone_wall.joint, 0.0, dust_cover(PX, 2 * PX, 7117))
    grain = grit_field(7103, PX, 2 * PX)

    def finished(px: np.ndarray) -> np.ndarray:
        w = px.shape[1]
        return grit(dusted(px, dust[:, :w]), grain)

    out = {
        "wall": finished(wall_px),
        "ground": ground(),
        "ceiling": ceiling(),
        "structure": dressed(),
        "detail": finished(panel(stone_wall, beds, paint)),
        "arch": finished(drawn(SANDSTONE, mason.arch, wall_px[:, :PX])),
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
