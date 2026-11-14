//! Light. The player carries a torch, and some walls hold torches in
//! sconces; all of them flicker. The classic surfaces have normal and
//! roughness maps, so as the light moves it rakes across block edges, joints
//! and carvings; the stages' painted kits carry their relief in the paint
//! itself (base colour only, as the kit contract asks) and differ only in
//! roughness, so grids of tiles catch the light more than rough rock.
//!
//! Everything else stays cheap: no shadow maps, a handful of point lights per
//! floor, and a dim fill so unlit corners never go fully black. How bright
//! each light is follows the light model in `atmosphere.rs`; the torch in
//! your hand is set by the place's [`Look`]. Flames wear a soft halo, an
//! additive card that fades into the haze with distance.

use bevy::light::NotShadowCaster;
use bevy::pbr::FogFalloff;
use bevy::prelude::*;

use crate::atmosphere::Look;
use crate::level::Torch;
use crate::textures::{self, env};
use crate::view::PlayerCamera;
use crate::{Frame, Run};

pub const TORCH_COLOR: Color = Color::srgb(1.0, 0.84, 0.64);
/// The player's torch: held low, to the right and a little ahead, so it
/// lights the floor and the walls beside you, not the ceiling above, and
/// rakes across what is in front rather than hitting it flat. How bright and
/// how far: `Look::hand_torch`.
const HAND_TORCH_OFFSET: Vec3 = Vec3::new(0.28, -0.15, -0.28);
const WALL_TORCH_LUMENS: f32 = 6_000.0;
const WALL_TORCH_RANGE: f32 = 4.5;
/// The light sits a little in front of the flame so its own wall is lit at
/// a grazing angle, which shows the stonework best.
const WALL_TORCH_STANDOFF: f32 = 0.15;
/// Cool shadows against warm torchlight.
pub const AMBIENT_COLOR: Color = Color::srgb(0.72, 0.78, 0.88);
const FLAME_SIZE: Vec2 = Vec2::new(0.13, 0.2);
/// A wall torch's halo: its radius, and how strongly it glows in the
/// torch's colour.
const TORCH_HALO_RADIUS: f32 = 0.16;
const HALO_STRENGTH: f32 = 0.35;
/// The halo texture's size, in pixels.
const HALO_PX: u32 = 32;

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_assets)
            .add_systems(PostStartup, light_hand_torch)
            .add_systems(Update, (flicker, animate_flames).in_set(Frame::Present));
    }
}

/// Shared meshes and materials for torch flames and halos.
#[derive(Resource)]
pub struct TorchAssets {
    flame_mesh: Handle<Mesh>,
    flame_material: Handle<StandardMaterial>,
    /// A unit card, scaled to each halo's size.
    halo_mesh: Handle<Mesh>,
    halo_image: Handle<Image>,
    /// The wall torches' halo, in the place's torch colour.
    torch_halo: Handle<StandardMaterial>,
}

/// The torch in your hand (a child of the camera).
#[derive(Component)]
pub struct HandTorchLight;

/// A soft glow around a light: it turns to the camera, breathes with the
/// flicker, and fades into the haze with distance.
#[derive(Component)]
pub struct Halo {
    radius: f32,
    phase: f32,
}

/// How bright the torch in your hand burns right now, around 1.0; the
/// sword in the HUD flickers with it.
pub fn hand_torch_flicker(t: f32) -> f32 {
    Flicker {
        base: 1.0,
        phase: 0.0,
    }
    .factor(t)
}

/// Wobbles a light's intensity (and a flame's height) around `base`.
#[derive(Component)]
struct Flicker {
    base: f32,
    phase: f32,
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

#[derive(Component)]
pub struct Flame {
    phase: f32,
}

fn load_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let halo_image = images.add(halo_image());
    let torch_halo = materials.add(halo_material(&halo_image, TORCH_COLOR));
    commands.insert_resource(TorchAssets {
        halo_mesh: meshes.add(Rectangle::new(1.0, 1.0)),
        halo_image,
        torch_halo,
        flame_mesh: meshes.add(Rectangle::new(FLAME_SIZE.x, FLAME_SIZE.y)),
        // Fire makes its own light: unlit, and it shines through the fog
        // like a beacon at the end of a corridor.
        flame_material: materials.add(StandardMaterial {
            base_color_texture: Some(images.add(textures::embedded(env::FLAME))),
            unlit: true,
            fog_enabled: false,
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: None,
            ..default()
        }),
    });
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
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: n,
            height: n,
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

/// A halo of `radius` around `at`, in `color`: for lights other than wall
/// torches (whose halo follows the place's torch colour).
pub fn spawn_halo(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
    at: Vec3,
    radius: f32,
    color: Color,
    phase: f32,
) {
    parent.spawn((
        Halo { radius, phase },
        Mesh3d(assets.halo_mesh.clone()),
        MeshMaterial3d(materials.add(halo_material(&assets.halo_image, color))),
        Transform::from_translation(at).with_scale(Vec3::splat(radius * 2.0)),
        NotShadowCaster,
    ));
}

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
            },
            Transform::from_translation(HAND_TORCH_OFFSET),
        ));
    }
}

/// A wall torch's flame and light, as children of the level.
pub fn spawn_wall_torch(
    parent: &mut ChildSpawnerCommands,
    assets: &TorchAssets,
    torch: &Torch,
    phase: f32,
) {
    parent.spawn((
        Flame { phase },
        Mesh3d(assets.flame_mesh.clone()),
        MeshMaterial3d(assets.flame_material.clone()),
        Transform::from_translation(torch.flame),
    ));
    parent.spawn((
        Halo {
            radius: TORCH_HALO_RADIUS,
            phase,
        },
        Mesh3d(assets.halo_mesh.clone()),
        MeshMaterial3d(assets.torch_halo.clone()),
        Transform::from_translation(torch.flame).with_scale(Vec3::splat(TORCH_HALO_RADIUS * 2.0)),
        NotShadowCaster,
    ));
    parent.spawn((
        PointLight {
            color: TORCH_COLOR,
            intensity: WALL_TORCH_LUMENS,
            range: WALL_TORCH_RANGE,
            radius: 0.05,
            shadow_maps_enabled: false,
            ..default()
        },
        Flicker {
            base: WALL_TORCH_LUMENS,
            phase,
        },
        Transform::from_translation(torch.flame + torch.facing * WALL_TORCH_STANDOFF),
    ));
}

fn flicker(
    time: Res<Time>,
    run: Res<Run>,
    assets: Res<TorchAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut lights: Query<(&Flicker, &mut PointLight, Has<HandTorchLight>)>,
) {
    let t = time.elapsed_secs();
    // The dead see no torchlight.
    let fade = if run.player.is_alive() { 1.0 } else { 0.35 };
    // Each place burns its own colour, and sizes the torch in your hand.
    let look = Look::of(&run.floor);
    let color = look.torch;
    for (f, mut light, hand) in &mut lights {
        let base = if hand { look.hand_torch.lumens } else { f.base };
        light.intensity = base * f.factor(t) * fade;
        if hand && light.range != look.hand_torch.range {
            light.range = look.hand_torch.range;
        }
        if light.color != color {
            light.color = color;
        }
    }
    // Wall torches' halos burn in the same colour.
    let halo = halo_material(&assets.halo_image, color).base_color;
    if materials
        .get(&assets.torch_halo)
        .is_some_and(|m| m.base_color != halo)
        && let Some(mut m) = materials.get_mut(&assets.torch_halo)
    {
        m.base_color = halo;
    }
    // Flames are drawn in the classic fire's colours; tint them by how far
    // the stage's fire is from it (the classic fire leaves them untouched).
    let (c, base) = (color.to_linear(), TORCH_COLOR.to_linear());
    let flame = Color::linear_rgb(c.red / base.red, c.green / base.green, c.blue / base.blue);
    if materials
        .get(&assets.flame_material)
        .is_some_and(|m| m.base_color != flame)
        && let Some(mut m) = materials.get_mut(&assets.flame_material)
    {
        m.base_color = flame;
    }
}

/// Flames face the camera (like the enemies) and dance; halos face it too,
/// breathe with the flicker and fade into the haze as they recede.
#[allow(clippy::type_complexity)]
fn animate_flames(
    time: Res<Time>,
    run: Res<Run>,
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    mut flames: Query<(&Flame, &mut Transform), Without<Halo>>,
    mut halos: Query<(&Halo, &mut Transform, &GlobalTransform), Without<Flame>>,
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
        let f = Flicker {
            base: 1.0,
            phase: halo.phase,
        };
        let d = at.translation().distance(eye);
        let haze = (-(d * density).powi(2)).exp().powf(0.6);
        tf.rotation = Quat::from_rotation_y(yaw);
        tf.scale = Vec3::splat(halo.radius * 2.0 * f.factor(t) * haze);
    }
    for (flame, mut tf) in &mut flames {
        let f = Flicker {
            base: 1.0,
            phase: flame.phase,
        };
        let stretch = f.factor(t * 1.3);
        tf.rotation = Quat::from_rotation_y(yaw)
            * Quat::from_rotation_z(0.06 * (t * 5.0 + flame.phase).sin());
        tf.scale = Vec3::new(2.0 - stretch, stretch, 1.0);
    }
}
