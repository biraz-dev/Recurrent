# Attack animation assets: a brief for outside artists and image tools

Start with `docs/COLLABORATOR_CONTEXT.md` for the project as a whole. This document is for anyone (a person or an image-generation assistant) making
new art for attack animations in this game. It says what the game draws, at
what size, in what style, and where to put new files so they can be wired in
later.

## The one rule: add, never change

- **Only add new files**, and only under `art/incoming/attacks/` (create it).
- **Do not edit, move, rename or delete anything else in the repository**:
  not code, not existing art under `art/` or `crates/zrpg/assets/`, not tools,
  not docs other than files you create in `art/incoming/attacks/`.
- The game's own tools (`tools/make_weapon_view.py`, `tools/make_fist_view.py`,
  `tools/make_creatures.py`) turn paintings into the atlases the game loads.
  A maintainer will run them on your work; you do not need to.

## What the game looks like

- A first-person, grid-based dungeon crawler. The picture is drawn at about
  **320 x 240 pixels** (4:3) and scaled up by whole pixels, so every pixel you
  paint is seen as a big square. Anything finer than a pixel at 320 x 240 is
  lost.
- **Style: low-resolution, hand-painted pixel art.** Clear silhouettes, a thin
  dark outline, chunky stepped shading (a few tones per material, not smooth
  gradients), and visible grain: small texel-level variation inside each
  surface, never flat fills. No anti-aliased soft edges, no glow halos, no
  photographic or 3D-rendered look, no text, no logos.
- **Light: one light, from the upper left.** Highlights sit on upper-left
  edges; shadows turn toward a deep warm umber; the deepest darks are near
  black.
- **Colour: restrained.** Each weapon gets one accent (the sword's steel and
  gold; the scepter's deep blue enamel and gilt; the gauntlets' runes). The
  game reduces each weapon to a **32-colour palette**, so keep the colour count
  modest.
- **Original designs only.** Do not copy characters, weapons, logos or
  signature motifs from any existing game, film or artist. No skulls-and-
  crossbones motifs (the owner finds them over the top).

Look at these in the repository before painting (read them, do not change
them):

- `crates/zrpg/assets/sword.png` and `crates/zrpg/assets/weapons/sword_moves.png`:
  the sword at rest and its cuts.
- `crates/zrpg/assets/weapons/mace.png`: the war scepter (idle, overhead smash,
  side sweep, low cross-body sweep, lowered and recovery frames).
- `crates/zrpg/assets/weapons/bow.png`: the bow's draw and release.
- `crates/zrpg/assets/weapons/fists_*.png`: the rune gauntlets (hands, rune glow,
  lightning, sparks).
- `art/generated/mace-*/` and `art/generated/sword-*/`: the source paintings,
  each with a `.json` beside it holding the exact prompt that made it. Those
  prompts are the best model for new ones.

## Kind 1: first-person weapon attacks (the player's own arm)

This is the main need. The player sees their own right hand and weapon at the
bottom right of the screen.

**The canvas.** Paint each pose as a whole **4:3 screen** (for example
1280 x 960, which the tool reduces to 320 x 240) on a **transparent
background**. The frame is the screen: whatever falls outside it is cut off.

**Fixed elements in every frame:**

- The **bare right hand** (tan skin) and a **plain charcoal wool sleeve**. Every
  weapon is held in this same hand and sleeve; match the sword's.
- The forearm **always enters from the lower right or the bottom edge**.
- One weapon only, the same size as in its rest pose. Nothing else: no
  scenery, no floor, no cast shadow, no second hand (the gauntlets are the one
  two-handed exception), no border.
- At rest the weapon sits **low at the right**, off the screen centre, so it
  does not hide the view.

**Poses and timing.** An attack is a short sequence of poses. The game's rules:

- A swing lands the instant Attack is pressed, so the **contact pose must show
  within about 80 to 110 ms** of the press.
- **Every attack must end by 450 ms** (the next swing is allowed 500 ms later,
  as little as 300 ms with upgrades).
- Typical shape: wind-up (optional, very short) -> **contact** (the blow
  landing, through the lower centre of the screen) -> follow-through -> the
  weapon leaves the view or lowers -> it rises back to rest.
- 4 to 8 poses per attack is right. A pose can be reused (the scepter reuses
  its "lowered", "return_low", "rise" and "settle" poses for both attacks).

**For each pose, describe in words** where the fist and the weapon's head are,
as fractions of the screen ("the fist about 66% across and 60% down; the head
50% across, 78% down, pointing down and left"). This is how the existing
prompts register poses with one another; see `art/generated/mace-smash/*.json`.

**Deliver** one folder per weapon under `art/incoming/attacks/<weapon>/`:

- one PNG per pose, transparent background, 4:3;
- a `manifest.json` in the shape of an entry of `tools/weapon_view.json`'s
  `weapons` list, for example:

```json
{
  "name": "warhammer",
  "design": "what it is: materials, accent colour, silhouette, and why it reads at 320 x 240",
  "frames": [
    {"name": "idle", "source": "idle.png", "note": "held low at the right"},
    {"name": "raise", "source": "raise.png", "ms": 100, "note": "overhead, head partly out of the top"},
    {"name": "contact", "source": "contact.png", "ms": 50, "contact": true, "note": "head driving down through the lower centre"},
    {"name": "follow", "source": "follow.png", "ms": 60},
    {"name": "lowered", "source": "lowered.png", "ms": 50},
    {"name": "rise", "source": "rise.png", "ms": 60},
    {"name": "settle", "source": "settle.png", "ms": 50}
  ],
  "attacks": [
    {"name": "smash", "about": "one line on the motion", "frames": ["raise", "contact", "follow", "lowered", "rise", "settle"]}
  ]
}
```

- the prompt (or a description of how each pose was made) for each image,
  in a `prompts.md` or a `.json` beside each PNG, so the art can be remade.

Optional extras the game can use: a separate **effect layer** per pose (motion
smears, sparks, a glowing rune) as its own transparent PNG with the same
framing, named `<pose>_fx.png`. Keep effects pixel-crisp, not soft glows.

## Kind 2: creature attacks (enemies)

Enemies are sprites seen from the front, back, left and right. Each creature
has one locomotion action and **three attacks**, **6 frames each**, painted
standing on a shared ground point.

- Existing sheets: `crates/zrpg/assets/creatures/*.png` (open one to see the
  layout: 6 columns of frames, 16 rows = 4 views x 4 actions; each cell is
  256 x 160, cut from a 256 px master frame whose feet stand at pixel
  (128, 232)).
- New creature attacks: paint each frame on a **transparent 256 x 256
  canvas**, feet on the ground point **(128, 232)**, the creature at the same
  size as the existing frames of that creature, front view first (the others
  if you can).
- Deliver under `art/incoming/attacks/creatures/<creature>/<attack>/`
  as `front_0.png` to `front_5.png` (and `back_`, `left_`, `right_`), with a
  short `about.md`: what the attack is, which frame is the hit (contact), and
  rough timings.
- The same style rules apply: chunky pixel shading, thin dark outline, one
  upper-left light, no soft glow, original designs.

## Checklist before you add files

- [ ] Only new files, only under `art/incoming/attacks/`.
- [ ] Transparent backgrounds; 4:3 for first-person poses; 256 x 256 with feet
      at (128, 232) for creatures.
- [ ] The same hand, sleeve, weapon size and light as the reference frames.
- [ ] Contact within about 110 ms; the whole attack ends by 450 ms.
- [ ] A manifest (first-person) or `about.md` (creatures), and the prompts.
- [ ] Original designs; no text, logos or skull-and-crossbones motifs.
