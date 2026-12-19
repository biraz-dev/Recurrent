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
//! The relief does not bend the light: in a light laid in steps a bent
//! normal breaks into single texels where two steps meet. A card is lit
//! on its own smooth face (a creature's is turned out toward its sides,
//! [`CREATURE_FAN`], so a torch beside it lights the side toward it and
//! leaves the other in the place's dark), and one walk over the room's
//! lamps in `depth_grade.wgsl` lays the rest on as steps of their light:
//! a form that leans to the lamps rises a step or two, one that leans
//! from them falls; a figure with its lamp behind it is a dark shape with
//! a rim of that lamp's light down the side of its outline turned to it;
//! and a prop keeps a share of what the lamps throw whatever way its card
//! faces, so it is warm by a fire and dark in the dark.
//!
//! The sheets are small indexed PNGs laid out as their colours are (a
//! creature's at a quarter of its colours' size: the cells line up all
//! the same, since a material's `uv_transform` picks the cell on both).
//! They are held as two bytes a texel (x and y; the engine rebuilds z) and
//! read blended (the colours are not: the paint keeps its own grain), so
//! the light turns smoothly across a form and the place's stepped light
//! lays its bands on it in clean lines, as on a wall. Far off, a card
//! reads a reduced level of its sheet (each texel the mean of four), as
//! its colours do: its light then falls on its broad forms and does not
//! sparkle on relief finer than the screen's pixels.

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

/// How a card takes the room's light (`depth_grade.wgsl`, `relief`): how
/// far its sheet of normals counts (1: as drawn; where it leans to the
/// room's lamps the card takes its light a step or two up, where it leans
/// from them it falls toward the dark); the share of what the room's
/// lamps throw that it keeps whatever way its card faces (`wrap`: a thing
/// of the room is warm by a fire, though its card stands edge on to it);
/// its rim (above 0: the lamps beside it draw a line of their light down
/// that side of its outline, this bright; 0: none, as for what lies flat
/// on a wall or a floor); and by how many halvings its face falls when the
/// lamps stand behind it (`shade`: a dark shape against the lit stone).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Relief {
    pub(crate) turn: f32,
    pub(crate) wrap: f32,
    pub(crate) rim: f32,
    pub(crate) shade: f32,
}

/// A creature: a card turned to the eye. It is shaded by the room, side
/// to side, and takes nothing it does not face: with its lamp behind it,
/// it is a dark shape with a rim.
pub(crate) const CREATURE_RELIEF: Relief = Relief {
    turn: 1.0,
    wrap: 0.0,
    rim: 1.0,
    shade: 1.0,
};
/// A prop that stands or hangs: a thing of the room, lit as the wall it
/// stands against is (that stone holds a flame's glow baked into it, far
/// more than the flame's own light gives a card: so a prop keeps a
/// little more than its lamps throw, held well under the level of their
/// pool by the shader; at twice, a dark table by a fire stood out salmon
/// and brighter than its wall), with a fainter rim than a figure's.
pub(crate) const PROP_RELIEF: Relief = Relief {
    turn: 1.0,
    wrap: 1.2,
    rim: 0.4,
    shade: 0.0,
};
/// A prop flat on a wall or on the floor: its relief alone (it is lit as
/// the stone it lies on, and has no side for a light to catch).
pub(crate) const FLAT_RELIEF: Relief = Relief {
    turn: 1.0,
    wrap: 0.0,
    rim: 0.0,
    shade: 0.0,
};

/// A prop's relief: one that stands modelled round (`rounded`: a card or a
/// flat, not a decal) has a rim for the light to catch.
pub(crate) fn prop_relief(rounded: bool) -> Relief {
    if rounded { PROP_RELIEF } else { FLAT_RELIEF }
}

/// How far a creature's card is turned out toward its sides (its normals,
/// in degrees at the card's two edges: the figure itself stands in the
/// middle third of its cell, so its own sides turn about 40 degrees). A flat
/// card takes a light beside it alike all over, which is nearly nothing;
/// turned, the side of the figure toward a torch takes it and the far side
/// does not.
pub(crate) const CREATURE_FAN: f32 = 67.0;

/// How many levels a sheet of normals is held at: a creature's down to
/// cells of 16 x 10 (its cells halve whole that far), a prop's to a
/// quarter (its pieces stand eight clear texels apart).
pub(crate) const CREATURE_LEVELS: u32 = 3;
pub(crate) const PROP_LEVELS: u32 = 3;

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

/// A sheet of normals decoded, as the game holds it ([`held`]), at up to
/// `levels` levels.
pub(crate) fn sheet(png: &[u8], levels: u32) -> Image {
    held(textures::embedded_linear(png), levels)
}

/// A decoded sheet of normals (8-bit RGBA, as the decoder gives it) as the
/// game holds it: its x and y alone, two bytes a texel (half of what four
/// would take, and it is a creature's sheet that weighs), read blended,
/// at up to `levels` levels, each texel of a level the mean of the
/// four it stands for (while both its sides halve whole). A mean of
/// leaning normals is shorter than they are, so the engine rebuilds it
/// nearer straight out: fine relief flattens with distance, as it should.
pub(crate) fn held(decoded: Image, levels: u32) -> Image {
    let (width, height) = (decoded.width(), decoded.height());
    let rgba = decoded.data.expect("a decoded sheet has data");
    let mut xy: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1]]).collect();
    let (mut w, mut h) = (width as usize, height as usize);
    let (mut from, mut made) = (0, 1);
    while made < levels && w % 2 == 0 && h % 2 == 0 {
        let (nw, nh) = (w / 2, h / 2);
        let start = xy.len();
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..2 {
                    let at = |dx: usize, dy: usize| {
                        u32::from(xy[from + ((y * 2 + dy) * w + x * 2 + dx) * 2 + c])
                    };
                    let mean = (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4;
                    xy.push(mean as u8);
                }
            }
        }
        (from, w, h, made) = (start, nw, nh, made + 1);
    }
    // The engine makes an image of its first level's bytes; the reduced
    // levels follow them.
    let first = (width * height * 2) as usize;
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        xy[..first].to_vec(),
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(xy);
    image.texture_descriptor.mip_level_count = made;
    // Read blended, texel to texel and level to level (the colours are
    // not: the paint keeps its grain). The light then turns smoothly
    // across a form and its steps run in clean lines, as they do on a
    // wall, and never in the blocks of the sheet's own coarser texels.
    image.sampler = ImageSampler::linear();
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
/// upright) as its relief needs it, while the relief is on: turned out
/// toward its sides ([`CREATURE_FAN`]) and with the tangents that go with
/// that.
pub(crate) fn creature_card(mesh: Mesh) -> Mesh {
    if !on() {
        return mesh;
    }
    let xs: Vec<f32> = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) => v.iter().map(|p| p[0]).collect(),
        _ => Vec::new(),
    };
    let middle = xs.iter().sum::<f32>() / xs.len().max(1) as f32;
    let (side, out) = CREATURE_FAN.to_radians().sin_cos();
    let card = Vec4::new(1.0, 0.0, 0.0, 1.0);
    let (mut normals, mut tangents) = (Vec::new(), Vec::new());
    for x in xs {
        let n = Vec3::new(if x < middle { -side } else { side }, 0.0, out);
        normals.push(n.to_array());
        tangents.push(tangent_at(card, n).to_array());
    }
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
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
    fn a_creatures_card_turns_out_toward_its_sides() {
        // Off its middle (a sheet's card stands on its feet, not on its
        // centre): its left corners lean left, its right ones right, by
        // the fan, never up or down; each tangent square to its normal.
        let mesh = Mesh::from(Rectangle::new(2.0, 1.0)).translated_by(Vec3::new(0.0, 0.3, 0.0));
        let plain = mesh.clone();
        let card = creature_card(mesh);
        if !on() {
            assert!(card.attribute(Mesh::ATTRIBUTE_TANGENT).is_none());
            return;
        }
        let xs: Vec<f32> = match plain
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .expect("positions")
        {
            bevy::mesh::VertexAttributeValues::Float32x3(v) => v.iter().map(|p| p[0]).collect(),
            other => panic!("{other:?}"),
        };
        let normals = match card.attribute(Mesh::ATTRIBUTE_NORMAL).expect("normals") {
            bevy::mesh::VertexAttributeValues::Float32x3(v) => v.clone(),
            other => panic!("{other:?}"),
        };
        let tangents = match card.attribute(Mesh::ATTRIBUTE_TANGENT).expect("tangents") {
            bevy::mesh::VertexAttributeValues::Float32x4(v) => v.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!((normals.len(), tangents.len()), (xs.len(), xs.len()));
        for ((x, n), t) in xs.iter().zip(&normals).zip(&tangents) {
            let (n, t) = (Vec3::from(*n), Vec4::from(*t));
            assert_eq!(n.x > 0.0, *x > 0.0);
            assert!((n.x.abs() - CREATURE_FAN.to_radians().sin()).abs() < 1e-5);
            assert!(n.y == 0.0 && n.z > 0.0 && (n.length() - 1.0).abs() < 1e-5);
            assert!(t.truncate().dot(n).abs() < 1e-5 && t.x > 0.0 && t.w == 1.0);
        }
    }

    #[test]
    fn only_what_stands_has_a_rim() {
        let (round, flat, creature) = (prop_relief(true), prop_relief(false), CREATURE_RELIEF);
        assert_eq!((round, flat), (PROP_RELIEF, FLAT_RELIEF));
        assert!(round.rim > 0.0 && flat.rim == 0.0);
        // A figure takes only what it faces and falls dark before its
        // lamp; a thing of the room keeps a share of the lamps' light and
        // never falls; what lies flat is lit as its stone is.
        assert!(creature.rim > round.rim && creature.wrap == 0.0 && creature.shade > 0.0);
        assert!(round.wrap > 0.0 && round.shade == 0.0);
        assert!(flat.wrap == 0.0 && flat.shade == 0.0);
    }

    #[test]
    fn every_sheet_of_normals_lies_as_its_colours_do() {
        // A creature's at a quarter of its colours' size, a prop's at its
        // own; two bytes a texel, read blended.
        for kind in EnemyKind::ALL {
            let Some(colours) = crate::sheets::sheet(kind) else {
                continue;
            };
            let c = textures::embedded(colours.png);
            let n = sheet(creature(kind), CREATURE_LEVELS);
            assert_eq!((c.width(), c.height()), (n.width() * 4, n.height() * 4));
            assert!(matches!(
                &n.sampler,
                ImageSampler::Descriptor(d)
                    if matches!(d.mag_filter, bevy::image::ImageFilterMode::Linear)
            ));
            assert_eq!(n.texture_descriptor.format, TextureFormat::Rg8Unorm);
            // Every level whole cells: 1 + 1/4 + 1/16 of the first.
            assert_eq!(n.texture_descriptor.mip_level_count, CREATURE_LEVELS);
            let first = n.width() * n.height() * 2;
            assert_eq!(n.data.as_ref().expect("data").len() as u32, first * 21 / 16);
        }
        for colours in &crate::prop_sheets::SHEETS {
            let n = sheet(props(colours.place).expect("its normals"), PROP_LEVELS);
            let c = textures::embedded(colours.png);
            assert_eq!(
                (c.width(), c.height()),
                (n.width(), n.height()),
                "{}",
                colours.place
            );
            assert_eq!(
                n.texture_descriptor.mip_level_count, PROP_LEVELS,
                "{}",
                colours.place
            );
        }
        assert!(props("nowhere").is_none());
        // The zombie's still does not halve whole: one level.
        let still = sheet(creature(EnemyKind::Zombie), CREATURE_LEVELS);
        assert_eq!(still.texture_descriptor.mip_level_count, 1);
    }

    #[test]
    fn a_reduced_level_is_the_mean_of_its_four() {
        let rgba = |x: u8, y: u8| [x, y, 255, 255];
        let data: Vec<u8> = [
            rgba(100, 200),
            rgba(102, 204),
            rgba(104, 208),
            rgba(106, 212),
        ]
        .into_iter()
        .flatten()
        .collect();
        let decoded = Image::new(
            Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        let n = held(decoded, 4);
        assert_eq!(n.texture_descriptor.mip_level_count, 2);
        assert_eq!(
            n.data.expect("data"),
            [100, 200, 102, 204, 104, 208, 106, 212, 103, 206]
        );
    }

    #[test]
    fn where_nothing_is_painted_the_normal_stands_straight_out() {
        // The first texel of every sheet is clear: (128, 128), no lean.
        let n = sheet(props("tombs").expect("its normals"), 1);
        assert_eq!(n.data.as_ref().expect("data")[..2], [128, 128]);
    }
}
