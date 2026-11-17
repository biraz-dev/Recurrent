//! A tiny sound synthesizer. Every sound in the game is generated here from
//! oscillators, noise and filters, then wrapped as an in-memory WAV file, so
//! no audio files ship with the game.
//!
//! Plain Rust with no engine types: each recipe is a function returning mono
//! samples in `-1.0..=1.0` at [`RATE`]. `cargo run -p zrpg --example sfx`
//! writes them all to `target/sfx/` for auditioning.
//!
//! The effects come first; then the sound beds, one per place (see "sound
//! beds" below): each a long loop and a set of one-shots, and the
//! [`Schedule`] that says when the one-shots sound.

use std::f32::consts::{PI, TAU};

use crate::steps;

/// Sample rate. Low, like the picture; plenty for these sounds.
pub const RATE: u32 = 22_050;

fn samples(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

fn time(i: usize) -> f32 {
    i as f32 / RATE as f32
}

/// Deterministic white noise (xorshift64*), so sounds are reproducible.
struct Noise(u64);

impl Noise {
    fn new(seed: u64) -> Self {
        Noise(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }

    /// Uniform in `0..1`.
    fn unit(&mut self) -> f32 {
        (self.next() + 1.0) * 0.5
    }

    /// Uniform in `low..high`.
    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
}

/// One-pole low-pass filter.
struct LowPass {
    a: f32,
    y: f32,
}

impl LowPass {
    fn new(cutoff: f32) -> Self {
        LowPass {
            a: 1.0 - (-TAU * cutoff / RATE as f32).exp(),
            y: 0.0,
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

/// State-variable band-pass whose centre frequency can move every sample.
struct BandPass {
    low: f32,
    band: f32,
    damping: f32,
}

impl BandPass {
    /// `damping`: about 0.2 (narrow, ringing) to 1.5 (wide, breathy).
    fn new(damping: f32) -> Self {
        BandPass {
            low: 0.0,
            band: 0.0,
            damping,
        }
    }

    fn run(&mut self, x: f32, centre: f32) -> f32 {
        let f = 2.0 * (PI * centre.min(RATE as f32 / 6.0) / RATE as f32).sin();
        self.low += f * self.band;
        let high = x - self.low - self.damping * self.band;
        self.band += f * high;
        self.band
    }
}

/// A sine oscillator with a glide-friendly phase accumulator.
#[derive(Default)]
struct Osc {
    phase: f32,
}

impl Osc {
    fn sine(&mut self, freq: f32) -> f32 {
        self.phase = (self.phase + freq / RATE as f32).fract();
        (self.phase * TAU).sin()
    }

    fn saw(&mut self, freq: f32) -> f32 {
        self.phase = (self.phase + freq / RATE as f32).fract();
        self.phase * 2.0 - 1.0
    }
}

/// Exponential decay with time constant `tau` seconds.
fn decay(t: f32, tau: f32) -> f32 {
    (-t / tau).exp()
}

/// A smooth bump over `0..len` seconds (zero at both ends).
fn bell(t: f32, len: f32) -> f32 {
    if (0.0..len).contains(&t) {
        (PI * t / len).sin().powi(2)
    } else {
        0.0
    }
}

/// Mix `src` into `dst` starting at `at` seconds, scaled by `gain`.
fn mix_in(dst: &mut [f32], src: &[f32], at: f32, gain: f32) {
    let start = samples(at);
    for (d, s) in dst.iter_mut().skip(start).zip(src) {
        *d += s * gain;
    }
}

/// Feedback echo, for stone rooms.
fn echo(buf: &mut [f32], delay: f32, feedback: f32) {
    let d = samples(delay).max(1);
    for i in d..buf.len() {
        buf[i] += buf[i - d] * feedback;
    }
}

/// Scale to a common peak. Each sound's loudness in the game is then set in
/// one place, the mixer.
fn normalize(mut buf: Vec<f32>) -> Vec<f32> {
    let peak = buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        for s in &mut buf {
            *s *= 0.9 / peak;
        }
    }
    buf
}

/// Fade a one-shot's very ends, so it never clicks, then normalize it.
fn finish(mut buf: Vec<f32>) -> Vec<f32> {
    let fade = samples(0.003).min(buf.len() / 2);
    let len = buf.len();
    for i in 0..fade {
        let k = i as f32 / fade as f32;
        buf[i] *= k;
        buf[len - 1 - i] *= k;
    }
    normalize(buf)
}

/// Make a loop seamless by cross-fading its tail into its head.
fn seamless(mut buf: Vec<f32>, overlap: f32) -> Vec<f32> {
    let n = samples(overlap).min(buf.len() / 2);
    let len = buf.len() - n;
    for i in 0..n {
        let k = i as f32 / n as f32;
        buf[i] = buf[i] * k + buf[len + i] * (1.0 - k);
    }
    buf.truncate(len);
    buf
}

// --- the sounds ----------------------------------------------------------------

/// A footstep on stone: a soft thump, the body of the foot, a little grit.
/// `pitch` scales everything (1.0 = normal).
pub fn footstep(seed: u64, pitch: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut body, mut grit_lp) = (LowPass::new(700.0 * pitch), LowPass::new(2500.0));
    let mut osc = Osc::default();
    let buf = (0..samples(0.14))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let thump = osc.sine(62.0 * pitch * (1.0 + 0.6 * decay(t, 0.01))) * decay(t, 0.028);
            let grit = (n - grit_lp.run(n)) * decay(t, 0.045);
            0.9 * thump + 0.8 * body.run(n) * decay(t, 0.02) + 0.15 * grit
        })
        .collect();
    finish(buf)
}

/// Turning on the spot: a quiet swish of cloth.
pub fn turn(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut bp = BandPass::new(1.2);
    let len = 0.16;
    finish(
        (0..samples(len))
            .map(|i| bp.run(noise.next(), 1400.0) * bell(time(i), len))
            .collect(),
    )
}

/// Walking into a wall: a dull thud.
pub fn bump(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut lp = LowPass::new(300.0);
    let mut osc = Osc::default();
    finish(
        (0..samples(0.16))
            .map(|i| {
                let t = time(i);
                osc.sine(50.0) * decay(t, 0.05) + 0.8 * lp.run(noise.next()) * decay(t, 0.03)
            })
            .collect(),
    )
}

/// A blade cutting air: noise through a band-pass sweeping up and back.
fn whoosh(seed: u64, len: f32, low: f32, high: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut bp = BandPass::new(0.9);
    (0..samples(len))
        .map(|i| {
            let t = time(i);
            let sweep = (PI * t / len).sin().powf(1.5);
            bp.run(noise.next(), low + (high - low) * sweep) * bell(t, len)
        })
        .collect()
}

/// The player's swing.
pub fn swing(seed: u64) -> Vec<f32> {
    finish(whoosh(seed, 0.2, 500.0, 2700.0))
}

/// A zombie's blow that misses: lower and heavier than the player's swing.
pub fn whiff(seed: u64) -> Vec<f32> {
    finish(whoosh(seed, 0.26, 300.0, 1100.0))
}

/// The sword landing on bone and rags: a thump, a crunch and a crack.
pub fn hit(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut crunch, mut slap) = (BandPass::new(1.0), BandPass::new(0.7));
    let mut osc = Osc::default();
    let mut buf: Vec<f32> = (0..samples(0.24))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let thump = osc.sine(60.0 + 80.0 * decay(t, 0.015)) * decay(t, 0.035);
            0.9 * thump
                + 0.8 * slap.run(n, 1800.0) * decay(t, 0.012)
                + 0.6 * crunch.run(n, 900.0) * decay(t, 0.05)
        })
        .collect();
    // Bone cracks: tiny bright ringing clicks.
    for (k, (at, freq)) in [(0.0, 2600.0), (0.008, 3100.0), (0.017, 2300.0)]
        .into_iter()
        .enumerate()
    {
        let mut osc = Osc::default();
        let click: Vec<f32> = (0..samples(0.02))
            .map(|i| osc.sine(freq) * decay(time(i), 0.0025))
            .collect();
        mix_in(&mut buf, &click, at, 0.5 - k as f32 * 0.1);
    }
    finish(buf)
}

/// A blow that breaks a wind-up: heavier than a hit and unlike it. A deep
/// falling thud, a guard cracking, and a dull iron ring left hanging in the
/// stone, so a stagger is heard as well as seen.
pub fn stagger(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut body, mut crack) = (LowPass::new(650.0), BandPass::new(0.6));
    let mut osc = Osc::default();
    let mut buf: Vec<f32> = (0..samples(0.6))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let thud = osc.sine(48.0 + 70.0 * decay(t, 0.03)) * decay(t, 0.11);
            thud + 1.3 * body.run(n) * decay(t, 0.05) + 0.7 * crack.run(n, 2100.0) * decay(t, 0.008)
        })
        .collect();
    // The ring: low and inharmonic, a beat after the crack.
    mix_in(&mut buf, &chime(196.0, 0.5), 0.012, 0.3);
    mix_in(&mut buf, &chime(277.0, 0.4), 0.012, 0.18);
    echo(&mut buf, 0.08, 0.3);
    finish(buf)
}

/// A gauntlet's jab that meets nothing: a short, thick whoosh, lower than
/// a blade's (a fist and a forearm through the air).
pub fn fist_whoosh(seed: u64) -> Vec<f32> {
    finish(whoosh(seed, 0.15, 380.0, 1600.0))
}

/// The heavy double punch into the air: two fists at once, longer and
/// lower, with a push of air under it.
pub fn heavy_whoosh(seed: u64) -> Vec<f32> {
    let mut buf = whoosh(seed, 0.24, 260.0, 1150.0);
    let late = whoosh(seed ^ 0x9E37, 0.2, 300.0, 1300.0);
    mix_in(&mut buf, &late, 0.015, 0.8);
    let mut noise = Noise::new(seed ^ 0x51);
    let mut lp = LowPass::new(180.0);
    for (i, s) in buf.iter_mut().enumerate() {
        *s += 1.6 * lp.run(noise.next()) * bell(time(i), 0.22);
    }
    finish(buf)
}

/// Iron knuckles on stone: a hard knock with a bright crack in it, the
/// stone's dull answer, and a little grit.
pub fn knuckles(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut grit, mut knock) = (LowPass::new(3500.0), BandPass::new(0.5));
    let mut osc = Osc::default();
    let mut buf: Vec<f32> = (0..samples(0.16))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let thud = osc.sine(85.0 + 60.0 * decay(t, 0.006)) * decay(t, 0.03);
            let crack = knock.run(n, 2600.0) * decay(t, 0.004);
            let dust = (n - grit.run(n)) * decay(t, 0.025);
            0.8 * thud + 1.1 * crack + 0.25 * dust
        })
        .collect();
    echo(&mut buf, 0.045, 0.18);
    finish(buf)
}

/// Both fists on stone: two knocks a hair apart, deeper, the stone ringing
/// dully after.
pub fn heavy_knuckles(seed: u64) -> Vec<f32> {
    let mut buf = vec![0.0; samples(0.4)];
    mix_in(&mut buf, &knuckles(seed), 0.0, 1.0);
    mix_in(&mut buf, &knuckles(seed ^ 0x77), 0.006, 0.8);
    let mut osc = Osc::default();
    let body: Vec<f32> = (0..samples(0.3))
        .map(|i| {
            let t = time(i);
            osc.sine(52.0 + 40.0 * decay(t, 0.02)) * decay(t, 0.08)
        })
        .collect();
    mix_in(&mut buf, &body, 0.0, 0.9);
    mix_in(&mut buf, &chime(150.0, 0.3), 0.004, 0.12);
    echo(&mut buf, 0.07, 0.25);
    finish(buf)
}

/// A gauntlet landing on a creature: a meaty smack, iron behind it, and a
/// short thump of the body taking it.
pub fn smack(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut slap, mut flesh) = (BandPass::new(0.8), LowPass::new(900.0));
    let mut osc = Osc::default();
    let mut buf: Vec<f32> = (0..samples(0.2))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let thump = osc.sine(95.0 + 70.0 * decay(t, 0.01)) * decay(t, 0.04);
            0.9 * thump
                + 0.9 * slap.run(n, 1300.0) * decay(t, 0.008)
                + 0.5 * flesh.run(n) * decay(t, 0.03)
        })
        .collect();
    // The iron of the knuckles: one dull tick.
    let mut tick = Osc::default();
    let iron: Vec<f32> = (0..samples(0.03))
        .map(|i| tick.sine(1900.0) * decay(time(i), 0.004))
        .collect();
    mix_in(&mut buf, &iron, 0.0, 0.3);
    finish(buf)
}

/// The heavy double punch landing: both fists at once, a deep thud that
/// carries, the body driven back, and a dull ring of iron left hanging.
pub fn heavy_smack(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut slap, mut body) = (BandPass::new(0.7), LowPass::new(500.0));
    let mut osc = Osc::default();
    let mut buf: Vec<f32> = (0..samples(0.55))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let thud = osc.sine(46.0 + 80.0 * decay(t, 0.025)) * decay(t, 0.12);
            thud + 1.0 * slap.run(n, 1100.0) * decay(t, 0.012) + 1.2 * body.run(n) * decay(t, 0.06)
        })
        .collect();
    mix_in(&mut buf, &smack(seed ^ 0x3C), 0.004, 0.6);
    mix_in(&mut buf, &chime(174.0, 0.45), 0.01, 0.2);
    mix_in(&mut buf, &chime(233.0, 0.35), 0.01, 0.12);
    echo(&mut buf, 0.085, 0.3);
    finish(buf)
}

/// Lightning fists: a crackle laid over a blow, a few sharp snaps with a
/// violet buzz under them.
pub fn fist_crackle(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(0.24)];
    for k in 0..4 {
        let at = k as f32 * 0.035 + 0.012 * noise.unit();
        let buzz = 700.0 + 500.0 * noise.unit();
        let s = snap(&mut noise, buzz, 0.07);
        mix_in(&mut buf, &s, at, 1.0 - 0.18 * k as f32);
    }
    finish(buf)
}

/// Changing weapons: one slides from the belt with a short scrape of metal
/// on leather, and settles into the grip with a soft knock.
pub fn swap(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut band = BandPass::new(0.5);
    let len = 0.14;
    let mut buf: Vec<f32> = (0..samples(0.3))
        .map(|i| {
            let t = time(i);
            band.run(noise.next(), 2400.0 + 2600.0 * (t / len).min(1.0)) * bell(t, len)
        })
        .collect();
    let mut osc = Osc::default();
    let knock: Vec<f32> = (0..samples(0.1))
        .map(|i| {
            let t = time(i);
            osc.sine(150.0 - 300.0 * t) * decay(t, 0.02)
        })
        .collect();
    mix_in(&mut buf, &knock, 0.13, 1.6);
    mix_in(&mut buf, &chime(1480.0, 0.15), 0.12, 0.08);
    finish(buf)
}

/// A zombie's blow landing on the player: heavier, lower, closer.
pub fn hurt(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut lp, mut crunch) = (LowPass::new(500.0), BandPass::new(1.0));
    let mut osc = Osc::default();
    finish(
        (0..samples(0.35))
            .map(|i| {
                let t = time(i);
                let n = noise.next();
                osc.sine(42.0 + 53.0 * decay(t, 0.02)) * decay(t, 0.07)
                    + 0.9 * lp.run(n) * decay(t, 0.06)
                    + 0.5 * crunch.run(n, 1200.0) * decay(t, 0.025)
            })
            .collect(),
    )
}

/// The zombie's tell before it strikes: a rasping groan that falls in pitch.
/// It lasts about as long as the wind-up, so you can react by ear.
pub fn groan(seed: u64) -> Vec<f32> {
    voice(seed, 0.55, 92.0, 0.8)
}

/// A dry, croaking voice: a sawtooth through two vowel-like resonances, with
/// wobble, breath and a little distortion.
fn voice(seed: u64, len: f32, base: f32, fall: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut jitter = LowPass::new(12.0);
    let (mut f1, mut f2) = (BandPass::new(0.35), BandPass::new(0.45));
    let mut breath = LowPass::new(1500.0);
    let mut osc = Osc::default();
    let buf = (0..samples(len))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let pitch = base * (1.0 - (1.0 - fall) * t / len)
                + 2.5 * (TAU * 5.5 * t).sin()
                + 30.0 * jitter.run(n);
            let saw = osc.saw(pitch.max(20.0));
            let raw = f1.run(saw, 520.0) + 0.6 * f2.run(saw, 1150.0) + 0.25 * breath.run(n);
            let env = (t / 0.06).min(1.0) * ((len - t) / 0.12).clamp(0.0, 1.0);
            let wobble = 1.0 + 0.15 * (TAU * 7.0 * t).sin();
            (raw * 2.5).tanh() * env * wobble
        })
        .collect();
    finish(buf)
}

/// A zombie noticing you: a hiss with a croak behind it.
pub fn notice(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut bp = BandPass::new(0.6);
    let len = 0.5;
    let mut buf: Vec<f32> = (0..samples(len))
        .map(|i| {
            let t = time(i);
            let env = (t / 0.03).min(1.0) * decay(t, 0.18);
            bp.run(noise.next(), 2800.0) * env * (1.0 + 0.3 * (TAU * 23.0 * t).sin())
        })
        .collect();
    let croak = voice(seed + 1, 0.3, 75.0, 0.85);
    mix_in(&mut buf, &croak, 0.12, 0.5);
    finish(buf)
}

/// A zombie shuffling a step: a scrape, then the foot coming down.
pub fn shuffle(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut bp = BandPass::new(0.8);
    let mut osc = Osc::default();
    let len = 0.3;
    finish(
        (0..samples(len))
            .map(|i| {
                let t = time(i);
                let drag = bell(t, 0.24) * (0.6 + 0.4 * (TAU * 18.0 * t).sin());
                let plant = if t > 0.2 {
                    osc.sine(70.0) * decay(t - 0.2, 0.025)
                } else {
                    0.0
                };
                bp.run(noise.next(), 650.0) * drag + 0.7 * plant
            })
            .collect(),
    )
}

/// A zombie falling apart: a thud, a rumble and a rattle of bones.
pub fn crumble(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut lp, mut rumble) = (LowPass::new(400.0), LowPass::new(250.0));
    let mut osc = Osc::default();
    let len = 0.75;
    let mut buf: Vec<f32> = (0..samples(len))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            osc.sine(45.0 + 30.0 * decay(t, 0.02)) * decay(t, 0.06)
                + 0.7 * lp.run(n) * decay(t, 0.08)
                + 0.5 * rumble.run(n) * decay(t, 0.25)
        })
        .collect();
    for _ in 0..14 {
        let u = noise.unit();
        let at = 0.03 + 0.6 * u.powf(1.6);
        let freq = 1400.0 + 2200.0 * noise.unit();
        let tau = 0.003 + 0.003 * noise.unit();
        let mut osc = Osc::default();
        let click: Vec<f32> = (0..samples(0.03))
            .map(|i| osc.sine(freq) * decay(time(i), tau))
            .collect();
        mix_in(
            &mut buf,
            &click,
            at,
            (0.3 + 0.5 * noise.unit()) * decay(at, 0.4),
        );
    }
    finish(buf)
}

/// The player dying: a low boom and a sinking minor third, echoing away.
pub fn death(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut lp = LowPass::new(180.0);
    let (mut boom, mut a, mut b) = (Osc::default(), Osc::default(), Osc::default());
    let len = 1.6;
    let mut buf: Vec<f32> = (0..samples(len))
        .map(|i| {
            let t = time(i);
            let sink = 1.0 - 0.18 * t / len;
            let drone = (a.sine(196.0 * sink) + b.sine(233.1 * sink))
                * (t / 0.2).min(1.0)
                * ((len - t) / 0.6).clamp(0.0, 1.0);
            boom.sine(48.0) * decay(t, 0.35)
                + 0.6 * lp.run(noise.next()) * decay(t, 0.5)
                + 0.25 * drone
        })
        .collect();
    echo(&mut buf, 0.18, 0.4);
    finish(buf)
}

/// Swinging without the energy for it: a short, tired breath.
pub fn breath(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut lp, mut bp) = (LowPass::new(1800.0), BandPass::new(1.4));
    let len = 0.35;
    finish(
        (0..samples(len))
            .map(|i| bp.run(lp.run(noise.next()), 900.0) * bell(time(i), len))
            .collect(),
    )
}

/// Through an arch: two level footsteps into a narrow passage, the second
/// softer, dulled, with the passage's quick slap of an echo.
pub fn through(seed: u64) -> Vec<f32> {
    let mut buf = vec![0.0; samples(0.7)];
    mix_in(&mut buf, &footstep(seed, 1.0), 0.0, 1.0);
    mix_in(&mut buf, &footstep(seed + 1, 0.96), 0.2, 0.6);
    let mut dull = LowPass::new(2500.0);
    for x in buf.iter_mut() {
        *x = dull.run(*x);
    }
    echo(&mut buf, 0.045, 0.25);
    finish(buf)
}

/// The draught through an arch, as you go: a rush of air.
pub fn draught(seed: u64) -> Vec<f32> {
    steps::now(swell(seed, 1.2, 180.0, 1400.0, 0.25))
}

/// The one note every arch sounds as you go through it, the same in every
/// place, under the place's own pitched draught: a low soft tone, an
/// octave over the hum of an arch's air where it stands.
pub const THRESHOLD_HZ: f32 = 110.0;

/// The threshold's note: one low tone, a breath of its octave and fifth
/// over it, swelling in and dying away slowly. No voice, no melody.
pub fn threshold(_seed: u64) -> Vec<f32> {
    let len = 2.2;
    let f = THRESHOLD_HZ;
    let mut buf = steps::now(tones(len, &[(f, 1.0), (f * 2.0, 0.22), (f * 3.0, 0.06)]));
    let n = buf.len() as f32;
    for (i, x) in buf.iter_mut().enumerate() {
        let t = i as f32 / n * len;
        let rise = (t / 0.45).min(1.0);
        let fall = (-(t - 0.45).max(0.0) / 0.6).exp();
        *x *= rise * rise * (3.0 - 2.0 * rise) * fall;
    }
    finish(buf)
}

/// An arch breathing where it stands, looped: air over a low steady tone,
/// slowly stirring, dull.
pub fn arch_air(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut air = Air::new(150.0, 900.0);
    let mut stir = Flutter::new(0.6, 0.25);
    let len = 4.0;
    let mut buf = looped(len, |_| air.run(noise.next()) * stir.run(noise.next()));
    hum(&mut buf, 55.0, 0, 0.05);
    hum(&mut buf, 82.5, 1, 0.03);
    let mut dull = LowPass::new(1200.0);
    // Once round to settle the filter on the loop's end, then for real, so
    // it carries straight on where the loop joins.
    for &x in &buf {
        dull.run(x);
    }
    for x in buf.iter_mut() {
        *x = dull.run(*x);
    }
    normalize(buf)
}

/// A torch burning, looped: sparse pops over a soft flutter.
pub fn crackle(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut flutter, mut pop_lp) = (LowPass::new(400.0), LowPass::new(3000.0));
    let (len, overlap) = (2.0, 0.2);
    let mut buf: Vec<f32> = (0..samples(len + overlap))
        .map(|i| {
            let t = time(i);
            0.15 * flutter.run(noise.next()) * (1.0 + 0.5 * (TAU * 3.0 * t).sin())
        })
        .collect();
    for _ in 0..40 {
        let at = noise.unit() * (len + overlap - 0.02);
        let (gain, tau) = (0.2 + 0.8 * noise.unit(), 0.001 + 0.002 * noise.unit());
        let pop: Vec<f32> = (0..samples(0.015))
            .map(|i| {
                let n = noise.next();
                (n - pop_lp.run(n)) * decay(time(i), tau)
            })
            .collect();
        mix_in(&mut buf, &pop, at, gain);
    }
    normalize(seamless(buf, overlap))
}

/// A struck bell: a few inharmonic partials, each fading at its own pace.
fn chime(freq: f32, len: f32) -> Vec<f32> {
    const PARTIALS: [(f32, f32, f32); 4] = [
        (1.0, 1.0, 0.9),
        (2.0, 0.45, 0.5),
        (2.76, 0.3, 0.3),
        (5.4, 0.12, 0.12),
    ];
    (0..samples(len))
        .map(|i| {
            let t = time(i);
            let attack = (t / 0.004).min(1.0);
            PARTIALS
                .iter()
                .map(|&(ratio, gain, tau)| (TAU * freq * ratio * t).sin() * gain * decay(t, tau))
                .sum::<f32>()
                * attack
        })
        .collect()
}

/// Levelling up: four bells rising, ringing in the stone.
pub fn level_up(_seed: u64) -> Vec<f32> {
    let mut buf = vec![0.0; samples(1.6)];
    for (k, freq) in [392.0, 523.25, 659.25, 783.99].into_iter().enumerate() {
        mix_in(
            &mut buf,
            &chime(freq, 1.2),
            k as f32 * 0.09,
            1.0 - 0.1 * k as f32,
        );
    }
    echo(&mut buf, 0.13, 0.3);
    finish(buf)
}

/// Taking an ability: one low, warm bell.
pub fn perk(_seed: u64) -> Vec<f32> {
    let mut buf = chime(261.63, 0.9);
    let fifth = chime(392.0, 0.7);
    mix_in(&mut buf, &fifth, 0.0, 0.4);
    echo(&mut buf, 0.11, 0.25);
    finish(buf)
}

/// One small coin: a bright, short metallic ping.
fn ping(freq: f32) -> Vec<f32> {
    (0..samples(0.25))
        .map(|i| {
            let t = time(i);
            let attack = (t / 0.002).min(1.0);
            ((TAU * freq * t).sin() + 0.5 * (TAU * freq * 2.71 * t).sin() * decay(t, 0.04))
                * decay(t, 0.07)
                * attack
        })
        .collect()
}

/// Picking up gold: two coins chinking together.
pub fn coins(_seed: u64) -> Vec<f32> {
    let mut buf = vec![0.0; samples(0.4)];
    mix_in(&mut buf, &ping(2637.0), 0.0, 1.0);
    mix_in(&mut buf, &ping(3136.0), 0.07, 0.8);
    finish(buf)
}

/// Picking up an item: two soft bells, rising.
pub fn pickup(_seed: u64) -> Vec<f32> {
    let mut buf = vec![0.0; samples(0.7)];
    mix_in(&mut buf, &chime(587.33, 0.5), 0.0, 0.8);
    mix_in(&mut buf, &chime(880.0, 0.5), 0.1, 0.7);
    finish(buf)
}

/// Gold spilling from a kill: a scatter of coins hitting stone.
pub fn coin_drop(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(0.6)];
    for k in 0..6 {
        let at = 0.03 + k as f32 * 0.06 + (noise.next() * 0.02).abs();
        let freq = 2200.0 + 900.0 * noise.next().abs();
        mix_in(&mut buf, &ping(freq), at, 1.0 - 0.13 * k as f32);
    }
    finish(buf)
}

/// One electric snap: a click of bright noise with a quick buzzing tail.
fn snap(noise: &mut Noise, buzz: f32, len: f32) -> Vec<f32> {
    let (mut osc, mut lp) = (Osc::default(), LowPass::new(5000.0));
    (0..samples(len))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let click = (n - lp.run(n)) * decay(t, 0.006);
            let hum = osc.saw(buzz * (1.0 + 0.3 * noise.next())) * decay(t, len * 0.35);
            click + 0.35 * hum
        })
        .collect()
}

/// Spark: a faint flurry of little snaps.
pub fn spark(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(0.5)];
    for k in 0..5 {
        let at = k as f32 * 0.075 + 0.01 * noise.unit();
        let buzz = 900.0 + 400.0 * noise.unit();
        let s = snap(&mut noise, buzz, 0.06);
        mix_in(&mut buf, &s, at, 1.0 - 0.12 * k as f32);
    }
    finish(buf)
}

/// Chain lightning: a buzzing arc that leaps, crackling, from body to body.
pub fn chain(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let len = 0.7;
    let (mut osc, mut band) = (Osc::default(), BandPass::new(0.4));
    let mut buf: Vec<f32> = (0..samples(len))
        .map(|i| {
            let t = time(i);
            // The buzz stutters on and off as the arc jumps.
            let gate = if (t * 14.0).fract() < 0.7 { 1.0 } else { 0.25 };
            let raw = osc.saw(110.0 + 30.0 * (TAU * 9.0 * t).sin()) + 0.6 * noise.next();
            band.run(raw, 1800.0 + 900.0 * (TAU * 5.0 * t).sin()) * gate * decay(t, 0.3)
        })
        .collect();
    for k in 0..4 {
        let s = snap(&mut noise, 600.0, 0.08);
        mix_in(&mut buf, &s, 0.02 + k as f32 * 0.12, 1.2);
    }
    finish(buf)
}

/// Lightning bolt: a hard crack and a short rumble down the corridor.
pub fn bolt(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut hp_lp, mut rumble) = (LowPass::new(3000.0), LowPass::new(160.0));
    let mut buf: Vec<f32> = (0..samples(0.9))
        .map(|i| {
            let t = time(i);
            let n = noise.next();
            let crack = (n - hp_lp.run(n)) * decay(t, 0.03);
            let low = rumble.run(noise.next()) * 6.0 * bell(t, 0.8);
            crack + low
        })
        .collect();
    echo(&mut buf, 0.09, 0.3);
    finish(buf)
}

/// A plucked string (Karplus-Strong): a delay line of noise, averaged as
/// it recirculates, rings at `freq` and dulls as it fades.
fn pluck(noise: &mut Noise, freq: f32, len: f32, damping: f32) -> Vec<f32> {
    let period = (RATE as f32 / freq) as usize;
    let mut line: Vec<f32> = (0..period).map(|_| noise.next()).collect();
    (0..samples(len))
        .map(|i| {
            let k = i % period;
            let next = line[(k + 1) % period];
            let out = line[k];
            line[k] = (out + next) * 0.5 * damping;
            out
        })
        .collect()
}

/// Loosing an arrow: the bowstring's low twang and the hiss of the shaft
/// leaving.
pub fn twang(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = pluck(&mut noise, 98.0, 0.45, 0.996);
    let mut band = BandPass::new(1.0);
    let hiss: Vec<f32> = (0..samples(0.18))
        .map(|i| {
            let t = time(i);
            band.run(noise.next(), 2500.0 + 3000.0 * t) * bell(t, 0.18)
        })
        .collect();
    mix_in(&mut buf, &hiss, 0.01, 0.5);
    finish(buf)
}

/// An arrow striking stone: a hard wooden knock and a short rattle.
pub fn thunk(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut osc, mut band) = (Osc::default(), BandPass::new(0.5));
    let mut buf: Vec<f32> = (0..samples(0.3))
        .map(|i| {
            let t = time(i);
            let knock = osc.sine(320.0 - 200.0 * t) * decay(t, 0.025);
            let crack = band.run(noise.next(), 1600.0) * decay(t, 0.012);
            knock + 0.8 * crack
        })
        .collect();
    echo(&mut buf, 0.07, 0.25);
    finish(buf)
}

/// A spent arrow skittering along the floor.
pub fn clatter(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(0.4)];
    for k in 0..4 {
        let mut band = BandPass::new(0.4);
        let centre = 1400.0 + 500.0 * noise.unit();
        let tap: Vec<f32> = (0..samples(0.05))
            .map(|i| band.run(noise.next(), centre) * decay(time(i), 0.01))
            .collect();
        mix_in(&mut buf, &tap, 0.02 + k as f32 * 0.07, 1.0 - 0.2 * k as f32);
    }
    finish(buf)
}

/// Reaching for an arrow and finding none: fingers brushing an empty
/// quiver, two dry clicks.
pub fn empty_quiver(_seed: u64) -> Vec<f32> {
    let click: Vec<f32> = (0..samples(0.06))
        .map(|i| {
            let t = time(i);
            (TAU * 900.0 * t).sin() * decay(t, 0.012) + (TAU * 1700.0 * t).sin() * decay(t, 0.006)
        })
        .collect();
    let mut buf = vec![0.0; samples(0.16)];
    mix_in(&mut buf, &click, 0.0, 1.0);
    mix_in(&mut buf, &click, 0.07, 0.7);
    finish(buf)
}

/// The psionic blade forming: a shimmering chord rising out of a hum,
/// each voice trembling a little.
pub fn conjure(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let len = 0.9;
    let mut voices: Vec<(Osc, f32, f32)> = [220.0, 330.0, 440.0, 660.0]
        .into_iter()
        .map(|f| (Osc::default(), f, noise.unit() * TAU))
        .collect();
    let buf = (0..samples(len))
        .map(|i| {
            let t = time(i);
            let rise = 1.0 + 0.25 * (t / len);
            let swell = (t / 0.35).min(1.0) * decay((t - 0.35).max(0.0), 0.3);
            voices
                .iter_mut()
                .enumerate()
                .map(|(k, (osc, f, ph))| {
                    let wobble = 1.0 + 0.008 * (TAU * 6.0 * t + *ph).sin();
                    osc.sine(*f * rise * wobble) / (1.0 + k as f32 * 0.6)
                })
                .sum::<f32>()
                * swell
        })
        .collect();
    finish(buf)
}

/// The psionic blade coming apart: glassy chimes falling away.
pub fn shatter(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(0.9)];
    for k in 0..6 {
        let freq = 2400.0 - 260.0 * k as f32 + 120.0 * noise.next();
        mix_in(&mut buf, &ping(freq), k as f32 * 0.06, 0.9 - 0.1 * k as f32);
    }
    echo(&mut buf, 0.11, 0.3);
    finish(buf)
}

/// A magic hammer leaving the hand: a low, fluttering whirr as it tumbles.
pub fn whirr(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut band = BandPass::new(0.9);
    let buf = (0..samples(0.45))
        .map(|i| {
            let t = time(i);
            let flutter = 0.5 + 0.5 * (TAU * 14.0 * t).sin();
            band.run(noise.next(), 500.0 + 300.0 * flutter) * flutter * bell(t, 0.45)
        })
        .collect();
    finish(buf)
}

/// THWACK: a hammer's blow, a heavy thud with a ringing clang on top.
pub fn thwack(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut osc, mut lp) = (Osc::default(), LowPass::new(900.0));
    let mut buf: Vec<f32> = (0..samples(0.5))
        .map(|i| {
            let t = time(i);
            let thud = osc.sine(110.0 - 50.0 * t) * decay(t, 0.06);
            let crunch = lp.run(noise.next()) * decay(t, 0.02) * 2.0;
            thud + crunch
        })
        .collect();
    let clang = chime(740.0, 0.45);
    mix_in(&mut buf, &clang, 0.0, 0.5);
    echo(&mut buf, 0.09, 0.25);
    finish(buf)
}

/// A hammer slapping back into the palm.
pub fn catch(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut lp = LowPass::new(1400.0);
    let mut buf: Vec<f32> = (0..samples(0.2))
        .map(|i| lp.run(noise.next()) * decay(time(i), 0.015))
        .collect();
    mix_in(&mut buf, &chime(520.0, 0.15), 0.0, 0.15);
    finish(buf)
}

/// One barrage spark leaving the hand: a tiny bright zip.
pub fn zip(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut osc = Osc::default();
    let buf = (0..samples(0.11))
        .map(|i| {
            let t = time(i);
            let sweep = 2600.0 - 9000.0 * t;
            (osc.saw(sweep.max(400.0)) * 0.6 + 0.4 * noise.next()) * decay(t, 0.03)
        })
        .collect();
    finish(buf)
}

/// A spell with nothing to strike: a dry little fizz.
pub fn fizzle(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut band = BandPass::new(1.2);
    let buf = (0..samples(0.25))
        .map(|i| {
            let t = time(i);
            band.run(noise.next(), 3000.0 - 6000.0 * t) * bell(t, 0.25)
        })
        .collect();
    finish(buf)
}

// --- sound beds ------------------------------------------------------------------
//
// Every place has a bed of its own: one long loop (its air and its tone, held
// steady so the join is never heard) and a few kinds of one-shots (drips,
// creaks, gusts) that the game plays at random moments (see [`Schedule`]), so
// nothing comes round on a beat. Air, water, stone, timber, metal, fire and
// tone only. No bed has a voice in it or anything shaped like one: no breath,
// no pitch that falls like a sigh, no resonance that wanders where a mouth's
// would. Air here is always noise between fixed, gentle slopes, and every
// tone holds its pitch.

/// A place's sound bed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bed {
    /// Open sky over sandstone and a pool.
    Ruins,
    /// Sealed, dry and still.
    Tombs,
    /// Cold stone and slow drips.
    Crypt,
    /// Wet tunnels.
    Catacombs,
    /// Cold halls and a thin draught.
    Haunted,
    /// Old timber and wind through the gaps.
    Keep,
    /// Hot rock.
    Ember,
    /// The sanctum and the dream rooms.
    Sanctum,
}

impl Bed {
    pub const ALL: [Bed; 8] = [
        Bed::Ruins,
        Bed::Tombs,
        Bed::Crypt,
        Bed::Catacombs,
        Bed::Haunted,
        Bed::Keep,
        Bed::Ember,
        Bed::Sanctum,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Bed::Ruins => "ruins",
            Bed::Tombs => "tombs",
            Bed::Crypt => "crypt",
            Bed::Catacombs => "catacombs",
            Bed::Haunted => "haunted",
            Bed::Keep => "keep",
            Bed::Ember => "ember",
            Bed::Sanctum => "sanctum",
        }
    }

    /// Seconds of loop. Each is long, and no two are alike.
    fn secs(self) -> f32 {
        match self {
            Bed::Ruins => 26.0,
            Bed::Tombs => 28.0,
            Bed::Crypt => 24.0,
            Bed::Catacombs => 30.0,
            Bed::Haunted => 27.0,
            Bed::Keep => 25.0,
            Bed::Ember => 29.0,
            Bed::Sanctum => 32.0,
        }
    }

    fn seed(self) -> u64 {
        1000 + 100 * self as u64
    }

    /// The loop's loudness in the game wanders a little (within 2 dB),
    /// slowly and with no period at all: from one random level to the next
    /// every few seconds, smoothly. So the loop is not heard coming round.
    /// `t`: seconds the bed has played.
    pub fn drift(self, t: f32) -> f32 {
        const STEP: f32 = 7.0;
        let level = |k: f32| Noise::new(self.seed() * 65_537 + k as u64).next();
        let (k, u) = ((t / STEP).floor(), (t / STEP).fract());
        let ease = u * u * (3.0 - 2.0 * u);
        1.0 + 0.2 * (level(k) + (level(k + 1.0) - level(k)) * ease)
    }
}

/// A bed as synthesized: its loop and its one-shots.
pub struct BedSound {
    /// The continuous layer, to be looped: [`BED_RMS`] loud.
    pub layer: Vec<f32>,
    pub cues: Vec<Cue>,
}

/// One kind of one-shot in a bed (a drip, a creak, a gust), played now and
/// then from somewhere around the listener.
pub struct Cue {
    pub name: &'static str,
    /// Variations of the sound, each peaking at 0.9. Where some are duller
    /// than others they run from the nearest to the farthest: a far one is
    /// likelier the farther off the sound is put.
    pub takes: Vec<Vec<f32>>,
    /// Seconds from one to the next: at least, at most.
    pub gap: (f32, f32),
    /// How the waits bunch: 1.0 spreads them evenly over `gap`; more favours
    /// short waits with a long one now and then.
    pub bunch: f32,
    /// Loudness, before distance (which does most of the varying): least,
    /// most.
    pub gain: (f32, f32),
    /// Playback speed (so pitch and length): least, most.
    pub speed: (f32, f32),
    /// How far off it sounds, in cells: nearest, farthest.
    pub distance: (f32, f32),
}

/// The loop's loudness (RMS) as synthesized; the mixer sets it in the game.
pub const BED_RMS: f32 = 0.18;
/// A loop's tail is cross-faded into its head over this long.
const BED_OVERLAP: f32 = 2.0;

/// Synthesize a bed. This takes a moment (a few hundredths of a second), and
/// a bed is a megabyte or more of samples, so the game makes each one ahead
/// of the step into its place, its loop and its one-shots apart
/// ([`bed_layer`], [`bed_cues`]), and lets it go afterwards: see the README.
pub fn bed(bed: Bed) -> BedSound {
    BedSound {
        layer: bed_layer(bed),
        cues: bed_cues(bed),
    }
}

/// [`bed`]'s loop alone.
pub fn bed_layer(bed: Bed) -> Vec<f32> {
    steps::now(bed_layer_steps(bed))
}

/// [`bed_layer`], made a stretch of samples a step (`steps.rs`): to the
/// very same samples.
pub async fn bed_layer_steps(bed: Bed) -> Vec<f32> {
    let seed = bed.seed();
    let layer = match bed {
        Bed::Ruins => ruins_layer(seed).await,
        Bed::Tombs => tombs_layer(seed).await,
        Bed::Crypt => crypt_layer(seed).await,
        Bed::Catacombs => catacombs_layer(seed).await,
        Bed::Haunted => haunted_layer(seed).await,
        Bed::Keep => keep_layer(seed).await,
        Bed::Ember => ember_layer(seed).await,
        Bed::Sanctum => sanctum_layer(seed).await,
    };
    level(layer, BED_RMS).await
}

/// [`bed`]'s one-shots alone.
pub fn bed_cues(bed: Bed) -> Vec<Cue> {
    steps::now(bed_cues_steps(bed))
}

/// [`bed_cues`], made a stretch of samples (or a short take) a step: to
/// the very same takes.
pub async fn bed_cues_steps(bed: Bed) -> Vec<Cue> {
    let seed = bed.seed();
    match bed {
        Bed::Ruins => ruins_cues(seed).await,
        Bed::Tombs => tombs_cues(seed).await,
        Bed::Crypt => crypt_cues(seed).await,
        Bed::Catacombs => catacombs_cues(seed).await,
        Bed::Haunted => haunted_cues(seed).await,
        Bed::Keep => keep_cues(seed).await,
        Bed::Ember => ember_cues(seed).await,
        Bed::Sanctum => sanctum_cues(seed).await,
    }
}

/// Samples made between two pauses in a bed's making: well under a
/// millisecond's work.
const SAMPLES_A_STEP: usize = 4096;

/// `(0..n).map(make).collect()`, a pause every [`SAMPLES_A_STEP`].
async fn made(n: usize, mut make: impl FnMut(usize) -> f32) -> Vec<f32> {
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        steps::tick(i, SAMPLES_A_STEP).await;
        out.push(make(i));
    }
    out
}

/// A take of each of `items`, made by `make`, a pause after each.
async fn each<I, Take: Future<Output = Vec<f32>>>(
    items: impl IntoIterator<Item = I>,
    mut make: impl FnMut(I) -> Take,
) -> Vec<Vec<f32>> {
    let mut takes = Vec::new();
    for item in items {
        takes.push(make(item).await);
        steps::pause().await;
    }
    takes
}

// The parts beds are made of.

/// Air: white noise between two gentle slopes (12 dB an octave on each
/// side), with no resonance to give it a pitch. About as loud whatever the
/// band.
struct Air {
    below: [LowPass; 2],
    above: [LowPass; 2],
    gain: f32,
}

impl Air {
    fn new(low: f32, high: f32) -> Self {
        Air {
            below: [LowPass::new(low), LowPass::new(low)],
            above: [LowPass::new(high), LowPass::new(high)],
            gain: (RATE as f32 * 0.5 / (high - low)).sqrt(),
        }
    }

    fn run(&mut self, n: f32) -> f32 {
        let mut x = n;
        for f in &mut self.below {
            x -= f.run(x);
        }
        for f in &mut self.above {
            x = f.run(x);
        }
        x * self.gain
    }
}

/// A rumble: air from the bottom of hearing up to `cutoff`. Nothing lies
/// under it: what cannot be heard would only wander about and eat headroom.
fn rumble(cutoff: f32) -> Air {
    Air::new(30.0, cutoff)
}

/// A slow, random wobble around 1.0, `depth` deep, changing about `rate`
/// times a second: air is never quite steady.
struct Flutter {
    lp: [LowPass; 2],
    gain: f32,
}

impl Flutter {
    fn new(rate: f32, depth: f32) -> Self {
        Flutter {
            lp: [LowPass::new(rate), LowPass::new(rate)],
            gain: depth * 2.4 / (rate / (RATE as f32 * 0.5)).sqrt(),
        }
    }

    fn run(&mut self, n: f32) -> f32 {
        let x = self.lp[0].run(n);
        (1.0 + self.gain * self.lp[1].run(x)).clamp(0.25, 1.75)
    }
}

/// A patter of tiny pulses, `rate` a second, each dying away over `tau`:
/// grains of sand, dry leaves.
struct Grains {
    chance: f32,
    fall: f32,
    level: f32,
}

impl Grains {
    fn new(rate: f32, tau: f32) -> Self {
        Grains {
            chance: rate / RATE as f32,
            fall: (-1.0 / (tau * RATE as f32)).exp(),
            level: 0.0,
        }
    }

    fn run(&mut self, noise: &mut Noise) -> f32 {
        self.level *= self.fall;
        if noise.unit() < self.chance {
            self.level = self.level.max(noise.unit());
        }
        self.level
    }
}

/// A swell's shape over `0..1`: up a little faster than down, zero at both
/// ends.
fn lean(u: f32) -> f32 {
    (PI * u.clamp(0.0, 1.0).powf(0.75)).sin().powi(2)
}

/// Run a whole buffer through a low-pass: how a sound dulls with distance
/// (a pause every [`SAMPLES_A_STEP`]).
async fn dull(buf: &mut [f32], cutoff: f32) {
    let mut lp = LowPass::new(cutoff);
    for (i, x) in buf.iter_mut().enumerate() {
        steps::tick(i, SAMPLES_A_STEP).await;
        *x = lp.run(*x);
    }
}

/// Fade out the last `secs` of a buffer, so an echo cut short ends in
/// silence.
fn tail(buf: &mut [f32], secs: f32) {
    let n = samples(secs).min(buf.len());
    let start = buf.len() - n;
    for (i, x) in buf[start..].iter_mut().enumerate() {
        *x *= 1.0 - i as f32 / n as f32;
    }
}

/// Make a loop of noise seamless: cross-fade its tail into its head at equal
/// power (the two are unrelated, so a straight cross-fade would dip).
async fn seamless_noise(mut buf: Vec<f32>, overlap: f32) -> Vec<f32> {
    let n = samples(overlap).min(buf.len() / 2);
    let len = buf.len() - n;
    for i in 0..n {
        steps::tick(i, SAMPLES_A_STEP).await;
        let a = i as f32 / n as f32 * PI / 2.0;
        buf[i] = buf[i] * a.sin() + buf[len + i] * a.cos();
    }
    buf.truncate(len);
    buf
}

/// `secs` of loop from a recipe for noise: steady stuff only, so the join
/// (and the loop coming round) is not heard.
fn looped(secs: f32, recipe: impl FnMut(usize) -> f32) -> Vec<f32> {
    steps::now(looped_steps(secs, recipe))
}

/// [`looped`], a pause every [`SAMPLES_A_STEP`].
async fn looped_steps(secs: f32, recipe: impl FnMut(usize) -> f32) -> Vec<f32> {
    seamless_noise(made(samples(secs + BED_OVERLAP), recipe).await, BED_OVERLAP).await
}

/// Add a steady tone to a loop, near `freq` but making whole turns over the
/// loop, so it joins itself exactly. `beats` more turns than that: a second
/// tone a few turns off the first beats against it that many times a loop.
fn hum(buf: &mut [f32], freq: f32, beats: i32, gain: f32) {
    steps::now(hum_steps(buf, freq, beats, gain));
}

/// [`hum`], a pause every [`SAMPLES_A_STEP`].
async fn hum_steps(buf: &mut [f32], freq: f32, beats: i32, gain: f32) {
    let len = buf.len() as f64;
    let turns = (freq as f64 * len / RATE as f64).round() + beats as f64;
    let (sin_w, cos_w) = (std::f64::consts::TAU * turns / len).sin_cos();
    // Start each tone somewhere of its own.
    let (mut s, mut c) = (freq as f64 * 0.37 + beats as f64).sin_cos();
    for (i, x) in buf.iter_mut().enumerate() {
        steps::tick(i, SAMPLES_A_STEP).await;
        *x += s as f32 * gain;
        (s, c) = (s * cos_w + c * sin_w, c * cos_w - s * sin_w);
    }
}

/// Steady tones laid over one another from a common start: each a
/// `(frequency, loudness)`. (A tone turns by the same step from sample to
/// sample, which costs far less than asking for a sine each time.)
async fn tones(len: f32, partials: &[(f32, f32)]) -> Vec<f32> {
    let mut buf = vec![0.0; samples(len)];
    for &(freq, gain) in partials {
        let (sin_w, cos_w) = (std::f64::consts::TAU * freq as f64 / RATE as f64).sin_cos();
        let (mut s, mut c) = (0.0f64, 1.0f64);
        for (i, x) in buf.iter_mut().enumerate() {
            steps::tick(i, SAMPLES_A_STEP).await;
            *x += s as f32 * gain;
            (s, c) = (s * cos_w + c * sin_w, c * cos_w - s * sin_w);
        }
    }
    buf
}

/// Scale to a loudness (RMS), short of clipping.
/// (Its sums run in the very order an iterator's would, so the loudness,
/// and so every sample, comes out to the bit the same made in steps.)
async fn level(mut buf: Vec<f32>, rms: f32) -> Vec<f32> {
    let mut squares = -0.0f32;
    for (i, x) in buf.iter().enumerate() {
        steps::tick(i, SAMPLES_A_STEP).await;
        squares += x * x;
    }
    let now = (squares / buf.len().max(1) as f32).sqrt();
    let mut peak = 0.0f32;
    for (i, s) in buf.iter().enumerate() {
        steps::tick(i, SAMPLES_A_STEP).await;
        peak = peak.max(s.abs());
    }
    if now > 0.0 {
        let k = (rms / now).min(0.95 / peak);
        for (i, s) in buf.iter_mut().enumerate() {
            steps::tick(i, SAMPLES_A_STEP).await;
            *s *= k;
        }
    }
    buf
}

/// A swell of air: a gust, a draught. Noise between `low` and `high`, a
/// little brighter at its height, coming up and dying away once over `len`.
/// It is slow and broad: most of `len` is spent near its height, so even
/// played fast it lasts far longer than any breath.
async fn swell(seed: u64, len: f32, low: f32, high: f32, bright: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut body = Air::new(low, high);
    let mut top = Air::new(high * 1.5, (high * 5.0).min(9500.0));
    let mut stir = Flutter::new(2.0, 0.15);
    finish(
        made(samples(len), |i| {
            let env = lean(time(i) / len).sqrt();
            let n = noise.next();
            (body.run(n) + bright * env * top.run(n)) * env * stir.run(noise.next())
        })
        .await,
    )
}

/// A water drip in a stone room: a plink and its echo, `delay` apart, duller
/// the farther off (`cutoff`). The plink drops to its pitch in a few
/// hundredths of a second and stays there: a drop's snap, nothing slower.
async fn drip(pitch: f32, delay: f32, feedback: f32, len: f32, cutoff: f32) -> Vec<f32> {
    let mut osc = Osc::default();
    let mut buf: Vec<f32> = made(samples(len), |i| {
        let t = time(i);
        osc.sine(pitch * (1.0 + 1.5 * decay(t, 0.008))) * decay(t, 0.05)
    })
    .await;
    echo(&mut buf, delay, feedback);
    dull(&mut buf, cutoff).await;
    tail(&mut buf, len * 0.3);
    finish(buf)
}

/// Metal struck: a few partials that share no harmony, so it rings like
/// iron, not like a note.
async fn clink(buf: &mut [f32], at: f32, base: f32, tau: f32, gain: f32) {
    const PARTIALS: [(f32, f32); 4] = [(1.0, 1.0), (1.47, 0.7), (2.09, 0.5), (2.93, 0.3)];
    let ring: Vec<f32> = made(samples(tau * 7.0), |i| {
        let t = time(i);
        PARTIALS
            .iter()
            .enumerate()
            .map(|(k, &(ratio, g))| {
                (TAU * base * ratio * t).sin() * g * decay(t, tau * (1.0 - 0.15 * k as f32))
            })
            .sum::<f32>()
    })
    .await;
    mix_in(buf, &ring, at, gain);
}

// Ruins: open sky. A light wind, steady; gusts, a dry rustle and the pool
// lapping come and go.

async fn ruins_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut wind, mut leaves) = (Air::new(140.0, 800.0), Air::new(2400.0, 7000.0));
    let mut stir = Flutter::new(0.8, 0.3);
    looped_steps(Bed::Ruins.secs(), |_| {
        wind.run(noise.next()) + 0.2 * leaves.run(noise.next()) * stir.run(noise.next())
    })
    .await
}

async fn ruins_cues(seed: u64) -> Vec<Cue> {
    vec![
        Cue {
            name: "gust",
            takes: vec![
                swell(seed + 1, 7.5, 150.0, 1000.0, 0.5).await,
                swell(seed + 2, 8.5, 130.0, 900.0, 0.35).await,
            ],
            gap: (10.0, 24.0),
            bunch: 1.0,
            gain: (0.45, 0.65),
            speed: (0.88, 1.12),
            distance: (3.0, 4.2),
        },
        Cue {
            name: "rustle",
            takes: each(0..3, |k| rustle(seed + 10 + k, 0.9 + 0.25 * k as f32)).await,
            gap: (5.0, 15.0),
            bunch: 1.5,
            gain: (0.45, 0.65),
            speed: (0.9, 1.2),
            distance: (3.0, 6.0),
        },
        Cue {
            name: "lap",
            takes: each(0..3, |k| lap(seed + 20 + k)).await,
            gap: (6.0, 17.0),
            bunch: 1.5,
            gain: (0.7, 1.0),
            speed: (0.9, 1.1),
            distance: (4.5, 7.0),
        },
    ]
}

/// Dry leaves and grass stirring: a patter of bright grains.
async fn rustle(seed: u64, len: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut air = Air::new(2600.0, 8000.0);
    let mut grains = Grains::new(140.0, 0.006);
    finish(
        made(samples(len), |i| {
            air.run(noise.next()) * grains.run(&mut noise) * lean(time(i) / len)
        })
        .await,
    )
}

/// Water lapping at stone, far off: a soft slap and a bubble or two.
async fn lap(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut slap = Air::new(300.0, 1200.0);
    let mut buf: Vec<f32> = made(samples(0.8), |i| {
        let t = time(i);
        slap.run(noise.next()) * (t / 0.012).min(1.0) * decay(t, 0.11)
    })
    .await;
    for _ in 0..2 + seed % 2 {
        let (at, pitch) = (noise.range(0.03, 0.4), noise.range(420.0, 760.0));
        let mut osc = Osc::default();
        let bubble: Vec<f32> = made(samples(0.09), |i| {
            let t = time(i);
            osc.sine(pitch * (1.0 + 0.7 * (t / 0.05).min(1.0))) * bell(t, 0.09)
        })
        .await;
        mix_in(&mut buf, &bubble, at, noise.range(0.2, 0.4));
    }
    dull(&mut buf, 1500.0).await;
    finish(buf)
}

// Tombs: dry and still. A very low tone in the air; sand trickles now and
// then, and the stone itself sounds, deep and rare.

async fn tombs_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut air, mut dry) = (rumble(90.0), Air::new(3500.0, 9000.0));
    let mut buf = looped_steps(Bed::Tombs.secs(), |_| {
        0.3 * air.run(noise.next()) + 0.2 * dry.run(noise.next())
    })
    .await;
    hum_steps(&mut buf, 41.2, 0, 0.5).await;
    hum_steps(&mut buf, 41.2, 2, 0.05).await;
    hum_steps(&mut buf, 61.8, 0, 0.25).await;
    hum_steps(&mut buf, 82.4, 0, 0.2).await;
    hum_steps(&mut buf, 82.4, -3, 0.03).await;
    hum_steps(&mut buf, 123.6, 0, 0.25).await;
    hum_steps(&mut buf, 164.8, 0, 0.15).await;
    hum_steps(&mut buf, 247.2, 0, 0.06).await;
    buf
}

async fn tombs_cues(seed: u64) -> Vec<Cue> {
    vec![
        Cue {
            name: "sand",
            takes: each(0..3, |k| sand(seed + 1 + k, 1.0 + 0.4 * k as f32)).await,
            gap: (6.0, 18.0),
            bunch: 1.5,
            gain: (0.35, 0.5),
            speed: (0.9, 1.15),
            distance: (3.0, 5.5),
        },
        Cue {
            name: "stone",
            takes: each([(10, 49.0), (11, 58.0)], |(k, base)| stone(seed + k, base)).await,
            gap: (22.0, 48.0),
            bunch: 1.0,
            gain: (0.8, 1.0),
            speed: (0.88, 1.08),
            distance: (3.0, 4.5),
        },
    ]
}

/// Sand running from a crack: a gritty hiss of grains that thins away.
async fn sand(seed: u64, len: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut air = Air::new(3400.0, 9500.0);
    let mut grains = Grains::new(320.0, 0.001);
    finish(
        made(samples(len), |i| {
            let t = time(i);
            let pour = (t / 0.08).min(1.0) * bell(t + len, 2.0 * len).powf(1.5);
            air.run(noise.next()) * grains.run(&mut noise) * pour
        })
        .await,
    )
}

/// Stone sounding somewhere deep: a low, slow ring with no harmony in it.
async fn stone(seed: u64, base: f32) -> Vec<f32> {
    const PARTIALS: [(f32, f32, f32); 4] = [
        (1.0, 1.0, 1.5),
        (1.52, 0.5, 1.1),
        (2.27, 0.25, 0.7),
        (3.31, 0.08, 0.4),
    ];
    let mut noise = Noise::new(seed);
    let mut thud = rumble(160.0);
    let mut buf: Vec<f32> = made(samples(4.5), |i| {
        let t = time(i);
        let ring: f32 = PARTIALS
            .iter()
            .map(|&(ratio, gain, tau)| (TAU * base * ratio * t).sin() * gain * decay(t, tau))
            .sum();
        let rise = (t / 0.2).min(1.0).powi(2);
        ring * rise + 0.3 * thud.run(noise.next()) * decay(t, 0.25)
    })
    .await;
    echo(&mut buf, 0.21, 0.3);
    tail(&mut buf, 1.5);
    finish(buf)
}

// Crypt: cold stone air and a faint low drone; single drips, slow, with a
// short echo.

async fn crypt_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut cold, mut thin) = (Air::new(100.0, 500.0), Air::new(3800.0, 9000.0));
    let mut buf = looped_steps(Bed::Crypt.secs(), |_| {
        cold.run(noise.next()) + 0.08 * thin.run(noise.next())
    })
    .await;
    hum_steps(&mut buf, 55.0, 0, 0.35).await;
    hum_steps(&mut buf, 55.0, 2, 0.06).await;
    hum_steps(&mut buf, 82.5, 0, 0.1).await;
    buf
}

async fn crypt_cues(_seed: u64) -> Vec<Cue> {
    vec![Cue {
        name: "drip",
        // From the nearest to the farthest, which is duller.
        takes: each(
            [
                (900.0, 0.09, 0.3, 0.6, 6000.0),
                (1180.0, 0.085, 0.28, 0.6, 5000.0),
                (760.0, 0.1, 0.32, 0.65, 3200.0),
                (1010.0, 0.095, 0.3, 0.6, 1800.0),
            ],
            |(pitch, delay, feedback, len, cutoff)| drip(pitch, delay, feedback, len, cutoff),
        )
        .await,
        gap: (4.0, 11.0),
        bunch: 1.0,
        gain: (0.4, 0.6),
        speed: (0.9, 1.12),
        distance: (3.0, 7.0),
    }]
}

// Catacombs: wetter. A low cave resonance and a trickle far off; drips at
// uneven intervals with long tails, and now and then one into water.

async fn catacombs_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let secs = Bed::Catacombs.secs();
    let water = trickle(&mut noise, secs + BED_OVERLAP, 22.0).await;
    let mut cave = Air::new(40.0, 300.0);
    // The cave's two resonances stay put, well below where a mouth's are.
    let (mut deep, mut hollow) = (BandPass::new(0.5), BandPass::new(0.6));
    let mut wet = Air::new(180.0, 1400.0);
    looped_steps(secs, |i| {
        let rumble = cave.run(noise.next());
        0.2 * deep.run(rumble, 95.0)
            + 0.14 * hollow.run(rumble, 143.0)
            + 0.15 * wet.run(noise.next())
            + 0.5 * water[i]
    })
    .await
}

/// Water running over stone a long way off: a scatter of tiny rising blips.
async fn trickle(noise: &mut Noise, secs: f32, rate: f32) -> Vec<f32> {
    let mut buf = vec![0.0; samples(secs)];
    for k in 0..(secs * rate) as usize {
        steps::tick(k, BLIPS_A_STEP).await;
        let at = noise.unit() * (secs - 0.1);
        let (pitch, tau) = (noise.range(1300.0, 3400.0), noise.range(0.004, 0.011));
        let (rise, gain) = (noise.range(0.1, 0.5), noise.range(0.3, 1.0));
        let len = tau * 5.0;
        let mut osc = Osc::default();
        let blip: Vec<f32> = (0..samples(len))
            .map(|i| {
                let t = time(i);
                osc.sine(pitch * (1.0 + rise * t / len)) * decay(t, tau) * (t / 0.001).min(1.0)
            })
            .collect();
        mix_in(&mut buf, &blip, at, gain);
    }
    dull(&mut buf, 2600.0).await;
    buf
}

/// A trickle's blips made between two pauses.
const BLIPS_A_STEP: usize = 32;

async fn catacombs_cues(seed: u64) -> Vec<Cue> {
    vec![
        Cue {
            name: "drip",
            // From the nearest to the farthest, which is duller.
            takes: each(
                [
                    (820.0, 0.17, 0.5, 1.4, 5500.0),
                    (1090.0, 0.16, 0.48, 1.4, 4500.0),
                    (690.0, 0.19, 0.52, 1.5, 3200.0),
                    (960.0, 0.18, 0.5, 1.4, 2200.0),
                    (1240.0, 0.15, 0.45, 1.3, 1600.0),
                ],
                |(pitch, delay, feedback, len, cutoff)| drip(pitch, delay, feedback, len, cutoff),
            )
            .await,
            gap: (1.3, 6.0),
            bunch: 2.0,
            gain: (0.4, 0.6),
            speed: (0.88, 1.15),
            distance: (3.0, 8.0),
        },
        Cue {
            name: "plop",
            takes: each(0..3, |k| plop(seed + 1 + k)).await,
            gap: (6.0, 16.0),
            bunch: 1.5,
            gain: (0.6, 0.85),
            speed: (0.9, 1.1),
            distance: (3.5, 7.0),
        },
    ]
}

/// A drop into standing water: a quick rising bubble, a speck of splash,
/// and the tunnel's echo.
async fn plop(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let pitch = noise.range(330.0, 520.0);
    let mut osc = Osc::default();
    let mut splash = Air::new(1500.0, 5000.0);
    let mut buf: Vec<f32> = made(samples(1.3), |i| {
        let t = time(i);
        let rise = 1.0 + 1.3 * (t / 0.06).min(1.0).powi(2);
        osc.sine(pitch * rise) * bell(t, 0.08) + 0.15 * splash.run(noise.next()) * decay(t, 0.02)
    })
    .await;
    echo(&mut buf, 0.19, 0.45);
    dull(&mut buf, 2200.0).await;
    tail(&mut buf, 0.4);
    finish(buf)
}

// Haunted halls: a thin cold draught and a glassy shimmer, barely there;
// the draught swells and sinks, and rarely iron sounds a long way off: a
// chain, something settling.

async fn haunted_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut draught, mut under) = (Air::new(1900.0, 6000.0), Air::new(60.0, 220.0));
    let mut buf = looped_steps(Bed::Haunted.secs(), |_| {
        draught.run(noise.next()) + 0.3 * under.run(noise.next())
    })
    .await;
    // The shimmer: pairs of very high tones a few turns apart, so each
    // comes and goes at its own slow pace. Their pitches hold still.
    for (freq, beats) in [(3187.0, 3), (4273.0, -4), (5119.0, 5), (6421.0, -7)] {
        hum_steps(&mut buf, freq, 0, 0.012).await;
        hum_steps(&mut buf, freq, beats, 0.01).await;
    }
    buf
}

async fn haunted_cues(seed: u64) -> Vec<Cue> {
    vec![
        Cue {
            name: "draught",
            takes: vec![
                swell(seed + 1, 9.0, 1500.0, 5500.0, 0.2).await,
                swell(seed + 2, 10.5, 1700.0, 5000.0, 0.15).await,
            ],
            gap: (9.0, 22.0),
            bunch: 1.0,
            gain: (0.28, 0.4),
            speed: (0.9, 1.12),
            distance: (3.0, 4.2),
        },
        Cue {
            name: "chain",
            takes: each(0..3, |k| chain_links(seed + 10 + k)).await,
            gap: (28.0, 60.0),
            bunch: 1.0,
            gain: (1.0, 1.4),
            speed: (0.9, 1.1),
            distance: (5.0, 8.0),
        },
        Cue {
            name: "iron",
            takes: each([(20, 290.0), (21, 345.0)], |(k, base)| iron(seed + k, base)).await,
            gap: (45.0, 90.0),
            bunch: 1.0,
            gain: (1.1, 1.6),
            speed: (0.9, 1.08),
            distance: (5.0, 8.0),
        },
    ]
}

/// A chain shifting far off: a handful of links knocking together.
async fn chain_links(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(1.8)];
    let mut at = 0.03;
    for k in 0..4 + seed % 3 {
        // Links of four sizes, their pitches a ratio apart and so never
        // evenly spaced: together they clatter, they do not make a chord.
        let size = ((k * 3 + seed) % 4) as i32;
        let base = 1700.0 * 1.13f32.powi(size) * noise.range(0.98, 1.02);
        let tau = noise.range(0.015, 0.04);
        clink(&mut buf, at, base, tau, noise.range(0.3, 1.0)).await;
        at += noise.range(0.05, 0.22);
    }
    dull(&mut buf, 3000.0).await;
    echo(&mut buf, 0.14, 0.35);
    tail(&mut buf, 0.5);
    finish(buf)
}

/// Old iron taking the cold: one dull knock that rings a moment. Its
/// partials are a bar's, sharing no harmony, so it has no pitch to speak
/// of.
async fn iron(seed: u64, base: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut knock = Air::new(80.0, 400.0);
    let mut buf: Vec<f32> = made(samples(1.8), |i| {
        0.5 * knock.run(noise.next()) * decay(time(i), 0.02)
    })
    .await;
    clink(&mut buf, 0.0, base, 0.22, 0.7).await;
    dull(&mut buf, 1400.0).await;
    echo(&mut buf, 0.17, 0.3);
    tail(&mut buf, 0.5);
    finish(buf)
}

// Fallen keep: a soft wind through the gaps; timbers creak and settle, the
// wind gusts, and rarely metal clinks far off.

async fn keep_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut gaps, mut high) = (Air::new(500.0, 2200.0), Air::new(3000.0, 7000.0));
    let mut under = rumble(100.0);
    let mut stir = Flutter::new(0.6, 0.3);
    looped_steps(Bed::Keep.secs(), |_| {
        gaps.run(noise.next())
            + 0.1 * high.run(noise.next()) * stir.run(noise.next())
            + 0.6 * under.run(noise.next())
    })
    .await
}

async fn keep_cues(seed: u64) -> Vec<Cue> {
    vec![
        Cue {
            name: "creak",
            takes: each(0..4, |k| creak(seed + 1 + k)).await,
            gap: (7.0, 20.0),
            bunch: 1.5,
            gain: (1.0, 1.4),
            speed: (0.88, 1.12),
            distance: (3.5, 6.5),
        },
        Cue {
            name: "settle",
            takes: each(0..3, |k| settle(seed + 10 + k)).await,
            gap: (14.0, 36.0),
            bunch: 1.0,
            gain: (0.8, 1.0),
            speed: (0.85, 1.1),
            distance: (3.0, 6.0),
        },
        Cue {
            name: "clink",
            takes: each(0..2, |k| far_clink(seed + 20 + k)).await,
            gap: (32.0, 70.0),
            bunch: 1.0,
            gain: (0.7, 1.0),
            speed: (0.92, 1.08),
            distance: (6.0, 8.0),
        },
        Cue {
            name: "gust",
            takes: vec![
                swell(seed + 30, 6.5, 500.0, 2400.0, 0.3).await,
                swell(seed + 31, 7.5, 450.0, 2000.0, 0.25).await,
            ],
            gap: (12.0, 28.0),
            bunch: 1.0,
            gain: (0.35, 0.5),
            speed: (0.9, 1.12),
            distance: (3.0, 4.2),
        },
    ]
}

/// A timber taking the strain: a soft knock as it gives, and a few dry
/// ticks of wood, unevenly spaced, each heard apart. The ticks are clicks,
/// high and dead: nothing in them rings long enough, low enough or evenly
/// enough to pass for a throat.
async fn creak(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let len = 1.1;
    let mut buf = vec![0.0; samples(len)];
    let (wood, knot) = (noise.range(900.0, 1300.0), noise.range(2100.0, 2900.0));
    let mut osc = Osc::default();
    let pitch = noise.range(120.0, 160.0);
    let knock: Vec<f32> = made(samples(0.12), |i| osc.sine(pitch) * decay(time(i), 0.02)).await;
    mix_in(&mut buf, &knock, 0.02, 0.5);
    let mut click = LowPass::new(4000.0);
    let mut at = 0.02;
    for _ in 0..4 + seed % 4 {
        if at > len - 0.25 {
            break;
        }
        let grain = noise.range(0.94, 1.06);
        let tick: Vec<f32> = made(samples(0.03), |i| {
            let t = time(i);
            let n = noise.next();
            (TAU * wood * grain * t).sin() * decay(t, 0.003)
                + 0.5 * (TAU * knot * grain * t).sin() * decay(t, 0.002)
                + 0.4 * (n - click.run(n)) * decay(t, 0.001)
        })
        .await;
        mix_in(&mut buf, &tick, at, noise.range(0.4, 1.0));
        at += noise.range(0.06, 0.15);
    }
    dull(&mut buf, 3500.0).await;
    echo(&mut buf, 0.07, 0.22);
    tail(&mut buf, 0.15);
    finish(buf)
}

/// A beam settling: a low knock, sometimes a second, in a stone room.
async fn settle(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(0.6)];
    let mut at = 0.0;
    for k in 0..1 + seed % 2 {
        let pitch = noise.range(85.0, 110.0);
        let (mut osc, mut body) = (Osc::default(), Air::new(150.0, 500.0));
        let knock: Vec<f32> = made(samples(0.25), |i| {
            let t = time(i);
            osc.sine(pitch * (1.0 + 0.3 * decay(t, 0.01))) * decay(t, 0.045)
                + 0.5 * body.run(noise.next()) * decay(t, 0.02)
        })
        .await;
        mix_in(&mut buf, &knock, at, 1.0 - 0.6 * k as f32);
        at += noise.range(0.11, 0.2);
    }
    echo(&mut buf, 0.09, 0.3);
    tail(&mut buf, 0.15);
    finish(buf)
}

/// Metal knocking on metal a long way off: one clink and its bounce.
async fn far_clink(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(1.0)];
    let base = noise.range(2100.0, 2700.0);
    clink(&mut buf, 0.0, base, 0.07, 1.0).await;
    clink(&mut buf, noise.range(0.09, 0.16), base * 1.02, 0.05, 0.35).await;
    dull(&mut buf, 2600.0).await;
    echo(&mut buf, 0.17, 0.4);
    tail(&mut buf, 0.3);
    finish(buf)
}

// Ember deep: a deep rumble and vents hissing, steady; the rumble swells
// slowly, a vent lets go, and cooling rock ticks and pops. (No fire: the
// torches crackle for themselves.)

async fn ember_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut deep, mut hiss) = (rumble(110.0), Air::new(4500.0, 9500.0));
    let mut stir = Flutter::new(1.5, 0.35);
    let mut buf = looped_steps(Bed::Ember.secs(), |_| {
        deep.run(noise.next()) + 0.12 * hiss.run(noise.next()) * stir.run(noise.next())
    })
    .await;
    hum_steps(&mut buf, 36.7, 0, 0.25).await;
    hum_steps(&mut buf, 36.7, 2, 0.06).await;
    hum_steps(&mut buf, 55.0, -3, 0.1).await;
    buf
}

async fn ember_cues(seed: u64) -> Vec<Cue> {
    vec![
        Cue {
            name: "swell",
            takes: vec![
                rumble_swell(seed + 1, 8.0, 44.0).await,
                rumble_swell(seed + 2, 9.0, 39.0).await,
            ],
            gap: (14.0, 30.0),
            bunch: 1.0,
            gain: (0.8, 1.0),
            speed: (0.9, 1.1),
            distance: (3.0, 4.0),
        },
        Cue {
            name: "vent",
            takes: vec![vent(seed + 10, 3.2).await, vent(seed + 11, 4.2).await],
            gap: (16.0, 38.0),
            bunch: 1.0,
            gain: (0.5, 0.7),
            speed: (0.9, 1.12),
            distance: (4.0, 7.0),
        },
        Cue {
            name: "tick",
            // Sharp ticks, then duller pops: the far ones.
            takes: each(0..5, |k| rock_tick(seed + 20 + k, k >= 3)).await,
            gap: (1.5, 7.0),
            bunch: 2.0,
            gain: (0.7, 1.1),
            speed: (0.85, 1.2),
            distance: (3.0, 7.0),
        },
    ]
}

/// The deep rumble rising and sinking once.
async fn rumble_swell(seed: u64, len: f32, pitch: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut deep = rumble(120.0);
    let mut osc = Osc::default();
    finish(
        made(samples(len), |i| {
            (deep.run(noise.next()) + 0.5 * osc.sine(pitch)) * lean(time(i) / len)
        })
        .await,
    )
}

/// A vent letting go: a knock as it opens and a burst of steam, loudest at
/// once, that sputters, then runs and thins. All of it sits far above any
/// voice, and it starts too sharply for a breath.
async fn vent(seed: u64, len: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let (mut hiss, mut knock) = (Air::new(4200.0, 9800.0), Air::new(200.0, 700.0));
    let mut sputter = Flutter::new(25.0, 0.6);
    finish(
        made(samples(len), |i| {
            let t = time(i);
            let spit = sputter.run(noise.next());
            // The sputter settles into a steady run.
            let steady = (t / 0.5).min(1.0);
            let steam = hiss.run(noise.next()) * (spit + (1.0 - spit) * steady);
            let burst = decay(t, len * 0.3) + 0.8 * decay(t, 0.1);
            steam * (t / 0.01).min(1.0) * burst + 0.6 * knock.run(noise.next()) * decay(t, 0.012)
        })
        .await,
    )
}

/// Rock cooling: one sharp tick (or two), or a duller pop.
async fn rock_tick(seed: u64, pop: bool) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut buf = vec![0.0; samples(0.4)];
    let mut click = LowPass::new(5000.0);
    let mut at = 0.0;
    for k in 0..1 + seed % 2 {
        let (pitch, tau) = if pop {
            (noise.range(380.0, 700.0), 0.01)
        } else {
            (noise.range(1400.0, 2900.0), 0.003)
        };
        let tick: Vec<f32> = made(samples(tau * 8.0), |i| {
            let t = time(i);
            let n = noise.next();
            (TAU * pitch * t).sin() * decay(t, tau) + 0.4 * (n - click.run(n)) * decay(t, 0.0008)
        })
        .await;
        mix_in(&mut buf, &tick, at, 1.0 - 0.5 * k as f32);
        at += noise.range(0.05, 0.14);
    }
    echo(&mut buf, 0.045, 0.2);
    tail(&mut buf, 0.15);
    finish(buf)
}

// The sanctum and the dream rooms: a slow, warm tone, steady; soft glints
// of glass above it, never in the same order, and now and then the tone
// swells.

async fn sanctum_layer(seed: u64) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut air = Air::new(80.0, 320.0);
    let mut buf = looped_steps(Bed::Sanctum.secs(), |_| 0.25 * air.run(noise.next())).await;
    // An open, warm chord low down, all of it under where a voice's
    // colour lies. Each tone has a quieter twin a few turns off, so it
    // swells and sinks a little at its own pace; none moves in pitch.
    for (freq, beats, gain) in [
        (73.42, 2, 0.5),
        (110.0, 3, 0.4),
        (146.83, 5, 0.2),
        (185.0, -4, 0.07),
    ] {
        hum_steps(&mut buf, freq, 0, gain).await;
        hum_steps(&mut buf, freq, beats, gain * 0.12).await;
    }
    buf
}

async fn sanctum_cues(seed: u64) -> Vec<Cue> {
    vec![
        Cue {
            name: "glint",
            // A whole-tone row: no key, so no tune.
            takes: vec![
                glint(587.33).await,
                glint(659.26).await,
                glint(739.99).await,
                glint(830.61).await,
                glint(932.33).await,
            ],
            gap: (6.0, 17.0),
            bunch: 1.5,
            gain: (0.32, 0.5),
            speed: (0.97, 1.03),
            distance: (3.5, 7.0),
        },
        Cue {
            name: "swell",
            takes: vec![
                warm_swell(seed + 1, 110.0).await,
                warm_swell(seed + 2, 98.0).await,
            ],
            gap: (18.0, 40.0),
            bunch: 1.0,
            gain: (0.7, 1.0),
            speed: (0.94, 1.06),
            distance: (3.0, 4.0),
        },
    ]
}

/// A soft tone of glass: it blooms slowly and rings away, with a twin a
/// hair off each partial so it shimmers. It holds its pitch.
async fn glint(freq: f32) -> Vec<f32> {
    const PARTIALS: [(f32, f32); 3] = [(1.0, 1.0), (2.76, 0.22), (5.4, 0.05)];
    let partials: Vec<(f32, f32)> = PARTIALS
        .iter()
        .flat_map(|&(ratio, gain)| [(freq * ratio, gain), (freq * ratio + 1.3, 0.6 * gain)])
        .collect();
    let mut buf = tones(3.6, &partials).await;
    for (i, x) in buf.iter_mut().enumerate() {
        steps::tick(i, SAMPLES_A_STEP).await;
        let t = time(i);
        let bloom = (PI / 2.0 * (t / 0.4).min(1.0)).sin().powi(2);
        *x *= bloom * decay(t, 1.1);
    }
    tail(&mut buf, 1.2);
    finish(buf)
}

/// The warm tone swelling once: a low fifth, in and out.
async fn warm_swell(seed: u64, freq: f32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut air = Air::new(80.0, 320.0);
    let len = 7.5;
    let mut buf = tones(len, &[(freq, 1.0), (freq * 1.5, 0.5), (freq * 2.0, 0.25)]).await;
    for (i, x) in buf.iter_mut().enumerate() {
        steps::tick(i, SAMPLES_A_STEP).await;
        *x = (*x + 0.15 * air.run(noise.next())) * lean(time(i) / len);
    }
    finish(buf)
}

// When the one-shots sound.

/// One one-shot to play now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// Which cue, and which of its takes.
    pub cue: usize,
    pub take: usize,
    pub gain: f32,
    pub speed: f32,
    /// Where it comes from: an angle around the listener (radians) and how
    /// far off (cells).
    pub bearing: f32,
    pub distance: f32,
    /// How long it sounds at that speed.
    pub secs: f32,
}

/// Decides when a bed's one-shots sound: each cue at random intervals within
/// its `gap`, never the same take twice running, never more than
/// [`Schedule::MAX_SOUNDING`] at once and never two starting together.
pub struct Schedule {
    noise: Noise,
    plans: Vec<Plan>,
    /// When each one-shot now sounding ends.
    sounding: Vec<f32>,
    now: f32,
    /// No start before this.
    clear_at: f32,
}

struct Plan {
    gap: (f32, f32),
    bunch: f32,
    gain: (f32, f32),
    speed: (f32, f32),
    distance: (f32, f32),
    /// Each take's length in seconds.
    lens: Vec<f32>,
    next: f32,
    last_take: usize,
}

impl Schedule {
    /// One-shots that may sound at once.
    pub const MAX_SOUNDING: usize = 2;
    /// Seconds between any two starts.
    pub const SPACING: f32 = 0.35;

    pub fn new(cues: &[Cue], seed: u64) -> Self {
        let mut noise = Noise::new(seed);
        let plans = cues
            .iter()
            .map(|cue| Plan {
                gap: cue.gap,
                bunch: cue.bunch,
                gain: cue.gain,
                speed: cue.speed,
                distance: cue.distance,
                lens: cue
                    .takes
                    .iter()
                    .map(|take| take.len() as f32 / RATE as f32)
                    .collect(),
                // A bed opens on its air alone: the first of each comes
                // part of a wait in.
                next: noise.range(0.3 * cue.gap.0, 0.7 * cue.gap.1),
                last_take: usize::MAX,
            })
            .collect();
        Schedule {
            noise,
            plans,
            sounding: Vec::new(),
            now: 0.0,
            clear_at: 0.0,
        }
    }

    /// How many one-shots are sounding.
    pub fn sounding(&self) -> usize {
        self.sounding.len()
    }

    /// `dt` seconds on: the one-shot to start now, if any (one at most).
    pub fn advance(&mut self, dt: f32) -> Option<Shot> {
        self.now += dt;
        let now = self.now;
        self.sounding.retain(|&end| end > now);
        let (cue, plan) = self
            .plans
            .iter_mut()
            .enumerate()
            .filter(|(_, plan)| plan.next <= now)
            .min_by(|a, b| a.1.next.total_cmp(&b.1.next))?;
        let noise = &mut self.noise;
        if now < self.clear_at || self.sounding.len() >= Self::MAX_SOUNDING {
            // Not on top of the others: try again shortly.
            plan.next = now + noise.range(0.3, 1.2);
            return None;
        }
        // How far off, from nearest (0) to farthest (1). The takes run the
        // same way, so the far ones are the dull ones, give or take.
        let far = noise.unit();
        let takes = plan.lens.len();
        let near_take = (far + noise.range(-0.3, 0.3)).clamp(0.0, 0.999) * takes as f32;
        let mut take = near_take as usize;
        if take == plan.last_take {
            take = (take + 1) % takes;
        }
        plan.last_take = take;
        let speed = noise.range(plan.speed.0, plan.speed.1);
        let shot = Shot {
            cue,
            take,
            gain: noise.range(plan.gain.0, plan.gain.1),
            speed,
            bearing: noise.range(0.0, TAU),
            distance: plan.distance.0 + (plan.distance.1 - plan.distance.0) * far,
            secs: plan.lens[take] / speed,
        };
        let wait = noise.unit().powf(plan.bunch);
        plan.next = now + plan.gap.0 + (plan.gap.1 - plan.gap.0) * wait;
        self.sounding.push(now + shot.secs);
        self.clear_at = now + Self::SPACING;
        Some(shot)
    }
}

/// Wrap samples as a 16-bit mono PCM WAV file.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    pcm(1, samples.len(), samples.iter().copied())
}

/// [`wav`], a stretch of samples a step (`steps.rs`): to the very same
/// bytes.
pub async fn wav_steps(samples: &[f32]) -> Vec<u8> {
    let mut out = pcm_header(1, samples.len());
    for (i, &s) in samples.iter().enumerate() {
        steps::tick(i, 4 * SAMPLES_A_STEP).await;
        out.extend_from_slice(&pcm16(s));
    }
    out
}

/// Wrap two channels as a 16-bit stereo PCM WAV file (the shorter channel
/// sets the length).
pub fn wav_stereo(left: &[f32], right: &[f32]) -> Vec<u8> {
    let frames = left.len().min(right.len());
    pcm(
        2,
        frames,
        left.iter().zip(right).flat_map(|(l, r)| [*l, *r]),
    )
}

fn pcm(channels: u16, frames: usize, samples: impl Iterator<Item = f32>) -> Vec<u8> {
    let mut out = pcm_header(channels, frames);
    for s in samples.take(frames * channels as usize) {
        out.extend_from_slice(&pcm16(s));
    }
    out
}

/// A sample as 16 bits.
fn pcm16(s: f32) -> [u8; 2] {
    ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()
}

/// A WAV file's header, room made for its samples.
fn pcm_header(channels: u16, frames: usize) -> Vec<u8> {
    let frame = channels as u32 * 2;
    let data_len = frames as u32 * frame;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * frame).to_le_bytes()); // bytes per second
    out.extend_from_slice(&(frame as u16).to_le_bytes()); // bytes per frame
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out
}

/// Every sound by name, for the game and for auditioning.
pub fn all() -> Vec<(&'static str, Vec<f32>)> {
    vec![
        ("step", footstep(1, 1.0)),
        ("turn", turn(2)),
        ("bump", bump(3)),
        ("swing", swing(4)),
        ("whiff", whiff(5)),
        ("hit", hit(6)),
        ("hurt", hurt(7)),
        ("groan", groan(8)),
        ("notice", notice(9)),
        ("shuffle", shuffle(10)),
        ("crumble", crumble(11)),
        ("death", death(12)),
        ("breath", breath(13)),
        ("through", through(14)),
        ("draught", draught(15)),
        ("arch_air", arch_air(17)),
        ("threshold", threshold(45)),
        ("crackle", crackle(16)),
        ("level_up", level_up(17)),
        ("perk", perk(18)),
        ("coins", coins(19)),
        ("coin_drop", coin_drop(20)),
        ("pickup", pickup(21)),
        ("spark", spark(22)),
        ("chain", chain(23)),
        ("bolt", bolt(24)),
        ("fizzle", fizzle(25)),
        ("twang", twang(26)),
        ("thunk", thunk(27)),
        ("clatter", clatter(28)),
        ("empty_quiver", empty_quiver(29)),
        ("conjure", conjure(30)),
        ("shatter", shatter(31)),
        ("whirr", whirr(32)),
        ("thwack", thwack(33)),
        ("catch", catch(34)),
        ("zip", zip(35)),
        ("stagger", stagger(36)),
        ("swap", swap(37)),
        ("fist_whoosh", fist_whoosh(38)),
        ("heavy_whoosh", heavy_whoosh(39)),
        ("knuckles", knuckles(40)),
        ("heavy_knuckles", heavy_knuckles(41)),
        ("smack", smack(42)),
        ("heavy_smack", heavy_smack(43)),
        ("fist_crackle", fist_crackle(44)),
    ]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn every_sound_is_clean_and_audible() {
        for (name, s) in all() {
            assert!(s.len() > samples(0.1), "{name} too short");
            assert!(s.iter().all(|x| x.is_finite()), "{name} has NaN/inf");
            let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((0.85..=0.91).contains(&peak), "{name} peak {peak}");
            let rms = (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
            assert!(rms > 0.02, "{name} nearly silent (rms {rms})");
            // One-shots fade their ends so they never click; loops are
            // checked for a seamless join instead.
            if name != "crackle" && name != "arch_air" {
                assert!(
                    s[0].abs() < 0.01 && s[s.len() - 1].abs() < 0.01,
                    "{name} clicks"
                );
            }
        }
    }

    #[test]
    fn the_heavy_double_punch_sounds_heavier_than_a_jab() {
        // The share of a sound's energy under 300 Hz: how much weight it has.
        let low = |s: &[f32]| {
            let mut lp = LowPass::new(300.0);
            let (mut under, mut all) = (0.0f32, 0.0f32);
            for &x in s {
                let y = lp.run(x);
                under += y * y;
                all += x * x;
            }
            under / all.max(1e-9)
        };
        for (what, jab, heavy) in [
            ("a miss", fist_whoosh(38), heavy_whoosh(39)),
            ("stone", knuckles(40), heavy_knuckles(41)),
            ("a creature", smack(42), heavy_smack(43)),
        ] {
            assert!(heavy.len() > jab.len(), "{what}: no longer");
            assert!(
                low(&heavy) > low(&jab),
                "{what}: {:.3} under 300 Hz against {:.3}",
                low(&heavy),
                low(&jab)
            );
        }
        // The crackle is bright: little of it low.
        assert!(low(&fist_crackle(44)) < 0.2);
    }

    #[test]
    fn sounds_are_reproducible() {
        assert_eq!(hit(6), hit(6));
        assert_ne!(footstep(1, 1.0), footstep(2, 1.0));
        let (again, first) = (bed(Bed::Crypt), &beds()[Bed::Crypt as usize].1);
        assert_eq!(again.layer, first.layer);
        assert_eq!(again.cues[0].takes, first.cues[0].takes);
    }

    #[test]
    fn the_crackle_loop_joins_without_a_jump() {
        let s = crackle(16);
        // The seam may only jump as much as the sound does elsewhere.
        let typical = s.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / s.len() as f32;
        let seam = (s[0] - s[s.len() - 1]).abs();
        assert!(
            seam < typical * 20.0 + 0.02,
            "crackle loop seam {seam} vs {typical}"
        );
    }

    #[test]
    fn wav_header_is_valid() {
        let w = wav(&[0.0, 0.5, -0.5, 1.0]);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([w[22], w[23]]), 1, "mono");
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), RATE);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8);
        assert_eq!(w.len(), 44 + 8);
        assert_eq!(i16::from_le_bytes([w[50], w[51]]), 32767);
        // Stereo: frames of left then right, cut to the shorter channel.
        let w = wav_stereo(&[0.0, 1.0, 0.5], &[-1.0, 0.5]);
        assert_eq!(u16::from_le_bytes([w[22], w[23]]), 2, "stereo");
        assert_eq!(u32::from_le_bytes(w[28..32].try_into().unwrap()), RATE * 4);
        assert_eq!(u16::from_le_bytes([w[32], w[33]]), 4, "bytes a frame");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8);
        assert_eq!(w.len(), 44 + 8);
        let sample = |i: usize| i16::from_le_bytes([w[44 + 2 * i], w[45 + 2 * i]]);
        assert_eq!([sample(0), sample(1), sample(2)], [0, -32767, 32767]);
    }

    /// Every bed, synthesized once for all the tests that look at them.
    fn beds() -> &'static [(Bed, BedSound)] {
        static BEDS: std::sync::OnceLock<Vec<(Bed, BedSound)>> = std::sync::OnceLock::new();
        BEDS.get_or_init(|| Bed::ALL.into_iter().map(|b| (b, bed(b))).collect())
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn every_bed_has_a_long_steady_loop_and_clean_one_shots() {
        let mut lengths = Vec::new();
        for (bed, sound) in beds() {
            let name = bed.name();
            let loop_ = &sound.layer;
            let secs = loop_.len() as f32 / RATE as f32;
            assert!(secs >= 20.0, "{name}: a {secs} s loop would be heard");
            assert!((secs - bed.secs()).abs() < 0.01, "{name}: {secs} s");
            assert!(!lengths.contains(&loop_.len()), "{name}: same length");
            lengths.push(loop_.len());
            assert!(loop_.iter().all(|x| x.is_finite()), "{name} has NaN/inf");
            let (level, peak) = (rms(loop_), loop_.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            // At the common level, or a little under it where the loop's
            // peaks would otherwise clip.
            assert!(level < BED_RMS + 0.005, "{name}: rms {level}");
            assert!(
                level > BED_RMS - 0.005 || peak > 0.94,
                "{name}: rms {level}"
            );
            assert!(
                level > 0.9 * BED_RMS && peak <= 0.951,
                "{name}: {level}, peak {peak}"
            );
            // Steady: no quarter of a second of it stands 3 dB off the
            // whole, so nothing in it is there to be known again when it
            // comes round.
            for (k, part) in loop_.chunks_exact(samples(0.25)).enumerate() {
                let off = 20.0 * (rms(part) / level).log10();
                assert!(off.abs() < 3.0, "{name}: {off} dB off at {} s", k / 4);
            }

            assert!(!sound.cues.is_empty(), "{name} has no one-shots");
            for cue in &sound.cues {
                let cue_name = cue.name;
                assert!(cue.takes.len() >= 2, "{name} {cue_name}: one take");
                assert!(
                    cue.gap.0 >= 1.0 && cue.gap.0 < cue.gap.1,
                    "{name} {cue_name} gap"
                );
                assert!(cue.bunch >= 1.0, "{name} {cue_name} bunch");
                assert!(cue.gain.0 > 0.0 && cue.gain.0 <= cue.gain.1);
                assert!(cue.speed.0 >= 0.8 && cue.speed.0 <= cue.speed.1 && cue.speed.1 <= 1.25);
                // Never at your ear: three cells off at the nearest.
                assert!(cue.distance.0 >= 3.0 && cue.distance.0 <= cue.distance.1);
                for (k, take) in cue.takes.iter().enumerate() {
                    assert!(take.len() > samples(0.1), "{name} {cue_name} {k} too short");
                    assert!(take.iter().all(|x| x.is_finite()), "{name} {cue_name} {k}");
                    let peak = take.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                    assert!(
                        (0.85..=0.91).contains(&peak),
                        "{name} {cue_name} {k}: {peak}"
                    );
                    assert!(
                        take[0].abs() < 0.01 && take[take.len() - 1].abs() < 0.01,
                        "{name} {cue_name} {k} clicks"
                    );
                }
                // Air swells (the only one-shots a breath could be mistaken
                // for) are far longer than any breath, even played fast.
                if matches!(cue_name, "gust" | "draught") {
                    for take in &cue.takes {
                        let secs = take.len() as f32 / RATE as f32 / cue.speed.1;
                        assert!(secs > 5.5, "{name} {cue_name}: {secs} s at its fastest");
                    }
                }
            }
        }
    }

    /// The join against the body: how big the step across it (last sample
    /// to first) is, and how much the slope changes there, each in units of
    /// what the loop does everywhere else (its RMS step, its RMS change of
    /// slope).
    fn join(s: &[f32]) -> (f32, f32) {
        let n = s.len();
        let steps: Vec<f32> = s.windows(2).map(|w| w[1] - w[0]).collect();
        let bends: Vec<f32> = steps.windows(2).map(|w| w[1] - w[0]).collect();
        let across = s[0] - s[n - 1];
        let bend = (across - (s[n - 1] - s[n - 2]))
            .abs()
            .max(((s[1] - s[0]) - across).abs());
        (across.abs() / rms(&steps), bend / rms(&bends))
    }

    #[test]
    fn bed_loops_join_seamlessly() {
        for (bed, sound) in beds() {
            // First and last samples, and the slopes into and out of the
            // join, match as well as any two neighbours in the loop do: a
            // few times its typical step at most (among half a million
            // ordinary steps the largest run past four).
            let (jump, bend) = join(&sound.layer);
            assert!(jump < 3.5, "{}: jumps {jump} steps at the join", bed.name());
            assert!(bend < 3.5, "{}: bends {bend} at the join", bed.name());
        }
        // The check has teeth: a tonal loop cut short by a part of a cycle
        // jumps at its join.
        let sanctum = &beds()[Bed::Sanctum as usize].1.layer;
        let (jump, _) = join(&sanctum[..sanctum.len() - 137]);
        assert!(jump > 10.0, "a bad join passes: {jump}");
    }

    /// How a sound's energy is spread over eight octaves (centred on 50 Hz
    /// to 6.4 kHz), in dB against its total.
    fn octaves(s: &[f32]) -> [f32; 8] {
        let mut shares = [0.0; 8];
        for (k, share) in shares.iter_mut().enumerate() {
            // Twice through, for skirts steep enough to keep a loud
            // rumble out of the octaves above it.
            let (mut first, mut second) = (BandPass::new(0.7), BandPass::new(0.7));
            let centre = 50.0 * 2f32.powi(k as i32);
            *share = (s.iter())
                .map(|&x| second.run(first.run(x, centre), centre).powi(2))
                .sum::<f32>();
        }
        let total: f32 = shares.iter().sum();
        shares.map(|e| 10.0 * (e / total).max(1e-9).log10())
    }

    #[test]
    fn no_two_beds_sound_alike() {
        let prints: Vec<(Bed, [f32; 8], f32)> = beds()
            .iter()
            .map(|(bed, sound)| {
                // One-shots a minute, on average.
                let rate = sound
                    .cues
                    .iter()
                    .map(|cue| 120.0 / (cue.gap.0 + cue.gap.1))
                    .sum();
                (*bed, octaves(&sound.layer[..samples(6.0)]), rate)
            })
            .collect();
        for (i, (a, spectrum_a, rate_a)) in prints.iter().enumerate() {
            for (b, spectrum_b, rate_b) in &prints[i + 1..] {
                // In some octave the two loops differ by 6 dB or more (a
                // difference anyone hears)...
                let apart = (spectrum_a.iter().zip(spectrum_b))
                    .map(|(x, y)| (x - y).abs())
                    .fold(0.0, f32::max);
                assert!(apart >= 6.0, "{a:?} and {b:?}: only {apart} dB apart");
                // ...and where they are closest in colour, their one-shots
                // come at different paces.
                let pace = (rate_a / rate_b).max(rate_b / rate_a);
                assert!(
                    apart >= 10.0 || pace >= 1.25,
                    "{a:?}/{b:?}: {apart} dB, x{pace}"
                );
            }
        }
    }

    #[test]
    fn one_shots_keep_their_rates_and_never_stack() {
        const MINUTES: f32 = 30.0;
        // Smooth frames, slow frames and a game that hitches now and then.
        for (run, dt) in [1.0 / 60.0, 1.0 / 144.0, 1.0 / 20.0, 0.1]
            .into_iter()
            .enumerate()
        {
            for (bed, sound) in beds() {
                let name = bed.name();
                let mut schedule = Schedule::new(&sound.cues, 40 + run as u64);
                let mut starts: Vec<Vec<f32>> = vec![Vec::new(); sound.cues.len()];
                let mut last_take = vec![usize::MAX; sound.cues.len()];
                let mut ends: Vec<f32> = Vec::new();
                let (mut now, mut last_start) = (0.0f32, f32::MIN);
                while now < MINUTES * 60.0 {
                    now += dt;
                    let Some(shot) = schedule.advance(dt) else {
                        continue;
                    };
                    let cue = &sound.cues[shot.cue];
                    // Never more than a couple at once, never two together.
                    ends.retain(|&end| end > now);
                    ends.push(now + shot.secs);
                    assert!(
                        ends.len() <= Schedule::MAX_SOUNDING,
                        "{name}: {} at once",
                        ends.len()
                    );
                    assert_eq!(schedule.sounding(), ends.len());
                    assert!(
                        now - last_start >= Schedule::SPACING - dt,
                        "{name}: two together"
                    );
                    last_start = now;
                    // Never the same take twice running, and all in range.
                    assert_ne!(shot.take, last_take[shot.cue], "{name} {}", cue.name);
                    last_take[shot.cue] = shot.take;
                    assert!(shot.take < cue.takes.len());
                    assert!((cue.gain.0..=cue.gain.1).contains(&shot.gain));
                    assert!((cue.speed.0..=cue.speed.1).contains(&shot.speed));
                    assert!((cue.distance.0..=cue.distance.1).contains(&shot.distance));
                    assert!((0.0..=TAU).contains(&shot.bearing));
                    let secs = cue.takes[shot.take].len() as f32 / RATE as f32 / shot.speed;
                    assert!((shot.secs - secs).abs() < 1e-3);
                    starts[shot.cue].push(now);
                }
                for (cue, starts) in sound.cues.iter().zip(&starts) {
                    // Within its rate: never sooner than its least gap, so
                    // never more often than that allows; and not much
                    // rarer than its greatest gap (a wait for the others
                    // to finish may stretch one a little).
                    let gaps: Vec<f32> = starts.windows(2).map(|w| w[1] - w[0]).collect();
                    let least = gaps.iter().copied().fold(f32::MAX, f32::min);
                    assert!(
                        least >= cue.gap.0 - 2.0 * dt,
                        "{name} {}: {least} s apart",
                        cue.name
                    );
                    let count = starts.len() as f32;
                    assert!(
                        count <= MINUTES * 60.0 / cue.gap.0 + 1.0,
                        "{name} {}",
                        cue.name
                    );
                    assert!(
                        count >= 0.75 * MINUTES * 60.0 / cue.gap.1,
                        "{name} {}: only {count} in {MINUTES} minutes",
                        cue.name
                    );
                    // Not on a beat: the gaps vary.
                    let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
                    let spread = rms(&gaps.iter().map(|g| g - mean).collect::<Vec<_>>());
                    assert!(
                        spread > 0.15 * mean,
                        "{name} {}: a beat ({spread}/{mean})",
                        cue.name
                    );
                }
            }
        }
        // The same seed tells the same story, another seed another.
        let cues = &beds()[0].1.cues;
        let story = |seed| {
            let mut schedule = Schedule::new(cues, seed);
            (0..20_000)
                .filter_map(|_| schedule.advance(1.0 / 60.0))
                .collect::<Vec<_>>()
        };
        assert_eq!(story(1), story(1));
        assert_ne!(story(1), story(2));
    }

    #[test]
    fn a_bed_opens_on_its_air_alone() {
        // No one-shot in a bed's first moments: the first of each kind
        // comes part of a wait in.
        for (bed, sound) in beds() {
            for seed in 0..50 {
                let mut schedule = Schedule::new(&sound.cues, seed);
                let least = sound.cues.iter().map(|c| c.gap.0).fold(f32::MAX, f32::min);
                let mut now = 0.0;
                while now < 0.29 * least {
                    assert_eq!(
                        schedule.advance(1.0 / 60.0),
                        None,
                        "{} at {now} s",
                        bed.name()
                    );
                    now += 1.0 / 60.0;
                }
            }
        }
    }

    #[test]
    fn a_loops_level_wanders_gently_and_without_a_period() {
        for bed in Bed::ALL {
            let at = |frame: usize| bed.drift(frame as f32 / 60.0);
            let levels: Vec<f32> = (0..60 * 600).map(at).collect();
            // Within 2 dB, and no frame moves it by a step anyone hears.
            assert!(levels.iter().all(|l| (0.8..=1.2).contains(l)), "{bed:?}");
            let step = levels
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max);
            assert!(step < 0.002, "{bed:?}: a frame moves the level by {step}");
            let (low, high) = levels
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), &l| (lo.min(l), hi.max(l)));
            assert!(high - low > 0.25, "{bed:?} barely moves: {low}..{high}");
            // It does not come round with the loop: ten minutes of it,
            // against itself one loop later, are unrelated.
            let lag = (bed.secs() * 60.0) as usize;
            let mean = levels.iter().sum::<f32>() / levels.len() as f32;
            let (a, b) = (&levels[..levels.len() - lag], &levels[lag..]);
            let dot = |x: &[f32], y: &[f32]| -> f32 {
                x.iter().zip(y).map(|(p, q)| (p - mean) * (q - mean)).sum()
            };
            let related = dot(a, b) / (dot(a, a) * dot(b, b)).sqrt();
            assert!(related.abs() < 0.3, "{bed:?}: {related} at one loop's lag");
        }
    }

    /// FNV-1a over bytes.
    fn digest(bytes: impl IntoIterator<Item = u8>) -> u64 {
        bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }

    fn samples_digest(s: &[f32]) -> u64 {
        digest(s.iter().flat_map(|x| x.to_bits().to_le_bytes()))
    }

    /// Each bed's loop, one-shots and their sounds, to the bit, as they
    /// were made before any of it was made a step at a time.
    #[test]
    fn every_bed_is_made_to_the_bit_as_it_always_was() {
        let mut got = Vec::new();
        for (bed, sound) in beds() {
            let takes: Vec<f32> = sound
                .cues
                .iter()
                .flat_map(|c| c.takes.iter().flatten().copied())
                .collect();
            let wavs = digest(
                std::iter::once(wav(&sound.layer))
                    .chain(
                        sound
                            .cues
                            .iter()
                            .flat_map(|c| c.takes.iter().map(|t| wav(t))),
                    )
                    .flatten(),
            );
            got.push((
                bed.name(),
                samples_digest(&sound.layer),
                samples_digest(&takes),
                wavs,
            ));
        }
        eprintln!("{got:x?}");
        assert_eq!(got, PINNED_BEDS);
    }

    /// A bed made a stretch at a time, as the game makes it ahead of the
    /// step into its place, is the bed made at once: its loop, its takes
    /// and their WAV files, to the bit, over many short steps.
    #[test]
    fn a_bed_made_in_steps_is_the_bed_made_at_once() {
        use crate::steps::Steps;
        let wavs = |takes: &[Vec<f32>]| takes.iter().map(|t| wav(t)).collect::<Vec<_>>();
        for (bed, sound) in beds() {
            let bed = *bed;
            let mut making = Steps::new(async move {
                let layer = bed_layer_steps(bed).await;
                let cues = bed_cues_steps(bed).await;
                let wav = wav_steps(&layer).await;
                (layer, cues, wav)
            });
            let mut took = Vec::new();
            let (layer, cues, layer_wav) = loop {
                let began = std::time::Instant::now();
                let done = making.step();
                took.push(began.elapsed());
                if let Some(done) = done {
                    break done;
                }
            };
            let steps = took.len();
            eprintln!("{}: {steps} steps; {}", bed.name(), longest(&took));
            assert!(layer == sound.layer, "{bed:?}'s loop");
            assert_eq!(layer_wav, wav(&sound.layer), "{bed:?}'s loop as a sound");
            assert_eq!(cues.len(), sound.cues.len());
            for (a, b) in cues.iter().zip(&sound.cues) {
                assert!(a.takes == b.takes, "{bed:?}'s {}", a.name);
                assert_eq!(wavs(&a.takes), wavs(&b.takes));
                assert_eq!((a.gap, a.bunch, a.gain), (b.gap, b.bunch, b.gain));
                assert_eq!((a.speed, a.distance, a.name), (b.speed, b.distance, b.name));
            }
            // A step is a stretch of samples, not the bed: a loop of half a
            // minute takes hundreds.
            assert!(steps > 300, "{bed:?}: {steps} steps");
        }
    }

    /// The longest few of `took`, and which steps they were.
    pub(crate) fn longest(took: &[std::time::Duration]) -> String {
        let mut by: Vec<(usize, &std::time::Duration)> = took.iter().enumerate().collect();
        by.sort_by(|a, b| b.1.cmp(a.1));
        by.iter()
            .take(4)
            .map(|(i, t)| format!("#{i} {:.2} ms", t.as_secs_f64() * 1000.0))
            .collect::<Vec<_>>()
            .join(", ")
    }

    const PINNED_BEDS: [(&str, u64, u64, u64); 8] = [
        (
            "ruins",
            0x1544f87572aa7cb0,
            0x6b35fd07f436240,
            0xfe48a3d31bd4ba,
        ),
        (
            "tombs",
            0xbc8d0998292dd147,
            0xd97419e6748840fa,
            0xde783f08c3b130ce,
        ),
        (
            "crypt",
            0x12560745b0b552ac,
            0xc3134da5c0d19716,
            0xb6b12770881ed6d9,
        ),
        (
            "catacombs",
            0x747961df9180f864,
            0xc147fa89657219b0,
            0x781af6e3cfdd61ef,
        ),
        (
            "haunted",
            0x195b335cf2774036,
            0xf8210b8f328f205f,
            0xbb803bf390500162,
        ),
        (
            "keep",
            0x40d8ca70f3751d76,
            0x3de5d80a33e0ff4,
            0xc2b8c1acd23762b3,
        ),
        (
            "ember",
            0xd9c7578b8a15cf9b,
            0xbe2129d9a4af9a92,
            0xa504c51ccb495918,
        ),
        (
            "sanctum",
            0x9ff6c883cd13bb95,
            0x902ae284de179692,
            0xd817ee7cd3d70ee9,
        ),
    ];
}
