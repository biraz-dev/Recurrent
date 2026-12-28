//! Light. The player carries a torch, and every floor holds lights of its
//! own: a stage floor its light rig (`rig.rs`: candles, braziers, lanterns,
//! lava vents, moonlight, windows, ghost lights and crystals), the original
//! dungeon its wall torches. Fire flickers, lava, ghosts and crystals
//! breathe slowly, moon and sky hold steady. The classic surfaces have normal
//! and roughness maps, so as the light moves it rakes across block edges,
//! joints and carvings; the stages' painted kits carry their relief in the
//! paint itself (base colour only, as the kit contract asks) and differ only
//! in roughness, so grids of tiles catch the light more than rough rock.
//!
//! Everything else stays cheap: no shadow maps, a dozen lights a floor at
//! most, and a dim fill so unlit corners never go fully black. How bright
//! each light is follows the light model in `atmosphere.rs`; the torch in
//! your hand is set by the place's [`Look`]: bare (it shines all round) in
//! the original dungeon, the ruins and the dreams, hooded in the stages (a
//! wide cone aimed where you look and a little spill all round, so the
//! walls beside you are dimmer than what lies ahead, and frame the view).
//! Sources are brighter than
//! anything they light: flames, crystals and window glass are drawn several
//! times over their painted values, so their cores reach near-white once
//! tonemapped, and each wears a soft halo, an additive card that fades into
//! the haze with distance.

use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::light::cluster::GlobalClusterSettings;
use bevy::pbr::FogFalloff;
use bevy::prelude::*;

use crate::atmosphere::Look;
use crate::flame;
use crate::level::{self, QuadBuilder, cell_center, grid_dir, smoothstep};
use crate::rig::{self, Fixture, Kind, Mount};
use crate::textures::{self, env};
use crate::view::PlayerCamera;
use crate::{Frame, Run};

pub const TORCH_COLOR: Color = Color::srgb(1.0, 0.84, 0.64);
/// Cool shadows against warm torchlight.
pub const AMBIENT_COLOR: Color = Color::srgb(0.72, 0.78, 0.88);
const FLAME_SIZE: Vec2 = Vec2::new(0.13, rig::at::FLAME_HEIGHT);
/// Fire outshines whatever it lights: flames burn at this many times their
/// painted colour (linear), so their cores tonemap to near-white.
const FLAME_HDR: f32 = 6.0;
/// A crystal card's size (its picture is 16 x 24), and how far over its
/// colour it glows.
const CRYSTAL_SIZE: Vec2 = Vec2::new(rig::at::CRYSTAL_HEIGHT * 2.0 / 3.0, rig::at::CRYSTAL_HEIGHT);
const CRYSTAL_HDR: f32 = 3.0;
/// Window glass: the night sky, bright and cold.
const WINDOW_HDR: f32 = 3.5;
/// A lancet's leaded glass is drawn this many times over its picture.
const LANCET_HDR: f32 = 3.0;
/// A moonbeam's strength where it leaves its grate (it fades to nothing at
/// the floor)...
const SHAFT_STRENGTH: f32 = 0.4;
/// ...and how near you come before it fades out (from the first distance
/// to the second, across the ground from its axis): standing under a beam,
/// or beside it, it would veil the whole view.
const SHAFT_FADE: (f32, f32) = (0.75, 1.75);
/// A wall torch's halo: its radius, and how strongly halos glow in their
/// light's colour.
const TORCH_HALO_RADIUS: f32 = 0.16;
const HALO_STRENGTH: f32 = 0.5;
/// A window's halo hugs its glass; a ghost light's stays small, close to
/// its wall.
const WINDOW_HALO_RADIUS: f32 = 0.25;
const GHOST_HALO_RADIUS: f32 = 0.18;
/// A living fire's glow (`ZRPG_FLAME`): a soft core that hugs its flame
/// ([`fire_halo_image`]: this many pixels across, at most this strong, and
/// gone by this far out of its card's half width, so no rim of it is ever
/// seen and neither a wall nor the picture's edge cuts a shape out of it);
/// its size follows its fire's level this many times over, and it is this
/// many times as wide as the old glow was (its flame stands taller than it
/// did, and from across a room the glow is what is seen to breathe). The
/// light on the stone and in the air is the fire's glow; this is only its
/// heart. A glow belongs to a flame one can see: where its flame is off the
/// picture, or cut by its edge, it has none ([`in_frame`]: gone at the edge,
/// whole from this share of the half picture inside it), so no disc of
/// light is ever left at the frame with no fire in it.
const FIRE_HALO_PX: u32 = 48;
const FIRE_HALO_MOST: f32 = 0.6;
const FIRE_HALO_GONE: f32 = 0.82;
const HALO_PULSE: f32 = 2.0;
const FIRE_HALO_WIDER: f32 = 1.4;
const HALO_FRAME: f32 = 0.1;
/// A flame's half width and half height about its glow's middle, as shares
/// of its card's size (a torch's, at its tallest): what must stand in the
/// picture for its glow to be worn.
const FLAME_IN_FRAME: Vec2 = Vec2::new(0.45, 0.62);
/// A living fire on a wall hangs its light this much nearer the stone (of
/// `rig::at::TORCH_STANDOFF`'s quarter of a cell), so its pool on the wall
/// behind it is strongest by the flame; its reach draws in by as much, so
/// it lights nothing behind its wall that it did not.
const POOL_IN: f32 = 0.06;
/// A living fire lights what is round it: it throws this many times the
/// light it was planned with, and reaches this share as far, so the wall
/// behind and beside it, the floor under it and the vault over it take a
/// wash that falls away step by step over a cell and a half, and the room
/// beyond that is no brighter for it (at two thirds of its old reach it
/// gives what it gave, further out less). The light's own steps are the
/// stone's (`depth_grade.wgsl`): nothing is drawn for it and nothing is
/// walked for it that was not. A lantern's cone is left as planned. A torch
/// left burning with no light of its own has its light baked into the
/// stone round it, the last of these times as much ([`fire_bakes`]).
const FIRE_THROWS: f32 = 1.6;
const FIRE_REACHES: f32 = 0.85;
const FIRE_BAKES: f32 = 1.8;
/// A living flame's card follows its fire's level this many times over in
/// its height (a gutter is a low flame, a flare a tall one; never lower or
/// taller than these), and leans this far (radians) as it sways. A torch's
/// stands this tall against its picture ([`Flame::stands`]): taller than
/// painted, most of its sconce's handle and at its tallest about all of it
/// (`a_torch_flame_is_most_of_its_handle_and_never_much_over_it`): the
/// largest and brightest thing by its wall. A candle's, a lantern's and a
/// brazier's stand as painted.
const FLAME_STRETCH: f32 = 1.0;
const FLAME_STRETCHES: (f32, f32) = (0.78, 1.18);
const FLAME_LEAN: f32 = 0.11;
const TORCH_STANDS: f32 = 1.25;
/// A living flame is drawn from this many pictures in turn
/// ([`flame_pictures`], `flame::picture`).
const FLAME_PICTURES: u32 = 4;
/// A living fire's light follows its flame: it hangs this much higher (world
/// units for a whole level) as the flame stands taller, and this far to the
/// side the flame leans to at its furthest, so the pool on the stone shifts
/// with it (a little: the pool stays under its flame). And it tells the
/// stone how much it throws just now, for the light baked round it to
/// follow (`depth_grade.wgsl`, `FLAME_TOLD`): its `radius`, which the
/// engine reads only for the width of a highlight, is the first of these
/// when it throws what was planned (`flame::thrown` of 1), and the second
/// more for each whole time over. Every other light keeps `LIGHT_RADIUS`,
/// under any of those, which tells nothing; a telling light's highlights
/// are a hair wider than they were, never tighter.
const LIGHT_LIFTS: f32 = 0.3;
const LIGHT_LEANS: f32 = 0.02;
const FLAME_TOLD: (f32, f32) = (0.056, 0.004);
const LIGHT_RADIUS: f32 = 0.05;
/// Sparks: a torch throws this many (each one in the air a quarter of the
/// time or so), a brazier this many; each a square this size (about a
/// pixel of the picture from a cell and a half off), this colour (linear,
/// over the flame's orange).
const TORCH_EMBERS: u32 = 2;
const BRAZIER_EMBERS: u32 = 3;
const EMBER_SIZE: f32 = 0.016;
const EMBER_COLOR: LinearRgba = LinearRgba::new(1.7, 0.62, 0.18, 1.0);
/// The halo texture's size, in pixels.
const HALO_PX: u32 = 32;
const STEPPED_PX: u32 = 20;
const STEPPED_RINGS: u32 = 4;
/// A hooded hand torch (`HandTorch::cone`) is aimed this far below where
/// you look (radians): level, so a wall you face is lit as evenly above
/// your eye as below it.
const HOOD_DIP: f32 = 0.0;
/// A sconce's candle flames, a cluster of three: the outer two this size
/// against a torch's and the next (the taller one in the middle, the one
/// burnt low), either side of the middle of its cup by this much (their
/// feet on its rim), the low one sunk this far into it.
const CANDLE_FLAME: f32 = 0.5;
const CANDLE_TALL: f32 = 0.62;
const CANDLE_LOW: f32 = 0.42;
const CANDLES_APART: f32 = 0.026;
const CANDLE_SUNK: f32 = 0.012;
/// A candelabrum's flames (left, middle, right): each this size against a
/// torch's and dancing at this pace against fire's; and its glow this wide.
const CANDELABRUM_FLAMES: [(f32, f32); 3] = [(0.62, 1.15), (0.72, 1.0), (0.52, 1.4)];
const CANDELABRUM_HALO: f32 = 0.2;

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (load_assets, cluster_on_the_cpu))
            .add_systems(PostStartup, light_hand_torch)
            .add_systems(
                Update,
                (
                    flicker,
                    (animate_flames, fade_shafts, breathe).after(crate::beyond::Posed),
                )
                    .in_set(Frame::Present),
            );
    }
}

/// Lights are sorted into the view's clusters on the CPU everywhere, as the
/// web and Android builds always do. Bevy's GPU clustering (desktop only)
/// drops a light whose reach ends just short of the camera: two cells from
/// a lamp its pool was gone, three cells off it was back (seen on llvmpipe;
/// the same views clustered on the CPU are lit). A dozen lights a floor
/// cost the CPU nothing.
fn cluster_on_the_cpu(settings: Option<ResMut<GlobalClusterSettings>>) {
    if let Some(mut settings) = settings {
        settings.gpu_clustering = None;
    }
}

/// Shared meshes, pictures and materials for flames, crystals and halos.
#[derive(Resource, Clone)]
pub struct TorchAssets {
    flame_mesh: Handle<Mesh>,
    /// A living flame's pictures, one card each (`ZRPG_FLAME`): as painted
    /// in turn, then each turned about ([`flame_pictures`]). Empty with the
    /// old flicker.
    flame_cards: Vec<Handle<Mesh>>,
    /// The flame as painted, and repainted in its cold ramp.
    flame_images: Flames,
    /// Plain torches' flames, in the place's torch colour.
    flame_material: Handle<StandardMaterial>,
    crystal_mesh: Handle<Mesh>,
    crystal_image: Handle<Image>,
    /// A unit card, scaled to each halo's size.
    halo_mesh: Handle<Mesh>,
    halo_image: Handle<Image>,
    /// The glow of a cluster of candles: the same falloff laid in a few
    /// flat rings that meet in a dither, as painted.
    halo_stepped: Handle<Image>,
    /// A living fire's glow: a soft core that hugs its flame
    /// ([`fire_halo_image`]).
    fire_halo: Handle<Image>,
    /// A spark's square, glowing.
    ember: Handle<StandardMaterial>,
    /// Plain torches' halo, in the place's torch colour.
    torch_halo: Handle<StandardMaterial>,
    /// The same two in the colour of the place seen through the arch
    /// (`beyond.rs`), so its torches burn its own colour before you cross
    /// ([`TorchAssets::beyond`]).
    beyond_flame: Handle<StandardMaterial>,
    beyond_halo: Handle<StandardMaterial>,
    /// A moonbeam's crossed cards ([`shaft_mesh`]) and the picture across
    /// any shaft of light.
    moonbeam_mesh: Handle<Mesh>,
    beam_image: Handle<Image>,
}

impl TorchAssets {
    /// These assets as the next area seen through the arch is built with:
    /// its plain torches burn in materials of their own, kept in its
    /// place's colour, not in this place's.
    pub(crate) fn beyond(&self) -> TorchAssets {
        TorchAssets {
            flame_material: self.beyond_flame.clone(),
            torch_halo: self.beyond_halo.clone(),
            ..self.clone()
        }
    }
}

/// Make `flame` and `halo` burn `color` (if they do not already).
fn recolour_torches(
    materials: &mut Assets<StandardMaterial>,
    assets: &TorchAssets,
    (flame, halo): (&Handle<StandardMaterial>, &Handle<StandardMaterial>),
    color: Color,
) {
    let glow = halo_material(&assets.halo_image, color).base_color;
    if materials.get(halo).is_some_and(|m| m.base_color != glow)
        && let Some(mut m) = materials.get_mut(halo)
    {
        m.base_color = glow;
    }
    let (fire, image) = (flame_color(color), assets.flame_images.of(color));
    if materials
        .get(flame)
        .is_some_and(|m| m.base_color != fire || m.base_color_texture.as_ref() != Some(image))
        && let Some(mut m) = materials.get_mut(flame)
    {
        m.base_color = fire;
        m.base_color_texture = Some(image.clone());
    }
}

/// The torch in your hand (a child of the camera).
#[derive(Component)]
pub struct HandTorchLight;

/// A soft glow around a light: it turns to the camera, moves with its light
/// and fades into the haze with distance. Round a light that stands out
/// from its wall it never cuts into the stone ([`clear_of_walls`]); on a
/// window or a crystal it stays put ([`halo_clears_its_walls`]).
#[derive(Component)]
pub struct Halo {
    at: Vec3,
    radius: f32,
    phase: f32,
    motion: Motion,
    walls: Walls,
    /// The fire it glows round, if it is one's: it swells and sinks with
    /// it (`ZRPG_FLAME`).
    fire: Option<flame::Source>,
}

/// The walls beside a halo (none, its wall, or a corner's two): each as
/// the normal out of it into the room, and how far the halo's centre is
/// from it.
type Walls = [Option<(Vec3, f32)>; 2];

/// How bright the torch in your hand burns right now, around 1.0; the
/// sword in the HUD flickers with it.
pub fn hand_torch_flicker(t: f32) -> f32 {
    if flame::living() {
        flame::Source::hand().level(t)
    } else {
        old_flicker(0.0, t)
    }
}

/// The old flicker of the light at `phase`: a few out-of-step sines.
/// What every fire did before the living flame, and still does with
/// `ZRPG_FLAME=0`.
fn old_flicker(phase: f32, t: f32) -> f32 {
    let p = phase;
    1.0 + 0.07 * (t * 7.3 + p).sin()
        + 0.05 * (t * 13.1 + p * 1.7).sin()
        + 0.03 * (t * 23.9 + p * 2.9).sin()
}

/// The fire a kind of fixture burns as, if it is one.
fn voice_of(kind: Kind) -> Option<flame::Voice> {
    match kind {
        Kind::WallTorch => Some(flame::Voice::Torch),
        Kind::Candles | Kind::CandleLedge | Kind::Candelabrum | Kind::CandleRing => {
            Some(flame::Voice::Candles)
        }
        Kind::Brazier => Some(flame::Voice::Brazier),
        Kind::CeilingLantern => Some(flame::Voice::Lantern),
        _ => None,
    }
}

/// Wobbles a light's intensity (and a flame's height) around `base`.
#[derive(Component)]
struct Flicker {
    base: f32,
    phase: f32,
    /// Burn in the place's torch colour, kept in step as you move between
    /// places: the hand torch and plain wall torches. A rig's motif lights
    /// keep their own colours.
    recolour: bool,
    /// The living flame it burns as (`ZRPG_FLAME`), where its light hangs
    /// (it wanders a hair about there) and the colour it was given (its
    /// own wanders about that with its brightness).
    fire: flame::Source,
    home: Vec3,
    own: Color,
}

impl Flicker {
    /// How bright it burns at `t`, around 1: as a living flame, or the old
    /// flicker.
    fn factor(&self, t: f32) -> f32 {
        if flame::living() {
            self.fire.level(t)
        } else {
            old_flicker(self.phase, t)
        }
    }

    /// The colour a living flame of `base` burns at `level`: deeper when
    /// it is low, paler as it flares.
    fn tint(&self, base: Color, level: f32) -> Color {
        let warmth = self.fire.voice.temperament().warmth;
        Color::LinearRgba(flame::tint(base.to_linear(), warmth, level))
    }
}

/// A slow swell and fade: lava, ghost lights, crystals and the dreams'
/// lights.
#[derive(Component, Clone, Copy)]
pub(crate) struct Breath {
    pub lumens: f32,
    pub phase: f32,
    /// Breaths a second, and how far the light swells either way.
    pub hz: f32,
    pub depth: f32,
}

impl Breath {
    fn factor(&self, t: f32) -> f32 {
        1.0 + self.depth * (t * self.hz * std::f32::consts::TAU + self.phase).sin()
    }
}

/// How a halo moves: with its fire, with a slow breath, or not at all.
#[derive(Clone, Copy)]
pub(crate) enum Motion {
    Flicker,
    Breath(Breath),
    Steady,
}

/// The light from beyond an arch: it never flickers as fire does, but
/// swells and ebbs, a few percent, once in eight seconds, in step and the
/// same in every place (its arch light and its glimpse alike): (breaths a
/// second, depth).
pub(crate) const THRESHOLD_BREATH: (f32, f32) = (0.125, 0.04);

/// The threshold's breath: one rhythm, in step, everywhere.
pub(crate) fn threshold_breath() -> Breath {
    Breath {
        lumens: 1.0,
        phase: 0.0,
        hz: THRESHOLD_BREATH.0,
        depth: THRESHOLD_BREATH.1,
    }
}

/// The glimpse through an arch breathes with its light
/// ([`THRESHOLD_BREATH`]). It stands at `at` (its middle), and shows
/// `near.1` of its painted light from `near.0` off and nearer, `far.1` of
/// it from `far.0` off and further, easing between (`level.rs`: so it is
/// seen as light as the passage round it from its arch's cell and from
/// down its line alike).
#[derive(Component)]
pub(crate) struct ThresholdCard {
    pub(crate) at: Vec3,
    pub(crate) near: (f32, f32),
    pub(crate) far: (f32, f32),
}

impl ThresholdCard {
    /// The share of its painted light it shows from `d` off.
    pub(crate) fn shows(&self, d: f32) -> f32 {
        let t = ((d - self.near.0) / (self.far.0 - self.near.0).max(1e-3)).clamp(0.0, 1.0);
        self.near.1 + (self.far.1 - self.near.1) * t * t * (3.0 - 2.0 * t)
    }
}

/// How a breathing kind of fixture breathes: (breaths a second, depth).
fn breath_of(kind: Kind) -> (f32, f32) {
    match kind {
        Kind::Arch => THRESHOLD_BREATH,
        // A slow pulse.
        Kind::LavaVent => (0.12, 0.3),
        Kind::GhostLight => (0.23, 0.25),
        _ => (0.17, 0.12),
    }
}

/// A flame card: it turns to face you and dances, from its foot, which
/// stays where it rests (a sconce's cup, a brazier's coals).
#[derive(Component)]
pub struct Flame {
    /// Where its picture's foot rests (`rig::at::FLAME_BASE` below its
    /// middle, at its size).
    foot: Vec3,
    phase: f32,
    /// Its size against a torch's flame.
    size: f32,
    /// How fast it dances against fire (a ghost light wavers slowly).
    pace: f32,
    /// Whether it crackles (only fire does, and only one flame of a pair).
    crackles: bool,
    /// The fire it burns as, and which flame of it this is (its own seed;
    /// the fire's own for the one that is in step with its light): none
    /// for what is no fire (a ghost light).
    fire: Option<(flame::Source, u32)>,
    /// How tall its living flame stands against its picture (a torch's
    /// `TORCH_STANDS`, any other as painted).
    stands: f32,
}

/// A spark of a fire: it rises from the flame's `tip` and cools
/// (`flame::ember`).
#[derive(Component)]
struct Ember {
    tip: Vec3,
    seed: u32,
    k: u32,
}

impl Flame {
    pub fn crackles(&self) -> bool {
        self.crackles
    }
}

/// A card that turns to face you and holds still: a crystal.
#[derive(Component)]
struct Card;

/// A shaft of light through the air (a moonbeam under a grate, the sun
/// through a gap): in `color`, at `strength` where it comes in, fading out
/// as you come near it, from the second distance of `fade` to the first,
/// across the ground from its axis: standing in a beam, or beside it, it
/// would veil the whole view.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Shaft {
    pub color: Color,
    pub strength: f32,
    pub fade: (f32, f32),
    /// Across the ground, from its foot (where the entity is) to under its
    /// top: nothing, for a beam that falls straight down.
    lean: Vec2,
}

impl Shaft {
    /// Its material's colour, `k` of the way to its full strength.
    fn color_at(&self, k: f32) -> Color {
        let c = self.color.to_linear() * (self.strength * k);
        Color::LinearRgba(c.with_alpha(1.0))
    }

    /// How much of it is left (0 to 1, in sixteenths, so its material
    /// changes only now and then as you walk) for an eye this far off its
    /// foot, across the ground.
    fn left(&self, eye: Vec2) -> f32 {
        // How far from its axis: the nearest point of the line from its
        // foot to under its top.
        let along = if self.lean == Vec2::ZERO {
            0.0
        } else {
            (eye.dot(self.lean) / self.lean.length_squared()).clamp(0.0, 1.0)
        };
        let d = eye.distance(self.lean * along);
        (smoothstep(self.fade.0, self.fade.1, d) * 16.0).round() / 16.0
    }
}

/// A shaft of light to spawn: from `top`, where it comes in at this width
/// and at full strength, to `bottom`, where it is this wide and has faded
/// to nothing. Slanted, if `top` is not right over `bottom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftSpec {
    pub top: Vec3,
    pub bottom: Vec3,
    pub width_top: f32,
    pub width_bottom: f32,
    pub color: Color,
    pub strength: f32,
    pub fade: (f32, f32),
}

impl ShaftSpec {
    /// The beam that falls from a moon grate to the floor at `at`: as wide
    /// as its grate at the top, widening toward the floor.
    fn moonbeam(at: Vec3) -> ShaftSpec {
        ShaftSpec {
            top: at + Vec3::Y * (level::WALL_HEIGHT - level::DECAL_OFFSET * 2.0),
            bottom: at,
            width_top: rig::at::GRATE_SIZE,
            width_bottom: level::SHAFT_FOOT,
            color: rig::MOON,
            strength: SHAFT_STRENGTH,
            fade: SHAFT_FADE,
        }
    }
}

pub(crate) fn load_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let halo_image = images.add(halo_image());
    let halo_stepped = images.add(stepped_halo_image());
    let fire_halo = images.add(fire_halo_image());
    // Plain torches' glow: a soft core where fires live (`ZRPG_FLAME`).
    let torch_glow = if flame::living() {
        &fire_halo
    } else {
        &halo_image
    };
    let torch_halo = materials.add(halo_material(torch_glow, TORCH_COLOR));
    // A living flame is drawn from a strip of pictures, a card for each
    // (the first is the flame as painted, for what is no fire).
    let living = flame::living();
    let strip = |image: Image, heat: &[[u8; 3]; 4], first_as_painted: bool| {
        if living {
            flame_pictures(&image, heat, first_as_painted)
        } else {
            image
        }
    };
    let flame_images = Flames {
        warm: images.add(strip(textures::embedded(env::FLAME), &FLAME_HEAT, false)),
        // What is no fire and burns cold (a ghost light) shows the first.
        cold: images.add(strip(cold_flame_image(), &COLD_HEAT, true)),
    };
    let flame_cards: Vec<Handle<Mesh>> = if living {
        (0..2 * FLAME_PICTURES)
            .map(|i| meshes.add(flame_card(i % FLAME_PICTURES, i >= FLAME_PICTURES)))
            .collect()
    } else {
        Vec::new()
    };
    let beyond_flame = materials.add(flame_material(&flame_images, TORCH_COLOR));
    let flame_material = materials.add(flame_material(&flame_images, TORCH_COLOR));
    let beyond_halo = materials.add(halo_material(torch_glow, TORCH_COLOR));
    let ember = materials.add(StandardMaterial {
        base_color: Color::LinearRgba(EMBER_COLOR),
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(TorchAssets {
        fire_halo,
        ember,
        beyond_flame,
        beyond_halo,
        halo_mesh: meshes.add(Rectangle::new(1.0, 1.0)),
        halo_image,
        halo_stepped,
        torch_halo,
        flame_mesh: match flame_cards.first() {
            Some(first) => first.clone(),
            None => meshes.add(Rectangle::new(FLAME_SIZE.x, FLAME_SIZE.y)),
        },
        flame_cards,
        flame_images,
        flame_material,
        crystal_mesh: meshes.add(Rectangle::new(CRYSTAL_SIZE.x, CRYSTAL_SIZE.y)),
        crystal_image: images.add(crystal_image()),
        moonbeam_mesh: meshes.add(shaft_mesh(&ShaftSpec::moonbeam(Vec3::ZERO))),
        beam_image: images.add(beam_image()),
    });
}

/// The flame picture, warm as painted (white core, orange body, red tips)
/// and repainted for cold fires ([`cold_flame_image`]).
#[derive(Clone)]
struct Flames {
    warm: Handle<Image>,
    cold: Handle<Image>,
}

impl Flames {
    /// The picture a fire burning `color` is drawn from.
    fn of(&self, color: Color) -> &Handle<Image> {
        if is_cold(color) {
            &self.cold
        } else {
            &self.warm
        }
    }
}

/// A cold fire (a ghost light, a torch in the moonlit halls) burns bluer
/// than it does red. Tinting the warm flame toward its colour only muddies
/// its red tips, so it has a ramp of its own ([`COLD_RAMP`]).
fn is_cold(color: Color) -> bool {
    let c = color.to_linear();
    c.blue > c.red
}

/// A cold flame's colours, keyed on the flame picture's values, from its
/// tips to its core: deep blue, cyan, and a cold white.
const COLD_RAMP: [[u8; 3]; 3] = [[40, 70, 200], [110, 210, 255], [235, 250, 255]];
/// The fire the cold ramp shows as painted, as `TORCH_COLOR` is the warm
/// picture's: other cold fires are tinted by how far they are from it.
const COLD_FIRE: Color = Color::srgb(0.55, 0.85, 1.0);

/// The flame picture repainted in `COLD_RAMP`: each of its colours, ranked
/// by brightness from the tips to the core, takes the ramp's colour at
/// that rank, so it keeps its shape and its hot core.
fn cold_flame_image() -> Image {
    let mut image = textures::embedded(env::FLAME);
    let data = image.data.as_mut().expect("decoded image has data");
    let luma = |p: &[u8]| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
    let mut painted: Vec<[u8; 3]> = data
        .chunks_exact(4)
        .filter(|p| p[3] > 0)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    painted.sort_by(|a, b| luma(a).total_cmp(&luma(b)));
    painted.dedup();
    let last = painted.len().saturating_sub(1).max(1) as f32;
    let lin = |c: u8| (c as f32 / 255.0).powf(2.2);
    let ramp = |t: f32| -> [u8; 3] {
        let (i, f) = if t < 0.5 {
            (0, t * 2.0)
        } else {
            (1, t * 2.0 - 1.0)
        };
        let (a, b) = (COLD_RAMP[i], COLD_RAMP[i + 1]);
        core::array::from_fn(|k| {
            let c = lin(a[k]) + (lin(b[k]) - lin(a[k])) * f;
            (c.powf(1.0 / 2.2) * 255.0).round() as u8
        })
    };
    for p in data.chunks_exact_mut(4).filter(|p| p[3] > 0) {
        let rank = painted.iter().position(|c| c == &p[..3]).unwrap_or(0);
        p[..3].copy_from_slice(&ramp(rank as f32 / last));
    }
    image
}

/// A living flame's pictures, side by side (`FLAME_PICTURES` of them, each
/// as large as `painted`, whose shape they keep): in each the flame licks
/// another way (its rows lean, the tip furthest, a wave that runs round
/// once over the pictures; the first stands straight), and its outline is
/// ragged: some pixels of its edge are gone, more toward the tip, and a
/// few specks stand off its upper half. It is painted by its `heat`, from
/// its outline in: a body, two paler layers and a heart, each as deep in
/// the flame as `FLAME_LAYERS` says, and the higher up the cooler
/// (`FLAME_COOLS`), so its heart burns low in its middle, down to its cup,
/// and its tip is all body. No pixel of it is darker than its body: it has
/// no contour. Its lowest rows stay whole: it sits on its cup. With
/// `first_as_painted` its first picture is `painted` itself (what is no
/// fire shows that one, and keeps it: a ghost light).
fn flame_pictures(painted: &Image, heat: &[[u8; 3]; 4], first_as_painted: bool) -> Image {
    let (w, h) = (painted.width() as i32, painted.height() as i32);
    let data = painted.data.as_ref().expect("decoded image has data");
    let at = |x: i32, y: i32| -> Option<[u8; 3]> {
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        let i = ((y * w + x) * 4) as usize;
        (data[i + 3] > 127).then(|| [data[i], data[i + 1], data[i + 2]])
    };
    // The rows the flame is painted in: its tip and its foot.
    let rows: Vec<i32> = (0..h)
        .filter(|&y| (0..w).any(|x| at(x, y).is_some()))
        .collect();
    let (tip, foot) = (
        rows.first().copied().unwrap_or(0),
        rows.last().copied().unwrap_or(h - 1),
    );
    let tall = (foot - tip).max(1) as f32;
    let chance = |x: i32, y: i32, k: u32| {
        let h = zrpg_core::rng::mix64(((k as u64) << 40) | ((y as u64) << 20) | x as u64);
        (h >> 40) as f32 / 16_777_216.0
    };
    let n = FLAME_PICTURES as i32;
    let mut out = vec![0u8; (w * n * h * 4) as usize];
    for k in 0..n {
        // How far each row leans in this picture: none at the foot, the
        // most at the tip.
        let leans: Vec<i32> = (0..h)
            .map(|y| {
                if k == 0 {
                    return 0;
                }
                let up = ((foot - y) as f32 / tall).clamp(0.0, 1.0);
                let wave = (std::f32::consts::TAU * k as f32 / n as f32 + up * 2.6).sin();
                (FLAME_LICKS * up.powf(1.4) * wave).round() as i32
            })
            .collect();
        // Where the flame is in this picture. Under its foot is the cup it
        // comes out of: no outside, so its heart reaches its foot.
        let body = |x: i32, y: i32| -> bool {
            if y < 0 {
                false
            } else if y > foot {
                at(x, foot).is_some()
            } else {
                at(x - leans[y as usize], y).is_some()
            }
        };
        // How deep in the flame a pixel is: how far the nearest place
        // outside it, in pixels.
        let deep = |x: i32, y: i32| -> f32 {
            let mut least = f32::MAX;
            for dy in -FLAME_DEEP..=FLAME_DEEP {
                for dx in -FLAME_DEEP..=FLAME_DEEP {
                    if !body(x + dx, y + dy) {
                        least = least.min(((dx * dx + dy * dy) as f32).sqrt());
                    }
                }
            }
            least
        };
        for y in 0..h {
            for x in 0..w {
                let pixel = if k == 0 && first_as_painted {
                    at(x, y)
                } else {
                    let ragged = k > 0 && y <= foot - FLAME_SITS;
                    let high = (foot - y) as f32 / tall;
                    let roll = chance(x, y, k as u32);
                    if y <= foot && body(x, y) {
                        let d = deep(x, y);
                        // Its edge breaks up (more so toward the tip).
                        if ragged && d <= 1.0 && roll < FLAME_GAPS * high {
                            None
                        } else {
                            let heat_here = d - 1.0 - FLAME_COOLS * high;
                            let layer = FLAME_LAYERS.iter().filter(|&&t| heat_here >= t).count();
                            Some(heat[layer])
                        }
                    } else {
                        // A speck of its body stands off its upper half.
                        let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .iter()
                            .any(|&(dx, dy)| y + dy <= foot && body(x + dx, y + dy));
                        (ragged && beside && high > 0.45 && roll < FLAME_SPECKS).then_some(heat[0])
                    }
                };
                if let Some(c) = pixel {
                    let i = ((y * w * n + k * w + x) * 4) as usize;
                    out[i..i + 3].copy_from_slice(&c);
                    out[i + 3] = 255;
                }
            }
        }
    }
    let mut image = rgba_image((w * n) as u32, h as u32, out);
    image.sampler = painted.sampler.clone();
    image
}

/// A living flame's colours from its outline in to its heart (sRGB, before
/// it is drawn hot, `FLAME_HDR`): an orange body, the painting's own amber,
/// a yellow, and the painting's near-white core. Drawn, they are a bright
/// orange, two yellows and a white with a little yellow in it; none is
/// red, and none darker than the body.
const FLAME_HEAT: [[u8; 3]; 4] = [
    [240, 112, 30],
    [255, 170, 60],
    [255, 216, 120],
    [255, 246, 200],
];
/// The same for a cold fire: `COLD_RAMP`'s three and one between its last
/// two.
const COLD_HEAT: [[u8; 3]; 4] = [COLD_RAMP[0], COLD_RAMP[1], [180, 232, 255], COLD_RAMP[2]];
/// A flame's paler layers and its heart begin this deep in it (pixels past
/// its outermost, at its foot), and a whole flame's height further up each
/// begins this many pixels deeper; depth is looked for this far round.
const FLAME_LAYERS: [f32; 3] = [0.6, 1.3, 2.1];
const FLAME_COOLS: f32 = 2.4;
const FLAME_DEEP: i32 = 4;
/// This share of a flame's edge is gone at the tip (none at the foot); a
/// speck stands off this share of the places beside its upper half; its
/// tip leans this many pixels at the most; and its lowest rows, this many,
/// stay whole.
const FLAME_GAPS: f32 = 0.5;
const FLAME_SPECKS: f32 = 0.1;
const FLAME_LICKS: f32 = 1.7;
const FLAME_SITS: i32 = 3;

/// The card a living flame's picture `k` is drawn on: the flame's own
/// card, showing that one picture of the strip (`turned`: about its own
/// middle, left for right).
fn flame_card(k: u32, turned: bool) -> Mesh {
    let n = FLAME_PICTURES as f32;
    let mut mesh = Mesh::from(Rectangle::new(FLAME_SIZE.x, FLAME_SIZE.y));
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        for uv in uvs.iter_mut() {
            let u = if turned { 1.0 - uv[0] } else { uv[0] };
            uv[0] = (k as f32 + u) / n;
        }
    }
    mesh
}

/// The flame's colour for a fire burning `color`: each flame picture is
/// painted for one fire (the warm one for `TORCH_COLOR`, the cold one for
/// `COLD_FIRE`), so it is tinted by how far `color` is from that fire, and
/// drawn hot (`FLAME_HDR`).
fn flame_color(color: Color) -> Color {
    let painted = if is_cold(color) {
        COLD_FIRE
    } else {
        TORCH_COLOR
    };
    let (c, base) = (color.to_linear(), painted.to_linear());
    let k = FLAME_HDR;
    Color::linear_rgb(
        c.red / base.red * k,
        c.green / base.green * k,
        c.blue / base.blue * k,
    )
}

/// Fire makes its own light: unlit, and it shines through the fog like a
/// beacon at the end of a corridor.
fn flame_material(images: &Flames, color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: flame_color(color),
        base_color_texture: Some(images.of(color).clone()),
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        ..default()
    }
}

/// A radial falloff, white with the glow in its alpha (additive blending
/// multiplies colour by alpha).
fn halo_image() -> Image {
    let n = HALO_PX;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let k = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            data.extend_from_slice(&[255, 255, 255, (k * k * 255.0) as u8]);
        }
    }
    rgba_image(n, n, data)
}

/// A candle cluster's glow: the halo's falloff in `STEPPED_RINGS` flat
/// rings, each pixel of the picture taking the ring inside or outside it
/// by a 4 x 4 ordered dither where two meet. `STEPPED_PX` square: coarse,
/// so its pixels are near the size of the picture's own.
fn stepped_halo_image() -> Image {
    const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let n = STEPPED_PX;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let k = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            let threshold = (BAYER[(y % 4) as usize][(x % 4) as usize] as f32 + 0.5) / 16.0;
            let rings = STEPPED_RINGS as f32;
            // Dithered over the middle half of each ring's edge.
            let e = k * k * rings;
            let up = ((e.fract() - 0.25) * 2.0).clamp(0.0, 1.0);
            let level = e.floor() + if up > threshold { 1.0 } else { 0.0 };
            let a = (level / rings).min(1.0);
            data.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    rgba_image(n, n, data)
}

/// A living fire's glow: a soft core that hugs the flame. Strongest at its
/// middle (`FIRE_HALO_MOST`), it falls away smoothly, quickly at first, and
/// is gone, with no rim and no ring, by `FIRE_HALO_GONE` of its card's half
/// width, so nothing ever cuts a shape out of it; a little deeper in colour
/// the further out. Its colours multiply the fire's own.
fn fire_halo_image() -> Image {
    let n = FIRE_HALO_PX;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let r = (dx * dx + dy * dy).sqrt() / FIRE_HALO_GONE;
            let k = (1.0 - r).clamp(0.0, 1.0);
            let a = FIRE_HALO_MOST * k * k * k;
            let deep = r.clamp(0.0, 1.0);
            data.extend_from_slice(&[
                255,
                (255.0 * (1.0 - 0.2 * deep)) as u8,
                (255.0 * (1.0 - 0.42 * deep)) as u8,
                (a * 255.0) as u8,
            ]);
        }
    }
    rgba_image(n, n, data)
}

/// A crystal, painted in greys for its material to tint: a tall shard with
/// a shorter one behind it, lit facets on the left, shadowed ones on the
/// right, white along the ridge and dark at the rim. 16 x 24, hard alpha.
fn crystal_image() -> Image {
    let (w, h) = (16u32, 24u32);
    // Each shard: centre x, tip, shoulder (where it reaches full width),
    // half width; all stand on the bottom edge. The first is in front.
    let shards = [(9.0, 1.0, 7.0, 3.6), (4.6, 9.0, 13.0, 2.6)];
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let value = shards.iter().find_map(|&(cx, tip, shoulder, half)| {
                let width = if py < shoulder {
                    half * (py - tip) / (shoulder - tip)
                } else {
                    half
                };
                let dx = px - cx;
                (py >= tip && dx.abs() <= width).then_some(if dx.abs() > width - 1.0 {
                    0.4
                } else if dx < -0.5 {
                    0.8
                } else if dx < 0.5 {
                    1.0
                } else {
                    0.45
                })
            });
            let v = (value.unwrap_or(0.0) * 255.0) as u8;
            let a = if value.is_some() { 255 } else { 0 };
            data.extend_from_slice(&[v, v, v, a]);
        }
    }
    rgba_image(w, h, data)
}

fn rgba_image(width: u32, height: u32, data: Vec<u8>) -> Image {
    Image::new(
        bevy::render::render_resource::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

/// An additive halo in `color`. Unlit, and outside the fog: with fog on,
/// additive cards would be mixed toward the haze colour; their fade into
/// the haze is done per card instead (`animate_flames`).
fn halo_material(image: &Handle<Image>, color: Color) -> StandardMaterial {
    let c = color.to_linear() * HALO_STRENGTH;
    StandardMaterial {
        base_color: Color::LinearRgba(c.with_alpha(1.0)),
        base_color_texture: Some(image.clone()),
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    }
}

/// A window's glass: the night sky, unlit, cold and bright (brightest at
/// the top, by its mesh's colours), and outside the fog like a flame.
pub fn window_material() -> StandardMaterial {
    let c = rig::WINDOW_SKY.to_linear() * WINDOW_HDR;
    StandardMaterial {
        base_color: Color::LinearRgba(c.with_alpha(1.0)),
        unlit: true,
        fog_enabled: false,
        ..default()
    }
}

/// A lancet's leaded glass (the haunted halls' windows): its own picture,
/// moonlit panes and a few coloured ones between dark leads, unlit and
/// drawn `LANCET_HDR` times over, so its palest glass tonemaps to
/// near-white and its coloured panes glow deep; outside its pointed head
/// it is cut away. Outside the fog, like a flame.
pub fn lancet_material(image: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::LinearRgba(LinearRgba::rgb(LANCET_HDR, LANCET_HDR, LANCET_HDR)),
        base_color_texture: Some(image),
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        ..default()
    }
}

/// A shaft of light: additive, soft at both sides (its picture) and
/// fading toward its foot (its mesh's alpha). It stays in the fog, whose
/// dark haze takes far beams away. Each has its own, faded as you near it.
fn shaft_material(image: &Handle<Image>, shaft: &Shaft) -> StandardMaterial {
    StandardMaterial {
        base_color: shaft.color_at(1.0),
        base_color_texture: Some(image.clone()),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    }
}

/// A shaft's mesh, about its foot: two crossed cards along its axis, as
/// wide as `width_top` where the light comes in and `width_bottom` at its
/// foot. A slanted shaft's cards stand along its slant and across it. Its
/// fall from where it comes in to its foot is its picture's, in steps
/// (`beam_image`): the cards themselves are even.
pub fn shaft_mesh(spec: &ShaftSpec) -> Mesh {
    shaft_cards(spec).into_mesh()
}

fn shaft_cards(spec: &ShaftSpec) -> QuadBuilder {
    const UV: [[f32; 2]; 4] = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]];
    let mut b = QuadBuilder::default();
    let rise = spec.top - spec.bottom;
    let (top, foot) = (spec.width_top * 0.5, spec.width_bottom * 0.5);
    // Along its slant across the ground (any way, for one that falls
    // straight), and square to that.
    let along = rise.with_y(0.0).try_normalize().unwrap_or(Vec3::Z);
    for across in [Vec3::new(along.z, 0.0, -along.x), along] {
        b.quad_rgba(
            [
                -across * foot,
                across * foot,
                rise + across * top,
                rise - across * top,
            ],
            UV,
            [[1.0; 4]; 4],
        );
    }
    b
}

/// A shaft of light, as a child of `parent`, with a material of its own.
/// `mesh` is its mesh ([`shaft_mesh`], which depends on its shape alone:
/// shafts of one shape can share one).
pub fn spawn_shaft(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
    mesh: Handle<Mesh>,
    spec: ShaftSpec,
) {
    let shaft = Shaft {
        color: spec.color,
        strength: spec.strength,
        fade: spec.fade,
        lean: (spec.top - spec.bottom).xz(),
    };
    parent.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(materials.add(shaft_material(&assets.beam_image, &shaft))),
        Transform::from_translation(spec.bottom),
        NotShadowCaster,
        shaft,
    ));
}

/// Across a beam of light: nothing at either side, full in the middle, in
/// four flat steps, with rays down it (a few texels a third brighter, where
/// the dust is thickest) and darker gaps between them; and down it, from
/// the grate to the floor, falling away in four steps that meet in an
/// ordered dither (`BEAM_DOWN`): laid in bands of placed texels, as a
/// painter lays a beam, never an airbrushed fade. White, with the light in
/// its alpha.
fn beam_image() -> Image {
    let n = 32usize;
    let ray = |x: usize| match x {
        8 | 9 | 20 | 21 => 1.35,
        13 | 18 => 0.7,
        15 | 16 => 1.15,
        _ => 1.0,
    };
    let data = (0..n * n)
        .flat_map(|i| {
            let (x, y) = (i % n, i / n);
            let u = (x as f32 + 0.5) / n as f32;
            let k = (1.0 - (u * 2.0 - 1.0).abs()).powf(1.2);
            let across = (k * 4.0).ceil() / 4.0 * smoothstep(0.0, 0.08, k) * ray(x);
            // Down the beam: which step, dithered into the next over the
            // last quarter of each.
            let f = (y as f32 + 0.5) / n as f32 * BEAM_DOWN.len() as f32;
            let (mut step, frac) = (f.floor() as usize, f.fract());
            let threshold = (BEAM_DITHER[y % 4][x % 4] as f32 + 0.5) / 16.0;
            if frac > 0.75 && (frac - 0.75) * 4.0 > threshold {
                step += 1;
            }
            let down = BEAM_DOWN.get(step).copied().unwrap_or(0.0);
            [255, 255, 255, (across * down * 204.0).min(255.0) as u8]
        })
        .collect();
    rgba_image(n as u32, n as u32, data)
}

/// A moonbeam's light down its length, from the grate to the floor: four
/// steps (`beam_image`), dithered where they meet by this 4 x 4 order.
const BEAM_DOWN: [f32; 4] = [1.0, 0.68, 0.42, 0.2];
const BEAM_DITHER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// A halo of `radius` around `at`, in `color`, moving as its light does:
/// for lights other than wall torches (whose halo follows the place's torch
/// colour).
#[allow(clippy::too_many_arguments)]
pub fn spawn_halo(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
    at: Vec3,
    radius: f32,
    color: Color,
    phase: f32,
    motion: Motion,
) {
    let material = materials.add(halo_material(&assets.halo_image, color));
    let halo = Halo {
        at,
        radius,
        phase,
        motion,
        walls: [None; 2],
        fire: matches!(motion, Motion::Flicker)
            .then(|| flame::Source::new(flame::Voice::Torch, phase, at)),
    };
    spawn_halo_card(parent, assets, material, halo);
}

fn spawn_halo_card(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    material: Handle<StandardMaterial>,
    halo: Halo,
) {
    let place = Transform::from_translation(halo.at).with_scale(Vec3::splat(halo.radius * 2.0));
    parent.spawn((
        halo,
        Mesh3d(assets.halo_mesh.clone()),
        MeshMaterial3d(material),
        place,
        NotShadowCaster,
    ));
}

/// A torch left burning with no light of its own (`depth::Bays::votives`,
/// the fallen keep's) has its light baked into the stone round it: a living
/// one bakes this many times as much (`FIRE_BAKES`), as a living fire with
/// a light throws more (`FIRE_THROWS`), so the wall behind it carries its
/// wash too. With `ZRPG_FLAME=0`, as it was.
pub(crate) fn fire_bakes() -> f32 {
    if flame::living() { FIRE_BAKES } else { 1.0 }
}

/// How much of its glow a fire at `at` wears for the `eye` whose picture
/// spans `span` (the tangents of half its angles, across and up): all of
/// it (1) where its flame, `half` wide and tall about `at`, stands whole in
/// the picture, `HALO_FRAME` of the half picture or more inside its edge;
/// none (0) where the flame touches the edge, is off the picture or is
/// behind the eye; easing between, so a glow never pops as you turn.
fn in_frame(eye: &Transform, span: Vec2, at: Vec3, half: Vec2) -> f32 {
    let seen = eye.rotation.inverse() * (at - eye.translation);
    let ahead = -seen.z;
    if ahead <= 1e-3 {
        return 0.0;
    }
    let inside = (Vec2::ONE - (seen.truncate().abs() + half) / (span * ahead)).min_element();
    smoothstep(0.0, HALO_FRAME, inside)
}

/// Where a halo of `radius` around `at` is drawn, and how large, so that,
/// spread along `across` (its own horizontal as it turns to face you), it
/// never cuts into the `walls` beside it, which would slice its glow off
/// in a straight line: it shrinks, down to half its size, and stands out
/// from the stone by whatever is still left over.
fn clear_of_walls(at: Vec3, radius: f32, across: Vec3, walls: &Walls) -> (Vec3, f32) {
    let mut r = radius;
    for &(n, clear) in walls.iter().flatten() {
        let k = across.dot(n).abs();
        if k > 1e-4 {
            r = r.min((clear / k).max(radius * 0.5));
        }
    }
    let shift = walls
        .iter()
        .flatten()
        .map(|&(n, clear)| n * (r * across.dot(n).abs() - clear).max(0.0))
        .sum::<Vec3>();
    (at + shift, r)
}

/// Whether a kind's halo stands clear of the walls beside it
/// ([`clear_of_walls`]): a flame's or a ghost light's, which burn out in
/// front of the stone, so their halo need only shrink a little as you look
/// along the wall (a brazier's also moves out a hair). A window's glass and
/// a crystal on its shelf are flush with the stone: moved out of it, their
/// halo would float beside them as a ball of light, so it stays on them,
/// and the wall cuts it as it hides the glass's own edge.
fn halo_clears_its_walls(kind: Kind) -> bool {
    !matches!(kind, Kind::ColdWindow | Kind::Crystal)
}

/// The walls a fixture's halo at `at` keeps clear of: its wall, or its
/// corner's two, unless it stays on a source flush with them
/// ([`halo_clears_its_walls`]).
fn walls_beside(fixture: &Fixture, at: Vec3) -> Walls {
    if !halo_clears_its_walls(fixture.kind) {
        return [None; 2];
    }
    let c = cell_center(fixture.cell);
    let wall = |dir: zrpg_core::Facing| {
        let f = grid_dir(dir);
        Some((-f, 0.5 - (at - c).dot(f)))
    };
    match fixture.mount {
        Mount::Wall(dir) => [wall(dir), None],
        Mount::Corner(dir) => [wall(dir), wall(dir.right())],
        Mount::Floor | Mount::Ceiling => [None; 2],
    }
}

/// The player's torch: how bright, how far and where it is held follow the
/// place (`Look::hand_torch`).
fn light_hand_torch(mut commands: Commands, cams: Query<Entity, With<PlayerCamera>>) {
    let torch = Look::DUNGEON.hand_torch;
    for cam in &cams {
        commands.entity(cam).with_child((
            HandTorchLight,
            PointLight {
                color: TORCH_COLOR,
                intensity: torch.lumens,
                range: torch.range,
                radius: LIGHT_RADIUS,
                shadow_maps_enabled: false,
                ..default()
            },
            Flicker {
                base: torch.lumens,
                phase: 0.0,
                recolour: true,
                fire: flame::Source::hand(),
                home: torch.held_at,
                own: TORCH_COLOR,
            },
            Transform::from_translation(torch.held_at),
        ));
        // The same torch hooded, for the places that hold it so
        // (`HandTorch::cone`): a spot light aimed where you look. Where the
        // torch is hooded, the bare light beside it burns low, as its spill
        // (`HandTorch::spill`); where it is bare, the spot is out.
        commands.entity(cam).with_child((
            HandTorchLight,
            SpotLight {
                color: TORCH_COLOR,
                intensity: torch.lumens,
                range: torch.range,
                radius: LIGHT_RADIUS,
                shadow_maps_enabled: false,
                ..default()
            },
            Flicker {
                base: torch.lumens,
                phase: 0.0,
                recolour: true,
                fire: flame::Source::hand(),
                home: torch.held_at,
                own: TORCH_COLOR,
            },
            Transform::from_translation(torch.held_at)
                .with_rotation(Quat::from_rotation_x(-HOOD_DIP)),
            Visibility::Hidden,
        ));
    }
}

/// One of the cards a fixture draws besides its solid parts and its light.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// A flame this size against a torch's, dancing at this pace against
    /// fire's; only fire crackles (and only one flame of a pair).
    Flame {
        at: Vec3,
        size: f32,
        pace: f32,
        crackles: bool,
    },
    /// A crystal.
    Crystal { at: Vec3 },
    /// A soft glow this wide.
    Halo { at: Vec3, radius: f32 },
    /// A moonbeam falling from the ceiling to the floor at `at`.
    Shaft { at: Vec3 },
}

/// The way a wall fixture's wall lies from its cell's middle.
fn wall_dir(fixture: &Fixture) -> Vec3 {
    match fixture.mount {
        Mount::Wall(dir) | Mount::Corner(dir) => grid_dir(dir),
        Mount::Floor | Mount::Ceiling => Vec3::NEG_Z,
    }
}

/// What a fixture draws, by kind: its flames, crystal, halo or moonbeam.
fn parts(fixture: &Fixture) -> Vec<Part> {
    let at = fixture.anchor();
    let flame = |at, size, pace, crackles| Part::Flame {
        at,
        size,
        pace,
        crackles,
    };
    let halo = |at, radius| Part::Halo { at, radius };
    match fixture.kind {
        Kind::WallTorch => vec![flame(at, 1.0, 1.0, true), halo(at, TORCH_HALO_RADIUS)],
        Kind::Candles => {
            // A cluster of three small flames on the sconce's cup, where a
            // torch's flame would stand: a taller one in the middle, the one
            // on its right burnt lower and sunk a little into the cup.
            let along = match fixture.mount {
                Mount::Wall(dir) | Mount::Corner(dir) => grid_dir(dir.right()),
                Mount::Floor | Mount::Ceiling => Vec3::X,
            };
            // Where a flame of `size` stands with its foot on the rim.
            let on_cup = |size: f32| at - Vec3::Y * rig::at::FLAME_BASE * (1.0 - size);
            vec![
                flame(
                    on_cup(CANDLE_FLAME) - along * CANDLES_APART,
                    CANDLE_FLAME,
                    1.2,
                    true,
                ),
                flame(on_cup(CANDLE_TALL), CANDLE_TALL, 1.05, false),
                flame(
                    on_cup(CANDLE_LOW) + along * CANDLES_APART - Vec3::Y * CANDLE_SUNK,
                    CANDLE_LOW,
                    1.35,
                    false,
                ),
                halo(on_cup(CANDLE_FLAME), 0.17),
            ]
        }
        Kind::CandleLedge => {
            // A small flame on each candle's wick, each at its own pace,
            // and one glow over the cluster.
            let (c, f) = (cell_center(fixture.cell), wall_dir(fixture));
            let along = f.cross(Vec3::Y);
            let foot = c + f * (0.5 - rig::at::LEDGE_CANDLES_OUT) + Vec3::Y * rig::at::LEDGE_TOP;
            let mut parts: Vec<Part> = rig::at::LEDGE_CANDLES
                .iter()
                .enumerate()
                .map(|(i, &(x, tall, size))| {
                    let wick = foot + along * x + Vec3::Y * tall;
                    flame(
                        wick + Vec3::Y * rig::at::FLAME_BASE * size,
                        size,
                        1.0 + 0.09 * i as f32,
                        i == 2,
                    )
                })
                .collect();
            parts.push(halo(at - Vec3::Y * 0.03, 0.18));
            parts
        }
        Kind::Candelabrum => {
            let Mount::Wall(dir) = fixture.mount else {
                return Vec::new();
            };
            candelabrum_parts(rig::wicks(fixture.cell, dir))
        }
        Kind::Brazier => vec![flame(at, 1.5, 0.9, true), halo(at + Vec3::Y * 0.04, 0.28)],
        Kind::CandleRing => {
            // A flame on each candle of the ring, each at its own pace,
            // and one glow over them all.
            let c = cell_center(fixture.cell).with_y(0.0);
            let top = rig::at::RING_BOTTOM + rig::at::RING_BAND + rig::at::RING_PAN;
            let mut parts: Vec<Part> = rig::at::RING_CANDLES
                .iter()
                .enumerate()
                .map(|(i, &(tall, size))| {
                    let (x, z) = rig::at::ring_corner(i);
                    let wick = c + Vec3::new(x, top + tall, z);
                    flame(
                        wick + Vec3::Y * rig::at::FLAME_BASE * size,
                        size,
                        0.95 + 0.07 * i as f32,
                        i == 0,
                    )
                })
                .collect();
            parts.push(halo(at, 0.26));
            parts
        }
        // A small flame inside the cage: the lantern's hot core.
        Kind::CeilingLantern => vec![flame(at, 0.5, 1.0, false), halo(at, 0.16)],
        Kind::GhostLight => vec![flame(at, 0.9, 0.3, false), halo(at, GHOST_HALO_RADIUS)],
        Kind::Crystal => vec![Part::Crystal { at }, halo(at, 0.3)],
        // Its light is unseen: the glimpse shows where it falls.
        Kind::Arch => Vec::new(),
        Kind::ColdWindow => vec![halo(at, WINDOW_HALO_RADIUS)],
        // The vent's rock glows by itself.
        Kind::LavaVent => Vec::new(),
        Kind::MoonGrate => vec![Part::Shaft {
            at: cell_center(fixture.cell),
        }],
    }
}

/// A candelabrum's flames, one on each of its `wicks` (their feet; left,
/// middle, right): the middle tallest, the right burnt low and quickest,
/// each dancing at its own pace; and its glow round the middle one.
fn candelabrum_parts(wicks: [Vec3; 3]) -> Vec<Part> {
    let mut parts: Vec<Part> = wicks
        .into_iter()
        .zip(CANDELABRUM_FLAMES)
        .enumerate()
        .map(|(i, (foot, (size, pace)))| Part::Flame {
            at: foot + Vec3::Y * rig::at::FLAME_BASE * size,
            size,
            pace,
            crackles: i == 0,
        })
        .collect();
    parts.push(Part::Halo {
        at: wicks[1] + Vec3::Y * rig::at::FLAME_BASE * CANDELABRUM_FLAMES[1].0,
        radius: CANDELABRUM_HALO,
    });
    parts
}

/// The candles that burn with no light of their own
/// (`depth::Bays::votives`): a candelabrum's flames and glow on each wall
/// they stand on (the wall of a cell toward a side), the stone round them
/// baked with their light (`depth::Shade`), so they cost none of the
/// rig's lights.
pub fn spawn_votives(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
    walls: &[(zrpg_core::GridPos, zrpg_core::Facing)],
    torches: bool,
) {
    if walls.is_empty() {
        return;
    }
    // A torch left burning in its sconce (the fallen keep's) burns as the
    // place's torches do, in their shared materials: its flame on the cup's
    // rim and its glow, with no light of its own.
    let (flame, glow) = if torches {
        (assets.flame_material.clone(), assets.torch_halo.clone())
    } else {
        (
            materials.add(flame_material(&assets.flame_images, rig::CANDLE)),
            materials.add(halo_material(&assets.halo_image, rig::CANDLE)),
        )
    };
    let voice = if torches && flame::living() {
        flame::Voice::Torch
    } else {
        flame::Voice::Candles
    };
    for (i, &(cell, dir)) in walls.iter().enumerate() {
        let phase = 0.9 + i as f32 * 3.7;
        let fire = flame::Source::new(voice, phase, cell_center(cell) + grid_dir(dir) * 0.4);
        // Its glow keeps clear of its wall, as a wall fixture's does.
        let beside = |at: Vec3| -> Walls {
            let f = grid_dir(dir);
            [Some((-f, 0.5 - (at - cell_center(cell)).dot(f))), None]
        };
        let parts = if torches {
            let at = rig::sconce_flame(cell, dir);
            vec![
                Part::Flame {
                    at,
                    size: 1.0,
                    pace: 1.0,
                    crackles: true,
                },
                Part::Halo {
                    at,
                    radius: if flame::living() {
                        TORCH_HALO_RADIUS * FIRE_HALO_WIDER
                    } else {
                        TORCH_HALO_RADIUS
                    },
                },
            ]
        } else {
            candelabrum_parts(rig::wicks(cell, dir))
        };
        for part in parts {
            match part {
                Part::Flame {
                    at,
                    size,
                    pace,
                    crackles,
                } => {
                    parent.spawn((
                        Flame {
                            foot: at - Vec3::Y * rig::at::FLAME_BASE * size,
                            phase,
                            size,
                            pace,
                            crackles,
                            fire: Some((fire, fire.member(at))),
                            stands: if torches { TORCH_STANDS } else { 1.0 },
                        },
                        Mesh3d(assets.flame_mesh.clone()),
                        MeshMaterial3d(flame.clone()),
                        Transform::from_translation(at).with_scale(Vec3::splat(size)),
                    ));
                }
                Part::Halo { at, radius } => {
                    let halo = Halo {
                        at,
                        radius,
                        phase,
                        motion: Motion::Flicker,
                        walls: beside(at),
                        fire: Some(fire),
                    };
                    spawn_halo_card(parent, assets, glow.clone(), halo);
                }
                Part::Crystal { .. } | Part::Shaft { .. } => {}
            }
        }
    }
}

/// The small flames that burn with no light of their own, so they cost
/// none of the rig's lights (whatever light they give is baked into the
/// stone round them, `depth.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Small {
    /// A lamp left burning beyond one of the haunted halls' warm grates
    /// (`depth::Recess::lamp`; the stone round the grate is baked warm,
    /// `depth::Glow::Warm`), or at the foot of their stairs: a small flame
    /// and its glow.
    Lamp,
    /// A stub of candle on a sill of their blind arcades' niches
    /// (`depth::Bays::niche_flames`): smaller than a lamp, quicker.
    NicheStub,
    /// A stub of wax candle left burning in one of the crypt's burial
    /// shelves (`depth::Recess::stubs`): smaller still, its light on the
    /// stone round it and no glow.
    ShelfStub,
}

impl Small {
    /// Its flame's size against a torch's, and the radius of its glow
    /// (none: it has none).
    pub const fn size(self) -> (f32, Option<f32>) {
        match self {
            Small::Lamp => (0.55, Some(0.13)),
            Small::NicheStub => (0.42, Some(0.1)),
            Small::ShelfStub => (0.3, None),
        }
    }

    /// The colour it burns: the crypt's wax pale, the haunted halls'
    /// candles warmer.
    fn color(self) -> Color {
        match self {
            Small::Lamp | Small::NicheStub => rig::CANDLE,
            Small::ShelfStub => rig::WAX_CANDLE,
        }
    }

    /// The `i`th one's phase and pace (each at its own).
    fn dance(self, i: usize) -> (f32, f32) {
        match self {
            Small::Lamp => (1.7 + i as f32 * 2.9, 1.1),
            Small::NicheStub => (1.7 + i as f32 * 2.9, 1.4),
            Small::ShelfStub => (1.7 * i as f32, 0.8 + 0.07 * (i % 5) as f32),
        }
    }
}

/// Small flames of `kind`, with no light of their own, standing on their
/// `feet` (the wicks they burn on).
pub fn spawn_small_flames(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
    feet: &[Vec3],
    kind: Small,
) {
    if feet.is_empty() {
        return;
    }
    let (size, halo) = kind.size();
    let flame = materials.add(flame_material(&assets.flame_images, kind.color()));
    let glow = halo.map(|_| materials.add(halo_material(&assets.halo_image, kind.color())));
    for (i, &foot) in feet.iter().enumerate() {
        let (phase, pace) = kind.dance(i);
        let at = foot + Vec3::Y * rig::at::FLAME_BASE * size;
        let fire = flame::Source::new(flame::Voice::Candles, phase, at);
        parent.spawn((
            Flame {
                foot,
                phase,
                size,
                pace,
                crackles: false,
                fire: Some((fire, fire.seed)),
                stands: 1.0,
            },
            Mesh3d(assets.flame_mesh.clone()),
            MeshMaterial3d(flame.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(size)),
        ));
        if let (Some(radius), Some(glow)) = (halo, &glow) {
            let halo = Halo {
                at,
                radius,
                phase,
                motion: Motion::Flicker,
                walls: [None; 2],
                fire: Some(fire),
            };
            spawn_halo_card(parent, assets, glow.clone(), halo);
        }
    }
}

/// A fixture's flames, crystal, glow and light, as children of the level
/// (its solid parts are the level's own geometry). `phase` sets it out of
/// step with its neighbours. Without `halo`, it wears none (a window set
/// back in a reveal, where the cold light on the stone is its glow).
pub fn spawn_fixture(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
    fixture: &Fixture,
    phase: f32,
    halo: bool,
) {
    let light = &fixture.light;
    let living = flame::living();
    // The fire it burns as, if it is one: its light, its flames and its
    // glow move together.
    let fire = voice_of(fixture.kind).map(|v| flame::Source::new(v, phase, fixture.light_at()));
    // Candles' glow, laid in steps (a ledge's cluster, a ring's), never
    // airbrushed.
    let stepped = matches!(fixture.kind, Kind::CandleLedge | Kind::CandleRing);
    // A living fire's glow is a soft core that hugs it (a plain torch's
    // always: its shared material's is; a motif's unless it burns cold).
    let layered = living && fire.is_some() && !stepped && (light.recolour || !is_cold(light.color));
    // A plain torch burns the place's colour, in the shared materials; a
    // motif light keeps its own.
    let (flame_material, halo_material) = if light.recolour {
        (assets.flame_material.clone(), assets.torch_halo.clone())
    } else {
        (
            materials.add(flame_material(&assets.flame_images, light.color)),
            materials.add(halo_material(
                if stepped {
                    &assets.halo_stepped
                } else if layered {
                    &assets.fire_halo
                } else {
                    &assets.halo_image
                },
                light.color,
            )),
        )
    };
    let motion = match fixture.kind.motion() {
        rig::Motion::Flicker => Motion::Flicker,
        rig::Motion::Steady => Motion::Steady,
        rig::Motion::Breath => {
            let (hz, depth) = breath_of(fixture.kind);
            Motion::Breath(Breath {
                lumens: light.lumens,
                // The threshold breathes in step everywhere.
                phase: if fixture.kind == Kind::Arch {
                    threshold_breath().phase
                } else {
                    phase
                },
                hz,
                depth,
            })
        }
    };
    let mut flames = 0;
    for part in parts(fixture) {
        match part {
            Part::Flame {
                at,
                size,
                pace,
                crackles,
            } => {
                // The first flame is in step with the light; the others of
                // a cluster flutter by themselves over what they share.
                let own = fire.map(|f| (f, if flames == 0 { f.seed } else { f.member(at) }));
                flames += 1;
                let stands = if fixture.kind == Kind::WallTorch {
                    TORCH_STANDS
                } else {
                    1.0
                };
                parent.spawn((
                    Flame {
                        foot: at - Vec3::Y * rig::at::FLAME_BASE * size,
                        phase,
                        size,
                        pace,
                        crackles,
                        fire: own,
                        stands,
                    },
                    Mesh3d(assets.flame_mesh.clone()),
                    MeshMaterial3d(flame_material.clone()),
                    Transform::from_translation(at).with_scale(Vec3::splat(size)),
                ));
                // A torch and a brazier throw a spark now and then.
                let sparks = match fixture.kind {
                    Kind::WallTorch => TORCH_EMBERS,
                    Kind::Brazier => BRAZIER_EMBERS,
                    _ => 0,
                };
                if let (true, Some((f, _))) = (living, own) {
                    for k in 0..sparks {
                        parent.spawn((
                            Ember {
                                tip: at
                                    + Vec3::Y
                                        * (FLAME_SIZE.y * size * 0.81 * stands
                                            - rig::at::FLAME_BASE * size),
                                seed: f.seed,
                                k,
                            },
                            Mesh3d(assets.halo_mesh.clone()),
                            MeshMaterial3d(assets.ember.clone()),
                            Transform::from_translation(at).with_scale(Vec3::ZERO),
                            NotShadowCaster,
                        ));
                    }
                }
            }
            Part::Crystal { at } => {
                let color = light.color.to_linear() * CRYSTAL_HDR;
                let mut crystal = parent.spawn((
                    Card,
                    Mesh3d(assets.crystal_mesh.clone()),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::LinearRgba(color.with_alpha(1.0)),
                        base_color_texture: Some(assets.crystal_image.clone()),
                        unlit: true,
                        fog_enabled: false,
                        alpha_mode: AlphaMode::Mask(0.5),
                        cull_mode: None,
                        ..default()
                    })),
                    Transform::from_translation(at),
                ));
                // [shadows] It is its light: it throws no shadow of its own
                // (with `ZRPG_SHADOWS=0` it is left exactly as it was).
                if crate::shadows::enabled() {
                    crystal.insert(NotShadowCaster);
                }
            }
            Part::Halo { .. } if !halo => {}
            Part::Halo { at, radius } => {
                let halo = Halo {
                    at,
                    radius: if layered {
                        radius * FIRE_HALO_WIDER
                    } else {
                        radius
                    },
                    phase,
                    motion,
                    walls: walls_beside(fixture, at),
                    fire,
                };
                spawn_halo_card(parent, assets, halo_material.clone(), halo);
            }
            Part::Shaft { at } => spawn_shaft(
                parent,
                assets,
                materials,
                assets.moonbeam_mesh.clone(),
                ShaftSpec::moonbeam(at),
            ),
        }
    }
    // A living fire on a wall hangs nearer its stone: its pool is tight,
    // and strongest by the flame.
    let pool = if living
        && matches!(fixture.kind, Kind::WallTorch | Kind::Candles)
        && matches!(fixture.mount, Mount::Wall(_))
    {
        POOL_IN
    } else {
        0.0
    };
    let home = fixture.light_at() + wall_dir(fixture) * pool;
    // A living fire lights what is round it: more light, held nearer
    // (`FIRE_THROWS`). A lantern's cone is left as planned: its pool on the
    // flags is its cone's, and the room under it is lit as it was.
    let (throws, reaches) = if living && fire.is_some() && light.cone.is_none() {
        (FIRE_THROWS, FIRE_REACHES)
    } else {
        (1.0, 1.0)
    };
    let lumens = light.lumens * throws;
    let range = (light.range - pool) * reaches;
    let place = Transform::from_translation(home);
    let mut lamp = match light.cone {
        // Spots shine down: from the ceiling straight down, from a window
        // down into the room.
        Some(cone) => {
            let dir = fixture.light_dir();
            let up = if dir.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
            parent.spawn((
                SpotLight {
                    color: light.color,
                    intensity: lumens,
                    range,
                    radius: LIGHT_RADIUS,
                    shadow_maps_enabled: false,
                    outer_angle: cone.outer,
                    inner_angle: cone.inner,
                    ..default()
                },
                place.looking_to(dir, up),
            ))
        }
        None => parent.spawn((
            PointLight {
                color: light.color,
                intensity: lumens,
                range,
                radius: LIGHT_RADIUS,
                shadow_maps_enabled: false,
                ..default()
            },
            place,
            // [shadows] It may hold the one shadow cube (`shadows.rs`).
            crate::shadows::Lamp {
                lumens: light.lumens,
                cell: fixture.cell,
                holds: fixture.kind != Kind::Arch,
            },
        )),
    };
    // [thrown] What walks may throw its drawn shadow from it (`thrown.rs`):
    // any lamp that burns or shines over the floor, not the glow through
    // an arch nor a vent's from under the floor.
    if crate::shadows::enabled() && !matches!(fixture.kind, Kind::Arch | Kind::LavaVent) {
        lamp.insert(crate::thrown::Source {
            cell: fixture.cell,
            lumens,
            range,
        });
    }
    match motion {
        Motion::Flicker => {
            lamp.insert(Flicker {
                base: lumens,
                phase,
                recolour: light.recolour,
                fire: fire.unwrap_or(flame::Source::new(flame::Voice::Torch, phase, home)),
                home,
                own: light.color,
            });
        }
        Motion::Breath(breath) => {
            lamp.insert(breath);
        }
        Motion::Steady => {}
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn flicker(
    time: Res<Time>,
    run: Res<Run>,
    assets: Res<TorchAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut points: Query<
        (
            &Flicker,
            &mut PointLight,
            Has<HandTorchLight>,
            &mut Visibility,
            Option<&RenderLayers>,
            &mut Transform,
        ),
        Without<SpotLight>,
    >,
    mut spots: Query<
        (
            &Flicker,
            &mut SpotLight,
            Has<HandTorchLight>,
            &mut Visibility,
            &mut Transform,
        ),
        Without<PointLight>,
    >,
    screen: Option<Res<crate::view::ScreenFade>>,
    eyes: Option<Res<crate::beyond::Eyes>>,
    beyond: Option<Res<crate::beyond::Beyond>>,
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
) {
    let t = time.elapsed_secs();
    let living = flame::living();
    // The way a flame's card leans is across your view: its light leans
    // with it.
    let across = cams
        .single()
        .map(|c| c.right().with_y(0.0).normalize_or_zero())
        .unwrap_or(Vec3::ZERO);
    // The dead see no torchlight.
    let fade = if run.player.is_alive() { 1.0 } else { 0.35 };
    // The torch in your hand dims as the picture dithers into an arch's
    // colour: held at your chest by the passage's wall, its spill would
    // flare there.
    let held_fade = fade * (1.0 - screen.map_or(0.0, |s| s.amount));
    // Each place burns its own colour, and sizes and holds the torch in
    // your hand its own way.
    let look = Look::of(&run.floor);
    let color = look.torch;
    // The torch in your hand is bare (a point light) or hooded (a spot
    // with the point light burning low beside it as its spill), as the
    // place holds it.
    let hood = look.hand_torch.cone;
    let (spill, spill_range) = look.hand_torch.spill;
    let lit = |on: bool| {
        if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    // The next area's, seen through the arch, burn in its colour (from
    // the moment it is built, before its eye first looks).
    let beyond_color = beyond
        .as_ref()
        .and_then(|b| b.torch())
        .or_else(|| eyes.as_ref().and_then(|e| e.beyond_torch))
        .unwrap_or(color);
    // Where a light hangs now: the torch in your hand where the place
    // holds it, any other where it was hung; a living flame's wanders a
    // hair about there.
    // Any but the one in your hand also follows its flame: higher as
    // it stands taller, and to the side it leans to.
    let hangs = |f: &Flicker, hand: bool, level: f32| {
        let home = if hand {
            look.hand_torch.held_at
        } else {
            f.home
        };
        if !living {
            home
        } else if hand {
            home + f.fire.wander(t)
        } else {
            home + f.fire.wander(t) + Vec3::Y * (LIGHT_LIFTS * (level - 1.0))
                - across * (LIGHT_LEANS * f.fire.sway(f.fire.seed, t))
        }
    };
    // What a light throws at `level`: a living fire on a wall or a stand
    // more than its flame swings (`flame::thrown`), and it tells the stone
    // so (`FLAME_TOLD`).
    let throws = |hand: bool, level: f32| {
        if living && !hand {
            let thrown = flame::thrown(level);
            (thrown, FLAME_TOLD.0 + FLAME_TOLD.1 * (thrown - 1.0))
        } else {
            (level, LIGHT_RADIUS)
        }
    };
    for (f, mut light, hand, mut visibility, layers, mut tf) in &mut points {
        let color = if crate::beyond::Eyes::beyond(layers) {
            beyond_color
        } else {
            color
        };
        let (base, range) = match (hand, hood) {
            (false, _) => (f.base, light.range),
            (true, None) => (look.hand_torch.lumens, look.hand_torch.range),
            (true, Some(_)) => (spill, spill_range),
        };
        let level = f.factor(t);
        let (thrown, told) = throws(hand, level);
        light.intensity = base * thrown * if hand { held_fade } else { fade };
        if light.radius != told {
            light.radius = told;
        }
        if hand {
            visibility.set_if_neq(lit(base > 0.0));
            if light.range != range {
                light.range = range;
            }
        }
        if living {
            // Its colour follows its brightness, about the colour it
            // burns (the place's, or its own).
            let burns = f.tint(if f.recolour { color } else { f.own }, level);
            if light.color != burns {
                light.color = burns;
            }
        } else if f.recolour && light.color != color {
            light.color = color;
        }
        let at = hangs(f, hand, level);
        if (hand || living) && tf.translation != at {
            tf.translation = at;
        }
    }
    for (f, mut light, hand, mut visibility, mut tf) in &mut spots {
        let level = f.factor(t);
        let at = hangs(f, hand, level);
        if (hand || living) && tf.translation != at {
            tf.translation = at;
        }
        if !hand {
            let (thrown, told) = throws(hand, level);
            light.intensity = f.base * thrown * fade;
            if light.radius != told {
                light.radius = told;
            }
            if living {
                let burns = f.tint(f.own, level);
                if light.color != burns {
                    light.color = burns;
                }
            }
            continue;
        }
        visibility.set_if_neq(lit(hood.is_some()));
        let Some((inner, outer)) = hood else {
            continue;
        };
        let color = if living { f.tint(color, level) } else { color };
        light.intensity = look.hand_torch.lumens * level * held_fade;
        if light.range != look.hand_torch.range {
            light.range = look.hand_torch.range;
        }
        if (light.inner_angle, light.outer_angle) != (inner, outer) {
            light.inner_angle = inner;
            light.outer_angle = outer;
        }
        if light.color != color {
            light.color = color;
        }
    }
    // Plain torches' halos and flames burn in the same colour; those of
    // the next area, seen through the arch, in its place's.
    recolour_torches(
        &mut materials,
        &assets,
        (&assets.flame_material, &assets.torch_halo),
        color,
    );
    recolour_torches(
        &mut materials,
        &assets,
        (&assets.beyond_flame, &assets.beyond_halo),
        beyond_color,
    );
}

/// Lava, ghost lights and crystals swell and fade, slowly and out of step;
/// the light from beyond an arch, its glimpse with it, in step everywhere.
fn breathe(
    time: Res<Time>,
    mut points: Query<(&Breath, &mut PointLight)>,
    mut spots: Query<(&Breath, &mut SpotLight)>,
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    eyes: Option<Res<crate::beyond::Eyes>>,
    cards: Query<(
        &ThresholdCard,
        &MeshMaterial3d<StandardMaterial>,
        Option<&RenderLayers>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let t = time.elapsed_secs();
    for (b, mut light) in &mut points {
        light.intensity = b.lumens * b.factor(t);
    }
    for (b, mut light) in &mut spots {
        light.intensity = b.lumens * b.factor(t);
    }
    let k = threshold_breath().factor(t);
    let eye = cams.single().map(|c| c.translation()).ok();
    for (card, material, layers) in &cards {
        // For the eye that sees it: the next area's way on, seen through
        // the arch, is as far off as the eye beyond has it.
        let eye = eyes
            .as_ref()
            .and_then(|e| e.of(layers))
            .map(|t| t.translation)
            .or(eye);
        let k = k * eye.map_or(1.0, |e| card.shows(e.distance(card.at)));
        if let Some(mut m) = materials.get_mut(&material.0) {
            m.base_color = Color::linear_rgb(k, k, k);
        }
    }
}

/// Shafts of light fade out as you near them ([`Shaft::fade`]), in steps,
/// so a beam's material changes only now and then as you walk.
fn fade_shafts(
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    eyes: Option<Res<crate::beyond::Eyes>>,
    shafts: Query<(
        &Shaft,
        &GlobalTransform,
        &MeshMaterial3d<StandardMaterial>,
        Option<&RenderLayers>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    // Each shaft fades for the eye that sees it (the next area's, through
    // the arch, for the eye beyond).
    let eye_of = |layers: Option<&RenderLayers>| {
        eyes.as_ref()
            .and_then(|e| e.of(layers))
            .map_or(cam.translation(), |t| t.translation)
            .xz()
    };
    for (shaft, at, material, layers) in &shafts {
        let eye = eye_of(layers);
        let color = shaft.color_at(shaft.left(eye - at.translation().xz()));
        if materials
            .get(&material.0)
            .is_some_and(|m| m.base_color != color)
            && let Some(mut m) = materials.get_mut(&material.0)
        {
            m.base_color = color;
        }
    }
}

/// Flames face the camera (like the enemies) and dance; crystals face it
/// and hold still; halos face it too, move with their light and fade into
/// the haze as they recede.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn animate_flames(
    time: Res<Time>,
    run: Res<Run>,
    cams: Query<(&GlobalTransform, &Projection), With<PlayerCamera>>,
    eyes: Option<Res<crate::beyond::Eyes>>,
    assets: Res<TorchAssets>,
    mut flames: Query<
        (&Flame, &mut Transform, &mut Mesh3d, Option<&RenderLayers>),
        (Without<Halo>, Without<Card>),
    >,
    mut embers: Query<
        (&Ember, &mut Transform, Option<&RenderLayers>),
        (Without<Halo>, Without<Card>, Without<Flame>),
    >,
    mut cards: Query<
        (&mut Transform, Option<&RenderLayers>),
        (With<Card>, Without<Halo>, Without<Flame>),
    >,
    mut halos: Query<
        (
            &Halo,
            &mut Transform,
            &GlobalTransform,
            Option<&RenderLayers>,
        ),
        (Without<Flame>, Without<Card>),
    >,
) {
    let Ok((cam, projection)) = cams.single() else {
        return;
    };
    // How far the picture spans, across and up, a unit ahead of the eye.
    let span = match projection {
        Projection::Perspective(p) => {
            let up = (p.fov * 0.5).tan();
            Vec2::new(up * p.aspect_ratio, up)
        }
        _ => Vec2::splat(f32::MAX),
    };
    let density_of = |fog: &FogFalloff| match fog {
        FogFalloff::ExponentialSquared { density } | FogFalloff::Exponential { density } => {
            *density
        }
        _ => 0.0,
    };
    let here = density_of(&Look::of(&run.floor).fog);
    // Each faces the eye that sees it: yours, or (the next area's, seen
    // through the arch) the eye beyond, in the next place's haze.
    let main = eyes
        .as_ref()
        .and_then(|e| e.main)
        .unwrap_or_else(|| cam.compute_transform());
    let eye_of = |layers: Option<&RenderLayers>| {
        let beyond = crate::beyond::Eyes::beyond(layers);
        let at = eyes.as_ref().and_then(|e| e.of(layers)).unwrap_or(main);
        let (yaw, _, _) = at.rotation.to_euler(EulerRot::YXZ);
        let density = match (&eyes, beyond) {
            (Some(e), true) => e.beyond_fog,
            _ => here,
        };
        (yaw, at, density)
    };
    let t = time.elapsed_secs();
    let living = flame::living();
    for (halo, mut tf, at, layers) in &mut halos {
        let (yaw, eye, density) = eye_of(layers);
        let swell = match (halo.motion, halo.fire) {
            // A living fire's glow swells and sinks with it.
            (Motion::Flicker, Some(fire)) if living => 1.0 + HALO_PULSE * (fire.level(t) - 1.0),
            (Motion::Flicker, _) => old_flicker(halo.phase, t),
            (Motion::Breath(b), _) => b.factor(t),
            (Motion::Steady, _) => 1.0,
        };
        let d = at.translation().distance(eye.translation);
        let haze = (-(d * density).powi(2)).exp().powf(0.6);
        let facing = Quat::from_rotation_y(yaw);
        // A living fire's glow is its flame's: none where the flame is off
        // the picture or cut by its edge.
        let shown = match halo.fire {
            Some(_) if living => {
                in_frame(&eye, span, at.translation(), FLAME_SIZE * FLAME_IN_FRAME)
            }
            _ => 1.0,
        };
        let radius = halo.radius * swell * haze * shown;
        let across = facing * Vec3::X;
        let (place, radius) = clear_of_walls(halo.at, radius, across, &halo.walls);
        tf.rotation = facing;
        tf.translation = place;
        tf.scale = Vec3::splat(radius * 2.0);
    }
    for (mut tf, layers) in &mut cards {
        tf.rotation = Quat::from_rotation_y(eye_of(layers).0);
    }
    for (ember, mut tf, layers) in &mut embers {
        match flame::ember(ember.seed, ember.k, t) {
            Some((off, size)) => {
                tf.rotation = Quat::from_rotation_y(eye_of(layers).0);
                tf.translation = ember.tip + off;
                tf.scale = Vec3::splat(EMBER_SIZE * size);
            }
            None => tf.scale = Vec3::ZERO,
        }
    }
    for (flame, mut tf, mut card, layers) in &mut flames {
        let yaw = eye_of(layers).0;
        if let (true, Some((fire, own))) = (living, flame.fire) {
            // In step with its light: tall as it flares, low as it
            // gutters, and it leans as it sways. A flame that stands lower
            // than its picture keeps more of its width (it is no needle).
            let level = fire.level_of(own, t);
            let stretch =
                (1.0 + FLAME_STRETCH * (level - 1.0)).clamp(FLAME_STRETCHES.0, FLAME_STRETCHES.1);
            tf.rotation =
                Quat::from_rotation_y(yaw) * Quat::from_rotation_z(FLAME_LEAN * fire.sway(own, t));
            tf.scale = Vec3::new(
                (1.0 + 0.35 * (1.0 - stretch)) * flame.stands.sqrt(),
                stretch * flame.stands,
                1.0,
            ) * flame.size;
            tf.translation =
                flame.foot + tf.rotation * Vec3::Y * (rig::at::FLAME_BASE * tf.scale.y);
            // Its picture, one after another.
            let (k, turned) = flame::picture(own, t, FLAME_PICTURES);
            let k = k + if turned { FLAME_PICTURES } else { 0 };
            if let Some(picture) = assets.flame_cards.get(k as usize)
                && card.0 != *picture
            {
                card.0 = picture.clone();
            }
            continue;
        }
        let pace = flame.pace;
        let stretch = old_flicker(flame.phase, t * 1.3 * pace);
        tf.rotation = Quat::from_rotation_y(yaw)
            * Quat::from_rotation_z(0.06 * (t * 5.0 * pace + flame.phase).sin());
        tf.scale = Vec3::new(2.0 - stretch, stretch, 1.0) * flame.size;
        // It sways and stretches about its foot, which stays put.
        tf.translation = flame.foot + tf.rotation * Vec3::Y * (rig::at::FLAME_BASE * tf.scale.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torch_flame_is_most_of_its_handle_and_never_much_over_it() {
        // The flame as painted, in its card; the handle is the sconce's
        // picture below its rim.
        let flame = textures::embedded(env::FLAME);
        let (w, data) = (flame.width() as usize, flame.data.as_ref().unwrap());
        let rows = data
            .chunks_exact(w * 4)
            .filter(|row| row.chunks_exact(4).any(|p| p[3] > 127))
            .count();
        let painted = FLAME_SIZE.y * rows as f32 / flame.height() as f32;
        let handle = level::SCONCE_SIZE.y * level::SCONCE_RIM;
        let (as_it_stands, tallest) = (
            painted * TORCH_STANDS,
            painted * TORCH_STANDS * FLAME_STRETCHES.1,
        );
        // Round two's stood half its handle at most and was judged too
        // small (round one's, as painted, was preferred for its size): it
        // stands taller than painted now, most of its handle, and at its
        // tallest about all of it, never a tenth over.
        assert!(as_it_stands > painted, "{as_it_stands} against {painted}");
        assert!(as_it_stands >= 0.8 * handle, "{as_it_stands} of {handle}");
        assert!(tallest <= 1.1 * handle, "{tallest} of {handle}");
        // And never a stub: at its lowest it is still as tall as painted,
        // to a few parts in a hundred.
        assert!(painted * TORCH_STANDS * FLAME_STRETCHES.0 >= 0.97 * painted);
    }

    #[test]
    fn a_living_flames_pictures_burn_hot_from_the_heart_out_with_no_dark_rim() {
        let painted = textures::embedded(env::FLAME);
        let (w, h, n) = (painted.width(), painted.height(), FLAME_PICTURES);
        let old = painted.data.as_ref().unwrap();
        let px = |data: &[u8], width: u32, x: u32, y: u32| -> [u8; 4] {
            let i = ((y * width + x) * 4) as usize;
            [data[i], data[i + 1], data[i + 2], data[i + 3]]
        };
        let luma = |p: &[u8]| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        // The painting's rim is its darkest colour, a red.
        let rim = old
            .chunks_exact(4)
            .filter(|p| p[3] > 127)
            .map(luma)
            .fold(f32::MAX, f32::min);
        for (heat, first_as_painted) in [(FLAME_HEAT, false), (COLD_HEAT, true)] {
            let strip = flame_pictures(&painted, &heat, first_as_painted);
            assert_eq!((strip.width(), strip.height()), (w * n, h));
            let new = strip.data.as_ref().unwrap();
            // From its outline in, each layer is paler than the last.
            assert!(heat.windows(2).all(|l| luma(&l[0]) < luma(&l[1])));
            for k in 0..n {
                let as_painted = k == 0 && first_as_painted;
                let (mut body, mut heart, mut drawn) = (0, 0, 0);
                for y in 0..h {
                    for x in 0..w {
                        let p = px(new, w * n, k * w + x, y);
                        // Hard alpha, and no pixel in the outermost columns
                        // (nothing bleeds from the picture beside it).
                        assert!(p[3] == 0 || p[3] == 255);
                        if x == 0 || x == w - 1 {
                            assert_eq!(p[3], 0, "picture {k}, ({x}, {y})");
                        }
                        if as_painted {
                            // What is no fire keeps the painting.
                            let was = px(old, w, x, y);
                            assert_eq!(p[3] > 127, was[3] > 127);
                            if p[3] > 127 {
                                assert_eq!(p[..3], was[..3]);
                            }
                            continue;
                        }
                        if p[3] == 0 {
                            continue;
                        }
                        drawn += 1;
                        // Every pixel is one of its heat's colours.
                        let layer = heat.iter().position(|c| c[..] == p[..3]);
                        let layer =
                            layer.unwrap_or_else(|| panic!("picture {k}, ({x}, {y}): {p:?}"));
                        if layer == 0 {
                            body += 1;
                        }
                        if layer == 3 {
                            heart += 1;
                            // Its heart is inside it: never on its outline
                            // to a side or above.
                            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1)] {
                                let beside = px(
                                    new,
                                    w * n,
                                    (k * w + x).wrapping_add_signed(dx),
                                    y.wrapping_add_signed(dy),
                                );
                                assert_eq!(beside[3], 255, "picture {k}, ({x}, {y})");
                            }
                        }
                    }
                }
                if as_painted {
                    continue;
                }
                // A hot heart, and a body round it that is most of the
                // flame's outline but not most of the flame.
                assert!(heart >= 12, "picture {k} has a heart: {heart}");
                assert!(
                    body >= 30 && body * 10 < drawn * 7,
                    "picture {k}: {body} of {drawn}"
                );
            }
        }
        // No contour: the warm flame's body is paler than the painting's
        // red rim, which it no longer wears, and far from red.
        assert!(luma(&FLAME_HEAT[0]) > rim * 1.25);
        assert!(FLAME_HEAT[0][1] as f32 > 0.4 * FLAME_HEAT[0][0] as f32);
    }

    #[test]
    fn a_fires_glow_is_worn_only_where_its_flame_stands_whole_in_the_picture() {
        // An eye at the origin looking down -Z, its picture four by three
        // and a unit either way at a unit ahead across.
        let eye = Transform::IDENTITY;
        let span = Vec2::new(1.0, 0.75);
        let half = FLAME_SIZE * FLAME_IN_FRAME;
        let glow = |x: f32, y: f32, z: f32| in_frame(&eye, span, Vec3::new(x, y, z), half);
        // Ahead, in the middle of the picture: all of it.
        assert_eq!(glow(0.0, 0.0, -2.0), 1.0);
        assert_eq!(glow(1.2, 0.5, -2.0), 1.0);
        // Off the picture to a side, over it, under it, or behind: none,
        // however near the edge its glow's own disc would still reach.
        for (x, y, z) in [
            (2.05, 0.0, -2.0),
            (-2.3, 0.0, -2.0),
            (0.0, 1.6, -2.0),
            (0.0, -1.6, -2.0),
        ] {
            assert_eq!(glow(x, y, z), 0.0, "({x}, {y}, {z})");
        }
        assert_eq!(glow(0.0, 0.0, 2.0), 0.0);
        assert_eq!(glow(0.0, 0.0, 0.0), 0.0);
        // Cut by the frame's edge (its middle in, its side out): none.
        assert_eq!(glow(2.0 - 0.5 * half.x, 0.0, -2.0), 0.0);
        assert_eq!(glow(0.0, 1.5 - 0.5 * half.y, -2.0), 0.0);
        // And it comes back smoothly as the flame comes in from the edge:
        // never a pop.
        let mut last = 0.0;
        for i in 0..=100 {
            let x = 2.0 - half.x - 0.3 * i as f32 / 100.0;
            let k = glow(x, 0.0, -2.0);
            assert!(k >= last && k - last < 0.06, "{last} then {k}");
            last = k;
        }
        assert_eq!(last, 1.0);
        // A turned eye sees by its own picture.
        let turned = Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        assert_eq!(
            in_frame(&turned, span, Vec3::new(-2.0, 0.0, 0.0), half),
            1.0
        );
        assert_eq!(
            in_frame(&turned, span, Vec3::new(0.0, 0.0, -2.0), half),
            0.0
        );
    }

    #[test]
    fn a_living_fires_glow_has_no_rim_and_no_ring() {
        let image = fire_halo_image();
        let (n, data) = (FIRE_HALO_PX, image.data.as_ref().unwrap());
        let alpha = |x: u32, y: u32| data[((y * n + x) * 4 + 3) as usize] as i32;
        // Gone well inside its card: nothing in its outer eighth all round.
        let band = n / 12;
        for i in 0..n {
            for j in 0..band {
                for (x, y) in [(i, j), (i, n - 1 - j), (j, i), (n - 1 - j, i)] {
                    assert_eq!(alpha(x, y), 0, "({x}, {y})");
                }
            }
        }
        // From its middle out it only ever falls, never by a step one
        // could see as a ring (an eighth of its most at the steepest, at
        // its very heart, behind the flame itself), and it is never strong
        // enough to hide the stone behind it.
        let mid = n / 2;
        let most = (FIRE_HALO_MOST * 255.0) as i32;
        assert!(alpha(mid, mid) <= most && alpha(mid, mid) > most * 8 / 10);
        for x in mid..n - 1 {
            let (a, b) = (alpha(x, mid), alpha(x + 1, mid));
            assert!(b <= a && a - b <= most / 8, "{a} then {b} at {x}");
        }
    }

    #[test]
    fn moonbeams_fall_from_the_grate_and_widen_to_the_floor() {
        // As wide as the grate at the top, wider at the floor; their fade
        // down to it is their picture's, in steps (`beam_image`).
        let shaft = shaft_cards(&ShaftSpec::moonbeam(Vec3::ZERO));
        let h = rig::at::GRATE_SIZE * 0.5;
        assert_eq!(shaft.positions.len(), 8, "two crossed cards");
        for (p, c) in shaft.positions.iter().zip(&shaft.colors) {
            let (across, y) = (p[0].abs().max(p[2].abs()), p[1]);
            let want = if y > 0.5 { h } else { level::SHAFT_FOOT * 0.5 };
            assert!((across - want).abs() < 1e-6, "{p:?}");
            assert_eq!(c[3], 1.0);
        }
        // One card across X and one across Z.
        let (xs, zs): (Vec<f32>, Vec<f32>) = shaft.positions.iter().map(|p| (p[0], p[2])).unzip();
        assert!(xs[..4].iter().all(|x| x.abs() > 0.1) && zs[..4].iter().all(|&z| z == 0.0));
        assert!(zs[4..].iter().all(|z| z.abs() > 0.1) && xs[4..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn a_moonbeam_keeps_its_colour_at_every_step_of_its_fade() {
        // What a moonbeam's material was set to before shafts took any
        // colour: the moon's, at 0.4 of its strength where it comes in,
        // `k` of the way to full.
        let old = |k: f32| {
            let c = rig::MOON.to_linear() * (0.4 * k);
            Color::LinearRgba(c.with_alpha(1.0))
        };
        let spec = ShaftSpec::moonbeam(Vec3::new(3.5, 0.0, 7.5));
        let shaft = Shaft {
            color: spec.color,
            strength: spec.strength,
            fade: spec.fade,
            lean: (spec.top - spec.bottom).xz(),
        };
        assert_eq!(shaft.lean, Vec2::ZERO, "it falls straight down");
        for step in 0..=16 {
            let k = step as f32 / 16.0;
            assert_eq!(shaft.color_at(k), old(k), "step {step}");
        }
        // And it fades over the same distances, in sixteenths: whole from
        // 1.75 cells off, gone within 0.75.
        for i in 0..=60 {
            let d = i as f32 * 0.05;
            let was = (smoothstep(0.75, 1.75, d) * 16.0).round() / 16.0;
            assert_eq!(shaft.left(Vec2::new(d * 0.6, d * 0.8)), was, "{d} off");
        }
        assert_eq!(shaft.left(Vec2::ZERO), 0.0);
        assert_eq!(shaft.left(Vec2::new(0.0, 3.0)), 1.0);
    }

    #[test]
    fn a_slanted_shaft_stands_along_its_slant_and_fades_about_its_axis() {
        let spec = ShaftSpec {
            top: Vec3::new(2.0, 2.0, 0.0),
            bottom: Vec3::ZERO,
            width_top: 0.4,
            width_bottom: 1.0,
            color: Color::WHITE,
            strength: 0.5,
            fade: (0.5, 1.0),
        };
        let cards = shaft_cards(&spec);
        // Every corner lies in one of two planes through its axis: the
        // upright one along its slant (z = 0), or the one across it.
        for p in &cards.positions {
            let p = Vec3::from_array(*p);
            let along_axis = p.dot(Vec3::new(1.0, 1.0, 0.0)) / 2.0;
            let off = p - Vec3::new(1.0, 1.0, 0.0) * along_axis;
            assert!(off.z.abs() < 1e-6 || (off.x.abs() < 0.6 && off.y.abs() < 1e-6));
        }
        let shaft = Shaft {
            color: spec.color,
            strength: spec.strength,
            fade: spec.fade,
            lean: (spec.top - spec.bottom).xz(),
        };
        // Under its top you are in it, as at its foot; beside its middle,
        // out of it.
        assert_eq!(shaft.left(Vec2::new(2.0, 0.0)), 0.0);
        assert_eq!(shaft.left(Vec2::new(1.0, 0.0)), 0.0);
        assert_eq!(shaft.left(Vec2::new(1.0, 1.5)), 1.0);
        assert_eq!(shaft.left(Vec2::new(3.5, 0.0)), 1.0);
    }

    /// The crypt's ghost light: its accent, a cold teal fire.
    fn ghost() -> Color {
        let accent = rig::motif(zrpg_core::Theme::Crypt).accent;
        assert_eq!(accent.kind, Kind::GhostLight);
        accent.color
    }

    /// A picture's distinct colours where it is opaque, and its alpha.
    fn painted(image: &Image) -> (Vec<[u8; 3]>, Vec<u8>) {
        let data = image.data.as_ref().unwrap();
        let mut colours: Vec<[u8; 3]> = data
            .chunks_exact(4)
            .filter(|p| p[3] > 0)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        colours.sort();
        colours.dedup();
        (colours, data.chunks_exact(4).map(|p| p[3]).collect())
    }

    #[test]
    fn cold_fires_burn_in_their_own_colours() {
        // The ghost light burns cold; torches and candles warm.
        assert!(is_cold(ghost()) && !is_cold(TORCH_COLOR) && !is_cold(rig::CANDLE));
        // The cold flame is the warm one's shape, each of its colours
        // repainted, the darkest (its tips) to the deep blue of the ramp,
        // the brightest (its core) to the ramp's cold white.
        let warm = textures::embedded(env::FLAME);
        let cold = cold_flame_image();
        let ((warm_colours, warm_alpha), (cold_colours, cold_alpha)) =
            (painted(&warm), painted(&cold));
        assert_eq!(warm_alpha, cold_alpha);
        assert_eq!(warm_colours.len(), cold_colours.len());
        assert!(cold_colours.contains(&COLD_RAMP[0]) && cold_colours.contains(&COLD_RAMP[2]));
        // Drawn for the ghost light, every part of it stays in the ghost's
        // family: blue and green above red, never the olive or muddy pink
        // a tint of the warm flame's red tips gave it.
        let tint = flame_color(ghost()).to_linear();
        for [r, g, b] in cold_colours {
            let c = Color::srgb_u8(r, g, b).to_linear();
            let (r, g, b) = (c.red * tint.red, c.green * tint.green, c.blue * tint.blue);
            assert!(g > r && b > r, "a ghost flame shows {r:.2} {g:.2} {b:.2}");
        }
    }

    /// Every halo of a fixture on a wall or in a corner, with its fixture.
    fn wall_halos() -> Vec<(Fixture, Vec3, f32)> {
        let east = zrpg_core::Facing::East;
        let mut out = Vec::new();
        for kind in Kind::ALL {
            let Some(mount) = [Mount::Wall(east), Mount::Corner(east)]
                .into_iter()
                .find(|&m| kind.fits(m))
            else {
                continue;
            };
            let mut fixture = Fixture::classic_torch(zrpg_core::GridPos::new(3, 4), east);
            (fixture.kind, fixture.mount) = (kind, mount);
            for part in parts(&fixture) {
                if let Part::Halo { at, radius } = part {
                    out.push((fixture, at, radius));
                }
            }
        }
        out
    }

    #[test]
    fn a_candle_clusters_glow_is_a_few_flat_rings() {
        // The stepped halo holds only its rings' levels (and nothing at
        // its rim), the plain one a smooth falloff of many.
        let levels = |image: &Image| -> std::collections::BTreeSet<u8> {
            image
                .data
                .as_ref()
                .unwrap()
                .chunks_exact(4)
                .map(|p| p[3])
                .collect()
        };
        let stepped = levels(&stepped_halo_image());
        assert!(stepped.len() <= STEPPED_RINGS as usize + 1, "{stepped:?}");
        assert!(stepped.contains(&0) && stepped.len() >= 3);
        assert!(levels(&halo_image()).len() > 30);
        // Its corners are clear: a card's edge never shows.
        let image = stepped_halo_image();
        let data = image.data.as_ref().unwrap();
        let n = STEPPED_PX as usize;
        for (x, y) in [(0, 0), (n - 1, 0), (0, n - 1), (n - 1, n - 1), (n / 2, 0)] {
            assert_eq!(data[(y * n + x) * 4 + 3], 0, "({x}, {y})");
        }
    }

    #[test]
    fn halos_never_cut_into_their_walls() {
        // Every halo round a light that stands out from its wall, seen from
        // all round: its glow, spread across as it turns to face you, stays
        // in front of the stone, and keeps at least half its size; seen
        // square on, it is whole.
        for (fixture, at, radius) in wall_halos() {
            let kind = fixture.kind;
            let walls = walls_beside(&fixture, at);
            if !halo_clears_its_walls(kind) {
                assert_eq!(walls, [None; 2], "{kind:?}");
                continue;
            }
            assert!(walls[0].is_some(), "{kind:?}: no wall beside its halo");
            for step in 0..72 {
                let yaw = step as f32 / 72.0 * std::f32::consts::TAU;
                let across = Quat::from_rotation_y(yaw) * Vec3::X;
                let (place, r) = clear_of_walls(at, radius, across, &walls);
                assert!((radius * 0.5 - 1e-5..=radius + 1e-5).contains(&r));
                for &(n, clear) in walls.iter().flatten() {
                    let from_wall = clear + (place - at).dot(n);
                    assert!(
                        from_wall + 1e-5 >= r * across.dot(n).abs(),
                        "{kind:?} at {yaw:.2}: its halo cuts into the wall"
                    );
                }
            }
            if let Mount::Wall(dir) = fixture.mount {
                let square_on = grid_dir(dir.right());
                assert_eq!(clear_of_walls(at, radius, square_on, &walls), (at, radius));
            }
        }
    }

    #[test]
    fn halos_stay_on_their_lights() {
        // Seen from all round, every halo by a wall stays on its light: its
        // middle never leaves the light's heart by more than a fifth of the
        // halo's drawn size, so it never floats beside it as a ball of
        // light. A window's halo stays whole and centred on its glass, and
        // a crystal's on its crystal, however the wall cuts them.
        for (fixture, at, radius) in wall_halos() {
            let kind = fixture.kind;
            let walls = walls_beside(&fixture, at);
            for step in 0..72 {
                let yaw = step as f32 / 72.0 * std::f32::consts::TAU;
                let across = Quat::from_rotation_y(yaw) * Vec3::X;
                let (place, r) = clear_of_walls(at, radius, across, &walls);
                let off = place.distance(at);
                assert!(
                    off <= r * 0.2,
                    "{kind:?} at {yaw:.2}: {off:.3} off its light"
                );
                if matches!(kind, Kind::ColdWindow | Kind::Crystal) {
                    assert_eq!((place, r), (at, radius), "{kind:?} at {yaw:.2}");
                }
            }
        }
        // A window's halo is on its glass, a crystal's on the crystal.
        for (fixture, at, _) in wall_halos() {
            if matches!(fixture.kind, Kind::ColdWindow | Kind::Crystal) {
                assert_eq!(at, fixture.anchor(), "{:?}", fixture.kind);
            }
        }
    }

    #[test]
    fn sconce_flames_stand_on_the_cup() {
        // The sconce picture's highest painted row is its cup's rim; the
        // flame picture's lowest, the flame's foot. A torch's flame stands
        // on the rim (within one of the flame's pixels), as do all three of
        // a sconce's candle flames, one sunk a little into the cup; all over
        // the cup, not beside it. Neither hangs down round the stem, nor
        // does the cup cross a flame's belly.
        let painted_rows = |image: &Image| {
            let (w, h) = (image.width() as usize, image.height() as usize);
            let data = image.data.as_ref().unwrap();
            let opaque = |x: usize, y: usize| data[(y * w + x) * 4 + 3] > 0;
            let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| opaque(x, y))).collect();
            let top = rows[0];
            let cols: Vec<usize> = (0..w).filter(|&x| opaque(x, top)).collect();
            (
                top,
                *rows.last().unwrap(),
                (w, h),
                (cols[0], *cols.last().unwrap()),
            )
        };
        let (rim_row, _, (sconce_w, sconce_h), (cup_l, cup_r)) =
            painted_rows(&textures::embedded(env::SCONCE.color));
        let (_, foot_row, (_, flame_h), _) = painted_rows(&textures::embedded(env::FLAME));
        let east = zrpg_core::Facing::East;
        for kind in [Kind::WallTorch, Kind::Candles] {
            let mut fixture = Fixture::classic_torch(zrpg_core::GridPos::new(3, 4), east);
            fixture.kind = kind;
            let foot = rig::sconce_foot(cell_center(fixture.cell), grid_dir(east));
            let size = level::SCONCE_SIZE;
            let rim = foot.y + size.y * (1.0 - rim_row as f32 / sconce_h as f32);
            assert!((rim - (foot.y + size.y * level::SCONCE_RIM)).abs() < 1e-5);
            // The cup, across the wall, from the middle of the sconce.
            let cup = [cup_l, cup_r + 1].map(|c| size.x * (c as f32 / sconce_w as f32 - 0.5));
            let cup_depth = size.y * 3.0 / sconce_h as f32;
            let flames: Vec<(Vec3, f32)> = parts(&fixture)
                .into_iter()
                .filter_map(|p| match p {
                    Part::Flame { at, size, .. } => Some((at, size)),
                    _ => None,
                })
                .collect();
            assert!(!flames.is_empty());
            // Where the flame picture's foot is, down from its middle.
            let picture_foot = (foot_row + 1) as f32 / flame_h as f32 - 0.5;
            assert!((rig::at::FLAME_BASE - FLAME_SIZE.y * picture_foot).abs() < 1e-6);
            for (at, scale) in flames {
                let pixel = FLAME_SIZE.y * scale / flame_h as f32;
                let flame_foot = at.y - FLAME_SIZE.y * scale * picture_foot;
                assert!(
                    flame_foot <= rim + pixel && flame_foot >= rim - cup_depth * 0.5,
                    "{kind:?}: its foot at {flame_foot:.3}, the rim at {rim:.3}"
                );
                if kind == Kind::WallTorch {
                    assert!((flame_foot - rim).abs() <= pixel, "{kind:?}");
                }
                let across = (at - foot).dot(grid_dir(east.right()));
                assert!(
                    (cup[0]..=cup[1]).contains(&across),
                    "{kind:?}: a flame beside the cup ({across:.3}, cup {cup:?})"
                );
            }
        }
    }

    #[test]
    fn ledge_flames_stand_on_their_wicks() {
        // A candle ledge's flames: one to a candle, each with its foot on
        // its candle's top, over the ledge and no wider than it, and far
        // enough out that a flame turning to face you never cuts into the
        // wall behind it. Only one of them crackles.
        let north = zrpg_core::Facing::North;
        let mut fixture = Fixture::classic_torch(zrpg_core::GridPos::new(3, 4), north);
        fixture.kind = Kind::CandleLedge;
        let wall = cell_center(fixture.cell) + grid_dir(north) * 0.5;
        let flames: Vec<(Vec3, f32, bool)> = parts(&fixture)
            .into_iter()
            .filter_map(|p| match p {
                Part::Flame {
                    at, size, crackles, ..
                } => Some((at, size, crackles)),
                _ => None,
            })
            .collect();
        assert_eq!(flames.len(), rig::at::LEDGE_CANDLES.len());
        assert_eq!(flames.iter().filter(|f| f.2).count(), 1);
        for ((at, size, _), (along, tall, flame)) in flames.iter().zip(rig::at::LEDGE_CANDLES) {
            assert_eq!(*size, flame);
            let foot = at.y - rig::at::FLAME_BASE * size;
            assert!((foot - (rig::at::LEDGE_TOP + tall)).abs() < 1e-5, "{foot}");
            let out = (wall - *at).dot(grid_dir(north));
            assert!((out - rig::at::LEDGE_CANDLES_OUT).abs() < 1e-5);
            assert!(out > FLAME_SIZE.x * size * 0.5, "a flame cuts its wall");
            assert!(out < rig::at::LEDGE_DEPTH, "a flame hangs off the ledge");
            let across = (*at - wall).dot(grid_dir(north.right()));
            assert!((across - along).abs() < 1e-5);
            assert!(across.abs() + rig::at::CANDLE_WIDTH * 0.5 < rig::at::LEDGE_WIDTH * 0.5);
        }
        // The fixture's heart is its tallest candle's flame.
        let tallest = flames.iter().map(|f| f.0.y).fold(0.0, f32::max);
        assert!((fixture.anchor().y - tallest).abs() < 1e-5);
    }

    #[test]
    fn flames_tonemap_to_near_white_at_their_core() {
        // The flame picture's core, tinted for each place's fire and drawn
        // hot, then Reinhard on luminance (as the camera does it): at least
        // L* 88 (luminance 0.72), the look brief's near-white, even for the
        // ember deep's deep orange fire, and cold fires' own core.
        let fires = zrpg_core::Theme::ALL
            .map(|theme| Look::stage(theme).torch)
            .into_iter()
            .chain([Look::DUNGEON.torch, rig::CANDLE, ghost()]);
        for fire in fires {
            let [r, g, b] = if is_cold(fire) {
                COLD_RAMP[2]
            } else {
                [255, 246, 200]
            };
            let core = Color::srgb_u8(r, g, b).to_linear();
            let tint = flame_color(fire).to_linear();
            let hot = LinearRgba::rgb(
                core.red * tint.red,
                core.green * tint.green,
                core.blue * tint.blue,
            );
            let l = hot.luminance();
            let shown = (l / (1.0 + l)).min(1.0);
            assert!(
                shown >= 0.72,
                "{fire:?}: a flame's core shows at {shown:.2}"
            );
        }
    }

    #[test]
    fn no_card_floats_before_your_eyes() {
        // Standing in a fixture's cell, wherever the eye swings as you
        // turn, nothing it draws hangs in the view right in front of you:
        // every flame, crystal and halo keeps 0.3 from the cell's centre
        // (against its wall, or out in its corner), unless it hangs
        // overhead, above the top of the view. (A moonbeam fades out
        // instead, `SHAFT_FADE`.)
        use crate::view::{EYE_BACK, EYE_HEIGHT, FOV_DEGREES};
        let top = (FOV_DEGREES.to_radians() * 0.5).tan();
        for kind in Kind::ALL {
            let mount = [
                Mount::Wall(zrpg_core::Facing::East),
                Mount::Corner(zrpg_core::Facing::East),
                Mount::Floor,
                Mount::Ceiling,
            ]
            .into_iter()
            .find(|&m| kind.fits(m))
            .expect("every kind fits one way");
            let mut fixture =
                Fixture::classic_torch(zrpg_core::GridPos::new(3, 4), Default::default());
            (fixture.kind, fixture.mount) = (kind, mount);
            let centre = cell_center(fixture.cell);
            for part in parts(&fixture) {
                let at = match part {
                    Part::Flame { at, .. } | Part::Crystal { at } | Part::Halo { at, .. } => at,
                    Part::Shaft { .. } => continue,
                };
                let off = (at - centre).xz().length();
                let overhead = (at.y - EYE_HEIGHT) / (EYE_BACK + off) > top;
                assert!(
                    off >= 0.3 || overhead,
                    "{kind:?}: {part:?} before your eyes"
                );
            }
        }
    }

    #[test]
    fn the_crystal_stands_on_its_foot() {
        let image = crystal_image();
        let data = image.data.unwrap();
        let alpha = |x: usize, y: usize| data[(y * 16 + x) * 4 + 3];
        // Solid along the bottom row under the front shard, clear in the
        // top corners.
        assert_eq!(alpha(9, 23), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(15, 0), 0);
    }

    #[test]
    fn a_way_on_is_lit_for_the_eye_that_sees_it() {
        use crate::beyond::{Eyes, LAYER};
        // Two arches' glimpses at the same spot: this floor's, a step from
        // you, and the next floor's, down a long line from the eye beyond.
        let mut world = World::new();
        world.init_resource::<Time>();
        let mut materials = Assets::<StandardMaterial>::default();
        let (here, next) = (
            materials.add(StandardMaterial::default()),
            materials.add(StandardMaterial::default()),
        );
        world.insert_resource(materials);
        world.insert_resource(Eyes {
            main: Some(Transform::from_xyz(0.0, 0.0, 1.0)),
            beyond: Some(Transform::from_xyz(0.0, 0.0, 9.0)),
            ..default()
        });
        world.spawn((PlayerCamera, GlobalTransform::from_xyz(0.0, 0.0, 1.0)));
        let card = || ThresholdCard {
            at: Vec3::ZERO,
            near: (1.0, 0.25),
            far: (8.0, 1.0),
        };
        world.spawn((card(), MeshMaterial3d(here.clone())));
        world.spawn((
            card(),
            MeshMaterial3d(next.clone()),
            RenderLayers::layer(LAYER),
        ));
        world.run_system_cached(breathe).unwrap();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let lit = |m| materials.get(m).unwrap().base_color.to_linear().red;
        assert!((lit(&here) / lit(&next) - 0.25).abs() < 1e-3);
    }

    /// The light from beyond every arch breathes, and only breathes: one
    /// slow swell and ebb of a few percent, a 7 to 9 second breath, in
    /// step and the same in every place (its arch light, wherever a stage
    /// plans one, and the glimpse it lights); never a flame's flicker.
    #[test]
    fn the_light_from_beyond_breathes_one_rhythm_everywhere() {
        let (hz, depth) = THRESHOLD_BREATH;
        assert!((7.0..=9.0).contains(&(1.0 / hz)), "{}", 1.0 / hz);
        assert!(depth > 0.0 && depth <= 0.05, "{depth}");
        assert_eq!(breath_of(Kind::Arch), THRESHOLD_BREATH);
        assert_eq!(Kind::Arch.motion(), rig::Motion::Breath);
        let b = threshold_breath();
        assert_eq!((b.hz, b.depth), THRESHOLD_BREATH);
        // Slow: from one frame to the next it moves by a hair; over a
        // breath it spans its depth either way, and comes back.
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for i in 0..(60.0 / hz) as usize {
            let t = i as f32 / 60.0;
            let (a, c) = (b.factor(t), b.factor(t + 1.0 / 60.0));
            assert!((c - a).abs() < 0.001, "{t}");
            (lo, hi) = (lo.min(a), hi.max(a));
        }
        assert!((lo - (1.0 - depth)).abs() < 1e-3 && (hi - (1.0 + depth)).abs() < 1e-3);
        assert!((b.factor(3.0) - b.factor(3.0 + 1.0 / hz)).abs() < 1e-4);
        // Every stage's arch light breathes so, whatever the place.
        let params = zrpg_core::dungeon::GenParams::default();
        let mut arches = 0;
        for run in 0..4 {
            for depth in [3, 8, 13, 18, 23, 28] {
                let floor = zrpg_core::Floor::for_depth(run, depth, &params);
                let theme = floor.stage.expect("a stage").theme;
                let seed = rig::floor_seed(run, depth);
                for f in rig::plan(&floor, seed, theme)
                    .iter()
                    .filter(|f| f.kind == Kind::Arch)
                {
                    arches += 1;
                    assert_eq!(f.kind.motion(), rig::Motion::Breath, "{theme:?}");
                }
            }
        }
        assert!(arches >= 20, "{arches}");
    }
}
