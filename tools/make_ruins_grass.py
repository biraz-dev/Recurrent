#!/usr/bin/env python3
"""Tufts of dry grass and weeds for the ruins, drawn blade by blade.

    python3 tools/make_ruins_grass.py [--preview DIR]

Writes crates/zrpg/assets/ruins/grass.png: a strip of four tufts side by
side, each 64 x 64 texels with its root at the middle of its foot, drawn
as an alpha-masked cutout (the game cuts at 0.5, as it does the kit's
ferns and vines). The game stands them in crossed cards at the feet of
walls and pilasters and in the paving's joints (`ruins.rs`).

Each tuft is a fan of blades rising from a dark heart: every blade a
curve one or two texels wide, its foot in the shade of the tuft, its
middle a muted green, its tip bleached to straw by the sun; a seed head
or two on the taller ones; and the third and fourth tufts a low weed of
broad leaves. The greens are the moss's and the ferns' family, never
brighter than the sand they grow from. Deterministic; requires NumPy and
Pillow.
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
OUT = ROOT / "crates/zrpg/assets/ruins/grass.png"
SIZE = 64
TUFTS = 4
# Dark at the heart to the sun-bleached tips: shade, two greens, an olive,
# straw and pale straw.
BLADE = np.array(
    [(30, 38, 20), (48, 62, 28), (72, 88, 36), (106, 114, 50), (150, 138, 78), (186, 170, 108)],
    dtype=np.uint8,
)


def blade(px, alpha, rng, root_x: float, lean: float, height: float, wide: int) -> None:
    """One blade from the root at the foot, curving over as it rises:
    `lean` its sideways reach at the tip (texels), `height` how tall."""
    steps = int(height * 1.6)
    for i in range(steps):
        f = i / max(steps - 1, 1)
        y = SIZE - 1 - f * height
        x = root_x + lean * f * f
        tone = 0 if f < 0.18 else (1 if f < 0.4 else (2 if f < 0.65 else (3 if f < 0.85 else 4)))
        if f > 0.9 and rng.random() < 0.5:
            tone = 5
        w = wide if f < 0.6 else 1
        for k in range(w):
            xx, yy = int(round(x)) + k, int(round(y))
            if 0 <= xx < SIZE and 0 <= yy < SIZE:
                # The blade's right edge a tone lighter where it is lit.
                px[yy, xx] = BLADE[min(tone + (1 if k == w - 1 and w > 1 and tone < 4 else 0), 5)]
                alpha[yy, xx] = 255


def grass(rng, px, alpha, blades: int, tall: float) -> None:
    root = SIZE / 2
    for _ in range(blades):
        x0 = root + rng.normal(0, 4.0)
        lean = (x0 - root) * rng.uniform(1.2, 3.0) + rng.normal(0, 4)
        h = tall * rng.uniform(0.45, 1.0) * (1.0 - abs(x0 - root) / 20)
        blade(px, alpha, rng, x0, lean, max(h, 6), int(rng.integers(1, 3)))
    # Seed heads on the tallest: a few straw texels at a tip.
    for _ in range(int(rng.integers(1, 4))):
        x = int(root + rng.normal(0, 6))
        y = int(SIZE - tall * rng.uniform(0.85, 1.05))
        for dy in range(4):
            for dx in (0, 1):
                if 0 <= y + dy < SIZE and 0 <= x + dx < SIZE and rng.random() < 0.8:
                    px[y + dy, x + dx] = BLADE[5 if dx == 1 else 4]
                    alpha[y + dy, x + dx] = 255


def weed(rng, px, alpha, leaves: int, reach: float) -> None:
    """A low weed: broad pointed leaves fanning from the root, each dark
    along its midrib's underside and lit along its upper edge."""
    root = SIZE / 2
    for i in range(leaves):
        ang = np.pi * (0.12 + 0.76 * (i + rng.uniform(0.2, 0.8)) / leaves)
        length = reach * rng.uniform(0.6, 1.0)
        for s in np.linspace(0, 1, int(length * 2)):
            cx = root + np.cos(ang) * length * s
            cy = SIZE - 1 - np.sin(ang) * length * s * 0.8 - 6 * s * (1 - s)
            half = 3.2 * np.sin(np.pi * min(s * 1.2, 1.0))
            for t in np.linspace(-half, half, int(half * 2) + 2):
                x = int(round(cx - np.sin(ang) * t))
                y = int(round(cy - np.cos(ang) * t * 0.8))
                if 0 <= x < SIZE and 0 <= y < SIZE:
                    tone = 1 if t < -half * 0.3 else (2 if t < half * 0.5 else 3)
                    if s < 0.15:
                        tone = 0
                    px[y, x] = BLADE[tone]
                    alpha[y, x] = 255


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write the strip enlarged on a dark ground")
    a = p.parse_args()
    rng = np.random.default_rng(9501)
    px = np.zeros((SIZE, SIZE * TUFTS, 3), dtype=np.uint8)
    alpha = np.zeros((SIZE, SIZE * TUFTS), dtype=np.uint8)
    for i in range(TUFTS):
        tp = np.zeros((SIZE, SIZE, 3), dtype=np.uint8)
        ta = np.zeros((SIZE, SIZE), dtype=np.uint8)
        if i < 2:
            grass(rng, tp, ta, 26 if i == 0 else 16, 52 if i == 0 else 34)
        else:
            weed(rng, tp, ta, 7 if i == 2 else 5, 24 if i == 2 else 18)
            grass(rng, tp, ta, 6, 22)
        px[:, i * SIZE : (i + 1) * SIZE] = tp
        alpha[:, i * SIZE : (i + 1) * SIZE] = ta
    # Where nothing grows, the colour of the tuft's shade, so mips that
    # reach past a blade's edge darken toward it, not toward black.
    rgba = np.dstack([np.where(alpha[..., None] > 0, px, BLADE[0]), alpha])
    kits.save_png(Image.fromarray(rgba, "RGBA"), OUT)
    print(f"grass {rgba.shape[1]} x {rgba.shape[0]}  cover {float((alpha > 0).mean()):.3f}")
    if a.preview:
        a.preview.mkdir(parents=True, exist_ok=True)
        ground = Image.new("RGBA", (rgba.shape[1], rgba.shape[0]), (60, 60, 80, 255))
        ground.alpha_composite(Image.fromarray(rgba, "RGBA"))
        ground.resize((rgba.shape[1] * 4, rgba.shape[0] * 4), Image.NEAREST).save(a.preview / "grass.png")


if __name__ == "__main__":
    main()
