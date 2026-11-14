//! The controls card: every binding, keyboard and pad, read from the
//! bindings themselves (`input.rs`), so it cannot drift from them.
//!
//! H or F1 shows and hides it. A new run shows it on its first floor until
//! any key is pressed, once a session; any key or button, or anything that
//! moves you on, puts it away, so it never covers the view for long. It
//! sits left of the vanishing point, above the ground band. The help keys
//! (and F11 for the whole screen, on desktop) are read here directly: they
//! work the window, not the game.

use bevy::prelude::*;

use crate::auto::AutoMode;
use crate::input::{Action, Actions};
use crate::screen::Canvas;
use crate::view::PlayerCamera;
use crate::{Frame, Run};

/// The keys that show and hide the card.
const HELP_KEYS: [KeyCode; 2] = [KeyCode::KeyH, KeyCode::F1];
/// What each row of the card covers, in the order shown.
const ROWS: [(&str, &[Action]); 13] = [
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
            .add_systems(Update, (greet, toggle, show).chain().in_set(Frame::Present));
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
fn key_name(key: KeyCode) -> Option<String> {
    Some(match key {
        KeyCode::Space => "SPACE".into(),
        KeyCode::Tab => "TAB".into(),
        KeyCode::ArrowUp => "UP".into(),
        KeyCode::ArrowDown => "DOWN".into(),
        KeyCode::ArrowLeft => "LEFT".into(),
        KeyCode::ArrowRight => "RIGHT".into(),
        KeyCode::Unidentified(_) => return None,
        key => {
            let name = format!("{key:?}");
            if name.starts_with("Numpad") {
                return None;
            }
            name.trim_start_matches("Key")
                .trim_start_matches("Digit")
                .to_uppercase()
        }
    })
}

/// A pad button's name on the card.
fn button_name(button: GamepadButton) -> &'static str {
    use GamepadButton::*;
    match button {
        South => "A",
        East => "B",
        North => "Y",
        West => "X",
        LeftTrigger => "LB",
        RightTrigger => "RB",
        LeftTrigger2 => "LT",
        RightTrigger2 => "RT",
        Select => "SELECT",
        Start => "START",
        LeftThumb => "L3",
        RightThumb => "R3",
        DPadUp | DPadDown | DPadLeft | DPadRight => "D-PAD",
        Mode => "HOME",
        C | Z | Other(_) => "?",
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
/// in binding order.
fn row_text(actions: &[Action]) -> (String, String) {
    let mut keys: Vec<String> = Vec::new();
    let mut pad: Vec<&str> = Vec::new();
    let add = |name: &'static str, to: &mut Vec<&str>| {
        if !to.contains(&name) {
            to.push(name);
        }
    };
    for &action in actions {
        for name in action.keys().iter().filter_map(|&k| key_name(k)) {
            if !keys.contains(&name) {
                keys.push(name);
            }
        }
        for &button in action.buttons() {
            add(button_name(button), &mut pad);
        }
    }
    for (axis, _) in actions.iter().filter_map(|a| a.stick()) {
        add(stick_name(axis), &mut pad);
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
            let help: Vec<String> = HELP_KEYS.iter().filter_map(|&k| key_name(k)).collect();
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
/// run, which can ask for it), and not in auto mode.
fn greet(
    run: Res<Run>,
    auto: Res<AutoMode>,
    saving: Option<Res<crate::persist::Saving>>,
    mut card: ResMut<ControlsCard>,
    mut checked: Local<Option<u64>>,
) {
    if card.greeted || saving.is_none() || *checked == Some(run.run_seed) {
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
        let (keys, _) = row_text(&Action::SPELLS);
        assert_eq!(keys, "Z X C B N G");
        assert_eq!(row_text(&[Action::Mute]).1, "");
    }
}
