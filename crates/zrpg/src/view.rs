//! The first-person camera. Commands resolve instantly in `zrpg_core`; this
//! module eases the camera from the old pose to the new one, buffering one
//! command so quick taps are never dropped.
//!
//! A tap glides one cell, easing in and out. Holding the key walks on at a
//! steady pace: the first step eases in, the steps between keep their speed
//! from cell to cell, and the last eases out when the key is let go or the
//! way on is blocked. A walk needs a third of a cell to stop gently, so one
//! let go nearer its cell than that walks on into the next and stops there
//! (not into the way on's arch, nor when another press waits to be made
//! where it is). Turns always ease in and out.
//!
//! The way on is walked into: a forward step into its cell, made toward its
//! arch, glides on into the arch; so does a press on while standing in the
//! cell facing it. Backing, strafing or turning in never takes you through.
//! The eye glides in, level: a held walk at its pace, never slowing, and a
//! press from rest easing in like a step. A press made meanwhile is kept,
//! and a walk held or pressed on goes on in the next area at the speed it
//! came through at. At the end of the glide the next area is built, and
//! the world dissolves into it: the last picture of the area
//! left behind holds still over the new one (as long as the new one takes
//! to be drawable) and dithers away pixel by pixel (`screen::Dissolve`),
//! never through a flat colour (`arch::Grade` paces the glide and the
//! dissolve). An area made ahead and drawable at the swap is not held at
//! all, and dithers in quickly (`arch::MADE_OUT`), as through a doorway;
//! the camera's look and the sound beds move from the one place to the
//! other over the walk in (`arch::Passage`). Its residents hold still
//! until it is in view (`Game::settle`). A run's start and a resume dither in out of the
//! place's own colour (`arch::field`). The next area is made ahead while
//! you walk this one, a little each frame (`ahead.rs`), so the step
//! through only has to show it; near the way on its floor is made at the
//! latest (`Game::prepare_next`).

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use zrpg_core::dungeon::Whereabouts;
use zrpg_core::{Command, Event, Facing, Game, GridPos, Step, Tile, Turn};

use crate::arch::{self, CrossingBegan, Grade};
use crate::atmosphere::Look;
use crate::auto::Bot;
use crate::beyond::DoorMap;
use crate::input::{Action, Actions};
use crate::level::{GroundHeights, WALL_HEIGHT, cell_center, grid_dir};
use crate::screen::{LowResTarget, world_target};
use crate::{Frame, GameEvent, Run, publish};

const STEP_SECS: f32 = 0.16;
/// A held walk's steady pace, in cells per second: a cell a step.
const PACE: f32 = 1.0 / STEP_SECS;
/// A press held this long is a walk, not a tap: its step stops easing out
/// and keeps the pace into the next. So is one still held on its step's
/// last frame, however long the frames. Anything shorter is a tap: one
/// cell, a pure smoothstep.
const HOLD_SECS: f32 = 0.15;
/// From its pace, a walk stops in no less than this much of a cell, so it
/// never brakes harder than [`BRAKE`]. Let go nearer its cell, it walks on
/// into the next and stops there instead.
const STOP_ROOM: f32 = 1.0 / 3.0;
/// The hardest a walk brakes, in cells per second per second: from the
/// pace to rest in [`STOP_ROOM`]. Gentle enough that even at 30 frames a
/// second no frame moves a third of the pace less than the one before.
const BRAKE: f32 = PACE * PACE / (2.0 * STOP_ROOM);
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
                    .in_set(Frame::Present)
                    .in_set(Eye),
            );
    }
}

#[derive(Component)]
pub struct PlayerCamera;

/// The systems that move the eye and say how the walk through an arch has
/// got on (`arch::Passage`): what follows it (the camera's look, the
/// sound beds) runs after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Eye;

/// How far the picture has dithered into a flat colour (0 = clear, 1 =
/// solid), coming into a run's first area or a resumed one; how much of the
/// last picture of the area a crossing left behind still lies over the new
/// one (`dissolve`, 1 all of it), and the colour of where it led, its alpha
/// how far the held picture leans toward it (`tint`); how many crossings
/// have swapped the canvases (`swaps`: each change holds the picture last
/// drawn, see `screen.rs`); and, once through an arch, seconds since the
/// dissolve began to clear (for the place's name).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ScreenFade {
    pub amount: f32,
    pub color: Color,
    pub dissolve: f32,
    pub tint: Color,
    pub swaps: u32,
    pub announce: Option<f32>,
}

impl Default for ScreenFade {
    fn default() -> Self {
        ScreenFade {
            amount: 0.0,
            color: Color::BLACK,
            dissolve: 0.0,
            tint: Color::NONE,
            swaps: 0,
            announce: None,
        }
    }
}

/// How far the held picture leans toward the next place's colour, at most
/// (mid-way through its dissolve).
const TINT_MOST: f32 = 0.12;

/// A walk through an arch under way: seconds since it began, its pace,
/// the colour of where it leads, how far it glides, and how far it has got.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Crossing {
    since: f32,
    grade: Grade,
    tint: Color,
    reach: f32,
    /// The speed it glides in at (a held walk's pace, or 0 from rest).
    u0: f32,
    gliding: bool,
    applied: bool,
    /// The place it leaves and the place it leads to.
    here: Whereabouts,
    next: Whereabouts,
    /// The share of the look's move from the one to the other made by the
    /// glide (the rest is made by the dither after it): as the glide's
    /// time is to the whole.
    split: f32,
    /// Into an area seen live through the arch (`beyond.rs`): the way
    /// through it, as one walk from this cell into the cell you arrive in.
    through: Option<Through>,
}

/// A walk through a doorway into an area seen live beyond it: the map
/// between the two doorways, the doorway here, and, once the glide is
/// under way, where it began and how far along it the eye reaches the
/// swap ([`SWAP_SHORT`] short of the doorway). The glide runs on past the
/// doorway, in this area's coordinates, to where the eye comes to rest in
/// the next (the middle of the cell you arrive in); at the swap it is
/// mapped across and goes on there, at the same pace.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Through {
    map: DoorMap,
    door: (Vec3, Vec3),
    from: Vec3,
    swap: f32,
}

/// How far short of the doorway the eye goes through: there the opening
/// fills the view, and the area beyond is all there is to see.
pub(crate) const SWAP_SHORT: f32 = 0.08;

/// How this area came into view, over `out` seconds: come into through an
/// arch (`through`), the area left behind dissolving away into it, leaning
/// toward `field` mid-way, and keeping its pace on a slow device; or, at a
/// start or a resume, dithering in out of `field`, clearing on the clock
/// so a slow renderer never sits on a blank field for long. And whether
/// its name is announced.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Arrival {
    out: f32,
    field: Color,
    announce: bool,
    through: bool,
    /// Made ahead: not held, and never cleared in fewer than four frames.
    made: bool,
    /// Seen live through the arch and walked straight into: nothing lies
    /// over it, and nothing clears.
    seamless: bool,
    /// Come through an arch: the place left, and the share of the look's
    /// move already made by the glide (see [`Crossing::split`]).
    from: Option<(Whereabouts, f32)>,
}

impl Arrival {
    /// A run's start or a resume, out of `field`.
    fn start(field: Color) -> Self {
        Arrival {
            out: arch::START.out,
            field,
            announce: false,
            through: false,
            made: false,
            seamless: false,
            from: None,
        }
    }
}

/// What a crossing hands to the area it leads to, across the snap: how it
/// comes into view, and the walk going on into it (the speed the glide
/// came through at, how far past its end it ran, and a press made on the
/// way through), as a motion ending hands them to the step that follows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Handoff {
    floor: (u64, u32),
    out: f32,
    field: Color,
    announce: bool,
    made: bool,
    from: (Whereabouts, f32),
    speed: f32,
    overshoot: f32,
    queued: Option<Command>,
    /// Walked straight through into an area seen live: the glide mapped
    /// across the doorway (its motion, how far it has run and how long
    /// it takes), and whether it is a walk.
    through: Option<(Motion, f32, f32, bool)>,
}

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
/// which way, whether it is part of a walk (a held key gave it, or it goes
/// on from a step at the pace; a fresh press may yet be a tap), whether it
/// was let go too near its cell to stop there (so it keeps the pace into
/// the next cell, to stop there), and seconds since it began.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stride {
    cmd: Command,
    to: GridPos,
    dir: Facing,
    held: bool,
    coast: bool,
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
    /// The walk through the way on's arch, if under way.
    crossing: Option<Crossing>,
    /// How this area came into view, and what a crossing out of it hands
    /// on to the next.
    arrival: Arrival,
    handoff: Option<Handoff>,
    /// Seconds since this floor (or run) began: from minus the hold, so
    /// the field stays solid a moment while the area is built; and how long
    /// it has been held so (see [`Animator::advance_arrival`]).
    arrived_for: f32,
    held_for: f32,
    /// Which run/floor `rest` belongs to; a mismatch snaps the camera.
    synced_to: (u64, u32),
    /// Crossings that have swapped the canvases (`ScreenFade::swaps`),
    /// kept across the snap.
    swaps: u32,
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
            crossing: None,
            arrival: Arrival::start(Color::BLACK),
            handoff: None,
            arrived_for: -arch::HOLD_SECS,
            held_for: 0.0,
            synced_to,
            swaps: 0,
        }
    }

    /// A fresh animator for the area `game` is in, coming into view as
    /// `arrival` says (out of the place's own colour unless told).
    fn arriving(game: &Game, arrival: Option<Arrival>) -> Self {
        let mut anim = Self::new(
            Pose::at(game.player.pos, game.player.facing),
            (game.run_seed, game.depth),
        );
        anim.arrival =
            arrival.unwrap_or_else(|| Arrival::start(arch::field(game.floor.whereabouts())));
        // Made ahead, it is not held: it begins to clear at once.
        if anim.arrival.made {
            anim.arrived_for = 0.0;
        }
        anim
    }

    /// A frame of `dt` seconds of the area coming into view. Held solid
    /// first: by no more than `HOLD_CLAMP` a frame, so one long frame (the
    /// area being built) never carries the dither past the hold, and not at
    /// all until the area `shows` (built, and drawable), however long that
    /// takes up to `MOST_HELD`. Then it clears by no more than
    /// `FRAME_CLAMP` a frame (`MADE_CLAMP` made ahead). Made ahead, it is
    /// never held (see [`Animator::arriving`]).
    fn advance_arrival(&mut self, dt: f32, shows: bool) {
        if self.arrived_for < 0.0 {
            self.held_for += dt;
            if shows || self.held_for >= arch::MOST_HELD {
                self.arrived_for = (self.arrived_for + dt.min(arch::HOLD_CLAMP)).min(0.0);
            }
        } else if self.arrival.made {
            self.arrived_for += dt.min(arch::MADE_CLAMP);
        } else if self.arrival.through {
            self.arrived_for += dt.min(arch::FRAME_CLAMP);
        } else {
            self.arrived_for += dt.min(arch::START_CLAMP);
        }
    }

    /// Whether a walk through an arch is under way.
    pub(crate) fn crossing(&self) -> bool {
        self.crossing.is_some()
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

    /// How much of this area's coming into view is left: 1 not yet begun
    /// (held), 0 done.
    fn arriving_left(&self) -> f32 {
        if self.arrival.seamless {
            return 0.0;
        }
        (1.0 - self.arrived_for / self.arrival.out.max(1e-3)).clamp(0.0, 1.0)
    }

    /// How far the picture has dithered into a field, and which: only a
    /// start's or a resume's, dithering in. A crossing never shows one.
    fn fade(&self) -> (f32, Color) {
        let amount = if self.arrival.through {
            0.0
        } else {
            self.arriving_left()
        };
        (amount, self.arrival.field)
    }

    /// How much of the last picture of the area left behind lies over this
    /// one, and the colour of where the crossing led (its alpha how far the
    /// picture leans toward it): all of it from the frame the crossing goes
    /// through, held while the new area is not yet up, then dithering away.
    fn dissolve(&self) -> (f32, Color) {
        let (left, toward) = match self.crossing {
            Some(c) if c.through.is_some() => return (0.0, Color::NONE),
            Some(c) if c.applied => (1.0, c.tint),
            _ if self.arrival.through => (self.arriving_left(), self.arrival.field),
            _ => return (0.0, Color::NONE),
        };
        // Eased at both ends: the first and the last steps of the dither
        // are small, so it neither jumps off the held picture nor snaps to
        // clear.
        let left = 1.0 - smoothstep(1.0 - left);
        // The lean steps with the dither (a change of the layer's look at
        // most once a step).
        let k = crate::screen::dissolve_level(left) as f32 / 16.0;
        let lean = TINT_MOST * 4.0 * k * (1.0 - k);
        (left, toward.with_alpha(lean))
    }

    /// Whether the area is wholly in view: no crossing under way, and its
    /// coming into view done (through an arch, or a resume's dither in; a
    /// new run's residents never hold still, so its start does not wait).
    fn in_view(&self) -> bool {
        self.crossing.is_none() && self.arriving_left() <= 0.0
    }

    /// How far the walk from this place into the next has got
    /// ([`arch::Passage`]) on `game`'s floor: through its arch, from the
    /// press on until the area it leads to is clear; walking up to its way
    /// on, the sound only. `next` says where the way on leads (asked only
    /// near it).
    fn passage(&self, game: &Game, next: impl FnOnce() -> Whereabouts) -> arch::Passage {
        if let Some(c) = self.crossing {
            // How far into the glide: by how much of its reach is left.
            let e = if c.applied {
                1.0
            } else if let (true, Some(t)) = (c.gliding, c.through) {
                self.pose().pos.distance(t.from) / t.swap.max(1e-6)
            } else if c.gliding {
                1.0 - self.pose().pos.distance(self.rest.pos) / c.reach.max(1e-6)
            } else {
                0.0
            };
            let e = e.clamp(0.0, 1.0);
            return arch::Passage {
                way: Some((c.here, c.next)),
                look: smoothstep(c.split * e),
                sound: arch::Passage::sound_at((1.0 - e) * arch::REACH_PASSAGE),
            };
        }
        let left = self.arriving_left();
        if let Some((from, split)) = self.arrival.from
            && left > 0.0
        {
            return arch::Passage {
                way: Some((from, game.floor.whereabouts())),
                look: smoothstep(split + (1.0 - split) * (1.0 - left)),
                sound: 1.0,
            };
        }
        if !game.player.is_alive() || self.dead_for.is_some() {
            return arch::Passage::default();
        }
        let d = walk_to_way_on(game, self.pose().pos);
        if d >= arch::APPROACH {
            return arch::Passage::default();
        }
        arch::Passage {
            way: Some((game.floor.whereabouts(), next())),
            look: 0.0,
            sound: arch::Passage::sound_at(d + arch::REACH_PASSAGE),
        }
    }

    /// Seconds since the field began to clear on an area come into through
    /// an arch (its name rises meanwhile).
    fn announce(&self) -> Option<f32> {
        self.arrival.announce.then_some(self.arrived_for.max(0.0))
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
    fn arriving_speed(&self) -> f32 {
        match self.motion {
            Motion::Glide { u1, .. } => u1,
            _ => 0.0,
        }
    }

    /// Is there room left in the glide to stop by its end without braking
    /// harder than [`BRAKE`]?
    fn room_to_stop(&self) -> bool {
        let Motion::Glide { to, .. } = self.motion else {
            return true;
        };
        let u = self.speed();
        2.0 * BRAKE * self.pose().pos.distance(to.pos) >= u * u
    }

    /// Keep gliding to the same pose, from where and how fast it is now,
    /// but arrive at speed `u1`. Walking on keeps to the time left, so the
    /// steps stay a step apart, unless that would first slow below both
    /// speeds: then it changes speed evenly and arrives sooner. Stopping
    /// brakes as soon as it can without first speeding up or braking harder
    /// than [`BRAKE`] (see [`brake_secs`]); a step barely under way eases in
    /// and out in the time left, like a tap.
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
        let duration = if u1 > 0.0 {
            left.min(2.0 * d / (u0 + u1))
        } else if u0 * 2.0 * left < d {
            left
        } else {
            brake_secs(d, u0)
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

/// 0 to 1, easing in and out (the dissolve's pace).
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the eye at `at` (on the grid plane) has to walk to the middle
/// of the way on's cell, in cells, along the cells it can walk: between
/// two cells, as far as it is from each, so it never jumps; round a wall,
/// or farther than [`arch::APPROACH`] and a cell, as far as that.
fn walk_to_way_on(game: &Game, at: Vec3) -> f32 {
    let far = arch::APPROACH + 1.0;
    let map = &game.floor.map;
    // The cells within two steps of the way on's, and their steps.
    let mut near: Vec<(GridPos, f32)> = vec![(game.floor.stairs, 0.0)];
    let mut i = 0;
    while let Some(&(c, n)) = near.get(i) {
        i += 1;
        if n >= 2.0 {
            continue;
        }
        for d in Facing::ALL {
            if map.can_step(c, d) && !near.iter().any(|(p, _)| *p == c + d) {
                near.push((c + d, n + 1.0));
            }
        }
    }
    let steps = |c: GridPos| near.iter().find(|(p, _)| *p == c).map_or(far, |(_, n)| *n);
    let cell = GridPos::new((at.x - 0.5).round() as i32, (at.z - 0.5).round() as i32);
    let off = at - cell_center(cell);
    let toward = |d: &Facing| grid_dir(*d).dot(off);
    let Some(dir) = Facing::ALL
        .into_iter()
        .max_by(|a, b| toward(a).total_cmp(&toward(b)))
    else {
        return far;
    };
    let f = toward(&dir).clamp(0.0, 1.0);
    let here = steps(cell);
    let there = if map.can_step(cell, dir) {
        steps(cell + dir)
    } else {
        here
    };
    (here + (there - here) * f).min(far)
}

/// How long a glide takes to stop from `u0` (cells per second) in `d`
/// cells: as soon as it can without first speeding up or braking harder
/// than [`BRAKE`]. With too little room for that, it brakes evenly, as
/// gently as the room allows.
fn brake_secs(d: f32, u0: f32) -> f32 {
    // Leaving at `v` lengths per duration and arriving at rest, a glide
    // takes T = v d / u0. From v = 1.5 (the soonest that doesn't first speed
    // up) to 2 (braking evenly, the gentlest any stop in `d` can be), it
    // brakes hardest at its end, (6 - 2v) d / T^2: take the least v whose
    // hardest is no harder than BRAKE.
    let k = BRAKE * d / (u0 * u0);
    let v = if k >= 4.0 / 3.0 {
        1.5
    } else if k <= 0.5 {
        2.0
    } else {
        ((1.0 + 6.0 * k).sqrt() - 1.0) / k
    };
    v * d / u0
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
    // The first area comes into view out of its own colour.
    let anim = Animator::arriving(&run, None);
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

/// The movement pressed this frame, if any.
fn fresh_move(actions: &Actions) -> Option<Command> {
    Action::ALL
        .into_iter()
        .filter(|a| actions.just_pressed(*a))
        .find_map(command_for)
}

/// Can a walk go on from `at` towards `dir`? Not into a wall or a
/// creature. In the way-on cell, toward its arch, only on into the arch,
/// and only when it may (`flows`: a forward step, which a held walk takes
/// on through at its pace, within a place or into a new one). A walk
/// across the cell any other way goes on as anywhere.
fn way_on(game: &Game, at: GridPos, dir: Facing, flows: impl Fn() -> bool) -> bool {
    if at == game.floor.stairs && dir == game.floor.stairs_dir {
        return game.floor.map.get(at) == Tile::StairsDown && flows();
    }
    game.floor.map.can_step(at, dir) && game.enemy_at(at + dir).is_none()
}

/// Can a walk let go too near its cell to stop there walk on into the next
/// cell instead, and stop there? Only a walk (a tap stops where it was
/// going), with no other press waiting or key held (a turn at a junction
/// is made at the junction), the way on open, and not on into the way on's
/// arch (which would take you through unasked).
fn can_coast(game: &Game, stride: &Stride, queued: Option<Command>, actions: &Actions) -> bool {
    let next = stride.to + stride.dir;
    let into_arch = |at: GridPos| at == game.floor.stairs && stride.dir == game.floor.stairs_dir;
    stride.held
        && queued.is_none()
        && held_move(actions).is_none()
        && !into_arch(stride.to)
        && way_on(game, stride.to, stride.dir, || false)
        && !into_arch(next)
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
    mut crossings: MessageWriter<CrossingBegan>,
    told: Option<Res<arch::ArchLeadsTo>>,
    arrived: Option<ResMut<arch::Arrived>>,
    ahead: Option<Res<crate::ahead::Ahead>>,
    seen: (
        Option<Res<crate::beyond::Beyond>>,
        Option<Res<crate::beyond::Doorway>>,
    ),
    mut buf: Local<Vec<Event>>,
) {
    let Ok(mut anim) = cams.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    // The area made ahead, all of it, while the renderer can draw what it
    // has (so it shows the moment it is spawned).
    let ready = ahead
        .and_then(|a| match a.stage() {
            (Some(floor), crate::ahead::Stage::Made) => Some(floor),
            _ => None,
        })
        .filter(|_| arrived.as_ref().is_none_or(|a| a.drawable));

    // The area beyond the arch, seen live through it, ready to walk
    // straight into (`beyond.rs`): the map between the doorways, and the
    // doorway here.
    let floor_id = (run.run_seed, run.depth);
    let (beyond, doorway) = seen;
    let live = beyond
        .as_ref()
        .and_then(|b| b.live(floor_id))
        .filter(|_| ready == Some((run.run_seed, run.depth + 1)))
        .zip(
            doorway
                .as_ref()
                .filter(|d| d.floor == Some(floor_id))
                .and_then(|d| d.door.as_ref())
                .map(|d| (d.at, d.f)),
        );
    // A new floor or a restart: snap to the new start, forget pending input.
    // Come through an arch, the area dissolves in out of the one left
    // behind, and the walk goes on: the press made on the way through is
    // kept, and a step on made this frame leaves at the speed the glide came
    // through at, as far along as the glide ran past its end. Anything else
    // dithers in out of the place's colour, from rest.
    let mut lead_in = None;
    if anim.synced_to != floor_id {
        let Some(h) = arrive(&mut anim, &mut run, dt) else {
            return;
        };
        lead_in = Some(h);
    }
    // (Read first: `Run` is touched only while its residents hold still.)
    if run.still {
        hold_residents(&anim, &mut run);
    }
    if !run.player.is_alive() {
        anim.crossing = None;
        return;
    }
    if hold.holds_the_game() {
        anim.queued = None;
        anim.attack_buffer = 0.0;
        return;
    }

    // Near the way on, the next area is made ahead.
    if near_the_way_on(&run) && !run.next_is_prepared() {
        let _span = crate::spans::span("core:prepare_next");
        run.prepare_next();
    }

    // The glide through an arch advances by no more than `FRAME_CLAMP` a
    // frame, so a slow frame never skips it.
    anim.elapsed += if anim.crossing.is_some() {
        dt.min(arch::FRAME_CLAMP)
    } else {
        dt
    };
    if let Some(stride) = anim.stride.as_mut() {
        stride.age += dt;
    }
    // A motion ending now hands its overshoot, and the speed it arrives at,
    // to a step the same way that follows at once, so a walk never stalls a
    // frame. The glide through an arch ends in `cross`, and hands them on
    // across the snap to a step on (`lead_in`).
    let (lead_in, mut carry) = lead_in.unwrap_or((0.0, 0.0));
    let (mut arriving, mut ended) = (0.0, None);
    if anim.crossing.is_none() && anim.busy() && anim.elapsed >= anim.duration {
        carry = anim.elapsed - anim.duration;
        arriving = anim.arriving_speed();
        ended = anim.stride.take();
        anim.motion = Motion::Idle;
    }

    // A forward step into the way-on cell, toward its arch, goes on in.
    let stepped_in = ended.is_some_and(|s| {
        s.cmd == Command::Step(Step::Forward)
            && s.to == run.floor.stairs
            && s.dir == run.floor.stairs_dir
    });
    if anim.crossing.is_none() && stepped_in && run.facing_the_way_on() {
        let lead = arch::lead(&run, told.as_deref().and_then(|t| t.0));
        // A held walk glides on in at its pace, from as far as its step ran
        // past the cell; a step that eased into the cell glides in from rest.
        begin_crossing(&mut anim, &mut run, &lead, arriving, live, &mut crossings);
        anim.elapsed = carry;
    }
    // Going through: a beat, the glide in, then through, once. Blows wait
    // (and miss), and a movement pressed meanwhile is kept for the next
    // area.
    if anim.crossing.is_some() {
        if let Some(cmd) = fresh_move(&actions) {
            anim.queued = Some(cmd);
        }
        cross(&mut anim, &mut run, dt, &actions, ready, &mut buf);
        came_through(&anim, &run, arrived);
        // Walked straight through into the area seen beyond: the eye is
        // there now, the same frame.
        if anim.synced_to != (run.run_seed, run.depth)
            && anim.handoff.is_some_and(|h| h.through.is_some())
        {
            arrive(&mut anim, &mut run, dt);
        }
        publish(&mut buf, &mut writer);
        return;
    }

    // Attacks don't wait for movement: swinging mid-step feels right.
    // Holding the button keeps swinging at whatever is in reach; with
    // nothing there (a kill, a creature shoved a cell back) it waits for
    // the next to come in front rather than spend Chi on the air. A fresh
    // press still swings at nothing.
    // While the area is not yet in view (its residents holding still) a
    // press swings at nothing: no blow wakes what you cannot see.
    let p = &run.player;
    let pressed = actions.just_pressed(Action::Attack) && !run.still;
    if pressed {
        anim.attack_buffer = ATTACK_BUFFER_SECS.max(p.attack_cooldown + ATTACK_GRACE_SECS);
    }
    let pending = anim.attack_buffer > 0.0;
    anim.attack_buffer = (anim.attack_buffer - dt).max(0.0);
    let held = actions.pressed(Action::Attack) && run.foe_in_reach().is_some();
    if p.attack_cooldown <= 0.0
        && !run.still
        && (attack_now(pending, pressed, anim.attack_buffer <= 0.0, p.can_attack())
            || (held && p.can_attack())
            || bot.presses(Action::Attack))
    {
        anim.attack_buffer = 0.0;
        run.apply(Command::Attack, &mut buf);
    }

    // Fresh movement presses are buffered (latest wins) so taps during
    // motion count.
    if let Some(cmd) = fresh_move(&actions) {
        anim.queued = Some(cmd);
    }

    if !anim.busy() {
        // Holding a direction keeps walking; a walk let go too late to stop
        // on the cell it reached walks on into the next; the bot presses its
        // own keys.
        let queued = anim.queued;
        let next_move = queued.or_else(|| held_move(&actions)).or_else(|| {
            Action::ALL
                .into_iter()
                .filter(|a| bot.presses(*a))
                .find_map(command_for)
        });
        // Standing in the way-on cell facing its arch, a press on walks in.
        if next_move == Some(Command::Step(Step::Forward)) && run.facing_the_way_on() {
            anim.queued = None;
            let lead = arch::lead(&run, told.as_deref().and_then(|t| t.0));
            begin_crossing(&mut anim, &mut run, &lead, 0.0, live, &mut crossings);
            cross(&mut anim, &mut run, 0.0, &actions, ready, &mut buf);
            came_through(&anim, &run, arrived);
            publish(&mut buf, &mut writer);
            return;
        }
        let queued = anim.queued.take();
        let next = queued
            .map(|c| (c, false))
            .or_else(|| held_move(&actions).map(|c| (c, true)))
            .or_else(|| {
                ended
                    .filter(|s| arriving > 0.0 && can_coast(&run, s, queued, &actions))
                    .map(|s| (s.cmd, true))
            })
            .or_else(|| {
                Action::ALL
                    .into_iter()
                    .filter(|a| bot.presses(*a))
                    .find_map(command_for)
                    .map(|c| (c, false))
            });
        if let Some((cmd, from_hold)) = next {
            // Only a step the same way goes on at the pace: after a step,
            // the same step; through an arch, a step on.
            let pace = match ended {
                Some(s) if s.cmd == cmd => arriving,
                None if cmd == Command::Step(Step::Forward) => lead_in,
                _ => 0.0,
            };
            let first = buf.len();
            run.apply(cmd, &mut buf);
            if start_motion(&mut anim, cmd, &buf[first..], from_hold, pace) {
                // Planned from its start, then caught up by the overshoot.
                plan_stride(&mut anim, &actions, &run, dt);
                anim.elapsed = carry;
            }
            // A held walk into a wall or a creature stays calm: nothing to
            // see (the camera's rule) and nothing to hear, frame after frame.
            if from_hold {
                buf.retain(|e| !matches!(e, Event::Bumped { .. }));
            }
        }
    }
    plan_stride(&mut anim, &actions, &run, dt);
    publish(&mut buf, &mut writer);
}

/// Snap to the area `run` is in now (a new floor, a restart): come
/// through an arch, as the crossing handed it on; else out of the place's
/// own colour, from rest. Returns the walk going on (its speed, and how far
/// it ran past the glide's end) for a step on made this frame; none if it
/// does not go on, or (walked straight through into an area seen live)
/// goes on as the glide mapped across the doorway.
fn arrive(anim: &mut Animator, run: &mut Game, dt: f32) -> Option<(f32, f32)> {
    let floor_id = (run.run_seed, run.depth);
    let handoff = anim.handoff.filter(|h| h.floor == floor_id);
    let arrival = handoff.map(|h| Arrival {
        out: h.out,
        field: h.field,
        announce: h.announce,
        through: true,
        made: h.made,
        seamless: h.through.is_some(),
        from: Some(h.from),
    });
    let swaps = anim.swaps;
    *anim = Animator::arriving(run, arrival);
    anim.swaps = swaps;
    let Some(h) = handoff else {
        if run.still {
            hold_residents(anim, run);
        }
        return None;
    };
    anim.queued = h.queued;
    if let Some((motion, elapsed, duration, walk)) = h.through {
        // The glide goes on from where it was, as it was, into the cell
        // you arrive in, as the last step of a walk.
        anim.motion = motion;
        anim.elapsed = elapsed;
        anim.duration = duration;
        if let Motion::Glide { to, .. } = motion {
            anim.rest = to;
        }
        anim.stride = Some(Stride {
            cmd: Command::Step(Step::Forward),
            to: run.player.pos,
            dir: run.player.facing,
            held: walk,
            coast: false,
            age: 0.0,
        });
        return None;
    }
    Some((h.speed, h.overshoot + dt))
}

/// A new area's residents hold still until it is wholly in view, then
/// settle (`Game::settle`: a moment's grace before they notice you).
fn hold_residents(anim: &Animator, run: &mut Game) {
    if !run.still {
        return;
    }
    if anim.in_view() {
        run.settle();
        debug!("floor {} in view: its residents may stir", run.depth);
    } else {
        run.keep_still();
    }
}

/// In the way-on cell or a cell beside it (beside on the grid: a cell
/// through a wall counts too): the next area should be ready.
fn near_the_way_on(game: &Game) -> bool {
    let (at, way) = (game.player.pos, game.floor.stairs);
    (at.x - way.x).abs() + (at.y - way.y).abs() <= 1
}

/// Gone through the arch into the floor `run` is on now: say so, for its
/// afterglow (`arch::Arrived::through`).
fn came_through(anim: &Animator, run: &Game, arrived: Option<ResMut<arch::Arrived>>) {
    let floor = (run.run_seed, run.depth);
    if let (Some(h), Some(mut arrived)) = (anim.handoff, arrived)
        && h.floor == floor
        && arrived.through != Some(floor)
    {
        arrived.through = Some(floor);
    }
}

/// Start through the arch `lead` describes, gliding in at `u0`: blows wound
/// up beside you miss from now on (`Game::begin_crossing`).
fn begin_crossing(
    anim: &mut Animator,
    run: &mut Game,
    lead: &arch::Lead,
    u0: f32,
    live: Option<(DoorMap, (Vec3, Vec3))>,
    crossings: &mut MessageWriter<CrossingBegan>,
) {
    run.begin_crossing();
    run.prepare_next();
    anim.queued = None;
    anim.attack_buffer = 0.0;
    anim.crossing = Some(Crossing {
        since: 0.0,
        grade: lead.grade,
        tint: arch::field(lead.next),
        reach: lead.reach,
        u0,
        gliding: false,
        applied: false,
        here: lead.here,
        next: lead.next,
        split: 0.5,
        through: live.map(|(map, door)| Through {
            map,
            door,
            from: Vec3::ZERO,
            swap: 0.0,
        }),
    });
    crossings.write(CrossingBegan {
        next: lead.next,
        between: lead.between(),
    });
}

/// A frame of the walk through the arch, `dt` long: the beat (if any), the
/// glide in, then through, once, as the glide ends: the canvases swap, so
/// the last picture of this area holds over the next, and the crossing's
/// colour and pace, and the walk going on, are handed on to it. Into an
/// area made ahead and drawable (`ready`), it is not held, and dithers in
/// quickly; otherwise it holds until the area shows. Should the rules not
/// let it through, it stays where it is.
///
/// A walk glides in at its pace and keeps it. From rest the glide eases
/// in, as a step does; held on as long as a tap could last, or pressed
/// again, it arrives at the walking pace instead of at rest, to walk on
/// through.
fn cross(
    anim: &mut Animator,
    run: &mut Game,
    dt: f32,
    actions: &Actions,
    ready: Option<(u64, u32)>,
    buf: &mut Vec<Event>,
) {
    let Some(mut c) = anim.crossing else {
        return;
    };
    c.since += dt.min(arch::FRAME_CLAMP);
    if !c.gliding && c.since >= c.grade.beat {
        c.gliding = true;
        let from = anim.rest;
        // Through a doorway seen live, the glide runs on past it to where
        // the eye comes to rest in the next area (as far, mapped back
        // here), and the swap comes as the eye reaches the doorway.
        let reach = match c.through.as_mut() {
            Some(t) => {
                let (at, f) = t.door;
                let to_door = (at - from.pos).dot(f);
                t.from = from.pos;
                t.swap = to_door + EYE_BACK - SWAP_SHORT;
                to_door + EYE_BACK + (t.map.rest_in() - EYE_BACK) / t.map.scale()
            }
            None => c.reach,
        };
        let to = Pose {
            pos: from.pos + grid_dir(run.floor.stairs_dir) * reach,
            yaw: from.yaw,
        };
        let (u1, secs) = if c.u0 > 0.0 {
            (c.u0, reach / c.u0)
        } else {
            (0.0, c.grade.glide * reach / arch::REACH_PASSAGE)
        };
        // A walk goes on from as far as its step ran past the cell.
        let ran_on = if c.u0 > 0.0 { anim.elapsed } else { 0.0 };
        // Through a doorway seen live the look has all moved by the swap.
        c.split = if c.through.is_some() {
            1.0
        } else {
            secs / (secs + arch::MADE_OUT)
        };
        anim.start(
            Motion::Glide {
                from,
                to,
                u0: c.u0,
                u1,
            },
            secs,
        );
        anim.elapsed = ran_on;
        anim.rest = to;
    }
    if !c.gliding || c.applied {
        anim.crossing = Some(c);
        return;
    }
    let forward = Some(Command::Step(Step::Forward));
    let last_frame = anim.elapsed + dt >= anim.duration;
    let on = anim.queued == forward
        || (held_move(actions) == forward && (c.since >= HOLD_SECS || last_frame));
    if on && anim.arriving_speed() < PACE {
        anim.retarget(PACE);
    }
    // Through a doorway seen live: at the doorway.
    let at_door = c
        .through
        .is_some_and(|t| anim.pose().pos.distance(t.from) >= t.swap - 1e-4);
    if at_door || anim.elapsed >= anim.duration {
        c.applied = true;
        let (speed, overshoot) = (anim.arriving_speed(), anim.elapsed - anim.duration);
        let first = buf.len();
        let timing = crate::spans::span("core:descend");
        run.apply(Command::Descend, buf);
        drop(timing);
        let through = buf[first..]
            .iter()
            .any(|e| matches!(e, Event::Descended { .. }));
        if through {
            let floor = (run.run_seed, run.depth);
            let made = ready == Some(floor);
            // Into an area seen live: the glide, mapped across the doorway
            // (the eye mapped, so it stands as far back as it does here).
            let seamless = c.through.filter(|_| made && at_door).and_then(|t| {
                let Motion::Glide { from, to, u0, u1 } = anim.motion else {
                    return None;
                };
                let map = |p: Pose| {
                    let (pos, yaw) = crate::beyond::map_pose(&t.map, p.pos, p.yaw);
                    Pose { pos, yaw }
                };
                let s = t.map.scale();
                let motion = Motion::Glide {
                    from: map(from),
                    to: map(to),
                    u0: u0 * s,
                    u1: u1 * s,
                };
                Some((motion, anim.elapsed, anim.duration, c.u0 > 0.0 || on))
            });
            // Anything else holds the last picture over the next area.
            if seamless.is_none() {
                anim.swaps = anim.swaps.wrapping_add(1);
                c.through = None;
            }
            info!(
                "through the arch into floor {}: {}",
                run.depth,
                match (seamless.is_some(), made) {
                    (true, _) => "seen live, walked straight into",
                    (false, true) => "made ahead, not held",
                    (false, false) => "held until it shows",
                }
            );
            anim.handoff = Some(Handoff {
                floor,
                out: if made { arch::MADE_OUT } else { c.grade.out },
                field: c.tint,
                announce: c.grade == arch::BETWEEN,
                made,
                from: (c.here, c.split),
                speed,
                overshoot,
                queued: anim.queued,
                through: seamless,
            });
        } else {
            // Nowhere to go: it stays where it is, and blows land again.
            run.crossing = false;
            anim.crossing = None;
            let rest = Pose::at(run.player.pos, run.player.facing);
            anim.rest = rest;
            anim.motion = Motion::Idle;
            return;
        }
    }
    anim.crossing = Some(c);
}

/// How the step under way arrives: still at the walking pace while its key
/// is held (or pressed again), nothing else waits and the way on is open (a
/// fresh press counts once held for `HOLD_SECS`, or on its step's last
/// frame, judged by this one's length `dt`, so a tap stays a tap);
/// otherwise easing into its cell. A walk let go too near its cell to stop
/// there gently keeps the pace instead, to walk on into the next cell and
/// stop there, if it can ([`can_coast`]).
fn plan_stride(anim: &mut Animator, actions: &Actions, game: &Game, dt: f32) {
    let Some(mut stride) = anim.stride else {
        return;
    };
    let queued = anim.queued;
    let again = queued == Some(stride.cmd);
    let last_frame = anim.elapsed + dt >= anim.duration;
    let walking = (again || (queued.is_none() && held_move(actions) == Some(stride.cmd)))
        && (stride.held || stride.age >= HOLD_SECS || last_frame)
        && way_on(game, stride.to, stride.dir, || {
            stride.cmd == Command::Step(Step::Forward)
        });
    stride.coast = !walking
        && anim.arriving_speed() > 0.0
        && (stride.coast || !anim.room_to_stop())
        && can_coast(game, &stride, queued, actions);
    anim.stride = Some(stride);
    let u1 = if walking || stride.coast { PACE } else { 0.0 };
    if anim.arriving_speed() != u1 {
        anim.retarget(u1);
    }
}

/// Start the motion `cmd` led to, given the speed it goes on at from the
/// step that just ended (0 for anything but a step the same way). True when
/// it goes on at that pace: a walk's next step.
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
                // A walk goes on at its pace from the cell it just reached
                // (`plan_stride` decides whether it stops there); anything
                // else starts and ends at rest.
                chained = arriving > 0.0;
                let glide = Motion::Glide {
                    from,
                    to,
                    u0: arriving,
                    u1: arriving,
                };
                anim.start(glide, STEP_SECS);
                anim.stride = Some(Stride {
                    cmd,
                    to: cell + dir,
                    dir,
                    held: from_hold || chained,
                    coast: false,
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

pub(crate) fn react_to_events(
    time: Res<Time>,
    run: Res<Run>,
    hold: crate::Hold,
    arrived: Option<Res<arch::Arrived>>,
    mut events: MessageReader<GameEvent>,
    mut cams: Query<&mut Animator, With<PlayerCamera>>,
) {
    let Ok(mut anim) = cams.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    anim.shake = (anim.shake - dt).max(0.0);
    // The area comes into view once it is up, on the clamped clock, so the
    // dither never jumps across the frame it was built in; and not while
    // the game is held (a screen over it).
    if !hold.holds_the_game() {
        let shows = arrived.is_none_or(|a| a.shows((run.run_seed, run.depth)));
        anim.advance_arrival(dt, shows);
    }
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

#[allow(clippy::too_many_arguments)]
fn animate_camera(
    time: Res<Time>,
    run: Res<Run>,
    ground: Res<GroundHeights>,
    held: Option<Res<arch::HeldCrossing>>,
    told: Option<Res<arch::ArchLeadsTo>>,
    mut fade: ResMut<ScreenFade>,
    mut passage: Option<ResMut<arch::Passage>>,
    mut cams: Query<(&Animator, &mut Transform), With<PlayerCamera>>,
) {
    for (anim, mut t) in &mut cams {
        if let Some(passage) = passage.as_mut() {
            let now = anim.passage(&run, || {
                arch::lead(&run, told.as_ref().and_then(|t| t.0)).next
            });
            if **passage != now {
                **passage = now;
            }
        }
        let eye_height = Look::of(&run.floor).eye_height;
        *t = anim.transform(time.elapsed_secs(), eye_height);
        // Wade down into water and climb stairs smoothly, never in a jump.
        t.translation.y += ground.at(anim.pose().pos);
        let (amount, color) = anim.fade();
        let (dissolve, tint) = anim.dissolve();
        *fade = ScreenFade {
            amount,
            color,
            dissolve,
            tint,
            swaps: anim.swaps,
            announce: anim.announce(),
        };
        // A tool holding the walk through the arch part way: the eye that
        // far into its glide (the picture as it is: a dissolve comes only
        // with the next area).
        let Some(k) = held.as_ref().and_then(|h| h.0) else {
            continue;
        };
        if run.facing_the_way_on() && !anim.busy() && anim.fade().0 <= 0.0 {
            let lead = arch::lead(&run, told.as_ref().and_then(|t| t.0));
            let k = k.clamp(0.0, 1.0);
            t.translation += grid_dir(run.floor.stairs_dir) * lead.reach * ease(k);
        }
    }
}

/// A camera for the headless test app (see `crate::testing`).
#[cfg(test)]
pub(crate) fn spawn_test_camera(world: &mut World) {
    let run = world.resource::<Run>();
    let anim = Animator::arriving(run, None);
    world.spawn((PlayerCamera, anim));
}

/// How far the test camera's picture has dithered into a field, and which.
#[cfg(test)]
pub(crate) fn fade_now(world: &mut World) -> (f32, Color) {
    let mut cams = world.query_filtered::<&Animator, With<PlayerCamera>>();
    cams.single(world)
        .map(|a| a.fade())
        .unwrap_or((0.0, Color::NONE))
}

/// How much of the picture left behind lies over the test camera's, and
/// how many crossings have swapped the canvases.
#[cfg(test)]
pub(crate) fn dissolve_now(world: &mut World) -> (f32, u32) {
    let mut cams = world.query_filtered::<&Animator, With<PlayerCamera>>();
    cams.single(world)
        .map(|a| (a.dissolve().0, a.swaps))
        .unwrap_or((0.0, 0))
}

/// How far the test camera's walk from one place into the next has got.
#[cfg(test)]
pub(crate) fn passage_now(world: &mut World) -> arch::Passage {
    let mut cams = world.query_filtered::<&Animator, With<PlayerCamera>>();
    let world = &*world;
    let run: &Game = world.resource::<Run>();
    cams.single(world)
        .map(|a| a.passage(run, || arch::lead(run, None).next))
        .unwrap_or_default()
}

/// Where the test camera's eye is, at the eye's own height.
#[cfg(test)]
pub(crate) fn eye_now(world: &mut World) -> Vec3 {
    let mut cams = world.query_filtered::<&Animator, With<PlayerCamera>>();
    cams.single(world)
        .map(|a| a.transform(0.0, EYE_HEIGHT).translation)
        .unwrap_or_default()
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

    /// A step one cell along x at speed `u` (0 for a tap's), `elapsed`
    /// seconds in.
    fn step_along_x(u: f32, elapsed: f32) -> Animator {
        let mut anim = Animator::new(Pose::default(), (0, 1));
        let glide = Motion::Glide {
            from: Pose::default(),
            to: Pose {
                pos: Vec3::X,
                yaw: 0.0,
            },
            u0: u,
            u1: u,
        };
        anim.start(glide, STEP_SECS);
        anim.elapsed = elapsed;
        anim
    }

    #[test]
    fn retargeting_keeps_the_camera_where_and_as_fast_as_it_was() {
        // A tap found to be a walk: half way, or almost there and slowing.
        for elapsed in [0.07, HOLD_SECS] {
            let mut anim = step_along_x(0.0, elapsed);
            let (at, speed) = (anim.pose().pos, anim.speed());
            anim.retarget(PACE);
            assert!(anim.pose().pos.distance(at) < 1e-5);
            assert!((anim.speed() - speed).abs() < 1e-3);
            // It gets there no later than it would have, now at the walking
            // pace, changing speed evenly: never slower than both on the way
            // (nor backing up).
            assert!(anim.duration <= STEP_SECS - elapsed + 1e-6);
            let total = anim.duration;
            for i in 0..=20 {
                anim.elapsed = total * i as f32 / 20.0;
                assert!(anim.speed() >= speed.min(PACE) - 1e-3, "at {elapsed}");
            }
            assert!(anim.pose().pos.distance(Vec3::X) < 1e-5);
            assert!((anim.speed() - PACE).abs() < 1e-3);
        }
    }

    #[test]
    fn stopping_a_walk_brakes_without_a_surge() {
        // The key is let go half way through a step at the walking pace,
        // then only a tenth of a cell before it ends.
        for left in [0.5, 0.1] {
            let mut anim = step_along_x(PACE, STEP_SECS * (1.0 - left));
            let at = anim.pose().pos;
            assert_eq!(anim.room_to_stop(), left >= STOP_ROOM);
            anim.retarget(0.0);
            assert!(anim.pose().pos.distance(at) < 1e-5);
            assert!((anim.speed() - PACE).abs() < 1e-3, "no jolt");
            // Slower every moment, never faster, until it rests on the cell;
            // with room, never harder than BRAKE; without, evenly.
            let n = 50;
            let total = anim.duration;
            let step = total / n as f32;
            let limit = if left >= STOP_ROOM {
                BRAKE
            } else {
                PACE * PACE / (2.0 * left)
            };
            let mut last = anim.speed();
            for i in 1..=n {
                anim.elapsed = step * i as f32;
                let speed = anim.speed();
                assert!(speed <= last + 1e-4, "sped up to {speed}");
                assert!(last - speed <= limit * step * 1.01 + 1e-3, "braked hard");
                last = speed;
            }
            assert!(last.abs() < 1e-3);
            assert!(anim.pose().pos.distance(Vec3::X) < 1e-5);
        }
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
        for fps in [30.0, 60.0, 144.0] {
            let dt = 1.0 / fps;
            // Let go on every frame of a whole step, well into the walk.
            let frames = (STEP_SECS / dt).ceil() as usize + 1;
            for k in 0..frames {
                let held = 0.96 + k as f32 * dt;
                let (xs, released) = walk(fps, held);
                let moves: Vec<f32> = xs.windows(2).map(|w| (w[1] - w[0]) / (PACE * dt)).collect();
                // After the first step, until the key is let go, every frame
                // moves the same distance: no stop-start at the cells.
                let first_step = (STEP_SECS / dt).ceil() as usize + 1;
                for (i, &m) in moves[first_step..released].iter().enumerate() {
                    assert!(
                        (m - 1.0).abs() < 0.1,
                        "{fps} fps, frame {}: moved {m:.3} of the pace",
                        first_step + i,
                    );
                }
                // Then it eases out to rest on a cell, frame by frame from
                // the last one held: never faster, never stopping short (no
                // frame 0.4 of the pace slower than the one before), in a
                // third of a cell or more from where the key was found let
                // go (walking on into the next cell if that was nearer one),
                // and in a third of a second at most.
                let rest = *xs.last().unwrap();
                assert!((rest - 0.5).fract().abs() < 1e-3, "rests at {rest}");
                for w in moves[released - 1..].windows(2) {
                    assert!(
                        w[1] <= w[0] + 1e-4,
                        "{fps} fps, {held}: sped up while stopping"
                    );
                    assert!(w[0] - w[1] < 0.4, "{fps} fps, {held}: stopped short");
                }
                let stop = rest - xs[released + 1];
                assert!(
                    (STOP_ROOM - 1e-3..1.0 + STOP_ROOM + 1e-3).contains(&stop),
                    "{fps} fps, {held}: stopped {stop} on"
                );
                let still = moves[released..].iter().position(|m| m.abs() < 1e-6);
                assert!(
                    still.is_some_and(|f| f as f32 * dt <= 1.0 / 3.0 + 1e-3),
                    "{fps} fps, {held}: still after {still:?} frames"
                );
            }
        }
    }

    #[test]
    fn a_tap_still_eases_in_and_out() {
        // However long it is held, a press shorter than a step is a tap: one
        // cell, exactly the smoothstep it always was.
        for fps in [30.0, 60.0, 144.0] {
            let dt = 1.0 / fps;
            for held in 1..=(STEP_SECS / dt) as usize {
                let mut app = testing::app(testing::corridor(10));
                let start = view_x(&mut app);
                let mut xs = vec![];
                for k in 0..(0.4 / dt) as usize {
                    let keys: &[Action] = if k < held { &[Action::Forward] } else { &[] };
                    testing::frame_of(&mut app, keys, dt);
                    xs.push(view_x(&mut app) - start);
                }
                for (k, &x) in xs.iter().enumerate() {
                    let t = (k as f32 * dt / STEP_SECS).min(1.0);
                    assert!(
                        (x - ease(t)).abs() < 1e-4,
                        "{fps} fps, {held} held, frame {k}: {x}"
                    );
                }
            }
        }
    }

    /// Walk the corridor along `g` at 60 fps until the camera is less than
    /// `before` short of cell `x`, the player already there; then `then`,
    /// for one frame, and nothing until all is still.
    fn walk_up_to(g: Game, x: i32, before: f32, then: &[Action]) -> App {
        let mut app = testing::app(g);
        let reached = (0..200).any(|_| {
            testing::frame(&mut app, &[Action::Forward]);
            let there = app.world().resource::<Run>().player.pos.x == x;
            there && view_x(&mut app) > x as f32 + 0.5 - before
        });
        assert!(reached, "never came within {before} of cell {x}");
        testing::frame(&mut app, then);
        testing::run_for(&mut app, &[], 1.0);
        app
    }

    #[test]
    fn a_walk_let_go_late_walks_on_a_cell_but_never_into_the_way_on() {
        // Let go a tenth of a cell before cell 5: on to cell 6 and stop.
        let app = &mut walk_up_to(testing::corridor(10), 5, 0.1, &[]);
        assert_eq!(app.world().resource::<Run>().player.pos, GridPos::new(6, 1));
        assert!((view_x(app) - 6.5).abs() < 1e-4);
        // The same with the way on in cell 6: it stops on 5 instead.
        let app = &mut walk_up_to(testing::corridor(6), 5, 0.1, &[]);
        let run = app.world().resource::<Run>();
        assert_eq!((run.depth, run.player.pos), (1, GridPos::new(5, 1)));
        assert!((view_x(app) - 5.5).abs() < 1e-4);
        // Let go half a cell before: it stops on that cell.
        let app = &mut walk_up_to(testing::corridor(10), 5, 0.5, &[]);
        assert_eq!(app.world().resource::<Run>().player.pos, GridPos::new(5, 1));
    }

    #[test]
    fn only_a_walk_with_nothing_else_asked_of_it_walks_on_to_stop() {
        let mut g = testing::corridor(10);
        let to = |x, held| Stride {
            cmd: Command::Step(Step::Forward),
            to: GridPos::new(x, 1),
            dir: Facing::East,
            held,
            coast: false,
            age: 0.0,
        };
        let idle = Actions::default();
        assert!(can_coast(&g, &to(5, true), None, &idle));
        assert!(!can_coast(&g, &to(5, false), None, &idle), "a tap");
        let turn = Some(Command::Turn(Turn::Right));
        assert!(!can_coast(&g, &to(5, true), turn, &idle), "a turn waits");
        let mut strafing = Actions::default();
        strafing.hold(&[Action::StrafeLeft]);
        assert!(!can_coast(&g, &to(5, true), None, &strafing), "a key held");
        assert!(!can_coast(&g, &to(9, true), None, &idle), "into the way on");
        assert!(!can_coast(&g, &to(10, true), None, &idle), "into its arch");
        g.enemies.push(zrpg_core::Enemy::new(1, GridPos::new(6, 1)));
        assert!(!can_coast(&g, &to(5, true), None, &idle), "into a creature");
    }

    #[test]
    fn a_turn_pressed_late_in_a_walk_is_made_where_the_walk_was_going() {
        // A side passage south of cell 5, the turn pressed (Forward let go)
        // a tenth of a cell before reaching it.
        let mut g = testing::corridor(10);
        g.floor.map.set(GridPos::new(5, 2), Tile::Floor);
        let app = walk_up_to(g, 5, 0.1, &[Action::TurnRight]);
        let run = app.world().resource::<Run>();
        assert_eq!(
            (run.player.pos, run.player.facing),
            (GridPos::new(5, 1), Facing::South)
        );
    }

    #[test]
    fn pressed_again_while_stopping_a_walk_walks_on_without_stopping() {
        let mut app = testing::app(testing::corridor(40));
        testing::run_for(&mut app, &[Action::Forward], 1.03);
        testing::run_for(&mut app, &[], 2.0 * testing::DT);
        let mut last = view_x(&mut app);
        for k in 0..30 {
            testing::frame(&mut app, &[Action::Forward]);
            let x = view_x(&mut app);
            let moved = (x - last) / (PACE * testing::DT);
            assert!(moved > 0.6, "frame {k}: moved {moved:.2} of the pace");
            if k > 20 {
                assert!((moved - 1.0).abs() < 0.01, "back at the pace");
            }
            last = x;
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

    fn depth(app: &App) -> u32 {
        app.world().resource::<Run>().depth
    }

    /// The floor the way on leads to, as made ahead.
    fn next_floor(app: &App) -> (u64, u32) {
        let run = app.world().resource::<Run>();
        (run.run_seed, run.depth + 1)
    }

    /// The longest a crossing takes, from its press to the next area.
    const THROUGH: f32 = arch::BETWEEN.beat + arch::BETWEEN.glide + arch::HOLD_SECS + 0.1;

    #[test]
    fn a_run_resumed_in_the_arch_goes_through_at_a_forward_press() {
        // Standing in the way on, facing its arch (saved mid-crossing):
        // nothing happens until a press on, by the player or the bot.
        let mut g = testing::corridor(6);
        g.player.pos = g.floor.stairs;
        let mut app = testing::app(g.clone());
        testing::run_for(&mut app, &[], 1.0);
        assert_eq!(depth(&app), 1, "standing there takes you nowhere");
        testing::press(&mut app, &[Action::Forward]);
        testing::run_for(&mut app, &[], THROUGH);
        assert_eq!(depth(&app), 2);
        let mut app = testing::app(g);
        app.insert_resource(crate::auto::AutoMode(true));
        testing::run_for(&mut app, &[], THROUGH + 0.1);
        assert_eq!(depth(&app), 2, "the bot presses on");
    }

    #[test]
    fn backing_or_strafing_into_the_way_on_takes_you_nowhere() {
        // Backed into the way on: still here, after a while.
        let mut g = testing::corridor(6);
        g.player.pos = GridPos::new(5, 1);
        g.player.facing = Facing::West;
        let mut app = testing::app(g);
        testing::press(&mut app, &[Action::Back]);
        testing::run_for(&mut app, &[], 1.0);
        let run = app.world().resource::<Run>();
        assert_eq!((run.depth, run.player.pos), (1, GridPos::new(6, 1)));
        // Turned round to face the arch: still here; a press on goes.
        testing::press(&mut app, &[Action::TurnLeft]);
        testing::run_for(&mut app, &[], 0.3);
        testing::press(&mut app, &[Action::TurnLeft]);
        testing::run_for(&mut app, &[], 0.6);
        assert_eq!(depth(&app), 1, "turning in takes you nowhere");
        testing::press(&mut app, &[Action::Forward]);
        testing::run_for(&mut app, &[], THROUGH);
        assert_eq!(depth(&app), 2);

        // The ruins' gate: strafed onto from beside it, nothing; stepped
        // into from before it, through.
        let mut g = Game::new(0);
        g.enemies.clear();
        g.player.pos = GridPos::new(12, 8);
        g.player.facing = Facing::North;
        let mut app = testing::app(g);
        testing::press(&mut app, &[Action::StrafeRight]);
        testing::run_for(&mut app, &[], 1.0);
        let run = app.world().resource::<Run>();
        assert_eq!((run.depth, run.player.pos), (1, GridPos::new(13, 8)));
        testing::press(&mut app, &[Action::Back]);
        testing::run_for(&mut app, &[], 0.4);
        assert_eq!(
            app.world().resource::<Run>().player.pos,
            GridPos::new(13, 9)
        );
        testing::press(&mut app, &[Action::Forward]);
        testing::run_for(&mut app, &[], 0.3 + THROUGH);
        assert_eq!(depth(&app), 2);
    }

    /// Walk up the corridor into its way on and through, recording the
    /// eye, the fade and every event.
    /// (Eyes only while still in the first area.)
    fn walk_through(g: Game) -> (App, Vec<Vec3>, Vec<(f32, Color)>) {
        let mut app = testing::app(g);
        let (mut eyes, mut fades) = (vec![], vec![]);
        for _ in 0..240 {
            let held: &[Action] = if depth(&app) == 1 {
                &[Action::Forward]
            } else {
                &[]
            };
            testing::frame(&mut app, held);
            if depth(&app) == 1 {
                eyes.push(eye_now(app.world_mut()));
            }
            fades.push(fade_now(app.world_mut()));
        }
        (app, eyes, fades)
    }

    #[test]
    fn the_walk_through_keeps_the_eye_level_and_the_way_on_is_taken_once() {
        let (app, eyes, _) = walk_through(testing::corridor(6));
        let before = &eyes[..];
        for w in before.windows(2) {
            assert!((w[1].y - EYE_HEIGHT).abs() < 1e-4, "the eye sank");
            assert!(w[1].x >= w[0].x - 1e-4, "went back");
        }
        let far = before.iter().map(|e| e.x).fold(f32::MIN, f32::max);
        let reach = arch::lead(&testing::corridor(6), None).reach;
        // The eye stands a quarter cell behind its pose.
        assert!(far <= 6.5 + reach - EYE_BACK + 1e-3, "{far}");
        let seen = &app.world().resource::<Seen>().0;
        let through = seen
            .iter()
            .filter(|e| matches!(e, Event::Descended { .. }))
            .count();
        assert_eq!(through, 1);
    }

    /// A frame of a crossing as the screen shows it.
    #[derive(Clone, Copy, Debug)]
    struct Shown {
        depth: u32,
        field: f32,
        dissolve: f32,
        swaps: u32,
        prepared: bool,
    }

    fn shown(app: &mut App) -> Shown {
        let (field, _) = fade_now(app.world_mut());
        let (dissolve, swaps) = dissolve_now(app.world_mut());
        let run = app.world().resource::<Run>();
        Shown {
            depth: run.depth,
            field,
            dissolve,
            swaps,
            prepared: run.next_is_prepared(),
        }
    }

    /// Settle in, then stand in the way on facing its arch and press on,
    /// recording every frame of `dt` seconds from the press until the next
    /// area is clear (and `after` seconds more).
    fn cross(g: Game, dt: f32, after: f32) -> (App, Vec<Shown>) {
        cross_made(g, dt, after, false)
    }

    /// As [`cross`], the next area made ahead (`made`) or not.
    fn cross_made(g: Game, dt: f32, after: f32, made: bool) -> (App, Vec<Shown>) {
        let mut g = g;
        g.player.pos = g.floor.stairs;
        g.player.facing = g.floor.stairs_dir;
        let next = (g.run_seed, g.depth + 1);
        let mut app = testing::app(g);
        if made {
            app.insert_resource(crate::ahead::Ahead::made_for(next));
        }
        testing::run_for(&mut app, &[], 1.0);
        let from = depth(&app);
        let mut frames = vec![];
        let mut held = [Action::Forward].as_slice();
        loop {
            testing::frame_of(&mut app, held, dt);
            held = &[];
            let f = shown(&mut app);
            frames.push(f);
            if f.depth != from && f.field == 0.0 && f.dissolve == 0.0 {
                break;
            }
            assert!(frames.len() < 600, "never cleared");
        }
        for _ in 0..(after / dt).round() as usize {
            testing::frame_of(&mut app, &[], dt);
            frames.push(shown(&mut app));
        }
        (app, frames)
    }

    #[test]
    fn a_crossing_dissolves_world_to_world_never_through_a_field() {
        for g in [testing::corridor(6), stage_corridor(6)] {
            let between = arch::lead(&g, None).between();
            let from = g.depth;
            let (_, frames) = cross(g, testing::DT, 1.0);
            // Never a flat colour: no field, from the press to well after.
            assert!(frames.iter().all(|f| f.field == 0.0), "between {between}");
            // The canvases swap once, on the very frame the next area comes:
            // the picture held is the last drawn of the area left behind,
            // all of it, and the next area was made ahead of the step.
            let swap = frames.iter().position(|f| f.swaps == 1).expect("swapped");
            assert!(frames.iter().all(|f| f.swaps <= 1));
            assert_eq!(frames[swap].depth, from + 1);
            assert_eq!(frames[swap - 1].depth, from);
            assert!(frames[swap - 1].prepared, "made ahead");
            assert_eq!(frames[swap].dissolve, 1.0);
            assert!(frames[..swap].iter().all(|f| f.dissolve == 0.0));
            // Then it only ever thins, to nothing.
            for w in frames[swap..].windows(2) {
                assert!(w[1].dissolve <= w[0].dissolve, "between {between}");
            }
            assert_eq!(frames.last().unwrap().dissolve, 0.0);
        }
    }

    /// From a press on, standing in the arch, to the next area clear, at
    /// most: into a new place, and within one (not made ahead).
    const CLEAR_BETWEEN: f32 = 0.55;
    const CLEAR_WITHIN: f32 = 0.6;
    /// ...and made ahead, either way.
    const CLEAR_MADE: f32 = 0.35;

    #[test]
    fn a_crossing_made_ahead_never_holds_a_frame() {
        for g in [testing::corridor(6), stage_corridor(6)] {
            let between = arch::lead(&g, None).between();
            let from = g.depth;
            let (mut app, frames) = cross_made(g, testing::DT, 0.0, true);
            // The picture left behind lies whole over the next only on the
            // frame the canvases swap (its last picture, drawn the frame
            // before), and from the very next it thins, frame by frame, to
            // nothing: never the same twice.
            let swap = frames.iter().position(|f| f.swaps == 1).expect("swapped");
            assert_eq!(frames[swap].depth, from + 1);
            assert!(frames[..swap].iter().all(|f| f.dissolve == 0.0));
            assert_eq!(frames[swap].dissolve, 1.0);
            for w in frames[swap..].windows(2) {
                assert!(
                    w[1].dissolve < w[0].dissolve,
                    "between {between}: held at {}",
                    w[0].dissolve
                );
            }
            assert!(frames.iter().all(|f| f.field == 0.0));
            let secs = frames.len() as f32 * testing::DT;
            assert!(secs <= CLEAR_MADE + 1e-4, "between {between}: {secs} s");
            // Its name still rises only on a new place.
            let mut cams = app
                .world_mut()
                .query_filtered::<&Animator, With<PlayerCamera>>();
            let anim = cams.single(app.world()).unwrap();
            assert_eq!(anim.announce().is_some(), between);
        }
        // Not made ahead, it holds as it always has.
        let (_, frames) = cross_made(testing::corridor(6), testing::DT, 0.0, false);
        let held = frames.iter().filter(|f| f.dissolve == 1.0).count();
        assert!(held > 1, "held {held} frames");
    }

    /// Through the arch of `g`, into an area seen live beyond it (made
    /// ahead and standing behind its window, `beyond.rs`): pressed on from
    /// rest, or walked into (`walk`). Every frame's [`Shown`] and the eye,
    /// and the map between the two doorways.
    fn cross_live(g: Game, dt: f32, walk: bool) -> (Vec<Shown>, Vec<Vec3>, DoorMap) {
        let mut g = g;
        if !walk {
            g.player.pos = g.floor.stairs;
            g.player.facing = g.floor.stairs_dir;
        }
        let here = (g.run_seed, g.depth);
        let next = (g.run_seed, g.depth + 1);
        let mut ahead = g.clone();
        ahead.prepare_next();
        let next_floor = ahead.made_ahead(g.depth + 1).unwrap().clone();
        let f = grid_dir(g.floor.stairs_dir);
        let door = crate::beyond::Door {
            at: cell_center(g.floor.stairs) + f * 0.5,
            f,
            outline: vec![],
        };
        let map = crate::beyond::door_map(&door, &g.floor, &next_floor);
        let mut app = testing::app(g);
        app.insert_resource(crate::ahead::Ahead::made_for(next))
            .insert_resource(crate::beyond::Beyond::seen_live(here, next, map))
            .insert_resource(crate::beyond::Doorway {
                floor: Some(here),
                door: Some(door),
                window: None,
                card: None,
            });
        testing::run_for(&mut app, &[], 1.0);
        let (mut frames, mut eyes) = (vec![], vec![]);
        let held = [Action::Forward];
        for i in 0..(1.2 / dt).round() as usize {
            let keys: &[Action] = if walk || i == 0 { &held } else { &[] };
            testing::frame_of(&mut app, keys, dt);
            frames.push(shown(&mut app));
            eyes.push(eye_now(app.world_mut()));
        }
        (frames, eyes, map)
    }

    #[test]
    fn walked_straight_into_an_area_seen_live_nothing_is_held_or_dithered() {
        for g in [testing::corridor(6), stage_corridor(6)] {
            for walk in [false, true] {
                let from = g.depth;
                let (frames, _, _) = cross_live(g.clone(), testing::DT, walk);
                assert!(frames.iter().any(|f| f.depth == from + 1), "through");
                // No picture is held over the next area, nothing dithers,
                // and no field shows: from the press to well after.
                assert!(frames.iter().all(|f| f.swaps == 0), "walk {walk}");
                assert!(frames.iter().all(|f| f.dissolve == 0.0), "walk {walk}");
                assert!(frames.iter().all(|f| f.field == 0.0), "walk {walk}");
            }
        }
        // Not seen live (made ahead, but no window open on it), it holds
        // and dithers as it did.
        let (_, frames) = cross_made(testing::corridor(6), testing::DT, 0.0, true);
        assert!(frames.iter().any(|f| f.swaps == 1 && f.dissolve == 1.0));
    }

    #[test]
    fn the_swap_comes_as_the_eye_reaches_the_doorway_and_the_walk_goes_on() {
        for g in [testing::corridor(6), stage_corridor(6)] {
            for walk in [false, true] {
                let from = g.depth;
                let (frames, eyes, map) = cross_live(g.clone(), testing::DT, walk);
                let swap = frames
                    .iter()
                    .position(|f| f.depth == from + 1)
                    .expect("through");
                // The frame before, the eye stood short of the doorway, and
                // within a frame's walk of the swap point; the frame of the
                // swap it stands as far past it, mapped across.
                let door =
                    map.point(cell_center(g.floor.stairs) + grid_dir(g.floor.stairs_dir) * 0.5);
                let way = map.dir(grid_dir(g.floor.stairs_dir));
                let short = |eye: Vec3| (door - eye).with_y(0.0).dot(way) / map.scale();
                let before = map.point(eyes[swap - 1].with_y(0.0));
                let step = PACE * testing::DT * 1.5;
                assert!(
                    short(before) > SWAP_SHORT - 1e-3,
                    "walk {walk}: {}",
                    short(before)
                );
                assert!(
                    short(before) < SWAP_SHORT + step,
                    "walk {walk}: {}",
                    short(before)
                );
                assert!(
                    short(eyes[swap]) <= SWAP_SHORT + 1e-3,
                    "walk {walk}: {}",
                    short(eyes[swap])
                );
                // No jump across it: mapped, the eye moves on as it did,
                // never farther a frame than a walk's pace takes it.
                let mapped: Vec<Vec3> = eyes
                    .iter()
                    .enumerate()
                    .map(|(i, &e)| {
                        let e = e.with_y(0.0);
                        if i < swap { map.point(e) } else { e }
                    })
                    .collect();
                // (A press from rest glides in a touch quicker than a
                // walk, easing in and out.)
                let most = if walk { step } else { step * 1.5 };
                let steps: Vec<f32> = mapped.windows(2).map(|w| w[0].distance(w[1])).collect();
                for (i, &d) in steps.iter().enumerate() {
                    assert!(d <= most, "walk {walk}: frame {i}: {d}");
                }
                // The step across the swap is as long as those either side.
                let (a, b, c) = (steps[swap - 2], steps[swap - 1], steps[swap]);
                assert!(
                    (b - (a + c) * 0.5).abs() <= 0.25 * (a + c) * 0.5 + 1e-3,
                    "walk {walk}: {a} {b} {c}"
                );
                // A walk keeps its pace through the doorway; a press comes
                // to rest in the cell it arrives in.
                if walk {
                    let pace = mapped[swap + 2].distance(mapped[swap + 1]);
                    assert!(pace > PACE * testing::DT * 0.5, "walk: {pace}");
                } else {
                    let last = mapped.len() - 1;
                    assert!(mapped[last].distance(mapped[last - 1]) < 1e-4);
                }
            }
        }
    }

    #[test]
    fn the_look_moves_steadily_from_one_place_to_the_next() {
        // From the press on until the next area is clear, the look's share
        // of the way only grows, from the place left to the place come
        // into, and is all of the next's as it clears. Within a place there
        // is nothing to move.
        for made in [true, false] {
            let g = testing::corridor(6);
            let (here, next) = (g.floor.whereabouts(), arch::lead(&g, None).next);
            let mut g = g;
            g.player.pos = g.floor.stairs;
            let target = (g.run_seed, g.depth + 1);
            let mut app = testing::app(g);
            if made {
                app.insert_resource(crate::ahead::Ahead::made_for(target));
            }
            testing::run_for(&mut app, &[], 1.0);
            testing::frame(&mut app, &[Action::Forward]);
            let mut last = 0.0;
            let mut frames = 0;
            loop {
                let p = passage_now(app.world_mut());
                let Some(way) = p.way else {
                    break;
                };
                assert_eq!(way, (here, next), "made {made}");
                assert!(p.look >= last, "made {made}: {last} to {}", p.look);
                last = p.look;
                testing::frame(&mut app, &[]);
                frames += 1;
                assert!(frames < 600, "never cleared");
            }
            assert!(last > 0.97, "made {made}: ended at {last}");
            assert_eq!(depth(&app), 2);
            assert_eq!(fade_now(app.world_mut()).0, 0.0);
            assert_eq!(dissolve_now(app.world_mut()).0, 0.0);
        }
        let g = stage_corridor(6);
        let p = arch::lead(&g, None);
        assert_eq!(p.here, p.next, "within a place, the look is the one");
    }

    #[test]
    fn a_walk_into_a_new_place_crosses_its_sound_by_the_swap() {
        // A held walk from the corridor's start through the arch: the next
        // place's sound comes in over the last cells and the glide, never
        // going back, all of it by the swap (and so by the clear), the two
        // beds' gains at equal power all the way.
        let mut app = testing::app(testing::corridor(6));
        app.insert_resource(crate::ahead::Ahead::made_for(next_floor(&app)));
        until_clear(&mut app);
        let (mut last, mut began, mut frames) = (0.0f32, None, 0);
        let mut swapped = false;
        loop {
            testing::frame(&mut app, &[Action::Forward]);
            frames += 1;
            assert!(frames < 600, "never went through");
            let p = passage_now(app.world_mut());
            let k = if p.between().is_some() { p.sound } else { 0.0 };
            if depth(&app) == 2 && !swapped {
                swapped = true;
                assert_eq!(k, 1.0, "all of the next by the swap");
            }
            if swapped && p.way.is_none() {
                break;
            }
            assert!(k >= last - 1e-6, "{last} to {k}");
            if k > 0.0 && began.is_none() {
                began = Some(camera_at(app.world_mut()));
            }
            let (leaving, coming) = crate::audio::crossfade(k);
            assert!((leaving * leaving + coming * coming - 1.0).abs() < 1e-5);
            last = k;
        }
        assert_eq!(last, 1.0, "the next all there by the clear");
        assert_eq!(dissolve_now(app.world_mut()).0, 0.0);
        // It began over the last cells of the walk up to the way on.
        let began = began.expect("came in");
        let way = cell_center(GridPos::new(6, 1));
        let d = began.distance(way);
        assert!(
            (arch::APPROACH - 0.2..=arch::APPROACH + 0.01).contains(&d),
            "began {d} cells off"
        );
    }

    #[test]
    fn a_crossing_is_clear_within_a_dozen_slow_frames() {
        for g in [testing::corridor(6), stage_corridor(6)] {
            let between = arch::lead(&g, None).between();
            // At a frame a second (software WebGL), a bounded few frames,
            // each a step of the dissolve's dither, none skipped through.
            let (_, frames) = cross(g, 1.0, 0.0);
            assert!(
                frames.len() <= 12,
                "between {between}: {} frames",
                frames.len()
            );
            let swap = frames.iter().position(|f| f.swaps == 1).unwrap();
            assert!(
                frames.len() - swap >= 4,
                "between {between}: dissolved at once"
            );
        }
    }

    #[test]
    fn a_resumed_area_holds_still_until_it_has_dithered_in() {
        // As `persist::resume` leaves it: holding still. A creature beside
        // you stirs only once the start's dither is done, and a grace on.
        use zrpg_core::Enemy;
        let mut g = testing::corridor(6);
        let ahead = g.player.pos + g.player.facing;
        g.enemies = vec![Enemy::new(9, ahead)];
        g.hold_still();
        let mut app = testing::app(g);
        let mut frames = 0;
        while fade_now(app.world_mut()).0 > 0.0 {
            testing::frame(&mut app, &[Action::Attack]);
            frames += 1;
            assert!(frames < 300, "never cleared");
        }
        let seen = &app.world().resource::<Seen>().0;
        assert!(
            !seen.iter().any(|e| matches!(
                e,
                Event::Swung { .. } | Event::EnemyNoticed { .. } | Event::EnemyWindUp { .. }
            )),
            "{seen:?}"
        );
        testing::frame(&mut app, &[]);
        let run = app.world().resource::<Run>();
        assert!(!run.still && run.unaware > 0.0);
    }

    #[test]
    fn a_swing_while_the_next_area_comes_into_view_wakes_nothing() {
        // Pressing attack (and casting, and shooting) on every frame from the
        // swap until the area is clear: nothing is struck at and nothing
        // in it stirs before it is in view.
        use zrpg_core::Enemy;
        let mut app = testing::app(testing::corridor(6));
        let mut frames = 0;
        while depth(&app) == 1 {
            testing::frame(&mut app, &[Action::Forward]);
            frames += 1;
            assert!(frames < 300, "never went through");
        }
        let mut run = app.world_mut().resource_mut::<Run>();
        let ahead = run.player.pos + run.player.facing;
        run.enemies = vec![Enemy::new(9, ahead)];
        let seen = app.world().resource::<Seen>().0.len();
        let mut clear = false;
        for _ in 0..600 {
            let (field, _) = fade_now(app.world_mut());
            let (dissolve, _) = dissolve_now(app.world_mut());
            if field == 0.0 && dissolve == 0.0 {
                clear = true;
                break;
            }
            let press = if frames % 2 == 0 {
                [Action::Attack, Action::Shoot]
            } else {
                [Action::Attack, Action::SPELLS[0]]
            };
            testing::frame(&mut app, &press);
            frames += 1;
        }
        assert!(clear, "never cleared");
        let after = &app.world().resource::<Seen>().0[seen..];
        assert!(
            !after.iter().any(|e| matches!(
                e,
                Event::Swung { .. }
                    | Event::SpellCast { .. }
                    | Event::Launched { .. }
                    | Event::OutOfArrows
                    | Event::EnemyNoticed { .. }
                    | Event::EnemyMoved { .. }
                    | Event::EnemyWindUp { .. }
                    | Event::EnemyStruck { .. }
            )),
            "struck or stirred before the area was in view: {after:?}"
        );
        // Then it settles, with its grace (no blow was struck).
        testing::frame(&mut app, &[]);
        let run = app.world().resource::<Run>();
        assert!(!run.still && run.unaware > 0.0, "grace kept");
    }

    #[test]
    fn nothing_in_the_next_area_acts_until_it_is_clear_and_a_moment_after() {
        use zrpg_core::Enemy;
        let acts = |e: &Event| {
            matches!(
                e,
                Event::EnemyNoticed { .. }
                    | Event::EnemyMoved { .. }
                    | Event::EnemyWindUp { .. }
                    | Event::EnemyStruck { .. }
            )
        };
        for (strike, made) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut app = testing::app(testing::corridor(6));
            if made {
                app.insert_resource(crate::ahead::Ahead::made_for(next_floor(&app)));
            }
            let mut frames = 0;
            while depth(&app) == 1 {
                testing::frame(&mut app, &[Action::Forward]);
                frames += 1;
                assert!(frames < 300, "never went through");
            }
            // A resident awake-able and right in front of where you arrive.
            let mut run = app.world_mut().resource_mut::<Run>();
            let ahead = run.player.pos + run.player.facing;
            assert!(run.floor.map.is_walkable(ahead));
            run.enemies = vec![Enemy::new(9, ahead)];
            let seen = app.world().resource::<Seen>().0.len();
            let (mut clear, mut upto) = (None, None);
            for i in 0..600 {
                testing::frame(&mut app, &[]);
                let (field, _) = fade_now(app.world_mut());
                let (dissolve, _) = dissolve_now(app.world_mut());
                if clear.is_none() && field == 0.0 && dissolve == 0.0 {
                    clear = Some(i);
                    if strike {
                        upto = Some(app.world().resource::<Seen>().0.len());
                        testing::press(&mut app, &[Action::Attack]);
                        break;
                    }
                }
                if clear.is_some_and(|c| i - c >= 50) {
                    break;
                }
            }
            assert!(clear.is_some(), "never cleared");
            let all = &app.world().resource::<Seen>().0;
            let after: Vec<Event> = all[seen..upto.unwrap_or(all.len())].to_vec();
            assert!(
                !after.iter().any(acts),
                "strike {strike}, made {made}: acted before the grace was out: {after:?}"
            );
            // The grace runs out (or a strike ends it): now it comes on.
            testing::run_for(&mut app, &[], if strike { 0.1 } else { 0.3 });
            let later = &app.world().resource::<Seen>().0[seen..];
            assert!(later.iter().any(acts), "strike {strike}: never woke");
        }
    }

    #[test]
    fn a_stale_arrival_never_colours_a_restart() {
        let (mut app, _, _) = walk_through(testing::corridor(6));
        // A new run: it dithers in out of its own place's colour.
        let fresh = Game::new(77);
        let own = arch::field(fresh.floor.whereabouts());
        app.world_mut().resource_mut::<Run>().0 = fresh;
        testing::frame(&mut app, &[]);
        testing::frame(&mut app, &[]);
        let (amount, color) = fade_now(app.world_mut());
        assert!(amount > 0.0);
        assert_eq!(color, own);
    }

    /// A corridor in a stage whose arch leads on within it.
    fn stage_corridor(len: i32) -> Game {
        let mut g = testing::corridor(len);
        g.floor.place = zrpg_core::Place::Dungeon;
        g.params.dreams = zrpg_core::Dreams::Off;
        g.params.ruins_entrance = false;
        g.depth = 2;
        g.floor.stage = Some(zrpg_core::stage::stage_for(g.run_seed, 2));
        g
    }

    /// Seconds of frames until the picture is clear.
    fn until_clear(app: &mut App) -> f32 {
        let mut t = 0.0;
        while fade_now(app.world_mut()).0 > 0.0 || dissolve_now(app.world_mut()).0 > 0.0 {
            testing::frame(app, &[]);
            t += testing::DT;
            assert!(t < 5.0, "never clears");
        }
        t
    }

    #[test]
    fn the_arrival_clears_within_a_second() {
        // A run's start (or a resume): out of its own colour.
        let mut app = testing::app(testing::corridor(6));
        assert!(fade_now(app.world_mut()).0 >= 1.0);
        assert!(until_clear(&mut app) < 1.0);
        // Through an arch, into a new place and within one: the picture
        // left behind held whole through the hold however long the frame
        // the area was built in, then clear within a second.
        for g in [testing::corridor(6), stage_corridor(6)] {
            let between = arch::lead(&g, None).between();
            let mut app = testing::app(g);
            until_clear(&mut app);
            let (mut frames, from) = (0, depth(&app));
            while depth(&app) == from {
                testing::frame(&mut app, &[Action::Forward]);
                frames += 1;
                assert!(frames < 300, "never went through");
            }
            testing::frame_of(&mut app, &[], 0.5);
            assert!(
                dissolve_now(app.world_mut()).0 >= 1.0,
                "between {between}: the long frame cleared the picture held"
            );
            assert!(until_clear(&mut app) < 1.0, "between {between}");
        }
        // Not until the area is up (built, drawable), however long that
        // takes, but never for ever.
        let mut anim = Animator::new(Pose::default(), (0, 1));
        for _ in 0..60 {
            anim.advance_arrival(testing::DT, false);
        }
        assert!(anim.fade().0 >= 1.0, "cleared before the area was up");
        let mut t = 0.0;
        while anim.fade().0 > 0.0 {
            anim.advance_arrival(testing::DT, true);
            t += testing::DT;
        }
        assert!(t < 1.0, "{t}");
        let mut stuck = Animator::new(Pose::default(), (0, 1));
        let mut t = 0.0;
        while stuck.fade().0 > 0.0 {
            stuck.advance_arrival(testing::DT, false);
            t += testing::DT;
            assert!(t < arch::MOST_HELD + 1.0, "held for ever");
        }
    }

    #[test]
    fn a_start_shows_the_place_within_a_few_slow_frames() {
        // A renderer drawing a frame a second (software WebGL): a start or
        // a resume clears on the clock, within a few frames...
        let mut anim = Animator::new(Pose::default(), (0, 1));
        let mut frames = 0;
        while anim.fade().0 > 0.0 {
            anim.advance_arrival(1.0, true);
            frames += 1;
            assert!(
                frames <= 4,
                "a start sat on its colour for {frames} slow frames"
            );
        }
        // ...while a walk through an arch keeps its pace, frame by frame,
        // and never shows a field: held, or made ahead (its quick dither
        // still a few steps).
        for (out, made, most) in [(arch::BETWEEN.out, false, 4), (arch::MADE_OUT, true, 3)] {
            let mut through = Animator::new(Pose::default(), (0, 1));
            through.arrival = Arrival {
                out,
                field: Color::BLACK,
                announce: true,
                through: true,
                made,
                seamless: false,
                from: None,
            };
            if made {
                through.arrived_for = 0.0;
            }
            let mut frames = 0;
            while through.dissolve().0 > 0.0 {
                assert_eq!(through.fade().0, 0.0);
                through.advance_arrival(1.0, true);
                frames += 1;
            }
            assert!(
                frames > most,
                "made {made}: a crossing skipped through its dissolve in {frames} frames"
            );
        }
    }

    #[test]
    fn a_held_walk_flows_into_an_arch_within_a_place_or_into_a_new_one() {
        // An arch leading on within a stage, and one into a new place.
        for g in [stage_corridor(8), testing::corridor(8)] {
            let between = arch::lead(&g, None).between();
            let step = |cmd| Stride {
                cmd,
                to: g.floor.stairs,
                dir: Facing::East,
                held: true,
                coast: false,
                age: 1.0,
            };
            let mut actions = Actions::default();
            actions.hold(&[Action::Forward]);
            // A held forward step into the way on's cell goes on into the
            // arch at its pace...
            let mut anim = Animator::new(Pose::default(), (0, 1));
            let to = Pose::at(g.floor.stairs, Facing::East);
            anim.start(
                Motion::Glide {
                    from: Pose::default(),
                    to,
                    u0: PACE,
                    u1: PACE,
                },
                STEP_SECS,
            );
            anim.stride = Some(step(Command::Step(Step::Forward)));
            plan_stride(&mut anim, &actions, &g, testing::DT);
            assert_eq!(anim.arriving_speed(), PACE, "between {between}");
            // ...but a let go walk never coasts in, nor a strafe goes on.
            assert!(!way_on(&g, g.floor.stairs, Facing::East, || false));
            assert!(!can_coast(
                &g,
                &step(Command::Step(Step::Forward)),
                None,
                &Actions::default()
            ));
            let mut actions = Actions::default();
            actions.hold(&[Action::StrafeRight]);
            anim.stride = Some(step(Command::Step(Step::StrafeRight)));
            plan_stride(&mut anim, &actions, &g, testing::DT);
            assert_eq!(anim.arriving_speed(), 0.0, "between {between}");
        }
    }

    /// Whether a walk through an arch is under way.
    fn crossing_now(app: &mut App) -> bool {
        let world = app.world_mut();
        let mut cams = world.query_filtered::<&Animator, With<PlayerCamera>>();
        cams.single(world).is_ok_and(|a| a.crossing())
    }

    /// Hold Forward up the corridor `g` at `fps`, through its way on, until
    /// the first step in the next area is done: each frame's move, in cells
    /// a second, from the end of the walk's first step on, but for the two
    /// frames the canvases swap on (the picture left behind shown whole
    /// over both: the eye's last place in the area left behind, then its
    /// first in the next).
    fn held_through(g: Game, fps: f32) -> Vec<f32> {
        let dt = 1.0 / fps;
        let mut app = testing::app(g);
        testing::run_for(&mut app, &[], 1.0);
        let from = depth(&app);
        let (mut speeds, mut swapped) = (vec![], None);
        let mut was = camera_at(app.world_mut());
        let mut t = 0.0;
        loop {
            testing::frame_of(&mut app, &[Action::Forward], dt);
            t += dt;
            let at = camera_at(app.world_mut());
            let k = speeds.len();
            if swapped.is_none() && depth(&app) != from {
                swapped = Some(t);
            }
            let swap = swapped.is_some_and(|s| t - s < 1.5 * dt);
            if swap {
                assert_eq!(dissolve_now(app.world_mut()).0, 1.0, "{fps} fps");
            } else if t > STEP_SECS + 2.0 * dt {
                speeds.push(at.distance(was) / dt);
            }
            was = at;
            if swapped.is_some_and(|s| t - s > STEP_SECS + 2.0 * dt) {
                break;
            }
            assert!(k < 600, "never went through");
        }
        speeds
    }

    #[test]
    fn a_held_walk_through_an_arch_into_a_new_place_never_comes_to_rest() {
        let g = testing::corridor(8);
        assert!(arch::lead(&g, None).between());
        for fps in [60.0, 20.0] {
            let speeds = held_through(g.clone(), fps);
            let slowest = speeds.iter().copied().fold(f32::MAX, f32::min);
            assert!(
                slowest >= 0.95 * PACE,
                "{fps} fps: down to {:.2} of the pace: {speeds:?}",
                slowest / PACE
            );
        }
    }

    #[test]
    fn a_press_on_is_clear_in_little_over_half_a_second() {
        // Standing in the arch, from the press to the next area clear.
        for (g, most) in [
            (testing::corridor(6), CLEAR_BETWEEN),
            (stage_corridor(6), CLEAR_WITHIN),
        ] {
            let between = arch::lead(&g, None).between();
            let (_, frames) = cross(g, testing::DT, 0.0);
            let secs = frames.len() as f32 * testing::DT;
            assert!(secs <= most, "between {between}: {secs} s");
        }
        // Walking in, from the step into the arch to the next area clear:
        // sooner still.
        let mut app = testing::app(testing::corridor(6));
        until_clear(&mut app);
        let mut frames = 0;
        while !crossing_now(&mut app) {
            testing::frame(&mut app, &[Action::Forward]);
            frames += 1;
            assert!(frames < 300, "never went in");
        }
        let mut secs = 0.0;
        loop {
            testing::frame(&mut app, &[Action::Forward]);
            secs += testing::DT;
            let (dissolve, _) = dissolve_now(app.world_mut());
            if depth(&app) == 2 && dissolve == 0.0 {
                break;
            }
            assert!(secs < 5.0, "never cleared");
        }
        assert!(secs <= CLEAR_BETWEEN, "walking in: {secs} s");
    }

    #[test]
    fn a_press_on_made_while_going_through_walks_on_into_the_next_area() {
        // Standing in the arch: a tap goes in, and a second tap on the way
        // through is kept, not dropped. In the next area it steps on at
        // once, at the walking pace, and stops a cell on.
        let mut g = testing::corridor(6);
        g.player.pos = g.floor.stairs;
        let mut app = testing::app(g);
        testing::run_for(&mut app, &[], 1.0);
        testing::press(&mut app, &[Action::Forward]);
        assert!(crossing_now(&mut app));
        testing::press(&mut app, &[Action::Forward]);
        let mut frames = 0;
        while depth(&app) == 1 {
            testing::frame(&mut app, &[]);
            frames += 1;
            assert!(frames < 300, "never went through");
        }
        let start = app.world().resource::<Run>().player.pos;
        testing::frame(&mut app, &[]);
        let snapped = camera_at(app.world_mut());
        let run = app.world().resource::<Run>();
        let ahead = start + run.player.facing;
        assert_eq!(run.player.pos, ahead, "the kept press stepped on");
        assert!(
            snapped.distance(cell_center(start)) > 0.5 * PACE * testing::DT,
            "the step on began from rest"
        );
        testing::run_for(&mut app, &[], 0.5);
        assert_eq!(app.world().resource::<Run>().player.pos, ahead);
        assert!(camera_at(app.world_mut()).distance(cell_center(ahead)) < 1e-4);
    }
}
