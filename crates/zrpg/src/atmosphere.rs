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
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use zrpg_core::{Floor, Place, Theme};

use crate::view::PlayerCamera;
use crate::{Frame, Run};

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
/// The haunted halls' light in steps (`DepthGradeUniform::light`): this
/// many to each halving, and the share of each step dithered into the
/// next.
const HAUNTED_STEPS: Vec2 = Vec2::new(2.0, 0.4);
/// ...and their darks fall toward black (`DepthGradeUniform::ink`): a joint
/// in the cold fill goes to ink while the faces either side of it keep
/// about half their light, and what the moon or a candle lights keeps
/// nearly all of it, so the values run from black to near white.
const HAUNTED_INK: f32 = 0.004;
/// ...and what stands right beside you (a pilaster you pass, the jambs of
/// a doorway, the wall at your shoulder) is their dark near frame
/// (`depth_grade.wgsl`): it keeps this much of its light (x), turned this
/// far to the shade's indigo (y), and shows no more than a stone in
/// shadow does (z), however near the torch in your hand: a frame of stone
/// you look past, at the light in the middle of the view.
const HAUNTED_FRAME: Vec3 = Vec3::new(0.65, 0.45, 0.14);
/// ...and distance drains less of their colour than other places' (0.7).
const HAUNTED_DRAIN: f32 = 0.45;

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
    };

    /// Sunlit sandstone: the far court fades into a golden haze that glows
    /// toward the sun, and shadows are a cooler green, as in the kit's
    /// reference. No torch in daylight.
    pub const RUINS: Look = Look {
        sky: Color::srgb(0.8, 0.73, 0.56),
        fog: FogFalloff::ExponentialSquared { density: 0.035 },
        grade: DepthGradeUniform {
            params: Vec4::new(5.0, 22.0, 0.45, 0.9),
            tint: Vec4::new(1.06, 1.0, 0.86, 1.0),
            dream: Vec4::ZERO,
            surface: Vec4::new(1.0, 0.3, 1.5, 0.0),
            shade: NO_TINT,
            key: NO_TINT,
            air: Vec4::ZERO,
            light: Vec4::ZERO,
            ink: Vec4::ZERO,
        },
        // Daylight bounced from the sunlit court fills the roofed corridor:
        // there is no torch here, so the fill carries the shade.
        ambient_color: Color::srgb(0.66, 0.78, 0.74),
        ambient_brightness: 60.0,
        view_distance: 32.0,
        // The kit's proposed 1.5 m. It also keeps the eye well clear of the
        // walls' block-course ledges (at 1 m and 2 m), which would otherwise
        // show as a bright line on the horizon whenever a hit shakes you.
        eye_height: 1.5 * crate::ruins::SCALE,
        torch: crate::lighting::TORCH_COLOR,
        // A dim torch: enough to lift the roofed corridor beside you, not
        // to compete with the sun.
        hand_torch: HandTorch {
            lumens: 3000.0,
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
    };

    /// The Mindglass Sanctum: violet dusk indoors. Its crystals give most
    /// of the light; the haze deepens to violet-black, colours drain toward
    /// amethyst, and the eye is at the kit's tall-profile height (its
    /// doorways need 2.4 m; a dungeon's 2 m would not do).
    pub const SANCTUM: Look = Look {
        sky: Color::srgb(0.045, 0.03, 0.075),
        fog: FogFalloff::ExponentialSquared { density: 0.085 },
        grade: DepthGradeUniform {
            params: Vec4::new(3.0, 13.0, 0.5, 0.55),
            tint: Vec4::new(0.95, 0.82, 1.18, 1.0),
            dream: Vec4::ZERO,
            surface: SURFACE,
            shade: NO_TINT,
            key: NO_TINT,
            air: Vec4::ZERO,
            light: Vec4::ZERO,
            ink: Vec4::ZERO,
        },
        ambient_color: Color::srgb(0.72, 0.62, 0.98),
        ambient_brightness: 30.0,
        view_distance: 18.0,
        eye_height: 1.5 * crate::ruins::SCALE,
        // The hand torch burns a little cooler and smaller here.
        torch: Color::srgb(1.0, 0.86, 0.92),
        hand_torch: HandTorch {
            lumens: 4500.0,
            range: 3.2,
            held_at: HELD_RIGHT,
            cone: None,
            spill: (0.0, 0.0),
        },
        sun_glow: Color::NONE,
        sun_glow_exponent: 8.0,
        actor: ACTOR,
    };

    /// The patchwork dreams start from the sanctum's look, a little less
    /// dark; each room's own air is blended in as you walk
    /// (`dreamscape::thresholds`).
    pub const DREAM: Look = Look {
        ambient_brightness: 35.0,
        ..Look::SANCTUM
    };

    /// How a floor looks: the ruins, the sanctum, a patchwork dream, or a
    /// dungeon stage's own take on the dark.
    pub fn of(floor: &Floor) -> Look {
        match (floor.place, floor.stage) {
            (Place::Ruins, _) => Look::RUINS,
            (Place::Dream(0), _) => Look::SANCTUM,
            (Place::Dream(_), _) => Look::DREAM,
            (Place::Dungeon, Some(stage)) => Look::stage(stage.theme),
            (Place::Dungeon, None) => Look::DUNGEON,
        }
    }

    /// Each stage lights its kit its own way: a dark fill, a coloured haze it
    /// fades into, and a split tone (shade for what the light barely
    /// reaches, key for what it lights). The stone stages' fills are neutral
    /// or warm-dark and their shadows neutral to warm, leaning as each kit's
    /// own concept does; only the haunted halls are cool, since a cool fill
    /// cools every shadow. The cold comes from the rig's accents instead
    /// (`rig.rs`), a small share of the view. Fill levels are as before,
    /// but for the haunted halls', a little brighter and inked (their darks
    /// fall toward black, `HAUNTED_INK`). The haze is no thicker than it
    /// must be to hide the far plane, so a light at the end of a long line
    /// still lights its wall, not just its flame. In the damp stages (the
    /// haunted halls, the catacombs) it is a little paler than the unlit
    /// dark, so the far end of an unlit hall stands off from the ribs and
    /// pilasters before it (in the haunted halls, a moonlit air the far
    /// plane is seen through); in the dry ones the far plane is lost in a
    /// dark of another hue than the near shade.
    pub(crate) fn stage(theme: Theme) -> Look {
        struct Air {
            sky: [f32; 3],
            density: f32,
            ambient: [f32; 3],
            brightness: f32,
            torch: [f32; 3],
            shade: [f32; 4],
            key: [f32; 4],
            drain: [f32; 3],
        }
        let air = match theme {
            // Lavender limestone: a neutral fill (the kit's own shadows lean
            // only slightly blue) under candlelight; the torches burn the
            // candles' colour.
            Theme::Crypt => Air {
                sky: [0.07, 0.085, 0.1],
                density: 0.15,
                ambient: [0.8, 0.78, 0.76],
                brightness: 20.0,
                torch: [1.0, 0.72, 0.42],
                shade: [1.02, 1.0, 0.97, 0.4],
                key: [1.15, 1.0, 0.82, 0.35],
                drain: [0.97, 0.95, 1.0],
            },
            // Teal rock and old bone: a dim fill that leans green (what
            // light there is down here has come a long way through wet
            // rock), a teal haze a little paler than the dark so the far
            // end of a tunnel stands off from the ribs before it, warm
            // lanterns.
            Theme::Catacombs => Air {
                sky: [0.045, 0.1, 0.105],
                density: 0.16,
                ambient: [0.62, 0.8, 0.7],
                brightness: 19.0,
                torch: [1.0, 0.82, 0.58],
                shade: [1.02, 1.0, 0.97, 0.35],
                key: [1.15, 1.0, 0.8, 0.35],
                drain: [0.8, 1.0, 1.08],
            },
            // Ochre and gold: a maroon-umber fill and red-leaning shadows,
            // as the kit's concept has them; brazier light. The haze is
            // darker and cooler than the unlit stone, a deep violet, so
            // the far end of a passage parts from the brown walls near you.
            Theme::Tombs => Air {
                sky: [0.03, 0.02, 0.05],
                density: 0.16,
                ambient: [0.88, 0.7, 0.6],
                brightness: 21.0,
                torch: [1.0, 0.72, 0.42],
                shade: [1.15, 0.95, 0.85, 0.45],
                key: [1.1, 0.97, 0.78, 0.3],
                drain: [1.05, 0.95, 0.75],
            },
            // Basalt and lava: an ember-dark fill, near-neutral shadows
            // warmed a little, hot low fires.
            Theme::EmberDeep => Air {
                sky: [0.06, 0.04, 0.07],
                density: 0.15,
                ambient: [0.9, 0.62, 0.5],
                brightness: 19.0,
                torch: [1.0, 0.55, 0.28],
                shade: [1.08, 0.98, 0.9, 0.45],
                key: [1.2, 0.92, 0.65, 0.4],
                drain: [1.1, 0.8, 0.7],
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
            },
            // Slate and oak: a neutral, faintly warm fill (the kit's shadows
            // are near neutral), amber lanterns; the cold is the windows'.
            Theme::FallenKeep => Air {
                sky: [0.04, 0.045, 0.06],
                density: 0.15,
                ambient: [0.8, 0.76, 0.7],
                brightness: 20.0,
                torch: [1.0, 0.75, 0.45],
                shade: [1.05, 1.0, 0.94, 0.4],
                key: [1.15, 0.98, 0.76, 0.35],
                drain: [0.95, 0.94, 0.95],
            },
        };
        let d = Look::DUNGEON;
        let srgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
        // The torch in your hand, as (lumens, reach). The haunted halls'
        // rooms are wide and their fill dim: it throws a little further
        // there, enough to show the marble a few slabs ahead.
        let (lumens, range) = match theme {
            Theme::Haunted => (4200.0, 4.6),
            _ => (3000.0, 4.0),
        };
        // The haunted halls lay their light in steps (`depth_grade.wgsl`):
        // `HAUNTED_STEPS` to each halving, dithered where two meet, so a
        // moon pool on the marble is rings of silver, grey and indigo and a
        // candle's on the stone rings of cream and ochre, as a painter lays
        // them, never a smooth bloom.
        let (steps, ink, frame) = match theme {
            Theme::Haunted => (HAUNTED_STEPS, HAUNTED_INK, HAUNTED_FRAME),
            _ => (Vec2::ZERO, 0.0, Vec3::X),
        };
        // The light the haunted halls bake round the flames on their walls
        // (`depth::Shade`, in each vertex's alpha above 1) burns the
        // candles' colour; no other place bakes any.
        let baked = match theme {
            Theme::Haunted => {
                let c = crate::rig::CANDLE.to_linear();
                Vec3::new(c.red, c.green, c.blue)
            }
            _ => Vec3::ZERO,
        };
        // How much colour distance takes: in the haunted halls less, so
        // their one saturated colour, the crimson of a hanging at the far
        // end of a hall, is still red there and not a dull brown.
        let drained = match theme {
            Theme::Haunted => HAUNTED_DRAIN,
            _ => 0.7,
        };
        Look {
            sky: srgb(air.sky),
            // With a density of 0.15 or more, the haze lets under 4% through
            // at 12 units, so the far plane never shows.
            fog: FogFalloff::ExponentialSquared {
                density: air.density,
            },
            grade: DepthGradeUniform {
                params: Vec4::new(1.2, 8.5, drained, 0.6),
                tint: Vec3::from_array(air.drain).extend(frame.x),
                shade: Vec4::from_array(air.shade),
                key: Vec4::from_array(air.key),
                light: Vec4::new(steps.x, steps.y, frame.y, frame.z),
                ink: Vec4::new(ink, baked.x, baked.y, baked.z),
                ..d.grade
            },
            ambient_color: srgb(air.ambient),
            ambient_brightness: air.brightness,
            view_distance: 12.0,
            torch: srgb(air.torch),
            // Half the dungeon's torch, at the chest: a weak, low fill under
            // the stage's own lights (`rig.rs`). It is hooded: it shines
            // ahead, on the floor before you and whatever stands there, and
            // less on the walls beside you, which a bare torch made the
            // brightest thing in view: they get its spill, enough to show
            // their stone. The near walls are the dim frame a long view is
            // seen through, never a black one.
            hand_torch: HandTorch {
                lumens,
                range,
                held_at: HELD_AT_CHEST,
                cone: Some(HOOD),
                spill: HOOD_SPILL,
            },
            actor: match theme {
                Theme::Haunted => HAUNTED_ACTOR,
                _ => ACTOR,
            },
            ..d
        }
    }

    /// The haze colour that, once tonemapped, matches the sky (which is not
    /// tonemapped), so the far distance melts into it without a seam.
    pub fn fog_color(&self) -> Color {
        untonemapped(self.sky)
    }

    /// Set the colour distance drains toward.
    pub fn set_tint(&mut self, tint: Vec3) {
        self.grade.tint = tint.extend(1.0);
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
        look.graded(base)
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

pub struct AtmospherePlugin;

impl Plugin for AtmospherePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "depth_grade.wgsl");
        app.add_plugins(MaterialPlugin::<GradedMaterial>::default())
            .add_systems(Update, apply_look.in_set(Frame::Present));
    }
}

/// Dress the camera for the place the player is in, whenever that changes.
pub(crate) fn apply_look(
    run: Res<Run>,
    mut current: Local<Option<(Place, Option<Theme>)>>,
    mut cams: Query<
        (
            &mut Camera,
            &mut DistanceFog,
            &mut AmbientLight,
            &mut Projection,
        ),
        With<PlayerCamera>,
    >,
) {
    let place = (run.floor.place, run.floor.stage.map(|s| s.theme));
    if *current == Some(place) {
        return;
    }
    let look = Look::of(&run.floor);
    for (mut camera, mut fog, mut ambient, mut projection) in &mut cams {
        camera.clear_color = ClearColorConfig::Custom(look.sky);
        fog.color = look.fog_color();
        fog.falloff = look.fog.clone();
        fog.directional_light_color = look.sun_glow;
        fog.directional_light_exponent = look.sun_glow_exponent;
        ambient.color = look.ambient_color;
        ambient.brightness = look.ambient_brightness;
        if let Projection::Perspective(p) = projection.as_mut() {
            p.far = look.view_distance;
        }
        *current = Some(place);
    }
}

#[derive(Clone, Copy, Debug, Reflect, ShaderType)]
pub struct DepthGradeUniform {
    /// near, far, desaturation, brightness at far.
    params: Vec4,
    /// rgb: tint of the drained colour. w: how much of its light a wall or
    /// a ceiling right at the eye keeps (1: all of it, as everywhere but
    /// the haunted halls): what stands beside you is a dark frame round
    /// the view, and comes into the light over the first cell.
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
    /// (0: smooth, as everywhere but the haunted halls), y the share of
    /// each step that is dithered into the next. z: how far the dark frame
    /// nearest the eye (`tint.w`) turns to the shade's hue. w: the most
    /// light that frame shows (0: no limit).
    light: Vec4,
    /// The darks fall to black: x is the light (linear, as lit) about which
    /// they start to (0: they do not, as everywhere but the haunted halls);
    /// a surface lit `x` keeps half of it, one lit far more keeps nearly
    /// all. y, z, w: spare.
    ink: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct DepthGrade {
    #[uniform(100)]
    grade: DepthGradeUniform,
}

impl DepthGrade {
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
        // Nine rows of four floats: WebGL2 takes a uniform in whole rows.
        assert_eq!(DepthGradeUniform::min_size().get(), 144);
    }

    #[test]
    fn only_the_haunted_halls_step_their_light_and_frame_the_view() {
        // The light laid in steps, the darks that fall to black and the
        // dark frame nearest the eye are the haunted halls' here: every
        // other look leaves them alone, so it draws as it always did.
        let haunted = Look::stage(Theme::Haunted).grade;
        assert!(
            (1.0..=4.0).contains(&haunted.light.x),
            "{} steps",
            haunted.light.x
        );
        // Dithered over part of a step: flat bands between.
        assert!(haunted.light.y > 0.0 && haunted.light.y < 1.0);
        assert!(haunted.ink.x > 0.0 && haunted.ink.x < 0.02);
        // A dark frame, but with its stone still in it.
        assert!((0.3..1.0).contains(&haunted.tint.w), "{}", haunted.tint.w);
        assert!(haunted.light.w > 0.0);
        let mut others = vec![Look::DUNGEON, Look::RUINS, Look::SANCTUM, Look::DREAM];
        others.extend(
            Theme::ALL
                .into_iter()
                .filter(|&t| t != Theme::Haunted)
                .map(Look::stage),
        );
        others.extend((0..crate::dream_pool::THEMES.len()).map(crate::dreamscape::theme_look));
        for look in others {
            let g = look.grade;
            assert_eq!(g.light, Vec4::ZERO, "{:?} steps its light", look.sky);
            assert_eq!(g.ink, Vec4::ZERO, "{:?} inks its darks", look.sky);
            assert_eq!(g.tint.w, 1.0, "{:?} frames its view", look.sky);
        }
        // Distance drains less of the haunted halls' colour than of the
        // other stages', so their crimson holds at the end of a hall.
        for theme in Theme::ALL {
            let drained = Look::stage(theme).grade.params.z;
            if theme == Theme::Haunted {
                assert!(drained < 0.7 && drained > 0.2, "{drained}");
            } else {
                assert_eq!(drained, 0.7, "{theme:?}");
            }
        }
        // Creatures are never framed dark or inked: what comes right up to
        // you is seen, in its own colours.
        let actor = Look::stage(Theme::Haunted).graded_actor(StandardMaterial::default());
        let g = actor.extension.grade;
        assert_eq!((g.tint.w, g.light.z, g.light.w), (1.0, 0.0, 0.0));
        assert_eq!(g.ink, Vec4::ZERO);
    }

    #[test]
    fn only_the_haunted_halls_bake_candlelight_and_cool_their_creatures() {
        // The light baked round the flames on the haunted halls' walls is
        // the candles' colour; no other look bakes any. Their creatures
        // take most of the place's split tone, a little drained; every
        // other place's keep about a third of it and their own colours.
        let haunted = Look::stage(Theme::Haunted);
        let bake = haunted.grade.ink.yzw();
        let candle = crate::rig::CANDLE.to_linear();
        assert!((bake - Vec3::new(candle.red, candle.green, candle.blue)).length() < 1e-6);
        assert!(bake.x > bake.y && bake.y > bake.z, "warm: {bake:?}");
        assert_eq!(haunted.actor, HAUNTED_ACTOR);
        assert!(HAUNTED_ACTOR.0 > ACTOR.0 && HAUNTED_ACTOR.1 < 1.0);
        for look in every_look() {
            if look.sky == haunted.sky {
                continue;
            }
            assert_eq!(
                look.grade.ink.yzw(),
                Vec3::ZERO,
                "{:?} bakes light",
                look.sky
            );
            assert_eq!(look.actor, ACTOR, "{:?}", look.sky);
        }
        let actor = haunted.graded_actor(StandardMaterial::default());
        let g = actor.extension.grade;
        assert!((g.surface.x - HAUNTED_ACTOR.1).abs() < 1e-6);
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
