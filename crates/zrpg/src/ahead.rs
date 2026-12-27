//! The next area, made ahead while you walk this one, a little each frame,
//! so the step through its arch only has to show it.
//!
//! From the moment an area is in view (its first picture up, any dither
//! into it done), the next is made, in small steps under a few
//! milliseconds a frame ([`BUDGET_MS`]), each step a small piece of work
//! (a millisecond or so; a frame takes no step that, as long as its
//! longest yet, would run over):
//!
//! 1. its floor, as the core will make it (`Game::prepare_next`), and the
//!    floor after it, as data only (`Game::prepare_ahead`: what the next
//!    area's glimpse shows, and what a very quick player finds made);
//! 2. its residents' art: each kind's sheet decoded a few rows a step and
//!    its levels worked out a stretch a step (`EnemyAssets::make_ahead`);
//! 3. its level worked out a part a step (`level::Planning`): the rig, the
//!    bays, the dressing a stretch of cells at a time, the props' plan a
//!    pass at a time;
//! 4. its glimpse painted a few rows a step, and its meshes made a couple
//!    a step (`level::Plan::step`): their upload to the renderer follows;
//!    its props' pictures and materials, one a step
//!    (`prop_view::Furnishing`); its sound bed, a stretch of samples a
//!    step (`Ambience::make_ahead`);
//! 5. built, hidden: everything it draws (its level, its dream room or
//!    ruins, its fixtures' flames and halos, its props, its residents, its
//!    sky and mist, the loot a kill leaves there), spawned under one
//!    hidden root ([`WarmCopy`]) far
//!    under the floor and shrunk to nothing, every light of it stripped
//!    the frame it comes (no light of it burns), nothing of it acting (no
//!    creature of it is in the game, no rule of the game sees it);
//! 6. its pipelines warmed: one of each kind of thing it draws shown, in
//!    that copy, where nothing can see it (each so small it covers no
//!    pixel). Where pipelines are made at once on the frame that first
//!    wants them (the web, a Mac), only one kind a frame, so walking never
//!    waits on more than one; elsewhere all at once (they are made to one
//!    side). Then the copy goes.
//!
//! At most one area is built ahead at a time (phones), the one after it
//! as data only. The step through then spawns the level from what was
//! made (a millisecond's work: its meshes, pictures and materials are made
//! and uploaded, its pipelines ready), and the dissolve shows it.
//!
//! Close to creatures, or in a fight, it holds back; near the way on and
//! quiet, it catches up ([`CATCH_UP_MS`]). Whatever is not made by the
//! step through is made then, at once, as before all this
//! (`level::rebuild_level`, `enemies::sync_roster`): a quick player still
//! goes through, only less smoothly. A new run, a resume, a death or a
//! restart drops what was made and starts again for the area that is next
//! then. Nothing made ahead is ever saved.

use bevy::audio::AudioSource;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::platform::collections::HashSet;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use zrpg_core::{EnemyKind, EnemyState, Game, Place};

use crate::atmosphere::{GradedMaterial, Look};
use crate::audio::Ambience;
use crate::contact::ContactAssets;
use crate::dream_sky::{SkyAssets, SkyMaterial};
use crate::enemies::{EnemyAssets, actor_material};
use crate::level::{self, LevelMaking, Plan, Planning};
use crate::lighting::TorchAssets;
use crate::loot::{LootAssets, LootLooks};
use crate::mist::MistAssets;
use crate::prop_view::{self, Furnishing, PropPictures};
use crate::view::PlayerCamera;
use crate::{Frame, Run, ScreenFade, arch};

/// What a frame may spend making the next area, in milliseconds.
pub const BUDGET_MS: f32 = 3.0;
/// ...and near the way on, with nothing about, while it is not yet made.
pub const CATCH_UP_MS: f32 = 8.0;
/// Within this many cells (on the grid) of an awake creature, or this
/// near a sleeping one, it holds back.
const AWAKE_NEAR: i32 = 5;
const DORMANT_NEAR: i32 = 2;
/// Within this many cells of the way on it catches up.
const NEAR_THE_WAY_ON: i32 = 3;
/// Where the hidden copy stands: far under any floor; its size, smaller
/// than a pixel from anywhere; and frames it stays after its last kind is
/// shown (their pipelines are queued on the first).
pub(crate) const DEEP: f32 = -64.0;
pub(crate) const TINY: f32 = 1e-4;
pub(crate) const WARM_FRAMES: u32 = 3;

pub struct AheadPlugin;

impl Plugin for AheadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Ahead>()
            .init_resource::<AheadBudget>()
            .add_systems(
                Update,
                (make_ahead, strip_lights)
                    .chain()
                    .in_set(Made)
                    .after(level::Rebuild)
                    .after(Frame::Present),
            );
    }
}

/// The systems that make the next area ahead: what builds it for real
/// (`beyond.rs`) runs after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Made;

/// How much a frame may do: milliseconds, and steps (tests count steps,
/// not time, so they do not hang on how fast the machine is).
#[derive(Resource, Clone, Copy, Debug)]
pub struct AheadBudget {
    pub ms: f32,
    pub catch_up_ms: f32,
    pub steps: u32,
}

impl Default for AheadBudget {
    fn default() -> Self {
        AheadBudget {
            ms: BUDGET_MS,
            catch_up_ms: CATCH_UP_MS,
            steps: u32::MAX,
        }
    }
}

/// How far the next area has been made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Nothing yet (or nothing to make: no area is in view).
    #[default]
    Waiting,
    Floor,
    AfterNext,
    Residents,
    Level,
    Making,
    Furnishing,
    Sound,
    Building,
    Warming,
    /// All made: the step through only has to show it.
    Made,
}

/// The next area, as far as it has been made.
#[derive(Resource, Default)]
pub struct Ahead {
    /// Which it is (run seed, floor number), and how far along.
    target: Option<(u64, u32)>,
    stage: Stage,
    /// The kinds of its residents, and those whose art is still to make.
    residents: Vec<EnemyKind>,
    kinds: Vec<EnemyKind>,
    /// Its level being worked out, then worked out.
    planning: Option<Planning>,
    level: Option<Plan>,
    /// Its props' pictures, being made (`prop_view::Furnishing`), then
    /// made.
    furnishing: Option<Furnishing>,
    pictures: Option<PropPictures>,
    /// It built, hidden ([`WarmCopy`]); what of it is still to show, one
    /// of each kind; and frames since the last was shown.
    copy: Option<Entity>,
    to_show: Option<Vec<Entity>>,
    shown_for: u32,
    /// The area last seen up and wholly in view (making ahead waits for
    /// that once; pipelines made later, the warming's among them, do not
    /// stop it again).
    seen: Option<(u64, u32)>,
    /// Steps taken, in all and for the area now being made.
    steps: u64,
    steps_here: u32,
    /// What the last step through had to make itself: pieces of its level
    /// left over (0: none, it was all made ahead).
    last_swap: Option<usize>,
}

impl Ahead {
    /// How far the area being made has got, and which it is.
    pub fn stage(&self) -> (Option<(u64, u32)>, Stage) {
        (self.target, self.stage)
    }

    /// Steps taken making the area now being made.
    pub fn steps_here(&self) -> u32 {
        self.steps_here
    }

    /// What the last step through had to make itself (see [`Ahead`]).
    pub fn last_swap(&self) -> Option<usize> {
        self.last_swap
    }

    /// The next area's level as made (its plan, while no step through has
    /// taken it), and its props' pictures, for building it for real ahead
    /// of the step through (`beyond.rs`).
    pub(crate) fn made_mut(&mut self) -> (Option<&Plan>, Option<&mut PropPictures>) {
        (self.level.as_ref(), self.pictures.as_mut())
    }

    /// The hidden copy of the area being made, while it stands.
    pub fn copy(&self) -> Option<Entity> {
        self.copy
    }

    /// As if `floor` had been made ahead, all of it (for tests of the step
    /// through).
    #[cfg(test)]
    pub(crate) fn made_for(floor: (u64, u32)) -> Ahead {
        Ahead {
            target: Some(floor),
            stage: Stage::Made,
            ..default()
        }
    }

    /// The level made ahead for `floor`, if it was (for the very floor
    /// `on`, and for the same arch: `told`), to be finished and spawned.
    pub(crate) fn take_level(
        &mut self,
        floor: (u64, u32),
        told: arch::ArchLeadsTo,
        on: &zrpg_core::Floor,
    ) -> Option<Plan> {
        if self.target != Some(floor)
            || self
                .level
                .as_ref()
                .is_none_or(|p| p.told != told || p.floor != floor || p.made_for != *on)
        {
            return None;
        }
        self.level.take()
    }

    /// The props' pictures made ahead for `floor`, if they were.
    pub(crate) fn take_pictures(&mut self, floor: (u64, u32)) -> Option<PropPictures> {
        if self.target != Some(floor) {
            return None;
        }
        self.pictures.take()
    }

    /// The step through made `left` pieces of its level itself.
    pub(crate) fn note_swap_work(&mut self, left: usize) {
        self.last_swap = Some(left);
    }

    /// Start afresh on `target`, dropping all made for another (its hidden
    /// copy goes with `commands`).
    fn reset(&mut self, target: Option<(u64, u32)>, commands: &mut Commands) {
        if self.target != target {
            debug!("making ahead: {target:?}");
        }
        self.target = target;
        self.stage = if target.is_some() {
            Stage::Floor
        } else {
            Stage::Waiting
        };
        self.residents.clear();
        self.kinds.clear();
        self.planning = None;
        self.level = None;
        self.furnishing = None;
        self.pictures = None;
        self.drop_copy(commands);
        self.steps_here = 0;
    }

    fn drop_copy(&mut self, commands: &mut Commands) {
        if let Some(copy) = self.copy.take() {
            commands.entity(copy).try_despawn();
        }
        self.to_show = None;
        self.shown_for = 0;
    }
}

/// The root of the next area built ahead, hidden: under it, everything the
/// area draws, far under the floor and shrunk to nothing, its lights
/// stripped ([`strip_lights`]).
#[derive(Component)]
pub struct WarmCopy;

/// Whether pipelines are made on the frame that first wants them, not off
/// to one side (the web, a Mac; and a run measured as the web draws).
pub(crate) fn pipelines_made_at_once() -> bool {
    cfg!(any(target_arch = "wasm32", target_os = "macos")) || crate::platform::web_like()
}

/// The game as it will be on the next area, for making it: its floor (as
/// made ahead) and number; all else as now (the level reads only its
/// floor, its number and the run's).
pub(crate) fn next_game(run: &Game) -> Option<Game> {
    let floor = run.made_ahead(run.depth + 1)?.clone();
    let mut next = run.clone();
    next.depth += 1;
    next.player.pos = floor.start;
    next.player.facing = floor.start_facing;
    next.floor = floor;
    Some(next)
}

/// Whether anything about calls for holding back: a creature awake and
/// near, or any just beside you.
fn threatened(run: &Game) -> bool {
    let at = run.player.pos;
    run.enemies.iter().any(|e| {
        let d = (e.pos.x - at.x).abs() + (e.pos.y - at.y).abs();
        d <= DORMANT_NEAR || (e.state != EnemyState::Dormant && d <= AWAKE_NEAR)
    })
}

/// What building the hidden copy and making the sound ahead ask for, apart
/// from the level's making.
#[derive(SystemParam)]
pub(crate) struct Building<'w, 's> {
    torch: Option<Res<'w, TorchAssets>>,
    sky: Option<Res<'w, SkyAssets>>,
    skies: Option<ResMut<'w, Assets<SkyMaterial>>>,
    mist: Option<Res<'w, MistAssets>>,
    contact: Option<Res<'w, ContactAssets>>,
    loot: Option<Res<'w, LootAssets>>,
    loot_looks: Option<ResMut<'w, LootLooks>>,
    ambience: Option<ResMut<'w, Ambience>>,
    sounds: Option<ResMut<'w, Assets<AudioSource>>>,
    #[allow(clippy::type_complexity)]
    drawn: Query<
        'w,
        's,
        (
            Entity,
            &'static Mesh3d,
            Option<&'static MeshMaterial3d<StandardMaterial>>,
            Option<&'static MeshMaterial3d<GradedMaterial>>,
            Has<NotShadowCaster>,
        ),
    >,
    parents: Query<'w, 's, &'static ChildOf>,
}

#[allow(clippy::too_many_arguments)]
fn make_ahead(
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut ahead: ResMut<Ahead>,
    budget: Res<AheadBudget>,
    fade: Option<Res<ScreenFade>>,
    arrived: Option<Res<arch::Arrived>>,
    mut creatures: ResMut<EnemyAssets>,
    mut make: LevelMaking,
    mut building: Building,
    cams: Query<&GlobalTransform, With<PlayerCamera>>,
) {
    let _span = crate::spans::span("ahead:make");
    let here = (run.run_seed, run.depth);
    let target = Some((run.run_seed, run.depth + 1));
    if ahead.target != target {
        // Just come through into the area made ahead: its hidden copy goes,
        // and what was made of it waits for its building to take it
        // (`rebuild_level` and `furnish` may run after this, in the frame
        // after the step through).
        ahead.drop_copy(&mut commands);
        let unbuilt = arrived.as_ref().is_some_and(|a| a.built != Some(here));
        if ahead.target == Some(here) && unbuilt && ahead.level.is_some() {
            return;
        }
        ahead.reset(target, &mut commands);
    }
    // Only once this area has been up and wholly in view (so a start or a
    // resume shows as soon as it did), and not while dead.
    if ahead.seen != Some(here)
        && arrived.as_ref().is_none_or(|a| a.shows(here))
        && fade.is_none_or(|f| f.amount <= 0.0 && f.dissolve <= 0.0)
        && !run.still
    {
        ahead.seen = Some(here);
    }
    if ahead.seen != Some(here) || !run.player.is_alive() || ahead.stage == Stage::Made {
        return;
    }
    if threatened(&run) {
        return;
    }
    let way = run.floor.stairs;
    let near =
        (run.player.pos.x - way.x).abs() + (run.player.pos.y - way.y).abs() <= NEAR_THE_WAY_ON;
    let ms = if near { budget.catch_up_ms } else { budget.ms };
    let began = Instant::now();
    let mut steps = 0;
    // When the last step ended, and the longest step this frame.
    let (mut last, mut longest) = (0.0f32, 0.0f32);
    while steps < budget.steps {
        let at = began.elapsed().as_secs_f32() * 1000.0;
        longest = longest.max(at - last);
        last = at;
        // No step is begun that, as long as the longest yet, would run
        // over.
        if at + longest >= ms {
            break;
        }
        steps += 1;
        ahead.steps += 1;
        ahead.steps_here += 1;
        // Each step on its own, for the longest of them.
        let _step = crate::spans::span("ahead:step");
        match ahead.stage {
            Stage::Waiting | Stage::Made => break,
            Stage::Floor => {
                run.prepare_next();
                ahead.stage = Stage::AfterNext;
            }
            Stage::AfterNext => {
                run.prepare_ahead(2);
                let mut kinds: Vec<EnemyKind> = Vec::new();
                for e in run.next_residents() {
                    if !kinds.contains(&e.kind) {
                        kinds.push(e.kind);
                    }
                }
                ahead.residents = kinds.clone();
                ahead.kinds = kinds;
                ahead.stage = Stage::Residents;
            }
            Stage::Residents => {
                let _span = crate::spans::span("ahead:residents");
                let (meshes, images) = make.meshes_and_images();
                match ahead.kinds.first().copied() {
                    Some(kind) => {
                        if creatures.make_ahead(kind, meshes, images) {
                            ahead.kinds.remove(0);
                        }
                    }
                    None => ahead.stage = Stage::Level,
                }
            }
            Stage::Level => {
                let _span = crate::spans::span("ahead:plan");
                if ahead.planning.is_none() {
                    let Some(next) = next_game(&run) else {
                        ahead.stage = Stage::Floor;
                        continue;
                    };
                    ahead.planning = Some(Planning::new(next, arch::ArchLeadsTo::default(), &make));
                }
                if let Some(plan) = ahead.planning.as_mut().and_then(|p| p.step(&mut make)) {
                    ahead.planning = None;
                    ahead.level = Some(plan);
                    ahead.stage = Stage::Making;
                }
            }
            Stage::Making => {
                let _span = crate::spans::span("ahead:level");
                let done = ahead.level.as_mut().is_none_or(|p| p.step(&mut make));
                if done {
                    ahead.stage = Stage::Furnishing;
                }
            }
            Stage::Furnishing => {
                let _span = crate::spans::span("ahead:furnish");
                if ahead.furnishing.is_none() {
                    let next = next_game(&run);
                    let (Some(plan), Some(next)) = (&ahead.level, &next) else {
                        ahead.stage = Stage::Sound;
                        continue;
                    };
                    if plan.orders().is_empty() {
                        ahead.stage = Stage::Sound;
                        continue;
                    }
                    ahead.furnishing = Some(Furnishing::new(plan.orders(), &next.floor));
                }
                let (images, graded, plain) = make.materials();
                if ahead
                    .furnishing
                    .as_mut()
                    .is_none_or(|f| f.step(images, graded, plain))
                {
                    ahead.pictures = ahead
                        .furnishing
                        .take()
                        .map(|f| f.finish(images, graded, plain));
                    ahead.stage = Stage::Sound;
                }
            }
            Stage::Sound => {
                let floor = run.made_ahead(run.depth + 1);
                let Building {
                    ambience, sounds, ..
                } = &mut building;
                let done = match (floor, ambience.as_mut(), sounds.as_mut()) {
                    (Some(floor), Some(ambience), Some(sounds)) => {
                        ambience.make_ahead(floor, sounds)
                    }
                    _ => true,
                };
                if done {
                    ahead.stage = Stage::Building;
                }
            }
            Stage::Building => {
                let _span = crate::spans::span("ahead:build");
                let Some(cam) = cams.iter().next() else {
                    ahead.stage = Stage::Made;
                    break;
                };
                let at = Transform::from_translation(cam.translation().with_y(DEEP))
                    .with_scale(Vec3::splat(TINY));
                let copy = build_copy(
                    &mut commands,
                    at,
                    &mut ahead,
                    &run,
                    &creatures,
                    &mut make,
                    &mut building,
                );
                ahead.copy = Some(copy);
                ahead.stage = Stage::Warming;
                // Its pieces are about from the next frame.
                break;
            }
            Stage::Warming => {
                let _span = crate::spans::span("ahead:warm");
                if warm(
                    &mut commands,
                    &mut ahead,
                    &make,
                    &building,
                    arrived.as_deref(),
                ) {
                    ahead.drop_copy(&mut commands);
                    ahead.stage = Stage::Made;
                    info!(
                        "made ahead: floor {} in {} steps",
                        run.depth + 1,
                        ahead.steps_here
                    );
                }
                // Once a frame: what was shown is drawn before more is.
                break;
            }
        }
    }
}

/// Build the next area, hidden, at `at`: everything it draws.
fn build_copy(
    commands: &mut Commands,
    at: Transform,
    ahead: &mut Ahead,
    run: &Game,
    creatures: &EnemyAssets,
    make: &mut LevelMaking,
    building: &mut Building,
) -> Entity {
    let mut root = commands.spawn((WarmCopy, at, Visibility::Hidden));
    let Some(next) = next_game(run) else {
        return root.id();
    };
    let look = Look::of(&next.floor);
    let id = (next.run_seed, next.depth);
    let dreaming = matches!(next.floor.place, Place::Dream(_));
    let Ahead {
        level,
        pictures,
        residents,
        ..
    } = ahead;
    let Building {
        torch,
        sky,
        skies,
        mist,
        contact,
        loot,
        loot_looks,
        ..
    } = building;
    root.with_children(|parent| {
        let (ruins, meshes, images, graded, plain) = make.parts();
        if let (Some(plan), Some(torch)) = (level.as_ref(), torch.as_deref()) {
            plan.spawn_drawn(parent, torch, ruins, plain);
            if let Some(pictures) = pictures.as_mut() {
                prop_view::spawn_drawn(
                    parent,
                    plan.orders(),
                    &next.floor,
                    pictures,
                    torch,
                    meshes,
                    images,
                    graded,
                    plain,
                );
            }
        }
        for &kind in residents.iter() {
            if let Some((mesh, texture, relief)) = creatures.made(kind) {
                parent.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(graded.add(actor_material(&look, texture, relief))),
                    NotShadowCaster,
                ));
            }
        }
        if dreaming && let Some(skies) = skies.as_mut() {
            crate::dream_sky::spawn_drawn(parent, sky.as_deref(), skies);
        }
        crate::mist::spawn_drawn(
            parent,
            &next.floor,
            id,
            mist.as_deref(),
            meshes,
            graded,
            false,
        );
        // What lies under the creatures and the props: their pools and
        // glows.
        crate::contact::spawn_drawn(parent, contact.as_deref(), plain);
        // What a kill there leaves: its gold, arrows and items.
        if let (Some(loot), Some(looks)) = (loot.as_deref(), loot_looks.as_mut()) {
            looks.spawn_drawn(parent, &next.floor, loot, graded);
        }
    });
    root.id()
}

/// One step of warming the hidden copy's pipelines: show the next kind of
/// what it draws (all of them where pipelines are made to one side). True
/// once all are shown, drawn a few frames, and none is still being made.
fn warm(
    commands: &mut Commands,
    ahead: &mut Ahead,
    make: &LevelMaking,
    building: &Building,
    arrived: Option<&arch::Arrived>,
) -> bool {
    let Some(copy) = ahead.copy else {
        return true;
    };
    let to_show = ahead
        .to_show
        .get_or_insert_with(|| kinds_drawn(copy, make, building));
    let at_once = pipelines_made_at_once();
    let mut shown = false;
    while let Some(piece) = to_show.pop() {
        commands
            .entity(piece)
            .try_insert((Visibility::Visible, NoFrustumCulling));
        shown = true;
        if at_once {
            break;
        }
    }
    if shown {
        ahead.shown_for = 0;
        return false;
    }
    ahead.shown_for += 1;
    ahead.shown_for > WARM_FRAMES && arrived.is_none_or(|a| a.drawable)
}

/// Whether `e` belongs to the hidden copy being warmed (so a system that
/// gives the place's things their sound or behaviour can leave it alone).
pub fn in_copy(ahead: Option<&Ahead>, e: Entity, parents: &Query<&ChildOf>) -> bool {
    ahead
        .and_then(|a| a.copy)
        .is_some_and(|copy| under(e, copy, parents))
}

/// Whether `e` stands under `copy`.
pub(crate) fn under(mut e: Entity, copy: Entity, parents: &Query<&ChildOf>) -> bool {
    for _ in 0..8 {
        match parents.get(e) {
            Ok(parent) if parent.parent() == copy => return true,
            Ok(parent) => e = parent.parent(),
            Err(_) => return false,
        }
    }
    false
}

/// One piece under `copy` of each kind it draws: each layout of shape with
/// each make of material (the pieces that share both draw with the same
/// pipelines), and whether it casts shadows. Last first: the level's
/// pieces are shown first.
fn kinds_drawn(copy: Entity, make: &LevelMaking, building: &Building) -> Vec<Entity> {
    let (meshes, plain, graded) = make.assets();
    let mut seen = HashSet::new();
    let mut pieces = Vec::new();
    for (e, mesh, std, grd, no_shadow) in &building.drawn {
        if !under(e, copy, &building.parents) {
            continue;
        }
        let id = mesh.0.id();
        let Some(mesh) = meshes.get(id) else {
            continue;
        };
        // Its layout, or (its data gone to the renderer) itself.
        let layout = match mesh.try_attributes() {
            Ok(attributes) => {
                let mut layout: Vec<_> = attributes.map(|(a, _)| a.id).collect();
                layout.sort_unstable();
                Ok(layout)
            }
            Err(_) => Err(id),
        };
        let material = match (std, grd) {
            (Some(m), _) => plain.get(&m.0).map(|m| (1, kind(m))),
            (_, Some(m)) => graded.get(&m.0).map(|m| (2, kind(&m.base))),
            // Another make of material: one of each layout.
            _ => Some((3, (0, false, false, false, 0))),
        };
        if seen.insert((layout, mesh.primitive_topology(), material, no_shadow)) {
            pieces.push(e);
        }
    }
    pieces.sort_unstable();
    pieces.reverse();
    pieces
}

/// What sets one plain material's pipeline apart from another's.
fn kind(m: &StandardMaterial) -> (u64, bool, bool, bool, u8) {
    let alpha = match m.alpha_mode {
        AlphaMode::Opaque => 0,
        AlphaMode::Mask(_) => 1,
        AlphaMode::Blend => 2,
        AlphaMode::Premultiplied => 3,
        AlphaMode::AlphaToCoverage => 4,
        AlphaMode::Add => 5,
        AlphaMode::Multiply => 6,
    };
    (
        bevy::pbr::StandardMaterialKey::from(m).bits(),
        m.unlit,
        m.double_sided,
        m.fog_enabled,
        alpha,
    )
}

/// No light of the hidden copy burns: each goes the frame it comes,
/// before anything draws.
#[allow(clippy::type_complexity)]
fn strip_lights(
    mut commands: Commands,
    ahead: Res<Ahead>,
    lights: Query<Entity, Or<(With<PointLight>, With<SpotLight>)>>,
    parents: Query<&ChildOf>,
) {
    let Some(copy) = ahead.copy else {
        return;
    };
    for light in &lights {
        if under(light, copy, &parents) {
            commands.entity(light).despawn();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bevy::asset::AssetPlugin;
    use zrpg_core::{Command, Place};

    use super::*;
    use crate::atmosphere::GradedMaterial;
    use crate::level::{GroundHeights, LevelRoot};
    use crate::prop_view::Orders;
    use crate::testing;

    /// The game's systems, headless, with the level built as the game
    /// builds it (from its real materials) and the next area made ahead,
    /// `steps` a frame at most (no time limit: steps, not milliseconds).
    pub(crate) fn level_app(game: Game, steps: u32) -> App {
        let mut app = testing::app(game);
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<GradedMaterial>()
            .insert_resource(arch::Arrived::default())
            .init_resource::<ScreenFade>()
            .init_resource::<GroundHeights>()
            .init_resource::<Orders>()
            .init_resource::<crate::rig::FloorRig>()
            .init_resource::<EnemyAssets>()
            .init_resource::<Ahead>()
            .init_resource::<crate::beyond::Doorway>()
            .insert_resource(AheadBudget {
                ms: f32::INFINITY,
                catch_up_ms: f32::INFINITY,
                steps,
            })
            .add_systems(
                Startup,
                (
                    level::load_materials,
                    crate::ruins::load,
                    crate::dreamscape::load,
                    crate::lighting::load_assets,
                ),
            )
            .add_systems(
                PostUpdate,
                (level::rebuild_level, make_ahead, strip_lights).chain(),
            );
        let cam = app
            .world_mut()
            .query_filtered::<Entity, With<PlayerCamera>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::default());
        app
    }

    pub(crate) fn ahead(app: &App) -> &Ahead {
        app.world().resource::<Ahead>()
    }

    /// Frames until the next area is made (at most `most`).
    pub(crate) fn until_made(app: &mut App, most: usize) -> usize {
        for n in 0..most {
            if ahead(app).stage().1 == Stage::Made {
                return n;
            }
            testing::frame(app, &[]);
        }
        panic!("not made in {most} frames: {:?}", ahead(app).stage());
    }

    /// Straight through the arch, as the core does it.
    pub(crate) fn go_through(app: &mut App) {
        let mut run = app.world_mut().resource_mut::<Run>();
        run.player.pos = run.floor.stairs;
        run.player.facing = run.floor.stairs_dir;
        let mut events = Vec::new();
        run.apply(Command::Descend, &mut events);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, zrpg_core::Event::Descended { .. }))
        );
    }

    /// Every mesh drawn under the level, as (vertices, the sum of their
    /// positions), sorted.
    fn level_meshes(app: &mut App) -> Vec<(usize, [i64; 3])> {
        let world = app.world_mut();
        let roots: Vec<Entity> = world
            .query_filtered::<Entity, With<LevelRoot>>()
            .iter(world)
            .collect();
        assert_eq!(roots.len(), 1, "one level at a time");
        let parts: Vec<(Handle<Mesh>, Entity)> = world
            .query::<(&Mesh3d, &ChildOf)>()
            .iter(world)
            .map(|(m, c)| (m.0.clone(), c.parent()))
            .collect();
        let meshes = world.resource::<Assets<Mesh>>();
        let mut out = Vec::new();
        for (mesh, parent) in parts {
            if parent != roots[0] {
                continue;
            }
            let mesh = meshes.get(&mesh).expect("made");
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            let sum = p.iter().fold([0i64; 3], |s, v| {
                [0, 1, 2].map(|i| s[i] + (v[i] * 1000.0).round() as i64)
            });
            out.push((p.len(), sum));
        }
        out.sort_unstable();
        out
    }

    /// How many meshes, pictures and materials there are.
    fn assets_made(app: &App) -> [usize; 4] {
        let w = app.world();
        [
            w.resource::<Assets<Mesh>>().len(),
            w.resource::<Assets<Image>>().len(),
            w.resource::<Assets<StandardMaterial>>().len(),
            w.resource::<Assets<GradedMaterial>>().len(),
        ]
    }

    fn lights(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&PointLight>().iter(world).count()
            + world.query::<&SpotLight>().iter(world).count()
    }

    /// The ruins, alone (nobody about to hold the making back); their arch
    /// leads into a dream room.
    pub(crate) fn ruins() -> Game {
        let mut g = Game::new(5);
        g.enemies.clear();
        assert_eq!(g.floor.place, Place::Ruins);
        g
    }

    #[test]
    fn the_next_area_is_made_ahead_and_the_step_through_only_shows_it() {
        let mut app = level_app(ruins(), u32::MAX);
        testing::frame(&mut app, &[]);
        let before = level_meshes(&mut app).len();
        let lit = lights(&mut app);
        let enemies = app.world().resource::<Run>().enemies.len();
        let frames = until_made(&mut app, 600);
        assert!(
            frames > 1,
            "made over frames, after the area came into view"
        );
        // Its floor made, and the one after it as data.
        let run = app.world().resource::<Run>();
        assert!(run.next_is_prepared() && run.made_ahead(3).is_some());
        // Its residents' art made.
        let creatures = app.world().resource::<EnemyAssets>();
        for e in run.next_residents() {
            assert!(creatures.has(e.kind), "{:?}", e.kind);
        }
        // Nothing of it is in the world: no light of it burns, no piece of
        // the level is added, none of its residents is about; its hidden
        // copy is gone once its pipelines are warm.
        assert_eq!(lights(&mut app), lit);
        assert_eq!(level_meshes(&mut app).len(), before);
        assert_eq!(app.world().resource::<Run>().enemies.len(), enemies);
        assert_eq!(ahead(&app).copy(), None);
        let world = app.world_mut();
        assert_eq!(world.query::<&WarmCopy>().iter(world).count(), 0, "gone");

        // Through: the step only shows it, with nothing left to make: no
        // mesh, picture or material is made on the frame of the swap.
        let made_before = assets_made(&app);
        go_through(&mut app);
        testing::frame(&mut app, &[]);
        assert_eq!(ahead(&app).last_swap(), Some(0), "all made ahead");
        let made_after = assets_made(&app);
        for i in [0, 1, 3] {
            assert!(made_after[i] <= made_before[i], "nothing made at the swap");
        }
        let made = level_meshes(&mut app);
        assert!(!made.is_empty());
        // ...and it goes on to make the area after.
        assert_eq!(ahead(&app).stage().0, Some((5, 3)));

        // It is the very level made at the step through by a player too
        // quick for any of it to be made ahead (nothing made a frame).
        let mut quick = level_app(ruins(), 0);
        testing::frame(&mut quick, &[]);
        testing::frame(&mut quick, &[]);
        assert_eq!(ahead(&quick).stage().1, Stage::Floor, "nothing made");
        go_through(&mut quick);
        testing::frame(&mut quick, &[]);
        assert!(ahead(&quick).last_swap().is_some_and(|n| n > 0));
        assert_eq!(level_meshes(&mut quick), made);
    }

    #[test]
    fn the_hidden_copy_neither_lights_nor_shows_nor_acts_and_a_quick_step_drops_it() {
        let mut app = level_app(ruins(), u32::MAX);
        testing::frame(&mut app, &[]);
        let lit = lights(&mut app);
        let enemies = app.world().resource::<Run>().enemies.clone();
        let mut frames = 0;
        while ahead(&app).stage().1 != Stage::Warming {
            testing::frame(&mut app, &[]);
            frames += 1;
            assert!(frames < 600, "never built: {:?}", ahead(&app).stage());
        }
        testing::frame(&mut app, &[]);
        let copy = ahead(&app).copy().expect("built");
        let world = app.world_mut();
        // Hidden, far under the floor, shrunk to nothing.
        let (at, shown) = world
            .query::<(&Transform, &Visibility)>()
            .get(world, copy)
            .unwrap();
        assert_eq!(*shown, Visibility::Hidden);
        assert!(at.translation.y <= DEEP && at.scale.max_element() <= TINY);
        // All the area draws is under it...
        let parents: Vec<Entity> = world
            .query::<(&Mesh3d, &ChildOf)>()
            .iter(world)
            .map(|(_, c)| c.parent())
            .collect();
        assert!(parents.iter().filter(|p| **p == copy).count() > 10);
        // ...and one of each kind of it is shown, under it, to warm its
        // pipelines (all at once here: they are made to one side).
        let shown = world
            .query::<(&Visibility, &ChildOf)>()
            .iter(world)
            .filter(|(v, c)| **v == Visibility::Visible && c.parent() == copy)
            .count();
        assert!(shown > 0 && shown < parents.len());
        // No light of it burns, and none of its residents is in the game.
        assert_eq!(lights(&mut app), lit);
        assert_eq!(app.world().resource::<Run>().enemies, enemies);
        // A player through the arch before it is warm: the copy goes, and
        // the level is still the one made ahead.
        go_through(&mut app);
        testing::frame(&mut app, &[]);
        testing::frame(&mut app, &[]);
        assert!(app.world().get_entity(copy).is_err(), "dropped");
        assert_eq!(ahead(&app).last_swap(), Some(0));
        assert!(!level_meshes(&mut app).is_empty());
    }

    #[test]
    fn what_belongs_to_the_copy_is_told_apart_so_its_torches_stay_silent() {
        // `audio::crackle_torches` asks this of every new flame: those of
        // the hidden copy get no crackle.
        let mut world = World::new();
        let copy = world.spawn(WarmCopy).id();
        let flame = world.spawn(ChildOf(copy)).id();
        let deeper = world.spawn(ChildOf(flame)).id();
        let elsewhere = world.spawn_empty().id();
        let ahead = Ahead {
            copy: Some(copy),
            ..default()
        };
        let mut check = |e| {
            world
                .run_system_cached_with(
                    |In((e, a)): In<(Entity, Option<Entity>)>, parents: Query<&ChildOf>| {
                        let ahead = Ahead {
                            copy: a,
                            ..default()
                        };
                        in_copy(Some(&ahead), e, &parents)
                    },
                    (e, ahead.copy),
                )
                .unwrap()
        };
        assert!(check(flame) && check(deeper));
        assert!(!check(elsewhere));
        assert!(!in_copy_none());
    }

    fn in_copy_none() -> bool {
        let mut world = World::new();
        let e = world.spawn_empty().id();
        world
            .run_system_cached_with(
                |In(e): In<Entity>, parents: Query<&ChildOf>| in_copy(None, e, &parents),
                e,
            )
            .unwrap()
    }

    #[test]
    fn making_ahead_starts_again_for_a_new_run_a_death_and_a_resume() {
        let mut app = level_app(ruins(), 1);
        testing::frame(&mut app, &[]);
        // A step a frame at most.
        for _ in 0..40 {
            let n = ahead(&app).steps_here();
            testing::frame(&mut app, &[]);
            assert!(ahead(&app).steps_here() <= n + 1);
        }
        assert!(ahead(&app).steps_here() > 0);
        // A new run: dropped, and made again for its next area.
        let mut fresh = Game::new(9);
        fresh.enemies.clear();
        app.world_mut().insert_resource(Run(fresh));
        testing::frame(&mut app, &[]);
        assert_eq!(ahead(&app).stage().0, Some((9, 2)));
        assert!(ahead(&app).steps_here() <= 1, "from the start");
        // Dead: nothing more is made.
        app.world_mut().resource_mut::<Run>().player.hp = 0;
        let n = ahead(&app).steps_here();
        for _ in 0..10 {
            testing::frame(&mut app, &[]);
        }
        assert_eq!(ahead(&app).steps_here(), n);
        // A resume: the run as saved (nothing made ahead is in it), made
        // ahead again from its own floor.
        let mut saved = Game::new(11);
        saved.enemies.clear();
        let plain = saved.save();
        saved.prepare_ahead(2);
        saved.prepare_ahead(1);
        assert_eq!(saved.save(), plain, "what is made ahead is never saved");
        let resumed = Game::load(&plain).expect("loads");
        assert!(!resumed.next_is_prepared());
        app.world_mut().insert_resource(Run(resumed));
        testing::frame(&mut app, &[]);
        assert_eq!(ahead(&app).stage().0, Some((11, 2)));
    }

    #[test]
    fn auto_mode_goes_through_what_was_made_ahead() {
        let mut g = testing::corridor(8);
        g.floor.place = Place::Dungeon;
        g.floor.stage = None;
        let mut app = level_app(g, u32::MAX);
        app.insert_resource(crate::auto::AutoMode(true));
        let mut frames = 0;
        while app.world().resource::<Run>().depth == 1 {
            testing::frame(&mut app, &[]);
            frames += 1;
            assert!(frames < 900, "never went through");
        }
        testing::frame(&mut app, &[]);
        assert_eq!(ahead(&app).last_swap(), Some(0), "all made ahead");
        let run = app.world().resource::<Run>();
        assert_eq!(run.player.pos, run.floor.start);
        assert_eq!(ahead(&app).stage().0, Some((0, 3)));
    }
}
