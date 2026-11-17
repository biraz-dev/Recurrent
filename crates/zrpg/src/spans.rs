//! Where a frame's time goes, for measuring the walk through an arch
//! (`ZRPG_SPANS=1`; the `crossing` example prints them frame by frame).
//!
//! Off, a span costs one load of a flag. On, each [`span`] adds its name
//! and its milliseconds to a list the measuring tool empties every frame
//! ([`take`]); and the plugin marks the frame's own stretches between them:
//! the game's update in its parts (`main:*`) and the renderer's
//! (`render:*`: what it uploads, specializes, queues, prepares and draws,
//! with how many pipelines it made, `render:pipelines made`).
//!
//! `ZRPG_WEBLIKE=1` runs the renderer as a browser does (`platform`): on
//! one thread, making each pipeline on the frame that first wants it.

use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Instant;

use bevy::prelude::*;

static ON: OnceLock<bool> = OnceLock::new();
static LOG: Mutex<Vec<(&'static str, f32)>> = Mutex::new(Vec::new());

/// Whether spans are being taken.
pub fn enabled() -> bool {
    *ON.get_or_init(|| {
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::env::var("ZRPG_SPANS").is_ok_and(|v| v != "0")
        }
    })
}

/// A stretch of work being timed: logged when it ends (dropped).
pub struct Span {
    name: &'static str,
    began: Instant,
}

impl Drop for Span {
    fn drop(&mut self) {
        add(self.name, self.began.elapsed().as_secs_f32() * 1000.0);
    }
}

/// Time what follows, until the returned guard is dropped (nothing when
/// spans are off).
pub fn span(name: &'static str) -> Option<Span> {
    enabled().then(|| Span {
        name,
        began: Instant::now(),
    })
}

/// Log `ms` under `name`.
pub fn add(name: &'static str, ms: f32) {
    if let Ok(mut log) = LOG.lock() {
        log.push((name, ms));
    }
}

/// Everything logged since the last call.
pub fn take() -> Vec<(&'static str, f32)> {
    LOG.lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default()
}

static FLUSH: Mutex<Vec<(&'static str, Instant)>> = Mutex::new(Vec::new());

/// Time how long the commands queued between this and [`flush_end`] take
/// to apply (spawning and despawning happen then, not in the system),
/// logged as `name`.
pub fn flush_begin(commands: &mut Commands, name: &'static str) {
    if !enabled() {
        return;
    }
    commands.queue(move |_: &mut World| {
        if let Ok(mut f) = FLUSH.lock() {
            f.push((name, Instant::now()));
        }
    });
}

/// See [`flush_begin`].
pub fn flush_end(commands: &mut Commands, name: &'static str) {
    if !enabled() {
        return;
    }
    commands.queue(move |_: &mut World| {
        let began = FLUSH.lock().ok().and_then(|mut f| {
            let i = f.iter().rposition(|(n, _)| *n == name)?;
            Some(f.swap_remove(i).1)
        });
        if let Some(t) = began {
            add(name, t.elapsed().as_secs_f32() * 1000.0);
        }
    });
}

/// The last mark each world made.
#[derive(Default)]
struct Marks {
    main: Option<Instant>,
    render: Option<Instant>,
}

static MARKS: Mutex<Marks> = Mutex::new(Marks {
    main: None,
    render: None,
});

/// A mark in the game's update: the time since its last mark goes to
/// `name` (`None` starts the frame).
fn main_mark(name: Option<&'static str>) {
    let now = Instant::now();
    let Ok(mut m) = MARKS.lock() else {
        return;
    };
    if let (Some(name), Some(last)) = (name, m.main) {
        add(name, (now - last).as_secs_f32() * 1000.0);
    }
    m.main = Some(now);
}

fn render_mark(name: Option<&'static str>) {
    let now = Instant::now();
    let Ok(mut m) = MARKS.lock() else {
        return;
    };
    if let (Some(name), Some(last)) = (name, m.render) {
        add(name, (now - last).as_secs_f32() * 1000.0);
    }
    m.render = Some(now);
}

pub struct SpansPlugin;

impl Plugin for SpansPlugin {
    fn build(&self, app: &mut App) {
        if !enabled() {
            return;
        }
        use crate::Frame;
        app.add_systems(First, || main_mark(None))
            .add_systems(
                Update,
                (
                    (|| main_mark(Some("main:first+preupdate")))
                        .before(Frame::Command)
                        .before(crate::level::Rebuild),
                    (|| main_mark(Some("main:command")))
                        .after(Frame::Command)
                        .before(Frame::Simulate),
                    (|| main_mark(Some("main:simulate")))
                        .after(Frame::Simulate)
                        .before(Frame::Present),
                    (|| main_mark(Some("main:present+rest")))
                        .after(Frame::Present)
                        .after(crate::level::Rebuild),
                ),
            )
            .add_systems(Last, || main_mark(Some("main:postupdate+last")));
        let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) else {
            return;
        };
        use bevy::render::{ExtractSchedule, Render, RenderSystems as R};
        render
            .add_systems(ExtractSchedule, || render_mark(None))
            .add_systems(
                Render,
                (
                    (|| render_mark(Some("render:extract+upload")))
                        .after(R::PrepareAssets)
                        .before(R::PrepareMeshes),
                    (|| render_mark(Some("render:meshes+views+specialize")))
                        .after(R::Specialize)
                        .before(R::PrepareViews),
                    (|| render_mark(Some("render:queue+sort")))
                        .after(R::PhaseSort)
                        .before(R::Prepare),
                    (|| render_mark(Some("render:prepare")))
                        .after(R::Prepare)
                        .before(R::Render),
                    pipelines_and_draw.after(R::Render).before(R::Cleanup),
                ),
            );
    }
}

/// The renderer's drawing (and its pipelines, made just before): how long,
/// and how many pipelines are new (each named in the log, with what sets
/// it apart, for telling which it was).
fn pipelines_and_draw(
    cache: Res<bevy::render::render_resource::PipelineCache>,
    mut made: Local<std::collections::HashSet<usize>>,
) {
    use bevy::render::render_resource::{CachedPipelineState, PipelineDescriptor};
    render_mark(Some("render:pipelines+draw"));
    let mut new = 0;
    for (i, p) in cache.pipelines().enumerate() {
        if !matches!(p.state, CachedPipelineState::Ok(_)) || !made.insert(i) {
            continue;
        }
        new += 1;
        if let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor {
            let defs: Vec<String> = d
                .fragment
                .iter()
                .flat_map(|f| &f.shader_defs)
                .map(|d| format!("{d:?}"))
                .collect();
            let layout: usize = d.vertex.buffers.iter().map(|b| b.attributes.len()).sum();
            info!(
                "pipeline made: {} ({layout} attributes) {}",
                d.label.as_deref().unwrap_or("?"),
                defs.join(" ")
            );
        }
    }
    if new > 0 {
        add("render:pipelines_made", new as f32);
    }
}
