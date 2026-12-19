//! Visual effects, game feel and ambient motion: ribbon trails, recall preview ribbons,
//! particles, pond ripples, hitstop, micro screen shake, drifting motes and swaying grass.

mod clouds;
mod foliage;
mod glow;
mod indicators;
mod juice;
mod particles;
mod ribbons;

use bevy::prelude::*;

pub use glow::Glows;
pub use juice::Shake;
pub use particles::ParticleStore;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        clouds::plugin,
        juice::plugin,
        foliage::plugin,
        glow::plugin,
        indicators::plugin,
        ribbons::plugin,
        particles::plugin,
    ));
}
