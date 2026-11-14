//! Equipment: what you wear and hold, one piece per slot, and a spare
//! weapon carried at your belt. You start with the sword in your right hand
//! and the gilded scepter as the spare, the torch in your left, and a bow
//! and quiver on your back; nothing else drops yet. The slots are ready for
//! more.
//!
//! Changing weapons swaps the right hand and the spare, so the save keeps
//! both (version 8; older saves come back with the starting kit).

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
}

impl Gear {
    /// Every piece, in the order saves number them (new ones go at the end).
    pub const ALL: [Gear; 5] = [
        Gear::Sword,
        Gear::Torch,
        Gear::HuntingBow,
        Gear::Quiver,
        Gear::Scepter,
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
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Gear::Sword => "Nicked, but it holds an edge.",
            Gear::Torch => "Keeps the dark a few steps back.",
            Gear::HuntingBow => "Ash and gut. Reaches eight cells down a straight line.",
            Gear::Quiver => "Holds up to sixty arrows.",
            Gear::Scepter => "Heavy gilt over blue. Slow, but it hits hard and staggers long.",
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
        }
    }

    /// Whether it is a weapon for the right hand (and so can be the spare).
    pub const fn is_weapon(self) -> bool {
        matches!(self.slot(), Slot::RightHand)
    }
}

/// What is in each slot, and the spare weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equipment {
    slots: [Option<Gear>; Slot::ALL.len()],
    spare: Option<Gear>,
}

impl Equipment {
    /// Nothing at all.
    pub const EMPTY: Equipment = Equipment {
        slots: [None; Slot::ALL.len()],
        spare: None,
    };

    /// What every run starts with: sword, torch, bow and quiver, and the
    /// scepter as the spare.
    pub fn starting_kit() -> Equipment {
        let mut kit = Equipment::EMPTY;
        for gear in [Gear::Sword, Gear::Torch, Gear::HuntingBow, Gear::Quiver] {
            kit.wear(gear);
        }
        kit.stow(Some(Gear::Scepter));
        kit
    }

    pub fn get(&self, slot: Slot) -> Option<Gear> {
        self.slots[slot.index()]
    }

    /// Put `gear` in its slot; returns what was there.
    pub fn wear(&mut self, gear: Gear) -> Option<Gear> {
        self.slots[gear.slot().index()].replace(gear)
    }

    /// Empty a slot; returns what was there.
    pub fn take_off(&mut self, slot: Slot) -> Option<Gear> {
        self.slots[slot.index()].take()
    }

    /// The weapon carried as the spare.
    pub fn spare(&self) -> Option<Gear> {
        self.spare
    }

    /// Carry `gear` as the spare (a weapon, or nothing); returns the one
    /// carried before. Anything that is not a weapon stays where it was.
    pub fn stow(&mut self, gear: Option<Gear>) -> Option<Gear> {
        if gear.is_some_and(|g| !g.is_weapon()) {
            return None;
        }
        core::mem::replace(&mut self.spare, gear)
    }

    /// Change weapons: the spare goes into the right hand, and what was
    /// there is carried. Returns whether anything changed (not without a
    /// spare).
    pub fn swap_weapons(&mut self) -> bool {
        let Some(spare) = self.spare else {
            return false;
        };
        self.spare = self.slots[Slot::RightHand.index()].replace(spare);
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

    #[test]
    fn you_start_with_sword_torch_and_bow() {
        let kit = Equipment::starting_kit();
        assert_eq!(kit.get(Slot::RightHand), Some(Gear::Sword));
        assert_eq!(kit.get(Slot::LeftHand), Some(Gear::Torch));
        assert_eq!(kit.get(Slot::Bow), Some(Gear::HuntingBow));
        assert_eq!(kit.get(Slot::Quiver), Some(Gear::Quiver));
        let worn = Slot::ALL.iter().filter(|&&s| kit.get(s).is_some()).count();
        assert_eq!(worn, 4);
        // The scepter rides along as the spare.
        assert_eq!(kit.spare(), Some(Gear::Scepter));
    }

    #[test]
    fn swapping_trades_the_right_hand_for_the_spare() {
        let mut kit = Equipment::starting_kit();
        assert!(kit.swap_weapons());
        assert_eq!(kit.get(Slot::RightHand), Some(Gear::Scepter));
        assert_eq!(kit.spare(), Some(Gear::Sword));
        // The other hand, the bow and the quiver stay as they were.
        assert_eq!(kit.get(Slot::LeftHand), Some(Gear::Torch));
        assert!(kit.swap_weapons());
        assert_eq!(kit, Equipment::starting_kit());
        // Nothing to change to without a spare.
        kit.stow(None);
        assert!(!kit.swap_weapons());
        assert_eq!(kit.get(Slot::RightHand), Some(Gear::Sword));
        // Only weapons are carried as the spare.
        assert_eq!(kit.stow(Some(Gear::Torch)), None);
        assert_eq!(kit.spare(), None);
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
    }
}
