//! Living flame: how each light moves and breathes over time.
//!
//! Every fire used to flicker the same way (three sines, `ZRPG_FLAME=0`
//! still does). Here each kind of source has a temperament of its own (a
//! [`Voice`]): the torch in your hand is lively, a torch on the wall burns
//! steady and now and then gutters, candles are small and nervous, a
//! lantern is calm behind its cage, a brazier rolls and surges, lava
//! pulses slowly, a ghost light does nothing a fire would. A flame is made
//! of
//!
//! - a quick flicker: a few layers of smooth noise, seeded for each light,
//!   so no two dance in step;
//! - a slow swell, a breath or two every ten seconds;
//! - rare events ([`Rare`]): a gutter (a quick dip, then a flare as it
//!   catches again), a brazier's surge, a bubble in the lava;
//! - a draught ([`draught`]): now and then one passes through the place and
//!   touches every flame on its way, one after another down a corridor.
//!
//! Its light does more than brighten and dim: its source wanders a hair
//! ([`Source::wander`]), its colour follows its brightness ([`tint`]:
//! dimmer burns deeper, a flare paler) and its reach draws in as it dims
//! ([`Temperament::reach_at`]). The torch in your hand also takes the wind
//! of your own steps and turns ([`Carried`]).
//!
//! All of it is plain arithmetic on the time, a seed and a place: nothing
//! is remembered from frame to frame but how the flame in your hand has
//! been carried, nothing is allocated, and the same moment always gives
//! the same flame, so a capture on a steady clock can be made again
//! (`lookbook --steady`). Every part swings about nothing, so over time a
//! light burns exactly as bright, and in the colour, it was planned at.
//!
//! For captures, the flame's clock can be moved ([`Settings`]):
//! `ZRPG_FLAME_AT=12.5` holds every flame at that second,
//! `ZRPG_FLAME_SHIFT=3` runs it that much ahead, and `ZRPG_FLAME=0` burns
//! the old flicker, for a picture of before.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use bevy::prelude::*;
use zrpg_core::rng::mix64;

/// What kind of source a light is: each has its own temperament.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// The torch in your hand: lively, and it takes your movement.
    Hand,
    /// A torch in a sconce: steady, with a gutter now and then.
    Torch,
    /// Candles: small and nervous, the first to take a draught.
    Candles,
    /// A lantern: calm behind its cage.
    Lantern,
    /// A brazier: a big open fire that rolls slowly and surges.
    Brazier,
    /// Lava in a vent: a slow pulse, and a bubble now and then.
    Coals,
    /// A ghost light: it swells and holds its breath as no fire does,
    /// shivers, and hovers.
    Ghost,
    /// A crystal: a quiet glow with a glint now and then.
    Crystal,
}

/// How a voice's slow swell and quick flicker are shaped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// Smooth noise over two slow breaths.
    Fire,
    /// The same, its breath a pulse: quicker up than down.
    Pulse,
    /// A breath that lingers and hurries, and a shiver that comes and
    /// goes: nothing a fire does.
    Uncanny,
}

/// Something that happens to a flame now and then: it dips for a moment
/// and flares as it recovers (a gutter), or, with a `depth` below zero,
/// flares first and sags after (a surge, a bubble, a glint). The recovery
/// is as much light as the dip took, so an event adds none and takes none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rare {
    /// Seconds from one to the next, on average (0: never).
    pub every: f32,
    /// How deep it dips, as a share of its light.
    pub depth: f32,
    /// How long the dip lasts, and the recovery after it, in seconds.
    pub dip: f32,
    pub recover: f32,
}

/// A voice's temperament. Shares are of the light's own brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temperament {
    pub manner: Manner,
    /// The quick flicker: how far it swings either way, and how fast (the
    /// knots of its slowest layer, a second).
    pub flicker: f32,
    pub rate: f32,
    /// The slow swell: how far either way, and breaths a second.
    pub swell: f32,
    pub breath: f32,
    pub rare: Rare,
    /// How deep a passing draught dips it (below zero: it glows instead,
    /// as coals do when the air moves over them).
    pub draught: f32,
    /// How far its light wanders from where it hangs, and how far its
    /// whole body hovers (a ghost light's), in world units.
    pub jitter: f32,
    pub hover: f32,
    /// How far its colour follows its brightness ([`tint`]; 0: not at
    /// all).
    pub warmth: f32,
    /// How far its reach draws in as it dims ([`Temperament::reach_at`]).
    pub reach: f32,
}

/// The dip's and the recovery's shapes peak this far through them (both
/// come on faster than they go), and the recovery begins this far through
/// the dip.
const DIP_PEAK: f32 = 0.4;
const RECOVER_PEAK: f32 = 0.25;
const RECOVER_FROM: f32 = 0.55;
/// One event to the next differs: each is this deep at least (of its
/// voice's depth) and runs this slow or fast.
const SHALLOWEST: f32 = 0.7;
const PACES: (f32, f32) = (0.85, 1.15);
/// The quick flicker's three layers: each one's share of the swing, and
/// how much faster than the first it runs (never a whole multiple, so they
/// never fall in step).
const LAYERS: [(f32, f32); 3] = [(0.5, 1.0), (0.32, 2.17), (0.18, 4.63)];
/// A second breath under the first, slower by the golden ratio, so the two
/// never repeat together.
const SECOND_BREATH: (f32, f32) = (0.38, 0.618);
/// Each light breathes this much slower or faster than its voice, and its
/// breath wanders this far ahead of itself or behind (radians), turning
/// about this many times a breath.
const OWN_PACE: f32 = 0.12;
const BREATH_WANDERS: f32 = 2.5;
const BREATH_KNOTS: f32 = 0.6;
/// A pulse's breath: this much of its octave under it, and the most the
/// two come to together.
const PULSE_OCTAVE: f32 = 0.28;
const PULSE_MOST: f32 = 1.13;
/// An uncanny breath's pace swings this far (radians), this many times a
/// breath.
const UNCANNY: (f32, f32) = (1.2, 0.29);
/// An uncanny shiver comes this many times a second, and each light's
/// comes that much sooner or later, at a pitch that much lower or higher.
const SHIVER: (f32, f32) = (0.083, 0.12);

/// A draught passes through a place in one of every `DRAUGHT_SLOT` seconds
/// with this chance (one in 43 seconds or so), along one of the four ways
/// the corridors run, this fast (cells a second, the slowest and the
/// fastest), and this strong at its weakest (of 1).
const DRAUGHT_SLOT: f32 = 26.0;
const DRAUGHT_CHANCE: f32 = 0.6;
const DRAUGHT_SPEED: (f32, f32) = (3.0, 4.5);
const DRAUGHT_WEAKEST: f32 = 0.6;
/// It comes in a cell outside a floor's edge and dies out this far on
/// (floors are 16 cells across at most).
const DRAUGHT_REACH: f32 = 24.0;
const FLOOR_ACROSS: f32 = 16.0;
/// Each flame takes it in its own time, up to this late.
const DRAUGHT_LATE: f32 = 0.24;
/// What it does to a flame: a dip this long, a recovery this long from
/// this far in (as much light as the dip took), and a lean this long.
const DRAUGHT_DIP: f32 = 0.45;
const DRAUGHT_RECOVER: (f32, f32) = (0.3, 0.65);
const DRAUGHT_LEAN: f32 = 0.9;
/// The draught that leans a flame all the way (a candle's).
const LEANS_FULLY: f32 = 0.2;

/// How quickly the flame in your hand feels the wind of your movement,
/// how slowly it gets used to it (it dims by the difference, so it dims as
/// you set off, recovers as you walk on, and flares a little as you stop),
/// and how long it takes to settle once you stand still. Seconds.
const CARRY_QUICK: f32 = 0.07;
const CARRY_SLOW: f32 = 0.55;
const CARRY_SETTLE: f32 = 1.4;
/// A step at a walk's pace dims it this much at most, and leans its light
/// this far back from the way you go (world units).
pub const CARRY_DIM: f32 = 0.1;
pub const CARRY_LEAN: f32 = 0.035;
/// Its quick flicker at rest and stirred up by walking, against its
/// temperament's.
const STIR: (f32, f32) = (0.85, 1.25);
/// No wind of your own counts for more than this (in walking paces).
const WIND_MOST: f32 = 1.5;

/// A walk's pace and a turn's, as `view.rs` eases them: cells a second (a
/// step takes 0.16 s) and radians a second (a quarter turn, 0.13 s).
const WALK: f32 = 6.25;
const TURN: f32 = 12.0;
/// A turn at its pace is this much wind against a walk's (the flame swings
/// round you, held near), and anything faster than this many paces is no
/// walk at all: you were put somewhere else, and the flame feels nothing.
const TURN_WIND: f32 = 0.6;
const NO_WALK: f32 = 4.0;

/// A flame sways by itself this many times as fast as its flicker's
/// slowest layer turns.
const SWAYS: f32 = 0.6;

/// How far a colour's weaker channels follow its brightness, at a warmth
/// of 1 ([`tint`]), and between which levels.
const TINT_LEVELS: (f32, f32) = (0.5, 1.4);

impl Rare {
    /// How high the recovery stands: as much light as the dip took, spread
    /// over its own length.
    fn rebound(&self) -> f32 {
        self.depth * self.dip / self.recover
    }

    /// One event's whole length at its slowest, in seconds.
    fn length(&self) -> f32 {
        (RECOVER_FROM * self.dip + self.recover) * PACES.1
    }

    /// Half the slots of time hold an event, somewhere in them.
    fn slot(&self) -> f32 {
        self.every * 0.5
    }

    /// The event the light `seed` is in at `t`, if any: how far into it
    /// (seconds, at its own pace) and how deep it goes (of its depth).
    fn under_way(&self, seed: u32, t: f32) -> Option<(f32, f32)> {
        if self.every <= 0.0 {
            return None;
        }
        let slot = self.slot();
        // Each light's slots begin at its own moment.
        let x = t / slot + share(roll(seed ^ SALT_RARE, -1));
        let i = x.floor();
        let h = roll(seed ^ SALT_RARE, i as i32);
        if h & 1 == 0 {
            return None;
        }
        let (deep, pace, begin) = three(h);
        let pace = PACES.0 + (PACES.1 - PACES.0) * pace;
        let begin = begin * (slot - self.length()).max(0.0);
        let into = ((x - i) * slot - begin) / pace;
        (into > 0.0 && into < RECOVER_FROM * self.dip + self.recover)
            .then_some((into, SHALLOWEST + (1.0 - SHALLOWEST) * deep))
    }

    /// What it adds to the light `seed` at `t`.
    fn at(&self, seed: u32, t: f32) -> f32 {
        let Some((into, deep)) = self.under_way(seed, t) else {
            return 0.0;
        };
        let dip = pulse(into / self.dip, DIP_PEAK);
        let recover = pulse((into - RECOVER_FROM * self.dip) / self.recover, RECOVER_PEAK);
        deep * (self.rebound() * recover - self.depth * dip)
    }
}

impl Voice {
    #[cfg(test)]
    pub const ALL: [Voice; 8] = [
        Voice::Hand,
        Voice::Torch,
        Voice::Candles,
        Voice::Lantern,
        Voice::Brazier,
        Voice::Coals,
        Voice::Ghost,
        Voice::Crystal,
    ];

    /// How it burns. The fires swing about as far as the old flicker did
    /// (15% either way) between their events; lava, ghost lights and
    /// crystals as far as their old breaths (30%, 25% and 12%).
    pub const fn temperament(self) -> Temperament {
        match self {
            // Lively: the quickest of the big flames, a gutter now and
            // then, shallower than a wall torch's (it is the light you see
            // by).
            Voice::Hand => Temperament {
                manner: Manner::Fire,
                flicker: 0.09,
                rate: 2.7,
                swell: 0.04,
                breath: 0.19,
                rare: Rare {
                    every: 24.0,
                    depth: 0.2,
                    dip: 0.26,
                    recover: 0.6,
                },
                draught: 0.1,
                jitter: 0.012,
                hover: 0.0,
                warmth: 1.5,
                reach: 0.2,
            },
            // Steady: it flickers little and swells slowly, and every
            // quarter of a minute or so it gutters, a third of its light
            // gone for a moment, and catches again with a flare.
            Voice::Torch => Temperament {
                manner: Manner::Fire,
                flicker: 0.075,
                rate: 2.2,
                swell: 0.045,
                breath: 0.13,
                rare: Rare {
                    every: 13.0,
                    depth: 0.34,
                    dip: 0.32,
                    recover: 0.7,
                },
                draught: 0.14,
                jitter: 0.012,
                hover: 0.0,
                warmth: 1.5,
                reach: 0.25,
            },
            // Small and nervous: quick, with a flutter every few seconds,
            // and the hardest hit by a draught.
            Voice::Candles => Temperament {
                manner: Manner::Fire,
                flicker: 0.08,
                rate: 3.3,
                swell: 0.03,
                breath: 0.21,
                rare: Rare {
                    every: 5.5,
                    depth: 0.16,
                    dip: 0.22,
                    recover: 0.4,
                },
                draught: 0.2,
                jitter: 0.006,
                hover: 0.0,
                warmth: 1.3,
                reach: 0.2,
            },
            // Calm: sheltered by its cage, it barely flickers, breathes
            // slowly, sags once in a long while, and a draught hardly
            // touches it.
            Voice::Lantern => Temperament {
                manner: Manner::Fire,
                flicker: 0.045,
                rate: 1.6,
                swell: 0.045,
                breath: 0.11,
                rare: Rare {
                    every: 30.0,
                    depth: 0.1,
                    dip: 0.4,
                    recover: 0.8,
                },
                draught: 0.03,
                jitter: 0.006,
                hover: 0.0,
                warmth: 1.0,
                reach: 0.15,
            },
            // A big open fire: it rolls slowly and deeply, and surges as
            // its fuel shifts or a draught fans it.
            Voice::Brazier => Temperament {
                manner: Manner::Fire,
                flicker: 0.085,
                rate: 1.7,
                swell: 0.055,
                breath: 0.16,
                rare: Rare {
                    every: 7.0,
                    depth: -0.11,
                    dip: 0.25,
                    recover: 0.8,
                },
                draught: -0.06,
                jitter: 0.018,
                hover: 0.0,
                warmth: 1.5,
                reach: 0.2,
            },
            // A slow pulse, eight seconds to a beat as before, quicker up
            // than down; a bubble breaks now and then, and the air moving
            // over it makes it glow.
            Voice::Coals => Temperament {
                manner: Manner::Pulse,
                flicker: 0.04,
                rate: 0.7,
                swell: 0.2,
                breath: 0.12,
                rare: Rare {
                    every: 9.0,
                    depth: -0.07,
                    dip: 0.5,
                    recover: 1.2,
                },
                draught: -0.05,
                jitter: 0.0,
                hover: 0.0,
                warmth: 1.2,
                reach: 0.15,
            },
            // Uncanny: its breath lingers and hurries, a shiver runs
            // through it and is gone, now and then it all but winks out
            // and comes back slowly, and no draught moves it. It hovers.
            Voice::Ghost => Temperament {
                manner: Manner::Uncanny,
                flicker: 0.038,
                rate: 5.5,
                swell: 0.17,
                breath: 0.19,
                rare: Rare {
                    every: 17.0,
                    depth: 0.28,
                    dip: 0.5,
                    recover: 1.6,
                },
                draught: 0.0,
                jitter: 0.0,
                hover: 0.016,
                warmth: 0.0,
                reach: 0.2,
            },
            // A quiet glow: two slow breaths, a faint shimmer, and a glint
            // every ten seconds or so.
            Voice::Crystal => Temperament {
                manner: Manner::Fire,
                flicker: 0.02,
                rate: 0.8,
                swell: 0.085,
                breath: 0.17,
                rare: Rare {
                    every: 11.0,
                    depth: -0.07,
                    dip: 0.12,
                    recover: 0.5,
                },
                draught: 0.0,
                jitter: 0.0,
                hover: 0.0,
                warmth: 0.0,
                reach: 0.0,
            },
        }
    }
}

impl Temperament {
    /// The quick flicker of the light `seed` at `t`: within `flicker`
    /// either way.
    fn quick(&self, seed: u32, t: f32) -> f32 {
        if self.manner == Manner::Uncanny {
            // A shiver: a fast tremble that swells out of nothing and dies
            // away again, a few seconds in every dozen, at each light's
            // own pitch and in its own time.
            let (a, b, own) = three(roll(seed ^ SALT_QUICK, 0));
            let comes = (TAU * (SHIVER.0 * (1.0 + SHIVER.1 * (2.0 * b - 1.0)) * t + a))
                .sin()
                .max(0.0);
            let pitch = self.rate * (1.0 + SHIVER.1 * (2.0 * own - 1.0));
            return self.flicker * comes * comes * comes * (TAU * pitch * t).sin();
        }
        // Each light's knots fall at their own moments.
        let x = t * self.rate + share(roll(seed ^ SALT_QUICK, -1));
        let mut sum = 0.0;
        for (i, (part, faster)) in LAYERS.into_iter().enumerate() {
            let layer = seed ^ SALT_QUICK.wrapping_mul(i as u32 + 1);
            sum += part * noise(layer, x * faster + i as f32 * 7.3);
        }
        self.flicker * sum
    }

    /// The slow swell of the light `seed` at `t`: within `swell` either
    /// way, and about nothing over time. Each light breathes at its own
    /// pace, and its pace wanders, so no two keep in step for long, nor
    /// does one repeat itself.
    fn swell_at(&self, seed: u32, t: f32) -> f32 {
        let (a, b, own) = three(roll(seed ^ SALT_SWELL, -1));
        let pace = self.breath * (1.0 - OWN_PACE + 2.0 * OWN_PACE * own);
        let wanders = BREATH_WANDERS * noise(seed ^ SALT_SWELL, t * pace * BREATH_KNOTS + a);
        let first = TAU * (pace * t + a) + wanders;
        let second = TAU * (pace * SECOND_BREATH.1 * t + b) - wanders;
        let breath = match self.manner {
            Manner::Fire => first.sin(),
            // Quicker up than down: the breath and a little of its
            // octave, never more than 1 together.
            Manner::Pulse => (first.sin() + PULSE_OCTAVE * (2.0 * first).sin()) / PULSE_MOST,
            // It lingers and hurries: its pace itself breathes, more
            // slowly, and there is no second breath under it.
            Manner::Uncanny => {
                let lingers = UNCANNY.0 * (TAU * (pace * UNCANNY.1 * t + b)).sin();
                return self.swell * (first + lingers).sin();
            }
        };
        self.swell * ((1.0 - SECOND_BREATH.0) * breath + SECOND_BREATH.0 * second.sin())
    }

    /// How much of its planned reach a light keeps at `level`: all of it
    /// at its own brightness and above, less as it dims, so a guttering
    /// torch's pool draws in. Never more than planned: a light's reach is
    /// cut short of what it must not light (`rig::leak_range`).
    pub fn reach_at(&self, level: f32) -> f32 {
        1.0 - self.reach * (1.0 - level).clamp(0.0, 1.0)
    }

    /// How far a draught leans its flame, of all the way.
    fn leans(&self) -> f32 {
        (self.draught.abs() / LEANS_FULLY).min(1.0)
    }
}

/// One burning thing: its voice, which one it is, and where it stands
/// across the ground (a draught reaches it by that).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub voice: Voice,
    pub seed: u32,
    pub at: Vec2,
}

/// A flame at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Its quick flicker, and everything slower (its swell, its events and
    /// the draught): shares of its light, either side of nothing.
    pub quick: f32,
    pub slow: f32,
    /// How far a draught leans it across the ground (x and z), up to 1.
    pub lean: Vec2,
}

impl Sample {
    /// How bright it burns, around 1.
    pub fn level(&self) -> f32 {
        1.0 + self.quick + self.slow
    }
}

impl Source {
    /// The light of `voice` at `at`, told from every other by where it is
    /// and by `phase` (as the old flicker told its lights apart).
    pub fn new(voice: Voice, phase: f32, at: Vec3) -> Source {
        let a = mix64(((phase.to_bits() as u64) << 32) | at.x.to_bits() as u64);
        let b = mix64(((at.y.to_bits() as u64) << 32) | at.z.to_bits() as u64);
        Source {
            voice,
            seed: (mix64(a ^ b.rotate_left(17)) >> 32) as u32,
            at: at.xz(),
        }
    }

    /// The same source somewhere else (the torch in your hand goes where
    /// you go).
    pub fn moved_to(self, at: Vec2) -> Source {
        Source { at, ..self }
    }

    /// One of several flames that burn as this source (a candle of a
    /// cluster): its own seed.
    pub fn member(&self, at: Vec3) -> u32 {
        let h = mix64(((self.seed as u64) << 32) | at.x.to_bits() as u64);
        (mix64(h ^ (((at.y.to_bits() as u64) << 32) | at.z.to_bits() as u64)) >> 32) as u32
    }

    /// How it burns at `t` seconds of the flame's clock.
    pub fn sample(&self, t: f32) -> Sample {
        let m = self.voice.temperament();
        let (gust, lean) = draught(self.at, self.seed, t);
        let alone = self.alone(t);
        Sample {
            slow: alone.slow - m.draught * gust,
            lean: lean * m.leans(),
            ..alone
        }
    }

    /// How it burns at `t` by itself, whatever the air about it does: no
    /// draught reaches it.
    pub fn alone(&self, t: f32) -> Sample {
        let m = self.voice.temperament();
        Sample {
            quick: m.quick(self.seed, t),
            slow: m.swell_at(self.seed, t) + m.rare.at(self.seed, t),
            lean: Vec2::ZERO,
        }
    }

    /// The quick flicker alone of the flame `own` of this source's voice,
    /// at `t`: what one candle of a cluster does by itself, over what the
    /// cluster shares ([`Sample::slow`]).
    pub fn flutter(&self, own: u32, t: f32) -> f32 {
        self.voice.temperament().quick(own, t)
    }

    /// How far the flame `own` of this source's voice sways by itself at
    /// `t`, to one side (below zero) or the other, within 1: slowly, and
    /// never the same way twice.
    pub fn sway(&self, own: u32, t: f32) -> f32 {
        let x = t * self.voice.temperament().rate * SWAYS + share(roll(own ^ SALT_SWAY, -1));
        0.7 * noise(own ^ SALT_SWAY, x) + 0.3 * noise(own ^ SALT_SWAY.wrapping_mul(2), x * 2.3 + 3.1)
    }

    /// How far its light is from where it hangs, at `t`: a fire's wanders
    /// a hair, mostly up and down (so the shading round it shimmers, and
    /// the stone beside it is never burnt brighter than planned), a ghost
    /// light's hovers. World units.
    pub fn wander(&self, t: f32) -> Vec3 {
        let m = self.voice.temperament();
        let mut off = Vec3::ZERO;
        if m.jitter > 0.0 {
            let x = t * m.rate * 0.7 + share(roll(self.seed ^ SALT_WANDER, -1));
            let n = |k: u32, faster: f32| {
                noise(
                    self.seed ^ SALT_WANDER.wrapping_mul(k),
                    x * faster + k as f32 * 5.1,
                )
            };
            off += m.jitter * Vec3::new(0.6 * n(1, 1.0), n(2, 1.31), 0.6 * n(3, 0.83));
        }
        if m.hover > 0.0 {
            off += m.hover * self.hover_at(t);
        }
        off
    }

    /// How far its whole body (its flame and its glow with its light) is
    /// from where it hangs, at `t`: nothing, but for what hovers.
    pub fn hover(&self, t: f32) -> Vec3 {
        let m = self.voice.temperament();
        if m.hover > 0.0 {
            m.hover * self.hover_at(t)
        } else {
            Vec3::ZERO
        }
    }

    /// A slow bob, and a slower drift from side to side, within 1.
    fn hover_at(&self, t: f32) -> Vec3 {
        let (a, b, _) = three(roll(self.seed ^ SALT_WANDER, -2));
        Vec3::new(
            0.3 * (TAU * (0.13 * t + a)).sin(),
            (TAU * (0.21 * t + b)).sin(),
            0.0,
        )
    }
}

/// The draught at `t`, at the place `at` (across the ground), for the
/// light `seed`: how much of a dip it is in (1 at its deepest, below zero
/// as it recovers; as much after as before, so it takes no light over
/// time), and which way it leans a flame, how far (up to 1).
///
/// A draught is a front that crosses the floor along one of the four ways
/// its corridors run: lights down a corridor take it one after another,
/// the further the later, each a moment early or late.
pub fn draught(at: Vec2, seed: u32, t: f32) -> (f32, Vec2) {
    const NONE: (f32, Vec2) = (0.0, Vec2::ZERO);
    let slot = (t / DRAUGHT_SLOT).floor();
    let h = roll(SALT_DRAUGHT, slot as i32);
    let (chance, speed, strength) = three(h);
    if chance >= DRAUGHT_CHANCE {
        return NONE;
    }
    let (way, begin, _) = three(mix64(h));
    let dir = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y][(way * 4.0) as usize & 3];
    let speed = DRAUGHT_SPEED.0 + (DRAUGHT_SPEED.1 - DRAUGHT_SPEED.0) * speed;
    // How far the front has come when it reaches the light: it sets out a
    // cell outside the floor's edge.
    let along = at.dot(dir);
    let run = along
        + if dir.x + dir.y > 0.0 {
            1.0
        } else {
            FLOOR_ACROSS + 1.0
        };
    if !(0.0..=DRAUGHT_REACH).contains(&run) {
        return NONE;
    }
    // It sets out early enough to be through before the slot is over.
    let through = DRAUGHT_REACH / DRAUGHT_SPEED.0 + DRAUGHT_LATE + DRAUGHT_LENGTH;
    let begin = begin * (DRAUGHT_SLOT - through);
    let late = DRAUGHT_LATE * share(roll(seed ^ SALT_DRAUGHT, 0));
    let into = t - slot * DRAUGHT_SLOT - begin - run / speed - late;
    if into <= 0.0 || into >= DRAUGHT_LENGTH {
        return NONE;
    }
    let strength = DRAUGHT_WEAKEST + (1.0 - DRAUGHT_WEAKEST) * strength;
    let (from, recover) = DRAUGHT_RECOVER;
    let dip = pulse(into / DRAUGHT_DIP, 0.35) - DRAUGHT_REBOUND * pulse((into - from) / recover, 0.3);
    (
        strength * dip,
        dir * (strength * pulse(into / DRAUGHT_LEAN, 0.22)),
    )
}

/// How high the draught's recovery stands against its dip (as much light
/// as the dip took), and how long it is felt in all.
const DRAUGHT_REBOUND: f32 = DRAUGHT_DIP / DRAUGHT_RECOVER.1;
const DRAUGHT_LENGTH: f32 = DRAUGHT_RECOVER.0 + DRAUGHT_RECOVER.1;

/// The colour a fire of `base` burns at `level` (around 1): dimmer, it
/// burns deeper in its own hue (a warm flame redder, a cold one bluer);
/// flaring, paler (a warm flame yellower). Its weaker channels follow its
/// brightness, `warmth` times as far, and it is kept as bright as `base`:
/// how bright it burns is its level's to say, not its colour's.
pub fn tint(base: LinearRgba, warmth: f32, level: f32) -> LinearRgba {
    let top = base.red.max(base.green).max(base.blue);
    let w = warmth * (level.clamp(TINT_LEVELS.0, TINT_LEVELS.1) - 1.0);
    if w == 0.0 || top <= 0.0 {
        return base;
    }
    let turn = |c: f32| c * (1.0 + w * (1.0 - c / top));
    let (r, g, b) = (turn(base.red), turn(base.green), turn(base.blue));
    let keep = base.luminance() / LinearRgba::rgb(r, g, b).luminance().max(1e-6);
    LinearRgba::new(r * keep, g * keep, b * keep, base.alpha)
}

/// The wind on the flame in your hand over a frame of `dt` seconds in which
/// your eye moved `moved` across the ground (x and z, in cells) and turned
/// `turned` (radians, to your left above zero), to look along `yaw`: the
/// way the flame went, x to your right and y behind you, in walking paces
/// ([`Carried::carry`]). A walk forward is (0, -1); a turn to the left
/// swings it left.
pub fn wind(moved: Vec2, turned: f32, yaw: f32, dt: f32) -> Vec2 {
    if dt <= 0.0 {
        return Vec2::ZERO;
    }
    let (sin, cos) = yaw.sin_cos();
    let walked = moved / (dt * WALK);
    // The short way round.
    let turned = ((turned + PI).rem_euclid(TAU) - PI) / (dt * TURN);
    if walked.length() > NO_WALK || turned.abs() > NO_WALK {
        return Vec2::ZERO;
    }
    Vec2::new(
        walked.dot(Vec2::new(cos, -sin)) - TURN_WIND * turned,
        walked.dot(Vec2::new(sin, cos)),
    )
}

/// How the flame in your hand has been carried: the one thing here that
/// remembers. It feels the wind of your own movement quickly and gets
/// used to it slowly, and burns by the difference: as you step or turn it
/// leans back from the way you go and dims a touch, recovers while you
/// walk on, and flares a little as you stop; standing still it settles,
/// and flickers less. A dip and the flare after it are as much light, so
/// carrying it costs none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Carried {
    /// The wind on the flame (x to your right, y behind you, in walking
    /// paces), followed quickly and slowly...
    quick: Vec2,
    slow: Vec2,
    /// ...how hard it blows, likewise...
    blows_quick: f32,
    blows_slow: f32,
    /// ...and how stirred up the flame is (0 at rest, 1 walking).
    stirred: f32,
}

impl Carried {
    /// A frame of `dt` seconds with this `wind` on the flame: the way you
    /// move (x to your right, y behind you), in walking paces.
    pub fn carry(&mut self, wind: Vec2, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let wind = wind.clamp_length_max(WIND_MOST);
        // Exact for any frame time: a long frame never overshoots.
        let toward = |secs: f32| 1.0 - (-dt / secs).exp();
        let (quick, slow, settle) = (
            toward(CARRY_QUICK),
            toward(CARRY_SLOW),
            toward(CARRY_SETTLE),
        );
        let blows = wind.length().min(1.0);
        self.quick += (wind - self.quick) * quick;
        self.slow += (wind - self.slow) * slow;
        self.blows_quick += (blows - self.blows_quick) * quick;
        self.blows_slow += (blows - self.blows_slow) * slow;
        self.stirred += (blows - self.stirred) * settle;
    }

    /// What your movement adds to its light: below nothing as you set
    /// off, above as you stop, within [`CARRY_DIM`] either way.
    pub fn dim(&self) -> f32 {
        -CARRY_DIM * (self.blows_quick - self.blows_slow)
    }

    /// How far its light leans (x to your right, y behind you), in world
    /// units: back from the way you go, within [`CARRY_LEAN`].
    pub fn lean(&self) -> Vec2 {
        ((self.slow - self.quick) * CARRY_LEAN).clamp_length_max(CARRY_LEAN)
    }

    /// How hard its quick flicker goes, against its temperament's: less
    /// at rest, more stirred up by walking.
    pub fn stir(&self) -> f32 {
        STIR.0 + (STIR.1 - STIR.0) * self.stirred
    }

    /// The level of the flame in your hand, carried so: `sample` is its
    /// own burning ([`Voice::Hand`]).
    pub fn level(&self, sample: &Sample) -> f32 {
        1.0 + self.stir() * sample.quick + sample.slow + self.dim()
    }
}

/// How the flames are asked to burn, by the environment (read once).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The living flame; `ZRPG_FLAME=0` burns the old flicker instead
    /// (three sines, the same everywhere, and the old breaths), exactly as
    /// it was, for a picture of before.
    pub living: bool,
    /// `ZRPG_FLAME_AT=SECONDS` holds the flame's clock at that moment:
    /// every flame stands as it would then, whenever the picture is taken
    /// (and the flame in your hand takes no wind). A capture run again
    /// with another moment shows the same view at another phase.
    pub pin: Option<f32>,
    /// `ZRPG_FLAME_SHIFT=SECONDS` runs the flame's clock that far ahead
    /// (or, below zero, behind).
    pub shift: f32,
}

impl Settings {
    /// The living flame on the game's own clock.
    pub const LIVING: Settings = Settings {
        living: true,
        pin: None,
        shift: 0.0,
    };

    /// The old flicker on the game's own clock.
    #[cfg(test)]
    pub const OLD: Settings = Settings {
        living: false,
        ..Settings::LIVING
    };

    /// As the environment asks (`ZRPG_FLAME`, `ZRPG_FLAME_AT`,
    /// `ZRPG_FLAME_SHIFT`), read the first time it is wanted.
    pub fn from_env() -> Settings {
        static READ: OnceLock<Settings> = OnceLock::new();
        *READ.get_or_init(|| {
            let var = |name: &str| std::env::var(name).ok();
            Settings::read(
                var("ZRPG_FLAME").as_deref(),
                var("ZRPG_FLAME_AT").as_deref(),
                var("ZRPG_FLAME_SHIFT").as_deref(),
            )
        })
    }

    /// The settings these three variables ask for (`None`: not set). A
    /// moment or a shift that is no number is passed over.
    pub fn read(flame: Option<&str>, at: Option<&str>, shift: Option<&str>) -> Settings {
        let seconds = |v: Option<&str>| {
            v.and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|s| s.is_finite())
        };
        Settings {
            living: flame != Some("0"),
            pin: seconds(at).filter(|&s| s >= 0.0),
            shift: seconds(shift).unwrap_or(0.0),
        }
    }

    /// The flame's clock when the game's stands at `elapsed` seconds.
    pub fn clock(&self, elapsed: f32) -> f32 {
        match self.pin {
            Some(at) => at,
            None if self.shift == 0.0 => elapsed,
            None => elapsed + self.shift,
        }
    }
}

const SALT_QUICK: u32 = 0x9E37_79B9;
const SALT_SWELL: u32 = 0x85EB_CA6B;
const SALT_RARE: u32 = 0xC2B2_AE35;
const SALT_WANDER: u32 = 0x27D4_EB2F;
const SALT_DRAUGHT: u32 = 0x1656_67B1;
const SALT_SWAY: u32 = 0x7F4A_7C15;

/// A roll for the `i`th knot of the stream `seed`.
fn roll(seed: u32, i: i32) -> u64 {
    mix64(((seed as u64) << 32) | i as u32 as u64)
}

/// A roll as a share, 0 to 1 (never 1).
fn share(h: u64) -> f32 {
    (h >> 40) as f32 * (1.0 / 16_777_216.0)
}

/// Three shares from one roll.
fn three(h: u64) -> (f32, f32, f32) {
    let part = |shift: u32| ((h >> shift) & 0xF_FFFF) as f32 * (1.0 / 1_048_576.0);
    (part(44), part(24), part(4))
}

/// Smooth noise along `x`, between -1 and 1: a roll at every whole `x`,
/// eased from each to the next, so it never jumps and never turns a
/// corner.
fn noise(seed: u32, x: f32) -> f32 {
    let i = x.floor();
    let knot = |i: i32| share(roll(seed, i)) * 2.0 - 1.0;
    let (a, b) = (knot(i as i32), knot(i as i32 + 1));
    a + (b - a) * ease(x - i)
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// A bump over 0 to 1: nothing at either end and outside, whole at `peak`,
/// eased up to it and down from it. Its area is a half, wherever its peak.
fn pulse(x: f32, peak: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        0.0
    } else if x < peak {
        ease(x / peak)
    } else {
        1.0 - ease((x - peak) / (1.0 - peak))
    }
}

#[cfg(test)]
impl Temperament {
    /// The least and the most it ever burns (around 1), whatever falls
    /// together: its flicker and its swell at their ends, an event at its
    /// deepest and a draught at its hardest.
    pub fn bounds(&self) -> (f32, f32) {
        let rebound = self.rare.rebound();
        let (dip, flare) = (
            self.rare.depth.max(-rebound).max(0.0),
            rebound.max(-self.rare.depth).max(0.0),
        );
        let (gust_dip, gust_flare) = if self.draught >= 0.0 {
            (self.draught, self.draught * DRAUGHT_REBOUND)
        } else {
            (-self.draught * DRAUGHT_REBOUND, -self.draught)
        };
        (
            1.0 - self.flicker - self.swell - dip - gust_dip,
            1.0 + self.flicker + self.swell + flare + gust_flare,
        )
    }

    /// The fastest its flicker and its swell ever change between them, and
    /// the fastest an event and a draught do, as shares of its light a
    /// second.
    pub fn slew(&self) -> (f32, f32) {
        // Noise climbs from -1 to 1 between two knots at most, eased (a
        // slope of 1.5 at its steepest); a pulse climbs 1, eased.
        let quick = match self.manner {
            Manner::Uncanny => {
                self.flicker * TAU * (1.0 + SHIVER.1) * (self.rate + 3.0 * SHIVER.0)
            }
            _ => {
                let layers: f32 = LAYERS.iter().map(|(part, faster)| part * faster).sum();
                self.flicker * self.rate * 3.0 * layers
            }
        };
        let wanders = BREATH_WANDERS * BREATH_KNOTS * 3.0;
        let (first, second) = (TAU + wanders, TAU * SECOND_BREATH.1 + wanders);
        let shape = match self.manner {
            Manner::Fire => (1.0 - SECOND_BREATH.0) * first + SECOND_BREATH.0 * second,
            Manner::Pulse => {
                (1.0 - SECOND_BREATH.0) * first * (1.0 + 2.0 * PULSE_OCTAVE) / PULSE_MOST
                    + SECOND_BREATH.0 * second
            }
            Manner::Uncanny => first + UNCANNY.0 * TAU * UNCANNY.1,
        };
        let swell = self.swell * self.breath * (1.0 + OWN_PACE) * shape;
        let r = &self.rare;
        let rare = if r.every > 0.0 {
            let fall = r.depth.abs() * 1.5 / (DIP_PEAK * r.dip * PACES.0);
            // The dip going and the recovery coming on, together.
            let rise = r.depth.abs() * 1.5 / ((1.0 - DIP_PEAK) * r.dip * PACES.0)
                + r.rebound().abs() * 1.5 / (RECOVER_PEAK * r.recover * PACES.0);
            fall.max(rise)
        } else {
            0.0
        };
        let fall = 1.5 / (0.35 * DRAUGHT_DIP);
        let rise = 1.5 / (0.65 * DRAUGHT_DIP) + DRAUGHT_REBOUND * 1.5 / (0.3 * DRAUGHT_RECOVER.1);
        (quick + swell, rare + self.draught.abs() * fall.max(rise))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few lights of `voice`, told apart as a floor's fixtures are.
    fn lights(voice: Voice) -> [Source; 4] {
        core::array::from_fn(|i| {
            let i = i as f32;
            Source::new(
                voice,
                i * 2.3,
                Vec3::new(2.5 + 3.0 * i, 0.6, 4.5 + i),
            )
        })
    }

    /// The flame in your hand, as `lighting.rs` seeds it.
    fn hand() -> Source {
        Source::new(Voice::Hand, 0.0, Vec3::ZERO)
    }

    #[test]
    fn every_voice_keeps_within_its_bounds_and_none_ever_goes_dark() {
        for voice in Voice::ALL {
            let m = voice.temperament();
            let (least, most) = m.bounds();
            // Never fully dark, nor anywhere near it, and never a blaze:
            // at the very worst (a gutter in a draught at the bottom of a
            // swell) a flame keeps four tenths of its light, and its
            // highest flare stays within a third over.
            assert!(least >= 0.4 - 1e-6, "{voice:?} sinks to {least}");
            assert!(most <= 1.4 + 1e-6, "{voice:?} flares to {most}");
            // Between its events a fire swings no further than the old
            // flicker did (15% either way); lava, a ghost light and a
            // crystal no further than their old breaths.
            let was = match voice {
                Voice::Coals => 0.3,
                Voice::Ghost => 0.25,
                Voice::Crystal => 0.12,
                _ => 0.15,
            };
            assert!(m.flicker + m.swell <= was + 1e-6, "{voice:?}");
            for light in lights(voice) {
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for i in 0..(600 * 60) {
                    let s = light.sample(i as f32 / 60.0);
                    let level = s.level();
                    assert!(s.quick.abs() <= m.flicker + 1e-5 && s.lean.length() <= 1.0 + 1e-5);
                    (lo, hi) = (lo.min(level), hi.max(level));
                }
                assert!(
                    lo >= least - 1e-4 && hi <= most + 1e-4,
                    "{voice:?}: {lo} to {hi}, not within {least} to {most}"
                );
                // And it is alive: it uses a good part of its swing.
                assert!(hi - lo > 0.6 * (m.flicker + m.swell), "{voice:?}: {lo} to {hi}");
            }
        }
    }

    #[test]
    fn every_light_burns_as_bright_as_planned_over_time() {
        // Twenty minutes of each: the mean of its level is 1 to within
        // three parts in a thousand, so a place is as bright as it was
        // tuned, and neither its events nor a draught add or take any.
        for voice in Voice::ALL {
            for light in lights(voice) {
                let n = 20 * 60 * 60;
                let sum: f64 = (0..n)
                    .map(|i| light.sample(i as f32 / 60.0).level() as f64)
                    .sum();
                let mean = sum / n as f64;
                assert!((mean - 1.0).abs() < 0.003, "{voice:?}: a mean of {mean}");
                // Its reach only ever draws in (it may never pass what was
                // planned), so over time it is a hair short of it: never
                // by more than a part and a half in a hundred.
                let m = voice.temperament();
                let reach: f64 = (0..n)
                    .map(|i| m.reach_at(light.sample(i as f32 / 60.0).level()) as f64)
                    .sum();
                let reach = reach / n as f64;
                assert!((0.985..=1.0).contains(&reach), "{voice:?}: reaches {reach}");
            }
        }
    }

    #[test]
    fn an_event_and_a_draught_give_back_what_they_take() {
        // Each event alone, summed finely over an hour: nothing left.
        for voice in Voice::ALL {
            let rare = voice.temperament().rare;
            assert!(rare.every == 0.0 || rare.slot() > rare.length(), "{voice:?}");
            for light in lights(voice) {
                let n = 3600 * 200;
                let sum: f64 = (0..n)
                    .map(|i| rare.at(light.seed, i as f32 / 200.0) as f64)
                    .sum();
                assert!((sum / n as f64).abs() < 2e-4, "{voice:?}: {}", sum / n as f64);
            }
        }
        // And every draught, over its own slot of time.
        let at = Vec2::new(6.5, 3.5);
        let mut felt = 0;
        for slot in 0..200 {
            let n = (DRAUGHT_SLOT * 200.0) as usize;
            let (mut sum, mut deepest) = (0.0f64, 0.0f32);
            for i in 0..n {
                let (gust, lean) = draught(at, 7, slot as f32 * DRAUGHT_SLOT + i as f32 / 200.0);
                sum += gust as f64;
                deepest = deepest.max(gust);
                assert!((-DRAUGHT_REBOUND - 1e-5..=1.0 + 1e-5).contains(&gust));
                assert!(lean.length() <= 1.0 + 1e-5);
            }
            assert!((sum / 200.0).abs() < 2e-3, "slot {slot}: {}", sum / 200.0);
            felt += usize::from(deepest > 0.0);
            assert!(deepest == 0.0 || deepest >= DRAUGHT_WEAKEST - 0.01, "{deepest}");
        }
        // About six slots in ten hold one.
        assert!((100..=140).contains(&felt), "{felt} draughts in 200 slots");
    }

    #[test]
    fn a_flames_colour_keeps_its_mean_and_follows_its_brightness() {
        let torch = Color::srgb(1.0, 0.84, 0.64).to_linear();
        let cold = Color::srgb(0.55, 0.85, 1.0).to_linear();
        // Dimmer burns deeper, a flare paler, and neither is brighter or
        // darker for it: its level alone says how bright.
        for base in [torch, cold] {
            let (dim, flare) = (tint(base, 1.5, 0.66), tint(base, 1.5, 1.15));
            for c in [dim, flare] {
                assert!((c.luminance() - base.luminance()).abs() < 1e-5);
            }
            assert_eq!(tint(base, 1.5, 1.0), base);
            assert_eq!(tint(base, 0.0, 0.7), base, "no warmth, no change");
        }
        let ratio = |c: LinearRgba, warm: bool| {
            if warm {
                c.blue / c.red
            } else {
                c.red / c.blue
            }
        };
        for (base, warm) in [(torch, true), (cold, false)] {
            let (dim, flare) = (tint(base, 1.5, 0.66), tint(base, 1.5, 1.15));
            assert!(ratio(dim, warm) < ratio(base, warm) * 0.85, "deeper when dim");
            assert!(ratio(flare, warm) > ratio(base, warm) * 1.03, "paler in a flare");
            // A warm flame goes redder and then yellower: green follows.
            if warm {
                assert!(dim.green / dim.red < base.green / base.red);
                assert!(flare.green / flare.red > base.green / base.red);
            }
        }
        // White light has no hue to deepen.
        assert_eq!(tint(LinearRgba::WHITE, 1.5, 0.6), LinearRgba::WHITE);
        // Over twenty minutes the light a flame gives, colour by colour
        // (its level times its colour), is its planned colour's to within
        // one part in a hundred. (Not to the last digit: a flame is paler
        // while it is brighter, so the paler moments weigh a hair more;
        // lava, which swings the furthest, comes to half a part.)
        for voice in Voice::ALL {
            let m = voice.temperament();
            for light in lights(voice) {
                let n = 20 * 60 * 30;
                let mut sum = [0.0f64; 3];
                for i in 0..n {
                    let level = light.sample(i as f32 / 30.0).level();
                    let c = tint(torch, m.warmth, level);
                    for (s, c) in sum.iter_mut().zip([c.red, c.green, c.blue]) {
                        *s += (level * c) as f64;
                    }
                }
                for (s, base) in sum.iter().zip([torch.red, torch.green, torch.blue]) {
                    let mean = s / n as f64 / base as f64;
                    assert!((mean - 1.0).abs() < 0.01, "{voice:?}: {mean}");
                }
            }
        }
    }

    /// The most a light's level may change in a frame at 60 frames a
    /// second, at the very worst (a gutter's fall in a draught); at 30 a
    /// second, twice that. Between events, a quarter of it.
    const STEP: f32 = 0.13;
    const QUIET_STEP: f32 = 0.035;

    #[test]
    fn no_light_jumps_from_one_frame_to_the_next() {
        for voice in Voice::ALL {
            let m = voice.temperament();
            let (quiet, events) = m.slew();
            // The design's own ceilings: never a strobe. (The old flicker
            // moved 0.031 a frame at its fastest.)
            assert!(quiet / 60.0 <= QUIET_STEP, "{voice:?}: {}", quiet / 60.0);
            assert!((quiet + events) / 60.0 <= STEP, "{voice:?}: {}", (quiet + events) / 60.0);
            for fps in [60.0, 30.0] {
                let dt = 1.0 / fps;
                for light in lights(voice) {
                    let (mut most, mut most_quiet, mut far) = (0.0f32, 0.0f32, 0.0f32);
                    let mut was = light.sample(0.0);
                    let mut was_at = light.wander(0.0);
                    for i in 1..(300.0 * fps) as usize {
                        let t = i as f32 * dt;
                        let (now, at) = (light.sample(t), light.wander(t));
                        most = most.max((now.level() - was.level()).abs());
                        let swell = |s: &Sample| {
                            s.quick + m.swell_at(light.seed, t - if s == &was { dt } else { 0.0 })
                        };
                        most_quiet = most_quiet.max((swell(&now) - swell(&was)).abs());
                        far = far.max(at.distance(was_at));
                        (was, was_at) = (now, at);
                    }
                    let allowed = (quiet + events) * dt * 1.01 + 1e-4;
                    assert!(most <= allowed, "{voice:?} at {fps}: {most} > {allowed}");
                    assert!(most <= STEP * 60.0 / fps, "{voice:?} at {fps}: {most}");
                    assert!(
                        most_quiet <= quiet * dt * 1.01 + 1e-4,
                        "{voice:?} at {fps}: {most_quiet}"
                    );
                    // Its light wanders smoothly: never a 250th of a cell
                    // in a frame.
                    assert!(far < 0.004, "{voice:?} at {fps}: {far}");
                }
            }
        }
    }

    #[test]
    fn a_lights_wander_keeps_within_its_reach() {
        for voice in Voice::ALL {
            let m = voice.temperament();
            // A hair: a fiftieth of a cell at the most, mostly up and down
            // (a pixel of the picture is about a hundredth of a cell on a
            // wall a cell away).
            assert!(m.jitter <= 0.02 && m.hover <= 0.02, "{voice:?}");
            for light in lights(voice) {
                let mut seen = Vec3::ZERO;
                for i in 0..(300 * 30) {
                    let t = i as f32 / 30.0;
                    let off = light.wander(t);
                    assert!(off.xz().length() <= 0.6 * 1.415 * m.jitter + 0.3 * m.hover + 1e-6);
                    assert!(off.y.abs() <= m.jitter + m.hover + 1e-6);
                    assert!(off.distance(light.hover(t)) <= 1.32 * m.jitter + 1e-6);
                    seen = seen.max(off.abs());
                }
                // What wanders, wanders; what does not, holds still.
                if m.jitter + m.hover > 0.0 {
                    assert!(seen.y > 0.5 * (m.jitter + m.hover), "{voice:?}: {seen}");
                } else {
                    assert_eq!(seen, Vec3::ZERO, "{voice:?}");
                }
            }
        }
    }

    /// How far two runs of numbers move together: 1 in step, 0 not at all.
    fn correlation(a: &[f32], b: &[f32]) -> f64 {
        let n = a.len() as f64;
        let mean = |v: &[f32]| v.iter().map(|&x| x as f64).sum::<f64>() / n;
        let (ma, mb) = (mean(a), mean(b));
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for (&x, &y) in a.iter().zip(b) {
            let (x, y) = (x as f64 - ma, y as f64 - mb);
            ab += x * y;
            aa += x * x;
            bb += y * y;
        }
        ab / (aa * bb).sqrt().max(1e-12)
    }

    #[test]
    fn no_two_lights_dance_in_step() {
        // Forty minutes of each pair of four lights of a voice: their
        // quick flickers have nothing to do with each other, and their
        // whole levels (the slow breaths too, each at its own wandering
        // pace) next to nothing.
        for voice in Voice::ALL {
            let runs: Vec<(Vec<f32>, Vec<f32>)> = lights(voice)
                .iter()
                .map(|light| {
                    (0..40 * 60 * 10)
                        .map(|i| {
                            let s = light.sample(i as f32 / 10.0);
                            (s.quick, s.level())
                        })
                        .unzip()
                })
                .collect();
            for i in 0..runs.len() {
                for j in i + 1..runs.len() {
                    let quick = correlation(&runs[i].0, &runs[j].0);
                    let level = correlation(&runs[i].1, &runs[j].1);
                    assert!(quick.abs() < 0.06, "{voice:?} {i} and {j}: quick {quick}");
                    assert!(level.abs() < 0.2, "{voice:?} {i} and {j}: level {level}");
                }
            }
            // And a light is not in step with itself a moment later: its
            // flicker is no metronome. (A ghost light's shiver is a
            // tremble at one pitch, by design; it comes and goes.)
            if voice != Voice::Ghost {
                // (Two knots of its slowest layer on, and further: nearer
                // than that it is still the same turn of the flame.)
                let quick = &runs[0].0;
                for knots in [2.0, 3.5, 7.0, 15.0] {
                    let lag = (knots / voice.temperament().rate * 10.0).round() as usize;
                    let r = correlation(&quick[lag..], &quick[..quick.len() - lag]);
                    assert!(r.abs() < 0.25, "{voice:?}: itself {lag} later, {r}");
                }
            }
        }
    }

    #[test]
    fn events_come_as_often_as_designed() {
        for voice in Voice::ALL {
            let m = voice.temperament();
            let rare = m.rare;
            assert!(rare.every > 0.0, "{voice:?} has its events");
            // Counted over 64 lights for a hundred events' time each:
            // within a twentieth of one every `every` seconds.
            let secs = rare.every * 100.0;
            let (mut events, mut gaps) = (0usize, Vec::new());
            for seed in 0..64u32 {
                let seed = (mix64(seed as u64) >> 32) as u32;
                // An event already under way as the count begins is not
                // seen whole.
                let (mut on, mut last) = (rare.under_way(seed, 0.0).is_some(), None);
                let mut whole = !on;
                let mut deepest = 0.0f32;
                for i in 0..(secs * 200.0) as usize {
                    let t = i as f32 / 200.0;
                    let now = rare.under_way(seed, t).is_some();
                    if now && !on {
                        events += 1;
                        if let Some(last) = last {
                            gaps.push(t - last);
                        }
                        last = Some(t);
                    }
                    if now {
                        deepest = deepest.max(-rare.at(seed, t) * rare.depth.signum());
                    } else if on {
                        // Each went as deep as designed: at least
                        // `SHALLOWEST` of its depth (a surge, as high).
                        let depth = rare.depth.abs();
                        assert!(
                            !whole || deepest >= SHALLOWEST * depth * 0.97 && deepest <= depth + 1e-5,
                            "{voice:?}: {deepest} of {depth}"
                        );
                        (deepest, whole) = (0.0, true);
                    }
                    on = now;
                }
            }
            let want = 64.0 * 100.0;
            assert!(
                (events as f32 - want).abs() < want * 0.05,
                "{voice:?}: {events} events, {want} designed"
            );
            // No metronome: the waits between them vary widely.
            let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
            let spread = (gaps.iter().map(|g| (g - mean).powi(2)).sum::<f32>()
                / gaps.len() as f32)
                .sqrt();
            assert!((mean - rare.every).abs() < rare.every * 0.06, "{voice:?}: {mean}");
            assert!(spread > 0.5 * rare.every, "{voice:?}: waits spread {spread}");
        }
        // A wall torch's gutter is the designed one: a third of its light
        // gone within a tenth of a second or so, and a flare as it
        // catches.
        let torch = Voice::Torch.temperament().rare;
        assert_eq!((torch.every, torch.depth), (13.0, 0.34));
        assert!((0.1..=0.15).contains(&(DIP_PEAK * torch.dip)));
        assert!((0.1..=0.2).contains(&torch.rebound()), "{}", torch.rebound());
    }

    #[test]
    fn a_draught_touches_the_lights_down_its_line_one_after_another() {
        // Three torches down a corridor along x, three cells apart. In
        // every slot with a draught along it they take it in order (down
        // the corridor or up it, as the draught runs), each as much later
        // as the front needs to get from one to the next, give or take
        // how late each takes it.
        let torches: Vec<Source> = [2.5, 5.5, 8.5]
            .into_iter()
            .map(|x| Source::new(Voice::Torch, x, Vec3::new(x, 0.6, 4.5)))
            .collect();
        let (mut along, mut across) = (0, 0);
        for slot in 0..400 {
            let from = slot as f32 * DRAUGHT_SLOT;
            // When each is in its dip deepest, if it is touched.
            let deepest: Vec<Option<f32>> = torches
                .iter()
                .map(|torch| {
                    let (mut when, mut most) = (None, 0.0f32);
                    for i in 0..(DRAUGHT_SLOT * 100.0) as usize {
                        let t = from + i as f32 / 100.0;
                        let (gust, lean) = draught(torch.at, torch.seed, t);
                        if gust > most {
                            (when, most) = (Some(t), gust);
                        }
                        // A flame leans the way the draught runs.
                        assert!(lean.x == 0.0 || lean.y == 0.0);
                    }
                    when
                })
                .collect();
            let Some(first) = deepest[0] else {
                assert!(deepest.iter().all(Option::is_none), "it touches all or none");
                continue;
            };
            let (second, third) = (deepest[1].unwrap(), deepest[2].unwrap());
            let (step_a, step_b) = (second - first, third - second);
            if step_a.abs() < DRAUGHT_LATE + 0.02 && step_b.abs() < DRAUGHT_LATE + 0.02 {
                // Across the corridor: it reaches them together.
                across += 1;
                continue;
            }
            along += 1;
            assert!(step_a * step_b > 0.0, "slot {slot}: {first} {second} {third}");
            for step in [step_a.abs(), step_b.abs()] {
                let (slow, fast) = (3.0 / DRAUGHT_SPEED.0, 3.0 / DRAUGHT_SPEED.1);
                assert!(
                    (fast - DRAUGHT_LATE - 0.02..=slow + DRAUGHT_LATE + 0.02).contains(&step),
                    "slot {slot}: {step}"
                );
            }
        }
        assert!(along > 60 && across > 60, "{along} along, {across} across");
        // Whatever the air does, a flame burns on by itself the same: a
        // draught only adds to it, and what takes none burns alone.
        let (mut touched, torch) = (0, torches[1]);
        for i in 0..(1200 * 30) {
            let t = i as f32 / 30.0;
            let (with, alone) = (torch.sample(t), torch.alone(t));
            let (gust, _) = draught(torch.at, torch.seed, t);
            assert_eq!(with.quick, alone.quick);
            assert_eq!(alone.lean, Vec2::ZERO);
            if gust == 0.0 {
                assert_eq!(with.slow, alone.slow);
            } else {
                touched += 1;
                let dip = Voice::Torch.temperament().draught * gust;
                assert!((with.slow - (alone.slow - dip)).abs() < 1e-6);
            }
            let ghost = Source { voice: Voice::Ghost, ..torch };
            assert_eq!(ghost.sample(t), ghost.alone(t));
        }
        assert!(touched > 300, "{touched}");
        // What it does to each voice: candles hardest, a lantern hardly, a
        // ghost light and a crystal not at all, and coals glow.
        let dips = |v: Voice| v.temperament().draught;
        assert!(dips(Voice::Candles) > dips(Voice::Torch) && dips(Voice::Torch) > dips(Voice::Hand));
        assert!(dips(Voice::Lantern) < 0.05 && dips(Voice::Lantern) > 0.0);
        assert!(dips(Voice::Coals) < 0.0 && dips(Voice::Brazier) < 0.0);
        assert_eq!((dips(Voice::Ghost), dips(Voice::Crystal)), (0.0, 0.0));
    }

    #[test]
    fn each_voice_has_its_own_temperament() {
        // How restless each is: how often its level turns in a second, how
        // far it moves in a second, and how far it strays from 1.
        let restless = |voice: Voice| {
            let light = lights(voice)[1];
            let n = 600 * 60;
            let (mut turns, mut moved, mut strayed) = (0usize, 0.0f64, 0.0f64);
            let mut was = light.sample(0.0).level();
            let mut rising = true;
            for i in 1..n {
                let now = light.sample(i as f32 / 60.0).level();
                if now != was && (now > was) != rising {
                    rising = now > was;
                    turns += 1;
                }
                moved += (now - was).abs() as f64;
                strayed += ((now - 1.0) as f64).powi(2);
                was = now;
            }
            (turns as f64 / 600.0, moved / 600.0, (strayed / n as f64).sqrt())
        };
        let [hand, torch, candles, lantern, brazier, coals, ghost, crystal] =
            Voice::ALL.map(restless);
        // Candles are the most nervous, then the torch in your hand, then
        // a wall torch; a brazier rolls more slowly than a torch; a lantern
        // is calm.
        assert!(candles.0 > hand.0 && hand.0 > torch.0, "{candles:?} {hand:?} {torch:?}");
        assert!(candles.1 > hand.1 && hand.1 > torch.1, "{candles:?} {hand:?} {torch:?}");
        assert!(torch.0 > brazier.0 && torch.0 > lantern.0, "{torch:?} {brazier:?} {lantern:?}");
        assert!(torch.1 > 1.8 * lantern.1, "{torch:?} {lantern:?}");
        // Lava and a crystal turn the least often of all, by far.
        assert!(lantern.0 > 1.5 * coals.0 && lantern.0 > 1.5 * crystal.0);
        // But lava and a ghost light swing the furthest, slowly: twice as
        // far as any fire strays.
        for fire in [hand, torch, candles, lantern, brazier] {
            assert!(coals.2 > 2.0 * fire.2 && ghost.2 > 2.0 * fire.2, "{fire:?}");
        }
        assert!(lantern.2 < torch.2 && crystal.2 < coals.2, "{lantern:?} {crystal:?}");
        for (voice, (turns, moved, strayed)) in Voice::ALL.into_iter().zip([
            hand, torch, candles, lantern, brazier, coals, ghost, crystal,
        ]) {
            println!("{voice:?}: {turns:.2} turns/s, moves {moved:.3}/s, strays {strayed:.3}");
        }
        // Only a ghost light hovers; lava and crystals hold still, and
        // neither takes a fire's colours.
        for voice in Voice::ALL {
            let m = voice.temperament();
            assert_eq!(m.hover > 0.0, voice == Voice::Ghost, "{voice:?}");
            assert_eq!(
                m.manner == Manner::Uncanny,
                voice == Voice::Ghost,
                "{voice:?}"
            );
            assert_eq!(
                m.warmth == 0.0,
                matches!(voice, Voice::Ghost | Voice::Crystal),
                "{voice:?}"
            );
            // Its reach only ever draws in.
            for level in [0.0, 0.4, 0.8, 1.0, 1.3] {
                let reach = m.reach_at(level);
                assert!((1.0 - m.reach..=1.0).contains(&reach), "{voice:?}");
                assert!(level < 1.0 || reach == 1.0, "{voice:?}");
            }
        }
    }

    #[test]
    fn the_same_moment_always_gives_the_same_flame() {
        // A flame is its voice, its seed, its place and the time, and
        // nothing else: asked twice, in any order, it answers the same to
        // the bit. (So a capture on a steady clock can be made again.)
        for voice in Voice::ALL {
            for light in lights(voice) {
                let times: Vec<f32> = (0..600).map(|i| i as f32 / 60.0 * 7.0).collect();
                let forward: Vec<(Sample, Vec3)> = times
                    .iter()
                    .map(|&t| (light.sample(t), light.wander(t)))
                    .collect();
                for (&t, was) in times.iter().zip(&forward).rev() {
                    let now = (light.sample(t), light.wander(t));
                    assert_eq!(now.0.level().to_bits(), was.0.level().to_bits(), "{voice:?}");
                    assert_eq!(&now, was, "{voice:?} at {t}");
                }
            }
        }
        // Lights are told apart by where they are and by their phase.
        let a = Source::new(Voice::Torch, 2.3, Vec3::new(3.5, 0.6, 4.5));
        assert_eq!(a, Source::new(Voice::Torch, 2.3, Vec3::new(3.5, 0.6, 4.5)));
        assert_ne!(a.seed, Source::new(Voice::Torch, 4.6, Vec3::new(3.5, 0.6, 4.5)).seed);
        assert_ne!(a.seed, Source::new(Voice::Torch, 2.3, Vec3::new(3.5, 0.6, 5.5)).seed);
        assert_ne!(a.member(Vec3::X), a.member(Vec3::Z));
        assert_ne!(a.member(Vec3::X), a.seed);
        assert_eq!(a.moved_to(Vec2::ONE).seed, a.seed);
    }

    #[test]
    fn the_flames_clock_can_be_held_and_shifted() {
        // Unset, the living flame on the game's own clock.
        assert_eq!(Settings::read(None, None, None), Settings::LIVING);
        assert!(Settings::LIVING.living);
        assert_eq!(Settings::LIVING.clock(12.345), 12.345);
        // ZRPG_FLAME=0 is the old flicker (anything else is not), on the
        // game's own clock to the bit.
        let old = Settings::read(Some("0"), None, None);
        assert_eq!(old, Settings::OLD);
        assert!(!old.living);
        assert_eq!(old.clock(12.345).to_bits(), 12.345f32.to_bits());
        assert!(Settings::read(Some("1"), None, None).living);
        assert!(Settings::read(Some(""), None, None).living);
        // ZRPG_FLAME_AT holds the clock: whenever the picture is taken,
        // every flame stands as at that second.
        let held = Settings::read(None, Some("12.5"), None);
        assert_eq!(held.pin, Some(12.5));
        for elapsed in [0.0, 2.4, 97.0] {
            assert_eq!(held.clock(elapsed), 12.5);
        }
        let torch = lights(Voice::Torch)[0];
        assert_eq!(torch.sample(held.clock(0.3)), torch.sample(held.clock(41.0)));
        // Other seconds are other phases of the same flame.
        let phases: Vec<f32> = [0.0, 2.0, 4.0, 6.0, 8.0]
            .iter()
            .map(|&at| torch.sample(Settings { pin: Some(at), ..Settings::LIVING }.clock(2.4)).level())
            .collect();
        for (i, a) in phases.iter().enumerate() {
            for b in &phases[i + 1..] {
                assert_ne!(a, b);
            }
        }
        // ZRPG_FLAME_SHIFT runs it ahead or behind; held wins over
        // shifted.
        let ahead = Settings::read(None, None, Some("3"));
        assert_eq!((ahead.pin, ahead.shift), (None, 3.0));
        assert_eq!(ahead.clock(2.5), 5.5);
        assert_eq!(Settings::read(None, None, Some("-1.5")).clock(2.5), 1.0);
        assert_eq!(Settings::read(None, Some("7"), Some("3")).clock(2.5), 7.0);
        // The old flicker's clock moves the same way.
        assert_eq!(Settings::read(Some("0"), Some("7"), None).clock(2.5), 7.0);
        // What is no number, or no moment, is passed over.
        for bad in ["", "soon", "nan", "inf", "-2"] {
            assert_eq!(Settings::read(None, Some(bad), None).pin, None, "{bad:?}");
        }
        for bad in ["", "soon", "nan", "inf"] {
            assert_eq!(Settings::read(None, None, Some(bad)).shift, 0.0, "{bad:?}");
        }
        assert_eq!(Settings::read(None, Some(" 4.25 "), None).pin, Some(4.25));
    }

    /// A walk: `steps` taps forward, one every `every` seconds, each a
    /// glide of 0.16 s (eased, as `view.rs` eases a tap), then rest; the
    /// wind on the flame at `t` (x to your right, y behind you, in walking
    /// paces).
    fn walk(t: f32, steps: usize, every: f32) -> Vec2 {
        const STEP: f32 = 0.16;
        let i = (t / every).floor();
        let into = t - i * every;
        if t < 0.0 || i as usize >= steps || into >= STEP {
            return Vec2::ZERO;
        }
        // A smoothstep's speed, in paces: 1.5 at the middle of the step.
        let u = into / STEP;
        Vec2::new(0.0, -6.0 * u * (1.0 - u))
    }

    #[test]
    fn the_flame_in_your_hand_takes_your_steps_and_settles() {
        for fps in [60.0, 30.0, 144.0] {
            let dt = 1.0 / fps;
            let mut carried = Carried::default();
            // At rest it adds nothing, leans nowhere, and flickers its
            // least.
            carried.carry(Vec2::ZERO, dt);
            assert_eq!((carried.dim(), carried.lean()), (0.0, Vec2::ZERO));
            assert_eq!(carried.stir(), STIR.0);
            // One step forward, then five seconds' rest.
            let (mut lowest, mut highest, mut sum) = (0.0f32, 0.0f32, 0.0f64);
            let (mut low_at, mut high_at, mut leant) = (0.0, 0.0, Vec2::ZERO);
            let mut was = 0.0f32;
            let mut jump = 0.0f32;
            for i in 0..(5.0 * fps) as usize {
                let t = i as f32 * dt;
                carried.carry(walk(t, 1, 1.0), dt);
                let dim = carried.dim();
                assert!(dim.abs() <= CARRY_DIM && carried.lean().length() <= CARRY_LEAN + 1e-6);
                if dim < lowest {
                    (lowest, low_at) = (dim, t);
                }
                if dim > highest {
                    (highest, high_at) = (dim, t);
                }
                if carried.lean().length() > leant.length() {
                    leant = carried.lean();
                }
                jump = jump.max((dim - was).abs());
                was = dim;
                sum += (dim * dt) as f64;
            }
            // It dims a touch as you step (a twentieth to a tenth of its
            // light, during the step), then recovers past where it was (a
            // small overshoot, well under the dip, just after), and
            // settles.
            assert!((-CARRY_DIM..=-0.04).contains(&lowest), "{fps}: dims {lowest}");
            assert!(low_at < 0.2, "{fps}: lowest at {low_at}");
            assert!(highest > 0.008 && highest < -lowest * 0.5, "{fps}: {highest}");
            assert!(high_at > low_at && high_at < 0.5, "{fps}: {high_at}");
            assert!(carried.dim().abs() < 1e-4 && carried.lean().length() < 1e-5);
            assert!(carried.stir() < STIR.0 + 0.02, "{fps}: settled, {}", carried.stir());
            // It leant back from the way you went (behind you), a good
            // part of the way.
            assert!(leant.y > 0.4 * CARRY_LEAN && leant.x == 0.0, "{fps}: {leant}");
            // The dip and the flare are as much light: the step cost none
            // (to within a frame's rounding of so short a step).
            assert!(sum.abs() < 0.0015, "{fps}: {sum}");
            // And it never jumps: a twentieth of its light a frame at 60.
            assert!(jump < 0.05 * 60.0 / fps.min(60.0), "{fps}: {jump}");
        }
        // A long walk at a steady pace: it dims as you set off (two thirds
        // of a step's most), has recovered while you still walk, and is
        // stirred up; it flares as much as you stop.
        let dt = 1.0 / 60.0;
        let mut carried = Carried::default();
        let mut lowest = 0.0f32;
        for _ in 0..(3.0 * 60.0) as usize {
            carried.carry(Vec2::new(0.0, -1.0), dt);
            lowest = lowest.min(carried.dim());
        }
        assert!(lowest < -0.6 * CARRY_DIM && carried.dim() > -0.005, "{lowest} {}", carried.dim());
        assert!(carried.stir() > STIR.0 + 0.8 * (STIR.1 - STIR.0));
        let mut highest = 0.0f32;
        for _ in 0..30 {
            carried.carry(Vec2::ZERO, dt);
            highest = highest.max(carried.dim());
        }
        assert!(highest > 0.6 * CARRY_DIM, "{highest}");
        // A turn leans it to the side you turn from.
        let mut carried = Carried::default();
        for _ in 0..8 {
            carried.carry(Vec2::new(1.0, 0.0), dt);
        }
        assert!(carried.lean().x < -0.3 * CARRY_LEAN && carried.lean().y == 0.0);
        // A frame of no time changes nothing; a wild wind counts as a
        // strong one.
        let before = carried;
        carried.carry(Vec2::new(50.0, 0.0), 0.0);
        assert_eq!(carried, before);
        carried.carry(Vec2::new(500.0, 0.0), 10.0);
        assert!(carried.dim().abs() <= CARRY_DIM && carried.lean().length() <= CARRY_LEAN + 1e-6);
    }

    #[test]
    fn a_steady_capture_of_the_flame_in_your_hand_can_be_made_again() {
        // Two runs of the same walk on a steady clock (a sixtieth of a
        // second a frame, as `lookbook --steady` takes them): the flame
        // in your hand burns the same to the bit, frame for frame.
        let run = || -> Vec<(u32, Vec2)> {
            let (mut carried, torch) = (Carried::default(), hand());
            (0..600)
                .map(|i| {
                    let t = i as f32 / 60.0;
                    carried.carry(walk(t - 1.0, 6, 0.5), 1.0 / 60.0);
                    let level = carried.level(&torch.moved_to(Vec2::new(2.5, t)).sample(t));
                    (level.to_bits(), carried.lean())
                })
                .collect()
        };
        assert_eq!(run(), run());
        // Carried, it stays within its bounds: its temperament's, the
        // stir on its flicker and the dim of a step.
        let m = Voice::Hand.temperament();
        let (least, most) = m.bounds();
        let (least, most) = (
            least - (STIR.1 - 1.0) * m.flicker - CARRY_DIM,
            most + (STIR.1 - 1.0) * m.flicker + CARRY_DIM,
        );
        assert!(least >= 0.4 && most <= 1.45, "{least} to {most}");
        let (mut carried, torch) = (Carried::default(), hand());
        let (mut sum, n) = (0.0f64, 20 * 60 * 60);
        for i in 0..n {
            let t = i as f32 / 60.0;
            // A step every two thirds of a second, on and on.
            carried.carry(walk(t, usize::MAX, 0.66), 1.0 / 60.0);
            let level = carried.level(&torch.sample(t));
            assert!((least..=most).contains(&level), "{level}");
            sum += level as f64;
        }
        // And over twenty minutes of walking it burns as bright as
        // planned.
        let mean = sum / n as f64;
        assert!((mean - 1.0).abs() < 0.003, "{mean}");
    }
    #[test]
    fn a_flame_sways_slowly_and_by_itself() {
        for voice in Voice::ALL {
            let light = lights(voice)[2];
            let (a, b) = (light.member(Vec3::X), light.member(Vec3::Z));
            let (mut most, mut step, mut apart) = (0.0f32, 0.0f32, 0.0f32);
            let mut was = light.sway(a, 0.0);
            for i in 1..(120 * 60) {
                let t = i as f32 / 60.0;
                let now = light.sway(a, t);
                assert!(now.abs() <= 1.0 + 1e-6, "{voice:?}: {now}");
                most = most.max(now.abs());
                step = step.max((now - was).abs());
                apart = apart.max((now - light.sway(b, t)).abs());
                was = now;
            }
            // It gets about, no faster than its noise can turn (a flame
            // card sways a sixteenth of a radian at most, so this is a
            // hundredth of one a frame), and no two the same.
            let fastest = 3.0 * voice.temperament().rate * SWAYS * (0.7 + 0.3 * 2.3) / 60.0;
            assert!(fastest < 0.25, "{voice:?}: {fastest}");
            assert!(most > 0.5 && step <= fastest && apart > 0.5, "{voice:?}: {most} {step} {apart}");
        }
    }

    #[test]
    fn your_steps_and_turns_are_the_wind_on_the_flame() {
        let dt = 1.0 / 60.0;
        // A walk at pace, whichever way you face: straight ahead is
        // (0, -1), to your right (1, 0).
        for yaw in [0.0, 0.5 * PI, PI, -0.5 * PI, 0.3] {
            let ahead = Vec2::new(-yaw.sin(), -yaw.cos());
            let w = wind(ahead * WALK * dt, 0.0, yaw, dt);
            assert!(w.distance(Vec2::new(0.0, -1.0)) < 1e-4, "{yaw}: {w}");
            let right = Vec2::new(yaw.cos(), -yaw.sin());
            let w = wind(right * WALK * dt, 0.0, yaw, dt);
            assert!(w.distance(Vec2::X) < 1e-4, "{yaw}: {w}");
        }
        // A turn to the left swings the flame left, a turn to the right
        // right, the short way round whatever the angles say.
        let left = wind(Vec2::ZERO, TURN * dt, 0.0, dt);
        assert!((left.x + TURN_WIND).abs() < 1e-4 && left.y == 0.0, "{left}");
        let right = wind(Vec2::ZERO, -TURN * dt, 0.0, dt);
        assert!((right.x - TURN_WIND).abs() < 1e-4, "{right}");
        let wrapped = wind(Vec2::ZERO, TURN * dt - TAU, 0.0, dt);
        assert!((wrapped.x + TURN_WIND).abs() < 1e-3, "{wrapped}");
        // As view.rs moves you: a step is a cell in 0.16 s, a quarter turn
        // takes 0.13 s.
        assert!((WALK - 1.0 / 0.16).abs() < 1e-6);
        assert!((TURN - 0.5 * PI / 0.13).abs() < 0.1);
        // No time, no wind. Put somewhere else (down the stairs, through a
        // way on, turned about in one frame), the flame feels nothing.
        assert_eq!(wind(Vec2::X, 1.0, 0.0, 0.0), Vec2::ZERO);
        assert_eq!(wind(Vec2::new(3.0, 0.0), 0.0, 0.0, dt), Vec2::ZERO);
        assert_eq!(wind(Vec2::ZERO, PI, 0.0, dt), Vec2::ZERO);
        // A slow frame still counts a step taken within it.
        assert!(wind(Vec2::new(0.0, -0.6), 0.0, 0.0, 0.1).length() > 0.9);
    }
    /// Not a test: prints two minutes of every voice (and a walk with the
    /// torch in your hand) as rows of numbers, for the plots that were
    /// looked at while tuning them. Run it with
    /// `cargo test -p zrpg --lib flame::tests::print_the_voices -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_the_voices() {
        let colours = [
            (1.0, 0.84, 0.64),
            (1.0, 0.84, 0.64),
            (1.0, 0.72, 0.42),
            (1.0, 0.79, 0.52),
            (1.0, 0.7, 0.4),
            (1.0, 0.44, 0.12),
            (0.31, 0.82, 0.69),
            (0.3, 0.55, 1.0),
        ];
        println!("FLAME,voice,t,level,quick,slow,r,g,b,x,y,z,reach,lean_x,lean_z,event,gust");
        for (voice, (r, g, b)) in Voice::ALL.into_iter().zip(colours) {
            let (m, light) = (voice.temperament(), lights(voice)[1]);
            let base = Color::srgb(r, g, b).to_linear();
            for i in 0..(120 * 60) {
                let t = i as f32 / 60.0;
                let (s, at) = (light.sample(t), light.wander(t));
                let c = tint(base, m.warmth, s.level());
                println!(
                    "FLAME,{voice:?},{t},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    s.level(),
                    s.quick,
                    s.slow,
                    c.red,
                    c.green,
                    c.blue,
                    at.x,
                    at.y,
                    at.z,
                    m.reach_at(s.level()),
                    s.lean.x,
                    s.lean.y,
                    m.rare.at(light.seed, t),
                    draught(light.at, light.seed, t).0,
                );
            }
        }
        // The torch in your hand on a walk: a tap forward at 2 s and at
        // 3 s, a walk held from 5 s to 8 s, a turn left at 10 s and right
        // at 11 s, then rest.
        let turn = |t: f32, at: f32| {
            let u = (t - at) / 0.13;
            if (0.0..1.0).contains(&u) {
                0.5 * PI / 0.13 * 6.0 * u * (1.0 - u)
            } else {
                0.0
            }
        };
        let (mut carried, torch, dt) = (Carried::default(), hand(), 1.0 / 60.0);
        let base = Color::srgb(1.0, 0.84, 0.64).to_linear();
        println!("WALK,t,level,still,dim,lean_x,lean_y,stir,r,g,b,wind_x,wind_y");
        for i in 0..(20 * 60) {
            let t = i as f32 / 60.0;
            let held = if (5.0..8.0).contains(&t) {
                Vec2::new(0.0, -1.0)
            } else {
                Vec2::ZERO
            };
            let moved = (walk(t - 2.0, 2, 1.0) + held) * WALK * dt;
            let w = wind(moved, (turn(t, 10.0) - turn(t, 11.0)) * dt, 0.0, dt);
            carried.carry(w, dt);
            let s = torch.sample(t);
            let level = carried.level(&s);
            let c = tint(base, Voice::Hand.temperament().warmth, level);
            println!(
                "WALK,{t},{level},{},{},{},{},{},{},{},{},{},{}",
                Carried::default().level(&s),
                carried.dim(),
                carried.lean().x,
                carried.lean().y,
                carried.stir(),
                c.red,
                c.green,
                c.blue,
                w.x,
                w.y,
            );
        }
    }
}
