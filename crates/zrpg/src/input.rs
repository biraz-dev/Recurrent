//! Device-agnostic actions. Keyboard and every connected gamepad feed the
//! same `Actions` resource; gameplay code never looks at raw devices.

use bevy::prelude::*;

/// Android delivers controller buttons (built-in handheld pads included) as
/// key events with raw `android.view.KeyEvent` codes; its D-pad arrives as
/// the arrow keys.
mod android {
    use bevy::input::keyboard::{KeyCode, NativeKeyCode};

    const fn code(c: u32) -> KeyCode {
        KeyCode::Unidentified(NativeKeyCode::Android(c))
    }

    pub const A: KeyCode = code(96);
    pub const B: KeyCode = code(97);
    pub const X: KeyCode = code(99);
    pub const Y: KeyCode = code(100);
    pub const L1: KeyCode = code(102);
    pub const R1: KeyCode = code(103);
    pub const L2: KeyCode = code(104);
    pub const R2: KeyCode = code(105);
    pub const SELECT: KeyCode = code(109);
    pub const START: KeyCode = code(108);
    pub const L3: KeyCode = code(106);
    pub const R3: KeyCode = code(107);

    /// The handheld's buttons by name, as the screen calls them.
    pub const NAMES: [(KeyCode, &str); 12] = [
        (A, "A"),
        (B, "B"),
        (X, "X"),
        (Y, "Y"),
        (L1, "L1"),
        (R1, "R1"),
        (L2, "L2"),
        (R2, "R2"),
        (SELECT, "SELECT"),
        (START, "START"),
        (L3, "L3"),
        (R3, "R3"),
    ];

    /// One of the handheld's buttons (not a keyboard key)?
    pub fn is_pad(key: KeyCode) -> bool {
        matches!(key, KeyCode::Unidentified(NativeKeyCode::Android(_)))
    }

    /// Does a press of `key` come from a pad: one of its buttons, or (with
    /// `handheld`, on Android) its D-pad, which arrives as the arrow keys?
    pub fn from_pad(key: KeyCode, handheld: bool) -> bool {
        use KeyCode::*;
        is_pad(key) || handheld && matches!(key, ArrowUp | ArrowDown | ArrowLeft | ArrowRight)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Forward,
    Back,
    StrafeLeft,
    StrafeRight,
    TurnLeft,
    TurnRight,
    Attack,
    Restart,
    /// Toggle auto mode.
    Auto,
    /// Toggle sound.
    Mute,
    /// Cycle the automap: corner, full screen, hidden.
    Map,
    /// Use the item in the belt slot (key 1).
    Item1,
    /// Cast a spell: Spark, Chain Lightning, Lightning Bolt, Psionic Blade,
    /// Magic Hammer, Spark Barrage (Z, X, C, B, N, G).
    Spell1,
    Spell2,
    Spell3,
    Spell4,
    Spell5,
    Spell6,
    /// Open or close the equipment screen.
    Gear,
    /// Loose an arrow.
    Shoot,
    /// Change weapons. On a pad, the right trigger: every button had a use,
    /// and Attack had two (A and RT), so it gave up the trigger.
    Swap,
    /// Pause or resume (Esc).
    Pause,
}

impl Action {
    pub const ALL: [Action; 22] = [
        Action::Forward,
        Action::Back,
        Action::StrafeLeft,
        Action::StrafeRight,
        Action::TurnLeft,
        Action::TurnRight,
        Action::Attack,
        Action::Restart,
        Action::Auto,
        Action::Mute,
        Action::Map,
        Action::Item1,
        Action::Spell1,
        Action::Spell2,
        Action::Spell3,
        Action::Spell4,
        Action::Spell5,
        Action::Spell6,
        Action::Gear,
        Action::Shoot,
        Action::Swap,
        Action::Pause,
    ];

    /// The item slots, in order.
    pub const ITEMS: [Action; 1] = [Action::Item1];
    /// The spell keys, in `Spell::ALL` order.
    pub const SPELLS: [Action; 6] = [
        Action::Spell1,
        Action::Spell2,
        Action::Spell3,
        Action::Spell4,
        Action::Spell5,
        Action::Spell6,
    ];

    pub(crate) fn keys(self) -> &'static [KeyCode] {
        use KeyCode::*;
        match self {
            Action::Forward => &[KeyW, ArrowUp, Numpad8],
            Action::Back => &[KeyS, ArrowDown, Numpad2],
            Action::StrafeLeft => &[KeyA, Numpad4, android::L1],
            Action::StrafeRight => &[KeyD, Numpad6, android::R1],
            Action::TurnLeft => &[KeyQ, ArrowLeft, Numpad7],
            Action::TurnRight => &[KeyE, ArrowRight, Numpad9],
            Action::Attack => &[Space, KeyF, Numpad5, Numpad0, android::A],
            Action::Restart => &[KeyR, android::SELECT],
            Action::Auto => &[KeyP, android::Y],
            Action::Mute => &[KeyM],
            Action::Map => &[Tab, android::L2],
            Action::Item1 => &[Digit1],
            Action::Spell1 => &[KeyZ, android::B],
            Action::Spell2 => &[KeyX],
            Action::Spell3 => &[KeyC],
            Action::Spell4 => &[KeyB, android::R3],
            Action::Spell5 => &[KeyN, android::L3],
            Action::Spell6 => &[KeyG],
            Action::Gear => &[KeyI, android::START],
            Action::Shoot => &[KeyV, android::X],
            Action::Swap => &[KeyT, android::R2],
            Action::Pause => &[Escape],
        }
    }

    pub(crate) fn buttons(self) -> &'static [GamepadButton] {
        use GamepadButton::*;
        match self {
            Action::Forward => &[DPadUp],
            Action::Back => &[DPadDown],
            Action::StrafeLeft => &[LeftTrigger],
            Action::StrafeRight => &[RightTrigger],
            Action::TurnLeft => &[DPadLeft],
            Action::TurnRight => &[DPadRight],
            Action::Attack => &[South],
            Action::Restart => &[Select],
            Action::Auto => &[North],
            Action::Mute => &[],
            Action::Map => &[LeftTrigger2],
            Action::Spell1 => &[East],
            Action::Gear => &[Start],
            Action::Shoot => &[West],
            Action::Swap => &[RightTrigger2],
            Action::Spell4 => &[RightThumb],
            Action::Spell5 => &[LeftThumb],
            Action::Item1 | Action::Spell2 | Action::Spell3 | Action::Spell6 | Action::Pause => &[],
        }
    }

    /// What to call this action's button on screen: its first key, or with
    /// `pad` its first pad button (or the handheld's). From the bindings
    /// above, so a hint never names the wrong one; empty for an action the
    /// pad has no button for.
    pub fn label(self, pad: bool) -> &'static str {
        let named = if pad {
            let handheld = || {
                self.keys()
                    .iter()
                    .find(|&&k| android::is_pad(k))
                    .map(|&k| key_name(k))
            };
            let button = || self.buttons().first().map(|&b| button_name(b));
            // Android's handhelds print their own names on the buttons.
            if cfg!(target_os = "android") {
                handheld().or_else(button)
            } else {
                button().or_else(handheld)
            }
        } else {
            self.keys()
                .iter()
                .find(|&&k| !android::is_pad(k))
                .map(|&k| key_name(k))
        };
        named.unwrap_or("")
    }

    /// Left stick moves/turns, right stick strafes. Returns `(axis, sign)`.
    pub(crate) fn stick(self) -> Option<(GamepadAxis, f32)> {
        use GamepadAxis::*;
        match self {
            Action::Forward => Some((LeftStickY, 1.0)),
            Action::Back => Some((LeftStickY, -1.0)),
            Action::TurnLeft => Some((LeftStickX, -1.0)),
            Action::TurnRight => Some((LeftStickX, 1.0)),
            Action::StrafeLeft => Some((RightStickX, -1.0)),
            Action::StrafeRight => Some((RightStickX, 1.0)),
            _ => None,
        }
    }
}

/// A key's name as printed on it ("?" for one no binding or help names).
pub(crate) fn key_name(key: KeyCode) -> &'static str {
    use KeyCode::*;
    if let Some(&(_, name)) = android::NAMES.iter().find(|(k, _)| *k == key) {
        return name;
    }
    match key {
        KeyA => "A",
        KeyB => "B",
        KeyC => "C",
        KeyD => "D",
        KeyE => "E",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyI => "I",
        KeyM => "M",
        KeyN => "N",
        KeyP => "P",
        KeyQ => "Q",
        KeyR => "R",
        KeyS => "S",
        KeyT => "T",
        KeyV => "V",
        KeyW => "W",
        KeyX => "X",
        KeyZ => "Z",
        Digit1 => "1",
        Space => "SPACE",
        Tab => "TAB",
        Escape => "ESC",
        F1 => "F1",
        ArrowUp => "UP",
        ArrowDown => "DOWN",
        ArrowLeft => "LEFT",
        ArrowRight => "RIGHT",
        _ => "?",
    }
}

/// A pad button's name, the common way round (Xbox letters for the face).
pub(crate) fn button_name(button: GamepadButton) -> &'static str {
    use GamepadButton::*;
    match button {
        South => "A",
        East => "B",
        West => "X",
        North => "Y",
        LeftTrigger => "LB",
        RightTrigger => "RB",
        LeftTrigger2 => "LT",
        RightTrigger2 => "RT",
        Select => "SELECT",
        Start => "START",
        LeftThumb => "L3",
        RightThumb => "R3",
        DPadUp => "UP",
        DPadDown => "DOWN",
        DPadLeft => "LEFT",
        DPadRight => "RIGHT",
        _ => "?",
    }
}

/// Stick deflection that counts as "pressed". Releasing needs a smaller
/// deflection (hysteresis) so a resting thumb doesn't chatter.
const STICK_PRESS: f32 = 0.6;
const STICK_RELEASE: f32 = 0.4;

#[derive(Resource, Default, Debug)]
pub struct Actions {
    held: [bool; Action::ALL.len()],
    just: [bool; Action::ALL.len()],
    /// This frame's press came from a pad (or the handheld's buttons).
    by_pad: [bool; Action::ALL.len()],
    /// The latest press came from a pad: hints name its buttons.
    pad_last: bool,
    /// Action injected by code (scripts, touch UI later) for one frame.
    injected: Option<Action>,
}

impl Actions {
    pub fn pressed(&self, a: Action) -> bool {
        self.held[a as usize]
    }

    pub fn just_pressed(&self, a: Action) -> bool {
        self.just[a as usize]
    }

    /// Was this frame's press of `a` made on a pad?
    pub fn by_pad(&self, a: Action) -> bool {
        self.by_pad[a as usize]
    }

    /// Is the player on a pad (their latest press was on one)?
    pub fn pad_in_use(&self) -> bool {
        self.pad_last
    }

    pub fn inject(&mut self, a: Action) {
        self.injected = Some(a);
    }

    /// Forget this frame's presses but those of `keep`: they were meant
    /// for a screen over the game (the pause), not for the game.
    pub fn swallow_except(&mut self, keep: &[Action]) {
        for a in Action::ALL {
            if !keep.contains(&a) {
                self.just[a as usize] = false;
            }
        }
    }

    /// The latest press came from a pad, or from a keyboard.
    #[cfg(test)]
    pub fn last_pressed_on_a_pad(&mut self, pad: bool) {
        self.pad_last = pad;
    }

    /// Hold exactly `held` this frame, as `read_devices` would see it (for
    /// tests, which have no keyboard).
    #[cfg(test)]
    pub fn hold(&mut self, held: &[Action]) {
        for a in Action::ALL {
            let i = a as usize;
            let now = held.contains(&a);
            self.just[i] = now && !self.held[i];
            self.held[i] = now;
        }
    }
}

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Actions>()
            .add_systems(PreUpdate, read_devices.after(bevy::input::InputSystems));
    }
}

pub(crate) fn read_devices(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut actions: ResMut<Actions>,
) {
    let injected = actions.injected.take();
    for a in Action::ALL {
        let i = a as usize;
        let was_held = actions.held[i];
        let mut held = a.keys().iter().any(|k| keys.pressed(*k));
        let mut just = a.keys().iter().any(|k| keys.just_pressed(*k));
        let typed = injected == Some(a)
            || a.keys().iter().any(|&k| {
                keys.just_pressed(k) && !android::from_pad(k, cfg!(target_os = "android"))
            });
        for pad in &gamepads {
            held |= a.buttons().iter().any(|b| pad.pressed(*b));
            just |= a.buttons().iter().any(|b| pad.just_pressed(*b));
            if let Some((axis, sign)) = a.stick() {
                let v = pad.get(axis).unwrap_or(0.0) * sign;
                held |= v > STICK_PRESS || (was_held && v > STICK_RELEASE);
            }
        }
        if injected == Some(a) {
            held = true;
            just = true;
        }
        actions.just[i] = just || (held && !was_held);
        actions.held[i] = held;
        // Not typed on the keyboard: it came from a pad's button or stick.
        actions.by_pad[i] = actions.just[i] && !typed;
        if actions.just[i] {
            actions.pad_last = actions.by_pad[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_name_the_real_buttons() {
        assert_eq!(Action::Restart.label(false), "R");
        assert_eq!(Action::Restart.label(true), "SELECT");
        assert_eq!(Action::Map.label(false), "TAB");
        assert_eq!(Action::Map.label(true), "LT");
        assert_eq!(Action::Pause.label(false), "ESC");
        assert_eq!(Action::Item1.label(false), "1");
        // Every action a hint might name has a name on the keyboard, and no
        // name on a pad that has no button for it.
        for a in Action::ALL {
            assert!(!["", "?"].contains(&a.label(false)), "{a:?}");
            assert_ne!(a.label(true), "?", "{a:?}");
            assert_eq!(a.label(true).is_empty(), a.buttons().is_empty(), "{a:?}");
        }
    }

    #[test]
    fn a_handhelds_buttons_all_come_from_the_pad() {
        // Its D-pad arrives as the arrow keys: stepping with it must not
        // turn every hint back to the keyboard's letters.
        for key in Action::Forward.keys().iter().chain(Action::TurnLeft.keys()) {
            let arrow = matches!(key, KeyCode::ArrowUp | KeyCode::ArrowLeft);
            assert_eq!(android::from_pad(*key, true), arrow, "{key:?}");
            assert!(!android::from_pad(*key, false), "{key:?}");
        }
        // Whatever a pad's buttons do elsewhere, the handheld's do too.
        for a in Action::ALL {
            let on_the_dpad = a.keys().iter().any(|&k| android::from_pad(k, true));
            assert_eq!(on_the_dpad, !a.buttons().is_empty(), "{a:?}");
        }
    }

    #[test]
    fn swallowed_presses_are_gone_but_kept_ones_stay() {
        let mut actions = Actions::default();
        actions.hold(&[Action::Forward, Action::Pause, Action::Mute]);
        actions.swallow_except(&[Action::Pause, Action::Mute]);
        assert!(!actions.just_pressed(Action::Forward));
        assert!(actions.pressed(Action::Forward), "still held");
        assert!(actions.just_pressed(Action::Pause) && actions.just_pressed(Action::Mute));
    }
}
