//! What the dead leave behind: a pool of gold coins where they vanished,
//! perhaps with an item standing in it, all turning to face you and
//! catching the light until you walk over them. Number keys use items from
//! the bag (see the belt on the HUD).
//!
//! Coins are drawn here, pixel by pixel; item icons are in `assets/items`.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zrpg_core::{Command, GridPos, Item};

use crate::atmosphere::{GradedMaterial, Look};
use crate::input::{Action, Actions};
use crate::level::{GroundHeights, cell_center};
use crate::view::PlayerCamera;
use crate::{Frame, GameEvent, Run, publish};

/// The pool's size in world units (a cell is 1.0), and its picture's in
/// texels: the world's own 128 a metre, as the stages' stone and props are
/// drawn (at half that, its coins were blocks twice the size of every
/// texel round them, a crude tan blob on the floor).
const POOL_SIZE: Vec2 = Vec2::new(0.46, 0.16);
const POOL_W: u32 = 59;
const POOL_H: u32 = 20;
/// Items stand in the pool, this big and this far apart.
const ITEM_SIZE: f32 = 0.2;
const ITEM_SPACING: f32 = 0.16;
/// A soft glow, so an item catches the eye even in the dark. The coins
/// have none: they shine only where a light falls on them, as everything
/// round them does.
const ITEM_GLINT: LinearRgba = LinearRgba::rgb(0.05, 0.05, 0.05);
/// The coins' colours, darkest first (sRGB): an old, dull gold, its rim
/// and the shade between coins near the floor's dark, its face a mid
/// value, a pale glint only where its top catches the light. (Painted a
/// hot yellow at full value, the heap stood above every floor it lay on.)
const COIN_RAMP: [[u8; 3]; 5] = [
    [38, 27, 14],
    [72, 52, 24],
    [112, 82, 38],
    [146, 110, 52],
    [184, 148, 82],
];
/// Icon pixels.
pub const ICON: u32 = 12;

pub struct LootPlugin;

impl Plugin for LootPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load)
            .init_resource::<LootLooks>()
            .add_systems(
                Update,
                use_items.after(crate::auto::think).before(Frame::Command),
            )
            .add_systems(
                Update,
                (sync, turn_to_camera).chain().in_set(Frame::Present),
            );
    }
}

#[derive(Resource)]
pub struct LootAssets {
    pool_mesh: Handle<Mesh>,
    pool_texture: Handle<Image>,
    item_mesh: Handle<Mesh>,
    /// One icon per item, in `Item::ALL` order (also used by the HUD).
    pub icons: Vec<Handle<Image>>,
    /// Arrows lying about.
    arrows_icon: Handle<Image>,
}

/// A pool of gold, at a cell.
#[derive(Component)]
struct Pool(GridPos);
/// An item lying at a cell.
#[derive(Component)]
struct Lying(GridPos, Item);
/// Arrows lying at a cell.
#[derive(Component)]
struct Arrows(GridPos);

fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let pool_mesh = Mesh::from(Rectangle::new(POOL_SIZE.x, POOL_SIZE.y))
        .translated_by(Vec3::Y * POOL_SIZE.y * 0.5);
    let item_mesh =
        Mesh::from(Rectangle::new(ITEM_SIZE, ITEM_SIZE)).translated_by(Vec3::Y * ITEM_SIZE * 0.5);
    commands.insert_resource(LootAssets {
        pool_mesh: meshes.add(pool_mesh),
        pool_texture: images.add(pool_image()),
        item_mesh: meshes.add(item_mesh),
        icons: Item::ALL.iter().map(|&i| images.add(icon(i))).collect(),
        arrows_icon: images.add(crate::textures::embedded(include_bytes!(
            "../assets/items/arrows.png"
        ))),
    });
}

fn rgba_image(w: u32, h: u32, data: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// A pool of coins: a low heap of small overlapping discs, each a texel or
/// so of dark rim round a face of the coin ramp ([`COIN_RAMP`]), lighter
/// toward the heap's top (where the light from above falls) and the front
/// coins lowest, laid back to front so each lies over the ones behind it.
fn pool_image() -> Image {
    // A small fixed generator, so the heap is the same every run.
    let mut state: u32 = 0x9e37_79b9;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32
    };
    let (w, h) = (POOL_W as f32, POOL_H as f32);
    // (centre x, centre y, radius, tone shift) in texels.
    let mut coins: Vec<(f32, f32, f32, f32)> = (0..46)
        .map(|_| {
            let x = 3.0 + next() * (w - 6.0);
            // The heap's top at this x: highest in its middle.
            let across = (x - w * 0.5) / (w * 0.5);
            let top = h - 3.0 - (1.0 - across * across).max(0.0) * (h - 7.0);
            let y = top + next() * (h - 3.0 - top);
            (x, y, 2.0 + next() * 0.9, next() - 0.5)
        })
        .collect();
    coins.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut data = vec![0u8; (POOL_W * POOL_H * 4) as usize];
    for (cx, cy, r, shift) in coins {
        // Lit from above: a coin high on the heap a step lighter than one
        // at its foot.
        let height = 1.0 - cy / h;
        let face = (2.0 + height * 1.4 + shift).round().clamp(1.0, 3.0) as usize;
        for y in 0..POOL_H {
            for x in 0..POOL_W {
                // Coins lie flat: squash the disc vertically.
                let (dx, dy) = (x as f32 + 0.5 - cx, (y as f32 + 0.5 - cy) * 1.8);
                let d = (dx * dx + dy * dy).sqrt();
                if d > r {
                    continue;
                }
                let tone = if d > r - 0.9 {
                    // Its rim: darkest where it meets the floor.
                    usize::from(dy < 0.0)
                } else if dx < -0.4 && dy < -0.4 && d < r * 0.5 && face == 3 {
                    4
                } else {
                    face
                };
                let [r8, g8, b8] = COIN_RAMP[tone];
                let i = ((y * POOL_W + x) * 4) as usize;
                data[i..i + 4].copy_from_slice(&[r8, g8, b8, 255]);
            }
        }
    }
    rgba_image(POOL_W, POOL_H, data)
}

/// An item's 12 x 12 icon, from `assets/items` (made by
/// `tools/make_spell_art.py`; repaint freely at the same size).
pub fn icon(item: Item) -> Image {
    let png: &[u8] = match item {
        Item::HealthPotion => include_bytes!("../assets/items/health_potion.png"),
    };
    crate::textures::embedded(png)
}

/// Number keys use the item in that belt slot (the bot presses them too).
pub(crate) fn use_items(
    actions: Res<Actions>,
    bot: Res<crate::auto::Bot>,
    hold: crate::Hold,
    mut run: ResMut<Run>,
    mut writer: MessageWriter<GameEvent>,
    mut buf: Local<Vec<zrpg_core::Event>>,
) {
    if hold.holds_the_game() || !run.player.is_alive() {
        return;
    }
    for (slot, item) in Action::ITEMS.into_iter().zip(Item::ALL) {
        if actions.just_pressed(slot) || bot.presses(slot) {
            run.apply(Command::UseItem(item), &mut buf);
        }
    }
    publish(&mut buf, &mut writer);
}

/// The loot's material, and which look (place and stage) it was made for.
struct LootMaterials {
    pool: Handle<GradedMaterial>,
    items: Vec<Handle<GradedMaterial>>,
    arrows: Handle<GradedMaterial>,
    look: LookKey,
}

/// A floor's look, as the loot's materials go by it: its place and stage.
type LookKey = (zrpg_core::Place, Option<zrpg_core::Theme>);

fn look_key(floor: &zrpg_core::Floor) -> LookKey {
    (floor.place, floor.stage.map(|s| s.theme))
}

impl LootMaterials {
    /// Loot's materials on `floor`: graded like it, so loot sits in the
    /// same light and haze.
    fn new(
        floor: &zrpg_core::Floor,
        assets: &LootAssets,
        materials: &mut Assets<GradedMaterial>,
    ) -> Self {
        let look = Look::of(floor);
        let mut make = |texture: &Handle<Image>, glint, metallic| {
            materials.add(look.graded_actor(StandardMaterial {
                base_color_texture: Some(texture.clone()),
                alpha_mode: AlphaMode::Mask(0.5),
                emissive: glint,
                perceptual_roughness: 0.4,
                metallic,
                cull_mode: None,
                ..default()
            }))
        };
        LootMaterials {
            pool: make(&assets.pool_texture, LinearRgba::BLACK, 0.6),
            items: assets
                .icons
                .iter()
                .map(|i| make(i, ITEM_GLINT, 0.0))
                .collect(),
            arrows: make(&assets.arrows_icon, ITEM_GLINT, 0.2),
            look: look_key(floor),
        }
    }
}

/// The loot's materials for the floor shown, and those made ahead for the
/// next area's (`ahead.rs`), whose pipelines are warmed with the rest of
/// it: the first kill there shows its gold with nothing left to make.
#[derive(Resource, Default)]
pub(crate) struct LootLooks {
    shown: Option<LootMaterials>,
    ahead: Option<LootMaterials>,
}

impl LootLooks {
    /// Spawn under `parent` what loot on `floor` draws (a pool, arrows and
    /// an item), in its materials, made now for it unless they are: for
    /// warming their pipelines ahead of the step into it.
    pub(crate) fn spawn_drawn(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        floor: &zrpg_core::Floor,
        assets: &LootAssets,
        materials: &mut Assets<GradedMaterial>,
    ) {
        let key = look_key(floor);
        let made = |m: &Option<LootMaterials>| m.as_ref().is_some_and(|m| m.look == key);
        if !made(&self.shown) && !made(&self.ahead) {
            self.ahead = Some(LootMaterials::new(floor, assets, materials));
        }
        let Some(mats) = [&self.shown, &self.ahead]
            .into_iter()
            .flatten()
            .find(|m| m.look == key)
        else {
            return;
        };
        let pieces = [
            (assets.pool_mesh.clone(), mats.pool.clone()),
            (assets.item_mesh.clone(), mats.arrows.clone()),
        ];
        let items = mats
            .items
            .iter()
            .map(|m| (assets.item_mesh.clone(), m.clone()));
        for (mesh, material) in pieces.into_iter().chain(items) {
            parent.spawn((Mesh3d(mesh), MeshMaterial3d(material), NotShadowCaster));
        }
    }
}

/// Keep a pool for each pile of gold and a sprite for each item lying.
#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    run: Res<Run>,
    assets: Res<LootAssets>,
    ground: Res<GroundHeights>,
    mut materials: ResMut<Assets<GradedMaterial>>,
    pools: Query<(Entity, &Pool)>,
    lying: Query<(Entity, &Lying)>,
    bundles: Query<(Entity, &Arrows)>,
    hands: Res<crate::weapon_view::WeaponView>,
    mut looks: ResMut<LootLooks>,
) {
    let _span = crate::spans::span("loot:sync");
    // Graded like their floor: made ahead for it, or made now.
    let key = look_key(&run.floor);
    let looks = &mut *looks;
    if looks.shown.as_ref().is_none_or(|m| m.look != key) {
        looks.shown = Some(match looks.ahead.take() {
            Some(ahead) if ahead.look == key => ahead,
            _ => LootMaterials::new(&run.floor, &assets, &mut materials),
        });
    }
    let Some(mats) = looks.shown.as_ref() else {
        return;
    };

    let gold_at = |p: GridPos| run.drops.iter().any(|d| d.pos == p && d.gold > 0);
    let item_at = |p: GridPos, item: Item| {
        run.drops
            .iter()
            .any(|d| d.pos == p && d.items.count(item) > 0)
    };
    for (entity, pool) in &pools {
        if !gold_at(pool.0) {
            commands.entity(entity).despawn();
        }
    }
    for (entity, l) in &lying {
        if !item_at(l.0, l.1) {
            commands.entity(entity).despawn();
        }
    }
    let arrows_at = |p: GridPos| run.drops.iter().any(|d| d.pos == p && d.arrows > 0);
    for (entity, b) in &bundles {
        if !arrows_at(b.0) {
            commands.entity(entity).despawn();
        }
    }
    for drop in &run.drops {
        // A kill's gold shows as the blow is seen to land.
        if hands.hides_loot_at(drop.pos) {
            continue;
        }
        let at = cell_center(drop.pos);
        let floor = at + Vec3::Y * ground.at(at);
        if drop.gold > 0 && !pools.iter().any(|(_, p)| p.0 == drop.pos) {
            commands.spawn((
                Pool(drop.pos),
                Mesh3d(assets.pool_mesh.clone()),
                MeshMaterial3d(mats.pool.clone()),
                Transform::from_translation(floor),
                NotShadowCaster,
            ));
        }
        // Arrows lie to one side.
        if drop.arrows > 0 && !bundles.iter().any(|(_, b)| b.0 == drop.pos) {
            commands.spawn((
                Arrows(drop.pos),
                Mesh3d(assets.item_mesh.clone()),
                MeshMaterial3d(mats.arrows.clone()),
                Transform::from_translation(floor + Vec3::new(0.16, 0.01, -0.02)),
                NotShadowCaster,
            ));
        }
        // Items stand in a row in the pool, a little behind the coins.
        let present: Vec<Item> = drop.items.items().map(|(i, _)| i).collect();
        for (k, &item) in present.iter().enumerate() {
            if lying.iter().any(|(_, l)| l.0 == drop.pos && l.1 == item) {
                continue;
            }
            let spread = (k as f32 - (present.len() as f32 - 1.0) / 2.0) * ITEM_SPACING;
            commands.spawn((
                Lying(drop.pos, item),
                Mesh3d(assets.item_mesh.clone()),
                MeshMaterial3d(mats.items[item.index()].clone()),
                Transform::from_translation(floor + Vec3::new(spread, 0.02, -0.04)),
                NotShadowCaster,
            ));
        }
    }
}

/// Loot turns to face you, like everything else drawn flat.
#[allow(clippy::type_complexity)]
fn turn_to_camera(
    cams: Query<
        &Transform,
        (
            With<PlayerCamera>,
            Without<Pool>,
            Without<Lying>,
            Without<Arrows>,
        ),
    >,
    mut sprites: Query<&mut Transform, Or<(With<Pool>, With<Lying>, With<Arrows>)>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let (yaw, _, _) = cam.rotation.to_euler(EulerRot::YXZ);
    for mut t in &mut sprites {
        t.rotation = Quat::from_rotation_y(yaw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_coins_are_drawn_at_the_worlds_texel_size_in_a_dull_gold() {
        // 128 texels a metre, as the stone and the props round them.
        let per_metre = Vec2::new(POOL_W as f32, POOL_H as f32) / POOL_SIZE;
        assert!(
            (per_metre / 128.0 - 1.0).abs().max_element() < 0.04,
            "{per_metre}"
        );
        let img = pool_image();
        let data = img.data.as_ref().unwrap();
        let coins: Vec<Color> = data
            .chunks(4)
            .filter(|p| p[3] > 0)
            .map(|p| Color::srgb_u8(p[0], p[1], p[2]))
            .collect();
        assert!(coins.len() > 300, "{} coin texels", coins.len());
        // No coin texel is a hot yellow at full value: the brightest is a
        // pale glint well under white, and the heap's mean is a mid value
        // (linear), as the floors it lies on are lit.
        let lights: Vec<f32> = coins.iter().map(|c| c.to_linear().luminance()).collect();
        let mean = lights.iter().sum::<f32>() / lights.len() as f32;
        let most = lights.iter().copied().fold(0.0, f32::max);
        assert!(
            most < 0.35 && mean < 0.15,
            "brightest {most:.3}, mean {mean:.3}"
        );
        for c in &coins {
            let hsl = Hsla::from(*c);
            assert!(hsl.saturation < 0.6, "{c:?}");
        }
    }

    #[test]
    fn every_item_has_an_icon() {
        for item in Item::ALL {
            let img = icon(item);
            assert_eq!((img.width(), img.height()), (ICON, ICON));
            let data = img.data.as_ref().unwrap();
            let opaque = data.chunks(4).filter(|p| p[3] > 0).count();
            assert!(opaque > 20, "{item:?} icon is nearly empty");
        }
    }
}
