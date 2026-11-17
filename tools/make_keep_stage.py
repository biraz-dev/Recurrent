#!/usr/bin/env python3
"""The fallen keep's crazy-paved flags, set again from its kit's own.

    python3 tools/make_keep_stage.py [--kit DIR] [--preview DIR]

The keep wears its kit's paint as it was painted (slate ashlar, oak and
iron, gritty texel by texel: the grain every place is held to), all but
its floor. The kit's flags are good stone, but their joints were filled
with a pale ochre mortar twice as light as the stones and warmer than
anything else in the place: under the keep's amber light the floor read as
a net of bright orange lines, the loudest thing in every room, lighter
than the stones it was meant to sit between. Here the same flags are set
again, nothing else touched:

- The joints sink. Each joint texel keeps its own grain but falls to a
  share of the stone beside it (`JOINT_LIGHT`), its colour drawn most of
  the way to a dark umber (`JOINT_UMBER`, `JOINT_KEEP`): the shade
  between flags, in the place's one warm family, never a line drawn on
  them. Where a joint widens it is darkest in its middle, a hair lighter
  at its lips (`LIP`), as mortar worn below its stones is.
- Every flag is cut: the texel row along its edge toward the light
  (`ARRIS`) catches it and the row along its far edge falls into shade
  (`SHADED`), so each flag reads as a stone with an arris, crisp at the
  pixel, and the joints as cuts between stones.
- Every flag is its own stone. Each one (found by its joints, wrapping
  round the tile as the floor does) takes its own value, a step lighter or
  darker than the next (`FLAG_STEP`), and a slight lean warmer or cooler
  (`FLAG_LEAN`), from a fixed hash of its place, so a floor is flags you
  can count, not one grey with lines across it. Their grain is the kit's,
  multiplied, never smoothed; the cool slate takes a little umber
  (`FLAG_WARM`), the warmth the pale joints gave it.

Deterministic: the same kit gives the same floor. Nothing is filtered or
scaled; the tile wraps on itself as before. `tools/make_stage_kits.py`
leaves this file as it stands (its `DRAWN`).
"""

from __future__ import annotations

import argparse
import hashlib
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
KIT = ROOT / "art/kits/dreamscape-modular-v1"
SOURCE = "Recurant_55_Theme_Kits_Essentials/themes/armory/materials/ground_diffuse_128.png"
OUT = ROOT / "crates/zrpg/assets/stages/armory/ground.png"
LUMA = np.array([0.2126, 0.7152, 0.0722])

# A texel is joint where it is this much warmer (red over blue, sRGB) than
# the slate, or this light and at all warm.
JOINT_WARM = 0.06
JOINT_PALE = (0.33, 0.02)
# A joint falls to this share of the stone's middle lightness...
JOINT_LIGHT = 0.5
# ...its colour drawn this far toward a dark umber (sRGB)...
JOINT_UMBER = np.array([0.15, 0.115, 0.085])
JOINT_KEEP = 0.35
# ...and a joint texel with stone on either side of it (a lip) keeps this
# much more light than one deep in a wide joint.
LIP = 1.25
# Each flag's value lies within this much either way of the stones' own,
# and leans this far warmer or cooler.
FLAG_STEP = 0.17
FLAG_LEAN = 0.025
# The kit's slate is a cool neutral; its pale mortar was what warmed the
# floor. With the joints sunk, the flags themselves take a little of the
# umber (a multiply, so their grain is kept), so the floor stays in the one
# warm family the place's light gives everything.
FLAG_WARM = np.array([1.12, 1.0, 0.84])
# Flags smaller than this (texels) are chips in the joint, set as it is.
SMALLEST = 6
# Each flag is cut, not printed: the texel row along its edge toward the
# light (the joint above or left of it) catches it, this much lighter, and
# the row along its far edge (the joint below or right) falls into the
# joint's shade, so a flag reads as a stone with an arris and the joints as
# cuts between stones, crisp at the pixel.
ARRIS = 1.1
SHADED = 0.75


def joints(a: np.ndarray) -> np.ndarray:
    y = a @ LUMA
    warm = a[..., 0] - a[..., 2]
    return (warm > JOINT_WARM) | ((y > JOINT_PALE[0]) & (warm > JOINT_PALE[1]))


def flags(joint: np.ndarray) -> np.ndarray:
    """Label each flag (4-connected, wrapping round the tile): -1 joint."""
    h, w = joint.shape
    label = np.full((h, w), -1, dtype=int)
    n = 0
    for y0 in range(h):
        for x0 in range(w):
            if joint[y0, x0] or label[y0, x0] >= 0:
                continue
            label[y0, x0] = n
            queue = deque([(y0, x0)])
            while queue:
                y, x = queue.popleft()
                for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    v, u = (y + dy) % h, (x + dx) % w
                    if not joint[v, u] and label[v, u] < 0:
                        label[v, u] = n
                        queue.append((v, u))
            n += 1
    return label


def unit(key: str) -> float:
    """A fixed number in [-1, 1] for `key`."""
    d = hashlib.sha256(key.encode()).digest()
    return int.from_bytes(d[:4], "little") / 0xFFFFFFFF * 2.0 - 1.0


def set_again(src: np.ndarray) -> np.ndarray:
    a = src.astype(float) / 255.0
    joint = joints(a)
    label = flags(joint)
    h, w = joint.shape
    y = a @ LUMA
    stone = float(np.median(y[~joint]))
    out = a.copy()
    # The flags, each its own value and lean (keyed by the flag's first
    # texel in reading order, so the same floor gives the same flags).
    for n in range(label.max() + 1):
        where = label == n
        size = int(where.sum())
        if size < SMALLEST:
            joint |= where
            continue
        first = np.argwhere(where)[0]
        key = f"{first[0]},{first[1]}"
        k = 1.0 + FLAG_STEP * unit("value" + key)
        lean = FLAG_LEAN * unit("lean" + key)
        out[where] = a[where] * FLAG_WARM * k + np.array([lean, 0.0, -lean])
    # The arrises: lit along the edge toward the light, shaded along the
    # far one (a texel with both keeps the light).
    stone_at = ~joint
    lit = stone_at & (np.roll(joint, 1, 0) | np.roll(joint, 1, 1))
    shaded = stone_at & ~lit & (np.roll(joint, -1, 0) | np.roll(joint, -1, 1))
    out[lit] *= ARRIS
    out[shaded] *= SHADED
    # The joints: dark, their own grain kept, umber; lighter at the lips.
    near_stone = np.zeros_like(joint)
    for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        near_stone |= ~np.roll(np.roll(joint, dy, 0), dx, 1)
    jy = y[joint]
    mid = float(np.median(jy))
    for yy, xx in np.argwhere(joint):
        grain = y[yy, xx] / mid
        light = stone * JOINT_LIGHT * grain * (LIP if near_stone[yy, xx] else 1.0)
        own = a[yy, xx] * (light / max(y[yy, xx], 1e-4))
        out[yy, xx] = own * JOINT_KEEP + JOINT_UMBER * (light / float(JOINT_UMBER @ LUMA)) * (1.0 - JOINT_KEEP)
    # The floor as a whole keeps the kit's light (its mean linear
    # luminance, which the game's gain is set from): what the joints gave
    # up, the flags take, so a floor is no darker for being set again.
    lin = lambda c: np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    srgb = lambda c: np.where(c <= 0.0031308, c * 12.92, 1.055 * np.power(c, 1 / 2.4) - 0.055)
    want = float((lin(a) @ LUMA).mean())
    flat = lin(np.clip(out, 0.0, 1.0))
    on = ~joint
    for _ in range(8):
        have = float((flat @ LUMA).mean())
        stone_part = float((flat[on] @ LUMA).sum()) / flat[..., 0].size
        k = 1.0 + (want - have) / max(stone_part, 1e-6)
        flat[on] *= k
    out = srgb(np.clip(flat, 0.0, 1.0))
    return (np.clip(out, 0.0, 1.0) * 255.0 + 0.5).astype(np.uint8)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--kit", type=Path, default=KIT, help="the Dreamscape kit's folder")
    ap.add_argument("--preview", type=Path, help="also write the floor 4x, tiled 2x2, here")
    args = ap.parse_args()
    src = np.asarray(Image.open(args.kit / SOURCE).convert("RGB"))
    floor = set_again(src)
    Image.fromarray(floor).save(OUT, optimize=True)
    print(f"wrote {OUT.relative_to(ROOT)}")
    if args.preview:
        args.preview.mkdir(parents=True, exist_ok=True)
        tiled = np.tile(np.concatenate([src, floor], 1), (2, 1, 1))
        Image.fromarray(tiled).resize((tiled.shape[1] * 3, tiled.shape[0] * 3), Image.NEAREST).save(
            args.preview / "keep-floor.png"
        )


if __name__ == "__main__":
    main()
