//! Small icons for the labors, the needs and the goods, drawn in code like
//! the rest of the game's art. A labor or need is eight dots to a side and
//! a good six, each dot two pixels, so they come out 16 and 12 pixels.
//! `Icons` makes each image once; a cell that wants one carries an `Icon`.

use super::body::portrait;
use super::item_art::goods_icon_pixel;
use super::{CitizenLook, Facing, Rgb};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim::{MaterialId, Need};
use std::collections::HashMap;

/// A picture a cell can carry beside its words.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Icon {
    /// The labor at this place in `LABORS`.
    Labor(u8),
    Need(Need),
    Goods(MaterialId),
    /// The large drawing of a person.
    Person(CitizenLook),
}

/// Pixels to a dot.
const SCALE: usize = 2;
/// Dots to a side of a labor or need, and of a good.
const LARGE: usize = 8;
const SMALL: usize = 6;

type Art = [&'static str; LARGE];

const LABOR_ART: [Art; 11] = [
    // Mining: a pick.
    [
        ".sSSSs..", "S....sS.", ".....wS.", "....w..s", "...w....", "..w.....", ".w......",
        "w.......",
    ],
    // Hauling: a crate.
    [
        "........", "kkkkkkkk", "kWWWWWWk", "kWkkkkWk", "kWkwwkWk", "kWkkkkWk", "kWWWWWWk",
        "kkkkkkkk",
    ],
    // Building: bricks.
    [
        "rrr.rrr.", "rRr.rRr.", "........", ".rrr.rrr", ".rRr.rRr", "........", "rrr.rrr.",
        "rRr.rRr.",
    ],
    // Crafting: a chair.
    [
        ".w......", ".w......", ".w......", ".wwwwww.", ".wWWWWw.", ".wwwwww.", ".w....w.",
        ".w....w.",
    ],
    // Woodcutting: an axe.
    [
        "..ssS...", ".sSSSs..", ".sSSSsw.", "..sS.w..", "....w...", "...w....", "..w.....",
        ".w......",
    ],
    // Hunting: a bow and arrow.
    [
        "ww......", "w.w.....", "w..w..S.", "wssssssS", "w..w..S.", "w.w.....", "ww......",
        "........",
    ],
    // Farming: a sprout.
    [
        "...G....", "..GgG...", ".GgGGg..", "..gGg...", "...g....", "...w....", "..www...",
        ".wwwww..",
    ],
    // Taming: a heart.
    [
        ".rr..rr.", "rRRrrrrr", "rRrrrrrr", "rrrrrrrr", ".rrrrrr.", "..rrrr..", "...rr...",
        "........",
    ],
    // Writing: a page and a quill.
    [
        ".pppp...", ".pkkp..S", ".pppp.S.", ".pkkpS..", ".ppwS...", ".pw.....", ".w......",
        "........",
    ],
    // Smithing: an anvil.
    [
        "SSSSSSs.", "ssssssss", ".sssss..", "..sss...", "..sss...", ".sssss..", ".sssss..",
        "........",
    ],
    // Medicine: a cross.
    [
        "..rrrr..", "..rRRr..", "rrrRRrrr", "rRRRRRRr", "rRRRRRRr", "rrrRRrrr", "..rRRr..",
        "..rrrr..",
    ],
];

const NEED_ART: [Art; 3] = [
    // Hunger: an apple.
    [
        "....gg..", "...w.g..", ".rrrwrr.", "rRRrrrrr", "rRrrrrrr", "rrrrrrrr", ".rrrrrr.",
        "..rr.rr.",
    ],
    // Thirst: a drop.
    [
        "...bb...", "...bb...", "..bBBb..", ".bBBbbb.", ".bBbbbb.", ".bbbbbb.", "..bbbb..",
        "........",
    ],
    // Sleep: a moon.
    [
        "..yyyy..", ".yyY....", "yyY.....", "yy......", "yy......", "yyy.....", ".yyyyyy.",
        "..yyyy..",
    ],
];

fn palette(c: u8) -> Option<Rgb> {
    Some(match c {
        b'k' => [20, 18, 16],
        b'w' => [130, 90, 52],
        b'W' => [172, 126, 78],
        b's' => [150, 158, 172],
        b'S' => [214, 220, 232],
        b'r' => [190, 56, 60],
        b'R' => [232, 120, 110],
        b'g' => [70, 150, 70],
        b'G' => [120, 200, 90],
        b'y' => [226, 186, 60],
        b'Y' => [250, 230, 140],
        b'b' => [60, 120, 210],
        b'B' => [150, 200, 250],
        b'p' => [236, 230, 206],
        _ => return None,
    })
}

fn art_of(icon: Icon) -> Option<&'static Art> {
    match icon {
        Icon::Labor(i) => LABOR_ART.get(usize::from(i)),
        Icon::Need(need) => NEED_ART.get(Need::ALL.iter().position(|&n| n == need)?),
        Icon::Goods(_) | Icon::Person(_) => None,
    }
}

impl Icon {
    /// A person's drawing, the same whichever way their figure is turned.
    pub(crate) fn person(look: CitizenLook) -> Icon {
        Icon::Person(CitizenLook {
            facing: Facing::Front,
            ..look
        })
    }

    /// Pixels across and down.
    pub(crate) fn size(self) -> (usize, usize) {
        match self {
            Icon::Goods(_) => (SMALL * SCALE, SMALL * SCALE),
            Icon::Person(_) => (portrait::WIDE * SCALE, portrait::HIGH * SCALE),
            _ => (LARGE * SCALE, LARGE * SCALE),
        }
    }

    /// The dot `x`, `y` from the corner, none where the icon is clear.
    fn dot(self, x: usize, y: usize) -> Option<Rgb> {
        match self {
            Icon::Goods(material) => goods_icon_pixel(material, x, y),
            _ => palette(*art_of(self)?[y].as_bytes().get(x)?),
        }
    }

    /// RGBA, row by row from the top.
    pub(crate) fn rgba(self) -> Vec<u8> {
        let (wide, high) = self.size();
        let drawn = match self {
            Icon::Person(look) => portrait::portrait(look),
            _ => Vec::new(),
        };
        let mut out = Vec::with_capacity(wide * high * 4);
        for y in (0..high).map(|y| y / SCALE) {
            for x in (0..wide).map(|x| x / SCALE) {
                let dot = match drawn.get(y * wide / SCALE + x) {
                    Some(&c) => Some(c),
                    None => self.dot(x, y),
                };
                match dot {
                    Some([r, g, b]) => out.extend([r, g, b, 255]),
                    None => out.extend([0, 0, 0, 0]),
                }
            }
        }
        out
    }
}

/// The made images, each made the first time it is wanted.
#[derive(Resource, Default)]
pub(crate) struct Icons(HashMap<Icon, Handle<Image>>);

impl Icons {
    fn handle(&mut self, images: &mut Assets<Image>, icon: Icon) -> Handle<Image> {
        if matches!(icon, Icon::Person(_)) && !self.0.contains_key(&icon) {
            // Only the last person looked at is kept.
            self.0.retain(|i, _| !matches!(i, Icon::Person(_)));
        }
        self.0
            .entry(icon)
            .or_insert_with(|| {
                let (width, height) = icon.size();
                let mut image = Image::new(
                    Extent3d {
                        width: width as u32,
                        height: height as u32,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    icon.rgba(),
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD,
                );
                image.sampler = ImageSampler::nearest();
                images.add(image)
            })
            .clone()
    }
}

/// Marks a drawn icon whose picture is not yet set.
#[derive(Component)]
pub(crate) struct IconSlot(pub(crate) Icon);

/// Gives each new icon node its picture.
fn fill(
    mut icons: ResMut<Icons>,
    mut images: ResMut<Assets<Image>>,
    mut slots: Query<(&IconSlot, &mut ImageNode), Added<IconSlot>>,
) {
    for (slot, mut node) in &mut slots {
        node.image = icons.handle(&mut images, slot.0);
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Icons>().add_systems(Update, fill);
}
