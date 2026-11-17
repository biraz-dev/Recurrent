#!/usr/bin/env python3
"""Give each of the six dungeon stages its own painted kit: pick the files,
derive the few composites the dungeon needs, and write the table the game
embeds.

    python3 tools/make_stage_kits.py

Run tools/extract_dreamscape_assets.py first (the kits live, extracted, under
art/kits). For each stage, in Theme::ALL order, it takes that kit's four
128 px base-colour textures (wall, ground, structure, detail: the
theme-manifest's low-memory bindings, i.e. the tiling *_repeat_* files for
wall and ground), and writes:

    crates/zrpg/assets/stages/<id>/<role>.png   the kit's textures, unchanged,
                                                but for the walls and grounds of
                                                the kits in CALM, calmed (below),
                                                and the pieces of the kits in
                                                RECOLOUR, recoloured from their
                                                wall (a kit already in the dream
                                                pool is checked identical and
                                                reused)
    crates/zrpg/assets/stages/<id>/arch.png     the stairs' arch: the kit's wall
                                                with a dark arched opening, ringed
                                                by the kit's structure surface
    crates/zrpg/assets/stages/foliage/*.png     64 px vines and fern, alpha cut at 0.5
    crates/zrpg/assets/stages/volcanic-wildlands/vent.png
                                                the ember deep's lava vents: the
                                                kit's original ground, unchanged
                                                (a bounded surface, as its
                                                material manifest asks of a
                                                one-off patch), unless the
                                                place draws its own (it does:
                                                tools/make_ember_stage.py)
    crates/zrpg/src/stage_kits.rs               the table (generated; do not edit)

Two stages are the exceptions, their stone drawn for them (`PAINTED`): the
crypt's wall, floor, ceiling and grave slab were painted for it and
tools/make_crypt_stage.py reduces them (and draws its dressed stone and its
arch) to crates/zrpg/assets/stages/crypt-catacombs/; the tombs' sandstone,
flags, ceiling slabs, carved panel and arch are drawn for them by
tools/make_tombs_stage.py into crates/zrpg/assets/stages/desert-life-sanctuary/;
the Ember deep's columnar basalt, crust of plates, honeycomb overhead,
members' columns, lava seam, arch and lava vent by tools/make_ember_stage.py
into crates/zrpg/assets/stages/volcanic-wildlands/; the haunted halls' walls,
floor, ceiling, carved panel, damask, rug, arch and lancet window are drawn
for them, texel by texel, by tools/make_haunted_stage.py, into
crates/zrpg/assets/stages/gothic-night-castle/. Those files are read here as
they stand, for the table and the gains; run those tools first.

and prints, per stage, which band of which texture the trims use (with the
structure texture's wrap ratio: how much worse its left and right edges meet
than its neighbouring pixels do), and brightness gains that would bring each
surface to today's levels.

Every piece takes the light, hue and value of the wall it sits on. For the
kits in INTEGRATED (the stages that `depth::integrates`) the gains of the
pieces (carved panels, structure, the trims' band) are capped so that none
is lighter than its wall in perceived lightness (mean OKLab L), with no
floor under them, and the trims' band is set at its wall's lightness (as
near as the gain limit lets it: a trim is its wall's own stone); each
piece's lightness, contrast and lit hue against its wall are printed, a
breach marked `<<` (the Rust tests are the gate). The
kits in RECOLOUR have their panels and structure carved from their own
wall (`recolour`), and the arch's ring is cut in the value the kit's other
members have (never lifted above it, never above 1.05 times the wall).

Calming. Three kits paint their walls and grounds as one-texel speckle,
nearly every texel a colour of its own; at 320 x 240 that reads as static and
crawls as you step. Their textures are repainted in patches (`calm`): a
Kuwahara filter (radius 1) gathers the speckle into patches with clean
edges; the brightest of the kit's own flecks (embers, bone chips, mineral
veins) come back as two-texel dabs, enough to win back a third of the light
the filter took; a gain gives each texture back its mean colour, so lights
and grades tuned to it still hold; then each kit is painted from one
palette of 24 colours, and any texel left on its own joins its neighbours.
Every patch is two texels or more, and the noise (each texel's luma against
its 3 x 3 mean) falls by 40 to 55%. The kits' material manifests ask for
diffuse colour only, which this keeps; their walls and grounds still tile.

Diffuse art only: no normal, ORM, height or emission maps are derived from
the kits' colours (the kit contract). The output is deterministic: a second
run changes nothing. Requires NumPy and Pillow.
"""
from __future__ import annotations

import filecmp
import json
import math
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from make_patchwork import KIT, POOL, ROLES  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates/zrpg/assets"
OUT = ASSETS / "stages"
RUST = ROOT / "crates/zrpg/src/stage_kits.rs"

# Theme::ALL order: Crypt, Catacombs, Tombs, EmberDeep, Haunted, FallenKeep.
STAGES = [
    ("Crypt", "crypt-catacombs"),
    ("Catacombs", "bone-cavern"),
    ("Tombs", "desert-life-sanctuary"),
    ("EmberDeep", "volcanic-wildlands"),
    ("Haunted", "gothic-night-castle"),
    ("FallenKeep", "armory"),
]
UV_MODES = {"wall": "tile_repeat_2m", "ground": "tile_repeat_2m", "structure": "panel_clamp_0_1", "detail": "panel_clamp_0_1"}
SIZE = 128
# A trim's profile covers this much of a texture's height (level.rs add_trim).
TRIM_SPAN = 0.17
# A structure band whose left and right edges meet worse than this (relative
# to how its neighbouring pixels differ) would show a seam on every cell.
WRAP_LIMIT = 1.2
# Mean linear luminance of today's env set, which the stage surfaces should
# roughly keep (gain = sqrt(target / kit), clamped).
TARGETS = {"wall": 0.157, "ground": 0.112, "trim": 0.185, "ceiling": 0.071, "stairs": 0.170}
# The lava vents' rock: a kit and the slot whose original (bounded, not
# tiling) 128 px surface they show.
VENT = ("volcanic-wildlands", "ground")
# The kits whose walls and grounds are calmed (see the top): none now (the
# Catacombs', the Tombs' and the Ember deep's rock are drawn for them).
CALM: tuple[str, ...] = ()
CALM_ROLES = ("wall", "ground")
# How much of the light the Kuwahara filter takes comes back as highlight
# dabs (the rest by a gain), and how many colours a calmed kit is painted in.
DAB_SHARE = 0.35
PALETTE = 24
# Palettes weigh colour this many times more than lightness, so a kit's few
# saturated flecks keep colours of their own.
CHROMA_WEIGHT = 2.0
# Kits whose trims read their band from the wall, whatever the structure's
# wrap: the bone cavern's rib bone runs in long warm striations, which along
# a trim read as a wooden beam.
TRIM_FROM_WALL: tuple[str, ...] = ()
# Kits whose stage textures are made elsewhere: the files under OUT are
# read as they stand, a ceiling among them. For each, the tool that draws
# them, and the pictures besides its four that the tool draws and the table
# embeds...
PAINTED = {
    "crypt-catacombs": ("tools/make_crypt_stage.py", ("ceiling", "arch")),
    "bone-cavern": ("tools/make_catacombs_stage.py", ("ceiling", "arch")),
    "desert-life-sanctuary": ("tools/make_tombs_stage.py", ("ceiling", "arch")),
    "volcanic-wildlands": ("tools/make_ember_stage.py", ("ceiling", "arch", "vent")),
    "gothic-night-castle": (
        "tools/make_haunted_stage.py",
        ("ceiling", "arch", "wall2", "rug", "window", "candelabrum", "grate"),
    ),
}
# Kits that wear the kit's paint but for a texture or two set again for
# them by a tool of their own, which this leaves as it stands: the keep's
# flags, their pale joints sunk and each flag its own stone.
DRAWN = {"armory": ("tools/make_keep_stage.py", ("ground",))}
# ...and the band of their structure their trims and members show (its
# bottom V): drawn for it, not looked for. Those tools read it here too.
OWN_BAND = {
    "crypt-catacombs": 0.5,
    "bone-cavern": 0.5,
    "desert-life-sanctuary": 0.5,
    "volcanic-wildlands": 0.5,
    "gothic-night-castle": 1.0,
}
# The haunted halls' lancet window (RGBA), second wall, rug, candelabrum and
# moon grate, drawn with the rest of their surfaces.
LANCET = "gothic-night-castle"
LUMA = np.array([0.2126, 0.7152, 0.0722])

# Every piece takes the light, hue and value of the wall it sits on (a carved
# panel, a structure face or fixture part, the trims' band, the arch's ring).
# These kits follow that rule (the stages that `depth::integrates`); the
# crypt's and the haunted halls' get it from their own loops, and the tombs'
# (a blind judge preferred them as they were) from a loop of their own, so
# theirs are written as before.
INTEGRATED = ("bone-cavern", "volcanic-wildlands", "armory")
# The most a piece's mean OKLab lightness may be, at its gain, against its
# wall's at the wall's (the gains print caps them there).
MOST = {"detail": 1.0, "structure": 1.0, "trim": 1.0}
# A kit whose structure is recoloured from its wall sets its members (the
# arch's ring, a lantern's cage, a shelf) a step darker than the wall, as
# the keep's oak stands against its slate: else they would vanish into it.
MEMBERS = {"bone-cavern": 0.9}
# A piece's contrast (the spread of its OKLab lightness over its mean)
# against its wall's: a smooth slab on speckled rock reads as set in from
# elsewhere, a busier one as stuck on.
CONTRAST_BAND = (0.6, 1.4)
# The lit hues of a piece and its wall (OKLab, under the stage's torch) are
# no further apart than this.
HUE_MOST = 30.0
# Kits whose carved panels and structure are recoloured into their wall's
# family (`recolour`): carved from the rock itself, not set in from another
# kit. They keep RECOLOUR_KEEP of their own colour's variation, lean at most
# LEAN_DEG toward their own hue, take GRAIN of the wall's lightness grain,
# and their carving's relief is kept RELIEF times as deep (the wall's grain
# would otherwise drown it); then they are painted in the kit's own colours.
RECOLOUR: dict[str, tuple[str, ...]] = {}
RECOLOUR_KEEP = 0.25
LEAN_DEG = 12.0
GRAIN = 0.3
RELIEF = 1.6
# Each stage's torch colour (sRGB, `Look::stage`), for the lit hues.
TORCH = {
    "crypt-catacombs": (1.0, 0.72, 0.42),
    "bone-cavern": (1.0, 0.8, 0.54),
    "desert-life-sanctuary": (1.0, 0.72, 0.42),
    "volcanic-wildlands": (1.0, 0.55, 0.28),
    "gothic-night-castle": (0.75, 0.92, 1.0),
    "armory": (1.0, 0.75, 0.45),
}
# The gains the game wears (level.rs STYLES): wall, structure and detail,
# for the arch's ring, which the game draws at the wall's gain.
GAIN_LIMITS = (0.6, 2.0)


def load(path: Path) -> np.ndarray:
    return np.asarray(Image.open(path).convert("RGB"), dtype=np.float64)


def linear(a: np.ndarray) -> np.ndarray:
    c = a / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def luminance(a: np.ndarray) -> float:
    return float((linear(a) @ [0.2126, 0.7152, 0.0722]).mean())


def luma(a: np.ndarray) -> np.ndarray:
    return a @ [0.299, 0.587, 0.114]


def save_png(image: Image.Image, path: Path) -> None:
    """Write only when the pixels differ, so a second run leaves the files
    (and git) untouched."""
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        old = Image.open(path)
        if old.mode == image.mode and old.size == image.size and old.tobytes() == image.tobytes():
            return
    image.save(path, optimize=True)


def to_srgb(c: np.ndarray) -> np.ndarray:
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def shifted(a: np.ndarray, dy: int, dx: int) -> np.ndarray:
    """`a` moved by (dy, dx), wrapping round: the textures tile."""
    return np.roll(np.roll(a, dy, 0), dx, 1)


def kuwahara(a: np.ndarray) -> np.ndarray:
    """Each texel (sRGB, 0 to 1) takes the mean of whichever of the four 2 x 2
    windows it is a corner of has the least spread of luma: flat patches
    with clean edges (radius 1)."""
    l = a @ LUMA
    best_var, out = None, None
    for qy in (-1, 1):
        for qx in (-1, 1):
            shifts = [(dy, dx) for dy in (0, qy) for dx in (0, qx)]
            mean = sum(shifted(a, -dy, -dx) for dy, dx in shifts) / 4
            ls = [shifted(l, -dy, -dx) for dy, dx in shifts]
            var = np.var(ls, axis=0)
            if best_var is None:
                best_var, out = var, mean
            else:
                take = var < best_var
                best_var = np.where(take, var, best_var)
                out = np.where(take[..., None], mean, out)
    return out


def median5(a: np.ndarray) -> np.ndarray:
    """Each texel takes the colour of the middle texel by luma of the 5 x 5
    around it: the local ground a fleck stands out from."""
    stack = np.stack([shifted(a, dy, dx) for dy in range(-2, 3) for dx in range(-2, 3)])
    order = np.argsort(stack @ LUMA, axis=0, kind="stable")[len(stack) // 2]
    h, w = a.shape[:2]
    return stack[order, np.arange(h)[:, None], np.arange(w)[None, :]]


def dabs(orig: np.ndarray, base: np.ndarray) -> np.ndarray:
    """Put the original's brightest flecks back into `base` as two-texel
    dabs (each with its brightest neighbour), the brightest above its
    ground first, none touching another, until DAB_SHARE of the light the
    filter took is back."""
    h, w = base.shape[:2]
    lum_o, out = linear(orig * 255) @ LUMA, base.copy()
    lum = linear(out * 255) @ LUMA
    mean = lum.mean()
    target = mean + (lum_o.mean() - mean) * DAB_SHARE
    above = lum_o - linear(median5(orig) * 255) @ LUMA
    taken = np.zeros((h, w), bool)
    for flat in np.argsort(-above, axis=None, kind="stable"):
        y, x = divmod(int(flat), w)
        if above[y, x] <= 0 or mean >= target:
            break
        if taken[np.ix_([(y + d) % h for d in (-1, 0, 1)], [(x + d) % w for d in (-1, 0, 1)])].any():
            continue
        dy, dx = max(((0, 1), (0, -1), (1, 0), (-1, 0)), key=lambda d: lum_o[(y + d[0]) % h, (x + d[1]) % w])
        for yy, xx in ((y, x), ((y + dy) % h, (x + dx) % w)):
            mean += (lum_o[y, x] - lum[yy, xx]) / (h * w)
            lum[yy, xx] = lum_o[y, x]
            out[yy, xx] = orig[y, x]
            taken[yy, xx] = True
    return out


def with_mean_of(orig: np.ndarray, a: np.ndarray) -> np.ndarray:
    """`a` brought, by a gain per channel in linear light, to `orig`'s mean
    colour."""
    lo, la = linear(orig * 255), linear(a * 255)
    gain = lo.reshape(-1, 3).mean(0) / np.maximum(la.reshape(-1, 3).mean(0), 1e-9)
    return to_srgb(la * gain)


def oklab(rgb: np.ndarray) -> np.ndarray:
    lms = np.cbrt(linear(rgb * 255) @ np.array([
        [0.4122214708, 0.5363325363, 0.0514459929],
        [0.2119034982, 0.6806995451, 0.1073969566],
        [0.0883024619, 0.2817188376, 0.6299787005],
    ]).T)
    return lms @ np.array([
        [0.2104542553, 0.7936177850, -0.0040720468],
        [1.9779984951, -2.4285922050, 0.4505937099],
        [0.0259040371, 0.7827717662, -0.8086757660],
    ]).T


def weighted(rgb: np.ndarray) -> np.ndarray:
    """Colours as OKLab, colour weighed CHROMA_WEIGHT times lightness."""
    return oklab(rgb) * np.array([1.0, CHROMA_WEIGHT, CHROMA_WEIGHT])


def palette(pixels: np.ndarray) -> np.ndarray:
    """PALETTE colours for `pixels` (n x 3, sRGB 0 to 1): spread out from the
    mean colour (each next one the colour furthest from those chosen, so the
    rare flecks get theirs), settled by Lloyd's iterations, each the mean of
    its texels in linear light."""
    lab = weighted(pixels)
    uniq, counts = np.unique(np.round(lab, 6), axis=0, return_counts=True)
    mean = (uniq * counts[:, None]).sum(0) / counts.sum()
    centres = [uniq[int(((uniq - mean) ** 2).sum(1).argmin())]]
    far = ((uniq - centres[0]) ** 2).sum(1)
    while len(centres) < PALETTE:
        centres.append(uniq[int(far.argmax())])
        far = np.minimum(far, ((uniq - centres[-1]) ** 2).sum(1))
    centres = np.array(centres)
    for _ in range(60):
        nearest = ((uniq[:, None, :] - centres[None]) ** 2).sum(2).argmin(1)
        moved = np.array([
            (uniq[nearest == j] * counts[nearest == j, None]).sum(0) / counts[nearest == j].sum()
            if (nearest == j).any() else centres[j]
            for j in range(PALETTE)
        ])
        if np.allclose(moved, centres, atol=1e-9):
            break
        centres = moved
    nearest = ((lab[:, None, :] - centres[None]) ** 2).sum(2).argmin(1)
    lin = linear(pixels * 255)
    return np.array([to_srgb(lin[nearest == j].mean(0)) if (nearest == j).any() else np.zeros(3) for j in range(PALETTE)])


def paint(a: np.ndarray, pal: np.ndarray) -> np.ndarray:
    """`a` in `pal`'s colours (indices), and any texel that matches none of
    its four neighbours joined to the colour most of its eight are."""
    pl = weighted(pal)
    idx = ((weighted(a.reshape(-1, 3))[:, None, :] - pl[None]) ** 2).sum(2).argmin(1).reshape(a.shape[:2])
    n4 = [shifted(idx, dy, dx) for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0))]
    alone = ~np.any([n == idx for n in n4], axis=0)
    n8 = np.stack([shifted(idx, dy, dx) for dy in (-1, 0, 1) for dx in (-1, 0, 1) if dy or dx])
    out = idx.copy()
    for y, x in zip(*np.nonzero(alone)):
        values, counts = np.unique(n8[:, y, x], return_counts=True)
        out[y, x] = values[np.argmax(counts)]
    return out


def calm(textures: dict[str, np.ndarray]) -> tuple[dict[str, np.ndarray], np.ndarray]:
    """A kit's walls and grounds (sRGB, 0 to 255) repainted in patches, in one
    palette (see the top); and that palette (sRGB, 0 to 1)."""
    srgb = {r: textures[r] / 255 for r in CALM_ROLES}
    made = {r: with_mean_of(a, dabs(a, kuwahara(a))) for r, a in srgb.items()}
    pal = palette(np.concatenate([made[r].reshape(-1, 3) for r in CALM_ROLES]))
    idx = {r: paint(made[r], pal) for r in CALM_ROLES}
    # One gain for the palette brings the kit's calmed surfaces, together,
    # back to their mean light as painted.
    mean = lambda colours: np.mean([linear(colours[r]).reshape(-1, 3).mean(0) for r in CALM_ROLES], axis=0)  # noqa: E731
    gain = mean(textures) / np.maximum(mean({r: pal[idx[r]] * 255 for r in CALM_ROLES}), 1e-9)
    pal = to_srgb(linear(pal * 255) * gain)
    return {r: np.round(pal[idx[r]] * 255).astype(np.uint8) for r in CALM_ROLES}, pal


def lab_to_linear(lab: np.ndarray) -> np.ndarray:
    """OKLab back to linear sRGB (`oklab`'s inverse)."""
    m1 = np.array([
        [0.4122214708, 0.5363325363, 0.0514459929],
        [0.2119034982, 0.6806995451, 0.1073969566],
        [0.0883024619, 0.2817188376, 0.6299787005],
    ])
    m2 = np.array([
        [0.2104542553, 0.7936177850, -0.0040720468],
        [1.9779984951, -2.4285922050, 0.4505937099],
        [0.0259040371, 0.7827717662, -0.8086757660],
    ])
    lms = lab @ np.linalg.inv(m2).T
    return np.maximum(lms, 0) ** 3 @ np.linalg.inv(m1).T


def mean_lab(a: np.ndarray) -> np.ndarray:
    """The OKLab colour of a texture's mean linear colour (sRGB, 0 to 255)."""
    return oklab(to_srgb(linear(a).reshape(-1, 3).mean(0)))


def recolour(piece: np.ndarray, host: np.ndarray, pal: np.ndarray) -> np.ndarray:
    """`piece` (sRGB, 0 to 255) carved from `host`'s own stone: its OKLab
    lightness brought to the host's mean, its relief (the carving's incised
    lines, as a ratio to its own mean) kept RELIEF times as deep, and GRAIN
    of the host's lightness grain added, texel for texel (the face shows both
    at the same place); its colour the host's mean hue, leaning at most
    LEAN_DEG toward its own, at the host's chroma for its lightness, plus
    RECOLOUR_KEEP of its own variation; then painted in the kit's own
    colours `pal`. (Moving each texel onto the host's per-texel colours
    instead left a plaque 35 degrees off a speckled rock under the torch: a
    speckled host's mean texel is not the colour of its mean.)"""
    p, h = oklab(piece / 255), oklab(host / 255)
    lp, lh = p[..., 0], h[..., 0]
    light = lh.mean() + RELIEF * (lp * (lh.mean() / lp.mean()) - lh.mean()) + GRAIN * (lh - lh.mean())
    hm, pm = mean_lab(host), mean_lab(piece)
    host_hue, own_hue = math.atan2(hm[2], hm[1]), math.atan2(pm[2], pm[1])
    lean = (own_hue - host_hue + math.pi) % (2 * math.pi) - math.pi
    hue = host_hue + max(-math.radians(LEAN_DEG), min(math.radians(LEAN_DEG), lean))
    chroma = math.hypot(hm[1], hm[2]) / hm[0]
    own = p[..., 1:].reshape(-1, 2).mean(0)
    lab = np.stack(
        [
            light,
            math.cos(hue) * chroma * light + RECOLOUR_KEEP * (p[..., 1] - own[0]),
            math.sin(hue) * chroma * light + RECOLOUR_KEEP * (p[..., 2] - own[1]),
        ],
        -1,
    )
    srgb = to_srgb(lab_to_linear(lab))
    return np.round(pal[paint(srgb, pal)] * 255)


def lightness(a: np.ndarray) -> np.ndarray:
    """Each texel's OKLab lightness (sRGB, 0 to 255)."""
    return oklab(a / 255)[..., 0]


def contrast(a: np.ndarray) -> float:
    """The spread of a texture's OKLab lightness over its mean."""
    l = lightness(a)
    return float(l.std() / l.mean())


def lit_hue(a: np.ndarray, gain: float, kid: str) -> tuple[float, float]:
    """The OKLab hue (degrees) and chroma of a texture's mean colour at
    `gain`, lit by the stage's torch."""
    torch = linear(np.array(TORCH[kid]) * 255)
    lab = oklab(to_srgb(linear(a).reshape(-1, 3).mean(0) * gain * torch))
    return math.degrees(math.atan2(lab[2], lab[1])) % 360, math.hypot(lab[1], lab[2])


def hue_gap(a: float, b: float) -> float:
    d = abs(a - b) % 360
    return min(d, 360 - d)


def capped(gain: float, piece: np.ndarray, wall: np.ndarray, wall_gain: float, most: float) -> float:
    """The largest gain up to `gain` at which `piece`'s mean lightness is no
    more than `most` times `wall`'s at `wall_gain` (lightness scales as the
    cube root of a linear gain)."""
    return min(gain, wall_gain * (most * lightness(wall).mean() / lightness(piece).mean()) ** 3)


def noise(a: np.ndarray) -> float:
    """Mean |luma - 3 x 3 mean luma| of a tiling texture (sRGB, 0 to 255)."""
    l = (a / 255) @ [0.299, 0.587, 0.114]
    return float(np.abs(l - sum(shifted(l, dy, dx) for dy in (-1, 0, 1) for dx in (-1, 0, 1)) / 9).mean())


def arch(wall: np.ndarray, struct: np.ndarray, members: float | None = None) -> np.ndarray:
    """The stairs' arch, one 128 px tile: a dark arched opening in the wall,
    ringed by the structure surface wrapped round it, three repeats from foot
    to foot, with dark voussoir joints over the top.

    The game draws it at the wall's gain. With `members` (the structure's
    gain over the wall's, for the INTEGRATED kits), the ring is cut in the
    value the kit's other members have against the wall, and never more than
    1.05 times the wall's: no gain of its own lifts it. Without, it is kept
    at least 1.2 times as bright as the wall (as the crypt's and the haunted
    halls' are, until their loops draw their own)."""
    s = SIZE
    yy, xx = np.mgrid[0:s, 0:s] + 0.5
    cx, spring, radius, ring_w = 64.0, 60.0, 40.0, 12.0
    d = np.hypot(xx - cx, yy - spring)
    inside = (np.abs(xx - cx) < radius) & ((yy > spring) | (d < radius))
    outer = (np.abs(xx - cx) < radius + ring_w) & ((yy > spring) | (d < radius + ring_w))
    ring = outer & ~inside
    out = wall.copy()
    # The opening: the wall's darkest tone, falling toward black in the middle
    # and toward the floor.
    dark = np.percentile(wall.reshape(-1, 3), 5, axis=0)
    depth = (1 - np.abs(xx - cx) / radius) * 0.6 + yy / s * 0.4
    out[inside] = (dark * 0.45 * (1 - depth[..., None] * 0.9))[inside]
    # The ring: u runs along the arch from foot to foot, v across the ring.
    ang = np.arctan2(yy - spring, xx - cx)
    across = np.where(yy > spring, (np.abs(xx - cx) - radius) / ring_w, (d - radius) / ring_w)
    arc_top = math.pi * radius
    leg = s - spring
    along = np.where(
        yy > spring,
        np.where(xx < cx, s - yy, leg + arc_top + (yy - spring)),
        leg + (ang + math.pi) * radius,
    )
    total = 2 * leg + arc_top
    u = np.clip((along / total) * 3.0 % 1.0, 0, 0.999)
    v = np.clip(across, 0, 0.999)
    ring_px = struct[(v * s).astype(int), (u * s).astype(int)]
    if members is None:
        # The ring stays at least 1.2 times as bright as the wall around it.
        k = max(1.0, 1.2 * luma(wall).mean() / max(luma(ring_px[ring]).mean(), 1.0))
        out[ring] = np.minimum(ring_px[ring] * k, 255)
    else:
        # In linear light: the members' own ratio to the wall, at most 1.05.
        ratio = luminance(ring_px[ring]) / luminance(wall)
        k = min(members, 1.05 / ratio)
        out[ring] = to_srgb(linear(ring_px[ring]) * k) * 255
        # A shadow line where the ring meets the wall: its joint, shaded, so
        # a ring in its wall's own value still reads as a member set in it.
        edge = ring & (across >= 1 - 1.5 / ring_w)
        out[edge] = dark * 0.8
    joint = ring & (yy <= spring) & (np.abs(np.sin(ang * 4.5)) < 0.12)
    out[joint] = dark
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


def best_band(a: np.ndarray) -> tuple[float, float]:
    """The TRIM_SPAN-high window of a texture whose left and right columns
    meet best (lowest wrap ratio), the busiest window breaking ties. Returns
    (band, ratio): band is the window's bottom V, as the trims read it."""
    l = luma(a)
    win = round(TRIM_SPAN * SIZE)
    best = None
    for top in range(0, SIZE - win + 1):
        rows = l[top : top + win]
        seam = np.abs(rows[:, 0] - rows[:, -1]).mean()
        inner = np.abs(np.diff(rows, axis=1)).mean()
        ratio = seam / max(inner, 1e-6)
        energy = np.abs(np.diff(rows, axis=0)).mean() + inner
        key = (round(ratio, 3), -energy)
        if best is None or key < best[0]:
            best = (key, top, ratio)
    _, top, ratio = best
    return (top + win) / SIZE, ratio


def busiest_band(a: np.ndarray) -> float:
    """A tiling wall's most textured TRIM_SPAN window (any window wraps)."""
    l = luma(a)
    win = round(TRIM_SPAN * SIZE)
    energy = [np.abs(np.diff(l[t : t + win], axis=0)).mean() + np.abs(np.diff(l[t : t + win], axis=1)).mean() for t in range(0, SIZE - win + 1)]
    top = int(np.argmax(energy))
    return (top + win) / SIZE


def foliage() -> None:
    for name in ["fern", "vines"]:
        im = Image.open(ASSETS / f"ruins/{name}.png").convert("RGBA")
        small = im.resize((64, 64), Image.BOX)
        r, g, b, a = small.split()
        a = a.point(lambda x: 255 if x >= 128 else 0)
        save_png(Image.merge("RGBA", (r, g, b, a)), OUT / f"foliage/{name}.png")


def vent() -> None:
    """Copy the vents' rock, checking the manifest calls it a bounded span:
    a one-off patch, which is how the vents use it."""
    kid, slot = VENT
    if kid in PAINTED:
        # Drawn with the rest of the place's rock (its tool's `vent`).
        return
    manifest = json.loads((KIT / f"themes/{kid}/material_manifest.json").read_text())
    material = next(m for m in manifest["materials"] if m["slot"] == slot)
    assert material["repeat_classification"] == "bounded_span_original_not_seamless", (kid, slot)
    assert material["colorspace"] == "sRGB", (kid, slot)
    src = KIT / f"themes/{kid}" / material["files"]["128"]
    with Image.open(src) as im:
        assert im.size == (SIZE, SIZE), (kid, slot, im.size)
    dst = OUT / f"{kid}/vent.png"
    if not (dst.exists() and filecmp.cmp(src, dst, shallow=False)):
        shutil.copyfile(src, dst)


POOL_HELPER = """use crate::dream_pool::THEMES;

/// A kit the dream pool already embeds: its textures, not a second copy.
const fn pooled(id: &str) -> [&'static [u8]; 4] {
    let mut i = 0;
    while i < THEMES.len() {
        if eq(THEMES[i].id, id) {
            return THEMES[i].textures;
        }
        i += 1;
    }
    panic!("a pooled stage kit is missing from the dream pool");
}

const fn eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

"""


def main() -> None:
    kits = []
    for theme, kid in STAGES:
        manifest = json.loads((KIT / f"themes/{kid}/theme-manifest.json").read_text())
        b = manifest["material_bindings"]
        files = {}
        for role in ROLES:
            m = b[role]
            assert m["uv_mode"] == UV_MODES[role], (kid, role, m["uv_mode"])
            assert m["color_space"] == "sRGB", (kid, role)
            path = KIT / m["low_memory_basecolor"]
            with Image.open(path) as im:
                assert im.size == (SIZE, SIZE), (kid, role, im.size)
            files[role] = path
        own = kid in PAINTED
        pooled = kid in POOL and not own
        assert not (pooled and kid in CALM), f"{kid}: the dreams share its textures as painted"
        painted = {r: load(OUT / f"{kid}/{r}.png" if own else files[r]) for r in ROLES}
        calmed, pal = calm(painted) if kid in CALM else ({}, None)
        if kid in RECOLOUR:
            assert kid in CALM and kid in INTEGRATED, f"{kid}: recolouring needs its calmed palette"
            calmed.update({r: recolour(painted[r], calmed["wall"].astype(float), pal).astype(np.uint8) for r in RECOLOUR[kid]})
        if own:
            tool, extras = PAINTED[kid]
            for extra in extras:
                assert (OUT / f"{kid}/{extra}.png").exists(), f"{kid}: run {tool} first"
        elif pooled:
            # Already embedded for the dreams: the very same files, reused.
            for role in ROLES:
                same = ASSETS / f"dream/themes/{kid}/{role}.png"
                assert filecmp.cmp(files[role], same, shallow=False), f"{kid}/{role} differs from the dream pool's copy"
        else:
            for role in ROLES:
                dst = OUT / f"{kid}/{role}.png"
                dst.parent.mkdir(parents=True, exist_ok=True)
                if role in DRAWN.get(kid, ("", ()))[1]:
                    assert dst.exists(), f"{kid}: run {DRAWN[kid][0]} first"
                    continue
                if role in calmed:
                    save_png(Image.fromarray(calmed[role]), dst)
                elif not (dst.exists() and filecmp.cmp(files[role], dst, shallow=False)):
                    shutil.copyfile(files[role], dst)
        for role, a in calmed.items():
            how = "recoloured" if role in RECOLOUR.get(kid, ()) else "calmed"
            print(f"{theme:10s} {kid:22s} {role} {how}: noise {noise(painted[role]):.3f} -> {noise(a.astype(float)):.3f}")
        wall, ground, structure, detail = ({**painted, **calmed}[r].astype(float) for r in ROLES)
        band, ratio = best_band(structure)
        if own:
            band = OWN_BAND[kid]
        from_wall = not own and (ratio > WRAP_LIMIT or kid in TRIM_FROM_WALL)
        if from_wall:
            band = busiest_band(wall)
        kits.append((theme, kid, pooled, band, from_wall, own))
        # The rows of its texture a trim shows (V = band down to band - span,
        # V 0 the top row).
        bottom = round(band * SIZE)
        trim_rows = (wall if from_wall else structure)[bottom - round(TRIM_SPAN * SIZE) : bottom]
        gains = {
            "wall": TARGETS["wall"] / luminance(wall),
            "ground": TARGETS["ground"] / luminance(ground),
            "structure": TARGETS["wall"] / luminance(structure),
            "detail": TARGETS["wall"] / luminance(detail),
            "trim": TARGETS["trim"] / luminance(trim_rows),
            "wall-as-ceiling": TARGETS["ceiling"] / luminance(wall),
            "structure-as-ceiling": TARGETS["ceiling"] / luminance(structure),
            "structure-as-stairs": TARGETS["stairs"] / luminance(structure),
            "ground-as-stairs": TARGETS["stairs"] / luminance(ground),
        }
        shown = {k: min(GAIN_LIMITS[1], max(GAIN_LIMITS[0], math.sqrt(v))) for k, v in gains.items()}
        pieces = {"structure": structure, "detail": detail, "trim": trim_rows}
        if kid in INTEGRATED:
            # No piece lighter than its wall: capped against it, and no floor
            # under the pieces (the floor is what lifted the bone). A trim is
            # its wall's own stone, set at its lightness (as near as the gain
            # limit lets it): darker, it ran along the wall as a dark band.
            for role, piece in pieces.items():
                gain = min(GAIN_LIMITS[1], math.sqrt(gains[role]))
                if role == "trim":
                    gain = GAIN_LIMITS[1]
                most = MEMBERS.get(kid, MOST[role]) if role == "structure" else MOST[role]
                shown[role] = capped(gain, piece, wall, shown["wall"], most)
        trims = "wall band" if from_wall else "structure band"
        print(f"{theme:10s} {kid:22s} trims: {trims} at V {band:.3f} (structure wrap ratio {ratio:.2f})")
        print("    gains: " + ", ".join(f"{k} {v:.2f}" for k, v in shown.items()))
        # Each piece against its wall: lightness, contrast and lit hue, each
        # breach of the rule marked (only the INTEGRATED kits must keep it).
        wall_l, wall_c = lightness(wall).mean() * shown["wall"] ** (1 / 3), contrast(wall)
        wall_h, wall_ch = lit_hue(wall, shown["wall"], kid)
        for role, piece in pieces.items():
            l = lightness(piece).mean() * shown[role] ** (1 / 3) / wall_l
            c = contrast(piece) / wall_c
            h, ch = lit_hue(piece, shown[role], kid)
            gap = hue_gap(h, wall_h) if min(ch, wall_ch) >= 0.03 else 0.0
            marks = [
                "<<" if l > MOST[role] + 0.005 else "",
                "<<" if not CONTRAST_BAND[0] <= c <= CONTRAST_BAND[1] else "",
                "<<" if gap > HUE_MOST else "",
            ]
            print(f"      {role:9s} lightness x{l:.2f}{marks[0]:2s} contrast x{c:.2f}{marks[1]:2s} lit hue gap {gap:3.0f}{marks[2]}")
        if not own:
            members = shown["structure"] / shown["wall"] if kid in INTEGRATED else None
            save_png(Image.fromarray(arch(wall, structure, members)), OUT / f"{kid}/arch.png")
    foliage()
    vent()

    entries = []
    for theme, kid, pooled, band, from_wall, own in kits:
        if pooled:
            textures = f'pooled("{kid}")'
        else:
            textures = "[" + ", ".join(f'include_bytes!("../assets/stages/{kid}/{r}.png")' for r in ROLES) + "]"
        ceiling = f'Some(include_bytes!("../assets/stages/{kid}/ceiling.png"))' if own else "None"
        entries.append(
            f"""    // Theme::{theme}
    StageKit {{
        id: "{kid}",
        textures: {textures},
        ceiling: {ceiling},
        arch: include_bytes!("../assets/stages/{kid}/arch.png"),
        trim_band: {band:.4f},
        trim_from_wall: {"true" if from_wall else "false"},
    }},
"""
        )
    # The helper that shares a kit's textures with the dream pool, only
    # where a stage still wears one of the pool's kits as painted.
    pool = POOL_HELPER if any(k[2] for k in kits) else ""
    source = f"""//! The dungeon stages' painted kits, one per Theme in Theme::ALL order.
//! Generated by tools/make_stage_kits.py from the Dreamscape theme kits
//! (the crypt's own stone is tools/make_crypt_stage.py's, the catacombs'
//! tools/make_catacombs_stage.py's, the tombs' tools/make_tombs_stage.py's,
//! the Ember deep's tools/make_ember_stage.py's, the haunted halls'
//! tools/make_haunted_stage.py's); do not edit.
//! Diffuse art only: no normal, ORM, height or emission maps are derived
//! from the kits' colours.

/// A stage's kit: its four textures (wall, ground, structure, detail; 128 px
/// a cell), its stairs' arch, and where its trims read their band.
pub struct StageKit {{
    pub id: &'static str,
    pub textures: [&'static [u8]; 4],
    /// A ceiling painted for the stage; without one a ceiling is cut from
    /// the wall or the structure (`level.rs`).
    pub ceiling: Option<&'static [u8]>,
    pub arch: &'static [u8],
    /// The bottom V of the band the trims show (they span TRIM_SPAN above it).
    pub trim_band: f32,
    /// The band comes from the wall texture: the structure's edges would
    /// meet with a seam on every cell, or its look along a trim belies it
    /// (the bone cavern's rib bone read as a wooden beam).
    pub trim_from_wall: bool,
}}

{pool}pub const KITS: [StageKit; 6] = [
{"".join(entries)}];

/// Vines and fern for the stages, 64 px with hard alpha.
pub const FERN: &[u8] = include_bytes!("../assets/stages/foliage/fern.png");
pub const VINES: &[u8] = include_bytes!("../assets/stages/foliage/vines.png");

/// The ember deep's lava vents: a molten pool and its cracks drawn by
/// tools/make_ember_stage.py (128 px, a bounded surface: it clamps).
pub const VENT: &[u8] = include_bytes!("../assets/stages/{VENT[0]}/vent.png");

/// The haunted halls' lancet window: leaded glass, 64 x 128, its pointed
/// head cut out (alpha), drawn by tools/make_haunted_stage.py.
pub const LANCET: &[u8] = include_bytes!("../assets/stages/{LANCET}/window.png");

/// The haunted halls' second wall (their courses laid again with other
/// stones, so a hall's walls do not repeat cell after cell) and their
/// damask lying flat as a rug, drawn by tools/make_haunted_stage.py.
pub const HAUNTED_WALL2: &[u8] = include_bytes!("../assets/stages/{LANCET}/wall2.png");
pub const HAUNTED_RUG: &[u8] = include_bytes!("../assets/stages/{LANCET}/rug.png");

/// The haunted halls' wall candelabrum: wrought iron and three wax
/// candles, 56 x 40 (alpha), drawn by tools/make_haunted_stage.py.
pub const HAUNTED_CANDELABRUM: &[u8] = include_bytes!("../assets/stages/{LANCET}/candelabrum.png");

/// The haunted halls' moon grate: a quatrefoil of tracery with an iron
/// grille, 64 x 64, its openings the only texels dark enough to glow,
/// drawn by tools/make_haunted_stage.py.
pub const HAUNTED_GRATE: &[u8] = include_bytes!("../assets/stages/{LANCET}/grate.png");
"""
    formatted = subprocess.run(["rustfmt", "--edition", "2024", "--emit", "stdout"], input=source, capture_output=True, text=True, check=True).stdout
    # The tests written by hand under the table (the places' grain) are
    # kept as they stand.
    tests = "\n#[cfg(test)]\nmod tests {"
    if RUST.exists() and tests in RUST.read_text():
        formatted += tests + RUST.read_text().split(tests, 1)[1]
    if not RUST.exists() or RUST.read_text() != formatted:
        RUST.write_text(formatted)
    print(f"wrote {RUST.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
