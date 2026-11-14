//! Props in the six dungeon stages: what stands where on a stage floor.
//!
//! [`plan`] is pure, like the light rig's and the bays': the same floor,
//! seed and stage always give the same props. Its rolls use salts from 200
//! to 259. `level.rs` runs it when it builds a stage floor and hands what
//! it planned to the prop kit (`prop_view::Orders`).
//!
//! The props hang on the light rig and are staged from the way you walk
//! (the shortest way from the start to the stairs), not scattered:
//!
//! - one **signature** arrangement a floor, at one of its lights (each
//!   stage its own: an offering by a brazier, a bier by candles, a far
//!   glow of fungus, a parlour under the moon, a store under a lantern,
//!   teeth of basalt round a lava vent), where a cell of your way, facing
//!   the way you walk, has its chief piece in frame, left of the middle
//!   (a wide piece along a wall: face on), and out of the first view if
//!   another light will do;
//! - one lived-in **vignette** half way along your way, in the light;
//! - **rows**: dark shapes either side of a straight line that ends on a
//!   light (the line you arrive facing, and the longest your way runs
//!   down), a cell before the light, so they stand against it;
//! - one dark hanger near the **start**, between you and the first light,
//!   where no row frames that view already;
//! - a few **loose** things on the floors and walls, away from all of
//!   those.
//!
//! Every piece stands at an anchor ([`Spot`]) that keeps it out of the
//! lane you walk down, out of your face and clear of a creature ahead of
//! you ([`upright_clear`]), off whatever the rig, the bays and the
//! dressing took ([`Taken`]), and each floor and each view holds only so
//! many: a typical floor has about ten pieces. A two by two room holds
//! the signature or nothing, and of the rooms the arrangements leave bare
//! one in three takes no loose thing either. What is dark is drawn in the
//! kit's dark class and stands against a light: the rows and the start's
//! hanger always have one beyond them, and the dark pieces of a signature
//! stand in its own light's pool.
//!
//! `ZRPG_PROPS=0` leaves every floor bare, for a picture of the place
//! before its props.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use bevy::prelude::*;
use zrpg_core::{Facing, Floor, GridPos, Map, Theme, Tile};

use crate::depth::{self, Bays, Bounds};
use crate::level;
use crate::prop_view::{self, Class, Form, Kind, Order, PropArt};
use crate::rig::{self, Fixture, Mount};
use crate::view::{EYE_BACK, EYE_HEIGHT};

/// No point of an upright prop comes nearer than this to the middle of a
/// cell you can stand in, nor to your eye while it is in view.
pub const EYE_CLEAR: f32 = 0.34;
/// A piece on a vertex (the corner four open cells share) may come this
/// near the middle line of a lane: under a pixel over the edge of a
/// creature two cells off.
pub const VERTEX_LANE: f32 = 0.19;
/// Every upright prop keeps this clear of the walls, however it turns.
pub const WALL_GAP: f32 = 0.01;
/// A piece at the foot of a wall stands this far out from it; a decal on
/// a wall this far.
pub const FOOT_OUT: f32 = 0.10;
pub const DECAL_OUT: f32 = 0.012;
/// The widest piece each anchor takes.
pub const VERTEX_MOST: f32 = 0.62;
pub const CORNER_CARD_MOST: f32 = 0.35;
pub const CORNER_FLAT_MOST: f32 = 0.6;
pub const FOOT_MOST: f32 = 0.8;
pub const SIDE_HANG_MOST: f32 = 0.24;
/// A piece this wide or wider at a wall's foot stands only on a wall that
/// ends a view or faces the way into its room, in the middle of one face,
/// and turns this far toward you either way.
pub const WIDE: f32 = 0.6;
pub const WIDE_SWING: f32 = 12.0 * PI / 180.0;
/// A smaller piece at a wall's foot turns as far as the first of these
/// that keeps its ends off the wall and out of the lane (the last: not
/// at all).
pub const FOOT_SWINGS: [f32; 5] = [
    45.0 * PI / 180.0,
    30.0 * PI / 180.0,
    20.0 * PI / 180.0,
    WIDE_SWING,
    0.0,
];
/// A corner piece turns this far either way from the corner's diagonal.
pub const CORNER_SWING: f32 = FRAC_PI_4;
/// A wall decal keeps between these heights.
pub const DECAL_LOW: f32 = 0.12;
pub const DECAL_HIGH: f32 = 0.88;
/// A standing piece no taller than this may stand under a sconce.
pub const UNDER_SCONCE: f32 = 0.37;
/// No point of a floor decal lies this near a cell's middle.
pub const FLOOR_CLEAR: f32 = 0.13;
/// A view reaches this far, and half this wide (the frame's half-angle).
pub const SEES_FAR: f32 = 5.0;
pub const HALF_FRAME: f32 = 37.6 * PI / 180.0;
/// The signature's chief piece is seen within this many cells, between
/// these bearings (left of the middle, or in it).
pub const HERO_FAR: f32 = 3.0;
pub const HERO_LEFT: f32 = -30.0 * PI / 180.0;
pub const HERO_RIGHT: f32 = 8.0 * PI / 180.0;
/// A view chosen to show a piece has all of it within this bearing: well
/// inside the frame.
pub const VIEW_WITHIN: f32 = 32.0 * PI / 180.0;
/// A creature is this wide and this tall, and is looked at from up to
/// this far: nothing upright stands between your eye and it.
pub const CREATURE_HALF: f32 = 0.3;
pub const CREATURE_TALL: f32 = 0.95;
pub const CREATURE_FAR: f32 = 2.75;

/// The most a floor holds: standing, hanging, on its walls, on its floor,
/// with a halo, and in all.
pub const MAX_STANDING: usize = 12;
pub const MAX_HANGING: usize = 6;
pub const MAX_WALL: usize = 5;
pub const MAX_FLOOR: usize = 6;
pub const MAX_HALOS: usize = 4;
pub const MAX_PIECES: usize = 30;
/// The most uprights a signature holds, and loose things a floor.
pub const MAX_SIGNATURE_UPRIGHT: usize = 3;
pub const MAX_LOOSE: usize = 3;
/// The haunted halls hold at most this many red pieces.
pub const MAX_RED: usize = 3;
/// One arrangement stands at least this far from the next, in cells.
pub const GROUPS_APART: f32 = 3.0;
/// The most any one view holds: standing and hanging pieces, from so many
/// arrangements.
pub const VIEW_MOST: usize = 7;
pub const VIEW_GROUPS: usize = 3;
/// A room is left empty with this chance.
const EMPTY_ROOM: f32 = 1.0 / 3.0;
/// A light lights what is within this share of its reach.
const LIT_WITHIN: f32 = 0.85;

const SALT_NAME: u64 = 200;
const SALT_EMPTY: u64 = 210;
const SALT_LOOSE: u64 = 220;
const SALT_MIRROR: u64 = 230;
const SALT_TURN: u64 = 231;

/// The arrangements' numbers (`Order::group`); loose things count on from
/// [`GROUP_LOOSE`], one each.
pub const GROUP_SIGNATURE: u8 = 1;
pub const GROUP_START: u8 = 2;
pub const GROUP_ROW: u8 = 3;
pub const GROUP_VIGNETTE: u8 = 5;
pub const GROUP_LOOSE: u8 = 6;

pub struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Props>();
    }
}

/// Whether props are shown: `ZRPG_PROPS=0` leaves every stage floor bare,
/// for captures of the place without them.
pub fn shown() -> bool {
    !std::env::var("ZRPG_PROPS").is_ok_and(|v| v == "0")
}

/// What the dressing, the rig and the way down put where on a stage floor
/// (`level.rs` notes it as it builds them): props keep off all of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taken {
    /// Wall faces that are not plain wall: a carved panel or the stage's
    /// structure surface, vines, the arch over the way down.
    pub dressed: Vec<(GridPos, Facing)>,
    /// Wall faces that hold a light: a sconce, a window, a shelf, a ghost
    /// light.
    pub lights: Vec<(GridPos, Facing)>,
    /// Ferns: the cell, the wall each stands against, and where.
    pub ferns: Vec<(GridPos, Facing, Vec3)>,
    /// Cells with something set into their floor: a panel, a lava vent.
    pub floors: Vec<GridPos>,
    /// Cells with a lantern or a grate in their ceiling.
    pub ceilings: Vec<GridPos>,
    /// Corners a brazier stands in (as `rig::Mount::Corner`).
    pub corners: Vec<(GridPos, Facing)>,
    /// The stairs' cell and the cell before it.
    pub cells: Vec<GridPos>,
}

/// Where a prop stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spot {
    /// On the corner four open cells of one room share: a card free to
    /// turn, standing or hanging, up to [`VERTEX_MOST`] wide.
    Vertex,
    /// In a corner between two walls: a card up to [`CORNER_CARD_MOST`]
    /// wide that turns [`CORNER_SWING`] either way from the diagonal, or
    /// a flat across the corner up to [`CORNER_FLAT_MOST`].
    Corner,
    /// At the foot of a wall, [`FOOT_OUT`] out from it.
    Foot,
    /// Flat on a wall.
    Face,
    /// In an upper corner of a wall where another wall meets it (a
    /// cobweb).
    Web,
    /// From the ceiling beside the lane, on the edge between two cells,
    /// by the wall: pieces up to [`SIDE_HANG_MOST`] wide.
    Hang,
    /// Flat on the floor: at a wall's foot or about a vertex.
    Floor,
}

/// What a prop is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Signature,
    Start,
    Row,
    Vignette,
    Loose,
}

/// The ground a prop covers, for keeping props apart.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    /// A card that turns, or a decal on the floor: a disc.
    Disc(Vec2, f32),
    /// A flat, from end to end.
    Bar(Vec2, Vec2),
}

/// Which anchor a prop took: no two take the same.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Vertex(i32, i32),
    Corner(GridPos, Facing),
    Foot(GridPos, Facing, i8),
    Face(GridPos, Facing),
    Web(GridPos, Facing, bool),
    Hang(Vec2),
    Floor(Vec2),
}

/// One planned prop.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub order: Order,
    pub spot: Spot,
    pub role: Role,
    /// The cell it stands in or against (a vertex piece: one of its four).
    pub cell: GridPos,
    /// The wall it stands against or lies on (a corner piece: the first
    /// of its two, as `rig::Mount::Corner`).
    pub wall: Option<Facing>,
    /// The signature's chief piece.
    pub hero: bool,
    /// Which pair of its row it is in: 0 the one by the light, 1 nearer.
    pub pair: u8,
    /// Its art's kind and size (width and height; a floor piece's depth).
    pub kind: Kind,
    pub size: Vec2,
    shape: Shape,
    key: Key,
}

impl Piece {
    /// Where it is, across the ground (x and z).
    pub fn at(&self) -> Vec2 {
        Vec2::new(self.order.at.x, self.order.at.z)
    }

    /// Whether it stands up in the room: on the ground or from the
    /// ceiling, not flat on a wall or the floor.
    pub fn upright(&self) -> bool {
        self.order.form != Form::Decal
    }

    /// Whether it hangs.
    pub fn hangs(&self) -> bool {
        self.upright() && self.order.hang
    }

    /// How far it may turn either way from home.
    pub fn swing(&self) -> f32 {
        match self.order.form {
            Form::Card { swing } => swing,
            Form::Flat | Form::Decal => 0.0,
        }
    }
}

/// A view worth a picture: where to stand, and which way to look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub name: &'static str,
    pub at: GridPos,
    pub facing: Facing,
}

/// The fullest view of a floor: how many standing and hanging pieces of
/// how many arrangements, and from where.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fullest {
    pub standing: usize,
    pub hanging: usize,
    pub groups: usize,
    pub at: GridPos,
    pub facing: Facing,
}

/// The props of the stage floor shown (none anywhere else).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Props {
    pub pieces: Vec<Piece>,
    /// The signature seen from your way (`"signature"`), a row from its
    /// line's start (`"row"`), the vignette from your way (`"vignette"`):
    /// each only where the floor has one.
    pub views: Vec<Shot>,
    /// Whether the signature's chief piece is seen from your way.
    pub signature_seen: bool,
    /// The lines the rows stand along: where each starts, the way it
    /// runs, and its arrangement's number.
    pub rows: Vec<(GridPos, Facing, u8)>,
    pub fullest: Fullest,
}

impl Props {
    /// What the prop kit is to draw.
    pub fn orders(&self) -> Vec<Order> {
        self.pieces.iter().map(|p| p.order.clone()).collect()
    }

    /// The view called `name`.
    pub fn view(&self, name: &str) -> Option<Shot> {
        self.views.iter().copied().find(|v| v.name == name)
    }

    /// The pieces of `role`.
    pub fn of(&self, role: Role) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(move |p| p.role == role)
    }

    /// A line for the log: how many of what, and the fullest view.
    pub fn census(&self) -> String {
        let count = |f: &dyn Fn(&Piece) -> bool| self.pieces.iter().filter(|p| f(p)).count();
        let role = |r: Role| count(&|p| p.role == r);
        format!(
            "{} pieces ({} standing, {} hanging, {} on walls, {} on the floor): signature {}{}, \
             start {}, rows {}, vignette {}, loose {}; fullest view {} standing and {} hanging \
             of {} groups from {:?} facing {:?}",
            self.pieces.len(),
            count(&|p| p.upright() && !p.hangs()),
            count(&|p| p.hangs()),
            count(&|p| matches!(p.spot, Spot::Face | Spot::Web)),
            count(&|p| p.spot == Spot::Floor),
            role(Role::Signature),
            if self.signature_seen { " (seen)" } else { "" },
            role(Role::Start),
            role(Role::Row),
            role(Role::Vignette),
            role(Role::Loose),
            self.fullest.standing,
            self.fullest.hanging,
            self.fullest.groups,
            self.fullest.at,
            self.fullest.facing,
        )
    }
}

// ---------------------------------------------------------------------
// The cast.

/// What a part of an arrangement keeps near.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Near {
    /// The arrangement's chief piece.
    Hero,
    /// The light the arrangement is set at.
    Host,
}

/// One part of an arrangement: the art it may be (one is picked by roll,
/// the others stand in where it will not fit), and the anchors it may
/// take, best first.
#[derive(Clone, Copy, Debug)]
struct Part {
    names: &'static [&'static str],
    spots: &'static [Spot],
    near: Near,
    /// Its names are tried as listed: the first wherever it fits.
    listed: bool,
    /// Dark, as a shape before the light.
    frame: bool,
    /// It hangs aside: on no corner of a cell of your way, nor of a cell
    /// straight in from a way into its room.
    aside: bool,
    halo: Option<(f32, Color)>,
    glow: f32,
}

const fn part(names: &'static [&'static str], spots: &'static [Spot]) -> Part {
    Part {
        names,
        spots,
        near: Near::Hero,
        listed: false,
        frame: false,
        aside: false,
        halo: None,
        glow: 0.0,
    }
}

impl Part {
    const fn by_host(self) -> Part {
        Part {
            near: Near::Host,
            ..self
        }
    }

    const fn listed(self) -> Part {
        Part {
            listed: true,
            ..self
        }
    }

    const fn aside(self) -> Part {
        Part {
            aside: true,
            ..self
        }
    }

    const fn frame(self) -> Part {
        Part {
            frame: true,
            ..self
        }
    }

    const fn halo(self, radius: f32, color: Color) -> Part {
        Part {
            halo: Some((radius, color)),
            ..self
        }
    }

    const fn glow(self, glow: f32) -> Part {
        Part { glow, ..self }
    }
}

/// A stage's props: its sheet, the light its signature is set at and the
/// signature's parts (the chief piece first), what its rows are made of
/// (on vertices, left then right; hanging by a wall; and, where neither
/// will do, on the walls), what hangs near the start, its vignette (the
/// chief piece first) and its loose things.
struct Cast {
    place: &'static str,
    host: (rig::Kind, rig::Role),
    signature: &'static [Part],
    row_vertex: &'static [&'static str],
    row_side: &'static [&'static str],
    row_face: Option<&'static str>,
    start: Part,
    vignette: &'static [Part],
    loose: &'static [Part],
}

/// A row's piece: dark, whatever it is.
const DARK: Part = part(&[], &[]).frame();

use Spot::{Corner, Face, Foot, Hang, Vertex, Web};
const FLOOR: Spot = Spot::Floor;

/// The fungus glows the green of the catacombs' shrine crystal; this
/// strongly, with a halo of that colour.
const FUNGUS: Color = Color::srgb(0.55, 1.0, 0.5);
const FUNGUS_GLOW: f32 = 2.5;
/// Lava in a seam of the ember deep's floor glows this strongly; under
/// the kettle, at about a third of it.
const SEAM_GLOW: f32 = 6.0;
const KETTLE_GLOW: f32 = 1.8;

const TOMBS: Cast = Cast {
    place: "tombs",
    host: (rig::Kind::Brazier, rig::Role::Key),
    signature: &[
        part(&["offering_table", "column_drum"], &[Foot, Corner]).listed(),
        part(&["canopic_jar"], &[Foot, Corner]),
        part(&["urn", "leaning_urn"], &[Corner, Foot]),
        part(&["pottery_shards"], &[FLOOR]),
        part(&["sand_drift_edge"], &[FLOOR]),
    ],
    row_vertex: &["hanging_lamp"],
    row_side: &[],
    row_face: None,
    start: part(&["hanging_lamp"], &[Vertex]).frame(),
    vignette: &[
        part(&["reed_basket"], &[Corner, Foot]),
        part(&["leaning_urn"], &[Foot, Corner]),
    ],
    loose: &[
        part(&["sand_drift_edge"], &[FLOOR]),
        part(&["hanging_roots"], &[Corner]).frame(),
        part(&["sand_drift"], &[FLOOR]),
    ],
};

const CRYPT: Cast = Cast {
    place: "crypt",
    host: (rig::Kind::Candles, rig::Role::Key),
    signature: &[
        part(&["coffin", "skull_pile"], &[Foot, Corner]).listed(),
        part(&["plaque_wreath"], &[Face]),
        part(&["candles"], &[Foot, Corner]).halo(0.17, rig::CANDLE),
        part(&["urn_plinth"], &[Corner, Foot]),
        part(&["cobweb"], &[Web]),
    ],
    row_vertex: &["chain_shackle"],
    row_side: &["chain_shackle"],
    row_face: Some("wall_ring"),
    start: part(&["chain_shackle"], &[Hang, Vertex]).frame(),
    vignette: &[
        part(&["skull_candle"], &[Corner, Foot]).halo(0.12, rig::CANDLE),
        part(&["skull_scatter"], &[FLOOR]),
    ],
    loose: &[
        part(&["bone_scatter"], &[FLOOR]),
        part(&["cobweb"], &[Web]),
        part(&["cracked_slab"], &[FLOOR]),
    ],
};

const CATACOMBS: Cast = Cast {
    place: "catacombs",
    host: (rig::Kind::WallTorch, rig::Role::Focal),
    signature: &[
        part(&["fungus_rock"], &[Corner, Foot, Vertex])
            .glow(FUNGUS_GLOW)
            .halo(0.2, FUNGUS),
        part(&["cairn"], &[Corner, Foot]),
        part(&["stalagmite_short"], &[Corner, Foot, Vertex]),
        part(&["pool_small"], &[FLOOR]),
        part(&["stalactite_long"], &[Hang]).by_host().frame(),
        part(&["stalactite_long"], &[Hang]).by_host().frame(),
    ],
    row_vertex: &["stalagmite_tall", "stalagmite_short"],
    row_side: &["stalactite_long"],
    row_face: None,
    start: part(&["stalactite_long"], &[Hang, Vertex]).frame(),
    vignette: &[
        part(&["cairn"], &[Corner, Foot, Vertex]),
        part(&["lantern_rope"], &[Foot, Corner, Vertex]),
    ],
    loose: &[
        part(&["bone_scatter"], &[FLOOR]),
        part(&["pool_small"], &[FLOOR]),
    ],
};

const HAUNTED: Cast = Cast {
    place: "haunted",
    host: (rig::Kind::MoonGrate, rig::Role::Key),
    signature: &[
        part(&["dust_sheet", "torn_chair"], &[Foot, Corner]).listed(),
        part(&["picture_frame", "cracked_mirror"], &[Face]),
        part(&["torn_chair"], &[Corner, Foot]),
        part(&["candelabra"], &[Vertex]).by_host().frame(),
        part(&["dust_petals"], &[FLOOR]),
        part(&["chandelier"], &[Vertex]).by_host().frame().aside(),
    ],
    row_vertex: &["candelabra"],
    row_side: &["censer"],
    row_face: None,
    start: part(&["censer"], &[Hang, Vertex]).frame(),
    vignette: &[
        part(&["side_table_teacup"], &[Corner, Foot, Vertex]),
        part(&["footprints"], &[FLOOR]),
    ],
    loose: &[
        part(&["cobweb"], &[Web]),
        part(&["fallen_candle"], &[FLOOR]),
        part(&["banner"], &[Face]),
    ],
};

const KEEP: Cast = Cast {
    place: "keep",
    host: (rig::Kind::CeilingLantern, rig::Role::Key),
    signature: &[
        part(&["crates", "barrel"], &[Corner, Foot])
            .by_host()
            .listed(),
        part(&["barrel"], &[Foot, Corner]),
        part(&["spear_rack", "grain_sacks"], &[Foot]).listed(),
        part(&["straw_heap"], &[FLOOR]),
    ],
    row_vertex: &["chain_hook", "hanging_lantern"],
    row_side: &["chain_hook", "hanging_lantern"],
    row_face: None,
    start: part(&["chain_hook"], &[Hang, Vertex]).frame(),
    vignette: &[
        part(&["barrel_tankard"], &[Corner, Foot, Vertex]),
        part(&["stool_bowl"], &[Foot, Corner]),
    ],
    loose: &[
        part(&["straw_heap"], &[FLOOR]),
        part(&["rope_peg"], &[Face]),
        part(&["broken_planks"], &[FLOOR]),
    ],
};

const EMBER: Cast = Cast {
    place: "ember",
    host: (rig::Kind::LavaVent, rig::Role::Key),
    signature: &[
        part(&["basalt_columns", "broken_columns"], &[Vertex, Corner])
            .by_host()
            .listed(),
        part(&["broken_columns", "obsidian_shard"], &[Vertex, Corner]).by_host(),
        part(&["stalactite"], &[Vertex]).by_host().frame(),
        part(&["stalactite_wide"], &[Vertex]).by_host().frame(),
        part(&["crust_seam_small"], &[FLOOR]).glow(SEAM_GLOW),
    ],
    row_vertex: &["obsidian_shard", "broken_columns"],
    row_side: &["stalactite_thin"],
    row_face: None,
    start: part(&["stalactite_thin"], &[Hang, Vertex]).frame(),
    vignette: &[
        part(&["kettle_tripod"], &[Corner, Foot, Vertex]),
        part(&["crust_seam_small"], &[FLOOR]).glow(KETTLE_GLOW),
    ],
    loose: &[part(&["ash_embers"], &[FLOOR]).glow(SEAM_GLOW * 0.5)],
};

fn cast(theme: Theme) -> &'static Cast {
    match theme {
        Theme::Tombs => &TOMBS,
        Theme::Crypt => &CRYPT,
        Theme::Catacombs => &CATACOMBS,
        Theme::Haunted => &HAUNTED,
        Theme::FallenKeep => &KEEP,
        Theme::EmberDeep => &EMBER,
    }
}

/// The haunted halls' red pieces: a few, or the cold halls turn warm.
const RED: [&str; 3] = ["banner", "curtain_swag", "torn_chair"];

/// The most glowing pieces a floor of `theme` holds beyond its
/// signature's.
fn glow_cap(theme: Theme) -> usize {
    match theme {
        Theme::Catacombs => 3,
        Theme::EmberDeep => 2,
        _ => 0,
    }
}

// ---------------------------------------------------------------------
// Geometry across the ground: x and z as a `Vec2`.

fn mid(p: GridPos) -> Vec2 {
    Vec2::new(p.x as f32 + 0.5, p.y as f32 + 0.5)
}

fn dir2(d: Facing) -> Vec2 {
    let (dx, dy) = d.delta();
    Vec2::new(dx as f32, dy as f32)
}

fn cell_at(p: Vec2) -> GridPos {
    GridPos::new(p.x.floor() as i32, p.y.floor() as i32)
}

fn up(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

fn flat(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

/// The yaw at which a prop's front faces along `dir`.
fn yaw_of(dir: Vec2) -> f32 {
    dir.x.atan2(dir.y)
}

/// The way across a card at `yaw` (to its right, seen from its front).
fn across(yaw: f32) -> Vec2 {
    Vec2::new(yaw.cos(), -yaw.sin())
}

fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// The yaw a card takes for a camera looking along `look`: square to the
/// view, as far as its swing lets it turn from home (as the prop kit
/// turns it).
pub fn yaw_for(home: f32, swing: f32, look: Vec2) -> f32 {
    home + wrap(yaw_of(-look) - home).clamp(-swing, swing)
}

fn chebyshev(a: GridPos, b: GridPos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// How far `p` is from the segment `a` to `b`.
fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

/// The gap between two shapes (negative where they overlap).
fn gap(a: &Shape, b: &Shape) -> f32 {
    match (*a, *b) {
        (Shape::Disc(c, r), Shape::Disc(d, s)) => c.distance(d) - r - s,
        (Shape::Disc(c, r), Shape::Bar(a, b)) | (Shape::Bar(a, b), Shape::Disc(c, r)) => {
            to_segment(c, a, b) - r
        }
        (Shape::Bar(a, b), Shape::Bar(c, d)) => {
            let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
            let cross = side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0;
            if cross {
                return -1.0;
            }
            to_segment(a, c, d)
                .min(to_segment(b, c, d))
                .min(to_segment(c, a, b))
                .min(to_segment(d, a, b))
        }
    }
}

/// How far `p` is from the rectangle about `c` with half extents `half`,
/// turned by `yaw` (0 inside it).
fn to_rect(p: Vec2, c: Vec2, half: Vec2, yaw: f32) -> f32 {
    let v = p - c;
    let (ax, az) = (across(yaw), Vec2::new(yaw.sin(), yaw.cos()));
    let local = Vec2::new(v.dot(ax).abs(), v.dot(az).abs());
    (local - half).max(Vec2::ZERO).length()
}

/// What `cell`, looking toward `facing`, sees of the point `p` (which
/// stands in or on the edge of `in_cell`): how far it is from the eye and
/// its bearing (to the right positive), if it is within [`SEES_FAR`],
/// inside the frame and not behind rock.
pub fn sees(map: &Map, cell: GridPos, facing: Facing, p: Vec2) -> Option<(f32, f32)> {
    let look = dir2(facing);
    let eye = mid(cell) - look * EYE_BACK;
    let v = p - eye;
    let far = v.length();
    if !(0.3..=SEES_FAR).contains(&far) {
        return None;
    }
    let bearing = v.dot(dir2(facing.right())).atan2(v.dot(look));
    if bearing.abs() > HALF_FRAME {
        return None;
    }
    // The cells that hold the point (one, or up to four at a vertex):
    // seen if any of them is.
    let e = 1e-3;
    [(-e, -e), (e, -e), (-e, e), (e, e)]
        .into_iter()
        .map(|(dx, dy)| cell_at(p + Vec2::new(dx, dy)))
        .any(|c| map.is_walkable(c) && map.in_sight(cell, c))
        .then_some((far, bearing))
}

// ---------------------------------------------------------------------
// The planner.

struct Planner<'a> {
    floor: &'a Floor,
    map: &'a Map,
    seed: u64,
    theme: Theme,
    cast: &'static Cast,
    rig: &'a [Fixture],
    bays: &'a Bays,
    taken: &'a Taken,
    solids: Vec<Bounds>,
    /// How many of `solids` are ribs (they come first).
    ribs: usize,
    rooms: Vec<Vec<GridPos>>,
    room_of: Vec<Option<usize>>,
    /// The rooms left empty.
    empty: Vec<bool>,
    /// Your way from the start to the stairs, and every view along it:
    /// each of its cells, facing the way you come into it and the way you
    /// leave it.
    path: Vec<GridPos>,
    looks: Vec<(GridPos, Facing)>,
    pieces: Vec<Piece>,
    views: Vec<Shot>,
    signature_seen: bool,
    rows: Vec<(GridPos, Facing, u8)>,
    loose_count: u8,
}

/// A prop that could be placed.
#[derive(Clone, Debug)]
struct Cand {
    order: Order,
    spot: Spot,
    cell: GridPos,
    wall: Option<Facing>,
    kind: Kind,
    size: Vec2,
    shape: Shape,
    key: Key,
}

impl Cand {
    fn at(&self) -> Vec2 {
        flat(self.order.at)
    }
}

/// Plan the props of a stage floor: from the floor, its dressing seed and
/// stage, its light rig, its bays and what the dressing took.
pub fn plan(
    floor: &Floor,
    seed: u64,
    theme: Theme,
    rig: &[Fixture],
    bays: &Bays,
    taken: &Taken,
) -> Props {
    let map = &floor.map;
    let rooms = rig::rooms(map);
    let mut room_of = vec![None; (map.width() * map.height()) as usize];
    for (i, room) in rooms.iter().enumerate() {
        for &p in room {
            room_of[map.index(p)] = Some(i);
        }
    }
    let path = path(floor);
    let looks = looks(floor, &path);
    let mut planner = Planner {
        floor,
        map,
        seed,
        theme,
        cast: cast(theme),
        rig,
        bays,
        taken,
        solids: bays.solids(seed),
        ribs: bays.ribs.len(),
        empty: vec![false; rooms.len()],
        rooms,
        room_of,
        path,
        looks,
        pieces: Vec::new(),
        views: Vec::new(),
        signature_seen: false,
        rows: Vec::new(),
        loose_count: 0,
    };
    planner.signature();
    planner.vignette();
    planner.rows();
    planner.start_slot();
    planner.empty_rooms();
    planner.loose();
    planner.thin();
    let fullest = fullest(map, &planner.pieces);
    Props {
        pieces: planner.pieces,
        views: planner.views,
        signature_seen: planner.signature_seen,
        rows: planner.rows,
        fullest,
    }
}

/// The props the game plans for `floor` when it is dressed by `seed`
/// (`rig::floor_seed`): its rig, bays and dressing as `level.rs` builds
/// them. `None` on a floor with no stage.
pub fn plan_floor(floor: &Floor, seed: u64) -> Option<Props> {
    let theme = floor.stage?.theme;
    let rig = rig::plan(floor, seed, theme);
    let bays = depth::plan(floor, seed, theme, &rig);
    let taken = level::taken(floor, seed, theme, &rig, &bays);
    Some(plan(floor, seed, theme, &rig, &bays, &taken))
}

/// The shortest way from the start to the stairs, both included, keeping
/// straight on where it can.
pub fn path(floor: &Floor) -> Vec<GridPos> {
    let map = &floor.map;
    let dist = map.distances(floor.stairs);
    let at = |p: GridPos| map.in_bounds(p).then(|| dist[map.index(p)]).flatten();
    let mut out = vec![floor.start];
    let (mut p, mut heading) = (floor.start, floor.start_facing);
    while let Some(d) = at(p).filter(|&d| d > 0) {
        let next = [heading, heading.left(), heading.right(), heading.back()]
            .into_iter()
            .find(|&f| map.can_step(p, f) && at(p + f) == Some(d - 1));
        let Some(f) = next else {
            break;
        };
        p = p + f;
        heading = f;
        out.push(p);
    }
    out
}

/// Every view along `path`: each cell but the stairs', facing the way
/// you come into it and the way you leave it; at the start, the way the
/// game turns you.
pub fn looks(floor: &Floor, path: &[GridPos]) -> Vec<(GridPos, Facing)> {
    let way = |a: GridPos, b: GridPos| Facing::ALL.into_iter().find(|&f| a + f == b);
    let mut out = vec![(floor.start, floor.start_facing)];
    for i in 0..path.len().saturating_sub(1) {
        let coming = (i > 0).then(|| way(path[i - 1], path[i])).flatten();
        let going = way(path[i], path[i + 1]);
        for f in [coming, going].into_iter().flatten() {
            if !out.contains(&(path[i], f)) {
                out.push((path[i], f));
            }
        }
    }
    out
}

/// The fullest view of `pieces`: from every cell but the stairs', every
/// way, the standing and hanging pieces in sight and the arrangements
/// they belong to.
pub fn fullest(map: &Map, pieces: &[Piece]) -> Fullest {
    let mut worst = Fullest::default();
    for cell in map
        .positions()
        .filter(|&p| map.is_walkable(p) && map.get(p) != Tile::StairsDown)
    {
        for facing in Facing::ALL {
            let view = count_view(map, pieces, cell, facing);
            if (view.standing + view.hanging, view.groups)
                > (worst.standing + worst.hanging, worst.groups)
            {
                worst = view;
            }
        }
    }
    worst
}

fn count_view(map: &Map, pieces: &[Piece], cell: GridPos, facing: Facing) -> Fullest {
    let mut view = Fullest {
        at: cell,
        facing,
        ..default()
    };
    let mut groups: Vec<u8> = Vec::new();
    for piece in pieces.iter().filter(|p| p.upright()) {
        if sees(map, cell, facing, piece.at()).is_none() {
            continue;
        }
        if piece.hangs() {
            view.hanging += 1;
        } else {
            view.standing += 1;
        }
        if !groups.contains(&piece.order.group) {
            groups.push(piece.order.group);
        }
    }
    view.groups = groups.len();
    view
}

impl Planner<'_> {
    fn walk(&self, p: GridPos) -> bool {
        self.map.is_walkable(p)
    }

    fn room(&self, p: GridPos) -> Option<usize> {
        self.map
            .in_bounds(p)
            .then(|| self.room_of[self.map.index(p)])
            .flatten()
    }

    fn roll(&self, p: GridPos, salt: u64) -> f32 {
        level::roll(self.seed, p, salt)
    }

    fn art(&self, name: &str) -> Option<&'static PropArt> {
        prop_view::art(self.cast.place, name)
    }

    /// Whether a light reaches `p`: it is within [`LIT_WITHIN`] of some
    /// fixture's reach, and that fixture's cell sees it.
    fn lit(&self, p: Vec2) -> bool {
        self.light_on(p).is_some()
    }

    /// The fixture that lights `p` best (the one it is deepest inside the
    /// reach of).
    fn light_on(&self, p: Vec2) -> Option<&Fixture> {
        self.light_within(p, LIT_WITHIN)
    }

    /// The fixture whose pool `p` is in, if only at its edge.
    fn pool_on(&self, p: Vec2) -> Option<&Fixture> {
        self.light_within(p, 1.0)
    }

    fn light_within(&self, p: Vec2, share: f32) -> Option<&Fixture> {
        let cell = cell_at(p);
        self.rig
            .iter()
            .filter(|f| self.map.in_sight(f.cell, cell))
            .map(|f| (flat(f.light_at()).distance(p) / f.light.range, f))
            .filter(|(d, _)| *d <= share)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, f)| f)
    }

    /// Whether an upright prop `w` wide, from `y0` to `y1` up, standing at
    /// `c` and turning up to `swing` either way from `home`, is clear: of
    /// the walls and the bays at every yaw it may take, of every cell's
    /// middle, of your eye while it is in view, and of the way from your
    /// eye to a creature ahead of you.
    fn clear(&self, c: Vec2, w: f32, y: (f32, f32), home: f32, swing: f32, spot: Spot) -> bool {
        upright_clear(
            self.map,
            &self.solids,
            self.ribs,
            &Upright {
                at: c,
                width: w,
                y,
                home,
                swing,
                vertex: spot == Spot::Vertex,
                hang: y.1 >= level::WALL_HEIGHT - 1e-3,
            },
        )
        .is_ok()
    }

    /// Whether the wall of `q` toward `dir` is plain wall: no panel, no
    /// vines, no light, nothing of the bays' in its middle `half` either
    /// side of `along`.
    fn plain(&self, q: GridPos, dir: Facing, along: f32, half: f32) -> bool {
        !self.taken.dressed.contains(&(q, dir))
            && !self.taken.lights.contains(&(q, dir))
            && self.bays.wall_clear(q, dir, along, half)
    }

    /// Whether a fern stands in `q` against its wall toward `dir`.
    fn fern(&self, q: GridPos, dir: Facing) -> bool {
        self.taken.ferns.iter().any(|&(c, d, _)| c == q && d == dir)
    }

    /// The sconce on the wall of `q` toward `dir`, if that is what its
    /// light is.
    fn sconce(&self, q: GridPos, dir: Facing) -> bool {
        self.rig.iter().any(|f| {
            f.cell == q
                && f.mount == Mount::Wall(dir)
                && matches!(f.kind, rig::Kind::WallTorch | rig::Kind::Candles)
        })
    }

    /// How many cells you can walk from `q` toward `dir`.
    fn run(&self, q: GridPos, dir: Facing) -> i32 {
        let (mut p, mut n) = (q, 0);
        while n < 40 && self.map.can_step(p, dir) {
            p = p + dir;
            n += 1;
        }
        n
    }

    /// Whether the wall of `q` toward `dir` ends a view (three cells or
    /// more run up to it) or faces a way into its room.
    fn ends_a_view(&self, q: GridPos, dir: Facing) -> bool {
        let back = dir.back();
        let n = self.run(q, back);
        if n >= 2 {
            return true;
        }
        let room = self.room(q);
        (1..=n).any(|k| self.room((0..k).fold(q, |p, _| p + back)) != room)
    }

    /// The candidates for `name` at `spot` in or against each of `cells`,
    /// every one clear and on nothing taken. `over` lifts a wall decal
    /// above what stands at the foot of its wall.
    fn cands(&self, name: &'static str, spot: Spot, cells: &[GridPos]) -> Vec<Cand> {
        let Some(art) = self.art(name) else {
            return Vec::new();
        };
        let place = self.cast.place;
        let [w, h] = art.size;
        let size = Vec2::new(w, h);
        let hang = art.kind == Kind::Hanging;
        let top = level::WALL_HEIGHT;
        let y = if hang { (top - h, top) } else { (0.0, h) };
        let base = if hang { top } else { 0.0 };
        let mut out = Vec::new();
        for &q in cells {
            if self.taken.cells.contains(&q) || !self.walk(q) {
                continue;
            }
            let m = mid(q);
            match spot {
                Spot::Vertex => {
                    if !matches!(art.kind, Kind::Standing | Kind::Hanging) || w > VERTEX_MOST {
                        continue;
                    }
                    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let (vx, vy) = (q.x + i, q.y + j);
                        let four = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
                            .map(|(dx, dy)| GridPos::new(vx + dx, vy + dy));
                        let room = self.room(q);
                        let ok = room.is_some()
                            && four.iter().all(|&c| {
                                self.room(c) == room
                                    && !self.taken.cells.contains(&c)
                                    && !(hang && self.taken.ceilings.contains(&c))
                            });
                        let c = Vec2::new(vx as f32, vy as f32);
                        if !ok || !self.clear(c, w, y, 0.0, PI, spot) {
                            continue;
                        }
                        out.push(Cand {
                            order: Order {
                                hang,
                                ground: !hang,
                                ..Order::new(place, name, Form::Card { swing: PI }, up(c, base))
                            },
                            spot,
                            cell: q,
                            wall: None,
                            kind: art.kind,
                            size,
                            shape: Shape::Disc(c, w * 0.5),
                            key: Key::Vertex(vx, vy),
                        });
                    }
                }
                Spot::Corner => {
                    if !matches!(art.kind, Kind::Standing | Kind::Hanging) || w > CORNER_FLAT_MOST {
                        continue;
                    }
                    for dir in Facing::ALL {
                        let right = dir.right();
                        if self.walk(q + dir) || self.walk(q + right) {
                            continue;
                        }
                        let card = w <= CORNER_CARD_MOST;
                        let lights = self.taken.lights.contains(&(q, dir))
                            || self.taken.lights.contains(&(q, right));
                        if self.taken.corners.contains(&(q, dir))
                            || self.bays.corner_taken(q, dir)
                            || self.fern(q, dir)
                            || self.fern(q, right)
                            || (!card && lights)
                            || !self.bays.wall_clear(q, dir, 0.5 - w * 0.5, w * 0.5)
                            || !self.bays.wall_clear(q, right, w * 0.5 - 0.5, w * 0.5)
                        {
                            continue;
                        }
                        let diagonal = dir2(dir) + dir2(right);
                        let inset = if card {
                            0.5 - WALL_GAP - w * 0.5
                        } else {
                            0.5 - WALL_GAP - w * 0.5 * FRAC_PI_4.cos()
                        };
                        let c = m + diagonal * inset;
                        let home = yaw_of(-diagonal);
                        let swing = if card { CORNER_SWING } else { 0.0 };
                        if !self.clear(c, w, y, home, swing, spot) {
                            continue;
                        }
                        let form = if card {
                            Form::Card { swing }
                        } else {
                            Form::Flat
                        };
                        let end = across(home) * w * 0.5;
                        out.push(Cand {
                            order: Order {
                                hang,
                                home,
                                ground: !hang,
                                class: if card { Class::Lit } else { Class::Flat },
                                ..Order::new(place, name, form, up(c, base))
                            },
                            spot,
                            cell: q,
                            wall: Some(dir),
                            kind: art.kind,
                            size,
                            shape: if card {
                                Shape::Disc(c, w * 0.5)
                            } else {
                                Shape::Bar(c - end, c + end)
                            },
                            key: Key::Corner(q, dir),
                        });
                    }
                }
                Spot::Foot => {
                    if art.kind != Kind::Standing || w > FOOT_MOST {
                        continue;
                    }
                    for dir in Facing::ALL {
                        if self.walk(q + dir) || self.fern(q, dir) {
                            continue;
                        }
                        // In a room, or against the wall a dead end stops
                        // at: corridors hold nothing else that stands.
                        let cap = !self.walk(q + dir.left()) && !self.walk(q + dir.right());
                        if self.room(q).is_none() && !cap {
                            continue;
                        }
                        if self.taken.dressed.contains(&(q, dir)) {
                            continue;
                        }
                        let light = self.taken.lights.contains(&(q, dir));
                        let wide = w >= WIDE;
                        // Beside the middle of its face, as far as its
                        // width lets it: room for another beside it.
                        let off = (0.5 - WALL_GAP - w * 0.5).min(0.27);
                        let alongs: &[(i8, f32)] = if light {
                            // Only something short, right under a sconce.
                            if !self.sconce(q, dir) || h > UNDER_SCONCE {
                                continue;
                            }
                            &[(0, 0.0)]
                        } else if wide {
                            if !self.ends_a_view(q, dir) {
                                continue;
                            }
                            &[(0, 0.0)]
                        } else {
                            &[(0, 0.0), (-1, -off), (1, off)]
                        };
                        for &(slot, along) in alongs {
                            if !self.bays.wall_clear(q, dir, along, w * 0.5) {
                                continue;
                            }
                            let c = m + dir2(dir) * (0.5 - FOOT_OUT) + dir2(dir.right()) * along;
                            let home = yaw_of(-dir2(dir));
                            // It turns toward you as far as it can without
                            // its ends reaching the wall or the lane: a
                            // wide piece a little, a small one more, so
                            // that seen along its wall it is no sliver.
                            let swings: &[f32] = if wide { &[WIDE_SWING] } else { &FOOT_SWINGS };
                            let swing = swings.iter().copied().find(|&swing| {
                                w * 0.5 * swing.sin() <= FOOT_OUT - WALL_GAP + 1e-4
                                    && self.clear(c, w, y, home, swing, spot)
                            });
                            let Some(swing) = swing else {
                                continue;
                            };
                            let end = across(home) * w * 0.5;
                            let fixed = swing == 0.0;
                            out.push(Cand {
                                order: Order {
                                    home,
                                    ground: !fixed,
                                    class: if fixed { Class::Flat } else { Class::Lit },
                                    ..Order::new(
                                        place,
                                        name,
                                        if fixed {
                                            Form::Flat
                                        } else {
                                            Form::Card { swing }
                                        },
                                        up(c, 0.0),
                                    )
                                },
                                spot,
                                cell: q,
                                wall: Some(dir),
                                kind: art.kind,
                                size,
                                shape: Shape::Bar(c - end, c + end),
                                key: Key::Foot(q, dir, slot),
                            });
                        }
                    }
                }
                Spot::Face => {
                    if art.kind != Kind::Wall {
                        continue;
                    }
                    for dir in Facing::ALL {
                        if self.walk(q + dir) || !self.plain(q, dir, 0.0, w * 0.5) {
                            continue;
                        }
                        // Above whatever stands at this wall's foot.
                        let below = self
                            .pieces
                            .iter()
                            .filter(|p| p.spot == Spot::Foot && p.cell == q && p.wall == Some(dir))
                            .map(|p| p.size.y)
                            .fold(0.0, f32::max);
                        let height = (0.56_f32)
                            .max(if below > 0.0 {
                                below + 0.04 + h * 0.5
                            } else {
                                0.0
                            })
                            .min(DECAL_HIGH - h * 0.5)
                            .max(DECAL_LOW + h * 0.5);
                        let c = m + dir2(dir) * (0.5 - DECAL_OUT);
                        out.push(Cand {
                            order: Order {
                                home: yaw_of(-dir2(dir)),
                                ..Order::new(place, name, Form::Decal, up(c, height))
                            },
                            spot,
                            cell: q,
                            wall: Some(dir),
                            kind: art.kind,
                            size,
                            shape: Shape::Disc(c, w * 0.5),
                            key: Key::Face(q, dir),
                        });
                    }
                }
                Spot::Web => {
                    if !hang {
                        continue;
                    }
                    for dir in Facing::ALL {
                        if self.walk(q + dir) {
                            continue;
                        }
                        // The art is drawn for a wall's upper left corner.
                        for (side, mirror) in [(dir.left(), false), (dir.right(), true)] {
                            let along = if mirror { 0.5 - w * 0.5 } else { w * 0.5 - 0.5 };
                            if self.walk(q + side) || !self.plain(q, dir, along, w * 0.5) {
                                continue;
                            }
                            let c = m
                                + dir2(dir) * (0.5 - DECAL_OUT)
                                + dir2(side) * (0.5 - w * 0.5 - WALL_GAP);
                            out.push(Cand {
                                order: Order {
                                    home: yaw_of(-dir2(dir)),
                                    mirror,
                                    ..Order::new(
                                        place,
                                        name,
                                        Form::Decal,
                                        up(c, DECAL_HIGH - h * 0.5),
                                    )
                                },
                                spot,
                                cell: q,
                                wall: Some(dir),
                                kind: art.kind,
                                size,
                                shape: Shape::Disc(c, w * 0.5),
                                key: Key::Web(q, dir, mirror),
                            });
                        }
                    }
                }
                Spot::Hang => {
                    if !hang || w > SIDE_HANG_MOST {
                        continue;
                    }
                    for dir in Facing::ALL {
                        let on = q + dir;
                        if !self.map.can_step(q, dir)
                            || self.taken.cells.contains(&on)
                            || self.taken.ceilings.contains(&q)
                            || self.taken.ceilings.contains(&on)
                        {
                            continue;
                        }
                        for side in [dir.left(), dir.right()] {
                            // By a wall: beside the lane, not out in a room.
                            if self.walk(q + side) && self.walk(on + side) {
                                continue;
                            }
                            let c = m + dir2(dir) * 0.5 + dir2(side) * (0.5 - WALL_GAP - w * 0.5);
                            if !self.clear(c, w, y, 0.0, PI, spot) {
                                continue;
                            }
                            out.push(Cand {
                                order: Order {
                                    hang: true,
                                    ..Order::new(place, name, Form::Card { swing: PI }, up(c, top))
                                },
                                spot,
                                cell: q,
                                wall: Some(side),
                                kind: art.kind,
                                size,
                                shape: Shape::Disc(c, w * 0.5),
                                key: Key::Hang(c),
                            });
                        }
                    }
                }
                Spot::Floor => {
                    if art.kind != Kind::Floor {
                        continue;
                    }
                    let half = size * 0.5;
                    // At the foot of each wall, its top toward the wall.
                    let mut spots: Vec<(Vec2, f32, Option<Facing>)> = Facing::ALL
                        .into_iter()
                        .filter(|&dir| !self.walk(q + dir) && !self.fern(q, dir))
                        .map(|dir| {
                            (
                                m + dir2(dir) * (0.5 - half.y - 0.02),
                                yaw_of(-dir2(dir)),
                                Some(dir),
                            )
                        })
                        .collect();
                    // About each vertex, turned a quarter at a time.
                    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let v = GridPos::new(q.x + i, q.y + j);
                        let quarter = (self.roll(v, SALT_TURN) * 4.0) as i32 % 4;
                        spots.push((
                            Vec2::new(v.x as f32, v.y as f32),
                            quarter as f32 * FRAC_PI_2,
                            None,
                        ));
                    }
                    for (c, yaw, wall) in spots {
                        if !self.floor_clear(c, half, yaw) {
                            continue;
                        }
                        out.push(Cand {
                            order: Order {
                                home: yaw,
                                ..Order::new(place, name, Form::Decal, up(c, 0.0))
                            },
                            spot,
                            cell: q,
                            wall,
                            kind: art.kind,
                            size,
                            shape: Shape::Disc(c, half.max_element() * 0.8),
                            key: Key::Floor(c),
                        });
                    }
                }
            }
        }
        out
    }

    /// Whether a floor decal about `c` lies wholly on open floor that
    /// nothing is set into, off every cell's middle.
    fn floor_clear(&self, c: Vec2, half: Vec2, yaw: f32) -> bool {
        floor_decal_clear(self.map, self.bays, self.taken, c, half, yaw)
    }

    /// Whether `cand` may be placed: its anchor is free, it overlaps
    /// nothing, it is not beside the start nor in an empty room, and the
    /// floor has room for one more of its kind.
    fn free(&self, cand: &Cand, role: Role) -> bool {
        if self.pieces.len() >= MAX_PIECES {
            return false;
        }
        let start = mid(self.floor.start);
        let from_start = (cand.at() - start).abs().max_element();
        if from_start < 1.5 - 1e-3 {
            return false;
        }
        // A two by two room holds the signature or nothing; a room left
        // empty, nothing.
        if role != Role::Signature
            && self
                .room(cand.cell)
                .is_some_and(|r| self.empty[r] || self.rooms[r].len() <= 4)
        {
            return false;
        }
        let upright = cand.order.form != Form::Decal;
        let wall = matches!(cand.spot, Spot::Face | Spot::Web);
        let count = |f: &dyn Fn(&Piece) -> bool| self.pieces.iter().filter(|p| f(p)).count();
        let full = if upright && cand.order.hang {
            count(&|p| p.hangs()) >= MAX_HANGING
        } else if upright {
            count(&|p| p.upright() && !p.hangs()) >= MAX_STANDING
        } else if wall {
            count(&|p| matches!(p.spot, Spot::Face | Spot::Web)) >= MAX_WALL
        } else {
            count(&|p| p.spot == Spot::Floor) >= MAX_FLOOR
        };
        if full {
            return false;
        }
        if self.theme == Theme::Haunted
            && RED.contains(&cand.order.name)
            && count(&|p| RED.contains(&p.order.name)) >= MAX_RED
        {
            return false;
        }
        self.pieces.iter().all(|p| {
            p.key != cand.key
                && match (p.upright(), upright) {
                    (true, true) => gap(&p.shape, &cand.shape) >= 0.02,
                    (false, false) => {
                        (p.spot == Spot::Floor) != (cand.spot == Spot::Floor)
                            || gap(&p.shape, &cand.shape) >= 0.0
                    }
                    _ => true,
                }
        })
    }

    /// The best candidate for `part` among `cells`: the first of its
    /// names (the rolled one first) and anchors that has any, and of
    /// those the one `score` rates lowest (`None`: not at all).
    fn best(
        &self,
        part: &Part,
        cells: &[GridPos],
        role: Role,
        score: &dyn Fn(&Cand) -> Option<f32>,
    ) -> Option<Cand> {
        let n = part.names.len();
        let first = if part.listed {
            0
        } else {
            (self.roll(self.floor.stairs, SALT_NAME + role as u64) * n as f32) as usize % n
        };
        for k in 0..n {
            let name = part.names[(first + k) % n];
            // One of a kind in an arrangement.
            if matches!(role, Role::Signature | Role::Vignette)
                && part.spots != [Spot::Hang]
                && self
                    .pieces
                    .iter()
                    .any(|p| p.role == role && p.order.name == name)
            {
                continue;
            }
            for &spot in part.spots {
                let best = self
                    .cands(name, spot, cells)
                    .into_iter()
                    .filter(|c| self.free(c, role))
                    .filter_map(|c| score(&c).map(|s| (s, c)))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, cand)) = best {
                    return Some(cand);
                }
            }
        }
        None
    }

    /// Place `cand` as part of `role`'s arrangement `group`, dressed as
    /// `part` says and lit from `light`.
    fn put(&mut self, mut cand: Cand, part: &Part, role: Role, group: u8, light: Option<Vec3>) {
        let o = &mut cand.order;
        o.group = group;
        if part.frame && cand.spot != Spot::Floor {
            o.class = Class::Frame;
        }
        o.halo = part.halo.filter(|_| {
            self.pieces
                .iter()
                .filter(|p| p.order.halo.is_some())
                .count()
                < MAX_HALOS
        });
        if part.glow > 0.0 {
            let glowing = self
                .pieces
                .iter()
                .filter(|p| p.order.glow > 0.0 && p.role != Role::Signature)
                .count();
            if role == Role::Signature || glowing < glow_cap(self.theme) {
                o.glow = part.glow;
            }
        }
        // A free card looks the same either way round: now and then it
        // is drawn mirrored. Flats and decals keep the way they face.
        if matches!(cand.spot, Spot::Vertex | Spot::Hang) {
            o.mirror = self.roll(cand.cell, SALT_MIRROR + group as u64) < 0.5;
        }
        if o.form != Form::Decal && role != Role::Loose {
            o.shadow_from = light;
        }
        self.pieces.push(Piece {
            order: cand.order,
            spot: cand.spot,
            role,
            cell: cand.cell,
            wall: cand.wall,
            hero: false,
            pair: 0,
            kind: cand.kind,
            size: cand.size,
            shape: cand.shape,
            key: cand.key,
        });
    }

    /// The view along your way that shows `cand` best as a signature's
    /// chief piece, and how well (the lower the better): within
    /// [`HERO_FAR`] cells, left of the middle or in it; best from two
    /// cells off, a little left, and looking at the wall it stands
    /// against. A wide piece along its wall is seen face on or not at
    /// all: from along the wall it is a sliver.
    fn hero_look(&self, cand: &Cand) -> Option<(f32, GridPos, Facing)> {
        let wide = cand.spot == Spot::Foot && cand.size.x >= WIDE;
        self.looks
            .iter()
            .filter_map(|&(cell, facing)| {
                let (far, bearing) = sees(self.map, cell, facing, cand.at())?;
                if far > HERO_FAR + EYE_BACK || !(HERO_LEFT..=HERO_RIGHT).contains(&bearing) {
                    return None;
                }
                // All of it inside the frame.
                if bearing.abs() + (cand.size.x * 0.5 / far).atan() > HALF_FRAME - 0.03 {
                    return None;
                }
                let face_on = match (cand.spot, cand.wall) {
                    (Spot::Corner, Some(wall)) => facing == wall || facing == wall.right(),
                    (_, Some(wall)) => facing == wall,
                    (_, None) => true,
                };
                if wide && !face_on {
                    return None;
                }
                let cost = (far - 2.0 - EYE_BACK).abs()
                    + (bearing + 0.2).abs()
                    + if face_on { 0.0 } else { 1.5 };
                Some((cost, cell, facing))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Whether `cand`, looked at toward `facing`, shows as a sliver: a
    /// piece at a wall's foot that cannot turn far, seen along its wall.
    fn edge_on(cand: &Cand, facing: Facing) -> bool {
        let swing = match cand.order.form {
            Form::Card { swing } => swing,
            Form::Flat | Form::Decal => 0.0,
        };
        cand.spot == Spot::Foot && swing < FOOT_SWINGS[1] - 1e-3 && cand.wall != Some(facing)
    }

    /// Any view along your way that shows all of `cand`, and how well
    /// (the lower the better): best from a cell or two off, toward the
    /// middle, and not along the wall of a piece that would show as a
    /// sliver.
    fn any_look(&self, cand: &Cand) -> Option<(f32, GridPos, Facing)> {
        self.looks
            .iter()
            .filter_map(|&(cell, facing)| {
                let (far, bearing) = sees(self.map, cell, facing, cand.at())?;
                // All of it well inside the frame.
                let half = (cand.size.x * 0.5 / far).atan();
                if far > HERO_FAR + EYE_BACK + 1.0 || bearing.abs() + half > VIEW_WITHIN {
                    return None;
                }
                let sliver = if Self::edge_on(cand, facing) {
                    1.0
                } else {
                    0.0
                };
                Some((
                    (far - 1.5 - EYE_BACK).abs() + bearing.abs() * 0.5 + sliver,
                    cell,
                    facing,
                ))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The cells about `c` an arrangement there may use: within `reach`
    /// of it, in its sight, and in its room (or, about a corridor's cell,
    /// in no room).
    fn around(&self, c: GridPos, reach: i32) -> Vec<GridPos> {
        let room = self.room(c);
        let mut out = Vec::new();
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let q = GridPos::new(c.x + dx, c.y + dy);
                if self.walk(q) && self.room(q) == room && self.map.in_sight(c, q) {
                    out.push(q);
                }
            }
        }
        out.sort_by_key(|&q| (chebyshev(q, c), q.y, q.x));
        out
    }

    /// `c` and the eight cells about it, where they are open and in its
    /// sight.
    fn around_any(&self, c: GridPos) -> Vec<GridPos> {
        let mut out = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let q = GridPos::new(c.x + dx, c.y + dy);
                if self.walk(q) && self.map.in_sight(c, q) {
                    out.push(q);
                }
            }
        }
        out
    }

    /// The lights a signature could be set at, best first: the stage's
    /// own host; any room's key; a focal light on a wall; any other but
    /// the accent (which keeps its own find).
    fn hosts(&self) -> Vec<Fixture> {
        let (kind, role) = self.cast.host;
        let tier = |f: &Fixture| {
            if f.kind == kind && f.role == role {
                0
            } else if f.role == rig::Role::Key {
                1
            } else if f.role == rig::Role::Focal && matches!(f.mount, Mount::Wall(_)) {
                2
            } else if f.role != rig::Role::Accent {
                3
            } else {
                4
            }
        };
        // Of a tier, the one your way comes to first.
        let met = |f: &Fixture| {
            self.path
                .iter()
                .position(|&p| chebyshev(p, f.cell) <= 2 && self.map.in_sight(p, f.cell))
                .unwrap_or(usize::MAX)
        };
        let mut hosts: Vec<Fixture> = self
            .rig
            .iter()
            .copied()
            .filter(|f| tier(f) < 4 && !self.taken.cells.contains(&f.cell))
            .collect();
        // Not in the first view, if another will do: that view has its
        // own dark hanger and lit end.
        let by_start = |f: &Fixture| chebyshev(f.cell, self.floor.start) <= 3;
        hosts.sort_by_key(|f| (tier(f), by_start(f), met(f), f.cell.y, f.cell.x));
        hosts
    }

    /// The signature: at the first host where its chief piece is seen
    /// from your way; failing that, at the first host that has room.
    fn signature(&mut self) {
        let hosts = self.hosts();
        for seen in [true, false] {
            for host in &hosts {
                if self.arrange(host, seen) {
                    return;
                }
            }
        }
    }

    /// Set the signature out at `host`. With `seen`, only where its chief
    /// piece is seen from your way.
    fn arrange(&mut self, host: &Fixture, seen: bool) -> bool {
        let cast = self.cast;
        let light = host.light_at();
        let lamp = flat(light);
        let hero_part = &cast.signature[0];
        let rate = |me: &Planner, c: &Cand| {
            let view = me.hero_look(c).map_or(0.0, |(cost, ..)| cost);
            if seen && me.hero_look(c).is_none() {
                return None;
            }
            // A smaller piece at a wall's foot stands to one side of
            // its face: the next stands beside it.
            let alone =
                c.spot == Spot::Foot && c.size.x < 0.5 && matches!(c.key, Key::Foot(_, _, 0));
            let far = c.at().distance(lamp);
            (far <= host.light.range * LIT_WITHIN)
                .then_some(far + view + if alone { 0.3 } else { 0.0 })
        };
        let mut cells = self.around(host.cell, 1);
        let mut hero = self.best(hero_part, &cells, Role::Signature, &|c| rate(self, c));
        if hero.is_none() {
            cells = self.around(host.cell, 2);
            hero = self.best(hero_part, &cells, Role::Signature, &|c| rate(self, c));
        }
        let Some(hero) = hero else {
            return false;
        };
        let at = hero.at();
        let look = self
            .hero_look(&hero)
            .map(|(_, cell, facing)| (cell, facing));
        self.signature_seen = look.is_some();
        let view = look.or_else(|| self.any_look(&hero).map(|(_, cell, facing)| (cell, facing)));
        if let Some((cell, facing)) = view {
            self.views.push(Shot {
                name: "signature",
                at: cell,
                facing,
            });
        }
        // Where it is looked at from, for what should stand before the
        // light.
        let eye = view.map_or(at, |(cell, facing)| mid(cell) - dir2(facing) * EYE_BACK);
        self.put(
            hero,
            hero_part,
            Role::Signature,
            GROUP_SIGNATURE,
            Some(light),
        );
        if let Some(piece) = self.pieces.last_mut() {
            piece.hero = true;
        }
        for part in &cast.signature[1..] {
            let standing = self
                .pieces
                .iter()
                .filter(|p| p.upright() && !p.hangs())
                .count();
            let rate = |me: &Planner, c: &Cand| {
                let upright = c.order.form != Form::Decal;
                if upright && !c.order.hang && standing >= MAX_SIGNATURE_UPRIGHT {
                    return None;
                }
                // Nothing stands across the chief piece.
                if upright && view.is_some_and(|(cell, facing)| me.hides_hero(cell, facing, c)) {
                    return None;
                }
                if part.aside && me.on_axis(c.at()) {
                    return None;
                }
                match part.near {
                    // By the chief piece, and no sliver from where the
                    // arrangement is looked at.
                    Near::Hero => {
                        let far = c.at().distance(at);
                        let sliver = view.is_some_and(|(_, facing)| Self::edge_on(c, facing));
                        (far <= 1.3).then_some(far + if sliver { 0.5 } else { 0.0 })
                    }
                    // By the light, on the side it is looked at from: a
                    // dark shape before it.
                    Near::Host => {
                        let far = c.at().distance(lamp);
                        (far <= 1.6).then_some(far + 0.3 * c.at().distance(eye))
                    }
                }
            };
            if let Some(cand) = self.best(part, &cells, Role::Signature, &|c| rate(self, c)) {
                self.put(cand, part, Role::Signature, GROUP_SIGNATURE, Some(light));
            }
        }
        true
    }

    /// Leave one in three of the rooms that hold nothing yet empty: no
    /// loose thing goes there. (A two by two room holds the signature or
    /// nothing: see `free`.)
    fn empty_rooms(&mut self) {
        let kept: Vec<usize> = self
            .pieces
            .iter()
            .filter_map(|p| self.room(p.cell))
            .collect();
        for (i, room) in self.rooms.iter().enumerate() {
            self.empty[i] = !kept.contains(&i) && self.roll(room[0], SALT_EMPTY) < EMPTY_ROOM;
        }
    }

    /// The signature's chief piece.
    fn hero(&self) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.hero)
    }

    /// Whether `c` is far enough from every arrangement but `group`'s
    /// (the rows and the hanger by the start are no arrangements: they
    /// frame the others).
    fn apart(&self, c: Vec2, group: u8) -> bool {
        self.pieces
            .iter()
            .filter(|p| p.order.group != group && !matches!(p.role, Role::Row | Role::Start))
            .all(|p| p.at().distance(c) >= GROUPS_APART)
    }

    /// Whether the vertex at `at` is a corner of a cell of your way, or
    /// of a cell on a line straight in from a way into its room: where
    /// you would walk right beside what stands there.
    fn on_axis(&self, at: Vec2) -> bool {
        let e = 1e-3;
        [(-e, -e), (e, -e), (-e, e), (e, e)]
            .into_iter()
            .map(|(dx, dy)| cell_at(at + Vec2::new(dx, dy)))
            .any(|c| {
                self.path.contains(&c)
                    || Facing::ALL.into_iter().any(|d| {
                        // Back along `d` from `c`, still in its room, to
                        // a way in.
                        let room = self.room(c);
                        let mut p = c;
                        while self.room(p + d) == room && self.walk(p + d) {
                            p = p + d;
                        }
                        room.is_some() && self.walk(p + d) && self.room(p + d) != room
                    })
            })
    }

    /// Whether `cand`, seen from `from` looking toward `dir`, stands
    /// across the signature's chief piece and before it.
    fn hides_hero(&self, from: GridPos, dir: Facing, cand: &Cand) -> bool {
        let Some(hero) = self.hero() else {
            return false;
        };
        if sees(self.map, from, dir, hero.at()).is_none() {
            return false;
        }
        let eye = mid(from) - dir2(dir) * EYE_BACK;
        let span = |p: Vec2, w: f32| {
            let v = p - eye;
            let bearing = v.dot(dir2(dir.right())).atan2(v.dot(dir2(dir)));
            let half = (w * 0.5 / v.length().max(0.1)).atan();
            (bearing - half, bearing + half, v.length())
        };
        let (a0, a1, far) = span(hero.at(), hero.size.x);
        let (b0, b1, near) = span(cand.at(), cand.size.x);
        near < far && b0 < a1 && a0 < b1
    }

    /// One dark hanger near the start, between you and the first light:
    /// beside the line you arrive facing, a cell and a half to three
    /// cells off, to the left if it can be.
    fn start_slot(&mut self) {
        let (start, facing) = (self.floor.start, self.floor.start_facing);
        let steps = self.run(start, facing);
        if steps < 3 {
            return;
        }
        // A row within a few cells already frames the first view.
        if self.pieces.iter().any(|p| {
            p.role == Role::Row
                && sees(self.map, start, facing, p.at()).is_some_and(|(far, _)| far < 3.6)
        }) {
            return;
        }
        let part = self.cast.start;
        let eye = mid(start) - dir2(facing) * EYE_BACK;
        // A light further off than the hanger, in the same view.
        let lit_beyond = |me: &Planner, far: f32| {
            me.rig.iter().any(|f| {
                sees(me.map, start, facing, flat(f.light_at())).is_some_and(|(d, _)| d > far + 0.4)
            })
        };
        for k in [1, 2] {
            let near = (0..k).fold(start, |p, _| p + facing);
            let edge = mid(near) + dir2(facing) * 0.5;
            for side in [facing.left(), facing.right()] {
                let want = edge + dir2(side) * 0.4;
                let cand = self.best(&part, &[near, near + facing], Role::Start, &|c| {
                    let off = c.at() - want;
                    (off.dot(dir2(facing)).abs() < 0.05
                        && off.dot(dir2(side)).abs() < 0.2
                        && lit_beyond(self, c.at().distance(eye))
                        && !self.hides_hero(start, facing, c))
                    .then_some(0.0)
                });
                if let Some(cand) = cand {
                    // The nearest light beyond it throws its shadow.
                    let far = cand.at().distance(eye);
                    let light = self
                        .rig
                        .iter()
                        .filter_map(|f| {
                            let (d, _) = sees(self.map, start, facing, flat(f.light_at()))?;
                            (d > far + 0.4).then_some((d, f.light_at()))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, at)| at);
                    self.put(cand, &part, Role::Start, GROUP_START, light);
                    return;
                }
            }
        }
    }

    /// The light a straight line from `from` toward `dir` leads to, and
    /// the cell on the near side of the edge its row's first pair stands
    /// on: a light on the wall the line ends at (the pair a cell before
    /// that wall), or one over or in a cell of the line (the pair a cell
    /// and a half before it). `None` if the line is too short for a pair
    /// to stand clear of its start.
    fn row_target(&self, from: GridPos, dir: Facing) -> Option<(GridPos, Fixture, i32)> {
        let n = self.run(from, dir);
        let cell = |k: i32| (0..k).fold(from, |p, _| p + dir);
        let end = cell(n);
        if n >= 2
            && let Some(f) = self
                .rig
                .iter()
                .find(|f| f.cell == end && f.mount == Mount::Wall(dir))
        {
            return Some((cell(n - 1), *f, n + 1));
        }
        (3..=n).find_map(|k| {
            let f = self
                .rig
                .iter()
                .find(|f| f.cell == cell(k) && matches!(f.mount, Mount::Ceiling | Mount::Floor))?;
            Some((cell(k - 2), *f, n + 1))
        })
    }

    /// The rows: down the line you arrive facing, and down the longest
    /// straight stretch of your way that leads to a light.
    fn rows(&mut self) {
        let arrival = (self.floor.start, self.floor.start_facing);
        self.row(arrival.0, arrival.1, GROUP_ROW);
        // The straight stretches of your way, longest first.
        let mut stretches: Vec<(i32, GridPos, Facing)> = Vec::new();
        let mut i = 0;
        while i + 1 < self.path.len() {
            let dir = Facing::ALL
                .into_iter()
                .find(|&f| self.path[i] + f == self.path[i + 1]);
            let Some(dir) = dir else {
                break;
            };
            let mut j = i + 1;
            while j + 1 < self.path.len() && self.path[j] + dir == self.path[j + 1] {
                j += 1;
            }
            stretches.push((self.run(self.path[i], dir), self.path[i], dir));
            i = j;
        }
        stretches.sort_by_key(|&(n, p, _)| (-n, p.y, p.x));
        for (_, from, dir) in stretches {
            if (from, dir) != arrival && self.row(from, dir, GROUP_ROW + 1) {
                break;
            }
        }
    }

    /// One row down the line from `from` toward `dir`. Returns whether
    /// anything was placed.
    fn row(&mut self, from: GridPos, dir: Facing, group: u8) -> bool {
        let Some((near, light, length)) = self.row_target(from, dir) else {
            return false;
        };
        // No row of candelabra marches under the chandelier.
        if self.pieces.iter().any(|p| {
            let v = p.at() - mid(from);
            p.order.name == "chandelier"
                && v.dot(dir2(dir.right())).abs() < 0.6
                && (-0.5..length as f32).contains(&v.dot(dir2(dir)))
        }) {
            return false;
        }
        let mark = self.pieces.len();
        let hero = self.hero().map(|p| p.at());
        // The line leads to the signature if its chief piece shows from
        // the line's start.
        let eye = mid(from) - dir2(dir) * EYE_BACK;
        let leads = hero.is_some_and(|at| sees(self.map, from, dir, at).is_some());
        // No row piece stands on the chief piece's side of the line
        // within two cells of it, nor across it from the line's start.
        let covers = |me: &Planner, c: &Cand| {
            let side = |p: Vec2| (p - eye).dot(dir2(dir.right())).signum();
            hero.is_some_and(|at| c.at().distance(at) <= 2.0 && side(c.at()) == side(at))
                || me.hides_hero(from, dir, c)
        };
        // A second pair, two cells nearer, on a long line that does not
        // lead to the signature, where the row has pieces that stand:
        // four of one hanger in a line is a curtain, not a row.
        let stands = self
            .cast
            .row_vertex
            .iter()
            .any(|name| self.art(name).is_some_and(|a| a.kind == Kind::Standing));
        let pairs: &[(u8, i32)] = if length >= 5 && !leads && stands {
            &[(0, 0), (1, 2)]
        } else {
            &[(0, 0)]
        };
        for &(pair, back) in pairs {
            let a = (0..back).fold(near, |p, _| p + dir.back());
            if pair == 1 && chebyshev(a, from) < 1 {
                continue;
            }
            let edge = mid(a) + dir2(dir) * 0.5;
            for (i, side) in [dir.left(), dir.right()].into_iter().enumerate() {
                let want = edge + dir2(side) * 0.5;
                let near_want = |c: &Cand| {
                    let off = c.at() - want;
                    (off.dot(dir2(dir)).abs() < 0.05
                        && off.dot(dir2(side)).abs() < 0.2
                        && !covers(self, c))
                    .then_some(0.0)
                };
                let cells = [a, a + dir];
                let cast = self.cast;
                // On a vertex: the row's own pieces, left then right; in
                // the nearer pair the left one stands and the right one
                // hangs. By a wall: the side hanger.
                let mut names: Vec<(&'static str, Spot)> = Vec::new();
                let sides = cast.row_side.len();
                if !(pair == 1 && i == 1)
                    && let Some(&name) = cast.row_vertex.get(i % cast.row_vertex.len().max(1))
                {
                    names.push((name, Spot::Vertex));
                }
                for spot in [Spot::Hang, Spot::Vertex] {
                    for k in 0..sides {
                        names.push((cast.row_side[(pair as usize + i + k) % sides], spot));
                    }
                }
                let mut placed = false;
                for (name, spot) in names {
                    let cand = self
                        .cands(name, spot, &cells)
                        .into_iter()
                        .filter(|c| self.free(c, Role::Row))
                        .find(|c| near_want(c).is_some());
                    if let Some(cand) = cand {
                        self.put(cand, &DARK, Role::Row, group, Some(light.light_at()));
                        if let Some(piece) = self.pieces.last_mut() {
                            piece.pair = pair;
                        }
                        placed = true;
                        break;
                    }
                }
                // Neither stands nor hangs here: a ring on the wall, if
                // the wall is by the lane and in the light.
                if !placed
                    && pair == 0
                    && let Some(name) = cast.row_face
                    && !self.walk(a + side)
                {
                    let cand = self
                        .cands(name, Spot::Face, &[a])
                        .into_iter()
                        .filter(|c| c.wall == Some(side) && self.lit(c.at()) && !covers(self, c))
                        .find(|c| self.free(c, Role::Row));
                    if let Some(cand) = cand {
                        self.put(cand, &DARK, Role::Row, group, Some(light.light_at()));
                    }
                }
            }
        }
        if self.pieces.len() == mark {
            return false;
        }
        // Seen from the line's start, or from four cells before the pair
        // on a longer line.
        let to_pair = (0..40)
            .find(|&k| (0..k).fold(from, |p, _| p + dir) == near)
            .unwrap_or(0);
        let at = (0..(to_pair - 3).max(0)).fold(from, |p, _| p + dir);
        self.rows.push((from, dir, group));
        if !self.views.iter().any(|v| v.name == "row") {
            self.views.push(Shot {
                name: "row",
                at,
                facing: dir,
            });
        }
        true
    }

    /// The vignette: something lived in, 40 to 70% of the way along your
    /// way and at most a cell off it, in the light, seen as you come.
    fn vignette(&mut self) {
        let cast = self.cast;
        let Some(chief) = cast.vignette.first() else {
            return;
        };
        let n = self.path.len();
        if n < 5 {
            return;
        }
        let (lo, hi) = (
            (n as f32 * 0.4).floor() as usize,
            (n as f32 * 0.7).ceil() as usize,
        );
        let mut cells: Vec<GridPos> = Vec::new();
        for &p in &self.path[lo..hi.min(n)] {
            for q in self.around_any(p) {
                if !cells.contains(&q) {
                    cells.push(q);
                }
            }
        }
        let rate = |me: &Planner, c: &Cand| {
            let at = c.at();
            if !me.apart(at, GROUP_VIGNETTE) {
                return None;
            }
            let light = me.pool_on(at)?;
            // Deep in the light, and well seen as you come.
            let (view, ..) = me.any_look(c)?;
            Some(flat(light.light_at()).distance(at) / light.light.range * 2.0 + view)
        };
        let Some(cand) = self.best(chief, &cells, Role::Vignette, &|c| rate(self, c)) else {
            return;
        };
        let at = cand.at();
        let home = cand.cell;
        let light = self.pool_on(at).map(Fixture::light_at);
        if let Some((_, cell, facing)) = self.any_look(&cand) {
            self.views.push(Shot {
                name: "vignette",
                at: cell,
                facing,
            });
        }
        self.put(cand, chief, Role::Vignette, GROUP_VIGNETTE, light);
        let cells = self.around(home, 1);
        for part in &cast.vignette[1..] {
            let cand = self.best(part, &cells, Role::Vignette, &|c| {
                let far = c.at().distance(at);
                (far <= 0.9 && self.apart(c.at(), GROUP_VIGNETTE)).then_some(far)
            });
            if let Some(cand) = cand {
                self.put(cand, part, Role::Vignette, GROUP_VIGNETTE, light);
            }
        }
    }

    /// A few loose things, each well away from every arrangement and
    /// from the last: on the floor anywhere, on the walls and in the
    /// corners only in the light.
    fn loose(&mut self) {
        let cast = self.cast;
        if cast.loose.is_empty() {
            return;
        }
        // Every cell, in a rolled order.
        let mut cells: Vec<(f32, GridPos)> = self
            .map
            .positions()
            .filter(|&p| self.walk(p))
            .map(|p| (self.roll(p, SALT_LOOSE), p))
            .collect();
        cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut next = 0;
        for (_, q) in cells {
            if self.loose_count as usize >= MAX_LOOSE {
                break;
            }
            let part = &cast.loose[next % cast.loose.len()];
            let group = GROUP_LOOSE + self.loose_count;
            // Away from everything, the rows and the start's hanger too.
            let cand = self.best(part, &[q], Role::Loose, &|c| {
                let at = c.at();
                let dark = c.spot != Spot::Floor && !self.lit(at);
                let alone = self
                    .pieces
                    .iter()
                    .all(|p| p.at().distance(at) >= GROUPS_APART);
                (!dark && alone).then_some(self.roll(q, SALT_LOOSE + 1))
            });
            if let Some(cand) = cand {
                let light = self.light_on(cand.at()).map(Fixture::light_at);
                self.put(cand, part, Role::Loose, group, light);
                self.loose_count += 1;
                next += 1;
            }
        }
    }

    /// Thin out the fullest views until none holds more than
    /// [`VIEW_MOST`] standing and hanging pieces of [`VIEW_GROUPS`]
    /// arrangements: loose things go first, then a row's nearer pair,
    /// then the hanger by the start, then a row. Never the signature or
    /// the vignette.
    fn thin(&mut self) {
        loop {
            let worst = fullest(self.map, &self.pieces);
            if worst.standing + worst.hanging <= VIEW_MOST && worst.groups <= VIEW_GROUPS {
                return;
            }
            let rank = |p: &Piece| match (p.role, p.pair) {
                (Role::Loose, _) => 0,
                (Role::Row, 1) => 1,
                (Role::Start, _) => 2,
                (Role::Row, _) => 3,
                _ => 9,
            };
            let drop = self
                .pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    p.upright()
                        && rank(p) < 9
                        && sees(self.map, worst.at, worst.facing, p.at()).is_some()
                })
                .min_by_key(|(i, p)| (rank(p), usize::MAX - i))
                .map(|(i, _)| i);
            let Some(i) = drop else {
                return;
            };
            self.pieces.remove(i);
        }
    }
}

/// An upright prop, as the clearance rules look at it.
#[derive(Clone, Copy, Debug)]
pub struct Upright {
    /// Where its pivot is, across the ground.
    pub at: Vec2,
    pub width: f32,
    /// From how high to how high it reaches.
    pub y: (f32, f32),
    pub home: f32,
    pub swing: f32,
    /// It stands on a vertex: it may come [`VERTEX_LANE`] near a lane's
    /// middle line.
    pub vertex: bool,
    /// It hangs from the ceiling: a rib there only hides its top.
    pub hang: bool,
}

/// The points across a card of `width` at `at`, turned to `yaw`: both
/// ends, the middle and between.
fn card_points(at: Vec2, width: f32, yaw: f32) -> [Vec2; 5] {
    let a = across(yaw) * width;
    [-0.5, -0.25, 0.0, 0.25, 0.5].map(|t| at + a * t)
}

/// Whether the upright prop `u` is clear, and if not, why not: at every
/// yaw it may take (in steps of five degrees) every point of it is in the
/// open, [`WALL_GAP`] from the walls, [`EYE_CLEAR`] from the middle of
/// every cell and outside every rib, pilaster and post (`solids`, the
/// first `ribs` of which are ribs: one that hangs may pass through
/// those); and for an eye in any cell near it, looking any of the four
/// ways, no point of it as it is then turned is in view within
/// [`EYE_CLEAR`] of the eye where it stands or half way through a strafe,
/// nor (from where it stands, and through a step forward) between the eye
/// and a creature standing in a cell ahead (a rectangle
/// [`CREATURE_HALF`] either side of the lane's middle and
/// [`CREATURE_TALL`] high, up to [`CREATURE_FAR`] off).
pub fn upright_clear(map: &Map, solids: &[Bounds], ribs: usize, u: &Upright) -> Result<(), String> {
    let open = |p: Vec2| {
        let c = cell_at(p);
        map.is_walkable(c)
            && (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    let n = GridPos::new(c.x + dx, c.y + dy);
                    map.is_walkable(n) || rig::distance_to_cell(up(p, 0.0), n) >= WALL_GAP - 1e-4
                })
            })
    };
    let steps = if u.swing >= PI {
        72
    } else {
        (u.swing / (5.0 * PI / 180.0)).ceil() as i32 * 2
    };
    for k in 0..=steps {
        let yaw = if steps == 0 {
            u.home
        } else {
            u.home - u.swing + 2.0 * u.swing * k as f32 / steps as f32
        };
        for p in card_points(u.at, u.width, yaw) {
            if !open(p) {
                return Err(format!("{p} is in or against a wall at yaw {yaw}"));
            }
            let c = cell_at(p);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let n = GridPos::new(c.x + dx, c.y + dy);
                    if map.is_walkable(n) && mid(n).distance(p) < EYE_CLEAR - 1e-4 {
                        return Err(format!("{p} is too near the middle of {n:?}"));
                    }
                }
            }
            for (i, (lo, hi)) in solids.iter().enumerate() {
                if u.hang && i < ribs {
                    continue;
                }
                let inside = p.x > lo.x + 1e-3
                    && p.x < hi.x - 1e-3
                    && p.y > lo.z + 1e-3
                    && p.y < hi.z - 1e-3
                    && u.y.0 < hi.y - 1e-3
                    && u.y.1 > lo.y + 1e-3;
                if inside {
                    return Err(format!("{p} is inside the bays' {lo}..{hi}"));
                }
            }
        }
    }
    // Every eye near it.
    let home = cell_at(u.at);
    let frame = (HALF_FRAME + 5.0 * PI / 180.0).tan();
    for dy in -4..=4 {
        for dx in -4..=4 {
            let cell = GridPos::new(home.x + dx, home.y + dy);
            if !map.is_walkable(cell) {
                continue;
            }
            for facing in Facing::ALL {
                let (look, right) = (dir2(facing), dir2(facing.right()));
                let points = card_points(u.at, u.width, yaw_for(u.home, u.swing, look));
                let stand = mid(cell) - look * EYE_BACK;
                // Standing, and half way through a strafe either way.
                let mut eyes = vec![stand];
                for side in [facing.left(), facing.right()] {
                    if map.can_step(cell, side) {
                        eyes.push(stand + dir2(side) * 0.5);
                    }
                }
                let strafes = eyes.len();
                // And through a step forward, a quarter at a time.
                let forward = map.can_step(cell, facing);
                if forward {
                    eyes.extend([0.25, 0.5, 0.75].map(|s| stand + look * s));
                }
                for (k, &eye) in eyes.iter().enumerate() {
                    for p in points {
                        let v = p - eye;
                        let (ahead, side) = (v.dot(look), v.dot(right));
                        // In your face: where you stand, and as you
                        // strafe. (Stepping forward you pass a vertex's
                        // piece no nearer than its leave: the lane rule.)
                        if k < strafes
                            && v.length() < EYE_CLEAR - 1e-4
                            && ahead > 0.05
                            && side.abs() <= ahead * frame
                        {
                            return Err(format!(
                                "{p} is in the face of an eye at {eye} looking {facing:?}"
                            ));
                        }
                        // The lane: only from an eye on the lane's line.
                        if k != 0 && k < strafes {
                            continue;
                        }
                        let stepped = (eye - stand).dot(look);
                        let mut at = cell;
                        for n in 1..=3 {
                            if !map.can_step(at, facing) {
                                break;
                            }
                            at = at + facing;
                            let far = n as f32 + EYE_BACK - stepped;
                            if !(0.5..=CREATURE_FAR + 1e-3).contains(&far)
                                || ahead <= 0.05
                                || ahead >= far - 1e-3
                            {
                                continue;
                            }
                            let scale = ahead / far;
                            let mut half = CREATURE_HALF * scale;
                            if u.vertex {
                                half = half.min(VERTEX_LANE);
                            }
                            let low = EYE_HEIGHT - EYE_HEIGHT * scale;
                            let high = EYE_HEIGHT + (CREATURE_TALL - EYE_HEIGHT) * scale;
                            if side.abs() < half - 1e-4 && u.y.0 < high && u.y.1 > low {
                                return Err(format!(
                                    "{p} stands between an eye at {eye} looking {facing:?} and \
                                     a creature in {at:?}"
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Whether a floor decal about `c`, with half extents `half`, turned by
/// `yaw`, lies wholly on open floor: every cell it touches is walkable,
/// holds no panel, vent or damp patch and is not the stairs' or the cell
/// before them, no fern stands on it, and no point of it is within
/// [`FLOOR_CLEAR`] of a cell's middle.
pub fn floor_decal_clear(
    map: &Map,
    bays: &Bays,
    taken: &Taken,
    c: Vec2,
    half: Vec2,
    yaw: f32,
) -> bool {
    let reach = half.length();
    let (lo, hi) = (
        cell_at(c - Vec2::splat(reach)),
        cell_at(c + Vec2::splat(reach)),
    );
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            let n = GridPos::new(x, y);
            // How far the cell's square is from the rectangle: by its
            // middle and its half width, a little generously.
            let touches = to_rect(mid(n), c, half + Vec2::splat(0.5), yaw) < 1e-4;
            if !touches {
                continue;
            }
            // The decal's own corners and middle in this cell's square.
            let (ax, az) = (across(yaw), Vec2::new(yaw.sin(), yaw.cos()));
            let inside = [
                (-1.0, -1.0),
                (1.0, -1.0),
                (-1.0, 1.0),
                (1.0, 1.0),
                (0.0, 0.0),
            ]
            .into_iter()
            .map(|(i, j)| c + ax * half.x * i + az * half.y * j)
            .any(|p| cell_at(p) == n);
            if inside
                && (!map.is_walkable(n)
                    || taken.floors.contains(&n)
                    || taken.cells.contains(&n)
                    || bays.damp.contains(&n))
            {
                return false;
            }
            if map.is_walkable(n) && to_rect(mid(n), c, half, yaw) < FLOOR_CLEAR - 1e-4 {
                return false;
            }
        }
    }
    taken
        .ferns
        .iter()
        .all(|&(_, _, at)| to_rect(flat(at), c, half, yaw) > 0.2)
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use zrpg_core::dungeon::{GenParams, generate};
    use zrpg_core::rng::mix64;
    use zrpg_core::stage::Stage;

    use super::*;

    const SEEDS: u64 = 40;

    struct Case {
        name: String,
        theme: Theme,
        floor: Floor,
        seed: u64,
        rig: Vec<Fixture>,
        bays: Bays,
        taken: Taken,
        props: Props,
    }

    impl Case {
        fn upright(&self, p: &Piece) -> Upright {
            Upright {
                at: p.at(),
                width: p.size.x,
                y: if p.hangs() {
                    (level::WALL_HEIGHT - p.size.y, level::WALL_HEIGHT)
                } else {
                    (0.0, p.size.y)
                },
                home: p.order.home,
                swing: p.swing(),
                vertex: p.spot == Spot::Vertex,
                hang: p.hangs(),
            }
        }
    }

    /// Forty seeds of every stage at two floor sizes, each with its rig,
    /// bays, dressing and props as the game plans them.
    fn cases() -> &'static [Case] {
        static CASES: OnceLock<Vec<Case>> = OnceLock::new();
        CASES.get_or_init(|| {
            let small = GenParams::default();
            let large = GenParams {
                width: 15,
                height: 15,
                max_rooms: 7,
                room_max: 5,
                ..small
            };
            let mut out = Vec::new();
            for run in 0..SEEDS {
                for theme in Theme::ALL {
                    for (size, params) in [("small", &small), ("large", &large)] {
                        let salt = theme as u64 * 2 + u64::from(size == "large");
                        let mut floor = generate(mix64(run * 16 + salt), params);
                        floor.stage = Some(Stage {
                            theme,
                            number: 1,
                            first_floor: true,
                        });
                        let seed = rig::floor_seed(run, 100 + salt as u32);
                        let rig = rig::plan(&floor, seed, theme);
                        let bays = depth::plan(&floor, seed, theme, &rig);
                        let taken = level::taken(&floor, seed, theme, &rig, &bays);
                        let props = plan(&floor, seed, theme, &rig, &bays, &taken);
                        out.push(Case {
                            name: format!("{theme:?} {size} run {run}"),
                            theme,
                            floor,
                            seed,
                            rig,
                            bays,
                            taken,
                            props,
                        });
                    }
                }
            }
            out
        })
    }

    fn share(n: usize, of: usize) -> f32 {
        n as f32 / of.max(1) as f32
    }

    #[test]
    fn the_same_floor_gets_the_same_props() {
        for case in cases().iter().step_by(7) {
            let again = plan(
                &case.floor,
                case.seed,
                case.theme,
                &case.rig,
                &case.bays,
                &case.taken,
            );
            assert_eq!(again, case.props, "{}", case.name);
            let whole = plan_floor(&case.floor, case.seed).expect("a stage floor");
            assert_eq!(whole, case.props, "{}", case.name);
        }
        let mut bare = cases()[0].floor.clone();
        bare.stage = None;
        assert!(plan_floor(&bare, 1).is_none());
    }

    #[test]
    fn every_upright_prop_is_clear_however_it_turns() {
        for case in cases() {
            let map = &case.floor.map;
            let solids = case.bays.solids(case.seed);
            for p in case.props.pieces.iter().filter(|p| p.upright()) {
                let u = case.upright(p);
                // Both ends of the card, at every yaw it may take: in the
                // open, clear of the walls and of every cell's middle.
                let steps = (p.swing().min(PI) / (5.0 * PI / 180.0)).ceil() as i32;
                for k in -steps..=steps {
                    let yaw = p.order.home + k as f32 * 5.0 * PI / 180.0;
                    let yaw = p.order.home + wrap(yaw - p.order.home).clamp(-p.swing(), p.swing());
                    for end in [-0.5, 0.5] {
                        let e = p.at() + across(yaw) * p.size.x * end;
                        let cell = cell_at(e);
                        assert!(map.is_walkable(cell), "{}: {p:?} in rock", case.name);
                        for dy in -1..=1 {
                            for dx in -1..=1 {
                                let n = GridPos::new(cell.x + dx, cell.y + dy);
                                if map.is_walkable(n) {
                                    assert!(
                                        mid(n).distance(e) >= EYE_CLEAR - 1e-3,
                                        "{}: {p:?} by the middle of {n:?}",
                                        case.name
                                    );
                                } else {
                                    assert!(
                                        rig::distance_to_cell(up(e, 0.0), n) >= WALL_GAP - 1e-3,
                                        "{}: {p:?} in the wall {n:?}",
                                        case.name
                                    );
                                }
                            }
                        }
                    }
                }
                // The walls, the bays, your eye, and the way from your
                // eye to a creature ahead.
                let clear = upright_clear(map, &solids, case.bays.ribs.len(), &u);
                assert!(clear.is_ok(), "{}: {p:?}: {clear:?}", case.name);
            }
        }
    }

    #[test]
    fn the_clearance_rules_catch_what_they_should() {
        // A corridor running east, three cells long, and a room.
        let case = &cases()[0];
        let map = &case.floor.map;
        // A cell with a cell ahead of it.
        let (cell, facing) = map
            .positions()
            .filter(|&p| map.is_walkable(p))
            .flat_map(|p| Facing::ALL.into_iter().map(move |f| (p, f)))
            .find(|&(p, f)| map.can_step(p, f) && map.can_step(p + f, f))
            .expect("two steps in a line");
        let card = |at: Vec2, width: f32| Upright {
            at,
            width,
            y: (0.0, 0.5),
            home: 0.0,
            swing: PI,
            vertex: false,
            hang: false,
        };
        // In the middle of the lane, between you and the next cell.
        let edge = mid(cell) + dir2(facing) * 0.5;
        assert!(upright_clear(map, &[], 0, &card(edge, 0.2)).is_err());
        // Wide, on a vertex two cells ahead: its inner end is over the
        // edge of a creature beyond it, unless it has a vertex's leave.
        let (eye_cell, look, vertex) = cases()
            .iter()
            .find_map(|case| {
                let map = &case.floor.map;
                map.positions()
                    .flat_map(|p| Facing::ALL.into_iter().map(move |f| (p, f)))
                    .find(|&(p, f)| {
                        let r = f.right();
                        let cells = [p, p + f, p + f + f, p + f + r, p + f + f + r, p + r];
                        cells.iter().all(|&c| map.is_walkable(c))
                    })
                    .map(|(p, f)| {
                        let v = mid(p + f) + dir2(f) * 0.5 + dir2(f.right()) * 0.5;
                        (p, f, (map, v))
                    })
            })
            .expect("a room three cells deep");
        let (room_map, v) = vertex;
        let wide = Upright {
            y: (0.0, 0.7),
            ..card(v, VERTEX_MOST)
        };
        let err = upright_clear(room_map, &[], 0, &wide).unwrap_err();
        assert!(
            err.contains("creature"),
            "{err} (from {eye_cell:?} looking {look:?})"
        );
        let allowed = Upright {
            vertex: true,
            ..wide
        };
        assert_eq!(upright_clear(room_map, &[], 0, &allowed), Ok(()));
        // On a cell's middle.
        let err = upright_clear(map, &[], 0, &card(mid(cell), 0.2)).unwrap_err();
        assert!(err.contains("middle"), "{err}");
        // Through a wall.
        let rock = map
            .positions()
            .find(|&p| !map.is_walkable(p))
            .expect("rock");
        assert!(upright_clear(map, &[], 0, &card(mid(rock), 0.2)).is_err());
        // Inside a post that fills where it stands.
        let side = edge + dir2(facing.right()) * 0.42;
        let solid = (
            up(side, 0.0) - Vec3::splat(0.2),
            up(side, 1.0) + Vec3::splat(0.2),
        );
        if upright_clear(map, &[], 0, &card(side, 0.1)).is_ok() {
            let err = upright_clear(map, &[solid], 0, &card(side, 0.1)).unwrap_err();
            assert!(err.contains("bays"), "{err}");
            // A rib only hides the top of what hangs.
            let hanger = Upright {
                y: (0.5, 1.0),
                hang: true,
                ..card(side, 0.1)
            };
            assert!(upright_clear(map, &[solid], 1, &hanger).is_ok());
        }
    }

    #[test]
    fn nothing_stands_on_what_is_taken() {
        for case in cases() {
            let (map, taken, bays) = (&case.floor.map, &case.taken, &case.bays);
            let stairs = case.floor.stairs;
            let before = stairs + case.floor.stairs_dir.back();
            for p in &case.props.pieces {
                let name = format!("{}: {p:?}", case.name);
                // The stairs' cell, the cell before it, the arch.
                for cell in [p.cell, cell_at(p.at())] {
                    assert!(cell != stairs && cell != before, "{name}");
                }
                let along = p
                    .wall
                    .map(|dir| (p.at() - mid(p.cell)).dot(dir2(dir.right())));
                match p.spot {
                    Spot::Foot => {
                        let dir = p.wall.expect("a wall");
                        assert!(!map.is_walkable(p.cell + dir), "{name}");
                        assert!(!taken.dressed.contains(&(p.cell, dir)), "{name}");
                        if taken.lights.contains(&(p.cell, dir)) {
                            let sconce = case.rig.iter().any(|f| {
                                f.cell == p.cell
                                    && f.mount == Mount::Wall(dir)
                                    && matches!(f.kind, rig::Kind::WallTorch | rig::Kind::Candles)
                            });
                            assert!(sconce && p.size.y <= UNDER_SCONCE, "{name}");
                        }
                        assert!(
                            bays.wall_clear(p.cell, dir, along.unwrap(), p.size.x * 0.5),
                            "{name}"
                        );
                        assert!(
                            !taken.ferns.iter().any(|&(c, d, _)| c == p.cell && d == dir),
                            "{name}"
                        );
                    }
                    Spot::Face | Spot::Web => {
                        let dir = p.wall.expect("a wall");
                        assert!(!map.is_walkable(p.cell + dir), "{name}");
                        assert!(!taken.dressed.contains(&(p.cell, dir)), "{name}");
                        assert!(!taken.lights.contains(&(p.cell, dir)), "{name}");
                        assert!(
                            bays.wall_clear(p.cell, dir, along.unwrap(), p.size.x * 0.5),
                            "{name}"
                        );
                        let (low, high) =
                            (p.order.at.y - p.size.y * 0.5, p.order.at.y + p.size.y * 0.5);
                        assert!(
                            low >= DECAL_LOW - 1e-4 && high <= DECAL_HIGH + 1e-4,
                            "{name}"
                        );
                    }
                    Spot::Corner => {
                        let dir = p.wall.expect("a wall");
                        assert!(
                            !map.is_walkable(p.cell + dir)
                                && !map.is_walkable(p.cell + dir.right()),
                            "{name}"
                        );
                        assert!(!taken.corners.contains(&(p.cell, dir)), "{name}");
                        assert!(!bays.corner_taken(p.cell, dir), "{name}");
                        assert!(
                            !taken
                                .ferns
                                .iter()
                                .any(|&(c, d, _)| c == p.cell && (d == dir || d == dir.right())),
                            "{name}"
                        );
                    }
                    Spot::Vertex => {
                        // Nothing hangs by a lantern or a grate.
                        if p.hangs() {
                            for cell in [(-0.1, -0.1), (0.1, -0.1), (-0.1, 0.1), (0.1, 0.1)]
                                .map(|(dx, dy)| cell_at(p.at() + Vec2::new(dx, dy)))
                            {
                                assert!(!taken.ceilings.contains(&cell), "{name}");
                            }
                        }
                    }
                    Spot::Hang => {
                        // Nor over the lane before or after one.
                        let side = dir2(p.wall.expect("a wall"));
                        let lane = Vec2::new(side.y.abs(), side.x.abs());
                        for cell in [-0.1, 0.1].map(|d| cell_at(p.at() + lane * d - side * 0.3)) {
                            assert!(map.is_walkable(cell), "{name}");
                            assert!(!taken.ceilings.contains(&cell), "{name}");
                        }
                    }
                    Spot::Floor => {
                        assert!(
                            floor_decal_clear(
                                map,
                                bays,
                                taken,
                                p.at(),
                                p.size * 0.5,
                                p.order.home + p.order.turn
                            ),
                            "{name}"
                        );
                        for at in [p.at() + Vec2::splat(1e-3), p.at() - Vec2::splat(1e-3)] {
                            let cell = cell_at(at);
                            if map.is_walkable(cell) {
                                assert!(
                                    !taken.floors.contains(&cell) && !bays.damp.contains(&cell),
                                    "{name}"
                                );
                            }
                        }
                    }
                }
                // Corridors hold nothing that stands, but in a corner or
                // against the wall a dead end stops at.
                let room = rig::rooms(map).iter().any(|r| r.contains(&p.cell));
                if p.upright() && !p.hangs() && !room {
                    let dir = p.wall.expect("a wall");
                    let capped = !map.is_walkable(p.cell + dir.left())
                        && !map.is_walkable(p.cell + dir.right());
                    assert!(p.spot == Spot::Corner || capped, "{name}");
                }
            }
        }
    }

    #[test]
    fn floors_keep_within_their_caps() {
        let mut total = 0;
        let mut most = 0;
        for case in cases() {
            let pieces = &case.props.pieces;
            let count = |f: &dyn Fn(&Piece) -> bool| pieces.iter().filter(|p| f(p)).count();
            let name = &case.name;
            assert!(pieces.len() <= MAX_PIECES, "{name}");
            assert!(
                count(&|p| p.upright() && !p.hangs()) <= MAX_STANDING,
                "{name}"
            );
            assert!(count(&|p| p.hangs()) <= MAX_HANGING, "{name}");
            assert!(
                count(&|p| matches!(p.spot, Spot::Face | Spot::Web)) <= MAX_WALL,
                "{name}"
            );
            assert!(count(&|p| p.spot == Spot::Floor) <= MAX_FLOOR, "{name}");
            assert!(count(&|p| p.order.halo.is_some()) <= MAX_HALOS, "{name}");
            assert!(count(&|p| p.role == Role::Loose) <= MAX_LOOSE, "{name}");
            assert!(
                count(&|p| p.role == Role::Signature && p.upright() && !p.hangs())
                    <= MAX_SIGNATURE_UPRIGHT,
                "{name}"
            );
            assert!(count(&|p| p.hero) <= 1, "{name}");
            if case.theme == Theme::Haunted {
                assert!(count(&|p| RED.contains(&p.order.name)) <= MAX_RED, "{name}");
            }
            // Glowing paint: the catacombs' and the ember deep's only,
            // and little of it beyond the signature.
            let glowing = count(&|p| p.order.glow > 0.0 && p.role != Role::Signature);
            assert!(glowing <= glow_cap(case.theme), "{name}: {glowing} glow");
            // Nothing within a cell of the start.
            let start = mid(case.floor.start);
            for p in pieces {
                assert!(
                    (p.at() - start).abs().max_element() >= 1.5 - 1e-3,
                    "{name}: {p:?} by the start"
                );
            }
            // No two share an anchor; no two uprights overlap.
            for (i, a) in pieces.iter().enumerate() {
                for b in &pieces[..i] {
                    assert!(a.key != b.key, "{name}: {a:?} and {b:?}");
                    if a.upright() && b.upright() {
                        assert!(gap(&a.shape, &b.shape) >= 0.02, "{name}: {a:?} and {b:?}");
                    }
                }
            }
            total += pieces.len();
            most = most.max(pieces.len());
        }
        let typical = total as f32 / cases().len() as f32;
        println!("pieces a floor: {typical:.1} on average, {most} at most");
        assert!((6.0..=18.0).contains(&typical), "{typical} pieces a floor");
    }

    #[test]
    fn arrangements_keep_apart_and_rooms_stay_empty() {
        let (mut rooms, mut empty) = (0, 0);
        for case in cases() {
            let pieces = &case.props.pieces;
            // The signature, the vignette and each loose thing stand well
            // apart (the rows and the hanger by the start frame them).
            for (i, a) in pieces.iter().enumerate() {
                for b in &pieces[..i] {
                    let frames = |p: &Piece| matches!(p.role, Role::Row | Role::Start);
                    let loose = a.role == Role::Loose || b.role == Role::Loose;
                    if a.order.group != b.order.group && (loose || (!frames(a) && !frames(b))) {
                        assert!(
                            a.at().distance(b.at()) >= GROUPS_APART - 1e-3,
                            "{}: {a:?} by {b:?}",
                            case.name
                        );
                    }
                }
            }
            let signature: Vec<GridPos> = case.props.of(Role::Signature).map(|p| p.cell).collect();
            for room in rig::rooms(&case.floor.map) {
                let holds = |p: &Piece| {
                    let e = 1e-3;
                    [(-e, -e), (e, -e), (-e, e), (e, e)]
                        .into_iter()
                        .all(|(dx, dy)| room.contains(&cell_at(p.at() + Vec2::new(dx, dy))))
                        || (p.spot != Spot::Vertex && room.contains(&p.cell))
                };
                let bare = !pieces.iter().any(holds);
                rooms += 1;
                empty += usize::from(bare);
                // A two by two room holds nothing, unless the signature.
                if room.len() <= 4 && !signature.iter().any(|c| room.contains(c)) {
                    assert!(bare, "{}: a small room is furnished", case.name);
                }
            }
        }
        let share = share(empty, rooms);
        println!("empty rooms: {empty} of {rooms} ({share:.2})");
        assert!(share >= 1.0 / 3.0, "{share} of the rooms are empty");
    }

    #[test]
    fn what_matters_is_seen_from_your_way() {
        let n = cases().len();
        let (mut signed, mut seen, mut vignettes, mut vignettes_seen) = (0, 0, 0, 0);
        let (mut arrivals, mut framed, mut dim) = (0, 0, 0);
        let mut by_theme = [[0usize; 6]; 6];
        for case in cases() {
            let (floor, props) = (&case.floor, &case.props);
            let map = &floor.map;
            let path = path(floor);
            let looks = looks(floor, &path);
            assert_eq!(path.first(), Some(&floor.start), "{}", case.name);
            assert_eq!(path.last(), Some(&floor.stairs), "{}", case.name);
            if let Some(hero) = props.pieces.iter().find(|p| p.hero) {
                signed += 1;
                assert_eq!(hero.role, Role::Signature);
                // Seen: from a cell of your way, facing the way you walk,
                // within three cells, left of the middle or in it.
                let shown = looks.iter().any(|&(cell, facing)| {
                    sees(map, cell, facing, hero.at()).is_some_and(|(far, bearing)| {
                        far <= HERO_FAR + EYE_BACK && (HERO_LEFT..=HERO_RIGHT).contains(&bearing)
                    })
                });
                assert!(shown || !props.signature_seen, "{}", case.name);
                seen += usize::from(props.signature_seen);
                // A wide piece along a wall is seen face on.
                if let (true, Some(view)) = (props.signature_seen, props.view("signature")) {
                    let wide = hero.spot == Spot::Foot && hero.size.x >= WIDE;
                    assert!(!wide || Some(view.facing) == hero.wall, "{}", case.name);
                    let (far, bearing) =
                        sees(map, view.at, view.facing, hero.at()).expect("in view");
                    assert!(
                        far <= HERO_FAR + EYE_BACK && (HERO_LEFT..=HERO_RIGHT).contains(&bearing),
                        "{}",
                        case.name
                    );
                }
                // Its view shows it.
                let view = props.view("signature");
                assert_eq!(view.is_some(), shown || view.is_some(), "{}", case.name);
                if let Some(view) = view {
                    assert!(
                        sees(map, view.at, view.facing, hero.at()).is_some(),
                        "{}",
                        case.name
                    );
                }
            } else {
                assert_eq!(props.of(Role::Signature).count(), 0, "{}", case.name);
            }
            let vignette: Vec<&Piece> = props.of(Role::Vignette).collect();
            if let Some(chief) = vignette.first() {
                vignettes += 1;
                let shown = looks
                    .iter()
                    .any(|&(cell, facing)| sees(map, cell, facing, chief.at()).is_some());
                vignettes_seen += usize::from(shown);
                // Half way along your way, at most a cell off it.
                let at = path
                    .iter()
                    .position(|&p| chebyshev(p, chief.cell) <= 1)
                    .expect("the vignette is by your way");
                let (lo, hi) = (path.len() as f32 * 0.4 - 1.0, path.len() as f32 * 0.7 + 1.0);
                let near = path.iter().enumerate().any(|(i, &p)| {
                    chebyshev(p, chief.cell) <= 1 && (lo..=hi).contains(&(i as f32))
                });
                assert!(
                    near,
                    "{}: the vignette is at step {at} of {}",
                    case.name,
                    path.len()
                );
            }
            // The first view: a dark piece before a lit end, where the
            // line you arrive facing is three cells or more.
            let (start, facing) = (floor.start, floor.start_facing);
            let mut steps = 0;
            while map.can_step((0..steps).fold(start, |p, _| p + facing), facing) {
                steps += 1;
            }
            // (A first view with no light in it gets no dark piece: there
            // is nothing for it to stand against.)
            let lit = case.rig.iter().any(|f| {
                sees(map, start, facing, flat(f.light_at())).is_some_and(|(far, _)| far > 2.0)
            });
            dim += usize::from(steps >= 3 && !lit);
            // (The tombs have no hanger slim enough to hang by a wall.)
            if steps >= 3 && lit && !cast(case.theme).row_side.is_empty() {
                arrivals += 1;
                let dark = props.pieces.iter().filter(|p| p.upright()).any(|p| {
                    p.order.class == Class::Frame && sees(map, start, facing, p.at()).is_some()
                });
                framed += usize::from(dark);
                by_theme[case.theme as usize][4] += 1;
                by_theme[case.theme as usize][5] += usize::from(dark);
            }
            let t = &mut by_theme[case.theme as usize];
            t[0] += usize::from(props.pieces.iter().any(|p| p.hero));
            t[1] += usize::from(props.signature_seen);
            t[2] += usize::from(props.of(Role::Vignette).count() > 0);
            t[3] += usize::from(props.of(Role::Row).count() > 0);
        }
        for theme in Theme::ALL {
            let t = by_theme[theme as usize];
            println!(
                "{theme:?}: signature {}, seen {}, vignette {}, rows {}, first views {} of {}",
                t[0], t[1], t[2], t[3], t[5], t[4]
            );
        }
        println!(
            "signature on {signed} of {n}, seen on {seen}; vignette on {vignettes}, seen on              {vignettes_seen}; first views framed {framed} of {arrivals} ({dim} more have no \
             light in view)"
        );
        assert!(share(signed, n) >= 0.8, "signatures: {signed} of {n}");
        assert!(share(seen, n) >= 0.8, "signatures seen: {seen} of {n}");
        assert!(
            share(vignettes_seen, n) >= 0.7,
            "vignettes: {vignettes_seen} of {n}"
        );
        assert!(
            share(framed, arrivals) >= 0.8,
            "first views: {framed} of {arrivals}"
        );
    }

    #[test]
    fn rows_are_dark_and_leave_the_chief_piece_in_view() {
        let mut rows = 0;
        for case in cases() {
            let (props, map) = (&case.props, &case.floor.map);
            let hero = props.pieces.iter().find(|p| p.hero);
            for p in props
                .pieces
                .iter()
                .filter(|p| p.role == Role::Row || p.role == Role::Start)
            {
                rows += 1;
                // Dark, and before a light: one lights where it stands or
                // shows beyond it.
                assert_eq!(p.order.class, Class::Frame, "{}: {p:?}", case.name);
                assert!(
                    p.order.shadow_from.is_some() || !p.upright(),
                    "{}: {p:?}",
                    case.name
                );
            }
            // The hanger by the start hangs before a light in the first
            // view.
            let (start, facing) = (case.floor.start, case.floor.start_facing);
            for p in props.of(Role::Start) {
                let (near, _) = sees(map, start, facing, p.at()).expect("in the first view");
                let light = p.order.shadow_from.expect("a light");
                let (far, _) = sees(map, start, facing, flat(light)).expect("its light too");
                assert!(far > near, "{}: {p:?}", case.name);
            }
            // A signature's dark pieces stand in its light's pool.
            for p in props.of(Role::Signature) {
                if p.upright() && p.order.class == Class::Frame {
                    let light = p.order.shadow_from.expect("a light");
                    assert!(
                        flat(light).distance(p.at()) <= 1.6 + 1e-3,
                        "{}: {p:?}",
                        case.name
                    );
                }
            }
            // A row stands before the light its line leads to...
            for &(from, dir, group) in &props.rows {
                for p in props.pieces.iter().filter(|p| p.order.group == group) {
                    let along = |at: Vec2| (at - mid(from)).dot(dir2(dir));
                    let light = p.order.shadow_from.map_or(p.at(), flat);
                    assert!(
                        !p.upright() || along(light) > along(p.at()),
                        "{}: {p:?} is not before its light",
                        case.name
                    );
                }
            }
            // ...and never on the chief piece's side of its line within
            // two cells of it.
            for &(from, dir, group) in &props.rows {
                let Some(hero) = hero else {
                    break;
                };
                let eye = mid(from) - dir2(dir) * EYE_BACK;
                let side = |p: Vec2| (p - eye).dot(dir2(dir.right())).signum();
                for p in props.pieces.iter().filter(|p| p.order.group == group) {
                    assert_eq!(p.role, Role::Row, "{}", case.name);
                    assert!(
                        p.at().distance(hero.at()) > 2.0 || side(p.at()) != side(hero.at()),
                        "{}: {p:?} stands before the chief piece",
                        case.name
                    );
                }
            }
            // Where a stage's rows are all of one hanger (chains, hooks,
            // lamps), a row is one pair: four in a line are a curtain.
            let cast = cast(case.theme);
            let stands = cast.row_vertex.iter().any(|name| {
                prop_view::art(cast.place, name).is_some_and(|a| a.kind == Kind::Standing)
            });
            for &(_, _, group) in &props.rows {
                let pieces = props
                    .pieces
                    .iter()
                    .filter(|p| p.order.group == group && p.upright())
                    .count();
                assert!(
                    stands || pieces <= 2,
                    "{}: {pieces} hangers in a row",
                    case.name
                );
            }
            // No chandelier hangs on a line that holds a candelabra row,
            // nor over a corner of a cell of your way.
            if let Some(chandelier) = props.pieces.iter().find(|p| p.order.name == "chandelier") {
                let way = path(&case.floor);
                for (dx, dy) in [(-0.1, -0.1), (0.1, -0.1), (-0.1, 0.1), (0.1, 0.1)] {
                    let cell = cell_at(chandelier.at() + Vec2::new(dx, dy));
                    assert!(
                        !way.contains(&cell),
                        "{}: the chandelier is by your way",
                        case.name
                    );
                }
                for &(from, dir, group) in &props.rows {
                    let v = chandelier.at() - mid(from);
                    let (side, ahead) = (v.dot(dir2(dir.right())).abs(), v.dot(dir2(dir)));
                    let on_line = side < 0.6
                        && ahead > -0.5
                        && props
                            .pieces
                            .iter()
                            .filter(|p| p.order.group == group)
                            .any(|p| (p.at() - mid(from)).dot(dir2(dir)) > ahead - 1.0);
                    assert!(
                        !on_line,
                        "{}: the chandelier hangs on a row's line",
                        case.name
                    );
                }
            }
        }
        assert!(rows > cases().len() / 2, "{rows} row pieces in all");
    }

    #[test]
    fn the_cast_fits_its_anchors() {
        for theme in Theme::ALL {
            let cast = cast(theme);
            let art = |name: &str| {
                prop_view::art(cast.place, name)
                    .unwrap_or_else(|| panic!("{}/{name} is on no sheet", cast.place))
            };
            let parts = cast
                .signature
                .iter()
                .chain(cast.vignette)
                .chain(cast.loose)
                .chain([&cast.start]);
            for part in parts {
                assert!(!part.names.is_empty() && !part.spots.is_empty());
                for name in part.names {
                    let a = art(name);
                    let [w, _] = a.size;
                    // Some anchor of the part takes it.
                    let fits = part.spots.iter().any(|spot| match spot {
                        Spot::Vertex => {
                            matches!(a.kind, Kind::Standing | Kind::Hanging) && w <= VERTEX_MOST
                        }
                        Spot::Corner => {
                            matches!(a.kind, Kind::Standing | Kind::Hanging)
                                && w <= CORNER_FLAT_MOST
                        }
                        Spot::Foot => a.kind == Kind::Standing && w <= FOOT_MOST,
                        Spot::Face => a.kind == Kind::Wall,
                        Spot::Web => a.kind == Kind::Hanging,
                        Spot::Hang => a.kind == Kind::Hanging && w <= SIDE_HANG_MOST,
                        Spot::Floor => a.kind == Kind::Floor,
                    });
                    assert!(fits, "{}/{name} fits none of {:?}", cast.place, part.spots);
                    // Only glowing art is asked to glow.
                    assert!(part.glow == 0.0 || a.glows, "{}/{name}", cast.place);
                }
            }
            for name in cast.row_vertex {
                let a = art(name);
                assert!(matches!(a.kind, Kind::Standing | Kind::Hanging));
                assert!(a.size[0] <= VERTEX_MOST, "{name}");
            }
            for name in cast.row_side {
                let a = art(name);
                assert!(
                    a.kind == Kind::Hanging && a.size[0] <= SIDE_HANG_MOST,
                    "{name}"
                );
            }
            if let Some(name) = cast.row_face {
                assert_eq!(art(name).kind, Kind::Wall);
            }
        }
        // As placed: corner cards 0.35 or under, flats across a corner
        // 0.6, pieces at a wall's foot 0.8, side hangers 0.24.
        for case in cases() {
            for p in &case.props.pieces {
                let w = p.size.x;
                let name = format!("{}: {p:?}", case.name);
                match (p.spot, p.order.form) {
                    (Spot::Vertex, form) => {
                        assert!(
                            w <= VERTEX_MOST && form == Form::Card { swing: PI },
                            "{name}"
                        )
                    }
                    (Spot::Corner, Form::Card { swing }) => {
                        assert!(w <= CORNER_CARD_MOST && swing == CORNER_SWING, "{name}")
                    }
                    (Spot::Corner, _) => assert!(w <= CORNER_FLAT_MOST, "{name}"),
                    (Spot::Foot, Form::Card { swing }) => {
                        assert!(w <= FOOT_MOST && FOOT_SWINGS.contains(&swing), "{name}");
                        assert!(w < WIDE || swing == WIDE_SWING, "{name}");
                        // Its ends keep off the wall however it turns.
                        assert!(
                            w * 0.5 * swing.sin() <= FOOT_OUT - WALL_GAP + 1e-4,
                            "{name}"
                        );
                    }
                    (Spot::Foot, form) => assert!(w < WIDE && form == Form::Flat, "{name}"),
                    (Spot::Hang, _) => assert!(w <= SIDE_HANG_MOST && p.hangs(), "{name}"),
                    (Spot::Face | Spot::Web | Spot::Floor, form) => {
                        assert_eq!(form, Form::Decal, "{name}")
                    }
                }
                assert!(
                    prop_view::art(p.order.place, p.order.name).is_some(),
                    "{name}"
                );
                assert_eq!(p.order.scale, 1.0, "{name}");
            }
        }
    }

    #[test]
    fn no_view_is_crowded() {
        let mut worst = Fullest::default();
        let mut name = "";
        for case in cases() {
            let view = fullest(&case.floor.map, &case.props.pieces);
            assert_eq!(view, case.props.fullest, "{}", case.name);
            assert!(
                view.standing + view.hanging <= VIEW_MOST && view.groups <= VIEW_GROUPS,
                "{}: {view:?}",
                case.name
            );
            if (view.standing + view.hanging, view.groups)
                > (worst.standing + worst.hanging, worst.groups)
            {
                worst = view;
                name = &case.name;
            }
        }
        println!("the fullest view of all: {name}: {worst:?}");
    }

    #[test]
    fn a_bare_floor_has_no_props() {
        assert_eq!(Props::default().orders(), Vec::new());
        assert!(Props::default().census().starts_with("0 pieces"));
    }
}
