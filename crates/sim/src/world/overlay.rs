//! What the map overlays read: one value, 0 to 255, for each tile of a
//! level. Beauty, danger and room value are worked out when asked; traffic
//! is a decayed count of steps, saved and hashed.

use super::smooth::CUT_POINTS;
use super::{Furniture, STATUE_REACH, World};
use crate::Pos;
use std::collections::BTreeMap;

/// Ticks between traffic decay passes.
pub const TRAFFIC_PERIOD: u64 = 200;
/// What one step adds to a tile's traffic.
const TRAFFIC_STEP: u8 = 16;

/// Counts a step onto `p`.
pub(super) fn note_step(traffic: &mut BTreeMap<Pos, u8>, p: Pos) {
    let seen = traffic.entry(p).or_insert(0);
    *seen = seen.saturating_add(TRAFFIC_STEP);
}
/// Tiles from a threat that still count as in danger.
pub const DANGER_REACH: i32 = 6;
/// Beauty one decoration adds to each tile beside it, and its own.
const DECOR_BEAUTY: u32 = 2;

impl World {
    /// Fades traffic: each tile loses an eighth and one more, and tiles
    /// that reach nothing are forgotten.
    pub(super) fn fade_traffic(&mut self) {
        self.traffic.retain(|_, v| {
            *v -= *v / 8 + 1;
            *v > 0
        });
    }

    pub(super) fn hash_traffic(&self, h: &mut super::Fnv) {
        for (&p, &v) in &self.traffic {
            h.pos(p);
            h.write(u64::from(v));
        }
    }

    /// Recent footsteps on each tile of level `z`, row by row.
    pub fn traffic_grid(&self, z: i32) -> Vec<u8> {
        let mut grid = self.blank_level();
        for (&p, &v) in self.traffic.iter().filter(|(p, _)| p.z == z) {
            self.raise(&mut grid, p, u32::from(v));
        }
        grid
    }

    /// How fine each tile of level `z` looks: smoothed and engraved stone
    /// and chairs, tables and bookcases, felt on the tile and its eight
    /// neighbours, and statues, felt as far as [`STATUE_REACH`].
    pub fn beauty_grid(&self, z: i32) -> Vec<u8> {
        let mut sums = vec![0u32; self.level_len()];
        let mut spread = |p: Pos, worth: u32| {
            for (dx, dy) in AROUND {
                self.add(&mut sums, p.offset(dx, dy, 0), worth);
            }
        };
        for p in self.smoothed.iter().filter(|p| p.z == z) {
            spread(*p, 1);
        }
        for (p, e) in self.engravings.iter().filter(|(p, _)| p.z == z) {
            spread(*p, CUT_POINTS + e.quality as u32);
        }
        for (p, f) in self.furniture.iter().filter(|(p, _)| p.z == z) {
            if matches!(f, Furniture::Chair | Furniture::Table | Furniture::Bookcase) {
                spread(*p, DECOR_BEAUTY);
            }
        }
        for (&p, _) in (self.furniture.iter()).filter(|(p, f)| p.z == z && **f == Furniture::Statue)
        {
            for near in around(p, STATUE_REACH) {
                self.add(&mut sums, near, self.statue_worth(p));
            }
        }
        sums.into_iter().map(|v| (v * 8).min(255) as u8).collect()
    }

    /// Points of the statues and engravings within [`STATUE_REACH`] of `p`.
    pub(super) fn beauty_near(&self, p: Pos) -> u32 {
        around(p, STATUE_REACH)
            .map(|near| {
                let cut = self.engravings.get(&near);
                let cut = cut.map_or(0, |e| CUT_POINTS + e.quality as u32);
                cut + self.statue_worth(near)
            })
            .sum()
    }

    /// Nearness to what can hurt on level `z`: raiders and sneaks in
    /// sight, monsters and fire. 255 on top of it, fading to nothing at
    /// `DANGER_REACH` tiles.
    pub fn danger_grid(&self, z: i32) -> Vec<u8> {
        let mut grid = self.blank_level();
        let mut sources: Vec<Pos> = self
            .raiders()
            .iter()
            .filter(|(_, r)| !self.raider_hidden(r.band))
            .map(|(_, r)| r.pos)
            .collect();
        sources.extend(self.monsters().iter().map(|m| m.pos));
        sources.extend(self.fires().keys().copied());
        for at in sources.into_iter().filter(|p| p.z == z) {
            for dy in -DANGER_REACH..=DANGER_REACH {
                for dx in -DANGER_REACH..=DANGER_REACH {
                    let near = DANGER_REACH + 1 - dx.abs().max(dy.abs());
                    let level = (near * 255 / (DANGER_REACH + 1)) as u32;
                    self.raise(&mut grid, at.offset(dx, dy, 0), level);
                }
            }
        }
        grid
    }

    /// The worth of the room each tile of level `z` lies in, from
    /// [`World::room_value`]; 0 outside any zone.
    pub fn room_value_grid(&self, z: i32) -> Vec<u8> {
        let mut grid = self.blank_level();
        for (_, zone) in self.zones().iter() {
            let value = self.room_value(zone).min(255);
            for p in zone.area.positions().filter(|p| p.z == z) {
                self.raise(&mut grid, p, value);
            }
        }
        grid
    }

    fn level_len(&self) -> usize {
        let (w, h, _) = self.map.size();
        (w * h) as usize
    }

    fn blank_level(&self) -> Vec<u8> {
        vec![0; self.level_len()]
    }

    fn slot(&self, p: Pos) -> Option<usize> {
        let (w, h, _) = self.map.size();
        (p.x >= 0 && p.y >= 0 && p.x < w && p.y < h).then(|| (p.y * w + p.x) as usize)
    }

    /// Raises the tile's value to at least `v`.
    fn raise(&self, grid: &mut [u8], p: Pos, v: u32) {
        if let Some(i) = self.slot(p) {
            grid[i] = grid[i].max(v.min(255) as u8);
        }
    }

    fn add(&self, sums: &mut [u32], p: Pos, v: u32) {
        if let Some(i) = self.slot(p) {
            sums[i] += v;
        }
    }
}

/// The tiles of the level no farther than `reach` from `p`, its own too.
pub(super) fn around(p: Pos, reach: i32) -> impl Iterator<Item = Pos> {
    (-reach..=reach).flat_map(move |dy| (-reach..=reach).map(move |dx| p.offset(dx, dy, 0)))
}

const AROUND: [(i32, i32); 9] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (0, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Gate, Mech};
    use crate::{Area, Command, Map, Rng, Shape, Tile, material};

    const Z: i32 = 10;

    fn walkers(seed: u64) -> World {
        let mut w = World::new(Map::layered(2, 2, 1, Z, &mut Rng::new(seed)));
        for i in 0..4 {
            let at = Pos::new(10 + i, 10, Z);
            w.submit(Command::SpawnCitizen { at });
            w.submit(Command::AddItem {
                at,
                kind: crate::ItemKind::Pick,
                material: crate::material::STONE,
            });
        }
        w.submit(Command::Designate {
            area: Area::new(Pos::new(20, 20, Z - 3), Pos::new(20, 20, Z)),
            order: crate::DigOrder::new(crate::DigKind::Stair),
        });
        w
    }

    #[test]
    fn steps_raise_a_tile_by_sixteen_and_stop_at_255() {
        let mut t = BTreeMap::new();
        let p = Pos::new(1, 1, Z);
        note_step(&mut t, p);
        assert_eq!(t[&p], TRAFFIC_STEP);
        for _ in 0..40 {
            note_step(&mut t, p);
        }
        assert_eq!(t[&p], 255);
    }

    #[test]
    fn traffic_fades_to_nothing_and_is_forgotten() {
        let mut w = walkers(1);
        w.traffic.insert(Pos::new(2, 2, Z), 255);
        w.traffic.insert(Pos::new(3, 3, Z), 1);
        w.fade_traffic();
        assert_eq!(
            w.traffic.get(&Pos::new(2, 2, Z)),
            Some(&(255 - 255 / 8 - 1))
        );
        assert!(
            !w.traffic.contains_key(&Pos::new(3, 3, Z)),
            "1 is gone at once"
        );
        for _ in 0..200 {
            w.fade_traffic();
        }
        assert!(w.traffic.is_empty());
    }

    #[test]
    fn walking_leaves_traffic_on_the_level_and_the_same_seed_the_same_hash() {
        let run = || {
            let mut w = walkers(2);
            for _ in 0..150 {
                w.step();
            }
            w
        };
        let (a, b) = (run(), run());
        assert!(a.traffic_grid(Z).iter().any(|&v| v > 0));
        assert!(a.traffic_grid(0).iter().all(|&v| v == 0));
        assert_eq!(a.state_hash(), b.state_hash());
    }

    #[test]
    fn traffic_is_in_the_hash_and_survives_a_save() {
        let mut w = walkers(3);
        for _ in 0..150 {
            w.step();
        }
        assert!(!w.traffic.is_empty());
        let before = w.state_hash();
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.traffic, w.traffic);
        assert_eq!(loaded.state_hash(), before);
        let mut altered = World::load_bytes(&w.save_bytes()).unwrap();
        altered.traffic.insert(Pos::new(0, 0, Z), 9);
        assert_ne!(altered.state_hash(), before);
        let mut louder = World::load_bytes(&w.save_bytes()).unwrap();
        let first = *louder.traffic.keys().next().unwrap();
        *louder.traffic.get_mut(&first).unwrap() += 1;
        assert_ne!(louder.state_hash(), before, "the count itself is hashed");
        assert_eq!(TRAFFIC_STEP, 16);
        let mut a = World::load_bytes(&w.save_bytes()).unwrap();
        for _ in 0..250 {
            a.step();
            w.step();
        }
        assert_eq!(
            a.state_hash(),
            w.state_hash(),
            "traffic fades alike after a load"
        );
    }

    #[test]
    fn beauty_rises_around_a_chair_only_on_its_level_and_edges_do_not_panic() {
        let mut w = walkers(4);
        let at = Pos::new(0, 0, Z);
        w.furniture.insert(at, Furniture::Chair);
        w.furniture.insert(Pos::new(5, 5, Z - 1), Furniture::Table);
        let grid = w.beauty_grid(Z);
        let side = w.map.size().0;
        assert!(grid[0] > 0 && grid[1] > 0 && grid[side as usize] > 0);
        assert_eq!(grid[(5 * side + 5) as usize], 0, "a table on another level");
        assert!(grid[(2 * side + 2) as usize] == 0, "only the neighbours");
        for _ in 0..200 {
            w.furniture.insert(at, Furniture::Bookcase);
        }
        assert_eq!(
            w.beauty_grid(Z).len(),
            (w.map.size().0 * w.map.size().1) as usize
        );
    }

    #[test]
    fn danger_is_full_on_a_fire_and_gone_beyond_its_reach() {
        let mut w = walkers(5);
        let side = w.map.size().0;
        let at = Pos::new(20, 20, Z);
        w.fires.left.insert(at, 5);
        let grid = w.danger_grid(Z);
        assert_eq!(grid[(20 * side + 20) as usize], 255);
        assert!(grid[(20 * side + 23) as usize] > 0);
        let far = grid[(20 * side + 20 + DANGER_REACH + 1) as usize];
        assert_eq!(far, 0);
        assert!(
            grid[(20 * side + 26) as usize] > 0,
            "six tiles out still counts"
        );
        assert_eq!(DANGER_REACH, 6);
        assert!(w.danger_grid(Z - 1).iter().all(|&v| v == 0));
    }

    #[test]
    fn room_value_paints_only_zone_tiles() {
        let mut w = walkers(6);
        let area = Area::new(Pos::new(4, 4, Z), Pos::new(6, 6, Z));
        w.submit(Command::SetZone {
            area,
            zone: Some(crate::ZoneKind::Bedroom),
        });
        w.apply_pending();
        w.furniture.insert(Pos::new(5, 5, Z), Furniture::Chair);
        w.furniture.insert(Pos::new(6, 5, Z), Furniture::Table);
        let grid = w.room_value_grid(Z);
        let side = w.map.size().0;
        assert_eq!(grid[0], 0, "outside any zone");
        assert_eq!(grid.len(), w.level_len());
        assert!(grid[(5 * side + 5) as usize] > 0, "inside the zone");
        assert!(w.room_value_grid(Z - 1).iter().all(|&v| v == 0));
    }

    #[test]
    fn built_floors_and_doors_are_worth_more_the_finer_they_are() {
        let mut w = walkers(6);
        let area = Area::new(Pos::new(4, 4, Z), Pos::new(6, 6, Z));
        w.submit(Command::SetZone {
            area,
            zone: Some(crate::ZoneKind::Bedroom),
        });
        w.apply_pending();
        let zone = w.zones().iter().next().expect("a zone").1.clone();
        let bare = w.room_value(&zone);
        let floor = |w: &mut World, m| {
            for p in area.positions() {
                w.map.set(p, Tile::new(m, Shape::Floor));
            }
        };
        floor(&mut w, material::SOIL);
        let soil = w.room_value(&zone);
        floor(&mut w, material::WOOD);
        let wood = w.room_value(&zone);
        floor(&mut w, material::MARBLE);
        let marble = w.room_value(&zone);
        floor(&mut w, material::GOLD);
        let gold = w.room_value(&zone);
        assert!(soil <= bare || soil == bare);
        assert!(wood > soil && marble > wood && gold > marble);
        assert_eq!(wood - soil, 9, "a point a tile of nine over bare soil");
        let door = Pos::new(3, 5, Z);
        w.mechs.insert(door, Mech::Door(Gate::default()));
        w.door_made.insert(door, material::WOOD);
        let wooden = w.room_value(&zone);
        w.door_made
            .insert(door, material::block_of(material::MARBLE));
        let granite = w.room_value(&zone);
        assert!(granite > wooden);
        assert_eq!(
            w.door_material(door),
            Some(material::block_of(material::MARBLE))
        );
    }
}
