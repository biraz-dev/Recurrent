//! The glimpse in an arch: a picture of the next place, painted once per
//! floor on the CPU from that place's own paint, haze and light (rendering
//! the next floor into the arch would cost too much on WebGL2 and phones).
//!
//! It shows a short corridor of the next place's stone, as long as the
//! line you will look down when you arrive there, seen from where you
//! stand before the arch, so its floor runs on from the passage's without
//! a kink; at its end burns its light, in its colour, in hard bands (no
//! dither: the card's texels do not land on the canvas's pixels one for
//! one, and a dither on them would crawl). Its values keep to the place's
//! masses: a light end no brighter than 0.45, broad areas under 0.16, the
//! rest near black; and it melts into the next place's haze toward its far
//! end. The card takes this place's fog like the frame round it; only the
//! light's small core (`arch.rs`) is fog-free.
//!
//! [`paint`] is pure: the same scene, the same picture.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The card's side, in texels: square and a power of two, for its mips.
pub const PX: u32 = 64;
/// How the light falls along the corridor: whole within the first
/// distance (in cells), then each band a step darker, then near dark.
const BANDS: [(f32, f32); 4] = [(0.9, 1.0), (1.8, 0.55), (2.7, 0.3), (f32::MAX, 0.12)];
/// The way on's own light stands just before the card: the corridor's
/// first stretch is lit by it as the passage is, in bands, so the picture
/// runs on from the passage's lit stone.
const NEAR_BANDS: [(f32, f32); 3] = [(0.5, 0.6), (1.0, 0.35), (1.6, 0.18)];
/// The display value of the brightest band, at most.
const BRIGHTEST: f32 = 0.45;
/// How many texels a unit of the next place's stone covers.
const TEXELS: f32 = 128.0;
/// A stone this light (its paint's luminance) takes a band's whole value.
const MID_STONE: f32 = 0.5;
/// How much deeper a lit texel's colour is painted than the stone and the
/// light give it (the card loses some to this place's drain), and a
/// dream's light deeper still.
const LIT_CHROMA: f32 = 1.2;
const DREAM_TINT: f32 = 1.6;

/// A surface's paint, decoded: its texels as sRGB, and its size.
#[derive(Clone, Debug, Default)]
pub struct Paint {
    pub size: u32,
    pub texels: Vec<[f32; 3]>,
    /// The place's gain on it.
    pub gain: f32,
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
            .collect();
        Paint { size, texels, gain }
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
        let lum = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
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

/// One texel's display colour (sRGB).
fn texel(s: &Scene, i: u32, j: u32) -> Vec3 {
    let (half_card, mid) = s.card;
    // The card point: u across, y up, at the card (d = 0 here).
    let u = -half_card + (i as f32 + 0.5) / PX as f32 * 2.0 * half_card;
    let y = mid + half_card - (j as f32 + 0.5) / PX as f32 * 2.0 * half_card;
    let eye = Vec3::new(0.0, s.eye, -s.back);
    let dir = (Vec3::new(u, y, 0.0) - eye).normalize();
    let len = s.len.clamp(1, 5) as f32;
    // March into a corridor as wide and tall as the opening, `len` long.
    let t_of = |plane: f32, o: f32, d: f32| {
        if d.abs() > 1e-6 {
            (plane - o) / d
        } else {
            f32::MAX
        }
    };
    let candidates = [
        (t_of(0.0, eye.y, dir.y), 0),
        (t_of(s.height, eye.y, dir.y), 1),
        (t_of(-s.half, eye.x, dir.x), 2),
        (t_of(s.half, eye.x, dir.x), 2),
        (t_of(len, eye.z, dir.z), 3),
    ];
    let start = t_of(0.0, eye.z, dir.z);
    let (t, kind) = candidates
        .into_iter()
        .filter(|&(t, _)| t > start - 1e-4 && t.is_finite())
        .filter(|&(t, _)| {
            let p = eye + dir * t;
            p.z >= -1e-3
                && p.z <= len + 1e-3
                && p.y >= -1e-3
                && p.y <= s.height + 1e-3
                && p.x.abs() <= s.half + 1e-3
        })
        .fold((f32::MAX, 3), |a, b| if b.0 < a.0 { b } else { a });
    let p = eye + dir * t.min(1e3);
    let paint = match kind {
        0 => s.ground.closed(p.x, p.z),
        1 => s.ceiling.at(p.x, p.z),
        2 => s.wall.at(p.z, 1.0 - p.y),
        _ => s.wall.at(p.x + 0.5, 1.0 - p.y),
    };
    // Light in hard bands from the light at the corridor's end.
    let light_at = Vec3::new(0.0, s.height * 0.55, len);
    let dist = p.distance(light_at);
    let band = BANDS.iter().find(|(r, _)| dist <= *r).map_or(0.12, |b| b.1);
    let near = NEAR_BANDS
        .iter()
        .find(|(r, _)| p.z.max(0.0) <= *r)
        .map_or(0.0, |b| b.1);
    let band = band.max(near);
    // The ceiling and the far end's top fall away first.
    let lum = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let stone = paint / lum(paint).max(0.05);
    // A mid stone at the light reaches the brightest band; once only (the
    // card takes this place's fog and drain over it as well).
    let value = BRIGHTEST * band * (lum(paint) / MID_STONE).clamp(0.3, 1.0);
    // Lit in where it leads's colour; into a dream, deepened, so its wash
    // comes through this place's drain.
    let tint = if s.glows {
        let t = crate::arch::saturate(s.light, DREAM_TINT);
        t / t.max_element().max(1e-6)
    } else {
        s.light.lerp(Vec3::ONE, 0.1)
    };
    let lit = crate::arch::saturate((stone * value).lerp(stone * value * tint, 0.9), LIT_CHROMA);
    // Haze toward the next place's own: thick by the far end, but the
    // light's own bands keep through it, so a lit end shows its colour at
    // the end of a long line.
    let depth = p.z.max(0.0);
    let fog = (1.0 - (-(s.haze * depth).powi(2)).exp()) * (1.0 - band.min(1.0));
    let far = if s.glows {
        s.fog.lerp(s.light * 0.3, 0.5)
    } else {
        s.fog
    };
    let c = lit.lerp(far.min(Vec3::splat(0.16)), fog.clamp(0.0, 0.85));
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

    #[test]
    fn a_glimpse_is_the_same_twice_and_square() {
        let s = scene();
        let (a, b) = (paint(&s), paint(&s));
        assert_eq!(a.data, b.data);
        assert_eq!((a.width(), a.height()), (PX, PX));
        assert!(PX.is_power_of_two());
    }
}
