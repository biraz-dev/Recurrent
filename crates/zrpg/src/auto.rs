//! Auto mode: the game plays itself, using the bot in `zrpg_core::auto`
//! (with the sword: see `weapon_view`). Toggle with P (gamepad: Y / North).
//! Pressing any key that plays (a move, an attack, a change of weapon, a
//! spell, the bow or the belt) takes control back; the map, the equipment
//! screen, sound and the controls card do not. Start in auto mode with
//! `--auto`, `ZRPG_AUTO=1`, or `?auto` in the page URL on the web.

use bevy::prelude::*;

use crate::input::{Action, Actions};
use crate::{Frame, platform};

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoMode(pub bool);

/// Actions that mean "I'll play now" (the AUTO label says any key).
const TAKE_OVER: [Action; 16] = [
    Action::Forward,
    Action::Back,
    Action::StrafeLeft,
    Action::StrafeRight,
    Action::TurnLeft,
    Action::TurnRight,
    Action::Attack,
    Action::Swap,
    Action::Shoot,
    Action::Item1,
    Action::Spell1,
    Action::Spell2,
    Action::Spell3,
    Action::Spell4,
    Action::Spell5,
    Action::Spell6,
];

pub struct AutoPlugin;

impl Plugin for AutoPlugin {
    fn build(&self, app: &mut App) {
        // A resumed run may already have set it.
        if !app.world().contains_resource::<AutoMode>() {
            app.insert_resource(AutoMode(platform::auto_requested()));
        }
        app.add_systems(Update, toggle.before(Frame::Command));
    }
}

pub fn toggle(
    actions: Res<Actions>,
    sheet: Res<crate::equipment::Sheet>,
    mut auto: ResMut<AutoMode>,
) {
    if actions.just_pressed(Action::Auto) {
        auto.0 = !auto.0;
        info!("auto mode {}", if auto.0 { "on" } else { "off" });
    } else if auto.0
        // Browsing the equipment screen isn't taking over.
        && !sheet.is_open()
        && TAKE_OVER.iter().any(|a| actions.just_pressed(*a))
    {
        auto.0 = false;
        info!("auto mode off: player took over");
    }
}
