//! Hand-built levels from asset kits, in the `level.bin` format written by
//! `tools/make_ruins.py` and `tools/make_dreamscape.py`: each module's
//! primitives (material slot, positions, normals, UVs, 16-bit indices),
//! then every placed instance (module, 3x3 linear part by columns,
//! translation), all in the kit's metres. A trailing section is the
//! caller's: wall faces for the ruins' foliage, lights for a dreamscape.
//!
//! Every instance is baked into the merged mesh its slot joins, scaled by
//! [`SCALE`] once, so a whole level draws in a handful of calls.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Kit metres to game units: one 2 m kit cell is one game cell.
pub const SCALE: f32 = 0.5;

/// Little-endian reader for `level.bin`.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> &[u8] {
        let s = &self.bytes[self.at..self.at + n];
        self.at += n;
        s
    }

    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }

    pub fn f32s<const N: usize>(&mut self, count: usize) -> Vec<[f32; N]> {
        (0..count)
            .map(|_| core::array::from_fn(|_| f32::from_le_bytes(self.take(4).try_into().unwrap())))
            .collect()
    }

    fn u16s(&mut self, count: usize) -> Vec<u16> {
        let v = (0..count)
            .map(|_| u16::from_le_bytes(self.take(2).try_into().unwrap()))
            .collect();
        // Index lists are padded to four bytes.
        if count % 2 == 1 {
            self.take(2);
        }
        v
    }

    /// Whether everything has been read.
    pub fn is_done(&self) -> bool {
        self.at == self.bytes.len()
    }
}

struct Primitive {
    slot: usize,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

#[derive(Clone, Default)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    /// Light baked into it, where it has any (none from a kit).
    pub colors: Vec<[f32; 4]>,
}

impl MeshData {
    pub fn into_mesh(self) -> Mesh {
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices));
        if self.colors.is_empty() {
            mesh
        } else {
            mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        }
    }
}

/// A module's primitives, ready to place.
pub struct Module(Vec<Primitive>);

fn read_modules(r: &mut Reader) -> Vec<Module> {
    (0..r.u32())
        .map(|_| {
            Module(
                (0..r.u32())
                    .map(|_| {
                        let slot = r.u32() as usize;
                        let n = r.u32() as usize;
                        let positions = r.f32s::<3>(n);
                        let normals = r.f32s::<3>(n);
                        let uvs = r.f32s::<2>(n);
                        let count = r.u32() as usize;
                        Primitive {
                            slot,
                            positions,
                            normals,
                            uvs,
                            indices: r.u16s(count),
                        }
                    })
                    .collect(),
            )
        })
        .collect()
}

/// Read one placement: the module, then its 3x3 linear part by columns
/// and its translation, in kit metres.
fn read_placement(r: &mut Reader) -> (Mat3, Vec3) {
    let [m] = r.f32s::<12>(1).try_into().unwrap();
    (Mat3::from_cols_slice(&m[..9]), Vec3::from_slice(&m[9..]))
}

/// How a primitive is baked. The kits' own way (the default) keeps each
/// module's UVs and its bevels; masonry laid as one wall (the ruins') can
/// ask for more.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bake {
    /// The module's chamfers where it meets its neighbours are squared
    /// off: every coordinate within [`FLUSH_SNAP`] of a [`FLUSH_GRID`]
    /// line (in the kit's metres, before placing) moves onto it, so
    /// collinear walls, stacked courses and paving slabs meet flush, with
    /// no dark groove between them. The painting draws the joints.
    pub flush: bool,
    /// Texture coordinates from where each vertex stands in the world
    /// (game units) instead of the module's own: an upright face takes U
    /// along the wall (read left to right as you face it) and V down from
    /// the top of the painting, `size.y` tall, its last row at the ground;
    /// a face turned up or down takes X and Z. One painting `size` across
    /// covers every module, so courses run on from one to the next and
    /// round corners, and the same stones never stand side by side.
    pub world_uv: Option<Vec2>,
    /// Added to U on an upright face, so parallel runs of wall do not
    /// show the same stones at the same place: `x` on a face whose U runs
    /// along world X (it faces north or south), `y` on one whose U runs
    /// along Z. A wall and a pilaster standing on one line take the same
    /// offset, so the pilaster's face carries the wall's own joints.
    pub u_offset: Vec2,
    /// On a face turned up, the painting is turned a quarter, its rows
    /// running along Z: the top of a wall that runs along X shows its
    /// courses' joints across it, as coping stones laid over the wall,
    /// instead of along it like planks.
    pub turn_tops: bool,
}

/// The grid [`Bake::flush`] squares chamfers off onto, and how near a
/// coordinate must lie to move (the kits' chamfers are 0.014 to 0.02 m).
pub const FLUSH_GRID: f32 = 0.1;
pub const FLUSH_SNAP: f32 = 0.022;

fn flushed(p: Vec3) -> Vec3 {
    let snap = |c: f32| {
        let line = (c / FLUSH_GRID).round() * FLUSH_GRID;
        if (c - line).abs() <= FLUSH_SNAP {
            line
        } else {
            c
        }
    };
    Vec3::new(snap(p.x), snap(p.y), snap(p.z))
}

/// The world-space texture coordinates of a vertex at `p` (game units)
/// with normal `n`, for a painting `size` across ([`Bake::world_uv`]).
pub fn world_uv(p: Vec3, n: Vec3, size: Vec2, u_offset: Vec2, turn_tops: bool) -> [f32; 2] {
    if n.y.abs() >= 0.7 {
        return if turn_tops {
            [p.z / size.x, p.x / size.x]
        } else {
            [p.x / size.x, p.z / size.x]
        };
    }
    // As you face the wall, its right is the normal turned a quarter
    // clockwise seen from above.
    let u = if n.x.abs() > n.z.abs() {
        -p.z * n.x.signum() + u_offset.y
    } else {
        p.x * n.z.signum() + u_offset.x
    };
    [u / size.x, 1.0 - p.y / size.y]
}

impl Module {
    /// Bake this module, placed by `linear` and `translation`, into the
    /// meshes `pick(slot)` chooses, each primitive as `how(slot)` says.
    fn bake(
        &self,
        linear: Mat3,
        translation: Vec3,
        out: &mut [MeshData],
        pick: impl Fn(usize) -> usize,
        how: impl Fn(usize) -> Bake,
    ) {
        let normal_matrix = linear.inverse().transpose();
        // A mirroring transform would turn faces inside out.
        let flip = linear.determinant() < 0.0;
        for prim in &self.0 {
            let mesh = &mut out[pick(prim.slot)];
            let bake = how(prim.slot);
            let base = mesh.positions.len() as u32;
            for ((p, n), uv) in prim.positions.iter().zip(&prim.normals).zip(&prim.uvs) {
                let local = Vec3::from_array(*p);
                let local = if bake.flush { flushed(local) } else { local };
                let world = (linear * local + translation) * SCALE;
                let normal = (normal_matrix * Vec3::from_array(*n)).normalize();
                mesh.positions.push(world.to_array());
                mesh.normals.push(normal.to_array());
                mesh.uvs.push(match bake.world_uv {
                    Some(size) => world_uv(world, normal, size, bake.u_offset, bake.turn_tops),
                    None => *uv,
                });
            }
            for tri in prim.indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| base + i as u32);
                mesh.indices
                    .extend_from_slice(&if flip { [a, c, b] } else { [a, b, c] });
            }
        }
    }
}

/// Read the modules and place every instance, merging into `meshes` meshes:
/// `pick(slot, instance)` says which one each primitive joins. Returns them
/// and the reader, at the caller's trailing section.
pub fn parse(
    bytes: &[u8],
    meshes: usize,
    pick: impl Fn(usize, u32) -> usize,
) -> (Vec<MeshData>, Reader<'_>) {
    parse_placed(
        bytes,
        meshes,
        |slot, i, _| pick(slot, i),
        |_, _| Bake::default(),
    )
}

/// One placed instance, as [`parse_placed`] shows it to its caller: its
/// module, and its linear part and translation in the kit's metres.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub module: usize,
    pub linear: Mat3,
    pub translation: Vec3,
}

/// [`parse`], where the caller sees each instance's placement (`pick(slot,
/// instance, placed)`) and says how each of its primitives is baked
/// (`how(slot, placed)`, [`Bake`]).
pub fn parse_placed(
    bytes: &[u8],
    meshes: usize,
    pick: impl Fn(usize, u32, &Placed) -> usize,
    how: impl Fn(usize, &Placed) -> Bake,
) -> (Vec<MeshData>, Reader<'_>) {
    let mut r = Reader { bytes, at: 0 };
    assert_eq!(r.take(4), b"ZRL1", "level.bin header");
    let modules = read_modules(&mut r);
    let mut out: Vec<MeshData> = (0..meshes).map(|_| MeshData::default()).collect();
    for i in 0..r.u32() {
        let module = r.u32() as usize;
        let (linear, translation) = read_placement(&mut r);
        let placed = Placed {
            module,
            linear,
            translation,
        };
        modules[module].bake(
            linear,
            translation,
            &mut out,
            |slot| pick(slot, i, &placed),
            |slot| how(slot, &placed),
        );
    }
    (out, r)
}

/// Instances placed between two pauses in placing a floor ahead.
const PLACED_A_STEP: usize = 8;

/// A library of modules shared by several floors (`modules.bin`, written by
/// `tools/make_patchwork.py`): each module once per material remap.
pub struct Library(Vec<Module>);

impl Library {
    pub fn parse(bytes: &[u8]) -> Library {
        let mut r = Reader { bytes, at: 0 };
        assert_eq!(r.take(4), b"ZRM1", "modules.bin header");
        let modules = read_modules(&mut r);
        assert!(r.is_done(), "modules.bin has trailing data");
        Library(modules)
    }

    /// Place a floor's instances (a `floor_NN.bin`: each a library module,
    /// its theme, and its placement), merging into `themes` x 4 meshes, one
    /// per theme and role. Returns them and the reader, at the floor's
    /// lights.
    #[cfg(test)]
    pub fn place<'a>(&self, floor: &'a [u8], themes: usize) -> (Vec<MeshData>, Reader<'a>) {
        crate::steps::now(self.place_steps(floor, themes))
    }

    /// [`Library::place`], a few instances a step (`steps.rs`).
    pub async fn place_steps<'a>(
        &self,
        floor: &'a [u8],
        themes: usize,
    ) -> (Vec<MeshData>, Reader<'a>) {
        let mut r = Reader {
            bytes: floor,
            at: 0,
        };
        assert_eq!(r.take(4), b"ZRV1", "dream floor header");
        let mut out: Vec<MeshData> = (0..themes * 4).map(|_| MeshData::default()).collect();
        for k in 0..r.u32() as usize {
            crate::steps::tick(k, PLACED_A_STEP).await;
            let module = r.u32() as usize;
            let theme = r.u32() as usize;
            let (linear, translation) = read_placement(&mut r);
            self.0[module].bake(
                linear,
                translation,
                &mut out,
                |slot| theme * 4 + slot,
                |_| Bake::default(),
            );
        }
        (out, r)
    }
}

/// Read bytes as they come: for the caller's trailing sections.
impl Reader<'_> {
    pub fn bytes(&mut self, n: usize) -> &[u8] {
        self.take(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A painting in world space reads left to right as you face the wall,
    /// whichever way it faces, with its last row at the ground; a face
    /// turned up or down takes X and Z.
    #[test]
    fn world_uv_reads_as_you_face_the_wall() {
        let size = Vec2::new(4.0, 2.0);
        // Facing each wall, a step to your right is a step on in U.
        for n in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let right = Vec3::Y.cross(n);
            let at = Vec3::new(3.0, 0.0, 5.0);
            let [u0, v0] = world_uv(at, n, size, Vec2::ZERO, false);
            let [u1, _] = world_uv(at + right * 0.4, n, size, Vec2::ZERO, false);
            assert!((u1 - u0 - 0.1).abs() < 1e-5, "{n}: {u0} -> {u1}");
            assert_eq!(v0, 1.0, "{n}: the foot is the last row");
            let [_, v] = world_uv(at + Vec3::Y * 2.0, n, size, Vec2::ZERO, false);
            assert!(v.abs() < 1e-6, "{n}: the top is the first row");
        }
        assert_eq!(
            world_uv(
                Vec3::new(1.0, 0.0, 3.0),
                Vec3::Y,
                size,
                Vec2::splat(0.7),
                false
            ),
            [0.25, 0.75]
        );
        assert_eq!(
            world_uv(Vec3::new(1.0, 0.0, 3.0), Vec3::Y, size, Vec2::ZERO, true),
            [0.75, 0.25]
        );
        // An offset moves the painting along the wall: its own for walls
        // that run along X and for walls that run along Z.
        let offset = Vec2::new(1.0, 2.0);
        let [u, _] = world_uv(Vec3::ZERO, Vec3::Z, size, offset, false);
        assert_eq!(u, 0.25);
        let [u, _] = world_uv(Vec3::ZERO, Vec3::X, size, offset, false);
        assert_eq!(u, 0.5);
    }

    /// The kits' chamfers (0.014 to 0.02 m) square off onto the grid; the
    /// columns' broad bevels (0.025 m) and everything else stay.
    #[test]
    fn flush_squares_off_only_the_chamfers() {
        assert_eq!(
            flushed(Vec3::new(0.982, 0.979, -0.182)),
            Vec3::new(1.0, 1.0, -0.2)
        );
        assert_eq!(
            flushed(Vec3::new(-0.986, -0.014, 0.017)),
            Vec3::new(-1.0, 0.0, 0.0)
        );
        let kept = Vec3::new(0.325, 3.625, -0.475);
        assert_eq!(flushed(kept), kept);
    }
}
