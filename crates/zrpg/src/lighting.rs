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
//! your hand is set by the place's [`Look`]. Sources are brighter than
//! anything they light: flames, crystals and window glass are drawn several
//! times over their painted values, so their cores reach near-white once
//! tonemapped, and each wears a soft halo, an additive card that fades into
//! the haze with distance.

use bevy::light::NotShadowCaster;
use bevy::light::cluster::GlobalClusterSettings;
use bevy::pbr::FogFalloff;
use bevy::prelude::*;

use crate::atmosphere::Look;
use crate::level::{self, cell_center, grid_dir, smoothstep};
use crate::rig::{self, Fixture, Kind, Mount};
use crate::textures::{self, env};
use crate::view::PlayerCamera;
use crate::{Frame, Run};

pub const TORCH_COLOR: Color = Color::srgb(1.0, 0.84, 0.64);
/// Cool shadows against warm torchlight.
pub const AMBIENT_COLOR: Color = Color::srgb(0.72, 0.78, 0.88);
const FLAME_SIZE: Vec2 = Vec2::new(0.13, 0.2);
/// Fire outshines whatever it lights: flames burn at this many times their
/// painted colour (linear), so their cores tonemap to near-white.
const FLAME_HDR: f32 = 6.0;
/// A crystal card's size (its picture is 16 x 24), and how far over its
/// colour it glows.
const CRYSTAL_SIZE: Vec2 = Vec2::new(rig::at::CRYSTAL_HEIGHT * 2.0 / 3.0, rig::at::CRYSTAL_HEIGHT);
const CRYSTAL_HDR: f32 = 3.0;
/// Window glass: the night sky, bright and cold.
const WINDOW_HDR: f32 = 3.5;
/// A moonbeam's strength where it leaves its grate (it fades to nothing at
/// the floor)...
const SHAFT_STRENGTH: f32 = 0.3;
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
/// The halo texture's size, in pixels.
const HALO_PX: u32 = 32;

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (load_assets, cluster_on_the_cpu))
            .add_systems(PostStartup, light_hand_torch)
            .add_systems(
                Update,
                (flicker, breathe, animate_flames, fade_shafts).in_set(Frame::Present),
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
#[derive(Resource)]
pub struct TorchAssets {
    flame_mesh: Handle<Mesh>,
    flame_image: Handle<Image>,
    /// Plain torches' flames, in the place's torch colour.
    flame_material: Handle<StandardMaterial>,
    crystal_mesh: Handle<Mesh>,
    crystal_image: Handle<Image>,
    /// A unit card, scaled to each halo's size.
    halo_mesh: Handle<Mesh>,
    halo_image: Handle<Image>,
    /// Plain torches' halo, in the place's torch colour.
    torch_halo: Handle<StandardMaterial>,
    /// A moonbeam's crossed cards (`level::shaft_mesh`) and the picture
    /// across them.
    shaft_mesh: Handle<Mesh>,
    beam_image: Handle<Image>,
}

/// The torch in your hand (a child of the camera).
#[derive(Component)]
pub struct HandTorchLight;

/// A soft glow around a light: it turns to the camera, moves with its light
/// and fades into the haze with distance.
#[derive(Component)]
pub struct Halo {
    radius: f32,
    phase: f32,
    motion: Motion,
}

/// How bright the torch in your hand burns right now, around 1.0; the
/// sword in the HUD flickers with it.
pub fn hand_torch_flicker(t: f32) -> f32 {
    Flicker {
        base: 1.0,
        phase: 0.0,
        recolour: false,
    }
    .factor(t)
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
}

impl Flicker {
    /// A few out-of-step sines read as fire, without any randomness.
    fn factor(&self, t: f32) -> f32 {
        let p = self.phase;
        1.0 + 0.07 * (t * 7.3 + p).sin()
            + 0.05 * (t * 13.1 + p * 1.7).sin()
            + 0.03 * (t * 23.9 + p * 2.9).sin()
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

/// How a breathing kind of fixture breathes: (breaths a second, depth).
fn breath_of(kind: Kind) -> (f32, f32) {
    match kind {
        // A slow pulse.
        Kind::LavaVent => (0.12, 0.3),
        Kind::GhostLight => (0.23, 0.25),
        _ => (0.17, 0.12),
    }
}

/// A flame card: it turns to face you and dances.
#[derive(Component)]
pub struct Flame {
    phase: f32,
    /// Its size against a torch's flame.
    size: f32,
    /// How fast it dances against fire (a ghost light wavers slowly).
    pace: f32,
    /// Whether it crackles (only fire does, and only one flame of a pair).
    crackles: bool,
}

impl Flame {
    pub fn crackles(&self) -> bool {
        self.crackles
    }
}

/// A card that turns to face you and holds still: a crystal.
#[derive(Component)]
struct Card;

/// A moonbeam under a grate, fading out as you come near (`SHAFT_FADE`).
#[derive(Component)]
struct Shaft;

fn load_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let halo_image = images.add(halo_image());
    let torch_halo = materials.add(halo_material(&halo_image, TORCH_COLOR));
    let flame_image = images.add(textures::embedded(env::FLAME));
    let flame_material = materials.add(flame_material(&flame_image, TORCH_COLOR));
    commands.insert_resource(TorchAssets {
        halo_mesh: meshes.add(Rectangle::new(1.0, 1.0)),
        halo_image,
        torch_halo,
        flame_mesh: meshes.add(Rectangle::new(FLAME_SIZE.x, FLAME_SIZE.y)),
        flame_image,
        flame_material,
        crystal_mesh: meshes.add(Rectangle::new(CRYSTAL_SIZE.x, CRYSTAL_SIZE.y)),
        crystal_image: images.add(crystal_image()),
        shaft_mesh: meshes.add(level::shaft_mesh()),
        beam_image: images.add(beam_image()),
    });
}

/// The flame's colour for a fire burning `color`: the flame picture is
/// painted in the classic fire's colours, so it is tinted by how far
/// `color` is from them, and drawn hot (`FLAME_HDR`).
fn flame_color(color: Color) -> Color {
    let (c, base) = (color.to_linear(), TORCH_COLOR.to_linear());
    let k = FLAME_HDR;
    Color::linear_rgb(
        c.red / base.red * k,
        c.green / base.green * k,
        c.blue / base.blue * k,
    )
}

/// Fire makes its own light: unlit, and it shines through the fog like a
/// beacon at the end of a corridor.
fn flame_material(image: &Handle<Image>, color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: flame_color(color),
        base_color_texture: Some(image.clone()),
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

/// A moonbeam: additive, soft at both sides (its picture) and fading
/// toward the floor (its mesh's alpha). It stays in the fog, whose dark
/// haze takes far beams away. Each has its own, faded as you near it.
fn shaft_material(image: &Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: shaft_color(1.0),
        base_color_texture: Some(image.clone()),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    }
}

/// A moonbeam's colour, `k` of the way to its full strength.
fn shaft_color(k: f32) -> Color {
    let c = rig::MOON.to_linear() * (SHAFT_STRENGTH * k);
    Color::LinearRgba(c.with_alpha(1.0))
}

/// Across a beam of light: nothing at either side, full in the middle.
/// White, with the light in its alpha.
fn beam_image() -> Image {
    let n = 32;
    let row: Vec<u8> = (0..n)
        .flat_map(|x| {
            let u = (x as f32 + 0.5) / n as f32;
            let k = (1.0 - (u * 2.0 - 1.0).abs()).powf(1.5);
            [255, 255, 255, (k * 255.0) as u8]
        })
        .collect();
    rgba_image(n, 2, row.repeat(2))
}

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
    halo(parent, assets, material, at, radius, phase, motion);
}

fn halo(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    material: Handle<StandardMaterial>,
    at: Vec3,
    radius: f32,
    phase: f32,
    motion: Motion,
) {
    parent.spawn((
        Halo {
            radius,
            phase,
            motion,
        },
        Mesh3d(assets.halo_mesh.clone()),
        MeshMaterial3d(material),
        Transform::from_translation(at).with_scale(Vec3::splat(radius * 2.0)),
        NotShadowCaster,
    ));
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
                radius: 0.05,
                shadow_maps_enabled: false,
                ..default()
            },
            Flicker {
                base: torch.lumens,
                phase: 0.0,
                recolour: true,
            },
            Transform::from_translation(torch.held_at),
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
            // Two small flames side by side, one a little lower.
            let along = match fixture.mount {
                Mount::Wall(dir) | Mount::Corner(dir) => grid_dir(dir.right()),
                Mount::Floor | Mount::Ceiling => Vec3::X,
            };
            vec![
                flame(at - along * 0.045 - Vec3::Y * 0.03, 0.5, 1.2, true),
                flame(at + along * 0.045 - Vec3::Y * 0.045, 0.5, 1.2, false),
                halo(at - Vec3::Y * 0.04, 0.16),
            ]
        }
        Kind::Brazier => vec![flame(at, 1.5, 0.9, true), halo(at + Vec3::Y * 0.04, 0.28)],
        // A small flame inside the cage: the lantern's hot core.
        Kind::CeilingLantern => vec![flame(at, 0.5, 1.0, false), halo(at, 0.16)],
        Kind::GhostLight => vec![flame(at, 0.9, 0.3, false), halo(at, GHOST_HALO_RADIUS)],
        Kind::Crystal => vec![Part::Crystal { at }, halo(at, 0.3)],
        Kind::ColdWindow => vec![halo(at, WINDOW_HALO_RADIUS)],
        // The vent's rock glows by itself.
        Kind::LavaVent => Vec::new(),
        Kind::MoonGrate => vec![Part::Shaft {
            at: cell_center(fixture.cell),
        }],
    }
}

/// A fixture's flames, crystal, glow and light, as children of the level
/// (its solid parts are the level's own geometry). `phase` sets it out of
/// step with its neighbours.
pub fn spawn_fixture(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
    fixture: &Fixture,
    phase: f32,
) {
    let light = &fixture.light;
    // A plain torch burns the place's colour, in the shared materials; a
    // motif light keeps its own.
    let (flame_material, halo_material) = if light.recolour {
        (assets.flame_material.clone(), assets.torch_halo.clone())
    } else {
        (
            materials.add(flame_material(&assets.flame_image, light.color)),
            materials.add(halo_material(&assets.halo_image, light.color)),
        )
    };
    let motion = match fixture.kind.motion() {
        rig::Motion::Flicker => Motion::Flicker,
        rig::Motion::Steady => Motion::Steady,
        rig::Motion::Breath => {
            let (hz, depth) = breath_of(fixture.kind);
            Motion::Breath(Breath {
                lumens: light.lumens,
                phase,
                hz,
                depth,
            })
        }
    };
    for part in parts(fixture) {
        match part {
            Part::Flame {
                at,
                size,
                pace,
                crackles,
            } => {
                parent.spawn((
                    Flame {
                        phase,
                        size,
                        pace,
                        crackles,
                    },
                    Mesh3d(assets.flame_mesh.clone()),
                    MeshMaterial3d(flame_material.clone()),
                    Transform::from_translation(at).with_scale(Vec3::splat(size)),
                ));
            }
            Part::Crystal { at } => {
                let color = light.color.to_linear() * CRYSTAL_HDR;
                parent.spawn((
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
            }
            Part::Halo { at, radius } => {
                halo(
                    parent,
                    assets,
                    halo_material.clone(),
                    at,
                    radius,
                    phase,
                    motion,
                );
            }
            Part::Shaft { at } => {
                parent.spawn((
                    Shaft,
                    Mesh3d(assets.shaft_mesh.clone()),
                    MeshMaterial3d(materials.add(shaft_material(&assets.beam_image))),
                    Transform::from_translation(at),
                    NotShadowCaster,
                ));
            }
        }
    }
    let place = Transform::from_translation(fixture.light_at());
    let mut lamp = match light.cone {
        // Spots shine down: from the ceiling straight down, from a window
        // down into the room.
        Some(cone) => {
            let dir = fixture.light_dir();
            let up = if dir.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
            parent.spawn((
                SpotLight {
                    color: light.color,
                    intensity: light.lumens,
                    range: light.range,
                    radius: 0.05,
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
                intensity: light.lumens,
                range: light.range,
                radius: 0.05,
                shadow_maps_enabled: false,
                ..default()
            },
            place,
        )),
    };
    match motion {
        Motion::Flicker => {
            lamp.insert(Flicker {
                base: light.lumens,
                phase,
                recolour: light.recolour,
            });
        }
        Motion::Breath(breath) => {
            lamp.insert(breath);
        }
        Motion::Steady => {}
    }
}

#[allow(clippy::type_complexity)]
fn flicker(
    time: Res<Time>,
    run: Res<Run>,
    assets: Res<TorchAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut points: Query<(&Flicker, &mut PointLight, Has<HandTorchLight>)>,
    mut spots: Query<(&Flicker, &mut SpotLight)>,
    mut held: Query<&mut Transform, With<HandTorchLight>>,
) {
    let t = time.elapsed_secs();
    // The dead see no torchlight.
    let fade = if run.player.is_alive() { 1.0 } else { 0.35 };
    // Each place burns its own colour, and sizes and holds the torch in
    // your hand its own way.
    let look = Look::of(&run.floor);
    let color = look.torch;
    for (f, mut light, hand) in &mut points {
        let base = if hand { look.hand_torch.lumens } else { f.base };
        light.intensity = base * f.factor(t) * fade;
        if hand && light.range != look.hand_torch.range {
            light.range = look.hand_torch.range;
        }
        if f.recolour && light.color != color {
            light.color = color;
        }
    }
    for mut tf in &mut held {
        if tf.translation != look.hand_torch.held_at {
            tf.translation = look.hand_torch.held_at;
        }
    }
    for (f, mut light) in &mut spots {
        light.intensity = f.base * f.factor(t) * fade;
    }
    // Plain torches' halos and flames burn in the same colour.
    let halo = halo_material(&assets.halo_image, color).base_color;
    if materials
        .get(&assets.torch_halo)
        .is_some_and(|m| m.base_color != halo)
        && let Some(mut m) = materials.get_mut(&assets.torch_halo)
    {
        m.base_color = halo;
    }
    let flame = flame_color(color);
    if materials
        .get(&assets.flame_material)
        .is_some_and(|m| m.base_color != flame)
        && let Some(mut m) = materials.get_mut(&assets.flame_material)
    {
        m.base_color = flame;
    }
}

/// Lava, ghost lights and crystals swell and fade, slowly and out of step.
fn breathe(
    time: Res<Time>,
    mut points: Query<(&Breath, &mut PointLight)>,
    mut spots: Query<(&Breath, &mut SpotLight)>,
) {
    let t = time.elapsed_secs();
    for (b, mut light) in &mut points {
        light.intensity = b.lumens * b.factor(t);
    }
    for (b, mut light) in &mut spots {
        light.intensity = b.lumens * b.factor(t);
    }
}

/// Moonbeams fade out as you near them (`SHAFT_FADE`), in steps, so a
/// beam's material changes only now and then as you walk.
fn fade_shafts(
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    shafts: Query<(&GlobalTransform, &MeshMaterial3d<StandardMaterial>), With<Shaft>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let eye = cam.translation().xz();
    for (at, material) in &shafts {
        let d = at.translation().xz().distance(eye);
        let k = (smoothstep(SHAFT_FADE.0, SHAFT_FADE.1, d) * 16.0).round() / 16.0;
        let color = shaft_color(k);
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
#[allow(clippy::type_complexity)]
fn animate_flames(
    time: Res<Time>,
    run: Res<Run>,
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    mut flames: Query<(&Flame, &mut Transform), (Without<Halo>, Without<Card>)>,
    mut cards: Query<&mut Transform, (With<Card>, Without<Halo>, Without<Flame>)>,
    mut halos: Query<(&Halo, &mut Transform, &GlobalTransform), (Without<Flame>, Without<Card>)>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let (_, rotation, eye) = cam.to_scale_rotation_translation();
    let (yaw, _, _) = rotation.to_euler(EulerRot::YXZ);
    let t = time.elapsed_secs();
    let density = match Look::of(&run.floor).fog {
        FogFalloff::ExponentialSquared { density } | FogFalloff::Exponential { density } => density,
        _ => 0.0,
    };
    for (halo, mut tf, at) in &mut halos {
        let swell = match halo.motion {
            Motion::Flicker => Flicker {
                base: 1.0,
                phase: halo.phase,
                recolour: false,
            }
            .factor(t),
            Motion::Breath(b) => b.factor(t),
            Motion::Steady => 1.0,
        };
        let d = at.translation().distance(eye);
        let haze = (-(d * density).powi(2)).exp().powf(0.6);
        tf.rotation = Quat::from_rotation_y(yaw);
        tf.scale = Vec3::splat(halo.radius * 2.0 * swell * haze);
    }
    for mut tf in &mut cards {
        tf.rotation = Quat::from_rotation_y(yaw);
    }
    for (flame, mut tf) in &mut flames {
        let f = Flicker {
            base: 1.0,
            phase: flame.phase,
            recolour: false,
        };
        let pace = flame.pace;
        let stretch = f.factor(t * 1.3 * pace);
        tf.rotation = Quat::from_rotation_y(yaw)
            * Quat::from_rotation_z(0.06 * (t * 5.0 * pace + flame.phase).sin());
        tf.scale = Vec3::new(2.0 - stretch, stretch, 1.0) * flame.size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flames_tonemap_to_near_white_at_their_core() {
        // The flame picture's core, tinted for each place's fire and drawn
        // hot, then Reinhard on luminance (as the camera does it): at least
        // L* 88 (luminance 0.72), the look brief's near-white, even for the
        // ember deep's deep orange fire.
        let core = Color::srgb_u8(255, 246, 200).to_linear();
        let fires = zrpg_core::Theme::ALL
            .map(|theme| Look::stage(theme).torch)
            .into_iter()
            .chain([Look::DUNGEON.torch, rig::CANDLE]);
        for fire in fires {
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
}
