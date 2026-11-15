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
toward the lit corner, darker toward the shaded one), never single specks
and never a smooth blend; and here and there a chipped corner, a hairline
crack, a pit, a vein, damp run down from a joint and dried to a line of
salt, a crust of nitre low on the wall, a stone sunk or replaced. Nothing
is filtered, scaled or dithered: whatever is on a surface was put there,
and at the game's 320 x 240 a stone is still a stone, one you can count.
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
    ceiling.png    128 x 128   one bay of a ribbed vault (`level.rs` lays
                               one to a cell): heavy ribs along the cell's
                               edges and across its diagonals, round in
                               section (lit along their soffits, a shadow
                               beside them on the webs), a carved boss
                               where they meet, and webs of coursed stone,
                               each course running with its web's edge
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
RAMPS = [STONE, IRON, GOLD, CRIMSON, STONE_WARM, STONE_COLD]
S, I, G, C, SW, SC = range(6)
TOP = {r: len(RAMPS[r]) - 1 for r in range(len(RAMPS))}
# A joint's tone, and the tone where two joints cross.
JOINT = 1
CROSS = 0
# The rows the trims hide on a wall (V down from its top): the crown's
# underside is 0.86 of the way up, the skirting's top 0.085.
CROWN_ROW = round(PX * (1 - 0.86))
SKIRT_ROW = round(PX * (1 - 0.085))
# The courses between them: seven, each 14 texels with its bed joint.
COURSES = [18, 32, 46, 60, 74, 88, 102, SKIRT_ROW]
# The course the members show (`depth.rs`, `Surface::Coursed`: V is how far
# across a member's face, from 0): rows 0 to 17, behind the crown on a
# wall, its lit arris at V 0 and its bed joint at the member's far edge.
MEMBER_ROWS = CROWN_ROW
# The bottom V of the band of the structure that the trims show
# (tools/make_stage_kits.py writes it into the kit's table): the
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
) -> None:
    """One dressed stone, its upper left corner at (x0, y0), w by h with
    its joint (the last row and column): a lit arris along its top and its
    left end and a shaded foot and right end (`lit`: top, left, right,
    foot, in tones about its own), a face mottled in clusters toward the
    lit corner and away from it, and maybe a chipped corner, a crack, a
    vein, a stain, a pit or two. `worn`: a floor slab, worn pale toward its
    middle and dark at its edges rather than lit from above. `ramp`: which
    of the stone's ramps its face is in (its joint is always the plain
    stone's)."""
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
    # Clusters of a lighter tone toward the upper left and of a darker one
    # toward the lower right, a few texels each.
    light = blots(rng, fw, fh, max(1, int(area / 90 * features)), (1.6, 3.4), (0.15, 0.15))
    dark = blots(rng, fw, fh, max(1, int(area / 110 * features)), (1.4, 3.0), (0.85, 0.9))
    tone += light.astype(np.int64) - (dark & ~light).astype(np.int64)
    if not worn and fh > 8:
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
    if rng.random() < 0.28 * features and fw > 12 and fh > 9:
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


def ashlar(s: Sheet, rows: list[int], lo: int, hi: int, bases: tuple[int, ...], *, nitre_from: int = PX, prev: list[int] | None = None) -> list[int]:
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
            stone(s, x, top, n, height, base, ramp=ramp)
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


def wall(seed: int = 4101) -> Sheet:
    """Coursed ashlar: seven courses between the crown and the skirting,
    so their joints meet the trims; above them, behind the crown, the
    course the members show; under them, behind the skirting, a plinth."""
    s = Sheet(PX, PX, S, 7, seed=seed)
    rng = s.rng
    # The members' course first: its stones are a member's drums and
    # voussoirs, 0.15 to 0.3 of a metre.
    joints = ashlar(s, [0, MEMBER_ROWS], 19, 36, (6, 7, 7, 8))
    joints = ashlar(s, COURSES, 18, 44, (5, 6, 6, 7, 7, 7, 8, 8, 9), nitre_from=COURSES[-3], prev=joints)
    ashlar(s, [SKIRT_ROW, PX], 30, 60, (5, 6), prev=joints)
    # Damp run down from a few bed joints.
    for _ in range(5):
        top = int(rng.choice(COURSES[1:-2])) - 1
        x = int(rng.integers(0, PX))
        streak(s, x, top, int(rng.integers(8, 22)))
    # A few stones replaced or sunk: a whole face a tone off its course.
    return s


def ground() -> Sheet:
    """Polished slabs, four to a cell each way, in a loose checker of pale
    and dark marble: each its own value, worn pale in its middle and dark
    at its edges, its upper edge lit; veins, cracks and chips here and
    there."""
    s = Sheet(PX, PX, S, 8, seed=4202)
    rng = s.rng
    n = 4
    size = PX // n
    for j in range(n):
        for i in range(n):
            pale = (i + j) % 2 == 0
            if rng.random() < 0.12:
                pale = not pale
            base = int(rng.choice([8, 9, 9, 10, 10, 11] if pale else [5, 6, 6, 7]))
            ramp = int(rng.choice([S, S, S, SW, SC, SC]))
            stone(s, i * size, j * size, size, size, base, ramp=ramp, worn=True, features=0.6, lit=(2, 1, -2, -3))
            # Veins: long and thin, dark in the pale marble, pale in the
            # dark, wandering on the slant.
            x0, y0 = i * size, j * size
            for k in range(int(rng.integers(0, 3))):
                x, y = x0 + int(rng.integers(3, size - 12)), y0 + int(rng.integers(3, size - 12))
                dy = 1 if rng.random() < 0.6 else -1
                tone = -1 if pale else 1
                for px, py in walk(rng, x, y, 1, dy, int(rng.integers(8, 20)), 0.5):
                    if x0 + 1 < px < x0 + size - 3 and y0 + 1 < py < y0 + size - 3:
                        s.shade(px, py, tone)
    return s


def ceiling() -> Sheet:
    """One bay of a ribbed vault: heavy ribs along the cell's edges (half
    of each, the next cell's bay has the other half) and across its
    diagonals, a carved boss where they cross, and four webs of coursed
    stone, each course running with its web's own edge. Lit from below:
    a rib's soffit is its lightest line, its flanks fall away, and the web
    beside it lies in its shadow."""
    s = Sheet(PX, PX, S, 4, seed=4303)
    rng = s.rng
    c = PX / 2
    ys, xs = np.mgrid[0:PX, 0:PX]
    cx = xs + 0.5 - c
    cy = ys + 0.5 - c
    # The webs: which triangle (0 north, 1 east, 2 south, 3 west), and how
    # far in from its edge (a course runs along it).
    web = np.where(np.abs(cy) >= np.abs(cx), np.where(cy < 0, 0, 2), np.where(cx > 0, 1, 3))
    depth_in = np.where(web == 0, ys, np.where(web == 2, PX - 1 - ys, np.where(web == 1, PX - 1 - xs, xs)))
    along = np.where((web == 0) | (web == 2), xs, ys)
    # Courses nine texels deep from the edge in; stones along them.
    course_h = 9
    stones: dict[tuple[int, int, int], tuple[int, int]] = {}
    for w in range(4):
        prev: list[int] = []
        for k in range(PX // 2 // course_h + 1):
            shift, ls = course_joints(rng, PX, 14, 30, prev, 5)
            prev = [(shift + sum(ls[: i + 1])) % PX for i in range(len(ls))]
            starts = [(shift + sum(ls[:i])) % PX for i in range(len(ls))]
            for st, ln in zip(starts, ls):
                base = int(rng.choice([3, 4, 4, 5, 5, 6]))
                ramp = int(rng.choice([S, S, SC, SC, SW]))
                stones[(w, k, st)] = (base, ramp)
            stones[(w, k, -1)] = (shift, 0)
            stones[(w, k, -2)] = (len(ls), 0)
            # Keep the lengths to find each texel's stone.
            stones[(w, k, -3)] = tuple(ls)  # type: ignore[assignment]
    for y in range(PX):
        for x in range(PX):
            w = int(web[y, x])
            d = int(depth_in[y, x])
            a = int(along[y, x])
            k = d // course_h
            in_course = d % course_h
            shift = stones[(w, k, -1)][0]
            ls = stones[(w, k, -3)]
            rel = (a - shift) % PX
            acc = 0
            for ln in ls:  # type: ignore[union-attr]
                if rel < acc + ln:
                    break
                acc += ln
            st = (shift + acc) % PX
            base, ramp = stones[(w, k, st)]
            in_stone = rel - acc
            if in_course == course_h - 1 or in_stone == ln - 1:
                s.put(x, y, JOINT)
            elif in_course == course_h - 2:
                # The course's inner arris, toward the bay's middle: lit
                # from below.
                s.put(x, y, base + 2, ramp)
            elif in_course == 0:
                s.put(x, y, base - 1, ramp)
            else:
                s.put(x, y, base, ramp)
    # Mottle the webs a little, in clusters.
    light = blots(rng, PX, PX, 70, (1.4, 3.0), (0.5, 0.5))
    dark = blots(rng, PX, PX, 60, (1.4, 3.0), (0.5, 0.5))
    for y in range(PX):
        for x in range(PX):
            if s.get(x, y) > JOINT:
                if light[y, x]:
                    s.shade(x, y, 1)
                elif dark[y, x]:
                    s.shade(x, y, -1)
    # The ribs: how far each texel is from the nearest (the wall ribs at
    # the cell's edges, six texels each side; the diagonals, seven across,
    # counted along a row, so their edges are clean staircases).
    edge = np.minimum(c - np.abs(cx), c - np.abs(cy))
    diag = np.minimum(np.abs(cx - cy), np.abs(cx + cy)) * 0.5 + 0.25
    # A rib's section: its soffit (the middle) lightest, its flanks
    # falling away, a dark arris where it leaves the web, then the web in
    # its shadow.
    def rib_tone(k: float, half: float, soffit: int) -> int | None:
        f = k / half
        if f < 0.3:
            return soffit
        if f < 0.55:
            return soffit - 2
        if f < 0.8:
            return soffit - 4
        if f < 1.0:
            return 3
        if f < 1.0 + 1.6 / half:
            return -1
        return None

    for y in range(PX):
        for x in range(PX):
            # The wall ribs, a shade under the diagonals: they are the
            # ones the wall's own light reaches least.
            for k, half, soffit in ((edge[y, x], 5.0, 9), (diag[y, x], 3.6, 11)):
                t = rib_tone(k, half, soffit)
                if t is None:
                    continue
                if t < 0:
                    # The shadow beside a rib, on the web.
                    if s.get(x, y) > JOINT + 1:
                        s.shade(x, y, -2)
                    break
                s.put(x, y, t)
                break
    # Joints across the ribs: the stones they are built of.
    for k in range(0, PX, 32):
        for w in range(-5, 6):
            for x, y in ((k, w), (w, k)):
                if edge[y % PX, x % PX] < 5.0:
                    s.put(x, y, 3)
    for k in range(10, PX // 2 - 10, 11):
        for sx, sy in ((1, 1), (-1, 1), (1, -1), (-1, -1)):
            x, y = int(c + sx * k), int(c + sy * k)
            for w in range(-4, 5):
                if diag[y % PX, (x + w) % PX] < 3.6:
                    s.put(x + w, y, 3)
    # The boss: a rosette of eight petals round a carved eye, ringed.
    for y in range(int(c) - 10, int(c) + 11):
        for x in range(int(c) - 10, int(c) + 11):
            dx, dy = x + 0.5 - c, y + 0.5 - c
            r = math.hypot(dx, dy)
            if r > 9.8:
                continue
            a = math.atan2(dy, dx)
            petal = 0.5 + 0.5 * math.cos(8 * a)
            lit = dx + dy < 0
            if r < 2.2:
                s.put(x, y, 12 if lit else 9)
            elif r < 3.3:
                s.put(x, y, 2)
            elif r > 8.8:
                s.put(x, y, 2)
            elif r > 7.8:
                s.put(x, y, 10 if lit else 6)
            elif petal > 0.45:
                s.put(x, y, 11 if lit else 7)
            else:
                s.put(x, y, 3)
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
    it the moulded band the trims show. Only the lancets and the
    quatrefoil are as dark as `GAP_TONE`."""
    s = Sheet(PX, PX, S, 7, seed=4404)
    # The panel's stone: courses as the wall's, a little paler (dressed
    # finer), behind the openings and the mouldings.
    ashlar(s, [0, 18, 32, 46, 60, 74, 88, 106], 22, 48, (7, 7, 8, 8, 9))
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
    for y in range(PX):
        for x in range(PX):
            if gap[y, x]:
                # Inside: deep shadow, darkest under the head, the back of
                # the recess just showing its joints.
                back = 1 if (y < spring or quatre[y, x]) else GAP_TONE
                if not quatre[y, x] and y >= spring and (y - spring) % 12 == 11:
                    back = 1
                s.put(x, y, back)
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
            shade = 1 if fold > 0.72 else (-1 if fold < -0.78 else 0)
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
    return s


def rug() -> Sheet:
    """The damask lying flat as a rug: no folds, a gold border, its two
    ends fringed, and its edge a tone darker all round, in its own
    shadow."""
    s = Sheet(PX, PX, C, 2, seed=4606)
    field = damask_field()
    for y in range(PX):
        for x in range(PX):
            put_damask(s, x, y, int(field[y, x]))
    # The fringe at the two ends (rows), then the border inside it.
    for y in list(range(0, 5)) + list(range(PX - 5, PX)):
        for x in range(PX):
            s.put(x, y, 0, C)
            if x % 2 == 0 and 1 <= x < PX - 1:
                end = y if y < 5 else PX - 1 - y
                if end >= 1:
                    s.put(x, y, 3 if x % 4 == 0 else 2, G)
    for i, (ramp, tone) in enumerate([(C, 0), (G, 1), (G, 3), (G, 2), (C, 1), (G, 2)]):
        for k in range(i, PX - i):
            for x, y in ((k, 5 + i), (k, PX - 6 - i), (i, k), (PX - 1 - i, k)):
                if 5 <= y < PX - 5:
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
                s.put(x, y, 12 if px < c else 4)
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
        "wall2": wall(seed=4111).pixels(),
        "ground": ground().pixels(),
        "ceiling": ceiling().pixels(),
        "structure": structure().pixels(),
        "detail": damask(w).pixels(),
        "rug": rug().pixels(),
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
