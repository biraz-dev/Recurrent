#!/usr/bin/env python3
"""The Ember deep's own rock, drawn texel by texel.

    python3 tools/make_ember_stage.py [--preview DIR]

The Ember deep is cut through old lava: black basalt that cooled into
columns, cracked across and split along its joints, its floor a crust of
plates the flow broke into as it set, ash drifted against the feet of the
walls, and here and there a seam still molten. A "metre" here is the
game's unit, a wall's height and a cell's breadth; every surface is drawn
at 128 texels a metre as a painter places it.

The walls are columnar basalt (`drums`): upright columns a sixth to a
fifth of a metre wide, each broken across into drums a tenth to a quarter
of a metre tall, the cracks leaning and never level with the next
column's, so the rock reads drum by drum as blocks you can count and
never as laid courses. A column is one value, its drums a tone either
side; each drum is drawn as a block (its top arris lit in runs, its foot
in shade, a near-black joint two texels wide all round) and shows two of
the column's faces, the one turned to the light a tone up with a lit
arris between. Vesicles (gas holes, a dark texel or two with a lit lower
lip) and spalls pit the faces. Ash rises from the floor in stepped
drifts; soot darkens the tops. Overhead the flow's roof (`roof`): the
crust it set under, broken into long slabs of every size that overlap as
shingles do, a few fallen away to black hollows, never a grid. Underfoot
the crust's plates, flat and hard-edged, each its own value, ash packed
into their joints. Floor and roof run four metres each way before they
repeat, so no plate or slab is seen twice in a view.

Colour. One ramp of twelve (`BASALT`): near-black joints with a cold cast,
a neutral dark grey through the middle, an ash-grey at the top, nearly
unsaturated throughout, so the red light carries the place. The one hot
colour is the lava (`LAVA`), and it is never drawn on the rock: it wells
up through the rock's own joints (`heat_in_joints`), up the long joints
between the columns and, near its source, the cracks across them,
hottest at the foot of the wall and dulling as it climbs, here and there
closed. A metre of the wall burns so (`detail.png`, laid flush in the
game, on most walls that end a long view), and a small vein low in one
metre of the wall's four, each with the rock round it lit by it in two
rings a step apart (`heat_halo`); the game makes the red in those texels glow
(`level.rs`, `lava_mask`) and nothing else in the rock is hot enough to.

Every surface then takes the rock's grain (`grit`, shared with the
catacombs' tool: each texel a little lighter or darker than the next, pale
grains and dark pits), so the stone reads gritty and hand-placed at the
game's size, never smooth. Nothing is filtered or scaled (the members'
blocks are drawn at the walls' texels and set down two by two); every texture
wraps on itself, and every metre of the wall meets every other on the
same joint. It writes, under
crates/zrpg/assets/stages/volcanic-wildlands/:

    wall.png       512 x 128   columnar basalt, four metres of it, a joint
                               on every metre's edge: columns broken into
                               drums, two faces and a lit arris, vesicles,
                               ash drifted low, soot high, a vein of lava
                               low in its third metre
    ground.png     512 x 512   the crust, four metres each way: plates of
                               basalt a fifth to a third of a metre, flat
                               and hard-edged, each its own value, ash
                               packed in the joints
    ceiling.png    512 x 512   the flow's roof, four metres each way: long
                               broken slabs overlapping as shingles, a few
                               fallen to black hollows, soot in broad dabs
    structure.png  256 x 256   the drums squared into blocks for the
                               members (the beams and their posts, the
                               arch's ring, a lantern's cage), a metre
                               drawn at the walls' texels and set down two
                               by two, a joint at V 0.5
    detail.png     128 x 128   the wall's first metre with lava welling up
                               through its joints from its foot, yellow at
                               the root, the drums round it lit in two rings
    arch.png       128 x 128   the stairs' arch: the wall, its doorway
                               ringed by columns laid radially
    vent.png       128 x 128   a lava vent from above: a molten pool with
                               crust floating in it, cracks running out
                               through the plates round it (its lava in
                               pure reds, for the vent shader)

The output is deterministic: a second run changes nothing. Requires NumPy
and Pillow. The table in crates/zrpg/src/stage_kits.rs is written by
tools/make_stage_kits.py, which knows this stage's files are made here
(`PAINTED`) and reads its trims' band from `OWN_BAND`.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_catacombs_stage as rock  # noqa: E402
import make_stage_kits as kits  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/zrpg/assets/stages/volcanic-wildlands"
PX = 128

# The basalt, dark to light: cold near-black joints, a neutral dark grey
# in the middle (a cool one turned the firelit rock pink), an ash-grey at
# the top. Twelve tones, as the catacombs' rock
# has (its rubble is drawn in tone indices).
BASALT = np.array(
    [
        (6, 6, 9),
        (12, 12, 16),
        (19, 19, 23),
        (28, 27, 30),
        (37, 36, 38),
        (47, 46, 47),
        (58, 57, 57),
        (71, 69, 68),
        (85, 82, 80),
        (100, 96, 92),
        (117, 112, 106),
        (136, 130, 122),
    ],
    dtype=np.uint8,
)
TOP = len(BASALT) - 1
assert TOP == rock.TOP, "the rubble is drawn in the catacombs' twelve tones"
# The lava, cool to hot: the scorched lip, the red of the seam, its
# orange, its yellow core. Only the fissure is drawn in these; the game
# makes them glow (`level.rs` `lava_mask`: red well over blue).
LAVA = np.array([(88, 18, 10), (168, 36, 8), (228, 92, 14), (255, 176, 52), (255, 226, 132)], dtype=np.uint8)
# Ash: pale, a little warm, two strengths laid in the dither.
ASH = (112, 106, 100)


def coloured(tone: np.ndarray) -> np.ndarray:
    return BASALT[np.clip(np.asarray(tone).astype(np.int64), 0, TOP)]


def shaded(s: rock.Rubble, swell: float, relief: float, planes: float) -> np.ndarray:
    """The tones of a sheet of stones laid out in `s` (which stone each
    texel is in, how deep inside it), drawn as the catacombs' rubble is
    (`make_catacombs_stage.rubble`): each stone a low pillow lit from the
    upper left, its face in a few flat planes, its top arris caught by the
    light in runs two and three tones up, its left end a tone up, its foot
    two down and its right end one down; the joints near black."""
    rng = s.rng
    h, w = s.h, s.w
    s.joint = s.id < 0
    hgt = np.clip(s.depth / swell, 0, 1)
    hgt = 1 - (1 - hgt) ** 2
    lump = rock.noise(rng, h, w, 9) * 0.35 + rock.noise(rng, h, w, 4) * 0.15
    hgt = np.where(s.joint, -0.4, hgt * relief + lump * relief * 0.5)
    hx = (np.roll(hgt, -1, 1) - np.roll(hgt, 1, 1)) / 2
    hy = (np.roll(hgt, -1, 0) - np.roll(hgt, 1, 0)) / 2
    lx, ly, lz = -0.42, -0.72, 0.55
    norm = np.sqrt(hx * hx + hy * hy + 1)
    lit = (-hx * lx - hy * ly + lz) / norm - lz
    base = np.array([st["tone"] for st in s.stones])[np.maximum(s.id, 0)]
    face = rock.noise(rng, h, w, 10) * 0.9 + rock.noise(rng, h, w, 5) * 0.4
    plane = np.select([face > 0.75, face > 0.05 - (1 - planes), face > -0.7], [1, 0, -1], -2)
    shade = np.clip(np.round(lit * 4.0), -2, 2)
    tone = base + plane + shade

    def other(dy: int, dx: int) -> np.ndarray:
        return np.roll(np.roll(s.id, dy, 0), dx, 1) != s.id

    stone = ~s.joint
    runs = rock.noise(rng, h, w, 4) > -0.25
    top_e = stone & other(1, 0)
    top2 = stone & ~top_e & np.roll(top_e, 1, 0) & (rock.noise(rng, h, w, 5) > -0.2)
    foot = stone & other(-1, 0)
    left_e = stone & other(0, 1) & ~top_e
    right_e = stone & other(0, -1) & ~top_e
    edge = np.zeros((h, w))
    edge = np.where(right_e, -1, edge)
    edge = np.where(foot, -2, edge)
    edge = np.where(left_e, 1, edge)
    edge = np.where(top2, np.maximum(edge, 1), edge)
    edge = np.where(top_e, np.where(runs, 3, 2), edge)
    tone = np.where(edge != 0, base + plane * (edge > 0) + edge, tone)
    near = sum(np.roll(np.roll(s.joint, dy, 0), dx, 1).astype(int) for dy in (-1, 0, 1) for dx in (-1, 0, 1))
    tone = np.where(s.joint, np.where(near >= 9, 0, 1), tone)
    tone = np.clip(tone, 0, TOP).astype(np.int64)
    tone[stone] = np.maximum(tone[stone], 2)
    return tone


def drums(w: int, h: int, seed: int, widths: tuple[int, ...], drum: tuple[int, int], values: tuple[tuple[int, float], ...]) -> rock.Rubble:
    """A sheet `w` x `h` of basalt columns stood upright and broken across
    into drums (wrapping both ways): the columns `widths` texels across
    from the left, a joint at the left edge of each, their edges wandering
    as rock does; each column cracked into drums `drum` texels tall, its
    cracks leaning and never level with its neighbours' (the rock cracked
    as it cooled, never laid in courses). A column is one value from
    `values`, its drums a tone either side of it; each drum is drawn as a
    block (its top arris lit, its foot in shade, a near-black joint two
    texels wide all round) and shows two of the column's faces, the one
    turned to the light a tone up with a lit arris between, the one turned
    away a tone down: prisms of rock, not dressed blocks."""
    # Laid as courses on its side: a course is a column, a stone a drum.
    laid = rock.rubble(
        h,
        w,
        seed,
        widths,
        drum[0],
        drum[1],
        values,
        bed_wander=1.5,
        end_wander=2.6,
        radius=(1.0, 2.5),
        joint=(0.85, 1.25),
        rag=0.5,
        swell=1.0,
        relief=1.0,
        split=0.0,
        spall=0.6,
        clear=5,
    )
    rng = np.random.default_rng(seed + 2)
    s = rock.Rubble(w, h, seed + 1)
    s.id = laid.id.T.copy()
    s.depth = laid.depth.T.copy()
    edges = np.concatenate([[0], np.cumsum(widths)])
    col = np.searchsorted(edges, np.arange(w), side="right") - 1
    tones = np.array([v for v, _ in values])
    shares = np.array([p for _, p in values], dtype=float)
    shares /= shares.sum()
    col_tone = rng.choice(tones, size=len(widths), p=shares)
    for k in range(1, len(widths)):
        if col_tone[k] == col_tone[k - 1]:
            col_tone[k] = int(np.clip(col_tone[k] + rng.choice([-1, 1]), tones.min(), tones.max()))
    stones = []
    for i, st in enumerate(laid.stones):
        xs_ = np.nonzero(s.id == i)[1]
        c = int(np.bincount(col[xs_]).argmax()) if len(xs_) else 0
        stones.append({**st, "tone": int(col_tone[c] + rng.choice([-1, 0, 0, 0, 1]))})
    s.stones = stones
    s.tone = shaded(s, swell=2.2, relief=2.0, planes=0.55)
    # The column's two faces and the arris between them.
    facet = np.zeros(w)
    for k in range(len(widths)):
        x0, x1 = edges[k], edges[k + 1]
        ridge = x0 + max(3, int(round((x1 - x0) * rng.uniform(0.28, 0.4))))
        facet[x0 + 1 : ridge] = 1
        facet[ridge] = 2
        facet[x1 - max(3, int(round((x1 - x0) * 0.26))) : x1] = -1
    stone = ~s.joint
    top = stone & (np.roll(s.id, 1, 0) != s.id)
    s.tone = np.where(stone & ~top, s.tone + facet[None, :].astype(np.int64), s.tone)
    s.tone = np.clip(s.tone, 0, TOP)
    rock._marks(s, pits=0.9, chips=0.45, cracks=0.18)
    return s


def vesicles(rng: np.random.Generator, tone: np.ndarray, joint: np.ndarray, rate: float) -> None:
    """Gas holes in the faces: a dark texel or two, a lit lip under them."""
    h, w = tone.shape
    n = int(rate * h * w / 100)
    for _ in range(n):
        y, x = int(rng.integers(h)), int(rng.integers(w))
        if joint[y, x] or tone[y, x] < 3:
            continue
        big = rng.random() < 0.3
        for dy, dx in [(0, 0)] + ([(0, 1)] if big else []):
            tone[(y + dy) % h, (x + dx) % w] = max(1, tone[y, x] - 3)
        if not joint[(y + 1) % h, x]:
            tone[(y + 1) % h, x] = min(TOP, tone[(y + 1) % h, x] + 1)


def spalls(rng: np.random.Generator, tone: np.ndarray, joint: np.ndarray, count: int, size: tuple[int, int]) -> None:
    """Chips broken off the columns' faces: a hollow a tone or two down,
    lit along its lower edge, in shade under its upper one."""
    h, w = tone.shape
    for _ in range(count):
        y, x = int(rng.integers(h)), int(rng.integers(w))
        a, b = rng.integers(size[0], size[1] + 1, 2)
        ys, xs = np.mgrid[0:h, 0:w]
        dy = (ys - y + h // 2) % h - h // 2
        dx = (xs - x + w // 2) % w - w // 2
        r = (dx / a) ** 2 + (dy / (b * 0.7)) ** 2
        r = r + rock.noise(rng, h, w, 3) * 0.35
        inside = (r < 1) & ~joint
        tone[inside] -= 2
        lip = inside & ~np.roll(inside, -1, 0)
        top = inside & ~np.roll(inside, 1, 0)
        tone[lip] += 3
        tone[top] = 1


def weathered(px: np.ndarray, seed: int, ash_from: float = 0.8, soot_to: float = 0.22) -> np.ndarray:
    """Ash drifted up from the floor in stepped drifts (thickest in the
    joints' feet), soot darkening the tops."""
    rng = np.random.default_rng(seed)
    h, w = px.shape[:2]
    rows = np.arange(h)[:, None] / h
    rise = np.clip((rows - ash_from) / (1 - ash_from), 0, 1)
    ash = np.clip(rise * 1.25 + rock.noise(rng, h, w, 20) * 0.4 + rock.noise(rng, h, w, 5) * 0.2 - 0.2, 0, 1)
    out = rock.stepped(px, ash, ASH, (0.22, 0.42))
    soot = np.clip((soot_to - rows) / soot_to, 0, 1) * 0.9 + rock.noise(rng, h, w, 24) * 0.25
    # Light enough that no row of the wall reads as a bed joint: the rock
    # is not coursed (`depth::coursing`).
    return rock.stepped(out, np.clip(soot, 0, 1), None, (0.1, 0.18))


# The wall's columns from the left of each metre (a joint on every
# metre's edge, so any metre of it, the seam's among them, stands beside
# any other), and its drums' values: dark basalt, a few drums lighter
# where the rock is fresher, so a wall reads drum by drum.
WALL_CELLS = 4
COLUMN_WIDTHS = (
    (21, 17, 26, 19, 24, 21),
    (18, 25, 20, 16, 27, 22),
    (24, 19, 17, 28, 21, 19),
    (20, 23, 18, 25, 17, 25),
)
WALL_VALUES = ((3, 0.16), (4, 0.26), (5, 0.26), (6, 0.2), (7, 0.12))


def wall_sheet() -> rock.Rubble:
    """Four metres of columnar basalt, each column broken into drums a
    tenth to a quarter of a metre tall: blocks you can count, cracked
    rock and never courses."""
    widths = tuple(x for cell in COLUMN_WIDTHS for x in cell)
    assert all(sum(c) == PX for c in COLUMN_WIDTHS)
    s = drums(WALL_CELLS * PX, PX, 6101, widths, (13, 32), WALL_VALUES)
    rng = np.random.default_rng(6103)
    spalls(rng, s.tone, s.joint, 10, (3, 6))
    vesicles(rng, s.tone, s.joint, 0.8)
    s.tone = np.clip(s.tone, 0, TOP)
    # Every metre's edge the same joint, two texels either side of it, so
    # any metre stands beside any other (the seam's beside its wall).
    w = WALL_CELLS * PX
    for k in range(1, WALL_CELLS):
        for a in (s.tone, s.joint):
            a[:, k * PX : k * PX + EDGE] = a[:, :EDGE]
            a[:, k * PX - EDGE : k * PX] = a[:, w - EDGE :]
    return s


EDGE = 2


def heat_halo(out: np.ndarray, width: np.ndarray, reach: float, seed: int) -> np.ndarray:
    """Lava along a seam (`width` > 0 inside it, the more the hotter) and
    the rock round it lit by it: molten at its core (yellow, then orange,
    then red at its edges), the lips a dull red, then two rings of the
    rock scorched and lit, each a step weaker, laid in the dither, `reach`
    texels out at most. The game makes the red in all of it glow
    (`level.rs` `lava_mask`: red well over blue), so the stone round a seam
    is lit by it in steps, never a cutout."""
    rng = np.random.default_rng(seed)
    h, w = width.shape
    out = out.copy()
    core = width > 0
    heat = np.clip(width / 3.0, 0, 1)
    lava = np.select([heat > 0.8, heat > 0.5, heat > 0.2], [4, 3, 2], 1)
    away = np.where(core, 0, -width) + rock.noise(rng, h, w, 5) * 0.9
    d = np.tile(rock.BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w]
    lip = ~core & (away < 1.6)
    ring1 = ~core & ~lip & (away < reach * 0.45 + d * 1.2)
    ring2 = ~core & ~lip & ~ring1 & (away < reach + d * 1.6)
    luma = out.astype(float) @ [0.3, 0.59, 0.11]
    lifted = np.clip(luma / 60.0, 0.4, 1.3)[..., None]
    glow1 = np.array((176, 74, 32), float) * lifted
    glow2 = np.array((124, 58, 34), float) * lifted
    out[ring2] = np.clip(out[ring2] * 0.45 + glow2[ring2] * 0.55, 0, 255).astype(np.uint8)
    out[ring1] = np.clip(out[ring1] * 0.3 + glow1[ring1] * 0.7, 0, 255).astype(np.uint8)
    out[lip] = LAVA[0]
    out[core] = LAVA[lava[core]]
    return out

def wall() -> tuple[rock.Rubble, np.ndarray]:
    s = wall_sheet()
    px = weathered(coloured(s.tone), 6107)
    width = heat_in_joints(s.joint, (2 * PX + 56.0, PX + 4.0), (18.0, 38.0), 6111)
    px = heat_halo(px, width, 8.0, 6113)
    return s, px


def ground() -> np.ndarray:
    """The crust: plates of basalt a fifth to a third of a metre, flat and
    hard-edged, each its own value (a dark one beside a lighter one, so
    the floor reads plate by plate to the far end), their top arrises lit
    in a crisp line and their feet in shade, two-texel joints of near
    black with ash packed in them, and a little ash over a few plates.
    Four metres each way before it repeats, so no plate is seen twice in
    a view."""
    n = FLOOR_CELLS * PX
    s = rock.rubble(
        n,
        n,
        6203,
        (30, 26, 34, 28, 24, 32, 30, 26, 34, 28, 26, 30, 28, 34, 26, 30, 46),
        24,
        52,
        ((1, 0.06), (2, 0.13), (3, 0.19), (4, 0.21), (5, 0.19), (6, 0.15), (7, 0.07)),
        bed_wander=2.0,
        end_wander=2.0,
        radius=(1.0, 1.6),
        joint=(0.9, 1.3),
        rag=0.4,
        swell=1.0,
        relief=1.0,
        split=0.5,
        clear=3,
        layout="random",
    )
    # Flat plates: a face in two or three planes, no pillow of light that
    # reads as a soft blur once the floor recedes.
    s.tone = shaded(s, swell=0.8, relief=0.7, planes=0.75)
    rock._marks(s, pits=1.2, chips=0.7, cracks=0.35)
    px = coloured(s.tone)
    rng = np.random.default_rng(6209)
    # Ash packed into the joints, and lying thin over a few plates.
    packed = s.joint & (rock.noise(rng, n, n, 12) > 0.25) & (rng.random((n, n)) < 0.4)
    px[packed] = BASALT[4]
    drift = np.clip((rock.noise(rng, n, n, 64) - 0.55) * 1.2, 0, 1)
    drift = np.where(s.joint, 0, drift)
    px = rock.stepped(px, drift, ASH, (0.1, 0.18))
    return rock.grit(px, rock.grit_field(6211, n, n), amount=0.15, specks=0.01)


FLOOR_CELLS = 4
ROOF_CELLS = 4


def roof() -> np.ndarray:
    """The flow's roof overhead: the crust it set under, broken into long
    slabs of every size that overlap as shingles do, each lit along the
    edge it drops from and in shade where the next slab tucks over it,
    near-black cracks between; here and there a slab fallen away to leave
    a black hollow with a lit lip; soot lying over it in broad dabs. Dark
    on the whole (the light comes from below), four metres each way before
    it repeats, never a grid."""
    n = ROOF_CELLS * PX
    heights = (44, 30, 52, 36, 48, 28, 40, 56, 34, 46, 38, 60)
    assert sum(heights) == n, sum(heights)
    s = rock.rubble(
        n,
        n,
        6301,
        heights,
        56,
        150,
        ((1, 0.1), (2, 0.2), (3, 0.26), (4, 0.22), (5, 0.14), (6, 0.08)),
        bed_wander=5.0,
        swing=9.0,
        swing_cell=96,
        end_wander=5.0,
        radius=(1.0, 2.0),
        joint=(0.9, 1.5),
        rag=0.9,
        swell=1.0,
        relief=1.0,
        split=0.9,
        clear=14,
        layout="random",
    )
    s.tone = shaded(s, swell=3.0, relief=1.6, planes=0.6)
    rng = np.random.default_rng(6305)
    # Shingles: each slab's lower part (where the next tucks over it) a
    # tone down, so the roof reads in overlapping layers, not tiles.
    stone = ~s.joint
    lower = stone & (s.depth < 6) & (np.roll(s.joint, -3, 0) | np.roll(s.joint, -5, 0))
    s.tone = np.where(lower, s.tone - 1, s.tone)
    # A few slabs fallen away: a black hollow, its upper lip lit.
    fallen = [i for i in range(len(s.stones)) if rng.random() < 0.07]
    for i in fallen:
        mine = s.id == i
        s.tone[mine] = 0
        lip = mine & (s.depth < 2.2) & np.roll(~mine, 2, 0)
        s.tone[lip] = 3
    rock._marks(s, pits=1.0, chips=0.6, cracks=0.45)
    vesicles(rng, s.tone, s.joint, 0.6)
    px = coloured(np.clip(s.tone, 0, TOP))
    soot = np.clip((rock.noise(rng, n, n, 96) - 0.1) * 1.3, 0, 1)
    px = rock.stepped(px, np.where(s.joint, 0, soot), None, (0.16, 0.3))
    return rock.grit(px, rock.grit_field(6313, n, n), amount=0.19, specks=0.008)


def heat_in_joints(joint: np.ndarray, foot: tuple[float, float], reach: tuple[float, float], seed: int, root: int = 0) -> np.ndarray:
    """How far inside lava each texel lies (negative: how far out of it)
    where heat wells up behind the rock from a source at its foot: every
    joint within `reach` (across, up) of `foot` glows through, hottest
    nearest the source and dulling as it goes, here and there closed and
    dark, so the wall reads as rock lit from within and never as a figure
    drawn on it. Over its lowest `root` rows the lava has melted the
    drums' edges back and burns wide and yellow."""
    h, w = joint.shape
    rng = np.random.default_rng(seed)
    ys, xs = np.mgrid[0:h, 0:w].astype(float)
    dx = (xs - foot[0]) / reach[0]
    dy = (ys - foot[1]) / reach[1]
    heat = 1.0 - np.sqrt(dx * dx + dy * dy) + rock.noise(rng, h, w, 14) * 0.22 + rock.noise(rng, h, w, 5) * 0.1
    # Some stretches of joint are closed: the heat shows in runs.
    runs = rock.noise(rng, h, w, 6) > -0.35
    # It climbs the long joints between the columns; the short cracks
    # across them burn only near the source (a joint glowing across every
    # drum reads as a ladder).
    upright = joint & np.roll(joint, 2, 0) & np.roll(joint, -2, 0)
    lava = joint & (heat > 0.12) & runs & (upright | (heat > 0.62))
    if root:
        ys_i = ys.astype(int)
        melt = lava.copy()
        for k in range(2):
            grown = melt | np.roll(melt, 1, 1) | np.roll(melt, -1, 1)
            melt = np.where((ys_i >= h - root + k * (root // 3)) & (heat > 0.5), grown, melt)
        lava = melt
    # Its heat: dull red far out, orange nearer, yellow only at the source.
    width = np.where(lava, np.clip(heat, 0.0, 1.0) * 3.2, 0.0)
    edge = lava & ~(np.roll(lava, 1, 1) & np.roll(lava, -1, 1)) & ~(np.roll(lava, 1, 0) & np.roll(lava, -1, 0))
    width = np.where(edge, width * 0.6, width)
    width = np.where(lava, np.maximum(width, 0.3), width)
    return _outside(lava, width, rng)


def _outside(lava: np.ndarray, width: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    """`width` inside the lava; outside it, minus the distance to the
    nearest lava (square and diagonal steps in turn, an octagon, near
    enough a circle; the rows do not wrap, a wall is a metre high), a
    little ragged as heat is."""
    h, w = lava.shape

    def shift(a: np.ndarray, dy: int, dx: int) -> np.ndarray:
        out = np.roll(a, dx, 1)
        if dy > 0:
            out = np.vstack([np.zeros((dy, w), bool), out[:-dy]])
        elif dy < 0:
            out = np.vstack([out[-dy:], np.zeros((-dy, w), bool)])
        return out

    seen = lava.copy()
    dist = np.where(lava, 0.0, 99.0)
    front = lava
    for k in range(1, 24):
        steps = [(1, 0), (-1, 0), (0, 1), (0, -1)] + ([(1, 1), (1, -1), (-1, 1), (-1, -1)] if k % 2 else [])
        grown = front.copy()
        for dy, dx in steps:
            grown |= shift(front, dy, dx)
        new = grown & ~seen
        dist[new] = k
        seen |= new
        front = grown
    out = np.where(lava, width, -dist)
    return np.where(lava, out, out + rock.noise(rng, h, w, 4) * 0.4)


# The band of the broken basalt the members show (its bottom V): a course
# of it lies over these rows.
MEMBER_BAND = kits.OWN_BAND["volcanic-wildlands"]


def blocks() -> np.ndarray:
    """The basalt for the members (the ribs and their posts, the arch's
    ring, a lantern's cage), a metre square: the walls' drums squared into
    blocks, laid along the member (a member's texture runs along U,
    `depth::Surface::Dressed`), so a post is drums stood one on another and
    a rib blocks whose end joints cross it; a joint at V 0.5
    (`MEMBER_BAND`), the edge a member's faces start from. Drawn at the
    walls' own texels (128 a metre) and set down two by two in a sheet of
    256, so a member is the walls' rock at the walls' grain, never a finer,
    smoother kit beside it."""
    n = PX
    s = rock.rubble(
        n,
        n,
        6401,
        (13, 25, 26, 26, 26, 12),
        22,
        40,
        ((3, 0.18), (4, 0.26), (5, 0.26), (6, 0.2), (7, 0.1)),
        bed_wander=0.3,
        end_wander=0.6,
        radius=(1.0, 1.5),
        joint=(0.8, 1.2),
        rag=0.3,
        swell=1.0,
        relief=1.0,
        clear=5,
        split=0.0,
    )
    s.tone = shaded(s, swell=1.6, relief=1.6, planes=0.6)
    rock._marks(s, pits=0.7, chips=0.5, cracks=0.2)
    vesicles(np.random.default_rng(6403), s.tone, s.joint, 0.6)
    px = rock.grit(coloured(np.clip(s.tone, 0, TOP)), rock.grit_field(6401, n, n), amount=0.1, specks=0.008)
    return np.repeat(np.repeat(px, 2, 0), 2, 1)


def fissure(wall: rock.Rubble, wall_px: np.ndarray) -> np.ndarray:
    """A metre of the wall with lava welling up through its joints: from
    the floor up the joint between two columns, across a crack between two
    drums and on up the next joint, branching, its root melted wide and
    yellow at the wall's foot, the drums round it lit by it in two rings a
    step apart. The rock is veined from within, never drawn on."""
    out = wall_px[:, :PX].copy()
    width = heat_in_joints(wall.joint[:, :PX], (58.0, PX + 8.0), (40.0, 108.0), 6501, root=20)
    return heat_halo(out, width, 10.0, 6503)


def arch(wall_px: np.ndarray) -> np.ndarray:
    """The stairs' arch: a cell of the wall, its doorway ringed by short
    columns of basalt laid radially (as columns cool against the edge of
    a flow), its jambs columns stood upright, the opening black."""
    rng = np.random.default_rng(6601)
    out = wall_px[:, :PX].copy()
    ys, xs = np.mgrid[0:PX, 0:PX].astype(float)
    cx, spring, half = 63.5, 58.0, 30.0
    ring_w = 13.0
    r = np.where(ys < spring, np.hypot(xs - cx, ys - spring), abs(xs - cx))
    hole = r < half
    ring = (r >= half) & (r < half + ring_w)
    ang = np.degrees(np.arctan2(spring - ys, xs - cx))
    # Each column end in the ring a tone of its own, its two faces split
    # along the radius.
    k = np.floor((ang + 90) / 12).astype(int)
    rows = np.floor(ys / 16).astype(int)
    which = np.where(ys < spring, k, 100 + rows + 20 * (xs > cx))
    vals = {int(i): int(rng.integers(4, 7)) for i in np.unique(which)}
    tone = np.vectorize(vals.get)(which)
    frac = np.where(ys < spring, ((ang + 90) / 12) % 1, ((ys / 16) % 1))
    tone = np.where(frac < 0.45, tone + 1, tone - 1)
    cut = np.where(ys < spring, np.abs(((ang + 90) % 12) - 6) > 5.4, (ys.astype(int) % 16) == 0)
    inner = ring & (r < half + 1.5)
    outer = ring & (r > half + ring_w - 1.5)
    tone = np.where(inner, 2, tone)
    tone = np.where(outer & (ys < spring), tone + 2, tone)
    stone = coloured(tone)
    out[ring] = stone[ring]
    out[ring & cut] = BASALT[1]
    out[(r >= half + ring_w) & (r < half + ring_w + 1)] = BASALT[0]
    out[hole] = BASALT[0]
    out[hole & (r > half - 2) & (ys < spring)] = BASALT[2]
    return out


def vent() -> np.ndarray:
    """A lava vent, seen from above: a pool of molten rock in the floor,
    crust plates floating in it, cracks running out from it through the
    crust round it and thinning. Drawn for the game's vent shader
    (`level.rs` `vent_image`): how hot a texel burns is how far its red
    stands over its blue (`vent_crack`), so the crust is drawn in the
    basalt's own greys (it does not burn) and the lava in pure reds, darker
    at the cracks' edges, full at their cores; the game turns those into
    red edges, orange and a yellow core."""
    rng = np.random.default_rng(6701)
    n = PX
    ys, xs = np.mgrid[0:n, 0:n].astype(float)
    cx = cy = (n - 1) / 2
    d = np.hypot(xs - cx, ys - cy)
    ang = np.arctan2(ys - cy, xs - cx)
    # The crust: plates of the floor's own basalt.
    s = rock.rubble(n, n, 6703, (20, 22, 18, 24, 22, 22), 18, 34, ((3, 0.3), (4, 0.4), (5, 0.3)), layout="random", joint=(1.0, 1.6), rag=0.6, clear=4)
    out = coloured(s.tone)
    heat = np.zeros((n, n))
    # The pool: molten in the middle, its rim ragged.
    rim = 22 + rock.noise(rng, n, n, 10) * 6
    # How hot each texel burns, as the vent shader reads it (`vent_crack`:
    # its red over its blue, 0.5 of red is the full heat): most of the melt
    # orange, only its heart and a vein or two through it yellow, the
    # cracks out through the crust red, cooling as they go.
    melt = np.clip((rim - d) / 6, 0, 1) * 0.66
    veins = (np.abs(rock.noise(rng, n, n, 7)) < 0.06) & (d < rim - 5)
    heart = np.clip((6 + rock.noise(rng, n, n, 4) * 2 - d) / 3, 0, 1)
    heat = np.maximum(heat, np.maximum(melt, np.maximum(heart, np.where(veins, 0.92, 0))))
    reach = 60 + rock.noise(rng, n, n, 24) * 10
    spokes = np.cos(ang * 7 + rock.noise(rng, n, n, 16) * 2.5) > 0.1
    burning = s.joint & (d < reach) & (spokes | (d < 36))
    heat = np.maximum(heat, np.where(burning, np.clip(0.95 - d / reach * 0.75, 0.22, 0.62), 0))
    # A few plates still floating in the pool, dark on the melt.
    floating = (~s.joint) & (d < 17) & (rock.noise(rng, n, n, 6) > 0.25)
    heat = np.where(floating, 0.0, heat)
    lava = heat > 0
    red = np.clip(heat * 0.5, 0, 1)
    out[lava] = np.stack([np.round(red[lava] * 255), np.zeros(lava.sum()), np.zeros(lava.sum())], axis=1).astype(np.uint8)
    return out


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    wall_s, wall_px = wall()
    grain = rock.grit_field(6109, PX, WALL_CELLS * PX)
    out = {
        "wall": rock.grit(wall_px, grain, amount=0.1, specks=0.006),
        "ground": ground(),
        "ceiling": roof(),
        "structure": blocks(),
        "detail": rock.grit(fissure(wall_s, wall_px), grain, amount=0.1, specks=0.006),
        "arch": rock.grit(arch(wall_px), grain, amount=0.1, specks=0.006),
        "vent": vent(),
    }
    for name, pixels in out.items():
        kits.save_png(Image.fromarray(pixels), OUT / f"{name}.png")
        lum = kits.luminance(pixels.astype(float))
        print(f"{name:10s} {pixels.shape[1]} x {pixels.shape[0]}  luminance {lum:.3f}  colours {len(np.unique(pixels.reshape(-1, 3), axis=0))}")
        if a.preview:
            a.preview.mkdir(parents=True, exist_ok=True)
            tiled = np.tile(pixels, (2, 2, 1))
            Image.fromarray(tiled).resize((tiled.shape[1] * 3, tiled.shape[0] * 3), Image.NEAREST).save(a.preview / f"{name}.png")


if __name__ == "__main__":
    main()
