//! The automap fills in as you explore. It shows only what you have seen
//! (cells within a few steps with a clear line of sight), so the unexplored
//! stays dark. Creatures are not on it.
//!
//! Tab (gamepad: a tap of LT) cycles it: a small, faint map in the top-left corner,
//! then the whole map over a dimmed screen, then hidden. The world holds
//! while the whole map is up (see `Hold`), and a hint says how to close it
//! (Esc closes it too). What you have seen of an area is saved with the run
//! (`persist.rs`), and is there when you take it up again.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zrpg_core::rng::mix64;
use zrpg_core::{Facing, Game, GridPos, Map, Tile};

use crate::input::{Action, Actions};
use crate::view::PlayerCamera;
use crate::{Frame, Run};

/// Map pixels per cell (the full-screen map scales this up).
const CELL: u32 = 3;
/// How far you can see to map, in cells.
const SIGHT: i32 = 4;
/// How opaque the corner map and the full-screen map are.
const CORNER_OPACITY: f32 = 0.75;
const FULL_OPACITY: f32 = 0.95;
/// The full-screen map dims the world behind it.
const FULL_BACKDROP: Color = Color::srgba(0.0, 0.0, 0.0, 0.78);
/// Room the full-screen map leaves around it, in canvas pixels (across,
/// down): it may fill 300 x 210 of a 320 x 240 canvas.
const FULL_BORDER: (u32, u32) = (20, 30);
/// Dark floors and pale walls read over both the bright ruins and the
/// dark dungeon.
const FLOOR: [u8; 4] = [18, 14, 10, 150];
const WALL: [u8; 4] = [235, 215, 170, 200];
/// The way on: its cell floor, its arch a bar of one fixed interface
/// colour along its far edge; the sealed arch you came through, a dim notch
/// in the middle of the start's back edge.
const WAY_ON: [u8; 4] = [150, 205, 255, 230];
const SEALED: [u8; 4] = [120, 110, 95, 220];
const YOU: [u8; 4] = [242, 191, 74, 255];

pub struct AutomapPlugin;

impl Plugin for AutomapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Explored>()
            .init_resource::<MapMode>()
            .add_systems(PostStartup, spawn)
            .add_systems(
                Update,
                (cycle, explore, draw).chain().in_set(Frame::Present),
            );
    }
}

/// How the map is shown. Starts hidden; Tab steps through the rest.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapMode {
    #[default]
    Hidden,
    Corner,
    Full,
}

impl MapMode {
    fn next(self) -> MapMode {
        match self {
            MapMode::Hidden => MapMode::Corner,
            MapMode::Corner => MapMode::Full,
            MapMode::Full => MapMode::Hidden,
        }
    }
}

/// Cells seen on the current floor.
#[derive(Resource, Default)]
pub struct Explored {
    floor: Option<(u64, u32)>,
    seen: Vec<bool>,
    /// What the map was last drawn for, to redraw only on change.
    drawn: Option<(GridPos, Facing, usize)>,
}

/// A number for this map: a map with other walls has another.
fn likeness(map: &Map) -> u64 {
    let size = (map.width() as u64) << 32 | map.height() as u64;
    map.positions().fold(mix64(size), |sum, at| {
        mix64(sum.wrapping_add(1 + map.get(at) as u64))
    })
}

impl Explored {
    #[cfg(test)]
    pub(crate) fn of(game: &Game, seen: Vec<bool>) -> Self {
        Explored {
            floor: Some((game.run_seed, game.depth)),
            seen,
            drawn: None,
        }
    }

    /// The cells seen of the area this run is in, if it has any.
    pub(crate) fn seen_in(&self, game: &Game) -> Option<&[bool]> {
        (self.floor == Some((game.run_seed, game.depth))).then_some(&self.seen[..])
    }

    /// The cells seen of the area this run is in, to save beside it: the
    /// map's [`likeness`], then a bit a cell. Nothing if none are.
    pub(crate) fn write(&self, game: &Game) -> Vec<u8> {
        let Some(seen) = self.seen_in(game) else {
            return Vec::new();
        };
        let mut bytes = likeness(&game.floor.map).to_le_bytes().to_vec();
        bytes.extend(seen.chunks(8).map(|cells| {
            (cells.iter().enumerate()).fold(0u8, |byte, (i, &seen)| byte | (seen as u8) << i)
        }));
        bytes
    }

    /// The cells seen, as [`Explored::write`] wrote them beside this run.
    /// Nothing, if it wrote nothing, or if what is there is damaged or of
    /// another map (the area has changed since).
    pub(crate) fn read(bytes: &[u8], game: &Game) -> Self {
        let map = &game.floor.map;
        let cells = (map.width() * map.height()) as usize;
        match bytes.split_first_chunk() {
            Some((of, bits))
                if u64::from_le_bytes(*of) == likeness(map) && bits.len() == cells.div_ceil(8) =>
            {
                Explored {
                    floor: Some((game.run_seed, game.depth)),
                    seen: (0..cells)
                        .map(|i| bits[i / 8] >> (i % 8) & 1 == 1)
                        .collect(),
                    drawn: None,
                }
            }
            _ => Explored::default(),
        }
    }
}

/// The layer the map sits in: clear around the corner map, dimmed behind
/// the full one.
#[derive(Component)]
struct AutomapLayer;
#[derive(Component)]
struct AutomapImage;
/// "TAB to close", under the full map.
#[derive(Component)]
struct CloseHint;

const HINT: Color = Color::srgb(0.62, 0.58, 0.52);

fn spawn(
    mut commands: Commands,
    cams: Query<Entity, With<PlayerCamera>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let image = images.add(blank(1, 1));
    commands
        .spawn((
            AutomapLayer,
            UiTargetCamera(cam),
            // Over the HUD, under the ability picker.
            GlobalZIndex(5),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(Color::NONE),
            Visibility::Hidden,
        ))
        .with_children(|layer| {
            layer.spawn((
                AutomapImage,
                ImageNode::new(image),
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
            ));
            layer
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    bottom: px(3),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        CloseHint,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(7.0),
                            ..default()
                        },
                        TextColor(HINT),
                        Visibility::Hidden,
                    ));
                });
        });
}

/// The hint under the full map, naming the button the player uses.
fn close_hint(pad: bool) -> String {
    format!("{} to close", Action::Map.label(pad))
}

fn blank(w: u32, h: u32) -> Image {
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (w * h * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
}

/// The map button steps the map on, but only a map that can be seen: not
/// from under the level-up cards or the equipment screen, nor once you have
/// fallen. (A press there showed nothing, and the next run, or the screen's
/// closing, could come back to the full map and a world held still.)
fn cycle(
    actions: Res<Actions>,
    run: Res<Run>,
    picker: Res<crate::picker::Picker>,
    sheet: Res<crate::equipment::Sheet>,
    mut mode: ResMut<MapMode>,
) {
    let unseen = !run.player.is_alive() || picker.is_open() || sheet.is_open();
    if actions.just_pressed(Action::Map) && !unseen {
        *mode = mode.next();
    }
}

fn explore(run: Res<Run>, mut explored: ResMut<Explored>) {
    let map = &run.floor.map;
    let floor = Some((run.run_seed, run.depth));
    if explored.floor != floor {
        explored.floor = floor;
        explored.seen = vec![false; (map.width() * map.height()) as usize];
        explored.drawn = None;
    }
    let me = run.player.pos;
    for y in me.y - SIGHT..=me.y + SIGHT {
        for x in me.x - SIGHT..=me.x + SIGHT {
            let p = GridPos::new(x, y);
            if !map.in_bounds(p) || me.manhattan(p) > SIGHT + 1 {
                continue;
            }
            let i = map.index(p);
            if !explored.seen[i] && map.in_sight(me, p) {
                explored.seen[i] = true;
            }
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn draw(
    run: Res<Run>,
    mode: Res<MapMode>,
    canvas: Res<crate::screen::Canvas>,
    hold: crate::Hold,
    actions: Res<Actions>,
    mut explored: ResMut<Explored>,
    mut images: ResMut<Assets<Image>>,
    mut layers: Query<(&mut Visibility, &mut BackgroundColor), With<AutomapLayer>>,
    mut nodes: Query<(&mut ImageNode, &mut Node), With<AutomapImage>>,
    mut hints: Query<(&mut Text, &mut Visibility), (With<CloseHint>, Without<AutomapLayer>)>,
) {
    let (Ok((mut vis, mut backdrop)), Ok((mut image, mut node))) =
        (layers.single_mut(), nodes.single_mut())
    else {
        return;
    };
    let show = *mode != MapMode::Hidden && run.player.is_alive() && !hold.covers_the_view();
    let want = if show {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if *vis != want {
        *vis = want;
    }
    for (mut text, mut hint_vis) in &mut hints {
        let full = show && *mode == MapMode::Full;
        let want = if full {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *hint_vis != want {
            *hint_vis = want;
        }
        let label = close_hint(actions.pad_in_use());
        if full && text.0 != label {
            text.0 = label;
        }
    }
    if !show {
        return;
    }

    // Place it: small in the corner, or as large as fits in the middle of
    // the canvas (in whole pixels per map pixel, so cells stay crisp).
    let map = &run.floor.map;
    let (w, h) = (map.width() as u32 * CELL, map.height() as u32 * CELL);
    let (scale, left, top, opacity, back) = if *mode == MapMode::Full {
        let room = (
            canvas.width.saturating_sub(FULL_BORDER.0),
            canvas.height.saturating_sub(FULL_BORDER.1),
        );
        let k = (room.0 / w).min(room.1 / h).max(1);
        let left = canvas.width.saturating_sub(w * k) / 2;
        let top = canvas.height.saturating_sub(h * k) / 2;
        (k, left, top, FULL_OPACITY, FULL_BACKDROP)
    } else {
        (1, 5, 5, CORNER_OPACITY, Color::NONE)
    };
    if backdrop.0 != back {
        backdrop.0 = back;
    }
    let tint = Color::srgba(1.0, 1.0, 1.0, opacity);
    if image.color != tint {
        image.color = tint;
    }
    let placed = (
        px((w * scale) as f32),
        px((h * scale) as f32),
        px(left as f32),
        px(top as f32),
    );
    if (node.width, node.height, node.left, node.top) != placed {
        (node.width, node.height, node.left, node.top) = placed;
    }

    let p = &run.player;
    let seen_count = explored.seen.iter().filter(|s| **s).count();
    let state = Some((p.pos, p.facing, seen_count));
    if explored.drawn == state {
        return;
    }
    explored.drawn = state;

    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let mut put = |x: i32, y: i32, c: [u8; 4]| {
        if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            pixels[i..i + 4].copy_from_slice(&c);
        }
    };
    let cell = CELL as i32;
    let fill = |at: GridPos, color: [u8; 4], put: &mut dyn FnMut(i32, i32, [u8; 4])| {
        for dy in 0..cell {
            for dx in 0..cell {
                put(at.x * cell + dx, at.y * cell + dy, color);
            }
        }
    };
    for at in map.positions() {
        if explored.seen[map.index(at)] {
            let color = match map.get(at) {
                Tile::Wall => WALL,
                Tile::Floor | Tile::StairsDown => FLOOR,
            };
            fill(at, color, &mut put);
        }
    }
    for (x, y, c) in arch_marks(&run.floor) {
        let at = GridPos::new(x.div_euclid(cell), y.div_euclid(cell));
        if explored.seen[map.index(at)] {
            put(x, y, c);
        }
    }
    // You: a gold cell, with a tick poking out on the side you face.
    fill(p.pos, YOU, &mut put);
    let (fx, fy) = p.facing.delta();
    put(
        p.pos.x * cell + 1 + 2 * fx,
        p.pos.y * cell + 1 + 2 * fy,
        YOU,
    );

    let mut fresh = blank(w, h);
    fresh.data = Some(pixels);
    if let Some(mut img) = images.get_mut(&image.image) {
        *img = fresh;
    }
}

/// The arches on the map, as (pixel x, pixel y, colour): the way on's far
/// row inside its own cell, and the middle pixel of the start's back row.
fn arch_marks(floor: &zrpg_core::Floor) -> Vec<(i32, i32, [u8; 4])> {
    let cell = CELL as i32;
    // The pixels of `at`'s edge toward `dir`, from one end to the other.
    let edge = |at: GridPos, dir: Facing| -> Vec<(i32, i32)> {
        let (x0, y0) = (at.x * cell, at.y * cell);
        (0..cell)
            .map(|k| match dir {
                Facing::North => (x0 + k, y0),
                Facing::South => (x0 + k, y0 + cell - 1),
                Facing::West => (x0, y0 + k),
                Facing::East => (x0 + cell - 1, y0 + k),
            })
            .collect()
    };
    let mut marks: Vec<(i32, i32, [u8; 4])> = edge(floor.stairs, floor.stairs_dir)
        .into_iter()
        .map(|(x, y)| (x, y, WAY_ON))
        .collect();
    if let Some(back) = floor.arrival_arch() {
        let (x, y) = edge(floor.start, back)[(cell / 2) as usize];
        marks.push((x, y, SEALED));
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_on_shows_as_a_lit_edge() {
        let floor = zrpg_core::Floor::for_depth(4, 4, &zrpg_core::GenParams::default());
        let marks = arch_marks(&floor);
        let cell = CELL as i32;
        let way: Vec<_> = marks.iter().filter(|m| m.2 == WAY_ON).collect();
        assert_eq!(way.len(), CELL as usize);
        let (dx, dy) = floor.stairs_dir.delta();
        for &&(x, y, _) in &way {
            // In the way on's own cell, on its far side.
            assert_eq!(
                (x.div_euclid(cell), y.div_euclid(cell)),
                (floor.stairs.x, floor.stairs.y)
            );
            let (cx, cy) = (floor.stairs.x * cell + 1, floor.stairs.y * cell + 1);
            assert_eq!((x - cx) * dx + (y - cy) * dy, 1);
        }
        let sealed: Vec<_> = marks.iter().filter(|m| m.2 == SEALED).collect();
        assert_eq!(sealed.len(), 1);
        let (sx, sy) = (sealed[0].0, sealed[0].1);
        assert_eq!(
            (sx.div_euclid(cell), sy.div_euclid(cell)),
            (floor.start.x, floor.start.y)
        );
        assert_ne!(WAY_ON, YOU);
    }

    #[test]
    fn tab_cycles_corner_full_hidden() {
        let mut m = MapMode::default();
        assert_eq!(m, MapMode::Hidden);
        let mut seen = Vec::new();
        for _ in 0..4 {
            m = m.next();
            seen.push(m);
        }
        assert_eq!(
            seen,
            [
                MapMode::Corner,
                MapMode::Full,
                MapMode::Hidden,
                MapMode::Corner
            ]
        );
    }

    #[test]
    fn the_map_button_does_nothing_to_a_map_that_cannot_be_seen() {
        let mut app = crate::testing::app(crate::testing::corridor(10));
        app.add_systems(Update, cycle.after(crate::picker::drive));
        let mode = |app: &App| *app.world().resource::<MapMode>();
        crate::testing::press(&mut app, &[Action::Map]);
        assert_eq!(mode(&app), MapMode::Corner);
        // Fallen: the map is put away, and the button leaves it be, so the
        // next run does not open on the full map with the world held.
        app.world_mut().resource_mut::<Run>().player.hp = 0;
        crate::testing::press(&mut app, &[Action::Map]);
        assert_eq!(mode(&app), MapMode::Corner);
        // Under the level-up cards likewise.
        let mut g = crate::testing::corridor(10);
        g.pending.push(zrpg_core::Perk::ALL[..3].to_vec());
        let mut app = crate::testing::app(g);
        app.add_systems(Update, cycle.after(crate::picker::drive));
        crate::testing::press(&mut app, &[Action::Map]);
        assert!(app.world().resource::<crate::picker::Picker>().is_open());
        assert_eq!(mode(&app), MapMode::Hidden);
    }

    #[test]
    fn the_full_map_names_its_real_button_and_holds_the_world() {
        // The map is on Tab (M is the sound), LT on a pad.
        assert_eq!(close_hint(false), "TAB to close");
        assert_eq!(close_hint(true), "LT to close");
        // While it is up, nothing moves: not you, not them.
        let mut g = crate::testing::corridor(10);
        let mut zombie = zrpg_core::Enemy::new(1, GridPos::new(6, 1));
        zombie.state = zrpg_core::EnemyState::Chasing;
        g.enemies = vec![zombie];
        let mut app = crate::testing::app(g);
        app.insert_resource(MapMode::Full);
        crate::testing::run_for(&mut app, &[Action::Forward], 2.0);
        let run = app.world().resource::<Run>();
        assert_eq!(run.player.pos, GridPos::new(2, 1));
        assert_eq!(run.enemies[0].pos, GridPos::new(6, 1));
    }

    #[test]
    fn walls_hide_what_is_behind_them() {
        let mut map = Map::filled(9, 3, Tile::Floor);
        map.set(GridPos::new(4, 1), Tile::Wall);
        let me = GridPos::new(2, 1);
        assert!(map.in_sight(me, GridPos::new(3, 1)));
        // The wall itself is seen; the cell beyond it is not.
        assert!(map.in_sight(me, GridPos::new(4, 1)));
        assert!(!map.in_sight(me, GridPos::new(5, 1)));
    }

    /// What `explore` has in the app, as the run's own area has it.
    fn seen(app: &App) -> Vec<bool> {
        let run = app.world().resource::<Run>();
        let explored = app.world().resource::<Explored>();
        explored.seen_in(run).expect("this area's").to_vec()
    }

    fn exploring(game: &Game, explored: Explored) -> App {
        let mut app = App::new();
        app.insert_resource(Run(game.clone()))
            .insert_resource(explored)
            .add_systems(Update, explore);
        app.update();
        app
    }

    #[test]
    fn what_was_seen_comes_back_and_goes_with_the_area() {
        let mut game = Game::new(9);
        let far = game.floor.stairs;
        let cells = game.floor.map.positions().count();
        // Seen from the start, then from the way on.
        let mut app = exploring(&game, Explored::default());
        let at_the_start = seen(&app);
        app.world_mut().resource_mut::<Run>().player.pos = far;
        app.update();
        let both = seen(&app);
        let count = |seen: &[bool]| seen.iter().filter(|s| **s).count();
        assert!(count(&at_the_start) > 0 && count(&both) > count(&at_the_start));
        assert!(count(&both) < cells);

        let saved = app.world().resource::<Explored>().write(&game);
        // Resumed at the start again: all of it is still there.
        let app = exploring(&game, Explored::read(&saved, &game));
        assert_eq!(seen(&app), both);
        // The next area starts dark, whatever was seen of this one.
        let there = app.world().resource::<Explored>();
        game.depth += 1;
        assert_eq!(there.seen_in(&game), None);
        assert!(there.write(&game).is_empty(), "nor is it saved with it");
    }

    #[test]
    fn a_damaged_or_outdated_map_is_forgotten() {
        let mut game = Game::new(9);
        let cells = game.floor.map.positions().count();
        let saved = Explored::of(&game, vec![true; cells]).write(&game);
        let whole = |saved: &[u8], game: &Game| {
            let explored = Explored::read(saved, game);
            explored.seen_in(game).is_some_and(|s| s.len() == cells)
        };
        assert!(whole(&saved, &game));
        for len in 0..saved.len() {
            assert!(!whole(&saved[..len], &game), "cut short: {len}");
        }
        for i in 0..8 {
            let mut bad = saved.clone();
            bad[i] ^= 0x10;
            assert!(!whole(&bad, &game), "another map's: {i}");
        }
        assert!(!whole(&[&saved[..], &[0]].concat(), &game), "too long");
        // The area laid out otherwise by a newer game.
        let at = game.floor.start;
        game.floor.map.set(at, Tile::Wall);
        assert!(!whole(&saved, &game));
    }
}
