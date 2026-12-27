//! Sound. Every effect is synthesized at startup (see `synth.rs`) and played
//! in response to game events. Zombie sounds and torch crackle come from
//! where they happen, panned and fading with distance, so you can hear which
//! way a zombie is coming and when it is about to strike. Under everything
//! lies the place's own sound bed, synthesized ahead of the step into the
//! place (`ahead.rs`), or when it is entered at a run's start or a resume
//! (see "Sound beds" below). `M` mutes.

use std::f32::consts::FRAC_PI_2;

use bevy::audio::{
    AudioSinkPlayback, DefaultSpatialScale, PlaybackMode, SpatialAudioSink, SpatialListener,
    SpatialScale, Volume,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use zrpg_core::archery::Missile;
use zrpg_core::dungeon::Whereabouts;
use zrpg_core::{Blow, EnemyKind, Event, Floor, Gear, GridPos, Met, Place, Spell, Theme};

use crate::input::{Action, Actions};
use crate::level::cell_center;
use crate::lighting::Flame;
use crate::steps::Steps;
use crate::synth::{self, Bed, Schedule, Shot};
use crate::view::PlayerCamera;
use crate::weapon_view::Shown;
use crate::{Frame, Hold, Run};

/// The mixer: each sound's loudness, in one place (linear gain).
mod mix {
    use crate::synth::Bed;

    pub const STEP: f32 = 0.35;
    pub const TURN: f32 = 0.1;
    pub const BUMP: f32 = 0.4;
    pub const SWING: f32 = 0.4;
    pub const HIT: f32 = 0.75;
    pub const HURT: f32 = 0.8;
    pub const WHIFF: f32 = 0.45;
    pub const GROAN: f32 = 0.9;
    pub const NOTICE: f32 = 0.6;
    pub const SHUFFLE: f32 = 0.4;
    pub const CRUMBLE: f32 = 0.8;
    pub const DEATH: f32 = 0.8;
    pub const BREATH: f32 = 0.35;
    pub const THROUGH: f32 = 0.45;
    pub const DRAUGHT: f32 = 0.25;
    /// The threshold's one note, under the draught: faint, so the ear
    /// learns it without being told.
    pub const THRESHOLD: f32 = 0.06;
    pub const ARCH_AIR: f32 = 0.12;
    pub const CRACKLE: f32 = 0.3;
    pub const LEVEL_UP: f32 = 0.6;
    pub const PERK: f32 = 0.5;
    pub const COINS: f32 = 0.45;
    pub const COIN_DROP: f32 = 0.5;
    pub const PICKUP: f32 = 0.45;
    pub const USE_ITEM: f32 = 0.45;
    pub const SPARK: f32 = 0.4;
    pub const CHAIN: f32 = 0.55;
    pub const BOLT: f32 = 0.7;
    pub const FIZZLE: f32 = 0.3;
    pub const TWANG: f32 = 0.55;
    pub const THUNK: f32 = 0.7;
    pub const CLATTER: f32 = 0.45;
    pub const EMPTY_QUIVER: f32 = 0.4;
    pub const CONJURE: f32 = 0.55;
    pub const SHATTER: f32 = 0.5;
    pub const WHIRR: f32 = 0.5;
    pub const THWACK: f32 = 0.85;
    pub const CATCH: f32 = 0.5;
    pub const ZIP: f32 = 0.22;
    pub const STAGGER: f32 = 0.9;
    pub const SWAP: f32 = 0.35;
    /// The gauntlets: a whoosh on a miss, knuckles on stone at a wall, a
    /// smack on a creature, each heavier for the heavy double punch, and a
    /// crackle over each from lightning fists.
    pub const FIST_WHOOSH: f32 = 0.35;
    pub const HEAVY_WHOOSH: f32 = 0.45;
    pub const KNUCKLES: f32 = 0.55;
    pub const HEAVY_KNUCKLES: f32 = 0.7;
    pub const SMACK: f32 = 0.75;
    pub const HEAVY_SMACK: f32 = 0.9;
    pub const FIST_CRACKLE: f32 = 0.35;

    /// The sound beds: each place's loop, and its one-shots (drips, creaks,
    /// gusts) before distance. They sit well under everything the game
    /// needs you to hear.
    ///
    /// A loop is synthesized at an RMS of 0.18 (`synth::BED_RMS`), and its
    /// level here is set by how loud it seems (A-weighted), not by the
    /// meter. The airy beds (wind, a draught, a cave) come to -44 to -46
    /// dBA, which for them is -39 to -45 dBFS. The deep ones (a rumble, a
    /// low tone) are held to -35 dBFS, so as not to crowd the footsteps'
    /// own thump, and seem quieter still, -50 to -54 dBA: the ear is poor
    /// that far down, and small speakers poorer. For scale, a footstep
    /// runs at -24 dBFS, peaks at -10 and its loudest eighth of a second is
    /// -37 dBA; a blow landing peaks at -3 dBFS and reaches -24 dBA. So
    /// every loop lies 11 dB or more under a footstep by the meter and 7
    /// to 17 dB under it by ear, and 19 dB or more under a blow. (The one
    /// room tone these replace ran at -25 dBFS, -48 dBA.)
    ///
    /// A one-shot peaks at 0.9 as synthesized. It comes down by this, by
    /// its own gain (`synth::Cue`: a gust is quieter than a drip) and by
    /// distance (three to eight cells off takes 5 to 22 dB), so the nearest
    /// and loudest peak at -22 dBFS, 12 dB under a footstep, and most lie
    /// 5 to 15 dB under that. By ear the loudest of them (a drip close by)
    /// is about a footstep's -37 dBA for an eighth of a second; most are
    /// 10 dB under it.
    pub fn bed(bed: Bed) -> (f32, f32) {
        match bed {
            Bed::Ruins => (0.045, 0.18),
            Bed::Tombs => (0.1, 0.18),
            Bed::Crypt => (0.06, 0.18),
            Bed::Catacombs => (0.07, 0.18),
            Bed::Haunted => (0.03, 0.18),
            Bed::Keep => (0.04, 0.18),
            Bed::Ember => (0.1, 0.18),
            Bed::Sanctum => (0.1, 0.18),
        }
    }
}

/// Rodio fades spatial sounds with the inverse square of distance, which is
/// steep at one world unit per cell; this keeps a zombie three cells away
/// clearly audible.
const SPATIAL_SCALE: f32 = 0.45;
/// Distance between the listener's ears, in world units.
const EAR_GAP: f32 = 0.3;
/// How many points in its loop a fire's crackle can begin from.
const CRACKLE_STARTS: usize = 8;
/// Sounds come from about head height.
const SOUND_HEIGHT: f32 = 0.5;
/// How many footstep variations to cycle through.
const STEP_VARIANTS: usize = 3;
/// A wall's thud plays at most this often, and so does a refusal (out of
/// breath, nothing to strike, no arrows, a potion kept): a held or mashed
/// button would otherwise stack copies of it.
const BUMP_GAP: f64 = 0.3;
const REFUSAL_GAP: f64 = 0.4;

/// Lets a sound through at most once every so often.
#[derive(Clone, Copy, Debug, Default)]
struct RateLimit {
    last: Option<f64>,
}

impl RateLimit {
    /// May it play at `now` (seconds), `gap` seconds after the last time?
    fn allow(&mut self, now: f64, gap: f64) -> bool {
        if self.last.is_some_and(|t| now - t < gap) {
            return false;
        }
        self.last = Some(now);
        true
    }
}

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DefaultSpatialScale(SpatialScale::new(SPATIAL_SCALE)))
            .init_resource::<Muted>()
            .init_resource::<Ambience>()
            .add_systems(Startup, synthesize)
            .add_systems(PostStartup, listen)
            .add_systems(
                Update,
                (
                    // The beds follow the walk (`arch::Passage`) as the eye
                    // has it this frame.
                    (toggle_mute, play_beds).chain().after(crate::view::Eye),
                    play_event_sounds,
                    play_crossing,
                    crackle_torches,
                    voice_arches,
                    still_the_loops,
                )
                    .in_set(Frame::Present),
            );
    }
}

#[derive(Resource, Default)]
pub struct Muted(pub bool);

#[derive(Resource)]
struct Sounds {
    steps: Vec<Handle<AudioSource>>,
    turn: Handle<AudioSource>,
    bump: Handle<AudioSource>,
    swing: Handle<AudioSource>,
    whiff: Handle<AudioSource>,
    hit: Handle<AudioSource>,
    hurt: Handle<AudioSource>,
    groan: Handle<AudioSource>,
    notice: Handle<AudioSource>,
    shuffle: Handle<AudioSource>,
    crumble: Handle<AudioSource>,
    death: Handle<AudioSource>,
    breath: Handle<AudioSource>,
    through: Handle<AudioSource>,
    draught: Handle<AudioSource>,
    threshold: Handle<AudioSource>,
    arch_air: Handle<AudioSource>,
    /// The one loop, begun at [`CRACKLE_STARTS`] different points.
    crackles: Vec<Handle<AudioSource>>,
    level_up: Handle<AudioSource>,
    perk: Handle<AudioSource>,
    coins: Handle<AudioSource>,
    coin_drop: Handle<AudioSource>,
    pickup: Handle<AudioSource>,
    /// One per spell, in `Spell::ALL` order.
    spells: Vec<Handle<AudioSource>>,
    fizzle: Handle<AudioSource>,
    twang: Handle<AudioSource>,
    thunk: Handle<AudioSource>,
    clatter: Handle<AudioSource>,
    empty_quiver: Handle<AudioSource>,
    conjure: Handle<AudioSource>,
    shatter: Handle<AudioSource>,
    whirr: Handle<AudioSource>,
    thwack: Handle<AudioSource>,
    catch: Handle<AudioSource>,
    zip: Handle<AudioSource>,
    stagger: Handle<AudioSource>,
    swap: Handle<AudioSource>,
    /// The gauntlets' blows, by what they met; the heavy's apart.
    fist_whoosh: Handle<AudioSource>,
    heavy_whoosh: Handle<AudioSource>,
    knuckles: Handle<AudioSource>,
    heavy_knuckles: Handle<AudioSource>,
    smack: Handle<AudioSource>,
    heavy_smack: Handle<AudioSource>,
    fist_crackle: Handle<AudioSource>,
}

fn synthesize(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>) {
    let mut add = |samples: Vec<f32>| {
        sources.add(AudioSource {
            bytes: synth::wav(&samples).into(),
        })
    };
    commands.insert_resource(Sounds {
        steps: (0..STEP_VARIANTS as u64)
            .map(|i| add(synth::footstep(100 + i, 1.0)))
            .collect(),
        turn: add(synth::turn(2)),
        bump: add(synth::bump(3)),
        swing: add(synth::swing(4)),
        whiff: add(synth::whiff(5)),
        hit: add(synth::hit(6)),
        hurt: add(synth::hurt(7)),
        groan: add(synth::groan(8)),
        notice: add(synth::notice(9)),
        shuffle: add(synth::shuffle(10)),
        crumble: add(synth::crumble(11)),
        death: add(synth::death(12)),
        breath: add(synth::breath(13)),
        through: add(synth::through(14)),
        draught: add(synth::draught(15)),
        threshold: add(synth::threshold(45)),
        arch_air: add(synth::arch_air(17)),
        crackles: crackle_loops(synth::crackle(16))
            .into_iter()
            .map(&mut add)
            .collect(),
        level_up: add(synth::level_up(17)),
        perk: add(synth::perk(18)),
        coins: add(synth::coins(19)),
        coin_drop: add(synth::coin_drop(20)),
        pickup: add(synth::pickup(21)),
        spells: vec![
            add(synth::spark(22)),
            add(synth::chain(23)),
            add(synth::bolt(24)),
        ],
        fizzle: add(synth::fizzle(25)),
        twang: add(synth::twang(26)),
        thunk: add(synth::thunk(27)),
        clatter: add(synth::clatter(28)),
        empty_quiver: add(synth::empty_quiver(29)),
        conjure: add(synth::conjure(30)),
        shatter: add(synth::shatter(31)),
        whirr: add(synth::whirr(32)),
        thwack: add(synth::thwack(33)),
        catch: add(synth::catch(34)),
        zip: add(synth::zip(35)),
        stagger: add(synth::stagger(36)),
        swap: add(synth::swap(37)),
        fist_whoosh: add(synth::fist_whoosh(38)),
        heavy_whoosh: add(synth::heavy_whoosh(39)),
        knuckles: add(synth::knuckles(40)),
        heavy_knuckles: add(synth::heavy_knuckles(41)),
        smack: add(synth::smack(42)),
        heavy_smack: add(synth::heavy_smack(43)),
        fist_crackle: add(synth::fist_crackle(44)),
    });
}

/// The player's ears ride on the camera, so sounds pan as you turn.
fn listen(mut commands: Commands, cams: Query<Entity, With<PlayerCamera>>) {
    for cam in &cams {
        commands.entity(cam).insert(ears());
    }
}

/// The listener's ears, crossed over. With ears this close together the
/// playback library leans a sound toward the ear it calls *farther* from
/// it (its distance falloff, which would pull the other way, barely differs
/// between them), so the ear it calls left sits on the right. See
/// [`ear_gains`], which does the same sums.
fn ears() -> SpatialListener {
    SpatialListener {
        left_ear_offset: Vec3::X * EAR_GAP / 2.0,
        right_ear_offset: Vec3::X * EAR_GAP / -2.0,
    }
}

/// Fire-and-forget playback, optionally from a place in the world.
fn play(
    commands: &mut Commands,
    sound: &Handle<AudioSource>,
    gain: f32,
    speed: f32,
    at: Option<Vec3>,
    muted: bool,
) {
    let mut settings = PlaybackSettings::DESPAWN
        .with_volume(Volume::Linear(gain))
        .with_speed(speed);
    settings.muted = muted;
    match at {
        Some(pos) => commands.spawn((
            AudioPlayer::new(sound.clone()),
            settings.with_spatial(true),
            Transform::from_translation(pos),
        )),
        None => commands.spawn((AudioPlayer::new(sound.clone()), settings)),
    };
}

fn ear_level(cell: GridPos) -> Vec3 {
    cell_center(cell) + Vec3::Y * SOUND_HEIGHT
}

/// Each creature's voice: the same synthesized groans, pitched to suit it.
fn voice(kind: EnemyKind) -> f32 {
    match kind {
        EnemyKind::Zombie => 1.0,
        EnemyKind::Undead => 0.92,
        EnemyKind::SkeletonWarrior => 1.25,
        EnemyKind::Mummy => 0.8,
        EnemyKind::RoyalMummy => 0.74,
        EnemyKind::EmberSkeleton => 1.15,
        EnemyKind::Wraith => 1.45,
        EnemyKind::SkeletonKnight => 1.05,
        EnemyKind::InnerDemon => 0.85,
        EnemyKind::DemonKnight => 0.7,
    }
}

/// A little pitch variety so repeated sounds don't machine-gun.
fn wobble(n: u32) -> f32 {
    let h = zrpg_core::rng::mix64(n as u64);
    0.94 + (h % 1000) as f32 / 1000.0 * 0.12
}

/// Where each creature of the floor was last seen, and what it was: the blow
/// that kills one is heard once it is gone from the run, from where it stood
/// and in its own voice.
#[derive(Default)]
struct LastSeen {
    floor: Option<(u64, u32)>,
    creatures: Vec<(zrpg_core::EnemyId, GridPos, EnemyKind)>,
}

impl LastSeen {
    fn look(&mut self, run: &zrpg_core::Game) {
        let floor = Some((run.run_seed, run.depth));
        if self.floor != floor {
            self.floor = floor;
            self.creatures.clear();
        }
        for e in &run.enemies {
            match self.creatures.iter_mut().find(|c| c.0 == e.id) {
                Some(c) => *c = (e.id, e.pos, e.kind),
                None => self.creatures.push((e.id, e.pos, e.kind)),
            }
        }
    }

    fn find(&self, id: zrpg_core::EnemyId) -> Option<(GridPos, EnemyKind)> {
        let c = self.creatures.iter().find(|c| c.0 == id)?;
        Some((c.1, c.2))
    }
}

/// Sounds follow what is seen (`Shown`): a blow is heard when the weapon
/// lands it.
#[allow(clippy::too_many_arguments)]
fn play_event_sounds(
    mut commands: Commands,
    time: Res<Time>,
    shown: Res<Shown>,
    run: Res<Run>,
    sounds: Res<Sounds>,
    muted: Res<Muted>,
    mut count: Local<u32>,
    mut gates: Local<(RateLimit, RateLimit)>,
    mut last_seen: Local<LastSeen>,
) {
    let muted = muted.0;
    last_seen.look(&run);
    let now = time.elapsed_secs_f64();
    let (bumps, refusals) = &mut *gates;
    let enemy_at = |id| last_seen.find(id).map(|(at, _)| ear_level(at));
    let voice_of = |id| last_seen.find(id).map_or(1.0, |(_, kind)| voice(kind));
    let events: Vec<Event> = shown.iter().copied().collect();
    // A gauntlet blow sounds as one (`Punched`): the creature it hurt is
    // not heard apart. A jab that breaks a wind-up still staggers it aloud.
    let fist_hurts = fist_hurts(&events);
    let fists = run.player.weapon() == Some(Gear::Gauntlets);
    for (i, event) in events.iter().enumerate() {
        *count = count.wrapping_add(1);
        // A creature's own cries are pitched to its voice.
        let pitch = match *event {
            Event::EnemyNoticed { id }
            | Event::EnemyWindUp { id }
            | Event::EnemyHurt { id, .. } => voice_of(id),
            _ => 1.0,
        };
        let speed = wobble(*count) * pitch;
        let mut sfx = |sound: &Handle<AudioSource>, gain: f32, at: Option<Vec3>| {
            play(&mut commands, sound, gain, speed, at, muted)
        };
        match *event {
            Event::Moved { .. } => {
                let step = &sounds.steps[*count as usize % sounds.steps.len()];
                sfx(step, mix::STEP, None)
            }
            Event::Turned { .. } => sfx(&sounds.turn, mix::TURN, None),
            Event::Bumped { .. } if bumps.allow(now, BUMP_GAP) => {
                sfx(&sounds.bump, mix::BUMP, None)
            }
            Event::Bumped { .. } => {}
            // The gauntlets are heard as their blows land (`Punched`).
            Event::Swung { .. } if fists => {}
            Event::Swung { .. } => sfx(&sounds.swing, mix::SWING, None),
            // Refusals: out of breath, nothing to strike, no arrows, a
            // potion kept (a dull no, like a wall).
            Event::Exhausted
            | Event::SpellFizzled { .. }
            | Event::OutOfArrows
            | Event::ItemRefused { .. }
                if !refusals.allow(now, REFUSAL_GAP) => {}
            Event::Exhausted => sfx(&sounds.breath, mix::BREATH, None),
            Event::ItemRefused { .. } => sfx(&sounds.bump, mix::BUMP, None),
            Event::EnemyNoticed { id } => sfx(&sounds.notice, mix::NOTICE, enemy_at(id)),
            Event::EnemyMoved { to, .. } => sfx(&sounds.shuffle, mix::SHUFFLE, Some(ear_level(to))),
            Event::EnemyWindUp { id } => sfx(&sounds.groan, mix::GROAN, enemy_at(id)),
            Event::EnemyStruck { damage, .. } if damage > 0 => sfx(&sounds.hurt, mix::HURT, None),
            Event::EnemyStruck { id, .. } => sfx(&sounds.whiff, mix::WHIFF, enemy_at(id)),
            Event::EnemyHurt { .. } if fist_hurts[i] => {}
            // A stagger is heard apart from any other hit: heavier.
            Event::EnemyHurt {
                id,
                staggered: true,
                ..
            } => sfx(&sounds.stagger, mix::STAGGER, enemy_at(id)),
            Event::EnemyHurt { id, .. } => sfx(&sounds.hit, mix::HIT, enemy_at(id)),
            Event::EnemyDied { at, .. } => sfx(&sounds.crumble, mix::CRUMBLE, Some(ear_level(at))),
            Event::PlayerDied => sfx(&sounds.death, mix::DEATH, None),
            Event::Descended { .. } | Event::GainedXp { .. } => {}
            Event::LeveledUp { .. } => sfx(&sounds.level_up, mix::LEVEL_UP, None),
            Event::PerkTaken { .. } => sfx(&sounds.perk, mix::PERK, None),
            // A dodged blow is heard once, as the blow that met nothing
            // (the `EnemyStruck` for no damage that follows it).
            Event::Dodged { .. } => {}
            Event::GoldTaken { .. } => sfx(&sounds.coins, mix::COINS, None),
            Event::ItemTaken { .. } => sfx(&sounds.pickup, mix::PICKUP, None),
            Event::ItemUsed { .. } => sfx(&sounds.perk, mix::USE_ITEM, None),
            Event::SpellCast { spell, .. } => match spell {
                Spell::Spark => sfx(&sounds.spells[0], mix::SPARK, None),
                Spell::ChainLightning => sfx(&sounds.spells[1], mix::CHAIN, None),
                Spell::LightningBolt => sfx(&sounds.spells[2], mix::BOLT, None),
                Spell::PsionicBlade => sfx(&sounds.conjure, mix::CONJURE, None),
                // These sound as they fly (`Launched`).
                Spell::MagicHammer | Spell::SparkBarrage => {}
            },
            Event::BladeFaded => sfx(&sounds.shatter, mix::SHATTER, None),
            // Each strike already sounds through `EnemyHurt`.
            Event::SpellHit { .. } => {}
            Event::SpellFizzled { .. } => sfx(&sounds.fizzle, mix::FIZZLE, None),
            Event::Launched { missile, .. } => match missile {
                Missile::Arrow => sfx(&sounds.twang, mix::TWANG, None),
                Missile::Hammer => sfx(&sounds.whirr, mix::WHIRR, None),
                Missile::Spark => sfx(&sounds.zip, mix::ZIP, None),
            },
            Event::MissileHit {
                missile: Missile::Hammer,
                at,
                ..
            } => sfx(&sounds.thwack, mix::THWACK, Some(ear_level(at))),
            // Other strikes sound through `EnemyHurt`.
            Event::MissileHit { .. } | Event::HammerTurned { .. } => {}
            Event::SparkSpent { at, .. } => sfx(&sounds.fizzle, mix::ZIP, Some(ear_level(at))),
            Event::HammerCaught { .. } => sfx(&sounds.catch, mix::CATCH, None),
            Event::ArrowLanded { at, wall: true, .. } => {
                sfx(&sounds.thunk, mix::THUNK, Some(ear_level(at)))
            }
            Event::ArrowLanded { at, .. } => {
                sfx(&sounds.clatter, mix::CLATTER, Some(ear_level(at)))
            }
            Event::OutOfArrows => sfx(&sounds.empty_quiver, mix::EMPTY_QUIVER, None),
            Event::ArrowsTaken { .. } => sfx(&sounds.pickup, mix::PICKUP, None),
            Event::GoldDropped { at, .. } => {
                sfx(&sounds.coin_drop, mix::COIN_DROP, Some(ear_level(at)))
            }
            Event::Swapped { .. } => sfx(&sounds.swap, mix::SWAP, None),
            Event::Punched {
                blow, met, charged, ..
            } => {
                let heavy = blow == Blow::Heavy;
                // What it hit, and whether a jab staggered it.
                let hurt = events[..i].iter().rev().find_map(|e| match *e {
                    Event::EnemyHurt { id, staggered, .. } => Some((id, staggered)),
                    _ => None,
                });
                let ahead = Some(ear_level(run.player.pos + run.player.facing));
                match (met, heavy) {
                    (Met::Air, false) => sfx(&sounds.fist_whoosh, mix::FIST_WHOOSH, None),
                    (Met::Air, true) => sfx(&sounds.heavy_whoosh, mix::HEAVY_WHOOSH, None),
                    (Met::Wall, false) => sfx(&sounds.knuckles, mix::KNUCKLES, ahead),
                    (Met::Wall, true) => sfx(&sounds.heavy_knuckles, mix::HEAVY_KNUCKLES, ahead),
                    (Met::Creature, true) => {
                        let at = hurt.and_then(|h| enemy_at(h.0)).or(ahead);
                        sfx(&sounds.heavy_smack, mix::HEAVY_SMACK, at)
                    }
                    (Met::Creature, false) => {
                        let at = hurt.and_then(|h| enemy_at(h.0)).or(ahead);
                        sfx(&sounds.smack, mix::SMACK, at);
                        if hurt.is_some_and(|h| h.1) {
                            sfx(&sounds.stagger, mix::STAGGER, at);
                        }
                    }
                }
                if charged {
                    sfx(&sounds.fist_crackle, mix::FIST_CRACKLE, None);
                }
            }
            // Shoved back a cell by the heavy: its feet scrape.
            Event::KnockedBack { to, .. } => {
                sfx(&sounds.shuffle, mix::SHUFFLE, Some(ear_level(to)))
            }
        }
    }
}

/// Which of `events` are a creature hurt by a gauntlet blow: the last
/// `EnemyHurt` before each `Punched` that met a creature.
fn fist_hurts(events: &[Event]) -> Vec<bool> {
    let mut out = vec![false; events.len()];
    for (j, e) in events.iter().enumerate() {
        if let Event::Punched {
            met: Met::Creature, ..
        } = e
            && let Some(i) = events[..j]
                .iter()
                .rposition(|e| matches!(e, Event::EnemyHurt { .. }))
        {
            out[i] = true;
        }
    }
    out
}

/// What sounds as you go through an arch into `next`: each sound (by its
/// name in `synth::all`), its level and the speed it plays at. Two steps
/// into its passage; the draught through it, pitched by the place it leads
/// to; and under it, the threshold's one note, at its own pitch whatever
/// the place.
fn crossing_sounds(next: zrpg_core::dungeon::Whereabouts) -> [(&'static str, f32, f32); 3] {
    [
        ("through", mix::THROUGH, 1.0),
        ("draught", mix::DRAUGHT, draught_speed(next)),
        ("threshold", mix::THRESHOLD, 1.0),
    ]
}

/// The draught's pitch, by the place an arch leads to.
fn draught_speed(next: zrpg_core::dungeon::Whereabouts) -> f32 {
    use zrpg_core::{Place, Theme};
    match (next.place, next.theme) {
        (Place::Dream(_), _) => 1.2,
        (_, Some(Theme::EmberDeep)) => 0.8,
        (_, Some(Theme::FallenKeep)) => 0.9,
        (_, Some(Theme::Catacombs)) => 0.95,
        (_, Some(Theme::Crypt)) => 1.05,
        (_, Some(Theme::Haunted)) => 1.12,
        _ => 1.0,
    }
}

/// Going through an arch: two steps into its passage, the draught through
/// it, and the threshold's note under the draught ([`crossing_sounds`]).
fn play_crossing(
    mut commands: Commands,
    mut crossings: MessageReader<crate::arch::CrossingBegan>,
    sounds: Res<Sounds>,
    muted: Res<Muted>,
) {
    for c in crossings.read() {
        for (name, volume, speed) in crossing_sounds(c.next) {
            let sound = match name {
                "through" => &sounds.through,
                "draught" => &sounds.draught,
                _ => &sounds.threshold,
            };
            play(&mut commands, sound, volume, speed, None, muted.0);
        }
    }
}

/// A sound that stands somewhere in the place and never ends: a fire's
/// crackle, the air through an arch.
#[derive(Component)]
struct Standing {
    /// How loud it is, and the volume it was last given.
    gain: f32,
    level: f32,
    /// Held where it is, the game paused.
    stopped: bool,
}

impl Standing {
    fn at(gain: f32) -> Self {
        Standing {
            gain,
            level: gain,
            stopped: false,
        }
    }
}

/// A pause stills the fires and the arches with the beds: they duck away in
/// the same short ramp, hold where they are, and come back as they left.
/// (Mute has them already: see [`toggle_mute`].)
fn still_the_loops(
    time: Res<Time>,
    pause: Res<crate::pause::Pause>,
    mut hush: Local<Hush>,
    mut loops: Query<(&mut Standing, Option<&mut SpatialAudioSink>)>,
) {
    hush.tick(time.delta_secs(), false, pause.is_paused(), false);
    let stopped = pause.is_paused() && hush.level <= 0.0;
    for (mut sound, sink) in &mut loops {
        let level = sound.gain * hush.level;
        if sound.level != level || sound.stopped != stopped {
            sound.level = level;
            sound.stopped = stopped;
        }
        if let Some(mut sink) = sink {
            if sink.volume() != Volume::Linear(level) {
                sink.set_volume(Volume::Linear(level));
            }
            hold_still(&*sink, stopped);
        }
    }
}

/// Every arch breathes where it stands: air over a low tone, from its
/// opening.
fn voice_arches(
    mut commands: Commands,
    arches: Query<Entity, Added<crate::arch::ArchAir>>,
    sounds: Res<Sounds>,
    muted: Res<Muted>,
) {
    for arch in &arches {
        let mut settings = PlaybackSettings {
            mode: PlaybackMode::Loop,
            volume: Volume::Linear(mix::ARCH_AIR),
            ..PlaybackSettings::LOOP
        }
        .with_spatial(true);
        settings.muted = muted.0;
        commands.entity(arch).insert((
            AudioPlayer::new(sounds.arch_air.clone()),
            settings,
            Standing::at(mix::ARCH_AIR),
        ));
    }
}

/// The crackle's loop, begun at [`CRACKLE_STARTS`] evenly spaced points.
/// (The loop joins itself without a seam, so it can begin anywhere. A
/// start position on the playback would not do: a loop given one plays
/// only what follows it, round and round, and a late start is a buzz.)
fn crackle_loops(lp: Vec<f32>) -> Vec<Vec<f32>> {
    (0..CRACKLE_STARTS)
        .map(|i| {
            let mut turned = lp.clone();
            turned.rotate_left(i * lp.len() / CRACKLE_STARTS);
            turned
        })
        .collect()
}

/// Every new fire (a torch, a brazier, a pair of candles) gets its own
/// crackle, started at a different point in the loop so neighbouring fires
/// don't crackle in unison. Ghost lights and lantern flames are quiet.
#[allow(clippy::too_many_arguments)]
fn crackle_torches(
    mut commands: Commands,
    flames: Query<(Entity, &Flame), Added<Flame>>,
    sounds: Res<Sounds>,
    muted: Res<Muted>,
    mut count: Local<u32>,
    ahead: Option<Res<crate::ahead::Ahead>>,
    beyond: Option<Res<crate::beyond::Beyond>>,
    parents: Query<&ChildOf>,
) {
    // The next area's hidden copy (warming its drawing) stays silent, and
    // so does the next area seen through the arch (its own fires crackle
    // once it is the area in view).
    let ahead = ahead.as_deref();
    let beyond = beyond.as_ref().and_then(|b| b.root());
    for (flame, _) in flames.iter().filter(|(e, f)| {
        f.crackles()
            && !crate::ahead::in_copy(ahead, *e, &parents)
            && !beyond.is_some_and(|root| crate::ahead::under(*e, root, &parents))
    }) {
        *count = count.wrapping_add(1);
        let turn = zrpg_core::rng::mix64(*count as u64) % sounds.crackles.len() as u64;
        let mut settings = PlaybackSettings {
            mode: PlaybackMode::Loop,
            volume: Volume::Linear(mix::CRACKLE),
            ..PlaybackSettings::LOOP
        }
        .with_spatial(true);
        settings.muted = muted.0;
        commands.entity(flame).insert((
            AudioPlayer::new(sounds.crackles[turn as usize].clone()),
            settings,
            Standing::at(mix::CRACKLE),
        ));
    }
}

/// `M`: every sound playing falls silent, or comes back, at once. (A bed's
/// loop takes a tenth of a second over it, so it cannot click: see
/// [`Hush`].)
fn toggle_mute(
    actions: Res<Actions>,
    mut muted: ResMut<Muted>,
    mut sinks: Query<&mut AudioSink, Without<BedLayer>>,
    mut spatial: Query<&mut SpatialAudioSink>,
) {
    if !actions.just_pressed(Action::Mute) {
        return;
    }
    muted.0 = !muted.0;
    info!("sound {}", if muted.0 { "muted" } else { "on" });
    for mut sink in &mut sinks {
        if muted.0 { sink.mute() } else { sink.unmute() }
    }
    for mut sink in &mut spatial {
        if muted.0 { sink.mute() } else { sink.unmute() }
    }
}

// --- Sound beds ------------------------------------------------------------------
//
// Under everything else lies the place's bed (`synth.rs`): a long loop of its
// air and tone, and one-shots (drips, creaks, gusts) at random moments from
// somewhere around you. A change of place cross-fades the beds, a pause
// stops them and mute silences them. A bed is synthesized ahead of the step
// into its place, a part a frame (`Ambience::make_ahead`), or when its place
// is entered if it was not; it is let go when the next takes over, so at most
// the one playing and the one made ahead are held (and, while two cross,
// what of the last is still sounding). A bed made ahead comes in as you walk
// up to the arch into its place and through it (`arch::Passage::sound`):
// the two cross over the last cells of the walk and the glide, the next all
// there by the swap; one not made ahead crosses on the clock from the swap.

/// Seconds to cross from one place's bed to the next on the clock (into a
/// place whose bed was not made ahead, and at a start or a resume), or for
/// a bed come in on a walk up to an arch to go again when the walk turns
/// away.
const CROSSFADE: f32 = 1.5;
/// Seconds for the beds to fall silent on a pause, or to duck under a screen
/// that holds the world, and to come back.
const PAUSE_FADE: f32 = 0.25;
/// Seconds for a bed's loop to fall silent on mute, and to come back.
const MUTE_FADE: f32 = 0.1;
/// Under the ability picker, the equipment screen and the full map the beds
/// play on, this much quieter.
const DUCK: f32 = 0.7;
/// A frame moves a fade by at most this many seconds, so a long frame (a
/// floor being built) cannot make a fade jump.
const FADE_STEP: f32 = 0.05;
/// A one-shot is cleared away this long after it ends, if nothing else has
/// done it (with no sound card, nothing does).
const CUE_GRACE: f32 = 0.5;

/// The bed of a floor.
fn bed_of(floor: &Floor) -> Bed {
    bed_at(floor.whereabouts())
}

/// The bed of a place.
fn bed_at(w: Whereabouts) -> Bed {
    match (w.place, w.theme) {
        (Place::Ruins, _) => Bed::Ruins,
        // The sanctum and every dream room.
        (Place::Dream(_), _) => Bed::Sanctum,
        (Place::Dungeon, Some(theme)) => stage_bed(theme),
        // The dungeon before stages: damp vaults, like the crypt.
        (Place::Dungeon, None) => Bed::Crypt,
    }
}

fn stage_bed(theme: Theme) -> Bed {
    match theme {
        Theme::Crypt => Bed::Crypt,
        Theme::Catacombs => Bed::Catacombs,
        Theme::Tombs => Bed::Tombs,
        Theme::EmberDeep => Bed::Ember,
        Theme::Haunted => Bed::Haunted,
        Theme::FallenKeep => Bed::Keep,
    }
}

/// A loop's way in or out: 0 is silent, 1 is all the way in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fade {
    at: f32,
    leaving: bool,
}

impl Fade {
    fn tick(&mut self, dt: f32) {
        let step = dt.min(FADE_STEP) / CROSSFADE;
        let step = if self.leaving { -step } else { step };
        self.at = (self.at + step).clamp(0.0, 1.0);
    }

    /// Two beds have nothing in common, so they cross at equal power: the
    /// one leaving and the one arriving together are as loud as either.
    fn gain(self) -> f32 {
        (self.at * FRAC_PI_2).sin()
    }

    fn gone(self) -> bool {
        self.leaving && self.at <= 0.0
    }
}

/// The gains of the bed of the place left and of the place walked into,
/// `k` of the way from the one to the other (`arch::Passage::sound`): at
/// equal power, as their [`Fade`]s cross them.
pub(crate) fn crossfade(k: f32) -> (f32, f32) {
    let k = k.clamp(0.0, 1.0);
    let leaving = Fade {
        at: 1.0 - k,
        leaving: true,
    };
    let coming = Fade {
        at: k,
        leaving: false,
    };
    (leaving.gain(), coming.gain())
}

/// How much of the beds is let through: all of it in play, less under a
/// screen that holds the world, none when paused or muted. It moves in
/// short ramps, never a step, so nothing clicks.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hush {
    level: f32,
}

impl Default for Hush {
    fn default() -> Self {
        Hush { level: 1.0 }
    }
}

impl Hush {
    fn tick(&mut self, dt: f32, muted: bool, paused: bool, held: bool) {
        let (target, secs) = if muted {
            (0.0, MUTE_FADE)
        } else if paused {
            (0.0, PAUSE_FADE)
        } else if held {
            (DUCK, PAUSE_FADE)
        } else {
            (1.0, PAUSE_FADE)
        };
        let step = dt.min(FADE_STEP) / secs;
        self.level = if self.level < target {
            (self.level + step).min(target)
        } else {
            (self.level - step).max(target)
        };
    }
}

/// Whether sound can be heard yet. A browser keeps sound suspended until
/// the first key or tap, and whatever is started before then piles up and
/// plays all at once when it comes: so on the web a bed waits, and starts
/// from silence when sound does.
#[derive(Clone, Copy, Debug, Default)]
struct Wake {
    gestured: bool,
}

impl Wake {
    /// `needs_gesture`: sound waits for a key or tap here (the web).
    /// `page`: whether the page's sound is running, where the page can say.
    /// `gesture`: a key or tap this frame.
    fn awake(&mut self, needs_gesture: bool, page: Option<bool>, gesture: bool) -> bool {
        self.gestured |= gesture;
        !needs_gesture || page.unwrap_or(self.gestured)
    }
}

/// Whether the page's sound is running: the web page counts its audio
/// contexts and tells their states (`zrpg.sound()` in `web/index.html`).
/// `None` where there is no page, or it cannot say.
#[cfg(target_arch = "wasm32")]
fn page_sound() -> Option<bool> {
    use js_sys::wasm_bindgen::{JsCast, JsValue};
    use js_sys::{Array, Function, Reflect};
    let window = web_sys::window()?;
    let page = Reflect::get(&window, &JsValue::from_str("zrpg")).ok()?;
    let sound = Reflect::get(&page, &JsValue::from_str("sound"))
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    let states = sound.call0(&page).ok()?.dyn_into::<Array>().ok()?;
    Some(
        states
            .iter()
            .any(|state| state.as_string().as_deref() == Some("running")),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn page_sound() -> Option<bool> {
    None
}

/// Any key, button or tap: what a browser takes as leave to make sound.
#[derive(SystemParam)]
struct Gesture<'w> {
    actions: Res<'w, Actions>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    touches: Option<Res<'w, Touches>>,
}

impl Gesture<'_> {
    fn made(&self) -> bool {
        Action::ALL.iter().any(|&a| self.actions.just_pressed(a))
            || (self.keys.as_ref()).is_some_and(|k| k.get_just_pressed().len() > 0)
            || (self.mouse.as_ref()).is_some_and(|m| m.get_just_pressed().len() > 0)
            || (self.touches.as_ref())
                .is_some_and(|t| t.any_just_pressed() || t.any_just_released())
    }
}

/// The beds' state.
#[derive(Resource)]
pub(crate) struct Ambience {
    /// Sound waits for a first key or tap (the web).
    needs_gesture: bool,
    wake: Wake,
    hush: Hush,
    /// Seconds the beds have played: their loops drift by it.
    clock: f32,
    playing: Option<Playing>,
    /// Beds started so far, so no two schedules are alike.
    started: u64,
    /// The next place's bed, made ahead of the step into it (`ahead.rs`).
    ahead: BedAhead,
}

/// A bed made ahead, a stretch of samples a step ([`Ambience::make_ahead`]).
#[derive(Default)]
struct BedAhead {
    bed: Option<Bed>,
    /// Its making, under way.
    making: Option<Steps<BedMade>>,
    cues: Option<Vec<synth::Cue>>,
    /// Its loop and its one-shots, as sounds, once made.
    made: Option<BedSounds>,
}

/// A bed's loop and its one-shots (by cue, then take), as sounds.
type BedSounds = (Handle<AudioSource>, Vec<Vec<Handle<AudioSource>>>);

/// A bed as made ahead: its one-shots, and its loop and the one-shots'
/// takes (by cue) as WAV files.
type BedMade = (Vec<synth::Cue>, Vec<u8>, Vec<Vec<Vec<u8>>>);

/// Make `bed` a stretch at a time: its loop, its one-shots, then each as a
/// WAV file, as `play_beds` would make them at once.
async fn make_bed(bed: Bed) -> BedMade {
    let layer = synth::bed_layer_steps(bed).await;
    let cues = synth::bed_cues_steps(bed).await;
    let layer = synth::wav_steps(&layer).await;
    let mut takes = Vec::with_capacity(cues.len());
    for cue in &cues {
        let mut wavs = Vec::with_capacity(cue.takes.len());
        for take in &cue.takes {
            wavs.push(synth::wav_steps(take).await);
        }
        takes.push(wavs);
    }
    (cues, layer, takes)
}

impl Ambience {
    /// One step of making `floor`'s bed ahead of the step into it, unless
    /// it is the one playing: a stretch of its loop's samples, or of a
    /// one-shot's, or of one made into a sound. True once there is nothing
    /// more to do. (A bed takes a few hundredths of a second to make, too
    /// much for one frame at once.)
    pub(crate) fn make_ahead(&mut self, floor: &Floor, sources: &mut Assets<AudioSource>) -> bool {
        let bed = bed_of(floor);
        if self.playing.as_ref().is_some_and(|p| p.bed == bed) {
            return true;
        }
        let ahead = &mut self.ahead;
        if ahead.bed != Some(bed) {
            *ahead = BedAhead {
                bed: Some(bed),
                ..default()
            };
        }
        if ahead.made.is_some() {
            return true;
        }
        let _span = crate::spans::span("ahead:bed");
        let making = ahead
            .making
            .get_or_insert_with(|| Steps::new(make_bed(bed)));
        let Some((cues, layer, takes)) = making.step() else {
            return false;
        };
        ahead.making = None;
        let mut add = |bytes: Vec<u8>| {
            sources.add(AudioSource {
                bytes: bytes.into(),
            })
        };
        let layer = add(layer);
        let takes = takes
            .into_iter()
            .map(|cue| cue.into_iter().map(&mut add).collect())
            .collect();
        ahead.cues = Some(cues);
        ahead.made = Some((layer, takes));
        true
    }
}

impl Default for Ambience {
    fn default() -> Self {
        Ambience {
            needs_gesture: cfg!(target_arch = "wasm32"),
            wake: Wake::default(),
            hush: Hush::default(),
            clock: 0.0,
            playing: None,
            started: 0,
            ahead: BedAhead::default(),
        }
    }
}

/// The bed of the place you are in.
struct Playing {
    bed: Bed,
    /// Its loop, until that has been started.
    layer: Option<Handle<AudioSource>>,
    /// Its one-shots: by cue, then take.
    takes: Vec<Vec<Handle<AudioSource>>>,
    schedule: Schedule,
}

/// A bed's loop, playing.
#[derive(Component)]
struct BedLayer {
    bed: Bed,
    fade: Fade,
    /// The volume it was last given.
    level: f32,
}

/// One of a bed's one-shots, sounding.
#[derive(Component)]
struct BedCue {
    bed: Bed,
    /// Its own loudness, before any fade.
    gain: f32,
    /// Seconds of it left.
    left: f32,
    /// The volume it was last given.
    level: f32,
}

/// Pause a sink, or let it play on from where it stopped.
fn hold_still(sink: &impl AudioSinkPlayback, stopped: bool) {
    if stopped != sink.is_paused() {
        if stopped {
            sink.pause();
        } else {
            sink.play();
        }
    }
}

/// Where a one-shot comes from, from the listener: level with the ears, at
/// its bearing, its distance off.
fn shot_offset(shot: &Shot) -> Vec3 {
    Vec3::new(shot.bearing.sin(), 0.0, shot.bearing.cos()) * shot.distance
}

/// Keeps the place's bed playing: makes it when the place changes (a new
/// floor, a new run, a run resumed), starts it once sound can be heard and
/// crosses to it from the last one, sets every bed sound's volume each
/// frame, and plays the one-shots when the schedule says.
#[allow(clippy::too_many_arguments)]
fn play_beds(
    mut commands: Commands,
    time: Res<Time>,
    run: Res<Run>,
    hold: Hold,
    muted: Res<Muted>,
    gesture: Gesture,
    mut sources: ResMut<Assets<AudioSource>>,
    mut ambience: ResMut<Ambience>,
    passage: Option<Res<crate::arch::Passage>>,
    ears: Query<&GlobalTransform, With<PlayerCamera>>,
    mut layers: Query<(Entity, &mut BedLayer, Option<&mut AudioSink>)>,
    mut cues: Query<(Entity, &mut BedCue, Option<&mut SpatialAudioSink>)>,
) {
    let ambience = &mut *ambience;
    let dt = time.delta_secs();
    let paused = hold.pause.is_paused();
    ambience
        .hush
        .tick(dt, muted.0, paused, hold.holds_the_game());
    let hush = ambience.hush.level;
    // Paused and faded out: every bed sound stops where it is.
    let stopped = paused && hush <= 0.0;
    let awake = ambience
        .wake
        .awake(ambience.needs_gesture, page_sound(), gesture.made());

    // A new place (or the first): its bed is made at once (with the floor,
    // while the screen is dark)...
    let wanted = bed_of(&run.floor);
    if ambience.playing.as_ref().is_none_or(|p| p.bed != wanted) {
        // Made ahead (`Ambience::make_ahead`), or made now.
        let ahead = std::mem::take(&mut ambience.ahead);
        let (layer, takes, cues) = match ahead {
            BedAhead {
                bed: Some(bed),
                made: Some((layer, takes)),
                cues: Some(cues),
                ..
            } if bed == wanted => (layer, takes, cues),
            _ => {
                let _span = crate::spans::span("audio:bed");
                let sound = synth::bed(wanted);
                let mut add = |samples: &[f32]| {
                    sources.add(AudioSource {
                        bytes: synth::wav(samples).into(),
                    })
                };
                let layer = add(&sound.layer);
                let takes = (sound.cues.iter())
                    .map(|cue| cue.takes.iter().map(|take| add(take)).collect())
                    .collect();
                (layer, takes, sound.cues)
            }
        };
        ambience.started += 1;
        let seed = run.run_seed ^ zrpg_core::rng::mix64(ambience.started);
        ambience.playing = Some(Playing {
            bed: wanted,
            layer: Some(layer),
            takes,
            schedule: Schedule::new(&cues, seed),
        });
    }
    // ...and starts as soon as sound can be heard: it comes in from
    // silence and the others go out.
    if let Some(playing) = ambience.playing.as_mut().filter(|_| awake)
        && let Some(layer) = playing.layer.take()
    {
        info!("sound bed: {}", playing.bed.name());
        // If this bed's loop is still on its way out, it turns back.
        let mut back = false;
        for (_, mut old, _) in &mut layers {
            old.fade.leaving = old.bed != playing.bed;
            back |= old.bed == playing.bed;
        }
        if !back {
            commands.spawn((
                AudioPlayer::new(layer),
                PlaybackSettings {
                    paused: stopped,
                    ..PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0))
                },
                BedLayer {
                    bed: playing.bed,
                    fade: Fade::default(),
                    level: 0.0,
                },
            ));
        }
    }

    // Walking into the next place: its bed (made ahead) comes in under this
    // one's from the first steps up to its arch, this one going out, at
    // equal power, the next all there by the swap. It starts at nothing,
    // on its way out, so a walk that turns away lets it go on the clock.
    let walk = passage
        .and_then(|p| {
            p.between()
                .map(|(from, to)| (bed_at(from), bed_at(to), p.sound))
        })
        .filter(|(from, to, _)| from != to);
    if let Some((_, to, k)) = walk
        && k > 0.0
        && awake
        && !layers.iter().any(|(_, l, _)| l.bed == to)
        && ambience.ahead.bed == Some(to)
        && let Some((layer, _)) = &ambience.ahead.made
    {
        commands.spawn((
            AudioPlayer::new(layer.clone()),
            PlaybackSettings {
                paused: stopped,
                ..PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0))
            },
            BedLayer {
                bed: to,
                fade: Fade {
                    at: 0.0,
                    leaving: true,
                },
                level: 0.0,
            },
        ));
    }
    // Only once the next bed is sounding does the walk take the two over.
    let walk = walk.filter(|(_, to, _)| layers.iter().any(|(_, l, _)| l.bed == *to));

    if !stopped {
        ambience.clock += dt.min(FADE_STEP);
    }
    // How far in each bed's loop is; its one-shots fade with it.
    let mut heard = [None; Bed::ALL.len()];
    for (entity, mut layer, sink) in &mut layers {
        layer.fade.tick(dt);
        // A walk takes its two beds over (and leaves their fades where it
        // has got to, for the clock to go on from).
        let walked = walk.and_then(|(from, to, k)| {
            let (leaving, coming) = crossfade(k);
            if layer.bed == to {
                layer.fade.at = k;
                Some(coming)
            } else if layer.bed == from {
                layer.fade.at = 1.0 - k;
                Some(leaving)
            } else {
                None
            }
        });
        if layer.fade.gone() {
            commands.entity(entity).despawn();
            continue;
        }
        let fade = walked.unwrap_or(layer.fade.gain());
        heard[layer.bed as usize] = Some(fade);
        layer.level = mix::bed(layer.bed).0 * fade * hush * layer.bed.drift(ambience.clock);
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(layer.level));
            hold_still(&*sink, stopped);
        }
    }
    for (entity, mut cue, sink) in &mut cues {
        if !stopped {
            cue.left -= dt;
        }
        let Some(fade) = heard[cue.bed as usize].filter(|_| cue.left > -CUE_GRACE) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        cue.level = cue.gain * fade * hush;
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(cue.level));
            hold_still(&*sink, stopped);
        }
    }

    // The next one-shot, from somewhere around you. None start while the
    // game is paused, or before sound can be heard and the loop is playing.
    if let Some(playing) =
        (ambience.playing.as_mut()).filter(|playing| awake && !paused && playing.layer.is_none())
        && let Some(shot) = playing.schedule.advance(dt.min(0.1))
    {
        let ear = ears.iter().next().map(|at| at.translation());
        let gain = mix::bed(playing.bed).1 * shot.gain;
        let level = gain * heard[playing.bed as usize].unwrap_or(0.0) * hush;
        let mut settings = PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(level))
            .with_speed(shot.speed)
            .with_spatial(true);
        settings.muted = muted.0;
        commands.spawn((
            AudioPlayer::new(playing.takes[shot.cue][shot.take].clone()),
            settings,
            Transform::from_translation(ear.unwrap_or_default() + shot_offset(&shot)),
            BedCue {
                bed: playing.bed,
                gain,
                left: shot.secs,
                level,
            },
        ));
    }
}

/// How loud a sound `offset` from a listener looking down -Z comes to each
/// ear (left, right): the arithmetic the game's spatial playback does, at
/// its scale and ear gap.
fn ear_gains(offset: Vec3) -> (f32, f32) {
    let emitter = offset * SPATIAL_SCALE;
    let ears = ears();
    let (left, right) = (
        emitter.distance(ears.left_ear_offset * SPATIAL_SCALE),
        emitter.distance(ears.right_ear_offset * SPATIAL_SCALE),
    );
    let lean = (left - right) / (EAR_GAP * SPATIAL_SCALE);
    let side = |lean: f32, distance: f32| {
        ((lean + 1.0) / 4.0 + 0.5).min(1.0) * (1.0 / (distance * distance)).min(1.0)
    };
    (side(lean, left), side(-lean, right))
}

/// A bed as the game plays it, for listening to and measuring outside the
/// game (see [`audition`]).
pub struct Audition {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    /// Seconds of loop before it comes round.
    pub loop_secs: f32,
    /// The mixer's levels: the loop's, and the one-shots' before distance.
    pub levels: (f32, f32),
    pub shots: Vec<Heard>,
}

/// One one-shot in an audition.
pub struct Heard {
    /// When it starts, in seconds.
    pub at: f32,
    pub cue: &'static str,
    pub take: usize,
    pub speed: f32,
    pub secs: f32,
    /// Its peak in each ear.
    pub left: f32,
    pub right: f32,
}

/// `secs` of a bed as the game plays it: its loop at the mixer's level and
/// drift, fading in as it does on arrival, with its one-shots when and
/// where the schedule puts them (`seed` picks the schedule). The listener
/// stands still, looking north; the two ears are mixed as the game's
/// spatial playback mixes them.
pub fn audition(bed: Bed, secs: f32, seed: u64) -> Audition {
    const FRAME: f32 = 1.0 / 60.0;
    let rate = synth::RATE as f32;
    let sound = synth::bed(bed);
    let (layer_gain, cue_gain) = mix::bed(bed);
    let len = (secs * rate) as usize;
    let mut fade = Fade::default();
    let mut left: Vec<f32> = (0..len)
        .map(|i| {
            let t = i as f32 / rate;
            if i % (FRAME * rate) as usize == 0 {
                fade.tick(FRAME);
            }
            sound.layer[i % sound.layer.len()] * layer_gain * bed.drift(t) * fade.gain()
        })
        .collect();
    let mut right = left.clone();
    let mut schedule = Schedule::new(&sound.cues, seed);
    let mut shots = Vec::new();
    for frame in 0..(secs / FRAME) as usize {
        let Some(shot) = schedule.advance(FRAME) else {
            continue;
        };
        let cue = &sound.cues[shot.cue];
        let take = &cue.takes[shot.take];
        let (to_left, to_right) = ear_gains(shot_offset(&shot));
        let gain = cue_gain * shot.gain;
        let start = (frame as f32 * FRAME * rate) as usize;
        // Played faster or slower, as the game does: read between samples.
        for i in 0..((take.len() - 1) as f32 / shot.speed) as usize {
            let Some((l, r)) = left.get_mut(start + i).zip(right.get_mut(start + i)) else {
                break;
            };
            let at = i as f32 * shot.speed;
            let (k, part) = (at as usize, at.fract());
            let s = (take[k] * (1.0 - part) + take[k + 1] * part) * gain;
            *l += s * to_left;
            *r += s * to_right;
        }
        shots.push(Heard {
            at: frame as f32 * FRAME,
            cue: cue.name,
            take: shot.take,
            speed: shot.speed,
            secs: shot.secs,
            left: 0.9 * gain * to_left,
            right: 0.9 * gain * to_right,
        });
    }
    Audition {
        left,
        right,
        loop_secs: sound.layer.len() as f32 / rate,
        levels: (layer_gain, cue_gain),
        shots,
    }
}

#[cfg(test)]
mod tests {
    use bevy::audio::Decodable;
    use zrpg_core::{Game, GenParams, Stage};

    use super::*;
    use crate::automap::MapMode;
    use crate::testing;

    #[test]
    fn a_gauntlet_blow_is_heard_once_and_a_spell_beside_it_still_is() {
        let hurt = |id| Event::EnemyHurt {
            id,
            damage: 2,
            staggered: false,
        };
        let punched = |met| Event::Punched {
            blow: Blow::LeftJab,
            met,
            runes: 1,
            charged: false,
        };
        // A spark's strike, then a jab landing, then a jab into the air.
        let events = [
            hurt(4),
            Event::Swung { hit: Some(5) },
            hurt(5),
            punched(Met::Creature),
            Event::Swung { hit: None },
            punched(Met::Air),
        ];
        assert_eq!(
            fist_hurts(&events),
            [false, false, true, false, false, false]
        );
    }

    #[test]
    fn a_held_button_cannot_stack_a_sound() {
        let mut gate = RateLimit::default();
        // Holding Spark Barrage on empty Chi: a refusal every frame for a
        // second at 60 fps.
        let played = (0..60)
            .filter(|&i| gate.allow(i as f64 / 60.0, REFUSAL_GAP))
            .count();
        assert_eq!(played, 3, "at 0, 0.4 and 0.8 s");
        // Once quiet for the gap, the next one plays at once.
        let mut gate = RateLimit::default();
        assert!(gate.allow(10.0, BUMP_GAP));
        assert!(!gate.allow(10.29, BUMP_GAP));
        assert!(gate.allow(10.31, BUMP_GAP));
    }

    /// The synthesized WAVs must decode with the same decoder the game uses.
    #[test]
    fn synthesized_sounds_decode() {
        for (name, samples) in synth::all() {
            let source = AudioSource {
                bytes: synth::wav(&samples).into(),
            };
            let decoded = source.decoder().count();
            assert_eq!(
                decoded,
                samples.len(),
                "{name} decoded to {decoded} samples"
            );
        }
        // A bed's loop and one of its one-shots, likewise.
        let bed = synth::bed(Bed::Crypt);
        for samples in [&bed.layer, &bed.cues[0].takes[0]] {
            let source = AudioSource {
                bytes: synth::wav(samples).into(),
            };
            assert_eq!(source.decoder().count(), samples.len());
        }
    }

    fn stage(theme: Theme) -> Option<Stage> {
        Some(Stage {
            theme,
            number: 1,
            first_floor: true,
        })
    }

    #[test]
    fn every_place_has_a_bed_of_its_own() {
        // Every stage theme has its own bed...
        let mut used = Vec::new();
        for theme in Theme::ALL {
            let floor = Floor {
                place: Place::Dungeon,
                stage: stage(theme),
                ..zrpg_core::ruins::floor()
            };
            let bed = bed_of(&floor);
            assert!(!used.contains(&bed), "{theme:?} shares {bed:?}");
            used.push(bed);
        }
        // ...the ruins theirs, the sanctum and every dream room theirs...
        assert_eq!(bed_of(&zrpg_core::ruins::floor()), Bed::Ruins);
        assert_eq!(bed_of(&zrpg_core::dream::sanctum()), Bed::Sanctum);
        for id in 0..zrpg_core::dream::count() as u8 {
            assert_eq!(bed_of(&zrpg_core::dream::floor(id)), Bed::Sanctum);
        }
        // ...and the dungeon before stages sounds like the crypt.
        let classic = Floor {
            place: Place::Dungeon,
            stage: None,
            ..zrpg_core::ruins::floor()
        };
        assert_eq!(bed_of(&classic), Bed::Crypt);
        // No bed goes unused.
        used.extend([Bed::Ruins, Bed::Sanctum]);
        for bed in Bed::ALL {
            assert!(used.contains(&bed), "{bed:?} is never played");
        }
        // Down real runs: every floor has the bed its place says, and a
        // run passes through all of them.
        let mut met = Vec::new();
        for seed in 0..4 {
            for depth in 1..=40 {
                let floor = Floor::for_depth(seed, depth, &GenParams::default());
                let bed = bed_of(&floor);
                match (floor.place, floor.stage) {
                    (Place::Ruins, _) => assert_eq!(bed, Bed::Ruins),
                    (Place::Dream(_), _) => assert_eq!(bed, Bed::Sanctum),
                    (Place::Dungeon, Some(stage)) => assert_eq!(bed, stage_bed(stage.theme)),
                    (Place::Dungeon, None) => assert_eq!(bed, Bed::Crypt),
                }
                if !met.contains(&bed) {
                    met.push(bed);
                }
            }
        }
        assert_eq!(met.len(), Bed::ALL.len(), "{met:?}");
    }

    #[test]
    fn fades_ramp_and_a_long_frame_cannot_make_one_jump() {
        // A cross-fade takes its time, at equal power throughout.
        let (mut arriving, mut leaving) = (
            Fade::default(),
            Fade {
                at: 1.0,
                leaving: true,
            },
        );
        let mut frames = 0;
        while !leaving.gone() {
            let before = (arriving.gain(), leaving.gain());
            arriving.tick(testing::DT);
            leaving.tick(testing::DT);
            frames += 1;
            let power = arriving.gain().powi(2) + leaving.gain().powi(2);
            assert!((power - 1.0).abs() < 1e-3, "power {power}");
            // No frame moves either by more than a fiftieth.
            assert!((arriving.gain() - before.0).abs() < 0.02);
            assert!((leaving.gain() - before.1).abs() < 0.02);
        }
        let secs = frames as f32 * testing::DT;
        assert!((secs - CROSSFADE).abs() < 0.05, "{secs} s");
        assert_eq!(arriving.gain(), 1.0);
        // A stalled frame (a floor being built) moves a fade no further
        // than a twentieth of a second would.
        let mut fade = Fade::default();
        fade.tick(3.0);
        assert!(fade.at <= FADE_STEP / CROSSFADE + 1e-6, "{}", fade.at);
        let mut hush = Hush::default();
        hush.tick(3.0, false, true, true);
        assert!(hush.level >= 1.0 - FADE_STEP / PAUSE_FADE - 1e-6);

        // Mute and pause take the beds to nothing in a ramp, and hold them
        // there; a screen that holds the world only ducks them.
        for (muted, paused, secs) in [(true, false, MUTE_FADE), (false, true, PAUSE_FADE)] {
            let mut hush = Hush::default();
            let mut steps = 0;
            while hush.level > 0.0 {
                let before = hush.level;
                hush.tick(testing::DT, muted, paused, paused);
                assert!(hush.level < before && before - hush.level < 0.2);
                steps += 1;
            }
            assert!((steps as f32 * testing::DT - secs).abs() < 0.03);
            hush.tick(testing::DT, muted, paused, paused);
            assert_eq!(hush.level, 0.0, "stays silent");
        }
        let mut hush = Hush::default();
        for _ in 0..60 {
            hush.tick(testing::DT, false, false, true);
        }
        assert_eq!(hush.level, DUCK);
        for _ in 0..60 {
            hush.tick(testing::DT, false, false, false);
        }
        assert_eq!(hush.level, 1.0);
    }

    #[test]
    fn on_the_web_sound_waits_for_a_key_or_tap() {
        // Elsewhere sound is there from the start.
        assert!(Wake::default().awake(false, None, false));
        // The web, where the page can say whether its sound runs: that is
        // what counts, whatever was pressed.
        let mut wake = Wake::default();
        assert!(!wake.awake(true, Some(false), false));
        assert!(
            !wake.awake(true, Some(false), true),
            "pressed, not yet running"
        );
        assert!(wake.awake(true, Some(true), false));
        assert!(!wake.awake(true, Some(false), false), "interrupted again");
        // The web, where it cannot say: the first key or tap, for good.
        let mut wake = Wake::default();
        assert!(!wake.awake(true, None, false));
        assert!(wake.awake(true, None, true));
        assert!(wake.awake(true, None, false));
    }

    /// The game's systems with the beds', headless. There is no sound card
    /// here, so no sink: the volume each bed sound was last given is kept
    /// on its component.
    fn bed_app(game: Game) -> App {
        let mut app = testing::app(game);
        // The asset store as the game has it, so that a sound nobody holds
        // any more is let go.
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .init_resource::<Muted>()
            .init_resource::<Ambience>()
            .add_systems(Update, (toggle_mute, play_beds).chain());
        app
    }

    /// A still corridor (nobody about) in a stage.
    fn corridor_in(theme: Theme) -> Game {
        let mut game = testing::corridor(8);
        game.floor.place = Place::Dungeon;
        game.floor.stage = stage(theme);
        game
    }

    /// Every loop playing: its bed, how far in, the volume it was given.
    fn layers(app: &mut App) -> Vec<(Bed, f32, f32)> {
        let mut query = app.world_mut().query::<&BedLayer>();
        let mut all: Vec<_> = query
            .iter(app.world())
            .map(|l| (l.bed, l.fade.gain(), l.level))
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all
    }

    /// Every one-shot sounding: seconds left, the volume it was given.
    fn cues(app: &mut App) -> Vec<(f32, f32)> {
        let mut query = app.world_mut().query::<&BedCue>();
        query.iter(app.world()).map(|c| (c.left, c.level)).collect()
    }

    /// The volume a bed's loop plays at, fully in: its mix level, give or
    /// take the drift.
    fn full(bed: Bed, level: f32) -> bool {
        let mix = mix::bed(bed).0;
        (0.8 * mix..=1.2 * mix).contains(&level)
    }

    #[test]
    fn a_bed_fades_in_and_crosses_to_the_next_when_the_place_changes() {
        let mut app = bed_app(corridor_in(Theme::Crypt));
        testing::frame(&mut app, &[]);
        assert_eq!(layers(&mut app), [(Bed::Crypt, 0.0, 0.0)], "starts silent");
        let mut last = 0.0;
        for _ in 0..30 {
            testing::frame(&mut app, &[]);
            let now = layers(&mut app)[0].2;
            assert!(now > last && now - last < 0.02 * mix::bed(Bed::Crypt).0 * 1.3);
            last = now;
        }
        testing::run_for(&mut app, &[], CROSSFADE);
        let [(Bed::Crypt, 1.0, level)] = layers(&mut app)[..] else {
            panic!("{:?}", layers(&mut app));
        };
        assert!(full(Bed::Crypt, level), "{level}");

        // Down the stairs into another stage: both play, crossing.
        app.world_mut().resource_mut::<Run>().floor.stage = stage(Theme::Tombs);
        testing::run_for(&mut app, &[], 0.5 * CROSSFADE);
        let [(crypt, out, _), (tombs, into, _)] = layers(&mut app)[..] else {
            panic!("{:?}", layers(&mut app));
        };
        assert_eq!((crypt, tombs), (Bed::Crypt, Bed::Tombs));
        assert!(
            out > 0.5 && out < 0.9 && into > 0.5 && into < 0.9,
            "{out} {into}"
        );
        assert!((out * out + into * into - 1.0).abs() < 0.05, "equal power");
        // Then only the new one, all the way in.
        testing::run_for(&mut app, &[], 0.5 * CROSSFADE + 0.1);
        let [(Bed::Tombs, 1.0, level)] = layers(&mut app)[..] else {
            panic!("{:?}", layers(&mut app));
        };
        assert!(full(Bed::Tombs, level), "{level}");

        // Back up before the old bed is gone: its loop turns round, and
        // there are never two of one bed.
        app.world_mut().resource_mut::<Run>().floor.stage = stage(Theme::Crypt);
        testing::run_for(&mut app, &[], 0.3);
        app.world_mut().resource_mut::<Run>().floor.stage = stage(Theme::Tombs);
        testing::run_for(&mut app, &[], 0.2);
        let now = layers(&mut app);
        assert_eq!(now.len(), 2, "{now:?}");
        assert_eq!((now[0].0, now[1].0), (Bed::Tombs, Bed::Crypt));
        testing::run_for(&mut app, &[], CROSSFADE);
        assert_eq!(layers(&mut app).len(), 1);
        assert_eq!(layers(&mut app)[0].0, Bed::Tombs);
    }

    #[test]
    fn a_run_resumed_or_restarted_plays_the_bed_of_where_it_is() {
        // Resumed deep down: that stage's bed, from the first frame.
        let mut app = bed_app(corridor_in(Theme::EmberDeep));
        testing::run_for(&mut app, &[], 0.5);
        assert_eq!(layers(&mut app)[0].0, Bed::Ember);
        assert_eq!(layers(&mut app).len(), 1);
        // A new run starts back in the ruins: the beds cross.
        let fresh = Game::new(9);
        let wanted = bed_of(&fresh.floor);
        assert_eq!(wanted, Bed::Ruins);
        *app.world_mut().resource_mut::<Run>() = Run(fresh);
        testing::frame(&mut app, &[]);
        testing::frame(&mut app, &[]);
        assert_eq!(layers(&mut app).len(), 2);
        testing::run_for(&mut app, &[], CROSSFADE + 0.1);
        let [(Bed::Ruins, 1.0, level)] = layers(&mut app)[..] else {
            panic!("{:?}", layers(&mut app));
        };
        assert!(full(Bed::Ruins, level), "{level}");
    }

    #[test]
    fn only_the_bed_of_the_place_is_held_in_memory() {
        let held = |app: &App| app.world().resource::<Assets<AudioSource>>().len();
        // A bed's sounds: its loop and every take of its one-shots.
        let sounds = |bed: Bed| {
            let takes: usize = synth::bed(bed).cues.iter().map(|c| c.takes.len()).sum();
            1 + takes
        };
        let mut app = bed_app(corridor_in(Theme::Crypt));
        testing::run_for(&mut app, &[], 3.0);
        assert_eq!(held(&app), sounds(Bed::Crypt));
        // On the stairs the new bed is held, and of the old one only what
        // is still sounding: its loop, and any one-shot in the air...
        app.world_mut().resource_mut::<Run>().floor.stage = stage(Theme::Catacombs);
        testing::run_for(&mut app, &[], 0.5 * CROSSFADE);
        let crossing = held(&app);
        assert!(
            crossing > sounds(Bed::Catacombs),
            "the old loop still plays"
        );
        assert!(crossing <= sounds(Bed::Catacombs) + 1 + Schedule::MAX_SOUNDING);
        // ...and once the new one is in, the old one is gone altogether:
        // place after place, only one is ever kept.
        testing::run_for(&mut app, &[], CROSSFADE);
        assert_eq!(held(&app), sounds(Bed::Catacombs));
        for theme in [Theme::EmberDeep, Theme::Haunted, Theme::Crypt] {
            app.world_mut().resource_mut::<Run>().floor.stage = stage(theme);
            testing::run_for(&mut app, &[], 12.0);
            assert_eq!(held(&app), sounds(stage_bed(theme)), "{theme:?}");
        }
    }

    #[test]
    fn mute_silences_the_bed_and_brings_it_back() {
        let mut app = bed_app(corridor_in(Theme::Catacombs));
        testing::run_for(&mut app, &[], 3.0);
        assert!(full(Bed::Catacombs, layers(&mut app)[0].2));

        testing::press(&mut app, &[Action::Mute]);
        assert!(app.world().resource::<Muted>().0);
        testing::run_for(&mut app, &[], MUTE_FADE + 0.05);
        assert_eq!(layers(&mut app)[0].2, 0.0, "the loop is silent");
        // It stays silent, and so does every one-shot: those sounding, and
        // those that start while muted (which start muted, like any sound).
        let mut query = app
            .world_mut()
            .query::<(Entity, &BedCue, &PlaybackSettings)>();
        let before: Vec<Entity> = query.iter(app.world()).map(|(e, ..)| e).collect();
        let mut started = 0;
        for _ in 0..600 {
            testing::frame(&mut app, &[]);
            assert_eq!(layers(&mut app)[0].2, 0.0);
            assert!(cues(&mut app).iter().all(|&(_, level)| level == 0.0));
            for (entity, _, settings) in query.iter(app.world()) {
                if !before.contains(&entity) {
                    assert!(settings.muted, "started unmuted while muted");
                    started += 1;
                }
            }
        }
        assert!(started > 0, "no one-shot started in ten seconds");

        testing::press(&mut app, &[Action::Mute]);
        testing::run_for(&mut app, &[], PAUSE_FADE + 0.05);
        assert!(full(Bed::Catacombs, layers(&mut app)[0].2), "and back");
        // A bed that starts while muted starts silent too.
        testing::press(&mut app, &[Action::Mute]);
        app.world_mut().resource_mut::<Run>().floor.stage = stage(Theme::Haunted);
        testing::run_for(&mut app, &[], CROSSFADE + 0.5);
        assert_eq!(layers(&mut app), [(Bed::Haunted, 1.0, 0.0)]);
    }

    #[test]
    fn pause_stops_the_bed_and_resume_brings_it_back() {
        let mut app = bed_app(corridor_in(Theme::Catacombs));
        // Long enough for one-shots to be sounding.
        testing::run_for(&mut app, &[], 6.0);
        assert!(full(Bed::Catacombs, layers(&mut app)[0].2));

        testing::press(&mut app, &[Action::Pause]);
        assert!(app.world().resource::<crate::pause::Pause>().is_paused());
        // It ducks away in a quarter of a second...
        testing::run_for(&mut app, &[], PAUSE_FADE + 0.05);
        assert_eq!(layers(&mut app)[0].2, 0.0);
        // ...and holds still: no new one-shot starts, those in the air
        // wait where they were, the loop's drift stands.
        let (held, clock) = (cues(&mut app), app.world().resource::<Ambience>().clock);
        testing::run_for(&mut app, &[], 30.0);
        assert_eq!(cues(&mut app), held);
        assert_eq!(app.world().resource::<Ambience>().clock, clock);
        assert_eq!(layers(&mut app)[0].2, 0.0);

        testing::press(&mut app, &[Action::Pause]);
        assert!(!app.world().resource::<crate::pause::Pause>().is_paused());
        testing::run_for(&mut app, &[], PAUSE_FADE + 0.05);
        assert!(full(Bed::Catacombs, layers(&mut app)[0].2), "and back");
        // One-shots go on from there.
        let before = app.world().resource::<Ambience>().clock;
        testing::run_for(&mut app, &[], 10.0);
        assert!(app.world().resource::<Ambience>().clock > before + 9.0);

        // A screen that holds the world (here the full map) only ducks it.
        *app.world_mut().resource_mut::<MapMode>() = MapMode::Full;
        testing::run_for(&mut app, &[], PAUSE_FADE + 0.05);
        let ducked = layers(&mut app)[0].2 / mix::bed(Bed::Catacombs).0;
        assert!((0.8 * DUCK..=1.2 * DUCK).contains(&ducked), "{ducked}");
    }

    #[test]
    fn pause_stills_the_fires_and_the_arches_too() {
        let mut app = bed_app(corridor_in(Theme::Catacombs));
        app.add_systems(Update, still_the_loops);
        let fire = app.world_mut().spawn(Standing::at(0.5)).id();
        let heard = |app: &App| {
            let s = app.world().get::<Standing>(fire).unwrap();
            (s.level, s.stopped)
        };
        testing::run_for(&mut app, &[], 0.5);
        assert_eq!(heard(&app), (0.5, false));
        testing::press(&mut app, &[Action::Pause]);
        testing::run_for(&mut app, &[], PAUSE_FADE + 0.05);
        assert_eq!(heard(&app), (0.0, true));
        testing::press(&mut app, &[Action::Pause]);
        testing::run_for(&mut app, &[], PAUSE_FADE + 0.05);
        assert_eq!(heard(&app), (0.5, false));
    }

    #[test]
    fn a_killing_blow_is_heard_from_where_the_creature_stood() {
        let mut g = testing::corridor(8);
        let at = GridPos::new(3, 1);
        g.enemies = vec![zrpg_core::Enemy::of_kind(4, at, EnemyKind::Mummy)];
        let mut seen = LastSeen::default();
        seen.look(&g);
        g.enemies.clear();
        seen.look(&g);
        assert_eq!(seen.find(4), Some((at, EnemyKind::Mummy)));
        // Another floor's creatures are others.
        g.depth += 1;
        seen.look(&g);
        assert_eq!(seen.find(4), None);
    }

    #[test]
    fn on_the_web_the_bed_starts_at_the_first_key_and_from_silence() {
        let mut app = bed_app(corridor_in(Theme::Catacombs));
        app.world_mut().resource_mut::<Ambience>().needs_gesture = true;
        // Nothing is started into a sound system that is not running yet:
        // no loop, and no one-shots to pile up and all play at once later.
        testing::run_for(&mut app, &[], 20.0);
        assert!(layers(&mut app).is_empty() && cues(&mut app).is_empty());
        // The first key: the bed starts then, from silence, and fades in.
        testing::press(&mut app, &[Action::TurnLeft]);
        assert_eq!(layers(&mut app).len(), 1);
        assert!(layers(&mut app)[0].2 < 0.05 * mix::bed(Bed::Catacombs).0);
        assert!(cues(&mut app).is_empty(), "its one-shots come later");
        testing::run_for(&mut app, &[], CROSSFADE + 0.1);
        assert!(full(Bed::Catacombs, layers(&mut app)[0].2));
        testing::run_for(&mut app, &[], 20.0);
        assert!(app.world().resource::<Ambience>().started == 1);
    }

    #[test]
    fn one_shots_come_from_around_you_and_never_pile_up() {
        let mut app = bed_app(corridor_in(Theme::Catacombs));
        // Your ears are where the camera is.
        let ear = Vec3::new(2.5, 0.5, 1.5);
        let mut cams = app
            .world_mut()
            .query_filtered::<Entity, With<PlayerCamera>>();
        let cam = cams.single(app.world()).unwrap();
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(ear));
        let (cue_mix, mut seen, mut most) = (mix::bed(Bed::Catacombs).1, Vec::new(), 0);
        let (mut to_the_east, mut to_the_west) = (0, 0);
        // Two minutes with no sound card: nothing ends a one-shot but the
        // bed's own housekeeping.
        for _ in 0..120 * 60 {
            testing::frame(&mut app, &[]);
            let mut query = app
                .world_mut()
                .query::<(Entity, &BedCue, &PlaybackSettings, &Transform)>();
            let alive: Vec<_> = query.iter(app.world()).collect();
            // A couple sounding, and one or two just ended and not yet
            // cleared away.
            most = most.max(alive.len());
            for (entity, cue, settings, at) in alive {
                if seen.contains(&entity) {
                    continue;
                }
                seen.push(entity);
                // Each comes from somewhere 3 to 8 cells off, level with
                // you, and is played quietly from there.
                let offset = at.translation - ear;
                assert!((3.0..=8.0).contains(&offset.length()), "{offset}");
                assert!(offset.y.abs() < 1e-3);
                if offset.x > 0.0 {
                    to_the_east += 1;
                } else {
                    to_the_west += 1;
                }
                assert!(settings.spatial && matches!(settings.mode, PlaybackMode::Despawn));
                assert!(cue.gain <= cue_mix * 1.01 && cue.gain > 0.0);
                assert!((0.85..=1.2).contains(&settings.speed));
            }
        }
        assert!(
            seen.len() > 30,
            "only {} one-shots in two minutes",
            seen.len()
        );
        assert!(most <= Schedule::MAX_SOUNDING + 2, "{most} at once");
        assert!(
            cues(&mut app).len() <= Schedule::MAX_SOUNDING + 2,
            "they are cleared away"
        );
        // They come from every side.
        assert!(
            to_the_east > 10 && to_the_west > 10,
            "{to_the_east} east, {to_the_west} west"
        );
    }

    #[test]
    fn every_fire_crackles_the_whole_loop_from_its_own_start() {
        let lp = synth::crackle(16);
        let loops = crackle_loops(lp.clone());
        assert_eq!(loops.len(), CRACKLE_STARTS);
        for (i, turned) in loops.iter().enumerate() {
            // All of it, whichever point it begins from.
            assert_eq!(turned.len(), lp.len());
            let at = i * lp.len() / CRACKLE_STARTS;
            assert_eq!(turned[0], lp[at]);
            assert_eq!(turned[lp.len() - at - 1], lp[lp.len() - 1]);
        }
        assert_ne!(loops[0], loops[1]);
    }

    #[test]
    fn a_far_sound_is_quieter_and_a_side_sound_leans() {
        let (ahead, _) = ear_gains(Vec3::new(0.0, 0.0, -4.0));
        let (far, _) = ear_gains(Vec3::new(0.0, 0.0, -8.0));
        assert!(far < ahead / 3.0 && ahead <= 1.0, "{ahead} {far}");
        let (left, right) = ear_gains(Vec3::new(4.0, 0.0, 0.0));
        let (mirror_left, mirror_right) = ear_gains(Vec3::new(-4.0, 0.0, 0.0));
        // A sound on the right is louder in the right ear, and clearly.
        assert!(right - left > 0.2 * right, "{left} {right}");
        assert!(
            (left - mirror_right).abs() < 0.02 * left,
            "{left} {mirror_right}"
        );
        assert!((right - mirror_left).abs() < 0.02 * right);
        // Dead ahead and dead behind sound alike in both ears.
        let (l, r) = ear_gains(Vec3::new(0.0, 0.0, 5.0));
        assert!((l - r).abs() < 1e-4);
    }

    #[test]
    fn every_bed_sits_well_under_a_footstep() {
        let step = synth::footstep(100, 1.0);
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let peak = |s: &[f32]| s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let (step_rms, step_peak) = (rms(&step) * mix::STEP, peak(&step) * mix::STEP);
        for bed in Bed::ALL {
            // Half a minute as the game plays it, one-shots and all.
            let heard = audition(bed, 30.0, 3);
            assert!(!heard.shots.is_empty(), "{bed:?}: no one-shots in 30 s");
            for side in [&heard.left, &heard.right] {
                // Under a third of a footstep's level (10 dB), and its
                // loudest moment under half a footstep's peak (6 dB).
                assert!(
                    rms(side) < step_rms / 3.0,
                    "{bed:?}: {} vs {step_rms}",
                    rms(side)
                );
                assert!(
                    peak(side) < step_peak / 2.0,
                    "{bed:?}: {} vs {step_peak}",
                    peak(side)
                );
                assert!(rms(side) > step_rms / 30.0, "{bed:?} cannot be heard");
            }
            // It fades in from nothing.
            assert!(heard.left[0].abs() < 1e-3 && heard.right[0].abs() < 1e-3);
            // No one-shot is loud: the nearest peaks 6 dB under a
            // footstep's peak at the least.
            for shot in &heard.shots {
                assert!(
                    shot.left.max(shot.right) < step_peak / 2.0,
                    "{bed:?} {}",
                    shot.cue
                );
            }
        }
    }

    /// Going through any arch, under the place's own pitched draught, the
    /// same one note sounds: at the same pitch whatever the place, a low
    /// tone, and quieter than the draught over it.
    #[test]
    fn every_arch_sounds_one_note_under_its_draught() {
        use zrpg_core::dungeon::Whereabouts;
        use zrpg_core::{Place, Theme};
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let all = crate::synth::all();
        let cue = |name: &str| all.iter().find(|(n, _)| *n == name).unwrap().1.clone();
        let mut places: Vec<Whereabouts> = Theme::ALL
            .iter()
            .map(|&t| Whereabouts {
                place: Place::Dungeon,
                theme: Some(t),
            })
            .collect();
        places.extend(
            [
                Place::Dream(0),
                Place::Dream(4),
                Place::Ruins,
                Place::Dungeon,
            ]
            .map(|place| Whereabouts { place, theme: None }),
        );
        let mut draughts = Vec::new();
        for next in places {
            let sounds = crossing_sounds(next);
            let find = |name: &str| *sounds.iter().find(|(n, ..)| *n == name).unwrap();
            let (_, tone_level, tone_speed) = find("threshold");
            let (_, draught_level, draught_speed) = find("draught");
            assert_eq!(tone_speed, 1.0, "{next:?}");
            draughts.push(draught_speed);
            // Quieter than the draught, by the meter, as played.
            let (tone, draught) = (cue("threshold"), cue("draught"));
            assert!(
                rms(&tone) * tone_level < rms(&draught) * draught_level * 0.8,
                "{next:?}"
            );
        }
        // The draughts are pitched by place; the note is not.
        draughts.sort_by(f32::total_cmp);
        draughts.dedup();
        assert!(draughts.len() >= 4, "{draughts:?}");
        // One low note: its pitch, by its rising zero crossings over its
        // loudest second, is the threshold's.
        let tone = cue("threshold");
        let rate = crate::synth::RATE as f32;
        let (from, to) = ((0.4 * rate) as usize, (1.4 * rate) as usize);
        let rising = tone[from..to]
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count() as f32;
        let hz = rising / ((to - from) as f32 / rate);
        assert!(
            (hz - crate::synth::THRESHOLD_HZ).abs() < 3.0,
            "{hz} Hz, not {}",
            crate::synth::THRESHOLD_HZ
        );
        const { assert!(crate::synth::THRESHOLD_HZ < 200.0) };
    }

    #[test]
    fn a_walk_crosses_two_beds_at_equal_power_the_next_all_there_at_the_end() {
        let mut last = crossfade(0.0);
        assert!(last.0 == 1.0 && last.1 == 0.0, "{last:?}");
        for i in 1..=100 {
            let k = i as f32 / 100.0;
            let (leaving, coming) = crossfade(k);
            // Together as loud as either alone, all the way.
            assert!(
                (leaving * leaving + coming * coming - 1.0).abs() < 1e-5,
                "{k}"
            );
            // The one going only quieter, the one coming only louder.
            assert!(leaving <= last.0 && coming >= last.1, "{k}");
            last = (leaving, coming);
        }
        assert!(last.0.abs() < 1e-6 && (last.1 - 1.0).abs() < 1e-6);
        // Each place's bed is its floors' (a walk names places, not floors).
        for seed in 0..6u64 {
            let mut g = Game::new(seed);
            for _ in 0..12 {
                assert_eq!(bed_at(g.floor.whereabouts()), bed_of(&g.floor));
                g.player.pos = g.floor.stairs;
                g.apply(zrpg_core::Command::Descend, &mut Vec::new());
            }
        }
    }
}
