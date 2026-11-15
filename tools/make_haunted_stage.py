#!/usr/bin/env python3
"""The haunted halls' own surfaces, drawn texel by texel.

    python3 tools/make_haunted_stage.py [--preview DIR]

Every surface of the haunted halls is laid here at 128 texels a metre (a
cell), stone by stone, from a few small ramps of hand-picked colours: the
stone's fourteen (`STONE`: indigo-black joints, blue-violet shade, a cold
silver-blue limestone, highlights that pale to silver), the same a shade
warmer and a shade colder, iron, the gold of the damask's thread and the
damask's crimson. Light falls from the upper left: every stone has a lit
arris along its top and its left end and a shaded foot and right end, its
own value, and a face mottled in clusters of two or three tones (lighter
toward the lit corner, darker toward the shaded one), never a smooth
blend; and here and there a chipped corner, a hairline crack, a pit, a
vein, damp run down from a joint and dried to a line of salt, a crust of
nitre low on the wall, a stone sunk or replaced. Over every stone's face
lies its grain (tools/stone_grain.py): speckle, pits, flecks and mottle a
texel or two across, in half steps of its ramp and its warmer and colder
twins, each block's its own and balanced so the block keeps its value;
its arrises take only a sparse grain and its joints none, so the stones
stay as crisp and as countable as before, only no longer flat fills.
Nothing is filtered, scaled or dithered: whatever is on a surface was put
there, and at the game's 320 x 240 a stone is still a stone.
It writes, under crates/zrpg/assets/stages/gothic-night-castle/:

    wall.png       128 x 128   coursed ashlar, seven courses between the
                               crown and the skirting (their joints meet
                               the trims), stones of every length, joints
                               broken; above the crown, hidden on a wall,
                               the course the ribs, pilasters and posts
                               show (`depth.rs`, `Surface::Coursed`): its
                               upright joints cross a member as the beds
                               of its drums and voussoirs
    wall2.png      128 x 128   the same courses laid again with other
                               stones, so a hall's walls do not repeat cell
                               after cell (`level.rs` lays it where the
                               dressing rolls it)
    ground.png     128 x 128   polished slabs, four to a cell each way, in
                               a loose checker of pale and dark marble:
                               each its own value, worn pale in its middle
                               and dark at its edges, its upper edge lit,
                               some veined, cracked or chipped, the joints
                               between them dark
    ceiling.png    128 x 128   the vault between its built ribs: great
                               slabs of stone, darker than the walls
    structure.png  128 x 128   a blind arcade of two pointed lancets with a
                               quatrefoil between their heads, on a sill,
                               set in coursed stone; under it the moulded
                               band (`MEMBER_BAND`) that the trims show.
                               Its lancets and quatrefoil are the only
                               texels this dark, so a moon grate cut from
                               it glows through them alone
    detail.png     128 x 128   a crimson damask hanging on the wall: hung
                               from an iron rod, falling in folds (each
                               fold's crest lit, its trough in shadow), a
                               gold border and a fringe, the ashlar showing
                               round it
    rug.png        128 x 128   the same damask lying flat as a rug: no
                               folds, its fringed ends, its edge in its own
                               shadow (`level.rs` lays it in a floor)
    arch.png       128 x 128   the stairs' arch: the wall, its doorway
                               ringed by jamb blocks and voussoirs
    window.png      64 x 128   a lancet of leaded glass (RGBA, its pointed
                               head cut out): pale moonlit quarries, a few
                               panes of deep blue, violet and crimson
    grate.png       64 x 64    a moon grate's tracery: a quatrefoil in a
                               ring in a moulded frame, an iron grille
                               across it; only its openings are dark
                               enough to glow
    candelabrum.png 56 x 40    a wrought-iron wall candelabrum (RGBA):
                               three ivory candles on its arms, from the
                               front (40 texels) and in profile (16)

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
import stone_grain as grain  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/zrpg/assets/stages/gothic-night-castle"
# Texels per metre (a cell is a metre).
PX = 128

# The stone, dark to light: joints in indigo-black, shade that turns
# blue-violet, a cold silver-blue limestone, highlights that pale toward
# silver.
STONE = [
    (9, 8, 20),
    (17, 16, 33),
    (27, 27, 46),
    (38, 39, 60),
    (50, 52, 73),
    (63, 66, 87),
    (77, 81, 101),
    (92, 97, 116),
    (108, 114, 131),
    (125, 131, 147),
    (143, 149, 163),
    (163, 168, 181),
    (185, 189, 200),
    (210, 213, 221),
]
# Iron: the hanging's rod and rings.
IRON = [
    (10, 10, 14),
    (24, 24, 30),
    (44, 44, 52),
    (72, 72, 82),
    (110, 110, 122),
]
# Gilt: the damask's thread, its border and fringe.
GOLD = [
    (52, 33, 16),
    (92, 62, 26),
    (138, 98, 40),
    (186, 142, 66),
    (224, 190, 112),
    (246, 226, 168),
]
# The damask's crimson.
CRIMSON = [
    (20, 4, 10),
    (40, 7, 16),
    (64, 12, 24),
    (92, 19, 32),
    (122, 29, 41),
    (154, 44, 52),
    (186, 66, 66),
]
# The same stone a shade warmer (a stone with more iron in it) and a
# shade colder (one the damp has blued): no two neighbours quite alike.
STONE_WARM = [(min(255, r + 6), min(255, g + 4), max(0, b - 3)) for r, g, b in STONE]
STONE_COLD = [(max(0, r - 6), max(0, g - 1), min(255, b + 7)) for r, g, b in STONE]
# Moss and lichen where the damp rises at a wall's foot: grey-olive,
# muted, a few tones only (red cloth stays the one saturated colour).
MOSS = [
    (14, 18, 16),
    (24, 30, 24),
    (36, 44, 32),
    (50, 60, 42),
    (66, 76, 54),
    (84, 94, 68),
]
# Candle wax, dark to light (the candelabrum's candles, the stubs in the
# arcade's niches).
WAX = [(118, 104, 92), (160, 148, 128), (200, 190, 168), (228, 220, 200), (248, 242, 226)]
RAMPS = [STONE, IRON, GOLD, CRIMSON, STONE_WARM, STONE_COLD, MOSS, WAX]
S, I, G, C, SW, SC, MO, WX = range(8)
TOP = {r: len(RAMPS[r]) - 1 for r in range(len(RAMPS))}
# Each ramp in half steps (`stone_grain.fine_ramp`): the grain moves a
# texel half a tone at a time.
FINE = [grain.fine_ramp(r) for r in RAMPS]
# The ramps the grain lies on (stone, and the moss on it), and the stone's
# three twins from colder to warmer, which its grain's hue moves along.
GRAINED = (S, SW, SC, MO)
TWINS = (SC, S, SW)
# A joint's tone, and the tone where two joints cross.
JOINT = 1
CROSS = 0
# The rows the trims hide on a wall (V down from its top): the crown's
# underside is 0.86 of the way up, the skirting's top 0.085.
CROWN_ROW = round(PX * (1 - 0.86))
SKIRT_ROW = round(PX * (1 - 0.085))
# The courses between them: five, each 20 texels with its bed joint (19
# for the lowest): blocks large enough to count at 320 x 240.
COURSES = [18, 38, 58, 78, 98, SKIRT_ROW]
# The course the members show (`depth.rs`, `Surface::Coursed`: V is how far
# across a member's face, from 0): rows 0 to 17, behind the crown on a
# wall, its lit arris at V 0 and its bed joint at the member's far edge.
MEMBER_ROWS = CROWN_ROW
# The bottom V of the band of the structure that the trims show
# (tools/make_stage_kits.py writes it into the kit's table): the
# texture's foot, where its mouldings run.
MEMBER_BAND = kits.OWN_BAND["gothic-night-castle"]
# The stubs of candle on the sills of the arcade's niches: each its middle
# column and its top row (its wick just over it). `depth.rs` stands a
# flame on each (`NICHE_WICKS`, the same places in metres).
NICHE_CANDLES = [(32, 89), (96, 92)]
# Below this linear luminance a texel of the structure is a gap a moon
# grate glows through (`level.rs`, GAP_DARK and GAP_LIGHT): only the
# lancets and the quatrefoil are painted this dark.
GAP_TONE = 2


class Sheet:
    """A surface being drawn: a ramp and a tone in it for every texel,
    wrapping at its edges, and the grain over it (`stone_grain`): how
    many half steps each texel of stone is lighter or darker than its tone
    (`gv`), and whether it is a texel of the stone's colder or warmer twin
    (`gh`). The grain draws on a generator of its own, so the stones, their
    joints and their marks lie where they did without it. A grained texel
    never falls below `floor` half steps (or its own tone, if that is
    lower): where a texel this dark would read as a gap (the arcade's and
    the grate's, `GAP_TONE`), the grain keeps above it."""

    def __init__(self, w: int, h: int, ramp: int, tone: int, seed: int):
        self.w, self.h = w, h
        self.r = np.full((h, w), ramp, dtype=np.int64)
        self.t = np.full((h, w), tone, dtype=np.int64)
        self.gv = np.zeros((h, w), dtype=np.int64)
        self.gh = np.zeros((h, w), dtype=np.int64)
        self.floor = 2 * (JOINT + 1)
        self.rng = np.random.default_rng(seed)
        self.grng = np.random.default_rng([seed, 1])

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

    def grain(self, x0: int, y0: int, value: np.ndarray, hue: np.ndarray) -> None:
        """Lay grain (`stone_grain`) over the texels from (x0, y0)."""
        h, w = value.shape
        ys = (y0 + np.arange(h)) % self.h
        xs = (x0 + np.arange(w)) % self.w
        self.gv[np.ix_(ys, xs)] = value
        self.gh[np.ix_(ys, xs)] = hue

    def pixels(self) -> np.ndarray:
        """Each texel's colour: its tone in its ramp, moved by its grain
        where it is stone (or moss) lighter than a joint."""
        on = np.isin(self.r, GRAINED) & (self.t > JOINT + 1)
        ramp = self.r.copy()
        twin = np.isin(self.r, TWINS) & on
        at = np.select([self.r == SC, self.r == S], [0, 1], 2)
        ramp[twin] = np.array(TWINS)[np.clip(at + self.gh, 0, 2)][twin]
        fine = 2 * self.t
        moved = np.maximum(fine + self.gv, np.minimum(fine, self.floor))
        fine = np.where(on, moved, fine)
        out = np.zeros((self.h, self.w, 3), dtype=np.uint8)
        for r, pal in enumerate(FINE):
            m = ramp == r
            out[m] = pal[np.clip(fine[m], 0, len(pal) - 1)]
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
    """No speckle: a texel whose value none of its four neighbours share
    takes the value most of them have."""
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


def blots(rng: np.random.Generator, w: int, h: int, count: int, radius: tuple[float, float], lean: tuple[float, float]) -> np.ndarray:
    """`count` blots of a few texels each over a w x h face, as a painter
    dabs a second tone into a first: rough ellipses, leaning toward
    `lean` (a corner, in 0..1 of the face). Returns a mask."""
    mask = np.zeros((h, w), dtype=bool)
    ys, xs = np.mgrid[0:h, 0:w]
    for _ in range(count):
        # Toward the lean, by a random share of the way.
        k = rng.random() ** 1.5
        cx = (rng.random() * (1 - k) + lean[0] * k) * (w - 1)
        cy = (rng.random() * (1 - k) + lean[1] * k) * (h - 1)
        rx = radius[0] + rng.random() * (radius[1] - radius[0])
        ry = rx * (0.55 + rng.random() * 0.5)
        wobble = smooth(rng, w, h, 2.5) * 0.35
        d = ((xs - cx) / rx) ** 2 + ((ys - cy) / ry) ** 2
        mask |= d + wobble < 1.0
    return mask


def stone(
    s: Sheet,
    x0: int,
    y0: int,
    w: int,
    h: int,
    base: int,
    *,
    ramp: int = S,
    features: float = 1.0,
    worn: bool = False,
    lit: tuple[int, int, int, int] = (3, 2, -1, -2),
    pillow: bool = False,
    cracks: float = 0.28,
    coarse: int = 1,
) -> None:
    """One dressed stone, its upper left corner at (x0, y0), w by h with
    its joint (the last row and column): a lit arris along its top and its
    left end and a shaded foot and right end (`lit`: top, left, right,
    foot, in tones about its own), a face mottled in clusters toward the
    lit corner and away from it, and maybe a chipped corner, a crack, a
    vein, a stain, a pit or two. `worn`: a floor slab, worn pale toward its
    middle and dark at its edges rather than lit from above. `ramp`: which
    of the stone's ramps its face is in (its joint is always the plain
    stone's). `pillow`: its face is lit as a block is, a tone paler in a
    ragged band toward its lit corner and a tone darker toward the other,
    with a fine grain of pits and flecks, rather than mottled in dabs.
    `cracks`: how often it holds a crack. `coarse`: its grain's texels a
    grain (2 on a vault, seen aslant)."""
    rng = s.rng
    fw, fh = w - 1, h - 1
    for x in range(w):
        s.put(x0 + x, y0 + fh, CROSS if x == fw else JOINT)
    for y in range(fh):
        s.put(x0 + fw, y0 + y, JOINT)
    tone = np.full((fh, fw), base, dtype=np.int64)
    area = fw * fh
    if worn:
        # A slab: worn pale in a ragged middle, darker toward its edges.
        v, u = np.mgrid[0:fh, 0:fw]
        rim = np.minimum(np.minimum(u, fw - 1 - u), np.minimum(v, fh - 1 - v)).astype(float)
        ragged = smooth(rng, fw, fh, 4.0) * 1.6
        tone += np.where(rim + ragged > fw * 0.28, 1, 0)
        tone -= np.where(rim + ragged * 0.6 < 1.6, 1, 0)
    if pillow:
        v, u = np.mgrid[0:fh, 0:fw]
        diag = (u / max(fw - 1, 1) * 0.6 + v / max(fh - 1, 1) * 0.4)
        rag = smooth(rng, fw, fh, 4.0) * 0.12
        tone += ((diag + rag) < 0.28).astype(np.int64)
        tone -= ((diag + rag) > 0.74).astype(np.int64)
        fine = smooth(rng, fw, fh, 1.6)
        tone += (fine > 0.8).astype(np.int64)
        tone -= (fine < -0.82).astype(np.int64)
    else:
        # Clusters of a lighter tone toward the upper left and of a darker
        # one toward the lower right, a few texels each.
        light = blots(rng, fw, fh, max(1, int(area / 90 * features)), (1.6, 3.4), (0.15, 0.15))
        dark = blots(rng, fw, fh, max(1, int(area / 110 * features)), (1.4, 3.0), (0.85, 0.9))
        tone += light.astype(np.int64) - (dark & ~light).astype(np.int64)
    if not worn and not pillow and fh > 8:
        # A dressed face is a shade darker toward its foot.
        tone[fh * 2 // 3 :, :] -= (smooth(rng, fw, fh - fh * 2 // 3, 5.0) > -0.1).astype(np.int64)
    tone = settle(settle(tone))
    t_top, t_left, t_right, t_foot = lit
    top2, foot2, left2 = runs(rng, fw, 0.6), runs(rng, fw, 0.45), runs(rng, fh, 0.4)
    eroded = runs(rng, fw, 0.18 * features, 3.0)
    for x in range(fw):
        tone[0, x] = base + (t_top - 2 if eroded[x] else t_top)
        if top2[x] and fh > 5:
            tone[1, x] = max(tone[1, x], base + t_top - 2)
        tone[fh - 1, x] = base + t_foot
        if foot2[x] and fh > 5:
            tone[fh - 2, x] = min(tone[fh - 2, x], base + t_foot + 1)
    for y in range(1, fh):
        tone[y, 0] = base + t_left if y < fh - 1 else base
        if left2[y] and 1 < y < fh - 2 and fw > 6:
            tone[y, 1] = max(tone[y, 1], base + t_left - 1)
        if y < fh - 1:
            tone[y, fw - 1] = base + t_right
    # The arris fades round the top right corner; the top left is the
    # brightest point of the stone.
    tone[0, fw - 1] = base + 1
    tone[0, 0] = base + t_top + 1
    for y in range(fh):
        for x in range(fw):
            s.put(x0 + x, y0 + y, int(tone[y, x]), ramp)
    # Its grain: speckle, pits and mottle over its face, sparse on its
    # arrises and foot (`stone_grain`).
    s.grain(x0, y0, *grain.face(s.grng, fh, fw, scale=coarse))
    if features <= 0:
        return
    # A chipped corner: the joint bites into it, and the break's upper
    # and left edges catch the light.
    if rng.random() < 0.45 * features and fw > 6 and fh > 5:
        corner = int(rng.integers(0, 4))
        cw, ch = int(rng.integers(2, 5)), int(rng.integers(2, 4))
        for dy in range(ch):
            for dx in range(cw - dy):
                x = dx if corner in (0, 2) else fw - 1 - dx
                y = dy if corner in (0, 1) else fh - 1 - dy
                s.put(x0 + x, y0 + y, JOINT + 1)
        for dx in range(cw + 1):
            x = dx if corner in (0, 2) else fw - 1 - dx
            y = ch if corner in (0, 1) else fh - 1 - ch
            if 0 <= x < fw and 0 <= y < fh and corner in (0, 1):
                s.put(x0 + x, y0 + y, base + 2, ramp)
    # A hairline crack from an edge, its upper lip lit.
    if rng.random() < cracks * features and fw > 12 and fh > 9:
        if rng.random() < 0.55:
            x, y, dx, dy = int(rng.integers(3, fw - 3)), 1, 0, 1
            length = int(rng.integers(fh // 2, fh - 2))
        else:
            x, y, dx, dy = 1, int(rng.integers(3, fh - 3)), 1, 0
            length = int(rng.integers(5, max(6, fw // 2)))
        for px, py in walk(rng, x, y, dx, dy, length, 0.4):
            if 0 < px < fw - 1 and 0 < py < fh - 1:
                s.put(x0 + px, y0 + py, base - 3, ramp)
                if 0 < px + dy < fw - 1 and 0 < py - dx < fh - 1 and rng.random() < 0.6:
                    s.put(x0 + px + dy, y0 + py - dx, base + 1, ramp)
    # Pits: a dark texel, its lower right rim lit.
    for _ in range(int(rng.integers(0, 3)) if features > 0.5 and fw > 6 and fh > 6 else 0):
        x, y = int(rng.integers(2, fw - 3)), int(rng.integers(2, fh - 3))
        s.put(x0 + x, y0 + y, base - 2, ramp)
        s.put(x0 + x + 1, y0 + y + 1, base + 1, ramp)


def lengths(rng: np.random.Generator, total: int, lo: int, hi: int) -> list[int]:
    """Stone lengths that fill a course of `total` texels."""
    while True:
        out, acc = [], 0
        while acc < total:
            n = int(rng.integers(lo, hi + 1))
            out.append(n)
            acc += n
        out[-1] -= acc - total
        if lo - 4 <= out[-1] <= hi + 4:
            return out


def course_joints(rng: np.random.Generator, total: int, lo: int, hi: int, prev: list[int], gap: int) -> tuple[int, list[int]]:
    """Where a course starts and its stones' lengths, its upright joints
    at least `gap` from the last course's."""
    for _ in range(400):
        ls = lengths(rng, total, lo, hi)
        shift = int(rng.integers(0, total))
        joints = [(shift + sum(ls[: i + 1])) % total for i in range(len(ls))]
        if all(min(abs(a - b), total - abs(a - b)) >= gap for a in joints for b in prev):
            return shift, ls
    return shift, ls


def ashlar(
    s: Sheet,
    rows: list[int],
    lo: int,
    hi: int,
    bases: tuple[int, ...],
    *,
    nitre_from: int = PX,
    prev: list[int] | None = None,
    pillow: bool = False,
    cracks: float = 0.28,
    coarse: int = 1,
) -> list[int]:
    """Lay courses of stones between `rows` (each course from one row to
    the next), their upright joints broken from one course to the next.
    Courses from `nitre_from` down may hold a crust of nitre. Returns the
    last course's joints."""
    rng = s.rng
    prev = prev or []
    for top, bottom in zip(rows[:-1], rows[1:]):
        height = bottom - top
        shift, ls = course_joints(rng, s.w, lo, hi, prev, 7)
        prev = [(shift + sum(ls[: i + 1])) % s.w for i in range(len(ls))]
        x = shift
        for n in ls:
            base = int(rng.choice(bases))
            ramp = int(rng.choice([S, S, S, S, S, SW, SC, SC, SC]))
            stone(s, x, top, n, height, base, ramp=ramp, pillow=pillow, cracks=cracks, coarse=coarse)
            if top >= nitre_from and rng.random() < 0.45:
                nitre(s, x, top, n, height)
            x += n
    return prev


def nitre(s: Sheet, x0: int, y0: int, w: int, h: int) -> None:
    """A crust of nitre on a stone low on a wall, where damp rose and
    dried: a pale, cold, ragged patch along its foot."""
    rng = s.rng
    fw, fh = w - 1, h - 1
    edge = smooth(rng, fw, 1, 3.0)[0]
    for x in range(1, fw - 1):
        up = int(fh * (0.35 + 0.3 * edge[x]))
        for y in range(fh - 1 - up, fh - 1):
            if rng.random() < 0.85:
                t = s.get(x0 + x, y0 + y)
                s.put(x0 + x, y0 + y, t + (2 if y > fh - 1 - up + 1 else 1), SC)


def streak(s: Sheet, x: int, top: int, length: int) -> None:
    """Damp run down from a joint and dried: a dark streak two texels
    wide, narrowing, and a line of pale salt where it stopped."""
    for y in range(1, length):
        for dx in (0, 1):
            if y < length - 3 or dx == 0:
                if s.get(x + dx, top + y) > JOINT + 1:
                    s.shade(x + dx, top + y, -1)
    for dx in (-1, 0, 1):
        if s.get(x + dx, top + length) > JOINT + 1:
            s.put(x + dx, top + length, s.get(x + dx, top + length) + 2, SC)


def wall(seed: int = 4101, damp: float = 0.5) -> Sheet:
    """Coursed ashlar: five courses of large blocks between the crown and
    the skirting, so their joints meet the trims, each block lit as a
    block is (`stone`, `pillow`) and of its own value, a few a good deal
    darker or paler than their neighbours; above them, behind the crown,
    the course the members show; under them, behind the skirting, a
    plinth. Age rises from the floor: the lowest course is damp (darker,
    bluer, a ragged tide line over it, salt dried along it) and moss
    holds in its joints and on its ledges, `damp` of the way along it;
    damp has run down from a few joints higher up; the upper courses are
    clean."""
    s = Sheet(PX, PX, S, 7, seed=seed)
    rng = s.rng
    # The members' course first: its stones are a member's drums and
    # voussoirs, 0.15 to 0.3 of a metre.
    joints = ashlar(s, [0, MEMBER_ROWS], 19, 36, (6, 7, 7, 8), pillow=True, cracks=0.0)
    joints = ashlar(
        s,
        COURSES,
        26,
        58,
        (4, 5, 6, 6, 7, 7, 7, 8, 8, 9, 10),
        nitre_from=PX,
        prev=joints,
        pillow=True,
        cracks=0.07,
    )
    ashlar(s, [SKIRT_ROW, PX], 30, 60, (5, 6), prev=joints)
    # The tide line of the damp: a ragged band over the lowest course,
    # everything under it a tone darker and colder.
    low = COURSES[-2]
    tide = smooth(rng, PX, 1, 9.0)[0]
    for x in range(PX):
        top = low - 4 + int(round(tide[x] * 5))
        for y in range(top, SKIRT_ROW):
            t = s.get(x, y)
            if t > JOINT + 1:
                s.put(x, y, t - 1, SC)
        # The line itself a tone darker still, now and then.
        if s.get(x, top) > JOINT + 1 and rng.random() < 0.7:
            s.put(x, top, s.get(x, top) - 1, SC)
    # Moss: clumps where joints cross along the lowest course's bed and at
    # the skirting, `damp` of them taken: dark in the joints, spilling a
    # few texels onto the stone round them, thinning out at their edges.
    seats = [x for x in range(PX) if s.get(x, low - 1) <= JOINT and s.get(x, low - 2) <= JOINT]
    seats += [x + PX for x in range(PX) if s.get(x, SKIRT_ROW - 2) <= JOINT and s.get(x, SKIRT_ROW - 3) <= JOINT]
    rng.shuffle(seats)
    for seat in seats[: int(len(seats) * damp)]:
        cx, cy = seat % PX, (low - 1 if seat < PX else SKIRT_ROW - 3)
        rx, ry = 2.5 + rng.random() * 4.0, 1.8 + rng.random() * 2.2
        for dy in range(-4, 6):
            for dx in range(-7, 8):
                d = (dx / rx) ** 2 + ((dy - 0.8) / ry) ** 2
                if d > 1.0 or (d > 0.55 and rng.random() < 0.5):
                    continue
                x, y = cx + dx, cy + dy
                if y >= SKIRT_ROW:
                    continue
                joint = s.get(x, y) <= JOINT and s.ramp(x, y) in (S, SC, SW)
                s.put(x, y, 1 if joint else (4 if d < 0.25 else int(rng.integers(2, 4))), MO)
    # Damp run down from a few bed joints higher up.
    for _ in range(4):
        top = int(rng.choice(COURSES[1:-2])) - 1
        x = int(rng.integers(0, PX))
        streak(s, x, top, int(rng.integers(12, 30)))
    return s


# The floor: two cells each way (`depth.rs` lays it by its place, not
# cell by cell), in units a quarter of a metre.
GROUND = 2 * PX
UNIT = PX // 4
# The slabs: sizes in units, and how often each is laid.
SLABS = [((2, 2), 6), ((2, 1), 3), ((1, 2), 3), ((3, 2), 3), ((2, 3), 3), ((3, 3), 1), ((1, 1), 0.4), ((3, 1), 1), ((1, 3), 1)]


def flag(s: Sheet, x0: int, y0: int, w: int, h: int, base: int, ramp: int) -> None:
    """A flagstone, its upper left corner at (x0, y0), w by h with its
    joint (its last two rows and columns): a bevelled edge, lit along its
    top and its left, dark along its foot and its right, its arris broken
    here and there; its face lit as a block is (paler toward its lit
    corner, darker toward the other, in ragged bands), with a grain of pits
    and flecks; now and then a chipped corner or a crack right across it,
    its lower lip lit."""
    rng = s.rng
    fw, fh = w - 2, h - 2
    for x in range(w):
        for k in (1, 2):
            s.put(x0 + x, y0 + h - k, CROSS if (x >= fw and k == 1) else JOINT)
    for y in range(fh):
        for k in (1, 2):
            s.put(x0 + w - k, y0 + y, JOINT)
    tone = np.full((fh, fw), base, dtype=np.int64)
    v, u = np.mgrid[0:fh, 0:fw]
    diag = (u / max(fw - 1, 1) + v / max(fh - 1, 1)) * 0.5
    rag = smooth(rng, fw, fh, 5.0) * 0.12
    tone += ((diag + rag) < 0.3).astype(np.int64)
    tone -= ((diag + rag) > 0.78).astype(np.int64)
    fine = smooth(rng, fw, fh, 1.6)
    tone += (fine > 0.8).astype(np.int64)
    tone -= (fine < -0.82).astype(np.int64)
    tone = settle(tone)
    top_run = runs(rng, fw, 0.8, 4.0)
    for x in range(fw):
        tone[0, x] = base + (3 if top_run[x] else 2)
        tone[1, x] = max(tone[1, x], base + 1)
        tone[fh - 1, x] = base - 3
        tone[fh - 2, x] = min(tone[fh - 2, x], base - 1)
    left_run = runs(rng, fh, 0.75, 4.0)
    for y in range(1, fh - 1):
        tone[y, 0] = max(tone[y, 0], base + (2 if left_run[y] else 1))
        tone[y, fw - 1] = base - 2
    tone[0, 0] = base + 4
    tone[0, fw - 1] = base + 1
    tone[fh - 1, 0] = base - 1
    for y in range(fh):
        for x in range(fw):
            s.put(x0 + x, y0 + y, int(tone[y, x]), ramp)
    # Its grain, two texels a grain: a floor is seen aslant, mostly far off.
    s.grain(x0, y0, *grain.face(s.grng, fh, fw, scale=2))
    if rng.random() < 0.3:
        corner = int(rng.integers(0, 4))
        cw, ch = int(rng.integers(3, 8)), int(rng.integers(2, 5))
        for dy in range(ch):
            for dx in range(max(1, cw - dy * cw // ch)):
                x = dx if corner in (0, 2) else fw - 1 - dx
                y = dy if corner in (0, 1) else fh - 1 - dy
                s.put(x0 + x, y0 + y, JOINT + 1)
    if rng.random() < 0.18 and fw > 30 and fh > 24:
        if rng.random() < 0.5:
            x, y, dx, dy = int(rng.integers(8, fw - 8)), 2, 0, 1
            length = fh - 4
        else:
            x, y, dx, dy = 2, int(rng.integers(8, fh - 8)), 1, 0
            length = fw - 4
        for px, py in walk(rng, x, y, dx, dy, length, 0.3):
            if 1 < px < fw - 2 and 1 < py < fh - 2:
                s.put(x0 + px, y0 + py, base - 4, ramp)
                if 1 < px + dy < fw - 2 and 1 < py + dx < fh - 2:
                    s.put(x0 + px + dy, y0 + py + dx, base + 2, ramp)


def ground() -> Sheet:
    """Flagstones laid at random over two cells each way (`GROUND`), in
    slabs of one to three units a side (`SLABS`), so the floor is no grid
    of cells: each its own value, warmer or colder, bevelled and lit as a
    block is (`flag`); two damp stains a tone darker and colder, their
    edges feathered in a checker."""
    s = Sheet(GROUND, GROUND, S, 1, seed=7301)
    rng = s.rng
    n = GROUND // UNIT
    filled = np.zeros((n, n), dtype=bool)
    weights = np.array([w for _, w in SLABS], dtype=float)
    slabs = []
    for i in rng.permutation(n * n):
        ux, uy = int(i % n), int(i // n)
        if filled[uy, ux]:
            continue
        for _ in range(30):
            sw, sh = SLABS[int(rng.choice(len(SLABS), p=weights / weights.sum()))][0]
            cells = [((ux + dx) % n, (uy + dy) % n) for dy in range(sh) for dx in range(sw)]
            if not any(filled[y, x] for x, y in cells):
                break
        else:
            sw, sh, cells = 1, 1, [(ux, uy)]
        for x, y in cells:
            filled[y, x] = True
        slabs.append((ux, uy, sw, sh))
    for ux, uy, sw, sh in slabs:
        base = int(rng.choice([5, 6, 6, 7, 7, 7, 8, 8, 9]))
        ramp = int(rng.choice([S, S, S, SW, SC, SC]))
        flag(s, ux * UNIT, uy * UNIT, sw * UNIT, sh * UNIT, base, ramp)
    ys, xs = np.mgrid[0:GROUND, 0:GROUND]
    for _ in range(2):
        cx, cy = rng.random() * GROUND, rng.random() * GROUND
        r = 20 + rng.random() * 22
        wob = smooth(rng, GROUND, GROUND, 9.0) * 0.35
        dx = np.minimum(abs(xs - cx), GROUND - abs(xs - cx))
        dy = np.minimum(abs(ys - cy), GROUND - abs(ys - cy))
        d = np.sqrt(dx * dx + dy * dy) / r + wob
        for yy, xx in zip(*np.nonzero(d < 1.0)):
            if d[yy, xx] > 0.8 and (xx + yy) % 2:
                continue
            t = s.get(xx, yy)
            if t > JOINT + 1:
                s.put(xx, yy, t - 1, SC)
    return s


def ceiling() -> Sheet:
    """The vault between the ribs (`depth.rs` builds the ribs, a bay
    apart, so the vault is not a lattice painted over every cell): great
    slabs of stone, four courses to a cell, each lit as a block is from
    below and a few tones darker than the walls, so the ribs' lit soffits
    stand out against it."""
    s = Sheet(PX, PX, S, 4, seed=4303)
    ashlar(s, list(range(0, PX + 1, 32)), 36, 72, (3, 4, 4, 5, 5, 6), pillow=True, cracks=0.12, coarse=2)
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
    them and a moulded edge either side, all set in coursed stone; under
    it the moulded band the trims show. Each lancet is a shallow niche:
    its back of darker coursed stone in the shadow of its head, its left
    reveal lit and its right in shade, and on its sill a stub of candle
    (`NICHE_CANDLES`: `depth.rs` stands a flame on each wick and bakes its
    light into the stone round it)."""
    s = Sheet(PX, PX, S, 7, seed=4404)
    # The panel's stone: courses as the wall's, a little paler (dressed
    # finer), behind the openings and the mouldings.
    ashlar(s, [0, 18, 32, 46, 60, 74, 88, 106], 22, 48, (7, 7, 8, 8, 9))
    # What the panel's stones are before the arcade is cut and carved in
    # them: where the carving changes a texel, its grain is a moulding's.
    laid_t, laid_r = s.t.copy(), s.r.copy()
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
    rng = s.rng
    # The niche's back: coursed stone, a few tones under the panel's.
    back = Sheet(PX, PX, S, 3, seed=4414)
    ashlar(back, [0, 18, 32, 46, 60, 74, 88, 106], 10, 20, (3, 3, 4, 4), pillow=True, cracks=0.0)
    for y in range(PX):
        for x in range(PX):
            if quatre[y, x]:
                s.put(x, y, 1)
            elif hole[y, x]:
                tone = back.get(x, y)
                # The head's shadow over its upper part, deepest at the top.
                if y < spring + 6:
                    tone -= 2 if y < spring - 8 else 1
                s.put(x, y, tone, back.ramp(x, y))
            elif rim[y, x]:
                s.put(x, y, 10 if (x + 0.5 - qx) + (y + 0.5 - qy) < 0 else 5)
            elif label[y, x]:
                s.put(x, y, 11 if rng.random() < 0.85 else 10)
    # The label's underside, in its own shadow.
    for y in range(1, PX):
        for x in range(PX):
            if label[y - 1, x] and not label[y, x] and not gap[y, x]:
                s.put(x, y, 4)
    # The chamfer round every opening: lit where it faces the upper left
    # (the opening's lower and right edges), shaded where it faces away;
    # two texels of it.
    for d, (lit, dark) in ((1, (12, 4)), (2, (10, 5))):
        snap = s.t.copy()
        for y in range(2, PX - 2):
            for x in range(2, PX - 2):
                if gap[y, x] or snap[y, x] in (4, 12) and d == 2:
                    continue
                if gap[y + d, x] or gap[y, x + d]:
                    s.put(x, y, dark)
                elif gap[y - d, x] or gap[y, x - d]:
                    s.put(x, y, lit)
    # Inside each niche: its left reveal lit, its right in shade, the sill
    # inside it catching the light; and a stub of candle on the sill.
    for xa, xb in lancets:
        for y in range(PX):
            for x in range(xa, xb):
                if not hole[y, x]:
                    continue
                if not hole[y, x - 2] or not hole[y, x - 1]:
                    s.put(x, y, 7 if x == xa or not hole[y, x - 1] else 6)
                elif not hole[y, x + 2] or not hole[y, x + 1]:
                    s.put(x, y, 2)
        for x in range(xa + 2, xb - 2):
            s.put(x, sill - 1, 8)
            s.put(x, sill - 2, max(s.get(x, sill - 2), 5))
    for cx, top in NICHE_CANDLES:
        for y in range(top, sill - 1):
            for x, t in zip(range(cx - 1, cx + 2), (3, 4, 1)):
                s.put(x, y, t if y > top else 4, WX)
        s.put(cx, top - 1, 0, I)
        # Wax run down onto the sill.
        s.put(cx - 2, sill - 2, 2, WX)
        s.put(cx + 2, sill - 2, 3, WX)
    # The colonnette between the lancets and the moulded edges: round,
    # lit on the left, its drums jointed.
    for y in range(CROWN_ROW, sill):
        drum = (y - spring) % 14 == 13
        if y >= spring:
            for x, tone in zip(range(60, 68), (3, 6, 10, 11, 9, 7, 5, 3)):
                s.put(x, y, 2 if drum and 60 < x < 67 else tone)
        for x, tone in zip(range(0, 4), (11, 9, 7, 4)):
            s.put(x, y, tone)
        for x, tone in zip(range(124, 128), (8, 6, 4, 2)):
            s.put(x, y, tone)
    # Its capital where the arches spring, and its base on the sill.
    for x in range(57, 71):
        for y, tone in ((spring - 4, 12), (spring - 3, 10), (spring - 2, 8), (spring - 1, 3)):
            s.put(x, y, tone)
    for x in range(57, 71):
        for y, tone in ((sill - 4, 11), (sill - 3, 9), (sill - 2, 6), (sill - 1, 3)):
            s.put(x, y, tone)
    # A string course under the crown, the sill and the dado under it.
    for x in range(PX):
        for y, tone in ((CROWN_ROW, 3), (CROWN_ROW + 1, 11), (CROWN_ROW + 2, 9), (CROWN_ROW + 3, 5)):
            s.put(x, y, tone)
        for y, tone in ((sill, 12), (sill + 1, 10), (sill + 2, 8), (sill + 3, 6), (sill + 4, 2)):
            s.put(x, y, tone)
    # The moulded band, from 106 down: fillet, groove, roll, fillet, face,
    # bead. Every column alike: the trims show it along their length (and
    # clamp it past the panel's edges).
    band = [11, 8, 2, 4, 12, 10, 8, 6, 3, 10, 8, 8, 7, 7, 7, 6, 6, 5, 11, 8, 5, 2]
    for i, tone in enumerate(band):
        for x in range(PX):
            s.put(x, 106 + i, tone)
    # The grain: the panel's stones keep theirs; the mouldings, the sill,
    # the colonnette and the band take a moulding's sparse grain, so their
    # profiles stay crisp; the openings (and the niches' backs in them)
    # take none, and no grained texel falls dark enough to read as a gap.
    carved = (s.t != laid_t) | (s.r != laid_r)
    ev, eh = grain.edge(s.grng, PX, PX)
    s.gv = np.where(gap, 0, np.where(carved, ev, s.gv))
    s.gh = np.where(gap, 0, np.where(carved, eh, s.gh))
    s.floor = 2 * (GAP_TONE + 2)
    return s


def damask_field() -> np.ndarray:
    """The kit's own pomegranate damask reduced to 128 texels (each the
    mean of four, in linear light) and redrawn in the crimson and gold
    ramps, with no texel left on its own: indices into CRIMSON + GOLD."""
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
    return idx


def put_damask(s: Sheet, x: int, y: int, i: int, by: int = 0) -> None:
    """Texel (x, y) of the damask, colour `i` of CRIMSON + GOLD, `by` tones
    lighter or darker."""
    if i < len(CRIMSON):
        s.put(x, y, i + by, C)
    else:
        s.put(x, y, i - len(CRIMSON) + by, G)


def damask(wall_sheet: Sheet) -> Sheet:
    """A crimson damask hanging on the wall: the ashlar round it, an iron
    rod across its head with rings, the cloth falling in folds (each
    fold's crest a tone lighter, its trough two darker, the pattern
    drawn in to the troughs), a gold border, a fringe at its foot."""
    s = Sheet(PX, PX, S, 7, seed=4505)
    s.r[:] = wall_sheet.r
    s.t[:] = wall_sheet.t
    s.gv[:] = wall_sheet.gv
    s.gh[:] = wall_sheet.gh
    field = damask_field()
    left, right, top, foot = 12, 116, 26, 104
    width = right - left
    folds = 3.0
    rng = s.rng
    hem = smooth(rng, width, 1, 6.0)[0]
    for y in range(top, foot + 8):
        for x in range(left, right):
            u = (x - left + 0.5) / width
            # Folds: a sine across the cloth, deeper toward its foot.
            ph = u * folds * 2 * math.pi
            fold = math.sin(ph)
            depth = 0.6 + 0.4 * (y - top) / (foot - top)
            # The pattern is drawn in toward each trough.
            src_x = int((x - left) - math.cos(ph) * 2.2 * depth) % PX
            src_y = (y - top + 6) % PX
            i = int(field[src_y, src_x])
            # Its border: a dark edge, a band of gold, a crimson line.
            bx = min(x - left, right - 1 - x)
            by_ = y - top
            hem_y = foot + int(round(hem[x - left] * 1.5))
            if y > hem_y + 6:
                continue
            if y > hem_y:
                # The fringe: threads of gold, every other one longer.
                if (x - left) % 2 == 0 or y < hem_y + 4:
                    s.put(x, y, 3 if (x - left) % 4 == 0 else 2, G)
                    if y == hem_y + 6 or (y == hem_y + 3 and (x - left) % 2):
                        s.put(x, y, 1, G)
                continue
            if bx == 0:
                s.put(x, y, 0, C)
                continue
            if bx in (1, 2) or by_ in (0, 1) or y in (hem_y, hem_y - 1):
                tone = 3 if bx == 1 or by_ == 0 or y == hem_y - 1 else 2
                s.put(x, y, tone - (1 if fold < -0.4 else 0), G)
                continue
            if bx == 3 or by_ == 2 or y == hem_y - 2:
                s.put(x, y, 1, C)
                continue
            # Each fold's crest catches the light, its trough falls into
            # shadow, two tones deep at its heart.
            shade = 2 if fold > 0.88 else 1 if fold > 0.45 else -2 if fold < -0.8 else -1 if fold < -0.3 else 0
            put_damask(s, x, y, i, shade)
    # The rod across its head, two rings on it, and its shadow on the cloth.
    for x in range(left - 4, right + 4):
        for y, tone in ((top - 4, 2), (top - 3, 4), (top - 2, 3), (top - 1, 1)):
            s.put(x, y, tone, I)
        s.put(x, top - 5, 1, I) if x in (left - 4, right + 3) else None
    for x in (left - 5, right + 4):
        for y in range(top - 6, top):
            s.put(x, y, 2 if y < top - 1 else 1, I)
    for k in range(5):
        rx = left + 4 + k * (width - 8) // 4
        for dy in range(-6, -1):
            for dx in (-1, 0, 1):
                if abs(dx) == 1 or dy in (-6,):
                    s.put(rx + dx, top + dy, 3 if dx < 0 else 1, I)
    for x in range(left + 1, right - 1):
        s.shade(x, top + 2, -1)
    # The cloth stands off the wall: its shadow falls on the stone to its
    # right and under its fringe, two tones deep at the cloth.
    for y in range(top - 2, foot + 10):
        for dx, by in ((0, -2), (1, -2), (2, -1), (3, -1)):
            if s.ramp(right + dx, y) in (S, SW, SC) and s.get(right + dx, y) > JOINT:
                s.shade(right + dx, y, by)
    for x in range(left + 2, right + 3):
        for dy, by in ((7, -2), (8, -1), (9, -1)):
            y = foot + dy + int(round(hem[min(x - left, width - 1)] * 1.5))
            if s.ramp(x, y) in (S, SW, SC) and s.get(x, y) > JOINT:
                s.shade(x, y, by)
    return s


def rug() -> Sheet:
    """The damask lying flat as a rug, old and trodden: a tone darker than
    the hanging, its pile worn thin in a ragged path down its middle (the
    gold faded to the crimson under it), two creases across it (a lit
    ridge, a dark fold), its edges a tone and then two darker toward the
    floor (it lies in its own shadow), a gold border, its two ends
    fringed."""
    s = Sheet(PX, PX, C, 2, seed=4606)
    rng = s.rng
    field = damask_field()
    worn = smooth(rng, PX, PX, 14.0)
    ys, xs = np.mgrid[0:PX, 0:PX]
    path = np.abs(xs - PX * 0.5 + smooth(rng, PX, PX, 20.0) * 14) < 22 + worn * 10
    for y in range(PX):
        for x in range(PX):
            i = int(field[y, x])
            by = -1
            if path[y, x] and worn[y, x] > -0.2:
                # Worn: the gold thread gone to the crimson under it.
                if i >= len(CRIMSON):
                    i = 3 if (x + y) % 2 else 2
                by = 0
            put_damask(s, x, y, i, by)
    # Creases: a ridge a tone lighter beside a fold a tone darker.
    for k in range(2):
        x0, y0 = int(rng.integers(10, 50)) + k * 50, int(rng.integers(10, 30))
        for px, py in walk(rng, x0, y0, 0, 1, int(rng.integers(50, 90)), 0.45):
            if 6 < py < PX - 6 and 2 < px < PX - 3:
                s.shade(px, py, 1)
                s.shade(px + 1, py, -2)
    # The fringe at the two ends (rows), then the border inside it.
    for y in list(range(0, 5)) + list(range(PX - 5, PX)):
        for x in range(PX):
            s.put(x, y, 0, C)
            if x % 2 == 0 and 1 <= x < PX - 1:
                end = y if y < 5 else PX - 1 - y
                if end >= 1:
                    s.put(x, y, 2 if x % 4 == 0 else 1, G)
    for i, (ramp, tone) in enumerate([(C, 0), (G, 1), (G, 2), (G, 1), (C, 1), (G, 1)]):
        for k in range(i, PX - i):
            for x, y in ((k, 5 + i), (k, PX - 6 - i), (i, k), (PX - 1 - i, k)):
                if 5 <= y < PX - 5:
                    s.put(x, y, tone, ramp)
    # In its own shadow toward its edges.
    for y in range(5, PX - 5):
        for x in range(PX):
            edge = min(x, PX - 1 - x, y - 5, PX - 6 - y)
            if 6 <= edge < 14 and (x + y) % 2 == 0:
                s.shade(x, y, -1)
            elif edge < 6 and edge >= 0:
                s.shade(x, y, -1)
    return s


def arch(wall_sheet: Sheet) -> Sheet:
    """The stairs' arch: the wall, its doorway (as `level.rs` cuts it:
    half the width DOORWAY_HALF, springing at DOORWAY_SPRING from the top)
    ringed by voussoirs and set on jamb blocks."""
    s = Sheet(PX, PX, S, 7, seed=4606)
    s.r[:] = wall_sheet.r
    s.t[:] = wall_sheet.t
    s.gv[:] = wall_sheet.gv
    s.gh[:] = wall_sheet.gh
    # The ring's stones grained as blocks, their arrises as edges.
    body, edges = grain.block(s.grng, PX, PX), grain.edge(s.grng, PX, PX)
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
                s.put(x, y, 12 if px < c else 4)
            elif across > 0.9:
                s.put(x, y, 2)
            else:
                s.put(x, y, 9 if across < 0.45 else 8)
            plain = joint or across < 0.12 or across > 0.9
            s.gv[y, x] = (edges if plain else body)[0][y, x]
            s.gh[y, x] = (edges if plain else body)[1][y, x]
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


# The candelabrum's iron where its flames light it from just above, and
# its wax, dark to light, and its wicks.
CANDLE_IRON = (150, 140, 128)
WICK = (30, 22, 18)


def candelabrum() -> np.ndarray:
    """A wrought-iron wall candelabrum, 40 x 40, RGBA (`level.rs` leans it
    out from the wall, `rig.rs` stands its flames on its wicks): a narrow
    gothic backplate with a boss and a drop finial, a stem with a knop,
    two arms dipping out from it and curling up under their drip pans, and
    three ivory candles, lit from the flames over them (their rims
    brightest, their right sides in shade), wax run down their fronts and
    pooled on the pans; the middle one tallest, the right burnt low. Its
    wicks' tops are where `rig::at::CANDELABRUM_WICKS` puts them: rows 3, 9
    and 11 (from the top), centred 12 texels either side of the middle."""
    w = h = 40
    iron_ramp = IRON + [CANDLE_IRON]
    out = np.zeros((h, w, 4), dtype=np.uint8)
    def iron(x, y, t):
        if 0 <= x < w and 0 <= y < h:
            out[y, x] = (*iron_ramp[t], 255)
    def wax(x, y, t):
        if 0 <= x < w and 0 <= y < h:
            out[y, x] = (*WAX[t], 255)
    # The backplate: a narrow gothic plate, pointed at its top, a boss in
    # its middle, a drop finial at its foot; its left edge lit.
    for y in range(27, 37):
        for x in range(17, 23):
            t = 3 if x == 17 else (1 if x == 22 else 2)
            iron(x, y, t)
    iron(19, 26, 3); iron(20, 26, 2)
    for x in range(18, 22):
        iron(x, 27 - 0, 3 if x == 18 else (1 if x == 21 else 2))
    for (x, y) in [(19, 31), (20, 31)]:
        iron(x, y, 4)
    for (x, y) in [(19, 32), (20, 32)]:
        iron(x, y, 1)
    for x in range(18, 22):
        iron(x, 37, 2 if x < 21 else 1)
    iron(19, 38, 2); iron(20, 38, 1)
    iron(19, 39, 1); iron(20, 39, 0)
    # The stem up to the middle pan, a knop where the arms leave it.
    for y in range(19, 26):
        iron(19, y, 3); iron(20, y, 1)
    for x in range(17, 23):
        iron(x, 24, 4 if x == 18 else (1 if x == 22 else 3))
        iron(x, 25, 2 if x < 21 else 1)
    # The arms: out from the knop, dipping, then curling up under the pans.
    left = [(16, 25), (15, 26), (14, 26), (13, 26), (12, 26), (11, 25), (10, 24), (9, 23), (8, 22)]
    for i, (x, y) in enumerate(left):
        iron(x, y, 3)
        iron(x, y + 1, 1)
    right = [(23, 25), (24, 26), (25, 26), (26, 26), (27, 26), (28, 25), (29, 24), (30, 24), (31, 23), (32, 23)]
    for i, (x, y) in enumerate(right):
        iron(x, y, 3)
        iron(x, y + 1, 1)
    # Little curls under the arms' turns.
    for (x, y, t) in [(12, 28, 2), (11, 28, 1), (27, 28, 2), (28, 28, 1)]:
        iron(x, y, t)
    # Drip pans: a dish each, its rim lit by the flame over it.
    def pan(cx, y):
        for x in range(cx - 4, cx + 4):
            iron(x, y, 5 if cx - 3 <= x <= cx + 2 else 4)
            iron(x, y + 1, 2 if x < cx + 3 else 1)
        iron(cx - 1, y + 2, 2); iron(cx, y + 2, 1)
    pan(20, 17)
    pan(8, 20)
    pan(32, 21)
    # Candles: ivory wax, lit from the flame above (the rim brightest),
    # their right side in shade, wax run down their fronts.
    def candle(cx, top, foot, drips, low=False):
        for y in range(top, foot):
            for x in range(cx - 2, cx + 2):
                t = [2, 3, 3, 1][x - (cx - 2)]
                if y - top > 6:
                    t = max(0, t - 1)
                wax(x, y, t)
        # The rim, melted into a crown.
        for x in range(cx - 2, cx + 2):
            wax(x, top, 4 if x in (cx - 1, cx) else 3)
        if low:
            wax(cx - 2, top, 2); wax(cx + 1, top - 1, 3)
        out[top - 1, cx - 1] = (*WICK, 255)
        out[top - 1, cx] = (*WICK, 255)
        for (x, y0, n) in drips:
            for y in range(y0, y0 + n):
                wax(x, y, 4 if y == y0 else 3)
            wax(x, y0 + n, 2)
        # Wax pooled on the pan at its foot.
        wax(cx - 3, foot - 1, 3); wax(cx + 2, foot - 1, 2)
    candle(20, 3, 17, [(17, 5, 4), (21, 4, 2)])
    candle(8, 9, 20, [(5, 11, 4)])
    candle(32, 11, 21, [(33, 12, 3), (29, 13, 3)], low=True)
    return out


def candelabrum_side() -> np.ndarray:
    """The candelabrum in profile, 16 x 40 (`level.rs` stands it out from
    the wall under the candelabrum's middle, so from along the wall it
    reaches out to its candles): the wall at its left edge, the backplate
    flat on it, an arm rising out to the pans, and the candles one before
    another, their wicks 9 to 12 texels out (`rig::wicks`)."""
    w, h = 16, 40
    iron_ramp = IRON + [CANDLE_IRON]
    out = np.zeros((h, w, 4), dtype=np.uint8)
    def iron(x, y, t):
        if 0 <= x < w and 0 <= y < h:
            out[y, x] = (*iron_ramp[t], 255)
    def wax(x, y, t):
        if 0 <= x < w and 0 <= y < h:
            out[y, x] = (*WAX[t], 255)
    # Backplate, edge-on against the wall.
    for y in range(26, 39):
        iron(0, y, 2); iron(1, y, 1 if y not in (31, 32) else 3)
    iron(2, 31, 2); iron(2, 32, 1)
    iron(1, 39, 1)
    # The arm: out from the plate, rising to the candles.
    arm = [(2, 25), (3, 25), (4, 24), (5, 24), (6, 23), (7, 22), (8, 21), (9, 21), (10, 21)]
    for x, y in arm:
        iron(x, y, 3); iron(x, y + 1, 1)
    # Stem from the knop up to the middle pan.
    for y in range(18, 22):
        iron(9, y, 3); iron(10, y, 1)
    # Pans: the middle one high, the side ones (behind it) lower.
    for x in range(6, 14):
        iron(x, 17, 5 if 7 <= x <= 12 else 4); iron(x, 18, 2)
    for x in range(7, 13):
        iron(x, 20, 4)
    # The candles, overlapping: the tall middle one in front.
    for y in range(9, 20):
        for x in range(8, 12):
            wax(x, y, [2, 3, 3, 1][x - 8] if y > 10 else 3)
    for y in range(3, 17):
        for x in range(8, 12):
            t = [2, 3, 3, 1][x - 8]
            if y - 3 > 6:
                t = max(0, t - 1)
            wax(x, y, t)
    for x in range(8, 12):
        wax(x, 3, 4 if x in (9, 10) else 3)
    out[2, 9] = (*WICK, 255); out[2, 10] = (*WICK, 255)
    wax(7, 6, 4); wax(7, 7, 3); wax(7, 8, 3); wax(7, 9, 2)
    return out


def grate() -> Sheet:
    """A moon grate: a square of tracery set in the vault, 64 x 64 (half a
    cell, `rig::at::GRATE_SIZE`): a moulded stone frame, a ring inside it,
    a quatrefoil cut through the ring's field, and an iron grille across
    the opening, its bars dark against the moon. Only its openings are painted as dark as `GAP_TONE` (the gaps
    the moon glows through, `level.rs` `gap_mask`); its stone and iron
    stay well above it."""
    n = 64
    s = Sheet(n, n, S, 6, seed=4808)
    c = n / 2
    gap = np.zeros((n, n), dtype=bool)
    for y in range(n):
        for x in range(n):
            px, py = x + 0.5 - c, y + 0.5 - c
            r = math.hypot(px, py)
            # The quatrefoil: four lobes round the middle.
            lobes = [(10.5, 0), (-10.5, 0), (0, 10.5), (0, -10.5)]
            in_lobe = any(math.hypot(px - lx, py - ly) < 10.0 for lx, ly in lobes)
            in_core = abs(px) < 10.5 and abs(py) < 10.5
            if (in_lobe or in_core) and r < 22.5:
                gap[y, x] = True
    # The frame: a moulded border, lit along its inner lower edge.
    for y in range(n):
        for x in range(n):
            edge = min(x, y, n - 1 - x, n - 1 - y)
            if edge < 2:
                s.put(x, y, 5 if edge == 0 else 6)
            elif edge < 6:
                s.put(x, y, 8 if edge == 5 else (6 if edge == 2 else 7))
            else:
                s.put(x, y, 6)
    # The ring round the quatrefoil.
    for y in range(n):
        for x in range(n):
            px, py = x + 0.5 - c, y + 0.5 - c
            r = math.hypot(px, py)
            if 23 <= r < 26.5:
                s.put(x, y, 9 if py > 0 else 7)
            elif 22.5 <= r < 23:
                s.put(x, y, 5)
    # Openings: near-black, with a lit lip where the stone's edge turns
    # down toward you.
    for y in range(n):
        for x in range(n):
            if gap[y, x]:
                s.put(x, y, 1)
            elif any(gap[(y + dy) % n, (x + dx) % n] for dx, dy in ((0, 1), (1, 0), (0, -1), (-1, 0))):
                s.put(x, y, 10)
    # An iron grille across the opening: bars two texels thick, eight
    # apart each way, so they still part the moon seen from far off.
    for y in range(n):
        for x in range(n):
            if gap[y, x] and ((x + 1) % 8 < 2 or (y + 1) % 8 < 2):
                s.put(x, y, 3 if (x + 1) % 8 < 2 else 4, I)
    # The stone's grain: a block's in the frame's field, a moulding's on its
    # mouldings, the ring and the lip; none in the openings (nor on the
    # iron), and none dark enough to read as one.
    (bv, bh), (ev, eh) = grain.block(s.grng, n, n), grain.edge(s.grng, n, n)
    field = s.t == 6
    s.gv = np.where(gap, 0, np.where(field, bv, ev))
    s.gh = np.where(gap, 0, np.where(field, bh, eh))
    s.floor = 2 * (GAP_TONE + 2)
    return s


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
        "wall2": wall(seed=4111, damp=0.85).pixels(),
        "ground": ground().pixels(),
        "ceiling": ceiling().pixels(),
        "structure": structure().pixels(),
        "detail": damask(w).pixels(),
        "rug": rug().pixels(),
        "arch": arch(w).pixels(),
        "window": window(),
        "candelabrum": np.concatenate([candelabrum(), candelabrum_side()], axis=1),
        "grate": grate().pixels(),
    }
    for name, a in sheets.items():
        save(a, args.out / f"{name}.png")
        print(f"{name:10s} {a.shape[1]}x{a.shape[0]}  {len(np.unique(a.reshape(-1, a.shape[2]), axis=0))} colours")
    if args.preview:
        preview(sheets, args.preview)


if __name__ == "__main__":
    main()
