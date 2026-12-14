//! Draws one z-level of the map into an RGBA pixel buffer. Pure code with
//! no Bevy types, so it is unit-tested directly.

use sim::{
    CHUNK, CropKind, DigKind, Furniture, ItemKind, Map, MaterialId, Piece, Pos, Priority, Shape,
    Species, Tile, WorkshopKind, ZoneKind, material,
};

/// Pixels per tile edge.
pub const TILE: i32 = 16;

pub type Rgb = [u8; 3];

const OPEN_DARK: Rgb = [18, 20, 28];
const GLYPH: Rgb = [235, 225, 195];
const UNKNOWN: Rgb = [34, 32, 38];
const DIGIT_BACK: Rgb = [16, 16, 20];
/// Digit plate of a designation no citizen can reach.
const UNREACHABLE_BACK: Rgb = [150, 24, 24];

/// A designation as drawn: what, how urgent, and whether it is only planned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub kind: DigKind,
    pub priority: Priority,
    pub blueprint: bool,
    pub unreachable: bool,
}

/// Goods lying on a tile as drawn: the material and how full the tile
/// looks, 1 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goods {
    pub material: MaterialId,
    pub fill: u8,
}

impl Goods {
    /// `None` for an empty pile.
    pub fn new(material: MaterialId, amount: u16) -> Option<Goods> {
        (amount > 0).then(|| Goods {
            material,
            fill: amount.div_ceil(10).min(4) as u8,
        })
    }
}

/// Everything drawn over a tile besides the tile itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Decor {
    pub mark: Option<Mark>,
    pub stockpile: bool,
    pub goods: Option<Goods>,
    pub piece: Option<Furniture>,
    /// A piece still to be built.
    pub site: Option<Piece>,
    pub zone: Option<ZoneKind>,
    pub tree: Option<TreeLook>,
    pub plot: Option<PlotLook>,
    pub item: Option<ItemLook>,
}

/// The first item lying on a tile, and whether more lie under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemLook {
    pub kind: ItemKind,
    pub material: MaterialId,
    pub more: bool,
}

/// A farm plot and what grows on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlotLook {
    pub crop: Option<CropKind>,
    pub ripe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeLook {
    pub grown: bool,
    pub marked: bool,
}

const STOCKPILE_HATCH: Rgb = [70, 120, 190];
const FURROW: Rgb = [70, 50, 34];
const SPROUT: Rgb = [96, 168, 72];
const GOODS_EDGE: Rgb = [20, 18, 16];
const BED_FRAME: Rgb = [92, 60, 38];
const BED_PILLOW: Rgb = [232, 226, 210];
const BED_BLANKET: Rgb = [170, 52, 58];
/// Stamp preview colour of a cell with a bed.
pub const BED_GHOST: Rgb = BED_BLANKET;
const BENCH_FRAME: Rgb = [70, 50, 34];
const BENCH_TOP: Rgb = [140, 104, 66];
const LEAVES: Rgb = [52, 118, 58];
const LEAVES_DARK: Rgb = [34, 84, 40];
const TRUNK: Rgb = [96, 66, 40];
const FELL_MARK: Rgb = [236, 176, 48];
/// 5x5 item shapes, one row per entry, high bit on the left.
fn item_glyph(kind: ItemKind) -> [u8; 5] {
    match kind {
        ItemKind::Chair => [0b10000, 0b10000, 0b11111, 0b10001, 0b10001],
        ItemKind::Table => [0b11111, 0b11111, 0b01010, 0b01010, 0b01010],
        ItemKind::Barrel => [0b01110, 0b10001, 0b11111, 0b10001, 0b01110],
        ItemKind::Pick => [0b11111, 0b10101, 0b00100, 0b00100, 0b00100],
        ItemKind::Axe => [0b11010, 0b11110, 0b11010, 0b00010, 0b00010],
    }
}

/// An item is its shape in its material's colour on a dark plate in the
/// middle of the tile, with a dot in the corner when more lie under it.
fn item_pixel(look: ItemLook, px: i32, py: i32) -> Option<Rgb> {
    if look.more && (11..=12).contains(&px) && (11..=12).contains(&py) {
        return Some(goods_color(look.material));
    }
    if !(4..=10).contains(&px) || !(4..=10).contains(&py) {
        return None;
    }
    let (dx, dy) = (px - 5, py - 5);
    let on = (0..5).contains(&dx)
        && (0..5).contains(&dy)
        && item_glyph(look.kind)[dy as usize] >> (4 - dx) & 1 == 1;
    Some(if on {
        goods_color(look.material)
    } else {
        GOODS_EDGE
    })
}

/// Top-left corners of the goods blocks, filled in this order.
const GOODS_SLOTS: [(i32, i32); 4] = [(9, 9), (3, 9), (9, 3), (3, 3)];

/// 3x5 digits 1 to 7, one row per entry, high bit on the left.
const DIGITS: [[u8; 5]; 7] = [
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b110, 0b001, 0b010, 0b100, 0b111],
    [0b110, 0b001, 0b010, 0b001, 0b110],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b110, 0b001, 0b110],
    [0b011, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
];

/// Colour of the priority digit in the tile's top-left corner, if this
/// pixel belongs to it: a dark plate with the digit on top.
fn digit_pixel(level: u8, px: i32, py: i32, ink: Rgb, back: Rgb) -> Option<Rgb> {
    if !(1..=5).contains(&px) || !(1..=7).contains(&py) {
        return None;
    }
    let (dx, dy) = (px - 2, py - 2);
    let on = (0..3).contains(&dx)
        && (0..5).contains(&dy)
        && DIGITS[usize::from(level - 1)][dy as usize] >> (2 - dx) & 1 == 1;
    Some(if on { ink } else { back })
}

pub fn material_color(m: MaterialId) -> Rgb {
    match m {
        material::SOIL => [128, 92, 60],
        material::STONE => [126, 126, 134],
        material::ORE => [112, 104, 100],
        material::BLOCK => [150, 146, 138],
        material::WOOD => [120, 84, 50],
        _ => [200, 0, 200],
    }
}

pub fn material_name(m: MaterialId) -> &'static str {
    match m {
        material::AIR => "air",
        material::SOIL => "soil",
        material::STONE => "stone",
        material::ORE => "ore",
        material::FOOD => "food",
        material::DRINK => "drink",
        material::BLOCK => "block",
        material::METAL => "metal",
        material::WOOD => "wood",
        material::CARCASS => "carcass",
        material::MEAT => "meat",
        material::CURED => "cured meat",
        material::SUNROOT => "sunroot",
        material::DIMCAP => "dimcap",
        material::SUNROOT_SEED => "sunroot seed",
        material::DIMCAP_SEED => "dimcap spore",
        material::MEAL => "meal",
        material::BREW => "brew",
        _ => "unknown",
    }
}

pub fn goods_color(m: MaterialId) -> Rgb {
    match m {
        material::ORE => [222, 182, 64],
        material::FOOD => [196, 120, 64],
        material::DRINK => [80, 150, 230],
        material::BLOCK => [176, 176, 186],
        material::METAL => [196, 206, 220],
        material::WOOD => [168, 118, 70],
        material::CARCASS => [150, 70, 70],
        material::MEAT => [210, 80, 90],
        material::CURED => [150, 90, 60],
        material::SUNROOT => [232, 176, 56],
        material::DIMCAP => [178, 150, 214],
        material::SUNROOT_SEED => [196, 168, 108],
        material::DIMCAP_SEED => [140, 128, 160],
        material::MEAL => [226, 140, 90],
        material::BREW => [190, 130, 40],
        m => scale(material_color(m), 1.3),
    }
}

/// Colour of a goods block if this pixel belongs to one.
fn bed_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(3..=12).contains(&px) || !(2..=13).contains(&py) {
        return None;
    }
    Some(if px == 3 || px == 12 || py == 2 || py == 13 {
        BED_FRAME
    } else if py <= 5 {
        BED_PILLOW
    } else {
        BED_BLANKET
    })
}

/// A workbench with a mark for what it makes in the middle.
fn bench_pixel(kind: WorkshopKind, px: i32, py: i32) -> Option<Rgb> {
    if !(2..=13).contains(&px) || !(4..=11).contains(&py) {
        return None;
    }
    let mark = match kind {
        WorkshopKind::Stonecutter => [176, 176, 186],
        WorkshopKind::Smelter => [230, 120, 40],
        WorkshopKind::Carpenter => [168, 118, 70],
        WorkshopKind::Forge => [200, 60, 40],
        WorkshopKind::Butcher => [178, 40, 48],
        WorkshopKind::Smokehouse => [96, 88, 84],
        WorkshopKind::Kitchen => [236, 160, 64],
        WorkshopKind::Brewery => [150, 100, 40],
    };
    Some(if px == 2 || px == 13 || py == 4 || py == 11 {
        BENCH_FRAME
    } else if (6..=9).contains(&px) && (6..=9).contains(&py) {
        mark
    } else {
        BENCH_TOP
    })
}

/// A chair seen from above: a seat with a back along the top.
fn chair_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(4..=11).contains(&px) || !(3..=12).contains(&py) {
        return None;
    }
    Some(if py <= 4 || px == 4 || px == 11 || py == 12 {
        BENCH_FRAME
    } else {
        BENCH_TOP
    })
}

/// A table seen from above: a wide top with a dark rim.
fn table_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(1..=14).contains(&px) || !(3..=12).contains(&py) {
        return None;
    }
    Some(if px == 1 || px == 14 || py == 3 || py == 12 {
        BENCH_FRAME
    } else {
        BENCH_TOP
    })
}

fn piece_pixel(piece: Furniture, px: i32, py: i32) -> Option<Rgb> {
    match piece {
        Furniture::Bed => bed_pixel(px, py),
        Furniture::Workshop(kind) => bench_pixel(kind, px, py),
        Furniture::Chair => chair_pixel(px, py),
        Furniture::Table => table_pixel(px, py),
    }
}

fn piece_frame(piece: Furniture) -> Rgb {
    match piece {
        Furniture::Bed => BED_FRAME,
        Furniture::Workshop(_) | Furniture::Chair | Furniture::Table => BENCH_FRAME,
    }
}

/// Colour of a piece's plan: its blanket, bench or block.
pub fn piece_color(piece: Piece) -> Rgb {
    match piece {
        Piece::Furniture(Furniture::Bed) => BED_BLANKET,
        Piece::Furniture(Furniture::Workshop(_) | Furniture::Chair | Furniture::Table) => BENCH_TOP,
        Piece::Wall => goods_color(material::BLOCK),
    }
}

pub fn zone_color(kind: ZoneKind) -> Rgb {
    match kind {
        ZoneKind::Bedroom => [160, 100, 210],
        ZoneKind::Dormitory => [60, 180, 165],
    }
}

fn goods_pixel(goods: Goods, px: i32, py: i32) -> Option<Rgb> {
    GOODS_SLOTS[..usize::from(goods.fill)]
        .iter()
        .find(|&&(x, y)| (x..x + 4).contains(&px) && (y..y + 4).contains(&py))
        .map(|&(x, y)| {
            if px == x || py == y || px == x + 3 || py == y + 3 {
                GOODS_EDGE
            } else {
                goods_color(goods.material)
            }
        })
}

pub fn dig_color(kind: DigKind) -> Rgb {
    match kind {
        DigKind::Floor => [240, 200, 60],
        DigKind::Stair => [80, 200, 230],
        DigKind::Channel => [240, 130, 50],
        DigKind::Ramp => [110, 220, 110],
        DigKind::Remove => [200, 120, 230],
    }
}

fn scale(c: Rgb, f: f32) -> Rgb {
    c.map(|v| (f32::from(v) * f).clamp(0.0, 255.0) as u8)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t) as u8)
}

fn noise(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ (z as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 12)
}

fn is_stair_glyph(px: i32, py: i32) -> bool {
    (3..=12).contains(&px)
        && (3..=12).contains(&py)
        && ((px - py).abs() <= 0 || (px + py - 15).abs() <= 0)
}

fn is_ramp_glyph(px: i32, py: i32) -> bool {
    (4..=11).contains(&py)
        && (2 * px - 15).abs() <= 2 * (py - 4) + 1
        && (py == 11 || (2 * px - 15).abs() >= 2 * (py - 4) - 1)
}

/// Colour of pixel (`px`, `py`) inside a tile that is seen directly.
fn solid_pixel(tile: Tile, p: Pos, px: i32, py: i32) -> Rgb {
    let base = material_color(tile.material());
    let n = noise(p.x * TILE + px, p.y * TILE + py, p.z);
    let grain = 0.92 + (n % 17) as f32 / 100.0;
    match tile.shape() {
        Shape::Wall => {
            if tile.material() == material::ORE && n.is_multiple_of(11) {
                return [222, 182, 64];
            }
            let mortar = py % 8 == 0 || (px + if (py / 8) % 2 == 0 { 0 } else { 8 }) % 16 == 0;
            scale(base, if mortar { 0.72 } else { grain })
        }
        Shape::Floor => scale(base, 0.55 * grain),
        Shape::Stair => {
            if is_stair_glyph(px, py) {
                GLYPH
            } else {
                scale(base, 0.55 * grain)
            }
        }
        Shape::Ramp => {
            if is_ramp_glyph(px, py) {
                GLYPH
            } else {
                scale(base, 0.6 * grain)
            }
        }
        Shape::Open => OPEN_DARK,
    }
}

fn unknown_pixel(p: Pos, px: i32, py: i32) -> Rgb {
    let n = noise(p.x * TILE + px, p.y * TILE + py, p.z);
    scale(UNKNOWN, 0.9 + (n % 9) as f32 / 50.0)
}

/// Colour of an open tile: a faded view of what is below it.
fn open_pixel(map: &Map, p: Pos, px: i32, py: i32) -> Rgb {
    match map.get(p.down()) {
        Some(below) if !below.revealed() => scale(unknown_pixel(p, px, py), 0.6),
        Some(below) if below.shape() == Shape::Wall => {
            let base = material_color(below.material());
            scale(base, 0.42)
        }
        Some(below) if below.shape() != Shape::Open => {
            mix(solid_pixel(below, p.down(), px, py), OPEN_DARK, 0.6)
        }
        _ => OPEN_DARK,
    }
}

/// Designations on level `z`, indexed by `y * width + x`.
pub fn designations(map: &Map, jobs: impl Iterator<Item = (Pos, Mark)>, z: i32) -> Vec<Decor> {
    let (sx, sy, _) = map.size();
    let mut out = vec![Decor::default(); (sx * sy) as usize];
    for (p, mark) in jobs {
        if p.z == z {
            out[(p.y * sx + p.x) as usize].mark = Some(mark);
        }
    }
    out
}

/// Adds furniture, sites and zone tiles on level `z` to `decor`.
pub fn lay_rooms(
    map: &Map,
    decor: &mut [Decor],
    pieces: impl Iterator<Item = (Pos, Furniture)>,
    sites: impl Iterator<Item = (Pos, Piece)>,
    zones: impl Iterator<Item = (sim::Area, ZoneKind)>,
    z: i32,
) {
    let size = map.size();
    let sx = size.0;
    for (area, kind) in zones {
        let Some(level) = sim::Area::new(
            sim::Pos::new(area.min().x, area.min().y, z),
            sim::Pos::new(area.max().x, area.max().y, z),
        )
        .clamped(size)
        .filter(|_| (area.min().z..=area.max().z).contains(&z)) else {
            continue;
        };
        for p in level.positions() {
            decor[(p.y * sx + p.x) as usize].zone = Some(kind);
        }
    }
    for (p, piece) in pieces.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].piece = Some(piece);
    }
    for (p, piece) in sites.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].site = Some(piece);
    }
}

/// Adds farm plots on level `z` to `decor`.
pub fn lay_plots(
    map: &Map,
    decor: &mut [Decor],
    plots: impl Iterator<Item = (Pos, PlotLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in plots.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].plot = Some(look);
    }
}

/// Dark furrows every fourth row, with a plant on each furrow: a green
/// sprout while growing, then the crop's colour once ripe.
fn plot_pixel(look: PlotLook, px: i32, py: i32) -> Option<Rgb> {
    let furrow = py % 4 == 1;
    let plant = furrow && px % 4 == 2;
    match look.crop {
        Some(kind) if plant || (look.ripe && furrow && px % 4 == 1) => {
            Some(if look.ripe { crop_color(kind) } else { SPROUT })
        }
        _ => furrow.then_some(FURROW),
    }
}

pub fn crop_color(kind: CropKind) -> Rgb {
    match kind {
        CropKind::Sunroot => [232, 176, 56],
        CropKind::Dimcap => [178, 150, 214],
    }
}

/// Adds trees on level `z` to `decor`.
pub fn lay_trees(
    map: &Map,
    decor: &mut [Decor],
    trees: impl Iterator<Item = (Pos, TreeLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in trees.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].tree = Some(look);
    }
}

/// A sapling is a small tuft, a grown tree a round crown over a trunk.
/// Trees marked for felling get notched corners.
fn tree_pixel(look: TreeLook, px: i32, py: i32) -> Option<Rgb> {
    let edge = |v: i32| !(2..=TILE - 3).contains(&v);
    let corner = edge(px) && edge(py);
    if look.marked && corner {
        return Some(FELL_MARK);
    }
    let (dx, dy) = (px * 2 - (TILE - 1), py * 2 - (TILE - 1));
    let d2 = dx * dx + dy * dy;
    if look.grown {
        if d2 <= 13 * 13 {
            Some(if (px + py) % 5 == 0 {
                LEAVES_DARK
            } else {
                LEAVES
            })
        } else if (7..=8).contains(&px) && py >= 13 {
            Some(TRUNK)
        } else {
            None
        }
    } else {
        (d2 <= 5 * 5).then_some(LEAVES)
    }
}

/// Adds items on level `z` to `decor`.
pub fn lay_items(
    map: &Map,
    decor: &mut [Decor],
    items: impl Iterator<Item = (Pos, ItemLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in items.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].item = Some(look);
    }
}

/// Adds stockpile tiles and goods on level `z` to `decor`.
pub fn lay_ground(
    map: &Map,
    decor: &mut [Decor],
    stockpile: impl Iterator<Item = Pos>,
    piles: impl Iterator<Item = (Pos, Goods)>,
    z: i32,
) {
    let sx = map.size().0;
    let at = |p: Pos| (p.y * sx + p.x) as usize;
    for p in stockpile.filter(|p| p.z == z) {
        decor[at(p)].stockpile = true;
    }
    for (p, goods) in piles.filter(|(p, _)| p.z == z) {
        decor[at(p)].goods = Some(goods);
    }
}

#[cfg(test)]
/// Draws level `z` into `out`, which holds `width * TILE` by
/// `height * TILE` RGBA pixels, top row first.
pub fn draw_level(map: &Map, decor: &[Decor], z: i32, out: &mut [u8]) {
    let (sx, sy, _) = map.size();
    let row = (sx * TILE) as usize;
    assert_eq!(out.len(), row * (sy * TILE) as usize * 4);
    for ty in 0..sy {
        for tx in 0..sx {
            draw_tile(
                map,
                decor[(ty * sx + tx) as usize],
                Pos::new(tx, ty, z),
                out,
                row,
                tx * TILE,
                ty * TILE,
            );
        }
    }
}

/// Draws one chunk column of level `z` into `out`, which holds
/// `CHUNK * TILE` square RGBA pixels, top row first.
pub fn draw_chunk(map: &Map, decor: &[Decor], z: i32, (cx, cy): (i32, i32), out: &mut [u8]) {
    let sx = map.size().0;
    let row = (CHUNK * TILE) as usize;
    assert_eq!(out.len(), row * row * 4);
    for ly in 0..CHUNK {
        for lx in 0..CHUNK {
            let (tx, ty) = (cx * CHUNK + lx, cy * CHUNK + ly);
            draw_tile(
                map,
                decor[(ty * sx + tx) as usize],
                Pos::new(tx, ty, z),
                out,
                row,
                lx * TILE,
                ly * TILE,
            );
        }
    }
}

/// Draws the tile at `p` with its top-left pixel at (`ox`, `oy`) in `out`,
/// whose rows are `row` pixels wide.
/// Unrevealed tiles are drawn as unknown rock. Stockpile tiles are
/// hatched, zones tinted, furniture drawn on top and goods are blocks, one per
/// ten units. Designations get a
/// dashed border in their kind's colour and a priority digit; live ones are
/// also tinted, blueprints are not.
fn draw_tile(map: &Map, decor: Decor, p: Pos, out: &mut [u8], row: usize, ox: i32, oy: i32) {
    let tile = map.get(p).expect("inside the map");
    for py in 0..TILE {
        for px in 0..TILE {
            let mut c = if !tile.revealed() {
                unknown_pixel(p, px, py)
            } else if tile.shape() == Shape::Open {
                open_pixel(map, p, px, py)
            } else {
                solid_pixel(tile, p, px, py)
            };
            if decor.stockpile && (px + py) % 4 == 0 {
                c = mix(c, STOCKPILE_HATCH, 0.5);
            }
            if let Some(kind) = decor.zone {
                c = mix(c, zone_color(kind), 0.25);
            }
            if let Some(t) = decor.plot.and_then(|l| plot_pixel(l, px, py)) {
                c = t;
            }
            if let Some(t) = decor.tree.and_then(|t| tree_pixel(t, px, py)) {
                c = t;
            }
            if let Some(b) = decor.piece.and_then(|f| piece_pixel(f, px, py)) {
                c = b;
            }
            match decor.site {
                Some(Piece::Furniture(f))
                    if piece_pixel(f, px, py) == Some(piece_frame(f)) && (px + py) % 4 < 2 =>
                {
                    c = mix(c, piece_frame(f), 0.7);
                }
                Some(Piece::Wall) if (1..TILE - 1).contains(&px) && (1..TILE - 1).contains(&py) => {
                    let ring = px == 1 || py == 1 || px == TILE - 2 || py == TILE - 2;
                    if ring && (px + py) % 4 < 2 {
                        c = mix(c, goods_color(material::BLOCK), 0.8);
                    }
                }
                _ => {}
            }
            if let Some(g) = decor.goods.and_then(|g| goods_pixel(g, px, py)) {
                c = g;
            }
            if let Some(i) = decor.item.and_then(|i| item_pixel(i, px, py)) {
                c = i;
            }
            if let Some(mark) = decor.mark {
                let back = if mark.unreachable {
                    UNREACHABLE_BACK
                } else {
                    DIGIT_BACK
                };
                let color = dig_color(mark.kind);
                let edge = px == 0 || py == 0 || px == TILE - 1 || py == TILE - 1;
                let dash = (px + py) % 6 < 3;
                c = if let Some(d) = digit_pixel(mark.priority.level(), px, py, color, back) {
                    d
                } else if edge && dash {
                    color
                } else if mark.blueprint {
                    c
                } else {
                    mix(c, color, 0.3)
                };
            }
            let i = ((oy + py) as usize * row + (ox + px) as usize) * 4;
            out[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// What a tile's pixels depend on: the tile, the tile below (seen through
/// open space) and what lies over it. Equal keys draw equal pixels.
type TileKey = (u32, u32, Decor);

/// Remembers what each tile of one level looked like when last drawn, so
/// only chunks with a changed tile are redrawn.
#[derive(Default)]
pub struct LevelCache {
    z: Option<i32>,
    keys: Vec<TileKey>,
}

impl LevelCache {
    /// Chunk columns of level `z` with any tile that changed since the
    /// last call, in row order. A new level makes every chunk dirty.
    pub fn dirty_chunks(&mut self, map: &Map, decor: &[Decor], z: i32) -> Vec<(i32, i32)> {
        let (sx, sy, _) = map.size();
        let fresh = self.z != Some(z) || self.keys.len() != (sx * sy) as usize;
        if fresh {
            self.z = Some(z);
            self.keys = vec![(u32::MAX, u32::MAX, Decor::default()); (sx * sy) as usize];
        }
        let (cw, ch) = (sx / CHUNK, sy / CHUNK);
        let mut dirty = vec![fresh; (cw * ch) as usize];
        for ty in 0..sy {
            for tx in 0..sx {
                let i = (ty * sx + tx) as usize;
                let p = Pos::new(tx, ty, z);
                let bits = |p| map.get(p).map_or(0, |t: Tile| t.bits());
                let key = (bits(p), bits(p.down()), decor[i]);
                if self.keys[i] != key {
                    self.keys[i] = key;
                    dirty[((ty / CHUNK) * cw + tx / CHUNK) as usize] = true;
                }
            }
        }
        (0..ch)
            .flat_map(|cy| (0..cw).map(move |cx| (cx, cy)))
            .filter(|&(cx, cy)| dirty[(cy * cw + cx) as usize])
            .collect()
    }
}

/// World-space centre of a chunk column's image, matching [`tile_center`].
pub fn chunk_center(map_size: (i32, i32, i32), cx: i32, cy: i32) -> (f32, f32) {
    let (x0, y0) = tile_center(map_size, cx * CHUNK, cy * CHUNK);
    let (x1, y1) = tile_center(map_size, cx * CHUNK + CHUNK - 1, cy * CHUNK + CHUNK - 1);
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
}

/// Tame animals are drawn paler than their wild kin.
pub fn animal_color(species: Species, tame: bool) -> [u8; 3] {
    let wild = match species {
        Species::Fernstag => [184, 136, 84],
        Species::Burrowhop => [214, 204, 180],
        Species::Tuskhog => [104, 70, 52],
    };
    if tame {
        wild.map(|c| c + (255 - c) / 3)
    } else {
        wild
    }
}

/// World-space centre of a tile, with the map image centred on the origin
/// and y pointing up on screen.
pub fn tile_center(map_size: (i32, i32, i32), x: i32, y: i32) -> (f32, f32) {
    let (w, h) = ((map_size.0 * TILE) as f32, (map_size.1 * TILE) as f32);
    let t = TILE as f32;
    (
        x as f32 * t + t / 2.0 - w / 2.0,
        h / 2.0 - (y as f32 * t + t / 2.0),
    )
}

/// Tile under a world-space point, if it is on the map.
pub fn tile_at(map_size: (i32, i32, i32), wx: f32, wy: f32) -> Option<(i32, i32)> {
    let (w, h) = ((map_size.0 * TILE) as f32, (map_size.1 * TILE) as f32);
    let x = ((wx + w / 2.0) / TILE as f32).floor() as i32;
    let y = ((h / 2.0 - wy) / TILE as f32).floor() as i32;
    ((0..map_size.0).contains(&x) && (0..map_size.1).contains(&y)).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Rng;

    #[test]
    fn trees_draw_a_crown_or_a_tuft_and_marked_corners() {
        let grown = TreeLook {
            grown: true,
            marked: false,
        };
        let sapling = TreeLook {
            grown: false,
            marked: true,
        };
        assert!(tree_pixel(grown, 4, 7).is_some());
        assert_eq!(tree_pixel(sapling, 4, 7), None);
        assert!(tree_pixel(sapling, 7, 7).is_some());
        assert_eq!(tree_pixel(sapling, 0, 0), Some(FELL_MARK));
        assert_eq!(tree_pixel(grown, 0, 0), None);
    }

    #[test]
    fn items_draw_their_shape_in_their_material_and_a_dot_for_more() {
        let chair = ItemLook {
            kind: ItemKind::Chair,
            material: material::WOOD,
            more: false,
        };
        let wood = goods_color(material::WOOD);
        assert_eq!(item_pixel(chair, 5, 5), Some(wood));
        assert_eq!(item_pixel(chair, 6, 5), Some(GOODS_EDGE));
        assert_eq!(item_pixel(chair, 4, 4), Some(GOODS_EDGE));
        assert_eq!(item_pixel(chair, 12, 12), None);
        let pile = ItemLook {
            more: true,
            ..chair
        };
        assert_eq!(item_pixel(pile, 12, 12), Some(wood));
        let shapes: std::collections::BTreeSet<_> =
            ItemKind::ALL.into_iter().map(item_glyph).collect();
        assert_eq!(shapes.len(), ItemKind::ALL.len());
    }

    fn mark(kind: DigKind) -> Mark {
        Mark {
            kind,
            priority: Priority::DEFAULT,
            blueprint: false,
            unreachable: false,
        }
    }

    #[test]
    fn unreachable_designations_get_a_red_plate() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let lost = Mark {
            unreachable: true,
            ..mark(DigKind::Floor)
        };
        let out = level(&map, 7, &[(p, lost)]);
        assert_eq!(pixel(&map, &out, 3, 3, 1, 1), UNREACHABLE_BACK);
    }

    /// A layered map with everything revealed, so tests see real tiles.
    fn seen_map(surface: i32) -> Map {
        let mut map = Map::layered(1, 1, 1, surface, &mut Rng::new(1));
        let all: Vec<Pos> = (0..map.volume()).map(|i| map.pos_of(i)).collect();
        for p in all {
            let t = map.get(p).unwrap();
            map.set(p, t.with_revealed(true));
        }
        map
    }

    fn level(map: &Map, z: i32, marks: &[(Pos, Mark)]) -> Vec<u8> {
        let (sx, sy, _) = map.size();
        let mut out = vec![0; (sx * TILE * sy * TILE * 4) as usize];
        let d = designations(map, marks.iter().copied(), z);
        draw_level(map, &d, z, &mut out);
        out
    }

    fn pixel(map: &Map, out: &[u8], x: i32, y: i32, px: i32, py: i32) -> Rgb {
        let row = (map.size().0 * TILE) as usize;
        let i = ((y * TILE + py) as usize * row + (x * TILE + px) as usize) * 4;
        [out[i], out[i + 1], out[i + 2]]
    }

    fn brightness(c: Rgb) -> u32 {
        c.iter().map(|&v| u32::from(v)).sum()
    }

    #[test]
    fn chunks_draw_the_same_pixels_as_the_whole_level() {
        let map = seen_map(8);
        let marks = designations(
            &map,
            [(Pos::new(20, 3, 7), mark(DigKind::Ramp))].into_iter(),
            7,
        );
        let mut whole = vec![0; (map.size().0 * TILE * map.size().1 * TILE * 4) as usize];
        draw_level(&map, &marks, 7, &mut whole);
        let side = (CHUNK * TILE) as usize;
        let mut chunk = vec![0; side * side * 4];
        draw_chunk(&map, &marks, 7, (0, 0), &mut chunk);
        let row = (map.size().0 * TILE) as usize;
        for y in 0..side {
            assert_eq!(
                chunk[y * side * 4..(y + 1) * side * 4],
                whole[y * row * 4..(y * row + side) * 4]
            );
        }
    }

    #[test]
    fn only_chunks_with_changes_are_dirty() {
        let mut map = Map::layered(2, 2, 1, 8, &mut Rng::new(1));
        let none = vec![Decor::default(); (map.size().0 * map.size().1) as usize];
        let mut cache = LevelCache::default();
        assert_eq!(cache.dirty_chunks(&map, &none, 8).len(), 4);
        assert!(cache.dirty_chunks(&map, &none, 8).is_empty());

        map.set(Pos::new(20, 3, 7), Tile::new(material::STONE, Shape::Floor));
        assert_eq!(
            cache.dirty_chunks(&map, &none, 8),
            vec![(1, 0)],
            "the level below shows through"
        );
        let marks = designations(
            &map,
            [(Pos::new(2, 30, 8), mark(DigKind::Floor))].into_iter(),
            8,
        );
        assert_eq!(cache.dirty_chunks(&map, &marks, 8), vec![(0, 1)]);
        assert_eq!(cache.dirty_chunks(&map, &marks, 7).len(), 4);
    }

    #[test]
    fn tile_world_round_trip() {
        let size = (64, 48, 16);
        for (x, y) in [(0, 0), (63, 47), (10, 20)] {
            let (wx, wy) = tile_center(size, x, y);
            assert_eq!(tile_at(size, wx, wy), Some((x, y)));
        }
        let (wx, wy) = tile_center(size, 0, 0);
        assert_eq!(tile_at(size, wx - TILE as f32, wy), None);
    }

    #[test]
    fn walls_are_brighter_than_floors_and_open_ghosts_are_darker_still() {
        let map = seen_map(8);
        let floor = level(&map, 8, &[]);
        let wall = level(&map, 7, &[]);
        let open = level(&map, 9, &[]);
        let f = brightness(pixel(&map, &floor, 4, 4, 5, 5));
        let w = brightness(pixel(&map, &wall, 4, 4, 5, 5));
        let o = brightness(pixel(&map, &open, 4, 4, 5, 5));
        assert!(w > f, "wall {w} floor {f}");
        assert!(f > o, "floor {f} open {o}");
    }

    #[test]
    fn designations_tint_their_tile_only() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let plain = level(&map, 7, &[]);
        let marked = level(&map, 7, &[(p, mark(DigKind::Channel))]);
        assert_ne!(
            pixel(&map, &plain, 3, 3, 9, 9),
            pixel(&map, &marked, 3, 3, 9, 9)
        );
        assert_eq!(
            pixel(&map, &plain, 4, 3, 9, 9),
            pixel(&map, &marked, 4, 3, 9, 9)
        );
        assert_eq!(
            pixel(&map, &marked, 3, 3, 0, 0),
            dig_color(DigKind::Channel)
        );
    }

    #[test]
    fn blueprints_keep_the_border_but_not_the_tint() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let plain = level(&map, 7, &[]);
        let plan = Mark {
            blueprint: true,
            ..mark(DigKind::Floor)
        };
        let planned = level(&map, 7, &[(p, plan)]);
        assert_eq!(
            pixel(&map, &plain, 3, 3, 9, 9),
            pixel(&map, &planned, 3, 3, 9, 9)
        );
        assert_eq!(pixel(&map, &planned, 3, 3, 0, 0), dig_color(DigKind::Floor));
    }

    #[test]
    fn priority_digit_is_drawn_in_the_corner() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let one = level(
            &map,
            7,
            &[(
                p,
                Mark {
                    priority: Priority::HIGHEST,
                    ..mark(DigKind::Floor)
                },
            )],
        );
        let seven = level(
            &map,
            7,
            &[(
                p,
                Mark {
                    priority: Priority::LOWEST,
                    ..mark(DigKind::Floor)
                },
            )],
        );
        assert_eq!(pixel(&map, &one, 3, 3, 3, 2), dig_color(DigKind::Floor));
        assert_eq!(pixel(&map, &one, 3, 3, 2, 2), DIGIT_BACK);
        assert_eq!(pixel(&map, &seven, 3, 3, 2, 2), dig_color(DigKind::Floor));
    }

    #[test]
    fn unrevealed_rock_hides_its_material() {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        map.set(Pos::new(2, 2, 3), Tile::new(material::ORE, Shape::Wall));
        let out = level(&map, 3, &[]);
        let ore: Vec<Rgb> = (0..TILE)
            .flat_map(|py| (0..TILE).map(move |px| (px, py)))
            .map(|(px, py)| pixel(&map, &out, 2, 2, px, py))
            .collect();
        assert!(
            ore.iter()
                .all(|&c| brightness(c) < brightness(UNKNOWN) + 20)
        );
    }

    fn ground(map: &Map, z: i32, stock: &[Pos], piles: &[(Pos, Goods)]) -> Vec<u8> {
        let (sx, sy, _) = map.size();
        let mut decor = designations(map, std::iter::empty(), z);
        lay_ground(
            map,
            &mut decor,
            stock.iter().copied(),
            piles.iter().copied(),
            z,
        );
        let mut out = vec![0; (sx * TILE * sy * TILE * 4) as usize];
        draw_level(map, &decor, z, &mut out);
        out
    }

    #[test]
    fn goods_fill_rounds_up_per_ten_units_and_caps_at_four() {
        assert_eq!(Goods::new(material::STONE, 0), None);
        let fill = |n| Goods::new(material::STONE, n).unwrap().fill;
        assert_eq!(
            [fill(1), fill(10), fill(11), fill(40), fill(400)],
            [1, 1, 2, 4, 4]
        );
    }

    #[test]
    fn stockpiles_hatch_and_goods_draw_one_block_per_fill() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 8);
        let plain = level(&map, 8, &[]);
        let stock = ground(&map, 8, &[p], &[]);
        assert_ne!(
            pixel(&map, &plain, 3, 3, 4, 4),
            pixel(&map, &stock, 3, 3, 4, 4)
        );
        assert_eq!(
            pixel(&map, &plain, 4, 3, 4, 4),
            pixel(&map, &stock, 4, 3, 4, 4)
        );

        let two = Goods::new(material::ORE, 15).unwrap();
        let out = ground(&map, 8, &[], &[(p, two)]);
        let ore = goods_color(material::ORE);
        assert_eq!(pixel(&map, &out, 3, 3, 10, 10), ore);
        assert_eq!(pixel(&map, &out, 3, 3, 4, 10), ore);
        assert_eq!(pixel(&map, &out, 3, 3, 9, 9), GOODS_EDGE);
        assert_ne!(pixel(&map, &out, 3, 3, 10, 4), ore, "third slot is empty");
    }

    #[test]
    fn goods_changes_dirty_their_chunk() {
        let map = Map::layered(2, 2, 1, 8, &mut Rng::new(1));
        let mut cache = LevelCache::default();
        let mut decor = designations(&map, std::iter::empty(), 8);
        cache.dirty_chunks(&map, &decor, 8);
        let goods = Goods::new(material::STONE, 5).unwrap();
        lay_ground(
            &map,
            &mut decor,
            std::iter::empty(),
            [(Pos::new(20, 20, 8), goods)].into_iter(),
            8,
        );
        assert_eq!(cache.dirty_chunks(&map, &decor, 8), vec![(1, 1)]);
    }

    #[test]
    fn glyphs_mark_stairs_and_ramps() {
        let mut map = seen_map(8);
        let seen = |s| Tile::new(material::SOIL, s).with_revealed(true);
        map.set(Pos::new(2, 2, 8), seen(Shape::Stair));
        map.set(Pos::new(5, 2, 8), seen(Shape::Ramp));
        let out = level(&map, 8, &[]);
        assert_eq!(pixel(&map, &out, 2, 2, 3, 3), GLYPH);
        assert_eq!(pixel(&map, &out, 5, 2, 7, 4), GLYPH);
        assert_ne!(pixel(&map, &out, 6, 2, 3, 3), GLYPH);
    }

    #[test]
    fn furniture_and_sites_draw_over_a_zone_tint_that_covers_only_its_level() {
        let map = seen_map(8);
        let (sx, sy, _) = map.size();
        let draw = |pieces: &[Pos], sites: &[Pos], zones: &[(sim::Area, ZoneKind)]| {
            let mut decor = designations(&map, std::iter::empty(), 8);
            let shop = Furniture::Workshop(WorkshopKind::Smelter);
            lay_rooms(
                &map,
                &mut decor,
                pieces
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| (p, if i == 0 { Furniture::Bed } else { shop })),
                sites.iter().enumerate().map(|(i, &p)| {
                    (
                        p,
                        if i == 0 {
                            Piece::Furniture(Furniture::Bed)
                        } else {
                            Piece::Wall
                        },
                    )
                }),
                zones.iter().copied(),
                8,
            );
            let mut out = vec![0; (sx * TILE * sy * TILE * 4) as usize];
            draw_level(&map, &decor, 8, &mut out);
            out
        };
        let plain = draw(&[], &[], &[]);
        let room = sim::Area::new(Pos::new(1, 1, 8), Pos::new(3, 2, 8));
        let below = sim::Area::new(Pos::new(5, 5, 7), Pos::new(6, 6, 7));
        let zoned = draw(
            &[Pos::new(2, 1, 8), Pos::new(6, 1, 8)],
            &[Pos::new(4, 4, 8), Pos::new(1, 5, 8)],
            &[(room, ZoneKind::Bedroom), (below, ZoneKind::Dormitory)],
        );
        assert_ne!(
            pixel(&map, &plain, 3, 2, 1, 1),
            pixel(&map, &zoned, 3, 2, 1, 1)
        );
        assert_eq!(
            pixel(&map, &plain, 4, 2, 1, 1),
            pixel(&map, &zoned, 4, 2, 1, 1)
        );
        assert_eq!(
            pixel(&map, &plain, 5, 5, 1, 1),
            pixel(&map, &zoned, 5, 5, 1, 1)
        );
        assert_eq!(pixel(&map, &zoned, 2, 1, 6, 4), BED_PILLOW);
        assert_eq!(pixel(&map, &zoned, 2, 1, 6, 9), BED_BLANKET);
        assert_eq!(pixel(&map, &zoned, 2, 1, 3, 9), BED_FRAME);
        assert_ne!(
            pixel(&map, &zoned, 4, 4, 3, 5),
            pixel(&map, &plain, 4, 4, 3, 5)
        );
        assert_ne!(pixel(&map, &zoned, 4, 4, 6, 4), BED_PILLOW);
        assert_eq!(pixel(&map, &zoned, 6, 1, 2, 8), BENCH_FRAME);
        assert_eq!(pixel(&map, &zoned, 6, 1, 4, 8), BENCH_TOP);
        assert_eq!(pixel(&map, &zoned, 6, 1, 7, 7), [230, 120, 40]);
        assert_ne!(
            pixel(&map, &zoned, 1, 5, 1, 4),
            pixel(&map, &plain, 1, 5, 1, 4)
        );
        assert_eq!(
            pixel(&map, &zoned, 1, 5, 7, 7),
            pixel(&map, &plain, 1, 5, 7, 7)
        );
    }
}
