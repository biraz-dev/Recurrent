//! The light rig: which lights a stage floor holds, where they hang and
//! what colour they burn.
//!
//! Each stage lights its floors with its own motif ([`motif`]): a *key*
//! fixture in each room (candles, a brazier, a hanging lantern, a lava vent,
//! moonlight through a grate), *focal* fixtures in the key's temperature on
//! the walls that end long straight sightlines, so a look down a corridor
//! ends on a lit point, one rare *accent* in the other temperature (a ghost
//! light, a shrine crystal, candles, a window) tucked away on a shrine or a
//! dead end, and the stage's *fill* on some of the walls the dressing has
//! always picked for torches. The way on is lit too (its arch burns the
//! colour of where it leads: see [`Kind::Arch`]), and so is every
//! long straight corridor, before the rooms are: the focal light on the
//! wall it ends in, the fill in its middle.
//!
//! [`plan`] is pure: the same floor, seed and stage always give the same
//! rig, so a floor comes back lit the way it was left. Its rolls use salts
//! from 60 up, clear of the dressing's. It looks where the game turns you on
//! arrival (`Floor::start_facing`): that line ends on a light, the room you
//! arrive in puts its key ahead of you, the fill runs down the line, and
//! nothing hangs right beside you, where its light would make the nearest
//! walls the brightest thing in view.
//!
//! No light casts shadows (WebGL2 has no room for shadow maps), so nothing
//! would stop one shining through rock into the next room: rooms are only
//! sure to be one rock cell apart. Instead each light's reach is cut short of
//! every walkable cell its own cell cannot see ([`leak_range`]), and a spot
//! left with too little reach is passed over for the next.
//!
//! `level.rs` builds the fixtures' geometry; `lighting.rs` spawns their
//! flames, halos and lights.

use std::cmp::Ordering;

use bevy::prelude::*;
use zrpg_core::rng::mix64;
use zrpg_core::{Facing, Floor, GridPos, Map, Theme};

use crate::atmosphere::Look;
use crate::level::{
    self, DECAL_OFFSET, Dressing, SCONCE_BOTTOM, SCONCE_RIM, SCONCE_SIZE, cell_center, grid_dir,
};

/// A floor's rig holds at most this many lights (the hand torch aside).
pub const MAX_LIGHTS: usize = 10;
/// Fixtures stand at least this far apart, counted in cells (manhattan).
pub const SPACING: i32 = 3;
/// ...but a candle ring, which hangs over the middle of its room, and a
/// light on a wall need only be in different cells: the ring lights the
/// floor under it, the other its own wall, and a long view that ends on
/// that wall still ends on a flame.
pub const RING_SPACING: i32 = 1;

/// How far apart fixtures of kinds `a` and `b` stand at least, in cells
/// (manhattan).
pub fn spacing(a: Kind, b: Kind) -> i32 {
    let ring = |k: Kind| k == Kind::CandleRing;
    let on_wall = |k: Kind| matches!(k.mounting(), Mounting::Wall | Mounting::Corner);
    if (ring(a) && on_wall(b)) || (ring(b) && on_wall(a)) {
        RING_SPACING
    } else {
        SPACING
    }
}
/// A light that leak control leaves with less reach than this is not worth
/// hanging: the next spot is tried instead.
pub const MIN_RANGE: f32 = 1.2;
/// The arch's light: no further than this, and kept down to this however
/// little leak control leaves it.
pub const ARCH_RANGE: f32 = 2.5;
pub const ARCH_MIN_RANGE: f32 = 0.6;
/// It burns this much of the slot it takes: it stands right in its opening,
/// by the stone it lights.
const ARCH_LUMENS: f32 = 0.45;
/// ...but in the catacombs this much: their way on burns the green of
/// their shrine crystal, kept low (`arch::way_light`), and at the full
/// share it washed the rubble round the arch a dull olive, the one view of
/// the place that left its warm family. A lower glow leaves that rock to
/// the warm light of the place and the arch's green to its opening.
const ARCH_LUMENS_CATACOMBS: f32 = 0.22;
const _: () = assert!(ARCH_LUMENS_CATACOMBS < ARCH_LUMENS);

/// The share of its slot the way on's arch burns in `theme`.
fn arch_share(theme: Theme) -> f32 {
    if theme == Theme::Catacombs {
        ARCH_LUMENS_CATACOMBS
    } else {
        ARCH_LUMENS
    }
}
/// A focal face ends a straight run of at least this many walkable cells...
const FOCAL_RUN: i32 = 3;
/// ...and a floor has at most this many focal fixtures (a stage whose way
/// down takes one of them may have more: `Motif::max_focal`)...
const MAX_FOCAL: usize = 3;
/// A straight corridor of at least this many cells is lit for its own
/// sake, before the rooms are: no walk between rooms is all one dark. The
/// stage's fill lights its middle, if nothing lights the corridor yet or
/// it is `LONG_CORRIDOR` cells or more; and in one of `LIT_ENDS` cells or
/// more, the stage's focal light hangs on the wall that ends the view down
/// it (the lit end you walk toward: the rock it stops at, or the far wall
/// of the room it opens into). A corridor takes two lights at most, or
/// three (both its ends and its middle) if it is `LONG_CORRIDOR` cells or
/// more, and the corridors of one floor `CORRIDOR_LIGHTS` between them,
/// the longest first.
const LIT_CORRIDOR: i32 = 3;
const LIT_ENDS: i32 = 4;
const LONG_CORRIDOR: i32 = 5;
const CORRIDOR_LIGHTS: usize = 4;
/// ...and at most this many accents: the second light colour stays rare.
const MAX_ACCENT: usize = 1;
/// A whole stretch of wall counts as this many cells of sightline when
/// choosing where a wall fixture goes: fixtures sit better mid-wall than
/// tucked into a corner.
const MID_WALL_BONUS: i32 = 2;
/// No fixture within this many cells (manhattan) of the start but the one
/// that ends your first view: you arrive between pools, not beside a lamp
/// lighting the walls next to you.
const START_CLEARANCE: i32 = 2;
/// Salts for the rig's rolls (the dressing's stop below 60).
const SALT_FACE: u64 = 60;
const SALT_CELL: u64 = 70;
const SALT_CORNER: u64 = 80;

/// The motif table's lumens are as planned against the light model, at the
/// source. Lights hanging clear of the walls (lanterns, moonlight, lava
/// vents) burn this much brighter: the stages' haze takes 30 to 60% of a
/// pool seen three to five cells away (measured on the lookbook), and the
/// pools are what the eye should find. Lights on a wall or in a corner burn
/// as the table has them: a third of a cell from stone, any more would
/// burn the stone beside them white.
pub const HAZE_GAIN: f32 = 1.5;

/// The light of a torch in a sconce, as the original dungeon burns it.
const CLASSIC_TORCH_LUMENS: f32 = 6_000.0;
const CLASSIC_TORCH_RANGE: f32 = 4.5;

/// The lights of the floor shown, as `level.rs` built them: a stage's rig,
/// the original dungeon's torches, none in the ruins and the dreams. For
/// whatever shows in their light (the dust in a moonbeam, `motes.rs`).
#[derive(Resource, Default)]
pub struct FloorRig(pub Vec<Fixture>);

/// The dressing's seed for floor `depth` of the run `run_seed`: it picks the
/// walls, the panels and the torch candidates, and the rig's rolls.
pub fn floor_seed(run_seed: u64, depth: u32) -> u64 {
    mix64(run_seed ^ mix64(depth as u64))
}

/// Where the parts of each fixture sit, in world units (a cell is 1.0; the
/// floor is at 0 and the ceiling at 1). `level.rs` builds them from these.
pub mod at {
    /// A sconce's flame burns this far out from its wall: further than half
    /// its card is wide, so a look along the wall never slices it.
    pub const FLAME_OUT: f32 = 0.085;
    /// A flame's card is this tall, and its picture burns down to this far
    /// below the card's middle (the foot of its lowest painted row, 23 of
    /// 24): where it rests on what holds it, a sconce's cup or a brazier's
    /// coals.
    pub const FLAME_HEIGHT: f32 = 0.2;
    pub const FLAME_BASE: f32 = FLAME_HEIGHT * (23.0 / 24.0 - 0.5);
    /// A wall torch's light stands this far in front of its flame, so its
    /// own wall is lit at a slant: the stonework shows, and the hot spot
    /// spreads instead of burning white behind the flame.
    pub const TORCH_STANDOFF: f32 = 0.25;
    /// The haunted halls' wall candelabrum (`Kind::Candelabrum`): a card
    /// this wide and tall (40 texels each way, as the walls are drawn), its
    /// foot (the backplate's) this high on the wall, leaning out from there
    /// to stand this far from the stone at its top, so its candles hold
    /// their flames clear of the wall. Its three wicks stand this far along
    /// the wall from its middle and this high over its foot (left, middle,
    /// right: the middle tallest, the right burnt low); its picture is
    /// drawn to match (tools/make_haunted_stage.py, `candelabrum`). Its
    /// light stands only this far in front of its flames, so the stone
    /// round it is lit hot and falls away in rings.
    pub const CANDELABRUM_SIZE: [f32; 2] = [0.3125, 0.3125];
    pub const CANDELABRUM_BOTTOM: f32 = 0.36;
    pub const CANDELABRUM_LEAN: f32 = 0.09;
    pub const CANDELABRUM_WICKS: [[f32; 2]; 3] =
        [[-0.0938, 0.2422], [0.0, 0.2891], [0.0938, 0.2266]];
    pub const CANDELABRUM_STANDOFF: f32 = 0.08;
    /// A brazier stands this far from its cell's centre along both axes, in
    /// the corner: outside the 0.6-wide lane you walk down. Its fire box is
    /// this wide and tall; its light burns above it, toward the room, far
    /// enough from both walls that one cell of rock keeps it in and the
    /// stone beside it is not burnt white.
    pub const BRAZIER_INSET: f32 = 0.38;
    pub const BRAZIER_WIDTH: f32 = 0.16;
    pub const BRAZIER_HEIGHT: f32 = 0.28;
    pub const BRAZIER_LIGHT: f32 = 0.5;
    pub const BRAZIER_LIGHT_INSET: f32 = 0.12;
    /// A lava vent: a square of glowing rock set into the floor, its light
    /// just above it.
    pub const VENT_SIZE: f32 = 0.5;
    pub const VENT_LIGHT: f32 = 0.05;
    /// A ceiling lantern: a cage this wide, hanging up in a coffer of the
    /// ceiling (`depth.rs` cuts it: this wide, about the cell's middle, its
    /// roof this high). Only the cage's foot is below the ceiling: a plate
    /// flat under it, no lower than the ribs come over the lane, so that
    /// whatever stands in the lantern's cell, however tall, stands clear of
    /// it (`enemies.rs` has the test). That plate is all `level.rs` builds
    /// of the lantern now, between `LANTERN_BOTTOM` and `LANTERN_TOP` (the
    /// two plates of its cage, closed on each other; nothing of the level's
    /// fixtures may stand above the ceiling). The rest stands on it in the
    /// coffer, the coffer's own work: four posts up to a lid at
    /// `LANTERN_LID`, a hook from the roof, and the flame between at
    /// `LANTERN_FLAME`. Its light shines down from where it always has,
    /// lower than the cage, so the pool on the floor is the same.
    pub const LANTERN_WIDTH: f32 = 0.14;
    pub const LANTERN_BOTTOM: f32 = 0.97;
    pub const LANTERN_TOP: f32 = 0.9995;
    pub const LANTERN_FLAME: f32 = 1.05;
    pub const LANTERN_LID: f32 = 1.13;
    pub const LANTERN_COFFER: f32 = 0.76;
    pub const LANTERN_ROOF: f32 = 1.2;
    pub const LANTERN_LIGHT: f32 = 0.9;
    /// A moon grate: a square of tracery in the ceiling; its light shines
    /// down from just below it.
    pub const GRATE_SIZE: f32 = 0.5;
    pub const GRATE_LIGHT: f32 = 0.98;
    /// The way on's arch: its light, this high, this far in from the
    /// wall's face (inside its own cell, and before the members' fronts,
    /// which stand at most 0.1 and a capital's or keystone's lip proud).
    pub const ARCH_LIGHT: f32 = 0.45;
    pub const ARCH_LIGHT_OUT: f32 = 0.13;
    /// A window: a slit this wide and tall, centred at this height. Its
    /// light stands this far into the room and shines down into it, this
    /// far below the level (radians), as the sky through a window does: on
    /// the floor before it, not on its own wall or the ceiling.
    pub const WINDOW_WIDTH: f32 = 0.3;
    pub const WINDOW_HEIGHT: f32 = 0.6;
    pub const WINDOW_MIDDLE: f32 = 0.55;
    pub const WINDOW_LIGHT_OUT: f32 = 0.25;
    pub const WINDOW_DIP: f32 = 0.7;
    /// The haunted halls' windows are lancets (`level::Dressing`): wider
    /// and taller than a slit, from just over the skirting to just under
    /// the crown, the bright focal point a hall's view ends on.
    /// Their light, halo and glow stand where a window's do.
    pub const LANCET_WIDTH: f32 = 0.46;
    pub const LANCET_HEIGHT: f32 = 0.76;
    pub const LANCET_MIDDLE: f32 = 0.47;
    /// A ghost light hovers this far out from its wall, at this height,
    /// close to the stone (never in the lane you walk down); its light
    /// stands this far out.
    pub const WISP_OUT: f32 = 0.1;
    pub const WISP_HEIGHT: f32 = 0.55;
    pub const WISP_LIGHT_OUT: f32 = 0.2;
    /// A crystal stands on a shelf this wide and deep whose top is at this
    /// height; the crystal is this tall. Its light stands this far out from
    /// the wall, so its colour stays near it.
    pub const SHELF_WIDTH: f32 = 0.2;
    pub const SHELF_DEPTH: f32 = 0.09;
    pub const SHELF_TOP: f32 = 0.42;
    pub const CRYSTAL_HEIGHT: f32 = 0.2;
    pub const CRYSTAL_LIGHT_OUT: f32 = 0.2;
    /// A candle ledge: a stone shelf this wide and deep on a corbel, its
    /// top at this height, and on it wax candles of uneven heights, each
    /// (how far along the wall from the ledge's middle, how tall, how big
    /// its flame against a torch's): the tallest near the middle, one burnt
    /// almost down. They stand near the ledge's front edge, this far out
    /// from the wall (as far as a sconce holds its flame, so a pilaster
    /// along the wall never hides them), and are this thick.
    pub const LEDGE_WIDTH: f32 = 0.42;
    pub const LEDGE_DEPTH: f32 = 0.15;
    pub const LEDGE_TOP: f32 = 0.36;
    pub const LEDGE_THICK: f32 = 0.04;
    pub const LEDGE_CANDLES: [(f32, f32, f32); 5] = [
        (-0.17, 0.09, 0.42),
        (-0.088, 0.17, 0.48),
        (0.0, 0.235, 0.56),
        (0.082, 0.06, 0.38),
        (0.16, 0.13, 0.45),
    ];
    pub const LEDGE_CANDLES_OUT: f32 = 0.092;
    pub const CANDLE_WIDTH: f32 = 0.036;
    /// A candle ring: an iron hoop this wide hanging level over the middle
    /// of a room, the underside of its band at this height (no lower than
    /// the crypt's round ribs cross the lane at their crown, where its
    /// creatures stand tallest, so whatever stands under it stands clear
    /// of it: `enemies.rs` has the test) and the band this tall and thick,
    /// with a spoke to each of its eight corners and a drip pan this thick
    /// on each. Like a lantern it hangs in a coffer of the ceiling
    /// (`depth.rs` cuts it: this wide, about the cell's middle, its roof
    /// this high): its iron is just under the ceiling, the level's to
    /// build (nothing of the level's fixtures stands above the ceiling);
    /// the wax candle on each corner (how tall, how big its flame against
    /// a torch's), this thick, stands up into the coffer, and the chain it
    /// hangs by is the coffer's own. The candles are burnt low, so that
    /// their flames burn in the coffer's mouth, seen from across a room
    /// (tall, they stood up behind its lip, and only the nearest ring
    /// showed its flames): from four cells off, at least three show over
    /// the lip (`depth.rs` has the test). Its light burns this high in the
    /// ring's middle: well below the candles, so the pool on the flags
    /// under it is as bright as the vault over it; the coffer's stone and
    /// the ring's iron show by the flames in it as well.
    pub const RING_WIDTH: f32 = 0.42;
    pub const RING_BOTTOM: f32 = 0.973;
    pub const RING_BAND: f32 = 0.02;
    pub const RING_THICK: f32 = 0.018;
    pub const RING_PAN: f32 = 0.006;
    pub const RING_COFFER: f32 = 0.76;
    pub const RING_ROOF: f32 = 1.32;
    pub const RING_CANDLES: [(f32, f32); 8] = [
        (0.016, 0.56),
        (0.008, 0.5),
        (0.02, 0.6),
        (0.004, 0.48),
        (0.012, 0.54),
        (0.024, 0.62),
        (0.006, 0.5),
        (0.01, 0.54),
    ];
    pub const RING_CANDLE_WIDTH: f32 = 0.034;
    pub const RING_LIGHT: f32 = 0.62;

    /// Where the `i`th corner of a candle ring is, from its middle (x, z):
    /// the corners of an octagon, the first a sixteenth of a turn round
    /// from east, so that no candle hides behind another looking along
    /// either axis.
    pub fn ring_corner(i: usize) -> (f32, f32) {
        let turn = (i as f32 + 0.5) * std::f32::consts::FRAC_PI_4;
        let r = RING_WIDTH * 0.5 - RING_THICK * 0.5;
        (r * turn.cos(), r * turn.sin())
    }
}

/// What a fixture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A torch in a sconce on the wall.
    WallTorch,
    /// The sconce, holding two small candle flames.
    Candles,
    /// Wax candles of uneven heights on a stone ledge on the wall.
    CandleLedge,
    /// A wrought-iron candelabrum on the wall, three candles on its arms
    /// (the haunted halls').
    Candelabrum,
    /// A fire box standing in the corner of a room.
    Brazier,
    /// Cracked rock glowing with lava, set into the floor.
    LavaVent,
    /// A lantern hanging from the ceiling on a chain, shining down.
    CeilingLantern,
    /// An iron hoop of wax candles hanging level from the ceiling.
    CandleRing,
    /// Moonlight falling through tracery set into the ceiling.
    MoonGrate,
    /// A slit of cold night sky in the wall.
    ColdWindow,
    /// A spectral flame hovering before a wall.
    GhostLight,
    /// A glowing crystal on a small shelf.
    Crystal,
    /// The way on's arch: a light standing in its opening, in the colour
    /// of where it leads (`arch::light_the_way` sets it), with no fixture
    /// of its own (the glimpse at the end of the passage is its source).
    Arch,
}

/// How a kind of fixture is fixed in its cell: what a [`Mount`] is, without
/// the way it faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mounting {
    Wall,
    Corner,
    Floor,
    Ceiling,
}

impl Kind {
    #[cfg(test)]
    pub const ALL: [Kind; 13] = [
        Kind::WallTorch,
        Kind::Candles,
        Kind::CandleLedge,
        Kind::Candelabrum,
        Kind::Brazier,
        Kind::LavaVent,
        Kind::CeilingLantern,
        Kind::CandleRing,
        Kind::MoonGrate,
        Kind::ColdWindow,
        Kind::GhostLight,
        Kind::Crystal,
        Kind::Arch,
    ];

    fn mounting(self) -> Mounting {
        match self {
            Kind::WallTorch
            | Kind::Candles
            | Kind::CandleLedge
            | Kind::Candelabrum
            | Kind::ColdWindow
            | Kind::GhostLight
            | Kind::Crystal
            | Kind::Arch => Mounting::Wall,
            Kind::Brazier => Mounting::Corner,
            Kind::LavaVent => Mounting::Floor,
            Kind::CeilingLantern | Kind::CandleRing | Kind::MoonGrate => Mounting::Ceiling,
        }
    }

    /// Whether it can be fixed this way.
    pub fn fits(self, mount: Mount) -> bool {
        self.mounting() == mount.mounting()
    }

    /// Whether it stands up from the floor, and so must keep out of the
    /// lane you walk down. (A lava vent is flat: you walk over it.)
    pub fn stands_on_floor(self) -> bool {
        self == Kind::Brazier
    }

    /// How its light moves.
    pub fn motion(self) -> Motion {
        match self {
            Kind::WallTorch
            | Kind::Candles
            | Kind::CandleLedge
            | Kind::Candelabrum
            | Kind::Brazier
            | Kind::CeilingLantern
            | Kind::CandleRing => Motion::Flicker,
            Kind::LavaVent | Kind::GhostLight | Kind::Crystal => Motion::Breath,
            Kind::MoonGrate | Kind::ColdWindow | Kind::Arch => Motion::Steady,
        }
    }

    /// How much brighter than the motif table it burns: lights clear of the
    /// walls make up for the haze (`HAZE_GAIN`); lights on a wall or in a
    /// corner do not.
    fn gain(self) -> f32 {
        match self.mounting() {
            Mounting::Wall | Mounting::Corner => 1.0,
            Mounting::Floor | Mounting::Ceiling => HAZE_GAIN,
        }
    }
}

/// How a light's brightness moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Fire: quick and restless.
    Flicker,
    /// A slow swell and fade (lava, ghosts, crystals).
    Breath,
    /// Moon and sky: steady.
    Steady,
}

/// What a fixture does for the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A room's own light: one per room at most.
    Key,
    /// A light where a long straight sightline ends, or by the way on.
    Focal,
    /// The stage's second light colour: one a floor, off the first view.
    Accent,
    /// The stage's even base, on walls the dressing picks for torches.
    Fill,
}

/// Where in its cell a fixture is fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mount {
    /// On the cell's wall that lies this way.
    Wall(Facing),
    /// In the corner between the cell's wall that lies this way and the one
    /// to its right.
    Corner(Facing),
    /// In the floor, at the cell's centre.
    Floor,
    /// In or hanging from the ceiling, at the cell's centre.
    Ceiling,
}

impl Mount {
    fn mounting(self) -> Mounting {
        match self {
            Mount::Wall(_) => Mounting::Wall,
            Mount::Corner(_) => Mounting::Corner,
            Mount::Floor => Mounting::Floor,
            Mount::Ceiling => Mounting::Ceiling,
        }
    }

    /// The way its wall lies (a corner's first wall), if it has one.
    fn facing(self) -> Option<Facing> {
        match self {
            Mount::Wall(dir) | Mount::Corner(dir) => Some(dir),
            Mount::Floor | Mount::Ceiling => None,
        }
    }
}

/// A spot light's cone: full strength inside `inner`, fading out to `outer`
/// (half-angles, in radians). It points the way [`Fixture::light_dir`] says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub outer: f32,
    pub inner: f32,
}

/// A fixture's light. Colours are as written (sRGB); intensities follow the
/// light model in `atmosphere.rs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub color: Color,
    pub lumens: f32,
    /// How far it reaches, already cut short of what it cannot see.
    pub range: f32,
    /// A spot light's cone; `None` is a point light.
    pub cone: Option<Cone>,
    /// Burns in the place's torch colour, which `lighting.rs` keeps in step
    /// with the place: only plain wall torches (and the torch in your hand).
    pub recolour: bool,
}

/// One planned fixture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fixture {
    pub kind: Kind,
    pub role: Role,
    pub cell: GridPos,
    pub mount: Mount,
    pub light: Light,
}

impl Fixture {
    /// The torch the original dungeon (a floor with no stage) burns on the
    /// wall of `cell` that lies toward `dir`.
    pub fn classic_torch(cell: GridPos, dir: Facing) -> Fixture {
        Fixture {
            kind: Kind::WallTorch,
            role: Role::Fill,
            cell,
            mount: Mount::Wall(dir),
            light: Light {
                color: crate::lighting::TORCH_COLOR,
                lumens: CLASSIC_TORCH_LUMENS,
                range: CLASSIC_TORCH_RANGE,
                cone: None,
                recolour: true,
            },
        }
    }

    /// The light in the original dungeon's way on, in its arch's opening,
    /// burning `color` (where it leads), its reach cut as any light's is.
    pub fn classic_arch(map: &Map, cell: GridPos, dir: Facing, color: Color) -> Option<Fixture> {
        let mut f = Fixture {
            kind: Kind::Arch,
            role: Role::Focal,
            cell,
            mount: Mount::Wall(dir),
            light: Light {
                color,
                lumens: CLASSIC_TORCH_LUMENS,
                range: ARCH_RANGE,
                cone: None,
                recolour: false,
            },
        };
        f.light.range = leak_range(map, cell, f.light_at(), ARCH_RANGE);
        (f.light.range >= ARCH_MIN_RANGE).then_some(f)
    }

    /// Which way the wall it is fixed to lies (for a corner, its first
    /// wall). Only wall and corner fixtures have one.
    fn wall(&self) -> Facing {
        debug_assert!(self.kind.fits(self.mount), "{self:?} is mis-mounted");
        self.mount
            .facing()
            .unwrap_or_else(|| panic!("{:?} needs a wall, not {:?}", self.kind, self.mount))
    }

    /// The fixture's heart, in world units: where its flame burns, its
    /// crystal stands or its glow is brightest.
    pub fn anchor(&self) -> Vec3 {
        let c = cell_center(self.cell);
        let f = || grid_dir(self.wall());
        let up = |y: f32| Vec3::Y * y;
        match self.kind {
            // A sconce: its flame stands on the cup's rim, out from the
            // wall (the torch leans out to it).
            Kind::WallTorch | Kind::Candles => {
                sconce_foot(c, f()) + up(SCONCE_SIZE.y * SCONCE_RIM + at::FLAME_BASE)
                    - f() * (at::FLAME_OUT - DECAL_OFFSET * 2.0)
            }
            // The tallest candle's flame (the cluster's heart).
            Kind::CandleLedge => {
                let (_, tall, size) = at::LEDGE_CANDLES[2];
                c + f() * (0.5 - at::LEDGE_CANDLES_OUT)
                    + up(at::LEDGE_TOP + tall + at::FLAME_BASE * size)
            }
            // A candelabrum: its middle candle's flame, as if full size.
            Kind::Candelabrum => wicks(self.cell, self.wall())[1] + up(at::FLAME_BASE),
            Kind::ColdWindow => c + f() * (0.5 - DECAL_OFFSET) + up(at::WINDOW_MIDDLE),
            Kind::GhostLight => c + f() * (0.5 - at::WISP_OUT) + up(at::WISP_HEIGHT),
            Kind::Crystal => {
                c + f() * (0.5 - at::SHELF_DEPTH * 0.5)
                    + up(at::SHELF_TOP + at::CRYSTAL_HEIGHT * 0.5)
            }
            Kind::Brazier => corner_spot(c, self.wall()) + up(at::BRAZIER_HEIGHT + 0.07),
            Kind::LavaVent => c + up(DECAL_OFFSET),
            Kind::CeilingLantern => c + up(at::LANTERN_FLAME),
            // The middle of the ring, as high as its flames burn.
            Kind::CandleRing => c + up(at::RING_BOTTOM + at::RING_BAND + at::RING_PAN + 0.06),
            Kind::MoonGrate => c + up(level::WALL_HEIGHT - DECAL_OFFSET),
            // In the opening, at the height of its glimpse's light.
            Kind::Arch => c + f() * (0.5 - DECAL_OFFSET) + up(at::ARCH_LIGHT),
        }
    }

    /// Where its light is, in world units.
    pub fn light_at(&self) -> Vec3 {
        let c = cell_center(self.cell);
        // So far out from its wall.
        let out = |d: f32| {
            let f = grid_dir(self.wall());
            c + f * (0.5 - d) + Vec3::Y * self.anchor().y
        };
        match self.kind {
            Kind::WallTorch | Kind::Candles => out(at::FLAME_OUT + at::TORCH_STANDOFF),
            Kind::CandleLedge => out(at::LEDGE_CANDLES_OUT + at::TORCH_STANDOFF),
            Kind::Candelabrum => out(at::FLAME_OUT + at::CANDELABRUM_STANDOFF),
            Kind::ColdWindow => out(at::WINDOW_LIGHT_OUT),
            Kind::GhostLight => out(at::WISP_LIGHT_OUT),
            Kind::Crystal => out(at::CRYSTAL_LIGHT_OUT),
            Kind::Brazier => {
                let dir = self.wall();
                c + (grid_dir(dir) + grid_dir(dir.right())) * at::BRAZIER_LIGHT_INSET
                    + Vec3::Y * at::BRAZIER_LIGHT
            }
            Kind::LavaVent => c + Vec3::Y * at::VENT_LIGHT,
            Kind::CeilingLantern => c + Vec3::Y * at::LANTERN_LIGHT,
            Kind::CandleRing => c + Vec3::Y * at::RING_LIGHT,
            Kind::MoonGrate => c + Vec3::Y * at::GRATE_LIGHT,
            // Just inside its own cell (every light keeps to its cell), in
            // front of the arch's members' fronts, so one light falls on
            // wall and frame alike, and into the passage behind.
            Kind::Arch => out(at::ARCH_LIGHT_OUT),
        }
    }

    /// Which way a spot light shines: straight down from the ceiling, or
    /// from a window down into the room.
    pub fn light_dir(&self) -> Vec3 {
        match self.kind {
            Kind::ColdWindow => {
                let into = -grid_dir(self.wall());
                (into * at::WINDOW_DIP.cos() - Vec3::Y * at::WINDOW_DIP.sin()).normalize()
            }
            Kind::WallTorch
            | Kind::Candles
            | Kind::CandleLedge
            | Kind::Candelabrum
            | Kind::Brazier
            | Kind::LavaVent
            | Kind::CeilingLantern
            | Kind::CandleRing
            | Kind::MoonGrate
            | Kind::GhostLight
            | Kind::Crystal
            | Kind::Arch => Vec3::NEG_Y,
        }
    }
}

/// Where a sconce's foot is on the wall that lies along `f` from the cell
/// centre `c` (a hair in front of the wall, so it never flickers).
pub fn sconce_foot(c: Vec3, f: Vec3) -> Vec3 {
    c + f * (0.5 - DECAL_OFFSET * 2.0) + Vec3::Y * SCONCE_BOTTOM
}

/// Where the wicks of a candelabrum on the wall of `cell` toward `dir`
/// stand (left, middle, right, as you face the wall): the feet of their
/// flames, `at::FLAME_OUT` from the stone.
pub fn wicks(cell: GridPos, dir: Facing) -> [Vec3; 3] {
    let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
    let wall = cell_center(cell) + f * (0.5 - DECAL_OFFSET * 2.0);
    at::CANDELABRUM_WICKS.map(|[along, up]| {
        let out = at::CANDELABRUM_LEAN * up / at::CANDELABRUM_SIZE[1];
        wall - f * out + r * along + Vec3::Y * (at::CANDELABRUM_BOTTOM + up)
    })
}

/// The floor point in the corner between the walls along `dir` and its
/// right, for a cell centred at `c`.
pub fn corner_spot(c: Vec3, dir: Facing) -> Vec3 {
    c + (grid_dir(dir) + grid_dir(dir.right())) * at::BRAZIER_INSET
}

/// What one slot of a stage's motif is: the kind of fixture and its light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub kind: Kind,
    pub color: Color,
    pub lumens: f32,
    pub range: f32,
    pub cone: Option<Cone>,
}

/// A stage's lights: its key, its focal light (in the key's temperature)
/// and how many of those a floor may hold, its one accent, and its fill
/// (if any, how many at most, and whether it keeps to the corridors).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motif {
    pub key: Spec,
    pub focal: Spec,
    pub max_focal: usize,
    pub accent: Spec,
    pub fill: Option<Spec>,
    pub max_fill: usize,
    /// The fill hangs only in corridors (one that hangs from the ceiling
    /// or is set into the floor always does).
    pub fill_corridors_only: bool,
}

/// The tombs' braziers: an open fire, orange but not red, so the stone it
/// lights goes to cream rather than to rust.
pub const BRAZIER: Color = Color::srgb(1.0, 0.7, 0.4);
/// Candle flame, as the haunted halls' candelabra burn it.
pub const CANDLE: Color = Color::srgb(1.0, 0.72, 0.42);
/// The crypt's wax candles burn paler: on its lavender limestone an orange
/// light is mud, a pale one is cream.
pub const WAX_CANDLE: Color = Color::srgb(1.0, 0.79, 0.52);
/// The cold of a night sky, through the fallen keep's windows...
pub const WINDOW_SKY: Color = Color::srgb(0.6, 0.75, 1.0);
/// ...and the moon over the haunted halls.
pub const MOON: Color = Color::srgb(0.72, 0.84, 1.0);
/// The accents: a teal ghost light in the crypt, a green shrine crystal in
/// the catacombs, a cold crystal among the tombs' gold, ice among the
/// ember deep's fires. The cold ones are deeply saturated: against warm
/// stone a paler light only greys it.
const GHOST: Color = Color::srgb(0.31, 0.82, 0.69);
const SHRINE: Color = Color::srgb(0.55, 1.0, 0.5);
const COLD_CRYSTAL: Color = Color::srgb(0.3, 0.55, 1.0);
const ICE: Color = Color::srgb(0.15, 0.8, 1.0);
/// An accent reaches no further than this, so its colour stays a small
/// pool near its source.
const ACCENT_RANGE: f32 = MIN_RANGE;
/// A lantern's cone: a wide pool on the floor below it.
const LANTERN_CONE: Cone = Cone {
    outer: 0.95,
    inner: 0.45,
};
/// Moonlight falls in a shaft, its pool on the floor about two cells
/// across: whole in its middle and falling away to its rim in rings (the
/// haunted halls lay their light in steps), a pool with dark round it...
const MOON_CONE: Cone = Cone {
    outer: 0.62,
    inner: 0.24,
};
/// ...and through the haunted halls' lancets in a wide wedge, which
/// reaches the jambs of a corridor's end as well as its floor.
const LANCET_CONE: Cone = Cone {
    outer: 0.8,
    inner: 0.4,
};
/// ...and through a window, in a wedge down into the room.
const WINDOW_CONE: Cone = Cone {
    outer: 0.6,
    inner: 0.3,
};

/// Each stage's lights. A key in warm firelight (cold moonlight in the
/// haunted halls), focal lights of the same temperature where the long
/// lines end, and one rare accent of the other: a teal ghost light in the
/// crypt, a green shrine crystal in the catacombs, a cold crystal among the
/// tombs' gold, an ice-cyan crystal in the ember deep, warm candles in the
/// haunted halls, a cold window in the fallen keep. Accents burn at half
/// the plan's lumens and reach `ACCENT_RANGE`. The fill is wall torches in
/// the place's torch colour, or the stage's own light again (candle
/// clusters in the crypt, lanterns down the fallen keep's corridors, lava
/// vents in the ember deep's), or in the haunted halls a few candles, their
/// only warmth besides the accent. Where the way on takes one of the
/// focal lights (its fill is no flame on a wall), a floor may hold more of
/// them, so the long lines still end on a light; so may the haunted halls,
/// whose lancets end the halls. Lumens are at the source (see `HAZE_GAIN`).
pub fn motif(theme: Theme) -> Motif {
    let spec = |kind, color, lumens, range, cone| Spec {
        kind,
        color,
        lumens,
        range,
        cone,
    };
    let torch = |lumens, range| Spec {
        kind: Kind::WallTorch,
        color: Look::stage(theme).torch,
        lumens,
        range,
        cone: None,
    };
    let accent = |kind, color, lumens, cone| spec(kind, color, lumens, ACCENT_RANGE, cone);
    use Kind::*;
    match theme {
        Theme::Crypt => Motif {
            // A ring of wax candles hanging over the middle of a room: a
            // pool of warm light on the flags under it in the cold dark,
            // the vault lit over it, the walls round it in half light,
            // and gone within four cells.
            key: spec(CandleRing, WAX_CANDLE, 9000.0, 3.6, None),
            // Where the long lines end, a cluster as bright as a room's:
            // the crypt has no torches, all its light is candles (the
            // stubs left burning in its burial shelves too, `depth.rs`).
            focal: spec(CandleLedge, WAX_CANDLE, 14000.0, 3.4, None),
            // Two more than the other stages: a ring's room keeps the
            // ledge that ends a long view into it.
            max_focal: MAX_FOCAL + 2,
            accent: accent(GhostLight, GHOST, 1000.0, None),
            fill: Some(spec(CandleLedge, WAX_CANDLE, 9500.0, 3.0, None)),
            max_fill: MAX_LIGHTS,
            fill_corridors_only: false,
        },
        Theme::Catacombs => Motif {
            // Lanterns hung from the rock: a warm pool on the flags under
            // each, the rubble round it lit stone by stone, dark between.
            key: spec(
                CeilingLantern,
                Color::srgb(1.0, 0.75, 0.42),
                18000.0,
                2.6,
                Some(LANTERN_CONE),
            ),
            // Torches where the long lines end, bright enough that the
            // wall a tunnel ends on is the lit thing you walk toward.
            focal: torch(16000.0, 3.8),
            // One more than most: more of its long tunnels end on a lit
            // wall, not a dark hole.
            max_focal: MAX_FOCAL + 1,
            accent: accent(Crystal, SHRINE, 1500.0, None),
            // Torches down the tunnels, each a pool on its wall and the
            // flags below it, with dark rock between.
            fill: Some(torch(8000.0, 3.4)),
            max_fill: MAX_LIGHTS,
            fill_corridors_only: false,
        },
        Theme::Tombs => Motif {
            // Braziers: an open fire, orange but not red, so the stone it
            // lights goes to cream rather than to rust.
            key: spec(Brazier, BRAZIER, 15000.0, 4.0, None),
            // Gold torches: the tombs' torch colour, bright where the long
            // lines end.
            focal: torch(10000.0, 3.6),
            // One more than most: more of the tombs' long views end on a
            // lit wall, not a dark hole (two more would take a brazier).
            max_focal: MAX_FOCAL + 1,
            accent: accent(Crystal, COLD_CRYSTAL, 1500.0, None),
            // Torches down the passages, bright enough to carry a wall: the
            // tombs' corridors are long and their stone is dark.
            fill: Some(torch(7500.0, 3.6)),
            max_fill: MAX_LIGHTS,
            fill_corridors_only: false,
        },
        Theme::EmberDeep => {
            let vent = spec(LavaVent, Color::srgb(1.0, 0.35, 0.08), 6000.0, 2.2, None);
            Motif {
                key: vent,
                // Torches where the long lines end: the vents light the
                // floor and the walls' feet, never the wall a corridor
                // ends on. The way on takes one, so there are more.
                focal: torch(7000.0, 3.0),
                max_focal: MAX_FOCAL + 2,
                accent: accent(Crystal, ICE, 1500.0, None),
                // Smaller vents down the corridors: red light from below, a
                // band of it every few cells.
                fill: Some(Spec {
                    lumens: 4200.0,
                    range: 2.0,
                    ..vent
                }),
                max_fill: 4,
                fill_corridors_only: true,
            }
        }
        Theme::Haunted => Motif {
            // A bright pool under each grate, near white where it lands.
            key: spec(MoonGrate, MOON, 14000.0, 2.8, Some(MOON_CONE)),
            // Tall lancets full of moon end the halls, and light the floor
            // and the jambs before them: the lit end you walk toward.
            focal: spec(ColdWindow, MOON, 10000.0, 3.0, Some(LANCET_CONE)),
            max_focal: MAX_FOCAL + 1,
            accent: accent(Candelabrum, CANDLE, 1800.0, None),
            // Here and there a candelabrum left burning on the wall, down
            // the long halls and in the rooms: its stone lit hot round it
            // and falling away in rings, a warm pool on the flags below,
            // between stretches of cold dark, the halls' warmth (with the
            // candles that burn without a light of their own,
            // `depth::Bays::votives`).
            fill: Some(spec(Candelabrum, CANDLE, 4200.0, 3.0, None)),
            max_fill: 4,
            fill_corridors_only: false,
        },
        Theme::FallenKeep => {
            let lantern = spec(CeilingLantern, CANDLE, 8000.0, 2.0, Some(LANTERN_CONE));
            Motif {
                key: lantern,
                focal: torch(6500.0, 3.0),
                max_focal: MAX_FOCAL + 1,
                // The keep's one cold light: moonlight through a window.
                accent: accent(ColdWindow, WINDOW_SKY, 2000.0, Some(WINDOW_CONE)),
                // Lanterns down the corridors, at least SPACING apart: bands
                // of light and dark.
                fill: Some(lantern),
                max_fill: MAX_LIGHTS,
                fill_corridors_only: true,
            }
        }
    }
}

/// The rooms of a floor: every cell covered by a fully walkable 2x2 block,
/// grouped into connected regions of at least four cells. Corridors are a
/// cell wide, so they drop out. Rooms come in the order their first cell
/// reads (row by row), each listing its cells the same way.
pub fn rooms(map: &Map) -> Vec<Vec<GridPos>> {
    let (w, h) = (map.width(), map.height());
    let mut covered = vec![false; (w * h) as usize];
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let block =
                [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| GridPos::new(x + dx, y + dy));
            if block.iter().all(|&p| map.is_walkable(p)) {
                for p in block {
                    covered[map.index(p)] = true;
                }
            }
        }
    }
    let mut seen = vec![false; covered.len()];
    let mut rooms = Vec::new();
    for p in map.positions() {
        if !covered[map.index(p)] || seen[map.index(p)] {
            continue;
        }
        seen[map.index(p)] = true;
        let mut room = vec![p];
        let mut next = 0;
        while next < room.len() {
            let q = room[next];
            next += 1;
            for dir in Facing::ALL {
                let n = q + dir;
                if map.in_bounds(n) && covered[map.index(n)] && !seen[map.index(n)] {
                    seen[map.index(n)] = true;
                    room.push(n);
                }
            }
        }
        if room.len() >= 4 {
            room.sort_by_key(|p| (p.y, p.x));
            rooms.push(room);
        }
    }
    rooms
}

/// How far a light at `at`, in `cell`, may reach without lighting anything
/// it cannot see: `range`, cut short of the nearest point of every walkable
/// cell within it that is out of `cell`'s sight. Lights here cast no
/// shadows, so this is all that keeps them from shining through rock.
pub fn leak_range(map: &Map, cell: GridPos, at: Vec3, range: f32) -> f32 {
    let r = range.ceil() as i32 + 1;
    let mut reach = range;
    for dy in -r..=r {
        for dx in -r..=r {
            let c = GridPos::new(cell.x + dx, cell.y + dy);
            if map.is_walkable(c) {
                let d = distance_to_cell(at, c);
                if d < reach && !map.in_sight(cell, c) {
                    reach = d;
                }
            }
        }
    }
    reach
}

/// How far `at` is from the nearest point of cell `c`, across the ground
/// (a cell spans floor to ceiling, so height never adds to it).
pub fn distance_to_cell(at: Vec3, c: GridPos) -> f32 {
    let gap = |v: f32, lo: f32| (lo - v).max(v - (lo + 1.0)).max(0.0);
    Vec2::new(gap(at.x, c.x as f32), gap(at.z, c.y as f32)).length()
}

/// The straight line from `from` toward `dir`: the last walkable cell on it
/// and how many steps away that is (0 when the next cell is rock).
fn line(map: &Map, from: GridPos, dir: Facing) -> (GridPos, i32) {
    let (mut p, mut n) = (from, 0);
    while map.is_walkable(p + dir) && n < map.width().max(map.height()) {
        p = p + dir;
        n += 1;
    }
    (p, n)
}

/// A wall face a fixture could hang on: the wall of `cell` toward `dir`.
#[derive(Clone, Copy, Debug)]
struct WallFace {
    cell: GridPos,
    dir: Facing,
    /// How many walkable cells line up in front of it, its own included:
    /// the sightline it ends.
    run: i32,
    /// A whole stretch of wall: the wall carries on past both sides.
    mid_wall: bool,
    /// The dressing's torch roll (the lower, the luckier)...
    torch_roll: f32,
    /// ...when this face is one of its torch candidates.
    torch: Option<f32>,
    /// The rig's own roll, to break ties.
    tie: f32,
}

impl WallFace {
    /// How much of a sight this face is: the sightline it ends, plus a
    /// little for a whole stretch of wall.
    fn prominence(&self) -> i32 {
        self.run + if self.mid_wall { MID_WALL_BONUS } else { 0 }
    }

    fn order(&self) -> (i32, i32, u8) {
        (self.cell.y, self.cell.x, self.dir as u8)
    }
}

/// Most prominent first; ties by the rig's roll, then by place.
fn by_prominence(a: &WallFace, b: &WallFace) -> Ordering {
    b.prominence()
        .cmp(&a.prominence())
        .then(a.tie.total_cmp(&b.tie))
        .then(a.order().cmp(&b.order()))
}

/// Every wall face a fixture may hang on: not the way on's arch, and
/// never a carved panel.
fn wall_faces(map: &Map, stairs: (GridPos, Facing), seed: u64, d: &Dressing) -> Vec<WallFace> {
    let mut faces = Vec::new();
    for p in map.positions().filter(|&p| map.is_walkable(p)) {
        for dir in Facing::ALL {
            if map.is_walkable(p + dir) || (p, dir) == stairs {
                continue;
            }
            let face = level::dress_face(map, p, dir, seed, d);
            if face.panel {
                continue;
            }
            faces.push(WallFace {
                cell: p,
                dir,
                run: line(map, p, dir.back()).1 + 1,
                mid_wall: level::mid_wall(map, p, dir),
                torch_roll: level::torch_roll(seed, p, dir),
                torch: face.torch,
                tie: level::roll(seed, p, SALT_FACE + dir as u64),
            });
        }
    }
    faces
}

/// The ways a `kind` of fixture could be fixed in `cell`: on its wall
/// toward each of `sides`, in the corner from each of them to the next wall
/// on its right, or (whatever the sides) in its floor or ceiling.
fn mounts(map: &Map, cell: GridPos, kind: Kind, sides: &[Facing]) -> Vec<Mount> {
    let rock = |d: Facing| !map.is_walkable(cell + d);
    match kind.mounting() {
        Mounting::Wall => sides
            .iter()
            .copied()
            .filter(|&d| rock(d))
            .map(Mount::Wall)
            .collect(),
        Mounting::Corner => sides
            .iter()
            .copied()
            .filter(|&d| rock(d) && rock(d.right()))
            .map(Mount::Corner)
            .collect(),
        Mounting::Floor => vec![Mount::Floor],
        Mounting::Ceiling => vec![Mount::Ceiling],
    }
}

/// The spots for a `kind` of fixture on wall `face`: on it, in its corner,
/// or in its cell's floor or ceiling.
fn on_face(map: &Map, kind: Kind, face: &WallFace) -> Vec<(GridPos, Mount)> {
    mounts(map, face.cell, kind, &[face.dir])
        .into_iter()
        .map(|m| (face.cell, m))
        .collect()
}

/// Where you arrive on a floor, the way the game turns you (`start_facing`),
/// and the line your first view looks down.
struct Arrival {
    start: GridPos,
    facing: Facing,
    /// The cells of that line, nearest first (the start left out).
    line: Vec<GridPos>,
    /// Where it ends, when it is long enough to be a sightline.
    end: Option<GridPos>,
}

impl Arrival {
    fn new(map: &Map, start: GridPos, facing: Facing) -> Arrival {
        let (end, steps) = line(map, start, facing);
        let mut cells = Vec::new();
        let mut p = start;
        for _ in 0..steps {
            p = p + facing;
            cells.push(p);
        }
        Arrival {
            start,
            facing,
            line: cells,
            end: (steps + 1 >= FOCAL_RUN).then_some(end),
        }
    }

    /// How many cells ahead of you `c` lies in the first view: straight
    /// ahead, or off to the side by no more than half as far (the view is
    /// 75 degrees wide).
    fn ahead(&self, c: GridPos) -> Option<i32> {
        let ((fx, fy), (rx, ry)) = (self.facing.delta(), self.facing.right().delta());
        let (vx, vy) = (c.x - self.start.x, c.y - self.start.y);
        let along = vx * fx + vy * fy;
        let side = (vx * rx + vy * ry).abs();
        (along >= 1 && side <= (along + 1) / 2).then_some(along)
    }

    /// Whether a fixture in `role` at `c` would be too close to the start:
    /// within `START_CLEARANCE`, unless it is the focal light where your
    /// first view ends.
    fn too_close(&self, role: Role, c: GridPos) -> bool {
        c.manhattan(self.start) <= START_CLEARANCE && !(role == Role::Focal && Some(c) == self.end)
    }
}

/// The fixtures placed so far, and the rules every new one must meet.
struct Rig<'a> {
    map: &'a Map,
    /// The way on's cell, and the way through its arch (which takes no
    /// fixture but its own light, `Kind::Arch`).
    stairs: (GridPos, Facing),
    arrival: &'a Arrival,
    /// The motif's most focal and fill fixtures.
    max_focal: usize,
    max_fill: usize,
    placed: Vec<Fixture>,
}

impl Rig<'_> {
    fn count(&self, role: Role) -> usize {
        self.placed.iter().filter(|f| f.role == role).count()
    }

    /// Whether the floor holds all the fixtures `role` may have: keys are
    /// limited by rooms (one each, as `plan` places them), accents to
    /// `MAX_ACCENT`, focal fixtures and the fill as the motif says; and all
    /// of them to `MAX_LIGHTS`.
    fn full(&self, role: Role) -> bool {
        let cap = match role {
            Role::Key => MAX_LIGHTS,
            Role::Focal => self.max_focal,
            Role::Accent => MAX_ACCENT,
            Role::Fill => self.max_fill,
        };
        self.placed.len() >= MAX_LIGHTS || self.count(role) >= cap
    }

    /// Place `spec` at `cell` and `mount` if `role` has room for another,
    /// the kind fits the mount, nothing stands within `SPACING`, it keeps
    /// to the way on's side walls if in its cell (nothing in its opening,
    /// nothing on the arch), it keeps away from the start, and leak control
    /// leaves it enough reach. Returns whether it was placed.
    fn place(&mut self, role: Role, spec: &Spec, cell: GridPos, mount: Mount) -> bool {
        debug_assert!(
            spec.kind.fits(mount),
            "{:?} cannot be fixed {mount:?}",
            spec.kind
        );
        let (stairs, stairs_dir) = self.stairs;
        // The arch's own light stands on its arch, always; nothing else
        // does.
        let arch = spec.kind == Kind::Arch;
        if self.full(role)
            || !spec.kind.fits(mount)
            || !self.map.is_walkable(cell)
            || self
                .placed
                .iter()
                .any(|f| f.cell.manhattan(cell) < spacing(f.kind, spec.kind))
            || (!arch && cell == stairs && !matches!(mount, Mount::Wall(d) if d != stairs_dir))
            || (!arch && self.arrival.too_close(role, cell))
        {
            return false;
        }
        let mut fixture = Fixture {
            kind: spec.kind,
            role,
            cell,
            mount,
            light: Light {
                color: spec.color,
                lumens: spec.lumens * spec.kind.gain(),
                range: spec.range,
                cone: spec.cone,
                recolour: spec.kind == Kind::WallTorch,
            },
        };
        let range = leak_range(self.map, cell, fixture.light_at(), spec.range);
        // The arch's light keeps whatever reach leak control leaves it, down
        // to `ARCH_MIN_RANGE`: it lights its own pocket whatever lies
        // beyond.
        if range < if arch { ARCH_MIN_RANGE } else { MIN_RANGE } {
            return false;
        }
        fixture.light.range = range;
        self.placed.push(fixture);
        true
    }

    /// Place `spec` at the first of `spots` that takes it.
    fn place_first(
        &mut self,
        role: Role,
        spec: &Spec,
        spots: impl IntoIterator<Item = (GridPos, Mount)>,
    ) -> bool {
        spots
            .into_iter()
            .any(|(cell, mount)| self.place(role, spec, cell, mount))
    }

    /// Place `spec` at every one of `spots` that takes it, in order, until
    /// `role` is full.
    fn place_each(
        &mut self,
        role: Role,
        spec: &Spec,
        spots: impl IntoIterator<Item = (GridPos, Mount)>,
    ) {
        for (cell, mount) in spots {
            if self.full(role) {
                break;
            }
            self.place(role, spec, cell, mount);
        }
    }
}

/// Where a room's key could go, best first.
fn key_spots(
    map: &Map,
    room: &[GridPos],
    in_room: impl Fn(GridPos) -> bool,
    faces: &[WallFace],
    stairs: GridPos,
    seed: u64,
    kind: Kind,
) -> Vec<(GridPos, Mount)> {
    let cells = || room.iter().copied().filter(|&p| p != stairs);
    let walls_around = |p: GridPos| {
        Facing::ALL
            .into_iter()
            .filter(|&d| !map.is_walkable(p + d))
            .count()
    };
    match kind.mounting() {
        // On the most prominent of the room's walls: the one seen from
        // furthest across the room.
        Mounting::Wall => {
            let mut own: Vec<&WallFace> = faces.iter().filter(|f| in_room(f.cell)).collect();
            own.sort_by(|a, b| by_prominence(a, b));
            own.into_iter()
                .map(|f| (f.cell, Mount::Wall(f.dir)))
                .collect()
        }
        // In one of the room's corners.
        Mounting::Corner => {
            let mut corners: Vec<(f32, GridPos, Facing)> = cells()
                .flat_map(|p| Facing::ALL.into_iter().map(move |d| (p, d)))
                .filter(|&(p, d)| !map.is_walkable(p + d) && !map.is_walkable(p + d.right()))
                .map(|(p, d)| (level::roll(seed, p, SALT_CORNER + d as u64), p, d))
                .collect();
            corners.sort_by(|a, b| a.0.total_cmp(&b.0));
            corners
                .into_iter()
                .map(|(_, p, d)| (p, Mount::Corner(d)))
                .collect()
        }
        // Set into the floor off the room's paths: corners first, then
        // along its walls.
        Mounting::Floor => {
            let mut spots: Vec<(usize, f32, GridPos)> = cells()
                .map(|p| (walls_around(p), level::roll(seed, p, SALT_CELL), p))
                .collect();
            spots.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
            spots
                .into_iter()
                .map(|(_, _, p)| (p, Mount::Floor))
                .collect()
        }
        // A candle ring hangs over the middle of its room: the cell
        // nearest the middle of the room's cells first (twice the distance
        // each way, so the sums stay whole), the luckier of two as near.
        Mounting::Ceiling if kind == Kind::CandleRing => {
            let n = room.len().max(1) as i32;
            let (sx, sy) = room.iter().fold((0, 0), |(x, y), p| (x + p.x, y + p.y));
            let off = |p: GridPos| (p.x * n - sx).abs() + (p.y * n - sy).abs();
            let mut spots: Vec<(i32, f32, GridPos)> = cells()
                .map(|p| (off(p), level::roll(seed, p, SALT_CELL), p))
                .collect();
            spots.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            spots
                .into_iter()
                .map(|(_, _, p)| (p, Mount::Ceiling))
                .collect()
        }
        // Over a way into the room, so its light pools where you enter.
        Mounting::Ceiling => {
            let entrance = |p: GridPos| {
                Facing::ALL
                    .into_iter()
                    .any(|d| map.is_walkable(p + d) && !in_room(p + d))
            };
            let mut spots: Vec<(bool, f32, GridPos)> = cells()
                .map(|p| (entrance(p), level::roll(seed, p, SALT_CELL), p))
                .collect();
            spots.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
            spots
                .into_iter()
                .map(|(_, _, p)| (p, Mount::Ceiling))
                .collect()
        }
    }
}

/// Plan the rig of a stage floor, from its map, way on (whose arch takes
/// no fixture), start and first view, the floor's dressing seed and its stage.
/// In order: the way on, the stage's focal fixture where the first view
/// ends, the long corridors (`LIT_CORRIDOR`: a lit end, a lit middle), at
/// most one key per room, the accent on a shrine or a dead end out of the
/// first view, more focal fixtures (the motif's most in all) on the walls
/// that end the longest sightlines, then the fill (down the first view
/// first, then wherever the dressing would hang a torch), until
/// `MAX_LIGHTS`.
pub fn plan(floor: &Floor, seed: u64, theme: Theme) -> Vec<Fixture> {
    let map = &floor.map;
    let motif = motif(theme);
    let rooms = rooms(map);
    let mut room_of = vec![None; (map.width() * map.height()) as usize];
    for (i, room) in rooms.iter().enumerate() {
        for &p in room {
            room_of[map.index(p)] = Some(i);
        }
    }
    let room_at = |p: GridPos| map.in_bounds(p).then(|| room_of[map.index(p)]).flatten();
    let stairs = (floor.stairs, floor.stairs_dir);
    let faces = wall_faces(map, stairs, seed, &Dressing::for_theme(theme));
    let arrival = Arrival::new(map, floor.start, floor.start_facing);
    let mut rig = Rig {
        map,
        stairs,
        arrival: &arrival,
        max_focal: motif.max_focal,
        max_fill: motif.max_fill,
        placed: Vec::new(),
    };

    // The way on is lit first, so it reads as a door at the end of its
    // approach: by a light standing in its arch's opening, in the colour of
    // where it leads (placed here in candlelight; `arch::light_the_way`
    // colours it), taking the slot the stage's fill would (if that is a
    // flame on a wall) or its focal light, so the floor holds no more
    // lights than before.
    let (way_down, role) = match motif.fill {
        Some(fill)
            if matches!(
                fill.kind,
                Kind::WallTorch | Kind::Candles | Kind::CandleLedge | Kind::Candelabrum
            ) =>
        {
            (fill, Role::Fill)
        }
        _ => (motif.focal, Role::Focal),
    };
    let (cell, dir) = stairs;
    let arch = Spec {
        kind: Kind::Arch,
        color: CANDLE,
        lumens: way_down.lumens * arch_share(theme),
        range: way_down.range.min(ARCH_RANGE),
        cone: None,
    };
    rig.place(role, &arch, cell, Mount::Wall(dir));

    // The first view ends on a light: on the wall that stops the line, or
    // failing that (the arch, rock too thin to keep the light in, or the
    // way on lit close by) on a wall beside it, or on a side wall of the
    // cell before. Should that wall carry a carved panel, the panel gives
    // way (`level.rs`).
    if let Some(end) = arrival.end {
        let (dir, kind) = (arrival.facing, motif.focal.kind);
        let before = end + dir.back();
        let spots = mounts(map, end, kind, &[dir, dir.left(), dir.right()])
            .into_iter()
            .map(|m| (end, m))
            .chain(
                mounts(map, before, kind, &[dir.left(), dir.right()])
                    .into_iter()
                    .map(|m| (before, m)),
            );
        rig.place_first(Role::Focal, &motif.focal, spots);
    }

    // The corridors next, the longest first: the focal light on the wall
    // that ends the view down a corridor (or on a side wall of that last
    // cell), first the way it stops soonest (the corridor's own end wall,
    // where it has one); the fill in its middle (from the middle outward:
    // on a side wall, the luckier first, overhead or underfoot); then the
    // focal light the other way, if the corridor is long or has only one
    // light yet.
    let before_corridors = rig.placed.len();
    let in_corridor = |p: GridPos| map.is_walkable(p) && room_at(p).is_none();
    for run in corridors(map, floor.stairs, in_corridor) {
        let spent = |rig: &Rig| rig.placed.len() - before_corridors >= CORRIDOR_LIGHTS;
        let before_run = rig.placed.len();
        let len = run.cells.len() as i32;
        let (first, last) = (run.cells[0], run.cells[run.cells.len() - 1]);
        // Where the line on from the corridor stops, each way, and how far
        // on that is.
        let mut ends = [(last, run.axis), (first, run.axis.back())].map(|(from, dir)| {
            let (end, beyond) = line(map, from, dir);
            (beyond, end, dir)
        });
        ends.sort_by_key(|&(beyond, ..)| beyond);
        let light_end = |rig: &mut Rig, (_, end, dir): (i32, GridPos, Facing)| {
            if spent(rig) || end == floor.stairs || len < LIT_ENDS {
                return;
            }
            let spots = mounts(map, end, motif.focal.kind, &[dir, dir.left(), dir.right()])
                .into_iter()
                .map(|m| (end, m));
            rig.place_first(Role::Focal, &motif.focal, spots);
        };
        light_end(&mut rig, ends[0]);
        let lit = run
            .cells
            .iter()
            .any(|&c| rig.placed.iter().any(|f| f.cell == c));
        let Some(fill) = motif
            .fill
            .filter(|_| !spent(&rig) && (!lit || len >= LONG_CORRIDOR))
        else {
            light_end(&mut rig, ends[1]);
            continue;
        };
        let mid = (run.cells.len() as i32 - 1) / 2;
        let mut cells: Vec<(i32, GridPos)> = run
            .cells
            .iter()
            .enumerate()
            .map(|(i, &c)| ((i as i32 - mid).abs(), c))
            .collect();
        cells.sort_by_key(|&(off, c)| (off, c.y, c.x));
        let spots: Vec<(GridPos, Mount)> = cells
            .into_iter()
            .flat_map(|(_, p)| match fill.kind.mounting() {
                Mounting::Floor | Mounting::Ceiling => mounts(map, p, fill.kind, &[])
                    .into_iter()
                    .map(|m| (p, m))
                    .collect::<Vec<_>>(),
                Mounting::Wall | Mounting::Corner => {
                    let mut sides: Vec<&WallFace> = faces
                        .iter()
                        .filter(|f| {
                            f.cell == p && (f.dir == run.axis.left() || f.dir == run.axis.right())
                        })
                        .collect();
                    sides.sort_by(|a, b| a.torch_roll.total_cmp(&b.torch_roll));
                    sides
                        .into_iter()
                        .flat_map(|f| on_face(map, fill.kind, f))
                        .collect()
                }
            })
            .collect();
        rig.place_first(Role::Fill, &fill, spots);
        if rig.placed.len() - before_run < 2 || len >= LONG_CORRIDOR {
            light_end(&mut rig, ends[1]);
        }
    }

    for (i, room) in rooms.iter().enumerate() {
        let in_room = |p: GridPos| room_at(p) == Some(i);
        let mut spots = key_spots(
            map,
            room,
            in_room,
            &faces,
            floor.stairs,
            seed,
            motif.key.kind,
        );
        // The room you arrive in lights the view ahead of you: its key goes
        // in front of you if it can, nearest first, so the floor ahead holds
        // a pool. (You arrive in a niche cut into its wall: the room is
        // the one its mouth opens into.)
        if in_room(floor.start) || in_room(floor.start + floor.start_facing) {
            spots.sort_by_key(|&(cell, _)| arrival.ahead(cell).unwrap_or(i32::MAX));
        }
        rig.place_first(Role::Key, &motif.key, spots);
    }

    // The accent is found, not shown: never in the first view, at the end
    // of a dead end first, then on a whole stretch of a room's wall (a
    // shrine), then anywhere.
    let dead_end = |f: &WallFace| {
        map.is_walkable(f.cell + f.dir.back())
            && [f.dir.left(), f.dir.right()]
                .iter()
                .all(|&d| !map.is_walkable(f.cell + d))
    };
    let shrine = |f: &WallFace| f.mid_wall && room_at(f.cell).is_some();
    let rank = |f: &WallFace| {
        if dead_end(f) {
            0
        } else if shrine(f) {
            1
        } else {
            2
        }
    };
    let mut quiet: Vec<&WallFace> = faces
        .iter()
        .filter(|f| arrival.ahead(f.cell).is_none() || !map.in_sight(floor.start, f.cell))
        .collect();
    quiet.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then(a.tie.total_cmp(&b.tie))
            .then(a.order().cmp(&b.order()))
    });
    let spots = quiet
        .into_iter()
        .flat_map(|f| on_face(map, motif.accent.kind, f));
    rig.place_first(Role::Accent, &motif.accent, spots);

    let mut ranked: Vec<&WallFace> = faces.iter().filter(|f| f.run >= FOCAL_RUN).collect();
    ranked.sort_by(|a, b| by_prominence(a, b));
    let spots = ranked
        .into_iter()
        .flat_map(|f| on_face(map, motif.focal.kind, f));
    rig.place_each(Role::Focal, &motif.focal, spots);

    if let Some(fill) = motif.fill {
        // Where the fill could go, luckiest first: on a wall, the dressing's
        // own torch candidates; hanging or underfoot, every corridor cell by
        // the luck of its luckiest wall, so lanterns band the corridors
        // evenly (no closer than SPACING) rather than only where a torch
        // might have hung.
        let off_walls = match fill.kind.mounting() {
            Mounting::Wall | Mounting::Corner => false,
            Mounting::Floor | Mounting::Ceiling => true,
        };
        let corridors_only = off_walls || motif.fill_corridors_only;
        let mut spots: Vec<(f32, GridPos, Mount)> = if off_walls {
            map.positions()
                .filter(|&p| in_corridor(p))
                .filter_map(|p| {
                    Facing::ALL
                        .into_iter()
                        .filter(|&d| !map.is_walkable(p + d))
                        .map(|d| level::torch_roll(seed, p, d))
                        .min_by(f32::total_cmp)
                        .map(|luck| (luck, p))
                })
                .flat_map(|(luck, p)| {
                    mounts(map, p, fill.kind, &[])
                        .into_iter()
                        .map(move |m| (luck, p, m))
                })
                .collect()
        } else {
            faces
                .iter()
                .filter(|f| !corridors_only || in_corridor(f.cell))
                .filter_map(|f| f.torch.map(|t| (t, f)))
                .flat_map(|(t, f)| {
                    on_face(map, fill.kind, f)
                        .into_iter()
                        .map(move |(p, m)| (t, p, m))
                })
                .collect()
        };
        let order = |m: Mount| match m {
            Mount::Wall(d) | Mount::Corner(d) => d as u8,
            Mount::Floor | Mount::Ceiling => 4,
        };
        spots.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then((a.1.y, a.1.x, order(a.2)).cmp(&(b.1.y, b.1.x, order(b.2))))
        });
        // But first down the first view, so the line you see as you arrive
        // runs through pools and dark to the light at its end: on its side
        // walls (the luckier first), or hanging over it, from the nearest
        // spot clear of the start (`START_CLEARANCE`) on.
        let dir = arrival.facing;
        let mut first: Vec<(GridPos, Mount)> = Vec::new();
        for &p in &arrival.line {
            if off_walls {
                if in_corridor(p) {
                    first.extend(mounts(map, p, fill.kind, &[]).into_iter().map(|m| (p, m)));
                }
            } else if corridors_only && !in_corridor(p) {
                continue;
            } else {
                let mut sides: Vec<&WallFace> = faces
                    .iter()
                    .filter(|f| f.cell == p && (f.dir == dir.left() || f.dir == dir.right()))
                    .collect();
                sides.sort_by(|a, b| a.torch_roll.total_cmp(&b.torch_roll));
                first.extend(sides.into_iter().flat_map(|f| on_face(map, fill.kind, f)));
            }
        }
        let spots = first
            .into_iter()
            .chain(spots.into_iter().map(|(_, cell, mount)| (cell, mount)));
        rig.place_each(Role::Fill, &fill, spots);
    }
    rig.placed
}

/// A straight corridor: a run of cells outside every room, along `axis`
/// (east or south).
struct Corridor {
    axis: Facing,
    cells: Vec<GridPos>,
}

/// Every straight corridor of at least `LIT_CORRIDOR` cells (cells that
/// are `in_corridor`: walkable and in no room; the way on's cell is no
/// part of one), the longest first; ties by place.
fn corridors(map: &Map, stairs: GridPos, in_corridor: impl Fn(GridPos) -> bool) -> Vec<Corridor> {
    let mut runs = Vec::new();
    for axis in [Facing::East, Facing::South] {
        let lane = |p: GridPos| map.in_bounds(p) && p != stairs && in_corridor(p);
        for first in map
            .positions()
            .filter(|&p| lane(p) && !lane(p + axis.back()))
        {
            let mut cells = vec![first];
            while lane(cells[cells.len() - 1] + axis) {
                cells.push(cells[cells.len() - 1] + axis);
            }
            if cells.len() as i32 >= LIT_CORRIDOR {
                runs.push(Corridor { axis, cells });
            }
        }
    }
    runs.sort_by_key(|r| {
        (
            std::cmp::Reverse(r.cells.len()),
            r.cells[0].y,
            r.cells[0].x,
            r.axis as u8,
        )
    });
    runs
}

/// How many of a rig's fixtures play each role.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    pub keys: usize,
    pub focal: usize,
    pub accents: usize,
    pub fill: usize,
}

pub fn census(rig: &[Fixture]) -> Census {
    let count = |role| rig.iter().filter(|f| f.role == role).count();
    Census {
        keys: count(Role::Key),
        focal: count(Role::Focal),
        accents: count(Role::Accent),
        fill: count(Role::Fill),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::dungeon::GenParams;
    use zrpg_core::{Floor, Tile};

    /// Run seeds, and depths whose floors are the first of the six stages
    /// in turn (with the dream interludes): every stage, every run.
    const SEEDS: u64 = 200;
    const DEPTHS: [u32; 6] = [3, 8, 13, 18, 23, 28];

    /// The rig the game plans for a floor.
    fn rig_of(run: u64, depth: u32, floor: &Floor) -> Vec<Fixture> {
        let theme = floor.stage.expect("a generated floor has a stage").theme;
        plan(floor, floor_seed(run, depth), theme)
    }

    /// Every stage floor the tests look at, with its rig as the game plans it.
    fn floors() -> impl Iterator<Item = (u64, u32, Floor, Vec<Fixture>)> {
        let params = GenParams::default();
        (0..SEEDS).flat_map(move |run| {
            DEPTHS.into_iter().map(move |depth| {
                let floor = Floor::for_depth(run, depth, &params);
                let rig = rig_of(run, depth, &floor);
                (run, depth, floor, rig)
            })
        })
    }

    /// Where the game's first view of `floor` ends, if it is a sightline.
    fn first_view_end(floor: &Floor) -> Option<GridPos> {
        Arrival::new(&floor.map, floor.start, floor.start_facing).end
    }

    #[test]
    fn every_stage_is_covered() {
        let themes: std::collections::HashSet<Theme> = (0..3)
            .flat_map(|run| DEPTHS.map(|d| Floor::for_depth(run, d, &GenParams::default())))
            .map(|f| f.stage.unwrap().theme)
            .collect();
        assert_eq!(themes.len(), Theme::ALL.len());
    }

    #[test]
    fn the_rig_is_the_same_every_time() {
        for (run, depth, floor, rig) in floors().step_by(7) {
            assert_eq!(rig, rig_of(run, depth, &floor), "run {run} depth {depth}");
        }
    }

    #[test]
    fn rigs_are_few_spread_out_and_one_key_per_room() {
        let mut lights = 0;
        let mut floors_seen = 0;
        for (run, depth, floor, rig) in floors() {
            let at = format!("run {run} depth {depth}");
            assert!(rig.len() <= MAX_LIGHTS, "{at}: {} lights", rig.len());
            lights += rig.len();
            floors_seen += 1;
            for (i, a) in rig.iter().enumerate() {
                assert!(floor.map.is_walkable(a.cell), "{at}: fixture in rock");
                for b in &rig[i + 1..] {
                    assert!(
                        a.cell.manhattan(b.cell) >= spacing(a.kind, b.kind),
                        "{at}: {a:?} and {b:?} too close"
                    );
                }
            }
            let rooms = rooms(&floor.map);
            for room in &rooms {
                let keys = rig
                    .iter()
                    .filter(|f| f.role == Role::Key && room.contains(&f.cell))
                    .count();
                assert!(keys <= 1, "{at}: {keys} keys in one room");
            }
            assert!(
                rig.iter()
                    .filter(|f| f.role == Role::Key)
                    .all(|f| rooms.iter().any(|r| r.contains(&f.cell))),
                "{at}: a key outside every room"
            );
            let census = census(&rig);
            let motif = motif(floor.stage.unwrap().theme);
            assert!(census.focal <= motif.max_focal, "{at}: {census:?}");
            assert!(census.fill <= motif.max_fill, "{at}: {census:?}");
            assert!(census.accents <= MAX_ACCENT, "{at}: {census:?}");
        }
        // A floor holds a handful of lights, not one or two.
        let mean = lights as f32 / floors_seen as f32;
        assert!(mean >= 6.0, "only {mean:.1} lights a floor");
    }

    #[test]
    fn nothing_stands_in_the_walking_lane() {
        for (run, depth, _, rig) in floors() {
            for f in rig.iter().filter(|f| f.kind.stands_on_floor()) {
                let Mount::Corner(dir) = f.mount else {
                    panic!("run {run} depth {depth}: {f:?} stands outside a corner");
                };
                let p = corner_spot(cell_center(f.cell), dir);
                let (dx, dz) = (p.x - p.x.floor() - 0.5, p.z - p.z.floor() - 0.5);
                assert!(
                    dx.abs() > 0.3 || dz.abs() > 0.3,
                    "run {run} depth {depth}: {f:?} in the lane"
                );
            }
        }
    }

    #[test]
    fn no_light_reaches_what_its_cell_cannot_see() {
        for (run, depth, floor, rig) in floors() {
            let map = &floor.map;
            for f in &rig {
                // The arch's light keeps what reach it has, down to its own
                // least.
                let least = if f.kind == Kind::Arch {
                    ARCH_MIN_RANGE
                } else {
                    MIN_RANGE
                };
                assert!(f.light.range >= least);
                let at = f.light_at();
                for c in map.positions().filter(|&c| map.is_walkable(c)) {
                    if distance_to_cell(at, c) < f.light.range {
                        assert!(
                            map.in_sight(f.cell, c),
                            "run {run} depth {depth}: {f:?} lights {c:?} through rock"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fixtures_keep_to_their_places() {
        for (run, depth, floor, rig) in floors() {
            let map = &floor.map;
            let at = format!("run {run} depth {depth}");
            for f in &rig {
                assert!(f.kind.fits(f.mount), "{at}: {f:?} is mis-mounted");
                // Every light is inside its own cell.
                let p = f.light_at();
                assert_eq!(
                    GridPos::new(p.x.floor() as i32, p.z.floor() as i32),
                    f.cell,
                    "{at}: {f:?}"
                );
                match f.mount {
                    Mount::Wall(dir) => {
                        assert!(!map.is_walkable(f.cell + dir), "{at}: no wall behind {f:?}");
                        // Only the arch's own light stands on its arch.
                        assert_eq!(
                            f.cell == floor.stairs && dir == floor.stairs_dir,
                            f.kind == Kind::Arch,
                            "{at}: {f:?} on the way on's arch"
                        );
                    }
                    Mount::Corner(dir) => assert!(
                        !map.is_walkable(f.cell + dir) && !map.is_walkable(f.cell + dir.right()),
                        "{at}: {f:?} not in a corner"
                    ),
                    Mount::Floor | Mount::Ceiling => {}
                }
                // In the way on's pocket: nothing but on its walls.
                if map.get(f.cell) == Tile::StairsDown {
                    assert!(
                        matches!(f.mount, Mount::Wall(_)),
                        "{at}: {f:?} in the way on"
                    );
                }
            }
        }
    }

    #[test]
    fn rooms_are_the_open_parts() {
        // Two rooms (3x3 and 2x2) joined by a corridor, and a dead end.
        //   ##########
        //   #...######
        //   #.......##
        //   #...##.###
        //   ######..##
        //   ######..##
        //   ##########
        let rows = [
            "##########",
            "#...######",
            "#.......##",
            "#...##.###",
            "######..##",
            "######..##",
            "##########",
        ];
        let mut map = Map::filled(10, 7, Tile::Wall);
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                if c == '.' {
                    map.set(GridPos::new(x as i32, y as i32), Tile::Floor);
                }
            }
        }
        let rooms = rooms(&map);
        assert_eq!(rooms.len(), 2);
        assert_eq!(rooms[0].len(), 9);
        assert_eq!(rooms[1].len(), 4);
        assert!(!rooms.iter().flatten().any(|p| *p == GridPos::new(5, 2)));
    }

    #[test]
    fn leak_control_stops_at_the_next_room() {
        // Two rooms side by side, one rock cell apart, joined far away.
        //   #########
        //   #...#...#
        //   #...#...#
        //   #.......#
        //   #########
        let mut map = Map::filled(9, 5, Tile::Wall);
        for y in 1..4 {
            for x in [1, 2, 3, 5, 6, 7] {
                map.set(GridPos::new(x, y), Tile::Floor);
            }
        }
        map.set(GridPos::new(4, 3), Tile::Floor);
        // A torch on the east wall of (3,1), a cell from the other room.
        let torch = Fixture::classic_torch(GridPos::new(3, 1), Facing::East);
        let at = torch.light_at();
        let range = leak_range(&map, torch.cell, at, 4.0);
        // (5,1) is behind the rock: the light stops short of it.
        assert!(!map.in_sight(torch.cell, GridPos::new(5, 1)));
        assert!((range - distance_to_cell(at, GridPos::new(5, 1))).abs() < 1e-6);
        assert!(range < 1.5);
        // Out in the open, nothing cuts it short.
        let open = leak_range(
            &map,
            GridPos::new(2, 2),
            cell_center(GridPos::new(2, 2)),
            1.4,
        );
        assert_eq!(open, 1.4);
    }

    /// The first view of a floor looks down the line the game turns you to
    /// at the start (`start_facing`): a light waits at the end of it, on the
    /// far wall or in the last cell, or right beside it where the way on
    /// is lit there.
    #[test]
    fn first_views_end_on_a_light() {
        let (mut lit, mut views) = (0, 0);
        for (_, _, floor, rig) in floors() {
            let Some(end) = first_view_end(&floor) else {
                continue;
            };
            views += 1;
            let on_end = |f: &Fixture| {
                f.cell == end
                    || (f.cell.manhattan(end) == 1 && floor.map.in_sight(floor.start, f.cell))
            };
            if rig.iter().any(on_end) {
                lit += 1;
            }
        }
        let share = lit as f32 / views as f32;
        println!("{lit} of {views} first views end on a light ({share:.2})");
        assert!(
            share >= 0.9,
            "only {share:.2} of first views end on a light"
        );
    }

    #[test]
    fn nothing_hangs_beside_you_as_you_arrive() {
        for (run, depth, floor, rig) in floors() {
            let end = first_view_end(&floor);
            for f in &rig {
                // Never in your cell or beside it, nor two cells off but for
                // the light that ends a short first view.
                // (The way on's own light stands in its arch, wherever that
                // is.)
                let m = f.cell.manhattan(floor.start);
                assert!(
                    m > START_CLEARANCE
                        || (f.role == Role::Focal && Some(f.cell) == end)
                        || f.kind == Kind::Arch,
                    "run {run} depth {depth}: {f:?} beside the start"
                );
            }
        }
    }

    #[test]
    fn accents_are_rare_and_out_of_the_first_view() {
        let (mut floors_with, mut floors_seen) = (0, 0);
        for (run, depth, floor, rig) in floors() {
            floors_seen += 1;
            let arrival = Arrival::new(&floor.map, floor.start, floor.start_facing);
            let theme = floor.stage.unwrap().theme;
            let accent = motif(theme).accent;
            let accents: Vec<&Fixture> = rig.iter().filter(|f| f.role == Role::Accent).collect();
            assert!(accents.len() <= MAX_ACCENT);
            floors_with += accents.len();
            for f in accents {
                assert_eq!(f.kind, accent.kind);
                assert!(f.light.range <= ACCENT_RANGE);
                assert!(
                    arrival.ahead(f.cell).is_none() || !floor.map.in_sight(floor.start, f.cell),
                    "run {run} depth {depth}: {f:?} in the first view"
                );
            }
            // Every other light is in the stage's key temperature: no other
            // fixture burns the accent's colour. The haunted halls' fill is
            // the one exception: a few candelabra, the accent's warm colour,
            // the halls' only warmth (`motif`); their keys and focal lights
            // are the moon's, never warm.
            for f in rig.iter().filter(|f| f.role != Role::Accent) {
                if theme == Theme::Haunted && f.role == Role::Fill {
                    continue;
                }
                assert_ne!(f.light.color, accent.color, "run {run} depth {depth}");
            }
        }
        // Most floors find a place for their accent. (Three in four: you
        // arrive in a niche in the first room's wall, and look across the
        // whole room from it.)
        assert!(
            floors_with * 4 >= floors_seen * 3,
            "only {floors_with} accents on {floors_seen} floors"
        );
    }

    #[test]
    fn the_way_on_is_lit() {
        let (mut short, mut seen) = (0, 0);
        for (run, depth, floor, rig) in floors() {
            seen += 1;
            let arches: Vec<&Fixture> = rig.iter().filter(|f| f.kind == Kind::Arch).collect();
            assert_eq!(arches.len(), 1, "run {run} depth {depth}");
            let a = arches[0];
            assert_eq!(
                (a.cell, a.mount),
                (floor.stairs, Mount::Wall(floor.stairs_dir))
            );
            assert!(a.light.range >= ARCH_MIN_RANGE);
            short += usize::from(a.light.range < MIN_RANGE);
        }
        println!("{short} of {seen} arches' lights reach less than MIN_RANGE");
    }

    #[test]
    fn the_arch_light_is_the_next_places() {
        let (_, _, floor, mut rig) = floors().next().unwrap();
        let before = rig.len();
        let light = LinearRgba::rgb(0.2, 0.4, 1.0);
        crate::arch::light_the_way(&mut rig, light);
        assert_eq!(rig.len(), before);
        let a = rig.iter().find(|f| f.kind == Kind::Arch).unwrap();
        assert_eq!(a.light.color, Color::LinearRgba(light));
        assert_eq!(a.cell, floor.stairs);
    }

    #[test]
    fn the_catacombs_way_on_glows_low_and_every_other_place_as_before() {
        // The catacombs' arch burns a lower share of its slot than any
        // other place's (its green kept to the opening, not washed over
        // the rubble round it); every other place's is the same share.
        for (_, _, floor, rig) in floors() {
            let theme = floor.stage.unwrap().theme;
            let Some(a) = rig.iter().find(|f| f.kind == Kind::Arch) else {
                continue;
            };
            let m = motif(theme);
            let slot = match m.fill {
                Some(fill)
                    if matches!(
                        fill.kind,
                        Kind::WallTorch | Kind::Candles | Kind::CandleLedge | Kind::Candelabrum
                    ) =>
                {
                    fill
                }
                _ => m.focal,
            };
            let want = if theme == Theme::Catacombs {
                ARCH_LUMENS_CATACOMBS
            } else {
                ARCH_LUMENS
            };
            assert!(
                (a.light.lumens - slot.lumens * want).abs() < 1e-3,
                "{theme:?}"
            );
        }
    }

    #[test]
    fn long_corridors_hold_a_light() {
        // Of every stage's straight corridors of `LIT_CORRIDOR` cells or
        // more, most hold a light of their own (the corridors of a floor
        // take `CORRIDOR_LIGHTS` at most, and leak control and spacing
        // turn some spots down), and of the longer ones nearly all.
        use std::collections::HashMap;
        let mut by_theme: HashMap<Theme, (usize, usize)> = HashMap::new();
        let mut long = (0, 0);
        for (_, _, floor, rig) in floors() {
            let theme = floor.stage.unwrap().theme;
            let entry = by_theme.entry(theme).or_default();
            let rooms = rooms(&floor.map);
            let in_corridor =
                |p: GridPos| floor.map.is_walkable(p) && !rooms.iter().any(|r| r.contains(&p));
            for run in corridors(&floor.map, floor.stairs, in_corridor) {
                assert!(run.cells.len() as i32 >= LIT_CORRIDOR);
                let lit = run.cells.iter().any(|c| rig.iter().any(|f| f.cell == *c));
                entry.0 += 1;
                entry.1 += usize::from(lit);
                if run.cells.len() as i32 >= LONG_CORRIDOR {
                    long.0 += 1;
                    long.1 += usize::from(lit);
                }
            }
        }
        assert_eq!(by_theme.len(), Theme::ALL.len());
        for (theme, (runs, lit)) in by_theme {
            let share = lit as f32 / runs as f32;
            println!("{theme:?}: {lit} of {runs} corridors lit ({share:.2})");
            assert!(share >= 0.85, "{theme:?}: only {share:.2} of corridors lit");
        }
        let (runs, lit) = long;
        println!("{lit} of {runs} corridors of {LONG_CORRIDOR} cells or more lit");
        assert!(
            lit * 10 >= runs * 9,
            "only {lit} of {runs} long corridors lit"
        );
    }

    #[test]
    fn the_haunted_halls_candles_and_the_ember_deeps_torches() {
        let (mut ember_torches, mut ember_floors) = (0, 0);
        for (run, depth, floor, rig) in floors() {
            match floor.stage.unwrap().theme {
                // The haunted halls' fill is candelabra on the walls,
                // dimmer than the lancets that end the halls, and few.
                Theme::Haunted => {
                    let fill: Vec<&Fixture> = rig
                        .iter()
                        .filter(|f| f.role == Role::Fill && f.kind != Kind::Arch)
                        .collect();
                    assert!(fill.len() <= motif(Theme::Haunted).max_fill);
                    for f in fill {
                        assert_eq!(f.kind, Kind::Candelabrum, "run {run} depth {depth}: {f:?}");
                        assert!(matches!(f.mount, Mount::Wall(_)));
                        let focal = motif(Theme::Haunted).focal;
                        assert!(f.light.lumens < focal.lumens);
                    }
                }
                // The ember deep's long lines end on torches: more than
                // the way on's alone.
                Theme::EmberDeep => {
                    ember_floors += 1;
                    ember_torches += rig.iter().filter(|f| f.kind == Kind::WallTorch).count();
                }
                _ => {}
            }
        }
        let mean = ember_torches as f32 / ember_floors as f32;
        println!("{mean:.2} torches a floor in the ember deep");
        assert!(
            mean >= 3.0,
            "only {mean:.2} torches a floor in the ember deep"
        );
    }

    #[test]
    fn spot_lights_shine_away_from_their_mounts() {
        for kind in Kind::ALL {
            let mount = match kind.mounting() {
                Mounting::Wall => Mount::Wall(Facing::East),
                Mounting::Corner => Mount::Corner(Facing::East),
                Mounting::Floor => Mount::Floor,
                Mounting::Ceiling => Mount::Ceiling,
            };
            let mut f = Fixture::classic_torch(GridPos::new(2, 2), Facing::East);
            (f.kind, f.mount) = (kind, mount);
            let d = f.light_dir();
            assert!((d.length() - 1.0).abs() < 1e-5);
            // Always downward; a window's into the room (away from its
            // wall, which lies east).
            assert!(d.y < 0.0, "{kind:?}");
            if kind == Kind::ColdWindow {
                assert!(d.x < -0.5 && d.y < -0.5, "{d:?}");
            }
        }
    }
}
