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
//! keeps every earlier picture's number: after the vent come close-ups, the
//! way down in the ruins, the sanctum and each patchwork dream (from the
//! cell before it), a wall torch from one and two cells off and from along
//! its wall, a ghost light's cold flame, and a wall of the ruins. Last, for
//! each stage, a walk of six steps down its longest corridor (one picture a
//! step, all on one dressing of the floor) and its most open spot again with
//! two of its residents standing awake in view; and after all of those,
//! for each stage, one of its recesses (a glowing one, if it has any) seen
//! face on from two cells off. After those come the props' views, the
//! ruins', the dream rooms' and small life's (none yet).
//!
//! With `ZRPG_PROP_PROOF=1` a last set is added, to prove the prop kit
//! (`prop_view.rs`) before anything is planned with it: a bier set out by
//! hand at a key candle sconce of the first crypt floor (a coffin along
//! the wall under the sconce, a plaque on the wall beside it, candles with
//! a halo, a chain hanging before it), seen from two cells off, then from
//! one, three and five; a candle standing on a scatter of bones, for a
//! halo over a floor decal with the mist over both; and one view of the
//! paints the bier does not use (glowing paint and a silhouette).
//!
//! `--only a,b` visits just the views whose names contain one of those
//! (each keeps its number), and `--stock` fills the HUD (potions, gold, half
//! a level, some Health and Chi spent) to look at it. `--steady` takes a
//! sixtieth of a second a frame, whatever the frame takes to draw, so two
//! runs (or two builds) give the same pictures. `ZRPG_WINDOW=WxH` sets the
//! window's size.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use zrpg::prop_view::{self, Class, Form, Order, Orders, Style};
use zrpg::rig::{self, Kind, Mount, Role};
use zrpg::{Frame, Run};
use zrpg_core::dungeon::{GenParams, Slot, slot};
use zrpg_core::rng::mix64;
use zrpg_core::{Enemy, EnemyKind, EnemyState, Facing, Floor, GridPos, Map, Theme, Tile};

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
    /// Dressed and lit as this view's floor is: the steps of a walk share
    /// one dressing.
    dress_as: Option<usize>,
    /// Who stands in view, awake but still (no one, in most views).
    residents: Vec<(EnemyKind, GridPos)>,
    /// Props set out by hand for this view (the prop kit's proof).
    props: Vec<Order>,
}

impl View {
    fn new(name: impl Into<String>, floor: Floor, at: GridPos, facing: Facing) -> View {
        View {
            name: name.into(),
            floor,
            at,
            facing,
            dress_as: None,
            residents: Vec::new(),
            props: Vec::new(),
        }
    }
}

#[derive(Resource)]
struct Book {
    /// The views to visit, each with its number among all the views.
    views: Vec<(usize, View)>,
    next: usize,
    clock: Option<f32>,
    shots: Option<String>,
    stock: bool,
    /// The run's own seed, noted at the first view.
    seed: Option<u64>,
    /// Whether the views' hand-set props are shown (`ZRPG_PROP_PROOF=1`).
    proof: bool,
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
        seed: None,
        proof: proof(),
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

/// The walkable cell with the most walkable cells around it, never the
/// stairs: standing on them takes them, down to another floor.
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
        .filter(|&p| map.is_walkable(p) && map.get(p) != Tile::StairsDown)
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
            (map.is_walkable(at) && map.in_sight(at, vent.cell))
                .then(|| View::new(format!("{name}-vent"), floor.clone(), at, dir))
        })
    })
}

/// The way down of `floor`, from the cell before it.
fn facing_the_stairs(name: &str, floor: &Floor) -> View {
    View::new(
        format!("{name}-stairs"),
        floor.clone(),
        floor.stairs + floor.stairs_dir.back(),
        floor.stairs_dir,
    )
}

/// The first wall fixture of `kind` in `floor`'s light rig (as the game
/// will plan it when the floor is shown as view `view`) that can be seen
/// from `back` cells in front of its wall, facing it; or, with `along`,
/// from the cell beside its own, looking along its wall.
fn facing_a_fixture(
    name: &str,
    seed: u64,
    view: usize,
    floor: &Floor,
    kind: Kind,
    back: i32,
    along: bool,
) -> Option<View> {
    let theme = floor.stage?.theme;
    let plan = rig::plan(floor, rig::floor_seed(seed, depth_of(view)), theme);
    let map = &floor.map;
    plan.iter().find_map(|f| {
        let Mount::Wall(dir) = f.mount else {
            return None;
        };
        if f.kind != kind {
            return None;
        }
        let (at, facing) = if along {
            // Beside it, with its wall carrying on beside you.
            [dir.right(), dir.left()]
                .into_iter()
                .map(|side| (f.cell + side, side.back()))
                .find(|&(at, _)| map.is_walkable(at) && !map.is_walkable(at + dir))?
        } else {
            ((0..back).fold(f.cell, |p, _| p + dir.back()), dir)
        };
        (map.is_walkable(at) && map.in_sight(at, f.cell))
            .then(|| View::new(name, floor.clone(), at, facing))
    })
}

/// Both views of a floor: from its start, and from its most open spot.
fn both(name: &str, floor: Floor) -> [View; 2] {
    let open = most_open(&floor.map);
    [
        View::new(
            format!("{name}-start"),
            floor.clone(),
            floor.start,
            longest(&floor.map, floor.start),
        ),
        View::new(
            format!("{name}-open"),
            floor.clone(),
            open,
            longest(&floor.map, open),
        ),
    ]
}

fn views(seed: u64) -> Vec<View> {
    let params = GenParams::default();
    let mut out: Vec<View> = Vec::new();
    let mut stairs: Vec<View> = Vec::new();
    let mut ember: Option<(String, Floor)> = None;
    // Each stage's name, the number of its open view, and its floor.
    let mut stages: Vec<(String, usize, Floor)> = Vec::new();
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
        stairs.push(facing_the_stairs(&name, &floor));
        stages.push((name.clone(), out.len() + 1, floor.clone()));
        out.extend(both(&name, floor));
    }
    let sanctum = zrpg_core::dream::sanctum();
    out.push(View::new(
        "sanctum-start",
        sanctum.clone(),
        sanctum.start,
        Facing::North,
    ));
    // Up the reliquary, facing the ring over the way down.
    out.push(View::new(
        "sanctum-reliquary",
        sanctum,
        GridPos::new(7, 4),
        Facing::North,
    ));
    for id in DREAMS {
        out.extend(both(&format!("dream{id:02}"), zrpg_core::dream::floor(id)));
    }
    out.extend(stairs);
    if let Some((name, floor)) = ember {
        out.extend(facing_a_vent(&name, seed, out.len(), &floor));
    }
    // Close-ups. The way down out of the ruins, the sanctum and the dreams.
    out.push(facing_the_stairs("ruins", &zrpg_core::ruins::floor()));
    out.push(facing_the_stairs("sanctum", &zrpg_core::dream::sanctum()));
    for id in DREAMS {
        let name = format!("dream{id:02}");
        out.push(facing_the_stairs(&name, &zrpg_core::dream::floor(id)));
    }
    // A wall torch on the first floor of the first stage that has one, one
    // and two cells off, and from beside it along its wall; then a ghost
    // light (the crypt's cold accent) on the first of the crypt's floors
    // that has one.
    let stage_floor = |stage: u32, k: u32| {
        let want = Slot::Generated(2 + 4 * stage + k);
        (2..200)
            .find(|&d| slot(d, &params) == want)
            .map(|d| Floor::for_depth(seed, d, &params))
    };
    let firsts: Vec<Floor> = (0..6).filter_map(|s| stage_floor(s, 0)).collect();
    let torches = [
        ("torch-1", 1, false),
        ("torch-2", 2, false),
        ("torch-along", 0, true),
    ];
    for (name, back, along) in torches {
        let view = out.len();
        out.extend(firsts.iter().find_map(|floor| {
            facing_a_fixture(name, seed, view, floor, Kind::WallTorch, back, along)
        }));
    }
    let crypts: Vec<Floor> = (0..6)
        .flat_map(|s| (0..4).filter_map(move |k| stage_floor(s, k)))
        .filter(|f| f.stage.is_some_and(|s| s.theme == Theme::Crypt))
        .collect();
    let view = out.len();
    out.extend(crypts.iter().find_map(|floor| {
        let ghost =
            |back| facing_a_fixture("ghost", seed, view, floor, Kind::GhostLight, back, false);
        ghost(1).or_else(|| ghost(0))
    }));
    // A wall of the ruins' first corridor, two cells off.
    out.push(View::new(
        "ruins-wall",
        zrpg_core::ruins::floor(),
        GridPos::new(2, 14),
        Facing::East,
    ));
    // Each stage in motion and lived in: six steps down its longest
    // corridor, then two residents in its most open view.
    for (name, open_view, floor) in &stages {
        let first = out.len();
        out.extend(walk(name, floor).into_iter().map(|mut v| {
            v.dress_as = Some(first);
            v
        }));
        out.push(lived_in(name, *open_view, floor));
    }
    // A recess of each stage, face on.
    for (name, _, floor) in &stages {
        let view = out.len();
        out.extend(facing_a_recess(name, seed, view, floor));
    }
    props_views(seed, &stages, &mut out);
    ruins_views(&mut out);
    dream_views(&mut out);
    life_views(seed, &stages, &mut out);
    if proof() {
        proof_views(seed, &stages, &mut out);
    }
    out
}

/// The stages' props, where each stage shows them best. `stages` holds
/// each stage's name, the number of its open view and its first floor.
/// None yet.
fn props_views(_seed: u64, _stages: &[(String, usize, Floor)], _out: &mut Vec<View>) {}

/// The ruins' judged views. None yet.
fn ruins_views(_out: &mut Vec<View>) {}

/// The dream rooms' judged views. None yet.
fn dream_views(_out: &mut Vec<View>) {}

/// Small life, where it shows. None yet.
fn life_views(_seed: u64, _stages: &[(String, usize, Floor)], _out: &mut Vec<View>) {}

/// Whether the prop kit's proof is asked for (`ZRPG_PROP_PROOF=1`).
fn proof() -> bool {
    std::env::var("ZRPG_PROP_PROOF").is_ok_and(|v| v == "1")
}

/// The middle of a cell on the floor, and a step along a facing, in world
/// units.
fn middle(p: GridPos) -> Vec3 {
    Vec3::new(p.x as f32 + 0.5, 0.0, p.y as f32 + 0.5)
}

fn step(dir: Facing) -> Vec3 {
    let (dx, dy) = dir.delta();
    Vec3::new(dx as f32, 0.0, dy as f32)
}

/// The prop kit's proof, on the first crypt floor: a bier set out by hand
/// at one of its key candle sconces (the one with the longest clear walk
/// up to it), seen from two cells off (`proof-bier`), then from one, three
/// and five (or as far back as the floor lets you stand); and, on the
/// floor before the same wall, a candle on a scatter of bones seen from
/// three cells off (`proof-decal`), where the mist lies over the bones and
/// the candle's halo shows in front of them, and from two
/// (`proof-decal-near`), where the mist is thin; last, `proof-paints`:
/// glowing props and a silhouette from other places' sheets.
fn proof_views(seed: u64, stages: &[(String, usize, Floor)], out: &mut Vec<View>) {
    let Some((_, _, floor)) = stages
        .iter()
        .find(|(_, _, f)| f.stage.is_some_and(|s| s.theme == Theme::Crypt))
    else {
        return;
    };
    let map = &floor.map;
    let first = out.len();
    let plan = rig::plan(floor, rig::floor_seed(seed, depth_of(first)), Theme::Crypt);
    // How far back from its cell you can stand and still see it.
    let walk = |cell: GridPos, dir: Facing| {
        (1..=6)
            .take_while(|&n| {
                let at = (0..n).fold(cell, |p, _| p + dir.back());
                map.is_walkable(at) && map.in_sight(at, cell) && map.get(at) != Tile::StairsDown
            })
            .count() as i32
    };
    // Whether the wall goes on beside the sconce's own face, to that side.
    let walled = |cell: GridPos, dir: Facing, side: Facing| {
        map.is_walkable(cell + side) && !map.is_walkable(cell + side + dir)
    };
    let Some((cell, dir)) = plan
        .iter()
        .filter(|f| f.kind == Kind::Candles && f.role == Role::Key)
        .filter_map(|f| match f.mount {
            Mount::Wall(dir) => Some((f.cell, dir)),
            _ => None,
        })
        .filter(|&(cell, dir)| walk(cell, dir) >= 2)
        .max_by_key(|&(cell, dir)| {
            let sides = [dir.left(), dir.right()]
                .into_iter()
                .filter(|&side| walled(cell, dir, side))
                .count();
            (walk(cell, dir).min(5), sides)
        })
    else {
        return;
    };
    let (f, wall) = (step(dir), middle(cell) + step(dir) * 0.5);
    // The chain and the candles to the left, the plaque to the right, as
    // you face the wall; the other way round where the wall stops short.
    let left = if walled(cell, dir, dir.left()) || !walled(cell, dir, dir.right()) {
        dir.left()
    } else {
        dir.right()
    };
    let (l, r) = (step(left), -step(left));
    let home = prop_view::yaw_toward(-f);
    let free = Form::Card {
        swing: std::f32::consts::PI,
    };
    let mut bier = vec![
        // The coffin along the wall, a hand out from it, under the sconce.
        Order {
            home,
            class: Class::Flat,
            group: 1,
            ..Order::new("crypt", "coffin", Form::Flat, wall - f * 0.1)
        },
        // Candles on the floor at its head.
        Order {
            home,
            halo: Some((0.17, rig::CANDLE)),
            ground: true,
            group: 1,
            ..Order::new("crypt", "candles", free, wall + l * 0.62 - f * 0.2)
        },
        // A chain from the ceiling, over the corner of the cell before it:
        // a dark shape between you and the candlelight.
        Order {
            home,
            hang: true,
            class: Class::Frame,
            group: 1,
            ..Order::new("crypt", "chain_shackle", free, wall - f + l * 0.5 + Vec3::Y)
        },
    ];
    // The plaque on the next face of the wall, if the wall goes on that
    // way; if the room's side wall is there, on that, beside the bier.
    let right = left.back();
    let plaque = |at: Vec3, out: Vec3| Order {
        home: prop_view::yaw_toward(out),
        group: 1,
        ..Order::new(
            "crypt",
            "plaque_wreath",
            Form::Decal,
            at + out * 0.012 + Vec3::Y * 0.56,
        )
    };
    if walled(cell, dir, right) {
        bier.push(plaque(wall + r, -f));
    } else if !map.is_walkable(cell + right) {
        bier.push(plaque(middle(cell) + r * 0.5, -r));
    }
    let back = |n: i32| (0..n).fold(cell, |p, _| p + dir.back());
    let reach = walk(cell, dir);
    let mut views = vec![("proof-bier".to_owned(), 2)];
    for n in [1, 3, 5] {
        views.push((format!("proof-bier-{n}"), n.min(reach)));
    }
    for (name, n) in views {
        out.push(View {
            dress_as: Some(first),
            props: bier.clone(),
            ..View::new(name, floor.clone(), back(n), dir)
        });
    }
    // A candle on a scatter of bones, on the corner of the cell before
    // the wall: the candle on the near side of the bones, so its halo
    // shows over the far side of them.
    let corner = wall - f + l * 0.5;
    let bones = vec![
        Order {
            home,
            group: 2,
            ..Order::new("crypt", "bone_scatter", Form::Decal, corner)
        },
        Order {
            home,
            halo: Some((0.22, rig::CANDLE)),
            ground: true,
            group: 2,
            ..Order::new("crypt", "skull_candle", free, corner - f * 0.15)
        },
    ];
    for (name, n) in [("proof-decal", 3), ("proof-decal-near", 2)] {
        out.push(View {
            dress_as: Some(first),
            props: bones.clone(),
            ..View::new(name, floor.clone(), back(n.min(reach)), dir)
        });
    }
    // The paints the bier does not use, on props from other places'
    // sheets: a fungus under the sconce and a seam of lava before it,
    // both glowing by their sheets' glow masks (the fungus with a steady
    // halo), and a far silhouette on the corner.
    out.push(View {
        dress_as: Some(first),
        props: vec![
            Order {
                home,
                glow: 6.0,
                group: 3,
                ..Order::new("ember", "crust_seam_small", Form::Decal, wall - f * 0.8)
            },
            Order {
                home,
                glow: 2.5,
                halo: Some((0.2, Color::srgb(0.35, 1.0, 0.8))),
                ground: true,
                group: 3,
                ..Order::new("catacombs", "fungus_rock", free, wall - f * 0.2)
            },
            Order {
                home,
                style: Style::Silhouette,
                group: 3,
                ..Order::new("dream", "crystal_shards", free, corner)
            },
        ],
        ..View::new("proof-paints", floor.clone(), back(2), dir)
    });
}

/// Facing a recess of `floor`'s bays (as the game will plan them when the
/// floor is shown as view `view`): a glowing one first, from two cells
/// off, or one where two will not do.
fn facing_a_recess(name: &str, seed: u64, view: usize, floor: &Floor) -> Option<View> {
    let theme = floor.stage?.theme;
    let dressed = rig::floor_seed(seed, depth_of(view));
    let plan = rig::plan(floor, dressed, theme);
    let bays = zrpg::depth::plan(floor, dressed, theme, &plan);
    let map = &floor.map;
    let mut recesses: Vec<&zrpg::depth::Recess> = bays.recesses.iter().collect();
    recesses.sort_by_key(|r| r.glow == zrpg::depth::Glow::None);
    [2, 1].into_iter().find_map(|back| {
        recesses.iter().find_map(|r| {
            let at = (0..back).fold(r.cell, |p, _| p + r.dir.back());
            (map.is_walkable(at) && map.in_sight(at, r.cell) && map.get(at) != Tile::StairsDown)
                .then(|| View::new(format!("{name}-recess"), floor.clone(), at, r.dir))
        })
    })
}

/// A walk of six steps through the longest straight corridor of `floor`
/// (cells outside its rooms, the stairs left out): a view where you stand
/// and one per step. Where the corridor is shorter than that, the walk
/// starts back along its line, in what leads to it, and goes on out of its
/// far end, as far as the floor lets it.
fn walk(name: &str, floor: &Floor) -> Vec<View> {
    let map = &floor.map;
    let rooms = rig::rooms(map);
    let open = |p: GridPos| map.is_walkable(p) && map.get(p) != Tile::StairsDown;
    let corridor = |p: GridPos| open(p) && !rooms.iter().any(|r| r.contains(&p));
    // How far `ok` cells go on from `p` toward `f`.
    let run = |p: GridPos, f: Facing, ok: &dyn Fn(GridPos) -> bool| {
        let (mut at, mut n) = (p, 0);
        while n < 30 && ok(at + f) && map.can_step(at, f) {
            at = at + f;
            n += 1;
        }
        n
    };
    let runs: Vec<(GridPos, Facing, i32)> = map
        .positions()
        .filter(|&p| corridor(p))
        .flat_map(|p| Facing::ALL.into_iter().map(move |f| (p, f)))
        .filter(|&(p, f)| !corridor(p + f.back()))
        .map(|(p, f)| (p, f, run(p, f, &corridor)))
        .collect();
    // The longest; of equals, the first in reading order.
    let Some(&(from, facing, steps)) = runs.iter().rev().max_by_key(|&&(_, _, n)| n) else {
        return Vec::new();
    };
    // Seven cells of its line with the corridor in their middle.
    let (behind, beyond) = (
        run(from, facing.back(), &open),
        steps + run((0..steps).fold(from, |p, _| p + facing), facing, &open),
    );
    let lead = ((6 - steps).max(0) + 1) / 2;
    let first = -lead.min(behind).max(6 - beyond).min(behind);
    (first..=(first + 6).min(beyond))
        .enumerate()
        .map(|(i, k)| {
            let at = (0..k.abs()).fold(from, |p, _| p + if k < 0 { facing.back() } else { facing });
            View::new(format!("{name}-walk-{i}"), floor.clone(), at, facing)
        })
        .collect()
}

/// A stage's most open view (dressed as view `open_view` is) with two of
/// its residents standing in it: one a cell ahead, one two cells ahead and
/// to one side (or further on, in a corridor).
fn lived_in(name: &str, open_view: usize, floor: &Floor) -> View {
    let map = &floor.map;
    let at = most_open(map);
    let facing = longest(map, at);
    let kinds = floor.stage.map(|s| s.theme.kinds()).unwrap_or(&[]);
    let ahead = |n: i32, side: i32| {
        let p = (0..n).fold(at, |p, _| p + facing);
        match side {
            0 => p,
            s if s > 0 => p + facing.right(),
            _ => p + facing.left(),
        }
    };
    let spots = [
        [(1, 0)].as_slice(),
        [(2, 1), (2, -1), (3, 0), (2, 0)].as_slice(),
    ];
    let mut residents: Vec<(EnemyKind, GridPos)> = Vec::new();
    for (i, choices) in spots.iter().enumerate() {
        let spot = choices
            .iter()
            .map(|&(n, side)| ahead(n, side))
            .find(|&p| map.is_walkable(p) && map.in_sight(at, p) && map.get(p) != Tile::StairsDown);
        if let (Some(p), Some(&kind)) = (spot, kinds.get(i % kinds.len().max(1))) {
            residents.push((kind, p));
        }
    }
    View {
        dress_as: Some(open_view),
        residents,
        ..View::new(format!("{name}-lived-in"), floor.clone(), at, facing)
    }
}

fn show(
    mut commands: Commands,
    time: Res<Time>,
    mut book: ResMut<Book>,
    mut run: ResMut<Run>,
    mut orders: ResMut<Orders>,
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
        let seed = *book.seed.get_or_insert(run.run_seed);
        let view = &book.views[book.next].1;
        run.depth = depth_of(number);
        // Dressed as another view's floor: under a run seed that gives this
        // floor number that view's dressing seed (`rig::floor_seed`), so
        // the level comes out the same and the camera still snaps.
        run.run_seed = match view.dress_as {
            Some(other) => seed ^ mix64(depth_of(other) as u64) ^ mix64(depth_of(number) as u64),
            None => seed,
        };
        run.floor = view.floor.clone();
        run.player.pos = view.at;
        run.player.facing = view.facing;
        info!("lookbook: {name} at {:?} facing {:?}", view.at, view.facing);
        // The view's hand-set props, in place of whatever stood before.
        if book.proof && orders.0 != view.props {
            orders.0 = view.props.clone();
        }
    }
    // Residents stand awake but never act.
    run.enemies = book.views[book.next]
        .1
        .residents
        .iter()
        .enumerate()
        .map(|(id, &(kind, at))| {
            let mut enemy = Enemy::of_kind(id as u32, at, kind);
            enemy.state = EnemyState::Recover { left: 1.0e9 };
            enemy
        })
        .collect();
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
