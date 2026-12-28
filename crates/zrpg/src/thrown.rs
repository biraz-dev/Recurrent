//! What walks in a room throws its own shadow from the room's lamp, drawn.
//!
//! The web has room for one shadow cube, and one lamp's map cannot follow
//! every creature under every lamp. So wherever that one real shadow does
//! not fall, a creature's shadow from a lamp is drawn, as the props' are
//! (`prop_view.rs`): a card lying on the floor that carries
//! the creature's own sheet as its cut-out, in one tone of black, from
//! its feet away from the lamp that lights it most. It shows the frame
//! the creature shows, follows it by transform, and is cut where the
//! floor ends (a stair's drop); at a wall's foot it climbs the wall on a
//! second card, folded up from the first.
//!
//! The real shadow comes first: what stands in the light of the lamp
//! that holds the cube (`shadows.rs`) has its real shadow from it, and
//! beside a real shadow none is drawn, from any lamp ([`real`]); the
//! drawn one stands in past that light's end, wherever the cube's lamp
//! does not reach. The torch in your hand keeps its own map.
//!
//! What hovers throws nothing. Nothing here costs a map, a pass or a
//! program: the shapes are drawn as the props' are (the same kind of
//! mesh, the same material but for its picture), two small cards each.
//!
//! `ZRPG_SHADOWS=0`: none of this is made.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::light::NotShadowCaster;
use bevy::math::Affine2;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use zrpg_core::{GridPos, Map, Tile};

use crate::contact::ContactShadow;
use crate::level::{GroundHeights, smoothstep};
use crate::view::PlayerCamera;

/// How dark the shape is where it is whole (the alpha of black, as the
/// props' shapes are: the flags under it stay about two thirds as bright
/// to the eye).
const DARK: f32 = 0.6;
/// It fades in steps toward its far end: (how far down its length a band
/// ends, how much of its dark the band keeps).
const BANDS: [(f32, f32); 4] = [(0.5, 1.0), (0.7, 0.78), (0.86, 0.56), (1.0, 0.34)];
/// It is this much wider at its far end than at the feet.
const SPREAD: f32 = 1.2;
/// It starts this far behind the feet (toward the lamp), so no gap shows
/// between the soles and their shadow.
const BACK: f32 = 0.02;
/// It lies this far over the floor: with the props' shapes, under the
/// pools of shade.
const LIFT: f32 = crate::prop_view::SHADOW_LIFT + 0.0006;
/// Its place among blended things: the props' shapes' own.
const FIRST: f32 = crate::prop_view::SHADOWS_FIRST + 10.0;
/// How long it lies, of the body's height: nothing right under a lamp,
/// never longer than `LONG` (a low lamp far off); shorter than `SLIGHT`
/// it is going, and at `NONE` gone (the pool of shade is all there is: a
/// picture pressed that short is a line, not the creature's shape).
const LONG: f32 = 1.3;
const SLIGHT: f32 = 0.75;
const NONE: f32 = 0.45;
/// A lamp throws from this far above the share of the body that counts
/// (`BODY` of its height), and never from lower than `LOW` above it.
const BODY: f32 = 0.6;
const LOW: f32 = 0.15;
/// A lamp's shadows reach a little past its light (the engine cuts a
/// lamp's light off at a cell or three, sooner than the eye expects of a
/// flame in plain sight): this much further, within these bounds. The
/// shadow is whole within `WHOLE_WITHIN` of that reach, and gone at it.
const PAST_LIGHT: f32 = 2.0;
const REACH: (f32, f32) = (2.5, 4.5);
const WHOLE_WITHIN: f32 = 0.45;
/// Up a wall it climbs no higher than this, stands this far off the
/// stone, and only where it meets the wall squarely enough (the cosine
/// of the angle between its line and the wall's).
const CLIMB: f32 = 0.8;
const OFF: f32 = 0.012;
const SQUARE: f32 = 0.4;
/// Up a wall it shows as much of its card's width as has stone behind
/// it: the whole of it, or one of these narrower shares about its middle
/// (the body is the card's middle third), or nothing.
const BACKED: [f32; 4] = [1.0, 0.72, 0.54, 0.4];
/// Its dark goes in this many steps (a material changes only at a step).
const STEPS: f32 = 5.0;
/// A cut or a fold moves in steps of this share of the shape's length (a
/// material changes only at a step).
const CUT_STEPS: f32 = 48.0;
/// A creature's lamp is weighed again this often (and when it steps into
/// another cell), not every frame.
const WEIGH_EVERY: f32 = 0.3;
/// Handed from one lamp to another, its shadow swings round at this rate
/// (a share of the way a second), and comes and goes at this one.
const SWING: f32 = 6.0;
const COME: f32 = 4.0;
/// Creatures further than this from the eye throw no drawn shadow (the
/// haze has them).
const FAR: f32 = 9.0;
/// How finely the floor under a shadow is walked, in cells.
const WALK: f32 = 0.0625;
/// The lamp that holds the shadow cube throws a creature's real shadow
/// whole within the first share of its light's range and none past the
/// second ([`real`]).
const REAL: (f32, f32) = (0.6, 0.9);

/// A lamp of the place a drawn shadow may be thrown from.
#[derive(Component, Clone, Copy, Debug)]
pub struct Source {
    /// The cell it burns in.
    pub cell: GridPos,
    /// How bright it burns before it flickers, and how far its light
    /// reaches.
    pub lumens: f32,
    pub range: f32,
}

impl Source {
    /// How far its shadows reach.
    fn reach(&self) -> f32 {
        (self.range + PAST_LIGHT).clamp(REACH.0, REACH.1)
    }
}

/// How much of a creature's shadow the lamp that holds the shadow cube
/// throws for real, a creature `far` from it and its light reaching
/// `range`: all of it well inside that light, none toward its end (where
/// the light is too faint for a shadow to show, and the drawn one stands
/// in).
pub fn real(range: f32, far: f32) -> f32 {
    1.0 - smoothstep(REAL.0 * range, REAL.1 * range, far)
}

/// What walks and throws a drawn shadow.
#[derive(Component, Clone, Debug)]
pub struct Thrower {
    sheet: Handle<Image>,
    /// Its card at full size: how wide, how far its top stands over its
    /// soles, where down a cell of its sheet the soles are (of the cell's
    /// height), and how tall its body stands.
    wide: f32,
    tall: f32,
    soles: f32,
    body: f32,
    /// The cell of its sheet it shows now.
    pub cell: Affine2,
    /// The lamp it is thrown from.
    lamp: Option<Entity>,
    /// Where the light it is thrown from is now (eased from lamp to
    /// lamp), and how much of the shadow is there.
    from: Vec3,
    there: f32,
    /// Not yet laid: its first shadow is there at once, not faded in.
    fresh: bool,
    /// Seconds until its lamp is weighed again, and the cell it stood in
    /// when it last was.
    weigh_in: f32,
    stood: GridPos,
}

impl Thrower {
    pub fn new(sheet: Handle<Image>, wide: f32, tall: f32, soles: f32, body: f32) -> Self {
        Self {
            sheet,
            wide,
            tall,
            soles,
            body,
            cell: Affine2::IDENTITY,
            lamp: None,
            from: Vec3::ZERO,
            there: 0.0,
            fresh: true,
            weigh_in: 0.0,
            stood: GridPos::new(i32::MIN, i32::MIN),
        }
    }

    /// Where the light its shadow is thrown from burns, while it throws
    /// one (the pool of shade under it leans from there too).
    pub fn light(&self) -> Option<Vec3> {
        (self.there > 0.0).then_some(self.from)
    }
}

/// A drawn shadow, and whose it is: the card on the floor, or the one
/// that climbs a wall.
#[derive(Component)]
struct Shape {
    owner: Entity,
}

/// Which shapes lie under which owner: on the floor, and up a wall.
#[derive(Resource, Default)]
struct Shapes(HashMap<Entity, [Entity; 2]>);

#[derive(Resource)]
struct ThrownAssets {
    /// A card in bands that keep less of its dark toward the far end...
    banded: Handle<Mesh>,
    /// ...and one whole to its end, where the shadow goes on up a wall.
    whole: Handle<Mesh>,
}

pub struct ThrownPlugin;

impl Plugin for ThrownPlugin {
    fn build(&self, app: &mut App) {
        if !crate::shadows::enabled() {
            return;
        }
        // Laid once every place is known this frame, as the pools of shade
        // are (`contact.rs`).
        app.init_resource::<Shapes>()
            .add_systems(Startup, load)
            .add_systems(
                PostUpdate,
                throw
                    .after(TransformSystems::Propagate)
                    .before(VisibilitySystems::CalculateBounds)
                    .before(VisibilitySystems::VisibilityPropagate),
            );
    }
}

fn load(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(ThrownAssets {
        banded: meshes.add(shape_mesh(&BANDS, SPREAD)),
        whole: meshes.add(shape_mesh(&[(1.0, 1.0)], 1.0)),
    });
}

/// The card a shadow is drawn on: lying, one long by one wide at the feet
/// (its own Z down its length, the feet at 0; its own X across), `spread`
/// times as wide at its far end, in `bands` (where each ends down its
/// length, how much of its dark it keeps). Its picture's foot is at the
/// feet. Made as the props' shapes are, so it is drawn as they are.
fn shape_mesh(bands: &[(f32, f32)], spread: f32) -> Mesh {
    let (mut positions, mut normals, mut tangents, mut uvs, mut colors, mut indices) =
        (vec![], vec![], vec![], vec![], vec![], vec![]);
    let mut from = 0.0;
    for &(to, keeps) in bands {
        let base = positions.len() as u32;
        for (z, x) in [(from, -0.5), (from, 0.5), (to, 0.5), (to, -0.5)] {
            let half: f32 = 1.0 + (spread - 1.0) * z;
            positions.push([x * half, 0.0, z]);
            normals.push([0.0, 1.0, 0.0]);
            tangents.push([1.0, 0.0, 0.0, 1.0]);
            uvs.push([x + 0.5, 1.0 - z]);
            colors.push([1.0, 1.0, 1.0, keeps]);
        }
        indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        from = to;
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    // With tangents only as the props' shapes have them.
    if crate::sprite_normals::on() {
        mesh.with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
    } else {
        mesh
    }
}

/// A shape's material: the creature's own sheet in black, one tone where
/// its paint is, blended over the stone; outside the haze, as the props'
/// shapes are.
fn shape_material(sheet: Handle<Image>, uv: Affine2, dark: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, dark),
        base_color_texture: Some(sheet),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        fog_enabled: false,
        depth_bias: FIRST,
        cull_mode: None,
        double_sided: true,
        uv_transform: uv,
        ..default()
    }
}

/// How long a shadow lies, of its body's height: a lamp `far` off across
/// the floor and `high` over it, a body `body` tall.
pub fn stretch(far: f32, high: f32, body: f32) -> f32 {
    (far / (high - BODY * body).max(LOW)).min(LONG)
}

/// What a shadow's floor ends at.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    /// Nothing: it lies whole.
    Open,
    /// A wall's foot; the wall's face looks this way (a unit on the
    /// floor's plane, x and z).
    Wall(Vec2),
    /// A stair, a step in the ground, a closed edge, a corner.
    Drop,
}

/// The floor shadows lie on.
struct Floor<'a> {
    map: &'a Map,
    ground: &'a GroundHeights,
}

impl Floor<'_> {
    fn cell(p: Vec2) -> GridPos {
        GridPos::new(p.x.floor() as i32, p.y.floor() as i32)
    }

    fn is_wall(&self, p: Vec2) -> bool {
        self.map.get(Self::cell(p)) == Tile::Wall
    }

    /// How far a shadow may lie from `feet` along `dir` (on the floor's
    /// plane, a unit) before the floor ends, up to `most`, and what ends
    /// it.
    fn clear(&self, feet: Vec2, dir: Vec2, most: f32) -> (f32, End) {
        let height = |p: Vec2| self.ground.at(Vec3::new(p.x, 0.0, p.y));
        let level = height(feet);
        // Whether the floor goes on at `t`, past the cell `last`.
        let goes_on = |t: f32, last: GridPos| {
            let p = feet + dir * t;
            let cell = Self::cell(p);
            let open = cell == last
                || (self.map.get(cell) == Tile::Floor
                    && !zrpg_core::Facing::ALL
                        .into_iter()
                        .any(|f| last + f == cell && self.map.is_blocked(last, f)));
            open && (height(p) - level).abs() <= 0.03
        };
        let mut last = Self::cell(feet);
        let mut t = WALK;
        while t < most {
            if !goes_on(t, last) {
                // The floor's end, to a hair: halved between the last step
                // that lay on it and this one.
                let (mut on, mut off) = (t - WALK, t);
                for _ in 0..6 {
                    let mid = 0.5 * (on + off);
                    if goes_on(mid, last) {
                        on = mid;
                    } else {
                        off = mid;
                    }
                }
                let cell = Self::cell(feet + dir * off);
                let (dx, dy) = (cell.x - last.x, cell.y - last.y);
                let end = if self.map.get(cell) != Tile::Wall {
                    End::Drop
                } else if dx != 0 && dy == 0 {
                    End::Wall(Vec2::new(-dx.signum() as f32, 0.0))
                } else if dy != 0 && dx == 0 {
                    End::Wall(Vec2::new(0.0, -dy.signum() as f32))
                } else {
                    End::Drop
                };
                return (on, end);
            }
            last = Self::cell(feet + dir * t);
            t += WALK;
        }
        (most, End::Open)
    }
}

/// Where a shadow's cards lie and which part of the picture each shows.
#[derive(Clone, Copy, Debug)]
struct Laid {
    /// The card on the floor.
    floor: (Transform, Affine2),
    /// The card up a wall, where the shadow meets one.
    wall: Option<(Transform, Affine2)>,
}

/// Where a shadow lies: thrown from a light at `from` by a body whose
/// feet are at `feet` on ground at `level`, its card `wide` by `tall`,
/// its body `body` tall and its soles `soles` down a cell of its sheet.
/// `None` right under the light.
fn lie(
    from: Vec3,
    feet: Vec3,
    level: f32,
    (wide, tall, body, soles): (f32, f32, f32, f32),
    floor: &Floor,
) -> Option<Laid> {
    let at = Vec2::new(feet.x, feet.z);
    let away = at - Vec2::new(from.x, from.z);
    let far = away.length();
    if far < 1e-3 || body <= 0.0 {
        return None;
    }
    let dir = away / far;
    let long = tall * stretch(far, from.y - level, body);
    if long <= 1e-3 {
        return None;
    }
    let steps = |x: f32| (x * CUT_STEPS).round() / CUT_STEPS;
    let (free, end) = floor.clear(at, dir, long);
    // How far the card on the floor goes, and the card up the wall.
    let mut reach = free;
    let mut wall = None;
    if let End::Wall(face) = end {
        // Along the wall, the way the shape's own right goes.
        let across = Vec2::new(dir.y, -dir.x);
        let mut along = face.perp();
        if along.dot(across) < 0.0 {
            along = -along;
        }
        let square = along.dot(across);
        if square >= SQUARE {
            // As wide along the wall as the shape is across its line; a
            // slanted shape meets the wall sooner at one side (`slant` of
            // its length for all its width).
            let wide_up = wide / square;
            let slant = steps(wide_up * along.dot(dir) / long);
            let met = steps(free / long);
            let hit = at + dir * free;
            // As much of its width as has stone behind all of it (to
            // where its top spreads; looked at every eighth of the way,
            // closer than a cell at the widest a card gets): it never
            // hangs past a corner or over a doorway.
            let backed = BACKED.into_iter().find(|share| {
                (-4..=4).all(|eighth| {
                    let s = eighth as f32 * 0.125 * share * wide_up * SPREAD;
                    floor.is_wall(hit + along * s - face * 0.05)
                })
            });
            let up = backed.map_or(0.0, |share| {
                steps((1.0 - met - 0.5 * share * slant.abs()).min(CLIMB / long))
            });
            if let Some(share) = backed
                && up > 0.0
            {
                // The card on the floor runs on under the wall's foot, so
                // the fold is whole across it.
                reach = free + 0.5 * slant.abs() * long;
                let x = Vec3::new(along.x, 0.0, along.y);
                let base = hit + face * OFF;
                let place = Transform::from_xyz(base.x, level, base.y)
                    .with_rotation(Quat::from_mat3(&Mat3::from_cols(
                        x,
                        Vec3::Y.cross(x),
                        Vec3::Y,
                    )))
                    .with_scale(Vec3::new(share * wide_up, 1.0, up * long));
                // Folded up from the floor: each column goes on from where
                // it met the wall.
                let part = Affine2::from_cols(
                    Vec2::new(share, -share * soles * slant),
                    Vec2::new(0.0, soles * up),
                    Vec2::new(
                        0.5 - 0.5 * share,
                        soles * (1.0 - met + 0.5 * share * slant - up),
                    ),
                );
                wall = Some((place, part));
            }
        }
    }
    // Cut where the floor ends, in steps.
    let shown = steps((reach / long).min(1.0));
    if shown <= 0.0 {
        return None;
    }
    let foot = at - dir * BACK;
    let place = Transform::from_xyz(foot.x, level + LIFT, foot.y)
        .with_rotation(Quat::from_rotation_y(dir.x.atan2(dir.y)))
        .with_scale(Vec3::new(wide, 1.0, long * shown));
    // The picture from the soles up, as much of it as is shown.
    let part = Affine2::from_scale_angle_translation(
        Vec2::new(1.0, soles * shown),
        0.0,
        Vec2::new(0.0, soles * (1.0 - shown)),
    );
    Some(Laid {
        floor: (place, part),
        wall,
    })
}

/// What `throw` keeps of a shape.
type ShapeParts = (
    Entity,
    &'static Shape,
    &'static mut Transform,
    &'static mut GlobalTransform,
    &'static mut Mesh3d,
    &'static MeshMaterial3d<StandardMaterial>,
    &'static mut Visibility,
);

/// Keep a drawn shadow under everything that throws one: thrown from the
/// lamp that lights it most, showing the frame it shows, gone with it.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn throw(
    mut commands: Commands,
    assets: Option<Res<ThrownAssets>>,
    time: Res<Time>,
    run: Option<Res<crate::Run>>,
    ground: Res<GroundHeights>,
    cube: Option<Res<crate::shadows::Cube>>,
    eyes: Query<&GlobalTransform, (With<PlayerCamera>, Without<Shape>)>,
    lamps: Query<
        (
            Entity,
            &Source,
            &GlobalTransform,
            &InheritedVisibility,
            Option<&RenderLayers>,
        ),
        Without<Shape>,
    >,
    mut owners: Query<
        (
            Entity,
            &mut Thrower,
            &Transform,
            &Visibility,
            Option<&ContactShadow>,
        ),
        Without<Shape>,
    >,
    mut shapes: Query<ShapeParts, Without<Thrower>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shape_of: ResMut<Shapes>,
) {
    let (Some(assets), Some(run)) = (assets, run) else {
        return;
    };
    let map = &run.floor.map;
    let floor = Floor {
        map,
        ground: &ground,
    };
    let eye = eyes.iter().next().map(GlobalTransform::translation);
    let dt = time.delta_secs();
    // The lamp that holds the shadow cube, where it burns and how far its
    // light goes: what stands in that light has its real shadow.
    let cubed = cube
        .as_ref()
        .and_then(|cube| cube.0)
        .and_then(|(held, _)| lamps.get(held).ok())
        .map(|(_, source, place, ..)| (place.translation(), source.range, source.cell));
    // The shapes of what has gone go.
    for (entity, shape, ..) in &shapes {
        if !owners.contains(shape.owner) {
            shape_of.0.remove(&shape.owner);
            commands.entity(entity).despawn();
        }
    }
    for (owner, mut thrower, at, seen, shade) in &mut owners {
        let feet = at.translation;
        let heart = feet + Vec3::Y * (0.5 * thrower.body * at.scale.y);
        let near = eye.is_none_or(|eye| eye.distance_squared(feet) <= FAR * FAR);
        // Which lamp: weighed now and then, and on a step.
        let cell = GridPos::new(feet.x.floor() as i32, feet.z.floor() as i32);
        thrower.weigh_in -= dt;
        let lost = thrower.lamp.is_some_and(|l| !lamps.contains(l));
        if near && (thrower.weigh_in <= 0.0 || cell != thrower.stood || lost) {
            thrower.weigh_in = WEIGH_EVERY;
            thrower.stood = cell;
            let (mut held, mut best) = (None, None::<(Entity, f32)>);
            for (entity, source, place, lit, layers) in &lamps {
                if !lit.get() || crate::beyond::Eyes::beyond(layers) {
                    continue;
                }
                let d2 = heart.distance_squared(place.translation());
                let reach = source.reach();
                if d2 > reach * reach || !map.in_sight(cell, source.cell) {
                    continue;
                }
                let w = source.lumens / (d2 + 0.5);
                if thrower.lamp == Some(entity) {
                    held = Some((entity, w));
                } else if best.is_none_or(|(_, b)| w > b) {
                    best = Some((entity, w));
                }
            }
            thrower.lamp = crate::shadows::choose(held, best);
        }
        // Where its light is and how much of its shadow is there.
        let lamp = thrower
            .lamp
            .and_then(|l| lamps.get(l).ok())
            .map(|(_, source, place, ..)| (place.translation(), source.reach()));
        // As much of it as is not already thrown for real: the lamp that
        // holds the cube throws the real shadow of what stands in its
        // light, and beside a real shadow none is drawn, from any lamp.
        let drawn = cubed
            .filter(|&(.., from)| map.in_sight(cell, from))
            .map_or(1.0, |(place, range, _)| {
                1.0 - real(range, place.distance(heart))
            });
        let level = ground.at(feet);
        let want = lamp.map_or(0.0, |(place, reach)| {
            // Less of it toward its lamp's reach, and right under it.
            let far = Vec2::new(feet.x - place.x, feet.z - place.z).length();
            let long = stretch(far, place.y - level, thrower.body * at.scale.y);
            (1.0 - smoothstep(WHOLE_WITHIN * reach, reach, place.distance(heart)))
                * smoothstep(NONE, SLIGHT, long)
                * drawn
        });
        if let Some((place, _)) = lamp {
            if thrower.there <= 0.0 || thrower.from.distance_squared(place) < 1e-4 {
                thrower.from = place;
            } else {
                thrower.from = thrower.from.lerp(place, (dt * SWING).min(1.0));
            }
        }
        if thrower.fresh && lamp.is_some() {
            thrower.fresh = false;
            thrower.there = want;
        } else if thrower.there != want {
            thrower.there += (want - thrower.there).clamp(-dt * COME, dt * COME);
        }
        // Its shape: as dark as its light and what is left of it allow.
        let left = shade.map_or(1.0, |s| s.strength);
        let dark = (thrower.there * left * STEPS).round() / STEPS * DARK;
        let laid = (near && dark > 0.0 && *seen != Visibility::Hidden)
            .then(|| {
                lie(
                    thrower.from,
                    feet,
                    level,
                    (
                        thrower.wide * at.scale.x,
                        thrower.tall * at.scale.y,
                        thrower.body * at.scale.y,
                        thrower.soles,
                    ),
                    &floor,
                )
            })
            .flatten();
        // The card on the floor (whole to its end where the shadow goes on
        // up a wall), and the one up the wall.
        let cards = [
            laid.map(|l| {
                let mesh = if l.wall.is_some() {
                    &assets.whole
                } else {
                    &assets.banded
                };
                (l.floor, mesh)
            }),
            laid.and_then(|l| l.wall).map(|w| (w, &assets.banded)),
        ];
        let Some(&both) = shape_of.0.get(&owner) else {
            // New ones, laid where they lie this frame.
            if laid.is_some() {
                let both = cards.map(|card| {
                    let ((place, part), mesh) =
                        card.unwrap_or(((Transform::IDENTITY, Affine2::IDENTITY), &assets.banded));
                    let material = shape_material(thrower.sheet.clone(), thrower.cell * part, dark);
                    commands
                        .spawn((
                            Shape { owner },
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(materials.add(material)),
                            place,
                            GlobalTransform::from(place),
                            if card.is_some() {
                                Visibility::Inherited
                            } else {
                                Visibility::Hidden
                            },
                            NotShadowCaster,
                        ))
                        .id()
                });
                shape_of.0.insert(owner, both);
            }
            continue;
        };
        for (shape, card) in both.into_iter().zip(cards) {
            let Ok((_, _, mut transform, mut global, mut mesh, material, mut visibility)) =
                shapes.get_mut(shape)
            else {
                continue;
            };
            let Some(((place, part), drawn_on)) = card else {
                visibility.set_if_neq(Visibility::Hidden);
                continue;
            };
            visibility.set_if_neq(Visibility::Inherited);
            if *transform != place {
                *transform = place;
                *global = GlobalTransform::from(place);
            }
            if mesh.0 != *drawn_on {
                mesh.0 = drawn_on.clone();
            }
            // Its material changes only when its frame, its cut or its
            // step of dark does.
            let uv = thrower.cell * part;
            let color = Color::srgba(0.0, 0.0, 0.0, dark);
            if materials
                .get(&material.0)
                .is_some_and(|m| m.uv_transform != uv || m.base_color != color)
                && let Some(mut m) = materials.get_mut(&material.0)
            {
                m.uv_transform = uv;
                m.base_color = color;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: (f32, f32, f32, f32) = (0.8, 1.0, 0.75, 0.9);

    #[test]
    fn a_shape_is_made_as_the_props_shapes_are() {
        // One card in bands from the feet to the far end, each keeping
        // less of its dark, the picture's foot at the feet.
        let mesh = shape_mesh(&BANDS, SPREAD);
        assert_eq!(mesh.count_vertices(), BANDS.len() * 4);
        assert!(mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some());
        assert!(mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
        assert_eq!(
            mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some(),
            crate::sprite_normals::on()
        );
        let mut last = (0.0, 1.0);
        for (to, keeps) in BANDS {
            assert!(to > last.0 && keeps <= last.1 && keeps > 0.0);
            last = (to, keeps);
        }
        assert_eq!(last.0, 1.0);
        // Its material: one tone of black over the stone, outside the
        // haze, among the props' shapes; never lit, never a new kind.
        let m = shape_material(Handle::default(), Affine2::IDENTITY, DARK);
        assert_eq!(m.base_color, Color::srgba(0.0, 0.0, 0.0, DARK));
        assert!(m.unlit && !m.fog_enabled && m.alpha_mode == AlphaMode::Blend);
        assert_eq!(m.depth_bias, crate::prop_view::SHADOWS_FIRST + 10.0);
        const { assert!(LIFT > crate::prop_view::SHADOW_LIFT && LIFT < 0.009) };
    }

    #[test]
    fn a_shadow_is_none_under_its_lamp_and_long_from_a_low_one() {
        // Right under a hanging lamp: none to speak of. A wall torch a
        // cell off, at about a body's height: as long as shadows get.
        // Never endless.
        assert!(stretch(0.02, 0.95, 0.75) < NONE);
        assert_eq!(stretch(1.0, 0.6, 0.75), LONG);
        assert_eq!(stretch(8.0, 0.1, 0.75), LONG);
        let mid = stretch(0.45, 0.95, 0.75);
        assert!(mid > SLIGHT && mid < LONG, "{mid}");
        // A lamp's shadows reach past its light, within bounds.
        let source = |range| Source {
            cell: GridPos::new(0, 0),
            lumens: 1.0,
            range,
        };
        assert_eq!(source(0.2).reach(), REACH.0);
        assert_eq!(source(1.25).reach(), 1.25 + PAST_LIGHT);
        assert_eq!(source(9.0).reach(), REACH.1);
        // The lamp that holds the cube throws the real shadow as far as
        // its light shows one: none is drawn beside it, all of it past it.
        assert_eq!(real(2.0, 0.5), 1.0);
        assert_eq!(real(2.0, 1.2), 1.0);
        assert!(real(2.0, 1.5) > 0.0 && real(2.0, 1.5) < 1.0);
        assert_eq!(real(2.0, 1.8), 0.0);
        assert_eq!(real(2.0, 3.0), 0.0);
    }

    #[test]
    fn a_shadow_lies_from_the_feet_away_from_its_lamp() {
        let map = Map::filled(9, 9, Tile::Floor);
        let ground = GroundHeights::default();
        let floor = Floor {
            map: &map,
            ground: &ground,
        };
        let feet = Vec3::new(4.5, 0.0, 4.5);
        for from in [
            Vec3::new(2.5, 0.6, 4.5),
            Vec3::new(4.5, 0.6, 6.5),
            Vec3::new(6.0, 0.9, 3.0),
        ] {
            let laid = lie(from, feet, 0.0, CARD, &floor).unwrap();
            let (place, part) = laid.floor;
            assert!(laid.wall.is_none());
            let away = (feet - from).with_y(0.0).normalize();
            // Its length runs away from the lamp, its foot at the feet.
            let along = place.rotation * Vec3::Z;
            assert!(along.dot(away) > 0.9999, "{from}: {along}");
            let foot = place.translation.with_y(0.0);
            assert!(foot.distance(feet - away * BACK) < 1e-4);
            assert_eq!(place.translation.y, LIFT);
            assert!((place.scale.z - CARD.1 * LONG).abs() < 1e-5);
            // Whole: the picture from its top to the soles.
            let top = part.transform_point2(Vec2::new(0.5, 0.0));
            let sole = part.transform_point2(Vec2::new(0.5, 1.0));
            assert!(top.y.abs() < 1e-6 && (sole.y - 0.9).abs() < 1e-6);
            // Across it, the picture's right is to the right of someone
            // the shadow comes toward.
            let right = place.rotation * Vec3::X;
            assert!((right - Vec3::Y.cross(away)).length() < 1e-4);
        }
        // Right under its lamp it throws none.
        assert!(lie(feet.with_y(0.9), feet, 0.0, CARD, &floor).is_none());
    }

    #[test]
    fn a_shadow_ends_at_a_stair_and_climbs_a_wall() {
        let mut map = Map::filled(9, 9, Tile::Floor);
        // A wall along the east of the cell it stands in, and a stair
        // south of it.
        for y in 0..9 {
            map.set(GridPos::new(5, y), Tile::Wall);
        }
        map.set(GridPos::new(4, 5), Tile::StairsDown);
        let ground = GroundHeights::default();
        let floor = Floor {
            map: &map,
            ground: &ground,
        };
        let feet = Vec3::new(4.5, 0.0, 4.5);
        let at = Vec2::new(4.5, 4.5);
        // Open floor to the north; the wall's foot half a cell east, its
        // face looking west; the stair half a cell south.
        assert_eq!(floor.clear(at, Vec2::NEG_Y, 1.2), (1.2, End::Open));
        let (east, end) = floor.clear(at, Vec2::X, 3.0);
        assert!(east <= 0.5 && east > 0.49, "{east}");
        assert_eq!(end, End::Wall(Vec2::NEG_X));
        let (south, end) = floor.clear(at, Vec2::Y, 3.0);
        assert!(south <= 0.5 && south > 0.49, "{south}");
        assert_eq!(end, End::Drop);

        // Thrown south: cut at the stair, nothing beyond or above it.
        let cut = lie(Vec3::new(4.5, 0.6, 2.5), feet, 0.0, CARD, &floor).unwrap();
        assert!(cut.wall.is_none());
        assert!(cut.floor.0.scale.z <= 0.51 && cut.floor.0.scale.z > 0.45);

        // Thrown east: it lies to the wall's foot and goes on up the wall.
        let long = CARD.1 * LONG;
        let laid = lie(Vec3::new(2.5, 0.6, 4.5), feet, 0.0, CARD, &floor).unwrap();
        let (on_floor, floor_part) = laid.floor;
        let (up_wall, wall_part) = laid.wall.unwrap();
        assert!(
            (on_floor.scale.z - 0.5).abs() < 0.02,
            "{}",
            on_floor.scale.z
        );
        // The card on the wall: just off the stone, standing on the
        // floor, upright, as wide as the shape, no higher than it climbs.
        assert!((up_wall.translation - Vec3::new(5.0 - OFF, 0.0, 4.5)).length() < 0.01);
        assert!((up_wall.rotation * Vec3::Z - Vec3::Y).length() < 1e-5);
        assert!((up_wall.rotation * Vec3::X).y.abs() < 1e-6);
        assert!((up_wall.scale.x - CARD.0).abs() < 1e-5);
        // (to a step of its length)
        assert!(up_wall.scale.z <= CLIMB + long / CUT_STEPS && up_wall.scale.z > 0.6);
        // Across both, the picture's right is the same way.
        let rights = (on_floor.rotation * Vec3::X).dot(up_wall.rotation * Vec3::X);
        assert!(rights > 0.999, "{rights}");
        // The picture goes on at the fold: where the floor's card ends is
        // where the wall's begins, and it climbs toward the picture's top
        // by as much of the shape's length as it rises.
        let fold_floor = floor_part.transform_point2(Vec2::new(0.5, 0.0));
        let fold_wall = wall_part.transform_point2(Vec2::new(0.5, 1.0));
        assert!((fold_floor - fold_wall).length() < 1e-5);
        let top = wall_part.transform_point2(Vec2::new(0.5, 0.0));
        assert!(top.y >= -1e-6 && top.y < fold_wall.y);
        assert!(((fold_wall.y - top.y) - CARD.3 * up_wall.scale.z / long).abs() < 1e-4);

        // Beside a corner (the wall ends a little south of where it
        // climbs): only as much of its width as has stone behind it, its
        // middle still the picture's middle.
        map.set(GridPos::new(5, 5), Tile::Floor);
        map.set(GridPos::new(4, 5), Tile::Floor);
        let floor = Floor {
            map: &map,
            ground: &ground,
        };
        let big = (2.0, 1.0, 0.75, 0.9);
        let laid = lie(Vec3::new(2.5, 0.6, 4.5), feet, 0.0, big, &floor).unwrap();
        let (narrow, part) = laid.wall.unwrap();
        assert!(narrow.scale.x < big.0 && narrow.scale.x * SPREAD <= 1.0);
        assert!(narrow.translation.z + 0.5 * narrow.scale.x * SPREAD <= 5.0);
        let middle = part.transform_point2(Vec2::new(0.5, 1.0));
        assert!((middle - fold_wall).length() < 1e-5);
        // No stone behind it at all (the wall is one post): none.
        map.set(GridPos::new(5, 3), Tile::Floor);
        let floor = Floor {
            map: &map,
            ground: &ground,
        };
        let wide = (2.6, 1.0, 0.75, 0.9);
        assert!(
            lie(Vec3::new(2.5, 0.6, 4.5), feet, 0.0, wide, &floor)
                .unwrap()
                .wall
                .is_none()
        );
    }
}
