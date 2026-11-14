//! The sandstone ruins: the run's first floor, built from the ruins asset kit
//! (`art/kits/sandstone-ruins-v1`). `tools/make_ruins.py` converts the kit's
//! eleven module meshes and its placement layout into `assets/ruins/level.bin`;
//! here every placed module is merged into one mesh per material, so the
//! whole ruin (about 39k triangles) draws in four calls.
//!
//! The kit works in metres on a 2 m grid; the game's cells are 1.0, so
//! everything is scaled by [`SCALE`]. Walls stand 2.0 (4 m) here, twice a
//! dungeon wall: the ruins are meant to feel open and tall.
//!
//! Materials follow the kit's contract: basecolor only (no normal or
//! roughness maps are supplied), high roughness, shared per material, with
//! repeat addressing for its tile candidates. The carved slot uses the plain
//! sandstone, as the kit asks, until its motif sheet gets authored UVs.
//!
//! Dressing, all from the kit's art: some walls and columns are mossy;
//! ferns grow at the feet of walls and vines hang down them (alpha-masked
//! cards, no collision, clear of the cell centres you walk through); the
//! pools drift; and a sky dome fades from the haze at the horizon to blue.

use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::prelude::*;
use zrpg_core::rng::mix64;
use zrpg_core::ruins::{Ground, ground};
use zrpg_core::{Facing, GridPos};

use crate::atmosphere::{GradedMaterial, Look, untonemapped};
use crate::kit_level::{self, MeshData};
use crate::level::{cell_center, grid_dir};
use crate::textures;
use crate::view::PlayerCamera;

/// Kit metres to game units: one 2 m kit cell is one game cell.
pub use crate::kit_level::SCALE;

const LEVEL: &[u8] = include_bytes!("../assets/ruins/level.bin");
const SANDSTONE: &[u8] = include_bytes!("../assets/ruins/sandstone.png");
const FLOOR: &[u8] = include_bytes!("../assets/ruins/floor.png");
const RUBBLE: &[u8] = include_bytes!("../assets/ruins/rubble.png");
const WATER: &[u8] = include_bytes!("../assets/ruins/water.png");
const MOSSY: &[u8] = include_bytes!("../assets/ruins/mossy.png");
const FERN: &[u8] = include_bytes!("../assets/ruins/fern.png");
const VINES: &[u8] = include_bytes!("../assets/ruins/vines.png");

/// Material slots in `level.bin`, as written by `tools/make_ruins.py`.
const SLOTS: usize = 5;
/// Which merged mesh each slot joins. M_Carved (2) shares the sandstone.
const SLOT_MESH: [usize; SLOTS] = [0, 1, 0, 2, 3];
const MESHES: usize = 5;
const WATER_MESH: usize = 3;
/// Masonry of a mossy instance joins this mesh instead of the sandstone.
const MOSSY_MESH: usize = 4;
/// Share of walls and columns that are damp and mossy.
const MOSSY_SHARE: f32 = 0.3;

/// Share of wall faces with a fern at their foot, and with vines down them.
const FERN_SHARE: f32 = 0.45;
const VINES_SHARE: f32 = 0.4;
/// Fern cluster size (it is wider than tall), and how far from the cell
/// centre it grows, towards the wall.
const FERN_SIZE: Vec2 = Vec2::new(0.5, 0.36);
const FERN_OUT: f32 = 0.34;
/// Vine card size; it hangs from the top of the 4 m wall.
const VINES_SIZE: Vec2 = Vec2::new(0.62, 0.95);
/// The walls are 0.2 m thick, centred on the cell edge; cards sit just off
/// their face.
const WALL_FACE: f32 = 0.5 - 0.2 * SCALE / 2.0 - 0.012;
const WALL_TOP: f32 = 4.0 * SCALE;

/// The water's slow drift, in texture repeats per second.
const WATER_DRIFT: Vec2 = Vec2::new(0.018, 0.011);

/// The sky: the haze at the horizon, rising to a soft blue overhead.
const SKY_ZENITH: Color = Color::srgb(0.55, 0.69, 0.86);
/// Inside the far clipping distance, beyond everything in the ruin.
const SKY_RADIUS: f32 = 30.0;

/// Afternoon sun, from high over the east: the corridor's roof and the
/// court walls throw real shadows, as in the kit's reference.
const SUN_COLOR: Color = Color::srgb(1.0, 0.88, 0.68);
const SUN_LUX: f32 = 1400.0;
/// A firelit doorway at the far end of the view you arrive to, as in the
/// kit's reference painting: its colour, lumens, reach, how far it stands
/// from the far wall, and how high.
const DOORWAY_FIRE: Color = Color::srgb(1.0, 0.7, 0.4);
const DOORWAY_LUMENS: f32 = 4000.0;
const DOORWAY_RANGE: f32 = 3.0;
const DOORWAY_INSET: f32 = 0.4;
const DOORWAY_HEIGHT: f32 = 0.6;
const SUN_TRAVEL: Vec3 = Vec3::new(-0.55, -0.78, -0.3);

/// Ground height at the centre of a ruins cell, in game units: the pool's
/// bed is 0.6 m down, and its stairs climb halfway by their centre.
pub fn surface(p: GridPos) -> f32 {
    SCALE
        * match ground(p) {
            Ground::Water => -0.6,
            Ground::Stairs => -0.3,
            Ground::Solid | Ground::Dry | Ground::Bridge => 0.0,
        }
}

/// The kit's floor and bridge slabs stand a few millimetres apart; looking
/// straight down a seam, you would see the sky through it. This fill, just
/// below the deepest slab, shows instead, dark in the slabs' shadow.
const FILL_DEPTH: f32 = -0.85 * SCALE;

#[derive(Resource)]
pub struct RuinsAssets {
    meshes: Vec<(Handle<Mesh>, Handle<GradedMaterial>)>,
    fill: (Handle<Mesh>, Handle<GradedMaterial>),
    foliage: Vec<(Handle<Mesh>, Handle<GradedMaterial>)>,
    sky: (Handle<Mesh>, Handle<StandardMaterial>),
    water: Handle<GradedMaterial>,
}

/// Marks the sky dome, which travels with the camera.
#[derive(Component)]
pub struct SkyDome;

pub fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GradedMaterial>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
) {
    let look = Look::RUINS;
    let mut material = |png: &[u8], roughness: f32| {
        // Tiles repeat: one texture per 2 m, so 4 m walls show it twice.
        let image = textures::kit_image(png, true);
        materials.add(look.graded(StandardMaterial {
            base_color_texture: Some(images.add(image)),
            perceptual_roughness: roughness,
            metallic: 0.0,
            reflectance: 0.25,
            ..default()
        }))
    };
    let mats = [
        material(SANDSTONE, 0.92),
        material(FLOOR, 0.9),
        material(RUBBLE, 0.95),
        // Opaque, as the kit suggests; a little sheen catches the sun.
        material(WATER, 0.35),
        material(MOSSY, 0.95),
    ];
    let water = mats[WATER_MESH].clone();
    let mut cutout = |png: &[u8]| {
        materials.add(look.graded(StandardMaterial {
            base_color_texture: Some(images.add(textures::embedded(png))),
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: None,
            perceptual_roughness: 0.85,
            reflectance: 0.2,
            ..default()
        }))
    };
    let (fern_mat, vines_mat) = (cutout(FERN), cutout(VINES));
    let Parsed {
        meshes: merged,
        wall_faces,
    } = parse(LEVEL);
    let (ferns, vines) = foliage(&wall_faces);
    let sky = plain.add(StandardMaterial {
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    let (w, d) = (18.0, 20.0);
    let fill = Plane3d::new(Vec3::Y, Vec2::new(w / 2.0, d / 2.0))
        .mesh()
        .build()
        .translated_by(Vec3::new(w / 2.0, FILL_DEPTH, d / 2.0));
    commands.insert_resource(RuinsAssets {
        fill: (meshes.add(fill), mats[1].clone()),
        foliage: vec![
            (meshes.add(ferns), fern_mat),
            (meshes.add(vines), vines_mat),
        ],
        sky: (meshes.add(sky_dome(&look)), sky),
        water,
        meshes: merged
            .into_iter()
            .zip(mats)
            .map(|(mesh, mat)| (meshes.add(mesh), mat))
            .collect(),
    });
}

/// The ruin's geometry and its sun, as children of the level.
pub fn spawn(parent: &mut ChildSpawnerCommands, assets: &RuinsAssets) {
    for (i, (mesh, material)) in assets.meshes.iter().enumerate() {
        let mut e = parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
        if i == WATER_MESH {
            e.insert(NotShadowCaster);
        }
    }
    let (mesh, material) = &assets.fill;
    parent.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        NotShadowCaster,
    ));
    // Foliage casts its leafy shadows (alpha-masked, not solid cards).
    for (mesh, material) in &assets.foliage {
        parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
    }
    let (mesh, material) = &assets.sky;
    parent.spawn((
        SkyDome,
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        NotShadowCaster,
        Transform::default(),
    ));
    parent.spawn((
        DirectionalLight {
            color: SUN_COLOR,
            illuminance: SUN_LUX,
            shadow_maps_enabled: true,
            ..default()
        },
        // One cascade covering what fog leaves visible keeps shadows cheap.
        CascadeShadowConfigBuilder {
            num_cascades: 1,
            maximum_distance: 22.0,
            ..default()
        }
        .build(),
        Transform::IDENTITY.looking_to(SUN_TRAVEL, Vec3::Y),
    ));
    parent.spawn((
        PointLight {
            color: DOORWAY_FIRE,
            intensity: DOORWAY_LUMENS,
            range: DOORWAY_RANGE,
            radius: 0.1,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(doorway_fire()),
    ));
}

/// Where the doorway fire burns: just inside the far end of the longest
/// line you can walk from where you arrive, so the first view ends on it.
fn doorway_fire() -> Vec3 {
    let floor = zrpg_core::ruins::floor();
    let reach = |dir: Facing| {
        let (mut at, mut n) = (floor.start, 0);
        while n < 40 && floor.map.can_step(at, dir) {
            at = at + dir;
            n += 1;
        }
        (n, at)
    };
    let dir = Facing::ALL
        .into_iter()
        .max_by_key(|&d| reach(d).0)
        .unwrap_or(Facing::North);
    let far = reach(dir).1;
    cell_center(far)
        + grid_dir(dir) * (0.5 - DOORWAY_INSET)
        + Vec3::Y * (surface(far) + DOORWAY_HEIGHT)
}

/// The pools drift slowly.
pub fn animate_water(
    time: Res<Time>,
    assets: Option<Res<RuinsAssets>>,
    mut materials: ResMut<Assets<GradedMaterial>>,
) {
    let Some(assets) = assets else {
        return;
    };
    let offset = (WATER_DRIFT * time.elapsed_secs()).fract();
    if let Some(mut m) = materials.get_mut(&assets.water) {
        m.base.uv_transform = bevy::math::Affine2::from_translation(offset);
    }
}

/// The sky dome stays centred on the camera, so its horizon is always the
/// true horizon.
pub fn follow_sky(
    cams: Query<&Transform, (With<PlayerCamera>, Without<SkyDome>)>,
    mut domes: Query<&mut Transform, With<SkyDome>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    for mut t in &mut domes {
        t.translation = cam.translation;
    }
}

/// A sphere coloured by height: the haze at and below the horizon, blending
/// to blue overhead. Colours are set before tonemapping, like the haze.
fn sky_dome(look: &Look) -> Mesh {
    let horizon = untonemapped(look.sky).to_linear();
    let zenith = untonemapped(SKY_ZENITH).to_linear();
    let mut mesh = Sphere::new(SKY_RADIUS).mesh().uv(32, 16);
    let colors: Vec<[f32; 4]> = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) => ps
            .iter()
            .map(|p| {
                let up = (p[1] / SKY_RADIUS).max(0.0);
                // Most of the change happens low, as in a real sky.
                let t = up.powf(0.6);
                horizon.mix(&zenith, t).to_f32_array()
            })
            .collect(),
        _ => unreachable!("sphere meshes have positions"),
    };
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}

/// Ferns at the feet of walls and vines down them, picked by a hash of the
/// wall face so the ruin always looks the same.
fn foliage(faces: &[(GridPos, Facing)]) -> (Mesh, Mesh) {
    let mut ferns = Cards::default();
    let mut vines = Cards::default();
    for &(cell, dir) in faces {
        let roll = |salt: u64| {
            let h = mix64((cell.x as u64) << 40 ^ (cell.y as u64) << 20 ^ (dir as u64) << 8 ^ salt);
            (h % 10_000) as f32 / 10_000.0
        };
        let toward = grid_dir(dir);
        let along = grid_dir(dir.right());
        let floor = cell_center(cell) + Vec3::Y * surface(cell);
        if ground(cell) == Ground::Dry && roll(1) < FERN_SHARE {
            // Two crossed cards, angled to the wall, nudged along it.
            let at = floor + toward * FERN_OUT + along * (roll(2) - 0.5) * 0.5;
            let scale = 0.8 + 0.4 * roll(3);
            for k in [-1.0, 1.0] {
                let across = (along + toward * k).normalize();
                ferns.card(at, across, FERN_SIZE * scale, false);
            }
        }
        if roll(4) < VINES_SHARE {
            let at = cell_center(cell)
                + toward * WALL_FACE
                + along * (roll(5) - 0.5) * 0.45
                + Vec3::Y * WALL_TOP;
            let length = 0.75 + 0.5 * roll(6);
            vines.card(at, along, VINES_SIZE * Vec2::new(1.0, length), true);
        }
    }
    (ferns.into_mesh(), vines.into_mesh())
}

/// Upright textured cards, built into one mesh.
#[derive(Default)]
struct Cards {
    data: MeshData,
}

impl Cards {
    /// A card centred on `at` horizontally, spanning along `across`. It
    /// stands up from `at`, or hangs down from it.
    fn card(&mut self, at: Vec3, across: Vec3, size: Vec2, hanging: bool) {
        let half = across * size.x / 2.0;
        let (bottom, top) = if hanging {
            (at - Vec3::Y * size.y, at)
        } else {
            (at, at + Vec3::Y * size.y)
        };
        let normal = across.cross(Vec3::Y).normalize();
        let d = &mut self.data;
        let base = d.positions.len() as u32;
        for (p, uv) in [
            (bottom - half, [0.0, 1.0]),
            (bottom + half, [1.0, 1.0]),
            (top + half, [1.0, 0.0]),
            (top - half, [0.0, 0.0]),
        ] {
            d.positions.push(p.to_array());
            d.normals.push(normal.to_array());
            d.uvs.push(uv);
        }
        d.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn into_mesh(self) -> Mesh {
        self.data.into_mesh()
    }
}

/// What `level.bin` holds, ready to use.
struct Parsed {
    /// One merged mesh per material.
    meshes: Vec<Mesh>,
    /// Walkable cells beside a wall, and which way the wall is.
    wall_faces: Vec<(GridPos, Facing)>,
}

/// Place every module instance and merge the lot by material; some walls
/// and columns, picked by a hash, are mossy.
fn parse(bytes: &[u8]) -> Parsed {
    let (meshes, mut r) = kit_level::parse(bytes, MESHES, |slot, instance| {
        let mossy = (mix64(instance as u64 ^ 0x6d05) % 1000) as f32 / 1000.0 < MOSSY_SHARE;
        match SLOT_MESH[slot] {
            0 if mossy => MOSSY_MESH,
            mesh => mesh,
        }
    });
    let wall_faces = (0..r.u32())
        .map(|_| {
            let x = r.u32() as i32;
            let y = r.u32() as i32;
            (GridPos::new(x, y), Facing::ALL[r.u32() as usize])
        })
        .collect();
    assert!(r.is_done(), "ruins level.bin has trailing data");
    Parsed {
        meshes: meshes.into_iter().map(MeshData::into_mesh).collect(),
        wall_faces,
    }
}

#[cfg(test)]
mod tests {
    use bevy::mesh::VertexAttributeValues;

    use super::*;

    fn positions(mesh: &Mesh) -> Vec<Vec3> {
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(v)) => {
                v.iter().map(|p| Vec3::from_array(*p)).collect()
            }
            _ => panic!("positions"),
        }
    }

    /// The kit's numbers survive conversion: about 39k triangles, the grid
    /// 18 x 20 cells, and heights in metres halved.
    #[test]
    fn ruins_land_on_the_game_grid() {
        let meshes = parse(LEVEL).meshes;
        let triangles: usize = meshes.iter().map(|m| m.indices().unwrap().len() / 3).sum();
        // 39,336 in the kit's full layout, less the floor slab the stairs replace.
        assert_eq!(triangles, 39_160);
        let all: Vec<Vec3> = meshes.iter().flat_map(positions).collect();
        let (min, max) = all.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
        assert!(min.x >= -0.01 && max.x <= 18.01, "{min} {max}");
        assert!(min.z >= -0.01 && max.z <= 20.01, "{min} {max}");
        // The corridor's ceiling slabs sit at 4 m and are 0.2 m thick.
        assert!((max.y - 4.2 * SCALE).abs() < 0.01, "{max}");
        // The pool bed is the lowest walking surface; slabs are 0.2 m thick.
        assert!((min.y - (-0.8 * SCALE)).abs() < 0.01, "{min}");
    }

    /// Dressing only goes where the kit put walls, beside cells you walk.
    #[test]
    fn foliage_grows_against_real_walls() {
        let faces = parse(LEVEL).wall_faces;
        assert!(faces.len() > 30, "{} wall faces", faces.len());
        let floor = zrpg_core::ruins::floor();
        for &(cell, dir) in &faces {
            assert!(floor.map.is_walkable(cell), "{cell:?}");
            assert!(!floor.map.is_walkable(cell + dir), "{cell:?} {dir:?}");
        }
        // The start corridor is lined with walls on both sides.
        let start = GridPos::new(2, 16);
        assert!(faces.contains(&(start, Facing::West)));
    }

    #[test]
    fn surfaces_step_down_into_the_pool() {
        assert_eq!(surface(GridPos::new(2, 17)), 0.0);
        assert_eq!(surface(GridPos::new(10, 11)), -0.15);
        assert_eq!(surface(GridPos::new(8, 12)), -0.3);
    }
}
