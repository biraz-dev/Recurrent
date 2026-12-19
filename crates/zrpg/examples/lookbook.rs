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
//! face on from two cells off. Then, for checking how creatures sit in a
//! place (`fit` in each name): in each stage's longest corridor, in the
//! classic dungeon, the ruins and a dream, every kind one cell ahead of you,
//! standing and held in its wind-up (each of its three blows, at the frame
//! where the blow is raised highest); in the stages also the tall kinds four
//! cells off, under the ribs between, three kinds as a blow lands on them
//! and as one staggers them, and a resident under a ceiling lantern, where
//! the stage hangs them. Then, where a stage hangs lanterns, one of them
//! from three cells off: how it sits in its coffer, seen from down a
//! corridor. Then, where a stage hangs candle rings (the crypt), one ring,
//! one grave slab carved into a wall and one set into the floor, each from
//! one, two and three cells off (the ring from four as well, where it can
//! be). Then the rune gauntlets in hand (`gauntlets` in each name), in the
//! crypt's and the haunted stage's corridors with a resident a cell ahead,
//! the blows thrown through the game as a player throws them: at rest, with
//! both runes lit, each jab and the heavy double punch at contact and the
//! heavy's sparks after, a jab into the air, and the lightning fists of the
//! psionic state (the charged guard, a jab and the heavy); and strips of
//! each blow, a picture every other frame (`NN-name-KK.png`; with
//! `--steady`, every 33 ms). After those come the props' views: for each
//! stage, on one dressing of its first floor, its signature seen from your
//! way, a row from its line's start, its vignette and a wide piece seen as
//! near along its wall as your way sees it (each where the floor has one);
//! then the ruins', the dream rooms' and small life's (none yet). Last, for
//! each stage, how its pieces sit in what holds them: one of its carved
//! panels face on from a cell or two off (one with a torch or candles
//! beside it on its wall first) and from three (`panel`, `panel-far`), and a
//! panel set into its floor from the cell before it (`inset`).
//!
//! After those, the arches (`arch` and `arrival` in each name): each
//! stage's way on from as far down its line as four cells and from in its
//! cell, the sealed arch you arrive through (from the cell before it,
//! looking back), and its grand arch into a dream (its fourth floor's, from
//! the cell before it); then the ruins' gate and the sanctum's ring from in
//! their cells, and where you arrive in the sanctum and the dreams; and for
//! each stage the walk through its arch held half way (`crossing`), and the
//! beat as you arrive, from the niche looking out, as the field clears
//! (`arrival-beat`). Every view's arch leads where its floor's really does
//! in the lookbook's run. Last of all, for each stage, what a kill leaves (a
//! pool of gold with a potion in it) a cell ahead on its longest corridor
//! (`loot`). And after everything, the first two of the run's dreams whose
//! way on leads into a stage (each a different one), its way on seen from
//! its cell and from as far down its line as four cells
//! (`dream-way-1-near`, `dream-way-1-far`, then `-2-`). (Before those
//! come each stage's corridor mouth on a room, a doorway built in the
//! room's wall, seen from the room (`mouth`); the haunted halls', whose
//! doorways were built in their walls later, come after everything.)
//!
//! After everything, the props passed by (`along`, `along-2`): for each
//! stage, on the dressing of its props' views, its two chief standing
//! pieces as you walk past them, looked at along the wall each stands by
//! from the next cell over (a corner piece coming at it from the side), or
//! one free on a vertex passed from the lane beside it. A painted piece
//! must hold from there as it does face on.
//!
//! `--stand base:x,y,f;...` adds, after all of those, a view for each on
//! view `base`'s floor and dressing, standing at `x,y` facing `f` (`N`,
//! `E`, `S` or `W`), named `base@x,y,f`: two builds can then be looked at
//! from the very same spot. `base#n:x,y,f` dresses it as view number `n`
//! is instead.
//!
//! `--only a,b` visits just the views whose names contain one of those
//! (each keeps its number), and `--stock` fills the HUD (potions, gold, half
//! a level, some Health and Chi spent) to look at it. `--steady` takes a
//! sixtieth of a second a frame, whatever the frame takes to draw, so two
//! runs (or two builds) give the same pictures. `--strip COUNT,EVERY` takes,
//! at each view's moment, that many pictures, one every so many frames
//! (`NN-name-sKKK.png`), in place of its one: what moves (a flame, a
//! breathing light) can then be looked at, and measured. `ZRPG_WINDOW=WxH` sets the
//! window's size; `ZRPG_HUD=0` hides the interface and `ZRPG_PROPS=0` the
//! stages' props, for pictures of the place alone and of it before them.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use zrpg::rig::{self, Kind, Mount};
use zrpg::{Frame, GameEvent, Run};
use zrpg_core::dungeon::{GenParams, Slot, slot};
use zrpg_core::rng::mix64;
use zrpg_core::{
    Command, Enemy, EnemyKind, EnemyState, Event, Facing, Floor, Gear, GridPos, Map, Place, Theme,
    Tile,
};

/// Seconds per view, and when in it to take the picture (after the fade in).
const STAY: f32 = 3.0;
const SHOT_AT: f32 = 2.4;
/// A crossing view's walk held this far through its glide and dither; an
/// arrival's beat taken this soon (as the field clears, the afterglow of
/// where you came from at two thirds).
const CROSSING_HELD: f32 = 0.5;
const BEAT_AT: f32 = 0.42;
/// When a view's residents begin a wind-up, how far through it they are
/// held (the third of an attack's frames, where every kind's raised blow
/// stands tallest), and how long before the picture a blow lands on them.
const WIND_AT: f32 = 1.0;
const WIND_HELD: f32 = 0.7;
const HURT_BEFORE: f32 = 0.05;
/// The patchwork dreams to visit (0 is the sanctum).
const DREAMS: [u8; 4] = [1, 4, 8, 11];

/// What a view's residents are doing when its picture is taken.
#[derive(Clone, Copy, PartialEq)]
enum Pose {
    /// Standing awake.
    Still,
    /// Held in the wind-up of this one of their three blows.
    Winding(usize),
    /// A blow has just landed on them; `true`: one that staggers.
    Hurt(bool),
}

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
    pose: Pose,
    /// The gauntlets in hand, and what they do.
    fists: Option<Fists>,
    /// A kill's leavings lying here: a pool of gold with a potion in it.
    loot: Option<GridPos>,
    /// The floor of the lookbook's run its arch leads to (its own floor's
    /// next), so its glimpse and light show where it really goes.
    leads_to: Option<u32>,
    /// The walk through its arch held this far through (a crossing view).
    crossing: Option<f32>,
    /// Come into through an arch (its afterglow lingers), and its picture
    /// taken this many seconds in instead (an arrival's beat).
    came_through: bool,
    shot_at: f32,
}

/// The gauntlets in hand: as lightning fists (the psionic state) or not,
/// the blows thrown (seconds into the view), and the pictures taken.
#[derive(Clone, Copy)]
struct Fists {
    charged: bool,
    blows: &'static [f32],
    shots: Shots,
}

#[derive(Clone, Copy)]
enum Shots {
    /// One picture, this many seconds in.
    At(f32),
    /// A picture every other frame from the first to the second.
    Strip(f32, f32),
}

impl Shots {
    /// When the last picture is taken.
    fn last(self) -> f32 {
        match self {
            Shots::At(t) | Shots::Strip(_, t) => t,
        }
    }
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
            pose: Pose::Still,
            fists: None,
            loot: None,
            leads_to: None,
            crossing: None,
            came_through: false,
            shot_at: SHOT_AT,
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
    /// Frames into the view (for strips).
    frames: u32,
    /// `--strip COUNT,EVERY`: at each view's moment, so many pictures, one
    /// every so many frames (`NN-name-sKK.png`), to look at what moves; and
    /// the frame the view's first was taken at.
    strip: Option<(u32, u32)>,
    strip_from: Option<u32>,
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
    let mut all = views(seed);
    if let Some(list) = args
        .iter()
        .position(|a| a == "--stand")
        .and_then(|i| args.get(i + 1))
    {
        stand_views(list, &mut all);
    }
    let chosen = all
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
        frames: 0,
        strip: args
            .iter()
            .position(|a| a == "--strip")
            .and_then(|i| args.get(i + 1))
            .and_then(|s| s.split_once(','))
            .and_then(|(n, every)| Some((n.parse().ok()?, every.parse::<u32>().ok()?.max(1)))),
        strip_from: None,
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
/// way on (kept as it always was, so every view keeps its place).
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

/// The way on of `floor` (its arch), from the cell before it.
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
    // How creatures sit in each place: under the stages' ribs, under the
    // classic dungeon's bare ceiling (a stage's floor, undressed), in the
    // open ruins and in a dream.
    for (name, _, floor) in &stages {
        out.extend(fit(name, floor, true));
        let view = out.len();
        out.extend(under_a_lantern(name, seed, view, floor));
    }
    if let Some((_, _, floor)) = stages.first() {
        let mut classic = floor.clone();
        classic.stage = None;
        out.extend(fit("classic", &classic, false));
    }
    out.extend(fit("ruins", &zrpg_core::ruins::floor(), false));
    out.extend(fit("dream01", &zrpg_core::dream::floor(1), false));
    for (name, _, floor) in &stages {
        let view = out.len();
        out.extend(lantern_from_afar(name, seed, view, floor));
    }
    // Where a stage hangs candle rings (the crypt): one of its rings, one
    // of the grave slabs carved into its walls and one set into its floor,
    // each from one, two and three cells off, as you come up to it. All of
    // them on one dressing of the floor.
    for (name, _, floor) in &stages {
        let first = out.len();
        out.extend(
            come_up_to(name, seed, first, floor)
                .into_iter()
                .map(|mut v| {
                    v.dress_as = Some(first);
                    v
                }),
        );
    }
    // The gauntlets, in the crypt's and the haunted stage's corridors.
    for (name, _, floor) in &stages {
        if floor
            .stage
            .is_some_and(|s| matches!(s.theme, Theme::Crypt | Theme::Haunted))
        {
            out.extend(gauntlets(name, floor));
        }
    }
    props_views(seed, &stages, &mut out);
    ruins_views(&mut out);
    dream_views(&mut out);
    life_views(seed, &stages, &mut out);
    // How a stage's pieces sit in what holds them: one of its carved panels
    // face on (one with a light beside it on its own wall first, the light
    // falling across it), and the same panel from three cells back; then a
    // panel set into its floor.
    for (name, _, floor) in &stages {
        let near = out.len();
        if let Some((view, cell, dir)) = facing_a_panel(name, seed, near, floor) {
            out.push(view);
            let at = (0..3).fold(cell, |p, _| p + dir.back());
            let map = &floor.map;
            if map.is_walkable(at) && map.in_sight(at, cell) && map.get(at) != Tile::StairsDown {
                out.push(View {
                    dress_as: Some(near),
                    ..View::new(format!("{name}-panel-far"), floor.clone(), at, dir)
                });
            }
        }
        let view = out.len();
        out.extend(over_an_inset(name, seed, view, floor));
    }
    // The arches: each stage's way on from far down its line, from in its
    // cell, the sealed arch you arrive through, and a stage's grand arch
    // into a dream (its fourth floor's); the ruins' gate, the sanctum's
    // ring, and where you arrive in the dreams.
    for (stage, (name, _, floor)) in stages.iter().enumerate() {
        let map = &floor.map;
        let mouth = floor.stairs + floor.stairs_dir.back();
        let mut far = mouth;
        for _ in 0..4 {
            if !map.can_step(far, floor.stairs_dir.back()) {
                break;
            }
            far = far + floor.stairs_dir.back();
        }
        out.push(View::new(
            format!("{name}-arch-far"),
            floor.clone(),
            far,
            floor.stairs_dir,
        ));
        out.push(View::new(
            format!("{name}-arch-near"),
            floor.clone(),
            floor.stairs,
            floor.stairs_dir,
        ));
        out.push(View::new(
            format!("{name}-arrival"),
            floor.clone(),
            floor.start + floor.start_facing,
            floor.start_facing.back(),
        ));
        if let Some(fourth) = stage_floor(stage as u32, 3) {
            out.push(View::new(
                format!("{name}-arch-grand"),
                fourth.clone(),
                fourth.stairs + fourth.stairs_dir.back(),
                fourth.stairs_dir,
            ));
        }
    }
    let ruins = zrpg_core::ruins::floor();
    out.push(View::new(
        "ruins-arch-near",
        ruins.clone(),
        ruins.stairs,
        ruins.stairs_dir,
    ));
    let sanctum = zrpg_core::dream::sanctum();
    out.push(View::new(
        "sanctum-arch-near",
        sanctum.clone(),
        sanctum.stairs,
        sanctum.stairs_dir,
    ));
    out.push(View::new(
        "sanctum-arrival",
        sanctum.clone(),
        sanctum.start + sanctum.start_facing,
        sanctum.start_facing.back(),
    ));
    for id in DREAMS {
        let dream = zrpg_core::dream::floor(id);
        out.push(View::new(
            format!("dream{id:02}-arrival"),
            dream.clone(),
            dream.start + dream.start_facing,
            dream.start_facing.back(),
        ));
    }
    // Then, for each stage, the walk through its arch, held half way (the
    // eye part way in, the picture half dithered into where it leads), and
    // the beat as you arrive: from the niche, looking out, as the field
    // clears and the afterglow of where you came from lingers behind you.
    for (name, _, floor) in &stages {
        out.push(View {
            crossing: Some(CROSSING_HELD),
            ..View::new(
                format!("{name}-crossing"),
                floor.clone(),
                floor.stairs,
                floor.stairs_dir,
            )
        });
        out.push(View {
            came_through: true,
            shot_at: BEAT_AT,
            ..View::new(
                format!("{name}-arrival-beat"),
                floor.clone(),
                floor.start,
                floor.start_facing,
            )
        });
    }
    // What a kill leaves, on each stage's longest corridor (dressed as its
    // walk is): a pool of gold with a potion standing in it, a cell ahead
    // of the walk's second step, where a creature struck down falls.
    for (name, _, floor) in &stages {
        let walk_first = out.iter().position(|v| v.name == format!("{name}-walk-0"));
        let step = out.iter().find(|v| v.name == format!("{name}-walk-1"));
        if let (Some(first), Some(step)) = (walk_first, step) {
            let map = &floor.map;
            let at = step.at + step.facing;
            if map.is_walkable(at) && map.in_sight(step.at, at) {
                let view = View::new(format!("{name}-loot"), floor.clone(), step.at, step.facing);
                out.push(View {
                    dress_as: Some(first),
                    loot: Some(at),
                    ..view
                });
            }
        }
    }
    // A corridor's mouth on a room, a doorway built in the room's wall,
    // seen face on from the room a cell back (`mouth`), where the stage
    // builds them (the haunted halls', built in their walls later, come
    // last of all, so every earlier picture keeps its number).
    let later = |floor: &Floor| floor.stage.is_some_and(|s| s.theme == Theme::Haunted);
    for (name, _, floor) in &stages {
        if later(floor) {
            continue;
        }
        if let Some(view) = facing_a_mouth(name, seed, out.len(), floor) {
            out.push(view);
        }
    }
    // Where each view's arch leads: the floor after the view's own, in the
    // lookbook's run (each view is shown as floor 1000 and more).
    for view in &mut out {
        view.leads_to = real_depth(seed, &view.floor).map(|d| d + 1);
    }
    // Last, a dream room's way on into a stage, as the run really comes to
    // it (the first two of its dreams that lead into one, each its own
    // stage): from the way on's cell, as the walk through it begins, and
    // from as far down its line as a stage's far view stands.
    let mut into: Vec<Theme> = Vec::new();
    for depth in 1..120u32 {
        if into.len() == 2 {
            break;
        }
        let here = zrpg_core::dungeon::whereabouts(seed, depth, &params);
        let next = zrpg_core::dungeon::whereabouts(seed, depth + 1, &params);
        let (Some(here), Some(next)) = (here, next) else {
            continue;
        };
        let (Place::Dream(id), Place::Dungeon, Some(theme)) = (here.place, next.place, next.theme)
        else {
            continue;
        };
        if id == zrpg_core::dream::SANCTUM || into.contains(&theme) {
            continue;
        }
        into.push(theme);
        let floor = Floor::for_depth(seed, depth, &params);
        let name = format!("dream-way-{}", into.len());
        let back = floor.stairs_dir.back();
        let mut far = floor.stairs;
        for _ in 0..4 {
            if !floor.map.can_step(far, back) {
                break;
            }
            far = far + back;
        }
        for (end, at) in [("near", floor.stairs), ("far", far)] {
            out.push(View {
                leads_to: Some(depth + 1),
                ..View::new(format!("{name}-{end}"), floor.clone(), at, floor.stairs_dir)
            });
        }
    }
    // After everything, the haunted halls' corridor mouths (`mouth`).
    for (name, _, floor) in stages.iter().filter(|(_, _, f)| later(f)) {
        if let Some(view) = facing_a_mouth(name, seed, out.len(), floor) {
            let leads_to = real_depth(seed, &view.floor).map(|d| d + 1);
            out.push(View { leads_to, ..view });
        }
    }
    // And after those, the props passed by (`along`).
    along_views(seed, &stages, &mut out);
    out
}

/// The props passed by, as they are seen walking past them, for judging
/// that a painted piece holds from every side and not only face on: for
/// each stage, on the dressing of its props' views, its two chief standing
/// pieces (the vignette's first, then the signature's, then the rest),
/// each looked at along the wall it stands by from the next cell over (a
/// corner piece: along either of its walls, coming at it from the side), or
/// a piece standing free on a vertex passed from the cell beside its lane
/// (`along`, `along-2`).
fn along_views(seed: u64, stages: &[(String, usize, Floor)], out: &mut Vec<View>) {
    use zrpg::props::{Role, Spot};
    for (name, _, floor) in stages {
        let shots = ["signature", "row", "vignette", "wide"];
        let Some(first) = out
            .iter()
            .position(|v| shots.iter().any(|s| v.name == format!("{name}-{s}")))
        else {
            continue;
        };
        let Some(props) = zrpg::props::plan_floor(floor, rig::floor_seed(seed, depth_of(first)))
        else {
            continue;
        };
        let map = &floor.map;
        let rank = |p: &zrpg::props::Piece| match p.role {
            Role::Vignette => 0,
            Role::Signature if p.hero => 1,
            Role::Signature => 2,
            Role::Find => 3,
            _ => 4,
        };
        let mut standing: Vec<&zrpg::props::Piece> = props
            .pieces
            .iter()
            .filter(|p| {
                p.upright()
                    && !p.hangs()
                    && matches!(p.spot, Spot::Foot | Spot::Corner | Spot::Vertex)
            })
            .collect();
        standing.sort_by_key(|p| rank(p));
        let mut taken = 0;
        for p in standing {
            if taken == 2 {
                break;
            }
            let shows = |cell: GridPos, facing: Facing| {
                map.is_walkable(cell)
                    && map.get(cell) != Tile::StairsDown
                    && zrpg::props::sees(map, cell, facing, p.at()).is_some()
            };
            let mut looks: Vec<(GridPos, Facing)> = Vec::new();
            match (p.spot, p.wall) {
                (Spot::Vertex, _) => {
                    // The four cells about the vertex; from one two cells
                    // back down a lane that runs past it (whole in view),
                    // or failing that one.
                    let v = (p.at().x.round() as i32, p.at().y.round() as i32);
                    for back in [2, 1] {
                        for (dx, dy) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
                            let c = GridPos::new(v.0 + dx, v.1 + dy);
                            for f in Facing::ALL {
                                let from = (0..back).fold(c, |q, _| q + f.back());
                                let lane = (0..back).all(|k| {
                                    let q = (0..k).fold(from, |q, _| q + f);
                                    map.can_step(q, f)
                                });
                                if lane {
                                    looks.push((from, f));
                                }
                            }
                        }
                    }
                }
                (_, Some(wall)) => {
                    for side in [wall.left(), wall.right()] {
                        looks.push((p.cell + side, side.back()));
                    }
                }
                _ => {}
            }
            let Some(&(at, facing)) = looks
                .iter()
                .find(|&&(c, f)| shows(c, f) && map.can_step(c, f) && map.in_sight(c, p.cell))
            else {
                continue;
            };
            taken += 1;
            let suffix = if taken == 1 { "along" } else { "along-2" };
            out.push(View {
                dress_as: Some(first),
                ..View::new(format!("{name}-{suffix}"), floor.clone(), at, facing)
            });
        }
    }
}

/// `--stand base:x,y,f;...`: after every other view, one more for each,
/// on view `base`'s floor and dressing, standing at `x,y` and facing `f`
/// (one of `N`, `E`, `S`, `W`), named `base@x,y,f`: to look at a place
/// from anywhere, as two builds are compared from the very same spot.
fn stand_views(list: &str, out: &mut Vec<View>) {
    for item in list.split(';').filter(|s| !s.is_empty()) {
        let Some((base, rest)) = item.split_once(':') else {
            panic!("--stand {item}: base:x,y,f");
        };
        let parts: Vec<&str> = rest.split(',').collect();
        let [x, y, f] = parts[..] else {
            panic!("--stand {item}: base:x,y,f");
        };
        let at = GridPos::new(x.parse().expect("x"), y.parse().expect("y"));
        let facing = match f {
            "N" => Facing::North,
            "E" => Facing::East,
            "S" => Facing::South,
            "W" => Facing::West,
            _ => panic!("--stand {item}: face N, E, S or W"),
        };
        // `base#n`: dressed as view number `n` is, whatever `base` is
        // dressed as (two builds number their props' views alike only up
        // to the first stage whose props differ).
        let (base, dress) = match base.split_once('#') {
            Some((b, n)) => (b, Some(n.parse::<usize>().expect("a view number"))),
            None => (base, None),
        };
        let Some(i) = out.iter().position(|v| v.name == base) else {
            panic!("--stand {item}: no view {base}");
        };
        let (floor, dress, leads_to) = (
            out[i].floor.clone(),
            dress.unwrap_or(out[i].dress_as.unwrap_or(i)),
            out[i].leads_to,
        );
        out.push(View {
            dress_as: Some(dress),
            leads_to,
            ..View::new(format!("{base}@{x},{y},{f}"), floor, at, facing)
        });
    }
}

/// Which floor of run `seed` `floor` is, if it is one of its first 120.
fn real_depth(seed: u64, floor: &Floor) -> Option<u32> {
    let params = GenParams::default();
    (1..120).find(|&d| {
        let f = Floor::for_depth(seed, d, &params);
        f.place == floor.place && f.start == floor.start && f.stairs == floor.stairs
    })
}

/// Where `floor` (dressed as view `view` is) hangs candle rings: one of
/// them, one of the panels carved into its walls and one of those set into
/// its floor, each seen from one, two and three cells off down a straight
/// line (`-ring-`, `-wall-slab-`, `-floor-slab-`, then the cells off), and
/// the ring from four as well where a line that long leads to one.
/// Nothing where the stage hangs no rings.
fn come_up_to(name: &str, seed: u64, view: usize, floor: &Floor) -> Vec<View> {
    let Some(theme) = floor.stage.map(|s| s.theme) else {
        return Vec::new();
    };
    let dressed = rig::floor_seed(seed, depth_of(view));
    let plan = rig::plan(floor, dressed, theme);
    let rings: Vec<GridPos> = plan
        .iter()
        .filter(|f| f.kind == Kind::CandleRing)
        .map(|f| f.cell)
        .collect();
    if rings.is_empty() {
        return Vec::new();
    }
    let (walls, floors) = zrpg::depth::panels(floor, dressed, theme, &plan);
    let map = &floor.map;
    let back = |cell: GridPos, dir: Facing, k: i32| (0..k).fold(cell, |p, _| p + dir.back());
    // The first of `targets` (a cell, and the way you face it) with `n`
    // open cells before it in a straight line, none of them the stairs.
    let line = |targets: &[(GridPos, Facing)], n: i32| {
        targets.iter().copied().find(|&(cell, dir)| {
            (1..=n).all(|k| {
                let at = back(cell, dir, k);
                map.is_walkable(at) && map.get(at) != Tile::StairsDown
            }) && reach(map, back(cell, dir, n), dir) >= n
        })
    };
    let every_way = |cells: &[GridPos]| -> Vec<(GridPos, Facing)> {
        cells
            .iter()
            .flat_map(|&c| Facing::ALL.map(|dir| (c, dir)))
            .collect()
    };
    let rings = every_way(&rings);
    let ring = line(&rings, 4)
        .map(|found| (found, 4))
        .or_else(|| line(&rings, 3).map(|found| (found, 3)));
    let mut out = Vec::new();
    for (what, found) in [
        ("ring", ring),
        ("wall-slab", line(&walls, 3).map(|found| (found, 3))),
        (
            "floor-slab",
            line(&every_way(&floors), 3).map(|found| (found, 3)),
        ),
    ] {
        if let Some(((cell, dir), far)) = found {
            out.extend((1..=far).map(|k| {
                View::new(
                    format!("{name}-{what}-{k}"),
                    floor.clone(),
                    back(cell, dir, k),
                    dir,
                )
            }));
        }
    }
    out
}

/// A carved panel of `floor` (`depth::carved_faces`, as the game will dress
/// the floor when it is shown as view `view`), face on from a cell back, or
/// two where one will not do: first one with a torch or candles on its own
/// wall in a cell beside it. The view, and the panel's cell and wall.
fn facing_a_panel(
    name: &str,
    seed: u64,
    view: usize,
    floor: &Floor,
) -> Option<(View, GridPos, Facing)> {
    let theme = floor.stage?.theme;
    let dressed = rig::floor_seed(seed, depth_of(view));
    let plan = rig::plan(floor, dressed, theme);
    let mut faces = zrpg::depth::carved_faces(floor, dressed, theme, &plan);
    // None by the stairs (a stage still on its loop keeps panels there),
    // so every stage's view is the one it has always been.
    faces.retain(|&(p, _)| p != floor.stairs);
    let lit = |&(p, dir): &(GridPos, Facing)| {
        plan.iter().any(|f| {
            matches!(f.kind, Kind::WallTorch | Kind::Candles)
                && f.mount == Mount::Wall(dir)
                && (f.cell == p + dir.left() || f.cell == p + dir.right())
        })
    };
    faces.sort_by_key(|face| !lit(face));
    let map = &floor.map;
    faces.into_iter().find_map(|(cell, dir)| {
        [1, 2].into_iter().find_map(|back| {
            let at = (0..back).fold(cell, |p, _| p + dir.back());
            (map.is_walkable(at) && map.in_sight(at, cell) && map.get(at) != Tile::StairsDown).then(
                || {
                    let view = View::new(format!("{name}-panel"), floor.clone(), at, dir);
                    (view, cell, dir)
                },
            )
        })
    })
}

/// A panel set into the floor of `floor` (`depth::inset_cells`, as the game
/// will dress it when it is shown as view `view`), from the cell before it
/// down its longest line.
fn over_an_inset(name: &str, seed: u64, view: usize, floor: &Floor) -> Option<View> {
    let theme = floor.stage?.theme;
    let dressed = rig::floor_seed(seed, depth_of(view));
    let plan = rig::plan(floor, dressed, theme);
    let map = &floor.map;
    zrpg::depth::inset_cells(floor, dressed, theme, &plan)
        .into_iter()
        .find_map(|cell| {
            let dir = longest(map, cell);
            let at = cell + dir.back();
            (map.is_walkable(at) && map.get(at) != Tile::StairsDown)
                .then(|| View::new(format!("{name}-inset"), floor.clone(), at, dir))
        })
}

/// The blows, pressed at these seconds: a jab, two (left, right), and a
/// string of two jabs and the heavy, each blow allowed as the last one's
/// cooldown runs out.
const JAB: &[f32] = &[1.6];
const TWO_JABS: &[f32] = &[1.2, 1.6];
const STRING: &[f32] = &[0.9, 1.3, 1.7];
/// The gauntlets in `floor`'s longest corridor, a resident (the stage's
/// first kind) a cell ahead, as the module's documentation lists them.
fn gauntlets(name: &str, floor: &Floor) -> Vec<View> {
    let (at, facing) = match walk(name, floor).get(2) {
        Some(v) => (v.at, v.facing),
        None => (floor.start, longest(&floor.map, floor.start)),
    };
    let kind = floor
        .stage
        .and_then(|s| s.theme.kinds().first().copied())
        .unwrap_or(EnemyKind::Zombie);
    // Contact shows 0.1 s after the press; the heavy's sparks ring out
    // after.
    let contact = 0.1 + 1.0 / 60.0;
    let view = |what: &str, resident: bool, fists: Fists| View {
        residents: if resident {
            vec![(kind, at + facing)]
        } else {
            Vec::new()
        },
        fists: Some(fists),
        ..View::new(
            format!("{name}-gauntlets-{what}"),
            floor.clone(),
            at,
            facing,
        )
    };
    let plain = |blows, shots| Fists {
        charged: false,
        blows,
        shots,
    };
    let charged = |blows, shots| Fists {
        charged: true,
        blows,
        shots,
    };
    vec![
        view("rest", true, plain(&[], Shots::At(SHOT_AT))),
        view("runes", true, plain(TWO_JABS, Shots::At(2.2))),
        view("jab", true, plain(JAB, Shots::At(1.6 + contact))),
        view("jab-right", true, plain(TWO_JABS, Shots::At(1.6 + contact))),
        view("heavy", true, plain(STRING, Shots::At(1.7 + contact))),
        view("heavy-after", true, plain(STRING, Shots::At(1.7 + 0.3))),
        view("miss", false, plain(JAB, Shots::At(1.6 + contact))),
        view("psionic", true, charged(&[], Shots::At(SHOT_AT))),
        view("psionic-jab", true, charged(JAB, Shots::At(1.6 + contact))),
        view(
            "psionic-heavy",
            true,
            charged(STRING, Shots::At(1.7 + contact)),
        ),
        view("strip-jab", true, plain(TWO_JABS, Shots::Strip(1.1, 2.2))),
        view("strip-heavy", true, plain(STRING, Shots::Strip(1.6, 2.5))),
        view(
            "strip-psionic",
            true,
            charged(STRING, Shots::Strip(1.6, 2.5)),
        ),
        view("strip-miss", false, plain(JAB, Shots::Strip(1.5, 2.1))),
    ]
}

/// A ceiling lantern of `floor`'s rig (as the game will plan it when the
/// floor is shown as view `view`) from three cells off down a straight
/// line, or two where three will not do.
fn lantern_from_afar(name: &str, seed: u64, view: usize, floor: &Floor) -> Option<View> {
    let theme = floor.stage?.theme;
    let plan = rig::plan(floor, rig::floor_seed(seed, depth_of(view)), theme);
    let map = &floor.map;
    [3, 2].into_iter().find_map(|back| {
        plan.iter()
            .filter(|f| f.kind == Kind::CeilingLantern)
            .find_map(|f| {
                Facing::ALL.into_iter().find_map(|dir| {
                    let at = (0..back).fold(f.cell, |p, _| p + dir.back());
                    (map.is_walkable(at)
                        && reach(map, at, dir) >= back
                        && map.get(at) != Tile::StairsDown)
                        .then(|| View::new(format!("{name}-lantern-far"), floor.clone(), at, dir))
                })
            })
    })
}

/// Where `floor`'s light rig hangs a lantern from the ceiling (as the game
/// will plan it when the floor is shown as view `view`): the stage's first
/// resident standing in the lantern's cell, seen from the cell before it.
fn under_a_lantern(name: &str, seed: u64, view: usize, floor: &Floor) -> Option<View> {
    let theme = floor.stage?.theme;
    let plan = rig::plan(floor, rig::floor_seed(seed, depth_of(view)), theme);
    let map = &floor.map;
    let kind = *theme.kinds().first()?;
    plan.iter()
        .filter(|f| f.kind == Kind::CeilingLantern)
        .find_map(|f| {
            Facing::ALL.into_iter().find_map(|dir| {
                let at = f.cell + dir.back();
                (map.is_walkable(at) && map.in_sight(at, f.cell) && map.get(at) != Tile::StairsDown)
                    .then(|| View {
                        residents: vec![(kind, f.cell)],
                        ..View::new(format!("{name}-fit-under-lantern"), floor.clone(), at, dir)
                    })
            })
        })
}

/// Every kind one cell ahead of you in `floor`'s longest corridor (in the
/// dungeon; elsewhere, down the longest line from the start), standing and
/// held in each wind-up; with `more`, the tall kinds four cells off and
/// three kinds being hit.
fn fit(name: &str, floor: &Floor, more: bool) -> Vec<View> {
    // In a corridor, from its walk's third cell on: the creature a cell
    // ahead stands under the corridor's ribs, with more of it beyond.
    let (at, facing) = match (floor.place, walk(name, floor).get(2)) {
        (Place::Dungeon, Some(v)) => (v.at, v.facing),
        _ => (floor.start, longest(&floor.map, floor.start)),
    };
    let ahead = |n: i32| (0..n).fold(at, |p, _| p + facing);
    let view = |what: String, kind: EnemyKind, cells: i32, pose: Pose| View {
        residents: vec![(kind, ahead(cells))],
        pose,
        ..View::new(format!("{name}-fit-{what}"), floor.clone(), at, facing)
    };
    let label = |kind: EnemyKind| format!("{kind:?}").to_lowercase();
    let mut out = Vec::new();
    for kind in EnemyKind::ALL {
        out.push(view(format!("{}-rest", label(kind)), kind, 1, Pose::Still));
        for clip in 0..3 {
            out.push(view(
                format!("{}-wind{}", label(kind), clip + 1),
                kind,
                1,
                Pose::Winding(clip),
            ));
        }
    }
    if more {
        use EnemyKind::*;
        for kind in [Wraith, DemonKnight, RoyalMummy, SkeletonKnight] {
            if floor.map.in_sight(at, ahead(4)) {
                out.push(view(format!("{}-far", label(kind)), kind, 4, Pose::Still));
            }
        }
        for kind in [Wraith, DemonKnight, SkeletonWarrior] {
            out.push(view(
                format!("{}-hurt", label(kind)),
                kind,
                1,
                Pose::Hurt(false),
            ));
            out.push(view(
                format!("{}-stagger", label(kind)),
                kind,
                1,
                Pose::Hurt(true),
            ));
        }
    }
    out
}

/// The stages' props, where each stage shows them best: its signature
/// from the cell of your way that sees it, a row from its line's start,
/// its vignette, and a wide piece seen as near along its wall as your way
/// sees it, all on one dressing of the stage's first floor (as the game
/// plans its props when it is shown as the first of them).
/// `stages` holds each stage's name, the number of its open view and its
/// first floor.
fn props_views(seed: u64, stages: &[(String, usize, Floor)], out: &mut Vec<View>) {
    for (name, _, floor) in stages {
        let first = out.len();
        let Some(props) = zrpg::props::plan_floor(floor, rig::floor_seed(seed, depth_of(first)))
        else {
            continue;
        };
        for shot in ["signature", "row", "vignette", "wide"] {
            if let Some(view) = props.view(shot) {
                out.push(View {
                    dress_as: Some(first),
                    ..View::new(
                        format!("{name}-{shot}"),
                        floor.clone(),
                        view.at,
                        view.facing,
                    )
                });
            }
        }
    }
}

/// The ruins' judged views. None yet.
fn ruins_views(_out: &mut Vec<View>) {}

/// The dream rooms' judged views. None yet.
fn dream_views(_out: &mut Vec<View>) {}

/// Small life, where it shows. None yet.
fn life_views(_seed: u64, _stages: &[(String, usize, Floor)], _out: &mut Vec<View>) {}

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

/// Facing a corridor's mouth on a room of `floor`'s bays (as the game will
/// plan them when the floor is shown as view `view`): the first whose
/// corridor can be seen into from a cell back in the room, or from the cell
/// before it.
fn facing_a_mouth(name: &str, seed: u64, view: usize, floor: &Floor) -> Option<View> {
    let theme = floor.stage?.theme;
    let dressed = rig::floor_seed(seed, depth_of(view));
    let plan = rig::plan(floor, dressed, theme);
    let bays = zrpg::depth::plan(floor, dressed, theme, &plan);
    let map = &floor.map;
    [1, 0].into_iter().find_map(|back| {
        bays.mouths.iter().find_map(|m| {
            let at = (0..back).fold(m.cell, |p, _| p + m.dir.back());
            (map.is_walkable(at)
                && map.in_sight(at, m.cell + m.dir)
                && map.get(at) != Tile::StairsDown)
                .then(|| View::new(format!("{name}-mouth"), floor.clone(), at, m.dir))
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
        pose: Pose::Still,
        ..View::new(format!("{name}-lived-in"), floor.clone(), at, facing)
    }
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    time: Res<Time>,
    mut book: ResMut<Book>,
    mut run: ResMut<Run>,
    mut leads: ResMut<zrpg::arch::ArchLeadsTo>,
    mut held: ResMut<zrpg::arch::HeldCrossing>,
    mut arrived: ResMut<zrpg::arch::Arrived>,
    mut events: MessageWriter<GameEvent>,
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
        // Its arch leads where the floor's really does, set with the floor.
        leads.0 = view.leads_to.map(|n| (seed, n));
        // A crossing held part way; an arrival come through an arch.
        held.0 = view.crossing;
        arrived.through = view.came_through.then_some((run.run_seed, run.depth));
        run.player.pos = view.at;
        run.player.facing = view.facing;
        info!("lookbook: {name} at {:?} facing {:?}", view.at, view.facing);
    }
    // Residents stand awake but never act; a winding one is held part way
    // through its wind-up, and never strikes. Which blow a creature winds up
    // follows from its number (`enemies.rs`), so that picks the blow.
    let pose = book.views[book.next].1.pose;
    let number_for = |i: usize| match pose {
        Pose::Winding(clip) => (0..64u32)
            .filter(|&id| mix64(id as u64) % 3 == clip as u64)
            .nth(i)
            .unwrap_or(i as u32),
        _ => i as u32,
    };
    run.enemies = book.views[book.next]
        .1
        .residents
        .iter()
        .enumerate()
        .map(|(i, &(kind, at))| {
            let mut enemy = Enemy::of_kind(number_for(i), at, kind);
            enemy.state = match pose {
                Pose::Winding(_) if clock >= WIND_AT => EnemyState::WindUp {
                    left: enemy.stats().wind_up * (1.0 - WIND_HELD),
                },
                _ => EnemyState::Recover { left: 1.0e9 },
            };
            enemy
        })
        .collect();
    let crossed = |t: f32| before < t && clock >= t;
    for id in run.enemies.iter().map(|e| e.id).collect::<Vec<_>>() {
        match pose {
            Pose::Winding(_) if crossed(WIND_AT) => {
                events.write(GameEvent(Event::EnemyWindUp { id }));
            }
            Pose::Hurt(staggered) if crossed(SHOT_AT - HURT_BEFORE) => {
                events.write(GameEvent(Event::EnemyHurt {
                    id,
                    damage: 8,
                    staggered,
                }));
            }
            _ => {}
        }
    }
    run.drops = book.views[book.next]
        .1
        .loot
        .map(|pos| {
            let mut items = zrpg_core::Bag::default();
            items.add(zrpg_core::Item::HealthPotion);
            zrpg_core::Drop {
                pos,
                gold: 12,
                items,
                arrows: 0,
            }
        })
        .into_iter()
        .collect();
    run.flights.clear();
    run.player.hp = run.player.max_hp;
    let fists = book.views[book.next].1.fists;
    if let Some(f) = fists {
        // The gauntlets in hand (the sword carried), lightning fists or
        // not; each blow pressed as a player presses Attack.
        if first {
            run.player.equipment.wear(Gear::Gauntlets);
            run.player.equipment.carry(Gear::Sword);
            run.player.runes = 0;
            run.player.hand = zrpg_core::fists::Hand::Left;
        }
        run.player.blade = if f.charged { 5 } else { 0 };
        // Nothing dies (or levels up) here: only the blows are looked at.
        for e in run.enemies.iter_mut() {
            e.hp = 1000;
        }
        run.pending.clear();
        for &at in f.blows {
            if crossed(at) {
                run.player.attack_cooldown = 0.0;
                run.player.energy = run.player.max_energy;
                let mut buf = Vec::new();
                run.apply(Command::Attack, &mut buf);
                events.write_batch(buf.into_iter().map(GameEvent));
            }
        }
    }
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
    book.frames = if first { 0 } else { book.frames + 1 };
    if first {
        book.strip_from = None;
    }
    let shot_at = book.views[book.next].1.shot_at;
    let shots = fists.map_or(Shots::At(shot_at), |f| f.shots);
    // A strip of the view: its pictures begin at its moment.
    let strip = book.strip.filter(|_| fists.is_none());
    let mut strip_done = true;
    let mut strip_shot = None;
    if let Some((count, every)) = strip {
        if clock >= shot_at && book.strip_from.is_none() {
            book.strip_from = Some(book.frames);
        }
        let since = book.strip_from.map(|from| book.frames - from);
        strip_shot = since
            .filter(|s| s.is_multiple_of(every) && s / every < count)
            .map(|s| format!("{number:02}-{name}-s{:03}", s / every));
        strip_done = since.is_some_and(|s| s > count.saturating_sub(1) * every + 2);
    }
    let shot = match shots {
        _ if strip.is_some() => strip_shot,
        Shots::At(at) => crossed(at).then(|| format!("{number:02}-{name}")),
        Shots::Strip(from, to) => (clock >= from && clock <= to && book.frames.is_multiple_of(2))
            .then(|| {
                format!(
                    "{number:02}-{name}-{:02}",
                    ((clock - from) * 30.0).round() as u32
                )
            }),
    };
    if let (Some(dir), Some(shot)) = (book.shots.clone(), shot) {
        let path = format!("{dir}/{shot}.png");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if clock >= STAY.max(shots.last() + 0.3) && strip_done {
        book.next += 1;
        book.clock = None;
    }
}
