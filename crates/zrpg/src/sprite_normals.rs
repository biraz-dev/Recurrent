//! The painted relief of the creatures and the props: a second sheet of
//! normals beside each sheet of colours (`tools/make_sprite_normals.py`
//! draws them from the paint itself), so the place's lights fall on every
//! texel of a card as on a modelled thing. A torch at your right lights a
//! creature's right side and leaves its left in shade; your own torch
//! models it from the front and falls off to its edges.
//!
//! A card needs two things for that: tangents on its mesh (which way its
//! picture runs across it; without them the engine ignores a normal map)
//! and its sheet of normals on its material. Both are given only while
//! the relief is on ([`on`]), so with `ZRPG_SPRITE_NORMALS=0` every card is
//! drawn exactly as it was before there was any.
//!
//! The sheets are small indexed PNGs laid out as their colours are (a
//! creature's at half its colours' size: the cells line up all the same,
//! since a material's `uv_transform` picks the cell on both). They are
//! held as two bytes a texel (x and y; the engine rebuilds z) and read
//! texel by texel, never blended, so the light keeps the paint's own
//! grain.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zrpg_core::EnemyKind;

use crate::textures;

/// Whether cards take the light by their painted relief: always, but for
/// `ZRPG_SPRITE_NORMALS=0` (captures of the picture without it).
pub(crate) fn on() -> bool {
    !std::env::var("ZRPG_SPRITE_NORMALS").is_ok_and(|v| v == "0")
}

/// How far a creature's painted relief turns the light on its card (1: as
/// its sheet draws it; `depth_grade.wgsl`, `relief.x`). A creature is a
/// flat card turned to the eye, so its sheet is all the form it has.
pub(crate) const CREATURE_RELIEF: f32 = 1.0;
/// The same for a prop. A prop's card is already fanned by its mesh's own
/// normals, and its sheet is drawn shallower to go with that.
pub(crate) const PROP_RELIEF: f32 = 1.0;

/// A creature kind's sheet of normals (the zombie's still for a kind with
/// no sheet of its own).
pub(crate) fn creature(kind: EnemyKind) -> &'static [u8] {
    match kind {
        EnemyKind::Undead => include_bytes!("../assets/creatures/undead_n.png"),
        EnemyKind::SkeletonWarrior => include_bytes!("../assets/creatures/skeleton_warrior_n.png"),
        EnemyKind::Mummy => include_bytes!("../assets/creatures/mummy_n.png"),
        EnemyKind::RoyalMummy => include_bytes!("../assets/creatures/royal_mummy_n.png"),
        EnemyKind::EmberSkeleton => include_bytes!("../assets/creatures/ember_skeleton_n.png"),
        EnemyKind::Wraith => include_bytes!("../assets/creatures/wraith_n.png"),
        EnemyKind::SkeletonKnight => include_bytes!("../assets/creatures/skeleton_knight_n.png"),
        EnemyKind::InnerDemon => include_bytes!("../assets/creatures/inner_demon_n.png"),
        EnemyKind::DemonKnight => include_bytes!("../assets/creatures/demon_knight_n.png"),
        _ => include_bytes!("../assets/zombie_n.png"),
    }
}

/// A place's props' sheet of normals, if the place has props.
pub(crate) fn props(place: &str) -> Option<&'static [u8]> {
    Some(match place {
        "tombs" => include_bytes!("../assets/props/tombs_n.png"),
        "crypt" => include_bytes!("../assets/props/crypt_n.png"),
        "catacombs" => include_bytes!("../assets/props/catacombs_n.png"),
        "haunted" => include_bytes!("../assets/props/haunted_n.png"),
        "keep" => include_bytes!("../assets/props/keep_n.png"),
        "ember" => include_bytes!("../assets/props/ember_n.png"),
        "ruins" => include_bytes!("../assets/props/ruins_n.png"),
        "dream" => include_bytes!("../assets/props/dream_n.png"),
        "critters" => include_bytes!("../assets/props/critters_n.png"),
        _ => return None,
    })
}

/// A sheet of normals decoded, as the game holds it ([`held`]).
pub(crate) fn sheet(png: &[u8]) -> Image {
    held(textures::embedded_linear(png))
}

/// A decoded sheet of normals (8-bit RGBA, as the decoder gives it) as the
/// game holds it: its x and y alone, two bytes a texel, one level, read
/// texel by texel. Half of what four bytes would take, and it is a
/// creature's sheet that weighs.
pub(crate) fn held(decoded: Image) -> Image {
    let (width, height) = (decoded.width(), decoded.height());
    let rgba = decoded.data.expect("a decoded sheet has data");
    let xy: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1]]).collect();
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        xy,
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// The tangent of a flat card from how its picture runs across it: `xyz`
/// along increasing U, and `w` such that the engine's bitangent (`w *
/// normal x tangent`) points up the picture (decreasing V), as the sheets
/// are drawn (y up, the OpenGL way). `corners` and `uvs` go round from the
/// bottom left, as a quad's do.
pub(crate) fn card_tangent(corners: [Vec3; 4], uvs: [[f32; 2]; 4]) -> Vec4 {
    let (e1, e2) = (corners[1] - corners[0], corners[3] - corners[0]);
    let (du1, dv1) = (uvs[1][0] - uvs[0][0], uvs[1][1] - uvs[0][1]);
    let (du2, dv2) = (uvs[3][0] - uvs[0][0], uvs[3][1] - uvs[0][1]);
    let det = du1 * dv2 - du2 * dv1;
    if det.abs() < 1e-12 {
        return Vec4::new(1.0, 0.0, 0.0, 1.0);
    }
    let along_u = ((e1 * dv2 - e2 * dv1) / det).normalize();
    let along_v = (e2 * du1 - e1 * du2) / det;
    let face = e1.cross(e2);
    let w = if face.cross(along_u).dot(-along_v) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    along_u.extend(w)
}

/// A card's tangent at a corner whose normal is `normal` (a card modelled
/// round by its normals turns them out toward its sides): the card's own
/// ([`card_tangent`]) laid in the plane that normal stands on, so the
/// relief is turned with the round and not sheared by it.
pub(crate) fn tangent_at(card: Vec4, normal: Vec3) -> Vec4 {
    let along = card.truncate();
    let n = normal.normalize_or(Vec3::Z);
    (along - n * n.dot(along))
        .normalize_or(along)
        .extend(card.w)
}

/// A creature's card (a `Rectangle`: in x and y, facing +z, its picture
/// upright) with the tangents its relief needs, while the relief is on.
pub(crate) fn creature_card(mesh: Mesh) -> Mesh {
    if !on() {
        return mesh;
    }
    let corners = mesh.count_vertices();
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0, 0.0, 0.0, 1.0]; corners])
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORNERS: [Vec3; 4] = [
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(1.0, 2.0, 0.0),
        Vec3::new(-1.0, 2.0, 0.0),
    ];
    const UVS: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

    fn bitangent(t: Vec4, n: Vec3) -> Vec3 {
        t.w * n.cross(t.truncate())
    }

    #[test]
    fn a_cards_tangent_follows_its_picture() {
        let t = card_tangent(CORNERS, UVS);
        assert!(t.truncate().dot(Vec3::X) > 0.99);
        assert!(bitangent(t, Vec3::Z).dot(Vec3::Y) > 0.99, "up the picture");
        // A mirrored picture turns the tangent, never the bitangent.
        let mirrored = [[1.0, 1.0], [0.0, 1.0], [0.0, 0.0], [1.0, 0.0]];
        let t = card_tangent(CORNERS, mirrored);
        assert!(t.truncate().dot(Vec3::X) < -0.99);
        assert!(bitangent(t, Vec3::Z).dot(Vec3::Y) > 0.99);
        // Lying on the floor, its top away from you (toward -z).
        let floor = [
            Vec3::new(-1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, -1.0),
            Vec3::new(-1.0, 0.0, -1.0),
        ];
        let t = card_tangent(floor, UVS);
        assert!(t.truncate().dot(Vec3::X) > 0.99);
        assert!(bitangent(t, Vec3::Y).dot(Vec3::NEG_Z) > 0.99);
    }

    #[test]
    fn a_fanned_corners_tangent_stands_square_to_its_normal() {
        let card = card_tangent(CORNERS, UVS);
        let (side, out) = std::f32::consts::FRAC_PI_4.sin_cos();
        for n in [Vec3::new(-side, 0.0, out), Vec3::new(side, 0.0, out)] {
            let t = tangent_at(card, n);
            assert!(t.truncate().dot(n).abs() < 1e-5);
            assert!(t.truncate().dot(Vec3::X) > 0.5);
            assert!(bitangent(t, n).dot(Vec3::Y) > 0.99);
        }
    }

    #[test]
    fn a_creatures_card_runs_as_its_sheet_does() {
        // The engine's rectangle: its picture upright, u to its right.
        let mesh = Mesh::from(Rectangle::new(2.0, 1.0));
        let at = |attribute| -> Vec<Vec3> {
            match mesh.attribute(attribute).expect("it has them") {
                bevy::mesh::VertexAttributeValues::Float32x3(v) => {
                    v.iter().map(|&p| Vec3::from(p)).collect()
                }
                other => panic!("{other:?}"),
            }
        };
        let uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0).expect("uvs") {
            bevy::mesh::VertexAttributeValues::Float32x2(v) => v.clone(),
            other => panic!("{other:?}"),
        };
        let (positions, normals) = (at(Mesh::ATTRIBUTE_POSITION), at(Mesh::ATTRIBUTE_NORMAL));
        for ((p, n), uv) in positions.iter().zip(&normals).zip(&uvs) {
            assert_eq!(*n, Vec3::Z);
            // u grows with x, v falls as y rises: the tangent is +x and
            // the bitangent +y, as `creature_card` says.
            assert_eq!(uv[0] > 0.5, p.x > 0.0);
            assert_eq!(uv[1] < 0.5, p.y > 0.0);
        }
    }

    #[test]
    fn every_sheet_of_normals_lies_as_its_colours_do() {
        // A creature's at half its colours' size, a prop's at its own;
        // two bytes a texel, read texel by texel.
        for kind in EnemyKind::ALL {
            let Some(colours) = crate::sheets::sheet(kind) else {
                continue;
            };
            let (c, n) = (textures::embedded(colours.png), sheet(creature(kind)));
            assert_eq!((c.width(), c.height()), (n.width() * 2, n.height() * 2));
            assert_eq!(n.texture_descriptor.format, TextureFormat::Rg8Unorm);
            assert_eq!(n.data.as_ref().expect("data").len() as u32, n.width() * n.height() * 2);
        }
        for colours in &crate::prop_sheets::SHEETS {
            let n = sheet(props(colours.place).expect("its normals"));
            let c = textures::embedded(colours.png);
            assert_eq!((c.width(), c.height()), (n.width(), n.height()), "{}", colours.place);
        }
        assert!(props("nowhere").is_none());
    }

    #[test]
    fn where_nothing_is_painted_the_normal_stands_straight_out() {
        // The first texel of every sheet is clear: (128, 128), no lean.
        let n = sheet(props("tombs").expect("its normals"));
        assert_eq!(n.data.as_ref().expect("data")[..2], [128, 128]);
    }
}
