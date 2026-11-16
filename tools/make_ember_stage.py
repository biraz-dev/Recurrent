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
column's, so the rock reads drum by drum and never as laid courses. A
column is one value, its drums a tone either side; the long joints
between the columns are near-black and two texels wide, but where two
drums of one column meet there is only a hairline crack (`hairline_cracks`:
the drum above run down in its foot's shade over one texel of black, the
lit arris of the drum below under it), so the wall reads as columns of
cracked rock stood side by side, never a grid of blocks in mortar. Each
column shows two faces, the one turned to the light a tone up, the one
turned away two down, a line of light on the arris between: prisms.
Vesicles (gas holes, a dark texel or two with a lit lower lip) and
spalls pit the faces. Ash rises from the floor in stepped drifts; soot
darkens the tops. Overhead the same columns end on, a honeycomb of their
cut ends (`honeycomb`), some standing proud and a few fallen away to
black sockets. Underfoot the crust's plates, flat and hard-edged, each
its own value, worn and pitted, ash packed into their joints. The
members' blocks crack across as the columns do.

Colour. One ramp of twelve (`BASALT`): near-black joints with a cold cast,
a neutral dark grey through the middle, an ash-grey at the top, nearly
unsaturated throughout, so the red light carries the place. The one hot
colour is the lava (`LAVA`): a seam rising through a metre of the wall
(`detail.png`, laid flush in the game) and a small vein low in one metre
of the wall's four, each with the rock round it lit by it in two rings a
step apart (`heat_halo`); the game makes the red in those texels glow
(`level.rs`, `lava_mask`) and nothing else in the rock is hot enough to.

Every surface then takes the rock's grain (`grit`, shared with the
catacombs' tool: each texel a little lighter or darker than the next, pale
grains and dark pits), so the stone reads gritty and hand-placed at the
game's size, never smooth. Nothing is filtered or scaled; every texture
wraps on itself, and every metre of the wall meets every other on the
same joint. It writes, under
crates/zrpg/assets/stages/volcanic-wildlands/:

    wall.png       512 x 128   columnar basalt, four metres of it, a joint
                               on every metre's edge: columns broken into
                               drums, two faces and a lit arris, vesicles,
                               ash drifted low, soot high, a vein of lava
                               low in its third metre
    ground.png     256 x 256   the crust: plates of basalt a third to half
                               a metre, flat and hard-edged, each its own
                               value, ash packed in the joints
    ceiling.png    256 x 256   the columns' ends overhead: a honeycomb of
                               cut ends a sixth of a metre across, soot
                               lying in broad dabs
    structure.png  256 x 256   the drums squared into blocks for the
                               members (the beams, their corbels and
                               posts, the arch's ring, a lantern's cage),
                               at twice the walls' texels, a joint at V 0.5
    detail.png     128 x 128   the wall's first metre with a seam of lava
                               rising through it: branching, molten at its
                               core, the drums round it lit in two rings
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


def drums(
    w: int, h: int, seed: int, widths: tuple[int, ...], drum: tuple[int, int], values: tuple[tuple[int, float], ...], hairline: bool = False
) -> rock.Rubble:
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
        # (A wall's columns stand as prisms: their arris a line of light,
        # the face turned away a step further into shade.)
        facet[ridge] = 3 if hairline else 2
        facet[x1 - max(3, int(round((x1 - x0) * 0.26))) : x1] = -2 if hairline else -1
    stone = ~s.joint
    top = stone & (np.roll(s.id, 1, 0) != s.id)
    s.tone = np.where(stone & ~top, s.tone + facet[None, :].astype(np.int64), s.tone)
    s.tone = np.clip(s.tone, 0, TOP)
    if hairline:
        hairline_cracks(s, col, np.array([st_col(s, i, col) for i in range(len(s.stones))]), rng)
    rock._marks(s, pits=0.9, chips=0.45, cracks=0.18)
    return s


def st_col(s: rock.Rubble, i: int, col: np.ndarray) -> int:
    xs_ = np.nonzero(s.id == i)[1]
    return int(np.bincount(col[xs_]).argmax()) if len(xs_) else -1


def hairline_cracks(s: rock.Rubble, col: np.ndarray, stone_col: np.ndarray, rng: np.random.Generator) -> None:
    """Where two drums of one column meet, a hairline crack, never a
    mortar joint: the drum above runs down over the joint in its foot's
    shade, and one texel of near-black crack is left under it, closed
    here and there, with the drum below's lit arris right beneath. Only
    the long joints between the columns stay wide and black, so the wall
    reads as columns of cracked rock stood side by side, not as a grid of
    blocks laid in mortar."""
    h, w = s.h, s.w
    above = np.full((h, w), -1)
    below = np.full((h, w), -1)
    for k in (3, 2, 1):
        up = np.roll(s.id, k, 0)
        down = np.roll(s.id, -k, 0)
        above = np.where(s.joint & (up >= 0), up, above)
        below = np.where(s.joint & (down >= 0), down, below)
    col_of = lambda ids: np.where(ids >= 0, stone_col[np.maximum(ids, 0)], -2)  # noqa: E731
    cross = s.joint & (above >= 0) & (below >= 0) & (above != below) & (col_of(above) == col_of(below))
    # Not beside a column's long joint: its corners stay a joint's black.
    side = np.roll(s.joint & ~cross, 1, 1) | np.roll(s.joint & ~cross, -1, 1)
    cross &= ~(side & (col_of(above) != col[None, :]))
    crack = cross & ~np.roll(cross, -1, 0)
    closed = rock.noise(rng, h, w, 6) < -0.55
    foot = np.zeros((h, w), dtype=np.int64)
    for k in (1, 2, 3):
        t = np.roll(s.tone, k, 0)
        foot = np.where((foot == 0) & ~np.roll(s.joint, k, 0), t, foot)
    over = cross & ~crack
    s.tone = np.where(over, np.maximum(foot - 1, 2), s.tone)
    s.tone = np.where(crack, np.where(closed, np.maximum(foot - 2, 2), 1), s.tone)
    s.id = np.where(over | (crack & closed), above, s.id)
    s.joint = s.joint & ~(over | (crack & closed))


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
    s = drums(WALL_CELLS * PX, PX, 6101, widths, (13, 32), WALL_VALUES, hairline=True)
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
    lifted = np.clip(luma / 80.0, 0.35, 1.2)[..., None]
    glow1 = np.array((150, 52, 22), float) * lifted
    glow2 = np.array((104, 40, 24), float) * lifted
    out[ring2] = np.clip(out[ring2] * 0.45 + glow2[ring2] * 0.55, 0, 255).astype(np.uint8)
    out[ring1] = np.clip(out[ring1] * 0.3 + glow1[ring1] * 0.7, 0, 255).astype(np.uint8)
    out[lip] = LAVA[0]
    out[core] = LAVA[lava[core]]
    return out


def seam_width(h: int, w: int, runs: list[tuple[float, int, int, float, float, float]], seed: int) -> np.ndarray:
    """How far inside a ragged seam each texel lies (negative: how far out
    of it): each run from (`x`, `y0`) up to `y1`, `w0` wide at its foot
    and `w1` at its head, drifting `drift` a row."""
    rng = np.random.default_rng(seed)
    width = np.full((h, w), -99.0)
    xs = np.arange(w, dtype=float)
    for x, y0, y1, w0, w1, drift in runs:
        wob = rock.wave(rng, h, 12) * 3.5 + rock.wave(rng, h, 4) * 1.4
        for y in range(y0, y1, -1):
            f = (y0 - y) / max(1, y0 - y1)
            half = w0 + (w1 - w0) * f
            cx = x + drift * (y0 - y) + wob[y]
            dx = np.abs(xs - cx)
            dx = np.minimum(dx, w - dx)
            width[y] = np.maximum(width[y], half - dx)
    return width


# A vein of lava low in the wall's third metre, glowing through a joint at
# the foot of the rock: the place's one hot colour, now and then along a
# passage, lighting the drums round it.
VEIN = [(2 * PX + 72.0, PX - 1, PX - 40, 1.6, 0.3, 0.12), (2 * PX + 74.0, PX - 18, PX - 30, 0.9, 0.2, -0.6)]


def wall() -> tuple[rock.Rubble, np.ndarray]:
    s = wall_sheet()
    px = weathered(coloured(s.tone), 6107)
    width = seam_width(PX, WALL_CELLS * PX, VEIN, 6111)
    px = heat_halo(px, width, 7.0, 6113)
    return s, px


def ground() -> np.ndarray:
    """The crust: plates of basalt a third to half a metre, flat and
    hard-edged, each its own value (a dark one beside a lighter one, so
    the floor reads plate by plate to the far end), their top arrises lit
    and their feet in shade, two-texel joints of near black with ash
    packed in them, and a little ash over a few plates."""
    n = 2 * PX
    s = rock.rubble(
        n,
        n,
        6203,
        (46, 40, 50, 42, 38, 40),
        40,
        70,
        ((2, 0.08), (3, 0.16), (4, 0.22), (5, 0.24), (6, 0.18), (7, 0.12)),
        bed_wander=2.0,
        end_wander=2.0,
        radius=(1.0, 2.0),
        joint=(0.9, 1.3),
        rag=0.5,
        swell=1.0,
        relief=1.0,
        split=0.5,
        clear=10,
        layout="random",
    )
    s.tone = shaded(s, swell=1.6, relief=1.4, planes=0.7)
    # Worn and pitted, so a plate seen close underfoot is still rock you
    # can count marks on, never a smooth fill.
    rock._marks(s, pits=2.8, chips=0.9, cracks=0.95)
    px = coloured(s.tone)
    rng = np.random.default_rng(6209)
    # Ash packed into the joints, and lying thin over a few plates.
    packed = s.joint & (rock.noise(rng, n, n, 12) > 0.2) & (rng.random((n, n)) < 0.45)
    px[packed] = BASALT[4]
    drift = np.clip((rock.noise(rng, n, n, 48) - 0.5) * 1.2, 0, 1)
    drift = np.where(s.joint, 0, drift)
    px = rock.stepped(px, drift, ASH, (0.1, 0.18))
    return rock.grit(px, rock.grit_field(6211, n, n), amount=0.2, specks=0.02)


def honeycomb() -> np.ndarray:
    """The columns' ends overhead: a honeycomb of their cut ends, each a
    low dome lit on its upper left, near-black joints between, soot lying
    over them in broad dabs."""
    n = 2 * PX
    rng = np.random.default_rng(6301)
    cols, rows = 12, 14
    sx, sy = n / cols, n / rows
    seeds = []
    for r in range(rows):
        for c in range(cols):
            x = (c + 0.5 * (r % 2)) * sx + rng.uniform(-0.18, 0.18) * sx
            y = r * sy + rng.uniform(-0.15, 0.15) * sy
            seeds.append((x % n, y % n))
    ys, xs = np.mgrid[0:n, 0:n].astype(float)
    best = np.full((n, n), np.inf)
    second = np.full((n, n), np.inf)
    owner = np.zeros((n, n), dtype=np.int64)
    for i, (cx, cy) in enumerate(seeds):
        dx = np.abs(xs - cx)
        dx = np.minimum(dx, n - dx)
        dy = np.abs(ys - cy)
        dy = np.minimum(dy, n - dy)
        d = np.hypot(dx, dy)
        closer = d < best
        second = np.where(closer, best, np.minimum(second, d))
        owner = np.where(closer, i, owner)
        best = np.where(closer, d, best)
    edge = (second - best) / 2 + rock.noise(rng, n, n, 3) * 0.5
    joint = edge < 1.0
    base = rng.choice([2, 3, 3, 4, 4, 5], size=len(seeds))
    tone = base[owner].astype(np.int64)
    # Each end a low dome: lit toward the upper left, shaded on the lower
    # right, from its own seed.
    sx_ = np.array([p[0] for p in seeds])[owner]
    sy_ = np.array([p[1] for p in seeds])[owner]
    ddx = (xs - sx_ + n / 2) % n - n / 2
    ddy = (ys - sy_ + n / 2) % n - n / 2
    lean = -(ddx * 0.55 + ddy * 0.8) / (sx * 0.5)
    tone = tone + np.clip(np.round(lean * 1.3), -1, 1)
    ring = (edge >= 1.0) & (edge < 2.0)
    upper_left = (ddx * 0.55 + ddy * 0.8) < 0
    tone = np.where(ring & upper_left, tone + 1, tone)
    tone = np.where(ring & ~upper_left, tone - 1, tone)
    # Not every end is cut level: some stand proud of the rest, lit round
    # their rim, and a few have fallen away to leave a black socket with
    # its lower lip caught by the light from below, so the roof reads as
    # broken rock overhead and never as one even plane of tiles.
    pick = rng.random(len(seeds))
    proud = (pick < 0.16)[owner] & ~joint
    socket = (pick > 0.94)[owner] & ~joint
    tone = np.where(proud, tone + 1, tone)
    tone = np.where(proud & ring & upper_left, tone + 1, tone)
    deep = edge - 1.0
    tone = np.where(socket, np.where(deep < 2.0, np.where(upper_left, 1, 3), 0), tone)
    tone = np.where(joint, np.where(edge < 0.4, 0, 1), tone)
    vesicles(rng, tone, joint | socket, 0.9)
    px = coloured(np.clip(tone, 0, TOP))
    soot = np.clip((rock.noise(rng, n, n, 64) - 0.2) * 1.4, 0, 1)
    px = rock.stepped(px, np.where(joint | socket, 0, soot), None, (0.16, 0.3))
    return rock.grit(px, rock.grit_field(6313, n, n), amount=0.16, specks=0.012)


# The band of the broken basalt the members show (its bottom V): a course
# of it lies over these rows.
MEMBER_BAND = kits.OWN_BAND["volcanic-wildlands"]


def blocks() -> np.ndarray:
    """The basalt for the members (the ribs and their posts, the arch's
    ring, a lantern's cage), a metre square at twice the walls' texels:
    the walls' drums squared into blocks, laid along the member (a
    member's texture runs along U, `depth::Surface::Dressed`), so a post
    is drums stood one on another and a rib blocks whose end joints cross
    it; a joint at V 0.5 (`MEMBER_BAND`), the edge a member's faces start
    from."""
    n = 2 * PX
    courses = (26, 50, 52, 52, 52, 24)
    s = rock.rubble(
        n,
        n,
        6401,
        courses,
        44,
        80,
        ((3, 0.18), (4, 0.26), (5, 0.26), (6, 0.2), (7, 0.1)),
        bed_wander=0.4,
        end_wander=0.8,
        radius=(1.0, 2.0),
        joint=(0.9, 1.3),
        rag=0.4,
        swell=1.0,
        relief=1.0,
        clear=8,
        split=0.0,
    )
    s.tone = shaded(s, swell=3.0, relief=2.2, planes=0.55)
    # Where two blocks of one course meet (a post's drums, one on the
    # next), a hairline crack as in the walls' columns, never a mortar
    # joint: a post is a column of the walls' rock cracked across, not a
    # stack of masonry. Drawn in the walls' way, on the sheet turned so
    # its courses stand as the walls' columns do.
    edges = np.concatenate([[0], np.cumsum(courses)])
    course = np.searchsorted(edges, np.arange(n), side="right") - 1
    t = rock.Rubble(n, n, 6405)
    t.id, t.depth, t.tone, t.joint, t.stones = s.id.T.copy(), s.depth.T.copy(), s.tone.T.copy(), s.joint.T.copy(), s.stones
    hairline_cracks(t, course, np.array([st_col(t, i, course) for i in range(len(t.stones))]), np.random.default_rng(6407))
    s.id, s.tone, s.joint = t.id.T.copy(), t.tone.T.copy(), t.joint.T.copy()
    rock._marks(s, pits=0.9, chips=0.5, cracks=0.3)
    vesicles(np.random.default_rng(6403), s.tone, s.joint, 0.9)
    return rock.grit(coloured(np.clip(s.tone, 0, TOP)), rock.grit_field(6401, n, n), amount=0.26, specks=0.016)


# The seam rising through a metre of the wall (`detail.png`): its runs.
SEAM = [
    (60.0, PX - 1, 8, 3.6, 0.5, 0.05),
    (63.0, 74, 36, 1.8, 0.3, -0.35),
    (64.0, 44, 4, 1.4, 0.3, 0.3),
    (58.0, PX - 1, 100, 2.4, 1.0, -0.6),
]


def fissure(wall_px: np.ndarray) -> np.ndarray:
    """A metre of the wall with a seam of lava rising through it: a ragged
    fissure from the floor up most of the wall, branching, molten at its
    core, the drums round it lit by it in two rings a step apart."""
    out = wall_px[:, :PX].copy()
    width = seam_width(PX, PX, SEAM, 6501)
    return heat_halo(out, width, 16.0, 6503)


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
    _, wall_px = wall()
    grain = rock.grit_field(6109, PX, WALL_CELLS * PX)
    out = {
        "wall": rock.grit(wall_px, grain, amount=0.1, specks=0.006),
        "ground": ground(),
        "ceiling": honeycomb(),
        "structure": blocks(),
        "detail": rock.grit(fissure(wall_px), grain, amount=0.1, specks=0.006),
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
