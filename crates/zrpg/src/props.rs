//! Props in the six dungeon stages: what stands where on a stage floor.
//! It will plan a floor's props from its light rig and the player's path
//! and write them to `prop_view::Orders`. Nothing is planned yet.

use bevy::prelude::*;

pub struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, _app: &mut App) {}
}
