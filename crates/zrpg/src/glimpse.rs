//! The glimpse in an arch: a picture of the next place, painted once per
//! floor on the CPU from that place's own paint, haze and light (rendering
//! the next floor into the arch would cost too much on WebGL2 and phones).
//!
//! It is the passage going on, as you will look down it: past the card it
//! carries on in the next place's stone, as wide and tall as the opening
//! where it meets the card (so its floor and walls run on from the
//! passage's without a kink), and as it goes it bends, gently and more as
//! it goes, toward the side where that place opens out, so its far end and
//! the point its lines run to stand to that side, never in the middle. Its
//! walls are not one plane: piers stand out of them, staggered, the one
//! side's never facing the other's, so the frames they make never nest.
//! At its end it turns to that side, and its light stands round the corner,
//! unseen: it falls off smoothly (hard bands, a few texels apart on a card
//! whose texels do not land on the canvas's pixels one for one, bent into
//! curved, swimming lines) on the wall you face at the end, the floor at
//! the turn and the wall across from it, brightest toward the turn,
//! pooling on the floor, and the passage between lies dark; the corner
//! throws the side it stands on into a soft shadow (the light spreads, it
//! is no point). What the lit turn throws back runs down the passage, so
//! the passage goes from dark at the card's edges to lit toward the turn:
//! the depth that still reads from down the line, where the card is a few
//! texels across on screen. The haze closes in toward the dark, never a lit
//! veil. The way on's own light lies smoothly, faintly, on the passage's
//! first stretch. Nothing burns on it: no point, no ring; what is lit eases
//! into a ceiling a few steps over the card's value, never clipped flat.
//!
//! Its light is baked in. At the back of a passage the card is drawn unlit
//! and takes only this place's fog (`level.rs`), so it keeps its value at
//! every distance, as the light coming through it would, where a card lit
//! by the scene's lights fell off with distance and went dead from far
//! down the line; it is painted in the colour of this place's stone under
//! the way on's light, greyer than that light, the next place's stone only
//! a slight shift. In a gate standing free it is the next place's own
//! stone, in its own colours, the light from beyond in where it leads's
//! colour (softened: in its full colour, deepened, every stone one hue, the
//! ruins' gate was a flat red card), and over its sill a little of the
//! light you stand in falls; no texel of any but a dream room's stands
//! more coloured than a cap. But in a dream room's portal, which stands
//! in the room's own light, it is painted in that portal's stone, under
//! it, with the room's light baked in, and drawn unlit in the room's look,
//! so no torch burns it as you glide up to it. A gate's card has twice the
//! texels, a dream room's four times: you walk right up to it.
//!
//! It is painted with the stone's own grain: where a texel of the card
//! covers two of the stone's it keeps the one it meets, and the stone's
//! joints and mottling are laid on after the light has eased into its
//! ceiling, so the lit turn is as gritty as the stone round the arch,
//! never a smooth painted block. Where it covers more, or meets a face
//! aslant and runs on down it, it is the mean of all it covers (one texel
//! standing for many read as speckled noise, and as streaks drawn down
//! the walls and the floor). Where its texels are few, each is the mean
//! of four rays through it, so the edges where faces meet are drawn, never
//! a staircase of whole texels.
//!
//! [`paint`] is pure: the same scene, the same picture.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The card's side, in texels: square and a power of two, for its mips; a
/// gate's, which you walk right up to and see filling the view, twice that
/// (its texels no larger than the room's stone round it there).
pub const PX: u32 = 64;
pub const GATE_PX: u32 = 128;
/// A dream room's way on, which you glide right up to until it fills the
/// view: its texels no larger there than the canvas's pixels are.
pub const ROOM_PX: u32 = 256;
/// How many texels a unit of the next place's stone covers.
const TEXELS: f32 = 128.0;
/// The passage runs on this far (at least, and at most) before its end.
const LEAST: f32 = 6.0;
const LONGEST: f32 = 8.0;
/// At its end it turns: the opening to the side is this long (along the
/// passage), and the way on round the corner this deep before its wall.
const OPEN: f32 = 1.3;
const TURN: f32 = 1.6;
/// How far toward the turn the passage's end stands, seen from the eye: as
/// a share of the card's half. Its bend grows with the distance to this
/// power (it leaves the card straight).
const AWAY: f32 = 0.4;
const BEND: f32 = 1.7;
/// The piers standing out of its walls: where they stand along it, which
/// side (toward the turn: 1), how deep along it, how far out of the wall.
const PIERS: [(f32, f32); 6] = [
    (0.9, -1.0),
    (1.6, 1.0),
    (2.5, -1.0),
    (3.3, 1.0),
    (4.3, -1.0),
    (5.2, 1.0),
];
const PIER_LONG: f32 = 0.22;
const PIER_OUT: f32 = 0.06;
/// The march into it: this step, then halved this many times at the face.
const STEP: f32 = 0.03;
const REFINE: u32 = 7;
/// The stone is averaged over this share of what a card texel covers of it
/// (the rest of its grain kept).
const FILTER: f32 = 1.0;
/// Seen aslant, a card texel's run down a face is taken as at most this
/// many times its width, in at most this many rows of texels.
const STREAK_MOST: f32 = 6.0;
const STREAK_TAPS: u32 = 8;
/// Its floor's joints are closed from this far on (seen low and far off,
/// they would read as the treads of a stair).
const CLOSED_FROM: f32 = 1.2;
/// The light round the corner: how far into the turn (of its depth), how
/// high (of the passage's height), how far back from the end wall.
const LAMP_IN: f32 = 0.85;
const LAMP_HIGH: f32 = 0.6;
const LAMP_BACK: f32 = 0.55;
/// It is no point: it spreads this far across and along, so the corner's
/// shadow comes in soft, never a hard edge splitting the picture.
const LAMP_SPREAD: (f32, f32) = (0.25, 0.55);
/// How many points of it a face looks for: no two of them in one line
/// across or along (each the next across, this many on along, round), so
/// as the corner hides them they go one by one.
const LAMP_POINTS: u32 = 9;
const LAMP_SHUFFLE: u32 = 4;
/// The floor takes the light pooling on it (as a lantern's pool lies on
/// the flags under it, the brightest broad mass), whichever way it falls,
/// and this much more of all of it: a lit floor running off to the turn
/// between walls a step darker, two planes, never one lit fill.
const FLOOR_POOL: f32 = 1.6;
/// How its light falls: smoothly, as the square of the distance past this
/// reach (hard bands drawn on a card a few texels across bent into
/// curved, swimming lines across its floor and walls). A face turned from
/// it takes this share less at most.
const LAMP_REACH: f32 = 1.1;
const TURNED: f32 = 0.85;
/// What the lit floor and wall at the turn throw back into the corner's
/// shadow, falling off over this distance.
const BOUNCE: f32 = 0.2;
const BOUNCE_FALL: f32 = 1.2;
/// And what the lit turn throws back down the passage, on everything,
/// falling off over this distance from it: the passage runs from dark at
/// the card to lit at the turn, a gradient, never one flat lit wall.
const FILL: f32 = 0.16;
const FILL_FALL: f32 = 2.0;
/// The way on's own light stands in the mouth of the passage, just before
/// the card and a little to the side away from the turn: the first
/// stretch takes it smoothly (bands seen end on would nest into frames).
const NEAR: f32 = 0.12;
const NEAR_AT: Vec3 = Vec3::new(-0.2, 0.75, -0.6);
const NEAR_FALL: f32 = 1.1;
/// The passage's mouth, just past the card, lies in the shade the
/// passage's own end lies in: this much of its light at the card, all of
/// it this far on, so the card's edges meet the passage's dark end, and
/// its walls run from dark at its edges to lit toward the turn (the depth
/// that reads from down the line, where the card is a few texels across).
const MOUTH: (f32, f32) = (0.15, 3.0);
/// Where two faces meet, this much of the light, rising to all of it this
/// far from the joint.
const CORNER: (f32, f32) = (0.3, 0.2);
/// Behind a round arch the passage is vaulted, and its ceiling, which
/// fills the top of the arch seen from its cell, takes the light in this
/// many steps, from the first to the second (as a band's), each a like
/// share of the way down the picture to where its lines run to, all of it
/// from this share of that way on; a vault keeps this much of its stone's
/// grain (as a power). Lit by the turn alone, its ceiling was a black lid
/// cut by the piers' shadows into a jagged band across the arch's top.
const VAULT: (f32, f32) = (0.04, 0.38);
const VAULT_STEPS: f32 = 5.0;
const VAULT_FULL: f32 = 0.75;
const VAULT_GRAIN: f32 = 0.6;
/// A vault's mouth is in less shade, and its floor pools less of the light:
/// seen large from its arch's cell, its walls run lit from the card on,
/// never a pale floor and turn between two dark slabs.
const VAULT_MOUTH: f32 = 0.45;
const VAULT_POOL: f32 = 1.35;
/// The least light anything takes (the dark, never a hole).
const AMBIENT: f32 = 0.035;
/// Through a gate standing free, the light of the place you stand in
/// falls in over its sill: on the floor's first stretch most (this much at
/// the card, falling off over this distance), on the walls this share of
/// that, never the ceiling; in that light's colour, not the next place's
/// (`GATE_HERE`: how much of the next place's it takes), so the first
/// stretch reads as stone in your own light, going into the dark, and the
/// next place's colour stands only where its own light falls.
const SPILL: f32 = 0.1;
const SPILL_FALL: f32 = 0.75;
const SPILL_WALLS: f32 = 0.06;
const GATE_HERE: f32 = 0.2;
/// Ceilings take the light this much less: they lie away from it.
const CEILING: f32 = 0.5;
/// A stone this light (its paint's luminance) takes a band's whole value;
/// a darker or lighter one less or more, within these.
const MID_STONE: f32 = 0.45;
const STONE_RANGE: (f32, f32) = (0.4, 1.3);
/// How much of its grain a stone keeps against its mean (as a power): the
/// light's shape, not a busy stone's speckle, leads at this size.
const GRAIN: f32 = 0.8;
/// The stone's paint against its mean, joints and grain together, keeps
/// within these on the picture (what is lit eases to the ceiling over it).
const GRAIN_RANGE: (f32, f32) = (0.3, 1.25);
/// Where a texel of the card covers more than one of the stone's, it keeps
/// the grain of the one it meets (as this power of it against the stone
/// about it): the place's own grain at the card's own texel, as the stone
/// round the arch has it at its, never a smooth painted block. A texel
/// under this share of what is about it is a joint (the paint keeps those);
/// none stands more than this over it.
const FINE_GRAIN: f32 = 1.0;
const JOINT: f32 = 0.7;
const SPECK: f32 = 1.4;
/// How much of its own colour a stone keeps under the light through a
/// gate (the next place's stone in its own colours, under its light); as
/// paint in its passage, a slight shift (the passage's light leads); into
/// a dream, a little more; in a dream room's portal, less again (that
/// room's stone leads).
const STONE_HUE: f32 = 0.4;
const PASSAGE_STONE_HUE: f32 = 0.15;
const DREAM_STONE_HUE: f32 = 0.2;
const ROOM_STONE_HUE: f32 = 0.1;
/// The haze is this much of the next place's own, and takes at most this
/// much of what lies behind it; lit stone resists it by this share. It
/// closes in toward the dark (this much of its haze's lightness, at most
/// this light), never a lit veil: a fogged far end lifted to the card's
/// value read as a flat lit panel.
const HAZE: f32 = 0.55;
const FOG_MOST: f32 = 0.75;
const FOG_RESIST: f32 = 0.6;
const FOG_DARK: (f32, f32) = (0.6, 0.1);
/// How much of its colour a gate's glimpse is painted with against what
/// the stone and the light give it; and the light it is lit in, the next
/// place's, is this much of the way to white (in sRGB, as the stone's paint
/// is): lit in its light's full colour, deepened, the ruins' gate showed a
/// flat red card, every stone one hue.
const LIT_CHROMA: f32 = 0.9;
const GATE_WHITE: f32 = 0.15;
/// No texel of a glimpse (but a dream room's, in its room's stone) stands
/// more coloured than this (its HSV saturation): a passage going on in
/// its light, never a coloured sticker.
const SAT_MOST: f32 = 0.6;
/// At the back of a passage it is painted greyer than its passage's stone
/// under the light (whose colour is the light's alone, before the place's
/// grade drains it): measured on screen, a card in the light's full colour
/// stood twice as coloured as the stone round it, a hue of its own.
const PASSAGE_CHROMA: f32 = 0.9;
/// A dream's light, deepened, so its wash comes through this place's drain.
const DREAM_TINT: f32 = 1.6;
/// Nothing on it passes its `value` by more than this (four steps); what
/// is lit eases into that from this share of it (a shoulder, so the lit
/// turn keeps its grain and its bands, never a clipped flat patch).
const MOST_OVER: f32 = 3.0;
const KNEE: f32 = 0.7;

/// A surface's paint, decoded: its texels as sRGB, and its size.
#[derive(Clone, Debug, Default)]
pub struct Paint {
    pub size: u32,
    pub texels: Vec<[f32; 3]>,
    /// The place's gain on it.
    pub gain: f32,
    /// Its texels' mean luminance, and their mean colour (sRGB), the gain
    /// taken in.
    pub mean: f32,
    pub colour: Vec3,
}

impl Paint {
    /// Decoded from a PNG (a flat grey if it cannot be), a stretch of its
    /// texels a step (`steps.rs`). (Its sums run in the very order an
    /// iterator's would.)
    pub async fn of_steps(png: &'static [u8], gain: f32) -> Paint {
        const TEXELS_A_STEP: usize = 1 << 15;
        let image = crate::textures::embedded_steps(png).await;
        let size = image.width().min(image.height()).max(1);
        let w = image.width() as usize;
        let data = image.data.unwrap_or_default();
        let mut texels = Vec::with_capacity((size * size) as usize);
        for i in 0..size * size {
            crate::steps::tick(i as usize, TEXELS_A_STEP).await;
            let (x, y) = ((i % size) as usize, (i / size) as usize);
            let k = (y * w + x) * 4;
            texels.push(if k + 2 < data.len() {
                [data[k], data[k + 1], data[k + 2]].map(|c| c as f32 / 255.0)
            } else {
                [0.3; 3]
            });
        }
        let n = texels.len().max(1) as f32;
        let (mut lums, mut sum) = (-0.0f32, Vec3::ZERO);
        for (i, &c) in texels.iter().enumerate() {
            crate::steps::tick(i, TEXELS_A_STEP).await;
            lums += lum(Vec3::from(c));
            sum += Vec3::from(c);
        }
        let mean = lums / n * gain;
        let colour = sum / n * gain;
        Paint {
            size,
            texels,
            gain,
            mean,
            colour,
        }
    }

    /// The texel at (s, t) world units across the surface, nearest.
    fn at(&self, s: f32, t: f32) -> Vec3 {
        self.texel((s * TEXELS).floor() as i32, (t * TEXELS).floor() as i32)
    }

    fn texel(&self, x: i32, y: i32) -> Vec3 {
        if self.texels.is_empty() {
            return Vec3::splat(0.3);
        }
        let n = self.size as i32;
        let (x, y) = (x.rem_euclid(n), y.rem_euclid(n));
        Vec3::from(self.texels[(y * n + x) as usize]) * self.gain
    }

    /// The mean of the `k` by `k` texels about (s, t): the stone as seen
    /// from far enough that a texel of the card covers that many of it (so
    /// its grain does not alias into noise far down the passage).
    fn area(&self, s: f32, t: f32, k: i32) -> Vec3 {
        if k <= 1 {
            return self.at(s, t);
        }
        let (x, y) = (
            (s * TEXELS).floor() as i32 - k / 2,
            (t * TEXELS).floor() as i32 - k / 2,
        );
        let mut sum = Vec3::ZERO;
        for j in 0..k {
            for i in 0..k {
                sum += self.texel(x + i, y + j);
            }
        }
        sum / (k * k) as f32
    }

    /// The mean of the texels a card texel covers about (s, t) where it
    /// meets the stone aslant: `k` across, `long` along `s` (or along `t`,
    /// `along_t`), at most [`STREAK_TAPS`] rows of them along it. Seen
    /// aslant down a wall or a floor, a square's mean kept the grain of a
    /// few texels along a run of many, drawn out into streaks.
    fn streak(&self, s: f32, t: f32, k: i32, long: f32, along_t: bool) -> Vec3 {
        let k = k.max(1);
        let len = long.max(k as f32);
        if len <= k as f32 + 0.5 {
            return self.area(s, t, k);
        }
        let taps = (len.ceil() as u32).min(STREAK_TAPS);
        let mut sum = Vec3::ZERO;
        for i in 0..taps {
            let o = ((i as f32 + 0.5) / taps as f32 - 0.5) * len / TEXELS;
            sum += if along_t {
                self.area(s, t + o, k)
            } else {
                self.area(s + o, t, k)
            };
        }
        sum / taps as f32
    }

    /// The stone's grain at (s, t): the texel there against the mean of
    /// the `k` by `k` about it; a joint (much darker than what is about it)
    /// is left to the paint, and nothing stands out of it as a point.
    fn grain(&self, s: f32, t: f32, k: i32) -> f32 {
        let around = lum(self.area(s, t, k.max(2)));
        if around <= 1e-4 {
            return 1.0;
        }
        let g = lum(self.at(s, t)) / around;
        if g < JOINT { 1.0 } else { g.min(SPECK) }
    }
}

/// What a glimpse shows.
#[derive(Clone, Debug)]
pub struct Scene {
    pub wall: Paint,
    pub ground: Paint,
    pub ceiling: Paint,
    /// The next place's haze (sRGB) and how thick it is (per cell).
    pub fog: Vec3,
    pub haze: f32,
    /// The colour it is lit in, largest channel 1: where it leads's light
    /// (linear); or, at the back of a passage (`lit`), its passage's (sRGB,
    /// as its texels are).
    pub light: Vec3,
    /// The line you look down on arriving there, in cells (1 to 5).
    pub len: u8,
    /// The opening: half its width and its height; and how high the eye
    /// stands, and how far before the card (along the way in).
    pub half: f32,
    pub height: f32,
    pub eye: f32,
    pub back: f32,
    /// The card's square: half its side, and its middle's height.
    pub card: (f32, f32),
    /// The dreams' far ends lean toward their light, not into the dark.
    pub glows: bool,
    /// Which way the passage turns at the line's end, where the light
    /// stands (1: right, -1: left).
    pub side: f32,
    /// How light it is through its opening, on the mean of its texels'
    /// largest channel ([`opening_value`]), exactly.
    pub value: f32,
    /// At the back of a passage (painted in its passage's colour), or in a
    /// gate standing free (in where it leads's; a dream's, in its room's
    /// stone, see `level.rs`).
    pub lit: bool,
    /// Lit by the room it stands in (a dream's), as that room's own stone
    /// is: its colour as painted, not deepened against a fog it never
    /// meets.
    pub room: bool,
    /// Its side in texels ([`PX`], or [`GATE_PX`]).
    pub px: u32,
    /// Behind a round arch (the crypt's), the passage is vaulted: its
    /// ceiling recedes in soft steps of light ([`VAULT`]).
    pub vault: bool,
}

/// What is lit eases into `most` past [`KNEE`] of it, never past it.
fn shoulder(c: Vec3, most: f32) -> Vec3 {
    let m = c.max_element();
    let knee = most * KNEE;
    if m <= knee {
        return c;
    }
    let room = most - knee;
    c * ((knee + room * (1.0 - (-(m - knee) / room).exp())) / m)
}

/// Paint the glimpse: `px` square, sRGB, white-based (its material adds
/// nothing). (The game paints it a step at a time: [`Painter`].)
#[cfg(test)]
pub fn paint(scene: &Scene) -> Image {
    let mut painter = Painter::new(scene.clone());
    while !painter.step(usize::MAX) {}
    painter.finish()
}

/// The glimpse painted a little at a time ([`Painter::step`]), to the very
/// picture [`paint`] makes at once: its texels shaded a row or so a step,
/// then its light eased to its value, each try of the search over a
/// stretch of texels a step, then its texels put to bytes a stretch a
/// step.
pub struct Painter {
    scene: Scene,
    raw: Vec<(Vec3, f32)>,
    /// How light it may get, and the search for how far to scale it to
    /// show exactly its value through its opening (`None` until shaded).
    most: f32,
    search: Option<(f32, f32, u32)>,
    /// A try of the search being summed: its scale, how far through the
    /// texels, and their sum through the opening and how many.
    summing: Option<(f32, usize, f32, u32)>,
    /// The picture's bytes, once the search is done.
    bytes: Vec<u8>,
}

/// The search for the scale halves its range this many times.
const SEARCH_STEPS: u32 = 24;

impl Painter {
    pub fn new(scene: Scene) -> Self {
        let px = scene.px.max(1) as usize;
        Painter {
            scene,
            raw: Vec::with_capacity(px * px),
            most: 0.0,
            search: None,
            summing: None,
            bytes: Vec::new(),
        }
    }

    /// A texel at `scale`: shouldered into `most`, then grained.
    fn scaled_one(&self, (c, g): (Vec3, f32), k: f32) -> Vec3 {
        let most = self.most;
        let c = shoulder(c * k, most / GRAIN_RANGE.1) * g;
        c * (most / c.max_element().max(most))
    }

    /// Work on: shade up to `texels` more texels, or once all are, take
    /// one step of the search. True once there is no more to do.
    pub fn step(&mut self, texels: usize) -> bool {
        let scene = &self.scene;
        let px = scene.px.max(1);
        let total = (px * px) as usize;
        if self.raw.len() < total {
            let from = self.raw.len();
            let to = from.saturating_add(texels.max(1)).min(total);
            self.raw.extend((from..to).map(|k| {
                let (i, j) = (k as u32 % px, k as u32 / px);
                shade(scene, i, j)
            }));
            if self.raw.len() < total {
                return false;
            }
        }
        // Through the opening it is, on the mean, exactly `value`, whatever
        // the stone and the light it was painted from; what is lit in it
        // eases to a few steps over that, and nothing passes them. Its
        // grain is laid on after the light has eased, so the lit turn keeps
        // it too. (Each try sums how light it is through the opening, as
        // `opening_value` does, a stretch of texels a step: a longer one
        // than shading's, each texel's share being far less work.)
        let texels = texels.max(1).saturating_mul(16);
        if let Some((k, from, mut sum, mut n)) = self.summing {
            let to = from.saturating_add(texels).min(total);
            for t in from..to {
                let (i, j) = (t as u32 % px, t as u32 / px);
                if in_opening(scene, i as f32 + 0.5, j as f32 + 0.5) {
                    sum += self.scaled_one(self.raw[t], k).max_element();
                    n += 1;
                }
            }
            if to < total {
                self.summing = Some((k, to, sum, n));
                return false;
            }
            self.summing = None;
            let value = if n == 0 { 0.0 } else { sum / n as f32 };
            self.search = Some(match self.search {
                None => {
                    let first = scene.value / value.max(1e-4);
                    (first, first * 1000.0, 0)
                }
                Some((_, hi, done)) if value < scene.value => (k, hi, done + 1),
                Some((lo, _, done)) => (lo, k, done + 1),
            });
            return false;
        }
        let Some((lo, hi, done)) = self.search else {
            self.most = (scene.value * MOST_OVER).min(1.0);
            self.summing = Some((1.0, 0, 0.0, 0));
            return false;
        };
        if done < SEARCH_STEPS {
            self.summing = Some(((lo + hi) * 0.5, 0, 0.0, 0));
            return false;
        }
        // Its texels at the scale found, to bytes.
        let from = self.bytes.len() / 4;
        let to = from.saturating_add(texels).min(total);
        for t in from..to {
            let c = self.scaled_one(self.raw[t], hi);
            for ch in [c.x, c.y, c.z] {
                self.bytes.push((ch.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            self.bytes.push(255);
        }
        to == total
    }

    /// The picture (finishing whatever is left first).
    pub fn finish(mut self) -> Image {
        while !self.step(usize::MAX) {}
        let px = self.scene.px.max(1);
        let data = self.bytes;
        Image::new(
            Extent3d {
                width: px,
                height: px,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        )
    }
}

/// How light a picture is through its opening (what the frame round the
/// card leaves to be seen): the mean of its texels' largest channel there.
#[cfg(test)]
pub fn opening_value(scene: &Scene, texels: &[Vec3]) -> f32 {
    let px = scene.px.max(1);
    let (mut sum, mut n) = (0.0, 0);
    for (k, c) in texels.iter().enumerate() {
        let (i, j) = (k as u32 % px, k as u32 / px);
        if in_opening(scene, i as f32 + 0.5, j as f32 + 0.5) {
            sum += c.max_element();
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn lum(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// The passage beyond the card, in the card's frame (x across, y up, z on
/// from the card): it bends toward `side` and turns that way at its end.
struct Passage {
    half: f32,
    high: f32,
    len: f32,
    side: f32,
    /// How far its middle has moved toward the turn by its end.
    away: f32,
    /// Vaulted ([`Scene::vault`]), and how far the eye stands before the
    /// card.
    vault: bool,
    back: f32,
    /// A gate standing free ([`Scene::lit`] false): the light of where you
    /// stand falls in over its sill ([`SPILL`]).
    gate: bool,
}

/// Which face a ray meets.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Face {
    Floor,
    Ceiling,
    /// A side wall (or a pier's), facing this way across.
    Wall(f32),
    /// The wall you face at the passage's end.
    End,
}

impl Face {
    /// Which way it faces, into the passage.
    fn normal(self) -> Vec3 {
        match self {
            Face::Floor => Vec3::Y,
            Face::Ceiling => Vec3::NEG_Y,
            Face::Wall(n) => Vec3::new(n, 0.0, 0.0),
            Face::End => Vec3::NEG_Z,
        }
    }
}

impl Passage {
    fn of(s: &Scene) -> Passage {
        let half = s.half.max(0.05);
        let len = (s.len.clamp(1, 5) as f32 + 3.0).clamp(LEAST, LONGEST);
        let side = if s.side < 0.0 { -1.0 } else { 1.0 };
        // Its end seen `AWAY` of the card's half toward the turn.
        let away = AWAY * s.card.0 * (s.back + len) / s.back.max(0.1);
        Passage {
            half,
            high: s.height.max(0.2),
            len,
            side,
            away,
            vault: s.vault,
            back: s.back.max(0.1),
            gate: !s.lit,
        }
    }

    /// Its middle, `z` on.
    fn middle(&self, z: f32) -> f32 {
        self.side * self.away * (z.max(0.0) / self.len).powf(BEND)
    }

    /// How far out of its wall a pier stands on `side`, `z` on.
    fn pier(&self, z: f32, side: f32) -> f32 {
        let on = PIERS
            .iter()
            .any(|&(at, s)| s * side * self.side > 0.0 && z >= at && z <= at + PIER_LONG);
        if on { PIER_OUT } else { 0.0 }
    }

    /// The turn: from here along it, the wall on its side opens.
    fn turn(&self) -> f32 {
        self.len - OPEN
    }

    /// Whether `p` is inside it (in the air).
    fn inside(&self, p: Vec3) -> bool {
        if p.y < 0.0 || p.y > self.high || p.z > self.len {
            return false;
        }
        if p.z < 0.0 {
            return p.x.abs() <= self.half;
        }
        let x = p.x - self.middle(p.z);
        let toward = x * self.side;
        if toward < 0.0 {
            -toward <= self.half - self.pier(p.z, -self.side)
        } else if p.z >= self.turn() {
            toward <= self.half + TURN
        } else {
            toward <= self.half - self.pier(p.z, self.side)
        }
    }

    /// Which face `p` (just inside, by a face) lies on (the one it is
    /// nearest), and how far it lies from the next face along (where the
    /// two meet, in shade).
    fn face(&self, p: Vec3, dir: Vec3) -> (Face, f32) {
        let x = p.x - self.middle(p.z);
        let toward = x * self.side;
        let open = p.z >= self.turn();
        let away = self.half - self.pier(p.z, -self.side) + toward;
        let wall = if toward < 0.0 {
            away
        } else if open {
            // The way on round the corner, or the corner itself (where its
            // wall stops, its shade fades, never cut off).
            (self.half + TURN - toward).min((toward - self.half).hypot(p.z - self.turn()))
        } else {
            self.half - self.pier(p.z, self.side) - toward
        };
        let mut near = [
            (p.y, Face::Floor),
            (self.high - p.y, Face::Ceiling),
            (self.len - p.z, Face::End),
            (wall, Face::Wall(if dir.x > 0.0 { -1.0 } else { 1.0 })),
            // The wall away from the turn, from the turn's side of it.
            (away.max(0.0), Face::Wall(1.0)),
        ];
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let face = near[0].1;
        let next = near[1..]
            .iter()
            .find(|(_, f)| !matches!((f, face), (Face::Wall(_), Face::Wall(_))))
            .map_or(1.0, |n| n.0);
        (face, next)
    }

    /// Where a ray from `from` along `dir` (inside) first leaves it.
    fn hit(&self, from: Vec3, dir: Vec3) -> Vec3 {
        let mut t = 0.0;
        let most = (self.len + TURN + 2.0) * 3.0;
        while t < most && self.inside(from + dir * (t + STEP)) {
            t += STEP;
        }
        let mut step = STEP;
        for _ in 0..REFINE {
            step *= 0.5;
            if self.inside(from + dir * (t + step)) {
                t += step;
            }
        }
        from + dir * t
    }

    /// The light round the corner: its middle.
    fn lamp(&self) -> Vec3 {
        Vec3::new(
            self.middle(self.len) + self.side * (self.half + TURN * LAMP_IN),
            self.high * LAMP_HIGH,
            self.len - LAMP_BACK,
        )
    }

    /// How much of the light round the corner `p` (on a face turned
    /// `normal`) sees: it spreads across and along, so the corner's shadow
    /// has a soft edge.
    fn seen(&self, p: Vec3, normal: Vec3) -> f32 {
        let (lamp, off) = (self.lamp(), p + normal * 0.01);
        let n = LAMP_POINTS;
        let at = |k: u32| (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        (0..n)
            .filter(|&k| {
                let (a, b) = (at(k), at(k * LAMP_SHUFFLE % n));
                let across = a * LAMP_SPREAD.0 * self.side;
                self.sees(off, lamp + Vec3::new(across, 0.0, b * LAMP_SPREAD.1))
            })
            .count() as f32
            / n as f32
    }

    /// Whether the light at `lamp` reaches `p`: nothing of the passage
    /// stands between.
    fn sees(&self, p: Vec3, lamp: Vec3) -> bool {
        (1..24).all(|k| self.inside(p.lerp(lamp, k as f32 / 24.0)))
    }
}

/// How much light falls on `p`, on `face` of the passage, `seam` from the
/// next face along (1: the light's whole value where it stands).
#[cfg(test)]
fn light(pass: &Passage, p: Vec3, face: Face, seam: f32) -> f32 {
    let (beyond, here) = lights(pass, p, face, seam);
    beyond + here
}

/// The same, as what comes from beyond (the light round the corner, in
/// the next place's colour) and what comes from here (the way on's own
/// light on the first stretch and the dark's least; through a gate, the
/// light you stand in falling in over its sill).
fn lights(pass: &Passage, p: Vec3, face: Face, seam: f32) -> (f32, f32) {
    let normal = face.normal();
    // The light round the corner, falling off smoothly, brightest where it
    // falls and facing it; the corner shades what it cannot see, but for
    // what the lit turn throws back.
    let side = pass.side;
    let lamp = pass.lamp();
    let seen = pass.seen(p, normal);
    let d = p.distance(lamp);
    let fall = 1.0 / (1.0 + (d / LAMP_REACH).powi(2));
    let facing = normal.dot((lamp - p) / d.max(1e-3)).max(0.0);
    let facing = if face == Face::Floor { 1.0 } else { facing };
    let foot = Vec3::new(
        pass.middle(pass.turn()) + side * pass.half,
        0.0,
        pass.turn(),
    );
    let key = fall * (1.0 - TURNED * (1.0 - facing)) * seen
        + BOUNCE * (-p.distance(foot) / BOUNCE_FALL).exp() * (1.0 - seen);
    // The way on's own light on the passage's first stretch, smoothly.
    let at = Vec3::new(NEAR_AT.x * side, pass.high * NEAR_AT.y, NEAR_AT.z);
    let to = at - p;
    let dn = to.length().max(1e-3);
    let near = NEAR * normal.dot(to / dn).max(0.0) / (1.0 + (dn / NEAR_FALL).powi(2));
    let shade = if pass.vault { VAULT_MOUTH } else { MOUTH.0 };
    let mouth = shade + (1.0 - shade) * smoothstep(p.z / MOUTH.1);
    // Where two faces meet, in shade: the passage's lines, running away.
    let corner = CORNER.0 + (1.0 - CORNER.0) * smoothstep(seam / CORNER.1);
    let fill = FILL * (-d / FILL_FALL).exp();
    if face == Face::Ceiling && pass.vault {
        // A vault's ceiling: in steps even down the picture (each a like
        // share of the way to where its lines run to), from the dark at
        // the card to lit over the turn; its ribs and the piers' tops cut
        // no shade into it.
        let z = p.z.max(0.0);
        let to = z / (z + pass.back);
        let t = ((to * VAULT_STEPS).floor() / VAULT_STEPS / VAULT_FULL).min(1.0);
        return (VAULT.0 + (VAULT.1 - VAULT.0) * t, 0.0);
    }
    let pool = match face {
        Face::Ceiling => CEILING,
        Face::Floor if pass.vault => VAULT_POOL,
        Face::Floor => FLOOR_POOL,
        _ => 1.0,
    };
    // Through a gate, the light you stand in falls in over the sill.
    let spill = if pass.gate {
        let on = match face {
            Face::Floor => 1.0,
            Face::Ceiling => 0.0,
            _ => SPILL_WALLS,
        };
        SPILL * on * (-p.z.max(0.0) / SPILL_FALL).exp() * corner
    } else {
        0.0
    };
    let beyond = ((key + fill) * corner * mouth).min(1.2) * pool;
    let here = ((near * corner + AMBIENT) * mouth).min(1.2) * pool + spill;
    (beyond, here)
}

/// One texel's display colour (sRGB), its grain laid on, before it is
/// scaled to its value.
#[cfg(test)]
fn texel(s: &Scene, i: u32, j: u32) -> Vec3 {
    let (c, g) = shade(s, i, j);
    c * g
}

/// One texel's display colour (sRGB) before it is scaled to its value, and
/// its grain (as a share of that colour). Its light is taken as the mean of
/// a few rays through it where its texels are few (so where a face meets
/// the next, or the light's band its neighbour, the edge is drawn, never
/// a staircase of whole texels); its grain from the one ray through its
/// middle: the stone as it lies there, texel by texel.
fn shade(s: &Scene, i: u32, j: u32) -> (Vec3, f32) {
    let px = s.px.max(1);
    let middle = sample(s, i as f32 + 0.5, j as f32 + 0.5);
    let n = (GATE_PX / px).max(1);
    if n == 1 {
        return middle;
    }
    let grain = middle.1;
    let mut sum = Vec3::ZERO;
    for b in 0..n {
        for a in 0..n {
            let at = |k: u32, o: u32| k as f32 + (o as f32 + 0.5) / n as f32;
            sum += sample(s, at(i, a), at(j, b)).0;
        }
    }
    (sum / (n * n) as f32, grain)
}

/// Where the ray through the card at texel coordinates (x, y) (from its
/// top left) meets the passage: the point, the face it lies on, and how far
/// that lies from the next face along.
struct Ray {
    p: Vec3,
    face: Face,
    seam: f32,
    /// Its direction (from the eye).
    dir: Vec3,
}

fn ray(s: &Scene, pass: &Passage, x: f32, y: f32) -> Ray {
    let (half_card, mid) = s.card;
    let px = s.px.max(1) as f32;
    // The card point: u across, y up, at the card (d = 0 here).
    let u = -half_card + x / px * 2.0 * half_card;
    let y = mid + half_card - y / px * 2.0 * half_card;
    let eye = Vec3::new(0.0, s.eye, -s.back);
    let dir = (Vec3::new(u, y, 0.0) - eye).normalize();
    // From the card on (a texel outside the opening shows the passage's
    // mouth, which the frame hides).
    let at_card = Vec3::new(
        u.clamp(-pass.half + 1e-3, pass.half - 1e-3),
        y.clamp(1e-3, pass.high - 1e-3),
        1e-3,
    );
    let p = pass.hit(at_card, dir);
    let (face, seam) = pass.face(p, dir);
    Ray { p, face, seam, dir }
}

/// Whether the card at texel coordinates (x, y) lies in the opening (what
/// the frame round it leaves to be seen).
fn in_opening(s: &Scene, x: f32, y: f32) -> bool {
    let (half_card, mid) = s.card;
    let px = s.px.max(1) as f32;
    let u = -half_card + x / px * 2.0 * half_card;
    let y = mid + half_card - y / px * 2.0 * half_card;
    u.abs() <= s.half && (0.0..=s.height).contains(&y)
}

/// The colour (sRGB) seen through the card at texel coordinates (x, y)
/// (from its top left), before it is scaled to its value, and the grain of
/// the stone there.
fn sample(s: &Scene, x: f32, y: f32) -> (Vec3, f32) {
    let (half_card, _) = s.card;
    let px = s.px.max(1);
    let eye = Vec3::new(0.0, s.eye, -s.back);
    let pass = Passage::of(s);
    let Ray { p, face, seam, dir } = ray(s, &pass, x, y);
    // How many of the stone's texels a texel of the card covers there.
    let k = (2.0 * half_card / px as f32 * eye.distance(p) / s.back.max(0.1) * TEXELS * FILTER)
        .round()
        .clamp(1.0, 6.0) as i32;
    let (stone, (a, b)) = match face {
        Face::Floor => (&s.ground, (p.x, p.z)),
        Face::Ceiling => (&s.ceiling, (p.x, p.z)),
        Face::Wall(_) => (&s.wall, (p.z, 1.0 - p.y)),
        Face::End => (&s.wall, (p.x + 0.5, 1.0 - p.y)),
    };
    // A floor seen far off and low has its joints closed: the mean of at
    // least three by three of its texels (its joints would read as the
    // treads of a stair; the lightest of them, as speckle).
    let closed = face == Face::Floor && p.z > CLOSED_FROM;
    let k = if closed { k.max(3) } else { k };
    // Seen aslant, a texel of the card runs that much further along the
    // face (down the passage), as many of its texels as that covers.
    let aslant = 1.0 / dir.dot(face.normal()).abs().max(1.0 / STREAK_MOST);
    let long = k as f32 * aslant;
    let paint = match face {
        Face::End => stone.area(a, b, k),
        Face::Wall(_) => stone.streak(a, b, k, long, false),
        _ => stone.streak(a, b, k, long, true),
    };
    let mean = stone.mean;
    // The stone's own grain, texel by texel, where a texel of the card
    // covers two of it (nearer, the paint holds it already): the texel it
    // meets against what is about it; where it covers more, or runs on
    // down the face, that much less of it (a single texel standing whole
    // for many read as speckled noise and streaks), and none where the
    // joints are closed.
    let spread = (k as f32).max(long);
    let grain = if closed || spread < 1.5 {
        1.0
    } else {
        1.0 + (stone.grain(a, b, k.max(2)) - 1.0) * (2.0 / spread).min(1.0)
    };
    let (beyond, here) = lights(&pass, p, face, seam);
    let light = beyond + here;
    // Every surface in the light's colour, its own stone's a shift; a
    // darker stone takes less of it. Through a gate, the light from beyond
    // in the next place's colour, softened, and the light falling in over
    // the sill in your own, the stone's.
    let tint = if s.lit {
        s.light
    } else if s.glows {
        let t = crate::arch::saturate(s.light, DREAM_TINT);
        t / t.max_element().max(1e-6)
    } else {
        s.light
            .map(crate::textures::linear_to_srgb)
            .lerp(Vec3::ONE, GATE_WHITE)
    };
    let here_tint = if s.lit {
        tint
    } else {
        Vec3::ONE.lerp(tint, GATE_HERE)
    };
    let l = lum(paint).max(1e-3);
    let shift = if s.room {
        ROOM_STONE_HUE
    } else if s.lit {
        PASSAGE_STONE_HUE
    } else if s.glows {
        DREAM_STONE_HUE
    } else {
        STONE_HUE
    };
    let hue = Vec3::ONE.lerp(paint / l, shift);
    let stone = (mean / MID_STONE).clamp(STONE_RANGE.0, STONE_RANGE.1);
    // Its joints, its mottling and its grain, laid on after the light (so
    // what is lit keeps them, never a smooth plateau).
    let grain = (l / mean.max(0.02)).powf(GRAIN) * grain.powf(FINE_GRAIN);
    let chroma = if s.room {
        1.0
    } else if s.lit {
        PASSAGE_CHROMA
    } else {
        LIT_CHROMA
    };
    let lit = crate::arch::saturate(hue * (tint * beyond + here_tint * here) * stone, chroma);
    // Haze with distance, toward the next place's own dark; lit stone
    // resists it.
    let depth = p.z.max(0.0) + (p.x - pass.middle(p.z)).abs() * 0.5;
    let fog = (1.0 - (-(s.haze * HAZE * depth).powi(2)).exp()).min(FOG_MOST)
        * (1.0 - FOG_RESIST * light.min(1.0));
    // The dark takes the light's colour (one hue family under it), as
    // dark as the next place's haze; a dream's leans toward its light.
    let haze = if s.glows && !s.lit {
        s.fog.lerp(s.light * 0.3, 0.5)
    } else {
        s.fog
    };
    let dark = tint * (lum(haze) * FOG_DARK.0).min(FOG_DARK.1);
    // What the haze has taken keeps less of it.
    let grain = (1.0 + (grain - 1.0) * (1.0 - fog)).clamp(GRAIN_RANGE.0, GRAIN_RANGE.1);
    let grain = if face == Face::Ceiling && pass.vault {
        grain.powf(VAULT_GRAIN)
    } else {
        grain
    };
    let c = lit.lerp(dark, fog).max(Vec3::ZERO);
    (if s.room { c } else { tempered(c, SAT_MOST) }, grain)
}

/// `c` pulled toward its grey (about its luminance) until it stands no
/// more coloured than `most` (its HSV saturation).
fn tempered(c: Vec3, most: f32) -> Vec3 {
    let (hi, lo) = (c.max_element(), c.min_element());
    if hi <= 1e-6 || (hi - lo) / hi <= most {
        return c;
    }
    let l = Vec3::splat(lum(c));
    // Saturation falls as the colour nears its grey: find how far by
    // halving (it is monotone along the way).
    let (mut k0, mut k1) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let k = (k0 + k1) * 0.5;
        let m = l + (c - l) * k;
        let (a, b) = (m.max_element(), m.min_element().max(0.0));
        if (a - b) / a.max(1e-6) > most {
            k1 = k;
        } else {
            k0 = k;
        }
    }
    (l + (c - l) * k0).max(Vec3::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        let flat = |v: f32| Paint {
            size: 2,
            texels: vec![[v, v * 0.9, v * 0.8]; 4],
            gain: 1.0,
            mean: lum(Vec3::new(v, v * 0.9, v * 0.8)),
            colour: Vec3::new(v, v * 0.9, v * 0.8),
        };
        Scene {
            wall: flat(0.5),
            ground: flat(0.4),
            ceiling: flat(0.3),
            fog: Vec3::new(0.05, 0.04, 0.06),
            haze: 0.3,
            light: Vec3::new(1.0, 0.6, 0.2),
            len: 4,
            half: 0.3,
            height: 0.75,
            eye: 0.5,
            back: 2.6,
            card: (0.4, 0.375),
            glows: false,
            side: 1.0,
            value: 0.4,
            lit: false,
            room: false,
            px: PX,
            vault: false,
        }
    }

    fn texels(s: &Scene) -> Vec<Vec3> {
        (0..PX)
            .flat_map(|j| (0..PX).map(move |i| (i, j)))
            .map(|(i, j)| texel(s, i, j))
            .collect()
    }

    fn painted(s: &Scene) -> Vec<Vec3> {
        paint(s)
            .data
            .unwrap()
            .chunks(4)
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
            .collect()
    }

    /// Through its opening it is its `value` on the mean, and nothing on
    /// it passes a few steps over that: one lit place, no lamp.
    #[test]
    fn a_glimpse_keeps_its_value_masses() {
        for lit in [false, true] {
            let s = Scene { lit, ..scene() };
            let all = painted(&s);
            let mean = opening_value(&s, &all);
            assert!((mean - s.value).abs() < 0.01, "{mean} for {}", s.value);
            for c in all {
                assert!(c.max_element() <= s.value * MOST_OVER + 0.01, "{c}");
                assert!(c.min_element() >= 0.0);
            }
        }
    }

    /// The passage bends toward its turn: where its floor's middle runs
    /// to, far on, stands toward that side on the card, and the passage
    /// leaves the card square (its middle there is the opening's).
    #[test]
    fn a_glimpse_runs_off_toward_its_turn() {
        for side in [1.0, -1.0] {
            let s = Scene { side, ..scene() };
            let pass = Passage::of(&s);
            assert!(pass.middle(0.0).abs() < 1e-6);
            let far = Vec3::new(pass.middle(pass.turn()), 0.0, pass.turn());
            let eye = Vec3::new(0.0, s.eye, -s.back);
            let on_card = eye.x + (far.x - eye.x) * s.back / (far.z + s.back);
            assert!(
                on_card * side > s.card.0 * 0.25,
                "side {side}: its far end at {on_card} of {}",
                s.card.0
            );
        }
    }

    #[test]
    fn a_glimpse_shows_a_corridor_and_leans_to_its_light() {
        let s = scene();
        let all = texels(&s);
        let at = |i: u32, j: u32| all[(j * PX + i) as usize];
        // Its middle (the corridor going away) is no black hole: the next
        // place's stone shows, and its walls are lit nearer the card.
        let middle = at(PX / 2, PX / 2);
        assert!(middle.max_element() > 0.01, "{middle}");
        // Lit texels lean toward its light (warm here).
        let lit: Vec<Vec3> = all
            .iter()
            .copied()
            .filter(|c| c.max_element() > 0.05)
            .collect();
        assert!(!lit.is_empty());
        let mean = lit.iter().fold(Vec3::ZERO, |a, c| a + *c) / lit.len() as f32;
        assert!(mean.x > mean.z * 1.2, "{mean}");
    }

    /// Its light stands to one side, unseen: the brightest texels lie on
    /// that side, and none burns out of its neighbours (no point of light,
    /// no target at its middle).
    #[test]
    fn a_glimpse_is_lit_from_one_side_with_nothing_burning_on_it() {
        for side in [1.0, -1.0] {
            let s = Scene { side, ..scene() };
            let all = texels(&s);
            let lum_at = |i: u32, j: u32| lum(all[(j * PX + i) as usize]);
            let mut order: Vec<(f32, u32)> =
                (0..PX * PX).map(|k| (lum(all[k as usize]), k)).collect();
            order.sort_by(|a, b| b.0.total_cmp(&a.0));
            let top = &order[..(PX * PX / 20) as usize];
            let across = top.iter().map(|&(_, k)| (k % PX) as f32).sum::<f32>() / top.len() as f32;
            let lean = (across - PX as f32 * 0.5) * side;
            assert!(lean > 2.0, "side {side}: the brightest lie about {across}");
            for j in 1..PX - 1 {
                for i in 1..PX - 1 {
                    let round = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .iter()
                        .map(|&(di, dj)| lum_at((i as i32 + di) as u32, (j as i32 + dj) as u32))
                        .sum::<f32>()
                        / 4.0;
                    assert!(
                        lum_at(i, j) <= round * 2.5 + 0.02,
                        "a point of light at {i}, {j}"
                    );
                }
            }
        }
    }

    /// Which face of the passage each texel shows, and whether it lies in
    /// the opening (the rest the frame hides).
    fn faces(s: &Scene) -> Vec<(Face, bool)> {
        let pass = Passage::of(s);
        (0..s.px)
            .flat_map(|j| (0..s.px).map(move |i| (i, j)))
            .map(|(i, j)| {
                let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
                (ray(s, &pass, x, y).face, in_opening(s, x, y))
            })
            .collect()
    }

    /// From down the line, where the card is a few texels across on
    /// screen, it reads as the passage going on, not a lit fill: through
    /// its opening its edges (the outer fifth each side, and its top fifth)
    /// lie four steps darker than its middle band toward the turn, and so
    /// they do seen from as far as its texels merge four by four; its floor
    /// (lit, the light pooling on it) and its walls stand apart, half a step
    /// and more on the mean.
    #[test]
    fn a_glimpse_has_its_passages_depth() {
        let step = 2f32.powf(1.0 / 3.0);
        for side in [1.0, -1.0] {
            for len in [1u8, 5] {
                let s = Scene {
                    side,
                    len,
                    ..scene()
                };
                let all = painted(&s);
                let faces = faces(&s);
                let open: Vec<(u32, u32)> = (0..PX * PX)
                    .filter(|&k| faces[k as usize].1)
                    .map(|k| (k % PX, k / PX))
                    .collect();
                let (i0, i1) = open
                    .iter()
                    .fold((PX, 0), |(a, b), &(i, _)| (a.min(i), b.max(i)));
                let (j0, j1) = open
                    .iter()
                    .fold((PX, 0), |(a, b), &(_, j)| (a.min(j), b.max(j)));
                let (w, h) = ((i1 - i0 + 1) as f32, (j1 - j0 + 1) as f32);
                // Across the opening, 0 at its middle and 1 at its edge
                // toward the turn; down it, 0 at its top.
                let across = |i: u32| (i as f32 + 0.5 - i0 as f32 - w * 0.5) / (w * 0.5) * side;
                let down = |j: u32| (j as f32 + 0.5 - j0 as f32) / h;
                let check = |value: &dyn Fn(u32, u32) -> f32, cells: &[(u32, u32)], what: &str| {
                    let mean = |keep: &dyn Fn(u32, u32) -> bool| {
                        let v: Vec<f32> = cells
                            .iter()
                            .filter(|&&(i, j)| keep(i, j))
                            .map(|&(i, j)| value(i, j))
                            .collect();
                        v.iter().sum::<f32>() / v.len().max(1) as f32
                    };
                    let edges = mean(&|i, j| across(i).abs() > 0.6 || down(j) < 0.2);
                    let middle = mean(&|i, j| {
                        (-0.1..=0.5).contains(&across(i)) && (0.3..=0.85).contains(&down(j))
                    });
                    assert!(
                        middle >= edges * step.powi(4),
                        "side {side}, len {len}, {what}: edges {edges:.3}, middle {middle:.3}"
                    );
                };
                let at = |i: u32, j: u32| all[(j * PX + i) as usize].max_element();
                check(&at, &open, "near");
                // Four by four, as from down the line.
                let blocks: Vec<(u32, u32)> = open
                    .iter()
                    .copied()
                    .filter(|&(i, j)| {
                        (i - i0) % 4 == 0 && (j - j0) % 4 == 0 && i + 3 <= i1 && j + 3 <= j1
                    })
                    .collect();
                let block =
                    |i: u32, j: u32| (0..16).map(|k| at(i + k % 4, j + k / 4)).sum::<f32>() / 16.0;
                check(&block, &blocks, "far");
                let mean_of = |want: &dyn Fn(Face) -> bool| {
                    let v: Vec<f32> = open
                        .iter()
                        .filter(|&&(i, j)| want(faces[(j * PX + i) as usize].0))
                        .map(|&(i, j)| at(i, j))
                        .collect();
                    v.iter().sum::<f32>() / v.len().max(1) as f32
                };
                let floor = mean_of(&|f| f == Face::Floor);
                let walls = mean_of(&|f| matches!(f, Face::Wall(_)));
                let apart = floor.max(walls) / floor.min(walls).max(1e-4);
                assert!(
                    apart >= step.sqrt(),
                    "side {side}, len {len}: floor {floor:.3}, walls {walls:.3}"
                );
            }
        }
    }

    /// The corner's shade and shadow come in soft. Across the floor at the
    /// passage's turn, where the corner throws its shadow (some of that
    /// floor sees none of the light round the corner, some all of it) and
    /// the wall beside it stops, the light a fiftieth of a cell from any
    /// point never stands more than two steps (a step: a third of a
    /// halving) over its light: the light falls off smoothly, and nothing
    /// is hard. The shade
    /// along the wall's foot cut off where the wall stopped drew a hard
    /// edge there, lit two and a half times its neighbour.
    #[test]
    fn a_glimpse_has_no_hard_shadow_edge() {
        let band = 2f32.powf(2.0 / 3.0);
        let apart = 0.02;
        for side in [1.0, -1.0] {
            let s = Scene { side, ..scene() };
            let pass = Passage::of(&s);
            let (across, along) = (pass.half * 2.0 + TURN, OPEN + 1.5);
            let at = |i: i32, j: i32| {
                let z = pass.turn() - 1.5 + j as f32 * apart;
                let x = pass.middle(z) + side * (-pass.half + i as f32 * apart);
                Vec3::new(x, 0.0, z)
            };
            let on = |p: Vec3| pass.inside(p + Vec3::Y * 0.01);
            let lit = |p: Vec3| light(&pass, p, Face::Floor, pass.face(p, Vec3::Z).1);
            let cells: Vec<(i32, i32)> = (0..=(across / apart) as i32)
                .flat_map(|i| (0..=(along / apart) as i32).map(move |j| (i, j)))
                .filter(|&(i, j)| on(at(i, j)))
                .collect();
            let seen: Vec<f32> = cells
                .iter()
                .map(|&(i, j)| pass.seen(at(i, j), Vec3::Y))
                .collect();
            assert!(
                seen.contains(&0.0) && seen.contains(&1.0),
                "side {side}: the corner throws no shadow on the floor"
            );
            let mut worst = (1.0, at(0, 0));
            for &(i, j) in &cells {
                for (a, b) in [(i + 1, j), (i, j + 1)] {
                    if !on(at(a, b)) {
                        continue;
                    }
                    let (u, v) = (lit(at(i, j)), lit(at(a, b)));
                    let jump = u.max(v) / u.min(v).max(1e-4);
                    if jump > worst.0 {
                        worst = (jump, at(i, j));
                    }
                }
            }
            assert!(
                worst.0 <= band,
                "side {side}: the light jumps {:.2} at {}",
                worst.0,
                worst.1
            );
        }
    }

    /// A vault's ceiling recedes in steps: from the card on its light
    /// never falls, takes no more than its steps' values, and is never the
    /// dark, wherever the piers stand.
    #[test]
    fn a_vaults_ceiling_recedes_in_steps() {
        let s = Scene {
            vault: true,
            ..scene()
        };
        let pass = Passage::of(&s);
        let mut seen: Vec<f32> = Vec::new();
        let mut last = 0.0;
        for k in 0..200 {
            let z = k as f32 / 200.0 * pass.len;
            let p = Vec3::new(pass.middle(z), pass.high, z);
            let l = light(&pass, p, Face::Ceiling, 1.0);
            assert!(l >= last && l >= VAULT.0 && l <= VAULT.1, "{l} at {z}");
            last = l;
            if !seen.iter().any(|v| (v - l).abs() < 1e-6) {
                seen.push(l);
            }
        }
        assert!(
            seen.len() > 2 && seen.len() <= VAULT_STEPS as usize + 1,
            "{seen:?}"
        );
    }

    #[test]
    fn a_glimpse_is_the_same_twice_and_square() {
        let s = scene();
        let (a, b) = (paint(&s), paint(&s));
        assert_eq!(a.data, b.data);
        assert_eq!((a.width(), a.height()), (PX, PX));
        assert!(PX.is_power_of_two());
    }

    #[test]
    fn a_glimpse_painted_a_step_at_a_time_is_the_one_painted_at_once() {
        for gate in [false, true] {
            let mut s = scene();
            if gate {
                s.px = GATE_PX;
            }
            let mut painter = Painter::new(s.clone());
            let mut steps = 0;
            while !painter.step(97) {
                steps += 1;
            }
            assert!(steps > (s.px * s.px / 97) as usize, "a step at a time");
            assert_eq!(painter.finish().data, paint(&s).data);
        }
    }
}
