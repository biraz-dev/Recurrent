//! Auto mode: a small bot that plays through the same [`Command`]s a player
//! issues. It keeps no memory (every call looks at the game afresh), so it can
//! be switched on or off at any moment, and the front-end can ask as often as
//! it likes.
//!
//! The bot's habits, in priority order:
//! 0. Drink a potion when badly hurt; cast lightning when it pays (see
//!    [`spell_to_cast`]); loose an arrow at something coming down the line
//!    ahead.
//! 1. In the way-on cell: face its arch, then go through (the front-end
//!    walks it in with the Forward key, as a player does).
//! 2. Enemy next to it: face it and swing. When the enemy winds up, hit it to
//!    stagger it, or step out of reach if a swing isn't ready.
//! 3. Healthy and an enemy is awake: go and fight it.
//! 4. Gold lying a few steps away: go and pick it up (unless the bag and
//!    quiver have no room for what lies there).
//! 5. Otherwise: walk the shortest way to the way on, facing where it
//!    walks.

use crate::enemy::Enemy;
use crate::game::{Command, Game};
use crate::grid::{Facing, GridPos, Step, Turn};
use crate::items::Item;
use crate::spells::Spell;

/// Below this share of max Health the bot stops seeking fights and heads
/// for the way on: each new area heals.
const CAUTIOUS_HEALTH: f32 = 0.4;
/// The bot detours for gold at most this many steps away.
const GOLD_DETOUR: u32 = 8;

/// The next command, or `None` to wait (for a cooldown, Energy, or a safer
/// moment).
pub fn next_command(game: &Game) -> Option<Command> {
    let p = &game.player;
    if !p.is_alive() {
        return None;
    }
    if let Some(item) = item_to_use(game) {
        return Some(Command::UseItem(item));
    }
    if game.on_stairs() {
        let (facing, through) = (p.facing, game.floor.stairs_dir);
        if facing != through {
            return Some(Command::Turn(turn_toward(facing, through)));
        }
        return Some(Command::Descend);
    }
    if let Some(spell) = spell_to_cast(game) {
        return Some(Command::Cast(spell));
    }
    if worth_a_shot(game) {
        return Some(Command::Shoot);
    }
    let map = &game.floor.map;
    if let Some(enemy) = game.enemies.iter().find(|e| map.within_reach(e.pos, p.pos)) {
        return fight(game, enemy);
    }
    let healthy = p.hp as f32 >= p.max_hp as f32 * CAUTIOUS_HEALTH;
    let quarry = game
        .enemies
        .iter()
        .filter(|e| e.state != crate::enemy::EnemyState::Dormant)
        .min_by_key(|e| e.pos.manhattan(p.pos));
    let near_gold = || {
        let dist = map.distances(p.pos);
        game.drops
            .iter()
            // Loot it has no room for would only lure it back and forth.
            .filter(|d| p.can_take_from(d))
            .filter_map(|d| dist[map.index(d.pos)].map(|n| (n, d.pos)))
            // Loot under its own feet is already as close as it gets.
            .filter(|&(n, _)| n > 0 && n <= GOLD_DETOUR)
            .min_by_key(|&(n, _)| n)
            .map(|(_, pos)| pos)
    };
    let target = match quarry {
        Some(e) if healthy => e.pos,
        _ => near_gold().unwrap_or(game.floor.stairs),
    };
    walk_toward(game, target)
}

/// Heal below this share of max Health, if there is a potion.
const HEAL_BELOW: f32 = 0.45;

/// An item worth using right now: a potion when badly hurt.
fn item_to_use(game: &Game) -> Option<Item> {
    let p = &game.player;
    let hurt = (p.hp as f32) < p.max_hp as f32 * HEAL_BELOW;
    (hurt && p.bag.count(Item::HealthPotion) > 0).then_some(Item::HealthPotion)
}

/// A spell worth casting right now, keeping Chi for a swing: lightning
/// where it strikes two or more, the psionic blade with a foe close by, a
/// hammer (or a spark barrage, with Chi to spare) down the line at
/// something coming, and Spark at something coming from ahead.
fn spell_to_cast(game: &Game) -> Option<Spell> {
    let p = &game.player;
    let affordable =
        |s: Spell| p.spell_cooldowns[s.index()] <= 0.0 && p.energy >= s.cost() + p.attack_cost();
    let awake = |id| {
        game.enemies
            .iter()
            .any(|e| e.id == id && e.state != crate::enemy::EnemyState::Dormant)
    };
    let woke = |e: &&Enemy| e.state != crate::enemy::EnemyState::Dormant;
    // The blade swings for free, so it needs only its own price; but a
    // blow being wound up next to it must be answered first.
    let blade = Spell::PsionicBlade;
    let threatened = game
        .enemies
        .iter()
        .any(|e| e.is_winding_up() && game.floor.map.within_reach(e.pos, p.pos));
    if p.blade == 0
        && !threatened
        && p.spell_cooldowns[blade.index()] <= 0.0
        && p.energy >= blade.cost()
        && game
            .enemies
            .iter()
            .filter(woke)
            .any(|e| e.pos.manhattan(p.pos) <= 2)
    {
        return Some(blade);
    }
    let coming = game
        .arrow_target()
        .filter(woke)
        .is_some_and(|e| e.pos.manhattan(p.pos) >= 2);
    if coming {
        let hammer = Spell::MagicHammer;
        if affordable(hammer) && game.hammers_out() < crate::spells::tuning::HAMMERS {
            return Some(hammer);
        }
        let barrage = Spell::SparkBarrage;
        if affordable(barrage) && p.energy >= p.max_energy * 0.6 {
            return Some(barrage);
        }
    }
    for spell in [Spell::ChainLightning, Spell::LightningBolt] {
        if affordable(spell) && game.spell_targets(spell).0.len() >= 2 {
            return Some(spell);
        }
    }
    let (spark, _) = game.spell_targets(Spell::Spark);
    let near = |id| {
        game.enemies
            .iter()
            .any(|e| e.id == id && e.pos.manhattan(p.pos) >= 2)
    };
    (affordable(Spell::Spark) && spark.first().is_some_and(|&id| awake(id) && near(id)))
        .then_some(Spell::Spark)
}

/// Something awake straight ahead and not yet in reach, a bow and an arrow.
fn worth_a_shot(game: &Game) -> bool {
    let p = &game.player;
    p.arrows > 0
        && p.bow_cooldown <= 0.0
        && p.equipment.get(crate::equipment::Slot::Bow).is_some()
        && game.arrow_target().is_some_and(|e| {
            e.state != crate::enemy::EnemyState::Dormant && e.pos.manhattan(p.pos) >= 2
        })
}

fn fight(game: &Game, enemy: &Enemy) -> Option<Command> {
    let p = &game.player;
    let dir = direction_between(p.pos, enemy.pos)?;
    let facing = p.facing == dir;
    if enemy.is_winding_up() && !p.can_attack() {
        // No swing ready to interrupt the blow: get out of reach.
        if let Some(step) = dodge(game, enemy) {
            return Some(Command::Step(step));
        }
    }
    if !facing {
        return Some(Command::Turn(turn_toward(p.facing, dir)));
    }
    p.can_attack().then_some(Command::Attack)
}

/// A step that leaves `enemy`'s reach, preferring to back away.
fn dodge(game: &Game, enemy: &Enemy) -> Option<Step> {
    let p = &game.player;
    [
        Step::Back,
        Step::StrafeLeft,
        Step::StrafeRight,
        Step::Forward,
    ]
    .into_iter()
    .find(|step| {
        let dir = step.world_dir(p.facing);
        let to = p.pos + dir;
        game.floor.map.can_step(p.pos, dir)
            && game.enemy_at(to).is_none()
            && to.manhattan(enemy.pos) >= 2
    })
}

fn walk_toward(game: &Game, target: GridPos) -> Option<Command> {
    let p = &game.player;
    let map = &game.floor.map;
    let dist = map.distances(target);
    let here = dist[map.index(p.pos)]?;
    // Any neighbour one step closer will do; trying straight ahead first
    // keeps the bot from turning more than it needs to.
    let dir = [p.facing, p.facing.left(), p.facing.right(), p.facing.back()]
        .into_iter()
        .find(|&d| {
            map.can_step(p.pos, d) && dist[map.index(p.pos + d)].is_some_and(|n| n < here)
        })?;
    if dir != p.facing {
        return Some(Command::Turn(turn_toward(p.facing, dir)));
    }
    let next = p.pos + dir;
    // Never walk back into reach of a blow that is about to land.
    let threatened = game
        .enemies
        .iter()
        .any(|e| e.is_winding_up() && e.pos.manhattan(next) <= 1);
    (!threatened).then_some(Command::Step(Step::Forward))
}

fn direction_between(from: GridPos, to: GridPos) -> Option<Facing> {
    Facing::ALL.into_iter().find(|&d| from + d == to)
}

/// The quicker way round; a half turn goes left.
fn turn_toward(facing: Facing, dir: Facing) -> Turn {
    if facing.right() == dir {
        Turn::Right
    } else {
        Turn::Left
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;
    use crate::game::Event;

    const DT: f32 = 1.0 / 60.0;
    /// Roughly the front-end's animation times: moves take time, swings don't.
    const STEP_SECS: f32 = 0.16;
    const TURN_SECS: f32 = 0.13;
    /// The walk through an arch, as the front-end's `arch::Grade` paces it:
    /// within a place a 0.2 s glide, then the field holds 0.05 s and clears
    /// in 0.25; into a new place a 0.12 s beat and a 0.6 s glide, then 0.05
    /// and 0.6. The glide is spent on the old floor (blows miss once it has
    /// begun); the rest on the new one, where nothing stands within four
    /// steps.
    fn crossing_secs(g: &Game) -> (f32, f32) {
        let next = crate::dungeon::whereabouts(g.run_seed, g.depth + 1, &g.params);
        if next == Some(g.floor.whereabouts()) {
            (0.2, 0.05 + 0.25)
        } else {
            (0.12 + 0.6, 0.05 + 0.6)
        }
    }

    #[derive(Debug, Default)]
    struct Outcome {
        depth: u32,
        died: bool,
        kills: u32,
        /// Longest stretch (seconds) without moving, turning or fighting.
        longest_idle: f32,
        /// The gauntlets' heavy blows that landed, and creatures shoved.
        heavies: u32,
        shoves: u32,
    }

    /// Let the bot play `seconds` of game time, pacing commands like the
    /// front-end does.
    fn play(seed: u64, seconds: f32) -> Outcome {
        play_from(Game::new(seed), seconds)
    }

    fn play_from(mut g: Game, seconds: f32) -> Outcome {
        let mut out = Vec::new();
        let (mut busy, mut idle, mut t) = (0.0f32, 0.0f32, 0.0f32);
        let mut outcome = Outcome::default();
        while t < seconds {
            match next_command(&g) {
                Some(Command::Attack) => g.apply(Command::Attack, &mut out),
                Some(Command::Descend) if busy <= 0.0 => {
                    let (glide, after) = crossing_secs(&g);
                    assert!(g.begin_crossing(), "goes through facing the arch");
                    let mut left = glide;
                    while left > 0.0 && g.player.is_alive() {
                        g.tick(DT, &mut out);
                        left -= DT;
                        t += DT;
                    }
                    g.apply(Command::Descend, &mut out);
                    busy = after;
                }
                Some(cmd) if busy <= 0.0 => {
                    g.apply(cmd, &mut out);
                    busy = match cmd {
                        Command::Turn(_) => TURN_SECS,
                        _ => STEP_SECS,
                    };
                }
                _ => {}
            }
            g.tick(DT, &mut out);
            let active = out
                .iter()
                .any(|e| !matches!(e, Event::EnemyNoticed { .. } | Event::EnemyMoved { .. }));
            idle = if active { 0.0 } else { idle + DT };
            outcome.longest_idle = outcome.longest_idle.max(idle);
            outcome.kills += out
                .iter()
                .filter(|e| matches!(e, Event::EnemyDied { .. }))
                .count() as u32;
            for e in &out {
                match e {
                    Event::Punched {
                        blow: crate::fists::Blow::Heavy,
                        met: crate::fists::Met::Creature,
                        ..
                    } => outcome.heavies += 1,
                    Event::KnockedBack { .. } => outcome.shoves += 1,
                    _ => {}
                }
            }
            out.clear();
            busy -= DT;
            t += DT;
            if !g.player.is_alive() {
                outcome.died = true;
                break;
            }
        }
        outcome.depth = g.depth;
        outcome
    }

    #[test]
    fn bot_makes_steady_progress() {
        let runs: Vec<Outcome> = (0..60).map(|seed| play(seed, 90.0)).collect();
        for (seed, o) in runs.iter().enumerate() {
            // Never stands around: something happens at least every few seconds.
            assert!(
                o.longest_idle < 4.0,
                "seed {seed}: idle for {:.1}s",
                o.longest_idle
            );
            assert!(
                o.depth >= 2 || o.died,
                "seed {seed}: never left floor 1: {o:?}"
            );
        }
        let deaths = runs.iter().filter(|o| o.died).count();
        let depth: u32 = runs.iter().map(|o| o.depth).sum();
        let kills: u32 = runs.iter().map(|o| o.kills).sum();
        std::println!(
            "bot: {deaths} deaths, {depth} floors, {kills} kills over {} runs",
            runs.len()
        );
        // A competent player, not a perfect one.
        assert!(
            deaths * 4 <= runs.len(),
            "too many deaths: {deaths}/{}",
            runs.len()
        );
        assert!(
            depth as usize >= runs.len() * 5,
            "too shallow: {depth} total floors"
        );
        assert!(kills > 0);
    }

    #[test]
    fn bot_fights_with_the_gauntlets() {
        // The same runs with the gauntlets in hand from the start: as steady,
        // with strings that reach the heavy and creatures shoved back.
        let runs: Vec<Outcome> = (0..40)
            .map(|seed| {
                let mut g = Game::new(seed);
                g.player.equipment.swap_weapons();
                g.player.equipment.swap_weapons();
                assert_eq!(g.player.weapon(), Some(crate::Gear::Gauntlets));
                play_from(g, 90.0)
            })
            .collect();
        for (seed, o) in runs.iter().enumerate() {
            assert!(o.longest_idle < 4.0, "seed {seed}: idle {o:?}");
            assert!(o.depth >= 2 || o.died, "seed {seed}: {o:?}");
        }
        let deaths = runs.iter().filter(|o| o.died).count();
        let depth: u32 = runs.iter().map(|o| o.depth).sum();
        let heavies: u32 = runs.iter().map(|o| o.heavies).sum();
        let shoves: u32 = runs.iter().map(|o| o.shoves).sum();
        std::println!(
            "bot with the gauntlets: {deaths} deaths, {depth} floors, {heavies} heavies, \
             {shoves} shoves over {} runs",
            runs.len()
        );
        assert!(deaths * 4 <= runs.len(), "too many deaths: {deaths}");
        assert!(depth as usize >= runs.len() * 5, "too shallow: {depth}");
        assert!(heavies > 0 && shoves > 0);
    }

    #[test]
    fn bot_staggers_a_wind_up_or_dodges_it() {
        use crate::enemy::{Enemy, EnemyState};
        use crate::map::{Map, Tile};

        // Corridor with room to back away: player at x=2 facing east, enemy at x=3.
        let mut g = Game::new(0);
        let mut map = Map::filled(8, 3, Tile::Wall);
        for x in 1..7 {
            map.set(GridPos::new(x, 1), Tile::Floor);
        }
        g.floor.map = map;
        g.player.pos = GridPos::new(2, 1);
        g.player.facing = Facing::East;
        let mut enemy = Enemy::new(0, GridPos::new(3, 1));
        enemy.state = EnemyState::WindUp { left: 0.5 };
        g.enemies = alloc::vec![enemy];

        assert_eq!(
            next_command(&g),
            Some(Command::Attack),
            "swing ready: stagger"
        );
        g.player.energy = 0.0;
        assert_eq!(
            next_command(&g),
            Some(Command::Step(Step::Back)),
            "exhausted: back off"
        );
    }

    /// An empty corridor along y = 1, x from 1 to 9, with the way on at the
    /// east end, the player at `x` facing east, and a pool holding a potion
    /// and arrows at `pool_x`.
    fn corridor_with_pool(x: i32, pool_x: i32) -> Game {
        use crate::game::Drop;
        use crate::items::Bag;
        use crate::map::{Map, Tile};

        let mut g = Game::new(0);
        let mut map = Map::filled(11, 3, Tile::Wall);
        for x in 1..10 {
            map.set(GridPos::new(x, 1), Tile::Floor);
        }
        map.set(GridPos::new(9, 1), Tile::StairsDown);
        g.floor.map = map;
        g.floor.stairs = GridPos::new(9, 1);
        g.floor.stairs_dir = Facing::East;
        g.enemies.clear();
        g.player.pos = GridPos::new(x, 1);
        g.player.facing = Facing::East;
        let mut items = Bag::default();
        items.add(Item::HealthPotion);
        g.drops = alloc::vec![Drop {
            pos: GridPos::new(pool_x, 1),
            gold: 0,
            items,
            arrows: 4,
        }];
        g
    }

    /// Commands the bot gives, applied at once, until it goes through the
    /// way on (or `limit` runs out).
    fn walk_until_descending(g: &mut Game, limit: usize) -> Option<usize> {
        let mut out = Vec::new();
        (0..limit).find(|_| match next_command(g) {
            Some(Command::Descend) => true,
            Some(cmd) => {
                g.apply(cmd, &mut out);
                false
            }
            None => false,
        })
    }

    #[test]
    fn bot_fetches_loot_it_has_room_for() {
        let mut g = corridor_with_pool(5, 3);
        // Behind it: it turns round for the pool.
        assert_eq!(next_command(&g), Some(Command::Turn(Turn::Left)));
        let taken = walk_until_descending(&mut g, 60).expect("reaches the way on");
        assert!(taken > 4, "went for the pool first");
        assert!(g.drops.is_empty(), "took everything");
        assert_eq!(g.player.bag.count(Item::HealthPotion), 1);
    }

    #[test]
    fn bot_ignores_loot_it_cannot_carry() {
        let mut g = corridor_with_pool(4, 3);
        for _ in 0..crate::items::MAX_CARRIED {
            g.player.bag.add(Item::HealthPotion);
        }
        g.player.arrows = crate::archery::tuning::MAX_ARROWS;
        // A full bag and quiver: the pool holds nothing for it, so it
        // heads straight down the corridor instead of pacing over the pool
        // for ever.
        assert_eq!(next_command(&g), Some(Command::Step(Step::Forward)));
        assert_eq!(walk_until_descending(&mut g, 60), Some(5));
        assert_eq!(g.drops.len(), 1, "left where it lies");
        // Room for the arrows alone is reason enough to fetch them.
        let mut g = corridor_with_pool(4, 3);
        for _ in 0..crate::items::MAX_CARRIED {
            g.player.bag.add(Item::HealthPotion);
        }
        assert_eq!(next_command(&g), Some(Command::Turn(Turn::Left)));
    }

    #[test]
    fn bot_turns_to_face_its_way() {
        let mut g = Game::new(3);
        g.enemies.clear();
        let mut out = Vec::new();
        // From the start the bot only ever turns or walks forward until the
        // way on, and goes through it facing its arch.
        for _ in 0..200 {
            match next_command(&g) {
                Some(Command::Descend) => break,
                Some(cmd @ (Command::Turn(_) | Command::Step(Step::Forward))) => {
                    g.apply(cmd, &mut out)
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(g.facing_the_way_on());
    }

    #[test]
    fn the_bot_faces_the_arch_before_it_goes_through() {
        let mut g = corridor_with_pool(9, 3);
        g.drops.clear();
        g.player.facing = Facing::West;
        let mut out = Vec::new();
        let mut asked = Vec::new();
        for _ in 0..3 {
            let cmd = next_command(&g).unwrap();
            asked.push(cmd);
            g.apply(cmd, &mut out);
            if cmd == Command::Descend {
                break;
            }
        }
        assert_eq!(
            asked,
            [
                Command::Turn(Turn::Left),
                Command::Turn(Turn::Left),
                Command::Descend
            ]
        );
    }
}
