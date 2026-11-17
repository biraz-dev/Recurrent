//! The way on: every area ends in an arch, and walking into it takes you
//! through to the next. There is no going down: the labyrinth goes on, on
//! the level, one area after another.
//!
//! This module holds what an arch *is* to the game, apart from how it is
//! built (`ways.rs`) and how the walk through it is animated (`view.rs`):
//!
//! - [`lead`]: where this floor's way on leads, and how the passage is
//!   paced ([`Grade`]): a held walk keeps its pace through, within one
//!   place or into a new one, and a new place dissolves in a touch slower;
//! - [`way_light`]: the colour an arch burns, the colour of where it
//!   leads, read from the places' live lights;
//! - [`field`]: a place's one flat colour, a fixed table set apart by hue,
//!   depth of colour and value: a run's start dithers in out of it, and a
//!   crossing's dissolve leans toward the next place's mid-way.
//!
//! [`lead`] is pure, so a crossing never waits on the level being built.

use bevy::prelude::*;
use zrpg_core::dungeon::{Whereabouts, whereabouts};
use zrpg_core::{Game, Place, Theme};

/// How a walk through an arch is paced: how long the glide into the arch
/// takes from rest (a held walk glides in at its own pace instead, however
/// long the reach), a beat at rest before it, and how long the area left
/// behind takes to dissolve away into the next (once the next is up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    pub glide: f32,
    pub beat: f32,
    pub out: f32,
}

/// Within a place.
pub const WITHIN: Grade = Grade {
    glide: 0.2,
    beat: 0.0,
    out: 0.3,
};
/// Into a new place: from rest, a glide about as quick as a walk's into a
/// passage, and a longer dissolve (the place's name rises as it clears);
/// from a press on, standing in the arch, to the new place clear, about
/// half a second.
pub const BETWEEN: Grade = Grade {
    glide: 0.13,
    beat: 0.0,
    out: 0.33,
};
/// A run's start, or a resume: the place dithers in out of its own colour.
pub const START: Grade = Grade {
    glide: 0.0,
    beat: 0.0,
    out: 0.4,
};
/// An arrival holds (the field solid at a start, the last picture of the
/// area left behind whole after a crossing) at least this long, while the
/// area is built and the renderer finds out what it needs to draw it.
pub const HOLD_SECS: f32 = 0.05;
/// A frame advances the glide and the dither by no more than this, so a
/// slow device never plays a crossing in slow motion...
pub const FRAME_CLAMP: f32 = 0.1;
/// ...but while the field is held solid, a frame advances it by no more
/// than this, so one long frame (the next area being built) never carries
/// the dither past the hold.
pub const HOLD_CLAMP: f32 = 1.0 / 30.0;
/// A run's start or a resume, with no walk to keep in step, clears on the
/// clock instead (a frame counts for no more than this), so a slow renderer
/// shows the place within a few frames rather than sitting on its colour.
pub const START_CLAMP: f32 = 0.5;
/// An arrival holds until the area is built and the renderer can draw it,
/// but never longer than this.
pub const MOST_HELD: f32 = 3.0;
/// Into an area made ahead (`ahead.rs`: all of it, and the renderer able
/// to draw it at the swap), within a place or into a new one: no hold, and
/// a quick dither, as if through a doorway...
pub const MADE_OUT: f32 = 0.13;
/// ...which, however long the frames, takes at least four of them.
pub const MADE_CLAMP: f32 = MADE_OUT / 4.0;
/// The next place's sound comes in over this much of the walk up to the
/// way on (in cells, to the middle of its cell) and the glide into its
/// arch ([`Passage::sound`]).
pub const APPROACH: f32 = 1.5;
/// How far into the arch the glide takes the eye: into a built passage, or
/// toward a standing arch (a gate, a portal, a ring), stopping well short
/// of its picture (which never fills the view: the world left behind, the
/// arch in it, is what dissolves into the next).
pub const REACH_PASSAGE: f32 = 0.9;
pub const REACH_STANDING: f32 = 0.25;

/// Where an arch leads, and how the walk through it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    pub here: Whereabouts,
    pub next: Whereabouts,
    pub grade: Grade,
    /// A stage's arch into a dream: grander.
    pub grand: bool,
    pub reach: f32,
}

impl Lead {
    /// Into a new place (a change of colour, a beat, and its name).
    pub fn between(&self) -> bool {
        self.next != self.here
    }
}

/// Where this floor's way on leads, by the rules, or as a tool says
/// (`told`: a run seed and the floor number the arch leads to).
pub fn lead(game: &Game, told: Option<(u64, u32)>) -> Lead {
    let here = game.floor.whereabouts();
    let (seed, n) = told.unwrap_or((game.run_seed, game.depth + 1));
    let next = whereabouts(seed, n.max(1), &game.params).unwrap_or(here);
    // Two stages in a row never share a theme, so the same whereabouts
    // means the same stage.
    let grade = if next == here { WITHIN } else { BETWEEN };
    let grand = here.place == Place::Dungeon
        && here.theme.is_some()
        && matches!(next.place, Place::Dream(_));
    let passage = here.place == Place::Dungeon && !game.floor.way_on_stands_free();
    Lead {
        here,
        next,
        grade,
        grand,
        reach: if passage {
            REACH_PASSAGE
        } else {
            REACH_STANDING
        },
    }
}

/// Linear luminance (Rec. 709).
pub(crate) fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// `c` with its colour pushed away from (or toward) its grey by `k`, about
/// its own luminance; never below black.
pub(crate) fn saturate(c: Vec3, k: f32) -> Vec3 {
    let l = luminance(c);
    (Vec3::splat(l) + (c - Vec3::splat(l)) * k).max(Vec3::ZERO)
}

fn linear(c: Color) -> Vec3 {
    let l = c.to_linear();
    Vec3::new(l.red, l.green, l.blue)
}

/// The pool theme a dream's arch shows: the theme of the room you arrive
/// in.
fn dream_theme(id: zrpg_core::dream::DreamId) -> usize {
    crate::dreamscape::start_theme(id)
}

/// The colour an arch burns when it leads to `w`: its light, and the light
/// at the end of its glimpse. From the places' own live lights (the look
/// loops own those), each pushed to how it should read on the arch.
pub fn way_light(w: Whereabouts) -> LinearRgba {
    use crate::rig::motif;
    let (c, k) = match (w.place, w.theme) {
        (Place::Dungeon, Some(theme)) => match theme {
            Theme::Crypt => (motif(theme).key.color, 0.75),
            Theme::Catacombs => (motif(theme).accent.color, 0.35),
            Theme::Tombs => (motif(theme).key.color, 0.6),
            Theme::EmberDeep => (motif(theme).key.color, 1.0),
            Theme::Haunted => (motif(theme).key.color, 1.0),
            Theme::FallenKeep => (motif(theme).key.color, 1.25),
        },
        (Place::Dungeon, None) => (crate::atmosphere::Look::DUNGEON.torch, 1.0),
        (Place::Ruins, _) => (crate::ruins::SUN_COLOR, 1.0),
        (Place::Dream(id), _) => {
            let f = crate::palettes::PALETTES[dream_theme(id)].fill;
            (Color::linear_rgb(f[0], f[1], f[2]), 1.0)
        }
    };
    let c = saturate(linear(c), k);
    // Largest channel 1: the light's colour, not its strength.
    let c = c / c.max_element().max(1e-6);
    LinearRgba::rgb(c.x, c.y, c.z)
}

/// The fields of the stages and the ruins, as sRGB: candle gold, fungus
/// green, warm sand, deep red, moon blue, amber, torchlight, daylight (set
/// in OkLCh, apart by hue, chroma and value; the warm three by value and
/// depth of colour).
const FIELDS: [(Option<Theme>, [u8; 3]); 7] = [
    (Some(Theme::Crypt), [118, 97, 27]),
    (Some(Theme::Catacombs), [55, 105, 50]),
    (Some(Theme::Tombs), [103, 80, 58]),
    (Some(Theme::EmberDeep), [137, 34, 28]),
    (Some(Theme::Haunted), [66, 99, 135]),
    (Some(Theme::FallenKeep), [112, 53, 4]),
    (None, [123, 75, 27]),
];
const RUINS_FIELD: [u8; 3] = [149, 132, 100];
/// A dream's field: its own wash, its colour deepened by this, at this
/// linear luminance.
const DREAM_SATURATION: f32 = 1.6;
const DREAM_LUMINANCE: f32 = 0.18;

/// The one flat colour the picture dithers through on the way to `w`
/// (and, at a run's start, out of).
pub fn field(w: Whereabouts) -> Color {
    let srgb = |[r, g, b]: [u8; 3]| Color::srgb_u8(r, g, b);
    match w.place {
        Place::Dungeon => FIELDS
            .iter()
            .find(|(t, _)| *t == w.theme)
            .map_or(srgb(FIELDS[6].1), |(_, c)| srgb(*c)),
        Place::Ruins => srgb(RUINS_FIELD),
        Place::Dream(id) => {
            let f = crate::palettes::PALETTES[dream_theme(id)].fill;
            let c = saturate(Vec3::from(f), DREAM_SATURATION);
            let c = c * (DREAM_LUMINANCE / luminance(c).max(1e-6));
            // Kept in gamut by its largest channel, never clipped one by one.
            let c = c / c.max_element().max(1.0);
            Color::linear_rgb(c.x, c.y, c.z)
        }
    }
}

/// Colour the way on's light (`rig::Kind::Arch`) in a planned rig: the
/// colour of where it leads.
pub fn light_the_way(rig: &mut [crate::rig::Fixture], light: LinearRgba) {
    for f in rig.iter_mut().filter(|f| f.kind == crate::rig::Kind::Arch) {
        f.light.color = Color::LinearRgba(light);
    }
}

/// The afterglow of the place you came from: a light in its colour in the
/// sealed arch you arrive through, falling on the stone round it and the
/// floor ahead as any light does (through their paint, in the place's steps
/// of light, fading with its reach). It holds a beat, then cools in two
/// steps to nothing.
#[derive(Component)]
pub struct Afterglow {
    pub since: f32,
    /// Its light at full strength.
    pub lumens: f32,
}

/// How strong the afterglow is `since` seconds after the picture began to
/// clear: two thirds while it clears, then cooling a sixth at a time, a
/// step every tenth of a second, to nothing (no step big enough to read
/// as a cut, and gone soon after the place is clear).
pub fn afterglow_strength(since: f32) -> f32 {
    const HOLD: f32 = 0.3;
    const STEP: f32 = 0.1;
    if since < HOLD {
        return 2.0 / 3.0;
    }
    let steps = ((since - HOLD) / STEP).floor() + 1.0;
    ((4.0 - steps) / 6.0).max(0.0)
}

/// Its clock runs from when the area begins to come into view (`fade`: no
/// longer all field, nor all the picture left behind), so its steps show as
/// the area comes into view, not under what covers it.
fn afterglow(
    time: Res<Time>,
    fade: Option<Res<crate::view::ScreenFade>>,
    mut glows: Query<(&mut Afterglow, &mut SpotLight, &mut Visibility)>,
) {
    let clearing = fade.is_none_or(|f| f.amount < 1.0 && f.dissolve < 1.0);
    for (mut g, mut light, mut shown) in &mut glows {
        if g.since > 0.0 || clearing {
            g.since += time.delta_secs().min(FRAME_CLAMP);
        }
        let k = afterglow_strength(g.since);
        if k <= 0.0 {
            if *shown != Visibility::Hidden {
                *shown = Visibility::Hidden;
                light.intensity = 0.0;
            }
            continue;
        }
        let lumens = g.lumens * k;
        if light.intensity != lumens {
            light.intensity = lumens;
        }
    }
}

/// A walk through an arch has begun (for the sound of it).
#[derive(Message, Clone, Copy, Debug)]
pub struct CrossingBegan {
    pub next: Whereabouts,
    pub between: bool,
}

/// Where an arch breathes from (its opening): the sound of air through it.
#[derive(Component)]
pub struct ArchAir;

/// How the floor in view came to be shown: the floor last come into
/// through an arch (`through`: a run seed and floor number), the floor whose
/// level is built (`built`), and whether the renderer can draw what it
/// built (`drawable`: no pipeline still compiling). An arrival's field holds
/// solid until its floor is built and drawable (so a run's start and a
/// resume are seen dithering in, not spent under the first frames' warm-up),
/// and the afterglow lingers only on a floor come into through an arch (not
/// on a resume).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Arrived {
    pub through: Option<(u64, u32)>,
    pub built: Option<(u64, u32)>,
    pub drawable: bool,
}

impl Default for Arrived {
    fn default() -> Self {
        Arrived {
            through: None,
            built: None,
            drawable: true,
        }
    }
}

impl Arrived {
    /// Whether `floor` is up: built, and drawable.
    pub fn shows(&self, floor: (u64, u32)) -> bool {
        self.built == Some(floor) && self.drawable
    }

    /// Whether `floor` was come into through an arch.
    pub fn came_through(&self, floor: (u64, u32)) -> bool {
        self.through == Some(floor)
    }
}

/// The renderer reports whether any pipeline is still compiling (the first
/// frames of a run, and a new place's first): read in its extract, written
/// to the game's [`Arrived`].
fn report_drawable(
    mut main: ResMut<bevy::render::MainWorld>,
    pipelines: Res<bevy::render::render_resource::PipelineCache>,
) {
    let drawable = pipelines.waiting_pipelines().next().is_none();
    if let Some(mut arrived) = main.get_resource_mut::<Arrived>()
        && arrived.drawable != drawable
    {
        arrived.drawable = drawable;
    }
}

/// A walk from one place into the next, for what follows it smoothly
/// rather than at the swap: the place left and the place walked into
/// (`way`; none while no walk is near or through an arch), and how far
/// it has gone from the one to the other, 0 to 1. The camera's look
/// (`look`) moves over the glide into the arch and the dither after it,
/// reaching the next place's as the area clears; the sound (`sound`) over
/// the last [`APPROACH`] cells of the walk up to the arch and the glide,
/// all of the next place's by the swap. Within a place the two are one,
/// and nothing moves.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Passage {
    pub way: Option<(Whereabouts, Whereabouts)>,
    pub look: f32,
    pub sound: f32,
}

impl Passage {
    /// How far the sound has gone, at `d` cells' walk from the end of the
    /// glide into a built passage (the end of a standing arch's glide
    /// counts as that far in): from nothing at [`APPROACH`] cells short of
    /// the way on's cell, to all of it at the glide's end.
    pub fn sound_at(d: f32) -> f32 {
        (1.0 - d / (APPROACH + REACH_PASSAGE)).clamp(0.0, 1.0)
    }

    /// Between two places, not within one.
    pub fn between(&self) -> Option<(Whereabouts, Whereabouts)> {
        self.way.filter(|(from, to)| from != to)
    }
}

/// A tool's picture of the walk through this floor's arch, held part way
/// (the lookbook's crossing views): how far through its glide and its
/// dither, 0 to 1. It holds only while you stand facing the way on.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct HeldCrossing(pub Option<f32>);

/// Where a tool says this floor's arch leads (a run seed and the floor
/// number), when the floor it shows is not the one before it in a run (the
/// lookbook). Set it with the floor, in the same system.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct ArchLeadsTo(pub Option<(u64, u32)>);

pub struct ArchPlugin;

impl Plugin for ArchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ArchLeadsTo>()
            .init_resource::<HeldCrossing>()
            .init_resource::<Passage>()
            .add_message::<CrossingBegan>()
            .add_systems(Update, afterglow);
        // With a renderer, nothing is drawable until it says so.
        let drawable = app.get_sub_app(bevy::render::RenderApp).is_none();
        app.insert_resource(Arrived {
            drawable,
            ..default()
        });
        if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render.add_systems(bevy::render::ExtractSchedule, report_drawable);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::{Dreams, GenParams};

    /// OkLab of a linear colour.
    #[allow(clippy::excessive_precision)]
    fn oklab(c: Vec3) -> Vec3 {
        let l = 0.4122214708 * c.x + 0.5363325363 * c.y + 0.0514459929 * c.z;
        let m = 0.2119034982 * c.x + 0.6806995451 * c.y + 0.1073969566 * c.z;
        let s = 0.0883024619 * c.x + 0.2817188376 * c.y + 0.6299787005 * c.z;
        let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
        Vec3::new(
            0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
        )
    }

    fn stage(theme: Option<Theme>) -> Whereabouts {
        Whereabouts {
            place: Place::Dungeon,
            theme,
        }
    }

    fn dreams() -> impl Iterator<Item = Whereabouts> {
        (0..zrpg_core::dream::count() as u8).map(|id| Whereabouts {
            place: Place::Dream(id),
            theme: None,
        })
    }

    #[test]
    fn the_afterglow_cools_in_small_steps_soon_after_the_place_is_clear() {
        let mut last = afterglow_strength(0.0);
        assert!((last - 2.0 / 3.0).abs() < 1e-6);
        for i in 1..=100 {
            let k = afterglow_strength(i as f32 * 0.01);
            assert!(
                k <= last && last - k <= 1.0 / 6.0 + 1e-6,
                "{i}: {last} to {k}"
            );
            last = k;
        }
        assert_eq!(afterglow_strength(BETWEEN.out + 0.3), 0.0);
    }

    #[test]
    fn fields_tell_the_places_apart() {
        let stages: Vec<Vec3> = Theme::ALL
            .iter()
            .map(|&t| oklab(linear(field(stage(Some(t))))))
            .collect();
        for (i, a) in stages.iter().enumerate() {
            for b in &stages[i + 1..] {
                assert!(a.distance(*b) >= 0.06, "{a} {b}");
            }
            for d in dreams() {
                let b = oklab(linear(field(d)));
                assert!(a.distance(b) >= 0.06, "stage {i} and {d:?}");
            }
        }
        for w in dreams().chain(Theme::ALL.iter().map(|&t| stage(Some(t)))) {
            let c = field(w).to_srgba();
            for ch in [c.red, c.green, c.blue] {
                assert!((0.0..=1.0).contains(&ch), "{w:?} out of gamut");
            }
        }
    }

    #[test]
    fn fields_are_low_mid_values() {
        for &t in &Theme::ALL {
            let l = luminance(linear(field(stage(Some(t)))));
            assert!((0.055..=0.13).contains(&l), "{t:?}: {l}");
        }
        for d in dreams() {
            let l = luminance(linear(field(d)));
            assert!((0.15..=0.21).contains(&l), "{d:?}: {l}");
        }
    }

    #[test]
    fn way_lights_keep_their_mapping() {
        let c = Vec3::new(1.0, 0.5, 0.2);
        assert!((luminance(saturate(c, 0.6)) - luminance(c)).abs() < 1e-5);
        assert!(saturate(c, 1.0).distance(c) < 1e-5);
        let grey = saturate(c, 0.0);
        assert!((grey.x - grey.y).abs() < 1e-6 && (grey.y - grey.z).abs() < 1e-6);
        for w in Theme::ALL.iter().map(|&t| stage(Some(t))).chain(dreams()) {
            let l = way_light(w);
            let m = l.red.max(l.green).max(l.blue);
            assert!((m - 1.0).abs() < 1e-4, "{w:?}");
        }
    }

    /// Loose and live: each stage's field leans the way its way light
    /// does. The look loops own the live colours; this only asks that a
    /// field still names its place's light.
    #[test]
    fn fields_follow_the_places_lights() {
        for &t in &Theme::ALL {
            let hue = |c: Vec3| {
                let lab = oklab(c);
                lab.z.atan2(lab.y).to_degrees()
            };
            let l = way_light(stage(Some(t)));
            let a = hue(Vec3::new(l.red, l.green, l.blue));
            let b = hue(linear(field(stage(Some(t)))));
            let gap = ((a - b + 540.0) % 360.0 - 180.0).abs();
            assert!(gap <= 40.0, "{t:?}: {gap} degrees apart");
        }
    }

    #[test]
    fn leads_follow_the_rules() {
        for seed in 0..20u64 {
            let mut g = Game::new(seed);
            for _ in 0..14 {
                let l = lead(&g, None);
                let next = whereabouts(g.run_seed, g.depth + 1, &g.params).unwrap();
                assert_eq!(l.next, next);
                assert_eq!(l.between(), next != g.floor.whereabouts());
                assert_eq!(l.grade == WITHIN, !l.between());
                assert_eq!(
                    l.grand,
                    g.floor.stage.is_some() && matches!(next.place, Place::Dream(_))
                );
                g.player.pos = g.floor.stairs;
                g.apply(zrpg_core::Command::Descend, &mut Vec::new());
            }
        }
        // Without dreams, stage leads to stage, within and between.
        let off = GenParams {
            dreams: Dreams::Off,
            ..GenParams::default()
        };
        let g = Game::with_params(3, off);
        assert!(lead(&g, None).between(), "the ruins into a stage");
    }

    #[test]
    fn tools_can_say_where_an_arch_leads() {
        let g = Game::new(9);
        let told = lead(&g, Some((9, 3)));
        assert_eq!(told.next, whereabouts(9, 3, &g.params).unwrap());
        assert_ne!(told.next, lead(&g, None).next);
    }
}
