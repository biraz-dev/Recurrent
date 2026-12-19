//! The rune gauntlets: a third weapon for the right hand, fought with both.
//!
//! Jabs alternate, left then right, whatever they meet: the hand that
//! throws next changes with every jab, and the heavy starts the next string
//! from the left again. Each jab that connects lights one of the gauntlets'
//! two runes, the left's first, whichever hand threw it. With both lit the
//! next blow is the heavy double punch: it hits harder, always staggers, and
//! knocks the creature back a cell when the cell behind it is free (walkable
//! and empty, never the stairs, never through a wall or another creature). A
//! blow that connects with nothing, the empty air or a wall, puts the runes
//! out, and so does the heavy once it is thrown: the runes are the count of
//! the string, and there is no other. Putting the gauntlets away puts them
//! out too, and the next string starts from the left.
//!
//! The gauntlets trade reach for tempo. A jab is light and quick; the heavy
//! lands on the same beat (the view shows contact 0.1 s after the press, as
//! for every weapon) and spends its weight in recovery. So a string of two
//! jabs and a heavy that all connect, thrown back to back over and over with
//! Chi to spare, deals about the sword's damage a second ([`string_dps`],
//! tested within 15%), and a string that keeps breaking on misses deals
//! clearly less: it never reaches the heavy. A string costs the Chi the
//! sword spends on the same damage, so with Chi running short (as it does
//! within a few seconds of steady blows) they still deal about the same.
//! Quick Hands and Light Blade take the same share off a blow as they take
//! off a sword's swing; Keen Edge, a point on every blow, favours the weapon
//! that throws more of them, by under 10% at its most with Chi running
//! short. That parity is an average over a repeating string, not a promise
//! about every fight: a fight that ends on or before the heavy never pays
//! its recovery, so the gauntlets kill the weakest creatures sooner and
//! some others later, about even over every kind with no ability taken
//! (tested within 15%), and less even with Keen Edge, where one heavy can
//! end a fight the sword needs three swings for. After a shove the creature
//! is a cell away: you step in while the heavy recovers.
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
    /// A jab: light and quick. Two jabs and a heavy cost 8 Chi, what the
    /// sword spends on their 8 damage (at the mean).
    pub const JAB_COST: f32 = 1.75;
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

/// The hand that throws the gauntlets' next jab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hand {
    #[default]
    Left,
    Right,
}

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

    /// The blow thrown with `runes` lit and `hand` next to jab: the heavy
    /// with both lit, otherwise a jab with that hand.
    pub const fn with(hand: Hand, runes: u8) -> Blow {
        if runes >= RUNES {
            return Blow::Heavy;
        }
        match hand {
            Hand::Left => Blow::LeftJab,
            Hand::Right => Blow::RightJab,
        }
    }

    /// The runes lit after it, from `runes` lit before, if it connects: one
    /// more after a jab, none after the heavy (and a miss puts them all
    /// out).
    pub const fn runes_after(self, runes: u8) -> u8 {
        if self.is_heavy() {
            0
        } else if runes < RUNES {
            runes + 1
        } else {
            RUNES
        }
    }

    /// The hand that jabs after it, whatever it met: the other one after a
    /// jab, the left after the heavy.
    pub const fn next_hand(self) -> Hand {
        match self {
            Blow::LeftJab => Hand::Right,
            Blow::RightJab | Blow::Heavy => Hand::Left,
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
/// follow the runes and the hands as the game throws them, before perks and
/// Chi.
pub fn string_dps(connects: &[bool]) -> f32 {
    // No blows, no damage.
    if connects.is_empty() {
        return 0.0;
    }
    let (mut hand, mut runes) = (Hand::Left, 0u8);
    let (mut damage, mut secs) = (0.0f32, 0.0f32);
    // Long enough for any short pattern to settle into its cycle.
    for k in 0..connects.len() * 60 {
        let blow = Blow::with(hand, runes);
        secs += blow.cooldown();
        hand = blow.next_hand();
        if connects[k % connects.len()] {
            damage += blow.mean_damage();
            runes = blow.runes_after(runes);
        } else {
            runes = 0;
        }
    }
    damage / secs
}

/// A string of two jabs and a heavy: its Chi and its mean damage, with
/// `keen` points on every blow (Keen Edge), before Light Blade.
pub fn string_chi_and_damage(keen: i32) -> (f32, f32) {
    let string = [Blow::LeftJab, Blow::RightJab, Blow::Heavy];
    let chi = string.iter().map(|b| b.cost()).sum();
    let damage = string.iter().map(|b| b.mean_damage() + keen as f32).sum();
    (chi, damage)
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
    fn a_string_of_no_blows_does_no_damage() {
        assert_eq!(string_dps(&[]), 0.0);
    }

    #[test]
    fn the_runes_count_the_string() {
        use Blow::*;
        assert_eq!(Blow::with(Hand::Left, 0), LeftJab);
        assert_eq!(Blow::with(Hand::Right, 0), RightJab);
        assert_eq!(Blow::with(Hand::Right, 1), RightJab);
        assert_eq!(Blow::with(Hand::Left, 1), LeftJab);
        assert_eq!(Blow::with(Hand::Left, 2), Heavy);
        assert_eq!(Blow::with(Hand::Right, 2), Heavy);
        // Each jab that connects lights the next rune and hands the next
        // jab to the other fist; the heavy puts them out and starts again
        // from the left; so the string goes left, right, heavy and round.
        let (mut hand, mut runes) = (Hand::Left, 0);
        let mut string = alloc::vec::Vec::new();
        for _ in 0..6 {
            let blow = Blow::with(hand, runes);
            string.push(blow);
            runes = blow.runes_after(runes);
            hand = blow.next_hand();
            assert!(runes <= RUNES);
        }
        assert_eq!(string, [LeftJab, RightJab, Heavy, LeftJab, RightJab, Heavy]);
    }

    #[test]
    fn jabs_alternate_whatever_they_meet() {
        use Blow::*;
        // Two whiffs: a left and then a right, and no rune lit.
        let (mut hand, runes) = (Hand::Left, 0);
        let first = Blow::with(hand, runes);
        hand = first.next_hand();
        let second = Blow::with(hand, runes);
        assert_eq!((first, second), (LeftJab, RightJab));
        // A whiff, then two that land: the right lights the left rune (the
        // runes count), the left lights the right one, then the heavy.
        let (mut hand, mut runes) = (Hand::Left, 0);
        let mut string = alloc::vec::Vec::new();
        for lands in [false, true, true, true, false] {
            let blow = Blow::with(hand, runes);
            hand = blow.next_hand();
            runes = if lands { blow.runes_after(runes) } else { 0 };
            string.push((blow, runes));
        }
        assert_eq!(
            string,
            [
                (LeftJab, 0),
                (RightJab, 1),
                (LeftJab, 2),
                (Heavy, 0),
                (LeftJab, 0)
            ]
        );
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
    fn a_string_costs_the_chi_the_sword_spends_on_its_damage() {
        use crate::game::tuning::{ATTACK_COST, DAMAGE_MAX, DAMAGE_MIN};
        let sword = (DAMAGE_MIN + DAMAGE_MAX) as f32 / 2.0;
        // Damage for each point of Chi, with Keen Edge's point on every blow
        // at every level it has: within 15% of the sword's, so with Chi
        // running short (a few seconds into any steady fight) the gauntlets
        // keep pace with the sword and no more.
        for keen in 0..=5 {
            let (chi, damage) = string_chi_and_damage(keen);
            let ratio = (damage / chi) / ((sword + keen as f32) / ATTACK_COST);
            assert!(
                (ratio - 1.0).abs() <= 0.15,
                "Keen Edge {keen}: {ratio:.3} the sword's damage per Chi"
            );
            if keen == 0 {
                assert!((ratio - 1.0).abs() < 1e-5, "{ratio}");
            }
        }
    }

    #[test]
    fn lightning_fists_take_the_blades_edge() {
        assert_eq!(CHARGED_EDGE, (4, 5));
    }
}
