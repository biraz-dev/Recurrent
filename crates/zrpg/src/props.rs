//! Props in the six dungeon stages: what stands where on a stage floor.
//!
//! [`plan`] is pure, like the light rig's and the bays': the same floor,
//! seed and stage always give the same props. Its rolls use salts from 200
//! to 259. `level.rs` runs it when it builds a stage floor and hands what
//! it planned to the prop kit (`prop_view::Orders`).
//!
//! The props hang on the light rig and are staged from the way you walk
//! (the shortest way from the start to the way on), not scattered:
//!
//! - one **signature** arrangement a floor, at one of its lights (each
//!   stage its own: an offering by a brazier, a bier in candlelight, a far
//!   glow of fungus, a parlour under the moon, a store under a lantern,
//!   teeth of basalt round a lava vent), where a cell of your way, facing
//!   the way you walk, has its chief piece in frame from a cell and a
//!   half to two and a half off, left of the middle (a wide piece along a
//!   wall: face on), and out of the first view if another light will do.
//!   It is whole or it goes to the next light: its chief piece where the
//!   light falls on the floor (under a cone of light, inside the cone),
//!   nothing green within a cell of it, and its small lit piece by it,
//!   where it has one (a jar by the table, a candelabra by the shaft, a
//!   seam of lava at the columns' foot; the crypt's bier needs none). The
//!   chief piece is drawn as the stone it stands by is: it stands out by
//!   standing in its light, never by a gain of its own, and never under a
//!   sconce it would reach ([`UNDER_HOST`]). No piece wears a halo: one
//!   that should seem to shine stands at a light of the rig;
//! - one lived-in **vignette** by the middle of your way: at a wall's
//!   foot or in a corner, in the light and as near it as there is a place
//!   for, looked at left of the middle of its view (where neither your
//!   blade nor the interface covers it) and face on if it can be; in the
//!   tombs, a bowl with a flower in a real niche where one is lit and
//!   shows;
//! - **rows**: dark shapes near you, either side of a straight line that
//!   ends on a light (the line you arrive facing, and the longest your
//!   way runs down): one a cell and a half along (on your left if it will
//!   go there), one on the other side a cell further, never a pair side
//!   by side, each at least a cell and a half before the light, so they
//!   stand against it;
//! - one dark hanger near the **start**, between you and the first light,
//!   where no row frames that view already (the crypt hangs nothing, and
//!   has no rows);
//! - a **find** by the floor's accent light (a grave slab by the crypt's
//!   ghost light, a shield and a stool by the keep's cold window, fungus
//!   and a cairn at the catacombs' crystal), well away from the
//!   signature;
//! - what the stretches between them **wear**: one thing on the wall of
//!   each long corridor, a cobweb in a lit dead end, a jar in a niche of
//!   the tombs, one glowing seam in the ember deep's floor;
//! - a few **loose** things on the floors and walls, away from all of
//!   those.
//!
//! Every piece stands at an anchor ([`Spot`]) that keeps it out of the
//! lane you walk down, out of your face, out of the way from your eye to a
//! creature ahead of you (but for a wide piece on a vertex, which may hide
//! a few pixels of a creature's side: [`VERTEX_LANE`]; [`upright_clear`])
//! and off whatever the rig, the bays and the dressing took ([`Taken`]). What hangs keeps out of every
//! lane a creature walks, as the ribs do ([`SIDE_HANG_MOST`]), so it never
//! passes through a creature's body or head (what a creature holds out
//! past the lane's edge may pass behind or before it, as it passes a rib's
//! haunch or a beam's pendant). Each floor and each view holds only so
//! many: a typical floor has eight or nine pieces, and no view more than
//! five standing and three hanging, of two arrangements. A two by two
//! room holds the signature or nothing, and of the rooms the arrangements
//! leave bare one in three takes no loose thing either. What is dark is
//! drawn in the kit's dark class and stands against a light: the rows and
//! the start's hanger always have one well beyond them; within a cell of
//! a light nothing is dark, and within a cell of a flame nothing hangs.
//! What stands in an arrangement or a row throws one shadow away from its
//! light (`prop_view::thrown`).
//!
//! Where a stage's props are painted into its stone (`prop_view::INTO_STONE`:
//! the crypt's), what stands at a wall's foot or in a corner is also seated
//! there: baked as the wall behind it is at its foot and at its top
//! (`Planner::seat`), a wide piece in a strip of its own shade, and its
//! ends kept clear of the skirting of a wall beside it ([`SKIRTING_CLEAR`]).
//!
//! Every painted piece holds its illusion from every cell that sees it,
//! as the chandeliers and the hooks hung from the ceiling do, not only
//! face on: each cast says what each of its pieces is painted as
//! ([`Subject`]). A round one (a barrel, an urn, a cairn) turns fully
//! toward you and is seated with its middle half its width off its walls,
//! as a real one is; at a wall's foot only where it is slim enough to
//! leave the lane along the wall ([`ROUND_LANE`]), else in a corner, free
//! on a vertex, or (a barrel facing you) against an end wall, turning part
//! way, where no cell sees it far off its front ([`ROUND_MOST`]) and no
//! light falls on it far more strongly than on the stone behind it
//! ([`LIT_AGAINST`]). One painted from one side (a chair, a crate, a
//! table, a coffin) stands only where no cell sees it more than
//! [`FRONT_MOST`] off its front ([`seen`]): free on a vertex, turning to
//! face you, or by a wall only where nobody looks along it.
//!
//! `ZRPG_PROPS=0` leaves every floor bare, for a picture of the place
//! before its props.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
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
/// near the middle line of a lane, past the edge of a creature
/// [`CREATURE_HALF`] wide: seen two or three cells off, the widest
/// ([`VERTEX_MOST`]) hides the outer 0.056 of a creature's side behind its
/// end, about five pixels of the 320 the view is wide.
pub const VERTEX_LANE: f32 = 0.19;
/// Every upright prop keeps this clear of the walls, however it turns.
pub const WALL_GAP: f32 = 0.01;
/// What hangs keeps this clear of the walls, however it turns: clear of
/// the cornice, which stands 5 cm out at the ceiling (`level::CROWN`), by
/// a hand's width more. A censer hung a centimetre off the wall, from the
/// ceiling past that cornice, was pressed into the stone (the haunted
/// halls, run 5).
pub const HANG_CLEAR: f32 = 0.06;
/// A piece at the foot of a wall stands this far out from it; a decal on
/// a wall this far.
pub const FOOT_OUT: f32 = 0.10;
pub const DECAL_OUT: f32 = 0.012;
/// The widest piece each anchor takes.
pub const VERTEX_MOST: f32 = 0.62;
pub const CORNER_CARD_MOST: f32 = 0.35;
pub const CORNER_FLAT_MOST: f32 = 0.6;
pub const FOOT_MOST: f32 = 0.8;
/// What hangs keeps out of the lanes creatures walk, as the ribs do: no
/// point of it below `depth::CLEAR_LANE`, however it turns, comes within
/// `depth::LANE_HALF` of a cell's middle or of the line from there to the
/// middle of a cell you can step to. Creatures are drawn nearly as tall as
/// the place (`enemies::Headroom`), so anything lower in a lane would pass
/// through a body or a head. By a wall that leaves room for a hanging piece
/// this wide (between the lane and [`HANG_CLEAR`] off the wall); on a
/// vertex, between four lanes, this wide.
pub const SIDE_HANG_MOST: f32 = 0.14;
pub const VERTEX_HANG_MOST: f32 = 0.4;
/// A piece this wide or wider at a wall's foot stands only on a wall that
/// ends a view or faces the way into its room, in the middle of one face,
/// where your way does not run along it (no sliver: [`HERO_TURNED`]), and
/// turns this far toward you either way (where the stage seats its
/// pieces, not at all: it lies square along its wall).
pub const WIDE: f32 = 0.6;
pub const WIDE_SWING: f32 = 12.0 * PI / 180.0;
/// A smaller piece painted from one side at a wall's foot turns as far as
/// the first of these that keeps its ends off the wall and out of the lane
/// (the last: not at all). (A round one turns fully, seated off its wall:
/// [`Subject::Round`].)
pub const FOOT_SWINGS: [f32; 5] = [
    45.0 * PI / 180.0,
    30.0 * PI / 180.0,
    20.0 * PI / 180.0,
    WIDE_SWING,
    0.0,
];
/// A corner piece turns this far either way from the corner's diagonal.
pub const CORNER_SWING: f32 = FRAC_PI_4;
/// A round piece ([`Subject::Round`]) seated at a wall's foot or in a
/// corner turns fully toward you, a card square to your view through its
/// middle, as whoever stands in a cell near it is through that cell's:
/// the two are this far apart in depth, looked at from any of the four
/// ways, or side by side with room between them (`upright_clear`).
pub const ROUND_APART: f32 = 0.2;
/// It stands as far out from its wall as a real one would, and may come
/// this near the middle line of the lane along the wall (a vertex's piece:
/// [`VERTEX_LANE`]), past the edge of a creature walking there: one up to
/// a third of a cell wide (a jar, a stool, a cairn) stands at a wall's
/// foot; a wider one stands in a corner, where no lane runs on past it,
/// free on a vertex, or against an end wall ([`ROUND_MOST`]).
pub const ROUND_LANE: f32 = 0.17;
/// A round piece too wide to stand fully turned at a wall's foot clear of
/// the lane (a barrel, a sack of grain, a drum) stands there as a wide
/// piece does ([`WIDE`]): only on a wall that ends a view or faces the way
/// into its room, in the middle of one face, where your way does not run
/// along it. There it stands against its wall, its middle half way between
/// the wall and the edge of the lane (nearer the wall than half its width,
/// as a barrel pushed back against the stone seems), and turns toward you
/// only as far as keeps its ends off the wall and out of the lane; and
/// only where no cell you can stand in sees it, over [`SEEN_TALL`] pixels
/// tall, more than this far off its painted front ([`seen`]): from the
/// room it faces it is whole, round and solid, never a disc squashed
/// against the stone.
pub const ROUND_MOST: f32 = 40.0 * PI / 180.0;
/// A round piece against an end wall ([`ROUND_MOST`]) stands only where
/// the rig's lights fall on it at most this many times as strongly as on
/// the stone behind it ([`lit_over_wall`]). Seen against that stone, it is
/// told apart by its own dark paint: lit twice as strongly (an ember
/// deep's kettle a third of a cell from the lava vent in its cell's
/// middle, between the lava and the wall), its iron and coals burned to
/// the lit rock's own orange, and it stood as a faint ghost against the
/// glow behind it. Under a lantern in the cell's middle, or by a torch or
/// an arch along the wall, it takes at most about half as much again.
pub const LIT_AGAINST: f32 = 1.6;
/// A piece painted from one side ([`Subject::Fronted`]) stands only where
/// no cell you can stand in sees it, on screen and over [`SEEN_TALL`]
/// pixels tall, more than this far off its painted front, nor as a sliver
/// narrower than [`SLIVER_PX`] pixels of the canvas ([`seen`]). Seen from
/// further round, a chair or a crate is a card at a slant, its front
/// squashed into the stone.
pub const FRONT_MOST: f32 = 50.0 * PI / 180.0;
pub const SEEN_TALL: f32 = 8.0;
pub const SLIVER_PX: f32 = 6.0;
/// A wall decal keeps between these heights.
pub const DECAL_LOW: f32 = 0.12;
pub const DECAL_HIGH: f32 = 0.88;
/// A standing piece no taller than this may stand under a sconce; a
/// signature's chief piece no taller than [`UNDER_HOST`] under the one it
/// is set at (a bier under its candles): a hand below the sconce's foot,
/// so its bracket never meets the piece's top (the crypt's bier stood
/// half a hand above it, and from along the wall the torch's handle ran
/// into its lid).
pub const UNDER_SCONCE: f32 = 0.37;
pub const UNDER_HOST: f32 = 0.38;
/// Where a stage's pieces are seated (the module's head): an end of a
/// piece at a wall's foot keeps this far from a wall beside it, clear of
/// that wall's skirting, which stands 3.5 cm out (a candlestick laid along
/// a wall had its end sunk into the next wall's skirting, as if seen
/// through it).
pub const SKIRTING_CLEAR: f32 = 0.06;
/// No point of a floor decal lies this near a cell's middle.
pub const FLOOR_CLEAR: f32 = 0.13;
/// A view reaches this far, and half this wide (the frame's half-angle).
pub const SEES_FAR: f32 = 5.0;
pub const HALF_FRAME: f32 = 37.6 * PI / 180.0;
/// The signature's chief piece is seen within this many cells, between
/// these bearings (left of the middle, or in it), its edge this far
/// inside the frame's; best from between [`HERO_BEST`] cells off, between
/// [`HERO_BEST_LEFT`] and [`HERO_RIGHT`].
pub const HERO_FAR: f32 = 2.5;
pub const HERO_LEFT: f32 = -30.0 * PI / 180.0;
pub const HERO_RIGHT: f32 = 8.0 * PI / 180.0;
pub const HERO_EDGE: f32 = 6.0 * PI / 180.0;
pub const HERO_BEST: (f32, f32) = (1.5, 2.0);
pub const HERO_BEST_LEFT: f32 = -15.0 * PI / 180.0;
/// The chief piece, at a wall's foot, shows at least this much of its
/// face (the angle between the line to it and its wall, plus its turn):
/// no sliver.
pub const HERO_TURNED: f32 = 28.0 * PI / 180.0;
/// Where a stage seats its pieces (the module's head), a wide one at a
/// wall's foot shows at least this much of its face from your way: a
/// seated slab is a box painted face on, and seen at 28 degrees (its 12
/// degree turn and 16 of the view's) the crypt's bier was a flat card at a
/// slant, its lid sheared into the wall (it now lies square along its
/// wall: `Planner::foot_cand`). Seen nearly along its wall from anywhere,
/// on your way or off it, it was still a flat card, thinned to
/// see-through: it stands at a wall's foot only where no cell that sees it
/// sees less of its face than this (`Planner::sliver_from_way`), which in
/// a room's wall is nowhere, and otherwise free on a vertex.
pub const SEATED_WIDE_TURNED: f32 = 40.0 * PI / 180.0;
/// What stands with it keeps left of this bearing, where your blade does
/// not cover it (the blade covers the lower right of the frame, near or
/// far).
pub const BLADE_CLEAR: f32 = 16.0 * PI / 180.0;
/// And all of it this far inside the frame's edge.
pub const COMPANY_EDGE: f32 = 3.0 * PI / 180.0;
/// A whole signature's chief piece stands no further than this from its
/// light: in the bright of its pool, not at the edge of its reach.
pub const HERO_LIT: f32 = 1.5;
/// A brazier fills its corner from this far along each of its two walls
/// (it stands 0.38 in, 0.16 wide): nothing at a wall's foot reaches it.
pub const BRAZIER_CLEAR: f32 = 0.28;
/// A dark piece hangs or stands at least this many cells nearer you than
/// the light it is seen against, and no further than [`DARK_NEAR`] from
/// where its line is looked down from; within [`LIT_NEAR`] of any light
/// a piece is drawn lit, whatever it is, and nothing hangs that near a
/// flame.
pub const DARK_BEFORE: f32 = 1.5;
pub const DARK_NEAR: f32 = 2.5;
pub const LIT_NEAR: f32 = 1.0;
/// What frames a view keeps within this bearing: clear of the interface
/// down both sides of the screen.
pub const FRAME_SIDE: f32 = 24.0 * PI / 180.0;
/// The vignette stands within this of a light, in the light; by the
/// middle of your way (40 to 70% along it), or failing that between
/// these shares of it.
pub const VIGNETTE_NEAR: f32 = 1.3;
pub const VIGNETTE_SPAN: (f32, f32) = (0.25, 0.85);
/// A dark hanging lantern hangs no nearer than this to a flame or a lit
/// lantern: beside one it would look gone out.
pub const LANTERN_APART: f32 = 2.0;
/// A thrown shadow is no longer than this.
pub const SHADOW_MOST: f32 = prop_view::SHADOW_MOST;
/// A find keeps this far from the signature.
pub const FIND_APART: f32 = 3.0;
/// A dark standing piece taller than the first of these and narrower
/// than the second reads as someone standing there.
pub const FIGURE: (f32, f32) = (0.5, 0.4);
/// A view chosen to show a piece has all of it within this bearing: well
/// inside the frame.
pub const VIEW_WITHIN: f32 = 32.0 * PI / 180.0;
/// A creature is this wide and this tall, and is looked at from up to
/// this far: nothing upright stands between your eye and it. As wide as
/// the lane, and as tall as any kind is ever drawn in a stage: fitted
/// under the haunted halls' pointed ribs, less its margin
/// (`enemies::Headroom::stage`; a test holds the two together), so
/// nothing that hangs hides the top of a head or a raised blade.
pub const CREATURE_HALF: f32 = 0.3;
pub const CREATURE_TALL: f32 = 0.962;
pub const CREATURE_FAR: f32 = 2.75;

/// The most a floor holds: standing, hanging, on its walls, on its floor,
/// with a halo, and in all. No piece wears a halo: a halo stands only
/// where a light of the rig stands, so a piece that should seem to shine
/// stands at one (the candles at the crypt's candles, the fungus at the
/// catacombs' crystal).
pub const MAX_STANDING: usize = 12;
pub const MAX_HANGING: usize = 6;
pub const MAX_WALL: usize = 5;
pub const MAX_FLOOR: usize = 6;
pub const MAX_HALOS: usize = 0;
pub const MAX_PIECES: usize = 30;
/// The most uprights a signature holds, and loose things a floor.
pub const MAX_SIGNATURE_UPRIGHT: usize = 3;
pub const MAX_LOOSE: usize = 3;
/// The haunted halls hold at most this many red pieces.
pub const MAX_RED: usize = 3;
/// One arrangement stands at least this far from the next, in cells.
pub const GROUPS_APART: f32 = 3.0;
/// The most any one view holds: standing pieces, hanging pieces, and the
/// arrangements they come from.
pub const VIEW_STANDING: usize = 5;
pub const VIEW_HANGING: usize = 3;
pub const VIEW_GROUPS: usize = 2;
/// The most things a floor's corridors and dead ends wear on their walls.
pub const MAX_ACCENTS: usize = 3;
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
pub const GROUP_FIND: u8 = 9;
pub const GROUP_ACCENT: u8 = 10;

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

/// What the dressing, the rig and the way on put where on a stage floor
/// (`level.rs` notes it as it builds them): props keep off all of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taken {
    /// Wall faces that are not plain wall: a carved panel or the stage's
    /// structure surface, vines, the way on's arch.
    pub dressed: Vec<(GridPos, Facing)>,
    /// Those of them that vines hang down.
    pub vines: Vec<(GridPos, Facing)>,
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
    /// The way on's cell and the cell before it.
    pub cells: Vec<GridPos>,
}

/// Where a prop stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spot {
    /// On the corner four open cells of one room share: a card free to
    /// turn, standing or hanging, up to [`VERTEX_MOST`] wide (hanging,
    /// [`VERTEX_HANG_MOST`]).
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
    /// Hanging art flat on a wall, from its top (roots down the rock).
    Drape,
    /// On the sill of a niche the bays cut into a wall.
    Niche,
}

/// What a piece's painted subject is, which says how it may turn and where
/// it may stand: every painted piece holds its illusion from every cell
/// that sees it, as the chandeliers and the hooks hung from the ceiling do.
/// (A barrel at a wall's foot that turned a little toward you, seen from
/// along its wall, was squashed into the stone.) Each stage's cast says
/// which each of its pieces is ([`Cast::subjects`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// A body of revolution, or a heap that reads alike from every side (a
    /// barrel, an urn, a basket, a cairn, a stool, a round table, a rock
    /// with its columns): it turns fully toward you, as a chandelier does,
    /// and is seated as a real one is, with its middle at least half its
    /// width off every wall, so that turned any way it never cuts into the
    /// stone.
    Round,
    /// Painted from one side (a chair, a crate, a rack, a coffin, a slab, a
    /// shield): it stands only where it is seen within [`FRONT_MOST`] of its
    /// front, from every cell that sees it ([`seen`]); on a vertex it turns
    /// to face you, in a corner as far as the corner lets it.
    Fronted,
    /// It hangs from the ceiling, and turns freely.
    Hung,
}

/// What a prop is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Signature,
    Start,
    Row,
    Vignette,
    Loose,
    /// By the floor's accent light: something left there, to be found.
    Find,
    /// On a corridor's wall, in a dead end's corner, in the floor of your
    /// way: what the stretches between the arrangements wear.
    Accent,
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
    Niche(GridPos, Facing),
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
    /// What its painted subject is, if it stands up in the room (its
    /// cast's [`Cast::subjects`]).
    pub subject: Option<Subject>,
    shape: Shape,
    key: Key,
}

impl Piece {
    /// Whether it is a round piece seated by its walls: at a wall's foot
    /// or in a corner, turning toward you (fully, but against an end wall:
    /// [`ROUND_MOST`]).
    pub fn seated_round(&self) -> bool {
        self.subject == Some(Subject::Round) && matches!(self.spot, Spot::Foot | Spot::Corner)
    }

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

    /// Whether it is on or in a wall: a decal, a cobweb, roots, a piece in
    /// a niche.
    pub fn on_wall(&self) -> bool {
        on_wall(self.spot)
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
    /// line's start (`"row"`), the vignette from your way (`"vignette"`),
    /// a wide piece seen as near along its wall as your way sees it
    /// (`"wide"`): each only where the floor has one.
    pub views: Vec<Shot>,
    /// Whether the signature's chief piece is seen from your way.
    pub signature_seen: bool,
    /// How far the vignette's rules were loosened to place it: 0 right by
    /// a light and looked at face on; 1 anywhere in a light's pool; 2
    /// seen from along its wall; 3 from a cell further off.
    pub vignette_loosened: u8,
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
             start {}, rows {}, vignette {}, finds {}, accents {}, loose {}; fullest view {} \
             standing and {} hanging of {} groups from {:?} facing {:?}",
            self.pieces.len(),
            count(&|p| p.upright() && !p.hangs()),
            count(&|p| p.hangs()),
            count(&|p| p.on_wall()),
            count(&|p| p.spot == Spot::Floor),
            role(Role::Signature),
            if self.signature_seen { " (seen)" } else { "" },
            role(Role::Start),
            role(Role::Row),
            role(Role::Vignette),
            role(Role::Find),
            role(Role::Accent),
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
    /// Dark, as a shape before the light (where no light is right by it).
    frame: bool,
    /// It hangs aside: on no corner of a cell of your way, nor of a cell
    /// straight in from a way into its room.
    aside: bool,
    /// The arrangement is not whole without it: its small lit piece.
    needed: bool,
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
        needed: false,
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

    const fn needed(self) -> Part {
        Part {
            needed: true,
            ..self
        }
    }

    const fn glow(self, glow: f32) -> Part {
        Part { glow, ..self }
    }
}

/// What was left by a floor's accent light, to be found: the kind of
/// light it is, what stands at the foot of its wall (each with how far
/// along the wall from the light), and what lies on the floor before it.
struct Find {
    by: rig::Kind,
    stands: &'static [(Part, f32)],
    lies: Option<&'static str>,
}

/// A stage's props: its sheet, the light its signature is set at and the
/// signature's parts (the chief piece first), what its rows are made of
/// (on vertices, left then right, and hanging by a wall), what hangs near
/// the start (if anything does), its vignette (the chief piece first), its
/// loose things, what the walls of its long corridors wear, what spins in
/// the corners of its dead ends, what glows in the floor of your way, and
/// its find.
struct Cast {
    place: &'static str,
    host: (rig::Kind, rig::Role),
    signature: &'static [Part],
    row_vertex: &'static [&'static str],
    row_side: &'static [&'static str],
    start: Option<Part>,
    vignette: &'static [Part],
    loose: &'static [Part],
    wall: Option<Part>,
    web: Option<Part>,
    seam: Option<Part>,
    find: Option<Find>,
    /// What each piece that stands up in its rooms is painted as: round,
    /// from one side, or hung ([`Subject`]). Every upright piece of the
    /// cast is named here once.
    subjects: &'static [(&'static str, Subject)],
}

use Subject::{Fronted, Hung, Round};

/// A row's piece: dark, whatever it is.
const DARK: Part = part(&[], &[]).frame();

use Spot::{Corner, Drape, Face, Foot, Hang, Vertex, Web};
const FLOOR: Spot = Spot::Floor;

/// The fungus glows the green of the catacombs' shrine crystal
/// (`prop_view`'s glow tint), this strongly: its paint shows as it is,
/// lit from within, and lights nothing round it.
const FUNGUS_GLOW: f32 = 1.0;
/// Lava in a seam of the ember deep's floor glows this strongly; under
/// the kettle, at about a third of it.
const SEAM_GLOW: f32 = 6.0;
const KETTLE_GLOW: f32 = 1.8;

const TOMBS: Cast = Cast {
    place: "tombs",
    host: (rig::Kind::Brazier, rig::Role::Key),
    // (Where neither fits by a wall, its chief piece stands free on a
    // vertex, as the crypt's bier does: a table seen along its wall was a
    // sliver, a drum too wide to sit by a wall clear of the lane, `Subject`.)
    signature: &[
        part(&["offering_table", "column_drum"], &[Foot, Corner, Vertex]).listed(),
        part(&["canopic_jar"], &[Foot, Corner]).needed(),
        part(&["urn", "leaning_urn"], &[Corner, Foot]),
        part(&["pottery_shards"], &[FLOOR]),
        part(&["sand_drift_edge"], &[FLOOR]),
    ],
    row_vertex: &["hanging_lamp"],
    row_side: &[],
    start: Some(part(&["hanging_lamp"], &[Vertex]).frame()),
    vignette: &[
        part(&["reed_basket", "broken_urn"], &[Corner, Foot, Vertex]).listed(),
        part(&["leaning_urn"], &[Foot, Corner]),
    ],
    loose: &[
        part(&["sand_drift_edge"], &[FLOOR]),
        part(&["hanging_roots"], &[Corner]),
        part(&["sand_drift"], &[FLOOR]),
    ],
    wall: None,
    web: None,
    seam: None,
    find: None,
    subjects: &[
        ("offering_table", Fronted),
        ("column_drum", Round),
        ("canopic_jar", Round),
        ("urn", Round),
        ("leaning_urn", Round),
        ("reed_basket", Round),
        ("broken_urn", Round),
        ("hanging_lamp", Hung),
        ("hanging_roots", Hung),
    ],
};

/// The crypt is furnished quietly: few pieces, seated in its stone and
/// painted into it (`prop_view::INTO_STONE`). Its rooms looked better bare
/// than with what stood apart from the stone: a chain by the first view,
/// near black on a lit corner (a dark sticker); unlit candles by the bier,
/// pale spikes beside a lit sconce; a wreathed plaque on the wall, a label;
/// a knocked-over candlestick, so low that the floor's mist veiled half of
/// it, with a scatter of skull and flakes, a decal. Those are gone, and
/// with the chain everything else that hangs (the rows) and the iron rings
/// on the corridors' walls.
const CRYPT: Cast = Cast {
    place: "crypt",
    host: (rig::Kind::Candles, rig::Role::Key),
    // A bier alone in its light, at a wall's foot where nothing sees it
    // along its wall (seen so it was a flat card at a slant, thinned to
    // see-through), or else free on a vertex under its room's ring, a
    // card that faces you whichever way you come (across a corner its
    // ends would sink into both skirtings); and dust. (The bier is a
    // coffin, never a pile of skulls: skulls lie only as remains, a few on
    // the floor.)
    signature: &[
        part(&["coffin"], &[Foot, Vertex]),
        part(&["cobweb"], &[Web]),
    ],
    row_vertex: &[],
    row_side: &[],
    start: None,
    // An urn left at a wall's foot or in a corner, standing well out of
    // the mist.
    vignette: &[part(&["urn_plinth"], &[Foot, Corner])],
    loose: &[
        part(&["bone_scatter"], &[FLOOR]),
        part(&["cobweb"], &[Web]),
        part(&["cracked_slab"], &[FLOOR]),
    ],
    wall: None,
    web: Some(part(&["cobweb"], &[Web])),
    seam: None,
    find: Some(Find {
        by: rig::Kind::GhostLight,
        stands: &[(part(&["grave_slab"], &[Foot]), 0.3)],
        lies: Some("skull_scatter"),
    }),
    subjects: &[
        ("coffin", Fronted),
        ("urn_plinth", Round),
        ("grave_slab", Fronted),
    ],
};

const CATACOMBS: Cast = Cast {
    place: "catacombs",
    host: (rig::Kind::WallTorch, rig::Role::Focal),
    signature: &[
        part(&["fungus_rock"], &[Corner, Foot, Vertex]).glow(FUNGUS_GLOW),
        part(&["cairn"], &[Corner, Foot]),
        part(&["stalagmite_short"], &[Corner, Foot, Vertex]),
        part(&["pool_small"], &[FLOOR]),
        // (Too wide to hang by a wall clear of the lane.)
        part(&["stalactite_long"], &[Vertex]).by_host().frame(),
        part(&["stalactite_long"], &[Vertex]).by_host().frame(),
    ],
    row_vertex: &["stalagmite_tall", "stalagmite_short"],
    row_side: &["stalactite_long"],
    start: Some(part(&["stalactite_long"], &[Hang, Vertex]).frame()),
    vignette: &[
        part(&["cairn"], &[Corner, Foot]),
        part(&["lantern_rope"], &[Foot, Corner]).needed(),
    ],
    loose: &[
        part(&["bone_scatter"], &[FLOOR]),
        part(&["pool_small"], &[FLOOR]),
    ],
    wall: Some(part(&["roots"], &[Drape])),
    web: None,
    seam: None,
    find: Some(Find {
        by: rig::Kind::Crystal,
        stands: &[
            (part(&["fungus"], &[Foot]).glow(FUNGUS_GLOW), 0.28),
            (part(&["cairn"], &[Foot]), -0.33),
        ],
        lies: None,
    }),
    subjects: &[
        ("fungus_rock", Round),
        ("cairn", Round),
        ("stalagmite_short", Round),
        ("stalagmite_tall", Round),
        ("lantern_rope", Round),
        ("fungus", Round),
        ("stalactite_long", Hung),
    ],
};

/// The haunted halls stand no candelabra on their floors: beside the lit
/// ones on their walls (the rig's and the votives'), an iron stand with
/// cold white candles read as a black hole in the room, in the
/// signature by the shaft and in the rows alike.
const HAUNTED: Cast = Cast {
    place: "haunted",
    host: (rig::Kind::MoonGrate, rig::Role::Key),
    signature: &[
        part(&["dust_sheet", "torn_chair"], &[Foot, Corner, Vertex]).listed(),
        part(&["picture_frame", "cracked_mirror"], &[Face]),
        part(&["torn_chair"], &[Corner, Foot]),
        part(&["dust_petals"], &[FLOOR]),
        // (The chandelier is too wide to hang between four lanes.)
        part(&["censer"], &[Vertex]).by_host().frame().aside(),
    ],
    row_vertex: &[],
    // (Its censer is too wide to hang by a wall clear of the wall and of
    // the lane, `SIDE_HANG_MOST`: it hangs only on a vertex.)
    row_side: &["censer"],
    start: Some(part(&["censer"], &[Vertex]).frame()),
    vignette: &[
        part(&["side_table_teacup"], &[Corner, Foot]),
        part(&["footprints"], &[FLOOR]),
    ],
    loose: &[
        part(&["cobweb"], &[Web]),
        part(&["fallen_candle"], &[FLOOR]),
        part(&["banner"], &[Face]),
    ],
    wall: Some(part(&["picture_frame", "banner"], &[Face])),
    web: Some(part(&["cobweb"], &[Web])),
    seam: None,
    find: None,
    subjects: &[
        ("dust_sheet", Fronted),
        ("torn_chair", Fronted),
        ("side_table_teacup", Round),
        ("censer", Hung),
    ],
};

const KEEP: Cast = Cast {
    place: "keep",
    host: (rig::Kind::CeilingLantern, rig::Role::Key),
    // (Its store is a barrel by its walls where it can sit there, else free
    // on a vertex in the lantern's pool: a barrel is too wide to sit by a
    // wall clear of the lane, and most corners are its posts'. Its crates,
    // a box painted from one side, stand only where they are seen face
    // on: `Subject`.)
    signature: &[
        part(&["barrel", "crates"], &[Corner, Foot, Vertex])
            .by_host()
            .listed(),
        part(&["crates", "barrel"], &[Corner, Foot]).listed(),
        part(&["spear_rack", "grain_sacks"], &[Foot, Corner, Vertex]).listed(),
        part(&["straw_heap"], &[FLOOR]),
    ],
    row_vertex: &["chain_hook", "hanging_lantern"],
    row_side: &["chain_hook", "hanging_lantern"],
    start: Some(part(&["chain_hook"], &[Hang, Vertex]).frame()),
    vignette: &[
        part(&["barrel_tankard", "stool_bowl"], &[Corner, Foot, Vertex]).listed(),
        part(&["stool_bowl"], &[Foot, Corner]),
    ],
    loose: &[
        part(&["straw_heap"], &[FLOOR]),
        part(&["rope_peg"], &[Face]),
        part(&["broken_planks"], &[FLOOR]),
    ],
    wall: Some(part(&["rope_peg", "banner"], &[Face])),
    web: None,
    seam: None,
    // (The window shines out into the room, not on its own wall, so what
    // stands by it stands in the dark: never the helmet on its post, which
    // in the dark is someone in a hood, waiting.)
    find: Some(Find {
        by: rig::Kind::ColdWindow,
        stands: &[
            (part(&["shield"], &[Foot]), 0.33),
            (part(&["stool_bowl"], &[Foot]), -0.33),
        ],
        lies: None,
    }),
    subjects: &[
        ("crates", Fronted),
        ("barrel", Round),
        ("spear_rack", Fronted),
        ("grain_sacks", Round),
        ("barrel_tankard", Round),
        ("stool_bowl", Round),
        ("shield", Fronted),
        ("chain_hook", Hung),
        ("hanging_lantern", Hung),
    ],
};

const EMBER: Cast = Cast {
    place: "ember",
    host: (rig::Kind::LavaVent, rig::Role::Key),
    signature: &[
        part(&["basalt_columns", "broken_columns"], &[Vertex, Corner])
            .by_host()
            .listed(),
        part(&["crust_seam_small"], &[FLOOR])
            .glow(SEAM_GLOW)
            .needed(),
        part(&["broken_columns", "obsidian_shard"], &[Vertex, Corner]).by_host(),
        part(&["stalactite"], &[Vertex]).by_host().frame(),
        part(&["stalactite_wide"], &[Vertex]).by_host().frame(),
    ],
    row_vertex: &["broken_columns", "stalactite_thin"],
    row_side: &["stalactite_thin"],
    start: Some(part(&["stalactite_thin"], &[Hang, Vertex]).frame()),
    vignette: &[
        part(&["kettle_tripod", "pickaxe_rock"], &[Corner, Foot, Vertex]).listed(),
        part(&["crust_seam_small"], &[FLOOR]).glow(KETTLE_GLOW),
    ],
    loose: &[part(&["ash_embers"], &[FLOOR]).glow(SEAM_GLOW * 0.5)],
    wall: None,
    web: None,
    seam: Some(part(&["crust_seam_small"], &[FLOOR]).glow(SEAM_GLOW)),
    find: None,
    subjects: &[
        ("basalt_columns", Round),
        ("broken_columns", Round),
        ("obsidian_shard", Round),
        ("kettle_tripod", Round),
        ("pickaxe_rock", Round),
        ("stalactite", Hung),
        ("stalactite_wide", Hung),
        ("stalactite_thin", Hung),
    ],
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

/// How a cobweb `h` high, hung in the top corner of a wall ([`Spot::Web`]),
/// is baked at its corners (`prop_view::Order::shade`): as the wall behind
/// it is at its foot and at its top (`depth::wall_up`), darker under the
/// ceiling, so it takes its stone's light. (The corner's own shade, which
/// falls off within a few centimetres of it, is in the web's paint:
/// `prop_view::dust`.)
fn web_shade(h: f32) -> [f32; 4] {
    let (foot, top) = (depth::wall_up(DECAL_HIGH - h), depth::wall_up(DECAL_HIGH));
    [foot, foot, top, top]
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
    /// Your way from the start to the way on, and every view along it:
    /// each of its cells, facing the way you come into it and the way you
    /// leave it.
    path: Vec<GridPos>,
    looks: Vec<(GridPos, Facing)>,
    pieces: Vec<Piece>,
    views: Vec<Shot>,
    signature_seen: bool,
    rows: Vec<(GridPos, Facing, u8)>,
    loose_count: u8,
    /// How far the vignette's rules were loosened (an index into
    /// [`LOOSER`]).
    vignette_tier: u8,
    /// The sconce a signature's chief piece is being tried under: its
    /// cell and wall.
    under: Cell<Option<(GridPos, Facing)>>,
    /// What [`Planner::clear`] has found, by the bits of what it was
    /// asked: part after part tries the same anchors, and the answer
    /// hangs only on the floor.
    clears: RefCell<HashMap<[u32; 8], bool>>,
    /// What [`Planner::seen_beyond`] has found, by the bits of what it was
    /// asked.
    askews: RefCell<HashMap<[u32; 7], bool>>,
    /// The lines along which the candle flames on the walls are seen from
    /// your way ([`flame_lines`]): nothing stands across them.
    flames: Vec<(Vec3, Vec3)>,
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
    crate::steps::now(plan_steps(floor, seed, theme, rig, bays, taken))
}

/// [`plan`], a part a step (`steps.rs`): to the very same props.
pub(crate) async fn plan_steps(
    floor: &Floor,
    seed: u64,
    theme: Theme,
    rig: &[Fixture],
    bays: &Bays,
    taken: &Taken,
) -> Props {
    use crate::steps::pause;
    let map = &floor.map;
    let rooms = {
        let _span = crate::spans::span("props:rooms");
        rig::rooms(map)
    };
    let mut room_of = vec![None; (map.width() * map.height()) as usize];
    for (i, room) in rooms.iter().enumerate() {
        for &p in room {
            room_of[map.index(p)] = Some(i);
        }
    }
    pause().await;
    let (path, looks) = {
        let _span = crate::spans::span("props:path");
        let path = path(floor);
        let looks = looks(floor, &path);
        (path, looks)
    };
    pause().await;
    let solids = {
        let _span = crate::spans::span("props:solids");
        bays.solids(seed)
    };
    pause().await;
    let mut planner = Planner {
        floor,
        map,
        seed,
        theme,
        cast: cast(theme),
        rig,
        bays,
        taken,
        solids,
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
        vignette_tier: 0,
        under: Cell::new(None),
        clears: RefCell::new(HashMap::new()),
        askews: RefCell::new(HashMap::new()),
        flames: Vec::new(),
    };
    planner.flames = {
        let _span = crate::spans::span("props:flames");
        flame_lines(map, rig, bays, &planner.looks)
    };
    pause().await;
    planner.signature().await;
    pause().await;
    planner.vignette().await;
    pause().await;
    {
        let _span = crate::spans::span("props:rows");
        planner.rows();
    }
    pause().await;
    {
        let _span = crate::spans::span("props:start_slot");
        planner.start_slot();
    }
    pause().await;
    {
        let _span = crate::spans::span("props:finds");
        planner.finds();
    }
    pause().await;
    {
        let _span = crate::spans::span("props:accents");
        planner.accents();
    }
    pause().await;
    {
        let _span = crate::spans::span("props:empty_rooms");
        planner.empty_rooms();
    }
    pause().await;
    {
        let _span = crate::spans::span("props:loose");
        planner.loose();
    }
    pause().await;
    {
        let _span = crate::spans::span("props:thin");
        planner.thin();
    }
    pause().await;
    {
        let _span = crate::spans::span("props:wide_view");
        planner.wide_view();
    }
    let fullest = fullest(map, &planner.pieces);
    Props {
        pieces: planner.pieces,
        views: planner.views,
        signature_seen: planner.signature_seen,
        vignette_loosened: planner.vignette_tier,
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

/// The shortest way from the start to the way on, both included, keeping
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

/// Every view along `path`: each cell but the way on's, facing the way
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

/// Whether a view holds more than a view may.
pub fn crowded(view: &Fullest) -> bool {
    view.standing > VIEW_STANDING || view.hanging > VIEW_HANGING || view.groups > VIEW_GROUPS
}

/// The fullest view of `pieces`: from every cell but the way on's, every
/// way, the standing and hanging pieces in sight and the arrangements
/// they belong to (a crowded view before any that is not).
pub fn fullest(map: &Map, pieces: &[Piece]) -> Fullest {
    let key = |v: &Fullest| (crowded(v), v.standing + v.hanging, v.groups);
    let mut worst = Fullest::default();
    for cell in map
        .positions()
        .filter(|&p| map.is_walkable(p) && map.get(p) != Tile::StairsDown)
    {
        for facing in Facing::ALL {
            let view = count_view(map, pieces, cell, facing);
            if key(&view) > key(&worst) {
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

    /// Whether the fixture `f` lights the floor at `p`: its cell sees it,
    /// it is within [`LIT_WITHIN`] of its reach, and under a light that
    /// shines in a cone (a lantern, the moon through a grate or a
    /// window), inside the cone where it meets the floor.
    fn lights(&self, f: &Fixture, p: Vec2) -> bool {
        lights(self.map, f, p)
    }

    /// Whether a light reaches `p`.
    fn lit(&self, p: Vec2) -> bool {
        self.light_on(p).is_some()
    }

    /// The fixture that lights `p` best (the one it is deepest inside the
    /// reach of).
    fn light_on(&self, p: Vec2) -> Option<&Fixture> {
        self.rig
            .iter()
            .filter(|f| self.lights(f, p))
            .map(|f| (flat(f.light_at()).distance(p) / f.light.range, f))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, f)| f)
    }

    /// Whether `p` is within a light's reach, in its sight (whichever way
    /// the light shines): near enough that it shows.
    fn in_reach(&self, p: Vec2) -> bool {
        self.rig.iter().any(|f| {
            self.map.in_sight(f.cell, cell_at(p))
                && flat(f.light_at()).distance(p) <= f.light.range * LIT_WITHIN
        })
    }

    /// Whether a fixture is within `within` of `p`, in its sight.
    fn near_fixture(&self, p: Vec2, within: f32) -> bool {
        near_fixture(self.map, self.rig, p, within, false)
    }

    /// Whether a flame or a lit lantern is.
    fn flame_near(&self, p: Vec2, within: f32) -> bool {
        near_fixture(self.map, self.rig, p, within, true)
    }

    /// Whether what hangs (`hang`) from `p` would hang by a flame: within
    /// [`LIT_NEAR`] of one, in its sight. Hanging art is painted dark, to
    /// stand as a shape before a light; drawn lit beside a flame it is
    /// still dark, and with the flame beyond it, black: a hole by the fire.
    fn by_a_flame(&self, p: Vec2, hang: bool) -> bool {
        hang && self.flame_near(p, LIT_NEAR)
    }

    /// Whether a fern stands or vines hang within a cell of `p`.
    fn overgrown(&self, p: Vec2) -> bool {
        self.taken
            .ferns
            .iter()
            .any(|&(_, _, at)| flat(at).distance(p) < 1.0)
            || self
                .taken
                .vines
                .iter()
                .any(|&(q, dir)| (mid(q) + dir2(dir) * 0.5).distance(p) < 1.0)
    }

    /// Whether an upright prop `w` wide, from `y0` to `y1` up, standing at
    /// `c` and turning up to `swing` either way from `home`, is clear: of
    /// the walls and the bays at every yaw it may take, of every cell's
    /// middle, of your eye while it is in view, and of the way from your
    /// eye to a creature ahead of you.
    fn clear(&self, c: Vec2, w: f32, y: (f32, f32), home: f32, swing: f32, spot: Spot) -> bool {
        // A round piece seated at a wall's foot or in a corner, turning
        // fully toward you.
        let round = spot != Spot::Vertex && swing >= PI && y.0 < 1e-3;
        self.clear_as(c, w, y, home, swing, spot, round)
    }

    /// [`Planner::clear`], saying whether it is a round piece seated by its
    /// walls (one against an end wall turns only part way: [`ROUND_MOST`]).
    #[allow(clippy::too_many_arguments)]
    fn clear_as(
        &self,
        c: Vec2,
        w: f32,
        y: (f32, f32),
        home: f32,
        swing: f32,
        spot: Spot,
        round: bool,
    ) -> bool {
        let vertex = spot == Spot::Vertex;
        let key = [
            c.x,
            c.y,
            w,
            y.0,
            y.1,
            home,
            swing,
            f32::from(u8::from(vertex) + 2 * u8::from(round)),
        ]
        .map(f32::to_bits);
        if let Some(&known) = self.clears.borrow().get(&key) {
            return known;
        }
        let hang = y.1 >= level::WALL_HEIGHT - 1e-3;
        let clear = upright_clear(
            self.map,
            &self.solids,
            self.ribs,
            &Upright {
                at: c,
                width: w,
                y,
                home,
                swing,
                vertex,
                hang,
                round,
            },
        )
        .is_ok()
            && (hang || !hides_a_flame(&self.flames, c, w * 0.5, y.1));
        self.clears.borrow_mut().insert(key, clear);
        clear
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

    /// Whether this stage seats what stands at its walls' feet and in its
    /// corners (the module's head): where its props are painted into its
    /// stone.
    fn seats(&self) -> bool {
        prop_view::INTO_STONE.contains(&self.cast.place)
    }

    /// How a piece `h` tall, standing at a wall's foot or in a corner, is
    /// baked at its corners (`prop_view::Order::shade`): where the stage
    /// seats its pieces, as the wall behind it is at its foot and at its
    /// top (`depth::wall_up`), so its foot sits in the same shade the stone
    /// does where it meets the floor; elsewhere, as lit.
    fn seat(&self, h: f32) -> [f32; 4] {
        if !self.seats() {
            return [1.0; 4];
        }
        let (foot, top) = (depth::wall_up(0.0), depth::wall_up(h));
        [foot, foot, top, top]
    }

    /// What `name` is painted as, by its cast ([`Cast::subjects`]): from
    /// one side, where the cast does not say (a test holds every upright
    /// piece of every cast to saying).
    fn subject(&self, name: &str) -> Subject {
        subject_of(self.cast, name)
    }

    /// How far a round piece keeps its body off a wall: clear of the
    /// skirting where the stage seats its pieces, else [`WALL_GAP`].
    fn round_gap(&self) -> f32 {
        if self.seats() {
            SKIRTING_CLEAR
        } else {
            WALL_GAP
        }
    }

    /// Whether a piece painted from one side, standing at `at` of `size`,
    /// at home facing `home` and turning up to `swing` toward you, would
    /// be seen askew from any cell you can stand in ([`seen`]).
    fn askew(&self, at: Vec2, size: Vec2, home: f32, swing: f32) -> bool {
        self.seen_beyond(at, size, home, swing, FRONT_MOST)
    }

    /// Whether a piece standing at `at` of `size`, at home facing `home`
    /// and turning up to `swing` toward you, would be seen more than `most`
    /// off its painted front, or as a sliver, from any cell you can stand
    /// in ([`Seen::beyond`]).
    fn seen_beyond(&self, at: Vec2, size: Vec2, home: f32, swing: f32, most: f32) -> bool {
        if swing >= PI {
            return false;
        }
        let key = [at.x, at.y, size.x, size.y, home, swing, most].map(f32::to_bits);
        if let Some(&known) = self.askews.borrow().get(&key) {
            return known;
        }
        let reach = SEES_FAR.ceil() as i32;
        let home_cell = cell_at(at);
        let askew = (-reach..=reach).any(|dy| {
            (-reach..=reach).any(|dx| {
                let cell = GridPos::new(home_cell.x + dx, home_cell.y + dy);
                self.walk(cell)
                    && Facing::ALL.into_iter().any(|facing| {
                        seen(self.map, cell, facing, at, home, swing, size)
                            .is_some_and(|s| s.beyond(most))
                    })
            })
        });
        self.askews.borrow_mut().insert(key, askew);
        askew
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

    /// Whether a round piece `w` wide is too wide to stand fully turned at
    /// a wall's foot with the lane along the wall running past it: its
    /// middle half its width off the wall, it would reach past
    /// [`ROUND_LANE`] of the lane's middle line ([`ROUND_MOST`]).
    fn round_against(&self, w: f32) -> bool {
        w + self.round_gap() > 0.5 - ROUND_LANE + 1e-4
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
                    if !matches!(art.kind, Kind::Standing | Kind::Hanging)
                        || w > VERTEX_MOST
                        || (hang && w > VERTEX_HANG_MOST)
                    {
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
                        if !ok || self.by_a_flame(c, hang) || !self.clear(c, w, y, 0.0, PI, spot) {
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
                    // Nothing hangs by a lantern or a grate: a lantern's
                    // coffer leaves no ceiling over most of its cell.
                    if hang && self.taken.ceilings.contains(&q) {
                        continue;
                    }
                    // A round piece is a card that turns fully toward
                    // you, its middle half its width off both walls.
                    let round = !hang && self.subject(name) == Subject::Round;
                    for dir in Facing::ALL {
                        let right = dir.right();
                        if self.walk(q + dir) || self.walk(q + right) {
                            continue;
                        }
                        let card = round || w <= CORNER_CARD_MOST;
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
                        let gap = match (hang, round) {
                            (true, _) => HANG_CLEAR,
                            (false, true) => self.round_gap(),
                            (false, false) => WALL_GAP,
                        };
                        let inset = if card {
                            0.5 - gap - w * 0.5
                        } else {
                            0.5 - gap - w * 0.5 * FRAC_PI_4.cos()
                        };
                        let c = m + diagonal * inset;
                        let home = yaw_of(-diagonal);
                        let swing = match (round, card) {
                            (true, _) => PI,
                            (false, true) => CORNER_SWING,
                            (false, false) => 0.0,
                        };
                        // (What cannot turn fully, standing or hanging
                        // across the corner, stands only where it is seen
                        // within reach of its front.)
                        if self.by_a_flame(c, hang)
                            || !self.clear(c, w, y, home, swing, spot)
                            || self.askew(c, size, home, swing)
                        {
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
                                shade: if hang { [1.0; 4] } else { self.seat(h) },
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
                        // (A round piece, turning fully toward you, is
                        // never a slab along its wall.)
                        let round = self.subject(name) == Subject::Round;
                        let wide = !round && w >= WIDE;
                        // Beside the middle of its face, as far as its
                        // width lets it: room for another beside it.
                        let gap = if round { self.round_gap() } else { WALL_GAP };
                        let off = (0.5 - gap - w * 0.5).min(0.27);
                        let alongs: &[(i8, f32)] = if light {
                            // Only something short, right under a sconce;
                            // or a signature's chief piece under the
                            // sconce it is set at: a bier under its
                            // candles.
                            let host = self.under.get() == Some((q, dir)) && h <= UNDER_HOST;
                            if !self.sconce(q, dir) || (h > UNDER_SCONCE && !host) {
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
                        // A round piece too wide to stand fully turned clear
                        // of the lane stands against the wall as a wide
                        // piece does: on a wall that ends a view or faces
                        // the way into its room, in the middle of its face,
                        // where your way does not run along it
                        // (`ROUND_MOST`).
                        let against =
                            round && !light && self.round_against(w) && self.ends_a_view(q, dir);
                        for &(slot, along) in alongs {
                            // Not at the end of a wall that stops there:
                            // seen along it, the piece would seem cut
                            // into the corner.
                            let side = match slot {
                                0 => None,
                                s if s > 0 => Some(dir.right()),
                                _ => Some(dir.left()),
                            };
                            if side.is_some_and(|s| self.walk(q + s) && self.walk(q + s + dir)) {
                                continue;
                            }
                            out.extend(
                                self.foot_cand(name, q, dir, slot, along, against && slot == 0)
                                    .filter(|c| {
                                        let leaning = round
                                            && matches!(c.order.form, Form::Card { swing } if swing < PI);
                                        !(wide || leaning) || !self.sliver_from_way(c)
                                    }),
                            );
                        }
                    }
                }
                Spot::Drape => {
                    if !hang {
                        continue;
                    }
                    for dir in Facing::ALL {
                        if self.walk(q + dir) || !self.plain(q, dir, 0.0, w * 0.5) {
                            continue;
                        }
                        let c = m + dir2(dir) * (0.5 - DECAL_OUT);
                        out.push(Cand {
                            order: Order {
                                home: yaw_of(-dir2(dir)),
                                ..Order::new(place, name, Form::Decal, up(c, DECAL_HIGH - h * 0.5))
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
                // A niche is the bays', not a cell's: see `niche_cand`.
                Spot::Niche => {}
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
                                    shade: web_shade(h),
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
                            let c = m + dir2(dir) * 0.5 + dir2(side) * (0.5 - HANG_CLEAR - w * 0.5);
                            if self.by_a_flame(c, hang) || !self.clear(c, w, y, 0.0, PI, spot) {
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

    /// `name` at the foot of the wall of `q` toward `dir`, `along` its
    /// face (`slot` names which of the face's places that is). A round
    /// piece: a card that turns fully toward you, half its width out from
    /// the wall; or, `against` the wall where that will not stand clear,
    /// one that turns part way, standing only where every cell sees it
    /// within [`ROUND_MOST`] of its front. One painted from one side: a
    /// card that turns toward you as far as it can without its ends
    /// reaching the wall or the lane (a wide piece a little, a small one
    /// more), standing only where every cell sees it within [`FRONT_MOST`]
    /// of its front. `None` where it would reach a brazier in the corner, a
    /// pilaster or a recess, would not stand clear, or would be seen askew.
    fn foot_cand(
        &self,
        name: &'static str,
        q: GridPos,
        dir: Facing,
        slot: i8,
        along: f32,
        against: bool,
    ) -> Option<Cand> {
        let art = self.art(name)?;
        let [w, h] = art.size;
        let half = w * 0.5;
        // A brazier in a corner of this cell fills the ends of its two
        // walls.
        let corners = &self.taken.corners;
        if (corners.contains(&(q, dir)) && along + half > BRAZIER_CLEAR)
            || (corners.contains(&(q, dir.left())) && along - half < -BRAZIER_CLEAR)
            || !self.bays.wall_clear(q, dir, along, half)
        {
            return None;
        }
        // Where the stage seats its pieces, its ends keep clear of the
        // skirting of a wall beside it (turned, they only draw in).
        let skirted =
            |side: Facing, reach: f32| !self.walk(q + side) && reach > 0.5 - SKIRTING_CLEAR + 1e-4;
        if self.seats() && (skirted(dir.right(), along + half) || skirted(dir.left(), half - along))
        {
            return None;
        }
        let home = yaw_of(-dir2(dir));
        let size = Vec2::new(w, h);
        // A round piece turns fully toward you, its middle half its width
        // off the wall (and off a wall beside it: `clear`), where a real
        // barrel's is: seen from along its wall it is whole, not squashed
        // into the stone. Its pool of shade lies round it on open floor.
        if self.subject(name) == Subject::Round {
            let gap = self.round_gap();
            let out = half + gap;
            let c = mid(q) + dir2(dir) * (0.5 - out) + dir2(dir.right()) * along;
            let mut swing = PI;
            let mut at = c;
            if !self.clear(c, w, (0.0, h), home, PI, Spot::Foot) {
                if !against {
                    return None;
                }
                // Against its wall: its middle half way between the wall
                // and the edge of the lane, turning only as far as keeps
                // its ends off the one and out of the other, seen within
                // ROUND_MOST of its front from every cell, and lit no
                // more than LIT_AGAINST over the stone behind it.
                let out = (0.5 - ROUND_LANE + gap) * 0.5;
                let reach = out - gap - 1e-3;
                swing = (reach / half).min(1.0).asin();
                at = mid(q) + dir2(dir) * (0.5 - out) + dir2(dir.right()) * along;
                if !self.clear_as(at, w, (0.0, h), home, swing, Spot::Foot, true)
                    || self.seen_beyond(at, size, home, swing, ROUND_MOST)
                    || lit_over_wall(self.map, self.rig, at, h, dir) > LIT_AGAINST
                {
                    return None;
                }
            }
            let c = at;
            return Some(Cand {
                order: Order {
                    home,
                    ground: true,
                    shade: self.seat(h),
                    ..Order::new(self.cast.place, name, Form::Card { swing }, up(c, 0.0))
                },
                spot: Spot::Foot,
                cell: q,
                wall: Some(dir),
                kind: art.kind,
                size,
                shape: Shape::Disc(c, half),
                key: Key::Foot(q, dir, slot),
            });
        }
        let c = mid(q) + dir2(dir) * (0.5 - FOOT_OUT) + dir2(dir.right()) * along;
        // (Where the stage seats its pieces a wide one lies square along
        // its wall, as a slab set against it: turned toward you, the
        // crypt's bier stood at a slant to its wall, one end into the
        // stone, and seen along the wall it was a card, its lid sheared.)
        let swings: &[f32] = match (w >= WIDE, self.seats()) {
            (true, true) => &[0.0],
            (true, false) => &[WIDE_SWING],
            (false, _) => &FOOT_SWINGS,
        };
        let swing = swings.iter().copied().find(|&swing| {
            half * swing.sin() <= FOOT_OUT - WALL_GAP + 1e-4
                && self.clear(c, w, (0.0, h), home, swing, Spot::Foot)
        })?;
        // Painted from one side, it stands only where it is seen within
        // reach of its front.
        if self.askew(c, size, home, swing) {
            return None;
        }
        let end = across(home) * half;
        let fixed = swing == 0.0;
        Some(Cand {
            order: Order {
                home,
                ground: !fixed,
                class: if fixed { Class::Flat } else { Class::Lit },
                shade: self.seat(h),
                // A seated slab stands in a strip of its own shade, as a
                // fixed flat does: its contact pool reaches only its
                // middle.
                strip: self.seats() && w >= WIDE,
                ..Order::new(
                    self.cast.place,
                    name,
                    if fixed {
                        Form::Flat
                    } else {
                        Form::Card { swing }
                    },
                    up(c, 0.0),
                )
            },
            spot: Spot::Foot,
            cell: q,
            wall: Some(dir),
            kind: art.kind,
            size,
            shape: Shape::Bar(c - end, c + end),
            key: Key::Foot(q, dir, slot),
        })
    }

    /// `name` on the sill of the niche `r`, half way into the wall, if
    /// it fits there with 0.02 to spare at its sides and over its head.
    fn niche_cand(&self, name: &'static str, r: &depth::Recess) -> Option<Cand> {
        let art = self.art(name)?;
        let [w, h] = art.size;
        if art.kind != Kind::Standing
            || w * 0.5 + NICHE_SPARE > r.half + 1e-4
            || h + NICHE_SPARE > r.head - r.sill + 1e-4
            || self.taken.cells.contains(&r.cell)
        {
            return None;
        }
        let shelf = r.shelf();
        Some(Cand {
            order: Order {
                home: yaw_of(-dir2(r.dir)),
                ..Order::new(
                    self.cast.place,
                    name,
                    Form::Decal,
                    shelf + Vec3::Y * h * 0.5,
                )
            },
            spot: Spot::Niche,
            cell: r.cell,
            wall: Some(r.dir),
            kind: art.kind,
            size: Vec2::new(w, h),
            shape: Shape::Disc(flat(shelf), w * 0.5),
            key: Key::Niche(r.cell, r.dir),
        })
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
        let count = |f: &dyn Fn(&Piece) -> bool| self.pieces.iter().filter(|p| f(p)).count();
        let full = if upright && cand.order.hang {
            count(&|p| p.hangs()) >= MAX_HANGING
        } else if upright {
            count(&|p| p.upright() && !p.hangs()) >= MAX_STANDING
        } else if on_wall(cand.spot) {
            count(&|p| p.on_wall()) >= MAX_WALL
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
        self.ranked(part, cells, role, score).into_iter().next()
    }

    /// Every candidate for `part` among `cells`, best first: by its name
    /// (the rolled one first), then its anchor, then as `score` rates it
    /// (the lower the better; `None`: not at all).
    fn ranked(
        &self,
        part: &Part,
        cells: &[GridPos],
        role: Role,
        score: &dyn Fn(&Cand) -> Option<f32>,
    ) -> Vec<Cand> {
        let n = part.names.len();
        let first = if part.listed {
            0
        } else {
            (self.roll(self.floor.stairs, SALT_NAME + role as u64) * n as f32) as usize % n
        };
        let mut out: Vec<(usize, f32, Cand)> = Vec::new();
        let mut rank = 0;
        for k in 0..n {
            let name = part.names[(first + k) % n];
            // One of a kind in an arrangement (the dark shapes framing it
            // may come in a pair).
            if matches!(role, Role::Signature | Role::Vignette)
                && !part.frame
                && self
                    .pieces
                    .iter()
                    .any(|p| p.role == role && p.order.name == name)
            {
                continue;
            }
            for &spot in part.spots {
                for cand in self.cands(name, spot, cells) {
                    if self.free(&cand, role)
                        && let Some(s) = score(&cand)
                    {
                        out.push((rank, s, cand));
                    }
                }
                rank += 1;
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        out.into_iter().map(|(_, _, cand)| cand).collect()
    }

    /// Place `cand` as part of `role`'s arrangement `group`, dressed as
    /// `part` says and lit from `light`.
    fn put(&mut self, mut cand: Cand, part: &Part, role: Role, group: u8, light: Option<Vec3>) {
        let at = cand.at();
        let upright = cand.order.form != Form::Decal;
        // Dark, unless a light is right by it: a black shape a pace from
        // a flame would be wrong.
        let dark = part.frame && upright && !self.near_fixture(at, LIT_NEAR);
        // What stands throws one shadow, away from its light, as far as
        // the open floor goes.
        let thrown = upright
            && matches!(
                role,
                Role::Signature | Role::Start | Role::Row | Role::Vignette
            );
        let reach = light
            .filter(|_| thrown && !cand.order.hang)
            .map(|light| shadow_reach(self.map, at, light));
        let o = &mut cand.order;
        o.group = group;
        if dark {
            o.class = Class::Frame;
        }
        if thrown {
            o.shadow_from = light;
            o.shadow_most = reach.unwrap_or(0.0);
        }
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
        let subject = upright.then(|| self.subject(cand.order.name));
        self.pieces.push(Piece {
            subject,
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
    /// [`HERO_FAR`] cells, left of the middle or in it, all of it well
    /// inside the frame; best from a cell and a half to two cells off, a
    /// little left, and looking at the wall it stands against. A wide
    /// piece along its wall is seen face on or not at all: from along the
    /// wall it is a sliver.
    fn hero_look(&self, cand: &Cand) -> Option<(f32, GridPos, Facing)> {
        self.hero_looks(cand).into_iter().next()
    }

    /// Every view along your way that shows `cand` as a signature's chief
    /// piece, best first (see [`Self::hero_look`]).
    fn hero_looks(&self, cand: &Cand) -> Vec<(f32, GridPos, Facing)> {
        let wide = cand.spot == Spot::Foot && cand.size.x >= WIDE;
        let mut out: Vec<(f32, GridPos, Facing)> = self
            .looks
            .iter()
            .filter_map(|&(cell, facing)| {
                let (far, bearing) = self.shows(cell, facing, cand.at())?;
                let cells = far - EYE_BACK;
                if cells > HERO_FAR || !(HERO_LEFT..=HERO_RIGHT).contains(&bearing) {
                    return None;
                }
                // Never a sliver: a piece at a wall's foot that cannot
                // turn far is not looked at along its wall.
                if Self::turned(cand, cell, facing) < HERO_TURNED {
                    return None;
                }
                // All of it inside the frame, clear of its edge.
                if bearing.abs() + (cand.size.x * 0.5 / far).atan() > HALF_FRAME - HERO_EDGE {
                    return None;
                }
                let face_on = faced(cand.spot, cand.wall, facing);
                if wide && !face_on {
                    return None;
                }
                let cost = outside(cells, HERO_BEST.0, HERO_BEST.1)
                    + 2.0 * outside(bearing, HERO_BEST_LEFT, HERO_RIGHT)
                    + if face_on { 0.0 } else { 1.5 };
                Some((cost, cell, facing))
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// The view along your way that shows `cand` best as a vignette, and
    /// how well: near, left of the middle (with `right`, or just right of
    /// it), clear of the frame's edge (where neither your blade nor the
    /// interface covers it), and looking at its wall. Where `loose`
    /// allows it: from up to a cell further, and from along its wall, if
    /// it can turn far enough toward you to be no sliver.
    fn vignette_look(
        &self,
        cand: &Cand,
        loose: Loose,
        right: bool,
    ) -> Option<(f32, GridPos, Facing)> {
        let most = if right { HERO_RIGHT } else { 0.0 };
        self.looks
            .iter()
            .filter_map(|&(cell, facing)| {
                let (far, bearing) = self.shows(cell, facing, cand.at())?;
                let cells = far - EYE_BACK;
                let face_on = faced(cand.spot, cand.wall, facing);
                if cells > HERO_FAR + if loose.far { 1.0 } else { 0.0 }
                    || !(HERO_LEFT..=most).contains(&bearing)
                    || bearing.abs() + (cand.size.x * 0.5 / far).atan() > HALF_FRAME - HERO_EDGE
                    || !(face_on || (loose.along && !Self::edge_on(cand, facing)))
                {
                    return None;
                }
                let cost = outside(cells, 1.0, 2.0)
                    + (bearing + 0.2).abs() * 0.5
                    + if bearing > 0.0 { 1.0 } else { 0.0 }
                    + if face_on { 0.0 } else { 1.0 };
                Some((cost, cell, facing))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// What `cell`, looking toward `facing`, sees of the point `p`
    /// ([`shows`]).
    fn shows(&self, cell: GridPos, facing: Facing, p: Vec2) -> Option<(f32, f32)> {
        shows(self.map, &self.solids, cell, facing, p)
    }

    /// Whether `cand`, looked at toward `facing`, shows as a sliver: a
    /// piece at a wall's foot that cannot turn far, seen along its wall.
    /// How far toward the eye at `cell` (looking toward `facing`) a
    /// piece at a wall's foot shows its face: the angle between the line
    /// to it and its wall, plus as far as it turns toward you (a right
    /// angle: face on; anything else shows it whole).
    fn turned(cand: &Cand, cell: GridPos, facing: Facing) -> f32 {
        let (Spot::Foot, Some(wall)) = (cand.spot, cand.wall) else {
            return FRAC_PI_2;
        };
        let swing = match cand.order.form {
            Form::Card { swing } => swing,
            Form::Flat | Form::Decal => 0.0,
        };
        let eye = mid(cell) - dir2(facing) * EYE_BACK;
        let ray = (cand.at() - eye).normalize_or_zero();
        (ray.dot(dir2(wall)).abs().asin() + swing).min(FRAC_PI_2)
    }

    /// Whether a piece at a wall's foot shows as a sliver from your way:
    /// from a cell of it within two cells, looking any way (you may turn
    /// back), in view and turned less than [`HERO_TURNED`] toward the eye.
    /// A wide piece never stands where it would: walking along its wall you
    /// would see a slab end on. Where the stage seats its pieces, a seated
    /// slab is a box painted face on, and seen nearly along its wall from
    /// anywhere, on your way or off it, near or as far as anything is seen
    /// ([`SEES_FAR`]), it is a flat card at a slant, so thin its cut-out
    /// thins to see-through (the crypt's bier along a room's wall, run 5):
    /// it stands only where no cell that sees it sees it turned less than
    /// [`SEATED_WIDE_TURNED`] toward the eye.
    fn sliver_from_way(&self, cand: &Cand) -> bool {
        if self.seats() {
            let reach = SEES_FAR.ceil() as i32;
            return (-reach..=reach).any(|dy| {
                (-reach..=reach).any(|dx| {
                    let cell = GridPos::new(cand.cell.x + dx, cand.cell.y + dy);
                    self.walk(cell)
                        && Facing::ALL.into_iter().any(|facing| {
                            Self::turned(cand, cell, facing) < SEATED_WIDE_TURNED
                                && self.shows(cell, facing, cand.at()).is_some()
                        })
                })
            });
        }
        self.path.iter().any(|&cell| {
            chebyshev(cell, cand.cell) <= 2
                && Facing::ALL.into_iter().any(|facing| {
                    Self::turned(cand, cell, facing) < HERO_TURNED
                        && self.shows(cell, facing, cand.at()).is_some()
                })
        })
    }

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
                let (far, bearing) = self.shows(cell, facing, cand.at())?;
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
    /// from your way and the arrangement is whole (its chief piece in the
    /// host's own light, nothing green about it, its small lit piece by
    /// it); failing that, where it is seen; failing that, at the first
    /// host that has room. Its chief piece always stands where its host's
    /// light falls: it is drawn as the stone round it is, so out of the
    /// pool it is murk against a dark wall.
    /// (A host tried a step, `steps.rs`.)
    async fn signature(&mut self) {
        let hosts = self.hosts();
        let names = self.cast.signature[0].names.len();
        for (seen, whole) in [(true, true), (true, false), (false, true), (false, false)] {
            // The stage's own chief piece (the bier, the offering table)
            // at any host before its stand-in at the best.
            for name in 0..names {
                for host in &hosts {
                    if self.arrange(host, seen, whole, name).await {
                        return;
                    }
                }
            }
        }
    }

    /// Set the signature out at `host`, about the `name`th of its chief
    /// piece's names. With `seen`, only where the chief piece is seen from
    /// your way; with `whole`, only where the arrangement is whole.
    /// (Each reach, and each way of setting it out, a step: `steps.rs`.)
    async fn arrange(&mut self, host: &Fixture, seen: bool, whole: bool, name: usize) -> bool {
        let chief = &self.cast.signature[0];
        let hero_part = &Part {
            names: &chief.names[name..=name],
            ..*chief
        };
        let lamp = flat(host.light_at());
        // The chief piece may stand right under the sconce it is set at.
        self.under.set(match host.mount {
            Mount::Wall(dir) if self.sconce(host.cell, dir) => Some((host.cell, dir)),
            _ => None,
        });
        let rate = |me: &Planner, c: &Cand| {
            let look = me.hero_look(c);
            if seen && look.is_none() {
                return None;
            }
            let view = look.map_or(0.0, |(cost, ..)| cost);
            let far = c.at().distance(lamp);
            // In the light: where the host's light falls on the floor,
            // not only within its reach (the moon through a grate lights
            // half a cell).
            // Whole or not, where the host's light falls (in the pool a
            // lantern casts under its cone, not only within its reach).
            let pooled = me.lights(host, c.at()) || far <= LIT_NEAR;
            let lit = if whole {
                ((me.lights(host, c.at()) && far <= HERO_LIT) || far <= LIT_NEAR)
                    && !me.overgrown(c.at())
            } else {
                pooled
            };
            // A smaller piece at a wall's foot stands to one side of
            // its face: the next stands beside it.
            let alone =
                c.spot == Spot::Foot && c.size.x < 0.5 && matches!(c.key, Key::Foot(_, _, 0));
            lit.then_some(far + view + if alone { 0.3 } else { 0.0 })
        };
        for reach in [1, 2] {
            crate::steps::pause().await;
            let cells = self.around(host.cell, reach);
            let heroes = self.ranked(hero_part, &cells, Role::Signature, &|c| rate(self, c));
            self.under.set(None);
            for hero in heroes.into_iter().take(4) {
                crate::steps::pause().await;
                if self.set_out(host, hero, &cells, whole) {
                    return true;
                }
            }
        }
        self.under.set(None);
        false
    }

    /// Set the signature out about its chief piece `hero`, among `cells`,
    /// as seen from the best of the chief piece's views from your way in
    /// which it is whole (the rest stands in that view too). With
    /// `whole`, all or nothing: if its small lit piece will not fit,
    /// nothing is left standing.
    fn set_out(&mut self, host: &Fixture, hero: Cand, cells: &[GridPos], whole: bool) -> bool {
        let looks = self.hero_looks(&hero);
        if looks.is_empty() {
            let view = self.any_look(&hero).map(|(_, cell, facing)| (cell, facing));
            return self.set_out_seen(host, hero, cells, whole, view, false);
        }
        looks.into_iter().take(6).any(|(_, cell, facing)| {
            self.set_out_seen(host, hero.clone(), cells, whole, Some((cell, facing)), true)
        })
    }

    /// Set the signature out about `hero`, looked at from `view` (from
    /// your way if `seen`).
    fn set_out_seen(
        &mut self,
        host: &Fixture,
        hero: Cand,
        cells: &[GridPos],
        whole: bool,
        view: Option<(GridPos, Facing)>,
        seen: bool,
    ) -> bool {
        let cast = self.cast;
        let light = host.light_at();
        let lamp = flat(light);
        let hero_part = &cast.signature[0];
        let (mark, views) = (self.pieces.len(), self.views.len());
        let at = hero.at();
        let hero_name = hero.order.name;
        self.signature_seen = seen;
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
            piece.order.class = Class::Hero;
        }
        let mut lacking = false;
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
                // What stands is seen with the chief piece: all of it
                // well inside its view, not hidden behind it, and not so
                // far right that your blade covers it.
                let stands = upright && !c.order.hang;
                if stands && let Some((cell, facing)) = view {
                    let (far, bearing) = me.shows(cell, facing, c.at())?;
                    let half = (c.size.x * 0.5 / far).atan();
                    if me.behind_hero(cell, facing, c)
                        || bearing.abs() + half > HALF_FRAME - COMPANY_EDGE
                        || bearing > BLADE_CLEAR
                    {
                        return None;
                    }
                }
                if part.aside && me.on_axis(c.at()) {
                    return None;
                }
                // What is painted dark (a cobweb) only where a light
                // reaches the wall it is on.
                if !upright && c.kind == Kind::Hanging && !me.in_reach(c.at()) {
                    return None;
                }
                // A tall dark shard alone reads as someone standing
                // there: only against the columns.
                if c.order.name == "obsidian_shard"
                    && (hero_name != "basalt_columns" || c.at().distance(at) > 1.1)
                {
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
                    // By the light, on the side it is looked at from; the
                    // small lit piece right by it, in its light.
                    Near::Host => {
                        let far = c.at().distance(lamp);
                        let lit = far <= LIT_NEAR || me.lights(host, c.at());
                        (far <= 1.6 && (lit || !(part.needed && whole)))
                            .then_some(far + 0.3 * c.at().distance(eye))
                    }
                }
            };
            match self.best(part, cells, Role::Signature, &|c| rate(self, c)) {
                Some(cand) => self.put(cand, part, Role::Signature, GROUP_SIGNATURE, Some(light)),
                None => lacking |= part.needed,
            }
        }
        if whole && lacking {
            self.pieces.truncate(mark);
            self.views.truncate(views);
            self.signature_seen = false;
            return false;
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

    /// Whether `cand`, seen from `from` looking toward `dir`, stands
    /// behind the signature's chief piece, hidden by it.
    fn behind_hero(&self, from: GridPos, dir: Facing, cand: &Cand) -> bool {
        let Some(hero) = self.hero() else {
            return false;
        };
        let eye = mid(from) - dir2(dir) * EYE_BACK;
        let span = |p: Vec2, w: f32| {
            let v = p - eye;
            let bearing = v.dot(dir2(dir.right())).atan2(v.dot(dir2(dir)));
            let half = (w * 0.5 / v.length().max(0.1)).atan();
            (bearing - half, bearing + half, v.length())
        };
        let (a0, a1, near) = span(hero.at(), hero.size.x);
        let (b0, b1, far) = span(cand.at(), cand.size.x);
        // A third of it or more behind the chief piece.
        let hidden = (b1.min(a1) - b0.max(a0)).max(0.0);
        far > near && hidden * 3.0 >= b1 - b0
    }

    /// One dark hanger near the start, between you and the first light:
    /// beside the line you arrive facing, a cell and a half or two and a
    /// half off, to the left if it can be, with a light at least
    /// [`DARK_BEFORE`] cells beyond it in the same view.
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
        let Some(part) = self.cast.start else {
            return;
        };
        let eye = mid(start) - dir2(facing) * EYE_BACK;
        // The nearest light far enough beyond the hanger, in the same
        // view.
        let beyond = |me: &Planner, far: f32| {
            me.rig
                .iter()
                .filter_map(|f| {
                    let (d, _) = sees(me.map, start, facing, flat(f.light_at()))?;
                    (d >= far + DARK_BEFORE).then_some((d, f.light_at()))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, at)| at)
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
                        && bearing(eye, facing, c.at()).abs() <= FRAME_SIDE
                        && beyond(self, c.at().distance(eye)).is_some()
                        && !self.hides_hero(start, facing, c))
                    .then_some(0.0)
                });
                if let Some(cand) = cand {
                    let light = beyond(self, cand.at().distance(eye));
                    self.put(cand, &part, Role::Start, GROUP_START, light);
                    return;
                }
            }
        }
    }

    /// The light a straight line from `from` toward `dir` leads to, and
    /// how far along the line it is: a light on the wall the line ends
    /// at, or one over or in a cell of the line.
    fn row_light(&self, from: GridPos, dir: Facing) -> Option<(Fixture, f32)> {
        let n = self.run(from, dir);
        let cell = |k: i32| (0..k).fold(from, |p, _| p + dir);
        let along = |f: &Fixture| (flat(f.light_at()) - mid(from)).dot(dir2(dir));
        let end = cell(n);
        if let Some(f) = self
            .rig
            .iter()
            .find(|f| f.cell == end && f.mount == Mount::Wall(dir))
        {
            return Some((*f, along(f)));
        }
        (3..=n).find_map(|k| {
            let f = self
                .rig
                .iter()
                .find(|f| f.cell == cell(k) && matches!(f.mount, Mount::Ceiling | Mount::Floor))?;
            Some((*f, along(f)))
        })
    }

    /// The straight stretches of your way: where in it each starts and
    /// ends, and the way it runs.
    fn stretches(&self) -> Vec<(usize, usize, Facing)> {
        let mut out = Vec::new();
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
            out.push((i, j, dir));
            i = j;
        }
        out
    }

    /// The long corridors: every straight run of three cells or more
    /// outside the rooms, as you walk it (those of your way first, in the
    /// way you walk them; then the rest, longest first, from their
    /// northern or western end).
    fn corridors(&self) -> Vec<(Vec<GridPos>, Facing)> {
        let corridor =
            |q: GridPos| self.walk(q) && self.room(q).is_none() && !self.taken.cells.contains(&q);
        let mut out: Vec<(Vec<GridPos>, Facing)> = Vec::new();
        for (i, j, dir) in self.stretches() {
            for run in self.path[i..=j].split(|&q| !corridor(q)) {
                if run.len() >= 3 {
                    out.push((run.to_vec(), dir));
                }
            }
        }
        let mut rest: Vec<(Vec<GridPos>, Facing)> = Vec::new();
        for q in self.map.positions().filter(|&q| corridor(q)) {
            for dir in [Facing::East, Facing::South] {
                if corridor(q + dir.back()) && self.map.can_step(q, dir.back()) {
                    continue;
                }
                let mut run = vec![q];
                while let Some(&last) = run.last()
                    && self.map.can_step(last, dir)
                    && corridor(last + dir)
                {
                    run.push(last + dir);
                }
                let on_way = out
                    .iter()
                    .any(|(r, _)| run.iter().filter(|c| r.contains(c)).count() >= 2);
                if run.len() >= 3 && !on_way {
                    rest.push((run, dir));
                }
            }
        }
        rest.sort_by_key(|(run, _)| (usize::MAX - run.len(), run[0].y, run[0].x));
        out.extend(rest);
        out
    }

    /// The rows: down the line you arrive facing, and down the longest
    /// straight stretch of your way that leads to a light.
    fn rows(&mut self) {
        let arrival = (self.floor.start, self.floor.start_facing);
        self.row(arrival.0, arrival.1, GROUP_ROW);
        // The straight stretches of your way, longest first.
        let mut stretches: Vec<(i32, GridPos, Facing)> = self
            .stretches()
            .into_iter()
            .map(|(i, _, dir)| (self.run(self.path[i], dir), self.path[i], dir))
            .collect();
        stretches.sort_by_key(|&(n, p, _)| (-n, p.y, p.x));
        for (_, from, dir) in stretches {
            if (from, dir) != arrival && self.row(from, dir, GROUP_ROW + 1) {
                break;
            }
        }
    }

    /// One row down the line from `from` toward `dir`: dark shapes near
    /// you, against the light the line leads to. One piece on one side, a
    /// cell and a half along (the left, if it will go there; nothing
    /// stands on the right so near you, where your blade is); on a line
    /// long enough, one more on the other side a cell further. Never a
    /// pair side by side, and each at least [`DARK_BEFORE`] cells before
    /// the light. Returns whether anything was placed.
    fn row(&mut self, from: GridPos, dir: Facing, group: u8) -> bool {
        let Some((light, reach)) = self.row_light(from, dir) else {
            return false;
        };
        let mark = self.pieces.len();
        let hero = self.hero().map(|p| p.at());
        let eye = mid(from) - dir2(dir) * EYE_BACK;
        // No row piece stands on the chief piece's side of the line
        // within two cells of it, nor across it from the line's start.
        let covers = |me: &Planner, c: &Cand| {
            let side = |p: Vec2| (p - eye).dot(dir2(dir.right())).signum();
            hero.is_some_and(|at| c.at().distance(at) <= 2.0 && side(c.at()) == side(at))
                || me.hides_hero(from, dir, c)
        };
        let cast = self.cast;
        let mut first: Option<Facing> = None;
        for (pair, k) in [(0u8, 1), (1, 2)] {
            let ahead = k as f32 + 0.5;
            if reach - ahead < DARK_BEFORE - 1e-3 || ahead > DARK_NEAR + 1e-3 {
                break;
            }
            let sides = match (pair, first) {
                (0, _) => vec![dir.left(), dir.right()],
                (_, Some(side)) => vec![side.back()],
                (_, None) => break,
            };
            let a = (0..k).fold(from, |p, _| p + dir);
            let edge = mid(a) + dir2(dir) * 0.5;
            'sides: for side in sides {
                let left = side == dir.left();
                let i = usize::from(!left);
                let want = edge + dir2(side) * 0.5;
                let fits = |me: &Planner, c: &Cand| {
                    let off = c.at() - want;
                    off.dot(dir2(dir)).abs() < 0.05
                        && off.dot(dir2(side)).abs() < 0.2
                        && bearing(eye, dir, c.at()).abs() <= FRAME_SIDE
                        && !covers(me, c)
                        // No dead lantern beside a flame.
                        && !(c.order.name == "hanging_lantern"
                            && me.flame_near(c.at(), LANTERN_APART))
                        // So near you, nothing stands on the right.
                        && (pair > 0 || left || c.order.hang)
                };
                // On a vertex: the row's own pieces, left then right. By
                // a wall: the side hangers.
                let mut names: Vec<(&'static str, Spot)> = Vec::new();
                if let Some(&name) = cast.row_vertex.get(i % cast.row_vertex.len().max(1)) {
                    names.push((name, Spot::Vertex));
                }
                let sides = cast.row_side.len();
                for spot in [Spot::Hang, Spot::Vertex] {
                    for n in 0..sides {
                        names.push((cast.row_side[(i + n) % sides], spot));
                    }
                }
                for (name, spot) in names {
                    let cand = self
                        .cands(name, spot, &[a, a + dir])
                        .into_iter()
                        .filter(|c| self.free(c, Role::Row))
                        .find(|c| fits(self, c));
                    if let Some(cand) = cand {
                        self.put(cand, &DARK, Role::Row, group, Some(light.light_at()));
                        if let Some(piece) = self.pieces.last_mut() {
                            piece.pair = pair;
                        }
                        first = first.or(Some(side));
                        break 'sides;
                    }
                }
            }
        }
        if self.pieces.len() == mark {
            return false;
        }
        // Seen from the line's start.
        self.rows.push((from, dir, group));
        if !self.views.iter().any(|v| v.name == "row") {
            self.views.push(Shot {
                name: "row",
                at: from,
                facing: dir,
            });
        }
        true
    }

    /// The vignette: something lived in, 40 to 70% of the way along your
    /// way and at most a cell off it: at a wall's foot or in a corner,
    /// right by a light and in it, seen as you come where neither your
    /// blade nor the interface covers it, and never along its wall. A
    /// vignette that needs its second piece (a cairn its lamp) stands
    /// with it or not at all.
    /// (A way of placing it tried a step, `steps.rs`.)
    async fn vignette(&mut self) {
        let cast = self.cast;
        let n = self.path.len();
        if n < 5 {
            return;
        }
        if self.niche_vignette().await {
            return;
        }
        let Some(chief) = cast.vignette.first() else {
            return;
        };
        // By the middle of your way, a cell off it at most; failing
        // that, by more of it, and (in a room) two cells off it.
        let spans = {
            let span = |lo: f32, hi: f32, wide: bool| {
                let (lo, hi) = (
                    (n as f32 * lo).floor() as usize,
                    (n as f32 * hi).ceil() as usize,
                );
                let mut cells: Vec<GridPos> = Vec::new();
                for &p in &self.path[lo..hi.min(n)] {
                    let mut about = self.around_any(p);
                    if wide && self.room(p).is_some() {
                        about.extend(self.around(p, 2));
                    }
                    for q in about {
                        if !cells.contains(&q) {
                            cells.push(q);
                        }
                    }
                }
                cells
            };
            [
                span(0.4, 0.7, false),
                span(VIGNETTE_SPAN.0, VIGNETTE_SPAN.1, true),
            ]
        };
        // The best place there is: right by a light and looked at face
        // on; failing that, further into its pool; from along its wall;
        // from a cell further off.
        // (All of that left of the middle of its view, before any of
        // it just right of the middle.)
        let spans = &spans;
        let tries: Vec<_> = [false, true]
            .into_iter()
            .flat_map(|right| {
                LOOSER
                    .into_iter()
                    .flat_map(move |loose| spans.iter().map(move |cells| (loose, cells, right)))
            })
            .collect();
        for (loose, cells, right) in tries {
            crate::steps::pause().await;
            let rate = |me: &Planner, c: &Cand| {
                let at = c.at();
                if !me.apart(at, GROUP_VIGNETTE) {
                    return None;
                }
                // In a light: where it falls on the floor (in the haunted
                // halls, whose moon falls in narrow shafts, within its
                // reach), and of the nearest that does, how near.
                let light = me
                    .rig
                    .iter()
                    .filter(|f| {
                        if me.theme == Theme::Haunted {
                            me.map.in_sight(f.cell, cell_at(at))
                                && flat(f.light_at()).distance(at) <= f.light.range * LIT_WITHIN
                        } else {
                            me.lights(f, at)
                        }
                    })
                    .map(|f| flat(f.anchor()).distance(at))
                    .filter(|d| loose.pool || *d <= VIGNETTE_NEAR)
                    .min_by(f32::total_cmp)?;
                let (view, ..) = me.vignette_look(c, loose, right)?;
                Some(light + view)
            };
            let chiefs = self.ranked(chief, cells, Role::Vignette, &|c| rate(self, c));
            for cand in chiefs.into_iter().take(6) {
                crate::steps::pause().await;
                let (mark, at, home) = (self.pieces.len(), cand.at(), cand.cell);
                let light = self.light_on(at).map(Fixture::light_at);
                let look = self.vignette_look(&cand, loose, right);
                self.put(cand, chief, Role::Vignette, GROUP_VIGNETTE, light);
                let cells = self.around(home, 1);
                let mut lacking = false;
                for part in &cast.vignette[1..] {
                    let cand = self.best(part, &cells, Role::Vignette, &|c| {
                        let far = c.at().distance(at);
                        (far <= 0.9 && self.apart(c.at(), GROUP_VIGNETTE)).then_some(far)
                    });
                    match cand {
                        Some(cand) => self.put(cand, part, Role::Vignette, GROUP_VIGNETTE, light),
                        None => lacking |= part.needed,
                    }
                }
                if lacking {
                    self.pieces.truncate(mark);
                    continue;
                }
                if let Some((_, cell, facing)) = look {
                    self.views.push(Shot {
                        name: "vignette",
                        at: cell,
                        facing,
                    });
                }
                self.vignette_tier = LOOSER.iter().position(|l| *l == loose).unwrap_or(0) as u8;
                return;
            }
        }
    }

    /// The tombs' vignette, where the floor has the place for it: a bowl
    /// with a flower on the sill of a real niche (the bays') by the
    /// middle of your way, in the light, seen face on as you come (a lit
    /// niche before a dark one). Returns whether it was placed.
    /// (A niche a step, `steps.rs`.)
    async fn niche_vignette(&mut self) -> bool {
        if self.theme != Theme::Tombs {
            return false;
        }
        let n = self.path.len();
        let (lo, hi) = (
            (n as f32 * 0.4).floor() as usize,
            (n as f32 * 0.7).ceil() as usize,
        );
        let span = &self.path[lo..hi.min(n)];
        let mut best: Option<(f32, Cand, GridPos, Facing)> = None;
        for r in self.bays.niches() {
            if !span.iter().any(|&p| chebyshev(p, r.cell) <= 1) {
                continue;
            }
            crate::steps::pause().await;
            let Some(cand) = self.niche_cand(NICHE_BOWL, r) else {
                continue;
            };
            let face = mid(r.cell) + dir2(r.dir) * 0.45;
            if !self.free(&cand, Role::Vignette)
                || !self.apart(cand.at(), GROUP_VIGNETTE)
                || !self.lit(face)
            {
                continue;
            }
            let look = self
                .looks
                .iter()
                .filter_map(|&(cell, facing)| {
                    let (far, bearing) = sees(self.map, cell, facing, face)?;
                    let cells = far - EYE_BACK;
                    (facing == r.dir
                        && cells <= HERO_FAR
                        && (HERO_LEFT..=HERO_RIGHT).contains(&bearing))
                    .then_some((cells + bearing.abs(), cell, facing))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((cost, cell, facing)) = look else {
                continue;
            };
            let cost = cost
                + if r.glow == depth::Glow::Warm {
                    0.0
                } else {
                    1.0
                };
            if best.as_ref().is_none_or(|b| cost < b.0) {
                best = Some((cost, cand, cell, facing));
            }
        }
        let Some((_, cand, cell, facing)) = best else {
            return false;
        };
        self.views.push(Shot {
            name: "vignette",
            at: cell,
            facing,
        });
        self.put(cand, &PLAIN, Role::Vignette, GROUP_VIGNETTE, None);
        true
    }

    /// The find: what was left by the floor's accent light, at the foot
    /// of its wall either side of it, well away from the signature and
    /// the vignette.
    fn finds(&mut self) {
        let Some(find) = &self.cast.find else {
            return;
        };
        let accent = self
            .rig
            .iter()
            .copied()
            .find(|f| f.kind == find.by && f.role == rig::Role::Accent);
        let Some(f) = accent else {
            return;
        };
        let Mount::Wall(dir) = f.mount else {
            return;
        };
        let (q, by) = (f.cell, flat(f.anchor()));
        // In a room, or against the wall a dead end stops at: corridors
        // hold nothing else that stands.
        let cap = !self.walk(q + dir.left()) && !self.walk(q + dir.right());
        if self.taken.cells.contains(&q)
            || (self.room(q).is_none() && !cap)
            || self.fern(q, dir)
            || self
                .pieces
                .iter()
                .any(|p| p.role == Role::Signature && p.at().distance(by) < FIND_APART + 0.5)
        {
            return;
        }
        for (part, along) in find.stands {
            // Its own side of the light; the other, if that will not do.
            for along in [*along, -*along] {
                let slot = if along > 0.0 { 2 } else { -2 };
                let cand = self
                    .foot_cand(part.names[0], q, dir, slot, along, false)
                    .filter(|c| self.free(c, Role::Find) && self.apart(c.at(), GROUP_FIND));
                if let Some(cand) = cand {
                    self.put(cand, part, Role::Find, GROUP_FIND, None);
                    break;
                }
            }
        }
        if !self.pieces.iter().any(|p| p.role == Role::Find) {
            return;
        }
        if let Some(name) = find.lies {
            let cand = self.cands(name, Spot::Floor, &[q]).into_iter().find(|c| {
                c.wall == Some(dir) && self.free(c, Role::Find) && self.apart(c.at(), GROUP_FIND)
            });
            if let Some(cand) = cand {
                self.put(cand, &PLAIN, Role::Find, GROUP_FIND, None);
            }
        }
    }

    /// What the stretches between the arrangements wear, a few a floor:
    /// one thing on a lit wall of each long corridor of your way, at eye
    /// height, on your left if it can be; a cobweb in an upper corner of
    /// a lit dead end; in the tombs, a jar in a lit niche; in the ember
    /// deep, one glowing seam in the floor of your way.
    fn accents(&mut self) {
        let cast = self.cast;
        let mut count = 0u8;
        // Clear of every arrangement, and well apart from each other and
        // from the loose things.
        let alone = |me: &Planner, at: Vec2| {
            me.pieces.iter().all(|p| {
                let apart = match p.role {
                    Role::Row | Role::Start => 0.0,
                    Role::Accent | Role::Loose => GROUPS_APART,
                    _ => 2.0,
                };
                p.at().distance(at) >= apart
            })
        };
        if let Some(part) = &cast.wall {
            for (run, dir) in self.corridors() {
                if count as usize >= MAX_ACCENTS {
                    break;
                }
                // From the stretch's middle outward.
                let mut order: Vec<(usize, GridPos)> = run.iter().copied().enumerate().collect();
                order.sort_by_key(|&(k, _)| k.abs_diff(run.len() / 2));
                let mut found = None;
                'sides: for side in [dir.left(), dir.right()] {
                    for &(_, q) in &order {
                        found = self.best(part, &[q], Role::Accent, &|c| {
                            (c.wall == Some(side) && self.in_reach(c.at()) && alone(self, c.at()))
                                .then_some(0.0)
                        });
                        if found.is_some() {
                            break 'sides;
                        }
                    }
                }
                if let Some(cand) = found {
                    self.put(cand, part, Role::Accent, GROUP_ACCENT + count, None);
                    count += 1;
                }
            }
        }
        if let Some(web) = cast.web {
            let ends: Vec<GridPos> = self
                .map
                .positions()
                .filter(|&q| {
                    self.walk(q)
                        && Facing::ALL
                            .into_iter()
                            .filter(|&f| self.walk(q + f))
                            .count()
                            == 1
                })
                .collect();
            for q in ends {
                if count as usize >= MAX_ACCENTS {
                    break;
                }
                let cand = self.best(&web, &[q], Role::Accent, &|c| {
                    (self.in_reach(c.at()) && alone(self, c.at())).then_some(0.0)
                });
                if let Some(cand) = cand {
                    self.put(cand, &web, Role::Accent, GROUP_ACCENT + count, None);
                    count += 1;
                }
            }
        }
        if self.theme == Theme::Tombs && !self.pieces.iter().any(|p| p.spot == Spot::Niche) {
            // The niche your way comes to first that is lit and holds it.
            let cand = self
                .path
                .iter()
                .flat_map(|&p| {
                    self.bays
                        .niches()
                        .filter(move |r| chebyshev(p, r.cell) <= 1)
                })
                .filter_map(|r| self.niche_cand(NICHE_JAR, r))
                .find(|c| {
                    let face = c.at() - dir2(c.wall.unwrap_or(Facing::North)) * 0.15;
                    self.free(c, Role::Accent) && self.lit(face) && alone(self, c.at())
                });
            if let Some(cand) = cand {
                self.put(cand, &PLAIN, Role::Accent, GROUP_ACCENT + count, None);
                count += 1;
            }
        }
        if let Some(seam) = &cast.seam {
            let n = self.path.len();
            let cells: Vec<GridPos> = self.path[n * 3 / 10..(n * 8 / 10).max(n * 3 / 10)].to_vec();
            let middle = mid(self.path[n / 2]);
            let cand = self.best(seam, &cells, Role::Accent, &|c| {
                self.pieces
                    .iter()
                    .all(|p| {
                        matches!(p.role, Role::Row | Role::Start)
                            || p.at().distance(c.at()) >= GROUPS_APART
                    })
                    .then_some(c.at().distance(middle))
            });
            if let Some(cand) = cand {
                self.put(cand, seam, Role::Accent, GROUP_ACCENT + count, None);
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
                self.put(cand, part, Role::Loose, group, None);
                self.loose_count += 1;
                next += 1;
            }
        }
    }

    /// Thin out the crowded views until none holds more than
    /// [`VIEW_STANDING`] standing and [`VIEW_HANGING`] hanging pieces of
    /// [`VIEW_GROUPS`] arrangements: loose things go first, then a row's
    /// further piece, then the find, the hanger by the start, a row.
    /// Never the signature or the vignette (which together are within
    /// what a view may hold).
    fn thin(&mut self) {
        let rank = |p: &Piece| match (p.role, p.pair) {
            (Role::Loose, _) => 0,
            (Role::Row, 1) => 1,
            (Role::Find, _) => 2,
            (Role::Start, _) => 3,
            (Role::Row, _) => 4,
            _ => 9,
        };
        loop {
            let mut drop = None;
            'views: for cell in self
                .map
                .positions()
                .filter(|&p| self.walk(p) && self.map.get(p) != Tile::StairsDown)
            {
                for facing in Facing::ALL {
                    let view = count_view(self.map, &self.pieces, cell, facing);
                    if !crowded(&view) {
                        continue;
                    }
                    // Of what there is too much of.
                    let (standing, hanging) =
                        (view.standing > VIEW_STANDING, view.hanging > VIEW_HANGING);
                    drop = self
                        .pieces
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| {
                            p.upright()
                                && rank(p) < 9
                                && (!standing || !p.hangs())
                                && (standing || !hanging || p.hangs())
                                && sees(self.map, cell, facing, p.at()).is_some()
                        })
                        .min_by_key(|(i, p)| (rank(p), usize::MAX - i))
                        .map(|(i, _)| i);
                    if drop.is_some() {
                        break 'views;
                    }
                }
            }
            let Some(i) = drop else {
                break;
            };
            self.pieces.remove(i);
        }
        // A row thinned away is no row.
        let pieces = &self.pieces;
        self.rows
            .retain(|&(_, _, group)| pieces.iter().any(|p| p.order.group == group));
        let rows = &self.rows;
        self.views.retain(|v| {
            v.name != "row"
                || rows
                    .iter()
                    .any(|&(from, dir, _)| (from, dir) == (v.at, v.facing))
        });
        if !self.views.iter().any(|v| v.name == "row")
            && let Some(&(from, dir, _)) = self.rows.first()
        {
            self.views.push(Shot {
                name: "row",
                at: from,
                facing: dir,
            });
        }
    }

    /// A view of a wide piece (one that stands off its wall as a slab) as
    /// near along its wall as your way sees it: from a cell of your way
    /// within two cells, looking any way, the one that sees least of its
    /// face (by the rule, no sliver). Where your way does not see it, from a
    /// cell or two to its side, looking past it.
    fn wide_view(&mut self) {
        let oblique = |p: &Piece| {
            let wall = dir2(p.wall?);
            self.path
                .iter()
                .filter(|&&cell| chebyshev(cell, p.cell) <= 2)
                .flat_map(|&cell| Facing::ALL.map(|facing| (cell, facing)))
                .filter_map(|(cell, facing)| {
                    let (far, _) = self.shows(cell, facing, p.at())?;
                    let eye = mid(cell) - dir2(facing) * EYE_BACK;
                    let ray = (p.at() - eye).normalize_or_zero();
                    let turned = (ray.dot(wall).abs().asin() + p.swing()).min(FRAC_PI_2);
                    Some((turned, far, cell, facing))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
                .map(|(_, _, at, facing)| Shot {
                    name: "wide",
                    at,
                    facing,
                })
        };
        let shot = self
            .pieces
            .iter()
            .filter(|p| p.spot == Spot::Foot && p.size.x >= WIDE)
            .find_map(|p| {
                if let Some(shot) = oblique(p) {
                    return Some(shot);
                }
                let wall = p.wall?;
                [
                    (2, wall.left()),
                    (2, wall.right()),
                    (1, wall.left()),
                    (1, wall.right()),
                ]
                .into_iter()
                .find_map(|(k, side)| {
                    let at = (0..k).fold(p.cell, |q, _| q + side);
                    let open = (0..=k).all(|n| self.walk((0..n).fold(p.cell, |q, _| q + side)));
                    (open
                        && !self.taken.cells.contains(&at)
                        && sees(self.map, at, side.back(), p.at()).is_some())
                    .then_some(Shot {
                        name: "wide",
                        at,
                        facing: side.back(),
                    })
                })
            });
        self.views.extend(shot);
    }
}

/// How far the vignette's rules are loosened to find it a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Loose {
    /// Anywhere in a light's pool, not only right by the light.
    pool: bool,
    /// Seen from along its wall too, if it is no sliver from there.
    along: bool,
    /// Seen from a cell further off.
    far: bool,
}

/// The vignette's rules, strictest first.
const LOOSER: [Loose; 4] = [
    Loose {
        pool: false,
        along: false,
        far: false,
    },
    Loose {
        pool: true,
        along: false,
        far: false,
    },
    Loose {
        pool: true,
        along: true,
        far: false,
    },
    Loose {
        pool: true,
        along: true,
        far: true,
    },
];

/// A piece that is only itself: lit, with no halo or glow.
const PLAIN: Part = part(&[], &[]);
/// What stands in the tombs' niches: a bowl with a flower (the vignette),
/// or a jar; each with this much to spare at its sides and over its head.
const NICHE_BOWL: &str = "offering_bowl_flower";
const NICHE_JAR: &str = "canopic_jar";
pub const NICHE_SPARE: f32 = 0.02;

/// What `cell`, looking toward `facing`, sees of the point `p`, as
/// [`sees`] says, and only if the line from the eye to it crosses no wall
/// and none of the bays' pilasters or posts (`solids`): a piece in a cell
/// in sight may still stand behind the corner of a wall or a pier.
fn shows(
    map: &Map,
    solids: &[Bounds],
    cell: GridPos,
    facing: Facing,
    p: Vec2,
) -> Option<(f32, f32)> {
    let (far, bearing) = sees(map, cell, facing, p)?;
    let eye = mid(cell) - dir2(facing) * EYE_BACK;
    // Up to a little short of the point (it may stand on a cell's edge or
    // a vertex).
    let steps = (far / 0.05).ceil() as i32;
    let last = 1.0 - 0.12 / far;
    for k in 1..steps {
        let t = k as f32 / steps as f32;
        if t > last {
            break;
        }
        let s = eye + (p - eye) * t;
        if !map.is_walkable(cell_at(s)) {
            return None;
        }
        let blocked = solids.iter().any(|(lo, hi)| {
            lo.y < 0.45 && hi.y > 0.25 && (lo.x..hi.x).contains(&s.x) && (lo.z..hi.z).contains(&s.y)
        });
        if blocked {
            return None;
        }
    }
    Some((far, bearing))
}

/// What `name` is painted as in `cast` ([`Cast::subjects`]): from one side
/// where it does not say.
fn subject_of(cast: &Cast, name: &str) -> Subject {
    cast.subjects
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(Subject::Fronted, |&(_, s)| s)
}

/// How far the canvas's eye is from its picture, in canvas pixels: a
/// thing `h` tall `d` ahead is `h * focal_px() / d` pixels tall.
pub fn focal_px() -> f32 {
    let half = (crate::view::FOV_DEGREES * 0.5).to_radians();
    crate::screen::HEIGHT as f32 * 0.5 / half.tan()
}

/// How a painted upright piece is seen from a cell ([`seen`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// How far off its painted front the line from it to the eye runs, as
    /// it is then turned (0: face on; a right angle: edge on).
    pub off: f32,
    /// How wide and how tall it is drawn, in canvas pixels, and how wide it
    /// would be face on.
    pub wide: f32,
    pub tall: f32,
    pub whole: f32,
}

impl Seen {
    /// Whether it is seen askew: over [`SEEN_TALL`] pixels tall, and more
    /// than [`FRONT_MOST`] off its front, or squashed to a sliver narrower
    /// than [`SLIVER_PX`] (a slim piece far off is narrow face on, and no
    /// sliver).
    pub fn askew(&self) -> bool {
        self.beyond(FRONT_MOST)
    }

    /// Whether it is seen, over [`SEEN_TALL`] pixels tall, more than `most`
    /// off its front, or as a sliver ([`Seen::askew`]; a round piece against
    /// an end wall: [`ROUND_MOST`]).
    pub fn beyond(&self, most: f32) -> bool {
        let sliver = self.wide < SLIVER_PX && self.whole >= 2.0 * SLIVER_PX;
        self.tall >= SEEN_TALL && (self.off > most || sliver)
    }
}

/// How the upright piece standing at `at`, `size` wide and tall, at home
/// facing `home` and turning up to `swing` toward the view (as the prop kit
/// turns it: square to the view as far as it may), is seen from `cell`
/// looking toward `facing`: if it is on screen, near enough and in sight
/// ([`sees`]).
pub fn seen(
    map: &Map,
    cell: GridPos,
    facing: Facing,
    at: Vec2,
    home: f32,
    swing: f32,
    size: Vec2,
) -> Option<Seen> {
    let (far, _) = sees(map, cell, facing, at)?;
    let look = dir2(facing);
    let eye = mid(cell) - look * EYE_BACK;
    let yaw = yaw_for(home, swing, look);
    let front = Vec2::new(yaw.sin(), yaw.cos());
    let off = front.dot((eye - at) / far).clamp(-1.0, 1.0).acos();
    let ahead = (at - eye).dot(look).max(1e-3);
    let focal = focal_px();
    Some(Seen {
        off,
        wide: size.x * off.cos().max(0.0) * focal / far,
        tall: size.y * focal / ahead,
        whole: size.x * focal / far,
    })
}

/// Whether `spot` is on or in a wall.
fn on_wall(spot: Spot) -> bool {
    matches!(spot, Spot::Face | Spot::Web | Spot::Drape | Spot::Niche)
}

/// How far `x` is outside `lo..=hi` (0 inside it).
fn outside(x: f32, lo: f32, hi: f32) -> f32 {
    (lo - x).max(x - hi).max(0.0)
}

/// The bearing of `p` from `eye`, looking toward `facing` (to the right
/// positive).
fn bearing(eye: Vec2, facing: Facing, p: Vec2) -> f32 {
    let v = p - eye;
    v.dot(dir2(facing.right())).atan2(v.dot(dir2(facing)))
}

/// Whether a piece at `spot` against `wall` is looked at face on by a
/// view toward `facing`: toward its wall (a corner piece: either of its
/// two), not along it.
fn faced(spot: Spot, wall: Option<Facing>, facing: Facing) -> bool {
    match (spot, wall) {
        (Spot::Corner, Some(wall)) => facing == wall || facing == wall.right(),
        (_, Some(wall)) => facing == wall,
        (_, None) => true,
    }
}

/// Whether the fixture `f` lights the floor at `p`: its cell sees it, it
/// is within [`LIT_WITHIN`] of its reach, and under a light that shines
/// in a cone, inside the cone where it meets the floor.
pub fn lights(map: &Map, f: &Fixture, p: Vec2) -> bool {
    let at = f.light_at();
    if !map.in_sight(f.cell, cell_at(p)) || flat(at).distance(p) > f.light.range * LIT_WITHIN {
        return false;
    }
    f.light.cone.is_none_or(|cone| {
        (up(p, 0.0) - at).normalize_or_zero().dot(f.light_dir()) >= cone.outer.cos()
    })
}

/// How many times as much light the fixtures of `rig` that see its cell
/// throw on a piece `h` tall standing at `at`, its back to the wall of its
/// cell toward `wall`, as on the stone of that wall right behind it, over
/// its height: each as a point light dying out at its reach, on a face
/// turned out from the wall. A light low on the floor before it and near
/// (a lava vent in the cell's middle) falls on the piece about twice as
/// strongly as on the stone, whose foot it meets further off and more
/// aslant; a lantern overhead, or a light along the wall, about as
/// strongly ([`LIT_AGAINST`]).
pub fn lit_over_wall(map: &Map, rig: &[Fixture], at: Vec2, h: f32, wall: Facing) -> f32 {
    let q = cell_at(at);
    let back = dir2(wall);
    let behind = at + back * (0.5 - (at - mid(q)).dot(back));
    let out = up(-back, 0.0);
    let falls = |p: Vec3, f: &Fixture| {
        let to = f.light_at() - p;
        let d = to.length().max(1e-3);
        let fade = (1.0 - (d / f.light.range).powi(4)).max(0.0).powi(2);
        f.light.lumens * fade * out.dot(to / d).max(0.0) / (d * d)
    };
    let (mut piece, mut stone) = (0.0, 0.0);
    for f in rig.iter().filter(|f| map.in_sight(f.cell, q)) {
        for k in [0.15, 0.5, 0.85] {
            piece += falls(up(at, h * k), f);
            stone += falls(up(behind, h * k), f);
        }
    }
    piece / stone.max(1e-6)
}

/// Whether a fixture of `rig` (with `flames`: one that burns, a torch,
/// candles, a brazier or a lantern) is within `within` of `p`, in its
/// sight.
pub fn near_fixture(map: &Map, rig: &[Fixture], p: Vec2, within: f32, flames: bool) -> bool {
    rig.iter().any(|f| {
        let burns = matches!(
            f.kind,
            rig::Kind::WallTorch
                | rig::Kind::Candles
                | rig::Kind::CandleLedge
                | rig::Kind::CandleRing
                | rig::Kind::Candelabrum
                | rig::Kind::Brazier
                | rig::Kind::CeilingLantern
        );
        (burns || !flames)
            && flat(f.anchor()).distance(p) <= within
            && map.in_sight(f.cell, cell_at(p))
    })
}

/// The lines along which the candle flames on a floor's walls (candles in
/// a sconce, on a ledge, on a candelabrum's arms, the rig's or a votive's
/// with no light of its own: `Bays::votives`) are seen from your way: from
/// the eye in each of `looks` ([`looks`]) to each flame in its frame,
/// within [`SEES_FAR`], whose cell it sees. (A torch's flame is tall and is
/// seen over or round what stands before it; a candle's is a few pixels,
/// and a piece before it puts it out.)
pub fn flame_lines(
    map: &Map,
    rig: &[Fixture],
    bays: &Bays,
    looks: &[(GridPos, Facing)],
) -> Vec<(Vec3, Vec3)> {
    let lit = rig.iter().filter_map(|f| {
        let candles = matches!(
            f.kind,
            rig::Kind::Candles | rig::Kind::CandleLedge | rig::Kind::Candelabrum
        );
        (candles && matches!(f.mount, Mount::Wall(_))).then(|| (f.cell, f.anchor()))
    });
    let votives = bays.votives.iter().map(|&(cell, wall)| {
        let flame = rig::wicks(cell, wall)[1] + Vec3::Y * rig::at::FLAME_BASE;
        (cell, flame)
    });
    let flames: Vec<(GridPos, Vec3)> = lit.chain(votives).collect();
    let mut out = Vec::new();
    for &(cell, facing) in looks {
        let eye = mid(cell) - dir2(facing) * EYE_BACK;
        for &(at, flame) in &flames {
            let ahead = (flat(flame) - eye).dot(dir2(facing));
            let line = (up(eye, EYE_HEIGHT), flame);
            if ahead > 0.0
                && ahead <= SEES_FAR
                && bearing(eye, facing, flat(flame)).abs() <= HALF_FRAME
                && map.in_sight(cell, at)
                && !out.contains(&line)
            {
                out.push(line);
            }
        }
    }
    out
}

/// Whether an upright piece standing at `c`, `half` either side of it and
/// `top` tall, stands between a candle flame on a wall and your way: some
/// line of `lines` ([`flame_lines`]) passes within `half` of `c` lower
/// than `top`. A short piece may stand under a light, below those lines;
/// nothing stands before one (in the haunted halls a torn chair a cell and
/// a half ahead hid a lit candelabrum on the far wall, in the first view of
/// the floor).
pub fn hides_a_flame(lines: &[(Vec3, Vec3)], c: Vec2, half: f32, top: f32) -> bool {
    lines
        .iter()
        .any(|&(eye, flame)| blocks_line(eye, flame, c, half, top))
}

/// Whether an upright of radius `half` about `c`, from the floor to `top`,
/// stands across the line from `from` to `to`: some point of the line in
/// its footprint (short of `to` itself) is lower than its top.
fn blocks_line(from: Vec3, to: Vec3, c: Vec2, half: f32, top: f32) -> bool {
    let (a, b) = (flat(from), flat(to));
    let d = b - a;
    let len2 = d.length_squared();
    if len2 < 1e-6 {
        return false;
    }
    // Where the line runs within `half` of `c`: t0..t1 along it.
    let t = (c - a).dot(d) / len2;
    let off = (a + d * t).distance(c);
    if off >= half {
        return false;
    }
    let spread = (half * half - off * off).sqrt() / len2.sqrt();
    let (t0, t1) = ((t - spread).max(0.0), (t + spread).min(1.0));
    if t0 >= t1 {
        return false;
    }
    // The line's height is linear in t: its lowest over the span is at an
    // end of it.
    let y = |t: f32| from.y + (to.y - from.y) * t;
    y(t0).min(y(t1)) < top
}

/// How far a shadow thrown across the floor from `at`, away from a light
/// at `light`, runs before a wall stops it: at most [`SHADOW_MOST`].
pub fn shadow_reach(map: &Map, at: Vec2, light: Vec3) -> f32 {
    let away = at - flat(light);
    if away.length() < 0.05 {
        return 0.0;
    }
    let dir = away.normalize();
    let step = 0.02;
    let mut reach = 0.0;
    while reach + step <= SHADOW_MOST + 1e-4 && map.is_walkable(cell_at(at + dir * (reach + step)))
    {
        reach += step;
    }
    reach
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
    /// It hangs from the ceiling: a rib there only hides its top, and it
    /// keeps out of the lanes creatures walk.
    pub hang: bool,
    /// A round piece seated at a wall's foot or in a corner, turning fully
    /// toward you ([`Subject::Round`]): its body, not its card's every
    /// yaw, keeps clear of whoever stands in the cells by it
    /// ([`ROUND_APART`]).
    pub round: bool,
}

/// Whether the card of the round piece `u`, turning part way toward an eye
/// looking toward `facing`, passes through (or within [`WALL_GAP`] in depth
/// of) a creature [`CREATURE_HALF`] wide standing square to that view at
/// `at`, where the two overlap on screen.
fn slant_through(u: &Upright, at: Vec2, facing: Facing) -> bool {
    let (look, right) = (dir2(facing), dir2(facing.right()));
    let half = across(yaw_for(u.home, u.swing, look)) * u.width * 0.5;
    let (a, b) = (u.at - half - at, u.at + half - at);
    let (sa, sb) = (a.dot(right), b.dot(right));
    let (da, db) = (a.dot(look), b.dot(look));
    // The share of the card, from `a` to `b`, beside the creature.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    if (sb - sa).abs() < 1e-6 {
        if sa.abs() >= CREATURE_HALF {
            return false;
        }
    } else {
        let t0 = (-CREATURE_HALF - sa) / (sb - sa);
        let t1 = (CREATURE_HALF - sa) / (sb - sa);
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
        if lo >= hi {
            return false;
        }
    }
    let (d0, d1) = (da + (db - da) * lo, da + (db - da) * hi);
    d0.min(d1) < WALL_GAP && d0.max(d1) > -WALL_GAP
}

/// The points across a card of `width` at `at`, turned to `yaw`: both
/// ends, the middle and between.
fn card_points(at: Vec2, width: f32, yaw: f32) -> [Vec2; 5] {
    let a = across(yaw) * width;
    [-0.5, -0.25, 0.0, 0.25, 0.5].map(|t| at + a * t)
}

/// The lanes creatures walk about the cell `c`: from the middle of each
/// open cell beside it (and its own) to the middle of each cell that one
/// can step to, as segments (a cell with no way on: its middle alone).
fn lanes_about(map: &Map, c: GridPos, mut each: impl FnMut(GridPos, Vec2, Vec2) -> bool) -> bool {
    for dy in -1..=1 {
        for dx in -1..=1 {
            let n = GridPos::new(c.x + dx, c.y + dy);
            if !map.is_walkable(n) {
                continue;
            }
            if each(n, mid(n), mid(n)) {
                return true;
            }
            for d in Facing::ALL {
                if map.can_step(n, d) && each(n, mid(n), mid(n + d)) {
                    return true;
                }
            }
        }
    }
    false
}

/// The cell whose lane the hanging piece `u` comes into
/// ([`SIDE_HANG_MOST`]), at any of the yaws it may take (`steps` of them
/// across its swing): a card free to turn sweeps a disc of its
/// half-width.
fn hung_in_a_lane(map: &Map, u: &Upright, steps: i32) -> Option<GridPos> {
    // (Up to its edge, but for rounding: a piece as wide as fits there.)
    let half = depth::LANE_HALF - 1e-5;
    let mut found = None;
    lanes_about(map, cell_at(u.at), |cell, a, b| {
        let near = if u.swing >= PI {
            to_segment(u.at, a, b) < half + u.width * 0.5
        } else {
            (0..=steps).any(|k| {
                let yaw = if steps == 0 {
                    u.home
                } else {
                    u.home - u.swing + 2.0 * u.swing * k as f32 / steps as f32
                };
                let end = across(yaw) * u.width * 0.5;
                gap(&Shape::Bar(u.at - end, u.at + end), &Shape::Bar(a, b)) < half
            })
        };
        if near {
            found = Some(cell);
        }
        near
    });
    found
}

/// Why an upright prop is not clear ([`upright_clear`]): the point of it
/// that is not, and what it meets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blocked {
    /// In or against a wall, turned to `yaw`.
    Wall { at: Vec2, yaw: f32 },
    /// Too near the middle of `cell`.
    Middle { at: Vec2, cell: GridPos },
    /// Inside the `solid`th of the bays' solids.
    Bays { at: Vec2, solid: usize },
    /// Hung from `at`, it comes into the lane a creature walks in or from
    /// `cell` ([`SIDE_HANG_MOST`]).
    Lane { at: Vec2, cell: GridPos },
    /// In the face of an eye at `eye` looking toward `facing`.
    Face { at: Vec2, eye: Vec2, facing: Facing },
    /// Between that eye and a creature standing in `cell`.
    Creature {
        at: Vec2,
        eye: Vec2,
        facing: Facing,
        cell: GridPos,
    },
}

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Blocked::Wall { at, yaw } => write!(f, "{at} is in or against a wall at yaw {yaw}"),
            Blocked::Middle { at, cell } => write!(f, "{at} is too near the middle of {cell:?}"),
            Blocked::Bays { at, solid } => write!(f, "{at} is inside the bays' solid {solid}"),
            Blocked::Lane { at, cell } => {
                write!(f, "hung from {at}, it comes into the lane of {cell:?}")
            }
            Blocked::Face { at, eye, facing } => {
                write!(
                    f,
                    "{at} is in the face of an eye at {eye} looking {facing:?}"
                )
            }
            Blocked::Creature {
                at,
                eye,
                facing,
                cell,
            } => write!(
                f,
                "{at} stands between an eye at {eye} looking {facing:?} and a creature in {cell:?}"
            ),
        }
    }
}

/// Whether the upright prop `u` is clear, and if not, why not: at every
/// yaw it may take (in steps of five degrees) every point of it is in the
/// open, [`WALL_GAP`] from the walls (what hangs, [`HANG_CLEAR`]),
/// [`EYE_CLEAR`] from the middle of
/// every cell and outside every rib, pilaster and post (`solids`, the
/// first `ribs` of which are ribs: one that hangs may pass through
/// those); and for an eye in any cell near it, looking any of the four
/// ways, no point of it as it is then turned is in view within
/// [`EYE_CLEAR`] of the eye where it stands or half way through a strafe,
/// nor (from where it stands, and through a step forward) between the eye
/// and a creature standing in a cell ahead (a rectangle
/// [`CREATURE_HALF`] either side of the lane's middle and
/// [`CREATURE_TALL`] high, up to [`CREATURE_FAR`] off). One that hangs
/// keeps out of every lane creatures walk ([`SIDE_HANG_MOST`]).
///
/// It is asked about every anchor the planner tries, so it allocates
/// nothing and says why not in a [`Blocked`], which only a test prints.
pub fn upright_clear(
    map: &Map,
    solids: &[Bounds],
    ribs: usize,
    u: &Upright,
) -> Result<(), Blocked> {
    #[cfg(test)]
    tests::CLEARS_RUN.with(|n| n.set(n.get() + 1));
    let gap = if u.hang { HANG_CLEAR } else { WALL_GAP };
    let open = |p: Vec2| {
        let c = cell_at(p);
        map.is_walkable(c)
            && (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    let n = GridPos::new(c.x + dx, c.y + dy);
                    map.is_walkable(n) || rig::distance_to_cell(up(p, 0.0), n) >= gap - 1e-4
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
                return Err(Blocked::Wall { at: p, yaw });
            }
            let c = cell_at(p);
            // (A round piece's body keeps clear of the cells by it below.)
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let n = GridPos::new(c.x + dx, c.y + dy);
                    if !u.round && map.is_walkable(n) && mid(n).distance(p) < EYE_CLEAR - 1e-4 {
                        return Err(Blocked::Middle { at: p, cell: n });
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
                    return Err(Blocked::Bays { at: p, solid: i });
                }
            }
        }
    }
    // A round piece, turned toward you, is a card square to your view
    // through its middle, as whoever stands in a cell by it is through that
    // cell's: from any of the four ways the two stand apart in depth, or
    // side by side with room between them, never one in the other.
    // (One against an end wall, turning only part way, `ROUND_MOST`, is
    // seen from along its wall as a card at a slant: where it overlaps
    // whoever stands in a cell by it, it stands wholly behind them or
    // wholly before them, never through them.)
    if u.round {
        let home = cell_at(u.at);
        let apart = |depth: f32, side: f32| {
            depth >= ROUND_APART - 1e-4 || side >= u.width * 0.5 + CREATURE_HALF - 1e-4
        };
        for dy in -1..=1 {
            for dx in -1..=1 {
                let n = GridPos::new(home.x + dx, home.y + dy);
                if !map.is_walkable(n) {
                    continue;
                }
                let v = (u.at - mid(n)).abs();
                let blocked = if u.swing >= PI {
                    !(apart(v.x, v.y) && apart(v.y, v.x))
                } else {
                    Facing::ALL
                        .into_iter()
                        .any(|facing| slant_through(u, mid(n), facing))
                };
                if blocked {
                    return Err(Blocked::Middle { at: u.at, cell: n });
                }
            }
        }
    }
    // What hangs, out of the lanes creatures walk.
    if u.hang
        && u.y.0 < depth::CLEAR_LANE
        && let Some(cell) = hung_in_a_lane(map, u, steps)
    {
        return Err(Blocked::Lane { at: u.at, cell });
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
                let mut eyes = [stand; 6];
                let mut n = 1;
                for side in [facing.left(), facing.right()] {
                    if map.can_step(cell, side) {
                        eyes[n] = stand + dir2(side) * 0.5;
                        n += 1;
                    }
                }
                let strafes = n;
                // And through a step forward, a quarter at a time.
                if map.can_step(cell, facing) {
                    for s in [0.25, 0.5, 0.75] {
                        eyes[n] = stand + look * s;
                        n += 1;
                    }
                }
                for (k, &eye) in eyes[..n].iter().enumerate() {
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
                            return Err(Blocked::Face { at: p, eye, facing });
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
                            } else if u.round {
                                half = half.min(ROUND_LANE);
                            }
                            let low = EYE_HEIGHT - EYE_HEIGHT * scale;
                            let high = EYE_HEIGHT + (CREATURE_TALL - EYE_HEIGHT) * scale;
                            if side.abs() < half - 1e-4 && u.y.0 < high && u.y.1 > low {
                                return Err(Blocked::Creature {
                                    at: p,
                                    eye,
                                    facing,
                                    cell: at,
                                });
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
/// holds no panel, vent or damp patch and is not the way on's or the cell
/// before it, no fern or brazier stands on it, and no point of it is
/// within [`FLOOR_CLEAR`] of a cell's middle.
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
        && taken
            .corners
            .iter()
            .all(|&(q, dir)| to_rect(brazier_foot(q, dir), c, half, yaw) > rig::at::BRAZIER_WIDTH)
}

/// Where the brazier in the corner of `q` between its walls toward `dir`
/// and `dir.right()` stands.
pub fn brazier_foot(q: GridPos, dir: Facing) -> Vec2 {
    mid(q) + (dir2(dir) + dir2(dir.right())) * rig::at::BRAZIER_INSET
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use zrpg_core::dungeon::{GenParams, generate};
    use zrpg_core::rng::mix64;
    use zrpg_core::stage::Stage;

    use super::*;

    thread_local! {
        /// How many times [`upright_clear`] has run on this thread.
        pub(super) static CLEARS_RUN: Cell<usize> = const { Cell::new(0) };
    }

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
                round: p.seated_round(),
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

    /// The first floor of the lookbook's `stage`th stage (from 0) on `run`,
    /// and the seed it is dressed with as the lookbook's view number `view`
    /// (`examples/lookbook.rs`).
    fn lookbook_floor(run: u64, stage: u32, view: u32) -> (Floor, u64) {
        use zrpg_core::dungeon::{Slot, slot};
        let params = GenParams::default();
        let want = Slot::Generated(2 + 4 * stage);
        let depth = (2..100)
            .find(|&d| slot(d, &params) == want)
            .expect("every stage has a first floor");
        (
            Floor::for_depth(run, depth, &params),
            rig::floor_seed(run, 1000 + view),
        )
    }

    #[test]
    fn nothing_hangs_by_a_flame() {
        // Hanging art is painted dark, to stand as a shape before a light.
        // Within a cell of a flame it would be drawn lit and still be
        // dark, and with the flame beyond it, black: on run 11 the
        // lookbook's walk down the crypt passed a chain hung at a sconce.
        let check = |name: &str, floor: &Floor, rig: &[Fixture], props: &Props| {
            let hung: Vec<&Piece> = props.pieces.iter().filter(|p| p.hangs()).collect();
            for p in &hung {
                assert!(
                    !near_fixture(&floor.map, rig, p.at(), LIT_NEAR, true),
                    "{name}: {p:?} hangs by a flame"
                );
            }
            hung.len()
        };
        let mut hung = 0;
        for case in cases() {
            hung += check(&case.name, &case.floor, &case.rig, &case.props);
        }
        assert!(hung >= 300, "{hung} hanging pieces");
        // (That chain is gone: the crypt hangs nothing at all.)
        let (floor, seed) = lookbook_floor(11, 5, 80);
        assert_eq!(floor.stage.expect("a stage").theme, Theme::Crypt);
        let props = plan_floor(&floor, seed).expect("a stage floor");
        assert!(!props.pieces.is_empty(), "{}", props.census());
        assert!(!props.pieces.iter().any(Piece::hangs), "{}", props.census());
    }

    #[test]
    fn nothing_stands_before_a_flame() {
        // What stands keeps off the lines along which the candle flames on
        // the walls are seen from your way: a short piece may stand under a
        // sconce, never in front of one.
        let standing = |p: &&Piece| p.upright() && !p.hangs() && !on_wall(p.spot);
        let check = |name: &str, floor: &Floor, rig: &[Fixture], bays: &Bays, props: &Props| {
            let lines = flame_lines(&floor.map, rig, bays, &looks(floor, &path(floor)));
            let pieces: Vec<&Piece> = props.pieces.iter().filter(standing).collect();
            for p in &pieces {
                assert!(
                    !hides_a_flame(&lines, p.at(), p.size.x * 0.5, p.size.y),
                    "{name}: {p:?} stands before a flame"
                );
            }
            (pieces.len(), lines.len())
        };
        let (mut stood, mut lines) = (0, 0);
        for case in cases() {
            let (s, l) = check(&case.name, &case.floor, &case.rig, &case.bays, &case.props);
            stood += s;
            lines += l;
        }
        assert!(
            stood >= 1200 && lines >= 2000,
            "{stood} standing, {lines} lines"
        );
        // The haunted halls' start on run 11 (the lookbook's): the torn
        // chair, a cell and a half ahead, stood before a lit candelabrum on
        // the far wall.
        let (floor, seed) = lookbook_floor(11, 1, 4);
        assert_eq!(floor.stage.expect("a stage").theme, Theme::Haunted);
        let rig = rig::plan(&floor, seed, Theme::Haunted);
        let bays = depth::plan(&floor, seed, Theme::Haunted, &rig);
        let props = plan_floor(&floor, seed).expect("a stage floor");
        check("haunted run 11", &floor, &rig, &bays, &props);
        // And the rule bites: a piece as tall as the chair, a cell out
        // before a candelabrum on its wall, hides it from the cells that
        // face it; one under the flame's line does not.
        let (f, lines) = rig
            .iter()
            .filter(|f| f.kind == rig::Kind::Candelabrum)
            .find_map(|f| {
                let Mount::Wall(wall) = f.mount else {
                    return None;
                };
                let lines: Vec<(Vec3, Vec3)> = (1..4)
                    .scan(f.cell, |c, _| {
                        *c = *c + wall.back();
                        Some(*c)
                    })
                    .take_while(|&c| floor.map.is_walkable(c))
                    .flat_map(|c| flame_lines(&floor.map, &rig, &bays, &[(c, wall)]))
                    .collect();
                (!lines.is_empty()).then_some((f, lines))
            })
            .expect("the halls hang a candelabrum seen down a line of cells");
        let Mount::Wall(wall) = f.mount else {
            unreachable!()
        };
        let out = -dir2(wall);
        let before = flat(f.anchor()) + out * 1.2;
        assert!(hides_a_flame(&lines, before, 0.17, 0.65));
        assert!(!hides_a_flame(&lines, before, 0.17, 0.2));
    }

    #[test]
    fn the_haunted_halls_stand_no_candelabra() {
        // Their walls burn candelabra (the rig's and the votives'); one
        // standing on the floor, its candles cold, was a black hole beside
        // them. None stands in a signature or a row.
        assert!(!HAUNTED.row_vertex.contains(&"candelabra"));
        let mut halls = 0;
        for case in cases().iter().filter(|c| c.theme == Theme::Haunted) {
            halls += 1;
            assert!(
                !case
                    .props
                    .pieces
                    .iter()
                    .any(|p| p.order.name == "candelabra"),
                "{}: {}",
                case.name,
                case.props.census()
            );
        }
        assert_eq!(halls, 2 * SEEDS as usize);
    }

    #[test]
    fn the_ember_deep_hangs_its_thin_stalactites_by_its_walls() {
        // Its thin stalactite is cut slim enough to hang beside a lane,
        // clear of the wall (`HANG_CLEAR`): widened, it fell out of every
        // wall's row, and the deep lost the rock dripping from its walls.
        let mut deeps = 0;
        let mut hung = 0;
        for case in cases().iter().filter(|c| c.theme == Theme::EmberDeep) {
            deeps += 1;
            if case
                .props
                .pieces
                .iter()
                .any(|p| p.order.name == "stalactite_thin" && p.spot == Spot::Hang)
            {
                hung += 1;
            }
        }
        assert_eq!(deeps, 2 * SEEDS as usize);
        assert!(hung * 2 >= deeps, "by a wall on {hung} of {deeps}");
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
                // open, clear of the walls and of every cell's middle (a
                // round piece seated off its walls: its body keeps clear of
                // whoever stands by it, `ROUND_APART`, below).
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
                                        p.seated_round() || mid(n).distance(e) >= EYE_CLEAR - 1e-3,
                                        "{}: {p:?} by the middle of {n:?}",
                                        case.name
                                    );
                                } else {
                                    // What hangs keeps clear of the
                                    // walls and their cornice.
                                    let gap = if p.hangs() { HANG_CLEAR } else { WALL_GAP };
                                    assert!(
                                        rig::distance_to_cell(up(e, 0.0), n) >= gap - 1e-3,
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
    fn the_planner_asks_each_clearance_once() {
        // Part after part tries the same anchors: each is looked at once a
        // floor, and the plan is what it was. (Planning a floor runs in the
        // frame between floors, on one thread on the web.)
        let (mut floors, mut runs, mut most) = (0, 0, 0);
        for case in cases().iter().step_by(4) {
            CLEARS_RUN.with(|n| n.set(0));
            let again = plan(
                &case.floor,
                case.seed,
                case.theme,
                &case.rig,
                &case.bays,
                &case.taken,
            );
            let ran = CLEARS_RUN.with(Cell::get);
            assert_eq!(again, case.props, "{}", case.name);
            floors += 1;
            runs += ran;
            most = most.max(ran);
        }
        let mean = runs as f32 / floors as f32;
        println!("clearance checks a floor: {mean:.0} on average, {most} at most");
        // (Asked again for every part that tried an anchor, it ran over
        // seven hundred times a floor.)
        assert!(
            mean <= 200.0 && most <= 600,
            "{mean} on average, {most} at most"
        );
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
            round: false,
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
            matches!(err, Blocked::Creature { .. }),
            "{err} (from {eye_cell:?} looking {look:?})"
        );
        let allowed = Upright {
            vertex: true,
            ..wide
        };
        assert_eq!(upright_clear(room_map, &[], 0, &allowed), Ok(()));
        // On a cell's middle.
        let err = upright_clear(map, &[], 0, &card(mid(cell), 0.2)).unwrap_err();
        assert!(matches!(err, Blocked::Middle { .. }), "{err}");
        // Through a wall.
        let rock = map
            .positions()
            .find(|&p| !map.is_walkable(p))
            .expect("rock");
        assert!(upright_clear(map, &[], 0, &card(mid(rock), 0.2)).is_err());
        // Inside a post that fills where it stands (clear of the wall
        // either way, standing or hanging: `HANG_CLEAR`).
        let side = edge + dir2(facing.right()) * 0.38;
        let solid = (
            up(side, 0.0) - Vec3::splat(0.2),
            up(side, 1.0) + Vec3::splat(0.2),
        );
        if upright_clear(map, &[], 0, &card(side, 0.1)).is_ok() {
            let err = upright_clear(map, &[solid], 0, &card(side, 0.1)).unwrap_err();
            assert!(matches!(err, Blocked::Bays { solid: 0, .. }), "{err}");
            // A rib only hides the top of what hangs.
            let hanger = Upright {
                y: (0.5, 1.0),
                hang: true,
                ..card(side, 0.1)
            };
            assert!(upright_clear(map, &[solid], 1, &hanger).is_ok());
        }
        // Hung by the wall of a corridor between two of its cells: a slim
        // piece keeps out of the lane, a wider one does not.
        let (map, cell, facing) = cases()
            .iter()
            .find_map(|case| {
                let map = &case.floor.map;
                map.positions()
                    .flat_map(|p| Facing::ALL.into_iter().map(move |f| (p, f)))
                    .find(|&(p, f)| {
                        map.is_walkable(p)
                            && map.can_step(p, f)
                            && !map.is_walkable(p + f.right())
                            && !map.is_walkable(p + f + f.right())
                    })
                    .map(|(p, f)| (map, p, f))
            })
            .expect("a wall beside two cells");
        let hung = |width: f32| Upright {
            at: mid(cell)
                + dir2(facing) * 0.5
                + dir2(facing.right()) * (0.5 - HANG_CLEAR - width * 0.5),
            width,
            y: (0.5, 1.0),
            home: 0.0,
            swing: PI,
            vertex: false,
            hang: true,
            round: false,
        };
        let err = upright_clear(map, &[], 0, &hung(0.24)).unwrap_err();
        assert!(matches!(err, Blocked::Lane { .. }), "{err}");
        let slim = upright_clear(map, &[], 0, &hung(SIDE_HANG_MOST));
        assert!(!matches!(slim, Err(Blocked::Lane { .. })), "{slim:?}");
        // And it keeps clear of the wall and its cornice (by a hand more
        // than the cornice stands out): hung as near the wall as a piece
        // that stands may be, it is not.
        let cornice = level::CROWN.iter().map(|p| p.x).fold(0.0, f32::max);
        assert!(HANG_CLEAR >= cornice + 0.01 - 1e-6, "{cornice}");
        let pressed = Upright {
            at: hung(SIDE_HANG_MOST).at + dir2(facing.right()) * (HANG_CLEAR - WALL_GAP),
            ..hung(SIDE_HANG_MOST)
        };
        let err = upright_clear(map, &[], 0, &pressed).unwrap_err();
        assert!(matches!(err, Blocked::Wall { .. }), "{err}");
        let standing = Upright {
            y: (0.0, 0.5),
            hang: false,
            ..pressed
        };
        assert!(!matches!(
            upright_clear(map, &[], 0, &standing),
            Err(Blocked::Wall { .. })
        ));
        // The same, standing: it does not hang over anyone.
        let standing = Upright {
            y: (0.0, 0.5),
            hang: false,
            ..hung(0.24)
        };
        let stands = upright_clear(map, &[], 0, &standing);
        assert!(!matches!(stands, Err(Blocked::Lane { .. })), "{stands:?}");
    }

    #[test]
    fn the_way_to_a_creature_is_kept_as_tall_as_any_is_drawn() {
        // `enemies.rs` draws each kind as tall as its stage's ribs let it,
        // less its margin: within the lane its paint is never higher than
        // `Headroom::middle`. The way from your eye to a creature ahead is
        // kept clear that high, or a hanging piece could hide the top of a
        // head or a raised blade.
        let tallest = Theme::ALL
            .into_iter()
            .map(|theme| crate::enemies::Headroom::stage(theme).middle)
            .fold(0.0, f32::max);
        assert!(
            CREATURE_TALL >= tallest - 1e-6,
            "{CREATURE_TALL} under {tallest}"
        );
        assert!(
            CREATURE_TALL <= tallest + 1e-3,
            "{CREATURE_TALL} over {tallest}"
        );
        // And no narrower than the lane, which is what the bays keep clear
        // for it. (A creature's paint reaches past the lane's edge: what it
        // holds out there is not looked after here. That what hangs keeps
        // out of the lane, and so out of every body and head, is
        // `nothing_hangs_in_the_walking_lane`, and against every kind's own
        // paint `enemies::tests::every_kind_walks_clear_of_what_hangs`.)
        const { assert!(CREATURE_HALF >= depth::LANE_HALF) };
    }

    #[test]
    fn a_vertex_piece_hides_no_more_than_the_edge_of_a_creature() {
        // The way to a creature ahead is kept clear but for a vertex's
        // leave: a piece on the vertex before it may reach VERTEX_LANE from
        // the lane's middle line, inside a creature CREATURE_HALF wide. As
        // `upright_clear` looks (a creature one to three cells on, up to
        // CREATURE_FAR from the eye, the eye where it stands and through a
        // step forward), the most it hides of the creature's side is five
        // pixels of the 320 the view is wide.
        let focal = 160.0 / HALF_FRAME.tan();
        let mut most: f32 = 0.0;
        for n in 1..=3 {
            for stepped in [0.0, 0.25, 0.5, 0.75] {
                let far = n as f32 + EYE_BACK - stepped;
                let ahead = far - 0.5;
                if !(0.5..=CREATURE_FAR + 1e-3).contains(&far) || ahead <= 0.05 {
                    continue;
                }
                // Its outline at the vertex's depth, less the leave.
                let inside = CREATURE_HALF * ahead / far - VERTEX_LANE;
                most = most.max(inside * focal / ahead);
            }
        }
        println!("a vertex piece hides at most {most:.1} px of a creature's side");
        assert!(most > 1.0 && most <= 5.5, "{most} px");
    }

    #[test]
    fn nothing_hangs_in_the_walking_lane() {
        // As the ribs keep above `depth::CLEAR_LANE` there: no point of
        // what hangs, at any yaw it may take, within the lane's half width
        // of a cell's middle or of the line from there to the middle of a
        // cell you can step to.
        let mut hung = [0usize; 6];
        for case in cases() {
            let map = &case.floor.map;
            for p in case.props.pieces.iter().filter(|p| p.hangs()) {
                hung[case.theme as usize] += 1;
                assert!(level::WALL_HEIGHT - p.size.y < depth::CLEAR_LANE);
                let steps = (p.swing().min(PI) / (5.0 * PI / 180.0)).ceil() as i32;
                let home = cell_at(p.at());
                for k in -steps..=steps {
                    let turn = (k as f32 * 5.0 * PI / 180.0).clamp(-p.swing(), p.swing());
                    let end = across(p.order.home + turn) * p.size.x * 0.5;
                    let card = Shape::Bar(p.at() - end, p.at() + end);
                    for dy in -2..=2 {
                        for dx in -2..=2 {
                            let n = GridPos::new(home.x + dx, home.y + dy);
                            if !map.is_walkable(n) {
                                continue;
                            }
                            let ways = Facing::ALL
                                .into_iter()
                                .filter(|&d| map.can_step(n, d))
                                .map(|d| mid(n + d));
                            for to in std::iter::once(mid(n)).chain(ways) {
                                let near = gap(&card, &Shape::Bar(mid(n), to));
                                assert!(
                                    near >= depth::LANE_HALF - 1e-3,
                                    "{}: {p:?} comes {near} from the lane of {n:?}",
                                    case.name
                                );
                            }
                        }
                    }
                }
            }
        }
        println!(
            "hanging pieces: {:?}",
            Theme::ALL.map(|t| (t, hung[t as usize]))
        );
        // Every stage still hangs its dark shapes, but the crypt, which
        // hangs nothing (`the_crypt_is_furnished_quietly`).
        for theme in Theme::ALL {
            let n = hung[theme as usize];
            if theme == Theme::Crypt {
                assert_eq!(n, 0, "{theme:?}: {n} hanging pieces");
            } else {
                assert!(n >= 20, "{theme:?}: {n} hanging pieces");
            }
        }
        // The widest that fits by a wall and on a vertex.
        const {
            assert!(SIDE_HANG_MOST <= 0.5 - HANG_CLEAR - depth::LANE_HALF + 1e-6);
            assert!(VERTEX_HANG_MOST <= 1.0 - 2.0 * depth::LANE_HALF + 1e-6);
        };
    }

    #[test]
    fn nothing_hangs_where_a_lantern_or_a_grate_is() {
        // A lantern's coffer leaves no ceiling over most of its cell, out
        // as far as a corner piece stands. Were every ceiling of the
        // tombs' floors taken so, nothing would hang anywhere: not on a
        // vertex, not by a wall, and not the roots in their corners.
        // (The roots, a flat across a corner, hang only where every cell
        // sees them within FRONT_MOST of their front: on the test floors,
        // nowhere, so the lamps stand in for them here.)
        let mut hung = 0;
        for case in cases().iter().filter(|c| c.theme == Theme::Tombs) {
            hung += case.props.pieces.iter().filter(|p| p.hangs()).count();
            let map = &case.floor.map;
            let taken = Taken {
                ceilings: map.positions().filter(|&p| map.is_walkable(p)).collect(),
                ..case.taken.clone()
            };
            let props = plan(
                &case.floor,
                case.seed,
                case.theme,
                &case.rig,
                &case.bays,
                &taken,
            );
            assert!(!props.pieces.iter().any(Piece::hangs), "{}", case.name);
        }
        assert!(hung >= 50, "{hung} pieces hang in the tombs");
    }

    #[test]
    fn nothing_stands_on_what_is_taken() {
        for case in cases() {
            let (map, taken, bays) = (&case.floor.map, &case.taken, &case.bays);
            let stairs = case.floor.stairs;
            let before = stairs + case.floor.stairs_dir.back();
            let niche = case.floor.start;
            for p in &case.props.pieces {
                let name = format!("{}: {p:?}", case.name);
                // The way on's cell, the cell before it (its mouth), and the
                // niche you arrive in, before its arch.
                for cell in [p.cell, cell_at(p.at())] {
                    assert!(cell != stairs && cell != before && cell != niche, "{name}");
                }
                let along = p
                    .wall
                    .map(|dir| (p.at() - mid(p.cell)).dot(dir2(dir.right())));
                match p.spot {
                    Spot::Foot => {
                        let dir = p.wall.expect("a wall");
                        assert!(!map.is_walkable(p.cell + dir), "{name}");
                        // (A find stands by its light, whatever the wall
                        // behind the light is faced with.)
                        assert!(
                            p.role == Role::Find || !taken.dressed.contains(&(p.cell, dir)),
                            "{name}"
                        );
                        if taken.lights.contains(&(p.cell, dir)) && p.role == Role::Find {
                            // A find stands beside the accent light, not
                            // under it.
                            let accent = case.rig.iter().any(|f| {
                                f.cell == p.cell
                                    && f.mount == Mount::Wall(dir)
                                    && f.role == rig::Role::Accent
                            });
                            let beside = along.unwrap().abs() - p.size.x * 0.5;
                            assert!(accent && beside >= 0.06, "{name}");
                        } else if taken.lights.contains(&(p.cell, dir)) {
                            let sconce = case.rig.iter().any(|f| {
                                f.cell == p.cell
                                    && f.mount == Mount::Wall(dir)
                                    && matches!(f.kind, rig::Kind::WallTorch | rig::Kind::Candles)
                            });
                            // Short, under a sconce; or a signature's
                            // chief piece under the one it is set at.
                            assert!(
                                sconce
                                    && (p.size.y <= UNDER_SCONCE
                                        || (p.hero && p.size.y <= UNDER_HOST)),
                                "{name}"
                            );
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
                    Spot::Niche => {
                        // In a real niche of the bays', with 0.02 to
                        // spare at its sides and over its head, standing
                        // on its sill inside the wall.
                        let dir = p.wall.expect("a wall");
                        let r = bays
                            .niches()
                            .find(|r| r.cell == p.cell && r.dir == dir)
                            .unwrap_or_else(|| panic!("{name}: no niche"));
                        assert!(p.size.x * 0.5 + NICHE_SPARE <= r.half + 1e-4, "{name}");
                        assert!(p.size.y + NICHE_SPARE <= r.head - r.sill + 1e-4, "{name}");
                        assert!((p.order.at.y - p.size.y * 0.5 - r.sill).abs() < 1e-4);
                        let into = (p.at() - mid(p.cell)).dot(dir2(dir)) - 0.5;
                        assert!(into > 0.0 && into < r.depth, "{name}");
                        assert_eq!(p.order.form, Form::Decal, "{name}");
                    }
                    Spot::Face | Spot::Web | Spot::Drape => {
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
                        // Nothing hangs by a lantern or a grate.
                        assert!(!(p.hangs() && taken.ceilings.contains(&p.cell)), "{name}");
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
                // Nothing that stands reaches a brazier, however it turns
                // (a brazier is no solid of the bays'); nothing on the
                // floor lies under one.
                for &(q, dir) in &taken.corners {
                    let foot = brazier_foot(q, dir);
                    if p.upright() && !p.hangs() {
                        let steps = (p.swing().min(PI) / (5.0 * PI / 180.0)).ceil() as i32;
                        for k in -steps..=steps {
                            let yaw = p.order.home
                                + (k as f32 * 5.0 * PI / 180.0).clamp(-p.swing(), p.swing());
                            for point in card_points(p.at(), p.size.x, yaw) {
                                assert!(
                                    point.distance(foot) >= rig::at::BRAZIER_WIDTH * 0.5 + 0.02,
                                    "{name}: in the brazier at {foot}"
                                );
                            }
                        }
                    }
                    if p.spot == Spot::Floor {
                        let yaw = p.order.home + p.order.turn;
                        assert!(
                            to_rect(foot, p.at(), p.size * 0.5, yaw) > rig::at::BRAZIER_WIDTH,
                            "{name}: under the brazier"
                        );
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
            assert!(count(&|p| p.on_wall()) <= MAX_WALL, "{name}");
            // What the corridors and dead ends wear: a few things on
            // their walls, and at most a jar in a niche and a seam in the
            // floor besides.
            assert!(
                count(&|p| p.role == Role::Accent && p.spot != Spot::Floor) <= MAX_ACCENTS + 1,
                "{name}"
            );
            assert!(
                count(&|p| p.role == Role::Accent && p.spot == Spot::Floor) <= 1,
                "{name}"
            );
            assert!(count(&|p| p.spot == Spot::Floor) <= MAX_FLOOR, "{name}");
            // (No piece wears a halo: `no_prop_wears_a_halo`.)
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
    fn no_prop_wears_a_halo() {
        // A halo stands only where a light of the rig stands: no piece
        // wears one, the candles, the fungus and the lantern included, and
        // nothing handed to the kit asks for one.
        for case in cases() {
            let halos = case
                .props
                .orders()
                .iter()
                .filter(|o| o.halo.is_some())
                .count();
            assert_eq!(halos, MAX_HALOS, "{}", case.name);
        }
    }

    #[test]
    fn no_chief_piece_is_a_skull() {
        // Skulls lie only as remains, a few on a floor: never an
        // arrangement's chief piece, nor a skull dressed as a candlestick.
        // The crypt's bier is a coffin.
        for theme in Theme::ALL {
            let cast = cast(theme);
            for part in [cast.signature.first(), cast.vignette.first()]
                .into_iter()
                .flatten()
            {
                for name in part.names {
                    assert!(!name.contains("skull"), "{theme:?}: {name}");
                }
            }
        }
        assert_eq!(cast(Theme::Crypt).signature[0].names, ["coffin"]);
        assert_eq!(cast(Theme::Crypt).vignette[0].names, ["urn_plinth"]);
        // Wherever a cast has a skull, it lies on the floor, as remains.
        for theme in Theme::ALL {
            let cast = cast(theme);
            let parts = cast
                .signature
                .iter()
                .chain(cast.vignette)
                .chain(cast.loose)
                .chain(&cast.start)
                .chain(&cast.wall)
                .chain(&cast.web)
                .chain(&cast.seam)
                .chain(cast.find.iter().flat_map(|f| f.stands.iter().map(|s| &s.0)));
            for part in parts {
                for name in part.names.iter().filter(|n| n.contains("skull")) {
                    assert_eq!(part.spots, [FLOOR], "{theme:?}: {name}");
                }
            }
        }
        for case in cases() {
            for p in case.props.pieces.iter().filter(|p| p.hero) {
                assert_eq!(p.order.class, Class::Hero, "{}", case.name);
                assert!(!p.order.name.contains("skull"), "{}: {p:?}", case.name);
                if case.theme == Theme::Crypt {
                    assert_eq!(p.order.name, "coffin", "{}", case.name);
                }
            }
        }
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
                    let frames =
                        |p: &Piece| matches!(p.role, Role::Row | Role::Start | Role::Accent);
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
        // (Since you arrive in a niche in the first room's wall, a little
        // under a third: the rooms you look across stay as furnished.)
        assert!(share >= 0.3, "{share} of the rooms are empty");
    }

    #[test]
    fn what_matters_is_seen_from_your_way() {
        let n = cases().len();
        let (mut signed, mut seen, mut whole, mut vignettes, mut vignettes_seen) = (0, 0, 0, 0, 0);
        let (mut arrivals, mut framed, mut dim, mut clear_of_blade) = (0, 0, 0, 0);
        let (mut tiers, mut faced_on, mut middle) = ([0usize; 4], 0, 0);
        let mut by_theme = [[0usize; 8]; 6];
        for case in cases() {
            let (floor, props) = (&case.floor, &case.props);
            let map = &floor.map;
            let path = path(floor);
            let looks = looks(floor, &path);
            let cast = cast(case.theme);
            assert_eq!(path.first(), Some(&floor.start), "{}", case.name);
            assert_eq!(path.last(), Some(&floor.stairs), "{}", case.name);
            let t = &mut by_theme[case.theme as usize];
            if let Some(hero) = props.pieces.iter().find(|p| p.hero) {
                signed += 1;
                assert_eq!(hero.role, Role::Signature);
                assert_eq!(hero.order.class, Class::Hero, "{}", case.name);
                // Seen: from a cell of your way, facing the way you walk,
                // within two and a half cells, left of the middle or in
                // it, its edge clear of the frame's.
                let shows = |cell: GridPos, facing: Facing| {
                    sees(map, cell, facing, hero.at()).is_some_and(|(far, bearing)| {
                        far <= HERO_FAR + EYE_BACK
                            && (HERO_LEFT..=HERO_RIGHT).contains(&bearing)
                            && bearing.abs() + (hero.size.x * 0.5 / far).atan()
                                <= HALF_FRAME - HERO_EDGE + 1e-4
                    })
                };
                let shown = looks.iter().any(|&(cell, facing)| shows(cell, facing));
                assert!(shown || !props.signature_seen, "{}", case.name);
                seen += usize::from(props.signature_seen);
                // A wide piece along a wall is seen face on.
                if let (true, Some(view)) = (props.signature_seen, props.view("signature")) {
                    let wide = hero.spot == Spot::Foot && hero.size.x >= WIDE;
                    assert!(!wide || Some(view.facing) == hero.wall, "{}", case.name);
                    assert!(shows(view.at, view.facing), "{}", case.name);
                }
                // Its view shows it.
                if let Some(view) = props.view("signature") {
                    assert!(
                        sees(map, view.at, view.facing, hero.at()).is_some(),
                        "{}",
                        case.name
                    );
                    // And all that stands with it, well inside the frame
                    // and clear of your blade.
                    for p in props
                        .of(Role::Signature)
                        .filter(|p| p.upright() && !p.hangs())
                    {
                        let (far, bearing) = sees(map, view.at, view.facing, p.at())
                            .unwrap_or_else(|| panic!("{}: {p:?} is out of view", case.name));
                        let half = (p.size.x * 0.5 / far).atan();
                        assert!(
                            bearing.abs() + half <= HALF_FRAME - COMPANY_EDGE + 1e-4,
                            "{}: {p:?} at the frame's edge",
                            case.name
                        );
                        assert!(
                            p.hero || bearing <= BLADE_CLEAR,
                            "{}: {p:?} under the blade",
                            case.name
                        );
                    }
                }
                // Whole: its small lit piece is by it (a stage whose
                // signature has one), and its chief piece stands where
                // a light falls or right by one, with nothing green
                // within a cell.
                let needed: Vec<&Part> = cast.signature.iter().filter(|p| p.needed).collect();
                let has = needed.iter().all(|part| {
                    props
                        .of(Role::Signature)
                        .any(|p| !p.hero && part.names.contains(&p.order.name))
                });
                let lit = case.rig.iter().any(|f| lights(map, f, hero.at()))
                    || near_fixture(map, &case.rig, hero.at(), LIT_NEAR, false);
                let green = case
                    .taken
                    .ferns
                    .iter()
                    .any(|&(_, _, at)| flat(at).distance(hero.at()) < 1.0)
                    || case
                        .taken
                        .vines
                        .iter()
                        .any(|&(q, dir)| (mid(q) + dir2(dir) * 0.5).distance(hero.at()) < 1.0);
                // In the bright of its own light, not at the edge of its
                // reach.
                let bright = hero
                    .order
                    .shadow_from
                    .is_some_and(|light| flat(light).distance(hero.at()) <= HERO_LIT + 1e-3);
                let is_whole = has && lit && bright && !green;
                whole += usize::from(is_whole);
                t[6] += usize::from(is_whole);
                // Whole or not, it stands where its own light falls: in
                // the pool under a lantern's cone, not out at the edge of
                // its reach in the dark.
                let host = case
                    .rig
                    .iter()
                    .find(|f| Some(f.light_at()) == hero.order.shadow_from)
                    .expect("the signature's host");
                assert!(
                    lights(map, host, hero.at())
                        || flat(host.light_at()).distance(hero.at()) <= LIT_NEAR + 1e-3,
                    "{}: {hero:?} stands out of {host:?}'s light",
                    case.name
                );
            } else {
                assert_eq!(props.of(Role::Signature).count(), 0, "{}", case.name);
            }
            let vignette: Vec<&Piece> = props.of(Role::Vignette).collect();
            if let Some(chief) = vignette.first() {
                vignettes += 1;
                vignettes_seen += usize::from(props.view("vignette").is_some());
                // By the middle of your way (at its widest, between a
                // quarter and 85% of the way along it), at most a cell
                // off it, or two in a room.
                let at = path
                    .iter()
                    .position(|&p| chebyshev(p, chief.cell) <= 2)
                    .expect("the vignette is by your way");
                let len = path.len() as f32;
                let (lo, hi) = (len * VIGNETTE_SPAN.0 - 1.0, len * VIGNETTE_SPAN.1 + 1.0);
                let rooms = rig::rooms(map);
                let near = path.iter().enumerate().any(|(i, &p)| {
                    let off = if rooms.iter().any(|r| r.contains(&p)) {
                        2
                    } else {
                        1
                    };
                    chebyshev(p, chief.cell) <= off && (lo..=hi).contains(&(i as f32))
                });
                middle += usize::from(path.iter().enumerate().any(|(i, &p)| {
                    chebyshev(p, chief.cell) <= 1
                        && (len * 0.4 - 1.0..=len * 0.7 + 1.0).contains(&(i as f32))
                }));
                assert!(
                    near,
                    "{}: the vignette is at step {at} of {}",
                    case.name,
                    path.len()
                );
                // At a wall's foot, in a corner or in a niche (or, a round
                // piece too wide to sit by a wall clear of the lane, free
                // on a vertex); right by a light and in it.
                assert!(
                    matches!(chief.spot, Spot::Foot | Spot::Corner | Spot::Niche)
                        || (chief.spot == Spot::Vertex && chief.subject == Some(Subject::Round)),
                    "{}: {chief:?}",
                    case.name
                );
                let loosened = props.vignette_loosened;
                tiers[loosened as usize] += 1;
                if chief.spot != Spot::Niche {
                    // In a light (the haunted halls: within the reach of
                    // one); at its strictest, right by it.
                    let by = case.rig.iter().any(|f| {
                        let lit = if case.theme == Theme::Haunted {
                            map.in_sight(f.cell, cell_at(chief.at()))
                                && flat(f.light_at()).distance(chief.at())
                                    <= f.light.range * LIT_WITHIN
                        } else {
                            lights(map, f, chief.at())
                        };
                        lit && (loosened > 0
                            || flat(f.anchor()).distance(chief.at()) <= VIGNETTE_NEAR + 1e-3)
                    });
                    assert!(by, "{}: {chief:?} is not by a light", case.name);
                }
                // Its view: from your way, near, never along its wall,
                // all of it clear of the frame's edge, and not where
                // your blade is (right of the middle and low).
                let view = props.view("vignette").expect("the vignette's view");
                assert!(looks.contains(&(view.at, view.facing)), "{}", case.name);
                // Looked at face on; where the rules were loosened, from
                // along its wall only if it turns far enough to be no
                // sliver.
                let face_on = faced(chief.spot, chief.wall, view.facing);
                assert!(
                    face_on || (loosened >= 2 && chief.swing() >= FOOT_SWINGS[1] - 1e-3),
                    "{}: {chief:?} is seen along its wall",
                    case.name
                );
                faced_on += usize::from(face_on);
                let at = if chief.spot == Spot::Niche {
                    mid(chief.cell) + dir2(chief.wall.expect("a wall")) * 0.45
                } else {
                    chief.at()
                };
                let (far, bearing) = sees(map, view.at, view.facing, at).expect("in view");
                let most = HERO_FAR + if loosened >= 3 { 1.0 } else { 0.0 };
                assert!(
                    far <= most + EYE_BACK && (HERO_LEFT..=HERO_RIGHT).contains(&bearing),
                    "{}: the vignette at {far}, {bearing}",
                    case.name
                );
                clear_of_blade += usize::from(bearing <= 0.0);
                t[7] += usize::from(bearing <= 0.0);
            } else {
                assert!(props.view("vignette").is_none(), "{}", case.name);
            }
            // The first view: a dark piece before a lit end, where the
            // line you arrive facing is three cells or more.
            let (start, facing) = (floor.start, floor.start_facing);
            let mut steps = 0;
            while map.can_step((0..steps).fold(start, |p, _| p + facing), facing) {
                steps += 1;
            }
            // (A first view with no light far enough beyond where a
            // hanger could hang gets none: there is nothing for it to
            // stand against.)
            let lit = case.rig.iter().any(|f| {
                sees(map, start, facing, flat(f.light_at()))
                    .is_some_and(|(far, _)| far >= 1.5 + EYE_BACK + DARK_BEFORE)
            });
            dim += usize::from(steps >= 3 && !lit);
            // (The tombs have no hanger slim enough to hang by a wall.)
            if steps >= 3 && lit && !cast.row_side.is_empty() {
                arrivals += 1;
                let dark = props.pieces.iter().filter(|p| p.upright()).any(|p| {
                    matches!(p.role, Role::Row | Role::Start)
                        && sees(map, start, facing, p.at()).is_some()
                });
                framed += usize::from(dark);
                t[4] += 1;
                t[5] += usize::from(dark);
            }
            t[0] += usize::from(props.pieces.iter().any(|p| p.hero));
            t[1] += usize::from(props.signature_seen);
            t[2] += usize::from(props.of(Role::Vignette).count() > 0);
            t[3] += usize::from(props.of(Role::Row).count() > 0);
        }
        for theme in Theme::ALL {
            let t = by_theme[theme as usize];
            println!(
                "{theme:?}: signature {}, seen {}, whole {}, vignette {} ({} clear of the \
                 blade), rows {}, first views {} of {}",
                t[0], t[1], t[6], t[2], t[7], t[3], t[5], t[4]
            );
        }
        println!(
            "signature on {signed} of {n}, seen on {seen}, whole on {whole}; vignette on \
             {vignettes}, seen on {vignettes_seen}, clear of the blade on {clear_of_blade}, \
             face on {faced_on}, by the middle of your way {middle}, by how far loosened \
             {tiers:?}; first views framed {framed} of \
             {arrivals} ({dim} more have no light far enough in view)"
        );
        assert!(share(signed, n) >= 0.8, "signatures: {signed} of {n}");
        // Every stage's chief piece is seen from your way, the crypt's bier
        // as well: standing free on a vertex under its room's ring (no
        // longer at a wall's foot, where, a seated slab, it was seen along
        // its wall as a flat card at a slant, so it stood face on to your
        // way on one floor in ten), it is seen on 77 of the 80 test floors.
        assert!(share(seen, n) >= 0.8, "signatures seen: {seen} of {n}");
        let crypt = by_theme[Theme::Crypt as usize][1];
        let crypt_n = n / Theme::ALL.len();
        assert!(
            share(crypt, crypt_n) >= 0.9,
            "the crypt's biers seen: {crypt} of {crypt_n}"
        );
        assert!(share(whole, signed) >= 0.8, "whole: {whole} of {signed}");
        assert!(
            share(vignettes_seen, n) >= 0.7,
            "vignettes: {vignettes_seen} of {n}"
        );
        assert!(
            share(clear_of_blade, vignettes) >= 0.9,
            "vignettes clear of the blade: {clear_of_blade} of {vignettes}"
        );
        // (Fewer first views are framed than when a dark piece could hang
        // right before its light: it now hangs near you, a cell and a
        // half or more before a light, or not at all.)
        assert!(
            share(framed, arrivals) >= 0.5,
            "first views: {framed} of {arrivals}"
        );
    }

    #[test]
    fn rows_are_dark_shapes_near_you_before_a_far_light() {
        let (mut rows, mut dark) = (0, 0);
        for case in cases() {
            let (props, map) = (&case.props, &case.floor.map);
            let hero = props.pieces.iter().find(|p| p.hero);
            let by_fixture = |p: &Piece| near_fixture(map, &case.rig, p.at(), LIT_NEAR, false);
            for p in props
                .pieces
                .iter()
                .filter(|p| p.role == Role::Row || p.role == Role::Start)
            {
                rows += 1;
                // Dark, unless a light is right by it; and before a
                // light.
                assert!(p.upright(), "{}: {p:?}", case.name);
                assert_eq!(
                    p.order.class == Class::Frame,
                    !by_fixture(p),
                    "{}: {p:?}",
                    case.name
                );
                dark += usize::from(p.order.class == Class::Frame);
                assert!(p.order.shadow_from.is_some(), "{}: {p:?}", case.name);
                // No dead lantern beside a flame.
                assert!(
                    p.order.name != "hanging_lantern"
                        || !near_fixture(map, &case.rig, p.at(), LANTERN_APART, true),
                    "{}: {p:?}",
                    case.name
                );
            }
            // No piece anywhere is dark within a cell of a light.
            for p in &props.pieces {
                assert!(
                    p.order.class != Class::Frame || !by_fixture(p),
                    "{}: {p:?} is dark by a light",
                    case.name
                );
            }
            // The hanger by the start hangs near you in the first view,
            // well before a light in it, clear of the interface.
            let (start, facing) = (case.floor.start, case.floor.start_facing);
            for p in props.of(Role::Start) {
                let (near, side) = sees(map, start, facing, p.at()).expect("in the first view");
                let light = p.order.shadow_from.expect("a light");
                let (far, _) = sees(map, start, facing, flat(light)).expect("its light too");
                assert!(far >= near + DARK_BEFORE - 1e-3, "{}: {p:?}", case.name);
                let along = (p.at() - mid(start)).dot(dir2(facing));
                assert!(along <= DARK_NEAR + 1e-3, "{}: {p:?}", case.name);
                assert!(side.abs() <= FRAME_SIDE, "{}: {p:?}", case.name);
                assert!(p.hangs(), "{}: {p:?}", case.name);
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
            for &(from, dir, group) in &props.rows {
                let pieces: Vec<&Piece> = props
                    .pieces
                    .iter()
                    .filter(|p| p.order.group == group)
                    .collect();
                assert!(!pieces.is_empty(), "{}: an empty row", case.name);
                let eye = mid(from) - dir2(dir) * EYE_BACK;
                let along = |at: Vec2| (at - mid(from)).dot(dir2(dir));
                let right = |at: Vec2| (at - eye).dot(dir2(dir.right())) > 0.0;
                for p in &pieces {
                    assert_eq!(p.role, Role::Row, "{}", case.name);
                    // Near you, at least a cell and a half before the
                    // light the line leads to, clear of the interface.
                    let light = flat(p.order.shadow_from.expect("a light"));
                    assert!(
                        along(light) >= along(p.at()) + DARK_BEFORE - 1e-3,
                        "{}: {p:?} is not well before its light",
                        case.name
                    );
                    assert!(along(p.at()) <= DARK_NEAR + 1e-3, "{}: {p:?}", case.name);
                    assert!(
                        bearing(eye, dir, p.at()).abs() <= FRAME_SIDE,
                        "{}: {p:?}",
                        case.name
                    );
                    // So near you, nothing stands on the right: your
                    // blade is there.
                    assert!(
                        p.hangs() || !right(p.at()) || along(p.at()) > 2.0,
                        "{}: {p:?} stands under the blade",
                        case.name
                    );
                    // Never on the chief piece's side of its line within
                    // two cells of it.
                    if let Some(hero) = hero {
                        let side = |at: Vec2| (at - eye).dot(dir2(dir.right())).signum();
                        assert!(
                            p.at().distance(hero.at()) > 2.0 || side(p.at()) != side(hero.at()),
                            "{}: {p:?} stands before the chief piece",
                            case.name
                        );
                    }
                }
                // One piece, or two: never side by side, one on each
                // side of the line.
                assert!(
                    pieces.len() <= 2,
                    "{}: {} in a row",
                    case.name,
                    pieces.len()
                );
                if let [a, b] = pieces[..] {
                    assert!(
                        (along(a.at()) - along(b.at())).abs() > 0.9,
                        "{}: a pair side by side",
                        case.name
                    );
                    assert_ne!(right(a.at()), right(b.at()), "{}", case.name);
                }
                // Its view is from the line's start.
                let view = props.view("row").expect("a row's view");
                assert!(
                    props
                        .rows
                        .iter()
                        .any(|&(f, d, _)| (f, d) == (view.at, view.facing)),
                    "{}",
                    case.name
                );
                // No tall narrow dark thing stands alone by the line's
                // lit end: it would read as someone waiting there.
                let mut end = from;
                while map.can_step(end, dir) {
                    end = end + dir;
                }
                for p in props.pieces.iter().filter(|p| {
                    p.upright()
                        && !p.hangs()
                        && p.order.class == Class::Frame
                        && p.size.y > FIGURE.0
                        && p.size.x < FIGURE.1
                        && p.at().distance(mid(end)) <= 1.5
                }) {
                    let company = props.pieces.iter().any(|q| {
                        q.upright()
                            && !q.hangs()
                            && q.at() != p.at()
                            && q.at().distance(p.at()) <= 1.1
                    });
                    assert!(company, "{}: {p:?} stands alone by a row's end", case.name);
                }
            }
            // The shard stands only against the columns.
            for p in props
                .pieces
                .iter()
                .filter(|p| p.order.name == "obsidian_shard")
            {
                let columns = props.pieces.iter().any(|q| {
                    q.order.name == "basalt_columns" && q.at().distance(p.at()) <= 1.1 + 1e-3
                });
                assert!(columns, "{}: {p:?} stands alone", case.name);
            }
            // What hangs aside of a signature hangs over no corner of a
            // cell of your way.
            let way = path(&case.floor);
            let cast = cast(case.theme);
            for p in props.of(Role::Signature).filter(|p| {
                p.spot == Spot::Vertex
                    && cast.signature[1..]
                        .iter()
                        .any(|part| part.aside && part.names.contains(&p.order.name))
            }) {
                for (dx, dy) in [(-0.1, -0.1), (0.1, -0.1), (-0.1, 0.1), (0.1, 0.1)] {
                    let cell = cell_at(p.at() + Vec2::new(dx, dy));
                    assert!(!way.contains(&cell), "{}: {p:?} is by your way", case.name);
                }
            }
        }
        println!("{rows} row pieces and start hangers, {dark} of them dark");
        assert!(rows > cases().len() / 2, "{rows} row pieces in all");
        assert!(dark * 10 >= rows * 7, "{dark} of {rows} are dark");
    }

    #[test]
    fn no_wide_piece_is_a_sliver_from_your_way() {
        // A slab at a wall's foot seen along its wall is a sliver: from no
        // cell of your way within two, looking any way (you may turn back),
        // is one in view turned less than HERO_TURNED toward you. A seated
        // slab (the crypt's bier), a box painted face on, shows more of its
        // face (SEATED_WIDE_TURNED) from every cell that sees it, on your
        // way or off it: seen nearly along its wall it was a flat card at a
        // slant, thinned to see-through.
        let (mut wide, mut seated, mut seen_seated) = (0, 0, 0);
        for case in cases() {
            let map = &case.floor.map;
            let solids = case.bays.solids(case.seed);
            let way = path(&case.floor);
            for p in case
                .props
                .pieces
                .iter()
                .filter(|p| p.spot == Spot::Foot && p.size.x >= WIDE)
            {
                wide += 1;
                let seats = prop_view::INTO_STONE.contains(&p.order.place);
                seated += usize::from(seats);
                let wall = dir2(p.wall.expect("a wall"));
                let mut seen = 0;
                for cell in map.positions().filter(|&c| map.is_walkable(c)) {
                    let near = if seats {
                        true
                    } else {
                        way.contains(&cell) && chebyshev(cell, p.cell) <= 2
                    };
                    if !near {
                        continue;
                    }
                    for facing in Facing::ALL {
                        if shows(map, &solids, cell, facing, p.at()).is_none() {
                            continue;
                        }
                        seen += 1;
                        let eye = mid(cell) - dir2(facing) * EYE_BACK;
                        let ray = (p.at() - eye).normalize();
                        let turned = (ray.dot(wall).abs().asin() + p.swing()).min(FRAC_PI_2);
                        let least = if seats {
                            SEATED_WIDE_TURNED
                        } else {
                            HERO_TURNED
                        };
                        assert!(
                            turned >= least - 1e-4,
                            "{}: {p:?} is a sliver from {cell:?} looking {facing:?}",
                            case.name
                        );
                    }
                }
                seen_seated += usize::from(seats && seen > 0);
            }
        }
        // (The crypt's bier stands at a wall's foot only where no cell
        // sees it along its wall: on the test floors, nowhere; it stands
        // free on a room's vertex instead, `the_crypt_is_furnished_quietly`.
        // Every wide piece painted from one side now stands at a wall's foot
        // only where every cell sees it within FRONT_MOST of its front,
        // `every_painted_piece_holds_from_every_cell_that_sees_it`: on the
        // test floors, nowhere.)
        println!("{wide} wide pieces at a wall's foot, {seated} seated ({seen_seated} seen)");
    }

    /// Every cell you can walk to from the start of `floor`.
    fn reachable(floor: &Floor) -> Vec<GridPos> {
        let map = &floor.map;
        let mut seen = vec![floor.start];
        let mut next = 0;
        while next < seen.len() {
            let p = seen[next];
            next += 1;
            for d in Facing::ALL {
                if map.can_step(p, d) && !seen.contains(&(p + d)) {
                    seen.push(p + d);
                }
            }
        }
        seen
    }

    #[test]
    fn every_painted_piece_holds_from_every_cell_that_sees_it() {
        // The owner, from the live keep: a barrel at a wall's foot, turned
        // a little toward you, "looks awesome from the front", but seen
        // from along its wall it was squashed into the stone; the
        // chandeliers and the hooks on the ceiling hold from everywhere.
        // So from every cell you can walk to, looking each of the four
        // ways, no upright piece on screen and over SEEN_TALL pixels tall
        // is seen more than FRONT_MOST off its painted front (as the prop
        // kit turns it), nor as a sliver narrower than SLIVER_PX pixels of
        // the canvas. A round piece turns fully toward you and passes by
        // being what it is; one painted from one side passes only where it
        // stands.
        let (mut pieces, mut looks, mut round, mut fronted) = (0, 0, 0, 0);
        let mut worst: f32 = 0.0;
        for case in cases() {
            let map = &case.floor.map;
            let cells = reachable(&case.floor);
            for p in case.props.pieces.iter().filter(|p| p.upright()) {
                pieces += 1;
                match p.subject {
                    Some(Subject::Round) if !p.hangs() => round += 1,
                    Some(Subject::Fronted) => fronted += 1,
                    _ => {}
                }
                for &cell in &cells {
                    for facing in Facing::ALL {
                        let Some(s) =
                            seen(map, cell, facing, p.at(), p.order.home, p.swing(), p.size)
                        else {
                            continue;
                        };
                        if s.tall < SEEN_TALL {
                            continue;
                        }
                        looks += 1;
                        worst = worst.max(s.off);
                        assert!(
                            !s.askew(),
                            "{}: {} at {:?} ({:?}) seen {:.0} degrees off its front, {:.1} px \
                             wide, from {cell:?} looking {facing:?}",
                            case.name,
                            p.order.name,
                            p.at(),
                            p.spot,
                            s.off.to_degrees(),
                            s.wide,
                        );
                    }
                }
            }
        }
        println!(
            "{pieces} upright pieces ({round} round standing, {fronted} painted from one side), \
             {looks} looks, the worst {:.1} degrees off a front",
            worst.to_degrees()
        );
        assert!(pieces >= 1500 && round >= 600 && fronted >= 150 && looks >= 30_000);
        // And the rule bites: the owner's barrel as it stood, at the foot of
        // a wall a little out from it and turned 20 degrees, looked at from
        // the next cell along its wall.
        let case = cases()
            .iter()
            .find(|c| {
                c.theme == Theme::FallenKeep && c.props.pieces.iter().any(|p| p.seated_round())
            })
            .expect("a keep with a round piece seated off its wall");
        let map = &case.floor.map;
        let (q, wall, along) = map
            .positions()
            .filter(|&q| map.is_walkable(q))
            .flat_map(|q| Facing::ALL.map(|d| (q, d)))
            .find_map(|(q, d)| {
                let along = [d.left(), d.right()]
                    .into_iter()
                    .find(|&s| map.can_step(q, s) && !map.is_walkable(q + s + d))?;
                (!map.is_walkable(q + d)).then_some((q, d, along))
            })
            .expect("a wall with a cell along it");
        let at = mid(q) + dir2(wall) * (0.5 - FOOT_OUT);
        let home = yaw_of(-dir2(wall));
        let barrel = Vec2::new(0.43, 0.62);
        let from = seen(
            map,
            q + along,
            along.back(),
            at,
            home,
            FOOT_SWINGS[2],
            barrel,
        )
        .expect("seen from along its wall");
        assert!(from.askew(), "{from:?}");
        // Turned fully toward you, it is not.
        let from = seen(map, q + along, along.back(), at, home, PI, barrel).expect("seen");
        assert!(!from.askew(), "{from:?}");
    }

    #[test]
    fn a_round_piece_is_seated_off_its_walls_and_turns_fully() {
        // Turned any way, its body never cuts into the stone: its middle
        // is half its width off every wall (a hand more where the stage
        // seats its pieces, clear of the skirting), where a real barrel's
        // is, and its pool of shade lies on the floor round its foot.
        let mut seated = 0;
        for case in cases() {
            let map = &case.floor.map;
            // (One against an end wall turns part way:
            // `a_wide_round_piece_stands_against_an_end_wall`.)
            for p in case
                .props
                .pieces
                .iter()
                .filter(|p| p.seated_round() && p.swing() >= PI)
            {
                seated += 1;
                assert_eq!(
                    p.order.form,
                    Form::Card { swing: PI },
                    "{}: {p:?}",
                    case.name
                );
                assert!(p.order.ground && !p.order.strip, "{}: {p:?}", case.name);
                let gap = if prop_view::INTO_STONE.contains(&p.order.place) {
                    SKIRTING_CLEAR
                } else {
                    WALL_GAP
                };
                let c = cell_at(p.at());
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let n = GridPos::new(c.x + dx, c.y + dy);
                        if !map.is_walkable(n) {
                            let off = rig::distance_to_cell(up(p.at(), 0.0), n);
                            assert!(
                                off >= p.size.x * 0.5 + gap - 1e-3,
                                "{}: {p:?} {off} off the wall {n:?}",
                                case.name
                            );
                        }
                    }
                }
            }
        }
        assert!(
            seated >= 300,
            "{seated} round pieces seated off their walls"
        );
    }

    #[test]
    fn a_wide_round_piece_stands_against_an_end_wall() {
        // A judge, of the keep seen head on: "barrel facing the camera
        // against the back wall, round, banded and solid, looks great";
        // the owner, of the same barrel: it "looks awesome from the front".
        // Too wide to stand fully turned at a wall's foot clear of the lane,
        // a barrel stands there only as a wide piece does: in the middle of
        // a face, against its wall (nearer it than half its width, never
        // into it), turning part way, and only where every cell you can
        // walk to sees it within ROUND_MOST of its front.
        let (mut against, mut barrels, mut vertex) = (0, 0, 0);
        let mut worst: f32 = 0.0;
        for case in cases() {
            let map = &case.floor.map;
            let cells = reachable(&case.floor);
            let gap = if prop_view::INTO_STONE.contains(&cast(case.theme).place) {
                SKIRTING_CLEAR
            } else {
                WALL_GAP
            };
            for p in case
                .props
                .pieces
                .iter()
                .filter(|p| p.upright() && !p.hangs())
            {
                let barrel = p.order.name.starts_with("barrel");
                if barrel && p.spot == Spot::Vertex {
                    vertex += 1;
                }
                if !(p.seated_round() && p.spot == Spot::Foot && p.swing() < PI) {
                    continue;
                }
                against += 1;
                barrels += usize::from(barrel);
                let name = format!("{}: {p:?}", case.name);
                let (w, swing) = (p.size.x, p.swing());
                let wall = p.wall.expect("its wall");
                assert!(w + gap > 0.5 - ROUND_LANE, "{name}");
                assert!(p.order.ground && !p.order.strip, "{name}");
                // In the middle of its face.
                let v = p.at() - mid(p.cell);
                assert!(v.dot(dir2(wall.right())).abs() < 1e-3, "{name}");
                // Nearer its wall than half its width, its ends never into
                // the stone nor into the lane, however it turns.
                let off = 0.5 - v.dot(dir2(wall));
                let reach = w * 0.5 * swing.sin();
                assert!(off < w * 0.5 + gap, "{name}");
                assert!(off - reach >= gap - 1e-3, "{name}");
                assert!(off + reach <= 0.5 - ROUND_LANE + 1e-3, "{name}");
                // No light falls on it far more strongly than on the stone
                // it is seen against.
                let lit = lit_over_wall(map, &case.rig, p.at(), p.size.y, wall);
                assert!(lit <= LIT_AGAINST, "{name} lit {lit:.2} times its wall");
                for &cell in &cells {
                    for facing in Facing::ALL {
                        let Some(s) = seen(map, cell, facing, p.at(), p.order.home, swing, p.size)
                        else {
                            continue;
                        };
                        if s.tall >= SEEN_TALL {
                            worst = worst.max(s.off);
                        }
                        assert!(
                            !s.beyond(ROUND_MOST),
                            "{name} seen {:.0} degrees off its front from {cell:?} looking \
                             {facing:?}",
                            s.off.to_degrees()
                        );
                    }
                }
            }
        }
        println!(
            "{against} round pieces against an end wall ({barrels} barrels; {vertex} barrels on \
             a vertex), the worst seen {:.1} degrees off its front",
            worst.to_degrees()
        );
        assert!(against >= 25 && barrels >= 6, "{against} {barrels}");
    }

    #[test]
    fn a_piece_against_an_end_wall_is_not_lit_far_over_its_stone() {
        // An ember deep's kettle against the wall a view ends on read as a
        // faint, washed-out ghost against the glow behind it. It
        // stood a third of a cell from the lava vent in its cell's middle,
        // between the lava and the wall, and took about twice the light
        // the stone behind it did: its dark iron and coals burned to the
        // rock's own lit orange. A lantern overhead in the same place
        // lights the piece and its wall alike, as the keep's barrels are.
        let mut map = Map::filled(5, 5, Tile::Wall);
        for y in 1..4 {
            for x in 1..4 {
                map.set(GridPos::new(x, y), Tile::Floor);
            }
        }
        let q = GridPos::new(2, 2);
        let light = |kind, mount, lumens, range| Fixture {
            kind,
            role: rig::Role::Key,
            cell: q,
            mount,
            light: rig::Light {
                color: Color::WHITE,
                lumens,
                range,
                cone: None,
                recolour: false,
            },
        };
        let vent = light(rig::Kind::LavaVent, rig::Mount::Floor, 19500.0, 1.5);
        let lantern = light(rig::Kind::CeilingLantern, rig::Mount::Ceiling, 33000.0, 3.6);
        // (The ember deep seats nothing off its skirting: `WALL_GAP`.)
        let out = (0.5 - ROUND_LANE + WALL_GAP) * 0.5;
        for wall in Facing::ALL {
            // The kettle on its tripod, as it stood against the wall.
            let at = mid(q) + dir2(wall) * (0.5 - out);
            let by_vent = lit_over_wall(&map, &[vent], at, 0.6, wall);
            let by_lantern = lit_over_wall(&map, &[lantern], at, 0.6, wall);
            assert!(by_vent > LIT_AGAINST, "{wall:?}: {by_vent:.2}");
            assert!(by_lantern < 1.2, "{wall:?}: {by_lantern:.2}");
            // A light in a room behind the wall lights neither.
            let behind = Fixture {
                cell: q + wall + wall,
                ..vent
            };
            assert_eq!(lit_over_wall(&map, &[behind], at, 0.6, wall), 0.0);
        }
    }

    #[test]
    fn every_cast_says_what_its_pieces_are_painted_as() {
        // Marked in the data, beside the parts: never guessed from a name.
        for theme in Theme::ALL {
            let cast = cast(theme);
            let mut names: Vec<&str> = Vec::new();
            let parts = cast
                .signature
                .iter()
                .chain(cast.vignette)
                .chain(cast.loose)
                .chain(cast.start.iter())
                .chain(
                    cast.find
                        .iter()
                        .flat_map(|f| f.stands.iter().map(|(p, _)| p)),
                );
            for part in parts {
                let upright = part
                    .spots
                    .iter()
                    .any(|s| matches!(s, Spot::Vertex | Spot::Corner | Spot::Foot | Spot::Hang));
                if upright {
                    names.extend(part.names);
                }
            }
            names.extend(cast.row_vertex);
            names.extend(cast.row_side);
            for name in names {
                let marked: Vec<Subject> = cast
                    .subjects
                    .iter()
                    .filter(|(n, _)| *n == name)
                    .map(|&(_, s)| s)
                    .collect();
                assert_eq!(
                    marked.len(),
                    1,
                    "{}: {name} is marked {marked:?}",
                    cast.place
                );
                let art = prop_view::art(cast.place, name).expect("its art");
                assert_eq!(
                    marked[0] == Subject::Hung,
                    art.kind == Kind::Hanging,
                    "{}: {name}",
                    cast.place
                );
            }
            for (name, _) in cast.subjects {
                assert!(prop_view::art(cast.place, name).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn what_stands_throws_a_shadow_that_stays_on_open_floor() {
        let (mut thrown, mut standing) = (0, 0);
        for case in cases() {
            let map = &case.floor.map;
            for p in &case.props.pieces {
                let art = prop_view::art(p.order.place, p.order.name).expect("its art");
                let shadow = prop_view::thrown(&p.order, art);
                let lit = matches!(
                    p.role,
                    Role::Signature | Role::Row | Role::Start | Role::Vignette
                ) && p.upright()
                    && !p.hangs();
                standing += usize::from(lit);
                let Some(shadow) = shadow else {
                    continue;
                };
                thrown += 1;
                // Only what stands in an arrangement or a row throws one,
                // away from its own light.
                assert!(lit, "{}: {p:?} throws a shadow", case.name);
                let light = flat(p.order.shadow_from.expect("its light"));
                let reach = shadow.tip - shadow.foot;
                assert!(reach.length() <= SHADOW_MOST + 1e-4, "{}: {p:?}", case.name);
                assert!(
                    reach.dot(shadow.foot - light) > 0.0,
                    "{}: {p:?} throws its shadow at its light",
                    case.name
                );
                // It never crosses a wall: from foot to tip the floor is
                // open.
                for k in 0..=20 {
                    let at = shadow.foot + reach * (k as f32 / 20.0);
                    assert!(
                        map.is_walkable(cell_at(at)),
                        "{}: {p:?} throws its shadow through a wall",
                        case.name
                    );
                }
            }
        }
        println!("{thrown} thrown shadows from {standing} standing pieces");
        assert!(
            thrown * 2 >= standing,
            "{thrown} of {standing} throw a shadow"
        );
    }

    #[test]
    fn finds_and_what_the_corridors_wear_keep_their_places() {
        let (mut finds, mut accents, mut niches, mut bowls, mut on_walls) = (0, 0, 0, 0, 0);
        let mut on_way = 0;
        for case in cases() {
            let (map, props) = (&case.floor.map, &case.props);
            let rooms = rig::rooms(map);
            let lit = |at: Vec2| case.rig.iter().any(|f| lights(map, f, at));
            let reached = |at: Vec2| {
                case.rig.iter().any(|f| {
                    map.in_sight(f.cell, cell_at(at))
                        && flat(f.light_at()).distance(at) <= f.light.range * LIT_WITHIN
                })
            };
            let way = path(&case.floor);
            // A find stands by the floor's accent light, and never within
            // three cells of the signature.
            let found: Vec<&Piece> = props.of(Role::Find).collect();
            finds += usize::from(!found.is_empty());
            for p in &found {
                let accent = case
                    .rig
                    .iter()
                    .find(|f| f.role == rig::Role::Accent && f.cell == p.cell)
                    .unwrap_or_else(|| panic!("{}: {p:?} is by no accent", case.name));
                assert!(
                    flat(accent.anchor()).distance(p.at()) <= 0.7,
                    "{}",
                    case.name
                );
                for s in props.of(Role::Signature) {
                    assert!(
                        s.at().distance(p.at()) >= FIND_APART,
                        "{}: {p:?} is by the signature",
                        case.name
                    );
                }
                assert_ne!(p.order.class, Class::Frame, "{}: {p:?}", case.name);
                // Where its light does not fall on it (the keep's window
                // shines out into the room), it is no tall narrow shape,
                // someone standing in the dark: but for the shield, broad
                // across its top.
                let figure = p.size.y > FIGURE.0 && p.size.x < FIGURE.1;
                assert!(
                    lit(p.at()) || !figure || p.order.name == "shield",
                    "{}: {p:?} stands in the dark like someone waiting",
                    case.name
                );
            }
            for p in props.of(Role::Accent) {
                accents += 1;
                let name = format!("{}: {p:?}", case.name);
                match p.spot {
                    // On a wall of a long corridor, within a light's
                    // reach.
                    Spot::Face | Spot::Drape => {
                        assert!(!rooms.iter().any(|r| r.contains(&p.cell)), "{name}");
                        let run = |d: Facing| {
                            let (mut q, mut n) = (p.cell, 0);
                            while map.can_step(q, d) && !rooms.iter().any(|r| r.contains(&(q + d)))
                            {
                                q = q + d;
                                n += 1;
                            }
                            n
                        };
                        let wall = p.wall.expect("a wall");
                        assert!(run(wall.left()) + run(wall.right()) >= 2, "{name}");
                        assert!(reached(p.at()), "{name}");
                        on_walls += 1;
                        on_way += usize::from(way.contains(&p.cell));
                    }
                    // In an upper corner of a lit dead end.
                    Spot::Web => {
                        let open = Facing::ALL
                            .into_iter()
                            .filter(|&f| map.is_walkable(p.cell + f))
                            .count();
                        assert_eq!(open, 1, "{name}");
                        assert!(reached(p.at()), "{name}");
                    }
                    // A jar in a lit niche by your way.
                    Spot::Niche => {
                        assert_eq!(p.order.name, NICHE_JAR, "{name}");
                        assert!(way.iter().any(|&c| chebyshev(c, p.cell) <= 1), "{name}");
                        niches += 1;
                    }
                    // A glowing seam in the floor of your way.
                    Spot::Floor => {
                        assert!(p.order.glow > 0.0, "{name}");
                        assert!(way.iter().any(|&c| chebyshev(c, p.cell) <= 1), "{name}");
                    }
                    _ => panic!("{name}: an accent at {:?}", p.spot),
                }
            }
            bowls += props
                .of(Role::Vignette)
                .filter(|p| p.spot == Spot::Niche)
                .count();
            // Whatever is painted dark (all that hangs) or drawn dark has
            // a light behind it or on it: a row's piece and the start's
            // hanger the light of their line; a signature's its host; on
            // a wall, a lit face; anything else stands in the light.
            for p in &props.pieces {
                let art = prop_view::art(p.order.place, p.order.name).expect("its art");
                if art.kind != Kind::Hanging && p.order.class != Class::Frame {
                    continue;
                }
                let ok = match p.role {
                    _ if !p.upright() => reached(p.at()),
                    Role::Row | Role::Start | Role::Signature => p.order.shadow_from.is_some(),
                    _ => lit(p.at()),
                };
                assert!(ok, "{}: {p:?} is dark with no light by it", case.name);
            }
        }
        println!(
            "finds on {finds} floors; {accents} accents ({on_walls} on corridor walls, {on_way} \
             of them on your way; {niches} jars in niches); {bowls} bowls in niches"
        );
        assert!(finds >= 40, "{finds} finds");
        assert!(on_walls >= 80, "{on_walls} things on corridor walls");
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
                .chain(&cast.start)
                .chain(&cast.wall)
                .chain(&cast.web)
                .chain(&cast.seam)
                .chain(cast.find.iter().flat_map(|f| f.stands.iter().map(|s| &s.0)));
            for part in parts {
                assert!(!part.names.is_empty() && !part.spots.is_empty());
                for name in part.names {
                    let a = art(name);
                    let [w, _] = a.size;
                    // Some anchor of the part takes it.
                    let fits = part.spots.iter().any(|spot| match spot {
                        Spot::Vertex => {
                            matches!(a.kind, Kind::Standing | Kind::Hanging)
                                && w <= VERTEX_MOST
                                && (a.kind != Kind::Hanging || w <= VERTEX_HANG_MOST)
                        }
                        Spot::Corner => {
                            matches!(a.kind, Kind::Standing | Kind::Hanging)
                                && w <= CORNER_FLAT_MOST
                        }
                        Spot::Foot => a.kind == Kind::Standing && w <= FOOT_MOST,
                        Spot::Face => a.kind == Kind::Wall,
                        Spot::Web | Spot::Drape => a.kind == Kind::Hanging,
                        Spot::Niche => a.kind == Kind::Standing,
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
                assert!(
                    a.kind != Kind::Hanging || a.size[0] <= VERTEX_HANG_MOST,
                    "{name}"
                );
            }
            // The side hangers hang by a wall, or failing that on a vertex.
            for name in cast.row_side {
                let a = art(name);
                assert!(
                    a.kind == Kind::Hanging && a.size[0] <= VERTEX_HANG_MOST,
                    "{name}"
                );
            }
        }
        // As placed: corner cards 0.35 or under, flats across a corner
        // 0.6, pieces at a wall's foot 0.8, what hangs by a wall 0.14 and
        // on a vertex 0.4; a round piece at a wall's foot or in a corner
        // turns fully (`a_round_piece_is_seated_off_its_walls_and_turns_fully`).
        for case in cases() {
            for p in &case.props.pieces {
                let w = p.size.x;
                let name = format!("{}: {p:?}", case.name);
                match (p.spot, p.order.form) {
                    (Spot::Corner | Spot::Foot, form) if p.seated_round() => {
                        assert!(w <= CORNER_FLAT_MOST.max(FOOT_MOST), "{name}");
                        // (Fully, but against an end wall:
                        // `a_wide_round_piece_stands_against_an_end_wall`.)
                        let against = p.spot == Spot::Foot && p.swing() < PI;
                        assert!(
                            form == Form::Card { swing: PI }
                                || (against && form == Form::Card { swing: p.swing() }),
                            "{name}"
                        );
                    }
                    (Spot::Vertex, form) => {
                        assert!(
                            w <= VERTEX_MOST && form == Form::Card { swing: PI },
                            "{name}"
                        );
                        assert!(!p.hangs() || w <= VERTEX_HANG_MOST, "{name}");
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
                    // (A wide one lies square along its wall where the
                    // stage seats its pieces.)
                    (Spot::Foot, form) => assert!(
                        (w < WIDE || prop_view::INTO_STONE.contains(&p.order.place))
                            && form == Form::Flat,
                        "{name}"
                    ),
                    (Spot::Hang, _) => assert!(w <= SIDE_HANG_MOST && p.hangs(), "{name}"),
                    (Spot::Face | Spot::Web | Spot::Floor | Spot::Drape | Spot::Niche, form) => {
                        assert_eq!(form, Form::Decal, "{name}")
                    }
                }
                assert!(
                    prop_view::art(p.order.place, p.order.name).is_some(),
                    "{name}"
                );
                assert_eq!(p.order.scale, 1.0, "{name}");
                // A cobweb is baked as the corner of the wall it hangs in
                // is (and it is lit as the walls are); where a stage seats
                // its pieces, what stands at a wall's foot or in a corner
                // as the wall behind it is at its foot and its top, and a
                // slab at a wall's foot stands in a strip of its shade.
                // Nothing else is baked.
                let seats = prop_view::INTO_STONE.contains(&p.order.place);
                let standing = matches!(p.spot, Spot::Foot | Spot::Corner) && !p.hangs();
                if p.spot == Spot::Web {
                    assert_eq!(p.order.class, Class::Lit, "{name}");
                    assert_eq!(p.order.shade, web_shade(p.size.y), "{name}");
                } else if seats && standing {
                    let (foot, top) = (depth::wall_up(0.0), depth::wall_up(p.size.y));
                    assert_eq!(p.order.shade, [foot, foot, top, top], "{name}");
                } else {
                    assert_eq!(p.order.shade, [1.0; 4], "{name}");
                }
                assert_eq!(
                    p.order.strip,
                    seats && p.spot == Spot::Foot && w >= WIDE,
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn a_cobweb_takes_the_shade_of_its_wall() {
        // Baked as the wall behind it is at its foot and at its top: its
        // top, under the ceiling, darker than its foot, and both sides
        // alike (the corner's own shade is in its paint).
        let h = 0.47;
        let [bl, br, tr, tl] = web_shade(h);
        assert_eq!(
            (bl, tl),
            (depth::wall_up(DECAL_HIGH - h), depth::wall_up(DECAL_HIGH))
        );
        assert_eq!((br, tr), (bl, tl));
        assert!(tl < bl, "{tl} {bl}");
    }

    #[test]
    fn the_crypt_is_furnished_quietly() {
        // Nothing hangs in the crypt (a chain by its first view read as a
        // dark sticker on lit stone), and of what read as laid over its
        // stone (unlit candles, a wreathed plaque, iron rings, a candlestick
        // half veiled by the mist, a skull with its flakes in the vignette)
        // nothing is left but bones and a skull on the floor as remains, by
        // its graves.
        let gone = [
            "chain_shackle",
            "candles",
            "plaque_wreath",
            "wall_ring",
            "fallen_candlestick",
        ];
        let (mut crypts, mut pieces, mut biers, mut vignettes) = (0, 0, 0, 0);
        for case in cases().iter().filter(|c| c.theme == Theme::Crypt) {
            crypts += 1;
            let (map, name) = (&case.floor.map, &case.name);
            assert!(case.props.rows.is_empty(), "{name}");
            for p in &case.props.pieces {
                pieces += 1;
                assert!(!p.hangs(), "{name}: {p:?}");
                assert!(!matches!(p.role, Role::Row | Role::Start), "{name}: {p:?}");
                assert!(!gone.contains(&p.order.name), "{name}: {p:?}");
                assert!(
                    p.order.name != "skull_scatter" || p.role == Role::Find,
                    "{name}: {p:?}"
                );
                biers += usize::from(p.hero);
                // The bier stands free on a vertex, a card that turns to
                // face you whichever way you come (never seen along it,
                // never thinned to see-through), or at a wall's foot only
                // where nothing sees it along its wall
                // (`no_wide_piece_is_a_sliver_from_your_way`).
                if p.hero {
                    assert!(
                        (p.spot == Spot::Vertex && p.swing() >= PI) || p.spot == Spot::Foot,
                        "{name}: {p:?}"
                    );
                }
                // Its urn at a wall's foot or in a corner, seated off the
                // stone and turning fully toward you.
                if p.role == Role::Vignette {
                    vignettes += 1;
                    assert!(p.seated_round(), "{name}: {p:?}");
                }
                // What stands at a wall's foot keeps its ends clear of
                // the skirting of a wall beside it.
                if p.spot == Spot::Foot {
                    let dir = p.wall.expect("a wall");
                    let along = (p.at() - mid(p.cell)).dot(dir2(dir.right()));
                    let half = p.size.x * 0.5;
                    for (side, reach) in [(dir.right(), along + half), (dir.left(), half - along)] {
                        assert!(
                            map.is_walkable(p.cell + side) || reach <= 0.5 - SKIRTING_CLEAR + 1e-4,
                            "{name}: {p:?} reaches the skirting"
                        );
                    }
                }
            }
        }
        println!("{crypts} crypt floors: {pieces} pieces, {biers} biers, {vignettes} vignettes");
        assert!(biers * 10 >= crypts * 8, "{biers} biers on {crypts} floors");
        assert!(
            vignettes * 2 >= crypts,
            "{vignettes} vignettes on {crypts} floors"
        );
        // A chief piece stays a hand below the foot of a sconce it stands
        // under, and the bier, a sarcophagus of a man's size, fits there.
        const { assert!(UNDER_HOST + 0.04 <= level::SCONCE_BOTTOM + 1e-6) };
        let bier = prop_view::art("crypt", "coffin").expect("the bier");
        assert!(
            bier.size[1] <= UNDER_HOST && bier.size[0] >= WIDE,
            "{:?}",
            bier.size
        );
    }

    #[test]
    fn no_view_is_crowded() {
        let mut worst = Fullest::default();
        let mut name = "";
        for case in cases() {
            let view = fullest(&case.floor.map, &case.props.pieces);
            assert_eq!(view, case.props.fullest, "{}", case.name);
            // Five standing and three hanging pieces of two arrangements,
            // within five cells in sight: no view holds more.
            assert!(!crowded(&view), "{}: {view:?}", case.name);
            assert!(
                view.standing <= VIEW_STANDING
                    && view.hanging <= VIEW_HANGING
                    && view.groups <= VIEW_GROUPS,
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
