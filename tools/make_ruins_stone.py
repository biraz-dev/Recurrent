#!/usr/bin/env python3
"""The ruins' own stone and sky, drawn texel by texel.

    python3 tools/make_ruins_stone.py [--preview DIR]

The open-air temple ruin is the run's first place: warm, sun-bleached
sandstone under an open sky. Its walls and flags are laid block by block
with the tombs' mason (tools/make_tombs_stage.py: `ashlar`, which draws
every block with a lit arris along its top and left end, a shaded foot
and right end, a face in flat planes, the stone's bedding, honeycomb pits,
chips and cracks), at the dungeon's 128 texels to a game unit (a cell),
but in the ruins' own colours: a sandstone ramp of twelve (`SANDSTONE`)
whose shade turns violet as it darkens and whose lights bleach to a dry
cream, so a block's shadow is a hue, not just a darker sand; and two
other beds of the quarry, one greyer, one rosier, at the same values.

The game maps these onto the kit's modules in world space
(`kit_level::Bake`), so courses run on across every module and round
every corner, a wall's foot is always the sheet's last course and the
same stones never stand side by side. It writes, under
crates/zrpg/assets/ruins/:

    sandstone.png  512 x 256   four cells of wall, two units (the ruin's
                               4 m) tall: eight courses, heavier toward
                               the foot, of blocks a third to nearly a
                               whole cell long, their end joints broken
                               course on course; dark runs of old
                               weathering stain down from the joints, and
                               sand lies low on the faces, stepped
                               through an ordered dither. Mossy walls are
                               derived from it (tools/make_ruins_moss.py).
    floor.png      256 x 256   two cells square of flags on an eighth-of-
                               a-cell grid, each its own value and worn
                               pale in its middle; sand lodged in their
                               joints, and grass and moss in some.
    sky.png        768 x 320   half the sky, round from one side to the
                               other: a sky stepped in bands from a deep
                               blue overhead to the warm haze the ruin's
                               far walls fade into (`HAZE`, the place's fog
                               colour), with cumulus drawn as a painter
                               draws it, puff on puff, each lit along its
                               upper left and shaded under; far hills of
                               blue-grey and a nearer wooded ridge melt
                               into the haze at the horizon. Rows run from
                               70 degrees above the horizon (row 0) to 10
                               below it, four to a degree, so a texel is
                               about a pixel of the game's canvas. Stored
                               as the game draws it (`untonemapped`): a
                               colour that shows, once tonemapped, as
                               drawn, divided by `SKY_GAIN`.

The output is deterministic: a second run changes nothing. Requires NumPy
and Pillow.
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
import make_tombs_stage as tombs  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates/zrpg/assets/ruins"
# Texels to a game unit (a cell, the kit's 2 m), as in every place.
PX = 128

# The ruins' sandstone, dark to light: joints of a violet umber near black,
# shade that turns violet as it darkens, a sand of low saturation in the
# middle values, and a dry cream where the sun has bleached it.
SANDSTONE = np.array(
    [
        (21, 15, 24),
        (37, 27, 38),
        (56, 41, 49),
        (78, 59, 61),
        (102, 79, 73),
        (126, 100, 86),
        (150, 122, 100),
        (171, 143, 114),
        (190, 163, 129),
        (207, 182, 146),
        (222, 201, 166),
        (236, 220, 189),
    ],
    dtype=np.uint8,
)
assert len(SANDSTONE) == len(mason.RAMP)
GREY_BED = np.array([(int(r * 0.97 + 3), int(g * 0.985 + 2), int(b * 1.02 + 4)) for r, g, b in SANDSTONE], dtype=np.uint8)
ROSE_BED = np.array([(min(255, int(r * 1.02 + 1)), int(g * 0.98), int(b * 0.96)) for r, g, b in SANDSTONE], dtype=np.uint8)
BEDS = (SANDSTONE, GREY_BED, ROSE_BED)
assert len(BEDS) == len(tombs.BEDS), "the tombs' mason records one of three beds"

# The wall's courses from its top (the coping) to its foot, heavier low.
COURSES = (26, 30, 34, 30, 32, 34, 36, 34)
WALL_VALUES = ((5, 0.08), (6, 0.2), (7, 0.3), (8, 0.27), (9, 0.15))
# Flags: none darker than 4, which read as a hole.
FLAG_TONES = (4, 5, 5, 6, 6, 7, 7, 8, 8, 9)
# Sand, greyed from the stone; grass and moss in the joints, dark to light.
SAND = np.array((196, 178, 142), dtype=float)
GRASS = np.array([(40, 52, 30), (62, 78, 38), (90, 104, 48), (124, 132, 66)], dtype=np.uint8)
WALL_GRIT = 0.1
GROUND_GRIT = 0.1


def coloured(s: mason.Sheet, beds: mason.Sheet) -> np.ndarray:
    """The sheet's tones in colour, each block in the ramp of its bed."""
    t = np.clip(s.t, 0, len(SANDSTONE) - 1)
    out = np.zeros(t.shape + (3,), dtype=np.uint8)
    for i, r in enumerate(BEDS):
        on = beds.t == i
        out[on] = r[t[on]]
    return out


def sand_low(h: int, w: int, seed: int, rows: int) -> np.ndarray:
    """How thick sand lies low on a wall, 0 to 1 per texel: thickest at its
    foot, thinning up over `rows`, in drifts along it."""
    rng = np.random.default_rng(seed)
    y = np.arange(h)[:, None]
    rise = np.clip((y - (h - rows)) / rows, 0, 1)
    drift = mason.smooth(rng, w, h, 24) * 0.4 + mason.smooth(rng, w, h, 5) * 0.25
    return np.clip(rise * 0.9 + drift * rise, 0, 1)


def wall() -> tuple[np.ndarray, np.ndarray]:
    """Coursed ashlar, four cells long and the ruin's full height, and which
    texels are its joints."""
    w, h = 4 * PX, 2 * PX
    s = mason.Sheet(w, h, 9103)
    beds = mason.Sheet(w, h, 1)
    beds.t[:] = 0
    keep = tombs.BEDS
    tombs.BEDS = BEDS
    try:
        tombs.lay_courses(s, COURSES, 40, 112, WALL_VALUES)
    finally:
        tombs.BEDS = keep
    # lay_courses recorded no beds (none asked for); pick them per block by
    # the block's own value field, re-laid: a block in seven grey, one in
    # seven rosy, the same values.
    rng = np.random.default_rng(9107)
    labels = _blocks(s.joint)
    choice = rng.choice(3, size=labels.max() + 1, p=[0.72, 0.14, 0.14])
    beds.t = np.where(labels >= 0, choice[np.maximum(labels, 0)], 0)
    # Weathering stains running down from the joints, a tone darker.
    mason.damp(s, 22, 70)
    px = coloured(s, beds)
    sand = np.where(s.joint, 0.0, sand_low(h, w, 9109, 44))
    px = tombs.dusted(px, sand, (0.2, 0.38))
    px = tombs.grit(px, tombs.grit_field(9113, h, w), amount=WALL_GRIT)
    return px, s.joint


def _blocks(joint: np.ndarray) -> np.ndarray:
    """Label each block (a run of non-joint texels bounded by joints) with
    its own number, wrapping at the edges; joints are -1."""
    h, w = joint.shape
    labels = np.full((h, w), -1, dtype=np.int64)
    n = 0
    for y0 in range(h):
        for x0 in range(w):
            if joint[y0, x0] or labels[y0, x0] >= 0:
                continue
            stack = [(y0, x0)]
            labels[y0, x0] = n
            while stack:
                y, x = stack.pop()
                for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    yy, xx = (y + dy) % h, (x + dx) % w
                    if not joint[yy, xx] and labels[yy, xx] < 0:
                        labels[yy, xx] = n
                        stack.append((yy, xx))
            n += 1
    return labels


def ground() -> np.ndarray:
    """Flags on an eighth-of-a-cell grid, two cells square: squares and
    oblongs of two to four units, each its own value, worn pale in its
    middle, pitted and chipped; sand lodged in the joints, grass and moss
    in some of them, thin drifts of sand over the flags."""
    n, unit = 2 * PX, PX // 8
    cells = n // unit
    s = mason.Sheet(n, n, 9203)
    rng = s.rng
    taken = np.zeros((cells, cells), dtype=bool)
    sizes = [((3, 3), 4.0), ((3, 2), 3.0), ((2, 3), 3.0), ((4, 3), 2.5), ((3, 4), 2.5), ((4, 2), 1.5), ((2, 4), 1.5), ((2, 2), 1.4), ((4, 4), 1.0)]
    weights = np.array([w for _, w in sizes])
    weights = weights / weights.sum()
    for cy in range(cells):
        for cx in range(cells):
            if taken[cy, cx]:
                continue
            for _ in range(40):
                (w, h), _ = sizes[int(rng.choice(len(sizes), p=weights))]
                ys = [(cy + j) % cells for j in range(h)]
                xs = [(cx + i) % cells for i in range(w)]
                if not taken[np.ix_(ys, xs)].any():
                    break
            else:
                for w, h in ((2, 2), (2, 1), (1, 2), (1, 1)):
                    ys = [(cy + j) % cells for j in range(h)]
                    xs = [(cx + i) % cells for i in range(w)]
                    if not taken[np.ix_(ys, xs)].any():
                        break
            taken[np.ix_(ys, xs)] = True
            base = int(rng.choice(FLAG_TONES))
            tombs.ashlar(s, cx * unit, cy * unit, w * unit, h * unit, base, worn=1.0, strata=0.6, pits=6, chip=0.6, crack=0.35)
    px = SANDSTONE[np.clip(s.t, 0, len(SANDSTONE) - 1)]
    px = tombs.grit(px, tombs.grit_field(9211, n, n), amount=GROUND_GRIT)
    # Sand lodged in the joints, in long runs.
    lodged = s.joint & (mason.smooth(rng, n, n, 7) > -0.1) & (rng.random((n, n)) < 0.7)
    px[lodged] = np.clip(SAND * 0.7 + rng.normal(0, 7, (int(lodged.sum()), 1)), 0, 255).astype(np.uint8)
    # Grass and moss where the joints hold water: clumps of green, darker
    # at their heart, a blade or two of light at their edge, spilling a
    # texel onto the flags.
    wet = mason.smooth(rng, n, n, 20) > 0.35
    seeds = s.joint & wet & (rng.random((n, n)) < 0.06)
    clump = np.zeros((n, n), dtype=float)
    for y, x in zip(*np.nonzero(seeds)):
        r = int(rng.integers(1, 4))
        for dy in range(-r, r + 1):
            for dx in range(-r, r + 1):
                d = abs(dx) + abs(dy)
                if d <= r and rng.random() < 0.85 - 0.15 * d:
                    clump[(y + dy) % n, (x + dx) % n] = max(clump[(y + dy) % n, (x + dx) % n], 1 - d / (r + 1))
    green = clump > 0
    tone = np.clip((clump * 3.2).astype(int) + (rng.random((n, n)) < 0.3), 0, 3)
    # Nearer the heart (and in the joint), darker.
    tone = np.where(s.joint & green, np.maximum(tone - 1, 0), tone)
    px[green] = GRASS[3 - tone[green]]
    drift = np.clip((mason.smooth(rng, n, n, 48) - 0.3) * 1.6 + mason.smooth(rng, n, n, 6) * 0.25, 0, 1)
    drift = np.where(green, 0.0, drift)
    px = tombs.dusted(px, drift, (0.14, 0.28))
    return np.roll(px, (unit // 2, unit // 2), (0, 1))


# The sky ------------------------------------------------------------------

SKY_W, SKY_H = 768, 320
# Four rows to a degree; row 0 is 70 degrees up.
PER_DEGREE = 4
TOP_DEGREES = 70
HORIZON_ROW = TOP_DEGREES * PER_DEGREE
# The haze at the horizon: the place's fog colour (`Look::RUINS.sky`).
HAZE = np.array((214, 200, 170), dtype=float)
# The sky's bands, from the zenith down to the haze, with the elevation
# (degrees) at which each begins.
SKY_BANDS = [
    (70, (70, 112, 172)),
    (52, (82, 126, 184)),
    (38, (98, 142, 194)),
    (27, (118, 160, 202)),
    (18, (142, 176, 208)),
    (11, (168, 190, 208)),
    (6, (190, 198, 196)),
    (2.5, (206, 201, 182)),
]
# Cumulus, lit from the upper left: its brightest edge, its lit face, its
# mid tone, its shade and its deep shade under it.
CLOUD = np.array([(246, 242, 232), (230, 228, 226), (204, 206, 218), (170, 178, 202), (142, 152, 184)], dtype=float)
# The far hills (lit face, shaded face) and the nearer wooded ridge
# (crowns lit, crowns shaded, the dark under them).
FAR_HILLS = np.array([(170, 176, 186), (148, 156, 174)], dtype=float)
RIDGE = np.array([(126, 146, 138), (100, 122, 120), (84, 104, 108)], dtype=float)
# The game shows the sky tonemapped; it is stored over this gain.
SKY_GAIN = 10.0


def bayer(h: int, w: int) -> np.ndarray:
    return np.tile(tombs.BAYER, (h // 4 + 1, w // 4 + 1))[:h, :w]


def elevation(row: np.ndarray) -> np.ndarray:
    return TOP_DEGREES - (row + 0.5) / PER_DEGREE


def sky_base() -> np.ndarray:
    """The bands of the open sky, each meeting the next in a few rows of
    the ordered dither."""
    h, w = SKY_H, SKY_W
    # Within the lowest 1.2 degrees of a band it dithers into the next.
    e = elevation(np.arange(h))[:, None] - 1.2 * bayer(h, w)
    out = np.zeros((h, w, 3))
    out[:] = HAZE
    for start, colour in reversed(SKY_BANDS):
        out[e >= start] = colour
    return out


def puff(mask: np.ndarray, tone: np.ndarray, cx: float, cy: float, r: float, base: float, w: int) -> None:
    """One puff of a cloud: a disc of radius `r` (rows squashed a little),
    cut flat at the cloud's `base`, drawn over what is there: lit along its
    upper left, its face light, shaded toward its lower right and darker
    still near the base."""
    y0, y1 = int(cy - r) - 1, int(min(cy + r, base)) + 1
    x0, x1 = int(cx - r * 1.3) - 1, int(cx + r * 1.3) + 2
    for y in range(max(y0, 0), min(y1, SKY_H)):
        for x in range(x0, x1):
            dx, dy = (x - cx) / 1.3, y - cy
            if dx * dx + dy * dy > r * r or y > base:
                continue
            xx = x % w
            # Toward the light (upper left) the face is lit.
            lean = (-dx * 0.55 - dy * 0.85) / r
            rim = np.sqrt(dx * dx + dy * dy) / r
            depth = (y - (base - r * 0.6)) / (r * 0.6)
            if lean > 0.35 and rim > 0.72:
                t = 0
            elif lean > -0.25:
                t = 1
            elif lean > -0.62 or rim < 0.55:
                t = 2
            else:
                t = 3
            if depth > 0.45:
                t = max(t, 3)
            if depth > 0.85:
                t = 4
            mask[y, xx] = True
            tone[y, xx] = t


def cloud(mask, tone, rng, cx: float, base: float, width: float, height: float, w: int) -> None:
    """A cumulus `width` across and `height` tall standing on its flat
    `base`: a row of puffs along the base, smaller ones on them, the
    biggest near the middle, drawn back to front."""
    puffs = []
    n = max(3, int(width / (height * 0.7)))
    for i in range(n):
        f = (i + 0.5) / n
        x = cx + (f - 0.5) * width
        r = height * (0.38 + 0.4 * np.sin(np.pi * f) * rng.uniform(0.75, 1.1))
        puffs.append((x, base - r * 0.55, r))
    for _ in range(max(1, n - 1)):
        f = rng.uniform(0.2, 0.8)
        x = cx + (f - 0.5) * width
        r = height * rng.uniform(0.3, 0.5) * np.sin(np.pi * f)
        top = base - height * 0.55 - r * 0.3
        puffs.append((x, top, r))
    # Back to front: higher puffs first, so the lower ones' lit edges
    # cross them.
    for x, y, r in sorted(puffs, key=lambda p: p[1]):
        puff(mask, tone, x, y, r, base, w)


def ridge_line(rng, w: int, heights: tuple[float, float], waves) -> tuple[np.ndarray, np.ndarray]:
    """A skyline in degrees above the horizon, wrapping round: a sum of
    slow waves and a little roughness; and its slope without the
    roughness, which faces turn toward the light."""
    x = np.arange(w) / w * 2 * np.pi
    line = np.zeros(w)
    for k, amp in waves:
        line += amp * np.sin(k * x + rng.uniform(0, 2 * np.pi))
    line = (line - line.min()) / (np.ptp(line) + 1e-9)
    line = heights[0] + line * (heights[1] - heights[0])
    rough = np.cumsum(rng.normal(0, 0.12, w))
    rough -= np.linspace(0, rough[-1], w)
    return line + rough * 0.25, np.gradient(line)


def sky() -> np.ndarray:
    rng = np.random.default_rng(9301)
    h, w = SKY_H, SKY_W
    out = sky_base()
    rows = np.arange(h)[:, None] * np.ones((1, w))
    e = elevation(rows)
    d = bayer(h, w)
    # The far hills: a blue-grey range, its faces toward the light a step
    # paler, melting into the haze low down.
    far, slope = ridge_line(rng, w, (3.0, 9.5), [(3, 1.0), (7, 0.55), (13, 0.3), (23, 0.15)])
    on = e < far[None, :]
    lit = (slope[None, :] < 0.0) & on
    hills = np.where(lit[..., None], FAR_HILLS[0], FAR_HILLS[1])
    out = np.where(on[..., None], hills, out)
    # The nearer wooded ridge: a line of crowns, lit on top, darker
    # beneath, each crown a bump of a degree or so.
    near, _ = ridge_line(rng, w, (1.2, 4.2), [(2, 1.0), (5, 0.6), (11, 0.25)])
    crowns = np.zeros(w)
    x = 0
    while x < w:
        size = int(rng.integers(5, 12))
        bump = np.sin(np.linspace(0, np.pi, size)) * rng.uniform(0.5, 1.2)
        for i in range(size):
            crowns[(x + i) % w] = max(crowns[(x + i) % w], bump[i])
        x += int(size * rng.uniform(0.55, 0.85))
    top = near + crowns
    on_near = e < top[None, :]
    under = top[None, :] - e
    t = np.where(under < 0.45 + 0.4 * d, 0, np.where(under < 1.6 + 0.6 * d, 1, 2))
    out = np.where(on_near[..., None], RIDGE[t], out)
    # The haze: everything melts toward it in the last degrees, and below
    # the horizon it is the haze alone.
    melt = np.clip(1 - (e - 0.0) / 4.0, 0, 1)
    melt = np.where(melt > 0.66 + 0.33 * d, 1.0, np.where(melt > 0.33 + 0.33 * d, 0.55, np.where(melt > d * 0.33, 0.25, 0.0)))
    out = out * (1 - melt[..., None]) + HAZE * melt[..., None]
    # The clouds: big ones high, smaller and flatter toward the horizon,
    # 
    mask = np.zeros((h, w), dtype=bool)
    tone = np.zeros((h, w), dtype=np.int64)
    specs = []
    for _ in range(5):
        specs.append((rng.uniform(0, w), rng.uniform(26, 40), rng.uniform(70, 130), rng.uniform(28, 44)))
    for _ in range(7):
        specs.append((rng.uniform(0, w), rng.uniform(13, 25), rng.uniform(44, 90), rng.uniform(14, 24)))
    for _ in range(9):
        specs.append((rng.uniform(0, w), rng.uniform(6.5, 12), rng.uniform(22, 52), rng.uniform(6, 11)))
    # Far ones first.
    for cx, deg, width, height in sorted(specs, key=lambda c: c[1]):
        base = (TOP_DEGREES - deg) * PER_DEGREE
        cloud(mask, tone, rng, cx, base, width, height, w)
    clouds = CLOUD[tone]
    # Low clouds take the haze: a step toward it for every few degrees
    # nearer the horizon.
    fade = np.clip((14 - e) / 12, 0, 0.6)
    fade = np.where(fade > 0.4 + 0.2 * d, 0.55, np.where(fade > 0.15 + 0.2 * d, 0.3, 0.0))
    clouds = clouds * (1 - fade[..., None]) + HAZE * fade[..., None]
    out = np.where(mask[..., None], clouds, out)
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


def stored(px: np.ndarray) -> np.ndarray:
    """The sky as the game stores it: each colour as it must be before
    tonemapping (`untonemapped`) to show as drawn, over `SKY_GAIN`."""
    c = px.astype(float) / 255
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    luma = np.minimum(lin @ [0.2126, 0.7152, 0.0722], 0.95)
    raw = lin / (1 - luma)[..., None] / SKY_GAIN
    assert raw.max() <= 1.0, raw.max()
    s = np.where(raw <= 0.0031308, raw * 12.92, 1.055 * np.power(raw, 1 / 2.4) - 0.055)
    return np.clip(np.round(s * 255), 0, 255).astype(np.uint8)


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--preview", type=Path, help="also write each surface tiled 2 x 2 and enlarged, and the sky as drawn")
    a = p.parse_args()
    wall_px, _ = wall()
    sky_px = sky()
    out = {"sandstone": wall_px, "floor": ground(), "sky": stored(sky_px)}
    for name, pixels in out.items():
        kits.save_png(Image.fromarray(pixels), OUT / f"{name}.png")
        lum = kits.luminance(pixels.astype(float))
        print(f"{name:10s} {pixels.shape[1]} x {pixels.shape[0]}  luminance {lum:.3f}  noise {kits.noise(pixels.astype(float)):.3f}  colours {len(np.unique(pixels.reshape(-1, 3), axis=0))}")
        if a.preview:
            a.preview.mkdir(parents=True, exist_ok=True)
            if name == "sky":
                Image.fromarray(sky_px).resize((SKY_W * 2, SKY_H * 2), Image.NEAREST).save(a.preview / "sky.png")
                continue
            tiled = np.tile(pixels, (2, 2, 1))
            Image.fromarray(tiled).resize((tiled.shape[1] * 2, tiled.shape[0] * 2), Image.NEAREST).save(a.preview / f"{name}.png")


if __name__ == "__main__":
    main()
