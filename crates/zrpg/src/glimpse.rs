//! The glimpse in an arch: a picture of the next place, painted once per
//! floor on the CPU from that place's own paint, haze and light (rendering
//! the next floor into the arch would cost too much on WebGL2 and phones).
//!
//! It is the passage going on: past the card the passage carries on in
//! the next place's stone, as wide and tall as the opening, as far as the
//! line you will look down when you arrive there (and never short: its far
//! end stays small), and there it turns, to the side where that place opens
//! out. Its light stands round that corner, unseen: it falls on the far
//! wall and the floor at the turn and on the wall across from it, in steps
//! of a third of a halving, and the corner throws the rest of the passage
//! into its shadow; so the light comes round a corner, brightest where it
//! falls, to one side, never nested round the middle, and nothing burns on
//! the card. The way on's own light lies on the passage's first stretch,
//! smoothly and dim, so the card's edges meet the passage's dark end.
//!
//! At the back of a passage the card is paint, lit by the passage's own
//! light and graded as its stone is (`level.rs`): in the colour of this
//! place's stone under the way on's light, the next place's stone only a
//! slight shift, and as light where its light falls as this place's stone,
//! a step up ([`Scene::value`]). In a gate standing free it is plain light
//! in where it leads's colour, kept to the place's masses, and takes this
//! place's fog like the frame round it.
//!
//! [`paint`] is pure: the same scene, the same picture.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The card's side, in texels: square and a power of two, for its mips.
pub const PX: u32 = 64;
/// The display value nothing on the card passes (the masses: one bright
/// thing, and the card is not it).
const MOST: f32 = 0.6;
/// How many texels a unit of the next place's stone covers.
const TEXELS: f32 = 128.0;
/// The passage runs on at least this far before it turns, and turns into
/// a passage this long, which ends in the dark.
const LEAST: f32 = 5.0;
const LONGEST: f32 = 7.0;
const TURN: f32 = 2.0;
/// The turn is this wide (along the passage), at its end.
const OPEN: f32 = 1.2;
/// Its floor's joints are closed from this far on (seen low and far off,
/// they would read as the treads of a stair).
const CLOSED_FROM: f32 = 1.5;
/// The light round the corner, which you do not see: this far past the
/// corner, and this high (of the passage's height).
const LAMP_OUT: f32 = 0.25;
const LAMP_HIGH: f32 = 0.55;
const LAMP_BACK: f32 = 0.6;
/// How the light falls: about `KEY` times its lambert near it, half by
/// `FALL` away, in steps of a third of a halving.
const KEY: f32 = 1.5;
const FALL: f32 = 0.55;
const STEPS: f32 = 3.0;
/// What the lit floor at the turn throws back into the passage's shadow,
/// falling off over this distance.
const BOUNCE: f32 = 0.16;
const BOUNCE_FALL: f32 = 0.7;
/// The haze is this much of the next place's own, takes at most this much
/// of what lies behind it, and lit stone resists it by this share.
const HAZE: f32 = 0.6;
const FOG_MOST: f32 = 0.92;
const FOG_RESIST: f32 = 0.7;
/// The way on's own light stands up in the mouth of the passage, just
/// before the card: the passage's first stretch takes it as the passage
/// does, smoothly (steps seen end on would nest into frames), the floor
/// most, the ceiling least.
const NEAR: f32 = 0.15;
const NEAR_AT: Vec3 = Vec3::new(0.0, 0.85, -0.5);
const NEAR_FALL: f32 = 1.6;
/// The least light anything takes (the dark, never a hole).
const AMBIENT: f32 = 0.05;
/// Ceilings take the light this much less: they lie away from it.
const CEILING: f32 = 0.35;
/// How much of its own colour a stone keeps under the light (a slight
/// shift: the light's colour leads), and how far a texel's grain may lift
/// or sink it from the stone's mean.
const STONE_HUE: f32 = 0.3;
/// As paint in its passage, a slighter shift still: the passage's colour
/// leads.
const PASSAGE_STONE_HUE: f32 = 0.15;
const GRAIN: (f32, f32) = (0.55, 1.5);
/// A dream's light, deepened, so its wash comes through this place's drain.
const DREAM_TINT: f32 = 1.6;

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
    /// Decoded from a PNG (a flat grey if it cannot be).
    pub fn of(png: &[u8], gain: f32) -> Paint {
        let image = crate::textures::embedded(png);
        let size = image.width().min(image.height()).max(1);
        let w = image.width() as usize;
        let data = image.data.unwrap_or_default();
        let texels = (0..size * size)
            .map(|i| {
                let (x, y) = ((i % size) as usize, (i / size) as usize);
                let k = (y * w + x) * 4;
                if k + 2 < data.len() {
                    [data[k], data[k + 1], data[k + 2]].map(|c| c as f32 / 255.0)
                } else {
                    [0.3; 3]
                }
            })
            .collect::<Vec<[f32; 3]>>();
        let n = texels.len().max(1) as f32;
        let mean = texels.iter().map(|&c| lum(Vec3::from(c))).sum::<f32>() / n * gain;
        let colour = texels.iter().map(|&c| Vec3::from(c)).sum::<Vec3>() / n * gain;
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

    /// The same, its thin dark joints closed (the lightest texel of the
    /// three by three about it): a floor seen far off and low through a
    /// gate, whose joints would otherwise read as the treads of a stair.
    fn closed(&self, s: f32, t: f32) -> Vec3 {
        let (x, y) = ((s * TEXELS).floor() as i32, (t * TEXELS).floor() as i32);
        (-1..=1)
            .flat_map(|j| (-1..=1).map(move |i| (i, j)))
            .map(|(i, j)| self.texel(x + i, y + j))
            .fold(Vec3::ZERO, |a, c| if lum(c) > lum(a) { c } else { a })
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
    /// (linear); or, as paint (`lit`), its passage's (sRGB, as its texels
    /// are).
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
    /// How light it is where its light falls: as paint lit by its
    /// passage's own light (`lit`), exactly this ([`lit_value`]), the
    /// passage's stone's a step up; as plain light (a gate standing free),
    /// the display value its brightest light reaches.
    pub value: f32,
    pub lit: bool,
}

/// Paint the glimpse: `PX` square, sRGB, white-based (its material adds
/// nothing).
pub fn paint(scene: &Scene) -> Image {
    let mut texels: Vec<Vec3> = (0..PX)
        .flat_map(|j| (0..PX).map(move |i| (i, j)))
        .map(|(i, j)| texel(scene, i, j))
        .collect();
    if scene.lit {
        // As paint: where its light falls (its lightest twentieth, by its
        // largest channel) it is exactly `value`, whatever the stone and
        // the light it was painted from.
        let k = scene.value / lit_value(&texels).max(1e-4);
        for c in &mut texels {
            let v = *c * k;
            let m = v.max_element();
            *c = if m > 1.0 { v / m } else { v };
        }
    }
    let mut data = Vec::with_capacity((PX * PX * 4) as usize);
    for c in texels {
        for ch in [c.x, c.y, c.z] {
            data.push((ch.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        data.push(255);
    }
    Image::new(
        Extent3d {
            width: PX,
            height: PX,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
}

/// How light a picture is where its light falls: the mean of the largest
/// channel over its lightest twentieth.
pub fn lit_value(texels: &[Vec3]) -> f32 {
    let mut v: Vec<f32> = texels.iter().map(|c| c.max_element()).collect();
    v.sort_by(f32::total_cmp);
    let top = &v[v.len() - (v.len() / 20).max(1)..];
    top.iter().sum::<f32>() / top.len() as f32
}

fn lum(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Where a ray `eye + dir * t` (past `t0`) first meets the inside of a
/// box `lo..hi`, and that face's normal (into the box).
fn inside(eye: Vec3, dir: Vec3, t0: f32, lo: Vec3, hi: Vec3) -> (f32, Vec3) {
    let mut best = (f32::MAX, Vec3::NEG_Z);
    for axis in 0..3 {
        if dir[axis].abs() < 1e-6 {
            continue;
        }
        for (plane, n) in [(lo[axis], 1.0), (hi[axis], -1.0)] {
            let t = (plane - eye[axis]) / dir[axis];
            if t <= t0 + 1e-4 || t >= best.0 {
                continue;
            }
            let p = eye + dir * t;
            let e = Vec3::splat(1e-3);
            if p.cmpge(lo - e).all() && p.cmple(hi + e).all() {
                let mut normal = Vec3::ZERO;
                normal[axis] = n;
                best = (t, normal);
            }
        }
    }
    best
}

/// Where a ray through the card meets the passage beyond it: the distance
/// along it, the point, and the face's normal (into the passage). The
/// passage runs `len` on, `half` either side and `high` up, and at its end
/// turns `side`ward into a passage as wide, which ends `TURN` on.
fn trace(
    eye: Vec3,
    dir: Vec3,
    start: f32,
    half: f32,
    high: f32,
    len: f32,
    side: f32,
) -> (f32, Vec3, Vec3) {
    let (t, normal) = inside(
        eye,
        dir,
        start,
        Vec3::new(-half, 0.0, 0.0),
        Vec3::new(half, high, len),
    );
    let p = eye + dir * t.min(1e3);
    let turn = (len - OPEN).max(0.0);
    if normal.x * side < -0.5 && p.z >= turn - 1e-4 {
        // Through the turn.
        let (x0, x1) = if side > 0.0 {
            (half, half + TURN)
        } else {
            (-half - TURN, -half)
        };
        let (t2, n2) = inside(
            eye,
            dir,
            t,
            Vec3::new(x0, 0.0, turn),
            Vec3::new(x1, high, len),
        );
        return (t2, eye + dir * t2.min(1e3), n2);
    }
    (t, p, normal)
}

/// One texel's display colour (sRGB).
fn texel(s: &Scene, i: u32, j: u32) -> Vec3 {
    let (half_card, mid) = s.card;
    // The card point: u across, y up, at the card (d = 0 here).
    let u = -half_card + (i as f32 + 0.5) / PX as f32 * 2.0 * half_card;
    let y = mid + half_card - (j as f32 + 0.5) / PX as f32 * 2.0 * half_card;
    let eye = Vec3::new(0.0, s.eye, -s.back);
    let dir = (Vec3::new(u, y, 0.0) - eye).normalize();
    let half = s.half.max(0.05);
    let high = s.height.max(0.2);
    let len = (s.len.clamp(1, 5) as f32).clamp(LEAST, LONGEST);
    let side = if s.side < 0.0 { -1.0 } else { 1.0 };
    let start = if dir.z.abs() > 1e-6 {
        -eye.z / dir.z
    } else {
        0.0
    };
    let (t, p, normal) = trace(eye, dir, start, half, high, len, side);
    let (paint, mean) = if normal.y > 0.5 && p.z > CLOSED_FROM {
        (s.ground.closed(p.x, p.z), s.ground.mean)
    } else if normal.y > 0.5 {
        (s.ground.at(p.x, p.z), s.ground.mean)
    } else if normal.y < -0.5 {
        (s.ceiling.at(p.x, p.z), s.ceiling.mean)
    } else if normal.x.abs() > 0.5 {
        (s.wall.at(p.z, 1.0 - p.y), s.wall.mean)
    } else {
        (s.wall.at(p.x + 0.5, 1.0 - p.y), s.wall.mean)
    };
    // The light round the corner, unseen; the corner shades the passage
    // short of the turn from it.
    let turn = (len - OPEN).max(0.0);
    let lamp = Vec3::new(side * (half + LAMP_OUT), high * LAMP_HIGH, len - LAMP_BACK);
    let to = lamp - p;
    let d = to.length().max(1e-3);
    let shaded = p.x * side < half - 1e-3 && {
        let s_at = (side * half - p.x) / (lamp.x - p.x);
        p.z + s_at * (lamp.z - p.z) < turn - 1e-3
    };
    let key = if shaded {
        0.0
    } else {
        KEY * normal.dot(to / d).max(0.0) / (1.0 + (d / FALL).powi(2))
    };
    // What the lit floor at the turn throws back.
    let corner = Vec3::new(side * half, 0.0, len - LAMP_BACK);
    let bounce = BOUNCE * (-p.distance(corner) / BOUNCE_FALL).exp();
    // The round-the-corner light in steps, a third of a halving each.
    let key = (key + bounce).min(1.0);
    let key = if key > 1e-3 {
        ((key.log2() * STEPS).floor() / STEPS).exp2()
    } else {
        0.0
    };
    // The way on's own light on the passage's first stretch.
    let at = Vec3::new(NEAR_AT.x, high * NEAR_AT.y, NEAR_AT.z);
    let to_near = at - p;
    let dn = to_near.length().max(1e-3);
    let near = NEAR * normal.dot(to_near / dn).max(0.0) / (1.0 + (dn / NEAR_FALL).powi(2));
    let light = (key + near + AMBIENT).min(1.0) * if normal.y < -0.5 { CEILING } else { 1.0 };
    // Every surface in the light's colour, its own stone's only a slight
    // shift; its grain as painted, about the stone's mean.
    let tint = if s.lit {
        s.light
    } else if s.glows {
        let t = crate::arch::saturate(s.light, DREAM_TINT);
        t / t.max_element().max(1e-6)
    } else {
        s.light.lerp(Vec3::ONE, 0.1)
    };
    let l = lum(paint).max(1e-3);
    let hue = Vec3::ONE.lerp(paint / l, if s.lit { PASSAGE_STONE_HUE } else { STONE_HUE });
    let grain = (l / mean.max(0.02)).clamp(GRAIN.0, GRAIN.1);
    let most = if s.lit { 1.0 } else { MOST };
    let lit = hue * tint * (s.value.min(most) * light * grain);
    // Haze with distance, toward the next place's own dark; lit stone
    // resists it.
    let depth = (t - start).max(0.0);
    let fog =
        (1.0 - (-(s.haze * HAZE * depth).powi(2)).exp()).min(FOG_MOST) * (1.0 - FOG_RESIST * light);
    let dark = if s.lit {
        // As paint in its passage, the dark takes the passage's colour.
        tint * lum(s.fog)
    } else if s.glows {
        s.fog.lerp(s.light * 0.3, 0.5)
    } else {
        s.fog
    };
    let c = lit.lerp(dark.min(Vec3::splat(0.16)), fog);
    // Kept to the masses, scaled by its largest channel, never clipped one
    // by one.
    let c = c.max(Vec3::ZERO);
    let m = c.max_element();
    if m > most { c * (most / m) } else { c }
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
        }
    }

    fn texels(s: &Scene) -> Vec<Vec3> {
        (0..PX)
            .flat_map(|j| (0..PX).map(move |i| (i, j)))
            .map(|(i, j)| texel(s, i, j))
            .collect()
    }

    #[test]
    fn a_glimpse_keeps_its_value_masses() {
        let s = scene();
        for c in texels(&s) {
            assert!(c.max_element() <= s.value + 1e-4, "{c}");
            assert!(c.min_element() >= 0.0);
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

    #[test]
    fn a_glimpse_is_the_same_twice_and_square() {
        let s = scene();
        let (a, b) = (paint(&s), paint(&s));
        assert_eq!(a.data, b.data);
        assert_eq!((a.width(), a.height()), (PX, PX));
        assert!(PX.is_power_of_two());
    }
}
