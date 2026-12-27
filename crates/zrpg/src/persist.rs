//! Save and resume. The run is written every few seconds, on every new
//! floor and level, and whenever the player may be leaving: the window
//! closing or losing focus (desktop), the app going to the background, the
//! tab being hidden (web). The next launch picks it up where it was, auto
//! mode, banked level-ups and the map as explored included. Death deletes
//! it: a new run starts from scratch.
//!
//! Where it lives: a file in the platform's data folder on desktop
//! (`ZRPG_SAVE_DIR` overrides), the page's `localStorage` on the web, and
//! the app's private storage on Android. Scripted runs, runs with a chosen
//! seed and tools never read or write it.

use bevy::prelude::*;
use bevy::window::{
    AppLifecycle, ExitSystems, WindowCloseRequested, WindowFocused, WindowOccluded,
};
use zrpg_core::{Event, Game};

use crate::auto::AutoMode;
use crate::automap::Explored;
use crate::{GameEvent, Run};

/// Seconds between routine saves.
const SAVE_EVERY_SECS: f32 = 5.0;
/// Seconds between refreshes of the copy a hidden web tab writes out.
const KEEP_EVERY_SECS: f32 = 0.25;
/// Our own header byte, ahead of the core's save (which is versioned too).
/// Version 1 held the core's save alone.
const VERSION: u8 = 2;

/// Saving is on (normal play).
#[derive(Resource)]
pub struct Saving;

/// A run read back from storage, whether auto mode was playing it, and how
/// much of its area had been seen.
pub struct Resumed {
    pub game: Game,
    pub auto: bool,
    pub explored: Explored,
}

pub struct PersistPlugin;

impl Plugin for PersistPlugin {
    fn build(&self, app: &mut App) {
        if app.world().contains_resource::<Saving>() {
            snapshot::listen();
        }
        // Last, after the window's exit systems: the frame that closes the
        // window is the app's last, and its `AppExit` is written there.
        app.add_systems(Last, save_now_and_then.after(ExitSystems));
    }
}

/// What a frame asks of the save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Due {
    Nothing,
    Save,
    /// The run ended.
    Delete,
}

/// Whether to save now: `since` seconds after the last save, with `events`
/// this frame, `leaving` if the player may be gone after this frame, and
/// `fresh` if this run took another's place since the last.
fn due(since: f32, leaving: bool, fresh: bool, events: &[Event]) -> Due {
    if fresh {
        // The run it replaced is over, whatever became of it: its save must
        // not come back.
        return Due::Save;
    }
    if events.contains(&Event::PlayerDied) {
        return Due::Delete;
    }
    let milestone = events.iter().any(|e| {
        matches!(
            e,
            Event::Descended { .. } | Event::LeveledUp { .. } | Event::PerkTaken { .. }
        )
    });
    if leaving || milestone || since >= SAVE_EVERY_SECS {
        Due::Save
    } else {
        Due::Nothing
    }
}

/// The saved run, if there is a valid one.
pub fn resume() -> Option<Resumed> {
    decode(&store::read()?)
}

fn decode(bytes: &[u8]) -> Option<Resumed> {
    let (&[version, auto], rest) = bytes.split_first_chunk()?;
    let (game, explored) = match version {
        1 => (rest, &[][..]),
        VERSION => {
            let (len, rest) = rest.split_first_chunk()?;
            rest.split_at_checked(u32::from_le_bytes(*len) as usize)?
        }
        _ => return None,
    };
    let mut game = Game::load(game)?;
    let explored = Explored::read(explored, &game);
    // Its residents hold still until the area is in view, as after a
    // crossing (a run is most often saved as it arrives somewhere).
    game.hold_still();
    game.player.is_alive().then_some(Resumed {
        game,
        auto: auto != 0,
        explored,
    })
}

/// The run as written: our header, the core's save (its length first) and,
/// last, where no damage to it costs the run, what has been explored.
fn encode(game: &Game, auto: bool, explored: Option<&Explored>) -> Vec<u8> {
    let save = game.save();
    let mut bytes = vec![VERSION, auto as u8];
    bytes.extend((save.len() as u32).to_le_bytes());
    bytes.extend(save);
    bytes.extend(explored.map(|e| e.write(game)).unwrap_or_default());
    bytes
}

/// Messages that say the player may be leaving.
#[derive(bevy::ecs::system::SystemParam)]
struct Leaving<'w, 's> {
    lifecycle: MessageReader<'w, 's, AppLifecycle>,
    exit: MessageReader<'w, 's, AppExit>,
    close: MessageReader<'w, 's, WindowCloseRequested>,
    focus: MessageReader<'w, 's, WindowFocused>,
    sight: MessageReader<'w, 's, WindowOccluded>,
}

impl Leaving<'_, '_> {
    /// Read them all: is the player perhaps going?
    fn now(&mut self) -> bool {
        // Going to the background may be the last chance on a phone.
        let suspended = self
            .lifecycle
            .read()
            .filter(|l| matches!(l, AppLifecycle::WillSuspend | AppLifecycle::Suspended))
            .count();
        // Closing: asked for this frame, done (the app's last) the next.
        let closing = self.exit.read().count() + self.close.read().count();
        let unfocused = self.focus.read().filter(|f| !f.focused).count();
        let hidden = self.sight.read().filter(|o| o.occluded).count();
        suspended + closing + unfocused + hidden > 0
    }
}

#[allow(clippy::too_many_arguments)]
fn save_now_and_then(
    saving: Option<Res<Saving>>,
    time: Res<Time>,
    run: Res<Run>,
    auto: Res<AutoMode>,
    explored: Option<Res<Explored>>,
    mut events: MessageReader<GameEvent>,
    mut leaving: Leaving,
    mut since: Local<f32>,
    mut kept: Local<f32>,
    mut playing: Local<Option<u64>>,
) {
    let leaving = leaving.now();
    let fresh = (playing.replace(run.run_seed)).is_some_and(|last| last != run.run_seed);
    if saving.is_none() {
        events.clear();
        return;
    }
    let written = || encode(&run, auto.0, explored.as_deref());
    let dt = time.delta_secs();
    *since += dt;
    *kept += dt;
    let events: Vec<Event> = events.read().map(|e| e.0).collect();
    match due(*since, leaving, fresh, &events) {
        Due::Delete => {
            store::delete();
            snapshot::forget();
            *since = 0.0;
        }
        Due::Save if run.player.is_alive() => {
            *since = 0.0;
            store::write(&written());
        }
        Due::Save | Due::Nothing => {}
    }
    // Ready for a web tab hidden before the next save.
    if *kept >= KEEP_EVERY_SECS && run.player.is_alive() {
        *kept = 0.0;
        snapshot::keep(written);
    }
}

/// On the web, a copy of the run as it stands, written out the moment the
/// tab is hidden: a hidden tab runs no more frames, so no system would see
/// it go until it came back (or was closed). Elsewhere the window's own
/// messages arrive in time, and this does nothing.
#[cfg(target_arch = "wasm32")]
mod snapshot {
    use std::cell::RefCell;

    use js_sys::wasm_bindgen::JsCast;
    use js_sys::wasm_bindgen::closure::Closure;

    thread_local! {
        static LATEST: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    }

    /// Write the copy whenever the page is hidden (`visibilitychange`).
    pub(super) fn listen() {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let on_change = Closure::<dyn FnMut()>::new(|| {
            let hidden = web_sys::window()
                .and_then(|w| w.document())
                .is_some_and(|d| d.hidden());
            if hidden {
                LATEST.with(|latest| {
                    if let Some(bytes) = latest.borrow().as_deref() {
                        super::store::write(bytes);
                    }
                });
            }
        });
        let _ = document.add_event_listener_with_callback(
            "visibilitychange",
            on_change.as_ref().unchecked_ref(),
        );
        on_change.forget();
    }

    pub(super) fn keep(run: impl FnOnce() -> Vec<u8>) {
        let bytes = run();
        LATEST.with(|latest| *latest.borrow_mut() = Some(bytes));
    }

    /// The run ended: nothing to write.
    pub(super) fn forget() {
        LATEST.with(|latest| *latest.borrow_mut() = None);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod snapshot {
    pub(super) fn listen() {}
    pub(super) fn keep(_run: impl FnOnce() -> Vec<u8>) {}
    pub(super) fn forget() {}
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod store {
    use std::path::PathBuf;

    fn dir() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("ZRPG_SAVE_DIR") {
            return Some(dir.into());
        }
        let home = |rest: &str| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(rest));
        if cfg!(target_os = "windows") {
            std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("zrpg"))
        } else if cfg!(target_os = "macos") {
            home("Library/Application Support/zrpg")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(|d| PathBuf::from(d).join("zrpg"))
                .or_else(|| home(".local/share/zrpg"))
        }
    }

    pub(super) fn path() -> Option<PathBuf> {
        dir().map(|d| d.join("run.sav"))
    }

    pub(super) fn read() -> Option<Vec<u8>> {
        std::fs::read(path()?).ok()
    }

    pub(super) fn write(bytes: &[u8]) {
        let Some(path) = path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Write aside, then swap in, so a crash never leaves half a save.
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    pub(super) fn delete() {
        if let Some(path) = path() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(target_os = "android")]
mod store {
    use std::path::PathBuf;

    fn path() -> Option<PathBuf> {
        let app = bevy::android::ANDROID_APP.get()?;
        Some(app.internal_data_path()?.join("run.sav"))
    }

    pub(super) fn read() -> Option<Vec<u8>> {
        std::fs::read(path()?).ok()
    }

    pub(super) fn write(bytes: &[u8]) {
        let Some(path) = path() else { return };
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    pub(super) fn delete() {
        if let Some(path) = path() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod store {
    const KEY: &str = "zrpg.run";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub(super) fn read() -> Option<Vec<u8>> {
        let hex = storage()?.get_item(KEY).ok()??;
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
            .collect()
    }

    pub(super) fn write(bytes: &[u8]) {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        if let Some(s) = storage() {
            let _ = s.set_item(KEY, &hex);
        }
    }

    pub(super) fn delete() {
        if let Some(s) = storage() {
            let _ = s.remove_item(KEY);
        }
    }
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
mod tests {
    use super::*;

    #[test]
    fn saves_come_when_the_player_may_be_leaving() {
        let quiet: [Event; 0] = [];
        assert_eq!(due(1.0, false, false, &quiet), Due::Nothing);
        assert_eq!(
            due(1.0, true, false, &quiet),
            Due::Save,
            "closing, hidden, unfocused"
        );
        assert_eq!(
            due(SAVE_EVERY_SECS, false, false, &quiet),
            Due::Save,
            "routine"
        );
        let down = [Event::Descended { depth: 2 }];
        assert_eq!(due(0.1, false, false, &down), Due::Save, "a new floor");
        // Death wins over everything: the run is gone.
        let died = [Event::Descended { depth: 2 }, Event::PlayerDied];
        assert_eq!(due(9.0, true, false, &died), Due::Delete);
        // Unless a new one has begun already, which takes its place.
        assert_eq!(due(0.1, false, true, &died), Due::Save);
    }

    /// The tests that point `ZRPG_SAVE_DIR` at a folder of their own take
    /// turns.
    static SAVE_DIR: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A way for the player to leave, as the app hears of it.
    type Leave = (&'static str, fn(&mut World));

    /// Each kind of leaving, as a headless app sees it, saves the run; and
    /// the run comes back from the save.
    #[test]
    fn every_way_of_leaving_saves_a_run_that_resumes() {
        let _turn = SAVE_DIR.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("zrpg-leave-test-{}", std::process::id()));
        // SAFETY: only the tests holding `SAVE_DIR` touch the variable.
        unsafe { std::env::set_var("ZRPG_SAVE_DIR", &dir) };
        let leave: [Leave; 5] = [
            ("exit", |w| {
                w.write_message(AppExit::Success);
            }),
            ("close", |w| {
                w.write_message(WindowCloseRequested {
                    window: Entity::PLACEHOLDER,
                });
            }),
            ("focus", |w| {
                w.write_message(WindowFocused {
                    window: Entity::PLACEHOLDER,
                    focused: false,
                });
            }),
            ("hidden", |w| {
                w.write_message(WindowOccluded {
                    window: Entity::PLACEHOLDER,
                    occluded: true,
                });
            }),
            ("suspend", |w| {
                w.write_message(AppLifecycle::WillSuspend);
            }),
        ];
        for (name, how) in leave {
            store::delete();
            let mut game = Game::new(31);
            game.player.hp -= 4;
            game.player.gold = 12;
            let mut app = App::new();
            app.insert_resource(Run(game.clone()))
                .insert_resource(AutoMode(true))
                .insert_resource(Saving)
                .init_resource::<Time>()
                .add_message::<GameEvent>()
                .add_message::<AppLifecycle>()
                .add_message::<WindowCloseRequested>()
                .add_message::<WindowFocused>()
                .add_message::<WindowOccluded>()
                .add_plugins(PersistPlugin);
            app.update();
            assert!(store::read().is_none(), "{name}: nothing saved yet");
            how(app.world_mut());
            app.update();
            let back = resume().unwrap_or_else(|| panic!("{name}: saved and resumes"));
            assert!(back.auto, "{name}");
            assert_eq!(back.game.player, game.player, "{name}");
            assert_eq!(back.game.run_seed, 31, "{name}");
        }
        store::delete();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_run_replaces_the_saved_one_at_once() {
        let _turn = SAVE_DIR.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("zrpg-fresh-test-{}", std::process::id()));
        // SAFETY: only the tests holding `SAVE_DIR` touch the variable.
        unsafe { std::env::set_var("ZRPG_SAVE_DIR", &dir) };
        let old = Game::new(31);
        store::write(&encode(&old, false, None));
        let mut app = App::new();
        app.insert_resource(Run(old))
            .insert_resource(AutoMode(false))
            .insert_resource(Saving)
            .init_resource::<Time>()
            .add_message::<GameEvent>()
            .add_message::<AppLifecycle>()
            .add_message::<WindowCloseRequested>()
            .add_message::<WindowFocused>()
            .add_message::<WindowOccluded>()
            .add_plugins(PersistPlugin);
        app.update();
        // Restart: closed (or crashed) a moment later, it is the new run
        // that comes back.
        app.insert_resource(Run(Game::new(32)));
        app.update();
        assert_eq!(resume().expect("resumes").game.run_seed, 32);
        store::delete();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_run_survives_the_trip_through_storage() {
        let _turn = SAVE_DIR.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("zrpg-save-test-{}", std::process::id()));
        // SAFETY: only the tests holding `SAVE_DIR` touch the variable.
        unsafe { std::env::set_var("ZRPG_SAVE_DIR", &dir) };
        let mut game = Game::new(77);
        game.player.hp -= 3;
        store::write(&encode(&game, true, None));
        let back = resume().expect("resumes");
        assert!(back.auto);
        assert_eq!(back.game.player, game.player);
        assert_eq!(back.game.run_seed, 77);
        // A dead run is not resumed; a deleted one is gone.
        game.player.hp = 0;
        store::write(&encode(&game, false, None));
        assert!(resume().is_none());
        store::delete();
        assert!(store::read().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A run with some of its first area explored, saved by the game itself.
    #[test]
    fn a_resumed_run_remembers_what_was_explored() {
        let _turn = SAVE_DIR.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("zrpg-seen-test-{}", std::process::id()));
        // SAFETY: only the tests holding `SAVE_DIR` touch the variable.
        unsafe { std::env::set_var("ZRPG_SAVE_DIR", &dir) };
        store::delete();
        let game = Game::new(77);
        let seen: Vec<bool> = (0..game.floor.map.positions().count())
            .map(|i| i % 3 == 0)
            .collect();
        let mut app = App::new();
        app.insert_resource(Run(game.clone()))
            .insert_resource(AutoMode(false))
            .insert_resource(Explored::of(&game, seen.clone()))
            .insert_resource(Saving)
            .init_resource::<Time>()
            .add_message::<GameEvent>()
            .add_message::<AppLifecycle>()
            .add_message::<WindowCloseRequested>()
            .add_message::<WindowFocused>()
            .add_message::<WindowOccluded>()
            .add_plugins(PersistPlugin);
        app.world_mut().write_message(AppExit::Success);
        app.update();
        let back = resume().expect("resumes");
        assert_eq!(back.explored.seen_in(&back.game), Some(&seen[..]));
        assert_eq!(back.game.save(), {
            let mut held = game.clone();
            held.hold_still();
            held.save()
        });
        store::delete();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn older_saves_and_a_damaged_map_still_resume() {
        let mut game = Game::new(77);
        game.player.gold = 12;
        let same = |bytes: &[u8]| {
            let back = decode(bytes).expect("resumes");
            assert!(back.auto);
            assert_eq!(back.game.player, game.player);
            back.explored.seen_in(&back.game).is_some()
        };
        // From before the map was kept: nothing seen.
        let old = [&[1, 1], &game.save()[..]].concat();
        assert!(!same(&old));
        let cells = game.floor.map.positions().count();
        let explored = Explored::of(&game, vec![true; cells]);
        let bytes = encode(&game, true, Some(&explored));
        assert!(same(&bytes));
        // The map cut short or garbled: the run is untouched.
        let run_ends = 2 + 4 + game.save().len();
        for len in run_ends..bytes.len() {
            assert!(!same(&bytes[..len]), "{len}");
        }
        let mut bad = bytes.clone();
        bad[run_ends] ^= 1;
        assert!(!same(&bad));
        // The run itself cut short, or from a newer game: no run.
        for len in 0..run_ends {
            assert!(decode(&bytes[..len]).is_none(), "{len}");
        }
        bad[0] = VERSION + 1;
        assert!(decode(&bad).is_none());
    }
}
