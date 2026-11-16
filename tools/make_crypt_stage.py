#!/usr/bin/env python3
"""The crypt's own stone, drawn texel by texel.

    python3 tools/make_crypt_stage.py [--preview DIR]

Every surface of the crypt is laid here stone by stone, at 128 texels a
metre, from one ramp of twelve colours (`RAMP`: violet-black joints, blue
violet shade, lavender stone, a warm pale highlight): the joints are
straight lines a texel wide, every stone has a lit arris along its top and
its left end and a shaded foot and right end (the light falls from the
upper left), its own value, a face modelled in two or three flat planes
with hard edges, and here and there a chipped corner, a crack, a pit, a
streak of damp. Over every stone's face lies its grain
(tools/stone_grain.py): speckle, pits, flecks and mottle a texel or two
across, in half steps of the ramp and of its warmer and colder twins, each
block's its own and balanced so the block keeps its value; arrises and
mouldings take only a sparse grain, joints and cut lines none. Nothing is
filtered, scaled or dithered: whatever is on a surface was put there, and
at the game's 320 x 240 a block is still a block. It writes, under
crates/zrpg/assets/stages/crypt-catacombs/:

    wall.png       256 x 128   coursed ashlar, five courses to the metre,
                               repeating every two cells along a wall
    ground.png     256 x 256   flagstones in eight uneven rows, two cells
                               square: slabs that differ in value, worn
                               pale in their middles, cracked, chipped
    ceiling.png    256 x 256   four bays of a ribbed vault, one to a cell
                               (`level.rs` lays it so): moulded ribs along
                               the cell's edges and across its diagonals,
                               a carved boss where they meet, and between
                               them webs of small stones coursed along
                               each ridge, darker than the ribs
    structure.png  256 x 256   dressed stone for the trims, ribs,
                               pilasters and posts, a metre of it at twice
                               the texels (a member is often the nearest
                               thing in view): courses of tooled blocks
                               whose first course (the rows under V 0.5,
                               `MEMBER_BAND`) is what a member up to a
                               fifth of a metre wide shows
    detail.png     256 x 128   the wall's two cells, a ledger stone set
                               into each one's middle three courses
                               (`LEDGER`, in each cell), the wall's own
                               stones and perpends kept round it:
                               a worn slab of the same stone, a raised
                               border whose inner edge is shaded, a plain
                               cross cut in its head and lines of an
                               inscription worn past reading; set into
                               the floor, the slab alone (`level.rs`)
    arch.png       128 x 128   the stairs' arch: the wall, its doorway
                               ringed by jamb blocks and voussoirs

The paintings first made for the crypt (stage-crypt-wall, -floor, -floor2,
-ceiling, and the grave slab with a skull over crossed bones,
stage-crypt-slab; all kept under art/generated/ with their provenance) are
no longer used: reduced to the game's size the stone's joints wandered and
its faces were brushwork without edges, and the slab's emblem was too
much (no skull or crossed bones as decoration: death is told by age, dust
and quiet).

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
OUT = ROOT / "crates/zrpg/assets/stages/crypt-catacombs"
# Texels per metre (a cell is a metre).
PX = 128

# The crypt's stone, dark to light: joints, shade that turns blue, the
# lavender stone, and highlights that warm as they pale.
RAMP = np.array(
    [
        (17, 13, 30),
        (31, 25, 49),
        (49, 42, 72),
        (66, 58, 91),
        (84, 75, 108),
        (101, 92, 124),
        (119, 110, 140),
        (138, 129, 155),
        (157, 149, 170),
        (177, 170, 185),
        (198, 192, 199),
        (219, 214, 213),
    ],
    dtype=np.uint8,
)
TOP = len(RAMP) - 1
# The same stone a shade colder (blued by the damp) and a shade warmer,
# and each of the three in half steps (`stone_grain.fine_ramp`): the
# grain moves a texel half a tone at a time, and along them in hue.
TWINS = [
    np.clip(RAMP.astype(int) + d, 0, 255).astype(np.uint8)
    for d in ((-5, -2, 6), (0, 0, 0), (5, 2, -3))
]
FINE = np.stack([grain.fine_ramp(r) for r in TWINS])
# A joint's tone, and the tone where two joints cross.
JOINT = 1
CROSS = 0
# The bottom V of the band of the dressed stone that the trims and the
# members show (tools/make_stage_kits.py writes it into the kit's table).
MEMBER_BAND = kits.OWN_BAND["crypt-catacombs"]
# The wall's courses, from the top of a metre down (their bed joints are
# each one's last row), and its stones' values (tone, share).
COURSES = (26, 25, 26, 25, 26)
WALL_VALUES = ((5, 0.16), (6, 0.38), (7, 0.32), (8, 0.14))
# The ledger stone set into a wall face (`detail.png`, a cell of wall): the
# columns of its joints at either side and the rows of the bed joints over
# and under it, so it fills the middle three courses (clear of the crown
# and the skirting); the floor's slabs show just this, joints and all
# (`level.rs` reads it as `LEDGER`). Its value: the tone of its face, and
# how far in from its edge the raised border's inner edge lies.
LEDGER = (31, 25, 96, 101)
LEDGER_TONE = 7
LEDGER_BORDER = 7
# How much grain the stones of the walls take (`stone_grain`): a little
# more than the vault's and the ledger's, as they fill most of a view. The
# dressed members take less, so their grain measures about a quarter under
# what it was (median |Laplacian| over the local mean inside their blocks,
# 0.78 to 0.60): they are the nearest stone in most views (a pilaster at
# your shoulder), drawn large, where the walls' grain read busy. The floor
# keeps the walls' measure of grit, and a share of its grain
# (`GROUND_DEEPER`) a step deeper: cut a quarter (to 0.65), the flags at
# your feet measured 0.049 on screen (the same measure at the canvas's
# own pixels, the near floor of the crypt's walk on run 11), under the
# owner's 0.06 inside blocks; and `stone_grain` saturates near this grit
# (0.058 at 1.75), so the last of it comes from depth, not spread. They
# now measure 0.060 on screen (1.01 in the texture).
WALL_GRIT = 1.2
GROUND_GRIT = 1.25
GROUND_DEEPER = 0.16
MEMBER_GRIT = 0.7


def colours(t: np.ndarray, gv: np.ndarray, gh: np.ndarray, joint: np.ndarray | None = None) -> np.ndarray:
    """The colours of tones `t` (indices into RAMP) under their grain
    (`stone_grain`): `gv` half steps lighter or darker, `gh` a texel of the
    colder (-1) or warmer (+1) twin. Joints, and texels as dark as a joint's
    shoulder, take no grain, and the grain takes no texel down to one."""
    t = np.clip(t, 0, TOP)
    on = t > JOINT + 1
    if joint is not None:
        on &= ~joint
    fine = np.where(on, np.maximum(2 * t + gv, np.minimum(2 * t, 2 * (JOINT + 1))), 2 * t)
    hue = np.where(on, np.clip(gh, -1, 1) + 1, 1)
    return FINE[hue, np.clip(fine, 0, 2 * TOP)]


class Sheet:
    """A surface being drawn: a tone (an index into RAMP) for every texel,
    wrapping at its edges, which texels are joints, and the grain over it
    (`colours`). The grain draws on a generator of its own, so the stones,
    their joints and their marks lie where they did without it."""

    def __init__(self, w: int, h: int, seed: int):
        self.w, self.h = w, h
        self.t = np.full((h, w), 5, dtype=np.int64)
        self.joint = np.zeros((h, w), dtype=bool)
        self.gv = np.zeros((h, w), dtype=np.int64)
        self.gh = np.zeros((h, w), dtype=np.int64)
        self.rng = np.random.default_rng(seed)
        self.grng = np.random.default_rng([seed, 1])

    def put(self, x: int, y: int, tone: int) -> None:
        self.t[y % self.h, x % self.w] = int(np.clip(tone, 0, TOP))

    def get(self, x: int, y: int) -> int:
        return int(self.t[y % self.h, x % self.w])

    def is_joint(self, x: int, y: int) -> bool:
        return bool(self.joint[y % self.h, x % self.w])

    def cut(self, x: int, y: int, tone: int = JOINT) -> None:
        """Make a texel part of a joint."""
        self.put(x, y, tone)
        self.joint[y % self.h, x % self.w] = True

    def grain(self, x0: int, y0: int, value: np.ndarray, hue: np.ndarray) -> None:
        """Lay grain (`stone_grain`) over the texels from (x0, y0)."""
        h, w = value.shape
        ys = (y0 + np.arange(h)) % self.h
        xs = (x0 + np.arange(w)) % self.w
        self.gv[np.ix_(ys, xs)] = value
        self.gh[np.ix_(ys, xs)] = hue

    def plain(self, mask: np.ndarray) -> None:
        """No grain on these texels (a cut line, an incised letter)."""
        self.gv[mask] = 0
        self.gh[mask] = 0

    def pixels(self) -> np.ndarray:
        return colours(self.t, self.gv, self.gh, self.joint)


def smooth(rng: np.random.Generator, w: int, h: int, cell: int) -> np.ndarray:
    """Smooth noise over a w x h patch, -1 to 1: random values on a grid
    `cell` texels apart, joined by smooth curves."""
    gw, gh = w // cell + 2, h // cell + 2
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
                out[y, x] = max(set(near), key=near.count)
    return out


def stone(
    s: Sheet,
    x0: int,
    y0: int,
    w: int,
    h: int,
    base: int,
    *,
    worn: float = 0.0,
    arris: int = 3,
    foot: float = 0.45,
    crack: float = 0.12,
    chip: float = 0.4,
    pits: int = 2,
    planes: float = 1.0,
    t: int = 1,
    grit: float = 1.0,
) -> None:
    """One stone, its upper left corner at (x0, y0), w by h with its joint
    (the last `t` rows and columns): a lit arris along its top and left, a
    shaded foot and right end (each `t` texels, and `foot`: how much of
    the foot is a row deeper), its face in flat planes (lighter toward the
    upper left; `worn`: a pale patch worn in its middle instead, as a
    flag's is), and maybe a chipped corner, a crack, a few pits. `t` is 2
    for stone drawn at twice the texels a metre. `grit`: how much grain
    its face takes (more on a floor, seen aslant and so mostly far off)."""
    rng = s.rng
    fw, fh = w - t, h - t
    # The joint: its bed below, its end to the right.
    for k in range(t):
        for x in range(w):
            s.cut(x0 + x, y0 + fh + k, CROSS if x >= fw else JOINT)
        for y in range(fh):
            s.cut(x0 + fw + k, y0 + y)
    # The face's planes: -1, 0 or +1 about the stone's own value, in a
    # few large shapes.
    n = smooth(rng, fw, fh, 10 * t) * 0.75 + smooth(rng, fw, fh, 4 * t) * 0.25
    v, u = np.mgrid[0:fh, 0:fw]
    u, v = u / max(fw - 1, 1), v / max(fh - 1, 1)
    if worn > 0:
        # Worn pale toward its middle, left dark round its rim.
        rim = np.minimum(np.minimum(u, 1 - u) * fw, np.minimum(v, 1 - v) * fh) / (0.5 * min(fw, fh))
        lean = (rim - 0.5) * 1.6 * worn
    else:
        # Lighter in its upper part, darker toward its foot: nearly every
        # block has both planes, their edge a ragged level line.
        lean = ((1 - u) * 0.4 + (1 - v) * 1.6 - 1) * 1.0
    field = (n * 0.7 + lean) * planes
    face = settle(settle(np.where(field > 0.36, 1, np.where(field < -0.4, -1, 0))))
    tone = base + face
    # The arris: the top rows, and under them one more in runs; the left
    # end likewise. The foot: the last rows, and over them one more in
    # runs.

    def runs(length: int, share: float) -> np.ndarray:
        """Which texels along an edge take its extra row: whole runs of
        them, never one alone."""
        on = smooth(rng, max(length, 2), 1, 5 * t)[0, :length] > 1 - 2 * share
        return on & (np.roll(on, 1) | np.roll(on, -1))

    top2, foot2 = runs(fw, 0.5), runs(fw, foot)
    left2 = runs(fh, 0.3)
    for x in range(fw):
        for k in range(t):
            tone[k, x] = base + arris - k
            tone[fh - 1 - k, x] = base - 2 + (k + 1) // 2
        if top2[x] and fh > 8 * t:
            tone[t, x] = base + arris - 2
        if foot2[x] and fh > 8 * t:
            tone[fh - 1 - t, x] = min(tone[fh - 1 - t, x], base - 1)
    for y in range(t, fh):
        for k in range(t):
            tone[y, k] = base + arris - 1 - k if y < fh - t else base - 1
            tone[y, fw - 1 - k] = base - 2 + k
        if left2[y] and t < y < fh - 1 - t and fw > 8 * t:
            tone[y, t] = max(tone[y, t], base + 1)
    for k in range(t):
        tone[0 : t - k, fw - 1 - k] = base
    for y in range(fh):
        for x in range(fw):
            s.put(x0 + x, y0 + y, tone[y, x])
    # Its grain: speckle, pits and mottle over its face, sparse on its
    # arrises and foot (`stone_grain`). Drawn at twice the texels, its grain
    # is as fine as its texels: a member is often the nearest thing in view,
    # drawn large, where a grain two texels square reads as a mosaic.
    s.grain(x0, y0, *grain.face(s.grng, fh, fw, rim=t, amount=grit))
    if t > 1:
        # Drawn finer, a stone has more on it: its corners are rounded by
        # a texel, tool marks run across its face in short level strokes.
        for cx, cy in ((0, 0), (fw - 1, 0), (0, fh - 1), (fw - 1, fh - 1)):
            s.cut(x0 + cx, y0 + cy)
        for _ in range(int(rng.integers(5, 10))):
            x, y = int(rng.integers(4, max(fw - 12, 5))), int(rng.integers(5, max(fh - 6, 6)))
            for i in range(int(rng.integers(3, 8))):
                if x + i < fw - 3:
                    s.put(x0 + x + i, y0 + y, s.get(x0 + x + i, y0 + y) - 1)
                    s.put(x0 + x + i, y0 + y + 1, s.get(x0 + x + i, y0 + y + 1) + 1)
    # Rounded corners: the joint takes a corner texel.
    if rng.random() < 0.55:
        s.cut(x0, y0)
        s.put(x0 + 1, y0 + 1, base + arris)
    if rng.random() < 0.45:
        s.cut(x0 + fw - 1, y0 + fh - 1)
    if rng.random() < 0.3:
        s.cut(x0 + fw - 1, y0)
    if rng.random() < 0.3:
        s.cut(x0, y0 + fh - 1)
    # A chip out of an edge or a corner: the joint bites into the stone,
    # and the break below it catches the light.
    if rng.random() < chip and fw > 14 and fh > 10:
        if rng.random() < 0.5:
            # Off the top edge.
            cx = int(rng.integers(3, fw - 6 * t))
            wide = int(rng.integers(3, 6)) * t
            for i in range(wide):
                s.cut(x0 + cx + i, y0)
                if 0 < i < wide - 1 and wide > 3 and rng.random() < 0.6:
                    s.cut(x0 + cx + i, y0 + 1)
                    s.put(x0 + cx + i, y0 + 2, base + arris)
                else:
                    s.put(x0 + cx + i, y0 + 1, base + arris)
        else:
            # A corner knocked off: the lower right or the upper right.
            lower = rng.random() < 0.6
            size = int(rng.integers(2, 5)) * t
            for i in range(size):
                for j in range(size - i):
                    x = x0 + fw - 1 - i
                    y = y0 + fh - 1 - j if lower else y0 + j
                    s.cut(x, y)
            for i in range(size + 1):
                x = x0 + fw - 1 - i
                y = y0 + fh - 1 - (size - i) if lower else y0 + (size - i)
                if x0 < x and y0 < y < y0 + fh - 1:
                    s.put(x, y, base - 2 if lower else base + arris - 1)
    # Pits: a dark texel with a lit one under it and to its right.
    for _ in range(int(rng.integers(0, pits + 1)) * t):
        if fw < 10 or fh < 10:
            break
        x, y = int(rng.integers(3, fw - 4)), int(rng.integers(3, fh - 4))
        s.put(x0 + x, y0 + y, base - 2)
        if rng.random() < 0.5:
            s.put(x0 + x + 1, y0 + y, base - 2)
        s.put(x0 + x + 1, y0 + y + 1, base + 1)
    # A crack: a dark line wandering in from an edge, lit along one side.
    if rng.random() < crack and fw > 16 and fh > 12:
        x, y = int(rng.integers(4, fw - 4)), 1
        dx = int(rng.choice([-1, 1]))
        length = int(rng.integers(fh // 2, fh - 2))
        for _ in range(length):
            if not (1 < x < fw - 2 and y < fh - 2):
                break
            s.put(x0 + x, y0 + y, 2)
            if s.get(x0 + x + 1, y0 + y) > 2 and rng.random() < 0.7:
                s.put(x0 + x + 1, y0 + y, base + 1)
            step = rng.random()
            if step < 0.45:
                y += 1
            elif step < 0.8:
                x, y = x + dx, y + 1
            else:
                x += dx


def lay(rng: np.random.Generator, width: int, lo: int, hi: int, avoid: list[int], clear: int = 6) -> list[int]:
    """Where one course's end joints fall along `width` texels (the first
    at a random start): stones `lo` to `hi` long, no end joint within
    `clear` of one in `avoid` (the course above's)."""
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


def courses(
    s: Sheet,
    heights: tuple[int, ...],
    lo: int,
    hi: int,
    values: tuple[tuple[int, float], ...],
    **how,
) -> None:
    """Lay the sheet in courses of the given heights from its top, each of
    stones `lo` to `hi` long, of the given values (tone, share)."""
    assert sum(heights) == s.h, (sum(heights), s.h)
    tones = [v for v, _ in values]
    shares = np.array([p for _, p in values])
    shares = shares / shares.sum()
    # The last course's joints must clear the first's (it lies above it
    # where the sheet repeats): lay the first, then the rest, and the last
    # against both its neighbours.
    laid: list[list[int]] = []
    for i in range(len(heights)):
        avoid = list(laid[-1]) if laid else []
        if i == len(heights) - 1 and len(heights) > 1:
            avoid += laid[0]
        laid.append(lay(s.rng, s.w, lo, hi, avoid))
    y = 0
    for h, ends in zip(heights, laid):
        ends = sorted(ends)
        last = None
        for i, e in enumerate(ends):
            nxt = ends[(i + 1) % len(ends)]
            w = (nxt - e - 1) % s.w + 1
            # A stone is seldom its neighbour's value.
            for _ in range(3):
                base = int(s.rng.choice(tones, p=shares))
                if base != last:
                    break
            last = base
            stone(s, e + 1, y, w, h, base, **how)
        y += h


def damp(s: Sheet, count: int, longest: int) -> None:
    """Streaks of damp running down from under a joint: a tone darker, two
    to four texels wide, narrowing to their ends."""
    rng = s.rng
    for _ in range(count):
        x, y = int(rng.integers(0, s.w)), int(rng.integers(0, s.h))
        # Start just under a bed joint.
        for _ in range(s.h):
            if s.is_joint(x, y) and s.is_joint(x + 1, y) and not s.is_joint(x, y + 1):
                break
            y += 1
        else:
            continue
        wide = int(rng.integers(2, 5))
        length = int(rng.integers(longest // 3, longest + 1))
        for i in range(1, length):
            left = 1 if i > length * 0.6 and wide > 2 else 0
            right = wide - (1 if i > length * 0.8 else 0)
            for j in range(left, max(right, left + 1)):
                if not s.is_joint(x + j, y + i) and s.get(x + j, y + i) > 2:
                    s.put(x + j, y + i, s.get(x + j, y + i) - 1)


def wall_sheet() -> Sheet:
    """Coursed ashlar: five courses to the metre (`COURSES`), two metres of
    it, its stones of the values in `WALL_VALUES`."""
    s = Sheet(2 * PX, PX, 1407)
    courses(s, COURSES, 26, 60, WALL_VALUES, foot=0.75, grit=WALL_GRIT)
    damp(s, 9, 30)
    return s


def ground() -> np.ndarray:
    """Flagstones, two metres square: eight uneven rows of slabs that
    differ in value, worn pale in their middles."""
    s = Sheet(2 * PX, 2 * PX, 2203)
    courses(
        s,
        (34, 30, 36, 28, 34, 30, 36, 28),
        26,
        58,
        ((3, 0.1), (4, 0.2), (5, 0.26), (6, 0.22), (7, 0.14), (8, 0.08)),
        worn=1.0,
        foot=0.9,
        crack=0.34,
        chip=0.7,
        pits=5,
        grit=GROUND_GRIT,
    )
    # A share of its grain a step deeper (`GROUND_DEEPER`), drawn on the
    # grain's own generator after the rest: the stones and their marks lie
    # where they did.
    deeper = s.grng.random(s.gv.shape) < GROUND_DEEPER
    s.gv = np.where(deeper, np.clip(2 * s.gv, -5, 3), s.gv)
    return s.pixels()


def dressed() -> np.ndarray:
    """Dressed stone for the trims and the members, a metre square at 256
    texels a metre (twice the walls': a pilaster or a door frame is often
    the nearest thing in view, drawn large): five courses of blocks, each
    about a quarter of a metre long, with tool marks across their faces.
    The course that ends just under V 0.5 (its bed joint is the rows from
    the sheet's middle down) is the one a member shows: clear of every bed
    joint for a fifth of a metre up from there, so along a pilaster or a
    skirting only the blocks' end joints cross (a pilaster is drums, a rib
    voussoirs); a rib's taller face shows the course above too, a second
    ring."""
    n = 2 * PX
    s = Sheet(n, n, 3301)
    rng = s.rng
    # Each course's first row and its height: the member's own ends on
    # the sheet's middle rows (its joint), and the last wraps round the
    # sheet's edge.
    laid: list[int] = []
    first: list[int] = []
    rows = ((26, 52), (78, 52), (130, 52), (182, 52), (234, 48))
    for i, (y, h) in enumerate(rows):
        avoid = laid + (first if i == len(rows) - 1 else [])
        ends = sorted(lay(rng, n, 54, 78, avoid, 10))
        laid = ends
        first = first or ends
        for j, e in enumerate(ends):
            w = (ends[(j + 1) % len(ends)] - e - 1) % n + 1
            stone(s, e + 2, y, w, h, int(rng.choice([5, 6, 6, 7])), crack=0.15, chip=0.5, pits=2, planes=0.8, t=2, grit=MEMBER_GRIT)
    band = int(MEMBER_BAND * n)
    assert s.joint[band].all() and not s.joint[band - 50 : band].all(1).any()
    return s.pixels()


def ring(yy: np.ndarray, xx: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """The stairs' arch: which texels are its doorway, its ring of stones,
    and how far across the ring each is (0 at the doorway's edge)."""
    cx, spring, radius, ring_w = 64.0, 60.0, 40.0, 13.0
    d = np.hypot(xx - cx, yy - spring)
    inside = (np.abs(xx - cx) < radius) & ((yy > spring) | (d < radius))
    outer = (np.abs(xx - cx) < radius + ring_w) & ((yy > spring) | (d < radius + ring_w))
    across = np.where(yy <= spring, d - radius, np.abs(xx - cx) - radius)
    return inside, outer & ~inside, across


def arch(wall_px: np.ndarray) -> np.ndarray:
    """The stairs' arch, one 128 px tile of the wall (uint8): a black
    doorway ringed by dressed stones, four blocks up each jamb and eleven
    voussoirs over the top, a taller keystone among them: each its own
    value, lit along the edge toward the upper left and shaded along the
    other, a dark joint between, a dark reveal round the opening."""
    s = PX
    out = wall_px.copy()
    yy, xx = np.mgrid[0:s, 0:s] + 0.5
    inside, stones, across = ring(yy, xx)
    cx, spring, radius, ring_w = 64.0, 60.0, 40.0, 13.0
    jambs, voussoirs = 4, 11
    ang = np.arctan2(yy - spring, xx - cx)
    over = yy <= spring
    turn = (ang + np.pi) / np.pi * voussoirs
    climb = (s - yy) / (s - spring) * jambs
    which = np.where(
        over,
        jambs + np.clip(turn.astype(int), 0, voussoirs - 1),
        np.where(xx < cx, np.clip(climb.astype(int), 0, jambs - 1), jambs + voussoirs + np.clip(climb.astype(int), 0, jambs - 1)),
    )
    # How far along its stone each texel is, in texels, from either end.
    length = np.where(over, np.pi * (radius + across) / voussoirs, (s - spring) / jambs)
    along = np.where(over, turn % 1.0, climb % 1.0) * length
    rng = np.random.default_rng(4409)
    tone = np.zeros((s, s), dtype=np.int64)
    key = jambs + voussoirs // 2
    for i in range(2 * jambs + voussoirs):
        base = 8 if i == key else int(rng.choice([6, 6, 7, 7, 5]))
        tone[which == i] = base
    base = tone.copy()
    # The keystone stands taller than the ring.
    keystone = (which == key) & over
    # Lit toward the upper left: a voussoir's outer edge on the left half
    # and over the top, a jamb block's top; shaded on the edge away.
    outer_edge = across > ring_w - 1.5
    inner_edge = across < 1.5
    left = xx < cx
    tone = np.where(outer_edge & (over | left), base + 2, tone)
    tone = np.where(outer_edge & ~(over | left), base - 2, tone)
    # Each stone's first texel along it is lit, its last shaded (the
    # light runs round the ring from the left).
    first = along < 2.0
    last = along > length - 2.0
    # On the jambs `along` climbs: the top of a block is its last texel.
    tone = np.where(~over & last & ~outer_edge, base + 2, tone)
    tone = np.where(~over & first & ~outer_edge, base - 2, tone)
    tone = np.where(over & first & ~outer_edge & (xx < cx + 20), base + 1, tone)
    tone = np.where(over & last & ~outer_edge, base - 1, tone)
    # The reveal: the ring's inner edge turns into the dark of the doorway.
    tone = np.where(inner_edge, 3, tone)
    # Joints between the stones.
    joint = (along < 1.0) & ~((~over) & (climb.astype(int) == 0) & (along < 1.0) & (yy > s - 1.5))
    tone = np.where(joint, JOINT, tone)
    # A few pits and a chipped voussoir.
    for _ in range(26):
        x, y = int(rng.integers(8, s - 8)), int(rng.integers(6, s - 6))
        if stones[y, x] and stones[y + 1, x + 1] and 3 < across[y, x] < ring_w - 3 and tone[y, x] == base[y, x]:
            tone[y, x] = base[y, x] - 2
            tone[y + 1, x + 1] = base[y, x] + 1
    # The grain: each stone its own over its face, a sparse one on its
    # edges (lit, shaded, the reveal), none in its joints.
    grng = np.random.default_rng([4409, 1])
    gv, gh = grain.edge(grng, s, s)
    face = stones & ~joint & ~outer_edge & ~inner_edge & ~first & ~last
    for i in range(2 * jambs + voussoirs):
        ys, xs = np.nonzero(face & (which == i))
        if len(ys):
            v, c = grain.block(grng, ys.max() - ys.min() + 1, xs.max() - xs.min() + 1)
            gv[ys, xs] = v[ys - ys.min(), xs - xs.min()]
            gh[ys, xs] = c[ys - ys.min(), xs - xs.min()]
    # A dark line round the ring where it meets the wall.
    edge = stones & ~np.roll(stones | inside, 1, 0) | stones & ~np.roll(stones | inside, -1, 1)
    ringed = colours(tone, gv, gh, joint)
    out[stones] = ringed[stones]
    # The wall just outside the ring, below and to the right of it, is in
    # its shade.
    shade = ~(stones | inside) & (np.roll(stones, 1, 1) | np.roll(stones, 1, 0))
    out[shade] = RAMP[2]
    del edge, keystone
    # The doorway: black (`level.rs` cuts it out; this is what shows if
    # it is ever drawn whole).
    out[inside] = RAMP[0]
    return out


def vault() -> np.ndarray:
    """Four bays of a ribbed vault, two cells square, one bay to a cell:
    a moulded rib along each edge of a cell (half of it in this cell, half
    in the next) and one across each diagonal, a carved boss where the
    diagonals meet, and between the ribs four webs of small stones coursed
    along their ridges (north and south webs run north to south, east and
    west ones east to west, so the courses meet in chevrons along each
    diagonal rib): the webs darker than the ribs, the east and west webs a
    tone under the others, and every web a tone darker again beside a
    rib, in its shade."""
    out = Sheet(2 * PX, 2 * PX, 5501)
    rng = out.rng
    n = PX
    edge_half = 5
    diag_half = 4.6
    boss_r = 11.5
    for by in range(2):
        for bx in range(2):
            t = np.zeros((n, n), dtype=np.int64)
            yy, xx = np.mgrid[0:n, 0:n]
            # Texel centres about the bay's middle.
            px, py = xx + 0.5 - n / 2, yy + 0.5 - n / 2
            d1 = (px - py) / math.sqrt(2)  # across the main diagonal
            d2 = (px + py) / math.sqrt(2)  # across the other
            north = (py < -np.abs(px))
            south = (py > np.abs(px))
            west = (px < -np.abs(py))
            ns = north | south
            # The webs: strips eight texels wide along the ridge, of
            # stones 14 to 24 long, each its own value.
            web = np.zeros((n, n), dtype=np.int64)
            jt = np.zeros((n, n), dtype=bool)
            # Which web stone each texel is, for its grain.
            wid = np.full((n, n), -1, dtype=np.int64)
            stones = 0
            strip_w = 8
            for strip in range(n // strip_w):
                for upright in (True, False):
                    # A strip of the north and south webs runs north to
                    # south (it is a column); of the east and west, a row.
                    pos = -int(rng.integers(0, 12))
                    while pos < n:
                        length = int(rng.integers(14, 25))
                        base = int(rng.choice([3, 4, 4, 5])) - (0 if upright else 1)
                        stones += 1
                        for i in range(max(pos, 0), min(pos + length, n)):
                            for j in range(strip * strip_w, (strip + 1) * strip_w):
                                y, x = (i, j) if upright else (j, i)
                                if ns[y, x] != upright:
                                    continue
                                a, b = i - pos, j - strip * strip_w
                                # Along the strip: its joint is its last
                                # texel; across it, the strip's last.
                                end = i == pos + length - 1
                                side = b == strip_w - 1
                                wid[y, x] = stones
                                if end or side:
                                    jt[y, x] = True
                                    web[y, x] = 2 if not (end and side) else 1
                                elif (a == 0 and upright) or (b == 0 and not upright):
                                    # Lit from the upper left: a column's
                                    # top end, a row's upper side.
                                    web[y, x] = base + 1
                                elif (b == 0 and upright) or (a == 0 and not upright):
                                    web[y, x] = base + 1 if upright else base
                                else:
                                    web[y, x] = base
                        pos += length
            t[:] = web
            # In a rib's shade: the texels of a web within three of one.
            to_edge = np.minimum(np.minimum(xx, n - 1 - xx), np.minimum(yy, n - 1 - yy)) - edge_half
            to_diag = np.minimum(np.abs(d1), np.abs(d2)) - diag_half
            to_boss = np.hypot(px, py) - boss_r
            shade = (np.minimum(np.minimum(to_edge, to_diag), to_boss) < 3) & ~jt
            # Only on the side away from the light: below and to the
            # right of a rib (the upper left of each web is lit).
            lee = shade & (
                ((yy < edge_half + 3) | (xx < edge_half + 3))
                | ((d2 > 0) & (np.abs(d2) - diag_half < 3))
                | ((d1 < 0) & (np.abs(d1) - diag_half < 3) & (np.abs(d2) > diag_half + 2))
                | ((to_boss < 3) & (d2 > 0))
            )
            t = np.where(lee, np.maximum(t - 1, 2), t)
            webs = t.copy()
            # A few stones of the webs darker with damp, one or two paler.
            # The ribs along the cell's edges: half a moulding each (the
            # other half is the next bay's). Lit on the half that faces
            # up and left: the one below a northern edge... each bay's
            # top and left halves are the shaded far side of a rib, its
            # bottom and right halves the lit near side.
            rib = 6
            for k in range(edge_half):
                # k: 0 at the cell's edge (the rib's crown), 4 at its foot.
                near = (rib + 2, rib + 1, rib + 1, rib, JOINT)[k]  # bottom/right: lit
                far = (rib + 1, rib, rib - 1, rib - 2, JOINT)[k]  # top/left: shaded
                t[k, :] = far
                t[:, k] = np.where(np.arange(n) >= k, far, t[:, k])
                t[n - 1 - k, :] = np.where((np.arange(n) >= k) | True, near, t[n - 1 - k, :])
                t[:, n - 1 - k] = near
            # Mitres at the corners: the top row's half over the left
            # column's, the lit halves over the shaded.
            for k in range(edge_half):
                far = (rib + 1, rib, rib - 1, rib - 2, JOINT)[k]
                t[k, k:] = np.where(np.arange(k, n) < n - k, far, t[k, k:])
                t[k:, k] = np.where(np.arange(k, n) < n - k, far, t[k:, k])
            # Their joints: across the rib every 16 texels.
            for at in range(int(rng.integers(4, 12)), n, 16):
                for k in range(edge_half - 1):
                    for line in (t[k, :], t[n - 1 - k, :], t[:, k], t[:, n - 1 - k]):
                        if edge_half + 4 < at < n - edge_half - 4:
                            line[at] = 2
            # The diagonal ribs: a round moulding, lit on its upper or
            # left flank. The second (from the upper right to the lower
            # left) lies under the first where they cross: the boss hides
            # it.
            for d, along, lit_side in ((d2, d1, -1.0), (d1, d2, 1.0)):
                on = np.abs(d) < diag_half
                side = d * lit_side
                prof = np.where(
                    np.abs(d) > diag_half - 1.0,
                    JOINT,
                    np.where(side > 1.8, rib + 2, np.where(side > 0.2, rib + 1, np.where(side > -1.6, rib, rib - 2))),
                )
                # Joints across it every 15 texels along.
                cut = (np.floor(along / 15.0) != np.floor((along + 1.0) / 15.0)) & (np.abs(d) < diag_half - 1.0)
                prof = np.where(cut, 2, prof)
                t = np.where(on, prof, t)
            # The boss: a carved round, a dark ring cut in it, lit on its
            # upper left, with four leaves about a bead.
            r = np.hypot(px, py)
            toward = (-px - py) / math.sqrt(2) / np.maximum(r, 1e-6)
            boss = np.where(
                r > boss_r - 1.0,
                JOINT,
                np.where(
                    r > boss_r - 3.2,
                    np.where(toward > 0.3, rib + 3, np.where(toward > -0.4, rib + 1, rib - 1)),
                    np.where(
                        r > boss_r - 4.4,
                        2,
                        np.where(
                            (np.abs(px) < 1.1) | (np.abs(py) < 1.1),
                            np.where(r < 2.2, rib + 4, 3),
                            np.where(toward > 0.0, rib + 2, rib),
                        ),
                    ),
                ),
            )
            t = np.where(r < boss_r, boss, t)
            del west
            # The grain: each web stone its own; the ribs and the boss a
            # moulding's sparse grain, so their profiles stay crisp.
            gv, gh = grain.edge(out.grng, n, n)
            on_web = (t == webs) & (wid >= 0) & ~jt
            for k in np.unique(wid[on_web]):
                ys, xs = np.nonzero(on_web & (wid == k))
                y0, x0 = ys.min(), xs.min()
                v, c = grain.block(out.grng, ys.max() - y0 + 1, xs.max() - x0 + 1, scale=2)
                gv[ys, xs] = v[ys - y0, xs - x0]
                gh[ys, xs] = c[ys - y0, xs - x0]
            out.t[by * n : (by + 1) * n, bx * n : (bx + 1) * n] = t
            out.gv[by * n : (by + 1) * n, bx * n : (bx + 1) * n] = gv
            out.gh[by * n : (by + 1) * n, bx * n : (bx + 1) * n] = gh
    return out.pixels()


def incise(s: Sheet, cut: np.ndarray, field: np.ndarray, deep: int) -> None:
    """Cut the texels of `cut` (a mask over the sheet) into the stone, as
    a chisel cuts a line, lit from the upper left: in the cut, a texel the
    stone overhangs above or to its left is in its shade, `deep` tones
    under the stone of `field` (its tones before the cut), the rest a tone
    lighter; outside it, the cut's lower and right lips catch the light."""
    h, w = cut.shape
    up = np.zeros_like(cut)
    up[1:] = cut[:-1]
    left = np.zeros_like(cut)
    left[:, 1:] = cut[:, :-1]
    for y, x in zip(*np.nonzero(cut)):
        shaded = not up[y, x] or not left[y, x]
        s.put(x, y, field[y, x] - deep if shaded else field[y, x] - deep + 1)
    lip = (up | left) & ~cut
    for y, x in zip(*np.nonzero(lip)):
        if 0 < y < h - 1 and 0 < x < w - 1:
            s.put(x, y, field[y, x] + 1)
    # A cut is crisp: no grain in it or on its lips.
    s.plain(cut | lip)


def ledger(wall_s: Sheet) -> np.ndarray:
    """The wall's painting, both its cells, with a ledger stone set into
    each (`detail.png`): the wall's own two metres, so its courses and its
    stones run on from the faces either side whichever cell of the painting
    a face shows (a ledger face steps through it as the wall's faces do),
    each cell's middle three courses cut about one slab of the same stone
    that fills them, joint for joint (`LEDGER`). The courses keep the
    wall's own stones and perpends: only where a stone crosses the slab's
    edge is it cut there, its new end shaded as a stone's end is. The slab,
    its arrises and joints the wall's: a raised border round a field sunk a
    little into it, the border's inner edge in shade along the top and
    left, where it overhangs the light, and catching it along the bottom
    and right; a plain cross cut in the field's head, and under it lines of
    an inscription worn past reading, fainter where feet and hands have
    worn the middle smooth. No emblem: age and wear say what it is. Every
    texel one of the wall's tones."""
    W = 2 * PX
    s = Sheet(W, PX, 6607)
    s.t[:] = wall_s.t
    s.joint[:] = wall_s.joint
    s.gv[:] = wall_s.gv
    s.gh[:] = wall_s.gh
    rng = s.rng
    lx0, y0, lx1, y1 = LEDGER
    assert y0 == COURSES[0] - 1 and y1 == sum(COURSES[:4]) - 1, "the slab fills the middle courses"
    for cell in range(2):
        x0, x1 = lx0 + cell * PX, lx1 + cell * PX
        # The wall's stones that cross the slab's edges, cut there: the
        # piece outside keeps its stone, its new end in a stone's shade (the
        # one to the left) or catching the light (the one to the right). A
        # perpend that falls a few texels outside the slab would leave a
        # sliver of stone beside it, which no mason lays: the stone beyond
        # that perpend runs on up to the slab instead.
        for yy in range(y0 + 1, y1):
            if s.joint[yy, x0 - 8 : x1 + 8].all():
                continue  # a bed joint, which runs on past the slab
            for edge, way in ((x0, -1), (x1, 1)):
                for k in range(1, 5):
                    if s.is_joint(edge + way * k, yy):
                        beyond = edge + way * (k + 1)
                        for j in range(1, k + 1):
                            xx = (edge + way * j) % s.w
                            s.t[yy, xx] = s.get(beyond, yy)
                            s.gv[yy, xx] = s.gv[yy, beyond % s.w]
                            s.gh[yy, xx] = s.gh[yy, beyond % s.w]
                            s.joint[yy, xx] = False
                        break
            if not s.is_joint(x0 - 1, yy) and not s.is_joint(x0 - 2, yy):
                s.put(x0 - 1, yy, s.get(x0 - 1, yy) - 1)
            if not s.is_joint(x1 + 1, yy) and not s.is_joint(x1 + 2, yy):
                s.put(x1 + 1, yy, s.get(x1 + 1, yy) + 1)
            s.cut(x0, yy)
        # The slab: one stone, flatter than the wall's, chipped and cracked.
        base = LEDGER_TONE
        stone(s, x0 + 1, y0 + 1, x1 - x0, y1 - y0, base, planes=0.55, crack=0.6, chip=0.8, pits=3)
        # Its face (inside its arrises), and the field inside the border.
        fx0, fy0, fx1, fy1 = x0 + 1, y0 + 1, x1 - 2, y1 - 2
        b = LEDGER_BORDER
        X0, Y0, X1, Y1 = fx0 + b, fy0 + b, fx1 - b, fy1 - b
        face = s.t.copy()
        # The field is sunk: a tone under the border, and its own wear.
        for yy in range(Y0, Y1 + 1):
            for xx in range(X0, X1 + 1):
                s.put(xx, yy, face[yy, xx] - 1)
        field = s.t.copy()
        # The border's inner edge: shaded where it overhangs the light (its
        # top and left), its shadow falling on the field below them in
        # runs; lit along its bottom and right, where it faces the light.
        shadow = smooth(rng, X1 - X0 + 1, Y1 - Y0 + 1, 6) > -0.2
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
        s.put(X1, Y1, base)
        # The border's inner edge is a cut line: crisp, no grain on it.
        edge = np.zeros((PX, W), dtype=bool)
        edge[Y0 : Y0 + 2, X0 : X1 + 1] = True
        edge[Y0 : Y1 + 1, X0 : X0 + 2] = True
        edge[Y1, X0 : X1 + 1] = True
        edge[Y0 : Y1 + 1, X1] = True
        s.plain(edge)
        field = s.t.copy()
        cut = np.zeros((PX, W), dtype=bool)
        # A plain cross in the head of the field.
        cx = (X0 + X1) // 2
        top = Y0 + 6
        cut[top : top + 22, cx - 1 : cx + 1] = True
        cut[top + 6 : top + 8, cx - 7 : cx + 7] = True
        incise(s, cut, field, 3)
        # Lines of an inscription under it: words of short strokes, worn
        # away toward the field's middle, some strokes only a shallow
        # scratch left.
        cut[:] = False
        faint = np.zeros((PX, W), dtype=bool)
        mid_x, mid_y = (X0 + X1) / 2, (Y0 + Y1) / 2
        lines = (0.62, 0.86, 0.74, 0.8, 0.5)
        first = top + 26
        for i, share in enumerate(lines):
            ly = first + 6 * i
            if ly + 2 > Y1 - 3:
                break
            width = int((X1 - X0 - 6) * share)
            x = cx - width // 2
            end = x + width
            letters = 0
            while x < end:
                wide = int(rng.choice([1, 2, 2, 2, 3]))
                tall = 3 if rng.random() < 0.2 else 2
                # Worn: the nearer the middle of the field, the likelier a
                # stroke is gone, or only a scratch.
                near = 1.0 - min(1.0, math.hypot((x - mid_x) / (X1 - X0), (ly - mid_y) / (Y1 - Y0)) * 2.2)
                r = rng.random()
                if r > 0.3 + 0.45 * near:
                    rows = slice(ly - (tall - 2), ly + 2)
                    if r < 0.42 + 0.45 * near:
                        faint[rows, x : x + wide] = True
                    else:
                        cut[rows, x : x + wide] = True
                x += wide + 1
                letters += 1
                if letters >= int(rng.integers(3, 7)):
                    x += 2
                    letters = 0
        incise(s, cut, field, 2)
        for yy, xx in zip(*np.nonzero(faint)):
            s.put(xx, yy, field[yy, xx] - 1)
        s.plain(faint)
    # Every texel one of the wall's own colours (`level.rs` checks it): where
    # the slab's grain makes one the wall has nowhere, that texel drops its
    # grain's value, and then if need be its hue.
    own = {tuple(c) for c in wall_s.pixels().reshape(-1, 3)}

    def strays() -> np.ndarray:
        return np.array([[tuple(c) not in own for c in row] for row in s.pixels()])

    for plane in (s.gv, s.gh):
        plane[strays()] = 0
    assert not strays().any(), "a colour not the wall's"
    return s.pixels()


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    stone_wall = wall_sheet()
    out = {
        "wall": stone_wall.pixels(),
        "ground": ground(),
        "ceiling": vault(),
        "structure": dressed(),
        "detail": ledger(stone_wall),
    }
    # The stairs' arch: the first metre of the wall, its doorway ringed.
    out["arch"] = arch(out["wall"][:, :PX])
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
