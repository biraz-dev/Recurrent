#!/usr/bin/env python3
"""The Ember deep's own rock, drawn texel by texel.

    python3 tools/make_ember_stage.py [--preview DIR]

The Ember deep is cut through old lava: black basalt that cooled into
columns, cracked across and split along its joints, its floor a crust of
plates the flow broke into as it set, ash drifted against the feet of the
walls, and here and there a seam still molten. A "metre" here is the
game's unit, a wall's height and a cell's breadth; every surface is drawn
at 128 texels a metre as a painter places it.

The walls are columnar basalt (`columns`): upright columns a fifth to a
tenth of the wall wide, each showing three of its faces, the one turned
to the light a tone or two over the one facing out, the one turned away
two under, with lit arrises where they meet; each column stacked in
drums, a tone darker at each drum's foot; the columns are cracked across
every so often (a dark crack,
the stone under it chipped and lit along its top, the stone over it in
shade), the joints between them near black, wide where a column has
spalled. Vesicles (gas holes, a dark texel or two with a lit lower lip)
pit the faces. Ash rises from the floor in stepped drifts; soot darkens
the tops. Overhead the same columns end on, a honeycomb of their cut
ends (`honeycomb`). Underfoot the crust's plates, flat and each its own
value, ash lying over them in drifts and packed into their joints.

Colour. One ramp of twelve (`BASALT`): near-black joints with a cold cast,
a neutral dark grey through the middle, an ash-grey at the top, nearly
unsaturated throughout, so the red light carries the place. The one hot
colour is the lava (`LAVA`), drawn only in the fissure let into a wall
(`detail.png`); the game makes those texels glow (`level.rs`,
`lava_mask`) and nothing else in the rock is hot enough to.

Every surface then takes the rock's grain (`grit`, shared with the
catacombs' tool: each texel a little lighter or darker than the next, pale
grains and dark pits), so the stone reads gritty and hand-placed at the
game's size, never smooth. Nothing is filtered or scaled; every texture
wraps on itself. It writes, under
crates/zrpg/assets/stages/volcanic-wildlands/:

    wall.png       256 x 128   columnar basalt, two metres of it: columns
                               a fifth to a tenth of a metre wide, three
                               faces and two lit arrises, cracked into
                               drums, vesicles, ash drifted low, soot high
    ground.png     256 x 256   the crust: plates of basalt a quarter to
                               two fifths of a metre, flat, each its own value, ash
                               in drifts over them and packed in the joints
    ceiling.png    256 x 256   the columns' ends overhead: a honeycomb of
                               cut ends a sixth of a metre across, soot
                               lying in broad dabs
    structure.png  256 x 256   the columns again, laid along the members
                               (the teeth and their columns, the arch's
                               ring, a lantern's cage), at twice the
                               walls' texels, a joint at V 0.5
    detail.png     128 x 128   a cell of the wall with a seam of lava
                               rising through it: the columns split along a
                               ragged fissure, molten at its core, the rock
                               at its lips scorched red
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


def columns(w: int, h: int, seed: int, wide: tuple[int, int], cracks: tuple[int, int], values: tuple[int, int]) -> tuple[np.ndarray, np.ndarray]:
    """A sheet `w` x `h` of upright basalt columns (wrapping both ways):
    each `wide` texels across, cracked across every `cracks` texels, its
    value a tone in `values`. Returns the tones and where the joints are."""
    rng = np.random.default_rng(seed)
    # The columns' left edges, wrapping.
    for _ in range(2000):
        xs_ = [0]
        while xs_[-1] < w:
            xs_.append(xs_[-1] + int(rng.integers(wide[0], wide[1] + 1)))
        if wide[0] <= w - xs_[-2] <= wide[1]:
            xs_[-1] = w
            break
    else:
        raise RuntimeError("no columns fit")
    edges = xs_
    tone = np.zeros((h, w), dtype=np.int64)
    joint = np.zeros((h, w), dtype=bool)
    ys = np.arange(h)
    rag = rock.noise(rng, h, w, 3)
    field = rock.noise(rng, h, w, 9) * 0.9 + rock.noise(rng, h, w, 4) * 0.45
    plane = np.select([field > 0.7, field > -0.7], [1, 0], -1)
    last = None
    for c in range(len(edges) - 1):
        x0, x1 = edges[c], edges[c + 1]
        cw = x1 - x0
        for _ in range(3):
            base = int(rng.integers(values[0], values[1] + 1))
            if base != last:
                break
        last = base
        # Three of its faces show: the one turned to the light, the one
        # facing out and the one turned away, two arrises between them.
        ridge = x0 + max(1, int(round(cw * rng.uniform(0.2, 0.34))))
        ridge2 = x0 + int(round(cw * rng.uniform(0.6, 0.76)))
        # The cracks across it: where (from its top) and how they lean.
        cuts = []
        y = int(rng.integers(0, cracks[1]))
        start = y
        while True:
            cuts.append((y, rng.uniform(-0.22, 0.22)))
            y += int(rng.integers(cracks[0], cracks[1] + 1))
            if y >= start + h - cracks[0] // 2:
                break
        # Each segment between two cracks: a value of its own, near the
        # column's.
        seg_tone = [base + int(rng.choice([-1, 0, 0, 0, 1])) for _ in cuts]
        for x in range(x0, x1):
            u = x - x0
            # Which segment each row is in, along this column of texels.
            line = np.array([(cy + lean * (u - cw / 2)) for cy, lean in cuts])
            rel = (ys[:, None] - line[None, :]) % h  # rows below each crack
            seg = np.argmin(rel, axis=1)
            below = rel[np.arange(h), seg]
            t = np.array(seg_tone)[seg]
            # The face to the light (left) a tone or two up, the one facing
            # out as it is, the one turned away two down; the arris
            # between the first two lit, the second a tone up.
            if x < ridge:
                t = t + 1 + (u <= 1)
            elif x == ridge:
                t = t + 3
            elif x < ridge2:
                t = t
            elif x == ridge2:
                t = t + 1
            else:
                t = t - 2 - (x >= x1 - 2)
            # Under a crack the stone is chipped and lit along its top;
            # over the next one it falls into shade.
            above = np.array([(line[(s + 1) % len(line)] - ys[i]) % h for i, s in enumerate(seg)])
            t = np.where(below == 1, t + 3, t)
            t = np.where((below == 2) & (u < cw - 2), t + 1, t)
            t = np.where(above <= 1.0, t - 1, t)
            # Each drum of the column a low pillow: the foot of it a tone
            # darker, so a column reads as stacked drums, never a plank.
            seglen = (line[(seg + 1) % len(line)] - line[seg]) % h
            t = np.where((below > 2) & (above > 1.0) & (above < seglen * 0.28), t - 1, t)
            # The face broken into a few flat planes, a tone apart.
            t = t + plane[:, x]
            crack = below < 1
            tone[:, x] = t
            joint[:, x] = crack
        # The joint between this column and the next: a texel or two of
        # near black, ragged.
        for x in (x1 - 1,):
            tone[:, x % w] = np.where(rag[:, x % w] > 0.3, 1, 0)
            joint[:, x % w] = True
        # Where the column's edge has spalled the joint is wider.
        wider = rag[:, x0 % w] > 0.2
        tone[wider, x0 % w] = 1
        joint[wider, x0 % w] = True
        wider2 = rag[:, (x1 - 2) % w] > 0.6
        tone[wider2, (x1 - 2) % w] = 1
        joint[wider2, (x1 - 2) % w] = True
    tone = np.where(joint & (tone > 1), 1, tone)
    return tone, joint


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


def wall_tones() -> tuple[np.ndarray, np.ndarray]:
    tone, joint = columns(2 * PX, PX, 6101, (13, 26), (10, 30), (3, 7))
    rng = np.random.default_rng(6103)
    spalls(rng, tone, joint, 9, (3, 6))
    vesicles(rng, tone, joint, 1.2)
    # The sheet's edge falls inside a column's face, not on a joint: the
    # wall wraps with no seam (a joint at the edge read as a seam).
    tone, joint = np.roll(tone, WRAP_SHIFT, axis=1), np.roll(joint, WRAP_SHIFT, axis=1)
    return np.clip(tone, 0, TOP), joint


WRAP_SHIFT = 7


def ground() -> np.ndarray:
    """The crust: plates of basalt a quarter to half a metre, flat, each
    its own value, lit along their upper and left edges, ash drifted over
    them and packed into their joints."""
    n = 2 * PX
    s = rock.rubble(
        n,
        n,
        6203,
        (30, 34, 28, 36, 32, 30, 34, 32),
        28,
        54,
        ((2, 0.08), (3, 0.2), (4, 0.26), (5, 0.24), (6, 0.14), (7, 0.08)),
        bed_wander=2.0,
        end_wander=2.0,
        radius=(1.0, 2.5),
        joint=(1.1, 1.8),
        rag=0.6,
        swell=1.6,
        relief=1.4,
        planes=0.6,
        pits=1.6,
        chips=0.6,
        cracks=0.6,
        clear=10,
        layout="random",
    )
    px = coloured(s.tone)
    rng = np.random.default_rng(6209)
    # Ash packed into the joints, and lying over the plates in drifts.
    packed = s.joint & (rock.noise(rng, n, n, 12) > 0.15) & (rng.random((n, n)) < 0.55)
    px[packed] = BASALT[4]
    drift = np.clip((rock.noise(rng, n, n, 48) - 0.3) * 1.3 + rock.noise(rng, n, n, 6) * 0.15, 0, 1)
    px = rock.stepped(px, drift, ASH, (0.16, 0.3))
    return rock.grit(px, rock.grit_field(6211, n, n), amount=0.14, specks=0.012)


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
    tone = np.where(joint, np.where(edge < 0.4, 0, 1), tone)
    vesicles(rng, tone, joint, 0.9)
    px = coloured(np.clip(tone, 0, TOP))
    soot = np.clip((rock.noise(rng, n, n, 64) - 0.2) * 1.4, 0, 1)
    px = rock.stepped(px, np.where(joint, 0, soot), None, (0.16, 0.3))
    return rock.grit(px, rock.grit_field(6313, n, n), amount=0.12, specks=0.008)


# The band of the broken basalt the members show (its bottom V): a course
# of it lies over these rows.
MEMBER_BAND = kits.OWN_BAND["volcanic-wildlands"]


def blocks() -> np.ndarray:
    """The basalt for the members (the teeth, their columns, the arch's
    ring, a lantern's cage), a metre square at twice the walls' texels:
    the walls' columns again, laid along the member (a member's texture
    runs along U, `depth::Surface::Dressed`), so an upright is columns
    standing, a tooth across the ceiling a column lying, each cracked
    into drums; a joint between two columns at V 0.5 (`MEMBER_BAND`),
    the edge a member's faces start from."""
    n = 2 * PX
    tone, joint = columns(n, n, 6401, (22, 34), (22, 60), (3, 6))
    vesicles(np.random.default_rng(6403), tone, joint, 0.8)
    # Columns along U, a joint at V 0.5 (the sheet's columns start at 0).
    tone = np.roll(tone.T, round(MEMBER_BAND * n), axis=0)
    return rock.grit(coloured(np.clip(tone, 0, TOP)), rock.grit_field(6401, n, n), amount=0.12, specks=0.008)


def fissure(wall_tone: np.ndarray, wall_px: np.ndarray) -> np.ndarray:
    """A cell of the wall with a seam of lava rising through it: a ragged
    fissure from the floor up most of the wall, branching, molten at its
    core (yellow, then orange, then red at its edges), the basalt at its
    lips scorched a dull red and in shade where the rock overhangs it."""
    rng = np.random.default_rng(6501)
    out = wall_px[:, :PX].copy()
    h, w = PX, PX
    width = np.full((h, w), -99.0)
    ys, xs = np.mgrid[0:h, 0:w].astype(float)

    def run(x: float, y0: int, y1: int, w0: float, w1: float, drift: float) -> None:
        nonlocal width
        wob = rock.wave(rng, h, 12) * 4 + rock.wave(rng, h, 4) * 1.2
        for y in range(y0, y1, -1):
            f = (y0 - y) / max(1, y0 - y1)
            half = w0 + (w1 - w0) * f
            cx = x + drift * (y0 - y) + wob[y]
            d = np.abs(xs[y] - cx)
            width[y] = np.maximum(width[y], half - d)

    run(60, h - 1, 10, 4.2, 0.6, 0.05)
    run(64 + 0.05 * 60, 70, 34, 2.0, 0.4, -0.35)
    run(60 + 0.05 * 90, 40, 6, 1.6, 0.3, 0.3)
    run(58, h - 1, 100, 2.0, 1.0, -0.6)
    core = width > 0
    heat = np.clip(width / 3.5, 0, 1)
    lava = np.select([heat > 0.75, heat > 0.45, heat > 0.15], [4, 3, 2], 1)
    # The lips: the rock either side scorched, a band two to four texels.
    lip = (width > -3.2 - rock.noise(rng, h, w, 6) * 1.2) & ~core
    near = (width > -1.2) & ~core
    out[lip] = (out[lip].astype(float) * 0.55 + np.array(LAVA[0], float) * 0.45).astype(np.uint8)
    out[near] = LAVA[0]
    out[core] = LAVA[lava[core]]
    # Shade where the rock overhangs: the texel over each lip on the left
    # side of the seam (the light comes from the upper left).
    shade = near & ~np.roll(near | core, 1, 1) & (np.roll(core, -2, 1))
    out[shade] = BASALT[1]
    return out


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
    rim = 20 + rock.noise(rng, n, n, 10) * 6
    # Most of it burns orange; only its heart, and a vein or two through
    # the melt, burns to the yellow core (a few of its texels).
    melt = np.clip((rim - d) / 8, 0, 1) * 0.62
    veins = (np.abs(rock.noise(rng, n, n, 7)) < 0.07) & (d < rim - 4)
    heart = np.clip((7 + rock.noise(rng, n, n, 4) * 2 - d) / 3, 0, 1)
    heat = np.maximum(heat, np.maximum(melt, np.maximum(heart, np.where(veins, 0.95, 0))))
    # Cracks out from the pool: the crust's own joints near it burn, the
    # further out the fewer and the cooler.
    reach = 56 + rock.noise(rng, n, n, 24) * 10
    spokes = np.cos(ang * 7 + rock.noise(rng, n, n, 16) * 2.5) > 0.2
    burning = s.joint & (d < reach) & (spokes | (d < 34))
    heat = np.maximum(heat, np.where(burning, np.clip(1.15 - d / reach, 0.12, 0.9), 0))
    # A few plates still floating in the pool, dark on the melt.
    floating = (~s.joint) & (d < 16) & (rock.noise(rng, n, n, 6) > 0.25)
    heat = np.where(floating, 0.0, heat)
    lava = heat > 0
    # Pure red, its value the heat (the shader reads red over blue).
    red = np.clip(0.12 + heat * 0.4, 0, 1)
    out[lava] = np.stack([np.round(red[lava] * 255), np.zeros(lava.sum()), np.zeros(lava.sum())], axis=1).astype(np.uint8)
    return out


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    tone, _ = wall_tones()
    wall_px = weathered(coloured(tone), 6107)
    grain = rock.grit_field(6109, PX, 2 * PX)
    out = {
        "wall": rock.grit(wall_px, grain, amount=0.1, specks=0.006),
        "ground": ground(),
        "ceiling": honeycomb(),
        "structure": blocks(),
        "detail": rock.grit(fissure(tone, wall_px), grain, amount=0.1, specks=0.006),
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
