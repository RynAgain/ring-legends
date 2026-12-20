//! Small icons for the labors, the needs and the goods, drawn in code like
//! the rest of the game's art. A labor or need is eight dots to a side and
//! a good six, each dot two pixels, so they come out 16 and 12 pixels.
//! `Icons` makes each image once; a cell that wants one carries an `Icon`.

use super::Rgb;
use super::item_art::goods_icon_pixel;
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
        Icon::Goods(_) => None,
    }
}

impl Icon {
    /// Pixels to a side.
    pub(crate) fn size(self) -> usize {
        match self {
            Icon::Goods(_) => SMALL * SCALE,
            _ => LARGE * SCALE,
        }
    }

    /// The pixel `x`, `y` from the corner, none where the icon is clear.
    pub(crate) fn pixel(self, x: usize, y: usize) -> Option<Rgb> {
        let (dx, dy) = (x / SCALE, y / SCALE);
        match self {
            Icon::Goods(material) => goods_icon_pixel(material, dx, dy),
            _ => palette(*art_of(self)?[dy].as_bytes().get(dx)?),
        }
    }

    /// RGBA, row by row from the top.
    pub(crate) fn rgba(self) -> Vec<u8> {
        let size = self.size();
        let mut out = Vec::with_capacity(size * size * 4);
        for y in 0..size {
            for x in 0..size {
                match self.pixel(x, y) {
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
        self.0
            .entry(icon)
            .or_insert_with(|| {
                let size = icon.size() as u32;
                let mut image = Image::new(
                    Extent3d {
                        width: size,
                        height: size,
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
