//! The arches' geometry: every area's way on, and the sealed arch you
//! arrive through, built from the place's own wall and members so that
//! they join their walls as a mason would have built them.
//!
//! An arch is cut from its wall: the wall's face is holed by the frame's
//! outer rectangle (`depth::Bays::hole`), and round the members the wall
//! goes on as itself (the spandrels, flush with the face, coloured and
//! mapped as the wall is, so no seam shows where the hole was cut). The
//! members stand proud of the wall by the place's pilaster depth, in the
//! place's own member surface and rib form (`depth::way_style`): jambs on
//! plinths, a head of voussoirs springing from capitals with a keystone, a
//! lintel slab, a timber post-and-beam with knee braces. Their feet, inner
//! corners and undersides are baked dark; each block is a value step from
//! its neighbours. Behind, a short passage of the place's own walls runs
//! back into the rock along the opening's own outline, and ends on the
//! glimpse of the next place (`glimpse.rs`), which closes it.
//!
//! The way on's light (`rig::Kind::Arch`) stands in the opening, so one
//! light falls across frame, walls and floor alike.
//!
//! Units: a cell is 1 across, walls 1 tall. Every arch is described in its
//! own plane: `u` across (right as you face it), `y` up, `d` into the rock
//! from the wall's face (toward you is negative).

use bevy::prelude::*;
use zrpg_core::GridPos;

use crate::depth::{Surface, WayForm, WayStyle};
use crate::level::{QuadBuilder, WALL_HEIGHT, roll};

/// Salts for the arches' rolls (the props' stop below 260).
const SALT_WAY: u64 = 300;
/// How deep the passage behind an arch runs into its rock, from the wall's
/// face: its glimpse stands there, short of the rock cell's far edge.
pub(crate) const PASSAGE: f32 = 0.85;
/// The frame's top, just under the cornice (which starts at 0.86).
pub(crate) const TOP: f32 = 0.85;
/// How deep the sealed arch you arrive through is set back.
pub(crate) const SEAL: f32 = 0.06;
/// The sill across an opening: how deep and how high.
const SILL_DEPTH: f32 = 0.12;
const SILL_HEIGHT: f32 = 0.012;
/// How the members are baked, over the wall's own light where they stand
/// (so light falls across wall and member alike, a value step apart): a
/// front a step lighter than its sides, its foot in contact shade, an
/// underside darker still.
const FRONT: [f32; 3] = [0.72, 1.0, 0.9];
const RETURN: f32 = 0.8;
const SOFFIT: f32 = 0.62;
const PLINTH: f32 = 0.1;
const PLINTH_PROUD: f32 = 0.01;
const CAPITAL_TALL: f32 = 0.045;
const CAPITAL_PROUD: f32 = 0.014;
/// A block's value step from its neighbours.
const STEPS: [f32; 3] = [0.94, 1.0, 1.06];
/// The passage: over the wall's own light at the arch, falling from its
/// mouth into the dark toward the glimpse (never brighter than the stone
/// round the arch, so the glimpse's lit end is the brightest thing in the
/// opening), its foot darker where it meets the floor.
const PASSAGE_LIGHT: [f32; 2] = [0.45, 0.18];
const PASSAGE_FOOT: f32 = 0.6;
/// The seal behind an arrival arch, darker toward its foot.
const SEAL_LIGHT: [f32; 2] = [0.3, 0.4];
/// A grand arch (a stage's into a dream): its springing this much higher,
/// framed by pilasters this wide, beside its jambs, from the floor to the
/// ceiling and standing this much prouder than the frame; a glow, in the
/// light of where it leads, only on its key block's underside, inside the
/// lit opening.
const GRAND_RISE: f32 = 0.12;
const GRAND_PILASTER: f32 = 0.08;
const GRAND_PILASTER_PROUD: f32 = 0.015;
const GRAND_GLOW: f32 = 0.2;
/// A toothed head is only this deep: behind it the passage's vault runs on
/// flat, at the springing, so the teeth never carry on back into the rock.
const HEAD_DEPTH: f32 = 0.08;

/// The mark every arch carries, the same in every place: a small open ring
/// (a circle with a gap at its foot) cut into the face of its key member
/// (the keystone, the slab, the beam), in the member's own texels. Its
/// texels are the kits' (128 to a cell); the ring's groove runs this many
/// of them from its middle, which lies on a texel's corner, and opens
/// this far either side of straight down (radians).
pub(crate) const MARK_TEXEL: f32 = 1.0 / 128.0;
pub(crate) const MARK_RADIUS: f32 = 3.0;
pub(crate) const MARK_GAP: f32 = 0.36;
/// The place's light falls in steps, three to a halving: a step.
pub(crate) const LIGHT_STEP: f32 = 0.7937;
/// The groove is cut two steps into the stone round it: from across a
/// room only wear, but plain to whoever stands at the arch (within a step
/// it was cut so shallow no one saw it at all). Where the arch's own light,
/// from beyond and below, rakes it, the lip over each cut catches that
/// light (the down-turned wall of the groove, which faces it).
pub(crate) const MARK_GROOVE: f32 = 0.64;
pub(crate) const MARK_RAKE: f32 = 1.9;
const _: () = assert!(MARK_GROOVE >= LIGHT_STEP * LIGHT_STEP && MARK_GROOVE < 1.0);
/// The cut lies this hair before its member's face (where its texels are
/// the face's own), so it never flickers against it.
const MARK_LIFT: f32 = 0.0015;

/// How a texel of the mark is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cut {
    /// In the groove.
    Groove,
    /// The lip just above the groove, where the light from below rakes it.
    Lip,
}

/// The mark's texels: each texel's middle (from the ring's middle, in
/// texels) and how it is cut. Only where the arch's own light rakes it
/// (`raked`) does a lip catch the light; elsewhere it is the groove alone.
pub(crate) fn mark_texels(raked: bool) -> Vec<(Vec2, Cut)> {
    let groove = |c: Vec2| {
        let r = c.length();
        let from_foot = (-c.y / r.max(1e-6)).clamp(-1.0, 1.0).acos();
        (r - MARK_RADIUS).abs() < 0.5 && from_foot > MARK_GAP
    };
    let n = (MARK_RADIUS + 2.0).ceil() as i32;
    let mut out = Vec::new();
    for j in -n..n {
        for i in -n..n {
            let c = Vec2::new(i as f32 + 0.5, j as f32 + 0.5);
            if groove(c) {
                out.push((c, Cut::Groove));
            } else if raked && groove(c - Vec2::Y) {
                out.push((c, Cut::Lip));
            }
        }
    }
    out
}

/// The head piece that is the arch's key member: the one spanning its
/// middle (its keystone, where it has one).
pub(crate) fn key_piece(o: &Opening) -> usize {
    o.keystone.unwrap_or_else(|| {
        o.head
            .windows(2)
            .position(|w| w[0].0.x <= 1e-4 && w[1].0.x >= -1e-4)
            .unwrap_or(o.head.len().saturating_sub(2) / 2)
    })
}

/// Where the mark's middle lies on its key member: over the arch's middle,
/// half way between the head's underside and its top there (over the
/// ring's whole width, so it stays on the stone).
pub(crate) fn mark_centre(o: &Opening) -> Vec2 {
    let reach = (MARK_RADIUS + 1.0) * MARK_TEXEL;
    let at = |line: &dyn Fn(&(Vec2, Vec2)) -> Vec2, x: f32| -> f32 {
        o.head
            .windows(2)
            .find_map(|w| {
                let (a, b) = (line(&w[0]), line(&w[1]));
                let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
                (x >= lo - 1e-5 && x <= hi + 1e-5).then(|| {
                    let t = if (b.x - a.x).abs() < 1e-6 {
                        0.5
                    } else {
                        (x - a.x) / (b.x - a.x)
                    };
                    a.y + (b.y - a.y) * t
                })
            })
            .unwrap_or(o.crown)
    };
    let xs = [-reach, -reach * 0.5, 0.0, reach * 0.5, reach];
    let under = xs.iter().map(|&x| at(&|p| p.0, x)).fold(f32::MIN, f32::max);
    let over = xs.iter().map(|&x| at(&|p| p.1, x)).fold(f32::MAX, f32::min);
    Vec2::new(0.0, (under + over) * 0.5)
}

/// Cut the mark about `centre` into a member's front, `d` deep in the
/// arch's plane `p` and facing `toward`: `corners` the front's outline
/// (its lower edge left to right, then its upper edge right to left),
/// `uvs` their texture coordinates, `color` the stone's light at a point
/// of it. Each texel of the mark is a square of the front's own texels,
/// its light the stone's, cut.
#[allow(clippy::too_many_arguments)]
fn cut_mark(
    into: &mut QuadBuilder,
    p: &Plane,
    d: f32,
    corners: [Vec2; 4],
    uvs: [[f32; 2]; 4],
    color: &dyn Fn(Vec2) -> [f32; 4],
    centre: Vec2,
    raked: bool,
    toward: Vec3,
) {
    // The front's texture coordinates, as its face is drawn: two
    // triangles about its diagonal from its first corner to its third,
    // each mapped flat, so every texel of the mark is the texel of the face
    // under it.
    let in_tri = |v: Vec2, [a, b, c]: [usize; 3]| {
        let (e1, e2, w) = (
            corners[b] - corners[a],
            corners[c] - corners[a],
            v - corners[a],
        );
        let det = e1.x * e2.y - e1.y * e2.x;
        if det.abs() < 1e-12 {
            return None;
        }
        let s = (w.x * e2.y - w.y * e2.x) / det;
        let t = (e1.x * w.y - e1.y * w.x) / det;
        let at = |k: usize| uvs[a][k] + s * (uvs[b][k] - uvs[a][k]) + t * (uvs[c][k] - uvs[a][k]);
        Some(((s.min(t).min(1.0 - s - t)), [at(0), at(1)]))
    };
    let uv = |v: Vec2| {
        // The triangle it lies in (or nearest inside, on its diagonal).
        let lower = in_tri(v, [0, 1, 2]);
        let upper = in_tri(v, [0, 2, 3]);
        match (lower, upper) {
            (Some(l), Some(u)) => {
                if l.0 >= u.0 {
                    l.1
                } else {
                    u.1
                }
            }
            (Some(l), None) => l.1,
            (None, Some(u)) => u.1,
            (None, None) => uvs[0],
        }
    };
    for (c, cut) in mark_texels(raked) {
        let k = match cut {
            Cut::Groove => MARK_GROOVE,
            Cut::Lip => MARK_RAKE,
        };
        let at = |x: f32, y: f32| centre + (c + Vec2::new(x, y)) * MARK_TEXEL;
        let pts = [at(-0.5, -0.5), at(0.5, -0.5), at(0.5, 0.5), at(-0.5, 0.5)];
        face(
            into,
            pts.map(|v| p.at(v.x, v.y, d - MARK_LIFT)),
            pts.map(uv),
            pts.map(|v| shaded(color(v), k)),
            toward,
        );
    }
}

/// The opening and its frame, in the arch's plane.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Opening {
    /// Half the opening's width at the floor, and where the jambs end.
    pub half: f32,
    pub head_half: f32,
    pub jamb_top: f32,
    /// The jambs' outer edge, and the hole the frame needs in its wall
    /// (wider where a lintel or beam overhangs them).
    pub outer: f32,
    pub hole: f32,
    pub top: f32,
    pub crown: f32,
    /// The head, from left to right: each point of its underside, paired
    /// with the point of its top (or back) above it.
    pub head: Vec<(Vec2, Vec2)>,
    /// Which piece of the head is its keystone, standing a little prouder.
    pub keystone: Option<usize>,
    /// How many head pieces make one block (voussoir, slab).
    pub per_block: usize,
    /// Timber: knee braces fill the opening's top corners.
    pub braces: bool,
    pub grand: bool,
    /// A grand arch's pilasters: from this far across to this far, beside
    /// its jambs, from the floor to the ceiling.
    pub pilaster: Option<(f32, f32)>,
    /// A toothed head's passage is vaulted flat at this height behind it.
    pub vault: Option<f32>,
}

impl Opening {
    /// The opening's outline: up its left jamb, across under its head, down
    /// its right jamb (the passage behind follows it, and the glimpse
    /// closes it).
    pub fn outline(&self) -> Vec<Vec2> {
        let mut pts = vec![Vec2::new(-self.half, 0.0)];
        if self.braces {
            // Chamfered by the knee braces in its top corners.
            let (h, t) = (self.half, self.jamb_top);
            pts.extend([
                Vec2::new(-h, 0.56),
                Vec2::new(-h + 0.16, t),
                Vec2::new(h - 0.16, t),
                Vec2::new(h, 0.56),
            ]);
        } else {
            // The underside of the head, where it spans the opening (a
            // slab's ends rest on its jambs).
            pts.extend(
                self.head
                    .iter()
                    .map(|(i, _)| *i)
                    .filter(|i| i.x.abs() <= self.head_half + 1e-4),
            );
        }
        pts.push(Vec2::new(self.half, 0.0));
        pts
    }

    /// The highest point of the opening.
    pub fn height(&self) -> f32 {
        self.outline().iter().map(|v| v.y).fold(0.0, f32::max)
    }

    /// The passage's outline behind the head: the opening's, or flat at
    /// its vault behind a toothed head.
    pub fn passage_outline(&self) -> Vec<Vec2> {
        match self.vault {
            Some(h) => vec![
                Vec2::new(-self.half, 0.0),
                Vec2::new(-self.half, h),
                Vec2::new(self.half, h),
                Vec2::new(self.half, 0.0),
            ],
            None => self.outline(),
        }
    }

    /// The highest point of the passage (and of the glimpse closing it).
    pub fn passage_height(&self) -> f32 {
        self.passage_outline()
            .iter()
            .map(|v| v.y)
            .fold(0.0, f32::max)
    }
}

/// An arch's opening and frame, for a place's way `style`: a stage's into
/// a dream is `grand`. Rough and toothed heads are rolled for `cell`.
pub(crate) fn opening(style: &WayStyle, grand: bool, seed: u64, cell: GridPos) -> Opening {
    let k = |salt: u64| roll(seed, cell, SALT_WAY + salt) * 2.0 - 1.0;
    let rise = if grand { GRAND_RISE } else { 0.0 };
    let half = 0.3;
    let w = 0.09;
    let mut o = Opening {
        half,
        head_half: half,
        jamb_top: 0.45 + rise,
        outer: half + w,
        hole: half + w,
        top: TOP,
        crown: 0.75 + rise,
        head: Vec::new(),
        keystone: None,
        per_block: 1,
        braces: false,
        grand,
        pilaster: None,
        vault: None,
    };
    // A round head: `n` voussoirs on a circle about the springing, the
    // underside of radius `r`, the top `w` beyond it.
    let arc = |o: &mut Opening, n: usize, jitter: &dyn Fn(usize) -> f32| {
        let (r, spring) = (o.half, o.jamb_top);
        o.head = (0..=n)
            .map(|i| {
                let a = std::f32::consts::PI * (1.0 - i as f32 / n as f32);
                let j = if i == 0 || i == n { 0.0 } else { jitter(i) };
                let dir = Vec2::new(a.cos(), a.sin());
                let inner = Vec2::new(0.0, spring) + dir * (r + j);
                let outer = Vec2::new(0.0, spring) + dir * (r + w + j * 0.5);
                (inner, outer)
            })
            .collect();
        o.keystone = (n % 2 == 1).then_some(n / 2);
    };
    match style.form {
        WayForm::Round => arc(&mut o, 9, &|_| 0.0),
        WayForm::Rough => {
            // Ragged: its head sags and lumps, never the same twice.
            o.jamb_top = 0.42 + rise;
            arc(&mut o, 7, &|i| 0.035 * k(i as u64));
            for (inner, outer) in &mut o.head {
                inner.y = o.jamb_top + (inner.y - o.jamb_top) * 0.75;
                outer.y = o.jamb_top + (outer.y - o.jamb_top) * 0.8;
            }
            o.keystone = None;
        }
        WayForm::Pointed => {
            // Two arcs, each centred 0.12 past the middle, meeting in a point.
            let (r, c): (f32, f32) = (0.42, 0.12);
            o.jamb_top = 0.40 + rise;
            let spring = o.jamb_top;
            let top = (r * r - c * c).sqrt();
            // The left arc is centred right of the middle: from the
            // springing (angle pi) to the apex over the middle.
            let a_end = (-c / r).acos();
            let n = 4;
            let left_at = |i: usize| {
                let t = i as f32 / n as f32;
                let a = std::f32::consts::PI + (a_end - std::f32::consts::PI) * t;
                let centre = Vec2::new(c, spring);
                let d = Vec2::new(a.cos(), a.sin());
                (centre + d * r, centre + d * (r + w))
            };
            // Short of the apex on each side: the keystone spans it.
            let left: Vec<(Vec2, Vec2)> = (0..n).map(left_at).collect();
            let right = left
                .iter()
                .rev()
                .map(|(i, o)| (Vec2::new(-i.x, i.y), Vec2::new(-o.x, o.y)));
            o.head = left.iter().copied().chain(right).collect();
            o.crown = spring + top;
            o.keystone = Some(n - 1);
        }
        WayForm::Jagged => {
            // Broken basalt: a head of teeth, never a pattern: how many,
            // how wide and how long each is rolled, with flat runs where
            // the rock broke clean.
            o.jamb_top = 0.6 + rise;
            let r = |salt: u64| roll(seed, cell, SALT_WAY + 100 + salt);
            let n = 7 + (r(0) * 4.0).min(3.99) as usize;
            let widths: Vec<f32> = (0..n).map(|i| 0.5 + r(1 + i as u64)).collect();
            let total: f32 = widths.iter().sum();
            let back = (0.82 + rise).min(if grand { WALL_HEIGHT - 0.05 } else { TOP });
            let mut pts = vec![Vec2::new(-half, o.jamb_top)];
            let (mut u, mut last) = (-half, 0.67 + rise);
            for (i, w) in widths.iter().enumerate().take(n - 1) {
                u += w / total * 2.0 * half;
                if i == 0 || r(20 + i as u64) > 0.3 {
                    last = 0.62 + rise + 0.1 * r(40 + i as u64);
                }
                pts.push(Vec2::new(u, last));
            }
            pts.push(Vec2::new(half, o.jamb_top));
            o.head = pts.iter().map(|&p| (p, Vec2::new(p.x, back))).collect();
            o.vault = Some(o.jamb_top);
            // The end teeth sit on the jambs' tops.
            let last = o.head.len() - 1;
            o.head[0].1 = Vec2::new(-o.outer, o.jamb_top);
            o.head[last].1 = Vec2::new(o.outer, o.jamb_top);
            o.crown = 0.70 + rise;
        }
        WayForm::Lintel => {
            // Battered jambs carry a slab that overhangs them.
            o.head_half = 0.27;
            o.jamb_top = 0.72 + rise.min(0.06);
            let (y0, y1) = (o.jamb_top, (o.jamb_top + 0.13).min(TOP));
            let over = o.outer + 0.04;
            o.hole = over;
            o.head = [-over, -o.head_half, o.head_half, over]
                .iter()
                .map(|&u| (Vec2::new(u, y0), Vec2::new(u, y1)))
                .collect();
            o.crown = y0;
            o.per_block = 3;
        }
        WayForm::Timber => {
            // Posts carry a beam; knee braces fill the corners.
            o.outer = half + 0.12;
            o.jamb_top = 0.74;
            let over = o.outer + 0.03;
            o.hole = over;
            let (y0, y1) = (0.74, 0.84);
            o.head = [-over, -half, half, over]
                .iter()
                .map(|&u| (Vec2::new(u, y0), Vec2::new(u, y1)))
                .collect();
            o.crown = y0;
            o.per_block = 3;
            o.braces = true;
        }
    }
    if grand {
        let (inner, outer) = (o.outer, (o.outer + GRAND_PILASTER).min(0.49));
        o.pilaster = Some((inner, outer));
        o.hole = o.hole.max(outer);
        o.top = WALL_HEIGHT;
    }
    o
}

/// Where an arch stands: the middle of its wall's face at the floor, the
/// way into the wall, and the way to your right as you face it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub mid: Vec3,
    pub f: Vec3,
    pub r: Vec3,
}

impl Plane {
    pub fn at(&self, u: f32, y: f32, d: f32) -> Vec3 {
        self.mid + self.r * u + Vec3::Y * y + self.f * d
    }
}

/// What an arch is built into.
pub(crate) struct WayInto<'a> {
    /// The wall's own surface: the spandrels, the passage's sides and
    /// vault, an arrival arch's seal.
    pub wall: &'a mut QuadBuilder,
    /// The passage's floor.
    pub floor: &'a mut QuadBuilder,
    /// The place's member surface (None: the wall's own).
    pub members: Option<&'a mut QuadBuilder>,
    /// The sill across the opening.
    pub sill: &'a mut QuadBuilder,
    /// A grand arch's glows (unlit, added over the stone).
    pub glows: &'a mut QuadBuilder,
}

/// How the arch's own parts take the light: the spandrels as the wall
/// round them (`u` from 0 at the face's left end, `y` up; `du`: where the
/// face lies along its painting), and how far along the wall's painting
/// the face lies.
pub(crate) struct WallLight<'a> {
    pub color: &'a dyn Fn(f32, f32) -> [f32; 4],
    /// The same light on stone that is kept, free of the place's decay
    /// (soot, grime): the members'. The arch is the one thing in a place
    /// that someone tends.
    pub kept: &'a dyn Fn(f32, f32) -> [f32; 4],
    pub du: f32,
}

/// The shade a member's vertex takes: its front's (from foot to top), its
/// returns', under it; times its block's step.
fn member_shade(y: f32, top: f32, part: f32) -> f32 {
    let t = (y / top.max(1e-3)).clamp(0.0, 1.0);
    let front = if t < 0.5 {
        FRONT[0] + (FRONT[1] - FRONT[0]) * (t / 0.5)
    } else {
        FRONT[1] + (FRONT[2] - FRONT[1]) * ((t - 0.5) / 0.5)
    };
    front * part
}

/// Add a quad to `into`, wound to face `toward`.
fn face(
    into: &mut QuadBuilder,
    corners: [Vec3; 4],
    uvs: [[f32; 2]; 4],
    colors: [[f32; 4]; 4],
    toward: Vec3,
) {
    // A quad folded to a triangle (two of its corners one) starts from a
    // corner whose first triangle is whole, so its normal (taken from that
    // triangle) and its winding are its own.
    let whole = |k: usize| {
        let at = |j: usize| corners[(k + j) % 4];
        (at(1) - at(0)).cross(at(2) - at(0)).length_squared() > 1e-12
    };
    let k = (0..4).find(|&k| whole(k)).unwrap_or(0);
    let turn = [k, (k + 1) % 4, (k + 2) % 4, (k + 3) % 4];
    let (corners, uvs, colors) = (
        turn.map(|j| corners[j]),
        turn.map(|j| uvs[j]),
        turn.map(|j| colors[j]),
    );
    let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let i = if n.dot(toward) >= 0.0 {
        [0, 1, 2, 3]
    } else {
        [2, 1, 0, 3]
    };
    into.quad_rgba(
        i.map(|k| corners[k]),
        i.map(|k| uvs[k]),
        i.map(|k| colors[k]),
    );
}

fn grey(s: f32) -> [f32; 4] {
    [s, s, s, 1.0]
}

/// The wall's light `c` (its colour and its flames' lane) taken down by `k`.
fn shaded(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

/// No wall round it: plain light (a gate standing free).
fn unlit(_: f32, _: f32) -> [f32; 4] {
    [1.0; 4]
}

/// A member's texture coordinates: on the wall's own surface, the wall's
/// planar mapping (so its courses run on across the joint); on a member
/// surface, along the member and across it, as the place's pilasters and
/// ribs take theirs. And the light it takes: the wall's, where it stands
/// (`u` from the face's left end, `y` up).
#[derive(Clone, Copy)]
struct Mapping<'a> {
    surface: Surface,
    du: f32,
    light: &'a dyn Fn(f32, f32) -> [f32; 4],
}

impl Mapping<'_> {
    /// A member's colour at `v`: the wall's light there, its `part`'s
    /// shade (front, return, underside) and its block's `step`.
    fn color(&self, v: Vec2, top: f32, part: f32, step: f32) -> [f32; 4] {
        shaded(
            (self.light)(v.x + 0.5, v.y),
            member_shade(v.y, top, part) * step,
        )
    }

    /// On a front, at (u, y), `along` the member and `across` it.
    fn front(&self, u: f32, y: f32, along: f32, across: f32) -> [f32; 2] {
        match self.surface {
            Surface::Wall => [u + 0.5 + self.du, 1.0 - y],
            s => s.uv(along, across),
        }
    }

    /// On a return, `d` deep, at height `y` (or `along` a member).
    fn side(&self, d: f32, y: f32, along: f32) -> [f32; 2] {
        match self.surface {
            Surface::Wall => [d, 1.0 - y],
            s => s.uv(along, d.abs()),
        }
    }
}

/// A block standing proud of the wall: its front `proud` out, between the
/// outline `lo` (its lower or inner edge, left to right) and `hi`; its
/// returns along both, back to the wall; `shade` its block's step.
#[allow(clippy::too_many_arguments)]
fn block(
    into: &mut QuadBuilder,
    p: &Plane,
    m: Mapping,
    (lo, hi): ([Vec2; 2], [Vec2; 2]),
    proud: f32,
    (along0, along1): (f32, f32),
    width: f32,
    step: f32,
    top: f32,
    soffit: bool,
) {
    let d = -proud;
    let c = |v: Vec2, part: f32| m.color(v, top, part, step);
    let out = -p.f;
    face(
        into,
        [
            p.at(lo[0].x, lo[0].y, d),
            p.at(lo[1].x, lo[1].y, d),
            p.at(hi[1].x, hi[1].y, d),
            p.at(hi[0].x, hi[0].y, d),
        ],
        [
            m.front(lo[0].x, lo[0].y, along0, 0.0),
            m.front(lo[1].x, lo[1].y, along1, 0.0),
            m.front(hi[1].x, hi[1].y, along1, width),
            m.front(hi[0].x, hi[0].y, along0, width),
        ],
        [c(lo[0], 1.0), c(lo[1], 1.0), c(hi[1], 1.0), c(hi[0], 1.0)],
        out,
    );
    // The returns: the inner (or under) edge, then the outer (or top),
    // each facing away from the block's own body.
    let body = (lo[0] + lo[1] + hi[0] + hi[1]) * 0.25;
    for (edge, part) in [(lo, if soffit { SOFFIT } else { RETURN }), (hi, RETURN)] {
        let (a, b) = (edge[0], edge[1]);
        let toward = away(p, a, b, body);
        face(
            into,
            [
                p.at(a.x, a.y, d),
                p.at(b.x, b.y, d),
                p.at(b.x, b.y, 0.0),
                p.at(a.x, a.y, 0.0),
            ],
            [
                m.side(d, a.y, along0),
                m.side(d, b.y, along1),
                m.side(0.0, b.y, along1),
                m.side(0.0, a.y, along0),
            ],
            [c(a, part), c(b, part), c(b, part * 0.8), c(a, part * 0.8)],
            toward,
        );
    }
}

/// Which way a face along the edge from `a` to `b` looks, away from the
/// body whose middle is `body`.
fn away(p: &Plane, a: Vec2, b: Vec2, body: Vec2) -> Vec3 {
    let along = (b - a).normalize_or_zero();
    let mut n = Vec2::new(-along.y, along.x);
    if n.dot((a + b) * 0.5 - body) < 0.0 {
        n = -n;
    }
    (p.r * n.x + Vec3::Y * n.y).normalize_or_zero()
}

/// The ends of a block (where it meets the next, or stops), back to the
/// wall.
fn block_ends(
    into: &mut QuadBuilder,
    p: &Plane,
    m: Mapping,
    ends: [[Vec2; 2]; 2],
    proud: f32,
    step: f32,
    top: f32,
) {
    let d = -proud;
    let body = (ends[0][0] + ends[0][1] + ends[1][0] + ends[1][1]) * 0.25;
    for [a, b] in ends {
        let toward = away(p, a, b, body);
        let c = |v: Vec2| m.color(v, top, RETURN, step);
        face(
            into,
            [
                p.at(a.x, a.y, d),
                p.at(b.x, b.y, d),
                p.at(b.x, b.y, 0.0),
                p.at(a.x, a.y, 0.0),
            ],
            [
                m.side(d, a.y, a.y),
                m.side(d, b.y, b.y),
                m.side(0.0, b.y, b.y),
                m.side(0.0, a.y, a.y),
            ],
            [c(a), c(b), c(b), c(a)],
            toward,
        );
    }
}

/// The frame of an arch: its jambs (or posts, or pilasters) on plinths, its
/// head, capitals and keystone, into `members`, the mark cut into its key
/// member (`raked`: where the arch's own light from beyond falls on it);
/// the spandrels round it into `wall`.
#[allow(clippy::too_many_arguments)]
fn frame(
    members: &mut QuadBuilder,
    wall: &mut QuadBuilder,
    p: &Plane,
    o: &Opening,
    s: &WayStyle,
    light: &WallLight,
    seed: u64,
    cell: GridPos,
    raked: bool,
) {
    let m = Mapping {
        surface: s.surface,
        du: light.du,
        light: light.kept,
    };
    let proud = s.proud;
    let top = o.top;
    let step = |salt: u64| STEPS[(roll(seed, cell, SALT_WAY + 4 + salt) * 3.0).min(2.99) as usize];
    // The jambs: in courses (a plinth, then blocks a value step apart),
    // the inner edge battered from `half` at the foot to `head_half`.
    let courses: Vec<f32> = {
        let mut c = vec![0.0, PLINTH];
        let n = ((o.jamb_top - PLINTH) / 0.17).round().max(1.0) as usize;
        for i in 1..=n {
            c.push(PLINTH + (o.jamb_top - PLINTH) * i as f32 / n as f32);
        }
        c
    };
    let inner_at = |y: f32| o.half + (o.head_half - o.half) * (y / o.jamb_top.max(1e-3));
    for side in [-1.0f32, 1.0] {
        for (i, pair) in courses.windows(2).enumerate() {
            let (y0, y1) = (pair[0], pair[1]);
            let plinth = i == 0;
            let pr = proud + if plinth { PLINTH_PROUD } else { 0.0 };
            let out = o.outer + if plinth { PLINTH_PROUD } else { 0.0 };
            let (a0, a1) = (side * inner_at(y0), side * inner_at(y1));
            let (b0, b1) = (side * out, side * out);
            // Left to right along its foot: inner then outer on the left
            // jamb, outer then inner on the right.
            let lo = [Vec2::new(a0, y0), Vec2::new(a1, y1)];
            let hi = [Vec2::new(b0, y0), Vec2::new(b1, y1)];
            let st = step(i as u64 * 2 + if side < 0.0 { 0 } else { 1 });
            // Its foot sits in contact shade.
            let st = if plinth { st * 0.8 } else { st };
            block(
                members,
                p,
                m,
                (lo, hi),
                pr,
                (y0, y1),
                out - inner_at(y0),
                st,
                top,
                false,
            );
            // Its top and bottom ends.
            block_ends(
                members,
                p,
                m,
                [
                    [Vec2::new(a0, y0), Vec2::new(b0, y0)],
                    [Vec2::new(a1, y1), Vec2::new(b1, y1)],
                ],
                pr,
                st,
                top,
            );
        }
        // A capital where the head springs.
        if s.capital && !o.braces && o.per_block == 1 {
            let y1 = o.jamb_top;
            let y0 = y1 - CAPITAL_TALL;
            let (a, b) = (
                side * (inner_at(y1) - CAPITAL_PROUD),
                side * (o.outer + CAPITAL_PROUD),
            );
            let lo = [Vec2::new(a, y0), Vec2::new(a, y1)];
            let hi = [Vec2::new(b, y0), Vec2::new(b, y1)];
            block(
                members,
                p,
                m,
                (lo, hi),
                proud + CAPITAL_PROUD,
                (y0, y1),
                0.12,
                1.06,
                top,
                false,
            );
            block_ends(
                members,
                p,
                m,
                [
                    [Vec2::new(a, y0), Vec2::new(b, y0)],
                    [Vec2::new(a, y1), Vec2::new(b, y1)],
                ],
                proud + CAPITAL_PROUD,
                0.8,
                top,
            );
        }
        // A grand arch's pilasters frame it, beside its jambs, from the
        // floor to the ceiling: on a plinth, in the jambs' courses (on up
        // past the springing at their height), a little prouder, so its
        // capitals die into them.
        if let Some((inner, outer)) = o.pilaster {
            let mut rows = courses.clone();
            let n = ((top - o.jamb_top) / 0.17).round().max(1.0) as usize;
            rows.extend((1..=n).map(|i| o.jamb_top + (top - o.jamb_top) * i as f32 / n as f32));
            for (i, pair) in rows.windows(2).enumerate() {
                let (y0, y1) = (pair[0], pair[1]);
                let plinth = i == 0;
                let pr = proud + GRAND_PILASTER_PROUD + if plinth { PLINTH_PROUD } else { 0.0 };
                let b = outer + if plinth { PLINTH_PROUD } else { 0.0 };
                let (a, b) = (side * inner, side * b);
                let lo = [Vec2::new(a, y0), Vec2::new(a, y1)];
                let hi = [Vec2::new(b, y0), Vec2::new(b, y1)];
                // A step apart from the jamb's course beside it.
                let st = step(60 + i as u64 * 2 + if side < 0.0 { 0 } else { 1 });
                let st = if plinth { st * 0.8 } else { st };
                block(
                    members,
                    p,
                    m,
                    (lo, hi),
                    pr,
                    (y0, y1),
                    (b - a).abs(),
                    st,
                    top,
                    false,
                );
                block_ends(
                    members,
                    p,
                    m,
                    [
                        [Vec2::new(a, y0), Vec2::new(b, y0)],
                        [Vec2::new(a, y1), Vec2::new(b, y1)],
                    ],
                    pr,
                    st,
                    top,
                );
            }
        }
    }
    // The head: its pieces from left to right, a block of `per_block` each;
    // the mark cut into its key member.
    let mut along = 0.0;
    let marked = key_piece(o);
    for (i, pair) in o.head.windows(2).enumerate() {
        let ((i0, o0), (i1, o1)) = (pair[0], pair[1]);
        let len = (i1 - i0).length();
        let key = o.keystone == Some(i);
        let pr = proud + if key { 0.012 } else { 0.0 };
        let st = step(40 + (i / o.per_block) as u64) * if key { 1.06 } else { 1.0 };
        let lo = [i0, i1];
        let hi = [o0, o1];
        let w = (o0 - i0).length();
        if i == marked {
            cut_mark(
                members,
                p,
                -pr,
                [i0, i1, o1, o0],
                [
                    m.front(i0.x, i0.y, along, 0.0),
                    m.front(i1.x, i1.y, along + len, 0.0),
                    m.front(o1.x, o1.y, along + len, w),
                    m.front(o0.x, o0.y, along, w),
                ],
                &|v| m.color(v, top, 1.0, st),
                mark_centre(o),
                raked,
                -p.f,
            );
        }
        block(
            members,
            p,
            m,
            (lo, hi),
            pr,
            (along, along + len),
            w,
            st,
            top,
            true,
        );
        // A block's ends show where it stands prouder than its neighbour,
        // and at the head's two ends.
        let first = i == 0;
        let last = i + 2 == o.head.len();
        if key || first || last {
            block_ends(members, p, m, [[i0, o0], [i1, o1]], pr, st, top);
        }
        along += len;
    }
    // Knee braces in a timber frame's top corners.
    if o.braces {
        for side in [-1.0f32, 1.0] {
            let a = Vec2::new(side * o.half, 0.56);
            let b = Vec2::new(side * (o.half - 0.16), o.jamb_top);
            let corner = Vec2::new(side * o.half, o.jamb_top);
            let (lo, hi) = if side < 0.0 {
                ([a, b], [corner, corner])
            } else {
                ([b, a], [corner, corner])
            };
            block(
                members,
                p,
                m,
                (lo, hi),
                proud * 0.8,
                (0.0, 0.23),
                0.12,
                0.9,
                top,
                true,
            );
        }
    }

    // The spandrels: the wall's own face round the frame, flush with it,
    // in the hole the frame's rectangle cut: above the head's back, beside
    // the jambs where a lintel overhangs them.
    let quad = |wall: &mut QuadBuilder, pts: [Vec2; 4]| {
        if (pts[2].y - pts[1].y).abs() < 1e-4 && (pts[3].y - pts[0].y).abs() < 1e-4 {
            return;
        }
        let uv = |v: Vec2| [v.x + 0.5 + light.du, 1.0 - v.y];
        face(
            wall,
            pts.map(|v| p.at(v.x, v.y, 0.0)),
            pts.map(uv),
            pts.map(|v| (light.color)(v.x + 0.5, v.y)),
            -p.f,
        );
    };
    for pair in o.head.windows(2) {
        let (a, b) = (pair[0].1, pair[1].1);
        quad(wall, [a, b, Vec2::new(b.x, top), Vec2::new(a.x, top)]);
    }
    // Beside the jambs, under an overhang (and, round a rough or toothed
    // head, up to the head's ends).
    let (first, last) = (o.head[0].1, o.head[o.head.len() - 1].1);
    if o.hole > o.outer + 1e-4 {
        let under = o.head[0].0.y;
        quad(
            wall,
            [
                Vec2::new(-o.hole, 0.0),
                Vec2::new(-o.outer, 0.0),
                Vec2::new(-o.outer, under),
                Vec2::new(-o.hole, under),
            ],
        );
        quad(
            wall,
            [
                Vec2::new(o.outer, 0.0),
                Vec2::new(o.hole, 0.0),
                Vec2::new(o.hole, under),
                Vec2::new(o.outer, under),
            ],
        );
    }
    // Where the head's ends stop short of the hole's sides above the jambs.
    if first.x > -o.hole + 1e-4 {
        quad(
            wall,
            [
                Vec2::new(-o.hole, o.jamb_top),
                Vec2::new(first.x, o.jamb_top),
                Vec2::new(first.x, top),
                Vec2::new(-o.hole, top),
            ],
        );
    }
    if last.x < o.hole - 1e-4 {
        quad(
            wall,
            [
                Vec2::new(last.x, o.jamb_top),
                Vec2::new(o.hole, o.jamb_top),
                Vec2::new(o.hole, top),
                Vec2::new(last.x, top),
            ],
        );
    }
}

/// The passage behind an opening: its outline run back `depth` into the
/// rock (the wall's surface on its sides and vault, the floor's under it),
/// over the wall's own light at the arch (`light`), lit at its mouth and
/// falling dark toward its end (`fall`). Behind a toothed head, the teeth
/// run back only as deep as the head; a face of the rock closes them down
/// to the flat vault the passage runs on under.
fn passage(
    wall: &mut QuadBuilder,
    floor: &mut QuadBuilder,
    p: &Plane,
    o: &Opening,
    depth: f32,
    light: &WallLight,
    fall: [f32; 2],
) {
    let lit = |d: f32| fall[0] + (fall[1] - fall[0]) * (d / depth.max(1e-3));
    // The stone's colour where the passage leaves the face (its flames'
    // lane left out: they are on the room's side of the wall).
    let stone = |v: Vec2, k: f32| {
        let c = (light.color)(v.x.clamp(-0.49, 0.49) + 0.5, v.y);
        [c[0] * k, c[1] * k, c[2] * k, 1.0]
    };
    let foot = |v: Vec2| if v.y < 0.05 { PASSAGE_FOOT } else { 1.0 };
    let tube = |wall: &mut QuadBuilder, outline: &[Vec2], cuts: &[f32]| {
        for pair in cuts.windows(2) {
            let (d0, d1) = (pair[0], pair[1]);
            for seg in outline.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let along = (b - a).normalize_or_zero();
                // The outline runs clockwise as you face it: inward is to
                // the right of the way it runs.
                let inward = Vec2::new(along.y, -along.x);
                let toward = (p.r * inward.x + Vec3::Y * inward.y).normalize_or_zero();
                face(
                    wall,
                    [
                        p.at(a.x, a.y, d0),
                        p.at(b.x, b.y, d0),
                        p.at(b.x, b.y, d1),
                        p.at(a.x, a.y, d1),
                    ],
                    [
                        [d0, 1.0 - a.y],
                        [d0, 1.0 - b.y],
                        [d1, 1.0 - b.y],
                        [d1, 1.0 - a.y],
                    ],
                    [
                        stone(a, lit(d0) * foot(a)),
                        stone(b, lit(d0) * foot(b)),
                        stone(b, lit(d1) * foot(b)),
                        stone(a, lit(d1) * foot(a)),
                    ],
                    toward,
                );
            }
        }
    };
    let outline = o.outline();
    match o.vault {
        Some(h) => {
            let head = HEAD_DEPTH.min(depth);
            tube(wall, &outline, &[0.0, head]);
            // The rock face behind the teeth, down to the vault.
            for seg in outline.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                if a.y < h - 1e-4 || b.y < h - 1e-4 {
                    continue;
                }
                let pts = [Vec2::new(a.x, h), Vec2::new(b.x, h), b, a];
                face(
                    wall,
                    pts.map(|v| p.at(v.x, v.y, head)),
                    pts.map(|v| [v.x + 0.5 + light.du, 1.0 - v.y]),
                    pts.map(|v| stone(v, lit(head) * SOFFIT)),
                    -p.f,
                );
            }
            tube(wall, &o.passage_outline(), &[head, depth * 0.4, depth]);
        }
        None => tube(wall, &outline, &[0.0, depth * 0.4, depth]),
    }
    // The floor, its edges darker by the walls.
    let cuts = [0.0, depth * 0.4, depth];
    let h = o.half;
    let c = |u: f32, d: f32, edge: bool| {
        stone(
            Vec2::new(u, 0.0),
            lit(d) * if edge { PASSAGE_FOOT } else { 1.0 },
        )
    };
    for pair in cuts.windows(2) {
        let (d0, d1) = (pair[0], pair[1]);
        for (u0, u1) in [(-h, -h * 0.6), (-h * 0.6, h * 0.6), (h * 0.6, h)] {
            face(
                floor,
                [
                    p.at(u0, 0.0, d0),
                    p.at(u1, 0.0, d0),
                    p.at(u1, 0.0, d1),
                    p.at(u0, 0.0, d1),
                ],
                [
                    [u0 + 0.5, d0],
                    [u1 + 0.5, d0],
                    [u1 + 0.5, d1],
                    [u0 + 0.5, d1],
                ],
                [
                    c(u0, d0, u0 <= -h),
                    c(u1, d0, u1 >= h),
                    c(u1, d1, u1 >= h),
                    c(u0, d1, u0 <= -h),
                ],
                Vec3::Y,
            );
        }
    }
}

/// The sill across an opening, where the floor passes through, worn by
/// every crossing (`lit`: the light from beyond falls along its back).
fn sill(into: &mut QuadBuilder, p: &Plane, o: &Opening, lit: bool) {
    let (h, y) = (o.half, SILL_HEIGHT);
    let (d0, d1) = (-SILL_DEPTH * 0.5, SILL_DEPTH * 0.5);
    worn_sill(
        into,
        p,
        (h, d0, d1, y),
        SILL_LIGHT,
        &|u, d| [u + h, d - d0],
        lit,
    );
    face(
        into,
        [
            p.at(-h, 0.0, d0),
            p.at(h, 0.0, d0),
            p.at(h, y, d0),
            p.at(-h, y, d0),
        ],
        [[0.0, 0.0], [2.0 * h, 0.0], [2.0 * h, y], [0.0, y]],
        [grey(0.5); 4],
        -p.f,
    );
}

/// A sill's stone, as laid.
const SILL_LIGHT: f32 = 0.85;
/// Worn by countless crossings: hollowed this deep in its middle, where
/// feet go (falling off toward its ends and its edges), and polished a
/// little lighter there, by this share; along its back, the light from
/// beyond catches it in a thin line, this wide and this much lighter
/// (most in the worn middle).
pub(crate) const SILL_DISH: f32 = 0.007;
pub(crate) const SILL_POLISH: f32 = 0.22;
pub(crate) const SILL_LINE: (f32, f32) = (0.012, 0.3);
/// Across the sill, and front to back, it is laid in this many strips.
const SILL_STRIPS: (usize, usize) = (10, 4);

/// How worn a sill is at `a` across it and `b` front to back (both -1 to
/// 1 from its middle): 1 in its middle, 0 at its ends and edges.
pub(crate) fn sill_wear(a: f32, b: f32) -> f32 {
    let across = (1.0 - (a / 0.85).powi(2)).max(0.0);
    let along = (1.0 - b * b).max(0.0);
    across * along
}

/// A worn sill's top: `half` across, from `d0` to `d1` deep, `y` high at
/// its unworn ends, its stone `light`, `uv` its texture at (u, d); `lit`
/// where the light from beyond catches its back edge.
fn worn_sill(
    into: &mut QuadBuilder,
    p: &Plane,
    (half, d0, d1, y): (f32, f32, f32, f32),
    light: f32,
    uv: &dyn Fn(f32, f32) -> [f32; 2],
    lit: bool,
) {
    let (nu, nd) = SILL_STRIPS;
    let mut ds: Vec<f32> = (0..=nd)
        .map(|j| d0 + (d1 - d0) * j as f32 / nd as f32)
        .collect();
    // The line of light along its back.
    if lit {
        ds.insert(nd, d1 - SILL_LINE.0);
    }
    let at = |u: f32, d: f32| {
        let (a, b) = (u / half, (d - (d0 + d1) * 0.5) / ((d1 - d0) * 0.5));
        let wear = sill_wear(a, b);
        let line = if lit && d >= d1 - SILL_LINE.0 - 1e-5 {
            1.0 + SILL_LINE.1 * (0.5 + 0.5 * sill_wear(a, 0.0))
        } else {
            1.0
        };
        (
            p.at(u, y - SILL_DISH * wear, d),
            grey(light * (1.0 + SILL_POLISH * wear) * line),
        )
    };
    for i in 0..nu {
        let (u0, u1) = (
            -half + 2.0 * half * i as f32 / nu as f32,
            -half + 2.0 * half * (i + 1) as f32 / nu as f32,
        );
        for pair in ds.windows(2) {
            let (e0, e1) = (pair[0], pair[1]);
            let pts = [(u0, e0), (u1, e0), (u1, e1), (u0, e1)];
            let made = pts.map(|(u, d)| at(u, d));
            face(
                into,
                made.map(|m| m.0),
                pts.map(|(u, d)| uv(u, d)),
                made.map(|m| m.1),
                Vec3::Y,
            );
        }
    }
}

/// The card plane the glimpse stands in, and the square it covers (half
/// its side, and its middle's height): over the whole opening, so the
/// passage's faces crop it to its outline.
pub(crate) fn card_square(o: &Opening) -> (f32, f32) {
    let height = o.passage_height();
    let half = (o.half.max(height * 0.5)) + 0.02;
    (half, height * 0.5)
}

/// The way on's arch: its frame and spandrels, its passage, its sill.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_exit(
    into: WayInto,
    p: &Plane,
    o: &Opening,
    s: &WayStyle,
    light: &WallLight,
    seed: u64,
    cell: GridPos,
    glow: Option<LinearRgba>,
) {
    let WayInto {
        wall,
        floor,
        members,
        sill: sill_into,
        glows,
    } = into;
    match members {
        Some(m) => frame(m, wall, p, o, s, light, seed, cell, true),
        None => {
            let mut m = QuadBuilder::default();
            frame(&mut m, wall, p, o, s, light, seed, cell, true);
            wall.append(m);
        }
    }
    passage(wall, floor, p, o, PASSAGE, light, PASSAGE_LIGHT);
    sill(sill_into, p, o, true);
    // A grand arch's key block glows on its underside, inside the lit
    // opening, in the light of where it leads (no glow on the face of the
    // stone, which takes the light as the wall round it does).
    if let (true, Some(c), Some(k)) = (o.grand, glow, o.keystone) {
        let (a, b) = (o.head[k].0, o.head[k + 1].0);
        let lift = Vec2::new(0.0, -crate::level::DECAL_OFFSET);
        let (a, b) = (a + lift, b + lift);
        let d0 = -s.proud - 0.012;
        let col = [
            c.red * GRAND_GLOW,
            c.green * GRAND_GLOW,
            c.blue * GRAND_GLOW,
            1.0,
        ];
        face(
            glows,
            [
                p.at(a.x, a.y, d0),
                p.at(b.x, b.y, d0),
                p.at(b.x, b.y, 0.0),
                p.at(a.x, a.y, 0.0),
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            [col; 4],
            Vec3::NEG_Y,
        );
    }
}

/// The sealed arch you arrive through: the same frame, never grand, its
/// opening a shallow reveal closed by the wall's own stone, dark.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_arrival(
    into: WayInto,
    p: &Plane,
    o: &Opening,
    s: &WayStyle,
    light: &WallLight,
    seed: u64,
    cell: GridPos,
) {
    let WayInto {
        wall,
        floor,
        members,
        sill: sill_into,
        ..
    } = into;
    match members {
        Some(m) => frame(m, wall, p, o, s, light, seed, cell, false),
        None => {
            let mut m = QuadBuilder::default();
            frame(&mut m, wall, p, o, s, light, seed, cell, false);
            wall.append(m);
        }
    }
    passage(wall, floor, p, o, SEAL, light, [0.5, 0.4]);
    // The seal: the outline filled with the wall's stone, set back.
    let outline = o.outline();
    let c =
        |y: f32| grey(SEAL_LIGHT[0] + (SEAL_LIGHT[1] - SEAL_LIGHT[0]) * (y / o.height().max(1e-3)));
    for pair in outline.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let pts = [Vec2::new(a.x, 0.0), Vec2::new(b.x, 0.0), b, a];
        face(
            wall,
            pts.map(|v| p.at(v.x, v.y, SEAL)),
            pts.map(|v| [v.x + 0.5 + light.du, 1.0 - v.y]),
            pts.map(|v| c(v.y)),
            -p.f,
        );
    }
    sill(sill_into, p, o, false);
}

/// The afterglow of the place you came from, as you arrive: a light in
/// the sealed arch behind you, at the middle of its opening a little before
/// its seal, shining out of it, so it falls on the reveal, the walls beside
/// it and the floor ahead as any light does (`arch::Afterglow`). Where it
/// burns, and the way it shines.
pub(crate) fn afterglow_at(p: &Plane, o: &Opening, seal: f32) -> (Vec3, Vec3) {
    (
        p.at(0.0, o.height() * AFTERGLOW_HIGH, seal - AFTERGLOW_OUT),
        -p.f,
    )
}

/// The afterglow's light stands this far up its opening (of its height)
/// and this far before its seal.
const AFTERGLOW_HIGH: f32 = 0.45;
const AFTERGLOW_OUT: f32 = 0.18;

/// The ruins' gate: a trilithon of their sandstone at the statue's feet,
/// 0.62 wide and 1.25 high, its piers 0.14 wide, its lintel 0.16 deep, in
/// the ruins' taller scale.
pub(crate) fn ruins_gate() -> (Opening, WayStyle) {
    let (half, high) = (0.31, 1.25);
    let outer = half + 0.14;
    let over = outer + 0.03;
    let (y0, y1) = (high, high + 0.16);
    let o = Opening {
        half,
        head_half: half,
        jamb_top: high,
        outer,
        hole: over,
        top: y1,
        crown: high,
        head: [-over, -half, half, over]
            .iter()
            .map(|&u| (Vec2::new(u, y0), Vec2::new(u, y1)))
            .collect(),
        keystone: None,
        per_block: 3,
        braces: false,
        grand: false,
        pilaster: None,
        vault: None,
    };
    let style = WayStyle {
        form: WayForm::Lintel,
        surface: Surface::Wall,
        proud: GATE_DEPTH * 0.5,
        capital: false,
    };
    (o, style)
}

/// A dream's portal across its way on's far edge: a round arch of the
/// room's own structure, as tall as its doorways.
pub(crate) fn dream_portal() -> (Opening, WayStyle) {
    let (half, w, spring) = (0.34, 0.12, 0.95);
    let n = 9;
    let head = (0..=n)
        .map(|i| {
            let a = std::f32::consts::PI * (1.0 - i as f32 / n as f32);
            let d = Vec2::new(a.cos(), a.sin());
            (
                Vec2::new(0.0, spring) + d * half,
                Vec2::new(0.0, spring) + d * (half + w),
            )
        })
        .collect();
    let o = Opening {
        half,
        head_half: half,
        jamb_top: spring,
        outer: half + w,
        hole: half + w,
        top: spring + half + w,
        crown: spring + half,
        head,
        keystone: Some(n / 2),
        per_block: 1,
        braces: false,
        grand: false,
        pilaster: None,
        vault: None,
    };
    let style = WayStyle {
        form: WayForm::Round,
        surface: Surface::Wall,
        proud: GATE_DEPTH * 0.5,
        capital: false,
    };
    (o, style)
}

/// A round glimpse filling a ring (the sanctum's astral ring): a disc of
/// `radius` about `centre`, facing along `normal`.
pub(crate) fn add_disc(into: &mut QuadBuilder, centre: Vec3, normal: Vec3, radius: f32) {
    let n = normal.normalize_or_zero();
    let r = Vec3::Y.cross(n).normalize_or_zero();
    let up = n.cross(r);
    let k = 24;
    let at = |a: f32| centre + (r * a.cos() + up * a.sin()) * radius;
    let uv = |a: f32| [0.5 + 0.5 * a.cos(), 0.5 - 0.5 * a.sin()];
    for i in 0..k {
        let (a0, a1) = (
            i as f32 / k as f32 * std::f32::consts::TAU,
            (i + 1) as f32 / k as f32 * std::f32::consts::TAU,
        );
        face(
            into,
            [centre, at(a0), at(a1), at(a1)],
            [[0.5, 0.5], uv(a0), uv(a1), uv(a1)],
            [[1.0; 4]; 4],
            n,
        );
    }
}

/// How far before the wall a blind arch stands (a dream's arch you arrive
/// through, stood against the room's wall): the kits' walls stand a little
/// proud of their cells' edges, so the arch stands this far before the
/// edge, against them. Its opening is walled up well back, behind the
/// cell's edge, in the very wall round it, so it is seen in a real reveal;
/// whatever of the kit stood in the opening, or before the arch's frame, is
/// cleared away ([`clear_blind`]) so nothing stands in front of it.
pub(crate) const BLIND_OUT: f32 = 0.06;
pub(crate) const BLIND_SEAL: f32 = 0.16;
/// How far the wall in the opening is set back into it; behind it all, at
/// [`BLIND_SEAL`], the seal closes any gap in it.
pub(crate) const BLIND_SET_BACK: f32 = 0.12;
/// The afterglow stands out from the blind arch's frame, as from the front
/// of a stage's seal.
pub(crate) const BLIND_GLOW: f32 = -BLIND_OUT - GATE_DEPTH * 0.9;
/// What of a kit's meshes reaches this far into the room from the wall's
/// edge is part of the room (a side wall, a pillar), not of the wall, and
/// stays whole.
pub(crate) const BLIND_REACH: f32 = 0.35;
/// The floor stays: nothing this low is cleared.
const BLIND_FOOT: f32 = 0.005;
/// How the blind arch's walled-up opening is shaded: the seal, from its
/// foot to its top, then its reveals, at the seal and at the arch, and the
/// sill under it.
const BLIND_SEAL_LIGHT: [f32; 2] = [0.42, 0.55];
const BLIND_REVEAL: [f32; 2] = [0.36, 0.62];
const BLIND_SILL: f32 = 0.42;
/// The wall set back in the opening, from its foot to the opening's top.
const BLIND_RECESS: [f32; 2] = [0.4, 0.55];
/// And darker still where it meets its reveals, within this of them, to
/// this share.
const BLIND_EDGE: (f32, f32) = (0.1, 0.7);
/// The sill stands this high: clear of the floor's own edge under the
/// opening, which showed through a sill laid flush as a thin pale line.
const BLIND_SILL_HIGH: f32 = 0.02;

/// The face of the wall behind where you arrive on `floor`, where its
/// blind arch stands (if it has one): `u` across as you face it, `d` in.
pub(crate) fn arrival_face(floor: &zrpg_core::Floor) -> Option<Plane> {
    let back = floor.arrival_arch()?;
    let (f, r) = (
        crate::level::grid_dir(back),
        crate::level::grid_dir(back.right()),
    );
    Some(Plane {
        mid: crate::level::cell_center(floor.start) + f * 0.5,
        f,
        r,
    })
}

/// The face of a wall a blind arch stands against, as its kit drew it:
/// which of the kit's meshes it is in, and how its texture runs across it,
/// as an affine map from the arch's plane (`u` across, `y` up) to UV.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WallFace {
    pub slot: usize,
    pub s: Vec3,
    pub t: Vec3,
}

impl WallFace {
    pub fn uv(&self, u: f32, y: f32) -> [f32; 2] {
        [
            self.s.x * u + self.s.y * y + self.s.z,
            self.t.x * u + self.t.y * y + self.t.z,
        ]
    }
}

/// A point of a plane in its own terms: across, up, and in from the face.
pub(crate) fn local(p: &Plane, at: Vec3) -> Vec3 {
    let q = at - p.mid;
    Vec3::new(q.dot(p.r), q.y, q.dot(p.f))
}

/// The kit's triangles on the wall round a blind arch (none reaching
/// [`BLIND_REACH`] into the room) that face the room, near it: their mesh,
/// corners in the plane's terms, and UVs.
pub(crate) type WallTriangle = (usize, [Vec3; 3], [Vec2; 3]);

pub(crate) fn wall_triangles(
    meshes: &[crate::kit_level::MeshData],
    p: &Plane,
    o: &Opening,
) -> Vec<WallTriangle> {
    let reach = o.outer + 0.4;
    let mut out = Vec::new();
    for (slot, m) in meshes.iter().enumerate() {
        for t in m.indices.chunks_exact(3) {
            let k = [t[0], t[1], t[2]].map(|i| i as usize);
            let l = k.map(|i| local(p, Vec3::from(m.positions[i])));
            if l.iter().any(|v| v.z <= -BLIND_REACH)
                || l.iter().all(|v| v.x.abs() > reach)
                || l.iter().all(|v| v.z > 0.6)
            {
                continue;
            }
            let n: Vec3 = k.iter().map(|&i| Vec3::from(m.normals[i])).sum();
            if n.normalize_or_zero().dot(-p.f) < 0.7 {
                continue;
            }
            out.push((slot, l, k.map(|i| Vec2::from(m.uvs[i]))));
        }
    }
    out
}

/// Where a ray straight into the wall at (`u`, `y`) first meets one of
/// `tris`: which, and its barycentric weights.
pub(crate) fn wall_hit(tris: &[WallTriangle], u: f32, y: f32) -> Option<(usize, [f32; 3])> {
    let mut best: Option<(f32, usize, [f32; 3])> = None;
    for (k, (_, l, _)) in tris.iter().enumerate() {
        let (a, b, c) = (l[0].truncate(), l[1].truncate(), l[2].truncate());
        let det = (b - a).perp_dot(c - a);
        if det.abs() < 1e-8 {
            continue;
        }
        let q = Vec2::new(u, y);
        let w1 = (q - a).perp_dot(c - a) / det;
        let w2 = (b - a).perp_dot(q - a) / det;
        let w0 = 1.0 - w1 - w2;
        if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
            continue;
        }
        let d = w0 * l[0].z + w1 * l[1].z + w2 * l[2].z;
        if best.is_none_or(|(bd, ..)| d < bd) {
            best = Some((d, k, [w0, w1, w2]));
        }
    }
    best.map(|(_, k, w)| (k, w))
}

/// The wall a blind arch on `p` stands against, read from the kit's own
/// meshes: the mesh most of the face of the cell it stands on is in (seen
/// straight on), and the way its texture runs across the face nearest the
/// opening's middle.
#[cfg(test)]
pub(crate) fn blind_wall(
    meshes: &[crate::kit_level::MeshData],
    p: &Plane,
    o: &Opening,
) -> Option<WallFace> {
    crate::steps::now(blind_wall_steps(meshes, p, o))
}

/// [`blind_wall`], a few columns of its face a step (`steps.rs`).
pub(crate) async fn blind_wall_steps(
    meshes: &[crate::kit_level::MeshData],
    p: &Plane,
    o: &Opening,
) -> Option<WallFace> {
    let tris = wall_triangles(meshes, p, o);
    let top = o.top.max(o.height());
    let mut hits: Vec<(f32, usize)> = Vec::new();
    let mut votes = vec![0usize; meshes.len()];
    // Across the face of the cell it stands on, up to its top.
    for i in -45..=45 {
        if i % 8 == 0 {
            crate::steps::pause().await;
        }
        for j in 1..=((top / 0.02) as i32) {
            let (u, y) = (i as f32 * 0.01, j as f32 * 0.02);
            if let Some((k, _)) = wall_hit(&tris, u, y) {
                votes[tris[k].0] += 1;
                hits.push((Vec2::new(u, y).distance(Vec2::new(0.0, top * 0.5)), k));
            }
        }
    }
    let slot = (0..votes.len()).max_by_key(|&i| votes[i])?;
    if votes[slot] == 0 {
        return None;
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits.iter().find_map(|&(_, k)| {
        let (s, l, uv) = &tris[k];
        if *s != slot {
            return None;
        }
        // uv = M (u, y, 1): solved from the triangle's three corners.
        let m = Mat3::from_cols(
            Vec3::new(l[0].x, l[1].x, l[2].x),
            Vec3::new(l[0].y, l[1].y, l[2].y),
            Vec3::ONE,
        );
        if m.determinant().abs() < 1e-6 {
            return None;
        }
        let inv = m.inverse();
        Some(WallFace {
            slot,
            s: inv * Vec3::new(uv[0].x, uv[1].x, uv[2].x),
            t: inv * Vec3::new(uv[0].y, uv[1].y, uv[2].y),
        })
    })
}

/// A corner of a kit triangle being clipped: where it is, its normal and
/// UV, and where it is in the arch's plane.
#[derive(Clone, Copy)]
struct Corner {
    at: Vec3,
    n: Vec3,
    uv: Vec2,
    l: Vec3,
}

/// A half-space in the arch's plane's terms: `g . l + c <= 0` is inside.
type Half = (Vec3, f32);

/// The part of `poly` on the side of `h` where it is at most 0 (`keep_in`)
/// or at least 0.
fn clip(poly: &[Corner], h: Half, keep_in: bool) -> Vec<Corner> {
    let g = |c: &Corner| {
        let v = h.0.dot(c.l) + h.1;
        if keep_in { v } else { -v }
    };
    let mut out = Vec::new();
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let (ga, gb) = (g(&a), g(&b));
        if ga <= 0.0 {
            out.push(a);
        }
        if (ga < 0.0 && gb > 0.0) || (ga > 0.0 && gb < 0.0) {
            let t = ga / (ga - gb);
            out.push(Corner {
                at: a.at.lerp(b.at, t),
                n: a.n.lerp(b.n, t),
                uv: a.uv.lerp(b.uv, t),
                l: a.l.lerp(b.l, t),
            });
        }
    }
    out
}

/// `poly` cut by the convex region all `region` bounds: what is left of it
/// outside, in convex pieces, and what of it was inside.
fn subtract(poly: Vec<Corner>, region: &[Half]) -> (Vec<Vec<Corner>>, Vec<Corner>) {
    let mut pieces = Vec::new();
    let mut rest = poly;
    for &h in region {
        let outside = clip(&rest, h, false);
        if outside.len() >= 3 {
            pieces.push(outside);
        }
        rest = clip(&rest, h, true);
        if rest.len() < 3 {
            return (pieces, Vec::new());
        }
    }
    (pieces, rest)
}

/// The regions a blind arch on `p` clears of the kit: its opening, from
/// [`BLIND_REACH`] before the wall back to its seal; and its frame's
/// footprint, before the wall up to the frame's back.
fn blind_regions(o: &Opening) -> [Vec<Half>; 2] {
    let outline = o.outline();
    let body = outline.iter().copied().sum::<Vec2>() / outline.len() as f32;
    let mut opening: Vec<Half> = outline
        .windows(2)
        .filter_map(|w| {
            let (a, b) = (w[0], w[1]);
            let along = (b - a).normalize_or_zero();
            if along == Vec2::ZERO {
                return None;
            }
            let mut n = Vec2::new(-along.y, along.x);
            if n.dot(body - a) > 0.0 {
                n = -n;
            }
            Some((Vec3::new(n.x, n.y, 0.0), -n.dot(a)))
        })
        .collect();
    let floor_and_depth = |back: f32| {
        [
            (Vec3::NEG_Y, BLIND_FOOT),
            (Vec3::NEG_Z, -BLIND_REACH),
            (Vec3::Z, -back),
        ]
    };
    opening.extend(floor_and_depth(BLIND_SEAL));
    let top = o.top.max(o.height());
    let mut frame = vec![
        (Vec3::X, -o.outer),
        (Vec3::NEG_X, -o.outer),
        (Vec3::Y, -top),
    ];
    frame.extend(floor_and_depth(-BLIND_OUT));
    [opening, frame]
}

/// Clear a kit's mesh for a blind arch on `p`: whatever of the wall stood
/// in its opening is cut out along the opening's own outline and returned
/// set back [`BLIND_SET_BACK`] into it, as it was (its texture, its
/// relief), in the recess's shade, so the opening is walled up in the very
/// wall round it, behind a reveal; whatever stood proud of the wall before
/// its frame is cut away along the frame's lines. What reaches far into
/// the room (a side wall, a pillar) and the floor stay.
pub(crate) fn clear_blind(
    mesh: &mut crate::kit_level::MeshData,
    p: &Plane,
    o: &Opening,
) -> crate::kit_level::MeshData {
    let regions = blind_regions(o);
    let height = o.height().max(1e-3);
    let outline = o.outline();
    let mut recess = crate::kit_level::MeshData::default();
    let top = o.top.max(o.height());
    let old = std::mem::take(&mut mesh.indices);
    let mut indices = Vec::with_capacity(old.len());
    for t in old.chunks_exact(3) {
        let k = [t[0], t[1], t[2]].map(|i| i as usize);
        let l = k.map(|i| local(p, Vec3::from(mesh.positions[i])));
        let near = l.iter().all(|v| v.z > -BLIND_REACH)
            && !l.iter().all(|v| v.x > o.outer)
            && !l.iter().all(|v| v.x < -o.outer)
            && !l.iter().all(|v| v.y > top)
            && !l.iter().all(|v| v.y < BLIND_FOOT)
            && !l.iter().all(|v| v.z > BLIND_SEAL);
        if !near {
            indices.extend_from_slice(t);
            continue;
        }
        let corners: Vec<Corner> = (0..3)
            .map(|j| Corner {
                at: Vec3::from(mesh.positions[k[j]]),
                n: Vec3::from(mesh.normals[k[j]]),
                uv: Vec2::from(mesh.uvs[k[j]]),
                l: l[j],
            })
            .collect();
        // What stood in the opening is set back into it, as it was, so
        // the opening is walled up in the very wall round it; what stood
        // before the frame is cut away.
        let (outside, inside) = subtract(corners, &regions[0]);
        let pieces: Vec<Vec<Corner>> = outside
            .into_iter()
            .flat_map(|piece| {
                let (out, _) = subtract(piece, &regions[1]);
                out
            })
            .collect();
        // Untouched: as it was.
        if inside.is_empty()
            && pieces.len() == 1
            && pieces[0].len() == 3
            && (0..3).all(|j| pieces[0][j].l == l[j])
        {
            indices.extend_from_slice(t);
            continue;
        }
        if inside.len() >= 3 {
            // Set back, in the recess's shade.
            let base = recess.positions.len() as u32;
            for c in &inside {
                let edge = outline
                    .windows(2)
                    .map(|w| {
                        let (a, b) = (w[0], w[1]);
                        let q = c.l.truncate();
                        let t = ((q - a).dot(b - a) / (b - a).length_squared().max(1e-9))
                            .clamp(0.0, 1.0);
                        q.distance(a + (b - a) * t)
                    })
                    .fold(f32::MAX, f32::min);
                let edge =
                    BLIND_EDGE.1 + (1.0 - BLIND_EDGE.1) * (edge / BLIND_EDGE.0).clamp(0.0, 1.0);
                let shade = edge
                    * (BLIND_RECESS[0]
                        + (BLIND_RECESS[1] - BLIND_RECESS[0]) * (c.l.y / height).clamp(0.0, 1.0));
                recess
                    .positions
                    .push((c.at + p.f * BLIND_SET_BACK).to_array());
                recess.normals.push(c.n.normalize_or_zero().to_array());
                recess.uvs.push(c.uv.to_array());
                recess.colors.push(grey(shade));
            }
            for j in 1..inside.len() as u32 - 1 {
                recess
                    .indices
                    .extend_from_slice(&[base, base + j, base + j + 1]);
            }
        }
        for piece in pieces {
            let base = mesh.positions.len() as u32;
            for c in &piece {
                mesh.positions.push(c.at.to_array());
                mesh.normals.push(c.n.normalize_or_zero().to_array());
                mesh.uvs.push(c.uv.to_array());
            }
            for j in 1..piece.len() as u32 - 1 {
                indices.extend_from_slice(&[base, base + j, base + j + 1]);
            }
        }
    }
    mesh.indices = indices;
    recess
}

/// The arch you arrive through in a dream: `o`'s gate stood with its back
/// against the room's wall (whose face `p` is), its round head built of
/// voussoirs as the opening's own outline runs, into `members` (the room's
/// structure); its opening walled up behind the wall's face, in shade, into
/// `seal`: in the very wall round it (`wall`, its texture running on from
/// the wall's own; else mapped as walls are), with reveals of the same
/// wall from the arch back to it and a sill under it. The kits' structure
/// is painted once over a piece (some clamp at their edges), so the whole
/// gate takes its painting once across, never past its edges.
pub(crate) fn add_blind(
    members: &mut QuadBuilder,
    seal: &mut QuadBuilder,
    p: &Plane,
    o: &Opening,
    s: &WayStyle,
    wall: Option<&WallFace>,
) {
    let gate = Plane {
        mid: p.mid - p.f * (BLIND_OUT + GATE_DEPTH * 0.5),
        ..*p
    };
    let m = Mapping {
        surface: s.surface,
        du: 0.0,
        light: &unlit,
    };
    let top = o.top.max(o.height()).max(1e-3);
    // The structure's painting runs up one pier, round the head and down
    // the other as one band (as a moulding would): across the band from
    // the opening's edge to the frame's, along it from foot to foot.
    let across = o.hole.max(o.outer).max(1e-3);
    let band = |x: f32| (0.5 - x.abs() / (2.0 * across)).clamp(0.0, 1.0);
    let (inner, outer) = (band(o.half), band(o.outer));
    let mids: Vec<f32> = {
        let mut along = vec![o.jamb_top];
        for pair in o.head.windows(2) {
            let mid = |(i, o): (Vec2, Vec2)| (i + o) * 0.5;
            let step = (mid(pair[1]) - mid(pair[0])).length();
            along.push(along.last().copied().unwrap_or(0.0) + step);
        }
        along
    };
    let whole = mids.last().copied().unwrap_or(0.0) + o.jamb_top;
    let v_at = |along: f32| (1.0 - along / whole.max(1e-3)).clamp(0.0, 1.0);
    let depth = GATE_DEPTH;
    // The piers, then the head's voussoirs (a block each, its key a step
    // lighter), each a prism through the gate's depth, with its corners'
    // places on the band.
    type Piece = ([Vec2; 4], [[f32; 2]; 4], f32);
    let mut pieces: Vec<Piece> = [-1.0f32, 1.0]
        .iter()
        .enumerate()
        .map(|(i, &side)| {
            let (a, b) = (side * o.half, side * o.outer);
            let (a, b) = (a.min(b), a.max(b));
            let pts = [
                Vec2::new(a, 0.0),
                Vec2::new(b, 0.0),
                Vec2::new(b, o.jamb_top),
                Vec2::new(a, o.jamb_top),
            ];
            let along = |y: f32| if side < 0.0 { y } else { whole - y };
            (
                pts,
                pts.map(|v| [band(v.x), v_at(along(v.y))]),
                STEPS[i * 2],
            )
        })
        .collect();
    for (i, pair) in o.head.windows(2).enumerate() {
        let ((i0, o0), (i1, o1)) = (pair[0], pair[1]);
        let key = o.keystone == Some(i);
        let st = STEPS[(i + 1) % 3] * if key { 1.06 } else { 1.0 };
        let (v0, v1) = (v_at(mids[i]), v_at(mids[i + 1]));
        pieces.push((
            [i0, i1, o1, o0],
            [[inner, v0], [inner, v1], [outer, v1], [outer, v0]],
            st,
        ));
    }
    // The mark on its key member, unraked: no light falls through a
    // walled-up arch.
    let key = 2 + key_piece(o);
    if let Some(&(pts, uvs, st)) = pieces.get(key) {
        cut_mark(
            members,
            &gate,
            -depth * 0.5,
            pts,
            uvs,
            &|v| m.color(v, top, 1.0, st),
            mark_centre(o),
            false,
            -gate.f,
        );
    }
    for (pts, uvs, st) in pieces {
        let c = |v: Vec2, part: f32| m.color(v, top, part, st);
        for (d, toward) in [(-depth * 0.5, -gate.f), (depth * 0.5, gate.f)] {
            face(
                members,
                pts.map(|v| gate.at(v.x, v.y, d)),
                uvs,
                pts.map(|v| c(v, 1.0)),
                toward,
            );
        }
        let body = (pts[0] + pts[1] + pts[2] + pts[3]) * 0.25;
        for k in 0..4 {
            let (a, b) = (pts[k], pts[(k + 1) % 4]);
            if (b - a).length_squared() < 1e-10 {
                continue;
            }
            // An underside (facing down into the opening) in its shade.
            let toward = away(&gate, a, b, body);
            let part = if toward.y < -0.3 { SOFFIT } else { RETURN };
            let lift = [0.0, depth / whole.max(1e-3)];
            let (ua, ub) = (uvs[k], uvs[(k + 1) % 4]);
            face(
                members,
                [
                    gate.at(a.x, a.y, -depth * 0.5),
                    gate.at(b.x, b.y, -depth * 0.5),
                    gate.at(b.x, b.y, depth * 0.5),
                    gate.at(a.x, a.y, depth * 0.5),
                ],
                [
                    ua,
                    ub,
                    [ub[0], (ub[1] + lift[1]).min(1.0)],
                    [ua[0], (ua[1] + lift[1]).min(1.0)],
                ],
                [c(a, part), c(b, part), c(b, part * 0.8), c(a, part * 0.8)],
                toward,
            );
        }
    }
    let outline = o.outline();
    // The wall's own texture, run on into the opening; folded round its
    // edges into the reveals and the sill, as if the wall turned in.
    let uv = |v: Vec2| match wall {
        Some(w) => w.uv(v.x, v.y),
        None => [v.x + 0.5, 1.0 - v.y],
    };
    let c = |y: f32| {
        grey(
            BLIND_SEAL_LIGHT[0]
                + (BLIND_SEAL_LIGHT[1] - BLIND_SEAL_LIGHT[0]) * (y / o.height().max(1e-3)),
        )
    };
    for pair in outline.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let pts = [Vec2::new(a.x, 0.0), Vec2::new(b.x, 0.0), b, a];
        face(
            seal,
            pts.map(|v| p.at(v.x, v.y, BLIND_SEAL)),
            pts.map(uv),
            pts.map(|v| c(v.y)),
            -p.f,
        );
    }
    let body = outline.iter().copied().sum::<Vec2>() / outline.len() as f32;
    let depth = BLIND_SEAL + BLIND_OUT;
    let reveal = |d: f32| {
        grey(BLIND_REVEAL[0] + (BLIND_REVEAL[1] - BLIND_REVEAL[0]) * ((BLIND_SEAL - d) / depth))
    };
    for pair in outline.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let along = (b - a).normalize_or_zero();
        if along == Vec2::ZERO {
            continue;
        }
        // Out from the opening, into the wall.
        let mut n = Vec2::new(-along.y, along.x);
        if n.dot((a + b) * 0.5 - body) < 0.0 {
            n = -n;
        }
        let fold = |v: Vec2, d: f32| uv(v + n * (BLIND_SEAL - d));
        face(
            seal,
            [
                p.at(a.x, a.y, -BLIND_OUT),
                p.at(b.x, b.y, -BLIND_OUT),
                p.at(b.x, b.y, BLIND_SEAL),
                p.at(a.x, a.y, BLIND_SEAL),
            ],
            [
                fold(a, -BLIND_OUT),
                fold(b, -BLIND_OUT),
                fold(b, BLIND_SEAL),
                fold(a, BLIND_SEAL),
            ],
            [
                reveal(-BLIND_OUT),
                reveal(-BLIND_OUT),
                reveal(BLIND_SEAL),
                reveal(BLIND_SEAL),
            ],
            -(p.r * n.x + Vec3::Y * n.y),
        );
    }
    let foot = |x: f32, d: f32| uv(Vec2::new(x, -(BLIND_SEAL - d)));
    // Its sill worn as every arch's is; no light from beyond falls on it.
    worn_sill(
        seal,
        p,
        (o.half, -BLIND_OUT, BLIND_SEAL, BLIND_SILL_HIGH),
        BLIND_SILL,
        &foot,
        false,
    );
}

/// How deep a gate standing free is, front to back.
pub(crate) const GATE_DEPTH: f32 = 0.1;
/// Its mark's middle lies this far under the top of its head.
const STANDING_MARK_DOWN: f32 = 0.08;

/// A gate standing free (the ruins' trilithon, a dream's portal, a way on
/// with no rock to cut into): two piers and a head, faced both ways,
/// centred on the plane. Its opening is `o`'s.
pub(crate) fn add_standing(members: &mut QuadBuilder, p: &Plane, o: &Opening, s: &WayStyle) {
    let m = Mapping {
        surface: s.surface,
        du: 0.0,
        light: &unlit,
    };
    let depth = GATE_DEPTH;
    let q = |v: Vec2| v;
    let parts: Vec<[Vec2; 4]> = {
        let mut v = Vec::new();
        for side in [-1.0f32, 1.0] {
            let (a, b) = (side * o.half, side * o.outer);
            let (a, b) = (a.min(b), a.max(b));
            v.push([
                Vec2::new(a, 0.0),
                Vec2::new(b, 0.0),
                Vec2::new(b, o.jamb_top),
                Vec2::new(a, o.jamb_top),
            ]);
        }
        let (h, y0, y1) = (o.hole, o.jamb_top, o.crown.max(o.jamb_top) + 0.16);
        v.push([
            Vec2::new(-h, y0),
            Vec2::new(h, y0),
            Vec2::new(h, y1),
            Vec2::new(-h, y1),
        ]);
        v
    };
    for (i, pts) in parts.into_iter().enumerate() {
        let st = STEPS[i % 3];
        let pts = pts.map(q);
        let top = o.top;
        let c = |v: Vec2, part: f32| m.color(v, top, part, st);
        // The head is its key member: the mark on its face toward you,
        // raked by the light of where it leads.
        if i == 2 {
            cut_mark(
                members,
                p,
                -depth * 0.5,
                pts,
                pts.map(|v| m.front(v.x, v.y, v.y, v.x)),
                &|v| c(v, 1.0),
                Vec2::new(0.0, pts[2].y - STANDING_MARK_DOWN),
                true,
                -p.f,
            );
        }
        for (d, toward) in [(-depth * 0.5, -p.f), (depth * 0.5, p.f)] {
            face(
                members,
                pts.map(|v| p.at(v.x, v.y, d)),
                pts.map(|v| m.front(v.x, v.y, v.y, v.x)),
                pts.map(|v| c(v, 1.0)),
                toward,
            );
        }
        // Its four sides.
        for k in 0..4 {
            let (a, b) = (pts[k], pts[(k + 1) % 4]);
            let along = (b - a).normalize_or_zero();
            let n2 = Vec2::new(along.y, -along.x);
            let toward = (p.r * n2.x + Vec3::Y * n2.y).normalize_or_zero();
            face(
                members,
                [
                    p.at(a.x, a.y, -depth * 0.5),
                    p.at(b.x, b.y, -depth * 0.5),
                    p.at(b.x, b.y, depth * 0.5),
                    p.at(a.x, a.y, depth * 0.5),
                ],
                [
                    m.side(0.0, a.y, a.y),
                    m.side(0.0, b.y, b.y),
                    m.side(depth, b.y, b.y),
                    m.side(depth, a.y, a.y),
                ],
                [c(a, RETURN), c(b, RETURN), c(b, RETURN), c(a, RETURN)],
                toward,
            );
        }
    }
}

/// The glimpse's card: the opening's `outline`, `d` deep, its texture the
/// `square` (half its side, its middle's height) the glimpse is painted
/// on; a fan from inside it, so it needs no cut-out (and outset a hair, so
/// no crack shows at its rim).
pub(crate) fn add_card(
    into: &mut QuadBuilder,
    p: &Plane,
    outline: &[Vec2],
    d: f32,
    square: (f32, f32),
) {
    let (half, mid) = square;
    let uv = |v: Vec2| {
        [
            (v.x + half) / (2.0 * half),
            1.0 - (v.y - (mid - half)) / (2.0 * half),
        ]
    };
    let height = outline.iter().map(|v| v.y).fold(0.0, f32::max);
    let centre = Vec2::new(0.0, height * 0.4);
    let out = |v: Vec2| centre + (v - centre) * 1.02;
    let mut pts: Vec<Vec2> = outline.iter().map(|&v| out(v)).collect();
    // Closed along the floor too.
    pts.push(pts[0]);
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let corners = [centre, a, b, b];
        face(
            into,
            corners.map(|v| p.at(v.x, v.y.max(0.0), d)),
            corners.map(uv),
            [[1.0; 4]; 4],
            -p.f,
        );
    }
}

/// The classic dungeon's wall round an arch: three quads round the frame's
/// rectangle, shaded as its walls are, foot to top.
pub(crate) fn wall_with_hole(into: &mut QuadBuilder, p: &Plane, o: &Opening, foot: f32, top: f32) {
    let h = o.hole;
    let shade = |y: f32| foot + (top - foot) * y;
    let mut q = |u0: f32, u1: f32, y0: f32, y1: f32| {
        let pts = [
            Vec2::new(u0, y0),
            Vec2::new(u1, y0),
            Vec2::new(u1, y1),
            Vec2::new(u0, y1),
        ];
        face(
            into,
            pts.map(|v| p.at(v.x, v.y, 0.0)),
            pts.map(|v| [v.x + 0.5, 1.0 - v.y]),
            pts.map(|v| grey(shade(v.y))),
            -p.f,
        );
    };
    q(-0.5, -h, 0.0, WALL_HEIGHT);
    q(h, 0.5, 0.0, WALL_HEIGHT);
    q(-h, h, o.top, WALL_HEIGHT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrpg_core::Theme;

    fn styles() -> Vec<WayStyle> {
        let mut v: Vec<WayStyle> = Theme::ALL
            .iter()
            .map(|&t| crate::depth::way_style(Some(t)))
            .collect();
        v.push(crate::depth::way_style(None));
        v
    }

    #[test]
    fn every_opening_is_level_and_under_the_cornice() {
        for s in styles() {
            for grand in [false, true] {
                for seed in 0..20 {
                    let o = opening(&s, grand, seed, GridPos::new(3, 4));
                    for (i, h) in &o.head {
                        assert!(i.y > 0.3 && i.y <= o.top + 1e-4, "{s:?}: {i}");
                        assert!(h.y <= o.top + 1e-4, "{s:?}: {h}");
                        assert!(h.y >= i.y - 1e-4);
                        assert!(h.x.abs() <= o.hole + 1e-4);
                    }
                    assert!(o.half >= 0.25 && o.hole < 0.5);
                    if !grand {
                        assert!(o.top <= 0.86);
                    }
                    // Wide enough to walk through, tall enough to see
                    // through.
                    assert!(o.height() >= 0.6, "{s:?}");
                }
            }
        }
    }

    #[test]
    fn no_member_is_thinner_than_a_pixel_far_off() {
        for s in styles() {
            let o = opening(&s, false, 1, GridPos::new(0, 0));
            assert!(o.outer - o.half >= 0.03);
            for (i, h) in &o.head {
                // Every piece of the head is at least that deep, but where
                // a slab's ends meet the hole's sides.
                assert!((*h - *i).length() >= 0.03 || i.x.abs() >= o.outer, "{s:?}");
            }
        }
    }

    #[test]
    fn the_passage_stays_in_its_rock_and_the_arch_is_level() {
        let p = Plane {
            mid: Vec3::new(3.5, 0.0, 2.0),
            f: Vec3::NEG_Z,
            r: Vec3::X,
        };
        for s in styles() {
            for grand in [false, true] {
                let o = opening(&s, grand, 3, GridPos::new(3, 2));
                let (mut wall, mut floor, mut m, mut sill, mut glows) = Default::default();
                let light = WallLight {
                    color: &|_, _| [0.5, 0.5, 0.5, 1.0],
                    kept: &|_, _| [0.5, 0.5, 0.5, 1.0],
                    du: 0.0,
                };
                add_exit(
                    WayInto {
                        wall: &mut wall,
                        floor: &mut floor,
                        members: Some(&mut m),
                        sill: &mut sill,
                        glows: &mut glows,
                    },
                    &p,
                    &o,
                    &s,
                    &light,
                    7,
                    GridPos::new(3, 2),
                    Some(LinearRgba::WHITE),
                );
                let all: Vec<&QuadBuilder> = vec![&wall, &floor, &m, &sill];
                for b in all {
                    for v in &b.positions {
                        assert!((-1e-4..=WALL_HEIGHT + 1e-4).contains(&v[1]));
                        // Never past the rock cell's far edge, nor out of
                        // its own column.
                        assert!(v[2] >= 2.0 - 0.9 - 1e-4, "{v:?}");
                        assert!((v[0] - 3.5).abs() <= 0.5 + 1e-4, "{v:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_grand_arch_is_framed_floor_to_ceiling_and_glows_only_inside() {
        let p = Plane {
            mid: Vec3::new(3.5, 0.0, 2.0),
            f: Vec3::NEG_Z,
            r: Vec3::X,
        };
        for s in styles() {
            let o = opening(&s, true, 3, GridPos::new(3, 2));
            let (inner, outer) = o.pilaster.expect("pilasters");
            assert!(outer - inner >= 0.06 && outer < 0.5, "{s:?}");
            let (mut wall, mut floor, mut m, mut sill, mut glows) = Default::default();
            let light = WallLight {
                color: &|_, _| [0.5, 0.5, 0.5, 1.0],
                kept: &|_, _| [0.5, 0.5, 0.5, 1.0],
                du: 0.0,
            };
            add_exit(
                WayInto {
                    wall: &mut wall,
                    floor: &mut floor,
                    members: Some(&mut m),
                    sill: &mut sill,
                    glows: &mut glows,
                },
                &p,
                &o,
                &s,
                &light,
                7,
                GridPos::new(3, 2),
                Some(LinearRgba::WHITE),
            );
            // Members stand beside the jambs from the floor to the ceiling.
            let beside = |v: &[f32; 3]| (v[0] - 3.5).abs() >= inner - 1e-4;
            let ys: Vec<f32> = m
                .positions
                .iter()
                .filter(|v| beside(v))
                .map(|v| v[1])
                .collect();
            let (lo, hi) = ys
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), &y| (a.min(y), b.max(y)));
            assert!(lo < 1e-4 && hi > WALL_HEIGHT - 1e-4, "{s:?}: {lo}..{hi}");
            // No glow on the face of the stone: only under the key block,
            // inside the opening.
            for v in &glows.positions {
                assert!((v[0] - 3.5).abs() <= o.half + 1e-4, "{s:?}: {v:?}");
            }
        }
    }

    /// An exit built on the plane every test here uses, with `light` as the
    /// wall's light round it: (wall, floor, members, sill, card).
    fn built_exit(
        s: &WayStyle,
        grand: bool,
        light: &WallLight,
    ) -> (Plane, Opening, [QuadBuilder; 5]) {
        let p = Plane {
            mid: Vec3::new(3.5, 0.0, 2.0),
            f: Vec3::NEG_Z,
            r: Vec3::X,
        };
        let o = opening(s, grand, 3, GridPos::new(3, 2));
        let (mut wall, mut floor, mut m, mut sill, mut glows, mut card) = Default::default();
        add_exit(
            WayInto {
                wall: &mut wall,
                floor: &mut floor,
                members: Some(&mut m),
                sill: &mut sill,
                glows: &mut glows,
            },
            &p,
            &o,
            s,
            light,
            7,
            GridPos::new(3, 2),
            Some(LinearRgba::WHITE),
        );
        add_card(
            &mut card,
            &p,
            &o.passage_outline(),
            PASSAGE,
            card_square(&o),
        );
        (p, o, [wall, floor, m, sill, card])
    }

    /// Where (u across, y up, d in) a point lies in the arch's plane.
    fn in_plane(p: &Plane, v: Vec3) -> Vec3 {
        let w = v - p.mid;
        Vec3::new(w.dot(p.r), w.y, w.dot(p.f))
    }

    /// The members take the wall's own texels (where they are of the wall's
    /// surface, its planar mapping, so its courses run on across the
    /// joint; a timber member stays on its plank) and the wall's own light
    /// where they stand, a value step from it, never a light of their own.
    #[test]
    fn members_share_their_walls_texels_and_light() {
        let wall_light = |u: f32, y: f32| [0.2 + 0.5 * u, 0.3 + 0.4 * y, 0.45, 1.0];
        let light = WallLight {
            color: &wall_light,
            kept: &wall_light,
            du: 0.3,
        };
        let mut walled = 0;
        for s in styles() {
            for grand in [false, true] {
                let (p, _, [_, _, m, _, _]) = built_exit(&s, grand, &light);
                assert!(!m.positions.is_empty(), "{s:?}");
                for k in 0..m.positions.len() {
                    let v = in_plane(&p, Vec3::from(m.positions[k]));
                    // The mark's raked lip is lit by the arch's own light
                    // (`every_arch_carries_the_mark_on_its_key_member`).
                    let mark = [s.proud, s.proud + 0.012]
                        .iter()
                        .any(|pr| (v.z + pr + MARK_LIFT).abs() < 1e-5);
                    if mark {
                        continue;
                    }
                    let lit = wall_light(v.x + 0.5, v.y);
                    for (have, want) in m.colors[k].iter().zip(&lit[..3]) {
                        let step = have / want;
                        assert!((0.25..=1.15).contains(&step), "{s:?}: {step} at {v}");
                    }
                    let front = Vec3::from(m.normals[k]).dot(-p.f) > 0.99;
                    let uv = m.uvs[k];
                    match s.surface {
                        Surface::Wall if front => {
                            walled += 1;
                            let want = [v.x + 0.5 + light.du, 1.0 - v.y];
                            assert!(
                                (uv[0] - want[0]).abs() < 1e-4 && (uv[1] - want[1]).abs() < 1e-4,
                                "{s:?}: {uv:?} at {v}, the wall's is {want:?}"
                            );
                        }
                        Surface::Timber => {
                            assert!((0.03 - 1e-4..=0.18 + 1e-4).contains(&uv[0]), "{uv:?}")
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(walled > 0, "no member of the wall's own surface was seen");
    }

    /// Where a ray from `o` along `d` meets triangle `t`, if it does.
    fn meets(o: Vec3, d: Vec3, t: [Vec3; 3]) -> Option<f32> {
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let h = d.cross(e2);
        let a = e1.dot(h);
        if a.abs() < 1e-9 {
            return None;
        }
        let s = (o - t[0]) / a;
        let u = s.dot(h);
        let q = s.cross(e1);
        let v = d.dot(q);
        let t = e2.dot(q);
        (u >= -1e-5 && v >= -1e-5 && u + v <= 1.0 + 1e-5 && t > 1e-4).then_some(t)
    }

    /// Whether `v` lies inside the closed outline `poly`.
    fn within(poly: &[Vec2], v: Vec2) -> bool {
        let mut inside = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.y > v.y) != (b.y > v.y) && v.x < a.x + (v.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
        }
        inside
    }

    /// Looking into the way on from its cell or the cell before, every
    /// line of sight through the opening ends on the passage, the frame or
    /// the glimpse: nothing shows past the card, and no crack lets the dark
    /// through.
    #[test]
    fn nothing_shows_past_the_card() {
        let light = WallLight {
            color: &|_, _| [0.5, 0.5, 0.5, 1.0],
            kept: &|_, _| [0.5, 0.5, 0.5, 1.0],
            du: 0.0,
        };
        for s in styles() {
            for grand in [false, true] {
                let (p, o, parts) = built_exit(&s, grand, &light);
                let tris: Vec<[Vec3; 3]> = parts
                    .iter()
                    .flat_map(|b| b.positions.chunks(4))
                    .flat_map(|q| {
                        let v = q.iter().map(|c| Vec3::from(*c)).collect::<Vec<_>>();
                        [[v[0], v[1], v[2]], [v[0], v[2], v[3]]]
                    })
                    .collect();
                let outline = o.outline();
                let height = o.height();
                for back in [0.5, 1.5] {
                    let eye = p.at(0.0, crate::view::EYE_HEIGHT, -back - crate::view::EYE_BACK);
                    for j in 0..30 {
                        for i in 0..30 {
                            let u = -o.half + (i as f32 + 0.5) / 30.0 * 2.0 * o.half;
                            let y = (j as f32 + 0.5) / 30.0 * height;
                            let e = 0.01;
                            let clear = [(-e, -e), (e, -e), (e, e), (-e, e)]
                                .iter()
                                .all(|&(du, dy)| within(&outline, Vec2::new(u + du, y + dy)));
                            if !clear {
                                continue;
                            }
                            let dir = (p.at(u, y, 0.0) - eye).normalize();
                            let t = tris
                                .iter()
                                .filter_map(|&t| meets(eye, dir, t))
                                .fold(f32::MAX, f32::min);
                            assert!(t < f32::MAX, "{s:?}: through ({u}, {y}) nothing");
                            let d = in_plane(&p, eye + dir * t).z;
                            assert!(d <= PASSAGE + 1e-3, "{s:?}: ({u}, {y}) sees {d} in");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_toothed_head_is_never_a_pattern() {
        let s = WayStyle {
            form: WayForm::Jagged,
            surface: Surface::Wall,
            proud: 0.08,
            capital: false,
        };
        let heads: Vec<Vec<Vec2>> = (0..12)
            .map(|i| {
                let o = opening(&s, false, 5, GridPos::new(i, 2 * i));
                assert!(
                    o.vault
                        .is_some_and(|h| o.head.iter().all(|(t, _)| t.y >= h - 1e-4))
                );
                o.head.iter().map(|(t, _)| *t).collect()
            })
            .collect();
        // How many teeth, and how long, differs from arch to arch.
        let counts: std::collections::HashSet<usize> = heads.iter().map(Vec::len).collect();
        assert!(counts.len() >= 2, "{counts:?}");
        for h in &heads {
            let gaps: Vec<f32> = h.windows(2).map(|w| w[1].x - w[0].x).collect();
            let spread = gaps.iter().cloned().fold(f32::MIN, f32::max)
                - gaps.iter().cloned().fold(f32::MAX, f32::min);
            assert!(spread > 0.01, "evenly spaced teeth");
        }
    }

    /// How much of the arrival's first view (60 degrees up and down, the
    /// eye `EYE_BACK` behind the start's centre and `eye` up, 320 by 240)
    /// shows floor within `reach` of the afterglow's light `at`, standing
    /// before the arch `p` (looking away from it).
    fn afterglow_in_view(p: &Plane, at: Vec3, eye: f32, reach: f32) -> f32 {
        let start = p.mid - p.f * 0.5;
        let ahead = -p.f;
        let eye = start - ahead * crate::view::EYE_BACK + Vec3::Y * eye;
        let half = (crate::view::FOV_DEGREES.to_radians() * 0.5).tan();
        let (w, h) = (320, 240);
        let mut hit = 0;
        for j in 0..h {
            for i in 0..w {
                let x = ((i as f32 + 0.5) / w as f32 * 2.0 - 1.0) * half * w as f32 / h as f32;
                let y = (1.0 - (j as f32 + 0.5) / h as f32 * 2.0) * half;
                let right = ahead.cross(Vec3::Y);
                let dir = (ahead + right * x + Vec3::Y * y).normalize();
                if dir.y >= -1e-4 {
                    continue;
                }
                let q = eye + dir * (-eye.y / dir.y);
                // On the floor of the start's cell or the one ahead.
                let lateral = (q - start).dot(right).abs();
                let along = (q - start).dot(ahead);
                if lateral <= 0.5 && along <= 1.5 && q.distance(at) <= reach {
                    hit += 1;
                }
            }
        }
        hit as f32 / (w * h) as f32
    }

    #[test]
    fn the_afterglow_is_in_your_first_view() {
        let p = Plane {
            mid: Vec3::new(0.5, 0.0, 0.0),
            f: Vec3::Z,
            r: Vec3::NEG_X,
        };
        // A stage's sealed arch, and a dream's blind one, each from the
        // eye that arrives before it; the light reaches 1.6 at least
        // (`level.rs` cuts it no shorter where it would leak).
        for style in styles() {
            let o = opening(&style, false, 0, GridPos::new(0, 0));
            let (at, ahead) = afterglow_at(&p, &o, SEAL);
            assert!(at.y > 0.2 && at.y < o.height(), "{style:?}");
            assert!(ahead.dot(p.f) < -0.99, "it shines out of the arch");
            let seen = afterglow_in_view(&p, at, crate::view::EYE_HEIGHT, 1.6);
            assert!(seen >= 0.03, "{style:?}: {seen}");
        }
        let (o, _) = dream_portal();
        let (at, _) = afterglow_at(&p, &o, BLIND_GLOW);
        let seen = afterglow_in_view(&p, at, 0.75, 1.6);
        assert!(seen >= 0.03, "a dream: {seen}");
    }

    /// One of the mark's texels as built: its middle and corners (u
    /// across, y up, in the arch's plane), colours and UVs.
    type MarkQuad = (Vec2, [Vec2; 4], [[f32; 4]; 4], [[f32; 2]; 4]);

    /// The mark's quads in `into`: those whose four corners lie on the
    /// face `d` deep in the plane `p`, facing out of it.
    fn mark_quads(into: &QuadBuilder, p: &Plane, d: f32) -> Vec<MarkQuad> {
        let mut out = Vec::new();
        for q in 0..into.positions.len() / 4 {
            let k = |j: usize| q * 4 + j;
            let at: [Vec3; 4] = [0, 1, 2, 3].map(|j| in_plane(p, Vec3::from(into.positions[k(j)])));
            let facing = Vec3::from(into.normals[k(0)]).dot(-p.f) > 0.99;
            if !facing || at.iter().any(|v| (v.z - d).abs() > 2e-5) {
                continue;
            }
            let corners = at.map(|v| v.truncate());
            let mid = corners.iter().copied().sum::<Vec2>() / 4.0;
            out.push((
                mid,
                corners,
                [0, 1, 2, 3].map(|j| into.colors[k(j)]),
                [0, 1, 2, 3].map(|j| into.uvs[k(j)]),
            ));
        }
        out
    }

    /// The UV the face `d` deep in `into` (facing out of the plane `p`)
    /// has at `at`, as its triangles map it, if a face lies there.
    fn face_uv(into: &QuadBuilder, p: &Plane, d: f32, at: Vec2) -> Option<[f32; 2]> {
        for q in 0..into.positions.len() / 4 {
            let k = |j: usize| q * 4 + j;
            let pts: [Vec3; 4] =
                [0, 1, 2, 3].map(|j| in_plane(p, Vec3::from(into.positions[k(j)])));
            let facing = Vec3::from(into.normals[k(0)]).dot(-p.f) > 0.99;
            if !facing || pts.iter().any(|v| (v.z - d).abs() > 1e-5) {
                continue;
            }
            for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
                let (pa, pb, pc) = (pts[a].truncate(), pts[b].truncate(), pts[c].truncate());
                let (e1, e2, w) = (pb - pa, pc - pa, at - pa);
                let det = e1.x * e2.y - e1.y * e2.x;
                if det.abs() < 1e-12 {
                    continue;
                }
                let s = (w.x * e2.y - w.y * e2.x) / det;
                let t = (e1.x * w.y - e1.y * w.x) / det;
                if s < 1e-4 || t < 1e-4 || s + t > 1.0 - 1e-4 {
                    continue;
                }
                let uv = |i: usize, j: usize| into.uvs[k(i)][j];
                return Some(
                    [0, 1]
                        .map(|j| uv(a, j) + s * (uv(b, j) - uv(a, j)) + t * (uv(c, j) - uv(a, j))),
                );
            }
        }
        None
    }

    /// Texel cells (from the ring's middle, in texels), sorted.
    fn cells(of: impl Iterator<Item = Vec2>) -> Vec<(i32, i32)> {
        let mut v: Vec<(i32, i32)> = of
            .map(|c| ((c.x - 0.5).round() as i32, (c.y - 0.5).round() as i32))
            .collect();
        v.sort();
        v
    }

    /// The mark's texels as cut, about `centre`.
    fn shape_of(quads: &[MarkQuad], centre: Vec2) -> Vec<(i32, i32)> {
        cells(quads.iter().map(|(mid, ..)| (*mid - centre) / MARK_TEXEL))
    }

    /// The mark is one sign, the same everywhere: a small open ring, its
    /// gap at its foot, a texel of the kits wide.
    #[test]
    fn the_mark_is_a_small_open_ring() {
        for raked in [false, true] {
            let texels = mark_texels(raked);
            let groove: Vec<Vec2> = texels
                .iter()
                .filter(|(_, c)| *c == Cut::Groove)
                .map(|(v, _)| *v)
                .collect();
            assert!(groove.len() >= 12, "{}", groove.len());
            for v in &groove {
                assert!((v.length() - MARK_RADIUS).abs() < 0.5, "{v}");
            }
            // Round every way but one: a groove texel in each eighth of the
            // ring, but at its foot, which is open.
            let eighth = (std::f32::consts::PI / 8.0).cos();
            for e in 0..8 {
                let a =
                    (e as f32 + 0.5) / 8.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_8;
                let dir = Vec2::new(a.cos(), a.sin());
                let near = groove.iter().any(|v| v.normalize().dot(dir) > eighth);
                let foot = dir.y < -0.9;
                assert!(near || foot, "nothing toward {dir}");
            }
            assert!(
                !groove.iter().any(|v| v.x.abs() < 1.0 && v.y < 0.0),
                "its foot is open"
            );
            // As open as the sanctum's ring reads, seen from before it (its
            // foot hidden by the bright ring light standing before it):
            // the gap about a third of its width.
            let foot = groove
                .iter()
                .filter(|v| v.y < -MARK_RADIUS * 0.7)
                .map(|v| v.x.abs() - 0.5)
                .fold(f32::MAX, f32::min);
            let width = groove.iter().map(|v| v.x.abs() + 0.5).fold(0.0, f32::max);
            let share = foot / width;
            assert!((0.2..=0.4).contains(&share), "{share}");
            // Small: under a tenth of a cell across, so far off it is wear.
            let across = (MARK_RADIUS + 0.5) * 2.0 * MARK_TEXEL;
            assert!(across < 0.1, "{across}");
            // A lip catches the light only where it rakes the cut, and
            // only just above a cut (the light comes from below).
            for (v, c) in &texels {
                if *c == Cut::Lip {
                    assert!(raked);
                    assert!(groove.contains(&(*v - Vec2::Y)), "{v}");
                    assert!(!groove.contains(v));
                }
            }
        }
        // A shallow cut: within a step of the stone; only the raked lip
        // stands out of it.
        assert!((LIGHT_STEP * LIGHT_STEP..1.0).contains(&MARK_GROOVE));
        const { assert!(MARK_RAKE > 1.0 && MARK_RAKE <= 1.0 / (LIGHT_STEP * LIGHT_STEP * LIGHT_STEP)) };
    }

    /// Every arch's members carry the mark on their key member, in the
    /// member's own surface and texels and the stone's own light there: a
    /// way on's and the sealed arch you arrive through, a stage's grand
    /// arch, a gate standing free and a dream's walled-up arch. The cut is
    /// the same shape everywhere; it differs from the stone by at most a
    /// step, but where the arch's own light rakes it.
    #[test]
    fn every_arch_carries_the_mark_on_its_key_member() {
        let wall_light = |u: f32, y: f32| [0.2 + 0.5 * u, 0.3 + 0.4 * y, 0.45, 1.0];
        let light = WallLight {
            color: &wall_light,
            kept: &wall_light,
            du: 0.3,
        };
        let p = Plane {
            mid: Vec3::new(3.5, 0.0, 2.0),
            f: Vec3::NEG_Z,
            r: Vec3::X,
        };
        // Every step a block can take (a keystone's a step prouder).
        let steps: Vec<f32> = STEPS.iter().flat_map(|a| [*a, *a * 1.06]).collect();
        let mut shapes = std::collections::BTreeSet::new();
        let mut faced = 0;
        for s in styles() {
            for grand in [false, true] {
                for seed in 0..6 {
                    for exit in [true, false] {
                        if grand && !exit {
                            continue;
                        }
                        let cell = GridPos::new(3, 2 + seed as i32);
                        let o = opening(&s, grand, seed, cell);
                        let (mut wall, mut floor, mut m, mut sill, mut glows) = Default::default();
                        let into = WayInto {
                            wall: &mut wall,
                            floor: &mut floor,
                            members: Some(&mut m),
                            sill: &mut sill,
                            glows: &mut glows,
                        };
                        if exit {
                            let lead = Some(LinearRgba::WHITE);
                            add_exit(into, &p, &o, &s, &light, seed, cell, lead);
                        } else {
                            add_arrival(into, &p, &o, &s, &light, seed, cell);
                        }
                        let k = key_piece(&o);
                        if let Some(key) = o.keystone {
                            assert_eq!(k, key, "{s:?}");
                        }
                        let key = o.keystone == Some(k);
                        let front = -(s.proud + if key { 0.012 } else { 0.0 });
                        let quads = mark_quads(&m, &p, front - MARK_LIFT);
                        let what = format!("{s:?} grand {grand} seed {seed} exit {exit}");
                        assert_eq!(quads.len(), mark_texels(exit).len(), "{what}");
                        assert!(mark_quads(&wall, &p, front - MARK_LIFT).is_empty());
                        let centre = mark_centre(&o);
                        let want = cells(mark_texels(exit).iter().map(|(c, _)| *c));
                        assert_eq!(shape_of(&quads, centre), want, "{what}");
                        shapes.insert(shape_of(&quads, centre));
                        // On the key member's own face (a toothed head's
                        // teeth are one broken rock, flush with each other).
                        let piece = |k: usize| {
                            let ((i0, o0), (i1, o1)) = (o.head[k], o.head[k + 1]);
                            [i0, i1, o1, o0]
                        };
                        let polys: Vec<[Vec2; 4]> = match o.vault {
                            Some(_) => (0..o.head.len() - 1).map(piece).collect(),
                            None => vec![piece(k)],
                        };
                        for (mid, corners, colors, uvs) in &quads {
                            for c in corners {
                                let on = polys.iter().any(|poly| {
                                    within(poly, *c)
                                        || poly.iter().any(|q| (*q - *c).length() < 1e-4)
                                        || (0..4).any(|j| {
                                            let (a, b) = (poly[j], poly[(j + 1) % 4]);
                                            let t = ((*c - a).dot(b - a)
                                                / (b - a).length_squared().max(1e-12))
                                            .clamp(0.0, 1.0);
                                            (a + (b - a) * t - *c).length() < 1e-5
                                        })
                                });
                                assert!(on, "{what}: {c} off the key member {polys:?}");
                            }
                            // In its texels: the wall's own mapping, where
                            // the members are the wall's surface.
                            if s.surface == Surface::Wall {
                                for (c, uv) in corners.iter().zip(uvs) {
                                    let want = [c.x + 0.5 + light.du, 1.0 - c.y];
                                    assert!(
                                        (uv[0] - want[0]).abs() < 1e-4
                                            && (uv[1] - want[1]).abs() < 1e-4,
                                        "{what}: {uv:?}, the wall's {want:?}"
                                    );
                                }
                            }
                            // On every surface, the very texels of the face
                            // under it, as that face's triangles map them.
                            for (c, uv) in corners.iter().zip(uvs) {
                                let under = face_uv(&m, &p, front, *c);
                                if let Some(want) = under {
                                    assert!(
                                        (uv[0] - want[0]).abs() < 1e-3
                                            && (uv[1] - want[1]).abs() < 1e-3,
                                        "{what}: {uv:?} where the face under it has {want:?}"
                                    );
                                }
                                faced += usize::from(under.is_some());
                            }
                            // The stone's own light there, cut: against
                            // the light and shade the key block's face has
                            // there, at its step.
                            let c = corners[0];
                            let lit = wall_light(c.x + 0.5, c.y);
                            let have = colors[0][0] / (lit[0] * member_shade(c.y, o.top, 1.0));
                            let cut = |f: f32| steps.iter().any(|st| (have / st - f).abs() < 1e-3);
                            if cut(MARK_GROOVE) {
                                continue;
                            }
                            let under = (*mid - centre) / MARK_TEXEL - Vec2::Y;
                            let raked = exit
                                && mark_texels(true).iter().any(|(c, cut)| {
                                    *cut == Cut::Groove && (*c - under).length() < 1e-3
                                });
                            assert!(
                                raked && cut(MARK_RAKE),
                                "{what}: a texel at {have} off the stone where no light rakes it"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(shapes.len(), 2, "one shape (and its raked lip) everywhere");
        assert!(
            faced > 1000,
            "{faced} of the mark's corners found on a face"
        );
        // A gate standing free (the ruins', a dream's, a way on with no rock
        // round it) carries it on its head, raked by the light of where it
        // leads; a dream's walled-up arch on its keystone, unraked.
        let mut gates = vec![ruins_gate(), dream_portal()];
        gates.extend(
            styles()
                .into_iter()
                .map(|s| (opening(&s, false, 1, GridPos::new(0, 0)), s)),
        );
        for (o, s) in &gates {
            let mut m = QuadBuilder::default();
            add_standing(&mut m, &p, o, s);
            let quads = mark_quads(&m, &p, -GATE_DEPTH * 0.5 - MARK_LIFT);
            assert_eq!(quads.len(), mark_texels(true).len(), "{s:?}");
        }
        let (o, s) = dream_portal();
        let (mut m, mut seal) = Default::default();
        add_blind(&mut m, &mut seal, &p, &o, &s, None);
        let gate = Plane {
            mid: p.mid - p.f * (BLIND_OUT + GATE_DEPTH * 0.5),
            ..p
        };
        let quads = mark_quads(&m, &gate, -GATE_DEPTH * 0.5 - MARK_LIFT);
        let want = cells(mark_texels(false).iter().map(|(c, _)| *c));
        assert_eq!(shape_of(&quads, mark_centre(&o)), want);
    }

    /// A sill's top as built: each vertex (u across, y up, d in) and its
    /// light.
    type SillTop = Vec<(Vec3, f32)>;

    /// Check a worn sill's top: `half` across, `high` at its unworn ends;
    /// its back edge `back` lighter than its front (or alike).
    fn worn(top: &SillTop, half: f32, high: f32, back: Option<f32>, what: &str) {
        assert!(!top.is_empty(), "{what}");
        let low = top.iter().map(|(v, _)| v.y).fold(f32::MAX, f32::min);
        assert!(low > 0.0, "{what}: worn through to the floor");
        let dish = high - low;
        assert!(
            (dish - SILL_DISH).abs() < SILL_DISH * 0.15,
            "{what}: {dish}"
        );
        for (v, _) in top.iter().filter(|(v, _)| v.x.abs() > half - 1e-4) {
            assert!((v.y - high).abs() < 1e-5, "{what}: its ends unworn, {v}");
        }
        // The deepest wear is in the middle, and the stone lightest there.
        let deepest = top.iter().min_by(|a, b| a.0.y.total_cmp(&b.0.y)).unwrap();
        assert!(deepest.0.x.abs() < half * 0.25, "{what}: {}", deepest.0);
        let light = |keep: &dyn Fn(&Vec3) -> bool, most: bool| {
            let it = top.iter().filter(|(v, _)| keep(v)).map(|e| e.1);
            if most {
                it.fold(0.0, f32::max)
            } else {
                it.fold(f32::MAX, f32::min)
            }
        };
        let ends = light(&|v| v.x.abs() > half - 1e-4, false);
        let middle = light(&|v| v.x.abs() < half * 0.25, true);
        assert!(middle >= ends * (1.0 + SILL_POLISH * 0.8), "{what}");
        // Its back edge against its front, at its middle.
        let (front, rear) = top.iter().fold((f32::MAX, f32::MIN), |(a, b), (v, _)| {
            (a.min(v.z), b.max(v.z))
        });
        let edge = |d: f32| light(&|v| (v.z - d).abs() < 1e-4 && v.x.abs() < 1e-4, true);
        match back {
            Some(more) => assert!(edge(rear) >= edge(front) * (1.0 + more), "{what}"),
            None => assert!((edge(rear) - edge(front)).abs() < 1e-5, "{what}"),
        }
    }

    /// Every way on's and arrival's sill is worn by countless crossings:
    /// dished in its middle where feet go and polished a little lighter
    /// there, still clear of the floor; a way on's catches a thin line of
    /// the light from beyond along its back, a sealed one's none. A dream's
    /// walled-up arch's sill is worn too.
    #[test]
    fn every_sill_is_dished_and_polished_where_feet_go() {
        let light = WallLight {
            color: &|_, _| [0.5, 0.5, 0.5, 1.0],
            kept: &|_, _| [0.5, 0.5, 0.5, 1.0],
            du: 0.0,
        };
        let p = Plane {
            mid: Vec3::new(3.5, 0.0, 2.0),
            f: Vec3::NEG_Z,
            r: Vec3::X,
        };
        let tops = |b: &QuadBuilder| -> SillTop {
            (0..b.positions.len())
                .filter(|&k| Vec3::from(b.normals[k]).y > 0.9)
                .map(|k| (in_plane(&p, Vec3::from(b.positions[k])), b.colors[k][0]))
                .collect()
        };
        for s in styles() {
            for exit in [true, false] {
                let cell = GridPos::new(3, 2);
                let o = opening(&s, false, 2, cell);
                let (mut wall, mut floor, mut m, mut sill, mut glows) = Default::default();
                let into = WayInto {
                    wall: &mut wall,
                    floor: &mut floor,
                    members: Some(&mut m),
                    sill: &mut sill,
                    glows: &mut glows,
                };
                if exit {
                    let lead = Some(LinearRgba::WHITE);
                    add_exit(into, &p, &o, &s, &light, 2, cell, lead);
                } else {
                    add_arrival(into, &p, &o, &s, &light, 2, cell);
                }
                let what = format!("{s:?} exit {exit}");
                let back = exit.then_some(SILL_LINE.1 * 0.9);
                worn(&tops(&sill), o.half, SILL_HEIGHT, back, &what);
            }
        }
        let (o, s) = dream_portal();
        let (mut m, mut seal) = Default::default();
        add_blind(&mut m, &mut seal, &p, &o, &s, None);
        let top: SillTop = tops(&seal)
            .into_iter()
            .filter(|(v, _)| v.y < BLIND_SILL_HIGH + 1e-4 && v.y > 0.0)
            .collect();
        worn(
            &top,
            o.half,
            BLIND_SILL_HIGH,
            None,
            "a dream's walled-up arch",
        );
    }

    /// An arch's members take the kept light (the wall's, free of its
    /// decay), and the wall round them, its spandrels, keeps the decay: a
    /// sooted, grimed wall round clean stone.
    #[test]
    fn the_members_are_kept_and_the_wall_round_them_is_not() {
        let kept = |u: f32, y: f32| [0.3 + 0.4 * u, 0.4 + 0.3 * y, 0.5, 1.0];
        // The same wall, sooted and grimed to a tenth of it.
        let decayed = |u: f32, y: f32| {
            let k = kept(u, y);
            [k[0] * 0.1, k[1] * 0.1, k[2] * 0.1, 1.0]
        };
        let light = WallLight {
            color: &decayed,
            kept: &kept,
            du: 0.0,
        };
        let p = Plane {
            mid: Vec3::new(3.5, 0.0, 2.0),
            f: Vec3::NEG_Z,
            r: Vec3::X,
        };
        for s in styles() {
            for exit in [true, false] {
                let cell = GridPos::new(3, 2);
                let o = opening(&s, false, 4, cell);
                let (mut wall, mut floor, mut m, mut sill, mut glows) = Default::default();
                let into = WayInto {
                    wall: &mut wall,
                    floor: &mut floor,
                    members: Some(&mut m),
                    sill: &mut sill,
                    glows: &mut glows,
                };
                if exit {
                    let lead = Some(LinearRgba::WHITE);
                    add_exit(into, &p, &o, &s, &light, 4, cell, lead);
                } else {
                    add_arrival(into, &p, &o, &s, &light, 4, cell);
                }
                assert!(!m.positions.is_empty());
                for k in 0..m.positions.len() {
                    let v = in_plane(&p, Vec3::from(m.positions[k]));
                    let ratio = m.colors[k][1] / kept(v.x + 0.5, v.y)[1];
                    // A member's shade and step (its underside darkest,
                    // its foot in contact shade), or its mark's cut: never
                    // down at the decayed wall's tenth.
                    assert!(ratio > 0.3, "{s:?}: {ratio} at {v}");
                }
                // The spandrels, flush with the wall's face, are the wall's.
                let mut spandrels = 0;
                for k in 0..wall.positions.len() {
                    let v = in_plane(&p, Vec3::from(wall.positions[k]));
                    let front = Vec3::from(wall.normals[k]).dot(-p.f) > 0.99;
                    if front && v.z.abs() < 1e-5 {
                        spandrels += 1;
                        let want = decayed(v.x + 0.5, v.y)[1];
                        assert!((wall.colors[k][1] - want).abs() < 1e-5, "{s:?} at {v}");
                    }
                }
                assert!(spandrels > 0, "{s:?}");
            }
        }
    }
}
