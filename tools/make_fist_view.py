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
    fx/light123.png ...  one frame's lightning, as light: RGB on black
    fx/spark200.png ...  one frame's spark burst, likewise

tools/fist_view.json says which make which overlay, in atlas order, and
plays them as attacks. This writes, into crates/zrpg/assets/weapons/:

    fists_left.png, fists_right.png
        each hand's poses as whole 320 x 240 screen overlays, 4 to a row,
        row-major, no padding, clear wherever no hand is. The two list the
        same poses in the same order: 0 the hand at rest, 1-5 that hand's
        own jab, 6-10 the double punch.
    fists_left_fx.png, fists_right_fx.png
        the lightning round each forearm, the same way
    fists_sparks.png
        the spark burst, for a blow that lands

Why each hand is its own overlay: on the 320 x 240 canvas the two sheets
drawn at the origin are the video's own picture, but the canvas widens with
the window (up to 576 x 240), and one overlay holding both hands could keep
only one of them at its corner; the other would hang in the air with its
forearm cut off. So the left sheets are drawn with their bottom-left corner
at the canvas's bottom-left, the right sheets bottom-right at bottom-right
(each runs off its own side, which is how weapon_view.rs already places a
frame that runs off its left edge and not its right), and the sparks centred.

Per hand frame: crop the manifest's window, the 4:3 part of the frame that
fills the screen, and downscale it by area (each screen pixel the average of
3 x 3 video pixels; Pillow averages RGBA with premultiplied alpha, so the
clear background lends the edges no colour); cut the alpha at one half, as
every weapon's is (tools/weapon_view.json: alpha_cut), so each pixel is
solid or clear; keep the hand's pieces (anything smaller than keep_pieces_px
beside the hand itself is a speck), drop a pixel hanging off the outline by
a corner, and fill pinholes smaller than pinhole_px.

Over all the hand frames together, as tools/make_weapon_view.py does for the
other weapons (with its functions and the sword kit reference and palette
settings in tools/weapon_view.json):

  - Shared colours. The video's bare forearms and dark iron (manifest:
    materials) are put on the sword kit's hand and charcoal sleeve: their
    clear cases are averaged in Oklab, here and in the kit; one lightness
    curve through (0, 0), the iron's mean, the skin's mean and (1, 1) takes
    each mean onto the kit's, so the gauntlets sit at the other weapons'
    brightness; colours near each material move by the difference of its
    mean a and b to the kit's, so the skin is the kit hand's.
  - Palette. One palette of at most 32 colours for every hand frame, both
    hands, so no pose flickers against another; the kit's own hand and
    sleeve colours are among it (palette_entries). Every pixel takes the
    nearest; a clear case of skin or sleeve, the nearest of its kind.

Effects are light, added over the scene and never lit by it. Per effect
frame: the left or right half of the video frame (by its centre line), when
the manifest says, cropped and downscaled by area like the hands (light
averages, so the burst keeps its energy), brightened by fx.gain (thin arcs
thin out further at a third of their size) and cut below fx.floor. Stored as
RGBA with alpha the brightest channel of the light and colour the light
over alpha: colour x alpha (premultiplied) is the light to add, and plain
alpha blending still reads as a glow over a dark scene.

Attacks: each a list of steps, each step naming the cell every layer shows
(left, right, left_fx, right_fx; sparks for an overlay) and how long it
holds, one of them the contact. It checks the game's rule from
tools/weapon_view.json (timing): a blow lands the instant Attack is pressed
and the next is allowed 500 ms later, so contact must show within about
110 ms and the attack must end by 450 ms. It prints each attack's layers as
(cell, seconds) tables like weapon_view.rs's.

With --previews DIR: a contact sheet of each sheet at 2x; for each attack
and overlay an animated GIF at 3x nearest, playing the timings with the
fists at rest before and after (the holds are for the preview only), on the
kit's preview grey and over each --stage capture of the game (a 320 x 240
canvas, or a whole multiple of it, with the interface hidden); and the
contact steps on canvases 320, 428 (a 16:9 window of 1440 rows) and 576
(the widest) wide, each hand at its own corner. GIF frames are cut to 256 colours each, in the
preview only.

Standard library, Pillow and NumPy.
"""
from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_weapon_view as mw  # Oklab, the kit's hand and sleeve, palettes

ROOT = mw.ROOT
MANIFEST = ROOT / "tools/fist_view.json"
WEAPON_MANIFEST = ROOT / "tools/weapon_view.json"
SCREEN = mw.SCREEN
COLUMNS = mw.COLUMNS
SIDES = ("left", "right")
# Canvases for the wide preview: the first, 16:9 at 1440 rows (screen.rs,
# Canvas::for_window) and the widest.
WIDTHS = (320, 428, 576)


# --- One hand frame ----------------------------------------------------------------


def window_of(path: str, window: list) -> Image.Image:
    """The manifest's window of a full video frame, downscaled by area."""
    x0, y0, x1, y1 = window
    k = (x1 - x0) // SCREEN[0]
    assert (x1 - x0, y1 - y0) == (k * SCREEN[0], k * SCREEN[1]), "the window must be a whole multiple of the screen"
    src = Image.open(ROOT / path)
    return src.crop((x0, y0, x1, y1)).resize(SCREEN, Image.BOX)


def tidy(pixels: list, keep_px: int, hole_px: int) -> tuple[int, int]:
    """Keep the hand: its largest piece and any piece of keep_px or more
    (joined through corners); drop the rest, and any pixel hanging off the
    outline with one solid neighbour or none (a nub the cut left, which reads
    as a stray pixel at 1x). Fill clear pinholes smaller than hole_px that do
    not touch the screen's edge with the mean of their solid neighbours.
    Returns (pixels dropped, pinholes filled)."""
    w, h = SCREEN
    pieces = sorted(mw.regions([p[3] == 255 for p in pixels], w, h, diagonal=True), key=len, reverse=True)
    dropped = 0
    for region in pieces[1:]:
        if len(region) < keep_px:
            dropped += len(region)
            for p in region:
                pixels[p] = (0, 0, 0, 0)
    nubs = []
    for i, px in enumerate(pixels):
        if px[3] != 255:
            continue
        x, y = i % w, i // w
        near = sum(pixels[ny * w + nx][3] == 255 for ny in (y - 1, y, y + 1) for nx in (x - 1, x, x + 1)
                   if (nx, ny) != (x, y) and 0 <= nx < w and 0 <= ny < h)
        if near <= 1:
            nubs.append(i)
    for i in nubs:
        pixels[i] = (0, 0, 0, 0)
    dropped += len(nubs)
    holes = 0
    for region in mw.regions([p[3] == 0 for p in pixels], w, h, diagonal=False):
        if len(region) >= hole_px or any(p % w in (0, w - 1) or p // w in (0, h - 1) for p in region):
            continue
        around = [pixels[(y + dy) * w + x + dx] for p in region for x, y in [(p % w, p // w)]
                  for dy in (-1, 0, 1) for dx in (-1, 0, 1) if pixels[(y + dy) * w + x + dx][3] == 255]
        if around:
            holes += 1
            mean = tuple(round(sum(c[i] for c in around) / len(around)) for i in range(3))
            for p in region:
                pixels[p] = mean + (255,)
    return dropped, holes


# --- Effects ---------------------------------------------------------------------


def fx_light(frame: dict, window: list, gain: float, floor: float) -> np.ndarray:
    """An effect frame's light at screen size, float RGB (0-255)."""
    src = np.asarray(Image.open(ROOT / frame["source"]).convert("RGB"), dtype=np.float32).copy()
    half = frame.get("half")
    if half is not None:
        centre = src.shape[1] // 2
        if half == "left":
            src[:, centre:] = 0
        else:
            src[:, :centre] = 0
    x0, y0, x1, y1 = window
    k = (x1 - x0) // SCREEN[0]
    small = src[y0:y1, x0:x1].reshape(SCREEN[1], k, SCREEN[0], k, 3).mean(axis=(1, 3))
    light = np.clip(small * gain, 0, 255)
    light[light.max(axis=2) < floor] = 0
    return light


def encode(light: np.ndarray) -> Image.Image:
    """Light as RGBA: alpha the brightest channel, colour the light over alpha."""
    a = np.round(light.max(axis=2))
    rgb = np.where(a[..., None] > 0, light * 255 / np.maximum(a, 1)[..., None], 0)
    return Image.fromarray(np.dstack([np.clip(np.round(rgb), 0, 255), a]).astype(np.uint8), "RGBA")


def decode(im: Image.Image) -> np.ndarray:
    """The light an encoded frame adds (premultiplied colour)."""
    px = np.asarray(im, dtype=np.float32)
    return px[..., :3] * px[..., 3:] / 255


# --- Sheets ----------------------------------------------------------------------


def atlas(frames: list) -> Image.Image:
    rows = math.ceil(len(frames) / COLUMNS)
    sheet = Image.new("RGBA", (SCREEN[0] * COLUMNS, SCREEN[1] * rows))
    for i, im in enumerate(frames):
        sheet.paste(im, ((i % COLUMNS) * SCREEN[0], (i // COLUMNS) * SCREEN[1]))
    return sheet


def save(im: Image.Image, path: str) -> None:
    out = ROOT / path
    out.parent.mkdir(parents=True, exist_ok=True)
    im.save(out, optimize=True)
    print(f"  wrote {path} ({im.width} x {im.height})")


# --- Attacks ---------------------------------------------------------------------


def check(seq: dict, names: dict, rules: dict | None) -> tuple[int, int]:
    """Every step's cells exist and its time is sane; with rules, the contact
    shows in time and the whole is over before the next swing."""
    where = seq["name"]
    for i, step in enumerate(seq["steps"]):
        for layer in ("left", "right", "left_fx", "right_fx", "sparks"):
            if layer in step:
                assert step[layer] in names[layer], f"{where}/{i}: no {layer} frame named {step[layer]!r}"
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
    """Each layer the sequence uses as a (cell, seconds) table; None where a
    layer shows nothing."""
    out = []
    for layer in ("left", "right", "left_fx", "right_fx", "sparks"):
        if any(layer in s for s in seq["steps"]):
            cells = [(names[layer].index(s[layer]) if layer in s else None, s["ms"] / 1000) for s in seq["steps"]]
            out.append(f"{layer}: [" + ", ".join(f"({c if c is not None else '-'}, {t:.2f})" for c, t in cells) + "]")
    return out


# --- Previews --------------------------------------------------------------------


def stage_of(path: Path) -> np.ndarray:
    im = Image.open(path).convert("RGB")
    k = im.width // SCREEN[0]
    assert im.size == (k * SCREEN[0], k * SCREEN[1]), f"{path}: not a whole multiple of {SCREEN}"
    return np.asarray(im.resize(SCREEN, Image.NEAREST), dtype=np.float32)


def compose(bg: np.ndarray, step: dict, art: dict) -> np.ndarray:
    """One step drawn on a canvas as wide as bg: the sparks centred and
    behind the hands, each hand at its own corner, the lightning over it."""
    out = bg.copy()
    width = bg.shape[1]
    at = {"left": 0, "right": width - SCREEN[0], "sparks": (width - SCREEN[0]) // 2}
    if "sparks" in step:
        x = at["sparks"]
        out[:, x:x + SCREEN[0]] += art["sparks"][step["sparks"]]
    for side in SIDES:
        x = at[side]
        px = art[side][step[side]]
        solid = px[..., 3:] > 0
        out[:, x:x + SCREEN[0]] = np.where(solid, px[..., :3], out[:, x:x + SCREEN[0]])
    for side in SIDES:
        if f"{side}_fx" in step:
            x = at[side]
            out[:, x:x + SCREEN[0]] += art[f"{side}_fx"][step[f"{side}_fx"]]
    return np.clip(out, 0, 255)


def gif(frames: list, durations: list, path: Path, scale: int = 3) -> None:
    images = []
    for f in frames:
        im = Image.fromarray(np.round(f).astype(np.uint8)).resize((f.shape[1] * scale, f.shape[0] * scale), Image.NEAREST)
        images.append(im.quantize(256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE))
    images[0].save(path, save_all=True, append_images=images[1:], duration=durations, loop=0, optimize=False, disposal=1)


def sheet_png(cells: list, labels: list, path: Path, bg: tuple, palette: list | None = None) -> None:
    scale, label_h = 2, 30
    cw, ch = SCREEN[0] * scale, SCREEN[1] * scale + label_h
    rows = math.ceil(len(cells) / COLUMNS)
    swatch = 30 if palette else 0
    sheet = Image.new("RGB", (cw * COLUMNS, ch * rows + swatch + 12), (16, 17, 18))
    draw = ImageDraw.Draw(sheet)
    text = mw.font(17)
    for i, (px, label) in enumerate(zip(cells, labels)):
        x, y = (i % COLUMNS) * cw, (i // COLUMNS) * ch
        canvas = np.zeros((SCREEN[1], SCREEN[0], 3), np.float32) + np.array(bg, np.float32)
        if px.shape[2] == 4:
            canvas = np.where(px[..., 3:] > 0, px[..., :3], canvas)
        else:
            canvas = np.clip(canvas + px, 0, 255)
        sheet.paste(Image.fromarray(np.round(canvas).astype(np.uint8)).resize((SCREEN[0] * scale, SCREEN[1] * scale), Image.NEAREST), (x, y))
        draw.text((x + 8, y + SCREEN[1] * scale + 5), label, fill=(225, 225, 225), font=text)
    for i, c in enumerate(palette or []):
        y = ch * rows + 6
        draw.rectangle((8 + i * (swatch + 4), y, 8 + i * (swatch + 4) + swatch, y + swatch), fill=c)
    sheet.save(path)


def previews(cfg: dict, art: dict, names: dict, palette_rgb: list, out: Path, stages: list) -> None:
    out.mkdir(parents=True, exist_ok=True)
    grey = mw.PREVIEW_BG
    for side in SIDES:
        sheet_png([art[side][n] for n in names[side]], [f"{i:02d} {n}" for i, n in enumerate(names[side])],
                  out / f"fists-{side}-sheet.png", grey, palette_rgb)
        sheet_png([art[f"{side}_fx"][n] for n in names[f"{side}_fx"]], [f"{i:02d} {n}" for i, n in enumerate(names[f"{side}_fx"])],
                  out / f"fists-{side}-fx-sheet.png", (0, 0, 0))
    sheet_png([art["sparks"][n] for n in names["sparks"]], [f"{i:02d} {n}" for i, n in enumerate(names["sparks"])],
              out / "fists-sparks-sheet.png", (0, 0, 0))
    rest = {"left": "idle", "right": "idle", "ms": mw.REST_MS}
    backs = [("grey", np.zeros((SCREEN[1], SCREEN[0], 3), np.float32) + np.array(grey, np.float32))]
    backs += [(Path(s).stem, stage_of(Path(s))) for s in stages]
    for seq in cfg["attacks"] + cfg["overlays"]:
        body = [dict(rest, **s) for s in seq["steps"]] * (3 if seq.get("loop") else 1)
        steps = [dict(rest)] + body + [dict(rest)]
        for label, bg in backs:
            gif([compose(bg, s, art) for s in steps], [s["ms"] for s in steps], out / f"{seq['name']}-{label}-3x.gif")
    # Each attack's contact on a narrow, a 16:9 and the widest canvas.
    rows = []
    for seq in cfg["attacks"]:
        step = next(s for s in seq["steps"] if s.get("contact"))
        row = [compose(np.zeros((SCREEN[1], w, 3), np.float32) + np.array(grey, np.float32), step, art) for w in WIDTHS]
        rows.append(row)
    gap = 8
    wide = Image.new("RGB", ((sum(WIDTHS) + gap * (len(WIDTHS) - 1)) * 2, (SCREEN[1] * 2 + gap) * len(rows)), (16, 17, 18))
    for r, row in enumerate(rows):
        x = 0
        for im in row:
            wide.paste(Image.fromarray(np.round(im).astype(np.uint8)).resize((im.shape[1] * 2, im.shape[0] * 2), Image.NEAREST), (x, r * (SCREEN[1] * 2 + gap)))
            x += (im.shape[1] + gap) * 2
    wide.save(out / "fists-wide-canvases.png")
    print(f"  previews in {out}")


# --- The gauntlets ---------------------------------------------------------------


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--previews", type=Path, help="folder for contact sheets and GIFs")
    p.add_argument("--stage", action="append", default=[], help="a capture of the game to preview over (repeatable)")
    a = p.parse_args()
    cfg = json.loads(MANIFEST.read_text())
    wcfg = json.loads(WEAPON_MANIFEST.read_text())
    assert tuple(wcfg["screen"]) == SCREEN and wcfg["columns"] == COLUMNS
    window = cfg["window"]
    cut = round(255 * wcfg["alpha_cut"])

    # The sword kit's hand and sleeve, as tools/make_weapon_view.py finds them.
    ref = wcfg["shared_colours"]
    kit_gates = ref["materials"]
    kit = Image.open(ROOT / ref["atlas"]).convert("RGBA")
    kit_frames = []
    for i in ref["cells"]:
        x, y = (i % COLUMNS) * SCREEN[0], (i // COLUMNS) * SCREEN[1]
        kit_frames.append(mw.cut_alpha(kit.crop((x, y, x + SCREEN[0], y + SCREEN[1])), cut))
    kit_means = mw.core_means(kit_frames, kit_gates)
    kit_entries = []
    for spec in ref["palette_entries"].values():
        counts: dict = {}
        for px in kit_frames:
            for r, g, b, al in px:
                if al == 255 and mw.is_core(mw.oklab((r, g, b)), spec):
                    counts[(r, g, b)] = counts.get((r, g, b), 0) + 1
        kit_entries += sorted(mw.find_palette(counts, spec["count"], wcfg["palette_weight_power"]))

    # The hands: cut, tidied, both sheets together from here on.
    names = {side: [f["name"] for f in cfg["hands"][side]["frames"]] for side in SIDES}
    assert names["left"] == names["right"], "both hands list the same poses in the same order"
    assert names["left"][0] == "idle", "cell 0 is the hand at rest, named idle"
    pixels: dict = {}
    for side in SIDES:
        print(f"{side} hand: {len(names[side])} frames")
        for f in cfg["hands"][side]["frames"]:
            px = mw.cut_alpha(window_of(f["source"], window), cut)
            dropped, holes = tidy(px, cfg["keep_pieces_px"], cfg["pinhole_px"])
            if dropped or holes:
                print(f"  {f['name']}: dropped {dropped} stray pixel(s), filled {holes} pinhole(s)")
            pixels[(side, f["name"])] = px

    # Shared colours: our skin and iron onto the kit's hand and sleeve.
    gates = {k: v for k, v in cfg["materials"].items() if k != "about"}
    ours = mw.core_means(list(pixels.values()), gates)
    for k, (n, (L, A, B)) in ours.items():
        print(f"  our {k}: {n} px, Oklab {L:.3f} {A:+.3f} {B:+.3f}")
    colour, moves = mw.shared_colour_map(ours, kit_means, gates)
    for k, (L0, L1, (da, db)) in moves.items():
        print(f"  {k}: L {L0:.3f} -> {L1:.3f}, a {da:+.3f}, b {db:+.3f}")
    mapped: dict = {}
    for px in pixels.values():
        for j, (r, g, b, al) in enumerate(px):
            if al == 255:
                if (r, g, b) not in mapped:
                    mapped[(r, g, b)] = colour((r, g, b))
                px[j] = mapped[(r, g, b)] + (255,)

    # One palette for every hand frame, the kit's hand and sleeve colours in it.
    counts: dict = {}
    for px in pixels.values():
        for r, g, b, al in px:
            if al == 255:
                counts[(r, g, b)] = counts.get((r, g, b), 0) + 1
    centres = mw.find_palette(counts, wcfg["palette_size"], wcfg["palette_weight_power"], kit_entries)
    palette_rgb = sorted({mw.srgb(c) for c in centres}, key=lambda c: mw.oklab(c)[0])
    palette_lab = [mw.oklab(c) for c in palette_rgb]
    pools = {k: [i for i, lab in enumerate(palette_lab) if mw.is_core(lab, g)] for k, g in kit_gates.items()}
    nearest: dict = {}
    for rgb in counts:
        lab = mw.oklab(rgb)
        pool = next((pools[k] for k, g in kit_gates.items() if pools[k] and mw.is_core(lab, g)), range(len(palette_lab)))
        nearest[rgb] = palette_rgb[min(pool, key=lambda i: mw.dist2(lab, palette_lab[i]))]
    for key, px in pixels.items():
        pixels[key] = [nearest[(r, g, b)] + (255,) if al == 255 else (0, 0, 0, 0) for r, g, b, al in px]
    after = mw.distances(mw.core_means(list(pixels.values()), kit_gates), kit_means)
    print(f"  palette: {len(palette_rgb)} colours; " + ", ".join(f"{k} {d:.3f} from the kit's" for k, d in after.items()))

    art: dict = {}
    for side in SIDES:
        frames = [Image.frombytes("RGBA", SCREEN, bytes(v for p in pixels[(side, n)] for v in p)) for n in names[side]]
        save(atlas(frames), cfg["hands"][side]["atlas"])
        art[side] = {n: np.asarray(im, dtype=np.float32) for n, im in zip(names[side], frames)}

    # The effects.
    fx = cfg["fx"]
    for layer, key in (("left_fx", "left"), ("right_fx", "right"), ("sparks", "sparks")):
        spec = cfg["effects"][key]
        names[layer] = [f["name"] for f in spec["frames"]]
        frames = [encode(fx_light(f, window, fx["gain"], fx["floor"])) for f in spec["frames"]]
        save(atlas(frames), spec["atlas"])
        art[layer] = {n: decode(im) for n, im in zip(names[layer], frames)}

    # Attacks and overlays: in time, and as the game's tables.
    for seq in cfg["attacks"]:
        contact, total = check(seq, names, wcfg["timing"])
        print(f"  {seq['name']}: contact at {contact} ms, over at {total} ms")
        for line in tables(seq, names):
            print(f"    {line}")
    for seq in cfg["overlays"]:
        _, total = check(seq, names, None)
        print(f"  {seq['name']} (overlay): {total} ms")
        for line in tables(seq, names):
            print(f"    {line}")

    if a.previews:
        previews(cfg, art, names, palette_rgb, a.previews, a.stage)


if __name__ == "__main__":
    main()
