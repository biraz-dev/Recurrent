//! The weapons in hand, frame by frame:
//! `cargo run -p zrpg --example armory -- --shots DIR`.
//!
//! A run of takes, each on a floor of its own: every attack of the sword
//! and the gilded scepter swung at the air, the psionic blade's swing, a
//! blow landing on a creature (with its hit-stop), a blow during its
//! wind-up (a stagger), a killing blow, a change of weapons, a shot of the
//! bow, and the scepter at rest and mid-swing in a stage, the ruins and a
//! dream. Every frame is a sixtieth of a second, however long it takes to
//! draw, so the pictures fall on the same frames every run. With
//! `--shots DIR`, each take saves `NAME-fNNN.png` there, NNN counting
//! frames from its action (the press); it ends after the last take.
//! `--only a,b` plays just the takes whose names contain one of those.
//! `--seed N` (default 5) picks the run (how the stage is dressed, and the
//! sequence of attacks). `--stage NAME` (default crypt; e.g. tombs) picks
//! the stage the takes not set in a named place are played in.
//! `ZRPG_WINDOW=WxH` sets the window's size: at
//! 320x240 a picture is the canvas, pixel for pixel.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use zrpg::weapon_view::{PSIONIC_FORM, SCEPTER, SWORD, WEAPONS, Weapon, WeaponView};
use zrpg::{Frame, GameEvent, Run};
use zrpg_core::dungeon::{GenParams, Slot, slot};
use zrpg_core::{
    Command, Enemy, EnemyKind, EnemyState, Event, Facing, Floor, Gear, GridPos, Map, Theme,
};

/// Frames a second.
const FPS: f32 = 60.0;
/// The action comes this long into a take, once the floor has faded in.
const ACTION_AT: f32 = 1.0;
/// Frozen: no core AI between the staged moves.
const FROZEN: EnemyState = EnemyState::Recover { left: 1.0e9 };

/// What happens at the action.
#[derive(Clone, Copy, Debug)]
enum Action {
    /// Swing, playing this attack.
    Attack(&'static str),
    /// The psionic blade swings its last, playing this attack.
    Blade(&'static str),
    Swap,
    Shoot,
    /// Nothing: a picture of the hands at rest.
    Rest,
}

/// How the creature ahead stands, if there is one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Foe {
    /// Still, taking the blow.
    Still,
    /// Winding up when the blow lands, so it staggers.
    WindingUp,
    /// Still, and one blow kills it.
    Frail,
}

struct Take {
    name: String,
    floor: Floor,
    at: GridPos,
    facing: Facing,
    /// What is in the right hand.
    gear: Gear,
    foe: Option<Foe>,
    action: Action,
    /// Pictures, in frames from the action: from, to, every so many.
    frames: (i32, i32, i32),
}

#[derive(Resource)]
struct Armory {
    takes: Vec<Take>,
    next: usize,
    /// Frames into the take.
    frame: Option<i32>,
    shots: Option<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let seed: u64 = arg("--seed").and_then(|s| s.parse().ok()).unwrap_or(5);
    let only: Option<Vec<String>> =
        arg("--only").map(|list| list.split(',').map(str::to_owned).collect());
    let theme = arg("--stage").map_or(Theme::Crypt, |name| {
        Theme::ALL
            .into_iter()
            .find(|t| format!("{t:?}").eq_ignore_ascii_case(&name))
            .unwrap_or_else(|| panic!("no stage {name:?}: one of {:?}", Theme::ALL))
    });
    if std::env::var("ZRPG_SEED").is_err() {
        // Safety: nothing else is running yet.
        unsafe { std::env::set_var("ZRPG_SEED", seed.to_string()) };
    }
    let mut app = zrpg::app_unsaved();
    // Every frame a sixtieth of a second, however long it takes to draw.
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_secs_f64(1.0 / FPS as f64),
    ));
    let takes = takes(seed, theme)
        .into_iter()
        .filter(|t| {
            only.as_ref()
                .is_none_or(|names| names.iter().any(|n| t.name.contains(n.as_str())))
        })
        .collect();
    app.insert_resource(Armory {
        takes,
        next: 0,
        frame: None,
        shots: arg("--shots"),
    })
    .add_systems(Update, play.in_set(Frame::Command));
    app.run();
}

/// How far you can walk from `p` facing `f`.
fn reach(map: &Map, p: GridPos, f: Facing) -> i32 {
    let (mut at, mut n) = (p, 0);
    while n < 30 && map.can_step(at, f) {
        at = at + f;
        n += 1;
    }
    n
}

/// The first floor of the stage with this theme in the run seeded `seed`.
fn stage(seed: u64, theme: Theme) -> Floor {
    let params = GenParams::default();
    (0..6u32)
        .filter_map(|stage| {
            let want = Slot::Generated(2 + 4 * stage);
            let depth = (2..100).find(|&d| slot(d, &params) == want)?;
            let floor = Floor::for_depth(seed, depth, &params);
            floor
                .stage
                .is_some_and(|s| s.theme == theme)
                .then_some(floor)
        })
        .next()
        .unwrap_or_else(|| Floor::for_depth(seed, 2, &params))
}

/// A take on `floor` from its start, looking down its longest line.
fn take(name: &str, floor: &Floor, action: Action, frames: (i32, i32, i32)) -> Take {
    let at = floor.start;
    let facing = Facing::ALL
        .into_iter()
        .max_by_key(|&f| reach(&floor.map, at, f))
        .unwrap_or(Facing::North);
    Take {
        name: name.to_owned(),
        floor: floor.clone(),
        at,
        facing,
        gear: SWORD.gear,
        foe: None,
        action,
        frames,
    }
}

/// The same take with `weapon` in hand.
fn holding(mut take: Take, weapon: &Weapon) -> Take {
    take.gear = weapon.gear;
    take
}

/// The takes, those not in a named place on the first floor of the stage
/// `theme`.
fn takes(seed: u64, theme: Theme) -> Vec<Take> {
    let crypt = stage(seed, theme);
    let ruins = zrpg_core::ruins::floor();
    let dream = zrpg_core::dream::floor(4);
    let mut out = Vec::new();
    // Every attack of every weapon, at the air, every frame from the press
    // to rest.
    for weapon in &WEAPONS {
        for attack in weapon.attacks {
            out.push(holding(
                take(
                    &format!("{}-{}", weapon.name, attack.name),
                    &crypt,
                    Action::Attack(attack.name),
                    (-2, 48, 1),
                ),
                weapon,
            ));
        }
    }
    // Every cut the psionic blade swings.
    for attack in WEAPONS[PSIONIC_FORM].attacks {
        out.push(take(
            &format!("blade-{}", attack.name),
            &crypt,
            Action::Blade(attack.name),
            (-2, 40, 1),
        ));
    }
    // The blade forms over the scepter, swings, and the scepter is back.
    let first_cut = WEAPONS[PSIONIC_FORM].attacks[0].name;
    out.push(holding(
        take(
            "blade-over-scepter",
            &crypt,
            Action::Blade(first_cut),
            (-32, 40, 4),
        ),
        &SCEPTER,
    ));
    // Blows on a creature: a hit, a stagger, a kill; with each weapon's
    // first attack.
    for weapon in &WEAPONS {
        for (what, foe) in [
            ("hit", Foe::Still),
            ("stagger", Foe::WindingUp),
            ("kill", Foe::Frail),
        ] {
            let mut t = holding(
                take(
                    &format!("{what}-{}", weapon.name),
                    &crypt,
                    Action::Attack(weapon.attacks[0].name),
                    (-4, if what == "kill" { 80 } else { 40 }, 1),
                ),
                weapon,
            );
            t.foe = Some(foe);
            out.push(t);
        }
    }
    out.push(take("swap-to-scepter", &crypt, Action::Swap, (-2, 24, 1)));
    out.push(holding(
        take("swap-to-sword", &crypt, Action::Swap, (-2, 24, 1)),
        &SCEPTER,
    ));
    out.push(take("bow-shot", &crypt, Action::Shoot, (-2, 40, 1)));
    // Each weapon at rest and mid-swing (its last attack) in three places.
    let here = format!("{theme:?}").to_lowercase();
    for (place, floor) in [
        (here.as_str(), &crypt),
        ("ruins", &ruins),
        ("dream", &dream),
    ] {
        for weapon in &WEAPONS {
            out.push(holding(
                take(
                    &format!("{}-{place}-rest", weapon.name),
                    floor,
                    Action::Rest,
                    (0, 0, 1),
                ),
                weapon,
            ));
        }
        let last = SCEPTER.attacks[SCEPTER.attacks.len() - 1];
        out.push(holding(
            take(
                &format!("scepter-{place}-{}", last.name),
                floor,
                Action::Attack(last.name),
                (5, 7, 1),
            ),
            &SCEPTER,
        ));
    }
    out
}

fn play(
    mut commands: Commands,
    mut armory: ResMut<Armory>,
    mut run: ResMut<Run>,
    mut hands: ResMut<WeaponView>,
    mut events: MessageWriter<GameEvent>,
    mut exit: MessageWriter<AppExit>,
) {
    let index = armory.next;
    let Some(take) = armory.takes.get(index) else {
        if armory.shots.is_some() {
            exit.write(AppExit::Success);
        }
        return;
    };
    let frame = armory.frame.map_or(0, |f| f + 1);
    // The first take waits longer: a fresh app is still building its
    // pipelines for its first frames.
    let at = if index == 0 {
        ACTION_AT + 3.0
    } else {
        ACTION_AT
    };
    let action = (at * FPS) as i32;
    let (name, foe, gear) = (take.name.clone(), take.foe, take.gear);
    let ahead = take.at + take.facing;
    let mut out = Vec::new();
    if frame == 0 {
        // A fresh floor number: the game rebuilds the level, snaps the
        // camera to the player and stands up the creatures.
        run.depth = 3000 + index as u32;
        run.floor = take.floor.clone();
        run.player.pos = take.at;
        run.player.facing = take.facing;
        run.drops.clear();
        run.flights.clear();
        run.enemies = match foe {
            Some(foe) => {
                let mut e = Enemy::of_kind(1, ahead, EnemyKind::Undead);
                e.hp = if foe == Foe::Frail { 1 } else { 1000 };
                e.state = FROZEN;
                vec![e]
            }
            None => Vec::new(),
        };
        let kit = &mut run.player.equipment;
        if kit.get(zrpg_core::Slot::RightHand) != Some(gear) {
            kit.swap_weapons();
        }
        info!("armory: {name} at {:?} facing {:?}", take.at, take.facing);
    }
    // Everyone stays put and well, ready to swing, shoot and change.
    let p = &mut run.player;
    p.max_hp = 9999;
    p.hp = 9999;
    p.energy = p.max_energy;
    p.arrows = p.arrows.max(5);
    // The psionic blade forms half a second before its last swing, which
    // it then swings; after that it is the core's to fade.
    match take.action {
        Action::Blade(_) if frame >= action - 30 && frame < action => p.blade = 1,
        Action::Blade(_) => {}
        _ => p.blade = 0,
    }
    for e in run.enemies.iter_mut() {
        if !e.is_winding_up() && !matches!(e.state, EnemyState::Recover { left } if left < 10.0) {
            e.state = FROZEN;
        }
    }
    // The creature rears up a little before the blow, to be caught in it.
    let wind_up = EnemyKind::Undead.stats().wind_up;
    if foe == Some(Foe::WindingUp) && frame == action - (wind_up * 0.6 * FPS) as i32 {
        if let Some(e) = run.enemies.first_mut() {
            e.state = EnemyState::WindUp { left: wind_up };
        }
        out.push(Event::EnemyWindUp { id: 1 });
    }
    if frame == action {
        run.player.attack_cooldown = 0.0;
        run.player.bow_cooldown = 0.0;
        match take.action {
            Action::Attack(name) | Action::Blade(name) => {
                hands.choose(name);
                run.apply(Command::Attack, &mut out);
            }
            Action::Swap => run.apply(Command::Swap, &mut out),
            Action::Shoot => run.apply(Command::Shoot, &mut out),
            Action::Rest => {}
        }
    }
    // A staged kill on a deep floor number would bank dozens of level-ups,
    // and the picker would cover the view: the pictures stay at level 1.
    run.pending.clear();
    run.player.level = 1;
    run.player.xp = 0;
    events.write_batch(out.into_iter().map(GameEvent));

    let (from, to, every) = take.frames;
    let since = frame - action;
    if let Some(dir) = armory.shots.clone()
        && since >= from
        && since <= to
        && (since - from) % every == 0
    {
        let path = format!("{dir}/{name}-f{since:+04}.png").replace('+', "");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    armory.frame = Some(frame);
    if since >= to + 6 {
        armory.next += 1;
        armory.frame = None;
    }
}
