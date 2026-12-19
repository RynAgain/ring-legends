//! Built floors and roofs. A floor goes on an open tile a wall holds up:
//! one over open air, or a roof over a room, which is the same piece. What
//! stood in the open air under it is roofed from then on.

use super::{BUILD_MATERIALS, Site, World};
use crate::{MaterialId, Pos, Shape, Tile, material};

/// How far, in tiles, a wall holds up a floor beside it.
pub const FLOOR_SUPPORT: i32 = 3;

/// What a finished floor site is made of: the block or the wood
/// brought.
pub(super) fn floor_material(site: &Site) -> MaterialId {
    BUILD_MATERIALS
        .into_iter()
        .zip(site.delivered)
        .find(|&(_, n)| n > 0)
        .map_or(material::BLOCK, |(m, _)| m)
}

impl World {
    /// Whether a wall, or the top of one, stands within [`FLOOR_SUPPORT`]
    /// tiles of `p` on its level to hold a floor there up.
    pub(super) fn floor_supported(&self, p: Pos) -> bool {
        (-FLOOR_SUPPORT..=FLOOR_SUPPORT).any(|dy| {
            (-FLOOR_SUPPORT..=FLOOR_SUPPORT).any(|dx| {
                let q = p.offset(dx, dy, 0);
                let wall = |q: Pos| self.map.get(q).is_some_and(|t| t.shape() == Shape::Wall);
                wall(q) || wall(q.down())
            })
        })
    }

    /// Turns the open tile at `p` into a floor of `m`. What stood under
    /// it in the open air is roofed now.
    pub(super) fn lay_floor(&mut self, p: Pos, m: MaterialId) {
        self.map
            .set(p, Tile::new(m, Shape::Floor).with_revealed(true));
        self.drain_tile(p);
        self.map.reveal_from([p]);
        self.roof_over(p);
        self.reach.rebuild(&self.map);
        self.reach_version += 1;
    }

    /// Clears what cannot stand under a roof from the open-air column
    /// below the new floor at `p`: its tree, and a crop the sky grew.
    fn roof_over(&mut self, p: Pos) {
        let Some(ground) = (0..p.z)
            .rev()
            .map(|z| Pos::new(p.x, p.y, z))
            .find(|&q| self.map.get(q).is_some_and(|t| t.shape() != Shape::Open))
        else {
            return;
        };
        self.drop_tree(ground);
        let stale = self.farms.get(&ground).is_some_and(|plot| {
            plot.crop
                .is_some_and(|c| self.crop_for(ground).is_some_and(|k| k != c.kind))
        });
        if stale {
            self.farms.get_mut(&ground).expect("listed").crop = None;
            self.farms_version += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Command, Crop, CropKind, Map, PlantKind, Rng};

    const GROUND: i32 = 5;

    fn yard() -> World {
        World::new(Map::layered(1, 1, 1, GROUND, &mut Rng::new(3)))
    }

    fn walled(at: Pos) -> World {
        let mut w = yard();
        w.map.set(
            at,
            Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
        );
        w
    }

    #[test]
    fn a_roof_over_a_crop_the_sky_grew_clears_it() {
        let mut w = yard();
        let p = Pos::new(3, 3, GROUND);
        w.submit(Command::SetFarm {
            area: Area::single(p),
            on: true,
        });
        w.apply_pending();
        let crop = |kind| Crop { kind, growth: 5 };
        w.farms.get_mut(&p).expect("plot").crop = Some(crop(CropKind::Sunroot));
        w.lay_floor(p.up(), material::BLOCK);
        assert_eq!(w.farms[&p].crop, None);
        assert!(w.farms.contains_key(&p));
        w.farms.get_mut(&p).expect("plot").crop = Some(crop(CropKind::Dimcap));
        w.lay_floor(p.up().up(), material::BLOCK);
        assert_eq!(w.farms[&p].crop, Some(crop(CropKind::Dimcap)));
    }

    #[test]
    fn a_roof_clears_the_tree_standing_below_in_open_air() {
        let mut w = yard();
        let p = Pos::new(3, 3, GROUND);
        w.submit(Command::PlantTree { at: p, grown: true });
        w.apply_pending();
        assert!(w.trees.contains_key(&p));
        w.lay_floor(p.up().up(), material::WOOD);
        assert!(!w.trees.contains_key(&p));
    }

    #[test]
    fn wild_plants_under_a_new_roof_are_gone_by_the_next_day() {
        let mut w = yard();
        let p = Pos::new(3, 3, GROUND);
        w.plant_wild(p, PlantKind::Berrybush, true);
        assert!(w.plants.contains_key(&p));
        w.lay_floor(p.up(), material::BLOCK);
        w.grow_plants();
        assert!(!w.plants.contains_key(&p));
    }

    #[test]
    fn standing_water_in_the_tile_drains_when_the_floor_goes_down() {
        let mut w = yard();
        let p = Pos::new(3, 3, GROUND + 1);
        w.fluid.depth.insert(p, 3);
        w.lay_floor(p, material::BLOCK);
        assert!(!w.fluid.depth.contains_key(&p));
    }

    #[test]
    fn a_site_whose_wall_is_gone_is_dropped_with_its_blocks() {
        let wall = Pos::new(8, 8, GROUND);
        let site = Pos::new(9, 8, GROUND + 1);
        let mut w = walled(wall);
        w.submit(Command::PlanFloor {
            area: Area::single(site),
        });
        w.apply_pending();
        assert_eq!(w.sites.len(), 1);
        w.sites.get_mut(&site).expect("planned").delivered[2] = 1;
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, GROUND),
        });
        w.map.set(
            wall,
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
        w.reach.rebuild(&w.map);
        for _ in 0..30 {
            w.step();
        }
        assert!(w.sites.is_empty());
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_floor_does_not_go_down_when_its_wall_is_gone_at_the_last_tick() {
        let wall = Pos::new(8, 8, GROUND);
        let site = Pos::new(9, 8, GROUND + 1);
        let mut w = walled(wall);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, GROUND),
        });
        w.submit(Command::AddGoods {
            at: Pos::new(1, 0, GROUND),
            material: material::BLOCK,
            amount: 1,
        });
        w.submit(Command::AddItem {
            at: Pos::new(2, 0, GROUND),
            kind: crate::ItemKind::Stool,
            material: material::WOOD,
        });
        w.submit(Command::PlanFloor {
            area: Area::single(site),
        });
        w.apply_pending();
        let mut cut = false;
        for _ in 0..2000 {
            w.step();
            let nearly = w
                .sites
                .get(&site)
                .is_some_and(|s| s.supplied() && s.progress > 0);
            if nearly && !cut {
                cut = true;
                w.map.set(
                    wall,
                    Tile::new(material::STONE, Shape::Floor).with_revealed(true),
                );
            }
        }
        assert!(cut);
        assert_eq!(w.map.get(site).unwrap().shape(), Shape::Open);
        assert!(w.sites.is_empty());
    }
}
