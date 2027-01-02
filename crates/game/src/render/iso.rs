//! The isometric (2:1) view of the map. Solid tiles are blocks whose top
//! is the top-down art laid into a diamond, levels stack under a cutaway
//! at the view level, and creatures and trees stand up as billboards.
//! A chunk's level is baked into one image of small slots, one per block
//! or billboard, so the renderer draws each as a sprite sorted by depth
//! and the creatures walk between them.

use super::pixel::standing_tree;
use super::shapes::{Dot, Part, from_corner};
use super::{Art, CHUNK, Decor, Rgb, TREE_FORMS, dig_color};
use crate::year::Year;
use sim::{Map, MaterialId, Pos, Shape, material};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Diamond width and height of one tile, and pixels one level rises.
pub const W: i32 = 64;
pub const H: i32 = 32;
pub const Z: i32 = 32;
/// Thickness of a floor slab.
const LIP: i32 = 2;
/// Percent of the top's brightness the left and right faces keep.
const LEFT: u32 = 70;
const RIGHT: u32 = 55;
/// Empty pixels around a slot, so scaling never draws a neighbour.
const GUTTER: i32 = 1;
/// Slots across one baked image.
const COLS: usize = 16;
/// Levels below the view that are drawn.
pub const DEPTH: i32 = 10;
/// Percent of brightness lost for each level under the view, at most
/// [`FADE_LEVELS`] levels.
const FADE: u32 = 4;
const FADE_LEVELS: i32 = 8;

/// How the map sits on screen for a quarter turn `rot`: tile coordinates
/// turned, then laid out as diamonds with the map's middle at the origin
/// and y up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frame {
    pub rot: u8,
    /// Tiles across and down the map as stored.
    pub size: (i32, i32),
}

impl Frame {
    pub fn new(rot: u8, size: (i32, i32)) -> Frame {
        Frame { rot: rot % 4, size }
    }

    /// Tiles across and down the turned map.
    fn dims(self) -> (f32, f32) {
        let (a, b) = (self.size.0 as f32, self.size.1 as f32);
        if self.rot.is_multiple_of(2) {
            (a, b)
        } else {
            (b, a)
        }
    }

    /// Where tile `(x, y)` lies in the turned map.
    pub fn turn(self, (x, y): (i32, i32)) -> (i32, i32) {
        let n = self.size;
        match self.rot {
            0 => (x, y),
            1 => (n.1 - 1 - y, x),
            2 => (n.0 - 1 - x, n.1 - 1 - y),
            _ => (y, n.0 - 1 - x),
        }
    }

    /// The same for a point inside the tiles, `(0.5, 0.5)` being the
    /// middle of the first tile.
    pub fn turn_f(self, (x, y): (f32, f32)) -> (f32, f32) {
        let n = (self.size.0 as f32, self.size.1 as f32);
        match self.rot {
            0 => (x, y),
            1 => (n.1 - y, x),
            2 => (n.0 - x, n.1 - y),
            _ => (y, n.0 - x),
        }
    }

    fn turn_back_f(self, (x, y): (f32, f32)) -> (f32, f32) {
        let n = (self.size.0 as f32, self.size.1 as f32);
        match self.rot {
            0 => (x, y),
            1 => (y, n.1 - x),
            2 => (n.0 - x, n.1 - y),
            _ => (n.0 - y, x),
        }
    }

    /// Screen position of the point `at` of the map (in tiles) on a floor
    /// `up` pixels above level 0, y up.
    pub fn screen(self, at: (f32, f32), up: f32) -> (f32, f32) {
        let (rx, ry) = self.turn_f(at);
        let (nx, ny) = self.dims();
        let (a, b) = (rx - nx / 2.0, ry - ny / 2.0);
        ((a - b) * W as f32 / 2.0, -(a + b) * H as f32 / 2.0 + up)
    }

    /// The point of the map (in tiles) that shows at screen position
    /// `(x, y)` when it lies on a floor `up` pixels above level 0.
    pub fn ground(self, (x, y): (f32, f32), up: f32) -> (f32, f32) {
        let (nx, ny) = self.dims();
        let diff = x * 2.0 / W as f32;
        let sum = -(y - up) * 2.0 / H as f32;
        let (a, b) = ((sum + diff) / 2.0, (sum - diff) / 2.0);
        self.turn_back_f((a + nx / 2.0, b + ny / 2.0))
    }

    /// How near the viewer something at turned tile `(rx, ry)` on level
    /// `z` is: bigger is in front. Blocks sit at the whole number, their
    /// billboards a little in front, creatures between the two.
    fn depth(self, (rx, ry): (i32, i32), z: i32) -> f32 {
        (rx + ry + z) as f32
    }

    /// Draw order of a block: the level breaks ties on a diagonal.
    fn block_depth(self, turned: (i32, i32), z: i32, levels: i32) -> f32 {
        self.depth(turned, z) + 0.3 * z as f32 / levels as f32
    }

    fn standing_depth(self, turned: (i32, i32), z: i32, levels: i32) -> f32 {
        self.block_depth(turned, z, levels) + 0.35
    }

    /// Draw order of a creature at `at` (in tiles) on level `z`: after the
    /// block and billboards of its tile and before the tiles in front.
    pub fn creature_depth(self, at: (f32, f32), z: i32) -> f32 {
        let (rx, ry) = self.turn_f(at);
        let (tx, ty) = (rx.floor(), ry.floor());
        let inside = ((rx - tx) + (ry - ty)) / 2.0;
        self.depth((tx as i32, ty as i32), z) + 0.7 + 0.25 * inside.clamp(0.0, 0.999)
    }

    /// Draw order of a drop `up` levels above level 0, falling to `at` on
    /// level `z`: a block hides it only where it stands nearer than the
    /// drop, and whatever shares its landing tile never does.
    pub fn drop_depth(self, at: (f32, f32), z: i32, up: f32) -> f32 {
        let (rx, ry) = self.turn_f(at);
        let (tx, ty) = (rx.floor(), ry.floor());
        let through = tx + ty + ((rx - tx) + (ry - ty)) / 2.0 + up;
        through.max(self.creature_depth(at, z))
    }

    /// The sprite layer of a draw order, from 0 (far) to 4 (near), so all
    /// of it sits under the markers at 5 and up.
    pub fn layer(self, depth: f32, levels: i32) -> f32 {
        let (nx, ny) = self.dims();
        depth / (nx + ny + levels as f32 + 2.0) * 4.0
    }
}

/// Percent of its brightness a block on level `z` keeps under view `view`.
pub fn fade(view: i32, z: i32) -> f32 {
    (100 - FADE * (view - z).clamp(0, FADE_LEVELS) as u32) as f32 / 100.0
}

/// Where a tile's solid part starts and ends, in pixels above level 0.
fn extent(shape: Shape, z: i32) -> Option<(i32, i32)> {
    let base = z * Z;
    match shape {
        Shape::Open => None,
        Shape::Wall => Some((base, base + Z)),
        Shape::Ramp | Shape::Stair => Some((base, base + Z / 2)),
        Shape::Floor | Shape::Liquid => Some((base, base + LIP)),
    }
}

/// Where a creature on `shape` at level `z` has its feet, in pixels
/// above level 0.
pub fn feet(shape: Shape, z: i32) -> i32 {
    extent(shape, z).map_or(
        z * Z,
        |(_, top)| if shape == Shape::Wall { z * Z } else { top },
    )
}

/// A point `(u, v)` of the turned unit square, as a point of the tile's art.
fn art_at(rot: u8, u: f32, v: f32) -> (f32, f32) {
    match rot % 4 {
        0 => (u, v),
        1 => (v, 1.0 - u),
        2 => (1.0 - u, 1.0 - v),
        _ => (1.0 - v, u),
    }
}

fn scale(c: Rgb, percent: u32) -> Rgb {
    c.map(|v| (u32::from(v) * percent / 100) as u8)
}

fn average<const N: usize>(art: &[[u8; N]]) -> [u8; N] {
    let n = art.len() as u32;
    std::array::from_fn(|i| (art.iter().map(|c| u32::from(c[i])).sum::<u32>() / n) as u8)
}

/// What a pixel of a block shows: a pixel of the tile's art or its
/// average, dimmed to `shade` percent.
#[derive(Clone, Copy)]
struct Texel {
    src: u16,
    shade: u8,
}

const NONE: u16 = u16::MAX;
const MEAN: u16 = u16::MAX - 1;

const CLEAR: Texel = Texel {
    src: NONE,
    shade: 0,
};

/// Rows of a block's image: the tile's diamond and the tallest block.
const STAMP_H: i32 = H + Z;
/// The row of a shape's image where the middle of its tile's floor is.
const FOOT: i32 = STAMP_H - H / 2 - 1;

/// A tile's pixels, shared by every tile that looks like it.
type Picture = Arc<Vec<u8>>;

/// The shapes of blocks as pixel maps over the art, which differ per
/// quarter turn and art size only; each is `W` by `STAMP_H`.
pub struct Stamps {
    rot: u8,
    px: i32,
    wall: Vec<Texel>,
    stair: Vec<Texel>,
    floor: Vec<Texel>,
    /// Ramps climbing toward +x, -x, +y and -y of the turned view.
    wedge: [Vec<Texel>; 4],
    /// Furniture drawn so far, by what it is made of.
    shapes: Mutex<HashMap<(Part, MaterialId), Picture>>,
    /// Trees drawn so far, and the time of the year they show.
    trees: Mutex<(Year, HashMap<super::TreeLook, Picture>)>,
}

impl Stamps {
    pub fn new(rot: u8, px: i32) -> Stamps {
        let wedge_up = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        Stamps {
            rot,
            px,
            wall: block_stamp(rot, px, Z, true),
            stair: block_stamp(rot, px, Z / 2, true),
            floor: block_stamp(rot, px, LIP, false),
            wedge: wedge_up.map(|up| wedge_stamp(rot, px, up)),
            shapes: Mutex::default(),
            trees: Mutex::default(),
        }
    }

    /// `part` standing up, `W` by [`STAMP_H`] pixels.
    fn shape(&self, part: Part, made: MaterialId) -> Picture {
        let mut shapes = self.shapes.lock().expect("shape cache");
        let draw = || {
            let dots = from_corner(part, made, self.rot, (W, STAMP_H), FOOT);
            let rgba = |dot| match dot {
                Some(Dot { c: [r, g, b], .. }) => [r, g, b, 255],
                None => [0; 4],
            };
            Arc::new(
                dots.unwrap_or_default()
                    .into_iter()
                    .flat_map(rgba)
                    .collect(),
            )
        };
        shapes.entry((part, made)).or_insert_with(draw).clone()
    }

    fn tree(&self, look: super::TreeLook, year: Year) -> Picture {
        let mut trees = self.trees.lock().expect("tree cache");
        if trees.0 != year {
            *trees = (year, HashMap::new());
        }
        let draw = || Arc::new(tree_sprite(look, year, self.px));
        trees.1.entry(look).or_insert_with(draw).clone()
    }

    pub fn matches(&self, rot: u8, px: i32) -> bool {
        self.rot == rot % 4 && self.px == px
    }

    fn of(&self, shape: Shape, up: Option<(i32, i32)>) -> &[Texel] {
        match (shape, up) {
            (Shape::Ramp, Some(up)) => {
                let i = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .position(|&d| d == up)
                    .unwrap_or(0);
                &self.wedge[i]
            }
            (Shape::Wall, _) => &self.wall,
            (Shape::Ramp | Shape::Stair, _) => &self.stair,
            _ => &self.floor,
        }
    }
}

fn art_index(px: i32, u: f32, v: f32) -> u16 {
    (((v * px as f32) as i32).clamp(0, px - 1) * px + ((u * px as f32) as i32).clamp(0, px - 1))
        as u16
}

/// One block `height` pixels tall: its top diamond with the art turned by
/// `rot`, and the two faces under the front edges.
fn block_stamp(rot: u8, px: i32, height: i32, wall: bool) -> Vec<Texel> {
    let mut out = vec![CLEAR; (W * STAMP_H) as usize];
    let (hw, hh) = (W as f32 / 2.0, H as f32 / 2.0);
    let (cx, cy) = (W / 2, Z + H / 2 - height);
    for y in cy - H / 2..cy + H / 2 + height {
        for x in 0..W {
            let (dx, dy) = (x as f32 + 0.5 - cx as f32, y as f32 + 0.5 - cy as f32);
            let (a, b) = (dx / hw, dy / hh);
            let texel = if a.abs() + b.abs() <= 1.0 {
                let (u, v) = ((a + b + 1.0) / 2.0, (b - a + 1.0) / 2.0);
                let (au, av) = art_at(rot, u, v);
                Texel {
                    src: art_index(px, au, av),
                    shade: 100,
                }
            } else {
                let edge = hh * (1.0 - a.abs());
                if dy < edge || dy >= edge + height as f32 {
                    continue;
                }
                let left = dx < 0.0;
                let mut shade = if left { LEFT } else { RIGHT };
                if wall && ((dy - edge) as i32 + 1) % 8 == 0 {
                    shade = shade * 90 / 100;
                }
                if dx.abs() < 1.0 || dy - edge < 1.0 {
                    shade = shade * 82 / 100;
                }
                Texel {
                    src: MEAN,
                    shade: shade as u8,
                }
            };
            out[(y * W + x) as usize] = texel;
        }
    }
    out
}

/// A ramp: a wedge climbing one level toward `up` (a step in the turned
/// view), laid down as its surface and the rock under it, back to front.
fn wedge_stamp(rot: u8, px: i32, up: (i32, i32)) -> Vec<Texel> {
    const N: i32 = 160;
    let mut out = vec![CLEAR; (W * STAMP_H) as usize];
    let (cx, cy) = (W / 2, Z + H / 2);
    let mut put = |x: i32, y: i32, t: Texel| {
        if (0..W).contains(&x) && (0..STAMP_H).contains(&y) {
            out[(y * W + x) as usize] = t;
        }
    };
    for s in 0..2 * N - 1 {
        for iu in (s - N + 1).max(0)..=s.min(N - 1) {
            let iv = s - iu;
            let (u, v) = ((iu as f32 + 0.5) / N as f32, (iv as f32 + 0.5) / N as f32);
            let t = match up {
                (1, 0) => u,
                (-1, 0) => 1.0 - u,
                (0, 1) => v,
                _ => 1.0 - v,
            };
            let rise = (t * Z as f32) as i32;
            let x = cx + ((u - v) * W as f32 / 2.0) as i32;
            let y = cy + ((u + v - 1.0) * H as f32 / 2.0) as i32 - rise;
            let (au, av) = art_at(rot, u, v);
            let shade = if x < cx { LEFT } else { RIGHT };
            for d in 1..=rise {
                put(
                    x,
                    y + d,
                    Texel {
                        src: MEAN,
                        shade: shade as u8,
                    },
                );
            }
            put(
                x,
                y,
                Texel {
                    src: art_index(px, au, av),
                    shade: 100,
                },
            );
        }
    }
    out
}

/// What a baked slot holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The tile's solid part, `W` by `H + Z` pixels, its floor diamond at
    /// the bottom.
    Block,
    /// A tree or plant cut out of the tile's art, standing on the tile.
    Standing,
    /// One tile of a piece of furniture, as large as a block.
    Shape,
}

#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub at: Pos,
    pub kind: Kind,
    /// Which slot of the layer's image.
    pub slot: usize,
    /// Pixels above level 0 of the top of the floor under it.
    pub feet: i32,
}

/// One chunk's level baked: its image, slots in rows of [`COLS`], and the
/// pieces that cut from it.
pub struct Layer {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    pub pieces: Vec<Piece>,
    /// Water shows in it, and its pixels leave room for it.
    pub water: bool,
    /// Where each piece's pixels are, by slot: left, top, width, height.
    rects: Vec<(u32, u32, u32, u32)>,
    px: i32,
}

/// Rows a block of `shape` fills, counted up from the bottom of its
/// [`STAMP_H`] image: a floor is a thin slab, a stair half a block, a
/// wall or a ramp (with its climb known) a whole one.
fn block_rows(shape: Shape, wedge: bool) -> i32 {
    match shape {
        Shape::Wall => STAMP_H,
        Shape::Ramp if wedge => STAMP_H,
        Shape::Ramp | Shape::Stair => H + Z / 2,
        _ => H + LIP,
    }
}

/// Each kind of slot an image holds: the rows a block fills, or a
/// standing piece. Slots of one class share rows of the image.
const CLASSES: usize = 4;
const STANDING: usize = CLASSES - 1;

fn class_of(rows: Option<i32>) -> usize {
    match rows {
        Some(r) if r <= H + LIP => 0,
        Some(r) if r <= H + Z / 2 => 1,
        Some(_) => 2,
        None => STANDING,
    }
}

/// The content size and slot size of a class, with `px` art.
fn class_size(class: usize, px: i32) -> ((i32, i32), (i32, i32)) {
    let content = match class {
        0 => (W, H + LIP),
        1 => (W, H + Z / 2),
        2 => (W, STAMP_H),
        _ => (px, px),
    };
    let wide = if class == STANDING { px } else { W.max(px) };
    (content, (wide + 2 * GUTTER, content.1 + 2 * GUTTER))
}

impl Layer {
    /// The pixels of `piece` in the image: left, top, width, height.
    pub fn rect(&self, piece: &Piece) -> (u32, u32, u32, u32) {
        self.rects[piece.slot]
    }

    /// The sprite centre of `piece` on screen, y up.
    pub fn centre(&self, frame: Frame, piece: &Piece) -> (f32, f32) {
        let tile = (piece.at.x as f32 + 0.5, piece.at.y as f32 + 0.5);
        match piece.kind {
            Kind::Block => {
                let (x, y) = frame.screen(tile, (piece.at.z * Z) as f32);
                let cut = STAMP_H - self.rects[piece.slot].3 as i32;
                (x, y + (Z / 2) as f32 - cut as f32 / 2.0)
            }
            Kind::Standing => standing_centre(frame, tile, piece.feet, self.px),
            Kind::Shape => {
                let (x, y) = frame.screen(tile, piece.feet as f32);
                (x, y + (FOOT - STAMP_H / 2) as f32)
            }
        }
    }

    /// Draw order of `piece` (see [`Frame::layer`]).
    pub fn depth(&self, frame: Frame, piece: &Piece, levels: i32) -> f32 {
        let turned = frame.turn((piece.at.x, piece.at.y));
        match piece.kind {
            Kind::Block => frame.block_depth(turned, piece.at.z, levels),
            Kind::Standing => frame.standing_depth(turned, piece.at.z, levels),
            // Behind what lies on it.
            Kind::Shape => frame.standing_depth(turned, piece.at.z, levels) - 0.02,
        }
    }

    /// Bytes of the baked image.
    pub fn bytes(&self) -> usize {
        self.rgba.len()
    }
}

/// The sprite centre of a billboard `px` tall whose tile has its floor
/// `feet` pixels above level 0.
fn standing_centre(frame: Frame, tile: (f32, f32), feet: i32, px: i32) -> (f32, f32) {
    let (x, y) = frame.screen(tile, feet as f32);
    (x, y + px as f32 / 2.0 - 2.0)
}

/// Where a tree part standing in the open air at `p` is drawn: its sprite
/// centre and layer.
pub fn tree_place(frame: Frame, p: Pos, px: i32, levels: i32) -> (f32, f32, f32) {
    let tile = (p.x as f32 + 0.5, p.y as f32 + 0.5);
    let (x, y) = standing_centre(frame, tile, p.z * Z, px);
    let depth = frame.standing_depth(frame.turn((p.x, p.y)), p.z, levels);
    (x, y, frame.layer(depth, levels))
}

/// A tile to bake: its piece, bare art, standing art, shape, ramp climb and
/// furniture.
type Cell = (
    Piece,
    Vec<[u8; 4]>,
    Option<Picture>,
    Shape,
    Option<(i32, i32)>,
    Option<Vec<u8>>,
);

/// Whether what stands at `p` goes from north to south, as a door does
/// between walls there.
fn along(map: &Map, p: Pos) -> bool {
    let wall = |dx, dy| {
        let q = map.get(p.offset(dx, dy, 0));
        q.is_some_and(|t| t.shape() == Shape::Wall)
    };
    !wall(-1, 0) && !wall(1, 0) && (wall(0, -1) || wall(0, 1))
}

/// Bakes level `z` of chunk `chunk` for a view cut at `view`. `decor` is
/// that level's, as the top-down view draws it. With `apart` the pixels
/// leave room for water, as [`Art::part_water`] does.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn bake_layer(
    art: &dyn Art,
    map: &Map,
    decor: &[Decor],
    stamps: &Stamps,
    frame: Frame,
    chunk: (i32, i32),
    level: (i32, i32),
    apart: bool,
) -> Layer {
    let whole = Bake::new(chunk, level, apart).on(art, map, decor, stamps, frame, || true);
    whole.expect("never told to stop")
}

/// A layer being baked, which may take several frames.
pub struct Bake {
    chunk: (i32, i32),
    level: (i32, i32),
    apart: bool,
    /// Tiles looked at so far, row by row, and what they came to.
    next: i32,
    cells: Vec<Cell>,
    water: bool,
    sheet: Option<Sheet>,
}

/// The image of a layer being filled from its cells.
struct Sheet {
    layer: Layer,
    cells: std::vec::IntoIter<Cell>,
    /// Where each class of slot starts, its slots a row and those filled.
    top: [i32; CLASSES],
    across: [usize; CLASSES],
    used: [usize; CLASSES],
}

impl Bake {
    pub fn new(chunk: (i32, i32), level: (i32, i32), apart: bool) -> Bake {
        Bake {
            chunk,
            level,
            apart,
            next: 0,
            cells: Vec::new(),
            water: false,
            sheet: None,
        }
    }

    /// Goes on, a tile at least, for as long as `more` says so. The rest
    /// has to be the same every time.
    pub fn on(
        &mut self,
        art: &dyn Art,
        map: &Map,
        decor: &[Decor],
        stamps: &Stamps,
        frame: Frame,
        mut more: impl FnMut() -> bool,
    ) -> Option<Layer> {
        if self.sheet.is_none() {
            if !self.look(art, map, decor, stamps, frame, &mut more) {
                return None;
            }
            let cells = std::mem::take(&mut self.cells);
            self.sheet = Some(Sheet::new(cells, self.level.0, art.px(), self.water));
        }
        let sheet = self.sheet.as_mut()?;
        let filled = sheet.fill(map, decor, stamps, self.level.0, &mut more);
        filled.then(|| self.sheet.take().map(|s| s.layer)).flatten()
    }

    /// Works out the cells, and says whether that is all of them.
    fn look(
        &mut self,
        art: &dyn Art,
        map: &Map,
        decor: &[Decor],
        stamps: &Stamps,
        frame: Frame,
        more: &mut dyn FnMut() -> bool,
    ) -> bool {
        let (chunk, (z, view)) = (self.chunk, self.level);
        let (sx, _, _) = map.size();
        let px = art.px();
        let mut tile = vec![[0; 3]; (px * px) as usize];
        let mut bare = tile.clone();
        while self.next < CHUNK * CHUNK {
            let (lx, ly) = (self.next % CHUNK, self.next / CHUNK);
            self.next += 1;
            let (x, y) = (chunk.0 * CHUNK + lx, chunk.1 * CHUNK + ly);
            let p = Pos::new(x, y, z);
            let shape = map.get(p).map_or(Shape::Open, |t| t.shape());
            let all = decor[(y * sx + x) as usize];
            let risen = all
                .mech
                .and_then(|m| Part::mech(m.kind, m.on, along(map, p)));
            let form = all.part.or(risen);
            // A barrel on top of a bench or beside a lever stays a picture.
            let item = all.item.filter(|_| form.is_none());
            let barrel = item.and_then(|i| Some((Part::item(i)?, i.material)));
            let form = form.map(|part| (part, all.made)).or(barrel);
            let d = Decor {
                part: None,
                item: all.item.filter(|_| barrel.is_none()),
                mech: all.mech.filter(|_| risen.is_none()),
                ..all
            };
            let stands =
                d.tree.is_some() || d.plant.is_some() || d.item.is_some() || d.goods.is_some();
            if shape == Shape::Open && !stands {
                continue;
            }
            if shape == Shape::Wall && !stands && buried(map, p, view) {
                continue;
            }
            let flat = Decor {
                tree: None,
                plant: None,
                item: None,
                goods: None,
                ..d
            };
            art.paint(map, flat, p, &mut bare);
            let standing = d
                .tree
                .map(|look| stamps.tree(look, art.drawn()))
                .or_else(|| {
                    stands.then(|| {
                        art.paint(map, d, p, &mut tile);
                        let mut rgba = vec![0u8; tile.len() * 4];
                        for (i, (c, b)) in tile.iter().zip(&bare).enumerate() {
                            if c != b {
                                rgba[i * 4..i * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                            }
                        }
                        Arc::new(rgba)
                    })
                });
            let up = (shape == Shape::Ramp)
                .then(|| {
                    [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .into_iter()
                        .find(|&(dx, dy)| map.walkable(p.offset(dx, dy, 1)))
                        .map(|(dx, dy)| {
                            let (a, b) = (frame.turn((x, y)), frame.turn((x + dx, y + dy)));
                            (b.0 - a.0, b.1 - a.1)
                        })
                })
                .flatten();
            let piece = Piece {
                at: p,
                kind: Kind::Block,
                slot: 0,
                feet: feet(shape, z),
            };
            let form = form.map(|(part, made)| {
                let mut rgba = stamps.shape(part, made).to_vec();
                if let Some(mark) = d.mark {
                    let [r, g, b] = dig_color(mark.kind);
                    for c in rgba.as_chunks_mut::<4>().0 {
                        for (v, over) in c.iter_mut().zip([r, g, b]) {
                            *v = ((u16::from(*v) + u16::from(over)) / 2) as u8;
                        }
                    }
                }
                rgba
            });
            let mut face: Vec<_> = bare.iter().map(|&[r, g, b]| [r, g, b, 255]).collect();
            self.water |= self.apart && art.part_water(map, flat, p, &mut face);
            if shape == Shape::Ramp {
                clear_marks(&mut face);
            }
            self.cells.push((piece, face, standing, shape, up, form));
            if self.next < CHUNK * CHUNK && !more() {
                return false;
            }
        }
        true
    }
}

impl Sheet {
    fn new(cells: Vec<Cell>, z: i32, px: i32, water: bool) -> Sheet {
        let mut wanted: Vec<usize> = Vec::new();
        for c in &cells {
            if extent(c.3, z).is_some() {
                wanted.push(class_of(Some(block_rows(c.3, c.4.is_some()))));
            }
            if c.5.is_some() {
                wanted.push(class_of(Some(STAMP_H)));
            }
            if c.2.is_some() {
                wanted.push(STANDING);
            }
        }
        let slots = wanted.len();
        let mut count = [0usize; CLASSES];
        for &c in &wanted {
            count[c] += 1;
        }
        let w = COLS as i32 * class_size(0, px).1.0;
        let mut top = [0i32; CLASSES];
        let mut across = [1usize; CLASSES];
        let mut h = 0;
        for class in 0..CLASSES {
            let (_, (sw, sh)) = (class_size(class, px).0, class_size(class, px).1);
            across[class] = (w / sw).max(1) as usize;
            top[class] = h;
            h += count[class].div_ceil(across[class]) as i32 * sh;
        }
        let layer = Layer {
            w: w as usize,
            h: h as usize,
            rgba: vec![0; (w * h) as usize * 4],
            pieces: Vec::with_capacity(slots),
            water,
            rects: Vec::with_capacity(slots),
            px,
        };
        Sheet {
            layer,
            cells: cells.into_iter(),
            top,
            across,
            used: [0; CLASSES],
        }
    }

    /// The next free slot of `class`.
    fn put(&mut self, class: usize) -> (u32, u32, u32, u32) {
        let ((cw, ch), (sw, sh)) = class_size(class, self.layer.px);
        let k = self.used[class];
        self.used[class] += 1;
        let across = self.across[class];
        let (col, row) = ((k % across) as i32, (k / across) as i32);
        let rect = (
            (col * sw + GUTTER) as u32,
            (self.top[class] + row * sh + GUTTER) as u32,
            cw as u32,
            ch as u32,
        );
        self.layer.rects.push(rect);
        rect
    }

    /// Puts cells in, and says whether that was the last of them.
    fn fill(
        &mut self,
        map: &Map,
        decor: &[Decor],
        stamps: &Stamps,
        z: i32,
        more: &mut dyn FnMut() -> bool,
    ) -> bool {
        let sx = map.size().0;
        while let Some((piece, art_px, standing, shape, up, form)) = self.cells.next() {
            if extent(shape, z).is_some() {
                let slot = self.layer.pieces.len();
                let piece = Piece { slot, ..piece };
                let class = class_of(Some(block_rows(shape, up.is_some())));
                let (l, t, _, rows) = self.put(class);
                let cut = STAMP_H as usize - rows as usize;
                let mean = average(&art_px);
                let stamp = stamps.of(shape, up);
                for sy in 0..rows as usize {
                    for sx in 0..W as usize {
                        let texel = stamp[(sy + cut) * W as usize + sx];
                        let c = match texel.src {
                            NONE => continue,
                            MEAN => mean,
                            i => art_px[i as usize],
                        };
                        let [r, g, b] = scale([c[0], c[1], c[2]], u32::from(texel.shade));
                        let water = scale([255 - c[3]; 3], u32::from(texel.shade))[0];
                        let o = ((t as usize + sy) * self.layer.w + l as usize + sx) * 4;
                        self.layer.rgba[o..o + 4].copy_from_slice(&[r, g, b, 255 - water.min(254)]);
                    }
                }
                self.layer.pieces.push(piece);
            }
            let mut lay = |rgba: &[u8], kind, feet| {
                let slot = self.layer.pieces.len();
                let class = class_of((kind == Kind::Shape).then_some(STAMP_H));
                let (l, t, wide, tall) = self.put(class);
                let row = wide as usize * 4;
                for sy in 0..tall as usize {
                    let o = ((t as usize + sy) * self.layer.w + l as usize) * 4;
                    self.layer.rgba[o..o + row].copy_from_slice(&rgba[sy * row..(sy + 1) * row]);
                }
                self.layer.pieces.push(Piece {
                    slot,
                    kind,
                    feet,
                    ..piece
                });
            };
            if let Some(rgba) = form {
                lay(&rgba, Kind::Shape, piece.feet);
            }
            if let Some(rgba) = standing {
                let part = decor[(piece.at.y * sx + piece.at.x) as usize].part;
                let up = part.map_or(0, |part| part.rest() as i32);
                lay(&rgba, Kind::Standing, piece.feet + up);
            }
            if !more() {
                return self.cells.len() == 0;
            }
        }
        true
    }
}

/// Replaces the pale chevron a ramp's art carries with the tile's own
/// colour, so a slope seen in iso is a clean slope and not a striped one.
fn clear_marks<const N: usize>(art: &mut [[u8; N]]) {
    let mean = average(art);
    let light = |c: &[u8; N]| c[..3].iter().map(|&v| u32::from(v)).sum::<u32>();
    let limit = light(&mean) + 90;
    for c in art.iter_mut().filter(|c| light(c) > limit) {
        *c = mean;
    }
}

/// One level of a tree seen from the side, `px` by `px` pixels with
/// transparent corners: the fort view's picture of the part, which is the
/// tree's own shape, red all over when marked.
pub fn tree_sprite(look: super::TreeLook, year: Year, px: i32) -> Vec<u8> {
    let plain = super::TreeLook {
        marked: false,
        ..look
    };
    let mut out = vec![0u8; (px * px * 4) as usize];
    for y in 0..px {
        for x in 0..px {
            let (tx, ty) = (x * 32 / px, y * 32 / px);
            let Some(c) = standing_tree(plain, year, tx, ty) else {
                continue;
            };
            let c = if look.marked { [255, 80, 80] } else { c };
            let o = ((y * px + x) * 4) as usize;
            out[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    out
}

/// The tree parts above the cut at `view` whose trunk the cut ends: the
/// column is a tree all the way down to a part seen on the view level.
pub fn above_cut(
    map: &Map,
    parts: impl Iterator<Item = (Pos, super::TreeLook)>,
    view: i32,
) -> Vec<(Pos, super::TreeLook)> {
    let parts: Vec<_> = parts.filter(|(p, _)| p.z >= view).collect();
    let held: std::collections::HashSet<Pos> = parts.iter().map(|&(p, _)| p).collect();
    parts
        .into_iter()
        .filter(|&(p, _)| {
            let cut = Pos::new(p.x, p.y, view);
            p.z > view
                && map.get(cut).is_some_and(|t| t.revealed())
                && (view..p.z).all(|z| held.contains(&Pos::new(p.x, p.y, z)))
        })
        .collect()
}

/// Tiles round the focus, as a radius on the ground, that nothing above
/// the cut may stand in or cover.
const CLEAR_TILES: f32 = 4.0;

/// Whether a billboard `px` square centred at `centre`, of a column that
/// meets the view level at `ground`, is too near the screen point `focus`
/// to be drawn: its column is near, or its picture reaches near.
pub fn hides_focus(focus: (f32, f32), ground: (f32, f32), centre: (f32, f32), px: i32) -> bool {
    let near = |x: f32, y: f32| {
        let a = (x - focus.0) / (CLEAR_TILES * W as f32 / 2.0);
        let b = (y - focus.1) / (CLEAR_TILES * H as f32 / 2.0);
        a * a + b * b <= 1.0
    };
    let half = px as f32 / 2.0;
    near(ground.0, ground.1)
        || near(
            focus.0.clamp(centre.0 - half, centre.0 + half),
            focus.1.clamp(centre.1 - half, centre.1 + half),
        )
}

/// The kinds of standing tree with a look of their own, the last the giant
/// mushrooms of the caverns.
const TREE_KINDS: [MaterialId; 6] = [
    material::WOOD,
    material::OAK,
    material::BIRCH,
    material::PINE,
    material::WILLOW,
    material::FUNGUS_WOOD,
];
const CAVE_KIND: usize = 5;

/// Parts, then kinds, then marked and not: one row of [`tree_atlas`] a form.
const TREE_LOOKS: usize = 6 * TREE_KINDS.len() * 2;

/// Where the sprite of `look` is in [`tree_atlas`]: left, top, width,
/// height.
pub fn tree_rect(look: super::TreeLook, px: i32) -> (u32, u32, u32, u32) {
    use sim::TreePart::*;
    let part = match look.part {
        Sapling => 0,
        Whole => 1,
        Base => 2,
        Trunk => 3,
        Branch => 4,
        Crown => 5,
    };
    let kind = if look.cave {
        CAVE_KIND
    } else {
        let found = TREE_KINDS.iter().position(|&w| w == look.wood);
        found.unwrap_or(0)
    };
    let slot = (part * TREE_KINDS.len() + kind) * 2 + usize::from(look.marked);
    let left = slot as i32 * (px + 2 * GUTTER) + GUTTER;
    let top = i32::from(look.form) * (px + 2 * GUTTER) + GUTTER;
    (left as u32, top as u32, px as u32, px as u32)
}

/// Every tree sprite in one small image, so all the parts above the cut
/// share it: its width, height and pixels.
pub fn tree_atlas(year: Year, px: i32) -> (u32, u32, Vec<u8>) {
    use sim::TreePart::*;
    let side = px + 2 * GUTTER;
    let (w, h) = (TREE_LOOKS as i32 * side, i32::from(TREE_FORMS) * side);
    let mut rgba = vec![0u8; (w * h) as usize * 4];
    let parts = [Sapling, Whole, Base, Trunk, Branch, Crown];
    for (part, form) in parts
        .into_iter()
        .flat_map(|p| (0..TREE_FORMS).map(move |f| (p, f)))
    {
        for (kind, marked) in (0..TREE_KINDS.len()).flat_map(|k| [(k, false), (k, true)]) {
            let look = super::TreeLook {
                part,
                marked,
                cave: kind == CAVE_KIND,
                wood: TREE_KINDS[kind],
                form,
            };
            let (l, t, ..) = tree_rect(look, px);
            let art = tree_sprite(look, year, px);
            for y in 0..px as usize {
                let o = ((t as usize + y) * w as usize + l as usize) * 4;
                let row = px as usize * 4;
                rgba[o..o + row].copy_from_slice(&art[y * row..(y + 1) * row]);
            }
        }
    }
    (w as u32, h as u32, rgba)
}

/// The highest level of each column that is not open air, row by row, as
/// [`layer_hash`] wants it.
pub fn column_tops(map: &Map) -> Vec<i32> {
    let (sx, sy, sz) = map.size();
    (0..sy)
        .flat_map(|y| (0..sx).map(move |x| (x, y)))
        .map(|(x, y)| {
            (0..sz)
                .rev()
                .find(|&z| {
                    map.get(Pos::new(x, y, z))
                        .is_some_and(|t| t.shape() != Shape::Open)
                })
                .unwrap_or(-1)
        })
        .collect()
}

/// Whether the year shows on level `z` of a chunk: some of it, or of the
/// tiles round it, has only sky above.
pub fn outdoors(tops: &[i32], size: (i32, i32, i32), chunk: (i32, i32), z: i32) -> bool {
    let span = |at: i32, most: i32| (at * CHUNK - 1).max(0)..((at + 1) * CHUNK + 1).min(most);
    span(chunk.1, size.1)
        .any(|y| span(chunk.0, size.0).any(|x| z >= tops[(y * size.0 + x) as usize]))
}

/// Equal for two bakes of a layer only if they would look the same: what
/// its tiles, their neighbours and the things over them are.
pub fn layer_hash(
    map: &Map,
    tops: &[i32],
    decor: &[Decor],
    chunk: (i32, i32),
    (z, view): (i32, i32),
) -> u64 {
    use std::hash::{Hash, Hasher};
    let sx = map.size().0;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (z == view).hash(&mut h);
    for ly in 0..CHUNK {
        for lx in 0..CHUNK {
            let (x, y) = (chunk.0 * CHUNK + lx, chunk.1 * CHUNK + ly);
            let p = Pos::new(x, y, z);
            let i = (y * sx + x) as usize;
            let tile = map.get(p);
            let shape = tile.map_or(Shape::Open, |t| t.shape());
            let d = decor[i];
            if shape == Shape::Open
                && d.tree.is_none()
                && d.plant.is_none()
                && d.item.is_none()
                && d.goods.is_none()
            {
                continue;
            }
            (lx, ly, tile.map(|t| t.bits())).hash(&mut h);
            (z >= tops[i]).hash(&mut h);
            for q in [p.up(), p.down()] {
                map.get(q).map(|t| t.bits()).hash(&mut h);
            }
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let q = p.offset(dx, dy, 0);
                map.get(q)
                    .map(|t| (t.shape() == Shape::Wall, t.revealed()))
                    .hash(&mut h);
                if shape == Shape::Ramp {
                    map.walkable(q.up()).hash(&mut h);
                }
            }
            if shape == Shape::Liquid {
                super::shore_banks(map, p).hash(&mut h);
            }
            d.hash(&mut h);
        }
    }
    h.finish()
}

/// Whether the walls around `p` hide all of it: solid on four sides and
/// above, counting the cut at `view` as open.
fn buried(map: &Map, p: Pos, view: i32) -> bool {
    [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1)]
        .into_iter()
        .all(|(dx, dy, dz)| {
            let q = p.offset(dx, dy, dz);
            q.z <= view && map.get(q).is_none_or(|t| t.shape() == Shape::Wall)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Baked;
    use sim::{Tile, material};

    fn world() -> Map {
        let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..32 {
            for x in 0..32 {
                map.set(Pos::new(x, y, 4), Tile::new(material::STONE, Shape::Floor));
                for z in 5..map.size().2 {
                    map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Open));
                }
            }
        }
        map
    }

    fn blanks(map: &Map) -> Vec<Decor> {
        let (sx, sy, _) = map.size();
        vec![Decor::default(); (sx * sy) as usize]
    }

    #[test]
    fn the_screen_and_the_ground_are_each_others_inverse_at_every_turn() {
        for rot in 0..4 {
            let frame = Frame::new(rot, (32, 20));
            for (x, y, up) in [(0.5, 0.5, 0.0), (31.5, 19.5, 64.0), (7.25, 3.75, 130.0)] {
                let on_screen = frame.screen((x, y), up);
                let (gx, gy) = frame.ground(on_screen, up);
                assert!((gx - x).abs() < 1e-3 && (gy - y).abs() < 1e-3, "turn {rot}");
            }
        }
    }

    #[test]
    fn turning_moves_each_tile_to_one_tile_of_the_turned_map() {
        for rot in 0..4 {
            let frame = Frame::new(rot, (32, 20));
            let (nx, ny) = if rot % 2 == 0 { (32, 20) } else { (20, 32) };
            let mut seen = std::collections::BTreeSet::new();
            for y in 0..20 {
                for x in 0..32 {
                    let (rx, ry) = frame.turn((x, y));
                    assert!((0..nx).contains(&rx) && (0..ny).contains(&ry));
                    assert!(seen.insert((rx, ry)));
                    let (fx, fy) = frame.turn_f((x as f32 + 0.5, y as f32 + 0.5));
                    assert_eq!((fx.floor() as i32, fy.floor() as i32), (rx, ry));
                }
            }
        }
    }

    #[test]
    fn nearer_and_higher_things_draw_later() {
        let frame = Frame::new(0, (32, 32));
        let at = |x, y, z| frame.block_depth((x, y), z, 8);
        assert!(at(5, 5, 0) < at(6, 5, 0) && at(5, 5, 0) < at(5, 6, 0));
        assert!(at(5, 5, 0) < at(5, 5, 1));
        let tile = (5, 5);
        assert!(frame.standing_depth(tile, 0, 8) > at(5, 5, 0));
        let walker = frame.creature_depth((5.5, 5.5), 0);
        assert!(walker > frame.standing_depth(tile, 0, 8) && walker < at(6, 5, 0));
        assert!(
            frame.layer(at(31, 31, 7), 8) < 5.0,
            "the markers stay in front"
        );
    }

    #[test]
    fn deeper_levels_dim_in_steps_and_the_view_level_does_not() {
        assert_eq!(fade(5, 5), 1.0);
        assert!(fade(5, 4) < 1.0 && fade(5, 3) < fade(5, 4));
        assert_eq!(fade(40, 0), fade(40, 1));
    }

    #[test]
    fn a_layer_is_baked_the_same_each_time_and_holds_what_is_solid() {
        let map = world();
        let art = Baked::new();
        let decor = blanks(&map);
        let frame = Frame::new(1, (32, 32));
        let stamps = Stamps::new(1, art.px());
        let bake = || bake_layer(&art, &map, &decor, &stamps, frame, (0, 0), (4, 4), false);
        let (a, b) = (bake(), bake());
        assert_eq!(a.rgba, b.rgba);
        assert_eq!(a.pieces.len(), 256, "a floor on every tile of the chunk");
        let rock = bake_layer(&art, &map, &decor, &stamps, frame, (0, 0), (2, 4), false);
        assert!(rock.pieces.len() < 256, "buried rock is not baked");
        let air = bake_layer(&art, &map, &decor, &stamps, frame, (0, 0), (5, 5), false);
        assert!(air.pieces.is_empty() && air.bytes() == 0);
    }

    fn look(part: sim::TreePart, cave: bool, marked: bool) -> crate::render::TreeLook {
        let wood = sim::material::WOOD;
        crate::render::TreeLook {
            part,
            marked,
            cave,
            wood,
            form: 0,
        }
    }

    fn opaque(rgba: &[u8]) -> usize {
        rgba.chunks(4).filter(|p| p[3] != 0).count()
    }

    fn row_width(rgba: &[u8], px: usize, y: usize) -> usize {
        (0..px).filter(|x| rgba[(y * px + x) * 4 + 3] != 0).count()
    }

    #[test]
    fn a_tree_seen_from_the_side_is_a_trunk_a_crown_or_a_trunk_under_leaves() {
        use sim::TreePart::*;
        let px = 32;
        let trunk = tree_sprite(look(Trunk, false, false), Year::default(), px);
        let crown = tree_sprite(look(Crown, false, false), Year::default(), px);
        let sapling = tree_sprite(look(Sapling, false, false), Year::default(), px);
        assert!(row_width(&trunk, 32, 2) <= 8 && row_width(&trunk, 32, 30) <= 8);
        assert!(
            row_width(&trunk, 32, 16) > 0,
            "the trunk runs the whole level"
        );
        assert!(row_width(&crown, 32, 12) >= 20, "a crown is wide");
        assert!(
            row_width(&crown, 32, 31) > 0 && row_width(&crown, 32, 31) <= 8,
            "on a stem"
        );
        assert!(opaque(&sapling) < opaque(&crown) / 2, "a sapling is small");
        assert_eq!(row_width(&sapling, 32, 8), 0, "and low");
        assert_eq!(crown[3], 0, "corners stay clear");
    }

    #[test]
    fn mushroom_trees_and_marked_trees_look_different() {
        use sim::TreePart::Crown;
        let tree = tree_sprite(look(Crown, false, false), Year::default(), 32);
        let cave = tree_sprite(look(Crown, true, false), Year::default(), 32);
        let marked = tree_sprite(look(Crown, false, true), Year::default(), 32);
        assert_ne!(tree, cave);
        assert_eq!(opaque(&tree), opaque(&marked));
        assert!(
            marked
                .chunks(4)
                .filter(|p| p[3] != 0)
                .all(|p| p[..3] == [255, 80, 80])
        );
    }

    #[test]
    fn a_ramp_loses_the_pale_marks_of_its_art_and_keeps_the_rest() {
        let mut art = vec![[60, 120, 50]; 64];
        art[5] = [250, 250, 230];
        art[9] = [66, 118, 54];
        let mean = average(&art);
        clear_marks(&mut art);
        assert_eq!(art[5], mean);
        assert_eq!(art[9], [66, 118, 54]);
        assert_eq!(art[0], [60, 120, 50]);
    }

    #[test]
    fn above_the_cut_only_parts_of_a_trunk_the_cut_ends_are_kept() {
        use sim::TreePart::*;
        let mut map = world();
        for z in 3..8 {
            for x in 0..4 {
                let p = Pos::new(x, 0, z);
                let t = map.get(p).unwrap().with_revealed(x != 3);
                map.set(p, t);
            }
        }
        let part = |x, z, part| (Pos::new(x, 0, z), look(part, false, false));
        let parts = [
            // Cut at level 4: kept above it.
            part(0, 3, Base),
            part(0, 4, Trunk),
            part(0, 5, Branch),
            part(0, 6, Crown),
            // On higher ground, with nothing on the view level.
            part(1, 5, Base),
            part(1, 6, Crown),
            // Another tree over a gap in the same column.
            part(2, 4, Whole),
            part(2, 6, Whole),
            // Ground the player has not seen.
            part(3, 4, Trunk),
            part(3, 5, Crown),
        ];
        let kept: Vec<Pos> = above_cut(&map, parts.into_iter(), 4)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(kept, [Pos::new(0, 0, 5), Pos::new(0, 0, 6)]);
    }

    #[test]
    fn a_billboard_is_hidden_when_its_column_or_its_picture_is_near_the_focus() {
        let focus = (100.0, 50.0);
        let far = (1000.0, 50.0);
        assert!(!hides_focus(focus, far, far, 32));
        assert!(hides_focus(focus, focus, far, 32), "the column is near");
        assert!(hides_focus(focus, far, focus, 32), "the picture covers it");
        // Four tiles: 128 pixels across, 64 up and down.
        assert!(hides_focus(focus, (228.0, 50.0), far, 32));
        assert!(!hides_focus(focus, (229.0, 50.0), far, 32));
        assert!(hides_focus(focus, (100.0, 114.0), far, 32));
        assert!(!hides_focus(focus, (100.0, 115.0), far, 32));
        // The near edge of the picture counts, not only its middle.
        assert!(hides_focus(focus, far, (244.0, 50.0), 32));
        assert!(!hides_focus(focus, far, (245.0, 50.0), 32));
        assert!(hides_focus(focus, far, (100.0, 130.0), 32));
        assert!(!hides_focus(focus, far, (100.0, 131.0), 32));
    }

    #[test]
    fn the_tree_atlas_holds_the_sprite_of_every_look_apart() {
        use sim::TreePart::*;
        let px = 32;
        let (w, h, rgba) = tree_atlas(Year::default(), px);
        let mut lefts = std::collections::BTreeSet::new();
        for part in [Sapling, Whole, Base, Trunk, Branch, Crown] {
            for (cave, marked) in [(false, false), (false, true), (true, false), (true, true)] {
                let (l, t, rw, rh) = tree_rect(look(part, cave, marked), px);
                assert!(l + rw <= w && t + rh <= h);
                assert!(lefts.insert(l));
                let cut: Vec<u8> = (t..t + rh)
                    .flat_map(|y| {
                        let o = ((y * w + l) * 4) as usize;
                        rgba[o..o + rw as usize * 4].to_vec()
                    })
                    .collect();
                assert_eq!(
                    cut,
                    tree_sprite(look(part, cave, marked), Year::default(), px)
                );
            }
        }
        let lefts: Vec<u32> = lefts.into_iter().collect();
        assert!(lefts.windows(2).all(|p| p[1] - p[0] >= px as u32 + 2));
    }

    #[test]
    fn every_slot_of_a_layer_lies_inside_its_image_and_no_two_overlap() {
        let mut map = world();
        map.set(Pos::new(3, 3, 4), Tile::new(material::STONE, Shape::Wall));
        map.set(Pos::new(4, 3, 4), Tile::new(material::STONE, Shape::Stair));
        map.set(Pos::new(5, 3, 4), Tile::new(material::STONE, Shape::Ramp));
        let mut decor = blanks(&map);
        let sx = map.size().0;
        decor[(3 * sx + 6) as usize].tree = Some(look(sim::TreePart::Crown, false, false));
        let art = Baked::new();
        let stamps = Stamps::new(0, art.px());
        let frame = Frame::new(0, (32, 32));
        let layer = bake_layer(&art, &map, &decor, &stamps, frame, (0, 0), (4, 5), false);
        let mut seen: Vec<(u32, u32, u32, u32)> = Vec::new();
        for piece in &layer.pieces {
            let r = layer.rect(piece);
            assert!((r.0 + r.2) as usize <= layer.w && (r.1 + r.3) as usize <= layer.h);
            for q in &seen {
                let apart =
                    r.0 + r.2 <= q.0 || q.0 + q.2 <= r.0 || r.1 + r.3 <= q.1 || q.1 + q.3 <= r.1;
                assert!(apart, "{r:?} overlaps {q:?}");
            }
            seen.push(r);
        }
        let slab = layer
            .pieces
            .iter()
            .find(|p| p.at == Pos::new(0, 0, 4))
            .unwrap();
        let wall = layer
            .pieces
            .iter()
            .find(|p| p.at == Pos::new(3, 3, 4))
            .unwrap();
        assert_eq!(layer.rect(wall).3 as i32, STAMP_H);
        let stair = layer
            .pieces
            .iter()
            .find(|p| p.at == Pos::new(4, 3, 4))
            .unwrap();
        let (hs, hw) = (layer.rect(stair).3, layer.rect(wall).3);
        assert!(layer.rect(slab).3 < hs && hs < hw);
        let foot = |p: &Piece| {
            let tile = (p.at.x as f32 + 0.5, p.at.y as f32 + 0.5);
            let base = frame.screen(tile, (4 * Z) as f32).1;
            layer.centre(frame, p).1 - layer.rect(p).3 as f32 / 2.0 - base
        };
        assert_eq!(
            foot(slab),
            foot(wall),
            "every block rests on its tile's bottom"
        );
        assert_eq!(foot(stair), foot(wall));
    }

    #[test]
    fn a_layer_of_floors_is_smaller_than_it_was_with_one_size_of_slot() {
        let map = world();
        let art = Baked::new();
        let layer = bake_layer(
            &art,
            &map,
            &blanks(&map),
            &Stamps::new(0, art.px()),
            Frame::new(0, (32, 32)),
            (0, 0),
            (4, 4),
            false,
        );
        let old = 16 * (W + 2 * GUTTER) * 16 * (STAMP_H + 2 * GUTTER) * 4;
        assert!(
            (layer.bytes() as i32) < old * 2 / 3,
            "{} vs {old}",
            layer.bytes()
        );
    }

    #[test]
    fn the_hash_follows_what_the_layer_shows_and_nothing_else() {
        let mut map = world();
        let decor = blanks(&map);
        let hash = |map: &Map, chunk, z, view| {
            layer_hash(map, &column_tops(map), &decor, chunk, (z, view))
        };
        let before = hash(&map, (0, 0), 4, 4);
        assert_eq!(before, hash(&map, (0, 0), 4, 4));
        assert_ne!(before, hash(&map, (0, 0), 4, 6), "the cut level differs");
        let roofed = {
            let mut m = world();
            m.set(Pos::new(3, 3, 6), Tile::new(material::STONE, Shape::Wall));
            hash(&m, (0, 0), 4, 4)
        };
        assert_ne!(before, roofed, "something rose over the open air above");
        map.set(Pos::new(8, 2, 4), Tile::new(material::STONE, Shape::Wall));
        assert_ne!(before, hash(&map, (0, 0), 4, 4), "a wall rose in the chunk");
        let far = hash(&map, (1, 1), 4, 4);
        map.set(Pos::new(2, 2, 4), Tile::new(material::WOOD, Shape::Floor));
        assert_eq!(far, hash(&map, (1, 1), 4, 4), "other chunks stay baked");
        map.set(Pos::new(16, 2, 4), Tile::new(material::WOOD, Shape::Floor));
        assert_ne!(
            hash(&map, (0, 0), 4, 4),
            before,
            "so do the neighbours across a chunk edge matter"
        );
    }
}

#[cfg(test)]
pub mod dump {
    use super::*;
    use crate::render::{Baked, PlantLook, TreeLook, lay_plants, lay_trees};
    const SKY: [u8; 3] = [150, 190, 214];

    /// A creature standing at `pos`, as an RGBA square of `side` pixels.
    pub struct Unit {
        pub pos: Pos,
        pub rgba: Vec<u8>,
        pub side: usize,
    }

    pub struct Image {
        pub w: usize,
        pub h: usize,
        pub rgba: Vec<u8>,
    }

    impl Image {
        pub fn new(w: usize, h: usize) -> Image {
            let mut rgba = vec![255; w * h * 4];
            for i in 0..w * h {
                let shade = 100 - (i / w) as u32 * 18 / h as u32;
                rgba[i * 4..i * 4 + 3]
                    .copy_from_slice(&SKY.map(|c| (u32::from(c) * shade / 100) as u8));
            }
            Image { w, h, rgba }
        }

        /// The `w` by `h` pixels from `(l, t)`.
        pub fn cut(&self, l: usize, t: usize, w: usize, h: usize) -> Image {
            let mut out = Image::new(w, h);
            for y in 0..h {
                let (s, d) = (((t + y) * self.w + l) * 4, y * w * 4);
                out.rgba[d..d + w * 4].copy_from_slice(&self.rgba[s..s + w * 4]);
            }
            out
        }

        /// Copies the `w` by `h` pixels from `(l, t)` of `src` to `to`,
        /// leaving out what is off its edge.
        pub fn paste(
            &mut self,
            src: &Image,
            (l, t): (i32, i32),
            (w, h): (i32, i32),
            to: (i32, i32),
        ) {
            for (x, y) in (0..w).flat_map(|x| (0..h).map(move |y| (x, y))) {
                let (sx, sy) = (l + x, t + y);
                if (0..src.w as i32).contains(&sx) && (0..src.h as i32).contains(&sy) {
                    let s = (sy as usize * src.w + sx as usize) * 4;
                    let d = ((to.1 + y) as usize * self.w + (to.0 + x) as usize) * 4;
                    self.rgba[d..d + 4].copy_from_slice(&src.rgba[s..s + 4]);
                }
            }
        }

        pub fn zoomed(&self, k: usize) -> Image {
            let mut out = Image::new(self.w * k, self.h * k);
            for y in 0..out.h {
                for x in 0..out.w {
                    let (s, d) = ((y / k * self.w + x / k) * 4, (y * out.w + x) * 4);
                    out.rgba[d..d + 4].copy_from_slice(&self.rgba[s..s + 4]);
                }
            }
            out
        }

        pub fn save(&self, path: &std::path::Path) {
            let file = std::fs::File::create(path).unwrap();
            let mut enc =
                png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&self.rgba)
                .unwrap();
        }
    }

    /// Alpha-blends the `w` by `h` pixels at `(l, t)` of `src` (rows `stride`
    /// wide) onto `img` at `at`, dimmed to `tint`.
    fn blit(
        img: &mut Image,
        at: (i32, i32),
        src: &[u8],
        stride: usize,
        rect: (usize, usize, usize, usize),
        tint: f32,
    ) {
        let (l, t, w, h) = rect;
        for sy in 0..h {
            for sx in 0..w {
                let i = ((t + sy) * stride + l + sx) * 4;
                let a = u32::from(src[i + 3]);
                if a == 0 {
                    continue;
                }
                let (x, y) = (at.0 + sx as i32, at.1 + sy as i32);
                if x < 0 || y < 0 || x as usize >= img.w || y as usize >= img.h {
                    continue;
                }
                let o = (y as usize * img.w + x as usize) * 4;
                for c in 0..3 {
                    let v = f32::from(src[i + c]) * tint;
                    img.rgba[o + c] =
                        ((v as u32 * a + u32::from(img.rgba[o + c]) * (255 - a)) / 255) as u8;
                }
            }
        }
    }

    /// The map from the bottom of the window at `view - depth` up to the
    /// cutaway at `view`, seen from the quarter turn `rot`, drawn the way
    /// the game does: every chunk's levels baked, then blocks, billboards
    /// and creatures in depth order.
    pub fn render(
        art: &Baked,
        map: &Map,
        decor: &[Vec<Decor>],
        units: &[Unit],
        (view, depth): (i32, i32),
        rot: u8,
        crowns: &[(Pos, TreeLook)],
    ) -> Image {
        let (sx, sy, sz) = map.size();
        let frame = Frame::new(rot, (sx, sy));
        let low = (view - depth).max(0);
        let stamps = Stamps::new(rot, art.px());
        let mut layers = Vec::new();
        let t = Instant::now();
        for z in low..=view {
            for cy in 0..sy / CHUNK {
                for cx in 0..sx / CHUNK {
                    layers.push(bake_layer(
                        art,
                        map,
                        &decor[z as usize],
                        &stamps,
                        frame,
                        (cx, cy),
                        (z, view),
                        false,
                    ));
                }
            }
        }
        let bytes: usize = layers.iter().map(Layer::bytes).sum();
        let spent = t.elapsed();
        let full = layers
            .iter()
            .filter(|l| !l.pieces.is_empty())
            .count()
            .max(1);
        let each = spent.as_secs_f64() * 1000.0 / layers.len() as f64;
        println!(
            "  baked {} layers ({full} not empty) in {spent:?}: {each:.2} ms and {} KB a layer; a 4x4-chunk window of {} levels is about {:.0} ms and {} KB",
            layers.len(),
            bytes / 1024 / layers.len(),
            DEPTH + 1,
            each * (16 * (DEPTH + 1)) as f64,
            bytes / 1024 / layers.len() * 16 * (DEPTH + 1) as usize,
        );
        enum What {
            Piece(usize, usize),
            Unit(usize),
            Above(usize),
        }
        let mut order: Vec<(f32, What)> = Vec::new();
        for (li, layer) in layers.iter().enumerate() {
            for (pi, piece) in layer.pieces.iter().enumerate() {
                order.push((layer.depth(frame, piece, sz), What::Piece(li, pi)));
            }
        }
        for (i, u) in units.iter().enumerate() {
            if (low..=view).contains(&u.pos.z) {
                let at = (u.pos.x as f32 + 0.5, u.pos.y as f32 + 0.5);
                order.push((frame.creature_depth(at, u.pos.z), What::Unit(i)));
            }
        }
        // The focus is the middle of the map, as with the pointer off it.
        let up = feet(Shape::Floor, view) as f32;
        let focus = frame.screen((sx as f32 / 2.0, sy as f32 / 2.0), up);
        let (aw, _, atlas) = tree_atlas(Year::default(), art.px());
        let mut shown = [0usize; 2];
        for (i, &(p, look)) in crowns.iter().enumerate() {
            let (x, y, _) = tree_place(frame, p, art.px(), sz);
            let tile = (p.x as f32 + 0.5, p.y as f32 + 0.5);
            let crown = look.shades() as usize;
            if !hides_focus(focus, frame.screen(tile, up), (x, y), art.px()) {
                shown[crown] += 1;
                order.push((
                    frame.standing_depth(frame.turn((p.x, p.y)), p.z, sz),
                    What::Above(i),
                ));
            }
        }
        if !crowns.is_empty() {
            println!(
                "  above the cut: {} crowns and {} other parts drawn of {} crowns and {} parts; atlas {} KB",
                shown[1],
                shown[0],
                crowns.iter().filter(|c| c.1.shades()).count(),
                crowns.len(),
                atlas.len() / 1024,
            );
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let top_room = 96;
        let (nx, ny) = if rot.is_multiple_of(2) {
            (sx, sy)
        } else {
            (sy, sx)
        };
        let w = (nx + ny) * W / 2 + W;
        let top = (view + 1 - low) * Z + top_room + (nx + ny) * H / 4;
        let h = top + (nx + ny) * H / 4 + H;
        let mut img = Image::new(w as usize, h as usize);
        let to_px =
            |(x, y): (f32, f32)| (w / 2 + x.round() as i32, top - y.round() as i32 + low * Z);
        for (_, what) in &order {
            match *what {
                What::Piece(li, pi) => {
                    let layer = &layers[li];
                    let piece = &layer.pieces[pi];
                    let (cx, cy) = to_px(layer.centre(frame, piece));
                    let rect = layer.rect(piece);
                    let tint = fade(view, piece.at.z);
                    blit(
                        &mut img,
                        (cx - rect.2 as i32 / 2, cy - rect.3 as i32 / 2),
                        &layer.rgba,
                        layer.w,
                        (
                            rect.0 as usize,
                            rect.1 as usize,
                            rect.2 as usize,
                            rect.3 as usize,
                        ),
                        tint,
                    );
                }
                What::Above(i) => {
                    let (p, look) = crowns[i];
                    let (x, y, _) = tree_place(frame, p, art.px(), sz);
                    let (cx, cy) = to_px((x, y));
                    let (l, t, w, h) = tree_rect(look, art.px());
                    blit(
                        &mut img,
                        (cx - w as i32 / 2, cy - h as i32 / 2),
                        &atlas,
                        aw as usize,
                        (l as usize, t as usize, w as usize, h as usize),
                        1.0,
                    );
                }
                What::Unit(i) => {
                    let u = &units[i];
                    let shape = map.get(u.pos).map_or(Shape::Open, |t| t.shape());
                    let at = (u.pos.x as f32 + 0.5, u.pos.y as f32 + 0.5);
                    let (cx, cy) = to_px(frame.screen(at, feet(shape, u.pos.z) as f32));
                    let s = (u.side as f32 * crate::iso_view::GROW).round() as usize;
                    let mut big = vec![0u8; s * s * 4];
                    for y in 0..s {
                        for x in 0..s {
                            let (sx, sy) = (x * u.side / s, y * u.side / s);
                            let (i, o) = ((sy * u.side + sx) * 4, (y * s + x) * 4);
                            big[o..o + 4].copy_from_slice(&u.rgba[i..i + 4]);
                        }
                    }
                    let s = s as i32;
                    blit(
                        &mut img,
                        (cx - s / 2, cy - s + 3),
                        &big,
                        s as usize,
                        (0, 0, s as usize, s as usize),
                        1.0,
                    );
                }
            }
        }
        img
    }

    use crate::{DEPTH, Sim, founding, site_sim, systems};
    use sim::{Area, Command, DigKind, DigOrder};
    use std::time::Instant;

    fn out_dir() -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(std::env::var("I62_OUT").expect("set I62_OUT"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn revealed(map: &Map) -> Map {
        let mut map = map.clone();
        let (sx, sy, sz) = map.size();
        for z in 0..sz {
            for y in 0..sy {
                for x in 0..sx {
                    let p = Pos::new(x, y, z);
                    let t = map.get(p).unwrap();
                    map.set(p, t.with_revealed(true));
                }
            }
        }
        map
    }

    fn decor_levels(sim: &Sim) -> Vec<Vec<Decor>> {
        let world = &sim.world;
        let map = world.map();
        let (sx, sy, sz) = map.size();
        (0..sz)
            .map(|z| {
                let mut d = vec![Decor::default(); (sx * sy) as usize];
                lay_trees(
                    map,
                    &mut d,
                    world
                        .tree_parts()
                        .map(|(p, part, marked)| (p, TreeLook::of(world, p, part, marked))),
                    z,
                );
                lay_plants(
                    map,
                    &mut d,
                    world.plants().iter().map(|(&p, plant)| {
                        let look = PlantLook {
                            kind: plant.kind,
                            grown: plant.grown(),
                            ripe: plant.ripe,
                            marked: world.orchard().contains_key(&p),
                            form: crate::render::tree_form(p),
                            land: crate::land::Land::Meadow,
                            wet: false,
                        };
                        (p, look)
                    }),
                    z,
                );
                d
            })
            .collect()
    }

    fn units(sim: &Sim, art: &Baked) -> Vec<Unit> {
        let world = &sim.world;
        let mut out = Vec::new();
        let side = art.sprite_px();
        for (id, c) in world.citizens().iter() {
            let look = systems::citizen_look_now(world, id, c);
            out.push(Unit {
                pos: c.pos,
                rgba: art.citizen(look),
                side,
            });
        }
        for (_, a) in world.animals().iter() {
            out.push(Unit {
                pos: a.pos,
                rgba: art.animal(a.species, a.tame()),
                side,
            });
        }
        for m in world.monsters() {
            let look = systems::monster_look(world, m);
            out.push(Unit {
                pos: m.pos,
                rgba: art.monster(look),
                side: look.side(),
            });
        }
        out
    }

    fn topdown(art: &Baked, sim: &Sim, decor: &[Vec<Decor>], z: i32) -> Image {
        let map = sim.world.map();
        let (sx, sy, _) = map.size();
        let n = (sx * 32) as usize;
        let mut img = Image::new(n, (sy * 32) as usize);
        let mut chunk = vec![0u8; 16 * 32 * 16 * 32 * 4];
        for cy in 0..sy / 16 {
            for cx in 0..sx / 16 {
                crate::render::draw_chunk(
                    art,
                    map,
                    &decor[z as usize],
                    z,
                    true,
                    (cx, cy),
                    &mut chunk,
                );
                for y in 0..512usize {
                    for x in 0..512usize {
                        let s = (y * 512 + x) * 4;
                        let d = ((cy as usize * 512 + y) * n + cx as usize * 512 + x) * 4;
                        img.rgba[d..d + 4].copy_from_slice(&chunk[s..s + 4]);
                    }
                }
            }
        }
        img
    }

    fn site() -> (sim::Atlas, (u32, u32)) {
        let mut best = None;
        for seed in 1..=8u64 {
            let atlas = sim::Atlas::generate(seed, 65);
            for y in (0..65).step_by(3) {
                for x in (0..65).step_by(3) {
                    if !atlas.can_settle(x, y) {
                        continue;
                    }
                    let g = atlas.ground(x, y, 2, DEPTH);
                    let (sx, sy, sz) = g.map.size();
                    let mut tops = std::collections::BTreeSet::new();
                    let mut water = 0;
                    for yy in 0..sy {
                        for xx in 0..sx {
                            if let Some(t) = (0..sz).rev().find(|&z| {
                                g.map
                                    .get(Pos::new(xx, yy, z))
                                    .is_some_and(|t| t.shape() != Shape::Open)
                            }) {
                                tops.insert(t);
                                if g.map.get(Pos::new(xx, yy, t)).unwrap().shape() == Shape::Liquid
                                {
                                    water += 1;
                                }
                            }
                        }
                    }
                    let score = (tops.len().min(5) as i32) * 100
                        + water.min(150)
                        + g.trees.len().min(60) as i32;
                    if tops.len() >= 3
                        && water > 20
                        && best
                            .as_ref()
                            .is_none_or(|b: &(i32, u64, u32, u32)| score > b.0)
                    {
                        best = Some((score, seed, x, y));
                    }
                }
            }
            if best.is_some_and(|b| b.0 >= 600) {
                break;
            }
        }
        let (score, seed, x, y) = best.expect("a site with hills and water");
        println!("site seed {seed} at ({x},{y}) score {score}");
        (sim::Atlas::generate(seed, 65), (x, y))
    }

    fn sx_of(sim: &Sim) -> i32 {
        sim.world.map().size().0
    }

    fn sy_of(sim: &Sim) -> i32 {
        sim.world.map().size().1
    }

    fn surface_top(sim: &Sim) -> i32 {
        let map = sim.world.map();
        let (sx, sy, sz) = map.size();
        (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .filter_map(|(x, y)| {
                (0..sz).rev().find(|&z| {
                    map.get(Pos::new(x, y, z))
                        .is_some_and(|t| t.shape() != Shape::Open)
                })
            })
            .max()
            .unwrap()
    }

    fn save_views(
        out: &std::path::Path,
        name: &str,
        art: &Baked,
        sim: &Sim,
        view: (i32, i32),
        top: &Image,
    ) {
        let decor = decor_levels(sim);
        let us = units(sim, art);
        let map = revealed(sim.world.map());
        let parts: Vec<_> = sim
            .world
            .tree_parts()
            .map(|(p, part, marked)| (p, TreeLook::of(&sim.world, p, part, marked)))
            .collect();
        let count =
            |f: &dyn Fn(Pos) -> bool| parts.iter().filter(|(p, l)| l.shades() && f(*p)).count();
        let above = above_cut(&map, parts.iter().copied(), view.0);
        println!(
            "{name} view z {}: crowns {} on the cut, {} above it, {} of those on a trunk the cut ends",
            view.0,
            count(&|p| p.z == view.0),
            count(&|p| p.z > view.0),
            above.iter().filter(|c| c.1.shades()).count(),
        );
        for (rot, dir) in "nesw".chars().enumerate() {
            let before = render(art, &map, &decor, &us, view, rot as u8, &[]);
            before.save(&out.join(format!("{name}_{dir}_before.png")));
            let t = Instant::now();
            let img = render(art, &map, &decor, &us, view, rot as u8, &above);
            println!("{name} {dir}: {}x{} in {:?}", img.w, img.h, t.elapsed());
            img.save(&out.join(format!("{name}_{dir}.png")));
            if rot == 0 {
                img.zoomed(2).save(&out.join(format!("{name}_n_2x.png")));
            }
        }
        top.save(&out.join(format!("{name}_topdown.png")));
    }

    /// Every wood beside stone and metal as trees, goods, items and placed
    /// furniture, flat and iso.
    #[test]
    #[ignore = "writes pictures to $I157_OUT"]
    fn dump_the_woods() {
        use crate::render::{Goods, ItemLook, MechLook};
        use sim::{Furniture, ItemKind, PlantKind, TreePart};
        let out = std::path::PathBuf::from(std::env::var("I157_OUT").unwrap());
        std::fs::create_dir_all(&out).unwrap();
        let art = Baked::new();
        let map = revealed(&Map::layered(2, 1, 1, 5, &mut sim::Rng::new(3)));
        let (sx, sy, sz) = map.size();
        let mut decor = vec![vec![Decor::default(); (sx * sy) as usize]; sz as usize];
        let mut above = Vec::new();
        let woods = [
            material::WOOD,
            material::OAK,
            material::BIRCH,
            material::PINE,
            material::WILLOW,
            material::FUNGUS_WOOD,
            material::APPLEWOOD,
            material::PEARWOOD,
            material::BLOCK,
            material::METAL,
        ];
        for (k, &m) in woods.iter().enumerate() {
            let x = 1 + 3 * k as i32;
            let at = |y: i32| (y * sx + x) as usize;
            let level = &mut decor[5];
            let fruit = match m {
                material::APPLEWOOD => Some(PlantKind::Apple),
                material::PEARWOOD => Some(PlantKind::Pear),
                _ => None,
            };
            if let Some(kind) = fruit {
                let look = PlantLook {
                    kind,
                    grown: true,
                    ripe: false,
                    marked: false,
                    form: 0,
                    land: crate::land::Land::Meadow,
                    wet: false,
                };
                level[at(0)].plant = Some(look);
                level[at(2)].plant = Some(look);
            } else if material::wood_kind(m).is_some() || m == material::WOOD {
                let look = |part| TreeLook {
                    part,
                    wood: m,
                    marked: false,
                    cave: m == material::FUNGUS_WOOD,
                    form: 0,
                };
                level[at(0)].tree = Some(look(TreePart::Whole));
                level[at(2)].tree = Some(look(TreePart::Base));
                for (dz, part) in [(1, TreePart::Trunk), (2, TreePart::Crown)] {
                    above.push((Pos::new(x, 2, 5 + dz), look(part)));
                }
                above.push((Pos::new(x, 2, 5), look(TreePart::Base)));
            }
            if material::wood_kind(m).is_some() || m == material::WOOD {
                level[at(4)].goods = Goods::new(m, 100);
                level[at(5)].goods = Goods::new(material::planks_of(m), 100);
            }
            for (y, kind) in [
                ItemKind::Bed,
                ItemKind::Chair,
                ItemKind::Table,
                ItemKind::Barrel,
            ]
            .into_iter()
            .enumerate()
            {
                level[at(7) + y * sx as usize].item = Some(ItemLook {
                    kind,
                    material: m,
                    quality: sim::Quality::Plain,
                    below: [None, None],
                    more: false,
                    gem: None,
                });
            }
            for (y, piece) in [
                (11, Furniture::Bed),
                (12, Furniture::Chair),
                (13, Furniture::Table),
                (14, Furniture::Workshop(sim::WorkshopKind::Carpenter)),
            ] {
                let p = Pos::new(x, y, 5);
                level[at(y)].part =
                    Part::of(piece, p)
                        .map(|(_, part)| part)
                        .nth(if y == 14 { 4 } else { 0 });
                level[at(y)].made = m;
            }
            level[at(15)].mech = Some(MechLook {
                kind: sim::MechKind::Door,
                on: true,
                facing: 0,
            });
            level[at(15)].made = m;
        }
        let mut flat = Image::new((sx * 32) as usize, (sy * 32) as usize);
        let mut chunk = vec![0u8; 512 * 512 * 4];
        for cx in 0..2 {
            crate::render::draw_chunk(&art, &map, &decor[5], 5, true, (cx, 0), &mut chunk);
            for y in 0..512 {
                let d = (y * flat.w + cx as usize * 512) * 4;
                flat.rgba[d..d + 2048].copy_from_slice(&chunk[y * 2048..(y + 1) * 2048]);
            }
        }
        flat.save(&out.join("flat_1x.png"));
        flat.zoomed(4).save(&out.join("flat_4x.png"));
        let above = above_cut(&map, above.into_iter(), 5);
        let iso = render(&art, &map, &decor, &[], (5, 1), 0, &above);
        iso.save(&out.join("iso_1x.png"));
        iso.zoomed(4).save(&out.join("iso_4x.png"));
    }

    #[test]
    #[ignore]
    fn dump_iso() {
        let out = out_dir();
        let art = Baked::new();
        let (atlas, at) = site();
        let plan = founding::Plan::standard(&atlas.people, atlas.site_seed(at.0, at.1));
        let mut sim = site_sim(&atlas, at, 2, &plan);
        let top = surface_top(&sim);
        println!("highest ground z {top}, start {:?}", sim.surface);
        let decor = decor_levels(&sim);
        let low = (0..sy_of(&sim))
            .flat_map(|y| (0..sx_of(&sim)).map(move |x| (x, y)))
            .filter_map(|(x, y)| sim.world.map().top(x, y).map(|p| p.z))
            .min()
            .unwrap();
        let view = (top, top - low + 3);
        let td = topdown(&art, &sim, &decor, top);
        save_views(&out, "scene1", &art, &sim, view, &td);

        let map = sim.world.map();
        let (sx, sy, _) = map.size();
        let (_, _, sz) = map.size();
        let level = |x: i32, y: i32| {
            let z = (0..sz).rev().find(|&z| {
                map.get(Pos::new(x, y, z))
                    .is_some_and(|t| t.shape() != Shape::Open)
            })?;
            (map.get(Pos::new(x, y, z))?.shape() == Shape::Floor).then_some(z)
        };
        let flat = |x0: i32, y0: i32, w: i32, h: i32| {
            let s = level(x0, y0);
            s.filter(|_| (0..h).all(|j| (0..w).all(|i| level(x0 + i, y0 + j) == s)))
        };
        let (ox, oy, s) = (0..sy - 6)
            .flat_map(|y| (0..sx - 7).map(move |x| (x, y)))
            .filter_map(|(x, y)| flat(x, y, 7, 6).map(|s| (x, y, s)))
            .min_by_key(|&(x, y, s)| (s, (x - sx / 2).pow(2) + (y - sy / 2).pow(2), x, y))
            .expect("a flat 7x6 patch");
        println!("dig patch at ({ox},{oy}) level {s}");
        let dig = |kind: DigKind, a: (i32, i32, i32), b: (i32, i32, i32)| Command::Designate {
            area: Area::new(Pos::new(a.0, a.1, a.2), Pos::new(b.0, b.1, b.2)),
            order: DigOrder::new(kind),
        };
        let world = &mut sim.world;
        world.submit(dig(DigKind::Stair, (ox, oy + 1, s), (ox, oy + 1, s - 3)));
        for (x, y) in (1..5).flat_map(|x| (0..3).map(move |y| (x, y))) {
            if (x, y) != (3, 1) {
                let at = (ox + x, oy + y, s - 1);
                world.submit(dig(DigKind::Floor, at, at));
            }
        }
        world.submit(dig(
            DigKind::Floor,
            (ox + 1, oy + 1, s - 3),
            (ox + 4, oy + 3, s - 3),
        ));
        world.submit(dig(
            DigKind::Channel,
            (ox + 5, oy + 4, s),
            (ox + 6, oy + 5, s - 1),
        ));
        world.apply_pending();
        let t = Instant::now();
        for _ in 0..30_000 {
            world.step();
        }
        println!("sim 30000 ticks in {:?}", t.elapsed());
        for (i, (x, y, z)) in [
            (2, 0, s - 1),
            (4, 2, s - 1),
            (2, 2, s - 1),
            (2, 1, s - 3),
            (4, 3, s - 3),
        ]
        .into_iter()
        .enumerate()
        {
            let at = Pos::new(ox + x, oy + y, z);
            if world
                .map()
                .get(at)
                .is_some_and(|t| t.shape() == Shape::Floor)
            {
                world.submit(Command::SpawnCitizen { at });
            } else {
                println!("room spot {i} {at:?} not a floor");
            }
        }
        world.apply_pending();
        for z in [s - 3, s - 1, s] {
            let m = sim.world.map();
            let n = (0..sy)
                .flat_map(|y| (0..sx).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    m.get(Pos::new(x, y, z))
                        .is_some_and(|t| t.shape() == Shape::Floor)
                })
                .count();
            println!("level {z}: {n} floor tiles");
        }
        let decor = decor_levels(&sim);
        let td = topdown(&art, &sim, &decor, s);
        save_views(&out, "scene2", &art, &sim, (s - 1, 4), &td);
        let td = topdown(&art, &sim, &decor, s - 3);
        save_views(&out, "scene3", &art, &sim, (s - 3, 4), &td);
        let td = topdown(&art, &sim, &decor, s);
        save_views(&out, "scene2_surface", &art, &sim, (s, 5), &td);
    }
}
