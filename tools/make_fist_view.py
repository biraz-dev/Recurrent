#!/usr/bin/env python3
"""Make the rune gauntlets' first-person overlays from the owner's video.

    python3 tools/make_fist_view.py [--previews DIR] [--stage PNG ...]

The owner generated a short video of two iron gauntlets with glowing runes
punching in a torch-lit corridor. Its chosen frames, each hand cut out of
the dungeon behind it, are kept in art/generated/fists-video/ (how they were
chosen and cut is in provenance.json there):

    hands/L001.png ...   one hand of one video frame, 1280 x 720 RGBA: the
                         frame's own pixels where that hand is, clear (and
                         black) elsewhere; L is the left hand, R the right,
                         the number the video frame (24 a second, from 1)
    fx/arcs.json         the lightning of chosen frames as drawn bolts:
                         angular polylines in each frame's own pixels
    fx/spark200.png ...  one frame's spark burst as light (RGB on black),
                         the sparks, streaks and ring only, no glow

tools/fist_view.json says which make which cell, and plays them as attacks.
This writes, into crates/zrpg/assets/weapons/:

    fists_left.png, fists_right.png
        each hand's poses, solid (alpha 0 or 255): 0 at rest, 1-6 that
        hand's own jab, 7-12 the double punch (fist_view.json names them)
    fists_left_glow.png, fists_right_glow.png
        the rune on each hand cell, as light: cell i glows on hand cell i
    fists_left_fx.png, fists_right_fx.png
        the lightning round each forearm, as light: the double punch's
        (cyan, with a cool glow on the iron and a flash where the fists
        meet) and the charged guard's loop (violet, the psionic colour)
    fists_sparks.png
        the spark burst for a blow that lands, as light, in small cells

How they are drawn (the engine's part: crates/zrpg/src/fist_view.rs and
weapon_view.rs). Every hand, glow and lightning cell is 576 x 240: the video
frame at a third of its size (426.7 x 240) centred in it, and each forearm
carried on to the cell's edges along its own line. Each is drawn centred on
the canvas, at its bottom (centred up and down on a canvas shorter than 240,
as every frame is): on the 320 canvas the cells start at x = -128 and the
forearms leave by the sides as in the video's middle; on 16:9 the whole
video frame shows; on the widest canvas (576) the whole cell. So on every
canvas the fists land where the video lands them, on the centre, where a
creature stands. Nothing is anchored at a corner and nothing moves in.

At rest each hand is drawn lower and further out than painted, by its own
offset (rest: left and right in fist_view.json): only the fists and the
rune plates show, low at the sides, clear of the HUD's columns. A swing
lifts the hands that swing into place (the engine's 40 ms lift) and settles
them back after (its 150 ms settle); the other hand stays at rest. The glow
and lightning layers follow their hand's offset.

The solid sheets are lit by the place like every weapon. The glow, the
lightning and the sparks are light: alpha the brightest channel of the
light, colour the light over alpha, so colour x alpha is exactly the light
to add. They must be drawn adding colour x alpha (a UiMaterial with additive
blending, not an ImageNode, which only alpha-blends), never through the
place's tint, and loaded without the engine's PAD. The sparks' cells are
drawn with their centre on the attack's contact point (printed below, cell
pixels of the hand cells).

Per hand frame: downscale the cut by area (each pixel the premultiplied
mean of 3 x 3 video pixels), cut the alpha at one half, tidy (keep the
hand's pieces, drop nubs, fill pinholes) and smooth the silhouette (closed,
then opened, by a disk: no notches or nubs, a steady outline). Then drawn,
not filmed, as the kit's weapons are: the video gives the shapes and where
the parts lie, the shading comes from their form under the kit's key light
(from the upper left), not from the video's grain:
  - materials, from Oklab: skin (warm and saturated); skin near the fist is
    the fingers, kept as the kit's hand, and skin further off the bare
    forearm, repainted as the kit's charcoal sleeve, so the arms are the
    same with every weapon; the rune (cyan in the cut) apart;
  - the gauntlet in parts along the forearm, measured from the fist toward
    the elbow (the rune's own axis where it shows, else the arm's): the
    knuckle guard, the rune plate (the length of the rune and a margin),
    a narrow cuff, then the leather wraps;
  - the knuckle guard shaded by its own shape (each edge lit as it faces
    the light, a few pixels in) with a little of the video's lightness, in
    three tones, its studs (the video's brightest facets on it) in the
    lightest with their shadow under them; the plate lit along its upper
    side and darker below its middle; the cuff in two; the wraps as bands
    across the arm, slanting, each a light upper edge, the strap and a
    dark gap, the arm's lower side a tone darker: warm, dark leather;
  - no tone patch under a few pixels (each takes the tone round it);
  - a dark seam where one part meets the next, and one specular edge on
    each iron part, its upper-left boundary, in the palette's brightest
    steel;
  - raised as the frame asks (the double punch's clash, onto a creature's
    middle), each forearm carried on to the cell's edges;
  - a 1 px outline of the kit's darkest colour round the silhouette;
  - the rune: its cyan in the cut drawn as the iron round it, and one
    glyph (fist_view.json: rune) drawn as light in its place, the same in
    every frame, moved, turned and stretched onto where the video drew the
    rune (the moments of its cyan pixels), with a white-cyan core and a
    1 px cyan halo, the iron under both dark so it glows.

Lightning, per cell: the bolts of one video frame (fx/arcs.json), moved by
the carry that lands that frame's hand on the hand cell it is drawn with,
drawn 1 px wide (white core) with a 1 px coloured halo; only bolts that
start on the hand (within touch px), cut where they stray past reach px;
and a cool glow on the iron round them (the bolts blurred, a quarter as
bright, in two steps, on the hand only).

Sparks, per cell: the light around the burst's centre, scaled to 40% of the
hands' size, quantised into a fire ramp (the ring into a pale one), its
core filled with the hottest colour and a small stepped glow under it.

Attacks: each a list of steps naming the cell every layer shows and how long
it holds, one the contact; swings names the hands that leave their rest.
Overlays play over an attack from its contact. It checks:
  - the game's timing (tools/weapon_view.json): contact by about 110 ms, the
    attack over by 450 ms, and every overlay that starts at contact too;
  - each jab's fist-tip steps, the largest going into the hit, and its last
    frame near enough the rest pose that ending on it is no jump;
  - on every canvas (Canvas::for_window of the windows weapon_view.rs tests,
    and the widest) each blow's fists cross the canvas's middle columns, as
    every_blow_lands_at_the_centre_on_any_canvas does for the other weapons,
    and the double punch's fists touch;
  - at rest, with the sway and the walking bob at their widest, neither
    hand reaches the HUD's left column (weapon, belt, level, gold, Health
    and Chi) nor its right one (the spells and the bow), on every canvas;
    the rest pose covers little of the canvas and keeps the runes in view;
  - every sheet: solid alpha only where solid, no stray colour, few colours.
It prints each attack's layers as (cell, seconds) tables like
weapon_view.rs's, the rest offsets and the sparks' points.

With --icon: only the HUD's 16 x 16 icon (crates/zrpg/assets/equipment/
gear/gauntlets.png), cut from the sheets already made: the right hand
reaching, its rune lit, shrunk by area into 14 px, the lightness lifted a
little so it reads small, and outlined in the kit's darkest colour.

With --previews DIR: contact sheets of every sheet at 2x; for each attack
and overlay an animated GIF at 3x in 20 ms steps, the hands at rest before
and after and lifted and settled as the engine does, on the kit's grey and
over each --stage capture (a 320 x 240 canvas, or a whole multiple of it,
with the interface hidden; there the solid layers take a torch-lit tint, as
in the game, and the light does not); the contact steps on canvases of
every shape; the rest pose on them with the HUD's columns marked. Light is
added in linear light, as the GPU blends an sRGB canvas. GIF frames are cut
to 256 colours each, in the preview only.

Standard library, Pillow and NumPy.
"""
from __future__ import annotations

import argparse
import json
import math
import sys
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_weapon_view as mw  # the kit's palette finder, fonts, preview grey

ROOT = mw.ROOT
MANIFEST = ROOT / "tools/fist_view.json"
WEAPON_MANIFEST = ROOT / "tools/weapon_view.json"
SIDES = ("left", "right")
# The windows weapon_view.rs's tests look at (CANVASES), and the widest.
WINDOWS = ((960, 720), (1920, 1080), (2560, 1440), (1366, 768), (1440, 1080), (2400, 1080), (3440, 1440))
WIDEST = (576, 240)
# The HUD (hud.rs): EDGE, WELL_SIZE, KEY_WIDTH; the left column's rows from
# the bottom up, each (name, wide, tall), with 3 px between them: the Health
# and Chi gauges side by side, the gold plate (a long count), the level plate,
# one item on the belt, the weapon's well with its key; the right column, the
# six spells and the bow with their keys. Each row fades while a hand covers
# it (make_way), so a hand at rest must cover none.
HUD_EDGE, HUD_WELL, HUD_KEY = 4, 18, 4
HUD_BODY = (("gauges", 2 * (4 + 2) + 2, 40 + 2), ("gold", 28, 10), ("level", 25, 13), ("belt", HUD_WELL, HUD_WELL),
            ("weapon", HUD_WELL + 1 + HUD_KEY + 1, HUD_WELL))
HUD_COLUMN_WIDTH = HUD_EDGE + HUD_WELL + 1 + HUD_KEY + 1
HUD_ABILITIES_TALL = 6 * HUD_WELL + 5 + 3 + HUD_WELL
# The engine's sway and walking bob at their widest (weapon_view.rs: SWAY_PX,
# BOB_PX): across either way, down only.
SWAY_X = 1.6 + 2.5
SWAY_Y = 1.4 + 4.0
LIFT_MS, SETTLE_MS = 40, 150
# The fewest rows the resting hands keep to the bottom edge on (fist_view.rs,
# REST_ROWS): on a shorter canvas they rest as on one this tall.
REST_ROWS = 192


# --- Canvases ----------------------------------------------------------------------


def canvas_for_window(w: int, h: int) -> tuple[int, int]:
    """screen.rs, Canvas::for_window: the canvas a window gets."""
    if w * 3 < h * 4:
        return (320, 240)
    rows = lambda s: -(-h // s) + (-(-h // s)) % 2
    cols = lambda s: -(-w // s) + (-(-w // s)) % 2
    cands = [s for s in {max(h // 240, 1), max(-(-h // 240), 1)} if cols(s) >= 320]
    if not cands:
        return (320, 240)
    s = min(cands, key=lambda s: (abs(rows(s) - 240), s))
    height = rows(s)
    return (min(cols(s), height * 12 // 5 // 2 * 2), height)


def canvases() -> list:
    out = []
    for w, h in WINDOWS:
        c = canvas_for_window(w, h)
        if c not in out:
            out.append(c)
    if WIDEST not in out:
        out.append(WIDEST)
    return out


def body_bottom(w: int, h: int) -> int:
    """hud.rs, body_bottom: where the left column ends, from the canvas's bottom."""
    margin = max(w - 320, 0) / 2
    return HUD_EDGE if margin >= HUD_EDGE + HUD_WELL + 2 else h - h * 5 // 6 + 2


def hud_rows(w: int, h: int) -> list:
    """The HUD's rows that make way for the hands: (name, x0, y0, x1, y1)."""
    out = []
    y1 = h - body_bottom(w, h)
    for name, wide, tall in HUD_BODY:
        out.append((name, HUD_EDGE, y1 - tall, HUD_EDGE + wide, y1))
        y1 -= tall + 3
    out.append(("abilities", w - HUD_COLUMN_WIDTH, HUD_EDGE, w - HUD_EDGE, HUD_EDGE + HUD_ABILITIES_TALL))
    return out


def cell_origin(cell: tuple, canvas: tuple) -> tuple[int, int]:
    """Where a cell's top-left corner goes: centred across, at the bottom (or
    centred up and down on a canvas shorter than the cell)."""
    w, h = canvas
    x = (w - cell[0]) // 2
    y = (h - cell[1]) // 2 if h < cell[1] else h - cell[1]
    return x, y


# --- Colour --------------------------------------------------------------------------


def to_linear(c):
    c = np.asarray(c, np.float64) / 255
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def to_srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055) * 255


M1 = np.array([[0.4122214708, 0.5363325363, 0.0514459929], [0.2119034982, 0.6806995451, 0.1073969566],
               [0.0883024619, 0.2817188376, 0.6299787005]])
M2 = np.array([[0.2104542553, 0.7936177850, -0.0040720468], [1.9779984951, -2.4285922050, 0.4505937099],
               [0.0259040371, 0.7827717662, -0.8086757660]])


def oklab(rgb):
    """sRGB 0-255 (..., 3) to Oklab (..., 3)."""
    return np.cbrt(to_linear(rgb) @ M1.T) @ M2.T


def from_oklab(lab) -> tuple:
    lms = np.asarray(lab, np.float64) @ np.linalg.inv(M2).T
    lin = (lms ** 3) @ np.linalg.inv(M1).T
    return tuple(int(v) for v in np.round(to_srgb(lin)))


def lch(lab):
    return lab[..., 0], np.hypot(lab[..., 1], lab[..., 2]), np.degrees(np.arctan2(lab[..., 2], lab[..., 1])) % 360


# --- Pixels ----------------------------------------------------------------------------


N4 = ((0, 1), (0, -1), (1, 0), (-1, 0))
N8 = N4 + ((1, 1), (1, -1), (-1, 1), (-1, -1))


def shifted(a: np.ndarray, dx: int, dy: int, fill=0) -> np.ndarray:
    """a moved by (dx, dy), what comes in filled with `fill`."""
    out = np.full_like(a, fill)
    h, w = a.shape[:2]
    out[max(dy, 0):h + min(dy, 0), max(dx, 0):w + min(dx, 0)] = a[max(-dy, 0):h - max(dy, 0), max(-dx, 0):w - max(dx, 0)]
    return out


def grow(m: np.ndarray, steps=N8) -> np.ndarray:
    out = m.copy()
    for dx, dy in steps:
        out |= shifted(m, dx, dy, False)
    return out


def labels(m: np.ndarray, diagonal: bool) -> tuple[np.ndarray, int]:
    """Connected pieces of a mask (breadth first)."""
    h, w = m.shape
    lab = np.zeros((h, w), np.int32)
    steps = N8 if diagonal else N4
    n = 0
    for y0, x0 in zip(*np.nonzero(m)):
        if lab[y0, x0]:
            continue
        n += 1
        lab[y0, x0] = n
        q = deque([(x0, y0)])
        while q:
            x, y = q.popleft()
            for dx, dy in steps:
                nx, ny = x + dx, y + dy
                if 0 <= nx < w and 0 <= ny < h and m[ny, nx] and not lab[ny, nx]:
                    lab[ny, nx] = n
                    q.append((nx, ny))
    return lab, n


def line(p0, p1) -> list:
    """The pixels of a 1 px line (Bresenham) between two points (rounded)."""
    x0, y0 = (int(math.floor(v)) for v in p0)
    x1, y1 = (int(math.floor(v)) for v in p1)
    dx, dy = abs(x1 - x0), -abs(y1 - y0)
    sx, sy = (1 if x0 < x1 else -1), (1 if y0 < y1 else -1)
    err = dx + dy
    out = []
    while True:
        out.append((x0, y0))
        if x0 == x1 and y0 == y1:
            return out
        e2 = 2 * err
        if e2 >= dy:
            err += dy
            x0 += sx
        if e2 <= dx:
            err += dx
            y0 += sy


def blur(a: np.ndarray, radius: int, passes: int = 3) -> np.ndarray:
    """Repeated box blur (about a Gaussian of sigma radius * 0.8 for 3 passes)."""
    out = a.astype(np.float64)
    k = 2 * radius + 1
    for _ in range(passes):
        for axis in (0, 1):
            pad = [(0, 0)] * out.ndim
            pad[axis] = (radius, radius)
            c = np.cumsum(np.pad(out, pad, mode="constant"), axis=axis)
            c = np.concatenate([np.zeros_like(np.take(c, [0], axis=axis)), c], axis=axis)
            out = (np.take(c, range(k, c.shape[axis]), axis=axis) - np.take(c, range(0, c.shape[axis] - k), axis=axis)) / k
    return out


# --- The video on a cell ------------------------------------------------------------------


class Layout:
    """How video pixels map onto a cell: the frame a third of its size,
    centred."""

    def __init__(self, cfg: dict):
        self.cell = tuple(cfg["cell"])
        self.video = tuple(cfg["video"]["size"])
        self.k = cfg["video"]["scale"]
        assert self.video[1] == self.cell[1] * self.k, "the video's height is the cell's"
        off = (self.cell[0] * self.k - self.video[0]) // 2
        self.c0 = off // self.k  # the first cell column the video reaches
        self.lpad = off - self.c0 * self.k
        self.ncols = -(-(self.video[0] + self.lpad) // self.k)
        self.rpad = self.ncols * self.k - self.video[0] - self.lpad
        # Cell columns wholly inside the video.
        self.first = self.c0 + (1 if self.lpad else 0)
        self.last = self.c0 + self.ncols - 1 - (1 if self.rpad else 0)
        self.off = off

    def to_cell(self, x: float, y: float, rise: int = 0) -> tuple[float, float]:
        """A video point (pixel centres at whole numbers) in cell pixels."""
        return ((x + 0.5 + self.off) / self.k, (y + 0.5) / self.k - rise)

    def downscale(self, rgba: np.ndarray) -> np.ndarray:
        """A video-sized RGBA image on a cell: premultiplied area means, float,
        colour 0-255, alpha 0-1."""
        h, w = self.video[1], self.video[0]
        assert rgba.shape[:2] == (h, w)
        a = np.zeros((h, self.ncols * self.k, 4), np.float64)
        a[:, self.lpad:self.lpad + w] = rgba
        al = a[..., 3:] / 255
        k = self.k
        s = (a[..., :3] * al).reshape(self.cell[1], k, self.ncols, k, 3).sum(axis=(1, 3))
        n = al.reshape(self.cell[1], k, self.ncols, k, 1).sum(axis=(1, 3))
        out = np.zeros((self.cell[1], self.cell[0], 4))
        out[:, self.c0:self.c0 + self.ncols, :3] = s / np.maximum(n, 1e-9)
        out[:, self.c0:self.c0 + self.ncols, 3] = n[..., 0] / (k * k)
        return out

    def area(self, m: np.ndarray) -> np.ndarray:
        """The share of each cell pixel's video pixels where m is set."""
        h, w = self.video[1], self.video[0]
        a = np.zeros((h, self.ncols * self.k))
        a[:, self.lpad:self.lpad + w] = m
        out = np.zeros(self.cell[::-1])
        out[:, self.c0:self.c0 + self.ncols] = a.reshape(self.cell[1], self.k, self.ncols, self.k).mean(axis=(1, 3))
        return out


def is_cyan(rgb: np.ndarray) -> np.ndarray:
    r, g, b = (rgb[..., i].astype(np.int32) for i in range(3))
    return (b > 100) & (b - r > 40) & (g - r > 15)


def tidy(solid: np.ndarray, keep_px: int, hole_px: int) -> tuple[np.ndarray, int, int]:
    """Keep the hand: its largest piece and any of keep_px or more (joined
    through corners); drop pixels hanging off the outline by a corner or
    alone; fill clear pinholes under hole_px not touching the edge."""
    lab, n = labels(solid, True)
    sizes = np.bincount(lab.ravel())[1:] if n else np.array([])
    out = solid.copy()
    dropped = 0
    if n:
        big = 1 + int(np.argmax(sizes))
        for i, s in enumerate(sizes, 1):
            if i != big and s < keep_px:
                out[lab == i] = False
                dropped += int(s)
    near = sum(shifted(out, dx, dy, False).astype(np.int32) for dx, dy in N8)
    nubs = out & (near <= 1)
    out &= ~nubs
    dropped += int(nubs.sum())
    holes = 0
    hl, hn = labels(~out, False)
    h, w = out.shape
    for i in range(1, hn + 1):
        ys, xs = np.nonzero(hl == i)
        if len(ys) < hole_px and xs.min() > 0 and ys.min() > 0 and xs.max() < w - 1 and ys.max() < h - 1:
            out[ys, xs] = True
            holes += 1
    return out, dropped, holes


# --- Hands ----------------------------------------------------------------------------------

# Material codes on a hand cell; and the gauntlet's parts.
CLEAR, IRON, LEATHER, FINGERS, SLEEVE, RUNE = 0, 1, 2, 3, 4, 5
GUARD_PART, PLATE, CUFF, WRAPS = 10, 11, 12, 13
MATERIAL_NAMES = {IRON: "iron", LEATHER: "leather", FINGERS: "fingers", SLEEVE: "sleeve"}


class Style:
    """The tones each material is drawn in, and how pixels pick them."""

    def __init__(self, cfg: dict, kit_hand: list, kit_sleeve: list):
        st = cfg["style"]
        self.gates = st["materials"]
        self.outline = tuple(st["outline"])

        def ramp(spec):
            return [from_oklab((L, spec["a"] + spec.get("a_per_L", 0) * (L - 0.35), spec["b"] + spec.get("b_per_L", 0) * (L - 0.35)))
                    for L in spec["L"]]

        self.tones = {
            IRON: ramp(st["iron"]),
            LEATHER: ramp(st["leather"]),
            FINGERS: [kit_hand[i] for i in st["fingers_from_kit_hand"]],
            SLEEVE: list(kit_sleeve),
        }
        self.highlight = from_oklab(st["highlight"]["lab"])
        self.rune_iron = self.tones[IRON][0]
        self.thresholds: dict = {}

    def fit(self, cells: list) -> None:
        """Lightness thresholds for the skin materials from every cell's
        pixels, so each tone is used by about as many pixels as the
        manifest's shares say."""
        for mat in (FINGERS, SLEEVE):
            Ls = np.concatenate([c["L"][c["mat"] == mat] for c in cells])
            shares = self.gates["shares"][MATERIAL_NAMES[mat]]
            assert len(shares) == len(self.tones[mat]), f"material {mat}: {len(shares)} shares for {len(self.tones[mat])} tones"
            q = np.cumsum(shares)[:-1] / sum(shares)
            self.thresholds[mat] = np.quantile(Ls, q) if len(Ls) else np.zeros(len(q))


def classify(rgb: np.ndarray, solid: np.ndarray, rune: np.ndarray, fist: tuple, gates: dict) -> tuple:
    """Materials and lightness of a downscaled hand cell."""
    lab = oklab(rgb)
    L, C, hue = lch(lab)
    sk, le = gates["skin"], gates["leather"]
    sure = (C >= sk["C"]) & (hue >= sk["hue"][0]) & (hue <= sk["hue"][1]) & (L >= sk["L"]) & solid
    # Skin in shadow: warm enough and not too dark, joined to sure skin.
    weak = (C >= sk["weak_C"]) & (hue >= sk["hue"][0] - 5) & (hue <= sk["hue"][1] + 5) & (L >= sk["weak_L"]) & solid
    lab_, n = labels(weak | sure, True)
    seeded = np.zeros(n + 1, bool)
    seeded[np.unique(lab_[sure])] = True
    seeded[0] = False
    skin = seeded[lab_]
    leather = (C >= le["C"]) & (hue >= le["hue"][0]) & (hue <= le["hue"][1]) & (L <= le["L"]) & ~skin
    mat = np.where(solid, IRON, CLEAR)
    mat[solid & leather] = LEATHER
    # Skin by the fist is fingers; elsewhere it is the bare forearm, drawn as sleeve.
    yy, xx = np.mgrid[:solid.shape[0], :solid.shape[1]]
    by_fist = np.hypot(xx - fist[0], yy - fist[1]) <= gates["fingers_within"]
    # By the fist, the fingers in the fist's shadow too.
    fingers = (skin | (by_fist & (C >= sk["finger_C"]) & (L >= sk["finger_L"]) & (hue >= sk["hue"][0] - 10) & (hue <= sk["hue"][1] + 10)))
    mat[solid & fingers & by_fist] = FINGERS
    mat[solid & skin & ~by_fist] = SLEEVE
    mat[solid & rune] = RUNE
    return mat, L


def disk(radius: int) -> list:
    return [(dx, dy) for dy in range(-radius, radius + 1) for dx in range(-radius, radius + 1) if dx * dx + dy * dy <= radius * radius + radius]


def erode(m: np.ndarray, steps) -> np.ndarray:
    out = m.copy()
    for dx, dy in steps:
        out &= shifted(m, dx, dy, False)
    return out


def smooth_silhouette(solid: np.ndarray, radius: int) -> np.ndarray:
    """Closed, then opened, by a disk: notches filled and nubs cut, so the
    outline runs steady. Beyond the cell counts as clear."""
    d = disk(radius)
    closed = erode(grow(solid, d), d)
    return grow(erode(closed, d), d)


def mean_within(v: np.ndarray, sel: np.ndarray, radius: int) -> np.ndarray:
    """v averaged over sel round each pixel (a box blur, twice, within sel)."""
    w = blur(sel.astype(float), radius, 2)
    total = blur(np.where(sel, v, 0.0), radius, 2)
    return np.where(w > 1e-6, total / np.maximum(w, 1e-6), v)


def facing(sel: np.ndarray, light: tuple, depth: int) -> np.ndarray:
    """How each pixel of sel faces the light, from its shape alone: near the
    edge, +1 where the edge faces the light and -1 where it faces away,
    fading to 0 `depth` px in."""
    lx, ly = light
    n = math.hypot(lx, ly)
    lx, ly = lx / n, ly / n
    gx, gy = np.zeros(sel.shape), np.zeros(sel.shape)
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            if dx or dy:
                clear = ~shifted(sel, dx, dy, False)
                gx += clear * dx
                gy += clear * dy
    toward = (gx * lx + gy * ly) / (np.hypot(gx, gy) + 1e-6)
    out = np.zeros(sel.shape)
    cur = sel.copy()
    for d in range(depth):
        inner = erode(cur, N4)
        ring = cur & ~inner
        out += np.where(ring, toward * (1.0 - d / depth), 0)
        cur = inner
    return out


def merge_patches(tone: np.ndarray, sel: np.ndarray, min_px: int, n: int) -> np.ndarray:
    """Tone patches of sel (4-connected, one tone) under min_px take the
    commonest tone round them."""
    out = tone.copy()
    for _ in range(3):
        changed = False
        for k in range(n):
            lab, count = labels(sel & (out == k), False)
            if not count:
                continue
            sizes = np.bincount(lab.ravel())
            for i in np.nonzero(sizes[1:] < min_px)[0] + 1:
                m = lab == i
                ring = grow(m, N4) & ~m & sel
                around = out[ring]
                around = around[around != k]
                if len(around):
                    out[m] = np.bincount(around, minlength=n).argmax()
                    changed = True
        if not changed:
            break
    return out


def arm_axis(solid: np.ndarray, fist: tuple) -> np.ndarray:
    """From the fist toward the elbow: to the middle of the arm's far
    pixels."""
    ys, xs = np.nonzero(solid)
    d = np.hypot(xs - fist[0], ys - fist[1])
    far = d > 60
    if far.sum() < 50:
        far = d > np.quantile(d, 0.7)
    v = np.array([xs[far].mean() - fist[0], ys[far].mean() - fist[1]])
    return v / np.hypot(*v)


def majority(values: np.ndarray, valid: np.ndarray, n: int) -> np.ndarray:
    """The most common of n values over each pixel's 3 x 3 (valid pixels
    only); ties keep the pixel's own."""
    counts = np.zeros((n,) + values.shape, np.int32)
    for dx, dy in N8 + ((0, 0),):
        v = shifted(values, dx, dy, -1)
        ok = shifted(valid, dx, dy, False)
        for k in range(n):
            counts[k] += (v == k) & ok
    best = counts.argmax(axis=0)
    own = np.take_along_axis(counts, np.clip(values, 0, n - 1)[None], axis=0)[0]
    return np.where((own == counts.max(axis=0)) & (values >= 0), values, best)


def clean_materials(mat: np.ndarray) -> np.ndarray:
    """Specks of a material inside another (a lone leather pixel in the
    iron) take their neighbours' material; the rune and the clear stay."""
    solid = (mat != CLEAR) & (mat != RUNE)
    m = np.where(solid, mat, -1)
    m = majority(m, solid, 6)
    return np.where(solid, m, mat)


def extend_arms(img: np.ndarray, mat: np.ndarray, lay: Layout, rise: int) -> tuple[np.ndarray, np.ndarray, list]:
    """Carry each forearm on past the painting's edges to the cell's: from
    every run of solid pixels along the painting's left, right and (when
    raised) bottom edge (at least 12 px of the bottom: narrower is a wrap's
    fringe), along the arm's own line (its pixels at the edge from those
    8-16 px in), copying the edge's pixels outward."""
    h, w = mat.shape
    bottom = h - 1 - rise
    notes = []
    edges = [("left", lay.first, -1), ("right", lay.last, 1)]
    for name, col, out_x in edges:
        solid = mat[:bottom + 1, col] != CLEAR
        runs, y = [], 0
        while y <= bottom:
            if solid[y]:
                y1 = y
                while y1 + 1 <= bottom and solid[y1 + 1]:
                    y1 += 1
                runs.append((y, y1))
                y = y1 + 1
            else:
                y += 1
        for y0, y1 in runs:
            if y1 - y0 + 1 < 3:
                continue
            band = slice(max(y0 - 24, 0), min(y1 + 25, bottom + 1))
            inner = [col - out_x * d for d in range(8, 17)]
            ys_e = np.arange(y0, y1 + 1)
            pts_in = [(c, yy) for c in inner for yy in range(band.start, band.stop) if mat[yy, c] != CLEAR]
            if not pts_in:
                continue
            e = np.array([col, ys_e.mean()])
            i = np.array(pts_in, float).mean(axis=0)
            way = e - i
            way /= max(np.hypot(*way), 1e-9)
            if way[0] * out_x < 0.2:
                way = np.array([out_x * 0.8, 0.6])
            notes.append(f"{name} edge rows {y0}-{y1}, way ({way[0]:+.2f}, {way[1]:+.2f})")
            xs = range(0, col) if out_x < 0 else range(col + 1, w)
            for x in xs:
                t = (x - col) / way[0]
                for y in range(h):
                    qy = y - way[1] * t
                    qi = int(round(qy))
                    if y0 <= qi <= y1 and mat[y, x] == CLEAR:
                        img[y, x] = img[qi, col]
                        mat[y, x] = mat[qi, col]
    if rise:
        solid = mat[bottom] != CLEAR
        xs = np.nonzero(solid)[0]
        runs = []
        if len(xs):
            start = prev = xs[0]
            for x in xs[1:]:
                if x != prev + 1:
                    runs.append((start, prev))
                    start = x
                prev = x
            runs.append((start, prev))
        for x0, x1 in runs:
            if x1 - x0 + 1 < 12:  # a wrap's ragged fringe, not an arm
                continue
            pts_in = [(x, y) for y in range(bottom - 16, bottom - 7) for x in range(max(x0 - 24, 0), min(x1 + 25, w)) if mat[y, x] != CLEAR]
            e = np.array([(x0 + x1) / 2, bottom])
            i = np.array(pts_in, float).mean(axis=0) if pts_in else e - np.array([0, 1])
            way = e - i
            way /= max(np.hypot(*way), 1e-9)
            if way[1] < 0.3:
                way = np.array([way[0], 0.3])
                way /= np.hypot(*way)
            notes.append(f"bottom cols {x0}-{x1}, way ({way[0]:+.2f}, {way[1]:+.2f})")
            for y in range(bottom + 1, h):
                t = (y - bottom) / way[1]
                for x in range(w):
                    qx = int(round(x - way[0] * t))
                    if x0 <= qx <= x1 and mat[y, x] == CLEAR:
                        img[y, x] = img[bottom, qx]
                        mat[y, x] = mat[bottom, qx]
    return img, mat, notes


def outline_of(mat: np.ndarray) -> np.ndarray:
    """Solid pixels beside a clear one (4-neighbours inside the cell)."""
    solid = mat != CLEAR
    edge = np.zeros_like(solid)
    h, w = solid.shape
    for dx, dy in N4:
        nb = shifted(solid, dx, dy, True)  # beyond the cell counts as solid: arms leave there
        edge |= solid & ~nb
    return edge


# --- The rune ------------------------------------------------------------------------------


def rune_place(cut: np.ndarray, fist: tuple, min_px: int):
    """Where the video drew the rune on a cut: the centre of its cyan pixels
    (the biggest cluster), their main axis (pointing to the fist) and the
    spread along and across it, in video pixels; None if too little shows."""
    cy = is_cyan(cut[..., :3]) & (cut[..., 3] > 127)
    if cy.sum() < min_px:
        return None
    # The biggest cluster, strokes joined.
    small = cy[::4, ::4] | cy[1::4, 1::4] | cy[2::4, 2::4] | cy[3::4, 3::4]
    lab, n = labels(grow(grow(small)), True)
    if n == 0:
        return None
    big = 1 + int(np.argmax(np.bincount(lab.ravel())[1:]))
    keep = np.kron(lab == big, np.ones((4, 4), bool))[:cy.shape[0], :cy.shape[1]]
    ys, xs = np.nonzero(cy & keep)
    if len(xs) < min_px:
        return None
    c = np.array([xs.mean(), ys.mean()])
    cov = np.cov(np.stack([xs - c[0], ys - c[1]]))
    vals, vecs = np.linalg.eigh(cov)
    u1 = vecs[:, 1]
    if np.dot(u1, np.array(fist) - c) < 0:
        u1 = -u1
    u2 = np.array([-u1[1], u1[0]])
    if u2[1] < 0:  # across the plate, downward on screen: the left and right glyphs mirror
        u2 = -u2
    return c, u1, u2, math.sqrt(3 * max(vals[1], 1)), math.sqrt(3 * max(vals[0], 1))


def draw_glyph(glyph: dict, place, lay: Layout, rise: int, shape: tuple) -> np.ndarray:
    """The rune's strokes, 1 px, on a cell."""
    c, u1, u2, a1, a2 = place
    gw, gh = glyph["size"]
    core = np.zeros(shape, bool)
    for stroke in glyph["strokes"]:
        pts = []
        for gx, gy in stroke:
            sx, sy = (gx / gw - 0.5) * 2 * a1, (gy / gh - 0.5) * 2 * a2
            v = c + u1 * sx + u2 * sy
            pts.append(lay.to_cell(v[0], v[1], rise))
        for p0, p1 in zip(pts, pts[1:]):
            for x, y in line(p0, p1):
                if 0 <= x < shape[1] and 0 <= y < shape[0]:
                    core[y, x] = True
    return core


def light_rgba(light: np.ndarray) -> np.ndarray:
    """Light (float RGB, 0-255) as RGBA: alpha the brightest channel, colour
    the light over alpha."""
    a = np.round(np.clip(light, 0, 255).max(axis=2))
    rgb = np.where(a[..., None] > 0, np.clip(light, 0, 255) * 255 / np.maximum(a, 1)[..., None], 0)
    return np.dstack([np.clip(np.round(rgb), 0, 255), a]).astype(np.uint8)


def decode(rgba: np.ndarray) -> np.ndarray:
    px = rgba.astype(np.float64)
    return px[..., :3] * px[..., 3:] / 255


def glow_light(core: np.ndarray, allowed: np.ndarray, spec: dict) -> np.ndarray:
    """A 1 px core and a 1 px halo round it (4-neighbours), as light."""
    core = core & allowed
    halo = grow(core, N4) & ~core & allowed
    out = np.zeros(core.shape + (3,))
    out[halo] = np.array(spec["halo"], float)
    out[core] = np.array(spec["core"], float)
    return out


# --- Lightning -------------------------------------------------------------------------------


def bolts(paths: list, carry: tuple, lay: Layout, rise: int, shape: tuple) -> np.ndarray:
    core = np.zeros(shape, bool)
    for path in paths:
        pts = [lay.to_cell(x + carry[0], y + carry[1], rise) for x, y in path]
        for p0, p1 in zip(pts, pts[1:]):
            for x, y in line(p0, p1):
                if 0 <= x < shape[1] and 0 <= y < shape[0]:
                    core[y, x] = True
    return core


def near_hand(core: np.ndarray, hand: np.ndarray, touch: int, reach_px: int, min_px: int = 4) -> np.ndarray:
    """The bolts that start on the hand: pieces that come within `touch` px
    of it, cut where they stray further than `reach_px`, and what is left
    of a piece under min_px dropped; nothing floats free of its hand."""
    near = hand.copy()
    for _ in range(touch):
        near = grow(near, N4)
    lab, n = labels(core, True)
    keep = np.zeros(n + 1, bool)
    keep[np.unique(lab[near & core])] = True
    keep[0] = False
    out = keep[lab]
    reach = hand.copy()
    for _ in range(reach_px):
        reach = grow(reach, N4)
    out &= reach
    lab, n = labels(out, True)
    if n:
        out &= np.bincount(lab.ravel())[lab] >= min_px
    return out


def flash_light(at: tuple, shape: tuple, spec: dict) -> np.ndarray:
    """A small four-pointed flash: a white 3 x 3 core, rays out to `ray` px
    across and up and down, and shorter ones on the diagonals."""
    out = np.zeros(shape + (3,))
    cx, cy = int(round(at[0])), int(round(at[1]))

    def put(x, y, c):
        if 0 <= x < shape[1] and 0 <= y < shape[0]:
            out[y, x] = np.maximum(out[y, x], c)

    core, ray, tip = (np.array(spec[k], float) for k in ("core", "ray", "tip"))
    for dy in (-1, 0, 1):
        for dx in (-1, 0, 1):
            put(cx + dx, cy + dy, core)
    r = spec["ray_px"]
    for d in range(2, r + 1):
        c = ray if d < r else tip
        for sx, sy in N4:
            put(cx + sx * d, cy + sy * d, c)
    for d in range(2, max(r // 2, 2) + 1):
        for sx, sy in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
            put(cx + sx * d, cy + sy * d, tip)
    return out


# --- Sparks ------------------------------------------------------------------------------------


def spark_cell(light: np.ndarray, spec: dict, frame: dict) -> np.ndarray:
    """One frame of the burst at 40% of the hands' size, in a fire ramp."""
    size = spec["cell"][0]
    scale = spec["video_px_per_px"]
    cx, cy = spec["centre"]
    half = size * scale / 2
    pad = int(math.ceil(half))
    light = np.pad(light, ((pad, pad), (pad, pad), (0, 0)))
    box = (cx + pad - half, cy + pad - half, cx + pad + half, cy + pad + half)
    chans = []
    for i in range(3):
        im = Image.fromarray(light[..., i].astype(np.float32), "F")
        chans.append(np.asarray(im.resize((size, size), Image.BOX, box=box)))
    small = np.dstack(chans) * spec["gain"]
    lum = small.max(axis=2)
    warmth = (small[..., 0] - small[..., 2]) / np.maximum(lum, 1)
    out = np.zeros_like(small)
    for name, ramp in (("fire", warmth >= spec["warm_from"]), ("pale", warmth < spec["warm_from"])):
        steps = spec["ramps"][name]
        for floor, colour in steps:  # dim to bright: each overwrites the last
            out[ramp & (lum >= floor)] = colour
    c = size // 2
    yy, xx = np.mgrid[:size, :size]
    r = np.hypot(xx + 0.5 - c, yy + 0.5 - c)
    if frame.get("core"):
        hot = np.array(spec["ramps"]["fire"][-1][1], float)
        out[r <= frame["core"]] = hot
    for radius, colour in frame.get("glow", []):
        under = (r <= radius) & (out.max(axis=2) == 0)
        out[under] = colour
    return out


# --- Attacks ---------------------------------------------------------------------------------


def check_timing(seq: dict, names: dict, rules: dict | None) -> tuple[int, int]:
    where = seq["name"]
    for i, step in enumerate(seq["steps"]):
        for layer, cells in names.items():
            if layer in step:
                assert step[layer] in cells, f"{where}/{i}: no {layer} cell named {step[layer]!r}"
        ms = step["ms"]
        assert ms % 10 == 0 and ms >= 20, f"{where}/{i}: ms must be a multiple of 10, at least 20"
    total = sum(s["ms"] for s in seq["steps"])
    if rules is None:
        return 0, total
    hits = [i for i, s in enumerate(seq["steps"]) if s.get("contact")]
    assert len(hits) == 1, f"{where}: needs exactly one contact step, has {len(hits)}"
    contact = sum(s["ms"] for s in seq["steps"][: hits[0]])
    lo, hi = rules["contact_ms"]
    assert lo <= contact <= hi, f"{where}: contact shows at {contact} ms, not within {lo}-{hi} ms"
    assert total <= rules["max_total_ms"] < rules["cooldown_ms"], f"{where}: {total} ms outlasts {rules['max_total_ms']} ms"
    return contact, total


def tables(seq: dict, names: dict) -> list:
    out = []
    for layer in names:
        if any(layer in s for s in seq["steps"]):
            cells = [(names[layer].index(s[layer]) if layer in s else None, s["ms"] / 1000) for s in seq["steps"]]
            out.append(f"{layer}: [" + ", ".join(f"({c if c is not None else '-'}, {t:.2f})" for c, t in cells) + "]")
    return out


def tip(solid: np.ndarray, way: tuple) -> np.ndarray:
    """The hand's furthest pixels along `way` (the mean of the 20 furthest)."""
    ys, xs = np.nonzero(solid)
    d = xs * way[0] + ys * way[1]
    far = np.argsort(-d)[:20]
    return np.array([xs[far].mean(), ys[far].mean()])


# --- Previews ----------------------------------------------------------------------------------


def stage_of(path: Path, size: tuple) -> np.ndarray:
    im = Image.open(path).convert("RGB")
    k = im.width // size[0]
    assert im.size == (k * size[0], k * size[1]), f"{path}: not a whole multiple of {size}"
    return np.asarray(im.resize(size, Image.NEAREST), dtype=np.float64)


def settled_track(steps: list, swings: set, before_ms: int) -> list:
    """Per 20 ms tick, how settled each hand is (1 at rest, 0 lifted), as the
    engine's settle(): down at 1/40 ms while its layer swings, up at
    1/150 ms after."""
    total = before_ms + sum(s["ms"] for s in steps)
    out, rest = [], {s: 1.0 for s in SIDES}
    attack_end = before_ms + sum(s["ms"] for s in steps)
    for t in range(0, total + 400, 20):
        swinging = before_ms <= t < attack_end
        for s in SIDES:
            if swinging and s in swings:
                rest[s] = max(rest[s] - 20 / LIFT_MS, 0.0)
            else:
                rest[s] = min(rest[s] + 20 / SETTLE_MS, 1.0)
        out.append(dict(rest))
    return out


def ease(t: float) -> float:
    return t * t * (3 - 2 * t)


class Composer:
    def __init__(self, art: dict, cfg: dict, lay: Layout):
        self.art, self.cfg, self.lay = art, cfg, lay
        self.rest = {s: np.array(cfg["rest"][s], float) for s in SIDES}

    def draw(self, bg: np.ndarray, step: dict, settled: dict, tint=None, sparks_at=None) -> np.ndarray:
        """One moment on a canvas as big as bg: each hand at its rest offset
        times how settled it is; its glow and lightning with it; the sparks
        centred on the contact point. Light added in linear light."""
        h, w = bg.shape[:2]
        ox, oy = cell_origin(self.lay.cell, (w, h))
        # On a canvas shorter than the cells the resting hands keep to its
        # bottom edge (the engine's rest_lift).
        lift = np.array([0.0, (max(h, REST_ROWS) - self.lay.cell[1]) - oy if h < self.lay.cell[1] else 0.0])
        lin = to_linear(bg)
        add = np.zeros_like(lin)
        for side in SIDES:
            name = step.get(side, "idle")
            off = np.round((self.rest[side] + lift) * ease(settled[side])).astype(int)
            x, y = ox + off[0], oy + off[1]
            cell = self.art[side][name]
            self._paste(lin, cell, x, y, tint)
            glow = self.art[f"{side}_glow"][name]
            self._add(add, glow, x, y)
            fx = step.get(f"{side}_fx")
            if fx:
                self._add(add, self.art[f"{side}_fx"][fx], x, y)
        if step.get("sparks") and sparks_at is not None:
            sp = self.art["sparks"][step["sparks"]]
            s = sp.shape[0]
            self._add(add, sp, ox + int(round(sparks_at[0])) - s // 2, oy + int(round(sparks_at[1])) - s // 2)
        return to_srgb(lin + add)

    @staticmethod
    def _window(dst, src, x, y):
        h, w = dst.shape[:2]
        sh, sw = src.shape[:2]
        x0, y0, x1, y1 = max(x, 0), max(y, 0), min(x + sw, w), min(y + sh, h)
        if x0 >= x1 or y0 >= y1:
            return None
        return (slice(y0, y1), slice(x0, x1)), (slice(y0 - y, y1 - y), slice(x0 - x, x1 - x))

    def _paste(self, lin, cell, x, y, tint):
        win = self._window(lin, cell, x, y)
        if win is None:
            return
        d, s = win
        px = cell[s]
        solid = px[..., 3:] > 0
        colour = to_linear(px[..., :3])
        if tint is not None:
            colour = colour * tint
        lin[d] = np.where(solid, colour, lin[d])

    def _add(self, add, rgba, x, y):
        win = self._window(add, rgba, x, y)
        if win is None:
            return
        d, s = win
        add[d] += to_linear(decode(rgba[s]))


def gif(frames: list, path: Path, ms: int = 20, scale: int = 3) -> None:
    """Frames to an animated GIF, each cut to its own 256 colours (maximum
    coverage keeps small bright details such as the runes) and enlarged."""
    images = []
    for f in frames:
        im = Image.fromarray(np.clip(np.round(f), 0, 255).astype(np.uint8))
        q = im.quantize(256, method=Image.Quantize.MAXCOVERAGE, dither=Image.Dither.NONE)
        images.append(q.resize((im.width * scale, im.height * scale), Image.NEAREST))
    images[0].save(path, save_all=True, append_images=images[1:], duration=ms, loop=0, optimize=False, disposal=1)


def sheet_png(cells: list, labels_: list, path: Path, bg: tuple, palette: list | None = None, columns: int = 3, scale: int = 2) -> None:
    label_h = 30
    ch0, cw0 = cells[0].shape[:2]
    cw, ch = cw0 * scale, ch0 * scale + label_h
    rows = math.ceil(len(cells) / columns)
    swatch = 30 if palette else 0
    sheet = Image.new("RGB", (cw * columns, ch * rows + swatch + 12), (16, 17, 18))
    draw = ImageDraw.Draw(sheet)
    text = mw.font(17)
    for i, (px, label) in enumerate(zip(cells, labels_)):
        x, y = (i % columns) * cw, (i // columns) * ch
        canvas = np.zeros((ch0, cw0, 3)) + np.array(bg, float)
        if px.dtype == np.uint8 and px.shape[2] == 4 and set(np.unique(px[..., 3])) <= {0, 255}:
            canvas = np.where(px[..., 3:] > 0, px[..., :3], canvas)
        else:
            canvas = to_srgb(to_linear(canvas) + to_linear(decode(px)))
        im = Image.fromarray(np.clip(np.round(canvas), 0, 255).astype(np.uint8))
        sheet.paste(im.resize((cw0 * scale, ch0 * scale), Image.NEAREST), (x, y))
        draw.text((x + 8, y + ch0 * scale + 5), label, fill=(225, 225, 225), font=text)
    for i, c in enumerate(palette or []):
        y = ch * rows + 6
        draw.rectangle((8 + i * (swatch + 4), y, 8 + i * (swatch + 4) + swatch, y + swatch), fill=tuple(c))
    sheet.save(path)


# --- The gauntlets -----------------------------------------------------------------------------


def atlas(cells: list, columns: int) -> Image.Image:
    h, w = cells[0].shape[:2]
    rows = math.ceil(len(cells) / columns)
    sheet = np.zeros((h * rows, w * columns, 4), np.uint8)
    for i, c in enumerate(cells):
        x, y = (i % columns) * w, (i // columns) * h
        sheet[y:y + h, x:x + w] = c
    return Image.fromarray(sheet, "RGBA")


def save(im: Image.Image, path: str) -> None:
    out = ROOT / path
    out.parent.mkdir(parents=True, exist_ok=True)
    im.save(out, optimize=True)
    print(f"  wrote {path} ({im.width} x {im.height})")


def kit_colours(wcfg: dict) -> tuple[list, list]:
    """The sword kit's hand and sleeve colours, as tools/make_weapon_view.py
    finds them."""
    ref = wcfg["shared_colours"]
    cut = round(255 * wcfg["alpha_cut"])
    kit = Image.open(ROOT / ref["atlas"]).convert("RGBA")
    frames = []
    for i in ref["cells"]:
        x, y = (i % 4) * 320, (i // 4) * 240
        frames.append(mw.cut_alpha(kit.crop((x, y, x + 320, y + 240)), cut))
    out = []
    for spec in (ref["palette_entries"]["hand"], ref["palette_entries"]["sleeve"]):
        counts: dict = {}
        for px in frames:
            for r, g, b, al in px:
                if al == 255 and mw.is_core(mw.oklab((r, g, b)), spec):
                    counts[(r, g, b)] = counts.get((r, g, b), 0) + 1
        out.append([mw.srgb(c) for c in sorted(mw.find_palette(counts, spec["count"], wcfg["palette_weight_power"]))])
    return out[0], out[1]


def parts_of(mat: np.ndarray, solid: np.ndarray, fist: tuple, place, spec: dict, lay: Layout) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """The gauntlet in parts along the forearm (see the top): each pixel's
    part (or its material where it is skin), and how far it lies from the
    fist toward the elbow and across the arm (downward on screen)."""
    h, w = mat.shape
    yy, xx = np.mgrid[:h, :w]
    if place is not None:
        c, u1, _, a1, _ = place
        back = -u1
        centre = np.array(lay.to_cell(c[0], c[1]))
        at = float(np.dot(centre - np.array(fist), back))
        reach = a1 / lay.k
        before, after = spec["plate_margin"]
        plate = (at - reach - before, at + reach + after)
    else:
        back = arm_axis(solid, fist)
        plate = tuple(spec["no_rune_plate"])
    across = np.array([-back[1], back[0]])
    if across[1] < 0:
        across = -across
    along = (xx - fist[0]) * back[0] + (yy - fist[1]) * back[1]
    side = (xx - fist[0]) * across[0] + (yy - fist[1]) * across[1]
    gauntlet = solid & ((mat == IRON) | (mat == LEATHER))
    part = np.where(gauntlet, WRAPS, mat)
    part[gauntlet & (along < plate[1] + spec["cuff_px"])] = CUFF
    part[gauntlet & (along < plate[1])] = PLATE
    part[gauntlet & (along < plate[0])] = GUARD_PART
    return part, along, side


def shade_parts(part: np.ndarray, L: np.ndarray, along: np.ndarray, side: np.ndarray, rune_px: np.ndarray,
                style: Style, spec: dict) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Each part's tones (see the top): the tone of every pixel (-1 where
    none), the specular edges and the seams."""
    tone = np.full(part.shape, -1)
    light = tuple(spec["light"])
    sel = part == GUARD_PART
    if sel.any():
        g = spec["guard"]
        Lg = mean_within(L, sel & ~rune_px, 2)
        lo, hi = np.quantile(Lg[sel], [0.1, 0.95])
        video = np.clip((Lg - lo) / max(hi - lo, 1e-6), 0, 1)
        form = 0.5 + 0.5 * np.clip(facing(sel, light, g["depth"]) * 1.5, -1, 1)
        v = g["video"] * video + (1 - g["video"]) * form
        tone[sel] = (np.digitize(v, g["steps"]) + 1)[sel]
        Lf = mean_within(L, sel, 1)
        stud = sel & (Lf >= np.quantile(Lf[sel], g["studs_quantile"]))
        lab, n = labels(stud, False)
        if n:
            stud &= np.bincount(lab.ravel())[lab] >= g["stud_px"]
        under = sel & ~stud & (shifted(stud, 1, 1, False) | shifted(stud, 0, 1, False))
        tone[stud] = len(style.tones[IRON]) - 1
        tone[under] = 1
    sel = part == PLATE
    if sel.any():
        mid = float(np.median(side[sel]))
        tone[sel] = np.where(side < mid - 2, 3, np.where(side < mid + 3, 2, 1))[sel]
    sel = part == CUFF
    if sel.any():
        tone[sel] = np.where(side < float(np.median(side[sel])), 2, 1)[sel]
    sel = part == WRAPS
    if sel.any():
        wr = spec["wraps"]
        start = float(along[sel].min())
        phase = np.mod(along - start + wr["slant"] * side, wr["period"])
        edge, band, gap = wr["edge"], wr["edge"] + wr["band"], wr["edge"] + wr["band"] + wr["gap"]
        t = np.where(phase < edge, 3, np.where(phase < band, 2, np.where(phase < gap, 1, 0)))
        lower = side > float(np.quantile(side[sel], wr["shadow_quantile"]))
        tone[sel] = np.where(lower, np.maximum(t - 1, 0), t)[sel]
    for m in (FINGERS, SLEEVE):
        sel = part == m
        if sel.any():
            tone[sel] = np.searchsorted(style.thresholds[m], mean_within(L, sel, 1)[sel])
    for m, key, n in ((GUARD_PART, "iron", len(style.tones[IRON])), (WRAPS, "leather", len(style.tones[LEATHER])),
                      (FINGERS, "fingers", len(style.tones[FINGERS])), (SLEEVE, "sleeve", len(style.tones[SLEEVE]))):
        sel = part == m
        if sel.any():
            tone = np.where(sel, merge_patches(np.where(sel, tone, 0), sel, spec["min_patch"][key], n), tone)
    # A seam where one part meets the next; one specular edge on each iron
    # part, along its boundary toward the light.
    seams = np.zeros(part.shape, bool)
    for a, b in ((GUARD_PART, PLATE), (PLATE, CUFF), (CUFF, WRAPS)):
        seams |= (part == a) & grow(part == b, N4)
    lx, ly = (1 if light[0] < 0 else -1), (1 if light[1] < 0 else -1)
    specular = np.zeros(part.shape, bool)
    for m in (GUARD_PART, PLATE, CUFF):
        sel = part == m
        e = sel & (tone >= 2) & (~shifted(sel, 0, ly, False) | ~shifted(sel, lx, 0, False)) & ~seams & ~rune_px
        lab, n = labels(e, True)
        if n:
            e &= np.bincount(lab.ravel())[lab] >= spec["specular_min_px"]
        specular |= e
    return tone, specular, seams


def make_hands(cfg: dict, lay: Layout, style: Style) -> tuple[dict, dict, dict]:
    """Every hand cell: (solid RGBA, glow light RGBA), and notes."""
    st = cfg["style"]
    spec = st["parts"]
    cut = round(255 * cfg["alpha_cut"])
    work = {}
    for side in SIDES:
        for f in cfg["hands"][side]["frames"]:
            src = np.asarray(Image.open(ROOT / f["source"]).convert("RGBA"))
            small = lay.downscale(src)
            solid = small[..., 3] * 255 >= cut
            solid, dropped, holes = tidy(solid, cfg["keep_pieces_px"], cfg["pinhole_px"])
            solid = smooth_silhouette(solid, st["silhouette_radius"])
            solid, more, _ = tidy(solid, cfg["keep_pieces_px"], cfg["pinhole_px"])
            dropped += more
            rune = (lay.area(is_cyan(src[..., :3]) & (src[..., 3] > 127)) >= st["rune_share"]) & solid
            fist = lay.to_cell(*f["fist"])
            mat, L = classify(small[..., :3], solid, rune, fist, st["materials"])
            mat = clean_materials(mat)
            place = rune_place(src, f["fist"], cfg["rune"]["min_px"]) if f.get("rune", True) else None
            work[(side, f["name"])] = dict(src=src, solid=solid, mat=mat, L=L, fist=fist, frame=f, place=place,
                                           notes=[f"dropped {dropped}, filled {holes}"] if dropped or holes else [])
    style.fit(list(work.values()))
    hands, glows, info = {s: {} for s in SIDES}, {s: {} for s in SIDES}, {}
    for (side, name), w in work.items():
        f, mat, L = w["frame"], w["mat"], w["L"]
        # The rune's own pixels are the plate's: they take the tones round
        # them, and the glyph is drawn over them as light.
        rune_px = mat == RUNE
        mat = np.where(rune_px, IRON, mat)
        part, along, across = parts_of(mat, w["solid"], w["fist"], w["place"], spec, lay)
        tone, specular, seams = shade_parts(part, L, along, across, rune_px, style, spec)
        img = np.zeros(mat.shape + (3,), np.uint8)
        for codes, m in (((GUARD_PART, PLATE, CUFF), IRON), ((WRAPS,), LEATHER), ((FINGERS,), FINGERS), ((SLEEVE,), SLEEVE)):
            pal = np.array(style.tones[m], np.uint8)
            sel = np.isin(part, codes)
            img[sel] = pal[np.clip(tone[sel], 0, len(pal) - 1)]
        img[seams] = style.tones[IRON][0]
        img[specular] = style.highlight
        mat = np.where(np.isin(part, (GUARD_PART, PLATE, CUFF)), IRON, np.where(part == WRAPS, LEATHER, mat))
        # Raise, carry the arms on, outline.
        rise = f.get("raise", 0)
        if rise:
            img = shifted(img, 0, -rise, 0)
            mat = shifted(mat, 0, -rise, CLEAR)
        img, mat, arm_notes = extend_arms(img, mat, lay, rise)
        edge = outline_of(mat)
        img[edge] = style.outline
        solid = mat != CLEAR
        rgba = np.dstack([np.where(solid[..., None], img, 0), np.where(solid, 255, 0)]).astype(np.uint8)
        hands[side][name] = rgba
        # The rune, as light, over the iron inside the outline.
        glow = np.zeros(mat.shape + (3,))
        place = w["place"]
        if place is not None:
            core = draw_glyph(cfg["rune"], place, lay, rise, mat.shape)
            glow = glow_light(core, solid & ~edge, cfg["rune"]["light"])
            under = grow(core, N4) & solid & ~edge
            rgba[under, :3] = style.rune_iron
        glows[side][name] = light_rgba(glow)
        info[(side, name)] = dict(notes=w["notes"] + arm_notes, highlight_px=int(specular.sum()), rune=place is not None,
                                  solid=solid, edge=edge, fist=w["fist"], rise=rise)
    return hands, glows, info


def make_lightning(cfg: dict, lay: Layout, info: dict) -> dict:
    spec = cfg["lightning"]
    arcs = json.loads((ROOT / spec["source"]).read_text())
    out = {s: {} for s in SIDES}
    shape = lay.cell[::-1]
    for side in SIDES:
        key = side[0].upper()
        for f in spec[side]["frames"]:
            hand = info[(side, f["hand"])]
            colour = spec["colours"][f.get("colour", "cyan")]
            light = np.zeros(shape + (3,))
            core = np.zeros(shape, bool)
            if "arcs" in f:
                paths = arcs[str(f["arcs"])][key]
                core = bolts(paths, tuple(f.get("carry", (0, 0))), lay, hand["rise"], shape)
                core &= near_hand(core, hand["solid"], spec["touch"], spec["reach"])
            if f.get("bolts", True):
                light += glow_light(core, np.ones(shape, bool), colour)
            if f.get("rim", True) and core.any():
                g = blur(glow_light(core, np.ones(shape, bool), colour), spec["rim"]["radius"]) * spec["rim"]["strength"]
                lum = g.max(axis=2)
                top = lum[hand["solid"]].max() if hand["solid"].any() else 0
                if top > 0:
                    steps = np.zeros(shape)
                    for k, share in enumerate(spec["rim"]["steps"], 1):
                        steps[lum >= top * share] = k
                    level = steps / len(spec["rim"]["steps"])
                    rim = np.array(colour["rim"], float)[None, None] * level[..., None]
                    on = hand["solid"] & ~core
                    light[on] = np.maximum(light[on], rim[on])
            if f.get("flash") == "meet":
                # Where the fists meet; each hand's sheet carries its own half,
                # so the two add up to one flash.
                lt = tip(info[("left", f["hand"])]["solid"], (1, 0))
                rt = tip(info[("right", f["hand"])]["solid"], (-1, 0))
                at = (lt + rt) / 2
                flash = flash_light(tuple(at), shape, spec["flash"])
                seam = int(round(at[0]))
                if side == "left":
                    flash[:, seam:] = 0
                else:
                    flash[:, :seam] = 0
                light = np.maximum(light, flash)
            out[side][f["name"]] = light_rgba(light)
    return out


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--previews", type=Path, help="folder for contact sheets and GIFs")
    p.add_argument("--stage", action="append", default=[], help="a capture of the game to preview over (repeatable)")
    p.add_argument("--icon", action="store_true", help="only the HUD's icon, from the sheets already made")
    a = p.parse_args()
    cfg = json.loads(MANIFEST.read_text())
    if a.icon:
        icon(cfg)
        return
    wcfg = json.loads(WEAPON_MANIFEST.read_text())
    lay = Layout(cfg)
    cols = cfg["columns"]
    assert lay.cell[0] * cols <= 2048, "a sheet wider than 2048 px is past what WebGL2 promises"
    kit_hand, kit_sleeve = kit_colours(wcfg)
    style = Style(cfg, kit_hand, kit_sleeve)

    names = {side: [f["name"] for f in cfg["hands"][side]["frames"]] for side in SIDES}
    assert names["left"] == names["right"], "both hands list the same poses in the same order"
    assert names["left"][0] == "idle", "cell 0 is the hand at rest, named idle"
    print("hands:")
    hands, glows, info = make_hands(cfg, lay, style)
    for (side, name), i in info.items():
        if i["notes"]:
            print(f"  {side} {name}: " + "; ".join(i["notes"]))
    palette = sorted({tuple(int(v) for v in px) for side in SIDES for c in hands[side].values() for px in c[c[..., 3] == 255][:, :3]},
                     key=lambda c: float(oklab(np.array(c))[0]))
    assert len(palette) <= 32, f"{len(palette)} colours"
    print(f"  {len(palette)} colours on the hands")
    for side in SIDES:
        save(atlas([hands[side][n] for n in names[side]], cols), cfg["hands"][side]["atlas"])
        save(atlas([glows[side][n] for n in names[side]], cols), cfg["hands"][side]["glow_atlas"])

    print("lightning:")
    fx = make_lightning(cfg, lay, info)
    for side in SIDES:
        names[f"{side}_fx"] = [f["name"] for f in cfg["lightning"][side]["frames"]]
        save(atlas([fx[side][n] for n in names[f"{side}_fx"]], cols), cfg["lightning"][side]["atlas"])

    print("sparks:")
    sp = cfg["sparks"]
    sparks = {}
    for f in sp["frames"]:
        light = np.asarray(Image.open(ROOT / f["source"]).convert("RGB"), dtype=np.float64)
        sparks[f["name"]] = light_rgba(spark_cell(light, sp, f))
    names["sparks"] = [f["name"] for f in sp["frames"]]
    save(atlas([sparks[n] for n in names["sparks"]], sp["columns"]), sp["atlas"])

    art = {side: hands[side] for side in SIDES}
    for side in SIDES:
        art[f"{side}_glow"] = glows[side]
        art[f"{side}_fx"] = fx[side]
    art["sparks"] = sparks
    report = check(cfg, wcfg, lay, art, info, names)
    if a.previews:
        previews(cfg, lay, art, names, palette, report, a.previews, a.stage)


ICON = {"side": "right", "cell": "jab_reach", "box": [315, 119, 420, 224], "inside": 14, "lift": 1.25, "solid": 0.4,
        "path": "crates/zrpg/assets/equipment/gear/gauntlets.png"}


def icon(cfg: dict) -> None:
    """The HUD's icon: a hand cell and its rune, cut from the sheets, shrunk
    by area (alpha-weighted, in linear light) into ICON["inside"] px,
    lifted, the rune kept at its own brightness, outlined 1 px."""
    side, names = ICON["side"], [f["name"] for f in cfg["hands"][ICON["side"]]["frames"]]
    i = names.index(ICON["cell"])
    w, h = cfg["cell"]
    cols = cfg["columns"]

    def cut(path):
        im = np.asarray(Image.open(ROOT / path).convert("RGBA"), dtype=np.float64)
        x, y = (i % cols) * w, (i // cols) * h
        x0, y0, x1, y1 = ICON["box"]
        return im[y + y0:y + y1, x + x0:x + x1]

    hand = cut(cfg["hands"][side]["atlas"])
    rune = to_linear(decode(cut(cfg["hands"][side]["glow_atlas"])))
    alpha = hand[..., 3] / 255
    colour = to_linear(hand[..., :3])
    bh, bw = alpha.shape
    k = max(bw, bh) / ICON["inside"]
    ow, oh = int(round(bw / k)), int(round(bh / k))
    out = np.zeros((16, 16, 4), np.uint8)
    ox, oy = (16 - ow) // 2, (16 - oh) // 2
    for y in range(oh):
        for x in range(ow):
            ys = slice(int(y * k), max(int((y + 1) * k), int(y * k) + 1))
            xs = slice(int(x * k), max(int((x + 1) * k), int(x * k) + 1))
            a = alpha[ys, xs]
            if a.mean() < ICON["solid"]:
                continue
            c = (colour[ys, xs] * a[..., None]).reshape(-1, 3).sum(0) / a.sum() * ICON["lift"]
            r = rune[ys, xs].reshape(-1, 3).max(0)
            if r.max() > 0.15:
                c = np.maximum(c, r)
            out[oy + y, ox + x, :3] = np.clip(np.round(to_srgb(c)), 0, 255)
            out[oy + y, ox + x, 3] = 255
    solid = out[..., 3] > 0
    ring = np.zeros_like(solid)
    for dy, dx in N4:
        ring |= shifted(solid, dx, dy, False)
    ring &= ~solid
    out[ring] = list(cfg["style"]["outline"]) + [255]
    save(Image.fromarray(out, "RGBA"), ICON["path"])


def contact_point(cfg: dict, seq: dict, info: dict, step: dict) -> np.ndarray:
    """Where a blow lands, in cell pixels: the swinging fist's tip, a little
    on along its way; for both fists, the middle of where they meet."""
    swings = seq["swings"]
    if len(swings) == 2:
        l = info[("left", step["left"])]["solid"]
        r = info[("right", step["right"])]["solid"]
        lt, rt = tip(l, (1, 0)), tip(r, (-1, 0))
        return (lt + rt) / 2
    side = swings[0]
    way = np.array(seq["way"], float)
    way /= np.hypot(*way)
    return tip(info[(side, step[side])]["solid"], way) + way * cfg["sparks"]["beyond_tip"]


def check(cfg: dict, wcfg: dict, lay: Layout, art: dict, info: dict, names: dict) -> dict:
    rules = wcfg["timing"]
    report: dict = {"contact": {}}
    print("attacks:")
    contact_ms = 0
    for seq in cfg["attacks"]:
        contact, total = check_timing(seq, names, rules)
        contact_ms = max(contact_ms, contact)
        step = next(s for s in seq["steps"] if s.get("contact"))
        at = contact_point(cfg, seq, info, step)
        report["contact"][seq["name"]] = at
        print(f"  {seq['name']}: contact at {contact} ms, over at {total} ms; sparks at ({at[0]:.0f}, {at[1]:.0f}) on the cell, "
              f"{at[0] - lay.cell[0] / 2:+.0f} px across the centre")
        for line_ in tables(seq, names):
            print(f"    {line_}")
        # The fist-tip steps of a jab, the largest into the hit.
        if len(seq["swings"]) == 1:
            side = seq["swings"][0]
            way = np.array(seq["way"], float) / np.hypot(*seq["way"])
            hit = next(i for i, s in enumerate(seq["steps"]) if s.get("contact"))
            tips = [tip(info[(side, "idle")]["solid"], way)] + [tip(info[(side, s[side])]["solid"], way) for s in seq["steps"][:hit + 1]]
            steps = [float(np.hypot(*(b - a))) for a, b in zip(tips, tips[1:])]
            back = [tip(info[(side, s[side])]["solid"], way) for s in seq["steps"][hit:]] + [tips[0]]
            home = [float(np.hypot(*(b - a))) for a, b in zip(back, back[1:])]
            print("    fist-tip steps from rest (painted places): " + ", ".join(f"{s:.0f}" for s in steps) + " px; "
                  "back home: " + ", ".join(f"{s:.0f}" for s in home) + " px")
            assert steps[-1] == max(steps[1:]), f"{seq['name']}: the step into the hit ({steps[-1]:.0f} px) is not the largest after the first"
            assert home[-1] <= cfg["rest_checks"]["home_px"], f"{seq['name']}: the last frame is {home[-1]:.0f} px from rest"
    for seq in cfg["overlays"]:
        _, total = check_timing(seq, names, None)
        if seq.get("from") == "contact":
            assert contact_ms + total <= rules["max_total_ms"], f"{seq['name']}: {contact_ms} + {total} ms outlasts {rules['max_total_ms']} ms"
            print(f"  {seq['name']} (overlay from contact): {total} ms, over by {contact_ms + total} ms")
        else:
            print(f"  {seq['name']} (overlay, a loop): {total} ms a round")
        for line_ in tables(seq, names):
            print(f"    {line_}")

    print("on every canvas:")
    rest = {s: np.array(cfg["rest"][s], float) for s in SIDES}
    for w, h in canvases():
        ox, oy = cell_origin(lay.cell, (w, h))
        cx = w / 2
        out = []
        for seq in cfg["attacks"]:
            step = next(s for s in seq["steps"] if s.get("contact"))
            middle = 0
            for side in seq["swings"]:
                ys, xs = np.nonzero(info[(side, step[side])]["solid"])
                X, Y = xs + ox, ys + oy
                inside = (X >= 0) & (X < w) & (Y >= 0) & (Y < h)
                middle += int((inside & (np.abs(X + 0.5 - cx) <= 40) & (Y < h - 16)).sum())
            assert middle > 150, f"{seq['name']} on {w}x{h}: {middle} px in the middle"
            at = report["contact"][seq["name"]] + np.array([ox, oy])
            out.append(f"{seq['name']} {middle} px mid, lands {at[0] - cx:+.0f}")
        # At rest: the HUD's columns, the footprint, the runes. On a canvas
        # shorter than the cells the resting hands keep to its bottom edge
        # (rest_lift in fist_view.rs), as on 240 rows.
        rows_ = hud_rows(w, h)
        worst, near = 0, 999
        cover = np.zeros((h, w), bool)
        runes, runes_out = 0, 0
        roy = max(h, REST_ROWS) - lay.cell[1] if h < lay.cell[1] else oy
        for side in SIDES:
            ys, xs = np.nonzero(info[(side, "idle")]["solid"])
            gy, gx = np.nonzero(art[f"{side}_glow"]["idle"][..., 3] > 0)
            for sx in (-SWAY_X, 0.0, SWAY_X):
                for sy in (0.0, SWAY_Y):
                    off = np.round(rest[side] + (sx, sy)).astype(int)
                    X, Y = xs + ox + off[0], ys + roy + off[1]
                    for _, x0, y0, x1, y1 in rows_:
                        worst = max(worst, int(((X >= x0) & (X < x1) & (Y >= y0) & (Y < y1)).sum()))
                        # How close it comes (Chebyshev distance), for the record.
                        dx = np.maximum(np.maximum(x0 - X, X - (x1 - 1)), 0)
                        dy = np.maximum(np.maximum(y0 - Y, Y - (y1 - 1)), 0)
                        near = min(near, int(np.maximum(dx, dy).min()))
                    # Every rune pixel in view, however the hand sways.
                    GX, GY = gx + ox + off[0], gy + roy + off[1]
                    runes_out = max(runes_out, int((~((GX >= 0) & (GX < w) & (GY >= 0) & (GY < h))).sum()))
            off = np.round(rest[side]).astype(int)
            X, Y = xs + ox + off[0], ys + roy + off[1]
            ok = (X >= 0) & (X < w) & (Y >= 0) & (Y < h)
            cover[Y[ok], X[ok]] = True
            GX, GY = gx + ox + off[0], gy + roy + off[1]
            runes += int(((GX >= 0) & (GX < w) & (GY >= 0) & (GY < h)).sum())
        assert worst == 0, f"{w}x{h}: the hands at rest reach a HUD column ({worst} px)"
        share = cover.sum() / (w * h)
        top = np.nonzero(cover.any(axis=1))[0].min()
        assert share <= cfg["rest_checks"]["max_share"], f"{w}x{h}: at rest the hands cover {share:.1%}"
        assert top >= h / 2 + cfg["rest_checks"]["below_centre_px"], f"{w}x{h}: at rest the hands reach row {top}"
        assert runes >= cfg["rest_checks"]["rune_px"], f"{w}x{h}: at rest {runes} rune pixels show"
        assert runes_out == 0, f"{w}x{h}: at rest, swaying, {runes_out} rune pixels leave the canvas"
        out.append(f"rest {share:.1%} from row {top}, runes {runes} px, HUD clear by {near} px")
        print(f"  {w}x{h}: " + "; ".join(out))

    # The double punch's fists meet.
    seq = next(s for s in cfg["attacks"] if len(s["swings"]) == 2)
    step = next(s for s in seq["steps"] if s.get("contact"))
    l, r = info[("left", step["left"])]["solid"], info[("right", step["right"])]["solid"]
    gaps = []
    for y in range(l.shape[0]):
        lx, rx = np.nonzero(l[y])[0], np.nonzero(r[y])[0]
        if len(lx) and len(rx) and abs(lx.max() - lay.cell[0] / 2) < 40 and abs(rx.min() - lay.cell[0] / 2) < 40:
            gaps.append((y, int(rx.min() - lx.max() - 1)))
    touch = [y for y, g in gaps if g <= 0]
    assert len(touch) >= 6, f"the double punch's fists touch on {len(touch)} rows"
    above = [g for y, g in gaps if touch[0] - 6 <= y < touch[0]]
    print(f"  {seq['name']}: the fists touch on rows {touch[0]}-{touch[-1]} ({len(touch)} rows, the knuckles); "
          f"above them the gap closes {', '.join(str(g) for g in above)} px (the video's V between the knuckle plates)")
    report["touch"] = touch

    # The sheets.
    for side in SIDES:
        for c in art[side].values():
            al = c[..., 3]
            assert set(np.unique(al)) <= {0, 255}
            assert not c[al == 0].any(), "colour under clear"
    return report


def previews(cfg: dict, lay: Layout, art: dict, names: dict, palette: list, report: dict, out: Path, stages: list) -> None:
    out.mkdir(parents=True, exist_ok=True)
    grey = mw.PREVIEW_BG
    cols = cfg["columns"]
    for side in SIDES:
        sheet_png([art[side][n] for n in names[side]], [f"{i:02d} {n}" for i, n in enumerate(names[side])],
                  out / f"fists-{side}-sheet.png", grey, palette, cols)
        sheet_png([art[f"{side}_glow"][n] for n in names[side]], [f"{i:02d} {n} rune" for i, n in enumerate(names[side])],
                  out / f"fists-{side}-glow-sheet.png", (0, 0, 0), None, cols)
        sheet_png([art[f"{side}_fx"][n] for n in names[f"{side}_fx"]], [f"{i:02d} {n}" for i, n in enumerate(names[f"{side}_fx"])],
                  out / f"fists-{side}-fx-sheet.png", (0, 0, 0), None, cols)
    sheet_png([art["sparks"][n] for n in names["sparks"]], [f"{i} {n}" for i, n in enumerate(names["sparks"])],
              out / "fists-sparks-sheet.png", (0, 0, 0), None, cfg["sparks"]["columns"], 4)
    comp = Composer(art, cfg, lay)
    size = (320, 240)
    backs = [("grey", np.zeros(size[::-1] + (3,)) + np.array(grey, float), None)]
    tint = np.array(to_linear(cfg["preview"]["torch_tint"]))
    backs += [(Path(s).stem, stage_of(Path(s), size), tint) for s in stages]
    before = 200
    for seq in cfg["attacks"] + cfg["overlays"]:
        rounds = 3 if seq.get("loop") else 1
        steps = [dict(s) for s in seq["steps"]] * rounds
        swings = set(seq.get("swings", []))
        if seq.get("from") == "contact":
            # Over the attack it follows, from its contact.
            base = next(x for x in cfg["attacks"] if x["name"] == seq["over"])
            hit = next(i for i, s in enumerate(base["steps"]) if s.get("contact"))
            lead = base["steps"][:hit]
            tail = base["steps"][hit:]
            merged, t_tail, t_sp = [], [0], [0]
            for s in tail:
                t_tail.append(t_tail[-1] + s["ms"])
            for s in steps:
                t_sp.append(t_sp[-1] + s["ms"])
            cuts = sorted(set(t_tail + t_sp))
            for t0, t1 in zip(cuts, cuts[1:]):
                a_ = next((tail[i] for i in range(len(tail)) if t_tail[i] <= t0 < t_tail[i + 1]), {})
                b_ = next((steps[i] for i in range(len(steps)) if t_sp[i] <= t0 < t_sp[i + 1]), {})
                m = {k: v for k, v in a_.items() if k != "ms"}
                if "sparks" in b_:
                    m["sparks"] = b_["sparks"]
                m["ms"] = t1 - t0
                merged.append(m)
            steps = [dict(s) for s in lead] + merged
            swings = set(base["swings"])
            sparks_at = report["contact"][base["name"]]
        else:
            sparks_at = None
        track = settled_track(steps, swings, before)
        timeline = []
        t = 0
        for s in steps:
            timeline.append((t, t + s["ms"], s))
            t += s["ms"]
        for label, bg, tn in backs:
            frames = []
            for i, settled in enumerate(track):
                tt = i * 20 - before
                step = next((s for t0, t1, s in timeline if t0 <= tt < t1), {})
                frames.append(comp.draw(bg, step, settled, tn, sparks_at))
            gif(frames, out / f"{seq['name']}-{label}-3x.gif")
    # Each attack's contact on canvases of every shape, the centre marked.
    shapes = canvases()
    rows = []
    for seq in cfg["attacks"]:
        step = next(s for s in seq["steps"] if s.get("contact"))
        row = []
        for w, h in shapes:
            bg = np.zeros((h, w, 3)) + np.array(grey, float)
            settled = {s: (0.0 if s in seq["swings"] else 1.0) for s in SIDES}
            im = comp.draw(bg, step, settled)
            im[:, w // 2 - 1:w // 2 + 1] = (255, 0, 255)
            row.append(im)
        rows.append(row)
    rest_row = []
    for w, h in shapes:
        bg = np.zeros((h, w, 3)) + np.array(grey, float)
        im = comp.draw(bg, {}, {s: 1.0 for s in SIDES})
        for _, x0, y0, x1, y1 in hud_rows(w, h):
            im[y0:y1, x0] = im[y0:y1, x1 - 1] = (0, 255, 0)
            im[y0, x0:x1] = im[y1 - 1, x0:x1] = (0, 255, 0)
        rest_row.append(im)
    rows.append(rest_row)
    gap = 8
    W = sum(w for w, _ in shapes) + gap * (len(shapes) - 1)
    H = max(h for _, h in shapes)
    wide = Image.new("RGB", (W * 2, (H + gap) * len(rows) * 2), (16, 17, 18))
    for r, row in enumerate(rows):
        x = 0
        for im in row:
            pic = Image.fromarray(np.clip(np.round(im), 0, 255).astype(np.uint8))
            wide.paste(pic.resize((pic.width * 2, pic.height * 2), Image.NEAREST), (x * 2, r * (H + gap) * 2))
            x += im.shape[1] + gap
    wide.save(out / "fists-canvases.png")
    print(f"  previews in {out}")


if __name__ == "__main__":
    main()
