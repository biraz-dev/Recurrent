//! The integration rule, measured, for the tests: every piece (a carved
//! panel, a structure face or fixture part, a trim, the arch's ring, a
//! panel set into a floor, vines and ferns) takes the light, hue and value
//! of what it sits on, its host (the wall it is on or before, or the floor
//! under it).
//!
//! - **Value:** a piece's mean perceived lightness (OKLab L, which a
//!   speckled surface's mean linear light overstates) at its gain, against
//!   its host's at the host's, falls in its band.
//! - **Grain:** its contrast (the spread of its lightness over its mean)
//!   is within `CONTRAST_BAND` of its host's: a smooth slab on speckled
//!   rock reads as set in from elsewhere.
//! - **Hue:** graded as drawn (its role's saturation) and lit by the
//!   place's lights, its mean colour's OKLab hue is within `HUE_MOST` of
//!   its host's whenever both carry colour (`CHROMA_LEAST`).
//!
//! The stages that do not `depth::integrates` (`depth::LOOPS_OPEN`,
//! `depth::HELD_BACK`) are left to their own loops.

use bevy::prelude::*;
use zrpg_core::Theme;

use crate::textures::{oklab, opaque_colors};

pub(crate) const PANEL_BAND: (f32, f32) = (0.6, 1.1);
pub(crate) const STRUCTURE_MOST: f32 = 1.1;
pub(crate) const TRIM_BAND: (f32, f32) = (0.4, 1.05);
pub(crate) const INSET_BAND: (f32, f32) = (0.6, 1.1);
pub(crate) const FOLIAGE_MOST: f32 = 1.0;
pub(crate) const CONTRAST_BAND: (f32, f32) = (0.6, 1.4);
pub(crate) const HUE_MOST: f32 = 30.0;
pub(crate) const CHROMA_LEAST: f32 = 0.03;
/// Stages whose carvings and coursed brick are busier than the plain
/// ashlar they sit on, as carving and brick are: the grain test leaves
/// them to their own loop.
pub(crate) const CONTRASTY: &[Theme] = &[Theme::Tombs];

/// A surface's opaque pixels, in linear light, at a gain.
pub(crate) struct Piece {
    colors: Vec<Vec3>,
}

impl Piece {
    pub(crate) fn of(png: &[u8], gain: f32) -> Piece {
        Piece {
            colors: opaque_colors(png).into_iter().map(|c| c * gain).collect(),
        }
    }

    /// The rows of a 128 px square texture from `top` to `bottom` (as
    /// texture V, 0 at the top), at a gain: the band a trim shows.
    pub(crate) fn rows(png: &[u8], top: f32, bottom: f32, gain: f32) -> Piece {
        let all = opaque_colors(png);
        let side = (all.len() as f32).sqrt().round() as usize;
        let (from, to) = (
            (top * side as f32).round() as usize,
            (bottom * side as f32).round() as usize,
        );
        Piece {
            colors: all[from * side..to * side]
                .iter()
                .map(|c| *c * gain)
                .collect(),
        }
    }

    pub(crate) fn from_colors(colors: Vec<Vec3>) -> Piece {
        Piece { colors }
    }

    /// Its mean perceived lightness.
    pub(crate) fn lightness(&self) -> f32 {
        self.colors.iter().map(|c| oklab(*c).x).sum::<f32>() / self.colors.len().max(1) as f32
    }

    /// The perceived lightness below which `share` of its pixels fall.
    pub(crate) fn lightness_at(&self, share: f32) -> f32 {
        let mut l: Vec<f32> = self.colors.iter().map(|c| oklab(*c).x).collect();
        l.sort_by(f32::total_cmp);
        let i = ((l.len() as f32 * share) as usize).min(l.len().saturating_sub(1));
        l.get(i).copied().unwrap_or(0.0)
    }

    /// The spread of its lightness over its mean.
    pub(crate) fn contrast(&self) -> f32 {
        let l: Vec<f32> = self.colors.iter().map(|c| oklab(*c).x).collect();
        let mean = l.iter().sum::<f32>() / l.len().max(1) as f32;
        let var = l.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / l.len().max(1) as f32;
        var.sqrt() / mean.max(1e-6)
    }

    /// Its mean linear colour.
    pub(crate) fn mean(&self) -> Vec3 {
        self.colors.iter().copied().sum::<Vec3>() / self.colors.len().max(1) as f32
    }
}

/// The OKLab hue (degrees) and chroma of `mean` (linear), graded to
/// `saturation` (as the depth grade mixes toward its own luma) and lit by
/// `light`.
pub(crate) fn lit_hue(mean: Vec3, saturation: f32, light: Color) -> (f32, f32) {
    let luma = mean.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let graded = Vec3::splat(luma).lerp(mean, saturation);
    let l = light.to_linear();
    let lab = oklab(graded * Vec3::new(l.red, l.green, l.blue));
    (
        lab.z.atan2(lab.y).to_degrees().rem_euclid(360.0),
        lab.y.hypot(lab.z),
    )
}

/// How far apart two hues are, in degrees.
pub(crate) fn hue_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The largest hue gap between two mean colours (each graded to its own
/// saturation) under any of `lights`, counting only lights under which
/// both carry colour.
pub(crate) fn widest_gap(piece: (Vec3, f32), host: (Vec3, f32), lights: &[Color]) -> f32 {
    lights
        .iter()
        .map(|&light| {
            let (hp, cp) = lit_hue(piece.0, piece.1, light);
            let (hh, ch) = lit_hue(host.0, host.1, light);
            if cp >= CHROMA_LEAST && ch >= CHROMA_LEAST {
                hue_gap(hp, hh)
            } else {
                0.0
            }
        })
        .fold(0.0, f32::max)
}
