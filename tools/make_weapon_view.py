#!/usr/bin/env python3
"""Make the first-person weapon overlays from painted poses.

    python3 tools/make_weapon_view.py [--previews DIR] [--weapon NAME]

tools/weapon_view.json lists each weapon's frames in atlas order. A frame
names where it comes from:

    source   a raw painting under art/generated/ (a whole 4:3 screen, as
             tools/paint.py returned it), or an existing atlas such as
             crates/zrpg/assets/sword.png together with
    cell     which 320 x 240 cell of that atlas (4 columns, row-major),
             copied exactly as it is there;
             or null for an empty frame (the weapon below the view)

and a painting may give, to register the pose with the others:

    crop     [left, top, right, bottom] of the source to use (default: all
             of it, which should be 4:3)
    scale    how large the crop is drawn, as a fraction of the screen
             (default 1: it fills the screen). The pose stays anchored at
             the screen's bottom-right corner, where the arm enters.
    nudge    [right, down] in screen pixels, applied last (a cell may be
             nudged too)

The same painting may appear more than once, nudged: the mace's return
frames are its rest pose lowered, rising back into place. And, for the
attacks:

    ms       how long it shows when an attack plays it (a proposal)
    contact  true on the frame where the blow lands

Each attack lists the frames it plays in order (by name; an entry may also
be {"frame": name, "ms": n} to hold a shared frame for a different time).
The weapon at rest is frame 0 and is not listed: the game shows it whenever
no attack is playing, as it does with the sword.

For each weapon this writes its atlas, e.g. crates/zrpg/assets/weapons/mace.png:
the frames as whole 320 x 240 screen overlays, drawn at the screen origin,
in a sheet 4 frames wide, row-major, with no padding and transparent
wherever nothing is painted.

Per painted frame: crop, downscale by area to 320 x 240 (times the scale),
place and nudge, cut the alpha at one half (every painted pixel ends solid
or clear), then drop stray specks and fill pinholes of a few pixels.

Frames copied from an atlas (cell) skip all of that and everything below:
they keep the atlas's own colours and soft alpha, so a sword cut that plays
the kit's frames shows them exactly as crates/zrpg/assets/sword.png does.

Per weapon, over its painted frames:

  - Shared colours. Every weapon is held in the same bare hand and charcoal
    sleeve as the sword, so those two are matched to the sword kit's own
    frames (manifest: shared_colours). The clear cases of each (skin: warm,
    lit; sleeve: grey, dark) are averaged in Oklab, here and in the kit.
    Lightness then follows one curve through (0, 0), the sleeve's mean, the
    skin's mean and (1, 1), each mean landing on the kit's, linear between,
    so the whole painting sits at the sword's brightness without its gold
    or blue setting the scale; and colours near each material move by the
    difference of its mean a and b to the kit's (fading out over a soft
    margin), so the hand keeps the kit's warmth.
  - Palette. One palette of at most 32 colours is found from all of the
    weapon's painted frames together, in Oklab (median cut, then k-means),
    so the poses cannot flicker against each other. A few of its colours
    are the kit's own: found once from the kit's hand (skin and grip,
    shadows included) and sleeve, and kept as they are (manifest:
    shared_colours.palette_entries), so a hand is painted in the same
    colours whatever it holds. Every painted pixel takes its nearest palette
    colour; a clear case of skin or sleeve, its nearest of that kind. It
    prints how far the hand and sleeve then are from the kit's (Oklab
    distance of the means).

With --previews DIR it also writes, for each weapon, a labelled contact
sheet (2x) and, for each attack, an animated GIF at 3x nearest playing the
proposed timings, with the weapon at rest before and after (the long holds
are for the preview only; a kit cell's soft edge is reduced to the GIF's
256 colours there, and only there). It checks every attack against the
game's rule: a swing lands the instant Attack is pressed and the next is
allowed 500 ms later, so contact must show within about 110 ms and the
attack must end by 450 ms. It prints each attack as a (frame, seconds)
table, like the sword's SWING in crates/zrpg/src/hud.rs.

Standard library and Pillow only.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "tools/weapon_view.json"

SCREEN = (320, 240)
COLUMNS = 4
# The kit's preview background, behind the sheets and GIFs only.
PREVIEW_BG = (38, 42, 43)
# Preview holds of the weapon at rest, before and after each attack.
REST_MS = 500


# --- Oklab (Björn Ottosson's), from and to 8-bit sRGB -------------------------

LINEAR = [(v / 12.92) if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in (i / 255 for i in range(256))]


def to_srgb8(c: float) -> int:
    c = min(max(c, 0.0), 1.0)
    return round(255 * (12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055))


def oklab(rgb: tuple[int, int, int]) -> tuple[float, float, float]:
    r, g, b = (LINEAR[v] for v in rgb)
    l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b
    m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b
    s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b
    l, m, s = (math.copysign(abs(v) ** (1 / 3), v) for v in (l, m, s))
    return (
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    )


def srgb(lab: tuple[float, float, float]) -> tuple[int, int, int]:
    """Back to 8-bit sRGB; out-of-gamut channels are clipped."""
    L, a, b = lab
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (
        to_srgb8(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
        to_srgb8(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
        to_srgb8(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
    )


def dist2(p, q) -> float:
    return (p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2 + (p[2] - q[2]) ** 2


# --- One frame: crop, downscale, place, cut the alpha, clean up -------------------


def place(frame: dict) -> Image.Image:
    """The frame's pose as a 320 x 240 RGBA screen overlay, alpha untouched."""
    screen = Image.new("RGBA", SCREEN)
    if frame.get("source") is None:  # an empty frame: the weapon is below the view
        return screen
    src = Image.open(ROOT / frame["source"]).convert("RGBA")
    if "cell" in frame:
        x, y = (frame["cell"] % COLUMNS) * SCREEN[0], (frame["cell"] // COLUMNS) * SCREEN[1]
        src = src.crop((x, y, x + SCREEN[0], y + SCREEN[1]))
    if "crop" in frame:
        src = src.crop(tuple(frame["crop"]))
    scale = frame.get("scale", 1.0)
    size = (round(SCREEN[0] * scale), round(SCREEN[1] * scale))
    if src.width * SCREEN[1] != src.height * SCREEN[0]:
        print(f"  note: {frame['name']}: source {src.size} is not 4:3; it is stretched to fit")
    # Box filter: each screen pixel is the average of the source pixels it
    # covers. Pillow averages RGBA with premultiplied alpha, so clear pixels
    # lend the edges no colour.
    pose = src if src.size == size else src.resize(size, Image.BOX)
    dx, dy = frame.get("nudge", (0, 0))
    # Anchored bottom-right: a larger scale reaches further up and left.
    screen.paste(pose, (SCREEN[0] - size[0] + dx, SCREEN[1] - size[1] + dy))
    return screen


def pixels_of(im: Image.Image) -> list:
    """An image's pixels as a flat, row-major list of tuples."""
    data, n = im.tobytes(), len(im.getbands())
    return list(zip(*(data[i::n] for i in range(n))))


def cut_alpha(im: Image.Image, cut: int) -> list:
    """Pixels as a flat list: solid (alpha 255) where alpha >= cut, else clear."""
    return [(r, g, b, 255) if a >= cut else (0, 0, 0, 0) for r, g, b, a in pixels_of(im.convert("RGBA"))]


def regions(mask: list, width: int, height: int, diagonal: bool):
    """Yield the connected regions of True pixels, as lists of indices: joined
    through corners too if `diagonal` (8-connected), else only edge to edge."""
    steps = [(dx, dy) for dy in (-1, 0, 1) for dx in (-1, 0, 1) if (dx or dy) and (diagonal or not (dx and dy))]
    seen = bytearray(len(mask))
    for start, on in enumerate(mask):
        if not on or seen[start]:
            continue
        seen[start] = 1
        region, i = [start], 0
        while i < len(region):
            p = region[i]
            i += 1
            x, y = p % width, p // width
            for dx, dy in steps:
                nx, ny = x + dx, y + dy
                if 0 <= nx < width and 0 <= ny < height:
                    q = ny * width + nx
                    if mask[q] and not seen[q]:
                        seen[q] = 1
                        region.append(q)
        yield region


def clean(pixels: list, min_px: int) -> tuple[int, int]:
    """Drop solid specks smaller than min_px and fill clear pinholes smaller
    than min_px that do not touch the screen edge (each takes the mean of its
    solid neighbours). Returns (specks dropped, holes filled)."""
    w, h = SCREEN
    specks = holes = 0
    # Solid shapes join through corners (a one-pixel diagonal line is one
    # line), so clear gaps must not: a gap closed by such a line is a hole.
    for region in regions([p[3] == 255 for p in pixels], w, h, diagonal=True):
        if len(region) < min_px:
            specks += 1
            for p in region:
                pixels[p] = (0, 0, 0, 0)
    for region in regions([p[3] == 0 for p in pixels], w, h, diagonal=False):
        if len(region) >= min_px:
            continue
        if any(p % w in (0, w - 1) or p // w in (0, h - 1) for p in region):
            continue
        around = []
        for p in region:
            x, y = p % w, p // w
            for ny in (y - 1, y, y + 1):
                for nx in (x - 1, x, x + 1):
                    q = pixels[ny * w + nx]
                    if q[3] == 255:
                        around.append(q)
        if around:
            holes += 1
            mean = tuple(round(sum(c[i] for c in around) / len(around)) for i in range(3))
            for p in region:
                pixels[p] = mean + (255,)
    return specks, holes


# --- Shared colours: the hand and sleeve, matched to the sword kit's --------------


def ramp(v: float, lo: float, hi: float) -> float:
    """0 at or below lo, 1 at or above hi, linear between."""
    if hi <= lo:
        return float(v >= lo)
    return min(max((v - lo) / (hi - lo), 0.0), 1.0)


def lch(lab: tuple[float, float, float]) -> tuple[float, float, float]:
    """Oklab as lightness, chroma and hue in degrees."""
    L, a, b = lab
    return L, math.hypot(a, b), math.degrees(math.atan2(b, a)) % 360


def is_core(lab, gate: dict) -> bool:
    """Whether a colour is a clear case of the material the gate describes:
    its L, C (and hue, if the gate has one) inside the gate's ranges."""
    L, C, h = lch(lab)
    return (
        gate["L"][0] <= L <= gate["L"][1]
        and gate["C"][0] <= C <= gate["C"][1]
        and ("hue" not in gate or gate["hue"][0] <= h <= gate["hue"][1])
    )


def membership(lab, gate: dict) -> float:
    """1 inside the gate, falling linearly to 0 over its soft margins."""
    L, C, h = lch(lab)
    soft = gate["soft"]
    w = 1.0
    for v, key in ((L, "L"), (C, "C"), (h, "hue")):
        if key in gate:
            lo, hi = gate[key]
            w = min(w, ramp(v, lo - soft[key], lo), 1.0 - ramp(v, hi, hi + soft[key]))
    return w


def core_means(pixel_lists: list, gates: dict) -> dict:
    """Mean Oklab colour of each material's clear cases among the solid pixels,
    with how many pixels that is: {material: (n, (L, a, b))}."""
    sums = {k: [0, 0.0, 0.0, 0.0] for k in gates}
    cache: dict = {}
    for pixels in pixel_lists:
        for r, g, b, a in pixels:
            if a != 255:
                continue
            rgb = (r, g, b)
            if rgb not in cache:
                lab = oklab(rgb)
                cache[rgb] = (lab, [k for k, gate in gates.items() if is_core(lab, gate)])
            lab, kinds = cache[rgb]
            for k in kinds:
                s = sums[k]
                s[0] += 1
                for i in range(3):
                    s[i + 1] += lab[i]
    return {k: (s[0], tuple(v / s[0] for v in s[1:])) for k, s in sums.items() if s[0]}


def shared_colour_map(ours: dict, kit: dict, gates: dict):
    """The colour change that puts our hand and sleeve on the kit's (see the
    docstring): one lightness curve for every colour, and a shift of a and b
    for the colours near each material. Materials we lack are left alone."""
    kinds = [k for k in gates if k in ours and k in kit]
    points = sorted((ours[k][1][0], kit[k][1][0]) for k in kinds)
    xs, ys = [0.0] + [p[0] for p in points] + [1.0], [0.0] + [p[1] for p in points] + [1.0]
    assert all(x0 < x1 for x0, x1 in zip(xs, xs[1:])) and all(y0 < y1 for y0, y1 in zip(ys, ys[1:])), (
        f"shared colours out of order: {points}"
    )
    shift = {k: (kit[k][1][1] - ours[k][1][1], kit[k][1][2] - ours[k][1][2]) for k in kinds}

    def curve(L: float) -> float:
        for x0, y0, x1, y1 in zip(xs, ys, xs[1:], ys[1:]):
            if L <= x1:
                return y0 + (y1 - y0) * (L - x0) / (x1 - x0)
        return L

    def colour(rgb: tuple[int, int, int]) -> tuple[int, int, int]:
        lab = oklab(rgb)
        a, b = lab[1], lab[2]
        for k in kinds:
            w = membership(lab, gates[k])
            a += w * shift[k][0]
            b += w * shift[k][1]
        return srgb((curve(lab[0]), a, b))

    return colour, {k: (ours[k][1][0], kit[k][1][0], shift[k]) for k in kinds}


def distances(ours: dict, kit: dict) -> dict:
    """Oklab distance between our mean of each material and the kit's."""
    return {k: math.dist(ours[k][1], kit[k][1]) for k in ours if k in kit}


# --- Palette: median cut, then k-means, in Oklab ---------------------------------


def find_palette(colours: dict, size: int, weight_power: float, fixed: list | tuple = ()) -> list:
    """Up to `size` Oklab colours for the given {rgb: pixel count}.

    Colours are first gathered into bins (sRGB at 5 bits a channel) to keep
    pure Python quick. Each bin's weight is its pixel count raised to
    `weight_power` (below 1, small details such as highlights and the accent
    count for more than their area alone). Median cut gives the start;
    weighted k-means refines it.

    `fixed` Oklab colours belong to the palette as given (they come first):
    k-means gives them the colours nearest them but never moves them, and
    median cut starts the rest from the colours they leave uncovered.
    """
    bins: dict = {}
    for rgb, n in colours.items():
        key = (rgb[0] >> 3, rgb[1] >> 3, rgb[2] >> 3)
        lab = oklab(rgb)
        acc = bins.setdefault(key, [0, 0.0, 0.0, 0.0])
        acc[0] += n
        for i in range(3):
            acc[i + 1] += lab[i] * n
    points = [((s0 / n, s1 / n, s2 / n), n**weight_power) for n, s0, s1, s2 in bins.values()]
    fixed = list(fixed)
    free = size - len(fixed)
    assert free >= 0, "more fixed colours than the palette holds"
    # What the fixed colours already cover (closer than about one shade).
    cover = 0.03**2
    open_points = [(p, w) for p, w in points if all(dist2(p, f) > cover for f in fixed)]
    if len(open_points) <= free:
        return fixed + [p for p, _ in open_points]

    def mean(group):
        total = sum(w for _, w in group)
        return tuple(sum(p[i] * w for p, w in group) / total for i in range(3))

    # Median cut: split the box with the most weighted spread, across its
    # longest axis, at the weighted median, until there are `free` boxes.
    boxes = [open_points]
    while len(boxes) < free:
        best, best_score, best_axis = None, -1.0, 0
        for b in boxes:
            if len(b) < 2:
                continue
            for axis in range(3):
                lo = min(p[axis] for p, _ in b)
                hi = max(p[axis] for p, _ in b)
                score = (hi - lo) * sum(w for _, w in b) ** 0.5
                if score > best_score:
                    best, best_score, best_axis = b, score, axis
        if best is None:
            break
        best.sort(key=lambda pw: pw[0][best_axis])
        half, run = sum(w for _, w in best) / 2, 0.0
        for cut, (_, w) in enumerate(best):
            run += w
            if run >= half:
                break
        cut = min(max(cut, 1), len(best) - 1)  # both halves keep a colour
        boxes.remove(best)
        boxes += [best[:cut], best[cut:]]
    centres = fixed + [mean(b) for b in boxes if b]

    # Weighted k-means (Lloyd) over every colour, until the centres stop
    # moving; the fixed ones stay where they are.
    for _ in range(40):
        groups = [[] for _ in centres]
        for p, w in points:
            k = min(range(len(centres)), key=lambda j: dist2(p, centres[j]))
            groups[k].append((p, w))
        moved = 0.0
        new = list(fixed)
        for c, g in zip(centres[len(fixed):], groups[len(fixed):]):
            m = mean(g) if g else c
            moved = max(moved, dist2(c, m))
            new.append(m)
        centres = new
        if moved < 1e-8:
            break
    return centres


# --- Previews -------------------------------------------------------------------


def font(size: int):
    try:
        return ImageFont.load_default(size=size)
    except TypeError:  # an older Pillow without scalable default fonts
        return ImageFont.load_default()


def on_bg(frame: Image.Image, scale: int) -> Image.Image:
    bg = Image.new("RGBA", SCREEN, PREVIEW_BG + (255,))
    bg.alpha_composite(frame)
    return bg.convert("RGB").resize((SCREEN[0] * scale, SCREEN[1] * scale), Image.NEAREST)


def contact_sheet(weapon: dict, frames: list, palette_rgb: list, out: Path) -> None:
    scale, label_h = 2, 34
    cw, ch = SCREEN[0] * scale, SCREEN[1] * scale + label_h
    rows = math.ceil(len(frames) / COLUMNS)
    swatch = 36
    sheet = Image.new("RGB", (cw * COLUMNS, ch * rows + swatch + 12), (16, 17, 18))
    draw = ImageDraw.Draw(sheet)
    text = font(18)
    contacts = {f["name"] for f in weapon["frames"] if f.get("contact")}
    for i, (meta, im) in enumerate(zip(weapon["frames"], frames)):
        x, y = (i % COLUMNS) * cw, (i // COLUMNS) * ch
        sheet.paste(on_bg(im, scale), (x, y))
        label = f"{i:02d} {meta['name']}"
        if meta.get("ms"):
            label += f"  {meta['ms']} ms"
        if meta["name"] in contacts:
            label += "  CONTACT"
        draw.text((x + 8, y + SCREEN[1] * scale + 6), label, fill=(225, 225, 225), font=text)
    y = ch * rows + 6
    for i, c in enumerate(palette_rgb):
        draw.rectangle((8 + i * (swatch + 4), y, 8 + i * (swatch + 4) + swatch, y + swatch), fill=c)
    sheet.save(out)


def attack_gif(frames: dict, steps: list, palette_rgb: list, out: Path) -> None:
    """Rest, the attack at its timings, rest; 3x nearest on the preview grey.
    A painted frame uses the weapon's exact palette plus the grey, so nothing
    is re-quantized or dithered. A kit cell's soft edge over the grey makes
    more colours than a GIF frame holds; such a frame gets its own palette
    of 256 (median cut, no dither), in the preview only."""
    colours = [PREVIEW_BG] + [c for c in palette_rgb if c != PREVIEW_BG]
    flat = [v for c in colours for v in c] + [0] * (768 - 3 * len(colours))
    index = {c: i for i, c in enumerate(colours)}
    shown = [("idle", REST_MS)] + steps + [("idle", REST_MS)]
    images, durations = [], []
    for name, ms in shown:
        rgb = on_bg(frames[name], 3)
        px = pixels_of(rgb)
        if all(c in index for c in set(px)):
            p = Image.frombytes("P", rgb.size, bytes(index[c] for c in px))
            p.putpalette(flat)
        else:
            p = rgb.quantize(256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        images.append(p)
        durations.append(ms)
    images[0].save(out, save_all=True, append_images=images[1:], duration=durations, loop=0, optimize=False, disposal=1)


# --- The weapons ------------------------------------------------------------------


def attack_steps(weapon: dict, attack: dict) -> list:
    by_name = {f["name"]: f for f in weapon["frames"]}
    steps = []
    for entry in attack["frames"]:
        name, ms = (entry, None) if isinstance(entry, str) else (entry["frame"], entry.get("ms"))
        assert name in by_name, f"{weapon['name']}/{attack['name']}: no frame named {name!r}"
        ms = ms if ms is not None else by_name[name].get("ms")
        assert ms and ms % 10 == 0 and ms >= 20, f"{weapon['name']}/{attack['name']}/{name}: give ms, a multiple of 10, at least 20"
        steps.append((name, ms))
    return steps


def check_timing(weapon: dict, attack: dict, steps: list, rules: dict) -> tuple[int, int]:
    contacts = {f["name"] for f in weapon["frames"] if f.get("contact")}
    hits = [i for i, (name, _) in enumerate(steps) if name in contacts]
    where = f"{weapon['name']}/{attack['name']}"
    assert len(hits) == 1, f"{where}: needs exactly one contact frame, has {len(hits)}"
    contact_ms = sum(ms for _, ms in steps[: hits[0]])
    total = sum(ms for _, ms in steps)
    lo, hi = rules["contact_ms"]
    assert lo <= contact_ms <= hi, f"{where}: contact shows at {contact_ms} ms, not within {lo}-{hi} ms"
    assert total <= rules["max_total_ms"] < rules["cooldown_ms"], f"{where}: {total} ms outlasts {rules['max_total_ms']} ms"
    return contact_ms, total


def make(weapon: dict, cfg: dict, kit_means: dict, kit_entries: list, previews: Path | None) -> None:
    name = weapon["name"]
    names = [f["name"] for f in weapon["frames"]]
    assert len(set(names)) == len(names), f"{name}: frame names must be unique"
    assert names[0] == "idle", f"{name}: frame 0 must be the weapon at rest, named idle"
    print(f"{name}: {len(names)} frames")

    # Frames: a cell copied exactly; a painting solid or clear, cleaned; an
    # empty frame clear.
    cut = round(255 * cfg["alpha_cut"])
    frames: list = [None] * len(names)
    pixels: dict = {}
    for i, f in enumerate(weapon["frames"]):
        if "cell" in f:
            assert "crop" not in f and f.get("scale", 1) == 1, f"{name}/{f['name']}: a cell is copied as it is"
            frames[i] = place(f)
            continue
        px = cut_alpha(place(f), cut)
        specks, holes = clean(px, cfg["min_speck_px"])
        if specks or holes:
            print(f"  {f['name']}: dropped {specks} speck(s), filled {holes} pinhole(s)")
        pixels[i] = px
    painted = [i for i, f in enumerate(weapon["frames"]) if f.get("source") is not None and "cell" not in f]

    # Shared colours: our hand and sleeve onto the kit's.
    gates = cfg["shared_colours"]["materials"]
    ours = core_means([pixels[i] for i in painted], gates)
    colour, moves = shared_colour_map(ours, kit_means, gates)
    for k, (L0, L1, (da, db)) in moves.items():
        print(f"  {k}: L {L0:.3f} -> {L1:.3f}, a {da:+.3f}, b {db:+.3f}")
    mapped: dict = {}
    for i in painted:
        px = pixels[i]
        for j, (r, g, b, a) in enumerate(px):
            if a == 255:
                rgb = (r, g, b)
                if rgb not in mapped:
                    mapped[rgb] = colour(rgb)
                px[j] = mapped[rgb] + (255,)

    # One palette for all the painted frames, the kit's hand and sleeve
    # colours among it.
    counts: dict = {}
    for px in pixels.values():
        for r, g, b, a in px:
            if a == 255:
                counts[(r, g, b)] = counts.get((r, g, b), 0) + 1
    centres = find_palette(counts, cfg["palette_size"], cfg["palette_weight_power"], kit_entries) if counts else []
    palette_rgb = sorted({srgb(c) for c in centres}, key=lambda c: oklab(c)[0])
    palette_lab = [oklab(c) for c in palette_rgb]
    # A clear case of skin or sleeve takes the nearest palette colour of its
    # own kind, so a hand lit brighter than the kit's cannot pick up flecks
    # of gold or wood.
    pools = {k: [i for i, lab in enumerate(palette_lab) if is_core(lab, gate)] for k, gate in gates.items()}
    nearest: dict = {}
    for rgb in counts:
        lab = oklab(rgb)
        pool = next((pools[k] for k, gate in gates.items() if pools[k] and is_core(lab, gate)), range(len(palette_lab)))
        nearest[rgb] = palette_rgb[min(pool, key=lambda k: dist2(lab, palette_lab[k]))]
    for i, px in pixels.items():
        solid = [nearest[(r, g, b)] + (255,) if a == 255 else (0, 0, 0, 0) for r, g, b, a in px]
        pixels[i] = solid
        frames[i] = Image.frombytes("RGBA", SCREEN, bytes(v for p in solid for v in p))
    after = distances(core_means([pixels[i] for i in painted], gates), kit_means)
    print(f"  palette: {len(palette_rgb)} colours; " + ", ".join(f"{k} {d:.3f} from the kit's" for k, d in after.items()))

    # The atlas.
    rows = math.ceil(len(frames) / COLUMNS)
    atlas = Image.new("RGBA", (SCREEN[0] * COLUMNS, SCREEN[1] * rows))
    for i, im in enumerate(frames):
        atlas.paste(im, ((i % COLUMNS) * SCREEN[0], (i // COLUMNS) * SCREEN[1]))
    out = ROOT / weapon["atlas"]
    out.parent.mkdir(parents=True, exist_ok=True)
    atlas.save(out, optimize=True)
    print(f"  wrote {out.relative_to(ROOT)} ({atlas.width} x {atlas.height})")

    # Attacks: check the timing, print the game's table, preview.
    by_name = dict(zip(names, frames))
    for attack in weapon["attacks"]:
        steps = attack_steps(weapon, attack)
        # A weapon may carry its own rule (the bow has its own cooldown).
        contact_ms, total = check_timing(weapon, attack, steps, weapon.get("timing", cfg["timing"]))
        table = ", ".join(f"({names.index(n)}, {ms / 1000:.2f})" for n, ms in steps)
        print(f"  {attack['name']}: contact at {contact_ms} ms, over at {total} ms: [{table}]")
        if previews:
            attack_gif(by_name, steps, palette_rgb, previews / f"{name}-{attack['name']}-3x.gif")
    if previews:
        contact_sheet(weapon, frames, palette_rgb, previews / f"{name}-sheet.png")


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--previews", type=Path, help="folder for contact sheets and GIFs")
    p.add_argument("--weapon", help="make only this weapon")
    a = p.parse_args()
    cfg = json.loads(MANIFEST.read_text())
    assert tuple(cfg["screen"]) == SCREEN and cfg["columns"] == COLUMNS
    if a.previews:
        a.previews.mkdir(parents=True, exist_ok=True)

    # The sword kit's own hand and sleeve, which new art is matched to.
    ref = cfg["shared_colours"]
    kit = Image.open(ROOT / ref["atlas"]).convert("RGBA")
    cut = round(255 * cfg["alpha_cut"])
    kit_frames = []
    for i in ref["cells"]:
        x, y = (i % COLUMNS) * SCREEN[0], (i // COLUMNS) * SCREEN[1]
        kit_frames.append(cut_alpha(kit.crop((x, y, x + SCREEN[0], y + SCREEN[1])), cut))
    kit_means = core_means(kit_frames, ref["materials"])
    for k, (n, (L, A, B)) in kit_means.items():
        print(f"kit {k}: {n} px, Oklab {L:.3f} {A:+.3f} {B:+.3f}")
    # And the colours every weapon's palette takes from the kit's hand and
    # sleeve, so a hand is painted in the same few colours whatever it holds.
    kit_entries = []
    for k, spec in ref["palette_entries"].items():
        counts: dict = {}
        for px in kit_frames:
            for r, g, b, al in px:
                if al == 255 and is_core(oklab((r, g, b)), spec):
                    counts[(r, g, b)] = counts.get((r, g, b), 0) + 1
        found = find_palette(counts, spec["count"], cfg["palette_weight_power"])
        print(f"kit {k} colours: " + " ".join("#%02x%02x%02x" % srgb(c) for c in sorted(found)))
        kit_entries += sorted(found)

    for weapon in cfg["weapons"]:
        if a.weapon in (None, weapon["name"]):
            make(weapon, cfg, kit_means, kit_entries, a.previews)


if __name__ == "__main__":
    main()
