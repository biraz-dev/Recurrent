#!/usr/bin/env python3
"""The Ember deep's own rock, drawn texel by texel.

    python3 tools/make_ember_stage.py [--preview DIR]

The Ember deep is cut through old lava: black basalt that cooled into
columns, cracked across and split along its joints, its floor a crust of
plates the flow broke into as it set, ash drifted against the feet of the
walls, and here and there a seam still molten. A "metre" here is the
game's unit, a wall's height and a cell's breadth; every surface is drawn
at 128 texels a metre as a painter places it.

The walls are a lava flow cut through, never laid (`wall_sheet`). Below,
the colonnade (`columns`): broad columns of irregular widths that lean
and fan, their long joints near-black and wandering, each broken across
by curved, leaning ball-and-socket fractures at irregular heights (some
running only part of the way across), never level with the next
column's, so nothing reads as a bed or a course; each column a prism, the
face turned to the light a tone up, a lit arris, the face turned away two
down. The columns end at every height under the entablature, their ends
broken off aslant. Above, the entablature (`fractured`): where the flow's
top cooled fast, a hackly mass of small, long, flat-broken pieces fanning
every way, the flow's bands (`banding`) running on through them and a
few dark threads of them crossing the columns too, gas holes strung along
them. Vesicles and spalls pit the faces; ash rises from the floor in
stepped drifts; soot darkens the tops. Overhead the flow's underside
(`roof`): rough rock broken into pieces of every size, whole stretches
sagging and lifting, a few hanging proud and a few fallen out to black
hollows, long cooling cracks across. Underfoot the crust's plates, flat
and hard-edged, each its own value, worn and pitted, ash packed into
their joints. The members (`blocks`) are the colonnade laid along them:
long columns of the rock broken by the same curved, leaning fractures.

Colour. One ramp of twelve (`BASALT`): near-black joints with a cold cast,
a neutral dark grey through the middle, an ash-grey at the top, nearly
unsaturated throughout, so the red light carries the place. The one hot
colour is the lava (`LAVA`): a seam rising through a metre of the wall
(`detail.png`, laid flush in the game) and a small vein low in one metre
of the wall's four, crusted where it runs thin, each with the rock round
it lit by it in two rings a step apart that fall on the rock's own relief
(`heat_halo`); the game makes the red in those texels glow
(`level.rs`, `lava_mask`) and nothing else in the rock is hot enough to.

Every surface then takes the rock's grain (`grit`, shared with the
catacombs' tool: each texel a little lighter or darker than the next, pale
grains and dark pits), so the stone reads gritty and hand-placed at the
game's size, never smooth. Nothing is filtered or scaled; every texture
wraps on itself, and every metre of the wall meets every other on the
same joint. It writes, under
crates/zrpg/assets/stages/volcanic-wildlands/:

    wall.png       512 x 128   a lava flow cut through, four metres of it,
                               a long joint on every metre's edge: a
                               colonnade of leaning columns broken by
                               curved fractures, ending at every height
                               under a hackly, flow-banded entablature;
                               vesicles, ash drifted low, soot high, a
                               crusted vein of lava low in its third metre
    ground.png     256 x 256   the crust: plates of basalt a third to half
                               a metre, flat and hard-edged, each its own
                               value, ash packed in the joints
    ceiling.png    256 x 256   the flow's underside: rough rock broken
                               into pieces of every size, sagging and
                               lifting, proud pieces and fallen hollows,
                               cooling cracks, soot in broad dabs
    structure.png  256 x 256   the colonnade laid along the members (the
                               beams and their posts, the arch's ring, a
                               lantern's cage): long columns broken by
                               curved, leaning fractures, at twice the
                               walls' texels, a long joint at V 0.5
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


def inner_depth(joint: np.ndarray, steps: int = 8) -> np.ndarray:
    """How many texels each texel lies inside its piece of rock, counted
    in from the nearest joint (wrapping), up to `steps`."""
    d = np.zeros(joint.shape)
    cur = ~joint
    for _ in range(steps):
        d += cur
        cur = cur & np.roll(cur, 1, 0) & np.roll(cur, -1, 0) & np.roll(cur, 1, 1) & np.roll(cur, -1, 1)
    return d


def columns(
    h: int,
    w: int,
    seed: int,
    widths: tuple[int, ...],
    drum: tuple[int, int],
    lean: float,
    tilt: float,
    bow: float,
    master: int | None = None,
    partial: float = 0.0,
) -> dict[str, np.ndarray]:
    """A colonnade of basalt columns `widths` texels across, stood side by
    side over a sheet `h` x `w` (wrapping both ways), as a flow cooled
    into them: no column is plumb (they fan, up to `lean` texels a row,
    most in the middle of each `master` texels, none at its edges, where a
    long joint runs straight so any stretch stands beside any other), and
    their long joints wander. Each column is broken across by fractures
    `drum` texels apart, never level and never straight: each leans by up
    to `tilt` a texel and bows up or down by up to `bow` texels across the
    column, the curved ball-and-socket joints of cooled basalt, so no
    fracture lines up with the next column's and nothing reads as a bed;
    the share `partial` of them run only part of the way across (a crack
    that has not parted the rock), so a column is no stack of blocks.

    Returns the column (`col`), the piece (`id`, a column's drums
    numbered from 0), whether a texel is in a long joint (`long`) or a
    fracture (`crack`), and how far across its column it lies (`frac`)."""
    rng = np.random.default_rng(seed)
    n = len(widths)
    assert sum(widths) == w
    yi = np.arange(h)
    x0s = np.concatenate([[0], np.cumsum(widths)[:-1]]).astype(float)
    J = np.zeros((n, h))
    for k, x0 in enumerate(x0s):
        if master is not None and x0 % master == 0:
            J[k] = x0
            continue
        # The fan: no lean at a master joint, most between two.
        phase = (x0 % master) / master if master else rng.random()
        fan = lean * np.sin(np.pi * phase) * (1 if (x0 // (master or w)) % 2 == 0 else -1)
        wob = rock.wave(rng, h, int(rng.integers(10, 26))) * 1.1
        J[k] = x0 + fan * (yi - h / 2) + wob
    xs = np.arange(w, dtype=float)
    col = (xs[None, None, :] >= J[:, :, None]).sum(0) - 1
    col = np.where(col < 0, n - 1, col)
    left = J[col, yi[:, None]]
    left = np.where(left > xs[None, :] + 1e-6, left - w, left)
    nxt = (col + 1) % n
    right = J[nxt, yi[:, None]] + np.where(nxt == 0, w, 0)
    span = right - left
    rel = xs[None, :] - left
    long = (rel < 1.0) | (span - rel <= 1.0)
    frac = np.clip(rel / span, 0, 1)
    ids = np.zeros((h, w), dtype=np.int64)
    crack = np.zeros((h, w), dtype=bool)
    ys = np.arange(h, dtype=float)[:, None]
    for c in range(n):
        on = col == c
        ends = sorted(rock.lay(rng, h, drum[0], drum[1], [], 0))
        best = np.full((h, w), np.inf)
        owner = np.zeros((h, w), dtype=np.int64)
        across = 2 * frac - 1
        part = np.zeros((h, w), dtype=bool)
        for i, e in enumerate(ends):
            t = rng.uniform(-tilt, tilt)
            b = rng.uniform(-bow, bow)
            line = e + t * (rel - span / 2) + b * (across**2 - 0.5)
            below = (ys - line) % h
            if i > 0 and rng.random() < partial:
                # From one side, part of the way across.
                reach = rng.uniform(0.35, 0.7)
                side = frac < reach if rng.random() < 0.5 else frac > 1 - reach
                part |= on & side & (below < 1.0)
                continue
            closer = below < best
            owner = np.where(closer, i, owner)
            best = np.where(closer, below, best)
        ids = np.where(on, owner, ids)
        crack |= on & ((best < 1.0) | part)
    return {"col": col, "id": ids, "long": long, "crack": crack & ~long, "frac": frac, "span": span}


def fractured(
    h: int,
    w: int,
    seed: int,
    spacing: float,
    stretch: float,
    angle: np.ndarray,
    jag: float,
    joint: float,
    sizes: tuple[float, float] = (1.0, 1.0),
) -> tuple[np.ndarray, np.ndarray]:
    """Rock broken into irregular pieces as basalt splits when it cools
    (wrapping both ways): each texel belongs to the nearest of a scatter
    of seeds about `spacing` apart, measured in a metric drawn out
    `stretch` times along the seed's own `angle` (radians from the
    horizontal, read off the `angle` field at the seed), so the pieces
    are long blocks that lean and fan; a seed's reach is scaled by one of
    `sizes` at random, so big pieces lie among small ones. The joints
    between them run `joint` either side of the midline, ragged by `jag`.
    Returns each texel's piece and its distance in from the joint."""
    rng = np.random.default_rng(seed)
    gy = max(1, round(h / spacing))
    gx = max(1, round(w / spacing))
    sy, sx = h / gy, w / gx
    seeds = []
    for r in range(gy):
        for c in range(gx):
            if rng.random() < 0.12:
                continue
            seeds.append(((c + 0.5 * (r % 2) + rng.uniform(-0.42, 0.42)) * sx % w, (r + rng.uniform(-0.42, 0.42)) * sy % h))
    ys, xs = np.mgrid[0:h, 0:w].astype(float)
    best = np.full((h, w), np.inf)
    second = np.full((h, w), np.inf)
    owner = np.zeros((h, w), dtype=np.int64)
    for i, (cx, cy) in enumerate(seeds):
        a = angle[int(cy) % h, int(cx) % w]
        dx = (xs - cx + w / 2) % w - w / 2
        dy = (ys - cy + h / 2) % h - h / 2
        u = dx * np.cos(a) + dy * np.sin(a)
        v = -dx * np.sin(a) + dy * np.cos(a)
        scale = rng.uniform(*sizes)
        d = np.sqrt((u / stretch) ** 2 + v**2) / scale
        closer = d < best
        second = np.where(closer, best, np.minimum(second, d))
        owner = np.where(closer, i, owner)
        best = np.where(closer, d, best)
    edge = (second - best) / 2 + rock.noise(rng, h, w, 3) * jag + rock.noise(rng, h, w, 7) * jag * 0.6
    return owner, edge


def as_rubble(ids: np.ndarray, joint: np.ndarray, tone_of: np.ndarray, seed: int) -> rock.Rubble:
    """A sheet of pieces (`ids`, any numbering) with its joints, as the
    catacombs' rubble holds one, each piece a tone from `tone_of` (by its
    piece's own number in `ids`, sorted)."""
    h, w = ids.shape
    s = rock.Rubble(w, h, seed)
    flat, inverse = np.unique(np.where(joint, -1, ids), return_inverse=True)
    inverse = inverse.reshape(h, w)
    s.joint = joint.copy()
    s.id = np.where(joint, -1, inverse - (1 if flat[0] == -1 else 0))
    s.depth = inner_depth(joint)
    lookup = dict(zip(np.unique(ids), tone_of))
    s.stones = [{"tone": int(lookup.get(v, 4))} for v in flat if v != -1]
    return s


def banding(rng: np.random.Generator, h: int, w: int, period: float, wander: float) -> np.ndarray:
    """Flow bands: the layering the lava kept as it set, wavy lines a few
    texels apart pinching and swelling, running on through every fracture
    that cuts them (the rock split after the bands were laid): +1 where a
    band is lighter, -1 where darker, 0 between."""
    lift = rock.noise(rng, h, w, 48) * wander + rock.noise(rng, h, w, 16) * wander * 0.35
    ys = np.arange(h, dtype=float)[:, None]
    p = period * (1 + 0.25 * rock.noise(rng, h, w, 64))
    s = np.sin(2 * np.pi * (ys + lift) / p)
    thick = rock.noise(rng, h, w, 20)
    return np.where(s > 0.62 - 0.2 * thick, 1, np.where(s < -0.7 + 0.15 * thick, -1, 0))


# The wall's columns from the left of each metre (a long joint on every
# metre's edge, so any metre of it, the seam's among them, stands beside
# any other): narrow and broad among each other, as a colonnade cools.
WALL_CELLS = 4
COLUMN_WIDTHS = (
    (16, 27, 19, 31, 14, 21),
    (23, 15, 29, 18, 25, 18),
    (19, 32, 14, 22, 26, 15),
    (28, 17, 21, 15, 30, 17),
)
WALL_VALUES = ((3, 0.16), (4, 0.26), (5, 0.26), (6, 0.2), (7, 0.12))
# Where each column ends and the entablature above begins (its row, from
# the top of the metre): most a third to half the wall up, a few running
# nearly to the roof, a few broken off low.
COLUMN_TOPS = ((0.55, (34, 56)), (0.27, (12, 30)), (0.18, (58, 76)))


def wall_sheet() -> rock.Rubble:
    """Four metres of a lava flow as it cooled, cut through: below, a
    colonnade of broad columns that lean and fan, each broken across by
    curved joints; above, where the flow's top cooled faster, the
    entablature, a hackly mass of small pieces fanning every way with the
    flow's bands running on through them; the columns end under it at
    every height, their ends broken off aslant. Rock that was never laid:
    no bed, no course, nothing square."""
    h, w = PX, WALL_CELLS * PX
    widths = tuple(x for cell in COLUMN_WIDTHS for x in cell)
    assert all(sum(c) == PX for c in COLUMN_WIDTHS)
    rng = np.random.default_rng(6101)
    # Broken across a third to a half metre apart, a good share only part of
    # the way: fewer cross joints than that read, near the eye, as dark
    # scribbles over the rock rather than columns.
    cols = columns(h, w, 6103, widths, (22, 48), lean=0.07, tilt=0.28, bow=3.2, master=PX, partial=0.35)
    n = len(widths)
    shares = np.array([p for p, _ in COLUMN_TOPS])
    which = rng.choice(len(COLUMN_TOPS), size=n, p=shares / shares.sum())
    tops = np.array([rng.uniform(*COLUMN_TOPS[k][1]) for k in which])
    slopes = rng.uniform(-0.45, 0.45, n)
    frac = cols["frac"]
    ys = np.arange(h, dtype=float)[:, None]
    top = tops[cols["col"]] + slopes[cols["col"]] * (frac - 0.5) * 20 + rock.noise(rng, h, w, 4) * 1.3
    lower = ys > top
    # The long joints that bound every metre run the full height, through
    # the entablature as well: a master joint of the flow.
    at = np.arange(w) % PX
    master = np.broadcast_to(((at == 0) | (at == PX - 1))[None, :], (h, w))
    # The entablature: pieces of many sizes, longer than broad, fanning,
    # with fine joints (broad black joints between small pieces read, near
    # the eye, as a leopard's spots over the rock).
    angle = np.pi / 2 + rock.noise(rng, h, w, 40) * 1.2 + rock.noise(rng, h, w, 14) * 0.4
    ent, ent_edge = fractured(h, w, 6107, 12.0, 1.9, angle, 0.25, 0.6, sizes=(0.6, 1.5))
    ent_joint = ent_edge < 0.42
    # The column's broken end: a joint along it.
    rim = lower & ~np.roll(lower, 1, 0)
    joint = np.where(lower, cols["long"] | cols["crack"] | rim, ent_joint) | master
    ids = np.where(lower, cols["col"] * 100 + cols["id"], 100_000 + ent)
    uniq = np.unique(ids)
    col_tone = rng.choice([v for v, _ in WALL_VALUES], size=n, p=np.array([p for _, p in WALL_VALUES]) / sum(p for _, p in WALL_VALUES))
    for k in range(1, n):
        if col_tone[k] == col_tone[k - 1]:
            col_tone[k] = int(np.clip(col_tone[k] + rng.choice([-1, 1]), 3, 7))
    tone_of = np.array(
        [
            (col_tone[v // 100] if v < 100_000 else rng.choice([3, 4, 5, 5, 6, 6])) + rng.choice([-1, 0, 0, 0, 1])
            for v in uniq
        ]
    )
    s = as_rubble(ids, joint, tone_of, 6109)
    # The columns' faces swell a little; the entablature's broke flat, in
    # planes.
    s.tone = np.where(lower, shaded(s, swell=2.2, relief=1.8, planes=0.55), shaded(s, swell=1.0, relief=0.9, planes=0.85))
    stone = ~s.joint
    # Each column a prism: the face turned to the light a tone up, a lit
    # arris, the face turned away two down.
    ridge = 0.3 + 0.1 * np.sin(cols["col"] * 2.3)
    arris = lower & stone & (np.abs(frac - ridge) * cols["span"] < 0.6)
    s.tone = np.where(lower & stone & (frac > 0.05) & (frac < ridge), s.tone + 1, s.tone)
    s.tone = np.where(arris, s.tone + 2, s.tone)
    s.tone = np.where(lower & stone & (frac > 0.74), s.tone - 2, s.tone)
    # The flow's bands, through every piece: strong in the entablature,
    # a few dark threads crossing the columns too (they were cut from the
    # same flow).
    bands = banding(rng, h, w, 6.5, 7.0)
    # Only here and there: bands running unbroken through every piece of
    # it read, near the eye, as the grain of wood.
    patchy = rock.noise(rng, h, w, 18) > 0.05
    s.tone = np.where(stone & ~lower & patchy, s.tone + bands, s.tone)
    s.tone = np.where(stone & lower & (bands < 0) & (rock.noise(rng, h, w, 30) > 0.1), s.tone - 1, s.tone)
    s.tone = np.clip(s.tone, 0, TOP)
    rock._marks(s, pits=0.8, chips=0.5, cracks=0.22)
    spalls(rng, s.tone, s.joint, 8, (3, 6))
    vesicles(rng, s.tone, s.joint, 0.7)
    # Gas holes strung along the bands in the entablature.
    vrow = (bands > 0) & ~lower & stone & (rng.random((h, w)) < 0.03)
    s.tone = np.where(vrow, np.maximum(1, s.tone - 3), s.tone)
    s.tone = np.clip(s.tone, 0, TOP)
    # Every metre's edge the same joint, two texels either side of it, so
    # any metre stands beside any other (the seam's beside its wall).
    for k in range(1, WALL_CELLS):
        for a in (s.tone, s.joint):
            a[:, k * PX : k * PX + EDGE] = a[:, :EDGE]
            a[:, k * PX - EDGE : k * PX] = a[:, w - EDGE :]
    return s


EDGE = 2


def heat_halo(out: np.ndarray, width: np.ndarray, reach: float, seed: int) -> np.ndarray:
    """Lava along a seam (`width` > 0 inside it, the more the hotter) and
    the rock round it lit by it. The melt is crusted: where it runs thin a
    skin of black crust floats on it, broken into plates, the melt showing
    red between them, and only its widest stretches burn open, orange to a
    yellow core. Round it the lips a dull red, then the rock lit in two
    rings, each a step weaker, laid in the dither, `reach` texels out at
    most, measured every way from the seam (not row by row, which drew a
    lit slab beside it): and lit as rock is, the faces turned up and the
    lit arrises catching most, the joints and hollows little, so the heat
    falls on the rock's own relief. The game makes the red in all of it
    glow (`level.rs` `lava_mask`: red well over blue), so the stone round
    a seam is lit by it in steps, never a cutout."""
    rng = np.random.default_rng(seed)
    h, w = width.shape
    out = out.copy()
    core = width > 0
    heat = np.clip(width / 2.4, 0, 1)
    lava = np.select([heat > 0.8, heat > 0.5, heat > 0.2], [4, 3, 2], 1)
    # How far from the seam, every way (wrapping), by growing it a texel
    # at a time.
    away = np.full((h, w), float(reach + 4))
    grown = core.copy()
    for k in range(1, int(reach) + 4):
        # Up and down without wrapping (a vein at the wall's foot does not
        # light the top of it), along it wrapping.
        up = np.zeros_like(grown)
        up[:-1] = grown[1:]
        down = np.zeros_like(grown)
        down[1:] = grown[:-1]
        grown = grown | up | down | np.roll(grown, 1, 1) | np.roll(grown, -1, 1)
        away = np.where(grown & (away > k), k, away)
    away = np.where(core, 0, away) + rock.noise(rng, h, w, 5) * 1.4
    d = np.tile(rock.BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w]
    lip = ~core & (away < 1.8)
    ring1 = ~core & ~lip & (away < reach * 0.5 + d * 1.0)
    ring2 = ~core & ~lip & ~ring1 & (away < reach + d * 1.5)
    luma = out.astype(float) @ [0.3, 0.59, 0.11]
    # The rock's own relief: a lit face or arris takes the heat, a joint
    # or a pit next to none.
    lifted = np.clip((luma - 14.0) / 70.0, 0.08, 1.25)[..., None]
    # A deep red-orange a step down from the lip, then a dull ember a step
    # down again, then the rock's own black-grey: the seam is crisp, its
    # light a narrow stepped edge. A wide, strong orange ring glowed as a
    # warm field round the seam, and the lava went diffuse inside it; a red
    # that burns past full turned salmon-pink where a torch lit it too.
    glow1 = np.array((150, 56, 16), float) * lifted
    glow2 = np.array((96, 40, 18), float) * lifted
    out[ring2] = np.clip(out[ring2] * 0.65 + glow2[ring2] * 0.35, 0, 255).astype(np.uint8)
    out[ring1] = np.clip(out[ring1] * 0.45 + glow1[ring1] * 0.55, 0, 255).astype(np.uint8)
    out[lip] = LAVA[0]
    out[core] = LAVA[lava[core]]
    # The crust: plates of black skin on the thinner melt.
    skin = core & (heat < 0.75) & (rock.noise(rng, h, w, 3) > 0.05)
    out[skin] = np.where(rock.noise(rng, h, w, 2)[skin, None] > 0.2, (52, 18, 12), (30, 13, 11)).astype(np.uint8)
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
    # Soot only a little way down: the entablature's own dark is enough,
    # and no row of the wall may read as a bed (`depth::coursing`).
    px = weathered(coloured(s.tone), 6107, soot_to=0.12)
    width = seam_width(PX, WALL_CELLS * PX, VEIN, 6111)
    px = heat_halo(px, width, 6.0, 6113)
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
    # Every plate's arrises cut crisp, one texel each: the edge toward the
    # light (up and left) caught three tones over the plate, the edge
    # away from it two under, so the crust reads plate by plate, hard and
    # flat, never a soft, filtered smear (a blind judge read the plates as
    # blurred down a passage).
    stone = ~s.joint
    base = np.array([st["tone"] for st in s.stones])[np.maximum(s.id, 0)]

    def other(dy: int, dx: int) -> np.ndarray:
        return np.roll(np.roll(s.id, dy, 0), dx, 1) != s.id

    lit = stone & (other(1, 0) | other(0, 1))
    away = stone & ~lit & (other(-1, 0) | other(0, -1))
    s.tone = np.where(lit, np.maximum(s.tone, base + 3), s.tone)
    s.tone = np.where(away, np.minimum(s.tone, base - 2), s.tone)
    s.tone = np.clip(s.tone, 1, TOP)
    px = coloured(s.tone)
    rng = np.random.default_rng(6209)
    # Ash packed into the joints, and lying thin over a few plates.
    packed = s.joint & (rock.noise(rng, n, n, 12) > 0.2) & (rng.random((n, n)) < 0.45)
    px[packed] = BASALT[4]
    drift = np.clip((rock.noise(rng, n, n, 48) - 0.5) * 1.2, 0, 1)
    drift = np.where(s.joint, 0, drift)
    px = rock.stepped(px, drift, ASH, (0.1, 0.18))
    return rock.grit(px, rock.grit_field(6211, n, n), amount=0.2, specks=0.02)


def roof() -> np.ndarray:
    """The flow's underside overhead, as it cooled and cracked: rough rock
    broken into pieces of every size, big slabs among small ones, leaning
    every way, each a lump lit on one side and sinking into shade on the
    other; whole stretches sagging lower (lighter) or lifted away (darker)
    so the roof reads as one rough mass, never a pattern of tiles; a few
    pieces hanging proud, a few fallen out to leave black hollows; long
    cooling cracks across it; soot in broad dabs."""
    n = 2 * PX
    rng = np.random.default_rng(6301)
    angle = rock.noise(rng, n, n, 64) * 3.0 + rock.noise(rng, n, n, 24) * 0.8
    owner, edge = fractured(n, n, 6303, 15.0, 1.5, angle, 0.55, 0.85, sizes=(0.5, 1.8))
    joint = edge < 0.85
    uniq = np.unique(owner)
    tone_of = rng.choice([2, 3, 3, 4, 4, 5], size=len(uniq))
    s = as_rubble(owner, joint, tone_of, 6305)
    s.tone = shaded(s, swell=3.4, relief=2.6, planes=0.6)
    stone = ~s.joint
    # The mass: whole stretches sag and lift.
    mass = np.round(rock.noise(rng, n, n, 72) * 1.6 + rock.noise(rng, n, n, 28) * 0.6)
    s.tone = np.where(stone, s.tone + mass.astype(np.int64), s.tone)
    pick = rng.random(len(s.stones))
    sid = np.maximum(s.id, 0)
    proud = stone & (pick < 0.12)[sid]
    socket = stone & (pick > 0.94)[sid]
    s.tone = np.where(proud, s.tone + 1, s.tone)
    deep = s.depth
    s.tone = np.where(socket, np.where(deep <= 2, 2, np.where(deep <= 3, 1, 0)), s.tone)
    # Long cooling cracks wandering across, lit along one lip.
    for _ in range(7):
        y, x = rng.uniform(0, n, 2)
        a = rng.uniform(0, np.pi)
        for _ in range(int(rng.integers(60, 160))):
            yi, xi = int(y) % n, int(x) % n
            s.tone[yi, xi] = 1
            s.tone[(yi + 1) % n, xi] = min(TOP, s.tone[(yi + 1) % n, xi] + 1)
            a += rng.normal(0, 0.25)
            y += np.sin(a)
            x += np.cos(a)
    s.tone = np.clip(s.tone, 0, TOP)
    rock._marks(s, pits=1.2, chips=0.6, cracks=0.5)
    vesicles(rng, s.tone, s.joint | socket, 1.0)
    px = coloured(np.clip(s.tone, 0, TOP))
    soot = np.clip((rock.noise(rng, n, n, 64) - 0.1) * 1.4, 0, 1)
    px = rock.stepped(px, np.where(s.joint | socket, 0, soot), None, (0.16, 0.3))
    return rock.grit(px, rock.grit_field(6313, n, n), amount=0.18, specks=0.014)


# The band of the broken basalt the members show (its bottom V): a course
# of it lies over these rows.
MEMBER_BAND = kits.OWN_BAND["volcanic-wildlands"]


def blocks() -> np.ndarray:
    """The basalt for the members (the ribs and their posts, the arch's
    ring, a lantern's cage), a metre square at twice the walls' texels:
    the walls' columns laid along the member (a member's texture runs
    along U, `depth::Surface::Dressed`), so a post is a column of the
    rock and a beam one lying on its side, each broken across by the same
    curved, leaning fractures as the walls' columns at every length,
    never squared ends, its arrises chipped, the flow's bands running
    along it. A long joint at V 0.5 (`MEMBER_BAND`), the edge a member's
    faces start from."""
    n = 2 * PX
    widths = (26, 50, 52, 52, 52, 24)
    assert sum(widths[:3]) == round(MEMBER_BAND * n)
    # Laid as the walls' colonnade, then turned on its side.
    cols = columns(n, n, 6401, widths, (22, 76), lean=0.0, tilt=0.5, bow=6.0, master=n // 2, partial=0.45)
    rng = np.random.default_rng(6403)
    joint = (cols["long"] | cols["crack"]).T
    ids = (cols["col"] * 100 + cols["id"]).T
    frac = cols["frac"].T
    uniq = np.unique(ids)
    col_tone = [4, 3, 4, 3, 4, 3]
    tone_of = np.array([col_tone[v // 100] + rng.choice([-1, 0, 0, 1]) for v in uniq])
    s = as_rubble(ids, joint, tone_of, 6405)
    s.tone = shaded(s, swell=2.6, relief=2.0, planes=0.55)
    stone = ~s.joint
    # Each a prism: the upper face a tone up, a lit arris, the lower face
    # turned away.
    s.tone = np.where(stone & (frac > 0.06) & (frac < 0.34), s.tone + 1, s.tone)
    s.tone = np.where(stone & (frac > 0.72), s.tone - 1, s.tone)
    s.tone = np.clip(s.tone, 0, TOP)
    rock._marks(s, pits=0.9, chips=0.9, cracks=0.4)
    spalls(rng, s.tone, s.joint, 10, (4, 8))
    vesicles(rng, s.tone, s.joint, 0.9)
    return rock.grit(coloured(np.clip(s.tone, 0, TOP)), rock.grit_field(6401, n, n), amount=0.18, specks=0.012)


# The seam rising through a metre of the wall (`detail.png`): its runs.
SEAM = [
    (60.0, PX - 1, 8, 4.2, 0.8, 0.05),
    (63.0, 74, 36, 1.8, 0.3, -0.35),
    (64.0, 44, 4, 1.4, 0.3, 0.3),
    (58.0, PX - 1, 100, 2.4, 1.0, -0.6),
]


def fissure(wall_px: np.ndarray) -> np.ndarray:
    """A metre of the wall with a seam of lava rising through it: a ragged
    fissure from the floor up most of the wall, branching, molten at its
    core, the rock round it lit by it in two narrow rings a step apart."""
    out = wall_px[:, :PX].copy()
    width = seam_width(PX, PX, SEAM, 6501)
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
    _, wall_px = wall()
    grain = rock.grit_field(6109, PX, WALL_CELLS * PX)
    out = {
        "wall": rock.grit(wall_px, grain, amount=0.1, specks=0.006),
        "ground": ground(),
        "ceiling": roof(),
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
