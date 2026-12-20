//! Drinking from open water and wells. A citizen drinks standing on a
//! tile beside a river or lake, or on or beside a well, and the thirst is
//! met in full with no goods used.
//!
//! The regions that hold such a tile are worked out once and kept until
//! the map's reach or the furniture changes, so finding water costs a
//! citizen the same one search as finding a pile of drink.

use std::collections::BTreeMap;

use super::{Furniture, World};
use crate::{Map, Pos, Shape, material};

/// Horizontal tiles a well may stand from open water. The water below it
/// is taken to run that far under the ground.
pub const WELL_REACH: i32 = 8;
/// Levels a well may stand above the water it draws on.
pub const WELL_DEPTH: i32 = 6;

/// What is known about water, all of it follows from the map and furniture.
#[derive(Default)]
pub(super) struct Water {
    /// Every open water tile, found on first use. Water never moves.
    tiles: Option<Vec<Pos>>,
    /// Rooms and reach versions the regions below were made at.
    key: Option<(u64, u64)>,
    /// Regions with a place to drink, by region label.
    pub(super) regions: Vec<bool>,
    pub(super) wells: bool,
}

/// Open water, or ice over it, which a citizen breaks to drink.
fn is_water(map: &Map, p: Pos) -> bool {
    map.get(p).is_some_and(|t| {
        (t.material() == material::WATER && t.shape() == Shape::Liquid)
            || (t.material() == material::ICE && t.shape() == Shape::Floor)
    })
}

/// Whether open water lies beside `p`: a cardinal neighbour at the same
/// level, or one level down where the bank is a step higher.
fn beside_water(map: &Map, p: Pos) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .any(|&(dx, dy)| is_water(map, p.offset(dx, dy, 0)) || is_water(map, p.offset(dx, dy, -1)))
}

/// A well, or a cistern with water in it.
fn is_well(furniture: &BTreeMap<Pos, Furniture>, cisterns: &BTreeMap<Pos, u16>, p: Pos) -> bool {
    match furniture.get(&p) {
        Some(Furniture::Well) => true,
        Some(Furniture::Cistern) => cisterns.get(&p).is_some_and(|&n| n > 0),
        _ => false,
    }
}

/// Whether a citizen standing at `p` can drink there. `wells` says
/// whether to look at furniture at all.
pub(super) fn can_drink_at(
    map: &Map,
    furniture: &BTreeMap<Pos, Furniture>,
    cisterns: &BTreeMap<Pos, u16>,
    wells: bool,
    p: Pos,
) -> bool {
    beside_water(map, p)
        || (wells
            && [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dy)| is_well(furniture, cisterns, p.offset(dx, dy, 0))))
}

impl Water {
    /// Every tile of open water or ice, found on first use.
    pub(super) fn tiles(&mut self, map: &Map) -> &[Pos] {
        self.tiles.get_or_insert_with(|| {
            (0..map.volume())
                .map(|i| map.pos_of(i))
                .filter(|&p| is_water(map, p))
                .collect()
        })
    }

    /// Takes `p` off the list of open water, a floor is built there.
    pub(super) fn forget(&mut self, p: Pos) {
        if let Some(tiles) = &mut self.tiles {
            tiles.retain(|&q| q != p);
        }
    }
}

impl World {
    /// Whether the tile at `p` may take a well: plain floor with open
    /// water within [`WELL_REACH`] tiles across and [`WELL_DEPTH`] levels
    /// down.
    pub(super) fn well_fits(&self, p: Pos) -> bool {
        (-WELL_REACH..=WELL_REACH).any(|dy| {
            (-WELL_REACH..=WELL_REACH)
                .any(|dx| (0..=WELL_DEPTH).any(|dz| is_water(&self.map, p.offset(dx, dy, -dz))))
        })
    }

    /// Brings the table of regions with water up to date.
    pub(super) fn refresh_water(&mut self) {
        let key = (self.rooms_version, self.reach_version);
        if self.water.key == Some(key) {
            return;
        }
        let map = &self.map;
        let tiles = self.water.tiles.get_or_insert_with(|| {
            (0..map.volume())
                .map(|i| map.pos_of(i))
                .filter(|&p| is_water(map, p))
                .collect()
        });
        let mut regions = vec![false; self.reach.labels()];
        let mut mark = |p: Pos| {
            if let Some(r) = self.reach.region(map, p) {
                regions[r as usize] = true;
            }
        };
        for &w in tiles.iter() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                mark(w.offset(dx, dy, 0));
                mark(w.offset(dx, dy, 1));
            }
        }
        let mut wells = false;
        for (&p, _) in self
            .furniture
            .iter()
            .filter(|&(&p, _)| is_well(&self.furniture, &self.fluid.cisterns, p))
        {
            wells = true;
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                mark(p.offset(dx, dy, 0));
            }
        }
        self.water.regions = regions;
        self.water.wells = wells;
        self.water.key = Some(key);
    }

    /// Whether a citizen standing at `p` drinks there from open water or
    /// a well.
    pub(super) fn drinks_at(&self, p: Pos) -> bool {
        can_drink_at(
            &self.map,
            &self.furniture,
            &self.fluid.cisterns,
            self.water.wells,
            p,
        )
    }

    /// The cistern a drink at `p` empties a unit from: none when open
    /// water or a well serves the drinker.
    pub(super) fn drink_cistern(&self, p: Pos) -> Option<Pos> {
        if beside_water(&self.map, p) {
            return None;
        }
        let near: Vec<Pos> = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .map(|&(dx, dy)| p.offset(dx, dy, 0))
            .collect();
        if near
            .iter()
            .any(|q| self.furniture.get(q) == Some(&Furniture::Well))
        {
            return None;
        }
        near.into_iter()
            .find(|&q| is_well(&self.furniture, &self.fluid.cisterns, q))
    }

    /// Whether any citizen can walk to open water or a well.
    pub fn water_in_reach(&self) -> bool {
        self.citizens.iter().any(|(_, c)| {
            self.reach
                .region(&self.map, c.pos)
                .is_some_and(|r| self.water.regions.get(r as usize) == Some(&true))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tile;

    #[test]
    fn only_liquid_water_and_ice_floor_count_as_water() {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        let cases = [
            (material::WATER, Shape::Liquid, true),
            (material::WATER, Shape::Floor, false),
            (material::ICE, Shape::Floor, true),
            (material::ICE, Shape::Liquid, false),
            (material::STONE, Shape::Liquid, false),
            (material::STONE, Shape::Floor, false),
        ];
        for (i, &(m, s, _)) in cases.iter().enumerate() {
            map.set(Pos::new(i as i32, 0, 0), Tile::new(m, s));
        }
        for (i, &(_, _, want)) in cases.iter().enumerate() {
            assert_eq!(is_water(&map, Pos::new(i as i32, 0, 0)), want, "case {i}");
        }
        let mut water = Water::default();
        let found = water.tiles(&map).to_vec();
        assert_eq!(found, vec![Pos::new(0, 0, 0), Pos::new(2, 0, 0)]);
    }
}
