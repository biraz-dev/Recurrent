//! Scripted input for headless smoke tests and screenshots. (Not to be
//! confused with auto mode, which plays the game for real.)
//!
//! `ZRPG_SCRIPT="w w e shot d shot quit"` presses one action per tick
//! (`w s a d q e f r`, `t` to change weapons, `1` for the item slot,
//! `z x c b n g` for spells, `v` to shoot, or `auto`, `mute`, `map`, `gear`,
//! `esc`; a new run takes `r r`, as it asks for a second press),
//! idles on `wait`, saves `zrpg-N.png` on `shot`, and exits on `quit`.
//! `slow` runs the game at a twentieth of its speed (steps keep their real
//! pace), to catch quick effects like spells on screen; `fast` undoes it.
//! For the HUD and the hand there are also `help`, `speed:K`, `tick:S`,
//! `levelup`, `stock` and `strike:NAME` (see `looking_step`);
//! `ZRPG_WINDOW=WxH` sets the window's size. Does nothing when the variable
//! is unset.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

use crate::input::{Action, Actions};

const TICK_SECS: f32 = 0.4;

pub struct ScriptPlugin;

impl Plugin for ScriptPlugin {
    fn build(&self, app: &mut App) {
        if let Ok(script) = std::env::var("ZRPG_SCRIPT") {
            let steps = script.split_whitespace().map(str::to_owned).collect();
            app.insert_resource(Script {
                steps,
                timer: Timer::from_seconds(TICK_SECS, TimerMode::Repeating),
                shots: 0,
            })
            .add_systems(Update, tick);
        }
    }
}

#[derive(Resource)]
struct Script {
    steps: VecDeque<String>,
    timer: Timer,
    shots: u32,
}

#[allow(clippy::too_many_arguments)]
fn tick(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut pilot: ResMut<Script>,
    mut actions: ResMut<Actions>,
    mut exit: MessageWriter<AppExit>,
    mut run: ResMut<crate::Run>,
    mut card: ResMut<crate::controls::ControlsCard>,
    mut hands: ResMut<crate::weapon_view::WeaponView>,
) {
    if !pilot.timer.tick(time.delta()).just_finished() {
        return;
    }
    let Some(step) = pilot.steps.pop_front() else {
        return;
    };
    let action = match step.as_str() {
        "w" => Action::Forward,
        "s" => Action::Back,
        "a" => Action::StrafeLeft,
        "d" => Action::StrafeRight,
        "q" => Action::TurnLeft,
        "e" => Action::TurnRight,
        "f" => Action::Attack,
        "t" => Action::Swap,
        "auto" => Action::Auto,
        "mute" => Action::Mute,
        "map" => Action::Map,
        "1" => Action::Item1,
        "z" => Action::Spell1,
        "x" => Action::Spell2,
        "c" => Action::Spell3,
        "b" => Action::Spell4,
        "n" => Action::Spell5,
        "g" => Action::Spell6,
        "gear" => Action::Gear,
        "v" => Action::Shoot,
        "r" => Action::Restart,
        "esc" => Action::Pause,
        "shot" => {
            let path = format!("zrpg-{}.png", pilot.shots);
            info!(
                "script: {path} at {:?} facing {:?}",
                run.player.pos, run.player.facing
            );
            pilot.shots += 1;
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
            return;
        }
        "wait" => return,
        "slow" | "fast" => {
            virtual_time.set_relative_speed(if step == "slow" { 0.05 } else { 1.0 });
            return;
        }
        "quit" => {
            exit.write(AppExit::Success);
            return;
        }
        other => {
            if let Some(name) = other.strip_prefix("strike:") {
                hands.choose(name);
            } else if !looking_step(other, &mut pilot, &mut virtual_time, &mut run, &mut card) {
                warn!("script: unknown step {other:?}");
            }
            return;
        }
    };
    actions.inject(action);
}

/// Steps for looking at the HUD and the hand: `help` shows or hides the
/// controls card; `speed:K` runs the game at K times its speed and `tick:S`
/// takes a step every S seconds of real time (so `speed:0.075` shoots a
/// swing every 30 ms of game time); `levelup` offers an ability; `stock`
/// puts potions in the belt, gold in the purse and half a level in the XP
/// line, and spends some Health and Chi. (`strike:NAME`, handled by the
/// caller, makes the next swing that attack, as `weapon_view` names them.)
fn looking_step(
    step: &str,
    pilot: &mut Script,
    time: &mut Time<Virtual>,
    run: &mut crate::Run,
    card: &mut crate::controls::ControlsCard,
) -> bool {
    if let Some(k) = step.strip_prefix("speed:").and_then(|k| k.parse().ok()) {
        time.set_relative_speed(k);
    } else if let Some(s) = step.strip_prefix("tick:").and_then(|s| s.parse().ok()) {
        pilot
            .timer
            .set_duration(std::time::Duration::from_secs_f32(s));
    } else {
        match step {
            "help" => card.toggle(),
            "levelup" => {
                run.player.level += 1;
                run.pending.push(zrpg_core::Perk::ALL[..3].to_vec());
            }
            "stock" => {
                let p = &mut run.player;
                for _ in 0..2 {
                    p.bag.add(zrpg_core::Item::HealthPotion);
                }
                p.gold += 37;
                p.xp = p.xp_needed() / 2;
                p.hp = p.max_hp * 2 / 3;
                p.energy = p.max_energy * 0.6;
            }
            _ => return false,
        }
    }
    true
}
