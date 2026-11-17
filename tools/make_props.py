#!/usr/bin/env python3
"""Environment props: cut the painted prop sheets apart, reduce them to the
world's texel size and pack one atlas per place.

    python3 tools/make_props.py [--previews DIR]
    python3 tools/make_props.py --measure SOURCE

The paintings are sheets of several props on a transparent ground, made
with tools/paint.py and kept in art/generated/ (each with its prompt,
references and model in the JSON beside it). tools/props.json is the
manifest: the places, their sources and every prop (place, name, kind,
source, where it is in the source, its size in the world in metres).

It writes

    crates/zrpg/assets/props/<place>.png   one atlas per place
    crates/zrpg/src/prop_sheets.rs         the table of what is where (data only)

Four kinds of prop, because they are drawn and placed differently:

    standing  seen from the front, stands on the floor (bottom edge is the foot)
    wall      flat on a wall, seen square on
    hanging   hangs from the ceiling (top edge is the attachment)
    floor     lies on the floor, painted from straight above; soft edges

Per prop:

  - Cut. A sheet is split into objects by its alpha: solid pixels that are
    closer together than a small gap belong to one object (so the shards at
    the foot of a broken urn stay with it). The manifest names an object by
    a point inside it ("pick": [x, y] in source pixels) or gives a box
    ("box": [x0, y0, x1, y1]) to cut by hand. --measure SOURCE lists the
    objects a sheet splits into, with their boxes and centres. A piece of
    a larger painted object (a bowl standing in a painted recess) is cut
    out of it with "crop": [x0, y0, x1, y1], a box inside the object, and
    "key_dark": what is darker than that (Oklab L) and joined to the box's
    edge through such dark paint is the shade behind the piece, and goes.
    Where the shade is not one darkness, "key_dark" is a list of
    [row, L]: each L holds for the source rows above its row.
  - Reduce. The cut is reduced by area (premultiplied, so no dark fringe)
    to 128 atlas pixels per metre, the stage kits' own scale: its size in
    metres times 128 is its cell in the atlas, and the cut is fitted into
    that cell without stretching (standing props sit on the bottom edge,
    hanging ones hang from the top, the others are centred). Props that
    name the same "group" (the two poses of a creature) share one scale and
    one cell size, so they can be flipped between.
  - Alpha. Standing, wall and hanging props end with every pixel solid or
    clear (cut at one half, or at the prop's own "alpha_cut" for thin
    things such as chains and web), and stray specks of a pixel or two are
    removed. Floor props keep a soft edge in four levels of alpha (0, 1/3,
    2/3, 1) so they sit into the floor.

Per place, over all its props together:

  - Lightness. The props are brought into the lightness range of the
    place's own kit textures (Oklab L, 2nd to 98th percentile of the
    textures listed for the place, or its "kit_l" where the kit was
    repainted after its props were made), so they sit at the brightness of
    the walls: where the props' own range reaches below or above the kit's, one
    curve through (0, 0), the two ends and (1, 1) pulls it in, by the
    place's "match" (1 = all the way). Props that glow keep their lights:
    for them only the dark end moves. Hanging props are used as dark near
    silhouettes against lit pools, so a hanging prop whose upper quartile
    is lighter than "hanging_max" is darkened as a whole until it is not.
    A prop's own "desaturate": k takes that share of its colour away
    (0 = as painted, 1 = grey), for paint the game colours with its light.
    A prop's own "crust": k cools that share of its hot paint (lava and
    embers painted bright on a piece that does not glow, which no light
    in the place explains) to the black-red of a crust gone cold, after
    the lightness is matched; what is not hot (rock, ash, iron) is left.
  - Palette. One palette of at most 32 colours for the place, found in
    Oklab from all its props (median cut, then k-means; every prop counts
    for the same whatever its size, small details count for more than their
    area alone, and a small accent that the palette would lose, such as a
    pink flower among sandstone, is given a colour of its own). Every pixel
    takes its nearest colour.
  - Atlas. The props are packed in rows with eight clear pixels between
    them and around the edge, and the atlas's sides are multiples of
    eight: the game draws them with four mip levels, and at the smallest
    (an eighth) no prop's pixels reach a neighbour's.

The same input gives byte-identical output.

With --previews DIR it also writes, per place, a contact sheet (every prop
at 1x and at 3x nearest on a mid-dark ground, with its name, kind and
world size) and an "in place" mock (the standing and floor props at the
foot of the kit's wall texture, the wall and hanging props on a second
panel; 128 pixels per metre, shown at 2x) to judge colour and brightness.

Standard library, Pillow and NumPy.
"""
from __future__ import annotations

import argparse
import json
import math
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "tools/props.json"
ATLAS_DIR = ROOT / "crates/zrpg/assets/props"
TABLE = ROOT / "crates/zrpg/src/prop_sheets.rs"

KINDS = ("standing", "wall", "hanging", "floor")
# Objects are found on a coarse grid of cells this many source pixels wide.
CELL = 4
# Floor props: the levels of alpha they keep, and how faint a painted pixel
# may be and still count as part of the patch when it is cut out.
FLOOR_LEVELS = 3
FLOOR_EDGE = 0.12
# Clear pixels between the props of an atlas and around its edge; its sides
# are multiples of this too. Two to the power of the last mip level drawn.
GUTTER = 8
# The preview ground and label colours.
PREVIEW_BG = (58, 60, 66)
PREVIEW_INK = (214, 214, 206)


# --- Oklab (Björn Ottosson's), from and to 8-bit sRGB, on arrays --------------


def oklab(rgb: np.ndarray) -> np.ndarray:
    """(..., 3) sRGB in 0..255 to Oklab."""
    c = np.asarray(rgb, dtype=np.float64) / 255.0
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    r, g, b = lin[..., 0], lin[..., 1], lin[..., 2]
    l = np.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    m = np.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    s = np.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    return np.stack(
        [
            0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
        ],
        axis=-1,
    )


def srgb(lab: np.ndarray) -> np.ndarray:
    """Oklab back to 8-bit sRGB; out-of-gamut channels are clipped."""
    L, a, b = lab[..., 0], lab[..., 1], lab[..., 2]
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    lin = np.stack(
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        ],
        axis=-1,
    )
    lin = np.clip(lin, 0.0, 1.0)
    c = np.where(lin <= 0.0031308, 12.92 * lin, 1.055 * lin ** (1 / 2.4) - 0.055)
    return np.rint(255 * c).astype(np.uint8)


# --- Cutting a sheet into objects ------------------------------------------------


def load_rgba(path: Path) -> np.ndarray:
    return np.asarray(Image.open(path).convert("RGBA"), dtype=np.float64)


def label_objects(solid: np.ndarray, gap: int) -> np.ndarray:
    """Number the objects of a sheet. `solid` is the mask of painted pixels;
    pixels closer together than `gap` belong to one object. Returns a grid
    of labels (0 = empty), one per CELL x CELL block of source pixels,
    numbered from 1 in reading order of each object's first block."""
    h, w = solid.shape
    gh, gw = math.ceil(h / CELL), math.ceil(w / CELL)
    padded = np.zeros((gh * CELL, gw * CELL), dtype=bool)
    padded[:h, :w] = solid
    cells = padded.reshape(gh, CELL, gw, CELL).any(axis=(1, 3))
    # Grow every painted block by half the gap, so near neighbours touch.
    reach = math.ceil(gap / 2 / CELL)
    grown = cells.copy()
    for _ in range(reach):
        g = grown.copy()
        g[1:, :] |= grown[:-1, :]
        g[:-1, :] |= grown[1:, :]
        g[:, 1:] |= grown[:, :-1]
        g[:, :-1] |= grown[:, 1:]
        grown = g
    labels = np.zeros((gh, gw), dtype=np.int32)
    count = 0
    for y, x in zip(*np.nonzero(grown)):
        if labels[y, x]:
            continue
        count += 1
        labels[y, x] = count
        queue = deque([(y, x)])
        while queue:
            cy, cx = queue.popleft()
            for ny in (cy - 1, cy, cy + 1):
                for nx in (cx - 1, cx, cx + 1):
                    if 0 <= ny < gh and 0 <= nx < gw and grown[ny, nx] and not labels[ny, nx]:
                        labels[ny, nx] = count
                        queue.append((ny, nx))
    return labels


def object_mask(labels: np.ndarray, label: int, shape: tuple[int, int]) -> np.ndarray:
    """The source pixels that lie in the blocks of one object."""
    big = np.repeat(np.repeat(labels == label, CELL, axis=0), CELL, axis=1)
    return big[: shape[0], : shape[1]]


def bounds(mask: np.ndarray) -> tuple[int, int, int, int]:
    ys, xs = np.nonzero(mask)
    return int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1


def key_dark(src: np.ndarray, crop: list, key) -> np.ndarray:
    """The pixels of `crop` (a box of the sheet) that are the shade behind a
    piece: darker than `key` (Oklab L; or a list of [row, L], each L for the
    source rows above its row) and joined to the box's edge through such
    pixels, by their sides. A mask the size of the sheet."""
    x0, y0, x1, y1 = crop
    L = oklab(src[y0:y1, x0:x1, :3])[..., 0]
    h, w = L.shape
    bands = [(y1, key)] if isinstance(key, (int, float)) else [(int(r), float(v)) for r, v in key]
    limit = np.zeros(h)
    for row in range(h):
        limit[row] = next((v for r, v in bands if y0 + row < r), bands[-1][1])
    dark = L < limit[:, None]
    gone = np.zeros((h, w), dtype=bool)
    queue: deque = deque()
    for y in range(h):
        for x in range(w):
            if (x in (0, w - 1) or y in (0, h - 1)) and dark[y, x]:
                gone[y, x] = True
                queue.append((y, x))
    while queue:
        cy, cx = queue.popleft()
        for ny, nx in ((cy - 1, cx), (cy + 1, cx), (cy, cx - 1), (cy, cx + 1)):
            if 0 <= ny < h and 0 <= nx < w and dark[ny, nx] and not gone[ny, nx]:
                gone[ny, nx] = True
                queue.append((ny, nx))
    out = np.zeros(src.shape[:2], dtype=bool)
    out[y0:y1, x0:x1] = gone
    return out


def cut_out(src: np.ndarray, labels_for, prop: dict) -> np.ndarray:
    """One prop's pixels from its sheet, cropped to what is painted. Pixels
    of other objects that fall inside the crop are cleared."""
    alpha = src[..., 3] / 255.0
    edge = FLOOR_EDGE if prop["kind"] == "floor" else 0.5
    if "box" in prop:
        x0, y0, x1, y1 = prop["box"]
        keep = np.zeros(alpha.shape, dtype=bool)
        keep[y0:y1, x0:x1] = True
    else:
        labels = labels_for(edge, prop.get("gap"))
        px, py = prop["pick"]
        label = int(labels[py // CELL, px // CELL])
        if not label:
            raise SystemExit(f"{prop['place']}/{prop['name']}: nothing painted at pick {prop['pick']}")
        keep = object_mask(labels, label, alpha.shape)
    if "crop" in prop:
        x0, y0, x1, y1 = prop["crop"]
        inside = np.zeros(alpha.shape, dtype=bool)
        inside[y0:y1, x0:x1] = True
        keep &= inside
        if "key_dark" in prop:
            keep &= ~key_dark(src, prop["crop"], prop["key_dark"])
    painted = keep & (alpha >= edge)
    if not painted.any():
        raise SystemExit(f"{prop['place']}/{prop['name']}: nothing painted in its cut")
    x0, y0, x1, y1 = bounds(painted)
    out = src[y0:y1, x0:x1].copy()
    out[..., 3] *= keep[y0:y1, x0:x1]
    return out


# --- Reducing ----------------------------------------------------------------------


def resize_area(channel: np.ndarray, size: tuple[int, int]) -> np.ndarray:
    """Reduce one channel by area (a box filter over each target pixel's
    footprint)."""
    im = Image.fromarray(channel.astype(np.float32), mode="F")
    return np.asarray(im.resize(size, Image.BOX), dtype=np.float64)


def reduce_cut(cut: np.ndarray, scale: float, cell: tuple[int, int], anchor: str) -> np.ndarray:
    """Reduce a cut by `scale` and set it into a cell of the given size.
    Returns premultiplied RGB (0..255) and alpha (0..1), as (h, w, 4)."""
    cw, ch = cell
    h, w = cut.shape[:2]
    tw = min(cw, max(1, round(w * scale)))
    th = min(ch, max(1, round(h * scale)))
    alpha = cut[..., 3] / 255.0
    small = np.zeros((th, tw, 4))
    for i in range(3):
        small[..., i] = resize_area(cut[..., i] * alpha, (tw, th))
    small[..., 3] = resize_area(alpha, (tw, th))
    out = np.zeros((ch, cw, 4))
    x = (cw - tw) // 2
    y = {"bottom": ch - th, "top": 0, "centre": (ch - th) // 2}[anchor]
    out[y : y + th, x : x + tw] = small
    return out


def drop_specks(solid: np.ndarray, min_px: int) -> np.ndarray:
    """Clear groups of solid pixels (touching by side or corner) smaller
    than `min_px`."""
    h, w = solid.shape
    seen = np.zeros((h, w), dtype=bool)
    out = solid.copy()
    for y, x in zip(*np.nonzero(solid)):
        if seen[y, x]:
            continue
        group, queue = [(y, x)], deque([(y, x)])
        seen[y, x] = True
        while queue:
            cy, cx = queue.popleft()
            for ny in (cy - 1, cy, cy + 1):
                for nx in (cx - 1, cx, cx + 1):
                    if 0 <= ny < h and 0 <= nx < w and solid[ny, nx] and not seen[ny, nx]:
                        seen[ny, nx] = True
                        group.append((ny, nx))
                        queue.append((ny, nx))
        if len(group) < min_px:
            for gy, gx in group:
                out[gy, gx] = False
    return out


def finish_alpha(reduced: np.ndarray, prop: dict, cfg: dict) -> tuple[np.ndarray, np.ndarray]:
    """Straight colour (0..255) and final alpha (0..1 in the prop's levels)."""
    alpha = reduced[..., 3]
    colour = np.where(alpha[..., None] > 1e-6, reduced[..., :3] / np.maximum(alpha[..., None], 1e-6), 0.0)
    colour = np.clip(colour, 0, 255)
    if prop["kind"] == "floor":
        final = np.rint(alpha * FLOOR_LEVELS) / FLOOR_LEVELS
    else:
        solid = alpha >= prop.get("alpha_cut", cfg["alpha_cut"])
        final = drop_specks(solid, cfg["min_speck_px"]).astype(np.float64)
    return colour, final


# --- Lightness: into the range of the place's kit ---------------------------------


def kit_range(paths: list) -> tuple[float, float]:
    """2nd and 98th percentile of Oklab L over the place's kit textures."""
    values = [oklab(np.asarray(Image.open(ROOT / p).convert("RGB")))[..., 0].ravel() for p in paths]
    lo, hi = np.percentile(np.concatenate(values), [2, 98])
    return float(lo), float(hi)


def piecewise(points: list):
    """A lightness curve, linear between the given (from, to) points."""
    xs = np.array([p[0] for p in points])
    ys = np.array([p[1] for p in points])
    return lambda L: np.interp(L, xs, ys)


def match_lightness(props: list, place: dict, cfg: dict) -> str:
    """Move every prop's Oklab L (prop["lab"], in place). Returns a line
    saying what was done."""
    note = "lightness as painted (no kit)"
    if place.get("kit"):
        # A place whose kit was repainted after its props were made keeps the
        # range they were made for ("kit_l"), so its atlas still reproduces.
        k_lo, k_hi = place["kit_l"] if "kit_l" in place else kit_range(place["kit"])
        # The props' own range, from the ones that do not glow.
        pool = [p["lab"][..., 0][p["alpha"] > 0] for p in props if not p.get("glows")]
        p_lo, p_hi = (float(v) for v in np.percentile(np.concatenate(pool), [2, 98]))
        strength = place.get("match", cfg["match"])
        t_lo = p_lo + strength * (max(p_lo, k_lo) - p_lo)
        t_hi = p_hi + strength * (min(p_hi, k_hi) - p_hi)
        curve = piecewise([(0, 0), (p_lo, t_lo), (p_hi, t_hi), (1, 1)])
        # Glowing props keep their lights: only the dark end moves.
        glow_curve = piecewise([(0, 0), (p_lo, t_lo), (max(p_hi, p_lo + 0.01), max(p_hi, p_lo + 0.01)), (1, 1)])
        for p in props:
            p["lab"][..., 0] = (glow_curve if p.get("glows") else curve)(p["lab"][..., 0])
        note = f"kit L {k_lo:.2f}..{k_hi:.2f}; props {p_lo:.2f}..{p_hi:.2f} -> {t_lo:.2f}..{t_hi:.2f}"
    # Hanging props: dark near silhouettes.
    limit = place.get("hanging_max", cfg["hanging_max"])
    for p in props:
        if p["kind"] != "hanging" or p.get("glows"):
            continue
        q = float(np.percentile(p["lab"][..., 0][p["alpha"] > 0], 75))
        if q > limit:
            p["lab"] *= limit / q  # L, a and b alike: darker, and no more vivid
            note += f"; {p['name']} x{limit / q:.2f}"
    return note


def cool_hot_paint(lab: np.ndarray, k: float) -> None:
    """Cool a prop's hot paint (in place, Oklab): what is vivid and on the
    red-to-yellow side (a > 0, b > 0: lava, embers) goes the share `k` of
    the way to a crust gone cold, darker and nearly grey with a red cast;
    the rest of the prop is left as it is."""
    chroma = np.hypot(lab[..., 1], lab[..., 2])
    hot = np.clip((chroma - 0.06) / 0.06, 0, 1) * (lab[..., 1] > 0) * (lab[..., 2] > -0.01) * k
    lab[..., 0] *= 1.0 - 0.55 * hot
    lab[..., 1:] *= (1.0 - 0.8 * hot)[..., None]


# --- Palette: median cut, then k-means, in Oklab ----------------------------------


def find_palette(lab_pixels: np.ndarray, pixel_weights: np.ndarray, size: int, cfg: dict) -> tuple[np.ndarray, int]:
    """Up to `size` Oklab colours for the given pixels (n, 3), each with a
    weight.

    Pixels are first gathered into bins (sRGB at 5 bits a channel). Each
    bin's weight is the sum of its pixels' weights raised to
    palette_weight_power (below 1, small details such as highlights count
    for more than their area alone). Median cut gives the start; weighted
    k-means refines it.

    Then the accents are looked after. A place's one small accent (a pink
    flower among sandstone, pale eggs in a nest) is a handful of pixels, and
    k-means would give them the nearest stone colour. So while at least
    accent_min_px pixels of one colour (bins within accent_distance of each
    other) lie further than accent_distance from every palette colour, the
    two palette colours nearest each other are merged into one and that far
    colour takes the freed place, to stay as it is; k-means then settles
    the rest again. Returns the colours and how
    many of them are such accents."""
    rgb = srgb(lab_pixels).astype(np.int64)
    keys = ((rgb[:, 0] >> 3) << 10) | ((rgb[:, 1] >> 3) << 5) | (rgb[:, 2] >> 3)
    uniq, inverse, counts = np.unique(keys, return_inverse=True, return_counts=True)
    points = np.zeros((len(uniq), 3))
    for i in range(3):
        points[:, i] = np.bincount(inverse, weights=lab_pixels[:, i], minlength=len(uniq)) / counts
    weights = np.bincount(inverse, weights=pixel_weights, minlength=len(uniq)) ** cfg["palette_weight_power"]
    if len(points) <= size:
        return points, 0

    # Median cut: split the box with the most weighted spread, across its
    # longest axis, at the weighted median, until there are `size` boxes.
    boxes = [np.arange(len(points))]
    while len(boxes) < size:
        best, best_score, best_axis = -1, -1.0, 0
        for n, idx in enumerate(boxes):
            if len(idx) < 2:
                continue
            spread = points[idx].max(axis=0) - points[idx].min(axis=0)
            axis = int(np.argmax(spread))
            score = float(spread[axis]) * float(weights[idx].sum()) ** 0.5
            if score > best_score:
                best, best_score, best_axis = n, score, axis
        if best < 0:
            break
        idx = boxes.pop(best)
        idx = idx[np.argsort(points[idx, best_axis], kind="stable")]
        run = np.cumsum(weights[idx])
        cut = int(np.searchsorted(run, run[-1] / 2)) + 1
        cut = min(max(cut, 1), len(idx) - 1)  # both halves keep a colour
        boxes += [idx[:cut], idx[cut:]]
    centres = np.array([np.average(points[idx], axis=0, weights=weights[idx]) for idx in boxes])
    kept = np.zeros(len(centres), dtype=bool)  # accents, which k-means leaves alone

    def settle(centres: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        """Weighted k-means (Lloyd) over every bin, until the centres stop
        moving. Returns them and each bin's nearest centre."""
        for _ in range(60):
            d = ((points[:, None, :] - centres[None, :, :]) ** 2).sum(axis=2)
            nearest = np.argmin(d, axis=1)
            new = centres.copy()
            for k in range(len(centres)):
                mine = nearest == k
                if mine.any() and not kept[k]:
                    new[k] = np.average(points[mine], axis=0, weights=weights[mine])
            moved = float(((new - centres) ** 2).sum(axis=1).max())
            centres = new
            if moved < 1e-10:
                break
        d = ((points[:, None, :] - centres[None, :, :]) ** 2).sum(axis=2)
        return centres, np.argmin(d, axis=1)

    centres, nearest = settle(centres)
    reach = cfg["accent_distance"]
    for _ in range(size // 4):
        off = np.sqrt(((points - centres[nearest]) ** 2).sum(axis=1))
        far = np.nonzero(off > reach)[0]
        if not len(far):
            break
        # Of the far bins, the one with the most pixels of its colour around it.
        apart = np.sqrt(((points[far][:, None, :] - points[far][None, :, :]) ** 2).sum(axis=2))
        support = ((apart < reach) * counts[far][None, :]).sum(axis=1)
        best = int(np.argmax(support))
        if support[best] < cfg["accent_min_px"]:
            break
        near = far[apart[best] < reach]
        accent = np.average(points[near], axis=0, weights=counts[near])
        # Merge the two free palette colours nearest each other.
        free = np.nonzero(~kept)[0]
        between = ((centres[free][:, None, :] - centres[free][None, :, :]) ** 2).sum(axis=2)
        between[np.arange(len(free)), np.arange(len(free))] = np.inf
        i, j = np.unravel_index(int(np.argmin(between)), between.shape)
        i, j = int(free[i]), int(free[j])
        wi, wj = float(weights[nearest == i].sum()), float(weights[nearest == j].sum())
        centres[i] = (centres[i] * wi + centres[j] * wj) / max(wi + wj, 1e-12)
        centres[j] = accent
        kept[j] = True
        centres, nearest = settle(centres)
    return centres, int(kept.sum())


def to_palette(lab: np.ndarray, palette_lab: np.ndarray) -> np.ndarray:
    """Index of the nearest palette colour for every pixel of (h, w, 3)."""
    d = ((lab[:, :, None, :] - palette_lab[None, None, :, :]) ** 2).sum(axis=3)
    return np.argmin(d, axis=2)


# --- Packing -----------------------------------------------------------------------


def pack(sizes: list) -> tuple[list, tuple[int, int]]:
    """Place cells of the given (w, h) in rows, tallest first, GUTTER clear
    pixels between them and around the edge. Returns each cell's (x, y) and
    the atlas size, its sides rounded up to multiples of GUTTER. Of a few
    atlas widths it takes the squarest."""
    order = sorted(range(len(sizes)), key=lambda i: (-sizes[i][1], -sizes[i][0], i))
    widest = max(w for w, _ in sizes) + 2 * GUTTER
    best = None
    for width in (64, 96, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640, 768, 1024):
        if width < widest:
            continue
        spots, x, y, row = [None] * len(sizes), GUTTER, GUTTER, 0
        for i in order:
            w, h = sizes[i]
            if x + w + GUTTER > width:
                x, y, row = GUTTER, y + row + GUTTER, 0
            spots[i] = (x, y)
            x += w + GUTTER
            row = max(row, h)
        height = -(-(y + row + GUTTER) // GUTTER) * GUTTER
        used = -(-(max(sx + sizes[i][0] for i, (sx, _) in enumerate(spots)) + GUTTER) // GUTTER) * GUTTER
        score = (max(used, height), used * height)
        if best is None or score < best[0]:
            best = (score, spots, (used, height))
    return best[1], best[2]


# --- The Rust table ------------------------------------------------------------------


def rust_float(v: float) -> str:
    text = f"{v:.4f}".rstrip("0")
    return text + "0" if text.endswith(".") else text


def rust_table(sheets: list) -> str:
    out = [
        "//! Generated by tools/make_props.py. Do not edit.",
        "",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum Kind {",
        "    Standing,",
        "    Wall,",
        "    Hanging,",
        "    Floor,",
        "}",
        "",
        "pub struct PropArt {",
        "    pub name: &'static str,",
        "    pub kind: Kind,",
        "    /// x, y, w, h in atlas pixels.",
        "    pub rect: [u32; 4],",
        "    /// Width and height in metres (width and depth for floor props).",
        "    pub size: [f32; 2],",
        "    pub glows: bool,",
        "}",
        "",
        "pub struct PropSheet {",
        "    pub place: &'static str,",
        "    pub png: &'static [u8],",
        "    pub props: &'static [PropArt],",
        "}",
        "",
        f"pub const SHEETS: [PropSheet; {len(sheets)}] = [",
    ]
    for place, props in sheets:
        out += [
            "    PropSheet {",
            f'        place: "{place}",',
            f'        png: include_bytes!("../assets/props/{place}.png"),',
            "        props: &[",
        ]
        for p in props:
            x, y, w, h = p["rect"]
            out += [
                "            PropArt {",
                f'                name: "{p["name"]}",',
                f"                kind: Kind::{p['kind'].capitalize()},",
                f"                rect: [{x}, {y}, {w}, {h}],",
                f"                size: [{rust_float(p['size'][0])}, {rust_float(p['size'][1])}],",
                f"                glows: {'true' if p.get('glows') else 'false'},",
                "            },",
            ]
        out += ["        ],", "    },"]
    out += ["];", ""]
    return "\n".join(out)


# --- Previews ----------------------------------------------------------------------


def font():
    try:
        return ImageFont.load_default(size=10)
    except TypeError:  # older Pillow: one fixed size
        return ImageFont.load_default()


def prop_image(p: dict) -> Image.Image:
    return Image.fromarray(p["rgba"], mode="RGBA")


def contact_sheet(place: str, props: list, palette_rgb: np.ndarray, note: str, out: Path) -> None:
    """Every prop at 1x and 3x nearest, labelled, with the place's palette."""
    f = font()
    pad, label_h = 8, 34
    tiles = []
    for p in props:
        w, h = p["rgba"].shape[1], p["rgba"].shape[0]
        tiles.append((p, max(w * 4 + pad, 118), max(h * 3, 12) + label_h))
    width, x, y, row, spots = 1000, pad, 30, 0, []
    for p, tw, th in tiles:
        if x + tw + pad > width:
            x, y, row = pad, y + row + pad, 0
        spots.append((x, y))
        x += tw + pad
        row = max(row, th)
    sheet = Image.new("RGB", (width, y + row + pad + 20), PREVIEW_BG)
    draw = ImageDraw.Draw(sheet)
    draw.text((pad, 4), f"{place}: {len(props)} props, {len(palette_rgb)} colours; {note}", fill=PREVIEW_INK, font=f)
    for (p, tw, th), (x, y) in zip(tiles, spots):
        im = prop_image(p)
        w, h = im.size
        sheet.paste(im, (x, y + th - label_h - h), im)
        big = im.resize((w * 3, h * 3), Image.NEAREST)
        sheet.paste(big, (x + w + pad, y + th - label_h - h * 3), big)
        glow = " glows" if p.get("glows") else ""
        draw.text((x, y + th - label_h + 2), p["name"], fill=PREVIEW_INK, font=f)
        draw.text((x, y + th - label_h + 12), f"{p['kind']}{glow}", fill=PREVIEW_INK, font=f)
        draw.text((x, y + th - label_h + 22), f"{p['size'][0]:g} x {p['size'][1]:g} m  {w}x{h}", fill=PREVIEW_INK, font=f)
    for i, c in enumerate(palette_rgb):
        draw.rectangle([pad + i * 12, sheet.height - 16, pad + i * 12 + 10, sheet.height - 6], fill=tuple(int(v) for v in c))
    sheet.save(out)


def tiled(path: Path, px: int, width: int, height: int) -> Image.Image:
    """A kit texture, one metre to `px` pixels, tiled over the given area."""
    tile = Image.open(path).convert("RGB")
    if tile.size != (px, px):
        tile = tile.resize((px, px), Image.BOX)
    out = Image.new("RGB", (width, height))
    for ty in range(0, height, px):
        for tx in range(0, width, px):
            out.paste(tile, (tx, ty))
    return out


def in_place(place: dict, props: list, px: int, out: Path) -> None:
    """The props against the kit's own wall and floor: a wall one metre high
    with the standing props at its foot and the floor props on a strip of
    floor seen from above; below it a second wall with the wall props on it
    and the hanging props at its top."""
    gap = 10

    def row_width(kinds):
        return sum(p["rgba"].shape[1] + gap for p in props if p["kind"] in kinds) + gap

    width = max(4 * px, row_width(("standing",)), row_width(("floor",)), row_width(("wall", "hanging")))
    floor_h = max([p["rgba"].shape[0] for p in props if p["kind"] == "floor"] + [px // 2]) + 16
    panel_a = Image.new("RGB", (width, px + floor_h))
    panel_a.paste(tiled(ROOT / place["mock_wall"], px, width, px), (0, 0))
    panel_a.paste(tiled(ROOT / place["mock_floor"], px, width, floor_h), (0, px))
    panel_b = tiled(ROOT / place["mock_wall"], px, width, px)
    x = gap
    for p in props:
        if p["kind"] == "standing":
            im = prop_image(p)
            panel_a.paste(im, (x, px + 4 - im.height), im)  # feet a little onto the floor
            x += im.width + gap
    x = gap
    for p in props:
        if p["kind"] == "floor":
            im = prop_image(p)
            panel_a.paste(im, (x, px + 8 + (floor_h - 16 - im.height) // 2), im)
            x += im.width + gap
    x = gap
    for p in props:
        if p["kind"] in ("wall", "hanging"):
            im = prop_image(p)
            panel_b.paste(im, (x, 0 if p["kind"] == "hanging" else (px - im.height) // 2), im)
            x += im.width + gap
    both = Image.new("RGB", (width, panel_a.height + 6 + px), PREVIEW_BG)
    both.paste(panel_a, (0, 0))
    both.paste(panel_b, (0, panel_a.height + 6))
    both.resize((both.width * 2, both.height * 2), Image.NEAREST).save(out)


# --- Main --------------------------------------------------------------------------


def measure(manifest: dict, source: str) -> None:
    """List the objects a sheet splits into, as the cut would find them."""
    src = load_rgba(ROOT / manifest["sources"][source])
    alpha = src[..., 3] / 255.0
    for what, edge, gap in (("solid (standing, wall, hanging)", 0.5, manifest["gap"]), ("soft (floor)", FLOOR_EDGE, manifest["floor_gap"])):
        labels = label_objects(alpha >= edge, gap)
        print(f"{source}: {labels.max()} objects, {what}, gap {gap}")
        for n in range(1, labels.max() + 1):
            painted = object_mask(labels, n, alpha.shape) & (alpha >= edge)
            if painted.sum() < 200:
                continue
            x0, y0, x1, y1 = bounds(painted)
            ys, xs = np.nonzero(painted)
            # A point that is surely inside: the painted pixel nearest the centroid.
            cx, cy = xs.mean(), ys.mean()
            i = int(np.argmin((xs - cx) ** 2 + (ys - cy) ** 2))
            print(f"  box [{x0}, {y0}, {x1}, {y1}]  {x1 - x0} x {y1 - y0}  pick [{int(xs[i])}, {int(ys[i])}]  {int(painted.sum())} px")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--previews", type=Path, help="folder for contact sheets and in-place mocks")
    ap.add_argument("--measure", metavar="SOURCE", help="list the objects of one source sheet and stop")
    args = ap.parse_args()
    manifest = json.loads(MANIFEST.read_text())
    if args.measure:
        measure(manifest, args.measure)
        return
    px = manifest["px_per_m"]

    sources: dict = {}
    label_cache: dict = {}

    def source(name: str) -> np.ndarray:
        if name not in sources:
            sources[name] = load_rgba(ROOT / manifest["sources"][name])
        return sources[name]

    def labels_of(name: str):
        def get(edge: float, gap: int | None):
            gap = gap or (manifest["floor_gap"] if edge < 0.5 else manifest["gap"])
            key = (name, edge, gap)
            if key not in label_cache:
                label_cache[key] = label_objects(source(name)[..., 3] / 255.0 >= edge, gap)
            return label_cache[key]

        return get

    seen = set()
    for p in manifest["props"]:
        assert p["kind"] in KINDS, p
        assert p["place"] in manifest["places"], p
        assert (p["place"], p["name"]) not in seen, f"twice: {p['place']}/{p['name']}"
        seen.add((p["place"], p["name"]))

    ATLAS_DIR.mkdir(parents=True, exist_ok=True)
    if args.previews:
        args.previews.mkdir(parents=True, exist_ok=True)
    sheets = []
    for place_name, place in manifest["places"].items():
        props = [dict(p) for p in manifest["props"] if p["place"] == place_name]
        if not props:
            raise SystemExit(f"{place_name}: no props")

        # Cut, then reduce: one scale per group, or per prop.
        for p in props:
            p["cut"] = cut_out(source(p["source"]), labels_of(p["source"]), p)
            p["cell"] = (max(1, round(p["size"][0] * px)), max(1, round(p["size"][1] * px)))
        for p in props:
            mates = [q for q in props if p.get("group") and q.get("group") == p["group"]] or [p]
            assert all(q["cell"] == p["cell"] for q in mates), f"{p['group']}: one size for the whole group"
            widest = max(q["cut"].shape[1] for q in mates)
            tallest = max(q["cut"].shape[0] for q in mates)
            p["scale"] = min(p["cell"][0] / widest, p["cell"][1] / tallest)
        for p in props:
            anchor = {"standing": "bottom", "hanging": "top"}.get(p["kind"], "centre")
            colour, alpha = finish_alpha(reduce_cut(p.pop("cut"), p["scale"], p["cell"], anchor), p, manifest)
            p["lab"], p["alpha"] = oklab(colour), alpha
            # Less of its colour, for paint the game colours with its light.
            p["lab"][..., 1:] *= 1.0 - p.get("desaturate", 0.0)

        note = match_lightness(props, place, manifest)
        for p in props:
            if p.get("crust"):
                cool_hot_paint(p["lab"], p["crust"])

        # One palette for the place, from every painted pixel of its props.
        # A prop's pixels count by their alpha, and every prop for the same
        # in all, so that the wide floor patches do not take the palette
        # from the small props.
        pixels = np.concatenate([p["lab"][p["alpha"] > 0] for p in props])
        share = np.concatenate([p["alpha"][p["alpha"] > 0] / p["alpha"].sum() for p in props])
        palette_lab, accents = find_palette(pixels, share, manifest["palette_size"], manifest)
        palette_rgb = np.unique(srgb(palette_lab), axis=0)
        palette_rgb = palette_rgb[np.argsort(oklab(palette_rgb)[:, 0], kind="stable")]
        palette_lab = oklab(palette_rgb)
        for p in props:
            index = to_palette(p["lab"], palette_lab)
            rgba = np.zeros(p["alpha"].shape + (4,), dtype=np.uint8)
            rgba[..., :3] = palette_rgb[index]
            rgba[..., 3] = np.rint(p["alpha"] * 255).astype(np.uint8)
            rgba[rgba[..., 3] == 0] = 0  # clear pixels carry no colour
            p["rgba"] = rgba

        # The atlas.
        spots, (aw, ah) = pack([p["cell"] for p in props])
        atlas = np.zeros((ah, aw, 4), dtype=np.uint8)
        for p, (x, y) in zip(props, spots):
            w, h = p["cell"]
            atlas[y : y + h, x : x + w] = p["rgba"]
            p["rect"] = (x, y, w, h)
        Image.fromarray(atlas, mode="RGBA").save(ATLAS_DIR / f"{place_name}.png", optimize=False)
        sheets.append((place_name, props))
        painted = sum(int((p["alpha"] > 0).sum()) for p in props)
        print(f"{place_name}: {len(props)} props, atlas {aw} x {ah}, {len(palette_rgb)} colours ({accents} accents), {painted} px painted; {note}")

        if args.previews:
            contact_sheet(place_name, props, palette_rgb, note, args.previews / f"props-{place_name}.png")
            in_place(place, props, px, args.previews / f"props-{place_name}-in-place.png")

    TABLE.write_text(rust_table(sheets))
    print(f"wrote {TABLE.relative_to(ROOT)} ({len(sheets)} sheets, {sum(len(p) for _, p in sheets)} props)")


if __name__ == "__main__":
    main()
