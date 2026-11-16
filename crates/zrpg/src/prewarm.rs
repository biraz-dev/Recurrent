//! The next area's drawing, warmed before you reach it.
//!
//! The renderer makes a pipeline for each kind of thing it draws (a shape's
//! layout of vertex data, crossed with a material's kind), the first time
//! one is in view, and on a slow device that takes a while: a new area's
//! first picture waits for its own (`arch::Arrived::drawable`), and the
//! last picture of the area left behind holds still meanwhile. So as you
//! near the way on (when the core makes the next area ahead,
//! `Game::prepare_next`), every material the next area's level is built in
//! is drawn on each layout of shape the levels use: tiny, deep under the
//! floor, never culled, never seen. Their pipelines are made while you walk
//! up to the arch, and the step through finds them ready. The pieces go as
//! soon as those are made. (Only where pipelines are made off to one side:
//! see [`PrewarmPlugin`].)

use bevy::camera::visibility::NoFrustumCulling;
use std::collections::HashSet;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::Run;
use crate::atmosphere::GradedMaterial;
use crate::level::LevelMaterials;
use crate::view::PlayerCamera;

/// Where the warming pieces stand: far under any floor.
const DEEP: f32 = -64.0;
/// Their size: smaller than a pixel from anywhere.
const TINY: f32 = 1e-4;

/// A piece drawn only to warm a pipeline, for the area after `floor`.
#[derive(Component, Clone)]
struct Warming {
    floor: (u64, u32),
    /// Frames it has been about.
    age: u32,
}

/// Frames a piece is surely drawn in before its pipelines are all queued.
const QUEUED: u32 = 4;

pub struct PrewarmPlugin;

impl Plugin for PrewarmPlugin {
    fn build(&self, app: &mut App) {
        // On the web and on a Mac the renderer makes a pipeline at once, on
        // the frame it is first wanted, not off to one side (`bevy_render`'s
        // `create_pipeline_task`): warming every kind ahead would stall the
        // walk up to the arch for longer than the held picture waits for
        // the few the next area needs. So there it is not done.
        if cfg!(any(target_arch = "wasm32", target_os = "macos")) {
            return;
        }
        app.add_systems(Startup, make_shapes)
            .add_systems(Update, warm.after(crate::Frame::Command));
    }
}

/// A quad in each layout of vertex data the levels are built of: the
/// level's own geometry (`LevelGeometry`: tangents for its normal maps and
/// colours for its baked light), its props' (colours, no tangents), and
/// plain shapes'.
#[derive(Resource)]
struct Shapes(Vec<Handle<Mesh>>);

fn quad(tangents: bool, colors: bool) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32, 0.0, 0.0]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    if tangents {
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0f32, 0.0, 0.0, 1.0]; 4]);
    }
    if colors {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 4]);
    }
    mesh.with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

fn make_shapes(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let shapes = [(true, true), (false, true), (false, false)]
        .map(|(t, c)| meshes.add(quad(t, c)))
        .to_vec();
    commands.insert_resource(Shapes(shapes));
}

/// What sets one plain material's pipeline apart from another's.
fn kind(m: &StandardMaterial) -> impl Eq + std::hash::Hash + use<> {
    (
        std::mem::discriminant(&m.alpha_mode),
        m.normal_map_texture.is_some(),
        m.cull_mode,
        m.double_sided,
        m.unlit,
        m.fog_enabled,
        m.depth_bias.to_bits(),
    )
}

#[allow(clippy::too_many_arguments)]
fn warm(
    mut commands: Commands,
    run: Res<Run>,
    mats: Option<Res<LevelMaterials>>,
    shapes: Option<Res<Shapes>>,
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    mut warming: Query<(Entity, &mut Warming)>,
    arrived: Option<Res<crate::arch::Arrived>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut graded_assets: ResMut<Assets<GradedMaterial>>,
    mut warmed: Local<Option<(u64, u32)>>,
) {
    let here = (run.run_seed, run.depth);
    // Their pipelines made (queued a few frames since, and nothing left
    // waiting), or gone through, or a new run: the pieces have done their
    // work, and drawing them (into every shadow, too) costs.
    let made = arrived.is_none_or(|a| a.drawable);
    for (e, mut w) in &mut warming {
        w.age += 1;
        if w.floor != here || (w.age > QUEUED && made) {
            commands.entity(e).despawn();
        }
    }
    let (Some(mats), Some(shapes)) = (mats, shapes) else {
        return;
    };
    if *warmed == Some(here) || !(run.next_is_prepared() || run.crossing) {
        return;
    }
    *warmed = Some(here);
    let Ok(cam) = cams.single() else {
        return;
    };
    let (mut graded, mut plain) = mats.drawn_in(&run.next_floor());
    // A stage's props, graded with the stone round them (made with its
    // level: none may be about yet).
    let props = crate::prop_view::kinds();
    if let Some(grade) = graded
        .first()
        .and_then(|g| graded_assets.get(g))
        .map(|g| g.extension.clone())
    {
        graded.extend(props.iter().map(|m| {
            graded_assets.add(GradedMaterial {
                base: m.clone(),
                extension: grade.clone(),
            })
        }));
    }
    // And one of each kind of plain material there is (creatures, props,
    // the arches' own pieces), copied: what tells their pipelines apart
    // (`kind`).
    let mut kinds = HashSet::new();
    let mut copies: Vec<StandardMaterial> = standard
        .iter()
        .filter(|(_, m)| kinds.insert(kind(m)))
        .map(|(_, m)| m.clone())
        .collect();
    copies.extend(props.into_iter().filter(|m| kinds.insert(kind(m))));
    plain.extend(copies.into_iter().map(|m| standard.add(m)));
    let at =
        Transform::from_translation(cam.translation().with_y(DEEP)).with_scale(Vec3::splat(TINY));
    let mut count = 0;
    for shape in &shapes.0 {
        let piece = (
            Warming {
                floor: here,
                age: 0,
            },
            Mesh3d(shape.clone()),
            at,
            NoFrustumCulling,
        );
        for m in &graded {
            commands.spawn((piece.clone(), MeshMaterial3d(m.clone())));
            count += 1;
        }
        for m in &plain {
            commands.spawn((piece.clone(), MeshMaterial3d(m.clone())));
            count += 1;
        }
    }
    debug!("warming floor {}'s drawing: {count} pieces", run.depth + 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_quad_for_each_layout_and_the_props_kinds_apart() {
        let layouts: HashSet<Vec<&'static str>> = [(true, true), (false, true), (false, false)]
            .into_iter()
            .map(|(t, c)| {
                let mut names: Vec<_> = quad(t, c).attributes().map(|(a, _)| a.name).collect();
                names.sort_unstable();
                names
            })
            .collect();
        assert_eq!(layouts.len(), 3);
        // The level's own geometry's layout is among them.
        let mut level: Vec<_> = crate::level::QuadBuilder::default()
            .into_mesh()
            .attributes()
            .map(|(a, _)| a.name)
            .collect();
        level.sort_unstable();
        assert!(layouts.contains(&level), "{level:?}");
        // Each of the props' materials is a kind of its own.
        let kinds: HashSet<_> = crate::prop_view::kinds().iter().map(kind).collect();
        assert_eq!(kinds.len(), 4);
    }
}
