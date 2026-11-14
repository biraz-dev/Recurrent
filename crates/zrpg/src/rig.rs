//! The light rig: which lights a stage floor holds, where they hang and
//! what colour they burn.
//!
//! Each stage lights its floors with its own motif ([`motif`]): a *key*
//! fixture in each room (candles, a brazier, a hanging lantern, a lava vent,
//! moonlight through a grate), a few *focal* fixtures on the walls that end
//! long straight sightlines, so a look down a corridor ends on a lit point,
//! and the stage's *fill* on some of the walls the dressing has always picked
//! for torches. The focal slot carries each stage's accent: a second light
//! colour, kept rare. The way down is lit too, by the stage's own fill.
//!
//! [`plan`] is pure: the same map, stairs, start, seed and stage always
//! give the same rig, so a floor comes back lit the way it was left. Its
//! rolls use salts from 60 up, clear of the dressing's. It knows the start
//! because of the first view, which looks down the longest line from there
//! (`dungeon.rs`): that line ends on a light, the room you arrive in puts
//! its key ahead of you, the fill runs down the line first, and nothing
//! hangs right beside you, where its light would make the nearest walls
//! the brightest thing in view.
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
use zrpg_core::{Facing, GridPos, Map, Theme};

use crate::atmosphere::Look;
use crate::level::{
    self, DECAL_OFFSET, Dressing, SCONCE_BOTTOM, SCONCE_SIZE, cell_center, grid_dir,
};

/// A floor's rig holds at most this many lights (the hand torch aside).
pub const MAX_LIGHTS: usize = 10;
/// Fixtures stand at least this far apart, counted in cells (manhattan).
pub const SPACING: i32 = 3;
/// A light that leak control leaves with less reach than this is not worth
/// hanging: the next spot is tried instead.
pub const MIN_RANGE: f32 = 1.2;
/// A focal face ends a straight run of at least this many walkable cells...
const FOCAL_RUN: i32 = 3;
/// ...and a floor has at most this many focal fixtures.
const MAX_FOCAL: usize = 3;
/// A whole stretch of wall counts as this many cells of sightline when
/// choosing where a wall fixture goes: fixtures sit better mid-wall than
/// tucked into a corner.
const MID_WALL_BONUS: i32 = 2;
/// No fixture within this many cells (manhattan) of the start, so you arrive
/// between pools, not beside a lamp lighting the walls next to you...
const START_CLEARANCE: i32 = 2;
/// ...unless it stands straight ahead, where you look: then it need only
/// keep clear of your own cell and those beside it.
const AHEAD_CLEARANCE: i32 = 1;
/// Salts for the rig's rolls (the dressing's stop below 60).
const SALT_FACE: u64 = 60;
const SALT_CELL: u64 = 70;
const SALT_CORNER: u64 = 80;

/// The motif table's lumens are as planned against the light model, at the
/// source. Every rig light burns this much brighter: the stages' haze takes
/// 30 to 60% of a pool seen three to five cells away (measured on the
/// lookbook), and the pools are what the eye should find.
pub const HAZE_GAIN: f32 = 1.5;

/// The light of a torch in a sconce, as the original dungeon burns it.
const CLASSIC_TORCH_LUMENS: f32 = 6_000.0;
const CLASSIC_TORCH_RANGE: f32 = 4.5;

/// Where the parts of each fixture sit, in world units (a cell is 1.0; the
/// floor is at 0 and the ceiling at 1). `level.rs` builds them from these.
pub mod at {
    /// A wall torch's light stands this far in front of its flame, so its
    /// own wall is lit at a grazing angle, which shows the stonework best.
    pub const TORCH_STANDOFF: f32 = 0.15;
    /// A brazier stands this far from its cell's centre along both axes, in
    /// the corner: outside the 0.6-wide lane you walk down. Its fire box is
    /// this wide and tall; its light burns just above it, over the box's
    /// inner edge, far enough from the walls that one cell of rock keeps it
    /// in (a light 0.12 from a wall would reach through to the next room).
    pub const BRAZIER_INSET: f32 = 0.38;
    pub const BRAZIER_WIDTH: f32 = 0.16;
    pub const BRAZIER_HEIGHT: f32 = 0.28;
    pub const BRAZIER_LIGHT: f32 = 0.35;
    pub const BRAZIER_LIGHT_INSET: f32 = 0.28;
    /// A lava vent: a square of glowing rock set into the floor, its light
    /// just above it.
    pub const VENT_SIZE: f32 = 0.5;
    pub const VENT_LIGHT: f32 = 0.05;
    /// A ceiling lantern: a cage this wide hanging between these heights on
    /// a chain from the ceiling; its light shines down from the top.
    pub const LANTERN_WIDTH: f32 = 0.14;
    pub const LANTERN_BOTTOM: f32 = 0.72;
    pub const LANTERN_TOP: f32 = 0.9;
    /// A moon grate: a square of tracery in the ceiling; its light shines
    /// down from just below it.
    pub const GRATE_SIZE: f32 = 0.5;
    pub const GRATE_LIGHT: f32 = 0.98;
    /// A window: a slit this wide and tall, centred at this height; its
    /// light stands off it.
    pub const WINDOW_WIDTH: f32 = 0.3;
    pub const WINDOW_HEIGHT: f32 = 0.6;
    pub const WINDOW_MIDDLE: f32 = 0.55;
    pub const WINDOW_STANDOFF: f32 = 0.15;
    /// A ghost light hovers this far out from its wall, at this height.
    pub const WISP_OUT: f32 = 0.3;
    pub const WISP_HEIGHT: f32 = 0.55;
    /// A crystal stands on a shelf this wide and deep whose top is at this
    /// height; the crystal is this tall.
    pub const SHELF_WIDTH: f32 = 0.2;
    pub const SHELF_DEPTH: f32 = 0.09;
    pub const SHELF_TOP: f32 = 0.42;
    pub const CRYSTAL_HEIGHT: f32 = 0.2;
}

/// What a fixture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A torch in a sconce on the wall.
    WallTorch,
    /// The sconce, holding two small candle flames.
    Candles,
    /// A fire box standing in the corner of a room.
    Brazier,
    /// Cracked rock glowing with lava, set into the floor.
    LavaVent,
    /// A lantern hanging from the ceiling on a chain, shining down.
    CeilingLantern,
    /// Moonlight falling through tracery set into the ceiling.
    MoonGrate,
    /// A slit of cold night sky in the wall.
    ColdWindow,
    /// A spectral flame hovering before a wall.
    GhostLight,
    /// A glowing crystal on a small shelf.
    Crystal,
}

/// How a kind of fixture is fixed in its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mounting {
    Wall,
    Corner,
    Floor,
    Ceiling,
}

impl Kind {
    fn mounting(self) -> Mounting {
        match self {
            Kind::WallTorch
            | Kind::Candles
            | Kind::ColdWindow
            | Kind::GhostLight
            | Kind::Crystal => Mounting::Wall,
            Kind::Brazier => Mounting::Corner,
            Kind::LavaVent => Mounting::Floor,
            Kind::CeilingLantern | Kind::MoonGrate => Mounting::Ceiling,
        }
    }

    /// Whether it stands up from the floor, and so must keep out of the
    /// lane you walk down. (A lava vent is flat: you walk over it.)
    pub fn stands_on_floor(self) -> bool {
        self == Kind::Brazier
    }

    /// How its light moves.
    pub fn motion(self) -> Motion {
        match self {
            Kind::WallTorch | Kind::Candles | Kind::Brazier | Kind::CeilingLantern => {
                Motion::Flicker
            }
            Kind::LavaVent | Kind::GhostLight | Kind::Crystal => Motion::Breath,
            Kind::MoonGrate | Kind::ColdWindow => Motion::Steady,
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
    /// A light where a long straight sightline ends.
    Focal,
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

/// A spot light's cone: it shines straight down, at full strength inside
/// `inner` and fading out to `outer` (half-angles, in radians).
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
    /// A spot shining down; `None` is a point light.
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

    /// The fixture's heart, in world units: where its flame burns, its
    /// crystal stands or its glow is brightest.
    pub fn anchor(&self) -> Vec3 {
        let c = cell_center(self.cell);
        match self.mount {
            Mount::Wall(dir) => {
                let f = grid_dir(dir);
                match self.kind {
                    Kind::ColdWindow => c + f * (0.5 - DECAL_OFFSET) + Vec3::Y * at::WINDOW_MIDDLE,
                    Kind::GhostLight => c + f * (0.5 - at::WISP_OUT) + Vec3::Y * at::WISP_HEIGHT,
                    Kind::Crystal => {
                        c + f * (0.5 - at::SHELF_DEPTH * 0.5)
                            + Vec3::Y * (at::SHELF_TOP + at::CRYSTAL_HEIGHT * 0.5)
                    }
                    // A sconce: just above its cup, a little off the wall.
                    _ => sconce_foot(c, f) + Vec3::Y * SCONCE_SIZE.y * 0.88 - f * 0.05,
                }
            }
            Mount::Corner(dir) => corner_spot(c, dir) + Vec3::Y * (at::BRAZIER_HEIGHT + 0.07),
            Mount::Floor => c + Vec3::Y * DECAL_OFFSET,
            Mount::Ceiling => match self.kind {
                Kind::MoonGrate => c + Vec3::Y * (level::WALL_HEIGHT - DECAL_OFFSET),
                _ => c + Vec3::Y * (at::LANTERN_BOTTOM + at::LANTERN_TOP) * 0.5,
            },
        }
    }

    /// Where its light is, in world units.
    pub fn light_at(&self) -> Vec3 {
        let c = cell_center(self.cell);
        match self.mount {
            Mount::Wall(dir) => {
                let f = grid_dir(dir);
                let out = match self.kind {
                    Kind::ColdWindow => at::WINDOW_STANDOFF,
                    Kind::GhostLight => 0.05,
                    // A crystal sits back on its shelf; its light stands
                    // as far off the wall as a torch's.
                    Kind::Crystal => at::TORCH_STANDOFF + at::SHELF_DEPTH * 0.5 + 0.01,
                    _ => at::TORCH_STANDOFF,
                };
                self.anchor() - f * out
            }
            Mount::Corner(dir) => {
                c + (grid_dir(dir) + grid_dir(dir.right())) * at::BRAZIER_LIGHT_INSET
                    + Vec3::Y * at::BRAZIER_LIGHT
            }
            Mount::Floor => c + Vec3::Y * at::VENT_LIGHT,
            Mount::Ceiling => match self.kind {
                Kind::MoonGrate => c + Vec3::Y * at::GRATE_LIGHT,
                _ => c + Vec3::Y * at::LANTERN_TOP,
            },
        }
    }
}

/// Where a sconce's foot is on the wall that lies along `f` from the cell
/// centre `c` (a hair in front of the wall, so it never flickers).
pub fn sconce_foot(c: Vec3, f: Vec3) -> Vec3 {
    c + f * (0.5 - DECAL_OFFSET * 2.0) + Vec3::Y * SCONCE_BOTTOM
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

/// A stage's lights: its key, its focal light, and its fill (if any, and
/// how many at most).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motif {
    pub key: Spec,
    pub focal: Spec,
    pub fill: Option<Spec>,
    pub max_fill: usize,
}

/// Candle flame, as the crypt's niches and the haunted halls' candelabra
/// burn it.
pub const CANDLE: Color = Color::srgb(1.0, 0.72, 0.42);
/// The cold of a night sky, through the fallen keep's windows...
pub const WINDOW_SKY: Color = Color::srgb(0.6, 0.75, 1.0);
/// ...and the moon over the haunted halls.
pub const MOON: Color = Color::srgb(0.72, 0.84, 1.0);
/// A lantern's cone: a wide pool on the floor below it.
const LANTERN_CONE: Cone = Cone {
    outer: 0.95,
    inner: 0.45,
};
/// Moonlight falls in a narrower shaft.
const MOON_CONE: Cone = Cone {
    outer: 0.5,
    inner: 0.2,
};

/// Each stage's lights. A key in warm firelight (cold moonlight in the
/// haunted halls), with one rare accent of the other temperature: a teal
/// ghost light in the crypt, a green shrine crystal in the catacombs, a cold
/// crystal among the tombs' gold, ice-cyan crystals in the ember deep, warm
/// candles in the haunted halls, a cold window in the fallen keep. The fill
/// burns in the place's torch colour, or not at all. Lumens are at the
/// source; every light burns `HAZE_GAIN` times brighter.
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
    use Kind::*;
    match theme {
        Theme::Crypt => Motif {
            key: spec(Candles, CANDLE, 3000.0, 2.4, None),
            focal: spec(GhostLight, Color::srgb(0.31, 0.82, 0.69), 2000.0, 2.2, None),
            fill: Some(torch(4500.0, 3.0)),
            max_fill: MAX_LIGHTS,
        },
        Theme::Catacombs => Motif {
            key: spec(
                CeilingLantern,
                Color::srgb(1.0, 0.79, 0.47),
                8000.0,
                2.0,
                Some(LANTERN_CONE),
            ),
            focal: spec(Crystal, Color::srgb(0.55, 1.0, 0.5), 3000.0, 2.4, None),
            fill: Some(torch(5000.0, 3.0)),
            max_fill: MAX_LIGHTS,
        },
        Theme::Tombs => Motif {
            key: spec(Brazier, Color::srgb(1.0, 0.62, 0.25), 7000.0, 2.6, None),
            focal: spec(Crystal, Color::srgb(0.62, 0.8, 1.0), 3000.0, 2.4, None),
            fill: Some(torch(5000.0, 3.0)),
            max_fill: MAX_LIGHTS,
        },
        Theme::EmberDeep => Motif {
            key: spec(LavaVent, Color::srgb(1.0, 0.35, 0.08), 6000.0, 2.2, None),
            focal: spec(Crystal, Color::srgb(0.55, 0.95, 1.0), 3000.0, 2.2, None),
            fill: Some(torch(5000.0, 3.0)),
            max_fill: 2,
        },
        Theme::Haunted => Motif {
            key: spec(MoonGrate, MOON, 7000.0, 2.0, Some(MOON_CONE)),
            focal: spec(Candles, CANDLE, 3000.0, 2.4, None),
            fill: None,
            max_fill: 0,
        },
        Theme::FallenKeep => {
            let lantern = spec(CeilingLantern, CANDLE, 8000.0, 2.0, Some(LANTERN_CONE));
            Motif {
                key: lantern,
                focal: spec(ColdWindow, WINDOW_SKY, 4000.0, 2.4, None),
                // Lanterns down the corridors, at least SPACING apart: bands
                // of light and dark.
                fill: Some(lantern),
                max_fill: MAX_LIGHTS,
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

/// How many walkable cells line up straight back from `cell`, away from its
/// wall toward `dir`, `cell` included.
fn run(map: &Map, cell: GridPos, dir: Facing) -> i32 {
    let (mut p, mut n) = (cell, 0);
    while map.is_walkable(p) && n < map.width().max(map.height()) {
        n += 1;
        p = p + dir.back();
    }
    n
}

/// Every wall face a fixture may hang on: not the arch the stairs lead
/// under, and never a carved panel.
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
                run: run(map, p, dir),
                mid_wall: level::mid_wall(map, p, dir),
                torch_roll: level::torch_roll(seed, p, dir),
                torch: face.torch,
                tie: level::roll(seed, p, SALT_FACE + dir as u64),
            });
        }
    }
    faces
}

/// Where you arrive on a floor, and the ways your first view may look (the
/// longest lines from there; more than one when they tie).
struct Arrival {
    start: GridPos,
    looks: Vec<Facing>,
}

impl Arrival {
    fn new(map: &Map, start: GridPos) -> Arrival {
        Arrival {
            start,
            looks: first_view_ends(map, start)
                .into_iter()
                .map(|(_, d)| d)
                .collect(),
        }
    }

    /// How many cells ahead of you `c` lies in the first view: straight
    /// ahead, or off to the side by no more than half as far (the view is
    /// 75 degrees wide).
    fn ahead(&self, c: GridPos) -> Option<i32> {
        self.looks
            .iter()
            .filter_map(|&look| {
                let ((fx, fy), (rx, ry)) = (look.delta(), look.right().delta());
                let (vx, vy) = (c.x - self.start.x, c.y - self.start.y);
                let along = vx * fx + vy * fy;
                let side = (vx * rx + vy * ry).abs();
                (along >= 1 && side <= (along + 1) / 2).then_some(along)
            })
            .min()
    }

    /// Whether `c` is too close to the start for a fixture: beside you, or
    /// near you anywhere but straight ahead.
    fn too_close(&self, c: GridPos) -> bool {
        let (vx, vy) = (c.x - self.start.x, c.y - self.start.y);
        let straight_ahead = self.looks.iter().any(|&look| {
            let (fx, fy) = look.delta();
            // Along the look (ahead of you), and not off to either side.
            vx * fx + vy * fy > 0 && vx * fy == vy * fx
        });
        let clearance = if straight_ahead {
            AHEAD_CLEARANCE
        } else {
            START_CLEARANCE
        };
        c.manhattan(self.start) <= clearance
    }
}

/// The fixtures placed so far, and the rules every new one must meet.
struct Rig<'a> {
    map: &'a Map,
    stairs: GridPos,
    arrival: &'a Arrival,
    placed: Vec<Fixture>,
}

impl Rig<'_> {
    /// Place `spec` at `cell` and `mount` if there is room for another
    /// light, nothing stands within `SPACING`, it keeps out of the stairs
    /// (unless on a wall) and away from the start, and leak control leaves
    /// it enough reach. Returns whether it was placed.
    fn place(&mut self, role: Role, spec: &Spec, cell: GridPos, mount: Mount) -> bool {
        if !self.map.is_walkable(cell)
            || self.placed.len() >= MAX_LIGHTS
            || self.placed.iter().any(|f| f.cell.manhattan(cell) < SPACING)
            || (cell == self.stairs && !over_stairs(spec.kind, mount))
            || self.arrival.too_close(cell)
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
                lumens: spec.lumens * HAZE_GAIN,
                range: spec.range,
                cone: spec.cone,
                recolour: spec.kind == Kind::WallTorch,
            },
        };
        let range = leak_range(self.map, cell, fixture.light_at(), spec.range);
        if range < MIN_RANGE {
            return false;
        }
        fixture.light.range = range;
        self.placed.push(fixture);
        true
    }
}

/// Whether a fixture may stand in the stairs' cell, whose floor is a pit of
/// steps: on its walls, or a lantern hanging over it, but nothing on the
/// floor and no moonbeam (it would end in mid-air above the steps).
fn over_stairs(kind: Kind, mount: Mount) -> bool {
    matches!(mount, Mount::Wall(_)) || kind == Kind::CeilingLantern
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

/// The ends of the longest straight lines from `start` (more than one when
/// they tie): the cell each stops in, and the way it runs. The first view
/// of a floor looks down one of them. Lines too short to be a sightline are
/// left out.
pub fn first_view_ends(map: &Map, start: GridPos) -> Vec<(GridPos, Facing)> {
    let reach = |dir: Facing| {
        let (mut p, mut n) = (start, 0);
        while map.is_walkable(p + dir) && n < map.width().max(map.height()) {
            p = p + dir;
            n += 1;
        }
        (n, p)
    };
    let lines = Facing::ALL.map(|dir| (reach(dir), dir));
    let longest = lines.iter().map(|((n, _), _)| *n).max().unwrap_or(0);
    lines
        .into_iter()
        .filter(|((n, _), _)| *n == longest && n + 1 >= FOCAL_RUN)
        .map(|((_, end), dir)| (end, dir))
        .collect()
}

/// Plan the rig of a stage floor: its map, its stairs (the cell and the way
/// down, whose arch takes no fixture), its start, the floor's dressing seed
/// and its stage. In order: the stage's focal fixture where the first view
/// ends and another beside the way down, at most one key per room, more
/// focal fixtures (`MAX_FOCAL` in all) on the walls that end the longest
/// sightlines, then the fill (down the first view first), until
/// `MAX_LIGHTS`.
pub fn plan(
    map: &Map,
    stairs: GridPos,
    stairs_dir: Facing,
    start: GridPos,
    seed: u64,
    theme: Theme,
) -> Vec<Fixture> {
    let dressing = Dressing::for_theme(theme);
    let motif = motif(theme);
    let rooms = rooms(map);
    let mut room_of = vec![None; (map.width() * map.height()) as usize];
    for (i, room) in rooms.iter().enumerate() {
        for &p in room {
            room_of[map.index(p)] = Some(i);
        }
    }
    let room_at = |p: GridPos| map.in_bounds(p).then(|| room_of[map.index(p)]).flatten();
    let faces = wall_faces(map, (stairs, stairs_dir), seed, &dressing);
    let arrival = Arrival::new(map, start);
    let mut rig = Rig {
        map,
        stairs,
        arrival: &arrival,
        placed: Vec::new(),
    };

    // The first view ends on a light: on the wall that stops the line, or
    // failing that (the arch, or rock too thin to keep the light in) on a
    // wall beside it. Should that wall carry a carved panel, the panel
    // gives way (`level.rs`).
    let mut focal = 0;
    for (end, dir) in first_view_ends(map, start) {
        for side in [dir, dir.left(), dir.right()] {
            if focal < MAX_FOCAL
                && !map.is_walkable(end + side)
                && (end, side) != (stairs, stairs_dir)
                && rig.place(Role::Focal, &motif.focal, end, Mount::Wall(side))
            {
                focal += 1;
                break;
            }
        }
    }

    // The way down is lit too, so it reads as a door at the end of its
    // approach: by the stage's own fill (warm, so the accent stays rare) on
    // the stairs' side walls or those of the cell before them, or hanging
    // over that cell; where a stage has no fill, by its focal light.
    let mut fill_placed = 0;
    let (way_down, role) = match motif.fill {
        Some(fill) => (fill, Role::Fill),
        None => (motif.focal, Role::Focal),
    };
    let before = stairs + stairs_dir.back();
    let beside = [stairs_dir.left(), stairs_dir.right()];
    let spots: Vec<(GridPos, Mount)> = match way_down.kind.mounting() {
        Mounting::Wall => [stairs, before]
            .into_iter()
            .flat_map(|cell| beside.map(|side| (cell, side)))
            .filter(|&(cell, side)| !map.is_walkable(cell + side))
            .map(|(cell, side)| (cell, Mount::Wall(side)))
            .collect(),
        _ => vec![(stairs, Mount::Ceiling), (before, Mount::Ceiling)],
    };
    let room_left = match role {
        Role::Fill => fill_placed < motif.max_fill,
        _ => focal < MAX_FOCAL,
    };
    if room_left {
        for (cell, mount) in spots {
            if rig.place(role, &way_down, cell, mount) {
                match role {
                    Role::Fill => fill_placed += 1,
                    _ => focal += 1,
                }
                break;
            }
        }
    }

    for (i, room) in rooms.iter().enumerate() {
        let in_room = |p: GridPos| room_at(p) == Some(i);
        let mut spots = key_spots(map, room, in_room, &faces, stairs, seed, motif.key.kind);
        // The room you arrive in lights the view ahead of you: its key goes
        // in front of you if it can, nearest first, so the floor ahead holds
        // a pool.
        if in_room(start) {
            spots.sort_by_key(|&(cell, _)| arrival.ahead(cell).unwrap_or(i32::MAX));
        }
        for (cell, mount) in spots {
            if rig.place(Role::Key, &motif.key, cell, mount) {
                break;
            }
        }
    }

    let mut ranked: Vec<&WallFace> = faces.iter().filter(|f| f.run >= FOCAL_RUN).collect();
    ranked.sort_by(|a, b| by_prominence(a, b));
    for face in ranked {
        if focal == MAX_FOCAL {
            break;
        }
        if rig.place(Role::Focal, &motif.focal, face.cell, Mount::Wall(face.dir)) {
            focal += 1;
        }
    }

    if let Some(fill) = motif.fill {
        // Where the fill could go, luckiest first: on a wall, the dressing's
        // own torch candidates; hanging, every corridor cell by the luck of
        // its luckiest wall, so lanterns band the corridors evenly (no closer
        // than SPACING) rather than only where a torch might have hung.
        let mut spots: Vec<(f32, GridPos, Mount)> = match fill.kind.mounting() {
            Mounting::Wall => faces
                .iter()
                .filter_map(|f| f.torch.map(|t| (t, f.cell, Mount::Wall(f.dir))))
                .collect(),
            _ => map
                .positions()
                .filter(|&p| map.is_walkable(p) && room_at(p).is_none())
                .filter_map(|p| {
                    Facing::ALL
                        .into_iter()
                        .filter(|&d| !map.is_walkable(p + d))
                        .map(|d| level::torch_roll(seed, p, d))
                        .min_by(f32::total_cmp)
                        .map(|luck| (luck, p, Mount::Ceiling))
                })
                .collect(),
        };
        let order = |m: Mount| match m {
            Mount::Wall(d) => d as u8,
            _ => 4,
        };
        spots.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then((a.1.y, a.1.x, order(a.2)).cmp(&(b.1.y, b.1.x, order(b.2))))
        });
        // But first down the first view, nearest first, so the line you see
        // as you arrive runs through pools and dark to the light at its end:
        // on its side walls (the luckier first), or hanging over it.
        let mut first: Vec<(GridPos, Mount)> = Vec::new();
        for (end, dir) in first_view_ends(map, start) {
            let mut p = start;
            while p != end {
                p = p + dir;
                match fill.kind.mounting() {
                    Mounting::Wall => {
                        let mut sides: Vec<&WallFace> = faces
                            .iter()
                            .filter(|f| {
                                f.cell == p && (f.dir == dir.left() || f.dir == dir.right())
                            })
                            .collect();
                        sides.sort_by(|a, b| a.torch_roll.total_cmp(&b.torch_roll));
                        first.extend(sides.iter().map(|f| (p, Mount::Wall(f.dir))));
                    }
                    _ if room_at(p).is_none() => first.push((p, Mount::Ceiling)),
                    _ => {}
                }
            }
        }
        let spots = first
            .into_iter()
            .chain(spots.into_iter().map(|(_, cell, mount)| (cell, mount)));
        let mut placed = fill_placed;
        for (cell, mount) in spots {
            if placed == motif.max_fill {
                break;
            }
            if rig.place(Role::Fill, &fill, cell, mount) {
                placed += 1;
            }
        }
    }
    rig.placed
}

/// How many of a rig's fixtures play each role: (keys, focal, fill).
pub fn census(rig: &[Fixture]) -> (usize, usize, usize) {
    let count = |role| rig.iter().filter(|f| f.role == role).count();
    (count(Role::Key), count(Role::Focal), count(Role::Fill))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::dungeon::GenParams;
    use zrpg_core::rng::mix64;
    use zrpg_core::{Floor, Tile};

    /// Run seeds, and depths whose floors are the first of the six stages
    /// in turn (with the dream interludes): every stage, every run.
    const SEEDS: u64 = 200;
    const DEPTHS: [u32; 6] = [3, 8, 13, 18, 23, 28];

    /// The rig the game plans for a floor.
    fn rig_of(run: u64, depth: u32, floor: &Floor) -> Vec<Fixture> {
        let theme = floor.stage.expect("a generated floor has a stage").theme;
        let seed = mix64(run ^ mix64(depth as u64));
        plan(
            &floor.map,
            floor.stairs,
            floor.stairs_dir,
            floor.start,
            seed,
            theme,
        )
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
                        a.cell.manhattan(b.cell) >= SPACING,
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
            assert!(rig.iter().filter(|f| f.role == Role::Focal).count() <= MAX_FOCAL);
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
                assert!(f.light.range >= MIN_RANGE);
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
                        assert!(
                            !(f.cell == floor.stairs && dir == floor.stairs_dir),
                            "{at}: a fixture on the stairs' arch"
                        );
                    }
                    Mount::Corner(dir) => assert!(
                        !map.is_walkable(f.cell + dir) && !map.is_walkable(f.cell + dir.right()),
                        "{at}: {f:?} not in a corner"
                    ),
                    Mount::Floor | Mount::Ceiling => {}
                }
                // Over the stairs' pit of steps: only a hanging lantern.
                if map.get(f.cell) == Tile::StairsDown {
                    assert!(over_stairs(f.kind, f.mount), "{at}: {f:?} over the stairs");
                    assert!(matches!(f.mount, Mount::Wall(_)) || f.kind == Kind::CeilingLantern);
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

    /// The first view of a floor looks down its longest straight line (the
    /// game turns you that way at the start): a light waits at the end of
    /// it, on the far wall or in the last cell.
    #[test]
    fn first_views_end_on_a_light() {
        let (mut lit, mut views) = (0, 0);
        for (_, _, floor, rig) in floors() {
            let (map, dir) = (&floor.map, floor.start_facing);
            let mut end = floor.start;
            while map.is_walkable(end + dir) {
                end = end + dir;
            }
            if end.manhattan(floor.start) + 1 < FOCAL_RUN {
                continue;
            }
            views += 1;
            if rig.iter().any(|f| f.cell == end) {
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
            let looks: Vec<Facing> = first_view_ends(&floor.map, floor.start)
                .into_iter()
                .map(|(_, d)| d)
                .collect();
            for f in &rig {
                let m = f.cell.manhattan(floor.start);
                // Never in your cell or beside it; two cells off only when
                // straight ahead.
                let ahead = looks.iter().any(|&d| floor.start + d + d == f.cell);
                assert!(
                    m > START_CLEARANCE || (m > AHEAD_CLEARANCE && ahead),
                    "run {run} depth {depth}: {f:?} beside the start"
                );
            }
        }
    }
}
