//! How long the place you arrive in takes to draw: `cargo run -p zrpg
//! --example frametime -- [--warm N] [--frames N] [--shot PATH] [--passes]`.
//! It starts a run (seed 5 unless `ZRPG_SEED` says otherwise), waits until
//! the place's render pipelines are made (at least `FT_PROGRAMS` of them,
//! 12 unless it says, so the loading before them is never timed), lets
//! `--warm` frames go by (200), then times the next `--frames` (300): by the
//! wall clock, and by the CPU time the process spent on them (steadier when
//! other work shares the machine; under a software renderer it is the
//! drawing itself). It prints both, with what was drawn: the meshes and
//! their triangles (all, and those in view), those that cast into the sun's
//! shadow, and how many programs the pipelines compile (on the web each is
//! a WebGL program, compiled in software as it is first used; with
//! `FRAMETIME_PROGRAMS=PATH` they are listed there).
//!
//! Run it under a software renderer to see roughly what the web's software
//! WebGL will make of it: Vulkan's lavapipe (`VK_ICD_FILENAMES=.../
//! lvp_icd.json`), or closer still, the SwiftShader a headless browser
//! draws WebGL with. `ZRPG_WINDOW=WxH` sets the window; `--shot PATH`
//! saves a picture of the view as the timing starts, and `--passes` prints
//! what each render pass took where the device can time them.

use bevy::camera::visibility::VisibleEntities;
use bevy::light::NotShadowCaster;
use bevy::mesh::Mesh3d;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::PresentMode;
use std::time::Instant;

#[derive(Resource)]
struct Clock {
    warm: u32,
    frames: u32,
    /// Frames since the pipelines were made.
    seen: u32,
    start: Option<Instant>,
    /// The process's CPU time when the timing started, in seconds.
    cpu_start: f64,
    last: Option<Instant>,
    worst: f64,
    shot: Option<String>,
    /// When the program started, and how long after it a 3D camera first
    /// had something to draw.
    born: Instant,
    first: Option<f64>,
}

/// Each mesh's triangles, noted as it arrives: most leave the main world
/// for the GPU once drawn.
#[derive(Resource, Default)]
struct Sizes(std::collections::HashMap<AssetId<Mesh>, usize>);

/// The programs the render pipelines made so far compile (a pipeline's
/// shaders and their definitions), as the render world sees them.
#[derive(Resource, Clone, Default)]
struct Programs(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
    };
    if std::env::var("ZRPG_SEED").is_err() {
        // Safety: nothing else is running yet.
        unsafe { std::env::set_var("ZRPG_SEED", "5") };
    }
    let mut app = zrpg::app_unsaved();
    if args.iter().any(|a| a == "--passes") {
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    }
    // As fast as it can draw, focused or not.
    app.insert_resource(bevy::winit::WinitSettings {
        focused_mode: bevy::winit::UpdateMode::Continuous,
        unfocused_mode: bevy::winit::UpdateMode::Continuous,
    });
    let programs = Programs::default();
    app.sub_app_mut(bevy::render::RenderApp)
        .insert_resource(programs.clone())
        .add_systems(bevy::render::Render, note_programs);
    app.insert_resource(Clock {
        warm: value("--warm").unwrap_or(200),
        frames: value("--frames").unwrap_or(300).max(1),
        seen: 0,
        start: None,
        cpu_start: 0.0,
        last: None,
        worst: 0.0,
        shot: args
            .iter()
            .position(|a| a == "--shot")
            .and_then(|i| args.get(i + 1).cloned()),
        born: Instant::now(),
        first: None,
    })
    .init_resource::<Sizes>()
    .insert_resource(programs)
    .add_systems(Update, time_frames)
    .add_systems(Last, note_sizes);
    app.run();
}

fn note_programs(
    cache: Res<bevy::render::render_resource::PipelineCache>,
    programs: Res<Programs>,
) {
    use bevy::material::descriptor::PipelineDescriptor;
    use bevy::render::render_resource::CachedPipelineState;
    let mut out: Vec<String> = cache
        .pipelines()
        .filter(|p| matches!(p.state, CachedPipelineState::Ok(_)))
        .filter_map(|p| match &p.descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(d) => Some(format!(
                "{} {:?} {:?} {:?}",
                d.label.as_deref().unwrap_or("?"),
                d.vertex.shader.id(),
                d.vertex.shader_defs,
                d.fragment.as_ref().map(|f| (f.shader.id(), &f.shader_defs))
            )),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    if let Ok(mut p) = programs.0.lock() {
        *p = out;
    }
}

fn note_sizes(meshes: Res<Assets<Mesh>>, mut sizes: ResMut<Sizes>) {
    for (id, mesh) in meshes.iter() {
        let n = match mesh.try_indices() {
            Ok(ix) => ix.len(),
            Err(_) => match mesh.try_attribute(Mesh::ATTRIBUTE_POSITION) {
                Ok(a) => a.len(),
                Err(_) => continue,
            },
        };
        sizes.0.insert(id, n / 3);
    }
}

#[allow(clippy::too_many_arguments)]
fn time_frames(
    mut commands: Commands,
    mut clock: ResMut<Clock>,
    mut windows: Query<&mut Window>,
    drawn: Query<(Entity, &Mesh3d, Has<NotShadowCaster>)>,
    cameras: Query<&VisibleEntities, With<Camera3d>>,
    sizes: Res<Sizes>,
    programs: Res<Programs>,
    store: Option<Res<bevy::diagnostic::DiagnosticsStore>>,
    mut exit: MessageWriter<AppExit>,
) {
    for mut w in &mut windows {
        if w.present_mode != PresentMode::AutoNoVsync {
            w.present_mode = PresentMode::AutoNoVsync;
        }
    }
    let now = Instant::now();
    if clock.first.is_none()
        && cameras
            .iter()
            .any(|v| v.iter(std::any::TypeId::of::<Mesh3d>()).next().is_some())
    {
        clock.first = Some(now.duration_since(clock.born).as_secs_f64());
    }
    let least: usize = std::env::var("FT_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12);
    let made = programs.0.lock().map(|p| p.len()).unwrap_or(0);
    if clock.seen == 0 && made < least {
        return;
    }
    clock.seen += 1;
    if clock.seen == clock.warm {
        clock.start = Some(now);
        clock.cpu_start = cpu_seconds();
        if let Some(path) = clock.shot.clone() {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
    }
    if clock.seen > clock.warm
        && let Some(last) = clock.last
    {
        let dt = now.duration_since(last).as_secs_f64() * 1000.0;
        clock.worst = clock.worst.max(dt);
    }
    clock.last = Some(now);
    if clock.seen != clock.warm + clock.frames {
        return;
    }
    let (mut all, mut tris, mut casting, mut in_view, mut tris_in_view) = (0, 0, 0, 0, 0);
    // What the 3D cameras themselves draw (an entity's own visibility
    // counts the sun's shadow view too).
    let seen: std::collections::HashSet<Entity> = cameras
        .iter()
        .flat_map(|v| v.iter(std::any::TypeId::of::<Mesh3d>()).copied())
        .collect();
    for (e, m, no_shadow) in &drawn {
        let t = sizes.0.get(&m.0.id()).copied().unwrap_or(0);
        all += 1;
        tris += t;
        if seen.contains(&e) {
            in_view += 1;
            tris_in_view += t;
        }
        if !no_shadow {
            casting += t;
        }
    }
    let frames = f64::from(clock.frames);
    let start = clock.start.unwrap_or(now);
    println!(
        "FRAMETIME started: a camera after {:.2} s, timing after {:.2} s",
        clock.first.unwrap_or(0.0),
        start.duration_since(clock.born).as_secs_f64()
    );
    if let Ok(p) = programs.0.lock() {
        println!("FRAMETIME programs {}", p.len());
        if let Ok(path) = std::env::var("FRAMETIME_PROGRAMS") {
            let _ = std::fs::write(path, p.join("\n"));
        }
    }
    let ms = now.duration_since(start).as_secs_f64() * 1000.0 / frames;
    let cpu = (cpu_seconds() - clock.cpu_start) * 1000.0 / frames;
    println!(
        "FRAMETIME meshes {all} ({in_view} in view); tris {tris} ({tris_in_view} in view), casting {casting}"
    );
    println!(
        "FRAMETIME average {ms:.2} ms over {} frames ({:.1} fps), worst {:.2} ms; cpu {cpu:.2} ms a frame",
        clock.frames,
        1000.0 / ms,
        clock.worst
    );
    // With `--passes`, what each render pass took, as the device timed it.
    let mut passes: Vec<(String, f64)> = store
        .iter()
        .flat_map(|s| s.iter())
        .filter_map(|d| Some((d.path().as_str().to_owned(), d.average()?)))
        .filter(|(path, _)| path.starts_with("render/") && !path.ends_with("elapsed_cpu"))
        .collect();
    passes.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, v) in passes {
        println!("FRAMETIME pass {path} {v:.2}");
    }
    exit.write(AppExit::Success);
}

/// This process's user and system CPU time so far, in seconds (from
/// `/proc/self/stat`; 0 where there is none).
fn cpu_seconds() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else {
        return 0.0;
    };
    // After the command's closing bracket, utime and stime are the 12th and
    // 13th fields, in clock ticks (100 a second).
    let rest = stat.rsplit_once(')').map_or("", |(_, r)| r);
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let ticks = |i: usize| {
        fields
            .get(i)
            .and_then(|f| f.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    (ticks(11) + ticks(12)) / 100.0
}
