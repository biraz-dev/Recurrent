//! Dream floors, drawn from the Dreamscape modular kits
//! (`art/kits/dreamscape-modular-v1`); `zrpg_core::dream` has their maps.
//!
//! The Mindglass Sanctum is laid out by `tools/make_dreamscape.py` into
//! `assets/dream/mindglass-sanctum/` (its placed modules, four role textures
//! and crystal lights). The patchworks come from `tools/make_patchwork.py`:
//! one module library, a pool of themes with their textures and looks
//! (`dream_pool.rs`), and per floor the placed instances, the exhibits'
//! lights, and which theme every cell is in.
//!
//! Materials follow the kit's contract: the four roles bind by name to its
//! diffuse candidates (no normal or roughness maps are supplied, so none are
//! invented); wall and ground repeat every 2 m. Structure and detail are
//! panels: the sanctum's clamp, each face taking the whole texture; a
//! patchwork's repeat too, because its long thin faces (ribs, planks, rails)
//! carry the texture at the walls' scale, repeating along their length,
//! where a whole texture squeezed into the strip read as a barcode
//! (`make_patchwork.py`'s `panel_uv`). Crisp pixels up close, mipmaps far
//! away. The detail role glows faintly, and the lights breathe slowly.
//!
//! A patchwork is closed behind its walls: `make_patchwork.py` stands a
//! backing of each room's wall surface behind every wall, so a gap in a
//! module shows more wall and never the clear colour; under the sky it
//! rises past the kit's walls to a cornice and a coping.
//!
//! Every dream has a shade map ([`shade_map`]): how open to the sky each
//! spot of its floor is, read by the grade as its materials' occlusion, so
//! the floor darkens at the foot of every wall and the walls sit into it.
//!
//! Crossing from one room of a patchwork into the next, the haze, the sky
//! colour and the ambient light blend into the new room's ([`thresholds`]).

use std::sync::Arc;

use bevy::prelude::*;
use zrpg_core::GridPos;
use zrpg_core::dream::{DreamId, SANCTUM};

use crate::atmosphere::{GradedMaterial, Look, untonemapped};
use crate::dream_pool::{FLOORS, MODULES, THEMES};
use crate::kit_level::{self, Library, MeshData, Reader, SCALE};
use crate::lighting::{self, TorchAssets};
use crate::palettes::PALETTES;
use crate::steps;
use crate::view::PlayerCamera;
use crate::ways;
use crate::{Run, textures};

const LEVEL: &[u8] = include_bytes!("../assets/dream/mindglass-sanctum/level.bin");
/// The sanctum's four roles, in the order `tools/make_dreamscape.py`
/// numbers them.
const SANCTUM_ROLES: [&[u8]; 4] = [
    include_bytes!("../assets/dream/mindglass-sanctum/wall.png"),
    include_bytes!("../assets/dream/mindglass-sanctum/ground.png"),
    include_bytes!("../assets/dream/mindglass-sanctum/structure.png"),
    include_bytes!("../assets/dream/mindglass-sanctum/detail.png"),
];
/// Which of the sanctum's roles repeat (wall, ground); the others clamp, as
/// panels.
const SANCTUM_REPEATS: [bool; 4] = [true, true, false, false];
/// A patchwork's all repeat: its long thin panels run on past the texture.
const PATCHWORK_REPEATS: [bool; 4] = [true; 4];
/// The roles' places in those tables.
const GROUND: usize = 1;
const STRUCTURE: usize = 2;
#[cfg(test)]
const DETAIL: usize = 3;
const ROUGHNESS: [f32; 4] = [0.85, 0.7, 0.8, 0.55];
/// How brightly each role glows by itself (the kit supplies no emission
/// map, so this is the colour texture, faintly): just enough to show the
/// detail panels in the dark, not to light the room.
const GLOW: [f32; 4] = [0.0, 0.0, 0.0, 0.06];
/// The sanctum: darker walls, so the crystals' light reads; a polished
/// floor the crystal light streaks across; fainter panel glow.
const SANCTUM_GAIN: [f32; 4] = [0.55, 1.0, 1.0, 1.0];
const SANCTUM_ROUGHNESS: [f32; 4] = [0.85, 0.3, 0.8, 0.55];
const SANCTUM_GLOW: [f32; 4] = [0.0, 0.0, 0.0, 0.05];
/// The crystal light nearest the astral ring burns brighter, so the
/// reliquary is the brightest place in the sanctum...
const RING_LIGHT: f32 = 1.5;
/// ...and stands this far out of the ring, toward the way you come: in
/// the ring's own plane it lit only the ring's rim, and the faces turned
/// to you showed as a black wire.
const RING_LIGHT_OUT: f32 = 0.3;
/// The lights: how far they reach (local pools, not room fill), and how
/// they breathe.
const GLOW_RANGE: f32 = 4.0;
/// The halo around each light, in game units.
const GLOW_HALO_RADIUS: f32 = 0.3;
/// How strongly a dream room's shadows and lit parts take their concept's
/// lean.
const DREAM_SHADE: f32 = 0.3;
const DREAM_KEY: f32 = 0.2;
const BREATH_HZ: f32 = 0.23;
const BREATH_DEPTH: f32 = 0.18;
/// How quickly a threshold's change of air settles (per second).
const THRESHOLD_RATE: f32 = 2.5;

#[derive(Resource)]
pub struct DreamAssets {
    /// The sanctum as drawn: its meshes, each with its shade map's
    /// coordinates, and its role materials reading that map.
    sanctum: Vec<(Handle<Mesh>, Handle<GradedMaterial>)>,
    /// Its four role materials as they are (for what stands in it apart
    /// from the kit: the way on, the blind arch's wall).
    sanctum_materials: Vec<Handle<GradedMaterial>>,
    /// Where the sanctum's crystal lights are (game units), their colour
    /// and lumens.
    sanctum_glows: Vec<(Vec3, Color, f32)>,
    /// The sanctum's astral ring, measured from its module: the way on.
    ring: Option<Ring>,
    /// (Shared, so a dream can be built from it a step at a time.)
    library: Arc<Library>,
    /// Four per pool theme, in role order.
    theme_materials: Vec<Handle<GradedMaterial>>,
    /// Per patchwork floor (dream id less one), the same materials reading
    /// that floor's shade map (`shade_map`).
    floor_materials: Vec<Vec<Handle<GradedMaterial>>>,
    /// The wall the sanctum's blind arch stands against.
    sanctum_blind: Option<ways::WallFace>,
}

/// Which pool theme each cell of the current patchwork is in (255 for
/// rock), for [`thresholds`].
#[derive(Resource)]
pub struct DreamCells {
    width: i32,
    height: i32,
    themes: Vec<u8>,
}

impl DreamCells {
    pub(crate) fn theme_at(&self, at: Vec3) -> Option<usize> {
        let (x, z) = (at.x.floor() as i32, at.z.floor() as i32);
        if x < 0 || z < 0 || x >= self.width || z >= self.height {
            return None;
        }
        let t = self.themes[(z * self.width + x) as usize];
        (t != 255).then_some(t as usize)
    }
}

/// A pool theme's look: its haze, distance tint and fill from its sky
/// (`dream_sky`), its split tone as its concept is painted
/// (`make_palettes.py`).
pub fn theme_look(theme: usize) -> Look {
    let t = &THEMES[theme];
    let p = &PALETTES[theme];
    debug_assert_eq!(p.id, t.id, "palettes.rs follows the dream pool");
    let mut look = Look::DREAM;
    // The haze is the pale glow at the sky's horizon (`dream_sky`): far
    // off, everything dissolves into the brightest part of the picture.
    let glow = crate::dream_sky::sky(theme).horizon;
    look.sky = Color::srgb(glow[0], glow[1], glow[2]);
    // The room's light: the sky's over it, the horizon's glow (its
    // surfaces are painted in the sky's hues, `make_dream_surfaces.py`),
    // and which way its shadows and its lit parts lean, as its concept is
    // painted.
    look.ambient_color = look.sky;
    let lean = |ab: [f32; 2], strength: f32| {
        let c = Color::oklab(0.6, 2.5 * ab[0], 2.5 * ab[1]).to_linear();
        Vec4::new(c.red, c.green, c.blue, strength)
    };
    look.set_split(lean(p.shade, DREAM_SHADE), lean(p.key, DREAM_KEY));
    // Far colours drain toward the haze's own hue.
    let g = look.sky.to_linear();
    let luma = g.luminance().max(1e-3);
    look.set_drain(Vec3::new(g.red, g.green, g.blue) / luma);
    look
}

/// One role's material: its texture (repeating or clamped) brightened by
/// `gain`, with its own roughness and a faint glow of its own colours. A
/// patchwork's (whose look lays its haze in steps) leaves Bevy's smooth
/// haze off for its own (`depth_grade.wgsl`).
#[allow(clippy::too_many_arguments)]
fn role_material(
    png: &[u8],
    repeat: bool,
    look: &Look,
    gain: f32,
    roughness: f32,
    glow: f32,
    drawn: bool,
    images: &mut Assets<Image>,
    materials: &mut Assets<GradedMaterial>,
) -> Handle<GradedMaterial> {
    // Drawn mips for the rooms' drawn stone: a few cells off, joints and
    // courses still show. The sanctum's marble is painted, light lines on
    // dark (its gold trim, the lattice in its floor): its mips are the
    // plain mean, or a few cells off those lines would go and the marble
    // fall toward black.
    let image = if drawn {
        textures::drawn_kit_image(png, repeat)
    } else {
        textures::kit_image(png, repeat)
    };
    // The rooms' drawn stone keeps its drawing in the far haze, judged
    // against the mean of its paint.
    let paint = drawn.then(|| mean_paint(&image) * gain);
    let texture = images.add(image);
    let base = StandardMaterial {
        base_color: Color::linear_rgb(gain, gain, gain),
        base_color_texture: Some(texture.clone()),
        emissive: LinearRgba::rgb(glow, glow, glow),
        emissive_texture: (glow > 0.0).then_some(texture),
        perceptual_roughness: roughness,
        metallic: 0.0,
        reflectance: 0.3,
        fog_enabled: !look.steps_haze(),
        ..default()
    };
    materials.add(match paint {
        Some(paint) => look.graded_drawn_far(base, paint),
        None => look.graded(base),
    })
}

/// The mean of a picture's paint as the GPU reads it (linear luma of its
/// sRGB texels, its first level).
fn mean_paint(image: &Image) -> f32 {
    let Some(data) = image.data.as_ref() else {
        return 0.0;
    };
    let texels = (image.width() * image.height()) as usize;
    let linear: [f32; 256] =
        core::array::from_fn(|c| Color::srgb_u8(c as u8, 0, 0).to_linear().red);
    let sum: f32 = data
        .chunks_exact(4)
        .take(texels)
        .map(|p| {
            let [r, g, b] = [0, 1, 2].map(|k| linear[p[k] as usize]);
            0.2126 * r + 0.7152 * g + 0.0722 * b
        })
        .sum();
    sum / texels.max(1) as f32
}

fn read_glows(r: &mut Reader) -> Vec<(Vec3, Color, f32)> {
    (0..r.u32())
        .map(|_| {
            let [v] = r.f32s::<7>(1).try_into().unwrap();
            (
                Vec3::new(v[0], v[1], v[2]) * SCALE,
                Color::linear_rgb(v[3], v[4], v[5]),
                v[6],
            )
        })
        .collect()
}

pub fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GradedMaterial>>,
) {
    let sanctum_mats: Vec<Handle<GradedMaterial>> = (0..4)
        .map(|role| {
            role_material(
                SANCTUM_ROLES[role],
                SANCTUM_REPEATS[role],
                &Look::SANCTUM,
                SANCTUM_GAIN[role],
                SANCTUM_ROUGHNESS[role],
                SANCTUM_GLOW[role],
                false,
                &mut images,
                &mut materials,
            )
        })
        .collect();
    let (mut merged, mut r) = kit_level::parse(LEVEL, 4, |slot, _| slot);
    let mut sanctum_glows = read_glows(&mut r);
    assert!(r.is_done(), "sanctum level.bin has trailing data");
    let (sanctum_blind, recess) = steps::now(blind(&zrpg_core::dream::sanctum(), &mut merged));
    // The ring stands over the way down.
    let sanctum = zrpg_core::dream::sanctum();
    let ring = crate::level::cell_center(sanctum.stairs);
    let flat = |p: Vec3| p.with_y(0.0);
    if let Some(nearest) = sanctum_glows.iter_mut().min_by(|a, b| {
        flat(a.0)
            .distance(flat(ring))
            .total_cmp(&flat(b.0).distance(flat(ring)))
    }) {
        nearest.2 *= RING_LIGHT;
        nearest.0 -= crate::level::grid_dir(sanctum.stairs_dir) * RING_LIGHT_OUT;
    }
    let theme_materials: Vec<Handle<GradedMaterial>> = (0..THEMES.len())
        .flat_map(|t| (0..4).map(move |role| (t, role)))
        .map(|(t, role)| {
            role_material(
                THEMES[t].textures[role],
                PATCHWORK_REPEATS[role],
                &theme_look(t),
                1.0,
                ROUGHNESS[role],
                GLOW[role],
                true,
                &mut images,
                &mut materials,
            )
        })
        .collect();
    // Each dream's shade map, and its materials reading it.
    let map = &sanctum.map;
    let (sw, sh) = (map.width(), map.height());
    let sanctum_open = |x: i32, z: i32| map.is_walkable(GridPos::new(x, z));
    let sanctum_shade = images.add(shade_image(sw, sh, sanctum_open, SANCTUM_SHADE));
    let sanctum_shaded = shaded(&sanctum_mats, &sanctum_shade, &mut materials);
    let floor_materials = (1..=FLOORS.len() as DreamId)
        .map(|id| {
            let (w, h, cells) = cell_table(id);
            let image = images.add(shade_image(
                w,
                h,
                |x, z| cells[(z * w + x) as usize] != 255,
                1.0,
            ));
            shaded(&theme_materials, &image, &mut materials)
        })
        .collect();
    commands.insert_resource(DreamAssets {
        sanctum: merged
            .into_iter()
            .enumerate()
            .chain(recess)
            .map(|(slot, m)| {
                (
                    meshes.add(shade_mesh(m, sw, sh, sanctum_open)),
                    sanctum_shaded[slot].clone(),
                )
            })
            .collect(),
        sanctum_materials: sanctum_mats,
        sanctum_glows,
        ring: measure_ring(),
        library: Arc::new(Library::parse(MODULES)),
        theme_materials,
        floor_materials,
        sanctum_blind,
    });
}

/// The sanctum's astral ring: its middle, the way it faces (toward you, as
/// you come up to it), and the radius of the disc inside it (to its tube,
/// and a hair into it, so no rim of the world shows round the glimpse).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub centre: Vec3,
    pub normal: Vec3,
    pub radius: f32,
}

/// The disc runs this far into the ring's tube.
const RING_OUTSET: f32 = 0.01;

impl DreamAssets {
    /// The sanctum's astral ring, if it could be measured.
    pub fn ring(&self) -> Option<Ring> {
        self.ring
    }
}

/// Measure the astral ring in the sanctum's level: the module standing in
/// the cell beyond the way on, its middle, and the inner edge of its tube
/// (the nearest of its vertices to its axis, past the lowest tenth, which
/// is its stand).
pub(crate) fn measure_ring() -> Option<Ring> {
    let (per, _) = kit_level::parse(LEVEL, 4096, |_, i| i as usize);
    let sanctum = zrpg_core::dream::sanctum();
    let cell = sanctum.stairs + sanctum.stairs_dir;
    let inside = |p: Vec3| {
        p.x > cell.x as f32 + 0.15
            && p.x < cell.x as f32 + 0.85
            && p.z > cell.y as f32 + 0.15
            && p.z < cell.y as f32 + 0.85
    };
    let ring = per
        .iter()
        .filter(|m| !m.positions.is_empty())
        .filter(|m| {
            let n = m.positions.len() as f32;
            let c = m
                .positions
                .iter()
                .fold(Vec3::ZERO, |a, p| a + Vec3::from(*p))
                / n;
            inside(c)
        })
        .max_by_key(|m| m.positions.len())?;
    let pts: Vec<Vec3> = ring.positions.iter().map(|p| Vec3::from(*p)).collect();
    let (lo, hi) = pts
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    let normal = -crate::level::grid_dir(sanctum.stairs_dir);
    // The ring itself: its upper part, clear of any stand.
    let floor = lo.y + (hi.y - lo.y) * 0.1;
    let upper: Vec<Vec3> = pts.iter().copied().filter(|p| p.y > floor).collect();
    let (ulo, uhi) = upper
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    let centre = Vec3::new(
        (ulo.x + uhi.x) * 0.5,
        uhi.y - (uhi.x - ulo.x) * 0.5,
        (lo.z + hi.z) * 0.5,
    );
    // The tube's inner edge: the nearest of its points to the axis, past
    // whatever hangs in the ring's middle (its focus).
    let outer = (uhi.x - ulo.x) * 0.5;
    let inner = upper
        .iter()
        .map(|p| {
            let d = *p - centre;
            (d - normal * d.dot(normal)).length()
        })
        .filter(|&d| d > outer * 0.6)
        .fold(outer, f32::min);
    let radius = (inner + RING_OUTSET).clamp(0.1, 0.7);
    info!(
        "the astral ring: at {centre}, the disc in it {radius} across its middle ({lo} to {hi}, {} points)",
        pts.len()
    );
    Some(Ring {
        centre,
        normal,
        radius,
    })
}

/// A dream floor ready to spawn.
pub struct Built {
    parts: Vec<(Handle<Mesh>, Handle<GradedMaterial>)>,
    pub(crate) glows: Vec<(Vec3, Color, f32)>,
    /// For a patchwork: which theme each cell is in.
    pub cells: Option<DreamCells>,
    /// The wall the blind arch you arrive through stands against.
    blind: Option<ways::WallFace>,
}

impl Built {
    /// What it holds in words, its meshes aside (tests).
    #[cfg(test)]
    pub(crate) fn words(&self) -> String {
        format!("{:?} {}", self.glows, self.parts.len())
    }

    /// The sanctum's ring light (the crystal light nearest the ring, which
    /// `load` brightens) burns where the way on leads.
    pub fn light_the_ring(&mut self, _assets: &DreamAssets, light: LinearRgba) {
        let sanctum = zrpg_core::dream::sanctum();
        let ring = crate::level::cell_center(sanctum.stairs);
        let flat = |p: Vec3| p.with_y(0.0);
        if let Some(nearest) = self.glows.iter_mut().min_by(|a, b| {
            flat(a.0)
                .distance(flat(ring))
                .total_cmp(&flat(b.0).distance(flat(ring)))
        }) {
            nearest.1 = Color::LinearRgba(light);
        }
    }

    /// What the way on at `stairs` wears, from the dream's own kit: its
    /// ground for the slab under it and its structure for its portal (a
    /// patchwork's, those of the room it is in).
    pub fn way_skin(
        &self,
        assets: &DreamAssets,
        stairs: GridPos,
    ) -> (Handle<GradedMaterial>, Handle<GradedMaterial>) {
        let role = |role: usize| match &self.cells {
            None => assets.sanctum_materials[role].clone(),
            Some(cells) => {
                let theme = cells
                    .theme_at(crate::level::cell_center(stairs))
                    .unwrap_or(0);
                assets.theme_materials[theme * 4 + role].clone()
            }
        };
        (role(GROUND), role(STRUCTURE))
    }

    /// The wall the blind arch you arrive through is walled up with: its
    /// face as the kit drew it, and its material.
    pub fn blind_wall(
        &self,
        assets: &DreamAssets,
    ) -> Option<(ways::WallFace, Handle<GradedMaterial>)> {
        let face = self.blind?;
        let material = match &self.cells {
            None => assets.sanctum_materials.get(face.slot)?.clone(),
            Some(_) => assets.theme_materials.get(face.slot)?.clone(),
        };
        Some((face, material))
    }
}

/// The pool theme of `cell` in dream `id` (the sanctum is theme 0), read
/// straight from its floor's bytes: past its instances (a module, a theme
/// and a placement of 12 floats each) and its lights (7 floats each) to
/// the table of which theme every cell is in.
pub fn theme_at(id: DreamId, cell: GridPos) -> usize {
    if id == SANCTUM {
        return 0;
    }
    let (w, h, cells) = cell_table(id);
    if cell.x < 0 || cell.y < 0 || cell.x >= w || cell.y >= h {
        return 0;
    }
    match cells[(cell.y * w + cell.x) as usize] {
        255 => 0,
        t => t as usize,
    }
}

/// Patchwork dream `id`'s table of which pool theme every cell is in (255
/// for rock), with its width and height, read straight from its floor's
/// bytes: past its instances (a module, a theme and a placement of 12
/// floats each) and its lights (7 floats each).
fn cell_table(id: DreamId) -> (i32, i32, &'static [u8]) {
    let bytes = FLOORS[id as usize - 1];
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 4;
    at += 4 + u32_at(at) * (4 + 4 + 12 * 4);
    at += 4 + u32_at(at) * 7 * 4;
    let (w, h) = (u32_at(at) as i32, u32_at(at + 4) as i32);
    at += 8;
    (w, h, &bytes[at..at + (w * h) as usize])
}

/// Texels of a shade map to a cell's side.
const SHADE_TEXELS: i32 = 4;
/// How much of the sky a floor sees right at the foot of a wall (which
/// stands 5.2 m over it), and how far out from the wall (m) it sees all of
/// it.
const SHADE_FOOT: f32 = 0.3;
const SHADE_REACH: f32 = 2.2;
/// The most a floor reads: a hair under 1, which only a wall reads (its
/// faces take the sky by their height instead: `depth_grade.wgsl`).
const SHADE_OPEN: f32 = 0.98;
/// The sanctum's corridor and hall are roofed, lit by their fill and the
/// hand torch more than by a sky: their floors sit in a third of the
/// shade, so the pattern of the corridor's floor reads down its length.
const SANCTUM_SHADE: f32 = 0.3;

/// How open to the sky each spot of a dream's floor is, a few texels to a
/// cell (`SHADE_TEXELS`): little at the foot of a wall, in a corner least,
/// all of it a couple of metres out, so the walls sit in their own shade on
/// the floor and a corridor is a darker slot than the room it leaves. The
/// grade reads it as the materials' occlusion (`depth_grade.wgsl`): it
/// darkens the sky's light and the ambient light, not the lamps. `open`
/// says which cells are open; the first texel, in the corner of rock that
/// borders every dream, is left fully open for everything but floors to
/// read (`shade_mesh`).
pub(crate) fn shade_map(width: i32, height: i32, open: impl Fn(i32, i32) -> bool) -> Vec<f32> {
    let k = SHADE_TEXELS;
    let (tw, th) = (width * k, height * k);
    let solid = |x: i32, z: i32| x < 0 || z < 0 || x >= width || z >= height || !open(x, z);
    let mut out = Vec::with_capacity((tw * th) as usize);
    for ty in 0..th {
        for tx in 0..tw {
            let p = Vec2::new((tx as f32 + 0.5) / k as f32, (ty as f32 + 0.5) / k as f32);
            let (cx, cz) = (tx / k, ty / k);
            if solid(cx, cz) {
                out.push(SHADE_FOOT);
                continue;
            }
            let mut near = f32::MAX;
            for z in cz - 2..=cz + 2 {
                for x in cx - 2..=cx + 2 {
                    if solid(x, z) {
                        let lo = Vec2::new(x as f32, z as f32);
                        let d = (lo - p).max(p - lo - Vec2::ONE).max(Vec2::ZERO);
                        near = near.min(d.length());
                    }
                }
            }
            // A cell is 2 m.
            let m = near * 2.0;
            let t = ((m - 0.1) / (SHADE_REACH - 0.1)).clamp(0.0, 1.0);
            out.push(SHADE_FOOT + (SHADE_OPEN - SHADE_FOOT) * t * t * (3.0 - 2.0 * t));
        }
    }
    assert!(solid(0, 0), "a dream is bordered by rock");
    out[0] = 1.0;
    out
}

/// [`shade_map`] as an image, filtered smoothly (the grade lays its light
/// in steps), its shade `depth` as deep (1: as drawn).
fn shade_image(width: i32, height: i32, open: impl Fn(i32, i32) -> bool, depth: f32) -> Image {
    use bevy::image::{ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let data = shade_map(width, height, open)
        .into_iter()
        .flat_map(|v| {
            let v = 1.0 - (1.0 - v) * depth;
            let b = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            [b, b, b, 255]
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: (width * SHADE_TEXELS) as u32,
            height: (height * SHADE_TEXELS) as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    image
}

/// Role materials reading a shade map (as their occlusion, by their
/// meshes' second coordinates: `shade_mesh`).
fn shaded(
    base: &[Handle<GradedMaterial>],
    map: &Handle<Image>,
    materials: &mut Assets<GradedMaterial>,
) -> Vec<Handle<GradedMaterial>> {
    base.iter()
        .map(|h| {
            let mut m = materials.get(h).expect("loaded above").clone();
            m.base.occlusion_texture = Some(map.clone());
            m.base.occlusion_channel = bevy::mesh::UvChannel::Uv1;
            materials.add(m)
        })
        .collect()
}

/// A dream's mesh, its second coordinates where it lies in the dream's
/// shade map (`width` by `height` cells, `open` its cells): what faces up
/// reads the floor under it, and so does what stands free, well out in an
/// open cell; a wall, and whatever stands along one, the map's first texel,
/// which reads 1.
fn shade_mesh(m: MeshData, width: i32, height: i32, open: impl Fn(i32, i32) -> bool) -> Mesh {
    let wall = Vec2::new(
        0.5 / (width * SHADE_TEXELS) as f32,
        0.5 / (height * SHADE_TEXELS) as f32,
    );
    let free = |p: &[f32; 3]| {
        let (x, z) = (p[0].floor() as i32, p[2].floor() as i32);
        let (fx, fz) = (p[0] - x as f32, p[2] - z as f32);
        // Over a quarter of a cell (half a metre) from any side of it
        // that is rock.
        let clear = |dx: i32, dz: i32, f: f32| open(x + dx, z + dz) || f > 0.25;
        open(x, z)
            && clear(-1, 0, fx)
            && clear(1, 0, 1.0 - fx)
            && clear(0, -1, fz)
            && clear(0, 1, 1.0 - fz)
    };
    let uv: Vec<[f32; 2]> = m
        .positions
        .iter()
        .zip(&m.normals)
        .map(|(p, n)| {
            if n[1] > 0.6 || free(p) {
                [p[0] / width as f32, p[2] / height as f32]
            } else {
                wall.into()
            }
        })
        .collect();
    m.into_mesh()
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv)
}

/// The paint of the structure (its way on's portal is built of it) of the
/// room `cell` is in, in patchwork dream `id`, and that room's pool theme;
/// and the material a picture standing in that room wears (`level.rs`, the
/// glimpse in its way on): the room's light is baked into its paint, so it
/// is drawn unlit, and no light of the scene falls on it (your torch
/// least of all: you glide right up to it, and a torch at the eye burned it
/// to a pale wash), but it takes the room's look with distance as the
/// room's own structure does: its drain, its dark and its haze.
pub(crate) fn room_structure(id: DreamId, cell: GridPos) -> (&'static [u8], usize) {
    let theme = theme_at(id, cell);
    (THEMES[theme].textures[STRUCTURE], theme)
}

pub(crate) fn room_picture(theme: usize, image: Handle<Image>) -> GradedMaterial {
    theme_look(theme).graded(StandardMaterial {
        base_color_texture: Some(image),
        unlit: true,
        fog_enabled: true,
        ..default()
    })
}

/// The pool theme of the room you arrive in, in dream `id`.
pub fn start_theme(id: DreamId) -> usize {
    theme_at(id, zrpg_core::dream::floor(id).start)
}

/// Build dream `id`: the sanctum as loaded, or a patchwork placed now.
pub fn build(id: DreamId, assets: &DreamAssets, meshes: &mut Assets<Mesh>) -> Built {
    match placing(id, assets) {
        Some(placing) => placed(steps::now(placing), assets, meshes),
        None => sanctum(assets),
    }
}

/// The sanctum, as loaded.
fn sanctum(assets: &DreamAssets) -> Built {
    Built {
        parts: assets.sanctum.clone(),
        glows: assets.sanctum_glows.clone(),
        cells: None,
        blind: assets.sanctum_blind,
    }
}

/// A patchwork's meshes and the rest of it, placed (`placing`), its meshes
/// not yet made assets.
pub(crate) struct Placed {
    id: DreamId,
    parts: Vec<(usize, Mesh)>,
    glows: Vec<(Vec3, Color, f32)>,
    cells: DreamCells,
    blind: Option<ways::WallFace>,
}

/// Placing patchwork `id`, a few of its instances or one of its meshes a
/// step (`steps.rs`); `None` for the sanctum, which is loaded.
pub(crate) fn placing(
    id: DreamId,
    assets: &DreamAssets,
) -> Option<impl Future<Output = Placed> + Send + 'static> {
    if id == SANCTUM {
        return None;
    }
    let library = assets.library.clone();
    Some(async move {
        let (mut merged, mut r) = library
            .place_steps(FLOORS[id as usize - 1], THEMES.len())
            .await;
        steps::pause().await;
        let (blind, recess) = blind(&zrpg_core::dream::floor(id), &mut merged).await;
        let glows = read_glows(&mut r);
        let (width, height) = (r.u32() as i32, r.u32() as i32);
        let themes = r.bytes((width * height) as usize).to_vec();
        assert!(r.is_done(), "dream floor has trailing data");
        let mut seen: Vec<u8> = themes.iter().copied().filter(|&t| t != 255).collect();
        seen.sort();
        seen.dedup();
        let names: Vec<&str> = seen.iter().map(|&t| THEMES[t as usize].id).collect();
        info!("dream {id}: a patchwork of {}", names.join(", "));
        let mut parts = Vec::new();
        for (slot, m) in merged
            .into_iter()
            .enumerate()
            .filter(|(_, m)| !m.indices.is_empty())
            .chain(recess)
        {
            steps::pause().await;
            let open = |x: i32, z: i32| {
                x >= 0
                    && z >= 0
                    && x < width
                    && z < height
                    && themes[(z * width + x) as usize] != 255
            };
            parts.push((slot, shade_mesh(m, width, height, open)));
        }
        Placed {
            id,
            parts,
            glows,
            cells: DreamCells {
                width,
                height,
                themes,
            },
            blind,
        }
    })
}

/// A patchwork placed, its meshes made assets: ready to spawn.
pub(crate) fn placed(placed: Placed, assets: &DreamAssets, meshes: &mut Assets<Mesh>) -> Built {
    let shaded = &assets.floor_materials[placed.id as usize - 1];
    Built {
        parts: placed
            .parts
            .into_iter()
            .map(|(slot, mesh)| (meshes.add(mesh), shaded[slot].clone()))
            .collect(),
        glows: placed.glows,
        cells: Some(placed.cells),
        blind: placed.blind,
    }
}

/// The blind arch you arrive through on `floor`, if it has one: the wall
/// it stands against, read from the kit's meshes, which are then cleared
/// of whatever stood in its opening or before its frame; and, by mesh, the
/// wall that stood in its opening, set back into it.
async fn blind(
    floor: &zrpg_core::Floor,
    meshes: &mut [MeshData],
) -> (Option<ways::WallFace>, Vec<(usize, MeshData)>) {
    let Some(face) = ways::arrival_face(floor) else {
        return (None, Vec::new());
    };
    let (o, _) = ways::dream_portal();
    let wall = ways::blind_wall_steps(meshes, &face, &o).await;
    let mut recess = Vec::new();
    for (slot, mesh) in meshes.iter_mut().enumerate() {
        // A mesh a step (`steps.rs`).
        steps::pause().await;
        let m = ways::clear_blind(mesh, &face, &o);
        if !m.indices.is_empty() {
            recess.push((slot, m));
        }
    }
    (wall, recess)
}

/// A dream's geometry and lights (each with a soft halo), as children of
/// the level.
pub fn spawn(
    parent: &mut ChildSpawnerCommands,
    built: &Built,
    torch: &TorchAssets,
    materials: &mut Assets<StandardMaterial>,
) {
    for (mesh, material) in &built.parts {
        parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
    }
    for (i, &(at, color, lumens)) in built.glows.iter().enumerate() {
        // The lights swell and fade, slowly and out of step, and their
        // halos with them.
        let breath = lighting::Breath {
            lumens,
            phase: i as f32 * 1.7,
            hz: BREATH_HZ,
            depth: BREATH_DEPTH,
        };
        lighting::spawn_halo(
            parent,
            torch,
            materials,
            at,
            GLOW_HALO_RADIUS,
            color,
            breath.phase,
            lighting::Motion::Breath(breath),
        );
        parent.spawn((
            breath,
            PointLight {
                color,
                intensity: lumens,
                range: GLOW_RANGE,
                radius: 0.1,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(at),
        ));
    }
}

/// The air a patchwork's thresholds have blended so far: which floor, the
/// sky colour and the ambient light.
type Air = ((u64, u32), LinearRgba, LinearRgba);

/// Crossing between rooms of a patchwork, the air changes: the haze, the
/// sky behind it and the ambient light ease toward the room you are in.
pub fn thresholds(
    time: Res<Time>,
    run: Res<Run>,
    cells: Option<Res<DreamCells>>,
    mut cams: Query<
        (&Transform, &mut Camera, &mut DistanceFog, &mut AmbientLight),
        With<PlayerCamera>,
    >,
    mut air: Local<Option<Air>>,
) {
    let _span = crate::spans::span("dream:thresholds");
    let Some(cells) =
        cells.filter(|_| matches!(run.floor.place, zrpg_core::Place::Dream(id) if id != SANCTUM))
    else {
        *air = None;
        return;
    };
    let Ok((at, mut camera, mut fog, mut ambient)) = cams.single_mut() else {
        return;
    };
    let Some(theme) = cells.theme_at(at.translation) else {
        return;
    };
    let look = theme_look(theme);
    let (sky, light) = (look.sky.to_linear(), look.ambient_color.to_linear());
    let floor = (run.run_seed, run.depth);
    let (sky, light) = match *air {
        // A new floor starts in its first room's air.
        Some((f, s, l)) if f == floor => {
            let k = 1.0 - (-THRESHOLD_RATE * time.delta_secs()).exp();
            (s.mix(&sky, k), l.mix(&light, k))
        }
        _ => (sky, light),
    };
    *air = Some((floor, sky, light));
    let sky_color = Color::LinearRgba(sky);
    camera.clear_color = ClearColorConfig::Custom(sky_color);
    fog.color = untonemapped(sky_color);
    ambient.color = Color::LinearRgba(light);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The floor sits in the walls' shade: darkest at a wall's foot and in
    /// a corner, open a couple of metres out, a corridor a darker slot than
    /// the room it leaves; only the map's first texel reads the walls' 1.
    #[test]
    fn the_walls_shade_the_floor_at_their_feet() {
        // A room five cells square with a corridor off its north side.
        let open = |x: i32, z: i32| {
            ((1..=5).contains(&x) && (3..=7).contains(&z)) || (x == 3 && (1..=2).contains(&z))
        };
        let (w, h) = (7, 9);
        let map = shade_map(w, h, open);
        let k = SHADE_TEXELS as f32;
        let at =
            |x: f32, z: f32| map[((z * k) as i32 * w * SHADE_TEXELS + (x * k) as i32) as usize];
        let (middle, foot, corner, corridor) =
            (at(3.5, 5.5), at(1.1, 5.5), at(1.1, 3.1), at(3.5, 1.5));
        assert!(middle > 0.9, "the room's middle: {middle}");
        assert!(foot < 0.45, "a wall's foot: {foot}");
        assert!(corner <= foot, "a corner {corner}, a foot {foot}");
        assert!(
            corridor < middle - 0.3,
            "the corridor {corridor}, the room {middle}"
        );
        assert_eq!(map[0], 1.0);
        assert!(map[1..].iter().all(|&v| (SHADE_FOOT..0.995).contains(&v)));
        // Every dream's own map: the first texel is rock, and every cell
        // beside a wall is darker at the wall than at its middle.
        for id in 1..=FLOORS.len() as DreamId {
            let (w, h, cells) = cell_table(id);
            let open = |x: i32, z: i32| cells[(z * w + x) as usize] != 255;
            assert!(!open(0, 0), "dream {id}");
            let map = shade_map(w, h, open);
            let at =
                |x: f32, z: f32| map[((z * k) as i32 * w * SHADE_TEXELS + (x * k) as i32) as usize];
            for z in 1..h - 1 {
                for x in 1..w - 1 {
                    if open(x, z) && !open(x - 1, z) {
                        let (x, z) = (x as f32, z as f32);
                        assert!(at(x + 0.1, z + 0.5) < at(x + 0.5, z + 0.5), "dream {id}");
                    }
                }
            }
        }
    }

    /// Dream `id`'s kit meshes, placed (the sanctum's as loaded).
    fn kit_meshes(id: DreamId) -> Vec<MeshData> {
        if id == SANCTUM {
            kit_level::parse(LEVEL, 4, |slot, _| slot).0
        } else {
            Library::parse(MODULES)
                .place(FLOORS[id as usize - 1], THEMES.len())
                .0
        }
    }

    fn dream_floor(id: DreamId) -> zrpg_core::Floor {
        if id == SANCTUM {
            zrpg_core::dream::sanctum()
        } else {
            zrpg_core::dream::floor(id)
        }
    }

    /// The blind arch you arrive through in every dream is walled up in the
    /// very wall face it stands on: straight on, every point of its opening
    /// shows the same kit mesh (so the same material) and the same texel
    /// as the wall showed there before, set back a reveal's depth into it;
    /// and its seal behind (for any gap) is in the mesh most of that face
    /// is seen in, its texture running on from the wall's own where the
    /// wall stood in the opening.
    #[test]
    fn a_blind_arch_is_walled_up_in_the_wall_it_stands_on() {
        let (o, _) = ways::dream_portal();
        let off = |a: f32, b: f32| {
            let d = (a - b).rem_euclid(1.0);
            d.min(1.0 - d)
        };
        let mut seen = 0;
        for id in 0..zrpg_core::dream::count() as DreamId {
            let floor = dream_floor(id);
            let Some(face) = ways::arrival_face(&floor) else {
                continue;
            };
            seen += 1;
            let mut meshes = kit_meshes(id);
            let wall = ways::blind_wall(&meshes, &face, &o).expect("a wall behind the arch");
            let before = ways::wall_triangles(&meshes, &face, &o);
            let mut recess = vec![MeshData::default(); meshes.len()];
            for (mesh, set_back) in meshes.iter_mut().zip(recess.iter_mut()) {
                *set_back = ways::clear_blind(mesh, &face, &o);
            }
            for (mesh, set_back) in meshes.iter_mut().zip(recess) {
                let base = mesh.positions.len() as u32;
                mesh.positions.extend(set_back.positions);
                mesh.normals.extend(set_back.normals);
                mesh.uvs.extend(set_back.uvs);
                mesh.indices
                    .extend(set_back.indices.iter().map(|i| i + base));
            }
            let after = ways::wall_triangles(&meshes, &face, &o);
            // What of the face is seen straight on, by mesh, finely.
            let mut seen_by = vec![0usize; meshes.len()];
            for i in -45..=45 {
                for j in 1..=((o.top / 0.01) as i32) {
                    if let Some((k, _)) = ways::wall_hit(&before, i as f32 * 0.01, j as f32 * 0.01)
                    {
                        seen_by[before[k].0] += 1;
                    }
                }
            }
            let most = (0..seen_by.len()).max_by_key(|&i| seen_by[i]).unwrap();
            assert_eq!(
                wall.slot, most,
                "dream {id}: sealed in another mesh than its wall"
            );
            let at = |tris: &[ways::WallTriangle], u: f32, y: f32| {
                ways::wall_hit(tris, u, y).map(|(k, w)| {
                    let (slot, l, uv) = &tris[k];
                    let d = l[0].z * w[0] + l[1].z * w[1] + l[2].z * w[2];
                    (*slot, uv[0] * w[0] + uv[1] * w[1] + uv[2] * w[2], d)
                })
            };
            let (mut asked, mut runs_on) = (0, 0);
            for i in -6..=6 {
                for j in 1..=12 {
                    let (u, y) = (i as f32 * 0.05, j as f32 * 0.075);
                    let Some((slot, uv, d)) = at(&before, u, y) else {
                        continue;
                    };
                    let (slot2, uv2, d2) = at(&after, u, y).expect("the opening is walled up");
                    assert_eq!(
                        (slot2, off(uv2.x, uv.x) < 1e-3, off(uv2.y, uv.y) < 1e-3),
                        (slot, true, true),
                        "dream {id} at ({u}, {y}): not the wall that stood there"
                    );
                    assert!(
                        d2 >= d + ways::BLIND_SET_BACK - 1e-3
                            && d2 > -ways::BLIND_OUT - ways::GATE_DEPTH,
                        "dream {id} at ({u}, {y}): set back from {d} only to {d2}"
                    );
                    if slot == wall.slot {
                        asked += 1;
                        let want = wall.uv(u, y);
                        if off(uv.x, want[0]) < 0.01 && off(uv.y, want[1]) < 0.01 {
                            runs_on += 1;
                        }
                    }
                }
            }
            assert!(
                asked > 0 && runs_on > 0,
                "dream {id}: its seal's texture runs on nowhere"
            );
        }
        assert!(seen >= 10, "{seen}");
    }

    /// Whether the segment from `a` to `b` passes through any of `meshes`'
    /// triangles short of `b`.
    fn blocked(meshes: &[MeshData], a: Vec3, b: Vec3) -> bool {
        let dir = b - a;
        meshes.iter().any(|m| {
            m.indices.chunks_exact(3).any(|t| {
                let [p0, p1, p2] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let (e1, e2) = (p1 - p0, p2 - p0);
                let h = dir.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-9 {
                    return false;
                }
                let f = 1.0 / det;
                let s = a - p0;
                let u = f * s.dot(h);
                if !(0.0..=1.0).contains(&u) {
                    return false;
                }
                let q = s.cross(e1);
                let v = f * dir.dot(q);
                if v < 0.0 || u + v > 1.0 {
                    return false;
                }
                let t = f * e2.dot(q);
                t > 1e-4 && t < 1.0 - 1e-3
            })
        })
    }

    /// Nothing of the kit stands in front of the blind arch you arrive
    /// through, in any dream: from where you stand on arriving (turned
    /// round) and from the cell before it, the whole of its opening, at its
    /// face, and of its piers' faces is in plain sight. Before the kit is
    /// cleared, some dreams' leaves and rock stood before it.
    #[test]
    fn nothing_of_the_kit_stands_before_a_blind_arch() {
        let (o, _) = ways::dream_portal();
        let mut hidden_before = 0;
        for id in 0..zrpg_core::dream::count() as DreamId {
            let floor = dream_floor(id);
            let Some(face) = ways::arrival_face(&floor) else {
                continue;
            };
            let eye_high = crate::atmosphere::Look::of(&floor).eye_height;
            let eyes = [-0.5, -1.5].map(|d| face.at(0.0, eye_high, d - crate::view::EYE_BACK));
            let mut targets = Vec::new();
            for i in -6..=6 {
                let u = i as f32 / 6.0 * (o.half - 0.04);
                let rise = (o.half * o.half - u * u).max(0.0).sqrt();
                for j in 1..=12 {
                    let y = j as f32 / 12.0 * (o.jamb_top + rise - 0.05);
                    targets.push(face.at(u, y, -ways::BLIND_OUT - ways::GATE_DEPTH));
                }
            }
            for side in [-1.0, 1.0] {
                for j in 1..=8 {
                    let y = j as f32 / 8.0 * o.jamb_top;
                    targets.push(face.at(
                        side * (o.half + 0.03),
                        y,
                        -ways::BLIND_OUT - ways::GATE_DEPTH,
                    ));
                }
            }
            let mut meshes = kit_meshes(id);
            let count = |meshes: &[MeshData]| {
                eyes.iter()
                    .flat_map(|&e| targets.iter().map(move |&t| (e, t)))
                    .filter(|&(e, t)| blocked(meshes, e, t))
                    .count()
            };
            hidden_before += count(&meshes);
            let mut recess = Vec::new();
            for mesh in meshes.iter_mut() {
                recess.push(ways::clear_blind(mesh, &face, &o));
            }
            meshes.extend(recess);
            let hidden = count(&meshes);
            assert_eq!(
                hidden, 0,
                "dream {id}: {hidden} sight lines to its blind arch blocked"
            );
        }
        assert!(
            hidden_before > 0,
            "the kit stood before none of them: the test sees nothing"
        );
    }

    #[test]
    fn palettes_follow_the_pool() {
        assert_eq!(PALETTES.len(), THEMES.len());
        for (p, t) in PALETTES.iter().zip(&THEMES) {
            assert_eq!(p.id, t.id);
        }
    }

    /// The sanctum lands on the game grid: the 15 x 16 cell layout, open
    /// to the sky over its reliquary alone (its coffered ceiling, up at
    /// 4.26 m, is kept over the corridor you arrive in and the hall it
    /// opens on; its walls stand over 3 m), its floor slabs' tops at 0,
    /// and its lights in the cells where the crystals stand.
    #[test]
    fn the_sanctum_lands_on_the_game_grid() {
        let (meshes, mut r) = kit_level::parse(LEVEL, 4, |slot, _| slot);
        let all: Vec<[f32; 3]> = meshes.iter().flat_map(|m| m.positions.clone()).collect();
        let triangles: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
        assert!((11_500..13_500).contains(&triangles), "{triangles}");
        let (lo, hi) = all.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
            let p = Vec3::from_array(*p);
            (lo.min(p), hi.max(p))
        });
        assert!(lo.x >= 0.9 && hi.x <= 14.1, "{lo} {hi}");
        assert!(lo.z >= 0.9 && hi.z <= 15.1, "{lo} {hi}");
        assert!(hi.y > 4.2 * SCALE && hi.y < 4.4 * SCALE, "{hi}");
        let roof: Vec<&[f32; 3]> = all.iter().filter(|p| p[1] > 4.1 * SCALE).collect();
        for p in &roof {
            let (x, z) = (p[0], p[2]);
            let corridor = (6.0..=9.0).contains(&x) && z >= 11.0;
            let hall = (1.9..=13.1).contains(&x) && (5.9..=11.1).contains(&z);
            assert!(corridor || hall, "a ceiling over ({x}, {z})");
        }
        assert!(
            roof.iter().any(|p| p[2] > 12.0),
            "no roof over the corridor"
        );
        assert!(roof.iter().any(|p| p[2] < 9.0), "no roof over the hall");
        // Floor slabs are 0.2 m thick, top at 0.
        assert!((lo.y - (-0.2 * SCALE)).abs() < 0.01, "{lo}");
        let floor = zrpg_core::dream::sanctum();
        let glows = read_glows(&mut r);
        assert_eq!(glows.len(), 7);
        for (at, _, _) in glows {
            let cell = zrpg_core::GridPos::new(at.x as i32, at.z as i32);
            assert!(
                !floor.map.is_walkable(cell),
                "a light in the lane at {cell:?}"
            );
        }
        assert!(r.is_done());
    }

    /// Every patchwork floor places cleanly and agrees with its map: the
    /// cell grids match, every walkable cell is in a theme, and every room
    /// is lit.
    #[test]
    fn a_cells_theme_is_read_from_the_floor() {
        let library = Library::parse(MODULES);
        for (k, bytes) in FLOORS.iter().enumerate() {
            let (_, mut r) = library.place(bytes, THEMES.len());
            read_glows(&mut r);
            let (w, h) = (r.u32() as i32, r.u32() as i32);
            let themes = r.bytes((w * h) as usize).to_vec();
            let id = k as DreamId + 1;
            for y in 0..h {
                for x in 0..w {
                    let t = themes[(y * w + x) as usize];
                    let want = if t == 255 { 0 } else { t as usize };
                    assert_eq!(theme_at(id, GridPos::new(x, y)), want);
                }
            }
        }
        assert_eq!(start_theme(SANCTUM), 0);
    }

    #[test]
    fn patchworks_agree_with_their_maps() {
        let library = Library::parse(MODULES);
        for (k, bytes) in FLOORS.iter().enumerate() {
            let (meshes, mut r) = library.place(bytes, THEMES.len());
            let triangles: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
            // `make_patchwork.py`'s budget for the kit's modules, for modest
            // hardware, and the backing behind the walls (a few quads a
            // wall, and a tray under each cell of pavers).
            assert!(triangles <= 47_000, "floor {k}: {triangles} triangles");
            let glows = read_glows(&mut r);
            assert!(!glows.is_empty(), "floor {k} has no light");
            let (w, h) = (r.u32() as i32, r.u32() as i32);
            let themes = r.bytes((w * h) as usize).to_vec();
            assert!(r.is_done());
            let floor = zrpg_core::dream::floor(k as DreamId + 1);
            assert_eq!((floor.map.width(), floor.map.height()), (w, h), "floor {k}");
            for p in floor.map.positions().filter(|&p| floor.map.is_walkable(p)) {
                let t = themes[(p.y * w + p.x) as usize];
                assert!((t as usize) < THEMES.len(), "floor {k}: {p:?} has no theme");
            }
        }
    }

    /// How unevenly a triangle's texels lie on it: how many times longer
    /// they are along their longest direction than across it (1 is square
    /// texels), or None where its UVs are degenerate.
    fn stretch(p: [Vec3; 3], uv: [Vec2; 3]) -> Option<f32> {
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let (t1, t2) = (uv[1] - uv[0], uv[2] - uv[0]);
        let det = t1.perp_dot(t2);
        if det.abs() < 1e-12 {
            return None;
        }
        // What one unit of U and of V span along the triangle.
        let du = (e1 * t2.y - e2 * t1.y) / det;
        let dv = (e2 * t1.x - e1 * t2.x) / det;
        let (a, b, c) = (du.length_squared(), du.dot(dv), dv.length_squared());
        let half = (a + c) / 2.0;
        let disc = (half * half - (a * c - b * b)).max(0.0).sqrt();
        Some(((half + disc) / (half - disc).max(1e-18)).sqrt())
    }

    /// No barcodes: in every patchwork floor as shipped, no structure or
    /// detail triangle over 0.05 m2 carries its texture stretched more than
    /// 4:1 (a whole texture squeezed into a rib 4 m by 0.22 m was 18:1).
    #[test]
    fn patchwork_panels_are_not_stretched() {
        let library = Library::parse(MODULES);
        // 0.05 m2, in game units.
        let big = 0.05 * SCALE * SCALE;
        let mut checked = 0;
        for (k, bytes) in FLOORS.iter().enumerate() {
            let (meshes, _) = library.place(bytes, THEMES.len());
            for (slot, mesh) in meshes.iter().enumerate() {
                if slot % 4 != STRUCTURE && slot % 4 != DETAIL {
                    continue;
                }
                for tri in mesh.indices.chunks_exact(3) {
                    let p = [0, 1, 2].map(|i| Vec3::from_array(mesh.positions[tri[i] as usize]));
                    if (p[1] - p[0]).cross(p[2] - p[0]).length() / 2.0 <= big {
                        continue;
                    }
                    let uv = [0, 1, 2].map(|i| Vec2::from_array(mesh.uvs[tri[i] as usize]));
                    let worst = stretch(p, uv).unwrap_or(f32::INFINITY);
                    assert!(
                        worst <= 4.0,
                        "floor {k}, {} role {}: a face's texture is stretched {worst:.1}:1",
                        THEMES[slot / 4].id,
                        slot % 4,
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 10_000, "only {checked} panel triangles checked");
    }

    /// Every dream room's surface keeps the grain the owner asked for: no
    /// block a flat fill. Inside its texels the median |Laplacian| over
    /// the local mean (7 x 7) is 0.06 or more, on every role of every
    /// theme (`make_dream_surfaces.py` lays a texel grain before its value
    /// steps).
    #[test]
    fn dream_surfaces_keep_their_grain() {
        for theme in &THEMES {
            for (role, png) in theme.textures.iter().enumerate() {
                let image = textures::embedded(png);
                let (w, h) = (image.width() as i32, image.height() as i32);
                let data = image.data.as_ref().unwrap();
                let luma: Vec<f32> = data
                    .chunks_exact(4)
                    .map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32)
                    .collect();
                let at = |x: i32, y: i32| luma[(y.rem_euclid(h) * w + x.rem_euclid(w)) as usize];
                let mut grain: Vec<f32> = Vec::with_capacity((w * h) as usize);
                for y in 0..h {
                    for x in 0..w {
                        let lap = (4.0 * at(x, y)
                            - at(x - 1, y)
                            - at(x + 1, y)
                            - at(x, y - 1)
                            - at(x, y + 1))
                        .abs();
                        let mut mean = 0.0;
                        for dy in -3..=3 {
                            for dx in -3..=3 {
                                mean += at(x + dx, y + dy);
                            }
                        }
                        grain.push(lap / (mean / 49.0).max(1.0));
                    }
                }
                grain.sort_by(f32::total_cmp);
                let median = grain[grain.len() / 2];
                assert!(
                    median >= 0.06,
                    "{} role {role}: grain {median:.3}",
                    theme.id
                );
            }
        }
    }

    /// The far haze judges a room's drawing against the mean of its paint
    /// as the GPU reads it: linear light, by luma, over the first level
    /// only (the mips after it are left out); every theme's drawn stone
    /// has one.
    #[test]
    fn far_haze_reads_the_mean_of_the_paint() {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        let mut image = Image::new_fill(
            Extent3d {
                width: 2,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::all(),
        );
        let data = image.data.as_mut().unwrap();
        data[4..8].copy_from_slice(&[0, 0, 0, 255]);
        // A first level of a white and a black texel, then a mip of white.
        data.extend_from_slice(&[255, 255, 255, 255]);
        assert!((mean_paint(&image) - 0.5).abs() < 1e-4);
        for theme in &THEMES {
            for png in theme.textures {
                let paint = mean_paint(&textures::drawn_kit_image(png, true));
                assert!(paint > 0.005 && paint < 1.0, "{}: {paint}", theme.id);
            }
        }
    }
}
