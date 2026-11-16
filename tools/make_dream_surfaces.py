#!/usr/bin/env python3
"""Paint the dream rooms' surfaces into their sky's light.

Each pool theme of the patchwork dreams (`tools/make_patchwork.py`) has four
role textures from the Dreamscape kit: wall, ground, structure and detail.
As the kit drew them, each was its own colour, so a room's walls, floor and
members read as panels from four boxes. Here every one is regraded into the
one hue family of its room's sky (`SKIES` in make_patchwork.py): its values
kept, its colours taken from a ramp that runs from the zenith's deep colour
in the shadows to the horizon's glow in the lights, keeping only a little of
the kit's own hue, so wall, floor and members differ by value and grain, as
the pieces of one built place do, and all of them take the light of the sky
over them.

Values are laid in a few steps per role (the kit's paint is a smooth,
fine-grained noise, which reads as mush at 320 x 240): each role has its own
range, the walls darker than the haze so they stand against it, the members
darker still, the floor a little lighter, the detail panels lightest. The
kit's own texel grain survives the steps as speckle between neighbouring
tones, and a seeded texel grain of up to half a step is laid on before
them, so no block is a flat fill (every surface measures 0.06 or more in
its blocks: median |Laplacian| over the local mean).

The kit's 256 px variants are used (128 px to the metre, as every place is
drawn): the wall and the ground repeat every 2 m. Where the kit's paint read
as a smear in the rooms, the surface is drawn instead (`DRAWN`,
`dream_masonry.py`): coursed stone, flags and riveted plates, then graded
the same way. The toy world alone keeps most of its toys' own colours
(`KEEP`).

    python3 tools/make_dream_surfaces.py

is run by make_patchwork.py after it lays the floors; it writes
crates/zrpg/assets/dream/themes/<theme>/<role>.png. NumPy and Pillow.
"""
from __future__ import annotations

import json
import sys
import zlib
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dream_masonry as masonry  # noqa: E402
from make_patchwork import ASSETS, KIT, POOL, ROLES, SKIES  # noqa: E402

# Surfaces drawn here instead of taken from the kit (`dream_masonry.py`):
# where the kit's paint, a smooth fine-grained noise, read as a smear in the
# rooms (its rock, its cracked earth, its ribbed metal, its tiled floors),
# stone you can count, block by block, flags that differ slab to slab, and
# riveted plates. Each is seeded by its theme and role.
DRAWN = {
    "aquatic-living-laboratory": {
        "wall": lambda seed: masonry.ashlar(seed, course=32, lengths=(44, 80)),
        "ground": lambda seed: masonry.flags(seed),
    },
    "golden-plains": {
        "wall": lambda seed: masonry.ashlar(seed, course=32, lengths=(56, 104), spread=0.14, pits=5),
        "ground": lambda seed: masonry.flags(seed, rows=(56, 88), lengths=(64, 128)),
    },
    "clockwork": {
        "wall": lambda seed: masonry.plates(seed),
        "ground": lambda seed: masonry.flags(seed, rows=(40, 64), lengths=(48, 96)),
    },
}

# The toy world is the one room painted in its toys' own colours: its
# planked walls show red, yellow and blue blocks between their boards (the
# kit's own wall, behind its planks), its floor a patchwork in saturated
# squares. Its surfaces keep this much of their own hue (the rest take
# their sky's ramp), so wall, floor and members stay apart by colour as
# well as value; and painted lighter than the others, as toys are.
KEEP = {"lost-toy-world": 0.8}
LIGHTER = {"lost-toy-world": 0.14}
# The forest's members are mossy stone whose moss, drawn large on a way
# on's frame, read as a loud mottle: they are laid in fewer, closer steps.
# The toy world's wood (its planks and the arches round its doorways) is
# laid lighter and in a narrower range than other rooms' members, as its
# kit paints it: warm, light wood that stands off from the dark between
# its planks, never one dim wash with it.
OWN_RANGES = {
    ("enchanted-forest", "structure"): (0.26, 0.48, 4, 0.18),
    ("lost-toy-world", "structure"): (0.36, 0.62, 6, 0.18),
}

# Each role's values: the darkest and lightest it is painted (OKLab L),
# how many steps between, and how much of the kit's own hue it keeps.
RANGES = {
    "wall": (0.30, 0.66, 7, 0.22),
    "ground": (0.32, 0.72, 7, 0.22),
    "structure": (0.22, 0.56, 6, 0.18),
    "detail": (0.34, 0.80, 7, 0.40),
}
# How much texel grain is laid on before the steps (in steps, peak to
# peak).
GRAIN = 0.9
# How saturated the ramp is, against the sky's own colours.
CHROMA = 0.8
BAYER = np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]) / 16.0


def srgb_to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def linear_to_srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def to_oklab(rgb):
    lin = srgb_to_linear(rgb)
    m1 = np.array(
        [[0.4122214708, 0.5363325363, 0.0514459929],
         [0.2119034982, 0.6806995451, 0.1073969566],
         [0.0883024619, 0.2817188376, 0.6299787005]]
    )
    lms = np.cbrt(lin @ m1.T)
    m2 = np.array(
        [[0.2104542553, 0.7936177850, -0.0040720468],
         [1.9779984951, -2.4285922050, 0.4505937099],
         [0.0259040371, 0.7827717662, -0.8086757660]]
    )
    return lms @ m2.T


def from_oklab(lab):
    m2 = np.array(
        [[1.0, 0.3963377774, 0.2158037573],
         [1.0, -0.1055613458, -0.0638541728],
         [1.0, -0.0894841775, -1.2914855480]]
    )
    lms = (lab @ m2.T) ** 3
    m1 = np.array(
        [[4.0767416621, -3.3077115913, 0.2309699292],
         [-1.2684380046, 2.6097574011, -0.3413438944],
         [-0.0041960863, -0.7034186147, 1.7076147010]]
    )
    return linear_to_srgb(lms @ m1.T)


def grade(rgb, sky, ranges, rng, keep=None, lighter=0.0):
    """`rgb` (H x W x 3, sRGB 0..1) regraded into `sky`'s ramp in `ranges`
    (a role's, `RANGES`), its grain drawn from `rng`, keeping `keep` of its
    own hue (the range's share if none is given), its range raised by
    `lighter`."""
    lo, hi, steps, own = ranges
    lo, hi = lo + lighter, min(hi + lighter, 0.9)
    keep = own if keep is None else keep
    lab = to_oklab(rgb)
    light = lab[..., 0]
    # The texture's own values, from its darkest to its lightest few per
    # cent, onto the role's range.
    p_lo, p_hi = np.percentile(light, [2, 98])
    t = np.clip((light - p_lo) / max(p_hi - p_lo, 1e-4), 0, 1)
    # In steps: each texel takes the step below or above by the ordered
    # dither, only where it lies right between two.
    h, w = t.shape
    # A painter's last pass: texel grain of up to half a step either way,
    # so no block is a flat fill of one tone (the kit's smoothest paint,
    # the alabaster, came out of the steps flat).
    e = t * (steps - 1) + (rng.random((h, w)) - 0.5) * GRAIN
    f = e - np.floor(e)
    up = np.clip((f - 0.35) / 0.3, 0, 1)
    thresh = BAYER[np.arange(h)[:, None] % 4, np.arange(w)[None, :] % 4]
    t = np.clip((np.floor(e) + (thresh < up)) / (steps - 1), 0, 1)
    L = lo + (hi - lo) * t
    # The ramp's hue: the zenith's in the shadows, the horizon's in the
    # lights.
    zen, hor = to_oklab(np.array(sky[0])), to_oklab(np.array(sky[1]))
    ab = (zen[1:] * (1 - t[..., None]) + hor[1:] * t[..., None]) * CHROMA
    ab = ab * (1 - keep) + lab[..., 1:] * keep
    out = np.dstack([L, ab])
    return np.clip(from_oklab(out), 0, 1)


def main():
    for theme in POOL:
        manifest = json.loads((KIT / f"themes/{theme}/theme-manifest.json").read_text())
        b = manifest["material_bindings"]
        d = ASSETS / f"themes/{theme}"
        d.mkdir(parents=True, exist_ok=True)
        for role in ROLES:
            seed = zlib.crc32(f"{theme}/{role}".encode())
            drawn = DRAWN.get(theme, {}).get(role)
            if drawn:
                rgb = np.repeat(drawn(seed)[..., None], 3, axis=2)
            else:
                src = KIT / b[role]["low_memory_basecolor"].replace("_128.png", "_256.png")
                rgb = np.asarray(Image.open(src).convert("RGB"), dtype=np.float64) / 255
            rng = np.random.default_rng(seed)
            ranges = OWN_RANGES.get((theme, role), RANGES[role])
            out = grade(rgb, SKIES[theme], ranges, rng, KEEP.get(theme), LIGHTER.get(theme, 0.0))
            out = (out * 255).round().astype(np.uint8)
            Image.fromarray(out, "RGB").save(d / f"{role}.png", optimize=True)
    print(f"{len(POOL)} themes' surfaces graded into their skies")


if __name__ == "__main__":
    main()
