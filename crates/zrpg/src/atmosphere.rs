//! Atmosphere: how each place is lit where no torch reaches, and what
//! distance does to the picture.
//!
//! ## The light model
//!
//! Every light level in this crate follows from a few facts about Bevy's
//! renderer as this game sets it up, so they can be reasoned about instead
//! of guessed:
//!
//! - The camera's exposure (ev100 6.4) scales all light by 0.00987.
//! - There is no DFG lookup table, so ambient light reaches a diffuse
//!   surface at 0.452 of its albedo: the fill is
//!   0.00446 x luminance(linear ambient colour) x brightness x albedo.
//!   Colours are written in sRGB; linearise them first (the old ambient
//!   colour, srgb(0.72, 0.78, 0.88), has a linear luminance of 0.564).
//! - A point or spot light seen face-on from `d` away gives
//!   2.5e-4 x lumens x (1 - (d / range)^4)^2 / d^2 x albedo.
//! - The sun gives 0.00314 x lux x N.L x albedo.
//!
//! So an ambient of 60 used to light everything at 0.151 x albedo, while the
//! 11 000 lm hand torch gave 0.41 x albedo two and a half cells away and
//! 4.9 x albedo on the wall beside you: the nearest wall was the brightest
//! thing in every frame. Now the hand torch is smaller and held low, each
//! place's fill is dark and coloured, and the light worth looking at comes
//! from the place itself.
//!
//! ## Tone and distance
//!
//! A small shader (`depth_grade.wgsl`) extends Bevy's standard material:
//! lighting as usual, then
//!
//! - a **split tone**: what the light barely reaches takes the place's shade
//!   tint, what it lights takes its key tint. How lit a pixel is is judged
//!   against its own paint, so dark paint is never mistaken for shadow;
//! - **desaturation** and **darkness** with distance, which bright pixels
//!   resist, so a lit room seen down a corridor keeps its colour;
//!
//! then fog (an exponential-squared haze the colour of the sky) and
//! tonemapping. Torch flames skip all of it, so they burn through. Low mist
//! (`mist.rs`) is drawn with the same shader, lit like any surface, and
//! fades out toward the eye. Creatures are too (`enemies.rs`): the glow of
//! their tells can follow their own picture, with a hot rim round their
//! outline ([`DepthGrade::set_tell`]).
//!
//! Each [`Place`] has its own [`Look`].

use bevy::asset::embedded_asset;
use bevy::pbr::{ExtendedMaterial, FogFalloff, MaterialExtension};
use bevy::prelude::*;
use bevy::render::camera::MipBias;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use zrpg_core::dungeon::Whereabouts;
use zrpg_core::{Floor, Place, Theme};

use crate::arch::Passage;
use crate::view::PlayerCamera;
use crate::{Frame, Run};

/// The tombs' surfaces are drawn from half a mip finer than their distance
/// asks ([`Look::mip_bias`]): crisp grain on the walls and flags a few
/// cells off, short of the shimmer a whole mip would bring.
pub const TOMBS_MIP_BIAS: f32 = -0.6;

/// The ruins' drawn surfaces are drawn from a finer mip too, a little
/// less than the tombs' ([`Look::mip_bias`]).
pub const RUINS_MIP_BIAS: f32 = -0.5;

/// How much of its light the far end of a tombs passage keeps (every other
/// place keeps 0.6): the warm haze, not a further dimming, carries the
/// distance there, so a passage ends on stone in shadow you can read, not
/// a murky slot.
pub const TOMBS_FAR_KEEP: f32 = 0.85;

/// Grading starts at this distance (world units; a cell is 1.0)...
const GRADE_NEAR: f32 = 1.2;
/// ...and is complete here.
const GRADE_FAR: f32 = 6.0;
/// How much colour is gone at full distance (0 = none, 1 = grey).
const DESATURATE: f32 = 0.85;
/// Brightness left at full distance.
const DARKEN: f32 = 0.35;
/// Far colours drain toward a cool grey, not a neutral one.
const DRAIN_TINT: Vec3 = Vec3::new(0.82, 0.9, 1.05);

/// A surface as painted (full albedo saturation); the split tone moves from
/// shade to key between an illumination of 0.3 and 1.5 (light over paint);
/// bright pixels keep 60% of their colour against distance.
const SURFACE: Vec4 = Vec4::new(1.0, 0.3, 1.5, 0.6);
/// No tint: strength 0.
const NO_TINT: Vec4 = Vec4::new(1.0, 1.0, 1.0, 0.0);

/// How much of the open sky's light falls on a dream room
/// (`depth_grade.wgsl`), at the top of its walls.
pub const DREAM_SKYLIGHT: f32 = 0.36;

/// How many steps a dream room's haze thickens in (`depth_grade.wgsl`).
pub const DREAM_HAZE_STEPS: f32 = 6.0;

/// The haze. Also the background colour, so open space reads as deep haze.
pub const FOG_COLOR: Color = Color::srgb(0.045, 0.047, 0.058);
/// Exponential-squared: clear up close, thick at the far end of a corridor.
pub const FOG: FogFalloff = FogFalloff::ExponentialSquared { density: 0.26 };

/// A standard PBR material with depth grading on top.
pub type GradedMaterial = ExtendedMaterial<StandardMaterial, DepthGrade>;

/// The torch in your hand: how bright it burns, how far it reaches, and
/// where it is held, from your eyes (x right, y up, z back).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandTorch {
    pub lumens: f32,
    pub range: f32,
    pub held_at: Vec3,
    /// Its light's cone, as (inner, outer) half-angles in radians: full
    /// strength inside the first, nothing past the second, aimed where you
    /// look. `None`: it shines all round, as a bare torch does.
    pub cone: Option<(f32, f32)>,
    /// What a hooded torch still spills all round, as (lumens, range): a
    /// little light on the walls and the ceiling beside you, so they keep
    /// their texture. A bare torch has none of its own.
    pub spill: (f32, f32),
}

/// Held low, to the right and a little ahead, so it lights the floor and
/// the walls beside you, not the ceiling above, and rakes across what is in
/// front rather than hitting it flat.
const HELD_RIGHT: Vec3 = Vec3::new(0.28, -0.15, -0.28);
/// In the stages, held lower and nearer the middle, at the chest: a weak,
/// low fill. A torch at your right hand stood a fifth of a cell from the
/// wall beside you in every corridor, so that wall was the brightest thing
/// in view; the light worth looking at is the rig's.
const HELD_AT_CHEST: Vec3 = Vec3::new(0.1, -0.2, -0.3);

/// The hooded torch's cone in the stages: full strength within 24 degrees
/// of where you look, fading to nothing 60 degrees off. At the side edges
/// of a 4:3 view (37 degrees off) about half of it is left, and a wall you
/// face from a cell away is lit from its foot to its top.
const HOOD: (f32, f32) = (0.42, 1.05);
/// What the hooded torch spills all round: a sixth of its light, reaching
/// the walls and the ceiling of your own cell and the next.
const HOOD_SPILL: (f32, f32) = (500.0, 2.4);
/// Creatures keep about a third of a place's split tone and their own
/// colours, so warm sprites stay warm against cooled walls...
const ACTOR: (f32, f32) = (0.35, 1.0);
/// ...but in the haunted halls they take most of it, their colours a
/// little drained, so a pale ghost is pale in the halls' own cold light
/// and not a warm sticker on it.
const HAUNTED_ACTOR: (f32, f32) = (0.9, 0.72);
/// ...and in the Ember deep they take most of its fire and smoke, their
/// colours a little drained, so a burning skeleton is a thing in the
/// place's firelight, never a saturated red cut-out glowing on its own.
const EMBER_ACTOR: (f32, f32) = (0.75, 0.82);

/// Whether the stages have their darkness and their air: on, unless the
/// environment says `ZRPG_AIR=0` (the web build has no environment: on).
/// Off, every stage is to the last number the look it had before
/// ([`Look::stage_plain`]).
pub fn air_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("ZRPG_AIR").is_ok_and(|v| v == "0"))
}

/// The dark is at its deepest from this far from the eye on (world units;
/// a cell is 1), and at its shallowest near it (`depth_grade.wgsl`).
const DARK_BY: f32 = 4.5;
/// In the dark the torch in your hand burns as bright as it did and
/// reaches this much further (times its lumens, times its range): its
/// light is not cut off at four cells, so what stands three or four cells
/// ahead is seen by it, warm, now that the fill there is nearly gone, and
/// the wall a cell away is no brighter for it. (Less far than when the
/// dark also dimmed what the torch threw: it no longer does.)
const HAND_IN_THE_DARK: (f32, f32) = (1.0, 1.3);
/// And in the dark it has a centre: its hood closes to these shares of its
/// cone's inner and outer half-angles, and it spills this share of what it
/// spilt all round. What you look at is lit whole, as it was; from there
/// the light falls away band by band to the edges of the view, and the
/// walls at your shoulders stand in the place's dark, lit by no light that
/// has no source in the picture (an even flood from nowhere, as it read).
/// Its cone still ends outside the view's own edge, in every stage: nothing
/// in view is cut off black.
const HOOD_IN_THE_DARK: ((f32, f32), f32) = ((0.55, 0.9), 0.65);
/// A creature loses this share of the fill the stone behind it loses
/// ([`Look::graded_actor`]): it is seen before the wall is.
const ACTOR_IN_THE_DARK: f32 = 0.45;

/// A stage's darkness and its air (`ZRPG_AIR`, `depth_grade.wgsl`): light
/// comes in pools and the rest is dark on purpose, in the place's own hue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dark {
    /// The colour the far distance goes to (sRGB): the place's own dark, a
    /// deep shade of its old haze, never a mid-tone.
    sky: [f32; 3],
    /// The share of itself the even fill (the place's ambient light)
    /// keeps, far from the eye and near it (1: all of it, as it always
    /// did). The dark is the fill taken back; no source is dimmed, so
    /// every light keeps its own pool.
    fill: (f32, f32),
    /// The level a pool of light holds (light over paint): each place's
    /// own, about nine times its fill. Well under it the stone turns to
    /// the dark's own hue (`cool`).
    pool: f32,
    /// The dark's own hue (a filter the stone is seen through, its
    /// strongest channel 1: it takes the warm away and adds nothing, so
    /// no texel is ever brighter for it) and how far the deepest bands of
    /// light are seen through it: fire stays warm, what it does not reach
    /// is the place's own cool dark. Never a new accent: each is the
    /// place's fill, a shade cooler.
    cool: ([f32; 3], f32),
    /// How much of a flame's light the air scatters toward the eye: a glow
    /// in the air round it, laid in the light's own steps.
    glow: f32,
    /// The low mist: how many times thicker than the air it is, and how
    /// high it lies (world units).
    mist: (f32, f32),
    /// How far the stone darkens in its creases.
    crease: f32,
    /// How far what stands beside the eye, in the light of the torch in
    /// your own hand alone, is held to the place's dark (1: wholly; 0: not
    /// at all, where what stands there is dark already and its drawing
    /// would be lost).
    beside: f32,
}

impl Dark {
    pub(crate) fn of(theme: Theme) -> Dark {
        match theme {
            // Firelit sandstone: the old haze was a mid umber the passages
            // ended on; now they end in a deep brown dark with the far
            // brazier an island in it.
            // Past the fire's reach the umber stone goes to a dusky
            // mauve, its fill's own hue: cooler than the fire, never blue.
            Theme::Tombs => Dark {
                sky: [0.07, 0.046, 0.036],
                fill: (0.22, 0.4),
                pool: 1.2,
                cool: ([0.58, 0.64, 1.0], 0.8),
                glow: 0.0065,
                mist: (2.0, 0.22),
                crease: 0.5,
                beside: 1.0,
            },
            // The crypt's cold fill is its drawing (the limestone block by
            // block between two candles), and nearly twice any other
            // stage's: less of it is kept, far off and near (its rooms
            // stood a milky grey between their candles).
            Theme::Crypt => Dark {
                sky: [0.028, 0.03, 0.058],
                fill: (0.12, 0.2),
                pool: 0.7,
                cool: ([0.5, 0.62, 1.0], 0.8),
                glow: 0.0065,
                mist: (2.5, 0.25),
                crease: 0.5,
                beside: 1.0,
            },
            // The catacombs' fill is the brightest of any stage, and so is
            // the level its lanterns' pools hold.
            Theme::Catacombs => Dark {
                sky: [0.04, 0.042, 0.05],
                fill: (0.22, 0.4),
                pool: 2.0,
                cool: ([0.6, 0.7, 1.0], 0.75),
                glow: 0.0065,
                mist: (2.0, 0.22),
                crease: 0.5,
                beside: 1.0,
            },
            // Moonlit halls: the night-blue far plane goes to a deep
            // indigo, and the mist lies thick on the marble.
            Theme::Haunted => Dark {
                sky: [0.06, 0.07, 0.115],
                fill: (0.22, 0.4),
                pool: 0.5,
                cool: ([0.55, 0.66, 1.0], 0.75),
                glow: 0.0065,
                mist: (2.5, 0.25),
                crease: 0.5,
                beside: 1.0,
            },
            // The keep is the darkest already: its slate keeps its boards
            // and blocks.
            Theme::FallenKeep => Dark {
                sky: [0.03, 0.034, 0.046],
                fill: (0.18, 0.36),
                pool: 0.55,
                cool: ([0.6, 0.72, 1.0], 0.75),
                glow: 0.0065,
                mist: (2.0, 0.22),
                crease: 0.5,
                // Its timber posts stand beside the eye, dark already: held,
                // they lose their grain, so they keep the torch's light.
                beside: 0.0,
            },
            // Black basalt: the smoke the vents light.
            Theme::EmberDeep => Dark {
                sky: [0.034, 0.026, 0.025],
                fill: (0.2, 0.36),
                pool: 1.6,
                cool: ([0.68, 0.7, 1.0], 0.7),
                glow: 0.0065,
                mist: (2.0, 0.25),
                crease: 0.5,
                beside: 1.0,
            },
        }
    }
}

/// Everything about how a place looks at a distance, and how it is lit
/// when no torch is near.
#[derive(Clone, Debug)]
pub struct Look {
    /// Background: open space and the sky. Distant surfaces fade into it.
    pub sky: Color,
    pub fog: FogFalloff,
    grade: DepthGradeUniform,
    pub ambient_color: Color,
    pub ambient_brightness: f32,
    /// Far clipping distance, in world units.
    pub view_distance: f32,
    /// How high the player's eyes are above the ground.
    pub eye_height: f32,
    /// The colour of torchlight and flames.
    pub torch: Color,
    pub hand_torch: HandTorch,
    /// The haze glows this colour toward the sun (none indoors), and how
    /// tightly: the higher the exponent, the smaller the glow.
    pub sun_glow: Color,
    pub sun_glow_exponent: f32,
    /// How creatures take the place's light ([`Look::graded_actor`]): the
    /// share of its split tone they keep, and their albedo saturation (1
    /// as painted).
    pub actor: (f32, f32),
    /// Its members (its ribs, pilasters and door frames, and the trims cut
    /// from the same stone) are framed harder than its walls
    /// ([`DepthGrade::frame_harder`]): the crypt's are.
    pub frames_members: bool,
    /// How far its painted surfaces are drawn from a finer mip than their
    /// distance alone asks (a camera `MipBias`; 0: as the distance asks).
    /// The tombs' hand-placed stone is: a wall or a run of flags a few
    /// cells off keeps its grain and its edges instead of going to a soft
    /// average, and their drawn mips keep the joints that would crawl.
    pub mip_bias: f32,
}

impl Look {
    /// The original dungeon, before stages: also the classic surfaces' own
    /// grade.
    pub const DUNGEON: Look = Look {
        sky: FOG_COLOR,
        fog: FOG,
        grade: DepthGradeUniform {
            params: Vec4::new(GRADE_NEAR, GRADE_FAR, DESATURATE, DARKEN),
            tint: Vec4::new(DRAIN_TINT.x, DRAIN_TINT.y, DRAIN_TINT.z, 1.0),
            dream: Vec4::ZERO,
            surface: SURFACE,
            shade: NO_TINT,
            key: NO_TINT,
            air: Vec4::ZERO,
            light: Vec4::ZERO,
            ink: Vec4::ZERO,
            reach: Vec4::ZERO,
            fill: Vec4::ZERO,
            relief: Vec4::ZERO,
            dark: Vec4::ZERO,
            glow: Vec4::ZERO,
            cool: Vec4::ZERO,
            beside: Vec4::ZERO,
        },
        ambient_color: crate::lighting::AMBIENT_COLOR,
        ambient_brightness: 30.0,
        view_distance: 9.0,
        eye_height: crate::view::EYE_HEIGHT,
        torch: crate::lighting::TORCH_COLOR,
        hand_torch: HandTorch {
            lumens: 6000.0,
            range: 4.5,
            held_at: HELD_RIGHT,
            cone: None,
            spill: (0.0, 0.0),
        },
        sun_glow: Color::NONE,
        sun_glow_exponent: 8.0,
        actor: ACTOR,
        frames_members: false,
        mip_bias: 0.0,
    };

    /// Sunlit sandstone under an open sky: the far court fades into a
    /// warm, pale haze (the painted sky's horizon, `ruins.rs`) that glows
    /// toward the sun. Warm against cool: what the sun lights takes a warm
    /// key, and the shade, filled by the sky and by the sun thrown back off
    /// the sandstone, stays a warm umber, a band or two darker than the
    /// sunlit stone: sandstone in shadow, never the grey of a dungeon. The
    /// roofed corridor is a dark frame round the sun that falls through its
    /// broken roof and round the sunlit court beyond. The light is laid in steps
    /// meeting in the dither, as in the dungeons, so a shadow's edge on the
    /// stone is a few hard bands, not an airbrushed blur. No torch in
    /// daylight.
    pub const RUINS: Look = Look {
        sky: Color::srgb(0.84, 0.784, 0.667),
        fog: FogFalloff::ExponentialSquared { density: 0.035 },
        grade: DepthGradeUniform {
            params: Vec4::new(5.0, 22.0, 0.45, 0.9),
            // Stone within a step or so of the eye keeps under half its light: the
            // walls and the roof at your shoulders are a dark frame round
            // the lit middle of the view.
            tint: Vec4::new(1.04, 1.0, 0.92, 0.4),
            dream: Vec4::ZERO,
            surface: Vec4::new(0.9, 0.3, 1.5, 0.0),
            shade: Vec4::new(1.07, 0.95, 0.8, 0.4),
            key: Vec4::new(1.08, 1.0, 0.86, 0.35),
            air: Vec4::ZERO,
            // Its steps meet in the thinnest seam of the dither: sunlit or
            // shaded stone, and the soft edge of a shadow across it, are
            // flat bands of light over the painted grain, never a screen
            // of alternating pixels (which, at a pixel to a texel, reads
            // as a checkerboard over the stone).
            light: Vec4::new(3.0, 0.04, 0.25, 0.0),
            ink: Vec4::ZERO,
            reach: Vec4::new(0.3, 1.6, 0.0, 0.0),
            fill: Vec4::ZERO,
            relief: Vec4::ZERO,
            dark: Vec4::ZERO,
            glow: Vec4::ZERO,
            cool: Vec4::ZERO,
            beside: Vec4::ZERO,
        },
        // The sky and the sunlit stone fill the shade between them: a warm
        // grey that the split tone turns to umber, a band darker than the
        // sunlit court, darker still under the corridor's roof.
        ambient_color: Color::srgb(0.84, 0.8, 0.8),
        ambient_brightness: 38.0,
        view_distance: 32.0,
        // The kit's proposed 1.5 m.
        eye_height: 1.5 * crate::ruins::SCALE,
        torch: crate::lighting::TORCH_COLOR,
        // A faint torch: a touch of warmth on the roofed corridor's floor
        // ahead, never enough to make the wall at your shoulder the
        // brightest thing in view (the near frame stays in shade).
        hand_torch: HandTorch {
            lumens: 1200.0,
            range: 4.0,
            held_at: HELD_RIGHT,
            cone: None,
            spill: (0.0, 0.0),
        },
        // The sun stands about 51 degrees up, so a tight glow would never
        // show at eye level.
        sun_glow: Color::srgb(1.0, 0.85, 0.6),
        sun_glow_exponent: 6.0,
        actor: ACTOR,
        frames_members: false,
        // Its drawn stone and paving keep their joints a few cells off and
        // at a slant, as the tombs' do.
        mip_bias: RUINS_MIP_BIAS,
    };

    /// The patchwork dreams: their rooms stand open to a sky (`dream_sky`)
    /// whose pale horizon is their haze, so distance glows here: the far
    /// end of a view is its brightest part.
    /// The haze is clear for the first cells and thickens evenly after, in
    /// steps, so a room's far wall keeps its stone and the rooms beyond
    /// fall back into the glow; far colours drain toward amethyst but never
    /// darken. What stands beside you is a darker frame, the light is laid
    /// in steps, and the view reaches the sky's dome. The eye is at the
    /// kit's tall-profile height (its doorways need 2.4 m; a dungeon's 2 m
    /// would not do).
    pub const DREAM: Look = Look {
        // The first pool theme's sky's horizon (`SKIES` in
        // make_patchwork.py); each room's own is blended in as you walk
        // (`dreamscape::thresholds`).
        sky: Color::srgb(0.80, 0.66, 0.84),
        fog: FogFalloff::Linear {
            start: 3.5,
            end: 22.0,
        },
        grade: DepthGradeUniform {
            params: Vec4::new(2.0, 10.0, 0.45, 1.0),
            // What stands beside you keeps this much of its light, turned
            // a little toward the room's shade, and comes into the light
            // over the first two cells: dark near, pale far.
            tint: Vec4::new(0.95, 0.82, 1.18, 0.5),
            dream: Vec4::ZERO,
            surface: SURFACE,
            shade: NO_TINT,
            key: NO_TINT,
            air: Vec4::ZERO,
            // The light laid in steps, three to a halving, dithered where
            // two meet: the lamps' pools are rings, not blooms.
            light: Vec4::new(3.0, 0.35, 0.35, 0.0),
            ink: Vec4::ZERO,
            // The haze in steps (`dreamscape` turns Bevy's own off on the
            // rooms' surfaces); slow waves of light roll over the floors,
            // doubling their light at the crest.
            reach: Vec4::new(0.4, 2.2, DREAM_HAZE_STEPS, 1.0),
            // The open sky's light on the rooms: the walls' tops take the
            // most, their feet the least (they stand 2.4 units high, to
            // their coping).
            fill: Vec4::new(0.0, DREAM_SKYLIGHT, 2.4, 0.0),
            relief: Vec4::ZERO,
            dark: Vec4::ZERO,
            glow: Vec4::ZERO,
            cool: Vec4::ZERO,
            beside: Vec4::ZERO,
        },
        // The sky's light: its horizon's glow, dim.
        ambient_color: Color::srgb(0.80, 0.66, 0.84),
        ambient_brightness: 12.0,
        view_distance: crate::dream_sky::RADIUS + 4.0,
        eye_height: 1.5 * crate::ruins::SCALE,
        // The hand torch burns a little cooler and dimmer here: the rooms'
        // own lamps and the sky's glow carry them.
        torch: Color::srgb(1.0, 0.86, 0.92),
        hand_torch: HandTorch {
            lumens: 2400.0,
            range: 3.0,
            held_at: HELD_RIGHT,
            cone: None,
            spill: (0.0, 0.0),
        },
        sun_glow: Color::NONE,
        sun_glow_exponent: 8.0,
        actor: ACTOR,
        frames_members: false,
        mip_bias: 0.0,
    };

    /// The Mindglass Sanctum, as the dreams are but at dusk: it stands
    /// under a sky of its own (`dream_sky::SANCTUM_SKY`), deep violet
    /// falling to a dim violet glow, so the long corridor you arrive in,
    /// and the coffered hall it opens on, lead down in readable marble and
    /// stepped light to the warm reliquary at the far end, which alone
    /// stands open to the sky; the haze holds off until past it. The
    /// marble keeps its light near you (the frame is barely darker), lit
    /// by a violet fill and the hand torch.
    pub const SANCTUM: Look = Look {
        sky: Color::srgb(0.34, 0.26, 0.42),
        fog: FogFalloff::Linear {
            start: 10.0,
            end: 34.0,
        },
        grade: DepthGradeUniform {
            tint: Vec4::new(0.95, 0.82, 1.18, 0.95),
            ..Look::DREAM.grade
        },
        ambient_color: Color::srgb(0.72, 0.62, 0.98),
        ambient_brightness: 48.0,
        hand_torch: HandTorch {
            lumens: 4500.0,
            range: 3.2,
            ..Look::DREAM.hand_torch
        },
        ..Look::DREAM
    };

    /// How a floor looks: the ruins, the sanctum, a patchwork dream, or a
    /// dungeon stage's own take on the dark.
    pub fn of(floor: &Floor) -> Look {
        Look::at(floor.whereabouts())
    }

    /// How a place looks (as [`Look::of`] its floors).
    pub fn at(w: Whereabouts) -> Look {
        match (w.place, w.theme) {
            (Place::Ruins, _) => Look::RUINS,
            (Place::Dream(0), _) => Look::SANCTUM,
            (Place::Dream(_), _) => Look::DREAM,
            (Place::Dungeon, Some(theme)) => Look::stage(theme),
            (Place::Dungeon, None) => Look::DUNGEON,
        }
    }

    /// Each stage lights its kit its own way: a dark fill, a coloured haze it
    /// fades into, and a split tone (shade for what the light barely
    /// reaches, key for what it lights). The stone stages' fills are neutral
    /// or warm-dark and their shadows neutral to warm, leaning as each kit's
    /// own concept does; only the crypt, the haunted halls and the tombs
    /// (a mauve dusk round their fires) are cool, since a cool fill cools
    /// every shadow. The cold comes from the rig's
    /// accents instead (`rig.rs`), a small share of the view. Fill levels are
    /// as before, but for the crypt's, nearly twice the others' (its pale
    /// stone shows block by block between the candles), and the haunted
    /// halls', a little brighter and inked (their darks fall toward black,
    /// `Air::ink`). The haze is no thicker than it must be to hide the far
    /// plane, so a light at the end of a long line still lights its wall,
    /// not just its flame. In the damp stages (the haunted halls, the
    /// catacombs) it is a little paler than the unlit dark, so the far end
    /// of an unlit hall stands off from the ribs and pilasters before it (in
    /// the haunted halls, a moonlit air the far plane is seen through); in
    /// the dry ones the far plane is lost in a dark of another hue than the
    /// near shade. Two stages paint their light as well: the crypt and the
    /// haunted halls lay it in steps and frame the view in a dark near
    /// frame (`Air::steps`, `Air::frame`).
    pub(crate) fn stage(theme: Theme) -> Look {
        let look = Look::stage_plain(theme);
        if air_on() {
            look.in_the_dark(Dark::of(theme))
        } else {
            look
        }
    }

    /// A stage as it was before its darkness and its air (`ZRPG_AIR=0`):
    /// every number here is the old look's, to the last one.
    pub(crate) fn stage_plain(theme: Theme) -> Look {
        struct Air {
            sky: [f32; 3],
            density: f32,
            ambient: [f32; 3],
            brightness: f32,
            torch: [f32; 3],
            shade: [f32; 4],
            key: [f32; 4],
            drain: [f32; 3],
            /// How much of its colour distance drains (0 to 1).
            drained: f32,
            /// The hand torch: its lumens and reach...
            hand: (f32, f32),
            /// ...and its hood: its cone, and what it spills all round.
            hood: ((f32, f32), (f32, f32)),
            /// The light laid in steps (`depth_grade.wgsl`): how many to
            /// each halving, and the share of a step dithered into the
            /// next. `SMOOTH`: not stepped.
            steps: (f32, f32),
            /// The dark frame nearest the eye (`depth_grade.wgsl`).
            /// `NO_FRAME`: none.
            frame: Frame,
            /// The darks fall toward black (`DepthGradeUniform::ink`): the
            /// light about which they start to (0: they do not)...
            ink: f32,
            /// ...and the light baked round the flames on its walls
            /// (`depth::Shade`, in each vertex's alpha above 1) burns this
            /// colour (none: none is baked).
            baked: Option<Color>,
            /// How its creatures take its light (`Look::actor`).
            actor: (f32, f32),
        }
        /// What stands right beside you (a doorway's jambs, the pilaster
        /// you pass, the wall at your shoulder), where a place frames its
        /// view (`depth_grade.wgsl`):
        struct Frame {
            /// how much of its light it keeps (1: all of it, no frame)...
            keep: f32,
            /// ...how far what it keeps turns to the shade's hue (0: not
            /// at all)...
            hue: f32,
            /// ...the most light it shows, however much falls on it (0: no
            /// limit)...
            most: f32,
            /// ...darkest nearer the eye than the first, gone from the
            /// second on (world units)...
            reach: (f32, f32),
            /// ...and whether the place's members are framed harder still
            /// (`Look::frames_members`).
            members: bool,
        }
        const SMOOTH: (f32, f32) = (0.0, 0.0);
        // The catacombs' torch flame, sRGB: a warm, deep amber, so the
        // rock it lights turns warm against the slate of its shade.
        const CATACOMBS_TORCH: [f32; 3] = [1.0, 0.74, 0.45];
        const HOODED: ((f32, f32), (f32, f32)) = (HOOD, HOOD_SPILL);
        // Half the dungeon's torch: a weak, low fill under the stage's own
        // lights (`rig.rs`).
        const HAND: (f32, f32) = (3000.0, 4.0);
        const DRAINED: f32 = 0.7;
        let air = match theme {
            // Candle clusters in cold stone dark. The fill is cold, a
            // blue-violet, and nearly twice any other stage's: where no
            // candle reaches, the pale limestone still shows block by
            // block, in the hue of its own shadow, and the dark between
            // two pools is a shape with stone in it. Against that a candle
            // only has to be warm: its light is paler than a torch's (an
            // orange light turns lavender stone to mud), and what it
            // touches goes to cream. The haze is a violet deeper than the
            // unlit stone. The hand torch burns the same pale flame, a
            // little brighter than the other stages' and more narrowly
            // hooded: a warm patch on the flags ahead of you in a corridor
            // no candle lights.
            Theme::Crypt => Air {
                sky: [0.04, 0.042, 0.078],
                density: 0.15,
                ambient: [0.6, 0.68, 1.0],
                brightness: 38.0,
                torch: [1.0, 0.8, 0.56],
                shade: [0.8, 0.92, 1.36, 0.68],
                key: [1.18, 1.0, 0.74, 0.5],
                drain: [0.84, 0.9, 1.1],
                drained: DRAINED,
                hand: (3600.0, 4.0),
                // A narrow hood and next to no spill: the hand torch
                // lights the flags ahead and what stands on them, and the
                // jambs, pilasters and walls right beside you stay in the
                // cold fill, a dark frame round the candlelight beyond.
                hood: ((0.3, 0.74), (130.0, 2.0)),
                // Its light is laid in steps, three to a halving: a
                // candle's pool on the limestone is rings of cream, ochre
                // and violet that meet in a dither, as painted, not a
                // smooth bloom.
                steps: (3.0, 0.5),
                // What stands right beside you (a doorway's jambs, the
                // pilaster you pass, the wall at your shoulder) keeps a
                // half of its light, turned to the cold of the fill, and
                // never shows more than a dim wall does (the hand torch,
                // a hand's breadth from a door frame, made it the
                // brightest and brownest thing in view; cut to a fifth
                // of its light, a frame the torch missed was a black
                // shape with no stone in it): a dark frame of stone round
                // the candlelight you are walking toward, over the cell
                // you stand in. Its members are framed harder still.
                frame: Frame {
                    keep: 0.7,
                    hue: 0.55,
                    most: 0.2,
                    reach: (0.4, 1.15),
                    members: true,
                },
                ink: 0.0,
                baked: None,
                actor: ACTOR,
            },
            // Dull rock under warm lanterns and torches: a dim fill that
            // turns slate in the rock's shade, so the unlit rubble still
            // shows stone by stone, cool against the warm pools; a haze of
            // pale bone-grey a little lighter than the dark, so the far end
            // of a tunnel stands off from the ribs before it, never green:
            // the green is the fungus's and the shrine crystal's alone.
            Theme::Catacombs => Air {
                sky: [0.07, 0.072, 0.08],
                density: 0.16,
                ambient: [0.6, 0.7, 0.86],
                brightness: 170.0,
                torch: CATACOMBS_TORCH,
                shade: [0.78, 0.9, 1.32, 0.6],
                key: [1.15, 1.0, 0.78, 0.4],
                drain: [0.95, 0.97, 1.02],
                drained: DRAINED,
                hand: (4200.0, 4.6),
                hood: HOODED,
                // Its light is laid in steps, three to a halving, dithered
                // where two meet: a lantern's pool on the flags is rings
                // with dark between, never a smooth bloom.
                steps: (2.0, 0.3),
                // What stands right beside you (a rib you pass, a doorway's
                // jambs, the rock at your shoulder) keeps part of its light,
                // turned toward the slate of the shade: a dark frame of
                // rock round the lit middle of the view. Its members are the
                // same rock as its walls, framed as they are.
                frame: Frame {
                    keep: 0.95,
                    hue: 0.15,
                    // The hand torch may light the rock at your shoulder up
                    // to a lit grey, no further: never a pale slab at the
                    // view's edge.
                    most: 0.4,
                    reach: (0.4, 1.3),
                    members: false,
                },
                // Its darks fall toward black: a joint in the fill goes to
                // ink while the faces either side keep their light, so the
                // rock reads in hard darks and lit faces, never a lifted
                // grey murk (the fill is bright enough to carry the faces).
                ink: 0.011,
                // The light its torches bake into the rock round them burns
                // the torches' colour.
                baked: Some(Color::srgb(
                    CATACOMBS_TORCH[0],
                    CATACOMBS_TORCH[1],
                    CATACOMBS_TORCH[2],
                )),
                actor: ACTOR,
            },
            // Sandstone by firelight: the fire is the one warm, saturated
            // colour, and the stone takes it. The fill is a dim mauve,
            // bright enough that the unlit stone shows block by block,
            // arris and pit: what the fire lights goes to a dry cream,
            // what it does not to a dusky grey, and the joints to black
            // (the ink). The shade turns umber on its way down, not blue,
            // and the haze is a deep warm dark a little lighter than the
            // joints, so the far end of a passage is stone in shadow,
            // never a blue-black hole under a warm vault. The torch in
            // your hand burns warmer and reaches further than elsewhere:
            // the flags before you are lit stone, not a dark field.
            Theme::Tombs => Air {
                sky: [0.15, 0.104, 0.084],
                density: 0.12,
                ambient: [0.68, 0.62, 0.72],
                brightness: 80.0,
                torch: [1.0, 0.76, 0.5],
                shade: [0.96, 0.88, 0.98, 0.5],
                key: [1.1, 1.0, 0.84, 0.35],
                drain: [0.92, 0.86, 0.94],
                drained: DRAINED,
                hand: (4400.0, 4.6),
                hood: HOODED,
                // Its light is laid in steps, three to a halving, dithered
                // where two meet: a brazier's pool on the flags is rings of
                // cream, sand and umber with dark between pools, as
                // painted, never a smooth bloom.
                steps: (3.0, 0.5),
                // What stands right beside you (a pier you pass, the jambs
                // of a doorway, the wall at your shoulder) keeps a part of
                // its light, turned toward the umber of the shade, and
                // shows no more than a dim wall does: a dark frame of stone
                // round the firelit middle of the view. Its members are
                // framed as its walls are: they are the same stone.
                frame: Frame {
                    keep: 0.78,
                    hue: 0.5,
                    most: 0.22,
                    reach: (0.4, 1.3),
                    members: false,
                },
                // Its darks fall toward black: a joint in the dim fill goes
                // to ink while the faces either side keep about half their
                // light, so the values run from black to the cream by the
                // fire.
                ink: 0.004,
                // The light its fires bake round them on its walls and
                // flags burns the braziers' colour.
                baked: Some(crate::rig::BRAZIER),
                actor: ACTOR,
            },
            // Black basalt lit from below by its lava: the vents and the
            // seams are the one hot colour, and only what they, the embers
            // and the torches light turns red and orange, in the light's
            // steps; the fill is dim and a little cool of neutral, so the
            // rock the fire does not reach is black-grey stone piece by
            // piece, never a warm field (a fill and a shade of the fire's
            // own colour washed walls, roof and floor one orange-brown, the
            // lava no longer the one hot colour, its seams lost in it). The
            // haze is a smoke a little warm of black, darker than the unlit
            // rock, so a passage's far end is lost in smoke and a torch
            // there still shows its colour.
            Theme::EmberDeep => Air {
                sky: [0.042, 0.034, 0.033],
                density: 0.09,
                // A dim fill a little cool of grey: the rock no fire
                // reaches still shows piece by piece, dark and near
                // neutral, but never the blue-grey of panels from another
                // place (a fill as blue as the crypt's turned the unlit
                // basalt and the members into slate).
                ambient: [0.74, 0.75, 0.8],
                brightness: 100.0,
                // Its torches burn an ember orange, a little short of the
                // lava's own (paler, a lit far wall blew out to cream).
                torch: [1.0, 0.58, 0.3],
                // The shade stays near neutral, a breath cool, so the
                // unlit rock is black-grey basalt; the lit rock turns gold
                // where the fire lights it, and only there. A warm shade
                // (maroon, umber) turned every unlit face the fire's
                // colour: one wash from edge to edge.
                shade: [0.94, 0.95, 1.0, 0.5],
                key: [1.12, 0.98, 0.78, 0.4],
                // Far colours drain toward a dark ember grey, red over
                // green over blue, so a far seam or torch dims through
                // orange and red and never turns salmon (a drain with as
                // much blue as green turned far lava pink).
                drain: [1.04, 0.84, 0.66],
                // Distance drains less of its colour than most places':
                // the fire a passage ends on still burns orange through
                // the smoke, the lit thing you walk toward.
                drained: 0.45,
                // A low torch: the walls at your shoulders stay basalt in
                // the dim fill (a stronger one turned the wall before you
                // one rose), the lit rock is what the lava and the far
                // torches reach: warm light against cool rock.
                hand: (2000.0, 4.0),
                hood: HOODED,
                // Its light is laid in steps, three to a halving, dithered
                // where two meet: a vent's pool on the plates is rings of
                // orange, red and maroon with black rock between pools.
                steps: (3.0, 0.5),
                // What stands right beside you (a column you pass, a
                // doorway's jambs, the rock at your shoulder) keeps part of
                // its light: a dark frame of basalt round the lit middle of
                // the view. It keeps its own hue: the frame's turn greyed
                // what it kept, so the rock at the view's edges stood as
                // grey slabs, panels of another place beside the firelit
                // rock, and a seam of lava at your shoulder went salmon pink.
                frame: Frame {
                    keep: 0.74,
                    hue: 0.0,
                    most: 0.24,
                    reach: (0.4, 1.3),
                    members: false,
                },
                // Its darks fall toward black: a joint in the fill goes to
                // ink while the faces either side keep their light.
                ink: 0.004,
                // The heat its vents and torches bake into the rock round
                // them burns the lava's orange.
                baked: Some(Color::srgb(1.0, 0.46, 0.18)),
                actor: EMBER_ACTOR,
            },
            // Cold gothic halls by night: a violet-blue fill that shows the
            // stone block by block in the dark between the moon's pools
            // (the ink takes its joints to black); shadows that turn
            // indigo, light that stays silver; a night-blue haze a shade
            // paler than the unlit stone, the far plane. The torch in your
            // hand burns a pale cold silver, as the moon does, so the
            // halls' one warmth is their candles.
            Theme::Haunted => Air {
                sky: [0.12, 0.135, 0.2],
                density: 0.2,
                ambient: [0.66, 0.68, 0.84],
                brightness: 28.0,
                torch: [0.82, 0.9, 1.0],
                shade: [0.92, 0.92, 1.14, 0.45],
                key: [1.0, 1.0, 1.04, 0.15],
                drain: [0.8, 0.86, 1.06],
                // Distance drains less of their colour than other places':
                // their one saturated colour, the crimson of a hanging at
                // the far end of a hall, is still red there and not a dull
                // brown.
                drained: 0.45,
                // Their rooms are wide and their fill dim: the torch in
                // your hand throws a little further, enough to show the
                // marble a few slabs ahead.
                hand: (4200.0, 4.6),
                hood: HOODED,
                // Their light is laid in steps, two to a halving, dithered
                // where two meet, so a moon pool on the marble is rings of
                // silver, grey and indigo and a candle's on the stone rings
                // of cream and ochre, as a painter lays them, never a
                // smooth bloom.
                steps: (2.0, 0.4),
                // What stands right beside you (a pilaster you pass, the
                // jambs of a doorway, the wall at your shoulder) is their
                // dark near frame: it keeps this much of its light, turned
                // this far to the shade's indigo, and shows no more than a
                // stone in shadow does, however near the torch in your
                // hand: a frame of stone you look past, at the light in the
                // middle of the view. The walls of the cell you stand in
                // and half the next are its dark near plane.
                frame: Frame {
                    keep: 0.65,
                    hue: 0.45,
                    most: 0.14,
                    reach: (0.4, 1.5),
                    members: false,
                },
                // Their darks fall toward black: a joint in the cold fill
                // goes to ink while the faces either side of it keep about
                // half their light, and what the moon or a candle lights
                // keeps nearly all of it, so the values run from black to
                // near white.
                ink: 0.004,
                // The light they bake round the flames on their walls
                // burns the candles' colour; no other place bakes any.
                baked: Some(crate::rig::CANDLE),
                actor: HAUNTED_ACTOR,
            },
            // Slate and oak: a neutral, faintly warm fill (the kit's shadows
            // are near neutral), amber lanterns; the cold is the windows'.
            // Its flags and slate are drawn from a finer mip (`mip_bias`),
            // as the tombs' are.
            Theme::FallenKeep => Air {
                sky: [0.04, 0.045, 0.06],
                density: 0.15,
                ambient: [0.8, 0.76, 0.7],
                // Enough fill that the slate between two pools shows block
                // by block and the planks overhead board by board: at less,
                // a blind judge read its rooms as two thirds near-black.
                brightness: 26.0,
                torch: [1.0, 0.75, 0.45],
                shade: [1.05, 1.0, 0.94, 0.4],
                key: [1.15, 0.98, 0.76, 0.35],
                drain: [0.95, 0.94, 0.95],
                drained: DRAINED,
                hand: HAND,
                hood: HOODED,
                steps: SMOOTH,
                // What stands right beside you (a post you pass, the wall
                // at your shoulder, the jambs of a doorway) keeps part of
                // its light and shows no more than a dim wall does, however
                // near the torch in your hand: the dark near frame of the
                // corridor the owner holds up, round the lit middle of the
                // view, so near oak never burns orange; but its grain and
                // its joints still show (darker, a judge read the posts at
                // the edges of a view as blurred black slabs).
                frame: Frame {
                    keep: 0.86,
                    hue: 0.3,
                    most: 0.26,
                    reach: (0.4, 1.4),
                    members: false,
                },
                ink: 0.0,
                baked: Some(crate::rig::CANDLE),
                actor: ACTOR,
            },
        };
        let d = Look::DUNGEON;
        let srgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
        let baked = air.baked.map_or(LinearRgba::BLACK, |c| c.to_linear());
        let frame = &air.frame;
        Look {
            sky: srgb(air.sky),
            // With a density of 0.15 or more, the haze lets under 4% through
            // at 12 units, so the far plane never shows.
            fog: FogFalloff::ExponentialSquared {
                density: air.density,
            },
            grade: DepthGradeUniform {
                params: Vec4::new(
                    1.2,
                    8.5,
                    air.drained,
                    if theme == Theme::Tombs {
                        TOMBS_FAR_KEEP
                    } else {
                        0.6
                    },
                ),
                tint: Vec3::from_array(air.drain).extend(frame.keep),
                shade: Vec4::from_array(air.shade),
                key: Vec4::from_array(air.key),
                air: Vec4::ZERO,
                light: Vec4::new(air.steps.0, air.steps.1, frame.hue, frame.most),
                ink: Vec4::new(air.ink, baked.red, baked.green, baked.blue),
                reach: Vec4::new(frame.reach.0, frame.reach.1, 0.0, 0.0),
                ..d.grade
            },
            ambient_color: srgb(air.ambient),
            ambient_brightness: air.brightness,
            view_distance: 12.0,
            torch: srgb(air.torch),
            // The hand torch, at the chest: a weak, low fill under
            // the stage's own lights (`rig.rs`). It is hooded: it shines
            // ahead, on the floor before you and whatever stands there, and
            // less on the walls beside you, which a bare torch made the
            // brightest thing in view: they get its spill, enough to show
            // their stone. The near walls are the dim frame a long view is
            // seen through, never a black one.
            hand_torch: HandTorch {
                lumens: air.hand.0,
                range: air.hand.1,
                held_at: HELD_AT_CHEST,
                cone: Some(air.hood.0),
                spill: air.hood.1,
            },
            actor: air.actor,
            frames_members: frame.members,
            mip_bias: if matches!(theme, Theme::Tombs | Theme::EmberDeep | Theme::FallenKeep) {
                TOMBS_MIP_BIAS
            } else {
                0.0
            },
            ..d
        }
    }

    /// The same place with its darkness and its air ([`Dark`]): the far
    /// distance goes to its own dark, light falls away below its pools, the
    /// air round a flame carries its light, the stone darkens in its
    /// creases, and the torch in your hand reaches a little further into
    /// the dark it is now the one light of, with a centre where you look
    /// and little all round.
    fn in_the_dark(mut self, dark: Dark) -> Look {
        self.sky = Color::srgb(dark.sky[0], dark.sky[1], dark.sky[2]);
        self.grade.dark = Vec4::new(dark.fill.0, dark.fill.1, dark.pool, DARK_BY);
        self.grade.glow = Vec4::new(dark.glow, dark.mist.0, dark.mist.1, dark.crease);
        self.grade.cool = filter(Vec3::from_array(dark.cool.0).extend(dark.cool.1));
        self.grade.beside = Vec4::new(dark.beside, 0.0, 0.0, 0.0);
        self.hand_torch.lumens *= HAND_IN_THE_DARK.0;
        self.hand_torch.range *= HAND_IN_THE_DARK.1;
        let ((inner, outer), spill) = HOOD_IN_THE_DARK;
        self.hand_torch.cone = self.hand_torch.cone.map(|(i, o)| (i * inner, o * outer));
        self.hand_torch.spill.0 *= spill;
        self
    }

    /// The haze colour that, once tonemapped, matches the sky (which is not
    /// tonemapped), so the far distance melts into it without a seam.
    pub fn fog_color(&self) -> Color {
        untonemapped(self.sky)
    }

    /// Set the tint far colours drain toward, keeping how much light the
    /// frame nearest the eye keeps.
    pub fn set_drain(&mut self, tint: Vec3) {
        self.grade.tint = tint.extend(self.grade.tint.w);
    }

    /// Set how much of its painted colour a surface keeps before it is lit:
    /// 1 as painted, 0 grey.
    pub fn set_saturation(&mut self, saturation: f32) {
        self.grade.surface.x = saturation;
    }

    /// Set the split tone: the tint (rgb) and strength (w) of what the light
    /// barely reaches, and of what it lights.
    pub fn set_split(&mut self, shade: Vec4, key: Vec4) {
        self.grade.shade = shade;
        self.grade.key = key;
    }

    /// The shade tint at full strength, normalised to luminance 1: the
    /// colour of this place's dark.
    pub fn shade_tint(&self) -> Color {
        let t = normalised(self.grade.shade);
        Color::linear_rgb(t.x, t.y, t.z)
    }

    /// Whether this place lays its haze in steps (`depth_grade.wgsl`): a
    /// surface that takes them leaves Bevy's smooth haze off.
    pub fn steps_haze(&self) -> bool {
        self.grade.reach.z > 0.0
    }

    /// Wrap a standard material in this place's depth grading.
    pub fn graded(&self, base: StandardMaterial) -> GradedMaterial {
        let mut grade = self.grade;
        grade.shade = normalised(grade.shade);
        grade.key = normalised(grade.key);
        GradedMaterial {
            base,
            extension: DepthGrade { grade },
        }
    }

    /// For a dream room's stone, under the stepped haze: `paint` is the
    /// mean of its paint (linear luma, as the material gives it), so far
    /// off the haze falls on the stone over its drawing, which stays,
    /// fainter with every band (`depth_grade.wgsl`).
    pub fn graded_drawn_far(&self, base: StandardMaterial, paint: f32) -> GradedMaterial {
        let mut material = self.graded(base);
        material.extension.grade.fill.w = paint;
        material
    }

    /// For light itself (what glows at the back of a recess, added over the
    /// stone behind it): graded with distance as the brightest lit pixels
    /// are, which resist the grade (`surface.w`), whatever its own value.
    /// A lamp's glow seen down a long line dims, and keeps its colour.
    pub fn graded_light(&self, base: StandardMaterial) -> GradedMaterial {
        let mut look = self.clone();
        let keep = 1.0 - look.grade.surface.w;
        look.grade.params.z *= keep;
        look.grade.params.w = 1.0 + (look.grade.params.w - 1.0) * keep;
        look.graded(base)
    }

    /// How much bright pixels resist the distance grade here (0 not at
    /// all), as the stone's do.
    pub fn resist(&self) -> f32 {
        self.grade.surface.w
    }

    /// For props: the whole split tone, as the stone round them takes it,
    /// keeping `saturation` of their painted colour (the share their walls
    /// keep, so a piece moves with the stone), and `resist` against
    /// distance (the stone's, [`Look::resist`]; 0 for glowing paint that
    /// should melt into the haze far off). A prop belongs to its room: it
    /// takes the light, hue and tone of what it stands by, never a grade of
    /// its own. A prop drawn as a card keeps `fill` of the light on its
    /// card's face where its rounded sides turn from that light
    /// (`depth_grade.wgsl`).
    pub fn graded_prop(
        &self,
        base: StandardMaterial,
        fill: f32,
        saturation: f32,
        resist: f32,
    ) -> GradedMaterial {
        let mut look = self.clone();
        look.grade.surface.x = saturation;
        look.grade.surface.w = resist;
        look.grade.fill.x = fill;
        // A piece is not the room's stone: no crease runs across it.
        look.grade.glow.w = 0.0;
        look.graded(base)
    }

    /// For creatures: the split tone at the place's share of its strength
    /// and their colours as saturated as it has them (`Look::actor`).
    pub fn graded_actor(&self, base: StandardMaterial) -> GradedMaterial {
        let mut look = self.clone();
        let (tone, saturation) = self.actor;
        look.grade.shade.w *= tone;
        look.grade.key.w *= tone;
        look.grade.surface.x = saturation;
        // Whatever comes right up to you is seen, not framed dark, and
        // in its own colours.
        look.grade.tint.w = 1.0;
        look.grade.light.z = 0.0;
        look.grade.light.w = 0.0;
        look.grade.ink = Vec4::ZERO;
        // In the dark a creature loses less of the fill than the stone
        // behind it does, far off as near: it is seen before the wall is.
        // And it takes the dark's own hue as far as it takes the place's
        // split tone.
        if look.grade.dark.w > 0.0 {
            look.grade.dark.x = 1.0 - (1.0 - look.grade.dark.x) * ACTOR_IN_THE_DARK;
            look.grade.dark.y = 1.0 - (1.0 - look.grade.dark.y) * ACTOR_IN_THE_DARK;
        }
        look.grade.cool.w *= tone;
        look.grade.glow.w = 0.0;
        look.graded(base)
    }
}

/// A tint scaled so its strongest channel is 1, keeping its strength (w):
/// a filter. What is seen through it loses colour and gains none, so no
/// channel of it rises and neither does its luminance.
fn filter(tint: Vec4) -> Vec4 {
    let most = tint.truncate().max_element();
    if most > 0.0 {
        (tint.truncate() / most).extend(tint.w)
    } else {
        tint
    }
}

/// A tint scaled to luminance 1, keeping its strength (w): it shifts colour
/// without brightening or darkening.
fn normalised(tint: Vec4) -> Vec4 {
    let l = tint.truncate().dot(Vec3::new(0.2126, 0.7152, 0.0722));
    if l > 0.0 {
        (tint.truncate() / l).extend(tint.w)
    } else {
        tint
    }
}

/// The colour that, once tonemapped, shows as `color`: for things drawn
/// to match the untonemapped background.
pub fn untonemapped(color: Color) -> Color {
    let c = color.to_linear();
    let luma = c.luminance().min(0.95);
    // Inverse of Reinhard on luminance: out = in / (1 + in).
    let k = 1.0 / (1.0 - luma);
    Color::linear_rgb(c.red * k, c.green * k, c.blue * k)
}

/// What a camera itself makes of a place, apart from its materials' grade
/// ([`DepthGrade`], which goes with the place's own surfaces): the colour
/// behind everything, the haze and the fill. One place's blends into
/// another's ([`CameraLook::mix`]), so a walk from one place into the next
/// changes the air smoothly, not at the swap.
#[derive(Clone, Debug)]
pub struct CameraLook {
    /// The clear colour (linear).
    pub sky: LinearRgba,
    pub fog_color: LinearRgba,
    pub fog: FogFalloff,
    pub sun_glow: LinearRgba,
    pub sun_glow_exponent: f32,
    /// The fill: its colour times its brightness (so a blend moves the
    /// light itself evenly, never through a brighter or a darker one), and
    /// its brightness.
    pub ambient: LinearRgba,
    pub ambient_brightness: f32,
}

impl CameraLook {
    pub fn of(look: &Look) -> CameraLook {
        CameraLook {
            sky: look.sky.to_linear(),
            fog_color: look.fog_color().to_linear(),
            fog: look.fog.clone(),
            sun_glow: look.sun_glow.to_linear(),
            sun_glow_exponent: look.sun_glow_exponent,
            ambient: look.ambient_color.to_linear() * look.ambient_brightness,
            ambient_brightness: look.ambient_brightness,
        }
    }

    /// Under a patchwork dream's sky (`dreamscape::thresholds`): its sky
    /// colour, and its fill's colour.
    pub fn under(mut self, sky: LinearRgba, light: LinearRgba) -> CameraLook {
        self.sky = sky;
        self.fog_color = untonemapped(Color::LinearRgba(sky)).to_linear();
        self.ambient = light * self.ambient_brightness;
        self
    }

    /// The fill's colour, as the camera takes it.
    pub fn ambient_color(&self) -> LinearRgba {
        if self.ambient_brightness > 0.0 {
            self.ambient * (1.0 / self.ambient_brightness)
        } else {
            self.ambient
        }
    }

    /// `k` of the way from this look to `to` (0 this, 1 that), every part
    /// moving evenly. A haze of another kind (a dream's linear one against
    /// a stage's) cannot be blended: this one's is kept ([`apply_look`]
    /// changes it at the swap).
    pub fn mix(&self, to: &CameraLook, k: f32) -> CameraLook {
        let k = k.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * k;
        let fog = match (&self.fog, &to.fog) {
            (
                FogFalloff::ExponentialSquared { density: a },
                FogFalloff::ExponentialSquared { density: b },
            ) => FogFalloff::ExponentialSquared {
                density: lerp(*a, *b),
            },
            (FogFalloff::Exponential { density: a }, FogFalloff::Exponential { density: b }) => {
                FogFalloff::Exponential {
                    density: lerp(*a, *b),
                }
            }
            (FogFalloff::Linear { start: a, end: b }, FogFalloff::Linear { start: c, end: d }) => {
                FogFalloff::Linear {
                    start: lerp(*a, *c),
                    end: lerp(*b, *d),
                }
            }
            (fog, _) => fog.clone(),
        };
        CameraLook {
            sky: self.sky.mix(&to.sky, k),
            fog_color: self.fog_color.mix(&to.fog_color, k),
            fog,
            sun_glow: self.sun_glow.mix(&to.sun_glow, k),
            sun_glow_exponent: lerp(self.sun_glow_exponent, to.sun_glow_exponent),
            ambient: self.ambient.mix(&to.ambient, k),
            ambient_brightness: lerp(self.ambient_brightness, to.ambient_brightness),
        }
    }

    /// Whether the two hazes are of one kind (and so blend).
    pub fn blends_with(&self, other: &CameraLook) -> bool {
        std::mem::discriminant(&self.fog) == std::mem::discriminant(&other.fog)
    }

    /// The same look, to the last bit (so the camera is touched only when
    /// it changes).
    fn same(&self, other: &CameraLook) -> bool {
        let fog = |f: &FogFalloff| match f {
            FogFalloff::Linear { start, end } => [*start, *end, 0.0],
            FogFalloff::Exponential { density } => [*density, 0.0, 1.0],
            FogFalloff::ExponentialSquared { density } => [*density, 0.0, 2.0],
            FogFalloff::Atmospheric { .. } => [f32::NAN; 3],
        };
        self.sky == other.sky
            && self.fog_color == other.fog_color
            && fog(&self.fog) == fog(&other.fog)
            && self.sun_glow == other.sun_glow
            && self.sun_glow_exponent == other.sun_glow_exponent
            && self.ambient == other.ambient
            && self.ambient_brightness == other.ambient_brightness
    }

    /// Dress a camera in it.
    pub fn apply(&self, camera: &mut Camera, fog: &mut DistanceFog, ambient: &mut AmbientLight) {
        camera.clear_color = ClearColorConfig::Custom(Color::LinearRgba(self.sky));
        fog.color = Color::LinearRgba(self.fog_color);
        fog.falloff = self.fog.clone();
        fog.directional_light_color = Color::LinearRgba(self.sun_glow);
        fog.directional_light_exponent = self.sun_glow_exponent;
        ambient.color = Color::LinearRgba(self.ambient_color());
        ambient.brightness = self.ambient_brightness;
    }
}

/// A patchwork dream's air as its thresholds have blended it so far
/// (`dreamscape::thresholds`): which floor, the sky colour and the fill's
/// colour.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct DreamAir(pub Option<((u64, u32), LinearRgba, LinearRgba)>);

/// How a place's camera looks as it is walked into: as [`Look::at`], a
/// patchwork dream under the sky of the room you arrive in.
pub fn camera_look_at(w: Whereabouts) -> CameraLook {
    let look = CameraLook::of(&Look::at(w));
    match w.place {
        Place::Dream(id) if id != zrpg_core::dream::SANCTUM => {
            let room = crate::dreamscape::theme_look(crate::dreamscape::start_theme(id));
            look.under(room.sky.to_linear(), room.ambient_color.to_linear())
        }
        _ => look,
    }
}

pub struct AtmospherePlugin;

impl Plugin for AtmospherePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "depth_grade.wgsl");
        app.add_plugins(MaterialPlugin::<GradedMaterial>::default())
            .init_resource::<DreamAir>()
            .add_systems(
                Update,
                apply_look
                    .in_set(Frame::Present)
                    .after(crate::view::Eye)
                    .after(crate::dreamscape::thresholds),
            );
    }
}

/// What [`apply_look`] keeps from frame to frame: the place it last set
/// the far plane and the mips for, the look of the place in view as last
/// seen (a walk out of it blends from that), the looks of places walked
/// toward, and the look last given the camera.
#[derive(Default)]
pub(crate) struct Dressed {
    place: Option<Whereabouts>,
    here: Option<(Whereabouts, CameraLook)>,
    known: Vec<(Whereabouts, CameraLook)>,
    given: Option<CameraLook>,
}

/// Dress the camera for the place the player is in. Walking from one
/// place into the next (`arch::Passage`), the clear colour, the haze and
/// the fill move from the one's to the other's over the glide and the
/// dither, reaching the next's as it clears; within a place they are one.
/// What cannot blend changes at the swap, under the dither: the far plane,
/// the mip bias, a haze of another kind, and every surface's own grade
/// (`DepthGrade`: the next area's surfaces are its own, graded as its
/// place grades them, from the first frame they are drawn).
pub(crate) fn apply_look(
    run: Res<Run>,
    passage: Option<Res<Passage>>,
    air: Option<Res<DreamAir>>,
    mut commands: Commands,
    mut dressed: Local<Dressed>,
    mut cams: Query<
        (
            Entity,
            &mut Camera,
            &mut DistanceFog,
            &mut AmbientLight,
            &mut Projection,
        ),
        With<PlayerCamera>,
    >,
) {
    let _span = crate::spans::span("look:apply_look");
    let place = run.floor.whereabouts();
    let floor = (run.run_seed, run.depth);
    let look = Look::of(&run.floor);
    let mut here = CameraLook::of(&look);
    if let Some((f, sky, light)) = air.and_then(|a| a.0)
        && f == floor
    {
        here = here.under(sky, light);
    }
    let dressed = &mut *dressed;
    let between = passage.and_then(|p| p.between().map(|w| (w, p.look)));
    // Not yet through: the place in view is the one a walk blends from.
    if between.is_none_or(|((from, _), _)| from == place) {
        dressed.here = Some((place, here.clone()));
    }
    let shown = match between {
        Some(((from, to), k)) => {
            let from_look = match &dressed.here {
                Some((w, l)) if *w == from => l.clone(),
                _ => dressed.look_at(from),
            };
            let to_look = if to == place {
                here
            } else {
                dressed.look_at(to)
            };
            let mut mixed = from_look.mix(&to_look, k);
            if !from_look.blends_with(&to_look) {
                mixed.fog = look.fog.clone();
            }
            mixed
        }
        None => here,
    };
    let fresh = dressed.place != Some(place);
    if !fresh && dressed.given.as_ref().is_some_and(|g| g.same(&shown)) {
        return;
    }
    for (entity, mut camera, mut fog, mut ambient, mut projection) in &mut cams {
        if fresh {
            if look.mip_bias == 0.0 {
                commands.entity(entity).remove::<MipBias>();
            } else {
                commands.entity(entity).insert(MipBias(look.mip_bias));
            }
            if let Projection::Perspective(p) = projection.as_mut() {
                p.far = look.view_distance;
            }
            dressed.place = Some(place);
        }
        shown.apply(&mut camera, &mut fog, &mut ambient);
        dressed.given = Some(shown.clone());
    }
}

impl Dressed {
    /// A place's look as it is walked into, worked out once.
    fn look_at(&mut self, w: Whereabouts) -> CameraLook {
        if let Some((_, l)) = self.known.iter().find(|(k, _)| *k == w) {
            return l.clone();
        }
        let l = camera_look_at(w);
        // A few places at most: the next, and the one left.
        if self.known.len() >= 4 {
            self.known.remove(0);
        }
        self.known.push((w, l.clone()));
        l
    }
}

#[derive(Clone, Copy, Debug, Reflect, ShaderType)]
pub struct DepthGradeUniform {
    /// near, far, desaturation, brightness at far.
    params: Vec4,
    /// rgb: tint of the drained colour. w: how much of its light a wall or
    /// a ceiling right at the eye keeps (1: all of it, as everywhere but
    /// the crypt and the haunted halls): what stands beside you is a dark
    /// frame round the view, and comes into the light over the first cell
    /// (`reach`).
    tint: Vec4,
    /// Dissolving like a dream: x is how far gone (0 whole, 1 vanished), y
    /// the size of the pixel grid it breaks up on. A blow landing: z its
    /// force, already fading (0 none, 1 the hardest), w seconds since.
    dream: Vec4,
    /// x: albedo saturation (1 as painted); y, z: the illumination band
    /// (light over paint) over which the split tone moves from shade to key;
    /// w: how much bright pixels resist distance grading (0 not at all).
    surface: Vec4,
    /// The split tone: rgb the tint of what the light barely reaches, w its
    /// strength...
    shade: Vec4,
    /// ...and of what it lights. Whole vec4s keep the uniform in 16-byte
    /// rows, as WebGL2 needs.
    key: Vec4,
    /// For low mist (`mist.rs`): it is gone nearer the eye than x and whole
    /// from y on (y of 0: not mist, nothing fades). For a creature's tells
    /// (`enemies.rs`): z is how bright a hot rim runs round its outline
    /// (0: none), w how far its emission follows its own picture (0: a flat
    /// glow, as everywhere else; 1: its darks stay dark).
    air: Vec4,
    /// The light laid in steps: x how many it falls through as it halves
    /// (0: smooth, as everywhere but the crypt and the haunted halls), y
    /// the share of each step that is dithered into the next. z: how far
    /// the dark frame nearest the eye (`tint.w`) turns to the shade's hue.
    /// w: the most light that frame shows (0: no limit).
    light: Vec4,
    /// The darks fall to black: x is the light (linear, as lit) about which
    /// they start to (0: they do not, as everywhere but the haunted halls);
    /// a surface lit `x` keeps half of it, one lit far more keeps nearly
    /// all. y, z, w: the colour (linear) of the light baked into a surface's
    /// vertices (their alpha above 1: a flame's glow on the stone round it,
    /// `depth::Shade`), laid on the paint like any light (zero: none is).
    ink: Vec4,
    /// How far the dark frame nearest the eye (`tint.w`) reaches, each
    /// place that frames its view its own way: darkest nearer than x, gone
    /// from y on (world units). z, w: spare.
    reach: Vec4,
    /// For a prop drawn as a card (`prop_view`): x is how much of the light
    /// on its card's own face it keeps where its rounded sides turn away
    /// from that light (0: none, as everywhere else). y, z: the open sky's
    /// light on a dream room. w: the mean of a dream room's paint, whose
    /// drawing then stays in its far haze (0: none, as everywhere else).
    fill: Vec4,
    /// For a creature's or a prop's card with a sheet of painted normals
    /// (`sprite_normals::Relief`): x is how far that relief counts (0: it
    /// has none, as everything else; 1: as its sheet draws it); y the
    /// share of what the room's lamps throw that it keeps whatever way its
    /// card faces (0: none); z its rim (above 0: the lamps beside it draw
    /// a line of their light down that side of its outline); w by how many
    /// halvings its face falls when the lamps stand behind it (0: none).
    relief: Vec4,
    /// Darkness (`ZRPG_AIR`, [`Dark`]): the even fill keeps x of itself
    /// far from the eye and y near it, and what any light throws keeps all
    /// of its own; z is the level a pool of light holds (light over
    /// paint); far is from w on (world units; 0: the fill is whole, as
    /// everywhere but the stages).
    dark: Vec4,
    /// The air (`ZRPG_AIR`, [`Dark`]): x how much of a flame's light the
    /// air between it and the eye scatters (0: none), y how many times
    /// thicker the low mist is than the air, z how high it lies (world
    /// units). w: how far the stone darkens in its creases, where a wall
    /// meets the floor and the ceiling and where its corners are baked
    /// dark (0: not at all).
    glow: Vec4,
    /// The dark's own hue (`ZRPG_AIR`, [`Dark`]): rgb the tint, of a
    /// luminance of 1, that the deepest bands of light turn to; w how far
    /// they do (0: not at all, as everywhere but the stages).
    cool: Vec4,
    /// Nothing lit by nothing (`ZRPG_AIR`, [`Dark`]): x how far what
    /// stands beside the eye in the hand's light alone is held to the
    /// place's dark (0: not at all). y, z, w: spare.
    beside: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct DepthGrade {
    #[uniform(100)]
    grade: DepthGradeUniform,
}

impl DepthGrade {
    /// Make the surface a window onto the next area (`beyond.rs`): it
    /// draws nothing but its depth, and clears the picture where it lies
    /// (alpha 0), for the next area, drawn by another eye, to show
    /// through; on `reveal` of the pixels (0 none, 1 all), in the art's own
    /// 4 x 4 dither, so a glimpse it opens over gives way pixel by pixel.
    /// (`fill.w` below -1; a dream room's paint mean is never negative.)
    pub fn set_window(&mut self, reveal: f32) {
        self.grade.fill.w = -1.0 - reveal.clamp(0.0, 1.0);
    }

    /// A card's painted relief (`sprite_normals`): how its sheet of
    /// normals turns the light on it.
    pub(crate) fn set_relief(&mut self, relief: crate::sprite_normals::Relief) {
        self.grade.relief = Vec4::new(relief.turn, relief.wrap, relief.rim, relief.shade);
    }

    /// How a card's painted relief turns the light on it, if it has one.
    #[cfg(test)]
    pub(crate) fn relief(&self) -> Option<crate::sprite_normals::Relief> {
        let r = self.grade.relief;
        (r.x > 0.0).then_some(crate::sprite_normals::Relief {
            turn: r.x,
            wrap: r.y,
            rim: r.z,
            shade: r.w,
        })
    }

    /// How much of the window is revealed, if the surface is one.
    pub fn window(&self) -> Option<f32> {
        (self.grade.fill.w <= -1.0).then(|| -1.0 - self.grade.fill.w)
    }

    /// Dissolve the surface: `amount` 0 leaves it whole, 1 takes it all;
    /// it breaks up on a grid of `pixels` across its texture.
    pub fn set_dissolve(&mut self, amount: f32, pixels: f32) {
        self.grade.dream.x = amount;
        self.grade.dream.y = pixels;
    }

    pub fn dissolve(&self) -> f32 {
        self.grade.dream.x
    }

    /// Ripple the surface from a blow of `force` (0..1, fading) that landed
    /// `age` seconds ago; force 0 leaves it still.
    pub fn set_impact(&mut self, force: f32, age: f32) {
        self.grade.dream.z = force;
        self.grade.dream.w = age;
    }

    pub fn impact(&self) -> (f32, f32) {
        (self.grade.dream.z, self.grade.dream.w)
    }

    /// A place's members (its ribs, pilasters and door frames, and the
    /// trims cut from the same stone) are framed harder than its walls,
    /// where the place frames its view at all (`depth_grade.wgsl`) and
    /// frames them so (`Look::frames_members`: the crypt's): the nearest
    /// of them keep half as much light again, show no more than a wall in
    /// shadow does, and are wholly in the shade's hue. A wall beside you
    /// is a lit surface with a carving on it; a door frame a hand's
    /// breadth away is what you look past.
    pub fn frame_harder(&mut self) {
        if self.grade.light.w > 0.0 {
            self.grade.tint.w *= 0.8;
            self.grade.light.w *= 0.6;
            self.grade.light.z = 1.0;
        }
    }

    /// How its frame nearest the eye is drawn: how much light it keeps,
    /// how far that turns to the shade's hue, and the most it shows.
    #[cfg(test)]
    pub fn frame(&self) -> (f32, f32, f32) {
        (self.grade.tint.w, self.grade.light.z, self.grade.light.w)
    }

    /// A creature's tells: a hot rim round its outline, `rim` bright (0:
    /// none), and its emission following its own picture by `own` (0: a
    /// flat glow; 1: lit parts flare, darks stay dark).
    pub fn set_tell(&mut self, rim: f32, own: f32) {
        self.grade.air.z = rim;
        self.grade.air.w = own;
    }

    pub fn tell(&self) -> (f32, f32) {
        (self.grade.air.z, self.grade.air.w)
    }

    /// Fade the surface out toward the eye: gone nearer than `from`, whole
    /// from `to` on (world units). For mist, which lies ahead of you and
    /// never around you.
    pub fn set_near_fade(&mut self, from: f32, to: f32) {
        self.grade.air.x = from;
        self.grade.air.y = to;
    }
}

impl MaterialExtension for DepthGrade {
    fn fragment_shader() -> ShaderRef {
        "embedded://zrpg/depth_grade.wgsl".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reinhard on luminance, as the camera's tonemapping does it.
    fn tonemap(c: LinearRgba) -> LinearRgba {
        let l = c.luminance();
        let k = (l / (1.0 + l)) / l;
        LinearRgba::rgb(c.red * k, c.green * k, c.blue * k)
    }

    /// Every look there is: the places, the stages and the dream rooms.
    fn every_look() -> Vec<Look> {
        let mut looks = vec![Look::DUNGEON, Look::RUINS, Look::SANCTUM, Look::DREAM];
        looks.extend(Theme::ALL.map(Look::stage));
        looks.extend((0..crate::dream_pool::THEMES.len()).map(crate::dreamscape::theme_look));
        looks
    }

    #[test]
    fn the_uniform_keeps_whole_rows() {
        // Sixteen rows of four floats: WebGL2 takes a uniform in whole
        // rows (eleven, one for the cards' painted relief, `relief`, and
        // four for the dark, the air, the dark's own hue and what the
        // place holds beside the eye, `ZRPG_AIR`).
        assert_eq!(DepthGradeUniform::min_size().get(), 256);
    }

    /// The uniform with its darkness and air rows put by, for comparing
    /// the rest of it.
    fn out_of_the_dark(mut grade: DepthGradeUniform) -> String {
        grade.dark = Vec4::ZERO;
        grade.glow = Vec4::ZERO;
        grade.cool = Vec4::ZERO;
        grade.beside = Vec4::ZERO;
        format!("{grade:?}")
    }

    #[test]
    fn out_of_the_dark_a_stage_is_the_look_it_always_had() {
        // `ZRPG_AIR=0` gives `Look::stage_plain`: no darkness, no glow in
        // the air, no crease (the shader's blocks are off at zero), and
        // every other number is the old stage's (the tests below pin them
        // through `Look::stage`, whose other rows the dark leaves be). No
        // place but a stage has any of it.
        for theme in Theme::ALL {
            let plain = Look::stage_plain(theme);
            assert_eq!(plain.grade.dark, Vec4::ZERO, "{theme:?}");
            assert_eq!(plain.grade.glow, Vec4::ZERO, "{theme:?}");
            assert_eq!(plain.grade.cool, Vec4::ZERO, "{theme:?}");
            assert_eq!(plain.grade.beside, Vec4::ZERO, "{theme:?}");
        }
        let mut others = vec![Look::DUNGEON, Look::RUINS, Look::SANCTUM, Look::DREAM];
        others.extend((0..crate::dream_pool::THEMES.len()).map(crate::dreamscape::theme_look));
        for look in others {
            assert_eq!(look.grade.dark, Vec4::ZERO);
            assert_eq!(look.grade.glow, Vec4::ZERO);
            assert_eq!(look.grade.cool, Vec4::ZERO);
            assert_eq!(look.grade.beside, Vec4::ZERO);
        }
    }

    #[test]
    fn the_dark_changes_only_what_it_names() {
        for theme in Theme::ALL {
            let plain = Look::stage_plain(theme);
            let dark = Dark::of(theme);
            let look = plain.clone().in_the_dark(dark);
            // The far distance goes to a deeper shade of the place's own
            // haze: darker in every channel, never black, and the haze
            // still meets it (`Look::fog_color` follows the sky).
            let (was, is) = (plain.sky.to_linear(), look.sky.to_linear());
            assert!(
                is.red < was.red && is.green < was.green && is.blue < was.blue,
                "{theme:?}"
            );
            assert!(is.luminance() > 0.3 * was.luminance(), "{theme:?}");
            // The grade's other rows, the fill, the haze's thickness and
            // the far plane are the old ones.
            assert_eq!(
                out_of_the_dark(look.grade),
                out_of_the_dark(plain.grade),
                "{theme:?}"
            );
            assert_eq!(
                look.ambient_brightness, plain.ambient_brightness,
                "{theme:?}"
            );
            assert_eq!(look.ambient_color, plain.ambient_color, "{theme:?}");
            assert_eq!(
                format!("{:?}", look.fog),
                format!("{:?}", plain.fog),
                "{theme:?}"
            );
            assert_eq!(look.view_distance, plain.view_distance, "{theme:?}");
            assert_eq!(look.actor, plain.actor, "{theme:?}");
            // The torch in your hand burns as it did and reaches further,
            // held as it was; its hood is closer and it spills less.
            assert_eq!(
                look.hand_torch.lumens,
                plain.hand_torch.lumens * HAND_IN_THE_DARK.0
            );
            assert_eq!(
                look.hand_torch.range,
                plain.hand_torch.range * HAND_IN_THE_DARK.1
            );
            let ((inner, outer), spill) = HOOD_IN_THE_DARK;
            assert_eq!(
                look.hand_torch.cone,
                plain.hand_torch.cone.map(|(i, o)| (i * inner, o * outer)),
                "{theme:?}"
            );
            let (was, is) = (plain.hand_torch.cone, look.hand_torch.cone);
            assert!(
                was.zip(is)
                    .is_some_and(|(was, is)| is.0 < was.0 && is.1 < was.1 && is.0 < is.1),
                "{theme:?}"
            );
            assert_eq!(
                look.hand_torch.spill,
                (plain.hand_torch.spill.0 * spill, plain.hand_torch.spill.1),
                "{theme:?}"
            );
            assert_eq!(
                look.hand_torch.held_at, plain.hand_torch.held_at,
                "{theme:?}"
            );
            // The fill is taken back, more of it far from the eye than
            // near it, and never all of it: the near-black still holds
            // its joints and shapes.
            let (far, near) = dark.fill;
            assert!(0.1 < far && far < near && near < 1.0, "{theme:?}");
            assert_eq!(look.grade.dark, Vec4::new(far, near, dark.pool, DARK_BY));
            // The dark's own hue: a filter whose strongest channel is 1
            // (it takes colour away and adds none: its luminance is under
            // 1, never over), cooler than the place's fire (more blue than
            // red), and never the whole of a band's colour.
            let cool = look.grade.cool;
            let luma = cool.truncate().dot(Vec3::new(0.2126, 0.7152, 0.0722));
            assert_eq!(cool.truncate().max_element(), 1.0, "{theme:?}");
            assert!(cool.truncate().min_element() > 0.3, "{theme:?}");
            assert!(luma < 1.0 && luma > 0.5, "{theme:?}: {luma}");
            assert!(cool.z > cool.x, "{theme:?}");
            assert_eq!(cool.w, dark.cool.1, "{theme:?}");
            assert!(cool.w > 0.0 && cool.w < 1.0, "{theme:?}");
            // What stands beside the eye in the hand's light alone is held
            // to the dark everywhere but in the keep, whose timber posts
            // are dark already.
            assert_eq!(look.grade.beside.x, dark.beside, "{theme:?}");
            assert_eq!(
                dark.beside,
                if theme == Theme::FallenKeep { 0.0 } else { 1.0 },
                "{theme:?}"
            );
            // A pool holds its level well above the place's fill, so the
            // fill alone is in the dark (`atmosphere.rs`: the fill lights
            // a surface 0.00446 x its linear luminance x its brightness).
            let fill =
                0.00446 * plain.ambient_color.to_linear().luminance() * plain.ambient_brightness;
            assert!(
                dark.pool > 5.0 * fill && dark.pool < 14.0 * fill,
                "{theme:?}: {fill}"
            );
            assert_eq!(
                look.grade.glow,
                Vec4::new(dark.glow, dark.mist.0, dark.mist.1, dark.crease)
            );
            // A creature loses less of the fill than the stone does and
            // takes less of the dark's hue, and no crease runs across it
            // or across a prop.
            let actor = look
                .graded_actor(StandardMaterial::default())
                .extension
                .grade;
            assert!(actor.dark.x > far && actor.dark.x < 1.0, "{theme:?}");
            assert!(actor.dark.y > near && actor.dark.y < 1.0, "{theme:?}");
            assert!(actor.cool.w > 0.0 && actor.cool.w < cool.w, "{theme:?}");
            assert_eq!(actor.glow.w, 0.0);
            let prop = look.graded_prop(StandardMaterial::default(), 0.5, 1.0, 0.6);
            assert_eq!(prop.extension.grade.glow.w, 0.0);
            assert_eq!(prop.extension.grade.dark, look.grade.dark);
            assert_eq!(prop.extension.grade.cool, look.grade.cool);
        }
    }

    #[test]
    fn the_cool_of_the_dark_never_brightens() {
        // The shader's own line (`depth_grade.wgsl`, "the dark's own
        // hue"): a texel times `mix(1, cool.rgb, cool.w * deep)`. Whatever
        // its paint and however deep its band, no channel of it rises and
        // neither does its luminance: the dark is a hue and a deeper
        // black, never a lift into grey. And it is cooler: it keeps more
        // of its blue than of its red.
        let weights = Vec3::new(0.2126, 0.7152, 0.0722);
        let paints = [
            // Umber sandstone by firelight, a navy shade, a grey, and
            // the three strongest colours a texel could have.
            Vec3::new(0.62, 0.34, 0.2),
            Vec3::new(0.2, 0.24, 0.42),
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(0.9, 0.05, 0.02),
            Vec3::new(0.02, 0.9, 0.05),
            Vec3::new(0.01, 0.01, 0.6),
        ];
        for theme in Theme::ALL {
            let look = Look::stage_plain(theme).in_the_dark(Dark::of(theme));
            let actor = look
                .graded_actor(StandardMaterial::default())
                .extension
                .grade
                .cool;
            for cool in [look.grade.cool, actor] {
                for paint in paints {
                    for deep in [0.0, 0.25, 0.5, 1.0] {
                        let seen = paint * Vec3::ONE.lerp(cool.truncate(), cool.w * deep);
                        assert!(seen.cmple(paint).all(), "{theme:?}: {paint} {seen}");
                        assert!(seen.dot(weights) <= paint.dot(weights), "{theme:?}");
                        assert!(seen.z * paint.x >= paint.z * seen.x, "{theme:?}");
                        if deep == 0.0 {
                            assert_eq!(seen, paint, "{theme:?}");
                        } else {
                            assert!(seen.dot(weights) < paint.dot(weights), "{theme:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn each_stage_has_its_own_dark() {
        // (the far dark, sRGB; the share of the fill kept far and near; the
        // level a pool holds; the dark's own hue and how far the deepest
        // bands turn to it; the air's glow; the mist; the crease)
        type Pinned = (
            [f32; 3],
            (f32, f32),
            f32,
            ([f32; 3], f32),
            f32,
            (f32, f32),
            f32,
        );
        let pinned = |theme| -> Pinned {
            match theme {
                Theme::Tombs => (
                    [0.07, 0.046, 0.036],
                    (0.22, 0.4),
                    1.2,
                    ([0.58, 0.64, 1.0], 0.8),
                    0.0065,
                    (2.0, 0.22),
                    0.5,
                ),
                Theme::Crypt => (
                    [0.028, 0.03, 0.058],
                    (0.12, 0.2),
                    0.7,
                    ([0.5, 0.62, 1.0], 0.8),
                    0.0065,
                    (2.5, 0.25),
                    0.5,
                ),
                Theme::Catacombs => (
                    [0.04, 0.042, 0.05],
                    (0.22, 0.4),
                    2.0,
                    ([0.6, 0.7, 1.0], 0.75),
                    0.0065,
                    (2.0, 0.22),
                    0.5,
                ),
                Theme::Haunted => (
                    [0.06, 0.07, 0.115],
                    (0.22, 0.4),
                    0.5,
                    ([0.55, 0.66, 1.0], 0.75),
                    0.0065,
                    (2.5, 0.25),
                    0.5,
                ),
                Theme::FallenKeep => (
                    [0.03, 0.034, 0.046],
                    (0.18, 0.36),
                    0.55,
                    ([0.6, 0.72, 1.0], 0.75),
                    0.0065,
                    (2.0, 0.22),
                    0.5,
                ),
                Theme::EmberDeep => (
                    [0.034, 0.026, 0.025],
                    (0.2, 0.36),
                    1.6,
                    ([0.68, 0.7, 1.0], 0.7),
                    0.0065,
                    (2.0, 0.25),
                    0.5,
                ),
            }
        };
        for theme in Theme::ALL {
            let dark = Dark::of(theme);
            assert_eq!(
                (
                    dark.sky,
                    dark.fill,
                    dark.pool,
                    dark.cool,
                    dark.glow,
                    dark.mist,
                    dark.crease
                ),
                pinned(theme),
                "{theme:?}"
            );
        }
    }

    #[test]
    fn only_the_tombs_keep_more_of_their_light_far_off() {
        // A tombs passage ends on stone in shadow, its distance carried by
        // the warm haze: the far grade keeps more of its light there than
        // the 0.6 every other stage keeps.
        let tombs = Look::stage(Theme::Tombs).grade.params.w;
        assert_eq!(tombs, TOMBS_FAR_KEEP);
        assert!((0.6..1.0).contains(&tombs), "{tombs}");
        for theme in Theme::ALL.into_iter().filter(|&t| t != Theme::Tombs) {
            assert_eq!(Look::stage(theme).grade.params.w, 0.6, "{theme:?}");
        }
    }

    #[test]
    fn only_the_tombs_the_ember_deep_the_keep_and_the_ruins_draw_their_surfaces_from_a_finer_mip() {
        // The tombs' and the ruins' hand-placed stone keeps its grain a few
        // cells off (the ruins' sunlit paving, seen at a slant, would
        // otherwise smear into streaks): their surfaces are drawn from half
        // a mip finer than their distance asks, no more (a whole mip would
        // shimmer as you walk). So are the Ember deep's plates, seen low and
        // long down its passages (a blind judge read them as blurred), and
        // the fallen keep's flags and slate (read as smeared photographs a
        // few cells off). Every other look is drawn as its distance asks.
        for (what, bias) in [
            ("tombs", Look::stage(Theme::Tombs).mip_bias),
            ("ember deep", Look::stage(Theme::EmberDeep).mip_bias),
            ("fallen keep", Look::stage(Theme::FallenKeep).mip_bias),
            ("ruins", Look::RUINS.mip_bias),
        ] {
            assert!((-0.8..=-0.3).contains(&bias), "{what} {bias}");
        }
        let mut others = vec![Look::DUNGEON, Look::SANCTUM, Look::DREAM];
        others.extend(
            Theme::ALL
                .into_iter()
                .filter(|&t| !matches!(t, Theme::Tombs | Theme::EmberDeep | Theme::FallenKeep))
                .map(Look::stage),
        );
        others.extend((0..crate::dream_pool::THEMES.len()).map(crate::dreamscape::theme_look));
        for look in others {
            assert_eq!(look.mip_bias, 0.0, "{:?}", look.sky);
        }
    }

    #[test]
    fn only_the_crypt_the_haunted_halls_the_tombs_the_catacombs_the_ember_deep_and_the_dreams_step_their_light()
     {
        // The light laid in steps and the dark frame nearest the eye are
        // the crypt's, the haunted halls', the tombs', the catacombs' and
        // the Ember deep's, each in its own measure; the darks that fall to
        // black are all of theirs but the crypt's: every other look
        // leaves them all alone (no steps, all of its light kept), so it
        // draws as it always did, but for the fallen keep's dark near
        // frame (its light still smooth).
        let crypt = Look::stage(Theme::Crypt).grade;
        let haunted = Look::stage(Theme::Haunted).grade;
        let tombs = Look::stage(Theme::Tombs).grade;
        let catacombs = Look::stage(Theme::Catacombs).grade;
        let ember = Look::stage(Theme::EmberDeep).grade;
        assert!(
            (2.0..=4.0).contains(&ember.light.x),
            "{} steps",
            ember.light.x
        );
        assert!(
            (2.0..=4.0).contains(&catacombs.light.x),
            "{} steps",
            catacombs.light.x
        );
        assert!(
            (2.0..=4.0).contains(&tombs.light.x),
            "{} steps",
            tombs.light.x
        );
        assert!(
            (2.0..=4.0).contains(&crypt.light.x),
            "{} steps",
            crypt.light.x
        );
        assert!(
            (1.0..=4.0).contains(&haunted.light.x),
            "{} steps",
            haunted.light.x
        );
        for g in [crypt, haunted, tombs, catacombs, ember] {
            // The dither spans part of a step: flat bands between.
            assert!(g.light.y > 0.0 && g.light.y < 1.0);
            // A dark frame that shows no more than a dim wall does, over
            // the cell you stand in (WGSL's smoothstep wants its edges in
            // order).
            assert!(g.light.w > 0.0);
            assert!(
                0.0 < g.reach.x && g.reach.x < g.reach.y && g.reach.y <= 1.5,
                "{:?}",
                g.reach
            );
            // It is not mist (which fades toward the eye).
            assert_eq!(g.air.y, 0.0);
        }
        // A dark frame, but one with its stone still in it.
        assert!(
            (0.15..0.75).contains(&crypt.tint.w),
            "frame {}",
            crypt.tint.w
        );
        assert!((0.3..1.0).contains(&haunted.tint.w), "{}", haunted.tint.w);
        assert!((0.3..1.0).contains(&tombs.tint.w), "{}", tombs.tint.w);
        assert!(
            (0.3..1.0).contains(&catacombs.tint.w),
            "{}",
            catacombs.tint.w
        );
        assert!((0.3..1.0).contains(&ember.tint.w), "{}", ember.tint.w);
        for g in [haunted, tombs, catacombs, ember] {
            assert!(g.ink.x > 0.0 && g.ink.x < 0.02);
        }
        assert_eq!(crypt.ink, Vec4::ZERO);
        // The dream rooms step their light too, and frame their view a
        // little, but never ink their darks: the pause between places.
        let dreams = [Look::SANCTUM, Look::DREAM]
            .into_iter()
            .chain((0..crate::dream_pool::THEMES.len()).map(crate::dreamscape::theme_look));
        for look in dreams {
            let g = look.grade;
            assert!(g.light.x >= 2.0 && g.light.y > 0.0, "{:?}", look.sky);
            assert!(g.tint.w < 1.0 && g.tint.w >= 0.5, "{:?}", look.sky);
            assert_eq!(g.ink, Vec4::ZERO, "{:?} inks its darks", look.sky);
            assert!(!look.frames_members, "{:?} frames its members", look.sky);
        }
        // The ruins step their sunlight too (a shadow's edge in a few hard
        // bands) and ink nothing: daylight fills them. They frame their
        // view with the stone at your shoulders in shade, but only within
        // the cell you stand in, so a wall you face a cell or more off
        // keeps all its light, and with no limit on the light it shows:
        // where the sun reaches it, it is lit.
        let ruins = Look::RUINS.grade;
        assert!((2.0..=4.0).contains(&ruins.light.x), "{}", ruins.light.x);
        assert!(ruins.light.y > 0.0 && ruins.light.y < 1.0);
        assert_eq!(ruins.light.w, 0.0);
        assert_eq!(ruins.ink, Vec4::ZERO);
        assert!((0.3..1.0).contains(&ruins.tint.w), "{}", ruins.tint.w);
        assert!(
            0.0 < ruins.reach.x && ruins.reach.x < ruins.reach.y && ruins.reach.y < 1.7,
            "{:?}",
            ruins.reach
        );
        let mut others = vec![Look::DUNGEON];
        others.extend(
            Theme::ALL
                .into_iter()
                .filter(|&t| {
                    !matches!(
                        t,
                        Theme::Crypt
                            | Theme::Haunted
                            | Theme::Tombs
                            | Theme::Catacombs
                            | Theme::EmberDeep
                    )
                })
                .map(Look::stage),
        );
        let keep = Look::stage(Theme::FallenKeep).sky;
        for look in others {
            let g = look.grade;
            assert_eq!(g.light.xy(), Vec2::ZERO, "{:?} steps its light", look.sky);
            assert_eq!(g.ink.x, 0.0, "{:?} inks its darks", look.sky);
            if look.sky == keep {
                // The fallen keep's light stays smooth, as in the corridor
                // the owner holds up, but it frames its view: what stands
                // beside you is dark (its members no harder than its
                // walls).
                assert!(g.tint.w < 1.0, "the keep frames its view");
            } else {
                assert_eq!(g.light, Vec4::ZERO, "{:?} frames its view", look.sky);
                assert_eq!(g.tint.w, 1.0, "{:?} frames its view", look.sky);
            }
            assert!(!look.frames_members, "{:?} frames its members", look.sky);
        }
        // Distance drains less of the haunted halls' colour than of the
        // other stages', so their crimson holds at the end of a hall; and
        // of the Ember deep's, so the fire a passage ends on burns orange.
        for theme in Theme::ALL {
            let drained = Look::stage(theme).grade.params.z;
            if matches!(theme, Theme::Haunted | Theme::EmberDeep) {
                assert!(drained < 0.7 && drained > 0.2, "{drained}");
            } else {
                assert_eq!(drained, 0.7, "{theme:?}");
            }
        }
        // Creatures and loot are never framed dark or inked: what comes
        // right up to you is seen, in its own colours.
        for theme in [Theme::Crypt, Theme::Haunted, Theme::Tombs] {
            let actor = Look::stage(theme).graded_actor(StandardMaterial::default());
            let g = actor.extension.grade;
            assert_eq!((g.tint.w, g.light.z, g.light.w), (1.0, 0.0, 0.0));
            assert_eq!(g.ink, Vec4::ZERO);
        }
        // Members are framed harder where a place frames them so: the
        // crypt's. The haunted halls' and the tombs' are framed as their
        // walls are (the tombs' members are their walls' own sandstone).
        let look = Look::stage(Theme::Crypt);
        assert!(look.frames_members);
        assert!(!Look::stage(Theme::Haunted).frames_members);
        assert!(!Look::stage(Theme::Tombs).frames_members);
        let mut member = look.graded(StandardMaterial::default()).extension;
        let wall = member.frame();
        member.frame_harder();
        let hard = member.frame();
        assert!(hard.0 < wall.0 && hard.2 < wall.2 && hard.1 == 1.0);
        // (A place that frames nothing: the original dungeon.)
        let mut other = Look::DUNGEON.graded(StandardMaterial::default()).extension;
        let before = other.frame();
        other.frame_harder();
        assert_eq!(other.frame(), before);
        // The frame turns to the cold of the crypt's shade.
        assert!(crypt.light.z > 0.5 && crypt.light.z <= 1.0);
        assert!(crypt.shade.z > crypt.shade.x);
    }

    #[test]
    fn the_crypts_torch_is_hooded_narrower() {
        // Its cone lies inside the other stages', and it spills less: the
        // walls beside you are the candles' to light.
        let crypt = Look::stage(Theme::Crypt).hand_torch;
        let other = Look::stage(Theme::Tombs).hand_torch;
        let (cone, wide) = (crypt.cone.unwrap(), other.cone.unwrap());
        assert!(cone.0 < cone.1 && cone.1 < wide.1 && cone.0 < wide.0);
        assert!(crypt.spill.0 < other.spill.0);
        for theme in Theme::ALL {
            if theme != Theme::Crypt {
                assert_eq!(Look::stage(theme).hand_torch.cone, other.cone);
                assert_eq!(Look::stage(theme).hand_torch.spill, other.spill);
            }
        }
    }

    #[test]
    fn the_haunted_halls_bake_candlelight_the_tombs_catacombs_and_ember_deep_firelight_and_no_other()
     {
        // The light baked round the flames on the haunted halls' walls is
        // the candles' colour, round the tombs' fires the braziers', round
        // the catacombs' torches the torches', round the fallen keep's
        // torches left burning its lanterns'; no other look bakes any. The haunted halls' creatures take most of
        // the place's split tone, a little drained; every other place's
        // keep about a third of it and their own colours.
        let haunted = Look::stage(Theme::Haunted);
        let bake = haunted.grade.ink.yzw();
        let candle = crate::rig::CANDLE.to_linear();
        assert!((bake - Vec3::new(candle.red, candle.green, candle.blue)).length() < 1e-6);
        assert!(bake.x > bake.y && bake.y > bake.z, "warm: {bake:?}");
        assert_eq!(haunted.actor, HAUNTED_ACTOR);
        assert!(HAUNTED_ACTOR.0 > ACTOR.0 && HAUNTED_ACTOR.1 < 1.0);
        let tombs = Look::stage(Theme::Tombs);
        let fire = crate::rig::BRAZIER.to_linear();
        let bake = tombs.grade.ink.yzw();
        assert!((bake - Vec3::new(fire.red, fire.green, fire.blue)).length() < 1e-6);
        assert!(bake.x > bake.y && bake.y > bake.z, "warm: {bake:?}");
        let catacombs = Look::stage(Theme::Catacombs);
        let torch = catacombs.torch.to_linear();
        let bake = catacombs.grade.ink.yzw();
        assert!((bake - Vec3::new(torch.red, torch.green, torch.blue)).length() < 1e-6);
        assert!(bake.x > bake.y && bake.y > bake.z, "warm: {bake:?}");
        // The Ember deep's vents and torches bake the lava's orange.
        let ember = Look::stage(Theme::EmberDeep);
        let bake = ember.grade.ink.yzw();
        assert!(bake.x > bake.y && bake.y > bake.z, "hot: {bake:?}");
        // The fallen keep's torches left burning bake its lanterns' amber.
        let keep = Look::stage(Theme::FallenKeep);
        let candle = crate::rig::CANDLE.to_linear();
        let bake = keep.grade.ink.yzw();
        assert!((bake - Vec3::new(candle.red, candle.green, candle.blue)).length() < 1e-6);
        // Its creatures take most of its firelight, their colours a little
        // drained: a burning skeleton is no saturated cut-out on the rock.
        assert_eq!(ember.actor, EMBER_ACTOR);
        assert!(EMBER_ACTOR.0 > ACTOR.0 && EMBER_ACTOR.1 < 1.0);
        // The frame nearest the eye keeps the rock's own hue there: its
        // turn greyed the edges of the view into slabs of another place.
        assert_eq!(ember.grade.light.z, 0.0);
        assert!(ember.grade.tint.w < 1.0 && ember.grade.light.w > 0.0);
        for look in every_look() {
            if look.sky == haunted.sky {
                continue;
            }
            if look.sky == ember.sky {
                assert_eq!(look.actor, EMBER_ACTOR);
                continue;
            }
            assert_eq!(look.actor, ACTOR, "{:?}", look.sky);
            if [tombs.sky, catacombs.sky, keep.sky].contains(&look.sky) {
                continue;
            }
            assert_eq!(
                look.grade.ink.yzw(),
                Vec3::ZERO,
                "{:?} bakes light",
                look.sky
            );
        }
        let actor = haunted.graded_actor(StandardMaterial::default());
        let g = actor.extension.grade;
        assert!((g.surface.x - HAUNTED_ACTOR.1).abs() < 1e-6);
    }

    #[test]
    fn only_a_prop_keeps_a_fill() {
        // Walls, creatures and mist are lit as Bevy lights them (and, in
        // the dreams, by their open sky); a prop's card is floored by the
        // light on its own face, as asked.
        let base = StandardMaterial::default;
        for look in every_look() {
            let sky = Vec4::new(0.0, look.grade.fill.y, look.grade.fill.z, 0.0);
            assert_eq!(look.grade.fill, sky);
            assert_eq!(look.graded(base()).extension.grade.fill, sky);
            assert_eq!(look.graded_actor(base()).extension.grade.fill, sky);
            let prop = look.graded_prop(base(), 0.7, 1.0, 0.6).extension.grade;
            assert_eq!(prop.fill, sky + Vec4::new(0.7, 0.0, 0.0, 0.0));
            assert_eq!(
                look.graded_prop(base(), 0.0, 1.0, 0.6).extension.grade.fill,
                sky
            );
        }
    }

    /// Only the dream rooms stand open to a sky: no other place lets one
    /// light it, steps its haze, or rolls waves of light over its floors.
    #[test]
    fn only_the_dreams_are_open_to_a_sky() {
        let dreams = [Look::SANCTUM, Look::DREAM]
            .into_iter()
            .chain((0..crate::dream_pool::THEMES.len()).map(crate::dreamscape::theme_look));
        for look in dreams {
            assert!(look.grade.fill.y > 0.0 && look.grade.fill.z > 0.0);
            assert!(look.steps_haze());
            assert!(look.grade.reach.w > 0.0);
            assert!(matches!(look.fog, FogFalloff::Linear { .. }));
        }
        let mut others = vec![Look::DUNGEON, Look::RUINS];
        others.extend(Theme::ALL.iter().map(|&t| Look::stage(t)));
        for look in others {
            assert_eq!(look.grade.fill.yzw(), Vec3::ZERO, "{:?}", look.sky);
            assert!(!look.steps_haze(), "{:?}", look.sky);
            assert_eq!(look.grade.reach.w, 0.0, "{:?}", look.sky);
        }
    }

    #[test]
    fn a_prop_takes_the_whole_tone_of_its_place() {
        // The split tone at its full strength, as the stone round it takes
        // it; the share of its paint and the resistance to distance it is
        // given; nothing else of its own.
        let base = StandardMaterial::default;
        for look in every_look() {
            let stone = look.graded(base()).extension.grade;
            let prop = look.graded_prop(base(), 0.5, 0.75, 0.0).extension.grade;
            assert_eq!((prop.shade, prop.key), (stone.shade, stone.key));
            assert_eq!(prop.surface, stone.surface.with_x(0.75).with_w(0.0));
            assert_eq!(
                (prop.params, prop.tint, prop.air),
                (stone.params, stone.tint, stone.air)
            );
            // Light laid in steps, a frame and darks that fall to black
            // where the stone has them.
            assert_eq!(
                (prop.light, prop.ink, prop.reach),
                (stone.light, stone.ink, stone.reach)
            );
            let resisting = look.graded_prop(base(), 0.0, 1.0, look.resist());
            assert_eq!(resisting.extension.grade.surface.w, stone.surface.w);
        }
    }

    #[test]
    fn the_split_band_runs_forward() {
        // WGSL's smoothstep is undefined when its edges are reversed.
        for look in every_look() {
            let s = look.grade.surface;
            assert!(s.y < s.z, "{:?}: split band {s:?}", look.sky);
        }
    }

    #[test]
    fn only_the_stages_hood_the_hand_torch() {
        // The original dungeon, the ruins and the dreams hold a bare torch,
        // as they always have; every stage a hooded one, aimed ahead: its
        // cone runs forward, is narrower than a 4:3 view at full strength
        // (so the near walls are dimmer) and wider than it at its edge (so
        // nothing in view is cut off black), and it spills a little all
        // round, far less than it throws ahead.
        let half_view = (crate::view::FOV_DEGREES.to_radians() * 0.5).tan();
        let side = (half_view * 4.0 / 3.0).atan();
        for look in [Look::DUNGEON, Look::RUINS, Look::SANCTUM, Look::DREAM] {
            assert_eq!(look.hand_torch.cone, None);
            assert_eq!(look.hand_torch.spill, (0.0, 0.0));
        }
        for theme in 0..crate::dream_pool::THEMES.len() {
            assert_eq!(crate::dreamscape::theme_look(theme).hand_torch.cone, None);
        }
        for theme in Theme::ALL {
            let (inner, outer) = Look::stage(theme).hand_torch.cone.expect("hooded");
            assert!(0.0 < inner && inner < side, "{theme:?}: {inner}");
            assert!(
                side < outer && outer < std::f32::consts::FRAC_PI_2,
                "{theme:?}: {outer}"
            );
            let torch = Look::stage(theme).hand_torch;
            let (spill, reach) = torch.spill;
            assert!(spill > 0.0 && spill <= torch.lumens * 0.25, "{theme:?}");
            assert!(reach > 1.0 && reach < torch.range, "{theme:?}");
        }
    }

    /// A glow is light: down a long line it drains and dims no more than
    /// the brightest lit pixels do (the shader's resistance at full), so a
    /// lamp's glow far off keeps its colour instead of turning the haze's
    /// grey, and nearer than the grade's start it is untouched.
    #[test]
    fn light_keeps_its_colour_as_a_lit_pixel_does() {
        for theme in Theme::ALL {
            let look = Look::stage(theme);
            let base = StandardMaterial::default();
            let light = look.graded_light(base.clone()).extension.grade;
            let lit = look.graded(base).extension.grade;
            let keep = 1.0 - lit.surface.w;
            // At full distance, as the shader grades a pixel bright enough
            // to resist fully: td = keep.
            let drain = lit.params.z * keep;
            let dim = 1.0 + (lit.params.w - 1.0) * keep;
            assert!((light.params.z - drain).abs() < 1e-6, "{theme:?}");
            assert!((light.params.w - dim).abs() < 1e-6, "{theme:?}");
            assert_eq!(
                light.params.truncate().truncate(),
                lit.params.truncate().truncate()
            );
            assert!(light.params.z < lit.params.z && light.params.w > lit.params.w);
        }
    }

    #[test]
    fn one_places_camera_look_moves_steadily_into_anothers() {
        use zrpg_core::dungeon::Whereabouts;
        let stage = |t| Whereabouts {
            place: Place::Dungeon,
            theme: Some(t),
        };
        let mut places: Vec<Whereabouts> = Theme::ALL.iter().map(|&t| stage(t)).collect();
        places.push(Whereabouts {
            place: Place::Ruins,
            theme: None,
        });
        places.push(Whereabouts {
            place: Place::Dream(zrpg_core::dream::SANCTUM),
            theme: None,
        });
        places.push(Whereabouts {
            place: Place::Dream(1),
            theme: None,
        });
        let channels = |l: &CameraLook| -> Vec<f32> {
            let rgb = |c: LinearRgba| [c.red, c.green, c.blue];
            let mut v = vec![];
            v.extend(rgb(l.sky));
            v.extend(rgb(l.fog_color));
            v.extend(rgb(l.sun_glow));
            v.extend(rgb(l.ambient));
            v.push(l.ambient_brightness);
            v.push(l.sun_glow_exponent);
            match l.fog {
                FogFalloff::ExponentialSquared { density } => v.push(density),
                FogFalloff::Linear { start, end } => v.extend([start, end]),
                _ => {}
            }
            v
        };
        for &a in &places {
            for &b in &places {
                let (from, to) = (camera_look_at(a), camera_look_at(b));
                // The ends are the places' own.
                assert!(from.mix(&to, 0.0).same(&from), "{a:?} {b:?}");
                // Every part moves one way only, never past either end.
                let (lo, hi) = (channels(&from), channels(&to));
                if from.blends_with(&to) {
                    let end = channels(&from.mix(&to, 1.0));
                    assert!(
                        end.iter()
                            .zip(&hi)
                            .all(|(e, h)| (e - h).abs() <= 1e-5 * h.abs().max(1.0)),
                        "{a:?} to {b:?}"
                    );
                }
                let mut last = lo.clone();
                for i in 1..=20 {
                    let now = channels(&from.mix(&to, i as f32 / 20.0));
                    assert_eq!(now.len(), last.len(), "{a:?} to {b:?}");
                    for (j, ((n, l), (x, y))) in
                        now.iter().zip(&last).zip(lo.iter().zip(&hi)).enumerate()
                    {
                        let (up, slack) = (y >= x, 1e-5 * l.abs().max(1.0));
                        assert!(
                            if up { *n >= l - slack } else { *n <= l + slack },
                            "{a:?} to {b:?}: part {j} turned back at {i}"
                        );
                    }
                    last = now;
                }
                // Within a place, nothing moves.
                if a == b {
                    let mid = channels(&from.mix(&to, 0.5));
                    assert!(
                        mid.iter()
                            .zip(&lo)
                            .all(|(m, l)| (m - l).abs() <= 1e-5 * l.abs().max(1.0)),
                        "{a:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn haze_meets_the_sky() {
        for look in &every_look() {
            let sky = look.sky.to_linear();
            let fog = tonemap(look.fog_color().to_linear());
            for (a, b) in [
                (sky.red, fog.red),
                (sky.green, fog.green),
                (sky.blue, fog.blue),
            ] {
                assert!((a - b).abs() < 1e-4, "{:?}: {sky:?} vs {fog:?}", look.sky);
            }
        }
    }
}
