//! Creatures and loose things: flat pictures that turn to face the eye,
//! taken from the fort view's own sprites so they move and change alike.

use crate::motion::Glide;
use crate::render::{Facing, TILE};
use bevy::math::Affine2;
use bevy::prelude::*;

/// Which side of a walker the eye sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
    /// Crossing from the eye's right to its left, or the other way; the
    /// art faces right until flipped.
    Across {
        leftward: bool,
    },
}

/// `heading` is the walker's step and `to_walker` the way from the eye to
/// it, both on the map.
pub fn side(heading: Vec2, to_walker: Vec2) -> Side {
    if heading == Vec2::ZERO || to_walker == Vec2::ZERO {
        return Side::Front;
    }
    let (h, t) = (heading.normalize(), to_walker.normalize());
    let away = h.dot(t);
    if away > 0.7 {
        Side::Back
    } else if away < -0.7 {
        Side::Front
    } else {
        // Map y runs south, so the eye's right is (-t.y, t.x).
        Side::Across {
            leftward: h.dot(Vec2::new(-t.y, t.x)) < 0.0,
        }
    }
}

/// The drawing of a person for the side turned to the eye, and whether it
/// is mirrored. A beast has one drawing and keeps the flip it was given,
/// but across the eye.
pub fn shows(turned: Side, person: bool, flip: bool) -> (Facing, bool) {
    match turned {
        Side::Front if person => (Facing::Front, false),
        Side::Back if person => (Facing::Back, false),
        Side::Across { leftward } => (Facing::Side, leftward),
        _ => (Facing::Front, flip),
    }
}

/// The turn about the upright that faces a card at `card` toward `eye`.
pub fn facing(card: Vec3, eye: Vec3) -> Quat {
    Quat::from_rotation_y((eye.x - card.x).atan2(eye.z - card.z))
}

/// Where in map tiles the fort view draws `glide` now.
pub fn spot(glide: &Glide, now: f32, size: (i32, i32, i32)) -> Vec2 {
    let at = glide.at(now);
    let t = TILE as f32;
    Vec2::new(
        (at.x + size.0 as f32 * t / 2.0) / t,
        (size.1 as f32 * t / 2.0 - at.y) / t,
    )
}

/// Maps a unit card onto the part `rect` of a picture `of` pixels.
pub fn frame(rect: URect, of: UVec2, flip: bool) -> Affine2 {
    let of = of.as_vec2();
    let (min, size) = (rect.min.as_vec2() / of, rect.size().as_vec2() / of);
    let (from, across) = if flip {
        (min.x + size.x, -size.x)
    } else {
        (min.x, size.x)
    };
    Affine2::from_scale_angle_translation(Vec2::new(across, size.y), 0.0, Vec2::new(from, min.y))
}
