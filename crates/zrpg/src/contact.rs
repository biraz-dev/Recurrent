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
use bevy::camera::visibility::VisibilitySystems;
use bevy::ecs::query::QueryFilter;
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

impl GlowPool {
    /// Its colour with `left` of its owner still there (a dying wraith's
    /// light goes as its shade does).
    fn color_at(&self, left: f32) -> Color {
        Color::LinearRgba((self.color * left).with_alpha(1.0))
    }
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
        // Laid once every place is known this frame (its owner's, and the
        // eye's, a new owner's too), before anything is culled or drawn: a
        // pool shows the frame its owner first does, as where it stands,
        // never a frame behind it.
        app.init_resource::<Pools>()
            .add_systems(Startup, load)
            .add_systems(
                PostUpdate,
                (follow, follow_glows)
                    .after(TransformSystems::Propagate)
                    .before(VisibilitySystems::CalculateBounds)
                    .before(VisibilitySystems::VisibilityPropagate),
            )
            .add_systems(
                Update,
                face_beyond
                    .in_set(Frame::Present)
                    .after(crate::beyond::Posed),
            );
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

/// Which pool lies under which owner (shades, and glows).
#[derive(Resource, Default)]
struct Pools {
    shade: HashMap<Entity, Entity>,
    glow: HashMap<Entity, Entity>,
}

/// A pool under something in the next area seen through the arch
/// (`beyond.rs`): it stands still there, so its pool is laid once, as a
/// piece of that area, and only turns to the eye that sees it.
#[derive(Component)]
struct BeyondPool {
    at: Vec3,
    ground: f32,
    shape: BeyondShape,
}

#[derive(Clone, Copy)]
enum BeyondShape {
    Shade(ContactShadow),
    Glow(GlowPool),
}

impl BeyondPool {
    fn place(&self, eye: Vec3) -> Transform {
        match self.shape {
            BeyondShape::Shade(s) => pool_under(&s, self.at, self.ground, eye).0,
            BeyondShape::Glow(g) => glow_under(&g, self.at, self.ground, eye),
        }
    }
}

/// Lay under `parent` (the next area seen through the arch) the pool of
/// shade under something of it standing at `at` (its origin) over ground
/// at `ground`, as it will lie once you are through; laid as seen from
/// `eye`, and turned to the eye beyond as it moves ([`face_beyond`]).
pub(crate) fn spawn_beyond(
    parent: &mut ChildSpawnerCommands,
    assets: Option<&ContactAssets>,
    shadow: ContactShadow,
    at: Vec3,
    ground: f32,
    eye: Vec3,
) {
    let Some(assets) = assets else {
        return;
    };
    let (place, strength) = pool_under(&shadow, at, ground, eye);
    let Some(i) = step(strength) else {
        return;
    };
    parent.spawn((
        BeyondPool {
            at,
            ground,
            shape: BeyondShape::Shade(shadow),
        },
        Mesh3d(assets.mesh.clone()),
        MeshMaterial3d(assets.materials[i].clone()),
        place,
        NotShadowCaster,
    ));
}

/// Lay under `parent` (the next area seen through the arch) the pool of
/// pale light under something of it that glows (see [`spawn_beyond`]).
pub(crate) fn spawn_beyond_glow(
    parent: &mut ChildSpawnerCommands,
    assets: Option<&ContactAssets>,
    materials: &mut Assets<StandardMaterial>,
    glow: GlowPool,
    at: Vec3,
    ground: f32,
    eye: Vec3,
) {
    let Some(assets) = assets else {
        return;
    };
    parent.spawn((
        BeyondPool {
            at,
            ground,
            shape: BeyondShape::Glow(glow),
        },
        Mesh3d(assets.mesh.clone()),
        MeshMaterial3d(materials.add(glow_material(assets, &glow))),
        glow_under(&glow, at, ground, eye),
        NotShadowCaster,
    ));
}

/// The pools in the next area seen through the arch lie across the line
/// from the eye beyond to them, as the pools in view do from yours.
fn face_beyond(
    eyes: Option<Res<crate::beyond::Eyes>>,
    mut pools: Query<(&BeyondPool, &mut Transform)>,
) {
    let Some(eye) = eyes.and_then(|e| e.beyond) else {
        return;
    };
    for (pool, mut transform) in &mut pools {
        let place = pool.place(eye.translation);
        if *transform != place {
            *transform = place;
        }
    }
}

/// A glow's own material (its colour in it).
fn glow_material(assets: &ContactAssets, glow: &GlowPool) -> StandardMaterial {
    StandardMaterial {
        base_color: glow.color_at(1.0),
        base_color_texture: Some(assets.glow_image.clone()),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        fog_enabled: false,
        depth_bias: GLOWS_FIRST,
        ..default()
    }
}

/// Whether `entity` is shown as far as its own and its ancestors'
/// [`Visibility`] say this frame (a level let go is hidden at its root,
/// and its pieces' pools go from view with it).
fn shown<F: QueryFilter>(entity: Entity, tree: &Query<(&Visibility, Option<&ChildOf>), F>) -> bool {
    let mut at = Some(entity);
    while let Some(e) = at {
        let Ok((visibility, parent)) = tree.get(e) else {
            return true;
        };
        if *visibility == Visibility::Hidden {
            return false;
        }
        at = parent.map(|p| p.parent());
    }
    true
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

// ---- real shadows (`ZRPG_SHADOWS`, `shadows.rs`; begin) ----
/// With real shadows cast, a pool is one dark shape, not a stack of rings:
/// whole out to this share of its radius...
const ONE_HEART: f32 = 0.34;
/// ...and it leans away from the lamp that casts (the one that holds the
/// shadow cube): pushed this share of its radius from under its owner's
/// feet, and drawn out this much longer along that line, so it lies where
/// the cast shadow starts and the two are one shape. A lamp further off
/// than `LEAN_REACH` leans nothing.
const LEAN_PUSH: f32 = 0.45;
const LEAN_LONG: f32 = 0.5;
const LEAN_REACH: f32 = 5.0;

/// How much of the heart's dark is left `d` of the way out in the one
/// shape: whole at the heart, then falling away evenly to nothing at the
/// rim, each texel of the picture its own shade (no rings).
fn one_shape(d: f32) -> f32 {
    1.0 - smoothstep(ONE_HEART, 1.0, d)
}

/// The pool's picture as one soft-edged shape.
fn one_shape_image() -> Image {
    let n = POOL_PX;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(Vec2::splat(n as f32 / 2.0))
                / (n as f32 / 2.0);
            data.extend_from_slice(&[0, 0, 0, (one_shape(d) * 255.0).round() as u8]);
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

/// A pool laid at `place` under a thing at `at`, leaned away from a lamp
/// burning at `lamp`: its long side along the line from the lamp through
/// the thing, its heart pushed down that line. Right under the lamp, or
/// out of its reach, it lies as it was laid.
fn leaned(place: Transform, radius: f32, at: Vec3, lamp: Vec3) -> Transform {
    let away = (at - lamp).with_y(0.0);
    let far = away.length();
    if far < 1e-3 {
        return place;
    }
    // Most a cell or two from the lamp, nothing right under it or far off.
    let lean = smoothstep(0.0, 0.6, far) * (1.0 - smoothstep(0.5 * LEAN_REACH, LEAN_REACH, far));
    if lean <= 0.0 {
        return place;
    }
    let dir = away / far;
    let across = place.scale.x.min(place.scale.z);
    let along = place.scale.x.max(place.scale.z);
    Transform::from_translation(place.translation + dir * (radius * LEAN_PUSH * lean))
        // Its own X along the line from the lamp. As the lean comes on it
        // goes from round to long down that line.
        .with_rotation(Quat::from_rotation_y((-dir.z).atan2(dir.x)))
        .with_scale(Vec3::new(
            along * (1.0 + LEAN_LONG * lean),
            1.0,
            along + (across - along) * lean,
        ))
}
// ---- real shadows (end) ----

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
    // [shadows] One soft shape where real shadows are cast, the bands as
    // they always were where they are not.
    let image = images.add(if crate::shadows::enabled() {
        one_shape_image()
    } else {
        pool_image()
    });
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
/// the mist. Laid where its owner stands this frame, a new one shown at
/// once (see [`follow`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn follow_glows(
    mut commands: Commands,
    assets: Option<Res<ContactAssets>>,
    ground: Res<GroundHeights>,
    eyes: Query<&GlobalTransform, With<crate::view::PlayerCamera>>,
    owners: Query<(Entity, &GlowPool, &GlobalTransform, Option<&ContactShadow>)>,
    tree: Query<(&Visibility, Option<&ChildOf>), Without<GlowOf>>,
    mut pools: Query<
        (
            Entity,
            &GlowOf,
            &MeshMaterial3d<StandardMaterial>,
            &mut Transform,
            &mut GlobalTransform,
            &mut Visibility,
        ),
        (Without<GlowPool>, Without<crate::view::PlayerCamera>),
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut pool_of: ResMut<Pools>,
) {
    let Some(assets) = assets else {
        return;
    };
    let eye = eyes
        .iter()
        .next()
        .map_or(Vec3::new(0.0, 0.0, 1.0e4), |t| t.translation());
    for (entity, pool, material, mut transform, mut global, mut visibility) in &mut pools {
        let Ok((_, glow, at, shade)) = owners.get(pool.owner) else {
            pool_of.glow.remove(&pool.owner);
            commands.entity(entity).despawn();
            continue;
        };
        let at = at.translation();
        let place = glow_under(glow, at, ground.at(at), eye);
        if *transform != place {
            *transform = place;
            *global = GlobalTransform::from(place);
        }
        // It fades as its owner's shade does.
        let color = glow.color_at(shade.map_or(1.0, |s| s.strength));
        if materials
            .get(&material.0)
            .is_some_and(|m| m.base_color != color)
            && let Some(mut m) = materials.get_mut(&material.0)
        {
            m.base_color = color;
        }
        visibility.set_if_neq(if shown(pool.owner, &tree) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (owner, glow, at, _) in &owners {
        if pool_of.glow.contains_key(&owner) {
            continue;
        }
        let at = at.translation();
        let place = glow_under(glow, at, ground.at(at), eye);
        let pool = commands
            .spawn((
                GlowOf { owner },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(materials.add(glow_material(&assets, glow))),
                place,
                GlobalTransform::from(place),
                if shown(owner, &tree) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                NotShadowCaster,
            ))
            .id();
        pool_of.glow.insert(owner, pool);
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
/// of things that have gone. Run once every place is known this frame
/// (after the transforms are worked out, before anything is culled), so
/// a pool lies where its owner stands now, and a new owner's pool shows
/// the frame its owner does: as you step through an arch, the pools of
/// the area you walk into are there with it. A pool goes from view with
/// its owner (a level let go is hidden at once, and taken down later).
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
fn follow(
    mut commands: Commands,
    assets: Option<Res<ContactAssets>>,
    ground: Res<GroundHeights>,
    eyes: Query<&GlobalTransform, With<crate::view::PlayerCamera>>,
    // [thrown] With its drawn shadow's light, where it throws one.
    owners: Query<(
        Entity,
        &ContactShadow,
        &GlobalTransform,
        Option<&crate::thrown::Thrower>,
    )>,
    tree: Query<(&Visibility, Option<&ChildOf>), Without<Pool>>,
    mut pools: Query<
        (
            Entity,
            &Pool,
            &mut Transform,
            &mut GlobalTransform,
            &mut MeshMaterial3d<StandardMaterial>,
            &mut Visibility,
        ),
        (Without<ContactShadow>, Without<crate::view::PlayerCamera>),
    >,
    mut pool_of: ResMut<Pools>,
    cube: Option<Res<crate::shadows::Cube>>,
) {
    let Some(assets) = assets else {
        return;
    };
    // Where you look from (with no camera, as in a test, from far south).
    let eye = eyes
        .iter()
        .next()
        .map_or(Vec3::new(0.0, 0.0, 1.0e4), |t| t.translation());
    // [shadows] The lamp that casts, if one does: pools lean from it.
    let lamp = cube.and_then(|cube| cube.0).map(|(_, at)| at);
    // [thrown] What throws a drawn shadow leans its pool from that
    // shadow's own light (`thrown.rs`) while it throws one.
    let lean = |place: Transform,
                shadow: &ContactShadow,
                at: Vec3,
                thrower: Option<&crate::thrown::Thrower>| {
        match thrower.and_then(crate::thrown::Thrower::light).or(lamp) {
            Some(lamp) => leaned(place, shadow.radius, at, lamp),
            None => place,
        }
    };
    for (entity, pool, mut transform, mut global, mut material, mut visibility) in &mut pools {
        let Ok((_, shadow, at, thrower)) = owners.get(pool.owner) else {
            pool_of.shade.remove(&pool.owner);
            commands.entity(entity).despawn();
            continue;
        };
        let at = at.translation();
        let (place, strength) = pool_under(shadow, at, ground.at(at), eye);
        let place = lean(place, shadow, at, thrower);
        if *transform != place {
            *transform = place;
            *global = GlobalTransform::from(place);
        }
        match step(strength).filter(|_| shown(pool.owner, &tree)) {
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
    for (owner, shadow, at, thrower) in &owners {
        if pool_of.shade.contains_key(&owner) {
            continue;
        }
        let at = at.translation();
        let (place, strength) = pool_under(shadow, at, ground.at(at), eye);
        let place = lean(place, shadow, at, thrower);
        let step = step(strength).filter(|_| shown(owner, &tree));
        let pool = commands
            .spawn((
                Pool { owner },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(assets.materials[step.unwrap_or(STEPS - 1)].clone()),
                place,
                // Its place this frame: the transforms are already worked
                // out, and it is drawn now.
                GlobalTransform::from(place),
                if step.is_some() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                NotShadowCaster,
            ))
            .id();
        pool_of.shade.insert(owner, pool);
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
    fn with_real_shadows_a_pool_is_one_shape_that_leans_from_the_lamp() {
        // One shape: whole at the heart, gone at the rim, and no ring in
        // between (never two texels in a row of one shade on the way out).
        let image = one_shape_image();
        let data = image.data.as_ref().unwrap();
        let alpha = |x: u32, y: u32| data[((y * POOL_PX + x) * 4 + 3) as usize];
        let mid = POOL_PX / 2;
        assert_eq!(alpha(mid, mid), 255);
        assert_eq!(alpha(0, 0), 0);
        let row: Vec<u8> = (0..=mid).map(|x| alpha(x, mid)).collect();
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "{row:?}");
        let falling: Vec<u8> = row.iter().copied().filter(|&a| a > 0 && a < 255).collect();
        assert!(falling.len() >= 8, "{row:?}");
        assert!(falling.windows(2).all(|w| w[0] < w[1]), "{row:?}");
        assert!(data.chunks_exact(4).all(|p| p[..3] == [0, 0, 0]));

        // It leans away from the lamp: pushed down the line from the lamp
        // through its owner, its long side along that line, still flat.
        let shadow = ContactShadow::new(0.3);
        let at = Vec3::new(4.5, 0.0, 7.5);
        let eye = Vec3::new(4.5, 0.5, 10.5);
        let (place, _) = pool_under(&shadow, at, 0.0, eye);
        let lamp = Vec3::new(2.5, 0.6, 7.5);
        let lean = leaned(place, shadow.radius, at, lamp);
        assert!(lean.translation.x > at.x + 0.05, "{:?}", lean.translation);
        assert!((lean.translation.z - at.z).abs() < 1e-5);
        assert_eq!(lean.translation.y, place.translation.y);
        assert!((lean.rotation * Vec3::X).x.abs() > 0.99);
        assert!((lean.rotation * Vec3::Y).y > 0.999);
        assert!(lean.scale.x > place.scale.x && lean.scale.x > lean.scale.z);
        // A lamp to the north pushes it south, its long side north-south.
        let north = leaned(place, shadow.radius, at, Vec3::new(4.5, 0.6, 5.5));
        assert!(north.translation.z > at.z + 0.05);
        assert!((north.rotation * Vec3::X).z.abs() > 0.99);
        // Right under the lamp, or far out of its reach, it lies as laid.
        assert_eq!(leaned(place, shadow.radius, at, at + Vec3::Y), place);
        assert_eq!(leaned(place, shadow.radius, at, at + Vec3::X * 9.0), place);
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

    #[test]
    fn a_glow_fades_with_its_owners_shade() {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<GroundHeights>()
            .init_resource::<Pools>()
            .add_systems(Startup, load)
            .add_systems(Update, follow_glows);
        let glow = GlowPool {
            radius: 0.3,
            color: LinearRgba::rgb(0.07, 0.085, 0.13),
        };
        let owner = app
            .world_mut()
            .spawn((glow, ContactShadow::new(0.3), Visibility::Inherited))
            .insert(GlobalTransform::default())
            .id();
        app.update();
        for left in [1.0, 0.5, 0.0] {
            let mut shade = app.world_mut().get_mut::<ContactShadow>(owner).unwrap();
            shade.strength = left;
            app.update();
            let world = app.world_mut();
            let handle = world
                .query_filtered::<&MeshMaterial3d<StandardMaterial>, With<GlowOf>>()
                .single(world)
                .unwrap()
                .0
                .clone();
            let shown = world.resource::<Assets<StandardMaterial>>().get(&handle);
            assert_eq!(shown.unwrap().base_color, glow.color_at(left));
        }
    }
}
