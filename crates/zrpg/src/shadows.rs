//! Real cast shadows, within what the web can draw.
//!
//! WebGL2 in Bevy 0.19 has room for ONE point-light shadow cube and ONE 2D
//! shadow map. The 2D map is the hand torch's (its hooded spot; in the
//! ruins the sun keeps it, as it always has). The cube goes to the wall
//! fixture that matters most where you stand and look, and stays with it
//! until another matters clearly more ([`KEEP`]), so it does not hop
//! between two lamps as you walk between them.
//!
//! Creatures and the props that turn are cards facing the eye: a lamp at
//! their side sees them edge-on and would throw a sliver. Each carries a
//! second card, drawn in no view ([`CASTER_LAYER`]), that turns to the lamp
//! holding the cube and throws their cut-out shape from it.
//!
//! What casts is what stands in a place and has a shape of its own:
//! creatures and props. The stone of the level (walls, floors, ceilings,
//! their trim and beams) casts nothing ([`stone_casts`]): it is most of
//! what a map would draw, six times over for a cube, and what it threw
//! was smears across ceilings and pits in walls. So a map holds a few
//! cards, and a lamp with none in reach holds no cube at all.
//!
//! The pools `contact.rs` paints under things stay: these add to them.
//!
//! `ZRPG_SHADOWS=0` leaves every light and every card exactly as it was.

use bevy::camera::visibility::RenderLayers;
use bevy::light::{
    DirectionalLightShadowMap, NotShadowCaster, PointLightShadowMap, ShadowFilteringMethod,
};
use bevy::prelude::*;

use crate::lighting::HandTorchLight;
use crate::view::PlayerCamera;

/// The layer of the cards that only cast: no camera draws it; the lamp
/// that holds the cube sees it beside the world's own (0). The next area
/// seen through an arch is on 1 (`beyond::LAYER`).
pub const CASTER_LAYER: usize = 2;

/// A side of the cube, in texels. The canvas is 320 x 240, and a shadow's
/// edge is laid in the picture's own steps: at 256 a card's outline still
/// reads, and six sides are a quarter of the depth 512 was.
const CUBE_SIZE: usize = 256;
/// The hand torch's map: one side, a cone some 60 degrees across.
const SPOT_SIZE: usize = 512;
/// The sun's, in the ruins: Bevy's own default, as it always was there.
const SUN_SIZE: usize = 2048;

/// The lamp that holds the cube keeps it until another matters this many
/// times more.
const KEEP: f32 = 1.6;
/// Lamps are weighed from this far ahead of your eyes: the one you look
/// toward before the one behind you.
const AHEAD: f32 = 1.2;
/// A lamp further than this past its own reach from there cannot hold the
/// cube.
const PAST_REACH: f32 = 1.0;
/// A lamp you cannot see from where you stand (round a corner, behind a
/// wall) matters this much of what it would in plain sight: its light
/// still reaches what you see, but the one before your eyes goes first.
const OUT_OF_SIGHT: f32 = 0.3;

/// Biases. Along the light, in the world's units (a cell is 1 across):
/// small, since everything stands close to its light and a wide one lifts
/// a shadow off the feet that throw it. Along the lit face, in texels of
/// the map: narrow too, now that the stone a shadow falls on is in no map
/// and cannot shade itself into rings.
const LAMP_DEPTH_BIAS: f32 = 0.03;
const LAMP_NORMAL_BIAS: f32 = 1.0;
const HAND_DEPTH_BIAS: f32 = 0.03;
const HAND_NORMAL_BIAS: f32 = 1.0;
/// A lamp burns a hand from its wall: its map starts nearer than Bevy's
/// 0.1, so the wall it hangs on is in it.
const LAMP_NEAR: f32 = 0.03;

// The web has room for these: one cube, one 2D map, small ones; and the
// cards that only cast are on a layer no view draws.
const _: () = assert!(
    CUBE_SIZE <= 256
        && SPOT_SIZE <= 1024
        && CASTER_LAYER != 0
        && CASTER_LAYER != crate::beyond::LAYER
);

/// Whether real shadows are cast (`ZRPG_SHADOWS=0`: none, as before).
pub fn enabled() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        !std::env::var("ZRPG_SHADOWS").is_ok_and(|v| v == "0")
    }
}

/// Whether the stone of a level (its walls, floors, ceilings, trim and
/// beams: the big meshes of `level.rs`) casts shadows. Only as it always
/// did: with real shadows off, and under a sun (the ruins). In a dungeon
/// with real shadows on it casts none: a lamp's cube and the hand torch's
/// map hold only what stands in a room and throws a shape.
pub fn stone_casts(sun: bool) -> bool {
    sun || !enabled()
}

/// Whether anything that casts stands within `reach` of `at`.
fn any_within(cards: &[Vec3], at: Vec3, reach: f32) -> bool {
    cards
        .iter()
        .any(|card| card.distance_squared(at) <= reach * reach)
}

/// A fixture's point light that may hold the cube: how bright it burns
/// before it flickers.
#[derive(Component, Clone, Copy, Debug)]
pub struct Lamp {
    pub lumens: f32,
    /// The cell it burns in.
    pub cell: zrpg_core::GridPos,
    /// Whether it may hold the cube at all: the light from beyond an arch
    /// is a glow through the way on, not a flame, and never does.
    pub holds: bool,
}

/// A card that only casts, turned to the lamp that holds the cube; a child
/// of the card it stands for.
#[derive(Component, Clone, Copy, Debug)]
pub struct TurnedCard;

/// What a card that only casts is made of besides its mesh and material.
pub fn turned_card() -> (TurnedCard, RenderLayers, Transform, Visibility) {
    (
        TurnedCard,
        RenderLayers::layer(CASTER_LAYER),
        Transform::IDENTITY,
        Visibility::Hidden,
    )
}

/// The lamp that holds the cube, and where it burns.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct Cube(pub Option<(Entity, Vec3)>);

pub struct ShadowsPlugin;

impl Plugin for ShadowsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cube>();
        if !enabled() {
            return;
        }
        app.insert_resource(PointLightShadowMap { size: CUBE_SIZE })
            .add_systems(Update, (crisp, unlit_cards, share_out, turn_cards).chain());
    }
}

/// Shadows keep the picture's grain: hard-edged, one comparison a texel,
/// never a blur.
fn crisp(mut commands: Commands, cams: Query<Entity, Added<PlayerCamera>>) {
    for cam in &cams {
        commands
            .entity(cam)
            .insert(ShadowFilteringMethod::Hardware2x2);
    }
}

/// A flame is its lamp's light, a hand from where the lamp burns: it throws
/// no shadow of its own.
fn unlit_cards(mut commands: Commands, flames: Query<Entity, Added<crate::lighting::Flame>>) {
    for flame in &flames {
        commands.entity(flame).insert(NotShadowCaster);
    }
}

/// How much a lamp of `lumens` and `range` at `at` matters to someone whose
/// eyes rest on `focus`: its light there, more or less; nothing once it is
/// well out of reach.
pub fn weight(lumens: f32, range: f32, at: Vec3, focus: Vec3) -> f32 {
    let d = at.distance(focus);
    if d > range + PAST_REACH {
        return 0.0;
    }
    lumens / (d * d + 0.5)
}

/// Which lamp holds the cube: `held` (its weight now) unless the best of
/// the others matters [`KEEP`] times more.
pub fn choose<T: Copy>(held: Option<(T, f32)>, best: Option<(T, f32)>) -> Option<T> {
    let held = held.filter(|&(_, w)| w > 0.0);
    let best = best.filter(|&(_, w)| w > 0.0);
    match (held, best) {
        (Some((h, hw)), Some((b, bw))) => Some(if bw > hw * KEEP { b } else { h }),
        (Some((h, _)), None) => Some(h),
        (None, Some((b, _))) => Some(b),
        (None, None) => None,
    }
}

/// Share out the two maps: the 2D one to the hand torch's spot (unless a
/// sun has it), the cube to the lamp that matters most.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn share_out(
    mut commands: Commands,
    mut cube: ResMut<Cube>,
    mut map: ResMut<DirectionalLightShadowMap>,
    run: Option<Res<crate::Run>>,
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
    suns: Query<(&DirectionalLight, &InheritedVisibility)>,
    mut lamps: Query<(
        Entity,
        &Lamp,
        &GlobalTransform,
        &mut PointLight,
        &InheritedVisibility,
        Option<&RenderLayers>,
    )>,
    mut hands: Query<(&mut SpotLight, &GlobalTransform), With<HandTorchLight>>,
    casters: Query<&GlobalTransform, With<TurnedCard>>,
    mut cards: Local<Vec<Vec3>>,
) {
    // Where the things that cast stand (each has one card that only
    // casts): a map with none of them in its light's reach is not drawn.
    cards.clear();
    cards.extend(casters.iter().map(GlobalTransform::translation));

    // The 2D map: the sun's where one casts, else the hand torch's, while
    // something stands in its light.
    let sun = suns
        .iter()
        .any(|(sun, seen)| sun.shadow_maps_enabled && seen.get());
    let size = if sun { SUN_SIZE } else { SPOT_SIZE };
    if map.size != size {
        map.size = size;
    }
    for (mut spot, at) in &mut hands {
        let on = !sun && any_within(&cards, at.translation(), spot.range);
        if spot.shadow_maps_enabled != on {
            spot.shadow_maps_enabled = on;
            spot.shadow_depth_bias = HAND_DEPTH_BIAS;
            spot.shadow_normal_bias = HAND_NORMAL_BIAS;
        }
    }

    // The cube.
    let Ok(cam) = cams.single() else {
        return;
    };
    let focus = cam.translation() + cam.forward() * AHEAD;
    let (mut held, mut best) = (None, None::<(Entity, f32)>);
    for (entity, lamp, at, light, seen, layers) in &lamps {
        // The next area's lamps, seen through the arch, light another view.
        if !seen.get() || !lamp.holds || crate::beyond::Eyes::beyond(layers) {
            continue;
        }
        let in_sight = run
            .as_ref()
            .is_none_or(|run| run.floor.map.in_sight(run.player.pos, lamp.cell));
        let mut w = weight(lamp.lumens, light.range, at.translation(), focus)
            * if in_sight { 1.0 } else { OUT_OF_SIGHT };
        // A lamp with nothing standing in its light throws no shadow: it
        // holds no cube, and none is drawn for it.
        if w > 0.0 && !any_within(&cards, at.translation(), light.range) {
            w = 0.0;
        }
        if cube.0.is_some_and(|(e, _)| e == entity) {
            held = Some((entity, w));
        } else if best.is_none_or(|(_, b)| w > b) {
            best = Some((entity, w));
        }
    }
    let now = choose(held, best);
    for (entity, _, at, mut light, _, _) in &mut lamps {
        let on = now == Some(entity);
        if on {
            let held = Some((entity, at.translation()));
            if cube.0 != held {
                cube.0 = held;
            }
        }
        if light.shadow_maps_enabled == on {
            continue;
        }
        light.shadow_maps_enabled = on;
        if on {
            light.shadow_depth_bias = LAMP_DEPTH_BIAS;
            light.shadow_normal_bias = LAMP_NORMAL_BIAS;
            light.shadow_map_near_z = LAMP_NEAR;
            // It sees the cards that only cast.
            commands
                .entity(entity)
                .insert(RenderLayers::from_layers(&[0, CASTER_LAYER]));
        } else {
            commands.entity(entity).remove::<RenderLayers>();
        }
    }
    if now.is_none() && cube.0.is_some() {
        cube.0 = None;
    }
}

/// Turn every card that only casts to the lamp that holds the cube (about
/// the upright, as the card it stands for turns to the eye); with no such
/// lamp, it casts nothing.
fn turn_cards(
    cube: Res<Cube>,
    parents: Query<&Transform, Without<TurnedCard>>,
    mut cards: Query<(&ChildOf, &mut Transform, &mut Visibility), With<TurnedCard>>,
) {
    for (child_of, mut transform, mut visibility) in &mut cards {
        let (Some((_, lamp)), Ok(parent)) = (cube.0, parents.get(child_of.parent())) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let to = lamp - parent.translation;
        let (yaw, pitch, roll) = parent.rotation.to_euler(EulerRot::YXZ);
        let (turn, wide) = turn_to(yaw, to.x, to.z, parent.scale.x, parent.scale.z);
        // Its parent's lean stays its own: it turns about the upright
        // under it.
        let lean = Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll);
        let rotation = lean.inverse() * Quat::from_rotation_y(turn) * lean;
        let scale = Vec3::new(wide, 1.0, 1.0);
        if transform.rotation != rotation || transform.scale != scale {
            transform.rotation = rotation;
            transform.scale = scale;
        }
    }
}

/// How far a card turns on top of its parent's `yaw` about the upright to
/// face a lamp `x`, `z` from it (a card faces along +z), and how wide it
/// is drawn to stay as wide as its parent, whose own width and depth are
/// scaled by `sx` and `sz` (a creature's card is scaled across, not
/// through: turned under it, a card would thin or shear).
pub fn turn_to(yaw: f32, x: f32, z: f32, sx: f32, sz: f32) -> (f32, f32) {
    if (x == 0.0 && z == 0.0) || sx <= 0.0 || sz <= 0.0 {
        return (0.0, 1.0);
    }
    let want = x.atan2(z) - yaw;
    let turn = (sx * want.sin()).atan2(sz * want.cos());
    let wide = sx / (sx * turn.cos()).hypot(sz * turn.sin());
    (turn, wide)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lamp_that_holds_the_cube_keeps_it_between_two() {
        // Two lamps alike, three cells apart; you walk from one to the other.
        let (a, b) = (Vec3::new(0.0, 0.6, 0.0), Vec3::new(3.0, 0.6, 0.0));
        let mut held = None::<u8>;
        let mut changes = 0;
        let walk = (0..=30).chain((0..=30).rev()).chain(0..=30);
        for step in walk {
            let focus = Vec3::new(step as f32 * 0.1, 0.5, 0.0);
            let w = |at| weight(800.0, 4.0, at, focus);
            let (wa, wb) = (w(a), w(b));
            let h = held.map(|h| (h, if h == 0 { wa } else { wb }));
            let best = match held {
                Some(0) => Some((1, wb)),
                Some(_) => Some((0, wa)),
                None if wa >= wb => Some((0, wa)),
                None => Some((1, wb)),
            };
            let now = choose(h, best);
            if now != held {
                changes += 1;
            }
            held = now;
        }
        // Taken once, handed over once each way: never back and forth in
        // the middle.
        assert_eq!(changes, 4);
    }

    #[test]
    fn a_lamp_out_of_reach_gives_the_cube_up() {
        let far = weight(800.0, 4.0, Vec3::ZERO, Vec3::X * 7.0);
        assert_eq!(far, 0.0);
        assert_eq!(choose(Some((0, far)), None), None);
        assert_eq!(choose(Some((0, far)), Some((1, 2.0))), Some(1));
        assert_eq!(choose(None::<(u8, f32)>, None), None);
    }

    #[test]
    fn a_map_is_drawn_only_for_what_stands_in_its_light() {
        // Under a sun the level's stone casts, as it always did; in a
        // dungeon only with real shadows off.
        assert!(stone_casts(true));
        assert_eq!(stone_casts(false), !enabled());
        // A lamp with nothing in its reach holds no cube.
        let cards = [Vec3::new(2.0, 0.5, 0.0)];
        assert!(any_within(&cards, Vec3::ZERO, 3.0));
        assert!(!any_within(&cards, Vec3::ZERO, 1.5));
        assert!(!any_within(&[], Vec3::ZERO, 100.0));
    }

    #[test]
    fn a_card_that_only_casts_faces_its_lamp() {
        // Where its parent's own turn, scale and its turn leave the card's
        // width (its x): square to the lamp, and as wide as its parent.
        let across = |yaw: f32, to: Vec3, scale: Vec3| {
            let (turn, wide) = turn_to(yaw, to.x, to.z, scale.x, scale.z);
            let child = Quat::from_rotation_y(turn) * (Vec3::X * wide);
            Quat::from_rotation_y(yaw) * (scale * child)
        };
        for (yaw, to, scale) in [
            (0.0, Vec3::X, Vec3::ONE),
            (2.1, Vec3::new(-1.0, 0.0, -1.0), Vec3::ONE),
            (0.4, Vec3::new(0.3, 0.0, 2.0), Vec3::new(0.8, 0.8, 1.0)),
            (-2.6, Vec3::new(-2.0, 0.0, 0.1), Vec3::new(0.85, 0.9, 1.0)),
        ] {
            let x = across(yaw, to, scale);
            assert!(x.dot(to.normalize()).abs() < 1e-4, "{yaw} {to} {scale}");
            assert!((x.length() - scale.x).abs() < 1e-4, "{yaw} {to} {scale}");
        }
    }
}
