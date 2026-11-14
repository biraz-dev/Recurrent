//! The weapons in hand, drawn over the view.
//!
//! A weapon is one or more sheets of whole-screen 320 x 240 overlays
//! (atlases, as `tools/make_sword.py` and `tools/make_weapon_view.py` make
//! them) and a small table, [`Weapon`]: its sheets, the frame it rests on,
//! where that frame sits at rest, and its attacks, each a timeline of
//! (frame, seconds) on one sheet with the step where the blow lands. Frames
//! are drawn as painted, never stretched, anchored to the canvas's
//! bottom-right corner, where the arm enters. On a canvas wider than a
//! frame, a frame whose painting runs off its left edge (a swing leaving the
//! view) is anchored at the canvas's left instead, so it leaves by the
//! canvas's own edge; likewise the top on a taller canvas.
//!
//! The sword has four attacks (the kit's forehand, a rising backhand, an
//! overhead chop and a thrust), the gilded scepter two (a smash and a
//! sweep). Each swing plays the next of a sequence seeded by the run, never
//! the same one twice running. The psionic blade swings the sword's cuts in
//! violet light, whatever is in hand.
//!
//! The core lands a blow the instant Attack is pressed; the weapon is seen
//! to land it a moment later, at its attack's contact frame. So what the
//! blow did (the creature's flinch and its death, the sounds, the gold, the
//! XP, the blade coming apart) is held back until then: presentation reads
//! [`Shown`], this frame's events as the player sees them, not the core's.
//! The core's state moves at once. When the blow lands the contact frame
//! holds a moment (a hit-stop), longer for a stagger, and the frames after
//! it quicken to be over before the next swing.
//!
//! At rest the weapon is drawn lower and further right than painted, so the
//! blade or head, hand and hilt sit low at the right edge, off the vanishing
//! point; it is seen whole only in a swing. A swing lifts it into place in
//! 40 ms and it settles back over 150 ms after. Changing weapons lowers one
//! out of view and raises the other; a shot of the bow drops the weapon in
//! hand while the bow is drawn and loosed, and raises it after. It is lit by
//! the place (the colour of its light and the flicker of the torch in your
//! hand) at a steady strength, sways as you breathe and bobs as you walk.
//! The psionic blade is the sword's frames in violet light, drawn over the
//! steel.

use std::cmp::Ordering;

use bevy::prelude::*;
use zrpg_core::archery::{Missile, tuning as arrow_tuning};
use zrpg_core::game::tuning;
use zrpg_core::{Command, EnemyId, Event, Gear, GridPos, Place};

use crate::atmosphere::Look;
use crate::auto::AutoMode;
use crate::input::{Action, Actions};
use crate::screen::{self, Canvas};
use crate::view::PlayerCamera;
use crate::{Frame, GameEvent, Run, publish, textures};

/// A sheet of whole-screen 320 x 240 overlays, row-major, drawn at the
/// screen origin, transparent wherever nothing is painted.
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    pub png: &'static [u8],
    /// The same sheet in the psionic blade's violet light, if made.
    pub psionic: Option<&'static [u8]>,
    /// Frames across and down.
    pub grid: (u32, u32),
}

/// One attack: the frames it plays and when the blow lands.
#[derive(Clone, Copy, Debug)]
pub struct Attack {
    pub name: &'static str,
    /// Which of its weapon's sheets the frames are on.
    pub sheet: usize,
    /// (frame, seconds), played in order.
    pub timeline: &'static [(usize, f32)],
    /// The step of the timeline that shows the blow landing.
    pub contact: usize,
}

impl Attack {
    /// Seconds from the first frame to the end of the last, as painted.
    pub fn duration(&self) -> f32 {
        self.timeline.iter().map(|f| f.1).sum()
    }

    /// When the blow is first seen to land.
    pub fn contact_at(&self) -> f32 {
        self.timeline[..self.contact].iter().map(|f| f.1).sum()
    }

    /// Seconds to the end of the contact frame, and of the frames after it.
    fn split(&self) -> (f32, f32) {
        let before: f32 = self.timeline[..=self.contact].iter().map(|f| f.1).sum();
        (before, self.duration() - before)
    }

    /// How much faster than painted the frames after contact play (1 to
    /// [`MAX_PACE`]), with the contact frame held `stop` seconds longer, to
    /// be over `by` seconds in.
    fn pace(&self, stop: f32, by: f32) -> f32 {
        let (before, after) = self.split();
        if after <= 0.0 {
            return 1.0;
        }
        (after / (by - before - stop).max(f32::EPSILON)).clamp(1.0, MAX_PACE)
    }

    /// Seconds until it is over, holding the contact frame `stop` seconds
    /// longer and quickening what follows to be over by `by` if it can.
    pub fn end(&self, stop: f32, by: f32) -> f32 {
        let (before, after) = self.split();
        before + stop + after / self.pace(stop, by)
    }

    /// The frame `t` seconds in, or `None` once it is over; played as
    /// [`Attack::end`] says.
    pub fn frame_at(&self, t: f32, stop: f32, by: f32) -> Option<usize> {
        let pace = self.pace(stop, by);
        let mut end = 0.0;
        self.timeline
            .iter()
            .enumerate()
            .find_map(|(step, &(frame, secs))| {
                end += match step.cmp(&self.contact) {
                    Ordering::Less => secs,
                    Ordering::Equal => secs + stop,
                    Ordering::Greater => secs / pace,
                };
                (t < end).then_some(frame)
            })
    }
}

/// A weapon as the view draws it.
#[derive(Clone, Copy, Debug)]
pub struct Weapon {
    pub name: &'static str,
    pub sheets: &'static [Sheet],
    /// The frame shown when no attack plays, on the first sheet.
    pub idle: usize,
    /// How far right and down of where it was painted the idle frame rests,
    /// in canvas pixels.
    pub rest: Vec2,
    pub attacks: &'static [Attack],
    /// Seconds from one swing to the next in the core (before Quick Hands):
    /// every attack is over sooner.
    pub cooldown: f32,
}

impl Weapon {
    /// The attacks the psionic blade can swing in this weapon's shape.
    fn psionic_attacks(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.attacks.len()).filter(|&a| self.sheets[self.attacks[a].sheet].psionic.is_some())
    }
}

/// The kit's broad swing, high right to low left, then back up:
/// (frame, seconds).
///
/// The kit proposes 830 ms with contact at 240 ms. But a swing lands the
/// instant you press Attack (`zrpg_core`), and the next one is allowed
/// 500 ms later. So the wind-up is cut short, showing contact 110 ms in, and
/// the whole swing fits inside the cooldown; the kit's order of frames and
/// its fast-cut, slower-recovery rhythm are kept.
const FOREHAND: [(usize, f32); 11] = [
    (1, 0.05),  // draw back
    (2, 0.04),  // windup
    (3, 0.02),  // release
    (4, 0.03),  // contact
    (5, 0.03),  // follow-through
    (6, 0.04),  // finish, offscreen
    (7, 0.05),  // lowered reset
    (8, 0.06),  // return low
    (9, 0.05),  // raise
    (10, 0.04), // settle
    (11, 0.04), // idle again
];

/// The sword's other cuts, on `weapons/sword_moves.png`, with the timings
/// `tools/weapon_view.json` gives them: frames 1-3 the backhand, 4-6 the
/// chop, 7-8 the thrust, and 9-13 the kit's own draw-back and recovery.
/// A rising backhand, low left to high right, then down to rest.
const BACKHAND: [(usize, f32); 5] = [(1, 0.09), (2, 0.04), (3, 0.06), (9, 0.07), (13, 0.07)];
/// An overhead chop down the centre, then the kit's low recovery.
const CHOP: [(usize, f32); 8] = [
    (9, 0.04),
    (4, 0.06),
    (5, 0.04),
    (6, 0.06),
    (10, 0.05),
    (11, 0.06),
    (12, 0.05),
    (13, 0.04),
];
/// A thrust into the centre and back.
const THRUST: [(usize, f32); 4] = [(7, 0.09), (8, 0.06), (7, 0.08), (13, 0.06)];

/// The sword: the kit's twelve overlays in a 4 x 3 sheet (from
/// `art/kits/first-person-sword-v02`, copied by `tools/make_sword.py`),
/// frame 0 held at rest, and three more cuts; each sheet also in violet
/// light for the psionic blade (made by `tools/make_spell_art.py`).
pub const SWORD: Weapon = Weapon {
    name: "sword",
    sheets: &[
        Sheet {
            png: include_bytes!("../assets/sword.png"),
            psionic: Some(include_bytes!("../assets/sword_psionic.png")),
            grid: (4, 3),
        },
        Sheet {
            png: include_bytes!("../assets/weapons/sword_moves.png"),
            psionic: Some(include_bytes!("../assets/weapons/sword_moves_psionic.png")),
            grid: (4, 4),
        },
    ],
    idle: 0,
    rest: Vec2::new(38.0, 24.0),
    attacks: &[
        Attack {
            name: "forehand",
            sheet: 0,
            timeline: &FOREHAND,
            contact: 3,
        },
        Attack {
            name: "backhand",
            sheet: 1,
            timeline: &BACKHAND,
            contact: 1,
        },
        Attack {
            name: "chop",
            sheet: 1,
            timeline: &CHOP,
            contact: 2,
        },
        Attack {
            name: "thrust",
            sheet: 1,
            timeline: &THRUST,
            contact: 1,
        },
    ],
    cooldown: tuning::ATTACK_COOLDOWN,
};

/// The scepter's two blows, on `weapons/mace.png`: frames 1-3 the smash,
/// 4-6 the sweep, 7 empty (below the view), and 8-10 the rest pose coming
/// back up. The manifest's timings, with the follow-through and the
/// recovery held a little longer: it is heavy, and its next swing comes
/// later anyway.
/// Overhead: up, down through the lower centre, out at the bottom, back up
/// at the right.
const SMASH: [(usize, f32); 7] = [
    (1, 0.10),
    (2, 0.05),
    (3, 0.07),
    (7, 0.06),
    (8, 0.07),
    (9, 0.07),
    (10, 0.06),
];
/// From the side: right to left at mid height, out at the left, back up at
/// the right.
const SWEEP: [(usize, f32); 7] = [
    (4, 0.09),
    (5, 0.05),
    (6, 0.07),
    (7, 0.06),
    (8, 0.07),
    (9, 0.07),
    (10, 0.06),
];

/// The gilded scepter: eleven overlays in a 4 x 3 sheet, painted in the
/// sword's hand and sleeve (`tools/make_weapon_view.py`).
pub const SCEPTER: Weapon = Weapon {
    name: "scepter",
    sheets: &[Sheet {
        png: include_bytes!("../assets/weapons/mace.png"),
        psionic: None,
        grid: (4, 3),
    }],
    idle: 0,
    // Lower than the sword: its bright head sits below the horizon, clear
    // of the far end of the view.
    rest: Vec2::new(18.0, 34.0),
    attacks: &[
        Attack {
            name: "smash",
            sheet: 0,
            timeline: &SMASH,
            contact: 1,
        },
        Attack {
            name: "sweep",
            sheet: 0,
            timeline: &SWEEP,
            contact: 1,
        },
    ],
    cooldown: tuning::SCEPTER_COOLDOWN,
};

/// The hunting bow, drawn only while a shot plays (its frame 0 is empty):
/// the full draw, then loosed, the string at rest and the hand open.
const SHOT: [(usize, f32); 2] = [(1, 0.10), (2, 0.24)];
pub const BOW: Weapon = Weapon {
    name: "bow",
    sheets: &[Sheet {
        png: include_bytes!("../assets/weapons/bow.png"),
        psionic: None,
        grid: (4, 1),
    }],
    idle: 0,
    rest: Vec2::ZERO,
    attacks: &[Attack {
        name: "shot",
        sheet: 0,
        timeline: &SHOT,
        contact: 1,
    }],
    cooldown: arrow_tuning::COOLDOWN,
};

/// The weapons the right hand can hold.
pub const WEAPONS: [Weapon; 2] = [SWORD, SCEPTER];

/// Which of [`WEAPONS`] is drawn for the gear in your right hand.
pub fn index_of(gear: Option<Gear>) -> usize {
    match gear {
        Some(Gear::Scepter) => 1,
        _ => 0,
    }
}

/// Seconds to lift the weapon from rest into its painted place as a swing
/// starts, and to settle it back after.
const LIFT_SECS: f32 = 0.04;
const SETTLE_SECS: f32 = 0.15;
/// Seconds for the psionic blade to form in the hand, and to come apart.
const BLADE_FORMS_SECS: f32 = 0.25;
const BLADE_FADES_SECS: f32 = 0.45;
/// The hit-stop: how much longer the contact frame holds when the blow
/// lands, and when it staggers.
pub const HIT_STOP: f32 = 0.05;
pub const STAGGER_STOP: f32 = 0.09;
/// The frames after contact play at most this much faster than painted.
const MAX_PACE: f32 = 2.0;
/// Every attack is over this long before the next swing is allowed.
const END_MARGIN: f32 = 0.02;
/// A shot of the bow drops the weapon in hand out of view this fast, and
/// it comes back up this fast after.
const DROP_SECS: f32 = 0.06;
const RAISE_SECS: f32 = 0.12;
/// Put down, a weapon goes this far below the view.
const DROP_MARGIN: f32 = 4.0;
/// At rest the weapon sways a pixel or two as you breathe and bobs with
/// each step; (pixels across, pixels down) at most.
const SWAY_PX: (f32, f32) = (1.6, 1.4);
const BOB_PX: (f32, f32) = (2.5, 4.0);
const BOB_SECS: f32 = 0.32;
/// In sunlight the weapon is barely tinted.
const SUNLIT: Color = Color::srgb(1.0, 0.98, 0.93);
/// Elsewhere it takes the colour of the place's light (its torches', with a
/// share of its fill, so the sanctum's crystals and each dream room colour
/// it too) this far, at this brightness, flickering with the torch in your
/// hand: lit by the scene, and still the brightest thing near you.
const PLACE_TINT: f32 = 0.55;
const FILL_SHARE: f32 = 0.35;
const BRIGHTNESS: f32 = 0.95;
/// How opaque a painted pixel must be to count as touching a frame's edge.
const SOLID: u8 = 128;
/// Salt for the sequence of attacks.
const ATTACK_SALT: u64 = 0x5717_C4E5_A77A_C4E5;
/// A blow is due once this close: the frames' seconds add up a hair off.
const DUE_SLACK: f32 = 1e-4;

pub struct WeaponViewPlugin;

impl Plugin for WeaponViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponView>()
            .init_resource::<Shown>()
            .add_systems(PostStartup, spawn)
            .add_systems(
                Update,
                change.after(crate::auto::toggle).before(Frame::Command),
            )
            .add_systems(Update, react.after(Frame::Simulate).before(Frame::Present))
            .add_systems(Update, carry.in_set(Frame::Present));
    }
}

/// This frame's game events as the player sees them: the core's, except
/// that what a swing did waits for its contact frame. The creatures, the
/// sounds, the HUD's flashes and the spells' light read these.
#[derive(Resource, Default)]
pub struct Shown(Vec<Event>);

impl Shown {
    pub fn iter(&self) -> impl Iterator<Item = &Event> {
        self.0.iter()
    }
}

/// An attack playing.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Playing {
    /// Which of [`WEAPONS`] swings it, and which of its attacks.
    weapon: usize,
    attack: usize,
    /// Swung by the psionic blade.
    psionic: bool,
    /// Seconds in.
    t: f32,
    /// How much longer its contact frame holds: the hit-stop, once the blow
    /// is seen to land.
    stop: f32,
    /// Seconds by which it is over: before the next swing.
    by: f32,
}

impl Playing {
    fn attack(&self) -> &'static Attack {
        &WEAPONS[self.weapon].attacks[self.attack]
    }

    fn frame(&self) -> Option<usize> {
        self.attack().frame_at(self.t, self.stop, self.by)
    }
}

/// What a swing did, waiting to be seen.
#[derive(Clone, Debug, PartialEq)]
struct Blow {
    /// Seconds until the contact frame shows.
    due: f32,
    events: Vec<Event>,
}

/// What the hands are doing.
#[derive(Resource, Default)]
pub struct WeaponView {
    /// Which of [`WEAPONS`] is in hand, as drawn (it changes halfway
    /// through a change of weapons, out of view).
    weapon: usize,
    playing: Option<Playing>,
    /// The attack played last, (weapon, attack), and swings so far, in the
    /// run the sequence is seeded by.
    last: Option<(usize, usize)>,
    swings: u32,
    run: Option<u64>,
    /// The next attack, if one was asked for by name (scripts and tools).
    chosen: Option<String>,
    /// How settled into the rest pose: 0 lifted into its painted place for
    /// a swing, 1 at rest.
    rest: f32,
    /// Seconds into the current step's bob, and steps taken (the bob
    /// alternates sides).
    step: Option<f32>,
    steps: u32,
    /// How far the psionic blade has replaced the steel (0..1).
    psionic: f32,
    /// Seconds into changing weapons.
    swap: Option<f32>,
    /// Seconds into a shot of the bow, and how far down the weapon in hand
    /// has gone for it (0 in place, 1 out of view).
    shot: Option<f32>,
    dropped: f32,
    blow: Option<Blow>,
}

impl WeaponView {
    /// The weapon in hand, as drawn.
    pub fn weapon(&self) -> &'static Weapon {
        &WEAPONS[self.weapon]
    }

    /// Whether an attack is playing.
    pub fn attacking(&self) -> bool {
        self.playing.is_some()
    }

    /// The attack playing: its weapon, the attack, and seconds in.
    pub fn playing(&self) -> Option<(&'static Weapon, &'static Attack, f32)> {
        self.playing.map(|p| (&WEAPONS[p.weapon], p.attack(), p.t))
    }

    /// Whether what lies at `at` was dropped by a blow not yet seen to land
    /// (so it is not shown yet either).
    pub fn hides_loot_at(&self, at: GridPos) -> bool {
        self.blow.as_ref().is_some_and(|b| {
            b.events
                .iter()
                .any(|e| matches!(e, Event::GoldDropped { at: a, .. } if *a == at))
        })
    }

    /// Play the attack called `name` on the next swing, instead of the next
    /// in turn, if the weapon that swings has one (for scripts and tools).
    pub fn choose(&mut self, name: &str) {
        self.chosen = Some(name.to_owned());
    }

    /// Take up the weapon at this index of [`WEAPONS`], at rest.
    pub fn wield(&mut self, weapon: usize) {
        if weapon < WEAPONS.len() && weapon != self.weapon {
            self.weapon = weapon;
            if self.playing.is_some_and(|p| !p.psionic) {
                self.playing = None;
            }
            self.rest = 1.0;
        }
    }

    /// Start the next attack from its first frame (a new swing cuts the last
    /// one short), to be over `cooldown` seconds on: the psionic blade's,
    /// or the weapon in hand's.
    fn strike(&mut self, psionic: bool, seed: u64, cooldown: f32) {
        let weapon = if psionic { 0 } else { self.weapon };
        let table = &WEAPONS[weapon];
        let can: Vec<usize> = if psionic {
            table.psionic_attacks().collect()
        } else {
            (0..table.attacks.len()).collect()
        };
        if can.is_empty() {
            return;
        }
        let chosen = self
            .chosen
            .take()
            .and_then(|name| can.iter().copied().find(|&a| table.attacks[a].name == name));
        let last = self
            .last
            .filter(|l| l.0 == weapon)
            .and_then(|l| can.iter().position(|&a| a == l.1));
        let attack = chosen.unwrap_or_else(|| can[next_attack(can.len(), last, seed, self.swings)]);
        self.swings = self.swings.wrapping_add(1);
        self.last = Some((weapon, attack));
        // A swing puts the bow away at once.
        self.shot = None;
        self.dropped = 0.0;
        self.playing = Some(Playing {
            weapon,
            attack,
            psionic,
            t: 0.0,
            stop: 0.0,
            by: cooldown - END_MARGIN,
        });
    }

    /// The blow waiting is seen to land: what it did is shown, and if it
    /// struck, the contact frame holds (longer for a stagger).
    fn land(&mut self, shown: &mut Vec<Event>) {
        let Some(blow) = self.blow.take() else {
            return;
        };
        let staggered = blow.events.iter().find_map(|e| match e {
            Event::EnemyHurt { staggered, .. } => Some(*staggered),
            _ => None,
        });
        if let (Some(staggered), Some(p)) = (staggered, self.playing.as_mut()) {
            p.stop = if staggered { STAGGER_STOP } else { HIT_STOP };
        }
        shown.extend(blow.events);
    }

    /// Move everything on by `dt` seconds.
    fn advance(&mut self, dt: f32) {
        if let Some(p) = self.playing.as_mut() {
            p.t += dt;
        }
        if self.playing.is_some_and(|p| p.frame().is_none()) {
            self.playing = None;
        }
        if let Some(b) = self.blow.as_mut() {
            b.due -= dt;
        }
        self.rest = if self.playing.is_some() {
            (self.rest - dt / LIFT_SECS).max(0.0)
        } else {
            (self.rest + dt / SETTLE_SECS).min(1.0)
        };
        self.step = self.step.map(|s| s + dt).filter(|&s| s < BOB_SECS);
        self.swap = self.swap.map(|s| s + dt).filter(|&s| s < tuning::SWAP_SECS);
        let shot = BOW.attacks[0].duration();
        self.shot = self.shot.map(|s| s + dt).filter(|&s| s < shot);
        self.dropped = if self.shot.is_some() {
            (self.dropped + dt / DROP_SECS).min(1.0)
        } else {
            (self.dropped - dt / RAISE_SECS).max(0.0)
        };
    }

    /// Take in this frame's events, after `dt` seconds: start attacks,
    /// changes and shots, hold back what each swing did until it is seen to
    /// land, and show the rest. `blade` is the psionic blade's swings left,
    /// `cooldown` the seconds until the next swing.
    fn take_in(
        &mut self,
        events: &[Event],
        dt: f32,
        blade: u8,
        seed: u64,
        cooldown: f32,
        shown: &mut Vec<Event>,
    ) {
        // A new run: its swings are counted afresh, and a blow from the
        // last one is never seen.
        if self.run != Some(seed) {
            *self = WeaponView {
                run: Some(seed),
                weapon: self.weapon,
                chosen: self.chosen.take(),
                rest: 1.0,
                ..default()
            };
        }
        self.advance(dt);
        if self.blow.as_ref().is_some_and(|b| b.due <= DUE_SLACK) {
            self.land(shown);
        }
        let mut i = 0;
        while let Some(&event) = events.get(i) {
            i += 1;
            match event {
                Event::Swung { hit } => {
                    // A blow still waiting is seen first: a swing never
                    // hides the last.
                    self.land(shown);
                    shown.push(event);
                    let mut did = Vec::new();
                    while let Some(&next) = events.get(i).filter(|&&e| part_of_the_blow(e, hit)) {
                        did.push(next);
                        i += 1;
                    }
                    let psionic = blade > 0 || did.contains(&Event::BladeFaded);
                    self.strike(psionic, seed, cooldown);
                    if !did.is_empty() {
                        let due = self.playing.map_or(0.0, |p| p.attack().contact_at());
                        self.blow = Some(Blow { due, events: did });
                    }
                }
                Event::Swapped { .. } => {
                    self.swap = Some(0.0);
                    self.playing = None;
                    shown.push(event);
                }
                Event::Launched {
                    missile: Missile::Arrow,
                    ..
                } => {
                    self.shot = Some(0.0);
                    self.playing = None;
                    shown.push(event);
                }
                Event::Moved { .. } => {
                    self.step = Some(0.0);
                    self.steps += 1;
                    shown.push(event);
                }
                _ => shown.push(event),
            }
        }
    }

    /// How far the weapon in hand is put down, 0 in place to 1 out of view:
    /// halfway through a change of weapons, and through a shot of the bow.
    fn put_down(&self) -> f32 {
        let half = tuning::SWAP_SECS / 2.0;
        let swap = self
            .swap
            .map_or(0.0, |s| ease(1.0 - (s - half).abs() / half));
        swap.max(ease(self.dropped))
    }

    /// The sway of breath and step, in canvas pixels, at `t` seconds.
    fn sway(&self, t: f32) -> Vec2 {
        let mut sway = Vec2::new(
            SWAY_PX.0 * (t * 1.1).sin(),
            SWAY_PX.1 * (0.5 + 0.5 * (t * 2.2).sin()),
        );
        if let Some(s) = self.step {
            let k = (s / BOB_SECS * std::f32::consts::PI).sin();
            let side = if self.steps.is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            sway += Vec2::new(BOB_PX.0 * k * side, BOB_PX.1 * k);
        }
        sway
    }
}

/// Whether `event`, following a swing that struck `hit`, is part of what
/// the swing did. The core lists those right after the swing: the creature
/// hurt and perhaps killed, its gold and XP, a level gained, the psionic
/// blade's last swing.
fn part_of_the_blow(event: Event, hit: Option<EnemyId>) -> bool {
    match event {
        Event::EnemyHurt { id, .. } | Event::EnemyDied { id, .. } => hit == Some(id),
        Event::GoldDropped { .. }
        | Event::GainedXp { .. }
        | Event::LeveledUp { .. }
        | Event::BladeFaded => true,
        _ => false,
    }
}

/// The attack for the `n`th swing of the run seeded `seed`, out of
/// `count`, after `last`: never the same one twice running.
fn next_attack(count: usize, last: Option<usize>, seed: u64, n: u32) -> usize {
    let roll = zrpg_core::rng::mix64(seed ^ ATTACK_SALT ^ (u64::from(n) << 32)) as usize;
    match last {
        Some(last) if count > 1 => {
            let k = roll % (count - 1);
            k + usize::from(k >= last)
        }
        _ => roll % count.max(1),
    }
}

/// Where a frame is anchored on a canvas larger than it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Anchor {
    /// Runs off the frame's left edge but not its right.
    left: bool,
    /// Runs off the frame's top edge but not its bottom.
    top: bool,
}

/// Which edges of each frame its painting touches, by frame; and the top
/// row of frame `top_of`, if anything is painted in it.
fn anchors(image: &Image, grid: (u32, u32), top_of: usize) -> (Vec<Anchor>, Option<u32>) {
    let Some(data) = image.data.as_ref() else {
        return (Vec::new(), None);
    };
    let width = image.width() as usize;
    let (w, h) = (screen::WIDTH as usize, screen::HEIGHT as usize);
    let alpha = |x: usize, y: usize| data[(y * width + x) * 4 + 3];
    let corner = |i: u32| ((i % grid.0) as usize * w, (i / grid.0) as usize * h);
    let anchors = (0..grid.0 * grid.1)
        .map(|i| {
            let (x0, y0) = corner(i);
            let column = |x: usize| (0..h).any(|y| alpha(x0 + x, y0 + y) >= SOLID);
            let row = |y: usize| (0..w).any(|x| alpha(x0 + x, y0 + y) >= SOLID);
            Anchor {
                left: column(0) && !column(w - 1),
                top: row(0) && !row(h - 1),
            }
        })
        .collect();
    let (x0, y0) = corner(top_of as u32);
    let top = (0..h).find(|&y| (0..w).any(|x| alpha(x0 + x, y0 + y) >= SOLID));
    (anchors, top.map(|y| y as u32))
}

/// One sheet, ready to draw.
struct SheetArt {
    layout: Handle<TextureAtlasLayout>,
    steel: Handle<Image>,
    psionic: Option<Handle<Image>>,
    anchors: Vec<Anchor>,
}

/// A weapon's sheets, ready to draw, and how far it goes down to be out of
/// view from its rest pose.
struct WeaponArt {
    sheets: Vec<SheetArt>,
    drop: f32,
}

#[derive(Resource)]
struct Sheets {
    weapons: Vec<WeaponArt>,
    bow: WeaponArt,
}

/// A layer of the hands on screen: the weapon in hand, the psionic blade
/// over it, or the bow.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Overlay {
    Steel,
    Psionic,
    Bow,
}

fn load(
    weapon: &Weapon,
    images: &mut Assets<Image>,
    layouts: &mut Assets<TextureAtlasLayout>,
) -> WeaponArt {
    let mut top = None;
    let sheets = weapon
        .sheets
        .iter()
        .enumerate()
        .map(|(i, sheet)| {
            let steel = textures::embedded(sheet.png);
            let (anchors, idle_top) = anchors(&steel, sheet.grid, weapon.idle);
            if i == 0 {
                top = idle_top;
            }
            SheetArt {
                layout: layouts.add(TextureAtlasLayout::from_grid(
                    UVec2::new(screen::WIDTH, screen::HEIGHT),
                    sheet.grid.0,
                    sheet.grid.1,
                    None,
                    None,
                )),
                steel: images.add(steel),
                psionic: sheet.psionic.map(|png| images.add(textures::embedded(png))),
                anchors,
            }
        })
        .collect();
    let lowest = top.unwrap_or(0) as f32 + weapon.rest.y;
    WeaponArt {
        sheets,
        drop: screen::HEIGHT as f32 - lowest + DROP_MARGIN,
    }
}

fn spawn(
    mut commands: Commands,
    cams: Query<Entity, With<PlayerCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let sheets = Sheets {
        weapons: WEAPONS
            .iter()
            .map(|w| load(w, &mut images, &mut layouts))
            .collect(),
        bow: load(&BOW, &mut images, &mut layouts),
    };
    let first = &sheets.weapons[0].sheets[0];
    let frame = |image: Handle<Image>| {
        ImageNode::from_atlas_image(
            image,
            TextureAtlas {
                layout: first.layout.clone(),
                index: SWORD.idle,
            },
        )
        .with_color(Color::NONE)
    };
    let placed = Node {
        position_type: PositionType::Absolute,
        width: px(screen::WIDTH),
        height: px(screen::HEIGHT),
        ..default()
    };
    commands
        .spawn((
            UiTargetCamera(cam),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
        ))
        .with_children(|root| {
            // Beneath every other piece of the HUD, with the psionic blade
            // and then the vignette just above it.
            for (overlay, z) in [
                (Overlay::Steel, -3),
                (Overlay::Bow, -3),
                (Overlay::Psionic, -2),
            ] {
                root.spawn((
                    overlay,
                    frame(first.steel.clone()),
                    placed.clone(),
                    GlobalZIndex(z),
                ));
            }
        });
    commands.insert_resource(sheets);
}

/// T (pad RT) changes weapons, on the equipment screen too (which shows
/// the change), but not while an ability is being chosen. In auto mode the
/// bot fights with the sword, so it takes the sword back up.
fn change(
    actions: Res<Actions>,
    auto: Res<AutoMode>,
    picker: Res<crate::picker::Picker>,
    mut run: ResMut<Run>,
    mut writer: MessageWriter<GameEvent>,
    mut buf: Local<Vec<Event>>,
) {
    if picker.holds_the_game() || !run.player.is_alive() {
        return;
    }
    let bot_wants_the_sword = auto.0 && run.player.weapon() == Some(Gear::Scepter);
    if actions.just_pressed(Action::Swap) || bot_wants_the_sword {
        run.apply(Command::Swap, &mut buf);
    }
    publish(&mut buf, &mut writer);
}

/// Swings start attacks and hold back what they did until it is seen;
/// changes of weapon and shots put the weapon down; steps bob it. Then the
/// weapon in hand follows the core's, and the psionic blade forms or fades.
fn react(
    time: Res<Time>,
    run: Res<Run>,
    mut events: MessageReader<GameEvent>,
    mut view: ResMut<WeaponView>,
    mut shown: ResMut<Shown>,
) {
    let dt = time.delta_secs();
    let events: Vec<Event> = events.read().map(|e| e.0).collect();
    shown.0.clear();
    // The cooldown the swing just set (less any tick since).
    let cooldown = run.player.attack_cooldown + dt;
    view.take_in(
        &events,
        dt,
        run.player.blade,
        run.run_seed,
        cooldown,
        &mut shown.0,
    );
    // The weapon in hand follows the core's, changing hands out of view.
    let want = index_of(run.player.weapon());
    let half = tuning::SWAP_SECS / 2.0;
    if want != view.weapon && view.swap.is_none_or(|s| s >= half) {
        view.wield(want);
    }
    // The blade lasts while the core says, and until its last blow is seen.
    let lit = run.player.blade > 0
        || view
            .blow
            .as_ref()
            .is_some_and(|b| b.events.contains(&Event::BladeFaded));
    view.psionic = if lit {
        (view.psionic + dt / BLADE_FORMS_SECS).min(1.0)
    } else {
        (view.psionic - dt / BLADE_FADES_SECS).max(0.0)
    };
}

/// Smoothstep: eases in and out.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The colour the weapon is drawn in, at `t` seconds: the place's light at
/// a steady strength, flickering with the torch in your hand; `fill` is the
/// light that fills the place where you stand.
fn place_light(look: &Look, sunlit: bool, fill: Color, t: f32) -> Color {
    if sunlit {
        return SUNLIT;
    }
    // A colour at luminance 1: its hue and saturation, no brightness.
    let unit = |c: Color| {
        let c = c.to_linear();
        let y = c.luminance().max(1e-4);
        LinearRgba::rgb(c.red / y, c.green / y, c.blue / y)
    };
    let light = unit(look.torch).mix(&unit(fill), FILL_SHARE);
    let tint = LinearRgba::WHITE.mix(&light, PLACE_TINT);
    let k = BRIGHTNESS * crate::lighting::hand_torch_flicker(t);
    Color::LinearRgba(LinearRgba::rgb(tint.red * k, tint.green * k, tint.blue * k))
}

/// What one layer shows: which weapon's art, which sheet and frame, how
/// settled into the rest pose, and how far put down.
struct Pose<'a> {
    art: &'a WeaponArt,
    table: &'static Weapon,
    sheet: usize,
    frame: usize,
    settled: f32,
    down: f32,
}

/// Play the attacks, settle into the rest pose, sway and bob, light the
/// weapon by the place and form or fade the psionic blade.
#[allow(clippy::too_many_arguments)]
fn carry(
    time: Res<Time>,
    run: Res<Run>,
    canvas: Res<Canvas>,
    hold: crate::Hold,
    map: Res<crate::automap::MapMode>,
    sheets: Option<Res<Sheets>>,
    view: Res<WeaponView>,
    cams: Query<&AmbientLight, With<PlayerCamera>>,
    mut overlays: Query<(&Overlay, &mut ImageNode, &mut Node, &mut Visibility)>,
) {
    let Some(sheets) = sheets else {
        return;
    };
    let t = time.elapsed_secs();
    let look = Look::of(&run.floor);
    let fill = cams
        .single()
        .map_or(look.ambient_color, |ambient| ambient.color);
    let light = place_light(&look, run.floor.place == Place::Ruins, fill, t);
    // Put the weapon down while a screen covers the view or the map fills
    // it, and when you fall.
    let busy = hold.covers_the_view() || *map == crate::automap::MapMode::Full;
    let able = run.player.is_alive() && !busy;
    let shimmer = 0.85 + 0.15 * (t * 9.0).sin();
    let settled = ease(view.rest);
    let down = view.put_down();
    let sway = view.sway(t);
    let in_hand = view.weapon;

    for (overlay, mut image, mut node, mut visibility) in &mut overlays {
        // The weapon in hand plays its own attacks; the psionic blade, the
        // sword's in violet; the bow only its shot.
        let (pose, color) = match *overlay {
            Overlay::Steel => {
                let (sheet, frame) = match view.playing {
                    Some(p) if p.weapon == in_hand => {
                        (p.attack().sheet, p.frame().unwrap_or(WEAPONS[in_hand].idle))
                    }
                    _ => (0, WEAPONS[in_hand].idle),
                };
                let pose = Pose {
                    art: &sheets.weapons[in_hand],
                    table: &WEAPONS[in_hand],
                    sheet,
                    frame,
                    settled,
                    down,
                };
                (Some(pose), light.with_alpha(1.0 - view.psionic))
            }
            Overlay::Psionic => {
                let (sheet, frame) = match view.playing {
                    Some(p) if p.psionic => (p.attack().sheet, p.frame().unwrap_or(SWORD.idle)),
                    _ => (0, SWORD.idle),
                };
                let pose = Pose {
                    art: &sheets.weapons[0],
                    table: &SWORD,
                    sheet,
                    frame,
                    settled,
                    down,
                };
                let glow = Color::srgba(1.0, 1.0, 1.0, view.psionic * shimmer);
                ((view.psionic > 0.0).then_some(pose), glow)
            }
            Overlay::Bow => {
                let frame = view
                    .shot
                    .and_then(|s| BOW.attacks[0].frame_at(s, 0.0, f32::INFINITY));
                let pose = frame.map(|frame| Pose {
                    art: &sheets.bow,
                    table: &BOW,
                    sheet: 0,
                    frame,
                    settled: 0.0,
                    down: 0.0,
                });
                (pose, light)
            }
        };
        let shown = match &pose {
            Some(_) if able => Visibility::Inherited,
            _ => Visibility::Hidden,
        };
        if *visibility != shown {
            *visibility = shown;
        }
        let Some(pose) = pose else {
            continue;
        };
        let art = &pose.art.sheets[pose.sheet];
        let psionic = *overlay == Overlay::Psionic;
        let sheet_image = match (&art.psionic, psionic) {
            (Some(glow), true) => glow,
            _ => &art.steel,
        };
        if image.image != *sheet_image {
            image.image = sheet_image.clone();
        }
        if let Some(atlas) = image.texture_atlas.as_mut() {
            if atlas.layout != art.layout {
                atlas.layout = art.layout.clone();
            }
            if atlas.index != pose.frame {
                atlas.index = pose.frame;
            }
        }
        if image.color != color {
            image.color = color;
        }

        // Where the frame goes: its corner at the canvas's bottom right (or
        // left, or top; see `Anchor`), then the rest pose, eased, with the
        // breath and the step on top, and put down out of view as asked.
        let anchor = art.anchors.get(pose.frame).copied().unwrap_or_default();
        let (cw, ch) = (canvas.width as f32, canvas.height as f32);
        let (fw, fh) = (screen::WIDTH as f32, screen::HEIGHT as f32);
        let mut offset = (pose.table.rest + sway) * pose.settled;
        offset.y += pose.art.drop * pose.down;
        // A frame that runs off its left (or top) edge never moves right
        // (or down) of its anchor, which would show where its painting ends.
        if anchor.left {
            offset.x = offset.x.min(0.0);
        }
        if anchor.top {
            offset.y = offset.y.min(0.0);
        }
        let at = Vec2::new(
            if anchor.left { 0.0 } else { cw - fw },
            if anchor.top { 0.0 } else { ch - fh },
        ) + offset;
        let (left, top) = (px(at.x.round()), px(at.y.round()));
        if node.left != left || node.top != top {
            node.left = left;
            node.top = top;
        }
    }
}

/// Every opaque pixel of a weapon's idle frame, as drawn at rest on a
/// 320 x 240 canvas.
#[cfg(test)]
fn at_rest(weapon: &Weapon) -> Vec<(i32, i32)> {
    let image = textures::embedded(weapon.sheets[0].png);
    let data = image.data.as_ref().expect("decoded");
    let width = image.width() as usize;
    let (cols, _) = weapon.sheets[0].grid;
    let (x0, y0) = (
        (weapon.idle as u32 % cols) * screen::WIDTH,
        (weapon.idle as u32 / cols) * screen::HEIGHT,
    );
    let mut out = Vec::new();
    for y in 0..screen::HEIGHT {
        for x in 0..screen::WIDTH {
            let i = (((y0 + y) as usize) * width + (x0 + x) as usize) * 4 + 3;
            if data[i] >= SOLID {
                out.push((
                    x as i32 + weapon.rest.x as i32,
                    y as i32 + weapon.rest.y as i32,
                ));
            }
        }
    }
    out
}

/// The top row of the weapon at rest within the `width` columns at the
/// canvas's right edge, or `None` if it shows none there.
#[cfg(test)]
pub(crate) fn rest_top_at_right(weapon: &Weapon, width: i32) -> Option<i32> {
    at_rest(weapon)
        .into_iter()
        .filter(|&(x, y)| {
            x >= screen::WIDTH as i32 - width
                && x < screen::WIDTH as i32
                && y < screen::HEIGHT as i32
        })
        .map(|(_, y)| y)
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every table: the weapons in hand and the bow.
    fn every_weapon() -> impl Iterator<Item = &'static Weapon> {
        WEAPONS.iter().chain([&BOW])
    }

    #[test]
    fn every_attack_lands_early_and_is_over_before_the_next() {
        for weapon in every_weapon() {
            for attack in weapon.attacks {
                let what = format!("{} {}", weapon.name, attack.name);
                // Contact shows by about 110 ms, as the core lands the blow
                // at the press.
                let contact = attack.contact_at();
                assert!(contact <= 0.11 + 1e-6, "{what}: contact at {contact}");
                let total = attack.duration();
                assert!(total < weapon.cooldown, "{what}: {total} s outlasts it");
                // Even after a stagger's hit-stop, it is over in time.
                let by = weapon.cooldown - END_MARGIN;
                let end = attack.end(STAGGER_STOP, by);
                assert!(end <= weapon.cooldown, "{what}: ends at {end}");
                assert_eq!(attack.frame_at(0.0, 0.0, by), Some(attack.timeline[0].0));
                assert_eq!(
                    attack.frame_at(end + 0.001, STAGGER_STOP, by),
                    None,
                    "{what}"
                );
                // The contact frame shows from contact, for its own time and
                // the stop.
                let (frame, secs) = attack.timeline[attack.contact];
                for stop in [0.0, HIT_STOP, STAGGER_STOP] {
                    for t in [contact + 0.001, contact + secs + stop - 0.001] {
                        assert_eq!(attack.frame_at(t, stop, by), Some(frame), "{what} {t}");
                    }
                }
                let sheet = weapon.sheets[attack.sheet];
                let frames = sheet.grid.0 * sheet.grid.1;
                assert!(
                    attack.timeline.iter().all(|f| (f.0 as u32) < frames),
                    "{what}: a frame off the sheet"
                );
            }
        }
        assert!((SWORD.attacks[0].contact_at() - 0.11).abs() < 1e-6);
    }

    #[test]
    fn a_quicker_next_swing_quickens_the_recovery() {
        let forehand = &SWORD.attacks[0];
        // As painted when there is time.
        assert!((forehand.end(0.0, 0.48) - forehand.duration()).abs() < 1e-5);
        // Quick Hands at its most: over by 0.3 s, at most twice as fast.
        let quick = forehand.end(0.0, 0.28);
        assert!(
            quick < forehand.duration() && quick >= 0.28 - 1e-4,
            "{quick}"
        );
        let (before, after) = forehand.split();
        assert!(forehand.end(0.0, 0.0) >= before + after / MAX_PACE - 1e-6);
    }

    #[test]
    fn no_attack_comes_twice_running_and_runs_repeat() {
        let sequence = |weapon: usize, seed: u64| {
            let mut view = WeaponView {
                weapon,
                ..default()
            };
            (0..200)
                .map(|_| {
                    view.strike(false, seed, 0.5);
                    view.playing.expect("playing").attack
                })
                .collect::<Vec<_>>()
        };
        for (weapon, table) in WEAPONS.iter().enumerate() {
            for seed in [1, 5, 99] {
                let s = sequence(weapon, seed);
                assert!(s.windows(2).all(|w| w[0] != w[1]), "{}: {s:?}", table.name);
                for a in 0..table.attacks.len() {
                    assert!(s.contains(&a), "{}: never {}", table.name, a);
                }
                assert_eq!(s, sequence(weapon, seed), "{}: not repeatable", table.name);
            }
        }
        // Each run has its own sequence.
        assert_ne!(sequence(0, 1)[..20], sequence(0, 2)[..20]);
        // The scepter's two take turns.
        let s = sequence(1, 7);
        assert!(s.windows(2).all(|w| w[0] + w[1] == 1));
    }

    #[test]
    fn the_blade_swings_only_frames_it_has_in_violet() {
        let mut view = WeaponView {
            weapon: 1,
            ..default()
        };
        let mut seen = Vec::new();
        for _ in 0..40 {
            view.strike(true, 3, 0.5);
            let p = view.playing.expect("playing");
            assert_eq!(p.weapon, 0, "the blade is the sword's shape");
            assert!(SWORD.sheets[p.attack().sheet].psionic.is_some());
            seen.push(p.attack);
        }
        // Every cut has its violet frames, so the blade varies its blows too.
        assert!((0..SWORD.attacks.len()).all(|a| seen.contains(&a)));
        assert!(seen.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn a_chosen_attack_plays_next() {
        let mut view = WeaponView::default();
        view.choose("chop");
        view.strike(false, 1, 0.5);
        assert_eq!(view.playing.map(|p| p.attack().name), Some("chop"));
        view.choose("smash");
        view.strike(false, 1, 0.5);
        assert_ne!(view.playing.map(|p| p.attack().name), Some("smash"));
    }

    /// Run frames of `dt` seconds until `secs` have passed, collecting
    /// what is shown.
    fn play(view: &mut WeaponView, secs: f32, blade: u8, shown: &mut Vec<Event>) {
        let dt = 1.0 / 60.0;
        for _ in 0..(secs / dt).round() as usize {
            view.take_in(&[], dt, blade, 1, 0.5, shown);
        }
    }

    #[test]
    fn a_blow_is_seen_when_the_weapon_lands_it_once() {
        let at = GridPos::new(3, 1);
        let kill = [
            Event::Swung { hit: Some(4) },
            Event::EnemyHurt {
                id: 4,
                damage: 3,
                staggered: true,
            },
            Event::EnemyDied { id: 4, at },
            Event::GoldDropped { at, amount: 5 },
            Event::GainedXp { xp: 2 },
            // The next command's: shown at once.
            Event::Moved { from: at, to: at },
        ];
        let mut view = WeaponView::default();
        let mut shown = Vec::new();
        view.take_in(&kill, 1.0 / 60.0, 0, 1, 0.5, &mut shown);
        assert_eq!(shown, [kill[0], kill[5]]);
        // Its gold lies unseen until then.
        assert!(view.hides_loot_at(at) && !view.hides_loot_at(GridPos::new(9, 9)));
        let contact = view.playing.expect("swinging").attack().contact_at();
        // Nothing more until the contact frame.
        play(&mut view, contact - 0.02, 0, &mut shown);
        assert_eq!(shown.len(), 2);
        play(&mut view, 0.04, 0, &mut shown);
        assert_eq!(shown[2..], kill[1..5]);
        assert!(!view.hides_loot_at(at));
        // The contact frame holds for a stagger's hit-stop.
        let p = view.playing.expect("still swinging");
        assert_eq!(p.stop, STAGGER_STOP);
        assert_eq!(p.frame(), Some(p.attack().timeline[p.attack().contact].0));
        // And it is never shown again.
        play(&mut view, 1.0, 0, &mut shown);
        assert_eq!(shown.len(), 6);
        assert!(!view.attacking());
    }

    #[test]
    fn the_blow_is_seen_on_the_frame_its_contact_shows() {
        let dt = 1.0 / 60.0;
        for (weapon, table) in WEAPONS.iter().enumerate() {
            for (a, attack) in table.attacks.iter().enumerate() {
                let mut view = WeaponView {
                    weapon,
                    ..default()
                };
                let mut shown = Vec::new();
                view.choose(attack.name);
                let hurt = Event::EnemyHurt {
                    id: 2,
                    damage: 1,
                    staggered: false,
                };
                // The run's first frame, then the swing.
                view.take_in(&[], dt, 0, 1, 0.5, &mut shown);
                view.take_in(
                    &[Event::Swung { hit: Some(2) }, hurt],
                    dt,
                    0,
                    1,
                    1.0,
                    &mut shown,
                );
                assert_eq!(view.playing.map(|p| p.attack), Some(a));
                let contact = attack.timeline[attack.contact].0;
                for _ in 0..30 {
                    let seen = shown.contains(&hurt);
                    let showing = view.playing.and_then(|p| p.frame());
                    assert_eq!(seen, showing == Some(contact) || seen, "{}", attack.name);
                    if showing == Some(contact) {
                        assert!(seen, "{}: contact shown, blow not seen", attack.name);
                        break;
                    }
                    assert!(!seen, "{}: blow seen before contact", attack.name);
                    view.take_in(&[], dt, 0, 1, 1.0, &mut shown);
                }
            }
        }
    }

    #[test]
    fn a_new_swing_shows_the_last_blow_first() {
        let first = [
            Event::Swung { hit: Some(1) },
            Event::EnemyHurt {
                id: 1,
                damage: 2,
                staggered: false,
            },
        ];
        let second = [
            Event::Swung { hit: Some(1) },
            Event::EnemyHurt {
                id: 1,
                damage: 2,
                staggered: false,
            },
        ];
        let mut view = WeaponView::default();
        let mut shown = Vec::new();
        view.take_in(&first, 0.01, 0, 1, 0.5, &mut shown);
        view.take_in(&second, 0.01, 0, 1, 0.5, &mut shown);
        assert_eq!(shown, [first[0], first[1], second[0]]);
        // A miss holds nothing back, and a swap or a shot never loses a
        // blow: it is seen on time.
        let mut view = WeaponView::default();
        let mut shown = Vec::new();
        view.take_in(&[Event::Swung { hit: None }], 0.01, 0, 1, 0.5, &mut shown);
        assert!(view.blow.is_none());
        view.take_in(&first, 0.01, 0, 1, 0.5, &mut shown);
        view.take_in(
            &[Event::Swapped {
                weapon: Gear::Scepter,
            }],
            0.01,
            0,
            1,
            0.5,
            &mut shown,
        );
        play(&mut view, 0.2, 0, &mut shown);
        assert_eq!(
            shown
                .iter()
                .filter(|e| matches!(e, Event::EnemyHurt { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn the_blades_last_swing_fades_when_it_lands() {
        let last = [Event::Swung { hit: None }, Event::BladeFaded];
        let mut view = WeaponView::default();
        let mut shown = Vec::new();
        view.take_in(&last, 0.01, 0, 1, 0.5, &mut shown);
        let p = view.playing.expect("swinging");
        assert!(p.psionic, "the blade swings its last");
        assert_eq!(shown, [last[0]]);
        play(&mut view, 0.15, 0, &mut shown);
        assert_eq!(shown, last);
    }

    #[test]
    fn changing_weapons_and_shooting_put_the_weapon_down_and_back() {
        let mut view = WeaponView::default();
        let mut shown = Vec::new();
        let swap = [Event::Swapped {
            weapon: Gear::Scepter,
        }];
        view.take_in(&swap, 0.0, 0, 1, 0.5, &mut shown);
        play(&mut view, tuning::SWAP_SECS / 2.0, 0, &mut shown);
        assert!(view.put_down() > 0.95);
        play(&mut view, tuning::SWAP_SECS / 2.0 + 0.02, 0, &mut shown);
        assert_eq!(view.put_down(), 0.0);
        // The bow: down for the shot, up again after.
        let shot = [Event::Launched {
            id: 0,
            missile: Missile::Arrow,
            from: GridPos::new(1, 1),
            dir: zrpg_core::Facing::North,
        }];
        view.take_in(&shot, 0.0, 0, 1, 0.5, &mut shown);
        play(&mut view, DROP_SECS + 0.02, 0, &mut shown);
        assert_eq!(view.put_down(), 1.0);
        play(
            &mut view,
            BOW.attacks[0].duration() + RAISE_SECS,
            0,
            &mut shown,
        );
        assert_eq!(view.put_down(), 0.0);
        assert!(view.shot.is_none());
    }

    #[test]
    fn every_weapon_rests_low_at_the_right_off_the_vanishing_point() {
        for weapon in &WEAPONS {
            let pixels: Vec<_> = at_rest(weapon)
                .into_iter()
                .filter(|&(x, y)| x < screen::WIDTH as i32 && y < screen::HEIGHT as i32)
                .collect();
            assert!(pixels.len() > 1500, "{}: hardly shows", weapon.name);
            let centre = (screen::WIDTH as i32 / 2, screen::HEIGHT as i32 / 2);
            let nearest = pixels
                .iter()
                .map(|&(x, y)| ((x - centre.0).pow(2) + (y - centre.1).pow(2)) as f32)
                .fold(f32::MAX, f32::min)
                .sqrt();
            assert!(
                nearest > 40.0,
                "{}: {nearest} px from the centre",
                weapon.name
            );
            // Right of the middle, below the horizon.
            assert!(
                pixels.iter().all(|&(x, y)| x > 196 && y > 96),
                "{}",
                weapon.name
            );
            // The hilt and the hand show, in the bottom-right corner.
            let corner = pixels.iter().filter(|&&(x, y)| x > 260 && y > 200).count();
            assert!(
                corner > 400,
                "{}: {corner} px of hilt and hand",
                weapon.name
            );
        }
    }

    #[test]
    fn frames_run_off_where_they_should() {
        let edges = |weapon: &Weapon, sheet: usize| {
            let s = weapon.sheets[sheet];
            anchors(&textures::embedded(s.png), s.grid, weapon.idle)
        };
        let (a, top) = edges(&SWORD, 0);
        assert_eq!(a.len(), 12);
        assert_eq!(top, Some(78));
        // The follow-through and the finish leave by the left.
        assert!(a[5].left && a[6].left);
        // Rest, wind-up, contact and recovery enter from the right.
        for i in [0, 1, 2, 3, 4, 8, 9, 10, 11] {
            assert_eq!(a[i], Anchor::default(), "frame {i}");
        }
        // The backhand's wind-up comes from the left; the sweep leaves by it.
        assert!(edges(&SWORD, 1).0[1].left);
        assert!(edges(&SCEPTER, 0).0[6].left);
        // The bow's first frame is empty: nothing at rest.
        assert_eq!(edges(&BOW, 0).1, None);
    }

    #[test]
    fn light_is_steady_and_coloured_by_the_place() {
        let crypt = Look::stage(zrpg_core::Theme::Crypt);
        let lit = place_light(&crypt, false, crypt.ambient_color, 0.0).to_linear();
        // Warm, as the candles burn, and bright: never the dim brown of a
        // small torch's share.
        assert!(lit.red > lit.blue, "{lit:?}");
        assert!(lit.luminance() > 0.7, "{lit:?}");
        // The same in every stage, whatever torch is in your hand.
        for theme in zrpg_core::Theme::ALL {
            let look = Look::stage(theme);
            let c = place_light(&look, false, look.ambient_color, 0.0).to_linear();
            assert!(c.luminance() > 0.7, "{theme:?}: {c:?}");
        }
        assert_eq!(place_light(&Look::RUINS, true, Color::WHITE, 3.0), SUNLIT);
    }
}
