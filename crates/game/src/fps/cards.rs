//! Creatures and loose things: flat pictures that turn to face the eye,
//! taken from the fort view's own sprites so they move and change alike.

use crate::motion::Glide;
use crate::render::TILE;
use bevy::asset::RenderAssetUsages;
use bevy::math::Affine2;
use bevy::prelude::*;
use sim::Folk;
use std::collections::HashMap;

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

/// The skin of each folk as the citizen art paints it.
pub const SKIN: [(Folk, [u8; 3], [u8; 3]); 9] = [
    (Folk::Men, [232, 186, 150], [92, 58, 34]),
    (Folk::Dwarf, [213, 156, 117], [131, 61, 39]),
    (Folk::Elf, [231, 199, 166], [153, 116, 61]),
    (Folk::Orc, [143, 163, 112], [54, 61, 50]),
    (Folk::Goblin, [163, 181, 83], [65, 65, 42]),
    (Folk::StagWildblood, [192, 151, 103], [96, 67, 49]),
    (Folk::HareWildblood, [214, 198, 176], [135, 115, 104]),
    (Folk::BoarWildblood, [169, 148, 130], [71, 58, 49]),
    (Folk::HalfElf, [234, 192, 158], [122, 86, 47]),
];
const ELDER_HAIR: [u8; 3] = [168, 164, 166];
const EYES: [u8; 3] = [30, 24, 24];
const SHADE: f32 = 0.81;

/// Paints hair over the face in the upper half of a strip of frames, and
/// says how many pixels it changed.
pub fn turn_round(rgba: &mut [u8], width: usize, folk: Folk, elder: bool) -> usize {
    let Some(&(_, skin, hair)) = SKIN.iter().find(|(f, ..)| *f == folk) else {
        return 0;
    };
    let hair = if elder { ELDER_HAIR } else { hair };
    let shade = skin.map(|c| (f32::from(c) * SHADE) as u8);
    let near = |a: &[u8], b: [u8; 3]| (0..3).all(|i| a[i].abs_diff(b[i]) <= 1);
    let height = rgba.len() / 4 / width.max(1);
    let mut changed = 0;
    for px in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .take(width * height / 2)
    {
        if px[3] > 0 && (near(px, skin) || near(px, shade) || near(px, EYES)) {
            px[..3].copy_from_slice(&hair);
            changed += 1;
        }
    }
    changed
}

/// Copies of the citizen strips seen from behind.
#[derive(Default)]
pub struct Backs(HashMap<AssetId<Image>, Handle<Image>>);

impl Backs {
    pub fn of(
        &mut self,
        front: &Handle<Image>,
        folk: Folk,
        elder: bool,
        images: &mut Assets<Image>,
    ) -> Handle<Image> {
        if let Some(back) = self.0.get(&front.id()) {
            return back.clone();
        }
        let Some(mut image) = images.get(front).cloned() else {
            return front.clone();
        };
        let width = image.width() as usize;
        if let Some(data) = image.data.as_mut() {
            turn_round(data, width, folk, elder);
        }
        image.asset_usage = RenderAssetUsages::default();
        let back = images.add(image);
        self.0.insert(front.id(), back.clone());
        back
    }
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
