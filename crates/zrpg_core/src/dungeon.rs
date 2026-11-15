//! Seeded floor generator: small rectangular rooms joined by L-shaped
//! corridors. Every room is linked to the one before it, so the whole floor
//! is always connected.

use alloc::vec::Vec;

use crate::grid::{Facing, GridPos};
use crate::map::{Map, Tile};
use crate::rng::{Rng, mix64};
use crate::stage::{self, Stage};

#[derive(Clone, Copy, Debug)]
pub struct GenParams {
    /// Total size including the outer wall ring.
    pub width: i32,
    pub height: i32,
    pub max_rooms: usize,
    pub room_min: i32,
    pub room_max: i32,
    pub enemies: usize,
    /// Start the run in the sandstone ruins (see `ruins.rs`) instead of a
    /// generated floor.
    pub ruins_entrance: bool,
    /// Which dream floors the run passes through (see `dream.rs`).
    pub dreams: Dreams,
    /// Vary each floor's size and population with depth, and group floors
    /// into themed stages (see `stage.rs`).
    pub randomize: bool,
}

impl Default for GenParams {
    fn default() -> Self {
        Self {
            width: 12,
            height: 12,
            max_rooms: 5,
            room_min: 2,
            room_max: 4,
            enemies: 1,
            ruins_entrance: true,
            dreams: Dreams::Interludes,
            randomize: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Room {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Room {
    fn center(&self) -> GridPos {
        GridPos::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    /// Overlap test with a one-cell gap so rooms keep a wall between them.
    fn touches(&self, o: &Room) -> bool {
        self.x - 1 < o.x + o.w
            && o.x - 1 < self.x + self.w
            && self.y - 1 < o.y + o.h
            && o.y - 1 < self.y + self.h
    }
}

/// Which dream floors a run passes through. Runs keep the arrangement they
/// were saved with, so their floors keep their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dreams {
    /// None: runs saved before dreamscapes.
    Off,
    /// The Mindglass Sanctum on floor 2, and no other: runs saved while it
    /// was the only one.
    Sanctum,
    /// A dream on floor 2 and between every two stages, each drawn for the
    /// run.
    Interludes,
}

impl Dreams {
    pub fn to_byte(self) -> u8 {
        match self {
            Dreams::Off => 0,
            Dreams::Sanctum => 1,
            Dreams::Interludes => 2,
        }
    }

    pub fn from_byte(b: u8) -> Option<Dreams> {
        [Dreams::Off, Dreams::Sanctum, Dreams::Interludes]
            .get(b as usize)
            .copied()
    }
}

/// What floor `depth` of a run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Ruins,
    /// A run's `n`th dream (0 on floor 2).
    Dream(u32),
    /// A generated floor, numbered as it would be with no dreams.
    Generated(u32),
}

/// How a run's floors fall: the ruins first (with `ruins_entrance`); then,
/// with interludes, a dream every fifth floor from 2, one between every two
/// four-floor stages; generated floors fill the rest, keeping the numbers
/// (and so the stages) they would have had without the dreams.
pub fn slot(depth: u32, params: &GenParams) -> Slot {
    if depth == 1 && params.ruins_entrance {
        return Slot::Ruins;
    }
    match params.dreams {
        Dreams::Off => Slot::Generated(depth),
        Dreams::Sanctum if depth == 2 => Slot::Dream(0),
        Dreams::Sanctum => Slot::Generated(if depth > 2 { depth - 1 } else { depth }),
        Dreams::Interludes if depth < 2 => Slot::Generated(depth),
        Dreams::Interludes => {
            let k = depth - 2;
            if k.is_multiple_of(stage::FLOORS_PER_STAGE + 1) {
                Slot::Dream(k / (stage::FLOORS_PER_STAGE + 1))
            } else {
                Slot::Generated(depth - (k / (stage::FLOORS_PER_STAGE + 1) + 1))
            }
        }
    }
}

/// Where a floor is: the front-end dresses each differently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Dungeon,
    Ruins,
    /// A dream floor (see `dream.rs`).
    Dream(crate::dream::DreamId),
}

/// One dungeon floor.
#[derive(Clone, Debug)]
pub struct Floor {
    pub map: Map,
    pub start: GridPos,
    pub start_facing: Facing,
    pub stairs: GridPos,
    /// The way the steps lead down: the direction you face when walking onto
    /// them from the side nearest the start.
    pub stairs_dir: Facing,
    /// Where this floor's enemies start. Never the start or stairs cell.
    pub enemy_spawns: Vec<GridPos>,
    pub place: Place,
    /// The stage this floor belongs to (generated floors of a randomized run).
    pub stage: Option<Stage>,
}

impl Floor {
    /// Floor `depth` of the run identified by `run_seed`. Same inputs, same
    /// floor. See [`slot`] for which floors are the ruins and the dreams.
    pub fn for_depth(run_seed: u64, depth: u32, params: &GenParams) -> Floor {
        let depth = match slot(depth, params) {
            Slot::Ruins => return crate::ruins::floor(),
            Slot::Dream(_) if params.dreams == Dreams::Sanctum => return crate::dream::sanctum(),
            Slot::Dream(n) => return crate::dream::floor(crate::dream::pick(run_seed, n)),
            Slot::Generated(d) => d,
        };
        let seed = mix64(run_seed ^ mix64(depth as u64 + 1));
        if !params.randomize {
            return generate(seed, params);
        }
        let mut floor = generate(seed, &stage::params_for(params, run_seed, depth));
        floor.stage = Some(stage::stage_for(run_seed, depth));
        floor
    }
}

pub fn generate(seed: u64, params: &GenParams) -> Floor {
    assert!(params.width >= 5 && params.height >= 5, "map too small");
    let mut rng = Rng::new(seed);
    let mut map = Map::filled(params.width, params.height, Tile::Wall);

    let rooms = place_rooms(&mut rng, params);
    for room in &rooms {
        for y in room.y..room.y + room.h {
            for x in room.x..room.x + room.w {
                map.set(GridPos::new(x, y), Tile::Floor);
            }
        }
    }
    for pair in rooms.windows(2) {
        carve_corridor(&mut map, &mut rng, pair[0].center(), pair[1].center());
    }
    // An occasional extra link makes loops, so floors aren't pure trees.
    if rooms.len() > 2 && rng.chance(50) {
        let a = rng.range(0, rooms.len() as i32 - 1) as usize;
        let b = rng.range(0, rooms.len() as i32 - 1) as usize;
        if a != b {
            carve_corridor(&mut map, &mut rng, rooms[a].center(), rooms[b].center());
        }
    }

    let start = rooms[0].center();
    let stairs = farthest_cell(&map, start);
    map.set(stairs, Tile::StairsDown);
    let stairs_dir = approach_dir(&map, start, stairs);
    let start_facing = most_open_facing(&map, start);
    let enemy_spawns = pick_enemy_spawns(&map, &mut rng, start, stairs, params.enemies);

    Floor {
        map,
        start,
        start_facing,
        stairs,
        stairs_dir,
        enemy_spawns,
        place: Place::Dungeon,
        stage: None,
    }
}

fn place_rooms(rng: &mut Rng, p: &GenParams) -> Vec<Room> {
    let mut rooms: Vec<Room> = Vec::new();
    for _ in 0..p.max_rooms * 8 {
        if rooms.len() >= p.max_rooms {
            break;
        }
        let w = rng.range(p.room_min, p.room_max.min(p.width - 2));
        let h = rng.range(p.room_min, p.room_max.min(p.height - 2));
        let room = Room {
            x: rng.range(1, p.width - 1 - w),
            y: rng.range(1, p.height - 1 - h),
            w,
            h,
        };
        if rooms.iter().all(|r| !r.touches(&room)) {
            rooms.push(room);
        }
    }
    // The first attempt always fits on an empty map, so `rooms` is never
    // empty; with a single room add a second one so there is somewhere to go.
    if rooms.len() == 1 {
        let r = rooms[0];
        let x = if r.x > p.width / 2 { 1 } else { p.width - 2 };
        let y = if r.y > p.height / 2 { 1 } else { p.height - 2 };
        rooms.push(Room { x, y, w: 1, h: 1 });
    }
    rooms
}

fn carve_corridor(map: &mut Map, rng: &mut Rng, a: GridPos, b: GridPos) {
    let horizontal_first = rng.chance(50);
    let corner = if horizontal_first {
        GridPos::new(b.x, a.y)
    } else {
        GridPos::new(a.x, b.y)
    };
    carve_line(map, a, corner);
    carve_line(map, corner, b);
}

fn carve_line(map: &mut Map, a: GridPos, b: GridPos) {
    let (dx, dy) = ((b.x - a.x).signum(), (b.y - a.y).signum());
    let mut p = a;
    loop {
        if map.get(p) == Tile::Wall {
            map.set(p, Tile::Floor);
        }
        if p == b {
            break;
        }
        p = GridPos::new(p.x + dx, p.y + dy);
    }
}

fn farthest_cell(map: &Map, from: GridPos) -> GridPos {
    let dist = map.distances(from);
    map.positions()
        .filter_map(|p| dist[map.index(p)].map(|d| (d, p)))
        .max_by_key(|&(d, p)| (d, -p.y, -p.x))
        .map(|(_, p)| p)
        .unwrap_or(from)
}

/// Direction of travel when entering `to` from its neighbour closest to `from`.
fn approach_dir(map: &Map, from: GridPos, to: GridPos) -> Facing {
    let dist = map.distances(from);
    Facing::ALL
        .into_iter()
        .filter_map(|d| dist[map.index(to + d.back())].map(|n| (n, d)))
        .min_by_key(|&(n, d)| (n, d as i32))
        .map(|(_, d)| d)
        .unwrap_or_default()
}

/// Spawn cells a fair walk from the start: the player gets a moment to
/// look around before anything arrives.
fn pick_enemy_spawns(
    map: &Map,
    rng: &mut Rng,
    start: GridPos,
    stairs: GridPos,
    count: usize,
) -> Vec<GridPos> {
    const MIN_DISTANCE: u32 = 4;
    let dist = map.distances(start);
    let mut candidates: Vec<(u32, GridPos)> = map
        .positions()
        .filter(|&p| p != start && p != stairs)
        .filter_map(|p| dist[map.index(p)].map(|d| (d, p)))
        .collect();
    let far: Vec<GridPos> = candidates
        .iter()
        .filter(|(d, _)| *d >= MIN_DISTANCE)
        .map(|&(_, p)| p)
        .collect();
    // Tiny floors: fall back to the farthest cells available.
    let mut pool = if far.len() >= count {
        far
    } else {
        candidates.sort_by_key(|&(d, _)| core::cmp::Reverse(d));
        candidates.into_iter().map(|(_, p)| p).collect()
    };
    let mut spawns = Vec::new();
    while spawns.len() < count && !pool.is_empty() {
        let i = rng.range(0, pool.len() as i32 - 1) as usize;
        spawns.push(pool.swap_remove(i));
    }
    spawns
}

/// The facing with the longest clear line of sight: a nice first view.
fn most_open_facing(map: &Map, from: GridPos) -> Facing {
    let sight = |dir: Facing| {
        let mut p = from + dir;
        let mut n = 0;
        while map.is_walkable(p) {
            n += 1;
            p = p + dir;
        }
        n
    };
    Facing::ALL
        .into_iter()
        .max_by_key(|&d| (sight(d), -(d as i32)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walkable_count(map: &Map) -> usize {
        map.positions().filter(|&p| map.is_walkable(p)).count()
    }

    #[test]
    fn floors_are_connected_and_sealed() {
        let params = GenParams::default();
        for seed in 0..2000u64 {
            let f = generate(seed, &params);
            let m = &f.map;
            assert_eq!((m.width(), m.height()), (12, 12));
            // Outer ring is solid.
            for p in m.positions() {
                if p.x == 0 || p.y == 0 || p.x == m.width() - 1 || p.y == m.height() - 1 {
                    assert_eq!(m.get(p), Tile::Wall, "seed {seed}: hole in border at {p:?}");
                }
            }
            // Every walkable cell is reachable from the start.
            let dist = m.distances(f.start);
            let reachable = dist.iter().filter(|d| d.is_some()).count();
            assert_eq!(
                reachable,
                walkable_count(m),
                "seed {seed}: disconnected floor"
            );
            assert_eq!(m.get(f.stairs), Tile::StairsDown);
            assert_ne!(f.start, f.stairs, "seed {seed}");
            assert!(
                m.is_walkable(f.start + f.start_facing),
                "seed {seed}: facing a wall"
            );
            assert!(walkable_count(m) >= 8, "seed {seed}: floor too cramped");
            assert_eq!(f.enemy_spawns.len(), 1, "seed {seed}");
            let entry = f.stairs + f.stairs_dir.back();
            assert!(
                m.is_walkable(entry),
                "seed {seed}: stairs entered from a wall"
            );
            for &e in &f.enemy_spawns {
                assert!(
                    m.is_walkable(e) && e != f.start && e != f.stairs,
                    "seed {seed}"
                );
                assert!(
                    dist[m.index(e)].unwrap() >= 4,
                    "seed {seed}: enemy spawns too close"
                );
            }
        }
    }

    /// FNV-1a 64 over the walkable bitmaps of `maps`.
    pub(crate) fn walkable_digest(maps: impl Iterator<Item = Map>) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |b: u8| {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        for m in maps {
            eat(m.width() as u8);
            eat(m.height() as u8);
            for p in m.positions() {
                eat(m.get(p).is_walkable() as u8);
            }
        }
        h
    }

    /// The generated floors the digest covers: 300 runs' generated floors 2
    /// to 39 (as `for_depth` makes `Slot::Generated(d)`), and 2000 floors
    /// at the default size.
    pub(crate) fn pinned_floors() -> impl Iterator<Item = (u64, GenParams)> {
        let base = GenParams::default();
        let runs = (0..300u64).flat_map(move |run| {
            (2..=39u32).map(move |d| {
                let seed = mix64(run ^ mix64(d as u64 + 1));
                (seed, stage::params_for(&base, run, d))
            })
        });
        runs.chain((0..2000u64).map(move |s| (s, base)))
    }

    /// The walkable maps of every floor in [`pinned_floors`] before the
    /// arches: rooms, corridors and the RNG stream through them. Taken by
    /// running this test once with 0 and copying the printed value.
    const WALKABLE_BEFORE_THE_ARCHES: u64 = 0xa6b9_2731_e650_41a0;

    #[test]
    fn the_walkable_maps_are_as_they_were() {
        let digest = walkable_digest(pinned_floors().map(|(s, p)| generate(s, &p).map));
        std::println!("walkable digest: {digest:#018x}");
        assert_eq!(digest, WALKABLE_BEFORE_THE_ARCHES);
    }

    #[test]
    fn same_seed_same_floor() {
        let p = GenParams::default();
        let (a, b) = (Floor::for_depth(99, 3, &p), Floor::for_depth(99, 3, &p));
        assert_eq!(a.start, b.start);
        assert_eq!(a.stairs, b.stairs);
        assert!(a.map.positions().all(|q| a.map.get(q) == b.map.get(q)));
    }

    #[test]
    fn depths_differ() {
        let p = GenParams::default();
        let a = Floor::for_depth(1, 1, &p);
        let b = Floor::for_depth(1, 2, &p);
        assert!(a.map.positions().any(|q| a.map.get(q) != b.map.get(q)));
    }

    #[test]
    fn other_sizes_work() {
        for (w, h) in [(5, 5), (8, 20), (32, 32)] {
            let params = GenParams {
                width: w,
                height: h,
                ..GenParams::default()
            };
            for seed in 0..200 {
                let f = generate(seed, &params);
                let dist = f.map.distances(f.start);
                assert!(dist[f.map.index(f.stairs)].is_some());
            }
        }
    }
}
