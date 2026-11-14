//! The weapon in hand, drawn over the view.
//!
//! A weapon is a sheet of whole-screen 320 x 240 overlays (an atlas, as
//! `tools/make_sword.py` and `tools/make_weapon_view.py` make them) and a
//! small table, [`Weapon`]: the sheet's layout, the frame it rests on, where
//! that frame sits at rest, and its attacks, each a timeline of
//! (frame, seconds) with the frame where the blow lands. Frames are drawn as
//! painted, never stretched, anchored to the canvas's bottom-right corner,
//! where the arm enters. On a canvas wider than a frame, a frame whose
//! painting runs off its left edge (a swing leaving the view) is anchored at
//! the canvas's left instead, so it leaves by the canvas's own edge; likewise
//! the top on a taller canvas.
//!
//! At rest the weapon is drawn lower and further right than painted, so the
//! blade, hand and hilt sit low at the right edge, off the vanishing point;
//! it is seen whole only in a swing. A swing lifts it into place in 40 ms and
//! it settles back over 150 ms after. It is lit by the place (the colour of
//! its light and the flicker of the torch in your hand) at a steady
//! strength, sways as you breathe and bobs as you walk. The psionic blade is
//! the same frames in violet light, drawn over the steel.

use bevy::prelude::*;
use zrpg_core::{Event, Place};

use crate::atmosphere::Look;
use crate::screen::{self, Canvas};
use crate::view::PlayerCamera;
use crate::{Frame, GameEvent, Run, textures};

/// One attack: the frames it plays and when the blow lands.
#[derive(Clone, Copy, Debug)]
pub struct Attack {
    pub name: &'static str,
    /// (frame, seconds), played in order.
    pub timeline: &'static [(usize, f32)],
    /// The frame that shows the blow landing.
    pub contact: usize,
}

impl Attack {
    /// Seconds from the first frame to the end of the last.
    pub fn duration(&self) -> f32 {
        self.timeline.iter().map(|f| f.1).sum()
    }

    /// The frame `t` seconds in, or `None` once it is over.
    pub fn frame_at(&self, t: f32) -> Option<usize> {
        let mut end = 0.0;
        self.timeline.iter().find_map(|&(frame, secs)| {
            end += secs;
            (t < end).then_some(frame)
        })
    }

    /// When the blow is first seen to land.
    pub fn contact_at(&self) -> Option<f32> {
        let mut start = 0.0;
        self.timeline.iter().find_map(|&(frame, secs)| {
            let at = start;
            start += secs;
            (frame == self.contact).then_some(at)
        })
    }
}

/// A weapon as the view draws it.
#[derive(Clone, Copy, Debug)]
pub struct Weapon {
    pub name: &'static str,
    /// The sheet: whole 320 x 240 overlays, row-major, drawn at the screen
    /// origin, transparent wherever nothing is painted.
    pub atlas: &'static [u8],
    /// The same sheet in the psionic blade's violet light, if the blade can
    /// take this weapon's shape.
    pub psionic: Option<&'static [u8]>,
    /// Frames across and down.
    pub sheet: (u32, u32),
    /// The frame shown when no attack plays.
    pub idle: usize,
    /// How far right and down of where it was painted the idle frame rests,
    /// in canvas pixels.
    pub rest: Vec2,
    pub attacks: &'static [Attack],
}

/// One broad swing, high right to low left, then back up: (frame, seconds).
///
/// The kit proposes 830 ms with contact at 240 ms. But a swing lands the
/// instant you press Attack (`zrpg_core`), and the next one is allowed
/// 500 ms later. So the wind-up is cut short, showing contact 110 ms in, and
/// the whole swing fits inside the cooldown; the kit's order of frames and
/// its fast-cut, slower-recovery rhythm are kept.
const SWING: [(usize, f32); 11] = [
    (1, 0.05),  // draw back
    (2, 0.04),  // windup
    (3, 0.02),  // release
    (4, 0.03),  // contact
    (5, 0.03),  // follow-through
    (6, 0.04),  // finish, offscreen
    (7, 0.05),  // lowered reset
    (8, 0.06),  // return low
    (9, 0.05),  // raise
    (10, 0.04), // settle
    (11, 0.04), // idle again
];

/// The sword: twelve overlays in a 4 x 3 sheet, from
/// `art/kits/first-person-sword-v02` (copied by `tools/make_sword.py`),
/// frame 0 held at rest; and the same sheet with the steel turned to violet
/// light for the psionic blade (made by `tools/make_spell_art.py`).
pub const SWORD: Weapon = Weapon {
    name: "sword",
    atlas: include_bytes!("../assets/sword.png"),
    psionic: Some(include_bytes!("../assets/sword_psionic.png")),
    sheet: (4, 3),
    idle: 0,
    rest: Vec2::new(38.0, 24.0),
    attacks: &[Attack {
        name: "swing",
        timeline: &SWING,
        contact: 4,
    }],
};

/// Every weapon the view can draw.
pub const WEAPONS: [Weapon; 1] = [SWORD];

/// Seconds to lift the weapon from rest into its painted place as a swing
/// starts, and to settle it back after.
const LIFT_SECS: f32 = 0.04;
const SETTLE_SECS: f32 = 0.15;
/// Seconds for the psionic blade to form in the hand, and to come apart.
const BLADE_FORMS_SECS: f32 = 0.25;
const BLADE_FADES_SECS: f32 = 0.45;
/// At rest the weapon sways a pixel or two as you breathe and bobs with
/// each step; (pixels across, pixels down) at most.
const SWAY_PX: (f32, f32) = (1.6, 1.4);
const BOB_PX: (f32, f32) = (2.5, 4.0);
const BOB_SECS: f32 = 0.32;
/// In sunlight the weapon is barely tinted.
const SUNLIT: Color = Color::srgb(1.0, 0.98, 0.93);
/// Elsewhere it takes the colour of the place's light (its torches', with a
/// share of its fill, so the sanctum's crystals and each dream room colour
/// it too) this far, at this brightness, flickering with the torch in your
/// hand: lit by the scene, and still the brightest thing near you.
const PLACE_TINT: f32 = 0.55;
const FILL_SHARE: f32 = 0.35;
const BRIGHTNESS: f32 = 0.95;
/// How opaque a painted pixel must be to count as touching a frame's edge.
const SOLID: u8 = 128;

pub struct WeaponViewPlugin;

impl Plugin for WeaponViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponView>()
            .add_systems(PostStartup, spawn)
            .add_systems(Update, (react, carry).chain().in_set(Frame::Present));
    }
}

/// What the hand is doing.
#[derive(Resource)]
pub struct WeaponView {
    /// Which of [`WEAPONS`] is in hand.
    weapon: usize,
    /// The attack playing, and seconds into it.
    attack: Option<(usize, f32)>,
    /// The attack played last.
    last: Option<usize>,
    /// How settled into the rest pose: 0 lifted into its painted place for
    /// a swing, 1 at rest.
    rest: f32,
    /// Seconds into the current step's bob, and steps taken (the bob
    /// alternates sides).
    step: Option<f32>,
    steps: u32,
    /// How far the psionic blade has replaced the steel (0..1).
    psionic: f32,
}

impl Default for WeaponView {
    fn default() -> Self {
        WeaponView {
            weapon: 0,
            attack: None,
            last: None,
            rest: 1.0,
            step: None,
            steps: 0,
            psionic: 0.0,
        }
    }
}

impl WeaponView {
    pub fn weapon(&self) -> &'static Weapon {
        &WEAPONS[self.weapon]
    }

    /// Whether an attack is playing.
    pub fn attacking(&self) -> bool {
        self.attack.is_some()
    }

    /// Take up the weapon at this index of [`WEAPONS`], at rest; the view
    /// changes its sheets to match.
    pub fn wield(&mut self, weapon: usize) {
        if weapon < WEAPONS.len() && weapon != self.weapon {
            self.weapon = weapon;
            self.attack = None;
            self.last = None;
            self.rest = 1.0;
        }
    }

    /// Start the next attack from its first frame (a new swing cuts the last
    /// one short). They take turns, so a weapon with several varies its blows.
    fn strike(&mut self) {
        let count = self.weapon().attacks.len().max(1);
        let next = self.last.map_or(0, |a| (a + 1) % count);
        self.attack = Some((next, 0.0));
        self.last = Some(next);
    }
}

/// Where a frame is anchored on a canvas larger than it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Anchor {
    /// Runs off the frame's left edge but not its right.
    left: bool,
    /// Runs off the frame's top edge but not its bottom.
    top: bool,
}

/// Which edges of each frame its painting touches, by frame.
fn anchors(image: &Image, sheet: (u32, u32)) -> Vec<Anchor> {
    let Some(data) = image.data.as_ref() else {
        return Vec::new();
    };
    let width = image.width() as usize;
    let (w, h) = (screen::WIDTH as usize, screen::HEIGHT as usize);
    let alpha = |x: usize, y: usize| data[(y * width + x) * 4 + 3];
    (0..sheet.0 * sheet.1)
        .map(|i| {
            let (x0, y0) = ((i % sheet.0) as usize * w, (i / sheet.0) as usize * h);
            let column = |x: usize| (0..h).any(|y| alpha(x0 + x, y0 + y) >= SOLID);
            let row = |y: usize| (0..w).any(|x| alpha(x0 + x, y0 + y) >= SOLID);
            Anchor {
                left: column(0) && !column(w - 1),
                top: row(0) && !row(h - 1),
            }
        })
        .collect()
}

/// Each weapon's sheets, ready to draw.
#[derive(Resource)]
struct Sheets {
    layouts: Vec<Handle<TextureAtlasLayout>>,
    steel: Vec<Handle<Image>>,
    psionic: Vec<Option<Handle<Image>>>,
    anchors: Vec<Vec<Anchor>>,
}

/// A frame of the weapon on screen: the steel, or the psionic blade over it.
#[derive(Component)]
struct Overlay {
    psionic: bool,
}

fn spawn(
    mut commands: Commands,
    cams: Query<Entity, With<PlayerCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let Ok(cam) = cams.single() else {
        return;
    };
    let mut sheets = Sheets {
        layouts: Vec::new(),
        steel: Vec::new(),
        psionic: Vec::new(),
        anchors: Vec::new(),
    };
    for weapon in &WEAPONS {
        let (cols, rows) = weapon.sheet;
        sheets
            .layouts
            .push(layouts.add(TextureAtlasLayout::from_grid(
                UVec2::new(screen::WIDTH, screen::HEIGHT),
                cols,
                rows,
                None,
                None,
            )));
        let steel = textures::embedded(weapon.atlas);
        sheets.anchors.push(anchors(&steel, weapon.sheet));
        sheets.steel.push(images.add(steel));
        sheets.psionic.push(
            weapon
                .psionic
                .map(|png| images.add(textures::embedded(png))),
        );
    }
    let weapon = WEAPONS[0];
    let frame = |image: Handle<Image>| {
        ImageNode::from_atlas_image(
            image,
            TextureAtlas {
                layout: sheets.layouts[0].clone(),
                index: weapon.idle,
            },
        )
    };
    let placed = Node {
        position_type: PositionType::Absolute,
        width: px(screen::WIDTH),
        height: px(screen::HEIGHT),
        ..default()
    };
    let glow = sheets.psionic[0]
        .clone()
        .unwrap_or_else(|| sheets.steel[0].clone());
    commands
        .spawn((
            UiTargetCamera(cam),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
        ))
        .with_children(|root| {
            // Beneath every other piece of the HUD, with the psionic blade
            // and then the vignette just above it.
            root.spawn((
                Overlay { psionic: false },
                frame(sheets.steel[0].clone()),
                placed.clone(),
                GlobalZIndex(-3),
            ));
            root.spawn((
                Overlay { psionic: true },
                frame(glow).with_color(Color::NONE),
                placed,
                GlobalZIndex(-2),
            ));
        });
    commands.insert_resource(sheets);
}

/// Swings start an attack; steps bob the weapon.
fn react(mut events: MessageReader<GameEvent>, mut view: ResMut<WeaponView>) {
    for GameEvent(event) in events.read() {
        match event {
            Event::Swung { .. } => view.strike(),
            Event::Moved { .. } => {
                view.step = Some(0.0);
                view.steps += 1;
            }
            _ => {}
        }
    }
}

/// Smoothstep: eases in and out.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The colour the weapon is drawn in, at `t` seconds: the place's light at
/// a steady strength, flickering with the torch in your hand; `fill` is the
/// light that fills the place where you stand.
fn place_light(look: &Look, sunlit: bool, fill: Color, t: f32) -> Color {
    if sunlit {
        return SUNLIT;
    }
    // A colour at luminance 1: its hue and saturation, no brightness.
    let unit = |c: Color| {
        let c = c.to_linear();
        let y = c.luminance().max(1e-4);
        LinearRgba::rgb(c.red / y, c.green / y, c.blue / y)
    };
    let light = unit(look.torch).mix(&unit(fill), FILL_SHARE);
    let tint = LinearRgba::WHITE.mix(&light, PLACE_TINT);
    let k = BRIGHTNESS * crate::lighting::hand_torch_flicker(t);
    Color::LinearRgba(LinearRgba::rgb(tint.red * k, tint.green * k, tint.blue * k))
}

/// Play the attack, settle into the rest pose, sway and bob, light the
/// weapon by the place and form or fade the psionic blade.
#[allow(clippy::too_many_arguments)]
fn carry(
    time: Res<Time>,
    run: Res<Run>,
    canvas: Res<Canvas>,
    hold: crate::Hold,
    map: Res<crate::automap::MapMode>,
    sheets: Option<Res<Sheets>>,
    mut view: ResMut<WeaponView>,
    cams: Query<&AmbientLight, With<PlayerCamera>>,
    mut overlays: Query<(&Overlay, &mut ImageNode, &mut Node, &mut Visibility)>,
) {
    let Some(sheets) = sheets else {
        return;
    };
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    let weapon = view.weapon();
    // The attack runs its course; then the weapon settles back to rest.
    view.attack = view.attack.and_then(|(a, s)| {
        let s = s + dt;
        weapon.attacks[a].frame_at(s).map(|_| (a, s))
    });
    view.rest = if view.attack.is_some() {
        (view.rest - dt / LIFT_SECS).max(0.0)
    } else {
        (view.rest + dt / SETTLE_SECS).min(1.0)
    };
    view.step = view.step.map(|s| s + dt).filter(|&s| s < BOB_SECS);
    let frame = view
        .attack
        .and_then(|(a, s)| weapon.attacks[a].frame_at(s))
        .unwrap_or(weapon.idle);

    // Where the frame goes: its corner at the canvas's bottom right (or left,
    // or top; see `Anchor`), then the rest pose, eased, with the breath and
    // the step on top. The swing's own frames carry its motion.
    let anchor = sheets.anchors[view.weapon]
        .get(frame)
        .copied()
        .unwrap_or_default();
    let (cw, ch) = (canvas.width as f32, canvas.height as f32);
    let (fw, fh) = (screen::WIDTH as f32, screen::HEIGHT as f32);
    let mut at = Vec2::new(
        if anchor.left { 0.0 } else { cw - fw },
        if anchor.top { 0.0 } else { ch - fh },
    );
    let settled = ease(view.rest);
    at += weapon.rest * settled;
    let mut sway = Vec2::new(
        SWAY_PX.0 * (t * 1.1).sin(),
        SWAY_PX.1 * (0.5 + 0.5 * (t * 2.2).sin()),
    );
    if let Some(s) = view.step {
        let k = (s / BOB_SECS * std::f32::consts::PI).sin();
        let side = if view.steps.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        sway += Vec2::new(BOB_PX.0 * k * side, BOB_PX.1 * k);
    }
    at += sway * settled;
    let (left, top) = (px(at.x.round()), px(at.y.round()));

    // The psionic blade forms quickly and comes apart a little slower,
    // shimmering while it lasts.
    view.psionic = if run.player.blade > 0 {
        (view.psionic + dt / BLADE_FORMS_SECS).min(1.0)
    } else {
        (view.psionic - dt / BLADE_FADES_SECS).max(0.0)
    };
    // A weapon the blade can't take the shape of shows no blade.
    let glow_sheet = sheets.psionic[view.weapon].as_ref();
    let glow = if glow_sheet.is_some() {
        view.psionic
    } else {
        0.0
    };
    let shimmer = 0.85 + 0.15 * (t * 9.0).sin();
    let steel_sheet = &sheets.steel[view.weapon];
    let layout = &sheets.layouts[view.weapon];
    let look = Look::of(&run.floor);
    let fill = cams
        .single()
        .map_or(look.ambient_color, |ambient| ambient.color);
    let light = place_light(&look, run.floor.place == Place::Ruins, fill, t);

    // Put the weapon down while a screen covers the view or the map fills
    // it, and when you fall.
    let busy = hold.covers_the_view() || *map == crate::automap::MapMode::Full;
    let shown = if run.player.is_alive() && !busy {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (overlay, mut image, mut node, mut visibility) in &mut overlays {
        let color = if overlay.psionic {
            Color::srgba(1.0, 1.0, 1.0, glow * shimmer)
        } else {
            light.with_alpha(1.0 - glow)
        };
        if image.color != color {
            image.color = color;
        }
        // The sheets of the weapon in hand.
        let sheet = if overlay.psionic {
            glow_sheet.unwrap_or(steel_sheet)
        } else {
            steel_sheet
        };
        if image.image != *sheet {
            image.image = sheet.clone();
        }
        if let Some(atlas) = image.texture_atlas.as_mut() {
            if atlas.layout != *layout {
                atlas.layout = layout.clone();
            }
            if atlas.index != frame {
                atlas.index = frame;
            }
        }
        if node.left != left || node.top != top {
            node.left = left;
            node.top = top;
        }
        if *visibility != shown {
            *visibility = shown;
        }
    }
}

/// Every opaque pixel of a weapon's idle frame, as drawn at rest on a
/// 320 x 240 canvas.
#[cfg(test)]
fn at_rest(weapon: &Weapon) -> Vec<(i32, i32)> {
    let image = textures::embedded(weapon.atlas);
    let data = image.data.as_ref().expect("decoded");
    let width = image.width() as usize;
    let (cols, _) = weapon.sheet;
    let (x0, y0) = (
        (weapon.idle as u32 % cols) * screen::WIDTH,
        (weapon.idle as u32 / cols) * screen::HEIGHT,
    );
    let mut out = Vec::new();
    for y in 0..screen::HEIGHT {
        for x in 0..screen::WIDTH {
            let i = (((y0 + y) as usize) * width + (x0 + x) as usize) * 4 + 3;
            if data[i] >= SOLID {
                out.push((
                    x as i32 + weapon.rest.x as i32,
                    y as i32 + weapon.rest.y as i32,
                ));
            }
        }
    }
    out
}

/// The top row of the weapon at rest within the `width` columns at the
/// canvas's right edge, or `None` if it shows none there.
#[cfg(test)]
pub(crate) fn rest_top_at_right(weapon: &Weapon, width: i32) -> Option<i32> {
    at_rest(weapon)
        .into_iter()
        .filter(|&(x, y)| {
            x >= screen::WIDTH as i32 - width
                && x < screen::WIDTH as i32
                && y < screen::HEIGHT as i32
        })
        .map(|(_, y)| y)
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::game::tuning::ATTACK_COOLDOWN;

    #[test]
    fn a_swing_shows_contact_early_and_ends_before_the_next() {
        for weapon in &WEAPONS {
            for attack in weapon.attacks {
                let what = format!("{} {}", weapon.name, attack.name);
                let total = attack.duration();
                assert!(
                    total < ATTACK_COOLDOWN,
                    "{what}: {total} s outlasts the cooldown"
                );
                assert_eq!(attack.frame_at(0.0), Some(attack.timeline[0].0), "{what}");
                let contact = attack.contact_at();
                assert!(
                    contact.is_some_and(|t| t <= 0.12),
                    "{what}: contact at {contact:?}"
                );
                assert_eq!(attack.frame_at(total + 0.001), None, "{what}");
                let frames = weapon.sheet.0 * weapon.sheet.1;
                assert!(
                    attack.timeline.iter().all(|f| (f.0 as u32) < frames),
                    "{what}: a frame off the sheet"
                );
            }
        }
        assert_eq!(SWORD.attacks[0].contact_at(), Some(0.11));
    }

    #[test]
    fn attacks_take_turns() {
        let mut view = WeaponView::default();
        view.strike();
        assert_eq!(view.attack, Some((0, 0.0)));
        view.strike();
        assert_eq!(view.attack.map(|a| a.0), Some(1 % SWORD.attacks.len()));
    }

    #[test]
    fn the_weapon_rests_low_at_the_right_off_the_vanishing_point() {
        for weapon in &WEAPONS {
            let pixels: Vec<_> = at_rest(weapon)
                .into_iter()
                .filter(|&(x, y)| x < screen::WIDTH as i32 && y < screen::HEIGHT as i32)
                .collect();
            assert!(pixels.len() > 1500, "{}: hardly shows", weapon.name);
            let centre = (screen::WIDTH as i32 / 2, screen::HEIGHT as i32 / 2);
            let nearest = pixels
                .iter()
                .map(|&(x, y)| ((x - centre.0).pow(2) + (y - centre.1).pow(2)) as f32)
                .fold(f32::MAX, f32::min)
                .sqrt();
            assert!(
                nearest > 40.0,
                "{}: {nearest} px from the centre",
                weapon.name
            );
            // Right of the middle, below the horizon.
            assert!(
                pixels.iter().all(|&(x, y)| x > 196 && y > 96),
                "{}",
                weapon.name
            );
            // The hilt and the hand show, in the bottom-right corner.
            let corner = pixels.iter().filter(|&&(x, y)| x > 260 && y > 200).count();
            assert!(
                corner > 400,
                "{}: {corner} px of hilt and hand",
                weapon.name
            );
        }
    }

    #[test]
    fn the_sword_frames_run_off_where_they_should() {
        let image = textures::embedded(SWORD.atlas);
        let a = anchors(&image, SWORD.sheet);
        assert_eq!(a.len(), 12);
        // The follow-through and the finish leave by the left.
        assert!(a[5].left && a[6].left);
        // Rest, wind-up, contact and recovery enter from the right.
        for i in [0, 1, 2, 3, 4, 8, 9, 10, 11] {
            assert_eq!(a[i], Anchor::default(), "frame {i}");
        }
    }

    #[test]
    fn light_is_steady_and_coloured_by_the_place() {
        let crypt = Look::stage(zrpg_core::Theme::Crypt);
        let lit = place_light(&crypt, false, crypt.ambient_color, 0.0).to_linear();
        // Warm, as the candles burn, and bright: never the dim brown of a
        // small torch's share.
        assert!(lit.red > lit.blue, "{lit:?}");
        assert!(lit.luminance() > 0.7, "{lit:?}");
        // The same in every stage, whatever torch is in your hand.
        for theme in zrpg_core::Theme::ALL {
            let look = Look::stage(theme);
            let c = place_light(&look, false, look.ambient_color, 0.0).to_linear();
            assert!(c.luminance() > 0.7, "{theme:?}: {c:?}");
        }
        assert_eq!(place_light(&Look::RUINS, true, Color::WHITE, 3.0), SUNLIT);
    }
}
