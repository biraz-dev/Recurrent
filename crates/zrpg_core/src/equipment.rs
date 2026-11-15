//! Equipment: what you wear and hold, one piece per slot, and the other
//! weapons carried at your belt. You start with the sword in your right hand
//! and the gilded scepter and the rune gauntlets carried, the torch in your
//! left, and a bow and quiver on your back; nothing else drops yet. The slots
//! are ready for more.
//!
//! Changing weapons takes up the next weapon carried, in the order the gear
//! is listed (sword, scepter, gauntlets, then the sword again), and carries
//! the one that was in hand, so the save keeps them all (version 9; version
//! 8 kept one spare, and its runs carry the gauntlets too; older saves come
//! back with the starting kit).

/// Where a piece of gear goes, in the order the equipment screen lists
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Helmet,
    Necklace,
    Armor,
    RightHand,
    LeftHand,
    Gloves,
    Belt,
    RingRight,
    RingLeft,
    Bow,
    Quiver,
}

impl Slot {
    pub const ALL: [Slot; 11] = [
        Slot::Helmet,
        Slot::Necklace,
        Slot::Armor,
        Slot::RightHand,
        Slot::LeftHand,
        Slot::Gloves,
        Slot::Belt,
        Slot::RingRight,
        Slot::RingLeft,
        Slot::Bow,
        Slot::Quiver,
    ];

    pub fn index(self) -> usize {
        Slot::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Slot::Helmet => "HELMET",
            Slot::Necklace => "NECKLACE",
            Slot::Armor => "ARMOR",
            Slot::RightHand => "RIGHT HAND",
            Slot::LeftHand => "LEFT HAND",
            Slot::Gloves => "GLOVES",
            Slot::Belt => "BELT",
            Slot::RingRight => "RING",
            Slot::RingLeft => "RING",
            Slot::Bow => "BOW",
            Slot::Quiver => "QUIVER",
        }
    }
}

/// A piece of gear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gear {
    Sword,
    Torch,
    HuntingBow,
    Quiver,
    /// A war scepter: a cage of gilded ribs over blue enamel on a leather
    /// haft. Heavier than the sword (see `game::tuning`).
    Scepter,
    /// Iron gauntlets with a rune on each: worn on both hands, they take the
    /// right hand's place as a weapon (see `fists.rs`).
    Gauntlets,
}

impl Gear {
    /// Every piece, in the order saves number them (new ones go at the end).
    /// Weapons come up in this order as you change them.
    pub const ALL: [Gear; 6] = [
        Gear::Sword,
        Gear::Torch,
        Gear::HuntingBow,
        Gear::Quiver,
        Gear::Scepter,
        Gear::Gauntlets,
    ];

    pub fn index(self) -> usize {
        Gear::ALL.iter().position(|&g| g == self).unwrap_or(0)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Gear::Sword => "WORN SWORD",
            Gear::Torch => "TORCH",
            Gear::HuntingBow => "HUNTING BOW",
            Gear::Quiver => "QUIVER",
            Gear::Scepter => "GILDED SCEPTER",
            Gear::Gauntlets => "RUNE GAUNTLETS",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Gear::Sword => "Nicked, but it holds an edge.",
            Gear::Torch => "Keeps the dark a few steps back.",
            Gear::HuntingBow => "Ash and gut. Reaches eight cells down a straight line.",
            Gear::Quiver => "Holds up to sixty arrows.",
            Gear::Scepter => "Heavy gilt over blue. Slow, but it hits hard and staggers long.",
            Gear::Gauntlets => {
                "Quick jabs, left then right; each that lands lights a rune. \
                 With both lit, a double punch staggers and knocks a foe back."
            }
        }
    }

    /// The slot it goes in.
    pub const fn slot(self) -> Slot {
        match self {
            Gear::Sword => Slot::RightHand,
            Gear::Torch => Slot::LeftHand,
            Gear::HuntingBow => Slot::Bow,
            Gear::Quiver => Slot::Quiver,
            Gear::Scepter => Slot::RightHand,
            Gear::Gauntlets => Slot::RightHand,
        }
    }

    /// Whether it is a weapon for the right hand (and so can be carried).
    pub const fn is_weapon(self) -> bool {
        matches!(self.slot(), Slot::RightHand)
    }
}

/// What is in each slot, and the weapons carried besides the one in hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equipment {
    slots: [Option<Gear>; Slot::ALL.len()],
    /// By place in `Gear::ALL`: carried, ready to change to.
    carried: [bool; Gear::ALL.len()],
}

impl Equipment {
    /// Nothing at all.
    pub const EMPTY: Equipment = Equipment {
        slots: [None; Slot::ALL.len()],
        carried: [false; Gear::ALL.len()],
    };

    /// What every run starts with: sword, torch, bow and quiver, and the
    /// scepter and the gauntlets carried.
    pub fn starting_kit() -> Equipment {
        let mut kit = Equipment::EMPTY;
        for gear in [Gear::Sword, Gear::Torch, Gear::HuntingBow, Gear::Quiver] {
            kit.wear(gear);
        }
        kit.carry(Gear::Scepter);
        kit.carry(Gear::Gauntlets);
        kit
    }

    pub fn get(&self, slot: Slot) -> Option<Gear> {
        self.slots[slot.index()]
    }

    /// Put `gear` in its slot; returns what was there. A weapon taken in
    /// hand is no longer carried.
    pub fn wear(&mut self, gear: Gear) -> Option<Gear> {
        self.carried[gear.index()] = false;
        self.slots[gear.slot().index()].replace(gear)
    }

    /// Empty a slot; returns what was there.
    pub fn take_off(&mut self, slot: Slot) -> Option<Gear> {
        self.slots[slot.index()].take()
    }

    /// Carry `gear`, ready to change to: a weapon, not the one in hand.
    /// Returns whether it is carried now.
    pub fn carry(&mut self, gear: Gear) -> bool {
        if !gear.is_weapon() || self.get(Slot::RightHand) == Some(gear) {
            return false;
        }
        self.carried[gear.index()] = true;
        true
    }

    /// Stop carrying `gear`. Returns whether it was carried.
    pub fn put_away(&mut self, gear: Gear) -> bool {
        core::mem::replace(&mut self.carried[gear.index()], false)
    }

    /// The weapons carried besides the one in hand, in `Gear::ALL` order.
    pub fn carried(&self) -> impl Iterator<Item = Gear> + '_ {
        Gear::ALL.into_iter().filter(|g| self.carried[g.index()])
    }

    /// The weapon a change takes up: the first carried after the one in
    /// hand, in `Gear::ALL` order and round again.
    pub fn spare(&self) -> Option<Gear> {
        let from = self.get(Slot::RightHand).map_or(0, |g| g.index() + 1);
        let n = Gear::ALL.len();
        (0..n)
            .map(|k| Gear::ALL[(from + k) % n])
            .find(|g| self.carried[g.index()])
    }

    /// Change weapons: the next weapon carried goes into the right hand, and
    /// what was there is carried. Returns whether anything changed (not
    /// with nothing carried).
    pub fn swap_weapons(&mut self) -> bool {
        let Some(next) = self.spare() else {
            return false;
        };
        self.carried[next.index()] = false;
        if let Some(old) = self.slots[Slot::RightHand.index()].replace(next) {
            self.carried[old.index()] = true;
        }
        true
    }
}

impl Default for Equipment {
    fn default() -> Self {
        Equipment::starting_kit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn you_start_with_sword_torch_and_bow() {
        let kit = Equipment::starting_kit();
        assert_eq!(kit.get(Slot::RightHand), Some(Gear::Sword));
        assert_eq!(kit.get(Slot::LeftHand), Some(Gear::Torch));
        assert_eq!(kit.get(Slot::Bow), Some(Gear::HuntingBow));
        assert_eq!(kit.get(Slot::Quiver), Some(Gear::Quiver));
        let worn = Slot::ALL.iter().filter(|&&s| kit.get(s).is_some()).count();
        assert_eq!(worn, 4);
        // The scepter and the gauntlets ride along, the scepter first.
        assert_eq!(
            kit.carried().collect::<Vec<_>>(),
            [Gear::Scepter, Gear::Gauntlets]
        );
        assert_eq!(kit.spare(), Some(Gear::Scepter));
    }

    #[test]
    fn changing_weapons_goes_sword_scepter_gauntlets_and_round() {
        let mut kit = Equipment::starting_kit();
        let mut seen = Vec::new();
        for _ in 0..6 {
            assert!(kit.swap_weapons());
            seen.push(kit.get(Slot::RightHand).unwrap());
            // Whatever is in hand, the other two are carried.
            assert_eq!(kit.carried().count(), 2);
            assert!(kit.carried().all(|g| Some(g) != kit.get(Slot::RightHand)));
        }
        use Gear::*;
        assert_eq!(seen, [Scepter, Gauntlets, Sword, Scepter, Gauntlets, Sword]);
        assert_eq!(kit, Equipment::starting_kit());
        // The other hand, the bow and the quiver stay as they were.
        assert_eq!(kit.get(Slot::LeftHand), Some(Gear::Torch));
        // With one weapon carried it trades places with the one in hand.
        kit.put_away(Gear::Gauntlets);
        assert!(kit.swap_weapons());
        assert_eq!(kit.get(Slot::RightHand), Some(Gear::Scepter));
        assert_eq!(kit.spare(), Some(Gear::Sword));
        // Nothing to change to with nothing carried.
        kit.put_away(Gear::Sword);
        assert!(!kit.swap_weapons());
        assert_eq!(kit.get(Slot::RightHand), Some(Gear::Scepter));
        // Only weapons are carried, and never the one in hand.
        assert!(!kit.carry(Gear::Torch));
        assert!(!kit.carry(Gear::Scepter));
        assert_eq!(kit.spare(), None);
        // Empty-handed, a change takes up the first carried.
        let mut bare = Equipment::EMPTY;
        bare.carry(Gear::Gauntlets);
        bare.carry(Gear::Scepter);
        assert!(bare.swap_weapons());
        assert_eq!(bare.get(Slot::RightHand), Some(Gear::Scepter));
        for gear in Gear::ALL {
            assert_eq!(gear.is_weapon(), gear.slot() == Slot::RightHand);
        }
    }

    #[test]
    fn wearing_swaps_out_the_old_piece() {
        let mut kit = Equipment::EMPTY;
        assert_eq!(kit.wear(Gear::Torch), None);
        assert_eq!(kit.wear(Gear::Torch), Some(Gear::Torch));
        assert_eq!(kit.take_off(Slot::LeftHand), Some(Gear::Torch));
        assert_eq!(kit.get(Slot::LeftHand), None);
        // A carried weapon worn is no longer carried.
        let mut kit = Equipment::starting_kit();
        kit.wear(Gear::Gauntlets);
        assert_eq!(kit.carried().collect::<Vec<_>>(), [Gear::Scepter]);
    }
}
