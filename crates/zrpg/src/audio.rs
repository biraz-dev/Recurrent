//! Sound. Every effect is synthesized at startup (see `synth.rs`) and played
//! in response to game events. Zombie sounds and torch crackle come from
//! where they happen, panned and fading with distance, so you can hear which
//! way a zombie is coming and when it is about to strike. A quiet room tone
//! loops underneath everything. `M` mutes.

use std::time::Duration;

use bevy::audio::{
    AudioSinkPlayback, DefaultSpatialScale, PlaybackMode, SpatialAudioSink, SpatialListener,
    SpatialScale, Volume,
};
use bevy::prelude::*;
use zrpg_core::archery::Missile;
use zrpg_core::{EnemyKind, Event, GridPos, Spell, Tile};

use crate::input::{Action, Actions};
use crate::level::cell_center;
use crate::lighting::Flame;
use crate::synth;
use crate::view::PlayerCamera;
use crate::weapon_view::Shown;
use crate::{Frame, Run};

/// The mixer: each sound's loudness, in one place (linear gain).
mod mix {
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
    pub const STAIRS: f32 = 0.5;
    pub const AMBIENCE: f32 = 0.25;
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
}

/// Rodio fades spatial sounds with the inverse square of distance, which is
/// steep at one world unit per cell; this keeps a zombie three cells away
/// clearly audible.
const SPATIAL_SCALE: f32 = 0.45;
/// Distance between the listener's ears, in world units.
const EAR_GAP: f32 = 0.3;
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
            .add_systems(Startup, synthesize)
            .add_systems(PostStartup, (listen, start_ambience))
            .add_systems(
                Update,
                (toggle_mute, play_event_sounds, crackle_torches).in_set(Frame::Present),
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
    stairs: Handle<AudioSource>,
    ambience: Handle<AudioSource>,
    crackle: Handle<AudioSource>,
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
        stairs: add(synth::stairs(14)),
        ambience: add(synth::ambience(15)),
        crackle: add(synth::crackle(16)),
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
    });
}

/// The player's ears ride on the camera, so sounds pan as you turn.
fn listen(mut commands: Commands, cams: Query<Entity, With<PlayerCamera>>) {
    for cam in &cams {
        commands.entity(cam).insert(SpatialListener::new(EAR_GAP));
    }
}

fn start_ambience(mut commands: Commands, sounds: Res<Sounds>) {
    commands.spawn((
        AudioPlayer::new(sounds.ambience.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(mix::AMBIENCE)),
    ));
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
) {
    let muted = muted.0;
    let now = time.elapsed_secs_f64();
    let (bumps, refusals) = &mut *gates;
    let enemy_at = |id| {
        run.enemies
            .iter()
            .find(|e| e.id == id)
            .map(|e| ear_level(e.pos))
    };
    let voice_of = |id| {
        run.enemies
            .iter()
            .find(|e| e.id == id)
            .map_or(1.0, |e| voice(e.kind))
    };
    for event in shown.iter() {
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
            Event::Moved { to, .. } if run.floor.map.get(to) == Tile::StairsDown => {
                sfx(&sounds.stairs, mix::STAIRS, None)
            }
            Event::Moved { .. } => {
                let step = &sounds.steps[*count as usize % sounds.steps.len()];
                sfx(step, mix::STEP, None)
            }
            Event::Turned { .. } => sfx(&sounds.turn, mix::TURN, None),
            Event::Bumped { .. } if bumps.allow(now, BUMP_GAP) => {
                sfx(&sounds.bump, mix::BUMP, None)
            }
            Event::Bumped { .. } => {}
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
            Event::Dodged { id } => sfx(&sounds.whiff, mix::WHIFF, enemy_at(id)),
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
        }
    }
}

/// Every new fire (a torch, a brazier, a pair of candles) gets its own
/// crackle, started at a different point in the loop so neighbouring fires
/// don't crackle in unison. Ghost lights and lantern flames are quiet.
fn crackle_torches(
    mut commands: Commands,
    flames: Query<(Entity, &Flame), Added<Flame>>,
    sounds: Res<Sounds>,
    muted: Res<Muted>,
    mut count: Local<u32>,
) {
    for (flame, _) in flames.iter().filter(|(_, f)| f.crackles()) {
        *count = count.wrapping_add(1);
        let offset = (zrpg_core::rng::mix64(*count as u64) % 2000) as f32 / 1000.0;
        let mut settings = PlaybackSettings {
            mode: PlaybackMode::Loop,
            volume: Volume::Linear(mix::CRACKLE),
            start_position: Some(Duration::from_secs_f32(offset)),
            ..PlaybackSettings::LOOP
        }
        .with_spatial(true);
        settings.muted = muted.0;
        commands
            .entity(flame)
            .insert((AudioPlayer::new(sounds.crackle.clone()), settings));
    }
}

fn toggle_mute(
    actions: Res<Actions>,
    mut muted: ResMut<Muted>,
    mut sinks: Query<&mut AudioSink>,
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

#[cfg(test)]
mod tests {
    use bevy::audio::Decodable;

    use super::*;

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
    }
}
