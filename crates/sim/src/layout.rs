//! Builds a room for one visit: fills its plots with setpieces and flips it left to right.

use glam::Vec2;

use crate::content::{
    Decor, GroundPatch, HazardItem, HazardSpot, Inlay, Obstacle, Plot, Point, Pond, Post,
    ShapeDefinition, StampDefinition,
};

/// Anything with a place in a room, which can be flipped left to right and then moved.
trait Place {
    fn place(&mut self, flip: bool, by: Vec2);
}

impl Place for Point {
    fn place(&mut self, flip: bool, by: Vec2) {
        if flip {
            self.0 = -self.0;
        }
        self.0 += by.x;
        self.1 += by.y;
    }
}

/// Turns are mirrored along with positions.
fn turn(degrees: &mut f32, flip: bool) {
    if flip {
        *degrees = -*degrees;
    }
}

impl Place for Obstacle {
    fn place(&mut self, flip: bool, by: Vec2) {
        match self {
            Self::Pillar { center, .. } => center.place(flip, by),
            Self::Wall { points, .. } => points.iter_mut().for_each(|p| p.place(flip, by)),
        }
    }
}

impl Place for Pond {
    fn place(&mut self, flip: bool, by: Vec2) {
        self.center.place(flip, by);
    }
}

impl Place for GroundPatch {
    fn place(&mut self, flip: bool, by: Vec2) {
        self.center.place(flip, by);
        turn(&mut self.rotation_deg, flip);
        if let Some(dir) = &mut self.dir {
            dir.place(flip, Vec2::ZERO);
        }
    }
}

impl Place for HazardItem {
    fn place(&mut self, flip: bool, by: Vec2) {
        self.at.place(flip, by);
        turn(&mut self.rotation_deg, flip);
    }
}

impl Place for HazardSpot {
    fn place(&mut self, flip: bool, by: Vec2) {
        self.at.place(flip, by);
        turn(&mut self.rotation_deg, flip);
    }
}

impl Place for Post {
    fn place(&mut self, flip: bool, by: Vec2) {
        self.at.place(flip, by);
    }
}

impl Place for Decor {
    fn place(&mut self, flip: bool, by: Vec2) {
        self.at.place(flip, by);
        turn(&mut self.turn_deg, flip);
    }
}

impl Place for Inlay {
    fn place(&mut self, flip: bool, by: Vec2) {
        match self {
            Self::Strip {
                center,
                rotation_deg,
                ..
            } => {
                center.place(flip, by);
                turn(rotation_deg, flip);
            }
            Self::Ring { center, .. } => center.place(flip, by),
        }
    }
}

fn add<T: Place + Clone>(to: &mut Vec<T>, from: &[T], flip: bool, by: Vec2) {
    to.extend(from.iter().map(|item| {
        let mut item = item.clone();
        item.place(flip, by);
        item
    }));
}

fn flip_all<T: Place>(items: &mut [T]) {
    items.iter_mut().for_each(|i| i.place(true, Vec2::ZERO));
}

/// `room` with each plot filled by the stamp `pick` chooses for it, then flipped if asked.
/// The result has no plots left.
pub fn compose<'a>(
    room: &ShapeDefinition,
    flip: bool,
    mut pick: impl FnMut(&Plot) -> Option<&'a StampDefinition>,
) -> ShapeDefinition {
    let mut built = room.clone();
    for plot in std::mem::take(&mut built.plots) {
        let Some(stamp) = pick(&plot) else {
            continue;
        };
        let at = Vec2::from(plot.at);
        add(&mut built.obstacles, &stamp.obstacles, plot.flip, at);
        add(&mut built.water, &stamp.water, plot.flip, at);
        add(&mut built.patches, &stamp.patches, plot.flip, at);
        add(&mut built.hazards, &stamp.hazards, plot.flip, at);
        add(&mut built.spots, &stamp.spots, plot.flip, at);
        add(&mut built.posts, &stamp.posts, plot.flip, at);
        add(&mut built.decor, &stamp.decor, plot.flip, at);
    }
    if flip {
        flip_all(&mut built.boundary);
        // Keeps the outline winding the same way round.
        built.boundary.reverse();
        built.entrance.place(true, Vec2::ZERO);
        flip_all(&mut built.exits);
        // Doors stay in left to right order, so the last is still the right-hand one.
        built.exits.reverse();
        flip_all(&mut built.obstacles);
        flip_all(&mut built.water);
        flip_all(&mut built.patches);
        flip_all(&mut built.hazards);
        flip_all(&mut built.spots);
        flip_all(&mut built.posts);
        flip_all(&mut built.decor);
        flip_all(&mut built.inlays);
    }
    built
}
