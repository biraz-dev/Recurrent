#!/usr/bin/env python3
"""Measure the light and colour of game screenshots, to accept look changes
against numbers instead of impressions.

    python3 tools/look_metrics.py DIR                 one row per shot
    python3 tools/look_metrics.py BEFORE AFTER        per-shot change, AFTER - BEFORE
    python3 tools/look_metrics.py --noise A B         the noise floor: the same build
                                                      shot twice (torches flicker and
                                                      motes drift between any two)

Shots are window captures of the 320x240 frame scaled by a whole number (as
the lookbook and tour examples save them); the scale is detected and one
pixel per native pixel is sampled. Only the region left of 45% of the width
and above native row 200 is measured, clear of the bars, the spell slots and
the sword. Per shot:

    hi2     brightest-2% sRGB luma (98th percentile)
    key     key:fill, mean linear luminance of the brightest 4% over the darkest 35%
    fill    darkest-35% mean linear luminance
    warm    (R-B)/(R+G+B) over the darkest 30% (below 0: cool shadows)
    spread  saturation-weighted hue spread (0: one hue, 1: hues all round)
    top     mean luma of the top 15% rows over the brightest row (a bright
            ceiling scores near 1)
    lo5     darkest-5% luma (5th percentile)
    hi10    brightest-10% luma (90th percentile)

Requires NumPy and Pillow.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

import numpy as np
from PIL import Image

NATIVE = (320, 240)
KEYS = ["hi2", "key", "fill", "warm", "spread", "top", "lo5", "hi10"]


def native(path: Path) -> np.ndarray:
    im = Image.open(path).convert("RGB")
    w, h = im.size
    scale = w // NATIVE[0]
    if scale < 1 or w != NATIVE[0] * scale or h != NATIVE[1] * scale:
        sys.exit(f"{path}: {w}x{h} is not a whole multiple of {NATIVE[0]}x{NATIVE[1]}")
    a = np.asarray(im, dtype=np.float64) / 255.0
    return a[::scale, ::scale]


def linear(c: np.ndarray) -> np.ndarray:
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def measure(path: Path) -> dict[str, float]:
    a = native(path)[:200, : int(NATIVE[0] * 0.45)]
    px = a.reshape(-1, 3)
    w = np.array([0.2126, 0.7152, 0.0722])
    luma = px @ w
    lum = linear(px) @ w
    order = np.argsort(lum)
    n = len(lum)
    dark35, bright4 = order[: int(n * 0.35)], order[-max(1, int(n * 0.04)) :]
    dark30 = order[: int(n * 0.30)]
    d = px[dark30]
    warm = (d[:, 0] - d[:, 2]).sum() / max(d.sum(), 1e-9)
    mx, mn = px.max(1), px.min(1)
    sat = np.where(mx > 0, (mx - mn) / np.maximum(mx, 1e-9), 0.0)
    r, g, b = px.T
    hue = np.arctan2(np.sqrt(3.0) * (g - b), 2.0 * r - g - b)
    weight = sat.sum()
    spread = 1.0 - abs((sat * np.exp(1j * hue)).sum()) / weight if weight > 0 else 0.0
    rows = (a @ w).mean(1)
    top = rows[: int(len(rows) * 0.15)].mean() / max(rows.max(), 1e-9)
    return {
        "hi2": float(np.percentile(luma, 98)),
        "key": float(lum[bright4].mean() / max(lum[dark35].mean(), 1e-9)),
        "fill": float(lum[dark35].mean()),
        "warm": float(warm),
        "spread": float(spread),
        "top": float(top),
        "lo5": float(np.percentile(luma, 5)),
        "hi10": float(np.percentile(luma, 90)),
    }


def shots(folder: Path) -> dict[str, dict[str, float]]:
    files = sorted(folder.glob("*.png"))
    if not files:
        sys.exit(f"{folder}: no PNG shots")
    return {f.name: measure(f) for f in files}


def fmt(v: float) -> str:
    return f"{v:8.4f}" if abs(v) < 10 else f"{v:8.2f}"


def table(rows: dict[str, dict[str, float]], title: str) -> None:
    print(title)
    print(f"{'shot':40s}" + "".join(f"{k:>8s}" for k in KEYS))
    for name, m in rows.items():
        print(f"{name[:40]:40s}" + "".join(fmt(m[k]) for k in KEYS))


def deltas(a: dict, b: dict) -> dict[str, dict[str, float]]:
    common = [n for n in a if n in b]
    missing = sorted(set(a) ^ set(b))
    if missing:
        print(f"(only in one folder, skipped: {', '.join(missing)})")
    return {n: {k: b[n][k] - a[n][k] for k in KEYS} for n in common}


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("dirs", nargs="+", type=Path)
    p.add_argument("--noise", action="store_true", help="the two folders are the same build shot twice")
    a = p.parse_args()
    if len(a.dirs) == 1:
        table(shots(a.dirs[0]), str(a.dirs[0]))
        return
    if len(a.dirs) != 2:
        p.error("give one folder, or two to compare")
    d = deltas(shots(a.dirs[0]), shots(a.dirs[1]))
    if not d:
        sys.exit("no shot names in common")
    if not a.noise:
        table(d, f"{a.dirs[1]} - {a.dirs[0]}")
    worst = {k: max(abs(m[k]) for m in d.values()) for k in KEYS}
    mean = {k: float(np.mean([abs(m[k]) for m in d.values()])) for k in KEYS}
    print("noise floor" if a.noise else "summary")
    print(f"{'max |change|':40s}" + "".join(fmt(worst[k]) for k in KEYS))
    print(f"{'mean |change|':40s}" + "".join(fmt(mean[k]) for k in KEYS))


if __name__ == "__main__":
    main()
