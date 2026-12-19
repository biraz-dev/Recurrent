//! Living flame: how a fire's light moves over time.
//!
//! Every fire used to flicker the same way (three sines; `ZRPG_FLAME=0`
//! still does, for a picture of before). Here each kind of fire has a
//! temperament of its own (a [`Voice`]): the torch in your hand is lively,
//! a torch on the wall burns steady and now and then gutters, candles are
//! small and nervous, a lantern is calm behind its cage, a brazier rolls
//! and surges. A flame is made of
//!
//! - a quick flicker: a few layers of smooth noise, seeded for each light,
//!   so no two dance in step (small, so the stepped light never strobes);
//! - a slow swell, a breath or two every ten seconds (the larger part);
//! - rare events ([`Rare`]): a gutter (a dip, then a flare as it catches
//!   again) or a brazier's surge.
//!
//! Its light does more than brighten and dim: its source wanders a hair
//! ([`Source::wander`]), so the shading round it shimmers, and its colour
//! follows its brightness ([`tint`]: dimmer burns deeper, a flare paler).
//! Now and then a spark leaves it ([`ember`]).
//!
//! All of it is plain arithmetic on the time and a seed: nothing is
//! remembered from frame to frame, nothing is allocated, and the same
//! moment always gives the same flame, so a capture on a steady clock can
//! be made again (`lookbook --steady`). Every part swings about nothing, so
//! over time a light burns exactly as bright as it was planned.
//!
//! Ghost lights, lava and crystals are no fires: they keep their breaths
//! (`lighting::Breath`).

use std::f32::consts::TAU;
use std::sync::OnceLock;

use bevy::prelude::*;
use zrpg_core::rng::mix64;

/// Whether fires burn as living flames (the default) or with the old
/// flicker (`ZRPG_FLAME=0`). Read once. There is no environment on the
/// web: always living there.
pub fn living() -> bool {
    static READ: OnceLock<bool> = OnceLock::new();
    *READ.get_or_init(|| !std::env::var("ZRPG_FLAME").is_ok_and(|v| v == "0"))
}

/// What kind of fire a light is: each has its own temperament.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// The torch in your hand: lively, and the light you see by.
    Hand,
    /// A torch in a sconce: steady, with a gutter now and then.
    Torch,
    /// Candles: small and nervous.
    Candles,
    /// A lantern: calm behind its cage.
    Lantern,
    /// A brazier: a big open fire that rolls slowly and surges.
    Brazier,
}

/// Something that happens to a flame now and then: it dips for a moment
/// and flares as it recovers (a gutter), or, with a `depth` below zero,
/// flares first and sags after (a surge). The recovery is as much light as
/// the dip took, so an event adds none and takes none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rare {
    /// Seconds from one to the next, on average.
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
    /// The quick flicker: how far it swings either way, and how fast (the
    /// knots of its slowest layer, a second).
    pub flicker: f32,
    pub rate: f32,
    /// The slow swell: how far either way, and breaths a second.
    pub swell: f32,
    pub breath: f32,
    pub rare: Rare,
    /// How far its light wanders from where it hangs, in world units.
    pub jitter: f32,
    /// How far its colour follows its brightness ([`tint`]).
    pub warmth: f32,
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
/// A flame sways by itself this many times as fast as its flicker's
/// slowest layer turns.
const SWAYS: f32 = 0.6;
/// How far a colour's weaker channels follow its brightness, at a warmth
/// of 1 ([`tint`]), between these levels.
const TINT_LEVELS: (f32, f32) = (0.5, 1.4);

/// A spark leaves a fire once in so many seconds (each spark of a fire at
/// its own pace between these), lives so long, rises this far (world
/// units) and drifts this far to a side.
const EMBER_EVERY: (f32, f32) = (4.0, 9.0);
const EMBER_LIFE: (f32, f32) = (0.9, 1.7);
const EMBER_RISE: f32 = 0.34;
const EMBER_DRIFT: f32 = 0.06;

/// The light a fire throws on the stone round it follows its level this
/// many times over (as a power: a tenth more flame is a quarter more
/// light, a gutter that takes a fifth of the flame takes two fifths of its
/// light),
/// so the wall, the floor and the vault swell and sink with the flame they
/// are lit by, by enough to see. The torch in your hand is left as it
/// burns: it is the light you see by.
pub const THROWN: f32 = 2.3;
/// A flame's picture changes this many times a second (each flame a little
/// slower or faster, by `OWN_PACE`): drawn by hand, never smeared.
const PICTURES_A_SECOND: f32 = 7.0;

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

    /// What it adds to the light `seed` at `t`.
    fn at(&self, seed: u32, t: f32) -> f32 {
        let slot = self.slot();
        // Each light's slots begin at its own moment.
        let x = t / slot + share(roll(seed ^ SALT_RARE, -1));
        let i = x.floor();
        let h = roll(seed ^ SALT_RARE, i as i32);
        if h & 1 == 0 {
            return 0.0;
        }
        let (deep, pace, begin) = three(h);
        let pace = PACES.0 + (PACES.1 - PACES.0) * pace;
        let begin = begin * (slot - self.length()).max(0.0);
        let into = ((x - i) * slot - begin) / pace;
        let deep = SHALLOWEST + (1.0 - SHALLOWEST) * deep;
        let dip = pulse(into / self.dip, DIP_PEAK);
        let recover = pulse(
            (into - RECOVER_FROM * self.dip) / self.recover,
            RECOVER_PEAK,
        );
        deep * (self.rebound() * recover - self.depth * dip)
    }
}

impl Voice {
    #[cfg(test)]
    pub const ALL: [Voice; 5] = [
        Voice::Hand,
        Voice::Torch,
        Voice::Candles,
        Voice::Lantern,
        Voice::Brazier,
    ];

    /// How it burns. Between their events the fires swing no further than
    /// the old flicker did (15% either way), and more of that slowly: the
    /// quick part is smaller than the old one's and changes a third as
    /// fast, so the light's steps breathe and never strobe.
    pub const fn temperament(self) -> Temperament {
        match self {
            // Lively, but it is the light you see by: its gutter is
            // shallow and rare.
            Voice::Hand => Temperament {
                flicker: 0.065,
                rate: 2.6,
                swell: 0.05,
                breath: 0.19,
                rare: Rare {
                    every: 26.0,
                    depth: 0.12,
                    dip: 0.5,
                    recover: 0.9,
                },
                jitter: 0.014,
                warmth: 1.5,
            },
            // Steady: it flickers little and swells slowly, and every
            // quarter of a minute or so it gutters, a fifth of its light
            // gone for a moment, and catches again with a flare.
            Voice::Torch => Temperament {
                flicker: 0.09,
                rate: 2.6,
                swell: 0.06,
                breath: 0.13,
                rare: Rare {
                    every: 14.0,
                    depth: 0.22,
                    dip: 0.6,
                    recover: 1.1,
                },
                jitter: 0.026,
                warmth: 1.6,
            },
            // Small and nervous: quick, with a flutter every few seconds.
            Voice::Candles => Temperament {
                flicker: 0.08,
                rate: 3.2,
                swell: 0.04,
                breath: 0.21,
                rare: Rare {
                    every: 6.0,
                    depth: 0.13,
                    dip: 0.36,
                    recover: 0.5,
                },
                jitter: 0.012,
                warmth: 1.3,
            },
            // Calm: sheltered by its cage, it barely flickers, breathes
            // slowly, and sags once in a long while.
            Voice::Lantern => Temperament {
                flicker: 0.04,
                rate: 1.6,
                swell: 0.055,
                breath: 0.11,
                rare: Rare {
                    every: 30.0,
                    depth: 0.1,
                    dip: 0.5,
                    recover: 0.9,
                },
                jitter: 0.012,
                warmth: 1.0,
            },
            // A big open fire: it rolls slowly and deeply, and surges as
            // its fuel shifts.
            Voice::Brazier => Temperament {
                flicker: 0.085,
                rate: 1.9,
                swell: 0.065,
                breath: 0.16,
                rare: Rare {
                    every: 8.0,
                    depth: -0.12,
                    dip: 0.4,
                    recover: 1.0,
                },
                jitter: 0.035,
                warmth: 1.6,
            },
        }
    }
}

impl Temperament {
    /// The quick flicker of the light `seed` at `t`: within `flicker`
    /// either way.
    fn quick(&self, seed: u32, t: f32) -> f32 {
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
        self.swell * ((1.0 - SECOND_BREATH.0) * first.sin() + SECOND_BREATH.0 * second.sin())
    }
}

/// One burning thing: its voice, and which one it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub voice: Voice,
    pub seed: u32,
}

impl Source {
    /// The fire of `voice` at `at`, told from every other by where it is
    /// and by `phase` (as the old flicker told its lights apart).
    pub fn new(voice: Voice, phase: f32, at: Vec3) -> Source {
        let a = mix64(((phase.to_bits() as u64) << 32) | at.x.to_bits() as u64);
        let b = mix64(((at.y.to_bits() as u64) << 32) | at.z.to_bits() as u64);
        Source {
            voice,
            seed: (mix64(a ^ b.rotate_left(17)) >> 32) as u32,
        }
    }

    /// The torch in your hand.
    pub fn hand() -> Source {
        Source::new(Voice::Hand, 0.0, Vec3::ZERO)
    }

    /// One of several flames that burn as this source (a candle of a
    /// cluster): its own seed.
    pub fn member(&self, at: Vec3) -> u32 {
        let h = mix64(((self.seed as u64) << 32) | at.x.to_bits() as u64);
        (mix64(h ^ (((at.y.to_bits() as u64) << 32) | at.z.to_bits() as u64)) >> 32) as u32
    }

    /// Its quick flicker at `t`: a share of its light, either side of
    /// nothing.
    pub fn quick(&self, t: f32) -> f32 {
        self.voice.temperament().quick(self.seed, t)
    }

    /// Everything slower (its swell and its events) at `t`, likewise.
    pub fn slow(&self, t: f32) -> f32 {
        let m = self.voice.temperament();
        m.swell_at(self.seed, t) + m.rare.at(self.seed, t)
    }

    /// How bright it burns at `t`, around 1.
    pub fn level(&self, t: f32) -> f32 {
        1.0 + self.quick(t) + self.slow(t)
    }

    /// How bright the flame `own` of this source burns at `t`: it flutters
    /// by itself over what the cluster shares. The source's own seed gives
    /// the source's level.
    pub fn level_of(&self, own: u32, t: f32) -> f32 {
        1.0 + self.voice.temperament().quick(own, t) + self.slow(t)
    }

    /// How far the flame `own` of this source's voice sways by itself at
    /// `t`, to one side (below zero) or the other, within 1: slowly, and
    /// never the same way twice.
    pub fn sway(&self, own: u32, t: f32) -> f32 {
        let x = t * self.voice.temperament().rate * SWAYS + share(roll(own ^ SALT_SWAY, -1));
        0.7 * noise(own ^ SALT_SWAY, x)
            + 0.3 * noise(own ^ SALT_SWAY.wrapping_mul(2), x * 2.3 + 3.1)
    }

    /// How far its light is from where it hangs, at `t`: it wanders a
    /// hair, mostly up and down, so the shading round it shimmers. World
    /// units, within its temperament's `jitter` each way.
    pub fn wander(&self, t: f32) -> Vec3 {
        let m = self.voice.temperament();
        let x = t * m.rate * 0.7 + share(roll(self.seed ^ SALT_WANDER, -1));
        let n = |k: u32, faster: f32| {
            noise(
                self.seed ^ SALT_WANDER.wrapping_mul(k),
                x * faster + k as f32 * 5.1,
            )
        };
        m.jitter * Vec3::new(0.6 * n(1, 1.0), n(2, 1.31), 0.6 * n(3, 0.83))
    }
}

/// How much light a fire at `level` throws on the stone round it, around 1
/// ([`THROWN`]).
pub fn thrown(level: f32) -> f32 {
    level.max(0.0).powf(THROWN)
}

/// Which of `n` pictures the flame `own` shows at `t`, and whether turned
/// about: one after another, round and round, each flame from its own
/// moment and at its own pace, and every other one licks the other way.
pub fn picture(own: u32, t: f32, n: u32) -> (u32, bool) {
    let (begins, pace, _) = three(roll(own ^ SALT_PICTURE, -1));
    let pace = PICTURES_A_SECOND * (1.0 - OWN_PACE + 2.0 * OWN_PACE * pace);
    let x = (t * pace + begins * n as f32).max(0.0);
    (x as u32 % n.max(1), own & 1 == 1)
}

/// The colour a fire of `base` burns at `level` (around 1): dimmer, it
/// burns deeper in its own hue (a warm flame redder); flaring, paler (a
/// warm flame yellower). Its weaker channels follow its brightness,
/// `warmth` times as far, and it is kept as bright as `base`: how bright
/// it burns is its level's to say, not its colour's.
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

/// The `k`th spark of the fire `seed` at `t`, if it is in the air: where
/// it is from the flame's tip (world units; it rises, quickly at first,
/// and curls off to a side) and how large it still is (1 as it leaves,
/// less as it cools). A fire throws one once in a few seconds: a few, not
/// a fountain.
pub fn ember(seed: u32, k: u32, t: f32) -> Option<(Vec3, f32)> {
    let stream = seed ^ SALT_EMBER.wrapping_mul(k + 1);
    let (pace, begins, high) = three(roll(stream, -1));
    let every = EMBER_EVERY.0 + (EMBER_EVERY.1 - EMBER_EVERY.0) * pace;
    let x = t / every + begins;
    let i = x.floor();
    let (life, drift, side) = three(roll(stream, i as i32));
    let life = EMBER_LIFE.0 + (EMBER_LIFE.1 - EMBER_LIFE.0) * life;
    let into = (x - i) * every / life;
    if into >= 1.0 {
        return None;
    }
    let rise = EMBER_RISE * (0.55 + 0.45 * high) * (1.0 - (1.0 - into) * (1.0 - into));
    let (sin, cos) = (TAU * side).sin_cos();
    let out = EMBER_DRIFT * into * (0.4 + drift);
    let curl = 0.014 * into * (TAU * (1.3 * into + drift)).sin();
    let at = Vec3::new(cos * out - sin * curl, rise, sin * out + cos * curl);
    Some((at, 1.0 - 0.6 * ease(((into - 0.5) * 2.0).max(0.0))))
}

const SALT_QUICK: u32 = 0x9E37_79B9;
const SALT_SWELL: u32 = 0x85EB_CA6B;
const SALT_RARE: u32 = 0xC2B2_AE35;
const SALT_WANDER: u32 = 0x27D4_EB2F;
const SALT_SWAY: u32 = 0x7F4A_7C15;
const SALT_EMBER: u32 = 0x1656_67B1;
const SALT_PICTURE: u32 = 0x2545_F491;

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
mod tests {
    use super::*;

    /// A few lights of `voice`, told apart as a floor's fixtures are.
    fn lights(voice: Voice) -> [Source; 4] {
        core::array::from_fn(|i| {
            let i = i as f32;
            Source::new(voice, i * 2.3, Vec3::new(2.5 + 3.0 * i, 0.6, 4.5 + i))
        })
    }

    /// The old flicker, for comparison (`lighting::Flicker::factor`).
    fn old(t: f32, p: f32) -> f32 {
        1.0 + 0.07 * (t * 7.3 + p).sin()
            + 0.05 * (t * 13.1 + p * 1.7).sin()
            + 0.03 * (t * 23.9 + p * 2.9).sin()
    }

    #[test]
    fn no_fire_ever_goes_dark_or_blazes() {
        for voice in Voice::ALL {
            let m = voice.temperament();
            // Between its events a fire swings no further than the old
            // flicker did (15% either way), and the quick part of it is
            // well under the old one's.
            assert!(m.flicker + m.swell <= 0.15 + 1e-6, "{voice:?}");
            assert!(m.flicker <= 0.09 + 1e-6, "{voice:?}");
            assert!(m.rare.slot() > m.rare.length(), "{voice:?}");
            for light in lights(voice) {
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for i in 0..(600 * 60) {
                    let t = i as f32 / 60.0;
                    assert!(light.quick(t).abs() <= m.flicker + 1e-5);
                    let level = light.level(t);
                    (lo, hi) = (lo.min(level), hi.max(level));
                }
                // At the very worst (a gutter at the bottom of a swell) a
                // fire keeps six tenths of its light; its highest flare is
                // within three tenths over. The corridor stays readable.
                assert!(lo >= 0.6 && hi <= 1.3, "{voice:?}: {lo} to {hi}");
                // And it is alive: it uses a good part of its swing.
                assert!(
                    hi - lo > 0.6 * (m.flicker + m.swell),
                    "{voice:?}: {lo} to {hi}"
                );
            }
        }
    }

    #[test]
    fn every_light_burns_as_bright_as_planned_over_time() {
        // Twenty minutes of each: the mean of its level is 1 to within
        // three parts in a thousand, so a place is as bright as it was
        // tuned, and its events neither add nor take any.
        for voice in Voice::ALL {
            for light in lights(voice) {
                let n = 20 * 60 * 60;
                let sum: f64 = (0..n).map(|i| light.level(i as f32 / 60.0) as f64).sum();
                let mean = sum / n as f64;
                assert!((mean - 1.0).abs() < 0.003, "{voice:?}: a mean of {mean}");
            }
        }
    }

    #[test]
    fn big_swings_are_slow_and_nothing_strobes() {
        // The old flicker moved 0.031 of its light in a frame (a sixtieth
        // of a second) at its fastest. A living flame's quick flicker moves
        // less; with a gutter under way, never twice that.
        let mut old_most = 0.0f32;
        for i in 1..(60 * 60) {
            let (a, b) = (old((i - 1) as f32 / 60.0, 0.0), old(i as f32 / 60.0, 0.0));
            old_most = old_most.max((b - a).abs());
        }
        for voice in Voice::ALL {
            for light in lights(voice) {
                let (mut most, mut most_quick) = (0.0f32, 0.0f32);
                for i in 1..(600 * 60) {
                    let (a, b) = ((i - 1) as f32 / 60.0, i as f32 / 60.0);
                    most = most.max((light.level(b) - light.level(a)).abs());
                    most_quick = most_quick.max((light.quick(b) - light.quick(a)).abs());
                    // Its light wanders smoothly: never a 250th of a cell
                    // in a frame.
                    assert!(light.wander(a).distance(light.wander(b)) < 0.004);
                }
                assert!(most_quick < old_most, "{voice:?}: {most_quick} a frame");
                assert!(most < 2.0 * old_most, "{voice:?}: {most} a frame");
            }
        }
    }

    #[test]
    fn a_flames_colour_follows_its_brightness_and_keeps_its_own() {
        let torch = Color::srgb(1.0, 0.84, 0.64).to_linear();
        // Dimmer burns deeper, a flare paler, and neither is brighter or
        // darker for it: its level alone says how bright.
        let (dim, flare) = (tint(torch, 1.5, 0.7), tint(torch, 1.5, 1.15));
        for c in [dim, flare] {
            assert!((c.luminance() - torch.luminance()).abs() < 1e-5);
        }
        assert_eq!(tint(torch, 1.5, 1.0), torch);
        assert_eq!(tint(torch, 0.0, 0.7), torch, "no warmth, no change");
        assert!(dim.blue / dim.red < torch.blue / torch.red * 0.85);
        assert!(dim.green / dim.red < torch.green / torch.red);
        assert!(flare.blue / flare.red > torch.blue / torch.red * 1.03);
        assert!(flare.green / flare.red > torch.green / torch.red);
        // White light has no hue to deepen.
        assert_eq!(tint(LinearRgba::WHITE, 1.5, 0.6), LinearRgba::WHITE);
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
        // levels have next to nothing to do with each other.
        for voice in Voice::ALL {
            let runs: Vec<Vec<f32>> = lights(voice)
                .iter()
                .map(|light| {
                    (0..40 * 60 * 10)
                        .map(|i| light.level(i as f32 / 10.0))
                        .collect()
                })
                .collect();
            for i in 0..runs.len() {
                for j in i + 1..runs.len() {
                    let level = correlation(&runs[i], &runs[j]);
                    assert!(level.abs() < 0.2, "{voice:?} {i} and {j}: {level}");
                }
            }
        }
    }

    #[test]
    fn the_same_moment_always_gives_the_same_flame() {
        for voice in Voice::ALL {
            let [a, _, _, _] = lights(voice);
            let [b, other, _, _] = lights(voice);
            assert_eq!(a, b);
            assert_ne!(a.seed, other.seed);
            for i in 0..600 {
                let t = i as f32 * 0.37;
                assert_eq!(a.level(t).to_bits(), b.level(t).to_bits());
                assert_eq!(a.wander(t), b.wander(t));
                assert_eq!(ember(a.seed, 1, t), ember(b.seed, 1, t));
                // A cluster's own flame at the source's seed is the source.
                assert_eq!(a.level_of(a.seed, t).to_bits(), a.level(t).to_bits());
            }
        }
    }

    #[test]
    fn the_light_on_the_stone_follows_its_fire_and_never_strobes() {
        // What a fire throws swings further than the fire (that is the
        // point), but it never goes dark and never blazes: at the very
        // worst three tenths of its light are left, at its highest flare
        // it is not twice itself. Frame to frame it moves less, on the whole, than the
        // old flicker did (the mean of its moves a frame: that is what
        // would strobe). Its one fast move is a gutter catching again, a
        // deliberate event once in a quarter of a minute: a tenth of its
        // light in a frame at the steepest, under three and a half times
        // the old flicker's fastest.
        let (mut old_sum, mut old_most, n) = (0.0f64, 0.0f32, 600 * 60);
        for i in 1..n {
            let step = (old(i as f32 / 60.0, 0.0) - old((i - 1) as f32 / 60.0, 0.0)).abs();
            old_sum += step as f64;
            old_most = old_most.max(step);
        }
        for voice in Voice::ALL {
            for light in lights(voice) {
                let (mut lo, mut hi, mut sum, mut most) = (f32::MAX, f32::MIN, 0.0f64, 0.0f32);
                let mut mean = 0.0f64;
                for i in 1..n {
                    let (a, b) = ((i - 1) as f32 / 60.0, i as f32 / 60.0);
                    let (was, is) = (thrown(light.level(a)), thrown(light.level(b)));
                    (lo, hi) = (lo.min(is), hi.max(is));
                    sum += (is - was).abs() as f64;
                    most = most.max((is - was).abs());
                    mean += is as f64;
                }
                assert!(lo >= 0.3 && hi <= 1.85, "{voice:?}: {lo} to {hi}");
                assert!(sum < old_sum, "{voice:?}: {sum} against {old_sum}");
                assert!(most < 3.5 * old_most, "{voice:?}: {most} a frame");
                // And over time it throws what was planned, to a part and a
                // half in a hundred.
                let mean = mean / (n - 1) as f64;
                assert!((mean - 1.0).abs() < 0.015, "{voice:?}: a mean of {mean}");
            }
        }
        assert_eq!(thrown(1.0), 1.0);
    }

    #[test]
    fn a_flame_shows_each_of_its_pictures_in_turn() {
        let [a, b, _, _] = lights(Voice::Torch);
        let mut seen = [false; 4];
        let mut last = picture(a.seed, 0.0, 4).0;
        for i in 0..600 {
            let t = i as f32 / 60.0;
            let (k, turned) = picture(a.seed, t, 4);
            assert!(k < 4);
            assert_eq!(turned, picture(a.seed, 0.0, 4).1, "it never turns about");
            // One after another, round and round.
            assert!(k == last || k == (last + 1) % 4, "{last} then {k}");
            (seen[k as usize], last) = (true, k);
        }
        assert_eq!(seen, [true; 4]);
        // The same moment gives the same picture; two flames keep their
        // own time.
        assert_eq!(picture(a.seed, 3.7, 4), picture(a.seed, 3.7, 4));
        assert!((0..600).any(|i| {
            let t = i as f32 / 60.0;
            picture(a.seed, t, 4).0 != picture(b.seed, t, 4).0
        }));
    }

    #[test]
    fn sparks_are_few_and_stay_by_their_fire() {
        let [fire, _, _, _] = lights(Voice::Torch);
        let (mut up, n) = (0usize, 600 * 30);
        for i in 0..n {
            let t = i as f32 / 30.0;
            for k in 0..2 {
                if let Some((at, size)) = ember(fire.seed, k, t) {
                    up += 1;
                    assert!((0.0..=EMBER_RISE).contains(&at.y), "{at}");
                    assert!(at.xz().length() <= EMBER_DRIFT * 1.4 + 0.014 + 1e-5, "{at}");
                    assert!((0.4..=1.0).contains(&size));
                }
            }
        }
        // A torch's two are in the air a fifth to seven tenths of the time
        // between them: a few, not a fountain.
        let share = up as f32 / n as f32;
        assert!((0.2..=0.7).contains(&share), "{share}");
    }
}
