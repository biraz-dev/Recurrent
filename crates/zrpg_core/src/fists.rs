//! The rune gauntlets: a third weapon for the right hand, fought with both.
//!
//! Jabs alternate, left then right, and each one that connects lights one of
//! the gauntlets' two runes, the left's first. With both lit the next blow is
//! the heavy double punch: it hits harder, always staggers, and knocks the
//! creature back a cell when the cell behind it is free (walkable and empty,
//! never the stairs, never through a wall or another creature). A blow that
//! connects with nothing, the empty air or a wall, puts the runes out, and so
//! does the heavy once it is thrown: the runes are the count of the string,
//! and there is no other. Putting the gauntlets away puts them out too.
//!
//! The gauntlets trade reach for tempo. A jab is light and quick; the heavy
//! lands on the same beat (the view shows contact 0.1 s after the press, as
//! for every weapon) and spends its weight in recovery. So a string of two
//! jabs and a heavy that all connect deals about the sword's damage a second
//! ([`string_dps`], tested within 15%), and a string that keeps breaking on
//! misses deals clearly less: it never reaches the heavy. Quick Hands and
//! Light Blade take the same share off a blow as they take off a sword's
//! swing, so that holds at every level.
//!
//! In the psionic state (the Psionic Blade spell, which with a sword or a
//! scepter in hand forms the violet blade) the gauntlets are lightning
//! fists, with the benefit the blade has: each blow costs no Chi, wears the
//! spell by one swing, and lands with the blade's edge over the sword's
//! ([`CHARGED_EDGE`], and the blade's level bonus) on top of its own.

use crate::spells::tuning as spell_tuning;

/// The gauntlets' numbers, in seconds, Chi and hit points, beside the
/// sword's (`game::tuning`: 3 Chi, 0.5 s and 2-4 a swing).
pub mod tuning {
    /// A jab: light and quick.
    pub const JAB_COST: f32 = 1.5;
    pub const JAB_COOLDOWN: f32 = 0.35;
    pub const JAB_DAMAGE_MIN: i32 = 1;
    pub const JAB_DAMAGE_MAX: i32 = 2;
    /// The heavy double punch: lands on the same beat, hits harder, and the
    /// next blow comes later.
    pub const HEAVY_COST: f32 = 4.5;
    pub const HEAVY_COOLDOWN: f32 = 0.65;
    pub const HEAVY_DAMAGE_MIN: i32 = 4;
    pub const HEAVY_DAMAGE_MAX: i32 = 6;
    /// Seconds the heavy adds to the stagger it always gives.
    pub const HEAVY_STAGGER: f32 = 0.2;
}

/// Runes on the gauntlets: one each.
pub const RUNES: u8 = 2;

/// What lightning fists add to a blow, least and most, before the level
/// bonus: the psionic blade's edge over the sword.
pub const CHARGED_EDGE: (i32, i32) = (
    spell_tuning::BLADE_DAMAGE_MIN - crate::game::tuning::DAMAGE_MIN,
    spell_tuning::BLADE_DAMAGE_MAX - crate::game::tuning::DAMAGE_MAX,
);

/// One blow of the gauntlets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blow {
    LeftJab,
    RightJab,
    /// Both fists at once.
    Heavy,
}

impl Blow {
    pub const ALL: [Blow; 3] = [Blow::LeftJab, Blow::RightJab, Blow::Heavy];

    /// The blow thrown with `runes` lit: the left jab with none, the right
    /// with the left's, the heavy with both.
    pub const fn with(runes: u8) -> Blow {
        match runes {
            0 => Blow::LeftJab,
            1 => Blow::RightJab,
            _ => Blow::Heavy,
        }
    }

    /// The runes lit after it, if it connects (a miss puts them all out).
    pub const fn runes_after(self) -> u8 {
        match self {
            Blow::LeftJab => 1,
            Blow::RightJab => 2,
            Blow::Heavy => 0,
        }
    }

    pub const fn is_heavy(self) -> bool {
        matches!(self, Blow::Heavy)
    }

    /// Its Chi, before Light Blade.
    pub const fn cost(self) -> f32 {
        if self.is_heavy() {
            tuning::HEAVY_COST
        } else {
            tuning::JAB_COST
        }
    }

    /// Seconds until the next blow, before Quick Hands.
    pub const fn cooldown(self) -> f32 {
        if self.is_heavy() {
            tuning::HEAVY_COOLDOWN
        } else {
            tuning::JAB_COOLDOWN
        }
    }

    /// Its least and most damage, before Keen Edge and Crushing Blow.
    pub const fn damage(self) -> (i32, i32) {
        if self.is_heavy() {
            (tuning::HEAVY_DAMAGE_MIN, tuning::HEAVY_DAMAGE_MAX)
        } else {
            (tuning::JAB_DAMAGE_MIN, tuning::JAB_DAMAGE_MAX)
        }
    }

    /// Its mean damage, before perks.
    pub fn mean_damage(self) -> f32 {
        let (low, high) = self.damage();
        (low + high) as f32 / 2.0
    }
}

/// What a blow met.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Met {
    /// It landed on a creature.
    Creature,
    /// Knuckles on stone: a wall (or a parapet) where a creature would be.
    Wall,
    /// Nothing but air.
    Air,
}

/// The damage a second of a string thrown back to back, where `connects`
/// says, blow by blow (round and round), whether each one lands: the blows
/// follow the runes as the game throws them, before perks and Chi.
pub fn string_dps(connects: &[bool]) -> f32 {
    let (mut runes, mut damage, mut secs) = (0u8, 0.0f32, 0.0f32);
    // Long enough for any short pattern to settle into its cycle.
    for k in 0..connects.len().max(1) * 60 {
        let blow = Blow::with(runes);
        secs += blow.cooldown();
        if connects[k % connects.len()] {
            damage += blow.mean_damage();
            runes = blow.runes_after();
        } else {
            runes = 0;
        }
    }
    damage / secs
}

/// The sword's damage a second, swing after swing, before perks and Chi.
pub fn sword_dps() -> f32 {
    use crate::game::tuning::{ATTACK_COOLDOWN, DAMAGE_MAX, DAMAGE_MIN};
    (DAMAGE_MIN + DAMAGE_MAX) as f32 / 2.0 / ATTACK_COOLDOWN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runes_count_the_string() {
        assert_eq!(Blow::with(0), Blow::LeftJab);
        assert_eq!(Blow::with(1), Blow::RightJab);
        assert_eq!(Blow::with(2), Blow::Heavy);
        // Each jab that connects lights the next rune; the heavy puts them
        // out; so the string goes left, right, heavy and round again.
        let mut runes = 0;
        let mut string = alloc::vec::Vec::new();
        for _ in 0..6 {
            let blow = Blow::with(runes);
            string.push(blow);
            runes = blow.runes_after();
            assert!(runes <= RUNES);
        }
        use Blow::*;
        assert_eq!(string, [LeftJab, RightJab, Heavy, LeftJab, RightJab, Heavy]);
    }

    #[test]
    fn jabs_are_light_and_quick_and_the_heavy_hits_harder() {
        let (jab, heavy) = (Blow::LeftJab, Blow::Heavy);
        let sword = crate::game::tuning::ATTACK_COOLDOWN;
        assert!(jab.cooldown() < sword && heavy.cooldown() > sword);
        assert!(jab.cost() < crate::game::tuning::ATTACK_COST);
        assert!(heavy.damage().0 > jab.damage().1);
        assert_eq!(Blow::RightJab.damage(), jab.damage());
    }

    #[test]
    fn a_connected_string_matches_the_sword_and_a_broken_one_falls_short() {
        let sword = sword_dps();
        assert!((sword - 6.0).abs() < 1e-5, "{sword}");
        // Two jabs and a heavy, all landing: the sword's damage a second,
        // within 15%.
        let string = string_dps(&[true]);
        assert!(
            (string / sword - 1.0).abs() <= 0.15,
            "string {string:.2} against the sword's {sword:.2}"
        );
        std::println!(
            "string {string:.2}, sword {sword:.2}; broken: {:.2} {:.2} {:.2}",
            string_dps(&[true, true, false]),
            string_dps(&[true, false]),
            string_dps(&[true, false, false])
        );
        // Every third blow missing (the heavy, thrown into the air), every
        // other one, and jabs that land but are always the first of a string
        // (each miss in between): clearly less, under two-thirds.
        for pattern in [
            &[true, true, false][..],
            &[true, false][..],
            &[true, false, false][..],
        ] {
            let broken = string_dps(pattern);
            assert!(
                broken < sword * 0.66,
                "{pattern:?}: {broken:.2} against {sword:.2}"
            );
        }
    }

    #[test]
    fn lightning_fists_take_the_blades_edge() {
        assert_eq!(CHARGED_EDGE, (4, 5));
    }
}
