//! A walk through an arch, a picture every fifteenth of a second:
//! `cargo run -p zrpg --example crossing -- --depth 3 --shots DIR`.
//!
//! It stands you in floor `--depth`'s way on (of run `--seed`, default 5),
//! facing its arch, with the floor's residents cleared; a few seconds in, it
//! presses on, and from that press it saves a picture every fourth frame
//! (`DIR/NN.png`) for `--secs` seconds (default 3.6), then ends. Every frame
//! is a sixtieth of a second of the game's time, however long it takes to
//! draw, so two runs (or two builds) give the same pictures; how long each
//! frame of the crossing really took is logged, with the creatures' doings
//! and when the next area came. `--list` prints where each of the run's
//! first floors is, and whether its arch leads on within its place or into
//! a new one.
//!
//! With `--auto`, the game plays itself from the run's start instead, and
//! the pictures are taken from each of its first `--crossings` crossings
//! (default 3) as `DIR/cK-NN.png`; it ends after the last.
//!
//! Before the press (standing in the way on, a floor at a time), a picture
//! every sixteenth frame from frame [`PRE_FROM`] on (`DIR/pre-FFFF.png`,
//! by frame): the arch as you stand before it, the next area seen
//! through it once it is made. Every second, and as the next area is built
//! behind the arch, how many lights each eye sees (`lights: yours N,
//! beyond M`: your view's and the view through the arch's, each eye's
//! torch counted once).
//!
//! The window is 960 x 720 unless `ZRPG_WINDOW` says otherwise; the HUD is
//! on unless `ZRPG_HUD=0`. Never saves.

use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use zrpg::{Frame, GameEvent, Run};
use zrpg_core::dungeon::whereabouts;
use zrpg_core::{Event, Floor, GenParams};

/// Frames a picture: fifteen a second at sixty frames.
const EVERY: u32 = 4;
/// When, in seconds of the game, the press on comes (`ZRPG_SCRIPT` takes a
/// step every 0.4 s): after the floor has come into view and settled.
const PRESS_TICKS: usize = 15;
/// Pictures before the press start this many frames in (the place up),
/// one every this many frames.
const PRE_FROM: u32 = 240;
const PRE_EVERY: u32 = 16;
/// Frames after the last picture before it ends, for the pictures to save.
const LINGER: u32 = 30;
/// The longest an auto run may play, in seconds of the game.
const AUTO_MOST: f32 = 1500.0;

#[derive(Resource)]
struct Strip {
    shots: Option<String>,
    secs: f32,
    /// The floor to cross from, or `None` for an auto run.
    depth: Option<u32>,
    crossings: u32,
    placed: bool,
    frame: u32,
    /// The frame the crossing under capture began on, and its number.
    began: Option<(u32, u32)>,
    done: u32,
    pictures: u32,
    descended: Option<u32>,
    end_at: Option<u32>,
    last: Option<Instant>,
}

fn arg(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = arg(&args, "--seed")
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    if args.iter().any(|a| a == "--list") {
        let params = GenParams::default();
        for n in 1..=16 {
            let here = whereabouts(seed, n, &params);
            let next = whereabouts(seed, n + 1, &params);
            let how = if here == next { "within" } else { "between" };
            println!("floor {n}: {here:?} -> {how}");
        }
        return;
    }
    let auto = args.iter().any(|a| a == "--auto");
    let depth = arg(&args, "--depth").and_then(|d| d.parse().ok());
    // Safety: nothing else is running yet.
    unsafe {
        std::env::set_var("ZRPG_SEED", seed.to_string());
        if std::env::var_os("ZRPG_WINDOW").is_none() {
            std::env::set_var("ZRPG_WINDOW", "960x720");
        }
        if auto {
            std::env::set_var("ZRPG_AUTO", "1");
        } else {
            let mut script = vec!["wait"; PRESS_TICKS - 1];
            script.push("w");
            std::env::set_var("ZRPG_SCRIPT", script.join(" "));
        }
    }
    let mut app = zrpg::app_unsaved();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_secs_f64(1.0 / 60.0),
    ))
    .insert_resource(Strip {
        shots: arg(&args, "--shots"),
        secs: arg(&args, "--secs")
            .and_then(|s| s.parse().ok())
            .unwrap_or(3.6),
        depth: if auto { None } else { Some(depth.unwrap_or(2)) },
        crossings: arg(&args, "--crossings")
            .and_then(|s| s.parse().ok())
            .unwrap_or(3),
        placed: false,
        frame: 0,
        began: None,
        done: 0,
        pictures: 0,
        descended: None,
        end_at: None,
        last: None,
    })
    .add_systems(Update, place.in_set(Frame::Command))
    .add_systems(Update, watch.in_set(Frame::Present));
    app.run();
}

/// Stand in the way on of the floor asked for, facing its arch, alone.
fn place(mut strip: ResMut<Strip>, mut run: ResMut<Run>) {
    let Some(depth) = strip.depth else {
        return;
    };
    if strip.placed {
        return;
    }
    strip.placed = true;
    let floor = Floor::for_depth(run.run_seed, depth, &run.params);
    run.depth = depth;
    run.player.pos = floor.stairs;
    run.player.facing = floor.stairs_dir;
    run.floor = floor;
    run.enemies.clear();
    run.drops.clear();
    info!(
        "crossing: standing in floor {depth}'s way on ({:?})",
        run.floor.whereabouts()
    );
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn watch(
    mut commands: Commands,
    mut strip: ResMut<Strip>,
    time: Res<Time>,
    run: Res<Run>,
    mut crossings: MessageReader<zrpg::arch::CrossingBegan>,
    mut events: MessageReader<GameEvent>,
    mut exit: MessageWriter<AppExit>,
    fade: Res<zrpg::ScreenFade>,
    mut clear_since: Local<Option<u32>>,
    beyond: Res<zrpg::beyond::Beyond>,
    mut built: Local<Option<(u64, u32)>>,
    lights: Query<
        (
            Option<&bevy::camera::visibility::RenderLayers>,
            &InheritedVisibility,
            &Visibility,
            Option<&ChildOf>,
        ),
        Or<(With<PointLight>, With<SpotLight>)>,
    >,
    eyes: Query<(), With<Camera>>,
) {
    strip.frame += 1;
    let frame = strip.frame;
    // How many lights each eye sees (a light hidden, or under what is
    // hidden, burns for neither).
    if frame.is_multiple_of(60) || beyond.built() != *built {
        *built = beyond.built();
        // A torch in an eye's hand counts once (hooded, it is a spot and
        // the low spill of a point light beside it).
        let (mut yours, mut there) = ((0, false), (0, false));
        for (layers, inherited, shown, parent) in &lights {
            if !inherited.get() || *shown == Visibility::Hidden {
                continue;
            }
            let count = if zrpg::beyond::Eyes::beyond(layers) {
                &mut there
            } else {
                &mut yours
            };
            if parent.is_some_and(|p| eyes.contains(p.parent())) {
                count.1 = true;
            } else {
                count.0 += 1;
            }
        }
        let n = |(lights, torch): (u32, bool)| lights + u32::from(torch);
        info!(
            "lights: yours {}, beyond {} (built {:?}; each with its torch, counted once)",
            n(yours),
            n(there),
            beyond.built()
        );
    }
    if strip.depth.is_some()
        && strip.began.is_none()
        && strip.done == 0
        && frame >= PRE_FROM
        && frame.is_multiple_of(PRE_EVERY)
        && let Some(dir) = &strip.shots
    {
        let name = format!("{dir}/pre-{frame:04}.png");
        info!("crossing: picture {name}");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(name));
    }
    let now = Instant::now();
    let took = strip
        .last
        .map(|t| now.duration_since(t).as_secs_f32() * 1000.0);
    strip.last = Some(now);
    // Every frame's time, and where it went (`ZRPG_SPANS=1`), for the
    // timeline: `x` while a crossing is under way (from the press until the
    // new place is clear), `w` otherwise.
    let spans = zrpg::spans::take();
    if let Some(ms) = took {
        let crossing = strip.began.is_some() && clear_since.is_none();
        let mut parts: Vec<String> = spans
            .iter()
            .filter(|(_, v)| *v >= 0.2)
            .map(|(k, v)| format!("{k}={v:.1}"))
            .collect();
        parts.sort();
        info!(
            "tick {frame} {ms:.1} {} dissolve={:.2} {}",
            if crossing { "x" } else { "w" },
            fade.dissolve,
            parts.join(" ")
        );
    }
    for c in crossings.read() {
        if strip.began.is_none() && strip.done < strip.crossings {
            let n = strip.done;
            strip.began = Some((frame, n));
            strip.descended = None;
            info!(
                "crossing {n}: pressed on at frame {frame} on floor {} ({}), toward {:?}",
                run.depth,
                if c.between { "between" } else { "within" },
                c.next
            );
        }
    }
    let since = |f: u32| (frame - f) as f32 / 60.0;
    for GameEvent(e) in events.read() {
        let at = strip
            .began
            .map_or(String::new(), |(f, _)| format!("+{:.3}s", since(f)));
        match e {
            Event::Descended { depth } => {
                strip.descended = Some(frame);
                info!("crossing: {at} into floor {depth} at frame {frame}");
            }
            Event::EnemyNoticed { .. }
            | Event::EnemyMoved { .. }
            | Event::EnemyWindUp { .. }
            | Event::EnemyStruck { .. }
            | Event::Swung { .. }
            | Event::SpellCast { .. } => {
                let after = strip.descended.map_or(String::new(), |d| {
                    format!(", {:.3}s after arriving", since(d))
                });
                info!("crossing: {at} {e:?}{after}");
            }
            _ => {}
        }
    }
    // Clear: the first frame after the swap with nothing of the area left
    // behind over the new one (the fade reads the frame before's state).
    if let (Some(d), Some((f, _)), None) = (strip.descended, strip.began, *clear_since)
        && frame > d + 1
        && fade.dissolve <= 0.0
        && fade.amount <= 0.0
    {
        info!(
            "crossing: clear at +{:.3}s, frame {} after the press",
            since(f),
            frame - f
        );
        *clear_since = Some(frame);
    }
    if let Some((f, n)) = strip.began {
        let t = since(f);
        if let Some(ms) = took {
            info!(
                "crossing: frame +{t:.3}s took {ms:.1} ms (floor {})",
                run.depth
            );
        }
        if (frame - f).is_multiple_of(EVERY)
            && t <= strip.secs + 1e-4
            && let Some(dir) = &strip.shots
        {
            let k = (frame - f) / EVERY;
            let name = if strip.depth.is_some() {
                format!("{dir}/{k:02}.png")
            } else {
                format!("{dir}/c{n}-{k:02}.png")
            };
            info!("crossing: picture {name} at +{t:.3}s");
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(name));
            strip.pictures += 1;
        }
        if t > strip.secs {
            strip.began = None;
            *clear_since = None;
            strip.done += 1;
            if strip.done >= strip.crossings || strip.depth.is_some() {
                strip.end_at = Some(frame + LINGER);
            }
        }
    }
    if strip.depth.is_none() && time.elapsed_secs() > AUTO_MOST && strip.end_at.is_none() {
        warn!("crossing: only {} crossings in {AUTO_MOST} s", strip.done);
        strip.end_at = Some(frame + LINGER);
    }
    if strip.end_at.is_some_and(|e| frame >= e) {
        info!("crossing: {} pictures, done", strip.pictures);
        exit.write(AppExit::Success);
    }
}
