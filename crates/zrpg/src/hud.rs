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
//! ground band, where creatures' feet land. The counts, the keys' letters
//! and the AUTO label sit on small plates of the same frame material as the
//! wells, so they read over sunlit stone and sky. Each row of the columns
//! makes way for the weapon: while a swing (or the bow) passes over it, it
//! fades, so the weapon is seen in front of it, not cut by it; the vitals
//! (Health and Chi) stay whole over the gauntlets, whose left arm sweeps
//! through the column on every left jab and heavy. Also here:
//! the vignette, the hurt flash, the place's name as you come into it, the
//! dithered fade through an arch,
//! the AUTO label and the death screen. All of it is drawn into the canvas,
//! so it gets the same chunky pixels as the world. The weapon in hand is
//! `weapon_view.rs`; the keys the hints name come from the bindings
//! (`controls.rs`), the pad's while a pad is in use.

use bevy::prelude::*;
use zrpg_core::Event;

use crate::auto::AutoMode;
use crate::controls::{KeyHint, KeyPlace};
use crate::input::{Action, Actions};
use crate::screen::Canvas;
use crate::view::{PlayerCamera, ScreenFade};
use crate::{Frame, Run, textures};

/// Canvas pixels between the columns and the canvas's edges.
const EDGE: f32 = 4.0;
/// A slot well: a 16 px icon in a 1 px rim.
pub(crate) const WELL_SIZE: f32 = 18.0;
/// Room for a key's letter beside an ability's well.
const KEY_WIDTH: f32 = 4.0;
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
/// The place's name, come into it through an arch: it rises as the field
/// clears (over the crossing's dither in), holds, then fades.
const BANNER_HOLD: f32 = 1.5;
const BANNER_FADE: f32 = 0.5;
/// How faint a row of the columns gets while the weapon passes over it (at
/// once, on the first frame it is there, as if hidden by it), and how long
/// it takes to come back after.
const MADE_WAY: f32 = 0.3;
const COME_BACK_SECS: f32 = 0.15;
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
            )
            // After every colour of the frame is set, and where the hands
            // are known.
            .add_systems(PostUpdate, make_way);
        // ZRPG_HUD=0 clears the picture for captures.
        if std::env::var("ZRPG_HUD").is_ok_and(|v| v == "0") {
            app.add_systems(
                PostUpdate,
                clear_the_picture
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
        }
    }
}

#[derive(Resource, Default)]
struct HudFx {
    hurt: f32,
    exhausted: f32,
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

/// With `ZRPG_HUD=0`, hide every interface layer and the weapon in hand,
/// each frame, so a capture shows the place alone. The vignette stays: it
/// is part of the picture, and so are a crossing's dissolve and the place
/// seen through an arch (`screen::Portal`). (The floor fade goes, so a
/// capture taken as a floor arrives is not black.)
#[allow(clippy::type_complexity)]
fn clear_the_picture(
    roots: Query<
        (Entity, Option<&Children>),
        (
            With<UiTargetCamera>,
            Without<crate::screen::DissolveLayer>,
            Without<crate::screen::PortalLayer>,
        ),
    >,
    vignettes: Query<(), With<Vignette>>,
    mut shown: Query<&mut Visibility>,
) {
    for (root, children) in &roots {
        let layers: Vec<Entity> = match children {
            // The HUD's own root holds the vignette: hide its other layers.
            Some(c) if c.iter().any(|e| vignettes.contains(e)) => {
                c.iter().filter(|e| !vignettes.contains(*e)).collect()
            }
            _ => vec![root],
        };
        for layer in layers {
            if let Ok(mut v) = shown.get_mut(layer)
                && *v != Visibility::Hidden
            {
                *v = Visibility::Hidden;
            }
        }
    }
}
#[derive(Component)]
struct HurtFlash;
#[derive(Component)]
struct DeathScreen;
#[derive(Component)]
struct FadeOverlay;
#[derive(Component)]
struct FloorBanner;
/// The AUTO label, and the plate it sits on.
#[derive(Component)]
struct AutoLabel;
#[derive(Component)]
struct AutoPlate;

/// A row of the HUD's columns that makes way for the weapon: while the
/// weapon (or the bow) passes over it, it fades to [`MADE_WAY`], so the
/// weapon is seen in front of it, and comes back as the weapon goes.
#[derive(Component)]
pub(crate) struct MakesWay {
    shown: f32,
    /// Whether its pieces' colours have been noted ([`Unfaded`]).
    noted: bool,
    /// The vitals (Health and Chi): they stay whole over the gauntlets,
    /// whose left arm runs through the body column on every left jab and
    /// every heavy, so making way would keep them faint through a fight.
    vital: bool,
}

impl Default for MakesWay {
    fn default() -> Self {
        MakesWay {
            shown: 1.0,
            noted: false,
            vital: false,
        }
    }
}

impl MakesWay {
    fn vital() -> Self {
        MakesWay {
            vital: true,
            ..default()
        }
    }
}

/// A piece whose colour another system sets afresh every frame: it fades
/// from that, not from the colour it was spawned with.
#[derive(Component)]
struct Repainted;

/// A piece's colours unfaded.
#[derive(Component, Clone, Copy)]
struct Unfaded {
    background: Option<Color>,
    border: Option<BorderColor>,
    text: Option<Color>,
    shadow: Option<Color>,
}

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
/// It makes way for the weapon.
pub(crate) fn key_row() -> (Node, MakesWay) {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(1),
            ..default()
        },
        MakesWay::default(),
    )
}

/// A [`key_row`] of the ability column: its well stays at the edge however
/// wide the button's name beside it.
pub(crate) fn ability_row() -> (Node, MakesWay) {
    let (mut node, makes_way) = key_row();
    node.justify_content = JustifyContent::End;
    (node, makes_way)
}

/// A small plate of the frame material behind a count or a label, so it
/// reads over sunlit stone and sky as the wells' contents do.
pub(crate) fn plate() -> (Node, BorderColor, BackgroundColor) {
    (
        Node {
            padding: UiRect::new(px(2), px(1), px(1), px(0)),
            border: UiRect::all(px(1)),
            ..default()
        },
        rim(),
        BackgroundColor(WELL),
    )
}

/// A key's letter, beside its well, on a small tab of the frame material,
/// so it reads over sunlit stone as the wells' contents do.
pub(crate) fn key_beside(key: &str) -> impl Bundle {
    (
        tiny(key, INK),
        TextLayout::justify(Justify::Center).with_no_wrap(),
        Node {
            // As wide as its name, however long: never under the well.
            flex_shrink: 0.0,
            min_width: px(KEY_WIDTH),
            padding: UiRect::left(px(1)),
            ..default()
        },
        BackgroundColor(WELL),
    )
}

/// Where a [`key_beside`] goes, as a child of its well rather than the next
/// in its row.
fn beside_the_well() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(WELL_SIZE),
        height: percent(100),
        align_items: AlignItems::Center,
        ..default()
    }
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
    let tiles: [Handle<Image>; 17] = std::array::from_fn(|k| images.add(fade_tile(k)));
    let clear = tiles[0].clone();
    commands.insert_resource(FadeTiles(tiles));
    let coin = images.add(coin_image());
    let weapons: Vec<Handle<Image>> = crate::weapon_view::WEAPONS
        .iter()
        .map(|w| images.add(textures::embedded(crate::equipment::gear_png(w.gear))))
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
            // on top, the weapon beneath, the gauntlets' light (runes,
            // lightning, sparks) over them (`weapon_view.rs`). Stretched over
            // the canvas, so the falloff follows its shape. ZRPG_VIGNETTE=0
            // hides them, to measure the light alone.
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
                GlobalZIndex(-2),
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
                    row.spawn((KeyHint(Action::Swap), key_beside("")));
                });
                // The item belt: one well per item carried, keyed from 1.
                body.spawn((
                    MakesWay::default(),
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(1),
                        ..default()
                    },
                ))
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
                                let hint = || KeyHint(Action::ITEMS[slot]);
                                cell.spawn((hint(), KeyPlace::Corner, key_letter("")));
                                cell.spawn(beside_the_well()).with_children(|side| {
                                    side.spawn((hint(), KeyPlace::Beside, key_beside("")));
                                });
                                cell.spawn(corner_count(ItemCount(slot)));
                            });
                    }
                });
                // The level, with XP as a thin line beneath it, on a plate.
                let (mut node, edge, floor) = plate();
                node.flex_direction = FlexDirection::Column;
                node.row_gap = px(1);
                node.padding.bottom = px(1);
                body.spawn((MakesWay::default(), node, edge, floor))
                    .with_children(|level| {
                        level.spawn((LevelLabel, Repainted, tiny("LV 1", INK)));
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
                // The gold: a coin and a count, on a plate.
                let (mut node, edge, floor) = plate();
                node.column_gap = px(2);
                node.align_items = AlignItems::Center;
                body.spawn((MakesWay::default(), node, edge, floor))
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
                // Health and Chi, side by side, kept whole over the
                // gauntlets.
                body.spawn((
                    MakesWay::vital(),
                    Node {
                        column_gap: px(GAUGE_GAP),
                        ..default()
                    },
                ))
                .with_children(|gauges| {
                    gauge(gauges, HealthFill, (), HEALTH_COLOR);
                    gauge(
                        gauges,
                        (EnergyFill, Repainted),
                        (EnergyTrack, Repainted),
                        ENERGY_COLOR,
                    );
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

            // Small, at the top centre, on a plate: who is playing, how to
            // take over, and where the keys are.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                top: px(EDGE - 1.0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn((AutoPlate, MakesWay::default(), plate(), Visibility::Hidden))
                    .with_children(|plate| {
                        plate.spawn((AutoLabel, Repainted, tiny(auto_text(false), INK)));
                    });
            });
            // The dither between areas, on the canvas's own pixels: tile 0
            // (clear) from the start, so the tiled drawing is ready before
            // the first crossing.
            root.spawn((
                FadeOverlay,
                full(),
                BackgroundColor(Color::NONE),
                ImageNode {
                    image_mode: NodeImageMode::Tiled {
                        tile_x: true,
                        tile_y: true,
                        stretch_value: 1.0,
                    },
                    ..ImageNode::new(clear)
                },
            ));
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
/// The 4 x 4 tiles of the dither between areas: tile `k` is white where
/// the ordered matrix has taken `k` of its 16 texels, clear elsewhere.
#[derive(Resource)]
struct FadeTiles([Handle<Image>; 17]);

fn fade_tile(k: usize) -> Image {
    let mut data = Vec::with_capacity(64);
    for row in crate::textures::BAYER {
        for b in row {
            let a = if (b as usize) < k { 255 } else { 0 };
            data.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    rgba_image(4, 4, data)
}

/// Which tile of the dither shows at `amount` (0 clear, 16 solid).
fn fade_level(amount: f32) -> usize {
    (amount.clamp(0.0, 1.0) * 16.0).round() as usize
}

/// The name a floor announces as you come into it through an arch: a
/// stage's name on its first floor, a dream's (the room you arrive in);
/// nothing within a stage, in the ruins or on the original dungeon's
/// floors. Never a number.
pub(crate) fn banner_text(floor: &zrpg_core::Floor) -> Option<&'static str> {
    match floor.place {
        zrpg_core::Place::Dream(id) => Some(dream_name(crate::dreamscape::start_theme(id))),
        zrpg_core::Place::Dungeon => floor
            .stage
            .filter(|s| s.first_floor)
            .map(|s| s.theme.name()),
        zrpg_core::Place::Ruins => None,
    }
}

/// The dream rooms' names, by their pool theme (`dream_pool::THEMES`), from
/// the rooms' own titles.
fn dream_name(theme: usize) -> &'static str {
    match crate::dream_pool::THEMES[theme].id {
        "mindglass-sanctum" => "THE MINDGLASS SANCTUM",
        "aquatic-living-laboratory" => "THE LIVING LABORATORY",
        "sunflower-sanctuary" => "THE SUNFLOWER SANCTUARY",
        "tatami-house" => "THE TATAMI HOUSE",
        "clockwork" => "THE CLOCKWORKS",
        "golden-plains" => "THE GOLDEN PLAINS",
        "lost-toy-world" => "THE LOST TOY WORLD",
        "alabaster-temple" => "THE ALABASTER TEMPLE",
        "crypt-catacombs" => "THE GALLERY OF URNS",
        "enchanted-forest" => "THE ENCHANTED FOREST",
        "embroidered-world" => "THE EMBROIDERED WORLD",
        "tavern-inn" => "THE TAVERN",
        _ => "THE DREAMING",
    }
}

/// How visible the place's name is, `t` seconds after the picture began to
/// clear: nothing until it is half clear (never a label on what is left
/// behind), rising as the rest clears, held, then fading.
fn banner_alpha(t: f32) -> f32 {
    let out = crate::arch::BETWEEN.out;
    if t < out {
        ((t - 0.5 * out) / (0.5 * out)).max(0.0)
    } else {
        (1.0 - (t - out - BANNER_HOLD) / BANNER_FADE).clamp(0.0, 1.0)
    }
}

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
/// as the stat does; `fill` and `track` mark the two.
fn gauge(parent: &mut ChildSpawnerCommands, fill: impl Bundle, track: impl Bundle, color: Color) {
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

#[allow(clippy::type_complexity)]
fn update_transition(
    run: Res<Run>,
    fade: Res<ScreenFade>,
    tiles: Option<Res<FadeTiles>>,
    mut overlay: Query<(&mut BackgroundColor, &mut ImageNode), With<FadeOverlay>>,
    mut banner: Query<(&mut Text, &mut TextColor, &mut TextShadow), With<FloorBanner>>,
) {
    // Dithered through the field on the canvas's own pixels; solid, a plain
    // colour.
    let level = fade_level(fade.amount);
    if let Some(tiles) = tiles {
        for (mut back, mut image) in &mut overlay {
            let solid = level >= 16;
            let want = &tiles.0[if solid { 0 } else { level }];
            if image.image != *want {
                image.image = want.clone();
            }
            image.color = fade.color;
            back.0 = if solid { fade.color } else { Color::NONE };
        }
    }
    // The place's name, come into it through an arch (looked up only then:
    // a dream's is read from its map).
    let name = fade
        .announce
        .is_some()
        .then(|| banner_text(&run.floor))
        .flatten()
        .zip(fade.announce);
    let alpha = name.map_or(0.0, |(_, t)| banner_alpha(t));
    for (mut text, mut color, mut shade) in &mut banner {
        let label = name.map_or("", |(n, _)| n);
        if text.0 != label {
            text.0 = label.to_string();
        }
        color.0 = Color::srgba(0.86, 0.8, 0.7, alpha);
        // Its shadow fades with it.
        shade.color = shadow().color.with_alpha(0.85 * alpha);
    }
}

/// The AUTO label: any key takes over, and the help key shows the keys; on
/// a pad, any button (no button shows the keys).
fn auto_text(pad: bool) -> String {
    if pad {
        "AUTO: ANY BUTTON TO PLAY".into()
    } else {
        format!(
            "AUTO: ANY KEY TO PLAY, {} FOR KEYS",
            crate::controls::help_key()
        )
    }
}

fn update_auto_label(
    time: Res<Time>,
    auto: Res<AutoMode>,
    actions: Res<Actions>,
    mut plate: Query<&mut Visibility, With<AutoPlate>>,
    mut label: Query<(&mut Text, &mut TextColor), With<AutoLabel>>,
) {
    let want = if auto.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut plate {
        if *v != want {
            *v = want;
        }
    }
    let text = auto_text(actions.pad_in_use());
    let pulse = 0.65 + 0.35 * (time.elapsed_secs() * 3.0).sin().abs();
    for (mut label, mut color) in &mut label {
        if label.0 != text {
            label.0 = text.clone();
        }
        color.0 = INK.with_alpha(pulse);
    }
}

/// Each row of the columns fades while the weapon passes over it (the
/// hands as `weapon_view` placed them this frame) and comes back after.
/// Its pieces fade from their own colours, noted the first time round, or
/// from this frame's where another system repaints them every frame.
#[allow(clippy::type_complexity)]
fn make_way(
    mut commands: Commands,
    time: Res<Time>,
    reach: Res<crate::weapon_view::Reach>,
    mut rows: Query<(Entity, &mut MakesWay, &ComputedNode, &UiGlobalTransform)>,
    children: Query<&Children>,
    mut pieces: Query<(
        Option<&mut BackgroundColor>,
        Option<&mut BorderColor>,
        Option<&mut TextColor>,
        Option<&mut TextShadow>,
        Option<&mut ImageNode>,
        Option<&Unfaded>,
        Has<Repainted>,
    )>,
) {
    let dt = time.delta_secs();
    for (row, mut way, node, at) in &mut rows {
        let family: Vec<Entity> = std::iter::once(row)
            .chain(children.iter_descendants(row))
            .collect();
        if !way.noted {
            for &piece in &family {
                if let Ok((background, border, text, shadow, ..)) = pieces.get(piece) {
                    commands.entity(piece).insert(Unfaded {
                        background: background.map(|c| c.0),
                        border: border.copied(),
                        text: text.map(|c| c.0),
                        shadow: shadow.map(|s| s.color),
                    });
                }
            }
            way.noted = true;
            continue;
        }
        let rect = Rect::from_center_size(at.translation, node.size);
        let before = way.shown;
        way.shown = if reach.covers(rect, !way.vital) > 0 {
            MADE_WAY
        } else {
            (way.shown + dt / COME_BACK_SECS * (1.0 - MADE_WAY)).min(1.0)
        };
        if way.shown == 1.0 && before == 1.0 {
            continue;
        }
        let k = way.shown;
        let faded = |c: Color| c.with_alpha(c.alpha() * k);
        for &piece in &family {
            let Ok((background, border, text, shadow, image, unfaded, repainted)) =
                pieces.get_mut(piece)
            else {
                continue;
            };
            let Some(unfaded) = unfaded.copied() else {
                continue;
            };
            if let Some(mut background) = background {
                let from = if repainted {
                    background.0
                } else {
                    unfaded.background.unwrap_or(background.0)
                };
                background.0 = faded(from);
            }
            if let (Some(mut border), Some(from)) = (border, unfaded.border) {
                *border = BorderColor {
                    top: faded(from.top),
                    right: faded(from.right),
                    bottom: faded(from.bottom),
                    left: faded(from.left),
                };
            }
            if let Some(mut text) = text {
                text.0 = if repainted {
                    faded(text.0)
                } else {
                    faded(unfaded.text.unwrap_or(text.0))
                };
            }
            if let (Some(mut shadow), Some(from)) = (shadow, unfaded.shadow) {
                shadow.color = faded(from);
            }
            if let Some(mut image) = image {
                // Icons are opaque; their tints are set elsewhere.
                image.color = image.color.with_alpha(k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon_view::{WEAPONS, rest_top_at_right};

    /// The owner's complaint was a banner advertising the next floor: the
    /// banner names the place, only on coming into a new one (a stage's
    /// first floor, or a dream), never with a number or a floor.
    #[test]
    fn the_banner_names_the_place_and_never_a_number() {
        use zrpg_core::{Command, Dreams, Game, GenParams, Place};
        let mut named = 0;
        for dreams in [Dreams::Off, Dreams::Sanctum, Dreams::Interludes] {
            for seed in 0..8u64 {
                let params = GenParams {
                    dreams,
                    ..GenParams::default()
                };
                let mut g = Game::with_params(seed, params);
                for _ in 0..30 {
                    let f = &g.floor;
                    let want = match f.place {
                        Place::Dream(_) => true,
                        Place::Dungeon => f.stage.is_some_and(|s| s.first_floor),
                        Place::Ruins => false,
                    };
                    let name = banner_text(f);
                    assert_eq!(name.is_some(), want, "{seed} {}: {name:?}", g.depth);
                    if let Some(n) = name {
                        named += 1;
                        assert!(!n.is_empty());
                        assert!(!n.chars().any(|c| c.is_ascii_digit()), "{n}");
                        assert!(!n.to_uppercase().contains("FLOOR"), "{n}");
                        assert!(!n.to_uppercase().contains("LEVEL"), "{n}");
                    }
                    g.player.pos = g.floor.stairs;
                    g.player.facing = g.floor.stairs_dir;
                    g.apply(Command::Descend, &mut Vec::new());
                }
            }
        }
        assert!(named > 0);
    }

    /// The tab of the longest name beside a well (a pad's "LT+A"), as wide
    /// as it is drawn.
    const WIDEST_KEY: f32 = 16.0;

    /// The ability column: six spells and the bow, with their gaps.
    fn ability_column_bottom() -> f32 {
        let spells = zrpg_core::Spell::ALL.len() as f32;
        EDGE + spells * WELL_SIZE + (spells - 1.0) + 3.0 + WELL_SIZE
    }

    #[test]
    fn the_ability_column_ends_above_the_blade() {
        // Within the column's own width at the right edge, on every canvas:
        // at rest (the sway and the step only lower it) the weapon never
        // reaches the column, so the column makes way only mid-swing.
        let width = (EDGE + WELL_SIZE + 1.0 + WIDEST_KEY) as i32;
        let bottom = ability_column_bottom();
        for (w, h) in [
            (960, 720),
            (1920, 1080),
            (2560, 1440),
            (1366, 768),
            (1440, 1080),
            (2400, 1080),
        ] {
            let c = Canvas::for_window(w, h);
            let canvas = Vec2::new(c.width as f32, c.height as f32);
            // (The gauntlets, at rest low at both sides, are checked below.)
            for weapon in WEAPONS.iter().filter(|w| !w.hands) {
                let top = rest_top_at_right(weapon, canvas, width).unwrap_or(c.height as i32);
                assert!(
                    bottom + 4.0 < top as f32,
                    "{} on {canvas}: column to {bottom}, weapon from {top}",
                    weapon.name
                );
            }
        }
        // And short of the ground band on the shortest common canvas.
        let short = Canvas::for_window(1920, 1080);
        assert!(bottom < short.ground_band());
    }

    /// The rows of the HUD's columns that make way for the hands, on
    /// `canvas`, as wide and tall as they are drawn: the body's from the
    /// bottom up (Health and Chi side by side, the gold with a long count,
    /// the level, one item on the belt, the weapon in hand with its key),
    /// and the abilities' column at the top right.
    fn rows(canvas: &Canvas) -> Vec<(&'static str, Rect)> {
        let w = canvas.width as f32;
        let mut bottom = canvas.height as f32 - body_bottom(canvas);
        let mut out = Vec::new();
        for (name, wide, tall) in [
            ("gauges", 2.0 * (GAUGE.0 + 2.0) + GAUGE_GAP, GAUGE.1 + 2.0),
            ("gold", 28.0, 10.0),
            ("level", 25.0, 13.0),
            ("belt", WELL_SIZE + 1.0 + WIDEST_KEY, WELL_SIZE),
            ("weapon", WELL_SIZE + 1.0 + WIDEST_KEY, WELL_SIZE),
        ] {
            out.push((name, Rect::new(EDGE, bottom - tall, EDGE + wide, bottom)));
            bottom -= tall + 3.0;
        }
        // The spells' names may take two buttons, the bow's never does.
        let bottom = ability_column_bottom();
        let bow = bottom - WELL_SIZE;
        for (name, key, top, bottom) in [
            ("spells", WIDEST_KEY, EDGE, bow - 3.0),
            ("bow", KEY_WIDTH + 1.0, bow, bottom),
        ] {
            let left = w - EDGE - WELL_SIZE - 1.0 - key;
            out.push((name, Rect::new(left, top, w - EDGE, bottom)));
        }
        assert!(Action::Shoot.label(true).len() == 1 && Action::Shoot.label(false).len() == 1);
        out
    }

    #[test]
    fn the_gauntlets_at_rest_never_touch_a_row_of_the_hud() {
        // Low at their sides, or as lightning fists in the raised guard,
        // with the sway and the walking bob at their widest: on every
        // canvas a window can get, neither hand comes within 2 px of any
        // row of either column, so no row ever fades for them at rest.
        let art = crate::weapon_view::hand_art();
        let hands = crate::weapon_view::gauntlets_at_rest(&art);
        let canvases = crate::screen::every_canvas();
        let clear = IVec2::splat(2);
        for c in &canvases {
            let size = Vec2::new(c.width as f32, c.height as f32);
            // Resting, the hands keep to the bottom edge (`rest_lift`).
            let lift = Vec2::Y * crate::fist_view::rest_lift(size);
            let origin = (crate::fist_view::cell_origin(size) + lift).as_ivec2();
            for (name, rect) in rows(c) {
                let (min, max) = (
                    rect.min.floor().as_ivec2() - clear,
                    rect.max.ceil().as_ivec2() + clear,
                );
                for (painted, offsets) in &hands {
                    for &offset in offsets {
                        let at = origin + offset;
                        let n = painted.count(min - at, max - at);
                        assert_eq!(
                            n, 0,
                            "{name} on {}x{}, a hand at {offset}",
                            c.width, c.height
                        );
                    }
                }
            }
        }
        // And the rows are where the HUD draws them: on the first canvas
        // the gauges end above the ground band, and the abilities above the
        // blade.
        let first = rows(&Canvas::default());
        assert_eq!(first[0].1.max.y, 198.0);
        let (bow, at) = first.last().unwrap();
        assert_eq!((*bow, at.max.y), ("bow", ability_column_bottom()));
    }

    #[test]
    fn the_auto_label_names_what_the_device_has() {
        assert_eq!(auto_text(false), "AUTO: ANY KEY TO PLAY, H FOR KEYS");
        // No pad button shows the keys: the label does not ask for one.
        assert!(!auto_text(true).contains("KEYS"));
    }

    #[test]
    fn the_body_column_keeps_out_of_the_ground_band() {
        // Gauges, gold and level on their plates, the XP line, the belt with
        // its one item, and the weapon in hand.
        let tall = WELL_SIZE + 3.0 + WELL_SIZE + 3.0 + 13.0 + 3.0 + 10.0 + 3.0 + GAUGE.1 + 2.0;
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
