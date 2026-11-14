//! The first-person camera. Commands resolve instantly in `zrpg_core`; this
//! module eases the camera from the old pose to the new one, buffering one
//! command so quick taps are never dropped.
//!
//! A tap glides one cell, easing in and out. Holding the key walks on at a
//! steady pace: the first step eases in, the steps between keep their speed
//! from cell to cell, and the last eases out when the key is let go or the
//! way on is blocked. Turns always ease in and out.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use zrpg_core::{Command, Event, Facing, Game, GridPos, Step, Tile, Turn};

use crate::atmosphere::Look;
use crate::auto::Bot;
use crate::input::{Action, Actions};
use crate::level::{GroundHeights, WALL_HEIGHT, cell_center, grid_dir};
use crate::screen::{LowResTarget, world_target};
use crate::{Frame, GameEvent, Run, publish};

const STEP_SECS: f32 = 0.16;
/// A held walk's steady pace, in cells per second: a cell a step.
const PACE: f32 = 1.0 / STEP_SECS;
/// A press held this long is a walk, not a tap: its step stops easing out
/// and keeps the pace into the next.
const HOLD_SECS: f32 = 0.06;
const TURN_SECS: f32 = 0.13;
const BUMP_SECS: f32 = 0.14;
const BUMP_DEPTH: f32 = 0.08;
/// How long an attack press is remembered at least; a press while the
/// swing cools down is kept until the next swing is allowed, and
/// `ATTACK_GRACE_SECS` more (waiting for Chi, if short).
const ATTACK_BUFFER_SECS: f32 = 0.25;
const ATTACK_GRACE_SECS: f32 = 0.1;
const SHAKE_SECS: f32 = 0.25;
const SHAKE_SIZE: f32 = 0.04;
const DEATH_SECS: f32 = 0.7;
/// Fade to black while sinking down the stairs, then fade the new floor in.
const DESCEND_SECS: f32 = 0.45;
const ARRIVE_SECS: f32 = 0.4;
pub const EYE_HEIGHT: f32 = WALL_HEIGHT * 0.5;
/// Stand a little behind the cell centre so the side walls of the current
/// cell stay in view, as in the classics.
pub(crate) const EYE_BACK: f32 = 0.25;
pub(crate) const FOV_DEGREES: f32 = 60.0;

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            .init_resource::<ScreenFade>()
            .add_systems(Update, drive_player.in_set(Frame::Command))
            .add_systems(
                Update,
                (react_to_events, animate_camera)
                    .chain()
                    .in_set(Frame::Present),
            );
    }
}

#[derive(Component)]
pub struct PlayerCamera;

/// How black the screen is (0 = clear, 1 = black), for floor transitions.
#[derive(Resource, Default)]
pub struct ScreenFade(pub f32);

/// Camera pose: position on the grid plane and yaw in radians (unwrapped, so
/// turning never takes the long way round).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    pos: Vec3,
    yaw: f32,
}

impl Pose {
    fn at(cell: GridPos, facing: Facing) -> Self {
        Pose {
            pos: cell_center(cell),
            yaw: yaw_of(facing),
        }
    }
}

/// Camera looks down -Z at yaw 0 (north); turning right is negative yaw.
fn yaw_of(facing: Facing) -> f32 {
    -(facing.quarter_turns() as f32) * FRAC_PI_2
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    Idle,
    /// From one pose to the next, leaving at speed `u0` and arriving at
    /// `u1` (cells per second along the way): 0 eases in or out, [`PACE`]
    /// walks on. Taps and turns ease at both ends.
    Glide {
        from: Pose,
        to: Pose,
        u0: f32,
        u1: f32,
    },
    Bump {
        base: Pose,
        dir: Vec3,
    },
}

/// The step being walked: the command that gave it, where it leads and
/// which way, whether a held key gave it (a fresh press may yet be a tap),
/// and seconds since it began.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stride {
    cmd: Command,
    to: GridPos,
    dir: Facing,
    held: bool,
    age: f32,
}

#[derive(Component)]
pub(crate) struct Animator {
    motion: Motion,
    elapsed: f32,
    duration: f32,
    /// Pose once the current motion finishes.
    rest: Pose,
    /// While the motion is a step, the step.
    stride: Option<Stride>,
    queued: Option<Command>,
    attack_buffer: f32,
    /// Remaining hit-shake time.
    shake: f32,
    /// Seconds since death, if dead.
    dead_for: Option<f32>,
    /// Seconds into the walk down the stairs, if taking them.
    descending: Option<f32>,
    /// Seconds since this floor (or run) began.
    arrived_for: f32,
    /// Which run/floor `rest` belongs to; a mismatch snaps the camera.
    synced_to: (u64, u32),
}

impl Animator {
    fn new(rest: Pose, synced_to: (u64, u32)) -> Self {
        Self {
            motion: Motion::Idle,
            elapsed: 0.0,
            duration: 1.0,
            rest,
            stride: None,
            queued: None,
            attack_buffer: 0.0,
            shake: 0.0,
            dead_for: None,
            descending: None,
            arrived_for: 0.0,
            synced_to,
        }
    }

    fn busy(&self) -> bool {
        self.motion != Motion::Idle
    }

    fn start(&mut self, motion: Motion, duration: f32) {
        self.motion = motion;
        self.elapsed = 0.0;
        self.duration = duration;
        self.stride = None;
    }

    /// The glide's end speeds as [`glide`] takes them: in lengths of the
    /// glide per duration.
    fn glide_speeds(&self) -> Option<(Pose, Pose, f32, f32)> {
        let Motion::Glide { from, to, u0, u1 } = self.motion else {
            return None;
        };
        let per = self.duration / from.pos.distance(to.pos).max(1e-6);
        Some((from, to, u0 * per, u1 * per))
    }

    fn pose(&self) -> Pose {
        let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
        match self.motion {
            Motion::Idle => self.rest,
            Motion::Glide { .. } => {
                let (from, to, v0, v1) = self.glide_speeds().unwrap_or_default();
                let e = glide(t, v0, v1);
                Pose {
                    pos: from.pos.lerp(to.pos, e),
                    yaw: from.yaw + (to.yaw - from.yaw) * e,
                }
            }
            Motion::Bump { base, dir } => Pose {
                pos: base.pos + dir * BUMP_DEPTH * (t * PI).sin(),
                yaw: base.yaw,
            },
        }
    }

    fn fade(&self) -> f32 {
        let out = self.descending.map_or(0.0, |d| d / DESCEND_SECS);
        let arrive = 1.0 - self.arrived_for / ARRIVE_SECS;
        out.max(arrive).clamp(0.0, 1.0)
    }

    /// The camera, `eye_height` above the ground at the pose.
    fn transform(&self, time: f32, eye_height: f32) -> Transform {
        let pose = self.pose();
        let yaw = Quat::from_rotation_y(pose.yaw);
        let mut eye = pose.pos + yaw * Vec3::Z * EYE_BACK + Vec3::Y * eye_height;
        let mut rot = yaw;
        if self.shake > 0.0 {
            let k = SHAKE_SIZE * self.shake / SHAKE_SECS;
            eye += Vec3::new((time * 71.0).sin(), (time * 53.0).cos(), 0.0) * k;
        }
        // Dying: slump to the floor and keel over sideways.
        if let Some(d) = self.dead_for {
            let e = ease((d / DEATH_SECS).min(1.0));
            eye.y -= eye_height * 0.7 * e;
            rot *= Quat::from_rotation_z(0.5 * e) * Quat::from_rotation_x(-0.25 * e);
        }
        // Descending: sink and look down the steps.
        if let Some(d) = self.descending {
            let e = ease((d / DESCEND_SECS).min(1.0));
            eye.y -= eye_height * 0.6 * e;
            rot *= Quat::from_rotation_x(-0.4 * e);
        }
        Transform::from_translation(eye).with_rotation(rot)
    }
}

impl Animator {
    /// How fast the glide moves now, in cells per second.
    fn speed(&self) -> f32 {
        let Some((from, to, v0, v1)) = self.glide_speeds() else {
            return 0.0;
        };
        let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
        glide_speed(t, v0, v1) * from.pos.distance(to.pos) / self.duration
    }

    /// The speed the glide arrives at, in cells per second (0 for anything
    /// else).
    fn arriving(&self) -> f32 {
        match self.motion {
            Motion::Glide { u1, .. } => u1,
            _ => 0.0,
        }
    }

    /// Keep gliding to the same pose, from where and how fast it is now,
    /// but arrive at speed `u1`. Walking on keeps to the time left, so the
    /// steps stay a step apart. Stopping brakes as gently as it can without
    /// first speeding up (1.5 to 3 times the distance over the speed); a
    /// step barely under way eases in and out in the time left, like a tap.
    fn retarget(&mut self, u1: f32) {
        let Motion::Glide { to, .. } = self.motion else {
            return;
        };
        let left = self.duration - self.elapsed;
        let (here, u0) = (self.pose(), self.speed());
        let d = here.pos.distance(to.pos);
        if left <= 1e-4 || d <= 1e-5 {
            return;
        }
        let duration = if u1 > 0.0 || u0 * 2.0 * left < d {
            left
        } else {
            left.clamp(1.5 * d / u0, 3.0 * d / u0)
        };
        self.motion = Motion::Glide {
            from: here,
            to,
            u0,
            u1,
        };
        self.elapsed = 0.0;
        self.duration = duration;
    }
}

fn ease(t: f32) -> f32 {
    glide(t, 0.0, 0.0)
}

/// From 0 to 1 as `t` goes from 0 to 1, leaving at speed `v0` and arriving
/// at `v1` (cubic Hermite; speeds in lengths per duration). Both 0 is
/// smoothstep, which eases in and out; both 1 is a steady pace.
fn glide(t: f32, v0: f32, v1: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    (t3 - 2.0 * t2 + t) * v0 + (t3 - t2) * v1 + 3.0 * t2 - 2.0 * t3
}

/// How fast [`glide`] moves at `t`.
fn glide_speed(t: f32, v0: f32, v1: f32) -> f32 {
    let t2 = t * t;
    (3.0 * t2 - 4.0 * t + 1.0) * v0 + (3.0 * t2 - 2.0 * t) * v1 + 6.0 * t - 6.0 * t2
}

fn spawn_camera(mut commands: Commands, target: Res<LowResTarget>, run: Res<Run>) {
    let look = Look::of(&run.floor);
    let anim = Animator::new(
        Pose::at(run.player.pos, run.player.facing),
        (run.run_seed, run.depth),
    );
    commands.spawn((
        PlayerCamera,
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(look.sky),
            ..default()
        },
        world_target(&target),
        Projection::Perspective(PerspectiveProjection {
            fov: FOV_DEGREES.to_radians(),
            near: 0.05,
            far: look.view_distance,
            ..default()
        }),
        // Compress torch highlights instead of clipping them (needs no LUTs).
        Tonemapping::ReinhardLuminance,
        Msaa::Off,
        // Torchlit interiors: lights are tuned for indoor exposure.
        bevy::camera::Exposure { ev100: 6.4 },
        AmbientLight {
            color: look.ambient_color,
            brightness: look.ambient_brightness,
            ..default()
        },
        DistanceFog {
            color: look.fog_color(),
            falloff: look.fog,
            ..default()
        },
        anim.transform(0.0, look.eye_height),
        anim,
    ));
}

pub(crate) fn command_for(a: Action) -> Option<Command> {
    Some(match a {
        Action::Forward => Command::Step(Step::Forward),
        Action::Back => Command::Step(Step::Back),
        Action::StrafeLeft => Command::Step(Step::StrafeLeft),
        Action::StrafeRight => Command::Step(Step::StrafeRight),
        Action::TurnLeft => Command::Turn(Turn::Left),
        Action::TurnRight => Command::Turn(Turn::Right),
        _ => return None,
    })
}

/// Does a remembered attack press (`pending`) swing now that a swing is
/// allowed? At once if it can be paid for. Short of Chi, a press made just
/// now gasps at once, as it always has; one remembered from the cooldown
/// waits for the Chi instead, and gasps only if its time runs out
/// (`expired`), so it is never thrown away on a breath.
fn attack_now(pending: bool, pressed: bool, expired: bool, can_pay: bool) -> bool {
    pending && (can_pay || pressed || expired)
}

/// The movement held down, if any.
fn held_move(actions: &Actions) -> Option<Command> {
    Action::ALL
        .into_iter()
        .filter(|a| actions.pressed(*a))
        .find_map(command_for)
}

/// Can a walk go on from `at` towards `dir`? Not into a wall or a
/// creature, nor past the stairs, which end it.
fn way_on(game: &Game, at: GridPos, dir: Facing) -> bool {
    game.floor.map.get(at) != Tile::StairsDown
        && game.floor.map.can_step(at, dir)
        && game.enemy_at(at + dir).is_none()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_player(
    time: Res<Time>,
    actions: Res<Actions>,
    bot: Res<Bot>,
    hold: crate::Hold,
    mut run: ResMut<Run>,
    mut cams: Query<&mut Animator, With<PlayerCamera>>,
    mut writer: MessageWriter<GameEvent>,
    mut buf: Local<Vec<Event>>,
) {
    let Ok(mut anim) = cams.single_mut() else {
        return;
    };
    let dt = time.delta_secs();

    // A new floor or a restart: snap to the new start, forget pending input.
    let floor_id = (run.run_seed, run.depth);
    if anim.synced_to != floor_id {
        *anim = Animator::new(Pose::at(run.player.pos, run.player.facing), floor_id);
        return;
    }
    if !run.player.is_alive() {
        anim.descending = None;
        return;
    }
    if hold.holds_the_game() {
        anim.queued = None;
        anim.attack_buffer = 0.0;
        return;
    }

    anim.elapsed += dt;
    if let Some(stride) = anim.stride.as_mut() {
        stride.age += dt;
    }
    // A motion ending now hands its overshoot, and the speed it arrives at,
    // to a held step that follows at once, so a walk never stalls a frame.
    let (mut carry, mut arriving) = (0.0, 0.0);
    if anim.busy() && anim.elapsed >= anim.duration {
        carry = anim.elapsed - anim.duration;
        arriving = anim.arriving();
        anim.motion = Motion::Idle;
        anim.stride = None;
    }

    // Standing on the stairs takes them: a step onto them, a run resumed
    // there, or the bot asking to go down.
    if anim.descending.is_none() && run.on_stairs() {
        anim.descending = Some(0.0);
    }
    // On the stairs: input is ignored until the fade completes, then down.
    if let Some(d) = anim.descending.as_mut() {
        *d += dt;
        if *d >= DESCEND_SECS {
            run.apply(Command::Descend, &mut buf);
            publish(&mut buf, &mut writer);
        }
        return;
    }

    // Attacks don't wait for movement: swinging mid-step feels right.
    // Holding the button keeps swinging.
    let p = &run.player;
    let pressed = actions.just_pressed(Action::Attack);
    if pressed {
        anim.attack_buffer = ATTACK_BUFFER_SECS.max(p.attack_cooldown + ATTACK_GRACE_SECS);
    }
    let pending = anim.attack_buffer > 0.0;
    anim.attack_buffer = (anim.attack_buffer - dt).max(0.0);
    if p.attack_cooldown <= 0.0
        && (attack_now(pending, pressed, anim.attack_buffer <= 0.0, p.can_attack())
            || (actions.pressed(Action::Attack) && p.can_attack())
            || bot.presses(Action::Attack))
    {
        anim.attack_buffer = 0.0;
        run.apply(Command::Attack, &mut buf);
    }

    // Fresh movement presses are buffered (latest wins) so taps during
    // motion count.
    if let Some(cmd) = Action::ALL
        .into_iter()
        .filter(|a| actions.just_pressed(*a))
        .find_map(command_for)
    {
        anim.queued = Some(cmd);
    }

    if !anim.busy() {
        // Holding a direction keeps walking; the bot presses its own keys.
        let next = anim
            .queued
            .take()
            .map(|c| (c, false))
            .or_else(|| held_move(&actions).map(|c| (c, true)))
            .or_else(|| {
                Action::ALL
                    .into_iter()
                    .filter(|a| bot.presses(*a))
                    .find_map(command_for)
                    .map(|c| (c, false))
            });
        if let Some((cmd, from_hold)) = next {
            let first = buf.len();
            run.apply(cmd, &mut buf);
            if start_motion(&mut anim, cmd, &buf[first..], from_hold, arriving) {
                // Planned from its start, then caught up by the overshoot.
                plan_stride(&mut anim, &actions, &run);
                anim.elapsed = carry;
            }
            // A held walk into a wall or a creature stays calm: nothing to
            // see (the camera's rule) and nothing to hear, frame after frame.
            if from_hold {
                buf.retain(|e| !matches!(e, Event::Bumped { .. }));
            }
            // Stepping onto the stairs takes them; no extra button needed.
            if run.on_stairs() {
                anim.descending = Some(0.0);
            }
        }
    }
    plan_stride(&mut anim, &actions, &run);
    publish(&mut buf, &mut writer);
}

/// How the step under way arrives: still at the walking pace while its key
/// is held, nothing else waits and the way on is open (a fresh press counts
/// once held for `HOLD_SECS`, so a tap stays a tap); otherwise easing into
/// its cell.
fn plan_stride(anim: &mut Animator, actions: &Actions, game: &Game) {
    let Some(stride) = anim.stride else {
        return;
    };
    let walking = held_move(actions) == Some(stride.cmd)
        && anim.queued.is_none()
        && (stride.held || stride.age >= HOLD_SECS)
        && way_on(game, stride.to, stride.dir);
    let u1 = if walking { PACE } else { 0.0 };
    if anim.arriving() != u1 {
        anim.retarget(u1);
    }
}

/// Start the motion `cmd` led to, given the speed the motion that just
/// ended arrived at. True when it goes on from that one at its pace: a
/// held walk's next step.
fn start_motion(
    anim: &mut Animator,
    cmd: Command,
    events: &[Event],
    from_hold: bool,
    arriving: f32,
) -> bool {
    let from = anim.rest;
    let mut chained = false;
    for event in events {
        match *event {
            Event::Moved { from: cell, to } => {
                let dir = Facing::ALL
                    .into_iter()
                    .find(|&d| cell + d == to)
                    .unwrap_or(Facing::North);
                let to = Pose {
                    pos: cell_center(to),
                    yaw: from.yaw,
                };
                anim.rest = to;
                // A held walk goes on at its pace from the cell it just
                // reached (`plan_stride` decides whether it stops there);
                // anything else starts and ends at rest.
                chained = from_hold && arriving > 0.0;
                let pace = if chained { arriving } else { 0.0 };
                let glide = Motion::Glide {
                    from,
                    to,
                    u0: pace,
                    u1: pace,
                };
                anim.start(glide, STEP_SECS);
                anim.stride = Some(Stride {
                    cmd,
                    to: cell + dir,
                    dir,
                    held: from_hold,
                    age: 0.0,
                });
            }
            Event::Turned { turn, .. } => {
                let delta = match turn {
                    Turn::Left => FRAC_PI_2,
                    Turn::Right => -FRAC_PI_2,
                };
                let to = Pose {
                    pos: from.pos,
                    yaw: from.yaw + delta,
                };
                anim.rest = to;
                let glide = Motion::Glide {
                    from,
                    to,
                    u0: 0.0,
                    u1: 0.0,
                };
                anim.start(glide, TURN_SECS);
            }
            // Bump only on deliberate presses; holding into a wall stays calm.
            Event::Bumped { dir, .. } if !from_hold => {
                anim.start(
                    Motion::Bump {
                        base: from,
                        dir: grid_dir(dir),
                    },
                    BUMP_SECS,
                );
            }
            _ => {}
        }
    }
    chained
}

fn react_to_events(
    time: Res<Time>,
    mut events: MessageReader<GameEvent>,
    mut cams: Query<&mut Animator, With<PlayerCamera>>,
) {
    let Ok(mut anim) = cams.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    anim.shake = (anim.shake - dt).max(0.0);
    anim.arrived_for += dt;
    if let Some(d) = anim.dead_for.as_mut() {
        *d += dt;
    }
    for GameEvent(event) in events.read() {
        match event {
            Event::EnemyStruck { damage, .. } if *damage > 0 => anim.shake = SHAKE_SECS,
            Event::PlayerDied => anim.dead_for = Some(0.0),
            _ => {}
        }
    }
}

fn animate_camera(
    time: Res<Time>,
    run: Res<Run>,
    ground: Res<GroundHeights>,
    mut fade: ResMut<ScreenFade>,
    mut cams: Query<(&Animator, &mut Transform), With<PlayerCamera>>,
) {
    for (anim, mut t) in &mut cams {
        let eye_height = Look::of(&run.floor).eye_height;
        *t = anim.transform(time.elapsed_secs(), eye_height);
        // Wade down into water and climb stairs smoothly, never in a jump.
        t.translation.y += ground.at(anim.pose().pos);
        fade.0 = anim.fade();
    }
}

/// A camera for the headless test app (see `crate::testing`).
#[cfg(test)]
pub(crate) fn spawn_test_camera(world: &mut World) {
    let run = world.resource::<Run>();
    let anim = Animator::new(
        Pose::at(run.player.pos, run.player.facing),
        (run.run_seed, run.depth),
    );
    world.spawn((PlayerCamera, anim));
}

/// Where the test camera stands now.
#[cfg(test)]
pub(crate) fn camera_at(world: &mut World) -> Vec3 {
    let mut cams = world.query_filtered::<&Animator, With<PlayerCamera>>();
    cams.single(world).map(|a| a.pose().pos).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, Seen};

    #[test]
    fn glides_ease_or_keep_their_pace_as_asked() {
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            // Taps and turns: smoothstep, exactly as before.
            assert!((glide(t, 0.0, 0.0) - t * t * (3.0 - 2.0 * t)).abs() < 1e-6);
            // A walk between cells: a steady pace.
            assert!((glide(t, 1.0, 1.0) - t).abs() < 1e-6);
            // Every glide's speed is the slope of its path.
            for (v0, v1) in [(0.0, 1.0), (1.0, 0.0), (1.4, 0.9)] {
                let (a, b) = ((t - 1e-3).max(0.0), (t + 1e-3).min(1.0));
                let slope = (glide(b, v0, v1) - glide(a, v0, v1)) / (b - a);
                let speed = glide_speed(t, v0, v1);
                assert!((speed - slope).abs() < 1e-2, "{v0} {v1} at {t}");
            }
        }
        // Easing in arrives at the pace; easing out leaves at it.
        assert_eq!(
            (glide_speed(0.0, 0.0, 1.0), glide_speed(1.0, 0.0, 1.0)),
            (0.0, 1.0)
        );
        assert_eq!(
            (glide_speed(0.0, 1.0, 0.0), glide_speed(1.0, 1.0, 0.0)),
            (1.0, 0.0)
        );
    }

    #[test]
    fn retargeting_keeps_the_camera_where_and_as_fast_as_it_was() {
        let mut anim = Animator::new(Pose::default(), (0, 1));
        let to = Pose {
            pos: Vec3::X,
            yaw: 0.0,
        };
        let glide = Motion::Glide {
            from: Pose::default(),
            to,
            u0: 0.0,
            u1: 0.0,
        };
        anim.start(glide, STEP_SECS);
        anim.elapsed = 0.07;
        let (at, speed) = (anim.pose().pos, anim.speed());
        anim.retarget(PACE);
        assert!(anim.pose().pos.distance(at) < 1e-5);
        assert!((anim.speed() - speed).abs() < 1e-3);
        // It still gets there when it would have, now at the walking pace.
        assert!((anim.duration - (STEP_SECS - 0.07)).abs() < 1e-6);
        anim.elapsed = anim.duration;
        assert!(anim.pose().pos.distance(to.pos) < 1e-5);
        assert!((anim.speed() - PACE).abs() < 1e-3);
    }

    #[test]
    fn stopping_a_walk_brakes_without_a_surge() {
        // Half way through a step at the walking pace, the key is let go.
        let mut anim = Animator::new(Pose::default(), (0, 1));
        let glide = Motion::Glide {
            from: Pose::default(),
            to: Pose {
                pos: Vec3::X,
                yaw: 0.0,
            },
            u0: PACE,
            u1: PACE,
        };
        anim.start(glide, STEP_SECS);
        anim.elapsed = STEP_SECS / 2.0;
        let at = anim.pose().pos;
        anim.retarget(0.0);
        assert!(anim.pose().pos.distance(at) < 1e-5);
        assert!((anim.speed() - PACE).abs() < 1e-3, "no jolt");
        // Slower every moment, never faster, until it rests on the cell.
        let mut last = anim.speed();
        let n = 50;
        let total = anim.duration;
        for i in 1..=n {
            anim.elapsed = total * i as f32 / n as f32;
            let speed = anim.speed();
            assert!(speed <= last + 1e-4, "sped up to {speed}");
            last = speed;
        }
        assert!(last.abs() < 1e-3);
        assert!(anim.pose().pos.distance(Vec3::X) < 1e-5);
    }

    fn view_x(app: &mut App) -> f32 {
        camera_at(app.world_mut()).x
    }

    /// Walk the corridor holding Forward for `held` seconds at `fps`, then
    /// let go until the camera rests: the camera's x frame by frame, and
    /// the frame the key was let go.
    fn walk(fps: f32, held: f32) -> (Vec<f32>, usize) {
        let mut app = testing::app(testing::corridor(40));
        let dt = 1.0 / fps;
        let mut xs = vec![view_x(&mut app)];
        let frames = (held / dt).round() as usize;
        for _ in 0..frames {
            testing::frame_of(&mut app, &[Action::Forward], dt);
            xs.push(view_x(&mut app));
        }
        for _ in 0..(0.5 / dt) as usize {
            testing::frame_of(&mut app, &[], dt);
            xs.push(view_x(&mut app));
        }
        (xs, frames)
    }

    #[test]
    fn a_held_walk_glides_at_a_steady_pace() {
        for fps in [60.0, 144.0] {
            // Let go part-way through a step, not on a cell.
            let (xs, released) = walk(fps, 1.03);
            let dt = 1.0 / fps;
            let pace = PACE * dt;
            let moves: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
            // After the first step, until the key is let go, every frame
            // moves the same distance: no stop-start at the cells.
            let first_step = (STEP_SECS / dt).ceil() as usize + 1;
            for (i, &m) in moves[first_step..released].iter().enumerate() {
                assert!(
                    (m / pace - 1.0).abs() < 0.1,
                    "{fps} fps, frame {}: moved {:.3} of the pace",
                    first_step + i,
                    m / pace
                );
            }
            // Then it eases out, slowing frame by frame to rest on a cell.
            let rest = *xs.last().unwrap();
            assert!((rest - 0.5).fract().abs() < 1e-3, "rests at {rest}");
            for w in moves[released..].windows(2) {
                assert!(w[1] <= w[0] + 1e-5, "{fps} fps: sped up while stopping");
                assert!(w[0] - w[1] < 0.4 * pace, "{fps} fps: stopped short");
            }
        }
    }

    #[test]
    fn a_tap_still_eases_in_and_out() {
        let mut app = testing::app(testing::corridor(10));
        let start = view_x(&mut app);
        testing::frame(&mut app, &[Action::Forward]);
        let mut xs = vec![view_x(&mut app)];
        for _ in 0..12 {
            testing::frame(&mut app, &[]);
            xs.push(view_x(&mut app));
        }
        for (k, &x) in xs.iter().enumerate() {
            let t = (k as f32 * testing::DT / STEP_SECS).min(1.0);
            assert!((x - start - ease(t)).abs() < 1e-4, "frame {k}: {x}");
        }
    }

    #[test]
    fn holding_into_a_wall_is_quiet_but_a_press_still_bumps() {
        // Three cells of corridor ahead, then the end wall.
        let mut g = testing::corridor(5);
        g.floor.map.set(GridPos::new(5, 1), Tile::Floor);
        let mut app = testing::app(g);
        testing::run_for(&mut app, &[Action::Forward], 1.5);
        let bumps = |app: &App| {
            let seen = &app.world().resource::<Seen>().0;
            seen.iter()
                .filter(|e| matches!(e, Event::Bumped { .. }))
                .count()
        };
        let run = app.world().resource::<Run>();
        assert_eq!(run.player.pos, GridPos::new(5, 1));
        assert_eq!(bumps(&app), 0, "held into the wall: no bump, every frame");
        testing::frame(&mut app, &[]);
        testing::press(&mut app, &[Action::Forward]);
        assert_eq!(bumps(&app), 1, "a deliberate press bumps");
    }

    #[test]
    fn a_remembered_swing_waits_for_chi_but_a_fresh_one_gasps_at_once() {
        // (pending, pressed now, expired, can pay) -> swings?
        assert!(attack_now(true, false, false, true), "paid: swings");
        assert!(!attack_now(true, false, false, false), "short: waits");
        assert!(attack_now(true, false, true, false), "time's up: gasps");
        assert!(attack_now(true, true, false, false), "fresh press: gasps");
        assert!(!attack_now(false, false, false, true), "nothing pressed");
    }

    fn count(app: &App, pick: fn(&Event) -> bool) -> usize {
        app.world()
            .resource::<Seen>()
            .0
            .iter()
            .filter(|e| pick(e))
            .count()
    }

    fn swung(e: &Event) -> bool {
        matches!(e, Event::Swung { .. })
    }

    fn gasped(e: &Event) -> bool {
        matches!(e, Event::Exhausted)
    }

    #[test]
    fn a_tap_early_in_the_cooldown_still_swings() {
        let mut app = testing::app(testing::corridor(10));
        testing::press(&mut app, &[Action::Attack]);
        testing::run_for(&mut app, &[], 0.08);
        // Long before the next swing is allowed (half a second on).
        testing::press(&mut app, &[Action::Attack]);
        testing::run_for(&mut app, &[], 0.6);
        assert_eq!(count(&app, swung), 2, "the tap was kept");
    }

    #[test]
    fn a_remembered_swing_is_not_spent_on_a_breath() {
        let mut app = testing::app(testing::corridor(10));
        // Enough Chi for one swing; for the next, a moment after it is
        // allowed.
        app.world_mut().resource_mut::<Run>().player.energy = 4.9;
        testing::press(&mut app, &[Action::Attack]);
        testing::run_for(&mut app, &[], 0.25);
        testing::press(&mut app, &[Action::Attack]);
        testing::run_for(&mut app, &[], 0.6);
        assert_eq!(count(&app, swung), 2, "waited for the Chi and swung");
        assert_eq!(count(&app, gasped), 0, "never out of breath");
    }

    #[test]
    fn standing_on_the_stairs_takes_them() {
        // A run resumed on the stairs (saved on the way down) goes down,
        // with the player at the keys or the bot.
        for auto in [false, true] {
            let mut g = testing::corridor(6);
            g.player.pos = g.floor.stairs;
            let mut app = testing::app(g);
            app.insert_resource(crate::auto::AutoMode(auto));
            testing::run_for(&mut app, &[], DESCEND_SECS + 0.2);
            assert_eq!(app.world().resource::<Run>().depth, 2, "auto {auto}");
        }
    }
}
