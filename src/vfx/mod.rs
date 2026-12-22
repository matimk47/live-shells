//! Visual effects, game feel and ambient motion: ribbon trails, recall preview ribbons,
//! particles, pond ripples, hitstop, micro screen shake, drifting motes and swaying grass.

mod clouds;
mod foliage;
mod glow;
mod indicators;
mod juice;
mod particles;
mod ribbons;
mod shots;
mod warnings;

use bevy::prelude::*;

pub use glow::Glows;
pub use juice::Shake;
pub(crate) use juice::{Hitstop, banked};
pub use particles::ParticleStore;
pub use warnings::{is_warning, strokes};

pub fn plugin(app: &mut App) {
    app.add_plugins((
        clouds::plugin,
        juice::plugin,
        foliage::plugin,
        glow::plugin,
        indicators::plugin,
        ribbons::plugin,
        particles::plugin,
        shots::plugin,
        warnings::plugin,
    ));
}
