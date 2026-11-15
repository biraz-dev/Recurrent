//! The glimpse in an arch: a picture of the next place, painted once per
//! floor on the CPU from that place's own paint, haze and light (rendering
//! the next floor into the arch would cost too much on WebGL2 and phones).
//!
//! It is a view on, not a picture of a light: past the passage the way
//! opens into a hall of the next place's stone, seen from where you stand
//! before the arch, so its floor runs on from the passage's without a kink
//! as far as the line you will look down when you arrive there, to the
//! wall that ends it. The hall is wider and taller than the opening, so
//! what shows through it is floor going away to a far wall, never a box
//! nested in a box. A light you do not see stands off to one side, up near
//! the roof: its pool lies on the floor and the far wall takes it, brightest
//! on its side, and the air about it takes its colour; the rest stays in
//! the place's dark. The light falls off smoothly (no bands, which seen end
//! on would nest into frames), and every surface takes it in the next
//! place's colour, its own stone's colour only a slight shift; its values
//! keep to the place's masses: no brighter than 0.45, broad areas under
//! 0.16, the rest dark. The card takes this place's fog like the frame
//! round it, and nothing burns on it.
//!
//! [`paint`] is pure: the same scene, the same picture.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The card's side, in texels: square and a power of two, for its mips.
pub const PX: u32 = 64;
/// The display value of the brightest light, at most.
const BRIGHTEST: f32 = 0.45;
/// How many texels a unit of the next place's stone covers.
const TEXELS: f32 = 128.0;
/// The hall: half its width, its height, and how far its far wall stands
/// past the line's end (and at least how far from the card).
const HALL_HALF: f32 = 2.5;
const HALL_HIGH: f32 = 1.0;
const HALL_PAST: f32 = 1.0;
const HALL_LEAST: f32 = 4.0;
/// Its floor's joints are closed from this far on (seen low and far off,
/// they would read as the treads of a stair).
const CLOSED_FROM: f32 = 1.5;
/// The light in it, which you do not see: this far to one side, this high,
/// and this far before the far wall.
const LAMP: Vec3 = Vec3::new(0.6, 0.4, 1.4);
/// How the light falls: about `KEY` times its lambert near it, half by
/// `FALL` away, and so on smoothly.
const KEY: f32 = 4.5;
const FALL: f32 = 1.0;
/// The air round the light takes its colour, to this value (display),
/// falling off over this distance.
const AIR: f32 = 0.3;
const AIR_FALL: f32 = 0.9;
/// The haze is this much of the next place's own (its far wall stands
/// further off than its lines run), and takes at most this much of what
/// lies behind it.
const HAZE: f32 = 0.6;
const FOG_MOST: f32 = 0.95;
/// The way on's own light stands just before the card: the passage's
/// first stretch is lit by it as the passage is, falling smoothly away.
const NEAR: f32 = 0.12;
const NEAR_FALL: f32 = 1.4;
/// The least light anything takes (the dark, never a hole).
const AMBIENT: f32 = 0.07;
/// Ceilings take the light this much less: they lie away from it.
const CEILING: f32 = 0.3;
/// How much of its own colour a stone keeps under the next place's light
/// (a slight shift: the light's colour leads), and how far a texel's grain
/// may lift or sink it from the stone's mean.
const STONE_HUE: f32 = 0.3;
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
    /// Its texels' mean luminance, the gain taken in.
    pub mean: f32,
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
        let mean = texels.iter().map(|&c| lum(Vec3::from(c))).sum::<f32>()
            / texels.len().max(1) as f32
            * gain;
        Paint {
            size,
            texels,
            gain,
            mean,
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
    /// Where it leads's light (linear, largest channel 1).
    pub light: Vec3,
    /// The line you look down on arriving there, in cells (1 to 5).
    pub len: u8,
    /// The opening's height; and how high the eye stands, and how far
    /// before the card (along the way in).
    pub height: f32,
    pub eye: f32,
    pub back: f32,
    /// The card's square: half its side, and its middle's height.
    pub card: (f32, f32),
    /// The dreams' far ends lean toward their light, not into the dark.
    pub glows: bool,
    /// Which side of the line the room's light stands (1: right, -1: left).
    pub side: f32,
}

/// Paint the glimpse: `PX` square, sRGB, white-based (its material adds
/// nothing).
pub fn paint(scene: &Scene) -> Image {
    let mut data = Vec::with_capacity((PX * PX * 4) as usize);
    for j in 0..PX {
        for i in 0..PX {
            let c = texel(scene, i, j);
            for ch in [c.x, c.y, c.z] {
                data.push((ch.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            data.push(255);
        }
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

/// One texel's display colour (sRGB).
fn texel(s: &Scene, i: u32, j: u32) -> Vec3 {
    let (half_card, mid) = s.card;
    // The card point: u across, y up, at the card (d = 0 here).
    let u = -half_card + (i as f32 + 0.5) / PX as f32 * 2.0 * half_card;
    let y = mid + half_card - (j as f32 + 0.5) / PX as f32 * 2.0 * half_card;
    let eye = Vec3::new(0.0, s.eye, -s.back);
    let dir = (Vec3::new(u, y, 0.0) - eye).normalize();
    let len = s.len.clamp(1, 5) as f32;
    let side = if s.side < 0.0 { -1.0 } else { 1.0 };
    let start = if dir.z.abs() > 1e-6 {
        -eye.z / dir.z
    } else {
        0.0
    };
    // Into the hall, to the wall that ends the line.
    let far_wall = (len + HALL_PAST).max(HALL_LEAST);
    let (t, normal) = inside(
        eye,
        dir,
        start,
        Vec3::new(-HALL_HALF, 0.0, 0.0),
        Vec3::new(HALL_HALF, HALL_HIGH.max(s.height), far_wall),
    );
    let p = eye + dir * t.min(1e3);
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
    // Its light: lambert, falling off smoothly.
    let lamp = Vec3::new(side * LAMP.x, LAMP.y, far_wall - LAMP.z);
    let to = lamp - p;
    let d = to.length().max(1e-3);
    let key = (KEY * normal.dot(to / d).max(0.0) / (1.0 + (d / FALL).powi(2))).min(1.0);
    // The way on's own light on the passage's first stretch.
    let near = NEAR * (-p.z.max(0.0) / NEAR_FALL).exp();
    let light = (key + near + AMBIENT) * if normal.y < -0.5 { CEILING } else { 1.0 };
    // Every surface in where it leads's colour, its own stone's only a
    // slight shift; its grain as painted, about the stone's mean.
    let tint = if s.glows {
        let t = crate::arch::saturate(s.light, DREAM_TINT);
        t / t.max_element().max(1e-6)
    } else {
        s.light.lerp(Vec3::ONE, 0.1)
    };
    let l = lum(paint).max(1e-3);
    let hue = Vec3::ONE.lerp(paint / l, STONE_HUE);
    let grain = (l / mean.max(0.02)).clamp(GRAIN.0, GRAIN.1);
    let lit = hue * tint * (BRIGHTEST * light.min(1.0) * grain);
    // Haze with distance: the next place's own, dark, but lit in the
    // light's colour about the light.
    let depth = (t - start).max(0.0);
    let fog = (1.0 - (-(s.haze * HAZE * depth).powi(2)).exp()).min(FOG_MOST);
    let dark = if s.glows {
        s.fog.lerp(s.light * 0.3, 0.5)
    } else {
        s.fog
    };
    let glow = (-(p.distance(lamp) / AIR_FALL).powi(2)).exp();
    let air = dark.min(Vec3::splat(0.16)).lerp(tint * AIR, glow);
    let c = lit.lerp(air, fog);
    // Kept to the masses, scaled by its largest channel, never clipped one
    // by one.
    let c = c.max(Vec3::ZERO);
    let m = c.max_element();
    if m > BRIGHTEST {
        c * (BRIGHTEST / m)
    } else {
        c
    }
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
        };
        Scene {
            wall: flat(0.5),
            ground: flat(0.4),
            ceiling: flat(0.3),
            fog: Vec3::new(0.05, 0.04, 0.06),
            haze: 0.3,
            light: Vec3::new(1.0, 0.6, 0.2),
            len: 4,
            height: 0.75,
            eye: 0.5,
            back: 2.6,
            card: (0.4, 0.375),
            glows: false,
            side: 1.0,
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
            assert!(c.max_element() <= BRIGHTEST + 1e-4, "{c}");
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
