//! Recurrent - an RPG for busy people.
//!
//! Bevy front-end. All rules live in `zrpg_core`; this crate turns them into
//! pixels and turns buttons into commands. It is a library so each platform
//! can wrap it in its own entry point: `main.rs` on desktop and the web,
//! `zrpg_android` on Android.

pub mod ahead;
pub mod arch;
mod archery;
mod atmosphere;
pub mod audio;
mod auto;
mod automap;
pub mod beyond;
pub mod contact;
mod controls;
pub mod depth;
pub mod dream_dressing;
mod dream_pool;
pub mod dream_sky;
mod dreamscape;
mod enemies;
mod equipment;
mod fist_view;
mod flame;
mod glimpse;
mod hud;
mod input;
mod kit_level;
mod level;
pub mod life;
mod lighting;
mod loot;
mod mist;
mod motes;
mod notice;
mod palettes;
mod pause;
mod persist;
mod picker;
#[cfg(test)]
pub(crate) mod piece_rule;
mod platform;
mod prop_sheets;
pub mod prop_view;
pub mod props;
pub mod rig;
mod ruins;
mod screen;
mod script;
pub mod shadows;
mod sheets;
pub mod spans;
mod spells;
mod sprite_normals;
mod steps;
// Generated: the kits' painted arch pictures are retired (the arches are
// built from each place's own walls, `ways.rs`) until the tool drops them.
#[allow(dead_code)]
mod stage_kits;
mod stage_normals;
pub mod synth;
mod textures;
mod thrown;
mod view;
mod ways;
pub mod weapon_view;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use zrpg_core::{Event, Game};

use crate::input::{Action, Actions};
pub use crate::view::ScreenFade;

/// The running game, owned by Bevy as a resource.
#[derive(Resource, Deref, DerefMut)]
pub struct Run(pub Game);

impl Run {
    pub fn new(seed: u64) -> Self {
        info!("starting run with seed {seed}");
        Run(Game::new(seed))
    }
}

/// Every core event, re-broadcast for presentation systems.
#[derive(Message, Clone, Copy, Debug)]
pub struct GameEvent(pub Event);

/// What stops the world: the ability picker, the equipment screen, the
/// full-screen map and the pause.
#[derive(SystemParam)]
pub struct Hold<'w> {
    picker: Res<'w, picker::Picker>,
    sheet: Res<'w, equipment::Sheet>,
    map: Res<'w, automap::MapMode>,
    pause: Res<'w, pause::Pause>,
}

impl Hold<'_> {
    /// While true, the game neither runs nor takes commands (the bot's
    /// included).
    pub fn holds_the_game(&self) -> bool {
        self.picker.holds_the_game()
            || self.sheet.is_open()
            || *self.map == automap::MapMode::Full
            || self.pause.is_paused()
    }

    /// Whether a screen covers the view (so the sword and map step aside).
    pub fn covers_the_view(&self) -> bool {
        self.picker.is_open() || self.sheet.is_open()
    }
}

/// Per-frame order: read input and issue commands, advance the simulation,
/// then let presentation react to what happened.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Frame {
    Command,
    Simulate,
    Present,
}

/// The whole game, ready to `run()`. Resumes the saved run, if any.
pub fn app() -> App {
    build(true)
}

/// The game without saving or resuming, for tools and examples.
pub fn app_unsaved() -> App {
    build(false)
}

/// How a run was started, as far as saving and pausing go.
#[derive(Clone, Copy, Debug, Default)]
struct Start {
    /// By a tool or an example (`app_unsaved`), not as the game.
    tool: bool,
    /// On a seed of the player's choosing (`--seed`, `ZRPG_SEED`, `?seed=`).
    seeded: bool,
    /// With scripted input (`ZRPG_SCRIPT`).
    scripted: bool,
    /// With a save folder of its own (`ZRPG_SAVE_DIR`).
    own_folder: bool,
    /// Asked to keep going without focus (`ZRPG_AWAKE=1`, `?awake`).
    asked_awake: bool,
}

impl Start {
    /// Scripted and seeded runs are for testing: they must not resume, nor
    /// overwrite the player's run (unless given a save folder of their own).
    fn saves(self) -> bool {
        !self.tool && (self.own_folder || !(self.seeded || self.scripted))
    }

    /// Tools, scripted runs and runs asked to keep going don't pause when
    /// the window loses focus, which a window manager or a headless browser
    /// may never give them. A player's run pauses, chosen seed or not.
    fn stays_awake(self) -> bool {
        self.tool || self.scripted || self.asked_awake
    }
}

fn build(saves: bool) -> App {
    let chosen_seed = platform::seed_override();
    let start = Start {
        tool: !saves,
        seeded: chosen_seed.is_some(),
        scripted: std::env::var_os("ZRPG_SCRIPT").is_some(),
        own_folder: std::env::var_os("ZRPG_SAVE_DIR").is_some(),
        asked_awake: platform::stay_awake_requested(),
    };
    let saves = start.saves();
    let resumed = if saves { persist::resume() } else { None };
    let seed = chosen_seed.unwrap_or_else(platform::clock_seed);
    let mut app = App::new();
    match resumed {
        Some(r) => {
            info!(
                "resuming run {} on floor {} at level {}",
                r.game.run_seed, r.game.depth, r.game.player.level
            );
            app.insert_resource(Run(r.game))
                .insert_resource(auto::AutoMode(r.auto || platform::auto_requested()))
                .insert_resource(r.explored);
        }
        None => {
            app.insert_resource(Run::new(seed));
        }
    }
    if saves {
        app.insert_resource(persist::Saving);
    }
    if start.stays_awake() {
        app.insert_resource(pause::StayAwake);
    }
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
    let mut plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: "Recurrent".into(),
                resolution: platform::window_resolution(),
                ..platform::window()
            }),
            ..default()
        })
        .set(ImagePlugin::default_nearest());
    // Measuring as a browser draws: one thread, each pipeline made on the
    // frame that first wants it.
    #[cfg(not(target_arch = "wasm32"))]
    if platform::web_like() {
        plugins = plugins
            .set(bevy::render::RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>();
    }
    app.add_plugins(plugins)
        .insert_resource(ClearColor(Color::BLACK))
        .add_message::<GameEvent>()
        .configure_sets(
            Update,
            (Frame::Command, Frame::Simulate, Frame::Present).chain(),
        )
        .add_plugins((
            screen::ScreenPlugin,
            input::InputPlugin,
            atmosphere::AtmospherePlugin,
            audio::SoundPlugin,
            level::LevelPlugin,
            lighting::LightingPlugin,
            view::ViewPlugin,
            enemies::EnemiesPlugin,
            auto::AutoPlugin,
            hud::HudPlugin,
            picker::PickerPlugin,
            automap::AutomapPlugin,
            loot::LootPlugin,
            persist::PersistPlugin,
            script::ScriptPlugin,
        ))
        .add_plugins((
            spells::SpellsPlugin,
            equipment::EquipmentPlugin,
            motes::MotesPlugin,
            mist::MistPlugin,
            contact::ContactPlugin,
            archery::ArcheryPlugin,
            weapon_view::WeaponViewPlugin,
            controls::ControlsPlugin,
            notice::NoticePlugin,
            pause::PausePlugin,
        ))
        .add_plugins((
            arch::ArchPlugin,
            prop_view::PropViewPlugin,
            props::PropsPlugin,
            ruins::RuinsPlugin,
            shadows::ShadowsPlugin,
            thrown::ThrownPlugin,
            dream_sky::DreamSkyPlugin,
            dream_dressing::DreamDressingPlugin,
            life::LifePlugin,
            spans::SpansPlugin,
            ahead::AheadPlugin,
            beyond::BeyondPlugin,
        ))
        .add_systems(
            Update,
            (
                restart.before(Frame::Command),
                simulate.in_set(Frame::Simulate),
            ),
        );
    app
}

/// Forward core events to Bevy, emptying `buf`.
pub fn publish(buf: &mut Vec<Event>, writer: &mut MessageWriter<GameEvent>) {
    writer.write_batch(buf.drain(..).map(GameEvent));
}

fn simulate(
    time: Res<Time>,
    hold: Hold,
    mut run: ResMut<Run>,
    mut writer: MessageWriter<GameEvent>,
    mut buf: Local<Vec<Event>>,
) {
    // The world holds still while you choose an ability or look at your
    // equipment.
    if hold.holds_the_game() {
        return;
    }
    // Clamp so a long stall (window drag, breakpoint) can't skip a whole fight.
    let dt = time.delta_secs().min(0.1);
    run.tick(dt, &mut buf);
    publish(&mut buf, &mut writer);
}

/// Seconds of death before Attack restarts, so a held button can't skip it.
const DEATH_LINGER: f32 = 0.8;
/// In auto mode the game picks itself up after this long.
const AUTO_RESTART: f32 = 2.5;
/// Seconds a first press of Restart waits for the second that confirms it.
const CONFIRM_SECS: f32 = 2.0;

/// Restart asks before it throws a run away: a first press asks, and a
/// second within `CONFIRM_SECS` confirms.
#[derive(Debug, Default)]
struct Confirm {
    left: f32,
}

impl Confirm {
    fn tick(&mut self, dt: f32) {
        self.left = (self.left - dt).max(0.0);
    }

    /// A press: true when it confirms the one before; otherwise it asks.
    fn press(&mut self) -> bool {
        let confirms = self.left > 0.0;
        self.left = if confirms { 0.0 } else { CONFIRM_SECS };
        confirms
    }
}

/// A new run on a fresh seed: Restart pressed twice (once is enough when
/// dead), Attack once dead, or by itself in auto mode.
#[allow(clippy::too_many_arguments)]
fn restart(
    time: Res<Time>,
    actions: Res<Actions>,
    auto: Res<auto::AutoMode>,
    mut run: ResMut<Run>,
    mut pause: ResMut<pause::Pause>,
    mut notice: ResMut<notice::Notice>,
    mut sheet: ResMut<equipment::Sheet>,
    mut map: ResMut<automap::MapMode>,
    mut dead_for: Local<f32>,
    mut confirm: Local<Confirm>,
) {
    let dt = time.delta_secs();
    *dead_for = if run.player.is_alive() {
        0.0
    } else {
        *dead_for + dt
    };
    confirm.tick(dt);
    let mut fresh = (*dead_for > DEATH_LINGER && actions.just_pressed(Action::Attack))
        || (auto.0 && *dead_for > AUTO_RESTART);
    if actions.just_pressed(Action::Restart) {
        // A run under way is worth a second press; a finished one isn't.
        if !run.player.is_alive() || confirm.press() {
            fresh = true;
        } else {
            let key = Action::Restart.label(actions.by_pad(Action::Restart));
            notice.show(
                format!("Press {key} again to start a new run"),
                CONFIRM_SECS,
            );
        }
    }
    if fresh {
        *run = Run::new(zrpg_core::rng::mix64(run.run_seed ^ platform::clock_seed()));
        *confirm = Confirm::default();
        *pause = pause::Pause::default();
        notice.clear();
        // The last run's screens go with it: left open, they would hold the
        // new one still.
        sheet.close();
        if *map == automap::MapMode::Full {
            *map = automap::MapMode::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing;
    use super::*;

    #[test]
    fn a_seeded_run_saves_nothing_but_pauses_like_any_other() {
        let player = Start::default();
        assert!(player.saves() && !player.stays_awake());
        // A seed of the player's choosing keeps their saved run safe, but
        // losing the window still pauses it.
        let seeded = Start {
            seeded: true,
            ..player
        };
        assert!(!seeded.saves() && !seeded.stays_awake());
        // Tools, scripts and runs asked to keep going don't pause.
        for awake in [
            Start {
                tool: true,
                ..player
            },
            Start {
                scripted: true,
                ..seeded
            },
            Start {
                asked_awake: true,
                ..seeded
            },
        ] {
            assert!(awake.stays_awake(), "{awake:?}");
        }
        // A save folder of its own lets a seeded run save.
        let own = Start {
            own_folder: true,
            ..seeded
        };
        assert!(own.saves() && !own.stays_awake());
    }

    #[test]
    fn restart_needs_a_second_press_within_two_seconds() {
        let mut c = Confirm::default();
        assert!(!c.press(), "the first press only asks");
        c.tick(1.9);
        assert!(c.press(), "a second in time confirms");
        assert!(!c.press(), "and the next asks afresh");
        c.tick(CONFIRM_SECS + 0.01);
        assert!(!c.press(), "too late: asks again");
    }

    #[test]
    fn a_new_run_does_not_open_on_the_last_ones_screens() {
        for screen in [Action::Gear, Action::Map] {
            let mut app = testing::app(Game::new(5));
            if screen == Action::Gear {
                testing::press(&mut app, &[Action::Gear]);
                assert!(app.world().resource::<equipment::Sheet>().is_open());
            } else {
                *app.world_mut().resource_mut::<automap::MapMode>() = automap::MapMode::Full;
            }
            let seed = app.world().resource::<Run>().run_seed;
            testing::press(&mut app, &[Action::Restart]);
            testing::run_for(&mut app, &[], 0.5);
            testing::press(&mut app, &[Action::Restart]);
            assert_ne!(app.world().resource::<Run>().run_seed, seed, "new run");
            assert!(!app.world().resource::<equipment::Sheet>().is_open());
            assert_ne!(
                *app.world().resource::<automap::MapMode>(),
                automap::MapMode::Full
            );
        }
    }

    #[test]
    fn one_press_of_restart_keeps_the_run_and_says_how_to_confirm() {
        let mut app = testing::app(Game::new(5));
        let seed = app.world().resource::<Run>().run_seed;
        testing::press(&mut app, &[Action::Restart]);
        assert_eq!(app.world().resource::<Run>().run_seed, seed, "kept");
        let notice = app.world().resource::<notice::Notice>();
        assert_eq!(
            notice.line().map(|(text, _)| text),
            Some("Press R again to start a new run")
        );
        // Released, then pressed again a second later: a new run.
        testing::run_for(&mut app, &[], 1.0);
        testing::press(&mut app, &[Action::Restart]);
        assert_ne!(app.world().resource::<Run>().run_seed, seed, "new run");
        // Once dead, one press is enough.
        let mut app = testing::app(Game::new(5));
        app.world_mut().resource_mut::<Run>().player.hp = 0;
        testing::press(&mut app, &[Action::Restart]);
        assert_ne!(app.world().resource::<Run>().run_seed, seed);
    }
}

/// The game's input, command and simulation systems in their real order,
/// headless (no window, rendering or sound; time advanced by hand), for
/// tests that drive the game the way a player or the bot does.
#[cfg(test)]
pub(crate) mod testing {
    use std::time::Duration;

    use bevy::window::{AppLifecycle, WindowFocused, WindowOccluded};

    use super::*;

    /// One frame, in seconds.
    pub const DT: f32 = 1.0 / 60.0;

    /// Every game event published so far.
    #[derive(Resource, Default)]
    pub struct Seen(pub Vec<Event>);

    fn collect(mut events: MessageReader<GameEvent>, mut seen: ResMut<Seen>) {
        seen.0.extend(events.read().map(|e| e.0));
    }

    pub fn app(game: Game) -> App {
        let mut app = App::new();
        app.insert_resource(Run(game))
            .insert_resource(auto::AutoMode(false))
            .init_resource::<Time>()
            .init_resource::<Actions>()
            .init_resource::<auto::Bot>()
            .init_resource::<picker::Picker>()
            .init_resource::<equipment::Sheet>()
            .init_resource::<automap::MapMode>()
            .init_resource::<pause::Pause>()
            .init_resource::<Time<pause::Played>>()
            .init_resource::<notice::Notice>()
            .init_resource::<Seen>()
            .add_message::<GameEvent>()
            .add_message::<arch::CrossingBegan>()
            .add_message::<WindowFocused>()
            .add_message::<WindowOccluded>()
            .add_message::<AppLifecycle>()
            .add_systems(PreUpdate, (pause::watch, pause::play_on).chain())
            .add_systems(
                Update,
                (
                    restart,
                    auto::toggle,
                    picker::drive,
                    equipment::drive,
                    auto::think,
                    spells::cast,
                    archery::shoot,
                    loot::use_items,
                    view::drive_player,
                    simulate,
                    view::react_to_events,
                    collect,
                )
                    .chain(),
            );
        view::spawn_test_camera(app.world_mut());
        app
    }

    /// A corridor along y = 1 from x = 1 to `len`, the way on at its far
    /// end (its arch on the east), the player at x = 2 facing east down it,
    /// nobody else about.
    pub fn corridor(len: i32) -> Game {
        use zrpg_core::{Facing, GridPos, Map, Tile};
        let mut g = Game::new(0);
        let mut map = Map::filled(len + 2, 3, Tile::Wall);
        for x in 1..=len {
            map.set(GridPos::new(x, 1), Tile::Floor);
        }
        map.set(GridPos::new(len, 1), Tile::StairsDown);
        g.floor.map = map;
        g.floor.stairs = GridPos::new(len, 1);
        g.floor.stairs_dir = Facing::East;
        g.player.pos = GridPos::new(2, 1);
        g.player.facing = Facing::East;
        g.enemies.clear();
        g.drops.clear();
        g
    }

    /// One frame with exactly `held` held down (fresh ones count as pressed).
    pub fn frame(app: &mut App, held: &[Action]) {
        frame_of(app, held, DT);
    }

    /// One frame of `dt` seconds with exactly `held` held down.
    pub fn frame_of(app: &mut App, held: &[Action], dt: f32) {
        app.world_mut().resource_mut::<Actions>().hold(held);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(dt));
        app.update();
    }

    /// Frames for `seconds` with `held` held down.
    pub fn run_for(app: &mut App, held: &[Action], seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            frame(app, held);
        }
    }

    /// A tap: pressed for one frame, then let go.
    pub fn press(app: &mut App, keys: &[Action]) {
        frame(app, keys);
        frame(app, &[]);
    }
}
