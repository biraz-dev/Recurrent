//! Small life: the creatures too small to fight (a rat, bats, moths) and
//! whatever stirs a prop (a chain in a draught). It moves a prop only
//! through its `prop_view::Sway`. Nothing lives here yet.

use bevy::prelude::*;

pub struct LifePlugin;

impl Plugin for LifePlugin {
    fn build(&self, _app: &mut App) {}
}

/// How a prop moves by itself. Nothing does yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {}

/// How `place`'s prop `name` moves by itself, if it does: a prop that
/// moves is drawn as an entity of its own (`prop_view.rs`), never merged
/// into a shared mesh.
pub fn motion_of(_place: &str, _name: &str) -> Option<Motion> {
    None
}
