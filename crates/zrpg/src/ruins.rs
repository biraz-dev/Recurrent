//! The sandstone ruins: the run's first floor, built from the ruins asset kit
//! (`art/kits/sandstone-ruins-v1`). `tools/make_ruins.py` converts the kit's
//! eleven module meshes and its placement layout into `assets/ruins/level.bin`;
//! here every placed module is merged into one mesh per material, less
//! what is never seen ([`shown`]: of the kit's 39k triangles, about 12k
//! are drawn), and cut into a few pieces so what is out of view is not
//! drawn ([`PIECE`]). The software WebGL the web check runs on (and a
//! phone's) feels every triangle: `examples/frametime.rs` times it.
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
//! stone. The kit's rubble is laid into the ruin's colours; the pools are
//! drawn for it, painted in world space as the paving is.
//!
//! Dressing: some runs of wall are mossy along their length (moss in the
//! joints and over the lowest courses, `tools/make_ruins_moss.py`); ferns
//! grow at the feet of walls and vines hang down them (the kit's
//! alpha-masked cards, no collision, clear of the cell centres you walk
//! through); the pools drift; and a painted sky stands over it all, its
//! clouds and far hills melting into the warm haze at the horizon.

use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, VertexAttributeValues};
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
const WATER: &[u8] = include_bytes!("../assets/ruins/water.png");
const MOSSY: &[u8] = include_bytes!("../assets/ruins/mossy.png");
const FERN: &[u8] = include_bytes!("../assets/ruins/fern.png");
const VINES: &[u8] = include_bytes!("../assets/ruins/vines.png");
const GRASS: &[u8] = include_bytes!("../assets/ruins/grass.png");
const SKY: &[u8] = include_bytes!("../assets/ruins/sky.png");

/// Material slots in `level.bin`, as written by `tools/make_ruins.py`.
const SLOTS: usize = 5;
/// Which merged mesh each slot joins. M_Carved (2) shares the sandstone.
const SLOT_MESH: [usize; SLOTS] = [0, 1, 0, 2, 3];
const MESHES: usize = 5;
const SANDSTONE_MESH: usize = 0;
const WATER_MESH: usize = 3;
/// What falls into this mesh is dropped: the fallen roof.
const FALLEN_MESH: usize = MESHES;
/// Masonry of a mossy instance joins this mesh instead of the sandstone.
const MOSSY_MESH: usize = 4;
/// Share of walls and columns that are damp and mossy.
const MOSSY_SHARE: f32 = 0.55;
/// The first corridor's two walls, which its roof keeps in shade, are
/// always damp: runs along Z (2) on the kit's x = 4 and x = 8 lines.
const DAMP_LINES: [u64; 2] = [2 << 32 | 40, 2 << 32 | 80];

/// Share of wall faces with a fern at their foot, and with vines down them.
const FERN_SHARE: f32 = 0.6;
const VINES_SHARE: f32 = 0.55;
/// Fern cluster size (it is wider than tall), and how much larger it may
/// grow.
const FERN_SIZE: Vec2 = Vec2::new(0.5, 0.36);
const FERN_GROWTH: f32 = 1.4;
/// A fern is two cards crossed in front of its wall, each turned this far
/// (radians) from it, rooted as near the wall as keeps both wings of the
/// largest whole, in front of its face; and nudged along the wall by up to
/// half this, clear of a wall at either side.
const FERN_TURN: f32 = 0.5;
const FERN_SLIDE: f32 = 0.55;
/// A fern or vine that will not fit even in the middle of its wall (a
/// pilaster's capital beside a vine's top, a block at a fern's foot) is
/// tried this much narrower there before it is left out: a vine shows the
/// middle of its picture, a fern is smaller.
const NARROWER: f32 = 0.7;
/// The rows of cells the first corridor's roof covers, and the height of
/// its top; where it has fallen in, this many vines hang over the edge of
/// the slab beyond the gap.
const ROOF_ROWS: std::ops::RangeInclusive<i32> = 12..=17;
const ROOF_TOP: f32 = 4.2 * SCALE;
const ROOF_VINES: usize = 2;
/// Tufts of grass and weeds (`tools/make_ruins_grass.py`): four in a
/// strip, each square. Up to this many stand along the foot of each wall
/// you walk beside, this tall (and up to `GRASS_GROWTH` taller), as near
/// the wall as their spread lets them; and in this share of the dry cells,
/// one grows from a joint of the paving near a corner of the cell, clear
/// of where you stand.
const GRASS_TUFTS: usize = 4;
const GRASS_AT_WALL: usize = 3;
const GRASS_SIZE: f32 = 0.16;
const GRASS_GROWTH: f32 = 0.9;
const GRASS_IN_PAVING: f32 = 0.35;
/// Reeds in the pool's shallows stand from its bed, this tall and more,
/// so their upper half shows over the water.
const REED_SIZE: f32 = 0.3;
/// Vine card size; it hangs from the top of the stone behind it, a 4 m
/// wall or a lower one.
const VINES_SIZE: Vec2 = Vec2::new(0.62, 0.95);
/// Where a vine looks for that top: this far into the stone behind it...
const VINE_PROBE: f32 = 0.06;
/// ...and how far above the ground its foot must stay; a vine over a
/// lower wall is cut shorter to keep it there, down to this.
const VINE_FOOT: f32 = 0.2;
const VINE_SHORTEST: f32 = 0.2;
/// The kit's walls are 0.4 m thick, centred on the cell edge (its 2 m wall
/// module spans 0.2 m either side); cards sit just off their face.
const WALL_FACE: f32 = 0.5 - 0.4 * SCALE / 2.0 - 0.012;
const WALL_TOP: f32 = 4.0 * SCALE;

/// Shade where the stone meets the ground: along the foot of every wall,
/// this far out across the paving, the ground darkens in a few bands
/// meeting in the ordered dither (black laid over it at these strengths,
/// from the wall out), so a wall stands in the ground instead of on it.
const FOOT_SHADE_WIDTH: f32 = 0.24;
const FOOT_SHADE: [f32; 5] = [0.62, 0.46, 0.3, 0.14, 0.0];
/// The strip's picture repeats this far along the wall, so the dither runs
/// on from cell to cell; its texels are about a canvas pixel at arm's
/// length.
const FOOT_SHADE_REPEAT: f32 = 0.25;
const FOOT_SHADE_PX: (u32, u32) = (32, 32);
/// Under each fern, a pool of the same shade, its fronds' width across and
/// this deep, out from the wall.
const FERN_POOL_DEPTH: f32 = 0.34;
const FERN_POOL_PX: u32 = 32;
/// Shade lies this far over the ground, and is drawn before the other
/// blended things (the mist lies over it).
const SHADE_LIFT: f32 = 0.009;

/// The pools' still surface, in game units (the kit lays its water 0.3 m
/// down). Below it the ruin stands again upside down, and the sky with it
/// ([`mirrored`]): seen through the water, the walls round a pool and the
/// sky over them lie in it, as in still water.
pub(crate) const WATER_LEVEL: f32 = -0.3 * SCALE;

/// The reflected sky's size against the dome's.
const REFLECTED_SKY: f32 = 0.9;
/// What the pools reflect is darkened and cooled toward the water's green
/// (sRGB, over each surface's paint), the sky (linear, over its painting)
/// a little less.
const REFLECTION: Color = Color::srgb(0.6, 0.7, 0.7);
const REFLECTED_SKY_TINT: Vec3 = Vec3::new(0.42, 0.52, 0.54);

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
/// How far below the horizon, in degrees, the dome goes on: further
/// down, the ruin hides it from anywhere you can stand.
const SKY_HIDDEN_BELOW: f32 = 45.0;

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
    /// The ruin by material, each in pieces ([`PIECE`]); `true` for those
    /// that cast the sun's shadow (all but the water).
    meshes: Vec<(Handle<Mesh>, Handle<GradedMaterial>, bool)>,
    fill: (Handle<Mesh>, Handle<GradedMaterial>),
    /// The ferns, vines and grass; `true` for those that cast the sun's
    /// shadow (not the grass: its tufts are too small to throw one you
    /// could see).
    foliage: Vec<(Handle<Mesh>, Handle<GradedMaterial>, bool)>,
    /// The shade at the foot of the walls and under the ferns.
    shade: Vec<(Handle<Mesh>, Handle<StandardMaterial>)>,
    sky: (Handle<Mesh>, Handle<StandardMaterial>),
    /// The ruin and its sky as the pools show them, upside down below
    /// their surface: only what can be seen through the water from
    /// somewhere you can stand ([`Pools::seen_through`]), each part with the
    /// box of water it shows through ([`Pools::bounds`]): with that out of
    /// view, it is not drawn.
    reflected: Vec<(
        Handle<Mesh>,
        Handle<GradedMaterial>,
        bevy::camera::primitives::Aabb,
    )>,
    reflected_sky: (Handle<Mesh>, Handle<StandardMaterial>),
    water: Handle<GradedMaterial>,
    /// The sandstone and the paving, for the way on's gate and its slab.
    sandstone: Handle<GradedMaterial>,
    paving: Handle<GradedMaterial>,
    /// The cells of the pools, for [`show_reflection`].
    pool_cells: Vec<GridPos>,
}

impl RuinsAssets {
    pub(crate) fn sandstone(&self) -> Handle<GradedMaterial> {
        self.sandstone.clone()
    }

    pub(crate) fn paving(&self) -> Handle<GradedMaterial> {
        self.paving.clone()
    }
}

/// Marks the sky dome, which travels with the camera; or, `below`, the
/// sky the pools show, which travels with the camera's reflection.
#[derive(Component)]
pub struct SkyDome {
    below: bool,
}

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
    let mut material = |png: &[u8], roughness: f32| {
        // Tiles repeat. The stone drawn texel by texel keeps its joints in
        // its mips, so a wall a few cells off still shows its courses.
        let image = textures::drawn_kit_image(png, true);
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
        material(SANDSTONE, 0.95),
        // The rubble is fallen blocks of the walls' own stone.
        material(WATER, 0.35),
        material(MOSSY, 0.95),
    ];
    // The water is laid over its reflection: deep and dark where the
    // painting is, clear between its ripples; a little sheen catches the
    // sun.
    if let Some(mut water) = materials.get_mut(&mats[WATER_MESH]) {
        water.base.alpha_mode = AlphaMode::Blend;
    }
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
    let (fern_mat, vines_mat, grass_mat) = (cutout(FERN), cutout(VINES), cutout(GRASS));
    let Parsed {
        meshes: merged,
        wall_faces,
    } = parse(LEVEL);
    let Dressing {
        ferns,
        vines,
        grass,
        roof_vines,
        roots,
    } = foliage(&wall_faces, &stone(&merged), &tops(&merged));
    // The pools reflect the whole ruin as built: seen from below the water,
    // what the eye above never sees (a slab's lower edge) shows.
    let whole = merged;
    let merged = shown(&whole);
    let mut shade_material = |image: Image| {
        plain.add(StandardMaterial {
            base_color: Color::BLACK,
            base_color_texture: Some(images.add(image)),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            depth_bias: crate::contact::POOLS_FIRST,
            ..default()
        })
    };
    let shade = vec![
        (
            meshes.add(foot_shade(&wall_faces)),
            shade_material(foot_shade_image()),
        ),
        (
            meshes.add(fern_pools(&roots)),
            shade_material(fern_pool_image()),
        ),
        (
            meshes.add(wet_rims(&wall_faces)),
            shade_material(wet_rim_image()),
        ),
    ];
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
    let fill = fill(&water_cells(&merged[WATER_MESH]));
    // What the pools reflect, in the water's own colour: each material
    // again, darkened and cooled toward the water's green.
    let mut in_water = |mat: &Handle<GradedMaterial>| {
        let mut m = materials.get(mat).cloned().expect("ruins material");
        m.base.base_color = REFLECTION;
        materials.add(m)
    };
    // Only what can be seen through a pool from somewhere you can stand,
    // each part with the pools it shows in ([`Pools`]).
    let pools = Pools::new(&merged[WATER_MESH]);
    // The water shows what an eye mirrored in it sees: the front of the
    // one-sided stone only where it turns to such an eye (the leaves are
    // seen from either side).
    let mirrored_eyes: Vec<Vec3> = eyes(true)
        .iter()
        .map(|e| e.with_y(2.0 * WATER_LEVEL - e.y))
        .collect();
    let mut reflected = Vec::new();
    let mut reflect = |mesh: &Mesh, mat: &Handle<GradedMaterial>, card: bool| {
        let shown = in_water(mat);
        for (mask, piece) in split_keyed(mesh, 1 << pools.extents.len(), |t| {
            if !card && !faces_an_eye(t, &mirrored_eyes) {
                return None;
            }
            let seen = pools.seen_through(&t.map(|p| p.with_y(2.0 * WATER_LEVEL - p.y)));
            (seen != 0).then_some(seen as usize)
        }) {
            reflected.push((
                meshes.add(mirrored(&piece)),
                shown.clone(),
                pools.bounds(mask as u32),
            ));
        }
    };
    for (i, (mesh, mat)) in whole.iter().zip(&mats).enumerate() {
        if i != WATER_MESH {
            reflect(mesh, mat, false);
        }
    }
    reflect(&ferns, &fern_mat, true);
    reflect(&vines, &vines_mat, true);
    reflect(&grass, &grass_mat, true);
    reflect(&roof_vines, &vines_mat, true);
    let sky_painting = plain.get(&sky).and_then(|m| m.base_color_texture.clone());
    let reflected_sky_material = plain.add(StandardMaterial {
        base_color: Color::linear_rgb(
            SKY_GAIN * REFLECTED_SKY_TINT.x,
            SKY_GAIN * REFLECTED_SKY_TINT.y,
            SKY_GAIN * REFLECTED_SKY_TINT.z,
        ),
        base_color_texture: sky_painting,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    let pool_cells = {
        let mut cells: Vec<GridPos> = water_cells(&merged[WATER_MESH]).into_iter().collect();
        cells.sort_by_key(|p| (p.y, p.x));
        cells
    };
    commands.insert_resource(RuinsAssets {
        pool_cells,
        reflected,
        reflected_sky: (meshes.add(reflected_sky()), reflected_sky_material),
        fill: (meshes.add(fill), mats[1].clone()),
        foliage: vec![
            (meshes.add(ferns), fern_mat, true),
            (meshes.add(vines), vines_mat.clone(), true),
            (meshes.add(grass), grass_mat, false),
            (meshes.add(roof_vines), vines_mat.clone(), true),
        ],
        shade,
        sky: (meshes.add(sky_dome()), sky),
        water,
        sandstone,
        paving,
        meshes: merged
            .iter()
            .zip(mats)
            .enumerate()
            .flat_map(|(i, (mesh, mat))| {
                split(mesh, PIECES, |t| Some(piece_of(t)))
                    .into_iter()
                    .map(move |piece| (piece, mat.clone(), i != WATER_MESH))
            })
            .map(|(piece, mat, casts)| (meshes.add(piece), mat, casts))
            .collect(),
    });
}

/// The ruin's geometry and its sun, as children of the level.
pub fn spawn(parent: &mut ChildSpawnerCommands, assets: &RuinsAssets) {
    for (mesh, material, casts) in &assets.meshes {
        let mut e = parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
        if !casts {
            e.insert(NotShadowCaster);
        }
    }
    let (mesh, material) = &assets.fill;
    parent.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        NotShadowCaster,
    ));
    for (mesh, material) in &assets.shade {
        parent.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
        ));
    }
    // Ferns and vines cast their leafy shadows (alpha-masked, not solid
    // cards).
    for (mesh, material, casts) in &assets.foliage {
        let mut e = parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
        if !casts {
            e.insert(NotShadowCaster);
        }
    }
    let (mesh, material) = &assets.sky;
    parent.spawn((
        SkyDome { below: false },
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        NotShadowCaster,
        Transform::default(),
    ));
    // The reflection: lit as what it reflects is (its normals are that
    // stone's), but under the paving, so it takes no shadow (all of it
    // would lie in the ground's) and casts none.
    for (mesh, material, water) in &assets.reflected {
        let mut e = parent.spawn((
            InWater,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
            NotShadowReceiver,
        ));
        e.insert((*water, bevy::camera::visibility::NoAutoAabb));
    }
    parent.spawn((
        InWater,
        SkyDome { below: true },
        Mesh3d(assets.reflected_sky.0.clone()),
        MeshMaterial3d(assets.reflected_sky.1.clone()),
        NotShadowCaster,
        NotShadowReceiver,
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

/// Marks what the pools show: the ruin and the sky upside down below them.
#[derive(Component)]
pub struct InWater;

/// What the pools show is drawn only while a pool is in sight (the map's
/// line of sight) of the cell the eye is in or of one beside it, a cell's
/// grace for a glance past a wall's end: everywhere else the walls hide the
/// water, and with it all it shows.
pub fn show_reflection(
    cams: Query<&Transform, With<PlayerCamera>>,
    run: Res<crate::Run>,
    assets: Option<Res<RuinsAssets>>,
    mut parts: Query<&mut Visibility, With<InWater>>,
) {
    let (Some(assets), Ok(cam)) = (assets, cams.single()) else {
        return;
    };
    if parts.is_empty() {
        return;
    }
    let map = &run.floor.map;
    let at = GridPos::new(
        cam.translation.x.floor() as i32,
        cam.translation.z.floor() as i32,
    );
    let seen = (-1..=1)
        .flat_map(|dz| (-1..=1).map(move |dx| GridPos::new(at.x + dx, at.y + dz)))
        .filter(|p| map.is_walkable(*p))
        .any(|p| assets.pool_cells.iter().any(|w| map.in_sight(p, *w)));
    let want = if seen {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut parts {
        v.set_if_neq(want);
    }
}

/// The sky dome stays centred on the camera, so its horizon is always the
/// true horizon.
pub fn follow_sky(
    cams: Query<&Transform, (With<PlayerCamera>, Without<SkyDome>)>,
    mut domes: Query<(&mut Transform, &SkyDome)>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    for (mut t, dome) in &mut domes {
        t.translation = if dome.below {
            cam.translation
                .with_y(2.0 * WATER_LEVEL - cam.translation.y)
        } else {
            cam.translation
        };
    }
}

/// `mesh` (in the level's space) turned upside down about the pools'
/// surface ([`WATER_LEVEL`]), its faces still outward. Its normals stay
/// those of what it reflects, so each surface is lit in the water as it is
/// lit above it.
fn mirrored(mesh: &Mesh) -> Mesh {
    let mut out = mesh.clone();
    if let Some(VertexAttributeValues::Float32x3(ps)) = out.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in ps.iter_mut() {
            p[1] = 2.0 * WATER_LEVEL - p[1];
        }
    }
    let flip = |n: usize| (0..n).map(|i| i - i % 3 + [0, 2, 1][i % 3]);
    let indices = match out.indices() {
        Some(Indices::U32(ix)) => Some(Indices::U32(flip(ix.len()).map(|i| ix[i]).collect())),
        Some(Indices::U16(ix)) => Some(Indices::U16(flip(ix.len()).map(|i| ix[i]).collect())),
        None => None,
    };
    if let Some(indices) = indices {
        out.insert_indices(indices);
    }
    out
}

/// The ruin is drawn in pieces this many cells square, each piece of each
/// material its own mesh, so the parts of it out of view (most of it,
/// wherever you stand) are not drawn.
const PIECE: f32 = 6.0;
/// The pieces across the ruin's 18 cells and along its 20.
const PIECES_ACROSS: usize = 3;
const PIECES: usize = PIECES_ACROSS * 4;

/// The piece ([`PIECE`]) a triangle (in the level's space) falls in, by
/// its middle.
fn piece_of(t: &[Vec3; 3]) -> usize {
    let c = (t[0] + t[1] + t[2]) / 3.0;
    let at = |v: f32, n: usize| ((v / PIECE).floor().max(0.0) as usize).min(n - 1);
    at(c.z, PIECES / PIECES_ACROSS) * PIECES_ACROSS + at(c.x, PIECES_ACROSS)
}

/// `mesh`'s triangles shared out among up to `parts` meshes by `part`
/// (`None`: left out), each mesh keeping only the vertices its own
/// triangles use; the empty ones are dropped.
fn split(mesh: &Mesh, parts: usize, part: impl Fn(&[Vec3; 3]) -> Option<usize>) -> Vec<Mesh> {
    split_keyed(mesh, parts, part)
        .into_iter()
        .map(|(_, m)| m)
        .collect()
}

/// [`split`], each mesh with the part it is.
fn split_keyed(
    mesh: &Mesh,
    parts: usize,
    mut part: impl FnMut(&[Vec3; 3]) -> Option<usize>,
) -> Vec<(usize, Mesh)> {
    let floats3 = |id| match mesh.attribute(id) {
        Some(VertexAttributeValues::Float32x3(v)) => v.clone(),
        _ => Vec::new(),
    };
    let (ps, ns) = (
        floats3(Mesh::ATTRIBUTE_POSITION),
        floats3(Mesh::ATTRIBUTE_NORMAL),
    );
    let uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(v)) => v.clone(),
        _ => Vec::new(),
    };
    let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(v)) => v.clone(),
        _ => Vec::new(),
    };
    let ix: Vec<usize> = mesh
        .indices()
        .map(|i| i.iter().collect())
        .unwrap_or_default();
    let mut out: Vec<MeshData> = vec![MeshData::default(); parts];
    // Where each vertex went in each part.
    let mut moved: Vec<Vec<u32>> = vec![Vec::new(); parts];
    for t in ix.chunks_exact(3) {
        let tri = [t[0], t[1], t[2]].map(|i| Vec3::from_array(ps[i]));
        let Some(k) = part(&tri).filter(|&k| k < parts) else {
            continue;
        };
        let (d, map) = (&mut out[k], &mut moved[k]);
        if map.is_empty() {
            map.resize(ps.len(), u32::MAX);
        }
        for &i in t {
            if map[i] == u32::MAX {
                map[i] = d.positions.len() as u32;
                d.positions.push(ps[i]);
                d.normals
                    .push(ns.get(i).copied().unwrap_or([0.0, 1.0, 0.0]));
                d.uvs.push(uvs.get(i).copied().unwrap_or_default());
                if let Some(&c) = colors.get(i) {
                    d.colors.push(c);
                }
            }
            d.indices.push(map[i]);
        }
    }
    out.into_iter()
        .enumerate()
        .filter(|(_, d)| !d.indices.is_empty())
        .map(|(k, d)| (k, d.into_mesh()))
        .collect()
}

/// `meshes` (the ruin by material, [`parse`]) without what is never seen:
/// the chamfers the flush bake squared off to nothing
/// (`kit_level::Bake::flush`, most of the paving's triangles), and the
/// faces shut in between slabs and blocks ([`buried`]). Drawn, they would
/// only cost.
fn shown(meshes: &[Mesh]) -> Vec<Mesh> {
    let cover = Cover::new(meshes);
    let eyes = eyes(true);
    let wet = water_cells(&meshes[WATER_MESH]);
    // In a pool or beside one, a face shut in from above still shows
    // through the water (the steps and slabs under it): it stays.
    let by_water = |t: &[Vec3; 3]| {
        let c = (t[0] + t[1] + t[2]) / 3.0;
        let at = GridPos::new(c.x.floor() as i32, c.z.floor() as i32);
        (-1..=1).any(|dz| (-1..=1).any(|dx| wet.contains(&GridPos::new(at.x + dx, at.y + dz))))
    };
    meshes
        .iter()
        .enumerate()
        .map(|(i, mesh)| {
            if i == WATER_MESH {
                return mesh.clone();
            }
            split(mesh, 1, |t| {
                (!flat(t)
                    && (by_water(t) || !buried(t, &cover))
                    && (faces_the_sun(t) || faces_an_eye(t, &eyes)))
                .then_some(0)
            })
            .pop()
            .unwrap_or_else(|| MeshData::default().into_mesh())
        })
        .collect()
}

/// Whether triangle `t` has no area left: a chamfer squared off.
fn flat(t: &[Vec3; 3]) -> bool {
    (t[1] - t[0]).cross(t[2] - t[0]).length_squared() < 1e-12
}

/// How far out from a face [`buried`] looks for the stone that shuts it
/// in: past the joint between two slabs or two blocks (a few millimetres)
/// and the arris beside it.
const SHUT_IN: f32 = 0.05;

/// The ruin's faces turned up and turned down, by half cell, for
/// [`buried`].
struct Cover {
    tops: std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>>,
    unders: std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>>,
}

impl Cover {
    fn new(meshes: &[Mesh]) -> Cover {
        let file = |faces: Vec<[Vec3; 3]>| {
            let mut out: std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>> = Default::default();
            for t in faces {
                let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
                for x in Self::half(lo.x)..=Self::half(hi.x) {
                    for z in Self::half(lo.z)..=Self::half(hi.z) {
                        out.entry((x, z)).or_default().push(t);
                    }
                }
            }
            out
        };
        Cover {
            tops: file(triangles(meshes, |n| n.y >= 0.5)),
            unders: file(triangles(meshes, |n| n.y <= -0.5)),
        }
    }

    fn half(v: f32) -> i32 {
        (v * 2.0).floor() as i32
    }

    fn near(map: &std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>>, q: Vec3) -> &[[Vec3; 3]] {
        map.get(&(Self::half(q.x), Self::half(q.z)))
            .map_or(&[], Vec::as_slice)
    }
}

/// How far under the top of the stone in front of it a face must lie to
/// count as [`buried`]: the band of a slab's edge just under its top
/// shows in the joint, seen from far off, and stays.
const BURIED: f32 = 0.02;

/// Whether upright face `t` is shut in by the stone in front of it: the
/// lower part of a slab's edge against the next slab's, a block's end
/// against a taller one. Just out from every part of it there is stone
/// higher than it (a face turned up a little above its top, [`BURIED`])
/// and nothing open below that (no face turned down before its foot, as
/// under a lintel), so no one sees it and it throws no shadow the stone
/// beside it does not.
fn buried(t: &[Vec3; 3], cover: &Cover) -> bool {
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let out = n.with_y(0.0).normalize_or_zero();
    if n.y.abs() >= 0.5 || out == Vec3::ZERO {
        return false;
    }
    let top = t[0].y.max(t[1].y).max(t[2].y);
    let foot = t[0].y.min(t[1].y).min(t[2].y);
    let c = (t[0] + t[1] + t[2]) / 3.0;
    [
        c,
        t[0].lerp(c, 0.25),
        t[1].lerp(c, 0.25),
        t[2].lerp(c, 0.25),
    ]
    .iter()
    .all(|p| {
        let q = *p + out * SHUT_IN;
        let level = Cover::near(&cover.tops, q)
            .iter()
            .any(|f| crosses(q.with_y(top + 0.08), q.with_y(top + BURIED), f));
        let open = top - foot > 0.02
            && Cover::near(&cover.unders, q)
                .iter()
                .any(|f| crosses(q.with_y(top - 0.01), q.with_y(foot + 0.01), f));
        level && !open
    })
}

/// Where an eye can be: a step back from the middle of every cell you can
/// stand in, facing each way, at eye height above its ground; with
/// `slumped`, also low, where it sinks as you fall.
fn eyes(slumped: bool) -> Vec<Vec3> {
    let floor = zrpg_core::ruins::floor();
    let eye = Look::RUINS.eye_height;
    let mut eyes = Vec::new();
    for z in 0..floor.map.height() {
        for x in 0..floor.map.width() {
            let p = GridPos::new(x, z);
            if !floor.map.is_walkable(p) {
                continue;
            }
            let heights: &[f32] = if slumped { &[eye, eye * 0.3] } else { &[eye] };
            for &height in heights {
                let middle = Vec3::new(x as f32 + 0.5, surface(p) + height, z as f32 + 0.5);
                for dir in Facing::ALL {
                    eyes.push(middle - grid_dir(dir) * crate::view::EYE_BACK);
                }
            }
        }
    }
    eyes
}

/// How far behind a face's plane every eye must stand for
/// [`faces_an_eye`] to say none sees its front: past the arc a turning eye
/// swings through between the four it is tried at, and a shake.
const FACING_MARGIN: f32 = 0.15;

/// Whether some eye (`eyes`) could see the front of triangle `t`: the
/// stone is drawn one-sided, so a face whose back is turned to every eye is
/// never drawn, wherever you stand.
fn faces_an_eye(t: &[Vec3; 3], eyes: &[Vec3]) -> bool {
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    n == Vec3::ZERO || eyes.iter().any(|e| n.dot(*e - t[0]) > -FACING_MARGIN)
}

/// Whether triangle `t` turns toward the sun: such a face throws the
/// shadow of the stone behind it, seen or not.
fn faces_the_sun(t: &[Vec3; 3]) -> bool {
    (t[1] - t[0]).cross(t[2] - t[0]).dot(-SUN_TRAVEL) > 0.0
}

/// How far round a pool's cells [`Pools::seen_through`] still counts a
/// sight line as through the water: past the gentle sway of a step or a
/// hit, which the eyes it tries do not stand at.
const POOL_MARGIN: f32 = 0.15;

/// The pools, as their reflection needs them: what can be seen in them is
/// only what can be seen through their surface from somewhere you can
/// stand.
struct Pools {
    /// Each pool's extent on the ground, least and most corner.
    extents: Vec<(Vec2, Vec2)>,
    /// Where an eye can be ([`eyes`]).
    eyes: Vec<Vec3>,
}

impl Pools {
    fn new(water: &Mesh) -> Pools {
        let wet = water_cells(water);
        // The pools: water cells joined side to side.
        let mut pool_of: std::collections::HashMap<GridPos, usize> = Default::default();
        let mut extents: Vec<(Vec2, Vec2)> = Vec::new();
        let mut sorted: Vec<GridPos> = wet.iter().copied().collect();
        sorted.sort_by_key(|p| (p.y, p.x));
        for start in sorted {
            if pool_of.contains_key(&start) {
                continue;
            }
            let id = extents.len();
            extents.push((Vec2::MAX, Vec2::MIN));
            let mut todo = vec![start];
            pool_of.insert(start, id);
            while let Some(p) = todo.pop() {
                let corner = Vec2::new(p.x as f32, p.y as f32);
                let e = &mut extents[id];
                *e = (e.0.min(corner), e.1.max(corner + Vec2::ONE));
                for dir in Facing::ALL {
                    let q = p + dir;
                    if wet.contains(&q) && !pool_of.contains_key(&q) {
                        pool_of.insert(q, id);
                        todo.push(q);
                    }
                }
            }
        }
        // As you fall, the eye slumps toward the water and the pool's
        // edges, seen nearly edge on, show nearly nothing: those eyes are
        // left out.
        Pools {
            extents,
            eyes: eyes(false),
        }
    }

    /// Which pools (a bit for each) the mirrored triangle `t` (below the
    /// water, as drawn) can be seen through from any eye: where the line
    /// from the eye to some point of it crosses the water's surface inside
    /// that pool's extent (a little more than the pool: its few stair cells
    /// at the corners make it nearly a rectangle). From one eye, the triangle seen on the surface is the
    /// triangle its corners are seen at (the surface is a plane).
    fn seen_through(&self, t: &[Vec3; 3]) -> u32 {
        let all = (1u32 << self.extents.len()) - 1;
        let mut seen = 0u32;
        for e in &self.eyes {
            let on = t.map(|p| {
                let below = (e.y - p.y).max(e.y - WATER_LEVEL + 1e-4);
                let s = (e.y - WATER_LEVEL) / below;
                Vec2::new(e.x + (p.x - e.x) * s, e.z + (p.z - e.z) * s)
            });
            for (id, (a, b)) in self.extents.iter().enumerate() {
                if seen & (1 << id) != 0 {
                    continue;
                }
                if overlaps(&on, *a - POOL_MARGIN, *b + POOL_MARGIN) {
                    seen |= 1 << id;
                    if seen == all {
                        return seen;
                    }
                }
            }
        }
        seen
    }

    /// The water's surface over the pools in `mask`, as a box the camera's
    /// view can be tested against: their reflection shows nowhere else.
    fn bounds(&self, mask: u32) -> bevy::camera::primitives::Aabb {
        let (lo, hi) = self
            .extents
            .iter()
            .enumerate()
            .filter(|(id, _)| mask & (1 << id) != 0)
            .fold((Vec2::MAX, Vec2::MIN), |(lo, hi), (_, (a, b))| {
                (lo.min(*a), hi.max(*b))
            });
        bevy::camera::primitives::Aabb::from_min_max(
            Vec3::new(lo.x, WATER_LEVEL - 0.01, lo.y),
            Vec3::new(hi.x, WATER_LEVEL + 0.01, hi.y),
        )
    }
}

/// Whether triangle `t` (on the ground plane) and the box `lo`..`hi` overlap:
/// no axis of either separates them.
fn overlaps(t: &[Vec2; 3], lo: Vec2, hi: Vec2) -> bool {
    let (tlo, thi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
    if thi.x < lo.x || thi.y < lo.y || tlo.x > hi.x || tlo.y > hi.y {
        return false;
    }
    let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
    (0..3).all(|i| {
        let edge = t[(i + 1) % 3] - t[i];
        let n = Vec2::new(-edge.y, edge.x);
        let own = n.dot(t[(i + 2) % 3] - t[i]);
        // The box lies wholly on the far side of this edge from the
        // triangle's third corner: separated.
        !corners.iter().all(|c| n.dot(*c - t[i]) * own < 0.0)
    })
}

/// The sky the pools show: the dome's upper half, upside down (centred
/// on the camera's reflection, [`follow_sky`]) and a little smaller, so
/// it lies wholly inside the dome itself (whose rows below the horizon
/// would hide it). It stops at the horizon, so nothing of it rises over
/// the water.
fn reflected_sky() -> Mesh {
    let mut mesh = sky_dome();
    let mut above: Vec<bool> = Vec::new();
    if let Some(VertexAttributeValues::Float32x3(ps)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in ps.iter_mut() {
            above.push(p[1] > -1e-3);
            *p = [
                p[0] * REFLECTED_SKY,
                -p[1] * REFLECTED_SKY,
                p[2] * REFLECTED_SKY,
            ];
        }
    }
    // Only the triangles of the upper half.
    let kept: Vec<u32> = mesh
        .indices()
        .map(|ix| {
            let ix: Vec<usize> = ix.iter().collect();
            ix.chunks_exact(3)
                .filter(|t| t.iter().all(|&i| above[i]))
                .flatten()
                .map(|&i| i as u32)
                .collect()
        })
        .unwrap_or_default();
    mesh.insert_indices(Indices::U32(kept));
    mesh
}

/// The cells a pool's water lies in (the centres of its triangles).
fn water_cells(water: &Mesh) -> std::collections::HashSet<GridPos> {
    let Some(VertexAttributeValues::Float32x3(ps)) = water.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Default::default();
    };
    let Some(indices) = water.indices() else {
        return Default::default();
    };
    let ix: Vec<usize> = indices.iter().collect();
    ix.chunks_exact(3)
        .map(|t| {
            let c = t.iter().map(|&i| Vec3::from_array(ps[i])).sum::<Vec3>() / 3.0;
            GridPos::new(c.x.floor() as i32, c.z.floor() as i32)
        })
        .collect()
}

/// The fill under the paving ([`FILL_DEPTH`]), in every cell but those of
/// the pools, where the reflection shows instead.
fn fill(water: &std::collections::HashSet<GridPos>) -> Mesh {
    let mut data = MeshData::default();
    for z in 0..20 {
        for x in 0..18 {
            if water.contains(&GridPos::new(x, z)) {
                continue;
            }
            let (x, z) = (x as f32, z as f32);
            let base = data.positions.len() as u32;
            for (dx, dz) in [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)] {
                data.positions.push([x + dx, FILL_DEPTH, z + dz]);
                data.normals.push([0.0, 1.0, 0.0]);
                data.uvs.push([(x + dx) / 2.0, (z + dz) / 2.0]);
            }
            data.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
    }
    data.into_mesh()
}

/// A sphere wearing the painted sky: its width twice round, its rows by
/// elevation (`SKY_HIGH` to `SKY_LOW`; above and below, its first and last
/// rows), a texel to about a pixel of the canvas. Its facets, 7.5 degrees
/// across and 5.6 high, are many more than the painting needs (it is
/// mapped at every corner) and few enough to draw cheaply.
fn sky_dome() -> Mesh {
    let mut mesh = Sphere::new(SKY_RADIUS).mesh().uv(48, 32);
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
    // Nothing of it far below the horizon shows (the ground and the walls
    // stand in front of it): those rows are left out.
    let low = -SKY_RADIUS * SKY_HIDDEN_BELOW.to_radians().sin();
    let ys: Vec<f32> = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(ps)) => ps.iter().map(|p| p[1]).collect(),
        _ => Vec::new(),
    };
    let kept: Vec<u32> = mesh
        .indices()
        .map(|ix| {
            let ix: Vec<usize> = ix.iter().collect();
            ix.chunks_exact(3)
                .filter(|t| t.iter().any(|&i| ys[i] > low))
                .flatten()
                .map(|&i| i as u32)
                .collect()
        })
        .unwrap_or_default();
    mesh.insert_indices(Indices::U32(kept));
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
fn foliage(faces: &[(GridPos, Facing)], stone: &[[Vec3; 3]], tops: &[[Vec3; 3]]) -> Dressing {
    let mut ferns = Cards::default();
    let mut vines = Cards::default();
    let mut grass = Cards::default();
    let mut roof_vines = Cards::default();
    let mut roots = Vec::new();
    // A tuft of grass rooted at `at` (on the ground), `size` tall, of the
    // strip's `kind`, its two cards crossed about `along`: kept only if
    // both stand clear of the stone near `cell`.
    let mut tuft = |near: &[[Vec3; 3]], cell, at: Vec3, along: Vec3, size: f32, kind: f32| {
        let kind = (kind * GRASS_TUFTS as f32) as usize % GRASS_TUFTS;
        let (u0, u1) = (
            kind as f32 / GRASS_TUFTS as f32,
            (kind + 1) as f32 / GRASS_TUFTS as f32,
        );
        let toward = Vec3::Y.cross(along);
        let cards = [-1.0, 1.0].map(|k| {
            let across = along * FERN_TURN.cos() + toward * k * FERN_TURN.sin();
            corners(at, across, Vec2::splat(size), false)
        });
        if cards.iter().all(|c| clear_of(near, cell, c)) {
            grass.card_of(&cards[0], u0, u1);
            grass.card_of(&cards[1], u1, u0);
        }
    };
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
                // Every other fern turned over, so no two read alike.
                let (u0, u1) = if roll(7) < 0.5 {
                    (0.0, 1.0)
                } else {
                    (1.0, 0.0)
                };
                cards.iter().for_each(|c| ferns.card_of(c, u0, u1));
                let [a, b] = cards.map(|c| c[0].distance(c[1]));
                let root = (cards[0][0] + cards[0][1] + cards[1][0] + cards[1][1]) / 4.0;
                roots.push(Root {
                    at: root,
                    along,
                    toward,
                    width: a.max(b),
                });
            }
        }
        // Reeds where the pool's shallows meet the stone, standing up out
        // of the water.
        if ground(cell) == Ground::Water {
            for j in 0..GRASS_AT_WALL as u64 {
                if roll(50 + j) < 0.7 {
                    let size = REED_SIZE * (1.0 + GRASS_GROWTH * roll(60 + j));
                    let slide = (roll(70 + j) - 0.5) * 0.9;
                    let at = floor + toward * (WALL_FACE - size * 0.32 - 0.01) + along * slide;
                    tuft(&near, cell, at, along, size, roll(80 + j) * 0.5);
                }
            }
        }
        // Grass and weeds along the wall's foot.
        if matches!(ground(cell), Ground::Dry | Ground::Bridge) {
            for j in 0..GRASS_AT_WALL as u64 {
                if roll(10 + j) < 0.55 {
                    let size = GRASS_SIZE * (1.0 + GRASS_GROWTH * roll(20 + j));
                    let slide = (roll(30 + j) - 0.5) * 0.9;
                    let at = floor + toward * (WALL_FACE - size * 0.32 - 0.01) + along * slide;
                    tuft(&near, cell, at, along, size, roll(40 + j));
                }
            }
        }
        if roll(4) < VINES_SHARE {
            let length = 0.45 + 1.05 * roll(6);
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
                // Over a wall broken low, a shorter strand.
                let size = size.with_y(size.y.min(top - surface(cell) - VINE_FOOT - 0.01));
                let card = corners(at + Vec3::Y * top, along, size, true);
                (size.y > VINE_SHORTEST).then_some((card, width))
            };
            let tries = [((roll(5) - 0.5) * 0.7, 1.0), (0.0, 1.0), (0.0, NARROWER)];
            if let Some((card, width)) = tries
                .into_iter()
                .filter_map(vine)
                .find(|(c, _)| clear_of(&near, cell, c))
            {
                vines.card(&card, width);
            }
        }
    }
    // Vines spill over the broken edge of the roof into the sunlit gap:
    // from the face of the slab still standing on the gap's far side, a
    // few strands of differing length across the corridor.
    for &(x, z) in &FALLEN_ROOF {
        let (cell, beyond) = (GridPos::new(x, z), GridPos::new(x, z - 1));
        let roofed = !FALLEN_ROOF.contains(&(beyond.x, beyond.y));
        if !roofed || !(ROOF_ROWS.contains(&beyond.y)) {
            continue;
        }
        for k in 0..ROOF_VINES {
            let roll = |salt: u64| face_roll(cell, Facing::North, 200 + salt + 8 * k as u64);
            let length = 0.35 + 0.75 * roll(0);
            let slide = (k as f32 + 0.25 + 0.5 * roll(1)) / ROOF_VINES as f32 - 0.5;
            let top = cell_center(cell).with_y(ROOF_TOP)
                + Vec3::NEG_Z * (0.5 - 0.012)
                + Vec3::X * slide * 0.9;
            let width = 0.6 + 0.4 * roll(2);
            let card = corners(top, Vec3::X, VINES_SIZE * Vec2::new(width, length), true);
            roof_vines.card(&card, width);
        }
    }
    // A tuft in the paving's joints, near a corner of some dry cells.
    let ruin = zrpg_core::ruins::floor();
    for y in 0..ruin.map.height() {
        for x in 0..ruin.map.width() {
            let cell = GridPos::new(x, y);
            if ground(cell) != Ground::Dry || !ruin.map.is_walkable(cell) {
                continue;
            }
            let roll = |salt: u64| face_roll(cell, Facing::North, 100 + salt);
            if roll(0) >= GRASS_IN_PAVING {
                continue;
            }
            let floor = cell_center(cell) + Vec3::Y * surface(cell);
            let corner = Vec3::new(
                if roll(1) < 0.5 { -0.38 } else { 0.38 },
                0.0,
                if roll(2) < 0.5 { -0.38 } else { 0.38 },
            );
            let near: Vec<[Vec3; 3]> = stone
                .iter()
                .filter(|t| t.iter().any(|p| p.xz().distance(floor.xz()) < 1.5))
                .copied()
                .collect();
            let size = GRASS_SIZE * (0.7 + 0.6 * roll(3));
            let along = if roll(4) < 0.5 { Vec3::X } else { Vec3::Z };
            tuft(&near, cell, floor + corner, along, size, roll(5));
        }
    }
    Dressing {
        ferns: ferns.into_mesh(),
        vines: vines.into_mesh(),
        grass: grass.into_mesh(),
        roof_vines: roof_vines.into_mesh(),
        roots,
    }
}

/// The ruin's foliage: its ferns and vines, and where each fern is rooted.
struct Dressing {
    ferns: Mesh,
    vines: Mesh,
    grass: Mesh,
    /// Vines over the broken edge of the corridor's roof.
    roof_vines: Mesh,
    roots: Vec<Root>,
}

/// Where a fern grows: the middle of its foot, the way along its wall and
/// the way to it, and how wide its fronds spread.
struct Root {
    at: Vec3,
    along: Vec3,
    toward: Vec3,
    width: f32,
}

/// The threshold, 0 to 1, where two bands of shade meet at texel (x, y).
fn dither(x: u32, y: u32) -> f32 {
    // In clumps of two texels square, each its own threshold, and a texel
    // of each nudged: ragged where one band meets the next, as the
    // ruin's stone is painted, never the ordered dither's screen.
    let clump = mix64(u64::from(x / 2) << 32 | u64::from(y / 2)) % 16;
    let nudge = mix64(u64::from(x) << 32 | u64::from(y) ^ 0x5a17) % 4;
    ((clump as f32 + nudge as f32 * 0.5 - 0.75).clamp(0.0, 15.0) + 0.5) / 16.0
}

/// The shade's bands `d` of the way out (0 at the stone, 1 where it is
/// gone), each meeting the next in ragged clumps ([`dither`]) at texel
/// (x, y).
fn shade_band(d: f32, x: u32, y: u32) -> f32 {
    let steps = (FOOT_SHADE.len() - 1) as f32;
    let at = d.clamp(0.0, 1.0) * steps + dither(x, y) - 0.5;
    FOOT_SHADE[(at.round().max(0.0) as usize).min(FOOT_SHADE.len() - 1)]
}

/// A picture of black, its alpha the shade from `f(x, y)`, sampled
/// texel for texel.
fn shade_image(w: u32, h: u32, repeat: bool, f: impl Fn(u32, u32) -> f32) -> Image {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            data.extend_from_slice(&[0, 0, 0, (f(x, y) * 255.0).round() as u8]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let address = if repeat {
        ImageAddressMode::Repeat
    } else {
        ImageAddressMode::ClampToEdge
    };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: address,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });
    image
}

/// The strip at a wall's foot: its rows from the wall (row 0) out.
fn foot_shade_image() -> Image {
    let (w, h) = FOOT_SHADE_PX;
    shade_image(w, h, true, |x, y| {
        shade_band((y as f32 + 0.5) / h as f32, x, y)
    })
}

/// The pool under a fern: deepest at the foot of its middle, against the
/// wall, falling away out and to either side.
fn fern_pool_image() -> Image {
    let n = FERN_POOL_PX;
    shade_image(n, n, false, |x, y| {
        let u = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let v = (y as f32 + 0.5) / n as f32;
        shade_band(Vec2::new(u, v).length(), x, y)
    })
}

/// Flat quads lying just over the ground, built into one mesh: each its
/// four corners (as [`corners`] orders them) and their texture
/// coordinates.
fn ground_quads(quads: impl Iterator<Item = ([Vec3; 4], [[f32; 2]; 4])>) -> Mesh {
    let mut d = MeshData::default();
    for (ps, uvs) in quads {
        let base = d.positions.len() as u32;
        for (p, uv) in ps.iter().zip(uvs) {
            d.positions.push((*p + Vec3::Y * SHADE_LIFT).to_array());
            d.normals.push([0.0, 1.0, 0.0]);
            d.uvs.push(uv);
        }
        // Wound to face up, whichever way the corners run.
        let n = (ps[1] - ps[0]).cross(ps[2] - ps[0]);
        let tri = if n.y >= 0.0 {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 2, 1, 0, 3, 2]
        };
        d.indices.extend(tri.map(|i| base + i));
    }
    d.into_mesh()
}

/// The shade along the foot of every wall you can walk beside, on dry
/// ground: a strip from the wall's face out across its cell's width, its
/// texture running on along the wall.
fn foot_shade(faces: &[(GridPos, Facing)]) -> Mesh {
    ground_quads(
        faces
            .iter()
            .filter(|(cell, _)| matches!(ground(*cell), Ground::Dry | Ground::Bridge))
            .map(|&(cell, dir)| {
                let toward = grid_dir(dir);
                let along = grid_dir(dir.right());
                let foot = cell_center(cell) + Vec3::Y * surface(cell) + toward * WALL_FACE;
                let out = -toward * FOOT_SHADE_WIDTH;
                let (a, b) = (foot - along * 0.5, foot + along * 0.5);
                // U by where the strip lies along its line, so the dither runs on.
                let u = |p: Vec3| (p.x * along.x.abs() + p.z * along.z.abs()) / FOOT_SHADE_REPEAT;
                (
                    [a, b, b + out, a + out],
                    [[u(a), 0.0], [u(b), 0.0], [u(b), 1.0], [u(a), 1.0]],
                )
            }),
    )
}

/// Where a pool meets its walls the stone is dark with the wet a hand's
/// breadth over the water, in the shade's bands: a strip on each wall
/// face beside the water, this tall, from just under the surface.
const WET_RIM: f32 = 0.08;

/// The wet strip's picture: darkest at the water (row 0), gone at its top.
fn wet_rim_image() -> Image {
    let (w, h) = FOOT_SHADE_PX;
    shade_image(w, h, true, |x, y| {
        shade_band((y as f32 + 0.5) / h as f32, x, y)
    })
}

/// The wet strips, on every wall face over a pool, facing both ways (the
/// shade takes no light, so either face does).
fn wet_rims(faces: &[(GridPos, Facing)]) -> Mesh {
    let mut d = MeshData::default();
    for &(cell, dir) in faces
        .iter()
        .filter(|(cell, _)| ground(*cell) == Ground::Water)
    {
        let toward = grid_dir(dir);
        let along = grid_dir(dir.right());
        let face = cell_center(cell).with_y(WATER_LEVEL - 0.01)
            + toward * (0.5 - 0.4 * SCALE / 2.0 - 0.004);
        let (a, b) = (face - along * 0.5, face + along * 0.5);
        let up = Vec3::Y * (WET_RIM + 0.01);
        let u = |p: Vec3| (p.x * along.x.abs() + p.z * along.z.abs()) / FOOT_SHADE_REPEAT;
        let base = d.positions.len() as u32;
        for (p, uv) in
            [a, b, b + up, a + up]
                .iter()
                .zip([[u(a), 0.0], [u(b), 0.0], [u(b), 1.0], [u(a), 1.0]])
        {
            d.positions.push(p.to_array());
            d.normals.push((-toward).to_array());
            d.uvs.push(uv);
        }
        d.indices
            .extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|i| base + i));
    }
    d.into_mesh()
}

/// A pool of shade under every fern, against its wall.
fn fern_pools(roots: &[Root]) -> Mesh {
    ground_quads(roots.iter().map(|r| {
        let half = r.along * r.width * 0.55;
        // From just behind the fern's foot out past it.
        let back = r.at + r.toward * 0.08;
        let out = -r.toward * FERN_POOL_DEPTH;
        (
            [
                back - half,
                back + half,
                back + half + out,
                back - half + out,
            ],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
    }))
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
        self.card_of(corners, 0.5 - width * 0.5, 0.5 + width * 0.5);
    }

    /// A card with these [`corners`], showing its picture from `u0` at its
    /// left to `u1` at its right (`u1` below `u0`: turned over).
    fn card_of(&mut self, corners: &[Vec3; 4], u0: f32, u1: f32) {
        let normal = (corners[1] - corners[0]).cross(Vec3::Y).normalize();
        let d = &mut self.data;
        let base = d.positions.len() as u32;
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
const RUBBLE_SLOT: usize = 3;
const WATER_SLOT: usize = 4;
/// The modules that stand in runs, as `level.bin` numbers them (the kit's
/// module names, sorted): the parapet and the wall.
const FLOOR_MODULE: usize = 3;
const RAIL_MODULE: usize = 4;
const WALL_MODULE: usize = 9;
/// Where the corridor's roof has fallen in: the sun comes down through
/// the gaps in shafts and lays a pool on the floor and the east wall,
/// a lit middle between the roofed dark you arrive in and the roofed
/// dark before the court; and a narrower gap over the west half further
/// on, a second, smaller pool.
const FALLEN_ROOF: [(i32, i32); 3] = [(2, 14), (3, 14), (2, 12)];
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

/// How far along its line the painting of the walls standing on a line
/// starts: `axis` 1 for a line running along X (at `line`, its Z), 2 for
/// one running along Z (at its X), in the kit's metres.
fn line_offset(axis: u64, line: f32) -> f32 {
    let key = axis << 32 | (line * 10.0).round() as i64 as u32 as u64;
    (mix64(key ^ 0x51a7) % 64) as f32 / 16.0
}

/// How the ruin's pieces are baked: its sandstone (walls, parapets,
/// columns, carved lintels and capitals, the statue, the corridor's roof)
/// and its paving painted in world space, so the courses run on from
/// module to module and round the corners and no two cells show the same
/// stones; walls and paving flush, so no groove marks where one module
/// meets the next (the painting draws the joints). The walls standing on
/// a line start their painting at the line's own place along it, and so
/// does every pilaster on that line: its face carries the wall's own
/// joints, block for block, with no seam where it stands proud. The
/// rubble keeps the kit's own.
///
/// The tops of walls and parapets show their courses across them, as
/// coping stones, not along them like planks.
fn masonry(slot: usize, placed: &kit_level::Placed) -> kit_level::Bake {
    let t = placed.translation;
    let offset = Vec2::new(line_offset(1, t.z), line_offset(2, t.x));
    let along_x = run(placed).is_some_and(|key| key >> 32 == 1);
    match slot {
        SANDSTONE_SLOT | CARVED_SLOT => kit_level::Bake {
            flush: slot == SANDSTONE_SLOT,
            world_uv: Some(WALL_PAINTING),
            u_offset: offset,
            turn_tops: along_x,
        },
        // The corridor's roof is great slabs of the walls' sandstone laid
        // across it, their joints running from wall to wall.
        FLOOR_SLOT if roof(placed) => kit_level::Bake {
            flush: true,
            world_uv: Some(WALL_PAINTING),
            u_offset: offset,
            turn_tops: false,
        },
        FLOOR_SLOT => kit_level::Bake {
            flush: true,
            world_uv: Some(PAVING_PAINTING),
            u_offset: Vec2::ZERO,
            turn_tops: false,
        },
        // Fallen blocks of the walls' own stone, their courses and arrises
        // broken across them.
        RUBBLE_SLOT => kit_level::Bake {
            flush: false,
            world_uv: Some(WALL_PAINTING),
            u_offset: offset,
            turn_tops: false,
        },
        // The pools are one sheet of water from wall to wall, its ripples
        // running on over the modules' edges.
        WATER_SLOT => kit_level::Bake {
            flush: false,
            world_uv: Some(PAVING_PAINTING),
            u_offset: Vec2::ZERO,
            turn_tops: false,
        },
        _ => kit_level::Bake::default(),
    }
}

/// Whether a placed piece is the bed of a pool (the kit's floor module,
/// laid 0.6 m down).
fn pool_bed(placed: &kit_level::Placed) -> bool {
    placed.module == FLOOR_MODULE && placed.translation.y < -0.3
}

/// Where the roof fell, it took the upper courses of the corridor's walls
/// with it: the walls under the gap (the kit's x = 4 and x = 8 lines, at
/// these Z) stand broken, stepped down course by course toward the middle
/// of the gap, the sky over them. How many courses at most: deep under the
/// full gap, less under the narrower one.
const BREACHES: [((f32, f32), usize); 3] = [((4.0, 29.0), 4), ((8.0, 29.0), 5), ((4.0, 25.0), 2)];
/// Share of the court's walls (those standing on its paving, clear of
/// the corridor) whose top courses have fallen, a course to three.
const BROKEN_SHARE: f32 = 0.4;
/// The tops of the painting's courses above the ground, in the kit's
/// metres (`tools/make_ruins_stone.py`: `COURSES`, 256 rows to 4 m, the
/// first at the top): a wall broken back to `k` courses stands
/// `COURSE_TOPS[k]` tall, its break on a bed joint (or within a few
/// millimetres of one, off the kit's 0.1 m grid by none or by more than a
/// chamfer, as every flush-laid piece is).
const COURSE_TOPS: [f32; 9] = [0.0, 0.531, 1.1, 1.625, 2.125, 2.6, 3.125, 3.6, 4.0];

/// How many courses at most a wall has lost from its top, if any: the
/// corridor's walls under the fallen roof, and some of the court's (a
/// hash of where each stands).
fn ruined(placed: &kit_level::Placed) -> Option<usize> {
    if placed.module != WALL_MODULE {
        return None;
    }
    let t = placed.translation;
    if let Some(&(_, depth)) = BREACHES
        .iter()
        .find(|((x, z), _)| (t.x - x).abs() < 0.01 && (t.z - z).abs() < 0.01)
    {
        return Some(depth);
    }
    // The court: walls standing on the paving, north of the corridor.
    let key = ((t.x * 10.0).round() as i64 as u64) << 20 ^ (t.z * 10.0).round() as i64 as u64;
    let roll = (mix64(key ^ 0xb40c) % 1000) as f32 / 1000.0;
    (t.y.abs() < 0.01 && t.z < 23.5 && roll < BROKEN_SHARE).then_some(1 + (mix64(key) % 3) as usize)
}

/// A wall broken down from its top: columns of the wall's own masonry
/// along it, each a few courses lower or higher than the last, at most
/// `depth` courses down and deepest toward its middle, every face painted
/// in world space as the whole walls beside it are. Ends meet whole
/// neighbours at full height only where the break is deep (where the
/// corridor's roof still rests on the walls beyond it).
fn broken_wall(placed: &kit_level::Placed, depth: usize, out: &mut MeshData) {
    let bake = masonry(SANDSTONE_SLOT, placed);
    let size = bake.world_uv.unwrap_or(WALL_PAINTING);
    let t = placed.translation;
    let seed =
        mix64(((t.x * 10.0).round() as i64 as u64) << 24 ^ (t.z * 10.0).round() as i64 as u64);
    let mut columns: Vec<(f32, f32, usize)> = Vec::new();
    let mut x = -1.0;
    let mut k = 0u64;
    while x < 1.0 - 1e-3 {
        let roll = |salt: u64| (mix64(seed ^ (k * 31 + salt)) % 1000) as f32 / 1000.0;
        // On the kit's 0.1 m grid, as every flush-laid piece is.
        let width = ((0.12 + 0.2 * roll(1)) * 10.0).round() / 10.0;
        let width = width.min(1.0 - x);
        let width = if 1.0 - (x + width) < 0.1 {
            1.0 - x
        } else {
            width
        };
        let middle = (x + width * 0.5 + 1.0) * 0.5;
        // Deepest toward the middle (and not at its centre: the fall
        // leans to one side), ragged by a course either way.
        let lean = 0.35 + 0.3 * (mix64(seed ^ 0x77) % 1000) as f32 / 1000.0;
        let bowl = if middle < lean {
            middle / lean
        } else {
            (1.0 - middle) / (1.0 - lean)
        };
        let lost = (depth as f32 * bowl.powf(0.8) + (roll(2) - 0.5) * 1.3)
            .round()
            .clamp(0.0, depth as f32);
        columns.push((x, x + width, 8 - lost as usize));
        x += width;
        k += 1;
    }
    if depth >= 3 {
        // The ends hold up the roof beyond.
        if let Some(first) = columns.first_mut() {
            first.2 = 8;
        }
        if let Some(last) = columns.last_mut() {
            last.2 = 8;
        }
    }
    let normal_matrix = placed.linear.inverse().transpose();
    let mut quad = |corners: [Vec3; 4], n: Vec3| {
        let world = corners.map(|p| (placed.linear * p + t) * SCALE);
        let normal = (normal_matrix * n).normalize();
        let base = out.positions.len() as u32;
        for p in world {
            out.positions.push(p.to_array());
            out.normals.push(normal.to_array());
            out.uvs.push(kit_level::world_uv(
                p,
                normal,
                size,
                bake.u_offset,
                bake.turn_tops,
            ));
        }
        let facing = (world[1] - world[0]).cross(world[2] - world[0]).dot(normal) > 0.0;
        let tris = if facing {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 2, 1, 0, 3, 2]
        };
        out.indices.extend(tris.map(|i| base + i));
    };
    let half = 0.2;
    for (i, &(x0, x1, kept)) in columns.iter().enumerate() {
        let h = COURSE_TOPS[kept];
        if h <= 0.0 {
            continue;
        }
        for z in [-half, half] {
            quad(
                [
                    Vec3::new(x0, 0.0, z),
                    Vec3::new(x1, 0.0, z),
                    Vec3::new(x1, h, z),
                    Vec3::new(x0, h, z),
                ],
                Vec3::Z * z.signum(),
            );
        }
        quad(
            [
                Vec3::new(x0, h, -half),
                Vec3::new(x1, h, -half),
                Vec3::new(x1, h, half),
                Vec3::new(x0, h, half),
            ],
            Vec3::Y,
        );
        // The ends of a column that stand above their neighbours (and the
        // wall's own ends, whole).
        let below = |j: Option<usize>| {
            j.and_then(|j| columns.get(j))
                .map_or(0.0, |c| COURSE_TOPS[c.2])
        };
        for (x, n, lower) in [
            (x0, -1.0, below(i.checked_sub(1))),
            (x1, 1.0, below(Some(i + 1))),
        ] {
            if lower < h {
                quad(
                    [
                        Vec3::new(x, lower, -half),
                        Vec3::new(x, lower, half),
                        Vec3::new(x, h, half),
                        Vec3::new(x, h, -half),
                    ],
                    Vec3::X * n,
                );
            }
        }
    }
}

/// Whether a placed piece is one of the slabs roofing the first corridor
/// (the kit's floor module, laid 4 m up).
fn roof(placed: &kit_level::Placed) -> bool {
    placed.module == FLOOR_MODULE && placed.translation.y > 3.0
}

/// The cell a placed piece stands in (game cells).
fn cell_of(placed: &kit_level::Placed) -> GridPos {
    let t = placed.translation * SCALE;
    GridPos::new(t.x.floor() as i32, t.z.floor() as i32)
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
    // The walls whose upper courses have fallen, and the mesh each joins.
    let fallen: std::cell::RefCell<Vec<(kit_level::Placed, usize)>> = Default::default();
    let (mut meshes, mut r) = kit_level::parse_placed(
        bytes,
        MESHES + 1,
        |slot, _, placed| {
            // The pools' beds are not drawn: still water shows the sky and
            // the walls round it, not the stone under it.
            if pool_bed(placed) {
                return FALLEN_MESH;
            }
            if roof(placed) {
                let at = cell_of(placed);
                return if FALLEN_ROOF.contains(&(at.x, at.y)) {
                    FALLEN_MESH
                } else {
                    SANDSTONE_MESH
                };
            }
            // Only walls take moss, a whole run at a time: the low
            // parapets, the plinths and the columns would be green from end
            // to end (or over their tops) under the moss's metre.
            let mossy = placed.module == WALL_MODULE
                && run(placed).is_some_and(|key| {
                    DAMP_LINES.contains(&key)
                        || (mix64(key ^ 0x6d05) % 1000) as f32 / 1000.0 < MOSSY_SHARE
                });
            let mesh = match SLOT_MESH[slot] {
                0 if mossy => MOSSY_MESH,
                mesh => mesh,
            };
            if ruined(placed).is_some() && slot == SANDSTONE_SLOT {
                fallen.borrow_mut().push((*placed, mesh));
                return FALLEN_MESH;
            }
            mesh
        },
        masonry,
    );
    for (placed, mesh) in fallen.into_inner() {
        if let Some(depth) = ruined(&placed) {
            broken_wall(&placed, depth, &mut meshes[mesh]);
        }
    }
    let wall_faces = (0..r.u32())
        .map(|_| {
            let x = r.u32() as i32;
            let y = r.u32() as i32;
            (GridPos::new(x, y), Facing::ALL[r.u32() as usize])
        })
        .collect();
    assert!(r.is_done(), "ruins level.bin has trailing data");
    meshes.truncate(MESHES);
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
        // 39,336 in the kit's full layout, less the floor slab the stairs
        // replace, the three roof slabs fallen in and the pools' beds (176
        // triangles each); the broken walls, rebuilt course by course,
        // take a few hundred fewer than the whole ones did.
        let beds = std::cell::Cell::new(0);
        kit_level::parse_placed(
            LEVEL,
            1,
            |slot, _, placed| {
                if slot == FLOOR_SLOT && pool_bed(placed) {
                    beds.set(beds.get() + 1);
                }
                0
            },
            |_, _| kit_level::Bake::default(),
        );
        assert!(beds.get() >= 30, "{} pool beds", beds.get());
        let whole = 39_160 - (3 + beds.get()) * 176;
        assert!(
            triangles < whole && triangles + 2_000 > whole,
            "{triangles} of {whole}"
        );
        let all: Vec<Vec3> = meshes.iter().flat_map(positions).collect();
        let (min, max) = all.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
        assert!(min.x >= -0.01 && max.x <= 18.01, "{min} {max}");
        assert!(min.z >= -0.01 && max.z <= 20.01, "{min} {max}");
        // The corridor's ceiling slabs sit at 4 m and are 0.2 m thick.
        assert!((max.y - 4.2 * SCALE).abs() < 0.01, "{max}");
        // The pool's walls stand on its bed, 0.6 m down; the bed itself is
        // not drawn (the pool shows its reflection, [`mirrored`]).
        assert!((min.y - (-0.6 * SCALE)).abs() < 0.01, "{min}");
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
        let Dressing { ferns, vines, .. } = foliage(&wall_faces, &stone, &tops(&meshes));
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
        // Both of the roofed corridor's walls are, the length of it.
        for x in [2.0, 4.0] {
            for z in [12.5, 14.5, 16.5] {
                assert!(
                    mossy
                        .iter()
                        .any(|p| (p.x - x).abs() < 0.11 && (p.z - z).abs() <= 0.51),
                    "no moss at {x} {z}"
                );
            }
        }
        for p in &mossy {
            let edge = |c: f32| (c - c.round()).abs() <= 0.1 + 1e-4;
            assert!(edge(p.x) || edge(p.z), "{p}: moss off a wall's line");
        }
    }

    /// The corridor's roof is open to the sky over its fallen slabs and
    /// whole over the rest: nothing roofs a fallen cell (no face lies
    /// across its middle at the roof's height), the cells either side
    /// keep theirs, and the fallen ones are corridor cells you walk.
    #[test]
    fn the_roof_has_fallen_in_over_the_corridor() {
        let meshes = parse(LEVEL).meshes;
        let flat = triangles(&meshes, |n| n.y.abs() >= 0.7);
        let roofed = |cell: GridPos| {
            let at = cell_center(cell);
            flat.iter()
                .any(|t| crosses(at.with_y(1.9), at.with_y(2.2), t))
        };
        let floor = zrpg_core::ruins::floor();
        for (x, y) in FALLEN_ROOF {
            let cell = GridPos::new(x, y);
            assert!(floor.map.is_walkable(cell), "{cell:?}");
            assert!(!roofed(cell), "{cell:?} is still roofed");
        }
        for cell in [
            GridPos::new(2, 13),
            GridPos::new(3, 15),
            GridPos::new(2, 17),
        ] {
            assert!(roofed(cell), "{cell:?} lost its roof");
        }
        // Vines hang over the broken edge into the gap, from the roof's top
        // down into the light, over the corridor and above your head.
        let dressing = foliage(&parse(LEVEL).wall_faces, &stone(&meshes), &tops(&meshes));
        let hanging = positions(&dressing.roof_vines);
        assert!(!hanging.is_empty());
        for p in &hanging {
            let cell = GridPos::new(p.x.floor() as i32, p.z.floor() as i32);
            assert!(FALLEN_ROOF.contains(&(cell.x, cell.y)), "{p}");
            assert!(
                p.y <= ROOF_TOP + 1e-4 && p.y > crate::atmosphere::Look::RUINS.eye_height,
                "{p}"
            );
        }
        // The sun comes in through the gap: it travels down and east, so
        // its light falls on the corridor's floor and east wall.
        const { assert!(SUN_TRAVEL.y < 0.0 && SUN_TRAVEL.x > 0.0) };
    }

    /// A pilaster carries the joints of the wall it stands on: it takes
    /// the same offset along that wall's line as the wall does, so its
    /// face shows the wall's blocks, course for course, with no seam.
    #[test]
    fn pilasters_take_their_walls_coursing() {
        let at = |module, turned: bool, translation| {
            let linear = if turned {
                Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2)
            } else {
                Mat3::IDENTITY
            };
            masonry(
                SANDSTONE_SLOT,
                &kit_level::Placed {
                    module,
                    linear,
                    translation,
                },
            )
        };
        // The corridor's east wall runs along Z on the kit's x = 8 line;
        // a pilaster stands on it at z = 28.
        let wall = at(WALL_MODULE, true, Vec3::new(8.0, 0.0, 29.0));
        let pilaster = at(1, false, Vec3::new(8.0, 0.0, 28.0));
        assert_eq!(wall.u_offset.y, pilaster.u_offset.y);
        // Walls on other lines start their paintings elsewhere.
        let other = at(WALL_MODULE, true, Vec3::new(4.0, 0.0, 29.0));
        assert_ne!(wall.u_offset.y, other.u_offset.y);
        // A pilaster's face and the wall behind it, at one height and one
        // place along the line, read the same texel of the painting.
        let size = WALL_PAINTING;
        let p = Vec3::new(4.0, 0.7, 14.3);
        let n = Vec3::NEG_X;
        let face = kit_level::world_uv(p - Vec3::X * 0.12, n, size, pilaster.u_offset, false);
        let behind = kit_level::world_uv(p, n, size, wall.u_offset, false);
        assert_eq!(face, behind);
    }

    /// The foot of every wall on dry ground is in shade (one strip each),
    /// and every fern has a pool of it; the shade's bands fall from the
    /// darkest at the stone to none at the strip's outer edge.
    #[test]
    fn walls_and_ferns_stand_in_their_shade() {
        let Parsed { meshes, wall_faces } = parse(LEVEL);
        let dry = wall_faces
            .iter()
            .filter(|(c, _)| matches!(ground(*c), Ground::Dry | Ground::Bridge))
            .count();
        assert_eq!(positions(&foot_shade(&wall_faces)).len(), dry * 4);
        let dressing = foliage(&wall_faces, &stone(&meshes), &tops(&meshes));
        assert_eq!(
            positions(&fern_pools(&dressing.roots)).len(),
            positions(&dressing.ferns).len() / 2
        );
        assert!(!dressing.roots.is_empty());
        assert_eq!(shade_band(0.0, 0, 0), FOOT_SHADE[0]);
        assert_eq!(shade_band(1.0, 0, 0), 0.0);
        for x in 0..4 {
            for y in 0..4 {
                let near = shade_band(0.2, x, y);
                let far = shade_band(0.8, x, y);
                assert!(near > far, "{near} {far}");
            }
        }
    }

    /// Grass grows along the walls and in the paving, every tuft clear of
    /// the stone, and no fern or tuft stands in the middle of a cell
    /// (where you stand).
    #[test]
    fn grass_grows_clear_of_the_stone_and_of_you() {
        let Parsed { meshes, wall_faces } = parse(LEVEL);
        let stone = stone(&meshes);
        let dressing = foliage(&wall_faces, &stone, &tops(&meshes));
        let cards: Vec<[Vec3; 4]> = positions(&dressing.grass)
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect();
        assert!(cards.len() > 60, "{} grass cards", cards.len());
        for card in cards.iter().chain(
            positions(&dressing.ferns)
                .chunks_exact(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect::<Vec<_>>()
                .iter(),
        ) {
            let middle = card.iter().sum::<Vec3>() / 4.0;
            let cell = GridPos::new(middle.x.floor() as i32, middle.z.floor() as i32);
            assert!(clear_of(&stone, cell, card), "{card:?} in the stone");
            assert!(
                middle.xz().distance(cell_center(cell).xz()) > 0.2,
                "{card:?} where you stand"
            );
        }
    }

    #[test]
    fn surfaces_step_down_into_the_pool() {
        assert_eq!(surface(GridPos::new(2, 17)), 0.0);
        assert_eq!(surface(GridPos::new(10, 11)), -0.15);
        assert_eq!(surface(GridPos::new(8, 12)), -0.3);
    }

    /// Where the roof fell it took the upper courses of the corridor's
    /// walls with it: over the middle of the gap each wall stands several
    /// courses lower, the sky over it, while its ends still carry the roof
    /// beyond; and some of the court's walls have lost a course or more
    /// from their tops, each break on a course line.
    #[test]
    fn walls_stand_broken_under_the_fallen_roof() {
        let meshes = parse(LEVEL).meshes;
        let tops = tops(&meshes);
        // The highest stone over a point on a wall's line.
        let height = |x: f32, z: f32| stone_top(&tops, Vec3::new(x, 0.0, z), 0.0).unwrap_or(0.0);
        for line in [2.0, 4.0] {
            let lowest = (0..20)
                .map(|k| height(line, 14.0 + (k as f32 + 0.5) / 20.0))
                .fold(f32::MAX, f32::min);
            assert!(
                lowest <= COURSE_TOPS[5] * SCALE + 1e-3,
                "x = {line}: {lowest}"
            );
            // Beside the gap the roof still rests on whole walls.
            for z in [13.5, 15.5] {
                let h = height(line, z);
                assert!((h - WALL_TOP).abs() < 0.01, "x = {line}, z = {z}: {h}");
            }
        }
        // In the court, walls broken back to one of the painting's course
        // lines (the kit lays nothing else at those heights).
        let up = triangles(&meshes, |n| n.y > 0.7);
        let court = up
            .iter()
            .filter(|t| {
                t[0].z < 12.0
                    && COURSE_TOPS[2..8]
                        .iter()
                        .any(|c| t.iter().all(|p| (c * SCALE - p.y).abs() < 1e-3))
            })
            .count();
        assert!(court > 0, "no wall of the court is broken");
    }

    /// The pools reflect the ruin: what stands over the water stands again
    /// upside down under it, each face still outward and lit as the face
    /// it reflects (the same normals); the sky they show is the dome's
    /// upper half turned over, inside the dome; and no fill lies under
    /// the water to hide it.
    #[test]
    fn the_pools_show_the_ruin_upside_down() {
        let meshes = parse(LEVEL).meshes;
        let wall = &meshes[SANDSTONE_MESH];
        let flipped = mirrored(wall);
        let (a, b) = (positions(wall), positions(&flipped));
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(&b) {
            assert!((q.y - (2.0 * WATER_LEVEL - p.y)).abs() < 1e-5);
            assert_eq!(p.xz(), q.xz());
        }
        assert_eq!(normals(wall), normals(&flipped));
        // Winding turned, so the reflected faces still face out.
        let ia: Vec<usize> = wall.indices().unwrap().iter().collect();
        let ib: Vec<usize> = flipped.indices().unwrap().iter().collect();
        assert_eq!((ia[0], ia[1], ia[2]), (ib[0], ib[2], ib[1]));
        // The water lies at its level.
        let water = positions(&meshes[WATER_MESH]);
        assert!(water.iter().all(|p| (p.y - WATER_LEVEL).abs() < 1e-3));
        // The sky under the water: below the surface, inside the dome.
        let sky = reflected_sky();
        let ps = positions(&sky);
        let ix: Vec<usize> = sky.indices().unwrap().iter().collect();
        assert!(!ix.is_empty());
        for &i in &ix {
            assert!(
                ps[i].y <= 1e-4 && ps[i].length() < SKY_RADIUS - 2.0,
                "{}",
                ps[i]
            );
        }
        // Nothing fills the pools' cells from beneath.
        let cells = water_cells(&meshes[WATER_MESH]);
        assert!(cells.len() >= 30, "{} water cells", cells.len());
        let fill = fill(&cells);
        let fp = positions(&fill);
        for quad in fp.chunks_exact(4) {
            let c = quad.iter().sum::<Vec3>() / 4.0;
            let cell = GridPos::new(c.x.floor() as i32, c.z.floor() as i32);
            assert!(!cells.contains(&cell), "{cell:?}");
        }
        // The pool's bed is gone from the drawn stone.
        let flat = triangles(&meshes, |n| n.y > 0.7);
        let bed = cell_center(GridPos::new(8, 12));
        assert!(
            !flat
                .iter()
                .any(|t| crosses(bed.with_y(WATER_LEVEL - 0.01), bed.with_y(-1.0), t))
        );
    }

    fn tris(mesh: &Mesh) -> Vec<[Vec3; 3]> {
        triangles(std::slice::from_ref(mesh), |_| true)
    }

    /// What is drawn of the ruin is what can be seen: the chamfers the
    /// flush bake squared off, the lower edges of slabs and blocks shut in
    /// by their neighbours and the faces no eye could see the front of go
    /// (most of its triangles), but no face turned up or down that an eye
    /// or the sun meets, the water, nor the edges round the pools.
    #[test]
    fn the_ruin_draws_only_what_can_be_seen() {
        let meshes = parse(LEVEL).meshes;
        let drawn = shown(&meshes);
        let count = |ms: &[Mesh]| ms.iter().map(|m| tris(m).len()).sum::<usize>();
        let (all, kept) = (count(&meshes), count(&drawn));
        assert!(kept * 2 < all, "{kept} of {all}");
        // Every face turned up or down stays, unless no eye could see its
        // front and it throws no shadow.
        let eyes = eyes(true);
        let level = |m: &Mesh| {
            tris(m)
                .into_iter()
                .filter(|t| {
                    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                    n.y.abs() >= 0.5 && (faces_the_sun(t) || faces_an_eye(t, &eyes))
                })
                .count()
        };
        for (before, after) in meshes.iter().zip(&drawn) {
            assert!(!tris(after).iter().any(flat));
            assert_eq!(level(before), level(after));
        }
        assert_eq!(tris(&meshes[WATER_MESH]), tris(&drawn[WATER_MESH]));
        // The paving's edges where it meets the water stay.
        let water = water_cells(&meshes[WATER_MESH]);
        let paving = SLOT_MESH[FLOOR_SLOT];
        let rims = tris(&drawn[paving])
            .iter()
            .filter(|t| {
                let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                let out = (t[0] + t[1] + t[2]) / 3.0 + n.with_y(0.0).normalize_or_zero() * 0.1;
                n.y.abs() < 0.5
                    && water.contains(&GridPos::new(out.x.floor() as i32, out.z.floor() as i32))
            })
            .count();
        assert!(rims > 20, "{rims} rim faces");
    }

    /// What the pools show is what can be seen through them: a wall
    /// standing over a pool, mirrored, shows from where you stand; the
    /// mirror image of the ground well beyond the ruin's south wall can be
    /// seen through no pool from anywhere.
    #[test]
    fn the_pools_show_only_what_can_be_seen_through_them() {
        let meshes = parse(LEVEL).meshes;
        let pools = Pools::new(&meshes[WATER_MESH]);
        assert!(!pools.extents.is_empty() && pools.extents.len() < 8);
        let mirror = |t: [Vec3; 3]| t.map(|p| p.with_y(2.0 * WATER_LEVEL - p.y));
        // A pool's middle, and a face standing on its far edge.
        let (lo, hi) = pools.extents[0];
        let mid = (lo + hi) / 2.0;
        let wall = [
            Vec3::new(mid.x, 0.0, hi.y),
            Vec3::new(mid.x + 0.5, 0.0, hi.y),
            Vec3::new(mid.x, 1.0, hi.y),
        ];
        assert_ne!(pools.seen_through(&mirror(wall)), 0);
        // Ground level, well beyond the ruin's south wall: from every eye a
        // line toward it crosses the water's level south of every pool.
        let x = mid.x;
        let beyond = [
            Vec3::new(x, 0.0, 25.0),
            Vec3::new(x + 0.3, 0.0, 25.0),
            Vec3::new(x, 0.0, 25.3),
        ];
        assert_eq!(pools.seen_through(&mirror(beyond)), 0);
        // Of all the ruin, much is never seen in the water: what turns its
        // back on every eye mirrored in it, or shows through no pool.
        let mirrored: Vec<Vec3> = eyes(true)
            .iter()
            .map(|e| e.with_y(2.0 * WATER_LEVEL - e.y))
            .collect();
        let all: usize = meshes.iter().map(|m| tris(m).len()).sum();
        let seen = meshes
            .iter()
            .flat_map(tris)
            .filter(|t| faces_an_eye(t, &mirrored) && pools.seen_through(&mirror(*t)) != 0)
            .count();
        assert!(seen * 3 < all * 2, "{seen} of {all}");
    }

    /// A face is drawn only if some eye could see its front: the back of a
    /// wall beyond the ruin's edge, turned away from all of it, never is;
    /// the same face turned in, toward where you walk, is.
    #[test]
    fn faces_turned_from_every_eye_are_not_seen() {
        let eyes = eyes(true);
        // A wall across the far west, beyond the ruin, at x = -2.
        let out = [
            Vec3::new(-2.0, 0.0, 5.0),
            Vec3::new(-2.0, 1.0, 5.0),
            Vec3::new(-2.0, 0.0, 6.0),
        ];
        let n = (out[1] - out[0]).cross(out[2] - out[0]);
        let (away, toward) = if n.x < 0.0 {
            (out, [out[0], out[2], out[1]])
        } else {
            ([out[0], out[2], out[1]], out)
        };
        assert!(!faces_an_eye(&away, &eyes));
        assert!(faces_an_eye(&toward, &eyes));
    }

    /// The pools' reflection is shown only while a pool is in sight: not
    /// from where you arrive, down the walled corridor; from the court
    /// beside the water, yes.
    #[test]
    fn the_pools_are_out_of_sight_down_the_first_corridor() {
        let floor = zrpg_core::ruins::floor();
        let wet: Vec<GridPos> = water_cells(&parse(LEVEL).meshes[WATER_MESH])
            .into_iter()
            .collect();
        let in_sight = |p: GridPos| wet.iter().any(|w| floor.map.in_sight(p, *w));
        assert!(!in_sight(floor.start));
        assert!(!in_sight(floor.start + Facing::North));
        assert!((0..20).any(|y| (0..18).any(|x| {
            let p = GridPos::new(x, y);
            floor.map.is_walkable(p) && !wet.contains(&p) && in_sight(p)
        })));
    }

    /// A triangle and a box overlap unless a side of one parts them.
    #[test]
    fn triangles_and_boxes_overlap_unless_a_side_parts_them() {
        let t = [Vec2::ZERO, Vec2::new(2.0, 0.0), Vec2::new(0.0, 2.0)];
        assert!(overlaps(&t, Vec2::splat(0.2), Vec2::splat(0.4)));
        assert!(overlaps(&t, Vec2::splat(-1.0), Vec2::splat(3.0)));
        // Past the long side, though inside the triangle's bounds.
        assert!(!overlaps(&t, Vec2::splat(1.2), Vec2::splat(1.8)));
        assert!(!overlaps(&t, Vec2::new(3.0, 0.0), Vec2::new(4.0, 1.0)));
    }

    /// The ruin is drawn in pieces: every triangle in exactly one, each
    /// piece's all in its square.
    #[test]
    fn the_ruin_is_drawn_in_pieces() {
        let meshes = parse(LEVEL).meshes;
        for mesh in &meshes {
            let pieces = split(mesh, PIECES, |t| Some(piece_of(t)));
            let n: usize = pieces.iter().map(|m| tris(m).len()).sum();
            assert_eq!(n, tris(mesh).len());
            for piece in &pieces {
                let ts = tris(piece);
                let at = piece_of(&ts[0]);
                assert!(ts.iter().all(|t| piece_of(t) == at));
            }
        }
        let most = meshes
            .iter()
            .map(|m| split(m, PIECES, |t| Some(piece_of(t))).len())
            .max();
        assert!(most > Some(6), "{most:?}");
    }
}
