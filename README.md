# Recurrent

*An RPG for busy people.*

Recurrent is an open-source, minimalist, first-person dungeon crawler roguelike
in the spirit of the classics of the early 1990s: grid movement, 90° turns,
real-time combat, and an endless seeded labyrinth.
Pick it up, play an area, put it down.

![A zombie shambles down a sandstone corridor (seed 7)](docs/screenshot.png)

Built with Rust and [Bevy](https://bevy.org). Renders at about 240 rows
(320×240 in a 4:3 window), scaled up by whole pixels to fill the screen; a
wider window shows more to the sides. Runs on Linux, in the browser, and on
Android handhelds.

## Run

```sh
cargo run --release                 # random seed
cargo run --release -- --seed 42    # a specific dungeon
cargo run --release -- --auto       # let it play itself
scripts/build-web.sh                # browser build in target/web/
scripts/build-android.sh            # APK (needs the Android SDK + NDK)
```

On the web, `?seed=42` and `?auto` in the page URL do the same as the flags.
Every push to the default branch that passes the tests publishes the web
build to GitHub Pages (CI's `pages` job), at the organisation's Pages
address followed by `/Recurrent/`.
See [docs/PLATFORMS.md](docs/PLATFORMS.md) for web and Android details and
[docs/TOOLCHAIN.md](docs/TOOLCHAIN.md) for versions and Linux packages.

## Controls

| Action        | Keyboard          | Gamepad              |
|---------------|-------------------|----------------------|
| Forward       | W / ↑             | D-pad ↑, left stick ↑ |
| Back          | S / ↓             | D-pad ↓, left stick ↓ |
| Turn left     | Q / ←             | D-pad ←, left stick ← |
| Turn right    | E / →             | D-pad →, left stick → |
| Strafe left   | A                 | LB, right stick ←    |
| Strafe right  | D                 | RB, right stick →    |
| Attack        | Space / F         | A                    |
| Change weapon (sword, scepter, gauntlets) | T | RT  |
| Shoot an arrow | V                | X                    |
| Auto mode on/off | P              | Y                    |
| Map: corner, full, hidden | Tab | LT (tap)            |
| Spark / Chain Lightning / Lightning Bolt | Z / X / C | B / LT+B / LT+X |
| Psionic Blade / Magic Hammer | B / N   | R3 / L3              |
| Spark Barrage (hold) | G          | LT+Y                 |
| Drink a Health Potion | 1         | LT+A                 |
| Equipment screen | I              | Start (tap)          |
| Sound on/off  | M                 |                      |
| Pause / resume (Attack resumes too) | Esc | hold Start; a tap resumes |
| Restart (new seed) | R twice (once, or Attack, when dead) | Select / Back, twice |
| Controls card | H / F1            |                      |
| Full screen (desktop) | F11       |                      |

On a gamepad, holding LT turns the four face buttons into the potion and
three more spells; tapped, LT opens the map. Start tapped opens the equipment
screen, and held for a moment it pauses. A tap counts as you let go.

Hold a direction to keep walking; hold Attack to keep swinging at whatever
stands in front of you (with nothing there it waits; a fresh press still
swings at the air). Let go and
the walk glides to a stop on the cell ahead, or on the one after if you let
go just before reaching a cell. Taps move one cell and are buffered when
made mid-step. The world holds still while the full map, the
equipment screen or a level-up is up, and when you pause; losing the window
(or hiding the browser tab) pauses too. Esc also closes the equipment
screen and the full map.

## Combat

Real time, on cooldowns. Each swing costs Chi (the jade bar), which refills
on its own; swing too eagerly and you'll be left flailing. Enemies sleep until
you come close, then chase. When one is next to you it **winds up** (rears up
and glows orange) before it strikes:

- **Step away** during the wind-up and the blow misses.
- **Hit it** during the wind-up and it staggers, cancelling the strike: it
  flashes white, the blow rings heavier, and your weapon bites a moment
  longer.

You carry three weapons: the worn sword in hand, and a **gilded scepter** and
the **rune gauntlets** at your belt. T (pad: RT) changes to the next; the one
comes down, the other up, and you can't swing for that quarter second. The scepter is heavier: a
swing costs a little more Chi (3.5 against 3) and the next comes later
(0.75 s against 0.5), but it hits half as hard again (3 to 6 against 2 to
4), and a blow during a wind-up staggers a third of a second longer. Swings
vary: the sword cuts five ways (a broad forehand, a rising backhand, an
overhead chop, a thrust and a cut), the scepter three (an overhead smash, a
side sweep and a cross), each swing a different one from the last. The
gauntlets jab left and right, quick and light (0.35 s, 1.75 Chi, 1 or 2 a
hit); each jab that lands lights a rune, and with both lit the next blow is a
double punch (4 to 6) that staggers and knocks a foe back. Auto mode fights
with the sword or the gauntlets.

A blow lands the moment you press Attack, but you see, hear and feel it
when your weapon gets there, about a tenth of a second later: the flinch,
the sound, the gold and the death all wait for that frame, which holds a
moment as it bites.

No numbers: you see a blow land. A shockwave ripples out through the
creature from where it was struck, bending its picture as it passes; the
body shudders and is knocked back a step. Harder blows ripple wider and
knock it further, so a spark is a tremor and a crushing blow a jolt.

Health (red bar) does not regenerate. Reach zero and you die; press Attack to
rise again in a fresh dungeon.

The dead dissolve like apparitions in a dream: they pale, drift up and come
apart pixel by pixel, leaving a pool of **gold** where they stood (more for
tougher creatures and deeper floors) and sometimes a **Health Potion**
(about one kill in seven), which heals 10; press 1 to drink one (not at
full health: it would be wasted, so it stays in the bag).

Walk over a pool to take everything in it (up to nine potions). Your
purse shows beside your level and your potions on the belt above it, with
the key that uses them. Loot left behind stays behind when you pass through
an arch. Auto mode picks up nearby loot it has room for and uses items when
they help.

## Spells

Six spells, cast from the off hand, each costing Chi and with its own
short cooldown. Damage grows by one every six levels.

| Spell | Key | Chi | What it does |
|---|---|---|---|
| Spark | Z | 2 | a faint flurry of 3 to 5 little hits (1 each) on the first foe straight ahead, up to 3 cells away |
| Chain Lightning | X | 5 | strikes the nearest foe within 4 cells, then arcs on to up to three more nearby: 5, 4, 3, 2 damage |
| Lightning Bolt | C | 4 | a straight bolt 6 cells down your line of sight, through everything in it: 4 damage each |
| Psionic Blade | B | 6 | conjures a blade of violet light in place of your weapon for 5 swings (hit or miss): 6 to 9 a hit, as quick as the sword, and the swings cost no Chi; then it comes apart and your weapon is back. Casting again renews it |
| Magic Hammer | N | 3 | throws a hammer down the line that thwacks the first foe (5 to 7) and flies back to your hand. Two can be in the air at once: tap twice, thwack thwack |
| Spark Barrage | G (hold) | ½ a spark | hold it to hose about eleven little sparks a second down the line, each a missile of its own (1 damage) |

The spell slots (top right, above the bow's) dim a spell you can't afford
and shade it while it cools down. Spark and Chain Lightning fizzle, costing
nothing, with no one to strike; a bolt always flies. Auto mode casts too:
chain or bolt into crowds, Spark at what's coming, always keeping Chi for a
swing.

The art is placeholder pixel art from `tools/make_spell_art.py`, in
`crates/zrpg/assets/spells` and `assets/items`: the icons, four frames of
spark particles and a 64×16 lightning strip that repeats along each arc.
Repaint any of them at the same size. `cargo run -p zrpg --example
spellbook` casts each spell at a row of creatures (`--shots DIR` saves
stills).

## Equipment

Press I (gamepad: Start) for the equipment screen, an old paper doll: your
figure in a lit alcove, ringed by eleven slots (bow, helmet, quiver,
necklace, armor, right and left hand, gloves, belt and two rings), with
your stats beside it. The arrows move between slots and show what each
holds (the right hand: the weapon in it, and the one T changes it for);
the world holds still until you close it. You start with the sword in your
right hand and the gilded scepter and rune gauntlets at your belt, the torch in your left, and
a hunting bow and quiver; the other slots wait for gear (none drops yet).

The rules are in `zrpg_core::equipment`; the screen is
`crates/zrpg/src/equipment.rs`. Its art (the stone backdrop, the figure,
the slot frame, a faint outline for each empty slot and the sword, scepter
and torch icons) is placeholder pixel art from
`tools/make_equipment_art.py`, in
`crates/zrpg/assets/equipment`; repaint any of it at the same size.

## Archery

Press V (gamepad: X) to loose an arrow down your line of sight: the weapon
in your hand is put away while you draw and loose, and comes back up after.
The arrow really flies (fourteen cells a second, up to eight cells), so a
creature can step
into its path or out of it, and it strikes the first one it meets for 3 to
5 (more with level). Shooting costs no Chi, only arrows: you start with 15
and the quiver holds 60. An arrow that misses falls where it stops,
against a wall or spent, and usually lies there whole to be picked up
(walk over it); one that hits sometimes drops out of its target; kills
sometimes leave a few. The bow's slot, left of the spells, shows the
arrows left and shades while you nock the next. Auto mode shoots at
anything coming down the line ahead.

The rules are in `zrpg_core::archery`; the arrow in the air is drawn from
simple shapes in `crates/zrpg/src/archery.rs`; the bow, quiver and lying
arrows are placeholder art from `tools/make_archery_art.py`.

## Dreams

The run passes through dreams: the first just past the ruins, and one
between every two stages after that. Each is built from Bodai's Dreamscape modular kits
(`art/kits/dreamscape-modular-v1`, 54 themes plus the sandstone; read
`MODULAR_ASSET_HANDOFF.md`, then extract with
`python3 tools/extract_dreamscape_assets.py --with-sources`).

Most are **patchworks**: rooms from contrasting kits (tatami house, toy
world, clockwork, sunflower sanctuary, aquatic laboratory, golden plains,
the mindglass sanctum and more) chained through ordinary doorways.

- Crossing a threshold, the haze, the sky colour and the light ease into
  the next room's own.
- Now and then an exhibit has strayed in from another kit entirely: a
  clockwork console in the crypt, a crystal obelisk on the plains.
- On longer floors a room you passed comes back later, the same, but with
  one thing changed.
- Each run shuffles every dream and takes them in turn, so no two runs
  dream alike and none repeats until a run has seen them all.

One is hand-laid from a single kit: the **Mindglass Sanctum**, dark violet
stone and crystal, where an astral ring at the end of its long hall is the
way on.

The dungeon's six stages wear kits too, one each, so a single glance tells
you where you are (`tools/make_stage_kits.py`):

| Stage | Kit | What you see |
|---|---|---|
| Crypt | crypt-catacombs | lavender-grey ashlar, small bevelled flagstones, dressed-stone ribs and trims, carved grave slabs (painted for it: `tools/make_crypt_stage.py`) |
| Catacombs | bone-cavern | dull grey rock, tiles inlaid with ivory, panels carved in the rock itself |
| Tombs | desert-life-sanctuary | ochre glyph ashlar, terracotta flags, gilded tree-of-life panels |
| EmberDeep | volcanic-wildlands | basalt over glowing lava paving, a pumice ceiling |
| Haunted | gothic-night-castle | silver-blue ashlar, grid tiles, tracery, crimson damask |
| FallenKeep | armory | slate ashlar, crazy-paved flags, an oak-and-iron ceiling, gunmetal panels |

Carved panels hang only on a whole stretch of wall, never where a torch
might, and some open floors carry a panel set into them; every area's way
on is an arch cut from the place's own wall and built of its own members,
and the trims are cut from a band of the kit that wraps without a seam.

Every piece takes the light, hue and value of what it sits on, as the
pieces of the fallen keep's corridors do: no panel, trim, arch or glow
carries a light, a colour or a brightness of its own. The stages built to
that rule (`depth::integrates`) are the catacombs, the ember deep and the
fallen keep. For them the kit tool caps each piece's gain so it is no
lighter than its wall (in perceived lightness), sets each trim's band at its
wall's lightness, recolours the catacombs' carvings and members into their
rock, with its grain and its own colours, and cuts each arch's ring in its
members' value. In the game their carved panels are set a little way into
their walls in a frame of the wall's stone with a shaded joint (the keep's
riveted iron panels keep their whole face, their ends shaded where they
meet the stone), floor panels are cut into the floor's light with a dark
hem, and the arch and vines take the baked light of the wall they belong
to. The trims take the light of the wall beside them, cut where the wall
is, so a corner's shade stays in the corner and a lit wall's trims are lit;
they are dark only along their joints. The keep's oak trims and its bracken
keep the flat shades they had: baked, a blind judge saw dark stripes along
its seams and a dead plant in the corridor the owner holds up as the bar.
What glows in a fissure lights the stone round it in two steps and is
graded with distance as light is, keeping its colour; the keep's windows
are set back in a reveal of their stone, its cold light on them. The crypt
and the haunted halls are left to their own loops, and the tombs stay as
they were, which a blind judge preferred (`piece_rule.rs` holds the tests).

`tools/make_patchwork.py` builds the patchworks (and `make_dreamscape.py`
the sanctum) from the kits' modules, following their contract: metres and
pivots as authored, materials bound by role name (organic modules take
the stone, bark or leaf surface that fits, with their UVs rebound), and
walkability from the layout, never the meshes. Nothing is written unless
every floor passes: the 1.2 m lane with 2.4 m headroom clear on every
walkable edge (doorways open), every cell reachable, symmetric edges, and
no more than 45k triangles. `cargo run -p zrpg --example visit -- --depth 2
--dream N` starts a run in dream N (0 is the sanctum). Runs saved before
the dreams keep their floor numbers.

## The ruins and what lives beyond

A run starts in sunlit sandstone ruins: a roofed corridor, an open junction,
a bridge over a pool (or wade through the pool's southern half), and a statue
chamber where a gate at the statue's feet leads on. Two smouldering undead
keep watch. Beyond it, every area is generated, and each brings creatures
from a growing cast: zombie and skeleton warrior from the area just past the
ruins, mummy and undead from the one after, ember skeleton and wraith a step
deeper, skeleton knight, inner demon and royal mummy deeper still, and the
demon knight only once you are well on. Each kind has its own health, pace
and blows.

The ruins, the nine animated creatures and the sword in your hand come from
the asset kits in
`art/kits` (see `ASSET_HANDOFF.md`). Their animations are generated
prototypes: the game uses their four views, walk or hover cycle and three
attacks, but the core alone decides when a blow lands, and the attack frames
are stretched to meet it. There is no death animation in the kits; creatures
collapse as the zombie does. The sword's broad swing is retimed the same
way: a blow lands the moment you press Attack, so its wind-up is cut short
and the whole swing fits inside the half-second before the next. Its other
cuts, the scepter and the bow in your hands are paintings made for the game
(`tools/make_weapon_view.py`, with the timings in `tools/weapon_view.json`),
in the sword's own hand and sleeve; `cargo run -p zrpg --example armory`
plays every attack, a hit, a stagger, a kill, a change of weapons and a shot
frame by frame (`--shots DIR` saves them).

## Stages, levels and abilities

**Stages.** Beyond the ruins, every four areas is a new stage: the Crypt, the
Catacombs, the Tombs, the Ember Deep, the Haunted Halls or the Fallen Keep.
Each run shuffles their order. Each stage has its own inhabitants, haze,
torchlight and wall dressing, and is announced as you arrive. Areas grow
larger and busier the further you go.

**Levels.** Kills give XP (more for tougher creatures and deeper floors), up
to level 36. The bar under Chi fills towards the next level.

**Abilities.** Each level offers three random abilities; take one. The world
waits while you choose (left/right to pick, Attack to take). There are
fourteen, most of which stack a few times: more Health or Chi, faster
Chi, sharper or cheaper or quicker swings, less damage taken, dodging,
crushing blows, healing from kills, regeneration, more XP, more healing per
floor, longer staggers.

**Auto mode banks them.** The bot never chooses for you: while it plays,
level-ups wait, shown as `LV 7 +3`. Take control (move or attack) and choose
them one by one.

**Saving.** The run is saved as you go (every few seconds, every floor, and
when the app is put away) and resumes when you come back, auto mode,
waiting level-ups and the map you have explored included. Death ends the run and its save: everything
starts again from level 1. Runs with a chosen seed or a script don't save
unless `ZRPG_SAVE_DIR` names a folder for them.

## The way on

There is no going down: the labyrinth goes on, on the level, one area after
another. Every area ends in an arch at the back of a short pocket, as far
from where you came in as the area allows, picked for the longest straight
approach. It is built from the place's own wall and members (`ways.rs`),
lit in the colour of where it leads, and through it you glimpse the next
place's stone and its light.

Walk into the arch to go through: a step into its cell toward it carries
you on in, as does pressing forward while standing in it facing it; backing,
strafing or turning in never does, and once you have started through, a
blow wound up beside you misses. The eye glides into the arch, and the
world dissolves into the next: the last picture of the old area holds over
the new one and dithers away pixel by pixel, leaning a little toward the
next place's colour on the way, briskly within a place and a touch slower
into a new one (from the press to the new area clear in about 0.8 s). The
next area is made as you near the arch (and, where the renderer allows,
its drawing readied out of sight), so the step through is quick, and
nothing in it stirs until it is wholly in view, nor notices you for a
second after unless you strike first; a swing, shot or spell pressed while
it comes into view does nothing. A resumed run's creatures likewise wait
until it has come into view. You arrive in a niche, at least four
steps from anything living, the arch you came through sealed at your back,
the old place's light lingering on it a moment. Coming into a new place (a
stage's first area, or a dream) its name rises as the old picture
dissolves; within a place only the change of light tells you. A run's
start and a resume dither in out of the place's own colour. Each arch you
pass through heals 5 Health. The labyrinth never runs out, and a seed
always gives the same areas.

## Sound

Every sound is synthesized in code, from oscillators, noise and filters
(`crates/zrpg/src/synth.rs`); no audio files ship with the game. Footsteps on
stone, the sword's whoosh and its impact on bone, a tired breath when you're
out of Chi, two steps into an arch's passage with a rush of air through it
(and every arch breathing where it stands), and torches that crackle.
Zombie sounds come from where the zombie is (panned, fading with distance): a
hiss when one notices you, a shuffle as it comes, and a rasping groan for
exactly as long as its wind-up, so you can dodge by ear.

Under it all, each place has a quiet sound bed of its own. A bed is air,
water, stone, timber, metal and tone, and never a voice or anything like
one:

| Place | Always there | Now and then |
|---|---|---|
| Ruins | a light wind | gusts, dry leaves stirring, the pool lapping |
| Tombs | a very low tone in dry, still air | sand trickling; the stone itself sounding, deep and rare |
| Crypt | cold air and a faint low drone | single slow drips with a short echo |
| Catacombs | a low cave resonance, water trickling far off | drips at uneven intervals with long tails; a drop into water |
| Haunted halls | a thin cold draught and a glassy shimmer, barely there | the draught swelling; rarely a chain, or old iron, a long way off |
| Fallen keep | a soft wind through the gaps | timbers ticking and settling, gusts; rarely a far clink of metal |
| Ember deep | a deep rumble, vents hissing | the rumble swelling, a vent letting go, rock ticking as it cools |
| Sanctum and dream rooms | a slow, warm tone | soft glints of glass; the tone swelling |

What is always there is one long loop (24 to 32 seconds, of steady stuff
only, so neither its join nor its coming round is heard; its level wanders a
little, with no period). What comes now and then is played at random
moments, in varied takes, pitch and loudness, from somewhere around you, far
ones duller: never more than two at once, never the same take twice
running, so nothing repeats on a beat. The beds are quiet, 11 dB or more
under a footstep. Passing through an arch cross-fades one place's bed into the
next over a second and a half; a pause stops the bed and resuming brings it
back; M mutes it with everything else. On the web it starts, from silence,
with the first key or tap, as all sound does there.

The effects are synthesized at startup. A bed is synthesized while you walk
the area before its place (its loop, its one-shots and their sounds, a part
a frame, with the rest of the next area: `ahead.rs`), or, at a run's start
or a resume, when its place is entered (10 to 50 ms on a desktop, 20 to 110
ms in a browser); it is let go once the next has taken over, so at most two
are held, the one playing and the one made ahead: 26 to 65 seconds of sound
each, 2.3 to 5.7 MB as 32-bit samples.

`cargo run -p zrpg --example sfx` writes every effect to `target/sfx/` to
listen to, with a minute of each bed as the game plays it (`bed_ruins.wav`
and so on, in stereo), each bed's loop and each of its one-shots.

## Auto mode

Press P (gamepad: Y) and the game plays for you: it hunts awake enemies
while healthy, staggers wind-ups and backs out of blows it can't stop, and
heads for the way on when hurt, turning to face its arch and walking in. It picks itself up after dying. Press any key
that plays (a move, an attack, a spell, the bow or a potion) to take over
again; press P to hand back. The bot lives in
`zrpg_core::auto` and only issues the same commands a player can.

## Layout

```
crates/
  zrpg_core/     Portable rules: map, generator, RNG, movement, combat, enemy
                 AI, auto-mode bot. no_std, no deps, no Bevy.
  zrpg/          Bevy front-end (library + desktop/web binary): low-res screen,
                 level meshes, camera, billboards, HUD, input.
  zrpg_android/  Android entry point (GameActivity).
android/         Gradle project that packages the APK.
web/             Page that hosts the browser build.
art/             Source art (references).  tools/  Asset scripts.
docs/            Toolchain and platform notes.
```

Each frame the front-end sends player `Command`s into `zrpg_core::Game`,
calls `Game::tick(dt)`, and animates the `Event`s that come back. All tuning
numbers live in `tuning` modules in `zrpg_core` (`game.rs`, `enemy.rs`).
Gameplay never touches Bevy; Bevy never decides gameplay.

## Development

```sh
cargo test                                   # rules, bot, mesh sanity checks
cargo run -p zrpg_core --example ascii 7     # print generated floors as ASCII
ZRPG_SCRIPT="w e shot quit" cargo run        # scripted input + screenshot (zrpg-0.png)
cargo run -p zrpg --example sfx              # write every sound, and a minute of each sound bed, to target/sfx/
cargo run -p zrpg --example bestiary         # parade every creature (--shots DIR saves stills)
cargo run -p zrpg --example spellbook        # cast every spell at a row of creatures
cargo run -p zrpg --example visit -- --depth 2  # start a run on any floor (the sanctum is 2)
python3 tools/make_dreamscape.py             # Dreamscape kit -> the Mindglass Sanctum
python3 tools/make_patchwork.py              # Dreamscape kits -> the patchwork dreams
python3 tools/make_stage_kits.py             # Dreamscape kits -> the six stages' skins + src/stage_kits.rs
python3 tools/look_metrics.py BEFORE AFTER   # light and colour of lookbook shots, compared
python3 tools/look_planes.py SHOT --near x,y,w,h --mid x,y,w,h --far x,y,w,h   # a view's near, middle and far planes
python3 tools/make_props.py                  # painted prop sheets -> assets/props + src/prop_sheets.rs
python3 tools/paint.py gen NAME --prompt-file P   # paint art with OpenAI's image models (keeps provenance)
python3 tools/make_spell_art.py              # placeholder spell and potion art
python3 tools/make_equipment_art.py          # placeholder equipment screen art
python3 tools/make_archery_art.py            # placeholder bow, quiver and arrows
python3 tools/extract_asset_kits.py          # unpack art/kits/archives (needed by the two below)
python3 tools/make_ruins.py                  # ruins kit -> assets/ruins + zrpg_core/src/ruins.map
python3 tools/make_creatures.py              # creature kits -> assets/creatures + src/sheets.rs
python3 tools/make_sword.py                  # sword kit -> assets/sword.png
python3 tools/make_sprite.py art/zombie-reference.png crates/zrpg/assets/zombie.png --height 64
python3 tools/make_textures.py --preview sheet.png   # regenerate the environment textures
```

Art is made from the references in `art/` (see [art/README.md](art/README.md)):

- `make_sprite.py` turns a large reference on a black background into a
  game sprite: background removed, narrow gaps closed, downscaled to a small
  palette with binary alpha and a dark outline.
- `make_textures.py` samples colour ramps from the environment reference's
  texture palette and generates seamless 64×64 tiles from them: sandstone
  walls (plain, mossy, cracked, carved), diamond floor tiles, ceiling slabs,
  dressed stone for trim and sills, vine and fern cutouts,
  and wall torches. Each
  texture comes with a height field, from which it derives a **normal map**
  and an **ORM map** (ambient occlusion + roughness): matte sandstone, worn
  glossy floor tiles, damp moss.

Walls carry real trim: a chamfered baseboard where they meet the floor and a
stepped crown molding with a cove under the ceiling, extruded along every
wall and mitred at inside and outside corners.

Everything is embedded in the binary, so no platform loads files at
runtime. Floors are dressed per seed (which walls are mossy or carved, where
vines and ferns grow, where torches burn), and contact shadows are baked into
vertex colours.

## Light

The player carries a flickering torch, held up and to the right so its light
rakes across the stonework; up to four wall torches per floor light their
surroundings. Materials are lit (PBR) with normal and roughness maps, so
block edges, joints, carvings and floor bevels catch the light as you move.
Shadows are cool, torchlight is warm. It stays cheap: no shadow maps, a
handful of point lights, Reinhard tonemapping, all at 320×240.

Distance does three things (tunable in `crates/zrpg/src/atmosphere.rs`):
colours **desaturate** toward a cool grey, surfaces **darken** beyond what
the light falloff does, and a dusty **haze** (exponential-squared fog)
swallows the far end of a corridor. The first two are a small shader that
extends Bevy's standard material (`depth_grade.wgsl`); torch flames skip it
all and burn through the dark.

The screen's corners fall into shadow (less so in the sun). The weapon in
your hand is lit by where you are: sunlight in the ruins, and below, the
stage's torch colour, flickering with your torch. It sways a pixel or two
as you breathe and bobs with each step. And the air is never quite empty
(`crates/zrpg/src/motes.rs`): pollen in the sunlit ruins, dust turning in
the torchlight, gilded dust in the tombs, falling ash in the fallen keep,
embers rising in the ember deep, pale wisps in the haunted halls.
`cargo run -p zrpg --example tour` visits the first floor of every stage.

The stages are built for depth (`crates/zrpg/src/depth.rs`): ribs cross
their ceilings every two cells down a corridor, at every corridor mouth and
at intervals across rooms, each stage in its own form (timber joists on
posts in the fallen keep, round stone ribs in the crypt, pointed ones in
the haunted halls, heavy lintels on battered piers in the tombs, rough rock
in the catacombs, basalt teeth in the ember deep), built members with a lit
face, a light lower edge and a dark underside; and a few niches (some lit
from within), burial shelves, barred grates and glowing fissures are set
into the walls, what glows tinting the stone round it. The crypt and the
haunted halls are vaulted in bays between their ribs, round in one and
pointed in the other, and the catacombs' roof is hewn out of the rock. Shade
is baked where surfaces meet, soot above every flame, grime low on the
walls. Every long corridor is lit for its own sake: a light on the wall it
ends in, another in its middle (`rig.rs`). Creatures stand in a pool of
shade (`contact.rs`), low mist lies on the floors of the damp stages and a
veil of heat round the ember deep's vents (`mist.rs`), dust glitters in
moonbeams and under lanterns, and down there the torch in your hand is
hooded: it lights what is ahead of you and only spills on the walls beside
you, a dimmer frame to look through.

The crypt goes further. All its light is wax candles: clusters on stone
ledges, and stubs left burning in most of its burial shelves, whose stone
shows by their light. Its light is laid in steps that meet in an ordered
dither on the picture's own pixels (`depth_grade.wgsl`), so a pool of
candlelight is rings of cream and violet as painted, not a smooth bloom;
and the walls, jambs and pilasters right beside you keep a quarter of
their light, a dark frame round the candlelight you walk toward.

## Status

Vertical Slice 0.1 is complete; since then: web and Android builds, auto mode,
the zombie, the sandstone-temple look with torchlight and atmosphere,
synthesized sound, the sunlit ruins entrance, nine animated creatures and a
first-person sword from the asset kits.

### Vertical Slice 0.1

- [x] Connected, seeded 12×12 floors (rooms + corridors)
- [x] First-person walls, floors, ceilings at 320×240
- [x] Grid movement, turning, strafing, collision
- [x] Keyboard and gamepad
- [x] Billboard enemy that approaches and attacks
- [x] Player attack, Health and Energy (now Chi) HUD
- [x] An arch on to the next area
- [x] Death and instant restart

## License

Apache-2.0. The full text is in [LICENSE](LICENSE).

The artwork is a work in progress and isn't offered under this licence yet.
