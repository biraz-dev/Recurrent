//! What lies over the dream rooms: they stand open to a sky of impossible
//! colour (`make_patchwork.py` and `make_dreamscape.py` leave their
//! ceilings out).
//!
//! The sky is a dome that goes where you go, so it is always as far off:
//! deep and saturated overhead, falling in flat bands, met in the 4 x 4
//! ordered dither, to a pale glow at the horizon, which is the colour of
//! the room's haze (`dreamscape::theme_look`), so the far end of every view
//! dissolves into the brightest part of the picture. Specks of stars are
//! scattered over it, more of them higher up. In it hangs a great wheel
//! (`tools/make_dream_sky.py`): rings, spokes and a band of signs, small
//! discs waxing round its rim, rays, and threads of light dripping from it
//! down behind the walls. It stands in the north, where you face on
//! arriving, leaning a little toward the way on, rising over the rooms'
//! copings, and breathes slowly. Its light is the room's one accent, from
//! across the hue wheel from its sky; the sky round it takes that light in
//! three flat rings, and thin rays run out from it. It hangs far off in the
//! sky's own air: drawn through it, it keeps the sky's values and only
//! leans to its accent, its core burning pale, and a bank of cloud strata
//! lies across it in two flat strengths, a step deeper than the sky, their
//! edges catching the horizon's glow below and, near the wheel, its light,
//! so the wheel sinks behind them and its light falls on them. The bank
//! lies its own way on each floor, as the wheel's bearing does.
//!
//! Each room has its own sky; crossing into the next, the colours ease
//! into its own as the haze does (`dreamscape::thresholds`). Nothing of
//! the scene's light or haze falls on any of it (`dream_sky.wgsl`).

use bevy::asset::embedded_asset;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use zrpg_core::Place;
use zrpg_core::dream::SANCTUM;

use crate::Run;
use crate::dream_pool::THEMES;
use crate::dreamscape::DreamCells;
use crate::view::PlayerCamera;

const WHEEL_PNG: &[u8] = include_bytes!("../assets/dream/sky/wheel.png");
/// The wheel as drawn: its square (texels), and the threads below it.
const WHEEL_SIDE: f32 = 144.0;
const WHEEL_TALL: f32 = 240.0;

/// How far off the sky is drawn (world units): beyond every wall the haze
/// has not already taken, inside the far plane.
pub const RADIUS: f32 = 30.0;
/// The wheel stands a little nearer, so the dome is behind it.
const WHEEL_AT: f32 = 28.0;
/// How high its middle stands over the horizon, and how wide it is seen
/// (its square of texels), in degrees: about a texel to a pixel of the
/// picture, which is 4 to the degree.
const WHEEL_UP: f32 = 21.0;
const WHEEL_DEGREES: f32 = WHEEL_SIDE / 4.0;
/// How far from the north it leans toward the way on, at most (degrees).
const WHEEL_LEAN: f32 = 12.0;
/// Where the bands reach the zenith's colour (degrees over the horizon),
/// and how many there are between it and the horizon's.
const BANDS_TOP: f32 = 34.0;
const BANDS: f32 = 6.0;
/// How thick the stars are (the share of the sky's cells that hold one,
/// high up).
const STARS: f32 = 0.02;
/// The wheel breathes: how deep, how slow (seconds a breath).
const BREATH: f32 = 0.12;
const BREATH_SECS: f32 = 7.5;
/// How quickly the sky settles into a new room's (per second), as the haze
/// does.
const SETTLE: f32 = 2.5;

/// A room's sky, as it shows (sRGB, after the camera's tone): overhead, at
/// the horizon (its haze), and the light of the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub zenith: [f32; 3],
    pub horizon: [f32; 3],
    pub light: [f32; 3],
}

/// Pool theme `theme`'s sky (`SKIES` in `tools/make_patchwork.py`): a
/// wash of saturated colour overhead falling to a pale glow, each room its
/// own; the light is the wheel's, a warm or a cool white against it.
pub fn sky(theme: usize) -> Sky {
    let [zenith, horizon, light] = THEMES[theme].sky;
    Sky {
        zenith,
        horizon,
        light,
    }
}

/// The sanctum's own sky: the dream's at dusk, a deep violet falling to a
/// dim violet glow (its haze, `Look::SANCTUM`), so the long view down its
/// corridor stays in the marble's own values; over the reliquary the
/// wheel burns gold against it.
pub const SANCTUM_SKY: Sky = Sky {
    zenith: [0.10, 0.05, 0.18],
    horizon: [0.34, 0.26, 0.42],
    light: [1.0, 0.76, 0.36],
};

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct SkyUniform {
    /// Linear colours as they show (no tone follows): overhead...
    zenith: Vec4,
    /// ...at the horizon...
    horizon: Vec4,
    /// ...and the wheel's light; w, how brightly it burns now.
    light: Vec4,
    /// x: where the bands reach the zenith (radians over the horizon), y:
    /// how many bands, z: how thick the stars are, w: 0 for the dome, 1
    /// for a picture hung in it (the wheel).
    params: Vec4,
    /// Which way the wheel stands (xyz), and how far round it the sky
    /// glows (w, the cosine of that angle): the bands turn into rings
    /// round it, paler nearer.
    wheel: Vec4,
}

/// The sky's dome, and what hangs in it (`dream_sky.wgsl`).
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SkyMaterial {
    #[uniform(0)]
    sky: SkyUniform,
    #[texture(1)]
    #[sampler(2)]
    picture: Handle<Image>,
}

impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://zrpg/dream_sky.wgsl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Seen from inside, and the wheel from either side.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Resource)]
pub(crate) struct SkyAssets {
    dome: Handle<Mesh>,
    wheel: Handle<Mesh>,
    wheel_image: Handle<Image>,
}

/// The sky over the current dream: which floor it was hung for.
#[derive(Component)]
struct SkyRoot((u64, u32));

/// Its two materials.
#[derive(Component)]
struct SkyParts {
    dome: Handle<SkyMaterial>,
    wheel: Handle<SkyMaterial>,
}

/// The sky over the next area seen through the arch (`beyond.rs`): its two
/// materials, its colours and its wheel's bearing, so its wheel breathes
/// in step with the sky you walk under once through.
#[derive(Component)]
struct BeyondSkyParts {
    parts: SkyParts,
    sky: Sky,
    bearing: f32,
}

pub struct DreamSkyPlugin;

impl Plugin for DreamSkyPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "dream_sky.wgsl");
        app.add_plugins(MaterialPlugin::<SkyMaterial>::default())
            .add_systems(Startup, load)
            .add_systems(
                PostUpdate,
                (keep_sky, breathe_beyond).before(TransformSystems::Propagate),
            );
    }
}

fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let wheel_image = images.add(crate::textures::cutout_image(WHEEL_PNG));
    commands.insert_resource(SkyAssets {
        dome: meshes.add(dome()),
        wheel: meshes.add(wheel_card()),
        wheel_image,
    });
}

/// A dome over the eye, a little past the horizon below, of radius 1.
fn dome() -> Mesh {
    let (around, up) = (48u32, 16u32);
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for j in 0..=up {
        // From 12 degrees under the horizon to the zenith.
        let el = (-12.0 + 102.0 * j as f32 / up as f32).to_radians();
        for i in 0..=around {
            let az = std::f32::consts::TAU * i as f32 / around as f32;
            positions.push([el.cos() * az.sin(), el.sin(), el.cos() * az.cos()]);
        }
    }
    let row = around + 1;
    for j in 0..up {
        for i in 0..around {
            let a = j * row + i;
            indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    let n = positions.len();
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; n])
        .with_inserted_indices(Indices::U32(indices))
}

/// The wheel's card, as wide as it is seen from the dome's middle, its
/// square's middle at its origin, its threads hanging below, facing +z.
fn wheel_card() -> Mesh {
    let side = 2.0 * WHEEL_AT * (WHEEL_DEGREES.to_radians() / 2.0).tan();
    let half = side / 2.0;
    let below = side * (WHEEL_TALL - WHEEL_SIDE / 2.0) / WHEEL_SIDE;
    let positions = vec![
        [-half, half, 0.0],
        [half, half, 0.0],
        [half, -below, 0.0],
        [-half, -below, 0.0],
    ];
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .with_inserted_indices(Indices::U32(vec![0, 2, 1, 0, 3, 2]))
}

/// Which way the wheel stands from the eye, on `floor`: the north, where
/// you face on arriving, leaning toward the way on by up to
/// [`WHEEL_LEAN`].
pub fn wheel_bearing(floor: &zrpg_core::Floor) -> f32 {
    let (dx, dz) = (
        floor.stairs.x - floor.start.x,
        floor.stairs.y - floor.start.y,
    );
    // Degrees east of north (north is -z).
    let toward = (dx as f32).atan2(-(dz as f32)).to_degrees();
    toward.clamp(-WHEEL_LEAN, WHEEL_LEAN)
}

/// Where the wheel's middle hangs from the eye, its bearing given.
fn wheel_place(bearing: f32) -> Transform {
    let (az, el) = (bearing.to_radians(), WHEEL_UP.to_radians());
    let dir = Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos());
    // Upright, facing the eye.
    Transform::from_translation(dir * WHEEL_AT).looking_to(dir, Vec3::Y)
}

/// How far round the wheel the sky glows (degrees).
const GLOW_DEGREES: f32 = 30.0;

fn uniform(sky: &Sky, breath: f32, wheel: bool, bearing: f32) -> SkyUniform {
    let lin = |c: [f32; 3]| {
        let c = Color::srgb(c[0], c[1], c[2]).to_linear();
        Vec4::new(c.red, c.green, c.blue, 1.0)
    };
    let mut light = lin(sky.light);
    light.w = breath;
    SkyUniform {
        zenith: lin(sky.zenith),
        horizon: lin(sky.horizon),
        light,
        params: Vec4::new(
            BANDS_TOP.to_radians(),
            BANDS,
            STARS,
            if wheel { 1.0 } else { 0.0 },
        ),
        wheel: wheel_place(bearing)
            .translation
            .normalize()
            .extend(GLOW_DEGREES.to_radians().cos()),
    }
}

/// How brightly the wheel burns `t` seconds in: everywhere in step.
fn breath(t: f32) -> f32 {
    let phase = t * std::f32::consts::TAU / BREATH_SECS;
    1.0 + BREATH * phase.sin()
}

/// The wheel over the next area seen through the arch breathes as the
/// one over you does, in step with it.
fn breathe_beyond(
    time: Res<Time>,
    skies: Query<&BeyondSkyParts>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let breath = breath(time.elapsed_secs());
    for b in &skies {
        for (handle, wheel) in [(&b.parts.dome, false), (&b.parts.wheel, true)] {
            if let Some(mut m) = materials.get_mut(handle) {
                m.sky = uniform(&b.sky, breath, wheel, b.bearing);
            }
        }
    }
}

fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k)
}

/// Hang the sky over a patchwork dream (and take it down elsewhere), keep
/// it round the eye, and ease it into the sky of the room you are in.
#[allow(clippy::too_many_arguments)]
fn keep_sky(
    mut commands: Commands,
    time: Res<Time>,
    run: Res<Run>,
    cells: Option<Res<DreamCells>>,
    assets: Option<Res<SkyAssets>>,
    cams: Query<&Transform, (With<PlayerCamera>, Without<SkyRoot>)>,
    mut roots: Query<(Entity, &SkyRoot, &SkyParts, &mut Transform)>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    mut shown: Local<Option<Sky>>,
) {
    let _span = crate::spans::span("dream_sky:keep_sky");
    let floor_key = (run.run_seed, run.depth);
    let dreaming = matches!(run.floor.place, Place::Dream(_));
    for (entity, root, _, _) in &roots {
        if !dreaming || root.0 != floor_key {
            commands.entity(entity).despawn();
        }
    }
    let Some(assets) = assets.filter(|_| dreaming) else {
        *shown = None;
        return;
    };
    let Ok(eye) = cams.single() else {
        return;
    };
    // The room you are in (the sanctum is one room, theme 0).
    let theme = cells
        .and_then(|c| c.theme_at(eye.translation))
        .unwrap_or_else(|| crate::dreamscape::start_theme(dream_id(&run)));
    let want = if dream_id(&run) == SANCTUM {
        SANCTUM_SKY
    } else {
        sky(theme)
    };
    let now = match *shown {
        Some(s) => {
            let k = 1.0 - (-SETTLE * time.delta_secs()).exp();
            Sky {
                zenith: mix(s.zenith, want.zenith, k),
                horizon: mix(s.horizon, want.horizon, k),
                light: mix(s.light, want.light, k),
            }
        }
        None => want,
    };
    *shown = Some(now);
    let breath = breath(time.elapsed_secs());
    let bearing = wheel_bearing(&run.floor);
    let mut found = false;
    for (_, root, parts, mut at) in &mut roots {
        if root.0 != floor_key {
            continue;
        }
        found = true;
        at.translation = eye.translation;
        if let Some(mut m) = materials.get_mut(&parts.dome) {
            m.sky = uniform(&now, breath, false, bearing);
        }
        if let Some(mut m) = materials.get_mut(&parts.wheel) {
            m.sky = uniform(&now, breath, true, bearing);
        }
    }
    if found {
        return;
    }
    let dome = materials.add(SkyMaterial {
        sky: uniform(&now, breath, false, bearing),
        picture: assets.wheel_image.clone(),
    });
    let wheel = materials.add(SkyMaterial {
        sky: uniform(&now, breath, true, bearing),
        picture: assets.wheel_image.clone(),
    });
    commands
        .spawn((
            SkyRoot(floor_key),
            SkyParts {
                dome: dome.clone(),
                wheel: wheel.clone(),
            },
            Transform::from_translation(eye.translation),
            Visibility::default(),
        ))
        .with_children(|sky| {
            sky.spawn((
                Mesh3d(assets.dome.clone()),
                MeshMaterial3d(dome),
                Transform::from_scale(Vec3::splat(RADIUS)),
            ));
            sky.spawn((
                Mesh3d(assets.wheel.clone()),
                MeshMaterial3d(wheel),
                wheel_place(bearing),
            ));
        });
}

/// Spawn under `parent` what a dream's sky draws (its dome and its wheel,
/// in a material of their own), for warming their pipelines ahead of the
/// step into a dream (`ahead.rs`).
pub(crate) fn spawn_drawn(
    parent: &mut ChildSpawnerCommands,
    assets: Option<&SkyAssets>,
    materials: &mut Assets<SkyMaterial>,
) {
    let Some(assets) = assets else {
        return;
    };
    let sky = uniform(&SANCTUM_SKY, 1.0, false, 0.0);
    let material = materials.add(SkyMaterial {
        sky,
        picture: assets.wheel_image.clone(),
    });
    for mesh in [&assets.dome, &assets.wheel] {
        parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
    }
}

/// Spawn under `parent` the sky over the dream on `floor` as it stands
/// over the room you arrive in: for the next area seen through the arch
/// (`beyond.rs`), which keeps it round the eye beyond.
pub(crate) fn spawn_beyond(
    parent: &mut ChildSpawnerCommands,
    floor: &zrpg_core::Floor,
    assets: Option<&SkyAssets>,
    materials: &mut Assets<SkyMaterial>,
) {
    let (Some(assets), Place::Dream(id)) = (assets, floor.place) else {
        return;
    };
    let want = if id == SANCTUM {
        SANCTUM_SKY
    } else {
        sky(crate::dreamscape::start_theme(id))
    };
    let bearing = wheel_bearing(floor);
    let mut made = |wheel: bool| {
        materials.add(SkyMaterial {
            sky: uniform(&want, 1.0, wheel, bearing),
            picture: assets.wheel_image.clone(),
        })
    };
    let (dome, wheel) = (made(false), made(true));
    parent
        .spawn((
            crate::beyond::BeyondSky,
            BeyondSkyParts {
                parts: SkyParts {
                    dome: dome.clone(),
                    wheel: wheel.clone(),
                },
                sky: want,
                bearing,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|sky| {
            sky.spawn((
                Mesh3d(assets.dome.clone()),
                MeshMaterial3d(dome),
                Transform::from_scale(Vec3::splat(RADIUS)),
            ));
            sky.spawn((
                Mesh3d(assets.wheel.clone()),
                MeshMaterial3d(wheel),
                wheel_place(bearing),
            ));
        });
}

fn dream_id(run: &Run) -> zrpg_core::dream::DreamId {
    match run.floor.place {
        Place::Dream(id) => id,
        _ => SANCTUM,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every room's wheel burns its one accent: a colour from across the
    /// hue wheel from its sky's (gold against teal, aqua against red), not
    /// a paler sky; and a room's lamp burns it too (`make_patchwork.py`).
    #[test]
    fn every_wheel_burns_an_accent_against_its_sky() {
        use bevy::color::{Hsva, Srgba};
        for (t, theme) in THEMES.iter().enumerate() {
            let s = sky(t);
            let hsva = |c: [f32; 3]| Hsva::from(Srgba::rgb(c[0], c[1], c[2]));
            let (zenith, light) = (hsva(s.zenith), hsva(s.light));
            let d = (zenith.hue - light.hue).abs();
            let d = d.min(360.0 - d);
            assert!(
                d >= 100.0,
                "{}: its accent is {d} degrees from its sky",
                theme.id
            );
            assert!(light.saturation >= 0.3, "{}: a pale accent", theme.id);
        }
    }

    /// Every pool theme has a sky of its own, and every sky glows: its
    /// horizon is paler than its zenith, so the far end of a view is its
    /// brightest part.
    #[test]
    fn every_room_has_a_sky_that_glows_at_the_horizon() {
        let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let mut seen = Vec::new();
        for (t, theme) in THEMES.iter().enumerate() {
            let s = sky(t);
            assert!(
                luma(s.horizon) > luma(s.zenith) + 0.3,
                "{}: its horizon does not glow",
                theme.id
            );
            assert!(luma(s.horizon) > 0.55, "{}: a dark haze", theme.id);
            assert!(!seen.contains(&s.zenith), "{}: another's sky", theme.id);
            seen.push(s.zenith);
            // Its rooms' haze is its horizon: far off, a wall dissolves
            // into the sky behind it.
            let haze = crate::dreamscape::theme_look(t).sky.to_srgba();
            let h = [haze.red, haze.green, haze.blue];
            assert!(
                (0..3).all(|k| (h[k] - s.horizon[k]).abs() < 1e-3),
                "{}: its haze is not its horizon",
                theme.id
            );
        }
        // The dreams start from the first of the pool's sky.
        let dream = crate::atmosphere::Look::DREAM.sky.to_srgba();
        let h = sky(0).horizon;
        assert_eq!(THEMES[0].id, "mindglass-sanctum");
        assert!((dream.red - h[0]).abs() < 1e-3 && (dream.blue - h[2]).abs() < 1e-3);
    }

    /// The sanctum is under its own sky, the dream's at dusk: its horizon
    /// still paler than its zenith, but dim, so the far end of its long
    /// corridor is never the brightest thing in view; its haze is that
    /// horizon, and its wheel burns an accent from across the hue wheel.
    #[test]
    fn the_sanctum_is_under_a_dusk_sky() {
        use bevy::color::{Hsva, Srgba};
        let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let s = SANCTUM_SKY;
        assert!(luma(s.horizon) > luma(s.zenith) + 0.15);
        assert!(luma(s.horizon) < 0.4, "a bright haze");
        assert!(luma(s.horizon) < luma(sky(0).horizon) - 0.3);
        let haze = crate::atmosphere::Look::SANCTUM.sky.to_srgba();
        let h = [haze.red, haze.green, haze.blue];
        assert!((0..3).all(|k| (h[k] - s.horizon[k]).abs() < 1e-3));
        let hsva = |c: [f32; 3]| Hsva::from(Srgba::rgb(c[0], c[1], c[2]));
        let d = (hsva(s.zenith).hue - hsva(s.light).hue).abs();
        assert!(d.min(360.0 - d) >= 100.0, "{d}");
    }

    /// The wheel hangs in the north, where you face on arriving, never
    /// further round toward the way on than its lean.
    #[test]
    fn the_wheel_hangs_in_the_north() {
        for id in 1..zrpg_core::dream::count() as zrpg_core::dream::DreamId {
            let floor = zrpg_core::dream::floor(id);
            assert_eq!(floor.start_facing, zrpg_core::Facing::North);
            let b = wheel_bearing(&floor);
            assert!(b.abs() <= WHEEL_LEAN, "dream {id}: {b}");
            let at = wheel_place(b).translation;
            assert!(at.z < 0.0 && at.y > 0.0, "dream {id}: {at}");
            assert!((at.length() - WHEEL_AT).abs() < 1e-3);
        }
    }
}
