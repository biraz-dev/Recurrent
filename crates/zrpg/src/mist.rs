//! Low air: mist lying on the floors of the damp stages (the haunted
//! halls, the catacombs, the crypt) and a faint veil of heat low in the
//! ember deep, gathered round its vents.
//!
//! It is two thin sheets just above the floor, over every cell you can
//! walk, wearing one small cloud picture made in code that drifts across
//! them (the upper sheet a quarter turn round, so the two never move
//! together). The sheets are lit like any surface, so the mist glows where
//! a lantern, a torch or the moon reaches it and lies dark elsewhere; the
//! haze takes it with distance, where it becomes the pale far plane a long
//! view ends in; and it fades out toward the eye (`depth_grade.wgsl`), so
//! it lies ahead of you and never round your feet. Nothing of it is higher
//! than a creature's ankles.
//!
//! One mesh and one material a floor: one draw call. It is blended, and
//! so are the moonbeams, the halos, the dust and the pools of shade under
//! creatures (`contact.rs`); Bevy draws blended things in the order of
//! one point each, which for the mist is the middle of the whole floor.
//! So the mist is always drawn first of them ([`MIST_FIRST`]), after the
//! pools of shade it lies over: a beam then reaches its pool of light
//! through the mist beyond it, wherever on the floor you stand.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zrpg_core::rng::mix64;
use zrpg_core::{Floor, GridPos, Place, Theme};

use crate::atmosphere::{GradedMaterial, Look, air_on};
use crate::level::{QuadBuilder, cell_center, smoothstep};
use crate::rig::{self, Kind};
use crate::{Frame, Run, textures};

/// The cloud picture, in pixels across (a power of two: it has mips).
const CLOUD_PX: u32 = 64;
/// How many shades of thickness it is painted in.
const CLOUD_SHADES: f32 = 5.0;
/// Nothing of the mist lies higher than this: a creature's ankles.
pub const MIST_TOP: f32 = 0.13;
/// The mist's place among blended things (a material's `depth_bias`, which
/// is added to how near the eye a thing counts as being when they are put
/// in order, the farthest first): far enough back to be drawn before every
/// beam, halo and speck on any floor, and after the pools of shade
/// (`contact::POOLS_FIRST`). As a depth offset it is a few millionths of
/// the depth range: nothing moves.
pub const MIST_FIRST: f32 = -100.0;

/// One stage's low air.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Air {
    /// Its colour as lit (linear), and how thick it is at its thickest.
    color: [f32; 3],
    opacity: f32,
    /// How much it glows by itself (the ember deep's heat).
    glow: f32,
    /// The heights of its two sheets.
    heights: [f32; 2],
    /// How many cells one cloud picture covers.
    cells: f32,
    /// How fast it drifts, in pictures a second.
    drift: Vec2,
    /// Gone nearer the eye than the first distance, whole from the second.
    near: (f32, f32),
    /// It gathers round the stage's lava vents: whole within the first
    /// distance of one (across the ground), thinned to the last number's
    /// share of itself from the second on. `None`: even over the floor.
    gathers: Option<(f32, f32, f32)>,
}

impl Air {
    fn of(theme: Theme) -> Option<Air> {
        let mist = Air {
            color: [0.5, 0.5, 0.5],
            opacity: 0.4,
            glow: 0.0,
            heights: [0.045, 0.11],
            cells: 2.5,
            drift: Vec2::new(0.012, 0.007),
            near: (0.9, 2.6),
            gathers: None,
        };
        match theme {
            // Cold and pale, and only far off: an unlit hall has it for its
            // far ground, where the slabs give way to it. Nearer, or
            // thicker, it lay over the moon's pools as a second soft pool
            // above the first, and smeared the slabs a few steps ahead.
            Theme::Haunted => Some(Air {
                color: [0.5, 0.6, 0.85],
                opacity: 0.22,
                near: (3.0, 5.5),
                ..mist
            }),
            // Thin, pale grey, creeping, and only a step or two off: at
            // the wall's foot a thicker sheet ended on the rubble as a
            // pale band, a skirting of fog where the stones should meet
            // the flags.
            Theme::Catacombs => Some(Air {
                color: [0.55, 0.56, 0.58],
                opacity: 0.24,
                heights: [0.03, 0.075],
                drift: Vec2::new(0.008, 0.005),
                near: (1.4, 3.2),
                ..mist
            }),
            // Grey damp over the flags, where the candles reach it: thin
            // (the crypt's cold fill lights it three times as much as any
            // other stage's would, and its flags are to be counted, not
            // veiled), and low.
            Theme::Crypt => Some(Air {
                color: [0.5, 0.5, 0.62],
                opacity: 0.2,
                heights: [0.035, 0.08],
                ..mist
            }),
            // Heat, not mist: a thin red veil that glows by itself, moves
            // faster, and gathers round the vents; away from them there is
            // next to none, so the floor's dark stays dark.
            Theme::EmberDeep => Some(Air {
                color: [1.0, 0.3, 0.08],
                opacity: 0.12,
                glow: 0.7,
                heights: [0.035, 0.085],
                cells: 2.0,
                drift: Vec2::new(0.03, 0.02),
                near: (0.7, 2.2),
                gathers: Some((0.6, 2.0, 0.2)),
            }),
            // Dry places: gilded dust and ash are the air there.
            Theme::Tombs | Theme::FallenKeep => None,
        }
    }
}

pub struct MistPlugin;

impl Plugin for MistPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load)
            .add_systems(Update, (lay, drift).chain().in_set(Frame::Present));
    }
}

#[derive(Resource)]
pub(crate) struct MistAssets {
    cloud: Handle<Image>,
}

/// The mist of the floor shown.
#[derive(Component)]
struct Mist;

/// A cloud drifting across its sheets: the floor's shown, and the next
/// one's seen through the arch, which are one mist once you are there.
#[derive(Component)]
struct Drifting {
    material: Handle<GradedMaterial>,
    drift: Vec2,
}

/// Smooth noise that repeats every `period` cells, 0 to 1.
fn value_noise(x: f32, y: f32, period: i32, salt: u64) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |ix: i32, iy: i32| {
        let (ix, iy) = (ix.rem_euclid(period) as u64, iy.rem_euclid(period) as u64);
        (mix64(ix ^ (iy << 20) ^ (salt << 40)) >> 40) as f32 / (1u64 << 24) as f32
    };
    let (x0, y0) = (x0 as i32, y0 as i32);
    let (sx, sy) = (smoothstep(0.0, 1.0, fx), smoothstep(0.0, 1.0, fy));
    let near = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * sx;
    let far = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * sx;
    near + (far - near) * sy
}

/// How thick the cloud is at each pixel (0 to 1): banks and gaps, in a few
/// shades, repeating at the picture's edges.
fn cloud(x: u32, y: u32) -> f32 {
    let (u, v) = (x as f32 / CLOUD_PX as f32, y as f32 / CLOUD_PX as f32);
    let n = 0.55 * value_noise(u * 4.0, v * 4.0, 4, 1)
        + 0.3 * value_noise(u * 8.0, v * 8.0, 8, 2)
        + 0.15 * value_noise(u * 16.0, v * 16.0, 16, 3);
    let thick = smoothstep(0.32, 0.72, n);
    (thick * CLOUD_SHADES).round() / CLOUD_SHADES
}

fn cloud_image() -> Image {
    let n = CLOUD_PX;
    let data: Vec<u8> = (0..n * n)
        .flat_map(|i| [255, 255, 255, (cloud(i % n, i / n) * 255.0).round() as u8])
        .collect();
    let image = Image::new(
        Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    // Mips, so far mist is an even veil and never shimmers; it repeats.
    textures::kit_image_of(image, true)
}

fn load(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(MistAssets {
        cloud: images.add(cloud_image()),
    });
}

/// With the stages' darkness and air (`ZRPG_AIR`) the mist is shy of the
/// rock: it thins to nothing over this share of a cell toward a wall, so
/// it lies down the middle of a passage and out over a room's flags, and
/// its sheets never meet a wall's foot (where each cut the stone a hand
/// above the floor in a hard pale strip, plain to see across a room).
const MIST_SHY: f32 = 0.3;

/// The two sheets over every walkable cell of `floor` but the way on's
/// (where the passage goes on into the rock, the mist thins out to
/// nothing at the cell's edge). Where the air gathers round the vents (`Air::gathers`),
/// `vents` are their places. `shy`: it thins to nothing toward the rock
/// (`MIST_SHY`); otherwise it runs whole to every wall, as it always did.
fn sheets(floor: &Floor, air: &Air, vents: &[Vec3], shy: bool) -> QuadBuilder {
    debug_assert!(air.heights.iter().all(|&y| y <= MIST_TOP));
    let map = &floor.map;
    let mut b = QuadBuilder::default();
    let open = |p: GridPos| map.is_walkable(p) && p != floor.stairs;
    // Whole where every cell round a grid point holds mist or is rock;
    // nothing at the way on's edge; thinner away from the vents, where it
    // gathers round them.
    let thick = |x: i32, z: i32| {
        let by_stairs = [(x - 1, z - 1), (x, z - 1), (x - 1, z), (x, z)]
            .into_iter()
            .any(|(cx, cz)| GridPos::new(cx, cz) == floor.stairs);
        if by_stairs {
            return 0.0;
        }
        let Some((whole, thin, least)) = air.gathers else {
            return 1.0;
        };
        let at = Vec3::new(x as f32, 0.0, z as f32);
        let nearest = vents
            .iter()
            .map(|v| v.with_y(0.0).distance(at))
            .fold(f32::MAX, f32::min);
        1.0 - (1.0 - least) * smoothstep(whole, thin, nearest)
    };
    // The upper sheet a quarter turn round, and a little larger: the
    // drift carries the two different ways.
    let uv = |layer: usize, x: f32, z: f32| {
        let (x, z) = (x / air.cells, z / air.cells);
        if layer == 0 {
            [x, z]
        } else {
            [z * 0.8 + 0.37, -x * 0.8 + 0.61]
        }
    };
    for p in map.positions().filter(|&p| open(p)) {
        for (layer, &y) in air.heights.iter().enumerate() {
            if !shy {
                let corners = [(0, 1), (1, 1), (1, 0), (0, 0)].map(|(dx, dz)| (p.x + dx, p.y + dz));
                b.quad_rgba(
                    corners.map(|(x, z)| Vec3::new(x as f32, y, z as f32)),
                    corners.map(|(x, z)| uv(layer, x as f32, z as f32)),
                    corners.map(|(x, z)| [1.0, 1.0, 1.0, thick(x, z)]),
                );
                continue;
            }
            // Shy of the rock: the cell in nine, its outer ring thinning
            // to nothing on every edge and corner a wall stands at (a
            // cell with mist beyond an edge is whole across it, and the
            // two agree on every point they share).
            let rock = |dx: i32, dz: i32| !map.is_walkable(GridPos::new(p.x + dx, p.y + dz));
            let at = [0.0, MIST_SHY, 1.0 - MIST_SHY, 1.0];
            let whole = [
                [thick(p.x, p.y), thick(p.x + 1, p.y)],
                [thick(p.x, p.y + 1), thick(p.x + 1, p.y + 1)],
            ];
            let alpha = |i: usize, j: usize| {
                let (u, v) = (at[i], at[j]);
                let side = |k: usize| match k {
                    0 => -1,
                    3 => 1,
                    _ => 0,
                };
                let (dx, dz) = (side(i), side(j));
                let walled = (dx != 0 && rock(dx, 0))
                    || (dz != 0 && rock(0, dz))
                    || (dx != 0 && dz != 0 && rock(dx, dz));
                if walled {
                    return 0.0;
                }
                let near = whole[0][0] + (whole[0][1] - whole[0][0]) * u;
                let far = whole[1][0] + (whole[1][1] - whole[1][0]) * u;
                near + (far - near) * v
            };
            for i in 0..3 {
                for j in 0..3 {
                    let corners = [(i, j + 1), (i + 1, j + 1), (i + 1, j), (i, j)];
                    let place = |(i, j): (usize, usize)| (p.x as f32 + at[i], p.y as f32 + at[j]);
                    b.quad_rgba(
                        corners.map(|c| {
                            let (x, z) = place(c);
                            Vec3::new(x, y, z)
                        }),
                        corners.map(|c| {
                            let (x, z) = place(c);
                            uv(layer, x, z)
                        }),
                        corners.map(|(i, j)| [1.0, 1.0, 1.0, alpha(i, j)]),
                    );
                }
            }
        }
    }
    b
}

/// Lay the mist of the floor shown, when the floor changes.
#[allow(clippy::too_many_arguments)]
fn lay(
    mut commands: Commands,
    run: Res<Run>,
    assets: Res<MistAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<GradedMaterial>>,
    old: Query<(Entity, &Drifting), With<Mist>>,
    mut shown: Local<Option<(u64, u32)>>,
) {
    let _span = crate::spans::span("mist:lay");
    let id = Some((run.run_seed, run.depth));
    if *shown == id {
        return;
    }
    *shown = id;
    for (entity, mist) in &old {
        materials.remove(&mist.material);
        commands.entity(entity).despawn();
    }
    let Some((mesh, material, drift)) = make(
        &run.floor,
        (run.run_seed, run.depth),
        &assets,
        &mut meshes,
        &mut materials,
    ) else {
        return;
    };
    commands.spawn((
        Mist,
        Drifting {
            material: material.clone(),
            drift,
        },
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::default(),
        NotShadowCaster,
    ));
}

/// Spawn under `parent` the mist `floor` lies in (`id`: its run seed and
/// number), if any: seen through the arch (`beyond.rs`), where it drifts as
/// it will once you are there, or only warming its pipeline ahead of the
/// step through (`ahead.rs`), where it lies still.
pub(crate) fn spawn_drawn(
    parent: &mut ChildSpawnerCommands,
    floor: &Floor,
    id: (u64, u32),
    assets: Option<&MistAssets>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<GradedMaterial>,
    drifts: bool,
) {
    let Some((mesh, material, drift)) = assets.and_then(|a| make(floor, id, a, meshes, materials))
    else {
        return;
    };
    let mut mist = parent.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material.clone()),
        NotShadowCaster,
    ));
    if drifts {
        mist.insert(Drifting { material, drift });
    }
}

/// The mist `floor` (run seed and number `id`) lies in: its sheets, its
/// material and its drift; none where it has none.
fn make(
    floor: &Floor,
    id: (u64, u32),
    assets: &MistAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<GradedMaterial>,
) -> Option<(Handle<Mesh>, Handle<GradedMaterial>, Vec2)> {
    let (Place::Dungeon, Some(stage)) = (floor.place, floor.stage) else {
        return None;
    };
    let air = Air::of(stage.theme)?;
    // The vents it gathers round, as the floor's rig has them (`rig::plan`
    // is pure: these are the ones `level.rs` built).
    let vents: Vec<Vec3> = if air.gathers.is_some() {
        rig::plan(floor, rig::floor_seed(id.0, id.1), stage.theme)
            .iter()
            .filter(|f| f.kind == Kind::LavaVent)
            .map(|f| cell_center(f.cell))
            .collect()
    } else {
        Vec::new()
    };
    let sheets = sheets(floor, &air, &vents, air_on());
    if sheets.is_empty() {
        return None;
    }
    let [r, g, b] = air.color;
    let mut material = Look::stage(stage.theme).graded(StandardMaterial {
        base_color: Color::linear_rgba(r, g, b, air.opacity),
        base_color_texture: Some(assets.cloud.clone()),
        emissive: LinearRgba::rgb(r, g, b) * air.glow,
        // Matte: mist takes the light and mirrors nothing.
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        metallic: 0.0,
        alpha_mode: AlphaMode::Blend,
        depth_bias: MIST_FIRST,
        ..default()
    });
    material.extension.set_near_fade(air.near.0, air.near.1);
    let material = materials.add(material);
    Some((meshes.add(sheets.into_mesh()), material, air.drift))
}

/// The cloud drifts across the sheets.
fn drift(time: Res<Time>, mists: Query<&Drifting>, mut materials: ResMut<Assets<GradedMaterial>>) {
    let t = time.elapsed_secs();
    for mist in &mists {
        if let Some(mut m) = materials.get_mut(&mist.material) {
            let at = (mist.drift * t).fract_gl();
            m.base.uv_transform = Affine2::from_translation(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::dungeon::GenParams;

    #[test]
    fn the_cloud_repeats_and_has_banks_and_gaps() {
        // Smooth across its edges: the noise repeats at the picture's size.
        for i in 0..CLOUD_PX {
            let x = i as f32 / CLOUD_PX as f32 * 4.0;
            let a = value_noise(x, 0.0, 4, 1);
            let b = value_noise(x, 4.0, 4, 1);
            assert!((a - b).abs() < 1e-5, "{a} {b}");
            let (a, b) = (value_noise(0.0, x, 4, 1), value_noise(4.0, x, 4, 1));
            assert!((a - b).abs() < 1e-5);
        }
        let all: Vec<f32> = (0..CLOUD_PX * CLOUD_PX)
            .map(|i| cloud(i % CLOUD_PX, i / CLOUD_PX))
            .collect();
        let clear = all.iter().filter(|a| **a == 0.0).count() as f32 / all.len() as f32;
        let thick = all.iter().filter(|a| **a >= 0.8).count() as f32 / all.len() as f32;
        assert!((0.1..0.6).contains(&clear), "{clear} of it is clear");
        assert!((0.08..0.6).contains(&thick), "{thick} of it is thick");
        // A few shades, as painted.
        let mut shades: Vec<u32> = all.iter().map(|a| (a * 100.0).round() as u32).collect();
        shades.sort_unstable();
        shades.dedup();
        assert_eq!(shades.len(), CLOUD_SHADES as usize + 1);
    }

    #[test]
    fn mist_lies_low_where_the_stage_is_damp() {
        for theme in Theme::ALL {
            let damp = matches!(
                theme,
                Theme::Haunted | Theme::Catacombs | Theme::Crypt | Theme::EmberDeep
            );
            let air = Air::of(theme);
            assert_eq!(air.is_some(), damp, "{theme:?}");
            if let Some(air) = air {
                assert!(air.heights.iter().all(|&y| y > 0.02 && y <= MIST_TOP));
                assert!(air.near.0 < air.near.1 && air.near.0 >= 0.5);
                assert!(air.opacity <= 0.7);
                // Only the ember deep's glows, and gathers round the vents:
                // a veil of heat far thinner than any mist.
                assert_eq!(air.glow > 0.0, theme == Theme::EmberDeep);
                assert_eq!(air.gathers.is_some(), theme == Theme::EmberDeep);
                if theme == Theme::EmberDeep {
                    assert!(air.opacity <= 0.15);
                }
            }
        }
    }

    #[test]
    fn mist_seen_through_the_arch_drifts_as_it_will_once_you_are_there() {
        use bevy::ecs::system::RunSystemOnce;
        let id = (3, 0);
        let (floor, id) = (1..200)
            .map(|depth| (id.0, depth))
            .map(|id| (Floor::for_depth(id.0, id.1, &GenParams::default()), id))
            .find(|(f, _)| {
                f.place == Place::Dungeon && f.stage.is_some_and(|s| Air::of(s.theme).is_some())
            })
            .expect("a damp floor");
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<GradedMaterial>::default();
        let assets = MistAssets {
            cloud: Handle::default(),
        };
        let (mut seen, mut warmed) = (None, None);
        for (drifts, at) in [(true, &mut seen), (false, &mut warmed)] {
            let root = world.spawn_empty().id();
            world.commands().entity(root).with_children(|parent| {
                spawn_drawn(
                    parent,
                    &floor,
                    id,
                    Some(&assets),
                    &mut meshes,
                    &mut materials,
                    drifts,
                );
            });
            world.flush();
            let child = world.get::<Children>(root).unwrap()[0];
            let material = world.get::<MeshMaterial3d<GradedMaterial>>(child).unwrap();
            *at = Some(material.0.clone());
        }
        world.insert_resource(materials);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs(20));
        world.insert_resource(time);
        world.run_system_once(drift).unwrap();
        let materials = world.resource::<Assets<GradedMaterial>>();
        let moved = |m: Option<Handle<GradedMaterial>>| {
            let at = materials.get(&m.unwrap()).unwrap().base.uv_transform;
            at.translation != Vec2::ZERO
        };
        assert!(moved(seen), "through the arch it drifts");
        assert!(!moved(warmed), "a copy nobody sees lies still");
    }

    #[test]
    fn the_mist_is_drawn_before_every_other_blended_thing() {
        // Blended things are drawn farthest first, by one point each plus
        // their material's bias; a floor is at most a few dozen cells
        // across, so a bias of a hundred puts the mist behind them all, and
        // the pools of shade behind the mist.
        let params = GenParams::default();
        let across = (0..10)
            .map(|run| Floor::for_depth(run, 18, &params))
            .map(|f| f.map.width().max(f.map.height()))
            .max()
            .unwrap() as f32;
        assert!(MIST_FIRST < -across * 1.5, "{MIST_FIRST} against {across}");
        assert!(crate::contact::POOLS_FIRST < MIST_FIRST - across * 1.5);
    }

    #[test]
    fn heat_gathers_round_the_vents() {
        let params = GenParams::default();
        let floor = Floor::for_depth(5, 28, &params);
        let air = Air::of(Theme::EmberDeep).unwrap();
        let (_, _, least) = air.gathers.unwrap();
        // With no vent anywhere it is at its thinnest all over (but for
        // the way on's edge, where it is gone).
        let none = sheets(&floor, &air, &[], false);
        assert!(
            none.colors
                .iter()
                .all(|c| c[3] == 0.0 || (c[3] - least).abs() < 1e-6)
        );
        // Whole right at a vent, thinner with every step away from it.
        let start = cell_center(floor.start);
        let b = sheets(&floor, &air, &[start], false);
        let alpha_at = |d: f32| {
            b.positions
                .iter()
                .zip(&b.colors)
                .filter(|(p, c)| {
                    c[3] > 0.0
                        && (Vec3::new(p[0], 0.0, p[2]).distance(start.with_y(0.0)) - d).abs() < 0.3
                })
                .map(|(_, c)| c[3])
                .fold(0.0, f32::max)
        };
        assert!(alpha_at(0.7) > 0.9, "{}", alpha_at(0.7));
        assert!(alpha_at(3.0) < least + 1e-6);
    }

    #[test]
    fn the_sheets_cover_the_floor_but_not_the_stairs() {
        let params = GenParams::default();
        for run in 0..20 {
            let floor = Floor::for_depth(run, 18, &params);
            let air = Air::of(Theme::Haunted).unwrap();
            let b = sheets(&floor, &air, &[], false);
            let map = &floor.map;
            let cells = map
                .positions()
                .filter(|&p| map.is_walkable(p) && p != floor.stairs)
                .count();
            assert_eq!(b.positions.len(), cells * 2 * 4);
            let stairs = Vec3::new(
                floor.stairs.x as f32 + 0.5,
                0.0,
                floor.stairs.y as f32 + 0.5,
            );
            for ((p, n), c) in b.positions.iter().zip(&b.normals).zip(&b.colors) {
                assert!(n[1] > 0.99, "a sheet faces up");
                assert!(p[1] > 0.0 && p[1] <= MIST_TOP);
                let q = Vec3::new(p[0], 0.0, p[2]);
                // Over floor, never past the way on's edge; gone at it.
                let off = (q - stairs).abs();
                assert!(
                    off.x >= 0.5 - 1e-5 || off.z >= 0.5 - 1e-5,
                    "mist over the stairs"
                );
                let at_edge = off.x <= 0.5 + 1e-5 && off.z <= 0.5 + 1e-5;
                assert_eq!(c[3] == 0.0, at_edge, "{p:?}");
            }
        }
    }

    #[test]
    fn with_the_air_the_mist_is_shy_of_the_rock() {
        // `ZRPG_AIR`: each cell's sheet is cut in nine, and nothing of it
        // is left on an edge or a corner where a wall stands, so no sheet
        // meets a wall's foot; everywhere else it lies as it did, and
        // cells with mist either side of an edge agree across it.
        let params = GenParams::default();
        for run in 0..20 {
            let floor = Floor::for_depth(run, 18, &params);
            let air = Air::of(Theme::Haunted).unwrap();
            let b = sheets(&floor, &air, &[], true);
            let map = &floor.map;
            let cells = map
                .positions()
                .filter(|&p| map.is_walkable(p) && p != floor.stairs)
                .count();
            assert_eq!(b.positions.len(), cells * 2 * 9 * 4);
            let rock =
                |x: f32, z: f32| !map.is_walkable(GridPos::new(x.floor() as i32, z.floor() as i32));
            let stairs = Vec3::new(
                floor.stairs.x as f32 + 0.5,
                0.0,
                floor.stairs.y as f32 + 0.5,
            );
            let (mut whole, mut gone) = (0, 0);
            for ((p, n), c) in b.positions.iter().zip(&b.normals).zip(&b.colors) {
                assert!(n[1] > 0.99, "a sheet faces up");
                assert!(p[1] > 0.0 && p[1] <= MIST_TOP);
                // Whether rock lies within a hair of this point, on any side.
                let e = 1e-3;
                let by_rock = [(-e, -e), (e, -e), (-e, e), (e, e)]
                    .into_iter()
                    .any(|(dx, dz)| rock(p[0] + dx, p[2] + dz));
                let off = (Vec3::new(p[0], 0.0, p[2]) - stairs).abs();
                let by_stairs = off.x <= 0.5 + 1e-5 && off.z <= 0.5 + 1e-5;
                assert_eq!(c[3] == 0.0, by_rock || by_stairs, "{p:?}");
                if c[3] == 0.0 {
                    gone += 1;
                } else {
                    whole += 1;
                }
            }
            // The middle of every cell holds mist, and every floor has
            // walls it is shy of.
            assert!(whole >= cells * 2 * 4 && gone > 0, "{whole}, {gone}");
        }
    }
}
