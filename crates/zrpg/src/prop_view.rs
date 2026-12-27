//! Props: the painted things that stand, hang and lie about a place (a
//! coffin, a chain, a scatter of bones), drawn from the prop sheets
//! (`prop_sheets.rs`, made by `tools/make_props.py`).
//!
//! This is only the drawing. Whoever furnishes a place writes what it
//! wants into [`Orders`]; the kit then builds it under the level
//! ([`PropSet::Furnish`]), and lists what it built in [`Placed`]. One
//! writer per place: when a floor is rebuilt its writer replaces the
//! orders in that same frame, before [`PropSet::Furnish`].
//!
//! A prop is drawn in one of three forms ([`Form`]):
//!
//! - a **card** stands upright (or hangs) and turns toward you, by no more
//!   than its swing either way from the way it faces at home, so a piece
//!   in the open always shows its painted front and one against a wall
//!   never swings into the stone;
//! - a **flat** stands upright and stays as it was put: a slab along its
//!   wall;
//! - a **decal** lies on a surface: floor art on the floor, soft-edged and
//!   blended over it (under the pools of shade and the mist, which are
//!   drawn after it); anything else flat on a wall.
//!
//! All of a place's props share one picture with four mip levels
//! (`textures::prop_mipmaps`) and a handful of materials: cut-out and lit
//! like the stone around them, in a few strengths ([`Class`]): as bright
//! as the walls (an arrangement's chief piece too: no piece is lifted
//! above the stone it stands by), a dark one for pieces meant to stand as
//! shapes before a light, and one for flats (what stands lit keeps a share
//! of its lit flank's light on its shaded one, [`CARD_FILL`], so no side
//! of it goes black beside a fire); a blended one for floor art, as bright
//! as the ground; and a plain dark one for far silhouettes. Each is graded
//! as the stone round it is: the place's whole split tone, and the share
//! of its painted colour its walls keep. A cobweb's art is painted as dust
//! when its sheet is loaded, darkening into the corner it hangs in as the
//! stone there does ([`dust`]), and it is baked as its wall is under the
//! ceiling ([`Order::shade`]), so its threads sit a little paler than
//! their stone ([`PALE_MOST`]), never laid over it. What stands is tied to
//! the floor: a card by a pool of
//! shade under it, a fixed flat by a strip of shade along its foot, and a
//! piece with a light of its own (`Order::shadow_from`) by one shadow
//! thrown away from that light. Fixed flats and wall decals are merged into
//! one mesh per material, floor decals into one; cards, whatever hangs and
//! whatever moves by itself (`life::motion_of`) are entities of their own,
//! each with a [`PropPiece`] and a [`Sway`] that small life may write to.
//! No prop is a light: a prop that should shine stands at a rig light. The
//! paint of one that glows can be lit by its sheet's glow mask.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use zrpg_core::{Floor, Place, Theme};

use crate::atmosphere::{GradedMaterial, Look};
use crate::contact::{self, ContactShadow};
use crate::level::{self, LevelRoot};
use crate::lighting::{self, TorchAssets};
pub use crate::prop_sheets::{Kind, PropArt};
use crate::prop_sheets::{PropSheet, SHEETS};
use crate::stage_kits::KITS;
use crate::steps::{self, Steps};
use crate::view::PlayerCamera;
use crate::{Frame, Run, depth, life, mist, sprite_normals, textures};

/// A floor decal lies this far above the ground: over panels set into the
/// floor, under the pools of shade.
pub const FLOOR_LIFT: f32 = 0.006;
/// Floor decals' place among blended things (a material's `depth_bias`:
/// see `mist::MIST_FIRST`): drawn first of all, so the pools of shade and
/// the mist lie over them, and every halo and beam shows in front.
pub const DECALS_FIRST: f32 = -300.0;
/// The dark class is drawn at this share of the lit one's brightness:
/// what stands (teeth of rock, a candelabra) as a near-black shape, what
/// hangs (its art is painted dark already, with its modelling) less so.
pub const FRAME_GAIN: f32 = 0.55;
pub const HUNG_GAIN: f32 = 0.7;
/// A lit card is modelled round ([`Normals::Fan`]): a light beside it lights
/// one flank, and the other, turned from it, would go black, as nothing
/// else fills it. That flank keeps this share of the light the lit flank
/// takes (the light the stone round it takes, bounced). A light straight
/// ahead lights both flanks alike, so it models them as before. The dark
/// classes keep none: they are shapes before a light.
pub const CARD_FILL: f32 = 0.5;
/// What is pale by nature (bone, wax, straw, sand, paper, pale cloth, the
/// dust on a web: [`PALE`], [`DUST`]) sits at most this many times as
/// bright as the stone it rests on; every other piece at most
/// [`PROP_MOST`] times. A piece is told apart by its shape and its own
/// colour in the light that falls on it, never by a light of its own.
pub const PALE_MOST: f32 = 1.3;
pub const PROP_MOST: f32 = 1.15;
/// The stages' pieces that are pale by nature, by name (bone, wax, straw,
/// sand, pale cloth), held to [`PALE_MOST`] where a sheet is painted into
/// its stone ([`INTO_STONE`]).
pub const PALE: &[&str] = &[
    "bone_scatter",
    "skull_scatter",
    "skull_pile",
    "candles",
    "skull_candle",
    "bone_heap",
    "ribcage",
    "beast_skull",
    "sand_drift",
    "sand_drift_edge",
    "straw",
    "straw_heap",
    "fallen_candle",
    "dust_sheet",
];
/// The places whose sheet is painted into its stone when it is loaded
/// ([`into_stone`]): the crypt's. Its lavender paint read mauve-pink
/// against its warm-lit walls, so a bier close by was a cutout pasted on
/// them, and its plaques and wax stood a step or more above the stone.
/// Each piece now takes its stage's stone's hue and chroma for its own
/// lightness (its carving and modelling stay), keeps a little of its own
/// colour ([`OWN_COLOUR`], [`OWN_LEAN`]), and is brought down whole to
/// its rule ([`PROP_MOST`], [`PALE_MOST`]) where it stood above it. (What
/// stands in such a place is seated too: `props.rs`.)
pub const INTO_STONE: &[&str] = &["crypt"];
/// What is painted into its stone is also brought up whole to at least
/// this share of its stone's light where it was darker: the crypt's urn
/// stood at half its stone's value, a near-black upright at the end of a
/// corridor, against the lit wall behind it.
pub const STONE_LEAST: f32 = 0.85;
/// Pieces of the other stages painted into their stone one by one, as the
/// crypt's are ([`into_stone`]): the place, the piece, at most how many
/// times its stone's light (its paint's mean against the walls' paint)
/// it may be, and which of its stage kit's paintings it takes its hue from
/// (`StageKit::textures`: 0 the walls, 2 the structure). The fallen
/// keep's crates stand only under its lantern, whose cone lights them and
/// the floor at their foot but not the slate beside them: at 0.59 of the
/// slate's paint they stood 2.3 to 3 times as bright as that stone on
/// screen, a sticker (run 11), in a pale wood of another colour; they are
/// held to 0.18 of it, in the hue of the keep's own oak (its posts and
/// beams), which sits them at about 1.1 times the slate beside them. The
/// catacombs' heap of fungus-grown rock was painted half again as light as
/// their rock, and stood in their torch's light on the floor before rock
/// in shade: 1.9 times its stone, an olive heap. It is held to 0.8 of
/// their rock's paint.
pub const INTO_STONE_PIECES: &[(&str, &str, f32, usize)] = &[
    ("keep", "crates", 0.18, 2),
    ("catacombs", "fungus_rock", 0.8, 0),
];
/// Pieces painted into their own mean colour ([`into_stone`], their own
/// paint as the stone): what was an accent of another colour in them keeps
/// [`OWN_COLOUR`] of its departure. The keep's barrel with a tankard on it
/// had a hot orange loaf by the tankard, the one accent in a brown room.
pub const INTO_ITSELF: &[(&str, &str)] = &[("keep", "barrel_tankard")];
/// A piece painted into its stone keeps this share of its pixels' own
/// departures from its mean colour, and its hue leans at most this far
/// from the stone's toward its own.
pub const OWN_COLOUR: f32 = 0.25;
pub const OWN_LEAN: f32 = 12.0 * PI / 180.0;
/// What is painted as dust when its sheet is loaded ([`dust`]): a
/// cobweb. Its art is a dark violet web, its brightest threads ten times
/// its darkest paint: lit as its wall it was a stain in the corner, and
/// lifted until its threads showed, they were bright lines laid over the
/// stone. As dust, its brightest threads are [`WEB_LIFT`] times the mean
/// light of the wall it hangs on (linear, the wall's own paint: the two are
/// drawn at the same gain), its darkest paint [`WEB_FLOOR`] of that, the
/// rest between by its own light, all in its own colour at [`WEB_TINT`] of
/// its strength (the rest grey). The stone about a web is lighter and
/// darker than its mean, so its threads stay well inside [`PALE_MOST`].
pub const DUST: &[&str] = &["cobweb"];
pub const WEB_LIFT: f32 = 1.05;
pub const WEB_FLOOR: f32 = 0.8;
pub const WEB_TINT: f32 = 0.25;
/// A thrown shadow is no longer than this, and one shorter than
/// [`SHADOW_LEAST`] is not drawn.
pub const SHADOW_MOST: f32 = 0.6;
pub const SHADOW_LEAST: f32 = 0.08;
/// It lies this far above the ground (over floor decals, under the pools
/// of shade), starts this share of its piece's width wide and this far
/// behind its foot, widens by this much to its tip, and is this dark at
/// its darkest (the alpha of black).
pub const SHADOW_LIFT: f32 = 0.008;
const SHADOW_WIDTH: f32 = 0.8;
const SHADOW_BACK: f32 = 0.03;
const SHADOW_SPREAD: f32 = 1.3;
const SHADOW_DARK: f32 = 0.55;
/// Thrown shadows' place among blended things: after the floor decals,
/// before the pools of shade.
pub const SHADOWS_FIRST: f32 = -250.0;
// ---- real shadows: a thrown shadow in its caster's shape (`ZRPG_SHADOWS`; begin) ----
/// With real shadows on, what throws a shadow throws its own outline: its
/// own picture laid on the floor from its foot to the shadow's tip, in one
/// tone this dark (the alpha of black, laid on the light itself: the flags
/// under it stay about two thirds as bright to the eye) with the picture's
/// own cut edge, over the soft fall the shadow always had, a hair above it
/// and drawn just after it.
const SHAPE_DARK: f32 = 0.6;
const SHAPE_LIFT: f32 = SHADOW_LIFT + 0.0004;
const SHAPES_FIRST: f32 = SHADOWS_FIRST + 10.0;
// ---- real shadows: a thrown shadow in its caster's shape (end) ----
/// The strip of shade along a fixed flat's foot: this share of its width,
/// this deep.
const STRIP_WIDTH: f32 = 0.9;
const STRIP_DEEP: f32 = 0.12;
/// The shadow's picture, in pixels across and along.
const SHADOW_PX: (u32, u32) = (16, 32);
/// A standing flat's foot is baked this dark: it stands in its own shade.
const FLAT_FOOT_SHADE: f32 = 0.75;
/// A card's pool of shade reaches this share of its width from its foot,
/// at this strength.
const POOL_REACH: f32 = 0.45;
const POOL_STRENGTH: f32 = 0.8;
/// A halo sits this far up a standing prop (where its flames or its caps
/// are) or down a hanging one (where its bowl is), and this far in front
/// of the prop, so the prop never cuts it.
const HALO_UP: f32 = 0.85;
const HALO_DOWN: f32 = 0.8;
const HALO_OUT: f32 = 0.03;
/// A silhouette is this share of its paint over a dark violet, whatever
/// the light: a shape far off in the dream rooms' void.
const SILHOUETTE_PAINT: f32 = 0.22;
const SILHOUETTE_DARK: Vec3 = Vec3::new(0.05, 0.035, 0.09);

pub struct PropViewPlugin;

/// When the kit does its work each frame, for systems that must come
/// before it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropSet {
    /// The props are built from [`Orders`], after the level is rebuilt
    /// and before anything is presented: write [`Orders`] before this.
    Furnish,
    /// Every prop with an entity of its own is turned and swayed (while
    /// the frame is presented): write [`Sway`] before this.
    Turn,
}

impl Plugin for PropViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Orders>()
            .init_resource::<Placed>()
            .init_resource::<PropPictures>()
            .configure_sets(
                Update,
                (
                    PropSet::Furnish
                        .after(level::Rebuild)
                        .before(Frame::Present),
                    PropSet::Turn.in_set(Frame::Present),
                ),
            )
            .add_systems(
                Update,
                (
                    furnish.in_set(PropSet::Furnish),
                    turn_props.in_set(PropSet::Turn).after(crate::beyond::Posed),
                ),
            );
    }
}

/// How a prop is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// Upright, turning toward you by up to `swing` (radians) either way
    /// from its home yaw.
    Card { swing: f32 },
    /// Upright and fixed at its home yaw.
    Flat,
    /// Lying on a surface: floor art flat on the floor, anything else flat
    /// on a wall (its home yaw is the way out of the wall).
    Decal,
}

/// How an upright prop takes the light. Its normals are not its card's:
/// a flat card lit face on would be one even brightness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Normals {
    /// Rounded: turned 45 degrees outward at its sides and 30 degrees up
    /// toward its top, so a light beside it lights one flank and one above
    /// it lights its crown.
    Fan,
    /// Tilted up to the sky, (0, 0.8, 0.6) in the card's own frame: under
    /// the sun the whole of it is lit, whichever way it stands.
    Sun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Lit, and graded as its place is (`Look::graded_prop`).
    Graded,
    /// A dark shape that no light or haze touches.
    Silhouette,
}

/// How bright a cut prop is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    /// As the walls are.
    Lit,
    /// An arrangement's chief piece, for whoever counts them: drawn as the
    /// walls are, like any lit piece. It stands out by where it stands, in
    /// its light, never by a gain of its own.
    Hero,
    /// Dark ([`FRAME_GAIN`], or [`HUNG_GAIN`] for what hangs): a shape
    /// before a light, framing the view.
    Frame,
    /// For fixed flats.
    Flat,
}

/// One prop to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// Whose sheet its art is on, and its name there. Art is always looked
    /// up by place and name ([`art`]): a repack moves every rect.
    pub place: &'static str,
    pub name: &'static str,
    pub form: Form,
    /// It hangs: `at` is the middle of its top edge, and it sways about
    /// that. Hanging props throw no pool of shade.
    pub hang: bool,
    /// Where: the middle of its foot on the ground (upright); the middle
    /// of its top (hanging); its own middle, on the wall's face or on the
    /// ground (decals; a floor decal is lifted [`FLOOR_LIFT`] by itself).
    pub at: Vec3,
    /// The yaw at which its painted front faces at home: the yaw of a
    /// camera looking straight at it (`yaw_toward` the way it faces).
    pub home: f32,
    /// Drawn left to right.
    pub mirror: bool,
    /// 1 everywhere inside a room; only far silhouettes are scaled.
    pub scale: f32,
    /// A turn in its own plane: a floor decal's about the vertical, an
    /// upright prop's lean.
    pub turn: f32,
    pub normals: Normals,
    pub style: Style,
    pub class: Class,
    /// How strongly its glowing paint shines by itself (0: not at all).
    /// Only art marked as glowing has any.
    pub glow: f32,
    /// A halo of this radius and colour about it. The stages' props never
    /// wear one (`props::MAX_HALOS`): a halo stands only where a light of
    /// the rig stands.
    pub halo: Option<(f32, Color)>,
    /// The light that throws its shadow, for a piece that is to throw one
    /// (only what stands on the ground throws one), and the furthest the
    /// shadow may run: as far as the floor is open that way.
    pub shadow_from: Option<Vec3>,
    pub shadow_most: f32,
    /// It stands on the ground: a card that does gets a pool of shade.
    pub ground: bool,
    /// How its corners are baked (1 as lit), as its quad's corners run in
    /// its own frame: bottom left, bottom right, top right, top left, left
    /// and right as it faces you unmirrored. For a piece that should take
    /// the shade of where it is, as the stone there does (a cobweb in the
    /// dark of its corner, a bier at a wall's foot).
    pub shade: [f32; 4],
    /// It stands in a strip of its own shade along its foot, as a fixed
    /// flat does (a card that may turn only a little: a slab at a wall's
    /// foot, whose pool of shade reaches only its middle).
    pub strip: bool,
    /// Which arrangement it belongs to, for whoever counts them.
    pub group: u8,
}

impl Order {
    /// `name` of `place`'s sheet at `at`, facing yaw 0, as painted: lit,
    /// rounded, unscaled, with no glow, halo or shade.
    pub fn new(place: &'static str, name: &'static str, form: Form, at: Vec3) -> Order {
        Order {
            place,
            name,
            form,
            hang: false,
            at,
            home: 0.0,
            mirror: false,
            scale: 1.0,
            turn: 0.0,
            normals: Normals::Fan,
            style: Style::Graded,
            class: Class::Lit,
            glow: 0.0,
            halo: None,
            shadow_from: None,
            shadow_most: SHADOW_MOST,
            ground: false,
            shade: [1.0; 4],
            strip: false,
            group: 0,
        }
    }
}

/// A shadow thrown across the floor: from under its piece's foot to its
/// tip, and half its width at each end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thrown {
    pub foot: Vec2,
    pub tip: Vec2,
    pub half: (f32, f32),
}

/// The shadow `order` throws, if it throws one: a piece of standing art
/// on the ground with a light of its own, away from that light, as long
/// as the piece is tall times how far the light is over how high it is,
/// at most [`SHADOW_MOST`] and the order's own `shadow_most`.
pub fn thrown(order: &Order, art: &PropArt) -> Option<Thrown> {
    let light = order.shadow_from?;
    if order.hang || order.form == Form::Decal || art.kind != Kind::Standing {
        return None;
    }
    let foot = Vec2::new(order.at.x, order.at.z);
    let away = foot - Vec2::new(light.x, light.z);
    let far = away.length();
    if far < 0.05 {
        return None;
    }
    let [w, h] = art.size.map(|v| v * order.scale);
    let length = (h * far / light.y.max(0.05))
        .min(SHADOW_MOST)
        .min(order.shadow_most);
    let half = w * SHADOW_WIDTH * 0.5;
    (length >= SHADOW_LEAST).then(|| Thrown {
        foot,
        tip: foot + away / far * length,
        half: (half, half * SHADOW_SPREAD),
    })
}

/// The yaw at which a prop faces along `dir` (across the ground): its
/// [`Order::home`].
pub fn yaw_toward(dir: Vec3) -> f32 {
    dir.x.atan2(dir.z)
}

/// What to draw on the floor shown. Replace it and the props are rebuilt
/// ([`PropSet::Furnish`]).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Orders(pub Vec<Order>);

/// What stands on the floor shown, in the order it was asked for.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Placed(pub Vec<PlacedProp>);

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedProp {
    pub place: &'static str,
    pub name: &'static str,
    pub at: Vec3,
    pub form: Form,
    /// Its own entity, if it has one (a card, a hanger, a piece that
    /// moves): fixed pieces are merged into shared meshes.
    pub entity: Option<Entity>,
}

/// A prop with an entity of its own.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropPiece {
    pub place: &'static str,
    pub name: &'static str,
}

/// How a prop is moved from where it stands, for whatever stirs it (a
/// draught, a passing creature): a roll about its pivot (the top of a
/// hanging prop, the foot of a standing one) in its own plane, and a lift
/// off its place. Written by small life, before [`PropSet::Turn`], which
/// applies it. A prop's `Transform` is this module's alone.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Sway {
    pub roll: f32,
    pub lift: f32,
}

/// Where a prop with its own entity stands and how far it may turn.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct Stance {
    at: Vec3,
    home: f32,
    swing: f32,
    turn: f32,
    scale: f32,
}

impl Stance {
    /// Its yaw for a camera looking along `cam_yaw`: square to the view,
    /// as far as its swing lets it turn from home.
    fn yaw(&self, cam_yaw: f32) -> f32 {
        self.home + wrap(cam_yaw - self.home).clamp(-self.swing, self.swing)
    }

    /// Where it is drawn: turned about the vertical first, then swayed in
    /// its own plane about its pivot, which stays where it stands (but for
    /// the sway's lift).
    fn pose(&self, cam_yaw: f32, sway: &Sway) -> Transform {
        Transform {
            translation: self.at + Vec3::Y * sway.lift,
            rotation: Quat::from_rotation_y(self.yaw(cam_yaw))
                * Quat::from_rotation_z(self.turn + sway.roll),
            scale: Vec3::splat(self.scale),
        }
    }
}

/// An angle brought into -PI..=PI.
fn wrap(angle: f32) -> f32 {
    let a = (angle + PI).rem_euclid(TAU) - PI;
    if a == -PI { PI } else { a }
}

/// The art called `name` on `place`'s sheet.
pub fn art(place: &str, name: &str) -> Option<&'static PropArt> {
    sheet(place)?.props.iter().find(|a| a.name == name)
}

fn sheet(place: &str) -> Option<&'static PropSheet> {
    SHEETS.iter().find(|s| s.place == place)
}

/// A sheet's size in pixels, from its PNG header.
fn sheet_size(sheet: &PropSheet) -> UVec2 {
    let be = |at: usize| u32::from_be_bytes(sheet.png[at..at + 4].try_into().expect("four bytes"));
    UVec2::new(be(16), be(20))
}

/// How each class of prop is drawn on a floor: how bright, and how much of
/// its painted colour it keeps before it is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gains {
    pub lit: f32,
    pub hero: f32,
    /// The dark class: what stands, and what hangs.
    pub frame: f32,
    pub hung: f32,
    pub flat: f32,
    /// Floor art.
    pub soft: f32,
    /// Every lit class's share of its painted colour (1 as painted).
    pub saturation: f32,
}

/// A floor's gains. In a stage, every lit piece is brightened as its walls
/// are (an arrangement's chief piece, the flats and a cobweb too: no class
/// lifts a piece above the stone it stands by), floor art as its ground
/// is, and the dark class at [`FRAME_GAIN`] and [`HUNG_GAIN`] of the walls'
/// (it only ever darkens, and stands only before a far light: `props.rs`);
/// every piece keeps the share of its painted colour its walls keep.
/// Anywhere else, the paint as it is.
pub fn gains(floor: &Floor) -> Gains {
    let (wall, ground, saturation) = match (floor.place, floor.stage) {
        (Place::Dungeon, Some(stage)) => (
            level::wall_gain(stage.theme),
            level::ground_gain(stage.theme),
            level::wall_saturation(stage.theme),
        ),
        _ => (1.0, 1.0, 1.0),
    };
    Gains {
        lit: wall,
        hero: wall,
        frame: wall * FRAME_GAIN,
        hung: wall * HUNG_GAIN,
        flat: wall,
        soft: ground,
        saturation,
    }
}

/// Which material a prop wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Paint {
    /// Cut out at half alpha, lit.
    Cut(Class),
    /// The dark class, of art that hangs.
    Hung,
    /// Blended over the floor, lit.
    Soft,
    /// Cut out, dark, unlit and out of the haze.
    Silhouette,
}

/// A material: a place's sheet, a paint, how strongly it glows (the bits
/// of an `f32`), and whether what wears it stands up modelled round
/// ([`Normals::Fan`]: a card or a flat, not a decal).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PaintKey {
    place: &'static str,
    paint: Paint,
    glow: u32,
    rounded: bool,
}

/// One prop's quad about its pivot, in its own frame (x across it, y up,
/// z out of its painted front; a floor decal lies in x and z, its top
/// toward -z): corners counter-clockwise from the bottom left.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Quad {
    corners: [Vec3; 4],
    normals: [Vec3; 4],
    uvs: [[f32; 2]; 4],
    shade: [f32; 4],
}

/// How much of the light on its lit flank a piece wearing `key` keeps on
/// its shaded one ([`CARD_FILL`]): what stands lit and modelled round, yes;
/// what is drawn dark, and what lies flat on a wall or the floor (it takes
/// the light as its surface does), no.
fn fill_of(key: PaintKey) -> f32 {
    match key.paint {
        Paint::Cut(Class::Lit | Class::Hero | Class::Flat) if key.rounded => CARD_FILL,
        _ => 0.0,
    }
}

/// Whether an order lies on the floor: a decal of floor art.
fn on_floor(order: &Order, art: &PropArt) -> bool {
    order.form == Form::Decal && art.kind == Kind::Floor
}

/// Whether an order gets an entity of its own: a card, whatever hangs,
/// and whatever moves by itself.
fn stands_alone(order: &Order) -> bool {
    matches!(order.form, Form::Card { .. })
        || order.hang
        || life::motion_of(order.place, order.name).is_some()
}

fn quad_of(order: &Order, art: &PropArt, sheet: UVec2) -> Quad {
    let [x, y, w, h] = art.rect.map(|v| v as f32);
    let (sw, sh) = (sheet.x as f32, sheet.y as f32);
    let (mut u0, mut u1) = (x / sw, (x + w) / sw);
    if order.mirror {
        (u0, u1) = (u1, u0);
    }
    let (v0, v1) = (y / sh, (y + h) / sh);
    let uvs = [[u0, v1], [u1, v1], [u1, v0], [u0, v0]];
    let [w, h] = art.size;
    let half = w * 0.5;
    if on_floor(order, art) {
        let deep = h * 0.5;
        return Quad {
            corners: [
                Vec3::new(-half, 0.0, deep),
                Vec3::new(half, 0.0, deep),
                Vec3::new(half, 0.0, -deep),
                Vec3::new(-half, 0.0, -deep),
            ],
            normals: [Vec3::Y; 4],
            uvs,
            shade: order.shade,
        };
    }
    let decal = order.form == Form::Decal;
    let (y0, y1) = match (order.hang, decal) {
        (true, _) => (-h, 0.0),
        (false, true) => (-h * 0.5, h * 0.5),
        (false, false) => (0.0, h),
    };
    let normals = match (decal, order.normals) {
        // Flat on its wall, it takes the light as the wall does.
        (true, _) => [Vec3::Z; 4],
        (false, Normals::Sun) => [Vec3::new(0.0, 0.8, 0.6); 4],
        (false, Normals::Fan) => {
            let (side, out) = FRAC_PI_4.sin_cos();
            let (rise, flat) = (PI / 6.0).sin_cos();
            let up = |n: Vec3| Vec3::new(n.x * flat, rise, n.z * flat);
            let (left, right) = (Vec3::new(-side, 0.0, out), Vec3::new(side, 0.0, out));
            [left, right, up(right), up(left)]
        }
    };
    // (A flat baked as the wall behind it is has that wall's shade at its
    // foot already.)
    let foot = if order.form == Form::Flat && !order.hang && order.shade == [1.0; 4] {
        FLAT_FOOT_SHADE
    } else {
        1.0
    };
    Quad {
        corners: [
            Vec3::new(-half, y0, 0.0),
            Vec3::new(half, y0, 0.0),
            Vec3::new(half, y1, 0.0),
            Vec3::new(-half, y1, 0.0),
        ],
        normals,
        uvs,
        shade: {
            let s = order.shade;
            [foot * s[0], foot * s[1], s[2], s[3]]
        },
    }
}

fn stance_of(order: &Order, art: &PropArt) -> Stance {
    if on_floor(order, art) {
        return Stance {
            at: order.at + Vec3::Y * FLOOR_LIFT,
            home: order.home + order.turn,
            swing: 0.0,
            turn: 0.0,
            scale: order.scale,
        };
    }
    Stance {
        at: order.at,
        home: order.home,
        swing: match order.form {
            Form::Card { swing } => swing.max(0.0),
            Form::Flat | Form::Decal => 0.0,
        },
        turn: order.turn,
        scale: order.scale,
    }
}

fn paint_of(order: &Order, art: &PropArt) -> PaintKey {
    let paint = if order.style == Style::Silhouette {
        Paint::Silhouette
    } else if on_floor(order, art) {
        Paint::Soft
    } else if order.class == Class::Frame && art.kind == Kind::Hanging {
        Paint::Hung
    } else {
        Paint::Cut(order.class)
    };
    // Only glowing art has anything in its sheet's glow mask, and a
    // silhouette is dark whatever it is.
    let glow = if art.glows && paint != Paint::Silhouette {
        order.glow.max(0.0)
    } else {
        0.0
    };
    PaintKey {
        place: order.place,
        paint,
        glow: glow.to_bits(),
        rounded: order.form != Form::Decal && order.normals == Normals::Fan,
    }
}

/// Where an order's halo is centred.
fn halo_at(order: &Order, art: &PropArt) -> Vec3 {
    let h = art.size[1] * order.scale;
    let front = Quat::from_rotation_y(order.home) * Vec3::Z * HALO_OUT;
    if on_floor(order, art) {
        order.at + Vec3::Y * (FLOOR_LIFT + HALO_OUT)
    } else if order.hang {
        order.at - Vec3::Y * h * HALO_DOWN + front
    } else if order.form == Form::Decal {
        order.at + front
    } else {
        order.at + Vec3::Y * h * HALO_UP + front
    }
}

/// Quads gathered into one mesh.
#[derive(Default)]
struct Quads {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    /// Which way each quad's picture runs across it, for its painted
    /// relief (`sprite_normals`).
    tangents: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Quads {
    /// Add `quad`, set where `place` puts it.
    fn push(&mut self, quad: &Quad, place: &Transform) {
        let base = self.positions.len() as u32;
        let card = sprite_normals::card_tangent(quad.corners, quad.uvs);
        for i in 0..4 {
            self.positions
                .push(place.transform_point(quad.corners[i]).to_array());
            self.normals
                .push((place.rotation * quad.normals[i]).normalize().to_array());
            let tangent = sprite_normals::tangent_at(card, quad.normals[i]);
            self.tangents.push(
                (place.rotation * tangent.truncate())
                    .extend(tangent.w)
                    .to_array(),
            );
            self.uvs.push(quad.uvs[i]);
            let s = quad.shade[i];
            self.colors.push([s, s, s, 1.0]);
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Add a shadow lying on the ground: its two corners at the foot it
    /// falls from, then its two far corners (the shadow's picture runs
    /// from its dark end at the foot to its faint end).
    fn push_flat(&mut self, corners: [Vec3; 4]) {
        self.push_lying(corners, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }

    /// [shadows] Add a quad lying on the ground, its picture's corners
    /// `uvs` at its own.
    fn push_lying(&mut self, corners: [Vec3; 4], uvs: [[f32; 2]; 4]) {
        let base = self.positions.len() as u32;
        for (corner, uv) in corners.into_iter().zip(uvs) {
            self.positions.push(corner.to_array());
            self.normals.push([0.0, 1.0, 0.0]);
            self.tangents.push([1.0, 0.0, 0.0, 1.0]);
            self.uvs.push(uv);
            self.colors.push([1.0; 4]);
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    fn into_mesh(self) -> Mesh {
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices));
        // Tangents only while the painted relief is on: a mesh that has
        // them is lit another way from behind, relief or none.
        if sprite_normals::on() {
            mesh.with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents)
        } else {
            mesh
        }
    }
}

/// A prop that gets an entity of its own.
struct Piece {
    /// Which of the placed props it is.
    index: usize,
    quad: Quad,
    paint: PaintKey,
    stance: Stance,
    shade: Option<ContactShadow>,
}

/// A halo to hang about a prop.
struct Glow {
    at: Vec3,
    radius: f32,
    color: Color,
    /// Fire flickers; glowing paint holds steady.
    flickers: bool,
}

/// What a list of orders comes to: every prop that can be drawn, the
/// merged meshes of the fixed ones by material (in the order first asked
/// for), the pieces with entities of their own, and the halos.
#[derive(Default)]
struct Layout {
    placed: Vec<PlacedProp>,
    merged: Vec<(PaintKey, Quads)>,
    pieces: Vec<Piece>,
    halos: Vec<Glow>,
    /// The thrown shadows and the strips of shade along the flats' feet,
    /// in one mesh on the floor.
    shade: Quads,
    /// [shadows] The thrown shadows again, each in its caster's own shape
    /// (its picture's corners), a mesh a place's sheet.
    shapes: Vec<(&'static str, Quads)>,
}

/// How far what hangs from the catacombs' rough rock runs up into it: the
/// rock overhead is hollowed above the walls' tops (`depth::Shade`), and a
/// stone cut off level with them would end in the air.
const ROCK_BITE: f32 = 0.24;

/// Lay the orders out. An order whose art is on no sheet is left out
/// (and said so).
fn lay_out(orders: &[Order]) -> Layout {
    let mut layout = Layout::default();
    for order in orders {
        let mut order = order.clone();
        if order.hang && order.place == "catacombs" {
            order.at.y += ROCK_BITE;
        }
        let order = &order;
        let (Some(sheet), Some(art)) = (sheet(order.place), art(order.place, order.name)) else {
            warn!("no prop {}/{} to draw", order.place, order.name);
            continue;
        };
        let quad = quad_of(order, art, sheet_size(sheet));
        let stance = stance_of(order, art);
        let paint = paint_of(order, art);
        let index = layout.placed.len();
        layout.placed.push(PlacedProp {
            place: order.place,
            name: order.name,
            at: order.at,
            form: order.form,
            entity: None,
        });
        if let Some((radius, color)) = order.halo {
            layout.halos.push(Glow {
                at: halo_at(order, art),
                radius,
                color,
                flickers: f32::from_bits(paint.glow) == 0.0,
            });
        }
        if let Some(shadow) = thrown(order, art) {
            let along = (shadow.tip - shadow.foot).normalize_or_zero();
            let side = along.perp();
            let foot = shadow.foot - along * SHADOW_BACK;
            let up = |p: Vec2| Vec3::new(p.x, SHADOW_LIFT, p.y);
            layout.shade.push_flat([
                up(foot - side * shadow.half.0),
                up(foot + side * shadow.half.0),
                up(shadow.tip + side * shadow.half.1),
                up(shadow.tip - side * shadow.half.1),
            ]);
            // [shadows] And its own outline over that: its picture from
            // its foot to the shadow's tip, as wide as it stands, a little
            // wider at the tip as the fall is.
            if crate::shadows::enabled() && order.style == Style::Graded {
                let half = art.size[0] * order.scale * 0.5;
                let over = |p: Vec2| Vec3::new(p.x, SHAPE_LIFT, p.y);
                let corners = [
                    over(shadow.foot - side * half),
                    over(shadow.foot + side * half),
                    over(shadow.tip + side * half * SHADOW_SPREAD),
                    over(shadow.tip - side * half * SHADOW_SPREAD),
                ];
                match layout.shapes.iter_mut().find(|(p, _)| *p == order.place) {
                    Some((_, quads)) => quads.push_lying(corners, quad.uvs),
                    None => {
                        let mut quads = Quads::default();
                        quads.push_lying(corners, quad.uvs);
                        layout.shapes.push((order.place, quads));
                    }
                }
            }
        }
        if (order.form == Form::Flat || order.strip)
            && !order.hang
            && art.kind == Kind::Standing
            && order.style == Style::Graded
        {
            // A fixed flat stands in a strip of its own shade, and so does
            // a slab that turns only a little.
            let turn = Quat::from_rotation_y(order.home);
            let (across, front) = (turn * Vec3::X, turn * Vec3::Z);
            let half = across * art.size[0] * order.scale * STRIP_WIDTH * 0.5;
            let foot = order.at.with_y(SHADOW_LIFT) - front * 0.01;
            let deep = front * STRIP_DEEP;
            layout.shade.push_flat([
                foot - half,
                foot + half,
                foot + half + deep,
                foot - half + deep,
            ]);
        }
        if stands_alone(order) {
            let card = matches!(order.form, Form::Card { .. });
            let shade = (card && order.ground && !order.hang).then(|| ContactShadow {
                radius: art.size[0] * order.scale * POOL_REACH,
                strength: POOL_STRENGTH,
            });
            layout.pieces.push(Piece {
                index,
                quad,
                paint,
                stance,
                shade,
            });
            continue;
        }
        let fixed = stance.pose(0.0, &Sway::default());
        match layout.merged.iter_mut().find(|(key, _)| *key == paint) {
            Some((_, quads)) => quads.push(&quad, &fixed),
            None => {
                let mut quads = Quads::default();
                quads.push(&quad, &fixed);
                layout.merged.push((paint, quads));
            }
        }
    }
    layout
}

/// A cut-out prop's material: its sheet at `gain`, masked at half alpha,
/// rough and dull, seen from both sides.
fn cut_material(sheet: Handle<Image>, gain: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::linear_rgb(gain, gain, gain),
        base_color_texture: Some(sheet),
        perceptual_roughness: 0.95,
        metallic: 0.0,
        reflectance: 0.1,
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        double_sided: true,
        ..default()
    }
}

/// A floor decal's material: its sheet blended over the floor, lit as the
/// floor is, and drawn before every other blended thing.
fn soft_material(sheet: Handle<Image>, gain: f32) -> StandardMaterial {
    StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        depth_bias: DECALS_FIRST,
        cull_mode: Some(bevy::render::render_resource::Face::Back),
        double_sided: false,
        ..cut_material(sheet, gain)
    }
}

/// A silhouette's material: its own dark picture ([`silhouette_image`]),
/// unlit, cut out, and outside the haze.
fn silhouette_material(picture: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false,
        ..cut_material(picture, 1.0)
    }
}

/// How dark the shadow's picture is `across` it (0 its middle line, 1 its
/// edge) and `along` it (0 at the foot it falls from, 1 at its tip): in a
/// few flat steps, like the pools of shade.
fn shadow_shade(across: f32, along: f32) -> f32 {
    let step = |bands: &[(f32, f32)], x: f32| {
        bands
            .iter()
            .find(|(end, _)| x < *end)
            .map_or(0.0, |&(_, dark)| dark)
    };
    step(&[(0.5, 1.0), (0.78, 0.6), (1.0, 0.25)], across)
        * step(
            &[
                (0.3, 1.0),
                (0.55, 0.75),
                (0.75, 0.45),
                (0.9, 0.22),
                (1.0, 0.08),
            ],
            along,
        )
}

/// The shadow's picture: black, its alpha the shade, darkest at the foot
/// (the top row) and fading to the tip.
fn shadow_image() -> Image {
    let (w, h) = SHADOW_PX;
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let across = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0).abs();
            let along = (y as f32 + 0.5) / h as f32;
            data.extend_from_slice(&[0, 0, 0, (shadow_shade(across, along) * 255.0).round() as u8]);
        }
    }
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// The thrown shadows' material: black, unlit, blended over the floor
/// (and the floor decals) and under the pools of shade and the mist; the
/// haze takes it with distance as it takes the ground.
fn shadow_material(picture: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, SHADOW_DARK),
        base_color_texture: Some(picture),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        depth_bias: SHADOWS_FIRST,
        cull_mode: None,
        double_sided: true,
        ..default()
    }
}

/// [shadows] The material of the thrown shadows in their casters' shapes:
/// a place's own sheet in black, one tone where its paint is, blended over
/// the soft fall under it. Outside the haze: the floor under it has taken
/// the haze already, and a black that took it too would lie over lit
/// flags as a pale film, not a shadow.
fn shape_material(sheet: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, SHAPE_DARK),
        depth_bias: SHAPES_FIRST,
        fog_enabled: false,
        ..shadow_material(sheet)
    }
}

/// A sheet's props as `textures::prop_mipmaps` takes them: each rect, and
/// whether it is drawn cut (all but floor art).
fn rects(sheet: &PropSheet) -> Vec<(URect, bool)> {
    sheet
        .props
        .iter()
        .map(|a| {
            let [x, y, w, h] = a.rect;
            (URect::new(x, y, x + w, y + h), a.kind != Kind::Floor)
        })
        .collect()
}

/// A sheet's picture, with its mips ([`painted`]).
fn sheet_image(sheet: &PropSheet) -> Image {
    steps::now(sheet_image_steps(sheet))
}

/// [`sheet_image`], a piece of its paint or a stretch of its levels a step
/// (`steps.rs`).
async fn sheet_image_steps(sheet: &PropSheet) -> Image {
    let painted = painted_steps(sheet).await;
    textures::prop_mipmaps_steps(painted, &rects(sheet)).await
}

/// A sheet's paint as it is drawn: as painted, but for what is painted as
/// dust ([`DUST`]) on the walls of its stage, and on a sheet painted into
/// its stone ([`INTO_STONE`]) every other piece, into its wall's stone or
/// (floor art) its ground's.
#[cfg(test)]
fn painted(sheet: &PropSheet) -> Image {
    steps::now(painted_steps(sheet))
}

/// [`painted`], a piece a step (`steps.rs`).
async fn painted_steps(sheet: &PropSheet) -> Image {
    let mut image = textures::embedded(sheet.png);
    steps::pause().await;
    if let Some(stone) = stone_light(sheet.place) {
        steps::pause().await;
        for art in sheet.props.iter().filter(|a| DUST.contains(&a.name)) {
            dust(&mut image, art, stone * WEB_LIFT);
        }
    }
    if INTO_STONE.contains(&sheet.place) {
        for art in sheet.props.iter().filter(|a| !DUST.contains(&a.name)) {
            steps::pause().await;
            if let Some(stone) = stone_paint(sheet.place, art.kind == Kind::Floor) {
                let most = if PALE.contains(&art.name) {
                    PALE_MOST
                } else {
                    PROP_MOST
                };
                into_stone(&mut image, art.rect, stone, STONE_LEAST, most);
            }
        }
    }
    for art in sheet.props {
        let one = INTO_STONE_PIECES
            .iter()
            .find(|&&(place, name, _, _)| place == sheet.place && name == art.name);
        if one.is_some() || INTO_ITSELF.contains(&(sheet.place, art.name)) {
            steps::pause().await;
        }
        if let Some(&(_, _, most, hue)) = one
            && let Some(stone) = piece_stone(sheet.place, hue)
        {
            into_stone(&mut image, art.rect, stone, 0.0, most);
        }
        if INTO_ITSELF.contains(&(sheet.place, art.name))
            && let Some(own) = paint_mean(&image, art.rect)
        {
            into_stone(&mut image, art.rect, own, 0.0, 1.0);
        }
    }
    image
}

/// The mean colour (linear) of the opaque paint in `rect` of `image`.
pub(crate) fn paint_mean(image: &Image, rect: [u32; 4]) -> Option<Vec3> {
    let width = image.width();
    let data = image.data.as_ref()?;
    let [x, y, w, h] = rect;
    let paints: Vec<Vec3> = (y..y + h)
        .flat_map(|py| (x..x + w).map(move |px| ((py * width + px) * 4) as usize))
        .filter(|&i| data[i + 3] >= 128)
        .map(|i| {
            let c = Color::srgb_u8(data[i], data[i + 1], data[i + 2]).to_linear();
            Vec3::new(c.red, c.green, c.blue)
        })
        .collect();
    (!paints.is_empty()).then(|| paints.iter().sum::<Vec3>() / paints.len() as f32)
}

/// The stage whose props a sheet holds, if it is a stage's.
fn stage_of(place: &str) -> Option<Theme> {
    match place {
        "tombs" => Some(Theme::Tombs),
        "crypt" => Some(Theme::Crypt),
        "catacombs" => Some(Theme::Catacombs),
        "haunted" => Some(Theme::Haunted),
        "keep" => Some(Theme::FallenKeep),
        "ember" => Some(Theme::EmberDeep),
        _ => None,
    }
}

/// The mean light of the paint of the walls of `place`'s stage (linear
/// luminance of the kit's wall texture), if it is a stage.
fn stone_light(place: &str) -> Option<f32> {
    let wall = textures::embedded(KITS[stage_of(place)? as usize].textures[0]);
    let lights: Vec<f32> = wall
        .data
        .as_ref()
        .expect("decoded image has data")
        .chunks_exact(4)
        .filter(|p| p[3] >= 128)
        .map(|p| Color::srgb_u8(p[0], p[1], p[2]).to_linear().luminance())
        .collect();
    Some(lights.iter().sum::<f32>() / lights.len().max(1) as f32)
}

/// The mean colour (linear) of the paint of the walls of `place`'s stage,
/// or of its ground (`floor`), if it is a stage: what a piece painted into
/// its stone ([`into_stone`]) takes its colour and value from (both are
/// drawn at the same gain: the walls' for what stands, the ground's for
/// floor art).
fn stone_paint(place: &str, floor: bool) -> Option<Vec3> {
    kit_paint(place, usize::from(floor))
}

/// The stone a piece of [`INTO_STONE_PIECES`] is painted into: the mean
/// colour of its stage kit's painting `hue`, at the walls' light.
fn piece_stone(place: &str, hue: usize) -> Option<Vec3> {
    let (colour, walls) = (kit_paint(place, hue)?, kit_paint(place, 0)?);
    let light = |v: Vec3| LinearRgba::rgb(v.x, v.y, v.z).luminance().max(1e-6);
    Some(colour * light(walls) / light(colour))
}

/// The mean colour (linear) of the paint of the `index`th of `place`'s
/// stage kit's paintings (`StageKit::textures`), if it is a stage.
fn kit_paint(place: &str, index: usize) -> Option<Vec3> {
    let kit = &KITS[stage_of(place)? as usize];
    let stone = textures::embedded(kit.textures[index]);
    let paints: Vec<Vec3> = stone
        .data
        .as_ref()
        .expect("decoded image has data")
        .chunks_exact(4)
        .filter(|p| p[3] >= 128)
        .map(|p| {
            let c = Color::srgb_u8(p[0], p[1], p[2]).to_linear();
            Vec3::new(c.red, c.green, c.blue)
        })
        .collect();
    Some(paints.iter().sum::<Vec3>() / paints.len().max(1) as f32)
}

/// Paint the piece in `rect` of `image` into the stone it stands by
/// ([`INTO_STONE`], [`INTO_STONE_PIECES`], and foliage: `level.rs`):
/// `stone` the mean colour (linear) of that stone's paint, and the piece
/// at least `least` and at most `most` times as bright. In Oklab, each
/// painted pixel keeps its own lightness (all of them moved by one factor
/// where the piece's mean light was outside those bounds of its stone's,
/// so its modelling stays), takes the stone's chroma for that lightness in
/// the stone's hue
/// (leaning at most [`OWN_LEAN`] toward its own mean's), and keeps
/// [`OWN_COLOUR`] of its own departure from its mean colour: lit by the
/// same light, it reads as the stone round it does, a little of its own
/// colour in it.
pub(crate) fn into_stone(image: &mut Image, rect: [u32; 4], stone: Vec3, least: f32, most: f32) {
    let width = image.width() as usize;
    let data = image.data.as_mut().expect("decoded image has data");
    let [x, y, w, h] = rect.map(|v| v as usize);
    let linear = |p: &[u8]| Color::srgb_u8(p[0], p[1], p[2]).to_linear();
    let painted: Vec<usize> = (y..y + h)
        .flat_map(|py| (x..x + w).map(move |px| (py * width + px) * 4))
        .filter(|&i| data[i + 3] > 0)
        .collect();
    let opaque: Vec<Vec3> = painted
        .iter()
        .filter(|&&i| data[i + 3] >= 128)
        .map(|&i| {
            let c = linear(&data[i..i + 3]);
            Vec3::new(c.red, c.green, c.blue)
        })
        .collect();
    if opaque.is_empty() {
        return;
    }
    let mean = opaque.iter().sum::<Vec3>() / opaque.len() as f32;
    let rgb = |v: Vec3| LinearRgba::rgb(v.x, v.y, v.z);
    // Linear light scaled by `k` scales all three of Oklab's by its cube
    // root.
    let (light, host) = (rgb(mean).luminance().max(1e-6), rgb(stone).luminance());
    let k = (light.clamp(least * host, most * host) / light).cbrt();
    let (host, own) = (Oklaba::from(rgb(stone)), Oklaba::from(rgb(mean)));
    let host_hue = host.b.atan2(host.a);
    let hue = host_hue + wrap(own.b.atan2(own.a) - host_hue).clamp(-OWN_LEAN, OWN_LEAN);
    let per_light = host.a.hypot(host.b) / host.lightness.max(1e-6);
    for i in painted {
        let p = Oklaba::from(linear(&data[i..i + 3]));
        let lightness = p.lightness * k;
        let chroma = per_light * lightness;
        let c = LinearRgba::from(Oklaba::new(
            lightness,
            chroma * hue.cos() + OWN_COLOUR * (p.a - own.a) * k,
            chroma * hue.sin() + OWN_COLOUR * (p.b - own.b) * k,
            1.0,
        ));
        let srgb = Color::linear_rgb(c.red.max(0.0), c.green.max(0.0), c.blue.max(0.0))
            .to_srgba()
            .to_u8_array();
        data[i..i + 3].copy_from_slice(&srgb[..3]);
    }
}

/// Paint `art` in `image` as dust on a web ([`DUST`]), its brightest
/// threads `most` (linear luminance). Each painted pixel keeps where its
/// light falls between the art's dark and its bright (the tenth and the
/// ninety-ninth hundredth of its pixels, by light: the few brightest are
/// no brighter than the threads about them) and takes a light that far
/// from [`WEB_FLOOR`] to 1 of `most`, in the art's own mean colour at
/// [`WEB_TINT`] of its strength. A web hangs with its art's left edge in
/// an inside corner (mirrored, its picture turns with it), so it is
/// darkened toward that edge as the stone of a corner is
/// (`depth::corner_shade`): sharply, within a few centimetres, as one quad
/// baked at its corners could not be.
fn dust(image: &mut Image, art: &PropArt, most: f32) {
    let width = image.width() as usize;
    let data = image.data.as_mut().expect("decoded image has data");
    let [x, y, w, h] = art.rect.map(|v| v as usize);
    // How far the middle of a column is from the art's left edge, in
    // metres.
    let from_corner = |px: usize| ((px - x) as f32 + 0.5) * art.size[0] / w as f32;
    let at = |px: usize, py: usize| (py * width + px) * 4;
    let linear = |p: &[u8]| Color::srgb_u8(p[0], p[1], p[2]).to_linear();
    let painted: Vec<usize> = (y..y + h)
        .flat_map(|py| (x..x + w).map(move |px| (px, py)))
        .map(|(px, py)| at(px, py))
        .filter(|&i| data[i + 3] > 0)
        .collect();
    let opaque: Vec<LinearRgba> = painted
        .iter()
        .filter(|&&i| data[i + 3] >= 128)
        .map(|&i| linear(&data[i..i + 3]))
        .collect();
    if opaque.is_empty() {
        return;
    }
    let mut lights: Vec<f32> = opaque.iter().map(|c| c.luminance()).collect();
    lights.sort_by(f32::total_cmp);
    let rank = |q: f32| lights[((lights.len() - 1) as f32 * q).round() as usize];
    let (dark, bright) = (rank(0.1), rank(0.99));
    let mean = opaque
        .iter()
        .map(|c| Vec3::new(c.red, c.green, c.blue))
        .sum::<Vec3>()
        / opaque.len() as f32;
    // Its own colour, at luminance 1, then mostly grey (still at 1).
    let tint = Vec3::ONE.lerp(
        mean / LinearRgba::rgb(mean.x, mean.y, mean.z)
            .luminance()
            .max(1e-6),
        WEB_TINT,
    );
    for i in painted {
        let own = linear(&data[i..i + 3]).luminance();
        let t = ((own - dark) / (bright - dark).max(1e-6)).clamp(0.0, 1.0);
        let corner = depth::corner_shade(from_corner(i / 4 % width));
        let c = tint * most * (WEB_FLOOR + (1.0 - WEB_FLOOR) * t) * corner;
        let srgb = Color::linear_rgb(c.x, c.y, c.z).to_srgba().to_u8_array();
        data[i..i + 3].copy_from_slice(&srgb[..3]);
    }
}

/// The one colour a place's glowing paint shines in, where it is not the
/// paint's own: the catacombs' fungus glows the green of their shrine
/// crystal (its painted body keeps its hue), so the stage has one cold
/// accent, not two.
fn glow_tint(place: &str) -> Option<Color> {
    (place == "catacombs").then_some(Color::srgb(0.55, 1.0, 0.5))
}

/// Whether a place's glowing paint drains into the haze with distance like
/// the stone round it, rather than resisting it as bright paint does: the
/// catacombs' fungus, so a far one melts into their pale haze instead of
/// punching a hole in it. The ember deep's lava keeps resisting, so a far
/// seam still shows its colour, as a far light does.
fn glow_drains(place: &str) -> bool {
    place == "catacombs"
}

/// What glows of a sheet (`textures::glow_mask`), if any of its props do:
/// in its paint's own colours, or all in the place's one ([`glow_tint`]).
fn sheet_glow(sheet: &PropSheet) -> Option<Image> {
    steps::now(sheet_glow_steps(sheet))
}

/// [`sheet_glow`], a piece or a stretch of its levels a step (`steps.rs`).
async fn sheet_glow_steps(sheet: &PropSheet) -> Option<Image> {
    let glowing: Vec<URect> = rects(sheet)
        .into_iter()
        .zip(sheet.props)
        .filter(|(_, a)| a.glows)
        .map(|((rect, _), _)| rect)
        .collect();
    if glowing.is_empty() {
        return None;
    }
    let decoded = textures::embedded(sheet.png);
    steps::pause().await;
    let mut mask = textures::glow_mask_steps(&decoded, &glowing).await;
    if let Some(tint) = glow_tint(sheet.place) {
        let tint = tint.to_linear();
        let to_linear = |c: u8| (c as f32 / 255.0).powf(2.2);
        let to_srgb = |l: f32| (l.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
        // Every level: as bright as it was, in the one colour.
        for p in mask
            .data
            .as_mut()
            .expect("the mask has data")
            .chunks_exact_mut(4)
        {
            let most = to_linear(p[0].max(p[1]).max(p[2]));
            p[..3].copy_from_slice(&[tint.red, tint.green, tint.blue].map(|c| to_srgb(c * most)));
        }
    }
    Some(mask)
}

/// A sheet repainted for silhouettes: [`SILHOUETTE_PAINT`] of its paint
/// (in linear light) over [`SILHOUETTE_DARK`], its cut-outs as they were.
fn silhouette_image(sheet: &PropSheet) -> Image {
    steps::now(silhouette_image_steps(sheet))
}

/// [`silhouette_image`], a stretch of its levels a step (`steps.rs`).
async fn silhouette_image_steps(sheet: &PropSheet) -> Image {
    let mut image = textures::embedded(sheet.png);
    steps::pause().await;
    let to_linear = |c: u8| (c as f32 / 255.0).powf(2.2);
    let to_srgb = |l: f32| (l.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    for p in image
        .data
        .as_mut()
        .expect("decoded image has data")
        .chunks_exact_mut(4)
    {
        if p[3] == 0 {
            continue;
        }
        let paint = Vec3::new(to_linear(p[0]), to_linear(p[1]), to_linear(p[2]));
        let dark = paint * SILHOUETTE_PAINT + SILHOUETTE_DARK;
        p[..3].copy_from_slice(&[to_srgb(dark.x), to_srgb(dark.y), to_srgb(dark.z)]);
    }
    steps::pause().await;
    textures::prop_mipmaps_steps(image, &rects(sheet)).await
}

/// One place's pictures and the materials made from them so far.
struct PlacePictures {
    sheet: Handle<Image>,
    /// Its sheet of painted normals (`sprite_normals`), once a material
    /// wears it.
    normals: Option<Handle<Image>>,
    /// Its glow mask, once made (none if nothing on it glows).
    glow: Option<Option<Handle<Image>>>,
    graded: HashMap<PaintKey, Handle<GradedMaterial>>,
    silhouette: Option<Handle<StandardMaterial>>,
}

/// The pictures and materials of the props on the floor shown, by place.
/// Emptied when the floor changes, so a place's pictures are held only
/// while it is on screen.
#[derive(Resource, Default)]
pub struct PropPictures {
    places: HashMap<&'static str, PlacePictures>,
}

/// A material handle of either kind.
enum Wear {
    Graded(Handle<GradedMaterial>),
    Plain(Handle<StandardMaterial>),
}

impl PropPictures {
    /// [shadows] A place's sheet, once anything of it is worn.
    fn sheet_of(&self, place: &str) -> Option<Handle<Image>> {
        self.places.get(place).map(|p| p.sheet.clone())
    }

    /// The material for `key`, made on first use: `None` if its place has
    /// no sheet.
    fn wear(
        &mut self,
        key: PaintKey,
        look: &Look,
        gains: Gains,
        images: &mut Assets<Image>,
        graded: &mut Assets<GradedMaterial>,
        plain: &mut Assets<StandardMaterial>,
    ) -> Option<Wear> {
        let sheet = sheet(key.place)?;
        let place = self
            .places
            .entry(key.place)
            .or_insert_with(|| PlacePictures {
                sheet: images.add(sheet_image(sheet)),
                normals: None,
                glow: Some(sheet_glow(sheet).map(|mask| images.add(mask))),
                graded: HashMap::default(),
                silhouette: None,
            });
        let gain = match key.paint {
            Paint::Silhouette => {
                let material = place.silhouette.get_or_insert_with(|| {
                    plain.add(silhouette_material(images.add(silhouette_image(sheet))))
                });
                return Some(Wear::Plain(material.clone()));
            }
            Paint::Cut(Class::Lit) => gains.lit,
            Paint::Soft => gains.soft,
            Paint::Cut(Class::Hero) => gains.hero,
            Paint::Cut(Class::Frame) => gains.frame,
            Paint::Hung => gains.hung,
            Paint::Cut(Class::Flat) => gains.flat,
        };
        if let Some(material) = place.graded.get(&key) {
            return Some(Wear::Graded(material.clone()));
        }
        let mut base = match key.paint {
            Paint::Soft => soft_material(place.sheet.clone(), gain),
            _ => cut_material(place.sheet.clone(), gain),
        };
        let glow = f32::from_bits(key.glow);
        let mask = place
            .glow
            .get_or_insert_with(|| sheet_glow(sheet).map(|mask| images.add(mask)));
        if let (true, Some(mask)) = (glow > 0.0, mask) {
            base.emissive = LinearRgba::rgb(glow, glow, glow);
            base.emissive_texture = Some(mask.clone());
        }
        let resist = if glow > 0.0 && glow_drains(key.place) {
            0.0
        } else {
            look.resist()
        };
        // Its painted relief, while that is on: the place's sheet of
        // normals, laid out as its colours are (a small sheet: decoded
        // when the first material wears it).
        let relief = sprite_normals::on()
            .then(|| sprite_normals::props(key.place))
            .flatten();
        if let Some(png) = relief {
            let normals = place.normals.get_or_insert_with(|| {
                images.add(sprite_normals::sheet(png, sprite_normals::PROP_LEVELS))
            });
            base.normal_map_texture = Some(normals.clone());
        }
        let mut material = look.graded_prop(base, fill_of(key), gains.saturation, resist);
        if relief.is_some() {
            // (What stands or hangs has a rim for a light to catch; what
            // lies flat on a wall or the floor has none.)
            material
                .extension
                .set_relief(sprite_normals::prop_relief(key.rounded));
        }
        let material = graded.add(material);
        place.graded.insert(key, material.clone());
        Some(Wear::Graded(material))
    }
}

/// One of a place's pictures (`PropPictures`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Picture {
    Sheet,
    Glow,
    Silhouette,
}

impl PropPictures {
    /// The next of the pictures `key` wears that is not made yet, if any:
    /// its place's sheet, its glow, its silhouettes, in that order, as
    /// [`wear`] makes them (`Self::wear`).
    fn wanting(&self, key: PaintKey) -> Option<Picture> {
        sheet(key.place)?;
        let Some(place) = self.places.get(key.place) else {
            return Some(Picture::Sheet);
        };
        if place.glow.is_none() {
            return Some(Picture::Glow);
        }
        (key.paint == Paint::Silhouette && place.silhouette.is_none())
            .then_some(Picture::Silhouette)
    }

    /// Put `made` in as `key`'s place's `picture`.
    fn put(
        &mut self,
        key: PaintKey,
        picture: Picture,
        made: Option<Image>,
        images: &mut Assets<Image>,
        plain: &mut Assets<StandardMaterial>,
    ) {
        match (picture, self.places.get_mut(key.place)) {
            (Picture::Sheet, _) => {
                let Some(made) = made else {
                    return;
                };
                self.places.insert(
                    key.place,
                    PlacePictures {
                        sheet: images.add(made),
                        normals: None,
                        glow: None,
                        graded: HashMap::default(),
                        silhouette: None,
                    },
                );
            }
            (Picture::Glow, Some(place)) => {
                place.glow = Some(made.map(|mask| images.add(mask)));
            }
            (Picture::Silhouette, Some(place)) => {
                if let Some(made) = made {
                    place.silhouette = Some(plain.add(silhouette_material(images.add(made))));
                }
            }
            _ => {}
        }
    }
}

/// Making `picture` of `sheet`, a stretch at a time (`steps.rs`).
fn making(picture: Picture, sheet: &'static PropSheet) -> Steps<Option<Image>> {
    Steps::new(async move {
        match picture {
            Picture::Sheet => Some(sheet_image_steps(sheet).await),
            Picture::Glow => sheet_glow_steps(sheet).await,
            Picture::Silhouette => Some(silhouette_image_steps(sheet).await),
        }
    })
}

/// The pictures what `orders` asks for wears on `floor`, made ahead of its
/// level's building (`ahead.rs`) a picture or a material a step
/// ([`Furnishing::step`]): its sheets decoded and its materials made, as
/// [`furnish`] would make them.
pub(crate) struct Furnishing {
    keys: Vec<PaintKey>,
    /// How many of `keys` wear what they wear, made.
    worn: usize,
    look: Look,
    gains: Gains,
    pictures: PropPictures,
    /// A picture on its way.
    making: Option<(Picture, Steps<Option<Image>>)>,
}

impl Furnishing {
    pub(crate) fn new(orders: &[Order], floor: &Floor) -> Self {
        let Layout { merged, pieces, .. } = lay_out(orders);
        let keys = merged.iter().map(|(key, _)| *key);
        Furnishing {
            keys: keys.chain(pieces.iter().map(|p| p.paint)).collect(),
            worn: 0,
            look: Look::of(floor),
            gains: gains(floor),
            pictures: PropPictures::default(),
            making: None,
        }
    }

    /// One step: a stretch of a picture, or a material, made. True once
    /// all are.
    pub(crate) fn step(
        &mut self,
        images: &mut Assets<Image>,
        graded: &mut Assets<GradedMaterial>,
        plain: &mut Assets<StandardMaterial>,
    ) -> bool {
        let Some(&key) = self.keys.get(self.worn) else {
            return true;
        };
        if let Some(picture) = self.pictures.wanting(key)
            && let Some(sheet) = sheet(key.place)
        {
            let (_, steps) = self
                .making
                .get_or_insert_with(|| (picture, making(picture, sheet)));
            if let Some(made) = steps.step() {
                self.making = None;
                self.pictures.put(key, picture, made, images, plain);
            }
            return false;
        }
        let Furnishing {
            look,
            gains,
            pictures,
            ..
        } = self;
        pictures.wear(key, look, *gains, images, graded, plain);
        self.worn += 1;
        self.worn == self.keys.len()
    }

    /// The pictures, all made.
    pub(crate) fn finish(
        mut self,
        images: &mut Assets<Image>,
        graded: &mut Assets<GradedMaterial>,
        plain: &mut Assets<StandardMaterial>,
    ) -> PropPictures {
        while !self.step(images, graded, plain) {}
        self.pictures
    }
}

/// Spawn under `parent` one of each kind of thing what `orders` asks for
/// draws on `floor`, as [`furnish`] draws it (its merged stone, a piece of
/// each picture, its shade, a halo), in the pictures made ahead: for
/// warming the pipelines they need ahead of the step through
/// (`ahead.rs`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_drawn(
    parent: &mut ChildSpawnerCommands,
    orders: &[Order],
    floor: &Floor,
    pictures: &mut PropPictures,
    torch: &TorchAssets,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    graded: &mut Assets<GradedMaterial>,
    plain: &mut Assets<StandardMaterial>,
) {
    let Layout {
        merged,
        pieces,
        halos,
        shade,
        ..
    } = lay_out(orders);
    let look = Look::of(floor);
    let gains = gains(floor);
    let mut wear = |key: PaintKey| pictures.wear(key, &look, gains, images, graded, plain);
    let spawn = |parent: &mut ChildSpawnerCommands, wear: Option<Wear>, mesh: Handle<Mesh>| {
        let mut entity = parent.spawn(Mesh3d(mesh));
        match wear {
            Some(Wear::Graded(m)) => entity.insert(MeshMaterial3d(m)),
            Some(Wear::Plain(m)) => entity.insert(MeshMaterial3d(m)),
            None => &mut entity,
        };
    };
    for (key, quads) in merged {
        let wear = wear(key);
        spawn(parent, wear, meshes.add(quads.into_mesh()));
    }
    let mut seen = Vec::new();
    for piece in pieces {
        if seen.contains(&piece.paint) {
            continue;
        }
        seen.push(piece.paint);
        let mut quads = Quads::default();
        quads.push(&piece.quad, &Transform::IDENTITY);
        let wear = wear(piece.paint);
        spawn(parent, wear, meshes.add(quads.into_mesh()));
    }
    if !shade.is_empty() {
        parent.spawn((
            Mesh3d(meshes.add(shade.into_mesh())),
            MeshMaterial3d(plain.add(shadow_material(images.add(shadow_image())))),
            bevy::light::NotShadowCaster,
        ));
    }
    if let Some(halo) = halos.first() {
        lighting::spawn_halo(
            parent,
            torch,
            plain,
            halo.at,
            halo.radius,
            halo.color,
            0.0,
            lighting::Motion::Steady,
        );
    }
}

/// Everything built from the orders, under the level: replaced as a
/// whole.
/// Spawn under `parent` the props `orders` asks for on `floor`, as
/// [`furnish`] builds them under a level, in `pictures` (made ahead): for
/// the next area seen live through the arch (`beyond.rs`). Nothing is
/// listed in [`Placed`]: the area is only seen from here.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_beyond(
    parent: &mut ChildSpawnerCommands,
    orders: &[Order],
    floor: &Floor,
    pictures: &mut PropPictures,
    torch: &TorchAssets,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    graded: &mut Assets<GradedMaterial>,
    plain: &mut Assets<StandardMaterial>,
    pools: (Option<&contact::ContactAssets>, &level::GroundHeights),
) {
    let Layout {
        merged,
        pieces,
        halos,
        shade,
        ..
    } = lay_out(orders);
    // Where the eye stands as you arrive (its pools turn to the eye beyond
    // as it moves).
    let arrive = level::cell_center(floor.start);
    let look = Look::of(floor);
    let gains = gains(floor);
    let mut wear = |key: PaintKey| pictures.wear(key, &look, gains, images, graded, plain);
    let merged: Vec<(Option<Wear>, Mesh)> = merged
        .into_iter()
        .map(|(key, quads)| (wear(key), quads.into_mesh()))
        .collect();
    let pieces: Vec<(Option<Wear>, Piece)> = pieces
        .into_iter()
        .map(|piece| (wear(piece.paint), piece))
        .collect();
    if !shade.is_empty() {
        parent.spawn((
            Mesh3d(meshes.add(shade.into_mesh())),
            MeshMaterial3d(plain.add(shadow_material(images.add(shadow_image())))),
            bevy::light::NotShadowCaster,
        ));
    }
    let worn = |entity: &mut EntityCommands, wear: Option<Wear>| {
        match wear {
            Some(Wear::Graded(m)) => entity.insert(MeshMaterial3d(m)),
            Some(Wear::Plain(m)) => entity.insert(MeshMaterial3d(m)),
            None => entity,
        };
    };
    for (wear, mesh) in merged {
        worn(&mut parent.spawn(Mesh3d(meshes.add(mesh))), wear);
    }
    for (wear, piece) in pieces {
        let mut quads = Quads::default();
        quads.push(&piece.quad, &Transform::IDENTITY);
        let pose = piece.stance.pose(piece.stance.home, &Sway::default());
        let mut entity = parent.spawn((
            piece.stance,
            Sway::default(),
            Mesh3d(meshes.add(quads.into_mesh())),
            pose,
        ));
        worn(&mut entity, wear);
        // Its pool of shade, as it will lie once you are through (laid as a
        // piece of the area, so nothing appears under it as you cross).
        if let Some(shade) = piece.shade {
            let at = pose.translation;
            contact::spawn_beyond(parent, pools.0, shade, at, pools.1.at(at), arrive);
        }
    }
    for (i, halo) in halos.iter().enumerate() {
        lighting::spawn_halo(
            parent,
            torch,
            plain,
            halo.at,
            halo.radius,
            halo.color,
            i as f32 * 1.7,
            if halo.flickers {
                lighting::Motion::Flicker
            } else {
                lighting::Motion::Steady
            },
        );
    }
}

#[derive(Component)]
struct Furniture;

/// Build what [`Orders`] asks for, as children of the level, when the
/// orders change or the level is rebuilt; and say what was built in
/// [`Placed`].
#[allow(clippy::too_many_arguments)]
fn furnish(
    mut commands: Commands,
    run: Res<Run>,
    orders: Res<Orders>,
    torch: Option<Res<TorchAssets>>,
    roots: Query<Entity, With<LevelRoot>>,
    old: Query<Entity, With<Furniture>>,
    mut placed: ResMut<Placed>,
    mut pictures: ResMut<PropPictures>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut graded: ResMut<Assets<GradedMaterial>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut furnished: Local<Option<Entity>>,
    mut ahead: Option<ResMut<crate::ahead::Ahead>>,
) {
    let _span = crate::spans::span("props:furnish");
    let Some(root) = roots.iter().next() else {
        return;
    };
    let rebuilt = *furnished != Some(root);
    if !rebuilt && !orders.is_changed() {
        return;
    }
    *furnished = Some(root);
    crate::spans::flush_begin(&mut commands, "flush:props");
    for entity in &old {
        commands.entity(entity).try_despawn();
    }
    if rebuilt {
        // Another floor: let go of the last one's pictures (taking those
        // made ahead for it, `ahead.rs`).
        *pictures = ahead
            .as_mut()
            .and_then(|a| a.take_pictures((run.run_seed, run.depth)))
            .unwrap_or_default();
    }
    let Layout {
        placed: mut list,
        merged,
        pieces,
        halos,
        shade,
        shapes,
    } = lay_out(&orders.0);
    if list.is_empty() {
        if !placed.0.is_empty() {
            placed.0.clear();
        }
        return;
    }
    let look = Look::of(&run.floor);
    let gains = gains(&run.floor);
    let mut wear =
        |key: PaintKey| pictures.wear(key, &look, gains, &mut images, &mut graded, &mut plain);
    let merged: Vec<(Option<Wear>, Mesh)> = merged
        .into_iter()
        .map(|(key, quads)| (wear(key), quads.into_mesh()))
        .collect();
    let pieces: Vec<(Option<Wear>, Piece)> = pieces
        .into_iter()
        .map(|piece| (wear(piece.paint), piece))
        .collect();
    let shade = (!shade.is_empty()).then(|| {
        (
            meshes.add(shade.into_mesh()),
            plain.add(shadow_material(images.add(shadow_image()))),
        )
    });
    // [shadows] The thrown shadows in their casters' shapes.
    let shapes: Vec<(Handle<Mesh>, Handle<StandardMaterial>)> = shapes
        .into_iter()
        .filter_map(|(place, quads)| {
            let sheet = pictures.sheet_of(place)?;
            Some((
                meshes.add(quads.into_mesh()),
                plain.add(shape_material(sheet)),
            ))
        })
        .collect();
    commands.entity(root).with_children(|level| {
        level
            .spawn((Furniture, Transform::default(), Visibility::default()))
            .with_children(|parent| {
                if let Some((mesh, material)) = shade {
                    parent.spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(material),
                        bevy::light::NotShadowCaster,
                    ));
                }
                for (mesh, material) in shapes {
                    parent.spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(material),
                        bevy::light::NotShadowCaster,
                    ));
                }
                for (wear, mesh) in merged {
                    let mut entity = parent.spawn(Mesh3d(meshes.add(mesh)));
                    match wear {
                        Some(Wear::Graded(m)) => entity.insert(MeshMaterial3d(m)),
                        Some(Wear::Plain(m)) => entity.insert(MeshMaterial3d(m)),
                        None => &mut entity,
                    };
                }
                for (wear, piece) in pieces {
                    let mut quads = Quads::default();
                    quads.push(&piece.quad, &Transform::IDENTITY);
                    let prop = &list[piece.index];
                    let mesh = meshes.add(quads.into_mesh());
                    // [shadows] A card that turns all the way to the eye
                    // stands free, and so does one that stands on the
                    // ground (a coffin, a bench, a barrel: the ones with a
                    // pool under them): a second card, drawn in no view,
                    // turns to the lamp that holds the shadow cube and
                    // throws the thing's whole outline (`shadows.rs`).
                    let turned = (crate::shadows::enabled()
                        && (piece.stance.swing >= PI || piece.shade.is_some()))
                    .then(|| (Mesh3d(mesh.clone()), crate::shadows::turned_card()));
                    let mut entity = parent.spawn((
                        PropPiece {
                            place: prop.place,
                            name: prop.name,
                        },
                        piece.stance,
                        Sway::default(),
                        Mesh3d(mesh),
                        // Where it stands until it is first turned.
                        piece.stance.pose(piece.stance.home, &Sway::default()),
                    ));
                    // The two cards cross: the one drawn takes no shadow,
                    // or half of it would stand in the other's.
                    if turned.is_some() {
                        entity.insert(bevy::light::NotShadowReceiver);
                    }
                    match (wear, turned) {
                        (Some(Wear::Graded(m)), Some(card)) => {
                            entity.with_child((card, MeshMaterial3d(m.clone())));
                            entity.insert(MeshMaterial3d(m))
                        }
                        (Some(Wear::Plain(m)), Some(card)) => {
                            entity.with_child((card, MeshMaterial3d(m.clone())));
                            entity.insert(MeshMaterial3d(m))
                        }
                        (Some(Wear::Graded(m)), None) => entity.insert(MeshMaterial3d(m)),
                        (Some(Wear::Plain(m)), None) => entity.insert(MeshMaterial3d(m)),
                        (None, _) => &mut entity,
                    };
                    if let Some(shade) = piece.shade {
                        entity.insert(shade);
                    }
                    list[piece.index].entity = Some(entity.id());
                }
                let Some(torch) = &torch else {
                    return;
                };
                for (i, halo) in halos.iter().enumerate() {
                    lighting::spawn_halo(
                        parent,
                        torch,
                        &mut plain,
                        halo.at,
                        halo.radius,
                        halo.color,
                        i as f32 * 1.7,
                        if halo.flickers {
                            lighting::Motion::Flicker
                        } else {
                            lighting::Motion::Steady
                        },
                    );
                }
            });
    });
    placed.0 = list;
    crate::spans::flush_end(&mut commands, "flush:props");
}

/// Turn every card toward the camera, as far as its swing lets it, then
/// sway it as its [`Sway`] says.
fn turn_props(
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    eyes: Option<Res<crate::beyond::Eyes>>,
    mut pieces: Query<(
        &Stance,
        &Sway,
        &mut Transform,
        Option<&bevy::camera::visibility::RenderLayers>,
    )>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    // Each turns to the eye that sees it (the next area's, through the
    // arch, to the eye beyond).
    let main = cam.compute_transform();
    let yaw_of = |layers| {
        let at = eyes.as_ref().and_then(|e| e.of(layers)).unwrap_or(main);
        at.rotation.to_euler(EulerRot::YXZ).0
    };
    for (stance, sway, mut transform, layers) in &mut pieces {
        let pose = stance.pose(yaw_of(layers), sway);
        if *transform != pose {
            *transform = pose;
        }
    }
}

// The order blended things are drawn in: floor decals, then the pools of
// shade, then the mist, then everything else by distance.
const _: () = assert!(
    DECALS_FIRST < SHADOWS_FIRST
        && SHADOWS_FIRST < contact::POOLS_FIRST
        && contact::POOLS_FIRST < mist::MIST_FIRST
);

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::Game;

    /// Every (place, name) in the manifest the sheets are made from.
    fn manifest() -> Vec<(String, String)> {
        let text = include_str!("../../../tools/props.json");
        let field = |entry: &str, key: &str| {
            let at = entry.find(key)? + key.len();
            let rest = &entry[at..];
            Some(rest[..rest.find('"')?].to_owned())
        };
        text.lines()
            .filter(|line| line.trim_start().starts_with("{\"place\": \""))
            .map(|line| {
                (
                    field(line, "\"place\": \"").expect("a place"),
                    field(line, "\"name\": \"").expect("a name"),
                )
            })
            .collect()
    }

    #[test]
    fn every_name_in_the_manifest_resolves_and_the_removed_ones_do_not() {
        let names = manifest();
        assert!(names.len() > 100, "{} props in the manifest", names.len());
        assert_eq!(
            names.len(),
            SHEETS.iter().map(|s| s.props.len()).sum::<usize>(),
            "the sheets hold what the manifest lists"
        );
        for (place, name) in &names {
            assert!(art(place, name).is_some(), "{place}/{name}");
        }
        for (place, name) in [
            ("tombs", "offering_niche"),
            ("tombs", "offering_niche_flower"),
            ("crypt", "skull_niche"),
            ("haunted", "old_stain"),
        ] {
            assert!(art(place, name).is_none(), "{place}/{name} is gone");
        }
        assert!(art("nowhere", "coffin").is_none());
        // The bowl and its flower, cut from the niche it stood in.
        let bowl = art("tombs", "offering_bowl_flower").expect("the bowl");
        assert_eq!((bowl.kind, bowl.size), (Kind::Standing, [0.22, 0.13]));
    }

    #[test]
    fn every_prop_has_eight_clear_pixels_round_it() {
        for sheet in &SHEETS {
            let image = textures::embedded(sheet.png);
            let (w, h) = (image.width(), image.height());
            assert_eq!(UVec2::new(w, h), sheet_size(sheet), "{}", sheet.place);
            assert!(w % 8 == 0 && h % 8 == 0, "{}: {w} x {h}", sheet.place);
            assert!(w <= 512 && h <= 512, "{}: {w} x {h}", sheet.place);
            let data = image.data.as_ref().expect("decoded");
            // Which prop holds each pixel, if any.
            let mut owner = vec![usize::MAX; (w * h) as usize];
            for (i, a) in sheet.props.iter().enumerate() {
                let [x, y, pw, ph] = a.rect;
                assert!(
                    x >= 8 && y >= 8 && x + pw + 8 <= w && y + ph + 8 <= h,
                    "{}/{}: {:?} is too near the edge",
                    sheet.place,
                    a.name,
                    a.rect
                );
                for py in y..y + ph {
                    for px in x..x + pw {
                        owner[(py * w + px) as usize] = i;
                    }
                }
            }
            // Nothing is painted outside the rects...
            for (i, p) in data.chunks_exact(4).enumerate() {
                assert!(
                    owner[i] != usize::MAX || p[3] == 0,
                    "{}: paint outside every prop at {}, {}",
                    sheet.place,
                    i as u32 % w,
                    i as u32 / w
                );
            }
            // ...and no rect comes within eight pixels of another.
            for (i, a) in sheet.props.iter().enumerate() {
                let [x, y, pw, ph] = a.rect;
                for py in y - 8..y + ph + 8 {
                    for px in x - 8..x + pw + 8 {
                        let o = owner[(py * w + px) as usize];
                        assert!(
                            o == usize::MAX || o == i,
                            "{}: {} is within 8 px of {}",
                            sheet.place,
                            sheet.props[o.min(sheet.props.len() - 1)].name,
                            a.name
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_place_on_screen_stays_inside_its_texture_budget() {
        // A sheet with its four levels, its sheet of painted normals (two
        // bytes a texel, three levels: at most 0.31 MB), its glow mask where
        // it has one, and (the dream rooms' only) its silhouettes: at most
        // 1.05 MB, or 1.85 MB where there is a glow mask. (0.8 and 1.6 MB
        // before the props had normals.)
        for sheet in &SHEETS {
            let bytes = |image: &Image| image.data.as_ref().expect("data").len();
            let picture = sheet_image(sheet);
            assert_eq!(
                picture.texture_descriptor.mip_level_count,
                textures::PROP_MIPS
            );
            let glow = sheet_glow(sheet);
            assert_eq!(
                glow.is_some(),
                matches!(sheet.place, "catacombs" | "ember" | "dream"),
                "{}",
                sheet.place
            );
            let normals = sprite_normals::sheet(
                sprite_normals::props(sheet.place).expect("its normals"),
                sprite_normals::PROP_LEVELS,
            );
            assert!(
                bytes(&normals) <= 310_000,
                "{}: {}",
                sheet.place,
                bytes(&normals)
            );
            let mut total = bytes(&picture) + bytes(&normals) + glow.as_ref().map_or(0, bytes);
            if sheet.place == "dream" {
                total += bytes(&silhouette_image(sheet));
            }
            let budget = if glow.is_some() { 1_850_000 } else { 1_050_000 };
            assert!(total <= budget, "{}: {total} bytes", sheet.place);
        }
    }

    #[test]
    fn the_catacombs_glow_in_one_green() {
        // The fungus glows the shrine crystal's green, whatever its paint:
        // every lit texel of the mask has green its strongest channel,
        // and blue no stronger than red.
        let mask = sheet_glow(sheet("catacombs").expect("the sheet")).expect("it glows");
        let lit: Vec<&[u8]> = mask
            .data
            .as_ref()
            .expect("data")
            .chunks_exact(4)
            .filter(|p| p[..3].iter().any(|&c| c > 40))
            .collect();
        assert!(lit.len() > 100, "{} lit texels", lit.len());
        for p in lit {
            assert!(p[1] > p[0] && p[0] >= p[2], "{p:?}");
        }
        // The ember deep's lava keeps its own colour.
        assert!(glow_tint("ember").is_none());
    }

    #[test]
    fn a_glow_mask_holds_only_what_glows() {
        let sheet = sheet("ember").expect("the ember deep's sheet");
        let mask = sheet_glow(sheet).expect("it has lava");
        let (w, data) = (mask.width(), mask.data.as_ref().expect("data"));
        let lit = |a: &PropArt| {
            let [x, y, pw, ph] = a.rect;
            let mut n = 0;
            for py in y..y + ph {
                for px in x..x + pw {
                    let i = ((py * w + px) * 4) as usize;
                    n += usize::from(data[i..i + 3].iter().any(|&c| c > 40));
                }
            }
            n as f32 / (pw * ph) as f32
        };
        // A lava seam's cracks glow, a few parts in a hundred of it; its
        // crust and every prop that does not glow stay black.
        let seam = lit(art("ember", "crust_seam").expect("the seam"));
        assert!((0.02..0.3).contains(&seam), "{seam}");
        for a in sheet.props.iter().filter(|a| !a.glows) {
            assert_eq!(lit(a), 0.0, "{}", a.name);
        }
    }

    #[test]
    fn a_card_never_turns_past_its_swing_and_sways_after_it_turns() {
        let stance = Stance {
            at: Vec3::new(3.0, 0.0, 4.0),
            home: 0.7,
            swing: 0.2,
            turn: 0.0,
            scale: 1.0,
        };
        for i in -72..=72 {
            let cam = i as f32 * (TAU / 72.0);
            let yaw = stance.yaw(cam);
            assert!(wrap(yaw - 0.7).abs() <= 0.2 + 1e-5, "{cam}: {yaw}");
            // Within its swing it faces the view squarely.
            if wrap(cam - 0.7).abs() <= 0.2 {
                assert!(wrap(yaw - cam).abs() < 1e-5, "{cam}: {yaw}");
            }
        }
        // A camera behind it turns it no further than one beside it.
        assert!((stance.yaw(0.7 + 3.0) - 0.9).abs() < 1e-5);
        assert!((stance.yaw(0.7 - 3.0) - 0.5).abs() < 1e-5);
        // A flat does not turn at all; a free card turns all the way.
        let flat = Stance {
            swing: 0.0,
            ..stance
        };
        let free = Stance {
            swing: PI,
            ..stance
        };
        for cam in [-3.0, -1.0, 0.0, 2.0, 3.1] {
            assert_eq!(flat.yaw(cam), 0.7);
            assert!(wrap(free.yaw(cam) - cam).abs() < 1e-5);
        }
        // The sway comes after the yaw: a roll in the card's own plane,
        // about its pivot. Its front still faces where the yaw put it, its
        // pivot is only lifted, and its top has swung to one side.
        let sway = Sway {
            roll: 0.3,
            lift: 0.05,
        };
        let (still, swayed) = (stance.pose(0.8, &Sway::default()), stance.pose(0.8, &sway));
        assert!((still.rotation * Vec3::Z).distance(swayed.rotation * Vec3::Z) < 1e-6);
        assert_eq!(swayed.translation, stance.at + Vec3::Y * 0.05);
        let top = swayed.rotation * Vec3::Y;
        assert!((top.y - 0.3_f32.cos()).abs() < 1e-6, "{top}");
        assert!((top.dot(still.rotation * Vec3::X) + 0.3_f32.sin()).abs() < 1e-6);
    }

    /// A bier much as the crypt sets one out, and one of everything else
    /// the kit can draw: a halo too, which no stage's props ask for
    /// (`props::MAX_HALOS`).
    fn orders() -> Vec<Order> {
        let at = Vec3::new(4.5, 0.0, 2.1);
        let candle = Color::srgb(1.0, 0.72, 0.42);
        vec![
            Order {
                class: Class::Flat,
                ..Order::new("crypt", "coffin", Form::Flat, at)
            },
            Order::new(
                "crypt",
                "plaque_wreath",
                Form::Decal,
                at + Vec3::new(1.0, 0.6, -0.09),
            ),
            Order {
                halo: Some((0.17, candle)),
                ground: true,
                ..Order::new(
                    "crypt",
                    "candles",
                    Form::Card { swing: PI },
                    at + Vec3::X * 0.7,
                )
            },
            Order {
                hang: true,
                class: Class::Frame,
                ..Order::new(
                    "crypt",
                    "chain_shackle",
                    Form::Card { swing: PI },
                    Vec3::new(4.0, 1.0, 3.0),
                )
            },
            Order::new("crypt", "bone_scatter", Form::Decal, at + Vec3::Z),
            Order::new("crypt", "skull_scatter", Form::Decal, at + Vec3::Z * 2.0),
            Order {
                class: Class::Flat,
                ..Order::new("crypt", "grave_slab", Form::Flat, at - Vec3::X)
            },
        ]
    }

    #[test]
    fn fixed_pieces_merge_and_the_rest_stand_alone() {
        let orders = orders();
        let layout = lay_out(&orders);
        assert_eq!(layout.placed.len(), orders.len());
        // The two cards, one of them hanging, are their own entities...
        let alone: Vec<&str> = layout
            .pieces
            .iter()
            .map(|p| layout.placed[p.index].name)
            .collect();
        assert_eq!(alone, ["candles", "chain_shackle"]);
        // ...the candles with a pool of shade, the chain with none.
        assert_eq!(
            layout.pieces[0].shade,
            Some(ContactShadow {
                radius: 0.35 * POOL_REACH,
                strength: POOL_STRENGTH
            })
        );
        assert_eq!(layout.pieces[1].shade, None);
        // The flats in one mesh, the wall decal in another (its class
        // differs), both floor decals in a third: a quad each.
        let quads: Vec<(Paint, usize)> = layout
            .merged
            .iter()
            .map(|(key, q)| (key.paint, q.indices.len() / 6))
            .collect();
        assert_eq!(
            quads,
            [
                (Paint::Cut(Class::Flat), 2),
                (Paint::Cut(Class::Lit), 1),
                (Paint::Soft, 2)
            ]
        );
        assert_eq!(layout.halos.len(), 1);
        // A name on no sheet is left out, and the rest still stand.
        let mut with_a_stranger = orders.clone();
        with_a_stranger.insert(
            1,
            Order::new("crypt", "skull_niche", Form::Decal, Vec3::ZERO),
        );
        assert_eq!(lay_out(&with_a_stranger).placed, layout.placed);
    }

    #[test]
    fn each_form_is_built_where_it_belongs() {
        let orders = orders();
        let layout = lay_out(&orders);
        let mesh = |paint: Paint| {
            &layout
                .merged
                .iter()
                .find(|(key, _)| key.paint == paint)
                .expect("a mesh")
                .1
        };
        // The coffin: 0.6 wide and 0.38 high from the floor at its place,
        // its foot baked dark, its top as painted.
        let flats = mesh(Paint::Cut(Class::Flat));
        let coffin: Vec<Vec3> = flats.positions[..4].iter().map(|&p| p.into()).collect();
        let at = orders[0].at;
        assert_eq!(
            art("crypt", "coffin").expect("the coffin").size,
            [0.6, 0.38]
        );
        assert!(coffin[0].distance(at - Vec3::X * 0.3) < 1e-6);
        assert!(coffin[2].distance(at + Vec3::new(0.3, 0.38, 0.0)) < 1e-6);
        assert_eq!(flats.colors[0][0], FLAT_FOOT_SHADE);
        assert_eq!(flats.colors[2][0], 1.0);
        // Its normals fan out: the left corner's lean left, the right
        // one's right, the top ones' up, and all toward its front.
        let n: Vec<Vec3> = flats.normals[..4].iter().map(|&p| p.into()).collect();
        assert!(n[0].x < -0.5 && n[1].x > 0.5 && n[0].y == 0.0);
        assert!((n[2].y - 0.5).abs() < 1e-6 && (n[3].y - 0.5).abs() < 1e-6);
        assert!(
            n.iter()
                .all(|n| n.z > 0.5 && (n.length() - 1.0).abs() < 1e-5)
        );
        // The plaque: centred on its place, flat on the wall.
        let wall = mesh(Paint::Cut(Class::Lit));
        let middle = wall.positions[..4]
            .iter()
            .map(|&p| Vec3::from(p))
            .sum::<Vec3>()
            / 4.0;
        assert!(middle.distance(orders[1].at) < 1e-6);
        assert!(wall.normals[..4].iter().all(|&n| n == [0.0, 0.0, 1.0]));
        // The bones: on the floor, lifted clear of it, facing up.
        let floor = mesh(Paint::Soft);
        assert!(floor.positions.iter().all(|p| p[1] == FLOOR_LIFT));
        assert!(floor.normals.iter().all(|&n| n == [0.0, 1.0, 0.0]));
        // The chain hangs from its place: its top edge there, the rest
        // below; the candles stand on theirs.
        let chain = &layout.pieces[1];
        assert_eq!(chain.stance.at, orders[3].at);
        assert_eq!(chain.quad.corners[2].y, 0.0);
        assert_eq!(chain.quad.corners[0].y, -0.5);
        let candles = &layout.pieces[0];
        assert_eq!(candles.quad.corners[0].y, 0.0);
        assert_eq!(candles.quad.corners[2].y, 0.34);
        // Mirrored, a prop is drawn right to left.
        let coffin_art = art("crypt", "coffin").expect("the coffin");
        let size = sheet_size(sheet("crypt").expect("the crypt's sheet"));
        let as_painted = quad_of(&orders[0], coffin_art, size);
        let mirrored = quad_of(
            &Order {
                mirror: true,
                ..orders[0].clone()
            },
            coffin_art,
            size,
        );
        assert_eq!(as_painted.uvs[0], mirrored.uvs[1]);
        assert_eq!(as_painted.uvs[3], mirrored.uvs[2]);
        assert!(as_painted.uvs[0][0] < as_painted.uvs[1][0]);
        // Its UVs are its rect on the sheet.
        let [x, y, w, h] = coffin_art.rect.map(|v| v as f32);
        assert_eq!(as_painted.uvs[3], [x / size.x as f32, y / size.y as f32]);
        assert_eq!(
            as_painted.uvs[1],
            [(x + w) / size.x as f32, (y + h) / size.y as f32]
        );
    }

    #[test]
    fn a_seated_piece_keeps_its_walls_shade_and_a_slab_its_strip() {
        let at = Vec3::new(4.5, 0.0, 2.1);
        let seat = [0.5, 0.5, 0.82, 0.82];
        let slab = Order {
            ground: true,
            shade: seat,
            strip: true,
            ..Order::new("crypt", "coffin", Form::Card { swing: 0.2 }, at)
        };
        let card = Order {
            ground: true,
            ..Order::new(
                "crypt",
                "urn_plinth",
                Form::Card { swing: 0.5 },
                at + Vec3::X,
            )
        };
        let flat = Order {
            class: Class::Flat,
            shade: seat,
            ..Order::new("crypt", "grave_slab", Form::Flat, at - Vec3::X)
        };
        // The slab turns, but stands in a strip of its shade as a flat
        // does; a card of its own has only its pool.
        let layout = lay_out(&[slab.clone(), card]);
        assert_eq!(layout.shade.positions.len(), 4);
        assert_eq!(layout.pieces[0].quad.shade, seat);
        assert_eq!(layout.pieces[1].quad.shade, [1.0; 4]);
        assert!(layout.pieces.iter().all(|p| p.shade.is_some()));
        // A flat baked as its wall is is not darkened at its foot again.
        let art = art("crypt", "grave_slab").expect("a slab");
        let size = sheet_size(sheet("crypt").expect("the sheet"));
        assert_eq!(quad_of(&flat, art, size).shade, seat);
        let plain = Order {
            shade: [1.0; 4],
            ..flat
        };
        assert_eq!(
            quad_of(&plain, art, size).shade,
            [FLAT_FOOT_SHADE, FLAT_FOOT_SHADE, 1.0, 1.0]
        );
        assert!(!Order::new("crypt", "coffin", Form::Flat, at).strip);
    }

    #[test]
    fn the_materials_are_what_webgl2_can_draw() {
        let sheet = Handle::<Image>::default();
        let cut = cut_material(sheet.clone(), 0.9);
        assert_eq!(cut.alpha_mode, AlphaMode::Mask(0.5));
        assert!(cut.double_sided && cut.cull_mode.is_none());
        assert_eq!((cut.perceptual_roughness, cut.reflectance), (0.95, 0.1));
        // Only floor decals blend, and they are drawn before the pools of
        // shade and the mist.
        let soft = soft_material(sheet.clone(), 0.9);
        assert_eq!(soft.alpha_mode, AlphaMode::Blend);
        assert_eq!(soft.depth_bias, DECALS_FIRST);
        let dark = silhouette_material(sheet);
        assert!(dark.unlit && !dark.fog_enabled);
        assert_eq!(dark.alpha_mode, AlphaMode::Mask(0.5));
        // What stands lit and modelled round keeps a share of its lit
        // flank's light on its shaded one; what is dark, and what lies on
        // a surface, none.
        let key = |paint: Paint, rounded: bool| PaintKey {
            place: "crypt",
            paint,
            glow: 0,
            rounded,
        };
        for class in [Class::Lit, Class::Hero, Class::Flat] {
            assert_eq!(fill_of(key(Paint::Cut(class), true)), CARD_FILL);
            assert_eq!(fill_of(key(Paint::Cut(class), false)), 0.0);
        }
        for paint in [
            Paint::Cut(Class::Frame),
            Paint::Hung,
            Paint::Soft,
            Paint::Silhouette,
        ] {
            assert_eq!(fill_of(key(paint, true)), 0.0);
        }
        const { assert!(CARD_FILL > 0.0 && CARD_FILL < 1.0) };
        // The thrown shadows blend, after the decals and before the
        // pools of shade.
        let shade = shadow_material(Handle::<Image>::default());
        assert!(shade.unlit && shade.alpha_mode == AlphaMode::Blend);
        assert!(DECALS_FIRST < shade.depth_bias && shade.depth_bias < contact::POOLS_FIRST);
    }

    /// The first floor of a stage of `theme`.
    fn stage_floor(theme: Theme) -> Floor {
        let mut floor = Game::new(5).floor;
        floor.place = Place::Dungeon;
        floor.stage = Some(zrpg_core::Stage {
            theme,
            number: 1,
            first_floor: true,
        });
        floor
    }

    #[test]
    fn class_gains_never_lift_a_piece() {
        // On every stage a lit piece is as bright as the walls it stands
        // by, an arrangement's chief piece and a flat too, and floor art
        // as its ground: no class lifts a piece above its host. The dark
        // classes only darken. Every piece keeps the walls' share of its
        // painted colour.
        for theme in Theme::ALL {
            let g = gains(&stage_floor(theme));
            let wall = level::wall_gain(theme);
            assert_eq!((g.lit, g.hero, g.flat), (wall, wall, wall), "{theme:?}");
            assert_eq!(g.soft, level::ground_gain(theme), "{theme:?}");
            assert_eq!(g.frame, wall * FRAME_GAIN);
            assert_eq!(g.hung, wall * HUNG_GAIN);
            assert!(g.frame < g.hung && g.hung < g.lit, "{theme:?}");
            assert_eq!(g.saturation, level::wall_saturation(theme), "{theme:?}");
        }
        // The tombs' and the catacombs' walls keep less than all of their
        // paint, and so do their props.
        assert!(gains(&stage_floor(Theme::Tombs)).saturation < 1.0);
        assert!(gains(&stage_floor(Theme::Catacombs)).saturation < 1.0);
        // Off the stages, the paint as it is.
        let ruins = gains(&zrpg_core::ruins::floor());
        assert_eq!(
            (ruins.lit, ruins.hero, ruins.soft, ruins.saturation),
            (1.0, 1.0, 1.0, 1.0)
        );
    }

    /// The linear luminance of the opaque texels of `image`'s first level
    /// within `rect` (the whole picture if `None`).
    fn lights(image: &Image, rect: Option<[u32; 4]>) -> Vec<f32> {
        let width = image.width();
        let [x, y, w, h] = rect.unwrap_or([0, 0, width, image.height()]);
        let data = image.data.as_ref().expect("data");
        (y..y + h)
            .flat_map(|py| (x..x + w).map(move |px| ((py * width + px) * 4) as usize))
            .filter(|&i| data[i + 3] >= 128)
            .map(|i| {
                Color::srgb_u8(data[i], data[i + 1], data[i + 2])
                    .to_linear()
                    .luminance()
            })
            .collect()
    }

    #[test]
    fn a_cobweb_is_dust_a_little_paler_than_its_stone() {
        // The stages that hang cobwebs, and their sheets.
        for (place, theme) in [("crypt", Theme::Crypt), ("haunted", Theme::Haunted)] {
            let sheet = sheet(place).expect("the sheet");
            let web = art(place, "cobweb").expect("a cobweb");
            let painted = lights(&textures::embedded(sheet.png), Some(web.rect));
            let loaded = sheet_image(sheet);
            assert_eq!(
                lights(&loaded, Some(web.rect)).len(),
                painted.len(),
                "{place}: its outline is kept"
            );
            // Each texel's light, with the shade of the corner it hangs in
            // taken out again (it darkens toward the art's left edge), and
            // that shade.
            let [x, y, w, h] = web.rect;
            let data = loaded.data.as_ref().expect("data");
            let texels: Vec<(f32, f32)> = (y..y + h)
                .flat_map(|py| (x..x + w).map(move |px| (px, py)))
                .filter_map(|(px, py)| {
                    let i = ((py * loaded.width() + px) * 4) as usize;
                    let light = Color::srgb_u8(data[i], data[i + 1], data[i + 2])
                        .to_linear()
                        .luminance();
                    let corner =
                        depth::corner_shade(((px - x) as f32 + 0.5) * web.size[0] / w as f32);
                    (data[i + 3] >= 128).then_some((light / corner, corner))
                })
                .collect();
            let dust: Vec<f32> = texels.iter().map(|t| t.0).collect();
            let most = dust.iter().copied().fold(0.0, f32::max);
            let least = dust.iter().copied().fold(f32::MAX, f32::min);
            // It is drawn at its walls' gain, so against their paint: its
            // threads WEB_LIFT of the stone's mean, paler than it, as dust
            // catching the light, and well inside the pale rule; its
            // darkest WEB_FLOOR of its threads (to the nearest eight bits).
            assert_eq!(gains(&stage_floor(theme)).lit, level::wall_gain(theme));
            let stone = lights(&textures::embedded(KITS[theme as usize].textures[0]), None);
            let stone = stone.iter().sum::<f32>() / stone.len() as f32;
            assert_eq!(stage_of(place), Some(theme));
            assert!((stone_light(place).expect("a stage") - stone).abs() < 1e-5);
            let near = |a: f32, b: f32| (a / b - 1.0).abs() < 0.04;
            assert!(near(most, WEB_LIFT * stone), "{place}: {most} on {stone}");
            assert!(near(least, WEB_FLOOR * most), "{place}: {least}");
            assert!(
                most > stone && most <= PALE_MOST * stone,
                "{place}: threads {most} on stone {stone}"
            );
            // Right in the corner it is about half as light, and a hand's
            // width out of it as light as the open wall.
            let shades: Vec<f32> = texels.iter().map(|t| t.1).collect();
            let darkest = shades.iter().copied().fold(f32::MAX, f32::min);
            assert!((0.5..0.56).contains(&darkest), "{place}: {darkest}");
            assert!(shades.contains(&1.0), "{place}");
            // Its body is about the stone's own value: never a stain.
            let middle = {
                let mut d = dust.clone();
                d.sort_by(f32::total_cmp);
                d[d.len() / 2]
            };
            assert!(
                middle >= 0.8 * stone && middle <= stone * 1.1,
                "{place}: {middle} on {stone}"
            );
        }
        // Nothing else is repainted, but on a sheet painted into its stone
        // (`every_piece_of_the_crypt_is_painted_into_its_stone`) and the
        // pieces painted into theirs one by one
        // (`the_named_pieces_are_painted_into_their_hosts`).
        let one_by_one = |place: &str, name: &str| {
            INTO_STONE_PIECES
                .iter()
                .any(|&(p, n, _, _)| p == place && n == name)
                || INTO_ITSELF.contains(&(place, name))
        };
        for sheet in SHEETS.iter().filter(|s| !INTO_STONE.contains(&s.place)) {
            let (painted, loaded) = (textures::embedded(sheet.png), sheet_image(sheet));
            for art in sheet
                .props
                .iter()
                .filter(|a| !DUST.contains(&a.name) && !one_by_one(sheet.place, a.name))
            {
                assert_eq!(
                    lights(&painted, Some(art.rect)),
                    lights(&loaded, Some(art.rect)),
                    "{}/{}",
                    sheet.place,
                    art.name
                );
            }
        }
    }

    #[test]
    fn every_piece_of_the_crypt_is_painted_into_its_stone() {
        assert_eq!(INTO_STONE, ["crypt"]);
        // The pale list names pieces that are on the stages' sheets.
        for name in PALE {
            assert!(
                SHEETS
                    .iter()
                    .filter(|s| stage_of(s.place).is_some())
                    .any(|s| s.props.iter().any(|a| a.name == *name)),
                "{name} is on no stage's sheet"
            );
        }
        let place = "crypt";
        let theme = Theme::Crypt;
        let sheet = sheet(place).expect("the sheet");
        let (before, after) = (textures::embedded(sheet.png), painted(sheet));
        let rgb = |v: Vec3| LinearRgba::rgb(v.x, v.y, v.z);
        // Each piece's mean colour (linear) and how many texels it has.
        let mean = |image: &Image, rect: [u32; 4]| {
            let [x, y, w, h] = rect;
            let data = image.data.as_ref().expect("data");
            let texels: Vec<Vec3> = (y..y + h)
                .flat_map(|py| (x..x + w).map(move |px| ((py * image.width() + px) * 4) as usize))
                .filter(|&i| data[i + 3] >= 128)
                .map(|i| {
                    let c = Color::srgb_u8(data[i], data[i + 1], data[i + 2]).to_linear();
                    Vec3::new(c.red, c.green, c.blue)
                })
                .collect();
            (
                texels.iter().sum::<Vec3>() / texels.len() as f32,
                texels.len(),
            )
        };
        // Under the stage's torch, the hue (Oklab, degrees) and chroma of a
        // paint.
        let torch = Look::stage(theme).torch.to_linear();
        let lit = |v: Vec3| {
            let c = Oklaba::from(rgb(v * Vec3::new(torch.red, torch.green, torch.blue)));
            (c.b.atan2(c.a).to_degrees(), c.a.hypot(c.b))
        };
        let mut darkened = 0;
        for art in sheet.props.iter().filter(|a| !DUST.contains(&a.name)) {
            let name = format!("{place}/{}", art.name);
            let floor = art.kind == Kind::Floor;
            let stone = stone_paint(place, floor).expect("a stage");
            let (was, n) = mean(&before, art.rect);
            let (now, m) = mean(&after, art.rect);
            assert_eq!(n, m, "{name}: its outline is kept");
            // No brighter than its rule against the stone it rests on, and
            // no darker than STONE_LEAST of it (the pieces between keep
            // their value), drawn at that stone's gain.
            let most = if PALE.contains(&art.name) {
                PALE_MOST
            } else {
                PROP_MOST
            };
            let ratio = rgb(now).luminance() / rgb(stone).luminance();
            assert!(ratio <= most + 0.02, "{name}: {ratio} its stone's light");
            assert!(
                ratio >= STONE_LEAST - 0.02,
                "{name}: {ratio} its stone's light"
            );
            let held = (rgb(was).luminance() / rgb(stone).luminance()).clamp(STONE_LEAST, most);
            assert!(
                (ratio / held - 1.0).abs() < 0.04,
                "{name}: {ratio} for {held}"
            );
            darkened += usize::from(rgb(now).luminance() < rgb(was).luminance() * 0.95);
            // In its stone's hue under the stage's torch.
            let ((hue, chroma), (stone_hue, stone_chroma)) = (lit(now), lit(stone));
            let gap = (hue - stone_hue + 540.0).rem_euclid(360.0) - 180.0;
            assert!(gap.abs() <= 15.0, "{name}: {hue} on {stone_hue}");
            assert!(
                chroma <= stone_chroma * 1.6,
                "{name}: {chroma} on {stone_chroma}"
            );
        }
        // The wax, the plaque and the slab stood above their stone.
        assert!(darkened >= 3, "{darkened} darkened");
        // The urn stood at half its stone's light, a near-black upright.
        let urn = sheet
            .props
            .iter()
            .find(|a| a.name == "urn_plinth")
            .expect("the urn");
        let (was, _) = mean(&before, urn.rect);
        let (now, _) = mean(&after, urn.rect);
        let stone = rgb(stone_paint(place, false).expect("a stage")).luminance();
        assert!(rgb(was).luminance() < 0.6 * stone && rgb(now).luminance() >= 0.83 * stone);
        // Floor art takes its ground's stone, the rest its wall's.
        assert_ne!(stone_paint(place, true), stone_paint(place, false));
        assert_eq!(stone_paint("ruins", false), None);
    }

    #[test]
    fn the_named_pieces_are_painted_into_their_hosts() {
        let rgb = |v: Vec3| LinearRgba::rgb(v.x, v.y, v.z);
        let hue_chroma = |v: Vec3| {
            let c = Oklaba::from(rgb(v));
            (c.b.atan2(c.a), c.a.hypot(c.b))
        };
        // Each named piece is on its sheet, at most its bound of its
        // walls' light (the keep's crates well under it: they stand only
        // in their lantern's light), and in its stone's hue (the keep's
        // crates in its oak's), leaning at most OWN_LEAN toward its own.
        for &(place, name, most, hue) in INTO_STONE_PIECES {
            let sheet = sheet(place).expect("the sheet");
            let art = sheet
                .props
                .iter()
                .find(|a| a.name == name)
                .expect("on its sheet");
            let after = painted(sheet);
            let stone = piece_stone(place, hue).expect("a stage");
            let walls = stone_paint(place, false).expect("a stage");
            assert!((rgb(stone).luminance() / rgb(walls).luminance() - 1.0).abs() < 1e-3);
            let was = paint_mean(&textures::embedded(sheet.png), art.rect).expect("paint");
            let now = paint_mean(&after, art.rect).expect("paint");
            let ratio = rgb(now).luminance() / rgb(stone).luminance();
            assert!(ratio <= most + 0.02, "{place}/{name}: {ratio}");
            assert!(
                rgb(now).luminance() < rgb(was).luminance() * 0.9,
                "{place}/{name}: it stood above its bound"
            );
            let ((hue, _), (stone_hue, _)) = (hue_chroma(now), hue_chroma(stone));
            let gap = wrap(hue - stone_hue).abs();
            assert!(
                gap <= OWN_LEAN + 0.05,
                "{place}/{name}: {gap} off its stone"
            );
        }
        assert!(
            INTO_STONE_PIECES
                .iter()
                .any(|&(p, n, most, hue)| (p, n) == ("keep", "crates") && most <= 0.25 && hue == 2)
        );
        // A piece painted into its own colour keeps its value and its mean
        // hue, and loses its accent: no texel of it keeps more than its
        // mean's chroma for its light and a share of its own departure (the
        // keep's loaf was a hot orange on a brown barrel).
        for &(place, name) in INTO_ITSELF {
            let sheet = sheet(place).expect("the sheet");
            let art = sheet
                .props
                .iter()
                .find(|a| a.name == name)
                .expect("on its sheet");
            let (before, after) = (textures::embedded(sheet.png), painted(sheet));
            let was = paint_mean(&before, art.rect).expect("paint");
            let now = paint_mean(&after, art.rect).expect("paint");
            let light = rgb(now).luminance() / rgb(was).luminance();
            assert!((light - 1.0).abs() < 0.05, "{place}/{name}: {light}");
            let chroma_of = |image: &Image| {
                let [x, y, w, h] = art.rect;
                let data = image.data.as_ref().expect("data");
                let mut c: Vec<f32> = (y..y + h)
                    .flat_map(|py| {
                        (x..x + w).map(move |px| ((py * image.width() + px) * 4) as usize)
                    })
                    .filter(|&i| data[i + 3] >= 128)
                    .map(|i| {
                        let c = Oklaba::from(Color::srgb_u8(data[i], data[i + 1], data[i + 2]));
                        c.a.hypot(c.b)
                    })
                    .collect();
                c.sort_by(f32::total_cmp);
                c[c.len() * 98 / 100]
            };
            let (hot, tame) = (chroma_of(&before), chroma_of(&after));
            assert!(tame < hot * 0.75, "{place}/{name}: {hot} -> {tame}");
        }
    }

    #[test]
    fn only_the_catacombs_fungus_melts_into_the_haze() {
        // Glowing paint drains with distance in the catacombs (their pale
        // haze swallows a far fungus); the ember deep's lava resists it,
        // as the stone's bright pixels do.
        assert!(glow_drains("catacombs"));
        for place in ["ember", "dream", "crypt", "keep"] {
            assert!(!glow_drains(place), "{place}");
        }
    }

    #[test]
    fn with_real_shadows_a_thrown_shadow_has_its_casters_shape() {
        if !crate::shadows::enabled() {
            return;
        }
        let coffin = art("crypt", "coffin").expect("the coffin");
        let at = Vec3::new(4.5, 0.0, 2.5);
        let light = Vec3::new(4.5, 0.6, 1.5);
        let order = Order {
            shadow_from: Some(light),
            ..Order::new("crypt", "coffin", Form::Card { swing: 0.2 }, at)
        };
        let shadow = thrown(&order, coffin).expect("a shadow");
        let layout = lay_out(&[order, Order::new("crypt", "grave_slab", Form::Flat, at)]);
        // One quad on the crypt's sheet: the coffin's own picture, its
        // foot at the coffin's and its top at the shadow's tip, as wide
        // as the coffin stands, just over the soft fall.
        assert_eq!(layout.shapes.len(), 1);
        let (place, quads) = &layout.shapes[0];
        assert_eq!(*place, "crypt");
        assert_eq!(quads.indices.len(), 6);
        assert!(quads.positions.iter().all(|p| p[1] == SHAPE_LIFT));
        const { assert!(SHAPE_LIFT > SHADOW_LIFT) };
        assert_eq!(quads.uvs, layout.pieces[0].quad.uvs.to_vec());
        let corner = |i: usize| Vec3::from(quads.positions[i]);
        let mid = |a: usize, b: usize| ((corner(a) + corner(b)) * 0.5).xz();
        assert!((mid(0, 1) - shadow.foot).length() < 1e-5);
        assert!((mid(2, 3) - shadow.tip).length() < 1e-5);
        assert!((corner(0).distance(corner(1)) - coffin.size[0]).abs() < 1e-5);
        // One tone of black, cut by the picture, drawn after the fall and
        // before the pools of shade.
        let material = shape_material(Handle::<Image>::default());
        assert!(material.unlit && material.alpha_mode == AlphaMode::Blend);
        assert!(!material.fog_enabled);
        assert_eq!(material.base_color, Color::srgba(0.0, 0.0, 0.0, SHAPE_DARK));
        assert!(SHADOWS_FIRST < material.depth_bias && material.depth_bias < contact::POOLS_FIRST);
    }

    #[test]
    fn what_stands_throws_one_shadow_away_from_its_light() {
        let coffin = art("crypt", "coffin").expect("the coffin");
        let at = Vec3::new(4.5, 0.0, 2.5);
        let light = Vec3::new(4.5, 0.6, 1.5);
        let order = Order {
            shadow_from: Some(light),
            ..Order::new("crypt", "coffin", Form::Card { swing: 0.2 }, at)
        };
        // Away from the light, as long as it is tall times how far the
        // light is over how high.
        let shadow = thrown(&order, coffin).expect("a shadow");
        assert_eq!(shadow.foot, Vec2::new(4.5, 2.5));
        let length = shadow.tip.distance(shadow.foot);
        assert!((shadow.tip.x - 4.5).abs() < 1e-5 && shadow.tip.y > 2.5);
        assert!((length - (0.52_f32 * 1.0 / 0.6).min(SHADOW_MOST)).abs() < 1e-5);
        // Never longer than the most, nor than the open floor it was
        // given; too short a one is not drawn.
        let low = Order {
            shadow_from: Some(light.with_y(0.05)),
            ..order.clone()
        };
        let long = thrown(&low, coffin).expect("a shadow");
        assert!((long.tip.distance(long.foot) - SHADOW_MOST).abs() < 1e-5);
        let short = Order {
            shadow_most: 0.3,
            ..order.clone()
        };
        let cut = thrown(&short, coffin).expect("a shadow");
        assert!((cut.tip.distance(cut.foot) - 0.3).abs() < 1e-5);
        let none = Order {
            shadow_most: 0.02,
            ..order.clone()
        };
        assert_eq!(thrown(&none, coffin), None);
        // Nothing that hangs, lies or has no light of its own throws one.
        let chain = art("crypt", "chain_shackle").expect("the chain");
        let hung = Order {
            hang: true,
            shadow_from: Some(light),
            ..Order::new("crypt", "chain_shackle", Form::Card { swing: PI }, at)
        };
        assert_eq!(thrown(&hung, chain), None);
        assert_eq!(
            thrown(&Order::new("crypt", "coffin", Form::Flat, at), coffin),
            None
        );
        // In the layout: one quad for the shadow, one for the strip of
        // shade along a fixed flat's foot.
        let layout = lay_out(&[order, Order::new("crypt", "grave_slab", Form::Flat, at)]);
        assert_eq!(layout.shade.indices.len(), 12);
        assert!(
            layout
                .shade
                .positions
                .iter()
                .all(|p| (p[1] - SHADOW_LIFT).abs() < 1e-6)
        );
        // The picture is darkest at the foot and fades to the tip and
        // the sides.
        assert_eq!(shadow_shade(0.0, 0.0), 1.0);
        assert!(shadow_shade(0.0, 0.95) < 0.1 && shadow_shade(0.9, 0.0) < 0.3);
        let image = shadow_image();
        assert_eq!((image.width(), image.height()), SHADOW_PX);
    }

    #[test]
    fn orders_in_placed_out() {
        let mut app = App::new();
        app.insert_resource(Run(Game::new(5)))
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<GradedMaterial>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Orders>()
            .init_resource::<Placed>()
            .init_resource::<PropPictures>()
            .add_systems(Update, (furnish, turn_props).chain());
        crate::view::spawn_test_camera(app.world_mut());
        // Nothing is built before there is a level.
        app.world_mut().resource_mut::<Orders>().0 = orders();
        app.update();
        assert!(app.world().resource::<Placed>().0.is_empty());
        let root = app
            .world_mut()
            .spawn((
                LevelRoot::default(),
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        app.update();
        let asked = orders();
        let placed = app.world().resource::<Placed>().0.clone();
        assert_eq!(placed.len(), asked.len());
        for (order, prop) in asked.iter().zip(&placed) {
            assert_eq!(
                (order.place, order.name, order.at, order.form),
                (prop.place, prop.name, prop.at, prop.form)
            );
        }
        // The cards have entities, each with its piece; the rest none.
        let pieces: Vec<(Entity, PropPiece)> = app
            .world_mut()
            .query::<(Entity, &PropPiece)>()
            .iter(app.world())
            .map(|(e, p)| (e, *p))
            .collect();
        assert_eq!(pieces.len(), 2);
        for prop in &placed {
            let own = matches!(prop.form, Form::Card { .. });
            assert_eq!(prop.entity.is_some(), own, "{}", prop.name);
            if let Some(entity) = prop.entity {
                assert!(
                    pieces
                        .iter()
                        .any(|&(e, p)| e == entity && p.name == prop.name)
                );
            }
        }
        // Everything hangs under the level, in one piece of furniture.
        let furniture: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Furniture>>()
            .iter(app.world())
            .collect();
        assert_eq!(furniture.len(), 1);
        assert_eq!(
            app.world().get::<ChildOf>(furniture[0]).map(|c| c.parent()),
            Some(root)
        );
        // The strips of shade along the two flats' feet, 3 merged meshes
        // and 2 pieces (none of these throws a shadow of its own shape).
        let children = app.world().get::<Children>(furniture[0]).expect("children");
        assert_eq!(children.len(), 6);
        // One sheet, its sheet of painted normals (while the relief is on,
        // `sprite_normals`) and the shade's picture; three graded materials
        // (flat, lit, soft), the lit one modelled round for the candles (a
        // card keeps its lit flank's fill, the plaque on its wall does
        // not), and the dark one for the chain.
        let pictures = if sprite_normals::on() { 3 } else { 2 };
        assert_eq!(app.world().resource::<Assets<Image>>().len(), pictures);
        assert_eq!(app.world().resource::<Assets<GradedMaterial>>().len(), 5);
        // New orders replace the old furniture; none clear it.
        app.world_mut().resource_mut::<Orders>().0.truncate(3);
        app.update();
        assert_eq!(app.world().resource::<Placed>().0.len(), 3);
        let count = app
            .world_mut()
            .query_filtered::<Entity, With<Furniture>>()
            .iter(app.world())
            .count();
        assert_eq!(count, 1);
        app.world_mut().resource_mut::<Orders>().0.clear();
        app.update();
        assert!(app.world().resource::<Placed>().0.is_empty());
        let count = app
            .world_mut()
            .query_filtered::<Entity, With<PropPiece>>()
            .iter(app.world())
            .count();
        assert_eq!(count, 0);
    }

    /// Every place's prop pictures (its sheet as drawn, its glow and its
    /// silhouettes), to the bit as they were made before any of it was
    /// made a step at a time.
    #[test]
    fn prop_pictures_are_made_to_the_bit_as_they_always_were() {
        let digest = |image: &Image| {
            let paint = image
                .data
                .iter()
                .flatten()
                .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3)
                });
            (
                image.size(),
                image.texture_descriptor.mip_level_count,
                paint,
            )
        };
        let got: Vec<_> = SHEETS
            .iter()
            .map(|sheet| {
                (
                    sheet.place,
                    digest(&sheet_image(sheet)),
                    sheet_glow(sheet).map(|g| digest(&g)),
                    digest(&silhouette_image(sheet)),
                )
            })
            .collect();
        eprintln!("{got:x?}");
        assert_eq!(got, PINNED_PICTURES);
    }

    #[allow(clippy::type_complexity)]
    const PINNED_PICTURES: [(
        &str,
        (UVec2, u32, u64),
        Option<(UVec2, u32, u64)>,
        (UVec2, u32, u64),
    ); 9] = [
        (
            "tombs",
            (UVec2::new(240, 280), 4, 0xf0d9afbf50ce678d),
            None,
            (UVec2::new(240, 280), 4, 0x72eec844d6b657a),
        ),
        (
            "crypt",
            (UVec2::new(232, 312), 4, 0xa714ec94a44fde7a),
            None,
            (UVec2::new(232, 312), 4, 0xfe50d9a5b7025a62),
        ),
        (
            "catacombs",
            (UVec2::new(304, 368), 4, 0x1b5678d7c69be105),
            Some((UVec2::new(304, 368), 4, 0x42eb5a7fd8b48de3)),
            (UVec2::new(304, 368), 4, 0xb25afcbf5a3ad708),
        ),
        (
            "haunted",
            (UVec2::new(312, 320), 4, 0x376bbe512aff2b09),
            None,
            (UVec2::new(312, 320), 4, 0x553d246301aba203),
        ),
        (
            "keep",
            (UVec2::new(320, 368), 4, 0xe8b282c2ffdf806c),
            None,
            (UVec2::new(320, 368), 4, 0xa2b48dd5d718c3bd),
        ),
        (
            "ember",
            (UVec2::new(296, 360), 4, 0xc1e053be1e955f07),
            Some((UVec2::new(296, 360), 4, 0x7d7d0313bfb0cae7)),
            (UVec2::new(296, 360), 4, 0xd98a992b4420b6be),
        ),
        (
            "ruins",
            (UVec2::new(320, 296), 4, 0x6e404e86c69a445f),
            None,
            (UVec2::new(320, 296), 4, 0x9c3c8a3cee6af1eb),
        ),
        (
            "dream",
            (UVec2::new(312, 288), 4, 0x97ec1bc7030539f),
            Some((UVec2::new(312, 288), 4, 0x571a35ac5420c8c1)),
            (UVec2::new(312, 288), 4, 0xaaa8384100198367),
        ),
        (
            "critters",
            (UVec2::new(96, 96), 4, 0x476d17f4d6d7d8a6),
            None,
            (UVec2::new(96, 96), 4, 0xaae5370d02391094),
        ),
    ];
}
