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
use crate::depth::{self, Bays, PanelForm, Shade, Surface};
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
const TREAD_SHADOW: f32 = 0.6;
const NOSING: f32 = 0.035;
const NOSING_LIGHT: f32 = 2.0;

/// Wall variants, in the order of `env::WALLS`: plain, mossy, cracked, carved.
const WALL_KINDS: usize = 4;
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
/// A panel set into the floor: this wide, centred in its cell.
const INSET: f32 = 0.6;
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
        };
        match theme {
            // Damp burial vaults: frieze panels, ferns and vines.
            Theme::Crypt => kit(0.2, 0.1, 0.2, 0.3, 0.18, 0.1),
            // Tunnels of dull rock, panels carved in it on the walls but
            // none in the floors (pale under a lantern, one read as a
            // wooden hatch). Nothing grows: the glowing fungus is the one
            // green. No rib bone on the walls: its long grain read as
            // timber, a wall of it as a lining of boards, however pale.
            Theme::Catacombs => kit(0.15, 0.0, 0.0, 0.0, 0.0, 0.1),
            // Sealed royal tombs: gilded panels, well lit.
            Theme::Tombs => kit(0.3, 0.08, 0.15, 0.03, 0.02, 0.16),
            // Hot, cracked depths: bare, many fires.
            Theme::EmberDeep => kit(0.12, 0.15, 0.0, 0.0, 0.0, 0.18),
            // Cold gothic halls, not a jungle.
            Theme::Haunted => kit(0.25, 0.1, 0.25, 0.15, 0.08, 0.06),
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
    // Catacombs: rock and tiles with ivory inlay, worn to a dull grey so
    // the torch carries rock and bone alike, and the fungus is the one
    // green. Its carved panels and its members (the arch's ring, a
    // crystal's shelf, a lantern's cage) are cut from the rock itself
    // (`tools/make_stage_kits.py` recolours them into its family), the
    // members a step darker; the trims run in the rock (the kit's trim
    // band is the wall's) and the steps are the floor's tiles.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Ground,
        gain: Gains {
            wall: 1.47,
            ground: 1.06,
            structure: 0.9,
            detail: 1.39,
            trim: 1.46,
            ceiling: 0.99,
            stairs: 1.31,
        },
        roughness: [0.9, 0.75, 0.7, 0.75],
        saturation: [0.2, 0.25, 0.2, 0.2],
        ground_glow: 0.0,
        foliage: Color::srgb(0.81, 0.79, 0.63),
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
            structure: 1.47,
            detail: 1.38,
            trim: 1.45,
            ceiling: 1.05,
            stairs: 1.58,
        },
        roughness: [0.9, 0.85, 0.95, 0.8],
        saturation: [1.0; 4],
        ground_glow: 0.5,
        foliage: Color::WHITE,
    },
    // Haunted: silver-blue ashlar, grid tiles polished enough that the
    // moonlight pools streak across them, gothic tracery, crimson damask
    // panels.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Structure,
        gain: Gains {
            wall: 0.92,
            ground: 0.66,
            structure: 0.97,
            detail: 1.5,
            trim: 1.05,
            ceiling: 0.62,
            stairs: 1.01,
        },
        roughness: [0.85, 0.4, 0.8, 0.95],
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
/// A trim as a stage that `integrates` builds it, in its wall's light.
struct TrimLight {
    /// Its profile, cut a thin line short of where it meets the floor or
    /// the ceiling, for its contact shade.
    profile: &'static [Vec2],
    /// The height of the wall beside it whose light it takes: a hand's
    /// breadth (`TRIM_BESIDE`) above the skirting, below the cornice. A trim
    /// stands out of the shade the wall has where it meets the floor or the
    /// ceiling (the trim is what meets them now), so it takes the light the
    /// stone round it shows, and is dark only along its joints.
    beside: f32,
    /// The share of that light each segment of the profile takes at its
    /// first point and its last (the profile runs from the bottom up, so
    /// across the skirting's top from its edge in to the wall, and across
    /// the cornice's soffit from the wall out).
    light: &'static [[f32; 2]],
}

/// How far beyond a trim the wall whose light it takes is.
const TRIM_BESIDE: f32 = 0.1;
/// The contact lines where a trim meets the floor or the ceiling: this
/// tall, and this dark at the joint itself.
const TRIM_LINE: f32 = 0.012;
const TRIM_CONTACT: f32 = 0.55;

/// The skirting: its contact line with the floor, its face, its chamfer,
/// and its top, darker where it meets the wall.
const SKIRTING: TrimLight = TrimLight {
    profile: &[
        Vec2::new(0.035, 0.0),
        Vec2::new(0.035, TRIM_LINE),
        Vec2::new(0.035, 0.065),
        Vec2::new(0.02, 0.085),
        Vec2::new(0.0, 0.085),
    ],
    beside: 0.085 + TRIM_BESIDE,
    light: &[[TRIM_CONTACT, 1.0], [1.0, 1.0], [1.0, 1.0], [0.92, 0.7]],
};
/// The cornice: its soffit (in its own shade, darkest at the wall), lower
/// face, cove, upper face, and its contact line with the ceiling.
const CORNICE: TrimLight = TrimLight {
    profile: &[
        Vec2::new(0.0, 0.86),
        Vec2::new(0.022, 0.86),
        Vec2::new(0.022, 0.9),
        Vec2::new(0.05, 0.95),
        Vec2::new(0.05, 1.0 - TRIM_LINE),
        Vec2::new(0.05, 1.0),
    ],
    beside: 0.86 - TRIM_BESIDE,
    light: &[
        [0.45, 0.6],
        [1.0, 1.0],
        [0.9, 0.9],
        [0.95, 0.95],
        [0.95, TRIM_CONTACT],
    ],
};
/// Vines take this share of their wall's baked light (their own leaves
/// shade them), cut where the wall is.
const VINES_LIGHT: f32 = 0.9;
const VINES_CUTS_ACROSS: [f32; 7] = [0.0, 0.14, 0.32, 0.5, 0.68, 0.86, 1.0];
const VINES_CUTS_UP: [f32; 4] = [VINES_BOTTOM, 0.7, 0.87, 1.0];
/// A fern's top takes its wall's light at this height (about its own).
const FERN_TOP: f32 = 0.42;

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

/// Where a vertex of a trim is, for its shade.
#[derive(Clone, Copy, Debug)]
struct TrimVertex {
    /// Across its wall: 0 at the wall's left end, 1 at its right (a mitre
    /// runs a little past them).
    u: f32,
    /// The middle, across the wall, of the piece of the trim it is on.
    mid: f32,
    /// Its height.
    y: f32,
    /// Which segment of the profile it is on, and at which of its points
    /// (0 its first, 1 its last).
    segment: usize,
    end: usize,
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
    /// Light rig fixtures with surfaces of their own: lava vents set into
    /// the floor and moon grates in the ceiling. (The classic set has none;
    /// its slots hold a plain floor and ceiling.)
    vent: Handle<GradedMaterial>,
    grate: Handle<GradedMaterial>,
    /// Where a stage `integrates` (`depth::integrates`), the glow at the
    /// back of its recesses and its windows' glass are graded with the
    /// stone round them: they darken and drain with distance as it does.
    /// Elsewhere (`None`) they are the shared plain ones.
    glow: Option<Handle<GradedMaterial>>,
    window: Option<Handle<GradedMaterial>>,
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
    /// What glows at the back of a stage's recesses (`depth.rs`): plain
    /// light in its mesh's colours, added over the stone behind it, and in
    /// the haze like the stone round it.
    glow: Handle<StandardMaterial>,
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
    let paving = KITS[Theme::EmberDeep as usize].textures[Role::Ground as usize];
    let vent = images.add(vent_image(stage_kits::VENT, mean_tint(paving)));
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
        glow: plain.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Add,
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
        walls,
        floors,
        glow: None,
        window: None,
    }
}

/// How hot a lava vent's cracks burn at their cores (linear, per channel,
/// over the paint): past white in red and green, so after tonemapping the
/// core shows yellow, most of a crack orange and its edges red...
const VENT_HOT: [f32; 3] = [4.0, 2.6, 0.3];
/// ...while the crust between them keeps this much of its paint, in the
/// colour of the ember deep's own paving: dark rock.
const VENT_CRUST: f32 = 0.3;
/// A vent shows where its rock cracks this much or more, and within this
/// far of its middle (in its picture); elsewhere the floor's own stones
/// meet the glow along a ragged edge.
const VENT_SHOWS: (f32, f32) = (0.2, 0.32);
/// Window glass set back in a reveal (where a stage `integrates`): the
/// night sky this many times over, near the glass about half as light as
/// white once tonemapped, a light that sits in its stone; on a wall
/// (`lighting::window_material`) it burns brighter.
const WINDOW_SET_IN: f32 = 0.75;
/// A moon grate's gaps glow this many times the moon's colour: the
/// brightest thing in a haunted hall. Its bars are stone, lit as stone.
const GRATE_GLOW: f32 = 5.0;
/// A tracery's gaps are its darkest, deepest-cut parts: below this linear
/// luminance a pixel is all gap, above the next all bar.
const GAP_DARK: f32 = 0.06;
const GAP_LIGHT: f32 = 0.16;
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

/// Where the moon shows through a tracery: white in its gaps, black on its
/// bars, for the grate's glow.
fn gap_mask(png: &[u8]) -> Image {
    textures::kit_image_mapped(png, false, |c| {
        let luma = c.map(srgb_to_linear).dot(Vec3::new(0.2126, 0.7152, 0.0722));
        Vec3::splat(smoothstep(GAP_LIGHT, GAP_DARK, luma))
    })
}

/// How much a vent's paint (sRGB, 0 to 1) cracks: red paint with little
/// blue in it.
fn vent_crack(c: Vec3) -> f32 {
    ((c.x - 1.5 * c.z) / 0.5).clamp(0.0, 1.0)
}

/// A lava vent's rock (volcanic-wildlands' ground), worked out for its
/// unlit material, which draws it `VENT_HOT` times over: the cracks burn
/// red at their edges, orange through most of them and yellow at their
/// cores; the crust between them is dark rock, tinted `crust` (the
/// paving's own colour, at luminance 1). Its alpha cuts it to its cracks
/// and its middle (`VENT_SHOWS`), so the floor's own stones meet it.
fn vent_image(png: &[u8], crust: Vec3) -> Image {
    let hot = Vec3::from(VENT_HOT);
    let mut image = textures::embedded(png);
    let w = image.width() as usize;
    let h = image.height() as usize;
    let data = image.data.take().expect("decoded image has data");
    let to_srgb = |l: f32| {
        let l = l.clamp(0.0, 1.0);
        let s = if l <= 0.003_130_8 {
            l * 12.92
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round() as u8
    };
    image.data = Some(
        data.chunks_exact(4)
            .enumerate()
            .flat_map(|(i, p)| {
                let c = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0;
                let crack = vent_crack(c);
                let rock = c.map(srgb_to_linear) * VENT_CRUST * crust;
                // Red first, then green, then blue: red, orange, yellow.
                let fire = Vec3::new(crack, crack.powi(4), crack.powi(8));
                let out = (rock * (1.0 - crack) + fire * hot) / hot;
                let uv = Vec2::new(
                    ((i % w) as f32 + 0.5) / w as f32,
                    ((i / w) as f32 + 0.5) / h as f32,
                );
                let shows = crack >= VENT_SHOWS.0 || uv.distance(Vec2::splat(0.5)) < VENT_SHOWS.1;
                [
                    to_srgb(out.x),
                    to_srgb(out.y),
                    to_srgb(out.z),
                    if shows { 255 } else { 0 },
                ]
            })
            .collect(),
    );
    // A cutout's mips: far off, the vent keeps its size and the heat of its
    // cracks (plain averaged mips would fade its edge under the mask and
    // mix the cut-away crust into its colour).
    textures::cutout_image_of(image)
}

/// A surface's mean linear colour, scaled to luminance 1: its hue alone.
fn mean_tint(png: &[u8]) -> Vec3 {
    let colors = textures::opaque_colors(png);
    let mean = colors.iter().copied().sum::<Vec3>() / colors.len().max(1) as f32;
    mean / mean.dot(Vec3::new(0.2126, 0.7152, 0.0722)).max(1e-6)
}

/// How much of a light a stage's kit surfaces mirror at a grazing angle:
/// Bevy's grazing reflectance is `saturate(dot(f0, 16.5))`, half of it at
/// 0.25. The catacombs' dull rock mirrors next to none, so a far frame or
/// floor does not take the torch's colour as a smooth sheen.
fn reflectance(theme: Theme) -> f32 {
    match theme {
        Theme::Catacombs => 0.08,
        _ => 0.25,
    }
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
    // Walls and grounds tile; structure and detail are panels.
    let tex: [Handle<Image>; 4] =
        core::array::from_fn(|r| images.add(textures::kit_image(kit.textures[r], r < 2)));
    let arch_image = images.add(textures::kit_image_of(
        doorway_cut(textures::embedded(kit.arch)),
        false,
    ));
    let sconce = sconce.material(true, &look, materials);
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
                reflectance: reflectance(theme),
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
    let integrates = depth::integrates(theme);
    // A panel set into the floor is no lighter than the floor round it.
    let inset = if integrates {
        let [ground_l, detail_l] = [Role::Ground, Role::Detail]
            .map(|r| textures::mean_lightness(kit.textures[r as usize]));
        let gain = g.detail.min(inset_gain(g.ground, ground_l, detail_l));
        surface(&tex[3], Role::Detail, gain, dark, plain)
    } else {
        detail.clone()
    };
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
        &tex[style.ceiling as usize],
        style.ceiling,
        g.ceiling,
        dark,
        plain,
    );
    // Stairs never glow, even where the ground does.
    let stairs = surface(
        &tex[style.stairs as usize],
        style.stairs,
        g.stairs,
        dark,
        plain,
    );
    let arch = surface(&arch_image, Role::Wall, g.wall, dark, plain);
    // Its doorway is open: the steps go on down through it.
    if let Some(mut m) = materials.get_mut(&arch) {
        m.base.alpha_mode = AlphaMode::Mask(0.5);
    }
    // Tracery with the moon behind it: the structure surface, its bars lit
    // as stone (its own light shines down, away from it) and its gaps
    // glowing.
    let grate = {
        let structure = Role::Structure as usize;
        let mut look = look.clone();
        look.set_saturation(style.saturation[structure]);
        materials.add(look.graded(StandardMaterial {
            base_color: Color::linear_rgb(g.structure, g.structure, g.structure),
            base_color_texture: Some(tex[structure].clone()),
            emissive: rig::MOON.to_linear() * GRATE_GLOW,
            emissive_texture: Some(images.add(gap_mask(kit.textures[structure]))),
            perceptual_roughness: style.roughness[structure],
            metallic: 0.0,
            reflectance: reflectance(theme),
            ..default()
        }))
    };
    // The vent's rock shows by its own glow alone (unlit): its light burns
    // a hand's breadth above it and would burn lit rock white. Its cracks
    // glow and its crust stays dark (`vent_image`), cut to a ragged edge
    // where the floor's own stones meet it; the floor around it takes the
    // light.
    let [hot_r, hot_g, hot_b] = VENT_HOT;
    let vent = materials.add(look.graded(StandardMaterial {
        base_color: Color::linear_rgb(hot_r, hot_g, hot_b),
        base_color_texture: Some(vent.clone()),
        unlit: true,
        alpha_mode: AlphaMode::Mask(0.5),
        ..default()
    }));
    // The ground where it is damp (`depth.rs`): the same paint, wet enough
    // to catch the lights.
    let wet = materials.get(&ground).cloned().map(|mut m| {
        m.base.perceptual_roughness = WET_ROUGHNESS;
        m.base.reflectance = WET_REFLECTANCE;
        materials.add(m)
    });
    // Vines and ferns, in the walls' own saturation where the stage
    // integrates.
    let mut cutout = |image: &Handle<Image>| {
        let mut look = look.clone();
        if integrates {
            look.set_saturation(style.saturation[Role::Wall as usize]);
        }
        materials.add(look.graded(StandardMaterial {
            base_color: style.foliage,
            base_color_texture: Some(image.clone()),
            perceptual_roughness: 0.9,
            metallic: 0.0,
            reflectance: reflectance(theme),
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: None,
            ..default()
        }))
    };
    let (vines, fern) = (cutout(&foliage[0]), cutout(&foliage[1]));
    // What glows at the back of a recess, and window glass: plain light in
    // their meshes' colours (the glow added over the stone behind it), in
    // the haze and graded with distance like the stone round them, the glow
    // as light is (it keeps its colour, as a lit pixel does).
    let glow = integrates.then(|| {
        materials.add(look.graded_light(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Add,
            ..default()
        }))
    });
    let window = integrates.then(|| {
        let sky = rig::WINDOW_SKY.to_linear() * WINDOW_SET_IN;
        materials.add(look.graded(StandardMaterial {
            base_color: Color::LinearRgba(sky.with_alpha(1.0)),
            unlit: true,
            ..default()
        }))
    });
    Skin {
        // Mossy walls and floors are never drawn in a stage: the mossy
        // wall's slot holds the plain wall, the mossy floor's the ground
        // where it is damp.
        walls: [wall.clone(), wall, structure, detail],
        floors: [ground.clone(), wet.unwrap_or(ground)],
        inset,
        ceiling,
        stairs,
        arch,
        trim,
        vines,
        fern,
        sconce,
        vent,
        grate,
        glow,
        window,
    }
}

/// The largest gain at which a panel set into the floor, its picture of
/// mean lightness `detail` (OKLab L), is no lighter than the floor round it
/// (`ground`, at `ground_gain`): lightness goes as the cube root of a gain.
fn inset_gain(ground_gain: f32, ground: f32, detail: f32) -> f32 {
    ground_gain * (ground / detail.max(1e-6)).powi(3)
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
            // Window glass makes its own light (unlit), and so does what
            // glows in a recess; graded with the stone round them where the
            // stage has its own (`Skin::glow`), else plain.
            for (builder, graded, plain_one) in [
                (geo.windows, &skin.window, &mats.window),
                (geo.glows, &skin.glow, &mats.glow),
            ] {
                if builder.is_empty() {
                    continue;
                }
                let mesh = Mesh3d(meshes.add(builder.into_mesh()));
                match graded {
                    Some(m) => parent.spawn((mesh, MeshMaterial3d(m.clone()))),
                    None => parent.spawn((mesh, MeshMaterial3d(plain_one.clone()))),
                };
            }
            // WebGL2 shades a dozen lights at most, the hand torch aside.
            debug_assert!(
                geo.fixtures.len() <= 12,
                "{} lights placed",
                geo.fixtures.len()
            );
            // A window set back in its reveal wears no halo: the cold light
            // on its reveal is its glow.
            let halos = skin.window.is_none();
            for (i, fixture) in geo.fixtures.iter().enumerate() {
                let halo = halos || fixture.kind != Kind::ColdWindow;
                lighting::spawn_fixture(
                    parent,
                    &torch_assets,
                    &mut plain,
                    fixture,
                    i as f32 * 2.3,
                    halo,
                );
            }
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
    /// The light rig's own surfaces: lava vents in the floor, moon grates in
    /// the ceiling and window slits. (Its fire boxes, lantern cages and
    /// shelves are built in the stage's structure surface, `walls[2]`; the
    /// moonbeams under the grates are `lighting.rs`'s.)
    vents: QuadBuilder,
    grates: QuadBuilder,
    windows: QuadBuilder,
    /// The cold and warm lights at the backs of a stage's recesses
    /// (`depth.rs`); the embers in a fissure are in `vents`.
    glows: QuadBuilder,
    /// Every light on the floor, for `lighting.rs` to kindle.
    fixtures: Vec<Fixture>,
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

/// Whether a stage floor's wall of `p` toward `dir` holds a carved panel: a
/// face the dressing carves (on a whole stretch of wall), and not where a
/// fixture of the light rig hangs (a panel gives way to it: the light at
/// the end of the first view may land on one). A stage that `integrates`
/// (`depth::integrates`) sets none on the stairs' cell either, whose walls
/// frame the way down; the others keep every panel they always had. The
/// level builds it; the bays set it into its wall.
pub(crate) fn panel_at(
    map: &Map,
    p: GridPos,
    dir: Facing,
    seed: u64,
    d: &Dressing,
    fixtures: &[Fixture],
    integrates: bool,
) -> bool {
    !(integrates && map.get(p) == Tile::StairsDown)
        && dress_face(map, p, dir, seed, d).panel
        && !fixtures
            .iter()
            .any(|f| f.cell == p && f.mount == Mount::Wall(dir))
}

/// Whether the floor of `p` holds a panel set into it: an open cell (floor
/// on all four sides), not the stairs, that the dressing picks, with no
/// fixture standing on or set into it.
pub(crate) fn inset_at(
    map: &Map,
    p: GridPos,
    seed: u64,
    d: &Dressing,
    fixtures: &[Fixture],
) -> bool {
    map.get(p) != Tile::StairsDown
        && Facing::ALL.into_iter().all(|f| map.is_walkable(p + f))
        && roll(seed, p, 50) < d.inset
        && !fixtures
            .iter()
            .any(|f| f.cell == p && (f.mount == Mount::Floor || f.kind.stands_on_floor()))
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
        let mut geo = LevelGeometry::default();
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
        let recess = |p: GridPos, dir: Facing| bays.and_then(|b| b.recess(p, dir));
        // A stage that `integrates` builds its pieces in its baked light:
        // insets, its arch and vines take the bake of what they sit on, and
        // so do its trims and ferns where it bakes those too
        // (`depth::bakes_trims`); elsewhere they keep their flat shades. Its
        // carved panels sit in their walls as its `panel_form` has them.
        let theme = bays.and_then(Bays::theme);
        let integrates = theme.is_some_and(depth::integrates);
        let baked = shade.as_ref().filter(|_| integrates);
        let baked_trims = baked.filter(|_| theme.is_some_and(depth::bakes_trims));
        let form = theme.map_or(PanelForm::Off, depth::panel_form);
        let framed = theme.is_some_and(depth::panel_framed);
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
                if inset_at(map, p, seed, d, fixtures) {
                    match baked {
                        Some(shade) => shade.inset(&mut geo.insets, p, INSET * 0.5, framed),
                        None => geo.add_inset(p, (nw + ne + se + sw) * 0.25 * FLOOR_BRIGHTNESS),
                    }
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
                let base_ends =
                    has_baseboard(p, dir).then(|| trim_ends(map, p, dir, has_baseboard));
                match baked_trims {
                    // Each in the light of the wall beside it, cut where the
                    // wall is cut, so its corners' shade, its grime and the
                    // spill of a glow fall across both alike; dark only
                    // along its joints.
                    Some(shade) => {
                        let bake = shade.wall_bake(p, dir);
                        let (cuts, _) = bake.cuts();
                        let lit = |trim: &'static TrimLight| {
                            let bake = &bake;
                            move |v: TrimVertex| {
                                let light = bake.light(v.u.clamp(0.0, 1.0), trim.beside)
                                    * bake.stepped(v.mid.clamp(0.0, 1.0), trim.beside);
                                light * trim.light[v.segment][v.end]
                            }
                        };
                        geo.add_trim(p, dir, CORNICE.profile, crown_ends, &cuts, &lit(&CORNICE));
                        if let Some(ends) = base_ends {
                            geo.add_trim(p, dir, SKIRTING.profile, ends, &cuts, &lit(&SKIRTING));
                        }
                    }
                    None => {
                        let flat =
                            |shade: fn(f32) -> f32| move |v: TrimVertex| Vec3::splat(shade(v.y));
                        geo.add_trim(p, dir, &CROWN, crown_ends, &[], &flat(crown_shade));
                        if let Some(ends) = base_ends {
                            geo.add_trim(p, dir, &BASEBOARD, ends, &[], &flat(baseboard_shade));
                        }
                    }
                }
                if stairs && dir == stairs_dir {
                    match baked {
                        // The arch's picture, cut and baked as its wall.
                        Some(shade) => shade.wall(&mut geo.arch, p, dir),
                        None => {
                            let (foot, top) = (light * WALL_FOOT_SHADE, light * WALL_TOP_SHADE);
                            geo.arch.quad_shaded(wall, UV, [foot, foot, top, top]);
                        }
                    }
                    continue;
                }
                let mut face = dress_face(map, p, dir, seed, d);
                // A panel gives way to a fixture (the light at the end of
                // the first view may land on one), and, where the stage
                // integrates, stands nowhere by the stairs (`panel_at`,
                // which the bays share).
                if face.panel && !panel_at(map, p, dir, seed, d, fixtures, integrates) {
                    face.kind = 0;
                    face.panel = false;
                }
                match &shade {
                    Some(shade) => {
                        match (face.panel, form) {
                            // Set into its wall: the wall's own stone round
                            // it (its hole left by `Shade::wall`), its reveal
                            // in that stone, the carving at its back.
                            (true, PanelForm::Recessed) => {
                                let [stone, _, _, carving] = &mut geo.walls;
                                shade.wall(stone, p, dir);
                                let into = depth::PanelInto {
                                    wall: stone,
                                    back: carving,
                                };
                                shade.panel(into, p, dir, framed);
                            }
                            (true, PanelForm::Flush) => {
                                shade.flush_panel(&mut geo.walls[face.kind], p, dir);
                            }
                            _ => shade.wall(&mut geo.walls[face.kind], p, dir),
                        }
                        if let Some(recess) = recess(p, dir) {
                            let into = depth::RecessInto {
                                wall: &mut geo.walls[face.kind],
                                glow: &mut geo.glows,
                                ember: &mut geo.vents,
                            };
                            depth::add_recess(into, recess);
                        }
                        if shade.window_set_in(p, dir) {
                            shade.window_reveal(&mut geo.walls[0], p, dir);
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
                    let out = -forward * DECAL_OFFSET;
                    match baked {
                        // In their wall's light, a little darker for their
                        // own leaves' shade, cut where the wall is.
                        Some(shade) => {
                            let bake = shade.wall_bake(p, dir);
                            let at = |u: f32, y: f32| l + out + right * u + Vec3::Y * y;
                            let color = |u: f32, y: f32| {
                                (bake.light(u, y) * VINES_LIGHT).extend(1.0).to_array()
                            };
                            // The picture runs from the vines' foot (V 1)
                            // to the ceiling (V 0).
                            let v = |y: f32| (h - y) / (h - VINES_BOTTOM);
                            let (across, up) = (VINES_CUTS_ACROSS, VINES_CUTS_UP);
                            for j in 0..up.len() - 1 {
                                for i in 0..across.len() - 1 {
                                    let (u0, u1, y0, y1) =
                                        (across[i], across[i + 1], up[j], up[j + 1]);
                                    geo.vines.quad_rgba(
                                        [at(u0, y0), at(u1, y0), at(u1, y1), at(u0, y1)],
                                        [[u0, v(y0)], [u1, v(y0)], [u1, v(y1)], [u0, v(y1)]],
                                        [
                                            color(u0, y0),
                                            color(u1, y0),
                                            color(u1, y1),
                                            color(u0, y1),
                                        ],
                                    );
                                }
                            }
                        }
                        None => {
                            let (l, r) = (l + out, r + out);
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
                }
            }
            // No fern stands before a recess.
            let recessed = Facing::ALL.into_iter().any(|dir| recess(p, dir).is_some());
            if !stairs && !on_floor(p) && !recessed && roll(seed, p, 30) < d.fern {
                geo.add_fern(map, p, seed, baked_trims);
            }
        }
        // The stage's ribs, pilasters and posts, in its own stone or timber.
        if let Some(bays) = bays {
            let into = match bays.surface() {
                Surface::Wall => &mut geo.walls[0],
                Surface::Timber => &mut geo.walls[2],
                Surface::Trim => &mut geo.trims,
            };
            bays.build(into, seed);
        }
        match rig {
            Some(rig) => {
                for fixture in rig {
                    // A window's glass lies back in its reveal where the
                    // stage sets it in (`Shade::window_set_in`).
                    let set_in = match fixture.mount {
                        Mount::Wall(dir) => shade
                            .as_ref()
                            .is_some_and(|s| s.window_set_in(fixture.cell, dir)),
                        _ => false,
                    };
                    geo.add_fixture(fixture, set_in);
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
                        geo.add_fixture(&Fixture::classic_torch(p, dir), false);
                    }
                }
            }
        }
        geo
    }

    /// Extrude a trim `profile` along the wall of cell `p` facing `dir`, cut
    /// across at `cuts` (from 0 at the wall's left end to 1 at its right;
    /// none: one piece from end to end, its ends its own), each vertex
    /// coloured by `shade` from where it is ([`TrimVertex`]).
    fn add_trim(
        &mut self,
        p: GridPos,
        dir: Facing,
        profile: &[Vec2],
        ends: [TrimEnd; 2],
        cuts: &[f32],
        shade: &dyn Fn(TrimVertex) -> Vec3,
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
        for (segment, seg) in profile.windows(2).enumerate() {
            let (a, b) = (seg[0], seg[1]);
            let (al, ar) = (reach(a, ends[0], -1.0), reach(a, ends[1], 1.0));
            let (bl, br) = (reach(b, ends[0], -1.0), reach(b, ends[1], 1.0));
            // Texture: U along the wall, V along the profile, 1 unit = 1 tile.
            let len = (b - a).length();
            let (va, vb) = (0.5 - arc, 0.5 - arc - len);
            // The pieces along the wall: from each end (a mitre's own at
            // each point) to the cuts that fall clear inside both.
            let inner: Vec<f32> = cuts
                .iter()
                .map(|c| c - 0.5)
                .filter(|&s| s > al.max(bl) + 0.005 && s < ar.min(br) - 0.005)
                .collect();
            let lefts = std::iter::once((al, bl)).chain(inner.iter().map(|&s| (s, s)));
            let rights = inner
                .iter()
                .map(|&s| (s, s))
                .chain(std::iter::once((ar, br)));
            for ((sa0, sb0), (sa1, sb1)) in lefts.zip(rights) {
                let mid = (sa0 + sb0 + sa1 + sb1) * 0.25 + 0.5;
                let color = |s: f32, y: f32, end: usize| {
                    let v = TrimVertex {
                        u: s + 0.5,
                        mid,
                        y,
                        segment,
                        end,
                    };
                    shade(v).extend(1.0).to_array()
                };
                self.trims.quad_rgba(
                    [at(a, sa0), at(a, sa1), at(b, sb1), at(b, sb0)],
                    [
                        [sa0 + 0.5, va],
                        [sa1 + 0.5, va],
                        [sb1 + 0.5, vb],
                        [sb0 + 0.5, vb],
                    ],
                    [
                        color(sa0, a.y, 0),
                        color(sa1, a.y, 0),
                        color(sb1, b.y, 1),
                        color(sb0, b.y, 1),
                    ],
                );
            }
            arc += len;
        }
    }

    /// A detail panel set into the floor of cell `p`, lit as the floor
    /// around it.
    fn add_inset(&mut self, p: GridPos, light: f32) {
        let c = cell_center(p) + Vec3::Y * DECAL_OFFSET;
        let h = INSET * 0.5;
        self.insets.quad(
            [
                c + Vec3::new(-h, 0.0, h),
                c + Vec3::new(h, 0.0, h),
                c + Vec3::new(h, 0.0, -h),
                c + Vec3::new(-h, 0.0, -h),
            ],
            light,
        );
    }

    /// A light rig fixture's own geometry, from the stage's own surfaces
    /// (its flames, halos, moonbeam and light are `lighting.rs`'s): a
    /// sconce, a crystal's shelf, a window, a brazier's fire box, a lava
    /// vent, a lantern's cage and chain, or a moon grate. A ghost light is
    /// nothing but light. A window `set_in` has its glass back in a reveal
    /// (its hole and reveal are the wall's, `Shade::window_reveal`).
    fn add_fixture(&mut self, f: &Fixture, set_in: bool) {
        // Each kind fits one way (`Kind::fits`); the rig never plans another.
        debug_assert!(f.kind.fits(f.mount), "{f:?} is mis-mounted");
        let wall = || match f.mount {
            Mount::Wall(dir) | Mount::Corner(dir) => dir,
            Mount::Floor | Mount::Ceiling => panic!("{f:?} needs a wall"),
        };
        match f.kind {
            Kind::WallTorch | Kind::Candles => self.add_sconce(f.cell, wall()),
            Kind::Crystal => self.add_shelf(f.cell, wall()),
            Kind::ColdWindow => self.add_window(f.cell, wall(), set_in),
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
    /// the top. `set_in`: it lies back in a reveal (`depth::WINDOW_DEPTH`);
    /// else it is laid on the wall.
    fn add_window(&mut self, p: GridPos, dir: Facing, set_in: bool) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let back = if set_in {
            depth::WINDOW_DEPTH
        } else {
            -DECAL_OFFSET
        };
        let wall = cell_center(p) + f * (0.5 + back);
        let (bottom, top) = (
            at::WINDOW_MIDDLE - at::WINDOW_HEIGHT * 0.5,
            at::WINDOW_MIDDLE + at::WINDOW_HEIGHT * 0.5,
        );
        let half = r * at::WINDOW_WIDTH * 0.5;
        let y = |h: f32| Vec3::Y * h;
        self.windows.quad_shaded(
            [
                wall - half + y(bottom),
                wall + half + y(bottom),
                wall + half + y(top),
                wall - half + y(top),
            ],
            UV,
            [0.7, 0.7, 1.0, 1.0],
        );
        // Mullions: dark iron in front of the glass, one up and one across.
        let bar = wall - f * DECAL_OFFSET;
        let (thin, dark) = (r * MULLION * 0.5, 0.06);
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
        // The sill and the lintel, in the stage's structure stone.
        let frame = cell_center(p) + f * (0.5 - SILL_DEPTH * 0.5);
        let span = across(dir, at::WINDOW_WIDTH * 0.5 + 0.04, SILL_DEPTH * 0.5);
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
    /// right angles, the classic way to fake a bush. Where it is `baked`,
    /// its foot takes the floor's light where it stands and its top the
    /// light of the wall it is tucked against.
    fn add_fern(&mut self, map: &Map, p: GridPos, seed: u64, baked: Option<&Shade>) {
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
        let left = cell_center(p) + f * 0.5 - r * 0.5;
        let bake = baked.map(|s| (s, s.wall_bake(p, dir)));
        for axis in [(f + r).normalize(), (f - r).normalize()] {
            let (a, b) = (base - axis * half, base + axis * half);
            let up = Vec3::Y * FERN_SIZE;
            let corners = [a, b, b + up, a + up];
            match &bake {
                Some((shade, wall)) => {
                    let color = |q: Vec3| {
                        let light = if q.y < 0.01 {
                            shade.floor_light(p, q)
                        } else {
                            wall.light(((q - left).dot(r)).clamp(0.0, 1.0), FERN_TOP)
                        };
                        light.extend(1.0).to_array()
                    };
                    self.ferns.quad_rgba(corners, UV, corners.map(color));
                }
                None => self.ferns.quad(corners, 0.9),
            }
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
    for across in [Vec3::X, Vec3::Z] {
        b.quad_rgba(
            [
                -across * foot,
                across * foot,
                across * h + Vec3::Y * top,
                -across * h + Vec3::Y * top,
            ],
            UV,
            [
                [1.0, 1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ],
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
                    Surface::Wall => g.walls[0].positions.len(),
                    Surface::Timber => g.walls[2].positions.len(),
                    Surface::Trim => g.trims.positions.len(),
                };
                assert!(count(&geo) > count(&plain), "{theme:?}: no bays built");
                assert!(geo.ceilings.positions.len() > plain.ceilings.positions.len() * 9);
                // The rig's lights are the same with and without them.
                assert_eq!(geo.fixtures, plain.fixtures);
                // A recess takes its wall's vines and ferns away, no more.
                let vined = |g: &LevelGeometry| {
                    let faces = g.vines.positions.chunks(4).zip(g.vines.normals.chunks(4));
                    faces
                        .map(|(ps, ns)| {
                            let center = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                            wall_of(center, Vec3::from(ns[0]))
                        })
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                };
                assert!(vined(&geo) <= vined(&plain));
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
            }
            // Each stage builds its own fixtures, and only those: windows
            // end the haunted halls and are the fallen keep's accent; every
            // stage holds sconces (torches, or the haunted halls' candles).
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
    fn moonbeams_fall_from_the_grate_and_fade_to_the_floor() {
        let shaft = shaft();
        let h = at::GRATE_SIZE * 0.5;
        for (p, c) in shaft.positions.iter().zip(&shaft.colors) {
            let (across, y) = (p[0].abs().max(p[2].abs()), p[1]);
            if y > 0.5 {
                // As wide as the grate at the top, and full there...
                assert!((across - h).abs() < 1e-6 && c[3] == 1.0);
            } else {
                // ...wider and gone at the floor.
                assert!((across - SHAFT_FOOT * 0.5).abs() < 1e-6 && c[3] == 0.0);
            }
        }
    }

    #[test]
    fn glow_maps_light_only_what_should_glow() {
        // The moon shows through a tracery's gaps, not its bars; most of a
        // vent's rock is dark crust, its cracks burn far past white.
        let mask = gap_mask(KITS[Theme::Haunted as usize].textures[Role::Structure as usize]);
        let data = mask.data.as_ref().unwrap();
        let first = &data[..128 * 128 * 4];
        let glowing = first.chunks_exact(4).filter(|p| p[0] > 128).count();
        let share = glowing as f32 / (128.0 * 128.0);
        assert!((0.25..0.6).contains(&share), "{share} of the tracery glows");
        // A vent: cut to its cracks and its middle, so the floor's stones
        // meet it; the crust it keeps is dark, and its cores burn yellow,
        // a few of its pixels.
        let paving = KITS[Theme::EmberDeep as usize].textures[Role::Ground as usize];
        let vent = vent_image(stage_kits::VENT, mean_tint(paving));
        let data = vent.data.as_ref().unwrap();
        let hot = Vec3::from(VENT_HOT);
        let pixels = &data[..128 * 128 * 4];
        let shown: Vec<Vec3> = pixels
            .chunks_exact(4)
            .filter(|p| p[3] == 255)
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
            .map(|c| c.map(srgb_to_linear) * hot)
            .collect();
        let share = shown.len() as f32 / (128.0 * 128.0);
        assert!((0.3..0.7).contains(&share), "{share} of a vent shows");
        assert!(pixels.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255));
        let luma = |c: &Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let dark = shown.iter().filter(|c| luma(c) < 0.1).count();
        assert!(dark * 5 > shown.len() * 2, "the crust is dark");
        let core: Vec<&Vec3> = shown.iter().filter(|c| luma(c) > 1.5).collect();
        assert!(
            !core.is_empty() && core.len() * 10 < shown.len(),
            "{}",
            core.len()
        );
        let yellow = core.iter().map(|c| c.y / c.x).sum::<f32>() / core.len() as f32;
        assert!(yellow > 0.4, "the cores burn {yellow} green to red");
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
                // No moss: the mossy floor's slot holds the damp patches.
                assert!(geo.walls[1].is_empty(), "{theme:?}: no moss");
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

    /// A corridor along row 2 (cells 1 to 9) with the stairs at its middle,
    /// going down under an arch in its north wall: the stairs' cell's south
    /// wall, across from the arch, is a whole stretch of wall.
    fn stairs_corridor() -> Floor {
        let mut map = Map::filled(11, 5, Tile::Wall);
        for x in 1..10 {
            map.set(GridPos::new(x, 2), Tile::Floor);
        }
        let stairs = GridPos::new(5, 2);
        map.set(stairs, Tile::StairsDown);
        Floor {
            map,
            start: GridPos::new(1, 2),
            start_facing: Facing::East,
            stairs,
            stairs_dir: Facing::North,
            enemy_spawns: Vec::new(),
            place: Place::Dungeon,
            stage: None,
        }
    }

    #[test]
    fn a_stage_still_on_its_loop_keeps_its_panels_by_the_stairs() {
        // Across from the stairs' arch, a stage still on its loop carves a
        // panel wherever its dressing rolls one and no fixture hangs, as it
        // always has; a stage that integrates sets none on the stairs'
        // cell. The level and the bays agree either way.
        let floor = stairs_corridor();
        let wall = (floor.stairs, Facing::South);
        for theme in Theme::ALL {
            let d = Dressing::for_theme(theme);
            let mut carved = 0;
            for seed in 0..60 {
                let rig = rig::plan(&floor, seed, theme);
                let bays = depth::plan(&floor, seed, theme, &rig);
                let geo = LevelGeometry::dress(
                    &floor.map,
                    floor.stairs_dir,
                    seed,
                    &d,
                    Some(&rig),
                    Some(&bays),
                );
                let carving = &geo.walls[3];
                let drawn = carving
                    .positions
                    .chunks(4)
                    .zip(carving.normals.chunks(4))
                    .any(|(ps, ns)| {
                        let center = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                        wall_of(center, Vec3::from(ns[0])) == wall
                    });
                let hung = rig
                    .iter()
                    .any(|f| f.cell == wall.0 && f.mount == Mount::Wall(wall.1));
                let rolled = dress_face(&floor.map, wall.0, wall.1, seed, &d).panel && !hung;
                let want = rolled && !depth::integrates(theme);
                assert_eq!(drawn, want, "{theme:?} seed {seed}: a panel by the stairs");
                let planned = depth::carved_faces(&floor, seed, theme, &rig).contains(&wall);
                assert_eq!(
                    planned, want,
                    "{theme:?} seed {seed}: planned by the stairs"
                );
                carved += usize::from(drawn);
            }
            assert_eq!(
                carved > 0,
                !depth::integrates(theme),
                "{theme:?}: {carved} panels by the stairs in 60 floors"
            );
        }
    }

    #[test]
    fn stage_kits_decode() {
        for kit in &KITS {
            for png in kit.textures.iter().chain([&kit.arch]) {
                let image = textures::embedded(png);
                assert_eq!((image.width(), image.height()), (128, 128), "{}", kit.id);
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

    // The integration rule (`piece_rule.rs`): every piece takes the light,
    // hue and value of what it sits on. The stages that do not integrate
    // (`depth::LOOPS_OPEN`, `depth::HELD_BACK`) are left to their loops.

    /// How tall a band of its texture a trim shows (`tools/make_stage_kits.py`).
    const TRIM_SPAN: f32 = 0.17;

    fn integrated() -> impl Iterator<Item = Theme> {
        Theme::ALL.into_iter().filter(|&t| depth::integrates(t))
    }

    /// The lights a stage's pieces are seen under: its torch and fill, its
    /// rig's key and fill lights.
    fn lights(theme: Theme) -> Vec<Color> {
        let (look, motif) = (Look::stage(theme), rig::motif(theme));
        let mut out = vec![look.torch, look.ambient_color, motif.key.color];
        out.extend(motif.fill.map(|f| f.color));
        out
    }

    #[test]
    fn kit_pieces_are_no_lighter_than_what_they_sit_on() {
        use crate::piece_rule::*;
        for theme in integrated() {
            let (kit, style) = (&KITS[theme as usize], &STYLES[theme as usize]);
            let (g, tex) = (&style.gain, |r: Role| kit.textures[r as usize]);
            let wall = Piece::of(tex(Role::Wall), g.wall);
            let ground = Piece::of(tex(Role::Ground), g.ground);
            let check = |role: &str, piece: &Piece, host: &Piece, band: (f32, f32), gain: f32| {
                let r = piece.lightness() / host.lightness();
                assert!(
                    (band.0..=band.1).contains(&r),
                    "{theme:?} {role}: {r:.2} times its host's lightness; at most {:.2} for {}",
                    gain * (band.1 / r).powi(3),
                    band.1
                );
            };
            let grain = |role: &str, piece: &Piece| {
                let c = piece.contrast() / wall.contrast();
                assert!(
                    CONTRASTY.contains(&theme) || (CONTRAST_BAND.0..=CONTRAST_BAND.1).contains(&c),
                    "{theme:?} {role}: {c:.2} times its wall's contrast"
                );
            };
            let detail = Piece::of(tex(Role::Detail), g.detail);
            check("detail", &detail, &wall, PANEL_BAND, g.detail);
            grain("detail", &detail);
            let structure = Piece::of(tex(Role::Structure), g.structure);
            check(
                "structure",
                &structure,
                &wall,
                (0.0, STRUCTURE_MOST),
                g.structure,
            );
            grain("structure", &structure);
            let band = if kit.trim_from_wall {
                tex(Role::Wall)
            } else {
                tex(Role::Structure)
            };
            let trim = Piece::rows(band, kit.trim_band - TRIM_SPAN, kit.trim_band, g.trim);
            check("trim", &trim, &wall, TRIM_BAND, g.trim);
            grain("trim", &trim);
            // A panel set into the floor, at the gain the skin gives it.
            if Dressing::for_theme(theme).inset > 0.0 {
                let [ground_l, detail_l] =
                    [Role::Ground, Role::Detail].map(|r| textures::mean_lightness(tex(r)));
                let gain = g.detail.min(inset_gain(g.ground, ground_l, detail_l));
                check(
                    "inset",
                    &Piece::of(tex(Role::Detail), gain),
                    &ground,
                    INSET_BAND,
                    gain,
                );
            }
        }
    }

    #[test]
    fn kit_pieces_share_their_walls_hue_under_its_lights() {
        use crate::piece_rule::*;
        for theme in integrated() {
            let (kit, style) = (&KITS[theme as usize], &STYLES[theme as usize]);
            let g = &style.gain;
            let of = |r: Role, gain: f32| {
                let piece = Piece::of(kit.textures[r as usize], gain);
                (piece.mean(), style.saturation[r as usize])
            };
            let wall = of(Role::Wall, g.wall);
            let trim_role = if kit.trim_from_wall {
                Role::Wall
            } else {
                Role::Structure
            };
            let trim = Piece::rows(
                kit.textures[trim_role as usize],
                kit.trim_band - TRIM_SPAN,
                kit.trim_band,
                g.trim,
            );
            let pieces = [
                ("detail", of(Role::Detail, g.detail), wall),
                ("structure", of(Role::Structure, g.structure), wall),
                (
                    "trim",
                    (trim.mean(), style.saturation[trim_role as usize]),
                    wall,
                ),
                (
                    "inset",
                    of(Role::Detail, g.detail),
                    of(Role::Ground, g.ground),
                ),
            ];
            for (role, piece, host) in pieces {
                let gap = widest_gap(piece, host, &lights(theme));
                assert!(
                    gap <= HUE_MOST,
                    "{theme:?} {role}: {gap:.0} degrees off its host"
                );
            }
        }
        // A kit whose panels and members are recoloured from its rock wears
        // the rock's saturation on them, so they move with it.
        let catacombs = &STYLES[Theme::Catacombs as usize].saturation;
        assert_eq!(
            catacombs[Role::Detail as usize],
            catacombs[Role::Wall as usize]
        );
        assert_eq!(
            catacombs[Role::Structure as usize],
            catacombs[Role::Wall as usize]
        );
    }

    #[test]
    fn the_arch_ring_is_cut_in_its_members_value() {
        use crate::piece_rule::*;
        // The ring's body (12 texels round the doorway, inside the shadow
        // line where it meets the wall), and the wall clear of both.
        let near_doorway = |u: f32, v: f32, grow: f32| {
            let x = (u - 0.5).abs();
            x < DOORWAY_HALF + grow
                && (v > DOORWAY_SPRING || x.hypot(v - DOORWAY_SPRING) < DOORWAY_HALF + grow)
        };
        let (body, clear) = (10.0 / 128.0, 14.0 / 128.0);
        let luminance = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        for theme in integrated() {
            let (kit, style) = (&KITS[theme as usize], &STYLES[theme as usize]);
            let g = &style.gain;
            let image = textures::embedded(kit.arch);
            let w = image.width() as usize;
            let data = image.data.as_ref().unwrap();
            let (mut ring, mut wall) = (Vec::new(), Vec::new());
            for (i, p) in data.chunks_exact(4).enumerate() {
                let (u, v) = (
                    ((i % w) as f32 + 0.5) / w as f32,
                    ((i / w) as f32 + 0.5) / w as f32,
                );
                let c = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
                    .map(|c| srgb_to_linear(c / 255.0));
                if in_doorway(u, v) {
                    continue;
                }
                if near_doorway(u, v, body) {
                    ring.push(c);
                } else if !near_doorway(u, v, clear) {
                    wall.push(c);
                }
            }
            let mean = |s: &[Vec3]| s.iter().copied().sum::<Vec3>() / s.len() as f32;
            // The structure's members against the wall, at their gains.
            let members = Piece::of(kit.textures[Role::Structure as usize], g.structure).mean();
            let stone = Piece::of(kit.textures[Role::Wall as usize], g.wall).mean();
            let target = (luminance(members) / luminance(stone)).min(1.05);
            let r = luminance(mean(&ring)) / luminance(mean(&wall));
            assert!(
                r >= target * 0.85 && r <= (target * 1.15).min(1.07),
                "{theme:?}: the ring is {r:.2} times its wall, its members {target:.2}"
            );
            let sat = style.saturation[Role::Wall as usize];
            let gap = widest_gap((mean(&ring), sat), (mean(&wall), sat), &lights(theme));
            assert!(
                gap <= HUE_MOST,
                "{theme:?}: the ring is {gap:.0} degrees off its wall"
            );
        }
    }

    #[test]
    fn foliage_takes_its_hosts_value_and_hue() {
        use crate::piece_rule::*;
        for theme in integrated() {
            let (kit, style, d) = (
                &KITS[theme as usize],
                &STYLES[theme as usize],
                Dressing::for_theme(theme),
            );
            let sat = style.saturation[Role::Wall as usize];
            let leaves = |png: &[u8]| {
                let tint = style.foliage.to_linear().to_f32_array_no_alpha();
                let colors = textures::opaque_colors(png).into_iter();
                Piece::from_colors(colors.map(|c| c * Vec3::from_array(tint)).collect())
            };
            // A stage that keeps its ferns as they were (`depth::bakes_trims`:
            // the fallen keep's) leaves them out.
            let fern = if depth::bakes_trims(theme) {
                d.fern
            } else {
                0.0
            };
            for (what, share, png, host) in [
                ("vines", d.vines, stage_kits::VINES, Role::Wall),
                ("fern", fern, stage_kits::FERN, Role::Ground),
            ] {
                if share <= 0.0 {
                    continue;
                }
                let gain = if host == Role::Wall {
                    style.gain.wall
                } else {
                    style.gain.ground
                };
                let (piece, host) = (leaves(png), Piece::of(kit.textures[host as usize], gain));
                let r = piece.lightness() / host.lightness();
                assert!(r <= FOLIAGE_MOST, "{theme:?} {what}: {r:.2} times its host");
                let gap = widest_gap((piece.mean(), sat), (host.mean(), sat), &lights(theme));
                assert!(
                    gap <= HUE_MOST,
                    "{theme:?} {what}: {gap:.0} degrees off its host"
                );
            }
        }
    }

    /// The wall face a quad lies on or just before (its middle `mid`, in a
    /// walkable cell of `map`, within `out` of one of the cell's walls), and
    /// where that face's left end is and which way its right runs, as seen
    /// from the cell.
    fn face_of(map: &Map, mid: Vec3, out: f32) -> Option<(GridPos, Facing, Vec3, Vec3)> {
        let cell = GridPos::new(mid.x.floor() as i32, mid.z.floor() as i32);
        if !map.is_walkable(cell) {
            return None;
        }
        Facing::ALL.into_iter().find_map(|dir| {
            let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
            let left = cell_center(cell) + f * 0.5 - r * 0.5;
            let off = (left - mid).dot(f);
            (!map.is_walkable(cell + dir) && (-1e-4..out).contains(&off))
                .then_some((cell, dir, left, r))
        })
    }

    #[test]
    fn trims_take_the_light_of_the_wall_beside_them() {
        for theme in integrated().filter(|&t| depth::bakes_trims(t)) {
            let (mut checked, mut faces) = (0, 0);
            for seed in 0..3 {
                let floor = room_floor();
                let (rig, geo) = rigged(theme, seed);
                let bays = depth::plan(&floor, seed, theme, &rig);
                let shade = Shade::new(&floor.map, &bays, seed, &rig).unwrap();
                // Where along each face its trims are cut.
                let mut cut_at: Vec<(GridPos, Facing, f32)> = Vec::new();
                let quads = geo
                    .trims
                    .positions
                    .chunks(4)
                    .zip(geo.trims.colors.chunks(4));
                for (quad, colors) in quads {
                    let mid = quad.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                    let Some((cell, dir, left, r)) = face_of(&floor.map, mid, 0.06) else {
                        continue;
                    };
                    let bake = shade.wall_bake(cell, dir);
                    let trim = if mid.y < 0.5 { &SKIRTING } else { &CORNICE };
                    let piece = (mid - left).dot(r).clamp(0.0, 1.0);
                    // Which segment of its profile the quad is: its first two
                    // corners lie on that segment's first point (out from
                    // the wall, up), its last two on its last.
                    let wall = left + r * 0.5;
                    let point = |q: [f32; 3]| {
                        let q = Vec3::from(q);
                        Vec2::new((wall - q).dot(grid_dir(dir)), q.y)
                    };
                    let (a, b) = (point(quad[0]), point(quad[2]));
                    let segment = trim
                        .profile
                        .windows(2)
                        .position(|s| s[0].distance(a) < 1e-4 && s[1].distance(b) < 1e-4)
                        .unwrap_or_else(|| panic!("{theme:?}: a trim at {mid} on no segment"));
                    for (i, (p, c)) in quad.iter().zip(colors).enumerate() {
                        let q = Vec3::from(*p);
                        let u = (q - left).dot(r);
                        cut_at.push((cell, dir, u));
                        let light = bake.light(u.clamp(0.0, 1.0), trim.beside)
                            * bake.stepped(piece, trim.beside);
                        let k = c[1] / light.y;
                        assert!(
                            (0.35..=1.05).contains(&k),
                            "{theme:?}: a trim at {q} is {k:.2} of its wall's light beside it"
                        );
                        // Its faces (each segment that takes nine tenths of
                        // that light or more) are the stone round them: no
                        // darker than about the light beside them.
                        if trim.light[segment][usize::from(i >= 2)] >= 0.9 {
                            assert!(
                                k >= 0.85,
                                "{theme:?}: a trim's face at {q} is {k:.2} of its wall's light beside it"
                            );
                            faces += 1;
                        }
                        checked += 1;
                    }
                }
                // Cut where its wall is, so a corner's shade stays in the
                // corner and the light falls along both alike.
                for &(cell, dir, _) in &cut_at {
                    let (cuts, _) = shade.wall_bake(cell, dir).cuts();
                    for c in cuts.into_iter().filter(|c| (0.06..=0.94).contains(c)) {
                        assert!(
                            cut_at
                                .iter()
                                .any(|&(p, d, u)| p == cell && d == dir && (u - c).abs() < 1e-3),
                            "{theme:?}: the trim on {cell:?} {dir:?} is not cut at {c}"
                        );
                    }
                }
            }
            assert!(checked > 100, "{theme:?}: {checked} trim vertices");
            assert!(
                faces * 2 > checked,
                "{theme:?}: {faces} of {checked} on faces"
            );
        }
    }

    /// A trim is the stone round it, dark only along its joints: every
    /// segment but one that faces down (the cornice's soffit, in its own
    /// shade) takes nine tenths of the light beside it or more, except
    /// where it meets the floor, the ceiling or the wall.
    #[test]
    fn trims_are_dark_only_along_their_joints() {
        for trim in [&SKIRTING, &CORNICE] {
            assert_eq!(trim.light.len(), trim.profile.len() - 1);
            for (seg, light) in trim.profile.windows(2).zip(trim.light) {
                let (a, b) = (seg[0], seg[1]);
                // Out of the wall is +x; a segment faces down when its
                // outward normal (the profile turned toward the room) does.
                let facing_down = (-(b - a).perp()).y < -0.5 * (b - a).length();
                for (pt, share) in [(a, light[0]), (b, light[1])] {
                    let joint = pt.y <= 0.0 || pt.y >= WALL_HEIGHT || pt.x <= 0.0;
                    assert!((0.35..=1.05).contains(&share));
                    if !joint && !facing_down {
                        assert!(share >= 0.9, "{pt}: {share}");
                    }
                }
            }
        }
        // The wall whose light each takes is beside it, clear of the trim.
        let heights = |t: &TrimLight| t.profile.iter().map(|p| p.y).collect::<Vec<f32>>();
        let top = heights(&SKIRTING).into_iter().fold(f32::MIN, f32::max);
        let bottom = heights(&CORNICE).into_iter().fold(f32::MAX, f32::min);
        assert!(SKIRTING.beside > top && CORNICE.beside < bottom);
    }

    #[test]
    fn insets_take_the_floors_bake_and_a_hem() {
        for theme in integrated().filter(|&t| Dressing::for_theme(t).inset > 0.0) {
            let mut insets = 0;
            for seed in 0..8 {
                let floor = room_floor();
                let (rig, geo) = rigged(theme, seed);
                let bays = depth::plan(&floor, seed, theme, &rig);
                let shade = Shade::new(&floor.map, &bays, seed, &rig).unwrap();
                let cells = depth::inset_cells(&floor, seed, theme, &rig);
                insets += cells.len();
                let quads = geo
                    .insets
                    .positions
                    .chunks(4)
                    .zip(geo.insets.colors.chunks(4));
                for (quad, colors) in quads {
                    for (p, c) in quad.iter().zip(colors) {
                        let q = Vec3::from(*p).with_y(0.0);
                        let mid = quad.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                        let cell = GridPos::new(mid.x.floor() as i32, mid.z.floor() as i32);
                        let k = c[1] / shade.floor_light(cell, q).y;
                        assert!(
                            (0.55..=1.0).contains(&k),
                            "{theme:?}: an inset at {q} is {k:.2}"
                        );
                        // Its outline is in the hem's shade.
                        let off = (q - cell_center(cell)).abs();
                        if (off.x.max(off.z) - INSET * 0.5).abs() < 1e-4 {
                            assert!(
                                k <= 0.6 + 1e-4,
                                "{theme:?}: an inset's edge at {q} is {k:.2}"
                            );
                        }
                    }
                }
                // Each is cut, not one quad laid on the floor.
                assert!(geo.insets.positions.len() / 4 >= cells.len() * 9);
            }
            assert!(insets > 0, "{theme:?}: no insets");
        }
    }

    /// A stage's first floor in run `run`, as the game dresses it: the
    /// floor, its rig, bays and geometry, and its seed.
    fn stage_floor(
        theme: Theme,
        run: u64,
    ) -> Option<(Floor, Vec<Fixture>, Bays, LevelGeometry, u64)> {
        let params = zrpg_core::dungeon::GenParams::default();
        let depth = (2..60).find(|&d| {
            Floor::for_depth(run, d, &params)
                .stage
                .is_some_and(|s| s.theme == theme)
        })?;
        let floor = Floor::for_depth(run, depth, &params);
        let seed = rig::floor_seed(run, depth);
        let rig = rig::plan(&floor, seed, theme);
        let bays = depth::plan(&floor, seed, theme, &rig);
        let geo = LevelGeometry::dress(
            &floor.map,
            floor.stairs_dir,
            seed,
            &Dressing::for_theme(theme),
            Some(&rig),
            Some(&bays),
        );
        Some((floor, rig, bays, geo, seed))
    }

    #[test]
    fn the_arch_takes_its_walls_bake() {
        for theme in integrated() {
            let mut arches = 0;
            for run in 0..6 {
                let Some((floor, rig, bays, geo, seed)) = stage_floor(theme, run) else {
                    continue;
                };
                if Mouth::beyond(&floor.map, floor.stairs, floor.stairs_dir) != Mouth::Doorway {
                    assert!(geo.arch.is_empty());
                    continue;
                }
                let shade = Shade::new(&floor.map, &bays, seed, &rig).unwrap();
                let mut own = QuadBuilder::default();
                shade.wall(&mut own, floor.stairs, floor.stairs_dir);
                assert_eq!(geo.arch.positions, own.positions, "{theme:?}");
                assert_eq!(geo.arch.colors, own.colors, "{theme:?}");
                arches += 1;
            }
            assert!(arches > 0, "{theme:?}: no arch");
        }
    }

    #[test]
    fn foliage_takes_its_hosts_bake() {
        for theme in integrated() {
            let d = Dressing::for_theme(theme);
            let mut vines = 0;
            for seed in 0..6 {
                let floor = room_floor();
                let (rig, geo) = rigged(theme, seed);
                let bays = depth::plan(&floor, seed, theme, &rig);
                let shade = Shade::new(&floor.map, &bays, seed, &rig).unwrap();
                let quads = geo
                    .vines
                    .positions
                    .chunks(4)
                    .zip(geo.vines.colors.chunks(4));
                for (quad, colors) in quads {
                    let mid = quad.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                    let (cell, dir, left, r) =
                        face_of(&floor.map, mid, 0.01).expect("vines on their wall");
                    let bake = shade.wall_bake(cell, dir);
                    for (p, c) in quad.iter().zip(colors) {
                        let q = Vec3::from(*p);
                        let k = c[1] / bake.light((q - left).dot(r), q.y).y;
                        assert!(
                            (0.8..=1.0).contains(&k),
                            "{theme:?}: vines at {q} are {k:.2}"
                        );
                        vines += 1;
                    }
                }
                // A fern's foot takes the floor's light, its top its wall's.
                let mut ferns = LevelGeometry::default();
                let at = GridPos::new(1, 5);
                ferns.add_fern(&floor.map, at, seed, Some(&shade));
                assert!(!ferns.ferns.is_empty());
                for (p, c) in ferns.ferns.positions.iter().zip(&ferns.ferns.colors) {
                    let q = Vec3::from(*p);
                    if q.y < 0.01 {
                        let k = c[1] / shade.floor_light(at, q).y;
                        assert!(
                            (0.9..=1.0).contains(&k),
                            "{theme:?}: a fern's foot is {k:.2}"
                        );
                    }
                }
            }
            assert_eq!(vines > 0, d.vines > 0.0, "{theme:?}: vines");
        }
    }

    #[test]
    fn panels_are_set_into_their_walls() {
        for theme in integrated() {
            let form = depth::panel_form(theme);
            let mut panels = 0;
            for seed in 0..40 {
                let floor = room_floor();
                let (rig, geo) = rigged(theme, seed);
                let bays = depth::plan(&floor, seed, theme, &rig);
                if bays.panels.is_empty() {
                    continue;
                }
                let shade = Shade::new(&floor.map, &bays, seed, &rig).unwrap();
                panels += bays.panels.len();
                // How many pieces of each planned panel's field are drawn.
                let mut fields = vec![0; bays.panels.len()];
                let b = &geo.walls[3];
                let quads = b
                    .positions
                    .chunks(4)
                    .zip(b.colors.chunks(4))
                    .zip(b.uvs.chunks(4));
                for ((quad, colors), uvs) in quads {
                    let corner = |i: usize| Vec3::from(quad[i]);
                    let mid = (0..4).map(corner).sum::<Vec3>() / 4.0;
                    let n = (corner(1) - corner(0))
                        .cross(corner(2) - corner(0))
                        .normalize();
                    let (cell, dir) = wall_of(mid, n);
                    let i = bays
                        .panels
                        .iter()
                        .position(|x| (x.cell, x.dir) == (cell, dir))
                        .expect("a carving where a panel is");
                    let panel = &bays.panels[i];
                    let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
                    let face = cell_center(cell) + f * 0.5;
                    let bake = shade.wall_bake(cell, dir);
                    // Each corner: across from the face's middle, up, behind
                    // the face, and its share of its wall's light there.
                    let corners: Vec<(f32, f32, f32, f32)> = quad
                        .iter()
                        .zip(colors)
                        .map(|(p, c)| {
                            let q = Vec3::from(*p);
                            let along = (q - face).dot(r);
                            let k = c[1] / bake.light(along + 0.5, q.y).y;
                            (along, q.y, (q - face).dot(f), k)
                        })
                        .collect();
                    match form {
                        PanelForm::Recessed => {
                            let (w, hem) = (panel.half, depth::PANEL_HEM);
                            for (&(along, y, behind, _), uv) in corners.iter().zip(uvs) {
                                // Its back lies behind the wall, inside the
                                // panel's outline...
                                assert!(behind >= depth::PANEL_DEPTH - 1e-4, "{theme:?}: {mid}");
                                assert!(along.abs() <= w + 1e-4, "{theme:?}: {mid}");
                                assert!(y >= panel.sill - 1e-4 && y <= panel.head + 1e-4);
                                // ...and shows its face's own part of its
                                // picture, at the wall's texel size.
                                let own = [along + 0.5, 1.0 - y];
                                assert!(
                                    (uv[0] - own[0]).abs() < 1e-4 && (uv[1] - own[1]).abs() < 1e-4,
                                    "{theme:?}: a panel's back at {mid} shows {uv:?}"
                                );
                            }
                            // Every piece of it is its hem, in shade where it
                            // meets the stone round it, or its field, in its
                            // wall's light.
                            let outline = corners.iter().any(|&(along, y, ..)| {
                                (along.abs() - w).abs() < 1e-4
                                    || (y - panel.sill).abs() < 1e-4
                                    || (y - panel.head).abs() < 1e-4
                            });
                            let field = corners.iter().all(|&(along, y, ..)| {
                                along.abs() <= w - hem + 1e-4
                                    && y >= panel.sill + hem - 1e-4
                                    && y <= panel.head - hem + 1e-4
                            });
                            assert!(
                                outline != field,
                                "{theme:?}: a panel's back at {mid} is neither its hem nor its field"
                            );
                            let (what, lo, hi) = if field {
                                ("field", 0.75, 0.86)
                            } else {
                                ("hem", 0.0, 0.6)
                            };
                            for &(.., k) in &corners {
                                assert!(
                                    (lo..=hi).contains(&k),
                                    "{theme:?}: a panel's {what} at {mid} is {k:.2} of its wall's light"
                                );
                            }
                            fields[i] += usize::from(field);
                        }
                        PanelForm::Flush => {
                            // The whole face, in the wall's plane...
                            for &(_, _, behind, _) in &corners {
                                assert!(behind.abs() < 1e-4, "{theme:?}: {mid}");
                            }
                            // ...and, clear of its shaded ends, foot and head
                            // (and of the grime, which climbs to its own
                            // height at every cut), in its wall's light.
                            let field = corners.iter().all(|&(along, y, ..)| {
                                along.abs() <= 0.36 + 1e-4 && (0.45..=0.94 + 1e-4).contains(&y)
                            });
                            if field {
                                for &(.., k) in &corners {
                                    assert!(
                                        (0.75..=1.25).contains(&k),
                                        "{theme:?}: a flush panel at {mid} is {k:.2} of its wall's light"
                                    );
                                }
                                fields[i] += 1;
                            }
                        }
                        PanelForm::Off => unreachable!("{theme:?} integrates"),
                    }
                }
                // Every panel planned is drawn, its field and all.
                for (panel, &n) in bays.panels.iter().zip(&fields) {
                    assert!(
                        n > 0,
                        "{theme:?} seed {seed}: {panel:?} is planned but not drawn"
                    );
                }
                // A flush panel's ends are shaded as joints: at each end, it
                // is darker than across its middle at the same height.
                if form == PanelForm::Flush {
                    let b = &geo.walls[3];
                    for panel in &bays.panels {
                        let (f, r) = (grid_dir(panel.dir), grid_dir(panel.dir.right()));
                        let face = cell_center(panel.cell) + f * 0.5;
                        let at = |q: Vec3| ((q - face).dot(r), q.y, (q - face).dot(f));
                        // This face's own vertices, as (across, up, light).
                        let own: Vec<(f32, f32, f32)> = b
                            .positions
                            .chunks(4)
                            .zip(b.colors.chunks(4))
                            .filter(|(quad, _)| {
                                let mid = quad.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                                let (along, _, out) = at(mid);
                                along.abs() < 0.5 && out.abs() < 1e-4
                            })
                            .flat_map(|(quad, colors)| {
                                quad.iter().zip(colors).map(|(p, c)| {
                                    let (along, y, _) = at(Vec3::from(*p));
                                    (along, y, c[1])
                                })
                            })
                            .collect();
                        let light = |along: f32, y: f32| {
                            own.iter()
                                .find(|v| (v.0 - along).abs() < 1e-4 && (v.1 - y).abs() < 1e-4)
                                .map(|v| v.2)
                        };
                        // Above the grime, which climbs to its own height
                        // at every cut.
                        let mut ends = 0;
                        for &(along, y, end) in &own {
                            if (along.abs() - 0.5).abs() > 1e-4 || !(0.45..0.9).contains(&y) {
                                continue;
                            }
                            let middle =
                                light(0.0, y).expect("a flush panel cut across its middle");
                            assert!(
                                end <= middle * 0.65,
                                "{theme:?}: {panel:?}'s end {end} at ({along}, {y}), middle {middle}"
                            );
                            ends += 1;
                        }
                        assert!(
                            ends >= 4,
                            "{theme:?}: {panel:?}'s shaded ends are not drawn"
                        );
                    }
                }
                // Its reveal is the wall's own stone: four faces into it.
                if form == PanelForm::Recessed {
                    for panel in &bays.panels {
                        let (f, r) = (grid_dir(panel.dir), grid_dir(panel.dir.right()));
                        let face = cell_center(panel.cell) + f * 0.5;
                        let inside = |p: &[f32; 3]| {
                            let q = Vec3::from(*p);
                            let behind = (q - face).dot(f);
                            (-1e-4..=panel.depth + 1e-4).contains(&behind)
                                && (q - face).dot(r).abs() <= panel.half + 1e-4
                                && (panel.sill - 1e-4..=panel.head + 1e-4).contains(&q.y)
                        };
                        let reveal = geo.walls[0]
                            .positions
                            .chunks(4)
                            .filter(|quad| quad.iter().all(inside))
                            .count();
                        assert_eq!(reveal, 4, "{theme:?}: {panel:?}'s reveal");
                    }
                }
            }
            assert!(panels > 0, "{theme:?}: no panels in 40 rooms");
        }
    }

    #[test]
    fn glows_and_windows_are_graded_where_a_stage_integrates() {
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<GradedMaterial>::default();
        let foliage = [stage_kits::VINES, stage_kits::FERN]
            .map(|png| images.add(textures::cutout_image(png)));
        let vent = images.add(vent_image(stage_kits::VENT, Vec3::ONE));
        let sconce = EnvImages::decode_cutout(env::SCONCE, &mut images);
        for theme in Theme::ALL {
            let i = theme as usize;
            let skin = kit_skin(
                theme,
                &KITS[i],
                &STYLES[i],
                &foliage,
                &vent,
                &sconce,
                &mut images,
                &mut materials,
            );
            assert_eq!(skin.glow.is_some(), depth::integrates(theme), "{theme:?}");
            assert_eq!(skin.window.is_some(), depth::integrates(theme), "{theme:?}");
            if let Some(glow) = &skin.glow {
                let m = &materials.get(glow).unwrap().base;
                assert!(m.unlit && m.alpha_mode == AlphaMode::Add && m.fog_enabled);
            }
            if let Some(window) = &skin.window {
                let m = &materials.get(window).unwrap().base;
                assert!(m.unlit && m.fog_enabled);
            }
        }
        // The keep's windows lie back in their walls, in a reveal of its
        // stone; the haunted halls' are laid on theirs, as their loop has
        // them.
        for (theme, set_in) in [(Theme::FallenKeep, true), (Theme::Haunted, false)] {
            let mut windows = 0;
            for seed in 0..12 {
                let (rig, geo) = rigged(theme, seed);
                for f in rig.iter().filter(|f| f.kind == Kind::ColdWindow) {
                    let Mount::Wall(dir) = f.mount else {
                        continue;
                    };
                    windows += 1;
                    let face = cell_center(f.cell) + grid_dir(dir) * 0.5;
                    let glass = geo
                        .windows
                        .positions
                        .iter()
                        .map(|p| (Vec3::from(*p) - face).dot(grid_dir(dir)))
                        .filter(|d| d.abs() < 0.2)
                        .fold(f32::MIN, f32::max);
                    let deep = if set_in {
                        depth::WINDOW_DEPTH
                    } else {
                        -DECAL_OFFSET
                    };
                    assert!((glass - deep).abs() < 1e-4, "{theme:?}: glass at {glass}");
                }
            }
            assert!(windows > 0, "{theme:?}: no windows");
        }
    }
}
