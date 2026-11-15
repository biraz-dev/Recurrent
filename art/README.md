# Art sources

| File | What | Used for |
|------|------|----------|
| `zombie-reference.png` | Zombie reference supplied by the project owner (1145×1374, black background) | `crates/zrpg/assets/zombie.png`, via `tools/make_sprite.py --height 64` |
| `environment-reference.png` | Environment reference supplied by the project owner: sandstone temple ruins, texture palette, modular pieces (1536×1024) | Colour ramps for `crates/zrpg/assets/env/*.png` (colour, normal `_n` and occlusion/roughness `_orm` maps), via `tools/make_textures.py` |
| `generated/fists-video/` | Frames of a video the project owner generated (rune gauntlets punching): each chosen hand cut out of its frame, the lightning as drawn bolts (`fx/arcs.json`) and the spark burst as light; `provenance.json` says which frames and how they were cut | `crates/zrpg/assets/weapons/fists_*.png`, via `tools/make_fist_view.py` (`tools/fist_view.json`) |

Game sprites are generated from these and committed, so building the game
needs no Python. Re-run the tool after changing a reference.
