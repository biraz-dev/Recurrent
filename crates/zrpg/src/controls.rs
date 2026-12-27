//! The controls card: every binding, keyboard and pad, read from the
//! bindings themselves (`input.rs`), so it cannot drift from them.
//!
//! H or F1 shows and hides it. A new run shows it on its first floor until
//! any key is pressed, once a session (not on the web, whose page has a key
//! list of its own); any key or button, or anything that moves you on, puts
//! it away, so it never covers the view for long. It sits left of the
//! vanishing point, above the ground band. The help keys (and F11 for the
//! whole screen, on desktop) are read here directly: they work the window,
//! not the game.
//!
//! Keys and buttons are named by `input.rs`, as every hint names them; a
//! [`KeyHint`] on the HUD names its action's for the device in use.

use bevy::prelude::*;

use crate::auto::AutoMode;
use crate::input::{Action, Actions, button_name, key_name};
use crate::screen::Canvas;
use crate::view::PlayerCamera;
use crate::{Frame, Run};

/// The keys that show and hide the card.
const HELP_KEYS: [KeyCode; 2] = [KeyCode::KeyH, KeyCode::F1];
/// What each row of the card covers, in the order shown.
const ROWS: [(&str, &[Action]); 14] = [
    ("STEP", &[Action::Forward, Action::Back]),
    ("STRAFE", &[Action::StrafeLeft, Action::StrafeRight]),
    ("TURN", &[Action::TurnLeft, Action::TurnRight]),
    ("ATTACK", &[Action::Attack]),
    ("WEAPON", &[Action::Swap]),
    ("SHOOT", &[Action::Shoot]),
    ("SPELLS", &Action::SPELLS),
    ("POTION", &Action::ITEMS),
    ("MAP", &[Action::Map]),
    ("GEAR", &[Action::Gear]),
    ("AUTO", &[Action::Auto]),
    ("SOUND", &[Action::Mute]),
    ("PAUSE", &[Action::Pause]),
    ("NEW RUN", &[Action::Restart]),
];
/// Canvas pixels: the card's corner, right of the HUD's body column.
const CARD_AT: (f32, f32) = (28.0, 20.0);
/// The card's first two columns (what, keys), in characters.
const COLUMNS: [usize; 2] = [8, 15];
const TITLE: Color = Color::srgb(0.78, 0.68, 0.5);
/// What a row is for, and the pad's buttons: dimmer than the keys.
const DIM: Color = Color::srgb(0.43, 0.4, 0.36);

pub struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ControlsCard>()
            .add_systems(PostStartup, spawn)
            .add_systems(
                Update,
                (name_the_keys, place_the_keys, greet, toggle, show)
                    .chain()
                    .in_set(Frame::Present),
            );
    }
}

/// A hint naming the button for this action, kept to the device in use.
#[derive(Component)]
pub(crate) struct KeyHint(pub Action);

/// One of a well's two places for its key's name, of which the name's length
/// picks one: a letter fits in the corner, over a small icon; a pad's two
/// buttons ("LT+A") go beside the well.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyPlace {
    Corner,
    Beside,
}

/// The key that shows the card, as named on it.
pub(crate) fn help_key() -> String {
    key_name(HELP_KEYS[0]).to_owned()
}

/// Every [`KeyHint`] names the button of the device in use.
fn name_the_keys(actions: Res<Actions>, mut hints: Query<(&KeyHint, &mut Text)>) {
    for (hint_of, mut text) in &mut hints {
        let name = hint_of.0.label(actions.pad_in_use());
        if text.0 != name {
            text.0 = name.to_owned();
        }
    }
}

/// Each name shows in the place it fits.
fn place_the_keys(mut names: Query<(&KeyPlace, &Text, &mut Node)>) {
    for (&place, name, mut node) in &mut names {
        let fits = match name.0.chars().count() {
            0 | 1 => KeyPlace::Corner,
            _ => KeyPlace::Beside,
        };
        let want = if place == fits {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
}

/// Whether the card is up.
#[derive(Resource, Default)]
pub struct ControlsCard {
    shown: bool,
    /// Whether it has greeted a new run yet this session.
    greeted: bool,
    /// Which run and floor it is up for, when it came up by itself: moving
    /// on puts it away.
    for_floor: Option<(u64, u32)>,
}

impl ControlsCard {
    /// Show it if hidden, hide it if shown.
    pub fn toggle(&mut self) {
        self.shown = !self.shown;
        self.for_floor = None;
    }
}

#[derive(Component)]
struct Card;

/// A key's name on the card, or `None` for keys it leaves out: the numpad
/// (it mirrors the letters) and Android's raw pad codes (the pad column
/// names those buttons).
fn card_key(key: KeyCode) -> Option<&'static str> {
    let name = key_name(key);
    (!matches!(key, KeyCode::Unidentified(_)) && name != "?").then_some(name)
}

/// A pad button's name on the card: the D-pad's four as one.
fn card_button(button: GamepadButton) -> &'static str {
    use GamepadButton::*;
    match button {
        DPadUp | DPadDown | DPadLeft | DPadRight => "D-PAD",
        button => button_name(button),
    }
}

/// A stick's name on the card.
fn stick_name(axis: GamepadAxis) -> &'static str {
    match axis {
        GamepadAxis::LeftStickX | GamepadAxis::LeftStickY => "L-STICK",
        _ => "R-STICK",
    }
}

/// One row's keys and pad controls (buttons, then sticks), each named once,
/// in binding order. What takes two pad buttons, or a long press, is named
/// after those that take one.
fn row_text(actions: &[Action]) -> (String, String) {
    let mut keys: Vec<&str> = Vec::new();
    let mut pad: Vec<&str> = Vec::new();
    let add = |name: &'static str, to: &mut Vec<&str>| {
        if !to.contains(&name) {
            to.push(name);
        }
    };
    for &action in actions {
        for &key in action.keys() {
            if let Some(name) = card_key(key) {
                add(name, &mut keys);
            }
        }
        for &button in action.buttons() {
            add(card_button(button), &mut pad);
        }
    }
    for (axis, _) in actions.iter().filter_map(|a| a.stick()) {
        add(stick_name(axis), &mut pad);
    }
    // The held button once, then all it is held with.
    let mut chorded = String::new();
    for action in actions.iter().filter(|a| a.buttons().is_empty()) {
        let name = action.label(true);
        match name.split_once('+') {
            Some((_, with)) if !chorded.is_empty() => chorded.push_str(with),
            _ => chorded.push_str(name),
        }
    }
    if !chorded.is_empty() {
        pad.push(&chorded);
    }
    (keys.join(" "), pad.join(" "))
}

/// A row of the card as one line of the (monospaced) font, its three
/// columns padded to line up: what it does, the keys, the pad.
fn row_line(what: &str, keys: &str, pad: &str) -> impl Bundle {
    let font = || TextFont {
        font_size: FontSize::Px(6.0),
        ..default()
    };
    (
        crate::hud::tiny(format!("{what:<w$}", w = COLUMNS[0]), DIM),
        TextLayout::default().with_no_wrap(),
        children![
            (
                TextSpan::new(format!("{keys:<w$}", w = COLUMNS[1])),
                font(),
                TextColor(crate::hud::INK),
            ),
            (TextSpan::new(pad), font(), TextColor(DIM)),
        ],
    )
}

fn spawn(mut commands: Commands, cams: Query<Entity, With<PlayerCamera>>) {
    let Ok(cam) = cams.single() else {
        return;
    };
    commands
        .spawn((
            Card,
            UiTargetCamera(cam),
            // Over the HUD and the corner map, under the screens.
            GlobalZIndex(6),
            Node {
                position_type: PositionType::Absolute,
                left: px(CARD_AT.0),
                top: px(CARD_AT.1),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(5), px(4)),
                border: UiRect::all(px(1)),
                ..default()
            },
            crate::hud::rim(),
            BackgroundColor(crate::hud::WELL.with_alpha(0.9)),
            Visibility::Hidden,
        ))
        .with_children(|card| {
            card.spawn((
                crate::hud::tiny(
                    format!("{:<w$}", "CONTROLS", w = COLUMNS[0] + COLUMNS[1]),
                    TITLE,
                ),
                TextLayout::default().with_no_wrap(),
                Node {
                    margin: UiRect::bottom(px(2)),
                    ..default()
                },
                children![(
                    TextSpan::new("PAD"),
                    TextFont {
                        font_size: FontSize::Px(6.0),
                        ..default()
                    },
                    TextColor(DIM),
                )],
            ));
            let mut rows: Vec<(String, String, String)> = ROWS
                .iter()
                .map(|(what, actions)| {
                    let (keys, pad) = row_text(actions);
                    (what.to_string(), keys, pad)
                })
                .collect();
            let help: Vec<&str> = HELP_KEYS.iter().filter_map(|&k| card_key(k)).collect();
            rows.push(("KEYS".into(), help.join(" "), String::new()));
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            rows.push(("SCREEN".into(), "F11".into(), String::new()));
            for (what, keys, pad) in rows {
                card.spawn(row_line(&what, &keys, &pad));
            }
        });
}

/// A new run greets you with the card on its first floor, once a session:
/// only in the game itself (which saves; not a tool, a seeded or a scripted
/// run, which can ask for it), not in auto mode, and not on the web, where
/// the page's own key list greets you.
fn greet(
    run: Res<Run>,
    auto: Res<AutoMode>,
    saving: Option<Res<crate::persist::Saving>>,
    mut card: ResMut<ControlsCard>,
    mut checked: Local<Option<u64>>,
) {
    if cfg!(target_arch = "wasm32")
        || card.greeted
        || saving.is_none()
        || *checked == Some(run.run_seed)
    {
        return;
    }
    *checked = Some(run.run_seed);
    let fresh = run.depth == 1 && run.player.pos == run.floor.start;
    if fresh && !auto.0 {
        card.shown = true;
        card.greeted = true;
        card.for_floor = Some((run.run_seed, run.depth));
    }
}

/// H or F1 shows and hides it; any other key or button, any action, or a
/// new floor puts it away.
fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    actions: Res<Actions>,
    run: Res<Run>,
    mut card: ResMut<ControlsCard>,
) {
    if HELP_KEYS.iter().any(|&k| keys.just_pressed(k)) {
        card.toggle();
        return;
    }
    if !card.shown {
        return;
    }
    let other_key = keys.get_just_pressed().next().is_some();
    let button = pads
        .iter()
        .any(|pad| pad.get_just_pressed().next().is_some());
    let acted = Action::ALL.iter().any(|&a| actions.just_pressed(a));
    let moved_on = card
        .for_floor
        .is_some_and(|floor| floor != (run.run_seed, run.depth));
    if other_key || button || acted || moved_on {
        card.shown = false;
        card.for_floor = None;
    }
}

fn show(
    card: Res<ControlsCard>,
    canvas: Res<Canvas>,
    mut nodes: Query<(&mut Visibility, &mut Node), With<Card>>,
) {
    let want = if card.shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    // On a wide canvas, in from the central 320's own left edge.
    let left = px(canvas.margin().floor() + CARD_AT.0);
    for (mut v, mut node) in &mut nodes {
        if *v != want {
            *v = want;
        }
        if node.left != left {
            node.left = left;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_on_the_card() {
        for action in Action::ALL {
            assert!(
                ROWS.iter().any(|(_, actions)| actions.contains(&action)),
                "{action:?} is missing from the controls card"
            );
        }
    }

    #[test]
    fn hints_name_the_device_in_use() {
        assert_eq!(Action::Swap.label(false), "T");
        assert_eq!(Action::Swap.label(true), "RT");
        assert_eq!(help_key(), "H");
        assert_eq!(card_key(KeyCode::F1), Some("F1"));
        assert_eq!(card_key(KeyCode::Numpad8), None);
    }

    #[test]
    fn every_well_names_the_button_of_the_device_in_use() {
        let mut app = App::new();
        app.init_resource::<Actions>()
            .add_systems(Update, name_the_keys);
        let actions = Action::SPELLS.into_iter().chain(Action::ITEMS);
        let hints: Vec<Entity> = actions
            .chain([Action::Shoot, Action::Swap])
            .map(|a| app.world_mut().spawn((KeyHint(a), Text::new(""))).id())
            .collect();
        for (pad, want) in [
            (false, ["Z", "X", "C", "B", "N", "G", "1", "V", "T"]),
            // The pad has no button of their own for the second, third and
            // sixth spells or for the potion: they take two.
            (
                true,
                ["B", "LT+B", "LT+X", "R3", "L3", "LT+Y", "LT+A", "X", "RT"],
            ),
        ] {
            app.world_mut()
                .resource_mut::<Actions>()
                .last_pressed_on_a_pad(pad);
            app.update();
            let shown: Vec<&str> = hints
                .iter()
                .map(|&e| app.world().get::<Text>(e).unwrap().0.as_str())
                .collect();
            assert_eq!(shown, want, "pad: {pad}");
        }
    }

    #[test]
    fn a_long_name_goes_beside_its_well_and_a_letter_in_its_corner() {
        let mut app = App::new();
        app.init_resource::<Actions>()
            .add_systems(Update, (name_the_keys, place_the_keys).chain());
        let places = [KeyPlace::Corner, KeyPlace::Beside].map(|place| {
            let name = (KeyHint(Action::Item1), Text::new(""), Node::default());
            app.world_mut().spawn((place, name)).id()
        });
        for (pad, want) in [
            (false, [Display::Flex, Display::None]),
            (true, [Display::None, Display::Flex]),
            (false, [Display::Flex, Display::None]),
        ] {
            app.world_mut()
                .resource_mut::<Actions>()
                .last_pressed_on_a_pad(pad);
            app.update();
            let shown = places.map(|e| app.world().get::<Node>(e).unwrap().display);
            assert_eq!(shown, want, "pad: {pad}");
        }
    }

    #[test]
    fn rows_name_the_real_bindings() {
        let (keys, pad) = row_text(&[Action::Attack]);
        assert_eq!(keys, "SPACE F");
        assert_eq!(pad, "A");
        assert_eq!(row_text(&[Action::Swap]), ("T".into(), "RT".into()));
        let (keys, pad) = row_text(&[Action::Forward, Action::Back]);
        assert_eq!(keys, "W UP S DOWN");
        assert_eq!(pad, "D-PAD L-STICK");
        let (keys, pad) = row_text(&[Action::StrafeLeft, Action::StrafeRight]);
        assert_eq!(keys, "A D");
        assert_eq!(pad, "LB RB R-STICK");
        let (keys, pad) = row_text(&Action::SPELLS);
        assert_eq!(keys, "Z X C B N G");
        assert_eq!(pad, "B R3 L3 LT+BXY");
        assert_eq!(row_text(&Action::ITEMS), ("1".into(), "LT+A".into()));
        assert_eq!(row_text(&[Action::Pause]).1, "HOLD START");
        assert_eq!(row_text(&[Action::Mute]).1, "");
    }
}
