//! The weapons in hand, drawn over the view.
//!
//! A weapon is one or more sheets of whole-screen 320 x 240 overlays
//! (atlases, as `tools/make_sword.py` and `tools/make_weapon_view.py` make
//! them) and a small table, [`Weapon`]: the gear it is, its sheets, the
//! frame it rests on, where that frame sits at rest, and its attacks, each a
//! timeline of (frame, seconds) on one sheet with the step where the blow
//! lands.
//!
//! Frames are drawn as painted, never stretched. Each sits with its
//! bottom-right corner at the canvas's, where the arm enters; on a canvas
//! shorter than a frame it is centred up and down instead, so what was
//! painted at the view's centre stays there. On a wider canvas, a frame
//! whose painting runs off its left edge (a swing leaving the view) is
//! anchored at the canvas's left, so it leaves by the canvas's own edge;
//! and while an attack plays, every frame with nothing but the sleeve
//! running off its right edge moves in by the canvas's margin, so the blow
//! lands at the centre, where the creature stands. On a taller canvas, a
//! frame that runs off its top rises to meet the canvas's top. Each frame is
//! loaded padded to the right and below with its sleeve carried on past the
//! painting's edge ([`PAD`]), so a frame moved in or up still has its arm
//! reaching the canvas's edge.
//!
//! The sword has five attacks (the kit's forehand, a rising backhand, an
//! overhead chop, a thrust and a diagonal cut), the gilded scepter three (a
//! smash, a sweep and a low cross-body sweep). Each swing plays the next of a sequence seeded by the run, never
//! the same one twice running. The psionic blade swings the sword's cuts in
//! violet light, with the sword or the scepter in hand.
//!
//! The rune gauntlets are drawn otherwise (`fist_view.rs`): two hands, each
//! its own layer of cells as wide as the widest canvas, centred, with its
//! own rest; their light (the runes, the lightning, the sparks) is added to
//! the picture, not painted over it, over the vignette too, each cut drawn
//! by one of the materials made for it as they load ([`FistLights`]).
//! Their blows are the core's, not a sequence: jabs that change hands
//! every time, and the heavy double punch once both runes are lit. A hand
//! settles back in the pose it last swung in, then in its rest's, its fist
//! on one path, even when the next blow cuts its own short.
//! What a blow did shows at its contact frame, as for every weapon: the
//! rune it lights (or the runes going out), and sparks where it lands, a
//! short burst for a hit and the whole burst for a stagger or a kill, which
//! end as the next blow starts. In the psionic state they are lightning
//! fists: both rise into a raised guard crackling violet, and a blow flares
//! violet as it lands. The guard turns the rune plates away, so a hand
//! whose rune is lit crackles in the rune's cyan instead: the string still
//! shows.
//!
//! The core lands a blow the instant Attack is pressed; the weapon is seen
//! to land it a moment later, at its attack's contact frame. So what the
//! blow did (the creature's flinch and its death, the sounds, the gold, the
//! XP, the blade coming apart) is held back until then: presentation reads
//! [`Shown`], this frame's events as the player sees them, not the core's.
//! The core's state moves at once. When the blow lands the contact frame
//! holds a moment (a hit-stop), longer for a stagger, and the frames after
//! it quicken to be over before the next swing. While a screen holds the
//! game (`Hold`), all of this holds still too.
//!
//! At rest the weapon is drawn lower and further right than painted: the
//! blade or head sits low at the right edge, below the view's centre, with
//! the hand out of view; it is seen whole only in a swing. A swing lifts the
//! weapon that swings into place in 40 ms and it settles back over 150 ms
//! after; a layer whose weapon is not swinging stays at rest. Changing
//! weapons lowers one out of view and raises the other; a shot of the bow
//! puts the weapon in hand away at once while the bow is drawn and loosed,
//! and raises it after. It is lit by the place (the colour of its light and
//! the flicker of the torch in your hand) at a steady strength, sways as you
//! breathe and bobs as you walk. The psionic blade is the sword's frames in
//! violet light, drawn over the steel.

use std::cmp::Ordering;
use std::collections::VecDeque;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zrpg_core::archery::{Missile, tuning as arrow_tuning};
use zrpg_core::game::tuning;
use zrpg_core::{Blow, Command, EnemyId, Event, Gear, GridPos, Place};

use crate::atmosphere::Look;
use crate::auto::AutoMode;
use crate::fist_view::{self, FistLight, HandArt, LEFT, RIGHT};
use crate::input::{Action, Actions};
use crate::screen::{self, Canvas};
use crate::view::PlayerCamera;
use crate::{Frame, GameEvent, Run, publish, textures};

/// A sheet of whole-screen 320 x 240 overlays, row-major, transparent
/// wherever nothing is painted.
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
    /// The gear it is in the core: the view draws this weapon while it is
    /// in the right hand (see [`index_of`]).
    pub gear: Gear,
    pub sheets: &'static [Sheet],
    /// The frame shown when no attack plays, on the first sheet.
    pub idle: usize,
    /// How far right and down of where it was painted the idle frame rests,
    /// in canvas pixels.
    pub rest: Vec2,
    pub attacks: &'static [Attack],
    /// Seconds from one swing to the next in the core (before Quick Hands):
    /// every attack is over sooner. (The gauntlets' differ by blow: see
    /// [`Weapon::cooldown_of`].)
    pub cooldown: f32,
    /// Drawn as two hands (the gauntlets, `fist_view.rs`), not from
    /// `sheets`: its attacks' timelines number `fist_view::STEPS`.
    pub hands: bool,
}

impl Weapon {
    /// The attacks the psionic blade can swing in this weapon's shape.
    fn psionic_attacks(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.attacks.len()).filter(|&a| {
            self.sheets
                .get(self.attacks[a].sheet)
                .is_some_and(|s| s.psionic.is_some())
        })
    }

    /// Seconds from attack `attack` to the next swing in the core.
    pub fn cooldown_of(&self, attack: usize) -> f32 {
        match fist_view::BLOWS.get(attack) {
            Some(blow) if self.hands => blow.cooldown(),
            _ => self.cooldown,
        }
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
/// chop, 7-8 the thrust, 9-13 the kit's own draw-back and recovery, and
/// 14-18 the diagonal cut (cells 1-5 of
/// `art/generated/sword-cut-v2/sword-cut-v2-poses.png`).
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
/// A diagonal cut, high right down through the lower centre to the low
/// left; the wrist rolls the blade down out of the view, the hand still at
/// the bottom edge, so the sword is never wholly gone; it rises point first,
/// and the kit's own return, raise and settle bring it to rest in the kit's
/// painting (the return between the rise and the raise, as the chop has it,
/// so the blade climbs in steps, not in one jump).
const CUT: [(usize, f32); 8] = [
    (14, 0.09), // wind-up, the blade upright at the right, no pommel
    (15, 0.06), // contact, down and left through the lower centre
    (16, 0.05), // follow-through, the point out of the bottom at the left
    (17, 0.04), // dropped: the blade below the view, the hand at the bottom
    (18, 0.05), // rising point first, the hand below the view
    (11, 0.05), // the kit's return, rising at the right
    (12, 0.05), // the kit's raise
    (13, 0.05), // the kit's settle
];

/// The sword: the kit's twelve overlays in a 4 x 3 sheet (from
/// `art/kits/first-person-sword-v02`, copied by `tools/make_sword.py`),
/// frame 0 held at rest, and four more cuts; each sheet also in violet
/// light for the psionic blade (made by `tools/make_spell_art.py`).
pub const SWORD: Weapon = Weapon {
    name: "sword",
    gear: Gear::Sword,
    sheets: &[
        Sheet {
            png: include_bytes!("../assets/sword.png"),
            psionic: Some(include_bytes!("../assets/sword_psionic.png")),
            grid: (4, 3),
        },
        Sheet {
            png: include_bytes!("../assets/weapons/sword_moves.png"),
            psionic: Some(include_bytes!("../assets/weapons/sword_moves_psionic.png")),
            grid: (4, 5),
        },
    ],
    idle: 0,
    // The point just below the view's centre and right of where a creature
    // a square ahead stands; the guard at the bottom edge, the hand below it.
    rest: Vec2::new(54.0, 46.0),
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
        Attack {
            name: "cut",
            sheet: 1,
            timeline: &CUT,
            contact: 1,
        },
    ],
    cooldown: tuning::ATTACK_COOLDOWN,
    hands: false,
};

/// The scepter's three blows, on `weapons/mace.png`: frames 1-3 the smash,
/// 4-6 the sweep, 7 empty (below the view), 8-10 the rest pose coming back
/// up, and 11-15 the cross-body sweep (cells 1-5 of
/// `art/generated/scepter-sweep-v1/scepter-sweep-v1-poses.png`). The
/// manifest's timings, with the smash's and the sweep's follow-through and
/// recovery held a little longer: it is heavy, and its next swing comes
/// later anyway (the cross holds as long in the manifest itself).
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
/// Low across the body: right to left through the lower centre, out at the
/// left, lowered with the hand still at the bottom edge, back up out of the
/// bottom and through the rest pose's own rise and settle.
const CROSS: [(usize, f32); 7] = [
    (11, 0.09), // coiled at the right, the head upright
    (12, 0.05), // contact, the head leading through the lower centre
    (13, 0.07), // follow-through, the head low at the left
    (14, 0.06), // lowered: the head below the view, the hand at the bottom
    (15, 0.06), // the head rising out of the bottom
    (9, 0.06),  // the rest pose's rise
    (10, 0.05), // the rest pose's settle
];

/// The gilded scepter: sixteen overlays in a 4 x 4 sheet, painted in the
/// sword's hand and sleeve (`tools/make_weapon_view.py`).
pub const SCEPTER: Weapon = Weapon {
    name: "scepter",
    gear: Gear::Scepter,
    sheets: &[Sheet {
        png: include_bytes!("../assets/weapons/mace.png"),
        psionic: None,
        grid: (4, 4),
    }],
    idle: 0,
    // Its bright head wholly below the view's centre (finial and all), and
    // right of where a creature a square ahead stands; the hand below view.
    rest: Vec2::new(30.0, 46.0),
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
        Attack {
            name: "cross",
            sheet: 0,
            timeline: &CROSS,
            contact: 1,
        },
    ],
    cooldown: tuning::SCEPTER_COOLDOWN,
    hands: false,
};

/// The hunting bow, drawn only while a shot plays (its frame 0 is empty):
/// the full draw, then loosed, the string at rest and the hand open. The
/// core's arrow flies from the press, so the draw shows only a moment and
/// the arrow is hidden until the release shows (`archery.rs`): never two
/// arrows at once.
const SHOT: [(usize, f32); 2] = [(1, 0.04), (2, 0.30)];
pub const BOW: Weapon = Weapon {
    name: "bow",
    gear: Gear::HuntingBow,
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
    hands: false,
};

/// The gauntlets' blows, as `tools/fist_view.json` times them: each a
/// timeline of `fist_view::STEPS` with contact at 100 ms, on the sword's
/// beat. A jab: up off its rest, in across the centre, back and home; the
/// other hand stays at rest. Its contact step is short, so the hit-stop is
/// its hold: a snap, not a pose.
const JAB_LEFT: [(usize, f32); 6] = [
    (0, 0.05),
    (1, 0.05),
    (2, 0.04),
    (3, 0.06),
    (4, 0.06),
    (5, 0.05),
];
const JAB_RIGHT: [(usize, f32); 6] = [
    (6, 0.05),
    (7, 0.05),
    (8, 0.04),
    (9, 0.06),
    (10, 0.06),
    (11, 0.05),
];
/// The heavy: both fists up in a guard crackling with lightning, in,
/// flying together and meeting at the centre in a flash, the deep pose
/// held about 0.1 s with its hit-stop (the heavy always staggers), then
/// parting with the arcs still round them and settling low and slow. Its
/// weight is spent in that recovery: the next blow comes later
/// (`zrpg_core::fists`), and the hands come back to rest just as it is
/// allowed.
const DOUBLE_PUNCH: [(usize, f32); 6] = [
    (12, 0.04),
    (13, 0.03),
    (14, 0.03),
    (15, 0.02),
    (16, 0.08),
    (17, 0.19),
];

/// The rune gauntlets (`fist_view.rs`): attacks in the order of
/// `fist_view::BLOWS`.
pub const GAUNTLETS: Weapon = Weapon {
    name: "gauntlets",
    gear: Gear::Gauntlets,
    sheets: &[],
    idle: 0,
    rest: Vec2::ZERO,
    attacks: &[
        Attack {
            name: "jab_left",
            sheet: 0,
            timeline: &JAB_LEFT,
            contact: 2,
        },
        Attack {
            name: "jab_right",
            sheet: 0,
            timeline: &JAB_RIGHT,
            contact: 2,
        },
        Attack {
            name: "double_punch",
            sheet: 0,
            timeline: &DOUBLE_PUNCH,
            contact: 3,
        },
    ],
    cooldown: zrpg_core::fists::tuning::JAB_COOLDOWN,
    hands: true,
};

/// The weapons the right hand can hold, in the order T changes them. Every
/// right-hand gear needs one (a test checks); the HUD's weapon icons follow
/// this list.
pub const WEAPONS: [Weapon; 3] = [SWORD, SCEPTER, GAUNTLETS];

/// Which of [`WEAPONS`] the psionic blade takes the shape of, whatever is
/// in hand: the sword, whose sheets have violet frames.
pub const PSIONIC_FORM: usize = 0;
const _: () = assert!(WEAPONS[PSIONIC_FORM].sheets[0].psionic.is_some());

/// Which of [`WEAPONS`] is drawn for the gear in your right hand (the
/// first, if nothing is).
pub fn index_of(gear: Option<Gear>) -> usize {
    WEAPONS
        .iter()
        .position(|w| Some(w.gear) == gear)
        .unwrap_or(0)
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
/// After a shot of the bow the weapon in hand comes back up this fast.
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
/// The gauntlets' runes: seconds to light, and to go out (a heavy's
/// discharge, a miss); a rune that lights flashes this much brighter
/// for this long.
const RUNE_LIGHTS_SECS: f32 = 0.03;
const RUNE_FADES_SECS: f32 = 0.25;
const RUNE_FLASH: f32 = 0.8;
const RUNE_FLASH_SECS: f32 = 0.15;
/// How bright a lit rune is drawn (its light as made).
const RUNE_GAIN: f32 = 1.0;
/// The brightnesses a rune is drawn at, lighting, flashing and going out:
/// stepped, so each is a material made once (see [`FistLights`]).
const RUNE_LEVELS: [f32; 7] = [0.2, 0.4, 0.6, 0.8, RUNE_GAIN, 1.4, RUNE_GAIN + RUNE_FLASH];
/// How many steps the charged guard's bolts take toward the runes' cyan.
const CYAN_STEPS: usize = 4;
/// A lightning fist's blow flares this long from contact.
const FLARE_SECS: f32 = 0.12;
/// The sparks land within this many pixels of the contact point, either
/// way, so they never sit at one point of the screen.
const SPARK_JITTER: f32 = 2.0;
/// Seconds for the fists to rise into the charged guard, or come down.
const GUARD_SECS: f32 = 0.15;
/// The right hand's breath is this far behind the left's: never in step.
const RIGHT_HAND_LAG: f32 = 1.7;
/// Light drawn as made: each channel at its own brightness (rgb), and none
/// of it recoloured (a; see `fist_light.wgsl`).
const AS_MADE: Vec4 = Vec4::new(1.0, 1.0, 1.0, 0.0);

/// The frame as painted, in canvas pixels.
const FRAME: UVec2 = UVec2::new(screen::WIDTH, screen::HEIGHT);
/// Each frame is loaded with this much room to its right and below it,
/// where the sleeve is carried on past the painting's edge: as far as the
/// widest canvas's margin (2.4 times 240 rows) and a tall canvas's extra
/// rows.
pub const PAD: UVec2 = UVec2::new(128, 48);
/// What counts as an arm leaving a frame by an edge: sleeve-coloured
/// pixels reaching it at least this wide, looked at this far in, with at
/// least this many pixels in that band for each where it crosses (a thin
/// outline running along the edge is not an arm).
const ARM_CROSSING: usize = 6;
const ARM_BAND: usize = 48;
const ARM_DEPTH: usize = 6;

pub struct WeaponViewPlugin;

impl Plugin for WeaponViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(fist_view::FistLightPlugin)
            .init_resource::<WeaponView>()
            .init_resource::<Shown>()
            .init_resource::<Reach>()
            .add_systems(PostStartup, spawn)
            .add_systems(
                Update,
                change.after(crate::auto::toggle).before(Frame::Command),
            )
            .add_systems(Update, react.after(Frame::Simulate).before(Frame::Present))
            .add_systems(Update, (carry, carry_hands).chain().in_set(Frame::Present));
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
struct Pending {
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
    /// How settled into the rest pose the weapon in hand is, and the
    /// psionic blade: 0 lifted into its painted place for a swing, 1 at
    /// rest. Each settles on its own: one swinging leaves the other at rest.
    steel_rest: f32,
    blade_rest: f32,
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
    blow: Option<Pending>,
    /// The gauntlets: how settled each hand is (as `steel_rest`), the runes
    /// lit as seen and how bright each glows, seconds left of a rune's
    /// flash, the last blow's sparks, a lightning fist's flare (seconds since
    /// contact), and seconds into the charged guard's loop.
    hands_rest: [f32; 2],
    runes: u8,
    rune_glow: [f32; 2],
    rune_flash: [f32; 2],
    sparks: Option<Burst>,
    flare: Option<f32>,
    charge_t: f32,
    /// Whether they are lightning fists now, and how far they have risen
    /// into the charged guard (0..1).
    charged: bool,
    guard: f32,
    /// The cell each hand last swung in, while it settles back: its rest
    /// starts with the fist where that left it.
    settle_from: [Option<u8>; 2],
}

/// The sparks of a blow that landed: seconds since contact, the whole
/// burst (a stagger or a kill) or its start, and where they burst (the
/// blow's contact point, a little jittered), in cell pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Burst {
    t: f32,
    stagger: bool,
    at: Vec2,
}

/// Move a rest value on by `dt` seconds: down to 0 (lifted) while its
/// layer swings, back up to 1 (at rest) after.
fn settle(rest: f32, swinging: bool, dt: f32) -> f32 {
    if swinging {
        (rest - dt / LIFT_SECS).max(0.0)
    } else {
        (rest + dt / SETTLE_SECS).min(1.0)
    }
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

    /// Whether the bow is drawn and not yet seen loosed: the arrow it looses
    /// is in the core's air already, but not in the player's.
    pub fn drawing_the_bow(&self) -> bool {
        self.shot.is_some_and(|s| s < BOW.attacks[0].contact_at())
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
            if self
                .playing
                .is_some_and(|p| !p.psionic || p.weapon != PSIONIC_FORM)
            {
                self.playing = None;
            }
            self.steel_rest = 1.0;
            self.hands_rest = [1.0; 2];
            self.sparks = None;
            self.flare = None;
        }
    }

    /// The weapon in hand is swinging (the steel plays the psionic blade's
    /// cuts too, under the violet, when the sword is in hand).
    fn steel_swings(&self) -> bool {
        self.playing.is_some_and(|p| p.weapon == self.weapon)
    }

    /// The psionic blade is swinging.
    fn blade_swings(&self) -> bool {
        self.playing
            .is_some_and(|p| p.psionic && p.weapon == PSIONIC_FORM)
    }

    /// Whether the gauntlets' `side` hand is swinging.
    fn hand_swings(&self, side: usize) -> bool {
        self.playing.is_some_and(|p| {
            WEAPONS[p.weapon].hands && fist_view::SWINGS.get(p.attack).is_some_and(|s| s[side])
        })
    }

    /// Stop the attack playing, if any, for a change of weapons or a shot:
    /// the weapon goes down from its rest pose, not from mid-swing.
    fn cut_short(&mut self) {
        self.playing = None;
        self.steel_rest = 1.0;
        self.blade_rest = 1.0;
        self.hands_rest = [1.0; 2];
        self.settle_from = [None; 2];
        self.sparks = None;
        self.flare = None;
    }

    /// Start the next attack from its first frame (a new swing cuts the last
    /// one short, and its sparks with it), to be over `cooldown` seconds
    /// on: the psionic blade's, or the weapon in hand's. The gauntlets
    /// throw `blow`, the core's (lightning fists when `psionic`).
    fn strike(&mut self, psionic: bool, seed: u64, cooldown: f32, blow: Option<Blow>) {
        let hands = WEAPONS[self.weapon].hands;
        let weapon = if psionic && !hands {
            PSIONIC_FORM
        } else {
            self.weapon
        };
        let table = &WEAPONS[weapon];
        let can: Vec<usize> = if psionic && !hands {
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
        let thrown = blow
            .filter(|_| hands)
            .and_then(|b| fist_view::BLOWS.iter().position(|&x| x == b));
        let attack = match (thrown, chosen) {
            (Some(attack), _) | (None, Some(attack)) => attack,
            // The gauntlets throw what the runes say; with no word from the
            // core (a tool), a jab.
            _ if hands => 0,
            _ => can[next_attack(can.len(), last, seed, self.swings)],
        };
        self.swings = self.swings.wrapping_add(1);
        self.last = Some((weapon, attack));
        // A swing puts the bow away at once, and ends the last one's sparks.
        self.shot = None;
        self.dropped = 0.0;
        self.sparks = None;
        self.flare = None;
        // A hand that throws this blow leaves from where it is; one that
        // was swinging in the blow cut short and does not throw this one
        // settles back from the pose it had reached (as from a blow's last
        // pose), so it never leaps; the other goes on settling.
        let cut = self
            .playing
            .filter(|p| WEAPONS[p.weapon].hands && p.weapon == self.weapon)
            .and_then(|p| p.frame().map(|step| (p.attack, step)));
        for side in [LEFT, RIGHT] {
            if hands && fist_view::SWINGS[attack][side] {
                self.settle_from[side] = None;
            } else if let Some((_, step)) = cut.filter(|c| fist_view::SWINGS[c.0][side]) {
                self.settle_from[side] = Some(fist_view::STEPS[step].hands[side]);
            }
        }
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
    /// struck, the contact frame holds (longer for a stagger). The
    /// gauntlets' runes show what it left lit, and sparks burst where it
    /// landed.
    /// A blow has been swung whose effect is yet to be seen: it lands at
    /// its contact frame.
    pub fn blow_in_the_air(&self) -> bool {
        self.blow.is_some()
    }

    fn land(&mut self, shown: &mut Vec<Event>) {
        let Some(blow) = self.blow.take() else {
            return;
        };
        let staggered = blow.events.iter().find_map(|e| match e {
            Event::EnemyHurt { staggered, .. } => Some(*staggered),
            _ => None,
        });
        let killed = blow
            .events
            .iter()
            .any(|e| matches!(e, Event::EnemyDied { .. }));
        if let (Some(staggered), Some(p)) = (staggered, self.playing.as_mut()) {
            p.stop = if staggered { STAGGER_STOP } else { HIT_STOP };
        }
        for event in &blow.events {
            if let Event::Punched { runes, charged, .. } = *event {
                self.light_runes(runes);
                if charged && staggered.is_some() {
                    self.flare = Some(0.0);
                }
            }
        }
        let fists = self
            .playing
            .filter(|p| WEAPONS[p.weapon].hands && p.weapon == self.weapon);
        if let (Some(p), Some(staggered)) = (fists, staggered) {
            // A little off the contact point, a different way each blow.
            let roll = zrpg_core::rng::mix64(u64::from(self.swings) ^ 0x5BA2_4C5F);
            let jitter = Vec2::new((roll & 0xFF) as f32, ((roll >> 8) & 0xFF) as f32) / 255.0;
            self.sparks = Some(Burst {
                t: 0.0,
                stagger: staggered || killed,
                at: fist_view::CONTACT[p.attack] + (jitter * 2.0 - 1.0) * SPARK_JITTER,
            });
        }
        shown.extend(blow.events);
    }

    /// The gauntlets' runes as a blow leaves them: one that lights flashes.
    fn light_runes(&mut self, runes: u8) {
        for side in [LEFT, RIGHT] {
            let was = self.runes > side as u8;
            if runes > side as u8 && !was {
                self.rune_flash[side] = RUNE_FLASH_SECS;
            }
        }
        self.runes = runes;
    }

    /// How bright each hand's rune is drawn now (0: out).
    pub(crate) fn rune_light(&self) -> [f32; 2] {
        [LEFT, RIGHT].map(|side| {
            let flash = RUNE_FLASH * self.rune_flash[side] / RUNE_FLASH_SECS;
            self.rune_glow[side] * (RUNE_GAIN + flash)
        })
    }

    /// Move everything on by `dt` seconds.
    fn advance(&mut self, dt: f32) {
        if let Some(p) = self.playing.as_mut() {
            p.t += dt;
        }
        if let Some(p) = self.playing.filter(|p| p.frame().is_none()) {
            // The gauntlets settle back from the attack's last pose.
            if WEAPONS[p.weapon].hands {
                let last = p.attack().timeline.last().map_or(0, |s| s.0);
                for side in [LEFT, RIGHT] {
                    if fist_view::SWINGS[p.attack][side] {
                        self.settle_from[side] = Some(fist_view::STEPS[last].hands[side]);
                    }
                }
            }
            self.playing = None;
        }
        if let Some(b) = self.blow.as_mut() {
            b.due -= dt;
        }
        self.steel_rest = settle(self.steel_rest, self.steel_swings(), dt);
        self.blade_rest = settle(self.blade_rest, self.blade_swings(), dt);
        for side in [LEFT, RIGHT] {
            self.hands_rest[side] = settle(self.hands_rest[side], self.hand_swings(side), dt);
            let lit = self.runes > side as u8;
            self.rune_glow[side] = if lit {
                (self.rune_glow[side] + dt / RUNE_LIGHTS_SECS).min(1.0)
            } else {
                (self.rune_glow[side] - dt / RUNE_FADES_SECS).max(0.0)
            };
            self.rune_flash[side] = (self.rune_flash[side] - dt).max(0.0);
        }
        if let Some(b) = self.sparks.as_mut() {
            b.t += dt;
        }
        if self
            .sparks
            .is_some_and(|b| fist_view::spark_at(b.t, b.stagger).is_none())
        {
            self.sparks = None;
        }
        self.flare = self.flare.map(|f| f + dt).filter(|&f| f < FLARE_SECS);
        self.charge_t += dt;
        self.step = self.step.map(|s| s + dt).filter(|&s| s < BOB_SECS);
        self.swap = self.swap.map(|s| s + dt).filter(|&s| s < tuning::SWAP_SECS);
        let shot = BOW.attacks[0].duration();
        self.shot = self.shot.map(|s| s + dt).filter(|&s| s < shot);
        if self.shot.is_none() {
            self.dropped = (self.dropped - dt / RAISE_SECS).max(0.0);
        }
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
                steel_rest: 1.0,
                blade_rest: 1.0,
                hands_rest: [1.0; 2],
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
                    // The gauntlets' blow, and whether lightning fists threw
                    // it: the core says, with what it did.
                    let punched = did.iter().find_map(|e| match *e {
                        Event::Punched { blow, charged, .. } => Some((blow, charged)),
                        _ => None,
                    });
                    let psionic = punched.map_or(psionic, |p| p.1);
                    self.strike(psionic, seed, cooldown, punched.map(|p| p.0));
                    if !did.is_empty() {
                        let due = self.playing.map_or(0.0, |p| p.attack().contact_at());
                        self.blow = Some(Pending { due, events: did });
                    }
                }
                Event::Swapped { .. } => {
                    self.swap = Some(0.0);
                    self.cut_short();
                    // Put away, the gauntlets' runes go out.
                    self.runes = 0;
                    shown.push(event);
                }
                Event::Launched {
                    missile: Missile::Arrow,
                    ..
                } => {
                    // The weapon in hand is put away at once: the bow is
                    // drawn on this very frame, and one right hand shows.
                    self.shot = Some(0.0);
                    self.dropped = 1.0;
                    self.cut_short();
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
/// hurt and perhaps killed (or shoved back), its gold and XP, a level
/// gained, the gauntlets' blow and their runes, the psionic blade's last
/// swing.
fn part_of_the_blow(event: Event, hit: Option<EnemyId>) -> bool {
    match event {
        Event::EnemyHurt { id, .. }
        | Event::EnemyDied { id, .. }
        | Event::KnockedBack { id, .. } => hit == Some(id),
        Event::GoldDropped { .. }
        | Event::GainedXp { .. }
        | Event::LeveledUp { .. }
        | Event::Punched { .. }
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

/// How a frame sits on a canvas, worked out from its painting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fit {
    /// The painting runs off these edges of the frame.
    top: bool,
    left: bool,
    right: bool,
    bottom: bool,
    /// Nothing but an arm runs off its right edge (or nothing does): it can
    /// move in from the canvas's right edge, the padding carrying the arm on.
    aims: bool,
    /// Nothing but an arm runs off its bottom edge: it can rise, the padding
    /// carrying the arm on below it.
    rises: bool,
}

impl Fit {
    /// Anchored at the canvas's left: it runs off its left edge, not its
    /// right.
    fn at_left(self) -> bool {
        self.left && !self.right
    }

    /// Anchored at the canvas's top: it runs off its top edge, not its
    /// bottom.
    fn at_top(self) -> bool {
        self.top && !self.bottom
    }
}

/// Where a frame's top-left corner goes on a canvas `canvas` pixels in
/// size, moved by `offset` and in from the right edge by `aim` (0 to 1) of
/// the canvas's margin, as the module's documentation describes.
fn corner(canvas: Vec2, fit: Fit, offset: Vec2, aim: f32) -> Vec2 {
    let spare = canvas - FRAME.as_vec2();
    let pad = PAD.as_vec2();
    let mut offset = offset;
    // A painting never moves away from an edge it runs off, which would
    // show where it ends.
    if fit.left {
        offset.x = offset.x.min(0.0);
    }
    if fit.top {
        offset.y = offset.y.min(0.0);
    }
    let x = if fit.at_left() {
        0.0
    } else if fit.aims {
        spare.x - (spare.x.max(0.0) / 2.0).min(pad.x) * aim.clamp(0.0, 1.0)
    } else {
        spare.x
    };
    let y = if spare.y < 0.0 {
        spare.y / 2.0
    } else if fit.at_top() {
        0.0
    } else if fit.top && fit.rises {
        (spare.y - pad.y).max(0.0)
    } else {
        spare.y
    };
    Vec2::new(x, y) + offset
}

/// A sleeve's colour: dark and greyish (the charcoal sleeve and its
/// outline), not the hand, the gold or the lit steel.
fn sleeve(px: &[u8]) -> bool {
    let (hi, lo) = (px[0].max(px[1]).max(px[2]), px[0].min(px[1]).min(px[2]));
    px[3] > 0 && hi <= 120 && hi - lo <= 28
}

/// An arm leaving a frame: its pixels near the edges (by label) and the
/// way it goes, outward.
struct Arm {
    label: u16,
    way: Vec2,
}

/// One frame's painting, surveyed: how it sits, and the arms leaving it.
struct Survey {
    fit: Fit,
    labels: Vec<u16>,
    arms: Vec<Arm>,
}

/// Survey the frame whose painting's top-left pixel is at `origin` in
/// `data` (rows `width` pixels long).
fn survey(data: &[u8], width: usize, origin: (usize, usize)) -> Survey {
    let (w, h) = (FRAME.x as usize, FRAME.y as usize);
    let px = |x: usize, y: usize| {
        let i = ((origin.1 + y) * width + origin.0 + x) * 4;
        &data[i..i + 4]
    };
    let solid = |x: usize, y: usize| px(x, y)[3] >= SOLID;
    let near_edge = |x: usize, y: usize| x + ARM_BAND >= w || y + ARM_BAND >= h;
    // The sleeve pixels near the right and bottom edges, in pieces that
    // reach one of them.
    let mut labels = vec![0u16; w * h];
    let mut pieces: Vec<Vec<(usize, usize)>> = Vec::new();
    let seeds = (0..h).map(|y| (w - 1, y)).chain((0..w).map(|x| (x, h - 1)));
    for seed in seeds {
        if labels[seed.1 * w + seed.0] != 0 || !sleeve(px(seed.0, seed.1)) {
            continue;
        }
        let label = pieces.len() as u16 + 1;
        let mut piece = Vec::new();
        let mut queue = VecDeque::from([seed]);
        labels[seed.1 * w + seed.0] = label;
        while let Some((x, y)) = queue.pop_front() {
            piece.push((x, y));
            let next = [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ];
            for (nx, ny) in next {
                if nx < w
                    && ny < h
                    && near_edge(nx, ny)
                    && labels[ny * w + nx] == 0
                    && sleeve(px(nx, ny))
                {
                    labels[ny * w + nx] = label;
                    queue.push_back((nx, ny));
                }
            }
        }
        pieces.push(piece);
    }
    // The pieces wide and deep enough to be an arm, each going the way its
    // pixels at the edge lie from those a little way in.
    let mut arms = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let right = piece.iter().filter(|p| p.0 == w - 1).count();
        let bottom = piece.iter().filter(|p| p.1 == h - 1).count();
        let crossing = right + bottom;
        if crossing < ARM_CROSSING || piece.len() < crossing * ARM_DEPTH {
            continue;
        }
        let depth = |&(x, y): &(usize, usize)| {
            let to_right = if right > 0 { w - 1 - x } else { usize::MAX };
            let to_bottom = if bottom > 0 { h - 1 - y } else { usize::MAX };
            to_right.min(to_bottom)
        };
        let mean = |pick: &dyn Fn(usize) -> bool| {
            let (sum, n) = piece
                .iter()
                .filter(|&&p| pick(depth(&p)))
                .fold((Vec2::ZERO, 0.0), |(s, n), &(x, y)| {
                    (s + Vec2::new(x as f32, y as f32), n + 1.0)
                });
            (n > 0.0).then(|| sum / n)
        };
        let fallback = Vec2::new(f32::from(right > 0), f32::from(bottom > 0)).normalize();
        let way = match (mean(&|d| d == 0), mean(&|d| (8..=16).contains(&d))) {
            (Some(edge), Some(inner)) => (edge - inner).normalize_or(fallback),
            _ => fallback,
        };
        // Outward: across the edge it leaves by, or across either for an
        // arm leaving by the corner, never back into the frame.
        let outward = match (right > 0, bottom > 0) {
            (true, false) => way.x > 0.15,
            (false, true) => way.y > 0.15,
            _ => way.min_element() > -0.05 && way.max_element() > 0.15,
        };
        let way = if outward { way } else { fallback };
        arms.push(Arm {
            label: i as u16 + 1,
            way,
        });
    }
    let is_arm = |x: usize, y: usize| {
        let label = labels[y * w + x];
        label != 0 && arms.iter().any(|a| a.label == label)
    };
    let fit = Fit {
        top: (0..w).any(|x| solid(x, 0)),
        left: (0..h).any(|y| solid(0, y)),
        right: (0..h).any(|y| solid(w - 1, y)),
        bottom: (0..w).any(|x| solid(x, h - 1)),
        aims: (0..h).all(|y| !solid(w - 1, y) || is_arm(w - 1, y)),
        rises: (0..w).all(|x| !solid(x, h - 1) || is_arm(x, h - 1)),
    };
    Survey { fit, labels, arms }
}

impl Survey {
    /// The painting's pixel a padding pixel `p` (frame pixels, right of or
    /// below the painting) carries on: the arm's pixel at the edge it
    /// crosses, back along its way from `p`.
    fn source(&self, p: Vec2) -> Option<(usize, usize)> {
        let (w, h) = (FRAME.x as usize, FRAME.y as usize);
        let last = FRAME.as_vec2() - 1.0;
        self.arms.iter().find_map(|arm| {
            let mut t: f32 = 0.0;
            if p.x > last.x {
                if arm.way.x <= 0.05 {
                    return None;
                }
                t = t.max((p.x - last.x) / arm.way.x);
            }
            if p.y > last.y {
                if arm.way.y <= 0.05 {
                    return None;
                }
                t = t.max((p.y - last.y) / arm.way.y);
            }
            let q = (p - arm.way * t).round().min(last);
            if q.x < 0.0 || q.y < 0.0 {
                return None;
            }
            let (x, y) = (q.x as usize, q.y as usize);
            ((x == w - 1 || y == h - 1) && self.labels[y * w + x] == arm.label).then_some((x, y))
        })
    }
}

/// A sheet with each frame in a padded cell (its painting at the cell's
/// top left, [`PAD`] to its right and below), the arms carried on into the
/// padding; and how each frame sits. `colours` is the sheet to copy from,
/// `shape` the steel sheet its arms are found on (the psionic sheet's own
/// sleeve is partly recoloured).
fn padded(colours: &Image, shape: &Image, grid: (u32, u32)) -> (Image, Vec<Fit>) {
    let cell = FRAME + PAD;
    let (width, height) = (grid.0 * cell.x, grid.1 * cell.y);
    let mut out = vec![0u8; (width * height * 4) as usize];
    let mut fits = Vec::new();
    let (Some(from), Some(steel)) = (colours.data.as_ref(), shape.data.as_ref()) else {
        return (rgba(width, height, out), fits);
    };
    let src_width = colours.width() as usize;
    for i in 0..grid.0 * grid.1 {
        let (col, row) = (i % grid.0, i / grid.0);
        let painted = ((col * FRAME.x) as usize, (row * FRAME.y) as usize);
        let at = ((col * cell.x) as usize, (row * cell.y) as usize);
        let seen = survey(steel, shape.width() as usize, painted);
        let copy = |out: &mut [u8], to: (usize, usize), src: (usize, usize)| {
            let s = ((painted.1 + src.1) * src_width + painted.0 + src.0) * 4;
            let d = ((at.1 + to.1) * width as usize + at.0 + to.0) * 4;
            out[d..d + 4].copy_from_slice(&from[s..s + 4]);
        };
        for y in 0..cell.y as usize {
            for x in 0..cell.x as usize {
                if x < FRAME.x as usize && y < FRAME.y as usize {
                    copy(&mut out, (x, y), (x, y));
                } else if let Some(src) = seen.source(Vec2::new(x as f32, y as f32)) {
                    copy(&mut out, (x, y), src);
                }
            }
        }
        fits.push(seen.fit);
    }
    (rgba(width, height, out), fits)
}

fn rgba(width: u32, height: u32, data: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Where one frame lies on a sheet: its corner and size there, and where
/// that sits in the frame (a padded cell's whole frame, or a packed cut of
/// the gauntlets' poses).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cut {
    pub at: UVec2,
    pub size: UVec2,
    pub offset: IVec2,
}

/// Which pixels of a sheet's frames are painted, to tell where the hands
/// are (see [`Reach`]).
pub(crate) struct Mask {
    /// The sheet's width in pixels, and each frame's cut of it.
    width: u32,
    cuts: Vec<Option<Cut>>,
    bits: Vec<u64>,
}

impl Mask {
    /// The painted pixels of `image`, whose frames lie as `cuts` say.
    pub(crate) fn of(image: &Image, cuts: Vec<Option<Cut>>) -> Mask {
        let width = image.width();
        let mut bits = vec![0u64; (width * image.height()) as usize / 64 + 1];
        if let Some(data) = image.data.as_ref() {
            for (i, px) in data.chunks_exact(4).enumerate() {
                if px[3] >= SOLID {
                    bits[i / 64] |= 1 << (i % 64);
                }
            }
        }
        Mask { width, cuts, bits }
    }

    /// A padded sheet's frames: cells in a grid, each a whole frame.
    fn of_grid(image: &Image, grid: (u32, u32)) -> Mask {
        let cell = FRAME + PAD;
        let cuts = (0..grid.0 * grid.1)
            .map(|i| {
                Some(Cut {
                    at: UVec2::new(i % grid.0, i / grid.0) * cell,
                    size: cell,
                    offset: IVec2::ZERO,
                })
            })
            .collect();
        Mask::of(image, cuts)
    }

    /// Whether frame `frame`'s pixel `p` (frame pixels) is painted.
    pub(crate) fn painted(&self, frame: usize, p: IVec2) -> bool {
        let Some(Some(cut)) = self.cuts.get(frame) else {
            return false;
        };
        let q = p - cut.offset;
        if q.x < 0 || q.y < 0 || q.x >= cut.size.x as i32 || q.y >= cut.size.y as i32 {
            return false;
        }
        let at = cut.at.as_ivec2() + q;
        let i = at.y as usize * self.width as usize + at.x as usize;
        self.bits
            .get(i / 64)
            .is_some_and(|b| (b >> (i % 64)) & 1 == 1)
    }
}

/// One sheet, ready to draw.
struct SheetArt {
    layout: Handle<TextureAtlasLayout>,
    steel: Handle<Image>,
    psionic: Option<Handle<Image>>,
    fits: Vec<Fit>,
    mask: Arc<Mask>,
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

/// A layer of the gauntlets on screen: a hand (lit by the place), or light
/// added over the hands (`FistLight`): a hand's rune or its lightning, or
/// the sparks.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum FistLayer {
    Hand(usize),
    Rune(usize),
    Bolts(usize),
    Sparks,
}

/// Where the hands are on the canvas this frame, so the HUD can make way
/// for them (`hud.rs`): each layer's painted pixels, its frame, its corner,
/// and whether it is one of the gauntlets' hands.
#[derive(Resource, Default)]
pub struct Reach(Vec<(Arc<Mask>, usize, IVec2, bool)>);

impl Reach {
    /// How many canvas pixels in `rect` the hands cover; the gauntlets'
    /// too, or (`gauntlets` false) only the other weapons'.
    pub fn covers(&self, rect: Rect, gauntlets: bool) -> u32 {
        let (min, max) = (rect.min.floor().as_ivec2(), rect.max.ceil().as_ivec2());
        let mut n = 0;
        for y in min.y..max.y {
            for x in min.x..max.x {
                let p = IVec2::new(x, y);
                let held = self.0.iter().any(|(mask, frame, at, fists)| {
                    (gauntlets || !fists) && mask.painted(*frame, p - *at)
                });
                n += u32::from(held);
            }
        }
        n
    }
}

/// The top row of the idle frame of a weapon's first sheet, if anything is
/// painted in it.
fn idle_top(image: &Image, grid: (u32, u32), idle: usize) -> Option<u32> {
    let data = image.data.as_ref()?;
    let width = image.width() as usize;
    let (w, h) = (FRAME.x as usize, FRAME.y as usize);
    let (x0, y0) = (
        (idle as u32 % grid.0) as usize * w,
        (idle as u32 / grid.0) as usize * h,
    );
    (0..h)
        .find(|&y| (0..w).any(|x| data[((y0 + y) * width + x0 + x) * 4 + 3] >= SOLID))
        .map(|y| y as u32)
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
            if i == 0 {
                top = idle_top(&steel, sheet.grid, weapon.idle);
            }
            let (padded_steel, fits) = padded(&steel, &steel, sheet.grid);
            let mask = Arc::new(Mask::of_grid(&padded_steel, sheet.grid));
            let psionic = sheet
                .psionic
                .map(|png| images.add(padded(&textures::embedded(png), &steel, sheet.grid).0));
            SheetArt {
                layout: layouts.add(TextureAtlasLayout::from_grid(
                    FRAME + PAD,
                    sheet.grid.0,
                    sheet.grid.1,
                    None,
                    None,
                )),
                steel: images.add(padded_steel),
                psionic,
                fits,
                mask,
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
    mut lights: ResMut<Assets<FistLight>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let hands = fist_view::load(&mut images, &mut layouts);
    let made = FistLights::make(&hands, &mut lights);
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
    let cell = FRAME + PAD;
    let placed = Node {
        position_type: PositionType::Absolute,
        width: px(cell.x),
        height: px(cell.y),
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
            // and then the vignette (`hud.rs`, -2) just above it, and the
            // gauntlets' light over that.
            for (overlay, z) in [
                (Overlay::Steel, -4),
                (Overlay::Bow, -4),
                (Overlay::Psionic, -3),
            ] {
                root.spawn((
                    overlay,
                    frame(first.steel.clone()),
                    placed.clone(),
                    GlobalZIndex(z),
                ));
            }
            // The gauntlets: each hand, then the light over them.
            let unplaced = Node {
                position_type: PositionType::Absolute,
                ..default()
            };
            for side in [LEFT, RIGHT] {
                root.spawn((
                    FistLayer::Hand(side),
                    ImageNode::from_atlas_image(
                        hands.hands[side].image.clone(),
                        TextureAtlas {
                            layout: hands.layouts[side].clone(),
                            index: 0,
                        },
                    ),
                    unplaced.clone(),
                    GlobalZIndex(-4),
                    Visibility::Hidden,
                ));
            }
            // The light is drawn over the vignette: the runes, the lightning
            // and the sparks shine, and the dark corners never dim them.
            let mut light = |layer: FistLayer, made: &[Vec<Handle<FistLight>>]| {
                let first = made.iter().flatten().next().cloned().unwrap_or_default();
                root.spawn((
                    layer,
                    MaterialNode(first),
                    unplaced.clone(),
                    GlobalZIndex(-1),
                    Visibility::Hidden,
                ));
            };
            for side in [LEFT, RIGHT] {
                light(FistLayer::Rune(side), &made.runes[side]);
                light(FistLayer::Bolts(side), &made.bolts[side]);
            }
            light(FistLayer::Sparks, &made.sparks);
        });
    commands.insert_resource(sheets);
    commands.insert_resource(hands);
    commands.insert_resource(made);
}

/// T (pad RT) changes weapons (the sword, the scepter, the gauntlets and
/// round again), on the equipment screen too (which shows the change), but
/// not while anything else holds the game. In auto mode the bot fights with
/// the sword or the gauntlets, never the scepter: it changes on from it.
fn change(
    actions: Res<Actions>,
    auto: Res<AutoMode>,
    hold: crate::Hold,
    sheet: Res<crate::equipment::Sheet>,
    mut run: ResMut<Run>,
    mut writer: MessageWriter<GameEvent>,
    mut buf: Local<Vec<Event>>,
) {
    let held = hold.holds_the_game() && !sheet.is_open();
    if held || !run.player.is_alive() {
        return;
    }
    let bot_puts_it_away = auto.0 && run.player.weapon() == Some(Gear::Scepter);
    if actions.just_pressed(Action::Swap) || bot_puts_it_away {
        run.apply(Command::Swap, &mut buf);
    }
    publish(&mut buf, &mut writer);
}

/// Swings start attacks and hold back what they did until it is seen;
/// changes of weapon and shots put the weapon down; steps bob it. Then the
/// weapon in hand follows the core's, and the psionic blade forms or fades.
/// While a screen holds the game, all of it holds still.
fn react(
    time: Res<Time>,
    run: Res<Run>,
    hold: crate::Hold,
    mut events: MessageReader<GameEvent>,
    mut view: ResMut<WeaponView>,
    mut shown: ResMut<Shown>,
) {
    let dt = if hold.holds_the_game() {
        0.0
    } else {
        time.delta_secs()
    };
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
    // The gauntlets' runes are the core's once every blow is seen (a run
    // resumed with runes lit shows them lit).
    if view.blow.is_none() && view.runes != run.player.runes {
        let runes = run.player.runes;
        view.light_runes(runes);
    }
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
    // With the gauntlets in hand it makes lightning fists: they rise into
    // the charged guard, and come down when it ends (their lightning goes
    // out at once).
    view.charged = lit && WEAPONS[view.weapon].hands;
    view.guard = if view.charged {
        (view.guard + dt / GUARD_SECS).min(1.0)
    } else {
        (view.guard - dt / GUARD_SECS).max(0.0)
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
/// settled into the rest pose, how far moved in from the right edge, and
/// how far put down.
struct Pose<'a> {
    art: &'a WeaponArt,
    table: &'static Weapon,
    sheet: usize,
    frame: usize,
    settled: f32,
    aim: f32,
    down: f32,
}

/// Play the attacks, settle into the rest pose, sway and bob, light the
/// weapon by the place and form or fade the psionic blade; and note where
/// the hands are for the HUD.
#[allow(clippy::too_many_arguments)]
fn carry(
    time: Res<Time>,
    run: Res<Run>,
    canvas: Res<Canvas>,
    hold: crate::Hold,
    map: Res<crate::automap::MapMode>,
    sheets: Option<Res<Sheets>>,
    view: Res<WeaponView>,
    mut reach: ResMut<Reach>,
    cams: Query<&AmbientLight, With<PlayerCamera>>,
    mut overlays: Query<(&Overlay, &mut ImageNode, &mut Node, &mut Visibility)>,
) {
    reach.0.clear();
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
    let down = view.put_down();
    let sway = view.sway(t);
    let in_hand = view.weapon;
    let size = Vec2::new(canvas.width as f32, canvas.height as f32);

    for (overlay, mut image, mut node, mut visibility) in &mut overlays {
        // The weapon in hand plays its own attacks; the psionic blade, the
        // sword's in violet; the bow only its shot. A layer whose weapon is
        // not swinging stays at rest.
        let (pose, color) = match *overlay {
            // The gauntlets draw themselves (`carry_hands`).
            Overlay::Steel | Overlay::Psionic if WEAPONS[in_hand].hands => (None, Color::NONE),
            Overlay::Steel => {
                let (sheet, frame) = match view.playing {
                    Some(p) if p.weapon == in_hand => {
                        (p.attack().sheet, p.frame().unwrap_or(WEAPONS[in_hand].idle))
                    }
                    _ => (0, WEAPONS[in_hand].idle),
                };
                let settled = ease(view.steel_rest);
                let pose = Pose {
                    art: &sheets.weapons[in_hand],
                    table: &WEAPONS[in_hand],
                    sheet,
                    frame,
                    settled,
                    aim: 1.0 - settled,
                    down,
                };
                (Some(pose), light.with_alpha(1.0 - view.psionic))
            }
            Overlay::Psionic => {
                let form = &WEAPONS[PSIONIC_FORM];
                let (sheet, frame) = match view.playing {
                    Some(p) if p.psionic => (p.attack().sheet, p.frame().unwrap_or(form.idle)),
                    _ => (0, form.idle),
                };
                let settled = ease(view.blade_rest);
                let pose = Pose {
                    art: &sheets.weapons[PSIONIC_FORM],
                    table: form,
                    sheet,
                    frame,
                    settled,
                    aim: 1.0 - settled,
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
                    aim: 1.0,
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

        // Where the frame goes: see `corner`; the rest pose eased, with the
        // breath and the step on top, and put down out of view as asked.
        let fit = art.fits.get(pose.frame).copied().unwrap_or_default();
        let mut offset = (pose.table.rest + sway) * pose.settled;
        offset.y += pose.art.drop * pose.down;
        let at = corner(size, fit, offset, pose.aim).round();
        let (left, top) = (px(at.x), px(at.y));
        if node.left != left || node.top != top {
            node.left = left;
            node.top = top;
        }
        if shown == Visibility::Inherited && color.alpha() > 0.05 {
            reach
                .0
                .push((art.mask.clone(), pose.frame, at.as_ivec2(), false));
        }
    }
}

/// What one of the gauntlets' hands shows: its cell, its lightning (and
/// its colour), and how far from its painted place it is drawn (before it
/// is put down), its lightning further by `bolts_shift`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HandPose {
    cell: u8,
    bolts: Option<u8>,
    tint: Tint,
    offset: Vec2,
    bolts_shift: Vec2,
}

/// A hand's lightning: as made, turned violet (lightning fists' arcs), or
/// turned this far (0..1) toward the runes' cyan (the charged guard's bolts
/// on a hand whose rune is lit, the plate turned away).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tint {
    AsMade,
    Violet,
    Cyan(f32),
}

impl Tint {
    /// Every tint a lightning cell is drawn in: as made, violet, and each
    /// step toward cyan (see [`Tint::index`]).
    const COUNT: usize = 2 + CYAN_STEPS;

    /// How the light shader draws it (`fist_light.wgsl`): the gain (each
    /// channel at its own brightness, and how far it is recoloured) and
    /// the white and hue it is recoloured to.
    fn light(self) -> (Vec4, (Vec4, Vec4)) {
        match self {
            Tint::AsMade => (AS_MADE, (Vec4::ZERO, Vec4::ZERO)),
            Tint::Violet => (AS_MADE.with_w(1.0), fist_view::violet()),
            Tint::Cyan(k) => (AS_MADE.with_w(k.clamp(0.0, 1.0)), fist_view::cyan()),
        }
    }

    /// Which of the materials made for a lightning cell draws it: as made,
    /// violet, or the step toward cyan at or just past `k`.
    fn index(self) -> usize {
        match self {
            Tint::AsMade => 0,
            Tint::Violet => 1,
            Tint::Cyan(k) if k <= 0.0 => 0,
            Tint::Cyan(k) => 1 + ((k.min(1.0) * CYAN_STEPS as f32).ceil() as usize).max(1),
        }
    }

    /// The tint each of those materials is made in.
    fn of_index(i: usize) -> Tint {
        match i {
            0 => Tint::AsMade,
            1 => Tint::Violet,
            k => Tint::Cyan((k - 1) as f32 / CYAN_STEPS as f32),
        }
    }
}

/// Which of [`RUNE_LEVELS`] draws a rune `light` bright: the nearest.
fn rune_level(light: f32) -> usize {
    (0..RUNE_LEVELS.len())
        .min_by(|&a, &b| {
            (RUNE_LEVELS[a] - light)
                .abs()
                .total_cmp(&(RUNE_LEVELS[b] - light).abs())
        })
        .unwrap_or(0)
}

/// The gauntlets' light, every way it is drawn, made once as they load: a
/// material for each cut of each light sheet in each brightness or tint it
/// takes, so a layer changes by taking another's handle. (Rewriting a
/// material's light would have the renderer make its buffer and bind group
/// again, every frame the runes fade or the guard crackles.)
#[derive(Resource)]
struct FistLights {
    /// Per hand and hand cell: its rune at each of [`RUNE_LEVELS`].
    runes: [Vec<Vec<Handle<FistLight>>>; 2],
    /// Per hand and lightning cell: in each tint ([`Tint::index`]).
    bolts: [Vec<Vec<Handle<FistLight>>>; 2],
    /// Per spark cell, as made.
    sparks: Vec<Vec<Handle<FistLight>>>,
}

impl FistLights {
    fn make(art: &HandArt, lights: &mut Assets<FistLight>) -> FistLights {
        // For every cell of a packed sheet, one material per way it is drawn
        // (none for a cell with nothing on it).
        let mut sheet = |packed: &fist_view::Packed, ways: &[(Vec4, (Vec4, Vec4))]| {
            (0..packed.cuts.len())
                .map(|cell| {
                    let Some((uv, _)) = packed.uv(cell) else {
                        return Vec::new();
                    };
                    ways.iter()
                        .map(|&(gain, (white, hue))| {
                            lights.add(FistLight {
                                light: fist_view::LightUniform {
                                    cut: uv,
                                    gain,
                                    white,
                                    hue,
                                },
                                sheet: packed.image.clone(),
                            })
                        })
                        .collect()
                })
                .collect()
        };
        let (made, colours) = Tint::AsMade.light();
        let runes: Vec<_> = RUNE_LEVELS
            .iter()
            .map(|&k| ((made.truncate() * k).extend(made.w), colours))
            .collect();
        let tints: Vec<_> = (0..Tint::COUNT)
            .map(|i| Tint::of_index(i).light())
            .collect();
        FistLights {
            runes: [
                sheet(&art.runes[LEFT], &runes),
                sheet(&art.runes[RIGHT], &runes),
            ],
            bolts: [
                sheet(&art.bolts[LEFT], &tints),
                sheet(&art.bolts[RIGHT], &tints),
            ],
            sparks: sheet(&art.sparks, &[Tint::AsMade.light()]),
        }
    }
}

impl WeaponView {
    /// The gauntlets' `side` hand at `t` seconds (the breath's clock), on a
    /// canvas whose resting hands rise `lift` pixels (`fist_view::rest_lift`).
    fn hand_pose(&self, side: usize, t: f32, lift: f32) -> HandPose {
        use fist_view::{BOLT_HAND, FISTS, GUARD, REST, pose};
        let settled = ease(self.hands_rest[side]);
        let sway = self.sway(t + if side == RIGHT { RIGHT_HAND_LAG } else { 0.0 }) * settled;
        let lift = Vec2::Y * lift;
        let swinging = self
            .playing
            .filter(|p| p.weapon == self.weapon && WEAPONS[p.weapon].hands)
            .filter(|_| self.hand_swings(side))
            .and_then(|p| p.frame().map(|step| (p, step)));
        if let Some((p, step)) = swinging {
            let step = fist_view::STEPS[step];
            let cell = step.hands[side];
            // Lifted from the rest it left into its painted place.
            let rest = if self.charged {
                GUARD[side]
            } else {
                REST[side]
            } + lift;
            // A lightning fist's jab flares violet as it lands: the double
            // punch's arcs round the wrist, flaring then holding, moved
            // onto this fist.
            let flare = self
                .flare
                .filter(|_| p.psionic && step.bolts[side].is_none() && self.charged)
                .map(|f| {
                    let beat = usize::from(f >= FLARE_SECS / 2.0);
                    [fist_view::bolt::ARCS_PUNCH, fist_view::bolt::ARCS_HOLD][beat]
                });
            let shift = flare.map_or(Vec2::ZERO, |b| {
                FISTS[side][cell as usize] - FISTS[side][BOLT_HAND[b as usize] as usize]
            });
            return HandPose {
                cell,
                // A lightning fist's arcs go out with the state.
                bolts: flare.or(step.bolts[side].filter(|_| !p.psionic || self.charged)),
                tint: if p.psionic {
                    Tint::Violet
                } else {
                    Tint::AsMade
                },
                offset: rest * settled + sway,
                bolts_shift: shift,
            };
        }
        // At rest: low at its side, or risen into the charged guard; the
        // cell changes halfway, the fist kept where it was.
        let rest_cell = if self.guard >= 0.5 {
            pose::GUARD
        } else {
            pose::IDLE
        };
        let low = FISTS[side][pose::IDLE as usize] + REST[side] + lift;
        let up = FISTS[side][pose::GUARD as usize] + GUARD[side] + lift;
        let target = low.lerp(up, ease(self.guard));
        // Settling back from a blow, or from one cut short by the next:
        // the fist goes from where its last pose left it (into the guard,
        // as lightning fists, that is a long way), in that pose for the
        // first half of the way, then in the rest's; never above where
        // either was painted (on 240 rows), so no forearm's end shows.
        let from = self.settle_from[side].filter(|_| settled < 1.0);
        let fist = from.map_or(target, |last| {
            FISTS[side][last as usize].lerp(target, settled)
        });
        let cell = from.filter(|_| settled < 0.5).unwrap_or(rest_cell);
        let bolts = (self.charged && cell == pose::GUARD)
            .then(|| fist_view::charged_bolts(self.charge_t)[side]);
        // A lit rune shows in its hand's crackle.
        let glow = self.rune_glow[side];
        HandPose {
            cell,
            bolts,
            tint: if glow > 0.0 {
                Tint::Cyan(glow)
            } else {
                Tint::AsMade
            },
            offset: fist - FISTS[side][cell as usize] + sway,
            bolts_shift: Vec2::ZERO,
        }
    }
}

/// The gauntlets: each hand at its pose, lit by the place as every weapon
/// is; over them, as light, each hand's rune (as bright as the string has
/// it), its lightning, and the last blow's sparks, each drawn by one of the
/// materials made for it ([`FistLights`]); and where the hands are, for the
/// HUD (which keeps the vitals whole for them: `hud.rs`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn carry_hands(
    time: Res<Time>,
    run: Res<Run>,
    canvas: Res<Canvas>,
    hold: crate::Hold,
    map: Res<crate::automap::MapMode>,
    art: Option<Res<HandArt>>,
    made: Option<Res<FistLights>>,
    view: Res<WeaponView>,
    mut reach: ResMut<Reach>,
    cams: Query<&AmbientLight, With<PlayerCamera>>,
    mut layers: Query<(
        &FistLayer,
        Option<&mut ImageNode>,
        Option<&mut MaterialNode<FistLight>>,
        &mut Node,
        &mut Visibility,
    )>,
) {
    let (Some(art), Some(made)) = (art, made) else {
        return;
    };
    let t = time.elapsed_secs();
    let look = Look::of(&run.floor);
    let fill = cams
        .single()
        .map_or(look.ambient_color, |ambient| ambient.color);
    let tint = place_light(&look, run.floor.place == Place::Ruins, fill, t);
    let busy = hold.covers_the_view() || *map == crate::automap::MapMode::Full;
    let able = run.player.is_alive() && !busy && WEAPONS[view.weapon].hands;
    let size = Vec2::new(canvas.width as f32, canvas.height as f32);
    let origin = fist_view::cell_origin(size);
    let lift = fist_view::rest_lift(size);
    let down = art.drop * view.put_down();
    let poses = [LEFT, RIGHT].map(|side| view.hand_pose(side, t, lift));
    // Each hand's cell corner on the canvas.
    let corner = |side: usize| (origin + poses[side].offset + Vec2::Y * down).round();
    let runes = view.rune_light();
    // The material made for a light cell drawn this way, if it shows.
    let pick = |all: &Vec<Vec<Handle<FistLight>>>, cell: usize, way: usize| {
        all.get(cell).and_then(|ways| ways.get(way)).cloned()
    };

    for (layer, image, material, mut node, mut visibility) in &mut layers {
        // What this layer draws: the cut of its sheet, where its cell's
        // corner goes, and (for light) the material that draws it.
        let drawn = match *layer {
            FistLayer::Hand(side) => {
                let cell = poses[side].cell as usize;
                art.hands[side].cuts[cell].map(|cut| (cut, corner(side), None))
            }
            FistLayer::Rune(side) => {
                // As made, as bright as the string has it.
                let cell = poses[side].cell as usize;
                (runes[side] > 0.001)
                    .then(|| art.runes[side].uv(cell))
                    .flatten()
                    .zip(pick(&made.runes[side], cell, rune_level(runes[side])))
                    .map(|((_, cut), light)| (cut, corner(side), Some(light)))
            }
            FistLayer::Bolts(side) => {
                let pose = poses[side];
                pose.bolts
                    .and_then(|b| art.bolts[side].uv(b as usize).map(|uv| (b, uv)))
                    .and_then(|(b, (_, cut))| {
                        let light = pick(&made.bolts[side], b as usize, pose.tint.index())?;
                        let at = (corner(side) + pose.bolts_shift).round();
                        Some((cut, at, Some(light)))
                    })
            }
            FistLayer::Sparks => view
                .sparks
                .and_then(|b| fist_view::spark_at(b.t, b.stagger).map(|cell| (b, cell)))
                .and_then(|(b, cell)| {
                    let (_, cut) = art.sparks.uv(cell as usize)?;
                    let light = pick(&made.sparks, cell as usize, 0)?;
                    let half = fist_view::SPARK_CELL.as_vec2() / 2.0;
                    Some((cut, (origin + b.at - half).round(), Some(light)))
                }),
        };
        let want = match drawn {
            Some(_) if able => Visibility::Inherited,
            _ => Visibility::Hidden,
        };
        if *visibility != want {
            *visibility = want;
        }
        let Some((cut, at, light)) = drawn.filter(|_| able) else {
            continue;
        };
        let place = at + cut.offset.as_vec2();
        let (left, top, width, height) = (
            px(place.x),
            px(place.y),
            px(cut.size.x as f32),
            px(cut.size.y as f32),
        );
        if node.left != left || node.top != top || node.width != width || node.height != height {
            node.left = left;
            node.top = top;
            node.width = width;
            node.height = height;
        }
        if let (FistLayer::Hand(side), Some(mut image)) = (*layer, image) {
            let cell = poses[side].cell as usize;
            if let Some(atlas) = image.texture_atlas.as_mut()
                && atlas.index != cell
            {
                atlas.index = cell;
            }
            if image.color != tint {
                image.color = tint;
            }
            reach
                .0
                .push((art.masks[side].clone(), cell, at.as_ivec2(), true));
        }
        // Another light: another of the materials made, never one changed.
        if let (Some(light), Some(mut material)) = (light, material)
            && material.0 != light
        {
            material.0 = light;
        }
    }
}

/// Where a weapon's idle frame sits at rest on a canvas `canvas` pixels in
/// size (no sway): its top-left corner, and how it sits.
#[cfg(test)]
fn rest_corner(weapon: &Weapon, canvas: Vec2) -> (Vec2, Fit) {
    let sheet = weapon.sheets[0];
    let steel = textures::embedded(sheet.png);
    let fit = padded(&steel, &steel, sheet.grid).1[weapon.idle];
    (corner(canvas, fit, weapon.rest, 0.0).round(), fit)
}

/// Every opaque pixel of frame `frame` of a sheet placed with its top-left
/// corner at `at`, in canvas pixels, within a canvas of `canvas` pixels;
/// the padding included.
#[cfg(test)]
fn placed_pixels(sheet: &Sheet, frame: usize, at: Vec2, canvas: Vec2) -> Vec<(i32, i32)> {
    let steel = textures::embedded(sheet.png);
    let (image, _) = padded(&steel, &steel, sheet.grid);
    let mask = Mask::of_grid(&image, sheet.grid);
    let cell = (FRAME + PAD).as_ivec2();
    let at = at.as_ivec2();
    let mut out = Vec::new();
    for y in 0..cell.y {
        for x in 0..cell.x {
            let p = at + IVec2::new(x, y);
            let inside = p.x >= 0 && p.y >= 0 && p.x < canvas.x as i32 && p.y < canvas.y as i32;
            if inside && mask.painted(frame, IVec2::new(x, y)) {
                out.push((p.x, p.y));
            }
        }
    }
    out
}

/// The top row of the weapon at rest on a canvas `canvas` pixels in size,
/// within the `width` columns at its right edge, or `None` if it shows none
/// there.
#[cfg(test)]
pub(crate) fn rest_top_at_right(weapon: &Weapon, canvas: Vec2, width: i32) -> Option<i32> {
    let (at, _) = rest_corner(weapon, canvas);
    placed_pixels(&weapon.sheets[0], weapon.idle, at, canvas)
        .into_iter()
        .filter(|&(x, _)| x >= canvas.x as i32 - width)
        .map(|(_, y)| y)
        .min()
}

/// A gauntlet hand cell's painted pixels, summed (a summed-area table) so
/// those in any box count at once: cell pixels, the carry either side
/// included.
#[cfg(test)]
pub(crate) struct Painted {
    sums: Vec<u32>,
    lo: IVec2,
    size: IVec2,
}

#[cfg(test)]
impl Painted {
    pub(crate) fn of(mask: &Mask, cell: usize) -> Painted {
        let carry = fist_view::CARRY as i32;
        let lo = IVec2::new(-carry, 0);
        let size = fist_view::CELL.as_ivec2() + IVec2::new(2 * carry, 0);
        let stride = (size.x + 1) as usize;
        let mut sums = vec![0u32; stride * (size.y + 1) as usize];
        for y in 0..size.y as usize {
            for x in 0..size.x as usize {
                let p = lo + IVec2::new(x as i32, y as i32);
                let v = u32::from(mask.painted(cell, p));
                sums[(y + 1) * stride + x + 1] =
                    v + sums[y * stride + x + 1] + sums[(y + 1) * stride + x]
                        - sums[y * stride + x];
            }
        }
        Painted { sums, lo, size }
    }

    /// Painted pixels `p` with `min <= p < max`, in cell pixels.
    pub(crate) fn count(&self, min: IVec2, max: IVec2) -> u32 {
        let (a, b) = (
            (min - self.lo).clamp(IVec2::ZERO, self.size),
            (max - self.lo).clamp(IVec2::ZERO, self.size),
        );
        if a.x >= b.x || a.y >= b.y {
            return 0;
        }
        let stride = (self.size.x + 1) as usize;
        let at = |p: IVec2| self.sums[p.y as usize * stride + p.x as usize];
        at(b) + at(a) - at(IVec2::new(a.x, b.y)) - at(IVec2::new(b.x, a.y))
    }
}

/// The gauntlets' art, loaded as the game loads it.
#[cfg(test)]
pub(crate) fn hand_art() -> HandArt {
    let mut images = Assets::<Image>::default();
    let mut layouts = Assets::<TextureAtlasLayout>::default();
    fist_view::load(&mut images, &mut layouts)
}

/// Each of the gauntlets' hands as it rests, low at its side and, as
/// lightning fists, in the raised guard: its painted pixels and where its
/// cell is drawn from its place on the canvas, at every whole offset the
/// sway and the walking bob take it to.
#[cfg(test)]
pub(crate) fn gauntlets_at_rest(art: &HandArt) -> Vec<(Painted, Vec<IVec2>)> {
    use fist_view::{GUARD, REST, pose};
    // The breath and the step at their widest: across either way, down
    // only; drawn at the nearest whole pixel.
    let sway = Vec2::new(SWAY_PX.0 + BOB_PX.0, SWAY_PX.1 + BOB_PX.1);
    let mut out = Vec::new();
    for side in [LEFT, RIGHT] {
        for (cell, rest) in [(pose::IDLE, REST[side]), (pose::GUARD, GUARD[side])] {
            let (lo, hi) = (
                (rest + Vec2::new(-sway.x, 0.0)).round().as_ivec2(),
                (rest + sway).round().as_ivec2(),
            );
            let offsets = (lo.x..=hi.x)
                .flat_map(|x| (lo.y..=hi.y).map(move |y| IVec2::new(x, y)))
                .collect();
            out.push((Painted::of(&art.masks[side], cell as usize), offsets));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every table: the weapons in hand and the bow.
    fn every_weapon() -> impl Iterator<Item = &'static Weapon> {
        WEAPONS.iter().chain([&BOW])
    }

    /// The canvases worth looking at: the first, 16:9 at 1080 and 1440 rows,
    /// the common laptop's, 4:3 at 1080 rows, a 20:9 phone and an ultrawide.
    const CANVASES: [(u32, u32); 7] = [
        (960, 720),
        (1920, 1080),
        (2560, 1440),
        (1366, 768),
        (1440, 1080),
        (2400, 1080),
        (3440, 1440),
    ];

    fn canvases() -> impl Iterator<Item = Vec2> {
        CANVASES.iter().map(|&(w, h)| {
            let c = Canvas::for_window(w, h);
            Vec2::new(c.width as f32, c.height as f32)
        })
    }

    #[test]
    fn every_attack_lands_early_and_is_over_before_the_next() {
        for weapon in every_weapon() {
            for (a, attack) in weapon.attacks.iter().enumerate() {
                let what = format!("{} {}", weapon.name, attack.name);
                let cooldown = weapon.cooldown_of(a);
                // Contact shows by about 110 ms, as the core lands the blow
                // at the press.
                let contact = attack.contact_at();
                assert!(contact <= 0.11 + 1e-6, "{what}: contact at {contact}");
                let total = attack.duration();
                assert!(total < cooldown, "{what}: {total} s outlasts it");
                // Even after a stagger's hit-stop, it is over in time.
                let by = cooldown - END_MARGIN;
                let end = attack.end(STAGGER_STOP, by);
                assert!(end <= cooldown, "{what}: ends at {end}");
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
                let frames = if weapon.hands {
                    fist_view::STEPS.len() as u32
                } else {
                    let sheet = weapon.sheets[attack.sheet];
                    sheet.grid.0 * sheet.grid.1
                };
                assert!(
                    attack.timeline.iter().all(|f| (f.0 as u32) < frames),
                    "{what}: a frame off the sheet"
                );
            }
        }
        assert!((SWORD.attacks[0].contact_at() - 0.11).abs() < 1e-6);
        // Every gauntlet blow lands on the sword's beat, the heavy too.
        for attack in GAUNTLETS.attacks {
            assert!((attack.contact_at() - 0.1).abs() < 1e-6, "{}", attack.name);
        }
    }

    #[test]
    fn the_new_cuts_keep_the_manifests_rules() {
        // tools/weapon_view.json: contact shows 80 to 110 ms in, and every
        // attack is over by 450 ms: each of the sword's, and the scepter's
        // cross (its smash and sweep hold a little longer, by design).
        let cross = SCEPTER
            .attacks
            .iter()
            .find(|a| a.name == "cross")
            .expect("the scepter's cross-body sweep");
        for attack in SWORD.attacks.iter().chain([cross]) {
            let (contact, total) = (attack.contact_at(), attack.duration());
            assert!(
                (0.08 - 1e-6..=0.11 + 1e-6).contains(&contact),
                "{}: contact at {contact}",
                attack.name
            );
            assert!(total <= 0.45 + 1e-6, "{}: over at {total}", attack.name);
        }
        let cut = SWORD
            .attacks
            .iter()
            .find(|a| a.name == "cut")
            .expect("the diagonal cut");
        // The poses of each set, in order, then the weapon's own way back
        // to rest (the kit's raise and settle; the rest pose's rise and
        // settle), contact on the set's second pose.
        let frames = |a: &Attack| a.timeline.iter().map(|f| f.0).collect::<Vec<_>>();
        assert_eq!(frames(cut), [14, 15, 16, 17, 18, 11, 12, 13]);
        assert_eq!(frames(cross), [11, 12, 13, 14, 15, 9, 10]);
        for (attack, contact, total) in [(cut, 0.09, 0.44), (cross, 0.09, 0.44)] {
            assert_eq!(attack.timeline[attack.contact].0, attack.timeline[1].0);
            assert!(
                (attack.contact_at() - contact).abs() < 1e-6,
                "{}",
                attack.name
            );
            assert!((attack.duration() - total).abs() < 1e-6, "{}", attack.name);
        }
        // Every frame an attack plays is a cell of its sheet as the atlas
        // lays it out, in steel (and in violet, if made), and painted, but
        // for the empty frame below the view (the kit's lowered reset, the
        // scepter's lowered): the new sets never show a blank frame, their
        // lowest poses (the sword dropped, the scepter lowered) keep the
        // hand at the bottom edge.
        for (weapon, empty) in [(&SWORD, [7, 10]), (&SCEPTER, [7, 7])] {
            for attack in weapon.attacks {
                let sheet = weapon.sheets[attack.sheet];
                let lowered = empty[attack.sheet];
                for png in [Some(sheet.png), sheet.psionic].into_iter().flatten() {
                    let image = textures::embedded(png);
                    assert_eq!(
                        (image.width(), image.height()),
                        (sheet.grid.0 * FRAME.x, sheet.grid.1 * FRAME.y),
                        "{} {}: the sheet is not its grid",
                        weapon.name,
                        attack.name
                    );
                    let data = image.data.as_ref().expect("pixels");
                    let width = image.width() as usize;
                    for &(frame, _) in attack.timeline {
                        let (x0, y0) = (
                            (frame as u32 % sheet.grid.0 * FRAME.x) as usize,
                            (frame as u32 / sheet.grid.0 * FRAME.y) as usize,
                        );
                        let solid = (y0..y0 + FRAME.y as usize)
                            .flat_map(|y| (x0..x0 + FRAME.x as usize).map(move |x| y * width + x))
                            .filter(|&i| data[i * 4 + 3] >= SOLID)
                            .count();
                        let what = format!("{} {} frame {frame}", weapon.name, attack.name);
                        if frame == lowered {
                            assert!(solid < 50, "{what}: {solid} px");
                        } else {
                            assert!(solid > 500, "{what}: {solid} px");
                        }
                    }
                }
            }
        }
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
                    view.strike(false, seed, 0.5, None);
                    view.playing.expect("playing").attack
                })
                .collect::<Vec<_>>()
        };
        for (weapon, table) in WEAPONS.iter().enumerate().filter(|(_, w)| !w.hands) {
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
        // The scepter's three come in a seeded order too: not simply in
        // turn, and each run its own.
        let s = sequence(1, 7);
        assert!(s.windows(3).any(|w| w[0] == w[2]), "{s:?}");
        assert_ne!(s[..20], sequence(1, 8)[..20]);
    }

    #[test]
    fn every_right_hand_gear_has_a_weapon_drawn() {
        for gear in Gear::ALL.into_iter().filter(|g| g.is_weapon()) {
            let i = index_of(Some(gear));
            assert_eq!(
                WEAPONS[i].gear, gear,
                "{gear:?} draws as {}",
                WEAPONS[i].name
            );
        }
        assert_eq!(index_of(None), 0);
        assert_eq!(WEAPONS[PSIONIC_FORM].gear, Gear::Sword);
    }

    #[test]
    fn the_blade_swings_only_frames_it_has_in_violet() {
        let mut view = WeaponView {
            weapon: 1,
            ..default()
        };
        let mut seen = Vec::new();
        for _ in 0..40 {
            view.strike(true, 3, 0.5, None);
            let p = view.playing.expect("playing");
            assert_eq!(p.weapon, PSIONIC_FORM, "the blade is the sword's shape");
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
        view.strike(false, 1, 0.5, None);
        assert_eq!(view.playing.map(|p| p.attack().name), Some("chop"));
        view.choose("smash");
        view.strike(false, 1, 0.5, None);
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
    fn only_the_layer_that_swings_leaves_its_rest() {
        let dt = 1.0 / 60.0;
        let mut shown = Vec::new();
        // The scepter in hand, the blade swinging: the scepter stays at
        // rest throughout, the blade lifts and settles back after.
        let mut view = WeaponView {
            weapon: 1,
            ..default()
        };
        view.take_in(&[], dt, 1, 1, 0.5, &mut shown);
        view.take_in(&[Event::Swung { hit: None }], dt, 1, 1, 0.5, &mut shown);
        play(&mut view, 0.1, 1, &mut shown);
        assert_eq!(view.steel_rest, 1.0, "the scepter moved");
        assert_eq!(view.blade_rest, 0.0, "the blade did not lift");
        play(&mut view, 0.6, 0, &mut shown);
        assert!(!view.attacking());
        assert_eq!((view.steel_rest, view.blade_rest), (1.0, 1.0));
        // The sword swinging while the blade forms: the blade stays at rest.
        let mut view = WeaponView::default();
        view.take_in(&[], dt, 0, 1, 0.5, &mut shown);
        view.take_in(&[Event::Swung { hit: None }], dt, 0, 1, 0.5, &mut shown);
        play(&mut view, 0.1, 0, &mut shown);
        assert_eq!((view.steel_rest, view.blade_rest), (0.0, 1.0));
        // A change of weapons or a shot mid-swing: back at rest at once,
        // so it goes down from there.
        let shot = Event::Launched {
            id: 0,
            missile: Missile::Arrow,
            from: GridPos::new(1, 1),
            dir: zrpg_core::Facing::North,
        };
        let swap = Event::Swapped {
            weapon: Gear::Scepter,
        };
        for cut in [shot, swap] {
            view.take_in(&[Event::Swung { hit: None }], dt, 0, 1, 0.5, &mut shown);
            play(&mut view, 0.1, 0, &mut shown);
            assert_eq!(view.steel_rest, 0.0);
            view.take_in(&[cut], dt, 0, 1, 0.5, &mut shown);
            assert!(!view.attacking());
            assert_eq!((view.steel_rest, view.blade_rest), (1.0, 1.0), "{cut:?}");
            play(&mut view, 1.0, 0, &mut shown);
        }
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
        // The bow: the weapon in hand is out of view on the shot's own
        // frame, and up again after.
        let shot = [Event::Launched {
            id: 0,
            missile: Missile::Arrow,
            from: GridPos::new(1, 1),
            dir: zrpg_core::Facing::North,
        }];
        view.take_in(&shot, 0.0, 0, 1, 0.5, &mut shown);
        assert_eq!(view.put_down(), 1.0);
        assert!(view.drawing_the_bow());
        play(&mut view, BOW.attacks[0].contact_at() + 0.01, 0, &mut shown);
        assert!(!view.drawing_the_bow(), "loosed");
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
    fn the_bow_is_loosed_as_the_arrow_flies() {
        // The release shows within three frames of the press.
        assert!(BOW.attacks[0].contact_at() <= 0.05);
    }

    #[test]
    fn every_weapon_rests_low_at_the_right_off_the_vanishing_point() {
        for weapon in WEAPONS.iter().filter(|w| !w.hands) {
            for canvas in canvases() {
                let what = format!("{} on {canvas}", weapon.name);
                let (at, _) = rest_corner(weapon, canvas);
                let pixels = placed_pixels(&weapon.sheets[0], weapon.idle, at, canvas);
                assert!(pixels.len() > 600, "{what}: hardly shows");
                let centre = canvas / 2.0;
                // Below the view's centre, the tip or the head too, and
                // right of where a creature ahead stands.
                let top = pixels.iter().map(|p| p.1).min().unwrap_or(0);
                assert!(top as f32 > centre.y, "{what}: from row {top}");
                let left = pixels.iter().map(|p| p.0).min().unwrap_or(0);
                assert!(left as f32 > centre.x + 40.0, "{what}: from column {left}");
                // Held from below: it reaches the bottom edge.
                let bottom = pixels.iter().map(|p| p.1).max().unwrap_or(0);
                assert_eq!(bottom, canvas.y as i32 - 1, "{what}");
            }
        }
    }

    #[test]
    fn frames_run_off_where_they_should() {
        let fits = |weapon: &Weapon, sheet: usize| {
            let s = weapon.sheets[sheet];
            let steel = textures::embedded(s.png);
            padded(&steel, &steel, s.grid).1
        };
        let steel = textures::embedded(SWORD.sheets[0].png);
        assert_eq!(idle_top(&steel, SWORD.sheets[0].grid, SWORD.idle), Some(78));
        let kit = fits(&SWORD, 0);
        assert_eq!(kit.len(), 12);
        // The follow-through and the finish leave by the left.
        assert!(kit[5].at_left() && kit[6].at_left());
        for i in [0, 1, 2, 3, 4, 7, 8, 9, 10, 11] {
            assert!(!kit[i].at_left() && !kit[i].top, "frame {i}");
        }
        // The wind-up's fist runs off the right: it stays at the edge. The
        // rest, the contact and the recovery move in.
        assert!(!kit[2].aims);
        for i in [0, 1, 3, 4, 8, 9, 10, 11] {
            assert!(kit[i].aims, "frame {i}");
        }
        let moves = fits(&SWORD, 1);
        // The backhand's wind-up comes from the left; its follow-through
        // leaves by the top right, blade first.
        assert!(moves[1].at_left() && !moves[3].aims);
        // The chop's raise runs off the top and rises on a taller canvas.
        assert!(moves[4].top && moves[4].rises && moves[4].aims);
        let scepter = fits(&SCEPTER, 0);
        assert!(scepter[6].at_left());
        // The smash's raise runs off the top too; the sweep's wind-up
        // has the head at the right edge.
        assert!(scepter[1].top && scepter[1].rises);
        assert!(!scepter[4].aims);
        // The bow's first frame is empty: nothing at rest.
        let bow = textures::embedded(BOW.sheets[0].png);
        assert_eq!(idle_top(&bow, BOW.sheets[0].grid, BOW.idle), None);
    }

    #[test]
    fn no_painted_edge_ever_shows() {
        // Wherever a frame goes, on any canvas, mid-swing or at rest, where
        // its painting runs off an edge of the frame that edge is beyond
        // the canvas's, or the padding carries the arm on to it.
        for weapon in every_weapon() {
            for (s, sheet) in weapon.sheets.iter().enumerate() {
                let steel = textures::embedded(sheet.png);
                let (_, fits) = padded(&steel, &steel, sheet.grid);
                for (frame, fit) in fits.iter().enumerate() {
                    for canvas in canvases() {
                        for (offset, aim) in [(Vec2::ZERO, 1.0), (weapon.rest, 0.0)] {
                            let at = corner(canvas, *fit, offset, aim);
                            let what =
                                format!("{} sheet {s} frame {frame} on {canvas}", weapon.name);
                            let pad = PAD.as_vec2();
                            if fit.top {
                                assert!(at.y <= 0.0, "{what}: its top at {}", at.y);
                            }
                            if fit.left {
                                assert!(at.x <= 0.0, "{what}: its left at {}", at.x);
                            }
                            if fit.right {
                                let reach =
                                    at.x + FRAME.x as f32 + if fit.aims { pad.x } else { 0.0 };
                                assert!(reach >= canvas.x, "{what}: right edge at {reach}");
                            }
                            if fit.bottom {
                                let reach =
                                    at.y + FRAME.y as f32 + if fit.rises { pad.y } else { 0.0 };
                                assert!(reach >= canvas.y, "{what}: bottom edge at {reach}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_blow_lands_at_the_centre_on_any_canvas() {
        // Mid-swing, each attack's contact frame has the weapon across the
        // canvas's middle columns (centre +- 40), where a creature a square
        // ahead stands, on wide canvases as on the first. (The gauntlets'
        // are checked on every canvas below.)
        for weapon in WEAPONS.iter().filter(|w| !w.hands) {
            for attack in weapon.attacks {
                let sheet = &weapon.sheets[attack.sheet];
                let frame = attack.timeline[attack.contact].0;
                let steel = textures::embedded(sheet.png);
                let fit = padded(&steel, &steel, sheet.grid).1[frame];
                assert!(
                    fit.aims,
                    "{} {}: stays at the edge",
                    weapon.name, attack.name
                );
                for canvas in canvases() {
                    let at = corner(canvas, fit, Vec2::ZERO, 1.0).round();
                    let middle = placed_pixels(sheet, frame, at, canvas)
                        .into_iter()
                        .filter(|&(x, y)| {
                            (x as f32 - canvas.x / 2.0).abs() <= 40.0
                                && (y as f32) < canvas.y - 16.0
                        })
                        .count();
                    assert!(
                        middle > 150,
                        "{} {} on {canvas}: {middle} px in the middle",
                        weapon.name,
                        attack.name
                    );
                }
            }
        }
    }

    #[test]
    fn the_padding_carries_the_arm_on() {
        // The forehand's contact, moved in on a 20:9 canvas: its sleeve
        // still reaches the canvas's right edge.
        let sheet = &SWORD.sheets[0];
        let steel = textures::embedded(sheet.png);
        let fit = padded(&steel, &steel, sheet.grid).1[4];
        let canvas = Vec2::new(480.0, 216.0);
        let at = corner(canvas, fit, Vec2::ZERO, 1.0);
        assert_eq!(at.x, 80.0);
        let pixels = placed_pixels(sheet, 4, at, canvas);
        assert!(pixels.iter().any(|&(x, _)| x == 479), "the arm stops short");
        // And the chop's raise, up on a taller canvas: down to its bottom.
        let sheet = &SWORD.sheets[1];
        let steel = textures::embedded(sheet.png);
        let fit = padded(&steel, &steel, sheet.grid).1[4];
        let canvas = Vec2::new(456.0, 256.0);
        let at = corner(canvas, fit, Vec2::ZERO, 1.0);
        assert_eq!(at.y, 0.0);
        let pixels = placed_pixels(sheet, 4, at, canvas);
        assert!(pixels.iter().any(|&(_, y)| y == 255), "the arm stops short");
        assert!(pixels.iter().any(|&(_, y)| y == 0), "the blade stops short");
    }

    #[test]
    fn the_reach_is_where_the_frame_is_painted() {
        let sheet = &SWORD.sheets[0];
        let steel = textures::embedded(sheet.png);
        let (image, _) = padded(&steel, &steel, sheet.grid);
        let mask = Arc::new(Mask::of_grid(&image, sheet.grid));
        // The kit's draw-back at the first canvas: its fist high at the
        // right, its point near the top.
        let reach = Reach(vec![(mask.clone(), 1, IVec2::ZERO, false)]);
        let hand = Rect::new(290.0, 180.0, 318.0, 200.0);
        assert!(reach.covers(hand, true) > 100);
        assert_eq!(reach.covers(Rect::new(0.0, 0.0, 100.0, 100.0), true), 0);
        // A row that keeps whole over the gauntlets (the vitals) asks
        // without them: the other weapons still count, the hands do not.
        assert_eq!(reach.covers(hand, false), reach.covers(hand, true));
        let fists = Reach(vec![(mask, 1, IVec2::ZERO, true)]);
        assert!(fists.covers(hand, true) > 100);
        assert_eq!(fists.covers(hand, false), 0);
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

    /// The gauntlets' events for a blow: what the core sends.
    fn punch(blow: Blow, hit: bool, runes: u8, staggered: bool) -> Vec<Event> {
        use zrpg_core::Met;
        let mut out = vec![Event::Swung {
            hit: hit.then_some(3),
        }];
        if hit {
            out.push(Event::EnemyHurt {
                id: 3,
                damage: 2,
                staggered,
            });
        }
        out.push(Event::Punched {
            blow,
            met: if hit { Met::Creature } else { Met::Air },
            runes,
            charged: false,
        });
        out
    }

    /// A view with the gauntlets in hand, a frame into its run.
    fn gauntlets() -> (WeaponView, Vec<Event>) {
        let mut view = WeaponView {
            weapon: 2,
            ..default()
        };
        let mut shown = Vec::new();
        view.take_in(&[], 1.0 / 60.0, 0, 1, 0.35, &mut shown);
        (view, shown)
    }

    #[test]
    fn the_gauntlets_throw_the_cores_blow_with_the_hands_it_takes() {
        assert_eq!(WEAPONS[2].gear, Gear::Gauntlets);
        assert_eq!(index_of(Some(Gear::Gauntlets)), 2);
        for (attack, blow) in fist_view::BLOWS.iter().enumerate() {
            let (mut view, mut shown) = gauntlets();
            view.take_in(
                &punch(*blow, true, 1, false),
                1.0 / 60.0,
                0,
                1,
                0.35,
                &mut shown,
            );
            let p = view.playing.expect("throwing");
            assert_eq!((p.weapon, p.attack, p.psionic), (2, attack, false));
            play(&mut view, 0.08, 0, &mut shown);
            // Only the hands that throw it leave their rest.
            for side in [LEFT, RIGHT] {
                let swings = fist_view::SWINGS[attack][side];
                assert_eq!(view.hands_rest[side] < 1.0, swings, "{blow:?} {side}");
            }
            // The overlay weapons stay down: no blade, no steel.
            assert_eq!(view.blade_rest, 1.0);
        }
    }

    #[test]
    fn the_runes_show_the_string_as_the_blows_land() {
        let (mut view, mut shown) = gauntlets();
        // The left jab lands: its rune lights at contact, not before.
        view.take_in(
            &punch(Blow::LeftJab, true, 1, false),
            1.0 / 60.0,
            0,
            1,
            0.35,
            &mut shown,
        );
        assert_eq!(view.runes, 0);
        play(&mut view, 0.05, 0, &mut shown);
        assert_eq!(view.rune_light(), [0.0, 0.0]);
        play(&mut view, 0.1, 0, &mut shown);
        assert_eq!(view.runes, 1);
        let [left, right] = view.rune_light();
        assert!(
            left > 1.0 && right == 0.0,
            "the left lights, flashing: {left}"
        );
        play(&mut view, 0.3, 0, &mut shown);
        assert_eq!(view.rune_light(), [RUNE_GAIN, 0.0]);
        // The right lands: both lit.
        view.take_in(
            &punch(Blow::RightJab, true, 2, false),
            1.0 / 60.0,
            0,
            1,
            0.35,
            &mut shown,
        );
        play(&mut view, 0.4, 0, &mut shown);
        assert_eq!(view.rune_light(), [RUNE_GAIN; 2]);
        // The heavy: lit until it lands, then discharged.
        view.take_in(
            &punch(Blow::Heavy, true, 0, true),
            1.0 / 60.0,
            0,
            1,
            0.65,
            &mut shown,
        );
        play(&mut view, 0.05, 0, &mut shown);
        assert_eq!(view.runes, 2);
        play(&mut view, 0.1, 0, &mut shown);
        assert_eq!(view.runes, 0);
        play(&mut view, RUNE_FADES_SECS + 0.02, 0, &mut shown);
        assert_eq!(view.rune_light(), [0.0, 0.0]);
        // A jab into the air: out as it is seen to meet nothing.
        let (mut view, mut shown) = gauntlets();
        view.runes = 1;
        view.rune_glow = [1.0, 0.0];
        view.take_in(
            &punch(Blow::RightJab, false, 0, false),
            1.0 / 60.0,
            0,
            1,
            0.35,
            &mut shown,
        );
        assert_eq!(view.runes, 1, "not before contact");
        play(&mut view, 0.15, 0, &mut shown);
        assert_eq!(view.runes, 0);
    }

    #[test]
    fn sparks_burst_where_the_blow_lands_and_end_with_the_next() {
        let (mut view, mut shown) = gauntlets();
        // A miss: no sparks, no hit-stop.
        view.take_in(
            &punch(Blow::LeftJab, false, 0, false),
            1.0 / 60.0,
            0,
            1,
            0.35,
            &mut shown,
        );
        play(&mut view, 0.15, 0, &mut shown);
        assert!(view.sparks.is_none());
        assert_eq!(view.playing.map(|p| p.stop), Some(0.0));
        // A hit: the short burst at its contact point, over in 0.15 s.
        view.take_in(
            &punch(Blow::LeftJab, true, 1, false),
            1.0 / 60.0,
            0,
            1,
            0.35,
            &mut shown,
        );
        play(&mut view, 0.11, 0, &mut shown);
        let burst = view.sparks.expect("sparks");
        assert!(!burst.stagger);
        assert!(burst.at.distance(fist_view::CONTACT[0]) <= SPARK_JITTER * 1.5);
        play(&mut view, 0.16, 0, &mut shown);
        assert!(view.sparks.is_none(), "over");
        // A stagger: the whole burst, ended by the next blow.
        view.take_in(
            &punch(Blow::RightJab, true, 2, true),
            1.0 / 60.0,
            0,
            1,
            0.35,
            &mut shown,
        );
        play(&mut view, 0.15, 0, &mut shown);
        assert!(view.sparks.is_some_and(|b| b.stagger));
        view.take_in(
            &punch(Blow::Heavy, true, 0, true),
            1.0 / 60.0,
            0,
            1,
            0.65,
            &mut shown,
        );
        assert!(view.sparks.is_none(), "the next blow ends them");
        // The heavy's, at the fists' meeting.
        play(&mut view, 0.11, 0, &mut shown);
        let burst = view.sparks.expect("sparks");
        assert!(burst.stagger && burst.at.distance(fist_view::CONTACT[2]) <= SPARK_JITTER * 1.5);
    }

    #[test]
    fn a_hand_settles_back_to_rest_without_a_jump() {
        // Once a blow's last pose has played, each hand eases back to its
        // rest (or, as lightning fists, the guard) with its fist moving a
        // little each frame, never leaping from where the blow left it.
        for charged in [false, true] {
            for blow in Blow::ALL {
                let (mut view, mut shown) = gauntlets();
                if charged {
                    view.charged = true;
                    view.guard = 1.0;
                }
                let mut events = punch(blow, true, blow.runes_after(0), false);
                for e in &mut events {
                    if let Event::Punched { charged: c, .. } = e {
                        *c = charged;
                    }
                }
                view.take_in(&events, 1.0 / 60.0, u8::from(charged), 1, 0.65, &mut shown);
                let (mut last, mut worst) = ([None::<Vec2>; 2], 0.0f32);
                for _ in 0..60 {
                    let ended = view.playing.is_none();
                    for side in [LEFT, RIGHT] {
                        let pose = view.hand_pose(side, 0.0, 0.0);
                        let fist = fist_view::FISTS[side][pose.cell as usize] + pose.offset;
                        if let (true, Some(was)) = (ended, last[side]) {
                            worst = worst.max(was.distance(fist));
                        }
                        last[side] = Some(fist);
                    }
                    play(&mut view, 1.0 / 60.0, u8::from(charged), &mut shown);
                }
                assert!(
                    worst < 12.0,
                    "{blow:?}, charged {charged}: a {worst:.1} px leap"
                );
            }
        }
    }

    /// What the light shader adds for light `lit` (linear) drawn with
    /// `tint`, as `fist_light.wgsl` works it out.
    fn shade(lit: Vec3, tint: Tint) -> Vec3 {
        let (gain, (white, hue)) = tint.light();
        let w = lit.min_element();
        let strength = (lit - Vec3::splat(w)).max_element();
        let recoloured = w * white.truncate() + strength * hue.truncate();
        lit.lerp(recoloured, gain.w) * gain.truncate()
    }

    #[test]
    fn light_is_drawn_as_made_or_turned_to_the_arts_colours() {
        let lin = |r: u8, g: u8, b: u8| {
            let c = Color::srgb_u8(r, g, b).to_linear();
            Vec3::new(c.red, c.green, c.blue)
        };
        // As made: exactly the light, whatever it is (sparks, runes).
        for lit in [lin(255, 225, 120), lin(205, 250, 255), lin(40, 150, 215)] {
            assert!(shade(lit, Tint::AsMade).distance(lit) < 1e-6);
        }
        // The double punch's cyan arcs, turned violet: core, halo and rim
        // land near the psionic bolts' own (fist_view.json).
        let near = |a: Vec3, b: Vec3| (a - b).abs().max_element() < 0.06;
        for (cyan, violet) in [
            ((225, 248, 255), (242, 226, 255)),
            ((45, 150, 230), (140, 70, 232)),
            ((20, 58, 92), (62, 30, 100)),
        ] {
            let got = shade(lin(cyan.0, cyan.1, cyan.2), Tint::Violet);
            let want = lin(violet.0, violet.1, violet.2);
            assert!(near(got, want), "{cyan:?}: {got} against {want}");
        }
        // And the guard's violet bolts turned the runes' cyan, all the way.
        let got = shade(lin(140, 70, 232), Tint::Cyan(1.0));
        assert!(near(got, lin(45, 150, 230)), "{got}");
        assert!(shade(lin(140, 70, 232), Tint::Cyan(0.5)).y > lin(140, 70, 232).y);
    }

    #[test]
    fn lightning_fists_rise_into_the_guard_and_go_out_at_once() {
        use fist_view::pose;
        let (mut view, mut shown) = gauntlets();
        view.charged = true;
        for _ in 0..30 {
            view.guard = (view.guard + 1.0 / 60.0 / GUARD_SECS).min(1.0);
            play(&mut view, 1.0 / 60.0, 1, &mut shown);
        }
        let mut seen = std::collections::HashSet::new();
        for k in 0..60 {
            let pose = view.hand_pose(LEFT, k as f32 / 60.0, 0.0);
            assert_eq!(pose.cell, pose::GUARD);
            assert_eq!(
                pose.tint,
                Tint::AsMade,
                "the guard's bolts are violet as made"
            );
            seen.insert(pose.bolts);
            play(&mut view, 1.0 / 60.0, 1, &mut shown);
        }
        assert!(seen.len() >= 4, "{seen:?}");
        // Settled in the guard: where the guard rests.
        let pose = view.hand_pose(RIGHT, 0.0, 0.0);
        assert!(
            (pose.offset - fist_view::GUARD[RIGHT]).length() < 3.5,
            "{pose:?}"
        );
        // A lit rune, its plate turned away, shows in its hand's crackle.
        view.runes = 1;
        play(&mut view, 0.1, 1, &mut shown);
        assert_eq!(view.hand_pose(LEFT, 0.0, 0.0).tint, Tint::Cyan(1.0));
        assert_eq!(view.hand_pose(RIGHT, 0.0, 0.0).tint, Tint::AsMade);
        // The state ends: every bolt goes out at once.
        view.charged = false;
        assert_eq!(view.hand_pose(LEFT, 0.0, 0.0).bolts, None);
        assert_eq!(view.hand_pose(RIGHT, 0.0, 0.0).bolts, None);
        // At rest again, low at the sides.
        view.guard = 0.0;
        let pose = view.hand_pose(LEFT, 0.0, 0.0);
        assert_eq!(pose.cell, pose::IDLE);
        assert!(
            (pose.offset - fist_view::REST[LEFT]).length() < 3.5,
            "{pose:?}"
        );
    }

    #[test]
    fn every_gauntlet_blow_lands_at_the_centre_on_every_canvas() {
        // At contact the fists (both, for the double punch) cross the
        // canvas's middle 80 columns, above its bottom 16 rows, where a
        // creature a square ahead stands, and their sparks burst within 20
        // px of its middle column: on every canvas a window can get.
        let art = hand_art();
        let canvases = crate::screen::every_canvas();
        for (a, attack) in GAUNTLETS.attacks.iter().enumerate() {
            let step = fist_view::STEPS[attack.timeline[attack.contact].0];
            let fists: Vec<Painted> = [LEFT, RIGHT]
                .into_iter()
                .filter(|&side| fist_view::SWINGS[a][side])
                .map(|side| Painted::of(&art.masks[side], step.hands[side] as usize))
                .collect();
            for c in &canvases {
                let size = Vec2::new(c.width as f32, c.height as f32);
                let origin = fist_view::cell_origin(size).as_ivec2();
                let middle = c.width as i32 / 2;
                let (min, max) = (
                    IVec2::new(middle - 40, 0) - origin,
                    IVec2::new(middle + 40, c.height as i32 - 16) - origin,
                );
                let crossing: u32 = fists.iter().map(|p| p.count(min, max)).sum();
                let what = format!("{} on {}x{}", attack.name, c.width, c.height);
                assert!(crossing > 150, "{what}: {crossing} px in the middle");
                let sparks = origin.as_vec2() + fist_view::CONTACT[a];
                assert!((sparks.x - size.x / 2.0).abs() <= 20.0, "{what}: {sparks}");
                assert!(
                    sparks.y > 0.0 && sparks.y < size.y - 16.0,
                    "{what}: {sparks}"
                );
            }
        }
    }

    /// Every whole offset the breath and the walking bob take a resting
    /// hand to from `rest`: across either way, down only.
    fn swayed(rest: Vec2) -> Vec<IVec2> {
        let sway = Vec2::new(SWAY_PX.0 + BOB_PX.0, SWAY_PX.1 + BOB_PX.1);
        let (lo, hi) = (
            (rest + Vec2::new(-sway.x, 0.0)).round().as_ivec2(),
            (rest + sway).round().as_ivec2(),
        );
        (lo.x..=hi.x)
            .flat_map(|x| (lo.y..=hi.y).map(move |y| IVec2::new(x, y)))
            .collect()
    }

    #[test]
    fn the_resting_runes_are_whole_on_every_canvas() {
        // The runes are the string's count: at rest, with the breath and
        // the walking bob at their lowest, every pixel of both is in view
        // on every canvas a window can get (on 216 rows too, where the
        // cells are centred up and down), but a tiny window's below
        // REST_ROWS, which has room for them and the HUD's columns both.
        use fist_view::{REST, REST_ROWS, pose};
        let runes =
            [LEFT, RIGHT].map(|side| fist_view::lit_pixels(true, side, pose::IDLE as usize, 1));
        assert!(runes.iter().all(|r| r.len() > 50));
        let mut checked = 0;
        for c in crate::screen::every_canvas() {
            let size = Vec2::new(c.width as f32, c.height as f32);
            if size.y < REST_ROWS {
                continue;
            }
            let origin = fist_view::cell_origin(size) + Vec2::Y * fist_view::rest_lift(size);
            for side in [LEFT, RIGHT] {
                for offset in swayed(REST[side]) {
                    let at = origin.as_ivec2() + offset;
                    let out = runes[side]
                        .iter()
                        .map(|&p| p + at)
                        .filter(|p| {
                            p.x < 0 || p.y < 0 || p.x >= c.width as i32 || p.y >= c.height as i32
                        })
                        .count();
                    assert_eq!(out, 0, "{side} on {}x{} at {offset}", c.width, c.height);
                }
            }
            checked += 1;
        }
        assert!(checked > 1000, "{checked}");
    }

    #[test]
    fn lightning_fists_crackle_where_they_are_seen() {
        // In the charged guard every beat of the loop lights each fist with
        // bolts, or at least the glow they leave on the iron, above the
        // bottom 20 rows and inside the canvas, on every canvas (but a tiny
        // window's, below REST_ROWS): the crackle (and the cyan of a lit
        // rune's hand) is always in view.
        use fist_view::{CHARGED, GUARD, REST_ROWS, bolt};
        let cells: Vec<Vec<Vec<IVec2>>> = [LEFT, RIGHT]
            .iter()
            .map(|&side| {
                (0..bolt::COUNT)
                    .map(|b| fist_view::lit_pixels(false, side, b, 40))
                    .collect()
            })
            .collect();
        let mut fewest = usize::MAX;
        for c in crate::screen::every_canvas() {
            let size = Vec2::new(c.width as f32, c.height as f32);
            if size.y < REST_ROWS {
                continue;
            }
            let origin = fist_view::cell_origin(size) + Vec2::Y * fist_view::rest_lift(size);
            let (w, h) = (c.width as i32, c.height as i32 - 20);
            for (bolts, _) in CHARGED {
                for side in [LEFT, RIGHT] {
                    for offset in swayed(GUARD[side]) {
                        let at = origin.as_ivec2() + offset;
                        let seen = cells[side][bolts[side] as usize]
                            .iter()
                            .map(|&p| p + at)
                            .filter(|p| p.x >= 0 && p.y >= 0 && p.x < w && p.y < h)
                            .count();
                        fewest = fewest.min(seen);
                        assert!(
                            seen >= 25,
                            "{side} {} on {}x{}: {seen} px in view",
                            bolts[side],
                            c.width,
                            c.height
                        );
                    }
                }
            }
        }
        std::println!("the charged guard: at least {fewest} px of light in view a fist");
    }

    #[test]
    fn quick_jabs_never_make_a_fist_leap() {
        // Quick Hands at its most brings the next jab before the last is
        // over: the hand cut short stays in the pose it had reached, where
        // it was, and settles back from there as from a jab's last pose,
        // its fist moving a little each frame, never leaping to its rest.
        let quick = zrpg_core::fists::tuning::JAB_COOLDOWN * 0.6;
        let (mut view, mut shown) = gauntlets();
        let dt = 1.0 / 60.0;
        let mut last = [None::<Vec2>; 2];
        let mut was = [false; 2];
        let (mut worst, mut cuts) = (0.0f32, 0);
        let (mut t, mut next, mut blows) = (0.0f32, 0.0f32, 0);
        while t < 2.5 {
            let events = if t >= next {
                next += quick;
                blows += 1;
                let blow = if blows % 2 == 1 {
                    Blow::LeftJab
                } else {
                    Blow::RightJab
                };
                punch(blow, true, 1, false)
            } else {
                Vec::new()
            };
            view.take_in(&events, dt, 0, 1, quick, &mut shown);
            for side in [LEFT, RIGHT] {
                let swings = view.hand_swings(side);
                let pose = view.hand_pose(side, 0.0, 0.0);
                let fist = fist_view::FISTS[side][pose.cell as usize] + pose.offset;
                if was[side] && !swings && view.playing.is_some() {
                    // Just cut short: in the pose it was cut in, at its
                    // painted place, not at its rest.
                    cuts += 1;
                    assert_eq!(Some(pose.cell), view.settle_from[side], "{t}");
                    assert!(pose.offset.length() < 2.0, "{t}: {pose:?}");
                } else if let (false, Some(prev)) = (swings, last[side]) {
                    // Settling or at rest: a little each frame (the settle
                    // takes 150 ms, however far it has to go).
                    worst = worst.max(prev.distance(fist));
                }
                last[side] = Some(fist);
                was[side] = swings;
            }
            t += dt;
        }
        assert!(cuts >= 5, "{cuts} jabs cut short");
        assert!(worst < 18.0, "a {worst:.1} px leap");
    }

    #[test]
    fn the_light_is_made_once_for_every_way_it_is_drawn() {
        // Every rune brightness a string gives, and every step of the
        // guard's turn to cyan, is drawn by a material made as the
        // gauntlets load, near enough the light asked for.
        for k in 0..=180 {
            let light = k as f32 / 100.0;
            let level = RUNE_LEVELS[rune_level(light)];
            assert!((level - light).abs() <= 0.2 + 1e-6, "{light}: {level}");
        }
        assert_eq!(RUNE_LEVELS[rune_level(RUNE_GAIN)], RUNE_GAIN);
        for k in 1..=100 {
            let k = k as f32 / 100.0;
            let Tint::Cyan(made) = Tint::of_index(Tint::Cyan(k).index()) else {
                panic!("{k}: not cyan");
            };
            assert!(
                made >= k - 1e-6 && made - k < 1.0 / CYAN_STEPS as f32 + 1e-6,
                "{k}: {made}"
            );
        }
        for tint in [Tint::AsMade, Tint::Violet] {
            assert_eq!(Tint::of_index(tint.index()), tint);
        }
        assert!((0..Tint::COUNT).all(|i| Tint::of_index(i).index() == i));
        // One for every lit cell and every way: none made on the fly.
        let art = hand_art();
        let mut lights = Assets::<FistLight>::default();
        let made = FistLights::make(&art, &mut lights);
        let cells = |p: &fist_view::Packed| p.cuts.iter().flatten().count();
        let want = 2 * cells(&art.runes[LEFT]).max(cells(&art.runes[RIGHT])) * RUNE_LEVELS.len();
        let runes: usize = made.runes.iter().flatten().map(Vec::len).sum();
        assert!(runes <= want && runes >= RUNE_LEVELS.len() * 20, "{runes}");
        let bolts: usize = made.bolts.iter().flatten().map(Vec::len).sum();
        assert_eq!(
            bolts,
            (cells(&art.bolts[LEFT]) + cells(&art.bolts[RIGHT])) * Tint::COUNT
        );
        assert_eq!(lights.len(), runes + bolts + cells(&art.sparks));
    }

    #[test]
    fn no_end_of_a_gauntlet_forearm_ever_shows() {
        // Where a hand's cut runs to its outer edge, carried on, that edge
        // is beyond the canvas's on every canvas, at its painted place and
        // at rest; and every cut that reaches the cell's bottom is drawn
        // down to the canvas's bottom or past it.
        let art = hand_art();
        for c in crate::screen::every_canvas() {
            let size = Vec2::new(c.width as f32, c.height as f32);
            let origin = fist_view::cell_origin(size);
            for side in [LEFT, RIGHT] {
                for (cell, cut) in art.hands[side].cuts.iter().enumerate() {
                    let cut = cut.expect("every pose shows");
                    let rest = if cell == fist_view::pose::GUARD as usize {
                        fist_view::GUARD[side]
                    } else {
                        fist_view::REST[side]
                    };
                    for offset in [Vec2::ZERO, rest] {
                        let at = (origin + offset).round() + cut.offset.as_vec2();
                        let what = format!("{side} cell {cell} on {}x{}", c.width, c.height);
                        let carry = fist_view::CARRY as i32;
                        if side == LEFT && cut.offset.x == -carry {
                            assert!(at.x <= 0.0, "{what}: starts at {}", at.x);
                        }
                        let right = cut.offset.x + cut.size.x as i32;
                        if side == RIGHT && right == fist_view::CELL.x as i32 + carry {
                            assert!(at.x + cut.size.x as f32 >= size.x, "{what}: ends short");
                        }
                        if cut.offset.y + cut.size.y as i32 == fist_view::CELL.y as i32 {
                            assert!(at.y + cut.size.y as f32 >= size.y, "{what}: floats");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_level_up_cards_wait_for_the_blow_that_earned_them() {
        // A kill that brings a level: the cards come up once the blow is
        // seen to land, not over a swing held half way with its kill and
        // its fanfare still to come.
        let mut g = crate::testing::corridor(10);
        let mut foe = zrpg_core::Enemy::new(1, zrpg_core::GridPos::new(3, 1));
        foe.hp = 1;
        g.enemies = vec![foe];
        g.player.xp = g.player.xp_needed() - 1;
        g.player.attack_cooldown = 0.0;
        let mut app = crate::testing::app(g);
        app.init_resource::<WeaponView>()
            .init_resource::<Shown>()
            .add_systems(Update, react.after(crate::simulate));
        let mut landed = false;
        let mut opened = false;
        for i in 0..60 {
            let held: &[crate::input::Action] = if i == 0 {
                &[crate::input::Action::Attack]
            } else {
                &[]
            };
            crate::testing::frame(&mut app, held);
            let world = app.world();
            landed |= world
                .resource::<Shown>()
                .iter()
                .any(|e| matches!(e, Event::EnemyDied { .. }));
            if world.resource::<crate::picker::Picker>().is_open() {
                opened = true;
                break;
            }
        }
        assert!(opened, "the cards come up");
        assert!(landed, "over a blow still in the air");
    }
}
