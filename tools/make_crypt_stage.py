#!/usr/bin/env python3
"""The crypt's own stone: reduce its painted swatches to the textures the
game embeds.

    python3 tools/make_crypt_stage.py [--preview DIR]

The crypt is built of four surfaces painted for it (tools/paint.py; each
painting's prompt and provenance is kept beside it under art/generated/):

    stage-crypt-wall      coursed ashlar: four courses of blocks, relaid
                          here as five courses to the metre
    stage-crypt-floor2    two metres square of small bevelled flagstones,
                          seven rows of them (stage-crypt-floor, the first
                          floor, of slabs a metre across, is kept beside it
                          but no longer used: at the game's size its slabs
                          were blank planes)
    stage-crypt-ceiling   two metres square of vault stones, eight courses
    stage-crypt-slab      a carved grave slab, a skull over crossed bones:
                          set into a few walls and floors

and of one drawn here in the wall's colours (`dressed`): the dressed stone
its trims, ribs, pilasters and posts are cut from. This writes, under
crates/zrpg/assets/stages/crypt-catacombs/:

    wall.png       256 x 128   repeats every two cells along a wall
    ground.png     256 x 256   repeats every two cells both ways
    ceiling.png    256 x 256   likewise
    structure.png  128 x 128   the dressed stone
    detail.png     128 x 128   the grave slab
    arch.png       128 x 128   the stairs' arch: the new wall, its doorway
                               ringed by voussoirs drawn here

The wall is relaid (`relay`): the painting's blocks are a third of a metre
high at 128 px a metre, three courses to a wall, and at the game's 320 x 240
so few and so large that a wall is mostly the inside of a block. Its four
courses are cut apart at their joints, and five courses a metre are laid
from runs of their blocks (each run cut at the blocks' own end joints, a
metre long or as near as its blocks allow, then fitted), each course
shifted so that no end joint stands over another: the painter's blocks,
at the size a mason would lay them.

Each painting is cropped to whole courses (so that it wraps on a joint of
one joint's width), reduced with a box filter to 128 px a metre, and graded:
the paintings come out a little more violet than the place, so chroma is
drawn in slightly; stone is set off from stone (each stone's own value is
pushed further from the middle one, its brush marks left as they are: a
wall or a vault is blocks that differ, not one grey); and the joints are
cut: deepened, with a lit edge on the stone below and to the right of each
(the light falls from the upper left) and a shaded one above and to the
left, a texel wide, hard on the wall and the vault, lightly on the flags
and the slab (which were painted with their bevels), so that at the game's
320 x 240 every block still has an edge. Then all four are painted from one
palette of PALETTE colours, any texel left alone joining its neighbours: no
speckle, nothing that crawls as you walk.

The output is deterministic: a second run changes nothing. Requires NumPy
and Pillow. The table in crates/zrpg/src/stage_kits.rs is written by
tools/make_stage_kits.py, which knows this stage's files are made here.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_stage_kits as kits  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ART = ROOT / "art/generated"
OUT = ROOT / "crates/zrpg/assets/stages/crypt-catacombs"
# Texels per metre (a cell is a metre).
PX = 128

# The paintings: file, the rows kept (whole courses, wrapping on one joint),
# and the size they are reduced to.
SOURCES = {
    "wall": ("stage-crypt-wall/stage-crypt-wall-20261114-150945-1.png", (5, 1000), (2 * PX, PX)),
    "ground": ("stage-crypt-floor2/stage-crypt-floor2-20261114-165840-1.png", (3, 1012), (2 * PX, 2 * PX)),
    "ceiling": ("stage-crypt-ceiling/stage-crypt-ceiling-20261114-150945-1.png", (3, 1021), (2 * PX, 2 * PX)),
    "detail": ("stage-crypt-slab/stage-crypt-slab-20261114-165840-1.png", (0, 1024), (PX, PX)),
}
# The wall as relaid: the painting's courses lie between these rows (the
# middles of its bed joints); each course of the wall is two runs of blocks,
# (painting's course, which of its end joints the run starts at), each run
# RUN painting pixels long or as near as its blocks allow; the courses'
# heights in texels; and how far each is shifted along the wall.
BEDS = (5, 250, 498, 743, 1000)
# An end joint is a column of a course this much darker (luma, 0 to 255)
# than the mean of the columns this far to either side.
JOINT_DARKER = 28
JOINT_AROUND = 30
# A run of blocks starts this many painting pixels before its first end
# joint's middle: the whole joint comes with it.
JOINT_BEFORE = 6
RUN = 1240
COURSES = (
    ((0, 0), (2, 2)),
    ((1, 2), (3, 2)),
    ((2, 0), (0, 3)),
    ((3, 1), (1, 0)),
    ((0, 2), (1, 3)),
)
COURSE_HEIGHTS = (26, 25, 26, 25, 26)
COURSE_SHIFTS = (0, 53, 108, 27, 81)
# One palette for the four painted surfaces.
PALETTE = 32
# How much of its painted chroma each surface keeps (OKLab), how much
# further each stone's own value is pushed from the middle one, a gain in
# linear light, and whether its joints are widened by a texel (none now:
# the flags were painted with joints wide enough to hold at a slant).
# Last, how strongly its joints' edges are cut (LIT and SHADED, scaled):
# the wall's and the vault's are cut hard, so every block is a block with
# a lit top and a shaded foot; the flags and the slab were painted with
# their bevels and need little more.
GRADE = {
    "wall": (0.95, 1.75, 1.0, False, 1.5),
    "ground": (0.95, 1.25, 0.9, False, 0.5),
    "ceiling": (0.9, 1.5, 0.95, False, 1.4),
    "detail": (0.95, 1.0, 1.0, False, 0.4),
}
# A stone's own value is its lightness blurred over this many texels (three
# passes of a box this wide, wrapping).
STONE = 9
# A joint is a texel this much darker (OKLab lightness) than the stone
# round it; joints are deepened to this much of their lightness.
JOINT = 0.09
JOINT_DEEP = 0.62
# The edges a joint cuts: lightness added to the first and second texel of
# the stone below it and to the first to its right (lit), and taken from
# the first above it and to its left (shaded).
LIT = (0.085, 0.035, 0.055)
SHADED = (0.05, 0.035)
# The arch's ring: blocks up each jamb, voussoirs over the top.
JAMB_STONES = 3
VOUSSOIRS = 9
# Where a painting wraps left to right, a step in value of up to SEAM_MOST
# (sRGB, 0 to 1) is eased out over this many texels either side.
SEAM = 20
SEAM_MOST = 0.2

M1 = np.array([
    [0.4122214708, 0.5363325363, 0.0514459929],
    [0.2119034982, 0.6806995451, 0.1073969566],
    [0.0883024619, 0.2817188376, 0.6299787005],
])
M2 = np.array([
    [0.2104542553, 0.7936177850, -0.0040720468],
    [1.9779984951, -2.4285922050, 0.4505937099],
    [0.0259040371, 0.7827717662, -0.8086757660],
])


def to_oklab(srgb: np.ndarray) -> np.ndarray:
    """sRGB (0 to 1) as OKLab."""
    return np.cbrt(kits.linear(srgb * 255) @ M1.T) @ M2.T


def from_oklab(lab: np.ndarray) -> np.ndarray:
    """OKLab as sRGB (0 to 1)."""
    lms = lab @ np.linalg.inv(M2).T
    return kits.to_srgb((lms**3) @ np.linalg.inv(M1).T)


def meet(a: np.ndarray, over: int = SEAM) -> np.ndarray:
    """Make a painting's left and right edges meet: where the stone that
    wraps round them is a shade lighter on one side than the other, both
    sides are eased toward the middle value over `over` texels, row by row.
    (A row where a joint stands on one edge and stone on the other is left
    alone: that is a joint, not a seam.)"""
    out = a.copy()
    step = a[:, :2].mean(1) - a[:, -2:].mean(1)
    step = (np.roll(step, 1, 0) + step + np.roll(step, -1, 0)) / 3
    step[np.abs(step).max(1) > SEAM_MOST] = 0.0
    for i in range(over):
        k = 0.5 * (1 - i / over)
        out[:, i] -= step * k
        out[:, -1 - i] += step * k
    return np.clip(out, 0.0, 1.0)


def end_joints(course: np.ndarray) -> list[int]:
    """Where a course's end joints are (the middle column of each): the
    columns much darker than the stone to either side of them, taken over
    the middle half of the course's height (a dark block is not a joint;
    a joint is narrow)."""
    h = course.shape[0]
    l = (course[h // 4 : 3 * h // 4] @ kits.LUMA).mean(0)
    n = len(l)
    around = sum(np.roll(l, d) for d in range(-JOINT_AROUND, JOINT_AROUND + 1)) / (2 * JOINT_AROUND + 1)
    dark = l < around - JOINT_DARKER
    # The course wraps: start counting from a column that is stone.
    start = int(np.argmin(dark))
    joints, run = [], []
    for i in range(n + 1):
        if i < n and dark[(start + i) % n]:
            run.append(start + i)
        elif run:
            joints.append(int(round(sum(run) / len(run))) % n)
            run = []
    # Two dark runs a few pixels apart are one joint's two edges.
    joints.sort()
    merged = [joints[0]]
    for j in joints[1:]:
        if j - merged[-1] <= JOINT_AROUND:
            merged[-1] = (merged[-1] + j) // 2
        else:
            merged.append(j)
    return merged


def relay(painting: np.ndarray) -> np.ndarray:
    """The wall's painting (uint8, its whole width) relaid as COURSES (see
    the top): two metres by one, sRGB 0 to 1."""
    strips = [painting[BEDS[i] : BEDS[i + 1]] for i in range(len(BEDS) - 1)]
    joints = [end_joints(s) for s in strips]
    width = painting.shape[1]
    rows = []
    for runs, height, shift in zip(COURSES, COURSE_HEIGHTS, COURSE_SHIFTS):
        halves = []
        for course, first in runs:
            js = joints[course]
            # A run starts just before its first joint and stops just
            # before another: each brings one whole joint with it.
            x0 = js[first % len(js)] - JOINT_BEFORE
            # The end joint that leaves the run nearest RUN long.
            ends = [(js[(first + n) % len(js)] - JOINT_BEFORE - x0 - 1) % width + 1 for n in range(1, len(js) + 1)]
            length = min(ends, key=lambda e: abs(e - RUN))
            run = np.take(strips[course], np.arange(x0, x0 + length) % width, axis=1)
            halves.append(np.asarray(Image.fromarray(run).resize((PX, height), Image.BOX), dtype=np.float64) / 255)
        rows.append(np.roll(np.concatenate(halves, axis=1), shift, axis=1))
    return np.concatenate(rows, axis=0)


def reduce(name: str) -> np.ndarray:
    """A painting cropped to its whole courses and reduced, its sides made
    to meet (sRGB, 0 to 1); the wall relaid."""
    file, (top, bottom), size = SOURCES[name]
    im = Image.open(ART / file).convert("RGB")
    if name == "wall":
        # The painting's own sides are made to meet first, at its size.
        whole = meet(np.asarray(im, dtype=np.float64) / 255, SEAM * im.width // size[0])
        laid = relay(np.round(whole * 255).astype(np.uint8))
        assert laid.shape[:2] == (size[1], size[0]), laid.shape
        return laid
    im = im.crop((0, top, im.width, bottom))
    small = np.asarray(im.resize(size, Image.BOX), dtype=np.float64) / 255
    # The slab is one stone, not a surface that repeats.
    return small if name == "detail" else meet(small)


def blurred(l: np.ndarray, width: int) -> np.ndarray:
    """Three passes of a box `width` texels wide each way, wrapping."""
    for _ in range(3):
        for axis in (0, 1):
            l = sum(np.roll(l, d, axis) for d in range(-(width // 2), width // 2 + 1)) / (2 * (width // 2) + 1)
    return l


def grade(a: np.ndarray, chroma: float, apart: float, gain: float, widen: bool, cut: float) -> np.ndarray:
    """Draw the chroma in, set stone off from stone, cut the joints and
    their edges, and scale the light."""
    lab = to_oklab(a)
    l = lab[..., 0]
    joint = l < blurred(l, 5) - JOINT
    if widen:
        # A texel more of each joint, toward the lower right: it takes the
        # joint's own darkness.
        more = (np.roll(joint, 1, 0) | np.roll(joint, 1, 1)) & ~joint
        l = np.where(more, np.minimum(l, np.minimum(np.roll(l, 1, 0), np.roll(l, 1, 1))), l)
        joint = joint | more
    # Each stone's own value: the blur of the stone alone (no joints).
    stone = blurred(np.where(joint, 0.0, l), STONE) / np.maximum(blurred((~joint).astype(float), STONE), 1e-6)
    l = l + (stone - np.median(stone)) * apart
    near = lambda dy, dx: np.roll(joint, (dy, dx), (0, 1)) & ~joint  # noqa: E731
    l = l + cut * (LIT[0] * near(1, 0) + LIT[1] * (near(2, 0) & ~near(1, 0)) + LIT[2] * (near(0, 1) & ~near(1, 0)))
    l = l - cut * (SHADED[0] * near(-1, 0) + SHADED[1] * (near(0, -1) & ~near(-1, 0)))
    l = np.where(joint, l * JOINT_DEEP, l)
    lab[..., 0] = np.clip(l, 0.0, 1.0) * np.cbrt(gain)
    lab[..., 1:] *= chroma
    return np.clip(from_oklab(lab), 0.0, 1.0)


def painted() -> dict[str, np.ndarray]:
    """The four painted surfaces, graded and in one palette (uint8)."""
    kits.PALETTE = PALETTE
    made = {name: grade(reduce(name), *GRADE[name]) for name in SOURCES}
    pal = kits.palette(np.concatenate([a.reshape(-1, 3) for a in made.values()]))
    return {name: np.round(pal[kits.paint(a, pal)] * 255).astype(np.uint8) for name, a in made.items()}


def dressed(wall: np.ndarray) -> np.ndarray:
    """The dressed stone the trims, ribs, pilasters and posts are cut from
    (uint8, a metre square, in the wall's own colours): courses of long
    fine-jointed blocks, each its own value, with a lit arris along its top
    and its left end, a shaded foot, a darker lower part laid in as one flat
    plane with a ragged edge, a few chisel pits, here and there a chipped
    corner, a crack or a touch of lichen. Drawn large it must still be
    pixels a hand placed: flat planes, hard edges, no speckle. The trims
    and the members show the band that ends at V 0.5 (`level::add_trim`
    and `depth::Surface::Trim` run up from there, 0.15 at most), so that
    band lies wholly inside one tall course, clear of its bed joints and of
    its darker lower plane: along a skirting, a rib or a pilaster only the
    blocks' end joints cross, never a line running its whole length."""
    rng = np.random.default_rng(1407)
    colours = np.unique(wall.reshape(-1, 3), axis=0)
    colours = colours[np.argsort(colours @ kits.LUMA)]
    # The lichen: the wall's greenest colour among its darker half. The
    # stone itself is drawn in the wall's violets and its palest tints
    # only: its few neutral greys, beside violet under a warm light, turn
    # the stone khaki.
    lab = to_oklab(colours / 255)
    half = len(colours) // 2 + 1
    green = colours[:half][int(np.argmin(lab[:half, 1]))]
    colours = colours[(lab[:, 2] < -0.02) | (lab[:, 0] > 0.76)]
    n = len(colours)
    pick = lambda q: colours[int(np.clip(round(q * (n - 1)), 0, n - 1))]  # noqa: E731
    out = np.zeros((PX, PX, 3))
    joint = np.zeros((PX, PX), dtype=bool)
    # Bed joints (their rows), one of them at V 0.5.
    beds = [18, 40, 68, 90, 110, 128]
    top = 0
    for course, bed in enumerate(beds):
        # Two or three blocks to the metre, their ends staggered.
        ends = sorted({int(e) % PX for e in (course * 37 + np.cumsum(rng.integers(40, 62, size=3)))})
        block = np.searchsorted(ends, np.arange(PX), side="right") % len(ends)
        values = 0.46 + 0.2 * rng.random(len(ends))
        # Where each block's darker lower plane begins: a ragged line.
        ragged = (top + (bed - top) * 0.55 + np.cumsum(rng.integers(-1, 2, size=PX)) * 0.6).astype(int)
        ragged = np.clip(ragged, top + 6, bed - 5)
        for x in range(PX):
            q = values[block[x]]
            for y in range(top, bed):
                d_top, d_bed = y - top, bed - 1 - y
                k = q - (0.035 if y >= ragged[x] and course != 2 else 0.0)
                k += 0.22 if d_top == 0 else 0.09 if d_top == 1 else 0.0
                k -= 0.15 if d_bed == 1 else 0.0
                out[y, x] = pick(0.05) if d_bed == 0 else pick(k)
                joint[y, x] = d_bed == 0
        for i, e in enumerate(ends):
            out[top : bed - 1, e] = pick(0.08)
            joint[top : bed - 1, e] = True
            out[top + 1 : bed - 2, (e + 1) % PX] = pick(values[(i + 1) % len(ends)] + 0.16)
            out[top + 1 : bed - 2, (e - 1) % PX] = pick(values[i] - 0.14)
            if rng.random() < 0.6:
                # A corner knocked off.
                for dx, dy in ((1, 0), (2, 0), (1, 1), (3, 0), (1, 2), (2, 1)):
                    out[top + dy, (e + dx) % PX] = pick(0.16 if dx + dy < 3 else 0.3)
        # Chisel pits: a dark texel or two with a lit one under it.
        for _ in range(9):
            x, y = int(rng.integers(0, PX)), int(rng.integers(top + 4, bed - 5))
            wide = int(rng.integers(1, 3))
            xs = [(x + i) % PX for i in range(wide)]
            if not joint[y : y + 2, xs].any():
                q = values[block[x]]
                out[y, xs] = pick(q - 0.2)
                out[y + 1, xs] = pick(q + 0.12)
        if course % 2 == 0:
            # A crack wandering down across the course.
            x = int(rng.integers(8, PX - 8))
            for y in range(top + 2, bed - 2):
                x += int(rng.integers(-1, 2))
                if not joint[y, x % PX]:
                    out[y, x % PX] = pick(0.14)
        else:
            # Lichen low on one block: a small ragged patch.
            x0 = int(rng.integers(0, PX))
            for dx in range(int(rng.integers(5, 9))):
                for dy in range(int(rng.integers(1, 4))):
                    x, y = (x0 + dx) % PX, bed - 3 - dy
                    if not joint[y, x]:
                        out[y, x] = green
        top = bed
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


def arch(wall: np.ndarray) -> np.ndarray:
    """The stairs' arch, one 128 px tile of the wall (uint8): the dark
    doorway tools/make_stage_kits.py cuts, ringed by dressed stones drawn
    in the wall's own colours: three blocks up each jamb and nine voussoirs
    over the top, a keystone among them, each with a lit edge toward the
    upper left, dark joints between, and a dark reveal round the opening."""
    out = kits.arch(wall.astype(float), wall.astype(float))
    s = PX
    yy, xx = np.mgrid[0:s, 0:s] + 0.5
    cx, spring, radius, ring_w = 64.0, 60.0, 40.0, 12.0
    d = np.hypot(xx - cx, yy - spring)
    inside = (np.abs(xx - cx) < radius) & ((yy > spring) | (d < radius))
    outer = (np.abs(xx - cx) < radius + ring_w) & ((yy > spring) | (d < radius + ring_w))
    ring = outer & ~inside
    ang = np.arctan2(yy - spring, xx - cx)
    over = yy <= spring
    across = np.where(over, d - radius, np.abs(xx - cx) - radius)
    # Which stone: jamb blocks count up from the floor, voussoirs round the top.
    jamb = np.clip(((s - yy) / (s - spring) * JAMB_STONES).astype(int), 0, JAMB_STONES - 1)
    turn = np.clip(((ang + np.pi) / np.pi * VOUSSOIRS).astype(int), 0, VOUSSOIRS - 1)
    stone = np.where(over, JAMB_STONES + turn, np.where(xx < cx, jamb, JAMB_STONES + VOUSSOIRS + jamb))
    # How far along its stone each texel is (0 to 1), for the joints.
    along = np.where(over, (ang + np.pi) / np.pi * VOUSSOIRS % 1.0, (s - yy) / (s - spring) * JAMB_STONES % 1.0)
    length = np.where(over, np.pi * (radius + ring_w * 0.5) / VOUSSOIRS, (s - spring) / JAMB_STONES)
    joint = (along * length < 1.0) & ~((~over) & (jamb == 0))
    # The wall's own colours, dark to light.
    colours = np.unique(wall.reshape(-1, 3), axis=0)
    colours = colours[np.argsort(colours @ kits.LUMA)]
    pick = lambda q: colours[min(len(colours) - 1, int(q * len(colours)))]  # noqa: E731
    face = np.zeros((s, s, 3))
    total = 2 * JAMB_STONES + VOUSSOIRS
    for i in range(total):
        # Each stone its own value among the wall's lighter ones; the keystone the lightest.
        q = 0.9 if i == JAMB_STONES + VOUSSOIRS // 2 else 0.62 + 0.2 * ((i * 7) % 5) / 4
        face[stone == i] = pick(q)
    lit = (across > ring_w - 1.5) & (over | (xx < cx))
    face[lit] = pick(0.97)
    face[(across > ring_w - 1.5) & ~lit] = pick(0.45)
    face[across < 1.5] = pick(0.3)
    face[joint] = pick(0.04)
    out[ring] = face[ring]
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, to look at its seams")
    a = p.parse_args()
    out = painted()
    out["structure"] = dressed(out["wall"])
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
