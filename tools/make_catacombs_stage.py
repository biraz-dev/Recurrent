#!/usr/bin/env python3
"""The catacombs' own rock, drawn texel by texel.

    python3 tools/make_catacombs_stage.py [--preview DIR]

The catacombs are tunnels cut through dull rock and lined, where the rock
was poor, with the rubble that came out of them: rough stones roughly
squared and laid in ten rough courses up the wall (coursed rubble: the
beds wander, the stones are every length), their joints packed with dark
earth. A "metre" here is the game's unit, a wall's height and a cell's
breadth, so a stone a tenth of it is one you can count at the game's
size, never a boulder bigger than the flags under it. Every
surface here is drawn at 128 texels a metre as a painter places it: each
stone a low pillow of rock (`rubble`) whose top and left arris catch the
light two and three tones over its face, whose foot and right end fall
into shade, its face broken into a few flat planes, pitted, chipped and
now and then cracked; the joints between are near black, wide where the
stones' corners round away, and a little earth shows in them. Stones
differ in value one from the next and come from three beds of the same
rock (`BEDS`: the main grey-brown, a plainer grey, a warmer, yellower
tufa), so no stretch of wall reads like the one beside it. A few long
through-stones run as deep as two courses, and here and there a hole in
the rubble was mended with small stones packed tight (`patched`).

Colour. One ramp of twelve (`ROCK`), all in the flames' warm family:
joints a warm near-black, shade that turns umber as it darkens, a dull
grey-brown in the middle values, a pale bone at the top, low in
saturation throughout. The lantern and the torch are the only warm,
saturated colour, and the rock takes them; the glowing fungus (a prop) is
the one green. Damp rises from
the floor: the lowest course is a tone darker in stepped drifts, and a
white bloom of nitre crusts a few low stones; water stains run down from
some joints. The upper courses stay clean.

Every surface then takes the rock's grain (`grit`: each texel a little
lighter or darker, warmer or cooler than the next, pale grains and dark
pits), so the stone reads gritty and hand-placed at the game's size, never
smooth (the owner's grain: a median |Laplacian| over the local mean of
0.8 or more inside the stones, as the keep's kit stone carries). Nothing
is filtered or scaled; every texture wraps on itself. The game keeps only
a quarter of the catacombs' painted colour (`SATURATION`, as their props
keep of theirs), so each texel's colour is written four times over
(`for_the_grade`) and shows as drawn; `--preview` shows it as drawn. It
writes, under
crates/zrpg/assets/stages/bone-cavern/:

    wall.png       512 x 128   coursed rubble, four metres of it: rough
                               stones a tenth of a metre high and a tenth
                               to a third long, in ten wandering courses
                               of every depth, a few through-stones two
                               courses deep, two mended patches,
                               damp low and nitre on a few of the lowest
                               stones, few pale grains (a lone pale texel
                               read as a stray speck of light)
    ground.png     256 x 256   the floor: big rough flags of the same rock,
                               flatter than the walls' stones and worn
                               pale in their middles, each its own value,
                               the joints dark earth with grit in them
    ceiling.png    256 x 256   the rock overhead, cut flat: slabs of it a
                               quarter metre or so, split along the rock's
                               own joints into every shape (no grid of
                               flags), a tone under the walls, the pick's
                               marks running across them in short
                               slanting rows, old soot in a few broad
                               dabs
    structure.png  128 x 128   the rock squared into blocks for the
                               members (the ribs and their posts, the
                               arch's ring, a crystal's shelf, a lantern's
                               cage), at the walls' own texels and in
                               their ten courses
    detail.png     128 x 128   a cell of the wall with a slab of the rock
                               let into it: the rubble cut back round a
                               dressed slab sunk a little into the wall
                               (its top and left reveals in shade, its
                               bottom and right lit), an incised border, a
                               plain cross in a roundel and lines of an
                               inscription worn past reading
    arch.png       128 x 128   the stairs' arch: the wall, its doorway
                               ringed by rough voussoirs and jamb stones

The output is deterministic: a second run changes nothing. Requires NumPy
and Pillow. The table in crates/zrpg/src/stage_kits.rs is written by
tools/make_stage_kits.py, which knows this stage's files are made here
(`PAINTED`) and reads its trims' band from `OWN_BAND`.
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

# The rock, dark to light, in one warm family (the owner's rule: every
# piece of a place shares its light's hue): joints a warm near-black,
# shade that turns umber as it darkens, a dull grey-brown in the middle,
# a pale bone at the top. No slate: a cold shade read as a purple cast
# splitting the rock from the warm pools of its lanterns.
ROCK = np.array(
    [
        (9, 7, 6),
        (17, 13, 11),
        (27, 21, 18),
        (38, 31, 27),
        (50, 42, 36),
        (63, 54, 46),
        (77, 67, 57),
        (92, 81, 69),
        (108, 96, 82),
        (125, 112, 96),
        (144, 130, 112),
        (166, 151, 130),
    ],
    dtype=np.uint8,
)
TOP = len(ROCK) - 1


def _bed(gain: tuple[float, float, float], lift: float = 0.0) -> np.ndarray:
    """Another bed of the same rock: the ramp's values, its hue nudged."""
    out = ROCK.astype(float) * np.array(gain) + lift
    out[:2] = ROCK[:2]  # the joints' black is the same in every bed
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


# Three beds of the rock: the main grey-brown, a plainer grey, a warmer,
# yellower tufa. The same values; the rock differs by bed, never by a
# separate hue (the grey is the brown with a little of its colour gone,
# never a blue).
BEDS = (ROCK, _bed((0.97, 0.995, 1.03)), _bed((1.05, 1.02, 0.92)))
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
    stones `lo` to `hi` long, none within `clear` of an end in `avoid`.
    Each stone's length is drawn from those that keep its end clear."""
    def free(e: int) -> bool:
        return all(min((e - a) % width, (a - e) % width) >= clear for a in avoid)

    for _ in range(4000):
        first = int(rng.integers(0, hi))
        if not free(first):
            continue
        ends, x = [first], first
        while True:
            rest = first + width - x
            if lo <= rest <= hi:
                return [e % width for e in ends]
            fits = [n for n in range(lo, hi + 1) if free((x + n) % width) and first + width - (x + n) >= lo]
            if not fits:
                break
            x += int(rng.choice(fits))
            ends.append(x)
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
    bonders: int = 0,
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
    pale in its middle (`worn`); then pits, chips and cracks. `bonders`
    stones are laid through two courses at once, each a long, deep stone
    the beds run into, so no wall reads as courses of one size."""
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
                s.stones.append({"tone": tone, "bed": bed, "len": length, "h": float(np.mean(span))})
                sid += 1
    # Through-stones: a few long stones as deep as two courses, laid over
    # whatever the courses put there, their own joint round them.
    for _ in range(bonders if layout == "courses" else 0):
        k = int(rng.integers(0, len(heights) - 1))
        e = float(rng.uniform(0, w))
        length = float(rng.uniform(hi * 0.7, hi * 1.25))
        topx = beds[k][xs]
        botx = beds[k + 2][xs] if k + 2 < len(heights) else beds[0][xs] + h
        v = (ys - topx) % h
        span = botx - topx
        uu = (xs - e) % w
        inside = (uu < length) & (v < span)
        dl, dr = uu, length - 1 - uu
        dt, db = v, span - 1 - v
        dx, dy = np.minimum(dl, dr), np.minimum(dt, db)
        r = float(rng.uniform(*radius)) + 1.0
        corner = (dx < r) & (dy < r)
        d = np.where(corner, r - np.hypot(r - dx, r - dy), np.minimum(dx, dy)) + rag_field
        jw = float(rng.uniform(*joint)) + 0.3
        tone = int(rng.choice(tones, p=shares))
        bed = int(rng.choice(len(BEDS), p=BED_SHARES))
        on = inside & (d >= jw)
        s.id[inside] = -1
        s.id[on] = sid
        s.depth[on] = d[on] - jw
        s.bed[inside] = bed
        s.stones.append({"tone": tone, "bed": bed, "len": length, "h": float(np.mean(span))})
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
    plane = np.select([face > 0.75, face > 0.05 - (1 - planes), face > -0.7], [1, 0, -1], -2)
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


# The wall's courses from the top of its metre: rough, of every depth
# from a twelfth of a metre to a seventh, so no two neighbouring courses
# match and the wall never reads as brick; the lowest a little deeper
# (the footing).
COURSES = (9, 15, 10, 13, 16, 11, 14, 9, 17, 14)
WALL_VALUES = ((3, 0.05), (4, 0.12), (5, 0.2), (6, 0.24), (7, 0.2), (8, 0.13), (9, 0.06))
# How many metres of wall its painting runs before it repeats (depth.rs,
# the catacombs' `Paintings::wall`): four, so a long tunnel shows no stone
# twice in a view.
WALL_CELLS = 4


def wall_sheet() -> Rubble:
    """Coursed rubble: rough stones a tenth of the wall's height, laid in
    ten rough courses of every depth whose beds wander, a few long
    through-stones as deep as two courses, so a wall reads stone by stone
    at the game's size, never as bricks, and no stone outgrows the flags
    under it."""
    return rubble(
        WALL_CELLS * PX,
        PX,
        3101,
        COURSES,
        10,
        48,
        WALL_VALUES,
        bed_wander=1.0,
        end_wander=1.5,
        radius=(1.5, 4.5),
        joint=(0.45, 0.9),
        rag=0.9,
        swell=1.6,
        relief=1.8,
        spall=0.5,
        planes=0.55,
        pits=0.8,
        chips=0.45,
        cracks=0.1,
        split=0.7,
        clear=4,
        bonders=9,
    )


def patched(s: Rubble, px: np.ndarray, seed: int) -> np.ndarray:
    """Where the wall was mended: a few patches of small stones packed
    into a hole in the rubble, each a ragged blob of whole small stones
    with a dark joint round it."""
    rng = np.random.default_rng(seed)
    h, w = s.h, s.w
    small = rubble(
        w,
        h,
        seed + 1,
        (7, 8, 6, 9, 7, 8, 6, 8, 7, 9, 6, 8, 7, 8, 7, 9, 8),
        6,
        16,
        ((3, 0.15), (4, 0.3), (5, 0.3), (6, 0.25)),
        bed_wander=0.7,
        end_wander=0.8,
        radius=(1.0, 2.5),
        joint=(0.45, 0.8),
        swell=1.2,
        relief=1.4,
        pits=0.4,
        chips=0.2,
        cracks=0.0,
        clear=3,
    )
    spx = coloured(small)
    ys, xs = np.mgrid[0:h, 0:w]
    out = px.copy()
    wob = noise(rng, h, w, 6)
    for cx, cy, rx, ry in ((0.31, 0.36, 15, 20), (0.78, 0.62, 19, 15)):
        cx, cy = cx * w, cy * h
        dx = np.minimum(np.abs(xs - cx), w - np.abs(xs - cx)) / rx
        blob = dx**2 + ((ys - cy) / ry) ** 2 + wob * 0.4 < 1.0
        # Whole small stones only: those mostly inside the blob.
        ids = np.unique(small.id[blob & (small.id >= 0)])
        keep = [i for i in ids if (blob & (small.id == i)).sum() >= 0.6 * (small.id == i).sum()]
        mask = np.isin(small.id, keep)
        grown = mask.copy()
        for dy in (-1, 0, 1):
            for ddx in (-1, 0, 1):
                grown |= np.roll(np.roll(mask, dy, 0), ddx, 1)
        out[grown] = ROCK[1]
        out[mask] = spx[mask]
        s.joint[grown & ~mask] = True
    return out


def weathered(s: Rubble, px: np.ndarray, seed: int) -> np.ndarray:
    """Damp rising from the floor (the lowest course and a half a tone or
    two darker in drifts), nitre on a few low stones, and water stains
    running down from some joints. The upper courses stay clean."""
    rng = np.random.default_rng(seed)
    h, w = s.h, s.w
    rise = np.clip((np.arange(h)[:, None] / h - 0.62) / 0.38, 0, 1)
    damp = np.clip(rise * 1.3 + noise(rng, h, w, 24) * 0.45 + noise(rng, h, w, 6) * 0.15 - 0.15, 0, 1)
    out = stepped(px, damp, None, (0.14, 0.26))
    # Nitre: pale crust on the faces of a few of the lowest stones, in
    # dithered patches thickest along their tops.
    bloom = np.clip((noise(rng, h, w, 14) - 0.2) * 2.2, 0, 1) * np.clip((np.arange(h)[:, None] / h - 0.7) * 4, 0, 1)
    bloom = np.where(s.joint | (s.tone < 4), 0.0, bloom)
    out = stepped(out, bloom, NITRE, (0.22, 0.4))
    # Stains: streaks a tone darker running down from under a bed joint.
    for _ in range(10):
        x = int(rng.integers(0, w))
        y = int(rng.integers(0, h // 2))
        for _ in range(h):
            if s.joint[y % h, x] and not s.joint[(y + 1) % h, x]:
                break
            y += 1
        wide, length = int(rng.integers(2, 4)), int(rng.integers(10, 34))
        for i in range(1, length):
            for j in range(wide - (i > length * 0.7)):
                yy, xx = (y + i) % h, (x + j) % w
                if not s.joint[yy, xx]:
                    out[yy, xx] = (out[yy, xx].astype(float) * 0.8).astype(np.uint8)
    return out


def ground() -> np.ndarray:
    """Big rough flags of the rock, two metres square: flatter than the
    walls' stones and worn pale in their middles, each its own value, the
    joints dark earth with grit in them."""
    n = 2 * PX
    s = rubble(
        n,
        n,
        3203,
        (48, 40, 52, 44, 36, 36),
        44,
        96,
        ((4, 0.1), (5, 0.22), (6, 0.3), (7, 0.22), (8, 0.12), (9, 0.04)),
        bed_wander=2.0,
        end_wander=1.5,
        radius=(1.5, 4.0),
        joint=(0.7, 1.3),
        rag=0.9,
        swell=2.6,
        relief=1.2,
        split=0.6,
        clear=12,
        worn=1.0,
        pits=1.4,
        chips=0.7,
        cracks=0.35,
    )
    px = coloured(s)
    rng = np.random.default_rng(3209)
    # Grit lodged in the joints: pale crumbs of the rock.
    crumbs = s.joint & (rng.random((n, n)) < 0.12)
    px[crumbs] = ROCK[5]
    # Old dust lying over the flags in thin drifts.
    drift = np.clip((noise(rng, n, n, 40) - 0.2) * 1.5 + noise(rng, n, n, 6) * 0.2, 0, 1)
    drift = np.where(s.joint, 0, drift)
    px = stepped(px, drift, (104, 98, 90), (0.14, 0.26))
    return grit(px, grit_field(3211, n, n), amount=0.15)


def ceiling() -> np.ndarray:
    """The rock overhead, cut flat: slabs of it split along their
    joints, a tone under the walls, the pick's marks running across them
    in short slanting rows, old soot in a few broad dabs."""
    n = 2 * PX
    s = rubble(
        n,
        n,
        3307,
        (26, 30, 24, 32, 28, 22, 30, 28, 36),
        30,
        72,
        ((3, 0.08), (4, 0.18), (5, 0.3), (6, 0.28), (7, 0.16)),
        bed_wander=2.5,
        end_wander=2.0,
        radius=(2.0, 5.0),
        joint=(0.7, 1.3),
        swell=2.6,
        relief=2.2,
        pits=0.8,
        chips=0.3,
        cracks=0.45,
        # No courses overhead: the rock split along its own joints into
        # slabs of every shape, never a grid of flags.
        layout="random",
    )
    rng = np.random.default_rng(3311)
    # The pick's marks: short slanting grooves in rows across each slab,
    # a dark texel pair with a lit one beside it.
    for row in range(0, n, 7):
        x = int(rng.integers(0, 6))
        while x < n:
            y = (row + int(rng.integers(0, 3))) % n
            for i in range(3):
                yy, xx = (y + i) % n, (x + i) % n
                if not s.joint[yy, xx] and s.depth[yy, xx] > 1.5:
                    s.tone[yy, xx] = max(2, s.tone[yy, xx] - 2)
                    if not s.joint[yy, (xx + 1) % n]:
                        s.tone[yy, (xx + 1) % n] = min(TOP, s.tone[yy, (xx + 1) % n] + 1)
            x += int(rng.integers(6, 11))
    px = coloured(s)
    soot = np.clip((noise(rng, n, n, 64) - 0.35) * 1.4, 0, 1)
    soot = np.where(s.joint, 0, soot)
    px = stepped(px, soot, None, (0.16, 0.28))
    return grit(px, grit_field(3313, n, n), amount=0.1)


# The band of the squared rock the members show (its bottom V): a course
# of it lies over these rows.
MEMBER_BAND = kits.OWN_BAND["bone-cavern"]


def dressed() -> np.ndarray:
    """The rock squared into blocks for the members (the ribs, their
    posts, the arch's ring, a crystal's shelf, a lantern's cage), a metre
    square at the walls' own texels and in the walls' own ten courses
    (`COURSES`), so a post or a rib is the rubble lining carried on in
    squarer stones, course for course, never a module of bigger blocks
    stood against it (five courses of big blocks read as a separate slab
    beside you): blocks an eighth to a quarter of a metre long, their
    arrises a little rounded and lit as the walls' stones are. A member
    takes its painting along its length (U up a post, along a rib), so the
    courses are drawn running down the sheet: up a post they lie level,
    stone on stone as the wall's beside it, and along a rib they are the
    blocks of a flat arch, never stripes running up a post."""
    s = rubble(
        PX,
        PX,
        3401,
        COURSES,
        16,
        34,
        ((4, 0.2), (5, 0.3), (6, 0.3), (7, 0.2)),
        bed_wander=0.4,
        end_wander=0.5,
        radius=(1.2, 3.0),
        joint=(0.5, 1.0),
        rag=0.6,
        swell=2.2,
        relief=1.8,
        pits=0.9,
        chips=0.5,
        cracks=0.12,
        clear=4,
        split=0.0,
    )
    px = grit(coloured(s), grit_field(3401, PX, PX), amount=0.12)
    # Lit top and left arrises swap places, so the light still falls from
    # the upper left.
    return np.ascontiguousarray(px.transpose(1, 0, 2))


# The slab let into a cell of wall (`detail.png`): its columns and rows
# (left, top, right, bottom), and how deep its reveals read.
SLAB = (30, 18, 98, 106)
SLAB_TONE = 6


def panel(wall: Rubble, wall_px: np.ndarray) -> np.ndarray:
    """A cell of the wall (its first metre) with a slab of the rock let
    into it: the rubble cut back round it with a dark joint, the slab sunk
    a little into the wall (its top and left reveals in shade, its bottom
    and right lit), an incised border, a plain cross in a roundel and
    lines of an inscription worn past reading."""
    rng = np.random.default_rng(3501)
    out = wall_px[:, :PX].copy()
    x0, y0, x1, y1 = SLAB
    tone = np.full((PX, PX), -1, dtype=np.int64)
    ys, xs = np.mgrid[0:PX, 0:PX]
    inside = (xs >= x0) & (xs < x1) & (ys >= y0) & (ys < y1)
    # The face: a dressed slab, its planes broad and soft.
    face = noise(rng, PX, PX, 16) * 0.8 + noise(rng, PX, PX, 6) * 0.3
    t = SLAB_TONE + np.select([face > 0.55, face > -0.45], [1, 0], -1)
    # The reveals: two texels deep, in shade along the top and left (the
    # wall's edge overhangs the light), lit along the bottom and right.
    top = inside & (ys < y0 + 3)
    left = inside & (xs < x0 + 3)
    bottom = inside & (ys >= y1 - 2)
    right = inside & (xs >= x1 - 2)
    t = np.where(top | left, SLAB_TONE - 3 + (ys - y0 + xs - x0 > 4), t)
    t = np.where(bottom | right, SLAB_TONE + 2, t)
    # An incised border: a groove dark on its upper and left side, its
    # lip lit under it.
    m = 8
    bx0, by0, bx1, by1 = x0 + m, y0 + m, x1 - m - 1, y1 - m - 1
    groove = (((xs == bx0) | (xs == bx1)) & (ys >= by0) & (ys <= by1)) | (((ys == by0) | (ys == by1)) & (xs >= bx0) & (xs <= bx1))
    lip = (((xs == bx0 + 1) | (xs == bx1 + 1)) & (ys > by0) & (ys <= by1 + 1)) | (((ys == by0 + 1) | (ys == by1 + 1)) & (xs > bx0) & (xs <= bx1 + 1))
    t = np.where(lip & inside, t + 1, t)
    t = np.where(groove & inside, SLAB_TONE - 4, t)
    # A plain cross in a roundel, high on the slab.
    cx, cy, r = (x0 + x1) // 2, by0 + 17, 10.5
    dist = np.hypot(xs - cx + 0.5, ys - cy + 0.5)
    ring = (dist > r - 1.2) & (dist <= r)
    ring_lip = (dist > r) & (dist <= r + 1) & (ys > cy)
    arm = ((abs(xs - cx + 0.5) < 1.6) & (abs(ys - cy + 0.5) < r - 3)) | ((abs(ys - cy + 0.5) < 1.6) & (abs(xs - cx + 0.5) < r - 3))
    arm_lip = np.roll(arm, 1, 0) & ~arm | np.roll(arm, 1, 1) & ~arm
    t = np.where(ring_lip, t + 1, t)
    t = np.where(ring, SLAB_TONE - 3, t)
    t = np.where(arm_lip & (dist < r - 1.5), t + 1, t)
    t = np.where(arm, SLAB_TONE - 3, t)
    # Lines of an inscription, worn past reading: rows of short incised
    # strokes, broken where the face has worn.
    wear = noise(rng, PX, PX, 8)
    for row in range(cy + 17, by1 - 4, 7):
        x = bx0 + 4
        while x < bx1 - 6:
            word = int(rng.integers(3, 10))
            for i in range(word):
                if x + i >= bx1 - 4:
                    break
                if wear[row, x + i] > -0.35 and rng.random() < 0.8:
                    t[row, x + i] = SLAB_TONE - 3
                    t[row + 1, x + i] = max(t[row + 1, x + i], SLAB_TONE + 1)
                    if rng.random() < 0.35:
                        t[row - 1, x + i] = SLAB_TONE - 2
            x += word + int(rng.integers(2, 4))
    # Chips knocked off its edges.
    for _ in range(5):
        side = int(rng.integers(4))
        k = int(rng.integers(6, 60))
        size = int(rng.integers(2, 5))
        for i in range(size):
            for j in range(size - i):
                if side == 0:
                    y, x = y0 + j, x0 + 4 + k % (x1 - x0 - 8) + i
                elif side == 1:
                    y, x = y1 - 1 - j, x0 + 4 + k % (x1 - x0 - 8) + i
                elif side == 2:
                    y, x = y0 + 4 + k % (y1 - y0 - 8) + i, x0 + j
                else:
                    y, x = y0 + 4 + k % (y1 - y0 - 8) + i, x1 - 1 - j
                t[y, x] = 2
    t = np.clip(t, 1, TOP)
    slab = ROCK[t]
    out[inside] = slab[inside]
    # The rubble is cut back round the slab: a dark joint a texel or two
    # wide, the stones' cut ends lit and shaded as their arrises are.
    ring_out = (xs >= x0 - 2) & (xs < x1 + 2) & (ys >= y0 - 2) & (ys < y1 + 2) & ~inside
    out[ring_out] = ROCK[1]
    out[ring_out & ((ys == y1 + 1) | (xs == x1 + 1)) & ~wall.joint[:, :PX]] = ROCK[0]
    return out


def arch(wall_px: np.ndarray) -> np.ndarray:
    """The stairs' arch: a cell of the wall, its doorway ringed by rough
    voussoirs and jamb stones of the rock, the opening black."""
    rng = np.random.default_rng(3601)
    out = wall_px[:, :PX].copy()
    ys, xs = np.mgrid[0:PX, 0:PX].astype(float)
    cx, spring, half = 63.5, 58.0, 30.0
    ring_w = 13.0
    # The opening: jambs straight up to the springing, a round head over.
    r = np.where(ys < spring, np.hypot(xs - cx, ys - spring), abs(xs - cx))
    hole = r < half
    ring = (r >= half) & (r < half + ring_w) & (ys < PX)
    # Voussoirs: the ring cut radially into stones, jambs into courses.
    ang = np.degrees(np.arctan2(spring - ys, xs - cx))
    cut_head = (ys < spring) & (np.abs(((ang + 90) % 15) - 7.5) > 6.6)
    jamb_rows = (ys >= spring) & (np.isin(ys.astype(int) % 18, (0,)))
    joint = ring & (cut_head | jamb_rows | (np.abs(r - half - ring_w + 0.5) < 0.7))
    tone = np.full((PX, PX), 6)
    lump = noise(rng, PX, PX, 5)
    tone = np.where(lump > 0.4, 7, np.where(lump < -0.4, 5, 6))
    # The ring's stones lit on the side toward the upper left, shaded on
    # their inner face.
    inner = ring & (r < half + 2)
    tone = np.where(inner, 4, tone)
    tone = np.where(ring & (r > half + ring_w - 2.5) & (ys < spring), 8, tone)
    stone = ROCK[np.clip(tone, 0, TOP)]
    out[ring] = stone[ring]
    out[joint] = ROCK[1]
    out[(r >= half + ring_w) & (r < half + ring_w + 1)] = ROCK[1]
    # The opening: black, a tone of rock just inside the soffit.
    out[hole] = ROCK[0]
    out[hole & (r > half - 2) & (ys < spring)] = ROCK[2]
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
    wall = wall_sheet()
    wall_px = weathered(wall, patched(wall, coloured(wall), 3121), 3107)
    grain = grit_field(3101, PX, WALL_CELLS * PX)
    out = {
        # Few pale grains on the rubble: at the game's size a lone pale
        # texel on a dark stone read as a stray speck of light.
        "wall": grit(wall_px, grain, amount=0.09, specks=0.005),
        "ground": ground(),
        "ceiling": ceiling(),
        "structure": dressed(),
        "detail": grit(panel(wall, wall_px), grain, amount=0.09, specks=0.005),
        "arch": grit(arch(wall_px), grain),
    }
    # The wall's bed joints, as the game's coursing table must list them
    # (depth.rs `coursing`, the catacombs' rows): every row darker than
    # 0.7 of the median row and darker than the rows either side.
    rows = (for_the_grade(out["wall"]).astype(float) @ [0.299, 0.587, 0.114]).mean(1)
    median = np.sort(rows)[len(rows) // 2]
    beds = [r for r in range(len(rows)) if rows[r] <= 0.7 * median and rows[r] <= rows[r - 1] and rows[r] <= rows[(r + 1) % len(rows)]]
    print(f"wall bed rows {beds}")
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
