#!/usr/bin/env python3
"""Normal sheets for the creatures and the props, drawn from their own paint.

    python3 tools/make_sprite_normals.py [--check] [--only NAME ...]

A creature or a prop is a flat card with a painting on it, so a light beside
it lit the whole card alike. This gives every sheet a second sheet of
tangent-space normals, laid out exactly as its colours are, so the game's
lights fall on each texel as on a modelled thing: a torch at your right
lights a creature's right side, a fixture behind it catches its edge.

It reads only what is in the tree and writes beside it:

    crates/zrpg/assets/creatures/<name>.png  ->  <name>_n.png   (quarter size)
    crates/zrpg/assets/zombie.png            ->  zombie_n.png
    crates/zrpg/assets/props/<place>.png     ->  <place>_n.png

(the props' boxes and kinds come from crates/zrpg/src/prop_sheets.rs).

How a normal is drawn, as one would draw it by hand over the painting:

  - Volume first, from the silhouette. Each shape is blown up from its
    edge: the height that solves "every texel is a little above the mean
    of its neighbours, and the edge is at zero" is a round cross-section
    for a limb of any width (its square root is a half circle across a
    strip), with no ridge down its middle and no seam where a limb meets a
    body. A wide shape is not left a balloon: heights are pressed down as
    they grow (`squash`), so an arm stays a cylinder while a chest becomes
    a front with rounded shoulders.
  - Then the forms inside it, from the painted shading, read the way a
    painter means it: a texel lighter than its own material is round it
    stands proud, a darker one lies back. "Its own material" is the point:
    lightness is compared only among texels of like hue (`own_mean`), so a
    red cross painted on a pale shield, a glowing eye or a dark sash is a
    colour and not a pit, while the fold in the sash and the hollow under
    a rib still are. What the paint says is taken in measure (`tanh`): a
    broad painted shadow is a shallow hollow with a soft lip, not a hole.
  - A thin dark line between lighter paint is where one form ends and the
    next begins (a plate's edge, a bandage's, a rib's): such lines (`ink`)
    are found by their shape, never by darkness alone, and are cut in a
    little further, so the crease stays crisp.
  - Last, the rim: the outermost ring of a shape turns away as the full
    round would, whatever the pressing-down did to it, and the ring inside
    it part of the way. That ring is what a light behind the figure
    catches, and what keeps its edge from reading as a cut-out's.

Nothing finer than that is drawn. The paint's own texel grain is already
in the colours; laid into the normals as well it turns to noise under a
stepped light. A believable volume matters more than detail.

Every cell of a creature's sheet and every prop is drawn alone, so nothing
bleeds from one frame into the next, and an empty cell stays neutral. The
normals are then matched to a fixed palette of directions (rings round the
straight-out normal), as a hand would lay them with a few inks: the sheets
stay crisp texel by texel, the game's stepped light meets them in clean
shapes, and each is a small indexed PNG. Red and green are x and y (y up
the picture, the OpenGL way the game's other normal maps use); blue is z,
for looking at, and the game rebuilds it from the other two.

A creature's sheet is drawn at full size and reduced to a quarter (each
texel the mean of the paint it stands for): a creature's colours are
already most of what a floor holds in memory, its light needs far less
grain than its paint, and the game reads these sheets blended, so the light
turns smoothly across a form whatever the sheet's own grain. The props'
sheets are small and stay full size.

Deterministic: running it again writes the same bytes. `--check` writes
nothing and fails if a sheet in the tree is not what this would write.

Requires numpy and Pillow.
"""
from __future__ import annotations

import io
import math
import re
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates/zrpg/assets"
CREATURES = ASSETS / "creatures"
PROPS = ASSETS / "props"
ZOMBIE = ASSETS / "zombie.png"
PROP_TABLE = ROOT / "crates/zrpg/src/prop_sheets.rs"

# A creature sheet's cells (tools/make_creatures.py).
CELL = (256, 160)
# The game's mask cuts at half alpha.
MASK = 128


class Style:
    """How one kind of thing is modelled. Lengths are texels of its paint."""

    def __init__(self, **kw):
        # The volume from the silhouette: how much of it, and the height
        # about which it is pressed down (a limb narrower than twice this
        # stays round; a wider shape flattens toward its middle).
        self.volume = 1.0
        self.round = 5.0
        # The forms from the painted shading: texels of height for a texel
        # as much lighter than its own material as the paint ever says
        # (`contrast`, a share of that material's lightness), and how far
        # round a texel its material's mean is taken.
        self.shade = 1.5
        self.contrast = 0.35
        self.reach = 8.0
        # How alike two texels' hues must be to be one material (in a / L
        # and b / L of Oklab, which a shadow does not change).
        self.tone = 0.06
        # How deep a painted line is cut.
        self.line = 0.5
        # The height is smoothed this much before its slopes are read.
        self.soften = 1.0
        # The rim: how much of the full round the outermost ring keeps, how
        # many texels in that fades to none, and how much steeper than the
        # round a thick shape's rim is drawn.
        self.rim = 1.0
        self.rim_width = 3.0
        self.rim_turn = 2.0
        # The whole relief, scaled (1: as modelled).
        self.depth = 1.0
        # The sheet is written at 1 / `reduce` of its paint's size.
        self.reduce = 1
        # Texels of normals laid outside the paint, so a reduced level or
        # a blended edge never reads a neutral texel.
        self.pad = 2
        # The mask the game draws it with: cut at half alpha, or blended.
        self.cut = MASK
        vars(self).update(kw)


CREATURE = Style(reduce=4, pad=3)
# The zombie is a still at half the others' grain: its forms are half as
# many texels across.
STILL = Style(volume=0.7, round=3.0, shade=1.0, reach=5.0, soften=0.7, rim=0.6, rim_width=2.0, rim_turn=1.0, pad=2)
# A prop's card is already fanned (its mesh normals turn out toward its
# sides and its top), so its sheet adds less of the round than a
# creature's flat card needs.
STANDING = Style(volume=0.7, rim=0.6)
HANGING = Style(volume=0.7, rim=0.6)
# Flat on a wall: a relief, not a body.
WALL = Style(volume=0.5, round=3.0, rim=0.5)
# Lying on the floor, seen from above: low things.
FLOOR = Style(volume=0.5, round=2.5, rim=0.4, cut=64)
# Things with no body to speak of keep only a breath of relief or none: a
# web, a film of water, chalk, a veil, a drift of dust or sand.
FLAT = {"cobweb", "pool", "pool_small", "chalk_circle", "chalk_ring", "footprints",
        "light_threads", "star_specks"}
LOW = {"sand_drift", "sand_drift_edge", "dust_petals", "ash_embers", "fallen_leaves",
       "leaf_drift", "crust_seam", "crust_seam_small", "cracked_slab", "veil"}
LOW_DEPTH = 0.45


# --- small image tools (numpy only; the last two axes are y and x) ---------


def oklab(rgb: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Oklab (lightness 0 to 1, then a and b) of sRGB bytes."""
    c = rgb.astype(np.float64) / 255.0
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    r, g, b = lin[..., 0], lin[..., 1], lin[..., 2]
    l = np.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    m = np.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    s = np.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    return (
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    )


def shifted(a: np.ndarray, dy: int, dx: int, fill=0.0) -> np.ndarray:
    """`a` moved so that out[y, x] = a[y + dy, x + dx]; `fill` beyond it."""
    out = np.full_like(a, fill)
    h, w = a.shape[-2:]
    if abs(dy) >= h or abs(dx) >= w:
        return out
    ys = slice(max(dy, 0), h + min(dy, 0))
    xs = slice(max(dx, 0), w + min(dx, 0))
    yd = slice(max(-dy, 0), h + min(-dy, 0))
    xd = slice(max(-dx, 0), w + min(-dx, 0))
    out[..., yd, xd] = a[..., ys, xs]
    return out


def blur(a: np.ndarray, sigma: float) -> np.ndarray:
    """A Gaussian blur, nothing beyond the picture's edge."""
    r = max(1, int(math.ceil(sigma * 3.0)))
    k = np.exp(-0.5 * (np.arange(-r, r + 1) / sigma) ** 2)
    k /= k.sum()
    for axis in (0, 1):
        acc = np.zeros_like(a)
        for i, w in enumerate(k):
            d = i - r
            acc += w * (shifted(a, d, 0) if axis == 0 else shifted(a, 0, d))
        a = acc
    return a


def blur_within(a: np.ndarray, inside: np.ndarray, sigma: float) -> np.ndarray:
    """`a` blurred over `inside` only: what is outside neither gives nor takes."""
    w = blur(inside, sigma)
    return np.where(inside > 0, blur(a * inside, sigma) / np.maximum(w, 1e-6), 0.0)


def widest(a: np.ndarray, r: int, lowest: bool = False) -> np.ndarray:
    """The greatest (or the least) of each texel's square of (2r + 1)."""
    fill = np.inf if lowest else -np.inf
    pick = np.minimum if lowest else np.maximum
    for axis in (0, 1):
        acc = a.copy()
        for d in range(1, r + 1):
            for s in (-d, d):
                acc = pick(acc, shifted(a, s, 0, fill) if axis == 0 else shifted(a, 0, s, fill))
        a = acc
    return a


def relax(p: np.ndarray, keep: np.ndarray, rise: float, turns: int) -> np.ndarray:
    """`turns` steps toward the height where each texel stands `rise` above
    the mean of its four neighbours, scaled by `keep` (0 outside: the edge
    is at zero, and so is everything past the picture's side)."""
    for _ in range(turns):
        s = np.zeros_like(p)
        s[..., 1:, :] += p[..., :-1, :]
        s[..., :-1, :] += p[..., 1:, :]
        s[..., :, 1:] += p[..., :, :-1]
        s[..., :, :-1] += p[..., :, 1:]
        p = keep * (0.25 * s + rise)
    return p


def blown_up(keep: np.ndarray, turns=(400, 80, 40)) -> np.ndarray:
    """The height (texels) of the shapes of `keep` (1 inside, 0 outside,
    between for a line that holds the surface down) blown up from their
    edges: half a circle across a strip of any width. Worked out coarse to
    fine (a quarter, a half, full size), so wide shapes settle as well as
    thin ones in a fixed number of steps."""
    h, w = keep.shape[-2:]
    ph, pw = -h % 4, -w % 4
    lead = [(0, 0)] * (keep.ndim - 2)
    keep = np.pad(keep, lead + [(0, ph), (0, pw)])
    hh, ww = keep.shape[-2:]
    rise = 0.25
    p = None
    for step, n in zip((4, 2, 1), turns):
        k = keep.reshape(keep.shape[:-2] + (hh // step, step, ww // step, step)).mean(axis=(-3, -1))
        if p is None:
            p = np.zeros_like(k)
        else:
            p = np.repeat(np.repeat(p, 2, axis=-2), 2, axis=-1)
        p = relax(p, k, rise * step * step, n)
    return np.sqrt(np.maximum(p, 0.0) / (2.0 * rise))[..., :h, :w]


def squash(height: np.ndarray, about: float) -> np.ndarray:
    """Heights pressed down as they grow: as they are while small against
    `about`, rising ever more slowly after."""
    return about * np.log1p(height / about)


def ink(light: np.ndarray, solid: np.ndarray) -> np.ndarray:
    """How surely each texel is a painted line between two forms (0 to 1):
    darker than the paint on both sides of it within two texels, and one of
    a run of such texels. A wide dark is no line, and a dark speck is
    grain. The outline against the clear surround is no line either: there
    the silhouette is the edge already."""
    dark = np.where(solid, light, 0.0)
    closed = widest(widest(dark, 2), 2, lowest=True)
    cut = np.clip(((closed - dark) - 0.05) / 0.12, 0.0, 1.0) * solid
    # One of a run: along the line or either diagonal, three in a row.
    runs = [(0, 1), (1, 0), (1, 1), (1, -1)]
    along = np.zeros_like(cut)
    for dy, dx in runs:
        along = np.maximum(along, (shifted(cut, -dy, -dx) + cut + shifted(cut, dy, dx)) / 3.0)
    run = np.clip((along - 0.34) / 0.33, 0.0, 1.0)
    return cut * run


def own_mean(light, hue_a, hue_b, inside, reach: float, tone: float) -> np.ndarray:
    """The mean lightness, round each texel, of the paint of its own
    material: its neighbours out to about `reach` weigh by nearness and by
    how like its hue theirs is. (Every third texel is asked, which is
    plenty for a mean.)"""
    step = 3
    r = int(math.ceil(2.0 * reach / step))
    total = np.zeros_like(light)
    weight = np.zeros_like(light)
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            near = math.exp(-0.5 * ((dy * step) ** 2 + (dx * step) ** 2) / reach**2)
            if near < 0.02:
                continue
            da = shifted(hue_a, dy * step, dx * step) - hue_a
            db = shifted(hue_b, dy * step, dx * step) - hue_b
            w = near * np.exp(-0.5 * (da * da + db * db) / tone**2) * shifted(inside, dy * step, dx * step)
            total += w * shifted(light, dy * step, dx * step)
            weight += w
    return total / np.maximum(weight, 1e-9)


def relief(rgba: np.ndarray, style: Style) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """The height (texels) of the painting `rgba` (h, w, 4), the height of
    its plain round (for the rim), and where it is solid."""
    solid = rgba[..., 3] >= style.cut
    inside = solid.astype(np.float64)
    light, a, b = oklab(rgba[..., :3])
    lit = np.maximum(light, 0.05)
    lines = ink(light * inside, solid)
    full = blown_up(inside)
    body = squash(full, style.round)
    own = own_mean(light, a / lit, b / lit, inside, style.reach, style.tone)
    proud = (light - own) / np.maximum(own, 0.1)
    shade = np.tanh(proud / style.contrast)
    height = style.volume * body + style.shade * shade - style.line * lines
    if style.soften > 0.0:
        height = blur_within(height * inside, inside, style.soften)
    return style.depth * height * inside, style.depth * style.volume * full, solid


def normals_of(height: np.ndarray) -> np.ndarray:
    """Unit normals (x right, y up the picture, z out) of a height field
    whose surround is at zero."""
    dx = 0.5 * (shifted(height, 0, 1) - shifted(height, 0, -1))
    dy = 0.5 * (shifted(height, 1, 0) - shifted(height, -1, 0))
    n = np.stack([-dx, dy, np.ones_like(dx)], axis=-1)
    return n / np.linalg.norm(n, axis=-1, keepdims=True)


def reduced(n: np.ndarray, solid: np.ndarray, k: int) -> tuple[np.ndarray, np.ndarray]:
    """Normals at 1 / `k` of their size: each the mean of the solid texels
    it stands for."""
    if k == 1:
        return n, solid
    h, w = solid.shape[-2:]
    lead = solid.shape[:-2]
    s = solid.reshape(lead + (h // k, k, w // k, k)).astype(np.float64)
    v = n.reshape(lead + (h // k, k, w // k, k, 3)) * s[..., None]
    v = v.sum(axis=(-4, -2))
    cover = s.sum(axis=(-3, -1))
    length = np.linalg.norm(v, axis=-1, keepdims=True)
    flat = np.array([0.0, 0.0, 1.0])
    out = np.where(length > 1e-9, v / np.maximum(length, 1e-9), flat)
    return out, cover > 0


def padded(n: np.ndarray, solid: np.ndarray, texels: int) -> tuple[np.ndarray, np.ndarray]:
    """Normals carried `texels` out past the paint: each clear texel beside
    drawn ones takes their mean."""
    drawn = solid.copy()
    n = np.where(drawn[..., None], n, 0.0)
    for _ in range(texels):
        total = np.zeros_like(n)
        count = np.zeros(drawn.shape)
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                if dy or dx:
                    d = shifted(drawn.astype(np.float64), dy, dx)
                    count += d
                    for c in range(3):
                        total[..., c] += shifted(n[..., c], dy, dx)
        new = (~drawn) & (count > 0)
        length = np.linalg.norm(total, axis=-1, keepdims=True)
        mean = total / np.maximum(length, 1e-9)
        n = np.where(new[..., None], mean, n)
        drawn = drawn | new
    return n, drawn


def palette() -> np.ndarray:
    """The inks: the straight-out normal, then rings of directions leaning
    8, 16, ... 80 degrees from it, each ring's directions about as far
    apart as the rings are, alternate rings turned half a step."""
    dirs = [(0.0, 0.0, 1.0)]
    for ring in range(1, 11):
        lean = math.radians(8.0 * ring)
        count = max(6, int(round(2.0 * math.pi * math.sin(lean) / 0.16)))
        for i in range(count):
            turn = 2.0 * math.pi * (i + 0.5 * (ring % 2)) / count
            dirs.append((math.sin(lean) * math.cos(turn), math.sin(lean) * math.sin(turn), math.cos(lean)))
    out = np.array(dirs)
    assert len(out) <= 256, len(out)
    return out


PALETTE = palette()


def inked(n: np.ndarray, drawn: np.ndarray) -> np.ndarray:
    """Each drawn normal's nearest ink (its index in the palette); 0, the
    straight-out normal, where nothing is drawn."""
    out = np.zeros(drawn.shape, dtype=np.uint8)
    picked = n[drawn]
    best = np.empty(len(picked), dtype=np.uint8)
    for at in range(0, len(picked), 1 << 14):
        some = picked[at:at + (1 << 14)]
        # Term by term, in one order (a library's matrix product may sum
        # in another from run to run, and a tie would then fall either way).
        dots = (
            some[:, 0:1] * PALETTE[None, :, 0]
            + some[:, 1:2] * PALETTE[None, :, 1]
            + some[:, 2:3] * PALETTE[None, :, 2]
        )
        best[at:at + (1 << 14)] = np.argmax(dots, axis=1)
    out[drawn] = best
    return out


def palette_bytes() -> list[int]:
    rgb = np.round((PALETTE * 0.5 + 0.5) * 255.0).astype(np.uint8)
    flat = rgb.reshape(-1).tolist()
    # Unused entries read as the straight-out normal too.
    return flat + [128, 128, 255] * (256 - len(PALETTE))


def png_bytes(index: np.ndarray) -> bytes:
    image = Image.fromarray(index, mode="P")
    image.putpalette(palette_bytes())
    out = io.BytesIO()
    image.save(out, format="PNG", optimize=True)
    return out.getvalue()


# --- the sheets ------------------------------------------------------------


def rings(solid: np.ndarray, count: int) -> np.ndarray:
    """Which ring of its shape each solid texel is in: 1 touches the clear
    surround (or the picture's side), 2 touches ring 1, ... and `count` + 1
    for everything further in. 0 where nothing is drawn."""
    ring = np.where(solid, count + 1, 0)
    reached = ~solid
    for i in range(1, count + 1):
        beside = np.zeros_like(solid)
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                if dy or dx:
                    beside |= shifted(reached, dy, dx, True)
        new = solid & ~reached & beside
        ring[new] = i
        reached = reached | new
    return ring


def window(solid: np.ndarray, margin: int, grid: int) -> tuple[int, int, int, int] | None:
    """The box (y0, y1, x0, x1) of the paint with `margin` clear texels
    round it, on multiples of `grid` and inside the picture; None for an
    empty picture."""
    ys, xs = np.nonzero(solid)
    if len(ys) == 0:
        return None
    h, w = solid.shape
    y0 = max((ys.min() - margin) // grid * grid, 0)
    x0 = max((xs.min() - margin) // grid * grid, 0)
    y1 = min(-(-(ys.max() + 1 + margin) // grid) * grid, h)
    x1 = min(-(-(xs.max() + 1 + margin) // grid) * grid, w)
    return y0, y1, x0, x1


def drawn_normals(rgba: np.ndarray, style: Style) -> np.ndarray:
    """The inked normals (palette indices) of the painting `rgba` (h, w, 4,
    both multiples of `style.reduce`), at 1 / `style.reduce` of its size."""
    k = style.reduce
    h, w = rgba.shape[:2]
    index = np.zeros((h // k, w // k), dtype=np.uint8)
    box = window(rgba[..., 3] >= style.cut, (style.pad + 1) * k, 4 * k)
    if box is None:
        return index
    y0, y1, x0, x1 = box
    height, full, solid = relief(rgba[y0:y1, x0:x1], style)
    n, drawn = reduced(normals_of(height), solid, k)
    if style.rim > 0.0:
        # The outer rings take the plain round's lean, and a thick shape's
        # more than that (`rim_turn` times as steep): its edge is all the
        # paint has to say that it goes on round the back. A finger or a
        # blade is left as round as it is, or it would be all edge.
        thick = np.clip((widest(full, 4) - 3.0) / 5.0, 0.0, 1.0)
        round_n = normals_of(full)
        round_n[..., 2] /= 1.0 + (style.rim_turn - 1.0) * thick
        round_n /= np.linalg.norm(round_n, axis=-1, keepdims=True)
        round_n, _ = reduced(round_n, solid, k)
        count = int(math.ceil(style.rim_width / k)) + 1
        depth = (rings(drawn, count) - 0.5) * k
        share = style.rim * np.clip(1.0 - (depth - 1.0) / style.rim_width, 0.0, 1.0) * drawn
        n = n * (1.0 - share[..., None]) + round_n * share[..., None]
        n = n / np.maximum(np.linalg.norm(n, axis=-1, keepdims=True), 1e-9)
    n, drawn = padded(n, drawn, style.pad)
    index[y0 // k:y1 // k, x0 // k:x1 // k] = inked(n, drawn)
    return index


def creature_sheet(path: Path) -> np.ndarray:
    rgba = np.asarray(Image.open(path).convert("RGBA"))
    h, w = rgba.shape[:2]
    cw, ch = CELL
    assert w % cw == 0 and h % ch == 0, path
    k = CREATURE.reduce
    index = np.zeros((h // k, w // k), dtype=np.uint8)
    for y in range(0, h, ch):
        for x in range(0, w, cw):
            index[y // k:(y + ch) // k, x // k:(x + cw) // k] = drawn_normals(rgba[y:y + ch, x:x + cw], CREATURE)
    return index


def still(path: Path) -> np.ndarray:
    rgba = np.asarray(Image.open(path).convert("RGBA"))
    return drawn_normals(rgba, STILL)


def prop_table() -> dict[str, list[tuple[str, str, tuple[int, int, int, int]]]]:
    """Every place's props from the game's table: name, kind, (x, y, w, h)."""
    text = PROP_TABLE.read_text()
    places: dict[str, list] = {}
    for block in re.split(r"PropSheet \{", text)[1:]:
        place = re.search(r'place: "(\w+)"', block)
        if not place:
            continue
        props = re.findall(
            r'name: "(\w+)",\s*kind: Kind::(\w+),\s*rect: \[(\d+), (\d+), (\d+), (\d+)\]', block
        )
        places[place.group(1)] = [(n, k, (int(x), int(y), int(w), int(h))) for n, k, x, y, w, h in props]
    return places


def prop_style(name: str, kind: str) -> Style | None:
    base = {"Standing": STANDING, "Hanging": HANGING, "Wall": WALL, "Floor": FLOOR}[kind]
    if name in FLAT:
        return None
    if name in LOW:
        return Style(**{**vars(base), "depth": LOW_DEPTH})
    return base


def prop_sheet(path: Path, props: list) -> np.ndarray:
    rgba = np.asarray(Image.open(path).convert("RGBA"))
    index = np.zeros(rgba.shape[:2], dtype=np.uint8)
    for name, kind, (x, y, w, h) in props:
        style = prop_style(name, kind)
        if style is None:
            continue
        # With its clear surround, so its normals can be carried out past
        # its paint (props stand eight clear texels apart).
        m = style.pad
        box = rgba[y - m:y + h + m, x - m:x + w + m]
        index[y - m:y + h + m, x - m:x + w + m] = drawn_normals(box, style)
    return index


def sheets() -> list[tuple[Path, object]]:
    """Every sheet to write: its path, and what draws it."""
    out: list[tuple[Path, object]] = []
    for path in sorted(CREATURES.glob("*.png")):
        if not path.stem.endswith("_n"):
            out.append((path.with_name(path.stem + "_n.png"), lambda p=path: creature_sheet(p)))
    out.append((ZOMBIE.with_name("zombie_n.png"), lambda: still(ZOMBIE)))
    table = prop_table()
    for path in sorted(PROPS.glob("*.png")):
        if not path.stem.endswith("_n"):
            props = table[path.stem]
            out.append((path.with_name(path.stem + "_n.png"), lambda p=path, t=props: prop_sheet(p, t)))
    return out


def main() -> None:
    args = sys.argv[1:]
    check = "--check" in args
    only = set()
    if "--only" in args:
        only = set(args[args.index("--only") + 1:]) - {"--check"}
    stale = []
    for path, draw in sheets():
        if only and path.stem.removesuffix("_n") not in only:
            continue
        data = png_bytes(draw())
        rel = path.relative_to(ROOT)
        if check:
            if not path.exists() or path.read_bytes() != data:
                stale.append(str(rel))
        else:
            path.write_bytes(data)
            print(f"{rel}: {len(data)} bytes")
    if stale:
        sys.exit("stale: " + ", ".join(stale))


if __name__ == "__main__":
    main()
