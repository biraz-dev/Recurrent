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
pub(crate) struct Room {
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

/// Where an area is: the place, and on a stage's floors the stage's theme.
/// Two floors in a row with the same whereabouts are one place; an arch
/// between different whereabouts leads somewhere new.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whereabouts {
    pub place: Place,
    pub theme: Option<stage::Theme>,
}

/// Where floor `depth` of a run is, without building it (None for depth 0,
/// which is no floor).
pub fn whereabouts(run_seed: u64, depth: u32, params: &GenParams) -> Option<Whereabouts> {
    if depth == 0 {
        return None;
    }
    let place = |place| Whereabouts { place, theme: None };
    Some(match slot(depth, params) {
        Slot::Ruins => place(Place::Ruins),
        Slot::Dream(_) if params.dreams == Dreams::Sanctum => {
            place(Place::Dream(crate::dream::SANCTUM))
        }
        Slot::Dream(n) => place(Place::Dream(crate::dream::pick(run_seed, n))),
        Slot::Generated(d) => Whereabouts {
            place: Place::Dungeon,
            theme: params
                .randomize
                .then(|| stage::stage_for(run_seed, d).theme),
        },
    })
}

/// One dungeon floor.
#[derive(Clone, Debug, PartialEq)]
pub struct Floor {
    pub map: Map,
    /// Where you arrive: on a generated floor, a niche one cell deep with
    /// the sealed arch you came through at your back.
    pub start: GridPos,
    pub start_facing: Facing,
    /// The way on: the cell whose arch leads to the next area.
    pub stairs: GridPos,
    /// The way through its arch: the direction you walk into it. For a
    /// generated floor's pocket it is also the only way in.
    pub stairs_dir: Facing,
    /// Where this floor's enemies start. Never the start, the way on or
    /// (on a generated floor) the cell before it.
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

    /// Where this floor is.
    pub fn whereabouts(&self) -> Whereabouts {
        Whereabouts {
            place: self.place,
            theme: self.stage.map(|s| s.theme),
        }
    }

    /// The face behind the start where the arch you came through stands,
    /// sealed: rock at your back as you arrive. Every floor has one.
    pub fn arrival_arch(&self) -> Option<Facing> {
        let back = self.start_facing.back();
        (!self.map.is_walkable(self.start + back)).then_some(back)
    }

    /// Does the way on stand free (a gate on open ground, as in the ruins,
    /// the dreams or a floor too small for a pocket) rather than at the
    /// back of a generated pocket cut into the rock?
    pub fn way_on_stands_free(&self) -> bool {
        let open = Facing::ALL
            .into_iter()
            .filter(|&d| self.map.is_walkable(self.stairs + d))
            .count();
        !(self.place == Place::Dungeon
            && !self.map.is_walkable(self.stairs + self.stairs_dir)
            && open == 1)
    }
}

/// A generated floor: rooms joined by corridors (see [`carve`]); then you
/// arrive in a niche cut into the first room's wall, and the way on is a
/// pocket cut into the rock at the far end of the floor, picked for the
/// longest straight approach. Neither cut draws on the RNG, so the rooms,
/// the corridors and the spawns' draws are as they always were.
pub fn generate(seed: u64, params: &GenParams) -> Floor {
    let (mut map, rooms, mut rng) = carve(seed, params);

    let (start, start_facing) = arrival(&mut map, &rooms);
    let (stairs, stairs_dir) = match way_on_pocket(&map, start) {
        Some(found) => found,
        // Tiny maps only: the far cell, standing free.
        None => {
            let stairs = farthest_cell(&map, start);
            (stairs, approach_dir(&map, start, stairs))
        }
    };
    map.set(stairs, Tile::StairsDown);
    let mouth = stairs + stairs_dir.back();
    let enemy_spawns = pick_enemy_spawns(&map, &mut rng, start, &[stairs, mouth], params.enemies);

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

/// The rooms and corridors of a generated floor, and the RNG as they leave
/// it.
pub(crate) fn carve(seed: u64, params: &GenParams) -> (Map, Vec<Room>, Rng) {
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

    (map, rooms, rng)
}

/// How many walkable cells lie straight on from `from` (not counting it).
fn line(map: &Map, from: GridPos, dir: Facing) -> i32 {
    let mut p = from + dir;
    let mut n = 0;
    while map.is_walkable(p) {
        n += 1;
        p = p + dir;
    }
    n
}

/// A rock cell off the outer ring with exactly one walkable neighbour (its
/// mouth): the way from the mouth into it.
fn pocket(map: &Map, a: GridPos) -> Option<Facing> {
    let inside = a.x > 0 && a.y > 0 && a.x < map.width() - 1 && a.y < map.height() - 1;
    if !inside || map.is_walkable(a) {
        return None;
    }
    let mut open = Facing::ALL.into_iter().filter(|&d| map.is_walkable(a + d));
    let to_mouth = open.next()?;
    open.next().is_none().then_some(to_mouth.back())
}

/// Where you arrive: a niche cut into the first room's wall, its mouth in
/// the room, looking out down the longest line; or, failing that, a cell
/// of the room with rock behind it; or the nearest niche outside it.
fn arrival(map: &mut Map, rooms: &[Room]) -> (GridPos, Facing) {
    let room = rooms[0];
    let centre = room.center();
    let in_room = |p: GridPos| {
        p.x >= room.x && p.x < room.x + room.w && p.y >= room.y && p.y < room.y + room.h
    };
    let niche = map
        .positions()
        .filter_map(|a| pocket(map, a).map(|dir| (a, dir.back())))
        .filter(|&(a, facing)| in_room(a + facing))
        .max_by_key(|&(a, facing)| {
            (
                line(map, a, facing),
                -(a + facing).manhattan(centre),
                -a.y,
                -a.x,
                -(facing as i32),
            )
        });
    if let Some((a, facing)) = niche {
        map.set(a, Tile::Floor);
        return (a, facing);
    }
    let backed = map
        .positions()
        .filter(|&p| in_room(p))
        .flat_map(|p| Facing::ALL.into_iter().map(move |f| (p, f)))
        .filter(|&(p, f)| !map.is_walkable(p + f.back()) && map.can_step(p, f))
        .max_by_key(|&(p, f)| {
            (
                line(map, p, f),
                -p.manhattan(centre),
                -(f as i32),
                -p.y,
                -p.x,
            )
        });
    if let Some(found) = backed {
        return found;
    }
    // Corridors have opened every side of the room (about one floor in
    // 50,000): the nearest niche to it instead, so an arch still stands at
    // your back. Its centre only on a map with no rock to cut.
    let nearest = map
        .positions()
        .filter_map(|a| pocket(map, a).map(|dir| (a, dir.back())))
        .min_by_key(|&(a, facing)| {
            (
                (a + facing).manhattan(centre),
                -line(map, a, facing),
                a.y,
                a.x,
                facing as i32,
            )
        });
    let Some((a, facing)) = nearest else {
        return (centre, most_open_facing(map, centre));
    };
    map.set(a, Tile::Floor);
    (a, facing)
}

/// The way on: a pocket at the far end of the floor from `start`, with
/// solid rock behind it and on both sides of the rock behind it (so nothing
/// walkable lies diagonally behind the arch), picked for the longest
/// straight approach. None on maps too small for one.
fn way_on_pocket(map: &Map, start: GridPos) -> Option<(GridPos, Facing)> {
    let dist = map.distances(start);
    let candidates: Vec<(GridPos, Facing, u32)> = map
        .positions()
        .filter(|&a| a.manhattan(start) > 1)
        .filter_map(|a| pocket(map, a).map(|dir| (a, dir)))
        .filter(|&(a, dir)| {
            let behind = a + dir;
            !map.is_walkable(behind + dir.left()) && !map.is_walkable(behind + dir.right())
        })
        .filter_map(|(a, dir)| {
            let mouth = a + dir.back();
            let d = dist[map.index(mouth)]?;
            (mouth != start).then_some((a, dir, d))
        })
        .collect();
    let far = candidates.iter().map(|c| c.2).max()?;
    candidates
        .into_iter()
        .filter(|c| c.2 + 1 >= far)
        .max_by_key(|&(a, dir, d)| {
            (
                line(map, a, dir.back()).min(6),
                d,
                -a.y,
                -a.x,
                -(dir as i32),
            )
        })
        .map(|(a, dir, _)| (a, dir))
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
    kept_clear: &[GridPos],
    count: usize,
) -> Vec<GridPos> {
    const MIN_DISTANCE: u32 = 4;
    let dist = map.distances(start);
    let mut candidates: Vec<(u32, GridPos)> = map
        .positions()
        .filter(|&p| p != start && !kept_clear.contains(&p))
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

    #[test]
    fn a_room_open_on_every_side_still_has_an_arch_at_your_back() {
        // Floors whose first room the corridors opened all round.
        for (run, depth) in [(4865u64, 21), (5064, 24), (9911, 20), (2724, 13)] {
            let seed = run.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let f = Floor::for_depth(seed, depth, &GenParams::default());
            assert!(f.arrival_arch().is_some(), "run {run}, depth {depth}");
            assert!(f.map.can_step(f.start, f.start_facing));
            assert!(f.map.distances(f.start)[f.map.index(f.stairs)].is_some());
        }
    }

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
                "seed {seed}: the way on entered from a wall"
            );
            assert_eq!(f.arrival_arch(), Some(f.start_facing.back()), "seed {seed}");
            let behind = f.stairs + f.stairs_dir;
            for rock in [
                behind,
                behind + f.stairs_dir.left(),
                behind + f.stairs_dir.right(),
            ] {
                assert!(!m.is_walkable(rock), "seed {seed}: open behind the way on");
            }
            assert!(!f.way_on_stands_free(), "seed {seed}: no pocket");
            for &e in &f.enemy_spawns {
                assert!(
                    m.is_walkable(e) && e != f.start && e != f.stairs && e != entry,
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
    /// arches (with the stairs they had counted walkable): rooms, corridors
    /// and the RNG stream through them. `carve` must give them still.
    const WALKABLE_BEFORE_THE_ARCHES: u64 = 0xa6b9_2731_e650_41a0;

    #[test]
    fn the_walkable_maps_are_as_they_were() {
        let digest = walkable_digest(pinned_floors().map(|(s, p)| carve(s, &p).0));
        std::println!("walkable digest: {digest:#018x}");
        assert_eq!(digest, WALKABLE_BEFORE_THE_ARCHES);
    }

    /// Every game floor of 300 runs (depths 2-39, as the stages size them).
    fn game_floors() -> impl Iterator<Item = Floor> {
        pinned_floors().take(300 * 38).map(|(s, p)| generate(s, &p))
    }

    #[test]
    fn the_floor_is_carved_as_before_but_for_its_niche_and_its_way_on() {
        for (seed, p) in pinned_floors() {
            let (before, ..) = carve(seed, &p);
            let f = generate(seed, &p);
            for q in f.map.positions() {
                let (was, now) = (before.get(q), f.map.get(q));
                if before.is_walkable(q) {
                    assert!(f.map.is_walkable(q), "{seed}: {q:?} walled up");
                }
                if q == f.stairs {
                    // Cut into the rock, unless the map was too small.
                    assert!(was == Tile::Wall || f.way_on_stands_free(), "{seed}");
                    continue;
                }
                if q == f.start && was == Tile::Wall {
                    continue;
                }
                assert_eq!(was, now, "{seed}: {q:?} changed");
            }
        }
    }

    #[test]
    fn every_floor_arrives_with_rock_behind_and_room_ahead() {
        let mut floors: Vec<Floor> = Vec::new();
        for run in 0..50u64 {
            for dreams in [Dreams::Off, Dreams::Sanctum, Dreams::Interludes] {
                for randomize in [true, false] {
                    let params = GenParams {
                        dreams,
                        randomize,
                        ..GenParams::default()
                    };
                    floors.extend((2..=60).map(|d| Floor::for_depth(run, d, &params)));
                }
            }
        }
        floors.push(crate::ruins::floor());
        floors.extend((0..crate::dream::count() as u8).map(crate::dream::floor));
        for f in &floors {
            assert!(f.arrival_arch().is_some(), "{:?} at {:?}", f.place, f.start);
            assert!(f.map.can_step(f.start, f.start_facing), "{:?}", f.place);
        }
    }

    #[test]
    fn the_way_on_sits_in_a_pocket() {
        for f in game_floors() {
            let m = &f.map;
            let open: Vec<Facing> = Facing::ALL
                .into_iter()
                .filter(|&d| m.is_walkable(f.stairs + d))
                .collect();
            assert_eq!(open, [f.stairs_dir.back()]);
            let behind = f.stairs + f.stairs_dir;
            assert!(!m.is_walkable(behind));
            assert!(!m.is_walkable(behind + f.stairs_dir.left()));
            assert!(!m.is_walkable(behind + f.stairs_dir.right()));
            let s = f.stairs;
            assert!(s.x > 0 && s.y > 0 && s.x < m.width() - 1 && s.y < m.height() - 1);
            let mouth = s + f.stairs_dir.back();
            assert!(!f.enemy_spawns.iter().any(|&e| e == s || e == mouth));
        }
    }

    #[test]
    fn the_way_on_ends_a_long_line_most_of_the_time() {
        let (mut long, mut all) = (0, 0);
        for f in game_floors() {
            all += 1;
            if line(&f.map, f.stairs, f.stairs_dir.back()) >= 3 {
                long += 1;
            }
        }
        std::println!("{long} of {all} ways on end a line of three or more");
        assert!(long * 10 >= all * 8, "{long} of {all}");
    }

    #[test]
    fn whereabouts_match_the_floors() {
        for run in 0..50u64 {
            for dreams in [Dreams::Off, Dreams::Sanctum, Dreams::Interludes] {
                for (randomize, ruins) in [(true, true), (false, true), (true, false)] {
                    let params = GenParams {
                        dreams,
                        randomize,
                        ruins_entrance: ruins,
                        ..GenParams::default()
                    };
                    assert_eq!(whereabouts(run, 0, &params), None);
                    for d in 1..=60 {
                        assert_eq!(
                            whereabouts(run, d, &params),
                            Some(Floor::for_depth(run, d, &params).whereabouts()),
                            "run {run} floor {d}"
                        );
                    }
                }
            }
        }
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
