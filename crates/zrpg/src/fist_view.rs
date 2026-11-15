//! The rune gauntlets as drawn: their sheets, the tables that play them and
//! the light they add. `weapon_view.rs` plays them (how a blow is timed and
//! seen is there); this is what it plays.
//!
//! The art is `tools/make_fist_view.py`'s, from frames of the owner's own
//! video (`tools/fist_view.json` names every cell and times every step).
//! Each hand is its own layer: a sheet of the hand's poses, a sheet of its
//! rune and one of its lightning, every cell 576 x 240 (the widest canvas's
//! width) and drawn centred across the canvas at its bottom, or centred up
//! and down on a canvas shorter than it. So on any canvas the fists land on
//! the centre, where a creature a square ahead stands, as in the video;
//! nothing is anchored at a corner and nothing moves in. On a canvas wider
//! than the cells (a small, very wide window) a forearm running off its
//! cell's outer edge is carried on along its own line ([`CARRY`]).
//!
//! Each hand rests lower and further out than painted, by its own offset
//! ([`REST`]); in the psionic state both rise into a raised guard instead
//! ([`GUARD`]), crackling with violet lightning round the fists in a
//! shuffled loop ([`CHARGED`]). On a canvas shorter than the cells the
//! resting hands keep the bottom edge they have on 240 rows ([`rest_lift`]),
//! while a blow still lands on the centre. The hands are lit by the place,
//! as every weapon is. The runes, the lightning and the sparks are light:
//! [`FistLight`] adds them to the picture (colour times alpha, in linear
//! light), never tinted, over the vignette as well as the hands.
//!
//! To keep the textures small (phones, the browser), each cell is cut to
//! what it shows and the cuts are packed into sheets of their own as they
//! load: a hand's 1728 x 1200 sheet of poses packs into one of a few hundred
//! rows, its runes into a strip.

use std::sync::Arc;

use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, Extent3d,
    RenderPipelineDescriptor, ShaderType, TextureDimension, TextureFormat,
};
use bevy::shader::ShaderRef;
use zrpg_core::Blow;

use crate::textures;
use crate::weapon_view::{Cut, Mask};

/// Every hand, rune and lightning cell's size.
pub const CELL: UVec2 = UVec2::new(576, 240);
/// Cells across each of those sheets.
const COLUMNS: u32 = 3;
/// The spark cells' size, and how many across their sheet.
pub const SPARK_CELL: UVec2 = UVec2::new(96, 96);
const SPARK_COLUMNS: u32 = 3;
/// How far a forearm running off its cell's outer edge is carried on past
/// it: what the widest canvas there is (768, a small window at one canvas
/// pixel to a window pixel) has over the cells, either side.
pub const CARRY: u32 = 96;
/// Packed sheets are at most this wide (WebGL2 promises 2048).
const PACK_WIDTH: u32 = 2048;
/// Put down, the hands go this far below the view.
const DROP_MARGIN: f32 = 4.0;
/// How opaque a pixel must be to count as the hand's.
const SOLID: u8 = 128;

/// The hands, left then right.
pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

/// The hand cells, in sheet order (both hands list the same poses).
pub mod pose {
    pub const IDLE: u8 = 0;
    pub const JAB_WIND: u8 = 1;
    pub const JAB_REACH: u8 = 2;
    pub const JAB_CONTACT: u8 = 3;
    pub const JAB_BACK: u8 = 4;
    pub const JAB_LOW: u8 = 5;
    pub const JAB_HOME: u8 = 6;
    /// The raised guard, fist upright: where the lightning crackles.
    pub const GUARD: u8 = 7;
    pub const GUARD_IN: u8 = 8;
    pub const CLOSE: u8 = 9;
    /// Both fists meeting at the centre.
    pub const PUNCH: u8 = 10;
    pub const PUNCH_BACK: u8 = 11;
    pub const PUNCH_LOW: u8 = 12;
    pub const COUNT: usize = 13;
}

/// Each hand's lightning cells: the double punch's cyan arcs, then the
/// charged guard's violet ones (drawn over the guard).
pub mod bolt {
    pub const ARCS_GUARD: u8 = 0;
    pub const ARCS_CLOSE: u8 = 1;
    pub const ARCS_PUNCH: u8 = 2;
    pub const ARCS_HOLD: u8 = 3;
    pub const PSI_A: u8 = 4;
    pub const PSI_B: u8 = 5;
    pub const PSI_C: u8 = 6;
    pub const PSI_D: u8 = 7;
    pub const PSI_E: u8 = 8;
    pub const PSI_F: u8 = 9;
    pub const PSI_G: u8 = 10;
    /// A dim beat: the glow on the iron only.
    pub const PSI_DIM: u8 = 11;
    pub const COUNT: usize = 12;
}

/// The spark burst's cells.
pub mod spark {
    pub const BALL: u8 = 0;
    pub const BURST: u8 = 1;
    pub const SCATTER: u8 = 2;
    pub const RING: u8 = 3;
    pub const RING_WIDE: u8 = 4;
    pub const EMBERS: u8 = 5;
    pub const COUNT: usize = 6;
}

/// What both hands show at one step of an attack: each hand's cell and its
/// lightning, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub hands: [u8; 2],
    pub bolts: [Option<u8>; 2],
}

const fn hands(left: u8, right: u8) -> Step {
    Step {
        hands: [left, right],
        bolts: [None, None],
    }
}

const fn both(cell: u8, arcs: u8) -> Step {
    Step {
        hands: [cell, cell],
        bolts: [Some(arcs), Some(arcs)],
    }
}

/// Every step of the gauntlets' attacks, as their timelines (in
/// `weapon_view.rs`) number them: the left jab 0-5, the right jab 6-11,
/// the double punch 12-17. A hand that does not swing shows its rest.
pub const STEPS: [Step; 18] = {
    use pose::*;
    [
        hands(JAB_WIND, IDLE),
        hands(JAB_REACH, IDLE),
        hands(JAB_CONTACT, IDLE),
        hands(JAB_BACK, IDLE),
        hands(JAB_LOW, IDLE),
        hands(JAB_HOME, IDLE),
        hands(IDLE, JAB_WIND),
        hands(IDLE, JAB_REACH),
        hands(IDLE, JAB_CONTACT),
        hands(IDLE, JAB_BACK),
        hands(IDLE, JAB_LOW),
        hands(IDLE, JAB_HOME),
        both(GUARD, bolt::ARCS_GUARD),
        hands(GUARD_IN, GUARD_IN),
        both(CLOSE, bolt::ARCS_CLOSE),
        both(PUNCH, bolt::ARCS_PUNCH),
        both(PUNCH_BACK, bolt::ARCS_HOLD),
        hands(PUNCH_LOW, PUNCH_LOW),
    ]
};

/// The hand cell each lightning cell was drawn round: drawn over another
/// cell (a lightning fist's flare), it moves with the fist.
pub const BOLT_HAND: [u8; bolt::COUNT] = {
    use pose::*;
    [
        GUARD, CLOSE, PUNCH, PUNCH_BACK, GUARD, GUARD, GUARD, GUARD, GUARD, GUARD, GUARD, GUARD,
    ]
};

/// Per attack (the left jab, the right, the double punch): the core's blow
/// it shows, and which hands leave their rest for it.
pub const BLOWS: [Blow; 3] = [Blow::LeftJab, Blow::RightJab, Blow::Heavy];
pub const SWINGS: [[bool; 2]; 3] = [[true, false], [false, true], [true, true]];
/// Where each attack's blow lands, in cell pixels: the swinging fist's tip
/// a little on along its way, or where both meet (the tool prints these).
/// The sparks burst here.
pub const CONTACT: [Vec2; 3] = [
    Vec2::new(304.0, 127.0),
    Vec2::new(292.0, 129.0),
    Vec2::new(289.0, 131.0),
];

/// How far right and down of where it was painted each hand rests, in
/// canvas pixels: low and out at its side, the fist and its rune in view,
/// clear of the HUD's columns.
pub const REST: [Vec2; 2] = [Vec2::new(-18.0, 58.0), Vec2::new(18.0, 57.0)];
/// And in the psionic state, the raised guard's: in a little and down, so
/// the fists crackle low in view and keep clear of the HUD too (by 2 px
/// at least, on every canvas, swaying, as the rest does).
pub const GUARD: [Vec2; 2] = [Vec2::new(14.0, 46.0), Vec2::new(-14.0, 46.0)];

/// Where each hand cell's fist is, in cell pixels (the manifest's, from
/// the video): a change of rest pose keeps the fist where it was.
pub const FISTS: [[Vec2; pose::COUNT]; 2] = [
    [
        Vec2::new(228.2, 156.8),
        Vec2::new(241.5, 146.8),
        Vec2::new(251.5, 133.5),
        Vec2::new(278.2, 133.5),
        Vec2::new(274.8, 136.8),
        Vec2::new(249.8, 148.5),
        Vec2::new(234.8, 156.8),
        Vec2::new(195.8, 130.8),
        Vec2::new(209.8, 136.8),
        Vec2::new(248.2, 156.8),
        Vec2::new(268.2, 123.8),
        Vec2::new(253.2, 140.2),
        Vec2::new(236.5, 157.2),
    ],
    [
        Vec2::new(354.8, 160.2),
        Vec2::new(341.5, 160.2),
        Vec2::new(331.5, 143.5),
        Vec2::new(308.2, 133.5),
        Vec2::new(328.2, 141.8),
        Vec2::new(346.5, 153.5),
        Vec2::new(341.5, 156.8),
        Vec2::new(380.8, 132.8),
        Vec2::new(361.5, 136.8),
        Vec2::new(328.2, 156.8),
        Vec2::new(313.2, 123.8),
        Vec2::new(321.5, 141.8),
        Vec2::new(346.5, 158.8),
    ],
];

/// The charged guard: both hands in the raised guard, each with lightning
/// round the fist from different frames in a shuffled order with uneven
/// holds, dim beats (the glow on the iron) among them, so it never visibly
/// repeats and neither hand is ever dark (a hand whose rune is lit
/// crackles in the rune's cyan, so the string shows in the guard too):
/// (each hand's bolts, seconds).
pub const CHARGED: [([u8; 2], f32); 11] = {
    use bolt::*;
    [
        ([PSI_D, PSI_B], 0.06),
        ([PSI_B, PSI_DIM], 0.04),
        ([PSI_DIM, PSI_F], 0.05),
        ([PSI_F, PSI_A], 0.09),
        ([PSI_DIM, PSI_DIM], 0.04),
        ([PSI_A, PSI_E], 0.04),
        ([PSI_E, PSI_C], 0.07),
        ([PSI_DIM, PSI_DIM], 0.04),
        ([PSI_C, PSI_G], 0.11),
        ([PSI_G, PSI_DIM], 0.05),
        ([PSI_DIM, PSI_D], 0.06),
    ]
};

/// The charged guard's bolts `t` seconds into its loop.
pub fn charged_bolts(t: f32) -> [u8; 2] {
    let round: f32 = CHARGED.iter().map(|s| s.1).sum();
    let mut t = t.rem_euclid(round);
    for &(bolts, secs) in &CHARGED {
        if t < secs {
            return bolts;
        }
        t -= secs;
    }
    CHARGED[0].0
}

/// A blow that lands: the burst's first three frames, from contact.
pub const HIT_SPARKS: [(u8, f32); 3] = [
    (spark::BALL, 0.04),
    (spark::BURST, 0.05),
    (spark::SCATTER, 0.06),
];
/// A blow that staggers or kills: the whole burst, the shock ring and the
/// embers too.
pub const STAGGER_SPARKS: [(u8, f32); 6] = [
    (spark::BALL, 0.04),
    (spark::BURST, 0.05),
    (spark::SCATTER, 0.06),
    (spark::RING, 0.06),
    (spark::RING_WIDE, 0.07),
    (spark::EMBERS, 0.07),
];

/// The spark cell `t` seconds after contact, or `None` once it is over.
pub fn spark_at(t: f32, stagger: bool) -> Option<u8> {
    let steps: &[(u8, f32)] = if stagger {
        &STAGGER_SPARKS
    } else {
        &HIT_SPARKS
    };
    let mut end = 0.0;
    steps.iter().find_map(|&(cell, secs)| {
        end += secs;
        (t >= 0.0 && t < end).then_some(cell)
    })
}

/// The fewest rows the resting hands keep to the bottom edge on. A canvas
/// shorter still (a tiny window) has no room for them and the HUD's
/// columns both: they rest as on a canvas this tall, clear of the columns,
/// their runes partly below the edge.
pub const REST_ROWS: f32 = 192.0;

/// How far the resting hands (low at the sides, or in the guard) rise on
/// a canvas `canvas` pixels in size, from where [`cell_origin`] puts their
/// cells: on a canvas shorter than the cells, which centres them up and
/// down (so a blow lands on the centre), as far as it takes to bring them
/// back to the bottom edge, so they keep the distance from it they have on
/// 240 rows and their runes stay in view (down to [`REST_ROWS`]). Elsewhere
/// none.
pub fn rest_lift(canvas: Vec2) -> f32 {
    let cell = CELL.as_vec2();
    if canvas.y < cell.y {
        (canvas.y.max(REST_ROWS) - cell.y) - cell_origin(canvas).y
    } else {
        0.0
    }
}

/// Where a cell's top-left corner goes on a canvas `canvas` pixels in size:
/// centred across, at the bottom, or centred up and down on a canvas
/// shorter than the cell (as `cell_origin` in the tool).
pub fn cell_origin(canvas: Vec2) -> Vec2 {
    let cell = CELL.as_vec2();
    let x = ((canvas.x - cell.x) / 2.0).floor();
    let y = if canvas.y < cell.y {
        ((canvas.y - cell.y) / 2.0).floor()
    } else {
        canvas.y - cell.y
    };
    Vec2::new(x, y)
}

/// A colour as linear light.
fn linear(c: [u8; 3]) -> Vec3 {
    let c = Color::srgb_u8(c[0], c[1], c[2]).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

/// What the light shader recolours one bolt colour scheme to another with
/// (`fist_light.wgsl`): the light's colour (over its white) takes the new
/// hue, the new halo's (brightest channel 1), and its white the new white,
/// chosen so the old core turns into the new core exactly. Each scheme is
/// a bolt's core and halo as the tool draws them.
fn recolour(from: ([u8; 3], [u8; 3]), to: ([u8; 3], [u8; 3])) -> (Vec4, Vec4) {
    let hue = linear(to.1) / linear(to.1).max_element();
    let core = linear(from.0);
    let (white, strength) = (
        core.min_element(),
        (core - Vec3::splat(core.min_element())).max_element(),
    );
    let new_white = (linear(to.0) - strength * hue) / white;
    (new_white.extend(0.0), hue.extend(0.0))
}

/// The bolts' colours (`tools/fist_view.json`, lightning colours): the
/// double punch's cyan, the psionic violet; core and halo.
const CYAN: ([u8; 3], [u8; 3]) = ([225, 248, 255], [45, 150, 230]);
const VIOLET: ([u8; 3], [u8; 3]) = ([242, 226, 255], [140, 70, 232]);

/// The violet the double punch's cyan arcs take as lightning fists.
pub fn violet() -> (Vec4, Vec4) {
    recolour(CYAN, VIOLET)
}

/// The cyan of the runes and the double punch's own arcs: the charged
/// guard's violet bolts take it on a hand whose rune is lit, so the string
/// shows while the rune plates are turned away.
pub fn cyan() -> (Vec4, Vec4) {
    recolour(VIOLET, CYAN)
}

/// The light the runes, the lightning and the sparks add.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct LightUniform {
    /// Where the cut lies on its sheet, in UV: corner (xy), size (zw).
    pub cut: Vec4,
    /// Brightness per channel (rgb); how far it is recoloured (a).
    pub gain: Vec4,
    /// The recoloured light's white and hue.
    pub white: Vec4,
    pub hue: Vec4,
}

/// A layer of light over the hands, added one to one (`fist_light.wgsl`):
/// a node drawing one cut of a packed light sheet.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FistLight {
    #[uniform(0)]
    pub light: LightUniform,
    #[texture(1)]
    #[sampler(2)]
    pub sheet: Handle<Image>,
}

impl UiMaterial for FistLight {
    fn fragment_shader() -> ShaderRef {
        "embedded://zrpg/fist_light.wgsl".into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, _key: UiMaterialKey<Self>) {
        // Light adds to what is there; the picture's alpha stays as it is.
        let add = BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
            alpha: BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
        };
        if let Some(fragment) = descriptor.fragment.as_mut() {
            for target in fragment.targets.iter_mut().flatten() {
                target.blend = Some(add);
            }
        }
    }
}

pub struct FistLightPlugin;

impl Plugin for FistLightPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "fist_light.wgsl");
        app.add_plugins(UiMaterialPlugin::<FistLight>::default());
    }
}

/// A sheet cut to what each of its cells shows and packed: the sheet, its
/// size, and each cell's cut (`None` where a cell shows nothing).
pub struct Packed {
    pub image: Handle<Image>,
    pub size: UVec2,
    pub cuts: Vec<Option<Cut>>,
}

impl Packed {
    /// Where cell `i`'s cut lies on the sheet, in UV (corner, size), and the
    /// cut.
    pub fn uv(&self, i: usize) -> Option<(Vec4, Cut)> {
        let cut = (*self.cuts.get(i)?)?;
        let size = self.size.as_vec2();
        let (at, wide) = (cut.at.as_vec2() / size, cut.size.as_vec2() / size);
        Some((Vec4::new(at.x, at.y, wide.x, wide.y), cut))
    }
}

/// The gauntlets' art, ready to draw.
#[derive(Resource)]
pub struct HandArt {
    /// Per hand: its poses (as an atlas of the cuts, in cell order), which
    /// of their pixels are painted (for the HUD to make way), its runes and
    /// its lightning.
    pub hands: [Packed; 2],
    pub layouts: [Handle<TextureAtlasLayout>; 2],
    pub masks: [Arc<Mask>; 2],
    pub runes: [Packed; 2],
    pub bolts: [Packed; 2],
    pub sparks: Packed,
    /// How far down the hands go to be out of view from their rest, or
    /// from the guard.
    pub drop: f32,
}

/// The sheets, as made.
const HAND_PNG: [&[u8]; 2] = [
    include_bytes!("../assets/weapons/fists_left.png"),
    include_bytes!("../assets/weapons/fists_right.png"),
];
const RUNE_PNG: [&[u8]; 2] = [
    include_bytes!("../assets/weapons/fists_left_glow.png"),
    include_bytes!("../assets/weapons/fists_right_glow.png"),
];
const BOLT_PNG: [&[u8]; 2] = [
    include_bytes!("../assets/weapons/fists_left_fx.png"),
    include_bytes!("../assets/weapons/fists_right_fx.png"),
];
const SPARKS_PNG: &[u8] = include_bytes!("../assets/weapons/fists_sparks.png");

/// One cell's content cut out: where it lies in the cell, its size, and
/// its pixels (RGBA, row by row).
struct Piece {
    offset: IVec2,
    size: UVec2,
    pixels: Vec<u8>,
}

/// Cell `i` of a sheet of `cell`-sized cells, `columns` across, as RGBA
/// rows.
fn cell_pixels(image: &Image, cell: UVec2, columns: u32, i: usize) -> Vec<u8> {
    let (w, h) = (cell.x as usize, cell.y as usize);
    let mut out = vec![0u8; w * h * 4];
    let Some(data) = image.data.as_ref() else {
        return out;
    };
    let width = image.width() as usize;
    let (x0, y0) = (
        (i as u32 % columns * cell.x) as usize,
        (i as u32 / columns * cell.y) as usize,
    );
    for y in 0..h {
        let s = ((y0 + y) * width + x0) * 4;
        if s + w * 4 <= data.len() {
            out[y * w * 4..(y + 1) * w * 4].copy_from_slice(&data[s..s + w * 4]);
        }
    }
    out
}

/// A forearm running off a cell's outer edge (the left edge for the left
/// hand), carried on [`CARRY`] pixels past it along its own line: each
/// column beyond is the edge column moved down (or up) as the arm slopes
/// where it leaves. The cell widened by that much on its outer side, or
/// `None` if nothing reaches the edge.
fn carry_on(px: &[u8], w: usize, h: usize, left: bool) -> Option<(Vec<u8>, usize)> {
    let alpha = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
    let edge = if left { 0 } else { w - 1 };
    let rows: Vec<usize> = (0..h).filter(|&y| alpha(edge, y) >= SOLID).collect();
    let (&first, &last) = (rows.first()?, rows.last()?);
    // The arm's middle at the edge and a little way in: how it slopes.
    const IN: usize = 12;
    let inner = if left { IN } else { w - 1 - IN };
    let near: Vec<usize> = (first.saturating_sub(24)..(last + 24).min(h))
        .filter(|&y| alpha(inner, y) >= SOLID)
        .collect();
    let mean = |ys: &[usize]| ys.iter().sum::<usize>() as f32 / ys.len().max(1) as f32;
    let slope = if near.is_empty() {
        0.0
    } else {
        (mean(&rows) - mean(&near)) / IN as f32
    };
    let carry = CARRY as usize;
    let wide = w + carry;
    let mut out = vec![0u8; wide * h * 4];
    let shift = if left { carry } else { 0 };
    for y in 0..h {
        let (s, d) = (y * w * 4, (y * wide + shift) * 4);
        out[d..d + w * 4].copy_from_slice(&px[s..s + w * 4]);
    }
    for k in 1..=carry {
        let x = if left { carry - k } else { w - 1 + k };
        for y in 0..h {
            let from = (y as f32 - k as f32 * slope).round();
            if from < 0.0 || from >= h as f32 {
                continue;
            }
            let from = from as usize;
            if alpha(edge, from) >= SOLID {
                let (s, d) = ((from * w + edge) * 4, (y * wide + x) * 4);
                out[d..d + 4].copy_from_slice(&px[s..s + 4]);
            }
        }
    }
    Some((out, shift))
}

/// Cut `rows` (RGBA, `w` x `h`) to the box of its pixels with any alpha;
/// `None` if it is empty. `shift` is how far right of the cell's corner
/// the rows start.
fn cut_out(rows: &[u8], w: usize, h: usize, shift: usize) -> Option<Piece> {
    let lit = |x: usize, y: usize| rows[(y * w + x) * 4 + 3] > 0;
    let ys: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| lit(x, y))).collect();
    let xs: Vec<usize> = (0..w).filter(|&x| ys.iter().any(|&y| lit(x, y))).collect();
    let (&y0, &y1, &x0, &x1) = (ys.first()?, ys.last()?, xs.first()?, xs.last()?);
    let size = UVec2::new((x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32);
    let mut pixels = Vec::with_capacity((size.x * size.y * 4) as usize);
    for y in y0..=y1 {
        pixels.extend_from_slice(&rows[(y * w + x0) * 4..(y * w + x1 + 1) * 4]);
    }
    Some(Piece {
        offset: IVec2::new(x0 as i32 - shift as i32, y0 as i32),
        size,
        pixels,
    })
}

/// The `count` cells of a sheet, each cut to what it shows; with `carry`
/// (`Some(true)` for the left hand), forearms leaving by the outer edge
/// carried on past it.
fn pieces(
    image: &Image,
    cell: UVec2,
    columns: u32,
    count: usize,
    carry: Option<bool>,
) -> Vec<Option<Piece>> {
    let (w, h) = (cell.x as usize, cell.y as usize);
    (0..count)
        .map(|i| {
            let px = cell_pixels(image, cell, columns, i);
            match carry.and_then(|left| carry_on(&px, w, h, left)) {
                Some((wide, shift)) => cut_out(&wide, w + CARRY as usize, h, shift),
                None => cut_out(&px, w, h, 0),
            }
        })
        .collect()
}

/// Pack `pieces` into one sheet at most [`PACK_WIDTH`] wide: tallest first,
/// in rows, a pixel apart. The sheet, and where each piece went.
fn pack(pieces: &[Option<Piece>], format: TextureFormat) -> (Image, UVec2, Vec<Option<Cut>>) {
    let mut order: Vec<usize> = (0..pieces.len()).filter(|&i| pieces[i].is_some()).collect();
    order.sort_by_key(|&i| {
        let p = pieces[i].as_ref().map_or(UVec2::ZERO, |p| p.size);
        (std::cmp::Reverse(p.y), std::cmp::Reverse(p.x), i)
    });
    let mut cuts: Vec<Option<Cut>> = vec![None; pieces.len()];
    let (mut x, mut y, mut row, mut wide) = (0u32, 0u32, 0u32, 1u32);
    for &i in &order {
        let Some(p) = pieces[i].as_ref() else {
            continue;
        };
        if x > 0 && x + p.size.x > PACK_WIDTH {
            x = 0;
            y += row + 1;
            row = 0;
        }
        cuts[i] = Some(Cut {
            at: UVec2::new(x, y),
            size: p.size,
            offset: p.offset,
        });
        x += p.size.x + 1;
        row = row.max(p.size.y);
        wide = wide.max(x);
    }
    let size = UVec2::new(wide, (y + row).max(1));
    let mut data = vec![0u8; (size.x * size.y * 4) as usize];
    for (i, cut) in cuts.iter().enumerate() {
        let (Some(cut), Some(p)) = (cut, pieces[i].as_ref()) else {
            continue;
        };
        let row = (p.size.x * 4) as usize;
        for r in 0..p.size.y as usize {
            let d = (((cut.at.y as usize + r) * size.x as usize) + cut.at.x as usize) * 4;
            data[d..d + row].copy_from_slice(&p.pixels[r * row..(r + 1) * row]);
        }
    }
    let image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    (image, size, cuts)
}

/// A sheet cut and packed, its pieces' cuts kept in cell order.
fn packed(
    png: &[u8],
    cell: UVec2,
    columns: u32,
    count: usize,
    light: bool,
    carry: Option<bool>,
    images: &mut Assets<Image>,
) -> (Packed, Image) {
    let image = if light {
        textures::embedded_linear(png)
    } else {
        textures::embedded(png)
    };
    let format = image.texture_descriptor.format;
    let (sheet, size, cuts) = pack(&pieces(&image, cell, columns, count, carry), format);
    let handle = images.add(sheet.clone());
    (
        Packed {
            image: handle,
            size,
            cuts,
        },
        sheet,
    )
}

/// Load the gauntlets' sheets: each cut, packed and ready to draw.
pub fn load(images: &mut Assets<Image>, layouts: &mut Assets<TextureAtlasLayout>) -> HandArt {
    let hand = |side: usize, images: &mut Assets<Image>| {
        let (packed, sheet) = packed(
            HAND_PNG[side],
            CELL,
            COLUMNS,
            pose::COUNT,
            false,
            Some(side == LEFT),
            images,
        );
        let mask = Arc::new(Mask::of(&sheet, packed.cuts.clone()));
        (packed, mask)
    };
    let (left, left_mask) = hand(LEFT, images);
    let (right, right_mask) = hand(RIGHT, images);
    let layout = |p: &Packed| {
        let mut layout = TextureAtlasLayout::new_empty(p.size);
        for cut in &p.cuts {
            let cut = cut.unwrap_or(Cut {
                at: UVec2::ZERO,
                size: UVec2::ONE,
                offset: IVec2::ZERO,
            });
            layout.add_texture(URect::from_corners(cut.at, cut.at + cut.size));
        }
        layout
    };
    let layouts = [layouts.add(layout(&left)), layouts.add(layout(&right))];
    let light = |png: &[u8], count: usize, images: &mut Assets<Image>| {
        packed(png, CELL, COLUMNS, count, true, None, images).0
    };
    let runes = [
        light(RUNE_PNG[LEFT], pose::COUNT, images),
        light(RUNE_PNG[RIGHT], pose::COUNT, images),
    ];
    let bolts = [
        light(BOLT_PNG[LEFT], bolt::COUNT, images),
        light(BOLT_PNG[RIGHT], bolt::COUNT, images),
    ];
    let sparks = packed(
        SPARKS_PNG,
        SPARK_CELL,
        SPARK_COLUMNS,
        spark::COUNT,
        true,
        None,
        images,
    )
    .0;
    // Out of view: below the canvas's bottom from the highest of the rest
    // poses and the guards.
    let top = |p: &Packed, cell: u8, side: usize, rest: [Vec2; 2]| {
        p.cuts[cell as usize].map_or(CELL.y as f32, |c| c.offset.y as f32 + rest[side].y)
    };
    let highest = [
        top(&left, pose::IDLE, LEFT, REST),
        top(&right, pose::IDLE, RIGHT, REST),
        top(&left, pose::GUARD, LEFT, GUARD),
        top(&right, pose::GUARD, RIGHT, GUARD),
    ]
    .into_iter()
    .fold(CELL.y as f32, f32::min);
    HandArt {
        hands: [left, right],
        layouts,
        masks: [left_mask, right_mask],
        runes,
        bolts,
        sparks,
        drop: CELL.y as f32 - highest + DROP_MARGIN,
    }
}

/// The pixels of light cell `cell` of a hand's rune sheet (`runes`) or
/// lightning sheet, at least `min` bright (their alpha), in cell pixels:
/// for tests.
#[cfg(test)]
pub(crate) fn lit_pixels(runes: bool, side: usize, cell: usize, min: u8) -> Vec<IVec2> {
    let png = if runes {
        RUNE_PNG[side]
    } else {
        BOLT_PNG[side]
    };
    let image = textures::embedded_linear(png);
    let px = cell_pixels(&image, CELL, COLUMNS, cell);
    let mut out = Vec::new();
    for y in 0..CELL.y as i32 {
        for x in 0..CELL.x as i32 {
            if px[((y * CELL.x as i32 + x) * 4 + 3) as usize] >= min {
                out.push(IVec2::new(x, y));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_name_cells_that_exist() {
        for step in STEPS {
            assert!(step.hands.iter().all(|&c| (c as usize) < pose::COUNT));
            // The double punch's own arcs: cyan, as made, drawn round the
            // cell they were made for.
            for (side, bolt) in step.bolts.iter().enumerate() {
                if let Some(&b) = bolt.as_ref() {
                    assert!(b < bolt::PSI_A);
                    assert_eq!(BOLT_HAND[b as usize], step.hands[side]);
                }
            }
        }
        for (bolts, secs) in CHARGED {
            assert!(
                bolts
                    .iter()
                    .all(|&b| (bolt::PSI_A..bolt::COUNT as u8).contains(&b))
            );
            // Each held long enough to be seen, never every frame.
            assert!((0.04..=0.12).contains(&secs), "{secs}");
        }
        // The loop never shows the same bolts twice running on a hand,
        // except the dim beat (the glow alone).
        for side in [LEFT, RIGHT] {
            let seq: Vec<u8> = CHARGED.iter().map(|s| s.0[side]).collect();
            for w in 0..seq.len() {
                let next = seq[(w + 1) % seq.len()];
                assert!(seq[w] == bolt::PSI_DIM || seq[w] != next, "{side}: {seq:?}");
            }
        }
        assert_eq!(charged_bolts(0.0), CHARGED[0].0);
        assert_eq!(charged_bolts(0.061), CHARGED[1].0);
        assert_eq!(charged_bolts(0.65 + 0.001), CHARGED[0].0);
    }

    #[test]
    fn sparks_end_inside_the_cooldown() {
        let hit: f32 = HIT_SPARKS.iter().map(|s| s.1).sum();
        let stagger: f32 = STAGGER_SPARKS.iter().map(|s| s.1).sum();
        assert!((hit - 0.15).abs() < 1e-5 && (stagger - 0.35).abs() < 1e-5);
        assert_eq!(spark_at(0.0, false), Some(spark::BALL));
        assert_eq!(spark_at(0.149, false), Some(spark::SCATTER));
        assert_eq!(spark_at(0.151, false), None);
        assert_eq!(spark_at(0.34, true), Some(spark::EMBERS));
        assert_eq!(spark_at(0.36, true), None);
    }

    #[test]
    fn the_resting_hands_keep_to_the_bottom_on_a_short_canvas() {
        for (canvas, lift) in [
            (Vec2::new(320.0, 240.0), 0.0),
            (Vec2::new(360.0, 270.0), 0.0),
            (Vec2::new(384.0, 216.0), -12.0),
            (Vec2::new(480.0, 216.0), -12.0),
            (Vec2::new(400.0, 226.0), -7.0),
            (Vec2::new(398.0, 192.0), -24.0),
        ] {
            assert_eq!(rest_lift(canvas), lift, "{canvas}");
            // The rest's corner is where a cell at the bottom would be.
            let rest = cell_origin(canvas).y + rest_lift(canvas);
            assert_eq!(rest, (canvas.y - CELL.y as f32).min(cell_origin(canvas).y));
        }
        // A tiny window's: as on REST_ROWS rows.
        let tiny = Vec2::new(320.0, 162.0);
        assert_eq!(
            cell_origin(tiny).y + rest_lift(tiny),
            REST_ROWS - CELL.y as f32
        );
    }

    #[test]
    fn the_cells_sit_centred_at_the_bottom() {
        assert_eq!(cell_origin(Vec2::new(320.0, 240.0)), Vec2::new(-128.0, 0.0));
        assert_eq!(cell_origin(Vec2::new(576.0, 240.0)), Vec2::ZERO);
        assert_eq!(
            cell_origin(Vec2::new(360.0, 270.0)),
            Vec2::new(-108.0, 30.0)
        );
        assert_eq!(
            cell_origin(Vec2::new(384.0, 216.0)),
            Vec2::new(-96.0, -12.0)
        );
    }

    #[test]
    fn violet_and_cyan_are_the_bolts_colours() {
        let (_, hue) = violet();
        assert!(hue.z == 1.0 && hue.x > hue.y, "{hue}");
        let (_, hue) = cyan();
        assert!(hue.z == 1.0 && hue.y > hue.x, "{hue}");
    }

    #[test]
    fn packing_keeps_every_pixel_and_shrinks_the_sheets() {
        let mut images = Assets::<Image>::default();
        let mut layouts = Assets::<TextureAtlasLayout>::default();
        let art = load(&mut images, &mut layouts);
        for side in [LEFT, RIGHT] {
            // Every pose has its cut, no bigger than a cell and its carry.
            let hands = &art.hands[side];
            assert!(hands.cuts.iter().all(Option::is_some));
            assert!(hands.size.x <= PACK_WIDTH && hands.size.y <= PACK_WIDTH);
            // Far smaller than the sheet as made (1728 x 1200).
            let area = |p: &Packed| p.size.x * p.size.y;
            assert!(area(hands) * 3 < 1728 * 1200, "{:?}", hands.size);
            assert!(area(&art.runes[side]) * 50 < 1728 * 1200);
            // And every painted pixel of every cell is still there.
            let made = textures::embedded(HAND_PNG[side]);
            let sheet = images.get(&hands.image).expect("added");
            let (from, to) = (made.data.as_ref().unwrap(), sheet.data.as_ref().unwrap());
            for (i, cut) in hands.cuts.iter().enumerate() {
                let cut = cut.unwrap();
                let px = cell_pixels(&made, CELL, COLUMNS, i);
                for y in 0..CELL.y as i32 {
                    for x in 0..CELL.x as i32 {
                        let a = px[((y * CELL.x as i32 + x) * 4 + 3) as usize];
                        let q = IVec2::new(x, y) - cut.offset;
                        let inside = q.x >= 0
                            && q.y >= 0
                            && q.x < cut.size.x as i32
                            && q.y < cut.size.y as i32;
                        if a == 0 {
                            continue;
                        }
                        assert!(inside, "{side} cell {i} loses ({x}, {y})");
                        let at = (cut.at.as_ivec2() + q).as_uvec2();
                        let j = ((at.y * sheet.width() + at.x) * 4) as usize;
                        let k = ((y * CELL.x as i32 + x) * 4) as usize;
                        assert_eq!(to[j..j + 4], px[k..k + 4]);
                    }
                }
            }
            let _ = from;
        }
        // The punch's forearm runs off its cell's outer edge: carried on.
        let punch = art.hands[LEFT].cuts[pose::PUNCH as usize].unwrap();
        assert_eq!(punch.offset.x, -(CARRY as i32));
        let punch = art.hands[RIGHT].cuts[pose::PUNCH as usize].unwrap();
        assert_eq!(
            punch.offset.x + punch.size.x as i32,
            (CELL.x + CARRY) as i32
        );
        // Out of view from the guard, the highest of the rests.
        assert!(art.drop > 90.0 && art.drop < 130.0, "{}", art.drop);
    }
}
