//! One picture holding every texture the fort needs, painted by the same
//! art as the fort view.

use crate::land::{Corners, Land};
use crate::render::baked::{ICE_HIDDEN, TOP_HIDDEN};
use crate::render::shapes::{Part, Stuff};
use crate::render::{
    Art, Decor, Goods, ItemLook, Mark, MechLook, PlotLook, Rgb, TreeLook, noise, scale, trunk_side,
};
use crate::render::{blood, flora, snow};
use crate::year::Year;
use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim::{Map, MaterialId, Piece, Pos, Shape, Tile, ZoneKind, material};
use std::collections::HashMap;

/// Pixels per texture edge.
const PX: usize = 32;
/// Textures along each edge of the atlas.
const ACROSS: usize = 32;
pub const SIDE: usize = PX * ACROSS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tex {
    /// A floor under a roof.
    Floor(MaterialId),
    /// Soil under the sky, as its corners have it, in one of [`GROUNDS`]
    /// paintings, and how much snow is left where some was taken.
    Ground(Corners, u8, Option<u8>),
    /// A built or frozen floor under the sky, and the top of a wall.
    Outdoor(Lies, MaterialId, Option<u8>),
    /// Rock or block, in one of a few paintings so no mark repeats tile
    /// after tile.
    Wall(MaterialId, u8),
    Unknown,
    Magma,
    /// A part of a piece with a shape of its own.
    Stuff(Stuff, MaterialId),
    /// Laid thinly over what is there.
    Over(Over),
    Tree(TreeLook),
    /// The side of a tree's trunk.
    Bark(TreeLook),
    Goods(Goods),
    Item(ItemLook),
    Plot(PlotLook),
    /// One colour with flecks of another, for plants.
    Hue(Rgb, Rgb),
    /// The same for what changes through the year, and whether snow falls
    /// on it.
    Grown(Rgb, Rgb, Turns, bool),
    Mech(MechLook),
    /// Wet blood by its kind, amount and painting.
    Blood(sim::BloodKind, u8, u8),
}

/// Plans and areas, which the floor or wall shows through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Over {
    Mark(Mark),
    Site(Piece),
    Plan(Part),
    Stockpile,
    Gather,
    Zone(ZoneKind),
}

/// What snow lies on besides soil.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lies {
    Floor,
    Top,
}

/// What part of a plant a colour is of, which says how the year changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Turns {
    Blade,
    /// A bush of this land's.
    Bush(Land),
    Bloom,
    Apple,
    Pear,
    /// A bare limb, which only snow changes.
    Limb,
}

impl Turns {
    /// The two colours of a [`Tex::Grown`] at this time of the year.
    fn at(self, base: Rgb, fleck: Rgb, year: Year) -> [Rgb; 2] {
        let both = |of: &dyn Fn(Rgb) -> Rgb| [of(base), of(fleck)];
        let light = |c: Rgb| c.iter().map(|&v| u32::from(v)).sum::<u32>();
        match self {
            Turns::Blade => both(&|c| flora::dried(c, year)),
            Turns::Bloom => both(&|c| flora::bloom(c, year)),
            Turns::Limb => [base, fleck],
            Turns::Bush(land) if light(base) < light(fleck) => {
                let (leaf, dark) = flora::bush_leaves((fleck, base), land, year);
                [dark, leaf]
            }
            Turns::Bush(land) => flora::bush_leaves((base, fleck), land, year).into(),
            Turns::Apple | Turns::Pear => {
                let dark = if light(base) < light(fleck) { 0 } else { 1 };
                let mut hues = both(&|c| flora::orchard_leaf(c, self == Turns::Pear, year));
                hues[dark] = scale(hues[dark], 1.0 - 0.22 * year.turn());
                if year.fresh > 0 {
                    hues[1] = flora::BLOSSOM;
                }
                hues
            }
        }
    }
}

/// Paintings there are of ground with the same turf at every corner.
pub const GROUNDS: u8 = 4;

/// Which slot each texture has, given out as they are first asked for.
#[derive(Default)]
pub struct Atlas {
    /// The time of the year plants are shaped for.
    pub year: Year,
    slots: HashMap<Tex, usize>,
    order: Vec<Tex>,
}

impl Atlas {
    pub fn slot(&mut self, tex: Tex) -> usize {
        if let Some(&slot) = self.slots.get(&tex) {
            return slot;
        }
        // Past the last slot everything draws as the first texture.
        let slot = if self.order.len() < ACROSS * ACROSS {
            self.order.push(tex);
            self.order.len() - 1
        } else {
            0
        };
        self.slots.insert(tex, slot);
        slot
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Empty, for plants as they are at this time of the year.
    pub fn at(year: Year) -> Atlas {
        Atlas {
            year,
            ..Atlas::default()
        }
    }

    /// The textures that look otherwise at another time of the year.
    pub fn yearly(&self) -> impl Iterator<Item = usize> {
        let slots = self.order.iter().enumerate();
        slots.filter(|(_, tex)| tex.yearly()).map(|(slot, _)| slot)
    }

    /// The pixels of texture `slot`.
    pub fn pixels(&self, art: &dyn Art, slot: usize) -> Vec<[u8; 4]> {
        self.order
            .get(slot)
            .map_or(Vec::new(), |&tex| paint(art, tex))
    }

    /// Paints texture `slot`, if one has been asked for there, into its
    /// place in `rgba`, [`SIDE`] square.
    pub fn paint(&self, art: &dyn Art, slot: usize, rgba: &mut [u8]) {
        place(slot, &self.pixels(art, slot), rgba);
    }
}

/// Copies the pixels of texture `slot` to its place in `rgba`.
pub fn place(slot: usize, pixels: &[[u8; 4]], rgba: &mut [u8]) {
    let (ox, oy) = (slot % ACROSS * PX, slot / ACROSS * PX);
    for (y, row) in pixels.as_chunks::<PX>().0.iter().enumerate() {
        let at = ((oy + y) * SIDE + ox) * 4;
        rgba[at..at + PX * 4].copy_from_slice(row.as_flattened());
    }
}

impl Tex {
    fn yearly(&self) -> bool {
        match self {
            Tex::Ground(..) | Tex::Outdoor(..) | Tex::Grown(..) => true,
            Tex::Tree(tree) => !tree.cave,
            Tex::Bark(tree) => tree.mossy(),
            _ => false,
        }
    }
}

/// The corners of `slot`, a hair inside it so no neighbour bleeds in: `u`
/// runs from 0 to 1 and `v` from 0 at the top, both cut to `(u, v)`.
pub fn uv(slot: usize, u: f32, v: f32) -> [f32; 2] {
    let inset = 0.1 / PX as f32;
    let at = |cell: usize, t: f32| {
        (cell as f32 + inset + t.clamp(0.0, 1.0) * (1.0 - 2.0 * inset)) / ACROSS as f32
    };
    [at(slot % ACROSS, u), at(slot / ACROSS, v)]
}

/// Draws `decor` over `shape` of `m` in the middle of a patch of the same.
fn painted(art: &dyn Art, shape: Shape, m: MaterialId, sky: bool, decor: Decor) -> Vec<Rgb> {
    painted_at(art, Pos::new(8, 8, 8), shape, m, sky, decor)
}

/// As [`painted`], with the patch at `p`, which the art's grain depends on.
fn painted_at(
    art: &dyn Art,
    p: Pos,
    shape: Shape,
    m: MaterialId,
    sky: bool,
    decor: Decor,
) -> Vec<Rgb> {
    let fill = Tile::new(material::STONE, Shape::Wall).with_revealed(true);
    let mut map = Map::new(1, 1, 1, fill);
    for dy in -1..=1 {
        for dx in -1..=1 {
            map.set(p.offset(dx, dy, 0), Tile::new(m, shape).with_revealed(true));
            if sky {
                for z in p.z + 1..16 {
                    let air = Tile::new(material::AIR, Shape::Open).with_revealed(true);
                    map.set(Pos::new(p.x + dx, p.y + dy, z), air);
                }
            }
        }
    }
    let mut out = vec![[0; 3]; PX * PX];
    art.paint(&map, decor, p, &mut out);
    out
}

fn opaque(tile: Vec<Rgb>) -> Vec<[u8; 4]> {
    tile.iter().map(|&[r, g, b]| [r, g, b, 255]).collect()
}

/// The pixels `decor` paints outright: those that come out alike over two
/// different floors, so shadows and the floor itself are left clear.
fn cut_out(art: &dyn Art, decor: Decor) -> Vec<[u8; 4]> {
    let over = |m| painted(art, Shape::Floor, m, false, decor);
    let (a, b) = (over(material::SOIL), over(material::BLOCK));
    a.iter()
        .zip(&b)
        .map(|(&[r, g, bl], &other)| {
            let kept = [r, g, bl] == other;
            [r, g, bl, if kept { 255 } else { 0 }]
        })
        .collect()
}

/// What `decor` lays over a floor, as clear as it is there: how much of two
/// different floors still shows gives how thick it is.
fn lifted(art: &dyn Art, decor: Decor) -> Vec<[u8; 4]> {
    let over = |m, decor| painted(art, Shape::Floor, m, false, decor);
    let none = Decor::default();
    let bare = [material::SOIL, material::BLOCK].map(|m| over(m, none));
    let laid = [material::SOIL, material::BLOCK].map(|m| over(m, decor));
    let apart = |a: Rgb, b: Rgb| -> f32 {
        a.iter()
            .zip(b)
            .map(|(&a, b)| f32::from(a.abs_diff(b)))
            .sum()
    };
    (0..PX * PX)
        .map(|i| {
            if bare[0][i] == laid[0][i] && bare[1][i] == laid[1][i] {
                return [0; 4];
            }
            let before = apart(bare[0][i], bare[1][i]).max(1.0);
            let clear = (apart(laid[0][i], laid[1][i]) / before).min(0.95);
            let own = |c: usize| {
                let under = f32::from(bare[1][i][c]) * clear;
                ((f32::from(laid[1][i][c]) - under) / (1.0 - clear)).clamp(0.0, 255.0) as u8
            };
            [own(0), own(1), own(2), ((1.0 - clear) * 255.0) as u8]
        })
        .collect()
}

/// The square of a picture that holds all it shows: its left, top and side.
fn bounds(pixels: &[[u8; 4]]) -> (usize, usize, usize) {
    let shown = || (0..pixels.len()).filter(|&i| pixels[i][3] > 0);
    let span = |at: fn(usize) -> usize| {
        let low = shown().map(at).min().unwrap_or(0);
        let high = shown().map(at).max().unwrap_or(PX - 1);
        (low, high + 1 - low)
    };
    let ((left, wide), (top, tall)) = (span(|i| i % PX), span(|i| i / PX));
    let side = wide.max(tall);
    let middle = |low: usize, size: usize| (low + size / 2).saturating_sub(side / 2).min(PX - side);
    (middle(left, wide), middle(top, tall), side)
}

/// `tex` as a picture of its own, cut to what it shows.
pub fn image(art: &dyn Art, tex: Tex) -> Image {
    let pixels = paint(art, tex);
    let (left, top, side) = bounds(&pixels);
    let size = Extent3d {
        width: side as u32,
        height: side as u32,
        depth_or_array_layers: 1,
    };
    let cut = (top..top + side).flat_map(|y| &pixels[y * PX + left..][..side]);
    let mut image = Image::new(
        size,
        TextureDimension::D2,
        cut.copied().flatten().collect(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// A plant's colour and its flecks, with snow on them.
fn hue([base, fleck]: [Rgb; 2], cover: u8) -> Vec<[u8; 4]> {
    let pixel = |i: usize| {
        let (x, y) = ((i % PX / 4) as i32, (i / PX / 4) as i32);
        let roll = noise(x, y, 11);
        let c = if roll.is_multiple_of(4) { fleck } else { base };
        let c = scale(c, 0.95 + (roll >> 8 & 15) as f32 * 0.006);
        snow::flecked(c, cover, roll >> 12)
    };
    opaque((0..PX * PX).map(pixel).collect())
}

fn paint(art: &dyn Art, tex: Tex) -> Vec<[u8; 4]> {
    let none = Decor::default();
    let with = |set: Decor| cut_out(art, set);
    let flat = |shape, m, sky, decor| opaque(painted(art, shape, m, sky, decor));
    match tex {
        Tex::Floor(m) => flat(Shape::Floor, m, false, none),
        Tex::Ground(turf, variant, snow) => {
            let p = Pos::new(8 + i32::from(variant % 2), 8 + i32::from(variant / 2), 8);
            let decor = Decor { turf, snow, ..none };
            opaque(painted_at(
                art,
                p,
                Shape::Floor,
                material::SOIL,
                true,
                decor,
            ))
        }
        Tex::Wall(m, variant) => {
            let p = Pos::new(8 + i32::from(variant), 8, 8);
            opaque(painted_at(art, p, Shape::Wall, m, false, none))
        }
        Tex::Magma => flat(
            Shape::Floor,
            material::STONE,
            false,
            Decor { magma: 7, ..none },
        ),
        Tex::Unknown => {
            let map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
            let mut out = vec![[0; 3]; PX * PX];
            art.paint(&map, none, Pos::new(8, 8, 8), &mut out);
            opaque(out)
        }
        Tex::Stuff(stuff, made) => opaque(
            (0..PX * PX)
                .map(|i| stuff.pixel(made, (i % PX) as i32, (i / PX) as i32))
                .collect(),
        ),
        Tex::Outdoor(lies, m, snow) => {
            let (shape, most) = match lies {
                Lies::Floor if m == material::ICE => (Shape::Floor, ICE_HIDDEN),
                Lies::Floor => (Shape::Floor, 256),
                Lies::Top => (Shape::Wall, TOP_HIDDEN),
            };
            let mut out = painted(art, shape, m, false, none);
            snow::lay_anywhere(&mut out, snow.unwrap_or(art.drawn().cover), most);
            opaque(out)
        }
        Tex::Hue(base, fleck) => hue([base, fleck], 0),
        Tex::Grown(base, fleck, turns, open) => {
            let year = art.drawn();
            let cover = if open { year.cover } else { 0 };
            hue(turns.at(base, fleck, year), cover)
        }
        Tex::Over(over) => lifted(
            art,
            match over {
                Over::Mark(mark) => Decor {
                    mark: Some(mark),
                    ..none
                },
                Over::Site(site) => Decor {
                    site: Some(site),
                    ..none
                },
                Over::Plan(part) => Decor {
                    plan: Some(part),
                    ..none
                },
                Over::Stockpile => Decor {
                    stockpile: true,
                    ..none
                },
                Over::Gather => Decor {
                    gather: true,
                    ..none
                },
                Over::Zone(kind) => Decor {
                    zone: Some(kind),
                    ..none
                },
            },
        ),
        Tex::Bark(tree) => opaque(
            (0..PX * PX)
                .map(|i| trunk_side(tree, art.drawn(), (i % PX) as i32, (i / PX) as i32))
                .collect(),
        ),
        Tex::Tree(tree) => with(Decor {
            tree: Some(tree),
            ..none
        }),
        Tex::Goods(goods) => with(Decor {
            goods: Some(goods),
            ..none
        }),
        Tex::Item(item) => with(Decor {
            item: Some(item),
            ..none
        }),
        Tex::Plot(plot) => flat(
            Shape::Floor,
            material::SOIL,
            false,
            Decor {
                plot: Some(plot),
                ..none
            },
        ),
        Tex::Blood(kind, size, variant) => (0..PX * PX)
            .map(|i| {
                let c = blood::pixel(kind, size, variant, (i % PX) as i32, (i / PX) as i32);
                c.map_or([0; 4], |[r, g, b]| [r, g, b, 255])
            })
            .collect(),
        Tex::Mech(mech) => with(Decor {
            mech: Some(mech),
            ..none
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_cut_to_the_square_that_holds_it() {
        let mut pixels = vec![[9, 9, 9, 0]; PX * PX];
        assert_eq!(bounds(&pixels), (0, 0, PX));
        pixels[3 * PX + 5][3] = 255;
        assert_eq!(bounds(&pixels), (5, 3, 1));
        pixels[3 * PX + PX - 1][3] = 255;
        let side = PX - 5;
        assert_eq!(bounds(&pixels), (5, 0, side), "wide, near the top");
        pixels[PX * PX - 1][3] = 255;
        assert_eq!(bounds(&pixels), (PX - (PX - 3), 3, PX - 3));
    }
}
