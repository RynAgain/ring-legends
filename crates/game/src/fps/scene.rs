//! The fort as the eye may see it: one cell a tile, holding only what the
//! fort view would show there.

use crate::render::Decor;
use sim::{CHUNK, Map, MaterialId, Pos, Shape};
use std::collections::{BTreeMap, BTreeSet};

/// Height of one level in tiles, so a corridor is not a crawl space.
pub const LEVEL: f32 = 1.25;
/// How thick a floor is, all of it below the height walked at: one tread of
/// a stair's eight, so the last of them is the landing itself.
pub const SLAB: f32 = LEVEL / 8.0;
/// How high over its bed the top of a full tile of flowing water is.
pub const BRIM: f32 = LEVEL * 0.8;
/// How high over its tile's floor a lake lies: level with the shore, but
/// far enough off the bed that the two do not flicker.
pub const LAKE: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Not yet seen: an anonymous block, whatever it really is.
    Hidden,
    Open,
    Wall,
    Floor,
    Stair,
    Ramp,
    Liquid,
}

impl Kind {
    /// Stands on a floor [`SLAB`] thick.
    pub fn floored(self) -> bool {
        matches!(self, Kind::Floor | Kind::Stair | Kind::Ramp | Kind::Liquid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub kind: Kind,
    pub material: MaterialId,
    /// A shut door, hatch or grate.
    pub blocked: bool,
    pub lift: bool,
    /// Only open air above.
    pub sky: bool,
    pub things: Decor,
}

impl Default for Cell {
    fn default() -> Cell {
        Cell {
            kind: Kind::Hidden,
            material: 0,
            blocked: false,
            lift: false,
            sky: false,
            things: Decor::default(),
        }
    }
}

impl Cell {
    /// Fills its whole tile.
    pub fn solid(&self) -> bool {
        matches!(self.kind, Kind::Hidden | Kind::Wall)
    }

    pub fn walkable(&self) -> bool {
        matches!(self.kind, Kind::Floor | Kind::Stair | Kind::Ramp) && !self.blocked
    }
}

/// The parts of a level's decoration that first person shows.
fn things(d: Decor) -> Decor {
    Decor {
        mark: d.mark,
        stockpile: d.stockpile,
        gather: d.gather,
        zone: d.zone,
        piece: d.piece,
        part: d.part,
        plan: d.plan,
        made: d.made,
        site: d.site,
        plant: d.plant,
        tree: d.tree,
        item: d.item,
        goods: d.goods,
        mech: d.mech,
        blood: d.blood,
        plot: d.plot,
        water: d.water,
        magma: d.magma,
        fire: d.fire,
        cart: d.cart,
        turf: d.turf,
        snow: d.snow,
        ..Decor::default()
    }
}

/// Decoration and cells are held a level at a time, so a level can be read
/// again on its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub size: (i32, i32, i32),
    /// `None` while nothing of the level has been seen or read.
    levels: Vec<Option<Vec<Cell>>>,
    /// Per column, the highest level that is not seen open air.
    roof: Vec<i32>,
    /// The name on each coffin with somebody in it.
    names: BTreeMap<Pos, String>,
}

/// A chunk, by its place in chunks.
pub type Chunk = (i32, i32, i32);

/// How far a cell's change can show in the mesh: light reaches two tiles.
const REACH: i32 = 2;

/// Whether anything of level `z` has been seen.
pub fn seen(map: &Map, z: i32) -> bool {
    let (sx, sy, _) = map.size();
    (0..sy).any(|y| (0..sx).any(|x| map.get(Pos::new(x, y, z)).is_some_and(|t| t.revealed())))
}

impl Grid {
    pub fn new(map: &Map) -> Grid {
        let size = map.size();
        let mut grid = Grid {
            size,
            levels: vec![None; size.2 as usize],
            roof: vec![0; (size.0 * size.1) as usize],
            names: BTreeMap::new(),
        };
        grid.roof_over(map);
        grid
    }

    /// The whole fort at once; `decor` gives level `z`'s, row by row.
    #[cfg(test)]
    pub fn build(map: &Map, mut decor: impl FnMut(i32) -> Vec<Decor>) -> Grid {
        let mut grid = Grid::new(map);
        for z in 0..grid.size.2 {
            if seen(map, z) {
                grid.set_level(map, z, &decor(z));
            }
        }
        grid
    }

    /// Finds again which tiles the sky reaches.
    pub fn roof_over(&mut self, map: &Map) {
        let (sx, sy, sz) = self.size;
        for y in 0..sy {
            for x in 0..sx {
                let open = |z| {
                    map.get(Pos::new(x, y, z))
                        .is_some_and(|t| t.revealed() && t.shape() == Shape::Open)
                };
                let top = (0..sz).rev().find(|&z| !open(z)).unwrap_or(0);
                self.roof[(y * sx + x) as usize] = top;
            }
        }
    }

    /// Reads level `z` again and returns the chunks to be drawn again.
    pub fn set_level(&mut self, map: &Map, z: i32, decor: &[Decor]) -> Vec<Chunk> {
        let (sx, sy, _) = self.size;
        let mut cells = vec![Cell::default(); (sx * sy) as usize];
        for y in 0..sy {
            for x in 0..sx {
                let column = (y * sx + x) as usize;
                let Some(tile) = map.get(Pos::new(x, y, z)).filter(|t| t.revealed()) else {
                    // An order may be given for rock nobody has seen.
                    cells[column].things.mark = decor.get(column).and_then(|d| d.mark);
                    continue;
                };
                let kind = match tile.shape() {
                    Shape::Open => Kind::Open,
                    Shape::Wall => Kind::Wall,
                    Shape::Floor => Kind::Floor,
                    Shape::Stair => Kind::Stair,
                    Shape::Ramp => Kind::Ramp,
                    Shape::Liquid => Kind::Liquid,
                };
                cells[column] = Cell {
                    kind,
                    material: if kind == Kind::Open {
                        0
                    } else {
                        tile.material()
                    },
                    blocked: tile.blocked(),
                    lift: tile.lift(),
                    sky: z >= self.roof[column],
                    things: decor
                        .get(column)
                        .map_or_else(Decor::default, |&d| things(d)),
                };
            }
        }
        let mut dirty = Vec::new();
        for (column, &cell) in cells.iter().enumerate() {
            let (x, y) = (column as i32 % sx, column as i32 / sx);
            let old = self.cell(Pos::new(x, y, z));
            if cell == old {
                continue;
            }
            let (mut a, mut b) = (cell, old);
            (a.things.blood, b.things.blood) = (None, None);
            if a == b {
                // Blood lights and shades nothing around it.
                let own = (x / CHUNK, y / CHUNK, z / CHUNK);
                if !dirty.contains(&own) {
                    dirty.push(own);
                }
                continue;
            }
            let span =
                |v: i32, max: i32| (v - REACH).max(0) / CHUNK..=(v + REACH).min(max - 1) / CHUNK;
            for cz in (z - 1).max(0) / CHUNK..=(z + 1).min(self.size.2 - 1) / CHUNK {
                for cy in span(y, sy) {
                    for cx in span(x, sx) {
                        if !dirty.contains(&(cx, cy, cz)) {
                            dirty.push((cx, cy, cz));
                        }
                    }
                }
            }
        }
        self.levels[z as usize] = Some(cells);
        dirty
    }

    /// Takes the names on the coffins of level `z` and returns the chunks to
    /// be drawn again.
    pub fn set_names(&mut self, z: i32, names: BTreeMap<Pos, String>) -> Vec<Chunk> {
        let old: BTreeMap<_, _> = self.names.extract_if(.., |p, _| p.z == z).collect();
        let differs = |p: &&Pos| old.get(p) != names.get(p);
        let mut dirty: Vec<Chunk> = (old.keys().chain(names.keys()))
            .filter(differs)
            .map(|p| (p.x / CHUNK, p.y / CHUNK, p.z / CHUNK))
            .collect();
        dirty.sort_unstable();
        dirty.dedup();
        self.names.extend(names);
        dirty
    }

    pub fn name(&self, p: Pos) -> Option<&str> {
        self.names.get(&p).map(String::as_str)
    }

    /// Outside the map is unseen.
    pub fn cell(&self, p: Pos) -> Cell {
        let (sx, sy, sz) = self.size;
        if !(0..sx).contains(&p.x) || !(0..sy).contains(&p.y) || !(0..sz).contains(&p.z) {
            return Cell::default();
        }
        self.levels[p.z as usize]
            .as_ref()
            .map_or_else(Cell::default, |l| l[(p.y * sx + p.x) as usize])
    }

    /// Chunks with a plant in them.
    pub fn planted(&self) -> BTreeSet<Chunk> {
        let (sx, sy, _) = self.size;
        let mut chunks = BTreeSet::new();
        for (z, cells) in (0..).zip(&self.levels) {
            for (row, y) in cells.iter().flat_map(|l| l.chunks(sx as usize)).zip(0..sy) {
                for (cell, x) in row.iter().zip(0..) {
                    if cell.things.plant.is_some() {
                        chunks.insert((x / CHUNK, y / CHUNK, z / CHUNK));
                    }
                }
            }
        }
        chunks
    }

    pub fn walkable(&self, p: Pos) -> bool {
        self.cell(p).walkable()
    }

    /// The side of a ramp that climbs: a cardinal step with somewhere to
    /// stand one level up.
    pub fn slope(&self, p: Pos) -> Option<(i32, i32)> {
        if self.cell(p).kind != Kind::Ramp || self.cell(p.up()).kind != Kind::Open {
            return None;
        }
        let sides = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        let up = |&(dx, dy): &(i32, i32)| self.walkable(p.offset(dx, dy, 1));
        sides
            .iter()
            .copied()
            .filter(up)
            .max_by_key(|&(dx, dy)| self.cell(p.offset(dx, dy, 0)).solid())
    }
}
