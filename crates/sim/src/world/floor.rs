//! Built floors and roofs. A floor goes on an open tile that chains back
//! to ground or a wall: one over open air or water, or a roof over a
//! room, which is the same piece. A floor is held up by a wall, stair or
//! ramp directly under it on dry land, or by touching a floor or solid
//! tile on one of its four sides, so a span grows out from the shore or a
//! wall with no limit on its length. Bridge tiles and anything under water
//! never hold a floor. What stood in the open air under it is roofed from
//! then on.

use std::collections::BTreeSet;

use super::{BUILD_MATERIALS, Mech, Site, TREE_HEIGHT, World};
use crate::{MaterialId, Piece, Pos, Shape, Tile, material};

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// What a finished floor site is made of: the block or the wood
/// brought.
pub(super) fn floor_material(site: &Site) -> MaterialId {
    BUILD_MATERIALS
        .into_iter()
        .zip(site.delivered)
        .zip(site.lead)
        .find(|&((_, n), _)| n > 0)
        .map_or(
            material::BLOCK,
            |((m, _), lead)| if lead != 0 { lead } else { m },
        )
}

impl World {
    /// Whether the tile `q` can hold a floor beside or over it: solid
    /// ground, a built floor, stair or ramp that is not a bridge and has no
    /// standing water on top.
    fn holds_floor(&self, q: Pos, shapes: &[Shape]) -> bool {
        self.map.get(q).is_some_and(|t| shapes.contains(&t.shape()))
            && !matches!(self.mechs.get(&q), Some(Mech::Bridge(_)))
            && self
                .map
                .get(q.up())
                .is_none_or(|t| t.shape() != Shape::Liquid)
    }

    /// Whether `p` holds up by itself: a wall, stair or ramp under it on
    /// dry land, or ground, a wall or a floor built beside it on its level.
    /// Built floors stay up, so they anchor.
    pub(super) fn floor_anchored(&self, p: Pos) -> bool {
        self.holds_floor(p.down(), &[Shape::Wall, Shape::Stair, Shape::Ramp])
            || SIDES.iter().any(|&(dx, dy)| {
                self.holds_floor(
                    p.offset(dx, dy, 0),
                    &[Shape::Wall, Shape::Floor, Shape::Stair, Shape::Ramp],
                )
            })
    }

    fn floor_site_beside(&self, p: Pos) -> bool {
        SIDES.iter().any(|&(dx, dy)| {
            self.sites
                .get(&p.offset(dx, dy, 0))
                .is_some_and(|s| s.piece == Piece::Floor)
        })
    }

    /// Whether a floor at `p` is held up: anchored, or beside a floor
    /// site, which is itself held or is dropped at the next sweep.
    pub(super) fn floor_held(&self, p: Pos) -> bool {
        self.floor_anchored(p) || self.floor_site_beside(p)
    }

    /// Plans floors on the spots that can take one. A span grows out from
    /// what holds it up: a spot beside a new site is tried again.
    pub(super) fn plan_floors(
        &mut self,
        spots: impl IntoIterator<Item = Pos>,
        material: Option<MaterialId>,
    ) {
        let wanted: BTreeSet<Pos> = spots.into_iter().collect();
        let mut todo: Vec<Pos> = wanted.iter().copied().collect();
        // Floors over open air that wait for a tree, and those they would
        // hold: kept as roofs until something holds them.
        let mut waiting = BTreeSet::new();
        while let Some(p) = todo.pop() {
            if self.sites.contains_key(&p) || waiting.contains(&p) {
                continue;
            }
            let taken = if self.floor_waits_as_roof(p, &waiting) {
                self.plan_waiting_roof(p, material);
                waiting.insert(p);
                true
            } else {
                self.order_site(p, &[Piece::Floor], material)
            };
            if taken {
                todo.extend(
                    SIDES
                        .iter()
                        .map(|&(dx, dy)| p.offset(dx, dy, 0))
                        .filter(|q| wanted.contains(q) && !self.sites.contains_key(q)),
                );
            }
        }
    }

    /// Whether the floor ordered at `p` in open air is through a tree, or
    /// only held by such a floor in `waiting`.
    fn floor_waits_as_roof(&self, p: Pos, waiting: &BTreeSet<Pos>) -> bool {
        if self.map.get(p).is_none_or(|t| t.shape() != Shape::Open) {
            return false;
        }
        let through = self.tree_base_at(p).is_some();
        let held = self.floor_held(p);
        let linked = SIDES
            .iter()
            .any(|&(dx, dy)| waiting.contains(&p.offset(dx, dy, 0)));
        (if through {
            held || linked
        } else {
            !held && linked
        }) && self.floor_but_for_hold(p)
    }

    fn plan_waiting_roof(&mut self, p: Pos, material: Option<MaterialId>) {
        if let Some(m) = material {
            self.wished.insert(p, m);
        }
        self.planned_roofs.insert(p);
        self.rooms_version += 1;
        if let Some(base) = self.tree_base_at(p) {
            self.order_mark(base);
        }
    }

    /// Drops the floor sites that no chain of sites links to an anchor,
    /// with what was delivered. One pass over the floor sites, not the map.
    pub(super) fn drop_unheld_floor_sites(&mut self) {
        let floors: Vec<Pos> = self
            .sites
            .iter()
            .filter(|(p, s)| s.piece == Piece::Floor && !self.replacing.contains(p))
            .map(|(&p, _)| p)
            .collect();
        let mut held: BTreeSet<Pos> = floors
            .iter()
            .copied()
            .filter(|&p| self.floor_anchored(p))
            .collect();
        let mut todo: Vec<Pos> = held.iter().copied().collect();
        while let Some(p) = todo.pop() {
            for (dx, dy) in SIDES {
                let q = p.offset(dx, dy, 0);
                if self.sites.get(&q).is_some_and(|s| s.piece == Piece::Floor) && held.insert(q) {
                    todo.push(q);
                }
            }
        }
        let mut dropped = false;
        for p in floors {
            if !held.contains(&p) {
                self.drop_site(p);
                dropped = true;
                // What waited to stand on it goes with it.
                if !self.job_at.contains_key(&p) && self.planned_sites.remove(&p).is_some() {
                    self.wished.remove(&p);
                }
            }
        }
        if dropped {
            self.settle_roofs();
            self.release_tree_marks();
        }
    }

    /// Turns the open or watery tile at `p` into a floor of `m`. What
    /// stood under it in the open air is roofed now.
    pub(super) fn lay_floor(&mut self, p: Pos, m: MaterialId) {
        self.water.forget(p);
        if self.plants.contains_key(&p) {
            self.drop_plant(p);
            self.plants_version += 1;
        }
        self.map
            .set(p, Tile::new(m, Shape::Floor).with_revealed(true));
        self.drain_tile(p);
        self.map.reveal_from([p]);
        self.roof_over(p);
        self.reach.rebuild(&self.map);
        self.reach_version += 1;
    }

    /// Clears what cannot stand under a roof from the open-air column
    /// below the new floor at `p`: its tree. A crop the sky grew stays and
    /// waits.
    fn roof_over(&mut self, p: Pos) {
        let Some(ground) = (0..p.z)
            .rev()
            .map(|z| Pos::new(p.x, p.y, z))
            .find(|&q| self.map.get(q).is_some_and(|t| t.shape() != Shape::Open))
        else {
            return;
        };
        // A roof on a level the tree rises through takes it down; above
        // its crown, or over a sapling, it only caps its height.
        let reach = self
            .trees
            .get(&ground)
            .map(|t| if t.grown() { i32::from(TREE_HEIGHT) } else { 1 });
        if reach.is_some_and(|r| p.z - ground.z < r) {
            self.drop_tree(ground);
        }
        if self
            .farms
            .get(&ground)
            .is_some_and(|plot| plot.crop.is_some())
        {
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

    fn sunroot_plot() -> (World, Pos) {
        let mut w = yard();
        let p = Pos::new(3, 3, GROUND);
        w.submit(Command::SetFarm {
            area: Area::single(p),
            on: true,
        });
        w.apply_pending();
        let crop = Crop {
            kind: CropKind::Sunroot,
            growth: 5,
        };
        w.farms.get_mut(&p).expect("plot").crop = Some(crop);
        (w, p)
    }

    #[test]
    fn a_roof_over_a_sky_crop_keeps_it_and_stalls_it() {
        let (mut w, p) = sunroot_plot();
        w.grow_crops();
        assert_eq!(w.farms[&p].crop.map(|c| c.growth), Some(6));
        assert!(!w.crop_stalled(p));
        w.lay_floor(p.up(), material::BLOCK);
        assert!(w.farms.contains_key(&p));
        assert!(w.crop_stalled(p));
        for _ in 0..5 {
            w.grow_crops();
        }
        assert_eq!(
            w.farms[&p].crop,
            Some(Crop {
                kind: CropKind::Sunroot,
                growth: 6
            })
        );
    }

    #[test]
    fn a_stalled_crop_grows_again_when_the_roof_is_gone() {
        let (mut w, p) = sunroot_plot();
        w.lay_floor(p.up(), material::BLOCK);
        w.map.set(p.up(), Tile::new(material::AIR, Shape::Open));
        assert!(!w.crop_stalled(p));
        w.grow_crops();
        assert_eq!(w.farms[&p].crop.map(|c| c.growth), Some(6));
    }

    #[test]
    fn a_covered_crop_grows_and_the_same_crop_in_the_open_does_not() {
        let (mut w, p) = sunroot_plot();
        w.lay_floor(p.up(), material::BLOCK);
        w.farms.get_mut(&p).expect("plot").crop = Some(Crop {
            kind: CropKind::Dimcap,
            growth: 5,
        });
        assert!(!w.crop_stalled(p));
        w.grow_crops();
        assert_eq!(w.farms[&p].crop.map(|c| c.growth), Some(6));
        w.map.set(p.up(), Tile::new(material::AIR, Shape::Open));
        assert!(w.crop_stalled(p));
        w.grow_crops();
        assert_eq!(w.farms[&p].crop.map(|c| c.growth), Some(6));
    }

    #[test]
    fn a_stalled_ripe_crop_can_still_be_taken() {
        let (mut w, p) = sunroot_plot();
        w.farms.get_mut(&p).expect("plot").crop = Some(Crop {
            kind: CropKind::Sunroot,
            growth: CropKind::Sunroot.ripe_at(),
        });
        w.lay_floor(p.up(), material::BLOCK);
        assert!(w.farms[&p].crop.expect("kept").ripe());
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
        let site = Pos::new(8, 8, GROUND + 1);
        let mut w = walled(wall);
        w.submit(Command::PlanFloor {
            area: Area::single(site),
            material: None,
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
        let site = Pos::new(8, 8, GROUND + 1);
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
            material: None,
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

    #[test]
    fn a_roof_over_a_crop_bumps_the_farm_version_so_the_hover_redraws() {
        let (mut w, p) = sunroot_plot();
        let before = w.farms_version;
        w.lay_floor(p.up(), material::BLOCK);
        assert_ne!(w.farms_version, before);
    }

    #[test]
    fn a_floor_site_and_a_wall_site_hash_apart() {
        let wall = Pos::new(8, 8, GROUND);
        let site = Pos::new(8, 8, GROUND + 1);
        let hash = |floor: bool| {
            let mut w = walled(wall);
            if floor {
                w.submit(Command::PlanFloor {
                    area: Area::single(site),
                    material: None,
                });
            } else {
                w.submit(Command::PlanWall {
                    area: Area::single(Pos::new(9, 8, GROUND)),
                    material: None,
                });
                w.apply_pending();
                let s = w.sites.remove(&Pos::new(9, 8, GROUND)).expect("planned");
                w.sites.insert(site, s);
            }
            w.apply_pending();
            w.state_hash()
        };
        assert_ne!(hash(true), hash(false));
    }

    #[test]
    fn a_lever_cannot_be_planned_over_open_air() {
        let mut w = yard();
        let p = Pos::new(3, 3, GROUND + 1);
        w.map
            .set(p, Tile::new(material::AIR, Shape::Open).with_revealed(true));
        assert!(!w.site_ground(p, crate::Piece::Mechanism(crate::MechKind::Lever)));
        assert!(w.site_ground(p, crate::Piece::Floor));
    }

    #[test]
    fn the_step_goes_on_from_a_dig_to_a_supplied_floor_site_above() {
        let gap = Pos::new(5, 2, GROUND + 1);
        let dug = Pos::new(4, 2, GROUND + 1);
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..5 {
            for x in 0..8 {
                map.set(
                    Pos::new(x, y, GROUND),
                    Tile::new(material::STONE, Shape::Floor),
                );
            }
        }
        map.set(
            gap,
            Tile::new(material::AIR, Shape::Open).with_revealed(true),
        );
        map.reveal_from([Pos::new(0, 0, GROUND)]);
        let mut w = World::new(map);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, GROUND),
        });
        w.submit(Command::AddItem {
            at: Pos::new(6, 4, GROUND),
            kind: crate::ItemKind::Stool,
            material: material::WOOD,
        });
        for (x, m) in [(7, material::FOOD), (6, material::DRINK)] {
            w.submit(Command::AddGoods {
                at: Pos::new(x, 0, GROUND),
                material: m,
                amount: 100,
            });
        }
        w.submit(Command::PlanFloor {
            area: Area::single(gap),
            material: None,
        });
        w.apply_pending();
        let block = BUILD_MATERIALS
            .iter()
            .position(|&m| m == material::BLOCK)
            .expect("blocks build");
        w.sites.get_mut(&gap).expect("planned").delivered[block] = 1;
        w.submit(Command::Designate {
            area: Area::single(dug),
            order: crate::DigOrder::new(crate::DigKind::Floor),
        });
        let mut dropped_between = false;
        for _ in 0..2500 {
            w.step();
            w.check_invariants().unwrap();
            let c = w.citizens.iter().next().expect("one").1;
            let dug_now = w.map.get(dug).unwrap().shape() == Shape::Floor;
            dropped_between |= dug_now && !w.sites.is_empty() && c.climb.is_none();
        }
        assert!(!dropped_between, "the step goes straight on to the floor");
        assert_eq!(w.map.get(dug).unwrap().shape(), Shape::Floor);
        assert_eq!(w.map.get(gap).unwrap().shape(), Shape::Floor);
    }

    fn dry(w: &mut World, wall: Pos) {
        w.map.set(
            wall,
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, GROUND),
        });
    }

    #[test]
    fn a_span_site_that_loses_its_chain_is_dropped_with_all_its_links() {
        let wall = Pos::new(8, 8, GROUND);
        let mut w = walled(wall);
        w.submit(Command::PlanFloor {
            area: Area::new(Pos::new(8, 8, GROUND + 1), Pos::new(13, 8, GROUND + 1)),
            material: None,
        });
        w.apply_pending();
        assert_eq!(w.sites.len(), 6);
        dry(&mut w, wall);
        for _ in 0..40 {
            w.step();
        }
        assert!(w.sites.is_empty());
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_site_chain_stays_while_any_link_still_has_an_anchor() {
        let wall = Pos::new(8, 8, GROUND);
        let mut w = walled(wall);
        w.map.set(
            Pos::new(13, 8, GROUND),
            Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
        );
        w.submit(Command::PlanFloor {
            area: Area::new(Pos::new(8, 8, GROUND + 1), Pos::new(13, 8, GROUND + 1)),
            material: None,
        });
        w.apply_pending();
        assert_eq!(w.sites.len(), 6);
        dry(&mut w, wall);
        for _ in 0..40 {
            w.step();
        }
        let xs: Vec<i32> = w.sites.keys().map(|p| p.x).collect();
        assert_eq!(xs, (8..=13).collect::<Vec<_>>());
    }

    #[test]
    fn built_floors_stay_when_their_wall_goes() {
        let wall = Pos::new(8, 8, GROUND);
        let mut w = walled(wall);
        let p = Pos::new(10, 8, GROUND + 1);
        w.lay_floor(p, material::BLOCK);
        dry(&mut w, wall);
        for _ in 0..40 {
            w.step();
        }
        assert_eq!(w.map.get(p).unwrap().shape(), Shape::Floor);
    }

    #[test]
    fn a_site_over_water_is_taken_beside_a_bank_and_the_floor_hides_the_water() {
        let mut w = yard();
        let pond = [Pos::new(6, 3, GROUND), Pos::new(7, 3, GROUND)];
        for p in pond {
            w.map.set(
                p,
                Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
            );
        }
        w.submit(Command::PlanFloor {
            area: Area::new(pond[0], pond[1]),
            material: None,
        });
        w.apply_pending();
        assert_eq!(w.sites.len(), 2);
        let bank = Pos::new(5, 3, GROUND);
        w.refresh_water();
        assert!(w.drinks_at(bank));
        w.lay_floor(pond[0], material::BLOCK);
        assert!(w.drinks_at(pond[0]), "the rest of the pond is beside it");
        w.refresh_water();
        let region = w.reach.region(&w.map, bank).expect("land");
        assert!(w.water.regions[region as usize]);
        w.lay_floor(pond[1], material::BLOCK);
        w.refresh_water();
        assert!(!w.drinks_at(pond[0]));
        assert!(!w.drinks_at(bank));
        assert!(!w.water.regions[region as usize]);
    }

    #[test]
    fn water_poured_on_a_floored_tile_flows_like_on_any_floor() {
        let mut w = yard();
        let p = Pos::new(6, 3, GROUND);
        w.map.set(
            p,
            Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
        );
        w.lay_floor(p, material::BLOCK);
        w.submit(Command::PourWater {
            area: Area::single(p),
            on: true,
        });
        for _ in 0..60 {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
        }
        assert!(w.water_depth(p) > 0 || w.flowing_water().len() > 1);
    }

    fn lake() -> World {
        let mut w = yard();
        for y in 0..16 {
            for x in 3..=12 {
                w.map.set(
                    Pos::new(x, y, GROUND),
                    Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
                );
            }
        }
        w
    }

    fn plan_one(w: &mut World, p: Pos) -> bool {
        w.submit(Command::PlanFloor {
            area: Area::single(p),
            material: None,
        });
        w.apply_pending();
        w.sites.contains_key(&p)
    }

    fn bridge_at(w: &mut World, p: Pos, raised: bool) {
        w.submit(Command::PlaceMechanism {
            area: Area::single(p),
            kind: crate::MechKind::Bridge,
        });
        w.apply_pending();
        if raised {
            let Some(Mech::Bridge(b)) = w.mechs.get_mut(&p) else {
                panic!("a bridge");
            };
            b.raised = true;
            b.want_raised = true;
            w.map.set(
                p,
                Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
            );
            w.reach.rebuild(&w.map);
        }
    }

    #[test]
    fn a_lowered_bridge_deck_does_not_hold_a_floor_beside_it() {
        let mut w = lake();
        bridge_at(&mut w, Pos::new(2, 8, GROUND), false);
        assert_eq!(
            w.map.get(Pos::new(2, 8, GROUND)).map(|t| t.shape()),
            Some(Shape::Floor)
        );
        assert!(!plan_one(&mut w, Pos::new(3, 8, GROUND)));
        assert!(plan_one(&mut w, Pos::new(3, 7, GROUND)), "the shore does");
    }

    #[test]
    fn a_raised_bridge_does_not_hold_a_floor_beside_or_over_it() {
        let mut w = lake();
        let deck = Pos::new(2, 8, GROUND);
        bridge_at(&mut w, deck, true);
        assert_eq!(w.map.get(deck).map(|t| t.shape()), Some(Shape::Wall));
        assert!(!plan_one(&mut w, Pos::new(3, 8, GROUND)));
        assert!(!plan_one(&mut w, deck.up()));
        let mut plain = lake();
        plain.map.set(
            deck,
            Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
        );
        assert!(plan_one(&mut plain, deck.up()), "a plain wall does");
    }

    #[test]
    fn a_bridge_over_a_built_floor_that_retracts_leaves_the_floors_standing() {
        let mut w = lake();
        let deck = Pos::new(2, 8, GROUND);
        for x in 3..=5 {
            w.lay_floor(Pos::new(x, 8, GROUND), material::BLOCK);
        }
        w.lay_floor(deck, material::BLOCK);
        bridge_at(&mut w, deck, true);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, GROUND),
        });
        for _ in 0..60 {
            w.step();
        }
        for x in 3..=5 {
            assert_eq!(
                w.map.get(Pos::new(x, 8, GROUND)).map(|t| t.shape()),
                Some(Shape::Floor)
            );
        }
        assert!(plan_one(&mut w, Pos::new(6, 8, GROUND)));
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn what_waited_on_a_floor_that_falls_is_forgotten() {
        let mut w = yard();
        let p = Pos::new(10, 10, GROUND + 3);
        w.sites.insert(
            p,
            Site {
                piece: Piece::Floor,
                delivered: Default::default(),
                builder: None,
                progress: 0,
                item: None,
                material: None,
                lead: Default::default(),
            },
        );
        w.planned_sites.insert(p, vec![Piece::Wall]);
        w.drop_unheld_floor_sites();
        assert!(!w.sites.contains_key(&p));
        assert!(!w.planned_sites.contains_key(&p));
    }
}
