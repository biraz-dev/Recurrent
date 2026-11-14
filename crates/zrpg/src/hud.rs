//! The HUD, kept quiet: two slim columns of dark wells at the canvas's
//! edges, with colour only in the icons and gauges.
//!
//! - At the left, the body: the weapon in hand (and the key that changes
//!   it), the item belt, the level with its XP line, the gold, and Health
//!   and Chi as two slim gauges.
//! - At the top right, the abilities: the six spell slots (`spells.rs`)
//!   and the bow's (`archery.rs`), ending above the blade's rest pose.
//!
//! Where the canvas is wide enough, both sit in the extra width outside the
//! central 320 columns; where it is not, the left column ends above the
//! ground band, where creatures' feet land. Also here: the vignette, the
//! hurt flash, the floor banner, the fade between floors, the AUTO label and
//! the death screen. All of it is drawn into the canvas, so it gets the same
//! chunky pixels as the world. The weapon in hand is `weapon_view.rs`.

use bevy::prelude::*;
use zrpg_core::Event;

use crate::auto::AutoMode;
use crate::screen::Canvas;
use crate::view::{PlayerCamera, ScreenFade};
use crate::{Frame, Run, textures};

/// Canvas pixels between the columns and the canvas's edges.
const EDGE: f32 = 4.0;
/// A slot well: a 16 px icon in a 1 px rim.
pub(crate) const WELL_SIZE: f32 = 18.0;
/// Room for a key's letter beside an ability's well.
const KEY_WIDTH: f32 = 4.0;
/// The key that changes weapons (`Action::Swap`), beside the weapon's well.
const SWAP_KEY: &str = "T";
/// The slim gauges' fill, (wide, tall), and the gap between them.
const GAUGE: (f32, f32) = (4.0, 40.0);
const GAUGE_GAP: f32 = 2.0;

// The frame material, our own: a dark, slightly warm well cut into the view,
// shadowed along its top and left, with a faint bronze catch of the light
// along its bottom and right.
pub(crate) const WELL: Color = Color::srgba(0.075, 0.062, 0.05, 0.82);
const RIM_SHADE: Color = Color::srgba(0.01, 0.008, 0.006, 0.8);
const RIM_CATCH: Color = Color::srgba(0.37, 0.3, 0.21, 0.55);
/// Text: small and muted, with a dark shadow so it reads over bright stone.
pub(crate) const INK: Color = Color::srgb(0.6, 0.56, 0.5);
/// Icons, a touch dimmer than painted (no near-whites in the interface),
/// and dimmer still when they can't be used.
pub(crate) const ICON_TINT: Color = Color::srgb(0.8, 0.78, 0.74);
pub(crate) const ICON_SPENT: Color = Color::srgb(0.34, 0.33, 0.36);
/// The colours of the gauges.
const HEALTH_COLOR: Color = Color::srgb(0.7, 0.15, 0.13);
/// Chi (the core's Energy): jade, so it never reads as gold.
const ENERGY_COLOR: Color = Color::srgb(0.27, 0.66, 0.5);
const XP_COLOR: Color = Color::srgb(0.4, 0.6, 0.82);
/// Out of Chi: the empty gauge flushes dull red and the jade pales.
const EXHAUSTED_TRACK: Color = Color::srgba(0.45, 0.1, 0.07, 0.9);
const EXHAUSTED_FILL: Color = Color::srgb(0.58, 0.8, 0.7);
/// A level-up blinks the level warm.
const LEVEL_FLASH: Color = Color::srgb(0.92, 0.8, 0.52);
/// How long a level-up flashes on the level label.
const LEVEL_FLASH_SECS: f32 = 1.2;
const HURT_FLASH_SECS: f32 = 0.3;
const EXHAUSTED_FLASH_SECS: f32 = 0.3;
/// How long the "FLOOR N" banner stays up after descending.
const BANNER_SECS: f32 = 1.6;
/// How dark the screen's corners are, by torchlight and in the sun.
const VIGNETTE_DARK: f32 = 0.75;
const VIGNETTE_SUNLIT: f32 = 0.45;
/// The vignette's colour: the place's shade tint at this (linear) value,
/// about 5% in sRGB.
const VIGNETTE_SHADE: f32 = 0.004;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudFx>()
            .add_systems(PostStartup, spawn_hud)
            .add_systems(
                Update,
                (
                    react_to_events,
                    update_hud,
                    update_transition,
                    update_auto_label,
                    update_belt,
                    update_weapon,
                    shade_the_corners,
                    place_columns,
                )
                    .chain()
                    .in_set(Frame::Present),
            );
    }
}

#[derive(Resource, Default)]
struct HudFx {
    hurt: f32,
    exhausted: f32,
    banner: f32,
    level_flash: f32,
}

/// The left column: the body.
#[derive(Component)]
struct BodyColumn;
/// The top-right column's places for the spell slots and the bow's.
#[derive(Component)]
pub(crate) struct SpellWells;
#[derive(Component)]
pub(crate) struct BowWell;
#[derive(Component)]
struct HealthFill;
#[derive(Component)]
struct EnergyFill;
/// Chi's well, which flushes when you run out.
#[derive(Component)]
struct EnergyTrack;
#[derive(Component)]
struct XpFill;
#[derive(Component)]
struct LevelLabel;
#[derive(Component)]
struct GoldLabel;
/// The weapon in hand's icon.
#[derive(Component)]
struct WeaponIcon;
/// The icons of the weapons the right hand can hold, by
/// `weapon_view::index_of`.
#[derive(Resource)]
struct WeaponIcons(Vec<Handle<Image>>);
/// A belt slot, for the item at this index of `Item::ALL`.
#[derive(Component)]
struct ItemSlot(usize);
#[derive(Component)]
struct ItemCount(usize);
#[derive(Component)]
struct Vignette;
#[derive(Component)]
struct HurtFlash;
#[derive(Component)]
struct DeathScreen;
#[derive(Component)]
struct FadeOverlay;
#[derive(Component)]
struct FloorBanner;
#[derive(Component)]
struct AutoLabel;

/// A slot well for a square icon: its rim and its dark floor. Children sit
/// inside the rim; place them absolutely to overlap the icon.
pub(crate) fn well() -> (Node, BorderColor, BackgroundColor) {
    (
        Node {
            width: px(WELL_SIZE),
            height: px(WELL_SIZE),
            border: UiRect::all(px(1)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        rim(),
        BackgroundColor(WELL),
    )
}

/// The frame material's rim: shade above and left, a catch of light below
/// and right, so a well reads as cut in.
pub(crate) fn rim() -> BorderColor {
    BorderColor {
        top: RIM_SHADE,
        left: RIM_SHADE,
        bottom: RIM_CATCH,
        right: RIM_CATCH,
    }
}

/// Small, muted text with a dark drop shadow.
pub(crate) fn tiny(text: impl Into<String>, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(6.0),
            ..default()
        },
        TextColor(color),
        shadow(),
    )
}

/// A key's letter in a well's top-left corner (for icons smaller than the
/// well, which leave the corner free).
pub(crate) fn key_letter(key: &str) -> impl Bundle {
    (
        tiny(key, INK),
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(-1),
            ..default()
        },
    )
}

/// A row of the ability column: the key's letter (spawned first, with
/// [`key_beside`]), then its well, so the letter never sits on the icon.
pub(crate) fn key_row() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(1),
        ..default()
    }
}

/// A key's letter, beside its well.
pub(crate) fn key_beside(key: &str) -> impl Bundle {
    (
        tiny(key, INK),
        TextLayout::justify(Justify::Right),
        Node {
            width: px(KEY_WIDTH),
            ..default()
        },
    )
}

/// A count in a well's bottom-right corner.
pub(crate) fn corner_count(marker: impl Component) -> impl Bundle {
    (
        marker,
        tiny("", INK),
        Node {
            position_type: PositionType::Absolute,
            right: px(0),
            bottom: px(-2),
            ..default()
        },
    )
}

/// The shade over a well's icon that shrinks as its cooldown runs out.
pub(crate) fn cooldown_shade(marker: impl Component) -> impl Bundle {
    (
        marker,
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            bottom: px(0),
            height: px(0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
    )
}

pub(crate) fn spawn_hud(
    mut commands: Commands,
    cams: Query<Entity, With<PlayerCamera>>,
    loot: Res<crate::loot::LootAssets>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let vignette = images.add(vignette_image());
    let coin = images.add(coin_image());
    let weapons: Vec<Handle<Image>> = [zrpg_core::Gear::Sword, zrpg_core::Gear::Scepter]
        .into_iter()
        .map(|g| images.add(textures::embedded(crate::equipment::gear_png(g))))
        .collect();
    let in_hand = weapons[0].clone();
    commands.insert_resource(WeaponIcons(weapons));

    let full = || Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        ..default()
    };

    commands
        .spawn((full(), UiTargetCamera(cam)))
        .with_children(|root| {
            // Darkened corners draw the eye down the corridor; the HUD sits
            // on top, the weapon beneath. Stretched over the canvas, so the
            // falloff follows its shape. ZRPG_VIGNETTE=0 hides them, to
            // measure the light alone.
            let shown = if std::env::var("ZRPG_VIGNETTE").is_ok_and(|v| v == "0") {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            root.spawn((
                Vignette,
                // Stretched, not fitted: a wide canvas keeps its corners dark.
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(vignette)
                },
                full(),
                GlobalZIndex(-1),
                shown,
            ));
            // Beneath the columns, so a blow never hides them.
            root.spawn((HurtFlash, full(), BackgroundColor(Color::NONE)));

            // The body, bottom up: the gauges stay put while the belt above
            // them fills and empties.
            root.spawn((
                BodyColumn,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(EDGE),
                    bottom: px(EDGE),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexStart,
                    row_gap: px(3),
                    ..default()
                },
            ))
            .with_children(|body| {
                // The weapon in hand, with the key that changes it.
                body.spawn(key_row()).with_children(|row| {
                    row.spawn(well()).with_children(|cell| {
                        cell.spawn((WeaponIcon, ImageNode::new(in_hand).with_color(ICON_TINT)));
                    });
                    row.spawn(key_beside(SWAP_KEY));
                });
                // The item belt: one well per item carried, keyed from 1.
                body.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(1),
                    ..default()
                })
                .with_children(|belt| {
                    for (slot, icon) in loot.icons.iter().enumerate() {
                        let (mut node, edge, floor) = well();
                        node.display = Display::None;
                        belt.spawn((ItemSlot(slot), node, edge, floor))
                            .with_children(|cell| {
                                // Item icons are smaller: centred in the well.
                                let size = px(crate::loot::ICON);
                                cell.spawn((
                                    ImageNode::new(icon.clone()).with_color(ICON_TINT),
                                    Node {
                                        width: size,
                                        height: size,
                                        ..default()
                                    },
                                ));
                                cell.spawn(key_letter(&format!("{}", slot + 1)));
                                cell.spawn(corner_count(ItemCount(slot)));
                            });
                    }
                });
                // The level, with XP as a thin line beneath it.
                body.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(1),
                    ..default()
                })
                .with_children(|level| {
                    level.spawn((LevelLabel, tiny("LV 1", INK)));
                    level
                        .spawn((
                            Node {
                                width: px(WELL_SIZE),
                                height: px(1),
                                ..default()
                            },
                            BackgroundColor(RIM_SHADE),
                        ))
                        .with_children(|line| {
                            line.spawn((
                                XpFill,
                                Node {
                                    width: percent(0),
                                    height: percent(100),
                                    ..default()
                                },
                                BackgroundColor(XP_COLOR),
                            ));
                        });
                });
                // The gold: a coin and a count.
                body.spawn(Node {
                    column_gap: px(2),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|gold| {
                    gold.spawn((
                        ImageNode::new(coin),
                        Node {
                            width: px(5),
                            height: px(5),
                            ..default()
                        },
                    ));
                    gold.spawn((GoldLabel, tiny("0", INK)));
                });
                // Health and Chi, side by side.
                body.spawn(Node {
                    column_gap: px(GAUGE_GAP),
                    ..default()
                })
                .with_children(|gauges| {
                    gauge(gauges, HealthFill, (), HEALTH_COLOR);
                    gauge(gauges, EnergyFill, EnergyTrack, ENERGY_COLOR);
                });
            });

            // The abilities, top down: the spells, then the bow.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                right: px(EDGE),
                top: px(EDGE),
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
                ..default()
            })
            .with_children(|abilities| {
                abilities.spawn((
                    SpellWells,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(1),
                        ..default()
                    },
                ));
                abilities.spawn((
                    BowWell,
                    Node {
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                ));
            });

            // Small, at the top centre: who is playing, how to take over, and
            // where the keys are.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                top: px(EDGE - 1.0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    AutoLabel,
                    tiny("AUTO: ANY KEY TO PLAY, H FOR KEYS", INK),
                    Visibility::Hidden,
                ));
            });
            root.spawn((FadeOverlay, full(), BackgroundColor(Color::NONE)));
            root.spawn(Node {
                justify_content: JustifyContent::Center,
                top: px(40),
                ..full()
            })
            .with_children(|row| {
                row.spawn((
                    FloorBanner,
                    Text::new(""),
                    TextLayout::justify(Justify::Center),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    shadow(),
                ));
            });

            root.spawn((
                DeathScreen,
                Node {
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    row_gap: px(6),
                    ..full()
                },
                BackgroundColor(Color::srgba(0.25, 0.0, 0.0, 0.6)),
                Visibility::Hidden,
            ))
            .with_children(|screen| {
                screen.spawn((
                    Text::new("YOU DIED"),
                    TextFont {
                        font_size: FontSize::Px(24.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.9, 0.15, 0.1)),
                ));
                screen.spawn((
                    Text::new("Attack to rise again"),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.8, 0.75, 0.7)),
                ));
            });
        });
}

/// Black, clear in the middle and deepening towards the corners: an oval
/// falloff, eased so the centre of the view is untouched.
fn vignette_image() -> Image {
    let (w, h) = (crate::screen::WIDTH, crate::screen::HEIGHT);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
            let d = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
            let k = ((d - 0.3) / 0.7).clamp(0.0, 1.0);
            let alpha = k * k * (3.0 - 2.0 * k);
            // White: the place's shade colour tints it (`shade_the_corners`).
            data.extend_from_slice(&[255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    rgba_image(w, h, data)
}

/// A gold coin, five pixels across, lit from the upper left.
fn coin_image() -> Image {
    const ROWS: [&str; 5] = [".ggg.", "gllgd", "glggd", "gggdd", ".ddd."];
    let data = ROWS
        .iter()
        .flat_map(|row| row.chars())
        .flat_map(|c| match c {
            'l' => [230, 196, 104, 255],
            'g' => [200, 150, 52, 255],
            'd' => [128, 86, 28, 255],
            _ => [0, 0, 0, 0],
        })
        .collect();
    rgba_image(5, 5, data)
}

fn rgba_image(w: u32, h: u32, data: Vec<u8>) -> Image {
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

/// The corners deepen in the dark, toward the colour of this place's dark.
fn shade_the_corners(run: Res<Run>, mut vignette: Query<&mut ImageNode, With<Vignette>>) {
    let look = crate::atmosphere::Look::of(&run.floor);
    let dark = if run.floor.place == zrpg_core::Place::Ruins {
        VIGNETTE_SUNLIT
    } else {
        VIGNETTE_DARK
    };
    // Not black: the colour of this place's dark, very deep.
    let shade = look.shade_tint().to_linear() * VIGNETTE_SHADE;
    let c = Color::LinearRgba(shade.with_alpha(dark));
    for mut image in &mut vignette {
        if image.color != c {
            image.color = c;
        }
    }
}

/// A dark drop shadow, so small labels read over bright stone and sky.
fn shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::new(1.0, 1.0),
        color: Color::srgba(0.0, 0.0, 0.0, 0.85),
    }
}

/// A slim upright gauge: a well whose coloured fill rises from the bottom
/// as the stat does.
fn gauge(
    parent: &mut ChildSpawnerCommands,
    fill: impl Component,
    track: impl Bundle,
    color: Color,
) {
    parent
        .spawn((
            track,
            Node {
                width: px(GAUGE.0 + 2.0),
                height: px(GAUGE.1 + 2.0),
                border: UiRect::all(px(1)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                ..default()
            },
            rim(),
            BackgroundColor(WELL),
        ))
        .with_children(|track| {
            track.spawn((
                fill,
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(color),
            ));
        });
}

/// Where the body column ends: near the canvas's bottom where it sits in
/// the extra width outside the central 320 columns, else above the ground
/// band.
fn body_bottom(canvas: &Canvas) -> f32 {
    let outside = canvas.margin() >= EDGE + WELL_SIZE + 2.0;
    if outside {
        EDGE
    } else {
        canvas.height as f32 - canvas.ground_band() + 2.0
    }
}

fn place_columns(canvas: Res<Canvas>, mut body: Query<&mut Node, With<BodyColumn>>) {
    let bottom = px(body_bottom(&canvas));
    for mut node in &mut body {
        if node.bottom != bottom {
            node.bottom = bottom;
        }
    }
}

/// Show the belt slots for items carried, with their counts.
fn update_belt(
    run: Res<Run>,
    mut slots: Query<(&ItemSlot, &mut Node)>,
    mut counts: Query<(&ItemCount, &mut Text)>,
) {
    let bag = &run.player.bag;
    for (slot, mut node) in &mut slots {
        let n = bag.count(zrpg_core::Item::ALL[slot.0]);
        let display = if n > 0 { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (c, mut text) in &mut counts {
        let n = bag.count(zrpg_core::Item::ALL[c.0]);
        let label = if n > 1 { n.to_string() } else { String::new() };
        if text.0 != label {
            text.0 = label;
        }
    }
}

/// The weapon in hand's icon (it changes as the core does, the view's a
/// moment later, out of sight).
fn update_weapon(
    run: Res<Run>,
    icons: Option<Res<WeaponIcons>>,
    mut icon: Query<&mut ImageNode, With<WeaponIcon>>,
) {
    let Some(icons) = icons else {
        return;
    };
    let want = &icons.0[crate::weapon_view::index_of(run.player.weapon())];
    for mut image in &mut icon {
        if image.image != *want {
            image.image = want.clone();
        }
    }
}

fn react_to_events(shown: Res<crate::weapon_view::Shown>, mut fx: ResMut<HudFx>) {
    for event in shown.iter() {
        match event {
            Event::EnemyStruck { damage, .. } if *damage > 0 => fx.hurt = HURT_FLASH_SECS,
            Event::Exhausted => fx.exhausted = EXHAUSTED_FLASH_SECS,
            Event::Descended { .. } => fx.banner = BANNER_SECS,
            Event::LeveledUp { .. } => fx.level_flash = LEVEL_FLASH_SECS,
            _ => {}
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_hud(
    time: Res<Time>,
    run: Res<Run>,
    auto: Res<AutoMode>,
    mut fx: ResMut<HudFx>,
    mut xp: Query<&mut Node, (With<XpFill>, Without<HealthFill>, Without<EnergyFill>)>,
    mut level: Query<(&mut Text, &mut TextColor), (With<LevelLabel>, Without<GoldLabel>)>,
    mut gold: Query<&mut Text, (With<GoldLabel>, Without<LevelLabel>)>,
    mut health: Query<&mut Node, (With<HealthFill>, Without<EnergyFill>, Without<XpFill>)>,
    mut energy: Query<
        (&mut Node, &mut BackgroundColor),
        (
            With<EnergyFill>,
            Without<EnergyTrack>,
            Without<HurtFlash>,
            Without<XpFill>,
        ),
    >,
    mut track: Query<
        &mut BackgroundColor,
        (With<EnergyTrack>, Without<EnergyFill>, Without<HurtFlash>),
    >,
    mut flash: Query<
        &mut BackgroundColor,
        (With<HurtFlash>, Without<EnergyFill>, Without<EnergyTrack>),
    >,
    mut death: Query<&mut Visibility, With<DeathScreen>>,
) {
    let dt = time.delta_secs();
    fx.hurt = (fx.hurt - dt).max(0.0);
    fx.exhausted = (fx.exhausted - dt).max(0.0);
    fx.level_flash = (fx.level_flash - dt).max(0.0);
    let p = &run.player;
    for mut n in &mut xp {
        let needed = p.xp_needed();
        let share = if needed == 0 {
            1.0
        } else {
            p.xp as f32 / needed as f32
        };
        let width = percent(100.0 * share.min(1.0));
        if n.width != width {
            n.width = width;
        }
    }
    for mut text in &mut gold {
        let label = p.gold.to_string();
        if text.0 != label {
            text.0 = label;
        }
    }
    for (mut text, mut color) in &mut level {
        // In auto mode, level-ups wait for you: show how many.
        let label = match run.pending.len() {
            n if n > 0 && auto.0 => format!("LV {} +{n}", p.level),
            _ => format!("LV {}", p.level),
        };
        if text.0 != label {
            text.0 = label;
        }
        let flash = fx.level_flash / LEVEL_FLASH_SECS;
        color.0 = INK.mix(&LEVEL_FLASH, (flash * 12.0).sin().abs() * flash);
    }
    let alive = p.is_alive();

    for mut n in &mut health {
        let height = percent(100.0 * p.hp.max(0) as f32 / p.max_hp as f32);
        if n.height != height {
            n.height = height;
        }
    }
    let spent = fx.exhausted / EXHAUSTED_FLASH_SECS;
    for (mut n, mut c) in &mut energy {
        let height = percent(100.0 * p.energy / p.max_energy);
        if n.height != height {
            n.height = height;
        }
        c.0 = ENERGY_COLOR.mix(&EXHAUSTED_FILL, spent);
    }
    for mut c in &mut track {
        c.0 = WELL.mix(&EXHAUSTED_TRACK, spent);
    }
    for mut c in &mut flash {
        c.0 = Color::srgba(0.8, 0.0, 0.0, 0.45 * fx.hurt / HURT_FLASH_SECS);
    }
    for mut v in &mut death {
        *v = if alive {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}

fn update_transition(
    time: Res<Time>,
    run: Res<Run>,
    fade: Res<ScreenFade>,
    mut fx: ResMut<HudFx>,
    mut overlay: Query<&mut BackgroundColor, With<FadeOverlay>>,
    mut banner: Query<(&mut Text, &mut TextColor, &mut TextShadow), With<FloorBanner>>,
) {
    fx.banner = (fx.banner - time.delta_secs()).max(0.0);
    for mut c in &mut overlay {
        c.0 = Color::srgba(0.0, 0.0, 0.0, fade.0);
    }
    // Hold, then fade out over the last half second.
    let alpha = (fx.banner / 0.5).min(1.0);
    for (mut text, mut color, mut shade) in &mut banner {
        // A new stage is announced by name.
        let label = match run.floor.stage {
            Some(stage) if stage.first_floor => {
                format!("FLOOR {}\n{}", run.depth, stage.theme.name())
            }
            _ => format!("FLOOR {}", run.depth),
        };
        if text.0 != label {
            text.0 = label;
        }
        color.0 = Color::srgba(0.86, 0.8, 0.7, alpha);
        // Its shadow fades with it.
        shade.color = shadow().color.with_alpha(0.85 * alpha);
    }
}

fn update_auto_label(
    time: Res<Time>,
    auto: Res<AutoMode>,
    mut label: Query<(&mut Visibility, &mut TextColor), With<AutoLabel>>,
) {
    for (mut v, mut color) in &mut label {
        let want = if auto.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
        let pulse = 0.65 + 0.35 * (time.elapsed_secs() * 3.0).sin().abs();
        color.0 = INK.with_alpha(pulse);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon_view::{WEAPONS, rest_top_at_right};

    /// The ability column: six spells and the bow, with their gaps.
    fn ability_column_bottom() -> f32 {
        let spells = zrpg_core::Spell::ALL.len() as f32;
        EDGE + spells * WELL_SIZE + (spells - 1.0) + 3.0 + WELL_SIZE
    }

    #[test]
    fn the_ability_column_ends_above_the_blade() {
        // Within the column's own width at the right edge, on the first
        // canvas (the tightest: a wider one moves the blade no closer).
        let width = (EDGE + WELL_SIZE + 1.0 + KEY_WIDTH) as i32;
        let bottom = ability_column_bottom();
        for weapon in &WEAPONS {
            let top = rest_top_at_right(weapon, width).unwrap_or(crate::screen::HEIGHT as i32);
            assert!(
                bottom + 4.0 < top as f32,
                "{}: column to {bottom}, weapon from {top}",
                weapon.name
            );
        }
        // And short of the ground band on the shortest common canvas.
        let short = Canvas::for_window(1920, 1080);
        assert!(bottom < short.ground_band());
    }

    #[test]
    fn the_body_column_keeps_out_of_the_ground_band() {
        // Gauges, gold, level and XP, the belt with its one item, and the
        // weapon in hand.
        let tall = WELL_SIZE + 3.0 + WELL_SIZE + 3.0 + 9.0 + 3.0 + 7.0 + 3.0 + GAUGE.1 + 2.0;
        for (w, h) in [
            (960, 720),
            (1280, 720),
            (1920, 1080),
            (2400, 1080),
            (1366, 768),
        ] {
            let canvas = Canvas::for_window(w, h);
            let bottom = canvas.height as f32 - body_bottom(&canvas);
            let outside = canvas.margin() >= EDGE + WELL_SIZE + 2.0;
            assert!(
                outside || bottom <= canvas.ground_band(),
                "{w}x{h}: ends at {bottom}"
            );
            assert!(bottom - tall > 0.0, "{w}x{h}: no room");
        }
    }
}
