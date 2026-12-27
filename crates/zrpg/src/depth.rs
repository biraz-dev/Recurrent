//! Depth architecture: what a stage floor is built of besides its walls, so
//! that a long view has a rhythm to recede by and a frame to look through.
//!
//! - **Ribs** cross the ceiling: every two cells down a corridor, at every
//!   corridor mouth (a door frame), and at intervals across a room, in each
//!   stage's own form: timber joists in the fallen keep, round stone ribs
//!   in the crypt, slender pointed ones in the haunted halls, heavy lintels
//!   in the tombs, rough rock in the catacombs, basalt coves in the ember
//!   deep. They are built members, a tenth to a quarter of a cell thick:
//!   their undersides are baked dark and the lower edge of each face
//!   light, the ceiling beside them is in their shade, so against the
//!   light beyond them they show as bands stepping away, and lit from
//!   your side as stone with an edge. Each is heavy where nothing walks
//!   and slight where something does: it springs low from its wall (a
//!   haunch, a chamfered corbel, a braced end, long fangs), has risen
//!   close under the ceiling by the lane's edge, and crosses the lane as
//!   a shallow band. A room's beam comes down again between one lane and
//!   the next, to a pendant.
//! - **Pilasters** stand under the ends of a corridor's ribs, **posts** in
//!   the corners of rooms.
//! - **Recesses** are set into a few whole stretches of wall: niches (some
//!   lit warm from within, as by a lamp left burning), burial shelves,
//!   barred grates (some with a faint cold light behind the bars, as if
//!   there were space beyond; in the haunted halls some warm, a lamp still
//!   burning in a room beyond), fissures with embers just inside the rock.
//!   What glows also tints the stone round it and the floor at its foot;
//!   so does a haunted hall's lancet the stone round it.
//! - **Baked shade** ([`Shade`]): the floor, ceiling and walls of a stage
//!   are cut finer than a quad a cell, and every vertex is darkened where
//!   surfaces meet (wall feet, room corners, the ceiling's edge, behind
//!   pilasters, under ribs), sooted above each flame, grimed low on some
//!   walls, and varied a little in value and hue from one face and cell to
//!   the next. A few floor cells of the damp stages hold a wet patch that
//!   catches the lights.
//! - **Coffers**: where the rig hangs a lantern or a ring of candles, the
//!   ceiling is cut away about the cell's middle and goes up to a small
//!   roof of its own; the light hangs in it, warm on the stone round it,
//!   with only its foot (a lantern's plate, a ring's iron) below the
//!   ceiling. So it is over the lane and out of it.
//!
//! [`plan`] is pure, like the light rig's: the same floor, seed and stage
//! always give the same bays. Its rolls use salts from 100 up, clear of the
//! dressing's (below 60) and the rig's (60 to 89): the bays 100 to 199, the
//! props 200 to 259 (`props.rs`), the arches 300 to 319 (`ways.rs`).
//!
//! The way on and the niche you arrive in are left alone: no rib, pilaster,
//! post, recess, panel or damp patch in them. Their arches are
//! [`Bays::ways`], cut into their walls ([`Bays::hole`]) and built by
//! `ways.rs`, in the stage's own form and member surface ([`way_style`]).
//!
//! Everything stays out of the lane you walk down. Ribs hang no lower than
//! [`CLEAR_LANE`] over the lane and [`CLEAR_MIDDLE`] over its middle, close
//! under the ceiling: whatever walks the lanes can stand nearly as tall as
//! the place is (`enemies.rs` fits the creatures under them), and no rib
//! hides anything of a creature one or two cells ahead that the ceiling
//! does not. Between a room's lanes a beam's pendants hang no lower than
//! [`HEAD_ROOM`]; everything else keeps to the corners of its cell, within
//! 0.2 of a wall. Ribs lie on cell edges and fixtures hang at cell centres,
//! so a lantern always hangs between two ribs, never through one.
//!
//! ## For props
//!
//! [`Bays`] is a resource while a stage floor is shown (empty elsewhere).
//! A props module can ask it where the architecture is before it places
//! anything: [`Bays::corner_taken`] (a post stands in that corner),
//! [`Bays::wall_clear`] (a stretch of wall has no pilaster or recess on
//! it), [`Bays::beam_over`] (a rib crosses a cell's edge: something to hang
//! a chain from), and [`Bays::niches`] (the shelves of the recesses, for
//! something to stand in). For a contact shadow under a prop, see
//! `contact.rs`.

use bevy::math::Affine2;
use bevy::prelude::*;
use zrpg_core::{Facing, Floor, GridPos, Map, Theme};

use crate::level::{
    self, Dressing, QuadBuilder, WALL_HEIGHT, cell_center, grid_dir, roll, smoothstep,
};
use crate::rig::{self, Fixture, Kind, Mount};

/// The lane you walk down is this wide either side of a cell's middle.
pub const LANE_HALF: f32 = 0.3;
/// No rib hangs lower than this over the lane...
pub const CLEAR_LANE: f32 = 0.965;
/// ...nor lower than this over its middle (`MIDDLE_HALF` either side),
/// where a creature's head and its raised blade are. A rib crosses the lane
/// as a band three hundredths of the ceiling's height deep, and what walks
/// under it is fitted to that (`enemies::Headroom`). From the eye (0.5 up,
/// a quarter cell behind a cell's centre) a rib this high hides nothing
/// below the ceiling of a creature within two cells, however thick it is
/// (`Rib::clear_middle` is the check).
pub const CLEAR_MIDDLE: f32 = 0.97;
pub const MIDDLE_HALF: f32 = 0.2;
/// Further than `WALL_REACH` from a wall nothing at all hangs lower than
/// this: between the lanes of a room, where nothing walks, a beam's
/// pendants come down this far at most.
pub const HEAD_ROOM: f32 = 0.84;
/// The Ember deep's coves over the lane: their soffit, from the lane's
/// edge to its middle, just over the clearance (its creatures' headroom is
/// taken from it, `enemies::Headroom::stage`).
const COLUMNAR_SOFFIT: f32 = CLEAR_MIDDLE + 0.004;
/// An Ember deep passage's cove: where its outline breaks, out from the
/// wall to the lane's middle, and how far up or down each break may lie
/// from a smooth curve.
const COLUMNAR_COVE: [f32; 7] = [0.0, 0.035, 0.075, 0.12, WALL_REACH, LANE_HALF, 0.5];
const COLUMNAR_BREAK: f32 = 0.05;
/// The most of a creature's height a rib may hide below the ceiling: a
/// pixel of the 240 the view is tall, two cells off.
pub const HIDDEN_MOST: f32 = 0.012;
/// The farthest a creature is looked at for that: two cells on from the
/// eye, which is a quarter of a cell behind its own cell's centre.
const SEEN_FROM: f32 = 2.25;
/// Whatever stands on the floor or the walls keeps this close to a wall.
pub const WALL_REACH: f32 = 0.2;
/// A floor holds at most this many recesses (each stage its own number,
/// `Style::recesses`), this far apart (in cells).
pub const MAX_RECESSES: usize = 8;
const RECESS_SPACING: i32 = 3;
/// A recess in a wall that ends a straight view of at least this many
/// cells is placed before the others, and glows if its stage's recesses
/// ever do: something lit to walk toward.
const RECESS_VIEW: i32 = 4;
/// How far back a shrine's view is counted, to rank the walls that might
/// hold one (`Style::shrine`).
const SHRINE_VIEW: i32 = 10;
/// A doorway's frame, pilasters and all, stands this far inside its
/// corridor's end, clear of the room's wall (the fallen keep's timber, whose
/// posts meet the arris as they are).
const FRAME_INSET: f32 = 0.004;
/// Elsewhere a doorway is built in the room's wall: its pilasters' shafts
/// and the ring of its head stand this far into the room past the wall's
/// face, over the arris (`Mouth`), and the room's wall runs on over the
/// head down to the ring.
pub(crate) const LAP: f32 = 0.01;
/// The posts that frame the fallen keep's oak-boarded wall faces as bays:
/// as high as its corridors' posts stand (where their joists spring), and
/// none nearer than this to another post on the same wall.
const BAY_POST: f32 = 0.89;
const BAY_APART: f32 = 0.25;

/// How deep the ring of a doorway's head is, up from its underside: below
/// it the frame's own stone, above it the room's wall.
pub(crate) const RING: f32 = 0.07;

/// Where the top of a doorway's ring is (`Mouth`), over a point of its
/// underside `y` high: `RING` above it; but in the tombs, whose frames rise
/// to the courses, up to the bed above that wherever it falls below the
/// cornice, so the carved course beside a jamb butts the frame's stone
/// whole. (Over a ring `RING` deep, a sliver of that course showed on the
/// head in the frame's shade, cut by the ring: a dark notch at the end of
/// the frieze.)
pub(crate) fn ring_top(theme: Option<Theme>, y: f32) -> f32 {
    let top = (y + RING).min(WALL_HEIGHT);
    if theme == Some(Theme::Tombs)
        && let Some(bed) = coursing(theme).bed_above(top)
    {
        return bed;
    }
    top
}
/// A plain beam down a tombs corridor (`Form::Lintel`, every other rib):
/// where its posts carry it, and how far out from the wall its short
/// haunch rises to the lane's clearance.
const PLAIN_SPRING: f32 = 0.925;
const PLAIN_HAUNCH: f32 = 0.06;
/// Rough rock's pilasters are lumps, up to this much larger or smaller
/// than the stage's measure; a capital stands this much proud of its shaft
/// all round.
const LUMP: f32 = 0.1;
const CAPITAL: f32 = 0.014;

/// Salts for the bays' rolls (the dressing's stop below 60, the rig's
/// below 90).
const SALT_ROOM_AXIS: u64 = 100;
const SALT_FORM: u64 = 104;
const SALT_RECESS: u64 = 120;
const SALT_RECESS_LIT: u64 = 126;
const SALT_VALUE: u64 = 130;
const SALT_HUE: u64 = 131;
const SALT_GRIME: u64 = 132;
const SALT_GRIME_EDGE: u64 = 138;
const SALT_DAMP: u64 = 150;
const SALT_RECESS_WARM: u64 = 170;
const SALT_VOTIVE: u64 = 180;
const SALT_WEB: u64 = 10_190;
/// The wicks of the candle stubs in a blind arcade's niches, as (how far
/// along the wall from its left end, how high): where the structure's
/// picture paints them (tools/make_haunted_stage.py, `NICHE_CANDLES`). Their
/// flames stand this far out from the stone, and are baked into it this
/// strongly against a candelabrum's.
const NICHE_WICKS: [[f32; 2]; 2] = [
    [32.5 / 128.0, 1.0 - 89.0 / 128.0],
    [96.5 / 128.0, 1.0 - 92.0 / 128.0],
];
const NICHE_OUT: f32 = 0.035;
const NICHE_HEAT: f32 = 0.45;
/// Votives ([`Bays::votives`]) stand at least this far apart (in cells,
/// manhattan), and this far from any of the rig's fixtures.
const VOTIVE_SPACING: i32 = 2;
const VOTIVE_CLEAR: i32 = 2;
/// A torch left burning (`Style::votive_torches`) stands at least this far
/// from another and from the rig's flames, so its pool has dark round it
/// (near enough to the rig's that a room's far wall gets one beside its
/// lantern)...
const TORCH_VOTIVE_SPACING: i32 = 4;
const TORCH_VOTIVE_CLEAR: i32 = 2;
/// ...bakes this much of a candelabrum's heat into the stone round it...
const TORCH_VOTIVE_HEAT: f32 = 1.9;
/// ...and lays this share of a brazier's pool (`Style::pool`) on the flags
/// before it.
const TORCH_VOTIVE_POOL: f32 = 0.55;
/// The heart of that pool: this far from its cell's middle toward the wall.
const VOTIVE_POOL_AT: f32 = 0.3;

/// Which of a stage's surfaces its ribs, pilasters and posts are cut from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    /// The wall's own stone or rock.
    Wall,
    /// The structure surface, where it is timber: grain along the member.
    Timber,
    /// Dressed stone drawn for the members (the crypt's), at its own
    /// size: a course of blocks runs along the member, their end joints
    /// crossing it (a pilaster is drums, a rib voussoirs), and a face
    /// wider than that course shows the next one too.
    Dressed,
    /// The wall's own stone, from the course its top row starts (behind
    /// the crown, the haunted halls' `MEMBER_ROWS`): its upright joints
    /// cross the member as the beds of its drums and voussoirs, its lit
    /// arris runs down one edge and its bed joint the other.
    Coursed,
}

impl Surface {
    /// Texture coordinates `along` a member and `across` it (world units).
    pub(crate) fn uv(self, along: f32, across: f32) -> [f32; 2] {
        match self {
            Surface::Wall => [along, 0.37 + across],
            Surface::Coursed => [along, across],
            // Texel for texel, up from the trims' band, which lies just
            // under V 0.5 (see `level::add_trim`).
            Surface::Dressed => [along, 0.5 - across],
            // One plank of the oak, its iron straps crossing the member.
            Surface::Timber => [0.03 + (across * 0.8).min(0.15), along],
        }
    }
}

/// The form a place's arches take: its ribs' (see [`way_style`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WayForm {
    Round,
    Pointed,
    Lintel,
    Rough,
    /// A head of basalt teeth (`ways::opening` still draws one), which no
    /// place's ribs take now: the Ember deep's arches are rough, built of
    /// its squared basalt, since its teeth read as broken modules.
    #[cfg_attr(not(test), allow(dead_code))]
    Jagged,
    Timber,
}

/// How a place builds its arches: in its ribs' form, its members' surface,
/// standing as proud of the wall as its pilasters, with capitals if theirs
/// have them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WayStyle {
    pub form: WayForm,
    pub surface: Surface,
    pub proud: f32,
    pub capital: bool,
}

/// How the arches of a stage (or, with none, the original dungeon) are
/// built: read from its style, so a place that changes its ribs changes its
/// arches with them.
pub(crate) fn way_style(theme: Option<Theme>) -> WayStyle {
    let Some(theme) = theme else {
        return WayStyle {
            form: WayForm::Round,
            surface: Surface::Wall,
            proud: 0.08,
            capital: true,
        };
    };
    let s = style(theme);
    WayStyle {
        form: match s.form {
            Form::Round => WayForm::Round,
            Form::Pointed => WayForm::Pointed,
            Form::Lintel => WayForm::Lintel,
            // Its way on is cut through the rock and ringed with its
            // squared basalt, as the rough rock's is.
            Form::Rough | Form::Columnar => WayForm::Rough,
            Form::Timber => WayForm::Timber,
        },
        surface: s.surface,
        proud: s.proud[0].max(s.proud[1]).clamp(0.06, 0.1),
        capital: s.capital,
    }
}

/// An arch: the way on's, or the sealed one you arrive through, on the
/// wall of `cell` toward `dir`. A way on that `standing` stands free (no
/// rock to cut into); a stage's into a dream is `grand` (set by the level,
/// which knows where it leads).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    pub cell: GridPos,
    pub dir: Facing,
    pub exit: bool,
    pub standing: bool,
    pub grand: bool,
}

/// The arches of a floor: its way on, and the sealed arch behind its start.
pub fn ways_of(floor: &Floor) -> Vec<Way> {
    let mut ways = vec![Way {
        cell: floor.stairs,
        dir: floor.stairs_dir,
        exit: true,
        standing: floor.way_on_stands_free(),
        grand: false,
    }];
    if let Some(dir) = floor.arrival_arch() {
        ways.push(Way {
            cell: floor.start,
            dir,
            exit: false,
            standing: false,
            grand: false,
        });
    }
    ways
}

/// The niche you arrive in, when you do (a cell with one way out).
fn niche(floor: &Floor) -> Option<GridPos> {
    let open = Facing::ALL
        .into_iter()
        .filter(|&d| floor.map.is_walkable(floor.start + d))
        .count();
    (open == 1 && floor.arrival_arch().is_some()).then_some(floor.start)
}

/// The form a stage's ribs take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// Timber joists on posts: deep where they sit on them, with knee
    /// braces, and a shallow tie over the lane.
    Timber,
    /// Round stone ribs on pilasters with capitals: a quarter round at
    /// each wall and a flat crown.
    Round,
    /// Slender ribs on thin pilasters, that spring from lower down and meet
    /// in a point under the ceiling.
    Pointed,
    /// Stone slabs on battered piers, carried out over the lane on one
    /// deep corbel at each wall, its face cut back in a long chamfer.
    Lintel,
    /// Rough rock, uneven, sagging to the walls.
    Rough,
    /// Basalt columns of many breadths, the rock closing over the lane
    /// from them in a rough, broken cove.
    Columnar,
}

/// What is set into a wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecessKind {
    /// A tall niche for an offering.
    Niche,
    /// A low, wide burial shelf.
    Shelf,
    /// A barred opening.
    Grate,
    /// A crack in the rock.
    Fissure,
    /// A carved panel, set a little way into its wall.
    Panel,
}

/// A carved panel set into its wall (`PanelForm::Recessed`): half its
/// width, its sill and head, and how far its back lies behind the wall's
/// face. It keeps clear of the baseboard (whose top is at 0.085), the
/// cornice (from 0.86) and every pilaster (none reaches 0.14 from a cell's
/// edge): the wall's own stone frames it on every side.
pub const PANEL_HALF: f32 = 0.34;
pub const PANEL_SILL: f32 = 0.16;
pub const PANEL_HEAD: f32 = 0.8;
pub const PANEL_DEPTH: f32 = 0.03;
/// The dark hem round a recessed panel's back (or a floor's inset), inside
/// its outline.
pub const PANEL_HEM: f32 = 0.035;
/// How the baked light falls on a recessed panel, as a share of its wall's
/// at the same place: its jambs from the wall's face to the back, its sill
/// and head likewise, its back's hem and its field. The joint is shaded:
/// the hem is half as light as the wall it meets.
const PANEL_JAMB: [f32; 2] = [0.7, 0.45];
const PANEL_SILL_LIGHT: [f32; 2] = [0.9, 0.7];
const PANEL_HEAD_LIGHT: [f32; 2] = [0.5, 0.35];
const PANEL_OUTLINE: f32 = 0.55;
const PANEL_FIELD: f32 = 0.85;
/// A flush panel's ends, and its foot and head this far up and down, are
/// shaded as where it meets the next stone.
const FLUSH_BAND: f32 = 0.06;
const FLUSH_BAND_LIGHT: f32 = 0.6;
/// How the baked light falls on a panel set into a floor, as a share of
/// the floor's under it: its hem, and its field.
const INSET_OUTLINE: f32 = 0.6;
const INSET_FIELD: f32 = 0.9;

/// How a stage's carved panels sit in their walls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelForm {
    /// Set in: the middle of its face, a shallow recess in a frame of the
    /// wall's own stone, its joint shaded.
    Recessed,
    /// The whole face, its ends, foot and head shaded where it meets the
    /// stone beside it: the fallen keep's iron panels, whose riveted frame
    /// is their own joint (set in, the recess would crop it away).
    Flush,
    /// The whole face, laid in as it always was: the stages that do not
    /// [`integrate`](integrates).
    Off,
}

/// The stages whose own loops are still reworking them: they keep what
/// they had of what follows from the integration rule (each piece takes
/// the light, hue and value of what it sits on) until their loops merge
/// and take it on themselves.
pub const LOOPS_OPEN: [Theme; 2] = [Theme::Crypt, Theme::Haunted];

/// The stages a blind judge preferred as they were, view for view, over
/// their build to the integration rule: the tombs (their archivolt cut in
/// its members' value read as a dull ring pinstriped in black, and a lit
/// niche's stepped spill as a lighter panel set into its wall). They keep
/// what they had until a loop of their own takes the rule on and wins.
pub const HELD_BACK: [Theme; 1] = [Theme::Tombs];

/// Whether a stage's pieces are built to the integration rule: trims,
/// insets, the arch, vines and ferns take their host's baked light, glows
/// are graded with the stone round them, a warm or an ember glow lights
/// its stone in steps, and so on. Every other stage draws as it did.
pub fn integrates(theme: Theme) -> bool {
    !LOOPS_OPEN.contains(&theme) && !HELD_BACK.contains(&theme)
}

/// Whether a stage that [`integrates`] bakes its trims (the skirting and
/// the cornice) and its ferns in the light of what they sit on too. The
/// fallen keep's trims and bracken stay in the flat shades they always
/// had: baked, its oak trims read as dark stripes along its seams beside
/// posts they no longer matched, and its bracken as a dead plant, in the
/// corridor the owner holds up as the bar (a blind judge preferred them as
/// they were).
pub fn bakes_trims(theme: Theme) -> bool {
    integrates(theme) && theme != Theme::FallenKeep
}

/// How many cells of the wall's painting a stage's panel picture
/// (`detail.png`) covers: the crypt's ledger is drawn into both cells of
/// its wall, so a ledger face steps through them as the wall's own faces do
/// and its stones run on from theirs whichever cell it shows; elsewhere a
/// panel is one cell, the same on every face.
pub(crate) fn detail_cells(theme: Theme) -> u32 {
    if theme == Theme::Crypt { 2 } else { 1 }
}

/// Whether a stage's cornice runs on over the haunches of a doorway built
/// in its room's wall (`Mouth`), its end cut along the ring of the head so
/// that it dies into the voussoirs, rather than stopping square at the
/// arris with the wall run on over the head above the ring. So in the
/// haunted halls, whose wall is painted with its member course in the band
/// the cornice covers (lighter, made to sit under it): over a head that
/// band stood as a lighter panel beside the cornice's square end (a blind
/// judge's clear loss). Elsewhere the wall's own courses run on there.
pub(crate) fn cornice_over_doorways(theme: Theme) -> bool {
    theme == Theme::Haunted
}

/// Whether a stage runs a skirting and a cornice along its walls. The
/// catacombs do not: their walls are the rock itself, cut back by hand, and
/// it meets the floor and the rock overhead as it was cut, with only
/// the shade of the joint (`FLOOR_CONTACT`, the walls' baked tops), never a
/// moulded band of another stone between them. Nor does the Ember deep:
/// its basalt columns stand on the crust with ash drifted at their feet,
/// and run up into the flow's roof overhead.
pub fn has_trims(theme: Theme) -> bool {
    !matches!(theme, Theme::Catacombs | Theme::EmberDeep)
}

pub fn panel_form(theme: Theme) -> PanelForm {
    match theme {
        _ if !integrates(theme) => PanelForm::Off,
        // The Ember deep's seam is a metre of its wall with lava rising
        // through it, its drums running on into the walls beside it.
        Theme::FallenKeep | Theme::EmberDeep => PanelForm::Flush,
        _ => PanelForm::Recessed,
    }
}

/// Whether a stage's panel pictures carry a frame of their own (so the
/// whole picture is shown on a recessed back, or an inset), rather than an
/// allover pattern the face shows its own part of at the wall's texel size.
pub fn panel_framed(theme: Theme) -> bool {
    matches!(theme, Theme::Crypt | Theme::FallenKeep)
}

/// A hole cut in a wall face for what is set into it: half its width, the
/// heights of its sill and head, and whether the wall round it darkens
/// toward it, as round a member standing proud of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hole {
    pub half: f32,
    pub sill: f32,
    pub head: f32,
    pub contact: bool,
    /// An arch's: the wall darkens toward its round head (springing this
    /// high, as wide as the hole) rather than toward the hole's corners.
    pub arch: Option<f32>,
}

/// What shows at the back of a recess.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glow {
    /// Nothing: dark stone.
    None,
    /// A faint cold light, as from a space beyond.
    Cold,
    /// Embers in the rock.
    Ember,
    /// A warm light low in it, as from a lamp left burning.
    Warm,
    /// A stub of candle burning on its sill (`level.rs` stands the candle
    /// there and `lighting.rs` lights its flame): its light is on the
    /// stone inside and round the recess, and nothing is painted on its
    /// back.
    Candle,
}

impl Glow {
    /// What it adds to the stone round it and the floor at its foot (a
    /// tint over the baked light, at its strongest).
    fn spill(self) -> Vec3 {
        match self {
            Glow::None => Vec3::ZERO,
            Glow::Cold => Vec3::new(0.2, 0.42, 0.9),
            Glow::Ember => Vec3::new(1.3, 0.34, 0.06),
            Glow::Warm => Vec3::new(1.0, 0.5, 0.16),
            // Paler than a lamp, as the crypt's wax burns.
            Glow::Candle => Vec3::new(1.25, 0.8, 0.36),
        }
    }
}

/// How a stage builds its bays.
struct Style {
    form: Form,
    surface: Surface,
    /// How thick a rib is the way you walk under it: in a corridor (and a
    /// doorway), and across a room.
    thick: [f32; 2],
    /// A pilaster: how far it stands out at its foot and its top, and half
    /// its width at each.
    proud: [f32; 2],
    half: [f32; 2],
    /// Whether a capital block crowns it.
    capital: bool,
    /// A room's corner post: its size at the foot, and how much of that it
    /// keeps at the ceiling.
    post: f32,
    post_taper: f32,
    recess: RecessKind,
    /// How many recesses a floor holds at most.
    recesses: usize,
    /// Half the recess's width, its sill and head heights, and its depth.
    recess_size: [f32; 4],
    /// A recess that ends a long straight view is a shrine of this size
    /// instead (half its width, sill, head, depth), where the stage has
    /// shrines: wider and taller than its niches, more stubs burning in
    /// it, its light baked further round its mouth and onto the flags
    /// before it, a lit place to walk toward at the end of a dark hall.
    shrine: Option<[f32; 4]>,
    /// The share of recesses that glow, and how.
    glow: (f32, Glow),
    /// Of the recesses that glow, the share that glow warm instead, as from
    /// a lamp left burning beyond them (the haunted halls' grates: some give
    /// on the night, some on a lit room).
    warm: f32,
    /// How strongly the stone round a lancet (the haunted halls' windows,
    /// `rig::at::LANCET_WIDTH` and the rest) is baked with its cold light,
    /// as the dust in the air before the glass glows (0: not at all; the
    /// stage's windows are then not lancets).
    lancet_spill: f32,
    /// How much of some walls' feet is grimed (the share of faces), and its
    /// tint.
    grime: (f32, [f32; 3]),
    /// The share of floor cells with a damp patch (the wet stages only).
    damp: f32,
    /// How light its ceilings are baked, out in the open (a wall's top is
    /// 0.46, a floor 1).
    ceiling: f32,
    /// How far its vault rises over the middle of each cell (0: a flat
    /// ceiling): four curved webs up from the cell's edges to a boss, with
    /// built ribs under their groins ([`Shade::vault`]).
    vault: f32,
    /// Whether a room's beams stand on pilasters, as a corridor's ribs do:
    /// every beam is carried down its walls to the floor, and a long wall
    /// is bays between them.
    piers: bool,
    /// How its wall, ground and ceiling paintings are laid ([`Paintings`]).
    paintings: Paintings,
    /// How many candelabra a floor holds that burn with no light of their
    /// own ([`Bays::votives`]), at most; and how strongly every flame on
    /// its walls (those and the rig's) is baked into the stone and the
    /// flags round it ([`Shade`]; 0: not at all).
    votives: usize,
    flame_bake: f32,
    /// How light a rib's underside is baked (`RIB_UNDER` but where the
    /// vault's ribs must catch the light against darker webs).
    rib_soffit: f32,
    /// Its structure walls are a blind arcade with candle stubs on the
    /// sills of its niches (`NICHE_WICKS`), each burning.
    niche_candles: bool,
    /// How strongly the vault round a moon grate is baked with the night's
    /// light (`Glow::Cold`'s tint; 0: not at all).
    grate_spill: f32,
    /// How much of `FLAME_HEAT` the rig's open fires on its walls (its
    /// braziers, and its wall torches at `FIRE_TORCH` of that) bake into
    /// the stone and the flags round them, beside its candles (0: they
    /// bake nothing; `flame_bake` must be on).
    fires: f32,
    /// How much of `FLAME_HEAT` a seam of lava rising through a wall (the
    /// stage's panel, where its dressing lays it flush: the Ember deep's)
    /// bakes into the plates at its foot and the rock beside it, and the
    /// share of a brazier's pool it lays on the floor before it (0: a
    /// panel lights nothing round it).
    seam_heat: (f32, f32),
    /// How much light its braziers bake into the flags round them, far
    /// past their flames' own reach (`POOL_REACH`): the brazier's cell
    /// brightest, the next ring of cells less and the one after less
    /// again, the place's light laid in steps, so the way through reads as
    /// lit stepping stones with dark between (0: none).
    pool: f32,
    /// A share of `pool` its ceiling lanterns lay on the flags under them
    /// too, tighter than a brazier's (0: none).
    lantern_pool: f32,
    /// Down a corridor a rib stands at every this many edges, counted
    /// from an open end: every second for most places; every third for the
    /// tombs, whose deep frames stacked two cells apart read as one module
    /// stamped down the passage, with the coursed wall between them lost.
    rib_every: i32,
    /// Whether a passage one or two cells long, open at both ends (a
    /// doorway through the thickness of a wall between two rooms), is
    /// framed once across its middle instead of at each end. The tombs' are: two deep
    /// frames a cell apart, then a room's beam, then two more, read as one
    /// module stamped down the view; one frame through the wall's depth
    /// is a doorway built in it, with the coursed wall either side.
    through_frame: bool,
    /// Whether its rooms are spanned by beams (every stage's but the Ember
    /// deep's: its rooms are caverns, the rock overhead unbroken, and a
    /// beam along a room's edge seen at a slant read as a pipe laid across
    /// the view).
    room_beams: bool,
    /// Its votives are torches left burning in sconces (the fallen keep's:
    /// [`Bays::votives`]), not candelabra: each the lit thing a room's or a
    /// passage's view ends on, its wall and the flags under it baked with
    /// its fire (`TORCH_VOTIVE_HEAT`, `TORCH_VOTIVE_POOL`), set further
    /// apart (`TORCH_VOTIVE_SPACING`) so the pools have dark between them.
    votive_torches: bool,
    /// How far the light its flames bake reaches, against `FLAME_REACH`
    /// (and its heart, `FLAME_CORE`, and its cuts, `FLAME_CUTS`, with it):
    /// 1 for most; wider in the fallen keep, whose torches are the lit
    /// things its rooms' views end on, a pool of wall and flags a cell or
    /// two across.
    flame_reach: f32,
}

/// How a stage lays its wall, ground and ceiling paintings: how many cells
/// each covers before it repeats (a kit's cover one), along a wall and each
/// way on the floor and the ceiling. `level.rs` shows a cell's worth of each
/// per unit of its texture coordinates, and the baked faces ([`Shade`]) run
/// those on from cell to cell, so a painting of more than a cell runs on
/// across the cells' edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Paintings {
    pub(crate) wall: i32,
    pub(crate) ground: i32,
    pub(crate) ceiling: i32,
    /// A ground of more than a cell is laid by its place on the floor (its
    /// coordinates the floor's own: the haunted halls' slabs), or stepped
    /// on through from cell to cell, as walls and ceilings are (the crypt's
    /// flags).
    pub(crate) by_place: bool,
    /// How many cells of the ground's painting a step shows across, where
    /// the steps are the floor's (`level.rs`): a cell's worth, as a cell of
    /// floor does (the haunted halls'), or all of a painting of two (the
    /// crypt's, its flags smaller on the steps).
    pub(crate) steps: i32,
}

impl Paintings {
    /// A kit's: each painting a cell's.
    const CELL: Paintings = Paintings {
        wall: 1,
        ground: 1,
        ceiling: 1,
        by_place: false,
        steps: 1,
    };
}

/// How a stage's wall is laid: rubble, with no bed joints, or in courses
/// whose bed joints are these rows of its wall picture (128 rows a metre,
/// counted from its top), the picture lifted `lift` rows up the wall so its
/// top bed meets the cornice's soffit ([`level::CORNICE_SOFFIT`]). One
/// coursing a place: its walls, their variants and every picture drawn on
/// its courses (the crypt's ledger) share it, and whatever is cut into the
/// wall or stands against it can read its beds here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coursing {
    Rubble,
    Courses { rows: &'static [u8], lift: i8 },
}

/// A wall picture's rows to a metre of wall.
const COURSE_ROWS: f32 = 128.0;

impl Coursing {
    /// How high on the wall the bed joint in `row` lies: the foot of the
    /// joint, where an opening's edge or a datum meets it.
    fn bed(row: u8, lift: i8) -> f32 {
        1.0 - (f32::from(row) + 1.0 - f32::from(lift)) / COURSE_ROWS
    }

    /// The beds that show between the skirting and the cornice (within a
    /// row of either), ascending.
    pub(crate) fn beds(self) -> Vec<f32> {
        let Coursing::Courses { rows, lift } = self else {
            return Vec::new();
        };
        let slack = 1.0 / COURSE_ROWS;
        let mut beds: Vec<f32> = rows
            .iter()
            .map(|&r| Self::bed(r, lift))
            .filter(|&y| (level::SKIRTING_TOP - slack..=level::CORNICE_SOFFIT + slack).contains(&y))
            .collect();
        beds.sort_by(f32::total_cmp);
        beds
    }

    /// The bed nearest `h`, or the datum (the skirting's top, the cornice's
    /// soffit) where that is nearer; `h` itself on rubble. (For openings
    /// cut on the courses: a recess's sill and head, an arch's springing.)
    #[allow(dead_code, reason = "the openings cut on the courses read it next")]
    pub(crate) fn snap(self, h: f32) -> f32 {
        if self == Coursing::Rubble {
            return h;
        }
        self.beds()
            .into_iter()
            .chain([level::SKIRTING_TOP, level::CORNICE_SOFFIT])
            .min_by(|a, b| (a - h).abs().total_cmp(&(b - h).abs()))
            .unwrap_or(h)
    }

    /// The lowest bed at or above `h` that shows (the cornice's soffit the
    /// highest): None above them all, and on rubble.
    pub(crate) fn bed_above(self, h: f32) -> Option<f32> {
        if self == Coursing::Rubble {
            return None;
        }
        self.beds()
            .into_iter()
            .chain([level::CORNICE_SOFFIT])
            .filter(|&b| b >= h - 1e-4)
            .min_by(f32::total_cmp)
    }

    /// How far up the wall its pictures are lifted, in texture coordinates
    /// (a metre of wall is one).
    pub(crate) fn v_lift(self) -> f32 {
        match self {
            Coursing::Rubble => 0.0,
            Coursing::Courses { lift, .. } => f32::from(lift) / COURSE_ROWS,
        }
    }

    /// The lift as the materials of what is laid on the courses apply it,
    /// after their own scale: only there, so every vertex keeps V = 1 - y.
    pub(crate) fn lift_uv(self) -> Affine2 {
        Affine2::from_translation(Vec2::new(0.0, self.v_lift()))
    }
}

/// How a stage's wall is laid ([`Coursing`]); the original dungeon's walls
/// (no stage) are not coursed to the datums.
pub(crate) fn coursing(theme: Option<Theme>) -> Coursing {
    match theme {
        // tools/make_crypt_stage.py's `COURSES` (26, 25, 26, 25, 26),
        // lifted eight rows: its top bed is the cornice's soffit (where a
        // sliver of a course showed under it), and the skirting stands on
        // most of its lowest course. The rows lifted past the top of the
        // wall wrap round behind the skirting. Its courses show at 0.266,
        // 0.461, 0.664 and 0.859; the ledger fills the three under the
        // cornice.
        Some(Theme::Crypt) => Coursing::Courses {
            rows: &[25, 50, 76, 101, 127],
            lift: 8,
        },
        // tools/make_haunted_stage.py's `COURSES`: painted to the datums.
        Some(Theme::Haunted) => Coursing::Courses {
            rows: &[17, 37, 57, 77, 97, 116],
            lift: 0,
        },
        // tools/make_tombs_stage.py's `COURSES`: painted to the datums.
        Some(Theme::Tombs) => Coursing::Courses {
            rows: &[17, 39, 59, 78, 98, 117, 127],
            lift: 0,
        },
        // The keep's slate, as it is: the bar, never brought to the datums
        // without the owner's eye on it.
        Some(Theme::FallenKeep) => Coursing::Courses {
            rows: &[3, 43, 63, 83, 106],
            lift: 0,
        },
        // The catacombs' walls are the rock itself, cut back by hand
        // (tools/make_catacombs_stage.py): no courses, no beds to cut on;
        // their shelves are cut where the graves' rows are painted. The
        // Ember deep's are columns of basalt.
        Some(Theme::Catacombs | Theme::EmberDeep) | None => Coursing::Rubble,
    }
}

impl Style {
    /// The most a pilaster stands out from its wall, and half the most it
    /// spans along it: its capital and its lumps included.
    fn pilaster_reach(&self) -> (f32, f32) {
        let lump = if matches!(self.form, Form::Rough | Form::Columnar) {
            1.0 + LUMP
        } else {
            1.0
        };
        let cap = if self.capital { CAPITAL } else { 0.0 };
        (
            self.proud[0].max(self.proud[1]) * lump + cap,
            self.half[0].max(self.half[1]) * lump + cap,
        )
    }

    /// How far a pilaster `height` tall stands out at `y` (nothing, above
    /// its top), at its largest.
    #[cfg(test)]
    fn proud_at(&self, y: f32, height: f32) -> f32 {
        if y > height {
            return 0.0;
        }
        let lump = if matches!(self.form, Form::Rough | Form::Columnar) {
            1.0 + LUMP
        } else {
            1.0
        };
        let cap = if self.capital && y >= height - 0.045 {
            CAPITAL
        } else {
            0.0
        };
        (self.proud[0] + (self.proud[1] - self.proud[0]) * y / height) * lump + cap
    }

    /// How far inside its corridor's end the middle of a doorway's frame
    /// stands: timber so that nothing of it passes the room's wall; stone
    /// so that its pilasters' shafts (at their widest) lap the room's wall
    /// by `LAP`, standing over the arris (a capital laps it further, an
    /// impost block).
    fn frame_inset(&self) -> f32 {
        if self.form == Form::Timber {
            (self.thick[0] * 0.5).max(self.pilaster_reach().1) + FRAME_INSET
        } else {
            (self.thick[0] * 0.5).max(self.half[0].max(self.half[1])) - LAP
        }
    }

    /// Whether its doorways are built in the room's wall (`Mouth`): every
    /// stone form's; the keep's timber frames stand as they are.
    fn builds_mouths(&self) -> bool {
        // Not the timber keep (the bar: its own step, judged alone).
        self.form != Form::Timber
    }
}

/// Whether a stage spans its rooms with beams (`Style::room_beams`).
#[cfg(test)]
pub(crate) fn spans_rooms(theme: Theme) -> bool {
    style(theme).room_beams
}

/// How a stage lays its paintings ([`Paintings`]).
pub(crate) fn paintings(theme: Theme) -> Paintings {
    style(theme).paintings
}

/// Which surface a stage's ribs, pilasters and posts are cut from.
#[cfg(test)]
pub(crate) fn surface_of(theme: Theme) -> Surface {
    style(theme).surface
}

fn style(theme: Theme) -> Style {
    match theme {
        // Dressed lavender limestone: round ribs on heavy pilasters with
        // capitals, burial shelves, a stub of candle burning in most of
        // them; the damp low on some walls is a colder dark (a green one
        // read as a stray stain on the pale stone). Its members are cut from the
        // dressed stone of its trims, fine-jointed and crisp: a rib or a
        // pilaster is often the nearest thing in view, drawn large, and
        // the ashlar's brushwork, enlarged, was a blur.
        Theme::Crypt => Style {
            form: Form::Round,
            surface: Surface::Dressed,
            thick: [0.16, 0.14],
            proud: [0.1, 0.1],
            half: [0.09, 0.09],
            capital: true,
            post: 0.11,
            post_taper: 1.0,
            recess: RecessKind::Shelf,
            recesses: MAX_RECESSES,
            recess_size: [0.34, 0.26, 0.52, 0.24],
            shrine: None,
            // A stub of candle left burning at the back of most shelves:
            // the dead are still visited.
            glow: (0.7, Glow::Candle),
            warm: 0.0,
            lancet_spill: 0.0,
            grime: (0.45, [0.74, 0.8, 0.94]),
            damp: 0.0,
            ceiling: 0.85,
            vault: 0.24,
            piers: true,
            // Its own wall, flags and vault, two cells each before they
            // repeat; its steps show all of the flags' painting.
            paintings: Paintings {
                wall: 2,
                ground: 2,
                ceiling: 2,
                by_place: false,
                steps: 2,
            },
            votives: 0,
            flame_bake: 1.0,
            rib_soffit: RIB_UNDER,
            niche_candles: false,
            grate_spill: 0.0,
            fires: 0.7,
            seam_heat: (0.0, 0.0),
            pool: 0.0,
            lantern_pool: 0.0,
            rib_every: 2,
            through_frame: false,
            room_beams: true,
            votive_torches: false,
            flame_reach: 1.0,
        },
        // Tunnels cut through the rock: rough ribs of it left standing,
        // burial shelves cut into the walls in rows (painted, and here and
        // there one cut deep, a stub of candle left in some: a small lit
        // place in the dark). No wet patches on its floor: their sheen was
        // a pale blue board laid on the dull rock. Its own walls (four
        // cells before they repeat), floor and rock overhead (two); its
        // torches bake their light into the rock round them, so a flame
        // lights its wall in rings.
        Theme::Catacombs => Style {
            form: Form::Rough,
            surface: Surface::Dressed,
            // A lip of the rock left round a tunnel's mouth, not a built
            // frame: shallow and slight, its faces plumb (a post that
            // tapers stair-steps down the frame's edge at the game's
            // size). A deep one, met a step from the eye, filled the
            // view's edges with flat slabs of rock.
            thick: [0.12, 0.1],
            proud: [0.05, 0.05],
            half: [0.07, 0.07],
            capital: false,
            post: 0.07,
            post_taper: 1.0,
            recess: RecessKind::Shelf,
            recesses: 5,
            // A grave of the wall's middle row (`TIERS` in
            // make_catacombs_stage.py), cut deep: wherever one is cut, it
            // is that row's grave opened, never half over a painted one.
            recess_size: [0.33, 0.3, 0.5, 0.24],
            shrine: None,
            glow: (0.65, Glow::Candle),
            warm: 0.0,
            lancet_spill: 0.0,
            grime: (0.5, [0.7, 0.78, 0.86]),
            damp: 0.0,
            ceiling: 0.9,
            vault: 0.24,
            piers: false,
            paintings: Paintings {
                wall: 4,
                ground: 2,
                ceiling: 2,
                by_place: false,
                steps: 2,
            },
            votives: 0,
            flame_bake: 1.0,
            rib_soffit: RIB_UNDER,
            niche_candles: false,
            grate_spill: 0.0,
            fires: 1.2,
            seam_heat: (0.0, 0.0),
            // Each lantern lays a pool on the flags under it, the cell it
            // hangs over brightest, in the steps of the place's light: the
            // one clear bright mass in a view of dark rock.
            pool: CATACOMBS_POOL,
            lantern_pool: 1.0,
            rib_every: CATACOMBS_NO_RIBS,
            through_frame: false,
            room_beams: false,
            votive_torches: false,
            flame_reach: 1.0,
        },
        // Sandstone: heavy lintels on battered piers, offering niches,
        // half of them lit from within; sand-dark low on the walls. Its
        // members are its dressed stone (`Surface::Dressed`), the walls'
        // own sandstone tooled into blocks: a pier is drums, a lintel
        // blocks whose end joints cross it.
        Theme::Tombs => Style {
            form: Form::Lintel,
            surface: Surface::Dressed,
            // Slabs: what they have lost in depth over the lane they have
            // in breadth.
            thick: [0.24, 0.17],
            proud: [0.1, 0.06],
            half: [0.12, 0.09],
            capital: true,
            post: 0.11,
            post_taper: 0.7,
            recess: RecessKind::Niche,
            recesses: MAX_RECESSES,
            // Its sill and head on the walls' bed joints (0.383 and
            // 0.6875, tools/make_tombs_stage.py's `COURSES`): cut from the
            // courses, never across a block.
            recess_size: [0.17, 0.383, 0.6875, 0.2],
            // Its shrines: sill and head on the walls' bed joints too, a
            // course lower and the same course up (0.227 and 0.6875).
            shrine: Some([0.2, 0.227, 0.6875, 0.24]),
            // Half the niches hold a few stubs of votive wax still
            // burning: a small lit place at the end of a dark hall, the
            // stone inside drawn by the flames' own light, never a lit
            // board at the back.
            glow: (0.65, Glow::Candle),
            warm: 0.0,
            lancet_spill: 0.0,
            grime: (0.35, [0.86, 0.76, 0.62]),
            damp: 0.0,
            // Its ceiling is built (great slabs of the walls' own
            // sandstone) and is baked nearly as light as its walls' tops:
            // the masonry runs on into the vault, never a dark band or a
            // panel of another stuff over the view.
            ceiling: 0.85,
            vault: 0.0,
            piers: false,
            // Its own walls, flags and ceiling slabs, two cells each
            // before they repeat; its steps show all of the flags'.
            paintings: Paintings {
                wall: 2,
                ground: 2,
                ceiling: 2,
                by_place: false,
                steps: 2,
            },
            votives: 0,
            // Its fires bake their light into the stone round them: the
            // wall over a torch or a brazier is hot round the flame and
            // falls away in rings, so a flame lights its wall, not only
            // the air.
            flame_bake: 1.0,
            rib_soffit: RIB_UNDER,
            niche_candles: false,
            grate_spill: 0.0,
            fires: 1.4,
            seam_heat: (0.0, 0.0),
            pool: TOMBS_POOL,
            lantern_pool: 0.0,
            rib_every: 3,
            through_frame: true,
            room_beams: true,
            votive_torches: false,
            flame_reach: 1.0,
        },
        // A lava flow cut through, black basalt cooled into columns:
        // across the passages and through their mouths the rock closes
        // over the lane in rough coves that spring low from columns of
        // many breadths (no beam on posts, no lintel on jambs: those read
        // as fortress masonry set before the rock), each of the walls'
        // rock laid along the member, broken by the same curved, leaning
        // fractures at the walls' grain, never squared blocks and never a
        // tooth stuck on them (`Surface::Dressed`, tools/make_ember_stage.py's
        // structure). Its rooms are caverns,
        // no beams across them. No fissures cut into its walls (a lit slot
        // read as a cutout): its lava wells up through the rock's own
        // joints (its carved panel, laid flush, on most of the walls that
        // end a long view: `level::Dressing`), lighting the drums round
        // it. Its own walls, plates and roof overhead run four metres
        // before they repeat. Its light rises from below: each vent bakes
        // its heat into the plates round it and the feet of the walls
        // beside it (`fires`), and lays a pool on the floor in the place's
        // steps (`pool`).
        Theme::EmberDeep => Style {
            form: Form::Columnar,
            surface: Surface::Dressed,
            thick: [0.2, 0.15],
            // Drums stood plumb, as wide as a wall's columns are: a post
            // that tapered stair-stepped down its edge at the game's size.
            // Standing as far out of the wall as a column of it does, no
            // further, however broad its lump: what hangs from the rock
            // beside the lane hangs clear of it (`props::HANG_CLEAR`).
            proud: [0.05, 0.05],
            half: [0.11, 0.11],
            capital: false,
            post: 0.11,
            post_taper: 1.0,
            recess: RecessKind::Fissure,
            recesses: 0,
            recess_size: [0.11, 0.06, 0.76, 0.05],
            shrine: None,
            glow: (1.0, Glow::Ember),
            warm: 0.0,
            lancet_spill: 0.0,
            grime: (0.5, [0.62, 0.56, 0.55]),
            damp: 0.0,
            // Its roof, the flow's cracked underside, is baked darker than
            // the walls' tops: a rough mass of rock overhead that shows
            // piece by piece near a fire and falls away into the dark
            // between, never a lit pattern of tiles over the view.
            ceiling: 0.56,
            vault: 0.0,
            piers: false,
            paintings: Paintings {
                wall: 4,
                ground: 2,
                ceiling: 2,
                by_place: false,
                steps: 2,
            },
            votives: 0,
            flame_bake: 1.0,
            rib_soffit: RIB_UNDER,
            niche_candles: false,
            grate_spill: 0.0,
            fires: 1.2,
            // Its seams of lava light what they rise beside: the plates at
            // their foot and the drums either side warm in steps, and a
            // small pool lies on the floor before them, so a seam is a
            // light in the rock, never a picture on it.
            seam_heat: (SEAM_HEAT, SEAM_POOL),
            pool: EMBER_POOL,
            lantern_pool: 0.0,
            rib_every: 2,
            through_frame: false,
            room_beams: false,
            votive_torches: false,
            flame_reach: 1.0,
        },
        // Silver-blue ashlar: pointed ribs on tall pilasters, built of the
        // walls' own stone in drums and voussoirs, barred grates with the
        // night beyond or a lamp-lit room, the stone round the lancets lit
        // by them; damp flags.
        Theme::Haunted => Style {
            form: Form::Pointed,
            surface: Surface::Coursed,
            thick: [0.12, 0.09],
            proud: [0.1, 0.1],
            half: [0.07, 0.07],
            capital: true,
            post: 0.1,
            post_taper: 1.0,
            recess: RecessKind::Grate,
            recesses: 5,
            recess_size: [0.17, 0.36, 0.8, 0.16],
            shrine: None,
            // Most grates glow; of those, half give on the moonlit night,
            // half on a room where a lamp still burns.
            glow: (0.75, Glow::Cold),
            warm: 0.5,
            lancet_spill: 1.0,
            grime: (0.4, [0.7, 0.78, 0.92]),
            damp: 0.12,
            ceiling: 0.72,
            vault: 0.32,
            piers: true,
            // Their marble slabs, two cells each way, laid by their place on
            // the floor so they run on across the cells' edges; a step shows
            // as much of them as a cell of floor does.
            paintings: Paintings {
                ground: 2,
                by_place: true,
                ..Paintings::CELL
            },
            votives: 12,
            flame_bake: 1.0,
            rib_soffit: 0.75,
            niche_candles: true,
            grate_spill: 0.6,
            fires: 0.0,
            seam_heat: (0.0, 0.0),
            pool: 0.0,
            lantern_pool: 0.0,
            rib_every: 2,
            through_frame: false,
            room_beams: true,
            votive_torches: false,
            flame_reach: 1.0,
        },
        // Slate and oak: joists on posts with knee braces, barred cells.
        Theme::FallenKeep => Style {
            form: Form::Timber,
            surface: Surface::Timber,
            thick: [0.18, 0.14],
            proud: [0.09, 0.09],
            half: [0.08, 0.08],
            capital: false,
            post: 0.11,
            post_taper: 1.0,
            recess: RecessKind::Grate,
            recesses: 5,
            recess_size: [0.2, 0.42, 0.78, 0.16],
            shrine: None,
            glow: (0.5, Glow::Cold),
            warm: 0.0,
            lancet_spill: 0.0,
            grime: (0.4, [0.76, 0.86, 0.68]),
            damp: 0.0,
            // Its planks are its best surface.
            ceiling: 0.65,
            vault: 0.0,
            piers: false,
            paintings: Paintings::CELL,
            votives: 8,
            flame_bake: 1.0,
            rib_soffit: RIB_UNDER,
            niche_candles: false,
            grate_spill: 0.0,
            fires: 0.0,
            seam_heat: (0.0, 0.0),
            pool: 2.0,
            lantern_pool: 0.0,
            rib_every: 2,
            through_frame: false,
            room_beams: true,
            votive_torches: true,
            flame_reach: KEEP_FLAME_REACH,
        },
    }
}

/// What a rib is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// One of a corridor's ribs, every two cells.
    Corridor,
    /// The frame at a corridor's mouth.
    Doorway,
    /// A beam across a room: slimmer, and without pilasters.
    Room,
}

/// A rib across the ceiling, from wall to wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rib {
    /// Where the middle of its thickness meets the wall it starts from, on
    /// the floor's plane...
    pub from: Vec3,
    /// ...the way it runs from there (east or south)...
    pub across: Facing,
    /// ...and how many cells it spans.
    pub span: i32,
    pub weight: Weight,
}

/// A pilaster against a wall, under the end of a corridor's rib.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pilaster {
    /// The middle of its foot, on the wall's plane.
    pub foot: Vec3,
    /// The way its wall lies from the room (it stands out the other way).
    pub wall: Facing,
    /// How high it stands: up to where its rib springs from the wall.
    pub height: f32,
}

/// A post in the corner of a room's cell, between its walls toward `dir`
/// and `dir.right()` (as `rig::Mount::Corner`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Post {
    pub cell: GridPos,
    pub dir: Facing,
}

/// A corridor's mouth on a room (or on another passage), seen from the
/// room: the room's cell before it, the way from that cell into the
/// corridor, and the doorway rib framing it (an index into `Bays::ribs`).
/// The doorway is built in the room's wall: its frame laps the arris by
/// `LAP`, a ring `RING` deep runs round its head a `LAP` proud, and over
/// the ring the room's wall runs on to the ceiling (`Shade::door_head`),
/// its courses and its light those of the wall either side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouth {
    pub cell: GridPos,
    pub dir: Facing,
    pub rib: usize,
}

/// One jamb of a doorway built in its room's wall (`Mouth`), as the trims
/// that meet it read it: in depth from the room wall's face into the
/// corridor (less than 0 standing out into the room), where its pilaster's
/// faces toward the room and toward the corridor are at a height (it
/// tapers from its foot to its head), and where the back of the ring over
/// it is (the cornice in the corridor dies into it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Jamb {
    /// Where the middle of its pilaster stands.
    pub inset: f32,
    /// Its pilaster's half width along the corridor, at its foot and head.
    pub half: [f32; 2],
    /// How high its pilaster stands.
    pub height: f32,
    /// The face of the doorway's rib toward the corridor.
    pub rib_back: f32,
}

impl Jamb {
    fn half_at(&self, y: f32) -> f32 {
        let k = (y / self.height.max(1e-3)).clamp(0.0, 1.0);
        self.half[0] + (self.half[1] - self.half[0]) * k
    }

    /// Its pilaster's face toward the room, at the height `y`.
    pub(crate) fn room_face(&self, y: f32) -> f32 {
        self.inset - self.half_at(y)
    }

    /// Its pilaster's face toward the corridor, at the height `y`.
    pub(crate) fn back_face(&self, y: f32) -> f32 {
        self.inset + self.half_at(y)
    }
}

/// Something set into the wall of `cell` toward `dir`, in its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recess {
    pub cell: GridPos,
    pub dir: Facing,
    pub kind: RecessKind,
    pub glow: Glow,
    /// Half its width, the heights of its sill and its head, and how deep
    /// it goes into the wall.
    pub half: f32,
    pub sill: f32,
    pub head: f32,
    pub depth: f32,
    /// It ends a long view and is a shrine (`Style::shrine`).
    pub shrine: bool,
}

impl Recess {
    /// Where the candle stubs of a recess lit by them stand (`Glow::Candle`;
    /// none in any other): the foot of each on the sill, to one side and
    /// well inside, and how tall it is. Which side is the cell's own.
    pub fn stubs(&self) -> Vec<(Vec3, f32)> {
        if self.glow != Glow::Candle {
            return Vec::new();
        }
        let (f, r) = (grid_dir(self.dir), grid_dir(self.dir.right()));
        let side = if (self.cell.x + self.cell.y) % 2 == 0 {
            1.0
        } else {
            -1.0
        };
        let sill = cell_center(self.cell) + f * 0.5 + Vec3::Y * self.sill;
        let stubs: &[(f32, f32, f32)] = if self.shrine {
            // A shrine's: a tall one and a few short about it, either side.
            &[
                (0.12, 0.5, 0.13),
                (0.42, 0.62, 0.07),
                (0.74, 0.72, 0.045),
                (-0.36, 0.56, 0.09),
                (-0.68, 0.7, 0.04),
            ]
        } else {
            &[(0.52, 0.5, 0.075), (0.3, 0.68, 0.04), (0.7, 0.72, 0.022)]
        };
        stubs
            .iter()
            .copied()
            .map(|(along, deep, tall)| {
                (
                    sill + r * side * self.half * along + f * self.depth * deep,
                    tall,
                )
            })
            .collect()
    }

    /// The middle of its sill, half way into the wall: where something
    /// could stand in it.
    pub fn shelf(&self) -> Vec3 {
        cell_center(self.cell) + grid_dir(self.dir) * (0.5 + self.depth * 0.5) + Vec3::Y * self.sill
    }

    /// A barred grate with a warm glow gives on a room where a lamp still
    /// burns: where its flame stands (its foot), low behind the bars and
    /// off to one side. `None` for any other recess.
    pub fn lamp(&self) -> Option<Vec3> {
        (self.kind == RecessKind::Grate && self.glow == Glow::Warm).then(|| {
            let (f, r) = (grid_dir(self.dir), grid_dir(self.dir.right()));
            cell_center(self.cell)
                + f * (0.5 + self.depth * 0.7)
                + r * self.half * 0.35
                + Vec3::Y * (self.sill + 0.02)
        })
    }
}

/// A box in the world: its least and greatest corners.
pub type Bounds = (Vec3, Vec3);

/// The architecture of one stage floor.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Bays {
    theme: Option<Theme>,
    pub ribs: Vec<Rib>,
    pub pilasters: Vec<Pilaster>,
    pub posts: Vec<Post>,
    pub recesses: Vec<Recess>,
    /// The carved panels, where the dressing carves them
    /// ([`carved_faces`]), each the size its stage sets it in at
    /// (`PANEL_*`; how is [`panel_form`]'s).
    pub panels: Vec<Recess>,
    /// The cells with a damp patch on their floor.
    pub damp: Vec<GridPos>,
    /// The arches: the way on's and the one you arrive through.
    pub ways: Vec<Way>,
    /// The corridors' mouths whose doorways are built in the room's wall.
    pub mouths: Vec<Mouth>,
    /// The walls a candelabrum burns on with no light of its own (the
    /// haunted halls'): the wall of a cell toward a side, its candelabrum
    /// in the middle (`rig::wicks`), the stone round it baked with its
    /// light ([`Shade`]).
    pub votives: Vec<(GridPos, Facing)>,
    /// The feet of the flames on the candle stubs in the niches of a blind
    /// arcade (the haunted halls' structure walls, `NICHE_WICKS`): small
    /// flames with no light of their own, baked into the stone round them.
    pub niche_flames: Vec<Vec3>,
}

impl Rib {
    /// The way you walk under it (east or south).
    fn normal(&self) -> Vec3 {
        grid_dir(self.across.left()).abs()
    }

    /// Its underside from wall to wall, as (distance along it, height).
    ///
    /// Every form is low at a wall and has risen to `CLEAR_MIDDLE` or more
    /// within `WALL_REACH` of it, by the lane's edge; over the lane it is a
    /// shallow band. Where a room's beam passes from one cell to the next
    /// (between two lanes) it comes down again, less far: a pendant.
    fn profile(&self, style: &Style, seed: u64) -> Vec<Vec2> {
        let room = self.weight == Weight::Room;
        let cell = GridPos::new(self.from.x.floor() as i32, self.from.z.floor() as i32);
        // A number in -1..1 for the rib's `k`th point.
        let jitter =
            |k: usize| roll(seed, cell, SALT_FORM + self.across as u64 + 8 * k as u64) * 2.0 - 1.0;
        // ...and by where in its cell it stands, to an eighth of a cell:
        // the two mouths of a passage a cell long stand in one cell, and
        // seen down it together they must not be one cove twice.
        let at = GridPos::new(
            (self.from.x * 8.0).round() as i32,
            (self.from.z * 8.0).round() as i32,
        );
        let placed =
            |k: usize| roll(seed, at, SALT_FORM + self.across as u64 + 8 * k as u64) * 2.0 - 1.0;
        // A corridor's lintels alternate, deep frame and plain beam: ribs
        // stand `rib_every` cells apart down a run, so every other one is
        // plain.
        let plain = style.form == Form::Lintel
            && self.weight == Weight::Corridor
            && (cell.x + cell.y).div_euclid(style.rib_every).rem_euclid(2) == 0;
        let rounded = style.form == Form::Lintel
            && !plain
            && roll(seed, cell, SALT_FORM + 40 + self.across as u64) < 0.5;
        // Where its underside springs from: a corridor's wall, a room's, or
        // the pendant between two cells of a room's beam.
        let (wall, pendant) = match style.form {
            Form::Timber => (if room { 0.9 } else { 0.89 }, 0.9),
            Form::Round => (if room { 0.76 } else { 0.7 }, 0.875),
            Form::Pointed => (if room { 0.72 } else { 0.66 }, 0.86),
            Form::Lintel => (if room { 0.8 } else { 0.72 }, 0.885),
            Form::Rough => (if room { 0.78 } else { 0.68 }, 0.885),
            Form::Columnar => (if room { 0.76 } else { 0.72 }, 0.88),
        };
        // The underside over half a cell: from one of its sides, where a
        // wall stands (`at_wall`) or the beam's next cell begins, to its
        // middle, as (distance from that side, height). `n` numbers the
        // half, for the forms that are never the same twice.
        let half = |at_wall: bool, n: usize| -> Vec<(f32, f32)> {
            let spring = if at_wall { wall } else { pendant };
            // `t` of the way up from the springing to the lane's clearance.
            let up = |t: f32| spring + (CLEAR_MIDDLE - spring) * t;
            let shaped = |shape: &[(f32, f32)], crown: f32| {
                let mut pts: Vec<(f32, f32)> = shape.iter().map(|&(d, t)| (d, up(t))).collect();
                pts.push((0.5, crown));
                pts
            };
            match style.form {
                // The joist's end is left deep where it sits on its post (a
                // knee brace under it, `add_rib`), and cut away to a
                // shallow tie over the lane.
                Form::Timber => shaped(&[(0.0, 0.0), (0.09, 0.0), (WALL_REACH, 1.0)], CLEAR_MIDDLE),
                // One deep corbel steps out from the pier to carry the
                // slab, its face cut back in a long chamfer: a few large
                // planes (a stack of small steps, each with its own lit
                // edge and joint, read as rubble at the game's size).
                //
                // Down a corridor every other lintel is a plain beam laid
                // over tall posts, with no corbel under it (`plain`): post
                // and lintel, then a deep frame, then post and lintel, so
                // a passage is no tunnel of one frame stamped over and
                // over. A doorway's lintel is always the deep one.
                Form::Lintel if plain => vec![
                    (0.0, PLAIN_SPRING),
                    (PLAIN_HAUNCH, CLEAR_MIDDLE + 0.004),
                    (0.5, CLEAR_MIDDLE + 0.004),
                ],
                // The deep frames are cut by two hands: a long chamfer, or
                // a rounded corbel that rises steeply off the pier and
                // eases into the slab.
                Form::Lintel if rounded => shaped(
                    &[
                        (0.0, 0.0),
                        (0.1, 0.0),
                        (0.12, 0.36),
                        (0.14, 0.64),
                        (0.165, 0.86),
                        (WALL_REACH, 1.0),
                    ],
                    CLEAR_MIDDLE,
                ),
                Form::Lintel => shaped(&[(0.0, 0.0), (0.1, 0.0), (WALL_REACH, 1.0)], CLEAR_MIDDLE),
                // A quarter round at each wall, and a flat crown between.
                Form::Round => shaped(
                    &[
                        (0.0, 0.0),
                        (0.03, 0.5),
                        (0.075, 0.76),
                        (0.13, 0.92),
                        (WALL_REACH, 1.0),
                    ],
                    0.978,
                ),
                // Two steeper arcs from lower down, that go on rising to
                // meet in a point just under the ceiling.
                Form::Pointed => shaped(
                    &[
                        (0.0, 0.0),
                        (0.045, 0.42),
                        (0.1, 0.73),
                        (0.15, 0.9),
                        (WALL_REACH, 1.0),
                    ],
                    0.992,
                ),
                // Down a passage, and through a doorway at its mouth, the
                // rock closes over the lane as a rough cove, never a beam
                // on posts or a lintel on jambs: from low on the wall it
                // rises in a broken, uneven curve, never the same twice,
                // to the soffit a little over the clearance
                // (`Headroom::stage`). A beam squared over plumb posts
                // read as a frame of fortress masonry set before the rock,
                // its seams hard against the walls and the roof.
                // Each break on the wall's side rises at least a little from
                // the one before it, out from the wall: a deeper break than
                // that would hang the cove's underside back over the wall it
                // springs from.
                Form::Columnar => {
                    let mut floor = f32::MIN;
                    COLUMNAR_COVE
                        .into_iter()
                        .enumerate()
                        .map(|(i, d)| {
                            let j = placed(8 * n + i);
                            if d < WALL_REACH - 1e-4 {
                                let y = up(smoothstep(0.0, WALL_REACH, d).powf(0.8))
                                    + j * COLUMNAR_BREAK;
                                floor = y.max(floor + 0.01).min(0.993);
                                (d, floor)
                            } else {
                                (d, (COLUMNAR_SOFFIT + (j * 0.5 + 0.5) * 0.012).min(0.993))
                            }
                        })
                        .collect()
                }
                // Rock that sags to the walls, never the same twice.
                Form::Rough => [0.0, 0.07, 0.135, WALL_REACH, LANE_HALF, 0.4, 0.5]
                    .into_iter()
                    .enumerate()
                    .map(|(i, d)| {
                        let j = jitter(8 * n + i);
                        let y = if d < WALL_REACH - 1e-4 {
                            let y = up(smoothstep(0.0, WALL_REACH, d)) + j * 0.03;
                            // A pendant is never lower than anything may hang.
                            if at_wall { y } else { y.max(HEAD_ROOM + 0.005) }
                        } else {
                            (0.98 + j * 0.012).max(CLEAR_MIDDLE + 0.002)
                        };
                        (d, y.min(0.993))
                    })
                    .collect(),
            }
        };
        // One cell after another, each from its near side to its middle and
        // on to its far side. Where two halves meet, the first one's point
        // stands.
        let mut pts: Vec<Vec2> = Vec::new();
        for c in 0..self.span {
            let near = half(c == 0, 2 * c as usize);
            let far = half(c == self.span - 1, 2 * c as usize + 1);
            let over = near.iter().map(|&(d, y)| Vec2::new(c as f32 + d, y)).chain(
                far.iter()
                    .rev()
                    .map(|&(d, y)| Vec2::new((c + 1) as f32 - d, y)),
            );
            for p in over {
                if pts.last().is_none_or(|q| p.x > q.x + 1e-4) {
                    pts.push(p);
                }
            }
        }
        // Over the middle of every lane it crosses, no lower than hides
        // nothing of a creature (`clear_middle`): a point where each such
        // stretch begins and ends, and every point within raised to it.
        // (Every form is already that high there: this is the guard.)
        let clear = self.clear_middle(style);
        let mut cut: Vec<Vec2> = Vec::with_capacity(pts.len() + 2 * self.span as usize);
        for pair in pts.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            cut.push(p);
            for cell in 0..self.span {
                for edge in [0.5 - MIDDLE_HALF, 0.5 + MIDDLE_HALF] {
                    let x = cell as f32 + edge;
                    if x > p.x + 1e-4 && x < q.x - 1e-4 {
                        cut.push(p.lerp(q, (x - p.x) / (q.x - p.x)));
                    }
                }
            }
        }
        cut.push(pts[pts.len() - 1]);
        for p in &mut cut {
            if (p.x - p.x.floor() - 0.5).abs() <= MIDDLE_HALF + 1e-4 {
                p.y = p.y.max(clear);
            }
        }
        cut
    }

    /// How high its underside must be over the middle of a lane, so that
    /// from the eye its far edge hides no more than `HIDDEN_MOST` of a
    /// creature two cells on: the rib is on the cell edge before the
    /// creature, a doorway's frame inside the creature's own cell.
    fn clear_middle(&self, style: &Style) -> f32 {
        let eye = crate::view::EYE_HEIGHT;
        let to_rib = SEEN_FROM - self.far_face_before(style);
        (eye + (WALL_HEIGHT - HIDDEN_MOST - eye) * to_rib / SEEN_FROM + 1e-4).max(CLEAR_MIDDLE)
    }

    /// How far before a creature (at its cell's centre) the far face of
    /// the rib it is seen under stands.
    fn far_face_before(&self, style: &Style) -> f32 {
        let half = self.thick(style) * 0.5;
        match self.weight {
            Weight::Doorway => 0.5 - style.frame_inset() - half,
            Weight::Corridor | Weight::Room => 0.5 - half,
        }
    }

    fn thick(&self, style: &Style) -> f32 {
        style.thick[usize::from(self.weight == Weight::Room)]
    }

    /// The box it fills, from its lowest point to the ceiling (a doorway
    /// built in its room's wall reaching out to the room's side of it, past
    /// the wall's face: each way, to keep it simple).
    fn bounds(&self, style: &Style, seed: u64) -> Bounds {
        let low = self
            .profile(style, seed)
            .iter()
            .map(|p| p.y)
            .fold(WALL_HEIGHT, f32::min);
        let (a, n) = (grid_dir(self.across), self.normal());
        let mut t = self.thick(style) * 0.5;
        if self.weight == Weight::Doorway && style.builds_mouths() {
            t = t.max(style.frame_inset() + LAP);
        }
        let (p, q) = (
            self.from - n * t + Vec3::Y * low,
            self.from + a * self.span as f32 + n * t + Vec3::Y * WALL_HEIGHT,
        );
        (p.min(q), p.max(q))
    }

    /// How far `p` is from it across the ground, when it passes over or
    /// under it (`None` when `p` is past either of its ends).
    fn distance(&self, p: Vec3) -> Option<f32> {
        let rel = p - self.from;
        let along = rel.dot(grid_dir(self.across));
        (-1e-3..=self.span as f32 + 1e-3)
            .contains(&along)
            .then(|| rel.dot(self.normal()).abs())
    }
}

impl Post {
    /// The corner it stands in, on the floor.
    fn corner(&self) -> Vec3 {
        cell_center(self.cell) + (grid_dir(self.dir) + grid_dir(self.dir.right())) * 0.5
    }
}

/// Where a wall ends, seen from inside its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// It meets another wall of the same cell: an inside corner.
    Corner,
    /// It turns away: an outside corner, an edge that catches the light.
    Edge,
    /// It carries on over the next cell.
    Flush,
}

fn wall_ends(map: &Map, p: GridPos, dir: Facing) -> [End; 2] {
    [dir.left(), dir.right()].map(|side| {
        let beside = p + side;
        if !map.is_walkable(beside) {
            End::Corner
        } else if map.is_walkable(beside + dir) {
            End::Edge
        } else {
            End::Flush
        }
    })
}

/// Where the dressing of a stage floor (the one `seed` dresses and `rig`
/// lights, as `level.rs` builds it) sets its carved panels: the wall faces
/// carved into one (none where a votive burns, `Bays::votives`, or a frame
/// stands, `Bays::framed_through`), and the cells with one set into their floor (or a rug laid on it). The crypt's
/// are its grave slabs.
pub fn panels(
    floor: &Floor,
    seed: u64,
    theme: Theme,
    rig: &[Fixture],
) -> (Vec<(GridPos, Facing)>, Vec<GridPos>) {
    let bays = plan(floor, seed, theme, rig);
    let walls = bays.panels.iter().map(|p| (p.cell, p.dir)).collect();
    (walls, inset_cells(floor, seed, theme, rig))
}

/// Plan the bays of a stage floor: its ribs, pilasters, posts, recesses
/// and damp patches, around its light `rig` (nothing of the bays touches a
/// fixture) and its way on (the way on's cell is left as it is).
pub fn plan(floor: &Floor, seed: u64, theme: Theme, rig: &[Fixture]) -> Bays {
    let map = &floor.map;
    let style = style(theme);
    let stairs = floor.stairs;
    let niche = niche(floor);
    let open = |p: GridPos| map.is_walkable(p) && p != stairs && Some(p) != niche;
    let rock = |p: GridPos| !map.is_walkable(p);
    let mut bays = Bays {
        theme: Some(theme),
        ways: ways_of(floor),
        ..default()
    };
    // Nothing is set into an arch's wall.
    let ways = bays.ways.clone();
    let arched = |p: GridPos, dir: Facing| ways.iter().any(|w| w.cell == p && w.dir == dir);

    // Corridors: a cell is part of a lane along an axis when rock stands on
    // both its sides. Each straight run of them gets a frame at every open
    // end and a rib every two cells between (every three in the tombs,
    // `Style::rib_every`).
    for axis in [Facing::East, Facing::South] {
        let lane = |p: GridPos| open(p) && rock(p + axis.left()) && rock(p + axis.right());
        let across = axis.right().abs_facing();
        for first in map
            .positions()
            .filter(|&p| lane(p) && !lane(p + axis.back()))
        {
            let mut cells = vec![first];
            while lane(cells[cells.len() - 1] + axis) && map.can_step(cells[cells.len() - 1], axis)
            {
                cells.push(cells[cells.len() - 1] + axis);
            }
            let last = cells[cells.len() - 1];
            let len = cells.len() as i32;
            // A run opens onto more floor, or ends in rock (or the way on).
            let opens = [
                open(first + axis.back()) && map.can_step(first, axis.back()),
                open(last + axis) && map.can_step(last, axis),
            ];
            // The edge after the run's `i`th cell (0: before its first),
            // moved `shift` along the run.
            let mut rib = |i: i32, shift: f32, weight: Weight| {
                let mid = cell_center(first) + grid_dir(axis) * (i as f32 - 0.5 + shift);
                let from = mid - grid_dir(across) * 0.5;
                let rib = Rib {
                    from,
                    across,
                    span: 1,
                    weight,
                };
                let profile = rib.profile(&style, seed);
                bays.pilasters.push(Pilaster {
                    foot: from,
                    wall: across.back(),
                    height: profile[0].y,
                });
                bays.pilasters.push(Pilaster {
                    foot: from + grid_dir(across),
                    wall: across,
                    height: profile[profile.len() - 1].y,
                });
                bays.ribs.push(rib);
                bays.ribs.len() - 1
            };
            let inset = style.frame_inset();
            if style.through_frame
                && len <= 2
                && opens[0]
                && opens[1]
                && !rig.iter().any(|f| cells.contains(&f.cell))
            {
                // One frame through the wall's depth, at its middle (where
                // no fixture hangs in the passage: one there keeps the
                // frames at its ends).
                rib(0, len as f32 * 0.5, Weight::Doorway);
                continue;
            }
            // Where the stage builds its doorways in the room's wall, the
            // mouths they frame.
            let mut mouths: Vec<Mouth> = Vec::new();
            if opens[0] {
                let rib = rib(0, inset, Weight::Doorway);
                mouths.push(Mouth {
                    cell: first + axis.back(),
                    dir: axis,
                    rib,
                });
            }
            if opens[1] {
                let rib = rib(len, -inset, Weight::Doorway);
                mouths.push(Mouth {
                    cell: last + axis,
                    dir: axis.back(),
                    rib,
                });
            }
            // Every `rib_every`th edge, counted from an open end, no nearer
            // than two cells to the other end's frame.
            let from_end = !opens[0] && opens[1];
            for i in 1..len {
                let (near, far) = if from_end { (len - i, i) } else { (i, len - i) };
                let far_frame = if from_end { opens[0] } else { opens[1] };
                if near % style.rib_every == 0 && far >= if far_frame { 2 } else { 1 } {
                    rib(i, 0.0, Weight::Corridor);
                }
            }
            if style.builds_mouths() {
                bays.mouths.extend(mouths);
            }
        }
    }

    // Rooms: beams across the shorter way, every second line, wherever the
    // line runs from wall to wall (where the stage spans its rooms); posts
    // in the corners.
    let rooms = rig::rooms(map);
    for room in &rooms {
        let in_room = |p: GridPos| p != stairs && room.contains(&p);
        let (x0, x1) = room.iter().fold((i32::MAX, i32::MIN), |(lo, hi), p| {
            (lo.min(p.x), hi.max(p.x))
        });
        let (y0, y1) = room.iter().fold((i32::MAX, i32::MIN), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        // Beams run east across a room that is longer north to south; in
        // a room whose doorways stop every beam that way, the other way.
        let east = w < h || (w == h && roll(seed, room[0], SALT_ROOM_AXIS) < 0.5);
        let axes = if style.room_beams {
            vec![east, !east]
        } else {
            Vec::new()
        };
        for east in axes {
            let (across, long, wide) = if east {
                (Facing::East, h, w)
            } else {
                (Facing::South, w, h)
            };
            // The cell `i` lines along the room's length and `j` along a
            // beam.
            let at = |i: i32, j: i32| {
                if east {
                    GridPos::new(x0 + j, y0 + i)
                } else {
                    GridPos::new(x0 + i, y0 + j)
                }
            };
            let before = bays.ribs.len();
            // Every second line first (an even room in halves, an odd one
            // from its first cell on), then any line two clear of those: a
            // doorway under a beam's end stops it, and its neighbour may
            // do instead.
            let mut lines: Vec<i32> = (1..long).filter(|i| i % 2 == long % 2).collect();
            lines.extend((1..long).filter(|i| i % 2 != long % 2));
            let mut taken: Vec<i32> = Vec::new();
            for i in lines {
                if taken.iter().any(|t| (t - i).abs() < 2) {
                    continue;
                }
                let ok = |j: i32| in_room(at(i - 1, j)) && in_room(at(i, j));
                let walled = |j: i32| rock(at(i - 1, j)) && rock(at(i, j));
                let mut j = 0;
                while j < wide {
                    if !ok(j) {
                        j += 1;
                        continue;
                    }
                    let start = j;
                    while j < wide && ok(j) {
                        j += 1;
                    }
                    if walled(start - 1) && walled(j) {
                        let corner = at(i, start);
                        let rib = Rib {
                            from: Vec3::new(corner.x as f32, 0.0, corner.y as f32),
                            across,
                            span: j - start,
                            weight: Weight::Room,
                        };
                        if style.piers {
                            let profile = rib.profile(&style, seed);
                            let (first, last) = (profile[0].y, profile[profile.len() - 1].y);
                            for (foot, wall, height) in [
                                (rib.from, across.back(), first),
                                (rib.from + grid_dir(across) * rib.span as f32, across, last),
                            ] {
                                bays.pilasters.push(Pilaster { foot, wall, height });
                            }
                        }
                        bays.ribs.push(rib);
                        if !taken.contains(&i) {
                            taken.push(i);
                        }
                    }
                }
            }
            if bays.ribs.len() > before {
                break;
            }
        }
        // (None where you arrive: the arch at its back needs the whole
        // face, niche or not.)
        let arrived = floor.arrival_arch().map(|_| floor.start);
        for &p in room.iter().filter(|&&p| p != stairs && Some(p) != arrived) {
            for dir in Facing::ALL {
                let taken = rig
                    .iter()
                    .any(|f| f.cell == p && f.mount == Mount::Corner(dir));
                if rock(p + dir) && rock(p + dir.right()) && !taken {
                    bays.posts.push(Post { cell: p, dir });
                }
            }
        }
    }

    // Recesses: whole stretches of plain wall that hold no fixture, well
    // apart: first the ones that end a long straight view (seen face on,
    // from far off), then the luckiest.
    let dressing = Dressing::for_theme(theme);
    // How many cells in a straight line look at the wall of `p` toward
    // `dir`, its own included.
    let view = |p: GridPos, dir: Facing| {
        let (mut at, mut n) = (p, 1);
        while n < RECESS_VIEW && map.is_walkable(at + dir.back()) {
            at = at + dir.back();
            n += 1;
        }
        n
    };
    let mut faces: Vec<(bool, i32, f32, GridPos, Facing)> = map
        .positions()
        .filter(|&p| open(p))
        .flat_map(|p| Facing::ALL.into_iter().map(move |dir| (p, dir)))
        .filter(|&(p, dir)| {
            rock(p + dir)
                && !arched(p, dir)
                && level::mid_wall(map, p, dir)
                && level::dress_face(map, p, dir, seed, &dressing).kind == 0
                && !rig.iter().any(|f| f.cell == p)
                && !bays.framed_through(p, dir)
                // (Nor into the rock the way on's passage runs back through
                // from its other side.)
                && !ways.iter().any(|w| w.exit && w.cell + w.dir == p + dir)
        })
        .map(|(p, dir)| {
            // Where a stage has shrines, the walls that end the longest
            // views take them first.
            let long = if style.shrine.is_some() {
                let (mut at, mut n) = (p, 1);
                while n < SHRINE_VIEW && map.is_walkable(at + dir.back()) {
                    at = at + dir.back();
                    n += 1;
                }
                n
            } else {
                0
            };
            (
                view(p, dir) >= RECESS_VIEW,
                long,
                roll(seed, p, SALT_RECESS + dir as u64),
                p,
                dir,
            )
        })
        .collect();
    faces.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(a.2.total_cmp(&b.2))
            .then((a.3.y, a.3.x, a.4 as u8).cmp(&(b.3.y, b.3.x, b.4 as u8)))
    });
    for (seen, _, _, cell, dir) in faces {
        let shrine = seen && style.shrine.is_some();
        let [half, sill, head, depth] = if shrine {
            style.shrine.unwrap_or(style.recess_size)
        } else {
            style.recess_size
        };
        if bays.recesses.len() >= style.recesses.min(MAX_RECESSES) {
            break;
        }
        if bays
            .recesses
            .iter()
            .any(|r| r.cell.manhattan(cell) < RECESS_SPACING)
        {
            continue;
        }
        let lit = seen && style.glow.0 > 0.0;
        let glow = if lit || roll(seed, cell, SALT_RECESS_LIT + dir as u64) < style.glow.0 {
            if roll(seed, cell, SALT_RECESS_WARM + dir as u64) < style.warm {
                Glow::Warm
            } else {
                style.glow.1
            }
        } else {
            Glow::None
        };
        bays.recesses.push(Recess {
            cell,
            dir,
            kind: style.recess,
            glow,
            half,
            sill,
            head,
            depth,
            shrine,
        });
    }

    // Votives, where the stage has them: candelabra left burning with no
    // light of their own, on plain wall that holds nothing else, well apart
    // from each other and from the rig's flames. First on walls that end a
    // long view with no light near them (a lit end to walk toward), then
    // beside the hangings and the lancets (on the wall next to one, so the
    // cloth is lit by them and the window framed), then the luckiest in
    // rooms.
    if style.votives > 0 {
        let (spacing, clear) = if style.votive_torches {
            (TORCH_VOTIVE_SPACING, TORCH_VOTIVE_CLEAR)
        } else {
            (VOTIVE_SPACING, VOTIVE_CLEAR)
        };
        // Other flames keep their distance; a window does not: candles
        // either side of a lancet frame it.
        let flames: Vec<GridPos> = rig
            .iter()
            .filter(|f| f.kind.motion() == rig::Motion::Flicker)
            .map(|f| f.cell)
            .collect();
        let held = |p: GridPos, dir: Facing| {
            rig.iter()
                .any(|f| f.cell == p && f.mount == Mount::Wall(dir))
        };
        let lancet = |p: GridPos, dir: Facing| {
            rig.iter()
                .any(|f| f.kind == Kind::ColdWindow && f.cell == p && f.mount == Mount::Wall(dir))
        };
        let hanging = |p: GridPos, dir: Facing| {
            (rock(p + dir) && open(p) && level::dress_face(map, p, dir, seed, &dressing).panel)
                || lancet(p, dir)
        };
        let rooms_cells: Vec<GridPos> = rooms.iter().flatten().copied().collect();
        // How far the view a wall ends goes back, its own cell included,
        // and how much of it is corridor: the end of a corridor's view (a
        // hall walked down) before the end of a room's.
        let reach = |p: GridPos, dir: Facing| {
            let (mut at, mut n, mut run, mut hall) = (p, 1, 0, 0);
            while n < 16 && map.is_walkable(at + dir.back()) {
                at = at + dir.back();
                n += 1;
                // The longest stretch of corridor on the line.
                run = if rooms_cells.contains(&at) {
                    0
                } else {
                    run + 1
                };
                hall = hall.max(run);
            }
            hall * 100 + n
        };
        let mut faces: Vec<(u8, i32, f32, GridPos, Facing)> = map
            .positions()
            .filter(|&p| open(p))
            .flat_map(|p| Facing::ALL.into_iter().map(move |dir| (p, dir)))
            .filter(|&(p, dir)| {
                // Plain wall; or a hanging where a hall's view ends on it,
                // which gives way to the candles (`level.rs`): seen down a
                // hall, the end of the view must be lit.
                let face = level::dress_face(map, p, dir, seed, &dressing);
                let plain = face.kind <= 1
                    || (face.panel && view(p, dir) >= RECESS_VIEW && reach(p, dir) >= 200);
                rock(p + dir)
                    && !arched(p, dir)
                    && plain
                    && bays.recess(p, dir).is_none()
                    && !held(p, dir)
                    && !flames.iter().any(|&q| q.manhattan(p) < clear)
            })
            .filter_map(|(p, dir)| {
                // A hanging or a lancet beside it (the candles light the
                // one and frame the other), and the end of a long view, its
                // own or theirs.
                let sides = [p + dir.left(), p + dir.right()];
                let beside: Vec<GridPos> = sides.into_iter().filter(|&q| hanging(q, dir)).collect();
                let ends = |q: GridPos| view(q, dir) >= RECESS_VIEW;
                // Its own view a little before a neighbour's.
                let far = std::iter::once(p)
                    .chain(beside.iter().copied())
                    .filter(|&q| ends(q))
                    .map(|q| reach(q, dir) + if q == p { 50 } else { 0 })
                    .max();
                // A torch left burning (the fallen keep's) stands first by
                // a doorway out of a room, on the room's wall beside it:
                // what a view across the room ends on is the way out, lit,
                // never a dark hole in a dark wall.
                let by_door = style.votive_torches
                    && rooms_cells.contains(&p)
                    && sides
                        .iter()
                        .any(|&q| open(q) && rooms_cells.contains(&q) && open(q + dir));
                let class = if by_door {
                    0
                } else if far.is_some() {
                    1
                } else if !beside.is_empty() {
                    2
                } else if rooms_cells.contains(&p) {
                    3
                } else {
                    return None;
                };
                // The ends of the longest views (down a hall first) first;
                // by a door, the deepest room's view first.
                Some((
                    class,
                    if by_door {
                        reach(p, dir)
                    } else {
                        far.unwrap_or(0)
                    },
                    roll(seed, p, SALT_VOTIVE + dir as u64),
                    p,
                    dir,
                ))
            })
            .collect();
        faces.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then(b.1.cmp(&a.1))
                .then(a.2.total_cmp(&b.2))
                .then((a.3.y, a.3.x, a.4 as u8).cmp(&(b.3.y, b.3.x, b.4 as u8)))
        });
        for (_, _, _, cell, dir) in faces {
            if bays.votives.len() >= style.votives {
                break;
            }
            if bays
                .votives
                .iter()
                .any(|&(q, _)| q.manhattan(cell) < spacing)
            {
                continue;
            }
            bays.votives.push((cell, dir));
        }
    }

    // A candle burns on each sill of a blind arcade, where the stage has
    // them: on every structure wall that holds nothing else.
    if style.niche_candles {
        for p in map.positions().filter(|&p| open(p)) {
            for dir in Facing::ALL {
                let held = rig
                    .iter()
                    .any(|f| f.cell == p && f.mount == Mount::Wall(dir));
                if !rock(p + dir)
                    || arched(p, dir)
                    || held
                    || bays.recess(p, dir).is_some()
                    || level::dress_face(map, p, dir, seed, &dressing).kind != 2
                {
                    continue;
                }
                let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
                let left = cell_center(p) + f * (0.5 - NICHE_OUT) - r * 0.5;
                bays.niche_flames
                    .extend(NICHE_WICKS.map(|[u, h]| left + r * u + Vec3::Y * h));
            }
        }
    }

    // The fallen keep's oak-boarded wall faces framed as bays between
    // posts, as its corridors' walls are: a post on each edge of a face
    // boarded with oak where the wall runs on flat past it and no post
    // stands there already, so the boards end against timber and never
    // butt the slate bare.
    if theme == Theme::FallenKeep {
        let mut frames: Vec<Pilaster> = Vec::new();
        for p in map.positions().filter(|&p| open(p)) {
            for dir in Facing::ALL {
                if !rock(p + dir)
                    || arched(p, dir)
                    || level::dress_face(map, p, dir, seed, &dressing).kind != 2
                {
                    continue;
                }
                let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
                for (side, along) in [(dir.left(), -0.5), (dir.right(), 0.5)] {
                    if !open(p + side) || !rock(p + side + dir) {
                        continue;
                    }
                    let foot = cell_center(p) + f * 0.5 + r * along;
                    let taken =
                        bays.pilasters.iter().chain(&frames).any(|q| {
                            q.wall == dir && (q.foot - foot).with_y(0.0).length() < BAY_APART
                        });
                    if !taken {
                        frames.push(Pilaster {
                            foot,
                            wall: dir,
                            height: BAY_POST,
                        });
                    }
                }
            }
        }
        bays.pilasters.extend(frames);
    }

    // The carved panels, where the dressing carves them (none where a
    // votive burns, or a frame's pilaster stands before the middle of the
    // wall).
    bays.panels = carved(floor, seed, theme, rig)
        .into_iter()
        .filter(|face| !bays.votives.contains(face) && !bays.framed_through(face.0, face.1))
        .map(|(cell, dir)| Recess {
            cell,
            dir,
            kind: RecessKind::Panel,
            glow: Glow::None,
            half: PANEL_HALF,
            sill: PANEL_SILL,
            head: PANEL_HEAD,
            depth: PANEL_DEPTH,
            shrine: false,
        })
        .collect();
    // Damp patches, where the stage is wet: never under a fixture standing
    // on or set into the floor.
    bays.damp = map
        .positions()
        .filter(|&p| open(p) && roll(seed, p, SALT_DAMP) < style.damp)
        .filter(|&p| {
            !rig.iter()
                .any(|f| f.cell == p && matches!(f.mount, Mount::Floor | Mount::Corner(_)))
        })
        .collect();
    bays
}

/// The wall faces of a stage floor that hold a carved panel, as the level
/// dresses them (`level::panel_at`): never where a fixture of `rig` hangs,
/// nor in the way on's arch, nor where a votive burns (`Bays::votives`) or
/// a frame stands (`Bays::framed_through`), and, where the stage [`integrates`], nowhere on the way on's cell. In reading order, each cell's faces in `Facing::ALL`
/// order: [`panels`]' walls.
pub fn carved_faces(
    floor: &Floor,
    seed: u64,
    theme: Theme,
    rig: &[Fixture],
) -> Vec<(GridPos, Facing)> {
    panels(floor, seed, theme, rig).0
}

/// The wall faces the dressing carves a panel into, before the votives
/// take theirs.
fn carved(floor: &Floor, seed: u64, theme: Theme, rig: &[Fixture]) -> Vec<(GridPos, Facing)> {
    let (map, d) = (&floor.map, Dressing::for_theme(theme));
    let integrates = integrates(theme);
    // Never in an arch's wall.
    let ways = ways_of(floor);
    map.positions()
        .flat_map(|p| Facing::ALL.map(|dir| (p, dir)))
        .filter(|&(p, dir)| !ways.iter().any(|w| w.cell == p && w.dir == dir))
        .filter(|&(p, dir)| {
            level::panel_at(map, p, dir, floor.stairs_dir, seed, &d, rig, integrates)
        })
        .collect()
}

/// The cells of a stage floor with a panel set into their floor, as the
/// level dresses them (`level::insets`), in reading order: [`panels`]'
/// floors.
pub fn inset_cells(floor: &Floor, seed: u64, theme: Theme, rig: &[Fixture]) -> Vec<GridPos> {
    level::insets(&floor.map, seed, &Dressing::for_theme(theme), rig)
}

/// East for east and west, south for south and north: the way a rib runs.
trait AbsFacing {
    fn abs_facing(self) -> Facing;
}

impl AbsFacing for Facing {
    fn abs_facing(self) -> Facing {
        match self {
            Facing::East | Facing::West => Facing::East,
            Facing::North | Facing::South => Facing::South,
        }
    }
}

impl Bays {
    fn style(&self) -> Option<Style> {
        self.theme.map(style)
    }

    /// Whether its votives are torches in sconces (`Style::votive_torches`),
    /// not candelabra.
    pub(crate) fn votive_torches(&self) -> bool {
        self.style().is_some_and(|s| s.votive_torches)
    }

    /// The jambs of the doorway at a corridor's mouth (`Mouth`), as the
    /// trims that meet them read them: its left (seen from the room) and its
    /// right. None where the stage's rough frames stand as they were (the
    /// catacombs, whose place is another job's: their trims run on).
    pub(crate) fn jambs(&self, m: &Mouth) -> Option<[Jamb; 2]> {
        let style = self.style().filter(|s| s.form != Form::Rough)?;
        let rib = self.ribs.get(m.rib)?;
        let (f, r) = (grid_dir(m.dir), grid_dir(m.dir.right()));
        let left = cell_center(m.cell) + f * 0.5 - r * 0.5;
        let a = grid_dir(rib.across);
        let mut jambs = [None, None];
        for foot in [rib.from, rib.from + a] {
            let p = self
                .pilasters
                .iter()
                .find(|p| (p.foot - foot).with_y(0.0).length() < 1e-4)?;
            let side = usize::from((foot - left).dot(r) > 0.5);
            jambs[side] = Some(Jamb {
                inset: (foot - left).dot(f),
                half: style.half,
                height: p.height,
                rib_back: (foot - left).dot(f) + rib.thick(&style) * 0.5,
            });
        }
        Some([jambs[0]?, jambs[1]?])
    }

    /// Which of the stage's surfaces the ribs, pilasters and posts wear.
    pub(crate) fn surface(&self) -> Surface {
        self.style().map_or(Surface::Wall, |s| s.surface)
    }

    /// Whether a post stands in the corner of `cell` between its walls
    /// toward `dir` and `dir.right()`.
    pub fn corner_taken(&self, cell: GridPos, dir: Facing) -> bool {
        self.posts.contains(&Post { cell, dir })
    }

    /// Whether a pilaster stands before the middle of the wall of `cell`
    /// toward `dir`: that of the one frame through a passage a cell long
    /// (`Style::through_frame`). Nothing is set into such a wall.
    pub fn framed_through(&self, cell: GridPos, dir: Facing) -> bool {
        let mid = cell_center(cell) + grid_dir(dir) * 0.5;
        self.pilasters
            .iter()
            .any(|p| p.wall == dir && (p.foot - mid).with_y(0.0).length() < 0.25)
    }

    /// Whether the wall of `cell` toward `dir` is clear of pilasters and
    /// recesses from `along - half` to `along + half` (`along` runs from
    /// -0.5 at the wall's left end to 0.5 at its right, seen from inside
    /// the cell).
    pub fn wall_clear(&self, cell: GridPos, dir: Facing, along: f32, half: f32) -> bool {
        let Some(style) = self.style() else {
            return true;
        };
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let mid = cell_center(cell) + f * 0.5 + r * along;
        let reach = half + style.pilaster_reach().1;
        let pilaster = self.pilasters.iter().any(|p| {
            p.wall == dir
                && (p.foot - mid).dot(f).abs() < 0.01
                && (p.foot - mid).dot(r).abs() < reach
        });
        let recess = self
            .recesses
            .iter()
            .any(|x| x.cell == cell && x.dir == dir && along.abs() < half + x.half + 0.03);
        let votive = self.votives.contains(&(cell, dir))
            && along.abs() < half + rig::at::CANDELABRUM_SIZE[0] * 0.5 + 0.03;
        !pilaster && !recess && !votive
    }

    /// The rib (if any) over the edge of `cell` toward `dir`, or just
    /// inside it: something to hang from.
    pub fn beam_over(&self, cell: GridPos, dir: Facing) -> Option<&Rib> {
        let edge = cell_center(cell) + grid_dir(dir) * 0.5;
        self.ribs.iter().find(|r| {
            grid_dir(r.across).dot(grid_dir(dir)).abs() < 0.5
                && r.distance(edge).is_some_and(|d| d < 0.15)
        })
    }

    /// The shelves of the recesses that could hold something (niches and
    /// burial shelves; not grates or fissures).
    pub fn niches(&self) -> impl Iterator<Item = &Recess> {
        self.recesses
            .iter()
            .filter(|r| matches!(r.kind, RecessKind::Niche | RecessKind::Shelf))
    }

    /// The recess in the wall of `cell` toward `dir`.
    pub(crate) fn recess(&self, cell: GridPos, dir: Facing) -> Option<&Recess> {
        self.recesses
            .iter()
            .find(|r| r.cell == cell && r.dir == dir)
    }

    /// The stage these bays were planned for (none: a floor without one).
    pub fn theme(&self) -> Option<Theme> {
        self.theme
    }

    /// The carved panel in the wall of `cell` toward `dir`, however its
    /// stage sets it.
    pub fn panel(&self, cell: GridPos, dir: Facing) -> Option<&Recess> {
        self.panels.iter().find(|r| r.cell == cell && r.dir == dir)
    }

    /// The hole cut in the wall of `cell` toward `dir` for what is set into
    /// it: a recess, or a panel its stage sets in (`PanelForm::Recessed`).
    pub(crate) fn hole(&self, cell: GridPos, dir: Facing) -> Option<Hole> {
        if let Some(way) = self.way(cell, dir) {
            let style = way_style(self.theme);
            let o = crate::ways::opening(&style, way.grand, 0, cell);
            // Round, pointed, rough heads shade the wall toward their
            // curve; a lintel's or a beam's toward its rectangle.
            let curved = matches!(
                style.form,
                WayForm::Round | WayForm::Pointed | WayForm::Rough
            );
            return Some(Hole {
                half: o.hole,
                sill: 0.0,
                head: o.top,
                contact: true,
                arch: curved.then_some(o.jamb_top),
            });
        }
        let recessed = self.theme.map(panel_form) == Some(PanelForm::Recessed);
        self.recess(cell, dir)
            .or_else(|| self.panel(cell, dir).filter(|_| recessed))
            .map(|r| Hole {
                half: r.half,
                sill: r.sill,
                head: r.head,
                contact: false,
                arch: None,
            })
    }

    /// The arch on the wall of `cell` toward `dir`, if there is one.
    pub fn way(&self, cell: GridPos, dir: Facing) -> Option<&Way> {
        self.ways.iter().find(|w| w.cell == cell && w.dir == dir)
    }

    /// The box every rib, pilaster and post fills (a tapered one's, at its
    /// widest), for keeping other things clear of them.
    pub fn solids(&self, seed: u64) -> Vec<Bounds> {
        let Some(style) = self.style() else {
            return Vec::new();
        };
        let mut out: Vec<Bounds> = self.ribs.iter().map(|r| r.bounds(&style, seed)).collect();
        for p in &self.pilasters {
            let (f, r) = (grid_dir(p.wall), grid_dir(p.wall.right()));
            let (proud, half) = style.pilaster_reach();
            let (a, b) = (
                p.foot - r * half,
                p.foot + r * half - f * proud + Vec3::Y * p.height,
            );
            out.push((a.min(b), a.max(b)));
        }
        for p in &self.posts {
            let c = p.corner();
            let far = c - (grid_dir(p.dir) + grid_dir(p.dir.right())) * style.post
                + Vec3::Y * WALL_HEIGHT;
            out.push((c.min(far), c.max(far)));
        }
        out
    }

    /// Build the ribs, pilasters and posts into `into` (the surface
    /// [`surface`](Self::surface) names).
    pub(crate) fn build(&self, into: &mut QuadBuilder, seed: u64) {
        let Some(style) = self.style() else {
            return;
        };
        for (i, rib) in self.ribs.iter().enumerate() {
            // A doorway built in its room's wall: which way the room lies.
            let room = self
                .mouths
                .iter()
                .find(|m| m.rib == i)
                .map(|m| (cell_center(m.cell) - rib.from).dot(rib.normal()).signum());
            add_rib(into, rib, &style, seed, room, self.theme);
        }
        for p in &self.pilasters {
            // A jamb of a doorway built in its room's wall: which way, along
            // its wall, the room lies.
            let r = grid_dir(p.wall.right());
            let room = self.mouths.iter().find_map(|m| {
                let rib = &self.ribs[m.rib];
                let feet = [rib.from, rib.from + grid_dir(rib.across)];
                feet.iter()
                    .any(|&f| (f - p.foot).with_y(0.0).length() < 1e-4)
                    .then(|| (cell_center(m.cell) - p.foot).dot(r).signum())
            });
            add_pilaster(into, p, &style, seed, room);
        }
        for p in &self.posts {
            add_post(into, p, &style);
        }
    }
}

/// A quad that faces `toward`, whichever way its corners wind.
fn face(
    into: &mut QuadBuilder,
    corners: [Vec3; 4],
    uvs: [[f32; 2]; 4],
    shade: [f32; 4],
    toward: Vec3,
) {
    let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    if n.dot(toward) >= 0.0 {
        into.quad_shaded(corners, uvs, shade);
    } else {
        let i = [1, 0, 3, 2];
        into.quad_shaded(
            i.map(|k| corners[k]),
            i.map(|k| uvs[k]),
            i.map(|k| shade[k]),
        );
    }
}

/// A quad that faces `toward`, a colour at each corner.
fn face_rgb(
    into: &mut QuadBuilder,
    corners: [Vec3; 4],
    uvs: [[f32; 2]; 4],
    colors: [Vec3; 4],
    toward: Vec3,
) {
    let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let i = if n.dot(toward) >= 0.0 {
        [0, 1, 2, 3]
    } else {
        [1, 0, 3, 2]
    };
    into.quad_rgba(
        i.map(|k| corners[k]),
        i.map(|k| uvs[k]),
        i.map(|k| colors[k].extend(1.0).to_array()),
    );
}

/// The light on rough rock overhead at its lowest and in its deepest
/// hollows, of what a flat ceiling has there.
const ROUGH_LIPS: [f32; 2] = [1.35, 0.86];

/// How the bays' own faces are baked: a rib's underside (darker than the
/// open ceiling behind it), the lower edge of its faces (a light line: it
/// catches what light there is) and where they meet the ceiling; a
/// pilaster's foot, shaft and top (its lit front), and its sides against
/// its front (its dark ones).
const RIB_UNDER: f32 = 0.32;
const RIB_EDGE: f32 = 0.95;
const RIB_TOP: f32 = 0.3;
/// A rib's face is its edge's light this far up from the edge, then falls
/// away to where it meets the ceiling.
const RIB_EDGE_BAND: f32 = 0.03;
/// Where a bay of vault is cut on its way in from an edge to its crown, and
/// its four webs, as the way out to the web's edge and the way along it.
const VAULT_CUTS: [f32; 6] = [0.0, 0.06, 0.14, 0.24, 0.36, 0.5];
const VAULT_WEBS: [[Vec3; 2]; 4] = [
    [Vec3::X, Vec3::Z],
    [Vec3::NEG_X, Vec3::Z],
    [Vec3::Z, Vec3::X],
    [Vec3::NEG_Z, Vec3::X],
];
/// How far the facets of rough rock overhead are turned back to straight down
/// in a light (1: lit as a flat ceiling is).
const ROUGH_TURN: f32 = 0.88;
/// The same for the webs of a built vault (a curve, laid in strips), and for
/// its ribs, so that a rib is lit stone before its web, never a black line.
const WEB_TURN: f32 = 0.4;
const RIB_TURN: f32 = 0.75;

/// Turn the normals of `b`'s last quad this far back to straight down.
fn turned_down(b: &mut QuadBuilder, k: f32) {
    for n in b.normals.iter_mut().rev().take(4) {
        *n = Vec3::from(*n).lerp(Vec3::NEG_Y, k).normalize().to_array();
    }
}
/// The light on a vault rib's foot and its flanks, against the web's.
const VAULT_RIB: [f32; 2] = [1.35, 1.0];
const SHAFT: [f32; 4] = [0.4, 0.75, 0.75, 0.5];
const INNER_FACE: f32 = 0.55;

/// Build a rib. `room`: it frames a corridor's mouth built in its room's
/// wall (`Mouth`), the room lying this way along its normal (1 or -1): its
/// face on that side stands `LAP` past the room wall's face, and is only
/// the ring of its head (`RING` deep, with its top back to the wall); over
/// the ring the room's wall runs on (`Shade::door_head`).
fn add_rib(
    into: &mut QuadBuilder,
    rib: &Rib,
    style: &Style,
    seed: u64,
    room: Option<f32>,
    theme: Option<Theme>,
) {
    let pts = rib.profile(style, seed);
    let (a, n) = (grid_dir(rib.across), rib.normal());
    let t = rib.thick(style) * 0.5;
    let at = |s: f32, y: f32, w: f32| rib.from + a * s + n * w + Vec3::Y * y;
    let uv = |along: f32, across: f32| style.surface.uv(along, across);
    // Where its two faces stand, across its normal.
    let near = style.frame_inset() + LAP;
    let (lo, hi) = match room {
        Some(k) if k < 0.0 => (-near, t),
        Some(_) => (-t, near),
        None => (-t, t),
    };
    for pair in pts.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        face(
            into,
            [
                at(p.x, p.y, lo),
                at(q.x, q.y, lo),
                at(q.x, q.y, hi),
                at(p.x, p.y, hi),
            ],
            [
                uv(p.x, 0.0),
                uv(q.x, 0.0),
                uv(q.x, hi - lo),
                uv(p.x, hi - lo),
            ],
            [style.rib_soffit; 4],
            Vec3::NEG_Y,
        );
        for side in [-1.0, 1.0] {
            let h = WALL_HEIGHT;
            let w = if side < 0.0 { lo } else { hi };
            if room == Some(side) {
                // The ring of the doorway's head. (Its top, a `LAP` deep
                // back to the room wall's face, looks up and toward the
                // corridor's wall: never seen from the floor, so not built.)
                let top = |y: f32| ring_top(theme, y);
                let (pt, qt) = (top(p.y), top(q.y));
                let band = RIB_EDGE * 0.8;
                face(
                    into,
                    [
                        at(p.x, p.y, w),
                        at(q.x, q.y, w),
                        at(q.x, qt, w),
                        at(p.x, pt, w),
                    ],
                    [
                        uv(p.x, h - p.y),
                        uv(q.x, h - q.y),
                        uv(q.x, h - qt),
                        uv(p.x, h - pt),
                    ],
                    [RIB_EDGE, RIB_EDGE, band, band],
                    n * side,
                );
                continue;
            }
            // The edge's light band, then the rest of the face up to the
            // ceiling.
            let top_of_band = |y: f32| y + RIB_EDGE_BAND.min((h - y) * 0.5);
            let (pb, qb) = (top_of_band(p.y), top_of_band(q.y));
            let band = RIB_EDGE * 0.8;
            face(
                into,
                [
                    at(p.x, p.y, w),
                    at(q.x, q.y, w),
                    at(q.x, qb, w),
                    at(p.x, pb, w),
                ],
                [
                    uv(p.x, h - p.y),
                    uv(q.x, h - q.y),
                    uv(q.x, h - qb),
                    uv(p.x, h - pb),
                ],
                [RIB_EDGE, RIB_EDGE, band, band],
                n * side,
            );
            face(
                into,
                [at(p.x, pb, w), at(q.x, qb, w), at(q.x, h, w), at(p.x, h, w)],
                [uv(p.x, h - pb), uv(q.x, h - qb), uv(q.x, 0.0), uv(p.x, 0.0)],
                [band, band, RIB_TOP, RIB_TOP],
                n * side,
            );
        }
    }
    let ends = [
        (0.0, 1.0, pts[0].y),
        (rib.span as f32, -1.0, pts[pts.len() - 1].y),
    ];
    for (s, inward, under) in ends {
        let wall = rib.from + a * s;
        match (style.form, rib.weight) {
            // A knee brace from the post up to the joist: its head is cut
            // to the rise of the joist's underside.
            (Form::Timber, Weight::Corridor | Weight::Doorway) => {
                // As stout as the post it rises from (a judge read thinner
                // ones as struts tacked on).
                let (w, proud) = (0.055, style.proud[0]);
                let joist = |d: f32| height_at(&pts, if inward > 0.0 { d } else { s - d });
                let (head, heel) = (WALL_REACH - 0.01, WALL_REACH - 0.11);
                let brace = [
                    (proud, under - 0.27),
                    (head, joist(head)),
                    (heel, joist(heel)),
                    (proud, under - 0.08),
                ]
                .map(|(d, y)| (wall + a * inward * d + Vec3::Y * y, d));
                let [low, high, ..] = brace;
                face(
                    into,
                    [low.0 - n * w, high.0 - n * w, high.0 + n * w, low.0 + n * w],
                    [uv(0.0, 0.0), uv(0.2, 0.0), uv(0.2, 0.05), uv(0.0, 0.05)],
                    [RIB_UNDER; 4],
                    Vec3::NEG_Y,
                );
                for side in [-1.0, 1.0] {
                    face(
                        into,
                        brace.map(|(p, _)| p + n * side * w),
                        brace.map(|(p, d)| uv(p.y, d)),
                        [0.85, 0.85, 0.6, 0.6],
                        n * side,
                    );
                }
            }
            // A corbel under the end of a room's beam: a block under the
            // joist's deep end, one more step under the lintel's three.
            (Form::Timber | Form::Lintel, Weight::Room) => {
                let (proud, tall) = if style.form == Form::Timber {
                    (0.08, 0.09)
                } else {
                    (0.04, 0.07)
                };
                add_block(
                    into,
                    style.surface,
                    wall,
                    (a * -inward, n),
                    (t, proud),
                    [under - tall, under],
                    [0.85, INNER_FACE, 0.35],
                );
            }
            _ => {}
        }
    }
}

/// A block against a wall: its middle on the wall's plane at `mid`, the
/// wall lying along `f` and running along `r`; `half` wide each way and
/// `proud` of the wall, between two heights. Baked `[front, sides,
/// underside]`. Its top is never seen from the floor.
fn add_block(
    into: &mut QuadBuilder,
    surface: Surface,
    mid: Vec3,
    (f, r): (Vec3, Vec3),
    (half, proud): (f32, f32),
    span: [f32; 2],
    [front, sides, under]: [f32; 3],
) {
    let at = |along: f32, out: f32, y: f32| mid + r * along - f * out + Vec3::Y * y;
    let uv = |along: f32, across: f32| surface.uv(along, across);
    let [y0, y1] = span;
    face(
        into,
        [
            at(-half, proud, y0),
            at(half, proud, y0),
            at(half, proud, y1),
            at(-half, proud, y1),
        ],
        [
            uv(y0, 0.0),
            uv(y0, 2.0 * half),
            uv(y1, 2.0 * half),
            uv(y1, 0.0),
        ],
        [front; 4],
        -f,
    );
    for side in [-1.0, 1.0] {
        face(
            into,
            [
                at(side * half, 0.0, y0),
                at(side * half, proud, y0),
                at(side * half, proud, y1),
                at(side * half, 0.0, y1),
            ],
            [uv(y0, 0.0), uv(y0, proud), uv(y1, proud), uv(y1, 0.0)],
            [sides; 4],
            r * side,
        );
    }
    face(
        into,
        [
            at(-half, 0.0, y0),
            at(half, 0.0, y0),
            at(half, proud, y0),
            at(-half, proud, y0),
        ],
        [
            uv(0.0, 0.0),
            uv(2.0 * half, 0.0),
            uv(2.0 * half, proud),
            uv(0.0, proud),
        ],
        [under; 4],
        Vec3::NEG_Y,
    );
}

fn add_pilaster(into: &mut QuadBuilder, p: &Pilaster, style: &Style, seed: u64, room: Option<f32>) {
    let (f, r) = (grid_dir(p.wall), grid_dir(p.wall.right()));
    let cell = GridPos::new(p.foot.x.floor() as i32, p.foot.z.floor() as i32);
    // Rough rock is never the same lump twice, nor is a column of basalt
    // (but for a basalt doorway's jambs, which keep their breadth so they
    // lap its room's wall and stand no further into the room).
    let lump = if style.form == Form::Rough || (style.form == Form::Columnar && room.is_none()) {
        1.0 + LUMP * (roll(seed, cell, SALT_FORM + 3 + p.wall as u64) * 2.0 - 1.0)
    } else {
        1.0
    };
    let h = p.height;
    let at_height = |y: f32| {
        let k = y / h;
        (
            (style.proud[0] + (style.proud[1] - style.proud[0]) * k) * lump,
            (style.half[0] + (style.half[1] - style.half[0]) * k) * lump,
        )
    };
    let at = |along: f32, out: f32, y: f32| p.foot + r * along - f * out + Vec3::Y * y;
    let uv = |along: f32, across: f32| style.surface.uv(along, across);
    let rows = [0.0, 0.1, h - 0.08, h];
    for (i, pair) in rows.windows(2).enumerate() {
        let (y0, y1) = (pair[0], pair[1]);
        let ((p0, w0), (p1, w1)) = (at_height(y0), at_height(y1));
        let (s0, s1) = (SHAFT[i], SHAFT[i + 1]);
        face(
            into,
            [
                at(-w0, p0, y0),
                at(w0, p0, y0),
                at(w1, p1, y1),
                at(-w1, p1, y1),
            ],
            [uv(y0, 0.0), uv(y0, 2.0 * w0), uv(y1, 2.0 * w1), uv(y1, 0.0)],
            [s0, s0, s1, s1],
            -f,
        );
        for side in [-1.0, 1.0] {
            face(
                into,
                [
                    at(side * w0, 0.0, y0),
                    at(side * w0, p0, y0),
                    at(side * w1, p1, y1),
                    at(side * w1, 0.0, y1),
                ],
                [uv(y0, 0.0), uv(y0, p0), uv(y1, p1), uv(y1, 0.0)],
                [s0, s0, s1, s1].map(|s| s * INNER_FACE),
                r * side,
            );
        }
    }
    if style.capital {
        // A doorway's jamb (`room`: the way along its wall the room lies)
        // keeps its capital flush with its face toward the room, in line
        // with the ring over it: lapping further, its dark underside and
        // end stood out over the room's wall as a notch beside the jamb.
        let (proud, half) = at_height(h);
        let (mid, half) = match room {
            Some(s) => (p.foot - r * s * CAPITAL * 0.5, half + CAPITAL * 0.5),
            None => (p.foot, half + CAPITAL),
        };
        add_block(
            into,
            style.surface,
            mid,
            (f, r),
            (half, proud + CAPITAL),
            [h - 0.045, h],
            [0.9, 0.5, 0.25],
        );
    }
}

fn add_post(into: &mut QuadBuilder, post: &Post, style: &Style) {
    let (f1, f2) = (grid_dir(post.dir), grid_dir(post.dir.right()));
    let c = post.corner();
    let uv = |along: f32, across: f32| style.surface.uv(along, across);
    let size = |y: f32| style.post * (1.0 + (style.post_taper - 1.0) * y / WALL_HEIGHT);
    let rows = [0.0, 0.1, 0.86, WALL_HEIGHT];
    for (i, pair) in rows.windows(2).enumerate() {
        let (y0, y1) = (pair[0], pair[1]);
        let (q0, q1) = (size(y0), size(y1));
        let (s0, s1) = (SHAFT[i], SHAFT[i + 1]);
        // Two faces: each stands off one wall and runs out from the other;
        // one is its lit face, the other its dark one.
        for (off, run, k) in [(f1, f2, 1.0), (f2, f1, INNER_FACE)] {
            let at = |q: f32, along: f32, y: f32| c - off * q - run * along + Vec3::Y * y;
            face(
                into,
                [
                    at(q0, 0.0, y0),
                    at(q0, q0, y0),
                    at(q1, q1, y1),
                    at(q1, 0.0, y1),
                ],
                [uv(y0, 0.0), uv(y0, q0), uv(y1, q1), uv(y1, 0.0)],
                [s0, s0, s1, s1].map(|s| s * k),
                -off,
            );
        }
    }
}

/// The builders a recess is cut into: its wall's own surface, and the two
/// unlit ones a glow shows by (plain light added over the stone behind it,
/// in the colours of its mesh: the cold and the warm glows; a vent's rock:
/// the embers).
pub(crate) struct RecessInto<'a> {
    pub wall: &'a mut QuadBuilder,
    pub glow: &'a mut QuadBuilder,
    pub ember: &'a mut QuadBuilder,
}

/// The builders a recessed panel is cut into: its wall's own surface (its
/// reveal) and its carving's (its back).
pub(crate) struct PanelInto<'a> {
    pub wall: &'a mut QuadBuilder,
    pub back: &'a mut QuadBuilder,
}

/// How the baked light falls inside a recess: its jambs and sill from the
/// wall's face to the back, its head, its back, and its bars.
const JAMB: [f32; 2] = [0.5, 0.2];
const SILL: [f32; 2] = [0.62, 0.3];
const HEAD: [f32; 2] = [0.28, 0.14];
const BACK: f32 = 0.2;
const BAR: f32 = 0.1;
/// A grate's bars: this wide, set this far into the opening.
const BAR_WIDTH: f32 = 0.028;
const BAR_SET: f32 = 0.03;
/// A cold glow, at its foot and its top (linear light, unlit): the night
/// beyond the bars, darkest low down. A warm one: a lamp on the sill, its
/// light dying upward. An ember glow's strength against a vent's rock:
/// hottest deep at its foot.
const COLD_GLOW: [[f32; 3]; 2] = [[0.004, 0.007, 0.016], [0.04, 0.075, 0.16]];
const WARM_GLOW: [[f32; 3]; 2] = [[0.42, 0.15, 0.025], [0.035, 0.01, 0.002]];
const EMBER_GLOW: [f32; 2] = [1.6, 0.5];
/// How far a glow's spill reaches over its wall (from the recess's edge)
/// and out across the floor at its foot, and how much of it the inside of
/// the recess takes, from the wall's face to the back.
const SPILL_REACH: f32 = 0.28;
const SPILL_FLOOR: f32 = 0.6;
const SPILL_INSIDE: [f32; 2] = [0.9, 2.2];
/// A warm or an ember glow lights the stone round it in two steps, no
/// ramp: out to the first of these from its opening (on its wall, and out
/// across the floor at its foot from the wall) at the first share of its
/// spill, out to the second at the second share; nothing beyond. The steps
/// meet on cuts of their own, each piece of stone flat in its step.
const SPILL_STEPS: [f32; 2] = [0.08, 0.2];
const SPILL_FLOOR_STEPS: [f32; 2] = [0.12, 0.3];
const SPILL_SHARES: [f32; 2] = [1.0, 0.5];
/// The inside of a recess a candle stub burns in: how much of its plain
/// shade the stone keeps (and its hue: the place's cold), the candle's
/// light on it, and how much of that
/// reaches the stone at the wall's face and at the back.
const CANDLE_SHADE: [f32; 3] = [0.3, 0.33, 0.5];
const CANDLE_LIGHT: [f32; 3] = [1.0, 0.56, 0.2];
const CANDLE_INSIDE: [f32; 2] = [0.4, 1.8];
/// No baked colour is lighter than this.
pub(crate) const BAKE_MOST: f32 = 2.0;

/// Stone (or iron) that shows by candlelight (the surface `level.rs` gives
/// a candle-lit recess, a candle ring's coffer and its iron): `shade` of
/// its plain shade (and its hue: the place's cold) and `k` of the candles'
/// light over it.
pub(crate) fn candlelight(shade: f32, k: f32) -> Vec3 {
    (Vec3::from(CANDLE_SHADE) * shade + Vec3::from(CANDLE_LIGHT) * k).min(Vec3::splat(BAKE_MOST))
}

/// Build the inside of `recess` (the hole in its wall's face is left by
/// [`Shade::wall`]): jambs, sill, head and back, darker the deeper; a
/// grate's bars; a glow at the back.
pub(crate) fn add_recess(into: RecessInto, recess: &Recess) {
    let (f, r) = (grid_dir(recess.dir), grid_dir(recess.dir.right()));
    let mid = cell_center(recess.cell) + f * 0.5;
    let at = |along: f32, deep: f32, y: f32| mid + r * along + f * deep + Vec3::Y * y;
    let (w, y0, y1, d) = (recess.half, recess.sill, recess.head, recess.depth);
    // The wall's own texture runs on into it.
    let uv = |along: f32, y: f32| [along + 0.5, 1.0 - y];
    // Dark stone, darker the deeper; where something glows at the back,
    // the inside takes its light instead, most at the back and (as the
    // glow itself) at its brighter end.
    let spill = recess.glow.spill();
    let (low, high) = match recess.glow {
        Glow::None => (0.0, 0.0),
        Glow::Cold => (0.35, 1.0),
        Glow::Ember | Glow::Warm => (1.0, 0.3),
        Glow::Candle => (1.0, 0.45),
    };
    let lit = |shade: f32, deep: bool, k: f32| {
        if recess.glow == Glow::Candle {
            // Its stone shows by the candle's own light as well as the
            // place's (`level.rs` gives these faces a surface that does):
            // dark stone, and the flame's colour over it, most at the
            // back and low down, where the candle stands.
            let near = CANDLE_INSIDE[usize::from(deep)] * k;
            return (Vec3::from(CANDLE_SHADE) * shade + Vec3::from(CANDLE_LIGHT) * near)
                .min(Vec3::splat(BAKE_MOST));
        }
        let inside = SPILL_INSIDE[usize::from(deep)] * k;
        let base = if recess.glow == Glow::None {
            shade
        } else if deep {
            // Light from behind: the back of a jamb is no darker than its
            // front.
            shade.max(JAMB[0] * 0.8).max(BACK * 2.0)
        } else {
            shade
        };
        (Vec3::splat(base) * (Vec3::ONE + spill * inside)).min(Vec3::splat(BAKE_MOST))
    };
    for side in [-1.0, 1.0] {
        let x = side * w;
        face_rgb(
            into.wall,
            [at(x, 0.0, y0), at(x, d, y0), at(x, d, y1), at(x, 0.0, y1)],
            [
                uv(x, y0),
                uv(x + side * d, y0),
                uv(x + side * d, y1),
                uv(x, y1),
            ],
            [
                lit(JAMB[0], false, low),
                lit(JAMB[1], true, low),
                lit(JAMB[1], true, high),
                lit(JAMB[0], false, high),
            ],
            -r * side,
        );
    }
    for (y, shade, up, k) in [(y0, SILL, 1.0, low), (y1, HEAD, -1.0, high)] {
        face_rgb(
            into.wall,
            [at(-w, 0.0, y), at(w, 0.0, y), at(w, d, y), at(-w, d, y)],
            [uv(-w, y), uv(w, y), uv(w, y + up * d), uv(-w, y + up * d)],
            [
                lit(shade[0], false, k),
                lit(shade[0], false, k),
                lit(shade[1], true, k),
                lit(shade[1], true, k),
            ],
            Vec3::Y * up,
        );
    }
    // The back: stone, which a cold or a warm glow is laid over as light
    // (so its courses show through it).
    face_rgb(
        into.wall,
        [at(-w, d, y0), at(w, d, y0), at(w, d, y1), at(-w, d, y1)],
        [uv(-w, y0), uv(w, y0), uv(w, y1), uv(-w, y1)],
        [
            lit(BACK * 1.3, true, low),
            lit(BACK * 1.3, true, low),
            lit(BACK, true, high),
            lit(BACK, true, high),
        ],
        -f,
    );
    if recess.kind == RecessKind::Grate {
        // Upright bars and one across, dark against whatever is behind.
        let n = (recess.half * 2.0 / 0.1).round() as i32;
        let b = BAR_WIDTH * 0.5;
        let mut bar = |x0: f32, x1: f32, lo: f32, hi: f32| {
            face(
                into.wall,
                [
                    at(x0, BAR_SET, lo),
                    at(x1, BAR_SET, lo),
                    at(x1, BAR_SET, hi),
                    at(x0, BAR_SET, hi),
                ],
                [uv(x0, lo), uv(x1, lo), uv(x1, hi), uv(x0, hi)],
                [BAR; 4],
                -f,
            );
        };
        for i in 1..n {
            let x = -w + 2.0 * w * i as f32 / n as f32;
            bar(x - b, x + b, y0, y1);
        }
        let across = y0 + (y1 - y0) * 0.62;
        bar(-w, w, across - b, across + b);
    }
    let whole = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let (glow, [foot, top], piece) = match recess.glow {
        // A candle's light is on the stone itself.
        Glow::None | Glow::Candle => return,
        Glow::Cold => (into.glow, COLD_GLOW.map(Vec3::from), whole),
        Glow::Warm => (into.glow, WARM_GLOW.map(Vec3::from), whole),
        // A strip of the vent's cracked rock, as wide as the fissure.
        Glow::Ember => (
            into.ember,
            EMBER_GLOW.map(Vec3::splat),
            [[0.26, 0.9], [0.48, 0.9], [0.48, 0.1], [0.26, 0.1]],
        ),
    };
    let deep = d - level::DECAL_OFFSET;
    // Three rows, so a glow dies away from its bright end faster than a
    // straight fade would let it.
    let rows = [0.0, 0.3, 0.7, 1.0];
    for pair in rows.windows(2) {
        let (k0, k1) = (pair[0], pair[1]);
        let y = |k: f32| y0 + (y1 - y0) * k;
        // Eased toward the dark end.
        let color = |k: f32| {
            let (dark, bright, t) = if recess.glow == Glow::Cold {
                (foot, top, k)
            } else {
                (top, foot, 1.0 - k)
            };
            dark.lerp(bright, t * t)
        };
        let v = |k: f32| piece[0][1] + (piece[3][1] - piece[0][1]) * k;
        face_rgb(
            glow,
            [
                at(-w, deep, y(k0)),
                at(w, deep, y(k0)),
                at(w, deep, y(k1)),
                at(-w, deep, y(k1)),
            ],
            [
                [piece[0][0], v(k0)],
                [piece[1][0], v(k0)],
                [piece[1][0], v(k1)],
                [piece[0][0], v(k1)],
            ],
            [color(k0), color(k0), color(k1), color(k1)],
            -f,
        );
    }
}

/// Where the cuts fall across a floor or ceiling cell, and up a wall.
const CELL_CUTS: [f32; 7] = [0.0, 0.12, 0.3, 0.5, 0.7, 0.88, 1.0];
const WALL_CUTS_ACROSS: [f32; 4] = [0.0, 0.14, 0.86, 1.0];
const WALL_CUTS_UP: [f32; 6] = [0.0, 0.1, 0.3, 0.7, 0.87, 1.0];
/// Cuts nearer than this merge into one.
const CUT_APART: f32 = 0.03;
/// How dark a floor is right at a wall's foot, and a ceiling at its edge;
/// how far out from the wall that shade reaches; and how much each solid
/// cell round a corner dims the cells that meet there (the broad shade
/// that makes a corridor darker than a room).
const FLOOR_CONTACT: f32 = 0.66;
const CEILING_CONTACT: f32 = 0.5;
const CONTACT_REACH: f32 = 0.3;
const BROAD_SHADE: f32 = 0.1;
/// A ceiling beside a rib (the rib's shade on it: darker than the rib's
/// own underside), and how far that shade reaches from its faces. How
/// light the open ceiling is, is the stage's (`Style::ceiling`).
const UNDER_RIB: f32 = 0.4;
const RIB_REACH: f32 = 0.22;
/// A wall from its foot up: (height, light).
const WALL_UP: [(f32, f32); 6] = [
    (0.0, 0.5),
    (0.1, 0.76),
    (0.3, 0.82),
    (0.7, 0.82),
    (0.87, 0.68),
    (1.0, 0.46),
];
/// A lantern's coffer: how strongly its sides and roof are tinted by the
/// lantern (`Glow::Warm`'s tint, at its strongest), and how far from the
/// flame that reaches. The cage that stands in it: its lid is this thick,
/// its corner posts and the hook it hangs by this wide; how light its
/// posts and the sides of its lid are (one shade: they meet), and the
/// hook, and the lid's underside, right over the flame.
const COFFER_GLOW: f32 = 1.6;
const COFFER_REACH: (f32, f32) = (0.1, 0.75);
/// How far into shade a pooling lantern's coffer falls
/// (`Style::lantern_pool`), its far side most: its cone is turned down.
const COFFER_SHADE: f32 = 0.7;

/// What share of its light a lantern's coffer keeps where its flame's
/// warmth reaches it `near` (1 at the flame, 0 out of reach), the lantern
/// pooling `pooled` of its light on the flags (`Style::lantern_pool`): all
/// of it where it pools none, as every lantern but the catacombs' does.
fn coffer_pocket(pooled: f32, near: f32) -> f32 {
    1.0 - COFFER_SHADE * pooled.clamp(0.0, 1.0) * (1.0 - 0.5 * near.clamp(0.0, 1.0))
}
/// A candle ring's flames burn about this high, up in the mouth of its
/// coffer, in its first band of light (`RING_BANDS`).
const RING_FLAMES: f32 = 1.05;
/// A candle ring's coffer is of the wall's own stone, lit as the walls
/// and the vault round it are (the ring's light burns under it), and over
/// that the light of its candles, which burn in its mouth, laid in flat
/// bands up from there to the roof (top of the band, its colour): cream
/// where the flames burn, ochre, then the place's violet, each about two
/// steps of its light (`Style`'s, three to a halving) under the one below.
/// A side's ends, beyond this far from its middle, are a step under its
/// middle (further from the flames); the roof is the top band's, and over
/// the ring itself, sooted, two steps under that.
const RING_BANDS: [(f32, [f32; 3]); 4] = [
    (RING_FLAMES + 0.02, [1.25, 1.12, 0.92]),
    (1.15, [0.9, 0.73, 0.55]),
    (1.23, [0.6, 0.5, 0.47]),
    (rig::at::RING_ROOF, [0.4, 0.35, 0.41]),
];
const RING_SIDE_MIDDLE: f32 = 0.2;
const RING_STEP: f32 = 0.79;
const RING_SOOT: f32 = 0.63;
/// The chain a candle ring hangs by: links of iron this tall, overlapping
/// by this much, each this wide and this thick and turned a quarter from
/// the last, so it shows as a chain of beads; dark iron against the lit
/// stone of the coffer, a link seen flat a step lighter than one seen edge
/// on.
const RING_LINK: f32 = 0.05;
const RING_LINK_LAP: f32 = 0.012;
const RING_LINK_WIDE: f32 = 0.034;
const RING_LINK_THIN: f32 = 0.012;
const RING_LINK_SHADE: [f32; 2] = [0.22, 0.15];
const CAGE_LID: f32 = 0.03;
const CAGE_POST: f32 = 0.022;
const CAGE_HOOK: f32 = 0.016;
const CAGE_SHADE: [f32; 2] = [0.45, 0.3];
const CAGE_UNDER_LID: Vec3 = Vec3::new(1.7, 1.25, 0.7);
/// A wall right in an inside corner, behind a pilaster, and at an outside
/// corner (an edge that catches the light); how far each reaches.
const IN_CORNER: f32 = 0.52;
const BEHIND_PILASTER: f32 = 0.6;
const LIT_EDGE: f32 = 1.12;
const END_REACH: f32 = 0.14;
/// How much a surface's value and hue wander from one face or cell to the
/// next.
const VALUE_DRIFT: f32 = 0.07;
const HUE_DRIFT: f32 = 0.035;
/// Grime: how dark at the wall's foot, and how high it climbs (least and
/// most).
const GRIME: f32 = 0.45;
const GRIME_TOP: (f32, f32) = (0.12, 0.42);
/// A damp patch: how dark at its heart, and its radius (least and most).
const DAMP_DARK: f32 = 0.6;
const DAMP_RADIUS: (f32, f32) = (0.24, 0.4);
/// A lancet's cold light on the stone round it (a tint over the baked
/// light, at its strongest, `Style::lancet_spill` times), and how far it
/// reaches from the glass.
const LANCET_SPILL: [f32; 3] = [0.34, 0.42, 0.62];
const LANCET_REACH: f32 = 0.3;
/// The night's light round a moon grate reaches this far over the vault
/// from the grate's middle.
const GRATE_SPILL_REACH: f32 = 0.95;

/// The flames on a stage's walls bake their light into the stone and the
/// flags round them (`Style::flame_bake` times; the light of
/// `atmosphere`'s baked-light colour, in each vertex's alpha above 1, which
/// `depth_grade.wgsl` lays on the paint and steps with the rest): this much
/// at a flame's heart, falling to half this far from it and to nothing
/// this far; a surface that faces away from a flame keeps this share of
/// it (the wall it stands on is lit along it). The cuts that give it a
/// shape: either side of a flame, this far.
const FLAME_HEAT: f32 = 10.0;
const FLAME_CORE: f32 = 0.13;
const FLAME_REACH: f32 = 1.0;
const FLAME_ALONG: f32 = 0.55;
const FLAME_CUTS: [f32; 8] = [0.03, 0.07, 0.12, 0.18, 0.25, 0.34, 0.46, 0.62];
/// The fallen keep's flames bake this much further (`Style::flame_reach`):
/// a torch lights the whole bay of slate it hangs in and fades into the
/// next, never a lit panel with black either side.
const KEEP_FLAME_REACH: f32 = 2.0;
/// The most light a vertex is baked with.
const FLAME_MOST: f32 = 12.0;
/// A wall torch's share of a brazier's baked heat (`Style::fires`).
const FIRE_TORCH: f32 = 1.0;
/// The heat the stubs in an offering niche bake round its mouth, where a
/// place bakes its fires (`Style::fires`).
const OFFERING_HEAT: f32 = 1.8;
/// ...and round a shrine's, more of them burning; its pool on the flags
/// before it is this share of a brazier's (`Style::pool`).
const SHRINE_HEAT: f32 = 9.0;
const SHRINE_POOL: f32 = 0.8;
/// A brazier's pool on the flags (`Style::pool`): this much light at its
/// heart, half of it this far off, and none past `POOL_REACH` (in cells).
const TOMBS_POOL: f32 = 3.0;
const CATACOMBS_POOL: f32 = 2.4;
/// The catacombs' tunnels are cut through the rock, not built: no rib of
/// rock stands across them between their mouths (a run is never this
/// long), and their rooms carry no beams. Only the mouths are framed.
const CATACOMBS_NO_RIBS: i32 = 1000;
/// The Ember deep's vents lay a pool on the plates round them as a
/// brazier does (`Style::pool`), a little weaker: the light rises from
/// below and falls away into black rock.
const EMBER_POOL: f32 = 3.0;
/// How much of a torch's light a lantern that pools (`Style::lantern_pool`)
/// bakes into the rock round it.
const LANTERN_BAKE: f32 = 2.0;
/// How far over a lava vent its heat is baked from (`Style::fires`): low,
/// and clear of the wall torches' own cuts (a torch's furthest lands at
/// 0.154, which a vent's at 0.124 nearly met: two faces side by side then
/// cut a hair apart).
const VENT_HEAT_ABOVE: f32 = 0.1;
/// A seam of lava's heat (`Style::seam_heat`): baked from this far out of
/// its wall and this high over the floor (low: its lava burns hottest at
/// its foot), and the share of a brazier's pool it lays before it, from
/// this far out. Enough to light the columns either side of it in steps,
/// not so much that the rock round it turns one warm field.
const SEAM_HEAT: f32 = 1.6;
const SEAM_POOL: f32 = 1.0;
const SEAM_OUT: f32 = 0.14;
const SEAM_UP: f32 = 0.16;
const SEAM_POOL_OUT: f32 = 0.3;
const POOL_HALF: f32 = 1.0;
const POOL_REACH: f32 = 2.6;

/// The foot of the seam of lava in the wall of `p` toward `dir` (the
/// middle of its face, where `tools/make_ember_stage.py` draws its
/// `SEAM`), `out` off the wall.
fn seam_foot(p: GridPos, dir: Facing, out: f32) -> Vec3 {
    cell_center(p) + grid_dir(dir) * (0.5 - out)
}

/// A brazier's pool `d` from it, as a share of its heart's light
/// (`Style::pool`): half of it `POOL_HALF` off, nothing past `POOL_REACH`.
fn pool_at(d: f32) -> f32 {
    let k = POOL_HALF * POOL_HALF;
    k / (d * d + k) * (1.0 - smoothstep(POOL_REACH * 0.5, POOL_REACH, d))
}

/// How wide the coffer over a cell is, by what hangs in it (none: no
/// coffer, and no width).
fn coffer_width(kind: Option<Kind>) -> f32 {
    match kind {
        Some(Kind::CeilingLantern) => rig::at::LANTERN_COFFER,
        Some(Kind::CandleRing) => rig::at::RING_COFFER,
        _ => 0.0,
    }
}

/// Soot above a flame: all the way up from `from`, within `radius` across
/// the ground of `at`.
struct Soot {
    at: Vec3,
    from: f32,
    radius: f32,
    dark: f32,
}

/// The baked light of a stage floor: every vertex of its floor, ceiling and
/// walls asks it how dark it is and what it leans toward.
pub(crate) struct Shade<'a> {
    map: &'a Map,
    bays: &'a Bays,
    seed: u64,
    style: Style,
    soot: Vec<Soot>,
    /// The damp patches: (middle, radius).
    damp: Vec<(Vec3, f32)>,
    /// The cells a lantern or a candle ring hangs in, and which: their
    /// ceilings are coffered.
    coffers: Vec<(GridPos, Kind)>,
    /// The walls a lancet is set in (where the stage bakes their light on
    /// the stone round them, `Style::lancet_spill`).
    lancets: Vec<(GridPos, Facing)>,
    /// The cells a moon grate is set in the ceiling of (where the stage bakes
    /// the night's light on the vault round it, `Style::grate_spill`).
    grates: Vec<GridPos>,
    /// The cells whose ceilings are flat whatever the stage's vault: a
    /// grate is set in them.
    flat: Vec<GridPos>,
    /// The flames on its walls whose light it bakes (`Style::flame_bake`):
    /// the rig's candelabra and the votives, each the heart of its middle
    /// flame, and the candles in the arcades' niches; each with its share
    /// of `FLAME_HEAT`.
    flames: Vec<(Vec3, f32)>,
    /// Where its braziers stand, for their pools on the flags
    /// (`Style::pool`), and its shrines, each with its share of a pool.
    pools: Vec<(Vec3, f32)>,
    /// The walls a window is set into (a stage that `integrates`: its
    /// glass lies back in a reveal; elsewhere it is laid on the wall).
    windows: Vec<(GridPos, Facing)>,
    /// Whether a warm or an ember glow lights the stone round it in steps
    /// (a stage that `integrates`); elsewhere its light fades smoothly.
    stepped: bool,
    /// The doorways built in their rooms' walls (`Bays::mouths`), as the
    /// walls round them read them.
    doors: Vec<Door>,
}

/// A doorway built in its room's wall, as that wall's light reads it: the
/// face it is in (the room's cell, toward the corridor; `left` its left end
/// on the floor, `r` along it), and the head of its opening there, as (u
/// across the face, y up it): the top of its ring, from one jamb to the
/// other. Its jambs stand straight up from the floor at u 0 and 1.
struct Door {
    cell: GridPos,
    dir: Facing,
    left: Vec3,
    r: Vec3,
    head: Vec<Vec2>,
    /// How far it darkens the wall beside its jambs: `DOOR_RING_REACH`,
    /// but in the catacombs (another job's place, kept as it was), as far
    /// as a pilaster does (`END_REACH`).
    jamb_reach: f32,
}

/// How far a doorway's frame darkens the wall round it, beside its jambs
/// and over the ring of its head alike: a hand's breadth, since it stands
/// no more than `LAP` proud of the wall (a pilaster's reach, `END_REACH`,
/// beside the jambs darkened the end of whatever band the wall carries
/// there, a tombs frieze, and where it gave way to the ring's narrower
/// shade the corner read as a dark notch).
const DOOR_RING_REACH: f32 = 0.04;

impl Door {
    /// How the wall at (`u`, `y`) in its plane is darkened by the frame:
    /// as one outline, its jambs and the ring of its head, the same reach
    /// all round.
    fn shade(&self, u: f32, y: f32) -> f32 {
        let at = Vec2::new(u, y);
        let to_segment = |a: Vec2, b: Vec2| {
            let ab = b - a;
            let t = ((at - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (at - (a + ab * t)).length()
        };
        let (first, last) = (self.head[0], self.head[self.head.len() - 1]);
        let jambs = to_segment(Vec2::new(first.x, 0.0), first)
            .min(to_segment(Vec2::new(last.x, 0.0), last));
        let ring = self
            .head
            .windows(2)
            .map(|w| to_segment(w[0], w[1]))
            .fold(f32::MAX, f32::min);
        let k =
            |d: f32, reach: f32| 1.0 + (BEHIND_PILASTER - 1.0) * (1.0 - smoothstep(0.0, reach, d));
        k(jambs, self.jamb_reach).min(k(ring, DOOR_RING_REACH))
    }
}

/// A window set into its wall: how far its glass lies behind the wall's
/// face, and how the baked light falls on its reveal, from the wall's face
/// to the glass (before the cold light tints it).
pub(crate) const WINDOW_DEPTH: f32 = 0.06;
const WINDOW_REVEAL: [f32; 2] = [0.6, 0.35];

/// How the baked light falls across one wall face, as [`Shade::wall`]
/// bakes it: for whatever else is built on or in that face (its trims, a
/// panel's reveal, vines) to take the very same light.
pub(crate) struct WallBake<'s, 'a> {
    shade: &'s Shade<'a>,
    cell: GridPos,
    dir: Facing,
    left: Vec3,
    r: Vec3,
    ends: [End; 2],
    /// What is set into it, and what glows there.
    hole: Option<Hole>,
    glow: Glow,
    /// Its own value, hue and grime, and its neighbours' along the wall
    /// (between their middles they blend).
    faces: [(Vec3, bool); 3],
    /// A flush panel: its ends and its foot and head shaded as joints.
    flush: bool,
    /// A lancet in it, whose cold light the stage bakes on the stone round
    /// it (`Style::lancet_spill`): its glass, as (half its width, its foot,
    /// its head).
    lancet: Option<(f32, f32, f32)>,
}

impl WallBake<'_, '_> {
    /// The light at `u` across the face (0 at its left end, as seen from
    /// its cell) and `y` up it: dark at its foot and under the ceiling, in
    /// inside corners and behind pilasters, bright at an outside corner,
    /// sooted over a flame, grimed low if it is one of the grimy ones, of
    /// its own value and hue, and tinted by a glow set into it. (Where the
    /// stage lights stone in steps, a warm or an ember glow does so in
    /// [`stepped`](Self::stepped) instead.)
    pub(crate) fn light(&self, u: f32, y: f32) -> Vec3 {
        self.light_of(u, y, false)
    }

    /// The light at (u, y) as [`light`](Self::light) has it, but `kept`:
    /// as stone that someone keeps, free of the place's decay (no soot
    /// over a flame, no grime low down). An arch's members are kept so.
    pub(crate) fn light_of(&self, u: f32, y: f32, kept: bool) -> Vec3 {
        let shade = self.shade;
        let (f, r) = (grid_dir(self.dir), self.r);
        let q = self.left + r * u + Vec3::Y * y;
        let up = WALL_UP
            .windows(2)
            .find(|w| y <= w[1].0)
            .map_or(WALL_UP[5].1, |w| {
                w[0].1 + (w[1].1 - w[0].1) * (y - w[0].0) / (w[1].0 - w[0].0)
            });
        let end = |d: f32, end: End| {
            let k = 1.0 - smoothstep(0.0, END_REACH, d);
            match end {
                End::Corner => 1.0 + (IN_CORNER - 1.0) * k,
                End::Edge => 1.0 + (LIT_EDGE - 1.0) * k,
                End::Flush => 1.0,
            }
        };
        let pilaster = shade
            .bays
            .pilasters
            .iter()
            .filter(|x| x.wall == self.dir && (x.foot - q).dot(f).abs() < 0.01)
            .map(|x| ((x.foot - q).dot(r).abs() - shade.style.half[0]).max(0.0))
            .fold(f32::MAX, f32::min);
        let behind = 1.0 + (BEHIND_PILASTER - 1.0) * (1.0 - smoothstep(0.0, END_REACH, pilaster));
        // A member standing proud round a hole shades the wall beside it.
        // (Nothing at the wall's own ends, so it meets its neighbours.)
        let ends = smoothstep(0.0, 0.1, u.min(1.0 - u));
        let contact = self.hole.filter(|h| h.contact).map_or(1.0, |h| {
            let side = ((u - 0.5).abs() - h.half).max(0.0);
            let d = match h.arch {
                // Round an arch's head: from its curve.
                Some(spring) if y > spring => {
                    (Vec2::new(u - 0.5, y - spring).length() - h.half).max(0.0)
                }
                Some(_) => side,
                None => {
                    let above = (y - h.head).max(0.0);
                    if y <= h.head { side } else { side.max(above) }
                }
            };
            1.0 + (BEHIND_PILASTER - 1.0) * (1.0 - smoothstep(0.0, END_REACH, d)) * ends
        });
        let [before, mine, after] = self.faces;
        let (a, b, k) = if u < 0.5 {
            (before, mine, u + 0.5)
        } else {
            (mine, after, u - 0.5)
        };
        let grime = f32::from(a.1) + (f32::from(b.1) - f32::from(a.1)) * k;
        let drift = a.0.lerp(b.0, k);
        // Grime climbs to a different height at every cut.
        let cut = GridPos::new((q.x * 50.0).round() as i32, (q.z * 50.0).round() as i32);
        let top = GRIME_TOP.0
            + (GRIME_TOP.1 - GRIME_TOP.0)
                * roll(shade.seed, cut, SALT_GRIME_EDGE + self.dir as u64);
        let grimed = if kept {
            0.0
        } else {
            grime * (1.0 - smoothstep(0.0, top, y))
        };
        let tint = Vec3::ONE.lerp(Vec3::from(shade.style.grime.1) * GRIME, grimed);
        let light = up
            * end(u, self.ends[0])
            * end(1.0 - u, self.ends[1])
            * behind
            * contact
            * shade.door_shade(q, self.dir)
            * if kept { 1.0 } else { shade.sooted(q) };
        // A glow in this wall lights the stone round it (nothing at the
        // wall's own ends, so it meets its neighbours), fading smoothly: a
        // cold one brightest at its top, the others low down. Where the
        // stage lights stone in steps, a warm or an ember one is left to
        // `stepped`.
        let smooth = match self.glow {
            Glow::None => false,
            Glow::Cold | Glow::Candle => true,
            Glow::Warm | Glow::Ember => !shade.stepped,
        };
        let spill = match self.hole.filter(|_| smooth) {
            Some(x) => {
                let reach = SPILL_REACH.min(0.5 - x.half);
                let across = ((u - 0.5).abs() - x.half).max(0.0) / reach;
                let below = (x.sill - y).max(0.0) / SPILL_REACH;
                let above = (y - x.head).max(0.0) / SPILL_REACH;
                let d = Vec2::new(across, below.max(above)).length();
                let k = match self.glow {
                    Glow::Cold => 0.5 + 0.5 * smoothstep(x.sill, x.head, y),
                    _ => 1.0 - 0.6 * smoothstep(x.sill, x.head, y),
                };
                self.glow.spill() * k * (1.0 - smoothstep(0.0, 1.0, d))
            }
            None => Vec3::ZERO,
        };
        // The cold light of a lancet on the stone round it, strongest
        // about its head (nothing at the wall's own ends, so it meets its
        // neighbours).
        let spill = spill
            + self.lancet.map_or(Vec3::ZERO, |(half, foot, head)| {
                let across = ((u - 0.5).abs() - half).max(0.0) / LANCET_REACH.min(0.5 - half);
                let below = (foot - y).max(0.0) / LANCET_REACH;
                let above = (y - head).max(0.0) / LANCET_REACH;
                let d = Vec2::new(across, below.max(above)).length();
                let k = 0.55 + 0.45 * smoothstep(foot, head, y);
                Vec3::from(LANCET_SPILL)
                    * shade.style.lancet_spill
                    * k
                    * (1.0 - smoothstep(0.0, 1.0, d))
            });
        (drift * tint * light * (Vec3::ONE + spill)).min(Vec3::splat(BAKE_MOST))
    }

    /// The opening whose warm or ember glow lights this face in steps, where
    /// the stage lights stone so.
    fn steps(&self) -> Option<Hole> {
        let warm = matches!(self.glow, Glow::Warm | Glow::Ember);
        self.hole.filter(|_| warm && self.shade.stepped)
    }

    /// What lights a piece of the face whose middle is at (u, y), on top of
    /// [`light`](Self::light), as a tint (1: nothing): a warm or an ember
    /// glow's spill, where the stage lights stone in steps, in its two
    /// steps round the opening (`SPILL_STEPS`), strongest low down; a flush
    /// panel's shaded foot and head.
    pub(crate) fn stepped(&self, u: f32, y: f32) -> Vec3 {
        let mut tint = Vec3::ONE;
        if self.flush && !(FLUSH_BAND..=1.0 - FLUSH_BAND).contains(&y) {
            tint *= FLUSH_BAND_LIGHT;
        }
        if let Some(x) = self.steps() {
            let across = ((u - 0.5).abs() - x.half).max(0.0);
            let off = across.max((x.sill - y).max(0.0)).max((y - x.head).max(0.0));
            let share = if off < SPILL_STEPS[0] {
                SPILL_SHARES[0]
            } else if off < SPILL_STEPS[1] {
                SPILL_SHARES[1]
            } else {
                0.0
            };
            let k = 1.0 - 0.6 * smoothstep(x.sill, x.head, y);
            tint *= Vec3::ONE + self.glow.spill() * k * share;
        }
        tint
    }

    /// The cuts across and up the face that a stepped spill or a flush
    /// panel's bands need, kept exactly where they are.
    fn step_cuts(&self) -> (Vec<f32>, Vec<f32>) {
        let (mut across, mut up) = (Vec::new(), Vec::new());
        if self.flush {
            up.extend([FLUSH_BAND, 1.0 - FLUSH_BAND]);
        }
        if let Some(x) = self.steps() {
            for step in SPILL_STEPS {
                across.extend([0.5 - x.half - step, 0.5 + x.half + step]);
                up.extend([x.sill - step, x.head + step]);
            }
        }
        let inside = |c: &f32| *c > 0.0 && *c < 1.0;
        across.retain(inside);
        up.retain(inside);
        (across, up)
    }

    /// Where [`Shade::wall`] cuts this face, across it and up it, from 0 to
    /// 1 each: what is built along the face (its trims) is cut where it is,
    /// so the light falls across both alike.
    pub(crate) fn cuts(&self) -> (Vec<f32>, Vec<f32>) {
        let shade = self.shade;
        let sooty = shade
            .soot
            .iter()
            .any(|s| (s.at - cell_center(self.cell)).with_y(0.0).length() < 0.75);
        let mut across: Vec<f32> = WALL_CUTS_ACROSS.to_vec();
        let mut up: Vec<f32> = WALL_CUTS_UP.to_vec();
        // Finer round a flame that lights this wall.
        let (f, left, r) = (grid_dir(self.dir), self.left, self.r);
        let near = |fl: Vec3| {
            let off = (fl - left).dot(f).abs();
            let along = (fl - left).dot(r);
            let reach = FLAME_REACH * shade.style.flame_reach;
            off < reach && (-reach..1.0 + reach).contains(&along)
        };
        across.extend(shade.flame_cuts(near, |fl| (fl - left).dot(r)));
        up.extend(shade.flame_cuts(near, |fl| fl.y));
        if sooty {
            across.extend([0.22, 0.36, 0.5, 0.64, 0.78]);
            up.extend([0.78, 0.94]);
        } else {
            // Enough cuts for grime to have an outline.
            across.extend([0.32, 0.5, 0.68]);
        }
        // Round a lancet, enough cuts for its glow to have a shape.
        if let Some((half, foot, head)) = self.lancet {
            across.extend([
                0.5 - half - LANCET_REACH * 0.5,
                0.5 - half,
                0.5 + half,
                0.5 + half + LANCET_REACH * 0.5,
            ]);
            up.extend([foot - LANCET_REACH * 0.5, foot, head]);
        }
        // Beside a doorway built in this wall (`Door`), enough cuts for the
        // shade of its jamb to keep its shape: across it, and up where it
        // gives way over the top of the ring (else the few cuts of a plain
        // wall leave that corner a dark, jagged wedge). Not in the
        // catacombs, whose place is another job's.
        if shade.bays.theme != Some(Theme::Catacombs) {
            for d in shade.doors.iter().filter(|d| d.dir == self.dir) {
                if (d.left - left).dot(f).abs() > 1e-3 {
                    continue;
                }
                let u0 = (d.left - left).dot(r);
                let (edge, top) = if (u0 - 1.0).abs() < 1e-3 {
                    (1.0 + d.head[0].x, d.head[0].y)
                } else if (u0 + 1.0).abs() < 1e-3 {
                    (d.head[d.head.len() - 1].x - 1.0, d.head[d.head.len() - 1].y)
                } else {
                    continue;
                };
                let inward = if edge > 0.5 { -1.0 } else { 1.0 };
                across.push(edge + inward * DOOR_RING_REACH);
                up.extend([top, top + DOOR_RING_REACH]);
            }
        }
        // Cuts too close together merge; a hole's own edges, and the edges
        // of the steps a glow lights or a flush panel's bands, are kept
        // exactly, so the hole is the size of what is set in and each piece
        // of the wall lies in one step. Nothing is cut outside the wall.
        let (mut keep_across, mut keep_up) = self.step_cuts();
        if let Some(x) = self.hole {
            keep_across.extend([0.5 - x.half, 0.5 + x.half]);
            keep_up.extend([x.sill, x.head]);
        }
        let flamed = !shade.flames.is_empty();
        for (cuts, mut edges) in [(&mut across, keep_across), (&mut up, keep_up)] {
            if flamed {
                // Where flames add their cuts (no stage that integrates),
                // every cut near an edge gives way to it: the wall's own
                // ends, then its hole's edges.
                cuts.extend(edges.iter().copied());
                cuts.retain(|c| (0.0..=1.0).contains(c));
                cuts.sort_by(f32::total_cmp);
                cuts.dedup_by(|a, b| (*a - *b).abs() < CUT_APART);
                for edge in [0.0, 1.0].into_iter().chain(edges) {
                    cuts.retain(|c| (*c - edge).abs() >= CUT_APART);
                    cuts.push(edge);
                    cuts.sort_by(f32::total_cmp);
                }
                continue;
            }
            // The face's own edges stay where they are: a step's edge that
            // close to one of them gives way.
            edges.retain(|e| *e > CUT_APART && *e < 1.0 - CUT_APART);
            cuts.extend(edges.iter().copied());
            cuts.retain(|c| (0.0..=1.0).contains(c));
            cuts.sort_by(f32::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < CUT_APART);
            for edge in edges {
                if let Some(c) = cuts.iter_mut().find(|c| (**c - edge).abs() < CUT_APART) {
                    *c = edge;
                }
            }
        }
        (across, up)
    }
}

impl<'a> Shade<'a> {
    /// The shade of the floor `bays` was planned for (`None` for the
    /// empty bays of a floor without a stage).
    pub fn new(map: &'a Map, bays: &'a Bays, seed: u64, rig: &[Fixture]) -> Option<Self> {
        let style = bays.style()?;
        let soot = rig
            .iter()
            .filter_map(|f| {
                let at = f.anchor();
                let (from, radius, dark) = match f.kind {
                    Kind::WallTorch | Kind::Candles => (at.y, 0.17, 0.6),
                    // A row of small flames: a wider, fainter smudge.
                    Kind::CandleLedge => (at.y, 0.22, 0.7),
                    Kind::Candelabrum => (at.y, 0.24, 0.5),
                    Kind::Brazier => (at.y + 0.1, 0.24, 0.6),
                    Kind::CeilingLantern => (WALL_HEIGHT - 0.2, 0.2, 0.45),
                    // A candle ring's soot is on its coffer's roof
                    // (`RING_SOOT`).
                    Kind::CandleRing
                    | Kind::LavaVent
                    | Kind::MoonGrate
                    | Kind::ColdWindow
                    | Kind::GhostLight
                    | Kind::Crystal
                    | Kind::Arch => return None,
                };
                Some(Soot {
                    at,
                    from,
                    radius,
                    dark,
                })
            })
            .collect();
        let damp = bays
            .damp
            .iter()
            .map(|&p| {
                let wander = Vec3::new(
                    roll(seed, p, SALT_DAMP + 1) - 0.5,
                    0.0,
                    roll(seed, p, SALT_DAMP + 2) - 0.5,
                ) * 0.4;
                let radius =
                    DAMP_RADIUS.0 + (DAMP_RADIUS.1 - DAMP_RADIUS.0) * roll(seed, p, SALT_DAMP + 3);
                (cell_center(p) + wander, radius)
            })
            .collect();
        let coffers = rig
            .iter()
            .filter(|f| matches!(f.kind, Kind::CeilingLantern | Kind::CandleRing))
            .map(|f| (f.cell, f.kind))
            .collect();
        let lancets = rig
            .iter()
            .filter(|_| style.lancet_spill > 0.0)
            .filter_map(|f| match (f.kind, f.mount) {
                (Kind::ColdWindow, Mount::Wall(dir)) => Some((f.cell, dir)),
                _ => None,
            })
            .collect();
        // The walls a seam of lava rises through, where the stage bakes
        // their heat (`Style::seam_heat`): the panels drawn, so no wall is
        // warm where its panel gave way to an arch or a fixture.
        let seams: Vec<(GridPos, Facing)> = bays
            .panels
            .iter()
            .filter(|_| style.seam_heat.0 > 0.0)
            .map(|p| (p.cell, p.dir))
            .collect();
        let flames = if style.flame_bake > 0.0 {
            let rig_flames = rig.iter().filter_map(|f| match f.kind {
                Kind::Candelabrum => Some((f.anchor(), 1.0)),
                Kind::CandleLedge if style.fires > 0.0 => Some((f.anchor(), style.fires)),
                Kind::Brazier if style.fires > 0.0 => Some((f.anchor(), style.fires)),
                // A lava vent's heat, a hand's breadth over the floor: the
                // plates round it and the feet of the walls beside it lit
                // from below.
                Kind::LavaVent if style.fires > 0.0 => {
                    Some((f.anchor() + Vec3::Y * VENT_HEAT_ABOVE, style.fires))
                }
                Kind::WallTorch if style.fires > 0.0 => {
                    Some((f.anchor(), style.fires * FIRE_TORCH))
                }
                // A lantern that pools its light on the flags lights the
                // rock round its coffer too: the slabs it hangs from warm
                // in rings, so it lights its ceiling, not only the air.
                Kind::CeilingLantern if style.lantern_pool > 0.0 => {
                    Some((f.anchor(), style.lantern_pool * LANTERN_BAKE))
                }
                _ => None,
            });
            let votives = bays.votives.iter().map(|&(cell, dir)| {
                if style.votive_torches {
                    // [flame] A living fire lights the stone round it more
                    // (`lighting::fire_bakes`; as it was with `ZRPG_FLAME=0`).
                    (
                        rig::sconce_flame(cell, dir),
                        TORCH_VOTIVE_HEAT * crate::lighting::fire_bakes(),
                    )
                } else {
                    (
                        rig::wicks(cell, dir)[1] + Vec3::Y * rig::at::FLAME_BASE,
                        1.0,
                    )
                }
            });
            let niches = bays
                .niche_flames
                .iter()
                .map(|&foot| (foot + Vec3::Y * 0.03, NICHE_HEAT));
            // Where a place bakes its fires, the stubs burning in an
            // offering niche light the wall round its mouth and the flags
            // under it too: a small lit place, never a lit hole alone.
            let offerings = bays
                .recesses
                .iter()
                .filter(|_| style.fires > 0.0)
                .filter_map(|r| {
                    let heat = if r.shrine { SHRINE_HEAT } else { OFFERING_HEAT };
                    r.stubs().first().map(|&(foot, tall)| (foot, tall, heat))
                })
                .map(|(foot, tall, heat)| (foot + Vec3::Y * (tall + 0.03), heat));
            let seams = seams.iter().map(|&(p, dir)| {
                (
                    seam_foot(p, dir, SEAM_OUT) + Vec3::Y * SEAM_UP,
                    style.seam_heat.0,
                )
            });
            rig_flames
                .chain(votives)
                .chain(niches)
                .chain(offerings)
                .chain(seams)
                .collect()
        } else {
            Vec::new()
        };
        let grates = rig
            .iter()
            .filter(|f| f.kind == Kind::MoonGrate && style.grate_spill > 0.0)
            .map(|f| f.cell)
            .collect();
        let flat = rig
            .iter()
            .filter(|f| f.kind == Kind::MoonGrate)
            .map(|f| f.cell)
            .collect();
        let pools = rig
            .iter()
            .filter(|f| matches!(f.kind, Kind::Brazier | Kind::LavaVent) && style.pool > 0.0)
            .map(|f| (f.anchor().with_y(0.0), 1.0))
            .chain(
                rig.iter()
                    .filter(|f| f.kind == Kind::CeilingLantern && style.lantern_pool > 0.0)
                    .map(|f| (f.anchor().with_y(0.0), style.lantern_pool)),
            )
            .chain(
                bays.recesses
                    .iter()
                    .filter(|r| r.shrine && style.pool > 0.0)
                    .map(|r| (r.shelf().with_y(0.0), SHRINE_POOL)),
            )
            // A torch left burning lays its pool on the flags before its
            // wall.
            .chain(
                bays.votives
                    .iter()
                    .filter(|_| style.votive_torches && style.pool > 0.0)
                    .map(|&(cell, dir)| {
                        let at = cell_center(cell) + grid_dir(dir) * VOTIVE_POOL_AT;
                        (at.with_y(0.0), TORCH_VOTIVE_POOL)
                    }),
            )
            .chain(seams.iter().filter(|_| style.pool > 0.0).map(|&(p, dir)| {
                (
                    seam_foot(p, dir, SEAM_POOL_OUT).with_y(0.0),
                    style.seam_heat.1,
                )
            }))
            .collect();
        let windows = rig
            .iter()
            .filter(|_| bays.theme.is_some_and(integrates))
            .filter_map(|f| match (f.kind, f.mount) {
                (Kind::ColdWindow, Mount::Wall(dir)) => Some((f.cell, dir)),
                _ => None,
            })
            .collect();
        let doors = bays
            .mouths
            .iter()
            .map(|m| {
                let rib = &bays.ribs[m.rib];
                let (f, r) = (grid_dir(m.dir), grid_dir(m.dir.right()));
                let left = cell_center(m.cell) + f * 0.5 - r * 0.5;
                let a = grid_dir(rib.across);
                let mut head: Vec<Vec2> = rib
                    .profile(&style, seed)
                    .iter()
                    .map(|p| {
                        let u = (rib.from + a * p.x - left).dot(r);
                        Vec2::new(u, ring_top(bays.theme, p.y))
                    })
                    .collect();
                head.sort_by(|p, q| p.x.total_cmp(&q.x));
                Door {
                    cell: m.cell,
                    dir: m.dir,
                    left,
                    r,
                    head,
                    jamb_reach: if bays.theme == Some(Theme::Catacombs) {
                        END_REACH
                    } else {
                        DOOR_RING_REACH
                    },
                }
            })
            .collect();
        Some(Shade {
            map,
            bays,
            seed,
            style,
            soot,
            damp,
            coffers,
            lancets,
            grates,
            flat,
            flames,
            pools,
            windows,
            stepped: bays.theme.is_some_and(integrates),
            doors,
        })
    }

    /// The doorway built in the wall of `p` toward `dir` (`Mouth`), as that
    /// wall reads it: the top of the ring of its head (its extrados), as (u
    /// across the face, y up it), from one jamb to the other.
    pub(crate) fn door_ring(&self, p: GridPos, dir: Facing) -> Option<&[Vec2]> {
        self.doors
            .iter()
            .find(|d| d.cell == p && d.dir == dir)
            .map(|d| d.head.as_slice())
    }

    /// How the doorways built in the wall plane through `q` (that of a
    /// face toward `dir`) darken it there: 1 where none is near.
    fn door_shade(&self, q: Vec3, dir: Facing) -> f32 {
        let f = grid_dir(dir);
        self.doors
            .iter()
            .filter(|d| d.dir == dir && (q - d.left).dot(f).abs() < 1e-3)
            .map(|d| d.shade((q - d.left).dot(d.r), q.y))
            .fold(1.0, f32::min)
    }

    /// Over a doorway built in its room's wall (`Mouth`), that wall run on
    /// from the ring of its head to the ceiling, in the room wall's plane:
    /// its painting where the faces either side would show it, laid on its
    /// courses as they are, and baked as they are (`WallBake::light`, its
    /// neighbours' ends at the doorway flush with it), so nothing marks
    /// where it meets them.
    pub(crate) fn door_head(&self, into: &mut QuadBuilder, m: &Mouth) {
        let Some(door) = self
            .doors
            .iter()
            .find(|d| d.cell == m.cell && d.dir == m.dir)
        else {
            return;
        };
        let du = self.face_du(m.cell, m.dir);
        // Cut where the walls either side are, so the light falls alike
        // across the join.
        let mut up: Vec<f32> = WALL_CUTS_UP.to_vec();
        for side in [m.dir.left(), m.dir.right()] {
            let beside = m.cell + side;
            if self.map.is_walkable(beside) && !self.map.is_walkable(beside + m.dir) {
                up.extend(self.wall_bake(beside, m.dir).cuts().1);
            }
        }
        up.sort_by(f32::total_cmp);
        let at = |u: f32, y: f32| door.left + door.r * u + Vec3::Y * y;
        let color = |u: f32, y: f32| self.wall_color(m.cell, m.dir, u, y);
        for w in door.head.windows(2) {
            let (a, b) = (w[0], w[1]);
            let low = a.y.max(b.y);
            if b.x - a.x < 1e-5 || low >= WALL_HEIGHT - 1e-4 {
                continue;
            }
            let mut rows: Vec<f32> = up
                .iter()
                .copied()
                .filter(|&c| c > low + CUT_APART && c < WALL_HEIGHT - CUT_APART)
                .collect();
            rows.dedup_by(|x, y| (*x - *y).abs() < 1e-4);
            rows.push(WALL_HEIGHT);
            let mut foot = (a.y, b.y);
            for top in rows {
                into.quad_rgba(
                    [at(a.x, foot.0), at(b.x, foot.1), at(b.x, top), at(a.x, top)],
                    [
                        [a.x + du, 1.0 - foot.0],
                        [b.x + du, 1.0 - foot.1],
                        [b.x + du, 1.0 - top],
                        [a.x + du, 1.0 - top],
                    ],
                    [
                        color(a.x, foot.0),
                        color(b.x, foot.1),
                        color(b.x, top),
                        color(a.x, top),
                    ],
                );
                foot = (top, top);
            }
        }
    }

    /// The hole a window is set into, in the wall of `p` toward `dir`.
    fn window(&self, p: GridPos, dir: Facing) -> Option<Hole> {
        use rig::at::{WINDOW_HEIGHT, WINDOW_MIDDLE, WINDOW_WIDTH};
        self.windows.contains(&(p, dir)).then_some(Hole {
            half: WINDOW_WIDTH * 0.5,
            sill: WINDOW_MIDDLE - WINDOW_HEIGHT * 0.5,
            head: WINDOW_MIDDLE + WINDOW_HEIGHT * 0.5,
            contact: false,
            arch: None,
        })
    }

    /// Whether a window's glass lies back in the wall of `p` toward `dir`.
    pub(crate) fn window_set_in(&self, p: GridPos, dir: Facing) -> bool {
        self.windows.contains(&(p, dir))
    }

    /// How the baked light falls across the wall of `p` toward `dir`.
    pub(crate) fn wall_bake<'s>(&'s self, p: GridPos, dir: Facing) -> WallBake<'s, 'a> {
        self.bake_of(p, dir, false)
    }

    fn bake_of<'s>(&'s self, p: GridPos, dir: Facing, flush: bool) -> WallBake<'s, 'a> {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let mut ends = wall_ends(self.map, p, dir);
        // Where a doorway built in this wall opens beside it, the wall runs
        // on over the doorway's head: no lit edge, its light blending into
        // the head's.
        for (end, side) in ends.iter_mut().zip([dir.left(), dir.right()]) {
            if *end == End::Edge
                && self
                    .doors
                    .iter()
                    .any(|d| d.cell == p + side && d.dir == dir)
            {
                *end = End::Flush;
            }
        }
        if flush {
            ends = [End::Corner; 2];
        }
        let own = |p: GridPos| {
            let grimy = roll(self.seed, p, SALT_GRIME + dir as u64) < self.style.grime.0;
            (self.cell_drift(p, 2 + dir as u64), grimy)
        };
        // Along a flush stretch the faces blend; a flush panel's own ends
        // are corners, so it keeps its own.
        let beside = |side: Facing, end: End| match end {
            End::Flush => own(p + side),
            End::Corner | End::Edge => own(p),
        };
        let recess = self.bays.recess(p, dir);
        let window = self.window(p, dir);
        WallBake {
            shade: self,
            cell: p,
            dir,
            left: cell_center(p) + f * 0.5 - r * 0.5,
            r,
            ends,
            hole: self.bays.hole(p, dir).or(window),
            glow: recess.map_or(
                if window.is_some() {
                    Glow::Cold
                } else {
                    Glow::None
                },
                |x| x.glow,
            ),
            faces: [
                beside(dir.left(), ends[0]),
                own(p),
                beside(dir.right(), ends[1]),
            ],
            flush,
            lancet: self.lancets.contains(&(p, dir)).then(|| {
                let (w, h, mid) = (
                    rig::at::LANCET_WIDTH,
                    rig::at::LANCET_HEIGHT,
                    rig::at::LANCET_MIDDLE,
                );
                (w * 0.5, mid - h * 0.5, mid + h * 0.5)
            }),
        }
    }

    /// What the moon through a grate adds to the vault round it (a tint
    /// over the baked light, `Style::grate_spill`): the stone round the
    /// opening catches the night, so a grate sits in a pale ring of vault,
    /// never in black.
    fn grate_spill(&self, q: Vec3) -> Vec3 {
        let k: f32 = self
            .grates
            .iter()
            .map(|&g| {
                let d = (q - cell_center(g)).with_y(0.0).length();
                1.0 - smoothstep(rig::at::GRATE_SIZE * 0.5, GRATE_SPILL_REACH, d)
            })
            .fold(0.0, f32::max);
        Glow::Cold.spill() * self.style.grate_spill * k
    }

    /// The light the flames on the walls bake into a surface at `q` that
    /// faces `n` (`FLAME_HEAT` and the rest): 0 where none is near.
    fn flame_light(&self, q: Vec3, n: Vec3) -> f32 {
        let lit: f32 = self
            .flames
            .iter()
            .map(|&(at, heat)| {
                let to = at - q;
                let d = to.length();
                let wide = self.style.flame_reach;
                let reach = FLAME_REACH * wide;
                if d >= reach {
                    return 0.0;
                }
                let facing = (to / d.max(1e-4)).dot(n).max(0.0);
                let k = FLAME_ALONG + (1.0 - FLAME_ALONG) * facing;
                let core = (FLAME_CORE * wide).powi(2);
                FLAME_HEAT * heat * core / (d * d + core)
                    * (1.0 - smoothstep(reach * 0.45, reach, d))
                    * k
            })
            .sum();
        (lit * self.style.flame_bake).min(FLAME_MOST)
    }

    /// The light a brazier's pool lays on the flags at `q`
    /// (`Style::pool`): the brazier's own cell brightest, falling to half
    /// a cell on and to nothing by `POOL_REACH`.
    fn pool_light(&self, q: Vec3) -> f32 {
        self.pools
            .iter()
            .map(|&(at, share)| pool_at((q.with_y(0.0) - at).length()) * self.style.pool * share)
            .sum()
    }

    /// Where to cut a surface so the flames' light on it has a shape: either
    /// side of each flame near enough to light it, at `at(flame)` along the
    /// surface's own axis (0 to 1), within the cut's span.
    fn flame_cuts(&self, near: impl Fn(Vec3) -> bool, at: impl Fn(Vec3) -> f32) -> Vec<f32> {
        let wide = self.style.flame_reach;
        self.flames
            .iter()
            .map(|&(f, _)| f)
            .filter(|&f| near(f))
            .flat_map(|f| {
                let mid = at(f);
                FLAME_CUTS
                    .iter()
                    .map(move |d| d * wide)
                    .flat_map(move |d| [mid - d, mid + d])
                    .chain([mid])
            })
            .filter(|u| (0.0..=1.0).contains(u))
            .collect()
    }

    fn rock(&self, p: GridPos) -> bool {
        !self.map.is_walkable(p)
    }

    /// How many whole cells into a painting `n` cells long the cell (or
    /// face) numbered `i` along an axis starts: nothing where a painting is
    /// a cell's.
    fn step(i: i32, n: i32) -> f32 {
        i.rem_euclid(n) as f32
    }

    /// How much light is left at `q` (in cell `p`, on its floor or ceiling)
    /// by the walls it is near: `dark` right against one, darker in a
    /// corner.
    fn contact(&self, p: GridPos, q: Vec3, dark: f32) -> f32 {
        let c = cell_center(p);
        let lit = |d: f32| dark + (1.0 - dark) * smoothstep(0.0, CONTACT_REACH, d);
        let mut light = 1.0;
        for dir in Facing::ALL {
            let f = grid_dir(dir);
            if self.rock(p + dir) {
                light *= lit(0.5 - (q - c).dot(f));
            } else if !self.rock(p + dir.right()) && self.rock(p + dir + dir.right()) {
                // Rock that pokes in at this corner alone.
                let corner = c + (f + grid_dir(dir.right())) * 0.5;
                light *= lit((q - corner).with_y(0.0).length());
            }
        }
        light
    }

    /// The broad shade at `q`: each solid cell round a grid corner dims the
    /// cells that meet there, eased across the cell.
    fn broad(&self, q: Vec3) -> f32 {
        let (x, z) = (q.x.floor(), q.z.floor());
        let (fx, fz) = (q.x - x, q.z - z);
        let corner = |cx: i32, cz: i32| {
            let solid = [(cx - 1, cz - 1), (cx, cz - 1), (cx - 1, cz), (cx, cz)]
                .into_iter()
                .filter(|&(x, z)| self.rock(GridPos::new(x, z)))
                .count();
            1.0 - BROAD_SHADE * solid as f32
        };
        let (x, z) = (x as i32, z as i32);
        // On a cell's far edge, the corners are the next cell's near ones.
        let near = corner(x, z) + (corner(x + 1, z) - corner(x, z)) * fx;
        let far = corner(x, z + 1) + (corner(x + 1, z + 1) - corner(x, z + 1)) * fx;
        near + (far - near) * fz
    }

    /// How a surface's value and hue wander at `q`: a tint near white, the
    /// same from whichever cell asks.
    fn drift(&self, q: Vec3, salt: u64) -> Vec3 {
        // Each cell has its own; between cell centres they blend.
        let (u, v) = (q.x - 0.5, q.z - 0.5);
        let (x, z) = (u.floor() as i32, v.floor() as i32);
        let (fu, fv) = (u - u.floor(), v - v.floor());
        let of = |x: i32, z: i32| self.cell_drift(GridPos::new(x, z), salt);
        let near = of(x, z).lerp(of(x + 1, z), fu);
        let far = of(x, z + 1).lerp(of(x + 1, z + 1), fu);
        near.lerp(far, fv)
    }

    fn cell_drift(&self, p: GridPos, salt: u64) -> Vec3 {
        let value = 1.0 + VALUE_DRIFT * (roll(self.seed, p, SALT_VALUE + salt) * 2.0 - 1.0);
        let hue = HUE_DRIFT * (roll(self.seed, p, SALT_HUE + salt) * 2.0 - 1.0);
        // Warmer or cooler, at the same value.
        Vec3::new(1.0 + hue, 1.0, 1.0 - hue) * value
    }

    fn sooted(&self, q: Vec3) -> f32 {
        self.soot
            .iter()
            .map(|s| {
                let across = (q - s.at).with_y(0.0).length() / s.radius;
                1.0 - s.dark * smoothstep(s.from, s.from + 0.2, q.y) * (-across * across).exp()
            })
            .product()
    }

    /// What the glowing recesses add to the floor at `q` (a tint: 1 where
    /// none is near): a wedge of their light at the foot of their wall, the
    /// same from whichever cell asks. (Where the stage lights stone in
    /// steps, a warm or an ember glow does so in
    /// [`floor_steps`](Self::floor_steps) instead.)
    fn floor_spill(&self, q: Vec3) -> Vec3 {
        let mut tint = Vec3::ONE;
        let smooth = |x: &&Recess| match x.glow {
            Glow::None => false,
            Glow::Cold | Glow::Candle => true,
            Glow::Warm | Glow::Ember => !self.stepped,
        };
        for x in self.bays.recesses.iter().filter(smooth) {
            let (f, r) = (grid_dir(x.dir), grid_dir(x.dir.right()));
            let foot = cell_center(x.cell) + f * 0.5;
            let rel = (q - foot).with_y(0.0);
            let out = -rel.dot(f);
            if !(0.0..=SPILL_FLOOR).contains(&out) {
                continue;
            }
            let reach = SPILL_REACH.min(0.5 - x.half);
            let across = (rel.dot(r).abs() - x.half).max(0.0) / reach;
            let d = Vec2::new(across, out / SPILL_FLOOR).length();
            // The lower the recess's sill, the more of it reaches the floor.
            let k = 1.0 - 0.5 * smoothstep(0.1, 0.5, x.sill);
            tint += x.glow.spill() * k * (1.0 - smoothstep(0.0, 1.0, d));
        }
        tint
    }

    /// The warm and ember glows that light the floor of `p` in steps (none
    /// where the stage does not light stone so).
    fn stepped_glows(&self, p: GridPos) -> impl Iterator<Item = &Recess> {
        let stepped = self.stepped;
        self.bays
            .recesses
            .iter()
            .filter(move |x| stepped && x.cell == p && matches!(x.glow, Glow::Warm | Glow::Ember))
    }

    /// What a warm or an ember glow adds to a piece of the floor whose
    /// middle is at `q` (a tint: 1 where none is near): its two steps out
    /// from the foot of its wall (`SPILL_FLOOR_STEPS`), each as wide as the
    /// same step on the wall.
    fn floor_steps(&self, p: GridPos, q: Vec3) -> Vec3 {
        let mut tint = Vec3::ONE;
        for x in self.stepped_glows(p) {
            let (f, r) = (grid_dir(x.dir), grid_dir(x.dir.right()));
            let foot = cell_center(x.cell) + f * 0.5;
            let rel = (q - foot).with_y(0.0);
            let (out, across) = (-rel.dot(f), (rel.dot(r).abs() - x.half).max(0.0));
            let share = (0..2)
                .find(|&i| out < SPILL_FLOOR_STEPS[i] && across < SPILL_STEPS[i])
                .map_or(0.0, |i| SPILL_SHARES[i]);
            let k = 1.0 - 0.5 * smoothstep(0.1, 0.5, x.sill);
            tint *= Vec3::ONE + x.glow.spill() * k * share;
        }
        tint
    }

    /// How damp the floor is at `q`: 0 dry, 1 the heart of a patch.
    fn dampness(&self, q: Vec3) -> f32 {
        self.damp
            .iter()
            .map(|&(mid, radius)| {
                1.0 - smoothstep(radius * 0.4, radius, (q - mid).with_y(0.0).length())
            })
            .fold(0.0, f32::max)
    }

    /// The baked light of the floor of `p` at `q`: dark at the walls' feet
    /// and in corners, in the broad shade of a corridor, darker where it is
    /// damp, of its own value and hue, tinted by a cold glow at a wall's
    /// foot. (A warm or an ember glow's steps aside.)
    pub(crate) fn floor_light(&self, p: GridPos, q: Vec3) -> Vec3 {
        let light = self.contact(p, q, FLOOR_CONTACT)
            * self.broad(q)
            * (1.0 - (1.0 - DAMP_DARK) * self.dampness(q));
        (self.drift(q, 0) * light * self.floor_spill(q)).min(Vec3::splat(BAKE_MOST))
    }

    /// Where the floor of `p` is cut, across (x) and down (z, from the
    /// cell's far edge): its grid, the edges of a glow's steps, and, in a
    /// stage that `integrates`, rings round a damp patch, so its wet edge
    /// follows the patch more closely than the grid.
    fn floor_cuts(&self, p: GridPos) -> [Vec<f32>; 2] {
        let (x0, z1) = (p.x as f32, p.y as f32 + 1.0);
        if !self.flames.is_empty() {
            // Where flames on the walls bake their light (no stage that
            // integrates), finer round each flame near enough to light
            // this floor, and nothing else.
            let near = |f: Vec3| rig::distance_to_cell(f, p) < FLAME_REACH * self.style.flame_reach;
            let cuts = |extra: Vec<f32>| {
                let mut cuts: Vec<f32> = CELL_CUTS.iter().copied().chain(extra).collect();
                cuts.sort_by(f32::total_cmp);
                cuts.dedup_by(|a, b| (*a - *b).abs() < CUT_APART);
                // A cut just short of the far edge takes the edge's place
                // in the merge: the floor still runs to the edge.
                if let Some(last) = cuts.last_mut() {
                    *last = 1.0;
                }
                cuts
            };
            return [
                cuts(self.flame_cuts(near, |f| f.x - x0)),
                cuts(self.flame_cuts(near, |f| z1 - f.z)),
            ];
        }
        let mut cuts = [CELL_CUTS.to_vec(), CELL_CUTS.to_vec()];
        let mut keep: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        // A world point's place along each of the cell's two axes.
        let local = |q: Vec3| [q.x - x0, z1 - q.z];
        for x in self.stepped_glows(p) {
            let (f, r) = (grid_dir(x.dir), grid_dir(x.dir.right()));
            let foot = cell_center(x.cell) + f * 0.5;
            let along = usize::from(r.z.abs() > 0.5);
            for (out, step) in SPILL_FLOOR_STEPS.into_iter().zip(SPILL_STEPS) {
                for side in [-1.0, 1.0] {
                    keep[along].push(local(foot + r * side * (x.half + step))[along]);
                }
                keep[1 - along].push(local(foot - f * out)[1 - along]);
            }
        }
        if self.bays.theme.is_some_and(integrates) {
            let c = cell_center(p);
            let near = |&&(mid, radius): &&(Vec3, f32)| {
                (mid.x - c.x).abs() < 0.5 + radius && (mid.z - c.z).abs() < 0.5 + radius
            };
            for &(mid, radius) in self.damp.iter().filter(near) {
                for k in [-0.85, -0.6, 0.6, 0.85] {
                    let [u, v] = local(mid + Vec3::new(1.0, 0.0, -1.0) * radius * k);
                    cuts[0].push(u);
                    cuts[1].push(v);
                }
            }
        }
        for (cuts, keep) in cuts.iter_mut().zip(keep) {
            cuts.retain(|c| (0.0..=1.0).contains(c));
            cuts.extend(keep.iter().copied().filter(|c| *c > 0.0 && *c < 1.0));
            cuts.sort_by(f32::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < CUT_APART);
            for edge in keep {
                if let Some(c) = cuts.iter_mut().find(|c| (**c - edge).abs() < CUT_APART) {
                    *c = edge;
                }
            }
            // The cell's own edges stay where they are.
            cuts[0] = 0.0;
            let last = cuts.len() - 1;
            cuts[last] = 1.0;
        }
        cuts
    }

    /// The floor's baked colour at `q`, in cell `p`: what anything laid
    /// flat in it (a slab set into it) takes as well, with the light the
    /// flames on the walls bake into it.
    pub(crate) fn floor_color(&self, p: GridPos, q: Vec3) -> [f32; 4] {
        self.floor_light(p, q)
            .extend(1.0 + (self.flame_light(q, Vec3::Y) + self.pool_light(q)).min(FLAME_MOST))
            .to_array()
    }
    /// The floor of cell `p`, cut into a grid, into `dry`; the parts of it
    /// that lie in a damp patch into `wet`.
    pub fn floor(&self, dry: &mut QuadBuilder, wet: &mut QuadBuilder, p: GridPos) {
        let o = Vec3::new(p.x as f32, 0.0, p.y as f32 + 1.0);
        let (eu, ev) = (Vec3::X, Vec3::NEG_Z);
        // Where in its painting this cell lies (U east, V south), or the
        // floor's own place where the ground is laid by it (`Paintings`).
        let paintings = self.style.paintings;
        let n = paintings.ground;
        let by_place = n > 1 && paintings.by_place;
        let (du, dv) = (Self::step(p.x, n), Self::step(p.y, n));
        let [across, down] = self.floor_cuts(p);
        for j in 0..down.len() - 1 {
            for i in 0..across.len() - 1 {
                let at = |u: f32, v: f32| o + eu * u + ev * v;
                let (u0, u1, v0, v1) = (across[i], across[i + 1], down[j], down[j + 1]);
                let corners = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)];
                // (Its material shows a cell's worth of the painting per
                // unit, `level.rs`.)
                let uvs = if by_place {
                    corners.map(|q| [q.x, q.z])
                } else {
                    [
                        [u0 + du, 1.0 - v0 + dv],
                        [u1 + du, 1.0 - v0 + dv],
                        [u1 + du, 1.0 - v1 + dv],
                        [u0 + du, 1.0 - v1 + dv],
                    ]
                };
                let mid = at((u0 + u1) * 0.5, (v0 + v1) * 0.5);
                let step = self.floor_steps(p, mid);
                let color = |q: Vec3| {
                    (self.floor_light(p, q) * step)
                        .min(Vec3::splat(BAKE_MOST))
                        .extend(1.0 + self.flame_light(q, Vec3::Y))
                        .to_array()
                };
                let into = if self.dampness(mid) > 0.25 {
                    &mut *wet
                } else {
                    &mut *dry
                };
                into.quad_rgba(corners, uvs, corners.map(color));
            }
        }
    }

    /// A panel set into the floor of `p`, `half` wide each way about its
    /// middle, just above the floor: cut on the floor's own grid, baked as
    /// the floor under it, a dark hem round its outline (its own quads, so
    /// the step stays hard). It shows the cell's own part of its picture at
    /// the floor's texel size (`framed`: the whole picture, frame and all).
    pub(crate) fn inset(&self, into: &mut QuadBuilder, p: GridPos, half: f32, framed: bool) {
        let c = cell_center(p);
        let (x0, z0) = (p.x as f32, p.y as f32);
        let y = Vec3::Y * level::DECAL_OFFSET;
        let uv = |x: f32, z: f32| {
            if framed {
                [
                    (x - c.x + half) / (2.0 * half),
                    (z - c.z + half) / (2.0 * half),
                ]
            } else {
                [x - x0, z - z0]
            }
        };
        let mut quad = |a: Vec2, b: Vec2, k: f32| {
            let corners = [
                Vec3::new(a.x, 0.0, b.y),
                Vec3::new(b.x, 0.0, b.y),
                Vec3::new(b.x, 0.0, a.y),
                Vec3::new(a.x, 0.0, a.y),
            ];
            into.quad_rgba(
                corners.map(|q| q + y),
                corners.map(|q| uv(q.x, q.z)),
                corners.map(|q| (self.floor_light(p, q) * k).extend(1.0).to_array()),
            );
        };
        let (lo, hi) = (
            Vec2::new(c.x - half, c.z - half),
            Vec2::new(c.x + half, c.z + half),
        );
        let hem = PANEL_HEM;
        let (ilo, ihi) = (lo + hem, hi - hem);
        quad(lo, Vec2::new(hi.x, ilo.y), INSET_OUTLINE);
        quad(Vec2::new(lo.x, ihi.y), hi, INSET_OUTLINE);
        quad(
            Vec2::new(lo.x, ilo.y),
            Vec2::new(ilo.x, ihi.y),
            INSET_OUTLINE,
        );
        quad(
            Vec2::new(ihi.x, ilo.y),
            Vec2::new(hi.x, ihi.y),
            INSET_OUTLINE,
        );
        // The field, cut where the floor round it is.
        let cuts = |from: f32, lo: f32, hi: f32| {
            let mut v = vec![lo];
            v.extend(
                CELL_CUTS
                    .iter()
                    .map(|k| from + k)
                    .filter(|k| *k > lo + CUT_APART && *k < hi - CUT_APART),
            );
            v.push(hi);
            v
        };
        let (xs, zs) = (cuts(x0, ilo.x, ihi.x), cuts(z0, ilo.y, ihi.y));
        for j in 0..zs.len() - 1 {
            for i in 0..xs.len() - 1 {
                quad(
                    Vec2::new(xs[i], zs[j]),
                    Vec2::new(xs[i + 1], zs[j + 1]),
                    INSET_FIELD,
                );
            }
        }
    }

    /// The ceiling of cell `p`, cut into a grid: darker at its edges than a
    /// floor, under and beside the ribs, and sooted over a flame. Where a
    /// lantern or a candle ring hangs, its middle is a coffer (a ring's is
    /// built of the wall's own stone, into `walls`).
    pub fn ceiling(&self, into: &mut QuadBuilder, walls: &mut QuadBuilder, p: GridPos) {
        let coffer = self.coffers.iter().find(|(c, _)| *c == p).map(|c| c.1);
        let coffered = coffer.is_some();
        let in_coffer = |u: f32| (u - 0.5).abs() < coffer_width(coffer) * 0.5;
        let o = Vec3::new(p.x as f32, WALL_HEIGHT, p.y as f32);
        // Every rib near enough to matter, whichever cell it is over.
        let near: Vec<&Rib> = self
            .bays
            .ribs
            .iter()
            .filter(|r| {
                let rel = cell_center(p) - r.from;
                let along = rel.dot(grid_dir(r.across));
                rel.dot(r.normal()).abs() < 1.0 && (-1.0..=r.span as f32 + 1.0).contains(&along)
            })
            .collect();
        let thick = |r: &Rib| r.thick(&self.style) * 0.5;
        let color = |q: Vec3| {
            let ribs: f32 = near
                .iter()
                .filter_map(|r| r.distance(q).map(|d| (d - thick(r)).max(0.0)))
                .map(|d| UNDER_RIB + (1.0 - UNDER_RIB) * smoothstep(0.0, RIB_REACH, d))
                .product();
            let broad = self.broad(q);
            let light = self.contact(p, q, CEILING_CONTACT)
                * broad
                * broad
                * ribs
                * self.sooted(q)
                * self.style.ceiling;
            (self.drift(q, 1) * light * (Vec3::ONE + self.grate_spill(q)))
                .min(Vec3::splat(BAKE_MOST))
                .extend(1.0 + self.flame_light(q, Vec3::NEG_Y))
                .to_array()
        };
        let cuts = &CELL_CUTS;
        // Where in its painting this cell lies (U east, V north).
        let n = self.style.paintings.ceiling;
        let (du, dv) = (Self::step(p.x, n), -Self::step(p.y, n));
        let rough = self.style.form == Form::Rough;
        if self.vaulted(p) && !rough {
            for (web, [out, along]) in VAULT_WEBS.into_iter().enumerate() {
                // Its courses lie along the edge it springs from, and a web
                // starts on a course of its own.
                let start = (roll(self.seed, p, SALT_WEB + web as u64) * 16.0).floor() / 8.0;
                let mut up = [0.0; VAULT_CUTS.len()];
                for i in 1..up.len() {
                    let (a, b) = (VAULT_CUTS[i - 1], VAULT_CUTS[i]);
                    up[i] = up[i - 1] + (b - a).hypot(self.vault_height(b) - self.vault_height(a));
                }
                for (i, pair) in VAULT_CUTS.windows(2).enumerate() {
                    // A web runs up from its edge of the cell, narrowing
                    // between its groins to the crown.
                    let strips = if i + 2 == VAULT_CUTS.len() { 1 } else { 4 };
                    let at = |k: usize, d: f32| {
                        let s = (2.0 * k as f32 / strips as f32 - 1.0) * (0.5 - d);
                        cell_center(p)
                            + out * (0.5 - d)
                            + along * s
                            + Vec3::Y * self.vault_height(d)
                    };
                    for k in 0..strips {
                        let corners = [
                            at(k, pair[0]),
                            at(k + 1, pair[0]),
                            at(k + 1, pair[1]),
                            at(k, pair[1]),
                        ];
                        let run = |q: Vec3| q.dot(along) + start;
                        let rise = [up[i], up[i], up[i + 1], up[i + 1]].map(|v| start - v);
                        let uvs = [0, 1, 2, 3].map(|j| [run(corners[j]), rise[j]]);
                        let c = corners.map(color);
                        let n = (corners[1] - corners[0]).cross(corners[3] - corners[0]);
                        if n.y < 0.0 {
                            into.quad_rgba(corners, uvs, c);
                        } else {
                            let r = [1, 0, 3, 2];
                            into.quad_rgba(
                                r.map(|i| corners[i]),
                                r.map(|i| uvs[i]),
                                r.map(|i| c[i]),
                            );
                        }
                        turned_down(into, WEB_TURN);
                    }
                }
            }
            return;
        }
        for j in 0..cuts.len() - 1 {
            for i in 0..cuts.len() - 1 {
                let at = |u: f32, v: f32| {
                    let q = o + Vec3::new(u, 0.0, v);
                    if self.vaulted(p) {
                        q + Vec3::Y * self.hollow(q)
                    } else {
                        q
                    }
                };
                let (u0, u1, v0, v1) = (cuts[i], cuts[i + 1], cuts[j], cuts[j + 1]);
                if coffered && in_coffer((u0 + u1) * 0.5) && in_coffer((v0 + v1) * 0.5) {
                    continue;
                }
                let corners = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)];
                let uvs = [
                    [u0 + du, 1.0 - v0 + dv],
                    [u1 + du, 1.0 - v0 + dv],
                    [u1 + du, 1.0 - v1 + dv],
                    [u0 + du, 1.0 - v1 + dv],
                ];
                let lit = corners.map(|q| {
                    // What hangs low in broken rock catches the light, and
                    // the hollows over it keep the dark.
                    let up = (q.y - WALL_HEIGHT) / self.style.vault.max(1e-3);
                    let k = if rough {
                        ROUGH_LIPS[0] + (ROUGH_LIPS[1] - ROUGH_LIPS[0]) * (up / 1.4).min(1.0)
                    } else {
                        1.0
                    };
                    let [r, g, b, a] = color(q);
                    [r * k, g * k, b * k, a]
                });
                into.quad_rgba(corners, uvs, lit);
                if self.vaulted(p) {
                    // Its facets turn a flame's light only a little: broken
                    // rock, not plates with a black side each.
                    turned_down(into, ROUGH_TURN);
                }
            }
        }
        match coffer {
            Some(Kind::CandleRing) => self.ring_coffer(walls, p),
            Some(kind) => self.coffer(into, p, kind),
            None => {}
        }
    }

    /// Whether the ceiling of cell `p` is a bay of vault: where the stage
    /// has one, and no coffer or grate is cut in it.
    fn vaulted(&self, p: GridPos) -> bool {
        self.style.vault > 0.0
            && !self.coffers.iter().any(|(c, _)| *c == p)
            && !self.flat.contains(&p)
    }

    /// How high the vault stands `d` in from the nearest edge of its cell.
    fn vault_height(&self, d: f32) -> f32 {
        let d = d.clamp(0.0, 0.5);
        let k = match self.style.form {
            // Two straight-backed webs that meet in a point.
            Form::Pointed => (2.0 * d).powf(0.72),
            _ => (std::f32::consts::PI * d).sin().powf(0.8),
        };
        WALL_HEIGHT + self.style.vault * k
    }

    /// How far rough rock overhead is cut up at `q` (a corner of the ceiling's
    /// strips): a hollow that runs on from cell to cell, down to the walls'
    /// tops along the rock, a rib, and a cell whose ceiling is flat, and
    /// never the same twice.
    fn hollow(&self, q: Vec3) -> f32 {
        let home = GridPos::new(q.x.floor() as i32, q.z.floor() as i32);
        let mut d = f32::MAX;
        for y in -1..=1 {
            for x in -1..=1 {
                let c = GridPos::new(home.x + x, home.y + y);
                if self.rock(c) || !self.vaulted(c) {
                    let off = (q - cell_center(c)).abs() - Vec3::splat(0.5);
                    d = d.min(off.x.max(0.0).hypot(off.z.max(0.0)));
                }
            }
        }
        for rib in &self.bays.ribs {
            if let Some(off) = rib.distance(q) {
                d = d.min((off - rib.thick(&self.style) * 0.5).max(0.0));
            }
        }
        let [i, j] = [q.x, q.z].map(|v| (v * 100.0).round() as i32);
        let ragged = 0.6 + 0.8 * roll(self.seed, GridPos::new(i, j), SALT_WEB + 10);
        self.style.vault * smoothstep(0.08, 0.5, d) * ragged
    }

    /// The members of cell `p`'s bay of vault: a moulded rib up under each
    /// groin from the cell's corners to its crown, the boss they meet on,
    /// and a rib along each edge it shares with another cell (built from
    /// the cell to its west and north), in the light of the vault round
    /// them.
    pub fn vault(&self, into: &mut QuadBuilder, p: GridPos) {
        if self.style.vault <= 0.0 || self.style.form == Form::Rough {
            return;
        }
        let c = cell_center(p);
        let uv = |along: f32, across: f32| self.style.surface.uv(along, across);
        let lit = |q: Vec3, n: Vec3| {
            let k = self.contact(p, q, CEILING_CONTACT) * self.broad(q) * self.style.ceiling;
            (self.drift(q, 1) * k * (Vec3::ONE)).extend(1.0 + self.flame_light(q, n))
        };
        // A member along `spine` (points and which way is across it), its
        // foot flat and its flanks splayed back into the web.
        let mut member = |spine: &[Vec3], across: Vec3, half: [f32; 2], deep: f32| {
            let mut run = 0.0;
            for pair in spine.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let len = (b - a).length();
                let foot = |q: Vec3, s: f32| q + across * s * half[0] - Vec3::Y * deep;
                let root = |q: Vec3, s: f32| q + across * s * half[1] + Vec3::Y * 0.01;
                let mut quad = |corners: [Vec3; 4], v: [f32; 2], k: f32| {
                    // All its faces take the light as its foot does: a
                    // flank turned from the lamp was a black line drawn
                    // beside the rib.
                    let n = Vec3::NEG_Y;
                    let uvs = [
                        uv(run, v[0]),
                        uv(run + len, v[0]),
                        uv(run + len, v[1]),
                        uv(run, v[1]),
                    ];
                    let i = if (corners[1] - corners[0])
                        .cross(corners[2] - corners[0])
                        .dot(n)
                        > 0.0
                    {
                        [0, 1, 2, 3]
                    } else {
                        [1, 0, 3, 2]
                    };
                    let col = corners.map(|q| {
                        let l = lit(q, n);
                        [l.x * k, l.y * k, l.z * k, l.w]
                    });
                    into.quad_rgba(i.map(|j| corners[j]), i.map(|j| uvs[j]), i.map(|j| col[j]));
                    turned_down(into, RIB_TURN);
                };
                quad(
                    [foot(a, -1.0), foot(b, -1.0), foot(b, 1.0), foot(a, 1.0)],
                    [0.05, 0.05 + 2.0 * half[0]],
                    VAULT_RIB[0],
                );
                for s in [-1.0, 1.0] {
                    quad(
                        [foot(a, s), foot(b, s), root(b, s), root(a, s)],
                        [0.0, 0.05],
                        VAULT_RIB[1],
                    );
                }
                run += len;
            }
        };
        if self.vaulted(p) {
            for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let spine: Vec<Vec3> = VAULT_CUTS
                    .iter()
                    .map(|&d| {
                        c + Vec3::new(sx, 0.0, sz) * (0.5 - d) + Vec3::Y * self.vault_height(d)
                    })
                    .collect();
                let across = Vec3::new(sz, 0.0, -sx).normalize();
                member(&spine, across, [0.024, 0.046], 0.038);
            }
        }
        for dir in [Facing::East, Facing::South] {
            if self.rock(p + dir) || !(self.vaulted(p) || self.vaulted(p + dir)) {
                continue;
            }
            let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
            // (A deep rib already crosses some edges.)
            let mid = c + f * 0.5;
            if self
                .bays
                .ribs
                .iter()
                .any(|rib| rib.distance(mid).is_some_and(|d| d < 0.2))
            {
                continue;
            }
            let at = |s: f32| mid + r * s + Vec3::Y * WALL_HEIGHT;
            member(&[at(-0.5), at(0.0), at(0.5)], f, [0.03, 0.05], 0.026);
        }
        if self.vaulted(p) {
            // The boss.
            let (lo, hi) = (self.vault_height(0.5) - 0.05, self.vault_height(0.5));
            let ring: Vec<Vec3> = (0..8)
                .map(|k| {
                    let a = (k as f32 + 0.5) * std::f32::consts::FRAC_PI_4;
                    Vec3::new(a.cos(), 0.0, a.sin()) * 0.075
                })
                .collect();
            for k in 0..8 {
                let (a, b) = (ring[k], ring[(k + 1) % 8]);
                let foot = c + Vec3::Y * lo;
                let col = |k: f32| lit(foot, Vec3::NEG_Y).truncate() * k;
                let w = |q: Vec3| [0.5 + q.x, 0.4 + q.z];
                face_rgb(
                    into,
                    [foot + a, foot + b, foot + b * 0.0, foot + a * 0.0],
                    [w(a), w(b), w(b * 0.0), w(a * 0.0)],
                    [col(1.1), col(1.1), col(0.8), col(0.8)],
                    Vec3::NEG_Y,
                );
                face_rgb(
                    into,
                    [foot + a, foot + b, (c + b).with_y(hi), (c + a).with_y(hi)],
                    [w(a), w(b), [0.5 + b.x, 0.45 + b.z], [0.5 + a.x, 0.45 + a.z]],
                    [col(0.7); 4],
                    a + b,
                );
            }
        }
    }

    /// The coffer over cell `p`, where a candle ring hangs: its four sides
    /// up from the ceiling, and its roof, of the wall's own ashlar (`into`:
    /// the walls' surface), lit as the vault round it is, and over that its
    /// candles' light, laid in flat bands (`RING_BANDS`) that step down
    /// from its mouth, where the flames burn, to its roof, and step down
    /// again toward its corners; its roof sooted over the ring. No glow is
    /// airbrushed on: each face is one band, and the bands meet in an
    /// edge. In it, the chain the ring hangs by: iron links, dark against
    /// the lit stone.
    fn ring_coffer(&self, into: &mut QuadBuilder, p: GridPos) {
        let half = rig::at::RING_COFFER * 0.5;
        let (lip, roof) = (WALL_HEIGHT, rig::at::RING_ROOF);
        let c = cell_center(p);
        let tint = self.drift(c, 1);
        // The stone in a band's light, `k` of it.
        let band =
            |light: [f32; 3], k: f32| (Vec3::from(light) * tint * k).min(Vec3::splat(BAKE_MOST));
        // The cuts of the cell that fall on the coffer, about its middle.
        let cuts: Vec<f32> = CELL_CUTS
            .iter()
            .map(|u| u - 0.5)
            .filter(|u| u.abs() <= half + 1e-4)
            .collect();
        // The wall's ashlar runs round the sides, its courses level, a bed
        // joint at the mouth; on the roof it lies as a floor's would.
        for out in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let along = Vec3::Y.cross(out);
            let at = |s: f32, y: f32| c + out * half + along * s + Vec3::Y * y;
            for pair in cuts.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let end = if ((a + b) * 0.5).abs() > RING_SIDE_MIDDLE {
                    RING_STEP
                } else {
                    1.0
                };
                let mut y0 = lip;
                for (y1, light) in RING_BANDS {
                    let corners = [at(a, y0), at(b, y0), at(b, y1), at(a, y1)];
                    let uvs = corners.map(|q| [(q - c).dot(along) + 0.5, 2.0 * WALL_HEIGHT - q.y]);
                    face_rgb(into, corners, uvs, [band(light, end); 4], -out);
                    y0 = y1;
                }
            }
        }
        let top = RING_BANDS[RING_BANDS.len() - 1].1;
        for pair in cuts.windows(2) {
            for other in cuts.windows(2) {
                let (a, b, v0, v1) = (pair[0], pair[1], other[0], other[1]);
                let over = ((a + b) * 0.5).abs() < RING_SIDE_MIDDLE
                    && ((v0 + v1) * 0.5).abs() < RING_SIDE_MIDDLE;
                let k = if over { RING_SOOT } else { 1.0 };
                let at = |u: f32, v: f32| c + Vec3::new(u, roof, v);
                let corners = [at(a, v0), at(b, v0), at(b, v1), at(a, v1)];
                let uvs = corners.map(|q| [q.x - c.x + 0.5, q.z - c.z + 0.5]);
                face_rgb(into, corners, uvs, [band(top, k); 4], Vec3::NEG_Y);
            }
        }
        // The chain: links from the ring's hub (at the mouth) up to the
        // roof, each turned a quarter from the last.
        let (mut y0, mut turned) = (lip, false);
        while y0 < roof - 1e-3 {
            let y1 = (y0 + RING_LINK).min(roof);
            let (wide, deep) = if turned {
                (RING_LINK_THIN, RING_LINK_WIDE)
            } else {
                (RING_LINK_WIDE, RING_LINK_THIN)
            };
            for out in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                let along = Vec3::Y.cross(out);
                let (reach, across) = if out.x != 0.0 {
                    (wide, deep)
                } else {
                    (deep, wide)
                };
                let at =
                    |s: f32, y: f32| c + out * reach * 0.5 + along * s * across * 0.5 + Vec3::Y * y;
                let k = RING_LINK_SHADE[usize::from(across < reach)];
                face_rgb(
                    into,
                    [at(-1.0, y0), at(1.0, y0), at(1.0, y1), at(-1.0, y1)],
                    [
                        [0.4, 0.6],
                        [0.4 + across, 0.6],
                        [0.4 + across, 0.6 - (y1 - y0)],
                        [0.4, 0.6 - (y1 - y0)],
                    ],
                    [tint * k; 4],
                    out,
                );
            }
            y0 = y1 - RING_LINK_LAP;
            turned = !turned;
            if y1 >= roof {
                break;
            }
        }
    }

    /// The coffer over cell `p`, where a lantern (`kind`) hangs: its four
    /// sides up from the ceiling and its roof; and the lantern's cage,
    /// which stands on the foot plate the level builds flat under the
    /// ceiling: four posts, a lid, the hook it hangs by. All in the
    /// ceiling's own surface. The flame is the light in it: the stone is
    /// warm where it faces it and near it, sooted over it. (A candle
    /// ring's coffer is [`Shade::ring_coffer`].)
    fn coffer(&self, into: &mut QuadBuilder, p: GridPos, kind: Kind) {
        let half = coffer_width(Some(kind)) * 0.5;
        let (lip, roof) = (WALL_HEIGHT, rig::at::LANTERN_ROOF);
        let c = cell_center(p);
        // The flame.
        let heart = |_: Vec3| c + Vec3::Y * rig::at::LANTERN_FLAME;
        // A lantern's lamp light.
        // A lantern that pools its light on the flags burns hotter in its
        // coffer too, and further across it.
        let pooled = self.style.lantern_pool;
        let glow = Glow::Warm.spill() * COFFER_GLOW * (1.0 + 1.5 * pooled);
        let reach = COFFER_REACH.1 * (1.0 + 0.4 * pooled);
        // The colour of the stone at `q`, on a face that looks toward `n`.
        let color = |q: Vec3, n: Vec3| {
            let to = heart(q) - q;
            let near = 1.0 - smoothstep(COFFER_REACH.0, reach, to.length());
            let facing = (to.normalize_or_zero().dot(n)).max(0.0);
            let warm = glow * near * (0.35 + 0.65 * facing);
            // A lantern that pools its light (the catacombs') hangs in a
            // pocket cut up into the rock, its cone turned down: the
            // pocket over the flame is in shade, the flame's warmth on it,
            // never a pale face of the fill's cold over the warm rock
            // round it.
            let pocket = coffer_pocket(pooled, near);
            (self.drift(q, 1) * self.style.ceiling * self.sooted(q) * pocket * (Vec3::ONE + warm))
                .min(Vec3::splat(BAKE_MOST))
        };
        // The cuts of the cell that fall on the coffer, about its middle.
        let cuts: Vec<f32> = CELL_CUTS
            .iter()
            .map(|u| u - 0.5)
            .filter(|u| u.abs() <= half + 1e-4)
            .collect();
        for pair in cuts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            // The roof: the ceiling's own grid, higher up.
            for other in cuts.windows(2) {
                let at = |u: f32, v: f32| c + Vec3::new(u, roof, v);
                let (v0, v1) = (other[0], other[1]);
                let corners = [at(a, v0), at(b, v0), at(b, v1), at(a, v1)];
                let uvs = corners.map(|q| [q.x - c.x + 0.5, 0.5 - (q.z - c.z)]);
                face_rgb(
                    into,
                    corners,
                    uvs,
                    corners.map(|q| color(q, Vec3::NEG_Y)),
                    Vec3::NEG_Y,
                );
            }
            // The sides: each faces the middle.
            for out in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                let along = Vec3::Y.cross(out);
                let at = |s: f32, y: f32| c + out * half + along * s + Vec3::Y * y;
                let mid = (lip + roof) * 0.5;
                for (y0, y1) in [(lip, mid), (mid, roof)] {
                    let corners = [at(a, y0), at(b, y0), at(b, y1), at(a, y1)];
                    let uvs = [
                        [a + 0.5, y0 - lip],
                        [b + 0.5, y0 - lip],
                        [b + 0.5, y1 - lip],
                        [a + 0.5, y1 - lip],
                    ];
                    face_rgb(into, corners, uvs, corners.map(|q| color(q, -out)), -out);
                }
            }
        }
        // A box's four sides about `mid`, `w` wide, between two heights.
        // Where the ceiling's painting spans more cells than one, each
        // corner takes its picture from where it is (along its face, and
        // its height), so a post's face and the lid's in the same plane
        // meet on the same texel; a cell's painting keeps the patch it
        // always had.
        let tint = self.drift(c, 1) * self.style.ceiling;
        let by_place = self.style.paintings.ceiling > 1;
        let mut sides = |mid: Vec3, w: f32, [y0, y1]: [f32; 2], light: f32| {
            for out in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                let along = Vec3::Y.cross(out);
                let at = |s: f32, y: f32| mid.with_y(y) + out * w * 0.5 + along * s * 0.5;
                let corners = [at(-w, y0), at(w, y0), at(w, y1), at(-w, y1)];
                let (u, v) = (0.4, 0.6);
                let uvs = if by_place {
                    corners.map(|q| [0.5 + (q - c).dot(along), v - (q.y - lip)])
                } else {
                    [
                        [u, v],
                        [u + w, v],
                        [u + w, v - (y1 - y0)],
                        [u, v - (y1 - y0)],
                    ]
                };
                face_rgb(into, corners, uvs, [tint * light; 4], out);
            }
        };
        let [cage, hook] = CAGE_SHADE;
        let (wide, lid) = (rig::at::LANTERN_WIDTH, rig::at::LANTERN_LID);
        let corner = (wide - CAGE_POST) * 0.5;
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let at = c + Vec3::new(sx * corner, 0.0, sz * corner);
            sides(at, CAGE_POST, [lip, lid - CAGE_LID], cage);
        }
        sides(c, wide, [lid - CAGE_LID, lid], cage);
        sides(c, CAGE_HOOK, [lid, roof], hook);
        // The lid's underside, lit from right below.
        let under =
            |sx: f32, sz: f32| c + Vec3::new(sx * wide * 0.5, lid - CAGE_LID, sz * wide * 0.5);
        face_rgb(
            into,
            [
                under(-1.0, -1.0),
                under(1.0, -1.0),
                under(1.0, 1.0),
                under(-1.0, 1.0),
            ],
            [
                [0.4, 0.6],
                [0.4 + wide, 0.6],
                [0.4 + wide, 0.6 - wide],
                [0.4, 0.6 - wide],
            ],
            [(tint * CAGE_UNDER_LID).min(Vec3::splat(BAKE_MOST)); 4],
            Vec3::NEG_Y,
        );
    }

    /// The wall of cell `p` toward `dir`, cut into a grid, with a hole
    /// where something is set into it (a recess, a recessed panel, a
    /// window), baked as [`WallBake::light`] has it, and lit in steps round
    /// a warm or an ember glow.
    ///
    /// `tiles`: the face shows the stage's own wall, whose painting may
    /// cover more cells than one (a panel is always a cell's).
    pub fn wall(&self, into: &mut QuadBuilder, p: GridPos, dir: Facing, tiles: bool) {
        let du = if tiles { self.face_du(p, dir) } else { 0.0 };
        self.build_wall(into, &self.wall_bake(p, dir), du);
    }

    /// Where along its painting the wall of `p` toward `dir` lies: on by
    /// one for each cell to the right along the wall.
    pub(crate) fn face_du(&self, p: GridPos, dir: Facing) -> f32 {
        let r = grid_dir(dir.right());
        Self::step(
            p.x * r.x.round() as i32 + p.y * r.z.round() as i32,
            self.style.paintings.wall,
        )
    }

    /// The colour [`wall`](Self::wall) bakes at `u` across the face of `p`
    /// toward `dir` and `y` up it (for what is built flush in it: an
    /// arch's spandrels).
    pub(crate) fn wall_color(&self, p: GridPos, dir: Facing, u: f32, y: f32) -> [f32; 4] {
        self.wall_color_of(p, dir, u, y, false)
    }

    /// The colour [`wall_color`](Self::wall_color) bakes, or (`kept`) the
    /// same stone free of the place's decay ([`WallBake::light_of`]): what
    /// an arch's members take, the one stone in the place that is kept.
    pub(crate) fn wall_color_of(
        &self,
        p: GridPos,
        dir: Facing,
        u: f32,
        y: f32,
        kept: bool,
    ) -> [f32; 4] {
        let bake = self.wall_bake(p, dir);
        let n = -grid_dir(dir);
        let at = bake.left + bake.r * u + Vec3::Y * y;
        (bake.light_of(u, y, kept) * bake.stepped(u, y))
            .min(Vec3::splat(BAKE_MOST))
            .extend(1.0 + self.flame_light(at, n))
            .to_array()
    }

    /// A carved panel laid over the whole wall of `p` toward `dir`
    /// (`PanelForm::Flush`): baked as its wall, its ends as inside corners
    /// and its foot and head a step darker, where it meets the stone round
    /// it.
    pub(crate) fn flush_panel(&self, into: &mut QuadBuilder, p: GridPos, dir: Facing) {
        self.build_wall(into, &self.bake_of(p, dir, true), 0.0);
    }

    /// The face `bake` bakes, its picture `du` cells along its painting.
    fn build_wall(&self, into: &mut QuadBuilder, bake: &WallBake, du: f32) {
        let (across, up) = bake.cuts();
        let hole = bake.hole;
        let n = -grid_dir(bake.dir);
        for j in 0..up.len() - 1 {
            for i in 0..across.len() - 1 {
                let (u0, u1, v0, v1) = (across[i], across[i + 1], up[j], up[j + 1]);
                let (um, vm) = ((u0 + u1) * 0.5, (v0 + v1) * 0.5);
                if hole.is_some_and(|x| (um - 0.5).abs() < x.half && vm > x.sill && vm < x.head) {
                    continue;
                }
                let step = bake.stepped(um, vm);
                let at = |u: f32, y: f32| bake.left + bake.r * u + Vec3::Y * y;
                // With the light the flames on the walls bake into it.
                let color = |u: f32, y: f32| {
                    (bake.light(u, y) * step)
                        .min(Vec3::splat(BAKE_MOST))
                        .extend(1.0 + self.flame_light(at(u, y), n))
                        .to_array()
                };
                into.quad_rgba(
                    [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)],
                    [
                        [u0 + du, 1.0 - v0],
                        [u1 + du, 1.0 - v0],
                        [u1 + du, 1.0 - v1],
                        [u0 + du, 1.0 - v1],
                    ],
                    [color(u0, v0), color(u1, v0), color(u1, v1), color(u0, v1)],
                );
            }
        }
    }

    /// A carved panel set into the wall of `p` toward `dir`
    /// (`PanelForm::Recessed`; its hole is left by [`wall`](Self::wall)):
    /// its reveal (jambs, sill and head) into `into.wall`, in the wall's own
    /// stone and texture, baked as the wall beside it and darker going in;
    /// its back, the carving, into `into.back`, behind a dark hem. The back
    /// shows the face's own part of its picture, at the wall's texel size
    /// (`framed`: the whole picture, frame and all).
    pub(crate) fn panel(&self, into: PanelInto, p: GridPos, dir: Facing, framed: bool) {
        let Some(panel) = self.bays.panel(p, dir) else {
            return;
        };
        let bake = self.wall_bake(p, dir);
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let mid = cell_center(p) + f * 0.5;
        let at = |along: f32, deep: f32, y: f32| mid + r * along + f * deep + Vec3::Y * y;
        let (w, y0, y1, d) = (panel.half, panel.sill, panel.head, panel.depth);
        let uv = |along: f32, y: f32| [along + 0.5, 1.0 - y];
        let lit = |along: f32, y: f32, k: f32| bake.light(along + 0.5, y) * k;
        for side in [-1.0, 1.0] {
            let x = side * w;
            let [front, back] = PANEL_JAMB;
            face_rgb(
                into.wall,
                [at(x, 0.0, y0), at(x, d, y0), at(x, d, y1), at(x, 0.0, y1)],
                [
                    uv(x, y0),
                    uv(x + side * d, y0),
                    uv(x + side * d, y1),
                    uv(x, y1),
                ],
                [
                    lit(x, y0, front),
                    lit(x, y0, back),
                    lit(x, y1, back),
                    lit(x, y1, front),
                ],
                -r * side,
            );
        }
        for (y, [front, back], up) in [(y0, PANEL_SILL_LIGHT, 1.0), (y1, PANEL_HEAD_LIGHT, -1.0)] {
            face_rgb(
                into.wall,
                [at(-w, 0.0, y), at(w, 0.0, y), at(w, d, y), at(-w, d, y)],
                [uv(-w, y), uv(w, y), uv(w, y + up * d), uv(-w, y + up * d)],
                [
                    lit(-w, y, front),
                    lit(w, y, front),
                    lit(w, y, back),
                    lit(-w, y, back),
                ],
                Vec3::Y * up,
            );
        }
        // The back: a dark hem round its outline, then its field, each flat
        // in its step (the hem's own quads), cut where the wall is.
        let back_uv = |along: f32, y: f32| {
            if framed {
                [(along + w) / (2.0 * w), 1.0 - (y - y0) / (y1 - y0)]
            } else {
                uv(along, y)
            }
        };
        let hem = PANEL_HEM;
        let (a0, a1, b0, b1) = (-w + hem, w - hem, y0 + hem, y1 - hem);
        let mut quad = |x0: f32, x1: f32, z0: f32, z1: f32, k: f32| {
            face_rgb(
                into.back,
                [at(x0, d, z0), at(x1, d, z0), at(x1, d, z1), at(x0, d, z1)],
                [
                    back_uv(x0, z0),
                    back_uv(x1, z0),
                    back_uv(x1, z1),
                    back_uv(x0, z1),
                ],
                [
                    lit(x0, z0, k),
                    lit(x1, z0, k),
                    lit(x1, z1, k),
                    lit(x0, z1, k),
                ],
                -f,
            );
        };
        quad(-w, w, y0, b0, PANEL_OUTLINE);
        quad(-w, w, b1, y1, PANEL_OUTLINE);
        quad(-w, a0, b0, b1, PANEL_OUTLINE);
        quad(a1, w, b0, b1, PANEL_OUTLINE);
        let cuts = |lo: f32, hi: f32, inner: &[f32]| {
            let mut c = vec![lo];
            c.extend(
                inner
                    .iter()
                    .copied()
                    .filter(|v| *v > lo + CUT_APART && *v < hi - CUT_APART),
            );
            c.push(hi);
            c
        };
        let xs = cuts(a0, a1, &[-0.18, 0.0, 0.18]);
        let ys = cuts(b0, b1, &[0.3, 0.5, 0.7]);
        for j in 0..ys.len() - 1 {
            for i in 0..xs.len() - 1 {
                quad(xs[i], xs[i + 1], ys[j], ys[j + 1], PANEL_FIELD);
            }
        }
    }

    /// A window's reveal in the wall of `p` toward `dir` (its glass lies
    /// `WINDOW_DEPTH` back; its hole is left by [`wall`](Self::wall)): its
    /// jambs, sill and head, in the wall's own stone, baked as the wall
    /// beside them and darker going in, the night's cold light on them.
    pub(crate) fn window_reveal(&self, into: &mut QuadBuilder, p: GridPos, dir: Facing) {
        let Some(x) = self.window(p, dir) else {
            return;
        };
        let bake = self.wall_bake(p, dir);
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let mid = cell_center(p) + f * 0.5;
        let at = |along: f32, deep: f32, y: f32| mid + r * along + f * deep + Vec3::Y * y;
        let (w, y0, y1, d) = (x.half, x.sill, x.head, WINDOW_DEPTH);
        let uv = |along: f32, y: f32| [along + 0.5, 1.0 - y];
        // The cold light is brightest high up, as on the stone round it.
        let lit = |along: f32, y: f32, deep: bool| {
            let k = 0.35 + 0.65 * smoothstep(y0, y1, y);
            let inside = SPILL_INSIDE[usize::from(deep)] * k;
            let shade = WINDOW_REVEAL[usize::from(deep)];
            (bake.light(along + 0.5, y) * shade * (Vec3::ONE + Glow::Cold.spill() * inside))
                .min(Vec3::splat(BAKE_MOST))
        };
        for side in [-1.0, 1.0] {
            let s = side * w;
            face_rgb(
                into,
                [at(s, 0.0, y0), at(s, d, y0), at(s, d, y1), at(s, 0.0, y1)],
                [
                    uv(s, y0),
                    uv(s + side * d, y0),
                    uv(s + side * d, y1),
                    uv(s, y1),
                ],
                [
                    lit(s, y0, false),
                    lit(s, y0, true),
                    lit(s, y1, true),
                    lit(s, y1, false),
                ],
                -r * side,
            );
        }
        for (y, up) in [(y0, 1.0), (y1, -1.0)] {
            face_rgb(
                into,
                [at(-w, 0.0, y), at(w, 0.0, y), at(w, d, y), at(-w, d, y)],
                [uv(-w, y), uv(w, y), uv(w, y + up * d), uv(-w, y + up * d)],
                [
                    lit(-w, y, false),
                    lit(w, y, false),
                    lit(w, y, true),
                    lit(-w, y, true),
                ],
                Vec3::Y * up,
            );
        }
    }
}

/// A stage wall's light `y` up it ([`WALL_UP`]): dark at its foot and
/// under the ceiling. What a piece hung on a wall is shaded by at its
/// height, so it takes the stone's light (a cobweb, `props.rs`).
pub(crate) fn wall_up(y: f32) -> f32 {
    WALL_UP
        .windows(2)
        .find(|w| y <= w[1].0)
        .map_or(WALL_UP[5].1, |w| {
            w[0].1 + (w[1].1 - w[0].1) * (y - w[0].0) / (w[1].0 - w[0].0)
        })
}

/// How a wall's light changes `d` from one of its ends: darker into an
/// inside corner, brighter at an outside one.
fn end_light(d: f32, end: End) -> f32 {
    let k = 1.0 - smoothstep(0.0, END_REACH, d);
    match end {
        End::Corner => 1.0 + (IN_CORNER - 1.0) * k,
        End::Edge => 1.0 + (LIT_EDGE - 1.0) * k,
        End::Flush => 1.0,
    }
}

/// How much darker a stage wall is baked `from_corner` along it from an
/// inside corner (1: no darker; [`IN_CORNER`] right in it): what a piece
/// hung in that corner is shaded by, so it takes the stone's light (a
/// cobweb's paint, `prop_view.rs`).
pub(crate) fn corner_shade(from_corner: f32) -> f32 {
    end_light(from_corner, End::Corner)
}

/// How high the underside `pts` (a rib's profile) is, `x` along it.
pub(crate) fn height_at(pts: &[Vec2], x: f32) -> f32 {
    let mut low = WALL_HEIGHT;
    for pair in pts.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        if p.x <= x && x <= q.x {
            let k = if q.x > p.x {
                (x - p.x) / (q.x - p.x)
            } else {
                0.0
            };
            low = low.min(p.y + (q.y - p.y) * k);
        }
    }
    low
}

/// For whatever walks the lanes (`enemies.rs` fits the creatures under it):
/// the lowest underside, `off` from the middle of a lane, of `theme`'s ribs
/// of every weight (a corridor's, a doorway's frame, and beams across rooms
/// one to four cells wide) as `seed` shapes them.
pub fn lowest_rib(theme: Theme, seed: u64, off: f32) -> f32 {
    let style = style(theme);
    let weights = [
        (Weight::Corridor, 1),
        (Weight::Doorway, 1),
        (Weight::Room, 1),
        (Weight::Room, 2),
        (Weight::Room, 3),
        (Weight::Room, 4),
    ];
    let mut low = WALL_HEIGHT;
    for (weight, span) in weights {
        let rib = Rib {
            from: Vec3::ZERO,
            across: Facing::East,
            span,
            weight,
        };
        let profile = rib.profile(&style, seed);
        for lane in 0..span {
            for x in [lane as f32 + 0.5 - off, lane as f32 + 0.5 + off] {
                low = low.min(height_at(&profile, x));
            }
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use zrpg_core::Tile;
    use zrpg_core::dungeon::GenParams;

    /// Run seeds, and depths whose floors are the first of the six stages
    /// in turn (as the rig's tests take them).
    const SEEDS: u64 = 120;
    const DEPTHS: [u32; 6] = [3, 8, 13, 18, 23, 28];

    struct Case {
        run: u64,
        depth: u32,
        seed: u64,
        theme: Theme,
        floor: Floor,
        rig: Vec<Fixture>,
        bays: Bays,
    }

    impl Case {
        fn name(&self) -> String {
            format!("run {} depth {} ({:?})", self.run, self.depth, self.theme)
        }

        fn style(&self) -> Style {
            style(self.theme)
        }

        /// Everything the bays build, in one builder (its recesses' glows
        /// included).
        fn built(&self) -> QuadBuilder {
            let mut all = QuadBuilder::default();
            self.bays.build(&mut all, self.seed);
            for recess in &self.bays.recesses {
                let (mut glow, mut ember) = (QuadBuilder::default(), QuadBuilder::default());
                let into = RecessInto {
                    wall: &mut all,
                    glow: &mut glow,
                    ember: &mut ember,
                };
                add_recess(into, recess);
            }
            all
        }
    }

    /// Every stage floor the tests look at, with its rig and bays as the
    /// game plans them.
    fn cases() -> impl Iterator<Item = Case> {
        let params = GenParams::default();
        (0..SEEDS).flat_map(move |run| {
            DEPTHS.into_iter().map(move |depth| {
                let floor = Floor::for_depth(run, depth, &params);
                let theme = floor.stage.expect("a generated floor has a stage").theme;
                let seed = rig::floor_seed(run, depth);
                let rig = rig::plan(&floor, seed, theme);
                let bays = plan(&floor, seed, theme, &rig);
                Case {
                    run,
                    depth,
                    seed,
                    theme,
                    floor,
                    rig,
                    bays,
                }
            })
        })
    }

    fn overlap(a: &Bounds, b: &Bounds) -> bool {
        a.0.cmplt(b.1).all() && b.0.cmplt(a.1).all()
    }

    /// The box a fixture's solid parts and its flame fill.
    fn fixture_bounds(f: &Fixture) -> Bounds {
        let at = f.anchor();
        let around = |half: Vec3| (at - half, at + half);
        match f.kind {
            // The sconce on its wall, and the flame over its cup.
            Kind::WallTorch | Kind::Candles => {
                let (lo, hi) = around(Vec3::new(0.1, 0.0, 0.1));
                (lo.with_y(level::SCONCE_BOTTOM), hi.with_y(at.y + 0.2))
            }
            // The ledge and its corbel, the candles and their flames.
            Kind::CandleLedge => {
                let (lo, hi) = around(Vec3::splat(rig::at::LEDGE_WIDTH * 0.5));
                (lo.with_y(rig::at::LEDGE_TOP - 0.1), hi.with_y(at.y + 0.1))
            }
            // The candelabrum on its wall, and the flames over its candles.
            Kind::Candelabrum => {
                let (lo, hi) = around(Vec3::new(0.17, 0.0, 0.17));
                (
                    lo.with_y(rig::at::CANDELABRUM_BOTTOM),
                    hi.with_y(at.y + 0.2),
                )
            }
            Kind::Brazier => {
                let (lo, hi) = around(Vec3::splat(rig::at::BRAZIER_WIDTH * 0.5));
                (lo.with_y(0.0), hi.with_y(at.y + 0.25))
            }
            // The cage, from its foot under the ceiling up to the roof of
            // its coffer.
            Kind::CeilingLantern => {
                let (lo, hi) = around(Vec3::splat(rig::at::LANTERN_WIDTH * 0.5));
                (
                    lo.with_y(rig::at::LANTERN_BOTTOM),
                    hi.with_y(rig::at::LANTERN_ROOF),
                )
            }
            // The ring, from its band under the ceiling up to the roof of
            // its coffer.
            Kind::CandleRing => {
                let (lo, hi) = around(Vec3::splat(rig::at::RING_WIDTH * 0.5));
                (
                    lo.with_y(rig::at::RING_BOTTOM),
                    hi.with_y(rig::at::RING_ROOF),
                )
            }
            // The grate, and its beam down to the floor.
            Kind::MoonGrate => {
                let (lo, hi) = around(Vec3::splat(rig::at::GRATE_SIZE * 0.5));
                (lo.with_y(0.6), hi.with_y(WALL_HEIGHT))
            }
            Kind::LavaVent => {
                let (lo, hi) = around(Vec3::splat(rig::at::VENT_SIZE * 0.5));
                (lo.with_y(0.0), hi.with_y(0.1))
            }
            // A slit and its sill and lintel, or a haunted hall's lancet
            // and its sill: whichever reaches further.
            Kind::ColdWindow => {
                use rig::at::{
                    LANCET_HEIGHT, LANCET_MIDDLE, LANCET_WIDTH, WINDOW_HEIGHT, WINDOW_MIDDLE,
                    WINDOW_WIDTH,
                };
                let half = WINDOW_WIDTH.max(LANCET_WIDTH) * 0.5 + 0.04;
                let (lo, hi) = around(Vec3::splat(half));
                let foot =
                    (WINDOW_MIDDLE - WINDOW_HEIGHT * 0.5).min(LANCET_MIDDLE - LANCET_HEIGHT * 0.5);
                let head =
                    (WINDOW_MIDDLE + WINDOW_HEIGHT * 0.5).max(LANCET_MIDDLE + LANCET_HEIGHT * 0.5);
                (lo.with_y(foot - 0.04), hi.with_y(head + 0.04))
            }
            Kind::GhostLight => around(Vec3::splat(0.1)),
            Kind::Arch => around(Vec3::splat(0.05)),
            Kind::Crystal => {
                let (lo, hi) = around(Vec3::splat(rig::at::SHELF_WIDTH * 0.5));
                (lo.with_y(rig::at::SHELF_TOP - 0.04), hi)
            }
        }
    }

    #[test]
    fn bays_are_the_same_every_time() {
        for case in cases().step_by(5) {
            let again = plan(&case.floor, case.seed, case.theme, &case.rig);
            assert_eq!(case.bays, again, "{}", case.name());
            let (a, b) = (case.built(), case.built());
            assert_eq!(a.positions, b.positions, "{}", case.name());
            assert_eq!(a.colors, b.colors, "{}", case.name());
        }
    }

    #[test]
    fn the_ember_deeps_members_are_its_rock_closing_over_the_lane() {
        // The Ember deep's members are its basalt, never squared work laid
        // before it: down a passage and through a doorway at its mouth the
        // rock closes over the lane as a rough cove that springs from low
        // on each wall and rises, broken and uneven, to the soffit over the
        // lane, never the same twice; its posts are columns of many
        // breadths. The way on is ringed in its basalt; and it cuts no slot
        // into its walls, its lava a seam drawn into a wall's columns and
        // laid flush, so the rock runs on into the walls beside.
        let s = style(Theme::EmberDeep);
        assert_eq!(s.form, Form::Columnar);
        assert_eq!((s.proud[0], s.half[0]), (s.proud[1], s.half[1]));
        assert_eq!(s.post_taper, 1.0);
        assert_eq!(s.recesses, 0);
        assert_eq!(panel_form(Theme::EmberDeep), PanelForm::Flush);
        let way = way_style(Some(Theme::EmberDeep));
        assert_eq!((way.form, way.surface), (WayForm::Rough, Surface::Dressed));
        let mut outlines: Vec<Vec<(i32, i32)>> = Vec::new();
        let mut breadths: Vec<i32> = Vec::new();
        for case in cases().filter(|c| c.theme == Theme::EmberDeep).take(3) {
            for rib in case
                .bays
                .ribs
                .iter()
                .filter(|r| matches!(r.weight, Weight::Corridor | Weight::Doorway))
            {
                let pts = rib.profile(&s, case.seed);
                let (first, last) = (pts[0], pts[pts.len() - 1]);
                // Low on the wall at either side...
                for end in [first, last] {
                    assert!(end.y < 0.8, "{}: springs at {end:?}", case.name());
                }
                // ...up to the soffit by the lane's edge, and over it.
                for p in &pts {
                    let from_wall = p.x.min(rib.span as f32 - p.x);
                    if from_wall >= WALL_REACH - 1e-4 {
                        assert!(p.y >= COLUMNAR_SOFFIT - 1e-4, "{}: {p:?}", case.name());
                    }
                }
                // No flat step anywhere under the clearance: no lintel
                // bearing on a jamb, no corbel.
                let flats = pts
                    .windows(2)
                    .filter(|w| (w[1].y - w[0].y).abs() < 1e-4 && w[1].y < CLEAR_MIDDLE - 0.05)
                    .count();
                assert_eq!(flats, 0, "{}: {pts:?}", case.name());
                outlines.push(
                    pts.iter()
                        .map(|p| ((p.x * 1000.0) as i32, (p.y * 1000.0) as i32))
                        .collect(),
                );
            }
            for p in &case.bays.pilasters {
                let cell = GridPos::new(p.foot.x.floor() as i32, p.foot.z.floor() as i32);
                let lump =
                    1.0 + LUMP * (roll(case.seed, cell, SALT_FORM + 3 + p.wall as u64) * 2.0 - 1.0);
                breadths.push((s.half[0] * lump * 1000.0) as i32);
            }
        }
        let n = outlines.len();
        outlines.sort();
        outlines.dedup();
        assert!(
            n > 10 && outlines.len() * 10 >= n * 9,
            "{} outlines of {n}",
            outlines.len()
        );
        breadths.sort();
        breadths.dedup();
        assert!(breadths.len() > 5, "{breadths:?}");
    }

    #[test]
    fn every_stage_gets_its_ribs() {
        let mut ribs: HashMap<Theme, (usize, usize, usize)> = HashMap::new();
        for case in cases() {
            let entry = ribs.entry(case.theme).or_default();
            entry.0 += 1;
            entry.1 += usize::from(!case.bays.ribs.is_empty());
            entry.2 += case.bays.ribs.len();
            // A corridor's rib stands on a pilaster at each end; the only
            // others are the fallen keep's posts framing its oak-boarded
            // faces, each on an edge of one.
            let standing: Vec<&Rib> = case
                .bays
                .ribs
                .iter()
                .filter(|r| r.weight != Weight::Room)
                .collect();
            let under = |p: &Pilaster| {
                standing.iter().any(|r| {
                    [r.from, r.from + grid_dir(r.across)]
                        .iter()
                        .any(|f| (*f - p.foot).with_y(0.0).length() < 1e-4)
                })
            };
            let carried = case.bays.pilasters.iter().filter(|p| under(p)).count();
            assert_eq!(carried, standing.len() * 2, "{}", case.name());
            // Where the stage stands its rooms' beams on piers, there is one
            // under each end of every beam.
            let beam_end = |p: &Pilaster| {
                case.bays
                    .ribs
                    .iter()
                    .filter(|r| r.weight == Weight::Room)
                    .any(|r| {
                        [r.from, r.from + grid_dir(r.across) * r.span as f32]
                            .iter()
                            .any(|f| (*f - p.foot).with_y(0.0).length() < 1e-4)
                    })
            };
            let piers = style(case.theme).piers;
            let beams = case
                .bays
                .ribs
                .iter()
                .filter(|r| r.weight == Weight::Room)
                .count();
            let stood = case.bays.pilasters.iter().filter(|p| beam_end(p)).count();
            if piers {
                assert!(stood >= beams * 2, "{}", case.name());
            }
            let dressing = Dressing::for_theme(case.theme);
            for p in case.bays.pilasters.iter().filter(|p| !under(p)) {
                if piers && beam_end(p) {
                    continue;
                }
                assert_eq!(case.theme, Theme::FallenKeep, "{}: {p:?}", case.name());
                let (f, r) = (grid_dir(p.wall), grid_dir(p.wall.right()));
                let boarded = [-0.5f32, 0.5].iter().any(|&s| {
                    let at = p.foot - f * 0.5 - r * s * 0.5;
                    let cell = GridPos::new(at.x.floor() as i32, at.z.floor() as i32);
                    level::dress_face(&case.floor.map, cell, p.wall, case.seed, &dressing).kind == 2
                });
                assert!(boarded, "{}: {p:?} frames no oak", case.name());
            }
            // And in the keep, every oak-boarded face ends against a post
            // wherever the wall runs on flat past it.
            if case.theme == Theme::FallenKeep {
                let map = &case.floor.map;
                let ways = &case.bays.ways;
                let open = |q: GridPos| {
                    map.is_walkable(q) && q != case.floor.stairs && Some(q) != niche(&case.floor)
                };
                for p in map.positions().filter(|&p| open(p)) {
                    for dir in Facing::ALL {
                        if map.is_walkable(p + dir)
                            || ways.iter().any(|w| w.cell == p && w.dir == dir)
                            || level::dress_face(map, p, dir, case.seed, &dressing).kind != 2
                        {
                            continue;
                        }
                        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
                        for (side, along) in [(dir.left(), -0.5), (dir.right(), 0.5)] {
                            if !open(p + side) || map.is_walkable(p + side + dir) {
                                continue;
                            }
                            let foot = cell_center(p) + f * 0.5 + r * along;
                            assert!(
                                case.bays.pilasters.iter().any(|q| q.wall == dir
                                    && (q.foot - foot).with_y(0.0).length() < BAY_APART),
                                "{}: oak at {p:?} {dir:?} ends bare",
                                case.name()
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(ribs.len(), Theme::ALL.len());
        for (theme, (floors, ribbed, total)) in ribs {
            assert!(
                ribbed * 10 >= floors * 9,
                "{theme:?}: only {ribbed} of {floors} floors have ribs"
            );
            let mean = total as f32 / floors as f32;
            assert!(mean >= 3.0, "{theme:?}: {mean:.1} ribs a floor");
        }
        // Each stage's ribs have their own form.
        let forms: Vec<Form> = Theme::ALL.map(|t| style(t).form).to_vec();
        for (i, a) in forms.iter().enumerate() {
            assert!(!forms[i + 1..].contains(a), "{a:?} twice");
        }
    }

    #[test]
    fn counts_stay_bounded() {
        for case in cases() {
            let map = &case.floor.map;
            let cells = map.positions().filter(|&p| map.is_walkable(p)).count();
            let b = &case.bays;
            assert!(
                b.recesses.len() <= case.style().recesses.min(MAX_RECESSES),
                "{}",
                case.name()
            );
            // Fewer ribs than cells, and no more posts than corners.
            assert!(
                b.ribs.len() <= cells / 2 + 2,
                "{}: {} ribs",
                case.name(),
                b.ribs.len()
            );
            assert!(b.posts.len() <= cells, "{}", case.name());
            assert!(b.damp.len() <= cells / 3, "{}", case.name());
            let quads = case.built().positions.len() / 4;
            assert!(quads <= 60 * cells + 200, "{}: {quads} quads", case.name());
        }
    }

    #[test]
    fn nothing_enters_the_walking_lane() {
        for case in cases() {
            let map = &case.floor.map;
            // Whatever is built below head room keeps within reach of one
            // of its cell's walls (or is set into rock): out of any lane
            // that runs along that wall.
            for p in &case.built().positions {
                let q = Vec3::from(*p);
                let cell = GridPos::new(q.x.floor() as i32, q.z.floor() as i32);
                if q.y >= HEAD_ROOM || !map.is_walkable(cell) {
                    continue;
                }
                let from_walls = |cell: GridPos| {
                    Facing::ALL
                        .into_iter()
                        .filter(|&d| !map.is_walkable(cell + d))
                        .map(|d| 0.5 - (q - cell_center(cell)).dot(grid_dir(d)))
                        .fold(f32::MAX, f32::min)
                };
                // A doorway's frame laps its room's wall by a hair (`LAP`,
                // its capitals a little more): that much of it counts as
                // standing in its corridor, against the corridor's walls.
                let from_wall = Facing::ALL
                    .into_iter()
                    .filter(|&d| {
                        let beyond = cell + d;
                        map.is_walkable(beyond)
                            && 0.5 - (q - cell_center(cell)).dot(grid_dir(d)) < 3.0 * LAP
                    })
                    .map(|d| from_walls(cell + d))
                    .fold(from_walls(cell), f32::min);
                assert!(
                    from_wall <= WALL_REACH + 1e-3,
                    "{}: {p:?} stands {from_wall} from the walls of {cell:?}",
                    case.name()
                );
            }
            // Wall pieces stand about a tenth of a cell proud, no more.
            assert!(case.style().pilaster_reach().0 <= 0.115);
            // A rib over the lane hangs close under the ceiling, the whole
            // width of the lane, and closer over its middle.
            let style = case.style();
            for rib in &case.bays.ribs {
                let profile = rib.profile(&style, case.seed);
                for pair in profile.windows(2) {
                    for k in 0..=20 {
                        let at = pair[0].lerp(pair[1], k as f32 / 20.0);
                        let off = (at.x - at.x.floor() - 0.5).abs();
                        // Between a room's lanes, a pendant: no lower
                        // than anything may hang away from the walls.
                        assert!(
                            at.y >= HEAD_ROOM || at.x.min(rib.span as f32 - at.x) <= WALL_REACH,
                            "{}: {rib:?} at {at}",
                            case.name()
                        );
                        if off <= LANE_HALF + 1e-4 {
                            assert!(
                                at.y >= CLEAR_LANE - 1e-4,
                                "{}: {rib:?} at {at}",
                                case.name()
                            );
                        }
                        if off <= MIDDLE_HALF + 1e-4 {
                            assert!(
                                at.y >= CLEAR_MIDDLE - 1e-4,
                                "{}: {rib:?} at {at}",
                                case.name()
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn ribs_hide_nothing_of_a_creature_within_two_cells() {
        // The eye is half way up, a quarter of a cell behind its cell's
        // centre; a creature stands at a cell's centre one or two cells on.
        // A rib that could hide it is on the cell edge before it; a
        // doorway's frame may stand inside the creature's own cell, nearer
        // to it. As you step, all come nearer together. What hides the
        // most is the lower edge of the rib's far face.
        let eye = crate::view::EYE_HEIGHT;
        for theme in Theme::ALL {
            let style = style(theme);
            for weight in [Weight::Corridor, Weight::Doorway, Weight::Room] {
                let rib = Rib {
                    from: Vec3::ZERO,
                    across: Facing::East,
                    span: if weight == Weight::Room { 3 } else { 1 },
                    weight,
                };
                // How far before the creature the rib's far face is.
                let before = rib.far_face_before(&style);
                assert!(before > 0.0 && before < 0.5, "{theme:?} {weight:?}");
                for seed in 0..20 {
                    let low = rib
                        .profile(&style, seed)
                        .windows(2)
                        .flat_map(|w| (0..=10).map(move |k| w[0].lerp(w[1], k as f32 / 10.0)))
                        .filter(|p| (p.x - p.x.floor() - 0.5).abs() <= MIDDLE_HALF)
                        .map(|p| p.y)
                        .fold(f32::MAX, f32::min);
                    for step in 0..=20 {
                        let to_creature = SEEN_FROM - step as f32 * 0.05;
                        let to_rib = to_creature - before;
                        // The lowest height on the creature the rib covers:
                        // none of it below the ceiling, within a pixel.
                        let hidden_from = eye + (low - eye) * to_creature / to_rib;
                        assert!(
                            hidden_from >= WALL_HEIGHT - HIDDEN_MOST,
                            "{theme:?} {weight:?}: hides a creature from {hidden_from} up, \
                             {to_creature} away"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_stairs_and_their_arch_are_left_alone() {
        for case in cases() {
            let stairs = case.floor.stairs;
            let c = cell_center(stairs);
            let cell = (c - Vec3::new(0.5, 1.0, 0.5), c + Vec3::new(0.5, 2.0, 0.5));
            for solid in case.bays.solids(case.seed) {
                assert!(
                    !overlap(&solid, &cell),
                    "{}: {solid:?} at the stairs",
                    case.name()
                );
            }
            assert!(
                case.bays.recesses.iter().all(|r| r.cell != stairs),
                "{}: a recess at the stairs",
                case.name()
            );
            assert!(!case.bays.damp.contains(&stairs), "{}", case.name());
            // And the sealed arch you arrive through, at the back of the
            // niche: nothing stands before its face, and nothing is set
            // into it.
            let (start, back) = (case.floor.start, case.floor.start_facing.back());
            let f = grid_dir(back);
            let r = grid_dir(back.right());
            let face = cell_center(start) + f * 0.5;
            // As wide as the hole its frame needs (a pilaster in the
            // niche's corner may flank it).
            let o = crate::ways::opening(&way_style(Some(case.theme)), false, case.seed, start);
            let w = o.hole - 0.02;
            let corners = [face - r * w - f * 0.12, face + r * w + Vec3::Y * 0.85];
            let before_it = (
                corners[0].min(corners[1]).with_y(0.0),
                corners[0].max(corners[1]),
            );
            for solid in case.bays.solids(case.seed) {
                assert!(
                    !overlap(&solid, &before_it),
                    "{}: {solid:?} before the arch you arrive through",
                    case.name()
                );
            }
            for set_in in case.bays.recesses.iter().chain(&case.bays.panels) {
                assert!(
                    (set_in.cell, set_in.dir) != (start, back),
                    "{}: set into the arch you arrive through",
                    case.name()
                );
            }
        }
    }

    #[test]
    fn no_pilaster_stands_before_a_niche_or_a_panel() {
        // The one frame through a passage a cell long stands before the
        // middle of its walls: nothing is set into those.
        let (mut framed, mut would_carve) = (0, 0);
        for case in cases() {
            let map = &case.floor.map;
            for x in case.bays.recesses.iter().chain(&case.bays.panels) {
                assert!(
                    !case.bays.framed_through(x.cell, x.dir),
                    "{}: {x:?} behind a pilaster",
                    case.name()
                );
            }
            for x in &case.bays.recesses {
                let way = case.bays.ways.iter().find(|w| w.exit);
                assert!(
                    way.is_none_or(|w| w.cell + w.dir != x.cell + x.dir),
                    "{}: {x:?} opens into the way on's passage",
                    case.name()
                );
            }
            let dressing = Dressing::for_theme(case.theme);
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                for dir in Facing::ALL {
                    if case.bays.framed_through(p, dir) {
                        framed += 1;
                        would_carve +=
                            level::dress_face(map, p, dir, case.seed, &dressing).panel as u32;
                    }
                }
            }
        }
        assert!(framed > 0 && would_carve > 0, "{framed} {would_carve}");
    }

    #[test]
    fn ribs_and_fixtures_do_not_intersect() {
        for case in cases() {
            let solids = case.bays.solids(case.seed);
            for f in &case.rig {
                let own = fixture_bounds(f);
                for solid in &solids {
                    assert!(
                        !overlap(&own, solid),
                        "{}: {f:?} meets {solid:?}",
                        case.name()
                    );
                }
                // What hangs, hangs between the ribs: well clear of each.
                if matches!(f.mount, Mount::Ceiling) {
                    for rib in &case.bays.ribs {
                        let gap = rib.distance(f.anchor()).unwrap_or(f32::MAX);
                        assert!(gap > 0.3, "{}: {f:?} hangs {gap} from {rib:?}", case.name());
                    }
                }
                // No recess shares a cell with a fixture.
                assert!(
                    case.bays.recesses.iter().all(|r| r.cell != f.cell),
                    "{}: a recess beside {f:?}",
                    case.name()
                );
            }
        }
    }

    #[test]
    fn lanterns_and_candle_rings_hang_in_coffers_clear_of_the_lane() {
        use rig::at::{
            LANTERN_BOTTOM, LANTERN_COFFER, LANTERN_FLAME, LANTERN_LID, LANTERN_ROOF, LANTERN_TOP,
            LANTERN_WIDTH,
        };
        // The cage's foot hangs no lower than a rib crosses the lane, and
        // is all of it that is below the ceiling (the level builds it, and
        // nothing above the ceiling); the flame burns over it, under the
        // lid, under the coffer's roof; the coffer has room all round the
        // cage, and its sides fall on the ceiling's own cuts.
        const { assert!(LANTERN_BOTTOM >= CLEAR_MIDDLE) };
        const { assert!(LANTERN_BOTTOM < LANTERN_TOP && LANTERN_TOP < WALL_HEIGHT) };
        const { assert!(WALL_HEIGHT < LANTERN_FLAME && LANTERN_FLAME < LANTERN_LID - CAGE_LID) };
        const { assert!(LANTERN_LID < LANTERN_ROOF) };
        const { assert!(LANTERN_WIDTH + 0.2 < LANTERN_COFFER) };
        let half = LANTERN_COFFER * 0.5;
        assert!(CELL_CUTS.iter().any(|u| (u - (0.5 - half)).abs() < 1e-5));
        assert!(CELL_CUTS.iter().any(|u| (u - (0.5 + half)).abs() < 1e-5));
        // A candle ring hangs the same way: its iron (the lowest of it is
        // its band's underside) no lower than a rib crosses the lane and
        // all under the ceiling, its candles and flames up in the coffer,
        // under its roof, clear of its sides; the coffer on the cuts.
        use rig::at::{
            RING_BAND, RING_BOTTOM, RING_CANDLE_WIDTH, RING_CANDLES, RING_COFFER, RING_PAN,
            RING_ROOF, RING_WIDTH,
        };
        const { assert!(RING_BOTTOM >= CLEAR_MIDDLE) };
        const { assert!(RING_BOTTOM + RING_BAND + RING_PAN <= WALL_HEIGHT) };
        const { assert!(RING_WIDTH * 0.5 + RING_CANDLE_WIDTH + 0.1 < RING_COFFER * 0.5) };
        const { assert!(WALL_HEIGHT < RING_FLAMES && RING_FLAMES + 0.12 < RING_ROOF) };
        let tallest = RING_CANDLES.iter().map(|c| c.0).fold(0.0, f32::max);
        assert!(RING_BOTTOM + RING_BAND + RING_PAN + tallest + 0.15 < RING_ROOF);
        let half_ring = RING_COFFER * 0.5;
        assert!(
            CELL_CUTS
                .iter()
                .any(|u| (u - (0.5 - half_ring)).abs() < 1e-5)
        );
        assert!(
            CELL_CUTS
                .iter()
                .any(|u| (u - (0.5 + half_ring)).abs() < 1e-5)
        );
        let coffered = |rig: &[Fixture], p: GridPos| {
            rig.iter()
                .any(|g| matches!(g.kind, Kind::CeilingLantern | Kind::CandleRing) && g.cell == p)
        };
        let (mut lanterns, mut rings) = (0, 0);
        for case in cases() {
            let map = &case.floor.map;
            let style = case.style();
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for f in case
                .rig
                .iter()
                .filter(|f| matches!(f.kind, Kind::CeilingLantern | Kind::CandleRing))
            {
                let ring = f.kind == Kind::CandleRing;
                let (half, roof, light) = if ring {
                    rings += 1;
                    (half_ring, RING_ROOF, rig::at::RING_LIGHT)
                } else {
                    lanterns += 1;
                    (half, LANTERN_ROOF, rig::at::LANTERN_LIGHT)
                };
                let c = cell_center(f.cell);
                // It hangs at its cell's middle, its light below it where
                // it always was.
                assert_eq!(f.anchor().with_y(0.0), c, "{}", case.name());
                assert_eq!(f.light_at(), c + Vec3::Y * light);
                assert_eq!(f.light_dir(), Vec3::NEG_Y);
                // No rib reaches under the coffer further than its own
                // thickness: the ribs lie on the cell's edges, or (a frame)
                // just inside one.
                for rib in &case.bays.ribs {
                    if let Some(gap) = rib.distance(c) {
                        let under = half - (gap - rib.thick(&style) * 0.5);
                        assert!(
                            under <= rib.thick(&style) + 0.01,
                            "{}: {rib:?}",
                            case.name()
                        );
                    }
                }
                // A ring's coffer is of the wall's own stone, apart from
                // the ceiling's own surface: both are looked at.
                let (mut built, mut lit) = (QuadBuilder::default(), QuadBuilder::default());
                shade.ceiling(&mut built, &mut lit, f.cell);
                assert_eq!(lit.is_empty(), !ring, "{}", case.name());
                let inside =
                    |q: Vec3| (q.x - c.x).abs() < half - 1e-4 && (q.z - c.z).abs() < half - 1e-4;
                let mut roofed = false;
                let quads = |b: &QuadBuilder| {
                    let (positions, normals) = (b.positions.clone(), b.normals.clone());
                    positions
                        .chunks(4)
                        .map(<[[f32; 3]]>::to_vec)
                        .zip(normals.chunks(4).map(<[[f32; 3]]>::to_vec))
                        .collect::<Vec<_>>()
                };
                for (quad, normals) in quads(&built).into_iter().chain(quads(&lit)) {
                    let (n, mid) = (
                        Vec3::from(normals[0]),
                        quad.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0,
                    );
                    for q in quad.iter().map(|p| Vec3::from(*p)) {
                        // Nothing of the ceiling is left across the coffer,
                        // and nothing of the coffer leaves it or comes
                        // below the ceiling.
                        assert!((q.x - c.x).abs() <= 0.5 + 1e-4 && (q.z - c.z).abs() <= 0.5 + 1e-4);
                        assert!(q.y >= WALL_HEIGHT - 1e-5 && q.y <= roof + 1e-5);
                        if q.y > WALL_HEIGHT + 1e-4 {
                            assert!((q.x - c.x).abs() <= half + 1e-4, "{q}");
                            assert!((q.z - c.z).abs() <= half + 1e-4, "{q}");
                        }
                    }
                    if mid.y <= WALL_HEIGHT + 1e-4 {
                        assert!(!inside(mid), "{}: ceiling at {mid}", case.name());
                        continue;
                    }
                    // The coffer's sides look into it (the cage in its
                    // middle is seen from all round).
                    let out = (mid - c).with_y(0.0);
                    if (out.x.abs().max(out.z.abs()) - half).abs() < 1e-4 {
                        assert!(out.dot(n) < 0.0, "{}: {mid} {n}", case.name());
                    }
                    roofed |= n.y < -0.9 && (mid.y - roof).abs() < 1e-4;
                }
                assert!(roofed, "{}: a coffer without a roof", case.name());
                // The cell beside it keeps its plain ceiling.
                let beside = f.cell + Facing::North;
                let mut plain = QuadBuilder::default();
                shade.ceiling(&mut plain, &mut QuadBuilder::default(), beside);
                if !coffered(&case.rig, beside) {
                    let most = WALL_HEIGHT + 1.5 * super::style(case.theme).vault;
                    assert!(
                        plain
                            .positions
                            .iter()
                            .all(|p| (WALL_HEIGHT..=most).contains(&p[1]))
                    );
                }
            }
        }
        assert!(lanterns > 100, "only {lanterns} lanterns");
        assert!(rings > 20, "only {rings} candle rings");
    }

    #[test]
    fn a_candle_rings_coffer_is_lit_in_steps() {
        // Each face of a ring's coffer is one band of light, flat (no glow
        // airbrushed across it); up its sides the bands step down from the
        // mouth, where the flames burn, to the roof, each about two steps of
        // the place's light (three to a halving) under the one below; the
        // ends of a side are a step under its middle; the roof is no lighter
        // than the top band, and darker still over the ring. Its chain is
        // iron links up the middle, turned a quarter each, darker than any
        // band.
        let luma = |c: [f32; 4]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let mut rings = 0;
        for case in cases().filter(|c| c.theme == Theme::Crypt).take(12) {
            let shade = Shade::new(&case.floor.map, &case.bays, case.seed, &case.rig).unwrap();
            for f in case.rig.iter().filter(|f| f.kind == Kind::CandleRing) {
                rings += 1;
                let (mut ceiling, mut walls) = (QuadBuilder::default(), QuadBuilder::default());
                shade.ceiling(&mut ceiling, &mut walls, f.cell);
                let c = cell_center(f.cell);
                let half = rig::at::RING_COFFER * 0.5;
                // (height of its foot, light) of each side face, by side and
                // column; the roof's lights; the chain's.
                let mut sides: HashMap<[i32; 3], Vec<(f32, f32)>> = HashMap::new();
                let (mut roof, mut chain) = (Vec::new(), Vec::new());
                for (quad, colors) in walls.positions.chunks(4).zip(walls.colors.chunks(4)) {
                    assert!(
                        colors.iter().all(|k| k == &colors[0]),
                        "{}: a face of the coffer is not one band: {colors:?}",
                        case.name()
                    );
                    let light = luma(colors[0]);
                    let q: Vec<Vec3> = quad.iter().map(|p| Vec3::from(*p)).collect();
                    let mid = q.iter().sum::<Vec3>() / 4.0 - c;
                    let foot = q.iter().map(|p| p.y).fold(f32::MAX, f32::min);
                    if (mid.y - rig::at::RING_ROOF).abs() < 1e-4 {
                        roof.push((mid, light));
                    } else if mid.x.abs().max(mid.z.abs()) > half - 1e-3 {
                        let key = [mid.x, mid.z, mid.x.abs() + mid.z.abs()]
                            .map(|v| (v * 100.0).round() as i32);
                        sides.entry(key).or_default().push((foot, light));
                    } else {
                        chain.push((mid, light));
                    }
                }
                assert_eq!(sides.len(), 16, "{}: four columns to a side", case.name());
                let bands = RING_BANDS.len();
                let mouth =
                    |column: &Vec<(f32, f32)>| column.iter().map(|b| b.1).fold(0.0, f32::max);
                for column in sides.values_mut() {
                    column.sort_by(|a, b| a.0.total_cmp(&b.0));
                    assert_eq!(column.len(), bands, "{}", case.name());
                    assert!((column[0].0 - WALL_HEIGHT).abs() < 1e-4);
                    for pair in column.windows(2) {
                        let step = pair[1].1 / pair[0].1;
                        assert!(
                            (0.55..=0.85).contains(&step),
                            "{}: a band {step} of the one below",
                            case.name()
                        );
                    }
                }
                let brightest = sides.values().map(mouth).fold(0.0, f32::max);
                for (key, column) in &sides {
                    // The middle columns are at the full light; the ends a
                    // step under.
                    let along = (key[0].abs().min(key[1].abs())) as f32 / 100.0;
                    let k = mouth(column) / brightest;
                    if along < RING_SIDE_MIDDLE {
                        assert!(k > 0.97, "{}: {key:?} {k}", case.name());
                    } else {
                        assert!((0.7..0.9).contains(&k), "{}: {key:?} {k}", case.name());
                    }
                }
                let top = sides.values().map(|c| c[bands - 1].1).fold(0.0, f32::max);
                assert_eq!(roof.len(), 16, "{}: the roof", case.name());
                for (mid, light) in &roof {
                    let over = mid.x.abs() < RING_SIDE_MIDDLE && mid.z.abs() < RING_SIDE_MIDDLE;
                    let most = if over { top * 0.7 } else { top * 1.001 };
                    assert!(*light <= most, "{}: the roof at {mid}", case.name());
                }
                // The chain: up the middle, from the mouth to the roof, its
                // links each turned a quarter from the last.
                assert!(!chain.is_empty(), "{}: no chain", case.name());
                let darkest = sides
                    .values()
                    .flatten()
                    .map(|b| b.1)
                    .fold(f32::MAX, f32::min);
                for (mid, light) in &chain {
                    assert!(mid.x.abs() < 0.03 && mid.z.abs() < 0.03, "{mid}");
                    assert!(
                        *light < darkest,
                        "{}: a link lighter than the stone",
                        case.name()
                    );
                }
                let links = chain.len() / 4;
                assert!(links >= 6, "{}: {links} links", case.name());
            }
        }
        assert!(rings > 5, "only {rings} rings");
    }

    #[test]
    fn a_candle_rings_flames_show_from_two_to_four_cells_off() {
        // Its candles are burnt low, so its flames burn in the coffer's
        // mouth: looking straight at the ring down either axis, from the
        // eye (as `view.rs` sets it) one to four cells off, the foot of a
        // flame and the lowest quarter of its picture (where its core
        // burns) stand below the line that grazes the coffer's near lip
        // for every flame from one cell off, seven from two, five from
        // three, three from four.
        use crate::view::{EYE_BACK, EYE_HEIGHT};
        use rig::at::{FLAME_HEIGHT, RING_BAND, RING_BOTTOM, RING_CANDLES, RING_COFFER, RING_PAN};
        let top = RING_BOTTOM + RING_BAND + RING_PAN;
        let near = RING_COFFER * 0.5;
        for (cells, least) in [(1, 8), (2, 7), (3, 5), (4, 3)] {
            for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
                // How far the eye is from the ring's middle, along the view.
                let eye = cells as f32 + EYE_BACK;
                let lip = eye - near;
                let shown = RING_CANDLES
                    .iter()
                    .enumerate()
                    .filter(|&(i, &(tall, size))| {
                        let (x, z) = rig::at::ring_corner(i);
                        let along = eye + sign * [x, z][axis];
                        let height = top + tall + FLAME_HEIGHT * size * 0.25;
                        let grazing = EYE_HEIGHT + (WALL_HEIGHT - EYE_HEIGHT) * along / lip;
                        height <= grazing
                    })
                    .count();
                assert!(
                    shown >= least,
                    "{cells} cells off along axis {axis} ({sign}): {shown} flames show"
                );
            }
        }
    }

    #[test]
    fn flames_show_past_the_pilasters() {
        // From the middle of a lane along its wall, up to six cells on,
        // the line to a wall flame's heart passes in front of every
        // pilaster on that wall. (A crystal on its shelf or a window's
        // glass, flat to the wall, may be half hidden from so shallow an
        // angle, as they are by the wall's own corners.)
        for case in cases() {
            let style = case.style();
            for f in &case.rig {
                let Mount::Wall(dir) = f.mount else {
                    continue;
                };
                if !matches!(
                    f.kind,
                    Kind::WallTorch
                        | Kind::Candles
                        | Kind::CandleLedge
                        | Kind::Candelabrum
                        | Kind::GhostLight
                ) {
                    continue;
                }
                let (fwd, right) = (grid_dir(dir), grid_dir(dir.right()));
                let heart = f.anchor();
                let out = |p: Vec3| (cell_center(f.cell) + fwd * 0.5 - p).dot(fwd);
                for pilaster in case.bays.pilasters.iter().filter(|p| p.wall == dir) {
                    if out(pilaster.foot).abs() > 0.01 {
                        continue;
                    }
                    // You stand half a cell out from the wall, past the
                    // pilaster by so many half cells.
                    let along = (pilaster.foot - heart).dot(right).abs();
                    let reach = style.proud_at(heart.y, pilaster.height);
                    for halves in 1..=12 {
                        let k = along / (along + halves as f32 * 0.5);
                        let line_out = out(heart) + (0.5 - out(heart)) * k;
                        assert!(
                            line_out > reach,
                            "{}: {pilaster:?} hides {f:?} from {halves} half cells on",
                            case.name()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_haunted_halls_and_the_keep_burn_votives_and_they_keep_their_place() {
        // Flames with no light of their own: candelabra in the haunted
        // halls, torches in sconces in the fallen keep; a dozen a floor at
        // most, on plain wall (or the second wall) that holds nothing else,
        // never two side by side (the keep's further apart), never next to
        // a flame of the rig's; and most floors of either have some.
        let dressing = |t: Theme| Dressing::for_theme(t);
        let (mut floors, mut with) = (0, 0);
        for case in cases() {
            let (map, bays) = (&case.floor.map, &case.bays);
            if !matches!(case.theme, Theme::Haunted | Theme::FallenKeep) {
                assert!(bays.votives.is_empty(), "{}", case.name());
                assert!(bays.niche_flames.is_empty(), "{}", case.name());
                continue;
            }
            assert_eq!(
                bays.votive_torches(),
                case.theme == Theme::FallenKeep,
                "{}",
                case.name()
            );
            let (spacing, clear) = if bays.votive_torches() {
                (TORCH_VOTIVE_SPACING, TORCH_VOTIVE_CLEAR)
            } else {
                (VOTIVE_SPACING, VOTIVE_CLEAR)
            };
            floors += 1;
            with += usize::from(!bays.votives.is_empty());
            assert!(
                bays.votives.len() <= case.style().votives,
                "{}",
                case.name()
            );
            for (i, &(p, dir)) in bays.votives.iter().enumerate() {
                assert!(
                    map.is_walkable(p) && !map.is_walkable(p + dir),
                    "{}",
                    case.name()
                );
                assert!(p != case.floor.stairs, "{}", case.name());
                let face = level::dress_face(map, p, dir, case.seed, &dressing(case.theme));
                // Plain wall, or a hanging that gives way to it.
                assert!(
                    face.kind <= 1 || face.panel,
                    "{}: a votive on wall kind {}",
                    case.name(),
                    face.kind
                );
                assert!(bays.recess(p, dir).is_none(), "{}", case.name());
                assert!(
                    !case
                        .rig
                        .iter()
                        .any(|f| f.cell == p && f.mount == Mount::Wall(dir)),
                    "{}: a votive on a fixture's wall",
                    case.name()
                );
                for f in case
                    .rig
                    .iter()
                    .filter(|f| f.kind.motion() == rig::Motion::Flicker)
                {
                    assert!(f.cell.manhattan(p) >= clear, "{}", case.name());
                }
                for &(q, _) in &bays.votives[i + 1..] {
                    assert!(q.manhattan(p) >= spacing, "{}", case.name());
                }
                // Props keep clear of it.
                assert!(!bays.wall_clear(p, dir, 0.0, 0.05), "{}", case.name());
            }
        }
        assert!(
            with * 10 >= floors * 9,
            "votives on only {with} of {floors} floors"
        );
    }

    #[test]
    fn the_keeps_rooms_end_on_torches_left_burning_by_their_doors() {
        // The fallen keep's torches left burning stand first by a doorway
        // out of a room, on the room's wall beside it (on most floors one
        // does), so a view across a room ends on the way out, lit. Each
        // bakes its fire into the slate round it and lays a pool on the
        // flags before it: hot by the torch, still warm a stride along the
        // wall, little two cells off.
        let (mut floors, mut by_door) = (0, 0);
        for case in cases().filter(|c| c.theme == Theme::FallenKeep) {
            let (map, bays) = (&case.floor.map, &case.bays);
            floors += 1;
            let rooms: Vec<GridPos> = rig::rooms(map).concat();
            let beside_door = |p: GridPos, dir: Facing| {
                rooms.contains(&p)
                    && [dir.left(), dir.right()]
                        .iter()
                        .any(|&s| rooms.contains(&(p + s)) && map.is_walkable(p + s + dir))
            };
            by_door += usize::from(bays.votives.iter().any(|&(p, d)| beside_door(p, d)));
            let shade = Shade::new(map, bays, case.seed, &case.rig).unwrap();
            for &(p, dir) in &bays.votives {
                let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
                let flame = rig::sconce_flame(p, dir);
                let wall = cell_center(p) + f * 0.5;
                let n = -f;
                let hot = shade.flame_light(wall + Vec3::Y * (flame.y - 0.15), n);
                let along = shade.flame_light(wall + r * 0.6 + Vec3::Y * 0.4, n);
                let off = shade.flame_light(wall + r * 2.0 + Vec3::Y * 0.4, n);
                assert!(hot > 2.0, "{}: {hot}", case.name());
                assert!(along > 0.3, "{}: {along}", case.name());
                // (Another torch's light may reach there, round a corner.)
                assert!(off < hot * 0.15, "{}: {off} against {hot}", case.name());
                let before = cell_center(p) + f * VOTIVE_POOL_AT;
                assert!(shade.pool_light(before) > 0.5, "{}", case.name());
            }
        }
        assert!(floors > 0);
        assert!(
            by_door * 10 >= floors * 6,
            "a torch by a room's door on only {by_door} of {floors} floors"
        );
    }

    #[test]
    fn the_arcades_niches_hold_candles_on_their_sills() {
        // A flame on each of the two sills of every blind arcade in the
        // haunted halls that holds nothing else: in its wall's plane but a
        // hand's breadth out, over its sill, inside its cell.
        for case in cases().filter(|c| c.theme == Theme::Haunted) {
            let flames = &case.bays.niche_flames;
            assert_eq!(flames.len() % 2, 0, "{}", case.name());
            for f in flames {
                let cell = GridPos::new(f.x.floor() as i32, f.z.floor() as i32);
                assert!(case.floor.map.is_walkable(cell), "{}: {f:?}", case.name());
                assert!((0.2..0.35).contains(&f.y), "{}: {f:?}", case.name());
            }
        }
    }

    #[test]
    fn every_stage_bakes_its_flames_into_the_stone() {
        // In the crypt (its candle ledges), the haunted halls (their
        // candles), the tombs (their braziers, torches and the stubs in
        // their offering niches), the catacombs (their torches and the
        // stubs in their burial shelves), the Ember deep (its vents and
        // torches) and the fallen keep (its torches left burning) the stone
        // and the flags right by a flame are baked hot, and those far from
        // any are not.
        for case in cases() {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            let mut all = QuadBuilder::default();
            let mut wet = QuadBuilder::default();
            let mut coffers = QuadBuilder::default();
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                shade.floor(&mut all, &mut wet, p);
                shade.ceiling(&mut all, &mut coffers, p);
                for dir in Facing::ALL {
                    if !map.is_walkable(p + dir) {
                        shade.wall(&mut all, p, dir, true);
                    }
                }
            }
            all.colors.extend(&wet.colors);
            all.colors.extend(&coffers.colors);
            let baked = all.colors.iter().filter(|c| c[3] > 1.0).count();
            if case.theme == Theme::Tombs {
                // Every brazier and torch of its rig is among its flames.
                let fires = case
                    .rig
                    .iter()
                    .filter(|f| matches!(f.kind, Kind::Brazier | Kind::WallTorch))
                    .count();
                assert!(shade.flames.len() >= fires, "{}", case.name());
            }
            if shade.flames.is_empty() {
                continue;
            }
            assert!(baked > 0, "{}: no light baked by its flames", case.name());
            // Right behind a flame its wall is hot; a cell off it is not.
            let (at, _) = shade.flames[0];
            let n = Vec3::Y;
            assert!(
                shade.flame_light(at - Vec3::Y * 0.2, n) > 1.0,
                "{}",
                case.name()
            );
            assert_eq!(shade.flame_light(at + Vec3::new(500.0, 0.0, 500.0), n), 0.0);
        }
    }

    #[test]
    fn a_floor_reaches_every_edge_of_its_cell() {
        // Extra cuts round a flame may merge with the cell's own, but never
        // take an edge with them: a floor that stopped short of one would
        // leave a slit beside the wall.
        for case in cases() {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for y in 0..map.height() {
                for x in 0..map.width() {
                    let p = GridPos::new(x, y);
                    if !map.is_walkable(p) {
                        continue;
                    }
                    for cuts in shade.floor_cuts(p) {
                        assert_eq!(
                            (cuts.first(), cuts.last()),
                            (Some(&0.0), Some(&1.0)),
                            "{} at {p:?}: {cuts:?}",
                            case.name()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_vault_round_a_moon_grate_catches_the_night() {
        // In the haunted halls the vault right by a grate is baked bluer
        // than it would be without the grate; no other stage bakes any.
        for case in cases() {
            assert_eq!(case.style().grate_spill > 0.0, case.theme == Theme::Haunted);
            if case.theme != Theme::Haunted {
                continue;
            }
            let Some(grate) = case.rig.iter().find(|f| f.kind == Kind::MoonGrate) else {
                continue;
            };
            let blue = |rig: &[Fixture]| {
                let shade = Shade::new(&case.floor.map, &case.bays, case.seed, rig).unwrap();
                let mut ceiling = QuadBuilder::default();
                shade.ceiling(&mut ceiling, &mut QuadBuilder::default(), grate.cell);
                ceiling
                    .colors
                    .iter()
                    .map(|c| c[2] - c[0])
                    .fold(f32::MIN, f32::max)
            };
            let without: Vec<Fixture> = case.rig.iter().filter(|f| *f != grate).copied().collect();
            let (with, bare) = (blue(&case.rig), blue(&without));
            assert!(with > bare + 0.05, "{}: {with} against {bare}", case.name());
        }
    }

    #[test]
    fn the_haunted_halls_lay_their_floor_by_place() {
        // Their ground's painting spans two cells each way and is laid by
        // its place on the floor: a floor's UVs are its place (its material
        // shows a cell's worth of the painting per unit), and a step shows
        // as much of it as a cell of floor does. The crypt's and the
        // tombs' paintings are two cells each (the Ember deep's and the
        // catacombs' walls four), stepped through
        // from cell to cell, their steps showing all of their flags'
        // painting; every other stage's are a cell's.
        for theme in Theme::ALL {
            let p = paintings(theme);
            let want = match theme {
                Theme::Haunted => Paintings {
                    ground: 2,
                    by_place: true,
                    ..Paintings::CELL
                },
                Theme::Crypt | Theme::Tombs => Paintings {
                    wall: 2,
                    ground: 2,
                    ceiling: 2,
                    by_place: false,
                    steps: 2,
                },
                // Four metres of the Ember deep's columns, so its vein of
                // lava comes round no oftener; four of the catacombs' rock,
                // so its rows of graves come round no oftener.
                Theme::EmberDeep | Theme::Catacombs => Paintings {
                    wall: 4,
                    ground: 2,
                    ceiling: 2,
                    by_place: false,
                    steps: 2,
                },
                _ => Paintings::CELL,
            };
            assert_eq!(p, want, "{theme:?}");
        }
        let mut laid = 0;
        for case in cases().filter(|c| c.theme == Theme::Haunted).take(4) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            let (mut dry, mut wet) = (QuadBuilder::default(), QuadBuilder::default());
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                shade.floor(&mut dry, &mut wet, p);
            }
            for b in [&dry, &wet] {
                for (q, uv) in b.positions.iter().zip(&b.uvs) {
                    assert_eq!(*uv, [q[0], q[2]], "{}", case.name());
                    laid += 1;
                }
            }
        }
        assert!(laid > 0);
    }

    #[test]
    fn the_haunted_halls_grates_hold_lamps_and_their_lancets_light_the_stone() {
        // Only the haunted halls have grates that glow warm, and lancets
        // whose light is baked on the stone round them.
        for theme in Theme::ALL {
            let s = style(theme);
            assert_eq!(s.warm > 0.0, theme == Theme::Haunted, "{theme:?}");
            assert_eq!(s.lancet_spill > 0.0, theme == Theme::Haunted, "{theme:?}");
        }
        let (mut warm, mut cold, mut lit) = (0, 0, 0);
        for case in cases().filter(|c| c.theme == Theme::Haunted) {
            for r in &case.bays.recesses {
                match (r.glow, r.lamp()) {
                    // A warm grate's lamp stands behind its bars, on its
                    // sill, inside its opening.
                    (Glow::Warm, Some(foot)) => {
                        warm += 1;
                        let (f, side) = (grid_dir(r.dir), grid_dir(r.dir.right()));
                        let face = cell_center(r.cell) + f * 0.5;
                        let deep = (foot - face).dot(f);
                        assert!(deep > BAR_SET && deep < r.depth, "{}: {r:?}", case.name());
                        assert!((foot - face).dot(side).abs() < r.half);
                        assert!(foot.y > r.sill && foot.y < r.head, "{}", case.name());
                    }
                    (Glow::Warm, None) => panic!("{}: a warm grate, no lamp", case.name()),
                    (_, Some(_)) => panic!("{}: a lamp in {r:?}", case.name()),
                    (glow, None) => cold += usize::from(glow == Glow::Cold),
                }
            }
            // The wall a lancet is set in is baked bluer than it would be
            // without it.
            let Some(window) = case
                .rig
                .iter()
                .find(|f| f.kind == Kind::ColdWindow && matches!(f.mount, Mount::Wall(_)))
            else {
                continue;
            };
            let Mount::Wall(dir) = window.mount else {
                unreachable!()
            };
            let blue = |rig: &[Fixture]| {
                let shade = Shade::new(&case.floor.map, &case.bays, case.seed, rig).unwrap();
                let mut wall = QuadBuilder::default();
                shade.wall(&mut wall, window.cell, dir, true);
                wall.colors
                    .iter()
                    .map(|c| c[2] - c[0])
                    .fold(f32::MIN, f32::max)
            };
            let without: Vec<Fixture> = case.rig.iter().filter(|f| *f != window).copied().collect();
            let (with, bare) = (blue(&case.rig), blue(&without));
            assert!(with > bare + 0.08, "{}: {with} against {bare}", case.name());
            lit += 1;
        }
        assert!(warm > 0 && cold > 0, "{warm} warm and {cold} cold grates");
        assert!(lit > 0, "no lancet on any haunted floor");
    }

    #[test]
    fn recesses_are_few_and_on_plain_whole_walls() {
        let mut glowing: HashMap<Theme, usize> = HashMap::new();
        let (mut total, mut views) = (0, 0);
        for case in cases() {
            let map = &case.floor.map;
            let dressing = Dressing::for_theme(case.theme);
            let style = case.style();
            for (i, r) in case.bays.recesses.iter().enumerate() {
                assert!(!map.is_walkable(r.cell + r.dir), "{}: {r:?}", case.name());
                assert!(
                    level::mid_wall(map, r.cell, r.dir),
                    "{}: {r:?}",
                    case.name()
                );
                let face = level::dress_face(map, r.cell, r.dir, case.seed, &dressing);
                assert_eq!(face.kind, 0, "{}: {r:?} on a dressed wall", case.name());
                assert!((r.cell, r.dir) != (case.floor.stairs, case.floor.stairs_dir));
                for other in &case.bays.recesses[i + 1..] {
                    assert!(r.cell.manhattan(other.cell) >= RECESS_SPACING);
                }
                // It fits its wall, between the pilasters, and stays in
                // its own rock.
                assert!(r.half < 0.5 - style.half[0] - 0.05 && r.depth < 0.3);
                assert!(r.sill > 0.0 && r.head < HEAD_ROOM && r.sill < r.head);
                assert!(!case.bays.wall_clear(r.cell, r.dir, 0.0, 0.0));
                if r.glow != Glow::None {
                    // The stage's own glow, or a warm one where it has a
                    // warm share (the haunted halls' lamp-lit grates).
                    let warm = style.warm > 0.0 && r.glow == Glow::Warm;
                    assert!(r.glow == style.glow.1 || warm, "{}: {r:?}", case.name());
                    *glowing.entry(case.theme).or_default() += 1;
                }
                // One that ends a long straight view glows, where the
                // stage's recesses ever do: a lit thing to walk toward.
                let seen = (1..RECESS_VIEW).all(|k| {
                    let back = (0..k).fold(r.cell, |p, _| p + r.dir.back());
                    map.is_walkable(back)
                });
                if seen {
                    views += 1;
                    assert_eq!(r.glow != Glow::None, style.glow.0 > 0.0, "{}", case.name());
                }
                // A shrine ends a long view, where the stage has shrines,
                // and is of their size; every other recess is a niche.
                assert_eq!(
                    r.shrine,
                    seen && style.shrine.is_some(),
                    "{}: {r:?}",
                    case.name()
                );
                let size = if r.shrine {
                    style.shrine.unwrap()
                } else {
                    style.recess_size
                };
                assert_eq!([r.half, r.sill, r.head, r.depth], size, "{}", case.name());
                total += 1;
            }
        }
        assert!(total > 0);
        // Many of them end such a view: those are placed first.
        assert!(views * 3 >= total, "only {views} of {total} end a view");
        // Cold light behind the bars in the haunted halls and the fallen
        // keep, embers in the ember deep's fissures, a lamp's warmth in
        // some of the tombs' niches, candle stubs in most of the crypt's
        // burial shelves and in some of the catacombs', and nowhere else.
        for theme in Theme::ALL {
            let glows = glowing.get(&theme).copied().unwrap_or(0) > 0;
            // (The Ember deep cuts none: its lava rises through its rock,
            // a seam drawn into a wall's drums, never a lit slot.)
            let should = matches!(
                theme,
                Theme::Haunted | Theme::FallenKeep | Theme::Tombs | Theme::Crypt | Theme::Catacombs
            );
            assert_eq!(glows, should, "{theme:?}");
        }
    }

    #[test]
    fn faces_point_out_of_what_they_bound() {
        // Every face of a rib, pilaster or post can be seen from the open
        // side: a little way along its normal is inside a walkable cell and
        // not inside the piece itself.
        for case in cases().step_by(9) {
            let map = &case.floor.map;
            let mut b = QuadBuilder::default();
            case.bays.build(&mut b, case.seed);
            for (ps, ns) in b.positions.chunks(4).zip(b.normals.chunks(4)) {
                let mid = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                let n = Vec3::from(ns[0]);
                let out = mid + n * 0.03;
                let cell = GridPos::new(out.x.floor() as i32, out.z.floor() as i32);
                assert!(
                    map.is_walkable(cell) && out.y < WALL_HEIGHT && out.y > 0.0,
                    "{}: a face at {mid} looks into rock ({n})",
                    case.name()
                );
            }
        }
    }

    #[test]
    fn paintings_run_on_from_cell_to_cell() {
        // A stage whose wall, floor and ceiling paintings cover more cells
        // than one steps on through them (or, a ground laid by its place,
        // takes the floor's own coordinates): where two cells' floors or
        // ceilings, or two stretches of one wall, share a point, their
        // texture coordinates there differ by whole paintings (so the
        // picture runs on across the join), and neighbours show different
        // parts of it. Where a painting is a cell's, every face keeps the
        // coordinates it always had: 0 to 1.
        let mut stepped = 0;
        for case in cases().step_by(7) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            let paint = paintings(case.theme);
            let (mut floor, mut wet, mut ceiling, mut walls, mut panels) = (
                QuadBuilder::default(),
                QuadBuilder::default(),
                QuadBuilder::default(),
                QuadBuilder::default(),
                QuadBuilder::default(),
            );
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                shade.floor(&mut floor, &mut wet, p);
                shade.ceiling(&mut ceiling, &mut QuadBuilder::default(), p);
                for dir in Facing::ALL {
                    if !map.is_walkable(p + dir) {
                        shade.wall(&mut walls, p, dir, true);
                        shade.wall(&mut panels, p, dir, false);
                    }
                }
            }
            floor.positions.extend(&wet.positions);
            floor.normals.extend(&wet.normals);
            floor.uvs.extend(&wet.uvs);
            // A panel is always a cell's.
            for uv in &panels.uvs {
                assert!(
                    uv.iter().all(|c| (-1e-6..=1.0 + 1e-6).contains(c)),
                    "{uv:?}"
                );
            }
            let built = style(case.theme).vault > 0.0 && style(case.theme).form != Form::Rough;
            for (what, b, n) in [
                ("floor", &floor, paint.ground),
                ("ceiling", &ceiling, paint.ceiling),
                ("wall", &walls, paint.wall),
            ] {
                // The webs of a built vault are each laid from the edge they
                // spring from: their courses meet at the ribs, not at a cell's
                // edges.
                if what == "ceiling" && built {
                    continue;
                }
                let mut seen: HashMap<[i32; 6], [f32; 2]> = HashMap::new();
                for ((p, norm), uv) in b.positions.iter().zip(&b.normals).zip(&b.uvs) {
                    if n == 1 {
                        assert!(
                            uv.iter().all(|c| (-1e-6..=1.0 + 1e-6).contains(c)),
                            "{}: the {what} at {p:?} has {uv:?}",
                            case.name()
                        );
                        continue;
                    }
                    let key = [p[0], p[1], p[2], norm[0], norm[1], norm[2]]
                        .map(|v| (v * 1000.0).round() as i32);
                    let first = *seen.entry(key).or_insert(*uv);
                    for k in 0..2 {
                        let apart = (first[k] - uv[k]).abs();
                        let whole = (apart / n as f32).round() * n as f32;
                        assert!(
                            (apart - whole).abs() < 1e-4,
                            "{}: the {what}'s painting breaks at {p:?}: {first:?} and {uv:?}",
                            case.name()
                        );
                    }
                    stepped += usize::from(uv[0] > 1.0 + 1e-4);
                }
            }
        }
        assert!(stepped > 0, "no face ever showed a painting's second cell");
    }

    #[test]
    fn baked_shade_meets_without_seams() {
        // Where two cells' floors or ceilings, or two stretches of one
        // wall, share a point, they give it the same colour.
        for case in cases().step_by(11) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            let (mut floor, mut wet, mut ceiling, mut walls) = (
                QuadBuilder::default(),
                QuadBuilder::default(),
                QuadBuilder::default(),
                QuadBuilder::default(),
            );
            // Where the stage lights stone in steps, a warm or an ember glow
            // lights its wall and the floor at its foot so, on purpose:
            // those are left out.
            let steps =
                |r: &Recess| integrates(case.theme) && matches!(r.glow, Glow::Warm | Glow::Ember);
            let stepped = |p: GridPos| case.bays.recesses.iter().any(|r| r.cell == p && steps(r));
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                if !stepped(p) {
                    shade.floor(&mut floor, &mut wet, p);
                }
                shade.ceiling(&mut ceiling, &mut QuadBuilder::default(), p);
                for dir in Facing::ALL {
                    let glowing = case.bays.recess(p, dir).is_some_and(steps);
                    if !map.is_walkable(p + dir) && !glowing {
                        shade.wall(&mut walls, p, dir, true);
                    }
                }
            }
            floor.positions.extend(&wet.positions);
            floor.normals.extend(&wet.normals);
            floor.colors.extend(&wet.colors);
            for (what, b) in [("floor", &floor), ("ceiling", &ceiling), ("wall", &walls)] {
                let mut seen: HashMap<[i32; 6], [f32; 4]> = HashMap::new();
                for ((p, n), c) in b.positions.iter().zip(&b.normals).zip(&b.colors) {
                    // Walls that meet in a corner are different surfaces.
                    // (Keyed to a hundredth of a millimetre: a flame's cuts
                    // on one wall may fall within a millimetre of another's
                    // on the next, which are two places, not one.)
                    let key =
                        [p[0], p[1], p[2], n[0], n[1], n[2]].map(|v| (v * 1.0e5).round() as i32);
                    let first = *seen.entry(key).or_insert(*c);
                    // Its shade and its baked flame light (alpha) alike.
                    for k in 0..4 {
                        assert!(
                            (first[k] - c[k]).abs() < 1e-4,
                            "{}: a seam in the {what} at {p:?}: {first:?} and {c:?}",
                            case.name()
                        );
                    }
                    assert!(
                        c[..3].iter().all(|v| (0.0..=BAKE_MOST).contains(v)),
                        "{c:?}"
                    );
                    assert!((1.0..=1.0 + FLAME_MOST).contains(&c[3]), "{c:?}");
                }
            }
        }
    }

    #[test]
    fn the_tombs_niches_are_cut_on_their_walls_courses() {
        // The tombs' wall (tools/make_tombs_stage.py) is laid in courses:
        // its bed joints are whole rows darker than any course's face, at
        // the cornice's soffit (0.86) and the skirting's top (0.085), and
        // between them at an offering niche's head and sill, so a niche is
        // cut from the courses, never across a block. A row covers the
        // heights from its foot to its head; a bed's foot is where an
        // opening's edge lies.
        let kit = &crate::stage_kits::KITS[Theme::Tombs as usize];
        let image = crate::textures::embedded(kit.textures[0]);
        let (w, h) = (image.width() as usize, image.height() as usize);
        let data = image.data.expect("decoded image has data");
        let row: Vec<f32> = (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| {
                        let p = &data[(y * w + x) * 4..];
                        0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
                    })
                    .sum::<f32>()
                    / w as f32
            })
            .collect();
        let mut sorted = row.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted[h / 2];
        // A bed joint and the shaded foot of the course over it, where
        // that is as dark, are one bed: its lowest row.
        let beds: Vec<usize> = (0..h)
            .filter(|&y| row[y] < 0.6 * median && !(y + 1 < h && row[y + 1] < 0.6 * median))
            .collect();
        let foot = |y: usize| 1.0 - (y + 1) as f32 / h as f32;
        let bed_at = |height: f32| {
            beds.iter()
                .any(|&y| (foot(y) - height).abs() < 0.5 / h as f32)
        };
        let covers = |height: f32| {
            beds.iter()
                .any(|&y| (foot(y)..=foot(y) + 1.0 / h as f32).contains(&height))
        };
        assert!(covers(0.86) && covers(0.085), "beds at {beds:?}");
        let [_, sill, head, _] = style(Theme::Tombs).recess_size;
        assert!(
            bed_at(sill) && bed_at(head),
            "{sill}, {head}: beds at {beds:?}"
        );
        // So are its shrines'.
        let [_, sill, head, _] = style(Theme::Tombs).shrine.expect("the tombs have shrines");
        assert!(
            bed_at(sill) && bed_at(head),
            "{sill}, {head}: beds at {beds:?}"
        );
        // Between the cornice and the skirting, the carved band and four
        // courses you can count, and no more: nothing else there is as
        // dark as a joint, row on row.
        let shown = |y: &&usize| (0.07..=0.87).contains(&foot(**y));
        assert_eq!(beds.iter().filter(shown).count(), 6, "{beds:?}");
    }

    #[test]
    fn candle_stubs_stand_inside_their_recesses() {
        // A recess lit by candle stubs holds a few, each standing on its
        // sill, inside its opening and clear of its jambs and its back,
        // its wick below the head; no other recess holds any.
        let mut lit = 0;
        for case in cases() {
            for r in &case.bays.recesses {
                let stubs = r.stubs();
                assert_eq!(stubs.is_empty(), r.glow != Glow::Candle, "{}", case.name());
                assert!(
                    r.glow != Glow::Candle
                        || matches!(case.theme, Theme::Crypt | Theme::Tombs | Theme::Catacombs)
                );
                let (f, right) = (grid_dir(r.dir), grid_dir(r.dir.right()));
                let face = cell_center(r.cell) + f * 0.5;
                for (foot, tall) in stubs {
                    let (deep, along) = ((foot - face).dot(f), (foot - face).dot(right));
                    assert!(deep > 0.05 && deep < r.depth - 0.03, "{deep} into {r:?}");
                    assert!(along.abs() < r.half - 0.03, "{along} along {r:?}");
                    assert!((foot.y - r.sill).abs() < 1e-5);
                    assert!(
                        tall > 0.0 && foot.y + tall + 0.08 < r.head,
                        "{tall} in {r:?}"
                    );
                    lit += 1;
                }
            }
        }
        assert!(lit > 0, "no stubs anywhere");
    }

    #[test]
    fn a_recessed_wall_has_a_hole_the_size_of_its_recess() {
        let mut checked = 0;
        for case in cases().step_by(3) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for r in &case.bays.recesses {
                let mut wall = QuadBuilder::default();
                shade.wall(&mut wall, r.cell, r.dir, true);
                // The wall's quads cover the face but for the recess: their
                // areas add up to the rest of it.
                let area: f32 = wall
                    .positions
                    .chunks(4)
                    .map(|q| {
                        let [a, b, _, d] = [0, 1, 2, 3].map(|i| Vec3::from(q[i]));
                        (b - a).length() * (d - a).length()
                    })
                    .sum();
                let hole = 2.0 * r.half * (r.head - r.sill);
                assert!(
                    (area - (WALL_HEIGHT - hole)).abs() < 1e-4,
                    "{}: {r:?} leaves {area} of its wall",
                    case.name()
                );
                // And none of them lies over the recess.
                let (f, right) = (grid_dir(r.dir), grid_dir(r.dir.right()));
                let mid = cell_center(r.cell) + f * 0.5;
                for q in wall.positions.chunks(4) {
                    let c = q.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                    let along = (c - mid).dot(right).abs();
                    assert!(
                        along > r.half || c.y < r.sill || c.y > r.head,
                        "{}: wall over {r:?}",
                        case.name()
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 50);
    }

    #[test]
    fn shade_gathers_where_surfaces_meet() {
        // A closed room of 3 x 3 with a corridor leaving its east side.
        let mut map = Map::filled(9, 5, Tile::Wall);
        for y in 1..4 {
            for x in 1..4 {
                map.set(GridPos::new(x, y), Tile::Floor);
            }
        }
        for x in 4..8 {
            map.set(GridPos::new(x, 2), Tile::Floor);
        }
        let floor = Floor {
            map,
            start: GridPos::new(2, 2),
            start_facing: Facing::East,
            stairs: GridPos::new(-9, -9),
            stairs_dir: Facing::North,
            enemy_spawns: Vec::new(),
            place: zrpg_core::Place::Dungeon,
            stage: None,
        };
        let bays = plan(&floor, 3, Theme::Crypt, &[]);
        // The corridor (four cells, a dead end) has a frame at its mouth
        // and a rib two cells in; the room has a beam and four posts.
        let weights: Vec<Weight> = bays.ribs.iter().map(|r| r.weight).collect();
        assert_eq!(
            weights.iter().filter(|w| **w == Weight::Doorway).count(),
            1,
            "{bays:?}"
        );
        assert_eq!(
            weights.iter().filter(|w| **w == Weight::Corridor).count(),
            1
        );
        assert_eq!(weights.iter().filter(|w| **w == Weight::Room).count(), 1);
        assert_eq!(bays.posts.len(), 4);
        let rib = bays
            .ribs
            .iter()
            .find(|r| r.weight == Weight::Corridor)
            .unwrap();
        assert!((rib.from.x - 6.0).abs() < 1e-5, "{rib:?}");
        let shade = Shade::new(&floor.map, &bays, 3, &[]).unwrap();
        let mid = GridPos::new(2, 2);
        let c = cell_center(mid);
        // A floor is darker at a wall's foot than out in the room, darker
        // still in a corner; a ceiling is darker than its floor.
        let corner_cell = GridPos::new(1, 1);
        let lit = |p: GridPos, q: Vec3| shade.contact(p, q, FLOOR_CONTACT) * shade.broad(q);
        let open = lit(mid, c);
        let foot = lit(GridPos::new(2, 1), c - Vec3::Z * 1.5);
        let corner = lit(corner_cell, Vec3::new(1.0, 0.0, 1.0));
        assert!(open > foot && foot > corner, "{open} {foot} {corner}");
        // A corridor's floor is darker than a room's, and its ceiling dark
        // beside a rib.
        let lane = GridPos::new(5, 2);
        assert!(lit(lane, cell_center(lane)) < open);
        let mut ceiling = QuadBuilder::default();
        shade.ceiling(&mut ceiling, &mut QuadBuilder::default(), lane);
        let light_at = |x: f32| {
            ceiling
                .positions
                .iter()
                .zip(&ceiling.colors)
                .filter(|(p, _)| (p[0] - x).abs() < 1e-4 && (p[2] - 2.5).abs() < 1e-4)
                .map(|(_, c)| c[1])
                .next()
                .unwrap()
        };
        assert!(light_at(6.0) < light_at(5.5) * 0.8, "under the rib");
    }

    #[test]
    fn a_tombs_doorway_through_a_wall_is_framed_once_and_its_ribs_stand_apart() {
        // In the tombs a passage of a cell or two between two rooms takes
        // one frame through the wall's depth, never two a cell apart (but
        // where a fixture hangs in it), and
        // down a longer passage its ribs stand three cells apart. Every
        // other place still frames both ends of such a passage.
        let (mut once, mut twice) = (0, 0);
        for case in cases() {
            let tombs = case.theme == Theme::Tombs;
            let ribs = &case.bays.ribs;
            for (i, a) in ribs.iter().enumerate() {
                for b in &ribs[i + 1..] {
                    if a.across != b.across || a.span != 1 || b.span != 1 {
                        continue;
                    }
                    // Parallel, on one line down a passage, this far apart.
                    let d = a.from - b.from;
                    let (along, aside) = if a.across == Facing::East {
                        (d.z.abs(), d.x.abs())
                    } else {
                        (d.x.abs(), d.z.abs())
                    };
                    if aside > 1e-3 {
                        continue;
                    }
                    let doors = a.weight == Weight::Doorway && b.weight == Weight::Doorway;
                    if doors && along < 1.0 {
                        if tombs {
                            // Only where a fixture hangs in the passage
                            // between them.
                            let mid = (a.from + b.from) * 0.5;
                            assert!(
                                case.rig.iter().any(|f| {
                                    let c = cell_center(f.cell) - mid;
                                    c.x.abs() < 0.6 && c.z.abs() < 0.6
                                }),
                                "{}: {a:?} {b:?}",
                                case.name()
                            );
                        } else {
                            twice += 1;
                        }
                    }
                    if tombs && a.weight == Weight::Corridor && b.weight == Weight::Corridor {
                        assert!(along > 2.99, "{}: {a:?} {b:?}", case.name());
                    }
                }
                if tombs && a.weight == Weight::Doorway {
                    let f = a.from.x.fract().abs().max(a.from.z.fract().abs());
                    if (f - 0.5).abs() < 1e-3 {
                        once += 1;
                    }
                }
            }
        }
        assert!(once > 0 && twice > 0, "{once} once, {twice} twice");
    }

    #[test]
    fn a_tombs_corridor_alternates_deep_frames_and_plain_beams() {
        // Down the tombs' corridors every other lintel is a plain beam on
        // tall posts, the rest deep frames on corbels (a doorway's always
        // deep), so a passage is no tunnel of one frame; both kinds keep
        // clear of the lane.
        let (mut plain, mut deep) = (0, 0);
        for case in cases().filter(|c| c.theme == Theme::Tombs) {
            let style = case.style();
            for rib in case.bays.ribs.iter().filter(|r| r.span == 1) {
                let pts = rib.profile(&style, case.seed);
                let low = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
                for p in &pts {
                    if p.x.min(1.0 - p.x) > WALL_REACH + 1e-3 {
                        assert!(p.y >= CLEAR_LANE - 1e-4, "{}: {p:?}", case.name());
                    }
                }
                if low >= PLAIN_SPRING - 1e-4 {
                    assert_eq!(rib.weight, Weight::Corridor, "{}", case.name());
                    plain += 1;
                } else if rib.weight == Weight::Corridor {
                    deep += 1;
                }
            }
        }
        assert!(plain > 0 && deep > 0, "{plain} plain, {deep} deep");
    }

    #[test]
    fn the_ember_deeps_vents_light_it_from_below() {
        // Each of the Ember deep's lava vents lays a pool on the plates round
        // it, its own cell brightest and nothing past the pool's reach, and
        // bakes its heat into the stone beside it: the wall's foot by a vent
        // is lit hotter than its top.
        let mut seen = 0;
        for case in cases().filter(|c| c.theme == Theme::EmberDeep) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for f in case.rig.iter().filter(|f| f.kind == Kind::LavaVent) {
                let at = f.anchor().with_y(0.0);
                let near = shade.pool_light(at);
                assert!(near >= 1.0, "{}: {near}", case.name());
                // (Unless another pool lies there: a seam's, or a vent's.)
                let past = at + Vec3::X * (POOL_REACH + 0.5);
                let far = shade.pool_light(past);
                let alone = !shade
                    .pools
                    .iter()
                    .any(|&(q, _)| (q - past).length() < POOL_REACH && (q - at).length() > 0.01);
                assert!(!alone || far < near, "{}: {far} past {near}", case.name());
                for dir in Facing::ALL {
                    if map.is_walkable(f.cell + dir) {
                        continue;
                    }
                    let n = -grid_dir(dir);
                    let wall = cell_center(f.cell) + grid_dir(dir) * 0.5;
                    let foot = shade.flame_light(wall + Vec3::Y * 0.1, n);
                    let top = shade.flame_light(wall + Vec3::Y * 0.9, n);
                    assert!(foot > top && foot > 0.0, "{}: {foot} {top}", case.name());
                    seen += 1;
                }
            }
        }
        assert!(seen > 0, "no vent beside a wall");
    }

    #[test]
    fn the_ember_deeps_seams_light_the_rock_round_them() {
        // A seam of lava rising through a wall (the Ember deep's panel)
        // bakes its heat into the wall beside it, hottest low, and lays a
        // pool on the plates before it that is gone a few cells out: a light
        // in the rock, not a picture on it. No other stage's panels light
        // anything.
        for theme in Theme::ALL {
            assert_eq!(
                style(theme).seam_heat.0 > 0.0,
                theme == Theme::EmberDeep,
                "{theme:?}"
            );
        }
        let (mut seen, mut arches) = (0, 0);
        for case in cases().filter(|c| c.theme == Theme::EmberDeep) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            let drawn: Vec<(GridPos, Facing)> =
                case.bays.panels.iter().map(|p| (p.cell, p.dir)).collect();
            // An arch in a wall that would have held one is no warmer for it.
            let dressing = Dressing::for_theme(case.theme);
            for w in &case.bays.ways {
                let foot = seam_foot(w.cell, w.dir, SEAM_OUT) + Vec3::Y * SEAM_UP;
                let warm = shade.flames.iter().any(|&(at, _)| at.distance(foot) < 0.01);
                assert!(!warm, "{}: a seam's heat in an arch", case.name());
                arches += level::dress_face(map, w.cell, w.dir, case.seed, &dressing).panel as u32;
            }
            for (p, dir) in drawn {
                let n = -grid_dir(dir);
                let wall = cell_center(p) + grid_dir(dir) * 0.5;
                let foot = shade.flame_light(wall + Vec3::Y * 0.12, n);
                let top = shade.flame_light(wall + Vec3::Y * 0.95, n);
                assert!(foot > top && foot > 0.0, "{}: {foot} {top}", case.name());
                let before = seam_foot(p, dir, SEAM_POOL_OUT).with_y(0.0);
                let near = shade.pool_light(before);
                // (Unless another pool lies there: a seam's, or a vent's.)
                let past = before - grid_dir(dir) * (POOL_REACH + 0.2);
                let gone = shade.pool_light(past);
                let alone = !shade.pools.iter().any(|&(q, _)| {
                    (q - past).length() < POOL_REACH && (q - before).length() > 0.01
                });
                assert!(near > 0.0, "{}: {near}", case.name());
                assert!(!alone || near > gone, "{}: {near} {gone}", case.name());
                seen += 1;
            }
        }
        assert!(seen > 10, "{seen} seams");
        assert!(arches > 0, "no arch stands where a seam would");
    }

    #[test]
    fn the_tombs_braziers_lay_pools_on_their_flags() {
        // A brazier's cell is baked brightest, a cell on less, two cells on
        // less again, and the flags past its reach not at all: lit
        // stepping stones with dark between. A shrine lays a smaller pool
        // before it. Only the catacombs' lanterns lay pools too
        // (`the_catacombs_lanterns_pool_on_the_flags_and_light_their_rock`),
        // the Ember deep's vents (`the_ember_deeps_vents_light_it_from_below`)
        // and the fallen keep's torches left burning, before their walls
        // (`the_keeps_rooms_end_on_torches_left_burning_by_their_doors`).
        let mut seen = 0;
        for case in cases() {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            if matches!(case.theme, Theme::Catacombs | Theme::EmberDeep) {
                continue;
            }
            if case.theme == Theme::FallenKeep {
                assert_eq!(
                    shade.pools.len(),
                    case.bays.votives.len(),
                    "{}",
                    case.name()
                );
                continue;
            }
            if case.theme != Theme::Tombs {
                assert!(shade.pools.is_empty(), "{}", case.name());
                continue;
            }
            for f in case.rig.iter().filter(|f| f.kind == Kind::Brazier) {
                let at = f.anchor().with_y(0.0);
                let near = shade.pool_light(at);
                assert!(near >= 1.0, "{}: {near}", case.name());
                assert!(
                    near > shade.pool_light(at + Vec3::X * 3.0),
                    "{}",
                    case.name()
                );
                seen += 1;
            }
            for r in case.bays.recesses.iter().filter(|r| r.shrine) {
                assert!(shade.pool_light(r.shelf().with_y(0.0) - grid_dir(r.dir) * 0.6) > 0.0);
            }
        }
        assert!(seen > 0);
        // One brazier's pool steps down a cell at a time and is gone past
        // its reach.
        let rings: Vec<f32> = (0..4).map(|k| pool_at(k as f32)).collect();
        assert!(rings.windows(2).all(|w| w[0] > w[1]), "{rings:?}");
        assert!(rings[2] > 0.0 && rings[1] < 0.6, "{rings:?}");
        assert_eq!(pool_at(POOL_REACH + 0.01), 0.0);
    }

    #[test]
    fn the_catacombs_lanterns_pool_on_the_flags_and_light_their_rock() {
        // Under each of the catacombs' lanterns the flags are baked
        // brightest and less a cell on (and nothing past `POOL_REACH`); the
        // lantern bakes its light into the rock round its coffer, so the
        // ceiling beside it is lit. No other stage's lantern pools.
        let mut seen = 0;
        for case in cases() {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for f in case.rig.iter().filter(|f| f.kind == Kind::CeilingLantern) {
                let under = f.anchor().with_y(0.0);
                let beside = f.anchor().with_y(WALL_HEIGHT) + Vec3::X * 0.45;
                if case.theme != Theme::Catacombs {
                    // (The keep's flags may lie in a torch's pool, never
                    // its lantern's.)
                    assert!(
                        !shade
                            .pools
                            .iter()
                            .any(|&(at, _)| (at - under).length() < 0.1),
                        "{}",
                        case.name()
                    );
                    if case.theme != Theme::FallenKeep {
                        assert_eq!(shade.pool_light(under), 0.0, "{}", case.name());
                    }
                    continue;
                }
                let near = shade.pool_light(under);
                assert!(near >= 1.0, "{}: {near}", case.name());
                assert!(near > shade.pool_light(under + Vec3::X), "{}", case.name());
                let lit = shade.flame_light(beside, Vec3::NEG_Y);
                assert!(lit > 0.0, "{}: {lit}", case.name());
                seen += 1;
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn a_pooling_lanterns_coffer_is_a_pocket_in_shade() {
        // A lantern that pools its light on the flags (the catacombs')
        // hangs its cone down, so the pocket it hangs in falls into shade,
        // most where its flame's warmth does not reach; no other lantern's
        // coffer changes at all.
        for near in [0.0, 0.3, 0.7, 1.0] {
            assert_eq!(coffer_pocket(0.0, near), 1.0);
        }
        let pooled = style(Theme::Catacombs).lantern_pool;
        assert!(pooled > 0.0);
        let (far, close) = (coffer_pocket(pooled, 0.0), coffer_pocket(pooled, 1.0));
        assert!(far < close && close < 1.0, "{far} {close}");
        assert!(far <= 0.5, "{far}");
        for theme in Theme::ALL.into_iter().filter(|&t| t != Theme::Catacombs) {
            assert_eq!(style(theme).lantern_pool, 0.0, "{theme:?}");
        }
    }

    #[test]
    fn props_can_ask_where_the_bays_are() {
        let case = cases()
            .find(|c| !c.bays.posts.is_empty() && !c.bays.pilasters.is_empty())
            .unwrap();
        let post = case.bays.posts[0];
        assert!(case.bays.corner_taken(post.cell, post.dir));
        // A pilaster's own stretch of wall is not clear; the middle of a
        // wall with nothing on it is.
        let p = case.bays.pilasters[0];
        let cell = GridPos::new(
            (p.foot - grid_dir(p.wall) * 0.25).x.floor() as i32,
            (p.foot - grid_dir(p.wall) * 0.25).z.floor() as i32,
        );
        let along = (p.foot - cell_center(cell)).dot(grid_dir(p.wall.right()));
        assert!(!case.bays.wall_clear(cell, p.wall, along, 0.05), "{p:?}");
        // Every rib is found from the cell edges it crosses.
        for rib in &case.bays.ribs {
            let under = rib.from + grid_dir(rib.across) * 0.5;
            let n = rib.normal();
            let before = GridPos::new(
                (under - n * 0.3).x.floor() as i32,
                (under - n * 0.3).z.floor() as i32,
            );
            let way = if n.x > 0.5 {
                Facing::East
            } else {
                Facing::South
            };
            let found = case.bays.beam_over(before, way);
            assert!(found.is_some(), "{rib:?} from {before:?}");
        }
        // Empty bays (a floor without a stage) hold and build nothing.
        let none = Bays::default();
        let mut b = QuadBuilder::default();
        none.build(&mut b, 1);
        assert!(b.is_empty() && none.solids(1).is_empty());
        assert!(none.wall_clear(GridPos::new(1, 1), Facing::North, 0.0, 0.5));
        assert!(Shade::new(&case.floor.map, &none, 1, &[]).is_none());
    }

    #[test]
    fn wall_bake_is_the_walls_own() {
        // What `Shade::wall` bakes at every vertex is `WallBake::light`
        // there, times the step its piece of the wall is in (all of the
        // quad alike): what trims, reveals and vines read is the wall's
        // own light.
        for case in cases().step_by(7) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                for dir in Facing::ALL.into_iter().filter(|&d| !map.is_walkable(p + d)) {
                    let mut wall = QuadBuilder::default();
                    shade.wall(&mut wall, p, dir, true);
                    let bake = shade.wall_bake(p, dir);
                    let r = grid_dir(dir.right());
                    for (quad, colors) in wall.positions.chunks(4).zip(wall.colors.chunks(4)) {
                        let at = |q: &[f32; 3]| ((Vec3::from(*q) - bake.left).dot(r), q[1]);
                        let mid = quad.iter().map(|q| Vec3::from(*q)).sum::<Vec3>() / 4.0;
                        let step = bake.stepped((mid - bake.left).dot(r), mid.y);
                        for (q, c) in quad.iter().zip(colors) {
                            let (u, y) = at(q);
                            let want = (bake.light(u, y) * step).min(Vec3::splat(BAKE_MOST));
                            let got = Vec3::new(c[0], c[1], c[2]);
                            assert!(
                                (want - got).abs().max_element() < 1e-5,
                                "{}: {p:?} {dir:?} at ({u}, {y}): {got} not {want}",
                                case.name()
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_panel_is_planned_where_the_dressing_carves_one() {
        let mut planned = 0;
        for case in cases().step_by(3) {
            let carved = carved_faces(&case.floor, case.seed, case.theme, &case.rig);
            let panels: Vec<(GridPos, Facing)> =
                case.bays.panels.iter().map(|p| (p.cell, p.dir)).collect();
            assert_eq!(panels, carved, "{}", case.name());
            planned += panels.len();
            let style = case.style();
            for p in &case.bays.panels {
                // Never in the way on's arch; where the stage integrates,
                // nowhere on their cell (the others keep what they had).
                let stairs = (case.floor.stairs, case.floor.stairs_dir);
                assert_ne!((p.cell, p.dir), stairs, "{}", case.name());
                if integrates(case.theme) {
                    assert_ne!(p.cell, case.floor.stairs, "{}", case.name());
                }
                assert_eq!(p.kind, RecessKind::Panel);
                // Its outline clears the skirting, the cornice and the
                // pilasters, so the wall's own stone frames it all round.
                assert!(p.sill >= 0.085 + 0.05 && p.head <= 0.86 - 0.04);
                assert!(0.5 - p.half >= style.pilaster_reach().1, "{}", case.name());
                // Where its stage sets it in, a hole is cut for it.
                let hole = case.bays.hole(p.cell, p.dir);
                assert_eq!(
                    hole.is_some(),
                    panel_form(case.theme) == PanelForm::Recessed,
                    "{}",
                    case.name()
                );
            }
        }
        assert!(planned > 50, "{planned} panels");
    }

    #[test]
    fn glowing_recesses_light_their_stone_in_steps() {
        // Where a stage integrates, round a warm or an ember glow its wall
        // is lit in steps: the stone in the first step is at least 1.3
        // times as light as that wall half a cell from it, the second step
        // lies between, and every piece of a step is lit alike (no ramp
        // across it). A cold glow's wall keeps its soft tint, and so does
        // every glow's where the stage does not integrate, as it always
        // has (its light fading smoothly, `WallBake::light`).
        let (mut steps, mut smooth) = (0, 0);
        for case in cases().step_by(2) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for x in &case.bays.recesses {
                let bake = shade.wall_bake(x.cell, x.dir);
                let near =
                    bake.stepped(0.5 - x.half - SPILL_STEPS[0] * 0.5, (x.sill + x.head) * 0.5);
                let mid = bake.stepped(
                    0.5 - x.half - (SPILL_STEPS[0] + SPILL_STEPS[1]) * 0.5,
                    (x.sill + x.head) * 0.5,
                );
                let far = bake.stepped(0.02, 0.5);
                match x.glow {
                    Glow::Warm | Glow::Ember if !integrates(case.theme) => {
                        assert_eq!(near, Vec3::ONE, "{}: {x:?}", case.name());
                        let foot = cell_center(x.cell) + grid_dir(x.dir) * 0.5;
                        let lit = shade.floor_steps(x.cell, foot - grid_dir(x.dir) * 0.05);
                        assert_eq!(lit, Vec3::ONE, "{}", case.name());
                        smooth += 1;
                    }
                    Glow::Warm | Glow::Ember => {
                        let lum = |v: Vec3| v.dot(Vec3::new(0.2126, 0.7152, 0.0722));
                        assert!(lum(near) >= 1.3 * lum(far), "{}: {x:?}", case.name());
                        assert!(lum(near) > lum(mid) && lum(mid) > lum(far));
                        // Each quad of its wall is lit by one step.
                        let mut wall = QuadBuilder::default();
                        shade.wall(&mut wall, x.cell, x.dir, true);
                        let r = grid_dir(x.dir.right());
                        for (quad, colors) in wall.positions.chunks(4).zip(wall.colors.chunks(4)) {
                            let k: Vec<f32> = quad
                                .iter()
                                .zip(colors)
                                .map(|(q, c)| {
                                    let q = Vec3::from(*q);
                                    c[1] / bake.light((q - bake.left).dot(r), q.y).y
                                })
                                .collect();
                            let (lo, hi) = (
                                k.iter().copied().fold(f32::MAX, f32::min),
                                k.iter().copied().fold(f32::MIN, f32::max),
                            );
                            assert!(hi - lo < 1e-3, "{}: a ramp across {quad:?}", case.name());
                        }
                        // The floor at its foot, likewise, in its own steps.
                        let foot = cell_center(x.cell) + grid_dir(x.dir) * 0.5;
                        let lit = shade.floor_steps(x.cell, foot - grid_dir(x.dir) * 0.05);
                        assert!(lit.y > 1.0, "{}", case.name());
                        steps += 1;
                    }
                    Glow::Cold | Glow::Candle | Glow::None => {
                        assert_eq!(near, Vec3::ONE, "{}: {x:?}", case.name());
                    }
                }
            }
        }
        // Only the stages that integrate and cut warm or ember glows into
        // their walls light them in steps: none does now (the Ember deep's
        // lava is drawn into its rock, a seam lit in steps in the drawing).
        let stepping = Theme::ALL.into_iter().any(|t| {
            let s = style(t);
            integrates(t) && s.recesses > 0 && matches!(s.glow.1, Glow::Warm | Glow::Ember)
        });
        if stepping {
            assert!(steps > 20, "{steps} glowing recesses lit in steps");
        } else {
            assert_eq!(steps, 0);
        }
        assert!(smooth > 5, "{smooth} glowing recesses lit smoothly");
    }

    /// A picture's mean luma, row by row (rows from its top).
    fn row_means(png: &[u8]) -> Vec<f32> {
        let image = crate::textures::embedded(png);
        let (w, h) = (image.width() as usize, image.height() as usize);
        let data = image.data.expect("decoded image has data");
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| {
                        let p = &data[(y * w + x) * 4..];
                        0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
                    })
                    .sum::<f32>()
                    / w as f32
            })
            .collect()
    }

    /// The rows of a picture as dark as a bed joint: a row no lighter than
    /// its neighbours and at most 0.7 of the median row.
    fn joint_rows(rows: &[f32]) -> Vec<usize> {
        let mut sorted = rows.to_vec();
        sorted.sort_by(f32::total_cmp);
        let median = sorted[rows.len() / 2];
        (0..rows.len())
            .filter(|&r| {
                rows[r] <= 0.7 * median
                    && (r == 0 || rows[r] <= rows[r - 1])
                    && (r + 1 == rows.len() || rows[r] <= rows[r + 1])
            })
            .collect()
    }

    /// The pictures each place lays on its wall's courses: its wall, its
    /// second wall, and the crypt's ledger (a cell of its wall with a slab
    /// set into three courses). The haunted halls' damask is a hanging, the
    /// tombs' panel a carving: neither is coursed stone.
    fn coursed_pictures(theme: Theme) -> Vec<(&'static str, &'static [u8])> {
        let kit = &crate::stage_kits::KITS[theme as usize];
        let mut out = vec![("wall", kit.textures[0])];
        match theme {
            Theme::Haunted => out.push(("wall2", crate::stage_kits::HAUNTED_WALL2)),
            Theme::Crypt => out.push(("ledger", kit.textures[3])),
            _ => {}
        }
        out
    }

    #[test]
    fn the_catacombs_shelves_are_cut_on_their_painted_graves() {
        // The catacombs' walls carry their graves painted in rows
        // (tools/make_catacombs_stage.py, `TIERS`), and the game cuts a
        // real shelf here and there: always where a grave of the middle row
        // is, or in plain rock, never half over a painted one. So in every
        // metre of the wall the shelf's hole is either an open grave (most
        // of it void) or no grave at all (next to none), and round its
        // edge, a few texels out, there is next to no void.
        let kit = &crate::stage_kits::KITS[Theme::Catacombs as usize];
        let image = crate::textures::embedded(kit.textures[0]);
        let (w, h) = (image.width() as usize, image.height() as usize);
        let colors = crate::textures::opaque_colors(kit.textures[0]);
        let luma: Vec<f32> = colors
            .iter()
            .map(|c| c.dot(Vec3::new(0.2126, 0.7152, 0.0722)))
            .collect();
        let mut sorted = luma.clone();
        sorted.sort_by(f32::total_cmp);
        let void = 0.25 * sorted[sorted.len() / 2];
        let [half, sill, head, _] = style(Theme::Catacombs).recess_size;
        let px = h as f32;
        let (r0, r1) = (
            ((1.0 - head) * px).round() as usize,
            ((1.0 - sill) * px).round() as usize,
        );
        let mut open = 0;
        for m in 0..w / h {
            let c0 = m * h + ((0.5 - half) * px).round() as usize;
            let c1 = m * h + ((0.5 + half) * px).round() as usize;
            let share = |inside: &dyn Fn(usize, usize) -> bool| {
                let (mut n, mut dark) = (0, 0);
                for y in r0 - 4..r1 + 4 {
                    for x in c0 - 4..c1 + 4 {
                        if inside(x, y) {
                            n += 1;
                            dark += usize::from(luma[y * w + x] < void);
                        }
                    }
                }
                dark as f32 / n as f32
            };
            let hole = |x: usize, y: usize| (c0..c1).contains(&x) && (r0..r1).contains(&y);
            let inside = share(&hole);
            let ring = share(&|x, y| !hole(x, y));
            assert!(
                !(0.1..=0.6).contains(&inside),
                "metre {m}: {inside:.2} of the hole void"
            );
            assert!(ring < 0.15, "metre {m}: {ring:.2} of the hole's edge void");
            open += usize::from(inside > 0.6);
        }
        assert!(open > 0, "no open grave in the shelves' row");
    }

    #[test]
    fn coursing_matches_the_painted_walls() {
        // A coursed place's table is what its pictures are painted with:
        // every row it lists is a bed joint in each of them, and between the
        // skirting and the cornice (as lifted, a row either side) no other
        // row is. A rubble place's wall has no row as dark as a joint at all.
        for theme in Theme::ALL {
            for (what, png) in coursed_pictures(theme) {
                let means = row_means(png);
                let joints = joint_rows(&means);
                match coursing(Some(theme)) {
                    Coursing::Rubble => {
                        assert!(joints.is_empty(), "{theme:?} {what}: joints at {joints:?}")
                    }
                    Coursing::Courses { rows, lift } => {
                        for &r in rows {
                            assert!(
                                joints.contains(&usize::from(r)),
                                "{theme:?} {what}: no bed at row {r} ({joints:?})"
                            );
                        }
                        let shown = |r: usize| {
                            let y = 1.0 - (r as f32 + 0.5 - f32::from(lift)) / COURSE_ROWS;
                            let slack = 1.0 / COURSE_ROWS;
                            (level::SKIRTING_TOP - slack..=level::CORNICE_SOFFIT + slack)
                                .contains(&y)
                        };
                        for &j in joints.iter().filter(|&&j| shown(j)) {
                            assert!(
                                rows.iter().any(|&r| usize::from(r).abs_diff(j) <= 1),
                                "{theme:?} {what}: a bed at row {j} the table lacks"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The places whose courses do not yet meet the datums, and why: a
    /// ratchet (the test fails if one of these comes right, so it leaves
    /// the list, or if another place goes wrong).
    const OFF_THE_DATUMS: &[(Theme, &str)] = &[(
        Theme::FallenKeep,
        "the bar: its slate stays as the owner's favourite frame has it",
    )];

    #[test]
    fn the_cornice_and_skirting_sit_on_beds() {
        // The trims are the datums...
        assert_eq!(level::CROWN[0].y, level::CORNICE_SOFFIT);
        // ...and in a coursed place the top bed that shows is the cornice's
        // soffit, within a row, and between the skirting and the lowest bed
        // there is either no stone (within a row) or most of a course: no
        // sliver.
        let row = 1.0 / COURSE_ROWS + 1e-5;
        let mut off: Vec<Theme> = Vec::new();
        for theme in Theme::ALL {
            let c = coursing(Some(theme));
            let Coursing::Courses { rows, .. } = c else {
                continue;
            };
            let beds = c.beds();
            let mut courses: Vec<f32> = rows
                .windows(2)
                .map(|w| f32::from(w[1] - w[0]) / COURSE_ROWS)
                .collect();
            courses.sort_by(f32::total_cmp);
            let course = courses[courses.len() / 2];
            let (low, top) = (beds[0], beds[beds.len() - 1]);
            let gap = low - level::SKIRTING_TOP;
            let meets = (top - level::CORNICE_SOFFIT).abs() <= row
                && (gap.abs() <= row || gap >= 0.6 * course);
            if !meets {
                off.push(theme);
            }
        }
        let known: Vec<Theme> = OFF_THE_DATUMS.iter().map(|(t, _)| *t).collect();
        assert_eq!(off, known, "the places off the datums");
    }

    #[test]
    fn a_bed_snaps_to_its_nearest_and_rubble_to_nothing() {
        let haunted = coursing(Some(Theme::Haunted));
        let beds = haunted.beds();
        assert_eq!(beds.len(), 6, "{beds:?}");
        assert!((haunted.snap(0.40) - beds[2]).abs() < 1e-6, "{beds:?}");
        assert_eq!(haunted.snap(0.9), level::CORNICE_SOFFIT);
        assert_eq!(coursing(Some(Theme::EmberDeep)).snap(0.4321), 0.4321);
        assert_eq!(coursing(None), Coursing::Rubble);
        assert_eq!(coursing(Some(Theme::EmberDeep)).v_lift(), 0.0);
    }

    #[test]
    fn the_crypts_courses_meet_its_cornice_and_skirting() {
        // Through its materials' lift, the crypt's top bed joint (row 25)
        // lies just behind the cornice, its foot on the soffit, so the stone
        // under the soffit is the top course's own (row 26 on) and no sliver
        // of another course shows; the texel just over the skirting's top is
        // stone of its lowest course, and the beds show at 0.266, 0.461,
        // 0.664 and 0.859.
        let c = coursing(Some(Theme::Crypt));
        let row = |y: f32| {
            let v = c.lift_uv().transform_point2(Vec2::new(0.0, 1.0 - y)).y;
            (v.rem_euclid(1.0) * COURSE_ROWS).floor() as u32
        };
        assert_eq!(row(level::CORNICE_SOFFIT + 0.4 / COURSE_ROWS), 25);
        assert_eq!(row(level::CORNICE_SOFFIT - 0.4 / COURSE_ROWS), 26);
        let skirting = row(level::SKIRTING_TOP + 0.5 / COURSE_ROWS);
        assert!((102..126).contains(&skirting), "{skirting}");
        let beds = c.beds();
        for (bed, want) in beds.iter().zip([0.266, 0.461, 0.664, 0.859]) {
            assert!((bed - want).abs() < 0.002, "{beds:?}");
        }
        assert_eq!(beds.len(), 4);
        // Rubble and the places painted to the datums are not lifted.
        for theme in [Theme::Catacombs, Theme::Haunted, Theme::Tombs] {
            assert_eq!(coursing(Some(theme)).lift_uv(), Affine2::IDENTITY);
        }
    }

    #[test]
    fn courses_run_on_across_cell_edges() {
        // Every vertex of a stage's baked wall maps its height straight to
        // its picture (V = 1 - y: a course is level all round a room, its
        // corners included), and across the face its picture runs on from
        // where the face lies along its painting; along a flush stretch the
        // next face to the right goes on from the next cell of the painting.
        let mut pairs = 0;
        for case in cases().step_by(9) {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            let n = case.style().paintings.wall;
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                for dir in Facing::ALL.into_iter().filter(|&d| !map.is_walkable(p + d)) {
                    let mut wall = QuadBuilder::default();
                    shade.wall(&mut wall, p, dir, true);
                    let bake = shade.wall_bake(p, dir);
                    let du = shade.face_du(p, dir);
                    for (q, uv) in wall.positions.iter().zip(&wall.uvs) {
                        let q = Vec3::from(*q);
                        let along = (q - bake.left).dot(bake.r);
                        assert!(
                            (uv[1] - (1.0 - q.y)).abs() < 1e-4 && (uv[0] - along - du).abs() < 1e-4,
                            "{}: {p:?} {dir:?} at {q}: {uv:?}",
                            case.name()
                        );
                    }
                    if wall_ends(map, p, dir)[1] == End::Flush {
                        let next = shade.face_du(p + dir.right(), dir);
                        assert_eq!(
                            next as i32,
                            (du as i32 + 1).rem_euclid(n),
                            "{}: {p:?} {dir:?}",
                            case.name()
                        );
                        pairs += 1;
                    }
                }
            }
        }
        assert!(pairs > 1000, "{pairs} flush pairs");
    }

    #[test]
    fn the_ember_deeps_posts_leave_room_for_what_hangs_by_its_walls() {
        // Its posts, of many breadths, stand out of the wall no further
        // than what hangs from the rock beside the lane keeps off it
        // (`props::HANG_CLEAR`); its rooms are caverns, no beam across
        // them (as the catacombs' rooms are chambers cut in the rock);
        // every built place spans its rooms.
        let s = style(Theme::EmberDeep);
        assert!(s.pilaster_reach().0 < crate::props::HANG_CLEAR);
        assert!(!s.room_beams);
        assert!(!spans_rooms(Theme::Catacombs));
        assert!(
            Theme::ALL
                .into_iter()
                .filter(|&t| !matches!(t, Theme::EmberDeep | Theme::Catacombs))
                .all(spans_rooms)
        );
        let rib = Rib {
            from: Vec3::ZERO,
            across: Facing::East,
            span: 1,
            weight: Weight::Corridor,
        };
        let pts = rib.profile(&s, 1);
        // The rock closes over a passage from low on its walls, and is up
        // to the clearance by the lane's edge.
        assert!(pts[0].y < 0.8, "{pts:?}");
        assert!(
            pts.iter()
                .filter(|p| p.x >= WALL_REACH - 1e-4 && p.x <= 1.0 - WALL_REACH + 1e-4)
                .all(|p| p.y >= CLEAR_MIDDLE),
            "{pts:?}"
        );
    }

    #[test]
    fn corridor_mouths_are_doorways_in_the_wall() {
        // Every stone place builds its corridors' mouths in its rooms'
        // walls; the keep's timber frames stand as they are. At each, the
        // frame's pilasters lap the room wall's face (the arris is under
        // them, never a strip of the corridor's wall beside them), and over
        // the ring of its head the room's wall runs on to the ceiling in the
        // wall's own plane: its picture where the faces either side would
        // show it (V = 1 - y, U on from their cells), never below the ring,
        // baked as they are, and meeting them with no lit edge between. What
        // of it is below head room keeps within reach of the corridor's
        // walls.
        //
        // And the trims meet the frame cleanly (but in the catacombs,
        // whose frames are another job's): no vertex of the skirting or the
        // cornice stands inside a pilaster of its frame or behind its head
        // (between the head's face and the back of its ring, above the
        // ring), so the skirting returns into the pilaster's face and the
        // cornice dies against the frame rather than running through it.
        //
        // Nothing of the frame stands further into the room than `LAP`
        // (its capitals flush with its jambs' faces, with the ring), and in
        // the tombs the top of the ring, wherever it is below the cornice,
        // lies on a bed: the frieze beside a jamb butts the frame whole.
        let (mut mouths, mut heads, mut jambed) = (0, 0, 0);
        for case in cases().step_by(3) {
            let style = case.style();
            if style.form == Form::Timber {
                assert!(case.bays.mouths.is_empty(), "{}", case.name());
                continue;
            }
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for m in &case.bays.mouths {
                let (f, r) = (grid_dir(m.dir), grid_dir(m.dir.right()));
                let left = cell_center(m.cell) + f * 0.5 - r * 0.5;
                // Its own frame: its rib and the two pilasters under it.
                let mut built = QuadBuilder::default();
                let rib = case.bays.ribs[m.rib];
                if case.theme != Theme::Catacombs {
                    let side = (cell_center(m.cell) - rib.from).dot(rib.normal()).signum();
                    add_rib(
                        &mut built,
                        &rib,
                        &style,
                        case.seed,
                        Some(side),
                        Some(case.theme),
                    );
                    for foot in [rib.from, rib.from + grid_dir(rib.across)] {
                        let p = case
                            .bays
                            .pilasters
                            .iter()
                            .find(|p| (p.foot - foot).with_y(0.0).length() < 1e-4)
                            .unwrap();
                        let room = (cell_center(m.cell) - p.foot)
                            .dot(grid_dir(p.wall.right()))
                            .signum();
                        add_pilaster(&mut built, p, &style, case.seed, Some(room));
                    }
                }
                for q in &built.positions {
                    let w = Vec3::from(*q) - left;
                    let (u, d) = (w.dot(r), w.dot(f));
                    if (0.001..0.999).contains(&u) && (-0.2..0.0).contains(&d) {
                        assert!(d >= -LAP - 1e-4, "{}: {m:?} {u} {d}", case.name());
                    }
                }
                if case.theme == Theme::Tombs {
                    let beds = coursing(Some(case.theme)).beds();
                    for p in shade.door_ring(m.cell, m.dir).unwrap() {
                        if p.y < level::CORNICE_SOFFIT - 1e-3 {
                            assert!(
                                beds.iter().any(|b| (b - p.y).abs() < 1e-4),
                                "{}: {m:?} ring at {p}",
                                case.name()
                            );
                        }
                    }
                }
            }
            let half = style.half[0].max(style.half[1]);
            let trims = if case.bays.mouths.is_empty() {
                Vec::new()
            } else {
                crate::level::stage_trims(&case.floor, case.seed, &case.rig, &case.bays)
            };
            for m in &case.bays.mouths {
                if let Some(jambs) = case.bays.jambs(m) {
                    let (f, r) = (grid_dir(m.dir), grid_dir(m.dir.right()));
                    let left = cell_center(m.cell) + f * 0.5 - r * 0.5;
                    let ring = shade.door_ring(m.cell, m.dir).unwrap();
                    const E: f32 = 1e-3;
                    for &q in &trims {
                        let w = q - left;
                        let (u, y, d) = (w.dot(r), w.y, w.dot(f));
                        for (k, jamb) in jambs.iter().enumerate() {
                            let out = style.proud[0]
                                + (style.proud[1] - style.proud[0])
                                    * (y / jamb.height).clamp(0.0, 1.0);
                            let across = if k == 0 { u } else { 1.0 - u };
                            let inside = across > E
                                && across < out - E
                                && y > E
                                && y < jamb.height - E
                                && d > jamb.room_face(y) + E
                                && d < jamb.back_face(y) - E;
                            assert!(
                                !inside,
                                "{}: {m:?} a trim in its pilaster at ({u}, {y}, {d})",
                                case.name()
                            );
                        }
                        let behind = u > E
                            && u < 1.0 - E
                            && y > height_at(ring, u) + E
                            && d > E
                            && d < jambs[0].rib_back.min(jambs[1].rib_back) - E;
                        assert!(
                            !behind,
                            "{}: {m:?} a trim behind its head at ({u}, {y}, {d})",
                            case.name()
                        );
                    }
                    jambed += 1;
                }
                let rib = case.bays.ribs[m.rib];
                assert_eq!(rib.weight, Weight::Doorway, "{}", case.name());
                assert!(map.is_walkable(m.cell) && map.is_walkable(m.cell + m.dir));
                let (f, r) = (grid_dir(m.dir), grid_dir(m.dir.right()));
                let face = (cell_center(m.cell) + f * 0.5).dot(f);
                for p in case.bays.pilasters.iter().filter(|p| {
                    (p.foot - rib.from).with_y(0.0).length() < 1e-4
                        || (p.foot - rib.from - grid_dir(rib.across))
                            .with_y(0.0)
                            .length()
                            < 1e-4
                }) {
                    let lap = face - (p.foot.dot(f) - half);
                    assert!(lap >= 0.005 - 1e-5, "{}: {p:?} laps {lap}", case.name());
                }
                let left = cell_center(m.cell) + f * 0.5 - r * 0.5;
                let du = shade.face_du(m.cell, m.dir);
                let door = shade
                    .doors
                    .iter()
                    .find(|d| d.cell == m.cell && d.dir == m.dir)
                    .unwrap();
                let ring_at = |u: f32| height_at(&door.head, u);
                let mut head = QuadBuilder::default();
                shade.door_head(&mut head, m);
                for ((q, uv), c) in head.positions.iter().zip(&head.uvs).zip(&head.colors) {
                    let q = Vec3::from(*q);
                    let u = (q - left).dot(r);
                    assert!(
                        (q.dot(f) - face).abs() < 1e-4,
                        "{}: off the wall",
                        case.name()
                    );
                    assert!((-1e-4..=1.0 + 1e-4).contains(&u), "{}", case.name());
                    assert!(
                        (uv[1] - (1.0 - q.y)).abs() < 1e-4 && (uv[0] - u - du).abs() < 1e-4,
                        "{}: {uv:?} at ({u}, {})",
                        case.name(),
                        q.y
                    );
                    assert!(q.y >= ring_at(u) - 1e-3, "{}: under the ring", case.name());
                    let want = shade.wall_color(m.cell, m.dir, u, q.y);
                    assert!((0..4).all(|k| (want[k] - c[k]).abs() < 1e-5));
                    if q.y < HEAD_ROOM {
                        assert!(u.min(1.0 - u) <= WALL_REACH + 1e-3, "{}", case.name());
                    }
                }
                heads += usize::from(!head.is_empty());
                // Either side, where the room's wall goes on, it meets the
                // head flush: no lit edge, the same light on the join.
                for (k, side) in [m.dir.left(), m.dir.right()].into_iter().enumerate() {
                    let beside = m.cell + side;
                    if !map.is_walkable(beside) || map.is_walkable(beside + m.dir) {
                        continue;
                    }
                    let bake = shade.wall_bake(beside, m.dir);
                    assert_eq!(bake.ends[1 - k], End::Flush, "{}", case.name());
                    let (theirs, mine) = (if k == 0 { 1.0 } else { 0.0 }, k as f32);
                    for y in [0.9, 0.95, 0.99] {
                        if y < ring_at(mine) {
                            continue;
                        }
                        let a = shade.wall_color(beside, m.dir, theirs, y);
                        let b = shade.wall_color(m.cell, m.dir, mine, y);
                        assert!(
                            (0..4).all(|i| (a[i] - b[i]).abs() < 1e-4),
                            "{}: {a:?} against {b:?} at {y}",
                            case.name()
                        );
                    }
                }
                mouths += 1;
            }
        }
        assert!(jambed * 10 > mouths * 7, "{jambed} of {mouths} jambed");
        assert!(
            mouths > 200 && heads * 10 > mouths * 9,
            "{heads} heads of {mouths}"
        );
    }

    /// The arches' stone is kept: the light their members take (the wall's
    /// own, `Shade::wall_color_of` kept) is the wall's but for the place's
    /// decay, which the wall round them keeps: no soot over a flame, no
    /// grime low down. Never darker than the wall's own there, and lighter
    /// wherever the wall is sooted or grimed.
    #[test]
    fn the_arches_stone_is_kept_free_of_decay() {
        let (mut faces, mut decayed) = (0, 0);
        for case in cases() {
            let map = &case.floor.map;
            let shade = Shade::new(map, &case.bays, case.seed, &case.rig).unwrap();
            for way in &case.bays.ways {
                faces += 1;
                let bake = shade.wall_bake(way.cell, way.dir);
                let r = grid_dir(way.dir.right());
                let mut differs = false;
                for i in 0..=20 {
                    for j in 0..=17 {
                        let (u, y) = (i as f32 * 0.05, j as f32 * 0.05);
                        let plain = shade.wall_color(way.cell, way.dir, u, y);
                        let kept = shade.wall_color_of(way.cell, way.dir, u, y, true);
                        let q = bake.left + r * u + Vec3::Y * y;
                        let sooted = shade.sooted(q) < 0.99;
                        for c in 0..3 {
                            assert!(kept[c] >= plain[c] - 1e-6, "{}: {way:?}", case.name());
                        }
                        // Only the decay differs: the flames' lane is the
                        // wall's.
                        assert_eq!(kept[3], plain[3]);
                        if sooted {
                            assert!(kept[1] > plain[1], "{}: soot on {way:?}", case.name());
                        }
                        differs |= kept[1] > plain[1] + 1e-4;
                    }
                }
                decayed += usize::from(differs);
            }
        }
        // The test bites: the place's decay reaches some arches' walls.
        assert!(faces > 50 && decayed > 0, "{decayed} of {faces}");
    }
}
