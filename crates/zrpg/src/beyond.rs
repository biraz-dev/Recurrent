//! The next area, seen live through the arch: walk up to the way on and
//! the place beyond it is there in the opening, lit by its own lights,
//! in its own air, moving as you move, as through any doorway.
//!
//! Once the next area is made ahead (`ahead.rs`, [`Stage::Made`]), it is
//! built for real, as the level it will be, under one root ([`Area`]) on a
//! render layer of its own ([`LAYER`]), in its own grid coordinates: its
//! lights burn, but only the eye that looks into it sees them, so each
//! view stays within its rig and a torch. That eye, [`BeyondCamera`],
//! stands where yours would stand were the two doorways one: the way on's
//! doorway here ([`Door`], written by `level.rs` into [`Doorway`]) and the
//! arch you arrive through there are joined by a map ([`DoorMap`]: a
//! quarter turn or more, and the difference in the places' eye heights),
//! and each frame the eye beyond is the map of yours. It sees only what
//! lies past its doorway (an oblique near plane on it) and draws only the
//! part of the picture the opening covers (a sub-view cropped to it), into
//! a canvas of its own.
//!
//! Across the opening stands a window ([`ArchWindow`]), drawn in the stone
//! round it but writing nothing but its depth and a clear picture (alpha
//! 0, `depth_grade.wgsl`); the screen's portal layer (`screen.rs`) lays
//! the other canvas under the picture wherever it is clear. So the arch,
//! its frame, a creature or a flame before it all stand in front of the
//! place beyond, and the place beyond lies behind them.
//!
//! The eye beyond is alive from the start, drawing one pixel, so its first
//! real picture costs no more than any other. Where the next area is not
//! made, nothing changes: the glimpse, and the walk through as it was. The
//! window opens at once where you cannot see it (the arch off screen, or
//! more than [`LIVE_FAR`] cells off); in view and near, the glimpse gives
//! way to it pixel by pixel, in the art's own dither, over [`REVEAL_SECS`].
//!
//! When the walk through is done, the area is let go: hidden at once, and
//! taken down a few pieces a frame ([`RETIRE_A_FRAME`]).

use bevy::app::{HierarchyPropagatePlugin, Propagate, PropagateSet};
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::camera::{SubCameraView, Viewport};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use bevy::render::camera::MipBias;
use zrpg_core::{Floor, Game, Place};

use crate::ahead::{Ahead, AheadBudget, Stage};
use crate::atmosphere::{CameraLook, GradedMaterial, Look, camera_look_at};
use crate::dream_sky::{SkyAssets, SkyMaterial};
use crate::level::{LevelMaking, cell_center, grid_dir};
use crate::lighting::TorchAssets;
use crate::mist::MistAssets;
use crate::screen::{BeyondCanvas, Canvas};
use crate::view::{EYE_BACK, FOV_DEGREES, PlayerCamera};
use crate::{Frame, Run, arch};

/// The render layer the next area is built on, seen only by the eye
/// beyond. Everything else (this area, creatures, spells, the motes) is
/// on layer 0, seen only by yours.
pub const LAYER: usize = 1;
/// The window opens at once where you cannot see it: off screen, or more
/// than this many cells off (on the grid)...
pub const LIVE_FAR: f32 = 3.0;
/// ...and in view and near, gives way to the next area over this long.
pub const REVEAL_SECS: f32 = 0.5;
/// Pieces of an area let go taken down a frame (each with what hangs
/// under it), at most.
pub const RETIRE_A_FRAME: usize = 24;
/// The eye's near plane (as yours).
const NEAR: f32 = 0.05;

/// The eye that looks into the next area.
#[derive(Component)]
pub struct BeyondCamera;

/// Its torch: yours, as the next place holds it.
#[derive(Component)]
struct BeyondTorch;

/// The root of the next area, built for real (`LAYER`).
#[derive(Component)]
pub struct BeyondArea;

/// The window across the way on's opening (`level.rs`).
#[derive(Component)]
pub struct ArchWindow;

/// A dream's sky over the next area, kept round the eye beyond.
#[derive(Component)]
pub(crate) struct BeyondSky;

/// A doorway: the middle of its opening on the floor (`at`), the way
/// through it (`f`: level, a unit), and its opening's outline in the world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Door {
    pub at: Vec3,
    pub f: Vec3,
    pub outline: Vec<Vec3>,
}

/// The level in view's way on, as `level.rs` built it: which floor, its
/// doorway, its window (hidden until the next area shows through it) and
/// its glimpse.
#[derive(Resource, Default, Clone, Debug)]
pub struct Doorway {
    pub floor: Option<(u64, u32)>,
    pub door: Option<Door>,
    pub window: Option<Entity>,
    pub card: Option<Entity>,
}

/// The map T from one doorway onto another: the middle of the one onto the
/// middle of the other, turned (a quarter turn at a time) so that the way
/// through the one is the way through the other, and scaled about it by
/// the places' eye heights, the other's to the one's (the ruins and the
/// dreams stand the eye higher), so an eye standing at the one, as high
/// as its place stands it, maps to an eye at the other as high as that
/// place stands it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorMap {
    from: Vec3,
    to: Vec3,
    turn: Quat,
    angle: f32,
    scale: f32,
    /// How far past the far doorway the eye comes to rest (the middle of
    /// the cell you arrive in), in its units.
    rest_in: f32,
}

impl DoorMap {
    /// From the doorway at `from` (its middle, the way through it) onto
    /// `to`, scaled by `scale`.
    pub fn new(from: (Vec3, Vec3), to: (Vec3, Vec3), scale: f32) -> DoorMap {
        let (a, b) = (from.1.with_y(0.0), to.1.with_y(0.0));
        let angle = a.cross(b).y.atan2(a.dot(b));
        // A grid's doorways turn by quarter turns.
        let angle = (angle / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
        DoorMap {
            from: from.0,
            to: to.0,
            turn: Quat::from_rotation_y(angle),
            angle,
            scale,
            rest_in: 0.5,
        }
    }

    /// How far past the far doorway the eye comes to rest.
    pub fn rest_in(&self) -> f32 {
        self.rest_in
    }

    pub fn point(&self, p: Vec3) -> Vec3 {
        self.to + self.turn * ((p - self.from) * self.scale)
    }

    pub fn dir(&self, v: Vec3) -> Vec3 {
        self.turn * v
    }

    pub fn rotation(&self, q: Quat) -> Quat {
        self.turn * q
    }

    /// How far it turns about the vertical (radians, a quarter turn at a
    /// time).
    pub fn yaw(&self) -> f32 {
        self.angle
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// An eye's pose, mapped (its size kept).
    pub fn transform(&self, t: &Transform) -> Transform {
        Transform {
            translation: self.point(t.translation),
            rotation: self.rotation(t.rotation),
            scale: t.scale,
        }
    }

    /// T⁻¹: the other doorway back onto this one.
    pub fn inverse(&self) -> DoorMap {
        DoorMap {
            from: self.to,
            to: self.from,
            turn: self.turn.inverse(),
            angle: -self.angle,
            scale: 1.0 / self.scale,
            rest_in: 0.5,
        }
    }
}

/// Where you arrive on `floor`: the doorway of the arch you arrive through
/// (its middle on the floor, and the way through it, into the room).
///
/// A dream's arch you arrive through stands before its room's wall, the
/// kit's wall a little proud of the cell's edge behind it
/// (`ways::BLIND_OUT`), so its doorway is taken at the arch's front, clear
/// of both: nothing of the wall behind it is ever seen from behind.
pub fn arrival_door(floor: &Floor) -> (Vec3, Vec3) {
    let (at, f) = match crate::ways::arrival_face(floor) {
        Some(p) => (p.mid.with_y(0.0), -p.f),
        None => {
            let f = grid_dir(floor.start_facing);
            (cell_center(floor.start) - f * 0.5, f)
        }
    };
    (at + f * arrival_out(floor), f)
}

/// How far into the room the doorway you arrive through stands from the
/// cell's edge (see [`arrival_door`]).
fn arrival_out(floor: &Floor) -> f32 {
    match floor.place {
        Place::Dream(_) => crate::ways::BLIND_OUT + crate::ways::GATE_DEPTH + 0.01,
        _ => 0.0,
    }
}

/// The map from `here`'s way on (`door`) onto the arch you arrive through
/// on `next`.
pub fn door_map(door: &Door, here: &Floor, next: &Floor) -> DoorMap {
    let scale = Look::of(next).eye_height / Look::of(here).eye_height.max(1e-3);
    let mut map = DoorMap::new((door.at, door.f), arrival_door(next), scale);
    map.rest_in = 0.5 - arrival_out(next);
    map
}

/// The next area as built: its root, which floor it is and which it is
/// seen from, the map between their doorways, its air, how far its window
/// has opened, and frames since it was built.
#[derive(Clone, Debug)]
struct Area {
    root: Entity,
    floor: (u64, u32),
    from: (u64, u32),
    map: DoorMap,
    /// The doorway you arrive through there: its middle and the way in.
    to: (Vec3, Vec3),
    look: CameraLook,
    far: f32,
    mip_bias: f32,
    torch: Look,
    reveal: f32,
    age: u32,
}

/// The next area seen through the arch, and what is being let go.
#[derive(Resource, Default)]
pub struct Beyond {
    area: Option<Area>,
    retiring: Vec<Entity>,
}

impl Beyond {
    /// Seen from `from` through its window (open, or opening: a walk
    /// through opens it the rest of the way by the doorway): the map
    /// between the two doorways.
    pub fn live(&self, from: (u64, u32)) -> Option<DoorMap> {
        self.area
            .as_ref()
            .filter(|a| a.from == from && a.age > SHOWN_AFTER)
            .map(|a| a.map)
    }

    /// Whether the next area is built (for tests and tools).
    pub fn built(&self) -> Option<(u64, u32)> {
        self.area.as_ref().map(|a| a.floor)
    }

    /// How far the window has opened, if the area is built.
    pub fn reveal(&self) -> Option<f32> {
        self.area.as_ref().map(|a| a.reveal)
    }

    /// The root of the next area, while it stands.
    pub fn root(&self) -> Option<Entity> {
        self.area.as_ref().map(|a| a.root)
    }

    /// The colour the next area's torches burn, while it stands.
    pub fn torch(&self) -> Option<Color> {
        self.area.as_ref().map(|a| a.torch.torch)
    }

    /// Areas let go, still being taken down.
    pub fn retiring(&self) -> usize {
        self.retiring.len()
    }

    /// As if the area `floor` stood seen live from `from` through its
    /// window, mapped by `map` (for tests of the walk through).
    #[cfg(test)]
    pub(crate) fn seen_live(from: (u64, u32), floor: (u64, u32), map: DoorMap) -> Beyond {
        Beyond {
            area: Some(Area {
                root: Entity::PLACEHOLDER,
                floor,
                from,
                map,
                to: (Vec3::ZERO, Vec3::Z),
                look: CameraLook::of(&Look::DUNGEON),
                far: Look::DUNGEON.view_distance,
                mip_bias: 0.0,
                torch: Look::DUNGEON,
                reveal: 1.0,
                age: SHOWN_AFTER + 1,
            }),
            retiring: Vec::new(),
        }
    }

    /// Take `root` down a few pieces a frame (hide it first).
    pub fn let_go(&mut self, root: Entity) {
        self.retiring.push(root);
    }
}

/// Frames after it is spawned that the area waits before it shows: its
/// layer is handed down to every piece of it meanwhile.
const SHOWN_AFTER: u32 = 1;

/// Both eyes as they stand this frame (yours, and the eye beyond while it
/// looks), and the next place's air and torch colour: for what turns to
/// face the eye that sees it (flames, halos, props), and what burns in
/// its place's colour.
#[derive(Resource, Default, Clone, Debug)]
pub struct Eyes {
    pub main: Option<Transform>,
    pub beyond: Option<Transform>,
    pub beyond_fog: f32,
    pub beyond_torch: Option<Color>,
}

impl Eyes {
    /// The eye that sees what is on `layers` (none: yours).
    pub fn of(&self, layers: Option<&RenderLayers>) -> Option<Transform> {
        match layers {
            Some(l) if l.intersects(&RenderLayers::layer(LAYER)) => self.beyond.or(self.main),
            _ => self.main,
        }
    }

    /// Whether `layers` is the next area's.
    pub fn beyond(layers: Option<&RenderLayers>) -> bool {
        layers.is_some_and(|l| l.intersects(&RenderLayers::layer(LAYER)))
    }
}

/// The systems that pose the eye beyond (after yours): what faces an eye
/// runs after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Posed;

pub struct BeyondPlugin;

impl Plugin for BeyondPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Beyond>()
            .init_resource::<Doorway>()
            .init_resource::<Eyes>()
            .add_plugins(HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate))
            .configure_sets(
                PostUpdate,
                PropagateSet::<RenderLayers>::default()
                    .before(VisibilitySystems::VisibilityPropagate),
            )
            .add_systems(Startup, spawn_camera)
            .add_systems(
                Update,
                (
                    (let_go, build, open)
                        .chain()
                        .after(crate::ahead::Made)
                        .after(Frame::Present),
                    pose.in_set(Posed)
                        .in_set(Frame::Present)
                        .after(crate::view::Eye)
                        .after(crate::atmosphere::apply_look),
                    take_down.after(crate::ahead::Made),
                ),
            );
    }
}

/// The eye beyond, from the start: drawing one pixel until there is
/// something to see.
fn spawn_camera(mut commands: Commands, canvas: Option<Res<BeyondCanvas>>, run: Res<Run>) {
    let Some(canvas) = canvas else {
        return;
    };
    let look = Look::of(&run.floor);
    let full = Canvas::default();
    commands
        .spawn((
            BeyondCamera,
            Camera3d::default(),
            Camera {
                order: -1,
                clear_color: ClearColorConfig::Custom(look.sky),
                viewport: Some(idle_viewport()),
                sub_camera_view: Some(idle_sub_view(&full)),
                ..default()
            },
            bevy::camera::RenderTarget::from(canvas.0.clone()),
            // Your eye's projection (a projection of another kind would
            // draw with pipelines of its own, made the first time it looks).
            Projection::Perspective(PerspectiveProjection {
                fov: FOV_DEGREES.to_radians(),
                near: NEAR,
                far: look.view_distance,
                aspect_ratio: full.width as f32 / full.height as f32,
                ..default()
            }),
            // As yours, so it draws with your pipelines.
            Tonemapping::ReinhardLuminance,
            Msaa::Off,
            bevy::camera::Exposure { ev100: 6.4 },
            AmbientLight {
                color: look.ambient_color,
                brightness: look.ambient_brightness,
                ..default()
            },
            DistanceFog {
                color: look.fog_color(),
                falloff: look.fog.clone(),
                ..default()
            },
            RenderLayers::layer(LAYER),
            Transform::default(),
        ))
        .with_children(|eye| {
            let torch = look.hand_torch;
            eye.spawn((
                BeyondTorch,
                PointLight {
                    intensity: torch.lumens,
                    range: torch.range,
                    radius: 0.05,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(torch.held_at),
                RenderLayers::layer(LAYER),
            ));
            eye.spawn((
                BeyondTorch,
                SpotLight {
                    intensity: torch.lumens,
                    range: torch.range,
                    radius: 0.05,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(torch.held_at),
                RenderLayers::layer(LAYER),
                Visibility::Hidden,
            ));
        });
}

fn idle_viewport() -> Viewport {
    Viewport {
        physical_position: UVec2::ZERO,
        physical_size: UVec2::ONE,
        ..default()
    }
}

fn idle_sub_view(canvas: &Canvas) -> SubCameraView {
    SubCameraView {
        full_size: UVec2::new(canvas.width, canvas.height),
        offset: Vec2::ZERO,
        size: UVec2::ONE,
    }
}

/// What building the next area asks for, besides the level's making.
#[derive(SystemParam)]
struct Building<'w> {
    torch: Option<Res<'w, TorchAssets>>,
    sky: Option<Res<'w, SkyAssets>>,
    skies: Option<ResMut<'w, Assets<SkyMaterial>>>,
    mist: Option<Res<'w, MistAssets>>,
    contact: Option<Res<'w, crate::contact::ContactAssets>>,
}

/// Whether the next area is ever seen live (`ZRPG_BEYOND=0` keeps every
/// arch on its glimpse, for comparing).
fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ZRPG_BEYOND").map_or(true, |v| v != "0"))
}

/// The floor the way on here leads to, if the run's next (a tool's arch
/// leading elsewhere shows its glimpse).
fn next_floor(run: &Game, told: Option<&arch::ArchLeadsTo>) -> (u64, u32) {
    let next = (run.run_seed, run.depth + 1);
    match told.and_then(|t| t.0) {
        Some(t) if t != next => (u64::MAX, u32::MAX),
        _ => next,
    }
}

/// Build the next area for real, once it is made ahead and this area's
/// way on stands built.
#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    run: Res<Run>,
    told: Option<Res<arch::ArchLeadsTo>>,
    mut ahead: ResMut<Ahead>,
    doorway: Res<Doorway>,
    mut beyond: ResMut<Beyond>,
    mut make: LevelMaking,
    mut building: Building,
    mut creatures: Option<ResMut<crate::enemies::EnemyAssets>>,
    eyes: Res<Eyes>,
) {
    if beyond.area.is_some() || !run.player.is_alive() || !enabled() {
        return;
    }
    let here = (run.run_seed, run.depth);
    let next = next_floor(&run, told.as_deref());
    if ahead.stage() != (Some(next), Stage::Made) || doorway.floor != Some(here) {
        return;
    }
    let (Some(door), Some(_)) = (doorway.door.as_ref(), doorway.window) else {
        return;
    };
    let Some(game) = crate::ahead::next_game(&run) else {
        return;
    };
    if building.torch.is_none() {
        return;
    }
    let _span = crate::spans::span("beyond:build");
    let map = door_map(door, &run.floor, &game.floor);
    let look = Look::of(&game.floor);
    let id = (game.run_seed, game.depth);
    let dreaming = matches!(game.floor.place, Place::Dream(_));
    let (plan, pictures) = ahead.made_mut();
    let Some(plan) = plan.filter(|p| p.floor == id && p.made()) else {
        return;
    };
    // The afterglow of this place in the arch you arrive through, as it
    // first burns, where the next area's lights leave room for it.
    let glow = (plan.lights() + 2 <= crate::rig::MAX_LIGHTS + 1)
        .then(|| plan.glow(run.floor.whereabouts(), &game.floor, false))
        .flatten();
    let glowing = glow.is_some();
    let mut root = commands.spawn((
        BeyondArea,
        Transform::IDENTITY,
        Visibility::Hidden,
        Propagate(RenderLayers::layer(LAYER)),
    ));
    let Building {
        torch,
        sky,
        skies,
        mist,
        contact,
    } = &mut building;
    let contact = contact.as_deref();
    let Some(torch) = torch.as_deref() else {
        return;
    };
    // Its plain torches burn in its own place's colour, in materials of
    // their own (`lighting::flicker` keeps them so), never in this one's.
    let torch = &torch.beyond();
    root.with_children(|parent| {
        let (ruins, meshes, images, graded, plain) = make.parts();
        plan.spawn_area(parent, torch, ruins, plain, glow, false);
        if let Some(pictures) = pictures {
            crate::prop_view::spawn_beyond(
                parent,
                plan.orders(),
                &game.floor,
                pictures,
                torch,
                meshes,
                images,
                graded,
                plain,
                (contact, plan.ground()),
            );
        }
        if dreaming && let Some(skies) = skies.as_mut() {
            crate::dream_sky::spawn_beyond(parent, &game.floor, sky.as_deref(), skies);
        }
        crate::mist::spawn_drawn(
            parent,
            &game.floor,
            id,
            mist.as_deref(),
            meshes,
            graded,
            true,
        );
        // Its residents, as they stand when it comes into view.
        if let Some(creatures) = creatures.as_deref_mut() {
            crate::enemies::spawn_beyond(
                parent,
                &game,
                &run.next_residents(),
                (creatures, meshes, images, graded),
                contact,
                plain,
                plan.ground(),
            );
        }
    });
    let root = root.id();
    // Opened at once where you cannot see the arch; else it gives way.
    let unseen = eyes.main.is_none_or(|eye| {
        let d = eye.translation - door.at;
        d.x.abs() + d.z.abs() > LIVE_FAR + 0.5 || window_rect(eye, &door.outline).is_none()
    });
    beyond.area = Some(Area {
        root,
        floor: id,
        from: here,
        map,
        to: arrival_door(&game.floor),
        look: camera_look_at(game.floor.whereabouts()),
        far: look.view_distance,
        mip_bias: look.mip_bias,
        torch: look,
        reveal: if unseen { 1.0 } else { 0.0 },
        age: 0,
    });
    info!(
        "beyond: floor {} built behind the arch ({} lights{}), its window {}",
        game.depth,
        plan.lights(),
        if glowing { " and the afterglow" } else { "" },
        if unseen { "open" } else { "opening" }
    );
}

/// Show the area once its layer is handed down, and open the window: at
/// once, or pixel by pixel; once it is open, the glimpse behind it goes.
#[allow(clippy::too_many_arguments)]
fn open(
    time: Res<Time>,
    passage: Option<Res<arch::Passage>>,
    mut beyond: ResMut<Beyond>,
    doorway: Res<Doorway>,
    mut shown: Query<&mut Visibility>,
    windows: Query<&MeshMaterial3d<GradedMaterial>, With<ArchWindow>>,
    mut graded: ResMut<Assets<GradedMaterial>>,
) {
    let Some(area) = beyond.area.as_mut() else {
        return;
    };
    area.age = area.age.saturating_add(1);
    if area.age <= SHOWN_AFTER {
        return;
    }
    if let Ok(mut v) = shown.get_mut(area.root) {
        v.set_if_neq(Visibility::Inherited);
    }
    if doorway.floor != Some(area.from) {
        return;
    }
    // A walk through opens it the rest of the way by the doorway.
    if let Some(p) = passage.as_ref().filter(|p| p.way.is_some()) {
        area.reveal = area.reveal.max(p.look);
    }
    if area.reveal < 1.0 && area.age > SHOWN_AFTER + 1 {
        area.reveal =
            (area.reveal + time.delta_secs().min(arch::FRAME_CLAMP) / REVEAL_SECS).min(1.0);
    }
    if let Some(window) = doorway.window {
        if let Ok(mut v) = shown.get_mut(window) {
            v.set_if_neq(Visibility::Inherited);
        }
        if let Ok(material) = windows.get(window)
            && graded
                .get(&material.0)
                .is_some_and(|m| m.extension.window() != Some(area.reveal))
            && let Some(mut m) = graded.get_mut(&material.0)
        {
            m.extension.set_window(area.reveal);
        }
    }
    if area.reveal >= 1.0
        && let Some(card) = doorway.card
        && let Ok(mut v) = shown.get_mut(card)
    {
        v.set_if_neq(Visibility::Hidden);
    }
}

/// Let the area go once it is no longer the one ahead (the walk through
/// is done, or a new run, a death, a restart or a tool's floor): hidden at
/// once, taken down over the next frames.
fn let_go(
    run: Res<Run>,
    told: Option<Res<arch::ArchLeadsTo>>,
    ahead: Res<Ahead>,
    doorway: Res<Doorway>,
    mut beyond: ResMut<Beyond>,
    mut shown: Query<&mut Visibility>,
) {
    let Some(area) = beyond.area.as_ref() else {
        return;
    };
    let here = (run.run_seed, run.depth);
    let next = next_floor(&run, told.as_deref());
    let stands = area.from == here
        && area.floor == next
        && ahead.stage() == (Some(next), Stage::Made)
        && doorway.floor == Some(here)
        && run.player.is_alive();
    if stands {
        return;
    }
    let root = area.root;
    beyond.area = None;
    if let Ok(mut v) = shown.get_mut(root) {
        v.set_if_neq(Visibility::Hidden);
    }
    // The window here (if this level still stands) closes, and the glimpse
    // comes back.
    if doorway.floor == Some(here) {
        if let Some(window) = doorway.window
            && let Ok(mut v) = shown.get_mut(window)
        {
            v.set_if_neq(Visibility::Hidden);
        }
        if let Some(card) = doorway.card
            && let Ok(mut v) = shown.get_mut(card)
        {
            v.set_if_neq(Visibility::Inherited);
        }
    }
    beyond.retiring.push(root);
    debug!("beyond: let go of the area seen through the arch");
}

/// Take down what has been let go, a few pieces a frame.
fn take_down(
    mut commands: Commands,
    mut beyond: ResMut<Beyond>,
    budget: Res<AheadBudget>,
    children: Query<&Children>,
) {
    let _span = crate::spans::span("beyond:take_down");
    let mut left = RETIRE_A_FRAME.min(budget.steps as usize);
    while let Some(&root) = beyond.retiring.first() {
        if left == 0 {
            return;
        }
        match children.get(root) {
            Ok(kids) if !kids.is_empty() => {
                for kid in kids.iter().take(left) {
                    commands.entity(kid).try_despawn();
                }
                return;
            }
            _ => {
                commands.entity(root).try_despawn();
                beyond.retiring.remove(0);
                left -= 1;
            }
        }
    }
}

/// Where the window (`outline`, in the world) lies on the canvas, seen
/// from `eye`: its bounding rectangle in canvas pixels (x, y from the top
/// left, width, height), a pixel wider all round; none if it is not in
/// view.
fn window_rect(eye: Transform, outline: &[Vec3]) -> Option<URect> {
    window_rect_on(eye, outline, &Canvas::default())
}

fn window_rect_on(eye: Transform, outline: &[Vec3], canvas: &Canvas) -> Option<URect> {
    if outline.len() < 3 {
        return None;
    }
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let view = eye.to_matrix().inverse();
    let clip = Mat4::perspective_infinite_reverse_rh(FOV_DEGREES.to_radians(), w / h, NEAR);
    // In view space, clipped to the near plane.
    let pts: Vec<Vec3> = outline.iter().map(|&p| view.transform_point3(p)).collect();
    let mut kept = Vec::new();
    for (i, &a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        let (ina, inb) = (a.z <= -NEAR, b.z <= -NEAR);
        if ina {
            kept.push(a);
        }
        if ina != inb {
            let t = (-NEAR - a.z) / (b.z - a.z);
            kept.push(a + (b - a) * t);
        }
    }
    if kept.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for p in kept {
        let c = clip * p.extend(1.0);
        let ndc = c.truncate() / c.w;
        let px = Vec2::new((ndc.x + 1.0) * 0.5 * w, (1.0 - ndc.y) * 0.5 * h);
        lo = lo.min(px);
        hi = hi.max(px);
    }
    let lo = (lo.floor() - Vec2::ONE).max(Vec2::ZERO);
    let hi = (hi.ceil() + Vec2::ONE).min(Vec2::new(w, h));
    if hi.x <= lo.x || hi.y <= lo.y {
        return None;
    }
    Some(URect::from_corners(lo.as_uvec2(), hi.as_uvec2()))
}

/// `rect` grown about its middle to the canvas's shape (`full`), inside
/// the canvas.
fn canvas_shaped(rect: URect, full: UVec2) -> URect {
    let aspect = full.x as f32 / full.y.max(1) as f32;
    let (w, h) = (rect.width().max(1) as f32, rect.height().max(1) as f32);
    let (w, h) = if w / h < aspect {
        (h * aspect, h)
    } else {
        (w, w / aspect)
    };
    let size = Vec2::new(w.round(), h.round()).min(full.as_vec2());
    let mid = rect.center().as_vec2();
    let lo = (mid - size * 0.5)
        .round()
        .clamp(Vec2::ZERO, full.as_vec2() - size);
    URect::from_corners(lo.as_uvec2(), (lo + size).as_uvec2())
}

/// The plane of the far doorway (`at`, the way in `f`), in the view space
/// of an eye at `eye`, as a near clip plane: its normal away from the eye,
/// and minus its distance. None if the eye is not before it.
fn clip_plane(eye: &Transform, at: Vec3, f: Vec3) -> Option<Vec4> {
    if (eye.translation - at).dot(f) > -1e-3 {
        return None;
    }
    let inv = eye.rotation.inverse();
    let n = inv * f;
    let q = inv * (at - eye.translation);
    Some(n.extend(-n.dot(q)))
}

/// Pose the eye beyond: the map of yours; seeing only what lies past the
/// far doorway, through the part of the picture the window covers; in the
/// next place's air. With nothing to see, one pixel.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn pose(
    mut commands: Commands,
    time: Res<Time>,
    beyond: Res<Beyond>,
    doorway: Res<Doorway>,
    canvas: Option<Res<Canvas>>,
    mut eyes: ResMut<Eyes>,
    main: Query<&Transform, (With<PlayerCamera>, Without<BeyondCamera>)>,
    mut cams: Query<
        (
            Entity,
            &mut Transform,
            &mut Camera,
            &mut Projection,
            &mut DistanceFog,
            &mut AmbientLight,
        ),
        (With<BeyondCamera>, Without<PlayerCamera>),
    >,
    mut points: Query<&mut PointLight, With<BeyondTorch>>,
    mut spots: Query<(&mut SpotLight, &mut Visibility), With<BeyondTorch>>,
    mut skies: Query<
        &mut Transform,
        (
            With<BeyondSky>,
            Without<BeyondCamera>,
            Without<PlayerCamera>,
        ),
    >,
    mut dressed: Local<Option<(u64, u32)>>,
) {
    let main = main.single().ok().copied();
    eyes.main = main;
    let canvas = canvas.map(|c| *c).unwrap_or_default();
    let Ok((entity, mut at, mut camera, mut projection, mut fog, mut ambient)) = cams.single_mut()
    else {
        return;
    };
    let full = UVec2::new(canvas.width, canvas.height);
    let area = beyond
        .area
        .as_ref()
        .filter(|a| a.age > SHOWN_AFTER && doorway.floor == Some(a.from));
    let looking = area
        .zip(main)
        .zip(doorway.door.as_ref())
        .and_then(|((a, eye), door)| {
            let to = a.map.transform(&eye);
            let plane = clip_plane(&to, a.to.0, a.to.1)?;
            let rect = window_rect_on(eye, &door.outline, &canvas)?;
            Some((a, to, plane, rect))
        });
    let Some((area, to, plane, rect)) = looking else {
        eyes.beyond = None;
        let idle = idle_sub_view(&canvas);
        if camera.sub_camera_view != Some(idle) {
            camera.sub_camera_view = Some(idle);
            camera.viewport = Some(idle_viewport());
        }
        return;
    };
    *at = to;
    eyes.beyond = Some(to);
    // A dream's sky round it.
    for mut sky in &mut skies {
        sky.translation = to.translation;
    }
    eyes.beyond_fog = match area.torch.fog {
        bevy::pbr::FogFalloff::ExponentialSquared { density }
        | bevy::pbr::FogFalloff::Exponential { density } => density,
        _ => 0.0,
    };
    eyes.beyond_torch = Some(area.torch.torch);
    // Cropped to the window, in the canvas's own shape: the projection
    // takes its shape from the crop, and culls by it (centred), so a crop
    // of the canvas's shape culls by the whole view.
    let rect = canvas_shaped(rect, full);
    let sub = SubCameraView {
        full_size: full,
        offset: rect.min.as_vec2(),
        size: rect.size(),
    };
    if camera.sub_camera_view != Some(sub) {
        camera.sub_camera_view = Some(sub);
        camera.viewport = Some(Viewport {
            physical_position: rect.min,
            physical_size: rect.size(),
            ..default()
        });
    }
    if let Projection::Perspective(p) = projection.as_mut() {
        p.near_clip_plane = plane;
        p.far = area.far;
    }
    // Its air, once for each area.
    if *dressed != Some(area.floor) {
        *dressed = Some(area.floor);
        area.look.apply(&mut camera, &mut fog, &mut ambient);
        if area.mip_bias == 0.0 {
            commands.entity(entity).remove::<MipBias>();
        } else {
            commands.entity(entity).insert(MipBias(area.mip_bias));
        }
    }
    // Its torch: yours, as the next place holds it.
    let t = time.elapsed_secs();
    let k = crate::lighting::hand_torch_flicker(t);
    let look = &area.torch;
    let hood = look.hand_torch.cone;
    let (spill, spill_range) = look.hand_torch.spill;
    for mut light in &mut points {
        let (base, range) = match hood {
            None => (look.hand_torch.lumens, look.hand_torch.range),
            Some(_) => (spill, spill_range),
        };
        light.intensity = base * k;
        light.range = range;
        light.color = look.torch;
    }
    for (mut light, mut shown) in &mut spots {
        shown.set_if_neq(if hood.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some((inner, outer)) = hood {
            light.intensity = look.hand_torch.lumens * k;
            light.range = look.hand_torch.range;
            light.inner_angle = inner;
            light.outer_angle = outer;
            light.color = look.torch;
        }
    }
}

/// Where the eye beyond stands for an eye of yours at `eye`, before the
/// handover: for tools and tests.
pub fn eye_beyond(map: &DoorMap, eye: &Transform) -> Transform {
    map.transform(eye)
}

/// The pose of an eye (`EYE_BACK` behind it) through the map: the eye
/// itself is mapped, so it stands as far back from where it goes as
/// yours does here, whatever the scale.
pub fn map_pose(map: &DoorMap, pos: Vec3, yaw: f32) -> (Vec3, f32) {
    let back = Quat::from_rotation_y(yaw) * Vec3::Z * EYE_BACK;
    let eye = map.point(pos + back);
    let yaw = yaw + map.yaw();
    (eye - Quat::from_rotation_y(yaw) * Vec3::Z * EYE_BACK, yaw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::Facing;

    use crate::ahead::tests::{go_through, level_app, ruins, until_made};
    use crate::testing;

    fn beyond_app(game: Game) -> App {
        let mut app = level_app(game, u32::MAX);
        app.add_plugins(BeyondPlugin);
        app
    }

    fn beyond(app: &App) -> &Beyond {
        app.world().resource::<Beyond>()
    }

    fn shown(app: &App, e: Option<Entity>) -> Option<Visibility> {
        e.and_then(|e| app.world().get::<Visibility>(e).copied())
    }

    /// The lights each eye sees: yours (layer 0) and the eye beyond's,
    /// each with its torch.
    fn lights_by_eye(app: &mut App) -> (usize, usize) {
        let world = app.world_mut();
        let mut q = world.query_filtered::<
            (Option<&RenderLayers>, Option<&Visibility>),
            Or<(With<PointLight>, With<SpotLight>)>,
        >();
        let (mut here, mut there) = (1, 1);
        for (layers, shown) in q.iter(world) {
            if shown == Some(&Visibility::Hidden) {
                continue;
            }
            if Eyes::beyond(layers) {
                there += 1;
            } else {
                here += 1;
            }
        }
        (here, there)
    }

    #[test]
    fn until_the_next_area_is_made_the_arch_shows_its_glimpse() {
        let mut app = beyond_app(ruins());
        testing::frame(&mut app, &[]);
        testing::frame(&mut app, &[]);
        let doorway = app.world().resource::<Doorway>().clone();
        assert!(doorway.door.is_some(), "the ruins' gate is a doorway");
        assert_eq!(shown(&app, doorway.window), Some(Visibility::Hidden));
        assert_ne!(shown(&app, doorway.card), Some(Visibility::Hidden));
        assert_eq!(beyond(&app).built(), None);
        let stage = crate::ahead::tests::ahead(&app).stage().1;
        assert_ne!(stage, Stage::Made);
        // Through the arch before it is made: nothing was built behind it,
        // and the walk through is as it always was.
        go_through(&mut app);
        testing::frame(&mut app, &[]);
        testing::frame(&mut app, &[]);
        assert_eq!(beyond(&app).built(), None);
        // Only the level left behind is taken down.
        assert!(beyond(&app).retiring() <= 1);
    }

    #[test]
    fn once_made_the_next_area_stands_behind_the_window_each_eye_with_its_own_lights() {
        let mut app = beyond_app(ruins());
        testing::frame(&mut app, &[]);
        until_made(&mut app, 600);
        for _ in 0..4 {
            testing::frame(&mut app, &[]);
        }
        let run = app.world().resource::<Run>();
        let next = (run.run_seed, run.depth + 1);
        assert_eq!(beyond(&app).built(), Some(next));
        let doorway = app.world().resource::<Doorway>().clone();
        // Unseen (no eye in the test), it opens at once, and the glimpse
        // behind it goes.
        assert_eq!(beyond(&app).reveal(), Some(1.0));
        assert_eq!(shown(&app, doorway.window), Some(Visibility::Inherited));
        assert_eq!(shown(&app, doorway.card), Some(Visibility::Hidden));
        // Every piece of it is on its own layer.
        let root = beyond(&app).root().unwrap();
        let world = app.world_mut();
        let mut kids = world.query::<(&ChildOf, Option<&RenderLayers>)>();
        let pieces: Vec<bool> = kids
            .iter(world)
            .filter(|(c, _)| c.parent() == root)
            .map(|(_, l)| Eyes::beyond(l))
            .collect();
        assert!(pieces.len() > 3 && pieces.iter().all(|&b| b), "{pieces:?}");
        let (here, there) = lights_by_eye(&mut app);
        let most = crate::rig::MAX_LIGHTS + 1;
        assert!(here <= most, "{here} lights in your view");
        assert!(there <= most, "{there} lights in the view beyond");
        assert!(there > 1, "the next area burns its own lights");
    }

    #[test]
    fn through_the_arch_the_area_seen_beyond_is_let_go_a_few_pieces_a_frame() {
        let mut app = beyond_app(ruins());
        testing::frame(&mut app, &[]);
        until_made(&mut app, 600);
        for _ in 0..4 {
            testing::frame(&mut app, &[]);
        }
        let root = beyond(&app).root().expect("built");
        go_through(&mut app);
        testing::frame(&mut app, &[]);
        testing::frame(&mut app, &[]);
        assert_eq!(beyond(&app).built(), None);
        assert_eq!(shown(&app, Some(root)), Some(Visibility::Hidden));
        let mut frames = 0;
        while app.world().get_entity(root).is_ok() {
            testing::frame(&mut app, &[]);
            frames += 1;
            assert!(frames < 200, "still standing");
        }
        assert!(frames > 1, "taken down over a few frames, not at once");
        // And the level left behind, hidden at once, after it.
        while beyond(&app).retiring() > 0 {
            testing::frame(&mut app, &[]);
            frames += 1;
            assert!(frames < 400, "still standing");
        }
        let world = app.world_mut();
        let roots = world
            .query_filtered::<Entity, With<crate::level::LevelRoot>>()
            .iter(world)
            .count();
        assert_eq!(roots, 1, "one level");
    }

    fn door(at: Vec3, f: Vec3) -> Door {
        Door {
            at,
            f,
            outline: vec![],
        }
    }

    #[test]
    fn the_map_takes_door_onto_door_for_every_quarter_turn_and_scale() {
        for scale in [1.0, 1.5, 2.0 / 3.0] {
            for a in Facing::ALL {
                for b in Facing::ALL {
                    let (fa, fb) = (grid_dir(a), grid_dir(b));
                    let from = Vec3::new(3.5, 0.0, 2.0) + fa * 0.5;
                    let to = Vec3::new(-7.0, 0.0, 11.5) - fb * 0.5;
                    let m = door_map_of(&door(from, fa), (to, fb), scale);
                    // The doorway's middle onto the other's.
                    assert!(m.point(from).distance(to) < 1e-5, "{a:?} {b:?}");
                    // The way through onto the way through.
                    assert!(m.dir(fa).distance(fb) < 1e-5, "{a:?} {b:?}");
                    // Across the opening onto across the other's, scaled.
                    let r = fa.cross(Vec3::Y);
                    let across = m.point(from + r * 0.3) - to;
                    assert!(across.distance(fb.cross(Vec3::Y) * 0.3 * scale) < 1e-5);
                    // Up the opening, scaled: the eye heights.
                    let up = m.point(from + Vec3::Y * 0.5) - to;
                    assert!(up.distance(Vec3::Y * 0.5 * scale) < 1e-5);
                    // A quarter turn at a time, and T⁻¹ undoes it.
                    let q = m.yaw() / std::f32::consts::FRAC_PI_2;
                    assert!((q - q.round()).abs() < 1e-5);
                    let p = Vec3::new(1.25, 0.4, -0.75);
                    assert!(m.inverse().point(m.point(p)).distance(p) < 1e-4);
                }
            }
        }
    }

    fn door_map_of(d: &Door, to: (Vec3, Vec3), scale: f32) -> DoorMap {
        DoorMap::new((d.at, d.f), to, scale)
    }

    #[test]
    fn a_mapped_pose_keeps_its_eye_as_far_back_whatever_the_scale() {
        let m = DoorMap::new(
            (Vec3::new(2.5, 0.0, 1.0), Vec3::NEG_Z),
            (Vec3::new(8.0, 0.0, 4.5), Vec3::X),
            1.5,
        );
        let (pos, yaw) = (Vec3::new(2.5, 0.0, 1.17), 0.0);
        let (p, y) = map_pose(&m, pos, yaw);
        let eye = |p: Vec3, y: f32| p + Quat::from_rotation_y(y) * Vec3::Z * EYE_BACK;
        assert!(m.point(eye(pos, yaw)).distance(eye(p, y)) < 1e-5);
        // Facing the way through there.
        let fwd = Quat::from_rotation_y(y) * Vec3::NEG_Z;
        assert!(fwd.distance(Vec3::X) < 1e-5, "{fwd}");
    }

    #[test]
    fn the_clip_plane_keeps_only_what_lies_past_the_far_doorway() {
        let eye = Transform::from_xyz(0.0, 0.5, 0.3).looking_to(Vec3::NEG_Z, Vec3::Y);
        let plane = clip_plane(&eye, Vec3::ZERO, Vec3::NEG_Z).unwrap();
        // A point past the doorway is kept, one before it is not.
        let view = eye.to_matrix().inverse();
        let side = |p: Vec3| plane.dot(view.transform_point3(p).extend(1.0));
        assert!(side(Vec3::new(0.2, 0.5, -1.0)) > 0.0);
        assert!(side(Vec3::new(0.2, 0.5, 0.1)) < 0.0);
        // Through the doorway or past it, none.
        let past = Transform::from_xyz(0.0, 0.5, -0.1);
        assert!(clip_plane(&past, Vec3::ZERO, Vec3::NEG_Z).is_none());
    }

    #[test]
    fn the_window_is_cropped_to_where_it_lies_on_the_canvas() {
        let outline = vec![
            Vec3::new(-0.3, 0.0, -2.0),
            Vec3::new(-0.3, 0.8, -2.0),
            Vec3::new(0.3, 0.8, -2.0),
            Vec3::new(0.3, 0.0, -2.0),
        ];
        let eye = Transform::from_xyz(0.0, 0.5, 0.0);
        let r = window_rect(eye, &outline).unwrap();
        // Round the middle, narrower than the canvas.
        assert!(r.min.x < 160 && r.max.x > 160, "{r:?}");
        assert!(r.width() < 120 && r.height() < 160, "{r:?}");
        // Behind you: not in view.
        let away = eye.looking_to(Vec3::Z, Vec3::Y);
        assert!(window_rect(away, &outline).is_none());
        // Standing in it: the whole canvas.
        let close = Transform::from_xyz(0.0, 0.5, -1.9);
        let r = window_rect(close, &outline).unwrap();
        assert_eq!((r.width(), r.height()), (320, 240));
        // The crop the eye beyond draws: the window's, in the canvas's
        // shape, inside the canvas.
        let full = UVec2::new(320, 240);
        for r in [
            URect::new(150, 60, 170, 200),
            URect::new(0, 0, 40, 10),
            URect::new(300, 100, 320, 240),
            URect::new(0, 0, 320, 240),
        ] {
            let c = canvas_shaped(r, full);
            assert!(c.min.x <= r.min.x && c.min.y <= r.min.y, "{r:?} {c:?}");
            assert!(c.max.x >= r.max.x && c.max.y >= r.max.y, "{r:?} {c:?}");
            assert!(c.max.x <= 320 && c.max.y <= 240, "{c:?}");
            let shape = c.width() as f32 / c.height() as f32;
            assert!((shape - 4.0 / 3.0).abs() < 0.05, "{c:?}");
        }
    }
}
