//! Billboard enemies: flat sprites standing in the 3D dungeon, always turned
//! to face the camera. Movement, wind-ups, hits and deaths come from core
//! events and are eased here.
//!
//! The zombie is a single still, brought to life by sway and lurch. The
//! creature kits (`art/kits`, packed by `tools/make_creatures.py` into
//! `sheets.rs`) are animated: each has four views (front, back, left, right)
//! of a locomotion cycle and three attacks, six frames each. Which view
//! shows depends on where the creature is heading relative to the camera,
//! as in the classic sprite shooters.
//!
//! The kits' animations are generated prototypes, and their documentation
//! says so; this code leans on them only where they are safe:
//!
//! - Gameplay timing stays in `zrpg_core`. An attack's lead-in frames are
//!   stretched over the core's wind-up, so the kit's hit frame appears
//!   exactly when the core deals the damage; its suggested timings never
//!   decide anything.
//! - Idle is walk frame 0, as the kits suggest; a stopping creature finishes
//!   its stride first rather than snapping to it.
//! - The kits have no death animation: the death collapse is drawn here.
//! - Left and right are separate drawings, never mirrored.
//!
//! ## Fitting the place
//!
//! A creature is drawn as large as the place it is in has room for, and
//! never larger than its kit made it. Each sheet says how tall its paint
//! ever stands above its feet, over every frame of every view, in bands out
//! from its middle (`sheets.rs`, measured by `tools/make_creatures.py`);
//! each place says what is overhead where creatures walk ([`Headroom`]):
//! in the ruins and the dreams the arches of their doorways, high enough
//! for every kind as its kit made it; the ceiling in the classic dungeon;
//! and in the stages the ribs, beams and door frames that cross the lane
//! (`depth.rs`), which hang lower over the lane's edges than over its
//! middle. A kind's size in a place is the largest at which all of
//! its paint, in every frame, at the top of its bob and however its own
//! motion stretches it, stays under that by [`HEAD_MARGIN`]: so nothing
//! slices the top off a head or a raised blade, standing under a rib or
//! seen under one from any distance. What a creature holds out sideways
//! past the lane's edge is beyond what the bays promise: it can pass behind
//! a rib's haunch as it passes into a corridor's wall.
//!
//! ## Tells
//!
//! Winding up, hurt or staggered, a creature stays itself: the glow of a
//! tell follows its own picture (`depth_grade.wgsl`), so its lights flare
//! and its darks stay dark, and a wind-up also runs a hot rim round its
//! outline, pulsing, which reads at a glance in the dark and in torchlight
//! alike.

use std::f32::consts::PI;

use bevy::light::NotShadowCaster;
use bevy::math::Affine2;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use zrpg_core::{Enemy, EnemyId, EnemyKind, EnemyState, Event, Floor, Place, Theme};

use crate::atmosphere::{GradedMaterial, Look};
use crate::contact::{ContactShadow, GlowPool};
use crate::level::{GroundHeights, WALL_HEIGHT, cell_center};
use crate::pause::Played;
use crate::view::PlayerCamera;
use crate::weapon_view::Shown;
use crate::{Frame, Run, depth, sheets, sprite_normals, textures};

/// The zombie, made from `art/zombie-reference.png` by `tools/make_sprite.py`.
/// Embedded so no platform has to load files at runtime.
const ZOMBIE_PNG: &[u8] = include_bytes!("../assets/zombie.png");
/// Standing height in world units (walls are 1.0).
const SPRITE_HEIGHT: f32 = 0.95;
/// Slightly longer than the core's step interval would allow, so motion
/// reads as a deliberate shuffle rather than a teleport.
const STEP_ANIM_SECS: f32 = 0.3;
/// Shoved back a cell by the gauntlets' heavy blow: a quick slide, feet
/// dragging, never a walk.
const SHOVE_SECS: f32 = 0.12;
/// A blow landing: how long its shockwave and shudder last, how far it
/// knocks the body back at full force, and the damage that counts as full
/// force (lighter blows land softer, on a square-root curve).
const IMPACT_SECS: f32 = 0.38;
const KNOCKBACK: f32 = 0.09;
const FULL_FORCE_DAMAGE: f32 = 8.0;
/// The faint warm tint of a fresh wound, at full force, and the glow of
/// it: light added to the body's own picture, so it shows in the dark too.
const WOUND_TINT: Color = Color::srgb(1.0, 0.6, 0.55);
const WOUND_GLOW: LinearRgba = LinearRgba::rgb(0.26, 0.08, 0.05);
/// A stagger flashes the body white for this long, this bright (added
/// light, so it shows in the dark too). The flash keeps this much of the
/// drawing: its darks lift only as far as the rest of this allows.
const STAGGER_FLASH_SECS: f32 = 0.1;
const STAGGER_FLASH: f32 = 2.2;
const STAGGER_OWN: f32 = 0.8;
/// Winding up: the warm lean of the body's own colours at the height of
/// it (slight: a pale wraith stays pale), the glow its lit parts take on,
/// and how fast the whole tell throbs, how deep, and how much of it is
/// there from the first moment.
const TELL_LEAN: Color = Color::srgb(1.0, 0.95, 0.88);
const TELL_GLOW: LinearRgba = LinearRgba::rgb(0.2, 0.11, 0.045);
const TELL_HZ: f32 = 3.0;
const TELL_THROB: f32 = 0.35;
/// The zombie's own motion: how far it sways and lurches (radians, about
/// its feet), how it breathes, and how it rears up and swells as it winds
/// up.
const SWAY: f32 = 0.035;
const LURCH: f32 = 0.09;
const BREATH: f32 = 0.012;
const REAR: f32 = 0.07;
const SWELL: f32 = 0.04;
const LUNGE_SECS: f32 = 0.2;
/// Dying: like an apparition in a dream, the body pales, drifts up and
/// comes apart pixel by pixel over this long.
const DISSOLVE_SECS: f32 = 1.1;
/// How far it drifts up and stretches as it goes, where there is room
/// overhead; under a low ceiling it rises as far as the room allows and by
/// drawing in this much of its height.
const DISSOLVE_RISE: f32 = 0.22;
const DISSOLVE_STRETCH: f32 = 0.18;
const DISSOLVE_DRAW: f32 = 0.12;
/// The pale it turns as it goes.
const DREAM_PALE: Color = Color::srgb(0.75, 0.85, 1.0);

/// Sheet layout, shared by every creature kit: 6 frames across, and for each
/// of the four views, four rows (locomotion, then three attacks). Frames are
/// the kits' 256 px masters, near the size a creature one cell ahead takes
/// on screen, trimmed of the empty sky above every pose; farther off, the
/// sheet's mip levels show reduced drawings.
const CELL_PX: Vec2 = Vec2::new(256.0, 160.0);
const FRAMES: usize = 6;
const ACTIONS: usize = 4;
const ROWS: usize = 4 * ACTIONS;
/// The kits' ground pivot in a trimmed cell, from its top-left: the middle
/// of the cell's bottom edge. The soles are drawn a little above it
/// (`Sheet::feet_px`).
const PIVOT_PX: Vec2 = Vec2::new(128.0, 160.0);
/// A creature's outline is measured in this many bands out from its
/// middle, each this wide on a sheet.
pub const BANDS: usize = 32;
const BAND_PX: f32 = 4.0;
/// How much better another view must fit before the sprite switches to it,
/// so a creature seen at 45 degrees doesn't flicker between two.
const VIEW_HYSTERESIS: f32 = 0.15;
/// Hovering creatures bob gently, this far up and down where there is room
/// overhead...
const HOVER_HEIGHT: f32 = 0.06;
/// ...and at least this far under a low ceiling, which their size leaves
/// room for: four pixels of the view, from one cell off. A smaller bob
/// rather than a smaller creature; at the bottom of it their tatters brush
/// the floor.
const HOVER_LEAST: f32 = 0.0125;
/// Nothing of a creature comes nearer than this to what is overhead: a
/// pixel of the view one cell off (0.006), a pixel of its own sheet
/// (0.006), and a little for the softer edge of its smaller mip levels.
pub const HEAD_MARGIN: f32 = 0.015;
/// The pool of shade under a creature (`contact.rs`) reaches this far from
/// under its feet, as a share of its height.
const SHADOW_REACH: f32 = 0.45;
/// The pale cold light a hovering creature throws on the haunted halls'
/// floor (`contact::GlowPool`), at its heart (linear, added).
const HOVER_GLOW: LinearRgba = LinearRgba::rgb(0.07, 0.085, 0.13);

/// One action on a sheet: a row of six frames.
pub struct Clip {
    pub name: &'static str,
    pub fps: f32,
    /// The frame (zero-based) the blow lands on; attacks only.
    pub hit: Option<usize>,
}

/// A creature kit's sprite sheet (see `tools/make_creatures.py`).
pub struct Sheet {
    pub png: &'static [u8],
    /// Standing height in world units.
    pub height: f32,
    /// Standing body height in sheet pixels (front walk, frame 0).
    pub body_px: f32,
    /// The clear rows between its feet, as it stands and walks, and its
    /// cells' bottom edge.
    pub feet_px: f32,
    /// The tallest its paint ever stands above its feet, in sheet pixels,
    /// over every frame of every view...
    pub top_px: f32,
    /// ...and the same for each band of `BAND_PX` out from its middle.
    pub tops_px: [u8; BANDS],
    pub locomotion: Clip,
    pub attacks: [Clip; 3],
}

impl Sheet {
    /// Wraiths hover: their cycle never stops.
    fn hovers(&self) -> bool {
        self.locomotion.name == "hover"
    }

    /// World units to a sheet pixel, at full size.
    fn unit(&self) -> f32 {
        self.height / self.body_px
    }
}

/// How much room a place has overhead where creatures walk, above the
/// ground: `middle` over the middle of the lane (`depth::MIDDLE_HALF`
/// either side), falling evenly to `edge` at the lane's edge
/// (`depth::LANE_HALF`), and `edge` beyond it. Each is already less
/// [`HEAD_MARGIN`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Headroom {
    pub middle: f32,
    pub edge: f32,
}

impl Headroom {
    /// A stage: its ribs, beams and door frames cross every lane, no lower
    /// than `depth::CLEAR_MIDDLE` over its middle and `depth::CLEAR_LANE`
    /// over its edge. Every form is heavy at the walls and has risen to a
    /// shallow band by the lane's edge, three hundredths under the ceiling,
    /// so a creature loses little to it. Corbelled slabs and joists cross
    /// the whole lane at one height; the crypt's round ribs have a little
    /// crown left to rise over the lane's middle, the haunted halls'
    /// pointed ones a little more; rough rock and basalt teeth, never the
    /// same twice, hang a hair higher at their lowest (but in the catacombs
    /// the lanterns' feet hang where the built ribs do:
    /// `rig::at::LANTERN_BOTTOM`). These are the undersides of the lowest
    /// rib of each stage, as `depth.rs` shapes them now (`depth::lowest_rib`
    /// is the check, in this file's tests: should a stage's ribs change, it
    /// says by how much these must).
    pub fn stage(theme: Theme) -> Headroom {
        let (middle, edge) = match theme {
            Theme::Crypt => (0.972, 0.97),
            Theme::Catacombs => (0.97, 0.97),
            Theme::Tombs => (0.97, 0.97),
            Theme::EmberDeep => (0.972, 0.972),
            Theme::Haunted => (0.977, 0.97),
            Theme::FallenKeep => (0.97, 0.97),
        };
        Headroom {
            middle: middle - HEAD_MARGIN,
            edge: edge - HEAD_MARGIN,
        }
    }

    /// The classic dungeon: a bare ceiling.
    pub const CLASSIC: Headroom = Headroom::under(WALL_HEIGHT);
    /// The ruins: open sky over the courts; the arches of the doorways are
    /// the lowest things overhead, 1.5 up over the middle of the lane and
    /// 1.3 over its edges.
    pub const RUINS: Headroom = Headroom {
        middle: 1.5 - HEAD_MARGIN,
        edge: 1.3 - HEAD_MARGIN,
    };
    /// The dreams, the sanctum and every patchwork: tall rooms, and
    /// doorways whose heads are no lower than 1.37 over the middle of the
    /// lane and 1.3 over its edges.
    pub const DREAM: Headroom = Headroom {
        middle: 1.37 - HEAD_MARGIN,
        edge: 1.3 - HEAD_MARGIN,
    };

    /// Under something level, `height` over the ground.
    const fn under(height: f32) -> Headroom {
        Headroom {
            middle: height - HEAD_MARGIN,
            edge: height - HEAD_MARGIN,
        }
    }

    pub fn of(floor: &Floor) -> Headroom {
        match (floor.place, floor.stage) {
            (Place::Dungeon, Some(stage)) => Headroom::stage(stage.theme),
            (Place::Dungeon, None) => Headroom::CLASSIC,
            (Place::Ruins, _) => Headroom::RUINS,
            (Place::Dream(_), _) => Headroom::DREAM,
        }
    }

    /// What is overhead `off` from the middle of the lane.
    pub fn at(&self, off: f32) -> f32 {
        let k = (off - depth::MIDDLE_HALF) / (depth::LANE_HALF - depth::MIDDLE_HALF);
        self.middle + (self.edge - self.middle) * k.clamp(0.0, 1.0)
    }
}

/// How a creature's paint stands at full size: the tallest it reaches
/// above its feet in each band out from its middle (over every frame it
/// has), and the most its own motion ever stretches it (across, up) and
/// tilts it about its feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    /// The tallest it stands, at rest.
    top: f32,
    /// How wide a band is.
    band: f32,
    tops: [f32; BANDS],
    stretch: Vec2,
    roll: f32,
}

impl Outline {
    /// A sheet's, as measured: the drawings carry all its motion.
    fn of_sheet(sheet: &Sheet) -> Outline {
        Outline {
            top: sheet.top_px * sheet.unit(),
            band: BAND_PX * sheet.unit(),
            tops: sheet.tops_px.map(|t| f32::from(t) * sheet.unit()),
            stretch: Vec2::ONE,
            roll: 0.0,
        }
    }

    /// A still's (the zombie), `height` tall, from its picture; it sways,
    /// breathes and rears up.
    fn of_still(image: &Image, height: f32) -> Outline {
        let (w, h) = (image.width() as usize, image.height() as usize);
        let unit = height / h as f32;
        let band = w as f32 * 0.5 * unit / BANDS as f32;
        // Without its pixels (never, for a decoded PNG), the whole card.
        let mut tops = [height; BANDS];
        if let Some(data) = image.data.as_ref().filter(|d| d.len() == w * h * 4) {
            tops = [0.0; BANDS];
            for x in 0..w {
                let Some(y) = (0..h).find(|y| data[(y * w + x) * 4 + 3] >= 128) else {
                    continue;
                };
                // Every band the column touches.
                let (lo, hi) = (x as f32 - w as f32 * 0.5, x as f32 + 1.0 - w as f32 * 0.5);
                let (near, far) = if lo * hi <= 0.0 {
                    (0.0, lo.abs().max(hi.abs()))
                } else {
                    (lo.abs().min(hi.abs()), lo.abs().max(hi.abs()))
                };
                let first = (near * unit / band) as usize;
                let last = ((far * unit / band - 1e-4) as usize).min(BANDS - 1);
                for top in &mut tops[first..=last] {
                    *top = top.max((h - y) as f32 * unit);
                }
            }
        }
        Outline {
            top: tops.iter().copied().fold(0.0, f32::max),
            band,
            tops,
            stretch: Vec2::new(1.0 + SWELL, 1.0 + BREATH + REAR),
            roll: SWAY + LURCH,
        }
    }

    /// How much room is left over it at `scale` under `headroom`: the
    /// least, over all its paint however its motion stretches and tilts
    /// it, of what is overhead there less how high the paint reaches
    /// (negative: it does not fit).
    fn room(&self, scale: f32, headroom: &Headroom) -> f32 {
        let mut room = f32::MAX;
        for (i, &top) in self.tops.iter().enumerate() {
            if top <= 0.0 {
                continue;
            }
            // The band's top, at its inner and outer ends.
            for x in [i as f32, i as f32 + 1.0] {
                let p = Vec2::new(x * self.band, top) * self.stretch * scale;
                // Tilted either way about the feet, and upright.
                for k in -4..=4 {
                    let q = Vec2::from_angle(self.roll * k as f32 / 4.0).rotate(p);
                    room = room.min(headroom.at(q.x.abs()) - q.y);
                }
            }
        }
        room
    }

    /// How much taller than it is it can be drawn at `scale` (under 1:
    /// how much it must draw in), upright and at rest, `lift` off the
    /// ground, and stay under `headroom`.
    fn most_stretch(&self, scale: f32, headroom: &Headroom, lift: f32) -> f32 {
        let mut most = f32::MAX;
        for (i, &top) in self.tops.iter().enumerate() {
            if top > 0.0 {
                let over = headroom.at((i as f32 + 1.0) * self.band * scale);
                most = most.min((over - lift) / (top * scale));
            }
        }
        most
    }

    /// The largest size (up to 1, as the kit made it) at which it stays
    /// under `headroom` with `lift` to spare for a hover's bob.
    fn fit(&self, headroom: &Headroom, lift: f32) -> f32 {
        if self.room(1.0, headroom) >= lift {
            return 1.0;
        }
        // Smaller always fits better: paint comes down, and in toward the
        // middle of the lane, where there is the most room.
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..24 {
            let mid = (lo + hi) * 0.5;
            if self.room(mid, headroom) >= lift {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

/// How a kind stands in a place: its size (1 as its kit made it), how far
/// its hover bobs up and down (none, for what walks), how tall it then
/// stands, and how much room that leaves overhead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    pub scale: f32,
    pub hover: f32,
    pub top: f32,
    pub room: f32,
}

impl Stance {
    fn of(outline: &Outline, hovers: bool, headroom: &Headroom) -> Stance {
        let least = if hovers { 2.0 * HOVER_LEAST } else { 0.0 };
        let scale = outline.fit(headroom, least);
        let room = outline.room(scale, headroom);
        Stance {
            scale,
            hover: if hovers {
                (room * 0.5).clamp(0.0, HOVER_HEIGHT)
            } else {
                0.0
            },
            top: outline.top * scale,
            room,
        }
    }

    /// A dying body's drift, `ease` of the way through (0..1), from
    /// `lifted` off the ground (a hover's bob): how far it has risen, and
    /// how much taller it is drawn. It rises and stretches as far as there
    /// is room under `headroom`; under a low ceiling it still rises a
    /// little, and draws in under it instead.
    fn drift(&self, outline: &Outline, headroom: &Headroom, ease: f32, lifted: f32) -> (f32, f32) {
        let room = (self.room - lifted).max(0.0);
        let rise = (DISSOLVE_RISE * ease).min(room + DISSOLVE_DRAW * self.top * ease);
        let most = outline.most_stretch(self.scale, headroom, lifted + rise);
        (rise, (1.0 + DISSOLVE_STRETCH * ease).min(most))
    }
}

/// A creature's tint and glow: what its lit colour is multiplied by, the
/// light added to it, how far that light follows its own picture (1: its
/// darks stay dark; 0: a flat glow), and how bright the rim round its
/// outline is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tells {
    tint: Color,
    glow: LinearRgba,
    own: f32,
    rim: f32,
}

/// White in a stagger (even a killing one), paling as it dies, a red
/// flush on a hit, and a warm throb with a hot rim while winding up
/// (`throb` 0..1 is where its pulse is).
fn tells(flash: f32, dying: Option<f32>, impact: f32, wind: f32, throb: f32) -> Tells {
    if flash > 0.0 {
        let k = flash / STAGGER_FLASH_SECS;
        Tells {
            tint: Color::WHITE,
            glow: LinearRgba::WHITE * (STAGGER_FLASH * k * k),
            own: STAGGER_OWN,
            rim: 0.0,
        }
    } else if let Some(k) = dying {
        // Paling into an apparition: a flat veil of light, as it was.
        Tells {
            tint: Color::WHITE.mix(&DREAM_PALE, k),
            glow: LinearRgba::rgb(0.05, 0.07, 0.1) * k,
            own: 0.0,
            rim: 0.0,
        }
    } else if impact > 0.0 {
        Tells {
            tint: Color::WHITE.mix(&WOUND_TINT, 0.5 * impact),
            glow: WOUND_GLOW * impact,
            own: 1.0,
            rim: 0.0,
        }
    } else {
        let pulse = wind * (1.0 - TELL_THROB * (1.0 - throb));
        Tells {
            tint: Color::WHITE.mix(&TELL_LEAN, wind),
            glow: TELL_GLOW * pulse,
            own: 1.0,
            rim: pulse,
        }
    }
}

pub struct EnemiesPlugin;

impl Plugin for EnemiesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EnemyAssets>().add_systems(
            Update,
            (sync_roster, react_to_events, animate)
                .chain()
                .in_set(Frame::Present),
        );
    }
}

/// A kind's mesh and texture, decoded when a floor needs them, and how its
/// paint stands.
struct KindArt {
    mesh: Handle<Mesh>,
    texture: Handle<Image>,
    /// Its painted relief (`sprite_normals`), while that is on.
    normals: Option<Handle<Image>>,
    sheet: Option<&'static Sheet>,
    outline: Outline,
}

#[derive(Resource, Default)]
pub(crate) struct EnemyAssets {
    kinds: HashMap<EnemyKind, KindArt>,
    /// A kind's sheet being decoded ahead of the area it stands in
    /// (`ahead.rs`), a few rows or a stretch of its levels at a time.
    making: Option<(EnemyKind, ArtJob)>,
}

/// A sheet on its way: decoding, then its levels, then (its colours made)
/// its sheet of normals decoding. (One at a time, ahead of an area: its
/// size does not matter.)
#[allow(clippy::large_enum_variant)]
enum ArtJob {
    Rows(textures::PngRows),
    Mips(textures::SpriteMips),
    Normals(Image, textures::PngRows),
}

/// How much of a sheet a step of making it ahead takes on: rows decoded,
/// or pixels of its levels worked out (about a millisecond's worth on a
/// desktop either way).
const ROWS_A_STEP: u32 = 6;
const PIXELS_A_STEP: usize = textures::MIP_PIXELS_A_STEP;

impl EnemyAssets {
    fn art(
        &mut self,
        kind: EnemyKind,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
    ) -> &KindArt {
        if !self.kinds.contains_key(&kind) {
            let sheet = sheets::sheet(kind);
            // Begun ahead: finished now; else made whole here.
            let (image, normals) = match self.making.take() {
                Some((k, job)) if k == kind => match job {
                    ArtJob::Rows(rows) => (
                        textures::sprite_mipmaps(rows.finish(), CELL_PX.as_uvec2()),
                        None,
                    ),
                    ArtJob::Mips(mips) => (mips.finish(), None),
                    ArtJob::Normals(image, rows) => (
                        image,
                        Some(sprite_normals::held(
                            rows.finish(),
                            sprite_normals::CREATURE_LEVELS,
                        )),
                    ),
                },
                other => {
                    self.making = other;
                    let image = match sheet {
                        Some(s) => {
                            textures::sprite_mipmaps(textures::embedded(s.png), CELL_PX.as_uvec2())
                        }
                        None => textures::embedded(ZOMBIE_PNG),
                    };
                    (image, None)
                }
            };
            // Its painted relief, while that is on (decoded ahead with
            // the rest, or here).
            let normals = sprite_normals::on().then(|| {
                normals.unwrap_or_else(|| {
                    sprite_normals::sheet(
                        sprite_normals::creature(kind),
                        sprite_normals::CREATURE_LEVELS,
                    )
                })
            });
            self.kinds
                .insert(kind, kind_art(sheet, image, normals, meshes, images));
        }
        &self.kinds[&kind]
    }

    /// Whether `kind`'s art is made.
    pub(crate) fn has(&self, kind: EnemyKind) -> bool {
        self.kinds.contains_key(&kind)
    }

    /// `kind`'s card, sheet and painted relief (while that is on), once
    /// made.
    #[allow(clippy::type_complexity)]
    pub(crate) fn made(
        &self,
        kind: EnemyKind,
    ) -> Option<(Handle<Mesh>, Handle<Image>, Option<Handle<Image>>)> {
        self.kinds
            .get(&kind)
            .map(|a| (a.mesh.clone(), a.texture.clone(), a.normals.clone()))
    }

    /// One step of making `kind`'s art ahead of the area it stands in (a
    /// few rows of its sheet decoded, or a stretch of its levels): true
    /// once it is made. To the very art [`EnemyAssets::art`] makes at once.
    pub(crate) fn make_ahead(
        &mut self,
        kind: EnemyKind,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
    ) -> bool {
        if self.has(kind) {
            return true;
        }
        let Some(sheet) = sheets::sheet(kind) else {
            let _span = crate::spans::span("residents:whole");
            self.art(kind, meshes, images);
            return true;
        };
        if self.making.as_ref().is_none_or(|(k, _)| *k != kind) {
            let _span = crate::spans::span("residents:open");
            let Some(rows) = textures::PngRows::new(sheet.png) else {
                self.art(kind, meshes, images);
                return true;
            };
            self.making = Some((kind, ArtJob::Rows(rows)));
            return false;
        }
        let Some((_, job)) = self.making.as_mut() else {
            return false;
        };
        let made = match job {
            ArtJob::Rows(rows) => {
                let _span = crate::spans::span("residents:rows");
                if rows.step(ROWS_A_STEP)
                    && let Some((_, ArtJob::Rows(rows))) = self.making.take()
                {
                    let mips = textures::SpriteMips::new(rows.finish(), CELL_PX.as_uvec2());
                    self.making = Some((kind, ArtJob::Mips(mips)));
                }
                false
            }
            ArtJob::Mips(mips) => {
                let _span = crate::spans::span("residents:mips");
                let done = mips.step(PIXELS_A_STEP);
                // Its colours made: its relief next, while that is on,
                // decoded a few rows a step as they were.
                let relief = (done && sprite_normals::on())
                    .then(|| textures::PngRows::new(sprite_normals::creature(kind)))
                    .flatten();
                match relief {
                    Some(rows) => {
                        if let Some((_, ArtJob::Mips(mips))) = self.making.take() {
                            self.making = Some((kind, ArtJob::Normals(mips.finish(), rows)));
                        }
                        false
                    }
                    None => done,
                }
            }
            ArtJob::Normals(_, rows) => {
                let _span = crate::spans::span("residents:relief");
                rows.step(ROWS_A_STEP)
            }
        };
        if made {
            let _span = crate::spans::span("residents:art");
            self.art(kind, meshes, images);
        }
        made
    }
}

/// What a creature is drawn in, in `look`'s place: its sheet, cut out.
pub(crate) fn actor_material(
    look: &Look,
    texture: Handle<Image>,
    normals: Option<Handle<Image>>,
) -> GradedMaterial {
    let relief = normals.is_some().then_some(sprite_normals::CREATURE_RELIEF);
    let mut material = look.graded_actor(StandardMaterial {
        base_color_texture: Some(texture),
        // Its painted relief (`sprite_normals`): the cell `uv_transform`
        // picks on its colours it picks on its normals too.
        normal_map_texture: normals,
        alpha_mode: AlphaMode::Mask(0.5),
        // Lit like the walls: enemies loom out of the dark as torchlight
        // finds them. The wind-up and hit tells also glow (emissive), so
        // they read even outside the light.
        reflectance: 0.2,
        perceptual_roughness: 0.9,
        cull_mode: None,
        uv_transform: cell_transform(0, 0),
        ..default()
    });
    if let Some(relief) = relief {
        material.extension.set_relief(relief);
    }
    material
}

/// A kind's art from its sheet's picture, decoded and with its levels.
fn kind_art(
    sheet: Option<&'static Sheet>,
    image: Image,
    normals: Option<Image>,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
) -> KindArt {
    let outline = match sheet {
        Some(s) => Outline::of_sheet(s),
        None => Outline::of_still(&image, SPRITE_HEIGHT),
    };
    // Every mesh has its origin at the creature's feet: the soles,
    // not the pivot a little under them.
    let mesh = match sheet {
        Some(s) => sheet_card(s),
        None => {
            let aspect = image.width() as f32 / image.height() as f32;
            Mesh::from(Rectangle::new(SPRITE_HEIGHT * aspect, SPRITE_HEIGHT))
                .translated_by(Vec3::Y * SPRITE_HEIGHT * 0.5)
        }
    };
    KindArt {
        // With the tangents its relief needs, while that is on.
        mesh: meshes.add(sprite_normals::creature_card(mesh)),
        texture: images.add(image),
        normals: normals.map(|n| images.add(n)),
        sheet,
        outline,
    }
}

/// The card a sheet's frames are drawn on, at full size, its origin under
/// the middle of the soles.
fn sheet_card(sheet: &Sheet) -> Mesh {
    let unit = sheet.unit();
    let above = (PIVOT_PX.y - sheet.feet_px) * unit;
    let size = CELL_PX * unit;
    Mesh::from(Rectangle::new(size.x, size.y)).translated_by(Vec3::Y * (above - size.y * 0.5))
}

/// Which way a sprite is seen from: its sheet's views, in row order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Front,
    Back,
    Left,
    Right,
}

/// An attack in progress: which of the three, and how long since the blow
/// landed (`None` while still winding up).
#[derive(Clone, Copy, Debug)]
struct Attack {
    clip: usize,
    since_strike: Option<f32>,
}

/// A death in progress: seconds since it began.
#[derive(Clone, Copy, Debug)]
struct Dying {
    t: f32,
}

impl Dying {
    /// 0 whole, 1 gone.
    fn progress(&self) -> f32 {
        (self.t / DISSOLVE_SECS).min(1.0)
    }
}

#[derive(Component)]
pub(crate) struct EnemySprite {
    pub(crate) id: EnemyId,
    sheet: Option<&'static Sheet>,
    /// Ground position, eased between cells over `move_secs`; `shoved`
    /// when a blow drove it there (it slides, not walks).
    from: Vec3,
    to: Vec3,
    move_t: f32,
    move_secs: f32,
    shoved: bool,
    /// Which way it is going or looking, on the ground plane.
    heading: Vec3,
    view: View,
    /// Seconds of locomotion played.
    cycle_t: f32,
    attack: Option<Attack>,
    attacks_made: u32,
    /// How far into its wind-up it was last seen (0..1): held while a blow
    /// that staggers it is still to be seen landing.
    lead_in: f32,
    /// 0..1, how far into the wind-up pose (eased each frame).
    wind: f32,
    /// The last blow landed: (force 0..1, seconds since).
    impact: Option<(f32, f32)>,
    /// Seconds left of a stagger's white flash.
    flash: f32,
    lunge: f32,
    dying: Option<Dying>,
    /// Steps taken so far; alternates the lurch from side to side.
    steps: u32,
    /// How it stands in this place: its size, its hover, the room left
    /// over it; and its outline under what is overhead here, for the drift
    /// of its death.
    stance: Stance,
    outline: Outline,
    headroom: Headroom,
    material: Handle<GradedMaterial>,
}

impl EnemySprite {
    fn ground(&self) -> Vec3 {
        let t = (self.move_t / self.move_secs).min(1.0);
        self.from.lerp(self.to, t * t * (3.0 - 2.0 * t))
    }

    /// Its own place in its hover's or its sway's rhythm, so no two keep
    /// time: the same seen through the arch as once you are there. (With
    /// the mark of what is seen through the arch in it, the number would
    /// be too large to add a moment to, and the creature stand frozen.)
    fn own_time(&self) -> f32 {
        (self.id & !BEYOND_ID) as f32
    }

    /// The sheet cell to show now: (frame, row).
    fn cell(&self, sheet: &Sheet, enemy: Option<&Enemy>) -> (usize, usize) {
        let (action, frame) = match self.attack {
            Some(Attack { clip, since_strike }) => {
                let c = &sheet.attacks[clip];
                let hit = c.hit.unwrap_or(FRAMES / 2).clamp(1, FRAMES - 1);
                let frame = match since_strike {
                    // Lead-in frames spread over the core's wind-up; once
                    // the core has moved on (a blow that staggers it, not
                    // yet seen), it holds where it was.
                    None => {
                        let progress = match enemy.map(|e| (e.state, e.stats().wind_up)) {
                            Some((EnemyState::WindUp { left }, wind_up)) => 1.0 - left / wind_up,
                            _ => self.lead_in,
                        };
                        ((progress.max(0.0) * hit as f32) as usize).min(hit - 1)
                    }
                    Some(t) => (hit + (t * c.fps) as usize).min(FRAMES - 1),
                };
                (1 + clip, frame)
            }
            None => (0, cycle_frame(sheet, self.cycle_t)),
        };
        (frame, self.view as usize * ACTIONS + action)
    }
}

fn cycle_frame(sheet: &Sheet, t: f32) -> usize {
    (t * sheet.locomotion.fps) as usize % FRAMES
}

/// Which run/floor the spawned sprites belong to.
#[derive(Default, PartialEq)]
struct Roster(Option<(u64, u32)>);

#[allow(clippy::too_many_arguments)]
fn sync_roster(
    mut commands: Commands,
    run: Res<Run>,
    mut assets: ResMut<EnemyAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GradedMaterial>>,
    sprites: Query<Entity, With<EnemySprite>>,
    mut roster: Local<Roster>,
) {
    let _span = crate::spans::span("creatures:sync_roster");
    let id = Some((run.run_seed, run.depth));
    if roster.0 == id {
        return;
    }
    roster.0 = id;
    crate::spans::flush_begin(&mut commands, "flush:creatures");
    for e in &sprites {
        commands.entity(e).despawn();
    }
    let look = Look::of(&run.floor);
    let headroom = Headroom::of(&run.floor);
    let player = cell_center(run.player.pos);
    // In the stages a creature stands in a pool of shade; the original
    // dungeon, the ruins and the dreams are as they were.
    let grounded = run.floor.place == Place::Dungeon && run.floor.stage.is_some();
    for enemy in &run.enemies {
        let (drawn, height, hovers) = sprite_of(
            enemy,
            enemy.id,
            &look,
            headroom,
            player,
            (&mut assets, &mut meshes, &mut images, &mut materials),
        );
        // [shadows] The card casts toward the torch in your hand, which it
        // faces; a second, drawn in no view, turns to the lamp that holds
        // the shadow cube and casts from it (`shadows.rs`).
        let turned = crate::shadows::enabled().then(|| (drawn.1.clone(), drawn.2.clone()));
        // [thrown] In a stage, what walks also throws a drawn shadow from
        // the lamp that lights it most (`thrown.rs`), wherever it does
        // not stand in the light of the lamp that throws its real shadow.
        // What hovers throws none, nor does a kind with no sheet.
        let thrower = sheets::sheet(enemy.kind)
            .filter(|_| grounded && !hovers && crate::shadows::enabled())
            .and_then(|sheet| {
                let (_, texture, _) = assets.made(enemy.kind)?;
                let unit = sheet.unit();
                Some(crate::thrown::Thrower::new(
                    texture,
                    CELL_PX.x * unit,
                    (PIVOT_PX.y - sheet.feet_px) * unit,
                    (CELL_PX.y - sheet.feet_px) / CELL_PX.y,
                    sheet.height,
                ))
            });
        let mut sprite = commands.spawn(drawn);
        if let Some(thrower) = thrower {
            sprite.insert(thrower);
        }
        if let Some(card) = turned {
            // The two cards cross: the one drawn takes no shadow, or half
            // of it would stand in the other's.
            sprite
                .remove::<NotShadowCaster>()
                .insert(bevy::light::NotShadowReceiver)
                .with_child((card, crate::shadows::turned_card()));
        }
        if grounded {
            sprite.insert(ContactShadow::new(height * SHADOW_REACH));
            // In the haunted halls what hovers glows: its pale light lies
            // on the flags under it, so it is in the place, not on it.
            let haunted = run.floor.stage.is_some_and(|s| s.theme == Theme::Haunted);
            if haunted && hovers {
                sprite.insert(GlowPool {
                    radius: height * SHADOW_REACH,
                    color: HOVER_GLOW,
                });
            }
        }
    }
    crate::spans::flush_end(&mut commands, "flush:creatures");
    // Keep only this floor's sheets decoded: each is a few megabytes of
    // texture, which matters on phones and in the browser.
    assets
        .kinds
        .retain(|kind, _| run.enemies.iter().any(|e| e.kind == *kind));
}

/// What a resident is drawn as, standing as it does when its area comes
/// into view: its sprite (as `id`), mesh, material and place; and its
/// height and whether it hovers.
#[allow(clippy::type_complexity)]
fn sprite_of(
    enemy: &Enemy,
    id: EnemyId,
    look: &Look,
    headroom: Headroom,
    player: Vec3,
    (assets, meshes, images, materials): (
        &mut EnemyAssets,
        &mut Assets<Mesh>,
        &mut Assets<Image>,
        &mut Assets<GradedMaterial>,
    ),
) -> (
    (
        EnemySprite,
        Mesh3d,
        MeshMaterial3d<GradedMaterial>,
        Transform,
        NotShadowCaster,
    ),
    f32,
    bool,
) {
    let art = assets.art(enemy.kind, meshes, images);
    // One material each so a blow bends only the enemy that was hit.
    let material = materials.add(actor_material(
        look,
        art.texture.clone(),
        art.normals.clone(),
    ));
    let at = cell_center(enemy.pos);
    let hovers = art.sheet.is_some_and(Sheet::hovers);
    let stance = Stance::of(&art.outline, hovers, &headroom);
    let height = art.sheet.map_or(SPRITE_HEIGHT, |s| s.height) * stance.scale;
    // Come back to in the middle of winding up: it shows, as it would have.
    let winding = matches!(enemy.state, EnemyState::WindUp { .. });
    let sprite = EnemySprite {
        id,
        sheet: art.sheet,
        from: at,
        to: at,
        move_t: STEP_ANIM_SECS,
        move_secs: STEP_ANIM_SECS,
        shoved: false,
        // Sentries stand watching the way the player comes in.
        heading: (player - at).normalize_or(Vec3::Z),
        view: View::Front,
        cycle_t: 0.0,
        attack: winding.then(|| Attack {
            clip: attack_clip(id, 0),
            since_strike: None,
        }),
        attacks_made: u32::from(winding),
        lead_in: 0.0,
        wind: 0.0,
        impact: None,
        flash: 0.0,
        lunge: 0.0,
        dying: None,
        steps: 0,
        stance,
        outline: art.outline,
        headroom,
        material: material.clone(),
    };
    (
        (
            sprite,
            Mesh3d(art.mesh.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(at),
            // A billboard's shadow would swing with the camera.
            NotShadowCaster,
        ),
        height,
        hovers,
    )
}

/// The ids of residents of the next area seen through the arch: set apart
/// from every id in the area in view, so nothing that happens here moves
/// them.
const BEYOND_ID: EnemyId = 1 << 31;

/// Spawn under `parent` the residents of the next area (`next`, as it will
/// be walked into) as they stand when it comes into view: for the next
/// area seen through the arch (`beyond.rs`). Nothing of this area moves
/// them; they turn to the eye that sees them. Where they will stand in a
/// pool of shade once you are through (and in the haunted halls, what
/// hovers in its pale light), they stand in it here too, laid as a piece
/// of the area (`contact::spawn_beyond`), so nothing appears under them as
/// you step through.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_beyond(
    parent: &mut ChildSpawnerCommands,
    next: &zrpg_core::Game,
    residents: &[Enemy],
    made: (
        &mut EnemyAssets,
        &mut Assets<Mesh>,
        &mut Assets<Image>,
        &mut Assets<GradedMaterial>,
    ),
    contact: Option<&crate::contact::ContactAssets>,
    plain: &mut Assets<StandardMaterial>,
    ground: &crate::level::GroundHeights,
) {
    let (assets, meshes, images, materials) = made;
    let look = Look::of(&next.floor);
    let headroom = Headroom::of(&next.floor);
    let player = cell_center(next.player.pos);
    // As `sync_roster` grounds them.
    let grounded = next.floor.place == Place::Dungeon && next.floor.stage.is_some();
    let haunted = next.floor.stage.is_some_and(|s| s.theme == Theme::Haunted);
    for enemy in residents {
        let (drawn, height, hovers) = sprite_of(
            enemy,
            enemy.id | BEYOND_ID,
            &look,
            headroom,
            player,
            (&mut *assets, &mut *meshes, &mut *images, &mut *materials),
        );
        let at = drawn.3.translation;
        parent.spawn(drawn);
        if grounded {
            let under = ground.at(at);
            crate::contact::spawn_beyond(
                parent,
                contact,
                ContactShadow::new(height * SHADOW_REACH),
                at,
                under,
                player,
            );
            if haunted && hovers {
                crate::contact::spawn_beyond_glow(
                    parent,
                    contact,
                    plain,
                    GlowPool {
                        radius: height * SHADOW_REACH,
                        color: HOVER_GLOW,
                    },
                    at,
                    under,
                    player,
                );
            }
        }
    }
}

/// UV transform selecting one cell of a sheet (or the whole of a still).
fn cell_transform(frame: usize, row: usize) -> Affine2 {
    Affine2::from_scale_angle_translation(
        Vec2::new(1.0 / FRAMES as f32, 1.0 / ROWS as f32),
        0.0,
        Vec2::new(frame as f32 / FRAMES as f32, row as f32 / ROWS as f32),
    )
}

/// Creatures move, wind up, flinch and die as the player sees it
/// (`Shown`): a blow lands when the weapon is seen to land it.
fn react_to_events(shown: Res<Shown>, run: Res<Run>, mut sprites: Query<&mut EnemySprite>) {
    let player = cell_center(run.player.pos);
    for event in shown.iter() {
        let id = match *event {
            Event::EnemyMoved { id, .. }
            | Event::KnockedBack { id, .. }
            | Event::EnemyWindUp { id }
            | Event::EnemyHurt { id, .. }
            | Event::EnemyStruck { id, .. }
            | Event::EnemyDied { id, .. } => id,
            _ => continue,
        };
        let Some(mut s) = sprites.iter_mut().find(|s| s.id == id) else {
            continue;
        };
        match *event {
            Event::EnemyMoved { to, .. } => {
                s.from = s.ground();
                s.to = cell_center(to);
                s.move_t = 0.0;
                s.move_secs = STEP_ANIM_SECS;
                s.shoved = false;
                s.steps += 1;
                s.heading = (s.to - s.from).normalize_or(s.heading);
            }
            // Driven back a cell, still facing you.
            Event::KnockedBack { to, .. } => {
                s.from = s.ground();
                s.to = cell_center(to);
                s.move_t = 0.0;
                s.move_secs = SHOVE_SECS;
                s.shoved = true;
            }
            Event::EnemyWindUp { .. } => {
                let clip = attack_clip(id, s.attacks_made);
                s.attacks_made += 1;
                s.lead_in = 0.0;
                s.attack = Some(Attack {
                    clip,
                    since_strike: None,
                });
                s.heading = (player - s.to).normalize_or(s.heading);
            }
            Event::EnemyHurt {
                damage, staggered, ..
            } => {
                // A second blow while the first still rings takes the harder.
                let force = impact_force(damage);
                let ringing = s.impact.map_or(0.0, |(f, age)| f * impact_fade(age));
                s.impact = Some((force.max(ringing), 0.0));
                // A stagger knocks it out of its attack, in a flash of white.
                if staggered {
                    s.attack = None;
                    s.flash = STAGGER_FLASH_SECS;
                }
            }
            Event::EnemyStruck { .. } => {
                s.lunge = LUNGE_SECS;
                let clip = s.attack.map_or(0, |a| a.clip);
                s.attack = Some(Attack {
                    clip,
                    since_strike: Some(0.0),
                });
            }
            Event::EnemyDied { .. } => {
                s.dying = Some(Dying { t: 0.0 });
                s.attack = None;
            }
            _ => {}
        }
    }
}

/// Which of the three attacks creature `id`'s `n`th wind-up draws.
fn attack_clip(id: EnemyId, n: u32) -> usize {
    (zrpg_core::rng::mix64(id as u64 ^ (n as u64) << 32) % 3) as usize
}

/// How hard a blow of `damage` lands, 0..1: even a spark is felt, and a
/// crushing blow lands at full force.
fn impact_force(damage: i32) -> f32 {
    (damage.max(0) as f32 / FULL_FORCE_DAMAGE)
        .sqrt()
        .clamp(0.3, 1.0)
}

/// How much of a blow's force is left `age` seconds after it lands.
fn impact_fade(age: f32) -> f32 {
    let left = (1.0 - age / IMPACT_SECS).max(0.0);
    left * left
}

/// The view that best fits a creature heading `heading`, seen from a camera
/// in direction `to_cam` with its right-hand side along `cam_right`.
fn pick_view(heading: Vec3, to_cam: Vec3, cam_right: Vec3, current: View) -> View {
    let fit = |v: View| match v {
        View::Front => heading.dot(to_cam),
        View::Back => -heading.dot(to_cam),
        // Facing screen-right: heading along the camera's right.
        View::Right => heading.dot(cam_right),
        View::Left => -heading.dot(cam_right),
    };
    let best = [View::Front, View::Back, View::Left, View::Right]
        .into_iter()
        .max_by(|a, b| fit(*a).total_cmp(&fit(*b)))
        .unwrap_or(current);
    if fit(best) > fit(current) + VIEW_HYSTERESIS {
        best
    } else {
        current
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn animate(
    mut commands: Commands,
    time: Res<Time<Played>>,
    run: Res<Run>,
    ground_heights: Res<GroundHeights>,
    cams: Query<&Transform, (With<PlayerCamera>, Without<EnemySprite>)>,
    eyes: Option<Res<crate::beyond::Eyes>>,
    mut sprites: Query<(
        Entity,
        &mut EnemySprite,
        &mut Transform,
        Option<&mut ContactShadow>,
        Option<&bevy::camera::visibility::RenderLayers>,
        // [thrown] Its drawn shadow (`thrown.rs`).
        Option<&mut crate::thrown::Thrower>,
    )>,
    mut materials: ResMut<Assets<GradedMaterial>>,
) {
    let Ok(main) = cams.single() else {
        return;
    };
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let player_here = cell_center(run.player.pos);

    for (entity, mut s, mut t, shadow, layers, thrower) in &mut sprites {
        // Face the heading of the eye that sees it (yours, or the next
        // area's through the arch; ignoring pitch/roll) so sprites stay
        // upright.
        let beyond = crate::beyond::Eyes::beyond(layers);
        let cam = eyes.as_ref().and_then(|e| e.of(layers)).unwrap_or(*main);
        let (cam_yaw, _, _) = cam.rotation.to_euler(EulerRot::YXZ);
        let facing = Quat::from_rotation_y(cam_yaw);
        let cam_right = facing * Vec3::X;
        let player = if beyond {
            cam.translation.with_y(0.0)
        } else {
            player_here
        };
        s.move_t += dt;
        if let Some((_, age)) = s.impact.as_mut() {
            *age += dt;
        }
        if s.impact.is_some_and(|(_, age)| age >= IMPACT_SECS) {
            s.impact = None;
        }
        let (force, impact_age) = s.impact.unwrap_or((0.0, 0.0));
        let impact = force * impact_fade(impact_age);
        s.lunge = (s.lunge - dt).max(0.0);
        s.flash = (s.flash - dt).max(0.0);
        let enemy = run.enemies.iter().find(|e| e.id == s.id && !beyond);
        if let Some(e) = enemy
            && let EnemyState::WindUp { left } = e.state
        {
            s.lead_in = 1.0 - left / e.stats().wind_up;
        }
        // Winding up as seen: from its tell until it strikes, or until a
        // blow that staggers it is seen to land.
        let winding = s.attack.is_some_and(|a| a.since_strike.is_none());
        let target = if winding { 1.0 } else { 0.0 };
        s.wind += (target - s.wind) * (dt * 10.0).min(1.0);

        let ground = s.ground();
        let toward = (player - ground).normalize_or_zero();
        let lunge = (s.lunge / LUNGE_SECS * PI).sin().max(0.0);
        let moving = s.move_t < s.move_secs && !s.shoved;
        // Next to the player (and not walking off), it squares up to you.
        if enemy.is_some_and(|e| e.pos.manhattan(run.player.pos) == 1) && !moving {
            s.heading = toward;
        }

        let mut feet = ground + Vec3::Y * ground_heights.at(ground);
        // How far its hover has it off the ground.
        let mut lifted = 0.0;
        let (roll, mut sx, mut sy);
        if let Some(sheet) = s.sheet {
            // The drawings carry the motion; the sprite only leans in.
            roll = 0.0;
            sx = 1.0;
            sy = 1.0;
            feet += toward * 0.1 * lunge;
            let to_cam = (cam.translation - feet).with_y(0.0).normalize_or_zero();
            s.view = pick_view(s.heading, to_cam, cam_right, s.view);
            if let Some(a) = s.attack.as_mut()
                && let Some(since) = a.since_strike.as_mut()
            {
                *since += dt;
                let clip = &sheet.attacks[a.clip];
                let hit = clip.hit.unwrap_or(FRAMES / 2);
                if (hit as f32 + *since * clip.fps) >= FRAMES as f32 {
                    s.attack = None;
                }
            }
            // Walk while moving, then finish the stride to frame 0 (idle).
            // Hoverers never stop.
            if sheet.hovers() {
                s.cycle_t += dt;
                lifted = s.stance.hover * (1.0 + (now * 2.1 + s.own_time()).sin());
                feet.y += lifted;
            } else if moving || cycle_frame(sheet, s.cycle_t) != 0 {
                s.cycle_t += dt;
            } else {
                s.cycle_t = 0.0;
            }
        } else {
            // A slow sway, a lurch to alternating sides on each step, rearing
            // up during the wind-up, and a lunge when the blow lands.
            let phase = now * 1.6 + s.own_time() * 1.7;
            let step_t = if s.shoved {
                1.0
            } else {
                (s.move_t / s.move_secs).min(1.0)
            };
            let side = if s.steps % 2 == 0 { 1.0 } else { -1.0 };
            roll = SWAY * phase.sin() + side * LURCH * (step_t * PI).sin();
            sy = 1.0 + BREATH * (phase * 2.0).sin() + REAR * s.wind;
            sx = 1.0 + SWELL * s.wind;
            feet += toward * (0.06 * s.wind + 0.3 * lunge);
        }

        // Knocked back from you, fast, then easing back.
        feet -= toward * KNOCKBACK * impact * (impact_age / 0.03).min(1.0);

        let mut rotation = facing * Quat::from_rotation_z(roll);
        let mut dissolve = 0.0;
        if let Some(d) = s.dying.as_mut() {
            d.t += dt;
            if d.t >= DISSOLVE_SECS {
                commands.entity(entity).despawn();
                continue;
            }
            // Drift up, thin out, and come apart: as far up as there is
            // room for.
            let k = d.progress();
            let ease = k * (2.0 - k);
            let (rise, stretch) = s.stance.drift(&s.outline, &s.headroom, ease, lifted);
            feet.y += rise;
            sy = stretch;
            sx = 1.0 - 0.5 * DISSOLVE_STRETCH * ease;
            rotation = facing;
            dissolve = k.powf(0.8);
        }
        // Its shade goes as it does.
        if let Some(mut shadow) = shadow {
            let left = 1.0 - dissolve;
            if shadow.strength != left {
                shadow.strength = left;
            }
        }
        // Pivot at the feet so swaying never lifts them off the floor; as
        // large as this place has room for.
        let fit = s.stance.scale;
        *t = Transform::from_translation(feet)
            .with_rotation(rotation)
            .with_scale(Vec3::new(sx * fit, sy * fit, 1.0));

        // Tint and glow: white in a stagger (even a killing one), red on
        // hit, a warm throb and a hot rim while winding up.
        let throb = 0.5 + 0.5 * (now * TELL_HZ * std::f32::consts::TAU).sin();
        let Tells {
            tint: color,
            glow,
            own,
            rim,
        } = tells(
            s.flash,
            s.dying.map(|d| d.progress()),
            impact,
            s.wind,
            throb,
        );
        let uv = match s.sheet {
            Some(sheet) => {
                let (frame, row) = s.cell(sheet, enemy);
                cell_transform(frame, row)
            }
            None => Affine2::IDENTITY,
        };
        // [thrown] Its drawn shadow shows the frame it shows.
        if let Some(mut thrower) = thrower
            && thrower.cell != uv
        {
            thrower.cell = uv;
        }
        // Sheets break up in blocks about two of their pixels across (one
        // pixel of a creature one cell ahead); the zombie still on its own
        // smaller grid.
        let grid = if s.sheet.is_some() {
            CELL_PX.x / 2.0
        } else {
            64.0
        };
        if let Some(mut m) = materials.get_mut(&s.material)
            && (m.base.base_color != color
                || m.base.emissive != glow
                || m.base.uv_transform != uv
                || m.extension.dissolve() != dissolve
                || m.extension.impact() != (impact, impact_age)
                || m.extension.tell() != (rim, own))
        {
            m.base.base_color = color;
            m.base.emissive = glow;
            m.base.uv_transform = uv;
            m.extension.set_dissolve(dissolve, grid);
            m.extension.set_impact(impact, impact_age);
            m.extension.set_tell(rim, own);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kind's art made ahead a step at a time (`ahead.rs`) is its art
    /// made at once, to the bit, over many short steps.
    #[test]
    fn a_kinds_art_made_in_steps_is_its_art_made_at_once() {
        let (mut meshes, mut images) = (Assets::<Mesh>::default(), Assets::<Image>::default());
        let kind = EnemyKind::Mummy;
        let mut ahead = EnemyAssets::default();
        let mut took = Vec::new();
        loop {
            let began = std::time::Instant::now();
            let made = ahead.make_ahead(kind, &mut meshes, &mut images);
            took.push(began.elapsed());
            // What a long step was spent on (`ZRPG_SPANS=1`).
            let spans = crate::spans::take();
            if began.elapsed().as_secs_f32() > 0.002 && !spans.is_empty() {
                eprintln!("  step {}: {spans:?}", took.len() - 1);
            }
            if made {
                break;
            }
        }
        eprintln!(
            "{kind:?}: {} steps; {}",
            took.len(),
            crate::synth::tests::longest(&took)
        );
        let mut once = EnemyAssets::default();
        let (_, stepped, relief) = ahead.made(kind).expect("made");
        let art = once.art(kind, &mut meshes, &mut images);
        let (at_once, relief_at_once) = (art.texture.clone(), art.normals.clone());
        let (a, b) = (images.get(&stepped).unwrap(), images.get(&at_once).unwrap());
        assert_eq!(a.texture_descriptor, b.texture_descriptor);
        assert!(a.data == b.data, "the very same sheet and levels");
        // And its painted relief, decoded in steps after them.
        assert_eq!(relief.is_some(), sprite_normals::on());
        if let (Some(a), Some(b)) = (relief, relief_at_once) {
            let (a, b) = (images.get(&a).unwrap(), images.get(&b).unwrap());
            assert_eq!(a.texture_descriptor, b.texture_descriptor);
            assert!(a.data == b.data, "the very same relief");
        }
        assert!(took.len() > 100, "{} steps", took.len());
    }

    #[test]
    fn a_creature_wears_its_painted_relief_only_with_its_sheet_of_normals() {
        // With its sheet of normals: the sheet on its material, read with
        // the cell its colours are, and how it turns the light. Without
        // (`ZRPG_SPRITE_NORMALS=0`): nothing of it, the material as it was.
        let look = Look::stage(Theme::Tombs);
        let with = actor_material(&look, Handle::default(), Some(Handle::default()));
        assert!(with.base.normal_map_texture.is_some());
        assert_eq!(
            with.extension.relief(),
            Some(sprite_normals::CREATURE_RELIEF)
        );
        let without = actor_material(&look, Handle::default(), None);
        assert!(without.base.normal_map_texture.is_none());
        assert_eq!(without.extension.relief(), None);
        // A creature is shaded by the room alone (nothing of the lamps'
        // light on the side it turns from them) and has the brighter rim;
        // a prop is a thing of the room and keeps a share of that light.
        let (c, p) = (sprite_normals::CREATURE_RELIEF, sprite_normals::PROP_RELIEF);
        assert!(c.turn > 0.0 && c.wrap == 0.0 && c.rim > p.rim);
        assert!(p.turn > 0.0 && p.wrap > 0.0);
        // Before its lamp a creature is a dark shape; a prop is not.
        assert!(c.shade > 0.0 && p.shade == 0.0);
    }

    #[test]
    fn views_follow_heading_relative_to_the_camera() {
        // Camera looking north (-Z), right is +X; the creature is north of it.
        let (to_cam, right) = (Vec3::Z, Vec3::X);
        let v = |heading: Vec3| pick_view(heading, to_cam, right, View::Front);
        assert_eq!(v(Vec3::Z), View::Front);
        assert_eq!(v(-Vec3::Z), View::Back);
        assert_eq!(v(Vec3::X), View::Right);
        assert_eq!(v(-Vec3::X), View::Left);
        // Near a diagonal, the current view holds.
        let diagonal = Vec3::new(1.0, 0.0, 1.05).normalize();
        assert_eq!(pick_view(diagonal, to_cam, right, View::Right), View::Right);
        assert_eq!(pick_view(diagonal, to_cam, right, View::Front), View::Front);
    }

    #[test]
    fn attack_frames_land_on_the_cores_blow() {
        let sheet = &sheets::UNDEAD;
        let mut enemy = Enemy::of_kind(0, zrpg_core::GridPos::new(1, 1), EnemyKind::Undead);
        let wind_up = enemy.stats().wind_up;
        let mut s = EnemySprite {
            id: 0,
            sheet: Some(sheet),
            from: Vec3::ZERO,
            to: Vec3::ZERO,
            move_t: 1.0,
            move_secs: STEP_ANIM_SECS,
            shoved: false,
            heading: Vec3::Z,
            view: View::Front,
            cycle_t: 0.0,
            attack: Some(Attack {
                clip: 2,
                since_strike: None,
            }),
            attacks_made: 1,
            lead_in: 0.0,
            wind: 0.0,
            impact: None,
            flash: 0.0,
            lunge: 0.0,
            dying: None,
            steps: 0,
            stance: Stance::of(&Outline::of_sheet(sheet), false, &Headroom::CLASSIC),
            outline: Outline::of_sheet(sheet),
            headroom: Headroom::CLASSIC,
            material: Handle::default(),
        };
        let hit = sheet.attacks[2].hit.unwrap();
        // Throughout the wind-up, only lead-in frames show, in order.
        let mut last = 0;
        for k in 0..=10 {
            enemy.state = EnemyState::WindUp {
                left: wind_up * (1.0 - k as f32 / 10.0).max(0.001),
            };
            let (frame, row) = s.cell(sheet, Some(&enemy));
            assert!(frame < hit && frame >= last, "frame {frame} at {k}/10");
            assert_eq!(row, 3, "front view, third attack");
            last = frame;
        }
        // Staggered (or killed) in the core by a blow not yet seen to land:
        // it holds its wind-up where it was.
        s.lead_in = 0.5;
        let held = (0.5 * hit as f32) as usize;
        enemy.state = EnemyState::Recover { left: 0.7 };
        assert_eq!(s.cell(sheet, Some(&enemy)).0, held);
        assert_eq!(s.cell(sheet, None).0, held);
        // The blow shows the kit's hit frame, then the follow-through.
        s.attack.as_mut().unwrap().since_strike = Some(0.0);
        assert_eq!(s.cell(sheet, Some(&enemy)).0, hit);
        s.attack.as_mut().unwrap().since_strike = Some(10.0);
        assert_eq!(s.cell(sheet, Some(&enemy)).0, FRAMES - 1);
    }

    #[test]
    fn sheet_cells_are_exact() {
        let t = cell_transform(5, 15);
        let (lo, hi) = (
            t.transform_point2(Vec2::ZERO),
            t.transform_point2(Vec2::ONE),
        );
        assert!((lo - Vec2::new(5.0 / 6.0, 15.0 / 16.0)).length() < 1e-6);
        assert!((hi - Vec2::ONE).length() < 1e-6);
    }

    /// The outline of `kind`, from its sheet or (the zombie) its still.
    fn outline(kind: EnemyKind) -> Outline {
        match sheets::sheet(kind) {
            Some(s) => Outline::of_sheet(s),
            None => Outline::of_still(&textures::embedded(ZOMBIE_PNG), SPRITE_HEIGHT),
        }
    }

    fn hovers(kind: EnemyKind) -> bool {
        sheets::sheet(kind).is_some_and(Sheet::hovers)
    }

    /// Every place there is: the classic dungeon, the six stages, the
    /// ruins, the sanctum and each patchwork dream.
    fn places() -> Vec<(String, Floor)> {
        let dungeon = |stage| Floor {
            place: Place::Dungeon,
            stage,
            ..zrpg_core::ruins::floor()
        };
        let mut out = vec![("classic".to_owned(), dungeon(None))];
        for theme in Theme::ALL {
            let stage = zrpg_core::Stage {
                theme,
                number: 1,
                first_floor: true,
            };
            out.push((format!("{theme:?}"), dungeon(Some(stage))));
        }
        out.push(("ruins".to_owned(), zrpg_core::ruins::floor()));
        for id in 0..zrpg_core::dream::count() {
            out.push((format!("dream {id}"), zrpg_core::dream::floor(id as u8)));
        }
        out
    }

    /// Where each band's top can be, at `scale`, however the outline's own
    /// motion stretches and tilts it: (how far from the middle, how high).
    fn reaches(o: &Outline, scale: f32, stretch: Vec2) -> Vec<Vec2> {
        let mut out = Vec::new();
        for (i, &top) in o.tops.iter().enumerate().filter(|(_, t)| **t > 0.0) {
            for x in [i as f32, i as f32 + 1.0] {
                let p = Vec2::new(x * o.band, top) * stretch * scale;
                for k in -16..=16 {
                    let q = Vec2::from_angle(o.roll * k as f32 / 16.0).rotate(p);
                    out.push(Vec2::new(q.x.abs(), q.y));
                }
            }
        }
        out
    }

    #[test]
    fn every_kind_stays_under_what_is_overhead_everywhere() {
        for (name, floor) in places() {
            let headroom = Headroom::of(&floor);
            for kind in EnemyKind::ALL {
                let o = outline(kind);
                let st = Stance::of(&o, hovers(kind), &headroom);
                let what = format!("{kind:?} in {name}: {st:?}");
                assert!(st.scale > 0.0 && st.scale <= 1.0, "{what}");
                // Its tallest frame, at full wind-up (the zombie reared up
                // and tilted), at the top of its bob: under the place's
                // clearance, and so under the ceiling and every rib by the
                // margin.
                let bob = 2.0 * st.hover;
                for q in reaches(&o, st.scale, o.stretch) {
                    let top = q.y + bob;
                    assert!(top <= headroom.at(q.x) + 1e-5, "{what}: {q}");
                    if floor.place == Place::Dungeon {
                        assert!(top <= WALL_HEIGHT - HEAD_MARGIN + 1e-5, "{what}: {q}");
                    }
                    let Some(stage) = floor.stage else {
                        continue;
                    };
                    for seed in 0..48 {
                        if q.x <= depth::LANE_HALF {
                            let rib = depth::lowest_rib(stage.theme, seed, q.x);
                            assert!(top <= rib - HEAD_MARGIN + 1e-4, "{what}: {q} under {rib}");
                        }
                    }
                }
                // And it is as large as that allows: its kit's own size, or
                // within a hundredth of touching.
                if st.scale < 1.0 {
                    let least = if hovers(kind) { 2.0 * HOVER_LEAST } else { 0.0 };
                    assert!(o.room(st.scale * 1.01, &headroom) < least, "{what}");
                }
                // A hover always bobs, and never more than where there is
                // room.
                if hovers(kind) {
                    assert!((HOVER_LEAST..=HOVER_HEIGHT).contains(&st.hover), "{what}");
                } else {
                    assert_eq!(st.hover, 0.0, "{what}");
                }
            }
        }
    }

    #[test]
    fn creatures_keep_their_size_where_there_is_room() {
        for (name, floor) in places() {
            let headroom = Headroom::of(&floor);
            for kind in EnemyKind::ALL {
                let st = Stance::of(&outline(kind), hovers(kind), &headroom);
                let what = format!("{kind:?} in {name}: {st:?}");
                println!("{what}");
                match (floor.place, floor.stage) {
                    // Open overhead: as the kit made it, bobbing freely.
                    (Place::Ruins | Place::Dream(_), _) => {
                        assert_eq!(st.scale, 1.0, "{what}");
                        assert!(!hovers(kind) || st.hover == HOVER_HEIGHT, "{what}");
                    }
                    // Under a bare ceiling: no smaller than this (the demon
                    // knight, whose raised blade is the tallest thing any
                    // kind draws).
                    (Place::Dungeon, None) => assert!(st.scale >= 0.79, "{what}"),
                    // Under the ribs, which cross the lane close under the
                    // ceiling: within three or four hundredths of that.
                    (Place::Dungeon, Some(_)) => {
                        let bare = Stance::of(&outline(kind), hovers(kind), &Headroom::CLASSIC);
                        assert!(st.scale >= bare.scale - 0.035, "{what}");
                        let least = match kind {
                            EnemyKind::DemonKnight => 0.77,
                            // Tall as the place even under a bare ceiling:
                            // the royal mummy's crown, the wraith's reach.
                            EnemyKind::RoyalMummy | EnemyKind::Wraith => 0.88,
                            _ => 0.9,
                        };
                        assert!(st.scale >= least, "{what}");
                    }
                }
                // One cell off (the eye is a quarter of a cell behind its
                // cell's middle), standing, it fills well over half the
                // view's height.
                let standing = sheets::sheet(kind).map_or(SPRITE_HEIGHT, |s| s.height) * st.scale;
                let view = 2.0 * 1.25 * (crate::view::FOV_DEGREES.to_radians() * 0.5).tan();
                println!("{what}: stands {:.3} of the view", standing / view);
                assert!(standing / view > 0.58, "{what}: {}", standing / view);
            }
        }
    }

    #[test]
    fn the_stages_headroom_is_under_every_rib() {
        // What `Headroom::stage` takes the ribs to leave, against the ribs
        // as `depth.rs` shapes them: every form, every weight, many seeds.
        for theme in Theme::ALL {
            let headroom = Headroom::stage(theme);
            let (mut over_middle, mut over_edge) = (f32::MAX, f32::MAX);
            for seed in 0..256 {
                for k in 0..=60 {
                    let off = depth::LANE_HALF * k as f32 / 60.0;
                    let rib = depth::lowest_rib(theme, seed, off);
                    let taken = headroom.at(off) + HEAD_MARGIN;
                    assert!(
                        taken <= rib + 1e-4,
                        "{theme:?} {seed}: takes {taken} at {off}, where a rib hangs at {rib}"
                    );
                    if off <= depth::MIDDLE_HALF {
                        over_middle = over_middle.min(rib);
                    }
                }
                over_edge = over_edge.min(depth::lowest_rib(theme, seed, depth::LANE_HALF));
            }
            // And no room is left unused: within a hundredth of the lowest
            // rib, over the middle and at the edge.
            let spare = (
                over_middle - headroom.middle - HEAD_MARGIN,
                over_edge - headroom.edge - HEAD_MARGIN,
            );
            println!("{theme:?}: ribs {over_middle} over the middle, {over_edge} at the edge");
            assert!(spare.0 < 0.01 && spare.1 < 0.01, "{theme:?}: {spare:?}");
            // The ceiling is over all of it; the edge is never the higher;
            // and no stage has less room than the bays promise.
            assert!(headroom.middle <= Headroom::CLASSIC.middle);
            assert!(headroom.edge <= headroom.middle);
            assert_eq!(headroom.at(0.0), headroom.middle);
            assert_eq!(headroom.at(0.4), headroom.edge);
            assert!(headroom.middle >= depth::CLEAR_MIDDLE - HEAD_MARGIN);
            assert!(headroom.edge >= depth::CLEAR_LANE - HEAD_MARGIN);
        }
        assert_eq!(Headroom::CLASSIC.at(0.0), WALL_HEIGHT - HEAD_MARGIN);
    }

    #[test]
    fn every_kind_stands_clear_of_a_lantern_or_a_candle_ring_in_its_cell() {
        use crate::rig::{self, Kind};
        use zrpg_core::dungeon::GenParams;
        // A lantern hangs over the middle of its cell, where a creature
        // stands, and a creature's picture turns to face you: its paint as
        // near its middle as the cage's corners are could meet the cage.
        // A candle ring hangs there too, wider: its iron's outer edge, and
        // the drip pans on its corners, are as far from the middle as its
        // paint could reach under it; its band's underside is its foot.
        let lantern = (
            rig::at::LANTERN_WIDTH * 0.5 * std::f32::consts::SQRT_2,
            rig::at::LANTERN_BOTTOM,
            rig::at::LANTERN_LIGHT,
        );
        let ring = (
            rig::at::RING_WIDTH * 0.5 + rig::at::RING_CANDLE_WIDTH,
            rig::at::RING_BOTTOM,
            rig::at::RING_LIGHT,
        );
        let params = GenParams::default();
        let (mut lanterns, mut rings, mut themes) = (0, 0, Vec::new());
        for run in 0..24 {
            for depth in [3, 8, 13, 18, 23, 28] {
                let floor = Floor::for_depth(run, depth, &params);
                let theme = floor.stage.expect("a generated floor has a stage").theme;
                let rig = rig::plan(&floor, rig::floor_seed(run, depth), theme);
                let headroom = Headroom::of(&floor);
                for f in rig
                    .iter()
                    .filter(|f| matches!(f.kind, Kind::CeilingLantern | Kind::CandleRing))
                {
                    let (reach, foot, light) = if f.kind == Kind::CandleRing {
                        rings += 1;
                        ring
                    } else {
                        lanterns += 1;
                        if !themes.contains(&theme) {
                            themes.push(theme);
                        }
                        lantern
                    };
                    // It hangs over the cell's middle, all of it at or
                    // above its foot; its light is where it always was.
                    let middle = cell_center(f.cell);
                    assert_eq!(f.anchor().with_y(0.0), middle);
                    assert!(f.anchor().y > foot);
                    assert_eq!(f.light_at(), middle + Vec3::Y * light);
                    for kind in EnemyKind::ALL {
                        let o = outline(kind);
                        let st = Stance::of(&o, hovers(kind), &headroom);
                        let what = format!("{kind:?} under a {:?} of {theme:?}: {st:?}", f.kind);
                        // Standing, walking and at full wind-up (the zombie
                        // reared up and tilted), at the top of its bob: no
                        // paint within the cage's reach comes nearer its
                        // foot than the margin.
                        let bob = 2.0 * st.hover;
                        let under = |q: Vec2| q.x <= reach + 1e-4;
                        for q in reaches(&o, st.scale, o.stretch) {
                            let top = q.y + bob;
                            assert!(!under(q) || top <= foot - HEAD_MARGIN + 1e-5, "{what}: {q}");
                        }
                        // Nor as it dies, drifting up and stretching.
                        for k in 0..=10 {
                            let ease = k as f32 / 10.0;
                            let (rise, stretch) = st.drift(&o, &headroom, ease, bob);
                            let thin = 1.0 - 0.5 * DISSOLVE_STRETCH * ease;
                            let still = Outline { roll: 0.0, ..o };
                            for q in reaches(&still, st.scale, Vec2::new(thin, stretch)) {
                                let top = q.y + bob + rise;
                                assert!(!under(q) || top <= foot - HEAD_MARGIN + 1e-4, "{what}");
                            }
                        }
                    }
                }
            }
        }
        // The catacombs and the fallen keep hang lanterns; the crypt hangs
        // its rings of candles.
        assert!(
            lanterns > 20 && themes.len() >= 2,
            "{lanterns} in {themes:?}"
        );
        assert!(rings > 10, "only {rings} candle rings");
    }

    #[test]
    fn every_kind_walks_clear_of_what_hangs() {
        use crate::{props, rig};
        use zrpg_core::dungeon::GenParams;
        use zrpg_core::{Facing, GridPos};
        // A stage's props hang from the ceiling by its walls and between a
        // room's lanes (`props::SIDE_HANG_MOST`). A creature stands at a
        // cell's middle and walks the line to the middle of the next: its
        // body and head are within the lane's half width of that line,
        // which is what the ribs keep clear for it and what it is fitted
        // under. Its picture turns to face you, so its paint that near its
        // middle could meet a hanging piece wherever the piece comes that
        // near. None does: standing, on its way, at the top of its bob and
        // as it dies. (What it holds out past the lane's edge, an arm or a
        // blade, may pass behind or before a hanging piece, as it passes a
        // rib's haunch or a beam's pendant: `depth.rs`.)
        let params = GenParams::default();
        let mid = |p: GridPos| Vec2::new(p.x as f32 + 0.5, p.y as f32 + 0.5);
        let way = |d: Facing| {
            let (dx, dy) = d.delta();
            Vec2::new(dx as f32, dy as f32)
        };
        let to_segment = |p: Vec2, a: Vec2, b: Vec2| {
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (a + ab * t).distance(p)
        };
        let lane = depth::LANE_HALF;
        let (mut hanging, mut themes, mut nearest) = (0, Vec::new(), f32::MAX);
        for run in 0..48 {
            for number in [3, 8, 13, 18, 23, 28] {
                let floor = Floor::for_depth(run, number, &params);
                let theme = floor.stage.expect("a generated floor has a stage").theme;
                let plan = props::plan_floor(&floor, rig::floor_seed(run, number))
                    .expect("a stage floor's props");
                let headroom = Headroom::of(&floor);
                // Where each kind's paint can be within the lane's half
                // width of its middle (how far out, how high): at the top of
                // its bob, winding up, and drifting up as it dies.
                let paint: Vec<(EnemyKind, Vec<Vec2>)> = EnemyKind::ALL
                    .into_iter()
                    .map(|kind| {
                        let o = outline(kind);
                        let st = Stance::of(&o, hovers(kind), &headroom);
                        let bob = 2.0 * st.hover;
                        let mut tops: Vec<Vec2> = reaches(&o, st.scale, o.stretch)
                            .into_iter()
                            .map(|q| q + Vec2::Y * bob)
                            .collect();
                        for k in 0..=10 {
                            let ease = k as f32 / 10.0;
                            let (rise, stretch) = st.drift(&o, &headroom, ease, bob);
                            let thin = 1.0 - 0.5 * DISSOLVE_STRETCH * ease;
                            let still = Outline { roll: 0.0, ..o };
                            let drawn = reaches(&still, st.scale, Vec2::new(thin, stretch));
                            tops.extend(drawn.into_iter().map(|q| q + Vec2::Y * (bob + rise)));
                        }
                        tops.retain(|q| q.x <= lane);
                        (kind, tops)
                    })
                    .collect();
                for p in plan.pieces.iter().filter(|p| p.hangs()) {
                    hanging += 1;
                    if !themes.contains(&theme) {
                        themes.push(theme);
                    }
                    let (at, width, bottom) = (p.at(), p.size.x, WALL_HEIGHT - p.size.y);
                    // Its card at every yaw it may take.
                    let swing = p.swing().min(PI);
                    let steps = (swing / 5f32.to_radians()).ceil() as i32;
                    let cards: Vec<(Vec2, Vec2)> = (-steps..=steps)
                        .map(|k| {
                            let yaw =
                                p.order.home + (k as f32 * 5f32.to_radians()).clamp(-swing, swing);
                            let half = Vec2::new(yaw.cos(), -yaw.sin()) * width * 0.5;
                            (at - half, at + half)
                        })
                        .collect();
                    let home = GridPos::new(at.x.floor() as i32, at.y.floor() as i32);
                    for dy in -2..=2 {
                        for dx in -2..=2 {
                            let cell = GridPos::new(home.x + dx, home.y + dy);
                            if !floor.map.is_walkable(cell) {
                                continue;
                            }
                            // Standing in it, and every twentieth of the
                            // way to the middle of each cell it steps to.
                            let mut spots = vec![mid(cell)];
                            for d in Facing::ALL
                                .into_iter()
                                .filter(|&d| floor.map.can_step(cell, d))
                            {
                                spots
                                    .extend((1..=10).map(|k| mid(cell) + way(d) * 0.05 * k as f32));
                            }
                            for spot in spots {
                                for &(a, b) in &cards {
                                    let lo = to_segment(spot, a, b);
                                    nearest = nearest.min(lo);
                                    if lo > lane {
                                        continue;
                                    }
                                    let hi = spot.distance(a).max(spot.distance(b));
                                    let under = |q: &&Vec2| (lo - 1e-5..=hi + 1e-5).contains(&q.x);
                                    for (kind, tops) in &paint {
                                        for q in tops.iter().filter(under) {
                                            assert!(
                                                q.y <= bottom - HEAD_MARGIN + 1e-4,
                                                "{kind:?} at {spot} (run {run}, floor {number}): \
                                                 paint at {q} from its middle, {lo}..{hi} from {} \
                                                 hung to {bottom} at {at}",
                                                p.order.name
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        println!(
            "{hanging} hanging pieces in {themes:?}; the nearest a creature's middle comes to one: \
             {nearest:.3}"
        );
        // Every stage but the crypt, which hangs nothing (`props.rs`), still
        // hangs its dark shapes, so this never passes by hanging nothing.
        let hangs = |t: Theme| t != Theme::Crypt;
        assert!(
            Theme::ALL
                .into_iter()
                .all(|t| themes.contains(&t) == hangs(t))
                && hanging >= 200,
            "{hanging} in {themes:?}"
        );
    }

    /// Shoulder height: what hangs over a creature is above this.
    const OVER: f32 = 0.75;

    /// The triangles of a hand-built floor.
    fn triangles(meshes: &[crate::kit_level::MeshData]) -> Vec<[Vec3; 3]> {
        meshes
            .iter()
            .flat_map(|m| {
                m.indices
                    .chunks_exact(3)
                    .map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from_array(m.positions[i as usize])))
            })
            .collect()
    }

    /// The lowest anything of `tris` hangs over where creatures walk on
    /// `floor`, above the ground there: straight up from all over each
    /// walkable cell's lane (its middle, and its ways on to the walkable
    /// cells beside it), from `OVER` up (what is lower stands beside the
    /// lane: a pool's parapet, a step).
    fn lowest_overhead(
        tris: &[[Vec3; 3]],
        floor: &Floor,
        ground: impl Fn(zrpg_core::GridPos) -> f32,
        lane: f32,
    ) -> (f32, Vec3) {
        // The triangles over each cell.
        let mut over: HashMap<(i32, i32), Vec<usize>> = HashMap::default();
        for (i, t) in tris.iter().enumerate() {
            let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
                for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
                    over.entry((x, z)).or_default().push(i);
                }
            }
        }
        let mut lowest = (f32::MAX, Vec3::ZERO);
        for p in floor.map.positions().filter(|&p| floor.map.is_walkable(p)) {
            let Some(here) = over.get(&(p.x, p.y)) else {
                continue;
            };
            let (centre, floor_y) = (cell_center(p), ground(p));
            let mut spots = Vec::new();
            for a in -3..=3 {
                for b in -3..=3 {
                    spots.push(Vec2::new(a as f32, b as f32) * lane / 3.0);
                }
            }
            for dir in zrpg_core::Facing::ALL {
                if !floor.map.can_step(p, dir) {
                    continue;
                }
                let (along, across) = (
                    crate::level::grid_dir(dir),
                    crate::level::grid_dir(dir.right()),
                );
                for a in 1..=4 {
                    for b in -3..=3 {
                        let at = along * (lane + (0.499 - lane) * a as f32 / 4.0)
                            + across * lane * b as f32 / 3.0;
                        spots.push(Vec2::new(at.x, at.z));
                    }
                }
            }
            for spot in spots {
                let (x, z) = (centre.x + spot.x, centre.z + spot.y);
                for &i in here {
                    let [a, b, c] = tris[i];
                    // Where the upright line through the spot meets the
                    // triangle's plane, if inside it.
                    let det = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
                    if det.abs() < 1e-9 {
                        continue;
                    }
                    let u = ((b.z - c.z) * (x - c.x) + (c.x - b.x) * (z - c.z)) / det;
                    let v = ((c.z - a.z) * (x - c.x) + (a.x - c.x) * (z - c.z)) / det;
                    if u < 0.0 || v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let y = u * a.y + v * b.y + (1.0 - u - v) * c.y - floor_y;
                    if y > OVER && y < lowest.0 {
                        lowest = (y, Vec3::new(x, y + floor_y, z));
                    }
                }
            }
        }
        lowest
    }

    #[test]
    fn the_open_places_have_the_room_they_claim() {
        use crate::kit_level::{Library, parse};
        // What hangs lowest over the middle of the lanes of a floor, and
        // over the whole of them.
        let over = |name: &str, tris: &[[Vec3; 3]], floor: &Floor, ruins: bool| {
            let ground = |p| if ruins { crate::ruins::surface(p) } else { 0.0 };
            let (middle, at) = lowest_overhead(tris, floor, ground, depth::MIDDLE_HALF);
            let (edge, _) = lowest_overhead(tris, floor, ground, depth::LANE_HALF);
            println!("{name}: {middle} over the middle (at {at}), {edge} over the lane");
            (middle, edge)
        };
        // The ruins: open sky, a roofed corridor, arches over doorways.
        let (ruins, _) = parse(include_bytes!("../assets/ruins/level.bin"), 1, |_, _| 0);
        let floor = zrpg_core::ruins::floor();
        let (middle, edge) = over("the ruins", &triangles(&ruins), &floor, true);
        assert!(Headroom::RUINS.middle + HEAD_MARGIN <= middle + 1e-4);
        assert!(Headroom::RUINS.edge + HEAD_MARGIN <= edge + 1e-4);
        // The dreams: the sanctum, and every patchwork.
        let sanctum = include_bytes!("../assets/dream/mindglass-sanctum/level.bin");
        let (sanctum, _) = parse(sanctum, 1, |_, _| 0);
        let floor = zrpg_core::dream::sanctum();
        let mut lowest = over("the sanctum", &triangles(&sanctum), &floor, false);
        let library = Library::parse(crate::dream_pool::MODULES);
        for (i, bytes) in crate::dream_pool::FLOORS.iter().enumerate() {
            let (meshes, _) = library.place(bytes, crate::dream_pool::THEMES.len());
            let floor = zrpg_core::dream::floor(i as u8 + 1);
            let (middle, edge) = over(
                &format!("dream {}", i + 1),
                &triangles(&meshes),
                &floor,
                false,
            );
            lowest = (lowest.0.min(middle), lowest.1.min(edge));
        }
        let (middle, edge) = (lowest.0 + 1e-4, lowest.1 + 1e-4);
        assert!(Headroom::DREAM.middle + HEAD_MARGIN <= middle, "{lowest:?}");
        assert!(Headroom::DREAM.edge + HEAD_MARGIN <= edge, "{lowest:?}");
    }

    #[test]
    fn a_dying_body_drifts_no_higher_than_there_is_room() {
        for (name, floor) in places() {
            let headroom = Headroom::of(&floor);
            for kind in EnemyKind::ALL {
                let o = outline(kind);
                let st = Stance::of(&o, hovers(kind), &headroom);
                for bob in [0.0, st.hover, 2.0 * st.hover] {
                    let mut last = 0.0;
                    for k in 0..=20 {
                        let ease = k as f32 / 20.0;
                        let (rise, stretch) = st.drift(&o, &headroom, ease, bob);
                        // It always goes up, a little at least.
                        assert!(rise >= last && stretch > 0.8, "{kind:?} in {name}");
                        assert!(k == 0 || rise > 0.0, "{kind:?} in {name}");
                        last = rise;
                        // Upright and thinning as it goes, drawn `stretch`
                        // taller: still under what is overhead.
                        let thin = 1.0 - 0.5 * DISSOLVE_STRETCH * ease;
                        let still = Outline { roll: 0.0, ..o };
                        for q in reaches(&still, st.scale, Vec2::new(thin, stretch)) {
                            assert!(
                                q.y + bob + rise <= headroom.at(q.x) + 1e-4,
                                "{kind:?} in {name}: {q} + {bob} + {rise} at {ease}"
                            );
                        }
                    }
                }
            }
        }
        // With room to spare it drifts as it always did.
        let o = outline(EnemyKind::Undead);
        let open = Headroom::under(3.0);
        let st = Stance::of(&o, false, &open);
        assert_eq!(
            st.drift(&o, &open, 1.0, 0.0),
            (DISSOLVE_RISE, 1.0 + DISSOLVE_STRETCH)
        );
        // With none (under a stage's ribs) it still leaves the floor, and
        // draws in under them.
        let ribbed = Headroom::stage(Theme::Catacombs);
        let st = Stance::of(&o, false, &ribbed);
        let (rise, stretch) = st.drift(&o, &ribbed, 1.0, 0.0);
        assert!(rise > 0.1 && stretch < 1.0, "{rise} {stretch}");
        // In the ruins and the dreams, under even their lowest doorway, the
        // kinds that live there rise the whole way.
        for (kind, headroom) in [
            (EnemyKind::Undead, Headroom::RUINS),
            (EnemyKind::Wraith, Headroom::DREAM),
        ] {
            let o = outline(kind);
            let st = Stance::of(&o, hovers(kind), &headroom);
            let (rise, _) = st.drift(&o, &headroom, 1.0, 2.0 * st.hover);
            assert_eq!(rise, DISSOLVE_RISE, "{kind:?}");
        }
    }

    /// A sheet's pixels: its width, and whether each is paint (what the
    /// game's alpha mask keeps).
    fn paint(sheet: &Sheet) -> (usize, Vec<bool>) {
        let image = textures::embedded(sheet.png);
        let (w, h) = (image.width() as usize, image.height() as usize);
        assert_eq!((w, h), (FRAMES * 256, ROWS * 160));
        let data = image.data.expect("decoded");
        assert_eq!(data.len(), w * h * 4, "RGBA8");
        (w, data.chunks_exact(4).map(|p| p[3] >= 128).collect())
    }

    #[test]
    fn the_sheets_measure_as_generated() {
        // `tools/make_creatures.py` measured each sheet; measure them again
        // here, from the pictures the game draws.
        for kind in EnemyKind::ALL {
            let Some(sheet) = sheets::sheet(kind) else {
                continue;
            };
            let (w, paint) = paint(sheet);
            let (cw, ch) = (CELL_PX.x as usize, CELL_PX.y as usize);
            let mut gaps = [0usize; 16];
            let mut tops = [0usize; BANDS];
            let mut body = 0;
            for row in 0..ROWS {
                for frame in 0..FRAMES {
                    let at = |x: usize, y: usize| paint[(row * ch + y) * w + frame * cw + x];
                    let rows: Vec<usize> = (0..ch).filter(|&y| (0..cw).any(|x| at(x, y))).collect();
                    let (first, last) = (rows[0], rows[rows.len() - 1]);
                    if row % ACTIONS == 0 {
                        gaps[ch - 1 - last] += 1;
                    }
                    if (row, frame) == (0, 0) {
                        body = last + 1 - first;
                    }
                    for x in 0..cw {
                        let Some(y) = (0..ch).find(|&y| at(x, y)) else {
                            continue;
                        };
                        // How far the column is from the pivot's, in bands.
                        let out = if x < cw / 2 {
                            cw / 2 - 1 - x
                        } else {
                            x - cw / 2
                        };
                        let band = out / BAND_PX as usize;
                        tops[band] = tops[band].max(ch - y);
                    }
                }
            }
            // The gap most locomotion frames leave under the feet; of two
            // as common, the smaller.
            let feet = (0..16).rev().max_by_key(|&g| gaps[g]).unwrap();
            assert_eq!(sheet.feet_px, feet as f32, "{kind:?}: {gaps:?}");
            let tops = tops.map(|t| t.saturating_sub(feet) as u8);
            assert_eq!(sheet.tops_px, tops, "{kind:?}");
            assert_eq!(
                sheet.top_px,
                f32::from(*tops.iter().max().unwrap()),
                "{kind:?}"
            );
            // The standing body the kit measured is the one drawn.
            println!("{kind:?}: body {body} px for the kit's {}", sheet.body_px);
            // The audit's heights: at full size the tallest frame of every
            // kind stands between 0.95 and 1.25 (walls are 1.0).
            let top = sheet.top_px * sheet.unit();
            println!("{kind:?}: tallest {top:.3}, feet {} px up", sheet.feet_px);
            assert!((0.95..1.25).contains(&top), "{kind:?}: {top}");
        }
    }

    #[test]
    fn the_sheets_are_the_kits_own_pictures() {
        // Fitting changes how large a sheet is drawn, never the sheet: each
        // is still the file `tools/make_creatures.py` packs from its kit
        // (its length, and an FNV-1a hash of it).
        let packed = [
            (EnemyKind::Undead, 492902, 0x3ec93c0475089591u64),
            (EnemyKind::SkeletonWarrior, 404919, 0x79f2c5f059cad666),
            (EnemyKind::Mummy, 604577, 0x373aaeee4b1b0cb2),
            (EnemyKind::RoyalMummy, 539532, 0x49c70e24a5572260),
            (EnemyKind::EmberSkeleton, 483877, 0x3142b7e5043cf001),
            (EnemyKind::Wraith, 1069258, 0xecf22a7ae79a5644),
            (EnemyKind::SkeletonKnight, 382856, 0x2270a08adb42d154),
            (EnemyKind::InnerDemon, 492140, 0xc58be2c89c457ddc),
            (EnemyKind::DemonKnight, 470384, 0xb92ece4d4cb501bd),
        ];
        for (kind, len, hash) in packed {
            let png = sheets::sheet(kind).expect("a sheet").png;
            let fnv = png.iter().fold(0xcbf29ce484222325u64, |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
            assert_eq!((png.len(), fnv), (len, hash), "{kind:?}");
        }
        let sheets = EnemyKind::ALL
            .into_iter()
            .filter(|&k| sheets::sheet(k).is_some());
        assert_eq!(sheets.count(), packed.len());
    }

    #[test]
    fn feet_stand_on_the_floor() {
        for kind in EnemyKind::ALL {
            let Some(sheet) = sheets::sheet(kind) else {
                continue;
            };
            // The card's origin is the soles: its bottom edge lies the
            // feet's gap below the floor, its top the rest of the cell
            // above.
            let card = sheet_card(sheet);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) =
                card.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("a card has positions");
            };
            let (lo, hi) = ps.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                (lo.min(p[1]), hi.max(p[1]))
            });
            let unit = sheet.unit();
            assert!((lo + sheet.feet_px * unit).abs() < 1e-5, "{kind:?}: {lo}");
            assert!(
                (hi - (CELL_PX.y - sheet.feet_px) * unit).abs() < 1e-5,
                "{kind:?}: {hi}"
            );
            // Standing (frame 0 of each view) and walking, the soles are
            // within a sheet pixel of the floor: under a hundredth of a
            // cell, a pixel of the view one cell off.
            let (w, paint) = paint(sheet);
            let (cw, ch) = (CELL_PX.x as usize, CELL_PX.y as usize);
            for view in 0..4 {
                for frame in 0..FRAMES {
                    let row = view * ACTIONS;
                    let last = (0..ch)
                        .rev()
                        .find(|&y| (0..cw).any(|x| paint[(row * ch + y) * w + frame * cw + x]))
                        .unwrap();
                    let off = (ch - 1 - last) as f32 - sheet.feet_px;
                    assert!(
                        off.abs() <= 1.0,
                        "{kind:?} view {view} frame {frame}: {off}"
                    );
                    assert!(off.abs() * unit < 0.01, "{kind:?}");
                }
            }
        }
        // The zombie's still is cut at its soles.
        let o = outline(EnemyKind::Zombie);
        assert!((o.top - SPRITE_HEIGHT).abs() < 1e-5);
    }

    #[test]
    fn a_tell_keeps_the_creatures_own_colours() {
        let at_rest = tells(0.0, None, 0.0, 0.0, 0.5);
        assert_eq!(at_rest.tint, Color::WHITE);
        assert_eq!(at_rest.glow.with_alpha(1.0), LinearRgba::BLACK);
        assert_eq!(at_rest.rim, 0.0);
        // Winding up: the body's own colours, leaning warm by a little
        // (the old tell took more than half the blue out of them), a glow
        // that follows its picture, and a rim that is always there and
        // throbs.
        let (low, high) = (
            tells(0.0, None, 0.0, 1.0, 0.0),
            tells(0.0, None, 0.0, 1.0, 1.0),
        );
        for t in [low, high] {
            let c = t.tint.to_srgba();
            assert!(c.red > 0.99 && c.green > 0.9 && c.blue > 0.8, "{c:?}");
            assert_eq!(t.own, 1.0);
            assert!(t.rim > 0.5 && t.glow.red > t.glow.blue);
        }
        assert!(high.rim > low.rim + 0.2 && high.rim == 1.0);
        // It comes on with the wind-up.
        assert!(tells(0.0, None, 0.0, 0.3, 1.0).rim < 0.31);
        // A wound flushes its picture; a stagger's flash keeps most of the
        // drawing; neither rims it.
        let hurt = tells(0.0, None, 1.0, 0.7, 0.5);
        assert_eq!((hurt.own, hurt.rim), (1.0, 0.0));
        let flash = tells(STAGGER_FLASH_SECS, None, 1.0, 0.7, 0.5);
        assert!(flash.own >= 0.5 && flash.rim == 0.0 && flash.glow.green > 1.0);
        // Dying, it pales under a flat veil, as it did.
        let dying = tells(0.0, Some(0.5), 0.0, 0.0, 0.5);
        assert_eq!((dying.own, dying.rim), (0.0, 0.0));
    }

    /// A resident as it is first drawn, as `id`.
    fn first_drawn(enemy: &Enemy, id: EnemyId) -> EnemySprite {
        let floor = zrpg_core::Game::new(1).floor;
        let ((sprite, ..), ..) = sprite_of(
            enemy,
            id,
            &Look::of(&floor),
            Headroom::of(&floor),
            Vec3::ZERO,
            (
                &mut EnemyAssets::default(),
                &mut Assets::default(),
                &mut Assets::default(),
                &mut Assets::default(),
            ),
        );
        sprite
    }

    #[test]
    fn a_creature_come_back_to_mid_wind_up_shows_it() {
        let mut enemy = Enemy::of_kind(3, zrpg_core::GridPos::new(1, 1), EnemyKind::Undead);
        assert!(first_drawn(&enemy, 3).attack.is_none());
        // Near the end of its wind-up: the last pose before the blow, of
        // the attack it was making.
        enemy.state = EnemyState::WindUp { left: 0.01 };
        let s = first_drawn(&enemy, 3);
        let attack = s.attack.expect("its tell is lost");
        assert!(attack.since_strike.is_none());
        assert_eq!(attack.clip, attack_clip(3, 0));
        let hit = sheets::UNDEAD.attacks[attack.clip].hit.unwrap();
        assert_eq!(s.cell(&sheets::UNDEAD, Some(&enemy)).0, hit - 1);
    }

    #[test]
    fn a_wraith_seen_through_the_arch_hovers_in_the_time_it_keeps_there() {
        let enemy = Enemy::of_kind(5, zrpg_core::GridPos::new(1, 1), EnemyKind::Wraith);
        let (here, beyond) = (first_drawn(&enemy, 5), first_drawn(&enemy, 5 | BEYOND_ID));
        assert_eq!(beyond.own_time(), here.own_time());
        // A frame's time is not lost in it.
        assert_ne!(
            10.0 + 1.0 / 60.0 + beyond.own_time(),
            10.0 + beyond.own_time()
        );
    }
}
