#!/usr/bin/env python3
"""The catacombs' own rock, drawn texel by texel.

    python3 tools/make_catacombs_stage.py [--preview DIR]

The catacombs are not built: they are tunnels cut through dull rock by
hand, and the graves are cut into their walls. A "metre" here is the
game's unit, a wall's height and a cell's breadth; every surface is drawn
at 128 texels a metre as a painter places it.

The walls are the living rock as the pick left it (`bedrock`): its beds
(strata) running through it, each its own thickness, shade and hue of
the rock, the harder standing proud as ledges whose tops catch the light,
the softer worn back under them in shade; the rock's own fractures
running down through several beds at once (a joint of the bedrock, never
the end of a laid stone), each a dark texel with a lit lip; across every
block the pick's strokes, short parallel grooves leaning one way in a bed
and the other in the next; spalls knocked off the ledges, and pits. Into it
the graves (loculi) are cut in three rows (`TIERS`), one above another:
low shelves rounded at their corners, their heads a low curve, some open
(a void, the shelf's floor showing over its lit sill), some sealed with
plaster (pale, cracked, a palm branch or a plain cross scratched in it
with a line of letters) or a slab of the rock (an inscription worn past
reading), one with its plaster broken through. The middle row is where
the game cuts a real shelf (depth.rs, the catacombs' `recess_size`), so a
shelf cut deep is always one of the row's. Damp rises from the floor and
the upper face stays clean; the joint with the floor and with the rock
overhead takes a texel or two of shade, never a moulded band.

Colour. One ramp of twelve (`ROCK`): near-black with a cold cast, shade
that turns slate as it darkens, a dull grey-brown in the middle values, a
pale bone-grey at the top, low in saturation throughout; three beds of
the rock (`BEDS`: the main grey-brown, a colder grey, a warmer, yellower
tufa) and the plaster's own pale ramp (`PLASTER`). The lantern and the
torch are the only warm, saturated colour, and the rock takes them; the
glowing fungus (a prop) is the one green.

Every surface then takes the rock's grain (`grit`: each texel a little
lighter or darker, warmer or cooler than the next, pale grains and dark
pits), so the stone reads gritty and hand-placed at the game's size, never
smooth. Nothing is filtered or scaled; every texture wraps on itself. The
game keeps only a quarter of the catacombs' painted colour (`SATURATION`,
as their props keep of theirs), so each texel's colour is written four
times over (`for_the_grade`) and shows as drawn; `--preview` shows it as
drawn. It writes, under crates/zrpg/assets/stages/bone-cavern/:

    wall.png       512 x 128   four metres of the cut rock with its beds
                               and its rows of graves, open and sealed
    ground.png     256 x 256   the floor: the rock cut level and worn, split
                               along its own joints into plates of every
                               shape, each its own value, grit in the
                               cracks, the pick's strokes faint on it
    ceiling.png    256 x 256   the rock overhead, hewn: facets of the pick's
                               blows, each lit by its own tilt with its
                               strokes across it, dark creases between them
                               under a lit arris; no joints, no soot
    structure.png  256 x 256   the rock left standing for the members (the
                               ribs and their posts, the arch's ring, a
                               crystal's shelf, a lantern's cage): the
                               walls' beds and fractures at twice their
                               texels
    detail.png     128 x 128   a cell of the rock with a tablet cut into it:
                               a sunk field with a dovetail ear either side,
                               an incised border, a plain cross in a roundel
                               and lines of an inscription worn past reading
    arch.png       128 x 128   the stairs' doorway, cut through the rock:
                               a round-headed opening, its reveal the rock's
                               own, no voussoirs

The output is deterministic: a second run changes nothing. Requires NumPy
and Pillow. The table in crates/zrpg/src/stage_kits.rs is written by
tools/make_stage_kits.py, which knows this stage's files are made here
(`PAINTED`) and reads its members' band from `OWN_BAND`.
"""
from __future__ import annotations

import argparse
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_stage_kits as kits  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/zrpg/assets/stages/bone-cavern"
PX = 128

# The rock, dark to light: cold near-black joints, shade that turns slate,
# a dull grey-brown in the middle, a pale bone-grey at the top.
ROCK = np.array(
    [
        (8, 8, 11),
        (16, 16, 21),
        (26, 25, 31),
        (37, 35, 40),
        (49, 46, 49),
        (62, 58, 58),
        (76, 70, 67),
        (91, 84, 78),
        (107, 99, 90),
        (124, 115, 103),
        (143, 133, 118),
        (165, 154, 136),
    ],
    dtype=np.uint8,
)
TOP = len(ROCK) - 1


def _bed(gain: tuple[float, float, float], lift: float = 0.0) -> np.ndarray:
    """Another bed of the same rock: the ramp's values, its hue nudged."""
    out = ROCK.astype(float) * np.array(gain) + lift
    out[:2] = ROCK[:2]  # the joints' black is the same in every bed
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


# Three beds of the rock: the main grey-brown, a colder grey, a warmer,
# rustier tufa. The same values; the rock differs by bed, never by a
# separate hue. (A yellower tufa went olive under the cold fill, where no
# flame reached it: green is the fungus's alone.)
BEDS = (ROCK, _bed((0.95, 0.99, 1.07)), _bed((1.06, 0.98, 0.91)))
BED_SHARES = np.array([0.66, 0.2, 0.14])
# Earth packed into the joints, two tones: what shows of it.
EARTH = np.array([(22, 18, 16), (33, 27, 23)], dtype=np.uint8)
# Nitre: the white bloom damp leaves on the lowest stones.
NITRE = np.array((150, 150, 146), dtype=float)
# A 4 x 4 ordered dither, for what is laid on in two strengths.
BAYER = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16.0 + 1 / 32


def noise(rng: np.random.Generator, h: int, w: int, cell: int) -> np.ndarray:
    """Smooth value noise over an h x w sheet, -1 to 1, that wraps on
    itself (`cell` texels between its knots; each side a whole number of
    cells, rounded)."""
    gy, gx = max(1, round(h / cell)), max(1, round(w / cell))
    grid = rng.random((gy, gx)) * 2 - 1
    ys = np.arange(h) * gy / h
    xs = np.arange(w) * gx / w
    y0, x0 = ys.astype(int), xs.astype(int)
    fy, fx = ys - y0, xs - x0
    fy, fx = fy * fy * (3 - 2 * fy), fx * fx * (3 - 2 * fx)
    y1, x1 = (y0 + 1) % gy, (x0 + 1) % gx
    a = grid[y0][:, x0] * (1 - fx) + grid[y0][:, x1] * fx
    b = grid[y1][:, x0] * (1 - fx) + grid[y1][:, x1] * fx
    return a * (1 - fy)[:, None] + b * fy[:, None]


def wave(rng: np.random.Generator, n: int, cell: int) -> np.ndarray:
    """A smooth line of `n` values, -1 to 1, that wraps."""
    return noise(rng, 1, n, cell)[0]


def lay(rng: np.random.Generator, width: int, lo: int, hi: int, avoid: list[int], clear: int) -> list[int]:
    """Where one course's end joints fall along `width` texels (wrapping):
    stones `lo` to `hi` long, none within `clear` of an end in `avoid`."""
    for _ in range(4000):
        x = int(rng.integers(0, hi))
        ends = [x]
        while True:
            x += int(rng.integers(lo, hi + 1))
            if x >= ends[0] + width - lo:
                break
            ends.append(x)
        if not lo <= ends[0] + width - ends[-1] <= hi:
            continue
        if all(min((e - a) % width, (a - e) % width) >= clear for e in ends for a in avoid):
            return [e % width for e in ends]
    raise RuntimeError("no course fits")


class Rubble:
    """A sheet of rough stones: for every texel which stone it is in
    (`id`, -1 in a joint), how far it lies inside its stone's ragged edge
    (`depth`, texels), its stone's value and bed, and its tone once drawn
    (`tone`, an index into `ROCK`)."""

    def __init__(self, w: int, h: int, seed: int):
        self.w, self.h = w, h
        self.rng = np.random.default_rng(seed)
        self.id = np.full((h, w), -1, dtype=np.int64)
        self.depth = np.zeros((h, w))
        self.tone = np.zeros((h, w), dtype=np.int64)
        self.bed = np.zeros((h, w), dtype=np.int64)
        self.joint = np.ones((h, w), dtype=bool)
        self.stones: list[dict] = []


def rubble(
    w: int,
    h: int,
    seed: int,
    heights: tuple[int, ...],
    lo: int,
    hi: int,
    values: tuple[tuple[int, float], ...],
    *,
    bed_wander: float = 2.2,
    swing: float = 0.0,
    swing_cell: int = 64,
    end_wander: float = 1.6,
    radius: tuple[float, float] = (3.0, 7.0),
    joint: tuple[float, float] = (0.8, 1.7),
    rag: float = 1.2,
    swell: float = 3.2,
    relief: float = 2.6,
    planes: float = 0.55,
    pits: float = 1.0,
    chips: float = 0.5,
    cracks: float = 0.15,
    worn: float = 0.0,
    clear: int = 7,
    split: float = 1.0,
    spall: float = 1.0,
    layout: str = "courses",
    blots: bool = True,
) -> Rubble:
    """Lay a sheet `w` by `h` (wrapping) in courses of rough stones: the
    courses `heights` tall from the top, their beds wandering
    `bed_wander` texels up and down; stones `lo` to `hi` long, their ends
    wandering `end_wander`, rounded at the corners (`radius`), their edges
    ragged (`rag`), the joints between `joint` texels wide. Each stone is
    a low pillow of rock (`swell` texels to its full height, `relief` its
    height in texels) lit from the upper left: its top arris and left end
    caught by the light, its foot and right end in shade, its face in a
    few flat planes (`planes`), lighter toward the upper left, or worn
    pale in its middle (`worn`); then pits, chips and cracks."""
    s = Rubble(w, h, seed)
    rng = s.rng
    assert sum(heights) == h, (sum(heights), h)
    tones = np.array([v for v, _ in values])
    shares = np.array([p for _, p in values], dtype=float)
    shares /= shares.sum()
    ys, xs = np.mgrid[0:h, 0:w]
    # The beds: course k lies from bed k down to bed k + 1, each wandering.
    tops = np.concatenate([[0], np.cumsum(heights)[:-1]])
    # The whole laying undulates (`swing`, every bed alike, over a long
    # wavelength), so no bed runs level across a wall as a dark line, and
    # each bed wanders a little on its own besides.
    swing_line = swing * wave(rng, w, swing_cell)
    beds = np.stack([t + swing_line + bed_wander * wave(rng, w, int(rng.integers(18, 34))) for t in tops])  # (K, w)
    rag_field = noise(rng, h, w, 3) * rag + noise(rng, h, w, 7) * rag * 0.6
    laid: list[list[int]] = []
    for k in range(len(heights)):
        avoid = list(laid[-1]) if laid else []
        if k == len(heights) - 1 and k > 0:
            avoid += laid[0]
        laid.append(sorted(lay(rng, w, lo, hi, avoid, clear)))
    sid = 0
    last_tone = None
    if layout == "random":
        # Random rubble: no bed runs on from stone to stone. Each course's
        # stones are seeds near the middle of where the course would lay
        # them, scattered up and down by most of a course, and every texel
        # belongs to its nearest seed (on the torus, so the sheet wraps):
        # stones of every shape, fitted to their neighbours.
        seeds = []
        for k, ends in enumerate(laid):
            mid = tops[k] + heights[k] / 2
            for j, e in enumerate(ends):
                length = (ends[(j + 1) % len(ends)] - e) % w or w
                cx = (e + length / 2 + rng.uniform(-0.15, 0.15) * length) % w
                cy = (mid + rng.uniform(-0.4, 0.4) * heights[k]) % h
                seeds.append((cx, cy, length))
        seeds_a = np.array(seeds)
        best = np.full((h, w), np.inf)
        second = np.full((h, w), np.inf)
        owner = np.zeros((h, w), dtype=np.int64)
        for i, (cx, cy, length) in enumerate(seeds_a):
            dx = np.abs(xs - cx)
            dx = np.minimum(dx, w - dx) * (np.mean(heights) / max(length * 0.62, 1.0))
            dy = np.abs(ys - cy)
            dy = np.minimum(dy, h - dy)
            dist = np.hypot(dx, dy)
            closer = dist < best
            second = np.where(closer, best, np.minimum(second, dist))
            owner = np.where(closer, i, owner)
            best = np.where(closer, dist, best)
        d = (second - best) / 2 + rag_field
        for i in range(len(seeds_a)):
            jw = float(rng.uniform(*joint))
            for _ in range(3):
                tone = int(rng.choice(tones, p=shares))
                if tone != last_tone:
                    break
            last_tone = tone
            bed = int(rng.choice(len(BEDS), p=BED_SHARES))
            mine = owner == i
            on = mine & (d >= jw)
            s.id[on] = i
            s.depth[on] = d[on] - jw
            s.bed[mine] = bed
            s.stones.append({"tone": tone, "bed": bed, "len": float(seeds_a[i, 2]), "h": float(np.mean(heights))})
        laid = []
    for k, ends in enumerate(laid):
        top = beds[k]  # (w,)
        bottom = beds[(k + 1) % len(heights)] + (h if k == len(heights) - 1 else 0)
        wander = end_wander * np.stack([wave(rng, h, int(rng.integers(10, 20))) for _ in ends], axis=1)
        for j, e in enumerate(ends):
            nxt = ends[(j + 1) % len(ends)]
            length = (nxt - e) % w or w
            # The texels of this stone: its column span wraps; rows from
            # the course's top to its bottom bed (also wrapping).
            # Wandering ends: each end joint drifts with height.
            left_drift = wander[:, j][:, None]
            right_drift = wander[:, (j + 1) % len(ends)][:, None]
            uu = (xs - e - left_drift) % w  # 0 at its left end
            in_u = (uu >= 0) & (uu < length + right_drift - left_drift)
            topx, botx = top[xs], bottom[xs]
            # Rows, unwrapped against this course's top.
            v = (ys - topx) % h
            span = botx - topx
            in_v = v < span
            mine = in_u & in_v
            if not mine.any():
                continue
            full = length + right_drift - left_drift
            # Rubble is not ashlar: a stone often falls short of its course
            # (a spall of earth over or under it), and a long one is often
            # two stones, or a stone and a small one beside it.
            parts = [(0.0, 1.0, 0.0, 1.0)]
            if length > 0.9 * hi and rng.random() < 0.45 * split:
                f = float(rng.uniform(0.4, 0.62))
                parts = [(0.0, f, 0.0, 1.0), (f, 1.0, 0.0, 1.0)]
            elif length > 0.7 * hi and float(np.mean(bottom - top)) >= 24 and rng.random() < 0.22 * split:
                f = float(rng.uniform(0.42, 0.58))
                parts = [(0.0, 1.0, 0.0, f), (0.0, 1.0, f, 1.0)]
            for a0, a1, b0, b1 in parts:
                pu0, pu1 = full * a0, full * a1
                pv0, pv1 = span * b0, span * b1
                ti = float(rng.choice([0.0, 0.0, rng.uniform(0.5, 3.5)])) * spall
                bi = float(rng.choice([0.0, 0.0, 0.0, rng.uniform(0.5, 2.5)])) * spall
                dl, dr = uu - pu0, pu1 - 1 - uu
                dt, db = v - pv0 - ti, pv1 - 1 - v - bi
                inside = mine & (dl >= -0.5) & (dr >= -0.5) & (v >= pv0) & (v < pv1)
                dx, dy = np.minimum(dl, dr), np.minimum(dt, db)
                r = float(rng.uniform(*radius))
                corner = (dx < r) & (dy < r)
                d = np.where(corner, r - np.hypot(r - np.maximum(dx, -1), r - np.maximum(dy, -1)), np.minimum(dx, dy))
                d = d + rag_field
                jw = float(rng.uniform(*joint))
                for _ in range(3):
                    tone = int(rng.choice(tones, p=shares))
                    if tone != last_tone:
                        break
                last_tone = tone
                bed = int(rng.choice(len(BEDS), p=BED_SHARES))
                on = inside & (d >= jw)
                s.id[on] = sid
                s.depth[on] = d[on] - jw
                s.bed[inside] = bed
                s.stones.append({"tone": tone, "bed": bed, "len": length, "h": float(np.mean(span)), "course": k})
                sid += 1
    s.joint = s.id < 0
    # Height: a pillow over each stone, with a tilt and a lumpy face.
    hgt = np.clip(s.depth / swell, 0, 1)
    hgt = 1 - (1 - hgt) ** 2
    lump = noise(rng, h, w, 9) * 0.35 + noise(rng, h, w, 4) * 0.15
    hgt = np.where(s.joint, -0.4, hgt * relief + lump * relief * 0.5)
    # Light from the upper left: a top edge (height rising downward) is
    # lit, a foot (falling) in shade.
    hx = (np.roll(hgt, -1, 1) - np.roll(hgt, 1, 1)) / 2
    hy = (np.roll(hgt, -1, 0) - np.roll(hgt, 1, 0)) / 2
    lx, ly, lz = -0.42, -0.72, 0.55
    norm = np.sqrt(hx * hx + hy * hy + 1)
    lit = (-hx * lx - hy * ly + lz) / norm - lz
    base = np.array([st["tone"] for st in s.stones])[np.maximum(s.id, 0)]
    # The face's planes: lighter toward the upper left, or worn pale in
    # the middle, quantised to whole tones.
    face = noise(rng, h, w, 10) * 0.9 + noise(rng, h, w, 5) * 0.4
    if worn > 0:
        face = face + np.clip(s.depth / 10, 0, 1) * 1.2 * worn - 0.5 * worn
    plane = np.select([face > 0.75, face > 0.05 - (1 - planes), face > -0.7], [1, 0, -1], -2 if blots else -1)
    shade = np.clip(np.round(lit * 4.0), -2, 2)
    tone = base + plane + shade
    # The arrises, as a painter places them: the top edge of each stone
    # caught by the light in runs (two and three tones up, a second row a
    # tone up under the brightest), the left end a tone up, the foot two
    # down and the right end one down.
    other = lambda dy, dx: np.roll(np.roll(s.id, dy, 0), dx, 1) != s.id  # noqa: E731
    stone = ~(s.id < 0)
    runs = noise(rng, h, w, 4) > -0.25
    top_e = stone & other(1, 0)
    top2 = stone & ~top_e & np.roll(top_e, 1, 0) & (noise(rng, h, w, 5) > 0.1)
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
    # Joints: near black, a tone up where they are wide (the earth shows).
    jdepth = np.zeros((h, w))
    jdepth[s.joint] = 1
    near = sum(np.roll(np.roll(s.joint, dy, 0), dx, 1).astype(int) for dy in (-1, 0, 1) for dx in (-1, 0, 1))
    tone = np.where(s.joint, np.where(near >= 9, 0, 1), tone)
    s.tone = np.clip(tone, 0, TOP).astype(np.int64)
    s.tone[~s.joint] = np.maximum(s.tone[~s.joint], 2)
    _marks(s, pits, chips, cracks)
    return s


def _marks(s: Rubble, pits: float, chips: float, cracks: float) -> None:
    """Pits, chips and cracks across the stones."""
    rng = s.rng
    h, w = s.h, s.w
    n = len(s.stones)
    for sid in range(n):
        where = np.argwhere((s.id == sid) & (s.depth > 2.5))
        if len(where) < 30:
            continue
        base = s.stones[sid]["tone"]
        # Pits: two or three dark texels with a lit one under them.
        for _ in range(int(rng.poisson(pits * len(where) / 260))):
            y, x = where[int(rng.integers(len(where)))]
            shape = [(0, 0), (0, 1)] + ([(1, 0)] if rng.random() < 0.4 else [])
            for dy, dx in shape:
                s.tone[(y + dy) % h, (x + dx) % w] = max(1, base - 3)
            s.tone[(y + 2) % h, x % w] = min(TOP, base + 1)
        # A chip off the top arris: a notch of joint with a lit lip.
        if rng.random() < chips:
            edge = np.argwhere((s.id == sid) & (s.depth < 1.2) & (s.depth > 0) & ~np.roll(s.joint, 1, 0) & np.roll(s.joint, 2, 0))
            if len(edge):
                y, x = edge[int(rng.integers(len(edge)))]
                wide = int(rng.integers(2, 5))
                for i in range(wide):
                    for j in range(1 + (0 < i < wide - 1)):
                        s.tone[(y + j) % h, (x + i) % w] = 1
                    s.tone[(y + 2) % h, (x + i) % w] = min(TOP, base + 2)
        # A crack: a dark line wandering down, lit along its right.
        if rng.random() < cracks:
            y, x = where[int(rng.integers(len(where)))]
            dx = int(rng.choice([-1, 1]))
            for _ in range(int(rng.integers(6, 16))):
                if s.id[y % h, x % w] != sid:
                    break
                s.tone[y % h, x % w] = 1
                if s.id[y % h, (x + 1) % w] == sid:
                    s.tone[y % h, (x + 1) % w] = min(TOP, s.tone[y % h, (x + 1) % w] + 1)
                r = rng.random()
                y += 1 if r < 0.8 else 0
                x += dx if r > 0.5 else 0


def coloured(s: Rubble) -> np.ndarray:
    """The sheet's tones in colour: each stone in its bed's ramp, the
    joints' widest parts in packed earth."""
    out = np.zeros((s.h, s.w, 3), dtype=np.uint8)
    for i, ramp in enumerate(BEDS):
        on = s.bed == i
        out[on] = ramp[s.tone[on]]
    earthy = s.joint & (s.tone == 1) & (noise(s.rng, s.h, s.w, 5) > 0.15)
    out[earthy] = EARTH[(noise(s.rng, s.h, s.w, 2)[earthy] > 0).astype(int)]
    return out


def grit_field(seed: int, h: int, w: int) -> dict[str, np.ndarray]:
    """The grain of the rock over a sheet: a value for every texel (white
    noise and two-texel clusters), a warm-cool shift, and where a pale
    grain or a dark pit sits."""
    rng = np.random.default_rng(seed)
    white = rng.normal(0.0, 1.0, (h, w))
    pairs = np.repeat(np.repeat(rng.normal(0.0, 1.0, (h // 2, w // 2)), 2, 0), 2, 1)
    shift = rng.normal(0.0, 1.0, (h, w))
    specks = rng.random((h, w))
    return {"value": 0.65 * white + 0.6 * pairs, "shift": shift, "specks": specks}


def grit(px: np.ndarray, field: dict[str, np.ndarray], amount: float = 0.1, specks: float = 0.016) -> np.ndarray:
    """Grain laid on a drawn surface: every texel a little lighter or
    darker than its neighbour and a shade warmer or cooler, pale grains
    and dark pits scattered through the faces. Joints stay dark."""
    h, w = px.shape[:2]
    f = {k: v[:h, :w] for k, v in field.items()}
    luma = px.astype(float) @ [0.3, 0.59, 0.11]
    on = luma > 22
    k = np.where(on, amount, 0.0)
    out = px.astype(float) * (1.0 + k * f["value"])[..., None]
    out[..., 0] *= 1.0 + np.where(on, 0.025, 0) * f["shift"]
    out[..., 2] *= 1.0 - np.where(on, 0.035, 0) * f["shift"]
    pale = (f["specks"] < specks) & (luma > 45)
    dark = (f["specks"] > 1.0 - specks * 1.4) & (luma > 30)
    out[pale] = out[pale] * 1.2 + 5
    out[dark] *= 0.62
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


def stepped(px: np.ndarray, cover: np.ndarray, colour, strengths=(0.25, 0.45)) -> np.ndarray:
    """Lay `colour` over `px` where `cover` (0 to 1) says, in two fixed
    strengths stepped through the ordered dither, never a smooth alpha.
    `colour` None: darken instead, by those shares."""
    h, w = cover.shape
    d = np.tile(BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w]
    step = np.where(cover * 3 > 1 + d, 1, 0) + np.where(cover * 3 > 2 + d, 1, 0)
    a = np.choose(step, (0.0, strengths[0], strengths[1]))[..., None]
    if colour is None:
        out = px.astype(float) * (1 - a)
    else:
        out = px.astype(float) * (1 - a) + np.array(colour, dtype=float) * a
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


# ---------------------------------------------------------------------------
# Rock cut, not built: the hewn face.


class Hewn:
    """A sheet of rock cut back by hand: for every texel its tone (an index
    into `ROCK`), its bed (which of `BEDS` colours it), which facet of the
    cutting it lies on (`facet`), and masks the later passes read (`hole`:
    the void of a cut opening; `seal`: plaster or a slab closing one)."""

    def __init__(self, w: int, h: int, seed: int):
        self.w, self.h = w, h
        self.rng = np.random.default_rng(seed)
        self.tone = np.zeros((h, w), dtype=np.int64)
        self.bed = np.zeros((h, w), dtype=np.int64)
        self.facet = np.zeros((h, w), dtype=np.int64)
        self.edge = np.zeros((h, w), dtype=bool)
        self.hole = np.zeros((h, w), dtype=bool)
        self.seal = np.zeros((h, w), dtype=bool)
        self.plaster = np.zeros((h, w), dtype=bool)


def _torus(a: np.ndarray, b: float, n: int) -> np.ndarray:
    d = np.abs(a - b)
    return np.minimum(d, n - d)


def hewn_colour(s: Hewn) -> np.ndarray:
    """The sheet's tones in colour, each bed in its own ramp."""
    out = np.zeros((s.h, s.w, 3), dtype=np.uint8)
    for i, ramp in enumerate(BEDS):
        on = s.bed == i
        out[on] = ramp[s.tone[on]]
    return out


# The loculi: shelf graves cut into the walls in rows, one above another.
# Each row's sill and head (heights on the wall, 0 at the floor); the
# middle row is where the game cuts a real shelf (depth.rs, the
# catacombs' `recess_size`), so a cut shelf is always one of the row's,
# never half over a painted one.
TIERS = ((0.03, 0.155), (0.30, 0.50), (0.62, 0.80))
LOCULUS_HALF = 0.33
# The other rows' graves reach a little further: nothing is cut there but
# the painting, and a pilaster may stand over a grave's end.
OUTER_HALF = 0.38
# Plaster: lime laid over a grave's mouth, flat, a shade paler than the
# rock round it and no more (a pale board would read as a label stuck on).
PLASTER = np.array([(26, 25, 29), (74, 70, 66), (86, 82, 76), (99, 94, 87), (114, 108, 99)], dtype=np.uint8)
# A wall of four metres: in each, what closes each row's graves, from
# the bottom row up: None (plain rock), "open", "plaster", "slab",
# "broken" (plaster with a hole knocked through it), or a pair of short
# graves side by side (a child's beside another).
WALL_GRAVES = (
    ("slab", "plaster", ("plaster", "open")),
    ("plaster", "open", "slab"),
    ("broken", None, None),
    (("open", "plaster"), "open", "plaster"),
)


def _rows(tier: tuple[float, float]) -> tuple[int, int]:
    sill, head = tier
    return int(round((1 - head) * PX)), int(round((1 - sill) * PX))


def cut_loculus(
    s: Hewn, x0: int, x1: int, y0: int, y1: int, kind: str, rng: np.random.Generator, remains: bool = False, shelf: bool = False
) -> None:
    """Cut one grave into the face, columns `x0` to `x1` and rows `y0`
    (its head) to `y1` (its sill): its mouth a little irregular, rounded
    at the corners as a pick leaves it; then open (a void with its sill's
    lit lip, the floor of the shelf and the jamb the light reaches), or
    closed with plaster or a slab, or with plaster broken through."""
    h, w = s.h, s.w
    ys, xs = np.mgrid[0:h, 0:w]
    wob_top = np.round(wave(rng, w, 7) * 1.1).astype(int)
    wob_bot = np.round(wave(rng, w, 9) * 0.7).astype(int)
    wob_l = int(rng.integers(-1, 2))
    wob_r = int(rng.integers(-1, 2))
    # The head a low curve, as the pick cut it: its ends a texel or three
    # lower than its middle.
    span = max(1.0, (x1 - x0) / 2)
    sag = np.round(((xs - (x0 + x1) / 2) / span) ** 2 * min(3.0, (y1 - y0) * 0.14)).astype(int)
    top = y0 + wob_top[xs] + sag
    bot = y1 + wob_bot[xs]
    inside = (xs >= x0 + wob_l) & (xs < x1 + wob_r) & (ys >= top) & (ys < bot)
    # Round the corners off by a texel or two.
    r = 2.2
    for cx, cy in ((x0 + wob_l, y0), (x1 + wob_r - 1, y0), (x0 + wob_l, y1 - 1), (x1 + wob_r - 1, y1 - 1)):
        corner = (np.abs(xs - cx) < r) & (np.abs(ys - cy) < r)
        far = np.hypot(xs - (cx + np.sign(x0 + x1 - 2 * cx) * r), ys - (cy + np.sign(y0 + y1 - 2 * cy) * r)) > r + 0.5
        inside &= ~(corner & far)
    if not inside.any():
        return
    t = s.tone
    rows = ys[inside]
    top_row, bot_row = rows.min(), rows.max()
    tall = bot_row - top_row + 1
    edge_top = inside & ~np.roll(inside, 1, 0)
    edge_bot = inside & ~np.roll(inside, -1, 0)
    edge_l = inside & ~np.roll(inside, 1, 1)
    edge_r = inside & ~np.roll(inside, -1, 1)
    # Round its mouth the face's arrises: lit along the sill's front, a
    # texel of shade over the head (the rock above overhangs).
    under = np.roll(edge_bot, 1, 0) & ~inside
    over = np.roll(edge_top, -1, 0) & ~inside
    t[under] = np.minimum(t[under] + 2, TOP)
    t[np.roll(under, 1, 0) & ~inside] += 1
    t[over] = np.maximum(t[over] - 2, 1)
    right_of = np.roll(edge_r, 1, 1) & ~inside
    t[right_of] = np.maximum(t[right_of] - 1, 1)
    if kind in ("open", "broken"):
        void = inside.copy()
        if kind == "broken":
            # Plaster over the mouth, a ragged hole knocked through it.
            cxh = rng.uniform(x0 + 0.3 * (x1 - x0), x0 + 0.7 * (x1 - x0))
            cyh = (top_row + bot_row) / 2 + rng.uniform(-1, 1)
            hole = np.hypot((xs - cxh) / ((x1 - x0) * 0.3), (ys - cyh) / (tall * 0.42)) + noise(rng, h, w, 3) * 0.3 < 1.0
            void = inside & hole
            _plaster(s, inside & ~void, rng, edge_top, edge_l, edge_bot, edge_r)
        # The void: near black, the shelf's floor a little lighter at its
        # foot (the light reaches in over the sill), the jamb on the right
        # (turned to the light) a tone up.
        # The void: the back of the shelf in deep shade, its floor showing
        # over the sill (lighter toward the front), the jamb on the right
        # (turned to the light) a tone up, the head's soffit black.
        depth_y = (ys - top_row) / max(1, tall - 1)
        # The void is a shelf, not a hole: its back wall the rock in deep
        # shade (mottled a tone, never a flat black), its floor rising
        # into the light toward the sill, the lip of the sill lit; the
        # head's soffit and the top of the back wall the darkest.
        back = noise(rng, h, w, 3)
        # The back wall is the rock itself, cut back and in shade: its
        # beds, strokes and grain three tones down, so a grave reads as a
        # shelf cut into the rock, never a black hole.
        tv = np.clip(t - 4, 1, 3)
        tv = np.where(depth_y < 0.4, np.minimum(tv, 2), tv)
        tv = np.where(depth_y > 0.55, np.where(back > -0.2, 4, 3), tv)
        tv = np.where(depth_y > 0.68, 4, tv)
        tv = np.where(depth_y > 0.8, 5, tv)
        tv = np.where(depth_y > 0.9, 6, tv)
        tv = np.where(edge_bot & void, 7, tv)
        # The reveal on the right, turned to the light: a wedge of the
        # rock's cut face, two or three texels broad at the sill, one at the head.
        from_r = np.zeros((h, w), dtype=float)
        for k in range(1, 5):
            from_r += np.roll(edge_r, -k, 1) & void
        reach = 1 + np.round(depth_y * 1.6)
        jamb = void & ((edge_r | (from_r > 0)) & (from_r < reach)) & (depth_y > 0.15)
        tv = np.where(jamb, np.where(depth_y > 0.6, 6, 5), tv)
        tv = np.where(jamb & edge_r, tv + 1, tv)
        # The left reveal in shade, the head's soffit black.
        tv = np.where(void & (edge_l | np.roll(edge_l, 1, 1)) & (depth_y < 0.9), 1, tv)
        tv = np.where(void & (edge_top | np.roll(edge_top, 1, 0)), 1, tv)
        tv = np.where(void & np.roll(edge_top, 2, 0) & (back > 0), 1, tv)
        if shelf:
            # A grave of the row the game cuts its shelves in (`shelf`):
            # deep, its back and floor in black shade but for the lit lip
            # of its sill and a mottle of the rock, as a cut shelf's own
            # inside is, so a cut one and a painted one read alike.
            deep = void & ~edge_bot & ~(jamb & edge_r)
            tv = np.where(deep, np.where(back > 0.3, 3, np.minimum(tv, 2)), tv)
        t[void] = tv[void]
        s.hole |= void
        if remains:
            mid = (x0 + x1) / 2
            if rng.random() < 0.5:
                # A shrouded body: a long low mound on the shelf, its top
                # caught by the light, the shade of it on the shelf.
                lo, hi = mid - (x1 - x0) * 0.34, mid + (x1 - x0) * 0.32
                hump = 2.6 + np.sin(np.clip((xs - lo) / max(1, hi - lo), 0, 1) * np.pi) * 1.4
                body = void & (xs >= lo) & (xs <= hi) & (ys >= bot_row - hump) & (ys <= bot_row - 1)
                t[body] = 5
                crown = body & ~np.roll(body, 1, 0)
                t[crown] = 7
                t[np.roll(crown, 1, 0) & body & (rng.random((h, w)) < 0.5)] = 6
                t[np.roll(body, -1, 1) & void & ~body & (ys >= bot_row - 2)] = 2
            else:
                # Bones: two or three long ones lying along the shelf, a
                # skull at one end, dry and dim.
                for i in range(int(rng.integers(2, 4))):
                    by = bot_row - 1 - i % 2
                    bx = int(mid + rng.uniform(-0.3, 0.1) * (x1 - x0))
                    blen = int(rng.integers(6, 12))
                    for x in range(bx, bx + blen):
                        if void[by % h, x % w]:
                            t[by % h, x % w] = 6
                    for x in (bx, bx + blen - 1):
                        if void[(by - 1) % h, x % w]:
                            t[(by - 1) % h, x % w] = 7
                sx = int(x0 + (x1 - x0) * (0.16 if rng.random() < 0.5 else 0.8))
                skull = void & (np.hypot((xs - sx) / 2.6, (ys - (bot_row - 2.2)) / 2.0) < 1.0)
                t[skull] = 6
                t[skull & ~np.roll(skull, 1, 0)] = 8
                t[skull & ~np.roll(skull, -1, 1) & ~np.roll(skull, 1, 0)] = 7
    elif kind == "plaster":
        _plaster(s, inside, rng, edge_top, edge_l, edge_bot, edge_r)
    elif kind == "slab":
        # A slab of the rock set a little back in the mouth: the reveal in
        # shade over it and at its left, lit under and at its right; one
        # slab or two with a joint between.
        slab = inside & ~(edge_top | np.roll(edge_top, -1, 0) | edge_l)
        face = noise(rng, h, w, 10)
        tv = np.where(face > 0.35, 6, np.where(face < -0.35, 4, 5))
        tv = np.where(edge_top | np.roll(edge_top, -1, 0) | edge_l, 2, tv)
        tv = np.where(edge_bot | edge_r, 7, tv)
        if x1 - x0 > 40:
            j = int(x0 + (x1 - x0) * rng.uniform(0.42, 0.58))
            tv = np.where((xs == j) & inside, 1, tv)
            tv = np.where((xs == j + 1) & slab, 6, tv)
        # An inscription worn past reading on the bigger slabs.
        if x1 - x0 > 40 and tall > 14:
            for row in range(top_row + 5, bot_row - 3, 5):
                x = x0 + 6
                while x < x1 - 8:
                    word = int(rng.integers(2, 7))
                    for i in range(word):
                        if rng.random() < 0.75:
                            tv[row, x + i] = 3
                    x += word + int(rng.integers(2, 4))
        t[inside] = tv[inside]
        s.seal |= inside
    s.tone = np.where(s.plaster, np.clip(t, 0, len(PLASTER) - 1), np.clip(t, 1, TOP))


def _plaster(s: Hewn, where: np.ndarray, rng, edge_top, edge_l, edge_bot, edge_r) -> None:
    """Plaster laid over a grave's mouth: pale and flat, set a little back
    in the mouth (its head and left reveal in shade, its foot and right
    edge lit), with hairline cracks and a mark scratched in it while it
    was wet."""
    h, w = s.h, s.w
    ys, xs = np.mgrid[0:h, 0:w]
    face = noise(rng, h, w, 9) * 0.8 + noise(rng, h, w, 3) * 0.3
    tv = np.where(face > 0.35, 3, np.where(face < -0.4, 1, 2))
    # Set back in the mouth: the head's overhang and the left reveal throw
    # their shade over it, two texels under the head; its foot and right
    # edge catch the light.
    tv = np.where(edge_top | edge_l, 0, tv)
    tv = np.where((np.roll(edge_top, 1, 0) | np.roll(edge_l, 1, 1)) & ~edge_top & ~edge_l, np.minimum(tv, 1), tv)
    tv = np.where(edge_bot | edge_r, 4, tv)
    # Hairline cracks.
    cracks = np.zeros((h, w), dtype=bool)
    pts = np.argwhere(where)
    if len(pts):
        for _ in range(2):
            y, x = pts[int(rng.integers(len(pts)))]
            dx = int(rng.choice([-1, 1]))
            for _ in range(int(rng.integers(5, 14))):
                cracks[y % h, x % w] = True
                r = rng.random()
                y += 1 if r < 0.6 else 0
                x += dx if r > 0.35 else 0
    tv = np.where(cracks, 0, tv)
    # A mark scratched in it: a palm branch (a stem and its fronds) or a
    # plain cross, small, left of middle.
    if len(pts) > 200:
        y_lo, y_hi = pts[:, 0].min(), pts[:, 0].max()
        x_lo, x_hi = pts[:, 1].min(), pts[:, 1].max()
        cx = int(x_lo + (x_hi - x_lo) * rng.uniform(0.2, 0.35))
        cy = (y_lo + y_hi) // 2
        if rng.random() < 0.5:
            for i in range(-3, 4):
                if 0 <= cy + i < h:
                    tv[cy + i, cx] = 0
            for i in (-2, 0, 2):
                tv[cy + i, cx - 1] = 0
                tv[cy + i - 1, cx + 1] = 0
        else:
            for i in range(-3, 4):
                tv[cy + i, cx] = 0
            for i in range(-2, 3):
                tv[cy - 1, cx + i] = 0
        # And a line of letters beside it.
        x = cx + 5
        while x < x_hi - 4:
            word = int(rng.integers(2, 6))
            for i in range(word):
                if x + i < x_hi - 3 and rng.random() < 0.7:
                    tv[cy, x + i] = 1
            x += word + 2
    s.plaster |= where
    s.seal |= where
    s.tone[where] = tv[where]


def graves(s: Hewn, plan, seed: int, *, remains: tuple[int, ...] = ()) -> None:
    """Cut each metre's graves (`plan`, a metre's rows from the bottom up)."""
    rng = np.random.default_rng(seed)
    n = 0
    for m, rows in enumerate(plan):
        for tier, what in zip(TIERS, rows):
            if what is None:
                continue
            y0, y1 = _rows(tier)
            half = LOCULUS_HALF if tier == TIERS[1] else OUTER_HALF
            left = m * PX + int(round((0.5 - half) * PX))
            right = m * PX + int(round((0.5 + half) * PX))
            if tier != TIERS[1]:
                # Off the middle row the graves are of every length (a
                # child's, a grown man's) and not all on one line, their
                # sills and heads a texel or three up or down (so no row of
                # the wall runs dark as a course's joint); the middle row's
                # are the shelf the game cuts, so stay as it.
                left += int(rng.integers(0, 9))
                right -= int(rng.integers(0, 9))
                lift = int(rng.integers(-3, 4))
                y0, y1 = y0 + lift, min(y1 + lift, PX - 2)
            if isinstance(what, tuple):
                # Two short graves side by side, a pillar of rock between.
                mid = (left + right) // 2 + int(rng.integers(-4, 5))
                spans = ((left, mid - 3, what[0]), (mid + 3, right, what[1]))
            else:
                spans = ((left, right, what),)
            for a, b, kind in spans:
                cut_loculus(s, a, b, y0, y1, kind, rng, remains=n in remains, shelf=tier == TIERS[1])
                n += 1


def hewn_px(s: Hewn) -> np.ndarray:
    """Colour a cut sheet: the rock in its beds, the plaster in its own
    pale ramp."""
    px = hewn_colour(s)
    px[s.plaster] = PLASTER[np.clip(s.tone[s.plaster], 0, len(PLASTER) - 1)]
    return px


def weathered_rock(s: Hewn, px: np.ndarray, seed: int) -> np.ndarray:
    """Damp rising from the floor (the lowest part of the wall a tone or
    two darker in stepped drifts), nitre on the rock low down, water
    stains running down from the beds' cracks, and a band of shade where
    the wall meets the rock overhead and where it meets the floor. The
    upper face stays clean."""
    rng = np.random.default_rng(seed)
    h, w = s.h, s.w
    rise = np.clip((np.arange(h)[:, None] / h - 0.66) / 0.34, 0, 1)
    damp = np.clip(rise * 1.3 + noise(rng, h, w, 24) * 0.45 + noise(rng, h, w, 6) * 0.15 - 0.2, 0, 1)
    damp = np.where(s.hole, 0, damp)
    out = stepped(px, damp, None, (0.14, 0.26))
    bloom = np.clip((noise(rng, h, w, 14) - 0.25) * 2.2, 0, 1) * np.clip((np.arange(h)[:, None] / h - 0.74) * 4, 0, 1)
    bloom = np.where(s.hole | s.seal | (s.tone < 4), 0.0, bloom)
    out = stepped(out, bloom, NITRE, (0.2, 0.36))
    # Stains: streaks a tone darker running down from a sill or a crack.
    for _ in range(14):
        x = int(rng.integers(0, w))
        y = int(rng.integers(0, h * 2 // 3))
        wide, length = int(rng.integers(2, 4)), int(rng.integers(8, 30))
        for i in range(1, length):
            for j in range(wide - (i > length * 0.7)):
                yy, xx = (y + i) % h, (x + j) % w
                if not s.hole[yy, xx]:
                    out[yy, xx] = (out[yy, xx].astype(float) * 0.82).astype(np.uint8)
    # Where the wall meets the rock overhead and the floor: the joint's
    # shade, a texel or two, stepped.
    shade = np.zeros((h, w))
    lip = noise(rng, 1, w, 10)[0] * 0.3
    shade[0] = 0.8 + lip
    shade[1] = 0.5 + lip
    shade[-1] = 0.55 + lip
    shade[-2] = 0.3 + lip
    return stepped(out, np.clip(shade, 0, 1), None, (0.18, 0.32))


# The wall's beds from the top of its metre, for `bedrock`: a height in
# texels, which of `BEDS` it is, its tone and its relief (1 proud, 0
# flush, -1 worn back). Beds of every thickness, never a course repeated:
# the rock as it was laid down, then cut through. (No overhang's shade
# falls on a row of graves' heads: the two together ran dark along the
# wall as a course's joint.)
WALL_STRATA = (
    (10, 0, 6, 0),
    (15, 2, 7, 1),
    (7, 0, 5, 1),
    (19, 1, 6, 1),
    (12, 0, 7, 0),
    (9, 2, 5, 0),
    (17, 0, 6, 1),
    (13, 1, 7, 0),
    (26, 0, 6, 1),
)
def bedrock(
    w: int,
    h: int,
    seed: int,
    beds: tuple[tuple[int, int, int, int], ...],
    *,
    frac: tuple[int, int] = (36, 120),
    lean: float = 2.0,
    hatch: tuple[int, int] = (5, 7),
    hatch_share: float = 0.75,
    swing: float = 3.0,
    wander: float = 2.4,
    pits: float = 1.0,
    spalls: int = 10,
) -> Hewn:
    """The living rock cut back by hand, in its beds. `beds` from the top:
    each a height in texels, which of `BEDS` colours it, its tone and its
    relief (1 proud, 0 flush, -1 worn back). Where a bed stands proud of
    the one over it, its top is a ledge caught by the light (a bright
    arris and a lit row under it); where it is worn back, the bed over it
    overhangs and throws a black line of shade along its top, a darker
    row under that; where two are flush, a seam a tone down, healed in
    stretches. Each bed is split by the rock's own fractures (a dark
    texel with a lit lip on its right, wandering a little as it falls)
    into blocks of every length, a tone either side of the bed's, lighter
    in their upper part (the face cut leaning back to the light). Across
    each block the pick's strokes: grooves a tone down with a lit texel
    beside them, `hatch` texels apart, leaning one way in a bed and the
    other in the next, in dashes. Then spalls (a scoop knocked off a
    ledge, its foot lit) and pits."""
    s = Hewn(w, h, seed)
    rng = s.rng
    assert sum(b[0] for b in beds) == h, sum(b[0] for b in beds)
    ys, xs = np.mgrid[0:h, 0:w]
    K = len(beds)
    tops = np.concatenate([[0], np.cumsum([b[0] for b in beds])[:-1]])
    swing_line = swing * wave(rng, w, 128)
    lines = [np.zeros(w)]
    for k in range(1, K):
        lines.append(tops[k] + swing_line + wander * wave(rng, w, int(rng.integers(14, 30))))
    lines = np.round(np.stack(lines)).astype(int)  # (K, w)
    band = np.zeros((h, w), dtype=np.int64)
    for k in range(1, K):
        band = np.where(ys >= lines[k][xs], k, band)
    relief = np.array([b[3] for b in beds])
    base_t = np.array([b[2] for b in beds])
    s.bed = np.array([b[1] for b in beds])[band]
    # The rock's fractures: joints that run down through several beds at
    # once (a joint of the bedrock, not the end of a stone), jogging a
    # texel or two where they cross a bed, and here and there a short one
    # in a single bed. `frac` spaces them along a bed.
    fr: list[tuple[float, float, int, int, np.ndarray]] = []
    x = float(rng.uniform(0, frac[1]))
    while x < w:
        k0 = int(rng.integers(0, K))
        k1 = min(K - 1, k0 + int(rng.integers(1, 6)))
        if rng.random() < 0.3:
            k1 = k0
        jog = rng.integers(-2, 3, K)
        fr.append((x, float(rng.uniform(-0.12, 0.12)), k0, k1, jog))
        x += float(rng.uniform(frac[0], frac[1])) / 2
    wob = wave(rng, h, 5) * 0.7
    xf_rows = []
    for x0, slope, k0, k1, jog in fr:
        xf = np.round(x0 + (np.arange(h) - h / 2) * slope + wob + jog[band[:, 0]]) % w
        xf_rows.append((xf, k0, k1))
    count = np.zeros((h, w), dtype=np.int64)
    fract = np.zeros((h, w), dtype=bool)
    for xf, k0, k1 in xf_rows:
        on = (band >= k0) & (band <= k1)
        count += on & (xs >= xf[:, None])
        fract |= on & (xs == xf[:, None])
    # The last block of a bed wraps round to its first.
    per_band = np.zeros(K, dtype=np.int64)
    for xf, k0, k1 in xf_rows:
        per_band[k0 : k1 + 1] += 1
    count = np.where(count == per_band[band], 0, count)
    block = band * 1000 + count
    _, block = np.unique(block, return_inverse=True)
    block = block.reshape(h, w)
    bid = int(block.max()) + 1
    block_tone = [int(base_t[band[block == i][0]] + rng.choice([-1, 0, 0, 1])) for i in range(bid)]
    vfrac = np.zeros((h, w))
    for k in range(K):
        mine = band == k
        span = max(1, beds[k][0])
        vfrac = np.where(mine, (ys - lines[k][xs]) / span, vfrac)
    bt = np.array(block_tone)
    t = bt[block].copy()
    # The upper part of a block a tone lighter (the face leans back to
    # the light), its edge ragged.
    rag = noise(rng, h, w, 4) * 0.18
    t = t + np.where(vfrac + rag < 0.16, 1, 0) - np.where(vfrac + rag > 0.9, 1, 0)
    # The face broken by the pick into patches a tone up or down, so no
    # bed reads as one smooth board.
    patch = noise(rng, h, w, 9) + noise(rng, h, w, 4) * 0.35
    t = t + np.where(patch > 0.45, 1, 0) - np.where(patch < -0.5, 1, 0)
    # The pick's strokes.
    lean_k = np.where(np.arange(K) % 2 == 0, 1, -1) * np.where(rng.random(K) < 0.5, 1, 2)
    g = rng.integers(hatch[0], hatch[1] + 1, bid)[block]
    phase = rng.integers(0, 16, bid)[block]
    p = (xs * lean_k[band] + ys * 2 + phase) % (2 * g)
    dash = (noise(rng, h, w, 5) > -0.25) & (rng.random(bid) < hatch_share)[block]
    groove = dash & (p < 2)
    lit_lip = dash & (p >= 2) & (p < 4)
    t = np.where(groove, t - 1, t)
    t = np.where(lit_lip, t + 1, t)
    # Bed tops: ledges, overhangs and seams.
    first = np.zeros((h, w), dtype=bool)
    for k in range(1, K):
        first |= (band == k) & (ys == lines[k][xs])
    above = np.roll(band, 1, 0)
    up_rel = relief[np.clip(above, 0, K - 1)]
    my_rel = relief[band]
    seam_open = noise(rng, h, w, 14) > 0.15
    ledge = first & (my_rel > up_rel)
    hang = first & (my_rel < up_rel)
    flush = first & (my_rel == up_rel)
    ledge_run = noise(rng, h, w, 5) > -0.3
    t = np.where(ledge, t + np.where(ledge_run, 3, 2), t)
    t = np.where(np.roll(ledge, 1, 0), t + 1, t)
    # The overhang: its soffit faces down, a tone dark; under it a black
    # line of shade and a shaded row or two.
    # The shade is black only in stretches, where the overhang is
    # deepest; elsewhere a tone or two down: a black line the length of
    # the wall read as a course's joint.
    deep_hang = hang & (noise(rng, h, w, 9) > 0.05)
    t = np.where(np.roll(hang, -1, 0), t - 1, t)
    t = np.where(deep_hang, 1, np.where(hang, t - 2, t))
    t = np.where(np.roll(hang, 1, 0), t - np.where(np.roll(deep_hang, 1, 0), 2, 1), t)
    t = np.where(np.roll(hang, 2, 0) & (noise(rng, h, w, 3) > 0), t - 1, t)
    t = np.where(flush & seam_open, np.maximum(t - 3, 2), t)
    t = np.where(np.roll(flush & seam_open, 1, 0), t + 1, t)
    # The bed's foot over a ledge: its last row a tone down.
    t = np.where(np.roll(ledge, -1, 0), t - 1, t)
    # Fractures: a dark texel, a lit lip on its right, the block before
    # it a tone down along its edge.
    fract &= ~first
    t = np.where(fract, 1, t)
    t = np.where(np.roll(fract, 1, 1), t + 2, t)
    t = np.where(np.roll(fract, -1, 1) & (noise(rng, h, w, 3) > -0.2), t - 1, t)
    # Spalls: a scoop knocked off under a ledge or a bed's top, its back
    # in shade, its foot lit.
    for _ in range(spalls):
        cx, cy = int(rng.integers(0, w)), int(rng.integers(0, h))
        k = band[cy, cx]
        cy = int(lines[k][cx]) + 1 if k > 0 else 1
        rx, ry = rng.uniform(4, 9), rng.uniform(2.5, 4.5)
        d = np.hypot(_torus(xs, cx, w) / rx, (ys - cy) / ry) + noise(rng, h, w, 3) * 0.25
        scoop = (d < 1.0) & (ys >= cy) & (band == k)
        foot = scoop & ~np.roll(scoop, -1, 0)
        t = np.where(scoop, t - 2, t)
        t = np.where(scoop & ~np.roll(scoop, 1, 0), np.maximum(t - 3, 1), t)
        t = np.where(foot, t + 3, t)
    # Pits: two dark texels with a lit one under them.
    n = int(pits * w * h / 900)
    for _ in range(n):
        y, x = int(rng.integers(1, h - 3)), int(rng.integers(0, w))
        if first[y, x] or fract[y, x]:
            continue
        t[y, x] -= 3
        t[y, (x + 1) % w] -= 2
        t[y + 1, x] += 1
    s.tone = np.clip(t, 1, TOP)
    s.edge = fract | first
    s.facet = block
    return s


def wall_rock() -> Hewn:
    """The tunnel's wall: the living rock cut back by hand, four metres of
    it, in its beds (`WALL_STRATA`, `bedrock`): ledges caught by the
    light, softer beds worn back under the harder, the rock's own
    fractures, the pick's strokes across every block; graves cut into it
    in rows."""
    s = bedrock(4 * PX, PX, 3144, WALL_STRATA, frac=(26, 90), spalls=28)
    # What lies on a shelf shows only off the middle row: a shelf the game
    # cuts there opens its grave anyway.
    graves(s, WALL_GRAVES, 3103, remains=(0, 3, 8, 10))
    return s


def ground() -> np.ndarray:
    """The tunnel's floor: the rock itself, cut level and worn, split
    along its own joints into plates of every shape, each its own value,
    the cracks between narrow and dark with grit in them; old dust in thin
    drifts."""
    n = 2 * PX
    s = rubble(
        n,
        n,
        3203,
        (46, 38, 52, 42, 44, 34),
        40,
        100,
        # One bed of rock: its plates close in value (a tone or two apart,
        # never a checkerboard of pale and dark flags), barely swelling.
        ((4, 0.2), (5, 0.34), (6, 0.3), (7, 0.16)),
        rag=1.6,
        joint=(0.7, 1.1),
        radius=(2.0, 4.0),
        swell=1.6,
        relief=1.0,
        worn=0.35,
        pits=1.2,
        chips=0.6,
        cracks=0.6,
        layout="random",
        blots=False,
    )
    # The rock is one bed split by its own cracks, not flags laid side by
    # side: along much of their length the joints close up, to a seam a
    # tone under the rock either side or to nothing, so a crack runs out
    # into whole rock and the plates merge into broad, uneven floor.
    heal_rng = np.random.default_rng(3207)
    heal = s.joint & (noise(heal_rng, n, n, 22) + noise(heal_rng, n, n, 6) * 0.3 > 0.3)
    total = np.zeros((n, n))
    count = np.zeros((n, n))
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            t = np.roll(np.roll(s.tone, dy, 0), dx, 1)
            j = np.roll(np.roll(s.joint, dy, 0), dx, 1)
            total += np.where(j, 0, t)
            count += ~j
    near = np.floor(total / np.maximum(count, 1)).astype(np.int64)
    seam = heal & (noise(heal_rng, n, n, 5) > 0.15)
    s.tone = np.where(heal, np.where(seam, near - 1, near), s.tone)
    # And one bed underfoot, the main grey-brown with the warmer tufa here
    # and there (the colder grey beside it read as slate flags).
    s.bed = np.where(s.bed == 1, 0, s.bed)
    s.tone = np.clip(s.tone, 1, TOP)
    s.joint = s.joint & ~heal
    rng = np.random.default_rng(3209)
    # The pick's strokes faint across the plates: the floor was levelled
    # by hand too.
    ys, xs = np.mgrid[0:n, 0:n]
    stroke = ((xs + ys * 0.5 + (s.id * 5)) % 7 < 1) & (s.depth > 2.0) & (noise(rng, n, n, 6) > 0.1)
    s.tone[stroke] = np.maximum(s.tone[stroke] - 1, 2)
    px = coloured(s)
    crumbs = s.joint & (rng.random((n, n)) < 0.1)
    px[crumbs] = ROCK[4]
    drift = np.clip((noise(rng, n, n, 40) - 0.45) * 1.2 + noise(rng, n, n, 6) * 0.1, 0, 1)
    drift = np.where(s.joint, 0, drift)
    px = stepped(px, drift, (100, 95, 88), (0.14, 0.26))
    return grit(px, grit_field(3211, n, n), amount=0.17)


def hewn_roof(n: int, seed: int, *, cell: float = 34.0, base: int = 5) -> Hewn:
    """Rock overhead as the pick left it: the roof broken into facets of
    every shape (each the plane of a run of blows, lit by its own tilt to
    the light, a tone either side of `base`), the creases between them
    dark with the arris over each crease caught by the light, the pick's
    strokes across every facet at its own slant (herringbone where two
    meet), pits, a few long cracks. No joints: one rock."""
    s = Hewn(n, n, seed)
    rng = s.rng
    ys, xs = np.mgrid[0:n, 0:n].astype(float)
    count = int(round(n * n / (cell * cell)))
    pts = rng.random((count, 2)) * n
    warp_y = noise(rng, n, n, 11) * 3.0
    warp_x = noise(rng, n, n, 11) * 3.0
    best = np.full((n, n), np.inf)
    owner = np.zeros((n, n), dtype=np.int64)
    for i, (py, px_) in enumerate(pts):
        d = np.hypot(_torus(ys + warp_y, py, n), _torus(xs + warp_x, px_, n))
        closer = d < best
        owner = np.where(closer, i, owner)
        best = np.where(closer, d, best)
    s.facet = owner
    tilt = rng.normal(0, 1, (count, 2))
    tilt /= np.linalg.norm(tilt, axis=1, keepdims=True)
    lit = tilt @ np.array([-0.6, -0.8])  # the face turned to the light
    ft = base + np.round(lit * 0.55).astype(int)
    t = ft[owner].copy()
    # Across a facet, a step of light along its tilt.
    dy = np.where(np.abs(ys - pts[owner, 0]) > n / 2, ys - pts[owner, 0] - np.sign(ys - pts[owner, 0]) * n, ys - pts[owner, 0])
    dx = np.where(np.abs(xs - pts[owner, 1]) > n / 2, xs - pts[owner, 1] - np.sign(xs - pts[owner, 1]) * n, xs - pts[owner, 1])
    along = (dy * tilt[owner, 0] + dx * tilt[owner, 1]) / cell
    t = t + np.where(along < -0.3, 1, 0) - np.where(along > 0.45, 1, 0)
    # The pick's strokes, each facet at its own slant.
    lean = rng.choice([-2, -1, 1, 2], count)[owner]
    swap = (rng.random(count) < 0.5)[owner]
    g = rng.integers(5, 8, count)[owner]
    ph = rng.integers(0, 16, count)[owner]
    xi, yi = xs.astype(int), ys.astype(int)
    p = np.where(swap, xi * 2 + lean * yi, yi * 2 + lean * xi) + ph
    p = p % (2 * g)
    dash = noise(rng, n, n, 5) > -0.3
    t = np.where(dash & (p < 2), t - 1, t)
    t = np.where(dash & (p >= 2) & (p < 4), t + 1, t)
    # Creases: dark where a facet meets the one below or right of it, the
    # arris over it lit.
    below = np.roll(owner, -1, 0) != owner
    right = np.roll(owner, -1, 1) != owner
    crease = below | right
    t = np.where(np.roll(crease, 1, 0) | np.roll(crease, 1, 1), t - 1, t)
    t = np.where(crease, 2, t)
    arris = (np.roll(below, -1, 0) | np.roll(right, -1, 1)) & ~crease
    t = np.where(np.roll(crease, -1, 0) & ~crease, t + 2, t)
    t = np.where(arris & (noise(rng, n, n, 4) > 0), t + 1, t)
    # Pits.
    for _ in range(int(n * n / 700)):
        y, x = int(rng.integers(0, n)), int(rng.integers(0, n))
        t[y, x] -= 3
        t[y, (x + 1) % n] -= 2
        t[(y + 1) % n, x] += 1
    # Long cracks wandering across the facets.
    for _ in range(5):
        y, x = int(rng.integers(0, n)), int(rng.integers(0, n))
        d = rng.choice([-1, 1])
        for _ in range(int(rng.integers(30, 90))):
            t[y % n, x % n] = 1
            t[(y + 1) % n, x % n] += 1
            r = rng.random()
            x += 1
            y += d if r < 0.3 else 0
    s.tone = np.clip(t, 1, TOP)
    return s


def ceiling() -> np.ndarray:
    """The rock overhead, hewn (`hewn_roof`): facets of the pick's blows,
    each lit by its own tilt with its strokes across it, the creases
    between them dark under a lit arris; a tone or two under the walls,
    each facet of the main grey-brown or, one in four, the colder grey.
    No soot, and no broad patches of one bed or the other: blotches
    across the facets read as a smear."""
    n = 2 * PX
    s = hewn_roof(n, 3307)
    rng = np.random.default_rng(3311)
    cold = rng.random(int(s.facet.max()) + 1) < 0.25
    s.bed = np.where(cold[s.facet], 1, 0)
    return grit(hewn_colour(s), grit_field(3313, n, n), amount=0.13, specks=0.006)


# The band of the structure the members show (its bottom V).
MEMBER_BAND = kits.OWN_BAND["bone-cavern"]


def dressed() -> np.ndarray:
    """The rock left standing for the members (the ribs, their posts, the
    arch's ring, a crystal's shelf, a lantern's cage): the walls' own beds
    and fractures (`bedrock`), a tone under them, the pick's strokes across
    every block, drawn at twice the walls' texels (a post is often the
    nearest thing in view, drawn large). No broad planes: one read as
    broken geometry at the frame's edge."""
    n = 2 * PX
    beds = tuple((hgt, bed, tone - 1, rel) for hgt, bed, tone, rel in WALL_STRATA + WALL_STRATA)
    s = bedrock(n, n, 3401, beds, frac=(30, 90), spalls=16)
    return grit(hewn_colour(s), grit_field(3401, n, n), amount=0.1, specks=0.006)


# The tablet cut into a cell of the wall (`detail.png`): its columns and
# rows (left, top, right, bottom), the ears either side, and its tone.
TABLET = (34, 36, 94, 92)
EAR = 9
TABLET_TONE = 7


def panel(wall: Hewn) -> np.ndarray:
    """A cell of the rock (its third metre, uncut by graves) with a tablet
    cut into it: a sunk field with a dovetail ear either side, its reveals
    in shade along the top and left and lit along the bottom and right,
    an incised border, a plain cross in a roundel and lines of an
    inscription worn past reading. The rock round it is the wall's own."""
    rng = np.random.default_rng(3501)
    base = wall.tone[:, 2 * PX : 3 * PX].copy()
    bed = wall.bed[:, 2 * PX : 3 * PX]
    ys, xs = np.mgrid[0:PX, 0:PX]
    x0, y0, x1, y1 = TABLET
    mid_y = (y0 + y1) / 2
    field = (xs >= x0) & (xs < x1) & (ys >= y0) & (ys < y1)
    # The ears: dovetails either side, narrowing toward the field.
    for side in (-1, 1):
        ex = x0 - 1 if side < 0 else x1
        reach = np.where(side < 0, ex - xs, xs - ex)
        half = 13 - reach * 0.9
        field |= (reach >= 0) & (reach < EAR) & (np.abs(ys - mid_y) < half)
    face = noise(rng, PX, PX, 14) * 0.7 + noise(rng, PX, PX, 5) * 0.3
    t = TABLET_TONE + np.select([face > 0.5, face > -0.5], [1, 0], -1)
    top = field & ~np.roll(field, 1, 0) | field & ~np.roll(field, 2, 0)
    left = field & ~np.roll(field, 1, 1) | field & ~np.roll(field, 2, 1)
    bottom = field & ~np.roll(field, -1, 0)
    right = field & ~np.roll(field, -1, 1)
    t = np.where(top | left, TABLET_TONE - 3, t)
    t = np.where(bottom | right, TABLET_TONE + 2, t)
    # An incised border inside the field.
    m = 5
    bx0, by0, bx1, by1 = x0 + m, y0 + m, x1 - m - 1, y1 - m - 1
    groove = (((xs == bx0) | (xs == bx1)) & (ys >= by0) & (ys <= by1)) | (((ys == by0) | (ys == by1)) & (xs >= bx0) & (xs <= bx1))
    lip = np.roll(groove, 1, 0) & ~groove | np.roll(groove, 1, 1) & ~groove
    t = np.where(lip & field, t + 1, t)
    t = np.where(groove, TABLET_TONE - 4, t)
    # A plain cross in a roundel, high on the field.
    cx, cy, r = (x0 + x1) / 2 - 0.5, by0 + 12, 7.5
    dist = np.hypot(xs - cx, ys - cy)
    ring = (dist > r - 1.1) & (dist <= r)
    arm = ((np.abs(xs - cx) < 1.0) & (np.abs(ys - cy) < r - 2)) | ((np.abs(ys - cy) < 1.0) & (np.abs(xs - cx) < r - 2))
    t = np.where(ring | arm, TABLET_TONE - 3, t)
    t = np.where((np.roll(ring | arm, 1, 0) & ~(ring | arm)) & (dist < r + 1.5), t + 1, t)
    # Lines of an inscription.
    wear = noise(rng, PX, PX, 8)
    for row in range(int(cy + r + 5), by1 - 3, 6):
        x = bx0 + 4
        while x < bx1 - 5:
            word = int(rng.integers(3, 8))
            for i in range(word):
                if x + i >= bx1 - 3:
                    break
                if wear[row, x + i] > -0.35 and rng.random() < 0.8:
                    t[row, x + i] = TABLET_TONE - 3
                    t[row + 1, x + i] = max(t[row + 1, x + i], TABLET_TONE + 1)
            x += word + int(rng.integers(2, 4))
    # The rock round it: shade where the field was cut back (a texel of
    # the face's arris over its top-left, lit under its bottom-right).
    out_tone = np.where(field, np.clip(t, 1, TOP), base)
    around_br = (np.roll(field, 1, 0) | np.roll(field, 1, 1)) & ~field
    out_tone = np.where(around_br, np.minimum(out_tone + 1, TOP), out_tone)
    tmp = Hewn(PX, PX, 0)
    tmp.tone = np.clip(out_tone, 1, TOP)
    tmp.bed = np.where(field, 0, bed)
    return hewn_colour(tmp)


def arch(wall: Hewn) -> np.ndarray:
    """The stairs' doorway, cut through the rock: a round-headed opening,
    its reveal the rock's own (in shade over the head and down the left,
    lit up the right and along its foot), no voussoirs, no jambs of
    another stone; the opening black."""
    tone = wall.tone[:, 2 * PX : 3 * PX].copy()
    bed = wall.bed[:, 2 * PX : 3 * PX]
    ys, xs = np.mgrid[0:PX, 0:PX].astype(float)
    rng = np.random.default_rng(3601)
    cx, spring, half = 63.5, 56.0, 31.0
    wob = noise(rng, PX, PX, 6) * 1.2
    r = np.where(ys < spring, np.hypot(xs - cx, ys - spring), np.abs(xs - cx)) + wob
    hole = r < half
    reveal = (r >= half) & (r < half + 4)
    lit_side = (xs > cx) & (ys > spring - 18)
    t = tone.copy()
    t = np.where(reveal & ~lit_side, np.maximum(t - 3, 1), t)
    t = np.where(reveal & lit_side, np.minimum(t + 1, TOP), t)
    t = np.where((r >= half + 4) & (r < half + 5) & ~lit_side, np.maximum(t - 1, 1), t)
    t = np.where(hole, 1, t)
    t = np.where(hole & (r > half - 2) & (ys < spring), 2, t)
    tmp = Hewn(PX, PX, 0)
    tmp.tone = np.clip(t, 1, TOP)
    tmp.bed = bed
    out = hewn_colour(tmp)
    out[hole & (r <= half - 2)] = ROCK[0]
    return out



# The share of their painted colour the game leaves the catacombs' surfaces
# (level.rs STYLES, `saturation`; its props keep the same share of theirs,
# so the stalagmites and heaps painted for every cave sit grey in the rock).
SATURATION = 0.25


def for_the_grade(px: np.ndarray) -> np.ndarray:
    """The colours as drawn, written so the game shows them: it keeps only
    `SATURATION` of each surface's colour (mixing it toward its linear
    luminance, `depth_grade.wgsl`), so each texel's departure from its
    luminance is written that many times over."""
    c = px.astype(float) / 255.0
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    y = lin @ kits.LUMA
    lin = y[..., None] + (lin - y[..., None]) / SATURATION
    return np.round(kits.to_srgb(lin) * 255).astype(np.uint8)



def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    wall = wall_rock()
    wall_px = weathered_rock(wall, hewn_px(wall), 3107)
    grain = grit_field(3101, PX, 4 * PX)
    out = {
        # Few pale grains on the rock: at the game's size a lone pale
        # texel on a dark face read as a stray speck of light.
        "wall": grit(wall_px, grain, amount=0.09, specks=0.005),
        "ground": ground(),
        "ceiling": ceiling(),
        "structure": dressed(),
        "detail": grit(panel(wall), grain, amount=0.09, specks=0.005),
        "arch": grit(arch(wall), grain),
    }
    # The wall is cut rock, not coursed: no row of it is as dark as a bed
    # joint (depth.rs `coursing`, the catacombs' `Coursing::Rubble`).
    rows = (for_the_grade(out["wall"]).astype(float) @ [0.299, 0.587, 0.114]).mean(1)
    median = np.sort(rows)[len(rows) // 2]
    beds = [r for r in range(len(rows)) if rows[r] <= 0.7 * median and rows[r] <= rows[r - 1] and rows[r] <= rows[(r + 1) % len(rows)]]
    print(f"wall rows as dark as a joint {beds}")
    for name, seen in out.items():
        pixels = for_the_grade(seen)
        kits.save_png(Image.fromarray(pixels), OUT / f"{name}.png")
        lum = kits.luminance(pixels.astype(float))
        print(f"{name:10s} {pixels.shape[1]} x {pixels.shape[0]}  luminance {lum:.3f}  colours {len(np.unique(pixels.reshape(-1, 3), axis=0))}")
        if a.preview:
            a.preview.mkdir(parents=True, exist_ok=True)
            tiled = np.tile(seen, (2, 2, 1))
            Image.fromarray(tiled).resize((tiled.shape[1] * 3, tiled.shape[0] * 3), Image.NEAREST).save(a.preview / f"{name}.png")


if __name__ == "__main__":
    main()
