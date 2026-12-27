//! Turns a `zrpg_core::Map` into geometry: one mesh per material, so a whole
//! floor costs about a dozen draw calls. The ruins (see `ruins.rs`) are
//! built from their asset kit instead; only their way on comes from here.
//!
//! Every area ends in an arch, and you arrive through another, sealed
//! behind you: both are cut from their walls and built from them
//! (`ways.rs`), the way on with its passage and the glimpse of where it
//! leads (`glimpse.rs`).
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
//! that stage's own [`Look`]. The kits are colour art; each of their stone
//! surfaces also wears the height cut from its own painting
//! (`stage_normals.rs`, `tools/make_stage_normals.py`) where the engine
//! looks for a normal map, so a flame rakes along its joints: the world's
//! shader reads it as a height (`ZRPG_NORMALS=0` leaves it off,
//! [`relief_shown`]). They have no roughness or occlusion maps; the classic
//! set (the original dungeon) has all three, its normals real ones. The
//! meshes carry tangents so the maps line up. Every surface is lit (see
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
use zrpg_core::{Facing, Floor, Game, GridPos, Map, Place, Theme, Tile};

use crate::Run;
use crate::arch;
use crate::atmosphere::{GradedMaterial, Look};
use crate::beyond::Door;
use crate::depth::{self, Bays, PanelForm, Shade, Surface, Way};
use crate::dreamscape::{self, DreamAssets};
use crate::glimpse;
use crate::lighting::{self, TorchAssets};
use crate::prop_view::Orders;
use crate::props::{self, Taken};
use crate::rig::{self, Fixture, Kind, Mount, at};
use crate::ruins::{self, RuinsAssets};
use crate::stage_kits::{self, KITS, StageKit};
use crate::stage_normals::{self, NORMALS};
use crate::steps::{self, Steps};
use crate::textures::{self, Maps, env};
use crate::ways;

pub const WALL_HEIGHT: f32 = 1.0;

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
    /// What of its panel picture a panel set into the floor shows: all of
    /// it, `INSET` wide; or, where the picture is a cell of wall with a slab
    /// set into it (the crypt's: `LEDGER`), the slab alone, joints and all
    /// (first and last column and row, in texels), as large as in the wall.
    inset_part: Option<[u32; 4]>,
    /// Carved panels only on a whole stretch of wall (both trim ends flush),
    /// never where a torch might hang, and without vines over them.
    panels_mid_wall: bool,
    /// Windows are lancets of leaded glass (the haunted halls'), drawn by
    /// their own picture, not a plain slit crossed by mullions.
    lancets: bool,
    /// What lies in the floor is a rug (the haunted halls' damask), laid a
    /// little askew, not a panel set square into the floor.
    rugs: bool,
    /// The wall that ends a straight view of at least this many cells
    /// takes the stage's panel (`END_VIEW_PANEL` of them), where no torch
    /// might hang, so a long view ends on it (the Ember deep's lava welling
    /// through its rock: a lit thing to walk toward); 0: none do.
    panels_end_views: i32,
}

/// The Ember deep's lit ends: a wall that ends a straight view this long.
const LIT_END_VIEW: i32 = 4;

/// The share of the walls ending a long view (`Dressing::panels_end_views`)
/// that take a panel: down a passage, and across a room (fewer: one room's
/// walls are seen together, and the same panel twice reads as stamped).
const END_VIEW_PANEL: f32 = 0.75;
const ROOM_VIEW_PANEL: f32 = 0.4;

/// The crypt's grave slab: where its panel picture (`detail.png`, a cell of
/// the wall with a ledger stone set into its middle three courses, drawn by
/// tools/make_crypt_stage.py, whose `LEDGER` this is) has the slab, joints
/// and all, in texels from its upper left: first and last column and row.
/// Set into the floor, a slab is just this.
const LEDGER: [u32; 4] = [31, 25, 96, 101];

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
        inset_part: None,
        panels_mid_wall: false,
        lancets: false,
        rugs: false,
        panels_end_views: 0,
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
            inset_part: None,
            panels_mid_wall: true,
            lancets: false,
            rugs: false,
            panels_end_views: 0,
        };
        match theme {
            // Burial vaults of dressed limestone: a ledger stone set into a
            // wall here and there, and into the floor; nothing grows down
            // here (ivy by candlelight was a yellow-green streak on the
            // pale stone, a stain, not life).
            Theme::Crypt => Dressing {
                inset_part: Some(LEDGER),
                ..kit(0.1, 0.0, 0.12, 0.0, 0.0, 0.1)
            },
            // Tunnels of dull rock, panels carved in it on the walls but
            // none in the floors (pale under a lantern, one read as a
            // wooden hatch). Nothing grows: the glowing fungus is the one
            // green. No rib bone on the walls: its long grain read as
            // timber, a wall of it as a lining of boards, however pale.
            Theme::Catacombs => kit(0.15, 0.0, 0.0, 0.0, 0.0, 0.1),
            // Sealed royal tombs: a carved panel set into the coursed
            // sandstone here and there; no faces of another stone (a wall
            // is one coursing, end to end), and nothing set into the
            // terracotta floor (a slab of the walls' sandstone there was
            // a patch of another colour on it).
            Theme::Tombs => kit(0.2, 0.0, 0.0, 0.03, 0.02, 0.16),
            // Hot, cracked depths: bare, many fires, lava welling up
            // through the joints of a wall here and there (laid flush, its
            // drums running on into the walls beside it), and most of the
            // walls that end a long view: a passage ends on the rock lit
            // from within. No faces of its members' basalt (a wall is its
            // columns, end to end).
            Theme::EmberDeep => Dressing {
                panels_end_views: LIT_END_VIEW,
                ..kit(0.18, 0.0, 0.0, 0.0, 0.0, 0.18)
            },
            // Cold gothic halls, swept and still: crimson damask hung on
            // the walls and laid as rugs, a blind arcade here and there,
            // lancet windows, and nothing green (red cloth is the one
            // colour). Nearly half their plain walls are the second wall
            // (in the mossy wall's slot, `HAUNTED_WALL2`): the same
            // courses with other stones, so a hall does not repeat cell
            // after cell.
            Theme::Haunted => Dressing {
                lancets: true,
                rugs: true,
                mossy_wall: HAUNTED_SECOND_WALL,
                ..kit(0.3, 0.12, 0.3, 0.0, 0.0, 0.06)
            },
            // A buried fortress: iron-banded oak, torches on the walls.
            Theme::FallenKeep => kit(0.2, 0.15, 0.15, 0.1, 0.04, 0.15),
        }
    }
}

/// The stages whose vines and fern are painted into the stone they grow
/// from ([`foliage_image`]): the fallen keep's. Its bracken and ivy were a
/// leaf green, the one colour of another family in a place of oak, slate
/// and iron under amber light.
const FOLIAGE_INTO_HOST: &[Theme] = &[Theme::FallenKeep];

/// Vines or fern (`png`) as `theme` draws them: as painted, but where the
/// stage paints them into their host ([`FOLIAGE_INTO_HOST`]) dried into
/// the stone they grow from (`host`: the wall for vines, the ground for the
/// fern, at its gain): [`dried_into`].
fn foliage_image(theme: Theme, png: &[u8], host: Role) -> Image {
    let mut image = textures::embedded(png);
    if FOLIAGE_INTO_HOST.contains(&theme) {
        let (kit, style) = (&KITS[theme as usize], &STYLES[theme as usize]);
        let colors = textures::opaque_colors(kit.textures[host as usize]);
        let gain = if host == Role::Wall {
            style.gain.wall
        } else {
            style.gain.ground
        };
        let stone = colors.iter().sum::<Vec3>() / colors.len().max(1) as f32 * gain;
        dried_into(&mut image, stone);
    }
    textures::cutout_image_of(image)
}

/// Foliage dried into its stone ([`dried_into`]) is, on the whole, between
/// this share of its stone's light and its stone's light: the keep's
/// bracken painted only no lighter than its ground (none darker) stood a
/// near-black silhouette before its torch-lit wall, a hole, and its ivy all
/// but vanished; as the crypt's pieces are held up to their stone
/// (`prop_view::STONE_LEAST`), it takes the torch's light as the stone
/// round it does.
pub(crate) const FOLIAGE_LEAST: f32 = crate::prop_view::STONE_LEAST;
/// Of its texels' departures from its mean lightness it keeps this share
/// (its fronds and leaves still read, softly)...
pub(crate) const FOLIAGE_SPREAD: f32 = 0.85;
/// ...and none is darker than this share of its stone's lightness: its
/// darkest fronds were a green near black, which went black once grey.
pub(crate) const FOLIAGE_FLOOR: f32 = 0.55;
/// It keeps this share of its texels' own chroma, turned to a dry
/// olive-brown ([`DRY_HUE`]) over its stone's own colour: not the hot leaf
/// green of before, and not the dead grey of a piece with no colour left.
pub(crate) const DRY_CHROMA: f32 = 0.45;
/// The OKLab hue (radians) of dried bracken and dusty ivy: an olive-brown.
pub(crate) const DRY_HUE: f32 = 80.0 * std::f32::consts::PI / 180.0;

/// Paint foliage (`image`) dry into its stone (`stone`, linear, at its
/// gain): as a whole brought between [`FOLIAGE_LEAST`] and once its
/// stone's light (its lightness scaled, as `prop_view::into_stone` does),
/// its texels' spread about their mean lightness eased to
/// [`FOLIAGE_SPREAD`] and none below [`FOLIAGE_FLOOR`] of its stone's
/// lightness, in its stone's hue and chroma for that lightness plus
/// [`DRY_CHROMA`] of its own chroma in [`DRY_HUE`].
fn dried_into(image: &mut Image, stone: Vec3) {
    let data = image.data.as_mut().expect("decoded image has data");
    let linear = |p: &[u8]| Color::srgb_u8(p[0], p[1], p[2]).to_linear();
    let opaque: Vec<Vec3> = data
        .chunks_exact(4)
        .filter(|p| p[3] >= 128)
        .map(|p| {
            let c = linear(p);
            Vec3::new(c.red, c.green, c.blue)
        })
        .collect();
    if opaque.is_empty() {
        return;
    }
    let rgb = |v: Vec3| LinearRgba::rgb(v.x, v.y, v.z);
    let mean = opaque.iter().sum::<Vec3>() / opaque.len() as f32;
    let (light, host_light) = (rgb(mean).luminance().max(1e-6), rgb(stone).luminance());
    let k = (light.clamp(FOLIAGE_LEAST * host_light, host_light) / light).cbrt();
    let mean_lightness = opaque
        .iter()
        .map(|&c| Oklaba::from(rgb(c)).lightness)
        .sum::<f32>()
        / opaque.len() as f32;
    let host = Oklaba::from(rgb(stone));
    let per_light = Vec2::new(host.a, host.b) / host.lightness.max(1e-6);
    let dry = Vec2::from_angle(DRY_HUE);
    for p in data.chunks_exact_mut(4).filter(|p| p[3] > 0) {
        let own = Oklaba::from(linear(p));
        let lightness = (k * (mean_lightness + FOLIAGE_SPREAD * (own.lightness - mean_lightness)))
            .max(FOLIAGE_FLOOR * host.lightness);
        let ab = per_light * lightness + dry * DRY_CHROMA * k * own.a.hypot(own.b);
        let c = LinearRgba::from(Oklaba::new(lightness, ab.x, ab.y, 1.0));
        let srgb = Color::linear_rgb(c.red.max(0.0), c.green.max(0.0), c.blue.max(0.0))
            .to_srgba()
            .to_u8_array();
        p[..3].copy_from_slice(&srgb[..3]);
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
    /// Detail panels carved into walls...
    detail: f32,
    /// ...and set into floors: as light as the floor round them, which is
    /// darker than a wall.
    inset: f32,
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
    /// How brightly the lava drawn into its paintings glows (`lava_mask`:
    /// only their hot texels; 0: nothing glows).
    lava_glow: f32,
    /// The tint of vines and ferns.
    foliage: Color,
    /// Which of its paintings are drawn texel by texel ([`Drawn`]).
    drawn: Drawn,
}

/// Which of a stage's paintings are drawn texel by texel for it, so their
/// mips keep their joints a few cells off (`textures::with_drawn_mipmaps`):
/// flags and courses, not a blur, where a painter would still draw them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drawn {
    /// None: a kit's paintings.
    Nothing,
    /// Its tiling ones (its walls, its ground and a ceiling of its own):
    /// the haunted halls'.
    Tiling,
    /// All of them, its panels and dressed stone too: the crypt's.
    All,
}

/// How much a stage brightens its kit's wall paint: what stands against
/// its walls (`prop_view.rs`) starts from the same.
pub(crate) fn wall_gain(theme: Theme) -> f32 {
    STYLES[theme as usize].gain.wall
}

/// How much a stage brightens its kit's ground paint: what lies on its
/// floor (`prop_view.rs`) is brightened the same.
pub(crate) fn ground_gain(theme: Theme) -> f32 {
    STYLES[theme as usize].gain.ground
}

/// How much of its painted colour a stage's walls keep: what stands
/// against them (`prop_view.rs`) keeps the same, so it moves with the stone.
pub(crate) fn wall_saturation(theme: Theme) -> f32 {
    STYLES[theme as usize].saturation[Role::Wall as usize]
}

/// The stages' styles, in `Theme::ALL` order.
const STYLES: [SkinStyle; 6] = [
    // Crypt: lavender-grey ashlar, flagstones and a vault painted for it
    // (its ceiling is its own, `StageKit::ceiling`); the steps are the
    // floor's flags; the trims, ribs and pilasters are dressed stone
    // drawn for it, kept a shade under the walls: the members are dark
    // bands the lit walls are seen between, and the nearest of them a
    // dark frame.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Ground,
        gain: Gains {
            wall: 1.15,
            ground: 1.05,
            structure: 0.8,
            // Its grave slab is a cell of the wall with the slab set into
            // it: the wall's own stone at the wall's own gain, the slab
            // 1.05 times the stone round it as painted (it has fewer
            // joints, so a few cells off, where its mips keep the joints'
            // dark, it is up to 1.15 times). Set into the floor, the slab
            // alone, a little under the flags round it as painted (seen
            // across a floor, it is up to 1.1 times them).
            detail: 1.15,
            inset: 0.75,
            trim: 0.7,
            ceiling: 2.0,
            stairs: 1.05,
        },
        roughness: [0.88, 0.78, 0.85, 0.85],
        saturation: [1.0; 4],
        lava_glow: 0.0,
        foliage: Color::WHITE,
        drawn: Drawn::All,
    },
    // Catacombs: tunnels cut through dull rock, all drawn for it
    // (tools/make_catacombs_stage.py) in one low ramp of grey-brown whose
    // shade turns slate, so the lantern and the torch carry the colour and
    // the fungus is the one green: walls the pick cut back in facets, the
    // rock's beds running through them and graves cut into them in rows
    // (open, or sealed with plaster or a slab); a floor of the rock split
    // into plates; the rock overhead cut flat. Its carved tablet is cut
    // into a cell of that rock, at the wall's own gain; its members (the
    // ribs and posts, the arch's ring, a crystal's shelf, a lantern's cage,
    // the trims) are the same rock left standing, a step under the walls;
    // the steps are the floor's.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Ground,
        gain: Gains {
            wall: 1.7,
            ground: 1.45,
            // The rock left standing for the mouths' frames sits back in
            // its own shade, a step under the walls: lighter, a frame's
            // underside seen from right below read as a pale slab laid
            // across the warm rock overhead.
            structure: 1.15,
            detail: 1.7,
            inset: 1.45,
            trim: 1.35,
            // The rock overhead is drawn a little darker than the walls
            // (soot and its own shade) and kept a step under them: one
            // hewn face over the view, its facets and pick strokes read in
            // the lantern's light, never a black band nor a pale lid.
            ceiling: 1.5,
            stairs: 1.45,
        },
        roughness: [0.9, 0.82, 0.88, 0.88],
        // A quarter of their painted colour, as the props painted for
        // every cave keep (`prop_view::gains`): the stalagmites and heaps
        // sit grey in the rock. The rock is painted with four times its
        // colour for it (`make_catacombs_stage.py`'s `SATURATION`), so it
        // shows as drawn.
        saturation: [0.25; 4],
        lava_glow: 0.0,
        foliage: Color::srgb(0.81, 0.79, 0.63),
        drawn: Drawn::All,
    },
    // Tombs: great coursed blocks of sandstone, terracotta flags, slabs
    // laid across overhead (its ceiling is its own, `StageKit::ceiling`),
    // a carved panel edged in worn gilt; all drawn for it
    // (tools/make_tombs_stage.py). The steps are the floor's flags. The
    // trims, lintels and piers are its dressed stone, brought to the
    // walls' own value: a member is the wall's stone, a joint apart, never
    // a band of another shade.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Ground,
        gain: Gains {
            wall: 1.0,
            ground: 1.0,
            structure: 1.2,
            // Its panel is a cell of the wall with the slab set into it,
            // at the wall's own gain (nothing is set into its floor).
            detail: 1.0,
            inset: 1.0,
            trim: 1.2,
            // Its slabs of the walls' stone are as light as the walls under
            // them: one masonry from the floor's edge into the vault.
            ceiling: 1.8,
            stairs: 1.0,
        },
        roughness: [0.9, 0.85, 0.88, 0.85],
        saturation: [0.85; 4],
        lava_glow: 0.0,
        foliage: Color::srgb(0.95, 0.9, 0.7),
        drawn: Drawn::All,
    },
    // EmberDeep: a lava flow cut through (leaning columns under a hackly,
    // flow-banded entablature), a crust of basalt plates underfoot with
    // ash drifted over them, the flow's rough underside overhead, the
    // members its columns laid along them; all drawn
    // for it (tools/make_ember_stage.py), nearly unsaturated, so the red
    // light carries the place. Its carved panel is a cell of the wall with
    // a seam of lava rising through it, the one hot colour drawn in the
    // rock, and the only texels that glow (`lava_mask`); the floor no
    // longer glows all over, so the vents' pools are lit stepping stones
    // with dark between. The steps are the floor's plates.
    SkinStyle {
        ceiling: Role::Wall,
        stairs: Role::Ground,
        gain: Gains {
            wall: 4.9,
            ground: 4.0,
            // Its members a step under the walls: the rock's own coves
            // and columns sitting back into it, never a lit frame laid
            // before it.
            structure: 3.3,
            detail: 4.9,
            inset: 4.4,
            // (It runs no trims; the band they would read is held to
            // the walls' lightness all the same.)
            trim: 4.0,
            // The roof is drawn darker than the walls (soot, and the shade
            // where one slab tucks over the next): lifted, it reads slab by
            // slab near a fire and falls away into the dark between.
            ceiling: 6.4,
            stairs: 4.4,
        },
        roughness: [0.9, 0.85, 0.9, 0.85],
        saturation: [1.0; 4],
        lava_glow: LAVA_GLOW,
        foliage: Color::WHITE,
        drawn: Drawn::All,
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
            // What lies in the floor is a rug (`Dressing::rugs`), lit as the
            // floor it lies on: no brighter than the flags round it,
            // however red.
            inset: 1.35,
            trim: 0.85,
            ceiling: 1.15,
            stairs: 0.9,
        },
        roughness: [0.85, 0.7, 0.8, 0.95],
        saturation: [1.0; 4],
        lava_glow: 0.0,
        foliage: Color::srgb(0.72, 0.85, 0.82),
        drawn: Drawn::Tiling,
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
            inset: 1.93,
            trim: 2.0,
            // Its planks and beams read board by board over a room, a
            // built ceiling, never an undifferentiated brown.
            ceiling: 1.9,
            stairs: 2.0,
        },
        roughness: [0.85, 0.8, 0.75, 0.6],
        saturation: [1.0; 4],
        lava_glow: 0.0,
        // (Grey: its vines and fern are painted into their stone,
        // `FOLIAGE_INTO_HOST`; as light as the green tint it had.)
        foliage: Color::srgb(0.886, 0.886, 0.886),
        drawn: Drawn::Nothing,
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

/// The two datums every stage's walls are laid to: the cornice's soffit
/// (where the wall meets the cornice) and the skirting's top (where it meets
/// the skirting). A coursed wall's courses are brought to them
/// (`depth::coursing`): its top bed is the soffit, and nothing between the
/// skirting and its lowest bed is a sliver.
pub(crate) const CORNICE_SOFFIT: f32 = 0.86;
pub(crate) const SKIRTING_TOP: f32 = 0.085;

/// Trim profiles, as (distance out from the wall, height) from the bottom up:
/// a chamfered skirting block where wall meets floor...
const BASEBOARD: [Vec2; 4] = [
    Vec2::new(0.035, 0.0),
    Vec2::new(0.035, 0.065),
    Vec2::new(0.02, SKIRTING_TOP),
    Vec2::new(0.0, SKIRTING_TOP),
];
/// ...and a stepped cornice with a cove where wall meets ceiling.
pub(crate) const CROWN: [Vec2; 5] = [
    Vec2::new(0.0, CORNICE_SOFFIT),
    Vec2::new(0.022, CORNICE_SOFFIT),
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

/// The share of a trim's light on its end where it stops in the open (cut
/// along the ring of a doorway's head): it looks along its wall, out of the
/// light that falls on its faces.
const TRIM_END_LIGHT: f32 = 0.6;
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
        Vec2::new(0.02, SKIRTING_TOP),
        Vec2::new(0.0, SKIRTING_TOP),
    ],
    beside: SKIRTING_TOP + TRIM_BESIDE,
    light: &[[TRIM_CONTACT, 1.0], [1.0, 1.0], [1.0, 1.0], [0.92, 0.7]],
};
/// The cornice: its soffit (in its own shade, darkest at the wall), lower
/// face, cove, upper face, and its contact line with the ceiling.
const CORNICE: TrimLight = TrimLight {
    profile: &[
        Vec2::new(0.0, CORNICE_SOFFIT),
        Vec2::new(0.022, CORNICE_SOFFIT),
        Vec2::new(0.022, 0.9),
        Vec2::new(0.05, 0.95),
        Vec2::new(0.05, 1.0 - TRIM_LINE),
        Vec2::new(0.05, 1.0),
    ],
    beside: CORNICE_SOFFIT - TRIM_BESIDE,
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

/// Where a strip of trim ends at an end of its wall: as a [`TrimEnd`] has
/// it, or square against a face of a doorway's frame (`depth::Jamb`), at
/// that face's depth (`at`, from the room wall's face into the corridor)
/// at the height of each point of its profile; `into_corridor`: its wall
/// runs that way toward the end.
#[derive(Clone, Copy, Debug)]
enum Reach {
    End(TrimEnd),
    Jamb {
        at: fn(&depth::Jamb, f32) -> f32,
        jamb: depth::Jamb,
        into_corridor: bool,
    },
}

impl Reach {
    /// As [`TrimEnd::reach`].
    fn reach(self, pt: Vec2) -> f32 {
        match self {
            Reach::End(end) => end.reach(pt),
            Reach::Jamb {
                at,
                jamb,
                into_corridor,
            } => {
                let d = at(&jamb, pt.y);
                if into_corridor { 0.5 + d } else { 0.5 - d }
            }
        }
    }
}

/// How an end of the wall of `p` toward `dir`, on its `side`, meets the
/// frame of a doorway built in a room's wall (`depth::Mouth`), where it
/// does: the wall is its corridor's, running in from the doorway past that
/// jamb (and whether the room's wall turns the arris beside it), or the
/// room's, running on into the corridor's past the jamb.
#[derive(Clone, Copy, Debug)]
enum AtJamb {
    Corridor(depth::Jamb, bool),
    Room(depth::Jamb),
}

fn at_jamb(map: &Map, bays: &Bays, p: GridPos, dir: Facing, side: Facing) -> Option<AtJamb> {
    for m in &bays.mouths {
        let k = if dir == m.dir.left() {
            0
        } else if dir == m.dir.right() {
            1
        } else {
            continue;
        };
        if p == m.cell + m.dir && side == m.dir.back() {
            let jamb = bays.jambs(m)?[k];
            // The room's wall turns the arris beside the doorway: it runs on
            // there, and is no other doorway's corridor wall.
            let beside = m.cell + dir;
            let arris = map.is_walkable(beside)
                && !map.is_walkable(beside + m.dir)
                && !bays.mouths.iter().any(|n| n.cell == m.cell && n.dir == dir);
            return Some(AtJamb::Corridor(jamb, arris));
        }
        if p == m.cell && side == m.dir {
            return Some(AtJamb::Room(bays.jambs(m)?[k]));
        }
    }
    None
}

impl TrimEnd {
    /// How far from its wall's middle a point of a trim's profile ends
    /// along the wall (0.5 at the wall's end): mitres move each point by
    /// its own distance from the wall.
    fn reach(self, pt: Vec2) -> f32 {
        match self {
            TrimEnd::Flush => 0.5,
            TrimEnd::Extend => 0.5 + pt.x,
            TrimEnd::Shorten => 0.5 - pt.x,
        }
    }
}

pub struct LevelPlugin;

/// The system that rebuilds the level when the floor changes: what
/// furnishes a level (`prop_view.rs`) runs after it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Rebuild;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GroundHeights>()
            .init_resource::<crate::atmosphere::DreamAir>()
            .init_resource::<Bays>()
            .init_resource::<rig::FloorRig>()
            .add_systems(Startup, (load_materials, ruins::load, dreamscape::load))
            // Built the frame the floor changes, before that frame is
            // presented (the eye may walk straight into it, `beyond.rs`).
            .configure_sets(
                Update,
                Rebuild
                    .after(crate::Frame::Command)
                    .before(crate::Frame::Present),
            )
            .add_systems(
                Update,
                (
                    rebuild_level.in_set(Rebuild),
                    (
                        ruins::animate_water,
                        ruins::follow_sky,
                        ruins::show_reflection,
                        dreamscape::thresholds.after(crate::view::Eye),
                        light_room_cards,
                    )
                        .in_set(crate::Frame::Present),
                ),
            );
    }
}

/// One look's materials for everything `LevelGeometry` builds.
#[derive(Clone)]
struct Skin {
    walls: [Handle<GradedMaterial>; WALL_KINDS],
    floors: [Handle<GradedMaterial>; FLOOR_KINDS],
    /// Panels set into the floor.
    inset: Handle<GradedMaterial>,
    ceiling: Handle<GradedMaterial>,
    /// The sill across an arch's opening, where the floor passes through
    /// (the stage's stairs role, as its kit had it).
    stairs: Handle<GradedMaterial>,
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
    /// Where a stage `integrates` (`depth::integrates`), the glow at the
    /// back of its recesses and its windows' glass are graded with the
    /// stone round them: they darken and drain with distance as it does.
    /// Elsewhere (`None`) they are the shared plain ones.
    glow: Option<Handle<GradedMaterial>>,
    window: Option<Handle<GradedMaterial>>,
    /// The wax of a candle ledge's candles (the classic set has none; its
    /// slot holds a plain floor).
    wax: Handle<GradedMaterial>,
    /// The wall's own stone where a candle stub burns in a recess
    /// (`depth::Glow::Candle`): lit like the wall, and showing besides by
    /// the candle's light, which its baked colours hold. (The classic set
    /// has none; its slot holds a plain wall.)
    candlelit: Handle<GradedMaterial>,
}

#[derive(Resource)]
pub(crate) struct LevelMaterials {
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
#[derive(Component, Default)]
pub(crate) struct LevelRoot {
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
        self.tinted(cutout, look, Color::WHITE, materials)
    }

    /// [`material`](Self::material), its paint multiplied by `tint`.
    fn tinted(
        &self,
        cutout: bool,
        look: &Look,
        tint: Color,
        materials: &mut Assets<GradedMaterial>,
    ) -> Handle<GradedMaterial> {
        materials.add(look.graded(StandardMaterial {
            base_color: tint,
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
            trim,
            vines: EnvImages::decode_cutout(env::VINES, images),
            fern: EnvImages::decode_cutout(env::FERN, images),
        }
    }
}

/// Every PNG is decoded once, here: the classic set and the six stage kits.
pub(crate) fn load_materials(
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
        wax: floors[0].clone(),
        candlelit: walls[0].clone(),
        grate: ceiling.clone(),
        ceiling,
        stairs: make(&i.stairs, false),
        trim: make(&i.trim, false),
        vines: make(&i.vines, true),
        fern: make(&i.fern, true),
        sconce: make(sconce, true),
        candelabrum: make(sconce, true),
        walls,
        floors,
        glow: None,
        window: None,
    }
}

/// What a stage's torch iron is multiplied by ([`EnvImages::tinted`]):
/// the ember deep's is blackened and warmed by its heat, so it is of its
/// rock's hue family; every other stage's is as painted.
fn sconce_tint(theme: Theme) -> Color {
    match theme {
        Theme::EmberDeep => SOOTED_IRON,
        _ => Color::WHITE,
    }
}

/// The ember deep's torch iron, blackened by heat: darker than the paint,
/// and warm of it, so the iron is of the basalt's family.
const SOOTED_IRON: Color = Color::srgb(0.62, 0.5, 0.44);

/// How hot a lava vent's cracks burn at their cores (linear, per channel,
/// over the paint): past white in red and green, so after tonemapping the
/// core shows yellow, most of a crack orange and its edges red...
const VENT_HOT: [f32; 3] = [4.0, 2.1, 0.25];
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
/// luminance a pixel is all gap, above the next all bar. The haunted halls'
/// arcade paints only its lancets and its quatrefoil this dark
/// (tools/make_haunted_stage.py, `GAP_TONE`); the shade of its mouldings
/// stays above it.
const GAP_DARK: f32 = 0.025;
const GAP_LIGHT: f32 = 0.035;
/// Where a place frames its members harder (the crypt's), they are drawn
/// this far behind what they lie against (a material's `depth_bias`, in the
/// depth buffer's own steps): where a capital or a springing meets its
/// wall exactly, on the line they share, the wall shows, whichever of the
/// two is drawn last.
const MEMBERS_BEHIND: f32 = -1.0;
/// How much the stone inside a recess shows by the light of the candle
/// stub burning in it, against its baked colours (`depth::add_recess`).
const CANDLELIT: f32 = 0.9;
/// ...and how much of the place's own light it takes besides, against
/// the wall round it: its baked colours are the candle's light, far
/// lighter than a wall's shade, and would turn the place's light to a
/// pale glare.
const CANDLELIT_FILL: f32 = 0.2;

/// Candle wax: its colour under the place's lights, and how it glows
/// under its own flame (linear; scaled down the candle by its baked shade).
const WAX: Color = Color::srgb(0.86, 0.8, 0.66);
const WAX_GLOW: LinearRgba = LinearRgba::rgb(0.9, 0.52, 0.2);
/// A kit's textures are painted at this many pixels a cell.
const KIT_CELL_PX: f32 = 128.0;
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

/// How brightly the Ember deep's lava glows (`SkinStyle::lava_glow`): its
/// seam's core, drawn a pale yellow, burns past white once tonemapped, its
/// edges orange and red, the scorched lip a dull red; low enough that the
/// red of the rock it lights stays short of full, so that rock lit by a
/// torch as well stays orange and never turns pink.
const LAVA_GLOW: f32 = 2.5;

/// The lava drawn into a painting, alone, to glow by (`SkinStyle::lava_glow`):
/// each texel's own colour (linear) as far as it is hot (`vent_crack`: red
/// paint with little blue in it), black elsewhere. The basalt, the ash and
/// the soot are near grey, so none of them glows.
fn lava_mask(png: &[u8], repeat: bool) -> Image {
    textures::kit_image_mapped(png, repeat, |c| c.map(srgb_to_linear) * vent_crack(c))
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

/// Whether the stages' stone wears its relief (its height maps):
/// `ZRPG_NORMALS=0` leaves every kit surface lit flat, as it was before it
/// had them, for captures to compare.
pub(crate) fn relief_shown() -> bool {
    relief_asked(std::env::var("ZRPG_NORMALS").ok().as_deref())
}

/// [`relief_shown`] for what `ZRPG_NORMALS` holds (`None`: it is not set).
fn relief_asked(var: Option<&str>) -> bool {
    var != Some("0")
}

/// A stage's skin from its painted kit, graded by the stage's own look.
/// Kit surfaces carry their base colour, brightened by the style's gains,
/// and the height map cut from it ([`relief_shown`]); no ORM or occlusion
/// maps. `vent` is the lava rock the ember deep's vents show (a bounded
/// surface: it clamps).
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
    let relief = relief_shown();
    kit_skin_cut(
        theme, kit, style, foliage, vent, sconce, images, materials, relief,
    )
}

/// [`kit_skin`], its stone in relief (`relief`: each painting under the
/// height map cut from it) or lit flat.
#[allow(clippy::too_many_arguments)]
fn kit_skin_cut(
    theme: Theme,
    kit: &StageKit,
    style: &SkinStyle,
    foliage: &[Handle<Image>; 2],
    vent: &Handle<Image>,
    sconce: &EnvImages,
    images: &mut Assets<Image>,
    materials: &mut Assets<GradedMaterial>,
    relief: bool,
) -> Skin {
    let look = Look::stage(theme);
    debug!("stage {theme:?} wears the {} kit", kit.id);
    // Walls and grounds tile; structure and detail are panels. A tiling
    // painting may cover more cells than one (128 px a cell): its material
    // shows a cell's worth of it per unit of UV, and the baked faces run on
    // through it from cell to cell (`depth::Paintings`).
    let mut cells = [Vec2::ONE; 5];
    let decode = |png: &[u8], repeat: bool, drawn: bool| {
        if drawn {
            textures::drawn_kit_image(png, repeat)
        } else {
            textures::kit_image(png, repeat)
        }
    };
    let (drawn_tiling, drawn_panels) = (style.drawn != Drawn::Nothing, style.drawn == Drawn::All);
    let mut tiling = |png: &[u8], slot: usize, images: &mut Assets<Image>| {
        let image = decode(png, true, drawn_tiling);
        cells[slot] = Vec2::new(image.width() as f32, image.height() as f32) / KIT_CELL_PX;
        images.add(image)
    };
    // A panel picture drawn over more cells of the wall's painting than one
    // (`depth::detail_cells`) shows a cell's worth of it per unit of UV, as
    // the wall does.
    let detail_image = decode(kit.textures[3], false, drawn_panels);
    let per_detail = Affine2::from_scale(
        KIT_CELL_PX / Vec2::new(detail_image.width() as f32, detail_image.height() as f32),
    );
    let tex: [Handle<Image>; 4] = [
        tiling(kit.textures[0], 0, images),
        tiling(kit.textures[1], 1, images),
        images.add(decode(kit.textures[2], false, drawn_panels)),
        images.add(detail_image),
    ];
    // A ceiling painted for the stage, or one cut from its kit.
    let own_ceiling = kit.ceiling.map(|png| tiling(png, 4, images));
    // The relief of each painting (`stage_normals.rs`): the height map cut
    // from it, by the painting it lies under, tiling as that does. Whatever
    // shows a painting shows its relief with it.
    let mut reliefs: Vec<(Handle<Image>, Handle<Image>)> = Vec::new();
    if relief {
        let cut = &NORMALS[theme as usize];
        for (i, repeat) in [(0, true), (1, true), (2, false), (3, false)] {
            let map = textures::kit_height_image(cut.textures[i], repeat);
            reliefs.push((tex[i].clone(), images.add(map)));
        }
        if let (Some(painting), Some(png)) = (&own_ceiling, cut.ceiling) {
            let map = textures::kit_height_image(png, true);
            reliefs.push((painting.clone(), images.add(map)));
        }
    }
    let relief_of = |painting: &Handle<Image>| {
        let found = reliefs.iter().find(|(of, _)| of == painting);
        found.map(|(_, map)| map.clone())
    };
    let paintings = depth::paintings(theme);
    debug_assert_eq!(
        cells[0].x, paintings.wall as f32,
        "{}: the baked faces step through a wall this many cells long",
        kit.id
    );
    debug_assert_eq!(
        cells[1],
        Vec2::splat(paintings.ground as f32),
        "{}: a ground this many cells each way",
        kit.id
    );
    let per_cell = |slot: usize| Affine2::from_scale(cells[slot].recip());
    // What is laid on the wall's courses (its own painting, and a picture
    // drawn on them) is lifted so its top bed meets the cornice's soffit
    // (`depth::coursing`); only in the material, so every vertex still maps
    // its height straight to its picture.
    let lift = depth::coursing(Some(theme)).lift_uv();
    let coursed = |slot: usize| lift * per_cell(slot);
    // The haunted halls' own pictures besides their kit's four.
    let haunted = theme == Theme::Haunted;
    // A torch's iron takes the place's own soot: in the ember deep it is
    // blackened by the heat, a warm near-black like its rock (its bare
    // grey iron read as a cold panel against the basalt).
    let sconce = sconce.tinted(true, &look, sconce_tint(theme), materials);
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
    // Where the stage draws lava into its rock, the hot texels of its
    // tiling paintings and its panel glow (`lava_mask`), and nothing else.
    let lava = (style.lava_glow > 0.0).then(|| {
        [(0, true), (1, true), (3, false)]
            .map(|(i, repeat)| images.add(lava_mask(kit.textures[i], repeat)))
    });
    // A mask glows only on the painting it was made from: a ceiling of
    // the stage's own, though it takes the wall's role, has no lava in it.
    let glow_of = |role: Role, image: &Handle<Image>| -> (LinearRgba, Option<Handle<Image>>) {
        let k = style.lava_glow;
        let slot = match role {
            Role::Wall => 0,
            Role::Ground => 1,
            Role::Detail => 2,
            Role::Structure => return (LinearRgba::BLACK, None),
        };
        match &lava {
            Some(masks) if *image == tex[role as usize] => {
                (LinearRgba::rgb(k, k, k), Some(masks[slot].clone()))
            }
            _ => (LinearRgba::BLACK, None),
        }
    };
    // `glow` is the colour a surface glows by its own texture (black: not
    // at all), where its lava does (`glow_of`) by its lava alone.
    let mut surface =
        |image: &Handle<Image>, role: Role, gain: f32, glow: LinearRgba, uv: Affine2| {
            let mut look = look.clone();
            look.set_saturation(style.saturation[role as usize]);
            let (lava_glow, mask) = glow_of(role, image);
            let (glow, emissive_texture) = match mask {
                Some(mask) if glow == LinearRgba::BLACK => (lava_glow, Some(mask)),
                _ => (glow, (glow != LinearRgba::BLACK).then(|| image.clone())),
            };
            materials.add(look.graded(StandardMaterial {
                base_color: Color::linear_rgb(gain, gain, gain),
                base_color_texture: Some(image.clone()),
                normal_map_texture: relief_of(image),
                emissive: glow,
                emissive_texture,
                perceptual_roughness: style.roughness[role as usize],
                metallic: 0.0,
                reflectance: reflectance(theme),
                uv_transform: uv,
                ..default()
            }))
        };
    let (g, plain, dark) = (&style.gain, Affine2::IDENTITY, LinearRgba::BLACK);
    let grey = |k: f32| LinearRgba::rgb(k, k, k);
    let wall = surface(&tex[0], Role::Wall, g.wall, dark, coursed(0));
    // The place's own lights barely reach inside such a recess: what
    // shows there is the candle's.
    let candlelit = surface(
        &tex[0],
        Role::Wall,
        g.wall * CANDLELIT_FILL,
        grey(CANDLELIT),
        coursed(0),
    );
    let ground = surface(&tex[1], Role::Ground, g.ground, dark, per_cell(1));
    let structure = surface(&tex[2], Role::Structure, g.structure, dark, plain);
    // A panel laid whole on a wall face is drawn on its courses (the
    // crypt's ledger, the tombs' carving), lifted with them.
    let detail = surface(&tex[3], Role::Detail, g.detail, dark, lift * per_detail);
    let integrates = depth::integrates(theme);
    // What is set into the floor: the detail panel (`Dressing::inset_part`
    // may show a part of it), or the haunted halls' damask lying flat as a
    // rug (their hanging falls in folds, which no rug does).
    let inset_image = if haunted {
        images.add(textures::kit_image(stage_kits::HAUNTED_RUG, false))
    } else {
        tex[3].clone()
    };
    // Where the stage integrates, a panel set into the floor is no lighter
    // than the floor round it.
    let inset_gain = if integrates {
        let [ground_l, detail_l] = [Role::Ground, Role::Detail]
            .map(|r| textures::mean_lightness(kit.textures[r as usize]));
        g.inset.min(inset_gain(g.ground, ground_l, detail_l))
    } else {
        g.inset
    };
    // Its texels are counted in cells of the panel (`add_inset`): of the
    // first, where the picture covers more than one.
    let inset_uv = if haunted { plain } else { per_detail };
    let inset = surface(&inset_image, Role::Detail, inset_gain, dark, inset_uv);
    // The haunted halls' second wall.
    let wall2 = haunted.then(|| {
        let image = images.add(textures::drawn_kit_image(stage_kits::HAUNTED_WALL2, true));
        surface(&image, Role::Wall, g.wall, dark, lift)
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
    let ceiling = match &own_ceiling {
        Some(image) => surface(image, style.ceiling, g.ceiling, dark, per_cell(4)),
        None => surface(
            &tex[style.ceiling as usize],
            style.ceiling,
            g.ceiling,
            dark,
            per_cell(style.ceiling as usize),
        ),
    };
    // Stairs never glow, even where the ground does. Where the steps are the
    // floor's, each shows as many cells of the ground's painting as the
    // stage lays on a step (`depth::Paintings::steps`).
    let steps = if style.stairs == Role::Ground {
        Affine2::from_scale(Vec2::splat(paintings.steps as f32) / cells[1])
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
    // The members and the trims, where the place frames them harder than
    // its walls (`Look::frames_members`): the nearest of them are what you
    // look past. Where one lies against its wall, the wall shows on the
    // very line they meet on (`MEMBERS_BEHIND`).
    if look.frames_members
        && let Some(mut m) = materials.get_mut(&trim)
    {
        m.extension.frame_harder();
        m.base.depth_bias = MEMBERS_BEHIND;
    }
    // The haunted halls' second wall wears its own relief (their rug is
    // cloth: it lies flat).
    if let (Some(wall2), true) = (&wall2, relief)
        && let Some(mut m) = materials.get_mut(wall2)
    {
        let map = textures::kit_height_image(stage_normals::HAUNTED_WALL2, true);
        m.base.normal_map_texture = Some(images.add(map));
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
        let cut = if haunted && relief {
            let map = textures::kit_height_image(stage_normals::HAUNTED_GRATE, false);
            Some(images.add(map))
        } else {
            relief_of(&picture)
        };
        let mut look = look.clone();
        look.set_saturation(style.saturation[structure]);
        materials.add(look.graded(StandardMaterial {
            base_color: Color::linear_rgb(g.structure, g.structure, g.structure),
            base_color_texture: Some(picture),
            normal_map_texture: cut,
            emissive: rig::MOON.to_linear() * GRATE_GLOW,
            emissive_texture: Some(images.add(gap_mask(png))),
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
    // Candle wax: pale tallow that the place's lights fall on, and that
    // glows a little by itself, most just under each flame (its baked
    // shade runs from the candle's foot to its wick).
    let wax = materials.add(look.graded(StandardMaterial {
        base_color: WAX,
        emissive: WAX_GLOW,
        perceptual_roughness: 0.6,
        metallic: 0.0,
        reflectance: 0.3,
        ..default()
    }));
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
    // Where the stage paints them into the stone they grow from
    // (`FOLIAGE_INTO_HOST`), its own vines and fern.
    let own_foliage = FOLIAGE_INTO_HOST.contains(&theme).then(|| {
        [
            (stage_kits::VINES, Role::Wall),
            (stage_kits::FERN, Role::Ground),
        ]
        .map(|(png, host)| images.add(foliage_image(theme, png, host)))
    });
    let foliage = own_foliage.as_ref().unwrap_or(foliage);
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
        // wall's slot holds the plain wall (the haunted halls' second
        // wall), the mossy floor's the ground where it is damp.
        walls: [wall.clone(), wall2.unwrap_or(wall), structure, detail],
        floors: [ground.clone(), wet.unwrap_or(ground)],
        inset,
        ceiling,
        stairs,
        trim,
        vines,
        fern,
        sconce,
        candelabrum,
        vent,
        grate,
        glow,
        window,
        wax,
        candlelit,
    }
}

/// The largest gain at which a panel set into the floor, its picture of
/// mean lightness `detail` (OKLab L), is no lighter than the floor round it
/// (`ground`, at `ground_gain`): lightness goes as the cube root of a gain.
fn inset_gain(ground_gain: f32, ground: f32, detail: f32) -> f32 {
    ground_gain * (ground / detail.max(1e-6)).powi(3)
}

#[allow(clippy::too_many_arguments)]
/// What a level is drawn in: one of the place's graded materials, or a
/// plain one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wears {
    Graded(Handle<GradedMaterial>),
    Plain(Handle<StandardMaterial>),
}

/// What a piece of a level is besides its shape and material.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PieceRole {
    /// Casts shadows (where anything does).
    Solid,
    NoShadow,
    /// The glimpse at the back of a passage: it breathes with the light
    /// from beyond.
    Threshold {
        at: Vec3,
        near: (f32, f32),
        far: (f32, f32),
    },
    /// The glimpse in a dream room's portal.
    Room {
        at: Vec3,
    },
}

/// A piece of a level: its shape (to be made into a mesh, or made), what
/// it is drawn in, and what else it is.
struct Piece {
    shape: Shape,
    wears: Wears,
    role: PieceRole,
}

enum Shape {
    Built(QuadBuilder),
    Made(Handle<Mesh>),
}

/// How many of a level's meshes are made in one step of making it ahead.
const MESHES_A_STEP: usize = 1;
/// How many of a floor's cells are dressed in one step of planning it
/// ahead.
const CELLS_A_STEP: usize = 2;
/// How many of the glimpse's texels are painted in one step.
const TEXELS_A_STEP: usize = 256;
/// The window across the way on's opening stands this far before its
/// doorway (`beyond.rs`): over a glimpse standing in the doorway itself.
const WINDOW_LIFT: f32 = 0.002;

/// A level worked out, to be spawned: everything [`rebuild_level`] makes
/// before the first entity, made ahead of the step through (`ahead.rs`),
/// a step at a time ([`Plan::step`]), or all at once when it is needed
/// and was not ([`plan_level`] then [`Plan::finish`]): the very same level
/// either way.
pub(crate) struct Plan {
    /// The run and floor it is for, and where a tool said its arch leads.
    pub(crate) floor: (u64, u32),
    pub(crate) told: arch::ArchLeadsTo,
    /// The very floor it was worked out for (a tool may stand you on
    /// another floor of the same number).
    pub(crate) made_for: Floor,
    place: Place,
    props: Option<props::Props>,
    bays: Bays,
    ground: GroundHeights,
    furnished: Vec<crate::prop_view::Order>,
    fixtures: Vec<Fixture>,
    dream: Option<dreamscape::Built>,
    cells: Option<dreamscape::DreamCells>,
    /// Its pieces, in the order they are spawned: those before the glimpse,
    /// the glimpse, and those after the arch's air.
    before: Vec<Piece>,
    card: Glimpse,
    after: Vec<Piece>,
    /// The window across its way on, and the doorway it stands in
    /// (`beyond.rs`).
    window: Option<Piece>,
    pub(crate) door: Option<Door>,
    /// Its way on's light (the afterglow burns as it does), where its
    /// afterglow stands, and its lights and small flames.
    afterglow_lumens: f32,
    afterglow: Option<(Vec3, Vec3)>,
    halos: bool,
    lamps: Vec<Vec3>,
    niche_flames: Vec<Vec3>,
    stubs: Vec<Vec3>,
    votives: Vec<(GridPos, Facing)>,
    votive_torches: bool,
}

/// The glimpse, on its way.
enum Glimpse {
    None,
    Painting {
        painter: Box<glimpse::Painter>,
        shape: QuadBuilder,
        room: Option<usize>,
        shows: ((f32, f32), (f32, f32)),
    },
    Done(Piece),
}

/// What making a level asks for.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct LevelMaking<'w> {
    mats: Res<'w, LevelMaterials>,
    ruins_assets: Res<'w, RuinsAssets>,
    dream_assets: Res<'w, DreamAssets>,
    meshes: ResMut<'w, Assets<Mesh>>,
    plain: ResMut<'w, Assets<StandardMaterial>>,
    room_cards: ResMut<'w, Assets<GradedMaterial>>,
    images: ResMut<'w, Assets<Image>>,
}

impl LevelMaking<'_> {
    /// Where meshes and pictures go.
    pub(crate) fn meshes_and_images(&mut self) -> (&mut Assets<Mesh>, &mut Assets<Image>) {
        (&mut self.meshes, &mut self.images)
    }

    /// Where pictures and both kinds of material go.
    pub(crate) fn materials(
        &mut self,
    ) -> (
        &mut Assets<Image>,
        &mut Assets<GradedMaterial>,
        &mut Assets<StandardMaterial>,
    ) {
        (&mut self.images, &mut self.room_cards, &mut self.plain)
    }

    /// The ruins' assets, and where meshes, pictures and both kinds of
    /// material go.
    pub(crate) fn parts(
        &mut self,
    ) -> (
        &RuinsAssets,
        &mut Assets<Mesh>,
        &mut Assets<Image>,
        &mut Assets<GradedMaterial>,
        &mut Assets<StandardMaterial>,
    ) {
        (
            &self.ruins_assets,
            &mut self.meshes,
            &mut self.images,
            &mut self.room_cards,
            &mut self.plain,
        )
    }

    /// The meshes and the materials made.
    pub(crate) fn assets(
        &self,
    ) -> (
        &Assets<Mesh>,
        &Assets<StandardMaterial>,
        &Assets<GradedMaterial>,
    ) {
        (&self.meshes, &self.plain, &self.room_cards)
    }
}

/// Work out `game`'s floor's level (all but painting its glimpse and making
/// its meshes: see [`Plan::step`]).
pub(crate) fn plan_level(game: &Game, told: arch::ArchLeadsTo, make: &mut LevelMaking) -> Plan {
    let _span = crate::spans::span("level:plan");
    let shaped = steps::now(shape(game, told, &make.dream_assets));
    finish_plan(game, told, shaped, make)
}

/// [`plan_level`] a step at a time (`ahead.rs`): its floor's shape worked
/// out a part a step ([`shape`]), then the rest at once
/// ([`finish_plan`]). The very same plan as [`plan_level`]'s.
pub(crate) struct Planning {
    game: Game,
    told: arch::ArchLeadsTo,
    shaping: Steps<Shaped>,
}

impl Planning {
    pub(crate) fn new(game: Game, told: arch::ArchLeadsTo, make: &LevelMaking) -> Self {
        let shaping = Steps::new(shape(&game, told, &make.dream_assets));
        Planning {
            game,
            told,
            shaping,
        }
    }

    /// One step of the planning: the plan, once it is done.
    pub(crate) fn step(&mut self, make: &mut LevelMaking) -> Option<Plan> {
        let shaped = {
            let _span = crate::spans::span("level:shape");
            self.shaping.step()?
        };
        let _span = crate::spans::span("level:finish plan");
        Some(finish_plan(&self.game, self.told, shaped, make))
    }
}

/// What of a level its floor alone decides: on a dungeon floor, a
/// stage's rig, bays, dressing and props (on a classic floor, its
/// dressing); a patchwork's rooms, placed; and its glimpse's scene.
struct Shaped {
    of: Groundwork,
    /// What the way on's glimpse shows (painted only if the level has a
    /// glimpse).
    scene: glimpse::Scene,
}

/// See [`Shaped`]. (One a level, on its way: its size does not matter.)
#[allow(clippy::large_enum_variant)]
enum Groundwork {
    Dungeon {
        geo: LevelGeometry,
        bays: Bays,
        props: Option<props::Props>,
        furnished: Vec<crate::prop_view::Order>,
    },
    Patchwork(dreamscape::Placed),
    Else,
}

/// Work out the shape of `game`'s floor's level, a part a step (`steps.rs`):
/// see [`Shaped`].
fn shape(
    game: &Game,
    told: arch::ArchLeadsTo,
    dreams: &DreamAssets,
) -> impl Future<Output = Shaped> + Send + 'static {
    let run = game.clone();
    let seed = rig::floor_seed(game.run_seed, game.depth);
    // Where the way on leads, and its colour.
    let lead = arch::lead(game, told.0);
    let way_light = arch::way_light(lead.next);
    let patchwork = match game.floor.place {
        Place::Dream(id) => dreamscape::placing(id, dreams),
        _ => None,
    };
    async move {
        let scene = glimpse_scene_steps(&run, &lead, told.0).await;
        let of = match patchwork {
            Some(placing) => Groundwork::Patchwork(placing.await),
            None => shape_dungeon(&run.floor, seed, &lead, way_light).await,
        };
        Shaped { of, scene }
    }
}

/// A dungeon floor's [`Groundwork`] (a part a step): see [`shape`].
async fn shape_dungeon(
    floor: &Floor,
    seed: u64,
    lead: &arch::Lead,
    way_light: LinearRgba,
) -> Groundwork {
    if floor.place != Place::Dungeon {
        return Groundwork::Else;
    }
    let mut furnished = Vec::new();
    let mut props_plan = None;
    let mut bays = Bays::default();
    let geo = match floor.stage {
        // A stage floor is lit by its rig.
        Some(stage) => {
            let mut rig = {
                let _span = crate::spans::span("shape:rig");
                rig::plan(floor, seed, stage.theme)
            };
            arch::light_the_way(&mut rig, way_light);
            steps::pause().await;
            let mut planned = {
                let _span = crate::spans::span("shape:bays");
                depth::plan(floor, seed, stage.theme, &rig)
            };
            for way in planned.ways.iter_mut().filter(|w| w.exit) {
                way.grand = lead.grand;
            }
            info!(
                "bays: {} ribs, {} pilasters, {} posts, {} recesses, {} votives",
                planned.ribs.len(),
                planned.pilasters.len(),
                planned.posts.len(),
                planned.recesses.len(),
                planned.votives.len()
            );
            let rig::Census {
                keys,
                focal,
                accents,
                fill,
            } = rig::census(&rig);
            info!("rig: {keys} keys, {focal} focal, {fill} fill, {accents} accent");
            steps::pause().await;
            let dressing = Dressing::for_theme(stage.theme);
            let ways = planned.ways.clone();
            let geo = LevelGeometry::dress_steps(
                &floor.map,
                &ways,
                seed,
                &dressing,
                Some(&rig),
                Some(&planned),
                Some(way_light),
            )
            .await;
            // The stage's props stand where the rig, the bays and
            // the dressing left room.
            if props::shown() {
                steps::pause().await;
                let plan =
                    props::plan_steps(floor, seed, stage.theme, &rig, &planned, &geo.taken).await;
                info!("props: {}", plan.census());
                furnished = plan.orders();
                props_plan = Some(plan);
            }
            bays = planned;
            geo
        }
        None => {
            let ways = depth::ways_of(floor);
            LevelGeometry::dress_steps(
                &floor.map,
                &ways,
                seed,
                &Dressing::CLASSIC,
                None,
                None,
                Some(way_light),
            )
            .await
        }
    };
    Groundwork::Dungeon {
        geo,
        bays,
        props: props_plan,
        furnished,
    }
}

/// The rest of [`plan_level`], from its floor's shape.
fn finish_plan(
    game: &Game,
    told: arch::ArchLeadsTo,
    shaped: Shaped,
    make: &mut LevelMaking,
) -> Plan {
    let LevelMaking {
        mats,
        ruins_assets,
        dream_assets,
        meshes,
        room_cards: graded,
        ..
    } = make;
    let place = game.floor.place;
    let skin = mats.skin(&game.floor);
    // Where the way on leads, and its colour.
    let lead = arch::lead(game, told.0);
    let way_light = arch::way_light(lead.next);
    // What stands on this floor: a stage's props, planned below. Every
    // other floor is left bare here; a place that furnishes itself writes
    // its own orders after this (`Rebuild`).
    let mut furnished = Vec::new();
    let mut props_plan = None;
    let Shaped { of: shaped, scene } = shaped;
    let mut shaped = Some(shaped);
    let mut dream = match (
        place,
        shaped.take_if(|s| matches!(s, Groundwork::Patchwork(_))),
    ) {
        (Place::Dream(_), Some(Groundwork::Patchwork(placed))) => {
            Some(dreamscape::placed(placed, dream_assets, meshes))
        }
        (Place::Dream(id), _) => Some(dreamscape::build(id, dream_assets, meshes)),
        _ => None,
    };
    // A free-standing way on (the ruins' gate, a dream's portal): its
    // members and the floor under it, in the place's own materials.
    let mut gate: Option<(
        QuadBuilder,
        Handle<GradedMaterial>,
        QuadBuilder,
        Handle<GradedMaterial>,
    )> = None;
    // In a dream, the arch you arrive through, stood against the room's
    // wall behind you, in that room's structure.
    let mut blind: Vec<(QuadBuilder, Handle<GradedMaterial>)> = Vec::new();
    let mut ground = GroundHeights::default();
    let mut bays = Bays::default();
    let geo = match place {
        Place::Dungeon => {
            let Some(Groundwork::Dungeon {
                geo,
                bays: planned,
                props,
                furnished: orders,
            }) = shaped
            else {
                unreachable!("a dungeon floor is shaped");
            };
            furnished = orders;
            props_plan = props;
            bays = planned;
            geo
        }
        Place::Ruins => {
            ground = GroundHeights::new(&game.floor.map, ruins::surface);
            // The way on: a trilithon at the statue's feet, in the ruins'
            // sandstone, its back against the dais; and a slab under it.
            let mut geo = LevelGeometry::default();
            let (members, floor_under) =
                standing_way(&mut geo, &game.floor, &ways::ruins_gate(), RUINS_GATE_BACK);
            gate = Some((
                members,
                ruins_assets.sandstone(),
                floor_under,
                ruins_assets.paving(),
            ));
            geo
        }
        Place::Dream(id) => {
            let mut geo = LevelGeometry::default();
            let (ground_mat, structure) = dream
                .as_ref()
                .map(|b| b.way_skin(dream_assets, game.floor.stairs))
                .unwrap_or((skin.floors[0].clone(), skin.walls[0].clone()));
            if id == zrpg_core::dream::SANCTUM {
                // The astral ring is the way on: the glimpse fills its
                // disc, and its light burns where it leads.
                let floor_under = slab(&game.floor, DREAM_SLAB);
                if let Some(ring) = dream_assets.ring() {
                    ways::add_disc(&mut geo.card, ring.centre, ring.normal, ring.radius);
                    geo.open_ring(&game.floor, ring.centre, ring.normal, ring.radius);
                }
                if let Some(built) = dream.as_mut() {
                    built.light_the_ring(dream_assets, way_light);
                }
                gate = Some((QuadBuilder::default(), structure, floor_under, ground_mat));
            } else {
                // A patchwork: a portal of the room's own structure across
                // the way on's far edge (closed in the rules).
                let (members, floor_under) = standing_way(
                    &mut geo,
                    &game.floor,
                    &ways::dream_portal(),
                    DREAM_GATE_BACK,
                );
                gate = Some((members, structure, floor_under, ground_mat));
            }
            if let Some(face) = ways::arrival_face(&game.floor) {
                let start = game.floor.start;
                let (o, style) = ways::dream_portal();
                // Its opening walled up in the very wall round it, as the
                // kit drew it (`dreamscape::build` cleared the kit from it).
                let wall = dream.as_ref().and_then(|b| b.blind_wall(dream_assets));
                let (mut members, mut seal) = (QuadBuilder::default(), QuadBuilder::default());
                ways::add_blind(
                    &mut members,
                    &mut seal,
                    &face,
                    &o,
                    &style,
                    wall.as_ref().map(|w| &w.0),
                );
                geo.afterglow = Some(ways::afterglow_at(&face, &o, ways::BLIND_GLOW));
                // Its frame in the room's structure.
                let structure = dream
                    .as_ref()
                    .map(|b| b.way_skin(dream_assets, start).1)
                    .unwrap_or(skin.walls[0].clone());
                let wall = wall.map_or(skin.walls[0].clone(), |w| w.1);
                blind = vec![(members, structure), (seal, wall)];
            }
            geo
        }
    };
    // A patchwork tells the thresholds which room every cell is in.
    let cells = dream.as_mut().and_then(|d| d.cells.take());
    // The glimpse of where the way on leads, painted for this floor.
    let card = if geo.card.is_empty() {
        Glimpse::None
    } else {
        Glimpse::Painting {
            painter: Box::new(glimpse::Painter::new(scene)),
            shape: QuadBuilder::default(),
            room: room_structure(&game.floor, &lead).map(|(_, theme)| theme),
            shows: card_shows(&lead),
        }
    };
    // The afterglow burns as this place's own lights do: as its way on's
    // arch light, or a dream's middle light.
    let afterglow_lumens = geo
        .fixtures
        .iter()
        .find(|f| f.kind == Kind::Arch)
        .map(|f| f.light.lumens)
        .or_else(|| {
            let mut l: Vec<f32> = dream.as_ref()?.glows.iter().map(|g| g.2).collect();
            l.sort_by(f32::total_cmp);
            l.get(l.len() / 2).copied()
        })
        .unwrap_or(AFTERGLOW_LUMENS);
    // Its pieces, in the order they are spawned.
    let piece = |builder: QuadBuilder, wears: Wears, role: PieceRole| Piece {
        shape: Shape::Built(builder),
        wears,
        role,
    };
    let mut before = Vec::new();
    // The window across the way on (`beyond.rs`): in the stone it stands
    // in (so it draws as that stone does, with no pipeline of its own), but
    // writing nothing but its depth.
    let stone = gate
        .as_ref()
        .map_or_else(|| skin.walls[0].clone(), |g| g.1.clone());
    let window_material = graded.get(&stone).cloned().map(|mut m| {
        m.extension.set_window(0.0);
        graded.add(m)
    });
    for (part, material) in blind.into_iter().filter(|(b, _)| !b.is_empty()) {
        before.push(piece(part, Wears::Graded(material), PieceRole::NoShadow));
    }
    if let Some((members, members_mat, floor_under, floor_mat)) = gate {
        for (builder, material) in [(members, members_mat), (floor_under, floor_mat)] {
            if !builder.is_empty() {
                before.push(piece(builder, Wears::Graded(material), PieceRole::NoShadow));
            }
        }
    }
    let mut geo = geo;
    let card_shape = std::mem::take(&mut geo.card);
    let LevelGeometry {
        walls,
        floors,
        insets,
        rug_shadows,
        ceilings,
        sills,
        afterglow,
        door,
        window,
        gate: gate_geo,
        trims,
        vines,
        ferns,
        sconces,
        candelabra,
        vents,
        grates,
        windows,
        wax,
        candlelit,
        lancets,
        glows,
        fixtures,
        lamps,
        niche_flames,
        stubs,
        votives,
        votive_torches,
        ..
    } = geo;
    let parts = walls
        .into_iter()
        .zip(&skin.walls)
        .chain(floors.into_iter().zip(&skin.floors))
        .chain([
            (insets, &skin.inset),
            (ceilings, &skin.ceiling),
            (sills, &skin.stairs),
            (gate_geo, &skin.walls[0]),
            (trims, &skin.trim),
            (vines, &skin.vines),
            (ferns, &skin.fern),
            (sconces, &skin.sconce),
            (candelabra, &skin.candelabrum),
            (vents, &skin.vent),
            (grates, &skin.grate),
            (wax, &skin.wax),
            (candlelit, &skin.candlelit),
        ]);
    for (builder, material) in parts {
        if !builder.is_empty() {
            before.push(piece(
                builder,
                Wears::Graded(material.clone()),
                PieceRole::Solid,
            ));
        }
    }
    // Window glass makes its own light (unlit), and so does what glows in
    // a recess; graded with the stone round them where the stage has its
    // own (`Skin::glow`), else plain. Lancets wear their own leaded glass.
    let (window_graded, window_plain) = if lancets {
        (&None, &mats.lancet)
    } else {
        (&skin.window, &mats.window)
    };
    let mut after = Vec::new();
    for (builder, graded, plain_one) in [
        (windows, window_graded, window_plain),
        (glows, &skin.glow, &mats.glow),
    ] {
        if builder.is_empty() {
            continue;
        }
        let wears = match graded {
            Some(m) => Wears::Graded(m.clone()),
            None => Wears::Plain(plain_one.clone()),
        };
        after.push(piece(builder, wears, PieceRole::Solid));
    }
    if !rug_shadows.is_empty() {
        after.push(piece(
            rug_shadows,
            Wears::Plain(mats.rug_shade.clone()),
            PieceRole::Solid,
        ));
    }
    let card = match card {
        Glimpse::Painting {
            painter,
            room,
            shows,
            ..
        } => Glimpse::Painting {
            painter,
            shape: card_shape,
            room,
            shows,
        },
        other => other,
    };
    let window = match (window_material, window.is_empty()) {
        (Some(m), false) => Some(piece(window, Wears::Graded(m), PieceRole::NoShadow)),
        _ => None,
    };
    let door = door.filter(|_| window.is_some());
    // WebGL2 shades a dozen lights at most, the hand torch aside.
    debug_assert!(fixtures.len() <= 12, "{} lights placed", fixtures.len());
    Plan {
        floor: (game.run_seed, game.depth),
        told,
        made_for: game.floor.clone(),
        place,
        props: props_plan,
        bays,
        ground,
        furnished,
        fixtures,
        dream,
        cells,
        before,
        card,
        after,
        window,
        door,
        afterglow_lumens,
        afterglow,
        // A window set back in its reveal wears no halo: the cold light
        // on its reveal is its glow.
        halos: skin.window.is_none(),
        lamps,
        niche_flames,
        stubs,
        votives,
        votive_torches,
    }
}

impl Plan {
    /// One step of making the level ahead: some of its glimpse painted,
    /// or its glimpse's material made, or a mesh or two made. True once
    /// all is made.
    pub(crate) fn step(&mut self, make: &mut LevelMaking) -> bool {
        self.work(make, TEXELS_A_STEP, MESHES_A_STEP)
    }

    /// Make whatever is left at once.
    pub(crate) fn finish(&mut self, make: &mut LevelMaking) {
        while !self.work(make, usize::MAX, usize::MAX) {}
    }

    /// What stands on it (its props' orders).
    /// The heights of its ground (as [`GroundHeights`] holds them once it
    /// is the level in view).
    pub(crate) fn ground(&self) -> &GroundHeights {
        &self.ground
    }

    pub(crate) fn orders(&self) -> &[crate::prop_view::Order] {
        &self.furnished
    }

    /// How many lights it burns: its rig's, and a dream room's own.
    pub(crate) fn lights(&self) -> usize {
        self.fixtures.len() + self.dream.as_ref().map_or(0, |d| d.glows.len())
    }

    /// Whether it is all made.
    pub(crate) fn made(&self) -> bool {
        !matches!(self.card, Glimpse::Painting { .. })
            && self
                .before
                .iter()
                .chain(&self.after)
                .chain(&self.window)
                .all(|p| matches!(p.shape, Shape::Made(_)))
    }

    fn work(&mut self, make: &mut LevelMaking, texels: usize, meshes: usize) -> bool {
        if let Glimpse::Painting { painter, .. } = &mut self.card {
            if !painter.step(texels) {
                return false;
            }
            let Glimpse::Painting {
                painter,
                shape,
                room,
                shows,
            } = std::mem::replace(&mut self.card, Glimpse::None)
            else {
                unreachable!()
            };
            let image = make.images.add(card_image(painter.finish()));
            // A dream's, in the room's light and its look; else in this
            // place's fog alone.
            let at = middle_of(&shape);
            let (wears, role) = match room {
                Some(theme) => (
                    Wears::Graded(make.room_cards.add(dreamscape::room_picture(theme, image))),
                    PieceRole::Room { at },
                ),
                None => {
                    let (near, far) = shows;
                    (
                        Wears::Plain(make.plain.add(card_material(image))),
                        PieceRole::Threshold { at, near, far },
                    )
                }
            };
            self.card = Glimpse::Done(Piece {
                shape: Shape::Built(shape),
                wears,
                role,
            });
            if texels != usize::MAX {
                return false;
            }
        }
        let card = match &mut self.card {
            Glimpse::Done(piece) => Some(piece),
            _ => None,
        };
        let mut left = meshes;
        for piece in self
            .before
            .iter_mut()
            .chain(card)
            .chain(self.after.iter_mut())
            .chain(self.window.as_mut())
        {
            if left == 0 {
                return false;
            }
            if let Shape::Built(builder) = &mut piece.shape {
                let mesh = std::mem::take(builder).into_mesh();
                piece.shape = Shape::Made(make.meshes.add(mesh));
                left -= 1;
            }
        }
        true
    }
}

/// Spawn one piece of a level, made (`Plan::finish`). [shadows] Its stone
/// casts shadows only where `stone_casts` (`shadows::stone_casts`).
fn spawn_piece(
    parent: &mut ChildSpawnerCommands,
    piece: &Piece,
    stone_casts: bool,
) -> Option<Entity> {
    let Shape::Made(mesh) = &piece.shape else {
        debug_assert!(false, "a piece spawned unmade");
        return None;
    };
    let mesh = Mesh3d(mesh.clone());
    let mut entity = match &piece.wears {
        Wears::Graded(m) => parent.spawn((mesh, MeshMaterial3d(m.clone()))),
        Wears::Plain(m) => parent.spawn((mesh, MeshMaterial3d(m.clone()))),
    };
    match piece.role {
        PieceRole::Solid if stone_casts => {}
        PieceRole::Solid | PieceRole::NoShadow => {
            entity.insert(bevy::light::NotShadowCaster);
        }
        PieceRole::Threshold { at, near, far } => {
            entity.insert((
                bevy::light::NotShadowCaster,
                lighting::ThresholdCard { at, near, far },
            ));
        }
        PieceRole::Room { at } => {
            entity.insert((bevy::light::NotShadowCaster, RoomCard { at }));
        }
    }
    Some(entity.id())
}

/// The afterglow of the place come from, in the sealed arch you arrive
/// through: its colour, its light at full strength, how far it reaches,
/// where it burns and which way it shines; and whether it cools as the
/// area clears ([`arch::Afterglow`]), or holds as it first burns (the next
/// area seen through the arch, `beyond.rs`, before you are through).
pub(crate) struct Glow {
    color: LinearRgba,
    lumens: f32,
    range: f32,
    at: Vec3,
    ahead: Vec3,
    cools: bool,
}

/// What spawning an area made: its glimpse, and the window across its way
/// on (hidden until the next area is seen through it, `beyond.rs`).
#[derive(Default, Clone, Copy, Debug)]
pub(crate) struct Spawned {
    pub card: Option<Entity>,
    pub window: Option<Entity>,
}

impl Plan {
    /// The afterglow of `from` in this level's arrival arch, on `floor`.
    pub(crate) fn glow(
        &self,
        from: zrpg_core::dungeon::Whereabouts,
        floor: &Floor,
        cools: bool,
    ) -> Option<Glow> {
        let (at, ahead) = self.afterglow?;
        Some(Glow {
            color: arch::way_light(from),
            lumens: self.afterglow_lumens * AFTERGLOW_SHARE,
            range: reach_ahead(&floor.map, floor.start, at, ahead),
            at,
            ahead,
            cools,
        })
    }

    /// Spawn under `parent` all of the level, made (`Plan::finish`): its
    /// dream room or ruins, its pieces, its glimpse, the afterglow it is
    /// given, its fixtures and small flames. As the level (`live`), with
    /// the air breathing through its arch and the window across its way
    /// on (hidden); else (the next area seen through the arch,
    /// `beyond.rs`) without either.
    pub(crate) fn spawn_area(
        &self,
        parent: &mut ChildSpawnerCommands,
        torch_assets: &TorchAssets,
        ruins_assets: &RuinsAssets,
        plain: &mut Assets<StandardMaterial>,
        glow: Option<Glow>,
        live: bool,
    ) -> Spawned {
        let mut spawned = Spawned::default();
        match (&self.place, &self.dream) {
            (Place::Ruins, _) => ruins::spawn(parent, ruins_assets),
            (Place::Dream(_), Some(built)) => dreamscape::spawn(parent, built, torch_assets, plain),
            _ => {}
        }
        // [shadows] The level's stone casts only under a sun, or with real
        // shadows off.
        let stone_casts = crate::shadows::stone_casts(self.place == Place::Ruins);
        for piece in &self.before {
            spawn_piece(parent, piece, stone_casts);
        }
        // The glimpse: a view on, with nothing burning on it.
        if let Glimpse::Done(piece) = &self.card {
            spawned.card = spawn_piece(parent, piece, stone_casts);
        }
        if let Some(glow) = glow {
            let c = glow.color;
            let mut light = parent.spawn((
                SpotLight {
                    color: Color::linear_rgb(c.red, c.green, c.blue),
                    intensity: glow.lumens * arch::afterglow_strength(0.0),
                    range: glow.range,
                    radius: 0.1,
                    shadow_maps_enabled: false,
                    inner_angle: AFTERGLOW_CONE * 0.5,
                    outer_angle: AFTERGLOW_CONE,
                    ..default()
                },
                Transform::from_translation(glow.at).looking_to(glow.ahead, Vec3::Y),
            ));
            if glow.cools {
                light.insert(arch::Afterglow {
                    since: 0.0,
                    lumens: glow.lumens,
                });
            }
        }
        if live {
            // The air breathing through the way on's arch.
            let (stairs, dir) = (self.made_for.stairs, self.made_for.stairs_dir);
            parent.spawn((
                arch::ArchAir,
                Transform::from_translation(
                    cell_center(stairs) + grid_dir(dir) * 0.5 + Vec3::Y * 0.4,
                ),
            ));
        }
        for piece in &self.after {
            spawn_piece(parent, piece, stone_casts);
        }
        if live && let Some(piece) = &self.window {
            spawned.window = spawn_piece(parent, piece, stone_casts);
        }
        for (i, fixture) in self.fixtures.iter().enumerate() {
            let halo = self.halos || fixture.kind != Kind::ColdWindow;
            lighting::spawn_fixture(parent, torch_assets, plain, fixture, i as f32 * 2.3, halo);
        }
        // The small flames with no light of their own, and the candelabra
        // that burn so.
        let mut small = |feet: &[Vec3], kind| {
            lighting::spawn_small_flames(parent, torch_assets, plain, feet, kind);
        };
        small(&self.lamps, lighting::Small::Lamp);
        small(&self.niche_flames, lighting::Small::NicheStub);
        small(&self.stubs, lighting::Small::ShelfStub);
        lighting::spawn_votives(
            parent,
            torch_assets,
            plain,
            &self.votives,
            self.votive_torches,
        );
        spawned
    }
}

impl Plan {
    /// Spawn under `parent` all the level, made, will draw, as it will
    /// draw it (its pieces, its dream room or ruins, its fixtures' flames
    /// and halos, its small flames), for warming the pipelines it needs
    /// ahead of the step through (`ahead.rs`). Its pieces keep only what
    /// sets their pipelines apart (their meshes, their materials, whether
    /// they cast shadows); the lights the fixtures spawn are for `ahead`
    /// to strip at once.
    pub(crate) fn spawn_drawn(
        &self,
        parent: &mut ChildSpawnerCommands,
        torch_assets: &TorchAssets,
        ruins_assets: &RuinsAssets,
        plain: &mut Assets<StandardMaterial>,
    ) {
        match (&self.place, &self.dream) {
            (Place::Ruins, _) => ruins::spawn(parent, ruins_assets),
            (Place::Dream(_), Some(built)) => dreamscape::spawn(parent, built, torch_assets, plain),
            _ => {}
        }
        let card = match &self.card {
            Glimpse::Done(piece) => Some(piece),
            _ => None,
        };
        for piece in self
            .before
            .iter()
            .chain(card)
            .chain(&self.after)
            .chain(&self.window)
        {
            let Shape::Made(mesh) = &piece.shape else {
                continue;
            };
            let mesh = Mesh3d(mesh.clone());
            let mut entity = match &piece.wears {
                Wears::Graded(m) => parent.spawn((mesh, MeshMaterial3d(m.clone()))),
                Wears::Plain(m) => parent.spawn((mesh, MeshMaterial3d(m.clone()))),
            };
            // [shadows] As `spawn_piece` has it.
            if piece.role != PieceRole::Solid
                || !crate::shadows::stone_casts(self.place == Place::Ruins)
            {
                entity.insert(bevy::light::NotShadowCaster);
            }
        }
        for (i, fixture) in self.fixtures.iter().enumerate() {
            let halo = self.halos || fixture.kind != Kind::ColdWindow;
            lighting::spawn_fixture(parent, torch_assets, plain, fixture, i as f32 * 2.3, halo);
        }
        let mut small = |feet: &[Vec3], kind| {
            lighting::spawn_small_flames(parent, torch_assets, plain, feet, kind);
        };
        small(&self.lamps, lighting::Small::Lamp);
        small(&self.niche_flames, lighting::Small::NicheStub);
        small(&self.stubs, lighting::Small::ShelfStub);
        lighting::spawn_votives(
            parent,
            torch_assets,
            plain,
            &self.votives,
            self.votive_torches,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn rebuild_level(
    mut commands: Commands,
    run: Res<Run>,
    told: Option<Res<arch::ArchLeadsTo>>,
    roots: Query<(Entity, &LevelRoot)>,
    torch_assets: Res<TorchAssets>,
    mut make: LevelMaking,
    mut ground: ResMut<GroundHeights>,
    mut orders: ResMut<Orders>,
    mut ahead: Option<ResMut<crate::ahead::Ahead>>,
    mut built_for: Local<Option<arch::ArchLeadsTo>>,
    mut arrived: Option<ResMut<arch::Arrived>>,
    mut doorway: ResMut<crate::beyond::Doorway>,
    mut retire: Option<ResMut<crate::beyond::Beyond>>,
) {
    let _span = crate::spans::span("level:rebuild_level");
    let told = told.map(|t| *t).unwrap_or_default();
    let current = roots
        .iter()
        .any(|(_, r)| r.run_seed == run.run_seed && r.depth == run.depth);
    // A tool saying where the arch leads, changed on the same floor, builds
    // it again (its glimpse and light change).
    if current && *built_for == Some(told) {
        return;
    }
    *built_for = Some(told);
    // The level left behind goes from view at once, and is taken down a
    // few pieces a frame (`beyond.rs`).
    crate::spans::flush_begin(&mut commands, "flush:level despawn");
    for (entity, _) in &roots {
        match retire.as_mut() {
            Some(beyond) => {
                commands
                    .entity(entity)
                    .remove::<LevelRoot>()
                    .insert(Visibility::Hidden);
                beyond.let_go(entity);
            }
            None => commands.entity(entity).despawn(),
        }
    }
    crate::spans::flush_end(&mut commands, "flush:level despawn");
    crate::spans::flush_begin(&mut commands, "flush:level spawn");
    let floor_id = (run.run_seed, run.depth);
    // Made ahead (`ahead.rs`): what was not yet made is made now; else it
    // is all made now.
    let made = ahead
        .as_mut()
        .and_then(|a| a.take_level(floor_id, told, &run.floor));
    let mut plan = match made {
        Some(plan) => plan,
        None => plan_level(&run, told, &mut make),
    };
    {
        let _span = crate::spans::span("level:finish");
        let left = usize::from(!plan.made());
        plan.finish(&mut make);
        if let Some(a) = ahead.as_mut() {
            a.note_swap_work(left);
        }
    }
    let _spawning = crate::spans::span("level:spawn");
    commands.insert_resource(plan.props.take().unwrap_or_default());
    commands.insert_resource(std::mem::take(&mut plan.bays));
    *ground = std::mem::take(&mut plan.ground);
    commands.insert_resource(rig::FloorRig(plan.fixtures.clone()));
    if orders.0 != plan.furnished {
        orders.0 = std::mem::take(&mut plan.furnished);
    }
    // A patchwork tells the thresholds which room every cell is in.
    match plan.cells.take() {
        Some(cells) => commands.insert_resource(cells),
        None => commands.remove_resource::<dreamscape::DreamCells>(),
    }
    // Came through an arch (not a resume, a restart or a tool's floor): the
    // light of the place you came from lingers a beat round the sealed arch
    // behind you.
    let came_through = arrived.as_ref().is_some_and(|a| a.came_through(floor_id));
    // The floor before this one: before the one a tool's arch leads from,
    // where a tool says.
    let (from_seed, from_n) = told
        .0
        .map_or((run.run_seed, run.depth.saturating_sub(1)), |(s, n)| {
            (s, n.saturating_sub(2))
        });
    let came_from = (came_through && from_n >= 1)
        .then(|| zrpg_core::dungeon::whereabouts(from_seed, from_n, &run.params))
        .flatten();
    if let Some(a) = arrived.as_mut() {
        a.built = Some(floor_id);
    }
    let glow = came_from.and_then(|from| plan.glow(from, &run.floor, true));
    let LevelMaking {
        ruins_assets,
        plain,
        ..
    } = &mut make;
    let mut spawned = Spawned::default();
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
            spawned = plan.spawn_area(parent, &torch_assets, ruins_assets, plain, glow, true);
        });
    // The window across the way on stands hidden until the next area is
    // seen through it (`beyond.rs`).
    if let Some(window) = spawned.window {
        commands
            .entity(window)
            .insert((Visibility::Hidden, crate::beyond::ArchWindow));
    }
    // ...and the glimpse behind it goes once it is open.
    if let Some(card) = spawned.card {
        commands.entity(card).insert(Visibility::Inherited);
    }
    *doorway = crate::beyond::Doorway {
        floor: Some(floor_id),
        door: plan.door.clone(),
        window: spawned.window,
        card: spawned.card,
    };
    crate::spans::flush_end(&mut commands, "flush:level spawn");
}

/// The middle of what a builder holds.
fn middle_of(quads: &QuadBuilder) -> Vec3 {
    let n = quads.positions.len().max(1) as f32;
    quads.positions.iter().map(|&p| Vec3::from(p)).sum::<Vec3>() / n
}

/// A dream room's glimpse, standing at `at` (its middle, in the world): it
/// takes the room's light as its portal does, from where you stand
/// ([`room_card_light`]).
#[derive(Component)]
struct RoomCard {
    at: Vec3,
}

/// How much of its painted light a dream room's glimpse shows from `d` off:
/// all of it from its way on's cell and nearer (where your torch falls on
/// the portal round it as fully as it ever does, and the glimpse is
/// painted a step under that portal's stone: [`ROOM_CARD`]), falling to
/// [`ROOM_FAR`] of it from down the room, where the portal stands in the
/// room's own light alone (your torch's has fallen off it), a doorway into
/// the dark beyond its lit frame. It never rises past what it shows from
/// the cell: gliding up to it, its value holds, as the portal's own does
/// (a card lit by your torch burned to a pale wash in the last stride).
fn room_card_light(d: f32) -> f32 {
    let t = ((d - ROOM_NEAR) / (ROOM_FAR_OFF - ROOM_NEAR)).clamp(0.0, 1.0);
    1.0 + (ROOM_FAR - 1.0) * t * t * (3.0 - 2.0 * t)
}

/// Keep each dream room's glimpse at [`room_card_light`] from where you
/// stand, in steps (its material changes only now and then as you walk).
fn light_room_cards(
    cams: Query<&GlobalTransform, With<crate::view::PlayerCamera>>,
    cards: Query<(&RoomCard, &MeshMaterial3d<GradedMaterial>)>,
    mut materials: ResMut<Assets<GradedMaterial>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    for (card, material) in &cards {
        let k = (room_card_light(cam.translation().distance(card.at)) * 64.0).round() / 64.0;
        let colour = Color::linear_rgb(k, k, k);
        if materials
            .get(&material.0)
            .is_some_and(|m| m.base.base_color != colour)
            && let Some(mut m) = materials.get_mut(&material.0)
        {
            m.base.base_color = colour;
        }
    }
}

/// A dream room's way on stands free in the room, in the room's own light
/// (its fill, its exhibits' pools, your torch), not at the back of a lit
/// passage: its glimpse is painted in that light, under the portal's stone
/// round it and in its colour (where it leads's stone only a slight
/// shift), and shows it as the portal does from where you stand
/// ([`room_card_light`]), so from every distance it sits under the portal's
/// value and in its hue, the next place going on in the light you stand
/// in, never a slab glowing in where it leads's colour. The paint of
/// the structure its portal is built of, and the room's pool theme; `None`
/// but in a patchwork dream's gate (the sanctum's ring burns with where it
/// leads's light).
#[cfg(test)]
fn room_stone(floor: &Floor, lead: &arch::Lead) -> Option<(glimpse::Paint, usize)> {
    steps::now(room_stone_steps(floor, lead))
}

/// The room a dream's portal stands in, if the glimpse is of one: its
/// structure's picture and its pool theme.
fn room_structure(floor: &Floor, lead: &arch::Lead) -> Option<(&'static [u8], usize)> {
    let Place::Dream(id) = floor.place else {
        return None;
    };
    if id == zrpg_core::dream::SANCTUM || lead.reach >= arch::REACH_PASSAGE {
        return None;
    }
    Some(dreamscape::room_structure(id, floor.stairs))
}

/// [`room_stone`], a stretch of its picture a step (`steps.rs`).
async fn room_stone_steps(floor: &Floor, lead: &arch::Lead) -> Option<(glimpse::Paint, usize)> {
    let (png, theme) = room_structure(floor, lead)?;
    Some((glimpse::Paint::of_steps(png, 1.0).await, theme))
}

/// How far down its mips a glimpse is ever drawn: its light's shape, its
/// lit turn and its dark, still stand at that size. Drawn from its last
/// mips, seen from down a room or a line, it was one flat colour, a panel
/// in its doorway.
const CARD_LOD_MOST: f32 = 2.0;

/// The glimpse's picture, with the kits' mips and sampler, drawn from no
/// further down its mips than [`CARD_LOD_MOST`].
fn card_image(painted: Image) -> Image {
    let mut image = textures::kit_image_of(painted, false);
    if let bevy::image::ImageSampler::Descriptor(d) = &mut image.sampler {
        d.lod_max_clamp = CARD_LOD_MOST;
    }
    image
}

/// The glimpse's material: its light baked in (`glimpse.rs`), so it is
/// drawn unlit, and it takes only this place's fog, as the light coming
/// through the arch would. No light of the scene falls on it, so it keeps
/// its value at every distance (a card lit by the passage's light fell to
/// half its passage's value from down the line).
fn card_material(image: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(image),
        unlit: true,
        fog_enabled: true,
        ..default()
    }
}

/// The afterglow of the place you came from burns this share of this
/// place's arch light (or a dream's middle light), or these lumens where
/// there is neither; it shines out of its arch, this far off its axis at
/// most (radians), so nothing behind the arch's wall takes it; and it
/// reaches this far, where it would not leak.
const AFTERGLOW_SHARE: f32 = 6.0;
const AFTERGLOW_LUMENS: f32 = 2_700.0;
const AFTERGLOW_CONE: f32 = 1.35;
const AFTERGLOW_RANGE: f32 = 2.6;

/// How far a light at `at` shining `ahead` (out of a wall, toward `cell`)
/// may reach: short of every walkable cell before the wall that `cell`
/// cannot see (behind the wall, it does not shine).
fn reach_ahead(map: &Map, cell: GridPos, at: Vec3, ahead: Vec3) -> f32 {
    let r = AFTERGLOW_RANGE.ceil() as i32 + 1;
    let mut reach = AFTERGLOW_RANGE;
    for dy in -r..=r {
        for dx in -r..=r {
            let c = GridPos::new(cell.x + dx, cell.y + dy);
            let before = (cell_center(c) - at).dot(ahead) > 0.0;
            if before && map.is_walkable(c) && !map.in_sight(cell, c) {
                reach = reach.min(rig::distance_to_cell(at, c));
            }
        }
    }
    reach
}
/// The ruins' gate stands with its back this far in from the way on's far
/// edge (against the dais); a dream's portal is centred on the closed edge.
const RUINS_GATE_BACK: f32 = 0.0;
const DREAM_GATE_BACK: f32 = 0.0;
/// The slab the kits left out of a dream's or the ruins' way on, at the
/// height of the floor round it.
const DREAM_SLAB: f32 = 0.0;
const RUINS_SLAB: f32 = 0.0;

/// A slab of floor over the way on's cell (the kits left it out), `y` up.
fn slab(floor: &Floor, y: f32) -> QuadBuilder {
    let mut b = QuadBuilder::default();
    let (x0, z0) = (floor.stairs.x as f32, floor.stairs.y as f32);
    b.quad_shaded(
        [
            Vec3::new(x0, y, z0 + 1.0),
            Vec3::new(x0 + 1.0, y, z0 + 1.0),
            Vec3::new(x0 + 1.0, y, z0),
            Vec3::new(x0, y, z0),
        ],
        [
            [x0, z0 + 1.0],
            [x0 + 1.0, z0 + 1.0],
            [x0 + 1.0, z0],
            [x0, z0],
        ],
        [0.85; 4],
    );
    b
}

/// A free-standing way on (the ruins' gate, a dream's portal): `o`'s gate
/// across the way on's far edge, `back` in from it, with its glimpse in
/// its opening; returns its members and the slab under it.
fn standing_way(
    geo: &mut LevelGeometry,
    floor: &Floor,
    (o, style): &(ways::Opening, depth::WayStyle),
    back: f32,
) -> (QuadBuilder, QuadBuilder) {
    let (f, r) = (
        grid_dir(floor.stairs_dir),
        grid_dir(floor.stairs_dir.right()),
    );
    let plane = ways::Plane {
        mid: cell_center(floor.stairs) + f * (0.5 - back - ways::GATE_DEPTH * 0.5),
        f,
        r,
    };
    let mut members = QuadBuilder::default();
    ways::add_standing(&mut members, &plane, o, style);
    ways::add_card(
        &mut geo.card,
        &plane,
        &o.outline(),
        0.0,
        ways::card_square(o),
    );
    geo.open_door(&plane, &o.outline(), ways::card_square(o));
    let y = if floor.place == Place::Ruins {
        RUINS_SLAB
    } else {
        DREAM_SLAB
    };
    (members, slab(floor, y))
}

/// The next place's paint (wall, ground, ceiling), its haze's colour and
/// thickness, and whether its far ends glow (a dream's), for its glimpse.
type GlimpsePaints = (
    glimpse::Paint,
    glimpse::Paint,
    glimpse::Paint,
    Vec3,
    f32,
    bool,
);

#[cfg(test)]
fn glimpse_paints(next: zrpg_core::dungeon::Whereabouts) -> GlimpsePaints {
    steps::now(glimpse_paints_steps(next))
}

/// A picture decoded for a glimpse, then a pause (`steps.rs`).
async fn paint_step(png: &'static [u8], gain: f32) -> glimpse::Paint {
    let paint = glimpse::Paint::of_steps(png, gain).await;
    steps::pause().await;
    paint
}

/// [`glimpse_paints`], a picture a step.
async fn glimpse_paints_steps(next: zrpg_core::dungeon::Whereabouts) -> GlimpsePaints {
    use zrpg_core::dungeon::Whereabouts;
    let paint = paint_step;
    match next {
        Whereabouts {
            place: Place::Dungeon,
            theme: Some(theme),
        } => {
            let kit = &KITS[theme as usize];
            let look = Look::stage(theme);
            let fog = look.fog_color().to_srgba();
            (
                paint(kit.textures[0], wall_gain(theme)).await,
                paint(kit.textures[1], ground_gain(theme)).await,
                paint(kit.ceiling.unwrap_or(kit.textures[2]), 0.8).await,
                Vec3::new(fog.red, fog.green, fog.blue),
                0.32,
                false,
            )
        }
        Whereabouts {
            place: Place::Dream(id),
            ..
        } => {
            let t = dreamscape::start_theme(id);
            let theme = &crate::dream_pool::THEMES[t];
            (
                paint(theme.textures[0], 1.0).await,
                paint(theme.textures[1], 1.0).await,
                paint(theme.textures[2], 1.0).await,
                Vec3::from(theme.fog),
                0.22,
                true,
            )
        }
        _ => {
            let fog = Look::DUNGEON.fog_color().to_srgba();
            (
                paint(env::WALLS[0].color, 1.0).await,
                paint(env::FLOORS[0].color, 1.0).await,
                paint(env::CEILING.color, 0.6).await,
                Vec3::new(fog.red, fog.green, fog.blue),
                0.3,
                false,
            )
        }
    }
}

/// The colour a glimpse is lit in (linear, largest channel 1): the colour
/// you will cross through to where it leads, a stage's field (its light
/// story's hue), or a dream's own wash.
fn glimpse_light(next: zrpg_core::dungeon::Whereabouts) -> Vec3 {
    let c = match next.place {
        Place::Dream(_) => arch::way_light(next),
        _ => arch::field(next).to_linear(),
    };
    let c = Vec3::new(c.red, c.green, c.blue);
    c / c.max_element().max(1e-6)
}

/// A passage's glimpse: its colour (sRGB, largest channel 1), this place's
/// stone's under the way on's light, and how light it is painted through
/// its opening ([`card_value`]).
#[cfg(test)]
fn passage_card(
    here: zrpg_core::dungeon::Whereabouts,
    next: zrpg_core::dungeon::Whereabouts,
    grand: bool,
) -> (Vec3, f32) {
    steps::now(passage_card_steps(here, next, grand))
}

/// [`passage_card`], a picture a step.
async fn passage_card_steps(
    here: zrpg_core::dungeon::Whereabouts,
    next: zrpg_core::dungeon::Whereabouts,
    grand: bool,
) -> (Vec3, f32) {
    let stone = glimpse_paints_steps(here).await.0;
    let w = arch::way_light(next);
    let c = stone.colour.map(textures::srgb_to_linear) * Vec3::new(w.red, w.green, w.blue);
    // Painted as the card's texels are, in sRGB.
    let c = (c / c.max_element().max(1e-6)).map(textures::linear_to_srgb);
    let value = match here.theme {
        Some(theme) => card_value(theme, grand),
        None => stone_value(&stone) * CARD_LIFT,
    };
    (c, value)
}

/// How light each stage's passage is round its arch's opening, on screen
/// (the mean HSV value of a ring round the opening, a third of its width
/// wide), from the cell before the arch and from as far down its line as
/// the far view stands; and how far off that view's card is, as the fog
/// takes it (its value from there against its value from near, through
/// [`card_seen`]). Measured on the lookbook's arch views (seed 5, 960 by
/// 720); the card lights nothing, so the ring holds whatever the card is.
/// By `Theme`.
const ARCH_SEEN: [(f32, f32, f32); 6] = [
    (0.235, 0.240, 4.0),
    (0.187, 0.151, 5.0),
    (0.163, 0.206, 4.7),
    (0.221, 0.168, 6.1),
    (0.188, 0.250, 2.6),
    (0.183, 0.132, 5.2),
];
/// How light a stage's card is shown against what [`ARCH_SEEN`] and
/// [`CARD_LIFT`] ask, from near and from far ([`card_shows`]): all of it
/// but where, measured on screen, a card seen at that stood out of its
/// place. The crypt's from its arch: its round arch shows the card large,
/// and seen at its passage's value it was a pale panel a step and more
/// over the passage round it (its card is painted for its far view, and
/// the passage's walls in it run dark into its lit turn). The fallen
/// keep's from down its line: its lit turn stood out of the dim olive
/// room round it as a lighter, greener panel. By `Theme`.
const CARD_UNDER: [(f32, f32); 6] = [
    (0.88, 1.0),
    (1.0, 1.0),
    (1.0, 1.0),
    (1.0, 1.0),
    (1.0, 1.0),
    (1.0, 0.85),
];
/// A grand arch (into a dream) is this much lighter round its opening,
/// seen from the cell before its own (a cell further off).
const GRAND_SEEN: f32 = 1.28;
/// How far the card stands from the eye in the cell before the arch.
const NEAR_VIEW: f32 = 0.5 + crate::view::EYE_BACK + ways::PASSAGE;

/// How light a card painted `value` (sRGB, a grey) is on screen from `d`
/// away in `theme`'s stage: drawn unlit ([`card_material`]), so only the
/// stage's fog falls on it, then the camera's tonemapping (Reinhard, on
/// luminance).
fn card_seen(theme: Theme, value: f32, d: f32) -> f32 {
    let look = Look::stage(theme);
    let haze = match look.fog {
        bevy::pbr::FogFalloff::ExponentialSquared { density } => {
            1.0 - (-(density * d).powi(2)).exp()
        }
        bevy::pbr::FogFalloff::Exponential { density } => 1.0 - (-density * d).exp(),
        _ => 0.0,
    };
    let fog = look.fog_color().to_linear().luminance();
    let lin = textures::srgb_to_linear(value) * (1.0 - haze) + fog * haze;
    textures::linear_to_srgb(lin / (1.0 + lin))
}

/// How light a stage's card is painted through its opening: as light as
/// its passage round it is seen, a step under ([`CARD_LIFT`]), from near
/// and from far, whichever asks more; the fog (all that falls on it) takes
/// its toll from far. So from down the line it is never the dark slab a
/// card lit by the passage's own light was, and from its arch never a lamp.
fn card_value(theme: Theme, grand: bool) -> f32 {
    let (near, far, _) = card_wants(theme, grand);
    near.max(far)
}

/// The values a stage's card would be painted to be seen as light as its
/// passage round it (a step under) from near and from its far view (the same
/// for a grand arch's, seen only from near), and how far off that far view
/// stands.
fn card_wants(theme: Theme, grand: bool) -> (f32, f32, f32) {
    card_wants_lifted(theme, grand, (1.0, 1.0))
}

/// The same, the card seen `under` (near, far) of that (none for a grand
/// arch's).
fn card_wants_lifted(theme: Theme, grand: bool, under: (f32, f32)) -> (f32, f32, f32) {
    let want = |seen: f32, d: f32| {
        // The value that is seen as `seen` from `d` (it rises with value).
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..24 {
            let mid = (lo + hi) * 0.5;
            if card_seen(theme, mid, d) < seen {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        hi
    };
    let (near, far, far_view) = ARCH_SEEN[theme as usize];
    if grand {
        let v = want(near * GRAND_SEEN * CARD_LIFT, NEAR_VIEW + 1.0);
        return (v, v, far_view);
    }
    (
        want(near * CARD_LIFT * under.0, NEAR_VIEW),
        want(far * CARD_LIFT * under.1, far_view),
        far_view,
    )
}

/// How much of its painted light a stage passage's glimpse shows from near
/// (its arch's cell) and from its far view, as (distance, share) each:
/// painted for whichever of the two asks more ([`card_value`]), it shows
/// from each only what that view asks, so from both it is seen as light as
/// its passage round it, a step under, or as much under it as
/// [`CARD_UNDER`] sets (painted for its far view, the crypt's stood a step
/// and more over its passage from its arch: a pale lit panel). Any other
/// glimpse shows all of it from everywhere.
fn card_shows(lead: &arch::Lead) -> ((f32, f32), (f32, f32)) {
    let all = ((NEAR_VIEW, 1.0), (NEAR_VIEW + 1.0, 1.0));
    let Some(theme) = lead
        .here
        .theme
        .filter(|_| lead.reach >= arch::REACH_PASSAGE)
    else {
        return all;
    };
    let painted = textures::srgb_to_linear(card_value(theme, lead.grand));
    let under = if lead.grand {
        (1.0, 1.0)
    } else {
        CARD_UNDER[theme as usize]
    };
    let (near, far, far_view) = card_wants_lifted(theme, lead.grand, under);
    let share = |v: f32| textures::srgb_to_linear(v) / painted.max(1e-6);
    ((NEAR_VIEW, share(near)), (far_view, share(far)))
}

/// How light a stone's paint is: the mean of its texels' largest channel,
/// its gain taken in.
fn stone_value(stone: &glimpse::Paint) -> f32 {
    stone
        .texels
        .iter()
        .map(|c| Vec3::from(*c).max_element())
        .sum::<f32>()
        / stone.texels.len().max(1) as f32
        * stone.gain
}

/// The colour a glimpse is painted in (sRGB, largest channel 1), how light
/// through its opening, and whether the room it stands in lights it. At the
/// back of a passage, the card is in the colour of this place's stone under
/// the way on's light (where it leads's), as light as the passage round it
/// is seen, a step under. A gate standing free shows the next place's
/// stone under its light, in where it leads's colour (`glimpse.rs`); a
/// dream room's, the stone of the portal round it,
/// under it ([`room_stone`]: the room's light baked in).
#[cfg(test)]
fn card_light(floor: &Floor, lead: &arch::Lead) -> (Vec3, f32, bool) {
    steps::now(card_light_steps(floor, lead))
}

/// [`card_light`], a picture a step (`steps.rs`).
async fn card_light_steps(floor: &Floor, lead: &arch::Lead) -> (Vec3, f32, bool) {
    let stone = room_stone_steps(floor, lead).await;
    steps::pause().await;
    match stone {
        Some((stone, _)) => (
            stone.colour / stone.colour.max_element().max(1e-6),
            stone_value(&stone) * ROOM_CARD,
            true,
        ),
        None if lead.reach >= arch::REACH_PASSAGE => {
            let (light, value) = passage_card_steps(lead.here, lead.next, lead.grand).await;
            (light, value, false)
        }
        None => (glimpse_light(lead.next), GATE_CARD, false),
    }
}

/// What the way on's glimpse shows: where it leads's paint, haze and light,
/// and the line you will look down when you arrive there.
async fn glimpse_scene_steps(
    run: &Game,
    lead: &arch::Lead,
    told: Option<(u64, u32)>,
) -> glimpse::Scene {
    let (seed, n) = told.unwrap_or((run.run_seed, run.depth + 1));
    // The area after it, made ahead as it is (`Game::prepare_ahead`), or
    // made now.
    let next = match run.made_ahead(n).filter(|_| seed == run.run_seed) {
        Some(made) => made.clone(),
        None => Floor::for_depth(seed, n.max(1), &run.params),
    };
    let (len, end) = {
        let (mut p, mut k) = (next.start, 0u8);
        while k < 5 && next.map.can_step(p, next.start_facing) {
            p = p + next.start_facing;
            k += 1;
        }
        (k.max(1), p)
    };
    let (wall, ground, ceiling, fog, haze, glows) = glimpse_paints_steps(lead.next).await;
    // Where you stand looking in: before a pocket's arch, from the cell
    // before it; before a gate, from the cell before the way on.
    let (half, height, back, eye) = if lead.reach >= arch::REACH_PASSAGE {
        let o = ways::opening(
            &depth::way_style(lead.here.theme),
            lead.grand,
            0,
            run.floor.stairs,
        );
        (
            o.half,
            o.passage_height(),
            1.5 + crate::view::EYE_BACK + ways::PASSAGE,
            0.5,
        )
    } else {
        (0.32, 1.25, 1.5 + crate::view::EYE_BACK, 0.75)
    };
    let card = (half.max(height * 0.5) + 0.02, height * 0.5);
    let passage = lead.reach >= arch::REACH_PASSAGE;
    let (light, value, room) = card_light_steps(&run.floor, lead).await;
    let lit = passage || room;
    glimpse::Scene {
        wall,
        ground,
        ceiling,
        fog,
        haze,
        light,
        len,
        half,
        height,
        eye,
        back,
        card,
        glows,
        value,
        lit,
        room,
        px: if passage {
            glimpse::PX
        } else if room {
            glimpse::ROOM_PX
        } else {
            glimpse::GATE_PX
        },
        vault: passage && depth::way_style(lead.here.theme).form == depth::WayForm::Round,
        // The passage turns, and its light stands, on the side where that
        // place opens out at the line's end (rolled, where it opens both
        // ways or neither).
        side: {
            let open = |d: Facing| next.map.is_walkable(end + d);
            let (right, left) = (
                open(next.start_facing.right()),
                open(next.start_facing.left()),
            );
            if right != left {
                if right { 1.0 } else { -1.0 }
            } else if mix64(seed ^ u64::from(n)) & 1 == 0 {
                1.0
            } else {
                -1.0
            }
        },
    }
}

/// A passage's glimpse is as light as what is seen round it, this much of
/// it (a passage out of a stage: [`card_value`]; else its stone): a step
/// under, as the passage's walls before it lie in less of the arch's light
/// than the ring round its opening (seen a little over that ring, its
/// lit middle and the dark at its edges lifted together, it stood out of
/// its passage as a lit panel). A gate's, standing free, this light.
const CARD_LIFT: f32 = 0.85;
const GATE_CARD: f32 = 0.3;
/// A dream's glimpse is painted this light against the paint of the stone
/// of the portal round it, the room's light (and your torch's, from its way
/// on's cell) baked in: seen from that cell, a little under the portal as
/// your torch and the room's light show it. From down the room it shows
/// [`ROOM_FAR`] of that (all of it nearer than [`ROOM_NEAR`], none less
/// from [`ROOM_FAR_OFF`] on: [`room_card_light`]).
const ROOM_CARD: f32 = 0.55;
const ROOM_FAR: f32 = 0.35;
const ROOM_NEAR: f32 = 1.8;
const ROOM_FAR_OFF: f32 = 4.5;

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
    pub(crate) uvs: Vec<[f32; 2]>,
    pub(crate) colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl QuadBuilder {
    pub(crate) fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Take everything `other` holds.
    pub(crate) fn append(&mut self, other: QuadBuilder) {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.tangents.extend(other.tangents);
        self.uvs.extend(other.uvs);
        self.colors.extend(other.colors);
        self.indices
            .extend(other.indices.into_iter().map(|i| i + base));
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
    /// The sills across the arches' openings.
    sills: QuadBuilder,
    /// The glimpse in the way on's arch.
    card: QuadBuilder,
    /// The way on's doorway, and the window across its opening, a hair
    /// before its face (`beyond.rs`): where the next area is seen live,
    /// once it is made.
    door: Option<Door>,
    window: QuadBuilder,
    /// Where the afterglow of the place you came from burns, in the sealed
    /// arch you arrive through.
    afterglow: Option<(Vec3, Vec3)>,
    /// A way on standing free (a floor too small for a pocket): its gate,
    /// in the wall's own stone.
    gate: QuadBuilder,
    /// Baseboards and crown molding.
    trims: QuadBuilder,
    /// The corners of the skirtings and cornices alone, four a quad (the
    /// crypt's dressed members are in `trims` too): for tests.
    #[cfg(test)]
    mouldings: Vec<Vec3>,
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
    /// The wax of the candles on a candle ledge.
    wax: QuadBuilder,
    /// The insides of the recesses a candle stub burns in: the wall's
    /// stone, showing by the candle's light.
    candlelit: QuadBuilder,
    /// Its windows are lancets (`Dressing::lancets`): one picture of
    /// leaded glass each, no mullion quads.
    lancets: bool,
    /// The cold and warm lights at the backs of a stage's recesses
    /// (`depth.rs`); the embers in a fissure are in `vents`.
    glows: QuadBuilder,
    /// Every light on the floor, for `lighting.rs` to kindle.
    fixtures: Vec<Fixture>,
    /// The wicks of the candle stubs left burning in a stage's recesses
    /// (`depth::Glow::Candle`): flames, no lights of their own.
    stubs: Vec<Vec3>,
    /// The flames of the lamps left burning beyond warm grates (their
    /// feet; `depth::Recess::lamp`): flames, no lights of their own.
    lamps: Vec<Vec3>,
    /// The walls a candelabrum burns on with no light of its own
    /// (`depth::Bays::votives`): its flames, and the stone round it baked
    /// with their light...
    votives: Vec<(GridPos, Facing)>,
    /// ...or a torch in a sconce (the fallen keep's).
    votive_torches: bool,
    /// The flames on the candle stubs in a blind arcade's niches (their
    /// feet; `depth::Bays::niche_flames`).
    niche_flames: Vec<Vec3>,
    /// What the dressing put where, for whoever furnishes the floor
    /// (`props.rs`).
    taken: Taken,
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
    // A wall that ends a long view takes the panel (`panels_end_views`),
    // where no torch might hang, wherever along the wall it stands.
    let ends_view = d.panels_end_views > 0 && t >= d.torch && {
        let (cells, lanes) = view_onto(map, p, dir);
        let share = if lanes > 0 {
            END_VIEW_PANEL
        } else {
            ROOM_VIEW_PANEL
        };
        cells >= d.panels_end_views && roll(seed, p, salt + 80) < share
    };
    // A kit's panel needs a whole stretch of wall, and never sits where a
    // torch might hang; the torches stay where they were.
    if ends_view {
        kind = 3;
    } else if d.panels_mid_wall && kind == 3 && (!mid_wall(map, p, dir) || t < d.torch) {
        kind = 0;
    }
    DressedFace {
        kind,
        panel: d.panels_mid_wall && kind == 3,
        torch: (t < d.torch).then_some(t),
    }
}

/// How many open cells in a straight line look at the wall of `p` toward
/// `dir`, `p` among them, and how many of those are passage (rock on both
/// sides): a wall seen down a passage, or through a doorway from the room
/// beyond, ends a view; one across a room is seen from all over it.
fn view_onto(map: &Map, p: GridPos, dir: Facing) -> (i32, i32) {
    let back = dir.back();
    let lane = |q: GridPos| !map.is_walkable(q + dir.left()) && !map.is_walkable(q + dir.right());
    let (mut n, mut lanes) = (1, lane(p) as i32);
    let mut q = p;
    while map.is_walkable(q + back) && map.can_step(q, back) && n < 64 {
        q = q + back;
        n += 1;
        lanes += lane(q) as i32;
    }
    (n, lanes)
}

/// Whether a fixture of the light rig `rig` hangs on the wall of `p` toward
/// `dir`: a carved panel gives way to it, and no vine grows over it.
pub(crate) fn hangs_on(rig: &[Fixture], p: GridPos, dir: Facing) -> bool {
    rig.iter()
        .any(|f| f.cell == p && f.mount == Mount::Wall(dir))
}

/// Whether something of the light rig `rig` stands on the floor of `p`: no
/// panel is set into it, and no fern grows there.
pub(crate) fn stands_on(rig: &[Fixture], p: GridPos) -> bool {
    rig.iter()
        .any(|f| f.cell == p && (f.mount == Mount::Floor || f.kind.stands_on_floor()))
}

/// Whether the dressing carves a panel into the wall of `p` toward `dir`
/// (`stairs_dir`: the way the floor's stairs go down, under an arch that
/// carries none): a kit's panel that no fixture of `rig` hangs on. A stage
/// that `integrates` (`depth::integrates`) sets none on the stairs' cell at
/// all, whose walls frame the way down; the others keep every panel they
/// always had beside the arch.
#[allow(clippy::too_many_arguments)]
pub(crate) fn panel_at(
    map: &Map,
    p: GridPos,
    dir: Facing,
    stairs_dir: Facing,
    seed: u64,
    d: &Dressing,
    rig: &[Fixture],
    integrates: bool,
) -> bool {
    map.is_walkable(p)
        && !map.is_walkable(p + dir)
        && !(map.get(p) == Tile::StairsDown && (integrates || dir == stairs_dir))
        && dress_face(map, p, dir, seed, d).panel
        && !hangs_on(rig, p, dir)
}

/// Whether the dressing may set a panel into the floor of `p`: an open
/// cell (walkable all round, and not the stairs) that nothing of `rig`
/// stands on.
fn inset_at(map: &Map, p: GridPos, seed: u64, d: &Dressing, rig: &[Fixture]) -> bool {
    map.is_walkable(p)
        && map.get(p) != Tile::StairsDown
        && Facing::ALL.into_iter().all(|f| map.is_walkable(p + f))
        && roll(seed, p, 50) < d.inset
        && !stands_on(rig, p)
}

/// The cells the dressing sets a panel into the floor of (`inset_at`), in
/// the order the level is built; where it lays rugs instead
/// (`Dressing::rugs`), they lie well apart: two alike, one behind the
/// other, read as a pattern stamped on the floor.
pub(crate) fn insets(map: &Map, seed: u64, d: &Dressing, rig: &[Fixture]) -> Vec<GridPos> {
    let mut out: Vec<GridPos> = Vec::new();
    for p in map.positions() {
        let apart = !d.rugs || out.iter().all(|q| q.manhattan(p) > RUG_APART);
        if apart && inset_at(map, p, seed, d, rig) {
            out.push(p);
        }
    }
    out
}

/// What the dressing of a stage floor puts where (as `rebuild_level`
/// dresses it), for planning its props without building it on screen.
pub(crate) fn taken(floor: &Floor, seed: u64, theme: Theme, rig: &[Fixture], bays: &Bays) -> Taken {
    LevelGeometry::dress(
        &floor.map,
        &bays.ways,
        seed,
        &Dressing::for_theme(theme),
        Some(rig),
        Some(bays),
        None,
    )
    .taken
}

/// The corners of the trims (skirting and cornice) a stage floor is dressed
/// with, as `rebuild_level` dresses it: for the bays' own tests.
#[cfg(test)]
pub(crate) fn stage_trims(floor: &Floor, seed: u64, rig: &[Fixture], bays: &Bays) -> Vec<Vec3> {
    let theme = bays.theme().expect("a stage floor");
    let geo = LevelGeometry::dress(
        &floor.map,
        &bays.ways,
        seed,
        &Dressing::for_theme(theme),
        Some(rig),
        Some(bays),
        None,
    );
    geo.mouldings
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

/// A candle ring's iron shows by its own candles' light, as its coffer's
/// stone does (`depth::candlelight`): dark iron, this much of its plain
/// shade, and on each face so much of their light (foot, top): the outer
/// flanks of its hoop face away from the flames, but take the ring's own
/// light at their foot from below (it burns under the ring:
/// `rig::at::RING_LIGHT`); its inner flanks face the flames across the
/// ring; its spokes' flanks between; the undersides of all of it are lit
/// from below.
const RING_IRON_SHADE: f32 = 0.25;
const RING_IRON: [f32; 2] = [0.55, 0.28];
const RING_LIT: [f32; 2] = [0.9, 0.6];
const RING_SPOKE: [f32; 2] = [0.5, 0.3];
const RING_UNDER: f32 = 0.75;
/// The top of the hoop, this deep, where its candles' light catches it.
/// No light of the place's falls there (the ring's own burns below it), so
/// it glows as their wax does, this much: a warm line along the dark hoop
/// from whichever side you see it.
const RING_RIM: f32 = 0.006;
const RING_RIM_GLOW: f32 = 0.35;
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
pub(crate) const SHAFT_FOOT: f32 = 0.8;

impl LevelGeometry {
    #[cfg(test)]
    fn build(map: &Map, stairs_dir: Facing, seed: u64) -> Self {
        Self::dress_map(map, stairs_dir, seed, &Dressing::CLASSIC, None, None)
    }

    /// Dress `map` with its way on (its `StairsDown` cell, if any) along
    /// `stairs_dir`, and no arrival arch: for tests that build a map by hand.
    #[cfg(test)]
    fn dress_map(
        map: &Map,
        stairs_dir: Facing,
        seed: u64,
        d: &Dressing,
        rig: Option<&[Fixture]>,
        bays: Option<&Bays>,
    ) -> Self {
        let ways: Vec<Way> = map
            .positions()
            .filter(|&p| map.get(p) == Tile::StairsDown)
            .map(|cell| Way {
                cell,
                dir: stairs_dir,
                exit: true,
                standing: map.is_walkable(cell + stairs_dir),
                grand: false,
            })
            .collect();
        Self::dress(map, &ways, seed, d, rig, bays, Some(LinearRgba::WHITE))
    }

    /// Dress a floor: `d` picks its walls, floors, foliage and panels. Its
    /// lights are its light `rig`'s fixtures on a stage floor; the original
    /// dungeon (no rig) keeps the luckiest of the dressing's torch
    /// candidates, well apart, as it always has. A stage floor also has
    /// its `bays` (`depth.rs`): ribs, pilasters, posts and recesses, and
    /// its floor, ceiling and walls cut finer and baked with their shade;
    /// without them every surface is a quad a cell, as in the original
    /// dungeon.
    ///
    /// Its arches (`ways`: the way on's and the sealed one you arrive
    /// through) are cut into their walls and built from them
    /// (`ways.rs`); `way_light` is where the way on leads's colour.
    #[allow(clippy::too_many_arguments)]
    fn dress(
        map: &Map,
        ways: &[Way],
        seed: u64,
        d: &Dressing,
        rig: Option<&[Fixture]>,
        bays: Option<&Bays>,
        way_light: Option<LinearRgba>,
    ) -> Self {
        steps::now(Self::dress_steps(map, ways, seed, d, rig, bays, way_light))
    }

    /// [`LevelGeometry::dress`], a stretch of cells a step (`steps.rs`).
    async fn dress_steps(
        map: &Map,
        ways: &[Way],
        seed: u64,
        d: &Dressing,
        rig: Option<&[Fixture]>,
        bays: Option<&Bays>,
        way_light: Option<LinearRgba>,
    ) -> Self {
        let mut geo = LevelGeometry {
            lancets: d.lancets,
            ..default()
        };
        let exit = ways.iter().find(|w| w.exit).copied();
        let stairs_dir = exit.map_or(Facing::North, |w| w.dir);
        let way_at = |p: GridPos, dir: Facing| ways.iter().find(|w| w.cell == p && w.dir == dir);
        let h = WALL_HEIGHT;
        let mut torch_spots: Vec<(f32, GridPos, Facing)> = Vec::new();
        // Vines keep off a wall that holds a fixture; ferns and floor panels
        // off a floor that holds one.
        let fixtures = rig.unwrap_or_default();
        let on_wall = |p: GridPos, dir: Facing| hangs_on(fixtures, p, dir);
        let on_floor = |p: GridPos| stands_on(fixtures, p);
        let setup = crate::spans::span("dress:setup");
        let shade = bays.and_then(|b| Shade::new(map, b, seed, fixtures));
        let insets = insets(map, seed, d, fixtures);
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
        // Where the stage runs its cornice on over its doorways' haunches.
        let over_doors = shade
            .as_ref()
            .filter(|_| theme.is_some_and(depth::cornice_over_doorways));
        let form = theme.map_or(PanelForm::Off, depth::panel_form);
        let framed = theme.is_some_and(depth::panel_framed);
        let trims = theme.is_none_or(depth::has_trims);
        drop(setup);
        steps::pause().await;
        for (k, p) in map.positions().filter(|&p| map.is_walkable(p)).enumerate() {
            steps::tick(k, CELLS_A_STEP).await;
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
            // The way on, and the cell before it, are kept clear; so is the
            // niche you arrive in.
            let stairs = ways.iter().any(|w| w.cell == p);
            if map.get(p) == Tile::StairsDown {
                geo.taken.cells.extend([p, p + stairs_dir.back()]);
            } else if stairs {
                geo.taken.cells.push(p);
            }
            {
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
                if insets.contains(&p) {
                    match baked {
                        // Where the stage integrates, cut into the floor's
                        // light with a dark hem.
                        Some(shade) => shade.inset(&mut geo.insets, p, INSET * 0.5, framed),
                        None => {
                            let light = (nw + ne + se + sw) * 0.25 * FLOOR_BRIGHTNESS;
                            // A rug is laid by hand: a little turned and off
                            // the cell's middle (a panel set into the floor
                            // is square to it).
                            let askew = d.rugs.then(|| {
                                let k = |salt| roll(seed, p, salt) * 2.0 - 1.0;
                                (k(51) * RUG_TURN, Vec2::new(k(52), k(53)) * RUG_SHIFT)
                            });
                            match (&shade, d.inset_part) {
                                // A slab set into a stage's floor is lit as
                                // the floor round it is, corner for corner.
                                (Some(shade), Some(_)) => {
                                    geo.add_inset(
                                        p,
                                        |q| shade.floor_color(p, q),
                                        d.inset_part,
                                        askew,
                                    );
                                }
                                _ => geo.add_inset(
                                    p,
                                    |_| [light, light, light, 1.0],
                                    d.inset_part,
                                    askew,
                                ),
                            }
                        }
                    }
                    geo.taken.floors.push(p);
                }
            }
            match &shade {
                Some(shade) => shade.ceiling(&mut geo.ceilings, &mut geo.walls[0], p),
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
                    // Over a doorway built in this cell's wall toward `dir`,
                    // where the stage runs its cornice over them: the
                    // cornice on over each haunch, dying into the ring.
                    if let Some(ring) = over_doors.and_then(|s| s.door_ring(p, dir)) {
                        match baked_trims {
                            Some(shade) => {
                                let bake = shade.wall_bake(p, dir);
                                let (cuts, _) = bake.cuts();
                                let lit = trim_lit(&bake, &CORNICE);
                                geo.add_cornice_over_door(
                                    map,
                                    (p, dir),
                                    ring,
                                    CORNICE.profile,
                                    &cuts,
                                    &lit,
                                );
                            }
                            None => {
                                let flat = |v: TrimVertex| Vec3::splat(crown_shade(v.y));
                                geo.add_cornice_over_door(map, (p, dir), ring, &CROWN, &[], &flat);
                            }
                        }
                    }
                    continue;
                }
                // Viewed from inside the cell looking towards `dir`.
                let forward = grid_dir(dir);
                let right = grid_dir(dir.right());
                let center = cell_center(p) + forward * 0.5;
                let (l, r) = (center - right * 0.5, center + right * 0.5);
                let light = 1.0;
                let wall = [l, r, r + Vec3::Y * h, l + Vec3::Y * h];
                // Crown molding runs along every wall (over an arch, but for
                // a grand one, whose pilasters rise to the ceiling);
                // baseboards along every wall but an arch's.
                // None at all where the stage runs no trims
                // (`depth::has_trims`).
                let has_baseboard = |q: GridPos, d: Facing| trims && way_at(q, d).is_none();
                let has_crown =
                    |q: GridPos, d: Facing| trims && !way_at(q, d).is_some_and(|w| w.grand);
                // Where a doorway is built in the room's wall at this end
                // (this wall the room's, beside the doorway, or the
                // corridor's, through it), the cornice stops square at the
                // arris, against the ring of the doorway's head and the wall
                // run on over it, rather than turning the corner in front of
                // them (`depth::Mouth`).
                let doorway = |side: Facing| {
                    bays.is_some_and(|b| {
                        b.mouths
                            .iter()
                            .any(|m| m.cell == p + side && (m.dir == dir || m.dir == side.back()))
                    })
                };
                // And where the cornice runs on over a doorway's haunches
                // from this wall, standing square to the doorway's (its
                // corridor's wall carrying on this one's), it meets that in
                // a mitre, as at an inside corner.
                let crown_ends = has_crown(p, dir).then(|| {
                    let mut ends = trim_ends(map, p, dir, has_crown);
                    for (end, side) in ends.iter_mut().zip([dir.left(), dir.right()]) {
                        if *end == TrimEnd::Extend && doorway(side) {
                            *end = TrimEnd::Flush;
                        }
                        if over_doors.is_some_and(|s| s.door_ring(p, side).is_some()) {
                            *end = TrimEnd::Shorten;
                        }
                    }
                    ends
                });
                let base_ends =
                    has_baseboard(p, dir).then(|| trim_ends(map, p, dir, has_baseboard));
                // Where an end of this wall meets the frame of a doorway
                // built in a room's wall, its trims stop square against
                // the frame: in the corridor, the skirting against the back
                // of its pilaster and the cornice against the back of its
                // ring; in a room whose wall runs on into the corridor's,
                // the skirting against the pilaster's face. Where the room's
                // wall turns the arris, its skirting returns round it into
                // the pilaster's face.
                let jambs = [dir.left(), dir.right()]
                    .map(|side| bays.and_then(|b| at_jamb(map, b, p, dir, side)));
                let crown_reach = crown_ends.map(|ends| {
                    [0, 1].map(|k| match jambs[k] {
                        Some(AtJamb::Corridor(jamb, _)) => Reach::Jamb {
                            at: |j: &depth::Jamb, _| j.rib_back,
                            jamb,
                            into_corridor: false,
                        },
                        _ => Reach::End(ends[k]),
                    })
                });
                let base_reach = base_ends.map(|ends| {
                    [0, 1].map(|k| match jambs[k] {
                        Some(AtJamb::Corridor(jamb, _)) => Reach::Jamb {
                            at: depth::Jamb::back_face,
                            jamb,
                            into_corridor: false,
                        },
                        Some(AtJamb::Room(jamb)) => Reach::Jamb {
                            at: depth::Jamb::room_face,
                            jamb,
                            into_corridor: true,
                        },
                        None => Reach::End(ends[k]),
                    })
                });
                let returns: Vec<(usize, depth::Jamb)> = (0..2)
                    .filter_map(|k| match jambs[k] {
                        Some(AtJamb::Corridor(jamb, true)) if base_ends.is_some() => {
                            Some((k, jamb))
                        }
                        _ => None,
                    })
                    .collect();
                match baked_trims {
                    // Each in the light of the wall beside it, cut where the
                    // wall is cut, so its corners' shade, its grime and the
                    // spill of a glow fall across both alike; dark only
                    // along its joints.
                    Some(shade) => {
                        let bake = shade.wall_bake(p, dir);
                        let (cuts, _) = bake.cuts();
                        let lit = |trim: &'static TrimLight| trim_lit(&bake, trim);
                        if let Some(ends) = crown_reach {
                            geo.add_trim_to(p, dir, CORNICE.profile, ends, &cuts, &lit(&CORNICE));
                        }
                        if let Some(ends) = base_reach {
                            geo.add_trim_to(p, dir, SKIRTING.profile, ends, &cuts, &lit(&SKIRTING));
                        }
                        for &(k, jamb) in &returns {
                            geo.add_skirting_return(
                                (p, dir),
                                k,
                                &jamb,
                                SKIRTING.profile,
                                &lit(&SKIRTING),
                            );
                        }
                    }
                    None => {
                        let flat =
                            |shade: fn(f32) -> f32| move |v: TrimVertex| Vec3::splat(shade(v.y));
                        if let Some(ends) = crown_reach {
                            geo.add_trim_to(p, dir, &CROWN, ends, &[], &flat(crown_shade));
                        }
                        if let Some(ends) = base_reach {
                            geo.add_trim_to(p, dir, &BASEBOARD, ends, &[], &flat(baseboard_shade));
                        }
                        for &(k, jamb) in &returns {
                            let flat = flat(baseboard_shade);
                            geo.add_skirting_return((p, dir), k, &jamb, &BASEBOARD, &flat);
                        }
                    }
                }
                if let Some(way) = way_at(p, dir) {
                    let _ = (wall, light);
                    geo.add_way(way, seed, shade.as_ref(), bays, way_light);
                    geo.taken.dressed.push((p, dir));
                    continue;
                }
                let mut face = dress_face(map, p, dir, seed, d);
                // A panel gives way to a fixture (the light at the end of
                // the first view may land on one), to the candles that end a
                // hall's view (`depth::Bays::votives`), to a frame's pilaster
                // before it, and, where the stage integrates, stands nowhere
                // by the stairs: the bays have planned those that stay.
                let votive = bays.is_some_and(|b| b.votives.contains(&(p, dir)));
                let stays = || match bays {
                    Some(bays) => bays.panel(p, dir).is_some(),
                    None => panel_at(map, p, dir, stairs_dir, seed, d, fixtures, integrates),
                };
                if face.panel && !stays() {
                    face.kind = 0;
                    face.panel = false;
                }
                if face.kind != 0 {
                    geo.taken.dressed.push((p, dir));
                }
                match &shade {
                    Some(shade) => {
                        match (face.panel, form) {
                            // Set into its wall: the wall's own stone round
                            // it (its hole left by `Shade::wall`), its reveal
                            // in that stone, the carving at its back.
                            (true, PanelForm::Recessed) => {
                                let [stone, _, _, carving] = &mut geo.walls;
                                shade.wall(stone, p, dir, true);
                                let into = depth::PanelInto {
                                    wall: stone,
                                    back: carving,
                                };
                                shade.panel(into, p, dir, framed);
                            }
                            (true, PanelForm::Flush) => {
                                shade.flush_panel(&mut geo.walls[face.kind], p, dir);
                            }
                            // A panel drawn over the wall's painting's
                            // cells steps through them as the wall does.
                            _ => {
                                let tiles = face.kind < 2
                                    || (face.kind == 3
                                        && theme.is_some_and(|t| depth::detail_cells(t) > 1));
                                shade.wall(&mut geo.walls[face.kind], p, dir, tiles);
                            }
                        }
                        if let Some(recess) = recess(p, dir) {
                            let into = depth::RecessInto {
                                wall: if recess.glow == depth::Glow::Candle {
                                    &mut geo.candlelit
                                } else {
                                    &mut geo.walls[face.kind]
                                },
                                glow: &mut geo.glows,
                                ember: &mut geo.vents,
                            };
                            depth::add_recess(into, recess);
                            for (foot, tall) in recess.stubs() {
                                geo.add_stub(foot, tall);
                            }
                            geo.lamps.extend(recess.lamp());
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
                let clear = !face.panel && !on_wall(p, dir) && !votive && recess(p, dir).is_none();
                if clear && roll(seed, p, salt + 10) < d.vines {
                    geo.taken.dressed.push((p, dir));
                    geo.taken.vines.push((p, dir));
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
        // A way on with no rock to cut into stands free.
        if let Some(way) = exit.filter(|w| w.standing) {
            geo.add_standing_way(&way, seed, bays);
        }
        steps::pause().await;
        let _span = crate::spans::span("dress:bays");
        // The stage's ribs, pilasters and posts, in its own stone or timber.
        if let Some(bays) = bays {
            let into = match bays.surface() {
                Surface::Wall | Surface::Coursed => &mut geo.walls[0],
                Surface::Timber => &mut geo.walls[2],
                Surface::Dressed => &mut geo.trims,
            };
            bays.build(into, seed);
            // The ribs and bosses of a vault, bay by bay.
            if let Some(shade) = &shade {
                for p in map.positions().filter(|&p| map.is_walkable(p)) {
                    shade.vault(into, p);
                }
            }
            // Over each doorway built in its room's wall, that wall run on
            // down to the ring of its head.
            if let Some(shade) = &shade {
                for m in &bays.mouths {
                    shade.door_head(&mut geo.walls[0], m);
                }
            }
            // The votives: candelabra, or (the fallen keep's) torches in
            // sconces, which keep the props off their walls as the rig's
            // torches do.
            geo.votive_torches = bays.votive_torches();
            for &(p, dir) in &bays.votives {
                if geo.votive_torches {
                    geo.add_sconce(p, dir);
                    geo.taken.lights.push((p, dir));
                } else {
                    geo.add_candelabrum(p, dir);
                }
                geo.votives.push((p, dir));
            }
            geo.niche_flames.extend(&bays.niche_flames);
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
            // Torches: the luckiest candidates, kept well apart; and the way
            // on's own light in its arch.
            None => {
                if let (Some(way), Some(color)) = (exit, way_light)
                    && let Some(arch) =
                        Fixture::classic_arch(map, way.cell, way.dir, Color::LinearRgba(color))
                {
                    geo.fixtures.push(arch);
                }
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
    /// coloured by `shade` from where it is ([`TrimVertex`]); its ends as
    /// `ends` has them.
    fn add_trim_to(
        &mut self,
        p: GridPos,
        dir: Facing,
        profile: &[Vec2],
        ends: [Reach; 2],
        cuts: &[f32],
        shade: &dyn Fn(TrimVertex) -> Vec3,
    ) {
        let span = |pt: Vec2| [-ends[0].reach(pt), ends[1].reach(pt)];
        self.add_trim_span(p, dir, profile, &span, cuts, shade);
    }

    /// Where the room's wall turns the arris into a corridor at a doorway
    /// built in it (`depth::Mouth`), the return of its skirting on the
    /// corridor's wall of `p` toward `dir`, at that wall's end `k` (0 its
    /// left, 1 its right): from the mitre with the room's skirting, round
    /// the arris, to the face of the doorway's pilaster (`jamb`), which it
    /// dies into. The corridor's own skirting starts again behind the
    /// pilaster.
    fn add_skirting_return(
        &mut self,
        (p, dir): (GridPos, Facing),
        k: usize,
        jamb: &depth::Jamb,
        profile: &[Vec2],
        shade: &dyn Fn(TrimVertex) -> Vec3,
    ) {
        let span = |pt: Vec2| {
            let face = 0.5 - jamb.room_face(pt.y);
            let mitre = 0.5 + pt.x;
            if k == 0 {
                [-mitre.max(face), -face]
            } else {
                [face, mitre.max(face)]
            }
        };
        self.add_trim_span(p, dir, profile, &span, &[], shade);
    }

    /// Extrude a trim `profile` along the wall of cell `p` facing `dir`, as
    /// [`add_trim_to`](Self::add_trim_to) does, from and to where `span` puts each
    /// of its points along the wall (-0.5 its left end .. 0.5 its right; a
    /// point whose two ends meet is left out of it).
    fn add_trim_span(
        &mut self,
        p: GridPos,
        dir: Facing,
        profile: &[Vec2],
        span: &dyn Fn(Vec2) -> [f32; 2],
        cuts: &[f32],
        shade: &dyn Fn(TrimVertex) -> Vec3,
    ) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let wall = cell_center(p) + f * 0.5;
        let at = |pt: Vec2, s: f32| wall - f * pt.x + Vec3::Y * pt.y + r * s;
        let mut arc = 0.0;
        for (segment, seg) in profile.windows(2).enumerate() {
            let (a, b) = (seg[0], seg[1]);
            let ([al, ar], [bl, br]) = (span(a), span(b));
            if ar - al < 1e-5 && br - bl < 1e-5 {
                arc += (b - a).length();
                continue;
            }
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
                let mut corners = [at(a, sa0), at(a, sa1), at(b, sb1), at(b, sb0)];
                let mut uvs = [
                    [sa0 + 0.5, va],
                    [sa1 + 0.5, va],
                    [sb1 + 0.5, vb],
                    [sb0 + 0.5, vb],
                ];
                let mut colors = [
                    color(sa0, a.y, 0),
                    color(sa1, a.y, 0),
                    color(sb1, b.y, 1),
                    color(sb0, b.y, 1),
                ];
                // A piece narrowed to a point at its first end: begin at its
                // other, so its facing is taken from two sides that are there.
                if sa1 - sa0 < 1e-5 {
                    corners.rotate_left(2);
                    uvs.rotate_left(2);
                    colors.rotate_left(2);
                }
                #[cfg(test)]
                self.mouldings.extend(corners);
                self.trims.quad_rgba(corners, uvs, colors);
            }
            arc += len;
        }
    }

    /// Close the end of a trim `profile` on the wall of cell `p` facing
    /// `dir`, cut where `at_s` puts each of its points along the wall (as
    /// [`add_trim_span`](Self::add_trim_span) reads it), back to the wall:
    /// its end face, looking along the wall toward `toward` (1 its right, -1
    /// its left), coloured as the trim is there and `light` of that.
    #[allow(clippy::too_many_arguments)]
    fn add_trim_end(
        &mut self,
        p: GridPos,
        dir: Facing,
        profile: &[Vec2],
        at_s: &dyn Fn(Vec2) -> f32,
        toward: f32,
        light: f32,
        shade: &dyn Fn(TrimVertex) -> Vec3,
    ) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let wall = cell_center(p) + f * 0.5;
        let at = |pt: Vec2, s: f32| wall - f * pt.x + Vec3::Y * pt.y + r * s;
        for (segment, seg) in profile.windows(2).enumerate() {
            let (a, b) = (seg[0], seg[1]);
            if a.x.max(b.x) < 1e-5 || (a.y - b.y).abs() < 1e-5 {
                continue;
            }
            let (sa, sb) = (at_s(a), at_s(b));
            let (a0, b0) = (Vec2::new(0.0, a.y), Vec2::new(0.0, b.y));
            let color = |s: f32, y: f32, end: usize| {
                let v = TrimVertex {
                    u: s + 0.5,
                    mid: (sa + sb) * 0.5 + 0.5,
                    y,
                    segment,
                    end,
                };
                (shade(v) * light).extend(1.0).to_array()
            };
            let corners = [at(a0, sa), at(a, sa), at(b, sb), at(b0, sb)];
            let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
            let order = if n.dot(r * toward) >= 0.0 {
                [0, 1, 2, 3]
            } else {
                [1, 0, 3, 2]
            };
            let uvs = [
                [sa + 0.5, 0.5],
                [sa + 0.5 + a.x, 0.5],
                [sb + 0.5 + b.x, 0.4],
                [sb + 0.5, 0.4],
            ];
            let colors = [
                color(sa, a.y, 0),
                color(sa, a.y, 0),
                color(sb, b.y, 1),
                color(sb, b.y, 1),
            ];
            #[cfg(test)]
            self.mouldings.extend(order.map(|k| corners[k]));
            self.trims.quad_rgba(
                order.map(|k| corners[k]),
                order.map(|k| uvs[k]),
                order.map(|k| colors[k]),
            );
        }
    }

    /// Over the doorway built in the wall of `p` toward `dir`
    /// (`depth::Mouth`), the cornice `profile` run on from the wall either
    /// side over each haunch of the head, its end cut along the top of the
    /// ring (`ring`, as `depth::Shade::door_ring` has it) so that each
    /// course of it dies into the voussoirs, and closed there. It carries on
    /// the room's cornice where the room's wall runs on beside the doorway,
    /// and meets the corridor's in a mitre where that wall carries on the
    /// room's (square to the doorway's); nothing where the floor is open
    /// past the arris.
    fn add_cornice_over_door(
        &mut self,
        map: &Map,
        (p, dir): (GridPos, Facing),
        ring: &[Vec2],
        profile: &[Vec2],
        cuts: &[f32],
        shade: &dyn Fn(TrimVertex) -> Vec3,
    ) {
        for (k, side) in [dir.left(), dir.right()].into_iter().enumerate() {
            let beside = p + side;
            let start = if !map.is_walkable(beside) {
                TrimEnd::Shorten
            } else if !map.is_walkable(beside + dir) {
                TrimEnd::Flush
            } else {
                continue;
            };
            let left = k == 0;
            let cut = |pt: Vec2| ring_reaches(ring, pt.y, left) - 0.5;
            if left {
                let span = |pt: Vec2| [-start.reach(pt), cut(pt)];
                self.add_trim_span(p, dir, profile, &span, cuts, shade);
            } else {
                let span = |pt: Vec2| [cut(pt), start.reach(pt)];
                self.add_trim_span(p, dir, profile, &span, cuts, shade);
            }
            let toward = if left { 1.0 } else { -1.0 };
            self.add_trim_end(p, dir, profile, &cut, toward, TRIM_END_LIGHT, shade);
        }
    }

    /// A detail panel set into the floor of cell `p`, lit as the floor
    /// around it (`light` at each corner): its whole picture, `INSET` wide,
    /// or just `part` of it (in texels: first and last column and row), as
    /// large as it is on a wall. `askew`: a rug's turn (radians) and shift
    /// off the cell's middle; a rug lies in its own shade.
    fn add_inset(
        &mut self,
        p: GridPos,
        light: impl Fn(Vec3) -> [f32; 4],
        part: Option<[u32; 4]>,
        askew: Option<(f32, Vec2)>,
    ) {
        let (turn, shift) = askew.unwrap_or((0.0, Vec2::ZERO));
        let c = cell_center(p) + Vec3::new(shift.x, DECAL_OFFSET, shift.y);
        let r = Quat::from_rotation_y(turn);
        let (h, uvs) = match part {
            None => (Vec2::splat(INSET * 0.5), UV),
            Some([x0, y0, x1, y1]) => {
                let at = |texel: u32| texel as f32 / KIT_CELL_PX;
                let (u0, v0, u1, v1) = (at(x0), at(y0), at(x1 + 1), at(y1 + 1));
                (
                    Vec2::new(u1 - u0, v1 - v0) * 0.5,
                    [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
                )
            }
        };
        let rect = |h: Vec2, at: Vec3| {
            [
                at + r * Vec3::new(-h.x, 0.0, h.y),
                at + r * Vec3::new(h.x, 0.0, h.y),
                at + r * Vec3::new(h.x, 0.0, -h.y),
                at + r * Vec3::new(-h.x, 0.0, -h.y),
            ]
        };
        let corners = rect(h, c);
        self.insets.quad_rgba(corners, uvs, corners.map(light));
        // A rug lies in its own shade, which shows round its edges: it
        // sits on the floor rather than floating over it.
        if askew.is_some() {
            let under = c - Vec3::Y * DECAL_OFFSET * 0.5;
            self.rug_shadows.quad(rect(h * RUG_SHADE_WIDE, under), 1.0);
        }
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
            Kind::CandleLedge => self.add_candle_ledge(f.cell, wall()),
            Kind::Candelabrum => self.add_candelabrum(f.cell, wall()),
            Kind::Crystal => self.add_shelf(f.cell, wall()),
            Kind::ColdWindow => self.add_window(f.cell, wall(), set_in),
            Kind::GhostLight | Kind::Arch => {}
            Kind::Brazier => self.add_brazier(f.cell, wall()),
            Kind::LavaVent => self.add_vent(f.cell),
            Kind::CeilingLantern => self.add_lantern(f.cell),
            Kind::CandleRing => self.add_candle_ring(f.cell),
            Kind::MoonGrate => self.add_grate(f.cell),
        }
        match f.mount {
            Mount::Wall(dir) => self.taken.lights.push((f.cell, dir)),
            Mount::Corner(dir) => self.taken.corners.push((f.cell, dir)),
            Mount::Floor => self.taken.floors.push(f.cell),
            Mount::Ceiling => self.taken.ceilings.push(f.cell),
        }
        self.fixtures.push(*f);
    }

    /// An arch on the wall of `way.cell` toward `way.dir`: the wall holed
    /// for it and built round it (baked by `shade` on a stage floor), its
    /// members in the stage's member surface, its passage and glimpse (the
    /// way on) or its seal and afterglow (the one you arrive through).
    fn add_way(
        &mut self,
        way: &Way,
        seed: u64,
        shade: Option<&Shade>,
        bays: Option<&Bays>,
        way_light: Option<LinearRgba>,
    ) {
        let theme = bays.and_then(Bays::theme);
        let style = depth::way_style(theme);
        let (cell, dir) = (way.cell, way.dir);
        let o = ways::opening(&style, way.grand, seed, cell);
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let plane = ways::Plane {
            mid: cell_center(cell) + f * 0.5,
            f,
            r,
        };
        let flat = |_: f32, y: f32| {
            let s = WALL_FOOT_SHADE + (WALL_TOP_SHADE - WALL_FOOT_SHADE) * y;
            [s, s, s, 1.0]
        };
        let baked = |u: f32, y: f32| match shade {
            Some(s) => s.wall_color(cell, dir, u, y),
            None => flat(u, y),
        };
        match shade {
            Some(s) => s.wall(&mut self.walls[0], cell, dir, true),
            None => ways::wall_with_hole(
                &mut self.walls[0],
                &plane,
                &o,
                WALL_FOOT_SHADE,
                WALL_TOP_SHADE,
            ),
        }
        // Its members kept: free of the place's soot and grime, which the
        // wall round them keeps.
        let kept = |u: f32, y: f32| match shade {
            Some(s) => s.wall_color_of(cell, dir, u, y, true),
            None => flat(u, y),
        };
        let light = ways::WallLight {
            color: &baked,
            kept: &kept,
            du: shade.map_or(0.0, |s| s.face_du(cell, dir)),
        };
        let [wall, _, structure, _] = &mut self.walls;
        // The members in the stage's own member surface, where it has one.
        let members = match (shade.is_some(), style.surface) {
            (true, Surface::Timber) => Some(structure),
            (true, Surface::Dressed) => Some(&mut self.trims),
            _ => None,
        };
        let into = ways::WayInto {
            wall,
            floor: &mut self.floors[0],
            members,
            sill: &mut self.sills,
            glows: &mut self.glows,
        };
        if way.exit {
            ways::add_exit(into, &plane, &o, &style, &light, seed, cell, way_light);
            let outline = o.passage_outline();
            ways::add_card(
                &mut self.card,
                &plane,
                &outline,
                ways::PASSAGE,
                ways::card_square(&o),
            );
            self.open_door(&plane, &outline, ways::card_square(&o));
        } else {
            ways::add_arrival(into, &plane, &o, &style, &light, seed, cell);
            self.afterglow = Some(ways::afterglow_at(&plane, &o, ways::SEAL));
        }
    }

    /// A way on standing free on a dungeon floor too small for a pocket:
    /// a gate of the wall's own stone across its far edge, its glimpse in
    /// its opening.
    fn add_standing_way(&mut self, way: &Way, seed: u64, bays: Option<&Bays>) {
        let style = depth::way_style(bays.and_then(Bays::theme));
        let o = ways::opening(&style, false, seed, way.cell);
        let (f, r) = (grid_dir(way.dir), grid_dir(way.dir.right()));
        let plane = ways::Plane {
            mid: cell_center(way.cell) + f * (0.5 - ways::GATE_DEPTH * 0.5),
            f,
            r,
        };
        ways::add_standing(&mut self.gate, &plane, &o, &style);
        ways::add_card(
            &mut self.card,
            &plane,
            &o.outline(),
            0.0,
            ways::card_square(&o),
        );
        self.open_door(&plane, &o.outline(), ways::card_square(&o));
    }

    /// The way on's doorway in the plane `p`, its opening `outline`: the
    /// window across it, a hair before the plane (so it is drawn over a
    /// glimpse standing in it), and where it is.
    fn open_door(&mut self, p: &ways::Plane, outline: &[Vec2], square: (f32, f32)) {
        ways::add_card(&mut self.window, p, outline, -WINDOW_LIFT, square);
        self.door = Some(Door {
            at: p.mid.with_y(0.0),
            f: p.f,
            outline: outline
                .iter()
                .map(|v| p.at(v.x, v.y.max(0.0), 0.0))
                .collect(),
        });
    }

    /// The sanctum's ring as a doorway: its disc, facing you as you come up
    /// to it (`normal`), the window, a hair before it.
    fn open_ring(&mut self, floor: &Floor, centre: Vec3, normal: Vec3, radius: f32) {
        // Through it: away from you, level.
        let toward = grid_dir(floor.stairs_dir);
        let n = normal.with_y(0.0).normalize_or(-toward);
        let f = if n.dot(toward) > 0.0 { n } else { -n };
        ways::add_disc(&mut self.window, centre - f * WINDOW_LIFT, normal, radius);
        let r = f.cross(Vec3::Y);
        let up = Vec3::Y;
        self.door = Some(Door {
            at: centre.with_y(0.0),
            f,
            outline: (0..24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    centre + (r * a.cos() + up * a.sin()) * radius
                })
                .collect(),
        });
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

    /// A candle ledge on the wall of `p` toward `dir`: a stone shelf on a
    /// corbel, in the wall's own stone, and on it the wax candles
    /// (`rig::at::LEDGE_CANDLES`), each a little post of wax that glows
    /// toward its wick, standing in a puddle of its own drippings.
    fn add_candle_ledge(&mut self, p: GridPos, dir: Facing) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let wall = cell_center(p) + f * 0.5;
        let top = at::LEDGE_TOP;
        // The shelf, its top catching the candles' light...
        add_box(
            &mut self.walls[0],
            wall - f * at::LEDGE_DEPTH * 0.5,
            across(dir, at::LEDGE_WIDTH * 0.5, at::LEDGE_DEPTH * 0.5),
            [top - at::LEDGE_THICK, top],
            BoxShade {
                sides: [0.8, 1.0],
                lid: Some(1.0),
                base: Some(0.4),
            },
        );
        // ...and the corbel under it, stepping back to the wall.
        for (width, depth, drop) in [(0.66, 0.72, 0.04), (0.42, 0.46, 0.08), (0.2, 0.22, 0.12)] {
            add_box(
                &mut self.walls[0],
                wall - f * at::LEDGE_DEPTH * depth * 0.5,
                across(
                    dir,
                    at::LEDGE_WIDTH * width * 0.5,
                    at::LEDGE_DEPTH * depth * 0.5,
                ),
                [
                    top - at::LEDGE_THICK - drop,
                    top - at::LEDGE_THICK - drop + 0.04,
                ],
                BoxShade {
                    sides: [0.5, 0.72],
                    lid: None,
                    base: Some(0.3),
                },
            );
        }
        // Wax run over the ledge's lip and set: three drips down its
        // front, of uneven lengths.
        let lip = wall - f * (at::LEDGE_DEPTH + 0.004);
        for (x, long) in [(-0.15, 0.03), (-0.02, 0.055), (0.11, 0.022)] {
            add_box(
                &mut self.wax,
                (lip + r * x).with_y(0.0),
                across(dir, at::CANDLE_WIDTH * 0.42, 0.004),
                [top - long, top + 0.004],
                BoxShade {
                    sides: [0.3, 0.42],
                    lid: None,
                    base: Some(0.3),
                },
            );
        }
        let row = wall - f * at::LEDGE_CANDLES_OUT + Vec3::Y * top;
        for (x, tall, _) in at::LEDGE_CANDLES {
            let foot = row + r * x;
            // The puddle: a low, wider pad of wax.
            add_box(
                &mut self.wax,
                foot.with_y(0.0),
                Vec2::splat(at::CANDLE_WIDTH * 0.95),
                [top, top + 0.008],
                BoxShade {
                    sides: [0.3, 0.34],
                    lid: Some(0.4),
                    base: None,
                },
            );
            // The candle: dull at its foot, glowing under the flame.
            add_box(
                &mut self.wax,
                foot.with_y(0.0),
                Vec2::splat(at::CANDLE_WIDTH * 0.5),
                [top, top + tall],
                BoxShade {
                    sides: [0.32, 1.0],
                    lid: Some(1.0),
                    base: None,
                },
            );
        }
    }

    /// A stub of candle standing at `foot`, `tall`: a pad of spilt wax
    /// and a short thick candle, glowing under its flame like a ledge's.
    fn add_stub(&mut self, foot: Vec3, tall: f32) {
        add_box(
            &mut self.wax,
            foot,
            Vec2::splat(at::CANDLE_WIDTH * 1.1),
            [foot.y, foot.y + 0.007],
            BoxShade {
                sides: [0.3, 0.34],
                lid: Some(0.4),
                base: None,
            },
        );
        add_box(
            &mut self.wax,
            foot,
            Vec2::splat(at::CANDLE_WIDTH * 0.6),
            [foot.y, foot.y + tall],
            BoxShade {
                sides: [0.4, 1.0],
                lid: Some(1.0),
                base: None,
            },
        );
        self.stubs.push(foot + Vec3::Y * tall);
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
    /// the top. `set_in`: it lies back in a reveal (`depth::WINDOW_DEPTH`);
    /// else it is laid on the wall. A lancet (`Dressing::lancets`) is
    /// larger, and its leads and its pointed head are its picture's.
    fn add_window(&mut self, p: GridPos, dir: Facing, set_in: bool) {
        let (f, r) = (grid_dir(dir), grid_dir(dir.right()));
        let back = if set_in {
            depth::WINDOW_DEPTH
        } else {
            -DECAL_OFFSET
        };
        let wall = cell_center(p) + f * (0.5 + back);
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

    /// A candle ring hanging over the middle of `p`, just under the
    /// ceiling, in its coffer (`depth.rs` cuts it, and hangs the chain in
    /// it): an eight-sided iron hoop on four spokes and a hub, and a wax
    /// candle on a drip pan at each of its corners, standing up into the
    /// coffer (`rig::at::RING_CANDLES`; their flames are `lighting.rs`'s).
    /// The iron shows by its own candles' light, as the coffer's stone is
    /// lit by them: dark on the hoop's outside, lit on its inside, and lit
    /// from below, where the ring's own light burns. All of it hangs above
    /// your eyes: undersides show, lids never do.
    fn add_candle_ring(&mut self, p: GridPos) {
        let c = cell_center(p).with_y(0.0);
        let (y0, y1) = (at::RING_BOTTOM, at::RING_BOTTOM + at::RING_BAND);
        let corner = |i: usize| {
            let (x, z) = at::ring_corner(i % 8);
            c + Vec3::new(x, 0.0, z)
        };
        // A quad wound to face `toward`.
        let facing = |q: [Vec3; 4], toward: Vec3| {
            if (q[1] - q[0]).cross(q[2] - q[0]).dot(toward) >= 0.0 {
                q
            } else {
                [q[1], q[0], q[3], q[2]]
            }
        };
        let uv = [[0.2, 0.3], [0.3, 0.3], [0.3, 0.2], [0.2, 0.2]];
        let (up0, up1) = (Vec3::Y * y0, Vec3::Y * y1);
        // Iron with `k` of its candles' light on it.
        let lit = |k: f32| {
            depth::candlelight(RING_IRON_SHADE, k)
                .extend(1.0)
                .to_array()
        };
        let (iron, wax) = (&mut self.candlelit, &mut self.wax);
        // A bar from `a` to `b`, `half` thick each way: its two flanks (the
        // one to its left going from `a` to `b`, which on the hoop is its
        // outer one, shaded `left`; the other `right`; the top `rim` of
        // both lit by the candles) and its underside.
        let mut bar = |a: Vec3, b: Vec3, half: f32, [left, right]: [[f32; 2]; 2], rim: f32| {
            let n = Vec3::Y.cross(b - a).normalize() * half;
            let lip = up1 - Vec3::Y * rim;
            for (side, shade) in [(n, left), (-n, right)] {
                let flank = |lo: Vec3, hi: Vec3| {
                    facing(
                        [a + side + lo, b + side + lo, b + side + hi, a + side + hi],
                        side,
                    )
                };
                iron.quad_rgba(
                    flank(up0, lip),
                    uv,
                    [lit(shade[0]), lit(shade[0]), lit(shade[1]), lit(shade[1])],
                );
                if rim > 0.0 {
                    wax.quad_shaded(flank(lip, up1), uv, [RING_RIM_GLOW; 4]);
                }
            }
            iron.quad_rgba(
                facing(
                    [a - n + up0, b - n + up0, b + n + up0, a + n + up0],
                    Vec3::NEG_Y,
                ),
                uv,
                [lit(RING_UNDER); 4],
            );
        };
        // The hoop, dark outside, lit inside and along its top; the spokes.
        for i in 0..8 {
            bar(
                corner(i),
                corner(i + 1),
                at::RING_THICK * 0.5,
                [RING_IRON, RING_LIT],
                RING_RIM,
            );
        }
        for i in 0..4 {
            bar(
                corner(i),
                corner(i + 4),
                at::RING_THICK * 0.3,
                [RING_SPOKE; 2],
                0.0,
            );
        }
        // The hub, up to the ceiling, where the coffer's chain takes it.
        add_box_in(
            iron,
            c,
            Vec2::splat(at::RING_THICK),
            [y0, WALL_HEIGHT],
            BoxShade {
                sides: RING_SPOKE,
                lid: None,
                base: Some(RING_UNDER),
            },
            lit,
        );
        let pan = y1 + at::RING_PAN;
        for (i, (tall, _)) in at::RING_CANDLES.into_iter().enumerate() {
            let foot = corner(i);
            // The drip pan, in iron, and the candle on it: dull at its
            // foot, glowing under the flame.
            add_box_in(
                &mut self.candlelit,
                foot,
                Vec2::splat(at::RING_CANDLE_WIDTH * 0.8),
                [y1, pan],
                BoxShade {
                    sides: RING_LIT,
                    lid: None,
                    base: Some(RING_UNDER),
                },
                lit,
            );
            add_box(
                &mut self.wax,
                foot,
                Vec2::splat(at::RING_CANDLE_WIDTH * 0.5),
                [pan, pan + tall],
                BoxShade {
                    sides: [0.4, 1.0],
                    lid: None,
                    base: None,
                },
            );
        }
    }

    /// Tracery set into the ceiling of `p`, glowing with the moon behind it
    /// (its beam is `lighting.rs`'s).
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
        self.taken.ferns.push((p, dir, base));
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
}

/// How a trim baked in the light of the wall it runs along shades a vertex:
/// its wall's light a hand's breadth beyond it (`TrimLight::beside`), cut as
/// the wall is, then its own share of that along its profile.
fn trim_lit<'b>(
    bake: &'b depth::WallBake<'_, '_>,
    trim: &'static TrimLight,
) -> impl Fn(TrimVertex) -> Vec3 + 'b {
    move |v: TrimVertex| {
        let light = bake.light(v.u.clamp(0.0, 1.0), trim.beside)
            * bake.stepped(v.mid.clamp(0.0, 1.0), trim.beside);
        light * trim.light[v.segment][v.end]
    }
}

/// Where the top of a doorway's ring (`ring`, as (u, y) from one jamb to
/// the other) first reaches the height `y`, from its left jamb (`from_left`)
/// or its right: the u across the doorway's wall where a course of the
/// cornice at that height dies into it.
fn ring_reaches(ring: &[Vec2], y: f32, from_left: bool) -> f32 {
    let mut pts = ring.to_vec();
    if !from_left {
        pts.reverse();
    }
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.y >= y {
            return a.x;
        }
        if b.y >= y {
            let k = (y - a.y) / (b.y - a.y);
            return a.x + (b.x - a.x) * k;
        }
    }
    0.5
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
    add_box_in(into, mid, half, span, shade, |b| [b, b, b, 1.0]);
}

/// [`add_box`], each of its shades turned into a vertex colour by `color`.
fn add_box_in(
    into: &mut QuadBuilder,
    mid: Vec3,
    half: Vec2,
    span: [f32; 2],
    shade: BoxShade,
    color: impl Fn(f32) -> [f32; 4],
) {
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
        into.quad_rgba(
            [l + y0, r + y0, r + y1, l + y1],
            piece(wide * 2.0, tall),
            [foot, foot, top, top].map(&color),
        );
    }
    let corner = |sx: f32, sz: f32| base + Vec3::new(sx * half.x, 0.0, sz * half.y);
    let uv = piece(half.x * 2.0, half.y * 2.0);
    if let Some(lid) = shade.lid {
        let c = [(-1., 1.), (1., 1.), (1., -1.), (-1., -1.)].map(|(x, z)| corner(x, z) + y1);
        into.quad_rgba(c, uv, [color(lid); 4]);
    }
    if let Some(under) = shade.base {
        let c = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, z)| corner(x, z) + y0);
        into.quad_rgba(c, uv, [color(under); 4]);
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
pub fn grid_dir(dir: Facing) -> Vec3 {
    let (dx, dy) = dir.delta();
    Vec3::new(dx as f32, 0.0, dy as f32)
}

/// Center of a cell at floor height.
pub fn cell_center(p: GridPos) -> Vec3 {
    Vec3::new(p.x as f32 + 0.5, 0.0, p.y as f32 + 0.5)
}

#[cfg(test)]
impl Plan {
    /// The plan in words, its handles aside: every piece's shape, role and
    /// make of material, the glimpse's paint, its lights, props, bays,
    /// ground and small flames. Two plans that read the same are the same
    /// level.
    pub(crate) fn words(&self, make: &LevelMaking) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let card = match &self.card {
            Glimpse::Done(piece) => Some(piece),
            _ => None,
        };
        for piece in self.before.iter().chain(card).chain(&self.after) {
            let wears = match &piece.wears {
                Wears::Graded(_) => "graded",
                Wears::Plain(_) => "plain",
            };
            let _ = write!(out, "{wears} {:?}: ", piece.role);
            match &piece.shape {
                Shape::Built(b) => {
                    let _ = write!(
                        out,
                        "{:?} {:?} {:?} {:?} {:?} {:?}; ",
                        b.positions, b.normals, b.tangents, b.uvs, b.colors, b.indices
                    );
                }
                Shape::Made(_) => out.push_str("made; "),
            }
        }
        if let Some(piece) = card {
            let texture = match &piece.wears {
                Wears::Plain(m) => make.plain.get(m).and_then(|m| m.base_color_texture.clone()),
                Wears::Graded(m) => make
                    .room_cards
                    .get(m)
                    .and_then(|m| m.base.base_color_texture.clone()),
            };
            if let Some(image) = texture.and_then(|t| make.images.get(&t)) {
                let paint = image
                    .data
                    .iter()
                    .flatten()
                    .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                        (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3)
                    });
                let _ = write!(out, "glimpse {:?} {paint:x}; ", image.size());
            }
        }
        let _ = write!(
            out,
            "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            self.floor,
            self.place,
            self.props,
            self.bays,
            (self.ground.width, self.ground.depth, &self.ground.cells),
            self.furnished,
            self.fixtures,
            self.cells.is_some(),
            self.afterglow_lumens,
            self.afterglow,
            self.halos,
            self.lamps,
            self.niche_flames,
            self.stubs,
            self.votives,
        );
        if let Some(built) = &self.dream {
            let _ = write!(out, " dream {}", built.words());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A glimpse of each place as seen from before a pocket's arch, its
    /// line `len` long.
    fn stage_glimpse(next: zrpg_core::dungeon::Whereabouts, len: u8, side: f32) -> glimpse::Scene {
        let (wall, ground, ceiling, fog, haze, glows) = glimpse_paints(next);
        let o = ways::opening(&depth::way_style(None), false, 0, GridPos::new(0, 0));
        let height = o.passage_height();
        glimpse::Scene {
            wall,
            ground,
            ceiling,
            fog,
            haze,
            light: glimpse_light(next),
            len,
            half: o.half,
            height,
            eye: 0.5,
            back: 1.5 + crate::view::EYE_BACK + ways::PASSAGE,
            card: (o.half.max(height * 0.5) + 0.02, height * 0.5),
            glows,
            side,
            value: GATE_CARD,
            lit: false,
            room: false,
            px: glimpse::PX,
            vault: false,
        }
    }

    /// A passage's glimpse holds its value as drawn, from near and from
    /// far: its material is unlit and takes only the fog (no light of the
    /// scene falls off on it with distance), and its paint through the
    /// opening, through that fog and the camera's tonemapping, is seen at
    /// least as light as its passage round it (`ARCH_SEEN`, measured on
    /// screen) takes down by `CARD_LIFT`, from the cell before the arch and
    /// from down its line, and never more than two steps (a step: a third
    /// of a halving) over that from either. It is in the colour of the passage's stone under the
    /// same light, within 20 degrees of hue.
    #[test]
    fn a_passage_card_holds_its_value_near_and_far() {
        use zrpg_core::dungeon::Whereabouts;
        let material = card_material(Handle::default());
        assert!(material.unlit && material.fog_enabled);
        let hue = |c: Vec3| {
            let lab = textures::oklab(c);
            lab.z.atan2(lab.y).to_degrees()
        };
        let step = 2f32.powf(1.0 / 3.0);
        let stage = |t: Theme| Whereabouts {
            place: Place::Dungeon,
            theme: Some(t),
        };
        let mut nexts: Vec<Whereabouts> = Theme::ALL.iter().map(|&t| stage(t)).collect();
        nexts.push(Whereabouts {
            place: Place::Dream(4),
            theme: None,
        });
        for &theme in Theme::ALL.iter() {
            let here = stage(theme);
            let o = ways::opening(&depth::way_style(Some(theme)), false, 0, GridPos::new(0, 0));
            let stone = glimpse_paints(here).0;
            let (near, far, far_view) = ARCH_SEEN[theme as usize];
            for &next in nexts.iter() {
                let (light, value) = passage_card(here, next, false);
                let (wall, ground, ceiling, fog, haze, glows) = glimpse_paints(next);
                let height = o.passage_height();
                for (len, side) in [(1u8, 1.0), (5, -1.0)] {
                    let scene = glimpse::Scene {
                        wall: wall.clone(),
                        ground: ground.clone(),
                        ceiling: ceiling.clone(),
                        fog,
                        haze,
                        light,
                        len,
                        half: o.half,
                        height,
                        eye: 0.5,
                        back: 1.5 + crate::view::EYE_BACK + ways::PASSAGE,
                        card: (o.half.max(height * 0.5) + 0.02, height * 0.5),
                        glows,
                        side,
                        value,
                        lit: true,
                        room: false,
                        px: glimpse::PX,
                        vault: false,
                    };
                    let texels: Vec<Vec3> = glimpse::paint(&scene)
                        .data
                        .unwrap()
                        .chunks(4)
                        .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
                        .collect();
                    let painted = glimpse::opening_value(&scene, &texels);
                    for (seen, d, view) in [(near, NEAR_VIEW, "near"), (far, far_view, "far")] {
                        let ratio = card_seen(theme, painted, d) / seen;
                        assert!(
                            (CARD_LIFT * 0.99..=CARD_LIFT * step * step).contains(&ratio),
                            "{theme:?} to {next:?}, {view} ({d} off): seen at {ratio:.2} of its passage"
                        );
                    }
                    let mut order = texels.clone();
                    order.sort_by(|a, b| a.max_element().total_cmp(&b.max_element()));
                    let top = &order[order.len() * 19 / 20..];
                    let lit = top.iter().copied().sum::<Vec3>() / top.len() as f32;
                    let w = arch::way_light(next);
                    let passage = stone.colour.map(textures::srgb_to_linear)
                        * Vec3::new(w.red, w.green, w.blue);
                    let gap = ((hue(lit.map(textures::srgb_to_linear)) - hue(passage) + 540.0)
                        % 360.0
                        - 180.0)
                        .abs();
                    assert!(
                        gap <= 20.0,
                        "{theme:?} to {next:?}: {gap:.0} degrees off its passage"
                    );
                }
            }
        }
    }

    /// The fog is all that falls on a card with distance, and it only ever
    /// closes in: from further off a card is never seen lighter, and from
    /// as far as its far view it keeps most of its value.
    #[test]
    fn a_card_falls_off_only_with_the_fog() {
        for &theme in Theme::ALL.iter() {
            let v = card_value(theme, false);
            let mut last = f32::MAX;
            for d in [NEAR_VIEW, 3.0, 4.5, 6.0, 8.0] {
                let seen = card_seen(theme, v, d);
                assert!(seen <= last + 1e-5, "{theme:?}: lighter from {d}");
                last = seen;
            }
            let far = ARCH_SEEN[theme as usize].2;
            let kept = card_seen(theme, v, far) / card_seen(theme, v, NEAR_VIEW);
            assert!(kept > 0.6, "{theme:?}: {kept:.2} of it kept from {far}");
        }
    }

    /// Every place's glimpse comes through in the colour you will cross
    /// through to it: the hue of its lit texels is within 30 degrees of its
    /// field's (a stage's) or its way light's (a dream's), whichever way its
    /// light stands.
    #[test]
    fn every_glimpse_takes_its_places_colour() {
        use zrpg_core::dungeon::Whereabouts;
        let hue = |c: Vec3| {
            let lab = textures::oklab(c);
            lab.z.atan2(lab.y).to_degrees()
        };
        let mut places: Vec<Whereabouts> = Theme::ALL
            .iter()
            .map(|&t| Whereabouts {
                place: Place::Dungeon,
                theme: Some(t),
            })
            .collect();
        places.extend((1..zrpg_core::dream::count() as u8).map(|id| Whereabouts {
            place: Place::Dream(id),
            theme: None,
        }));
        for w in places {
            for (len, side) in [(1u8, 1.0), (4, -1.0)] {
                let img = glimpse::paint(&stage_glimpse(w, len, side));
                let lit: Vec<Vec3> = img
                    .data
                    .unwrap()
                    .chunks(4)
                    .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
                    .filter(|c| c.max_element() > 0.12)
                    .map(|c| c.map(textures::srgb_to_linear))
                    .collect();
                assert!(lit.len() > 64, "{w:?}: hardly lit");
                let mean = lit.iter().copied().sum::<Vec3>() / lit.len() as f32;
                let want = glimpse_light(w);
                let gap = ((hue(mean) - hue(want) + 540.0) % 360.0 - 180.0).abs();
                assert!(gap <= 30.0, "{w:?}: {gap} degrees off its colour");
            }
        }
    }

    /// A dream room's way on into a stage takes the room's own light: its
    /// glimpse wears an unlit material with the room's look (no light of
    /// the scene falls on it, your torch least of all, so gliding up to it
    /// never burns it to a wash; the room's drain and haze fall on it as on
    /// the portal round it), painted through its opening at `ROOM_CARD` of
    /// the stone of that portal (under it, never over) and in its hue,
    /// within 20 degrees, where it leads's stone only a slight shift: never
    /// a slab glowing in where it leads's colour. Its texels are four times
    /// a passage card's, since you walk right up to it. The sanctum's ring
    /// burns with where it leads's light instead.
    #[test]
    fn a_dreams_card_sits_in_its_rooms_light() {
        use zrpg_core::dungeon::Whereabouts;
        let step = 2f32.powf(1.0 / 3.0);
        let hue = |c: Vec3| {
            let lab = textures::oklab(c);
            lab.z.atan2(lab.y).to_degrees()
        };
        let sanctum = zrpg_core::dream::sanctum();
        for id in 0..zrpg_core::dream::count() as u8 {
            let floor = if id == zrpg_core::dream::SANCTUM {
                sanctum.clone()
            } else {
                zrpg_core::dream::floor(id)
            };
            for &theme in Theme::ALL.iter() {
                let next = Whereabouts {
                    place: Place::Dungeon,
                    theme: Some(theme),
                };
                let lead = arch::Lead {
                    here: floor.whereabouts(),
                    next,
                    grade: arch::BETWEEN,
                    grand: false,
                    reach: arch::REACH_STANDING,
                };
                let (light, value, room) = card_light(&floor, &lead);
                let Some((stone, room_theme)) = room_stone(&floor, &lead) else {
                    assert_eq!(id, zrpg_core::dream::SANCTUM);
                    assert!(!room);
                    continue;
                };
                assert!(room, "dream {id}");
                let m = dreamscape::room_picture(room_theme, Handle::default());
                assert!(m.base.unlit && m.base.fog_enabled);
                let (wall, ground, ceiling, fog, haze, glows) = glimpse_paints(next);
                let scene = glimpse::Scene {
                    wall,
                    ground,
                    ceiling,
                    fog,
                    haze,
                    light,
                    len: 3,
                    half: 0.32,
                    height: 1.25,
                    eye: 0.75,
                    back: 1.5 + crate::view::EYE_BACK,
                    card: (0.32f32.max(0.625) + 0.02, 0.625),
                    glows,
                    side: 1.0,
                    value,
                    lit: true,
                    room,
                    px: glimpse::ROOM_PX,
                    vault: false,
                };
                assert_eq!(glimpse::ROOM_PX, glimpse::PX * 4);
                let img = glimpse::paint(&scene);
                assert_eq!(img.width(), glimpse::ROOM_PX);
                let texels: Vec<Vec3> = img
                    .data
                    .unwrap()
                    .chunks(4)
                    .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
                    .collect();
                let ratio = glimpse::opening_value(&scene, &texels) / stone_value(&stone);
                assert!(
                    (ratio - ROOM_CARD).abs() < 0.01 && ratio < 1.0 / step,
                    "dream {id} into {theme:?}: {ratio:.2} of its portal's stone"
                );
                let mut order = texels.clone();
                order.sort_by(|a, b| a.max_element().total_cmp(&b.max_element()));
                let top = &order[order.len() * 4 / 5..];
                let lit = top.iter().copied().sum::<Vec3>() / top.len() as f32;
                let want = stone.colour.map(textures::srgb_to_linear);
                let gap = ((hue(lit.map(textures::srgb_to_linear)) - hue(want) + 540.0) % 360.0
                    - 180.0)
                    .abs();
                assert!(
                    gap <= 20.0,
                    "dream {id} into {theme:?}: {gap:.0} degrees off its room's stone"
                );
            }
        }
    }

    /// A dream room's glimpse shows all its painted light from its way on's
    /// cell, and no more nearer (gliding up to it, its value holds), less
    /// the further off, never rising, down to `ROOM_FAR` of it from down
    /// the room.
    #[test]
    fn a_dreams_card_never_burns_as_you_near_it() {
        assert_eq!(room_card_light(0.0), 1.0);
        assert_eq!(room_card_light(ROOM_NEAR), 1.0);
        assert!((room_card_light(ROOM_FAR_OFF) - ROOM_FAR).abs() < 1e-6);
        assert!((room_card_light(20.0) - ROOM_FAR).abs() < 1e-6);
        let mut last = f32::MAX;
        for k in 0..100 {
            let v = room_card_light(k as f32 * 0.1);
            assert!(v <= last + 1e-6 && v <= 1.0, "{v} at {}", k as f32 * 0.1);
            last = v;
        }
    }

    /// A stage passage's glimpse, painted for whichever of its near and
    /// far views asks more, shows from each just what that view asks: seen
    /// from its arch's cell and from its far view, it is as light as its
    /// passage round it there, a step under (`CARD_LIFT`), or as much under
    /// that as `CARD_UNDER` sets (never more than a fifth), within a
    /// hundredth; it never shows more than it is painted, and all of it
    /// from one of them where nothing sets it under. Painted for its far
    /// view alone, the crypt's stood a fifth over that from its arch.
    #[test]
    fn a_passage_card_is_seen_as_its_passage_from_near_and_far() {
        use zrpg_core::dungeon::Whereabouts;
        for &theme in Theme::ALL.iter() {
            let here = Whereabouts {
                place: Place::Dungeon,
                theme: Some(theme),
            };
            let lead = arch::Lead {
                here,
                next: here,
                grade: arch::BETWEEN,
                grand: false,
                reach: arch::REACH_PASSAGE,
            };
            let painted = card_value(theme, false);
            let ((near_at, near), (far_at, far)) = card_shows(&lead);
            assert!(near <= 1.0 + 1e-6 && far <= 1.0 + 1e-6, "{theme:?}");
            let (near_under, far_under) = CARD_UNDER[theme as usize];
            assert!(near_under <= 1.0 && far_under <= 1.0 && near_under.min(far_under) > 0.8);
            if (near_under, far_under) == (1.0, 1.0) {
                assert!((near.max(far) - 1.0).abs() < 1e-6, "{theme:?}");
            }
            let (near_seen, far_seen, far_view) = ARCH_SEEN[theme as usize];
            assert_eq!((near_at, far_at), (NEAR_VIEW, far_view));
            let shown = |k: f32| textures::linear_to_srgb(textures::srgb_to_linear(painted) * k);
            for (k, d, want) in [
                (near, NEAR_VIEW, near_seen * near_under),
                (far, far_view, far_seen * far_under),
            ] {
                let ratio = card_seen(theme, shown(k), d) / (want * CARD_LIFT);
                assert!((ratio - 1.0).abs() < 0.01, "{theme:?} from {d}: {ratio:.3}");
            }
        }
    }

    /// Going through a standing arch, the eye glides up to it (the ruins'
    /// gate, every dream's portal or the sanctum's ring, a gate on a floor
    /// too small for a pocket) and stops short of its members and of the
    /// glimpse in it, near plane and all.
    #[test]
    fn the_eye_stops_short_of_every_card() {
        let mut floors: Vec<Floor> = vec![zrpg_core::ruins::floor()];
        floors.extend((0..zrpg_core::dream::count() as u8).map(zrpg_core::dream::floor));
        let tiny = zrpg_core::dungeon::GenParams {
            width: 5,
            height: 5,
            max_rooms: 2,
            room_min: 2,
            room_max: 3,
            ..zrpg_core::dungeon::GenParams::default()
        };
        let free: Vec<Floor> = (0..60u64)
            .map(|s| zrpg_core::dungeon::generate(s, &tiny))
            .filter(Floor::way_on_stands_free)
            .collect();
        assert!(!free.is_empty(), "no floor too small for a pocket");
        floors.extend(free);
        let ring = dreamscape::measure_ring().expect("the ring");
        for floor in floors {
            let mut g = zrpg_core::Game::new(0);
            g.floor = floor.clone();
            g.player.pos = floor.stairs;
            g.player.facing = floor.stairs_dir;
            let lead = arch::lead(&g, None);
            let f = grid_dir(floor.stairs_dir);
            // How far along the way in from the way-on cell's centre the
            // glimpse stands, and what stands before it.
            let (card, before) = if floor.place == Place::Dream(zrpg_core::dream::SANCTUM) {
                let at = (ring.centre - cell_center(floor.stairs)).dot(f);
                (at, at)
            } else {
                let back = if floor.place == Place::Ruins {
                    RUINS_GATE_BACK
                } else {
                    DREAM_GATE_BACK
                };
                let plane = 0.5 - back - ways::GATE_DEPTH * 0.5;
                (plane, plane - ways::GATE_DEPTH * 0.5)
            };
            assert!(
                lead.reach <= arch::REACH_STANDING + 1e-4,
                "{:?}",
                floor.place
            );
            // The eye stands a quarter cell behind its pose; its near plane
            // a little before it.
            let eye = lead.reach - crate::view::EYE_BACK + 0.05;
            assert!(
                eye < before - 0.02 && eye < card,
                "{:?}: the eye reaches {eye}, the arch stands at {before}",
                floor.place
            );
        }
    }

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
                let plain = LevelGeometry::dress_map(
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
                    Surface::Dressed => g.trims.positions.len(),
                };
                // (The Ember deep's caverns are spanned by nothing:
                // `depth::spans_rooms`.)
                if depth::spans_rooms(theme) {
                    assert!(count(&geo) > count(&plain), "{theme:?}: no bays built");
                }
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
            assert_eq!(
                ribbed > 0,
                depth::spans_rooms(theme),
                "{theme:?}: a room of ten cells has beams where its stage spans its rooms"
            );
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
            LevelGeometry::dress_map(&floor.map, Facing::North, seed, &d, Some(&rig), Some(&bays));
        (rig, geo)
    }

    #[test]
    fn the_ember_deeps_long_views_end_on_its_lava() {
        // Most walls that end a straight view of `LIT_END_VIEW` cells or
        // more down a passage take the Ember deep's panel (its lava welling
        // up through the rock's joints): a lit thing to walk toward. Never
        // where a torch might hang, and no other stage's dressing does it.
        for theme in Theme::ALL {
            let d = Dressing::for_theme(theme);
            assert_eq!(
                d.panels_end_views > 0,
                theme == Theme::EmberDeep,
                "{theme:?}"
            );
        }
        let d = Dressing::for_theme(Theme::EmberDeep);
        let (mut ends, mut lit) = (0, 0);
        for seed in 0..12u64 {
            let map =
                zrpg_core::dungeon::generate(seed, &zrpg_core::dungeon::GenParams::default()).map;
            for p in map.positions().filter(|&p| map.is_walkable(p)) {
                for dir in Facing::ALL.into_iter().filter(|&f| !map.is_walkable(p + f)) {
                    let face = dress_face(&map, p, dir, seed, &d);
                    let (cells, lanes) = view_onto(&map, p, dir);
                    if face.torch.is_some() {
                        assert!(!face.panel || cells < LIT_END_VIEW);
                        continue;
                    }
                    if cells >= LIT_END_VIEW && lanes > 0 {
                        ends += 1;
                        lit += face.panel as usize;
                    }
                }
            }
        }
        assert!(ends > 50, "{ends} long views");
        let share = lit as f32 / ends as f32;
        assert!(
            (0.6..0.9).contains(&share),
            "{lit} of {ends} long views end on lava"
        );
    }

    #[test]
    fn the_catacombs_rock_meets_the_floor_and_the_rock_overhead_with_no_trims() {
        // The catacombs run no skirting and no cornice: their cut rock
        // meets the floor and the rock overhead with only the joint's
        // shade. The other stages keep theirs. (The catacombs' ribs and
        // posts are their rock left standing, the trims' surface: all that
        // is laid in it is them.)
        for theme in Theme::ALL {
            let (rig, geo) = rigged(theme, 3);
            assert_eq!(
                depth::has_trims(theme),
                !matches!(theme, Theme::Catacombs | Theme::EmberDeep)
            );
            assert!(!geo.trims.positions.is_empty(), "{theme:?}");
            if theme != Theme::Catacombs {
                continue;
            }
            let bays = depth::plan(&room_floor(), 3, theme, &rig);
            let mut members = QuadBuilder::default();
            bays.build(&mut members, 3);
            assert_eq!(geo.trims.positions.len(), members.positions.len());
        }
    }

    #[test]
    fn the_catacombs_rock_shows_as_drawn_under_their_grade() {
        // The game keeps a quarter of the catacombs' painted colour, as
        // their props keep of theirs (`prop_view::gains`), so the caves'
        // stalagmites sit grey in the rock; the rock is painted with four
        // times its colour for it (tools/make_catacombs_stage.py). Under
        // the grade each surface is a dull grey-brown: some colour,
        // never the kit's old teal, never a saturated brown.
        let style = &STYLES[Theme::Catacombs as usize];
        assert!(
            style
                .saturation
                .iter()
                .all(|&s| s == wall_saturation(Theme::Catacombs))
        );
        let kit = &KITS[Theme::Catacombs as usize];
        let ceiling = kit.ceiling.expect("the catacombs draw their rock overhead");
        for (what, png, s) in [
            ("wall", kit.textures[0], style.saturation[0]),
            ("ground", kit.textures[1], style.saturation[1]),
            ("ceiling", ceiling, style.saturation[0]),
        ] {
            let colors = textures::opaque_colors(png);
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            let luma = mean.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            let shown = Vec3::splat(luma).lerp(mean, s);
            let lab = Oklaba::from(LinearRgba::rgb(shown.x, shown.y, shown.z));
            let (chroma, hue) = (lab.a.hypot(lab.b), lab.b.atan2(lab.a).to_degrees());
            assert!(
                (0.004..=0.04).contains(&chroma),
                "{what}: chroma {chroma:.3}"
            );
            // The rock overhead is mostly shade, which turns slate: only
            // the walls and the flags are held to the warm side.
            assert!(
                what == "ceiling" || (20.0..=110.0).contains(&hue),
                "{what}: hue {hue:.0}"
            );
        }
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
                            a.cell.manhattan(b.cell) >= rig::spacing(a.kind, b.kind),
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
            let mut crypt_ledges = 0;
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
                // Candle wax stands on its ledge, in the room, within the
                // ledge's reach of a wall, and only where a candle ledge
                // is: the crypt's.
                let ledges = geo
                    .fixtures
                    .iter()
                    .filter(|f| f.kind == Kind::CandleLedge)
                    .count();
                // The crypt's other wax is the stubs burning in its
                // recesses: set into the wall, past the room's edge, each
                // with a wick for a flame, and the stone round them drawn
                // by their light.
                let stubs = geo.stubs.len();
                // And the candles of its hanging rings, over the middle
                // of their cells, standing up from the ring into its
                // coffer.
                let rings: Vec<Vec3> = geo
                    .fixtures
                    .iter()
                    .filter(|f| f.kind == Kind::CandleRing)
                    .map(|f| cell_center(f.cell))
                    .collect();
                let on_ring = |p: &[f32; 3]| {
                    rings.iter().any(|c| {
                        (Vec3::from(*p) - *c).with_y(0.0).length() < at::RING_WIDTH * 0.5 + 0.03
                            && (at::RING_BOTTOM..at::RING_ROOF).contains(&p[1])
                    })
                };
                assert_eq!(
                    geo.wax.is_empty(),
                    ledges + stubs + rings.len() == 0,
                    "{theme:?}: wax"
                );
                assert!(
                    rings.is_empty() || theme == Theme::Crypt,
                    "{theme:?}: rings"
                );
                assert!(ledges == 0 || theme == Theme::Crypt, "{theme:?}: ledges");
                assert!(
                    stubs == 0 || matches!(theme, Theme::Crypt | Theme::Tombs | Theme::Catacombs),
                    "{theme:?}: stubs"
                );
                // What shows by candlelight: the stone round the stubs, and
                // a ring's iron.
                assert_eq!(
                    geo.candlelit.is_empty(),
                    stubs == 0 && rings.is_empty(),
                    "{theme:?}"
                );
                let mut in_wall = 0;
                for p in &geo.wax.positions {
                    if on_ring(p) {
                        continue;
                    }
                    if !inside(p) {
                        // A stub, in its recess: no deeper than a recess
                        // goes, between its sill and its head.
                        let deep = |c: f32| (0.7..1.0).contains(&c) || (11.0..11.3).contains(&c);
                        assert!(deep(p[0]) || deep(p[2]), "stub at {p:?}");
                        assert!((0.2..0.6).contains(&p[1]), "stub at {p:?}");
                        in_wall += 1;
                        continue;
                    }
                    // A ledge's candles, and the wax run down its lip (a
                    // hair proud of it, no further down than a candle's
                    // width or two).
                    let reach = at::LEDGE_DEPTH + 0.01;
                    let by_wall = |c: f32| c - 1.0 < reach || 11.0 - c < reach;
                    assert!(by_wall(p[0]) || by_wall(p[2]), "{p:?}");
                    let tallest = at::LEDGE_CANDLES.iter().map(|c| c.1).fold(0.0, f32::max);
                    assert!(
                        (at::LEDGE_TOP - 0.06..=at::LEDGE_TOP + tallest + 1e-5).contains(&p[1]),
                        "wax at {p:?}"
                    );
                }
                assert_eq!(in_wall > 0, stubs > 0, "{theme:?}: stubs' wax");
                crypt_ledges += ledges;
                built[3] += usize::from(!geo.candelabra.is_empty());
            }
            assert_eq!(crypt_ledges > 0, theme == Theme::Crypt, "{theme:?}: ledges");
            // Each stage builds its own fixtures, and only those: windows
            // end the haunted halls and are the fallen keep's accent; every
            // stage holds sconces (torches and candles, or the haunted
            // halls' candelabra) but the crypt, whose light is all candles
            // on ledges and in rings.
            let [vents, grates, windows, sconces] = built.map(|n| n > 0);
            assert_eq!(vents, theme == Theme::EmberDeep, "{theme:?}: vents");
            assert_eq!(grates, theme == Theme::Haunted, "{theme:?}: grates");
            assert_eq!(
                windows,
                matches!(theme, Theme::Haunted | Theme::FallenKeep),
                "{theme:?}: windows"
            );
            assert_eq!(sconces, theme != Theme::Crypt, "{theme:?}: sconces");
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
        // the middle of theirs (where the stage integrates, a panel is cut
        // on the floor's grid with a hem round it, `Shade::inset`: its
        // pieces together sit in the middle).
        for theme in Theme::ALL {
            let mut turned = 0;
            for seed in 0..12 {
                let (_, geo) = rigged(theme, seed);
                let mut bounds: std::collections::HashMap<GridPos, (Vec3, Vec3)> =
                    std::collections::HashMap::new();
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
                    }
                    let at = GridPos::new(cell.x.floor() as i32, cell.z.floor() as i32);
                    let b = bounds.entry(at).or_insert((Vec3::MAX, Vec3::MIN));
                    for c in &corners {
                        *b = (b.0.min(*c), b.1.max(*c));
                    }
                }
                if theme != Theme::Haunted {
                    for (at, (lo, hi)) in bounds {
                        let mid = (lo + hi) * 0.5;
                        let cell = Vec2::new(at.x as f32 + 0.5, at.y as f32 + 0.5);
                        assert!((mid.xz() - cell).length() < 1e-5, "{theme:?}: {at:?}");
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
        // halls; the fallen keep's votives are torches in sconces. Their
        // picture's candles: each wick's column holds wax whose top row is
        // where `rig::wicks` stands its flame, within a texel.
        for theme in Theme::ALL {
            for seed in 0..6 {
                let (_, geo) = rigged(theme, seed);
                let hung = !geo.candelabra.is_empty();
                if theme != Theme::Haunted {
                    assert!(!hung, "{theme:?}");
                    assert_eq!(geo.votive_torches, theme == Theme::FallenKeep, "{theme:?}");
                    if theme != Theme::FallenKeep {
                        assert!(geo.votives.is_empty(), "{theme:?}");
                    }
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
    fn the_haunted_halls_paint_their_own_ceiling() {
        // The haunted halls' kit has a ceiling of its own: a vault bay a
        // cell, 128 texels square, that tiles. (The crypt's is its own too,
        // a vault of two cells each way: `stage_kits_decode`.)
        let kit = &KITS[Theme::Haunted as usize];
        let image = textures::kit_image(kit.ceiling.expect("a vault of its own"), true);
        assert_eq!((image.width(), image.height()), (128, 128));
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
                // Panels only on a whole stretch of wall, or on one that
                // ends a long view where the stage sets them there.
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
                    if d.panels_end_views > 0 && view_onto(&map, p, dir).0 >= d.panels_end_views {
                        continue;
                    }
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
                let again = LevelGeometry::dress_map(
                    &map,
                    Facing::North,
                    seed,
                    &d,
                    Some(&rig),
                    Some(&bays),
                );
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
                let geo = LevelGeometry::dress_map(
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
    fn every_stage_painting_has_its_relief() {
        // `ZRPG_NORMALS=0` alone leaves the stone flat.
        assert!(relief_asked(None) && relief_asked(Some("1")) && relief_asked(Some("")));
        assert!(!relief_asked(Some("0")));
        // Each map is the size of the painting it lies under, texel on
        // texel, and reads as heights: one channel (its three alike), no
        // stone prouder of its face than cloth hangs (byte 235), and two
        // fifths or more of every map the face of its stone or prouder,
        // within a pit's depth of byte 204 (the least: the haunted halls'
        // blind arcade, whose lancets are set back, 41 in the hundred):
        // the relief is in the joints and the cuts, not all over.
        let check = |painting: &[u8], map: &[u8], what: &str| {
            let (painting, map) = (textures::embedded(painting), textures::embedded_linear(map));
            assert_eq!(
                (map.width(), map.height()),
                (painting.width(), painting.height()),
                "{what}"
            );
            assert!(
                !map.texture_descriptor.format.is_srgb(),
                "{what}: linear data"
            );
            let data = map.data.as_ref().expect("decoded");
            let mut flat = 0;
            for p in data.chunks_exact(4) {
                assert!(p[0] == p[1] && p[1] == p[2] && p[0] <= 235, "{what}: {p:?}");
                flat += (p[0] >= 190) as usize;
            }
            assert!(flat * 5 >= data.len() / 4 * 2, "{what}: {flat} flat texels");
        };
        for (kit, cut) in KITS.iter().zip(&NORMALS) {
            for (i, role) in ["wall", "ground", "structure", "detail"].iter().enumerate() {
                check(
                    kit.textures[i],
                    cut.textures[i],
                    &format!("{} {role}", kit.id),
                );
            }
            assert_eq!(kit.ceiling.is_some(), cut.ceiling.is_some(), "{}", kit.id);
            if let (Some(painting), Some(map)) = (kit.ceiling, cut.ceiling) {
                check(painting, map, &format!("{} ceiling", kit.id));
            }
        }
        check(
            stage_kits::HAUNTED_WALL2,
            stage_normals::HAUNTED_WALL2,
            "wall2",
        );
        check(
            stage_kits::HAUNTED_GRATE,
            stage_normals::HAUNTED_GRATE,
            "grate",
        );
    }

    #[test]
    fn stage_kits_decode() {
        let size = |png: &[u8]| {
            let image = textures::embedded(png);
            (image.width(), image.height())
        };
        for (kit, theme) in KITS.iter().zip(Theme::ALL) {
            // Panels and the arch are a cell's: 128 px square. A tiling
            // painting covers as many cells as the stage lays it on
            // (`depth::Paintings`), at 128 px a cell: a wall along its
            // length (it is one cell high), a floor or a ceiling both ways.
            let n = depth::paintings(theme);
            let (wall, ground, ceiling) = (n.wall as u32, n.ground as u32, n.ceiling as u32);
            // (A panel drawn on the wall's painting covers as many of its
            // cells as `depth::detail_cells` says: the crypt's ledger both.)
            assert_eq!(size(kit.arch), (128, 128), "{}", kit.id);
            let detail = depth::detail_cells(theme);
            assert_eq!(size(kit.textures[3]), (128 * detail, 128), "{}", kit.id);
            if detail > 1 {
                assert_eq!(detail, wall, "{}: a panel on both cells", kit.id);
            }
            // The structure is a cell's too; dressed stone drawn for a
            // stage's members (the crypt's) is a cell of it at twice the
            // texels, since a member is often the nearest thing in view.
            let dressed = depth::surface_of(theme) == Surface::Dressed;
            let side = if dressed { 256 } else { 128 };
            assert_eq!(size(kit.textures[2]), (side, side), "{}", kit.id);
            assert_eq!(size(kit.textures[0]), (128 * wall, 128), "{}: wall", kit.id);
            assert_eq!(
                size(kit.textures[1]),
                (128 * ground, 128 * ground),
                "{}: ground",
                kit.id
            );
            // Only a stage whose stone is drawn for it (the crypt, the
            // haunted halls, the tombs, the catacombs, the Ember deep) has a
            // ceiling of its own; the others cut theirs from the kit's four.
            assert_eq!(
                kit.ceiling.is_some(),
                matches!(
                    theme,
                    Theme::Crypt
                        | Theme::Haunted
                        | Theme::Tombs
                        | Theme::Catacombs
                        | Theme::EmberDeep
                ),
                "{}: ceiling",
                kit.id
            );
            if let Some(png) = kit.ceiling {
                assert_eq!(
                    size(png),
                    (128 * ceiling, 128 * ceiling),
                    "{}: ceiling",
                    kit.id
                );
            }
            assert!(
                (0.17..=1.0).contains(&kit.trim_band),
                "{}: trim band",
                kit.id
            );
        }
        for png in [stage_kits::VINES, stage_kits::FERN] {
            let image = textures::embedded(png);
            assert_eq!((image.width(), image.height()), (64, 64));
        }
    }

    #[test]
    fn the_crypts_ledger_faces_step_with_its_walls() {
        // The crypt's ledger is drawn over both cells of its wall's
        // painting, and a face carved with one shows the cell its place
        // along the wall gives it, as a plain face there would: its stones
        // run on from its neighbours' either way. Elsewhere a panel is one
        // cell, the same on every face.
        for theme in Theme::ALL {
            assert_eq!(
                depth::detail_cells(theme),
                if theme == Theme::Crypt { 2 } else { 1 }
            );
        }
        let mut faces = 0;
        for seed in 0..12 {
            let (rig, geo) = rigged(Theme::Crypt, seed);
            let floor = room_floor();
            let bays = depth::plan(&floor, seed, Theme::Crypt, &rig);
            let shade = Shade::new(&floor.map, &bays, seed, &rig).unwrap();
            let quads = geo.walls[3]
                .positions
                .chunks(4)
                .zip(geo.walls[3].uvs.chunks(4));
            for ((ps, uvs), ns) in quads.zip(geo.walls[3].normals.chunks(4)) {
                let center = ps.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 4.0;
                let (p, dir) = wall_of(center, Vec3::from(ns[0]));
                let du = shade.face_du(p, dir);
                for uv in uvs {
                    assert!(
                        (du - 1e-4..=du + 1.0 + 1e-4).contains(&uv[0]),
                        "seed {seed}: {p:?} {dir:?} at U {} (its cell {du})",
                        uv[0]
                    );
                }
                faces += 1;
            }
        }
        assert!(faces > 0, "no ledger faces");
    }

    #[test]
    fn the_crypts_grave_slab_is_its_walls_own_stone() {
        // The crypt's panel picture is a cell of its wall with a ledger
        // stone set into the middle three courses (`LEDGER`): its other
        // rows are the wall's first metre, texel for texel, and every texel
        // is one of the wall's own colours. The slab is ringed by a joint
        // as dark as the wall's, and inside it the border's inner edge is
        // shaded along the top and the left (where the field is sunk under
        // it): a dark line most of the slab's width, and one most of its
        // height. Gained as a panel, the slab is 0.85 to 1.1 times the
        // wall's light; set into the floor, 0.6 to 1.05 times the ground's;
        // and its hue is the wall's.
        let kit = &KITS[Theme::Crypt as usize];
        let gain = &STYLES[Theme::Crypt as usize].gain;
        let rgb = |png: &[u8]| {
            let image = textures::embedded(png);
            let w = image.width() as usize;
            let data = image.data.expect("decoded image has data");
            (
                w,
                data.chunks_exact(4)
                    .map(|p| [p[0], p[1], p[2]])
                    .collect::<Vec<[u8; 3]>>(),
            )
        };
        let ((ww, wall), (_, ground), (dw, detail)) = (
            rgb(kit.textures[0]),
            rgb(kit.textures[1]),
            rgb(kit.textures[3]),
        );
        let lin = |c: u8| {
            let c = c as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let rgb_lin = |p: &[u8; 3]| Vec3::new(lin(p[0]), lin(p[1]), lin(p[2]));
        let lum = |p: &[u8; 3]| rgb_lin(p).dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let mean = |px: &[[u8; 3]]| px.iter().map(rgb_lin).sum::<Vec3>() / px.len() as f32;
        // Both cells of the wall's painting, a slab in each (a ledger face
        // steps through them as the wall's faces do): the picture is the
        // wall's width, and every texel but the slab's and those of the
        // stones it cuts (within a few texels of it) is the wall's own, so
        // its courses keep the wall's stones and perpends right up to it.
        assert_eq!(dw, ww, "the wall's two cells");
        let [lx0, y0, lx1, y1] = LEDGER.map(|v| v as usize);
        let at = |x: usize, y: usize| &detail[y * dw + x];
        let near_a_slab = |x: usize| {
            (0..dw / 128).any(|c| (lx0 + 128 * c).saturating_sub(6) <= x && x <= lx1 + 128 * c + 6)
        };
        for y in 0..detail.len() / dw {
            for x in (0..dw).filter(|&x| y < y0 || y > y1 || !near_a_slab(x)) {
                assert_eq!(at(x, y), &wall[y * ww + x], "({x}, {y}): not the wall's");
            }
        }
        let colours: std::collections::HashSet<[u8; 3]> = wall.iter().copied().collect();
        assert!(
            detail.iter().all(|p| colours.contains(p)),
            "a colour not the wall's"
        );
        // The joint: no lighter than the wall's joints (its two darkest
        // tones: a joint, and where two cross).
        let mut tones: Vec<f32> = colours.iter().map(lum).collect();
        tones.sort_by(f32::total_cmp);
        let joint = tones[1] + 1e-6;
        for (x0, x1) in (0..dw / 128).map(|c| (lx0 + 128 * c, lx1 + 128 * c)) {
            for x in x0..=x1 {
                assert!(
                    lum(at(x, y0)) <= joint && lum(at(x, y1)) <= joint,
                    "the joint at {x}"
                );
            }
            for y in y0..=y1 {
                assert!(
                    lum(at(x0, y)) <= joint && lum(at(x1, y)) <= joint,
                    "the joint at {y}"
                );
            }
            let slab: Vec<[u8; 3]> = (y0..=y1)
                .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
                .map(|(x, y)| *at(x, y))
                .collect();
            let slab_mean = mean(&slab);
            let middle = slab_mean.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            // The border's inner edge: a row in the slab's upper quarter, and a
            // column in its left quarter, dark most of the way along.
            let dark = |texels: &mut dyn Iterator<Item = &[u8; 3]>| {
                let all: Vec<f32> = texels.map(lum).collect();
                all.iter().filter(|&&l| l < middle * 0.7).count() as f32 / all.len() as f32
            };
            let (w, h) = (x1 - x0, y1 - y0);
            let top = (y0 + 2..y0 + h / 4)
                .map(|y| dark(&mut (x0 + 2..x1 - 1).map(|x| at(x, y))))
                .fold(0.0, f32::max);
            let left = (x0 + 2..x0 + w / 4)
                .map(|x| dark(&mut (y0 + 2..y1 - 1).map(|y| at(x, y))))
                .fold(0.0, f32::max);
            assert!(
                top > 0.6 && left > 0.6,
                "the border's inner edge: {top} {left}"
            );
            let luma = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            let on_wall = luma(slab_mean) * gain.detail / (luma(mean(&wall)) * gain.wall);
            let on_floor = luma(slab_mean) * gain.inset / (luma(mean(&ground)) * gain.ground);
            assert!((0.85..=1.1).contains(&on_wall), "on a wall: {on_wall}");
            assert!((0.6..=1.05).contains(&on_floor), "in a floor: {on_floor}");
            // The same hue (OKLab), as painted.
            let hue = |c: Vec3| {
                let lms = Vec3::new(
                    0.412_221_5 * c.x + 0.536_332_5 * c.y + 0.051_446 * c.z,
                    0.211_903_5 * c.x + 0.680_699_5 * c.y + 0.107_397 * c.z,
                    0.088_302_5 * c.x + 0.281_718_8 * c.y + 0.629_978_7 * c.z,
                )
                .map(f32::cbrt);
                let a = 1.977_998_5 * lms.x - 2.428_592_2 * lms.y + 0.450_593_7 * lms.z;
                let b = 0.025_904 * lms.x + 0.782_771_8 * lms.y - 0.808_675_8 * lms.z;
                b.atan2(a).to_degrees()
            };
            let gap = (hue(slab_mean) - hue(mean(&wall))).abs();
            assert!(gap.min(360.0 - gap) < 10.0, "hue {gap}");
        }
    }

    #[test]
    fn the_crypts_members_are_cut_clear_of_the_bed_joints() {
        // The crypt's ribs, pilasters and posts, like its trims, show its
        // dressed stone running along them, texel for texel, from the
        // trims' band up. A member up to 0.19 wide (a pilaster is 0.18)
        // reads rows that lie inside one course: none is a bed joint,
        // which would run down a pilaster as a dark line.
        let kit = &KITS[Theme::Crypt as usize];
        assert_eq!(
            kit.trim_band, 0.5,
            "the band the members' rows are counted from"
        );
        assert!(!kit.trim_from_wall);
        let stone = textures::embedded(kit.textures[2]);
        let (w, h) = (stone.width() as usize, stone.height() as usize);
        let data = stone.data.as_ref().unwrap();
        let rows: Vec<f32> = (0..h)
            .map(|y| {
                let row = &data[y * w * 4..(y + 1) * w * 4];
                row.chunks_exact(4)
                    .map(|p| p[0] as f32 + p[1] as f32 + p[2] as f32)
                    .sum::<f32>()
                    / w as f32
            })
            .collect();
        let mut sorted = rows.clone();
        sorted.sort_by(f32::total_cmp);
        let (darkest, median) = (sorted[0], sorted[h / 2]);
        // The stone does have bed joints: rows far darker than its blocks.
        assert!(darkest < median * 0.6, "{darkest} against {median}");
        assert_eq!(depth::surface_of(Theme::Crypt), Surface::Dressed);
        let mut read = std::collections::BTreeSet::new();
        for step in 1..=38 {
            let across = step as f32 * 0.005;
            let [_, v] = Surface::Dressed.uv(0.3, across);
            let y = ((v * h as f32) as usize).min(h - 1);
            // (A block's shaded foot is darker than its face, a joint far
            // darker than either.)
            assert!(
                rows[y] > median * 0.65,
                "a member {across} wide reads row {y}, a joint ({} against {median})",
                rows[y]
            );
            read.insert(y);
        }
        // And more than a row or two of it: a member has a face.
        assert!(read.len() >= 16, "{} rows", read.len());
        // The trims read the same band (`add_trim`: V runs up from 0.5).
        for step in 1..=26 {
            let y = (((0.5 - step as f32 * 0.005) * h as f32) as usize).min(h - 1);
            assert!(rows[y] > median * 0.65, "a trim reads row {y}, a joint");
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
            // Lava drawn into a painting is light, not paint (`lava_mask`
            // makes it glow): the piece's hue is its rock's, the hot texels
            // left out.
            let of = |r: Role, gain: f32| {
                let png = kit.textures[r as usize];
                let piece = if style.lava_glow > 0.0 {
                    Piece::from_colors(
                        texels(png)
                            .1
                            .iter()
                            .map(|c| Vec3::from_array(*c))
                            .filter(|&c| vent_crack(c) == 0.0)
                            .map(|c| c.map(srgb_to_linear) * gain)
                            .collect(),
                    )
                } else {
                    Piece::of(png, gain)
                };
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
    fn foliage_takes_its_hosts_value_and_hue() {
        use crate::piece_rule::*;
        for theme in integrated() {
            let (kit, style, d) = (
                &KITS[theme as usize],
                &STYLES[theme as usize],
                Dressing::for_theme(theme),
            );
            let sat = style.saturation[Role::Wall as usize];
            // As the stage draws them (`foliage_image`), in its tint.
            let leaves = |png: &[u8], host: Role| {
                let tint = Vec3::from_array(style.foliage.to_linear().to_f32_array_no_alpha());
                let image = foliage_image(theme, png, host);
                let data = image.data.as_ref().expect("data");
                let side = (image.width() * image.height() * 4) as usize;
                let colors = data[..side]
                    .chunks_exact(4)
                    .filter(|p| p[3] >= 128)
                    .map(|p| {
                        let c = Color::srgb_u8(p[0], p[1], p[2]).to_linear();
                        Vec3::new(c.red, c.green, c.blue) * tint
                    });
                Piece::from_colors(colors.collect())
            };
            // A stage that keeps its ferns as they were (`depth::bakes_trims`:
            // the fallen keep's, unbaked) still paints them into their host.
            let fern = if depth::bakes_trims(theme) || FOLIAGE_INTO_HOST.contains(&theme) {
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
                let (piece, host) = (
                    leaves(png, host),
                    Piece::of(kit.textures[host as usize], gain),
                );
                let r = piece.lightness() / host.lightness();
                assert!(r <= FOLIAGE_MOST, "{theme:?} {what}: {r:.2} times its host");
                // Dried into its host: it takes its stone's light (never a
                // dark hole before a torch-lit wall, as the keep's bracken
                // painted only no lighter than its ground was), none of it
                // near black, and of its own colour only a dry olive-brown,
                // a little (the keep's bracken was a leaf green).
                if FOLIAGE_INTO_HOST.contains(&theme) {
                    assert!(
                        r >= FOLIAGE_LEAST * 0.9,
                        "{theme:?} {what}: {r:.2} of its host's light"
                    );
                    let dark = piece.lightness_at(0.02) / host.lightness();
                    assert!(
                        dark >= FOLIAGE_FLOOR * 0.9,
                        "{theme:?} {what}: its darkest at {dark:.2} of its host"
                    );
                    let (leaf, stone) =
                        (textures::oklab(piece.mean()), textures::oklab(host.mean()));
                    let own =
                        Vec2::new(leaf.y, leaf.z) - Vec2::new(stone.y, stone.z) / stone.x * leaf.x;
                    assert!(
                        own.length() <= 0.05 && own.length() >= 0.01,
                        "{theme:?} {what}: its own chroma {:.3}",
                        own.length()
                    );
                    let hue = own.to_angle().to_degrees();
                    assert!(
                        (hue - DRY_HUE.to_degrees()).abs() <= 20.0,
                        "{theme:?} {what}: its own hue {hue:.0}"
                    );
                }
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
        for theme in integrated().filter(|&t| depth::bakes_trims(t) && depth::has_trims(t)) {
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

    /// The fallen keep's torches left burning, with no light of the rig's,
    /// keep the vines off their walls as the rig's torches do.
    #[test]
    fn no_vines_grow_over_a_torch_left_burning() {
        let (theme, d) = (Theme::FallenKeep, Dressing::for_theme(Theme::FallenKeep));
        let (mut torches, mut would_grow) = (0, 0);
        for run in 0..40 {
            let Some(floor) = (1..=30)
                .map(|depth| Floor::for_depth(run, depth, &zrpg_core::GenParams::default()))
                .find(|f| f.stage.is_some_and(|s| s.theme == theme))
            else {
                continue;
            };
            let rig = rig::plan(&floor, run, theme);
            let bays = depth::plan(&floor, run, theme, &rig);
            let (map, dir) = (&floor.map, floor.stairs_dir);
            let geo = LevelGeometry::dress_map(map, dir, run, &d, Some(&rig), Some(&bays));
            for face in &geo.votives {
                assert!(
                    !geo.taken.vines.contains(face),
                    "run {run}: vines at {face:?}"
                );
                torches += 1;
                would_grow += (roll(run, face.0, 20 + face.1 as u64) < d.vines) as u32;
            }
        }
        assert!(torches > 0 && would_grow > 0, "{torches} {would_grow}");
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

    #[test]
    fn only_the_ember_deeps_lava_glows() {
        // The Ember deep's lava is the one hot colour drawn in its rock
        // (tools/make_ember_stage.py): its seam panel glows by it, and a
        // vein of it low in one metre of its four of wall, the drums round
        // each lit by it; nothing in its plates, roof or members is
        // hot enough to (`lava_mask`), and the wall's vein is small, the
        // accent kept rare. No other stage's paintings glow at all.
        let hot = |png: &[u8]| {
            texels(png)
                .1
                .iter()
                .filter(|c| vent_crack(Vec3::from_array(**c)) > 0.0)
                .count()
        };
        let kit = &KITS[Theme::EmberDeep as usize];
        let ceiling = kit.ceiling.expect("the Ember deep draws its roof");
        for (what, png) in [
            ("ground", kit.textures[1]),
            ("structure", kit.textures[2]),
            ("ceiling", ceiling),
        ] {
            assert_eq!(hot(png), 0, "{what}: hot texels");
        }
        let (vein, all) = (hot(kit.textures[0]), texels(kit.textures[0]).1.len());
        assert!(vein > 0, "the wall's vein glows");
        assert!(vein * 50 < all, "{vein} of the wall's {all} texels glow");
        let seam = hot(kit.textures[3]);
        assert!(seam > 4 * vein, "the seam glows: {seam} hot texels");
        for theme in Theme::ALL {
            let glow = STYLES[theme as usize].lava_glow;
            assert_eq!(glow > 0.0, theme == Theme::EmberDeep, "{theme:?}");
        }
    }

    #[test]
    fn the_ember_deeps_torch_iron_is_of_its_rock() {
        // The ember deep's torch iron is blackened and warm, of its
        // basalt's hue family, never the bare grey iron that read as a cold
        // panel; every other stage's is as painted.
        let [r, g, b, _] = sconce_tint(Theme::EmberDeep).to_srgba().to_f32_array();
        assert!(r > g && g > b, "{r} {g} {b}");
        assert!(r < 0.8, "darker than the paint: {r}");
        for theme in Theme::ALL.into_iter().filter(|t| *t != Theme::EmberDeep) {
            assert_eq!(sconce_tint(theme), Color::WHITE, "{theme:?}");
        }
    }

    #[test]
    fn the_ember_deeps_props_burn_only_where_they_glow() {
        // A prop of the ember deep that does not glow carries no bright
        // lava of its own (an orange crack at a column's foot that no light
        // in the place explains read as a sticker): its hot paint is
        // cooled to crust (tools/make_props.py, "crust"). Its ember beds
        // and vent, which glow, keep theirs.
        let sheet = crate::prop_sheets::SHEETS
            .iter()
            .find(|s| s.place == "ember")
            .expect("the ember deep has props");
        let image = textures::embedded(sheet.png);
        let w = image.width() as usize;
        let data = image.data.expect("decoded image has data");
        for art in sheet.props {
            let [x, y, aw, ah] = art.rect.map(|v| v as usize);
            let (mut solid, mut hot) = (0, 0);
            for row in y..y + ah {
                for col in x..x + aw {
                    let p = &data[(row * w + col) * 4..][..4];
                    if p[3] < 128 {
                        continue;
                    }
                    solid += 1;
                    let c = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0;
                    hot += usize::from(vent_crack(c) > 0.6);
                }
            }
            if art.glows {
                assert!(hot * 100 > solid, "{}: {hot} of {solid} hot", art.name);
            } else {
                assert!(
                    hot * 500 < solid.max(1),
                    "{}: {hot} of {solid} hot",
                    art.name
                );
            }
        }
    }

    /// A picture's texels as linear-free colours in 0..1, and its width.
    fn texels(png: &[u8]) -> (usize, Vec<[f32; 3]>) {
        let image = textures::embedded(png);
        let w = image.width() as usize;
        let data = image.data.expect("decoded image has data");
        (
            w,
            data.chunks_exact(4)
                .map(|p| [p[0], p[1], p[2]].map(|c| c as f32 / 255.0))
                .collect(),
        )
    }

    /// How far apart column `a` of one picture and column `b` of another
    /// are, on average over their rows and channels.
    fn column_gap(
        (wa, pa): &(usize, Vec<[f32; 3]>),
        a: usize,
        (wb, pb): &(usize, Vec<[f32; 3]>),
        b: usize,
    ) -> f32 {
        let rows = pa.len() / wa;
        (0..rows)
            .map(|y| {
                let (x, z) = (pa[y * wa + a], pb[y * wb + b]);
                (0..3).map(|c| (x[c] - z[c]).abs()).sum::<f32>() / 3.0
            })
            .sum::<f32>()
            / rows as f32
    }

    /// A picture's own step from one column to the next, on average.
    fn column_step(pic: &(usize, Vec<[f32; 3]>)) -> f32 {
        let w = pic.0;
        (0..w - 1)
            .map(|x| column_gap(pic, x, pic, x + 1))
            .sum::<f32>()
            / (w - 1) as f32
    }

    /// A seam no more marked than the picture's own grain.
    const SEAM_MOST: f32 = 1.25;

    #[test]
    fn wall_paintings_wrap() {
        // Every stage's wall painting runs on from its last column into its
        // first as from any column into the next: the courses and the
        // stones' tones carry across every cell edge where the painting
        // starts again.
        let mut walls: Vec<(String, &[u8])> = KITS
            .iter()
            .map(|k| (k.id.to_owned(), k.textures[0]))
            .collect();
        walls.push((
            "gothic-night-castle wall2".to_owned(),
            stage_kits::HAUNTED_WALL2,
        ));
        for (id, png) in walls {
            let pic = texels(png);
            let w = pic.0;
            let seam = column_gap(&pic, w - 1, &pic, 0);
            let step = column_step(&pic);
            assert!(
                seam <= SEAM_MOST * step,
                "{id}: its edge is {:.2} its step",
                seam / step
            );
        }
    }

    /// The pairs of pictures that can meet at a flush edge and do not yet
    /// share their edges (the places' own variants and panels): a ratchet,
    /// the list shrinks as each is drawn to its wall's edge.
    const SEAMS_KNOWN: &[(Theme, &str)] = &[
        (Theme::Tombs, "detail"),
        (Theme::Haunted, "wall2"),
        (Theme::Haunted, "structure"),
        (Theme::FallenKeep, "structure"),
        (Theme::FallenKeep, "detail"),
    ];

    #[test]
    fn wall_pictures_share_their_edges() {
        // A face laid whole beside a plain one (a stage's second wall, its
        // structure faces, its carved panels where they are not set in) meets
        // the wall's painting at whichever cell of it the plain face shows:
        // there, each way, the seam is no more marked than the grain.
        let mut seams: Vec<(Theme, &str)> = Vec::new();
        for theme in Theme::ALL {
            let (kit, d) = (&KITS[theme as usize], Dressing::for_theme(theme));
            let wall = texels(kit.textures[0]);
            let mut faces: Vec<(&str, &[u8])> = Vec::new();
            if theme == Theme::Haunted {
                faces.push(("wall2", stage_kits::HAUNTED_WALL2));
            }
            if d.cracked > 0.0 {
                faces.push(("structure", kit.textures[2]));
            }
            if d.carved > 0.0 && depth::panel_form(theme) != PanelForm::Recessed {
                faces.push(("detail", kit.textures[3]));
            }
            let (ww, wall_step) = (wall.0, column_step(&wall));
            for (what, png) in faces {
                let face = texels(png);
                let (fw, face_step) = (face.0, column_step(&face));
                let meets = if fw > 128 {
                    // Drawn over the painting's cells, it steps through them
                    // as the wall does: each of its cells meets the wall's
                    // cells either side as the wall's own would.
                    assert_eq!(fw, ww, "{theme:?} {what}: the wall's cells");
                    (0..fw / 128).all(|k| {
                        let (first, last) = (k * 128, k * 128 + 127);
                        let into = column_gap(&wall, (first + ww - 1) % ww, &face, first);
                        let out = column_gap(&face, last, &wall, (last + 1) % ww);
                        into <= SEAM_MOST * wall_step && out <= SEAM_MOST * face_step
                    })
                } else {
                    (0..ww / 128).all(|k| {
                        let cell = k * 128;
                        let into = column_gap(&wall, cell + fw - 1, &face, 0);
                        let out = column_gap(&face, fw - 1, &wall, cell);
                        into <= SEAM_MOST * wall_step && out <= SEAM_MOST * face_step
                    })
                };
                if !meets {
                    seams.push((theme, what));
                }
            }
        }
        assert_eq!(seams, SEAMS_KNOWN, "the pictures that meet with a seam");
    }

    /// Whether the point (u, y) of a wall plane (`left` its left end on the
    /// floor, `r` along it, `f` into it) lies behind one of `quads` standing
    /// on that plane, no further out than a trim (as seen square on).
    fn covered(quads: &[[Vec3; 4]], (left, r, f): (Vec3, Vec3, Vec3), at: Vec2) -> bool {
        let flat = |q: Vec3| {
            let w = q - left;
            (Vec2::new(w.dot(r), w.y), w.dot(f))
        };
        let inside = |a: Vec2, b: Vec2, c: Vec2| {
            if (b - a).perp_dot(c - a).abs() < 1e-8 {
                return false;
            }
            let s = |p: Vec2, q: Vec2| (q - p).perp_dot(at - p);
            let (x, y, z) = (s(a, b), s(b, c), s(c, a));
            (x >= -1e-6 && y >= -1e-6 && z >= -1e-6) || (x <= 1e-6 && y <= 1e-6 && z <= 1e-6)
        };
        quads.iter().any(|q| {
            let p = q.map(flat);
            p.iter().all(|&(_, d)| (-0.1..1e-4).contains(&d))
                && p.iter().any(|&(_, d)| d < -1e-3)
                && (inside(p[0].0, p[1].0, p[2].0) || inside(p[0].0, p[2].0, p[3].0))
        })
    }

    /// Where a stage runs its cornice over its doorways (the haunted
    /// halls), over each haunch of every doorway built in a room's wall the
    /// cornice runs on from the wall beside it and dies into the ring of
    /// the head: the band it covers on the walls, between its soffit and
    /// the ceiling, is covered there from the arris to the top of the ring
    /// (no head face shows in it), and nothing of it stands in front of the
    /// ring's stone below that.
    #[test]
    fn the_cornice_dies_into_a_doorways_ring() {
        let params = zrpg_core::dungeon::GenParams::default();
        let (mut doors, mut seen) = (0, 0);
        for run in 0..12 {
            for depth in [3, 8, 13, 18, 23, 28] {
                let floor = Floor::for_depth(run, depth, &params);
                let theme = floor.stage.expect("a stage").theme;
                if !depth::cornice_over_doorways(theme) {
                    continue;
                }
                let seed = rig::floor_seed(run, depth);
                let rig = rig::plan(&floor, seed, theme);
                let bays = depth::plan(&floor, seed, theme, &rig);
                let shade = Shade::new(&floor.map, &bays, seed, &rig).unwrap();
                let geo = LevelGeometry::dress(
                    &floor.map,
                    &bays.ways,
                    seed,
                    &Dressing::for_theme(theme),
                    Some(&rig),
                    Some(&bays),
                    Some(LinearRgba::WHITE),
                );
                let trims: Vec<[Vec3; 4]> = geo
                    .mouldings
                    .chunks(4)
                    .map(|q| [q[0], q[1], q[2], q[3]])
                    .collect();
                for m in &bays.mouths {
                    let ring = shade.door_ring(m.cell, m.dir).expect("its ring");
                    let (f, r) = (grid_dir(m.dir), grid_dir(m.dir.right()));
                    let plane = (cell_center(m.cell) + f * 0.5 - r * 0.5, r, f);
                    doors += 1;
                    for (k, side) in [m.dir.left(), m.dir.right()].into_iter().enumerate() {
                        let beside = m.cell + side;
                        if floor.map.is_walkable(beside) && floor.map.is_walkable(beside + m.dir) {
                            continue;
                        }
                        seen += 1;
                        // Where the corridor's wall carries on the room's,
                        // its cornice stands in the corner (square to this
                        // one, so not seen square on here).
                        let corner = if floor.map.is_walkable(beside) {
                            0.0
                        } else {
                            0.051
                        };
                        for y in [0.87, 0.9, 0.93, 0.96, 0.99] {
                            let reach = ring_reaches(ring, y, k == 0);
                            let edge = if k == 0 { corner } else { 1.0 - corner };
                            if (reach - edge) * (0.5 - edge) <= 0.0 {
                                continue;
                            }
                            for t in [0.02, 0.25, 0.5, 0.75, 0.95] {
                                let u = edge + (reach - edge) * t;
                                assert!(
                                    covered(&trims, plane, Vec2::new(u, y)),
                                    "run {run} depth {depth}: {m:?} bare at ({u}, {y})"
                                );
                            }
                        }
                    }
                    // Below the top of the ring, its stone shows.
                    for i in 0..=40 {
                        let u = i as f32 / 40.0;
                        let y = depth::height_at(ring, u) - 0.012;
                        if y > CORNICE_SOFFIT + 0.005 && y < 0.985 {
                            assert!(
                                !covered(&trims, plane, Vec2::new(u, y)),
                                "run {run} depth {depth}: {m:?} cornice on its ring at ({u}, {y})"
                            );
                        }
                    }
                }
            }
        }
        assert!(doors > 20 && seen > 30, "{doors} doorways, {seen} haunches");
    }

    /// The arches are kept: none of the place's dressing or decay (vines,
    /// ferns, carvings, a recess's candle-lit stone, a sconce, a window, a
    /// grate, a vent, an inset or a rug) lands on any arch's members, in
    /// front of its wall within its frame, on any stage floor. (Its props
    /// keep off the way on's cell, its mouth and the niche you arrive in:
    /// `props::tests::nothing_stands_on_what_is_taken`; soot and grime
    /// keep off its stone: `depth::tests::the_arches_stone_is_kept_free_of_decay`.)
    #[test]
    fn no_decay_lands_on_an_arch() {
        let params = zrpg_core::dungeon::GenParams::default();
        let mut arches = 0;
        for run in 0..8 {
            for depth in [3, 8, 13, 18, 23, 28] {
                let floor = Floor::for_depth(run, depth, &params);
                let theme = floor.stage.expect("a stage").theme;
                let seed = rig::floor_seed(run, depth);
                let rig = rig::plan(&floor, seed, theme);
                let bays = depth::plan(&floor, seed, theme, &rig);
                let d = Dressing::for_theme(theme);
                let geo = LevelGeometry::dress(
                    &floor.map,
                    &bays.ways,
                    seed,
                    &d,
                    Some(&rig),
                    Some(&bays),
                    Some(LinearRgba::WHITE),
                );
                let decay: [(&str, &QuadBuilder); 11] = [
                    ("vines", &geo.vines),
                    ("ferns", &geo.ferns),
                    ("carvings", &geo.walls[3]),
                    ("candle-lit stone", &geo.candlelit),
                    ("sconces", &geo.sconces),
                    ("candelabra", &geo.candelabra),
                    ("windows", &geo.windows),
                    ("grates", &geo.grates),
                    ("vents", &geo.vents),
                    ("insets", &geo.insets),
                    ("rugs", &geo.rug_shadows),
                ];
                for way in bays.ways.iter().filter(|w| !w.standing) {
                    arches += 1;
                    let style = depth::way_style(Some(theme));
                    let o = ways::opening(&style, way.grand, seed, way.cell);
                    let (f, r) = (grid_dir(way.dir), grid_dir(way.dir.right()));
                    let mid = cell_center(way.cell) + f * 0.5;
                    for (name, b) in decay {
                        for v in &b.positions {
                            let w = Vec3::from(*v) - mid;
                            let (u, y, d) = (w.dot(r), w.y, w.dot(f));
                            let on = u.abs() < o.hole
                                && (-0.01..=o.top + 0.01).contains(&y)
                                && (-(style.proud + 0.05)..-1e-4).contains(&d);
                            assert!(!on, "{theme:?} run {run} depth {depth}: {name} on {way:?}");
                        }
                    }
                }
            }
        }
        assert!(arches >= 80, "{arches}");
    }

    /// FNV-1a over a plan's words.
    fn digest(words: &str) -> u64 {
        words.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// `seed`'s run stood at the start of floor `depth`, nobody about.
    pub(crate) fn on_floor(seed: u64, depth: u32) -> Game {
        let mut g = Game::new(seed);
        if depth > 1 {
            g.depth = depth;
            g.floor = zrpg_core::Floor::for_depth(seed, depth, &g.params);
            g.player.pos = g.floor.start;
            g.player.facing = g.floor.start_facing;
        }
        g.enemies.clear();
        g
    }

    /// An app with what making a level asks for, its materials loaded.
    pub(crate) fn making_app(game: Game) -> App {
        let mut app = crate::testing::app(game);
        app.add_plugins((
            TaskPoolPlugin::default(),
            bevy::asset::AssetPlugin::default(),
        ))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<GradedMaterial>()
        .add_systems(
            Startup,
            (
                load_materials,
                crate::ruins::load,
                crate::dreamscape::load,
                crate::lighting::load_assets,
            ),
        );
        app.world_mut().run_schedule(Startup);
        app
    }

    /// Each of the first floors of two runs (the ruins, stages, dreams, the
    /// sanctum), planned and made, to the bit as they were planned before
    /// any of it was planned a step at a time.
    #[test]
    fn levels_are_planned_to_the_bit_as_they_always_were() {
        use bevy::ecs::system::RunSystemOnce;
        let mut got = Vec::new();
        for seed in [5u64, 11] {
            for depth in 1..=9 {
                let mut app = making_app(on_floor(seed, depth));
                let words = app
                    .world_mut()
                    .run_system_once(|run: Res<Run>, mut make: LevelMaking| {
                        let mut plan = plan_level(&run, arch::ArchLeadsTo::default(), &mut make);
                        plan.finish(&mut make);
                        plan.words(&make)
                    })
                    .unwrap();
                got.push((seed, depth, digest(&words)));
            }
        }
        eprintln!("{got:x?}");
        // The glimpse through an arch is painted in the next place's own
        // far dark (`glimpse_paints`: its haze's colour), which the
        // stages' darkness deepens (`atmosphere::Dark`, `ZRPG_AIR`): with
        // it on, the stage floors' plans differ from the old ones by that
        // paint and are pinned beside them; with `ZRPG_AIR=0` every plan
        // is the old one, to the bit.
        if crate::atmosphere::air_on() {
            assert_eq!(got, PINNED_PLANS_IN_THE_DARK);
        } else {
            assert_eq!(got, PINNED_PLANS);
        }
    }

    /// A level planned a step at a time (`Planning`), as it is made ahead
    /// of the step through, is the level planned at once, to the bit, over
    /// many short steps.
    #[test]
    fn a_level_planned_in_steps_is_the_level_planned_at_once() {
        use bevy::ecs::system::RunSystemOnce;
        for (seed, depth) in [(5u64, 1u32), (5, 2), (5, 3), (5, 8), (11, 3), (11, 8)] {
            let mut app = making_app(on_floor(seed, depth));
            let (at_once, stepped, steps, longest) = app
                .world_mut()
                .run_system_once(|run: Res<Run>, mut make: LevelMaking| {
                    let told = arch::ArchLeadsTo::default();
                    let mut plan = plan_level(&run, told, &mut make);
                    plan.finish(&mut make);
                    let at_once = plan.words(&make);
                    let mut planning = Planning::new(run.clone(), told, &make);
                    let mut took = Vec::new();
                    let mut plan = loop {
                        let began = std::time::Instant::now();
                        let done = planning.step(&mut make);
                        took.push(began.elapsed());
                        // What a long step was spent on (`ZRPG_SPANS=1`).
                        let spans = crate::spans::take();
                        if began.elapsed().as_secs_f32() > 0.002 && !spans.is_empty() {
                            eprintln!("  step {}: {spans:?}", took.len() - 1);
                        }
                        if let Some(plan) = done {
                            break plan;
                        }
                    };
                    plan.finish(&mut make);
                    (at_once, plan.words(&make), took.len(), took)
                })
                .unwrap();
            eprintln!(
                "{seed}/{depth}: {steps} steps; {}",
                crate::synth::tests::longest(&longest)
            );
            assert!(at_once == stepped, "{seed}/{depth}");
            if run_is_stage(seed, depth) {
                assert!(steps > 10, "{seed}/{depth}: {steps} steps");
            }
        }
    }

    fn run_is_stage(seed: u64, depth: u32) -> bool {
        on_floor(seed, depth).floor.stage.is_some()
    }

    const PINNED_PLANS: [(u64, u32, u64); 18] = [
        (5, 1, 0xe3b0afcf1b4b4f22),
        (5, 2, 0xb708cbeb4ae98253),
        (5, 3, 0x45087b4a1ba4f8f8),
        (5, 4, 0x8664ad7fcb498141),
        (5, 5, 0x109b2bcc59c67761),
        (5, 6, 0x8ea029cddfc35d9b),
        (5, 7, 0xe66f11a7eaa1c0ea),
        (5, 8, 0x1b2b98b157970a5a),
        (5, 9, 0xf32816251cfa760a),
        (11, 1, 0x045a1b1c124de3b2),
        (11, 2, 0xfe4a34ba5a832d6d),
        (11, 3, 0xcd53c10dddadeef8),
        (11, 4, 0x7d6c142b3bff0cba),
        (11, 5, 0x46cf8f9dea124395),
        (11, 6, 0x1fa2f18b97159c2d),
        (11, 7, 0x931059b953624dbe),
        (11, 8, 0x7f767d488ddf8f2c),
        (11, 9, 0x7dc32edd28131076),
    ];

    /// The same floors with the stages' darkness on (`ZRPG_AIR`, the
    /// default): the ruins' plans (depth 1) are the old ones; a stage
    /// floor's differs by its glimpse's paint alone.
    const PINNED_PLANS_IN_THE_DARK: [(u64, u32, u64); 18] = [
        (5, 1, 0xe3b0afcf1b4b4f22),
        (5, 2, 0x5cff71be078471a6),
        (5, 3, 0x785d115389194758),
        (5, 4, 0x071d97765b5d140c),
        (5, 5, 0xc7bd923e49bdee53),
        (5, 6, 0x57d78f13c69c2f21),
        (5, 7, 0xcb7aa713ac212af9),
        (5, 8, 0xb27a78b987ae230e),
        (5, 9, 0x1cc29bcdbfb3eebb),
        (11, 1, 0x045a1b1c124de3b2),
        (11, 2, 0x01f56090283d2ae4),
        (11, 3, 0xa3c862fae4542a38),
        (11, 4, 0x99531f23827d3464),
        (11, 5, 0xc845f4b2170b7e4f),
        (11, 6, 0x6a7945bd93c9d188),
        (11, 7, 0x32329717f9d30d7d),
        (11, 8, 0xd1cf4e07e74d8331),
        (11, 9, 0x6e1f50e63c1db0d2),
    ];
}
