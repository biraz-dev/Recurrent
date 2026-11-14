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
//! tonemapping. Torch flames skip all of it, so they burn through.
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

/// The torch in your hand: how bright it burns and how far it reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandTorch {
    pub lumens: f32,
    pub range: f32,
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
        },
        ambient_color: crate::lighting::AMBIENT_COLOR,
        ambient_brightness: 30.0,
        view_distance: 9.0,
        eye_height: crate::view::EYE_HEIGHT,
        torch: crate::lighting::TORCH_COLOR,
        hand_torch: HandTorch {
            lumens: 6000.0,
            range: 4.5,
        },
        sun_glow: Color::NONE,
        sun_glow_exponent: 8.0,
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
        },
        // The sun stands about 51 degrees up, so a tight glow would never
        // show at eye level.
        sun_glow: Color::srgb(1.0, 0.85, 0.6),
        sun_glow_exponent: 6.0,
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
        },
        sun_glow: Color::NONE,
        sun_glow_exponent: 8.0,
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

    /// Each stage lights its kit its own way: a dark fill in a colour unlike
    /// its torches, a coloured haze it fades into, and a split tone (shade
    /// for what the light barely reaches, key for what it lights).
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
            // Lavender limestone: a cool lavender fill under candle-warm light.
            Theme::Crypt => Air {
                sky: [0.07, 0.085, 0.1],
                density: 0.17,
                ambient: [0.74, 0.74, 0.92],
                brightness: 22.0,
                torch: [1.0, 0.78, 0.5],
                shade: [0.88, 0.9, 1.25, 0.5],
                key: [1.15, 1.0, 0.82, 0.35],
                drain: [0.95, 0.92, 1.05],
            },
            // Teal rock and old bone: a deep teal haze under warm lanterns.
            Theme::Catacombs => Air {
                sky: [0.05, 0.09, 0.11],
                density: 0.15,
                ambient: [0.6, 0.8, 0.86],
                brightness: 20.0,
                torch: [1.0, 0.82, 0.58],
                shade: [0.8, 1.05, 1.15, 0.45],
                key: [1.15, 1.0, 0.8, 0.35],
                drain: [0.8, 1.0, 1.08],
            },
            // Ochre and gold: maroon-umber dark, brazier light.
            Theme::Tombs => Air {
                sky: [0.07, 0.035, 0.045],
                density: 0.2,
                ambient: [0.75, 0.7, 0.88],
                brightness: 18.0,
                torch: [1.0, 0.72, 0.42],
                shade: [0.95, 0.9, 1.18, 0.45],
                key: [1.1, 0.97, 0.78, 0.3],
                drain: [1.05, 0.95, 0.75],
            },
            // Basalt and lava: a violet fill over hot, low fires.
            Theme::EmberDeep => Air {
                sky: [0.06, 0.04, 0.07],
                density: 0.18,
                ambient: [0.62, 0.55, 0.88],
                brightness: 24.0,
                torch: [1.0, 0.55, 0.28],
                shade: [0.95, 0.85, 1.25, 0.5],
                key: [1.2, 0.92, 0.65, 0.4],
                drain: [1.1, 0.8, 0.7],
            },
            // Cold gothic halls: a blue fill; torches warmed from cyan so
            // the crimson damask doesn't turn grey.
            Theme::Haunted => Air {
                sky: [0.035, 0.04, 0.08],
                density: 0.22,
                ambient: [0.55, 0.62, 0.95],
                brightness: 22.0,
                torch: [0.75, 0.92, 1.0],
                shade: [0.85, 0.95, 1.3, 0.5],
                key: [1.0, 1.0, 1.08, 0.15],
                drain: [0.75, 0.9, 1.1],
            },
            // Slate and oak: a steel-blue fill, amber lanterns.
            Theme::FallenKeep => Air {
                sky: [0.04, 0.045, 0.06],
                density: 0.17,
                ambient: [0.62, 0.68, 0.86],
                brightness: 26.0,
                torch: [1.0, 0.75, 0.45],
                shade: [0.88, 0.95, 1.2, 0.45],
                key: [1.15, 0.98, 0.76, 0.35],
                drain: [0.85, 0.9, 1.0],
            },
        };
        let d = Look::DUNGEON;
        let srgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
        Look {
            sky: srgb(air.sky),
            // With a density of 0.15 or more, the haze lets under 4% through
            // at 12 units, so the far plane never shows.
            fog: FogFalloff::ExponentialSquared {
                density: air.density,
            },
            grade: DepthGradeUniform {
                params: Vec4::new(1.2, 8.5, 0.7, 0.6),
                tint: Vec3::from_array(air.drain).extend(1.0),
                shade: Vec4::from_array(air.shade),
                key: Vec4::from_array(air.key),
                ..d.grade
            },
            ambient_color: srgb(air.ambient),
            ambient_brightness: air.brightness,
            view_distance: 12.0,
            torch: srgb(air.torch),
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

    /// For creatures and loot: the split tone at about a third of its
    /// strength and colours as painted, so warm sprites stay warm against
    /// cooled walls.
    pub fn graded_actor(&self, base: StandardMaterial) -> GradedMaterial {
        let mut look = self.clone();
        look.grade.shade.w *= 0.35;
        look.grade.key.w *= 0.35;
        look.grade.surface.x = 1.0;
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
    /// rgb: tint of the drained colour.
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
        assert_eq!(DepthGradeUniform::min_size().get(), 96);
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
