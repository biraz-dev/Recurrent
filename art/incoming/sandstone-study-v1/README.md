# Sandstone modular study

A small original Blender geometry study for the open-air Ruins. New source assets only; Claude owns integration.

- `wall-2m.glb`: 2 m wide, 3 m high coursed wall with base and crown trim.
- `archway-2p5m.glb`: stone arch with separate wedge-shaped voussoirs, piers and sill; about 2.5 m wide.
- `floor-2m.glb`: 2 × 2 m flagstone tile.
- `pillar-2p5m.glb`: square pier with base and capital, about 2.5 m high.
- `study-layout.glb`: the four modules arranged for viewing; an alternative to importing individual modules.
- `sandstone-study.blend`: editable source scene with preview camera and light.
- `sandstone-grain.png`: original seeded 128 × 128 sandstone colour texture, also embedded in the GLBs and packed in the blend.
- `preview.png`: rendered overview.
- `build.py`: reproducible Blender source; run `blender --background --python build.py` to regenerate alongside this file.

Design description: warm ochre sandstone, restrained grain, visible coursing, recessed joints, bevelled edges and structural arch stones. Geometry was built in Blender 4.3.2 with a seeded colour texture and UV mapping; no external art was used. Coordinates in the Blender scene are metres, Z up; the exporter converts to glTF convention. Each standalone module has its origin at ground centre.

This is a first modelling study, not final environment art. It has regular clean masonry rather than sculpted erosion, no collision meshes or LODs, and no in-game testing. The current game does not enable glTF loading; use the source as a reference or adapt through the maintainer's workflow. Do not assume dropping the GLBs into the runtime will load them.
