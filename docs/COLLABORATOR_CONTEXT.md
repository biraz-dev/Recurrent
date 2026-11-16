# Development context for collaborators

A short orientation for anyone (a person or an AI assistant) joining work on
this game, especially to make art. Read this first, then
`docs/ATTACK_ASSETS.md` if you are making attack animations. The README has
the full player-facing description (controls, combat, spells, places).

## What the game is

- An original, open-source, first-person dungeon crawler and roguelike: grid
  movement, 90-degree turns, real-time combat, an endless seeded labyrinth.
  Written in Rust with the Bevy engine; runs on Linux, in the browser
  (published to GitHub Pages) and on Android.
- The picture is drawn at about **320 x 240** and scaled up by whole pixels.
  The look is **hand-painted pixel art**: painted, gritty, readable at that
  size.
- The player carries a **sword**, a **war scepter**, **rune gauntlets** (fists)
  and a **bow**, seen in first person at the bottom of the screen, plus spells.

## The places

A run starts in the open-air **Ruins** (sun-bleached sandstone under the sky),
then passes through six dungeon places, each with its own surfaces, light and
mood, with dream rooms between them:

| Place | Character |
|---|---|
| The Tombs | warm coursed sandstone, terracotta flags, braziers; fire is the only warm saturated colour |
| The Crypt | violet-grey ashlar, ribbed vaults, candle rings, a carved ledger stone |
| The Catacombs | cool grey stonework, warm lantern pools, a glowing fungus as the one green |
| The Haunted halls | silver-blue stone, pointed arches, candelabra, moonlit windows, crimson cloth |
| The Fallen keep | slate and oak-framed corridors, lanterns; the owner's favourite, the bar for the rest |
| The Ember deep | black cracked basalt, lava, many fires |
| Dream rooms | strange, saturated rooms between places, built from a modular kit |

Each area ends in an **archway** that leads on to the next. Walking through it,
the world dissolves pixel by pixel into the next place. The arches are the one
thing that is the same everywhere: each carries a small carved open ring, a
worn sill, and a light from beyond that breathes slowly. This is quiet by
design: never make it overt.

## The art direction (what the owner has asked for)

These come from the project owner's own notes and are the standard every
change is judged against:

1. **Integration.** Everything should read as one built place, even though it
   is made of pieces: "You don't see a sharp distinction between the modular
   elements. It feels integrated." Every object takes its surroundings' light,
   hue and value.
2. **No stickers.** Nothing may look "slapped there, contrasty, no colour
   relation, like a sticker".
3. **How things meet.** Doorways, arches, trims and other architecture should
   be built from the wall's own material and join cleanly: courses run on,
   every change of material sits under a member, no visible seams or tiling.
4. **Grain.** Surfaces are painted with texel-level grain and variation, not
   smooth fills. The lighting is deliberately stepped (a few bands, not smooth
   gradients); keep that, and put the texture in the painting.
5. **Restraint.** No skull-and-crossbones motifs ("a little over the top").
   One accent colour per place or weapon.
6. **Original work only.** Do not copy or name characters, art, levels, logos
   or signature designs from other games, films or artists.

## How art gets into the game

- **Paintings** (generated or hand-made) are kept under `art/generated/<name>/`,
  each with a `.json` beside it recording the prompt, references and model.
- **Tools** in `tools/` (Python) turn paintings into the atlases the game
  embeds: `make_weapon_view.py` (sword, scepter, bow; manifest
  `tools/weapon_view.json`), `make_fist_view.py` (gauntlets;
  `tools/fist_view.json`), `make_creatures.py` (enemy sheets),
  `make_props.py` (props; `tools/props.json`), and one tool per redrawn place
  (`make_tombs_stage.py`, `make_crypt_stage.py`, `make_catacombs_stage.py`,
  ...). Tools are deterministic: running one again reproduces the committed
  files byte for byte.
- **Atlases** the game loads live in `crates/zrpg/assets/`. They are generated:
  never edit them by hand.
- `art/kits/` holds third-party asset kits and is not committed.

## How changes are accepted

- Every visual change is **judged blind** before it goes live: a judge sees
  unlabelled before/after pairs of the same view (and, for places, reference
  frames) without knowing which is which. A change lands only if it wins
  overall with no clear loss.
- Captures come from the `lookbook` example (fixed seeds and views, interface
  hidden), so before and after are the same view of the same floor.
- Code changes must pass formatting, two lint runs and the test suite, and the
  web build is checked in a headless browser by CI before it publishes.

## Repository layout (the parts that matter for art)

| Path | What |
|---|---|
| `crates/zrpg_core/` | game rules (no graphics) |
| `crates/zrpg/src/` | rendering, places (`level.rs`, `depth.rs`, `ruins.rs`, `dreamscape.rs`), arches (`ways.rs`, `glimpse.rs`, `arch.rs`), weapons in view (`weapon_view.rs`, `fist_view.rs`), creatures (`enemies.rs`), props (`props.rs`, `prop_view.rs`), light (`lighting.rs`, `rig.rs`, `atmosphere.rs`) |
| `crates/zrpg/assets/` | generated atlases and textures the game embeds |
| `crates/zrpg/examples/lookbook.rs` | fixed views for captures |
| `art/generated/` | source paintings with their prompt records |
| `tools/` | the converters and their JSON manifests |
| `docs/` | this file, `ATTACK_ASSETS.md`, platform and toolchain notes |

## Engineering notes (for anyone touching or reasoning about code)

- **Stack:** Rust 1.97 (pinned in `rust-toolchain.toml`, edition 2024) and
  Bevy 0.19 with only the features the game uses (no glTF, no animation
  system, no post-processing stack).
- **Three crates:** `zrpg_core` holds every game rule (`no_std` with `alloc`,
  no dependencies, no Bevy); `zrpg` is the Bevy front end, which sends
  commands into the core each frame, ticks it and animates the events it
  returns; `zrpg_android` is the Android entry point. Gameplay never touches
  rendering, and rendering never decides gameplay.
- **Rendering:** the world draws into a small target near 320 x 240 that is
  scaled up with nearest sampling. Light is deliberately stepped; contact
  shade is baked into the meshes (no shadow maps); haze is fog.
- **Hard limits** (the browser build runs on WebGL2, including on phones): few
  real-time lights per floor, no new shader stages, small uniform budgets.
  Art should get its richness from painting, not from effects.
- **Everything is embedded** in the build; nothing is loaded from disk at run
  time, so asset size matters (sprite sheets are stored as indexed PNGs).
- **Deterministic:** every floor, its dressing and its lights come from the
  run seed, so the same seed always gives the same pictures. That is what makes
  before/after judging possible.

## Working alongside the main development

- Development happens continuously on the branch `ccr-0aac5f81-70amxp`, which
  publishes the live build. Several changes land there each day.
- **If you add files, add only, under `art/incoming/`** (for attack art:
  `art/incoming/attacks/`, as `docs/ATTACK_ASSETS.md` describes). Do not edit,
  move, rename or delete anything else: not code, not existing art, not tools,
  not other docs.
- **Push your additions to your own branch** (for example
  `incoming-attack-art`), not to the development branch, so the two never
  collide. They will be merged and wired in (run through the tools, timed,
  judged) by the main development.
- Include, with every image, the prompt or description that made it, so it
  can be remade or varied.
