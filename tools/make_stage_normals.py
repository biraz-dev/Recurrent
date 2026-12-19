#!/usr/bin/env python3
"""Stone that takes the light: a height map for every surface of the six
dungeon stages, cut from the surface's own painting.

Round three: what the game wears is the HEIGHT field itself
(`<surface>_h.png`, one channel), not the normals drawn from it. The
world's shader (`depth_grade.wgsl`, the stone relief) compares the height
a pixel or two toward the light with the height a pixel or two away from
it: stone that falls away toward the flame is a lit lip, stone that falls
away from it a shaded one, each a whole step of the light and a couple of
pixels deep at any distance, which a normal a texel wide never was. The
normals below are still drawn for `--preview` (the painting lit by them),
and everything said of them here is how the height they come from is
read.

    python3 tools/make_stage_normals.py [--preview DIR] [--only KIT] [--check]

The stages' kits are colour only (crates/zrpg/assets/stages/<kit>/). Lit
flat, a wall is a picture of a wall: a flame lays the same light on a
joint as on the face beside it. Here each painting is read for its
relief, texel by texel, and that relief written beside it as
`<surface>_n.png`: a tangent-space normal map in the convention of the
classic set's (tools/make_textures.py: +Y to the top of the picture),
which the stage materials wear (`level.rs`, `kit_skin`). The light then
rakes along the courses: a joint's far lip catches it and its near lip
falls into shade, a crack is a cut, a block leans a little its own way,
and all of it moves as the flame flickers and you walk.

It is drawn as the paintings are, not filtered out of them. A height
field in a few flat levels is built from what the painter drew:

- The joints. A texel far darker than the face it lies in (`DARK`,
  against the face's own light: the painting's median, its thin lines
  closed) is cut into the stone; the cuts that run on (`LONG` texels or
  more, round the edges where the surface tiles) are joints: beds, the
  gaps between boards or columns, the outline of a moulding. Where a
  joint is darkest is its bed, the lowest level (`BED`).
- The faces. A block rises from its joints' beds in rings a texel wide
  (`RINGS`: its arris steep, a shoulder, then a faint third) and is flat inside:
  slightly pillowed, never domed. Nothing is blurred; a face's middle is
  the flat normal exactly, so the painting there is lit as it always was.
- The cuts. A crack, a chisel mark, a carved line, a joint's chipped lip
  (dark, and `CRACK` texels long or more, but no bed) is cut in, deeper
  the darker, in two levels (`CUT`).
- The grain. Kept fine: of a face's own speckle only the darkest few
  texels (`PITS`) are pits, one small step deep; the painter's grain
  stays paint, so a wall seen aslant under a flame is stone, not static.
- The lean. Every block (the faces the joints part, each found whole
  round the tile's edges) leans three to six degrees its own way, by a hash of
  where it lies (`LEAN`): as the light's steps cross a wall they break
  along its stones, and no two take it alike.

`RECIPES` holds what a surface is, where that changes how it is read:
rock cut back in planes (each plane turned to the painter's light, the
upper left, as far as it is lit: `facet`), an opening into the dark (a
grave's mouth: `hole`), stone set back behind its frame (a blind arcade:
`recess`), cloth hung on the wall (flat, and proud of it: `cloth`), a
seam of lava (the bottom of its fissure: `lava`), coursed stone whose
paint only hints at its joints (ruled from side to side: `courses`).

The slopes are then set in a ramp of fifteen levels a side (`RAMP`: fine
near flat, coarse where steep), as the paint is set in a ramp of tones:
a map holds a hundred-odd normals, not a continuum, and is saved as an
indexed PNG about an eighth the size of the painting it lies under.
Where the painting tiles the map does (every neighbourhood wraps); a
panel's map stops at its edges as its painting does.

`STRENGTH` is the one table to tune: how deep each stage's relief is cut,
and each surface's where it differs. With `--preview DIR` each painting
is written enlarged beside its height field, its map, and itself lit by
the map from the upper left, to look at. The table the game embeds
(crates/zrpg/src/stage_normals.rs) is written here too.

Deterministic: the same paintings give the same maps, byte for byte.
`--check` writes nothing: it draws every map again and fails (exit 1,
each file that differs named) unless the maps and the table on disk are
the very ones it would write. Needs NumPy and Pillow; reads nothing but
the stage paintings.
"""
from __future__ import annotations

import argparse
import hashlib
import io
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
STAGES = ROOT / "crates/zrpg/assets/stages"
RUST = ROOT / "crates/zrpg/src/stage_normals.rs"
LUMA = np.array([0.2126, 0.7152, 0.0722])

# Theme::ALL order, as tools/make_stage_kits.py has it.
KITS = [
    ("Crypt", "crypt-catacombs"),
    ("Catacombs", "bone-cavern"),
    ("Tombs", "desert-life-sanctuary"),
    ("EmberDeep", "volcanic-wildlands"),
    ("Haunted", "gothic-night-castle"),
    ("FallenKeep", "armory"),
]
# A kit's four textures in `StageKit::textures` order, then its own
# ceiling where it has one. Walls, grounds and ceilings tile; structure and
# detail are panels (`level.rs` decodes them so).
ROLES = ("wall", "ground", "structure", "detail")
TILING = ("wall", "ground", "ceiling", "wall2")
# The haunted halls' pictures besides their kit's: their second wall and
# their moon grate's tracery (their rug and their damask's cloth are
# cloth: they take the light flat).
EXTRA = {"gothic-night-castle": ("wall2", "grate")}

# --- the one table to tune ---------------------------------------------------
# How deep each stage's relief is cut (1: the arris of a block leans about
# 26 degrees), then each surface's where it is not the stage's.
STRENGTH = {
    "crypt-catacombs": {"": 1.0},
    "bone-cavern": {"": 1.0},
    "desert-life-sanctuary": {"": 1.0},
    "volcanic-wildlands": {"": 1.0},
    # Its marble slabs are worn smooth: the moon pools on them.
    "gothic-night-castle": {"": 1.0, "ground": 0.7},
    # Its paving's mortar is drawn rough; cut as deep as the walls it
    # would be gravel.
    "armory": {"": 1.0, "ground": 0.8},
}

# --- how a painting is read --------------------------------------------------
# A texel this far below its face's light (0: as light, 1: black) is cut
# into the stone: a joint where its cut runs on `LONG` texels, else a
# crack, a pit, a chisel mark.
DARK = 0.3
LONG = 14
# A joint's bed (the lowest level) is where it is this dark, or as dark
# as half the joints' texels where the painting's are paler; the rest of
# it (the chipped lip, the shade drawn under a course) is cut as a crack
# is.
BED = 0.5
# The face's own light: the painting's 3 x 3 median, its dark lines up to
# twice this wide closed.
CLOSE = 3
# A block rises from its joint (height 0) through these, a texel a ring;
# past the last it is flat at 1: an arris of about 27 degrees, a shoulder
# of 14 and a faint third ring. (Two rings, 0.7 and 0.96, lit a joint as a
# hairline: at 320 x 240 the wall looked the same with the map as without.)
RINGS = (0.55, 0.9, 0.98)
# A cut that is no joint and runs this far is a crack or a chisel mark;
# shorter, a speck of the grain.
CRACK = 4
# How deep a cut that is no joint goes (a joint's depth is 1): at the
# threshold, and at `CUT_BLACK` or darker.
CUT = (0.3, 0.6)
CUT_BLACK = 0.6
# The grain: the darkest of a face's own speckle (this share of its
# texels at most, and none less than `PIT_OFF` under the texels round
# it) are pits one small step deep.
PITS = 0.012
PIT_OFF = 0.2
PIT = 0.07
# A block leans up to this much (slope), by a hash of where it lies; one
# over this many texels is no block (the rock between cuts) and does not.
LEAN = 0.1
LEAN_MOST = 9000
# A height of 1 across one texel is this slope before `STRENGTH`.
RELIEF = 1.0
# The ramp the slopes are set in, each way: fine near flat, coarse where
# steep (tan of about 1.5, 3, 5.5, 9, 14, 20 and 27 degrees).
RAMP = (0.0, 0.026, 0.052, 0.096, 0.16, 0.25, 0.37, 0.52)
# The height as the game wears it: set in steps of `HEIGHT_STEP` (a
# joint's depth is 1), from `HEIGHT_LOW` (what lies deeper is as deep) up
# over `HEIGHT_SPAN`: a bed is byte 102, a face byte 204 (the 0.4 between
# them is what `STONE_DROP` in `depth_grade.wgsl` is measured against).
HEIGHT_STEP = 0.1
HEIGHT_LOW = -1.0
HEIGHT_SPAN = 2.5


class Recipe:
    """What a surface is, where that changes how it is read."""

    def __init__(self, **kw):
        self.dark = kw.pop("dark", DARK)
        self.long = kw.pop("long", LONG)
        self.bed = kw.pop("bed", BED)
        self.close = kw.pop("close", CLOSE)
        self.rings = kw.pop("rings", RINGS)
        self.cut = kw.pop("cut", CUT)
        self.pits = kw.pop("pits", PITS)
        self.pit = kw.pop("pit", PIT)
        self.lean = kw.pop("lean", LEAN)
        # Coursed stone whose joints the paint only hints at: a row this
        # dark on the whole is a bed from side to side, and between two
        # beds a column this dark on the whole a joint from bed to bed
        # (None: joints are read texel by texel alone).
        self.courses = kw.pop("courses", None)
        # Rock modelled in planes: a plane lighter than the rock about it
        # is turned to the painter's light (the upper left), a darker one
        # from it, by this slope at twice or nothing of that light (0:
        # the faces are flat).
        self.facet = kw.pop("facet", 0.0)
        self.facet_about = kw.pop("facet_about", 12)
        # Where the painting opens into the dark: a texel this far below
        # the light of the stone about it (closed `hole_close` wide) lies
        # this deep (None: nothing does).
        self.hole = kw.pop("hole", None)
        self.hole_close = kw.pop("hole_close", 14)
        self.hole_depth = kw.pop("hole_depth", 1.6)
        # Where the stone is set back behind its frame (a blind arcade's
        # lancets): what is painted this dark against the painting's
        # lighter stone lies `recess_depth` back, its own joints kept
        # (None: nothing is).
        self.recess = kw.pop("recess", None)
        self.recess_depth = kw.pop("recess_depth", 0.8)
        # Cloth hung on the stone (strongly red or gold paint): flat, and
        # proud of the wall by this much (None: there is none).
        self.cloth = kw.pop("cloth", None)
        # Lava drawn into the rock (red paint with little blue in it,
        # `level.rs`'s `vent_crack`) is the bottom of a fissure.
        self.lava = kw.pop("lava", False)
        assert not kw, kw


RECIPES: dict[tuple[str, str], Recipe] = {
    # The catacombs: rock the pick cut back in planes, graves cut into it.
    ("bone-cavern", "wall"): Recipe(hole=0.55, facet=0.22),
    ("bone-cavern", "structure"): Recipe(facet=0.22),
    ("bone-cavern", "detail"): Recipe(hole=0.55, facet=0.22),
    ("bone-cavern", "ground"): Recipe(dark=0.2),
    ("bone-cavern", "ceiling"): Recipe(facet=0.15),
    # The Ember deep: a seam of lava in the rock.
    ("volcanic-wildlands", "wall"): Recipe(lava=True),
    ("volcanic-wildlands", "detail"): Recipe(lava=True),
    # The haunted halls: a blind arcade's lancets; damask hung on the stone.
    ("gothic-night-castle", "structure"): Recipe(recess=0.5),
    ("gothic-night-castle", "detail"): Recipe(cloth=0.3),
    # The Fallen Keep: slate whose joints are drawn in dashes.
    ("armory", "wall"): Recipe(courses=0.22),
}
DEFAULT = Recipe()


def recipe(kit: str, name: str) -> Recipe:
    return RECIPES.get((kit, name), DEFAULT)


def strength(kit: str, name: str) -> float:
    table = STRENGTH[kit]
    return table.get(name, table[""])


# --- neighbourhoods that wrap where the painting tiles -----------------------

def shift(a: np.ndarray, dy: int, dx: int, wrap: bool) -> np.ndarray:
    """`a` moved so that out[y, x] = a[y + dy, x + dx]: round the edges
    where the painting tiles, else its edge texels held."""
    if wrap:
        return np.roll(a, (-dy, -dx), axis=(0, 1))
    h, w = a.shape[:2]
    ys = np.clip(np.arange(h) + dy, 0, h - 1)
    xs = np.clip(np.arange(w) + dx, 0, w - 1)
    return a[ys][:, xs]


def extreme(a: np.ndarray, r: int, wrap: bool, most: bool) -> np.ndarray:
    """The largest (or least) of each texel's (2 r + 1) square."""
    pick = np.maximum if most else np.minimum
    out = a
    for axis in (0, 1):
        acc = out
        for s in range(1, r + 1):
            d = (s, 0) if axis == 0 else (0, s)
            acc = pick(acc, pick(shift(out, d[0], d[1], wrap), shift(out, -d[0], -d[1], wrap)))
        out = acc
    return out


def closed(a: np.ndarray, r: int, wrap: bool) -> np.ndarray:
    """`a` with its dark lines and specks up to 2 r wide filled."""
    return extreme(extreme(a, r, wrap, True), r, wrap, False)


def median3(a: np.ndarray, wrap: bool) -> np.ndarray:
    around = [shift(a, dy, dx, wrap) for dy in (-1, 0, 1) for dx in (-1, 0, 1)]
    return np.median(np.stack(around), axis=0)


def median_of(a: np.ndarray, r: int, wrap: bool) -> np.ndarray:
    """The median of each texel's (2 r + 1) square."""
    span = range(-r, r + 1)
    return np.median(np.stack([shift(a, dy, dx, wrap) for dy in span for dx in span]), axis=0)


def mean_of(a: np.ndarray, r: int, wrap: bool) -> np.ndarray:
    """The mean of each texel's (2 r + 1) square."""
    out = a
    for axis in (0, 1):
        acc = np.zeros_like(a, dtype=float)
        for k in range(-r, r + 1):
            acc += shift(out, k if axis == 0 else 0, k if axis == 1 else 0, wrap)
        out = acc / (2 * r + 1)
    return out


NEAR4 = ((1, 0), (-1, 0), (0, 1), (0, -1))
NEAR8 = NEAR4 + ((1, 1), (1, -1), (-1, 1), (-1, -1))


def labelled(mask: np.ndarray, wrap: bool, near=NEAR4) -> np.ndarray:
    """Each connected part of `mask` numbered by its first texel in
    reading order (-1 outside it), found whole round the tile's edges."""
    h, w = mask.shape
    label = np.where(mask, np.arange(h * w).reshape(h, w), -1)
    big = h * w
    while True:
        low = np.where(mask, label, big)
        best = low
        for dy, dx in near:
            best = np.minimum(best, shift(low, dy, dx, wrap))
        new = np.where(mask, best, -1)
        if np.array_equal(new, label):
            return label
        label = new


def sizes(label: np.ndarray) -> np.ndarray:
    """How many texels each texel's part has (0 outside any)."""
    flat = label.reshape(-1)
    count = np.bincount(flat[flat >= 0], minlength=flat.size)
    return np.where(label >= 0, count[np.maximum(label, 0)], 0)


def extent(label: np.ndarray) -> np.ndarray:
    """How far each texel's part runs (the longer side of the box round
    it; a part that wraps counts the whole side), 0 outside any."""
    h, w = label.shape
    ys, xs = np.mgrid[0:h, 0:w]
    inside = label >= 0
    at = label[inside]
    lo_y, lo_x = np.full(h * w, h), np.full(h * w, w)
    hi_y, hi_x = np.full(h * w, -1), np.full(h * w, -1)
    np.minimum.at(lo_y, at, ys[inside])
    np.maximum.at(hi_y, at, ys[inside])
    np.minimum.at(lo_x, at, xs[inside])
    np.maximum.at(hi_x, at, xs[inside])
    run = np.maximum(hi_y - lo_y, hi_x - lo_x) + 1
    return np.where(inside, run[np.maximum(label, 0)], 0)


def distance(mask: np.ndarray, wrap: bool, most: int) -> np.ndarray:
    """How far each texel is from `mask` (0 in it), up to `most`: a step
    to a side counts 1, a diagonal one 1.4."""
    d = np.where(mask, 0.0, float(most))
    for _ in range(most):
        for dy, dx in NEAR8:
            d = np.minimum(d, shift(d, dy, dx, wrap) + (1.0 if dy == 0 or dx == 0 else 1.4))
    return d


def unit(key: str) -> float:
    """A fixed number in [0, 1) for `key`."""
    d = hashlib.sha256(key.encode()).digest()
    return int.from_bytes(d[:4], "little") / 0x1_0000_0000


# --- the relief --------------------------------------------------------------

def light(rgb: np.ndarray) -> np.ndarray:
    """Each texel's lightness as the game lights it (its linear luminance,
    which the stages' saturation keeps), set as paint is (gamma 2.2)."""
    c = rgb.astype(float) / 255.0
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return (lin @ LUMA) ** (1 / 2.2)


def relief(rgb: np.ndarray, r: Recipe, wrap: bool):
    """A painting's height (0 the joints' beds, 1 the faces), the lean of
    its blocks as slopes (x, y up the image), and its joints."""
    y = light(rgb)
    h, w = y.shape
    floor = max(float(np.median(y)) * 0.25, 1e-3)
    face = closed(median3(y, wrap), r.close, wrap)
    dark = np.clip((face - y) / np.maximum(face, floor), 0.0, 1.0)

    # Lava is the bottom of its fissure, whatever its light.
    c = rgb.astype(float) / 255.0
    lava = np.zeros((h, w), dtype=bool)
    if r.lava:
        lava = (c[..., 0] - 1.5 * c[..., 2]) / 0.5 > 0.6
    # Cloth hung on the stone.
    cloth = np.zeros((h, w), dtype=bool)
    if r.cloth is not None:
        cloth = (c[..., 0] - c[..., 2] > 0.16) & (c[..., 0] > 0.25)
        # (Its folds' shade is cloth too; a red texel alone is not.)
        cloth = closed(cloth.astype(float), 6, False) > 0.5
        cloth &= sizes(labelled(cloth, False)) >= 400

    # What is cut into the stone; the cuts that run on are its joints.
    deep = ((dark >= r.dark) | lava) & ~cloth
    run = extent(labelled(deep, wrap, NEAR8))
    joint = deep & (run >= r.long)
    gaps = np.zeros((h, w), dtype=bool)
    if r.courses is not None:
        # Whole beds and whole joints, where the paint draws them broken.
        beds = dark.mean(axis=1) >= r.courses
        ruled = np.repeat(beds[:, None], w, axis=1)
        edges = np.flatnonzero(beds)
        if edges.size:
            # Each course: the rows from one bed to the next, round the
            # tile's edge.
            rows = np.arange(h)
            course = np.searchsorted(edges, rows, side="right") % edges.size
            for n in range(edges.size):
                inside = (course == n) & ~beds
                if inside.any():
                    ruled[np.ix_(inside, dark[inside].mean(axis=0) >= r.courses)] = True
        gaps = ruled & ~deep & ~cloth
        joint = (joint | ruled) & ~cloth
        deep = deep | joint
    # Where the painting opens into the dark.
    hole = np.zeros((h, w), dtype=bool)
    if r.hole is not None:
        about = closed(median3(y, wrap), r.hole_close, wrap)
        hole = ((about - y) / np.maximum(about, floor) >= r.hole) & ~cloth
        # (What glints inside it is in it; a few dark texels are no opening.)
        hole = closed(hole.astype(float), 2, wrap) > 0.5
        hole &= sizes(labelled(hole, wrap)) >= 40

    # A face rises from its joints' beds ring by ring.
    bed = joint
    if joint.any():
        bed = joint & (dark >= min(r.bed, float(np.median(dark[joint]))))
    bed |= (lava & joint) | gaps
    low = bed | hole
    d = distance(low, wrap, len(r.rings) + 2)
    ring = np.minimum(np.rint(d).astype(int), len(r.rings) + 1)
    levels = np.array((0.0,) + tuple(r.rings) + (1.0,))
    height = levels[ring]
    # The other cuts that run on (a crack, a chisel mark, a joint's
    # chipped lip): deeper the darker, in two levels, and never above the
    # ring they lie in.
    crack = deep & ~low & (run >= CRACK)
    depth = np.where(dark >= CUT_BLACK, r.cut[1], r.cut[0])
    height = np.where(crack, np.minimum(height, 1.0 - depth), height)
    # The grain: the darkest of the face's own speckle are pits.
    mean = sum(shift(y, dy, dx, wrap) for dy in (-1, 0, 1) for dx in (-1, 0, 1)) / 9.0
    off = (y - mean) / np.maximum(mean, floor)
    quiet = (d >= len(r.rings) + 1) & ~cloth & ~crack
    for dy, dx in NEAR8:
        quiet &= ~shift(crack | low, dy, dx, wrap)
    if r.pits > 0.0 and quiet.any():
        least = min(float(np.percentile(off[quiet], r.pits * 100.0)), -PIT_OFF)
        height = height - np.where(quiet & (off <= least), r.pit, 0.0)
    # The stone set back behind its frame.
    if r.recess is not None:
        back = median_of(y, 2, wrap) < r.recess * float(np.percentile(y, 75))
        back = closed(back.astype(float), 2, wrap) > 0.5
        back = ~(closed((~back).astype(float), 2, wrap) > 0.5)
        back &= sizes(labelled(back, wrap)) >= 200
        height = height - np.where(back, r.recess_depth, 0.0)
    # The dark behind an opening, and cloth before the stone.
    height = np.where(hole, -r.hole_depth, height)
    if r.cloth is not None:
        height = np.where(cloth, 1.0 + r.cloth, height)

    lean = np.zeros((h, w, 2))
    # Rock modelled in planes: each turned to the painter's light as it
    # is lit.
    if r.facet > 0.0:
        plane = median_of(y, 2, wrap)
        about = mean_of(plane, r.facet_about, wrap)
        t = np.clip((plane - about) / np.maximum(about, floor), -0.5, 0.5) * 2.0
        t = np.where(deep | hole | cloth, 0.0, np.round(t * 4.0) / 4.0)
        lean += r.facet * t[..., None] * np.array([-0.6, 0.8])
    # Each block leans its own way.
    if r.lean > 0.0:
        blocks = labelled(~joint & ~hole & ~cloth, wrap)
        big = sizes(blocks)
        leans = (big >= 12) & (big <= LEAN_MOST)
        for n in np.unique(blocks[leans]):
            key = f"{n % w},{n // w}"
            turn = unit("turn" + key) * 2.0 * np.pi
            much = r.lean * (0.5 + 0.5 * unit("much" + key))
            lean[blocks == n] = (much * np.cos(turn), much * np.sin(turn))
    return height, lean, joint | hole


def slopes(height: np.ndarray, lean: np.ndarray, deep: float, wrap: bool) -> np.ndarray:
    """The normal's lean each way (x to the right, y up the image) for a
    height field, as tools/make_textures.py reads one: a face rising to
    the right leans left, one rising down the image leans up it."""
    dx = (shift(height, 0, 1, wrap) - shift(height, 0, -1, wrap)) * 0.5
    dy = (shift(height, 1, 0, wrap) - shift(height, -1, 0, wrap)) * 0.5
    return np.dstack([-dx, dy]) * (RELIEF * deep) + lean * deep


def in_ramp(s: np.ndarray) -> np.ndarray:
    """Each slope set to the ramp's nearest level, its sign kept."""
    ramp = np.array(RAMP)
    i = np.abs(np.abs(s)[..., None] - ramp).argmin(axis=-1)
    return np.sign(s) * ramp[i]


def normals(s: np.ndarray) -> np.ndarray:
    """Unit normals (x, y, z) for slopes."""
    n = np.dstack([s[..., 0], s[..., 1], np.ones(s.shape[:2])])
    return n / np.linalg.norm(n, axis=2, keepdims=True)


def height_map(rgb: np.ndarray, kit: str, name: str) -> np.ndarray:
    """The height map of one painting, as bytes (one channel). A stage's
    `STRENGTH` scales its relief about the face's own level."""
    height, _, _ = relief(rgb, recipe(kit, name), name in TILING)
    height = 1.0 + (height - 1.0) * strength(kit, name)
    stepped = np.rint(height / HEIGHT_STEP) * HEIGHT_STEP
    return np.rint(np.clip((stepped - HEIGHT_LOW) / HEIGHT_SPAN, 0.0, 1.0) * 255.0).astype(np.uint8)


def normal_map(rgb: np.ndarray, kit: str, name: str) -> np.ndarray:
    """The normal map of one painting, as RGB bytes (for the preview)."""
    wrap = name in TILING
    r = recipe(kit, name)
    height, lean, _ = relief(rgb, r, wrap)
    s = in_ramp(slopes(height, lean, strength(kit, name), wrap))
    return np.rint((normals(s) * 0.5 + 0.5) * 255.0).astype(np.uint8)


# --- output ------------------------------------------------------------------

def surfaces(kit: str) -> list[str]:
    """The surfaces of a kit that take a map, in the table's order."""
    names = list(ROLES)
    if (STAGES / kit / "ceiling.png").exists():
        names.append("ceiling")
    return names + list(EXTRA.get(kit, ()))


def indexed(grey: np.ndarray) -> Image.Image:
    """A grey picture of few levels as an indexed one, its palette in
    order (so the same map is the same file)."""
    levels, index = np.unique(grey.reshape(-1), return_inverse=True)
    im = Image.fromarray(index.reshape(grey.shape[:2]).astype(np.uint8), "P")
    im.putpalette(np.repeat(levels.astype(np.uint8), 3).tobytes())
    return im


def lit(rgb: np.ndarray, n_rgb: np.ndarray, toward=(-0.55, 0.55, 0.63)) -> np.ndarray:
    """A painting lit by its map from the upper left, to look at."""
    n = n_rgb.astype(float) / 255.0 * 2.0 - 1.0
    to = np.array(toward) / np.linalg.norm(toward)
    lambert = np.clip(n @ to, 0.0, 1.0) / to[2]
    c = (rgb.astype(float) / 255.0) ** 2.2 * (0.12 + 0.88 * lambert[..., None]) * np.array([1.0, 0.86, 0.66])
    return np.rint(np.clip(c, 0.0, 1.0) ** (1 / 2.2) * 255.0).astype(np.uint8)


RUST_HEAD = '''//! The dungeon stages' relief, one set per Theme in Theme::ALL order,
//! beside the paintings it is cut from (`stage_kits.rs`). Generated by
//! tools/make_stage_normals.py from the stages' own paintings; do not edit.
//! Each map is its painting's height, texel on texel, in one channel and a
//! few levels (indexed PNGs): a joint's bed at byte 102, a face at 204.

/// A stage's height maps: one for each of its kit's four textures (wall,
/// ground, structure, detail), and for a ceiling painted for it.
pub struct StageNormals {
    pub textures: [&'static [u8]; 4],
    pub ceiling: Option<&'static [u8]>,
}

macro_rules! map {
    ($kit:literal, $name:literal) => {
        include_bytes!(concat!("../assets/stages/", $kit, "/", $name, "_h.png"))
    };
}

pub const NORMALS: [StageNormals; 6] = [
'''

RUST_TAIL = '''];

/// The haunted halls' second wall and their moon grate's tracery
/// (`stage_kits::HAUNTED_WALL2`, `HAUNTED_GRATE`).
pub const HAUNTED_WALL2: &[u8] = map!("gothic-night-castle", "wall2");
pub const HAUNTED_GRATE: &[u8] = map!("gothic-night-castle", "grate");
'''


def rust_table() -> str:
    out = RUST_HEAD
    for theme, kit in KITS:
        own = "ceiling" in surfaces(kit)
        ceiling = f'Some(map!("{kit}", "ceiling"))' if own else "None"
        out += f"    // Theme::{theme}\n    StageNormals {{\n        textures: [\n"
        for role in ROLES:
            out += f'            map!("{kit}", "{role}"),\n'
        out += f"        ],\n        ceiling: {ceiling},\n    }},\n"
    return out + RUST_TAIL


def png_bytes(n: np.ndarray) -> bytes:
    """A map's file, as it is written."""
    out = io.BytesIO()
    indexed(n).save(out, format="PNG", optimize=True)
    data = out.getvalue()
    back = np.asarray(Image.open(io.BytesIO(data)).convert("RGB"))[..., 0]
    assert np.array_equal(back, n), "the file holds the map as drawn"
    return data


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", type=Path, help="also write each map enlarged beside its painting lit by it")
    ap.add_argument("--only", help="one kit's folder name (the table is left as it stands)")
    ap.add_argument("--check", action="store_true", help="write nothing; fail unless the files on disk are what would be written")
    args = ap.parse_args()
    total = 0
    stale: list[str] = []
    for _, kit in KITS:
        if args.only and kit != args.only:
            continue
        for name in surfaces(kit):
            rgb = np.asarray(Image.open(STAGES / kit / f"{name}.png").convert("RGB"))
            n = height_map(rgb, kit, name)
            out = STAGES / kit / f"{name}_h.png"
            data = png_bytes(n)
            if args.check:
                if not out.exists() or out.read_bytes() != data:
                    stale.append(str(out.relative_to(ROOT)))
            else:
                out.write_bytes(data)
            size = len(data)
            total += size
            colours = len(np.unique(n))
            print(f"{kit}/{name}_h.png  {n.shape[1]} x {n.shape[0]}  {colours} levels  {size} bytes")
            if args.preview:
                args.preview.mkdir(parents=True, exist_ok=True)
                height = relief(rgb, recipe(kit, name), name in TILING)[0]
                grey = np.rint(np.clip((height + 0.6) / 1.7, 0.0, 1.0) * 255.0).astype(np.uint8)
                drawn = normal_map(rgb, kit, name)
                sheet = np.concatenate([rgb, np.dstack([grey] * 3), drawn, lit(rgb, drawn)], axis=1)
                Image.fromarray(sheet).resize((sheet.shape[1] * 2, sheet.shape[0] * 2), Image.NEAREST).save(
                    args.preview / f"{kit}-{name}.png"
                )
    print(f"{total} bytes of maps")
    if not args.only:
        table = rust_table()
        same = RUST.exists() and RUST.read_text() == table
        if args.check:
            if not same:
                stale.append(str(RUST.relative_to(ROOT)))
        elif not same:
            RUST.write_text(table)
            print(f"wrote {RUST.relative_to(ROOT)}")
    if args.check:
        if stale:
            for path in stale:
                print(f"differs from what would be drawn: {path}", file=sys.stderr)
            sys.exit(1)
        print("check: every map on disk is the one that would be drawn")


if __name__ == "__main__":
    main()
