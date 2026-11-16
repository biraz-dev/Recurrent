//! Auto mode: the game plays itself, using the bot in `zrpg_core::auto`
//! (with the sword: see `weapon_view`). Toggle with P (gamepad: Y / North).
//! Pressing any key that plays (a move, an attack, a change of weapon, a
//! spell, the bow or the belt) takes control back; the map, the equipment
//! screen, sound and the controls card do not. Start in auto mode with
//! `--auto`, `ZRPG_AUTO=1`, or `?auto` in the page URL on the web.
//!
//! The bot decides once a frame, and its command arrives as the very key a
//! player would press for it ([`Bot::presses`]): each system that answers
//! that key (moving, swinging, casting, shooting, drinking) answers the bot
//! in the same way, so nothing it asks for is left undone.

use bevy::prelude::*;
use zrpg_core::{Command, Step, Turn};

use crate::input::{Action, Actions};
use crate::{Frame, Run, platform};

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoMode(pub bool);

/// The bot's command this frame (none when it waits, when you play, or
/// while the world holds).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bot(pub Option<Command>);

impl Bot {
    /// Does the bot press `a` this frame?
    pub fn presses(&self, a: Action) -> bool {
        self.0.and_then(press_for) == Some(a)
    }
}

/// The key a player presses to give `cmd`. Going through the way on is
/// Forward: the bot walks into the arch as a player does. Choosing an
/// ability needs none (the picker never opens in auto mode).
pub fn press_for(cmd: Command) -> Option<Action> {
    Some(match cmd {
        Command::Step(Step::Forward) => Action::Forward,
        Command::Step(Step::Back) => Action::Back,
        Command::Step(Step::StrafeLeft) => Action::StrafeLeft,
        Command::Step(Step::StrafeRight) => Action::StrafeRight,
        Command::Turn(Turn::Left) => Action::TurnLeft,
        Command::Turn(Turn::Right) => Action::TurnRight,
        Command::Attack => Action::Attack,
        Command::Cast(spell) => Action::SPELLS[spell.index()],
        Command::Shoot => Action::Shoot,
        Command::Swap => Action::Swap,
        Command::UseItem(item) => Action::ITEMS[item.index()],
        Command::Descend => Action::Forward,
        Command::Choose(_) => return None,
    })
}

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
        app.init_resource::<Bot>()
            .add_systems(Update, toggle.before(Frame::Command))
            .add_systems(
                Update,
                think
                    .after(toggle)
                    .after(crate::equipment::drive)
                    .before(Frame::Command),
            );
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

/// The bot's turn to decide, before anything answers presses.
pub fn think(auto: Res<AutoMode>, hold: crate::Hold, run: Res<Run>, mut bot: ResMut<Bot>) {
    // Come through an arch, it waits for the new area to be in view (its
    // residents wait too: `Game::still`), so it never strikes first unseen.
    let playing = auto.0 && !hold.holds_the_game() && run.player.is_alive() && !run.still;
    let next = if playing {
        zrpg_core::auto::next_command(&run)
    } else {
        None
    };
    if bot.0 != next {
        bot.0 = next;
    }
}

#[cfg(test)]
mod tests {
    use zrpg_core::archery::Missile;
    use zrpg_core::{Enemy, EnemyKind, EnemyState, Event, Game, GridPos, Item, Spell};

    use super::*;
    use crate::testing::{self, Seen};

    #[test]
    fn every_bot_command_has_the_key_a_player_would_press() {
        let moves = [
            Command::Step(Step::Forward),
            Command::Step(Step::Back),
            Command::Step(Step::StrafeLeft),
            Command::Step(Step::StrafeRight),
            Command::Turn(Turn::Left),
            Command::Turn(Turn::Right),
        ];
        for cmd in moves {
            let key = press_for(cmd).expect("a key");
            assert_eq!(crate::view::command_for(key), Some(cmd), "{cmd:?}");
        }
        for (i, spell) in Spell::ALL.into_iter().enumerate() {
            assert_eq!(press_for(Command::Cast(spell)), Some(Action::SPELLS[i]));
        }
        for (i, item) in Item::ALL.into_iter().enumerate() {
            assert_eq!(press_for(Command::UseItem(item)), Some(Action::ITEMS[i]));
        }
        assert_eq!(press_for(Command::Attack), Some(Action::Attack));
        assert_eq!(press_for(Command::Shoot), Some(Action::Shoot));
        assert_eq!(press_for(Command::Swap), Some(Action::Swap));
        assert_eq!(press_for(Command::Descend), Some(Action::Forward));
        assert_eq!(
            Bot(Some(Command::Shoot)).presses(Action::Shoot),
            !Bot(None).presses(Action::Shoot)
        );
    }

    /// A corridor along y = 1, the player at x = 2 facing east, the way on
    /// out of the way at x = 10.
    fn corridor() -> Game {
        testing::corridor(10)
    }

    fn auto_app(game: Game) -> bevy::app::App {
        let mut app = testing::app(game);
        app.insert_resource(AutoMode(true));
        app
    }

    fn seen(app: &bevy::app::App) -> &[Event] {
        &app.world().resource::<Seen>().0
    }

    #[test]
    fn the_bot_waits_for_a_new_area_to_come_into_view() {
        // Through an arch, a creature in reach: while the area is still
        // coming into view the bot does nothing (it never strikes first
        // at what it cannot see yet); once in view it plays.
        let mut g = corridor();
        g.player.pos = g.floor.stairs;
        g.player.facing = g.floor.stairs_dir;
        let mut app = auto_app(g);
        let mut frames = 0;
        while app.world().resource::<Run>().depth == 1 {
            testing::frame(&mut app, &[]);
            frames += 1;
            assert!(frames < 300, "never went through");
        }
        let mut run = app.world_mut().resource_mut::<Run>();
        let ahead = run.player.pos + run.player.facing;
        run.enemies = vec![Enemy::of_kind(9, ahead, EnemyKind::Undead)];
        let from = seen(&app).len();
        while app.world().resource::<Run>().still {
            testing::frame(&mut app, &[]);
            if app.world().resource::<Run>().still {
                assert_eq!(*app.world().resource::<Bot>(), Bot(None));
            }
            frames += 1;
            assert!(frames < 600, "never came into view");
        }
        assert!(
            !seen(&app)[from..]
                .iter()
                .any(|e| matches!(e, Event::Swung { .. } | Event::SpellCast { .. })),
            "struck before the area was in view"
        );
        testing::run_for(&mut app, &[], 0.5);
        assert!(app.world().resource::<Bot>().0.is_some() || seen(&app).len() > from);
    }

    #[test]
    fn a_hurt_bot_drinks_and_carries_on() {
        let mut g = corridor();
        g.player.hp = 3;
        g.player.bag.add(Item::HealthPotion);
        let mut app = auto_app(g);
        testing::frame(&mut app, &[]);
        let run = app.world().resource::<Run>();
        assert_eq!(run.player.bag.count(Item::HealthPotion), 0, "drank it");
        assert!(run.player.hp > 3);
        assert!(seen(&app).contains(&Event::ItemUsed {
            item: Item::HealthPotion
        }));
        // Then it walks on: it doesn't stand there wanting to drink.
        testing::run_for(&mut app, &[], 1.0);
        let run = app.world().resource::<Run>();
        assert_ne!(run.player.pos, GridPos::new(2, 1), "moved on");
    }

    #[test]
    fn the_bot_casts_and_shoots_at_what_comes_down_the_line() {
        let mut g = corridor();
        let mut knight = Enemy::of_kind(1, GridPos::new(7, 1), EnemyKind::DemonKnight);
        knight.state = EnemyState::Chasing;
        g.enemies = vec![knight];
        let mut app = auto_app(g);
        testing::run_for(&mut app, &[], 1.0);
        let events = seen(&app);
        let cast = events.iter().any(|e| matches!(e, Event::SpellCast { .. }));
        let shot = events.iter().any(|e| {
            matches!(
                e,
                Event::Launched {
                    missile: Missile::Arrow,
                    ..
                }
            )
        });
        assert!(cast, "cast something: {events:?}");
        assert!(shot, "loosed an arrow: {events:?}");
    }

    /// Something the player (here, the bot) did, as opposed to what was
    /// done to it.
    fn acted(e: &Event) -> bool {
        matches!(
            e,
            Event::Moved { .. }
                | Event::Turned { .. }
                | Event::Bumped { .. }
                | Event::Swung { .. }
                | Event::Exhausted
                | Event::SpellCast { .. }
                | Event::SpellFizzled { .. }
                | Event::Launched { .. }
                | Event::OutOfArrows
                | Event::ItemUsed { .. }
                | Event::ItemRefused { .. }
                | Event::Descended { .. }
        )
    }

    #[test]
    fn the_bot_never_stalls_on_a_real_floor() {
        // Seeded floors with their creatures, played through the same
        // systems as the game: the bot never stands still for long, not
        // even while it is being hit, and it does cast, shoot or drink.
        let mut magic = 0usize;
        for seed in [1u64, 2, 3, 4, 5, 6] {
            let mut app = auto_app(Game::new(seed));
            let (mut idle, mut longest) = (0.0f32, 0.0f32);
            for _ in 0..(40.0 / testing::DT) as usize {
                let before = app.world().resource::<Seen>().0.len();
                testing::frame(&mut app, &[]);
                if !app.world().resource::<Run>().player.is_alive() {
                    break;
                }
                let new = &app.world().resource::<Seen>().0[before..];
                idle = if new.iter().any(acted) {
                    0.0
                } else {
                    idle + testing::DT
                };
                longest = longest.max(idle);
                magic += new
                    .iter()
                    .filter(|e| {
                        matches!(
                            e,
                            Event::SpellCast { .. }
                                | Event::Launched { .. }
                                | Event::ItemUsed { .. }
                        )
                    })
                    .count();
            }
            assert!(longest < 4.0, "seed {seed}: stood still for {longest:.1} s");
        }
        assert!(magic > 0, "never cast, shot or drank");
    }
}
