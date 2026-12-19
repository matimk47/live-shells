//! Breakable clutter. It blocks nothing, draws no aim and hides no one: it only shatters when
//! something quick goes through it.

use glam::Vec2;

use crate::collision::closest_on_segment;
use crate::content::{Decor, DecorKind};
use crate::game::Event;

/// The skater smashes things at this speed and above, and leaves them standing below it.
pub const SKATER_BREAK_SPEED: f32 = 4.0;
/// Loose bodies have to be flung this hard to do the same, so foes can walk their own rooms.
pub const BODY_BREAK_SPEED: f32 = 6.0;

/// One piece of clutter in a room.
#[derive(Debug, Clone, Copy)]
pub struct Prop {
    pub kind: DecorKind,
    pub pos: Vec2,
    /// Radians about the upright axis.
    pub turn: f32,
    pub broken: bool,
}

impl From<&Decor> for Prop {
    fn from(decor: &Decor) -> Self {
        Self {
            kind: decor.kind,
            pos: decor.at.into(),
            turn: decor.turn_deg.to_radians(),
            broken: false,
        }
    }
}

/// Breaks whatever a circle of `reach` touches as it moves from `a` to `b`.
pub fn shatter(props: &mut [Prop], a: Vec2, b: Vec2, reach: f32, events: &mut Vec<Event>) {
    for prop in props.iter_mut().filter(|p| !p.broken) {
        let near = closest_on_segment(prop.pos, a, b);
        if near.distance(prop.pos) <= prop.kind.radius() + reach {
            prop.broken = true;
            events.push(Event::PropBroken {
                pos: prop.pos,
                kind: prop.kind,
                push: (b - a).normalize_or_zero(),
            });
        }
    }
}

/// Breaks everything a burst reaches, throwing it away from the middle.
pub fn burst(props: &mut [Prop], center: Vec2, radius: f32, events: &mut Vec<Event>) {
    for prop in props.iter_mut().filter(|p| !p.broken) {
        if prop.pos.distance(center) <= radius + prop.kind.radius() {
            prop.broken = true;
            events.push(Event::PropBroken {
                pos: prop.pos,
                kind: prop.kind,
                push: (prop.pos - center).normalize_or(Vec2::X),
            });
        }
    }
}
