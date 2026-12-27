//! Pause. Esc pauses and resumes (on a pad, Start held). Losing the window pauses too: its focus
//! on desktop, the tab going out of sight on the web, the app put away on
//! Android. Auto mode pauses like
//! everything else. While paused the world holds (see `Hold`), and so does
//! what is seen of it (creatures, sparks, lightning: see [`Played`]); only
//! the place itself lives on, its flames, mist and dust. A veil dims the
//! view and a notice says how to resume (Esc or Attack; on a pad, Start
//! or Attack). Attack is the way back on a phone, which pauses whenever you
//! look at something else and whose thumbs have no Esc.
//!
//! Esc first closes the equipment screen or the full map. A pause never
//! starts over the ability picker or the death screen, and one asked for on
//! the way through an arch starts in the next area. Losing the window while
//! a screen already holds the world changes nothing, nor does it in tools,
//! scripted runs or runs asked to keep going (see [`StayAwake`]). A
//! player's run on a seed of their choosing pauses like any other.

use bevy::prelude::*;
use bevy::window::{AppLifecycle, WindowFocused, WindowOccluded};

use crate::automap::MapMode;
use crate::equipment::Sheet;
use crate::input::{Action, Actions};
use crate::notice::Notice;
use crate::picker::Picker;
use crate::view::PlayerCamera;
use crate::{Frame, Run};

/// How much the veil darkens the view.
const VEIL: Color = Color::srgba(0.0, 0.0, 0.0, 0.45);

pub struct PausePlugin;

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pause>()
            .init_resource::<Time<Played>>()
            .add_systems(PostStartup, spawn)
            .add_systems(
                PreUpdate,
                (watch, play_on).chain().after(crate::input::read_devices),
            )
            .add_systems(Update, veil.in_set(Frame::Present));
    }
}

#[derive(Resource, Default, Debug)]
pub struct Pause {
    paused: bool,
    /// Asked for while it couldn't start yet (going through an arch).
    wanted: bool,
}

/// The clock of what goes on in the world, `Time<Played>`: it stands still
/// in a pause, and a spark or a creature that goes by it stands still with
/// it and carries on from there. (What burns or drifts by itself goes by
/// plain `Time`.)
#[derive(Clone, Copy, Debug, Default)]
pub struct Played;

pub(crate) fn play_on(time: Res<Time>, pause: Res<Pause>, mut played: ResMut<Time<Played>>) {
    let passed = if pause.is_paused() {
        std::time::Duration::ZERO
    } else {
        time.delta()
    };
    played.advance_by(passed);
}

/// Losing the window doesn't pause: tools, scripted runs and runs started
/// with `ZRPG_AWAKE=1` or `?awake` (screenshots, checks) keep going whatever
/// a window manager or a headless browser does with focus. Esc still pauses
/// them.
#[derive(Resource)]
pub struct StayAwake;

/// What else is going on, as far as pausing goes.
#[derive(Clone, Copy, Debug, Default)]
struct Scene {
    picker: bool,
    sheet: bool,
    full_map: bool,
    dead: bool,
    /// Going through an arch.
    crossing: bool,
}

impl Scene {
    /// A screen that already holds the world is open.
    fn held(self) -> bool {
        self.picker || self.sheet || self.full_map
    }
}

/// What a press of Esc did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Esc {
    Resumed,
    CloseSheet,
    CloseMap,
    Asked,
    Ignored,
}

impl Pause {
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Esc: resume, close the screen on top, or ask for a pause.
    fn escape(&mut self, scene: Scene) -> Esc {
        if self.paused {
            self.paused = false;
            Esc::Resumed
        } else if scene.sheet {
            Esc::CloseSheet
        } else if scene.full_map {
            Esc::CloseMap
        } else if scene.picker || scene.dead {
            Esc::Ignored
        } else {
            self.wanted = true;
            Esc::Asked
        }
    }

    /// The window went out of focus or out of sight.
    fn away(&mut self, scene: Scene) {
        if !scene.held() && !scene.dead {
            self.wanted = true;
        }
    }

    /// Start a pause that was asked for, once nothing is in its way.
    fn settle(&mut self, scene: Scene) {
        if scene.dead {
            self.wanted = false;
        } else if self.wanted && !scene.crossing && !scene.picker {
            self.wanted = false;
            self.paused = true;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn watch(
    run: Res<Run>,
    picker: Res<Picker>,
    mut sheet: ResMut<Sheet>,
    mut map: ResMut<MapMode>,
    mut actions: ResMut<Actions>,
    mut pause: ResMut<Pause>,
    mut notice: ResMut<Notice>,
    mut focus: MessageReader<WindowFocused>,
    mut sight: MessageReader<WindowOccluded>,
    mut lifecycle: MessageReader<AppLifecycle>,
    awake: Option<Res<StayAwake>>,
    cams: Query<&crate::view::Animator, With<crate::view::PlayerCamera>>,
) {
    let scene = Scene {
        picker: picker.is_open(),
        sheet: sheet.is_open(),
        full_map: *map == MapMode::Full,
        dead: !run.player.is_alive(),
        crossing: cams.single().is_ok_and(|a| a.crossing()),
    };
    // Read every message, so none is left over for the next frame.
    let unfocused = focus.read().filter(|f| !f.focused).count() > 0;
    let hidden = sight.read().filter(|o| o.occluded).count() > 0;
    let put_away = (lifecycle.read())
        .filter(|l| matches!(l, AppLifecycle::WillSuspend))
        .count()
        > 0;
    let desktop = cfg!(not(any(target_arch = "wasm32", target_os = "android")));
    let web = cfg!(target_arch = "wasm32");
    if awake.is_none() && ((unfocused && desktop) || (hidden && (desktop || web)) || put_away) {
        pause.away(scene);
    }

    let was_paused = pause.paused;
    // On a pad, a tap of Start resumes too: no need to hold it.
    let start = actions.just_pressed(Action::Gear) && actions.by_pad(Action::Gear);
    // Nor has a phone's page: there, and anywhere, Attack resumes too.
    let resume = was_paused && (start || actions.just_pressed(Action::Attack));
    if actions.just_pressed(Action::Pause) || resume {
        match pause.escape(scene) {
            Esc::CloseSheet => sheet.close(),
            Esc::CloseMap => *map = MapMode::Hidden,
            Esc::Resumed | Esc::Asked | Esc::Ignored => {}
        }
    }
    pause.settle(scene);

    if pause.paused || was_paused {
        // Presses are for the pause, not the game (the one that resumes
        // included); only sound and a new run still answer.
        actions.swallow_except(&[Action::Mute, Action::Restart]);
    }
    if pause.paused {
        let key = if actions.pad_in_use() {
            Action::Gear.label(true)
        } else {
            Action::Pause.label(false)
        };
        notice.stand(Some(&format!("PAUSED - {key} or ATTACK to resume")));
    } else {
        notice.stand(None);
    }
}

#[derive(Component)]
struct Veil;

fn spawn(mut commands: Commands, cams: Query<Entity, With<PlayerCamera>>) {
    let Ok(cam) = cams.single() else {
        return;
    };
    commands.spawn((
        Veil,
        UiTargetCamera(cam),
        // Over the world and the HUD, under the notice that explains it.
        GlobalZIndex(11),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(VEIL),
        Visibility::Hidden,
    ));
}

fn veil(pause: Res<Pause>, mut veils: Query<&mut Visibility, With<Veil>>) {
    let want = if pause.paused {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut veils {
        if *v != want {
            *v = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAY: Scene = Scene {
        picker: false,
        sheet: false,
        full_map: false,
        dead: false,
        crossing: false,
    };

    #[test]
    fn esc_pauses_and_resumes() {
        let mut p = Pause::default();
        assert_eq!(p.escape(PLAY), Esc::Asked);
        p.settle(PLAY);
        assert!(p.is_paused());
        assert_eq!(p.escape(PLAY), Esc::Resumed);
        p.settle(PLAY);
        assert!(!p.is_paused());
    }

    #[test]
    fn esc_closes_screens_first_and_leaves_the_picker_and_death_alone() {
        let mut p = Pause::default();
        let sheet = Scene {
            sheet: true,
            ..PLAY
        };
        assert_eq!(p.escape(sheet), Esc::CloseSheet);
        let map = Scene {
            full_map: true,
            ..PLAY
        };
        assert_eq!(p.escape(map), Esc::CloseMap);
        let picker = Scene {
            picker: true,
            ..PLAY
        };
        assert_eq!(p.escape(picker), Esc::Ignored);
        let dead = Scene { dead: true, ..PLAY };
        assert_eq!(p.escape(dead), Esc::Ignored);
        p.settle(PLAY);
        assert!(!p.is_paused(), "none of those paused");
    }

    #[test]
    fn a_pause_on_the_way_through_an_arch_waits_for_the_next_area() {
        let mut p = Pause::default();
        let arch = Scene {
            crossing: true,
            ..PLAY
        };
        assert_eq!(p.escape(arch), Esc::Asked);
        p.settle(arch);
        assert!(!p.is_paused(), "not mid-crossing");
        p.settle(PLAY);
        assert!(p.is_paused(), "on arrival");
    }

    #[test]
    fn losing_the_window_pauses_unless_a_screen_holds_the_world() {
        let mut p = Pause::default();
        p.away(Scene {
            sheet: true,
            ..PLAY
        });
        p.away(Scene {
            full_map: true,
            ..PLAY
        });
        p.away(Scene {
            picker: true,
            ..PLAY
        });
        p.away(Scene { dead: true, ..PLAY });
        p.settle(PLAY);
        assert!(!p.is_paused());
        p.away(PLAY);
        p.settle(PLAY);
        assert!(p.is_paused());
    }

    use zrpg_core::{Enemy, EnemyState, GridPos};

    use crate::auto::AutoMode;
    use crate::testing;

    /// The corridor with a zombie coming, the bot playing.
    fn hunted() -> App {
        let mut g = testing::corridor(10);
        let mut zombie = Enemy::new(1, GridPos::new(7, 1));
        zombie.state = EnemyState::Chasing;
        g.enemies = vec![zombie];
        let mut app = testing::app(g);
        app.insert_resource(AutoMode(true));
        app
    }

    /// Where the player and the zombie (if it still stands) are, and the
    /// player's Chi, which only moves with time.
    fn positions(app: &App) -> (GridPos, Option<GridPos>, u32) {
        let run = app.world().resource::<Run>();
        let chi = (run.player.energy * 1000.0) as u32;
        (run.player.pos, run.enemies.first().map(|e| e.pos), chi)
    }

    fn paused(app: &App) -> bool {
        app.world().resource::<Pause>().is_paused()
    }

    #[test]
    fn what_is_played_stands_still_in_a_pause_and_goes_on_after() {
        let mut app = hunted();
        let clocks = |app: &App| {
            let played = app.world().resource::<Time<Played>>();
            let real = app.world().resource::<Time>();
            (played.elapsed_secs(), real.elapsed_secs())
        };
        testing::run_for(&mut app, &[], 1.0);
        let (played, real) = clocks(&app);
        assert_eq!(played, real);
        // From the very frame that pauses to the one that resumes.
        testing::frame(&mut app, &[Action::Pause]);
        testing::run_for(&mut app, &[], 1.0);
        assert!(paused(&app));
        let (then, flames) = clocks(&app);
        assert_eq!(then, played);
        assert!(flames > real + 0.9, "the flames burn on");
        assert_eq!(app.world().resource::<Time<Played>>().delta_secs(), 0.0);
        testing::press(&mut app, &[Action::Pause]);
        testing::run_for(&mut app, &[], 1.0);
        let (now, _) = clocks(&app);
        assert!((now - then - 1.0).abs() < 0.1, "{then} {now}");
    }

    #[test]
    fn a_pause_holds_the_world_and_the_bot_until_esc() {
        let mut app = hunted();
        testing::press(&mut app, &[Action::Pause]);
        assert!(paused(&app));
        let notice = app.world().resource::<Notice>();
        assert_eq!(
            notice.line().map(|(text, _)| text),
            Some("PAUSED - ESC or ATTACK to resume")
        );
        let held = positions(&app);
        testing::run_for(&mut app, &[], 3.0);
        assert_eq!(positions(&app), held, "nobody moved");
        // Keys pressed while paused neither walk nor take over.
        testing::press(&mut app, &[Action::Forward]);
        assert!(app.world().resource::<AutoMode>().0, "still the bot's game");
        assert_eq!(positions(&app), held);
        testing::press(&mut app, &[Action::Pause]);
        assert!(!paused(&app));
        testing::run_for(&mut app, &[], 1.0);
        assert_ne!(positions(&app), held, "and on it goes");
    }

    /// A phone's page has thumbs for Attack and the like, and none for Esc:
    /// looked away from, the game could never be taken up again.
    #[test]
    fn attack_resumes_a_pause_and_strikes_nothing() {
        let mut app = hunted();
        app.insert_resource(AutoMode(false));
        app.world_mut().write_message(WindowOccluded {
            window: Entity::PLACEHOLDER,
            occluded: true,
        });
        testing::frame(&mut app, &[]);
        assert!(paused(&app));
        testing::press(&mut app, &[Action::Attack]);
        assert!(!paused(&app));
        let swings = |app: &App| {
            let seen = &app.world().resource::<testing::Seen>().0;
            (seen.iter())
                .filter(|e| matches!(e, zrpg_core::Event::Swung { .. }))
                .count()
        };
        testing::run_for(&mut app, &[], 0.5);
        assert_eq!(swings(&app), 0, "that press was for the pause");
        testing::press(&mut app, &[Action::Attack]);
        testing::run_for(&mut app, &[], 0.5);
        assert_eq!(swings(&app), 1);
    }

    #[test]
    fn losing_the_window_pauses_the_game() {
        let mut app = hunted();
        app.world_mut().write_message(WindowFocused {
            window: Entity::PLACEHOLDER,
            focused: false,
        });
        testing::frame(&mut app, &[]);
        assert!(paused(&app), "focus lost");
        // Coming back doesn't resume by itself: the player does, when ready.
        app.world_mut().write_message(WindowFocused {
            window: Entity::PLACEHOLDER,
            focused: true,
        });
        testing::run_for(&mut app, &[], 0.5);
        assert!(paused(&app));
        testing::press(&mut app, &[Action::Pause]);
        // A hidden tab (or a covered window) pauses too.
        app.world_mut().write_message(WindowOccluded {
            window: Entity::PLACEHOLDER,
            occluded: true,
        });
        testing::frame(&mut app, &[]);
        assert!(paused(&app), "out of sight");
        testing::press(&mut app, &[Action::Pause]);
        // So does an app put away: a call comes in, another app opens.
        app.world_mut().write_message(AppLifecycle::WillSuspend);
        testing::frame(&mut app, &[]);
        assert!(paused(&app), "put away");
    }

    #[test]
    fn a_scripted_run_keeps_going_without_focus() {
        let mut app = hunted();
        app.insert_resource(StayAwake);
        app.world_mut().write_message(WindowFocused {
            window: Entity::PLACEHOLDER,
            focused: false,
        });
        testing::frame(&mut app, &[]);
        assert!(!paused(&app));
        testing::press(&mut app, &[Action::Pause]);
        assert!(paused(&app), "Esc still pauses");
    }
}
