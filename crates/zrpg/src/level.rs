//! Turns a `zrpg_core::Map` into geometry: one mesh per material, so a whole
//! floor costs about a dozen draw calls. The ruins (see `ruins.rs`) are
//! built from their asset kit instead; only their way down comes from here.
//!
//! World layout: grid cell `(x, y)` spans `x..x+1` on X and `y..y+1` on Z,
//! floor at height 0, ceiling at `WALL_HEIGHT`.
//!
//! Dressing (which walls are mossy, cracked or carved, where vines hang, ferns
//! grow and torches burn) is picked from a hash of the floor seed and the
//! cell, so a floor always looks the same.
//!
//! Each dungeon stage wears its own painted kit (`stage_kits.rs`): walls,
//! ground, carved panels and structure from one Dreamscape theme, graded by
//! that stage's own [`Look`]. The kits are diffuse art only, so their
//! surfaces have no normal or roughness maps; only the classic set (the
//! original dungeon, and the stairs in the ruins and dreams) has them, and
//! the meshes carry tangents so those line up. Every surface is lit (see
//! `lighting.rs`).
//!
//! A stage floor's lights follow its light rig (`rig.rs`): candles,
//! braziers, lanterns, vents, grates, windows and the rest are built here
//! from the stage's own surfaces. The original dungeon keeps its torches.
//!
//! A stage floor also has its bays (`depth.rs`): ribs across its ceilings,
//! pilasters and posts on its walls, a few recesses set into them, and its
//! floor, ceiling and walls cut finer than a quad a cell, every vertex
//! baked with its shade. They are built into the same meshes as the rest;
//! the original dungeon is built as it always was.

use bevy::asset::RenderAssetUsages;
use bevy::math::Affine2;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use zrpg_core::rng::mix64;
use zrpg_core::{Facing, Floor, GridPos, Map, Place, Theme, Tile};

use crate::Run;
use crate::atmosphere::{GradedMaterial, Look};
use crate::depth::{self, Bays, Shade, Surface};
use crate::dreamscape::{self, DreamAssets};
use crate::lighting::{self, TorchAssets};
use crate::rig::{self, Fixture, Kind, Mount, at};
use crate::ruins::{self, RuinsAssets};
use crate::stage_kits::{self, KITS, StageKit};
use crate::textures::{self, Maps, env};

pub const WALL_HEIGHT: f32 = 1.0;
/// Stairs: a flight of steps going down from the near edge of their cell,
/// a quarter of a cell deep each: this many in the cell, a pit as wide as
/// it, then this many more on under its far side, in a tunnel that fades
/// into the dark. Through a doorway each is this much lower, a gentle
/// flight: seen from the cells before them, each step hides most of the
/// next, and at 0.05 the pit's showed as one lit sill from two cells off,
/// the tunnel's as a dark hole from one (a steeper flight drops out of
/// sight under the doorway's sill). Into the rock under a floor, this
/// much, so the tunnel's mouth is a doorway's height below the floor and
/// not a slot.
const STAIR_STEPS: usize = 4;
const TUNNEL_STEPS: usize = 4;
const STAIR_DROP: f32 = 0.035;
const STEEP_DROP: f32 = 0.1;
/// The lowest step of a flight under a floor: the ruins' seam fill lies
/// below it (`ruins::FILL_DEPTH`).
pub(crate) const UNDERGROUND_BOTTOM: f32 = -((STAIR_STEPS + TUNNEL_STEPS) as f32) * STEEP_DROP;
/// The tunnel's ceiling comes down this many times as steeply as its
/// steps: it closes in as it goes down.
const ROOF_FALL: f32 = 1.5;
/// The doorway both arch pictures paint (`tools/make_textures.py` and
/// `tools/make_stage_kits.py`, `arch`), in texture units: half its width,
/// and where its round head springs, from the top. The tunnel beyond is as
/// wide as the doorway.
const DOORWAY_HALF: f32 = 20.0 / 64.0;
const DOORWAY_SPRING: f32 = 30.0 / 64.0;
/// Light on the steps, per vertex: full where they start, this much at the
/// doorway, and this much by the end of the tunnel. Each tread is darker at
/// its near edge, in the shadow of the step above, and its edge, the
/// nosing, catches the light: the flight shows as lit edges going down
/// into the dark, from a cell or two off and in the darkest halls (where
/// the steps were half as bright, they vanished into the doorway's dark).
/// The tunnel's walls and ceiling fade from the next value to the last,
/// its end's: lit to the end, they framed it as a dark door. (The tunnel
/// cannot go on past its cell of rock, where the next cell may be open.)
const STAIRS_LIGHT: [f32; 3] = [1.0, 0.9, 0.45];
const TUNNEL_LIGHT: f32 = 0.6;
const TUNNEL_END_LIGHT: f32 = 0.03;
/// Where the stairs hold a lamp (`Dressing::stairs_lamp`): its flame stands
/// this far short of the tunnel's end, on the last step, and its light on
/// the stone right round it is this (linear, added).
const STAIRS_LAMP_IN: f32 = 0.1;
const STAIRS_LAMP_GLOW: [f32; 3] = [0.22, 0.08, 0.016];
/// ...and its light baked into the stone round it (`add_stairs`): from its
/// flame's heart, this far over its foot, out to this far; the stone's own
/// shade there lifted to this much at the flame, and the light this strong.
const STAIRS_LAMP_UP: f32 = 0.08;
const STAIRS_LAMP_REACH: f32 = 0.65;
const STAIRS_LAMP_PAINT: f32 = 0.55;
const STAIRS_LAMP_HEAT: f32 = 6.0;
const TREAD_SHADOW: f32 = 0.6;
const NOSING: f32 = 0.035;
const NOSING_LIGHT: f32 = 2.0;

/// Wall variants, in the order of `env::WALLS`: plain, mossy, cracked, carved.
const WALL_KINDS: usize = 4;
/// The share of the haunted halls' walls that are their second wall (the
/// mossy wall's slot: no stage grows moss).
const HAUNTED_SECOND_WALL: f32 = 0.42;
/// Chance of each wall variant except plain (cumulative order: carved,
/// cracked, mossy).
const CARVED: f32 = 0.04;
const CRACKED: f32 = 0.12;
const MOSSY_WALL: f32 = 0.22;
/// Floor variants, in the order of `env::FLOORS`: plain, mossy.
const FLOOR_KINDS: usize = 2;
const MOSSY_FLOOR: f32 = 0.3;
const VINES: f32 = 0.28;
/// Vines hang from the ceiling down to this height.
const VINES_BOTTOM: f32 = 0.35;
/// Decals sit this far in front of the wall so they never flicker.
pub(crate) const DECAL_OFFSET: f32 = 0.004;
const FERN: f32 = 0.2;
const FERN_SIZE: f32 = 0.42;
/// A panel set into the floor: this wide, centred in its cell. A rug lies
/// turned up to this much either way and up to this far off the middle
/// each way (`Dressing::rugs`): its corners keep inside its cell.
const INSET: f32 = 0.6;
const RUG_TURN: f32 = 0.12;
const RUG_SHIFT: f32 = 0.05;
/// A rug's shade is this much wider than the rug, and this dark round its
/// edge, falling off in steps (`rug_shade_image`).
const RUG_SHADE_WIDE: f32 = 1.22;
/// No two rugs lie within this many cells of each other (manhattan).
const RUG_APART: i32 = 3;
const RUG_SHADE: f32 = 0.62;
/// Wall torches: candidates per wall face, how many per floor at most, and
/// how far apart (in cells) they must be. A stage floor's light rig takes
/// the candidates as its fill, with its own count and spacing.
const TORCH: f32 = 0.1;
const MAX_TORCHES: usize = 4;

/// How a floor is dressed: the chance of each wall and floor variant, of
/// vines, ferns and torches. Each stage has its own mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dressing {
    carved: f32,
    cracked: f32,
    mossy_wall: f32,
    mossy_floor: f32,
    vines: f32,
    fern: f32,
    torch: f32,
    /// Panels set into the floor of open cells.
    inset: f32,
    /// Carved panels only on a whole stretch of wall (both trim ends flush),
    /// never where a torch might hang, and without vines over them.
    panels_mid_wall: bool,
    /// Windows are lancets of leaded glass (the haunted halls'), drawn by
    /// their own picture, not a plain slit crossed by mullions.
    lancets: bool,
    /// A lamp burns at the foot of the stairs, on their last step, and
    /// lights the end of the tunnel they go down in (the haunted halls'):
    /// the way down is a warm light at the end of its hall, never a black
    /// hole.
    stairs_lamp: bool,
    /// What lies in the floor is a rug (the haunted halls' damask), laid a
    /// little askew, not a panel set square into the floor.
    rugs: bool,
}

impl Dressing {
    /// The original dungeon's mix.
    const CLASSIC: Dressing = Dressing {
        carved: CARVED,
        cracked: CRACKED,
        mossy_wall: MOSSY_WALL,
        mossy_floor: MOSSY_FLOOR,
        vines: VINES,
        fern: FERN,
        torch: TORCH,
        inset: 0.0,
        panels_mid_wall: false,
        lancets: false,
        stairs_lamp: false,
        rugs: false,
    };

    /// A stage's mix, for its painted kit: carved stands for the kit's
    /// detail panels, cracked for its structure surface. No moss (the kits
    /// paint their own weathering); torch shares are the original ones.
    pub fn for_theme(theme: Theme) -> Dressing {
        let kit = |carved, cracked, inset, vines, fern, torch| Dressing {
            carved,
            cracked,
            mossy_wall: 0.0,
            mossy_floor: 0.0,
            vines,
            fern,
            torch,
            inset,
            panels_mid_wall: true,
            lancets: false,
            stairs_lamp: false,
            rugs: false,
        };
        match theme {
            // Damp burial vaults: frieze panels, ferns and vines.
            Theme::Crypt => kit(0.2, 0.1, 0.2, 0.3, 0.18, 0.1),
            // Tunnels of teal rock, carved bone plaques on the walls but
            // none in the floors (pale under a lantern, one read as a
            // wooden hatch), little grows. No rib bone on the walls: its
            // long grain read as timber, a wall of it as a lining of
            // boards, however pale.
            Theme::Catacombs => kit(0.15, 0.0, 0.0, 0.05, 0.03, 0.1),
            // Sealed royal tombs: gilded panels, well lit.
            Theme::Tombs => kit(0.3, 0.08, 0.15, 0.03, 0.02, 0.16),
            // Hot, cracked depths: bare, many fires.
            Theme::EmberDeep => kit(0.12, 0.15, 0.0, 0.0, 0.0, 0.18),
            // Cold gothic halls, swept and still: crimson damask hung on
            // the walls and laid as rugs, a blind arcade here and there,
            // lancet windows, and nothing green (red cloth is the one
            // colour). Nearly half their plain walls are the second wall
            // (in the mossy wall's slot, `HAUNTED_WALL2`): the same
            // courses with other stones, so a hall does not repeat cell
            // after cell.
            Theme::Haunted => Dressing {
                lancets: true,
                stairs_lamp: true,
                rugs: true,
                mossy_wall: HAUNTED_SECOND_WALL,
                ..kit(0.3, 0.12, 0.3, 0.0, 0.0, 0.06)
            },
            // A buried fortress: iron-banded oak, torches on the walls.
            Theme::FallenKeep => kit(0.2, 0.15, 0.15, 0.1, 0.04, 0.15),
        }
    }
}

/// Which of a stage kit's four textures (`StageKit::textures` order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Wall = 0,
    Ground = 1,
    Structure = 2,
    Detail = 3,
}

/// Linear brightness gains that bring a kit's painted values near the
/// original dungeon's (tools/make_stage_kits.py prints them).
struct Gains {
    wall: f32,
    ground: f32,
    /// Structure shown as a wall face.
    structure: f32,
    /// Detail panels, on walls and set into floors.
    detail: f32,
    trim: f32,
    ceiling: f32,
    stairs: f32,
}

/// How a stage wears its kit.
struct SkinStyle {
    /// Which texture the ceiling and the stairs take.
    ceiling: Role,
    stairs: Role,
    gain: Gains,
    /// Roughness of wall, ground, structure and detail surfaces.
    roughness: [f32; 4],
    /// Albedo saturation of the same four (1 as painted).
    saturation: [f32; 4],
    /// How much the ground glows by its own colour (lava paving).
    ground_glow: f32,
    /// The tint of vines and ferns.
    foliage: Color,
}

/// The stages' styles, in `Theme::ALL` order.
const STYLES: [SkinStyle; 6] = [
    // Crypt: grey-lavender limestone, lavender slate, a leaf frieze.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Structure,
        gain: Gains {
            wall: 0.96,
            ground: 0.88,
            structure: 0.78,
            detail: 0.78,
            trim: 0.84,
            ceiling: 0.64,
            stairs: 0.81,
        },
        roughness: [0.88, 0.78, 0.85, 0.85],
        saturation: [1.0; 4],
        ground_glow: 0.0,
        foliage: Color::WHITE,
    },
    // Catacombs: deep teal rock, teal tiles with ivory inlay, rib bone. The
    // bone's long warm striations read as wooden planks, so it faces no
    // wall (only a crystal's shelf and a lantern's cage are cut from it),
    // and is bleached toward ivory, as are the carved bone plaques; the
    // trims run in the rock (the kit's trim band is the wall's) and the
    // steps are the floor's tiles.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Ground,
        gain: Gains {
            wall: 1.47,
            ground: 1.06,
            structure: 0.62,
            detail: 0.6,
            trim: 1.59,
            ceiling: 0.99,
            stairs: 1.31,
        },
        roughness: [0.9, 0.75, 0.7, 0.75],
        saturation: [0.8, 0.9, 0.5, 0.65],
        ground_glow: 0.0,
        foliage: Color::srgb(0.9, 0.88, 0.7),
    },
    // Tombs: ochre glyph ashlar, terracotta flags, gilded panels.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Structure,
        gain: Gains {
            wall: 0.71,
            ground: 0.62,
            structure: 0.95,
            detail: 0.76,
            trim: 1.03,
            ceiling: 0.6,
            stairs: 0.98,
        },
        roughness: [0.9, 0.92, 0.88, 0.8],
        saturation: [0.75, 0.75, 0.85, 1.0],
        ground_glow: 0.0,
        foliage: Color::srgb(0.95, 0.9, 0.7),
    },
    // EmberDeep: basalt over glowing lava paving, a pumice ceiling,
    // rust-crust stairs that never glow.
    SkinStyle {
        ceiling: Role::Structure,
        stairs: Role::Detail,
        gain: Gains {
            wall: 1.77,
            ground: 1.57,
            structure: 1.56,
            detail: 1.52,
            trim: 1.7,
            ceiling: 1.05,
            stairs: 1.58,
        },
        roughness: [0.9, 0.85, 0.95, 0.8],
        saturation: [1.0; 4],
        ground_glow: 0.5,
        foliage: Color::WHITE,
    },
    // Haunted: silver-blue ashlar, marble slabs worn smooth enough that
    // the moonlight pools catch on them, a blind arcade of lancets, crimson
    // damask, and overhead a ribbed vault of the same stone, darker (its
    // ceiling is its own, `StageKit::ceiling`); all drawn for it
    // (tools/make_haunted_stage.py). The steps are the floor's slabs; the
    // trims the arcade's moulded band, a shade under the walls, so the
    // nearest of them frame the view.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Ground,
        gain: Gains {
            wall: 1.25,
            ground: 0.95,
            structure: 1.15,
            detail: 1.5,
            trim: 0.85,
            ceiling: 1.15,
            stairs: 0.9,
        },
        roughness: [0.85, 0.7, 0.8, 0.95],
        saturation: [1.0; 4],
        ground_glow: 0.0,
        foliage: Color::srgb(0.72, 0.85, 0.82),
    },
    // FallenKeep: slate ashlar, crazy-paved flags, an oak-and-iron ceiling,
    // gunmetal panels.
    SkinStyle {
        ceiling: Role::Structure,
        stairs: Role::Structure,
        gain: Gains {
            wall: 1.49,
            ground: 1.33,
            structure: 2.0,
            detail: 1.93,
            trim: 2.0,
            ceiling: 1.67,
            stairs: 2.0,
        },
        roughness: [0.85, 0.8, 0.75, 0.6],
        saturation: [1.0; 4],
        ground_glow: 0.0,
        foliage: Color::srgb(0.85, 0.9, 0.85),
    },
];
const TORCH_SPACING: i32 = 4;
/// The sconce (bracket and torch) on the wall: size and height of its foot.
pub(crate) const SCONCE_SIZE: Vec2 = Vec2::new(0.2, 0.3);
pub(crate) const SCONCE_BOTTOM: f32 = 0.42;
/// How far up its picture the sconce's cup is (its middle row, 4.5 of 24
/// from the top): the torch leans out from its plate so the cup sits under
/// the flame...
const SCONCE_CUP: f32 = 1.0 - 4.5 / 24.0;
/// ...whose foot rests on its rim, the top of the cup's first row (3 of
/// 24).
pub(crate) const SCONCE_RIM: f32 = 1.0 - 3.0 / 24.0;
/// The sconce's side card is as wide as its cup and plate (6 of 16 pixels).
const SCONCE_SIDE: f32 = 6.0 / 16.0;
/// A candelabrum's picture: its front is this share of it, its profile
/// the rest, which stands this far out from the wall (16 texels, at 128 a
/// metre); its flames' light baked into it at its foot and its top.
const CANDELABRUM_FRONT: f32 = 40.0 / 56.0;
const CANDELABRUM_OUT: f32 = 0.125;
const CANDELABRUM_LIT: [f32; 2] = [1.2, 5.0];

/// Trim profiles, as (distance out from the wall, height) from the bottom up:
/// a chamfered skirting block where wall meets floor...
const BASEBOARD: [Vec2; 4] = [
    Vec2::new(0.035, 0.0),
    Vec2::new(0.035, 0.065),
    Vec2::new(0.02, 0.085),
    Vec2::new(0.0, 0.085),
];
/// ...and a stepped cornice with a cove where wall meets ceiling.
const CROWN: [Vec2; 5] = [
    Vec2::new(0.0, 0.86),
    Vec2::new(0.022, 0.86),
    Vec2::new(0.022, 0.9),
    Vec2::new(0.05, 0.95),
    Vec2::new(0.05, 1.0),
];

/// What the stairs go down under: a dungeon's arch, through its open
/// doorway, or (in the ruins and the dreams, whose own walls stand there)
/// the floor at the pit's far side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mouth {
    Doorway,
    Underground,
}

impl Mouth {
    /// A dungeon's way down from `p` along `dir`: through the arch where
    /// rock stands beyond the stairs. The stairs are the farthest cell
    /// from the start, but not always a dead end: where the floor goes on
    /// past them there is no arch, and a doorway's tunnel would stand in
    /// that floor as a box, so the flight goes on down under it instead,
    /// as in the ruins.
    fn beyond(map: &Map, p: GridPos, dir: Facing) -> Mouth {
        if map.is_walkable(p + dir) {
            Mouth::Underground
        } else {
            Mouth::Doorway
        }
    }
}

/// How a strip of trim ends at the edge of its wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrimEnd {
    /// The wall carries on into the next cell, or the trim stops against a
    /// wall that has none.
    Flush,
    /// Outside corner: run on, to meet the other wall's trim in a mitre.
    Extend,
    /// Inside corner: stop short, to meet the other wall's trim in a mitre.
    Shorten,
}

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GroundHeights>()
            .init_resource::<Bays>()
            .init_resource::<rig::FloorRig>()
            .add_systems(Startup, (load_materials, ruins::load, dreamscape::load))
            .add_systems(
                Update,
                (
                    rebuild_level,
                    (
                        ruins::animate_water,
                        ruins::follow_sky,
                        dreamscape::thresholds.after(crate::atmosphere::apply_look),
                    )
                        .in_set(crate::Frame::Present),
                ),
            );
    }
}

/// One look's materials for everything `LevelGeometry` builds.
struct Skin {
    walls: [Handle<GradedMaterial>; WALL_KINDS],
    floors: [Handle<GradedMaterial>; FLOOR_KINDS],
    /// Panels set into the floor.
    inset: Handle<GradedMaterial>,
    ceiling: Handle<GradedMaterial>,
    stairs: Handle<GradedMaterial>,
    arch: Handle<GradedMaterial>,
    trim: Handle<GradedMaterial>,
    vines: Handle<GradedMaterial>,
    fern: Handle<GradedMaterial>,
    sconce: Handle<GradedMaterial>,
    /// The haunted halls' wall candelabra (`Kind::Candelabrum`, and the
    /// candles that burn with no light of their own); elsewhere the sconce.
    candelabrum: Handle<GradedMaterial>,
    /// Light rig fixtures with surfaces of their own: lava vents set into
    /// the floor and moon grates in the ceiling. (The classic set has none;
    /// its slots hold a plain floor and ceiling.)
    vent: Handle<GradedMaterial>,
    grate: Handle<GradedMaterial>,
}

#[derive(Resource)]
struct LevelMaterials {
    /// The original dungeon's set...
    classic: Skin,
    /// ...and the same surfaces in the ruins' and the dreams' grades, for
    /// the stairs down out of them.
    classic_ruins: Skin,
    classic_dream: Skin,
    /// Each stage's painted kit, in `Theme::ALL` order.
    stages: [Skin; 6],
    /// Window slits: night sky, unlit, cold and bright.
    window: Handle<StandardMaterial>,
    /// The haunted halls' lancets: leaded glass with the moon behind it
    /// (`Dressing::lancets`).
    lancet: Handle<StandardMaterial>,
    /// What glows at the back of a stage's recesses (`depth.rs`): plain
    /// light in its mesh's colours, added over the stone behind it, and in
    /// the haze like the stone round it.
    glow: Handle<StandardMaterial>,
    /// The shade a rug lies in (`LevelGeometry::rug_shadows`).
    rug_shade: Handle<StandardMaterial>,
}

impl LevelMaterials {
    fn skin(&self, floor: &Floor) -> &Skin {
        match (floor.place, floor.stage) {
            (Place::Dungeon, Some(stage)) => &self.stages[stage.theme as usize],
            (Place::Dungeon, None) => &self.classic,
            (Place::Ruins, _) => &self.classic_ruins,
            (Place::Dream(_), _) => &self.classic_dream,
        }
    }
}

/// How high the ground is anywhere on the current floor, for the camera and
/// enemies: flat in the dungeon; in the ruins, eased between cell centres so
/// that walking into the pool or up its stairs is a slope, not a jump.
#[derive(Resource, Default)]
pub struct GroundHeights {
    width: i32,
    depth: i32,
    /// Height at each cell's centre; empty means flat at 0.
    cells: Vec<f32>,
}

impl GroundHeights {
    fn new(map: &Map, surface: impl Fn(GridPos) -> f32) -> Self {
        Self {
            width: map.width(),
            depth: map.height(),
            cells: map.positions().map(surface).collect(),
        }
    }

    pub fn at(&self, p: Vec3) -> f32 {
        if self.cells.is_empty() {
            return 0.0;
        }
        let (u, v) = (p.x - 0.5, p.z - 0.5);
        let (x, z) = (u.floor() as i32, v.floor() as i32);
        let (fu, fv) = (u - u.floor(), v - v.floor());
        let h = |x: i32, z: i32| {
            if x < 0 || z < 0 || x >= self.width || z >= self.depth {
                0.0
            } else {
                self.cells[(z * self.width + x) as usize]
            }
        };
        let near = h(x, z) + (h(x + 1, z) - h(x, z)) * fu;
        let far = h(x, z + 1) + (h(x + 1, z + 1) - h(x, z + 1)) * fu;
        near + (far - near) * fv
    }
}

/// Parent of all geometry for the current floor.
#[derive(Component)]
struct LevelRoot {
    run_seed: u64,
    depth: u32,
}

/// The classic set's three maps for one surface, decoded once.
struct EnvImages {
    color: Handle<Image>,
    normal: Handle<Image>,
    orm: Handle<Image>,
}

impl EnvImages {
    fn decode(maps: Maps, images: &mut Assets<Image>) -> Self {
        Self::with_color(textures::embedded(maps.color), maps, images)
    }

    /// A cutout's maps (vines, a fern, a sconce): its colour with mips that
    /// keep its coverage, so it stays whole at a slant and far off.
    fn decode_cutout(maps: Maps, images: &mut Assets<Image>) -> Self {
        Self::with_color(textures::cutout_image(maps.color), maps, images)
    }

    /// `maps`' normal and ORM maps under `color`, worked out from its own.
    fn with_color(color: Image, maps: Maps, images: &mut Assets<Image>) -> Self {
        Self {
            color: images.add(color),
            normal: images.add(textures::embedded_linear(maps.normal)),
            orm: images.add(textures::embedded_linear(maps.orm)),
        }
    }

    /// A material in `look`'s grading. Cutouts (vines, ferns, sconces) are
    /// alpha-masked and visible from both sides. The ORM map serves as both
    /// occlusion and roughness (glTF packing).
    fn material(
        &self,
        cutout: bool,
        look: &Look,
        materials: &mut Assets<GradedMaterial>,
    ) -> Handle<GradedMaterial> {
        materials.add(look.graded(StandardMaterial {
            base_color_texture: Some(self.color.clone()),
            normal_map_texture: Some(self.normal.clone()),
            metallic_roughness_texture: Some(self.orm.clone()),
            occlusion_texture: Some(self.orm.clone()),
            perceptual_roughness: 1.0,
            metallic: 0.0,
            reflectance: 0.3,
            alpha_mode: if cutout {
                AlphaMode::Mask(0.5)
            } else {
                AlphaMode::Opaque
            },
            cull_mode: if cutout {
                None
            } else {
                Some(bevy::render::render_resource::Face::Back)
            },
            ..default()
        }))
    }
}

/// The classic set, decoded once and shared by its three grades.
struct ClassicImages {
    walls: [EnvImages; WALL_KINDS],
    floors: [EnvImages; FLOOR_KINDS],
    ceiling: EnvImages,
    stairs: EnvImages,
    arch: EnvImages,
    trim: EnvImages,
    vines: EnvImages,
    fern: EnvImages,
}

impl ClassicImages {
    fn decode(images: &mut Assets<Image>) -> Self {
        let mut d = |maps: Maps| EnvImages::decode(maps, images);
        let (walls, floors) = (env::WALLS.map(&mut d), env::FLOORS.map(&mut d));
        let (ceiling, stairs, trim) = (d(env::CEILING), d(env::STAIRS), d(env::TRIM));
        Self {
            walls,
            floors,
            ceiling,
            stairs,
            arch: EnvImages::with_color(
                doorway_cut(textures::embedded(env::ARCH.color)),
                env::ARCH,
                images,
            ),
            trim,
            vines: EnvImages::decode_cutout(env::VINES, images),
            fern: EnvImages::decode_cutout(env::FERN, images),
        }
    }
}

/// Every PNG is decoded once, here: the classic set and the six stage kits.
fn load_materials(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GradedMaterial>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
) {
    let sconce = EnvImages::decode_cutout(env::SCONCE, &mut images);
    let classic_images = ClassicImages::decode(&mut images);
    let [classic, classic_ruins, classic_dream] = [Look::DUNGEON, Look::RUINS, Look::SANCTUM]
        .map(|look| classic_skin(&classic_images, &sconce, &look, &mut materials));
    let foliage =
        [stage_kits::VINES, stage_kits::FERN].map(|png| images.add(textures::cutout_image(png)));
    let vent = images.add(vent_image(stage_kits::VENT));
    let stages = core::array::from_fn(|i| {
        kit_skin(
            Theme::ALL[i],
            &KITS[i],
            &STYLES[i],
            &foliage,
            &vent,
            &sconce,
            &mut images,
            &mut materials,
        )
    });
    commands.insert_resource(LevelMaterials {
        classic,
        classic_ruins,
        classic_dream,
        stages,
        window: plain.add(lighting::window_material()),
        lancet: plain.add(lighting::lancet_material(
            images.add(textures::cutout_image(stage_kits::LANCET)),
        )),
        glow: plain.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Add,
            ..default()
        }),
        rug_shade: plain.add(StandardMaterial {
            base_color: Color::BLACK,
            base_color_texture: Some(images.add(rug_shade_image())),
            unlit: true,
            fog_enabled: false,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
    });
}

/// The original dungeon's set in `look`'s grade.
fn classic_skin(
    i: &ClassicImages,
    sconce: &EnvImages,
    look: &Look,
    materials: &mut Assets<GradedMaterial>,
) -> Skin {
    let mut make = |images: &EnvImages, cutout: bool| images.material(cutout, look, materials);
    let walls = i.walls.each_ref().map(|w| make(w, false));
    let floors = i.floors.each_ref().map(|f| make(f, false));
    let ceiling = make(&i.ceiling, false);
    Skin {
        // The classic dressing sets nothing into its floors or ceilings.
        inset: floors[0].clone(),
        vent: floors[0].clone(),
        grate: ceiling.clone(),
        ceiling,
        stairs: make(&i.stairs, false),
        arch: make(&i.arch, true),
        trim: make(&i.trim, false),
        vines: make(&i.vines, true),
        fern: make(&i.fern, true),
        sconce: make(sconce, true),
        candelabrum: make(sconce, true),
        walls,
        floors,
    }
}

/// How hot a lava vent's cracks burn at their cores (linear, per channel,
/// over the paint): far past white, so after tonemapping they show
/// yellow-white, cooling to orange and red toward their edges...
const VENT_HOT: [f32; 3] = [10.0, 7.0, 3.5];
/// ...while the crust between them keeps this much of its paint: dark rock.
const VENT_CRUST: f32 = 0.5;
/// A moon grate's gaps glow this many times the moon's colour: the
/// brightest thing in a haunted hall. Its bars are stone, lit as stone.
const GRATE_GLOW: f32 = 5.0;
/// A tracery's gaps are its darkest, deepest-cut parts: below this linear
/// luminance a pixel is all gap, above the next all bar. The haunted halls'
/// arcade paints only its lancets and its quatrefoil this dark
/// (tools/make_haunted_stage.py, `GAP_TONE`); the shade of its mouldings
/// stays above it.
const GAP_DARK: f32 = 0.025;
/// The haunted halls' rug is lit as the floor it lies on: no brighter than
/// the flags round it, however red.
const HAUNTED_RUG_GAIN: f32 = 1.35;
const GAP_LIGHT: f32 = 0.035;
/// A damp patch of a stage's ground: smooth enough to mirror a light as a
/// glint, and a little more of a mirror than dry stone.
const WET_ROUGHNESS: f32 = 0.18;
const WET_REFLECTANCE: f32 = 0.5;

pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The sRGB transfer function, undone (`c` from 0 to 1).
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Whether the point `(u, v)` of an arch picture (V down from its top) is
/// in the doorway it paints.
fn in_doorway(u: f32, v: f32) -> bool {
    let x = (u - 0.5).abs();
    x < DOORWAY_HALF && (v > DOORWAY_SPRING || x.hypot(v - DOORWAY_SPRING) < DOORWAY_HALF)
}

/// An arch picture (decoded RGBA) with its doorway cut out, so the steps
/// show through it: drawn alpha-masked, the wall keeps only its stones.
fn doorway_cut(mut image: Image) -> Image {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let data = image.data.as_mut().expect("decoded image has data");
    for (i, p) in data.chunks_exact_mut(4).enumerate() {
        let (u, v) = (
            ((i % w) as f32 + 0.5) / w as f32,
            ((i / w) as f32 + 0.5) / h as f32,
        );
        if in_doorway(u, v) {
            p[3] = 0;
        }
    }
    image
}

/// The shade a rug lies in: black, as dark as `RUG_SHADE` under the rug
/// and falling to nothing at the edge of a square `RUG_SHADE_WIDE` times
/// the rug's width, in three steps (light is laid in steps here, and so
/// is shade).
fn rug_shade_image() -> Image {
    let n = 32usize;
    let rug = 1.0 / RUG_SHADE_WIDE;
    let data = (0..n * n)
        .flat_map(|i| {
            let at = |k: usize| ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0).abs();
            let out = at(i % n).max(at(i / n));
            // 0 at the rug's edge, 1 at the shade's.
            let k = ((out - rug) / (1.0 - rug)).clamp(0.0, 1.0);
            let step = (3.0 - (k * 3.0).floor()).min(3.0) / 3.0;
            let a = if out < rug { 1.0 } else { step };
            [0, 0, 0, (a * RUG_SHADE * 255.0).round() as u8]
        })
        .collect();
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: n as u32,
            height: n as u32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Where the moon shows through a tracery: white in its gaps, black on its
/// bars, for the grate's glow.
fn gap_mask(png: &[u8]) -> Image {
    textures::kit_image_mapped(png, false, |c| {
        let luma = c.map(srgb_to_linear).dot(Vec3::new(0.2126, 0.7152, 0.0722));
        Vec3::splat(smoothstep(GAP_LIGHT, GAP_DARK, luma))
    })
}

/// A lava vent's rock (volcanic-wildlands' ground), worked out for its
/// unlit material, which draws it `VENT_HOT` times over: the cracks (red
/// paint with little blue in it) burn from deep red at their edges through
/// orange to white at their cores; the crust between them stays dark rock.
fn vent_image(png: &[u8]) -> Image {
    let hot = Vec3::from(VENT_HOT);
    textures::kit_image_mapped(png, false, move |c| {
        let crack = ((c.x - 1.5 * c.z) / 0.5).clamp(0.0, 1.0);
        let crust = c.map(srgb_to_linear) * VENT_CRUST;
        // Red first, then green, then blue: red, orange, yellow, white.
        let fire = Vec3::new(crack.powf(1.5), crack.powi(4), crack.powi(6));
        (crust * (1.0 - crack) + fire * hot) / hot
    })
}

/// A stage's skin from its painted kit, graded by the stage's own look.
/// Kit surfaces carry base colour only (no normal, ORM or occlusion maps:
/// the kit contract), brightened by the style's gains. `vent` is the lava
/// rock the ember deep's vents show (a bounded surface: it clamps).
#[allow(clippy::too_many_arguments)]
fn kit_skin(
    theme: Theme,
    kit: &StageKit,
    style: &SkinStyle,
    foliage: &[Handle<Image>; 2],
    vent: &Handle<Image>,
    sconce: &EnvImages,
    images: &mut Assets<Image>,
    materials: &mut Assets<GradedMaterial>,
) -> Skin {
    let look = Look::stage(theme);
    debug!("stage {theme:?} wears the {} kit", kit.id);
    // Walls and grounds tile; structure and detail are panels. The
    // haunted halls' wall and ground are drawn stone by stone: their mips
    // keep their joints, so a floor or a wall a few cells off still shows
    // its flags and courses.
    let haunted = theme == Theme::Haunted;
    let tex: [Handle<Image>; 4] = core::array::from_fn(|r| {
        images.add(if haunted && r < 2 {
            textures::drawn_kit_image(kit.textures[r], true)
        } else {
            textures::kit_image(kit.textures[r], r < 2)
        })
    });
    // A ceiling painted for the stage (it tiles, a bay to a cell), or one
    // cut from its kit.
    let own_ceiling = kit.ceiling.map(|png| {
        images.add(if haunted {
            textures::drawn_kit_image(png, true)
        } else {
            textures::kit_image(png, true)
        })
    });
    let arch_image = images.add(textures::kit_image_of(
        doorway_cut(textures::embedded(kit.arch)),
        false,
    ));
    let sconce = sconce.material(true, &look, materials);
    // The haunted halls' candelabra are wrought iron and wax, lit as the
    // stone round them is.
    let candelabrum = if theme == Theme::Haunted {
        let image = images.add(textures::cutout_image(stage_kits::HAUNTED_CANDELABRUM));
        materials.add(look.graded(StandardMaterial {
            base_color_texture: Some(image),
            perceptual_roughness: 0.6,
            metallic: 0.0,
            reflectance: 0.3,
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: None,
            ..default()
        }))
    } else {
        sconce.clone()
    };
    // `glow` is the colour a surface glows by its own texture (black: not
    // at all).
    let mut surface =
        |image: &Handle<Image>, role: Role, gain: f32, glow: LinearRgba, uv: Affine2| {
            let mut look = look.clone();
            look.set_saturation(style.saturation[role as usize]);
            materials.add(look.graded(StandardMaterial {
                base_color: Color::linear_rgb(gain, gain, gain),
                base_color_texture: Some(image.clone()),
                emissive: glow,
                emissive_texture: (glow != LinearRgba::BLACK).then(|| image.clone()),
                perceptual_roughness: style.roughness[role as usize],
                metallic: 0.0,
                reflectance: 0.25,
                uv_transform: uv,
                ..default()
            }))
        };
    let (g, plain, dark) = (&style.gain, Affine2::IDENTITY, LinearRgba::BLACK);
    let grey = |k: f32| LinearRgba::rgb(k, k, k);
    let wall = surface(&tex[0], Role::Wall, g.wall, dark, plain);
    let ground = surface(
        &tex[1],
        Role::Ground,
        g.ground,
        grey(style.ground_glow),
        plain,
    );
    let structure = surface(&tex[2], Role::Structure, g.structure, dark, plain);
    let detail = surface(&tex[3], Role::Detail, g.detail, dark, plain);
    // The haunted halls' second wall, and their damask lying flat as a
    // rug (their hanging falls in folds, which no rug does).
    let wall2 = haunted.then(|| {
        let image = images.add(textures::drawn_kit_image(stage_kits::HAUNTED_WALL2, true));
        surface(&image, Role::Wall, g.wall, dark, plain)
    });
    let rug = haunted.then(|| {
        let image = images.add(textures::kit_image(stage_kits::HAUNTED_RUG, false));
        surface(&image, Role::Detail, HAUNTED_RUG_GAIN, dark, plain)
    });
    // Trims read one band of a texture: V = band - (distance along the
    // profile), so the band sits where the trim's own V would be 0.5.
    let band = Affine2::from_translation(Vec2::new(0.0, kit.trim_band - 0.5));
    let trim_role = if kit.trim_from_wall {
        Role::Wall
    } else {
        Role::Structure
    };
    let trim = surface(&tex[trim_role as usize], trim_role, g.trim, dark, band);
    let ceiling = surface(
        own_ceiling.as_ref().unwrap_or(&tex[style.ceiling as usize]),
        style.ceiling,
        g.ceiling,
        dark,
        plain,
    );
    // Stairs never glow, even where the ground does. Where the ground's
    // picture spans more than a cell (`depth::ground_span`), a step shows
    // as much of it as a cell of floor does.
    let span = depth::ground_span(theme);
    let steps = if style.stairs == Role::Ground && span > 1.0 {
        Affine2::from_scale(Vec2::splat(1.0 / span))
    } else {
        plain
    };
    let stairs = surface(
        &tex[style.stairs as usize],
        style.stairs,
        g.stairs,
        dark,
        steps,
    );
    let arch = surface(&arch_image, Role::Wall, g.wall, dark, plain);
    // Its doorway is open: the steps go on down through it.
    if let Some(mut m) = materials.get_mut(&arch) {
        m.base.alpha_mode = AlphaMode::Mask(0.5);
    }
    // Tracery with the moon behind it: the structure surface, its bars lit
    // as stone (its own light shines down, away from it) and its gaps
    // glowing.
    // The haunted halls' grates are drawn for them: a quatrefoil with an
    // iron grille across it.
    let grate = {
        let structure = Role::Structure as usize;
        let (picture, png) = if haunted {
            let png = stage_kits::HAUNTED_GRATE;
            (images.add(textures::kit_image(png, false)), png)
        } else {
            (tex[structure].clone(), kit.textures[structure])
        };
        let mut look = look.clone();
        look.set_saturation(style.saturation[structure]);
        materials.add(look.graded(StandardMaterial {
            base_color: Color::linear_rgb(g.structure, g.structure, g.structure),
            base_color_texture: Some(picture),
            emissive: rig::MOON.to_linear() * GRATE_GLOW,
            emissive_texture: Some(images.add(gap_mask(png))),
            perceptual_roughness: style.roughness[structure],
            metallic: 0.0,
            reflectance: 0.25,
            ..default()
        }))
    };
    // The vent's rock shows by its own glow alone (unlit): its light burns
    // a hand's breadth above it and would burn lit rock white. Its cracks
    // glow and its crust stays dark (`vent_image`); the floor around it
    // takes the light.
    let [hot_r, hot_g, hot_b] = VENT_HOT;
    let vent = materials.add(look.graded(StandardMaterial {
        base_color: Color::linear_rgb(hot_r, hot_g, hot_b),
        base_color_texture: Some(vent.clone()),
        unlit: true,
        ..default()
    }));
    // The ground where it is damp (`depth.rs`): the same paint, wet enough
    // to catch the lights.
    let wet = materials.get(&ground).cloned().map(|mut m| {
        m.base.perceptual_roughness = WET_ROUGHNESS;
        m.base.reflectance = WET_REFLECTANCE;
        materials.add(m)
    });
    let mut cutout = |image: &Handle<Image>| {
        materials.add(look.graded(StandardMaterial {
            base_color: style.foliage,
            base_color_texture: Some(image.clone()),
            perceptual_roughness: 0.9,
            metallic: 0.0,
            reflectance: 0.25,
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: None,
            ..default()
        }))
    };
    Skin {
        // Mossy walls and floors are never drawn in a stage: the mossy
        // wall's slot holds the plain wall (the haunted halls' second
        // wall), the mossy floor's the ground where it is damp.
        walls: [
            wall.clone(),
            wall2.unwrap_or(wall),
            structure,
            detail.clone(),
        ],
        floors: [ground.clone(), wet.unwrap_or(ground)],
        inset: rug.unwrap_or(detail),
        ceiling,
        stairs,
        arch,
        trim,
        vines: cutout(&foliage[0]),
        fern: cutout(&foliage[1]),
        sconce,
        candelabrum,
        vent,
        grate,
    }
}

#[allow(clippy::too_many_arguments)]
fn rebuild_level(
    mut commands: Commands,
    run: Res<Run>,
    roots: Query<(Entity, &LevelRoot)>,
    mats: Res<LevelMaterials>,
    torch_assets: Res<TorchAssets>,
    ruins_assets: Res<RuinsAssets>,
    dream_assets: Res<DreamAssets>,
    mut ground: ResMut<GroundHeights>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
) {
    let current = roots
        .iter()
        .any(|(_, r)| r.run_seed == run.run_seed && r.depth == run.depth);
    if current {
        return;
    }
    for (entity, _) in &roots {
        commands.entity(entity).despawn();
    }

    let seed = rig::floor_seed(run.run_seed, run.depth);
    let place = run.floor.place;
    let skin = mats.skin(&run.floor);
    let geo = match place {
        Place::Dungeon => {
            *ground = GroundHeights::default();
            let floor = &run.floor;
            match floor.stage {
                // A stage floor is lit by its rig.
                Some(stage) => {
                    let rig = rig::plan(floor, seed, stage.theme);
                    let bays = depth::plan(floor, seed, stage.theme, &rig);
                    info!(
                        "bays: {} ribs, {} pilasters, {} posts, {} recesses",
                        bays.ribs.len(),
                        bays.pilasters.len(),
                        bays.posts.len(),
                        bays.recesses.len()
                    );
                    let rig::Census {
                        keys,
                        focal,
                        accents,
                        fill,
                    } = rig::census(&rig);
                    info!("rig: {keys} keys, {focal} focal, {fill} fill, {accents} accent");
                    let dressing = Dressing::for_theme(stage.theme);
                    let geo = LevelGeometry::dress(
                        &floor.map,
                        floor.stairs_dir,
                        seed,
                        &dressing,
                        Some(&rig),
                        Some(&bays),
                    );
                    commands.insert_resource(bays);
                    geo
                }
                None => {
                    commands.insert_resource(Bays::default());
                    LevelGeometry::dress(
                        &floor.map,
                        floor.stairs_dir,
                        seed,
                        &Dressing::CLASSIC,
                        None,
                        None,
                    )
                }
            }
        }
        Place::Ruins => {
            commands.insert_resource(Bays::default());
            *ground = GroundHeights::new(&run.floor.map, ruins::surface);
            // The way down: dungeon stairs sunk into the ruin's floor.
            let mut geo = LevelGeometry::default();
            geo.add_stairs(run.floor.stairs, run.floor.stairs_dir, Mouth::Underground);
            geo
        }
        Place::Dream(_) => {
            // Level floors; the way down sinks into the reliquary floor, as
            // in the ruins.
            commands.insert_resource(Bays::default());
            *ground = GroundHeights::default();
            let mut geo = LevelGeometry::default();
            geo.add_stairs(run.floor.stairs, run.floor.stairs_dir, Mouth::Underground);
            geo
        }
    };
    commands.insert_resource(rig::FloorRig(geo.fixtures.clone()));
    let mut dream = match place {
        Place::Dream(id) => Some(dreamscape::build(id, &dream_assets, &mut meshes)),
        _ => None,
    };
    // The way down wears the place's own surfaces: in a dream, its kit's
    // (in a patchwork, those of the room it is in); anywhere else, the
    // skin's stairs and walls.
    let (treads, stair_walls) = match &dream {
        Some(built) => built.stairs_skin(&dream_assets, run.floor.stairs),
        None => (skin.stairs.clone(), skin.walls[0].clone()),
    };
    // A patchwork tells the thresholds which room every cell is in.
    match dream.as_mut().and_then(|d| d.cells.take()) {
        Some(cells) => commands.insert_resource(cells),
        None => commands.remove_resource::<dreamscape::DreamCells>(),
    }
    commands
        .spawn((
            LevelRoot {
                run_seed: run.run_seed,
                depth: run.depth,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|parent| {
            match (&place, &dream) {
                (Place::Ruins, _) => ruins::spawn(parent, &ruins_assets),
                (Place::Dream(_), Some(built)) => {
                    dreamscape::spawn(parent, built, &torch_assets, &mut plain)
                }
                _ => {}
            }
            let parts = geo
                .walls
                .into_iter()
                .zip(&skin.walls)
                .chain(geo.floors.into_iter().zip(&skin.floors))
                .chain([
                    (geo.insets, &skin.inset),
                    (geo.ceilings, &skin.ceiling),
                    (geo.stairs, &treads),
                    (geo.stair_walls, &stair_walls),
                    (geo.arch, &skin.arch),
                    (geo.trims, &skin.trim),
                    (geo.vines, &skin.vines),
                    (geo.ferns, &skin.fern),
                    (geo.sconces, &skin.sconce),
                    (geo.candelabra, &skin.candelabrum),
                    (geo.vents, &skin.vent),
                    (geo.grates, &skin.grate),
                ]);
            for (builder, material) in parts {
                if !builder.is_empty() {
                    parent.spawn((
                        Mesh3d(meshes.add(builder.into_mesh())),
                        MeshMaterial3d(material.clone()),
                    ));
                }
            }
            // Window glass makes its own light: unlit. Lancets wear their
            // own leaded glass.
            if !geo.windows.is_empty() {
                let glass = if geo.lancets {
                    &mats.lancet
                } else {
                    &mats.window
                };
                parent.spawn((
                    Mesh3d(meshes.add(geo.windows.into_mesh())),
                    MeshMaterial3d(glass.clone()),
                ));
            }
            if !geo.glows.is_empty() {
                parent.spawn((
                    Mesh3d(meshes.add(geo.glows.into_mesh())),
                    MeshMaterial3d(mats.glow.clone()),
                ));
            }
            if !geo.rug_shadows.is_empty() {
                parent.spawn((
                    Mesh3d(meshes.add(geo.rug_shadows.into_mesh())),
                    MeshMaterial3d(mats.rug_shade.clone()),
                ));
            }
            // WebGL2 shades a dozen lights at most, the hand torch aside.
            debug_assert!(
                geo.fixtures.len() <= 12,
                "{} lights placed",
                geo.fixtures.len()
            );
            for (i, fixture) in geo.fixtures.iter().enumerate() {
                lighting::spawn_fixture(parent, &torch_assets, &mut plain, fixture, i as f32 * 2.3);
            }
            lighting::spawn_lamps(parent, &torch_assets, &mut plain, &geo.lamps, false);
            lighting::spawn_lamps(parent, &torch_assets, &mut plain, &geo.niche_flames, true);
            lighting::spawn_votives(parent, &torch_assets, &mut plain, &geo.votives);
        });
}

const FLOOR_BRIGHTNESS: f32 = 1.0;
/// Ceilings are dark lids, not bright ones: the light comes from below.
const CEILING_BRIGHTNESS: f32 = 0.38;

/// Baked ambient occlusion: wall tops sit in the ceiling's shadow, and the
/// floor and ceiling darken where they meet walls. Free at runtime, and the
/// main source of depth in an unlit renderer.
const WALL_TOP_SHADE: f32 = 0.72;
const WALL_FOOT_SHADE: f32 = 0.72;
const CORNER_SHADE: f32 = 0.2;
const UV: [[f32; 2]; 4] = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]];

/// How lit a floor or ceiling corner at grid point `(x, z)` is: darker for
/// each of the four cells meeting there that is solid.
fn corner_shade(map: &Map, x: i32, z: i32) -> f32 {
    let solid = [(x - 1, z - 1), (x, z - 1), (x - 1, z), (x, z)]
        .into_iter()
        .filter(|&(cx, cz)| !map.is_walkable(GridPos::new(cx, cz)))
        .count();
    1.0 - CORNER_SHADE * solid as f32
}

/// Stable pseudo-random number in `0..1` for a cell and a purpose.
pub(crate) fn roll(seed: u64, p: GridPos, salt: u64) -> f32 {
    let h = mix64(seed ^ ((p.x as u64) << 40) ^ ((p.y as u64) << 20) ^ salt);
    (h >> 40) as f32 / (1u64 << 24) as f32
}

#[derive(Default)]
pub(crate) struct QuadBuilder {
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) normals: Vec<[f32; 3]>,
    tangents: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    pub(crate) colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl QuadBuilder {
    pub(crate) fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Corners counter-clockwise as seen from the front:
    /// bottom-left, bottom-right, top-right, top-left.
    fn quad(&mut self, corners: [Vec3; 4], brightness: f32) {
        self.quad_uv(corners, UV, brightness);
    }

    /// Like [`quad`](Self::quad) with explicit texture coordinates, so thin
    /// faces (steps, risers) show a slice of the texture instead of a squash.
    fn quad_uv(&mut self, corners: [Vec3; 4], uvs: [[f32; 2]; 4], brightness: f32) {
        self.quad_shaded(corners, uvs, [brightness; 4]);
    }

    /// Full control: a brightness per corner, interpolated across the face.
    /// That is how the baked shadows (see [`corner_shade`]) are drawn.
    pub(crate) fn quad_shaded(&mut self, corners: [Vec3; 4], uvs: [[f32; 2]; 4], shade: [f32; 4]) {
        self.quad_rgba(corners, uvs, shade.map(|b| [b, b, b, 1.0]));
    }

    /// A colour per corner, alpha included: for cards that fade out, like a
    /// moonbeam toward the floor.
    pub(crate) fn quad_rgba(
        &mut self,
        corners: [Vec3; 4],
        uvs: [[f32; 2]; 4],
        colors: [[f32; 4]; 4],
    ) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize();
        let tangent = quad_tangent(corners, uvs, normal);
        let base = self.positions.len() as u32;
        for ((corner, uv), color) in corners.iter().zip(uvs).zip(colors) {
            self.positions.push(corner.to_array());
            self.normals.push(normal.to_array());
            self.tangents.push(tangent.to_array());
            self.uvs.push(uv);
            self.colors.push(color);
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    pub(crate) fn into_mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Tangent for a flat quad, from how its UVs run across it: `xyz` points
/// along increasing U; `w` makes Bevy's bitangent (`w * normal x tangent`)
/// point to the top of the texture (decreasing V), matching the normal maps'
/// OpenGL convention (+Y up the image).
fn quad_tangent(corners: [Vec3; 4], uvs: [[f32; 2]; 4], normal: Vec3) -> Vec4 {
    let (e1, e2) = (corners[1] - corners[0], corners[3] - corners[0]);
    let (du1, dv1) = (uvs[1][0] - uvs[0][0], uvs[1][1] - uvs[0][1]);
    let (du2, dv2) = (uvs[3][0] - uvs[0][0], uvs[3][1] - uvs[0][1]);
    let det = du1 * dv2 - du2 * dv1;
    if det.abs() < 1e-8 {
        return Vec4::new(1.0, 0.0, 0.0, 1.0);
    }
    let along_u = ((e1 * dv2 - e2 * dv1) / det).normalize();
    let along_v = (e2 * du1 - e1 * du2) / det;
    let w = if normal.cross(along_u).dot(-along_v) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    along_u.extend(w)
}

#[derive(Default)]
struct LevelGeometry {
    walls: [QuadBuilder; WALL_KINDS],
    floors: [QuadBuilder; FLOOR_KINDS],
    /// Detail panels set into the floor.
    insets: QuadBuilder,
    /// The shade a rug lies in: a little wider than it, dark at its edges.
    rug_shadows: QuadBuilder,
    ceilings: QuadBuilder,
    /// The steps down...
    stairs: QuadBuilder,
    /// ...the sides of their pit and the walls, ceiling and end of the
    /// tunnel they go on down in, in the place's own walls...
    stair_walls: QuadBuilder,
    /// ...and the wall they lead under, its doorway open.
    arch: QuadBuilder,
    /// Baseboards and crown molding.
    trims: QuadBuilder,
    vines: QuadBuilder,
    ferns: QuadBuilder,
    sconces: QuadBuilder,
    /// Wall candelabra: the rig's (`Kind::Candelabrum`) and the votives'.
    candelabra: QuadBuilder,
    /// The light rig's own surfaces: lava vents in the floor, moon grates in
    /// the ceiling and window slits. (Its fire boxes, lantern cages and
    /// shelves are built in the stage's structure surface, `walls[2]`; the
    /// moonbeams under the grates are `lighting.rs`'s.)
    vents: QuadBuilder,
    grates: QuadBuilder,
    windows: QuadBuilder,
    /// Its windows are lancets (`Dressing::lancets`): one picture of
    /// leaded glass each, no mullion quads.
    lancets: bool,
    /// A lamp burns at the foot of its stairs (`Dressing::stairs_lamp`).
    stairs_lamp: bool,
    /// The cold and warm lights at the backs of a stage's recesses
    /// (`depth.rs`); the embers in a fissure are in `vents`.
    glows: QuadBuilder,
    /// Every light on the floor, for `lighting.rs` to kindle.
    fixtures: Vec<Fixture>,
    /// The flames of the lamps left burning beyond warm grates (their
    /// feet; `depth::Recess::lamp`): flames, no lights of their own.
    lamps: Vec<Vec3>,
    /// The walls a candelabrum burns on with no light of its own
    /// (`depth::Bays::votives`): its flames, and the stone round it baked
    /// with their light.
    votives: Vec<(GridPos, Facing)>,
    /// The flames on the candle stubs in a blind arcade's niches (their
    /// feet; `depth::Bays::niche_flames`).
    niche_flames: Vec<Vec3>,
}

/// What the dressing puts on one wall face (any but the stairs' arch).
pub(crate) struct DressedFace {
    /// Which variant it shows: an index into a skin's walls.
    pub kind: usize,
    /// A stage kit's carved panel, which only ever covers a whole stretch
    /// of wall.
    pub panel: bool,
    /// Its torch roll, when it is one of the dressing's torch candidates.
    pub torch: Option<f32>,
}

/// Dress the wall of `p` toward `dir`: its variant, and whether a torch
/// could hang there. Shared with the light rig, which hangs nothing on a
/// panel and takes the torch candidates as its fill.
pub(crate) fn dress_face(
    map: &Map,
    p: GridPos,
    dir: Facing,
    seed: u64,
    d: &Dressing,
) -> DressedFace {
    let salt = 10 + dir as u64;
    let mut kind = match roll(seed, p, salt) {
        r if r < d.carved => 3,
        r if r < d.carved + d.cracked => 2,
        r if r < d.carved + d.cracked + d.mossy_wall => 1,
        _ => 0,
    };
    let t = torch_roll(seed, p, dir);
    // A kit's panel needs a whole stretch of wall, and never sits where a
    // torch might hang; the torches stay where they were.
    if d.panels_mid_wall && kind == 3 && (!mid_wall(map, p, dir) || t < d.torch) {
        kind = 0;
    }
    DressedFace {
        kind,
        panel: d.panels_mid_wall && kind == 3,
        torch: (t < d.torch).then_some(t),
    }
}

/// How lucky the wall of `p` toward `dir` is for a torch: a candidate below
/// `Dressing::torch`, the luckiest first.
pub(crate) fn torch_roll(seed: u64, p: GridPos, dir: Facing) -> f32 {
    roll(seed, p, 40 + dir as u64)
}

/// Whether the wall of `p` toward `dir` is part of a whole stretch: the wall
/// carries on past both its sides (its trim ends flush).
pub(crate) fn mid_wall(map: &Map, p: GridPos, dir: Facing) -> bool {
    trim_ends(map, p, dir, |_, _| true) == [TrimEnd::Flush; 2]
}

/// Lantern parts: the cage's lid and floor are this thick, and its corner
/// posts this wide; the chain is this wide.
const LANTERN_PLATE: f32 = 0.03;
const LANTERN_POST: f32 = 0.022;
const CHAIN_WIDTH: f32 = 0.016;
/// A lancet's reflection in the floor before it (`add_window`): steps out
/// from the wall's foot (how far out each starts, and its share of the
/// light), the light itself (linear, added), and how high over the floor
/// it lies (above a rug's).
const LANCET_STREAK: [(f32, f32); 4] = [(0.0, 1.0), (0.3, 0.55), (0.62, 0.25), (1.0, 0.0)];
const LANCET_STREAK_LIGHT: [f32; 3] = [0.07, 0.095, 0.16];
const LANCET_STREAK_RED: [f32; 3] = [0.12, 0.02, 0.03];
const STREAK_Y: f32 = DECAL_OFFSET * 1.5;
/// A window's mullions are this wide; its sill and lintel stand this far
/// out and are this thick.
const MULLION: f32 = 0.024;
const SILL_DEPTH: f32 = 0.05;
const SILL_HEIGHT: f32 = 0.04;
/// A moonbeam is this wide where it reaches the floor (it starts as wide as
/// its grate).
const SHAFT_FOOT: f32 = 0.8;

impl LevelGeometry {
    #[cfg(test)]
    fn build(map: &Map, stairs_dir: Facing, seed: u64) -> Self {
        Self::dress(map, stairs_dir, seed, &Dressing::CLASSIC, None, None)
    }

    /// Dress a floor: `d` picks its walls, floors, foliage and panels. Its
    /// lights are its light `rig`'s fixtures on a stage floor; the original
    /// dungeon (no rig) keeps the luckiest of the dressing's torch
    /// candidates, well apart, as it always has. A stage floor also has
    /// its `bays` (`depth.rs`): ribs, pilasters, posts and recesses, and
    /// its floor, ceiling and walls cut finer and baked with their shade;
    /// without them every surface is a quad a cell, as in the original
    /// dungeon.
    fn dress(
        map: &Map,
        stairs_dir: Facing,
        seed: u64,
        d: &Dressing,
        rig: Option<&[Fixture]>,
        bays: Option<&Bays>,
    ) -> Self {
        let mut geo = LevelGeometry {
            lancets: d.lancets,
            stairs_lamp: d.stairs_lamp,
            ..default()
        };
        let h = WALL_HEIGHT;
        let mut torch_spots: Vec<(f32, GridPos, Facing)> = Vec::new();
        // Vines keep off a wall that holds a fixture; ferns and floor panels
        // off a floor that holds one.
        let fixtures = rig.unwrap_or_default();
        let on_wall = |p: GridPos, dir: Facing| {
            fixtures
                .iter()
                .any(|f| f.cell == p && f.mount == Mount::Wall(dir))
        };
        let on_floor = |p: GridPos| {
            fixtures
                .iter()
                .any(|f| f.cell == p && (f.mount == Mount::Floor || f.kind.stands_on_floor()))
        };
        let shade = bays.and_then(|b| Shade::new(map, b, seed, fixtures));
        let mut rugs: Vec<GridPos> = Vec::new();
        let recess = |p: GridPos, dir: Facing| bays.and_then(|b| b.recess(p, dir));
        for p in map.positions().filter(|&p| map.is_walkable(p)) {
            let (x0, z0) = (p.x as f32, p.y as f32);
            let (x1, z1) = (x0 + 1.0, z0 + 1.0);

            let floor = [
                Vec3::new(x0, 0., z1),
                Vec3::new(x1, 0., z1),
                Vec3::new(x1, 0., z0),
                Vec3::new(x0, 0., z0),
            ];
            // Shade at the cell's corners: (x0,z0), (x1,z0), (x1,z1), (x0,z1).
            let ao = |x: i32, z: i32| corner_shade(map, x, z);
            let (nw, ne, se, sw) = (
                ao(p.x, p.y),
                ao(p.x + 1, p.y),
                ao(p.x + 1, p.y + 1),
                ao(p.x, p.y + 1),
            );
            let stairs = map.get(p) == Tile::StairsDown;
            if stairs {
                geo.add_stairs(p, stairs_dir, Mouth::beyond(map, p, stairs_dir));
            } else {
                match &shade {
                    // A stage's floor: dry, and wet where a patch is damp.
                    Some(shade) => {
                        let [dry, wet] = &mut geo.floors;
                        shade.floor(dry, wet, p);
                    }
                    None => {
                        let kind = usize::from(roll(seed, p, 1) < d.mossy_floor);
                        geo.floors[kind].quad_shaded(
                            floor,
                            UV,
                            [sw, se, ne, nw].map(|s| s * FLOOR_BRIGHTNESS),
                        );
                    }
                }
                let open = Facing::ALL.into_iter().all(|f| map.is_walkable(p + f));
                // Rugs lie well apart: two alike, one behind the other,
                // read as a pattern stamped on the floor.
                let apart = !d.rugs || rugs.iter().all(|q: &GridPos| q.manhattan(p) > RUG_APART);
                if open && apart && roll(seed, p, 50) < d.inset && !on_floor(p) {
                    if d.rugs {
                        rugs.push(p);
                    }
                    // A rug is laid by hand: a little turned and off the
                    // cell's middle (a panel set into the floor is square
                    // to it).
                    let askew = d.rugs.then(|| {
                        let k = |salt| roll(seed, p, salt) * 2.0 - 1.0;
                        (k(51) * RUG_TURN, Vec2::new(k(52), k(53)) * RUG_SHIFT)
                    });
                    geo.add_inset(p, (nw + ne + se + sw) * 0.25 * FLOOR_BRIGHTNESS, askew);
                }
            }
            match &shade {
                Some(shade) => shade.ceiling(&mut geo.ceilings, p),
                None => geo.ceilings.quad_shaded(
                    [
                        Vec3::new(x0, h, z0),
                        Vec3::new(x1, h, z0),
                        Vec3::new(x1, h, z1),
                        Vec3::new(x0, h, z1),
                    ],
                    UV,
                    // Ceiling corners sink deeper into shadow than the floor's.
                    [nw, ne, se, sw].map(|s| s * s * CEILING_BRIGHTNESS),
                ),
            }

            for dir in Facing::ALL {
                if map.is_walkable(p + dir) {
                    continue;
                }
                // Viewed from inside the cell looking towards `dir`.
                let forward = grid_dir(dir);
                let right = grid_dir(dir.right());
                let center = cell_center(p) + forward * 0.5;
                let (l, r) = (center - right * 0.5, center + right * 0.5);
                let light = 1.0;
                let wall = [l, r, r + Vec3::Y * h, l + Vec3::Y * h];
                // Crown molding runs along every wall; baseboards along every
                // wall but the arch the stairs lead under.
                let has_baseboard =
                    |q: GridPos, d: Facing| !(map.get(q) == Tile::StairsDown && d == stairs_dir);
                let crown_ends = trim_ends(map, p, dir, |_, _| true);
                geo.add_trim(p, dir, &CROWN, crown_ends, crown_shade);
                if has_baseboard(p, dir) {
                    let ends = trim_ends(map, p, dir, has_baseboard);
                    geo.add_trim(p, dir, &BASEBOARD, ends, baseboard_shade);
                }
                if stairs && dir == stairs_dir {
                    let (foot, top) = (light * WALL_FOOT_SHADE, light * WALL_TOP_SHADE);
                    geo.arch.quad_shaded(wall, UV, [foot, foot, top, top]);
                    continue;
                }
                let mut face = dress_face(map, p, dir, seed, d);
                // A panel gives way to a fixture (the light at the end of
                // the first view may land on one), and to the candles that
                // end a hall's view (`depth::Bays::votives`).
                let votive = bays.is_some_and(|b| b.votives.contains(&(p, dir)));
                if face.panel && (on_wall(p, dir) || votive) {
                    face.kind = 0;
                    face.panel = false;
                }
                match &shade {
                    Some(shade) => {
                        shade.wall(&mut geo.walls[face.kind], p, dir);
                        if let Some(recess) = recess(p, dir) {
                            let into = depth::RecessInto {
                                wall: &mut geo.walls[face.kind],
                                glow: &mut geo.glows,
                                ember: &mut geo.vents,
                            };
                            depth::add_recess(into, recess);
                            geo.lamps.extend(recess.lamp());
                        }
                    }
                    None => {
                        let foot = light * WALL_FOOT_SHADE;
                        let top = light * WALL_TOP_SHADE;
                        geo.walls[face.kind].quad_shaded(wall, UV, [foot, foot, top, top]);
                    }
                }
                if let Some(t) = face.torch {
                    torch_spots.push((t, p, dir));
                }
                let salt = 10 + dir as u64;
                let clear = !face.panel && !on_wall(p, dir) && recess(p, dir).is_none();
                if clear && roll(seed, p, salt + 10) < d.vines {
                    let lift = -forward * DECAL_OFFSET;
                    let (l, r) = (l + lift, r + lift);
                    let bottom = Vec3::Y * VINES_BOTTOM;
                    let mid = light * (WALL_FOOT_SHADE + WALL_TOP_SHADE) * 0.5;
                    let top = light * WALL_TOP_SHADE;
                    geo.vines.quad_shaded(
                        [l + bottom, r + bottom, r + Vec3::Y * h, l + Vec3::Y * h],
                        UV,
                        [mid, mid, top, top],
                    );
                }
            }
            // No fern stands before a recess.
            let recessed = Facing::ALL.into_iter().any(|dir| recess(p, dir).is_some());
            if !stairs && !on_floor(p) && !recessed && roll(seed, p, 30) < d.fern {
                geo.add_fern(map, p, seed);
            }
        }
        // The stage's ribs, pilasters and posts, in its own stone or timber.
        if let Some(bays) = bays {
            let into = match bays.surface() {
                Surface::Wall | Surface::Coursed => &mut geo.walls[0],
                Surface::Timber => &mut geo.walls[2],
                Surface::Trim => &mut geo.trims,
            };
            bays.build(into, seed);
            for &(p, dir) in &bays.votives {
                geo.add_candelabrum(p, dir);
                geo.votives.push((p, dir));
            }
            geo.niche_flames.extend(&bays.niche_flames);
        }
        match rig {
            Some(rig) => {
                for fixture in rig {
                    geo.add_fixture(fixture);
                }
            }
            // Torches: the luckiest candidates, kept well apart.
            None => {
                torch_spots.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut placed: Vec<GridPos> = Vec::new();
                for (_, p, dir) in torch_spots {
                    if placed.len() < MAX_TORCHES
                        && placed.iter().all(|q| q.manhattan(p) >= TORCH_SPACING)
                    {
                        placed.push(p);
                        geo.add_fixture(&Fixture::classic_torch(p, dir));
                    }
                }
            }
        }
        geo
    }

    /// Extrude a trim `profile` along the wall of cell `p` facing `dir`.
    fn add_trim(
        &mut self,
        p: GridPos,
        dir: Facing,
        profile: &[Vec2],
        ends: [TrimEnd; 2],
        shade: fn(f32) -> f32,
    ) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let wall = cell_center(p) + f * 0.5;
        // Where a profile point ends along the wall (-0.5 left .. 0.5 right).
        // Mitres move each point by its own distance from the wall.
        let reach = |pt: Vec2, end: TrimEnd, side: f32| {
            side * match end {
                TrimEnd::Flush => 0.5,
                TrimEnd::Extend => 0.5 + pt.x,
                TrimEnd::Shorten => 0.5 - pt.x,
            }
        };
        let at = |pt: Vec2, s: f32| wall - f * pt.x + Vec3::Y * pt.y + r * s;
        let mut arc = 0.0;
        for seg in profile.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            let (al, ar) = (reach(a, ends[0], -1.0), reach(a, ends[1], 1.0));
            let (bl, br) = (reach(b, ends[0], -1.0), reach(b, ends[1], 1.0));
            // Texture: U along the wall, V along the profile, 1 unit = 1 tile.
            let len = (b - a).length();
            let (va, vb) = (0.5 - arc, 0.5 - arc - len);
            self.trims.quad_shaded(
                [at(a, al), at(a, ar), at(b, br), at(b, bl)],
                [
                    [al + 0.5, va],
                    [ar + 0.5, va],
                    [br + 0.5, vb],
                    [bl + 0.5, vb],
                ],
                [shade(a.y), shade(a.y), shade(b.y), shade(b.y)],
            );
            arc += len;
        }
    }

    /// A detail panel set into the floor of cell `p`, lit as the floor
    /// around it.
    /// `askew`: a rug's turn (radians) and shift off the cell's middle.
    fn add_inset(&mut self, p: GridPos, light: f32, askew: Option<(f32, Vec2)>) {
        let (turn, shift) = askew.unwrap_or((0.0, Vec2::ZERO));
        let c = cell_center(p) + Vec3::new(shift.x, DECAL_OFFSET, shift.y);
        let r = Quat::from_rotation_y(turn);
        let square = |h: f32, at: Vec3| {
            [
                at + r * Vec3::new(-h, 0.0, h),
                at + r * Vec3::new(h, 0.0, h),
                at + r * Vec3::new(h, 0.0, -h),
                at + r * Vec3::new(-h, 0.0, -h),
            ]
        };
        self.insets.quad(square(INSET * 0.5, c), light);
        // A rug lies in its own shade, which shows round its edges: it
        // sits on the floor rather than floating over it.
        if askew.is_some() {
            let under = c - Vec3::Y * DECAL_OFFSET * 0.5;
            self.rug_shadows
                .quad(square(INSET * 0.5 * RUG_SHADE_WIDE, under), 1.0);
        }
    }

    /// A light rig fixture's own geometry, from the stage's own surfaces
    /// (its flames, halos, moonbeam and light are `lighting.rs`'s): a
    /// sconce, a crystal's shelf, a window, a brazier's fire box, a lava
    /// vent, a lantern's cage and chain, or a moon grate. A ghost light is
    /// nothing but light.
    fn add_fixture(&mut self, f: &Fixture) {
        // Each kind fits one way (`Kind::fits`); the rig never plans another.
        debug_assert!(f.kind.fits(f.mount), "{f:?} is mis-mounted");
        let wall = || match f.mount {
            Mount::Wall(dir) | Mount::Corner(dir) => dir,
            Mount::Floor | Mount::Ceiling => panic!("{f:?} needs a wall"),
        };
        match f.kind {
            Kind::WallTorch | Kind::Candles => self.add_sconce(f.cell, wall()),
            Kind::Candelabrum => self.add_candelabrum(f.cell, wall()),
            Kind::Crystal => self.add_shelf(f.cell, wall()),
            Kind::ColdWindow => self.add_window(f.cell, wall()),
            Kind::GhostLight => {}
            Kind::Brazier => self.add_brazier(f.cell, wall()),
            Kind::LavaVent => self.add_vent(f.cell),
            Kind::CeilingLantern => self.add_lantern(f.cell),
            Kind::MoonGrate => self.add_grate(f.cell),
        }
        self.fixtures.push(*f);
    }

    /// A brazier's fire box in the corner of `p` between its walls toward
    /// `dir` and its right: brick or stone sides, a dark bed of coals.
    fn add_brazier(&mut self, p: GridPos, dir: Facing) {
        add_box(
            &mut self.walls[2],
            rig::corner_spot(cell_center(p), dir),
            Vec2::splat(at::BRAZIER_WIDTH * 0.5),
            [0.0, at::BRAZIER_HEIGHT],
            BoxShade {
                sides: [0.55, 0.85],
                lid: Some(0.2),
                base: None,
            },
        );
    }

    /// A sconce (bracket and torch) on the wall of cell `p` toward `dir`.
    ///
    /// The torch leans out from its plate on the wall so that its cup holds
    /// the flame, which burns `rig::at::FLAME_OUT` out from the wall (any
    /// nearer and the flame, turning to face you, would cut into the
    /// stone). It is two cards crossed along the torch: one across the
    /// wall, as painted, and one out of it, as wide as the cup, whose
    /// inner half (the plate's) is set into the wall. From the front it
    /// stands on the wall; from along the wall it reaches out to its
    /// flame, where a flat card would leave the flame floating beside it.
    fn add_sconce(&mut self, p: GridPos, dir: Facing) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let foot = rig::sconce_foot(cell_center(p), f);
        let lean = -f * (rig::at::FLAME_OUT - DECAL_OFFSET * 2.0) / SCONCE_CUP;
        let top = foot + Vec3::Y * SCONCE_SIZE.y + lean;
        let half = r * SCONCE_SIZE.x * 0.5;
        self.sconces
            .quad([foot - half, foot + half, top + half, top - half], 1.0);
        let (side, u) = (-f * SCONCE_SIZE.x * SCONCE_SIDE * 0.5, SCONCE_SIDE * 0.5);
        self.sconces.quad_uv(
            [foot + side, foot - side, top - side, top + side],
            [[0.5 - u, 1.], [0.5 + u, 1.], [0.5 + u, 0.], [0.5 - u, 0.]],
            1.0,
        );
    }

    /// A wall candelabrum on the wall of cell `p` toward `dir`: a card
    /// across the wall, its foot (the backplate) on the stone, leaning out
    /// to `rig::at::CANDELABRUM_LEAN` at its top so its candles hold their
    /// flames clear of the wall (`rig::wicks`); and its profile on a card
    /// out of the wall under its middle, so from along the wall it reaches
    /// out to its candles. Its candles are lit by their own flames: its
    /// vertices are baked with their light (`depth::Shade`), hot at the
    /// top, less at its foot.
    fn add_candelabrum(&mut self, p: GridPos, dir: Facing) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let [w, h] = at::CANDELABRUM_SIZE;
        let wall = cell_center(p) + f * (0.5 - DECAL_OFFSET * 2.0);
        let foot = wall + Vec3::Y * at::CANDELABRUM_BOTTOM;
        let top = foot + Vec3::Y * h - f * at::CANDELABRUM_LEAN;
        let half = r * w * 0.5;
        let [low, high] = CANDELABRUM_LIT.map(|k| [1.0, 1.0, 1.0, 1.0 + k]);
        let front = CANDELABRUM_FRONT;
        self.candelabra.quad_rgba(
            [foot - half, foot + half, top + half, top - half],
            [[0.0, 1.0], [front, 1.0], [front, 0.0], [0.0, 0.0]],
            [low, low, high, high],
        );
        let out = -f * CANDELABRUM_OUT;
        let up = Vec3::Y * h;
        self.candelabra.quad_rgba(
            [foot, foot + out, foot + out + up, foot + up],
            [[front, 1.0], [1.0, 1.0], [1.0, 0.0], [front, 0.0]],
            [low, low, high, high],
        );
    }

    /// The little shelf a crystal stands on, on the wall of `p` toward `dir`.
    fn add_shelf(&mut self, p: GridPos, dir: Facing) {
        let f = grid_dir(dir);
        let mid = cell_center(p) + f * (0.5 - at::SHELF_DEPTH * 0.5);
        add_box(
            &mut self.walls[2],
            mid,
            across(dir, at::SHELF_WIDTH * 0.5, at::SHELF_DEPTH * 0.5),
            [at::SHELF_TOP - 0.04, at::SHELF_TOP],
            BoxShade {
                sides: [0.5, 0.75],
                lid: Some(0.9),
                base: None,
            },
        );
    }

    /// A slit of night sky in the wall of `p` toward `dir`, crossed by
    /// mullions, on a stone sill under a lintel. The glass is brightest at
    /// the top. A lancet (`Dressing::lancets`) is larger, and its leads and
    /// its pointed head are its picture's.
    fn add_window(&mut self, p: GridPos, dir: Facing) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let wall = cell_center(p) + f * (0.5 - DECAL_OFFSET);
        let (width, height, middle) = if self.lancets {
            (at::LANCET_WIDTH, at::LANCET_HEIGHT, at::LANCET_MIDDLE)
        } else {
            (at::WINDOW_WIDTH, at::WINDOW_HEIGHT, at::WINDOW_MIDDLE)
        };
        let (bottom, top) = (middle - height * 0.5, middle + height * 0.5);
        let half = r * width * 0.5;
        let y = |h: f32| Vec3::Y * h;
        // A lancet's picture is its own light, brightest in its head.
        let glow = if self.lancets {
            [0.85, 0.85, 1.0, 1.0]
        } else {
            [0.7, 0.7, 1.0, 1.0]
        };
        self.windows.quad_shaded(
            [
                wall - half + y(bottom),
                wall + half + y(bottom),
                wall + half + y(top),
                wall - half + y(top),
            ],
            UV,
            glow,
        );
        if self.lancets {
            // Its reflection in the polished flags: a streak of its light
            // out from the wall's foot, in a few flat steps, as a painter
            // lays a reflection (plain light over the floor).
            // Silver down its middle, the crimson of the glass's border
            // panes either side.
            let foot = cell_center(p) + f * 0.5 + y(STREAK_Y);
            let w = r * width * 0.4;
            for pair in LANCET_STREAK.windows(2) {
                let [(a0, k), (a1, _)] = [pair[0], pair[1]];
                let (near, far) = (foot - f * a0, foot - f * a1);
                for (from, to, light) in [
                    (-1.0, -0.5, LANCET_STREAK_RED),
                    (-0.5, 0.5, LANCET_STREAK_LIGHT),
                    (0.5, 1.0, LANCET_STREAK_RED),
                ] {
                    let c = (Vec3::from(light) * k).extend(1.0).to_array();
                    let (a, b) = (w * from, w * to);
                    self.glows.quad_rgba(
                        [near + b, near + a, far + a, far + b],
                        [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                        [c; 4],
                    );
                }
            }
        }
        // Mullions: dark iron in front of the glass, one up and one across
        // (a lancet's leads are in its picture).
        let bar = wall - f * DECAL_OFFSET;
        let (thin, dark) = (r * MULLION * 0.5, 0.06);
        if !self.lancets {
            self.windows.quad(
                [
                    bar - thin + y(bottom),
                    bar + thin + y(bottom),
                    bar + thin + y(top),
                    bar - thin + y(top),
                ],
                dark,
            );
            let cross = at::WINDOW_MIDDLE + at::WINDOW_HEIGHT * 0.12;
            self.windows.quad(
                [
                    bar - half + y(cross - MULLION * 0.5),
                    bar + half + y(cross - MULLION * 0.5),
                    bar + half + y(cross + MULLION * 0.5),
                    bar - half + y(cross + MULLION * 0.5),
                ],
                dark,
            );
        }
        // The sill and the lintel, in the stage's structure stone (a
        // lancet's pointed head wants no lintel).
        let frame = cell_center(p) + f * (0.5 - SILL_DEPTH * 0.5);
        let span = across(dir, width * 0.5 + 0.04, SILL_DEPTH * 0.5);
        add_box(
            &mut self.walls[2],
            frame,
            span,
            [bottom - SILL_HEIGHT, bottom],
            BoxShade {
                sides: [0.55, 0.8],
                lid: Some(0.85),
                base: None,
            },
        );
        if !self.lancets {
            add_box(
                &mut self.walls[2],
                frame,
                span,
                [top, top + SILL_HEIGHT],
                BoxShade {
                    sides: [0.6, 0.7],
                    lid: None,
                    base: Some(0.5),
                },
            );
        }
    }

    /// Lava rock set into the floor of `p`. It glows by itself, so no baked
    /// shade dims it: its crust is painted dark (`vent_image`).
    fn add_vent(&mut self, p: GridPos) {
        let c = cell_center(p) + Vec3::Y * DECAL_OFFSET;
        let h = at::VENT_SIZE * 0.5;
        self.vents.quad(
            [
                c + Vec3::new(-h, 0.0, h),
                c + Vec3::new(h, 0.0, h),
                c + Vec3::new(h, 0.0, -h),
                c + Vec3::new(-h, 0.0, -h),
            ],
            1.0,
        );
    }

    /// A lantern hanging in the middle of `p`: a cage (lid, floor and four
    /// corner posts, open between them so its flame shows) on a chain from
    /// the ceiling.
    fn add_lantern(&mut self, p: GridPos) {
        let c = cell_center(p);
        let (bottom, top) = (at::LANTERN_BOTTOM, at::LANTERN_TOP);
        let half = at::LANTERN_WIDTH * 0.5;
        // All of it hangs above your eyes: undersides show, lids never do.
        let into = &mut self.walls[2];
        let sides = |sides| BoxShade {
            sides,
            lid: None,
            base: None,
        };
        add_box(
            into,
            c,
            Vec2::splat(CHAIN_WIDTH * 0.5),
            [top, WALL_HEIGHT],
            sides([0.45, 0.35]),
        );
        let plate = |sides, under| BoxShade {
            sides,
            lid: None,
            base: Some(under),
        };
        add_box(
            into,
            c,
            Vec2::splat(half),
            [top - LANTERN_PLATE, top],
            plate([0.5, 0.6], 0.35),
        );
        add_box(
            into,
            c,
            Vec2::splat(half),
            [bottom, bottom + LANTERN_PLATE],
            plate([0.35, 0.45], 0.3),
        );
        let corner = half - LANTERN_POST * 0.5;
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            add_box(
                into,
                c + Vec3::new(sx * corner, 0.0, sz * corner),
                Vec2::splat(LANTERN_POST * 0.5),
                [bottom + LANTERN_PLATE, top - LANTERN_PLATE],
                sides([0.45, 0.55]),
            );
        }
    }

    /// Tracery set into the ceiling of `p`, glowing with the moon behind it
    /// (its beam is `lighting.rs`'s, built by [`shaft_mesh`]).
    fn add_grate(&mut self, p: GridPos) {
        let c = cell_center(p);
        let h = at::GRATE_SIZE * 0.5;
        let y = WALL_HEIGHT - DECAL_OFFSET;
        self.grates.quad(
            [
                c + Vec3::new(-h, y, -h),
                c + Vec3::new(h, y, -h),
                c + Vec3::new(h, y, h),
                c + Vec3::new(-h, y, h),
            ],
            1.0,
        );
    }

    /// A fern tucked against one of the cell's walls: two quads crossed at
    /// right angles, the classic way to fake a bush.
    fn add_fern(&mut self, map: &Map, p: GridPos, seed: u64) {
        let walls: Vec<Facing> = Facing::ALL
            .into_iter()
            .filter(|&d| !map.is_walkable(p + d))
            .collect();
        if walls.is_empty() {
            return;
        }
        let dir = walls[(roll(seed, p, 31) * walls.len() as f32) as usize % walls.len()];
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let base = cell_center(p) + f * 0.3 + r * ((roll(seed, p, 32) - 0.5) * 0.5);
        let half = FERN_SIZE * 0.5;
        for axis in [(f + r).normalize(), (f - r).normalize()] {
            let (a, b) = (base - axis * half, base + axis * half);
            let up = Vec3::Y * FERN_SIZE;
            self.ferns.quad([a, b, b + up, a + up], 0.9);
        }
    }

    /// A flight of steps going down along `dir`: a pit as wide as cell `p`
    /// with walls on both sides, then on under its far side into the rock,
    /// in a tunnel as wide as the doorway, fading into the dark. `mouth`
    /// says what it goes under.
    fn add_stairs(&mut self, p: GridPos, dir: Facing, mouth: Mouth) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let c = cell_center(p);
        // Cell-local point: `along` runs -0.5 (entry) to 0.5 (the far edge)
        // and on into the rock.
        let at = |along: f32, side: f32, y: f32| c + f * along + r * side + Vec3::Y * y;
        let run = 1.0 / STAIR_STEPS as f32;
        let end = 0.5 + TUNNEL_STEPS as f32 * run;
        let [top, door, bottom] = STAIRS_LIGHT;
        let deep = |along: f32| ((along - 0.5) / (end - 0.5)).clamp(0.0, 1.0);
        let light = |along: f32| {
            if along < 0.5 {
                top + (door - top) * (along + 0.5)
            } else {
                door + (bottom - door) * deep(along)
            }
        };
        let tunnel_light =
            |along: f32| TUNNEL_LIGHT + (TUNNEL_END_LIGHT - TUNNEL_LIGHT) * deep(along);
        // The tunnel's ceiling: from the top of the doorway (or the floor
        // above, underground) down, closing in.
        let (roof, drop) = match mouth {
            Mouth::Doorway => (
                WALL_HEIGHT * (1.0 - DOORWAY_SPRING + DOORWAY_HALF),
                STAIR_DROP,
            ),
            Mouth::Underground => (0.0, STEEP_DROP),
        };
        let ceiling = |along: f32| roof - (along - 0.5).max(0.0) / run * drop * ROOF_FALL;
        let lowest = -((STAIR_STEPS + TUNNEL_STEPS) as f32) * drop;
        // Texture V down a tunnel wall, from its roof to its lowest step.
        let wall_v = |y: f32| (roof - y) / (roof - lowest);
        for k in 0..STAIR_STEPS + TUNNEL_STEPS {
            let (a0, a1) = (k as f32 * run - 0.5, (k + 1) as f32 * run - 0.5);
            let y = -((k + 1) as f32) * drop;
            let half = if k < STAIR_STEPS { 0.5 } else { DOORWAY_HALF };
            // A quarter of the texture's height per step, as wide as the
            // cell (the tunnel's steps show its middle).
            let (u0, u1) = (0.5 - half, 0.5 + half);
            let v0 = (k % 4) as f32 * 0.25;
            let v = |along: f32| v0 + (a1 - along) / run * 0.25;
            let nose = a1 - NOSING;
            let dark = light(a0) * TREAD_SHADOW;
            self.stairs.quad_shaded(
                [
                    at(a0, -half, y),
                    at(a0, half, y),
                    at(nose, half, y),
                    at(nose, -half, y),
                ],
                [[u0, v(a0)], [u1, v(a0)], [u1, v(nose)], [u0, v(nose)]],
                [dark, dark, light(nose), light(nose)],
            );
            self.stairs.quad_uv(
                [
                    at(nose, -half, y),
                    at(nose, half, y),
                    at(a1, half, y),
                    at(a1, -half, y),
                ],
                [[u0, v(nose)], [u1, v(nose)], [u1, v0], [u0, v0]],
                light(a1) * NOSING_LIGHT,
            );
            // A pit step's face, up to the step before it (or the floor):
            // it faces on down the flight, so it shows only from past the
            // stairs, where a floor goes on beyond them.
            if k < STAIR_STEPS {
                let above = y + drop;
                self.stairs.quad_shaded(
                    [
                        at(a0, half, y),
                        at(a0, -half, y),
                        at(a0, -half, above),
                        at(a0, half, above),
                    ],
                    [[u1, v0 + drop], [u0, v0 + drop], [u0, v0], [u1, v0]],
                    [dark; 4],
                );
            }
            // Walls on both sides: the pit's up to the floor, the tunnel's
            // up to its ceiling.
            let (u_a, u_b) = ((a0 + 0.5) % 1.0, (a0 + 0.5) % 1.0 + run);
            let (shade, h0, h1) = if k < STAIR_STEPS {
                ([light(a0), light(a1)], 0.0, 0.0)
            } else {
                (
                    [tunnel_light(a0), tunnel_light(a1)],
                    ceiling(a0),
                    ceiling(a1),
                )
            };
            let (wv, wv0, wv1) = (wall_v(y), wall_v(h0), wall_v(h1));
            self.stair_walls.quad_shaded(
                [
                    at(a0, -half, y),
                    at(a1, -half, y),
                    at(a1, -half, h1),
                    at(a0, -half, h0),
                ],
                [[u_a, wv], [u_b, wv], [u_b, wv1], [u_a, wv0]],
                [shade[0], shade[1], shade[1], shade[0]],
            );
            self.stair_walls.quad_shaded(
                [
                    at(a1, half, y),
                    at(a0, half, y),
                    at(a0, half, h0),
                    at(a1, half, h1),
                ],
                [[u_b, wv], [u_a, wv], [u_a, wv0], [u_b, wv1]],
                [shade[1], shade[0], shade[0], shade[1]],
            );
        }
        // The pit's far side, either side of the doorway, down to its last
        // step.
        let pit = -(STAIR_STEPS as f32) * drop;
        let at_door = light(0.5);
        for (s0, s1) in [(-0.5, -DOORWAY_HALF), (DOORWAY_HALF, 0.5)] {
            self.stair_walls.quad_uv(
                [
                    at(0.5, s0, pit),
                    at(0.5, s1, pit),
                    at(0.5, s1, 0.),
                    at(0.5, s0, 0.),
                ],
                [
                    [s0 + 0.5, -pit],
                    [s1 + 0.5, -pit],
                    [s1 + 0.5, 0.],
                    [s0 + 0.5, 0.],
                ],
                at_door,
            );
        }
        // The tunnel's ceiling, and its end, dark, for the fog to take.
        let h = DOORWAY_HALF;
        let lit = [tunnel_light(0.5), tunnel_light(end)];
        self.stair_walls.quad_shaded(
            [
                at(0.5, -h, ceiling(0.5)),
                at(end, -h, ceiling(end)),
                at(end, h, ceiling(end)),
                at(0.5, h, ceiling(0.5)),
            ],
            [[0.5 - h, 0.], [0.5 - h, 1.], [0.5 + h, 1.], [0.5 + h, 0.]],
            [lit[0], lit[1], lit[1], lit[0]],
        );
        // A hair short of the rock cell's far side, where the next cell's
        // wall may stand.
        let e = end - DECAL_OFFSET;
        self.stair_walls.quad_uv(
            [
                at(e, -h, lowest),
                at(e, h, lowest),
                at(e, h, ceiling(e)),
                at(e, -h, ceiling(e)),
            ],
            [[0.5 - h, 1.], [0.5 + h, 1.], [0.5 + h, 0.], [0.5 - h, 0.]],
            TUNNEL_END_LIGHT,
        );
        if self.stairs_lamp {
            // A lamp on the last step, against the tunnel's end, and its
            // light round it (plain light over the stone): on the end's
            // foot, dying away a third of the way up, and on the step it
            // stands on, dying away toward you.
            self.lamps.push(at(end - STAIRS_LAMP_IN, 0.0, lowest));
            let g = end - DECAL_OFFSET * 2.0;
            let up = |k: f32| lowest + (ceiling(g) - lowest) * k;
            let glow = Vec3::from(STAIRS_LAMP_GLOW);
            let rows = [(up(0.0), 1.0), (up(0.12), 0.45), (up(0.35), 0.0)];
            for pair in rows.windows(2) {
                let [(y0, k0), (y1, k1)] = [pair[0], pair[1]];
                let (c0, c1) = ((glow * k0).extend(1.0), (glow * k1).extend(1.0));
                self.glows.quad_rgba(
                    [at(g, -h, y0), at(g, h, y0), at(g, h, y1), at(g, -h, y1)],
                    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                    [c0, c0, c1, c1].map(|c| c.to_array()),
                );
            }
            let (near, y) = (end - run * 1.5, lowest + DECAL_OFFSET);
            let (c0, c1) = (Vec3::ZERO.extend(1.0), (glow * 0.8).extend(1.0));
            self.glows.quad_rgba(
                [at(near, -h, y), at(near, h, y), at(g, h, y), at(g, -h, y)],
                [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                [c0, c0, c1, c1].map(|c| c.to_array()),
            );
            // Its light baked into the stone round it, as the halls' flames
            // are (`depth::Shade`, in each vertex's alpha above 1): the
            // tunnel's end, the last of its walls and its last steps come
            // out of the dark round it, in the steps the light is laid in.
            let flame = at(end - STAIRS_LAMP_IN, 0.0, lowest) + Vec3::Y * STAIRS_LAMP_UP;
            for b in [&mut self.stair_walls, &mut self.stairs] {
                for (p, c) in b.positions.iter().zip(b.colors.iter_mut()) {
                    let d = Vec3::from(*p).distance(flame);
                    let k = 1.0 - smoothstep(0.05, STAIRS_LAMP_REACH, d);
                    if k > 0.0 {
                        for v in &mut c[..3] {
                            *v = v.max(STAIRS_LAMP_PAINT * k);
                        }
                        c[3] = c[3].max(1.0 + STAIRS_LAMP_HEAT * k * k);
                    }
                }
            }
        }
    }
}

/// How the trim on the wall of `p` facing `dir` should end on each side
/// (left, right). `has_trim` says whether a wall face carries the same trim.
fn trim_ends(
    map: &Map,
    p: GridPos,
    dir: Facing,
    has_trim: impl Fn(GridPos, Facing) -> bool,
) -> [TrimEnd; 2] {
    [dir.left(), dir.right()].map(|side| {
        let beside = p + side;
        if !map.is_walkable(beside) {
            // Inside corner: the wall on that side meets this one.
            if has_trim(p, side) {
                TrimEnd::Shorten
            } else {
                TrimEnd::Flush
            }
        } else if map.is_walkable(beside + dir) {
            // Outside corner: this wall ends and turns away.
            TrimEnd::Extend
        } else {
            TrimEnd::Flush
        }
    })
}

/// How the baked light falls on a box: its sides from foot to top, and its
/// lid and underside (`None`: that face is never seen, so not built).
#[derive(Clone, Copy)]
struct BoxShade {
    sides: [f32; 2],
    lid: Option<f32>,
    base: Option<f32>,
}

/// The half extents across the ground (x, z) of a box set against the wall
/// toward `dir`: `along` the wall and `out` from it.
fn across(dir: Facing, along: f32, out: f32) -> Vec2 {
    match dir {
        Facing::North | Facing::South => Vec2::new(along, out),
        Facing::East | Facing::West => Vec2::new(out, along),
    }
}

/// A box of quads into `into`, standing over `mid` (its height is ignored):
/// `half` wide each way across the ground (x, z), from `span[0]` up to
/// `span[1]`. Its faces point outward. Texture coordinates follow the
/// faces' size, so a small box shows a small piece of its surface rather
/// than all of it squeezed.
fn add_box(into: &mut QuadBuilder, mid: Vec3, half: Vec2, span: [f32; 2], shade: BoxShade) {
    let base = Vec3::new(mid.x, 0.0, mid.z);
    let (y0, y1) = (Vec3::Y * span[0], Vec3::Y * span[1]);
    let tall = span[1] - span[0];
    // A piece of the texture, a little in from its corner.
    let piece = |w: f32, h: f32| {
        let (u0, v0) = (0.2, 0.2);
        [[u0, v0 + h], [u0 + w, v0 + h], [u0 + w, v0], [u0, v0]]
    };
    for n in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        // Seen from outside, this face's right-hand side.
        let right = Vec3::Y.cross(n);
        let (out, wide) = if n.x != 0.0 {
            (half.x, half.y)
        } else {
            (half.y, half.x)
        };
        let face = base + n * out;
        let (l, r) = (face - right * wide, face + right * wide);
        let [foot, top] = shade.sides;
        into.quad_shaded(
            [l + y0, r + y0, r + y1, l + y1],
            piece(wide * 2.0, tall),
            [foot, foot, top, top],
        );
    }
    let corner = |sx: f32, sz: f32| base + Vec3::new(sx * half.x, 0.0, sz * half.y);
    let uv = piece(half.x * 2.0, half.y * 2.0);
    if let Some(lid) = shade.lid {
        let c = [(-1., 1.), (1., 1.), (1., -1.), (-1., -1.)].map(|(x, z)| corner(x, z) + y1);
        into.quad_shaded(c, uv, [lid; 4]);
    }
    if let Some(under) = shade.base {
        let c = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, z)| corner(x, z) + y0);
        into.quad_shaded(c, uv, [under; 4]);
    }
}

/// Baked contact shadow on trim: dark where the baseboard meets the floor
/// and under the cornice.
fn baseboard_shade(y: f32) -> f32 {
    if y < 0.01 { 0.72 } else { 1.0 }
}

fn crown_shade(y: f32) -> f32 {
    if y < 0.87 {
        0.7
    } else if y > 0.99 {
        0.8
    } else {
        0.92
    }
}

/// Unit world vector for a grid direction (north is -Z).
/// The beam that falls from a moon grate, around a cell's centre on the
/// floor: two crossed cards, as wide as the grate at the top, widening and
/// fading out (vertex alpha) toward the floor.
pub(crate) fn shaft_mesh() -> Mesh {
    shaft().into_mesh()
}

fn shaft() -> QuadBuilder {
    let mut b = QuadBuilder::default();
    let (top, h, foot) = (
        WALL_HEIGHT - DECAL_OFFSET * 2.0,
        at::GRATE_SIZE * 0.5,
        SHAFT_FOOT * 0.5,
    );
    // Its fall from the grate to the floor is its picture's, in steps
    // (`lighting.rs`): the cards themselves are even.
    for across in [Vec3::X, Vec3::Z] {
        b.quad_rgba(
            [
                -across * foot,
                across * foot,
                across * h + Vec3::Y * top,
                -across * h + Vec3::Y * top,
            ],
            UV,
            [[1.0; 4]; 4],
        );
    }
    b
}

pub fn grid_dir(dir: Facing) -> Vec3 {
    let (dx, dy) = dir.delta();
    Vec3::new(dx as f32, 0.0, dy as f32)
}

/// Center of a cell at floor height.
pub fn cell_center(p: GridPos) -> Vec3 {
    Vec3::new(p.x as f32 + 0.5, 0.0, p.y as f32 + 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every quad of every wall variant, as (centre, normal).
    fn wall_quads(geo: &LevelGeometry) -> Vec<(Vec3, Vec3)> {
        geo.walls
            .iter()
            .flat_map(|b| {
                b.positions
                    .chunks(4)
                    .zip(b.normals.chunks(4))
                    .map(|(ps, ns)| {
                        let center = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                        (center, Vec3::from(ns[0]))
                    })
            })
            .collect()
    }

    #[test]
    fn wall_faces_point_into_their_cell() {
        let mut map = Map::filled(3, 3, Tile::Wall);
        map.set(GridPos::new(1, 1), Tile::Floor);
        for seed in 0..20 {
            let geo = LevelGeometry::build(&map, Facing::North, seed);
            let quads = wall_quads(&geo);
            assert_eq!(quads.len(), 4);
            let center = cell_center(GridPos::new(1, 1)) + Vec3::Y * 0.5;
            for (pos, n) in quads {
                assert!(n.dot(center - pos) > 0.0, "a wall faces outwards");
            }
            let floor = geo.floors.iter().find(|b| !b.is_empty()).unwrap();
            assert_eq!(floor.normals[0], [0.0, 1.0, 0.0]);
            assert_eq!(geo.ceilings.normals[0], [0.0, -1.0, 0.0]);
        }
    }

    #[test]
    fn a_floor_without_a_stage_is_built_as_it_always_was() {
        // The original dungeon has no bays and no baked shade of the
        // stages' kind (`depth.rs`): a quad a cell for its floor and its
        // ceiling, a quad a wall face, each shaded at its corners alone.
        let floor = room_floor();
        let map = &floor.map;
        let cells = map.positions().filter(|&p| map.is_walkable(p)).count();
        let faces: usize = map
            .positions()
            .filter(|&p| map.is_walkable(p))
            .map(|p| {
                Facing::ALL
                    .into_iter()
                    .filter(|&d| !map.is_walkable(p + d))
                    .count()
            })
            .sum();
        for seed in 0..10 {
            let geo = LevelGeometry::build(map, Facing::North, seed);
            let quads = |b: &QuadBuilder| b.positions.len() / 4;
            assert_eq!(geo.floors.iter().map(quads).sum::<usize>(), cells);
            assert_eq!(quads(&geo.ceilings), cells);
            assert_eq!(geo.walls.iter().map(quads).sum::<usize>(), faces);
            // Walls are one flat shade from foot to top; nothing glows, no
            // window opens, nothing is set into the floor.
            for wall in &geo.walls {
                for c in &wall.colors {
                    assert_eq!(*c, [WALL_FOOT_SHADE, WALL_FOOT_SHADE, WALL_FOOT_SHADE, 1.0]);
                }
            }
            assert!(geo.windows.is_empty() && geo.vents.is_empty() && geo.grates.is_empty());
            // A room's open floor is fully lit, its ceiling at the
            // ceilings' own brightness.
            let open =
                |b: &QuadBuilder, light: f32| b.colors.iter().filter(|c| c[0] == light).count();
            assert!(
                geo.floors
                    .iter()
                    .map(|b| open(b, FLOOR_BRIGHTNESS))
                    .sum::<usize>()
                    > 0
            );
            assert!(open(&geo.ceilings, CEILING_BRIGHTNESS) > 0);
            // Trims are the skirting and the cornice alone: three and four
            // quads a wall face.
            assert_eq!(quads(&geo.trims), faces * 7);
        }
        // The ruins and the dreams build only their way down from here.
        let mut down = LevelGeometry::default();
        down.add_stairs(GridPos::new(3, 3), Facing::North, Mouth::Underground);
        assert!(down.walls.iter().all(|w| w.is_empty()) && down.ceilings.is_empty());
        assert!(down.floors.iter().all(|f| f.is_empty()) && down.trims.is_empty());
        assert!(!down.stairs.is_empty() && !down.stair_walls.is_empty());
    }

    #[test]
    fn a_stage_floor_wears_its_bays() {
        for theme in Theme::ALL {
            let mut ribbed = 0;
            for seed in 0..6 {
                let (rig, geo) = rigged(theme, seed);
                let bays = depth::plan(&room_floor(), seed, theme, &rig);
                ribbed += usize::from(!bays.ribs.is_empty());
                // Its ribs and posts are in the surface it names, and its
                // surfaces are cut finer than a quad a cell.
                let plain = LevelGeometry::dress(
                    &room_floor().map,
                    Facing::North,
                    seed,
                    &Dressing::for_theme(theme),
                    Some(&rig),
                    None,
                );
                let count = |g: &LevelGeometry| match bays.surface() {
                    Surface::Wall | Surface::Coursed => g.walls[0].positions.len(),
                    Surface::Timber => g.walls[2].positions.len(),
                    Surface::Trim => g.trims.positions.len(),
                };
                assert!(count(&geo) > count(&plain), "{theme:?}: no bays built");
                assert!(geo.ceilings.positions.len() > plain.ceilings.positions.len() * 9);
                // The rig's lights are the same with and without them.
                assert_eq!(geo.fixtures, plain.fixtures);
                // A recess takes its wall's vines and ferns away, no more.
                assert!(geo.vines.positions.len() <= plain.vines.positions.len());
                assert!(geo.ferns.positions.len() <= plain.ferns.positions.len());
            }
            assert!(ribbed > 0, "{theme:?}: a room of ten cells has beams");
        }
    }

    #[test]
    fn dressing_varies_but_stays_put() {
        let mut map = Map::filled(12, 12, Tile::Wall);
        for y in 1..11 {
            for x in 1..11 {
                map.set(GridPos::new(x, y), Tile::Floor);
            }
        }
        let a = LevelGeometry::build(&map, Facing::North, 7);
        let b = LevelGeometry::build(&map, Facing::North, 7);
        let counts = |g: &LevelGeometry| g.walls.each_ref().map(|w| w.indices.len());
        assert_eq!(counts(&a), counts(&b), "same seed, same walls");
        assert!(
            counts(&a).iter().all(|&n| n > 0),
            "every wall variant appears"
        );
        assert!(!a.vines.is_empty() && !a.ferns.is_empty());
        // Vines sit just in front of their wall, facing into the room.
        for (p, n) in a.vines.positions.iter().zip(&a.vines.normals).step_by(4) {
            let (p, n) = (Vec3::from(*p), Vec3::from(*n));
            let wall_plane = if n.x != 0.0 { p.x.round() } else { p.z.round() };
            let offset = if n.x != 0.0 {
                p.x - wall_plane
            } else {
                p.z - wall_plane
            };
            let along = if n.x != 0.0 { n.x } else { n.z };
            assert!((offset.abs() - DECAL_OFFSET).abs() < 1e-4);
            assert_eq!(offset.signum(), along.signum(), "vines behind their wall");
        }
        // Ferns stand on the floor, inside the room.
        for p in &a.ferns.positions {
            assert!(p[1] >= 0.0 && p[1] <= FERN_SIZE + 1e-5);
            assert!(p[0] > 1.0 && p[0] < 11.0 && p[2] > 1.0 && p[2] < 11.0);
        }
    }

    #[test]
    fn tangents_follow_the_uvs() {
        // A wall facing +Z: U runs along +X and the texture's top is up.
        let corners = [
            Vec3::new(0., 0., 0.),
            Vec3::new(1., 0., 0.),
            Vec3::new(1., 1., 0.),
            Vec3::new(0., 1., 0.),
        ];
        let n = Vec3::Z;
        let bitangent = |t: Vec4| t.w * n.cross(t.truncate());
        let t = quad_tangent(corners, UV, n);
        assert_eq!(t, Vec4::new(1., 0., 0., 1.));
        assert!(
            bitangent(t).dot(Vec3::Y) > 0.99,
            "bitangent must point up the texture"
        );
        // Mirrored UVs (as on one pit wall) flip the tangent, not the bitangent.
        let mirrored = [[1., 1.], [0., 1.], [0., 0.], [1., 0.]];
        let t = quad_tangent(corners, mirrored, n);
        assert_eq!(t.truncate(), Vec3::NEG_X);
        assert!(bitangent(t).dot(Vec3::Y) > 0.99);
    }

    /// Where the stairs are, for maps that have none: off the map, so no
    /// wall is their arch.
    const NO_STAIRS: GridPos = GridPos::new(-1, -1);
    /// Where a light rig's floor starts, in [`room`].
    const START: GridPos = GridPos::new(5, 5);

    /// [`room`] as a floor for a light rig: starting at `START` looking
    /// north, with no stairs.
    fn room_floor() -> Floor {
        Floor {
            map: room(),
            start: START,
            start_facing: Facing::North,
            stairs: NO_STAIRS,
            stairs_dir: Facing::North,
            enemy_spawns: Vec::new(),
            place: Place::Dungeon,
            stage: None,
        }
    }

    /// The rig of [`room_floor`] in `theme`, dressed by `seed`, and the
    /// floor dressed with it.
    fn rigged(theme: Theme, seed: u64) -> (Vec<Fixture>, LevelGeometry) {
        let floor = room_floor();
        let rig = rig::plan(&floor, seed, theme);
        let d = Dressing::for_theme(theme);
        let bays = depth::plan(&floor, seed, theme, &rig);
        let geo =
            LevelGeometry::dress(&floor.map, Facing::North, seed, &d, Some(&rig), Some(&bays));
        (rig, geo)
    }

    #[test]
    fn torches_are_few_and_spread_out() {
        let map = room();
        // The original dungeon keeps its few torches, well apart.
        let mut total = 0;
        for seed in 0..40 {
            let geo = LevelGeometry::build(&map, Facing::North, seed);
            assert!(geo.fixtures.len() <= MAX_TORCHES);
            total += geo.fixtures.len();
            for (i, a) in geo.fixtures.iter().enumerate() {
                assert_eq!(a.kind, Kind::WallTorch);
                assert!(a.light.recolour, "a torch burns the place's colour");
                assert!(
                    map.is_walkable(a.cell),
                    "seed {seed}: torch outside the room"
                );
                for b in &geo.fixtures[i + 1..] {
                    assert!(
                        a.cell.manhattan(b.cell) >= TORCH_SPACING,
                        "seed {seed}: torches too close"
                    );
                }
            }
        }
        assert!(
            total >= 40,
            "rooms should usually get torches ({total} in 40 floors)"
        );
        // A stage floor holds its rig's lights instead: more of them, still
        // spread out, and every one built.
        for theme in Theme::ALL {
            let mut lights = 0;
            for seed in 0..40 {
                let (rig, geo) = rigged(theme, seed);
                assert_eq!(geo.fixtures, rig, "{theme:?}: the rig as planned");
                assert!(rig.len() <= rig::MAX_LIGHTS);
                for (i, a) in rig.iter().enumerate() {
                    for b in &rig[i + 1..] {
                        assert!(
                            a.cell.manhattan(b.cell) >= rig::SPACING,
                            "{theme:?} seed {seed}: fixtures too close"
                        );
                    }
                }
                lights += rig.len();
            }
            assert!(
                lights >= 40 * 3,
                "{theme:?}: only {lights} lights in 40 rooms"
            );
        }
    }

    #[test]
    fn fixtures_are_built_in_their_cells() {
        let inside = |p: &[f32; 3]| {
            (1.0..=11.0).contains(&p[0])
                && (1.0..=11.0).contains(&p[2])
                && (0.0..=WALL_HEIGHT).contains(&p[1])
        };
        // A recess's glow is set into its wall (`depth.rs`): the rest of
        // these builders is the rig's.
        let of_the_rig = |b: &QuadBuilder| -> Vec<([f32; 3], [f32; 3])> {
            b.positions
                .iter()
                .zip(&b.normals)
                .filter(|(p, _)| inside(p))
                .map(|(p, n)| (*p, *n))
                .collect()
        };
        let set_in = |p: &[f32; 3]| {
            let room = 0.7..=11.3;
            room.contains(&p[0]) && room.contains(&p[2]) && (0.0..=WALL_HEIGHT).contains(&p[1])
        };
        for theme in Theme::ALL {
            let mut built = [0; 4];
            for seed in 0..12 {
                let (_, geo) = rigged(theme, seed);
                for b in [&geo.grates, &geo.walls[2]] {
                    for p in &b.positions {
                        assert!(inside(p), "{theme:?}: {p:?} outside the room");
                    }
                }
                for b in [&geo.vents, &geo.windows] {
                    for p in &b.positions {
                        assert!(set_in(p), "{theme:?}: {p:?} outside the room");
                    }
                }
                // A sconce's plate is set into its wall, half the side card
                // deep; the rest of it is in the room.
                let set_in = SCONCE_SIZE.x * SCONCE_SIDE * 0.5;
                for p in &geo.sconces.positions {
                    let room = 1.0 - set_in..=11.0 + set_in;
                    assert!(
                        room.contains(&p[0]) && room.contains(&p[2]),
                        "{theme:?}: sconce at {p:?} outside the room"
                    );
                }
                // Vents lie on the floor and grates in the ceiling.
                for (p, _) in &of_the_rig(&geo.vents) {
                    assert!((p[1] - DECAL_OFFSET).abs() < 1e-6);
                }
                for p in &geo.grates.positions {
                    assert!((p[1] - (WALL_HEIGHT - DECAL_OFFSET)).abs() < 1e-6);
                }
                // Grates face down, vents up, windows into the room.
                assert!(geo.grates.normals.iter().all(|n| n[1] < -0.99));
                assert!(of_the_rig(&geo.vents).iter().all(|(_, n)| n[1] > 0.99));
                for (ps, ns) in geo
                    .windows
                    .positions
                    .chunks(4)
                    .zip(geo.windows.normals.chunks(4))
                {
                    let mid = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                    let n = Vec3::from(ns[0]);
                    assert!(
                        n.dot(Vec3::new(6.0, mid.y, 6.0) - mid) > 0.0,
                        "a window faces the wall"
                    );
                }
                for (i, b) in [&geo.vents, &geo.grates, &geo.windows, &geo.sconces]
                    .into_iter()
                    .enumerate()
                {
                    built[i] += usize::from(!b.is_empty());
                }
                built[3] += usize::from(!geo.candelabra.is_empty());
            }
            // Each stage builds its own fixtures, and only those: windows
            // end the haunted halls and are the fallen keep's accent; every
            // stage holds sconces (torches and candles, or the haunted
            // halls' candelabra).
            let [vents, grates, windows, sconces] = built.map(|n| n > 0);
            assert_eq!(vents, theme == Theme::EmberDeep, "{theme:?}: vents");
            assert_eq!(grates, theme == Theme::Haunted, "{theme:?}: grates");
            assert_eq!(
                windows,
                matches!(theme, Theme::Haunted | Theme::FallenKeep),
                "{theme:?}: windows"
            );
            assert!(sconces, "{theme:?}: sconces");
        }
    }

    #[test]
    fn the_haunted_halls_windows_are_lancets_and_no_others_are() {
        // A lancet is one quad of leaded glass, its own picture: no mullion
        // quads, as wide and tall as `rig::at` has it, with its foot on a
        // sill and no lintel over its pointed head; every other stage keeps
        // its slit, crossed by two mullions.
        for theme in Theme::ALL {
            let lancets = Dressing::for_theme(theme).lancets;
            assert_eq!(lancets, theme == Theme::Haunted, "{theme:?}");
            for seed in 0..12 {
                let (rig, geo) = rigged(theme, seed);
                assert_eq!(geo.lancets, lancets);
                let windows = rig.iter().filter(|f| f.kind == Kind::ColdWindow).count();
                let quads = geo.windows.positions.len() / 4;
                assert_eq!(quads, windows * if lancets { 1 } else { 3 }, "{theme:?}");
                if !lancets {
                    assert!(
                        geo.glows
                            .positions
                            .iter()
                            .all(|p| (p[1] - STREAK_Y).abs() > 1e-6),
                        "{theme:?}: a reflection in the floor"
                    );
                    continue;
                }
                // Each lancet is reflected in the floor before it, in
                // steps, each silver between two bands of crimson: plain
                // light over the flags, nothing else lies there.
                let streaks = geo
                    .glows
                    .positions
                    .chunks(4)
                    .filter(|q| q.iter().all(|p| (p[1] - STREAK_Y).abs() < 1e-6))
                    .count();
                assert_eq!(streaks, windows * (LANCET_STREAK.len() - 1) * 3);
                for glass in geo.windows.positions.chunks(4) {
                    let ys = glass.iter().map(|p| p[1]);
                    let (lo, hi) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(0.0, f32::max));
                    assert!((hi - lo - at::LANCET_HEIGHT).abs() < 1e-5);
                    assert!(hi < CROWN[0].y, "a lancet's head runs into the crown");
                    let (a, b) = (Vec3::from(glass[0]), Vec3::from(glass[1]));
                    assert!(((a - b).length() - at::LANCET_WIDTH).abs() < 1e-5);
                }
            }
        }
        // Its picture: a pointed head cut out above opaque glass and leads.
        let image = textures::cutout_image(stage_kits::LANCET);
        assert_eq!((image.width(), image.height()), (64, 128));
        let data = image.data.as_ref().unwrap();
        let alpha = |x: usize, y: usize| data[(y * 64 + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0, "the corner beside its head is clear");
        assert_eq!(alpha(32, 64), 255, "its glass is whole");
    }

    #[test]
    fn lamps_burn_only_behind_the_haunted_halls_warm_grates() {
        // A lamp left burning beyond a warm grate is a flame with no light
        // of its own: it never adds to the rig, and stands in its recess.
        let mut lamps = 0;
        for theme in Theme::ALL {
            for seed in 0..12 {
                let floor = room_floor();
                let (rig, geo) = rigged(theme, seed);
                let bays = depth::plan(&floor, seed, theme, &rig);
                let warm: Vec<Vec3> = bays.recesses.iter().filter_map(|r| r.lamp()).collect();
                assert_eq!(geo.lamps.len(), warm.len(), "{theme:?}");
                assert!(geo.lamps.iter().all(|l| warm.contains(l)), "{theme:?}");
                assert_eq!(geo.fixtures.len(), rig.len());
                if theme != Theme::Haunted {
                    assert!(geo.lamps.is_empty(), "{theme:?}: a lamp");
                }
                lamps += geo.lamps.len();
            }
        }
        assert!(lamps > 0, "no warm grate in a dozen haunted rooms");
    }

    #[test]
    fn the_haunted_halls_rugs_lie_askew_within_their_cells() {
        // A rug is laid by hand: turned a little and off the middle, its
        // corners inside its cell. Every other stage's panels sit square in
        // the middle of theirs.
        for theme in Theme::ALL {
            let mut turned = 0;
            for seed in 0..12 {
                let (_, geo) = rigged(theme, seed);
                for ps in geo.insets.positions.chunks(4) {
                    let corners: Vec<Vec3> = ps.iter().map(|p| Vec3::from(*p)).collect();
                    let center = corners.iter().sum::<Vec3>() / 4.0;
                    let cell = Vec3::new(center.x.floor() + 0.5, center.y, center.z.floor() + 0.5);
                    for c in &corners {
                        let off = (*c - cell).abs();
                        assert!(off.x < 0.45 && off.z < 0.45, "{theme:?}: {c:?}");
                    }
                    let edge = corners[1] - corners[0];
                    let square = edge.x.abs() < 1e-5 || edge.z.abs() < 1e-5;
                    turned += usize::from(!square);
                    if theme != Theme::Haunted {
                        assert!(square, "{theme:?}: a turned panel");
                        assert!((center - cell).length() < 1e-5, "{theme:?}");
                    }
                }
            }
            assert_eq!(turned > 0, theme == Theme::Haunted, "{theme:?}");
        }
    }

    #[test]
    fn the_haunted_halls_rugs_lie_apart_and_in_their_own_shade() {
        // No two rugs within RUG_APART cells of each other, each with its
        // shade under it (a little wider); no other stage's panel has one.
        for theme in Theme::ALL {
            for seed in 0..12 {
                let (_, geo) = rigged(theme, seed);
                let cells: Vec<GridPos> = geo
                    .insets
                    .positions
                    .chunks(4)
                    .map(|ps| {
                        let c = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                        GridPos::new(c.x.floor() as i32, c.z.floor() as i32)
                    })
                    .collect();
                let shades = geo.rug_shadows.positions.len() / 4;
                if theme != Theme::Haunted {
                    assert_eq!(shades, 0, "{theme:?}");
                    continue;
                }
                assert_eq!(shades, cells.len(), "{theme:?}");
                for (i, a) in cells.iter().enumerate() {
                    for b in &cells[i + 1..] {
                        assert!(
                            a.manhattan(*b) > RUG_APART,
                            "{theme:?}: rugs at {a:?} and {b:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_haunted_halls_hang_candelabra_and_their_flames_stand_on_the_wicks() {
        // Candelabra (the rig's and the votives') hang only in the haunted
        // halls. Their picture's candles: each wick's column holds wax
        // whose top row is where `rig::wicks` stands its flame, within a
        // texel.
        for theme in Theme::ALL {
            for seed in 0..6 {
                let (_, geo) = rigged(theme, seed);
                let hung = !geo.candelabra.is_empty();
                if theme != Theme::Haunted {
                    assert!(!hung && geo.votives.is_empty(), "{theme:?}");
                }
            }
        }
        let image = textures::embedded(stage_kits::HAUNTED_CANDELABRUM);
        let (w, h) = (image.width() as usize, image.height() as usize);
        let data = image.data.as_ref().unwrap();
        let front = (w as f32 * CANDELABRUM_FRONT).round() as usize;
        let [cw, ch] = at::CANDELABRUM_SIZE;
        for [along, up] in at::CANDELABRUM_WICKS {
            let x = ((along / cw + 0.5) * front as f32) as usize;
            // The topmost painted row in that column, under the wick.
            let top = (0..h)
                .find(|&y| data[(y * w + x) * 4 + 3] > 0 && data[(y * w + x) * 4] > 100)
                .expect("a candle under each wick");
            let at = (h - top) as f32 / h as f32 * ch;
            assert!(
                (at - up).abs() < ch / h as f32 * 1.5,
                "wick {along}: {at} against {up}"
            );
        }
    }

    #[test]
    fn a_lamp_burns_at_the_foot_of_the_haunted_halls_stairs() {
        // Only the haunted halls light the end of the tunnel their stairs
        // go down in: a lamp on its last step (a flame with no light of its
        // own, nothing of the rig's) and its glow on the end's stone.
        const { assert!(!Dressing::CLASSIC.stairs_lamp) };
        let (p, dir) = (GridPos::new(3, 3), Facing::North);
        for theme in Theme::ALL {
            let mut geo = LevelGeometry {
                stairs_lamp: Dressing::for_theme(theme).stairs_lamp,
                ..default()
            };
            geo.add_stairs(p, dir, Mouth::Doorway);
            let haunted = theme == Theme::Haunted;
            assert_eq!(geo.lamps.len(), usize::from(haunted), "{theme:?}");
            assert_eq!(geo.glows.is_empty(), !haunted, "{theme:?}");
            assert!(geo.fixtures.is_empty());
            let lowest = -((STAIR_STEPS + TUNNEL_STEPS) as f32) * STAIR_DROP;
            let end = 0.5 + TUNNEL_STEPS as f32 / STAIR_STEPS as f32;
            for &lamp in &geo.lamps {
                assert!((lamp.y - lowest).abs() < 1e-5, "{lamp:?}");
                let along = (lamp - cell_center(p)).dot(grid_dir(dir));
                assert!((along - (end - STAIRS_LAMP_IN)).abs() < 1e-4, "{along}");
            }
            // Its light is baked into the stone round it (alpha above 1),
            // the tunnel's end and its last steps; nowhere else is.
            let baked = |b: &QuadBuilder| b.colors.iter().filter(|c| c[3] > 1.0).count();
            let (walls, steps) = (baked(&geo.stair_walls), baked(&geo.stairs));
            assert_eq!(
                walls > 0 && steps > 0,
                haunted,
                "{theme:?}: {walls}, {steps}"
            );
            for c in geo.stair_walls.colors.iter().chain(&geo.stairs.colors) {
                assert!((1.0..=1.0 + STAIRS_LAMP_HEAT).contains(&c[3]), "{c:?}");
            }
        }
    }

    #[test]
    fn the_haunted_halls_paint_their_own_ceiling() {
        // Only the haunted halls' kit has a ceiling of its own: a vault bay
        // a cell, 128 texels square, that tiles.
        for (theme, kit) in Theme::ALL.into_iter().zip(&KITS) {
            assert_eq!(kit.ceiling.is_some(), theme == Theme::Haunted, "{theme:?}");
            if let Some(png) = kit.ceiling {
                let image = textures::kit_image(png, true);
                assert_eq!((image.width(), image.height()), (128, 128));
            }
        }
    }

    #[test]
    fn moonbeams_fall_from_the_grate_and_widen_to_the_floor() {
        // As wide as the grate at the top, wider at the floor; their fade
        // down to it is their picture's, in steps (`lighting.rs`).
        let shaft = shaft();
        let h = at::GRATE_SIZE * 0.5;
        for (p, c) in shaft.positions.iter().zip(&shaft.colors) {
            let (across, y) = (p[0].abs().max(p[2].abs()), p[1]);
            let want = if y > 0.5 { h } else { SHAFT_FOOT * 0.5 };
            assert!((across - want).abs() < 1e-6, "{p:?}");
            assert_eq!(c[3], 1.0);
        }
    }

    #[test]
    fn glow_maps_light_only_what_should_glow() {
        // The moon shows through a grate's opening, not its frame or the
        // bars of its grille; most of a vent's rock is dark crust, its
        // cracks burn far past white.
        let mask = gap_mask(stage_kits::HAUNTED_GRATE);
        let n = mask.width() as usize;
        let data = mask.data.as_ref().unwrap();
        let first = &data[..n * n * 4];
        let glowing = first.chunks_exact(4).filter(|p| p[0] > 128).count();
        let share = glowing as f32 / (n * n) as f32;
        assert!((0.12..0.45).contains(&share), "{share} of the grate glows");
        // Its middle is open; its rim and the middle of a bar are not.
        let at = |x: usize, y: usize| first[(y * n + x) * 4];
        assert!(at(n / 2 + 3, n / 2 + 3) > 128);
        assert!(at(1, 1) < 128 && at(n / 2 + 3, n / 2 - 1) < 128);
        let vent = vent_image(stage_kits::VENT);
        let data = vent.data.as_ref().unwrap();
        let hot = Vec3::from(VENT_HOT);
        let shown: Vec<Vec3> = data[..128 * 128 * 4]
            .chunks_exact(4)
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
            .map(|c| c.map(srgb_to_linear) * hot)
            .collect();
        let luma = |c: &Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let dark = shown.iter().filter(|c| luma(c) < 0.1).count();
        let white_hot = shown.iter().filter(|c| luma(c) > 3.0).count();
        assert!(dark * 2 > shown.len(), "the crust is dark");
        assert!(white_hot > 0 && white_hot * 10 < shown.len(), "{white_hot}");
    }

    #[test]
    fn trim_mitres_inside_and_outside_corners() {
        // An L of three cells: (1,1) and (2,1) along the top, (1,2) below.
        //   # # # #
        //   # . . #
        //   # . # #
        //   # # # #
        let mut map = Map::filled(4, 4, Tile::Wall);
        for (x, y) in [(1, 1), (2, 1), (1, 2)] {
            map.set(GridPos::new(x, y), Tile::Floor);
        }
        let any = |_: GridPos, _: Facing| true;
        use TrimEnd::*;
        // North wall of (1,1): inside corner with the west wall on its left;
        // on its right the wall carries on over (2,1).
        assert_eq!(
            trim_ends(&map, GridPos::new(1, 1), Facing::North, any),
            [Shorten, Flush]
        );
        // South wall of (2,1): its left (east) is solid, an inside corner; on
        // its right (west) the cell (1,1) is open and so is (1,2) below it:
        // the wall block (2,2) has an outside corner there.
        assert_eq!(
            trim_ends(&map, GridPos::new(2, 1), Facing::South, any),
            [Shorten, Extend]
        );
        // A wall without trim (like the stairs arch) gets a flush end instead.
        let none_west = |_: GridPos, d: Facing| d != Facing::West;
        assert_eq!(
            trim_ends(&map, GridPos::new(1, 1), Facing::North, none_west),
            [Flush, Flush]
        );
    }

    #[test]
    fn trim_stays_in_the_room_and_faces_out_of_the_wall() {
        let mut map = Map::filled(3, 3, Tile::Wall);
        map.set(GridPos::new(1, 1), Tile::Floor);
        let geo = LevelGeometry::build(&map, Facing::North, 1);
        assert!(!geo.trims.is_empty());
        let center = cell_center(GridPos::new(1, 1));
        for (ps, ns) in geo
            .trims
            .positions
            .chunks(4)
            .zip(geo.trims.normals.chunks(4))
        {
            let n = Vec3::from(ns[0]);
            for p in ps {
                // Enclosed cell: every mitre is cut short, nothing pokes out.
                assert!(
                    (1.0..=2.0).contains(&p[0]) && (1.0..=2.0).contains(&p[2]),
                    "{p:?}"
                );
            }
            // Faces point into the room, or straight up or down.
            let mid = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
            let inward = (center - mid).with_y(0.0);
            assert!(
                n.y.abs() > 0.99 || n.dot(inward) > 0.0,
                "trim face turned into the wall"
            );
        }
    }

    /// A 12x12 block with a 10x10 room in it.
    fn room() -> Map {
        let mut map = Map::filled(12, 12, Tile::Wall);
        for y in 1..11 {
            for x in 1..11 {
                map.set(GridPos::new(x, y), Tile::Floor);
            }
        }
        map
    }

    /// The cell and facing of a wall quad, from its centre and normal (the
    /// normal points back into the cell).
    fn wall_of(center: Vec3, normal: Vec3) -> (GridPos, Facing) {
        let dir = Facing::ALL
            .into_iter()
            .find(|&f| grid_dir(f).dot(-normal) > 0.99)
            .expect("walls face a grid direction");
        let c = center - grid_dir(dir) * 0.5;
        (GridPos::new(c.x.floor() as i32, c.z.floor() as i32), dir)
    }

    #[test]
    fn theme_order_indexes_the_stage_tables() {
        for (i, theme) in Theme::ALL.into_iter().enumerate() {
            assert_eq!(theme as usize, i);
        }
    }

    #[test]
    fn kit_dressing_follows_the_kit() {
        let map = room();
        for theme in Theme::ALL {
            let d = Dressing::for_theme(theme);
            let (mut panels, mut insets) = (0, 0);
            for seed in 0..12 {
                let (rig, geo) = rigged(theme, seed);
                let bays = depth::plan(&room_floor(), seed, theme, &rig);
                // No moss: the mossy wall's slot holds the haunted halls'
                // second wall, the mossy floor's the damp patches.
                assert_eq!(
                    geo.walls[1].is_empty(),
                    theme != Theme::Haunted,
                    "{theme:?}: no moss, and the second wall only in the haunted halls"
                );
                assert_eq!(
                    geo.floors[1].is_empty(),
                    bays.damp.is_empty(),
                    "{theme:?}: damp patches"
                );
                // Panels only on a whole stretch of wall.
                let panel_faces: Vec<(GridPos, Facing)> = geo.walls[3]
                    .positions
                    .chunks(4)
                    .zip(geo.walls[3].normals.chunks(4))
                    .map(|(ps, ns)| {
                        let center = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                        wall_of(center, Vec3::from(ns[0]))
                    })
                    .collect();
                for &(p, dir) in &panel_faces {
                    assert_eq!(trim_ends(&map, p, dir, |_, _| true), [TrimEnd::Flush; 2]);
                }
                panels += panel_faces.len();
                // Insets only in open cells, on the floor.
                for ps in geo.insets.positions.chunks(4) {
                    let center = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                    assert!((center.y - DECAL_OFFSET).abs() < 1e-6);
                    let p = GridPos::new(center.x.floor() as i32, center.z.floor() as i32);
                    assert!(Facing::ALL.into_iter().all(|f| map.is_walkable(p + f)));
                    insets += 1;
                }
                // Nothing hangs on a panel.
                for fixture in &geo.fixtures {
                    if let Mount::Wall(dir) = fixture.mount {
                        assert!(
                            !panel_faces.contains(&(fixture.cell, dir)),
                            "{theme:?}: {fixture:?} on a panel"
                        );
                    }
                }
                // The same seed dresses the same way, and panels never move
                // a torch candidate (the rig's fill).
                let again =
                    LevelGeometry::dress(&map, Facing::North, seed, &d, Some(&rig), Some(&bays));
                let counts = |g: &LevelGeometry| {
                    (
                        g.walls.each_ref().map(|w| w.indices.len()),
                        g.insets.indices.len(),
                        g.vines.indices.len(),
                    )
                };
                assert_eq!(counts(&geo), counts(&again));
                let plain = Dressing {
                    panels_mid_wall: false,
                    ..d
                };
                for p in map.positions().filter(|&p| map.is_walkable(p)) {
                    for dir in Facing::ALL.into_iter().filter(|&f| !map.is_walkable(p + f)) {
                        assert_eq!(
                            dress_face(&map, p, dir, seed, &d).torch,
                            dress_face(&map, p, dir, seed, &plain).torch,
                            "{theme:?}: panels moved a torch"
                        );
                    }
                }
            }
            assert!(panels > 0, "{theme:?}: no panels in 12 rooms");
            assert_eq!(insets > 0, d.inset > 0.0, "{theme:?}: insets");
        }
    }

    #[test]
    fn stage_kits_decode() {
        for (theme, kit) in Theme::ALL.into_iter().zip(&KITS) {
            for (i, png) in kit.textures.iter().chain([&kit.arch]).enumerate() {
                let image = textures::embedded(png);
                // A ground laid by place spans that many cells' worth.
                let span = if i == Role::Ground as usize {
                    depth::ground_span(theme) as u32
                } else {
                    1
                };
                assert_eq!(
                    (image.width(), image.height()),
                    (128 * span, 128 * span),
                    "{}",
                    kit.id
                );
            }
            assert!(
                (0.17..=1.0).contains(&kit.trim_band),
                "{}: trim band",
                kit.id
            );
            // A kit the dreams already carry is embedded once.
            if let Some(dream) = crate::dream_pool::THEMES.iter().find(|t| t.id == kit.id) {
                for (a, b) in kit.textures.iter().zip(&dream.textures) {
                    assert!(
                        std::ptr::eq(a.as_ptr(), b.as_ptr()),
                        "{}: embedded twice",
                        kit.id
                    );
                }
            }
        }
        for png in [stage_kits::VINES, stage_kits::FERN] {
            let image = textures::embedded(png);
            assert_eq!((image.width(), image.height()), (64, 64));
        }
    }

    #[test]
    fn stairs_go_on_down_through_the_doorway() {
        // A dead end entered from the south: the steps go down northwards,
        // through the arch's doorway, on into the rock cell (1, 0).
        let mut map = Map::filled(3, 4, Tile::Wall);
        map.set(GridPos::new(1, 1), Tile::StairsDown);
        map.set(GridPos::new(1, 2), Tile::Floor);
        let geo = LevelGeometry::build(&map, Facing::North, 3);
        let floors: usize = geo.floors.iter().map(|b| b.indices.len()).sum();
        assert_eq!(floors, 6, "only the corridor cell has a floor");
        // Every tread faces up, each further on and lower than the last,
        // down to the lowest at the tunnel's end; no black lid closes the
        // way. The pit's steps' faces face on down the flight (north), where
        // only someone past the stairs would see them.
        let quads = || {
            geo.stairs
                .positions
                .chunks(4)
                .zip(geo.stairs.normals.chunks(4))
        };
        let risers = quads().filter(|(_, n)| n[0][2] < -0.999).count();
        assert_eq!(risers, STAIR_STEPS);
        assert!(quads().all(|(_, n)| n[0] == [0.0, 1.0, 0.0] || n[0][2] < -0.999));
        let mut steps: Vec<(f32, f32)> = quads()
            .filter(|(_, n)| n[0] == [0.0, 1.0, 0.0])
            .map(|(q, _)| (q.iter().map(|p| p[2]).sum::<f32>() / 4.0, q[0][1]))
            .collect();
        steps.sort_by(|a, b| b.0.total_cmp(&a.0));
        assert!(steps.windows(2).all(|w| w[1].1 <= w[0].1), "{steps:?}");
        let lowest = steps.last().unwrap().1;
        let flight = (STAIR_STEPS + TUNNEL_STEPS) as f32;
        assert!((lowest + flight * STAIR_DROP).abs() < 1e-5, "{lowest}");
        assert!(
            (steps.last().unwrap().0 - 0.0).abs() < 0.2,
            "the tunnel ends in the rock"
        );
        // Past the arch (z < 1) nothing is wider than its doorway, and
        // nothing leaves the stairs' cell or the rock cell beyond it.
        for b in [&geo.stairs, &geo.stair_walls] {
            for p in &b.positions {
                assert!(
                    (1.0..=2.0).contains(&p[0]) && (0.0..=2.0).contains(&p[2]),
                    "{p:?}"
                );
                if p[2] < 1.0 - 1e-4 {
                    assert!((p[0] - 1.5).abs() <= DOORWAY_HALF + 1e-5, "{p:?}");
                }
            }
        }
        // The stairs' walls face in: the pit's and the tunnel's toward the
        // flight, the pit's far side back to the entrance, the tunnel's
        // ceiling down onto the steps.
        for (ps, ns) in geo
            .stair_walls
            .positions
            .chunks(4)
            .zip(geo.stair_walls.normals.chunks(4))
        {
            let mid = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
            let n = Vec3::from(ns[0]);
            let inward = n.x * (1.5 - mid.x) > 0.0;
            assert!(inward || n.z > 0.99 || n.y < -0.5, "{mid}: {n}");
        }
        assert_eq!(geo.arch.indices.len(), 6, "an arch on the north wall");
        assert_eq!(geo.arch.normals[0], [0.0, 0.0, 1.0]);
        // Every wall faces into its own cell.
        for (center, n) in wall_quads(&geo) {
            let cell = cell_center(GridPos::new(1, if center.z > 2.0 { 2 } else { 1 }));
            assert!(n.dot(cell - center) > 0.0, "wall at {center} faces out");
        }
    }

    #[test]
    fn stairs_go_on_down_under_a_floor_beyond_them() {
        // The corridor carries on past the stairs (1, 2), entered from the
        // south, to (1, 1): no arch stands there, so the flight goes on
        // down under that floor. Nothing of it stands in the corridor:
        // outside the stairs' own cell, nothing rises above the floor.
        let mut map = Map::filled(3, 5, Tile::Wall);
        map.set(GridPos::new(1, 1), Tile::Floor);
        map.set(GridPos::new(1, 2), Tile::StairsDown);
        map.set(GridPos::new(1, 3), Tile::Floor);
        let geo = LevelGeometry::build(&map, Facing::North, 3);
        assert!(geo.arch.is_empty(), "an arch over the floor beyond");
        let floors: usize = geo.floors.iter().map(|b| b.indices.len()).sum();
        assert_eq!(floors, 12, "the cells either side keep their floors");
        let in_stairs = |p: &[f32; 3]| (1.0..=2.0).contains(&p[0]) && (2.0..=3.0).contains(&p[2]);
        let mut beyond = 0;
        for b in [&geo.stairs, &geo.stair_walls] {
            for p in &b.positions {
                assert!(p[1] <= 1e-5, "{p:?} above the floor");
                if !in_stairs(p) {
                    assert!(
                        (1.0..=2.0).contains(&p[0]) && (1.0..2.0).contains(&p[2]),
                        "{p:?} outside the cell beyond"
                    );
                    beyond += 1;
                }
            }
        }
        assert!(beyond > 0, "the flight goes on under the floor beyond");
        let lowest = geo
            .stairs
            .positions
            .iter()
            .map(|p| p[1])
            .fold(0.0, f32::min);
        let flight = (STAIR_STEPS + TUNNEL_STEPS) as f32;
        assert!((lowest + flight * STEEP_DROP).abs() < 1e-5, "{lowest}");
    }

    #[test]
    fn the_ruins_seam_fill_lies_below_their_way_down() {
        // The way down out of the ruins, as `rebuild_level` builds it: every
        // step, wall and the tunnel's end stand above the seam fill, which
        // would otherwise cut the tunnel off with a lit floor.
        let floor = zrpg_core::ruins::floor();
        let mut geo = LevelGeometry::default();
        geo.add_stairs(floor.stairs, floor.stairs_dir, Mouth::Underground);
        let lowest = [&geo.stairs, &geo.stair_walls]
            .iter()
            .flat_map(|b| b.positions.iter().map(|p| p[1]))
            .fold(0.0, f32::min);
        assert!((lowest - UNDERGROUND_BOTTOM).abs() < 1e-5, "{lowest}");
        assert!(
            ruins::FILL_DEPTH < lowest - 0.05,
            "{} {lowest}",
            ruins::FILL_DEPTH
        );
    }

    #[test]
    fn arches_open_where_their_doorway_is_painted() {
        // The classic arch and every stage's: the cut takes the dark opening
        // they paint, about the doorway's whole area, and leaves the rest.
        let doorway = 2.0 * DOORWAY_HALF * (1.0 - DOORWAY_SPRING)
            + std::f32::consts::FRAC_PI_2 * DOORWAY_HALF * DOORWAY_HALF;
        for png in KITS.iter().map(|k| k.arch).chain([env::ARCH.color]) {
            let painted = textures::embedded(png);
            let cut = doorway_cut(textures::embedded(png));
            let (painted, cut) = (painted.data.unwrap(), cut.data.unwrap());
            let (mut open, mut dark) = (0, 0);
            for (p, c) in painted.chunks_exact(4).zip(cut.chunks_exact(4)) {
                if c[3] == 0 {
                    open += 1;
                    let luma = 0.3 * p[0] as f32 + 0.59 * p[1] as f32 + 0.11 * p[2] as f32;
                    dark += usize::from(luma < 70.0);
                } else {
                    assert_eq!(c[3], 255);
                }
            }
            let share = open as f32 / (painted.len() / 4) as f32;
            assert!((share - doorway).abs() < 0.02, "{share} open, {doorway}");
            assert!(dark as f32 > open as f32 * 0.97, "{dark} of {open} dark");
        }
    }
}
