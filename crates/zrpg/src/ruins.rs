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
//! Materials: basecolor only, high roughness, shared per material. The
//! sandstone and the paving are the ruin's own, drawn texel by texel
//! (`tools/make_ruins_stone.py`) and painted in world space over the kit's
//! modules, which are laid flush ([`masonry`], `kit_level::Bake`): the
//! courses run on from module to module and round every corner, with no
//! groove where one module meets the next, and the same stones never stand
//! side by side. The carved lintels, capitals and the statue take the same
//! stone. The kit's rubble and water are laid into the ruin's colours.
//!
//! Dressing: some runs of wall are mossy along their length (moss in the
//! joints and over the lowest courses, `tools/make_ruins_moss.py`); ferns
//! grow at the feet of walls and vines hang down them (the kit's
//! alpha-masked cards, no collision, clear of the cell centres you walk
//! through); the pools drift; and a painted sky stands over it all, its
//! clouds and far hills melting into the warm haze at the horizon.

use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use zrpg_core::rng::mix64;
use zrpg_core::ruins::{Ground, ground};
use zrpg_core::{Facing, GridPos};

use crate::atmosphere::{GradedMaterial, Look};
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
const SKY: &[u8] = include_bytes!("../assets/ruins/sky.png");

/// The ruin's sandstone, dark to light, as `tools/make_ruins_stone.py`
/// draws it (`SANDSTONE` there), from its joints to its sun-bleached
/// cream, in the middle of which the kit's fallen blocks are laid.
const STONE_RAMP: [[u8; 3]; 7] = [
    [56, 41, 49],
    [78, 59, 61],
    [102, 79, 73],
    [126, 100, 86],
    [150, 122, 100],
    [171, 143, 114],
    [190, 163, 129],
];
/// The pools, dark to light: a deep green-teal low in saturation, so the
/// water sits in the stone's light instead of shining out of it like a
/// sticker; its ripples' crests a pale grey-green.
const WATER_RAMP: [[u8; 3]; 6] = [
    [22, 40, 44],
    [32, 58, 60],
    [46, 78, 76],
    [66, 100, 92],
    [98, 128, 114],
    [146, 166, 148],
];

/// How a material's picture is made: drawn for the ruin (its stone, its
/// paving), or a kit picture laid into one of the ruin's ramps, its luma
/// from `lo` to `hi` spread over the ramp ([`in_ramp`]).
#[derive(Clone, Copy)]
enum Paint {
    Drawn,
    Into(&'static [[u8; 3]], f32, f32),
}

/// A painted colour (sRGB, 0 to 1) laid into `ramp` by its luma, from
/// `lo` (the ramp's first tone) to `hi` (its last), stepping from tone to
/// tone as a palette does: in linear light, as `kit_image_mapped` wants.
fn in_ramp(c: Vec3, ramp: &[[u8; 3]], lo: f32, hi: f32) -> Vec3 {
    let luma = c.dot(Vec3::new(0.299, 0.587, 0.114));
    let t = ((luma - lo) / (hi - lo)).clamp(0.0, 1.0);
    let i = ((t * ramp.len() as f32) as usize).min(ramp.len() - 1);
    let [r, g, b] = ramp[i];
    let lin = Color::srgb_u8(r, g, b).to_linear();
    Vec3::new(lin.red, lin.green, lin.blue)
}

/// Material slots in `level.bin`, as written by `tools/make_ruins.py`.
const SLOTS: usize = 5;
/// Which merged mesh each slot joins. M_Carved (2) shares the sandstone.
const SLOT_MESH: [usize; SLOTS] = [0, 1, 0, 2, 3];
const MESHES: usize = 5;
const WATER_MESH: usize = 3;
/// Masonry of a mossy instance joins this mesh instead of the sandstone.
const MOSSY_MESH: usize = 4;
/// Share of walls and columns that are damp and mossy.
const MOSSY_SHARE: f32 = 0.55;

/// Share of wall faces with a fern at their foot, and with vines down them.
const FERN_SHARE: f32 = 0.6;
const VINES_SHARE: f32 = 0.55;
/// Fern cluster size (it is wider than tall), and how much larger it may
/// grow.
const FERN_SIZE: Vec2 = Vec2::new(0.5, 0.36);
const FERN_GROWTH: f32 = 1.2;
/// A fern is two cards crossed in front of its wall, each turned this far
/// (radians) from it, rooted as near the wall as keeps both wings of the
/// largest whole, in front of its face; and nudged along the wall by up to
/// half this, clear of a wall at either side.
const FERN_TURN: f32 = 0.5;
const FERN_SLIDE: f32 = 0.2;
/// A fern or vine that will not fit even in the middle of its wall (a
/// pilaster's capital beside a vine's top, a block at a fern's foot) is
/// tried this much narrower there before it is left out: a vine shows the
/// middle of its picture, a fern is smaller.
const NARROWER: f32 = 0.7;
/// Vine card size; it hangs from the top of the stone behind it, a 4 m
/// wall or a lower one.
const VINES_SIZE: Vec2 = Vec2::new(0.62, 0.95);
/// Where a vine looks for that top: this far into the stone behind it...
const VINE_PROBE: f32 = 0.06;
/// ...and how far above the ground its foot must stay.
const VINE_FOOT: f32 = 0.2;
/// The kit's walls are 0.4 m thick, centred on the cell edge (its 2 m wall
/// module spans 0.2 m either side); cards sit just off their face.
const WALL_FACE: f32 = 0.5 - 0.4 * SCALE / 2.0 - 0.012;
const WALL_TOP: f32 = 4.0 * SCALE;

/// The water's slow drift, in texture repeats per second.
const WATER_DRIFT: Vec2 = Vec2::new(0.018, 0.011);

/// Inside the far clipping distance, beyond everything in the ruin.
const SKY_RADIUS: f32 = 30.0;
/// The painted sky (`tools/make_ruins_stone.py`): half of the round of
/// it across its width, from this many degrees above the horizon (its top
/// row) to `SKY_LOW` below it (its last), stored over `SKY_GAIN` as the
/// colours the tonemapper turns into the painting.
const SKY_HIGH: f32 = 70.0;
const SKY_LOW: f32 = -10.0;
const SKY_GAIN: f32 = 10.0;

/// Afternoon sun, from high over the west: the walls you face as you
/// cross the court (east, and north up the first corridor) stand in it, a
/// lit middle beyond the cool shade of the corridor's roof, and the court
/// walls throw real shadows, as in the kit's reference.
pub(crate) const SUN_COLOR: Color = Color::srgb(1.0, 0.88, 0.68);
const SUN_LUX: f32 = 1400.0;
/// A firelit doorway at the far end of the view you arrive to, as in the
/// kit's reference painting: its colour, lumens, reach, how far it stands
/// from the far wall, and how high.
const DOORWAY_FIRE: Color = Color::srgb(1.0, 0.7, 0.4);
const DOORWAY_LUMENS: f32 = 4000.0;
const DOORWAY_RANGE: f32 = 3.0;
const DOORWAY_INSET: f32 = 0.4;
const DOORWAY_HEIGHT: f32 = 0.6;
const SUN_TRAVEL: Vec3 = Vec3::new(0.55, -0.78, -0.3);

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
/// straight down a seam, you would see the sky through it. This fill, well
/// below the deepest slab, shows instead, dark in the slabs' shadow.
pub(crate) const FILL_DEPTH: f32 = -0.9;

#[derive(Resource)]
pub struct RuinsAssets {
    meshes: Vec<(Handle<Mesh>, Handle<GradedMaterial>)>,
    fill: (Handle<Mesh>, Handle<GradedMaterial>),
    foliage: Vec<(Handle<Mesh>, Handle<GradedMaterial>)>,
    sky: (Handle<Mesh>, Handle<StandardMaterial>),
    water: Handle<GradedMaterial>,
    /// The sandstone and the paving, for the way on's gate and its slab.
    sandstone: Handle<GradedMaterial>,
    paving: Handle<GradedMaterial>,
}

impl RuinsAssets {
    pub(crate) fn sandstone(&self) -> Handle<GradedMaterial> {
        self.sandstone.clone()
    }

    pub(crate) fn paving(&self) -> Handle<GradedMaterial> {
        self.paving.clone()
    }
}

/// Marks the sky dome, which travels with the camera.
#[derive(Component)]
pub struct SkyDome;

/// The ruins' own systems, beyond what the level runs for every place.
/// None yet.
pub struct RuinsPlugin;

impl Plugin for RuinsPlugin {
    fn build(&self, _app: &mut App) {}
}

pub fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GradedMaterial>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
) {
    let look = Look::RUINS;
    let mut material = |png: &[u8], roughness: f32, paint: Paint| {
        // Tiles repeat. The stone drawn texel by texel keeps its joints in
        // its mips, so a wall a few cells off still shows its courses; the
        // kit's rubble and water are laid into the ruin's own colours.
        let image = match paint {
            Paint::Drawn => textures::drawn_kit_image(png, true),
            Paint::Into(ramp, lo, hi) => {
                textures::kit_image_mapped(png, true, |c| in_ramp(c, ramp, lo, hi))
            }
        };
        materials.add(look.graded(StandardMaterial {
            base_color_texture: Some(images.add(image)),
            perceptual_roughness: roughness,
            metallic: 0.0,
            reflectance: 0.25,
            ..default()
        }))
    };
    let mats = [
        material(SANDSTONE, 0.92, Paint::Drawn),
        material(FLOOR, 0.9, Paint::Drawn),
        material(RUBBLE, 0.95, Paint::Into(&STONE_RAMP, 0.42, 0.7)),
        // Opaque, as the kit suggests; a little sheen catches the sun.
        material(WATER, 0.35, Paint::Into(&WATER_RAMP, 0.24, 0.58)),
        material(MOSSY, 0.95, Paint::Drawn),
    ];
    let water = mats[WATER_MESH].clone();
    let (sandstone, paving) = (mats[0].clone(), mats[1].clone());
    // Mips that keep the leaves' coverage: no sparkle at a slant or far off.
    let mut cutout = |png: &[u8]| {
        materials.add(look.graded(StandardMaterial {
            base_color_texture: Some(images.add(textures::cutout_image(png))),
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
    let (ferns, vines) = foliage(&wall_faces, &stone(&merged), &tops(&merged));
    let mut sky_image = textures::embedded(SKY);
    sky_image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });
    let sky = plain.add(StandardMaterial {
        base_color: Color::linear_rgb(SKY_GAIN, SKY_GAIN, SKY_GAIN),
        base_color_texture: Some(images.add(sky_image)),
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
        sky: (meshes.add(sky_dome()), sky),
        water,
        sandstone,
        paving,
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

/// A sphere wearing the painted sky: its width twice round, its rows by
/// elevation (`SKY_HIGH` to `SKY_LOW`; above and below, its first and last
/// rows), a texel to about a pixel of the canvas.
fn sky_dome() -> Mesh {
    let mut mesh = Sphere::new(SKY_RADIUS).mesh().uv(96, 64);
    let uvs: Vec<[f32; 2]> = match (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_UV_0),
    ) {
        (
            Some(VertexAttributeValues::Float32x3(ps)),
            Some(VertexAttributeValues::Float32x2(uvs)),
        ) => ps
            .iter()
            .zip(uvs)
            .map(|(p, uv)| {
                let up = (p[1] / SKY_RADIUS).clamp(-1.0, 1.0).asin().to_degrees();
                let v = ((SKY_HIGH - up) / (SKY_HIGH - SKY_LOW)).clamp(0.0, 1.0);
                [uv[0] * 2.0, v]
            })
            .collect(),
        _ => unreachable!("sphere meshes have positions and UVs"),
    };
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh
}

/// Ferns at the feet of walls and vines down them, picked by a hash of the
/// wall face so the ruin always looks the same. Every card stands clear of
/// the `stone` ([`clear_of`]): one that would go into it (a pilaster beside
/// it, a block at the foot of a wall) moves to the middle of its wall, then
/// narrows (`NARROWER`), and only if that will not do either is left out.
/// A vine hangs from the top of the stone behind it, found among the
/// `tops` ([`stone_top`]): walls are not all 4 m, and one hung from a
/// fixed height stood up into the sky over a lower one.
fn foliage(faces: &[(GridPos, Facing)], stone: &[[Vec3; 3]], tops: &[[Vec3; 3]]) -> (Mesh, Mesh) {
    let mut ferns = Cards::default();
    let mut vines = Cards::default();
    for &(cell, dir) in faces {
        let roll = |salt: u64| face_roll(cell, dir, salt);
        let toward = grid_dir(dir);
        let along = grid_dir(dir.right());
        let floor = cell_center(cell) + Vec3::Y * surface(cell);
        let close = |faces: &[[Vec3; 3]]| -> Vec<[Vec3; 3]> {
            faces
                .iter()
                .filter(|t| t.iter().any(|p| p.xz().distance(floor.xz()) < 1.5))
                .copied()
                .collect()
        };
        let (near, near_tops) = (close(stone), close(tops));
        if ground(cell) == Ground::Dry && roll(1) < FERN_SHARE {
            // Two crossed cards, turned a little from the wall, nudged
            // along it.
            let reach = FERN_SIZE.x * FERN_GROWTH * 0.5 * FERN_TURN.sin();
            let scale = 1.0 + (FERN_GROWTH - 1.0) * (roll(3) * 2.0 - 1.0);
            let fern = |(slide, size): (f32, f32)| {
                let at = floor + toward * (WALL_FACE - reach) + along * slide;
                [-1.0, 1.0].map(|k| {
                    let across = along * FERN_TURN.cos() + toward * k * FERN_TURN.sin();
                    corners(at, across, FERN_SIZE * scale * size, false)
                })
            };
            let tries = [
                ((roll(2) - 0.5) * FERN_SLIDE, 1.0),
                (0.0, 1.0),
                (0.0, NARROWER),
            ];
            if let Some(cards) = tries
                .map(fern)
                .into_iter()
                .find(|cards| cards.iter().all(|c| clear_of(&near, cell, c)))
            {
                cards.iter().for_each(|c| ferns.card(c, 1.0));
            }
        }
        if roll(4) < VINES_SHARE {
            let length = 0.75 + 0.5 * roll(6);
            let vine = |(slide, width): (f32, f32)| {
                let size = VINES_SIZE * Vec2::new(width, length);
                let at = cell_center(cell) + toward * WALL_FACE + along * slide;
                // The top of the stone behind its top edge, the lowest of
                // three points along it.
                let half = along * size.x * 0.49;
                let behind = toward * VINE_PROBE;
                let mut top = WALL_TOP;
                for p in [at - half, at, at + half] {
                    top = top.min(stone_top(&near_tops, p + behind, surface(cell))?);
                }
                let card = corners(at + Vec3::Y * top, along, size, true);
                (top - size.y > surface(cell) + VINE_FOOT).then_some((card, width))
            };
            let tries = [((roll(5) - 0.5) * 0.45, 1.0), (0.0, 1.0), (0.0, NARROWER)];
            if let Some((card, width)) = tries
                .into_iter()
                .filter_map(vine)
                .find(|(c, _)| clear_of(&near, cell, c))
            {
                vines.card(&card, width);
            }
        }
    }
    (ferns.into_mesh(), vines.into_mesh())
}

/// A stable number in 0..1 for the wall face of `cell` toward `dir`, one
/// per `salt`.
fn face_roll(cell: GridPos, dir: Facing, salt: u64) -> f32 {
    let h = mix64((cell.x as u64) << 40 ^ (cell.y as u64) << 20 ^ (dir as u64) << 8 ^ salt);
    (h % 10_000) as f32 / 10_000.0
}

/// The ruin's upright faces (walls, columns, blocks; floors and slabs
/// aside), as triangles: what foliage stands clear of.
fn stone(meshes: &[Mesh]) -> Vec<[Vec3; 3]> {
    triangles(meshes, |n| n.y.abs() < 0.7)
}

/// The ruin's faces turned up (floors, slabs, the tops of walls; not the
/// undersides of the corridor's roof): where a vine finds the top of the
/// stone behind it.
fn tops(meshes: &[Mesh]) -> Vec<[Vec3; 3]> {
    triangles(meshes, |n| n.y >= 0.7)
}

/// The triangles of `meshes` whose normal `keep` keeps.
fn triangles(meshes: &[Mesh], keep: impl Fn(Vec3) -> bool) -> Vec<[Vec3; 3]> {
    let mut out = Vec::new();
    for mesh in meshes {
        let Some(VertexAttributeValues::Float32x3(ps)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let Some(indices) = mesh.indices() else {
            continue;
        };
        let idx: Vec<usize> = indices.iter().collect();
        for t in idx.chunks_exact(3) {
            let tri = [t[0], t[1], t[2]].map(|i| Vec3::from_array(ps[i]));
            let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
            if keep(n) {
                out.push(tri);
            }
        }
    }
    out
}

/// The top of the stone under `p` (its height aside): the first of the
/// `tops` straight down from the top of a wall, above `ground`; none if
/// nothing stands there.
fn stone_top(tops: &[[Vec3; 3]], p: Vec3, ground: f32) -> Option<f32> {
    let (a, b) = (p.with_y(WALL_TOP + 0.01), p.with_y(ground + 0.05));
    tops.iter()
        .filter_map(|t| hit(a, b, t))
        .min_by(f32::total_cmp)
        .map(|at| a.y + (b.y - a.y) * at)
}

/// Whether a card with `corners`, growing in `cell`, stands clear of the
/// `stone`: from the middle of its cell out to each corner (at the corner's
/// height, but above the slabs' bevelled edges underfoot), nothing is in
/// the way, so no leaf is buried in a wall or sliced off by one.
fn clear_of(stone: &[[Vec3; 3]], cell: GridPos, corners: &[Vec3; 4]) -> bool {
    let middle = corners.iter().sum::<Vec3>() / 4.0;
    corners.iter().all(|&corner| {
        // A hair inside the card, off the wall's top edge.
        let mut corner = middle + (corner - middle) * 0.98;
        corner.y = corner.y.max(surface(cell) + 0.05);
        let centre = cell_center(cell).with_y(corner.y);
        !stone.iter().any(|t| crosses(centre, corner, t))
    })
}

/// Whether the segment from `a` to `b` passes through triangle `t`.
fn crosses(a: Vec3, b: Vec3, t: &[Vec3; 3]) -> bool {
    hit(a, b, t).is_some()
}

/// Where the segment from `a` to `b` passes through triangle `t`, as a
/// share of the way from `a` (Möller and Trumbore).
fn hit(a: Vec3, b: Vec3, t: &[Vec3; 3]) -> Option<f32> {
    let (e1, e2, d) = (t[1] - t[0], t[2] - t[0], b - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = (a - t[0]) / det;
    let (u, q) = (s.dot(p), s.cross(e1));
    let (v, at) = (d.dot(q), e2.dot(q));
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&at)).then_some(at)
}

/// The corners of an upright card centred on `at` horizontally, spanning
/// along `across`, standing up from `at` or hanging down from it: bottom
/// left, bottom right, top right, top left.
fn corners(at: Vec3, across: Vec3, size: Vec2, hanging: bool) -> [Vec3; 4] {
    let half = across * size.x / 2.0;
    let (bottom, top) = if hanging {
        (at - Vec3::Y * size.y, at)
    } else {
        (at, at + Vec3::Y * size.y)
    };
    [bottom - half, bottom + half, top + half, top - half]
}

/// Upright textured cards, built into one mesh.
#[derive(Default)]
struct Cards {
    data: MeshData,
}

impl Cards {
    /// A card with these [`corners`], showing `width` of its picture
    /// across it, from the middle.
    fn card(&mut self, corners: &[Vec3; 4], width: f32) {
        let normal = (corners[1] - corners[0]).cross(Vec3::Y).normalize();
        let d = &mut self.data;
        let base = d.positions.len() as u32;
        let (u0, u1) = (0.5 - width * 0.5, 0.5 + width * 0.5);
        for (&p, uv) in corners
            .iter()
            .zip([[u0, 1.0], [u1, 1.0], [u1, 0.0], [u0, 0.0]])
        {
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

/// The kit's material slots for its walls and paving, as `level.bin`
/// numbers them.
const SANDSTONE_SLOT: usize = 0;
const FLOOR_SLOT: usize = 1;
const CARVED_SLOT: usize = 2;
/// The modules that stand in runs, as `level.bin` numbers them (the kit's
/// module names, sorted): the parapet and the wall.
const RAIL_MODULE: usize = 4;
const WALL_MODULE: usize = 9;
/// The walls' painting covers four cells along a wall and its full 4 m
/// height; the paving's, two cells square (`tools/make_ruins_stone.py`).
const WALL_PAINTING: Vec2 = Vec2::new(4.0, 2.0);
const PAVING_PAINTING: Vec2 = Vec2::new(2.0, 2.0);

/// The straight run of wall (or parapet) an instance stands in: which way
/// it runs and the line it stands on, as one number. Other pieces stand
/// alone.
fn run(placed: &kit_level::Placed) -> Option<u64> {
    if placed.module != WALL_MODULE && placed.module != RAIL_MODULE {
        return None;
    }
    // The kit's walls and parapets run along their own X.
    let along = placed.linear * Vec3::X;
    let t = placed.translation;
    let (axis, line) = if along.x.abs() > along.z.abs() {
        (1u64, t.z)
    } else {
        (2u64, t.x)
    };
    Some(axis << 32 | (line * 10.0).round() as i64 as u32 as u64)
}

/// How the ruin's pieces are baked: its sandstone (walls, parapets,
/// columns, carved lintels and capitals, the statue) and its paving
/// painted in world space, so the courses run on from module to module and
/// round the corners and no two cells show the same stones; walls and
/// paving flush, so no groove marks where one module meets the next (the
/// painting draws the joints). Each run of wall starts its painting at
/// its own place along it. The rubble and the water keep the kit's own.
///
/// The tops of walls and parapets show their courses across them, as
/// coping stones, not along them like planks.
fn masonry(slot: usize, placed: &kit_level::Placed) -> kit_level::Bake {
    let key = run(placed);
    let offset = key.map_or(0.0, |key| (mix64(key ^ 0x51a7) % 64) as f32 / 16.0);
    let along_x = key.is_some_and(|key| key >> 32 == 1);
    match slot {
        SANDSTONE_SLOT | CARVED_SLOT => kit_level::Bake {
            flush: slot == SANDSTONE_SLOT,
            world_uv: Some(WALL_PAINTING),
            u_offset: offset,
            turn_tops: along_x,
        },
        FLOOR_SLOT => kit_level::Bake {
            flush: true,
            world_uv: Some(PAVING_PAINTING),
            u_offset: 0.0,
            turn_tops: false,
        },
        _ => kit_level::Bake::default(),
    }
}

/// What `level.bin` holds, ready to use.
struct Parsed {
    /// One merged mesh per material.
    meshes: Vec<Mesh>,
    /// Walkable cells beside a wall, and which way the wall is.
    wall_faces: Vec<(GridPos, Facing)>,
}

/// Place every module instance and merge the lot by material. The
/// masonry (walls, parapets, columns, the carved lintels and capitals,
/// the statue) and the paving are painted in world space, walls and paving
/// laid flush ([`masonry`]); some runs of wall, picked by a hash of their
/// line, are mossy along their whole length.
fn parse(bytes: &[u8]) -> Parsed {
    let (meshes, mut r) = kit_level::parse_placed(
        bytes,
        MESHES,
        |slot, _, placed| {
            // Only walls take moss, a whole run at a time: the low
            // parapets, the plinths and the columns would be green from end
            // to end (or over their tops) under the moss's metre.
            let mossy = placed.module == WALL_MODULE
                && run(placed)
                    .is_some_and(|key| (mix64(key ^ 0x6d05) % 1000) as f32 / 1000.0 < MOSSY_SHARE);
            match SLOT_MESH[slot] {
                0 if mossy => MOSSY_MESH,
                mesh => mesh,
            }
        },
        masonry,
    );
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

    /// Every vine and fern card stands proud of the stone ([`clear_of`]):
    /// none is buried in a wall or sliced off by one, every face the kit
    /// means to carry a vine shows one, and nearly every fern grows. (Placed
    /// for walls 0.2 m thick, every vine was buried in the 0.4 m stone, and
    /// many ferns lost their wall-side wing.) Every vine has stone behind
    /// the whole of its top edge: none stands up into the sky over a wall
    /// lower than the rest.
    #[test]
    fn foliage_stands_in_front_of_the_stone() {
        let Parsed { meshes, wall_faces } = parse(LEVEL);
        let stone = stone(&meshes);
        let (ferns, vines) = foliage(&wall_faces, &stone, &tops(&meshes));
        let cards = |mesh: &Mesh| -> Vec<[Vec3; 4]> {
            positions(mesh)
                .chunks_exact(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect()
        };
        let (ferns, vines) = (cards(&ferns), cards(&vines));
        let cell_of = |card: &[Vec3; 4]| {
            let middle = card.iter().sum::<Vec3>() / 4.0;
            GridPos::new(middle.x.floor() as i32, middle.z.floor() as i32)
        };
        for card in ferns.iter().chain(&vines) {
            assert!(
                clear_of(&stone, cell_of(card), card),
                "{card:?} in the stone"
            );
        }
        // Just under each vine's top edge, at either end and in the middle,
        // stone stands right behind it (a wall's face, or its coping's
        // bevel).
        let all = triangles(&meshes, |_| true);
        let mut low = 0;
        for card in &vines {
            let (left, right) = (card[3], card[2]);
            let middle = card.iter().sum::<Vec3>() / 4.0;
            let out = (middle - cell_center(cell_of(card))).with_y(0.0);
            let into = if out.x.abs() > out.z.abs() {
                Vec3::X * out.x.signum()
            } else {
                Vec3::Z * out.z.signum()
            };
            for k in [0.02, 0.5, 0.98] {
                let p = left.lerp(right, k) - Vec3::Y * 0.02;
                assert!(
                    all.iter().any(|t| crosses(p, p + into * 0.1, t)),
                    "{card:?}: no stone behind its top at {p}"
                );
            }
            low += usize::from(left.y < WALL_TOP - 0.05);
        }
        // Some hang from walls lower than the rest (the court's, behind
        // the pool).
        assert!(low > 0, "every vine hangs from the top of a 4 m wall");
        let meant = |share: f32, salt: u64, fern: bool| {
            let faces = wall_faces.iter().filter(|&&(cell, dir)| {
                face_roll(cell, dir, salt) < share && (!fern || ground(cell) == Ground::Dry)
            });
            faces.count()
        };
        assert_eq!(vines.len(), meant(VINES_SHARE, 4, false), "a vine left out");
        let ferns_meant = meant(FERN_SHARE, 1, true);
        assert!(
            ferns.len() / 2 * 10 >= ferns_meant * 9,
            "{} of {ferns_meant} ferns",
            ferns.len() / 2
        );
        // Where vines used to hang, as far out as walls 0.2 m thick would
        // have their face, they would be in the stone.
        let old_face = 0.5 - 0.2 * SCALE / 2.0 - 0.012;
        let buried = vines.iter().filter(|card| {
            let cell = cell_of(card);
            let out = (card[0] - cell_center(cell)).with_y(0.0);
            let into = if out.x.abs() > out.z.abs() {
                Vec3::X * out.x.signum()
            } else {
                Vec3::Z * out.z.signum()
            };
            let moved = card.map(|p| p + into * (old_face - WALL_FACE));
            !clear_of(&stone, cell, &moved)
        });
        let buried = buried.count();
        assert!(
            buried * 2 > vines.len(),
            "{buried} of {} buried",
            vines.len()
        );
    }

    fn uvs(mesh: &Mesh) -> Vec<Vec2> {
        match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(v)) => {
                v.iter().map(|p| Vec2::from_array(*p)).collect()
            }
            _ => panic!("uvs"),
        }
    }

    fn normals(mesh: &Mesh) -> Vec<Vec3> {
        match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(v)) => {
                v.iter().map(|p| Vec3::from_array(*p)).collect()
            }
            _ => panic!("normals"),
        }
    }

    /// The masonry is painted in world space, so the courses run on from
    /// module to module: every upright face of stone takes its rows from
    /// its height alone (the painting's last row at the ground), and the
    /// paving its texels from where it lies. Walls and paving are laid
    /// flush: no vertex stands a chamfer's width off a cell's edge or a
    /// course's bed, where a dark groove showed every module's seam.
    #[test]
    fn the_masonry_is_painted_in_world_space_and_laid_flush() {
        let meshes = parse(LEVEL).meshes;
        for (i, mesh) in meshes.iter().enumerate() {
            if i == WATER_MESH || i == SLOT_MESH[3] {
                continue;
            }
            let painting = if i == SLOT_MESH[FLOOR_SLOT] {
                PAVING_PAINTING
            } else {
                WALL_PAINTING
            };
            for ((p, n), uv) in positions(mesh).iter().zip(normals(mesh)).zip(uvs(mesh)) {
                if n.y.abs() < 0.7 {
                    assert!((uv.y - (1.0 - p.y / painting.y)).abs() < 1e-4, "{p} {uv}");
                } else if i == SLOT_MESH[FLOOR_SLOT] {
                    assert!((uv - p.xz() / painting.x).length() < 1e-4, "{p} {uv}");
                }
            }
        }
        // The mossy walls and the paving are all flush-laid modules: on the
        // kit's 0.1 m grid (0.05 here) or well clear of it.
        let grid = kit_level::FLUSH_GRID * SCALE;
        for i in [MOSSY_MESH, SLOT_MESH[FLOOR_SLOT]] {
            assert!(!positions(&meshes[i]).is_empty());
            for p in positions(&meshes[i]) {
                for c in p.to_array() {
                    let off = (c - (c / grid).round() * grid).abs();
                    assert!(
                        !(0.002..=kit_level::FLUSH_SNAP * SCALE).contains(&off),
                        "{p} lies a chamfer off the grid"
                    );
                }
            }
        }
    }

    /// Moss grows along whole runs of wall: two walls standing in one
    /// line are one run (both mossy or both clean), a wall across it is
    /// another, and only walls are ever mossy, never a column or the
    /// statue in the middle of a cell.
    #[test]
    fn moss_runs_the_length_of_a_wall() {
        let wall = |linear: Mat3, translation: Vec3| kit_level::Placed {
            module: WALL_MODULE,
            linear,
            translation,
        };
        let turned = Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let a = run(&wall(Mat3::IDENTITY, Vec3::new(3.0, 0.0, 8.0)));
        let b = run(&wall(Mat3::IDENTITY, Vec3::new(11.0, 0.0, 8.0)));
        let c = run(&wall(turned, Vec3::new(3.0, 0.0, 8.0)));
        assert!(a.is_some() && a == b && a != c, "{a:?} {b:?} {c:?}");
        let column = kit_level::Placed {
            module: WALL_MODULE - 8,
            linear: Mat3::IDENTITY,
            translation: Vec3::ZERO,
        };
        assert_eq!(run(&column), None);
        let meshes = parse(LEVEL).meshes;
        let mossy = positions(&meshes[MOSSY_MESH]);
        assert!(!mossy.is_empty(), "some wall is mossy");
        for p in &mossy {
            let edge = |c: f32| (c - c.round()).abs() <= 0.1 + 1e-4;
            assert!(edge(p.x) || edge(p.z), "{p}: moss off a wall's line");
        }
    }

    #[test]
    fn surfaces_step_down_into_the_pool() {
        assert_eq!(surface(GridPos::new(2, 17)), 0.0);
        assert_eq!(surface(GridPos::new(10, 11)), -0.15);
        assert_eq!(surface(GridPos::new(8, 12)), -0.3);
    }
}
