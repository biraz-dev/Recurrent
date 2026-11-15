#!/usr/bin/env python3
"""The haunted halls' own surfaces, drawn texel by texel.

    python3 tools/make_haunted_stage.py [--preview DIR]

Every surface of the haunted halls is laid here at 128 texels a metre (a
cell), from a few small ramps of hand-picked colours: the stone's thirteen
(`STONE`: indigo-black joints, blue-violet shade, a cold silver-blue
limestone, a pale silver highlight), the vault's painted night blue, the
gold of its stars and of the damask's thread, and the damask's crimson.
Light falls from the upper left: every block has a lit arris along its top
and its left end, a shaded foot and right end, its own value, a face in two
or three flat planes with hard edges, and here and there a chipped corner,
a hairline crack, a vein, a stain run down from a joint. Nothing is
filtered, scaled or dithered: whatever is on a surface was put there, and
at the game's 320 x 240 a block is still a block. It writes, under
crates/zrpg/assets/stages/gothic-night-castle/:

    wall.png       128 x 128   coursed ashlar: four courses between the
                               crown and the skirting (their joints meet
                               the trims), long blocks broken joint
    ground.png     128 x 128   polished marble slabs, two to a metre each
                               way, set in narrow slate borders with a dark
                               square inlay where the borders cross; each
                               slab its own value, a few veins, a chip
    ceiling.png    128 x 128   one bay of a ribbed vault (`level.rs` lays
                               one to a cell): ribs along the cell's edges
                               and across its diagonals, a boss where they
                               meet, and between them webs painted night
                               blue and sown with gilt stars
    structure.png  128 x 128   a blind arcade of two pointed lancets with a
                               quatrefoil between their heads, on a sill;
                               under it the moulded band (`MEMBER_BAND`)
                               that the trims, ribs and pilasters show.
                               Its lancets and quatrefoil are the only
                               texels this dark, so a moon grate cut from
                               it glows through them alone
    detail.png     128 x 128   crimson damask in a gold border: a wall
                               hanging, and a rug where it lies in a floor
    arch.png       128 x 128   the stairs' arch: the wall, its doorway
                               ringed by jamb blocks and voussoirs
    window.png      64 x 128   a lancet of leaded glass (RGBA, its pointed
                               head cut out): pale moonlit quarries, a few
                               panes of deep blue, violet and crimson

The output is deterministic: a second run changes nothing. Requires NumPy
and Pillow. The table in crates/zrpg/src/stage_kits.rs is written by
tools/make_stage_kits.py, which knows this stage's files are made here and
reads its trims' band from `MEMBER_BAND`.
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
OUT = ROOT / "crates/zrpg/assets/stages/gothic-night-castle"
# Texels per metre (a cell is a metre).
PX = 128

# The stone, dark to light: joints in indigo-black, shade that turns
# blue-violet, a cold silver-blue limestone, highlights that pale toward
# silver.
STONE = [
    (14, 14, 28),
    (23, 24, 41),
    (34, 36, 55),
    (46, 49, 68),
    (58, 62, 81),
    (71, 76, 95),
    (85, 91, 109),
    (100, 107, 124),
    (116, 123, 139),
    (133, 140, 155),
    (152, 159, 172),
    (173, 179, 190),
    (198, 202, 210),
]
# The vault's paint: a night blue, darkest in the groins.
VAULT = [
    (12, 13, 27),
    (18, 21, 39),
    (26, 31, 54),
    (35, 42, 71),
    (46, 55, 89),
]
# Gilt: the vault's stars and boss, the damask's thread.
GOLD = [
    (66, 44, 20),
    (112, 78, 32),
    (160, 118, 48),
    (206, 164, 80),
    (236, 204, 128),
]
# The damask's crimson.
CRIMSON = [
    (26, 6, 12),
    (48, 9, 19),
    (74, 15, 27),
    (102, 22, 35),
    (132, 33, 44),
    (162, 50, 55),
]
# The same stone a shade warmer (a block with more iron in it) and a
# shade colder (one the damp has blued): no two neighbours quite alike.
STONE_WARM = [(min(255, r + 7), min(255, g + 4), max(0, b - 5)) for r, g, b in STONE]
STONE_COLD = [(max(0, r - 5), max(0, g - 1), min(255, b + 6)) for r, g, b in STONE]
RAMPS = [STONE, VAULT, GOLD, CRIMSON, STONE_WARM, STONE_COLD]
S, V, G, C, SW, SC = range(6)
TOP = {r: len(RAMPS[r]) - 1 for r in range(len(RAMPS))}
# A joint's tone, and the tone where two joints cross.
JOINT = 1
CROSS = 0
# The rows the trims hide on a wall (V down from its top): the crown's
# underside is 0.86 of the way up, the skirting's top 0.085.
CROWN_ROW = round(PX * (1 - 0.86))
SKIRT_ROW = round(PX * (1 - 0.085))
# The bottom V of the band of the structure that the trims and the members
# show (tools/make_stage_kits.py writes it into the kit's table): the
# texture's foot, where its mouldings run.
MEMBER_BAND = kits.OWN_BAND["gothic-night-castle"]
# Below this linear luminance a texel of the structure is a gap a moon
# grate glows through (`level.rs`, GAP_DARK and GAP_LIGHT): only the
# lancets and the quatrefoil are painted this dark.
GAP_TONE = 2


class Sheet:
    """A surface being drawn: a ramp and a tone in it for every texel,
    wrapping at its edges."""

    def __init__(self, w: int, h: int, ramp: int, tone: int, seed: int):
        self.w, self.h = w, h
        self.r = np.full((h, w), ramp, dtype=np.int64)
        self.t = np.full((h, w), tone, dtype=np.int64)
        self.rng = np.random.default_rng(seed)

    def put(self, x: int, y: int, tone: int, ramp: int = S) -> None:
        y, x = y % self.h, x % self.w
        self.r[y, x] = ramp
        self.t[y, x] = int(np.clip(tone, 0, TOP[ramp]))

    def get(self, x: int, y: int) -> int:
        return int(self.t[y % self.h, x % self.w])

    def ramp(self, x: int, y: int) -> int:
        return int(self.r[y % self.h, x % self.w])

    def shade(self, x: int, y: int, by: int) -> None:
        """Move a texel `by` tones along its own ramp."""
        self.put(x, y, self.get(x, y) + by, self.ramp(x, y))

    def pixels(self) -> np.ndarray:
        out = np.zeros((self.h, self.w, 3), dtype=np.uint8)
        for r, ramp in enumerate(RAMPS):
            pal = np.array(ramp, dtype=np.uint8)
            m = self.r == r
            out[m] = pal[np.clip(self.t[m], 0, len(ramp) - 1)]
        return out


def smooth(rng: np.random.Generator, w: int, h: int, cell: float) -> np.ndarray:
    """Smooth noise over a w x h patch, -1 to 1: random values on a grid
    `cell` texels apart, joined by smooth curves."""
    gw, gh = int(w / cell) + 2, int(h / cell) + 2
    grid = rng.random((gh, gw)) * 2 - 1
    ys, xs = np.mgrid[0:h, 0:w] / cell
    y0, x0 = ys.astype(int), xs.astype(int)
    fy, fx = ys - y0, xs - x0
    fy, fx = fy * fy * (3 - 2 * fy), fx * fx * (3 - 2 * fx)
    a = grid[y0, x0] * (1 - fx) + grid[y0, x0 + 1] * fx
    b = grid[y0 + 1, x0] * (1 - fx) + grid[y0 + 1, x0 + 1] * fx
    return a * (1 - fy) + b * fy


def settle(planes: np.ndarray) -> np.ndarray:
    """No speckle: a texel whose plane none of its four neighbours share
    takes the plane most of them are in."""
    out = planes.copy()
    h, w = planes.shape
    for y in range(h):
        for x in range(w):
            near = [planes[yy, xx] for yy, xx in ((y - 1, x), (y + 1, x), (y, x - 1), (y, x + 1)) if 0 <= yy < h and 0 <= xx < w]
            if planes[y, x] not in near:
                out[y, x] = max(sorted(set(near)), key=near.count)
    return out


def runs(rng: np.random.Generator, length: int, share: float, scale: float = 5.0) -> np.ndarray:
    """Which texels along an edge take something extra: whole runs of
    them, never one alone, about `share` of the edge."""
    on = smooth(rng, max(length, 2), 1, scale)[0, :length] > 1 - 2 * share
    return on & (np.roll(on, 1) | np.roll(on, -1))


def walk(rng: np.random.Generator, x: int, y: int, dx: int, dy: int, length: int, wander: float) -> list[tuple[int, int]]:
    """A thin line wandering from (x, y) mostly along (dx, dy): a crack or
    a vein, one texel wide, never doubling back."""
    pts = [(x, y)]
    for _ in range(length):
        if rng.random() < wander:
            # A step aside, square to the way it runs.
            side = 1 if rng.random() < 0.5 else -1
            x, y = x + side * dy, y + side * dx
        else:
            x, y = x + dx, y + dy
        pts.append((x, y))
    return pts


def block(s: Sheet, x0: int, y0: int, w: int, h: int, base: int, *, worn: bool = False, features: float = 1.0, ramp: int = S) -> None:
    """One dressed stone, its upper left corner at (x0, y0), w by h with
    its joint (the last row and column): a lit arris along its top and
    left end, a shaded foot and right end, its face in flat planes, and
    maybe a chipped corner, a crack, a vein, a stain, a pit or two.
    `worn`: a floor slab, worn pale toward its middle rather than lit from
    above. `ramp`: which of the stone's ramps its face is in (its joint is
    always the plain stone's)."""
    rng = s.rng
    fw, fh = w - 1, h - 1
    for x in range(w):
        s.put(x0 + x, y0 + fh, CROSS if x == fw else JOINT)
    for y in range(fh):
        s.put(x0 + fw, y0 + y, JOINT)
    # The face's planes: -1, 0 or +1 about the stone's own value, in a few
    # large shapes, lighter toward the upper left.
    n = smooth(rng, fw, fh, 10) * 0.75 + smooth(rng, fw, fh, 4) * 0.25
    v, u = np.mgrid[0:fh, 0:fw]
    u, v = u / max(fw - 1, 1), v / max(fh - 1, 1)
    if worn:
        rim = np.minimum(np.minimum(u, 1 - u) * fw, np.minimum(v, 1 - v) * fh) / (0.5 * min(fw, fh))
        lean = (rim - 0.45) * 0.9 + ((1 - u) * 0.3 + (1 - v) * 0.3 - 0.3)
        field = n * 0.75 + lean
    else:
        # A dressed block's face in bands: its upper part lighter, its
        # lower darker, the line between them ragged.
        lean = (1 - v) * 1.7 - 0.85 + (1 - u) * 0.3 - 0.15
        field = n * 0.55 + lean
    face = settle(settle(np.where(field > 0.4, 1, np.where(field < -0.4, -1, 0))))
    tone = base + face
    top2, foot2, left2 = runs(rng, fw, 0.55), runs(rng, fw, 0.4), runs(rng, fh, 0.35)
    for x in range(fw):
        tone[0, x] = base + 3
        if top2[x] and fh > 6:
            tone[1, x] = max(tone[1, x], base + 2)
        tone[fh - 1, x] = base - 2
        if foot2[x] and fh > 6:
            tone[fh - 2, x] = min(tone[fh - 2, x], base - 1)
    for y in range(1, fh):
        tone[y, 0] = base + 2 if y < fh - 1 else base
        if left2[y] and 1 < y < fh - 2 and fw > 6:
            tone[y, 1] = max(tone[y, 1], base + 1)
        if y < fh - 1:
            tone[y, fw - 1] = base - 1 if y < 2 else base - 2
    # The arris fades round the top right corner; the top left is the
    # brightest point of the stone.
    tone[0, fw - 1] = base + 1
    tone[0, 0] = base + 4
    for y in range(fh):
        for x in range(fw):
            s.put(x0 + x, y0 + y, int(tone[y, x]), ramp)
    # Grain: here and there a pair of texels a tone off the face, in from
    # its edges, so a face is stone and not a flat fill.
    for _ in range(int(fw * fh * 0.035 * max(features, 0.4))):
        x, y = int(rng.integers(3, max(4, fw - 4))), int(rng.integers(3, max(4, fh - 3)))
        by = 1 if rng.random() < 0.45 else -1
        for dx in (0, 1):
            s.shade(x0 + x + dx, y0 + y, by)
    if features <= 0:
        return
    # A chipped corner: the joint bites into it, and the break's upper
    # and left edges catch the light.
    if rng.random() < 0.4 * features:
        corner = int(rng.integers(0, 4))
        cw, ch = int(rng.integers(2, 5)), int(rng.integers(2, 4))
        for dy in range(ch):
            for dx in range(cw - dy):
                x = dx if corner in (0, 2) else fw - 1 - dx
                y = dy if corner in (0, 1) else fh - 1 - dy
                s.put(x0 + x, y0 + y, JOINT + 1)
        # The break's lit lip.
        for dx in range(cw + 1):
            x = dx if corner in (0, 2) else fw - 1 - dx
            y = ch if corner in (0, 1) else fh - 1 - ch
            if 0 <= x < fw and 0 <= y < fh and corner in (0, 1):
                s.put(x0 + x, y0 + y, base + 2, ramp)
    # A hairline crack from an edge, its upper lip lit.
    if rng.random() < 0.22 * features and fw > 14 and fh > 10:
        if rng.random() < 0.5:
            x, y, dx, dy = int(rng.integers(4, fw - 4)), 1, 0, 1
            length = int(rng.integers(fh // 3, fh - 3))
        else:
            x, y, dx, dy = 1, int(rng.integers(3, fh - 3)), 1, 0
            length = int(rng.integers(5, max(6, fw // 2)))
        for px, py in walk(rng, x, y, dx, dy, length, 0.35):
            if 0 < px < fw - 1 and 0 < py < fh - 1:
                s.put(x0 + px, y0 + py, base - 3, ramp)
                if 0 < px + dy < fw - 1 and 0 < py - dx < fh - 1 and rng.random() < 0.5:
                    s.put(x0 + px + dy, y0 + py - dx, base + 1, ramp)
    # A vein of the limestone, a tone off its face, slanting across it.
    if rng.random() < 0.3 * features and fw > 16 and fh > 10:
        x, y = int(rng.integers(3, fw // 2)), int(rng.integers(2, fh - 2))
        lit = rng.random() < 0.5
        for px, py in walk(rng, x, y, 1, 1 if rng.random() < 0.5 else -1, int(rng.integers(8, 20)), 0.55):
            if 1 < px < fw - 2 and 1 < py < fh - 2:
                s.shade(x0 + px, y0 + py, 1 if lit else -1)
    # A stain run down from the joint above: damp that has dried dark.
    if rng.random() < 0.25 * features and fh > 8:
        x = int(rng.integers(3, max(4, fw - 4)))
        length = int(rng.integers(fh // 3, fh - 2))
        for y in range(1, length):
            for dx in (0, 1):
                if x + dx < fw - 1 and (y < length - 2 or dx == 0):
                    s.shade(x0 + x + dx, y0 + y, -1)
    # Pits: a dark texel, its lower right rim lit.
    for _ in range(int(rng.integers(0, 3)) if features > 0.5 else 0):
        x, y = int(rng.integers(3, max(4, fw - 3))), int(rng.integers(3, max(4, fh - 3)))
        s.put(x0 + x, y0 + y, base - 2, ramp)
        s.put(x0 + x + 1, y0 + y + 1, base + 1, ramp)
    # Tool marks: short level strokes across the face, a shaded texel
    # over a lit one.
    for _ in range(int(rng.integers(1, 4)) if features > 0.5 and fw > 14 and fh > 12 else 0):
        x, y = int(rng.integers(3, fw - 9)), int(rng.integers(4, fh - 4))
        for i in range(int(rng.integers(3, 7))):
            if x + i < fw - 2:
                s.shade(x0 + x + i, y0 + y, -1)
                s.shade(x0 + x + i, y0 + y + 1, 1)


def lengths(rng: np.random.Generator, total: int, lo: int, hi: int) -> list[int]:
    """Block lengths that fill a course of `total` texels."""
    while True:
        out, acc = [], 0
        while acc < total:
            n = int(rng.integers(lo, hi + 1))
            out.append(n)
            acc += n
        out[-1] -= acc - total
        if lo - 4 <= out[-1] <= hi + 4:
            return out


def ashlar(s: Sheet, courses: list[tuple[int, int]], lo: int, hi: int, bases: tuple[int, ...]) -> None:
    """Lay courses of blocks, (top row, height) each, their upright joints
    broken from one course to the next."""
    rng = s.rng
    prev: list[int] = []
    for top, height in courses:
        for _ in range(200):
            ls = lengths(rng, s.w, lo, hi)
            shift = int(rng.integers(0, s.w))
            joints = [(shift + sum(ls[: i + 1])) % s.w for i in range(len(ls))]
            if all(min(abs(a - b), s.w - abs(a - b)) >= 9 for a in joints for b in prev):
                break
        prev = joints
        x = shift
        for n in ls:
            base = int(rng.choice(bases))
            ramp = int(rng.choice([S, S, S, S, SW, SW, SC, SC]))
            block(s, x, top, n, height, base, ramp=ramp)
            x += n


def wall() -> Sheet:
    """Coursed ashlar. Its four visible courses lie between the crown and
    the skirting, so their joints meet the trims; a fifth, behind them,
    shows only where the wall runs on into a recess."""
    s = Sheet(PX, PX, S, 7, seed=4101)
    rows = [CROWN_ROW, CROWN_ROW + 25, CROWN_ROW + 50, CROWN_ROW + 75, SKIRT_ROW]
    courses = [(rows[i], rows[i + 1] - rows[i]) for i in range(4)] + [(SKIRT_ROW, PX - SKIRT_ROW + CROWN_ROW)]
    ashlar(s, courses, 30, 58, (6, 6, 7, 7, 7, 8, 8))
    return s


def ground() -> Sheet:
    """Polished marble slabs, two to a metre each way, set in narrow slate
    borders, with a dark square inlay where the borders cross."""
    s = Sheet(PX, PX, S, 8, seed=4202)
    rng = s.rng
    half = PX // 2
    # A checker of two marbles, pale silver and a dark blue-grey, as a
    # great hall's floor is laid; each slab a shade of its own besides.
    pale = [(i + j) % 2 == 0 for j in range(2) for i in range(2)]
    for j in range(2):
        for i in range(2):
            base = 9 if pale[j * 2 + i] else 5
            block(s, i * half, j * half, half, half, base, worn=True, features=0.0)
    # The borders: three texels of slate, the middle one darkest, under
    # the joint `block` left (each slab's last row and column).
    for k in range(PX):
        for off in (half, 0):
            for d, tone in ((-3, 3), (-2, 2), (-1, 1)):
                s.put(k, off + d, tone)
                s.put(off + d, k, tone)
    # Veins across each slab: long and thin, a tone or two darker, one a
    # tone lighter, wandering diagonally; and a chip or a crack here and
    # there.
    for j in range(2):
        for i in range(2):
            x0, y0 = i * half, j * half
            base = s.get(x0 + 20, y0 + 20)
            for k in range(int(rng.integers(2, 4))):
                x, y = x0 + int(rng.integers(4, half - 20)), y0 + int(rng.integers(4, half - 20))
                dy = 1 if rng.random() < 0.6 else -1
                # Dark veins in the pale marble, pale ones in the dark.
                if pale[j * 2 + i]:
                    tone = -2 if k == 0 else (1 if k == 2 else -1)
                else:
                    tone = 2 if k == 0 else (-1 if k == 2 else 1)
                for px, py in walk(rng, x, y, 1, dy, int(rng.integers(14, 34)), 0.5):
                    if x0 + 2 < px < x0 + half - 5 and y0 + 2 < py < y0 + half - 5:
                        s.put(px, py, base + tone)
            if rng.random() < 0.5:
                x, y = x0 + int(rng.integers(8, half - 12)), y0 + half - 5
                for px, py in walk(rng, x, y, 0, -1, int(rng.integers(6, 14)), 0.35):
                    if y0 + 2 < py < y0 + half - 4:
                        s.put(px, py, base - 3)
                        s.put(px - 1, py, base + 1)
    # The inlays: a square of dark slate where four slabs meet, its upper
    # and left edges lit, ringed by the border's darkest tone.
    for cy in (half - 2, PX - 2):
        for cx in (half - 2, PX - 2):
            r = 4
            for dy in range(-r, r + 1):
                for dx in range(-r, r + 1):
                    edge = max(abs(dx), abs(dy))
                    if edge == r:
                        tone = 1
                    elif dy == -(r - 1) or dx == -(r - 1):
                        tone = 6
                    elif dy == r - 1 or dx == r - 1:
                        tone = 2
                    else:
                        tone = 4
                    s.put(cx + dx, cy + dy, tone)
            s.put(cx - 1, cy - 1, 7)
    return s


def ceiling() -> Sheet:
    """One bay of a ribbed vault: ribs along the cell's edges (half of
    each, the next cell's bay has the other half) and across its
    diagonals, a boss where they cross, and four webs of night-blue paint
    sown with gilt stars. Lit from below: a rib's middle is its lightest
    line, its sides fall away into the shadow of the webs."""
    s = Sheet(PX, PX, V, 2, seed=4303)
    rng = s.rng
    paint = smooth(rng, PX, PX, 18) * 0.7 + smooth(rng, PX, PX, 7) * 0.3
    # How far each texel is from the nearest rib (in texels, along a
    # row: a diagonal steps a texel a row, so its edges are clean
    # staircases), and which rib.
    ys, xs = np.mgrid[0:PX, 0:PX]
    cx = xs + 0.5 - PX / 2
    cy = ys + 0.5 - PX / 2
    # The wall ribs (along the cell's edges) are the heavier: five texels
    # each side of the edge; the diagonal ribs four, counted along a row.
    edge = np.minimum(PX / 2 - np.abs(cx), PX / 2 - np.abs(cy))
    diag = np.minimum(np.abs(cx - cy), np.abs(cx + cy)) + 0.5
    d = np.minimum(edge, diag * 1.25)
    for y in range(PX):
        for x in range(PX):
            k = d[y, x]
            if k < 1.0:
                s.put(x, y, 10)
            elif k < 2.0:
                s.put(x, y, 8)
            elif k < 3.0:
                s.put(x, y, 6)
            elif k < 4.0:
                s.put(x, y, 4)
            elif k < 5.0:
                s.put(x, y, 2)
            elif k < 7.0:
                # The groin beside a rib, in its shadow.
                s.put(x, y, 1, V)
            else:
                tone = 2 + (1 if paint[y, x] > 0.35 else 0) - (1 if paint[y, x] < -0.45 else 0)
                s.put(x, y, tone, V)
    # Joints across the ribs every so often: the stones they are built of.
    for k in range(0, PX, 16):
        for w in range(-4, 5):
            for x, y in ((k, w), (w, k)):
                if s.ramp(x, y) == S:
                    s.put(x, y, 4)
    for k in range(8, PX // 2 - 10, 14):
        for sx, sy in ((1, 1), (-1, 1), (1, -1), (-1, -1)):
            x, y = PX // 2 + sx * k, PX // 2 + sy * k
            for w in range(-3, 4):
                if s.ramp(x + w, y) == S:
                    s.put(x + w, y, 4)
    # The stars: on a jittered grid over the webs, clear of the ribs; most
    # a single gilt texel, some a cross of five, a few a glint of two.
    taken: list[tuple[int, int]] = []
    for gy in range(5, PX, 13):
        for gx in range(5, PX, 13):
            x = gx + int(rng.integers(-4, 5))
            y = gy + int(rng.integers(-4, 5))
            if d[y % PX, x % PX] < 10 or any(abs(x - a) + abs(y - b) < 9 for a, b in taken):
                continue
            if rng.random() < 0.25:
                continue
            taken.append((x, y))
            kind = rng.random()
            if kind < 0.22:
                s.put(x, y, 4, G)
                for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    s.put(x + dx, y + dy, 2, G)
            elif kind < 0.45:
                s.put(x, y, 3, G)
                s.put(x + 1, y, 2, G)
            else:
                s.put(x, y, 3 if rng.random() < 0.5 else 2, G)
    # The boss: a rosette of six petals round a gilt eye.
    c = PX // 2
    for y in range(c - 8, c + 9):
        for x in range(c - 8, c + 9):
            dx, dy = x + 0.5 - c, y + 0.5 - c
            r = math.hypot(dx, dy)
            if r > 7.6:
                continue
            a = math.atan2(dy, dx)
            petal = 0.5 + 0.5 * math.cos(6 * a)
            if r < 2.0:
                s.put(x, y, 4 if dx + dy < 0 else 3, G)
            elif r < 2.9:
                s.put(x, y, 1, G)
            elif r > 6.6:
                s.put(x, y, 3)
            elif petal > 0.35:
                s.put(x, y, 11 if dx + dy < 0 else 8)
            else:
                s.put(x, y, 4)
    return s


def pointed(x: float, y: float, xa: float, xb: float, spring: float, radius: float) -> bool:
    """Whether (x, y) is inside a pointed arch from xa to xb springing at
    row `spring`, its two arcs of `radius`."""
    if not xa <= x <= xb:
        return False
    if y >= spring:
        return True
    return math.hypot(x - (xa + radius), y - spring) <= radius and math.hypot(x - (xb - radius), y - spring) <= radius


def structure() -> Sheet:
    """A blind arcade: two pointed lancets on a sill, a roundel with a
    quatrefoil cut through it between their heads, a colonnette between
    them and a moulded edge either side; under it the moulded band the
    trims and members show. Only the lancets and the quatrefoil are as
    dark as `GAP_TONE`."""
    s = Sheet(PX, PX, S, 7, seed=4404)
    rng = s.rng
    # The panel's face: two planes in large shapes.
    n = smooth(rng, PX, PX, 14)
    for y in range(PX):
        for x in range(PX):
            s.put(x, y, 7 + (1 if n[y, x] > 0.5 else 0) - (1 if n[y, x] < -0.55 else 0))
    spring, radius, sill = 58, 40, 98
    lancets = [(12, 52), (76, 116)]
    hole = np.zeros((PX, PX), dtype=bool)
    label = np.zeros((PX, PX), dtype=bool)
    for xa, xb in lancets:
        for y in range(PX):
            for x in range(PX):
                px, py = x + 0.5, y + 0.5
                if py < sill and pointed(px, py, xa, xb, spring, radius):
                    hole[y, x] = True
                # The hood mould: a band following the head, a little out
                # from it, down to the springing.
                if py <= spring + 4 and pointed(px, py, xa - 5, xb + 5, spring, radius + 5) and not pointed(
                    px, py, xa - 3, xb + 3, spring, radius + 3
                ):
                    label[y, x] = True
    # The roundel between the heads, and the quatrefoil cut through it.
    qx, qy, ring = 64.0, 34.0, 11.5
    quatre = np.zeros((PX, PX), dtype=bool)
    rim = np.zeros((PX, PX), dtype=bool)
    for y in range(PX):
        for x in range(PX):
            px, py = x + 0.5 - qx, y + 0.5 - qy
            r = math.hypot(px, py)
            lobes = min(math.hypot(px - ox, py - oy) for ox, oy in ((4.5, 0), (-4.5, 0), (0, 4.5), (0, -4.5)))
            if lobes < 4.2:
                quatre[y, x] = True
            elif ring - 2.2 < r < ring:
                rim[y, x] = True
    gap = hole | quatre
    for y in range(PX):
        for x in range(PX):
            if gap[y, x]:
                # Inside: deep shadow, darkest under the head.
                s.put(x, y, 1 if (y < spring or quatre[y, x]) else GAP_TONE)
            elif rim[y, x]:
                s.put(x, y, 9 if (x + 0.5 - qx) + (y + 0.5 - qy) < 0 else 5)
            elif label[y, x]:
                s.put(x, y, 10)
    # The label's underside, in its own shadow.
    for y in range(1, PX):
        for x in range(PX):
            if label[y - 1, x] and not label[y, x] and not gap[y, x]:
                s.put(x, y, 4)
    # The chamfer round every opening: lit where it faces the upper left
    # (the opening's lower and right edges), shaded where it faces away;
    # two texels of it.
    for d, (lit, dark) in ((1, (11, 4)), (2, (9, 5))):
        snap = s.t.copy()
        for y in range(2, PX - 2):
            for x in range(2, PX - 2):
                if gap[y, x] or snap[y, x] in (4, 11) and d == 2:
                    continue
                if gap[y + d, x] or gap[y, x + d]:
                    s.put(x, y, dark)
                elif gap[y - d, x] or gap[y, x - d]:
                    s.put(x, y, lit)
    # The colonnette between the lancets and the moulded edges: round,
    # lit on the left.
    for y in range(CROWN_ROW, sill):
        if y >= spring:
            for x, tone in zip(range(60, 68), (3, 6, 9, 10, 9, 7, 5, 3)):
                s.put(x, y, tone)
        for x, tone in zip(range(0, 4), (10, 9, 7, 4)):
            s.put(x, y, tone)
        for x, tone in zip(range(124, 128), (8, 6, 5, 3)):
            s.put(x, y, tone)
    # Its capital where the arches spring, and its base on the sill.
    for x in range(57, 71):
        for y, tone in ((spring - 4, 11), (spring - 3, 9), (spring - 2, 8), (spring - 1, 3)):
            s.put(x, y, tone)
    for x in range(57, 71):
        for y, tone in ((sill - 4, 10), (sill - 3, 8), (sill - 2, 6), (sill - 1, 4)):
            s.put(x, y, tone)
    # A string course under the crown, the sill and the dado under it.
    for x in range(PX):
        for y, tone in ((CROWN_ROW, 3), (CROWN_ROW + 1, 10), (CROWN_ROW + 2, 9), (CROWN_ROW + 3, 5)):
            s.put(x, y, tone)
        for y, tone in ((sill, 11), (sill + 1, 10), (sill + 2, 8), (sill + 3, 6), (sill + 4, 3)):
            s.put(x, y, tone)
        for y in range(sill + 5, 106):
            s.put(x, y, 6 if y < 105 else 5)
    # Above the string course (behind the crown on a wall, seen only in a
    # moon grate): plain dressed stone.
    for y in range(0, CROWN_ROW):
        for x in range(PX):
            s.put(x, y, 7 if y < CROWN_ROW - 1 else 4)
    # The moulded band, from 106 down: fillet, groove, roll, fillet, face,
    # bead. Every column alike: the trims and members show it along their
    # length (and clamp it past the panel's edges).
    band = [10, 8, 3, 4, 11, 10, 8, 6, 3, 9, 8, 8, 7, 7, 7, 6, 6, 5, 10, 8, 5, 3]
    for i, tone in enumerate(band):
        for x in range(PX):
            s.put(x, 106 + i, tone)
    return s


def damask() -> Sheet:
    """Crimson damask in a gold border: the kit's own pomegranate damask,
    reduced to 128 texels (each the mean of four, in linear light) and
    painted again in the crimson and gold ramps, with no texel left on its
    own; then the border, a dark edge, two rows of gold, a crimson row and
    a gold thread."""
    src = kits.KIT / "themes/gothic-night-castle/materials/detail_diffuse_256.png"
    a = np.asarray(Image.open(src).convert("RGB"), dtype=np.float64)
    h, w = a.shape[:2]
    k = w // PX
    lin = kits.linear(a).reshape(h // k, k, w // k, k, 3).mean((1, 3))
    reduced = kits.to_srgb(lin)
    pal = np.array(CRIMSON + GOLD, dtype=np.float64) / 255.0
    lab = kits.oklab(reduced)
    pl = kits.oklab(pal)
    idx = ((lab[:, :, None, :] - pl[None, None]) ** 2).sum(-1).argmin(-1)
    for _ in range(3):
        idx = settle(idx)
    s = Sheet(PX, PX, C, 2, seed=4505)
    for y in range(PX):
        for x in range(PX):
            i = int(idx[y, x])
            if i < len(CRIMSON):
                s.put(x, y, i, C)
            else:
                s.put(x, y, i - len(CRIMSON), G)
    for i, (ramp, tone) in enumerate([(C, 0), (G, 1), (G, 3), (G, 2), (C, 1), (G, 2)]):
        for k in range(i, PX - i):
            for x, y in ((k, i), (k, PX - 1 - i), (i, k), (PX - 1 - i, k)):
                s.put(x, y, tone, ramp)
    return s


def arch(wall_sheet: Sheet) -> Sheet:
    """The stairs' arch: the wall, its doorway (as `level.rs` cuts it:
    half the width DOORWAY_HALF, springing at DOORWAY_SPRING from the top)
    ringed by voussoirs and set on jamb blocks."""
    s = Sheet(PX, PX, S, 7, seed=4606)
    s.r[:] = wall_sheet.r
    s.t[:] = wall_sheet.t
    half, spring = 20 / 64 * PX, 30 / 64 * PX
    ring = 13
    c = PX / 2
    for y in range(PX):
        for x in range(PX):
            px, py = x + 0.5, y + 0.5
            d = math.hypot(px - c, py - spring)
            ax = abs(px - c)
            opening = ax < half and (py > spring or d < half)
            if opening:
                s.put(x, y, 0)
                continue
            in_ring = (py <= spring and d < half + ring) or (py > spring and ax < half + ring)
            if not in_ring:
                continue
            if py <= spring:
                # Voussoirs: radial joints every so many degrees.
                a = math.degrees(math.atan2(spring - py, px - c))
                k = (a + 90) / 15.0
                joint = abs(k - round(k)) < 0.06 * (half + ring) / max(d, 1.0) * 1.6
                across = (d - half) / ring
            else:
                # Jamb blocks: courses as tall as the ring is wide.
                k = (py - spring) / 15.0
                joint = abs(k - round(k)) < 0.04
                across = (ax - half) / ring
            if joint:
                s.put(x, y, JOINT)
            elif across < 0.12:
                # The arris round the opening: lit on the left, dark on the right.
                s.put(x, y, 11 if px < c else 4)
            elif across > 0.9:
                s.put(x, y, 2)
            else:
                s.put(x, y, 9 if across < 0.45 else 8)
    return s


def window() -> np.ndarray:
    """A lancet of leaded glass, 64 x 128, RGBA: a pointed head over two
    lights parted by a mullion, a roundel in the head, diamond quarries of
    pale moonlit glass (brightest high up), and round the edge a border of
    small coloured panes, deep blue and crimson. Outside its head it is
    clear (alpha 0)."""
    w, h = 64, 128
    out = np.zeros((h, w, 4), dtype=np.uint8)
    lead = (12, 14, 30)
    spring, radius = 50, 52
    pale = [(126, 156, 204), (152, 180, 222), (182, 204, 236), (214, 228, 248)]
    blue, crimson, gold = (34, 56, 146), (150, 28, 46), (198, 150, 64)

    def inside(x: float, y: float, inset: float) -> bool:
        return y < h - inset and pointed(x, y, inset, w - inset, spring, radius - inset)

    for y in range(h):
        for x in range(w):
            px, py = x + 0.5, y + 0.5
            if not inside(px, py, 0):
                continue
            out[y, x] = (*lead, 255)
            if not inside(px, py, 2):
                continue
            # The border of coloured panes, between two leads.
            if not inside(px, py, 6):
                if inside(px, py, 5):
                    continue
                # Panes six texels long, by height up the sides.
                k = int(py // 7)
                if py % 7 < 1:
                    continue
                out[y, x] = (*(crimson if k % 3 == 1 else blue), 255)
                continue
            # The mullion, up to the roundel.
            if 30 <= x <= 33 and py > 40:
                continue
            # The roundel in the head: a ring of lead round a blue eye with
            # a gold heart.
            r = math.hypot(px - 32, py - 30)
            if r < 11:
                if r > 9.4:
                    continue
                if r < 2.6:
                    out[y, x] = (*gold, 255)
                elif r < 3.6:
                    continue
                else:
                    out[y, x] = (*blue, 255)
                continue
            # Diamond quarries: leads on the two diagonals, ten texels
            # apart, each an unbroken staircase.
            if (x + y) % 10 == 0 or (x - y) % 10 == 0:
                continue
            k = 1.0 - py / h
            cell = ((x + y) // 10 + (x - y) // 10) % 2
            tone = min(3, int(k * 3.4 + 0.5 * cell))
            out[y, x] = (*pale[tone], 255)
    return out


def save(a: np.ndarray, path: Path) -> None:
    mode = "RGBA" if a.shape[2] == 4 else "RGB"
    kits.save_png(Image.fromarray(a, mode), path)


def preview(sheets: dict[str, np.ndarray], out: Path) -> None:
    """Each surface tiled 2 x 2 at three times its size, with its name, and
    the window on a dark wall."""
    out.mkdir(parents=True, exist_ok=True)
    for name, a in sheets.items():
        im = Image.fromarray(a[..., :3] if a.shape[2] == 4 else a)
        tiled = Image.new("RGB", (im.width * 2, im.height * 2))
        for j in range(2):
            for i in range(2):
                tiled.paste(im, (i * im.width, j * im.height))
        tiled.resize((tiled.width * 3, tiled.height * 3), Image.NEAREST).save(out / f"{name}.png")


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--preview", type=Path, help="also write tiled previews here")
    p.add_argument("--out", type=Path, default=OUT, help="where to write the textures (default: the stage's assets)")
    args = p.parse_args()
    w = wall()
    sheets = {
        "wall": w.pixels(),
        "ground": ground().pixels(),
        "ceiling": ceiling().pixels(),
        "structure": structure().pixels(),
        "detail": damask().pixels(),
        "arch": arch(w).pixels(),
        "window": window(),
    }
    for name, a in sheets.items():
        save(a, args.out / f"{name}.png")
        print(f"{name:10s} {a.shape[1]}x{a.shape[0]}  {len(np.unique(a.reshape(-1, a.shape[2]), axis=0))} colours")
    if args.preview:
        preview(sheets, args.preview)


if __name__ == "__main__":
    main()
