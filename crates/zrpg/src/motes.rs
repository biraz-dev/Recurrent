//! Something in the air: a few dozen specks drifting around you, different
//! in each place. Sunlit pollen in the ruins, dust turning in the torchlight
//! below, gilded dust in the tombs, ash in the fallen keep, embers rising in
//! the ember deep and pale wisps in the haunted halls.
//!
//! They live in a box that travels with you: one that drifts out of it comes
//! back in on the far side, so the air never empties or thickens.
//!
//! However near one drifts, it stays a speck: no mote is drawn larger on
//! the 320 x 240 view than its air allows (two pixels for dust and embers,
//! a few for a wisp), and one that comes right up to your eye fades away
//! rather than swelling into a blurred block.
//!
//! Dust also shows where light falls through it: a few specks sink slowly
//! down every moonbeam and under every hanging lantern (the floor's light
//! rig says where), in the light's own colour, and nowhere else. Far off
//! they stay a pixel each, so a shaft of light down a hall glitters until
//! the haze takes it.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zrpg_core::{Place, Theme};

use crate::level::{WALL_HEIGHT, cell_center, smoothstep};
use crate::rig::{self, FloorRig, Kind};
use crate::view::{FOV_DEGREES, PlayerCamera};
use crate::{Frame, Run};

/// Half the size of the box of air around you, and how far ahead of you
/// it is centred (motes behind you are wasted).
const HALF_BOX: Vec3 = Vec3::new(1.4, 0.75, 1.4);
const AHEAD: f32 = 1.0;
/// The soft dot a wisp is drawn with, in pixels...
const DOT: u32 = 8;
/// ...and the hard one for specks: a bright 2 x 2 core in a dim ring, so a
/// speck two pixels across shows its core and one a little larger a ring.
const SPECK: [[u8; 4]; 4] = [
    [0, 90, 90, 0],
    [90, 255, 255, 90],
    [90, 255, 255, 90],
    [0, 90, 90, 0],
];
/// Largest a speck and a wisp are drawn, in pixels of the 320 x 240 view.
const SPECK_PX: f32 = 2.0;
const WISP_PX: f32 = 5.0;
/// Motes nearer your eye than the first distance are gone, and fade in
/// (shrinking away, with the twinkle) up to the second.
const NEAR_FADE: (f32, f32) = (0.3, 0.6);

pub struct MotesPlugin;

impl Plugin for MotesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load).add_systems(
            Update,
            ((refill, drift).chain(), (kindle, sink).chain()).in_set(Frame::Present),
        );
    }
}

/// How the air moves in one kind of place.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Air {
    count: usize,
    /// Linear colour (above 1 glows).
    color: [f32; 3],
    opacity: f32,
    /// World size of a mote, and how much it varies.
    size: f32,
    /// Steady drift (world units per second) and how much each mote
    /// wanders about it.
    flow: Vec3,
    wander: f32,
    /// How fast they twinkle (0: steady).
    twinkle: f32,
    /// Soft wisps (up to `WISP_PX` across), not hard specks (`SPECK_PX`).
    wisps: bool,
}

impl Air {
    fn of(place: Place, theme: Option<Theme>) -> Air {
        let dust = Air {
            count: 34,
            color: [1.4, 1.1, 0.75],
            opacity: 0.7,
            size: 0.016,
            flow: Vec3::new(0.0, -0.01, 0.0),
            wander: 0.05,
            twinkle: 1.5,
            wisps: false,
        };
        match (place, theme) {
            // A few slow, dim sparkles hanging in the dream's air: never
            // enough to read as noise on the frame.
            (Place::Dream(_), _) => Air {
                count: 10,
                color: [0.95, 0.85, 1.05],
                opacity: 0.5,
                size: 0.016,
                flow: Vec3::new(0.0, 0.02, 0.0),
                wander: 0.05,
                twinkle: 1.2,
                wisps: false,
            },
            // A little dust drifting on the warm air: dull gold, never a
            // white pixel; it shows where the sun catches it.
            (Place::Ruins, _) => Air {
                count: 16,
                color: [0.9, 0.7, 0.42],
                opacity: 0.55,
                size: 0.018,
                flow: Vec3::new(0.06, 0.01, 0.03),
                wander: 0.07,
                twinkle: 1.0,
                wisps: false,
            },
            // Gilded dust: a few dull gold specks turning slowly, never
            // bright enough to read as a white pixel on the dark.
            (_, Some(Theme::Tombs)) => Air {
                count: 22,
                color: [0.75, 0.52, 0.24],
                opacity: 0.6,
                twinkle: 0.8,
                ..dust
            },
            // A little dust sinking through the still air, too dim to read
            // as a lit pixel on the dark rock: a speck shows only where a
            // lantern's light catches it, and few do (more, caught in
            // the lanterns' light, read as specks on the lens).
            (_, Some(Theme::Catacombs)) => Air {
                count: 5,
                color: [0.42, 0.4, 0.37],
                opacity: 0.4,
                twinkle: 0.0,
                flow: Vec3::new(0.0, -0.04, 0.0),
                ..dust
            },
            // A few dim specks of the lanterns' amber drifting down: thirty
            // pale grey ones read as dead pixels on the frame.
            (_, Some(Theme::FallenKeep)) => Air {
                count: 10,
                color: [0.6, 0.45, 0.27],
                opacity: 0.55,
                size: 0.018,
                flow: Vec3::new(0.02, -0.07, 0.0),
                wander: 0.04,
                twinkle: 0.0,
                wisps: false,
            },
            // A few embers rising: sparse and small, so a speck reads as a
            // spark off the fires, never as noise over the dark.
            (_, Some(Theme::EmberDeep)) => Air {
                count: 14,
                color: [2.0, 0.75, 0.22],
                opacity: 1.0,
                size: 0.022,
                flow: Vec3::new(0.0, 0.22, 0.0),
                wander: 0.12,
                twinkle: 6.0,
                wisps: false,
            },
            (_, Some(Theme::Haunted)) => Air {
                count: 12,
                color: [0.6, 0.9, 1.1],
                opacity: 0.22,
                size: 0.09,
                flow: Vec3::new(0.05, 0.02, -0.03),
                wander: 0.08,
                twinkle: 0.6,
                wisps: true,
            },
            _ => dust,
        }
    }
}

#[derive(Resource)]
struct MoteAssets {
    mesh: Handle<Mesh>,
    /// A wisp's soft dot, and a speck's hard one.
    dot: Handle<Image>,
    speck: Handle<Image>,
}

#[derive(Component)]
struct Mote {
    /// This mote's own wandering, and its phase in the twinkle.
    wander: Vec3,
    phase: f32,
    size: f32,
}

fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    // A soft round dot: bright centre, fading edge.
    let mut data = Vec::with_capacity((DOT * DOT * 4) as usize);
    for y in 0..DOT {
        for x in 0..DOT {
            let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5)
                .distance(Vec2::splat(DOT as f32 / 2.0))
                / (DOT as f32 / 2.0);
            let a = (1.0 - d).clamp(0.0, 1.0).powf(1.5);
            data.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let image = |size: u32, data: Vec<u8>| {
        Image::new(
            Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    };
    let speck: Vec<u8> = SPECK
        .iter()
        .flatten()
        .flat_map(|&a| [255, 255, 255, a])
        .collect();
    commands.insert_resource(MoteAssets {
        mesh: meshes.add(Rectangle::new(1.0, 1.0)),
        dot: images.add(image(DOT, data)),
        speck: images.add(image(SPECK.len() as u32, speck)),
    });
}

/// Dust in a light: how many specks, the light's colour on them (linear;
/// above 1 glows), the heights they sink between, and how wide the light
/// is at each (its cone, a little inside its edge).
#[derive(Clone, Copy, Debug, PartialEq)]
struct LitDust {
    count: usize,
    color: [f32; 3],
    top: f32,
    bottom: f32,
    radius: (f32, f32),
}

impl LitDust {
    /// The dust in a fixture's light: only what shines down through open
    /// air has any (moonlight through a grate, a lantern's cone).
    fn of(kind: Kind) -> Option<LitDust> {
        match kind {
            Kind::MoonGrate => Some(LitDust {
                count: 26,
                color: [1.0, 1.2, 1.6],
                top: WALL_HEIGHT - 0.06,
                bottom: 0.04,
                radius: (0.2, 0.36),
            }),
            Kind::CeilingLantern => Some(LitDust {
                count: 9,
                color: [1.6, 1.15, 0.6],
                top: rig::at::LANTERN_BOTTOM - 0.02,
                bottom: 0.04,
                radius: (0.08, 0.42),
            }),
            Kind::WallTorch
            | Kind::Candles
            | Kind::CandleLedge
            | Kind::CandleRing
            | Kind::Candelabrum
            | Kind::Brazier
            | Kind::LavaVent
            | Kind::ColdWindow
            | Kind::GhostLight
            | Kind::Crystal
            | Kind::Arch => None,
        }
    }
}

/// How fast lit dust sinks (world units a second, least and most), and how
/// slowly it turns about its light's axis (radians a second).
const SINK: (f32, f32) = (0.025, 0.06);
const TURN: f32 = 0.12;
/// Lit dust far off is still drawn this many pixels across.
const LIT_PX: f32 = 1.0;

/// A speck of dust in a light.
#[derive(Component)]
struct LitMote {
    /// The foot of the light's axis, on the floor.
    axis: Vec3,
    dust: LitDust,
    /// Where round the axis it is (radians), how far out (0 to 1 of the
    /// light's width), where in its fall it started (0 to 1), and how fast
    /// it sinks.
    angle: f32,
    out: f32,
    start: f32,
    sink: f32,
    size: f32,
}

impl LitMote {
    /// Where it is at time `t`, and how far through its fall (0 at the
    /// top, 1 at the floor).
    fn at(&self, t: f32) -> (Vec3, f32) {
        let d = &self.dust;
        let k = (self.start + t * self.sink / (d.top - d.bottom)).fract();
        let r = self.out * (d.radius.0 + (d.radius.1 - d.radius.0) * k);
        let angle = self.angle + t * TURN;
        let p = self.axis
            + Vec3::new(angle.cos(), 0.0, angle.sin()) * r
            + Vec3::Y * (d.top + (d.bottom - d.top) * k);
        (p, k)
    }
}

/// Put dust in the lights of the floor shown, when the floor changes.
fn kindle(
    mut commands: Commands,
    lights: Res<FloorRig>,
    assets: Res<MoteAssets>,
    old: Query<Entity, With<LitMote>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut mine: Local<Vec<Handle<StandardMaterial>>>,
) {
    if !lights.is_changed() {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    for material in mine.drain(..) {
        materials.remove(&material);
    }
    // One material for each kind of light there is.
    let mut by_kind: Vec<(Kind, Handle<StandardMaterial>)> = Vec::new();
    for (i, fixture) in lights.0.iter().enumerate() {
        let Some(dust) = LitDust::of(fixture.kind) else {
            continue;
        };
        let material = match by_kind.iter().find(|(k, _)| *k == fixture.kind) {
            Some((_, m)) => m.clone(),
            None => {
                let [r, g, b] = dust.color;
                let m = materials.add(StandardMaterial {
                    base_color: Color::LinearRgba(LinearRgba::new(r, g, b, 0.85)),
                    base_color_texture: Some(assets.speck.clone()),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    cull_mode: None,
                    ..default()
                });
                mine.push(m.clone());
                by_kind.push((fixture.kind, m.clone()));
                m
            }
        };
        for j in 0..dust.count as u64 {
            let h = |k: u64| {
                (zrpg_core::rng::mix64(((i as u64) << 32) | (j * 9 + k)) % 10_000) as f32 / 10_000.0
            };
            let mote = LitMote {
                axis: cell_center(fixture.cell),
                dust,
                angle: h(1) * std::f32::consts::TAU,
                // Evenly over the light's width, not crowded at its axis.
                out: h(2).sqrt(),
                start: h(3),
                sink: SINK.0 + (SINK.1 - SINK.0) * h(4),
                size: 0.014 + 0.008 * h(5),
            };
            let (at, _) = mote.at(0.0);
            commands.spawn((
                mote,
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(at).with_scale(Vec3::splat(1e-5)),
                NotShadowCaster,
            ));
        }
    }
}

/// Lit dust sinks through its light, turning slowly, and starts again at
/// the top: a speck however near, and never less than a pixel far off.
fn sink(
    time: Res<Time>,
    cams: Query<&Transform, (With<PlayerCamera>, Without<LitMote>)>,
    mut motes: Query<(&LitMote, &mut Transform)>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let t = time.elapsed_secs();
    for (m, mut tf) in &mut motes {
        let (p, k) = m.at(t);
        let to = p - cam.translation;
        let depth = to.dot(*cam.forward());
        let least = LIT_PX * depth.max(0.0) / px_per_unit();
        // It comes out of the dark at the top and is gone before the floor.
        let shown = smoothstep(0.0, 0.08, k) * (1.0 - smoothstep(0.88, 1.0, k));
        let glint = 0.7 + 0.3 * (t * 1.3 + m.angle * 5.0).sin();
        let size = shown_size(m.size.max(least), depth, to.length(), SPECK_PX);
        tf.translation = p;
        tf.rotation = cam.rotation;
        tf.scale = Vec3::splat((size * shown * glint).max(1e-5));
    }
}

/// How many pixels of the 320 x 240 view a world unit covers one unit in
/// front of the eye.
fn px_per_unit() -> f32 {
    crate::screen::HEIGHT as f32 / (2.0 * (FOV_DEGREES.to_radians() * 0.5).tan())
}

/// How large a mote of world size `size` is drawn at `depth` in front of
/// the eye (`distance` from it): never more than `max_px` pixels across,
/// and gone right at your eye.
fn shown_size(size: f32, depth: f32, distance: f32, max_px: f32) -> f32 {
    let largest = max_px * depth.max(0.0) / px_per_unit();
    // Never quite nothing: a transform scaled to zero has no inverse.
    (size.min(largest) * smoothstep(NEAR_FADE.0, NEAR_FADE.1, distance)).max(1e-5)
}

/// Fill the air for the place you're in; a new place gets new air.
#[allow(clippy::too_many_arguments)]
fn refill(
    mut commands: Commands,
    run: Res<Run>,
    assets: Res<MoteAssets>,
    cams: Query<&Transform, With<PlayerCamera>>,
    motes: Query<Entity, With<Mote>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut current: Local<Option<(Air, Handle<StandardMaterial>)>>,
) {
    let _span = crate::spans::span("motes:refill");
    let Ok(cam) = cams.single() else {
        return;
    };
    let air = Air::of(run.floor.place, run.floor.stage.map(|s| s.theme));
    if current.as_ref().is_some_and(|(a, _)| *a == air) {
        return;
    }
    for e in &motes {
        commands.entity(e).despawn();
    }
    if let Some((_, old)) = current.take() {
        materials.remove(&old);
    }
    let [r, g, b] = air.color;
    let dot = if air.wisps {
        &assets.dot
    } else {
        &assets.speck
    };
    let material = materials.add(StandardMaterial {
        base_color: Color::LinearRgba(LinearRgba::new(r, g, b, air.opacity)),
        base_color_texture: Some(dot.clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let centre = centre(cam);
    let max_px = if air.wisps { WISP_PX } else { SPECK_PX };
    for i in 0..air.count as u64 {
        let h = |k: u64| (zrpg_core::rng::mix64(i * 7 + k) % 10_000) as f32 / 10_000.0;
        let at = centre + (Vec3::new(h(1), h(2), h(3)) * 2.0 - 1.0) * HALF_BOX;
        let wander = (Vec3::new(h(4), h(5), h(6)) * 2.0 - 1.0) * air.wander;
        let size = air.size * (0.6 + 0.8 * h(7));
        let to = at - cam.translation;
        let shown = shown_size(size, to.dot(*cam.forward()), to.length(), max_px);
        commands.spawn((
            Mote {
                wander,
                phase: h(8) * std::f32::consts::TAU,
                size,
            },
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(shown)),
            NotShadowCaster,
        ));
    }
    *current = Some((air, material));
}

fn centre(cam: &Transform) -> Vec3 {
    cam.translation + cam.forward().with_y(0.0).normalize_or_zero() * AHEAD
}

/// Drift, wander, twinkle, face the camera, and wrap around the box; stay
/// a speck however near.
fn drift(
    time: Res<Time>,
    run: Res<Run>,
    cams: Query<&Transform, (With<PlayerCamera>, Without<Mote>)>,
    mut motes: Query<(&Mote, &mut Transform)>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let air = Air::of(run.floor.place, run.floor.stage.map(|s| s.theme));
    let (dt, t) = (time.delta_secs(), time.elapsed_secs());
    let centre = centre(cam);
    let max_px = if air.wisps { WISP_PX } else { SPECK_PX };
    for (m, mut tf) in &mut motes {
        // Wander in slow curls around the steady flow.
        let curl = Vec3::new(
            (t * 0.7 + m.phase).sin(),
            (t * 0.9 + m.phase * 1.3).cos(),
            (t * 0.6 + m.phase * 0.7).cos(),
        );
        let mut p = tf.translation + (air.flow + m.wander + curl * air.wander * 0.5) * dt;
        let rel = p - centre;
        let wrapped = Vec3::new(
            wrap(rel.x, HALF_BOX.x),
            wrap(rel.y, HALF_BOX.y),
            wrap(rel.z, HALF_BOX.z),
        );
        if wrapped != rel {
            p = centre + wrapped;
        }
        let glint = if air.twinkle > 0.0 {
            0.55 + 0.45 * (t * air.twinkle + m.phase).sin()
        } else {
            1.0
        };
        let to = p - cam.translation;
        let size = shown_size(m.size, to.dot(*cam.forward()), to.length(), max_px);
        tf.translation = p;
        tf.rotation = cam.rotation;
        tf.scale = Vec3::splat(size * glint);
    }
}

/// Bring `x` back into `-half..half`, coming in from the other side.
fn wrap(x: f32, half: f32) -> f32 {
    (x + half).rem_euclid(2.0 * half) - half
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motes_wrap_to_the_far_side() {
        assert_eq!(wrap(0.5, 1.0), 0.5);
        assert!((wrap(1.2, 1.0) - -0.8).abs() < 1e-5);
        assert!((wrap(-1.3, 1.0) - 0.7).abs() < 1e-5);
    }

    #[test]
    fn the_keeps_dust_is_a_few_dim_warm_specks() {
        // The fallen keep's dust is a few dim specks of its lanterns' amber:
        // thirty pale grey ones read to a blind judge as dead pixels on the
        // frame.
        let air = Air::of(Place::Dungeon, Some(Theme::FallenKeep));
        let [r, g, b] = air.color;
        assert!(r > g && g > b, "warm: {:?}", air.color);
        assert!(r < 0.7 && air.opacity <= 0.6, "dim: {:?}", air);
        assert!(air.count <= 12, "few: {}", air.count);
    }

    #[test]
    fn motes_stay_specks_however_near() {
        // 240 rows across 60 degrees: 207.8 pixels per unit, a unit off.
        let px = px_per_unit();
        assert!((px - 207.8).abs() < 0.1, "{px}");
        let airs = Theme::ALL
            .map(|t| Air::of(Place::Dungeon, Some(t)))
            .into_iter()
            .chain([Air::of(Place::Ruins, None), Air::of(Place::Dream(0), None)]);
        for air in airs {
            let max_px = if air.wisps { WISP_PX } else { SPECK_PX };
            // The largest mote of each air, from right at your eye out.
            for depth in [0.1, 0.35, 0.5, 1.0, 2.0, 4.0, 8.0] {
                let shown = shown_size(air.size * 1.4, depth, depth, max_px) * px / depth;
                assert!(shown <= max_px + 1e-3, "{air:?}: {shown} px at {depth}");
            }
        }
        // Right at your eye, a mote is gone; far off, it keeps its size.
        assert!(shown_size(0.028, 0.2, 0.25, SPECK_PX) < 1e-4);
        assert_eq!(shown_size(0.028, 6.0, 6.0, SPECK_PX), 0.028);
    }

    #[test]
    fn dust_sinks_inside_its_light() {
        for kind in Kind::ALL {
            let Some(dust) = LitDust::of(kind) else {
                // Only light falling through open air shows its dust.
                assert!(!matches!(kind, Kind::MoonGrate | Kind::CeilingLantern));
                continue;
            };
            // A few specks; a moonbeam (the haunted halls' one great light)
            // glitters with more.
            let most = if kind == Kind::MoonGrate { 28 } else { 16 };
            assert!(dust.count > 0 && dust.count <= most, "{kind:?}");
            assert!(dust.bottom > 0.0 && dust.top < WALL_HEIGHT && dust.bottom < dust.top);
            // Inside the light's own cone, all the way down.
            let fixture_top = match kind {
                Kind::MoonGrate => rig::at::GRATE_LIGHT,
                _ => rig::at::LANTERN_TOP,
            };
            let cone = rig::motif(match kind {
                Kind::MoonGrate => Theme::Haunted,
                _ => Theme::FallenKeep,
            })
            .key
            .cone
            .unwrap();
            for (y, r) in [(dust.top, dust.radius.0), (dust.bottom, dust.radius.1)] {
                let wide = (fixture_top - y) * cone.outer.tan();
                assert!(
                    r <= wide.max(rig::at::GRATE_SIZE * 0.5),
                    "{kind:?}: {r} at {y}"
                );
            }
            // And out of the lane's way it never needs to be: it is dust.
            for (out, start) in [(0.0, 0.0), (1.0, 0.3), (0.5, 0.99)] {
                let mote = LitMote {
                    axis: Vec3::new(3.5, 0.0, 4.5),
                    dust,
                    angle: 1.0,
                    out,
                    start,
                    sink: SINK.1,
                    size: 0.02,
                };
                for step in 0..200 {
                    let (p, k) = mote.at(step as f32 * 0.37);
                    assert!((0.0..1.0).contains(&k));
                    assert!(p.y >= dust.bottom - 1e-4 && p.y <= dust.top + 1e-4);
                    let off = (p - mote.axis).with_y(0.0).length();
                    assert!(off <= dust.radius.1 + 1e-4, "{kind:?}: {off} from its axis");
                }
            }
        }
    }

    #[test]
    fn every_place_has_its_own_air() {
        let mut seen = Vec::new();
        for theme in Theme::ALL {
            let air = Air::of(Place::Dungeon, Some(theme));
            assert!(air.count > 0);
            seen.push(air);
        }
        seen.push(Air::of(Place::Ruins, None));
        // The crypt keeps the plain dust; the others differ from it.
        let distinct = seen
            .iter()
            .filter(|a| **a != Air::of(Place::Dungeon, Some(Theme::Crypt)))
            .count();
        assert_eq!(distinct, seen.len() - 1);
    }
}
