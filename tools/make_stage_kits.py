#!/usr/bin/env python3
"""Give each of the six dungeon stages its own painted kit: pick the files,
derive the few composites the dungeon needs, and write the table the game
embeds.

    python3 tools/make_stage_kits.py

Run tools/extract_dreamscape_assets.py first (the kits live, extracted, under
art/kits). For each stage, in Theme::ALL order, it takes that kit's four
128 px base-colour textures (wall, ground, structure, detail: the
theme-manifest's low-memory bindings, i.e. the tiling *_repeat_* files for
wall and ground), and writes:

    crates/zrpg/assets/stages/<id>/<role>.png   the kit's textures, unchanged
                                                (a kit already in the dream pool
                                                is checked identical and reused)
    crates/zrpg/assets/stages/<id>/arch.png     the stairs' arch: the kit's wall
                                                with a dark arched opening, ringed
                                                by the kit's structure surface
    crates/zrpg/assets/stages/foliage/*.png     64 px vines and fern, alpha cut at 0.5
    crates/zrpg/assets/stages/volcanic-wildlands/vent.png
                                                the ember deep's lava vents: the
                                                kit's original ground, unchanged
                                                (a bounded surface, as its
                                                material manifest asks of a
                                                one-off patch)
    crates/zrpg/src/stage_kits.rs               the table (generated; do not edit)

and prints, per stage, which band of which texture the trims use (with the
structure texture's wrap ratio: how much worse its left and right edges meet
than its neighbouring pixels do), and brightness gains that would bring each
surface to today's levels.

Diffuse art only: no normal, ORM, height or emission maps are derived from
the kits' colours (the kit contract). The output is deterministic: a second
run changes nothing. Requires NumPy and Pillow.
"""
from __future__ import annotations

import filecmp
import json
import math
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from make_patchwork import KIT, POOL, ROLES  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates/zrpg/assets"
OUT = ASSETS / "stages"
RUST = ROOT / "crates/zrpg/src/stage_kits.rs"

# Theme::ALL order: Crypt, Catacombs, Tombs, EmberDeep, Haunted, FallenKeep.
STAGES = [
    ("Crypt", "crypt-catacombs"),
    ("Catacombs", "bone-cavern"),
    ("Tombs", "desert-life-sanctuary"),
    ("EmberDeep", "volcanic-wildlands"),
    ("Haunted", "gothic-night-castle"),
    ("FallenKeep", "armory"),
]
UV_MODES = {"wall": "tile_repeat_2m", "ground": "tile_repeat_2m", "structure": "panel_clamp_0_1", "detail": "panel_clamp_0_1"}
SIZE = 128
# A trim's profile covers this much of a texture's height (level.rs add_trim).
TRIM_SPAN = 0.17
# A structure band whose left and right edges meet worse than this (relative
# to how its neighbouring pixels differ) would show a seam on every cell.
WRAP_LIMIT = 1.2
# Mean linear luminance of today's env set, which the stage surfaces should
# roughly keep (gain = sqrt(target / kit), clamped).
TARGETS = {"wall": 0.157, "ground": 0.112, "trim": 0.185, "ceiling": 0.071, "stairs": 0.170}
# The lava vents' rock: a kit and the slot whose original (bounded, not
# tiling) 128 px surface they show.
VENT = ("volcanic-wildlands", "ground")


def load(path: Path) -> np.ndarray:
    return np.asarray(Image.open(path).convert("RGB"), dtype=np.float64)


def linear(a: np.ndarray) -> np.ndarray:
    c = a / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def luminance(a: np.ndarray) -> float:
    return float((linear(a) @ [0.2126, 0.7152, 0.0722]).mean())


def luma(a: np.ndarray) -> np.ndarray:
    return a @ [0.299, 0.587, 0.114]


def save_png(image: Image.Image, path: Path) -> None:
    """Write only when the pixels differ, so a second run leaves the files
    (and git) untouched."""
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        old = Image.open(path)
        if old.mode == image.mode and old.size == image.size and old.tobytes() == image.tobytes():
            return
    image.save(path, optimize=True)


def arch(wall: np.ndarray, struct: np.ndarray) -> np.ndarray:
    """The stairs' arch, one 128 px tile: a dark arched opening in the wall,
    ringed by the structure surface wrapped round it, three repeats from foot
    to foot, with dark voussoir joints over the top."""
    s = SIZE
    yy, xx = np.mgrid[0:s, 0:s] + 0.5
    cx, spring, radius, ring_w = 64.0, 60.0, 40.0, 12.0
    d = np.hypot(xx - cx, yy - spring)
    inside = (np.abs(xx - cx) < radius) & ((yy > spring) | (d < radius))
    outer = (np.abs(xx - cx) < radius + ring_w) & ((yy > spring) | (d < radius + ring_w))
    ring = outer & ~inside
    out = wall.copy()
    # The opening: the wall's darkest tone, falling toward black in the middle
    # and toward the floor.
    dark = np.percentile(wall.reshape(-1, 3), 5, axis=0)
    depth = (1 - np.abs(xx - cx) / radius) * 0.6 + yy / s * 0.4
    out[inside] = (dark * 0.45 * (1 - depth[..., None] * 0.9))[inside]
    # The ring: u runs along the arch from foot to foot, v across the ring.
    ang = np.arctan2(yy - spring, xx - cx)
    across = np.where(yy > spring, (np.abs(xx - cx) - radius) / ring_w, (d - radius) / ring_w)
    arc_top = math.pi * radius
    leg = s - spring
    along = np.where(
        yy > spring,
        np.where(xx < cx, s - yy, leg + arc_top + (yy - spring)),
        leg + (ang + math.pi) * radius,
    )
    total = 2 * leg + arc_top
    u = np.clip((along / total) * 3.0 % 1.0, 0, 0.999)
    v = np.clip(across, 0, 0.999)
    ring_px = struct[(v * s).astype(int), (u * s).astype(int)]
    # The ring stays at least 1.2 times as bright as the wall around it.
    k = max(1.0, 1.2 * luma(wall).mean() / max(luma(ring_px[ring]).mean(), 1.0))
    out[ring] = np.minimum(ring_px[ring] * k, 255)
    joint = ring & (yy <= spring) & (np.abs(np.sin(ang * 4.5)) < 0.12)
    out[joint] = dark
    return np.clip(np.round(out), 0, 255).astype(np.uint8)


def best_band(a: np.ndarray) -> tuple[float, float]:
    """The TRIM_SPAN-high window of a texture whose left and right columns
    meet best (lowest wrap ratio), the busiest window breaking ties. Returns
    (band, ratio): band is the window's bottom V, as the trims read it."""
    l = luma(a)
    win = round(TRIM_SPAN * SIZE)
    best = None
    for top in range(0, SIZE - win + 1):
        rows = l[top : top + win]
        seam = np.abs(rows[:, 0] - rows[:, -1]).mean()
        inner = np.abs(np.diff(rows, axis=1)).mean()
        ratio = seam / max(inner, 1e-6)
        energy = np.abs(np.diff(rows, axis=0)).mean() + inner
        key = (round(ratio, 3), -energy)
        if best is None or key < best[0]:
            best = (key, top, ratio)
    _, top, ratio = best
    return (top + win) / SIZE, ratio


def busiest_band(a: np.ndarray) -> float:
    """A tiling wall's most textured TRIM_SPAN window (any window wraps)."""
    l = luma(a)
    win = round(TRIM_SPAN * SIZE)
    energy = [np.abs(np.diff(l[t : t + win], axis=0)).mean() + np.abs(np.diff(l[t : t + win], axis=1)).mean() for t in range(0, SIZE - win + 1)]
    top = int(np.argmax(energy))
    return (top + win) / SIZE


def foliage() -> None:
    for name in ["fern", "vines"]:
        im = Image.open(ASSETS / f"ruins/{name}.png").convert("RGBA")
        small = im.resize((64, 64), Image.BOX)
        r, g, b, a = small.split()
        a = a.point(lambda x: 255 if x >= 128 else 0)
        save_png(Image.merge("RGBA", (r, g, b, a)), OUT / f"foliage/{name}.png")


def vent() -> None:
    """Copy the vents' rock, checking the manifest calls it a bounded span:
    a one-off patch, which is how the vents use it."""
    kid, slot = VENT
    manifest = json.loads((KIT / f"themes/{kid}/material_manifest.json").read_text())
    material = next(m for m in manifest["materials"] if m["slot"] == slot)
    assert material["repeat_classification"] == "bounded_span_original_not_seamless", (kid, slot)
    assert material["colorspace"] == "sRGB", (kid, slot)
    src = KIT / f"themes/{kid}" / material["files"]["128"]
    with Image.open(src) as im:
        assert im.size == (SIZE, SIZE), (kid, slot, im.size)
    dst = OUT / f"{kid}/vent.png"
    if not (dst.exists() and filecmp.cmp(src, dst, shallow=False)):
        shutil.copyfile(src, dst)


def main() -> None:
    kits = []
    for theme, kid in STAGES:
        manifest = json.loads((KIT / f"themes/{kid}/theme-manifest.json").read_text())
        b = manifest["material_bindings"]
        files = {}
        for role in ROLES:
            m = b[role]
            assert m["uv_mode"] == UV_MODES[role], (kid, role, m["uv_mode"])
            assert m["color_space"] == "sRGB", (kid, role)
            path = KIT / m["low_memory_basecolor"]
            with Image.open(path) as im:
                assert im.size == (SIZE, SIZE), (kid, role, im.size)
            files[role] = path
        pooled = kid in POOL
        if pooled:
            # Already embedded for the dreams: the very same files, reused.
            for role in ROLES:
                same = ASSETS / f"dream/themes/{kid}/{role}.png"
                assert filecmp.cmp(files[role], same, shallow=False), f"{kid}/{role} differs from the dream pool's copy"
        else:
            for role in ROLES:
                dst = OUT / f"{kid}/{role}.png"
                dst.parent.mkdir(parents=True, exist_ok=True)
                if not (dst.exists() and filecmp.cmp(files[role], dst, shallow=False)):
                    shutil.copyfile(files[role], dst)
        wall, ground, structure, detail = (load(files[r]) for r in ROLES)
        save_png(Image.fromarray(arch(wall, structure)), OUT / f"{kid}/arch.png")
        band, ratio = best_band(structure)
        from_wall = ratio > WRAP_LIMIT
        if from_wall:
            band = busiest_band(wall)
        kits.append((theme, kid, pooled, band, from_wall))
        trim_lum = luminance(wall if from_wall else structure)
        gains = {
            "wall": TARGETS["wall"] / luminance(wall),
            "ground": TARGETS["ground"] / luminance(ground),
            "structure": TARGETS["wall"] / luminance(structure),
            "detail": TARGETS["wall"] / luminance(detail),
            "trim": TARGETS["trim"] / trim_lum,
            "wall-as-ceiling": TARGETS["ceiling"] / luminance(wall),
            "structure-as-ceiling": TARGETS["ceiling"] / luminance(structure),
            "structure-as-stairs": TARGETS["stairs"] / luminance(structure),
        }
        trims = "wall band" if from_wall else "structure band"
        print(f"{theme:10s} {kid:22s} trims: {trims} at V {band:.3f} (structure wrap ratio {ratio:.2f})")
        print("    gains: " + ", ".join(f"{k} {min(2.0, max(0.6, math.sqrt(v))):.2f}" for k, v in gains.items()))
    foliage()
    vent()

    entries = []
    for theme, kid, pooled, band, from_wall in kits:
        if pooled:
            textures = f'pooled("{kid}")'
        else:
            textures = "[" + ", ".join(f'include_bytes!("../assets/stages/{kid}/{r}.png")' for r in ROLES) + "]"
        entries.append(
            f"""    // Theme::{theme}
    StageKit {{
        id: "{kid}",
        textures: {textures},
        arch: include_bytes!("../assets/stages/{kid}/arch.png"),
        trim_band: {band:.4f},
        trim_from_wall: {"true" if from_wall else "false"},
    }},
"""
        )
    source = f"""//! The dungeon stages' painted kits, one per Theme in Theme::ALL order.
//! Generated by tools/make_stage_kits.py from the Dreamscape theme kits;
//! do not edit. Diffuse art only: no normal, ORM, height or emission maps
//! are derived from the kits' colours.

use crate::dream_pool::THEMES;

/// A stage's kit: its four 128 px textures (wall, ground, structure,
/// detail), its stairs' arch, and where its trims read their band.
pub struct StageKit {{
    pub id: &'static str,
    pub textures: [&'static [u8]; 4],
    pub arch: &'static [u8],
    /// The bottom V of the band the trims show (they span TRIM_SPAN above it).
    pub trim_band: f32,
    /// The band comes from the wall texture: the structure's edges would
    /// meet with a seam on every cell.
    pub trim_from_wall: bool,
}}

/// A kit the dream pool already embeds: its textures, not a second copy.
const fn pooled(id: &str) -> [&'static [u8]; 4] {{
    let mut i = 0;
    while i < THEMES.len() {{
        if eq(THEMES[i].id, id) {{
            return THEMES[i].textures;
        }}
        i += 1;
    }}
    panic!("a pooled stage kit is missing from the dream pool");
}}

const fn eq(a: &str, b: &str) -> bool {{
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {{
        return false;
    }}
    let mut i = 0;
    while i < a.len() {{
        if a[i] != b[i] {{
            return false;
        }}
        i += 1;
    }}
    true
}}

pub const KITS: [StageKit; 6] = [
{"".join(entries)}];

/// Vines and fern for the stages, 64 px with hard alpha.
pub const FERN: &[u8] = include_bytes!("../assets/stages/foliage/fern.png");
pub const VINES: &[u8] = include_bytes!("../assets/stages/foliage/vines.png");

/// The ember deep's lava vents: the original {VENT[1]} of {VENT[0]} (128 px,
/// a bounded surface: it clamps).
pub const VENT: &[u8] = include_bytes!("../assets/stages/{VENT[0]}/vent.png");
"""
    formatted = subprocess.run(["rustfmt", "--edition", "2024", "--emit", "stdout"], input=source, capture_output=True, text=True, check=True).stdout
    if not RUST.exists() or RUST.read_text() != formatted:
        RUST.write_text(formatted)
    print(f"wrote {RUST.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
