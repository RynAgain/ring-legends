//! Which land the ground under the open sky belongs to, read from the world
//! map a fort was founded with, so the forts of old saves have theirs too.
//! It is for drawing alone: to the sim it is all soil.

use crate::render::noise;
use sim::{Biome, Map, Pos, Shape, WorldMap};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Land {
    #[default]
    Meadow,
    Forest,
    Wetland,
    Steppe,
    Desert,
    Tundra,
    Hills,
    Mountains,
}

impl Land {
    #[cfg(test)]
    pub const ALL: [Land; 8] = [
        Land::Meadow,
        Land::Forest,
        Land::Wetland,
        Land::Steppe,
        Land::Desert,
        Land::Tundra,
        Land::Hills,
        Land::Mountains,
    ];

    /// `None` for water, which is no ground.
    pub fn of(biome: Biome) -> Option<Land> {
        Some(match biome {
            Biome::Ocean | Biome::Lake => return None,
            Biome::Meadow => Land::Meadow,
            Biome::Forest => Land::Forest,
            Biome::Wetland => Land::Wetland,
            Biome::Steppe => Land::Steppe,
            Biome::Desert => Land::Desert,
            Biome::Tundra => Land::Tundra,
            Biome::Hills => Land::Hills,
            Biome::Mountains => Land::Mountains,
        })
    }
}

/// What the ground is like in one place: its land, and which of the land's
/// patches, where 0 is the common ground and 1 and 2 lie about in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Turf {
    pub land: Land,
    pub patch: u8,
}

/// The turf at the corners of a tile: north-west, north-east, south-west and
/// south-east. Tiles share corners, so what one begins the next goes on with.
pub type Corners = [Turf; 4];

/// How far another land reaches over the edge of a colony, in tiles, and
/// the most of the colony's side that it takes.
const FRINGE: f32 = 16.0;
const MOST: f32 = 0.2;

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    size: (i32, i32),
    site: (u32, u32),
    here: Land,
    /// North, east, south and west.
    beside: [Land; 4],
}

impl Key {
    fn of(world: &WorldMap, size: (i32, i32)) -> Key {
        let (x, y) = world.site;
        let land = |dx: i32, dy: i32| {
            let (x, y) = (x.checked_add_signed(dx)?, y.checked_add_signed(dy)?);
            (x < world.size && y < world.size)
                .then(|| world.biome(x, y))
                .flatten()
                .and_then(Land::of)
        };
        let here = land(0, 0).unwrap_or_default();
        Key {
            size,
            site: world.site,
            here,
            beside: SIDES.map(|(dx, dy)| land(dx, dy).unwrap_or(here)),
        }
    }
}

/// The turf of a whole colony.
#[derive(Debug)]
pub struct Lands {
    key: Key,
    /// One more each way than there are tiles.
    corners: Vec<Turf>,
}

impl Lands {
    /// Kept from one call to the next, as it never changes in a colony.
    pub fn of(world: &WorldMap, size: (i32, i32)) -> Arc<Lands> {
        static LAST: Mutex<Option<Arc<Lands>>> = Mutex::new(None);
        let key = Key::of(world, size);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        match &*last {
            Some(lands) if lands.key == key => lands.clone(),
            _ => last.insert(Arc::new(Lands::lay(key))).clone(),
        }
    }

    fn lay(key: Key) -> Lands {
        let (w, h) = (key.size.0 + 1, key.size.1 + 1);
        let seed = noise(key.site.0 as i32, key.site.1 as i32, 77) as i32;
        let all = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
        let corners: Vec<Turf> = all
            .clone()
            .map(|(x, y)| {
                let land = key.land(x, y, seed);
                let patch = patch(land, x, y, seed);
                Turf { land, patch }
            })
            .collect();
        // Two kinds of ground meet in a tile, never three: round the edge of
        // a land, and between two kinds of patch, lies common ground.
        let calm = all.map(|(x, y)| {
            let own = corners[(y * w + x) as usize];
            let alone = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)))
                .filter(|&(x, y)| (0..w).contains(&x) && (0..h).contains(&y))
                .map(|(x, y)| corners[(y * w + x) as usize])
                .all(|t| t.land == own.land && (t.patch == 0 || t.patch == own.patch));
            Turf {
                patch: if alone { own.patch } else { 0 },
                ..own
            }
        });
        Lands {
            key,
            corners: calm.collect(),
        }
    }

    pub fn at(&self, x: i32, y: i32) -> Corners {
        let w = self.key.size.0 + 1;
        [(0, 0), (1, 0), (0, 1), (1, 1)]
            .map(|(dx, dy)| self.corners[((y + dy) * w + x + dx) as usize])
    }

    /// The land a plant at `p` grows in, and whether that is a wetland with
    /// open water within two tiles, level with it or a step down.
    pub fn round(&self, map: &Map, p: Pos) -> (Land, bool) {
        let land = self.at(p.x, p.y)[0].land;
        let wet = land == Land::Wetland
            && (-2..=2)
                .flat_map(|dy| (-2..=2).map(move |dx| p.offset(dx, dy, 0)))
                .filter_map(|q| match map.get(q)? {
                    t if t.shape() == Shape::Open => map.get(q.down()),
                    t => Some(t),
                })
                .any(|t| t.revealed() && t.shape() == Shape::Liquid);
        (land, wet)
    }
}

impl Key {
    /// The save does not say where in its region a colony lies, only which
    /// regions are round it, so each of those comes in over its own side.
    fn land(&self, x: i32, y: i32, seed: i32) -> Land {
        let (w, h) = self.size;
        let reach = FRINGE.min(w.min(h) as f32 * MOST);
        let ragged = drift(x, y, seed ^ 1, 13) * 0.6 + drift(x, y, seed ^ 2, 3) * 0.4;
        let reach = reach * (0.1 + 1.8 * ragged);
        [y, w - x, h - y, x]
            .into_iter()
            .zip(self.beside)
            .filter(|&(far, land)| land != self.here && (far as f32) < reach)
            .min_by_key(|&(far, _)| far)
            .map_or(self.here, |(_, land)| land)
    }
}

fn patch(land: Land, x: i32, y: i32, seed: i32) -> u8 {
    let t = drift(x, y, seed ^ 3, 11) * 0.6 + drift(x, y, seed ^ 4, 5) * 0.4;
    // Snow lies in fewer places than another patch.
    let first = if land == Land::Tundra { 0.31 } else { 0.37 };
    match t {
        _ if t < first => 1,
        0.63.. => 2,
        _ => 0,
    }
}

/// Noise that varies smoothly over `cell` tiles, in 0..1.
fn drift(x: i32, y: i32, seed: i32, cell: i32) -> f32 {
    let (gx, gy) = (x.div_euclid(cell), y.div_euclid(cell));
    let smooth = |v: i32| {
        let t = v.rem_euclid(cell) as f32 / cell as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let corner = |dx, dy| (noise(gx + dx, gy + dy, seed) >> 8 & 1023) as f32 / 1023.0;
    let (sx, sy) = (smooth(x), smooth(y));
    let row = |dy| corner(0, dy) * (1.0 - sx) + corner(1, dy) * sx;
    row(0) * (1.0 - sy) + row(1) * sy
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: i32 = 128;

    fn key(here: Land, beside: [Land; 4]) -> Key {
        Key {
            size: (SIZE, SIZE),
            site: (5, 9),
            here,
            beside,
        }
    }

    #[test]
    fn with_no_world_map_it_is_all_meadow() {
        let lands = Lands::of(&WorldMap::default(), (32, 32));
        assert_eq!(lands.corners.len(), 33 * 33);
        assert!(lands.corners.iter().all(|t| t.land == Land::Meadow));
    }

    #[test]
    fn a_fort_from_a_save_has_the_land_of_its_region() {
        let atlas = sim::Atlas::generate(9, 65);
        let plan = crate::founding::Plan::standard(&atlas.people, 1);
        for here in [Biome::Forest, Biome::Desert, Biome::Tundra] {
            let (x, y) = (0..atlas.size)
                .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
                .find(|&(x, y)| atlas.can_settle(x, y) && atlas.get(x, y).biome == here)
                .expect("a place");
            let corner = atlas.start_corner(x, y, 4);
            let sim = crate::site_sim_at(&atlas, (x, y), corner, 4, &plan).expect("settled");
            let world = sim::World::load_bytes(&sim.world.save_bytes()).expect("as saved");
            let (w, h, _) = world.map().size();
            let middle = Lands::of(world.world_map(), (w, h)).at(w / 2, h / 2);
            assert!(middle.iter().all(|t| Some(t.land) == Land::of(here)));
        }
    }

    #[test]
    fn another_land_comes_in_over_its_side_with_a_ragged_edge() {
        let (here, there) = (Land::Forest, Land::Desert);
        let lands = Lands::lay(key(here, [here, there, here, here]));
        let row = |y: i32| -> Vec<Land> { (0..SIZE).map(|x| lands.at(x, y)[0].land).collect() };
        let mut depths = Vec::new();
        for y in 0..SIZE {
            let row = row(y);
            assert!(row[..SIZE as usize * 2 / 3].iter().all(|&l| l == here));
            depths.push(row.iter().filter(|&&l| l == there).count());
        }
        let (least, most) = (*depths.iter().min().unwrap(), *depths.iter().max().unwrap());
        assert!(most >= 12 && most - least >= 8, "{least} to {most}");
        // Nowhere does it run straight for long.
        let longest = depths.chunk_by(|a, b| a == b).map(<[_]>::len).max();
        assert!(longest < Some(9), "{longest:?}");
    }

    #[test]
    fn a_site_has_every_patch_and_no_tile_has_three_kinds() {
        let (a, b, c) = (Land::Hills, Land::Tundra, Land::Steppe);
        let lands = Lands::lay(key(a, [b, a, c, a]));
        let mut count = [0; 3];
        for (x, y) in (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y))) {
            let mut kinds = lands.at(x, y).to_vec();
            count[usize::from(kinds[0].patch)] += 1;
            kinds.sort();
            kinds.dedup();
            assert!(kinds.len() <= 2, "{kinds:?} at {x}, {y}");
        }
        let tiles = SIZE * SIZE;
        assert!(count.iter().all(|&n| n > tiles / 12), "{count:?}");
        assert!(count[0] > tiles / 3, "{count:?}");
    }

    /// First person paints a picture of each, and has room for 1,024 in all.
    #[test]
    fn a_site_among_four_other_lands_asks_for_few_pictures_of_ground() {
        let lands = Lands::lay(Key {
            size: (256, 256),
            ..key(
                Land::Hills,
                [Land::Tundra, Land::Forest, Land::Steppe, Land::Wetland],
            )
        });
        let mut pictures = std::collections::HashSet::new();
        for (x, y) in (0..256).flat_map(|y| (0..256).map(move |x| (x, y))) {
            let at = lands.at(x, y);
            let plain = at.iter().all(|t| *t == at[0]);
            let paintings = if plain { crate::fps::atlas::GROUNDS } else { 1 };
            pictures.extend((0..paintings).map(|i| (at, i)));
        }
        assert!(pictures.len() <= 320, "{}", pictures.len());
        // Where snow was taken, one for each depth that may be left.
        let kinds: std::collections::HashSet<_> = pictures.iter().map(|(at, _)| at[0]).collect();
        assert!(kinds.len() * 5 <= 75, "{}", kinds.len());
    }
}
