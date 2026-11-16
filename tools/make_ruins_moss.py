#!/usr/bin/env python3
"""The ruins' mossy walls, derived from their sandstone.

    python3 tools/make_ruins_moss.py [--preview DIR]

Reads crates/zrpg/assets/ruins/sandstone.png (tools/make_ruins_stone.py)
and writes crates/zrpg/assets/ruins/mossy.png beside it: the same stones,
course for course and texel for texel, where the damp has let moss in.
Moss grows where water stands: in the joints, out of them a texel onto
the faces round them, and over the lowest courses, thickest at the foot
and thinning upward through an ordered dither; the stone under it is a
step darker with the damp. Above about a metre (the ruin's; half a game
unit) only the joints hold any, and from a metre and a half the stone is
clean. Its tones follow the stone's own values (a joint's moss is the
darkest), so the courses still read through it.

The game picks mossy walls per straight run of wall (`ruins.rs`), and
paints both in world space, so a mossy run meets a clean one only at a
corner. Deterministic; requires NumPy and Pillow.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_crypt_stage as mason  # noqa: E402
import make_stage_kits as kits  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/zrpg/assets/ruins/sandstone.png"
OUT = ROOT / "crates/zrpg/assets/ruins/mossy.png"
# Texels to a game unit (two of the kit's metres).
PX = 128
# Moss, dark to light: a muted olive, never brighter than the sand it grows on.
MOSS = np.array([(30, 38, 24), (44, 56, 30), (62, 76, 38), (84, 98, 46), (110, 120, 60)], dtype=float)
# Where a texel counts as a joint (or a deep pit): its luma under this.
JOINT_LUMA = 42
# The heights (texels above the foot) under which the lowest courses take
# moss on their faces, and the joints take any.
FACE_REACH = 100
JOINT_REACH = 200


def mossy(px: np.ndarray) -> np.ndarray:
    h, w = px.shape[:2]
    rng = np.random.default_rng(9401)
    luma = px.astype(float) @ [0.299, 0.587, 0.114]
    joint = luma < JOINT_LUMA
    up = (h - 1 - np.arange(h))[:, None] * np.ones((1, w))
    # Where moss gives way to stone it does so in ragged clumps, never
    # through the ordered dither's screen.
    v = mason.smooth(rng, w, h, 3) + 0.6 * mason.smooth(rng, w, h, 2) + 0.25 * rng.normal(0, 1, (h, w))
    d = np.empty(h * w)
    d[np.argsort(v, axis=None)] = (np.arange(h * w) + 0.5) / (h * w)
    d = d.reshape(h, w)
    patch = mason.smooth(rng, w, h, 14) * 0.6 + mason.smooth(rng, w, h, 4) * 0.4
    # On the faces of the lowest courses.
    face = np.clip(1 - up / FACE_REACH, 0, 1) * 1.3 + patch * 0.6 - 0.2
    on_face = face > 0.35 + 0.5 * d
    # In the joints, and a texel out of them, thinning upward.
    reach = np.clip(1 - up / JOINT_REACH, 0, 1)
    in_joint = joint & (reach * 1.5 + patch * 0.5 > 0.2 + 0.5 * d)
    spill = np.zeros_like(in_joint)
    for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
        spill |= np.roll(in_joint, (dy, dx), (0, 1))
    spill &= ~joint & (rng.random((h, w)) < 0.45 * reach + 0.1)
    on = on_face | in_joint | spill
    # The stone under the moss band darkens a step with the damp.
    damp = (up < FACE_REACH * 1.4) & ~on & (np.clip(1 - up / (FACE_REACH * 1.4), 0, 1) > d * 0.8)
    out = px.astype(float)
    out[damp] *= 0.86
    # Moss tones follow the stone's value, a little jittered.
    t = np.clip(np.floor(luma / 255 * 5.2 + rng.normal(0, 0.45, (h, w))), 0, 4).astype(int)
    t = np.where(joint, np.minimum(t, 1), t)
    out[on] = MOSS[t[on]]
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write it tiled 2 x 2 and enlarged")
    a = p.parse_args()
    px = np.asarray(Image.open(SRC).convert("RGB"))
    out = mossy(px)
    kits.save_png(Image.fromarray(out), OUT)
    print(f"mossy {out.shape[1]} x {out.shape[0]}  luminance {kits.luminance(out.astype(float)):.3f}")
    if a.preview:
        a.preview.mkdir(parents=True, exist_ok=True)
        tiled = np.tile(out, (2, 2, 1))
        Image.fromarray(tiled).resize((tiled.shape[1] * 2, tiled.shape[0] * 2), Image.NEAREST).save(a.preview / "mossy.png")


if __name__ == "__main__":
    main()
