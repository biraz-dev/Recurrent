#!/usr/bin/env python3
"""Measure the planes of a game screenshot: whether a view has a dark near
frame, a lit middle and a far plane of its own, and whether its darkness
reads as shapes.

    python3 tools/look_planes.py SHOT --near x,y,w,h --mid x,y,w,h --far x,y,w,h
                                 [--outdoors] [--place]

SHOT is a window capture of the 320x240 frame scaled by a whole number (as
the lookbook saves them); one pixel per native pixel is sampled. The three
boxes are marked by hand on the native frame (x, y of the top left corner,
then width and height, in native pixels): something near, the lit middle
ground, and the far end of the view. Keep them clear of the interface's
columns and of the blade.

Per box it prints

    lum    mean linear luminance
    blue   blue's share of the light, B / (R + G + B), linear
    hue    hue of the mean colour, in degrees round the colour wheel
    sat    saturation of the mean colour (0: grey)

then what the three come to. Underground (the default) a view has its
planes when

    near <= half of mid      the near frame is dark against the lit middle
    far < mid                the far plane is darker than the middle...
    far's hue is not near's  ...and is the haze's colour, not black: its hue
                             is 12 degrees or more from the near box's, or
                             it is blue-er by 0.02 of the light or more

and with --outdoors when

    near <= half of mid
    far > near               the distance is lighter than the near frame...
    far's blue > mid's       ...and blue-er than the middle ground

Last, the darkest fifth of the frame: the share of it held by its three
largest connected shapes. At 0.6 or more, darkness reads as shape (a rib, a
chain, a doorway), not as murk scattered over the picture. The frame here
is what lies between the interface's columns and outside the blade's
lower-right quarter; with --place (a capture taken with ZRPG_HUD=0) it is
the whole picture.

Exit status 0 if every check passes, 1 if not. Requires NumPy and Pillow.
"""
from __future__ import annotations

import argparse
import sys
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image

NATIVE = (320, 240)
# The interface's columns: the bars and the level at the left, the spell
# slots at the right. The blade lies in the lower-right quarter.
HUD_LEFT, HUD_RIGHT = 28, 292
LUMA = np.array([0.2126, 0.7152, 0.0722])
# Checks.
NEAR_SHARE = 0.5
HUE_APART = 12.0
BLUE_APART = 0.02
DARK_FIFTH = 0.2
SHAPES = 3
SHAPE_SHARE = 0.6


def native(path: Path) -> np.ndarray:
    """The shot at one pixel per native pixel, sRGB 0..1."""
    im = Image.open(path).convert("RGB")
    w, h = im.size
    scale = w // NATIVE[0]
    if scale < 1 or w != NATIVE[0] * scale or h != NATIVE[1] * scale:
        sys.exit(f"{path}: {w}x{h} is not a whole multiple of {NATIVE[0]}x{NATIVE[1]}")
    a = np.asarray(im, dtype=np.float64) / 255.0
    return a[::scale, ::scale]


def linear(c: np.ndarray) -> np.ndarray:
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def box(text: str) -> tuple[int, int, int, int]:
    try:
        x, y, w, h = (int(v) for v in text.split(","))
    except ValueError:
        raise argparse.ArgumentTypeError(f"{text!r}: give x,y,w,h in native pixels") from None
    if w <= 0 or h <= 0 or x < 0 or y < 0 or x + w > NATIVE[0] or y + h > NATIVE[1]:
        raise argparse.ArgumentTypeError(f"{text!r}: outside the {NATIVE[0]}x{NATIVE[1]} frame")
    return x, y, w, h


def measure(lin: np.ndarray, at: tuple[int, int, int, int]) -> dict[str, float]:
    """One box of the linear picture."""
    x, y, w, h = at
    mean = lin[y : y + h, x : x + w].reshape(-1, 3).mean(0)
    r, g, b = mean
    total = mean.sum()
    hue = np.degrees(np.arctan2(np.sqrt(3.0) * (g - b), 2.0 * r - g - b)) % 360.0
    return {
        "lum": float(mean @ LUMA),
        "blue": float(b / total) if total > 0 else 1.0 / 3.0,
        "hue": float(hue),
        "sat": float((mean.max() - mean.min()) / mean.max()) if mean.max() > 0 else 0.0,
    }


def hue_apart(a: float, b: float) -> float:
    d = abs(a - b) % 360.0
    return min(d, 360.0 - d)


def components(mask: np.ndarray) -> list[int]:
    """The sizes of the connected shapes of a mask (joined by their sides),
    largest first."""
    h, w = mask.shape
    seen = np.zeros_like(mask, dtype=bool)
    sizes = []
    for sy, sx in zip(*np.nonzero(mask)):
        if seen[sy, sx]:
            continue
        seen[sy, sx] = True
        queue, size = deque([(sy, sx)]), 0
        while queue:
            y, x = queue.popleft()
            size += 1
            for ny, nx in ((y - 1, x), (y + 1, x), (y, x - 1), (y, x + 1)):
                if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                    seen[ny, nx] = True
                    queue.append((ny, nx))
        sizes.append(size)
    return sorted(sizes, reverse=True)


def dark_shapes(lin: np.ndarray, place: bool) -> tuple[float, list[int], int]:
    """Of the darkest fifth of the frame, the share its largest shapes
    hold; their sizes; and how many pixels the fifth is."""
    lum = lin @ LUMA
    frame = np.ones(lum.shape, dtype=bool)
    if not place:
        frame[:, :HUD_LEFT] = False
        frame[:, HUD_RIGHT:] = False
        frame[NATIVE[1] // 2 :, NATIVE[0] // 2 :] = False
    count = int(frame.sum() * DARK_FIFTH)
    # The darkest `count` pixels of the frame, ties by reading order.
    ys, xs = np.nonzero(frame)
    order = np.argsort(lum[ys, xs], kind="stable")[:count]
    dark = np.zeros(lum.shape, dtype=bool)
    dark[ys[order], xs[order]] = True
    sizes = components(dark)
    return sum(sizes[:SHAPES]) / max(count, 1), sizes[:SHAPES], count


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("shot", type=Path)
    p.add_argument("--near", type=box, required=True, metavar="x,y,w,h")
    p.add_argument("--mid", type=box, required=True, metavar="x,y,w,h")
    p.add_argument("--far", type=box, required=True, metavar="x,y,w,h")
    p.add_argument("--outdoors", action="store_true", help="judge as a view under the sky")
    p.add_argument("--place", action="store_true", help="the shot has no interface (ZRPG_HUD=0)")
    a = p.parse_args()

    lin = linear(native(a.shot))
    planes = {name: measure(lin, at) for name, at in (("near", a.near), ("mid", a.mid), ("far", a.far))}
    print(f"{a.shot.name}")
    print(f"{'':6s}{'lum':>9s}{'blue':>8s}{'hue':>7s}{'sat':>7s}")
    for name, m in planes.items():
        print(f"{name:6s}{m['lum']:9.4f}{m['blue']:8.3f}{m['hue']:7.0f}{m['sat']:7.2f}")
    near, mid, far = planes["near"], planes["mid"], planes["far"]

    checks = [
        (
            f"near is {near['lum'] / max(mid['lum'], 1e-9):.2f} of mid (at most {NEAR_SHARE})",
            near["lum"] <= NEAR_SHARE * mid["lum"],
        )
    ]
    if a.outdoors:
        checks.append((f"far is lighter than near ({far['lum']:.4f} > {near['lum']:.4f})", far["lum"] > near["lum"]))
        checks.append((f"far is blue-er than mid ({far['blue']:.3f} > {mid['blue']:.3f})", far["blue"] > mid["blue"]))
    else:
        checks.append((f"far is darker than mid ({far['lum']:.4f} < {mid['lum']:.4f})", far["lum"] < mid["lum"]))
        turned, bluer = hue_apart(far["hue"], near["hue"]), far["blue"] - near["blue"]
        checks.append(
            (
                f"far's hue is {turned:.0f} degrees from near's, its blue {bluer:+.3f} "
                f"(needs {HUE_APART:.0f} degrees or {BLUE_APART:+.2f})",
                turned >= HUE_APART or bluer >= BLUE_APART,
            )
        )
    share, sizes, count = dark_shapes(lin, a.place)
    checks.append(
        (
            f"the {SHAPES} largest dark shapes hold {share:.3f} of the darkest fifth "
            f"({', '.join(str(s) for s in sizes)} of {count} px; at least {SHAPE_SHARE})",
            share >= SHAPE_SHARE,
        )
    )
    for text, ok in checks:
        print(f"  {'pass' if ok else 'FAIL'}  {text}")
    sys.exit(0 if all(ok for _, ok in checks) else 1)


if __name__ == "__main__":
    main()
