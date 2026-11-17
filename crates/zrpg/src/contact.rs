//! Contact shadows: a soft dark pool on the ground under whatever stands
//! on it, so a creature (or a prop) touches the floor instead of floating
//! over it. No light here casts shadows (WebGL2 has no room for shadow
//! maps), so this is painted: a small round picture made in code, darkest
//! at its heart and falling away in a few soft bands, laid flat on the
//! ground and blended over it, wider across your view than it is deep, as
//! the shade of something standing is. Pools are drawn before every other
//! blended thing ([`POOLS_FIRST`]): the mist lies over them, never they
//! over the mist.
//!
//! ## For props
//!
//! Give any entity a [`ContactShadow`] and it gets a pool under it, which
//! follows it and goes when it does:
//!
//! ```ignore
//! commands.spawn((prop, Transform::from_translation(at), ContactShadow::new(0.2)));
//! ```
//!
//! The pool lies on the ground under the entity's own position (its feet
//! or its foot: the origin of its mesh), `radius` wide; something lifted
//! off the ground (a hovering wraith) throws a wider, fainter one. Set
//! `strength` below 1 for something slight, or fade it as the thing goes.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::Frame;
use crate::level::{GroundHeights, smoothstep};

/// The pool's picture, in pixels across.
const POOL_PX: u32 = 32;
/// How dark a pool is at its heart (the alpha of black)...
const HEART: f32 = 0.8;
/// ...and the bands it falls away in, from the heart out: (how far out
/// each ends, of the radius; how much of the heart's dark it keeps). The
/// heart is wide: most of it shows round the feet that stand in it.
const BANDS: [(f32, f32); 5] = [
    (0.45, 1.0),
    (0.65, 0.8),
    (0.78, 0.52),
    (0.9, 0.28),
    (1.0, 0.1),
];
/// A pool is this much wider across your view than its radius, and this
/// much shallower along it: an ellipse of about 1.4 to 1.
const WIDE: f32 = 1.18;
const SHALLOW: f32 = 0.84;
/// A pool's place among blended things (a material's `depth_bias`: see
/// `mist::MIST_FIRST`): before the mist, which lies over it.
pub const POOLS_FIRST: f32 = -200.0;
/// A pool lies this far above the ground, clear of panels set into it.
const LIFT: f32 = 0.009;
/// Something this high off the ground throws a pool half as dark, and
/// wider by its height.
const FAINT_AT: f32 = 0.3;
/// Pools share a few materials, one for each step of strength.
const STEPS: usize = 4;

/// A soft dark pool on the ground under this entity.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ContactShadow {
    /// How far the pool reaches from under the entity's origin, across the
    /// ground.
    pub radius: f32,
    /// 1 as dark as pools are, 0 none.
    pub strength: f32,
}

impl ContactShadow {
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            strength: 1.0,
        }
    }
}

/// A pool of pale light on the ground under this entity, as something
/// that glows throws on the floor (a wraith in the haunted halls): the
/// pool's bands, added in `color` (linear, its strength in it) rather than
/// laid in black, and `GLOW_WIDE` times as wide as `radius`. It lies on
/// the ground however high its owner hovers.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct GlowPool {
    pub radius: f32,
    pub color: LinearRgba,
}

/// A glow's pool is this much wider than its shade's would be.
const GLOW_WIDE: f32 = 1.6;
/// A glow's place among blended things: just before the pools, so its
/// owner's shade lies over it (dark at the heart, the pale light showing
/// round the shade's rim). The two are as near the eye as each other, so
/// without it they would be drawn in whichever order they happened to be
/// made.
const GLOWS_FIRST: f32 = POOLS_FIRST - 0.01;

pub struct ContactPlugin;

impl Plugin for ContactPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load)
            .add_systems(Update, (follow, follow_glows).in_set(Frame::Present));
    }
}

#[derive(Resource)]
pub(crate) struct ContactAssets {
    mesh: Handle<Mesh>,
    /// From the faintest step to the full pool.
    materials: [Handle<StandardMaterial>; STEPS],
    /// The pool's picture in white, for glows.
    glow_image: Handle<Image>,
}

/// A glow's pool, and whose it is.
#[derive(Component)]
struct GlowOf {
    owner: Entity,
}

/// A pool, and whose it is.
#[derive(Component)]
struct Pool {
    owner: Entity,
}

/// How much of the heart's dark is left `d` of the way out (1: the rim).
fn band(d: f32) -> f32 {
    BANDS
        .iter()
        .find(|(end, _)| d < *end)
        .map_or(0.0, |&(_, dark)| dark)
}

/// The pool's picture: black, its alpha the shade.
fn pool_image() -> Image {
    banded_image(0)
}

/// The pool's bands in the alpha of a picture of one grey (`level`).
fn banded_image(level: u8) -> Image {
    let n = POOL_PX;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(Vec2::splat(n as f32 / 2.0))
                / (n as f32 / 2.0);
            data.extend_from_slice(&[level, level, level, (band(d) * 255.0).round() as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let image = images.add(pool_image());
    // Unlit black, blended over the ground; the haze takes it with
    // distance as it takes the ground.
    let materials = core::array::from_fn(|i| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(0.0, 0.0, 0.0, HEART * (i + 1) as f32 / STEPS as f32),
            base_color_texture: Some(image.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            depth_bias: POOLS_FIRST,
            ..default()
        })
    });
    commands.insert_resource(ContactAssets {
        mesh: meshes.add(Plane3d::default().mesh().size(1.0, 1.0)),
        materials,
        glow_image: images.add(banded_image(255)),
    });
}

/// Spawn under `parent` what the pools and the glows draw (a pool, and a
/// glow in a material of its own, as [`follow_glows`] makes one), for
/// warming their pipelines ahead of the step into an area where they lie
/// (`ahead.rs`).
pub(crate) fn spawn_drawn(
    parent: &mut ChildSpawnerCommands,
    assets: Option<&ContactAssets>,
    materials: &mut Assets<StandardMaterial>,
) {
    let Some(assets) = assets else {
        return;
    };
    let glow = materials.add(StandardMaterial {
        base_color_texture: Some(assets.glow_image.clone()),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        fog_enabled: false,
        depth_bias: GLOWS_FIRST,
        ..default()
    });
    parent.spawn((
        Mesh3d(assets.mesh.clone()),
        MeshMaterial3d(assets.materials[STEPS - 1].clone()),
        NotShadowCaster,
    ));
    parent.spawn((
        Mesh3d(assets.mesh.clone()),
        MeshMaterial3d(glow),
        NotShadowCaster,
    ));
}

/// Keep a glow's pool under everything that throws one, and take away the
/// pools of things that have gone. Additive and outside the fog, as a
/// halo is; drawn just before the pools ([`GLOWS_FIRST`]), and so before
/// the mist.
#[allow(clippy::too_many_arguments)]
fn follow_glows(
    mut commands: Commands,
    assets: Res<ContactAssets>,
    ground: Res<GroundHeights>,
    eyes: Query<&GlobalTransform, With<crate::view::PlayerCamera>>,
    owners: Query<(Entity, &GlowPool, &GlobalTransform)>,
    mut pools: Query<(Entity, &GlowOf, &mut Transform, &mut Visibility)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut pool_of: Local<HashMap<Entity, Entity>>,
) {
    let eye = eyes
        .iter()
        .next()
        .map_or(Vec3::new(0.0, 0.0, 1.0e4), |t| t.translation());
    for (entity, pool, mut transform, mut visibility) in &mut pools {
        let Ok((_, glow, at)) = owners.get(pool.owner) else {
            pool_of.remove(&pool.owner);
            commands.entity(entity).despawn();
            continue;
        };
        let at = at.translation();
        *transform = glow_under(glow, at, ground.at(at), eye);
        visibility.set_if_neq(Visibility::Inherited);
    }
    for (owner, glow, at) in &owners {
        if pool_of.contains_key(&owner) {
            continue;
        }
        let at = at.translation();
        let material = materials.add(StandardMaterial {
            base_color: Color::LinearRgba(glow.color.with_alpha(1.0)),
            base_color_texture: Some(assets.glow_image.clone()),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            fog_enabled: false,
            depth_bias: GLOWS_FIRST,
            ..default()
        });
        let pool = commands
            .spawn((
                GlowOf { owner },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(material),
                glow_under(glow, at, ground.at(at), eye),
                Visibility::Hidden,
                NotShadowCaster,
            ))
            .id();
        pool_of.insert(owner, pool);
    }
}

/// Where a glow's pool lies, for a thing at `at` over ground at `ground`,
/// seen from `eye`: on the ground under it, its long side across the line
/// of sight, as a shade's is, and wider.
fn glow_under(glow: &GlowPool, at: Vec3, ground: f32, eye: Vec3) -> Transform {
    let shade = ContactShadow {
        radius: glow.radius * GLOW_WIDE,
        strength: 1.0,
    };
    let (place, _) = pool_under(&shade, at.with_y(ground), ground, eye);
    place.with_translation(place.translation + Vec3::Y * LIFT * 0.5)
}

/// Which of the shared materials shows a pool of `strength` (`None`: too
/// faint to draw).
fn step(strength: f32) -> Option<usize> {
    let i = (strength.clamp(0.0, 1.0) * STEPS as f32).round() as usize;
    i.checked_sub(1)
}

/// Where a pool lies and how large and dark it is, for a thing at `at`
/// over ground at height `ground`, seen from `eye`: its long side lies
/// across the line from the eye to it.
fn pool_under(shadow: &ContactShadow, at: Vec3, ground: f32, eye: Vec3) -> (Transform, f32) {
    let lifted = (at.y - ground).max(0.0);
    let size = (shadow.radius + lifted * 0.5) * 2.0;
    let strength = shadow.strength * (1.0 - 0.5 * smoothstep(0.0, FAINT_AT, lifted));
    // Its own Z along the line of sight (as the eye is right over it, any
    // way will do).
    let toward = (at - eye).with_y(0.0);
    let turn = if toward.length_squared() > 1e-6 {
        Quat::from_rotation_y(toward.x.atan2(toward.z))
    } else {
        Quat::IDENTITY
    };
    (
        Transform::from_xyz(at.x, ground + LIFT, at.z)
            .with_rotation(turn)
            .with_scale(Vec3::new(size * WIDE, 1.0, size * SHALLOW)),
        strength,
    )
}

/// Keep a pool under everything that asks for one, and take away the pools
/// of things that have gone.
fn follow(
    mut commands: Commands,
    assets: Res<ContactAssets>,
    ground: Res<GroundHeights>,
    eyes: Query<&GlobalTransform, With<crate::view::PlayerCamera>>,
    owners: Query<(Entity, &ContactShadow, &GlobalTransform)>,
    mut pools: Query<(
        Entity,
        &Pool,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Visibility,
    )>,
    mut pool_of: Local<HashMap<Entity, Entity>>,
) {
    // Where you look from (with no camera, as in a test, from far south).
    let eye = eyes
        .iter()
        .next()
        .map_or(Vec3::new(0.0, 0.0, 1.0e4), |t| t.translation());
    for (entity, pool, mut transform, mut material, mut visibility) in &mut pools {
        let Ok((_, shadow, at)) = owners.get(pool.owner) else {
            pool_of.remove(&pool.owner);
            commands.entity(entity).despawn();
            continue;
        };
        let at = at.translation();
        let (place, strength) = pool_under(shadow, at, ground.at(at), eye);
        *transform = place;
        match step(strength) {
            Some(i) => {
                if material.0 != assets.materials[i] {
                    material.0 = assets.materials[i].clone();
                }
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    for (owner, shadow, at) in &owners {
        if pool_of.contains_key(&owner) {
            continue;
        }
        let at = at.translation();
        let (place, _) = pool_under(shadow, at, ground.at(at), eye);
        let pool = commands
            .spawn((
                Pool { owner },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(assets.materials[STEPS - 1].clone()),
                place,
                // Until its owner's place is known (the next frame).
                Visibility::Hidden,
                NotShadowCaster,
            ))
            .id();
        pool_of.insert(owner, pool);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_is_dark_at_its_heart_and_gone_at_its_rim() {
        let image = pool_image();
        let data = image.data.as_ref().unwrap();
        let alpha = |x: u32, y: u32| data[((y * POOL_PX + x) * 4 + 3) as usize];
        let mid = POOL_PX / 2;
        assert_eq!(alpha(mid, mid), 255);
        // Nothing at the corners, and never lighter toward the heart.
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(POOL_PX - 1, 0), 0);
        let row: Vec<u8> = (0..=mid).map(|x| alpha(x, mid)).collect();
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "{row:?}");
        // A few soft bands, not a hard disc: at least four shades.
        let mut shades = row.clone();
        shades.dedup();
        assert!(shades.len() >= 4, "{shades:?}");
        // Black throughout: only the alpha is painted.
        assert!(data.chunks_exact(4).all(|p| p[..3] == [0, 0, 0]));
    }

    #[test]
    fn a_pool_lies_on_the_ground_under_its_owner() {
        let shadow = ContactShadow::new(0.3);
        // Seen from the south, looking north.
        let eye = Vec3::new(4.5, 0.5, 10.5);
        let (place, strength) = pool_under(&shadow, Vec3::new(4.5, 0.0, 7.5), 0.0, eye);
        assert_eq!(place.translation, Vec3::new(4.5, LIFT, 7.5));
        assert_eq!(place.scale, Vec3::new(0.6 * WIDE, 1.0, 0.6 * SHALLOW));
        assert_eq!(strength, 1.0);
        // An ellipse of about 1.4 to 1, its long side across the view:
        // east to west from here, north to south seen from the east.
        assert!((1.3..1.5).contains(&(WIDE / SHALLOW)));
        let long = |t: &Transform| (t.rotation * Vec3::X).abs();
        assert!(long(&place).x > 0.99, "{:?}", long(&place));
        let from_east = Vec3::new(9.5, 0.5, 7.5);
        let (turned, _) = pool_under(&shadow, Vec3::new(4.5, 0.0, 7.5), 0.0, from_east);
        assert!(long(&turned).z > 0.99, "{:?}", long(&turned));
        // It stays flat on the ground however it is turned.
        assert!((turned.rotation * Vec3::Y).y > 0.999);
        // Lifted off the ground (a hovering wraith, a body drifting up),
        // the pool stays on the ground, wider and fainter.
        let (place, strength) = pool_under(&shadow, Vec3::new(4.5, 0.2, 7.5), 0.0, eye);
        assert_eq!(place.translation.y, LIFT);
        assert!(place.scale.x > 0.6 * WIDE && (0.5..0.8).contains(&strength));
        // On raised ground it lies on that ground; right under the eye it
        // lies any way round.
        let at = Vec3::new(1.0, 0.4, 1.0);
        let (place, _) = pool_under(&shadow, at, 0.4, at + Vec3::Y);
        assert!((place.translation.y - (0.4 + LIFT)).abs() < 1e-6);
        assert_eq!(place.rotation, Quat::IDENTITY);
    }

    #[test]
    fn a_glow_lies_on_the_ground_under_its_owner_and_wider() {
        // However high its owner hovers, its glow is on the ground under
        // it, wider than the shade it would throw, its bands white.
        let glow = GlowPool {
            radius: 0.3,
            color: LinearRgba::rgb(0.1, 0.12, 0.2),
        };
        let eye = Vec3::new(4.5, 0.5, 10.5);
        let place = glow_under(&glow, Vec3::new(4.5, 0.25, 7.5), 0.0, eye);
        // Just over the shade it would throw, clear of the floor (it is
        // drawn before the shade, `GLOWS_FIRST`, which lies over its heart).
        assert!(place.translation.y > LIFT && place.translation.y < LIFT * 2.0);
        assert!((place.translation.xz() - Vec2::new(4.5, 7.5)).length() < 1e-6);
        let (shade, _) = pool_under(&ContactShadow::new(0.3), Vec3::new(4.5, 0.0, 7.5), 0.0, eye);
        assert!(place.scale.x > shade.scale.x);
        let image = banded_image(255);
        let data = image.data.as_ref().unwrap();
        assert!(data.chunks_exact(4).all(|p| p[..3] == [255, 255, 255]));
    }

    #[test]
    fn pools_share_a_few_materials() {
        assert_eq!(step(1.0), Some(STEPS - 1));
        assert_eq!(step(0.5), Some(STEPS / 2 - 1));
        assert_eq!(step(0.05), None);
        assert_eq!(step(0.0), None);
        // Stronger never shows fainter.
        let steps: Vec<Option<usize>> = (0..=20).map(|i| step(i as f32 / 20.0)).collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]));
    }
}
