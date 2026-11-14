//! The same views across every place, for comparing looks:
//! `cargo run -p zrpg --example lookbook -- --shots DIR`. It visits the
//! ruins, the first floor of each of the six stages, the sanctum and a few
//! patchwork dreams; on each it stands at the start looking down the longest
//! open line, then in its most open spot. Then come each stage's stairs, seen
//! from the cell before them, and a lava vent in the ember deep, seen from
//! two cells off. Residents are cleared, so nothing moves but the air and
//! the light. With `--shots DIR`, one picture per view is saved there
//! as `NN-name.png` and it ends after the last. `--seed N` (default 5) picks
//! the run: which floors the stages generate and how they are dressed, so the
//! same seed always gives the same pictures. New views go at the end, which
//! keeps every earlier picture's number. `--only a,b` visits just the views
//! whose names contain one of those (each keeps its number), and `--stock`
//! fills the HUD (potions, gold, half a level, some Health and Chi spent) to
//! look at it. `--steady` takes a sixtieth of a second a frame, whatever
//! the frame takes to draw, so two runs (or two builds) give the same
//! pictures. `ZRPG_WINDOW=WxH` sets the window's size.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use zrpg::rig::{self, Kind};
use zrpg::{Frame, Run};
use zrpg_core::dungeon::{GenParams, Slot, slot};
use zrpg_core::{Facing, Floor, GridPos, Map, Theme};

/// Seconds per view, and when in it to take the picture (after the fade in).
const STAY: f32 = 3.0;
const SHOT_AT: f32 = 2.4;
/// The patchwork dreams to visit (0 is the sanctum).
const DREAMS: [u8; 4] = [1, 4, 8, 11];

struct View {
    name: String,
    floor: Floor,
    at: GridPos,
    facing: Facing,
}

#[derive(Resource)]
struct Book {
    /// The views to visit, each with its number among all the views.
    views: Vec<(usize, View)>,
    next: usize,
    clock: Option<f32>,
    shots: Option<String>,
    stock: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let shots = args
        .iter()
        .position(|a| a == "--shots")
        .and_then(|i| args.get(i + 1).cloned());
    let seed = args
        .iter()
        .position(|a| a == "--seed")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let only: Option<Vec<String>> = args
        .iter()
        .position(|a| a == "--only")
        .and_then(|i| args.get(i + 1))
        .map(|list| list.split(',').map(str::to_owned).collect());
    // The run's own seed (which dresses each floor) comes from --seed or
    // ZRPG_SEED; without either it would follow the clock.
    if std::env::var("ZRPG_SEED").is_err() {
        // Safety: nothing else is running yet.
        unsafe { std::env::set_var("ZRPG_SEED", seed.to_string()) };
    }
    let mut app = zrpg::app_unsaved();
    if args.iter().any(|a| a == "--steady") {
        // Every frame a sixtieth of a second, however long it takes to draw:
        // the flicker and the breathing lights are then where they were in
        // the last run at each picture, so two builds can be compared.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ));
    }
    let chosen = views(seed)
        .into_iter()
        .enumerate()
        .filter(|(_, v)| {
            only.as_ref()
                .is_none_or(|names| names.iter().any(|n| v.name.contains(n.as_str())))
        })
        .collect();
    app.insert_resource(Book {
        views: chosen,
        next: 0,
        clock: None,
        shots,
        stock: args.iter().any(|a| a == "--stock"),
    })
    .add_systems(Update, show.in_set(Frame::Command));
    app.run();
}

/// How far you can walk from `p` facing `f`.
fn reach(map: &Map, p: GridPos, f: Facing) -> i32 {
    let (mut at, mut n) = (p, 0);
    while n < 30 && map.can_step(at, f) {
        at = at + f;
        n += 1;
    }
    n
}

fn longest(map: &Map, p: GridPos) -> Facing {
    Facing::ALL
        .into_iter()
        .max_by_key(|&f| reach(map, p, f))
        .unwrap_or(Facing::North)
}

/// The walkable cell with the most walkable cells around it.
fn most_open(map: &Map) -> GridPos {
    let open = |p: GridPos| {
        let mut n = 0;
        for dy in -2..=2 {
            for dx in -2..=2 {
                n += i32::from(map.is_walkable(GridPos::new(p.x + dx, p.y + dy)));
            }
        }
        n
    };
    map.positions()
        .filter(|&p| map.is_walkable(p))
        .max_by_key(|&p| (open(p), -(p.x + p.y)))
        .unwrap_or(GridPos::new(1, 1))
}

/// The floor number a view is shown as: each view is a fresh floor to the
/// game, so it rebuilds the level (and dresses and lights it by this).
fn depth_of(view: usize) -> u32 {
    1000 + view as u32
}

/// Facing the first lava vent of `floor`'s light rig (as the game will
/// plan it when the floor is shown as view `view`), from two cells off, or
/// one where two will not do.
fn facing_a_vent(name: &str, seed: u64, view: usize, floor: &Floor) -> Option<View> {
    let theme = floor.stage?.theme;
    let plan = rig::plan(floor, rig::floor_seed(seed, depth_of(view)), theme);
    let vent = plan.iter().find(|f| f.kind == Kind::LavaVent)?;
    let map = &floor.map;
    [2, 1].into_iter().find_map(|back| {
        Facing::ALL.into_iter().find_map(|dir| {
            let at = (0..back).fold(vent.cell, |p, _| p + dir.back());
            (map.is_walkable(at) && map.in_sight(at, vent.cell)).then(|| View {
                name: format!("{name}-vent"),
                floor: floor.clone(),
                at,
                facing: dir,
            })
        })
    })
}

/// Both views of a floor: from its start, and from its most open spot.
fn both(name: &str, floor: Floor) -> [View; 2] {
    let open = most_open(&floor.map);
    [
        View {
            name: format!("{name}-start"),
            at: floor.start,
            facing: longest(&floor.map, floor.start),
            floor: floor.clone(),
        },
        View {
            name: format!("{name}-open"),
            at: open,
            facing: longest(&floor.map, open),
            floor,
        },
    ]
}

fn views(seed: u64) -> Vec<View> {
    let params = GenParams::default();
    let mut out: Vec<View> = Vec::new();
    let mut stairs: Vec<View> = Vec::new();
    let mut ember: Option<(String, Floor)> = None;
    out.extend(both("ruins", zrpg_core::ruins::floor()));
    // The first floor of each stage: generated floors 2, 6, 10, 14, 18, 22.
    for stage in 0..6u32 {
        let want = Slot::Generated(2 + 4 * stage);
        let depth = (2..100)
            .find(|&d| slot(d, &params) == want)
            .expect("every stage has a first floor");
        let floor = Floor::for_depth(seed, depth, &params);
        let theme = floor
            .stage
            .map(|s| format!("{:?}", s.theme))
            .unwrap_or_default();
        let name = format!("stage{}-{}", stage + 1, theme.to_lowercase());
        if floor.stage.is_some_and(|s| s.theme == Theme::EmberDeep) {
            ember = Some((name.clone(), floor.clone()));
        }
        stairs.push(View {
            name: format!("{name}-stairs"),
            at: floor.stairs + floor.stairs_dir.back(),
            facing: floor.stairs_dir,
            floor: floor.clone(),
        });
        out.extend(both(&name, floor));
    }
    let sanctum = zrpg_core::dream::sanctum();
    out.push(View {
        name: "sanctum-start".into(),
        at: sanctum.start,
        facing: Facing::North,
        floor: sanctum.clone(),
    });
    // Up the reliquary, facing the ring over the way down.
    out.push(View {
        name: "sanctum-reliquary".into(),
        at: GridPos::new(7, 4),
        facing: Facing::North,
        floor: sanctum,
    });
    for id in DREAMS {
        out.extend(both(&format!("dream{id:02}"), zrpg_core::dream::floor(id)));
    }
    out.extend(stairs);
    if let Some((name, floor)) = ember {
        out.extend(facing_a_vent(&name, seed, out.len(), &floor));
    }
    out
}

fn show(
    mut commands: Commands,
    time: Res<Time>,
    mut book: ResMut<Book>,
    mut run: ResMut<Run>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((number, name)) = book.views.get(book.next).map(|(i, v)| (*i, v.name.clone())) else {
        if book.shots.is_some() {
            exit.write(AppExit::Success);
        }
        return;
    };
    let first = book.clock.is_none();
    let before = book.clock.unwrap_or(-1.0);
    let clock = book.clock.unwrap_or(0.0) + time.delta_secs();
    book.clock = Some(clock);
    if first {
        // A fresh floor number makes the game rebuild the level and snap the
        // camera to the player.
        let view = &book.views[book.next].1;
        run.depth = depth_of(number);
        run.floor = view.floor.clone();
        run.player.pos = view.at;
        run.player.facing = view.facing;
        info!("lookbook: {name} at {:?} facing {:?}", view.at, view.facing);
    }
    run.enemies.clear();
    run.drops.clear();
    run.flights.clear();
    run.player.hp = run.player.max_hp;
    if book.stock {
        let p = &mut run.player;
        while p.bag.count(zrpg_core::Item::HealthPotion) < 2 {
            p.bag.add(zrpg_core::Item::HealthPotion);
        }
        p.gold = 37;
        p.xp = p.xp_needed() / 2;
        p.hp = p.max_hp * 2 / 3;
        p.energy = p.max_energy * 0.6;
    }
    if let Some(dir) = book.shots.clone()
        && before < SHOT_AT
        && clock >= SHOT_AT
    {
        let path = format!("{dir}/{number:02}-{name}.png");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if clock >= STAY {
        book.next += 1;
        book.clock = None;
    }
}
