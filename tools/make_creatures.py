#!/usr/bin/env python3
"""Pack the creature kits' sprite atlases for the game.

Reads each kit's animation manifest (run tools/extract_asset_kits.py first)
and its four 256 px direction atlases (the kit's masters), and writes:

    crates/zrpg/assets/creatures/<name>.png   one sheet per creature
    crates/zrpg/src/sheets.rs                 the clip table (generated)

A sheet is 6 columns (frames) x 16 rows of 256 x 160 cells: the four views
(front, back, left, right), each with its four actions in the kit's atlas row
order (locomotion first, then the three attacks). Each cell is the kit's
256 px master frame, copied byte for byte, with the empty band above every
pose and the margin below the feet trimmed away, so the shared ground pivot
(128, 232) lands on the cell's bottom edge; nothing is redrawn, mirrored or
re-fitted. The masters are close to the size a creature one cell ahead takes
on screen; the game makes the smaller sizes itself (mip levels), so nothing
is ever enlarged much.

Each sheet is also measured (`measure`), so the game can stand a creature on
the floor and keep all of it under whatever is overhead: the clear rows left
under its feet, and how tall its paint ever stands above them, over every
frame of every view, in all and in bands out from the pivot's column.

The sheets are embedded in the game, and they are most of its download: a
painted RGBA sheet is 1.6 to 4.2 MiB of PNG that no further compression
shrinks. So each is written as a 256-colour indexed PNG, its palette
carrying alpha (PLTE and tRNS; the game decodes it to the same RGBA
picture), which is about a quarter of the size (`indexed`). The palette is
each sheet's own, fitted to its colours and alphas together, with no
dither: a creature is drawn alpha-masked at one half, and no pixel changes
side of that mask, so every silhouette is exactly as the kit drew it; within
it, a colour moves by 4 or 5 levels of 255 on average.

`--check` writes nothing: it fails if the sheets or sheets.rs in the tree are
not what this would write.

Requires Pillow.
"""
from __future__ import annotations

import io
import json
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
KITS = ROOT / "art/kits"
OUT = ROOT / "crates/zrpg/assets/creatures"
RUST = ROOT / "crates/zrpg/src/sheets.rs"

VIEWS = ["front", "back", "left", "right"]
CELL = 256
# The rows of a master frame that are kept: no kit poses above TOP, and the
# feet stand on the pivot.
TOP = 72
FRAMES = 6
PIVOT = [128, 232]
# A sheet's palette, and the alpha the game's mask cuts at (0.5).
COLOURS = 256
MASK = 128
# A sheet's paint is measured in bands this many pixels wide, out from the
# pivot's column to the cell's side.
BAND = 4
BANDS = CELL // 2 // BAND

# name -> (manifest, EnemyKind variant, standing height in world units).
# A wall is 1.0 (2 m); the zombie stands 0.95.
CREATURES = {
    "undead": ("undead-four-direction-v1/art/extracted/manifest.json", "Undead", 0.95),
    "skeleton_warrior": ("skeleton-warrior-v1/manifest.json", "SkeletonWarrior", 0.92),
    "mummy": ("mummy-v1/extracted/manifest.json", "Mummy", 0.95),
    # A separate character from the mummy above, not a replacement.
    "royal_mummy": ("royal-mummy-v1/extracted/manifest.json", "RoyalMummy", 1.0),
    "ember_skeleton": ("ember-skeleton-v1/frames/manifest.json", "EmberSkeleton", 0.92),
    # Hovering: the pivot marks its lowest tendrils, not a foot.
    "wraith": ("wraith-v1/extracted/manifest.json", "Wraith", 1.05),
    "skeleton_knight": ("skeleton-knight-v1/manifest.json", "SkeletonKnight", 0.98),
    "inner_demon": ("inner-demon-v1/extracted/manifest.json", "InnerDemon", 0.95),
    "demon_knight": ("demon-knight-v1/manifest.json", "DemonKnight", 1.12),
}


def load(name, manifest_path):
    path = KITS / manifest_path
    m = json.loads(path.read_text())
    base = path.parent
    assert m["master_size"] == [CELL, CELL], name
    frames = m["frames"]

    # Actions in atlas row order, taken from where their frames sit.
    rows = {}
    for f in frames.values():
        assert f["pivot256"] == PIVOT, f"{name}: unexpected pivot"
        rows.setdefault(f["action"], f["rect256"][1] // CELL)
    actions = sorted(rows, key=rows.get)
    assert len(actions) == 4, f"{name}: expected four actions"

    height = PIVOT[1] - TOP
    sheet = Image.new("RGBA", (CELL * FRAMES, height * len(VIEWS) * len(actions)))
    atlases = {}
    for v, view in enumerate(VIEWS):
        for a, action in enumerate(actions):
            anim = m["animations"][f"{view}_{action}"]
            assert len(anim["frames"]) == FRAMES, f"{name}: {view}_{action}"
            for i, key in enumerate(anim["frames"]):
                f = frames[key]
                assert f["view"] == view and f["action"] == action
                atlas = atlases.setdefault(f["atlas256"], Image.open(base / f["atlas256"]).convert("RGBA"))
                x, y, w, h = f["rect256"]
                assert (w, h) == (CELL, CELL)
                cell = atlas.crop((x, y, x + w, y + h))
                # The kit says its atlas tiles match the standalone frames.
                alone = Image.open(base / f["master"]).convert("RGBA")
                assert cell.tobytes() == alone.tobytes(), f"{name}: {key} atlas mismatch"
                # Trimming must lose nothing: the bands cut away are empty.
                alpha = cell.getchannel("A")
                assert alpha.crop((0, 0, CELL, TOP)).getbbox() is None, f"{name}: {key} reaches above the kept rows"
                assert alpha.crop((0, PIVOT[1], CELL, CELL)).getbbox() is None, f"{name}: {key} reaches below the feet"
                sheet.paste(cell.crop((0, TOP, CELL, PIVOT[1])), (i * CELL, (v * len(actions) + a) * height))

    clips = []
    for action in actions:
        # Timing must agree across views to share one clip per action.
        anims = [m["animations"][f"{view}_{action}"] for view in VIEWS]
        fps = {a["fps"] for a in anims}
        loop = {a["loop"] for a in anims}
        hits = {tuple(a["suggested_hit_frames_zero_based"]) for a in anims}
        assert len(fps) == len(loop) == len(hits) == 1, f"{name}: {action} differs by view"
        hit = hits.pop()
        assert len(hit) <= 1
        clips.append((action, fps.pop(), loop.pop(), hit[0] if hit else None))
    assert clips[0][2] and not any(c[2] for c in clips[1:]), f"{name}: locomotion first"

    # Standing body height: front walk frame 0, from the kit's alpha bounds.
    _, top, _, bottom = frames[m["animations"][f"front_{actions[0]}"]["frames"][0]]["alpha_bounds256"]
    body_px = bottom - top
    return sheet, clips, body_px


def measure(name, sheet):
    """How `sheet`'s paint (what the game's mask keeps) stands in its cells:
    `feet`, the clear rows between the feet and the cell's bottom edge (the
    kits draw the soles a pixel or three above their pivot; this is the gap
    most of the locomotion frames have, the smaller of two as common); `top`,
    the tallest the paint stands above the feet in any frame of any view; and
    `tops`, the same for each band of `BAND` pixels out from the pivot's
    column (both sides together)."""
    height = PIVOT[1] - TOP
    paint = sheet.getchannel("A").point(lambda a: 255 if a >= MASK else 0)
    gaps = Counter()
    tops = [0] * BANDS
    for r in range(sheet.height // height):
        for f in range(FRAMES):
            cell = paint.crop((f * CELL, r * height, (f + 1) * CELL, (r + 1) * height))
            box = cell.getbbox()
            assert box is not None, f"{name}: an empty frame"
            if r % 4 == 0:
                gaps[height - box[3]] += 1
            for b in range(BANDS):
                for x in (PIVOT[0] - (b + 1) * BAND, PIVOT[0] + b * BAND):
                    strip = cell.crop((x, 0, x + BAND, height)).getbbox()
                    if strip is not None:
                        tops[b] = max(tops[b], height - strip[1])
    feet = min(gaps, key=lambda g: (-gaps[g], g))
    tops = [max(t - feet, 0) for t in tops]
    return feet, max(tops), tops


def indexed(name, sheet):
    """`sheet` (RGBA) as a `COLOURS`-colour indexed picture with alpha in
    its palette: Pillow's octree quantiser over colour and alpha together,
    no dither (a dithered sprite crawls as it animates). Checked: every
    pixel stays on its side of the game's alpha mask, so nothing drawn
    appears or disappears, and no pixel that showed turns clear."""
    out = sheet.quantize(COLOURS, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)
    assert out.mode == "P" and out.palette.mode == "RGBA", name
    cut = lambda im: im.getchannel("A").point(lambda a: 255 if a >= MASK else 0).tobytes()  # noqa: E731
    assert cut(out.convert("RGBA")) == cut(sheet), f"{name}: the palette moved the silhouette"
    return out


def rust_clip(action, fps, hit):
    hit = "None" if hit is None else f"Some({hit})"
    return f'Clip {{ name: "{action}", fps: {fps:.1f}, hit: {hit} }}'


def main():
    check = "--check" in sys.argv[1:]
    stale = []
    OUT.mkdir(parents=True, exist_ok=True)
    consts = []
    arms = []
    for name, (manifest, kind, height) in CREATURES.items():
        sheet, clips, body_px = load(name, manifest)
        feet, top, tops = measure(name, sheet)
        png = io.BytesIO()
        indexed(name, sheet).save(png, format="PNG", optimize=True)
        if not check:
            (OUT / f"{name}.png").write_bytes(png.getvalue())
        elif (OUT / f"{name}.png").read_bytes() != png.getvalue():
            stale.append(f"{name}.png")
        const = name.upper()
        locomotion, attacks = clips[0], clips[1:]
        consts.append(
            f"""/// From `art/kits/{manifest}`.
pub const {const}: Sheet = Sheet {{
    png: include_bytes!("../assets/creatures/{name}.png"),
    height: {height},
    body_px: {body_px:.1f},
    feet_px: {feet:.1f},
    top_px: {top:.1f},
    tops_px: {tops},
    locomotion: {rust_clip(locomotion[0], locomotion[1], None)},
    attacks: [
{"".join(f"        {rust_clip(a, f, h)},{chr(10)}" for a, f, _, h in attacks)}    ],
}};
"""
        )
        arms.append(f"        EnemyKind::{kind} => Some(&{const}),")
        print(f"{name}: {[c[0] for c in clips]}, body {body_px:.0f} px, feet {feet} px up, top {top} px")

    rust = (
        f"""//! Creature sprite sheets. Generated by `tools/make_creatures.py` from the
//! creature kits' manifests in `art/kits`; do not edit.

use zrpg_core::EnemyKind;

use crate::enemies::{{Clip, Sheet}};

{chr(10).join(consts)}
/// The animated sheet for a kind, if it has one (the zombie is a still).
pub fn sheet(kind: EnemyKind) -> Option<&'static Sheet> {{
    match kind {{
{chr(10).join(arms)}
        _ => None,
    }}
}}
"""
    )
    # Keep the generated Rust as `cargo fmt` would have it, if rustfmt is
    # installed (it is with any Rust toolchain).
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / RUST.name
        out.write_text(rust)
        if shutil.which("rustfmt"):
            subprocess.run(["rustfmt", "--edition", "2024", str(out)], check=True)
        rust = out.read_text()
    if not check:
        RUST.write_text(rust)
    elif RUST.read_text() != rust:
        stale.append(RUST.name)
    if stale:
        sys.exit(f"not as this would write them: {', '.join(stale)}")


if __name__ == "__main__":
    main()
