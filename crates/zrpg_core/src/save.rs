//! Saving and restoring a run, so auto mode's progress survives closing the
//! game. A save is small: the floor itself is not stored, because the same
//! run seed and depth always generate the same floor; only what changes
//! (the player, the enemies, waiting level-ups, the RNG) is.
//!
//! The format is versioned little-endian bytes. A save that doesn't parse,
//! or comes from an unknown version, is ignored rather than trusted. A save
//! whose floor has since changed (a newer generator, a redrawn map) still
//! loads: a player left inside a wall starts again at the floor's start, and
//! creatures, pools and missiles left inside walls are gone.
//! Version 2 added gold, version 3 six creature items, version 4 kept only
//! the Health Potion, version 5 arrows (in the quiver, lying about and in
//! the air), version 6 the psionic blade and spell missiles in the air,
//! version 7 which dream floors the run passes through (0 none, 1 the
//! sanctum on floor 2, 2 interludes), version 8 the equipment (what each
//! slot holds and the spare weapon, so a changed weapon stays changed),
//! version 9 every weapon carried (the gauntlets came, so there can be two)
//! and the gauntlets' string (the runes lit, and the hand that jabs next);
//! older saves still load, with what they lack left empty (a full starting
//! quiver, and no dreams, so their floors keep their numbers, and no runes
//! lit, the left to jab first) or as a new run has it (the starting
//! kit; a version 8 run keeps its weapon and its spare, and carries the
//! gauntlets as every run now does).

use alloc::vec::Vec;

use crate::archery::{Flight, Missile, tuning as arrow_tuning};
use crate::dungeon::{Dreams, Floor};
use crate::enemy::{Enemy, EnemyKind, EnemyState};
use crate::equipment::{Equipment, Gear, Slot};
use crate::fists::Hand;
use crate::game::{Drop, Game, Player, perk_tuning, tuning};
use crate::grid::{Facing, GridPos};
use crate::items::{Bag, Item};
use crate::progression::{MAX_LEVEL, Perk, Perks};
use crate::rng::Rng;

const MAGIC: &[u8; 4] = b"ZRS9";
const MAGIC_V8: &[u8; 4] = b"ZRS8";
const MAGIC_V7: &[u8; 4] = b"ZRS7";
const MAGIC_V6: &[u8; 4] = b"ZRS6";
const MAGIC_V5: &[u8; 4] = b"ZRS5";
const MAGIC_V4: &[u8; 4] = b"ZRS4";
const MAGIC_V3: &[u8; 4] = b"ZRS3";
/// Version 3 carried six kinds of item (none of them potions), a ward and
/// empowered hits; their bytes are read and set aside.
const V3_ITEMS: usize = 6;
/// The equipment at the end of a save: a byte for each slot (the gear's
/// place in `Gear::ALL`, or this for nothing), then, in version 9, how many
/// weapons are carried and a byte for each, and the runes lit (in version 8,
/// one byte for the spare, which may be nothing).
const NO_GEAR: u8 = 0xFF;
/// The gauntlets' string, the last byte of a version 9 save: the runes lit,
/// with this bit set when the right hand jabs next.
const RIGHT_JABS_NEXT: u8 = 0x10;
const MAGIC_V2: &[u8; 4] = b"ZRS2";
const MAGIC_V1: &[u8; 4] = b"ZRS1";

impl Game {
    /// The run as bytes, for [`Game::load`].
    pub fn save(&self) -> Vec<u8> {
        let mut w = Vec::new();
        w.extend_from_slice(MAGIC);
        put_u64(&mut w, self.run_seed);
        put_u32(&mut w, self.depth);
        w.push(self.params.ruins_entrance as u8);
        w.push(self.params.randomize as u8);
        w.push(self.params.dreams.to_byte());
        put_u64(&mut w, self.rng.state());

        let p = &self.player;
        put_i32(&mut w, p.pos.x);
        put_i32(&mut w, p.pos.y);
        w.push(p.facing as u8);
        put_i32(&mut w, p.hp);
        put_i32(&mut w, p.max_hp);
        put_f32(&mut w, p.energy);
        put_f32(&mut w, p.max_energy);
        put_f32(&mut w, p.attack_cooldown);
        put_u32(&mut w, p.level);
        put_u32(&mut w, p.xp);
        put_f32(&mut w, p.regen);
        w.extend(Perk::ALL.map(|perk| p.perks.count(perk)));
        put_u32(&mut w, p.gold);
        w.extend(p.bag.counts());
        put_u32(&mut w, p.arrows);
        put_f32(&mut w, p.bow_cooldown);
        w.push(p.blade);
        put_u32(&mut w, self.drops.len() as u32);
        for d in &self.drops {
            put_i32(&mut w, d.pos.x);
            put_i32(&mut w, d.pos.y);
            put_u32(&mut w, d.gold);
            w.extend(d.items.counts());
            put_u32(&mut w, d.arrows);
        }
        put_u32(&mut w, self.next_flight);
        put_u32(&mut w, self.flights.len() as u32);
        for f in &self.flights {
            put_u32(&mut w, f.id);
            w.push(missile_index(f.missile) as u8);
            w.push(f.returning as u8);
            put_i32(&mut w, f.from.x);
            put_i32(&mut w, f.from.y);
            w.push(f.dir as u8);
            put_f32(&mut w, f.dist);
            put_i32(&mut w, f.cell.x);
            put_i32(&mut w, f.cell.y);
            put_u32(&mut w, f.entered);
        }

        put_u32(&mut w, self.pending.len() as u32);
        for offer in &self.pending {
            w.push(offer.len() as u8);
            w.extend(offer.iter().map(|perk| perk.index() as u8));
        }

        put_u32(&mut w, self.enemies.len() as u32);
        for e in &self.enemies {
            put_u32(&mut w, e.id);
            w.push(kind_index(e.kind) as u8);
            put_i32(&mut w, e.pos.x);
            put_i32(&mut w, e.pos.y);
            put_i32(&mut w, e.hp);
            put_f32(&mut w, e.step_timer);
            let (tag, left) = match e.state {
                EnemyState::Dormant => (0, 0.0),
                EnemyState::Chasing => (1, 0.0),
                EnemyState::WindUp { left } => (2, left),
                EnemyState::Recover { left } => (3, left),
            };
            w.push(tag);
            put_f32(&mut w, left);
        }

        let gear = |g: Option<Gear>| g.map_or(NO_GEAR, |g| g.index() as u8);
        let kit = &self.player.equipment;
        w.extend(Slot::ALL.map(|slot| gear(kit.get(slot))));
        let carried: Vec<u8> = kit.carried().map(|g| g.index() as u8).collect();
        w.push(carried.len() as u8);
        w.extend(carried);
        let hand = match self.player.hand {
            Hand::Left => 0,
            Hand::Right => RIGHT_JABS_NEXT,
        };
        w.push(self.player.runes | hand);
        w
    }

    /// A run from [`Game::save`] bytes, or `None` if they aren't a valid
    /// save from this version.
    pub fn load(bytes: &[u8]) -> Option<Game> {
        let mut r = Reader { bytes, at: 0 };
        let version = match r.take(4)? {
            m if m == MAGIC => 9,
            m if m == MAGIC_V8 => 8,
            m if m == MAGIC_V7 => 7,
            m if m == MAGIC_V6 => 6,
            m if m == MAGIC_V5 => 5,
            m if m == MAGIC_V4 => 4,
            m if m == MAGIC_V3 => 3,
            m if m == MAGIC_V2 => 2,
            m if m == MAGIC_V1 => 1,
            _ => return None,
        };
        let run_seed = r.u64()?;
        let depth = r.u32()?;
        if depth == 0 {
            return None;
        }
        let mut game = Game::new(run_seed);
        game.params.ruins_entrance = r.u8()? != 0;
        game.params.randomize = r.u8()? != 0;
        game.params.dreams = if version >= 7 {
            Dreams::from_byte(r.u8()?)?
        } else {
            Dreams::Off
        };
        game.depth = depth;
        game.floor = Floor::for_depth(run_seed, depth, &game.params);
        game.rng = Rng::new(r.u64()?);

        let map = &game.floor.map;
        let mut pos = GridPos::new(r.i32()?, r.i32()?);
        let mut facing = *Facing::ALL.get(r.u8()? as usize)?;
        // The floor was made by an older generator and has changed under
        // the save: carry on from its start rather than lose the run.
        if !map.is_walkable(pos) {
            pos = game.floor.start;
            facing = game.floor.start_facing;
        }
        let mut player = Player {
            pos,
            facing,
            hp: r.i32()?,
            max_hp: r.i32()?,
            energy: r.f32()?,
            max_energy: r.f32()?,
            attack_cooldown: r.f32()?,
            level: r.u32()?.clamp(1, MAX_LEVEL),
            xp: r.u32()?,
            perks: Perks::default(),
            gold: 0,
            bag: Bag::default(),
            // Read at the end (version 8); before, every run had this kit.
            equipment: Equipment::starting_kit(),
            arrows: arrow_tuning::START_ARROWS,
            bow_cooldown: 0.0,
            blade: 0,
            runes: 0,
            hand: Hand::Left,
            spell_cooldowns: [0.0; crate::spells::Spell::ALL.len()],
            regen: r.f32()?,
        };
        let mut counts = [0u8; Perk::ALL.len()];
        for c in counts.iter_mut() {
            *c = r.u8()?;
        }
        player.perks = Perks::from_counts(counts);
        within_reason(&mut player);
        if version >= 2 {
            player.gold = r.u32()?;
            if version >= 4 {
                player.bag = Bag::from_counts(r.bag()?);
                if version >= 5 {
                    player.arrows = r.u32()?.min(arrow_tuning::MAX_ARROWS);
                    player.bow_cooldown = r.f32()?.clamp(0.0, arrow_tuning::COOLDOWN);
                }
                if version >= 6 {
                    player.blade = r.u8()?.min(crate::spells::tuning::BLADE_SWINGS);
                }
            } else if version == 3 {
                r.take(V3_ITEMS + 2)?;
            }
            let mut drops = Vec::new();
            for _ in 0..r.u32()?.min(256) {
                let pos = GridPos::new(r.i32()?, r.i32()?);
                let gold = r.u32()?;
                let items = match version {
                    4.. => Bag::from_counts(r.bag()?),
                    3 => {
                        r.take(V3_ITEMS)?;
                        Bag::default()
                    }
                    _ => Bag::default(),
                };
                let arrows = if version >= 5 { r.u32()? } else { 0 };
                // Lost in a wall that wasn't there before.
                if !game.floor.map.is_walkable(pos) {
                    continue;
                }
                drops.push(Drop {
                    pos,
                    gold,
                    items,
                    arrows,
                });
            }
            game.drops = drops;
            if version >= 5 {
                game.next_flight = r.u32()?;
                let mut flights = Vec::new();
                for _ in 0..r.u32()?.min(64) {
                    let id = r.u32()?;
                    let (missile, returning) = if version >= 6 {
                        (*Missile::ALL.get(r.u8()? as usize)?, r.u8()? != 0)
                    } else {
                        (Missile::Arrow, false)
                    };
                    let from = GridPos::new(r.i32()?, r.i32()?);
                    let dir = *Facing::ALL.get(r.u8()? as usize)?;
                    let mut f = Flight::new(id, missile, from, dir);
                    f.returning = returning;
                    f.dist = r.f32()?;
                    f.cell = GridPos::new(r.i32()?, r.i32()?);
                    f.entered = r.u32()?;
                    let map = &game.floor.map;
                    if map.is_walkable(f.from) && map.is_walkable(f.cell) {
                        flights.push(f);
                    }
                }
                game.flights = flights;
            }
        }
        game.player = player;

        let mut pending = Vec::new();
        for _ in 0..r.u32()?.min(MAX_LEVEL) {
            let n = r.u8()?;
            let mut offer = Vec::new();
            for _ in 0..n {
                offer.push(*Perk::ALL.get(r.u8()? as usize)?);
            }
            // The game never banks an offer of nothing: one in a damaged
            // save could never be answered, so it is left out.
            if !offer.is_empty() {
                pending.push(offer);
            }
        }
        game.pending = pending;

        let mut enemies = Vec::new();
        for _ in 0..r.u32()?.min(64) {
            let id = r.u32()?;
            let kind = *EnemyKind::ALL.get(r.u8()? as usize)?;
            let pos = GridPos::new(r.i32()?, r.i32()?);
            let mut e = Enemy::of_kind(id, pos, kind);
            let hp = r.i32()?;
            e.hp = hp.min(e.hp);
            e.step_timer = r.f32()?.clamp(0.0, e.stats().step_interval);
            let tag = r.u8()?;
            let left = r.f32()?.clamp(0.0, LONGEST_HOLD);
            e.state = match tag {
                0 => EnemyState::Dormant,
                1 => EnemyState::Chasing,
                2 => EnemyState::WindUp { left },
                3 => EnemyState::Recover { left },
                _ => return None,
            };
            // Gone with the old floor: walled in, standing where the player
            // now starts, or in the way on, where no creature goes. A
            // damaged save may hold one already dead, or two on one cell.
            if !map.is_walkable(pos)
                || pos == game.player.pos
                || pos == game.floor.stairs
                || hp <= 0
                || enemies.iter().any(|other: &Enemy| other.pos == pos)
            {
                continue;
            }
            enemies.push(e);
        }
        game.enemies = enemies;
        if version >= 8 {
            game.player.equipment = r.equipment(version)?;
        }
        if version >= 9 {
            let string = r.u8()?;
            let runes = string & !RIGHT_JABS_NEXT;
            if runes > crate::fists::RUNES {
                return None;
            }
            game.player.runes = runes;
            if string & RIGHT_JABS_NEXT != 0 {
                game.player.hand = Hand::Right;
            }
        }
        (r.at == bytes.len()).then_some(game)
    }
}

/// The longest a creature is held winding up or getting over something, in
/// seconds: more than any wind-up, blow or stagger with every perk taken.
const LONGEST_HOLD: f32 = 10.0;

/// Bring the numbers of a damaged save back to ones the game can reach: more
/// health than there is room for, or a wait of an hour before the next
/// swing, would spoil the run it kept.
fn within_reason(p: &mut Player) {
    let stacks = |perk| p.perks.count(perk) as i32;
    let most_hp = tuning::MAX_HP + perk_tuning::VIGOR_HP * stacks(Perk::Vigor);
    let most_energy =
        tuning::MAX_ENERGY + perk_tuning::STAMINA_ENERGY * stacks(Perk::Stamina) as f32;
    p.max_hp = p.max_hp.clamp(1, most_hp);
    p.hp = p.hp.clamp(0, p.max_hp);
    p.max_energy = p.max_energy.clamp(1.0, most_energy);
    p.energy = p.energy.clamp(0.0, p.max_energy);
    p.attack_cooldown = p.attack_cooldown.clamp(0.0, LONGEST_WAIT);
    p.regen = p.regen.clamp(0.0, perk_tuning::REGEN_SECS);
}

/// The longest wait before the next swing, in seconds: more than any
/// weapon's own.
const LONGEST_WAIT: f32 = 3.0;

fn missile_index(missile: Missile) -> usize {
    Missile::ALL.iter().position(|&m| m == missile).unwrap_or(0)
}

fn kind_index(kind: EnemyKind) -> usize {
    EnemyKind::ALL.iter().position(|&k| k == kind).unwrap_or(0)
}

fn put_u32(w: &mut Vec<u8>, v: u32) {
    w.extend_from_slice(&v.to_le_bytes());
}
fn put_i32(w: &mut Vec<u8>, v: i32) {
    w.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(w: &mut Vec<u8>, v: u64) {
    w.extend_from_slice(&v.to_le_bytes());
}
fn put_f32(w: &mut Vec<u8>, v: f32) {
    w.extend_from_slice(&v.to_le_bytes());
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.bytes.get(self.at..self.at + n)?;
        self.at += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn bag(&mut self) -> Option<[u8; Item::ALL.len()]> {
        self.take(Item::ALL.len())?.try_into().ok()
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().ok()?);
        v.is_finite().then_some(v)
    }
    /// A piece of gear, or nothing; `None` if the byte names no gear.
    fn gear(&mut self) -> Option<Option<Gear>> {
        match self.u8()? {
            NO_GEAR => Some(None),
            i => Gear::ALL.get(i as usize).map(|&g| Some(g)),
        }
    }
    /// The equipment, each piece in its own slot and only weapons carried
    /// (in version 8, one spare or none; and the gauntlets, which came
    /// after it, carried too, as every run carries them).
    fn equipment(&mut self, version: u32) -> Option<Equipment> {
        let mut kit = Equipment::EMPTY;
        for slot in Slot::ALL {
            if let Some(gear) = self.gear()? {
                if gear.slot() != slot {
                    return None;
                }
                kit.wear(gear);
            }
        }
        let in_hand = kit.get(Slot::RightHand);
        let carried: Vec<Gear> = if version >= 9 {
            let n = self.u8()? as usize;
            if n > Gear::ALL.len() {
                return None;
            }
            let mut list = Vec::with_capacity(n);
            for _ in 0..n {
                // Something, never nothing.
                list.push(self.gear()??);
            }
            list
        } else {
            self.gear()?.into_iter().chain([Gear::Gauntlets]).collect()
        };
        for gear in carried {
            // Only weapons, and not the one in hand as well.
            if !gear.is_weapon() || in_hand == Some(gear) {
                return None;
            }
            kit.carry(gear);
        }
        Some(kit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Command, Event};

    /// The equipment's (and the runes') bytes at the end of `g`'s save:
    /// the slots, how many weapons are carried and each of them, the runes.
    fn tail_bytes(g: &Game) -> usize {
        Slot::ALL.len() + 1 + g.player.equipment.carried().count() + 1
    }

    /// `g`'s save rewritten as version 8 kept it: its slots and one spare.
    fn as_version_8(g: &Game, spare: Option<Gear>) -> Vec<u8> {
        let mut v8 = g.save();
        v8.truncate(v8.len() - tail_bytes(g) + Slot::ALL.len());
        v8.push(spare.map_or(NO_GEAR, |g| g.index() as u8));
        v8[..4].copy_from_slice(MAGIC_V8);
        v8
    }

    /// Play a while with the bot, banking level-ups.
    fn played(seed: u64, ticks: usize) -> Game {
        played_from(Game::new(seed), ticks)
    }

    fn played_from(mut g: Game, ticks: usize) -> Game {
        let mut out = Vec::new();
        for _ in 0..ticks {
            if let Some(cmd) = crate::auto::next_command(&g) {
                g.apply(cmd, &mut out);
            }
            g.tick(1.0 / 30.0, &mut out);
            if !g.player.is_alive() {
                break;
            }
        }
        g
    }

    #[test]
    fn an_offer_of_nothing_in_a_damaged_save_is_left_out() {
        // The game never banks one; a damaged save might hold one. It could
        // never be answered, and counting it would index into nothing.
        let mut g = Game::new(3);
        g.pending.push(Vec::new());
        g.pending.push(alloc::vec![Perk::ALL[0]]);
        let mut back = Game::load(&g.save()).expect("the rest of the run is sound");
        assert_eq!(back.pending, alloc::vec![alloc::vec![Perk::ALL[0]]]);
        // And one that got in some other way does no harm at a level-up.
        back.pending.insert(0, Vec::new());
        let before = back.player.level;
        let needed = back.player.xp_needed();
        back.player.xp = needed - 1;
        back.enemies = alloc::vec![crate::enemy::Enemy::new(
            1,
            back.player.pos + back.player.facing,
        )];
        back.enemies[0].hp = 1;
        back.player.attack_cooldown = 0.0;
        let mut out = Vec::new();
        back.apply(Command::Attack, &mut out);
        assert!(out.iter().any(|e| matches!(e, Event::EnemyDied { .. })));
        assert_eq!(back.player.level, before + 1);
    }

    #[test]
    fn a_saved_run_comes_back_exactly() {
        for seed in [1u64, 7, 42] {
            let g = played(seed, 9000);
            let bytes = g.save();
            assert!(bytes.len() < 1024, "{} bytes", bytes.len());
            let back = Game::load(&bytes).expect("loads");
            assert_eq!(back.save(), bytes, "seed {seed}: round trip");
            assert_eq!(back.depth, g.depth);
            assert_eq!(back.player, g.player);
            assert_eq!(back.enemies, g.enemies);
            assert_eq!(back.pending, g.pending);
            assert_eq!(back.drops, g.drops);
            // And it carries on exactly as the original would have.
            let (mut a, mut b) = (g.clone(), back);
            let (mut ea, mut eb) = (Vec::new(), Vec::new());
            for _ in 0..600 {
                for (game, out) in [(&mut a, &mut ea), (&mut b, &mut eb)] {
                    if let Some(cmd) = crate::auto::next_command(game) {
                        game.apply(cmd, out);
                    }
                    game.tick(1.0 / 30.0, out);
                }
            }
            assert_eq!(ea, eb, "seed {seed}: diverged after loading");
        }
    }

    #[test]
    fn banked_level_ups_survive_a_save() {
        let mut g = played(3, 12000);
        g.player.hp = g.player.max_hp;
        if g.pending.is_empty() {
            g.pending
                .push(alloc::vec![Perk::Vigor, Perk::Scholar, Perk::Evasion]);
        }
        let mut back = Game::load(&g.save()).unwrap();
        let mut out = Vec::new();
        back.apply(Command::Choose(0), &mut out);
        assert!(matches!(out[0], Event::PerkTaken { .. }));
    }

    #[test]
    fn a_save_outlives_a_changed_floor() {
        // As if a newer generator drew this floor differently: the player,
        // a creature, a pool and an arrow in the air are now inside walls.
        let mut g = Game::new(11);
        let map = &g.floor.map;
        let walls: Vec<GridPos> = (0..map.height())
            .flat_map(|y| (0..map.width()).map(move |x| GridPos::new(x, y)))
            .filter(|&p| !map.is_walkable(p))
            .take(3)
            .collect();
        let open = g.floor.stairs;
        g.player.pos = walls[0];
        g.player.facing = g.floor.start_facing.back();
        g.player.hp -= 3;
        g.player.gold = 42;
        g.enemies.push(Enemy::new(900, walls[1]));
        let pool = |pos| Drop {
            pos,
            gold: 5,
            items: Bag::default(),
            arrows: 0,
        };
        g.drops = alloc::vec![pool(walls[2]), pool(open)];
        g.flights
            .push(Flight::new(77, Missile::Arrow, walls[2], Facing::North));

        let back = Game::load(&g.save()).expect("the run carries on");
        assert_eq!(back.player.pos, back.floor.start, "back at the start");
        assert_eq!(back.player.facing, back.floor.start_facing);
        assert_eq!(back.player.hp, g.player.hp);
        assert_eq!(back.player.gold, 42);
        assert_eq!(back.player.level, g.player.level);
        assert!(back.enemies.iter().all(|e| e.id != 900));
        let kept: Vec<_> = g
            .enemies
            .iter()
            .filter(|e| e.id != 900 && e.pos != back.floor.start)
            .collect();
        assert_eq!(back.enemies.iter().collect::<Vec<_>>(), kept);
        assert_eq!(back.drops, [pool(open)]);
        assert!(back.flights.is_empty());
        // Saved again, it is an ordinary save.
        let again = back.save();
        assert_eq!(Game::load(&again).expect("loads").save(), again);
    }

    #[test]
    fn a_damaged_save_is_brought_back_within_reason() {
        let mut g = Game::new(11);
        let start = g.player.clone();
        g.player.hp = 1_000_000;
        g.player.energy = -5.0;
        g.player.attack_cooldown = 1e9;
        g.player.bow_cooldown = 1e9;
        let open: Vec<GridPos> = {
            let map = &g.floor.map;
            (0..map.height())
                .flat_map(|y| (0..map.width()).map(move |x| GridPos::new(x, y)))
                .filter(|&p| map.is_walkable(p) && p != g.floor.stairs && p != g.player.pos)
                .collect()
        };
        let creature = |id, pos, hp| {
            let mut e = Enemy::new(id, pos);
            e.hp = hp;
            e
        };
        let whole = Enemy::new(1, open[0]).hp;
        g.enemies = alloc::vec![
            creature(1, open[0], 1_000_000),
            // On the same cell, already dead, and in the way on.
            creature(2, open[0], 3),
            creature(3, open[1], 0),
            creature(4, open[2], i32::MIN),
            creature(5, g.floor.stairs, 3),
            creature(6, open[3], 3),
        ];
        let back = Game::load(&g.save()).expect("the run is kept");
        assert_eq!(back.player.hp, start.max_hp);
        assert_eq!(back.player.energy, 0.0);
        assert!(back.player.attack_cooldown <= LONGEST_WAIT);
        assert!(back.player.bow_cooldown <= arrow_tuning::COOLDOWN);
        let left: Vec<_> = back.enemies.iter().map(|e| (e.id, e.hp)).collect();
        assert_eq!(left, [(1, whole), (6, 3)]);
    }

    #[test]
    fn junk_is_not_a_save() {
        let good = played(9, 600).save();
        assert!(Game::load(b"").is_none());
        assert!(Game::load(b"ZRS0aaaaaaaaaaaaaaaaaaaaaaaaa").is_none());
        assert!(Game::load(&good[..good.len() - 1]).is_none());
        let mut extra = good.clone();
        extra.push(0);
        assert!(Game::load(&extra).is_none());
    }

    #[test]
    fn version_1_saves_still_load() {
        // A run from before dreamscapes.
        let old = crate::GenParams {
            dreams: crate::Dreams::Off,
            ..Default::default()
        };
        let g = played_from(Game::with_params(5, old), 3000);
        let mut v1 = g.save();
        // Rewrite as version 1: old magic, no equipment at the end, no
        // dreamscape flag after the other two, no gold or drops after the
        // perks.
        v1.truncate(v1.len() - tail_bytes(&g));
        v1[..4].copy_from_slice(MAGIC_V1);
        v1.remove(4 + 8 + 4 + 2);
        let perks_end = 4 + 8 + 4 + 2 + 8 + 4 * 2 + 1 + 4 * 5 + 4 * 2 + 4 + Perk::ALL.len();
        // Gold, the bag and the quiver, then the drops with their items
        // and arrows, then the arrows in the air.
        let flights = 4 + 4 + 31 * g.flights.len();
        let gold_and_drops =
            4 + Item::ALL.len() + 9 + 4 + (16 + Item::ALL.len()) * g.drops.len() + flights;
        v1.drain(perks_end..perks_end + gold_and_drops);
        let back = Game::load(&v1).expect("version 1 loads");
        assert_eq!(back.player.gold, 0);
        assert!(back.drops.is_empty());
        assert_eq!(back.player.level, g.player.level);
        // Saved before dreamscapes: its floors keep their numbers.
        assert_eq!(back.params.dreams, crate::Dreams::Off);
        // And before the scepter and the gauntlets: they come along.
        assert_eq!(back.player.equipment, Equipment::starting_kit());
    }

    #[test]
    fn a_changed_weapon_stays_changed() {
        let mut g = played(11, 3000);
        let mut out = Vec::new();
        for (swaps, weapon) in [(1, Gear::Scepter), (1, Gear::Gauntlets), (1, Gear::Sword)] {
            for _ in 0..swaps {
                g.player.attack_cooldown = 0.0;
                g.apply(Command::Swap, &mut out);
            }
            assert_eq!(g.player.weapon(), Some(weapon));
            let bytes = g.save();
            assert_eq!(&bytes[..4], MAGIC);
            let back = Game::load(&bytes).expect("loads");
            assert_eq!(back.player.equipment, g.player.equipment);
            assert_eq!(back.player.weapon(), Some(weapon));
            assert_eq!(back.player.equipment.carried().count(), 2);
            assert_eq!(back.save(), bytes);
        }
    }

    #[test]
    fn the_gauntlets_runes_survive_a_save() {
        use crate::fists::Blow;
        let mut g = played(14, 3000);
        g.player.equipment.wear(Gear::Gauntlets);
        g.player.equipment.carry(Gear::Sword);
        g.player.runes = 2;
        let back = Game::load(&g.save()).expect("loads");
        assert_eq!(back.player.weapon(), Some(Gear::Gauntlets));
        assert_eq!(back.player.runes, 2);
        assert_eq!(back.player.next_blow(), Some(Blow::Heavy));
        assert_eq!(back.player, g.player);
        // And whose turn it is to jab: a string resumed with the right to
        // throw goes on with the right.
        for (runes, hand, blow) in [
            (0, Hand::Right, Blow::RightJab),
            (1, Hand::Right, Blow::RightJab),
            (1, Hand::Left, Blow::LeftJab),
        ] {
            g.player.runes = runes;
            g.player.hand = hand;
            let back = Game::load(&g.save()).expect("loads");
            assert_eq!(back.player, g.player);
            assert_eq!(back.player.next_blow(), Some(blow));
        }
    }

    #[test]
    fn version_8_saves_keep_their_weapons_and_carry_the_gauntlets() {
        let g = played(15, 3000);
        // The sword in hand and the scepter as the spare: the gauntlets come
        // after the scepter, as in a new run.
        let back = Game::load(&as_version_8(&g, Some(Gear::Scepter))).expect("loads");
        assert_eq!(back.player.equipment, Equipment::starting_kit());
        assert_eq!(back.player.runes, 0);
        assert_eq!(back.player.hp, g.player.hp);
        assert_eq!(back.enemies, g.enemies);
        // The scepter in hand and the sword as the spare: still the
        // scepter, and T goes on to the gauntlets, then the sword.
        let mut swapped = g.clone();
        swapped.player.equipment.swap_weapons();
        let mut back = Game::load(&as_version_8(&swapped, Some(Gear::Sword))).expect("loads");
        assert_eq!(back.player.weapon(), Some(Gear::Scepter));
        assert_eq!(back.player.equipment.spare(), Some(Gear::Gauntlets));
        back.player.equipment.swap_weapons();
        assert_eq!(back.player.equipment.spare(), Some(Gear::Sword));
        // No spare: the gauntlets alone.
        let back = Game::load(&as_version_8(&g, None)).expect("loads");
        assert_eq!(back.player.equipment.spare(), Some(Gear::Gauntlets));
        // Saved again, it is a version 9 save.
        let again = back.save();
        assert_eq!(&again[..4], MAGIC);
        assert_eq!(Game::load(&again).expect("loads").player, back.player);
    }

    #[test]
    fn version_7_saves_get_the_starting_kit() {
        let g = played(12, 3000);
        let mut v7 = g.save();
        v7.truncate(v7.len() - tail_bytes(&g));
        v7[..4].copy_from_slice(MAGIC_V7);
        let back = Game::load(&v7).expect("version 7 loads");
        assert_eq!(back.player.weapon(), Some(Gear::Sword));
        assert_eq!(back.player.equipment, Equipment::starting_kit());
        assert_eq!(back.player.hp, g.player.hp);
        assert_eq!(back.enemies, g.enemies);
        // Saved again, it is a version 9 save with both carried in it.
        let again = back.save();
        assert_eq!(&again[..4], MAGIC);
        assert_eq!(Game::load(&again).expect("loads").player, back.player);
    }

    #[test]
    fn equipment_out_of_place_is_not_a_save() {
        let g = played(13, 600);
        let good = g.save();
        let end = good.len();
        let right_hand = end - tail_bytes(&g) + Slot::RightHand.index();
        // The count of weapons carried, the first of them, and the runes.
        let count = end - tail_bytes(&g) + Slot::ALL.len();
        let first = count + 1;
        let runes = end - 1;
        let edit = |at: usize, byte: u8| {
            let mut bytes = good.clone();
            bytes[at] = byte;
            Game::load(&bytes)
        };
        // The torch in the right hand, a quiver carried, gear that doesn't
        // exist, nothing named as carried, the sword in hand and carried,
        // more weapons carried than there is gear, more runes than two (with
        // either hand to jab next), a bit the string does not use.
        assert!(edit(right_hand, Gear::Torch.index() as u8).is_none());
        assert!(edit(first, Gear::Quiver.index() as u8).is_none());
        assert!(edit(first, Gear::ALL.len() as u8).is_none());
        assert!(edit(first, NO_GEAR).is_none());
        assert!(edit(first, Gear::Sword.index() as u8).is_none());
        assert!(edit(count, 200).is_none());
        assert!(edit(runes, crate::fists::RUNES + 1).is_none());
        assert!(edit(runes, (crate::fists::RUNES + 1) | RIGHT_JABS_NEXT).is_none());
        assert!(edit(runes, 0x20).is_none());
        let right = edit(runes, RIGHT_JABS_NEXT | 1).expect("the right to jab loads");
        assert_eq!((right.player.runes, right.player.hand), (1, Hand::Right));
        // Nothing in hand is fine.
        let empty = edit(right_hand, NO_GEAR).expect("empty-handed loads");
        assert_eq!(empty.player.weapon(), None);
        assert_eq!(empty.player.equipment.spare(), Some(Gear::Scepter));
        // So is nothing carried.
        let mut bare = good[..count].to_vec();
        bare.extend([0, 0]);
        let bare = Game::load(&bare).expect("loads");
        assert_eq!(bare.player.equipment.spare(), None);
    }

    /// A real save from before the arches: the bot played run 7 to its
    /// fourth floor, a generated floor of the first stage, and it was
    /// saved there (version 9): `g.save()` printed as hex, before the
    /// generator learnt its arrival niches and way-on pockets.
    const BEFORE_THE_ARCHES: &str = concat!(
        "5a525339070000000000000004000000010102beadf97b8d5b924d0a000000080000000214000000",
        "14000000fe2162400000204100000000030000000800000000000000000000000000000000000000",
        "000028000000000d00000000000000000000000005000000000000000200000003070302030d0209",
        "01000000000000000206000000040000000d000000cdcc4c3f0000000000ffffff0001ffffffff02",
        "0302040500",
    );

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn a_save_from_before_the_arches_still_loads() {
        let pinned = unhex(BEFORE_THE_ARCHES);
        let g = Game::load(&pinned).expect("loads");
        // Byte for byte: nothing was dropped or moved on the way in.
        assert_eq!(g.save(), pinned);
        assert_eq!(g.depth, 4);
        assert_eq!(g.player.pos, PINNED_AT);
        assert_eq!(g.enemies.len(), PINNED_CREATURES);
        // And it plays on through an arch without a hitch.
        let mut g = g;
        let mut out = Vec::new();
        for _ in 0..3000 {
            if let Some(cmd) = crate::auto::next_command(&g) {
                g.apply(cmd, &mut out);
            }
            g.tick(1.0 / 30.0, &mut out);
            if !g.player.is_alive() {
                break;
            }
        }
        assert!(
            out.iter().any(|e| matches!(e, Event::Descended { .. })),
            "never went on"
        );
    }

    const PINNED_AT: GridPos = GridPos::new(10, 8);
    const PINNED_CREATURES: usize = 1;
}
