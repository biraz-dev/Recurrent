#!/usr/bin/env python3
"""Build the dream floors: patchworks of rooms from contrasting Dreamscape
kits, joined by doorways.

Reads the extracted kit (run tools/extract_dreamscape_assets.py first):

    art/kits/dreamscape-modular-v1/Recurant_55_Theme_Kits_Essentials/
        common/geometry/geometry-manifest.json   module bounds, pivots, guides
        common/geometry/meshes/<module>.glb      the shared module meshes
        assembly-src/theme_recipes.py            each theme's floor, wall,
                                                 portal and props (read as
                                                 data, never run)
        themes/<theme>/theme-manifest.json       its four material bindings

and writes:

    crates/zrpg/assets/dream/patchwork/modules.bin   every module used, once
                                                     per material remap
    crates/zrpg/assets/dream/patchwork/floor_NN.bin  one floor: instances,
                                                     lights, each cell's theme
    crates/zrpg/assets/dream/themes/<theme>/*.png    four role textures (the
                                                     kit's 128 px variants)
    crates/zrpg/src/dream_pool.rs                    generated: the pool's
                                                     themes, looks and files
    crates/zrpg_core/src/dream/patchwork/floor_NN.map  walkable cells
    crates/zrpg_core/src/dream/patchwork.rs          generated: the maps

How a floor dreams:

1. Rooms from different kits, through ordinary doors: a chain of rooms, each
   from a theme unlike its neighbours, joined by short corridors with each
   room's own portal at its door.
2. Open to the sky: the rooms have no ceiling; the game draws a dream
   sky over them (`dream_sky.rs`). The ceilings are still laid for the
   checks below, where meeting one stands for meeting the sky. Each room
   is walled up past its kit's walls in its own surface, to a cornice over
   them and a coping against the sky (`backing_prims`), so the kits' ragged
   tops stand in the cornice's shade and every room meets the sky in one
   straight, built line.
3. Thresholds: every cell records its theme, so the game can blend haze and
   light as you cross from one to the next.
4. Strays: now and then one exhibit in a room is from another theme
   entirely, with its own materials.
5. A room that repeats: on longer floors, a room you passed comes back
   later, the same, but with one thing changed.
6. A different dream each run: FLOORS floors are built, all validated; the
   game picks among them by the run's seed.

The kit's contract (common/spec/COLLISION_AND_IMPORT.md) is kept as in
tools/make_dreamscape.py: metres, 2 m cells, 0.5 to game once; pivots and
sizes as authored (exhibits only ever shrunk to fit their pad); roles bound
by name; walkability from the layout, never triangles. Material overrides
follow the kit's own assembler: a bark, leaf, stone or water module takes
the role whose surface describes it best, and its UVs are rebound for the
new role (metric planar /2 for wall and ground). Structure and detail are
panels, each face island taking the whole texture, but only where the face
is near square: a long thin one (a rib, a plank, a rail) carries the
texture at the walls' scale instead, repeating along its length, because a
whole texture squeezed into a strip reads as a barcode (`panel_uv`; the
game repeats these roles' textures). No structure or detail triangle over
0.05 m2 is left with texels stretched more than 4:1 (`check_stretch`).

The kit's wall modules leave gaps (between planks, round a ragged cave
wall, over a short one), and a floor of pavers has open joints. So the
world is closed behind them: a backing of each room's wall surface behind
every wall, a strip of ground under it and of wall over it, and a tray of
ground under each cell of pavers (`backing_pieces`, `tray_prims`). Nothing
of this stands in a lane, and none of it is drawn in front of a module.

Every floor is checked before anything is written: the 1.2 m x 2.4 m lane
is clear of every collision guide on every walkable edge (doorways open),
edges are symmetric, every walkable cell is reachable from the start,
sentries stand on walkable cells; the backing's lines close round the open
cells (`check_backing`), and no ray from the eye in any walkable cell,
level or pitched to the top or bottom of the view, gets past the floors,
ceilings and backing to the clear colour behind the world (`check_sealed`).

Standard library only.
"""
from __future__ import annotations

import ast
import json
import math
import random
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from make_ruins import accessor, read_glb  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
KIT = ROOT / "art/kits/dreamscape-modular-v1/Recurant_55_Theme_Kits_Essentials"
GEO = KIT / "common/geometry"
ASSETS = ROOT / "crates/zrpg/assets/dream"
CORE = ROOT / "crates/zrpg_core/src/dream"

ROLES = ["wall", "ground", "structure", "detail"]
DIRS = {(0, -1): 1, (1, 0): 2, (0, 1): 4, (-1, 0): 8}  # N E S W bits
LANE_WIDTH = 1.2
LANE_HEADROOM = 2.4
# Room walls meet the coffered ceiling's underside here; shorter walls get a
# plain wall of the theme's own surface behind them.
CEILING_UNDERSIDE = 3.84
# That is its beams' underside; between them its slab is this high.
CEILING_SLAB = 4.0
# The most a wall may stand into its cell (half the cell less half the lane).
WALL_FRONT_LIMIT = 0.4
# A room's lamp hangs this high at most (m), and beside an exhibit taller
# than it, this far out from the exhibit's middle toward the room's.
LAMP_HEIGHT = 2.6
LAMP_OUT = 0.9
# Exhibits fit a pad this wide and stay under the ceiling.
PAD = 1.8
PROP_HEIGHT_LIMIT = 3.6
# Walls and grounds carry a texture every 2 m, and so do structure and
# detail faces too long and thin to take one whole (`panel_uv`): those
# stretched more than this one way than the other. (A panel 2.5 m by 1.2
# keeps its whole medallion, drawn tall.)
TEXTURE_METRES = 2.0
PANEL_STRETCH_LIMIT = 3.0
# No structure or detail triangle bigger than this (m2) may carry texels
# longer one way than the other by more than this (`check_stretch`).
STRETCH_AREA = 0.05
STRETCH_LIMIT = 4.0
# Behind every wall of an open cell, a backing of its room's wall surface
# stands this far behind the wall module's deepest point, from the floor to
# the ceiling's slab, closed over and under (`backing_prims`): whatever gap
# a module leaves shows more wall, never the clear colour behind the world.
BACKING_GAP = 0.02
# Under the open sky the backing is built up past the kit's walls into one
# wall of the room's own surface (`backing_prims`): a cornice stands out
# over the kit's walls, in front of every one of them (`WALL_FRONT_LIMIT`)
# and just over the tallest, so whatever ragged top a module has stands
# under it in its shade; over the cornice the wall rises, set back, to a
# coping that meets the sky in one straight, lit line. (m: how far the
# cornice stands into the room from the wall line, its underside and top;
# the wall's top; how far the coping stands out from the wall, how tall.)
CORNICE_OUT = 0.45
CORNICE_LOW = 3.9
CORNICE_HIGH = 4.25
WALL_TOP = 4.8
COPING_OUT = 0.12
COPING_TALL = 0.22
# Where the eye is in a dream (m; atmosphere.rs), and the rays `check_sealed`
# sends out from it: this many around, at each of these pitches (degrees;
# the view is 60 degrees tall).
EYE_HEIGHT = 1.5
SIGHT_TURNS = 48
SIGHT_PITCHES = (-30, -15, 0, 15, 30)

FLOORS = 12
SEED = 0x5EED_D2EA
# A floor drawing more triangles than this is drawn again: modest hardware
# first (the ruins are 39k, the sanctum 14k).
TRIANGLE_BUDGET = 45_000


class OverBudget(Exception):
    pass

# The pool: contrasting kits whose walls, doors and floors fit the grid.
POOL = [
    "mindglass-sanctum",
    "tatami-house",
    "sunflower-sanctuary",
    "lost-toy-world",
    "clockwork",
    "enchanted-forest",
    "embroidered-world",
    "aquatic-living-laboratory",
    "alabaster-temple",
    "golden-plains",
    "tavern-inn",
    "crypt-catacombs",
]
# Each theme's sky (`dream_sky.rs`), as it shows (sRGB): overhead, at the
# horizon (the rooms' haze: distance glows), and the light of the wheel in
# it. A wash of saturated colour falling to a pale glow, each room its own;
# the wheel's light is the room's one accent, across the wheel of hues from
# its sky (gold against teal, violet or blue; a cool aqua against red).
# The rooms' surfaces are graded into it (`make_dream_surfaces.py`).
SKIES = {
    "mindglass-sanctum": ([0.20, 0.09, 0.34], [0.80, 0.66, 0.84], [1.0, 0.76, 0.36]),
    "tatami-house": ([0.46, 0.17, 0.24], [0.94, 0.80, 0.68], [0.60, 0.95, 0.82]),
    "sunflower-sanctuary": ([0.13, 0.20, 0.52], [0.96, 0.86, 0.58], [1.0, 0.80, 0.30]),
    "lost-toy-world": ([0.62, 0.10, 0.22], [0.98, 0.72, 0.66], [0.52, 0.92, 1.0]),
    "clockwork": ([0.07, 0.08, 0.24], [0.76, 0.64, 0.48], [1.0, 0.68, 0.30]),
    "enchanted-forest": ([0.05, 0.22, 0.24], [0.74, 0.86, 0.70], [1.0, 0.84, 0.46]),
    "embroidered-world": ([0.10, 0.11, 0.44], [0.80, 0.82, 0.94], [1.0, 0.80, 0.40]),
    "aquatic-living-laboratory": ([0.04, 0.24, 0.30], [0.72, 0.92, 0.88], [1.0, 0.74, 0.30]),
    "alabaster-temple": ([0.62, 0.40, 0.26], [0.97, 0.92, 0.84], [0.52, 0.88, 0.96]),
    "golden-plains": ([0.66, 0.15, 0.10], [1.0, 0.80, 0.62], [0.58, 0.88, 1.0]),
    "tavern-inn": ([0.30, 0.10, 0.24], [0.94, 0.70, 0.44], [0.66, 0.88, 1.0]),
    "crypt-catacombs": ([0.10, 0.10, 0.16], [0.76, 0.74, 0.74], [1.0, 0.84, 0.52]),
}
# The toy world's own arch is a small prop with no passable opening; its
# showcase uses the timber gate, and so does this.
PORTAL_SWAP = {"toy_block_arch": "timber_post_beam_gate"}
# The laboratory's living tissue wall is a ragged curtain of thin folds
# whose texture runs down them in streaks: under the dream's cornice its
# rooms are walled in coursed stone, as the rest are.
WALL_SWAP = {"tissue_wall_2m": "masonry_wall_ashlar"}
CEILING = "ceiling_coffer_2m"
# Whether the rooms stand open to the sky: their ceilings are laid for the
# checks but left out of the floors as written.
OPEN_SKY = True
BACKER = "masonry_wall_2x4"

# Room templates: rows of cells, '.' walkable, 'p' an exhibit pad (blocked,
# open to the eye), 'e' walkable where a sentry may stand. Every template
# has odd sides so its doors sit on a middle row or column.
ROOMS = {
    "gallery": ["p...p", ".....", "..e..", ".....", "p...p"],
    "hall": ["p.....p", "..p.p..", "...e...", "..p.p..", "p.....p"],
    "garden": [".p.p.", ".....", "p.p.p", "..e..", ".p.p."],
    "chapel": ["p.p", "...", ".e.", "...", "p.p"],
    "court": ["p.....p", ".......", "..p.p..", "...e...", "..p.p..", ".......", "p.....p"],
}
CORRIDOR = 2


def rot_y(deg):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [[c, 0, s], [0, 1, 0], [-s, 0, c]]


def apply(m, v):
    return [sum(m[i][k] * v[k] for k in range(3)) for i in range(3)]


def recipes():
    """The kit's theme recipes, read as data (the file is a list of add()
    calls of literals), so nothing from the kit is executed."""
    src = (KIT / "assembly-src/theme_recipes.py").read_text()
    out = {}
    for node in ast.walk(ast.parse(src)):
        if isinstance(node, ast.Call) and getattr(node.func, "id", "") == "add":
            a = [ast.literal_eval(x) for x in node.args]
            kw = {k.arg: ast.literal_eval(k.value) for k in node.keywords}
            out[kw.get("public", a[0])] = dict(
                title=a[1], family=a[2], floor=a[3], wall=a[4], portal=a[5], props=a[6].split()
            )
    return out


def role_remap(module_id, descriptions):
    """The kit assembler's rule: bark, leaf, stone and water modules take
    the non-ground role whose surface description fits them best (leaves
    only ever the detail role)."""
    kind = None
    if any(k in module_id for k in ["tree", "trunk", "root_", "fallen_log"]):
        kind = "bark"
    elif any(k in module_id for k in ["fern", "broadleaf", "grass", "wheat", "cattail", "sunflower", "cactus"]):
        kind = "leaf"
    elif any(
        k in module_id
        for k in ["boulder", "rock_", "cave_", "crag", "cliff", "basalt", "standing_stone", "stalag"]
    ):
        kind = "stone"
    elif "water_surface" in module_id:
        kind = "water"
    keys = {
        "bark": ["bark", "timber", "wood", "root"],
        "leaf": ["leaf", "leaves", "fern", "grass", "foliage", "moss"],
        "stone": ["stone", "rock", "basalt", "mineral", "slate", "limestone", "masonry"],
        "water": ["water", "ripples", "ripple"],
    }
    mapping = {}
    if kind:
        score = {
            r: sum(k in d.lower() for k in keys[kind]) for r, d in descriptions.items() if r != "ground"
        }
        best = max(score, key=score.get)
        if score[best] > 0:
            for r in ["wall", "structure", "detail"]:
                if kind == "leaf" and r != "detail":
                    continue
                if r != best:
                    mapping[r] = best
    return mapping


def rebind_uv(prim, src, dst):
    """UVs for a primitive drawn in role `dst` (made for `src`): a wall or
    ground keeps its own, and one taken from another role is mapped as the
    kit's assembler does, metric planar by dominant normal, a texture every
    2 m; structure and detail go by `panel_uv`."""
    if dst in ("wall", "ground"):
        if src == dst:
            return list(prim["uv"])
        return planar_uv(prim["pos"], prim["nrm"])
    return panel_uv(prim)


def planar_uv(pos, nrm):
    """Metric planar UVs by each vertex's dominant normal: a texture every
    `TEXTURE_METRES`, as the kit maps its walls and grounds."""
    dims = [(2, 1), (0, 2), (0, 1)]
    out = []
    for p, n in zip(pos, nrm):
        axis = max(range(3), key=lambda a: abs(n[a]))
        a, b = dims[axis]
        out.append((p[a] / TEXTURE_METRES, p[b] / TEXTURE_METRES))
    return out


def uv_islands(idx, count):
    """Each UV island's triangles (by first index), islands being the
    vertices that triangles join, in the order they first appear."""
    parent = list(range(count))

    def find(a):
        while parent[a] != a:
            parent[a] = parent[parent[a]]
            a = parent[a]
        return a

    for t in range(0, len(idx), 3):
        a = find(idx[t])
        for b in idx[t + 1 : t + 3]:
            parent[find(b)] = a
    groups = {}
    for t in range(0, len(idx), 3):
        groups.setdefault(find(idx[t]), []).append(t)
    return list(groups.values())


def uv_frame(pos, uv, idx, t):
    """How a triangle's UVs lie on it: the metres that one unit of U and one
    of V span along it (as vectors), and its area; None where its UVs are
    degenerate."""
    a, b, c = idx[t : t + 3]
    e1 = [pos[b][k] - pos[a][k] for k in range(3)]
    e2 = [pos[c][k] - pos[a][k] for k in range(3)]
    t1 = (uv[b][0] - uv[a][0], uv[b][1] - uv[a][1])
    t2 = (uv[c][0] - uv[a][0], uv[c][1] - uv[a][1])
    det = t1[0] * t2[1] - t1[1] * t2[0]
    n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]
    area = 0.5 * math.sqrt(sum(x * x for x in n))
    if abs(det) < 1e-12 or area < 1e-12:
        return None
    du = [(e1[k] * t2[1] - e2[k] * t1[1]) / det for k in range(3)]
    dv = [(e2[k] * t1[0] - e1[k] * t2[0]) / det for k in range(3)]
    return du, dv, area


def stretch(frame):
    """How unevenly a triangle's texels lie on it (from its `uv_frame`): how
    many times longer they are along their longest direction than across
    it. 1 is square texels, whatever their size."""
    du, dv, _ = frame
    a = sum(x * x for x in du)
    c = sum(x * x for x in dv)
    b = sum(x * y for x, y in zip(du, dv))
    half, det = (a + c) / 2, a * c - b * b
    disc = math.sqrt(max(half * half - det, 0.0))
    return math.sqrt((half + disc) / max(half - disc, 1e-18))


def worst_stretch(pos, uv, idx, tris):
    """The worst `stretch` among those triangles over `STRETCH_AREA`; a
    triangle that big with no usable UVs counts as endlessly stretched."""
    worst = 1.0
    for t in tris:
        frame = uv_frame(pos, uv, idx, t)
        if frame:
            if frame[2] > STRETCH_AREA:
                worst = max(worst, stretch(frame))
        else:
            a, b, c = (pos[i] for i in idx[t : t + 3])
            e1 = [b[k] - a[k] for k in range(3)]
            e2 = [c[k] - a[k] for k in range(3)]
            n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]
            if 0.5 * math.sqrt(sum(x * x for x in n)) > STRETCH_AREA:
                return math.inf
    return worst


def panel_uv(prim):
    """UVs for structure and detail. The kit paints these as panels and maps
    each face (each UV island) onto the whole texture: right for a face
    near square, but a long thin one (a rib, a plank, a rail) gets the
    texture squeezed into a strip and reads as a barcode. An island
    stretched more than `PANEL_STRETCH_LIMIT` keeps its aspect instead: one
    scale for U and V, the walls' (a texture every 2 m), so its long side
    repeats; it lies where a planar projection along its own U and V would
    put it, so faces side by side carry on one texture. The texture's V
    runs along such a strip: the kit maps V up a post and U along a beam,
    but these textures' grain (canes, planks, bars, mullions) runs along
    V, and across a beam it reads as a ladder, so a strip that runs along
    U takes the texture a quarter turn round. A face the kit
    mapped askew (a tapering sliver onto the whole square) is still
    stretched after that, past `STRETCH_LIMIT`: it is laid flat, at that
    same scale, its U kept the way it ran. An island with no usable UVs is
    projected as a wall is."""
    pos, nrm, uv, idx = prim["pos"], prim["nrm"], prim["uv"], prim["idx"]
    out = list(uv)
    for tris in uv_islands(idx, len(pos)):
        verts = sorted({v for t in tris for v in idx[t : t + 3]})
        frames = [(t, f) for t in tris if (f := uv_frame(pos, uv, idx, t))]
        if not frames:
            flat = planar_uv([pos[v] for v in verts], [nrm[v] for v in verts])
            for v, p in zip(verts, flat):
                out[v] = p
            continue
        area = sum(f[2] for _, f in frames)
        # Metres per unit of U and of V, and their directions, by area.
        mu = sum(math.sqrt(sum(x * x for x in f[0])) * f[2] for _, f in frames) / area
        mv = sum(math.sqrt(sum(x * x for x in f[1])) * f[2] for _, f in frames) / area
        axes = []
        for k in (0, 1):
            d = [sum(f[k][i] * f[2] for _, f in frames) for i in range(3)]
            length = math.sqrt(sum(x * x for x in d)) or 1.0
            axes.append([x / length for x in d])
        if max(mu, mv) > PANEL_STRETCH_LIMIT * min(mu, mv):
            u0 = min(uv[v][0] for v in verts)
            v0 = min(uv[v][1] for v in verts)
            t, (du, dv, _) = frames[0]
            a = idx[t]
            corner = [pos[a][k] + du[k] * (u0 - uv[a][0]) + dv[k] * (v0 - uv[a][1]) for k in range(3)]
            off = [sum(corner[k] * axis[k] for k in range(3)) for axis in axes]
            long_u = mu * (max(uv[v][0] for v in verts) - u0) > mv * (max(uv[v][1] for v in verts) - v0)
            for v in verts:
                # Metres along the island's U and V, in textures.
                along_u = (off[0] + (uv[v][0] - u0) * mu) / TEXTURE_METRES
                along_v = (off[1] + (uv[v][1] - v0) * mv) / TEXTURE_METRES
                out[v] = (along_v, -along_u) if long_u else (along_u, along_v)
        if worst_stretch(pos, out, idx, tris) > STRETCH_LIMIT:
            # Laid flat: U as it ran, V square to it, the way V ran.
            u_axis, v_axis = axes
            lean = sum(a * b for a, b in zip(u_axis, v_axis))
            v_axis = [b - lean * a for a, b in zip(u_axis, v_axis)]
            length = math.sqrt(sum(x * x for x in v_axis))
            if length < 1e-6:
                flat = planar_uv([pos[v] for v in verts], [nrm[v] for v in verts])
            else:
                v_axis = [x / length for x in v_axis]
                flat = [
                    tuple(sum(pos[v][k] * axis[k] for k in range(3)) / TEXTURE_METRES for axis in (u_axis, v_axis))
                    for v in verts
                ]
            for v, p in zip(verts, flat):
                out[v] = p
    return out


def check_stretch(module_id, role, pos, uv, idx):
    """No structure or detail triangle over `STRETCH_AREA` carries texels
    stretched past `STRETCH_LIMIT`: no texture squeezed into a strip."""
    if role not in ("structure", "detail"):
        return
    worst = worst_stretch(pos, uv, idx, range(0, len(idx), 3))
    assert worst <= STRETCH_LIMIT, f"{module_id}: a {role} face's texture is stretched {worst:.1f}:1"


class Library:
    """Module meshes, each once per material remap, with roles applied; and
    the backings' pieces, made here (`backing`)."""

    def __init__(self, catalog):
        self.catalog = catalog
        self.raw = {}
        self.keys = []
        self.entries = {}

    def backing(self, shape):
        """The module id of a backing piece of `shape` (see `backing_prims`)."""
        module_id = "backing " + " ".join("-" if x is None else f"{x:+.3f}" for x in shape)
        if module_id not in self.raw:
            self.raw[module_id] = backing_prims(*shape)
        return module_id

    def tray(self, floor):
        """The module id of the tray under floor module `floor`, or None if
        that floor is whole (see `tray_prims`)."""
        prims = self.raw_prims(floor)
        top = 0.0
        for prim in prims:
            pos, idx = prim["pos"], prim["idx"]
            for t in range(0, len(idx), 3):
                a, b, c = (pos[i] for i in idx[t : t + 3])
                # Twice the triangle's area in plan, counter-clockwise from
                # above: positive where it faces up.
                top += max(0.0, (c[0] - a[0]) * (b[2] - a[2]) - (b[0] - a[0]) * (c[2] - a[2])) / 2
        if top > 4 - 1e-6:
            return None
        depth = -min(v[1] for prim in prims for v in prim["pos"])
        module_id = f"tray {depth:.3f}"
        if module_id not in self.raw:
            self.raw[module_id] = tray_prims(depth)
        return module_id

    def raw_prims(self, module_id):
        if module_id not in self.raw:
            gltf, binary = read_glb(GEO / self.catalog[module_id]["files"]["glb"])
            for node in gltf["nodes"]:
                assert not any(
                    k in node for k in ("matrix", "translation", "rotation", "scale")
                ), (module_id, "unbaked node transform")
            prims = []
            for mesh in gltf["meshes"]:
                for p in mesh["primitives"]:
                    assert p.get("mode", 4) == 4
                    role = gltf["materials"][p["material"]]["name"]
                    assert role in ROLES, (module_id, role)
                    prims.append(
                        dict(
                            role=role,
                            pos=accessor(gltf, binary, p["attributes"]["POSITION"]),
                            nrm=accessor(gltf, binary, p["attributes"]["NORMAL"]),
                            uv=accessor(gltf, binary, p["attributes"]["TEXCOORD_0"]),
                            idx=[i[0] for i in accessor(gltf, binary, p["indices"])],
                        )
                    )
            self.raw[module_id] = prims
        return self.raw[module_id]

    def entry(self, module_id, remap):
        key = (module_id, tuple(sorted(remap.items())))
        if key not in self.entries:
            self.entries[key] = len(self.keys)
            self.keys.append(key)
        return self.entries[key]

    def write(self, path):
        out = bytearray(b"ZRM1")
        out += struct.pack("<I", len(self.keys))
        for module_id, remap in self.keys:
            remap = dict(remap)
            prims = self.raw_prims(module_id)
            out += struct.pack("<I", len(prims))
            for p in prims:
                role = remap.get(p["role"], p["role"])
                uv = rebind_uv(p, p["role"], role)
                check_stretch(module_id, role, p["pos"], uv, p["idx"])
                assert max(p["idx"]) < 65536
                out += struct.pack("<II", ROLES.index(role), len(p["pos"]))
                for vs in (p["pos"], p["nrm"], uv):
                    for v in vs:
                        out += struct.pack(f"<{len(v)}f", *v)
                out += struct.pack("<I", len(p["idx"]))
                out += struct.pack(f"<{len(p['idx'])}H", *p["idx"])
                if len(p["idx"]) % 2:
                    out += b"\0\0"
        path.write_bytes(out)
        return len(out)


# Each wall direction (from its cell): its yaw, and which way along the wall
# its own +x runs, so that x along it, then out of the room, turn as a
# wall's module does.
WALL_YAW = {(0, 1): 0, (0, -1): 180, (-1, 0): -90, (1, 0): 90}
WALL_RIGHT = {(0, 1): (1, 0), (0, -1): (-1, 0), (-1, 0): (0, 1), (1, 0): (0, -1)}


def wall_line(x, z, dx, dz):
    """Where the wall on side (dx, dz) of cell (x, z) stands, in metres: the
    middle of the cell's edge."""
    return (2 * x + 1 + dx, 0, 2 * z + 1 + dz)


def course_quads(w0, w1, y0, y1, u0, u1, caps):
    """A course standing out from a wall, in its wall's space (as
    `backing_prims`): its face at `w0` (toward the room), back to `w1`,
    from `y0` to `y1`, along from `u0` to `u1`; its face, its underside,
    its top, and an end at each side `caps` says (left, right)."""
    quads = [
        ([(u1, y0, w0), (u0, y0, w0), (u0, y1, w0), (u1, y1, w0)], (0, 0, -1)),
        ([(u0, y0, w0), (u1, y0, w0), (u1, y0, w1), (u0, y0, w1)], (0, -1, 0)),
        ([(u1, y1, w0), (u0, y1, w0), (u0, y1, w1), (u1, y1, w1)], (0, 1, 0)),
    ]
    if caps[0]:
        quads.append(([(u0, y0, w0), (u0, y0, w1), (u0, y1, w1), (u0, y1, w0)], (-1, 0, 0)))
    if caps[1]:
        quads.append(([(u1, y0, w1), (u1, y0, w0), (u1, y1, w0), (u1, y1, w1)], (1, 0, 0)))
    return quads


def course_end(end, depth, ns, out, back):
    """How far a course standing `out` in front of the wall line and back
    to `back` runs on past its piece's end (`end`, as `backing_prims`
    takes it): flush along a straight wall; round a corner, the north or
    south wall's course covers the corner and the east or west wall's
    stops at it, so none overlap."""
    if end == 0:
        return 0.0
    if end > 0:  # a room's inside corner: the wall beside turns toward it
        return depth if ns else -out
    return out if ns else -back  # the wall turns in, beside an opening


def backing_prims(depth, end_left, end_right, cap_left, cap_right, step_left, step_right, ns=0.0):
    """A backing piece, in its wall's space (x along it, -1 to 1; y up; z
    away from the room, the wall line at 0): the backing at `depth`, from
    the floor up, run on (or cut short) at each end by `end_*`; the strip
    under, from the wall line back to it, run on by `cap_*`; and at an end
    where the backing next to it stands shallower (at depth `step_*`), the
    step between them. Every face turns toward the room. The strip under
    takes the room's ground; the rest, its wall.

    Under a ceiling (`OPEN_SKY` off) the backing stops at the ceiling's
    slab with a strip over to the wall line; open to the sky it rises to
    `WALL_TOP`, with a cornice over the kit's walls and a coping on top
    (`course_quads`), their corners as `course_end` says (`ns`: whether
    the wall runs east to west, as a north or south wall does)."""
    h = WALL_TOP if OPEN_SKY else CEILING_SLAB
    x0, x1 = -1 - end_left, 1 + end_right
    c0, c1 = -1 - cap_left, 1 + cap_right
    # Corners counter-clockwise as seen from the room, and the normal.
    wall = [([(x1, 0, depth), (x0, 0, depth), (x0, h, depth), (x1, h, depth)], (0, 0, -1))]
    if OPEN_SKY:
        caps = (end_left != 0, end_right != 0)
        k0 = -1 - course_end(end_left, depth, ns, CORNICE_OUT, depth)
        k1 = 1 + course_end(end_right, depth, ns, CORNICE_OUT, depth)
        wall += course_quads(-CORNICE_OUT, depth, CORNICE_LOW, CORNICE_HIGH, k0, k1, caps)
        # The coping's ends: as the backing's, but the east or west wall's
        # stops short of the north or south wall's coping.
        q = COPING_OUT

        def coping_end(end):
            if end > 0:
                return end if ns else end - q
            if end < 0:
                return end + q if ns else end
            return 0.0

        u0, u1 = -1 - coping_end(end_left), 1 + coping_end(end_right)
        wall += course_quads(depth - q, depth, h - COPING_TALL, h, u0, u1, caps)
    else:
        wall.append(([(c0, h, 0), (c1, h, 0), (c1, h, depth), (c0, h, depth)], (0, -1, 0)))
    if step_left is not None:
        wall.append(([(-1, 0, depth), (-1, 0, step_left), (-1, h, step_left), (-1, h, depth)], (1, 0, 0)))
    if step_right is not None:
        wall.append(([(1, 0, step_right), (1, 0, depth), (1, h, depth), (1, h, step_right)], (-1, 0, 0)))
    ground = [([(c0, 0, 0), (c0, 0, depth), (c1, 0, depth), (c1, 0, 0)], (0, 1, 0))]
    prims = []
    for role, quads in (("wall", wall), ("ground", ground)):
        pos = [list(map(float, p)) for corners, _ in quads for p in corners]
        nrm = [list(map(float, n)) for _, n in quads for _ in range(4)]
        idx = [4 * q + i for q in range(len(quads)) for i in (0, 1, 2, 0, 2, 3)]
        prims.append(dict(role=role, pos=pos, nrm=nrm, uv=planar_uv(pos, nrm), idx=idx))
    return prims


def tray_prims(depth):
    """What lies under a floor of open joints (pavers, a centimetre apart:
    looking along a joint, you see between them): a tray of the room's
    ground, its bottom `depth` down, where the floor module's underside is,
    and a side at each edge of the cell, turned inward."""
    quads = [
        ([(-1, -depth, -1), (-1, -depth, 1), (1, -depth, 1), (1, -depth, -1)], (0, 1, 0)),
        ([(-1, -depth, 1), (-1, -depth, -1), (-1, 0, -1), (-1, 0, 1)], (1, 0, 0)),
        ([(1, -depth, -1), (1, -depth, 1), (1, 0, 1), (1, 0, -1)], (-1, 0, 0)),
        ([(-1, -depth, -1), (1, -depth, -1), (1, 0, -1), (-1, 0, -1)], (0, 0, 1)),
        ([(1, -depth, 1), (-1, -depth, 1), (-1, 0, 1), (1, 0, 1)], (0, 0, -1)),
    ]
    pos = [list(map(float, p)) for corners, _ in quads for p in corners]
    nrm = [list(map(float, n)) for _, n in quads for _ in range(4)]
    idx = [4 * q + i for q in range(len(quads)) for i in (0, 1, 2, 0, 2, 3)]
    return [dict(role="ground", pos=pos, nrm=nrm, uv=planar_uv(pos, nrm), idx=idx)]


def backing_depth(theme, lib):
    """How far behind its wall line a theme's backing stands: a hair behind
    the deepest point of its wall module, or of the plain wall set behind or
    beside it, to the centimetre."""
    deepest = lambda module_id: max(p[2] for prim in lib.raw_prims(module_id) for p in prim["pos"])  # noqa: E731
    depth = deepest(theme.wall) + theme.wall_setback
    if theme.wall_backed:
        depth = max(depth, theme.wall_setback + 0.15 + deepest(BACKER))
    if theme.wall_overhangs:
        depth = max(depth, theme.wall_setback + deepest(BACKER))
    return math.ceil(round((depth + BACKING_GAP) * 100, 6)) / 100


def backing_pieces(open_cells, cell_theme):
    """The backing behind every wall edge of an open cell, as (cell, the
    wall's direction, theme, shape for `backing_prims`). Along a straight
    wall the pieces meet end to end; round a room's corner each runs on by
    its depth to meet the next, and where the wall turns in (beside a door)
    each stops short by it. Over and under, the strips from the wall line
    back to the backing do the same, but at a corner it is the north or
    south wall's strip that covers the corner square, so none overlap.
    Where the backing beside it stands shallower (a corridor changing
    theme halfway), a piece adds the step between them."""
    pieces = []
    for x, z in sorted(open_cells):
        theme = cell_theme[(x, z)]
        depth = theme.backing
        for dx, dz in DIRS:
            if (x + dx, z + dz) in open_cells:
                continue
            rx, rz = WALL_RIGHT[(dx, dz)]
            ends, caps, steps = [], [], []
            for sx, sz in ((-rx, -rz), (rx, rz)):
                along = (x + sx, z + sz)
                beyond = (along[0] + dx, along[1] + dz)
                if along in open_cells and beyond not in open_cells:
                    other = cell_theme[along].backing
                    ends.append(0.0)
                    caps.append(0.0)
                    steps.append(other if other < depth else None)
                elif along in open_cells:
                    assert cell_theme[beyond].backing == depth, (x, z, "turns in to another depth")
                    ends.append(-depth)
                    caps.append(-depth if dx else 0.0)
                    steps.append(None)
                else:
                    assert beyond not in open_cells, (x, z, "open only across a corner")
                    ends.append(depth)
                    caps.append(0.0 if dx else depth)
                    steps.append(None)
            pieces.append(((x, z), (dx, dz), theme, (depth, *ends, *caps, *steps, float(dz != 0))))
    return pieces


def check_backing(number, pieces, open_cells):
    """The backing closes round every open cell: in plan its lines, with
    the steps between depths, join end to end into closed loops; no line
    of it, nor any strip over or under, stands in an open cell; and no two
    strips overlap (they would flicker)."""
    eps = 1e-6
    count = {}
    segments, strips = [], []
    for (x, z), (dx, dz), _, (depth, e0, e1, c0, c1, s0, s1, _ns) in pieces:
        ox, _, oz = wall_line(x, z, dx, dz)
        rx, rz = WALL_RIGHT[(dx, dz)]

        def plan(u, w):
            return (ox + u * rx + w * dx, oz + u * rz + w * dz)

        segments.append((plan(-1 - e0, depth), plan(1 + e1, depth)))
        segments += [(plan(u, s), plan(u, depth)) for u, s in ((-1, s0), (1, s1)) if s is not None]
        (ax, az), (bx, bz) = plan(-1 - c0, 0), plan(1 + c1, depth)
        strips.append((min(ax, bx), min(az, bz), max(ax, bx), max(az, bz)))
    for seg in segments:
        for px, pz in seg:
            key = (round(px, 4), round(pz, 4))
            count[key] = count.get(key, 0) + 1
        for f in (0.001, 0.5, 0.999):
            px = seg[0][0] + f * (seg[1][0] - seg[0][0])
            pz = seg[0][1] + f * (seg[1][1] - seg[0][1])
            assert (math.floor(px / 2), math.floor(pz / 2)) not in open_cells, f"floor {number}: backing in the open at {px, pz}"
    loose = sorted(k for k, n in count.items() if n != 2)
    assert not loose, f"floor {number}: the backing does not close at {loose[:4]}"
    for i, (ax0, az0, ax1, az1) in enumerate(strips):
        for px, pz in ((ax0 + eps, az0 + eps), (ax1 - eps, az1 - eps), ((ax0 + ax1) / 2, (az0 + az1) / 2)):
            assert (math.floor(px / 2), math.floor(pz / 2)) not in open_cells, f"floor {number}: a strip in the open at {px, pz}"
        for bx0, bz0, bx1, bz1 in strips[i + 1 :]:
            overlap = min(ax1, bx1) - max(ax0, bx0) > eps and min(az1, bz1) - max(az0, bz0) > eps
            assert not overlap, f"floor {number}: strips overlap at {ax0, az0}"


def world_triangles(inst, lib):
    """An instance's triangles where it stands: three corners each."""
    r_ = rot_y(inst["yaw"])
    s = inst["scale"]
    for prim in lib.raw_prims(inst["module"]):
        at = [[c * s + o for c, o in zip(apply(r_, v), inst["pos"])] for v in prim["pos"]]
        idx = prim["idx"]
        for t in range(0, len(idx), 3):
            yield at[idx[t]], at[idx[t + 1]], at[idx[t + 2]]


def check_sealed(number, shell, walkable, reach):
    """Nothing shows behind the world. From the middle of every walkable
    cell, at the eye's height, rays go out all round (`SIGHT_TURNS` of
    them, each cell's set turned a little from the last's), level and
    pitched up and down to the edges of the view (`SIGHT_PITCHES`); each
    must meet a face of `shell` (the floors, ceilings and backings, as
    placed) that is turned toward it. One that meets none, passing through
    a gap or the backs of faces, would show the clear colour. `reach` is
    how many cells a ray may cross."""
    eps = 1e-9
    # Each cell's triangles (those over it in plan), in three bands: by the
    # floor, by the ceiling, and the rest (the backings, floor to ceiling);
    # the biggest first, being the likeliest met.
    low, high = 0.5, CEILING_UNDERSIDE - 0.5
    buckets = {}
    for a, b, c in shell:
        e1 = [b[k] - a[k] for k in range(3)]
        e2 = [c[k] - a[k] for k in range(3)]
        n = (e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0])
        nn = n[0] * n[0] + n[1] * n[1] + n[2] * n[2]
        if nn < 1e-18:
            continue
        tri = (-nn, *a, *e1, *e2, *n)
        xs, ys, zs = ((a[k], b[k], c[k]) for k in range(3))
        band = 0 if max(ys) <= low else 2 if min(ys) >= high else 1
        for cx in range(math.floor((min(xs) - 1e-6) / 2), math.floor((max(xs) + 1e-6) / 2) + 1):
            for cz in range(math.floor((min(zs) - 1e-6) / 2), math.floor((max(zs) + 1e-6) / 2) + 1):
                buckets.setdefault((cx, cz), ([], [], []))[band].append(tri)
    for bands in buckets.values():
        for tris in bands:
            tris.sort()
    none = ((), (), ())
    for k, (x, z) in enumerate(sorted(walkable)):
        ox, oy, oz = 2 * x + 1.0, EYE_HEIGHT, 2 * z + 1.0
        for turn in range(SIGHT_TURNS):
            yaw = 2 * math.pi * (turn + (k * 0.618034) % 1.0) / SIGHT_TURNS
            for pitch in SIGHT_PITCHES:
                level = math.cos(math.radians(pitch))
                dx, dy, dz = level * math.sin(yaw), math.sin(math.radians(pitch)), level * math.cos(yaw)
                # Cell by cell along the ray (in plan).
                cx, cz = x, z
                sx, sz = (1 if dx > 0 else -1), (1 if dz > 0 else -1)
                tx = ((2 * (cx + (sx > 0)) - ox) / dx) if abs(dx) > eps else math.inf
                tz = ((2 * (cz + (sz > 0)) - oz) / dz) if abs(dz) > eps else math.inf
                enter, hit = 0.0, False
                for _ in range(reach):
                    leave = min(tx, tz)
                    y0, y1 = sorted((oy + enter * dy, oy + leave * dy))
                    bands = buckets.get((cx, cz), none)
                    for band in (1, 0, 2):
                        if (band == 0 and y0 > low) or (band == 2 and y1 < high):
                            continue
                        for _, ax, ay, az, e1x, e1y, e1z, e2x, e2y, e2z, nx, ny, nz in bands[band]:
                            facing = nx * dx + ny * dy + nz * dz
                            if facing >= 0:
                                continue  # edge on, or its back: not drawn
                            t = (nx * (ax - ox) + ny * (ay - oy) + nz * (az - oz)) / facing
                            if t < 0:
                                continue
                            # Where the ray meets its plane: within its edges?
                            px, py, pz = ox + t * dx - ax, oy + t * dy - ay, oz + t * dz - az
                            nn = nx * nx + ny * ny + nz * nz
                            u = (nx * (py * e2z - pz * e2y) + ny * (pz * e2x - px * e2z) + nz * (px * e2y - py * e2x)) / nn
                            v = (nx * (e1y * pz - e1z * py) + ny * (e1z * px - e1x * pz) + nz * (e1x * py - e1y * px)) / nn
                            if u >= -1e-7 and v >= -1e-7 and u + v <= 1 + 1e-7:
                                hit = True
                                break
                        if hit:
                            break
                    if hit:
                        break
                    enter = leave
                    if tx <= tz:
                        cx += sx
                        tx += 2 / abs(dx)
                    else:
                        cz += sz
                        tz += 2 / abs(dz)
                assert hit, (
                    f"floor {number}: from {x, z}, a ray {math.degrees(yaw):.1f} degrees round and "
                    f"{pitch} up reaches the background"
                )


def srgb_to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


class Theme:
    def __init__(self, theme_id, recipe, catalog):
        manifest = json.loads((KIT / f"themes/{theme_id}/theme-manifest.json").read_text())
        b = manifest["material_bindings"]
        self.id = theme_id
        self.title = recipe["title"]
        self.family = recipe["family"]
        self.floor = recipe["floor"]
        self.wall = WALL_SWAP.get(recipe["wall"], recipe["wall"])
        self.portal = PORTAL_SWAP.get(recipe["portal"], recipe["portal"])
        self.props = recipe["props"]
        self.descriptions = {r: b[r]["description"] for r in ROLES}
        self.textures = {r: KIT / b[r]["low_memory_basecolor"] for r in ROLES}
        wb = catalog[self.wall]["bounds_m"]
        # A wall standing too far into its cell is set back so the lane
        # stays clear; one too short for the ceiling is backed.
        self.wall_setback = max(0.0, -wb["min"][2] - WALL_FRONT_LIMIT)
        self.wall_backed = wb["max"][1] < CEILING_UNDERSIDE
        self.wall_overhangs = wb["min"][0] < -1.0 - 1e-6 or wb["max"][0] > 1.0 + 1e-6
        # Under the open sky every wall, and the plain wall set behind a
        # short one, ends inside the cornice and behind its face: a wall
        # taller than that (the plains' cliff) is laid a little lower.
        self.wall_squash = 1.0
        if OPEN_SKY:
            self.wall_squash = min(1.0, (CORNICE_HIGH - 0.05) / wb["max"][1])
            for module_id, squash in ((self.wall, self.wall_squash), (BACKER, 1.0)):
                b = catalog[module_id]["bounds_m"]
                top = b["max"][1] * squash
                assert top < CORNICE_HIGH, (theme_id, module_id, "over the cornice")
            assert WALL_FRONT_LIMIT < CORNICE_OUT, "a wall stands out past the cornice"
        assert catalog[self.portal]["collision"]["clear_openings"], (theme_id, self.portal)
        lin = lambda c: [srgb_to_linear(x) for x in c]  # noqa: E731
        # (The haze and the drain are the sky's: `SKIES`.)
        # A room's one lamp burns its accent, the wheel's light in its sky
        # (`SKIES`), so the lamp and the wheel are one light.
        accent = lin(SKIES[theme_id][2])
        self.glow = [x / (max(accent) or 1.0) for x in accent]


def make_floor(rng, themes, number):
    """One patchwork floor: rooms chained by corridors, each room a theme
    unlike the one before."""
    templates = list(ROOMS)
    count = rng.choice([4, 5, 5, 6])
    placed = []  # (x0, z0, rows, theme, template, door cells)
    corridors = []  # list of (cells, theme_from, theme_to)
    occupied = set()

    def room_cells(x0, z0, rows):
        return {(x0 + x, z0 + z) for z in range(len(rows)) for x in range(len(rows[0]))}

    def near(cell):
        x, z = cell
        return any((x + dx, z + dz) in occupied for dx in (-1, 0, 1) for dz in (-1, 0, 1))

    def free(cells, corr):
        # A new room keeps a cell of rock from everything; its corridor may
        # touch only the room it leaves (at its first cell).
        return (
            not any(near(c) for c in cells)
            and not any(c in occupied for c in corr)
            and not any(near(c) for c in corr[1:])
        )

    theme_order = []
    for i in range(count):
        choices = [t for t in themes if not theme_order or t.id != theme_order[-1].id]
        if len(theme_order) >= 2:
            choices = [t for t in choices if t.id != theme_order[-2].id]
        theme_order.append(rng.choice(choices))
    # A room that comes back, one thing changed: on longer floors, the
    # second-to-last room repeats one passed before (not the one just
    # before it).
    repeat = None
    if count >= 5:
        repeat = (count - 2, rng.randrange(0, count - 3))
    rooms_meta = []
    for i in range(count):
        template = rng.choice(templates)
        if repeat and i == repeat[0]:
            template = rooms_meta[repeat[1]]["template"]
            theme_order[i] = theme_order[repeat[1]]
        rows = ROOMS[template]
        w, h = len(rows[0]), len(rows)
        if i == 0:
            x0, z0, entry = 0, 0, None
            cells = room_cells(x0, z0, rows)
        else:
            prev = placed[-1]
            px0, pz0, prows = prev[0], prev[1], prev[2]
            pw, ph = len(prows[0]), len(prows)
            options = ["N", "E", "W"]
            rng.shuffle(options)
            for d in options:
                if d == "N":
                    door_a = (px0 + pw // 2, pz0)
                    corr = [(door_a[0], door_a[1] - k) for k in range(1, CORRIDOR + 1)]
                    x0, z0 = door_a[0] - w // 2, corr[-1][1] - h
                    entry = (x0 + w // 2, z0 + h - 1)
                elif d == "E":
                    door_a = (px0 + pw - 1, pz0 + ph // 2)
                    corr = [(door_a[0] + k, door_a[1]) for k in range(1, CORRIDOR + 1)]
                    x0, z0 = corr[-1][0] + 1, door_a[1] - h // 2
                    entry = (x0, z0 + h // 2)
                else:
                    door_a = (px0, pz0 + ph // 2)
                    corr = [(door_a[0] - k, door_a[1]) for k in range(1, CORRIDOR + 1)]
                    x0, z0 = corr[-1][0] - w, door_a[1] - h // 2
                    entry = (x0 + w - 1, z0 + h // 2)
                cells = room_cells(x0, z0, rows)
                if free(cells, corr):
                    break
            else:
                break  # boxed in: the floor ends here
            corridors.append((corr, door_a, entry, i - 1, i))
            occupied.update(corr)
        occupied.update(cells)
        placed.append((x0, z0, rows, theme_order[i], template))
        rooms_meta.append(dict(template=template, theme=theme_order[i], x0=x0, z0=z0, entry=entry))
    if repeat and repeat[0] >= len(placed):
        repeat = None
    return placed, corridors, rooms_meta, repeat


def build_floor(number, themes, lib, catalog, rng):
    placed, corridors, meta, repeat = make_floor(rng, themes, number)
    # Normalise so the floor sits inside a one-cell border of rock.
    xs = [x for (x0, z0, rows, *_ ) in placed for x in (x0, x0 + len(rows[0]) - 1)]
    zs = [z for (x0, z0, rows, *_ ) in placed for z in (z0, z0 + len(rows) - 1)]
    for corr, *_ in corridors:
        xs += [c[0] for c in corr]
        zs += [c[1] for c in corr]
    ox, oz = 1 - min(xs), 1 - min(zs)
    width, height = max(xs) + ox + 2, max(zs) + oz + 2

    cell_theme = {}
    kind = {}  # cell -> '.', 'p', 'e'
    room_of = {}
    for r, (x0, z0, rows, theme, template) in enumerate(placed):
        for z, row in enumerate(rows):
            for x, c in enumerate(row):
                cell = (x0 + x + ox, z0 + z + oz)
                cell_theme[cell] = theme
                kind[cell] = c
                room_of[cell] = r
    doors = []
    for corr, door_a, entry, ra, rb in corridors:
        cells = [(x + ox, z + oz) for x, z in corr]
        for k, cell in enumerate(cells):
            # The first half belongs to the room behind, the rest to the
            # room ahead: the threshold is mid-corridor.
            cell_theme[cell] = placed[ra][3] if k < len(cells) // 2 else placed[rb][3]
            kind[cell] = "."
        a = (door_a[0] + ox, door_a[1] + oz)
        b = (entry[0] + ox, entry[1] + oz)
        doors.append((a, cells[0], placed[ra][3]))
        doors.append((cells[-1], b, placed[rb][3]))
        # The door cells themselves must be walkable.
        for cell in (a, b):
            if kind[cell] == "p":
                kind[cell] = "."
    open_cells = set(kind)
    walkable = {c for c, k in kind.items() if k in ".e"}
    pads = {c for c, k in kind.items() if k == "p"}
    # Keep pads off the door lanes: any pad beside a door cell, in line
    # with the door, becomes floor.
    start_room = placed[0]
    sx0, sz0, srows = start_room[0] + ox, start_room[1] + oz, start_room[2]
    start = (sx0 + len(srows[0]) // 2, sz0 + len(srows) - 1)
    if start in pads:
        pads.discard(start)
        walkable.add(start)
    last = placed[-1]
    lx0, lz0, lrows = last[0] + ox, last[1] + oz, last[2]
    goal = (lx0 + len(lrows[0]) // 2, lz0 + len(lrows) // 2)
    # The way down: the last room's middle (a pad there becomes floor).
    pads.discard(goal)
    walkable.add(goal)
    # Approach the way down from the door you came in by.
    entry = (meta[-1]["entry"][0] + ox, meta[-1]["entry"][1] + oz) if meta[-1]["entry"] else start
    dx, dz = goal[0] - entry[0], goal[1] - entry[1]
    stairs_dir = (
        "N" if abs(dz) >= abs(dx) and dz < 0 else "S" if abs(dz) >= abs(dx) else "E" if dx > 0 else "W"
    )
    sentries = sorted(c for c, k in kind.items() if k == "e" and c not in (start, goal))[:3]
    # The start room is quiet.
    sentries = [s for s in sentries if room_of.get(s) != 0]

    instances = []

    def place(module_id, pos, yaw, theme, scale=1.0, role="scenery", remap=None, squash=1.0):
        assert module_id in catalog or role == "backing", module_id
        if remap is None:
            remap = role_remap(module_id, theme.descriptions)
        instances.append(
            dict(
                lib=lib.entry(module_id, remap),
                module=module_id,
                pos=list(pos),
                yaw=yaw,
                scale=scale,
                squash=squash,
                theme=theme,
                role=role,
            )
        )

    for x, z in sorted(open_cells):
        t = cell_theme[(x, z)]
        centre = (2 * x + 1, 0, 2 * z + 1)
        if (x, z) != goal:
            place(t.floor, centre, 0, t, role="floor", remap={})
        place(CEILING, centre, 0, t, role="ceiling", remap={})
    for x, z in sorted(open_cells):
        t = cell_theme[(x, z)]
        for (dx, dz), _ in DIRS.items():
            if (x + dx, z + dz) in open_cells:
                continue
            back = t.wall_setback
            if dz == 1:
                pos, yaw, out = (2 * x + 1, 0, 2 * z + 2 + back), 0, (0, 0, 1)
            elif dz == -1:
                pos, yaw, out = (2 * x + 1, 0, 2 * z - back), 180, (0, 0, -1)
            elif dx == -1:
                pos, yaw, out = (2 * x - back, 0, 2 * z + 1), -90, (-1, 0, 0)
            else:
                pos, yaw, out = (2 * x + 2 + back, 0, 2 * z + 1), 90, (1, 0, 0)
            # Beside an opening along the same wall line, a wall that
            # overhangs its 2 m bay would stand in the doorway: use the
            # theme's plain wall there instead.
            along = [(-dz, dx), (dz, -dx)]
            flanks_opening = any(
                (x + ax, z + az) in open_cells and (x + ax + dx, z + az + dz) in open_cells
                for ax, az in along
            )
            if flanks_opening and t.wall_overhangs:
                place(BACKER, pos, yaw, t, role="wall", remap={"wall": "wall"})
                continue
            place(t.wall, pos, yaw, t, role="wall", squash=t.wall_squash)
            if t.wall_backed:
                bpos = [pos[i] + out[i] * 0.15 for i in range(3)]
                place(BACKER, bpos, yaw, t, role="wall", remap={})
    for a, b, t in doors:
        (ax, az), (bx, bz) = a, b
        if ax == bx:
            place(t.portal, (2 * ax + 1, 0, 2 * max(az, bz)), 0, t, role="door")
        else:
            place(t.portal, (2 * max(ax, bx), 0, 2 * az + 1), 90, t, role="door")

    # Exhibits. A room keeps a shuffled list of its theme's props; strays
    # come from another theme. The repeated room copies its original's
    # exhibits, but one of them is changed.
    pads_by_room = {}
    for c in sorted(pads):
        pads_by_room.setdefault(room_of[c], []).append(c)
    exhibits = {}
    strays = []
    others = lambda t: [o for o in themes if o.id != t.id]  # noqa: E731
    for r, cells in sorted(pads_by_room.items()):
        theme = placed[r][3]
        order = theme.props[:]
        rng.shuffle(order)
        chosen = [(theme, order[k % len(order)], rng.choice([0, 15, -15, 90, 180])) for k in range(len(cells))]
        if rng.random() < 0.45 and cells:
            k = rng.randrange(len(cells))
            other = rng.choice(others(theme))
            chosen[k] = (other, rng.choice(other.props), rng.choice([0, 30, -30]))
            strays.append((cells[k], theme.id, other.id, chosen[k][1]))
        exhibits[r] = list(zip(cells, chosen))
    change = None
    if repeat:
        src, dst = repeat[1], repeat[0]
        if src in exhibits and dst in exhibits and len(exhibits[src]) == len(exhibits[dst]):
            copied = [(dcell, choice) for (dcell, _), (_, choice) in zip(exhibits[dst], exhibits[src])]
            k = rng.randrange(len(copied))
            cell, (t, module_id, yaw) = copied[k]
            # One thing changed: the exhibit turned around, or swapped for
            # one from another theme.
            if rng.random() < 0.5:
                copied[k] = (cell, (t, module_id, yaw + 180))
                change = (cell, f"{module_id} turned around")
            else:
                other = rng.choice(others(t))
                new = rng.choice(other.props)
                copied[k] = (cell, (other, new, yaw))
                change = (cell, f"{module_id} became {other.id}'s {new}")
            exhibits[dst] = copied
    glows = []
    for r, items in exhibits.items():
        lit = 0
        for (x, z), (t, module_id, yaw) in items:
            b = catalog[module_id]["bounds_m"]
            footprint = max(b["size"][0], b["size"][2])
            s = min(1.0, PAD / footprint, PROP_HEIGHT_LIMIT / max(b["size"][1], 1e-3))
            centre_x = (b["min"][0] + b["max"][0]) / 2
            centre_z = (b["min"][2] + b["max"][2]) / 2
            r_ = rot_y(yaw)
            off = apply(r_, [centre_x, 0, centre_z])
            pos = (2 * x + 1 - off[0] * s, -b["min"][1] * s, 2 * z + 1 - off[2] * s)
            place(module_id, pos, yaw, t, scale=s, role="prop")
            # Two lamps to a room at most: the dream is the pause between
            # places. Each hangs over its exhibit, or beside a tall one
            # (never inside it), leaning out toward the middle of the room,
            # so it lights a pool of floor and the exhibit's face as well as
            # the wall behind.
            if lit < 2 and b["size"][1] * s > 1.0:
                mine = [c for c, k in room_of.items() if k == r]
                mx = sum(c[0] for c in mine) / len(mine)
                mz = sum(c[1] for c in mine) / len(mine)
                ox, oz = mx - x, mz - z
                n = math.hypot(ox, oz) or 1.0
                out = LAMP_OUT if b["size"][1] * s > LAMP_HEIGHT - 0.4 else 0.0
                at = (2 * x + 1 + out * ox / n, min(LAMP_HEIGHT, b["size"][1] * s + 0.4), 2 * z + 1 + out * oz / n)
                glows.append((at, t.glow, 5600.0))
                lit += 1

    tris = sum(
        len(p["idx"]) // 3 for inst in instances for p in lib.raw_prims(inst["module"])
    )
    if tris > TRIANGLE_BUDGET:
        raise OverBudget(tris)

    # The backing behind the walls (not counted against the budget, which
    # is the kit's modules', so a floor draws as it always has).
    backing = backing_pieces(open_cells, cell_theme)
    for (x, z), (dx, dz), t, shape in backing:
        place(lib.backing(shape), wall_line(x, z, dx, dz), WALL_YAW[(dx, dz)], t, role="backing", remap={})
    # And the trays under floors of open joints.
    for x, z in sorted(open_cells):
        t = cell_theme[(x, z)]
        tray = lib.tray(t.floor)
        if tray and (x, z) != goal:
            place(tray, (2 * x + 1, 0, 2 * z + 1), 0, t, role="backing", remap={})
    backing_tris = sum(
        len(p["idx"]) // 3 for i in instances if i["role"] == "backing" for p in lib.raw_prims(i["module"])
    )

    # --- Checks ----------------------------------------------------------
    def world_boxes(inst):
        r_ = rot_y(inst["yaw"])
        s = inst["scale"]
        for box in catalog[inst["module"]]["collision"]["boxes"]:
            c = apply(r_, box["center"])
            c = [c[i] * s + inst["pos"][i] for i in range(3)]
            half = [sum(abs(r_[i][k]) * box["size"][k] for k in range(3)) * s / 2 for i in range(3)]
            yield [c[i] - half[i] for i in range(3)], [c[i] + half[i] for i in range(3)]

    edges = set()
    for x, z in walkable:
        for dx, dz in DIRS:
            n = (x + dx, z + dz)
            if n in walkable:
                edges.add(((x, z), n))
    blockers = [i for i in instances if i["role"] not in ("floor", "ceiling", "backing")]
    boxes = [(i, lo, hi) for i in blockers for lo, hi in world_boxes(i)]
    eps = 1e-4
    for a, b in edges:
        if a > b:
            continue
        (ax, az), (bx, bz) = a, b
        lo = [min(ax, bx) * 2 + 1, 0.02, min(az, bz) * 2 + 1]
        hi = [max(ax, bx) * 2 + 1, LANE_HEADROOM, max(az, bz) * 2 + 1]
        across = 0 if ax == bx else 2
        mid = (lo[across] + hi[across]) / 2
        lo[across], hi[across] = mid - LANE_WIDTH / 2, mid + LANE_WIDTH / 2
        for inst, blo, bhi in boxes:
            hit = all(bhi[i] > lo[i] + eps and blo[i] < hi[i] - eps for i in range(3))
            assert not hit, f"floor {number}: {inst['module']} at {inst['pos']} blocks {a}-{b}"
    seen, todo = {start}, [start]
    while todo:
        p = todo.pop()
        for d in DIRS:
            q = (p[0] + d[0], p[1] + d[1])
            if (p, q) in edges and q not in seen:
                seen.add(q)
                todo.append(q)
    assert seen == walkable, f"floor {number}: unreachable {sorted(walkable - seen)}"
    for s in sentries:
        assert s in walkable
    check_backing(number, backing, open_cells)
    # The shell that closes the world: floors, ceilings and backings as
    # placed, and the way down's cell, whose floor is the game's stairs.
    shell = [
        tri for inst in instances if inst["role"] in ("floor", "ceiling", "backing") for tri in world_triangles(inst, lib)
    ]
    gx, gz = 2 * goal[0], 2 * goal[1]
    shell += [
        ((gx, 0, gz), (gx, 0, gz + 2), (gx + 2, 0, gz + 2)),
        ((gx, 0, gz), (gx + 2, 0, gz + 2), (gx + 2, 0, gz)),
    ]
    check_sealed(number, shell, walkable, width + height)

    # --- The core's map ----------------------------------------------------
    rows = []
    for z in range(height):
        line = ""
        for x in range(width):
            c = (x, z)
            if c == start:
                line += "S"
            elif c == goal:
                line += ">"
            elif c in sentries:
                line += "e"
            elif c in walkable:
                line += "."
            else:
                line += "#"
        rows.append(line)
    masks = ["0" * width for _ in range(height)]
    themes_used = sorted({cell_theme[c].id for c in open_cells}, key=[t.id for t in themes].index)
    lines = [
        f"# Dream floor {number}: a patchwork of {', '.join(themes_used)}.",
        "# Generated by tools/make_patchwork.py from the Dreamscape kits; do",
        "# not edit. Map: '#' solid (rock, or an exhibit you can see but not",
        "# enter), '.' floor, 'e' floor where a sentry waits, 'S' start, '>'",
        "# way down; then hex edge masks (all open here).",
        f"{width} {height}",
    ]
    (CORE / f"patchwork/floor_{number:02d}.map").write_text("\n".join(lines + rows + masks) + "\n")
    start_facing = "N"

    # --- The renderer's floor ---------------------------------------------
    index = {t.id: k for k, t in enumerate(themes)}
    out = bytearray(b"ZRV1")
    # The rooms stand open to the dream's sky (`dream_sky.rs`): the coffered
    # ceilings close the world for `check_sealed` (a ray that meets one would
    # meet the sky there) but are not drawn.
    drawn = [i for i in instances if not (OPEN_SKY and i["role"] == "ceiling")]
    out += struct.pack("<I", len(drawn))
    for inst in drawn:
        r_ = rot_y(inst["yaw"])
        s = inst["scale"]
        # Column-major; a squashed wall is laid lower (its y column).
        cols = [r_[row][col] * s * (inst["squash"] if col == 1 else 1.0) for col in range(3) for row in range(3)]
        out += struct.pack("<II12f", inst["lib"], index[inst["theme"].id], *cols, *inst["pos"])
    out += struct.pack("<I", len(glows))
    for pos, rgb, lumens in glows:
        out += struct.pack("<7f", *pos, *rgb, lumens)
    out += struct.pack("<II", width, height)
    for z in range(height):
        for x in range(width):
            t = cell_theme.get((x, z))
            out += bytes([index[t.id] if t else 255])
    (ASSETS / f"patchwork/floor_{number:02d}.bin").write_bytes(out)
    return dict(
        number=number,
        size=(width, height),
        rooms=[(m["template"], m["theme"].id) for m in meta[: len(placed)]],
        instances=len(instances),
        walkable=len(walkable),
        edges=len(edges) // 2,
        glows=len(glows),
        strays=strays,
        repeat=(repeat, change),
        start=start,
        start_facing=start_facing,
        goal=goal,
        stairs_dir=stairs_dir,
        sentries=sentries,
        tris=tris,
        backing_tris=backing_tris,
    )


def rust_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main():
    catalog = {a["id"]: a for a in json.loads((GEO / "geometry-manifest.json").read_text())["assets"]}
    rec = recipes()
    themes = [Theme(t, rec[t], catalog) for t in POOL]
    lib = Library(catalog)
    for t in themes:
        t.backing = backing_depth(t, lib)
    (ASSETS / "patchwork").mkdir(parents=True, exist_ok=True)
    (CORE / "patchwork").mkdir(parents=True, exist_ok=True)
    rng = random.Random(SEED)
    floors = []
    for n in range(FLOORS):
        while True:
            try:
                floors.append(build_floor(n, themes, lib, catalog, rng))
                break
            except OverBudget as e:
                print(f"floor {n:02d}: {e.args[0]} triangles, over budget; drawing again")
    size = lib.write(ASSETS / "patchwork/modules.bin")
    # The themes' textures, graded into their skies.
    subprocess.run([sys.executable, str(ROOT / "tools/make_dream_surfaces.py")], check=True)

    # Generated Rust: the pool for the renderer, the maps for the core.
    f3 = lambda v: "[" + ", ".join(f"{x:.4f}" for x in v) + "]"  # noqa: E731
    src = [
        "//! The dream floors' pool and files. Generated by tools/make_patchwork.py;",
        "//! do not edit.",
        "",
        "/// One theme in the pool: its four role textures (wall, ground,",
        "/// structure, detail), graded into its sky, and its sky.",
        "pub struct DreamTheme {",
        "    pub id: &'static str,",
        "    pub textures: [&'static [u8]; 4],",
        "    /// Its sky as it shows (sRGB): overhead, at the horizon (its haze),",
        "    /// and the light of the wheel in it (`dream_sky.rs`).",
        "    pub sky: [[f32; 3]; 3],",
        "    /// Its haze (sRGB): the horizon's glow, for what pictures it from",
        "    /// elsewhere (a glimpse through the arch into it).",
        "    pub fog: [f32; 3],",
        "}",
        "",
        f"pub const THEMES: [DreamTheme; {len(themes)}] = [",
    ]
    for t in themes:
        tex = ", ".join(
            f'include_bytes!("../assets/dream/themes/{t.id}/{r}.png")' for r in ROLES
        )
        src += [
            "    DreamTheme {",
            f"        id: {rust_str(t.id)},",
            f"        textures: [{tex}],",
            f"        sky: [{', '.join(f3(c) for c in SKIES[t.id])}],",
            f"        fog: {f3(SKIES[t.id][1])},",
            "    },",
        ]
    src += [
        "];",
        "",
        "/// Every module, once per material remap.",
        'pub const MODULES: &[u8] = include_bytes!("../assets/dream/patchwork/modules.bin");',
        "",
        "/// The floors, in the core's order (`zrpg_core::dream::patchwork`).",
        f"pub const FLOORS: [&[u8]; {len(floors)}] = [",
    ]
    src += [f'    include_bytes!("../assets/dream/patchwork/floor_{f["number"]:02d}.bin"),' for f in floors]
    src += ["];", ""]
    (ROOT / "crates/zrpg/src/dream_pool.rs").write_text("\n".join(src))

    core = [
        "//! The dream floors' maps. Generated by tools/make_patchwork.py; do not",
        "//! edit.",
        "",
        "use crate::grid::Facing;",
        "",
        "/// One floor: its map, and which way the way down is approached.",
        "pub struct Patchwork {",
        "    pub map: &'static str,",
        "    pub stairs_dir: Facing,",
        "}",
        "",
        f"pub const FLOORS: [Patchwork; {len(floors)}] = [",
    ]
    names = {"N": "North", "E": "East", "S": "South", "W": "West"}
    for f in floors:
        core += [
            "    Patchwork {",
            f'        map: include_str!("patchwork/floor_{f["number"]:02d}.map"),',
            f"        stairs_dir: Facing::{names[f['stairs_dir']]},",
            "    },",
        ]
    core += ["];", ""]
    (CORE / "patchwork.rs").write_text("\n".join(core))
    # Keep the generated Rust as `cargo fmt` would have it, if rustfmt is
    # installed (it is with any Rust toolchain).
    generated = [ROOT / "crates/zrpg/src/dream_pool.rs", CORE / "patchwork.rs"]
    if shutil.which("rustfmt"):
        subprocess.run(["rustfmt", "--edition", "2024", *map(str, generated)], check=True)

    for f in floors:
        rooms = " > ".join(f"{t}({r})" for r, t in f["rooms"])
        print(
            f"floor {f['number']:02d} {f['size'][0]}x{f['size'][1]}: {rooms}; "
            f"{f['walkable']} walkable, {f['instances']} instances, {f['tris']} triangles "
            f"(and {f['backing_tris']} of backing), {f['glows']} lights, "
            f"{len(f['sentries'])} sentries"
        )
        for cell, home, other, prop in f["strays"]:
            print(f"   stray: {other}'s {prop} in the {home} room at {cell}")
        (rep, change) = f["repeat"]
        if rep and change:
            print(f"   repeat: room {rep[0]} is room {rep[1]} again, but {change[1]}")
    print(f"modules.bin {size} bytes, {len(lib.keys)} module variants")


if __name__ == "__main__":
    main()
