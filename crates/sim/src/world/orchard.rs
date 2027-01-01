//! Felling fruit trees. They are wild plants, not [`Tree`](super::Tree)s:
//! the marked ones and who fells each are in `orchard`.

use super::{CitizenId, Event, World};
use crate::{Area, MaterialId, Pos, Shape};
use std::collections::BTreeSet;

/// Logs a fruit tree gives.
pub const FRUIT_TREE_WOOD: u16 = 4;

impl World {
    /// The fruit trees marked for felling, each with its feller.
    pub fn orchard(&self) -> &std::collections::BTreeMap<Pos, Option<CitizenId>> {
        &self.orchard
    }

    fn fruit_wood(&self, p: Pos) -> Option<MaterialId> {
        let plant = self.plants.get(&p).filter(|b| b.grown())?;
        plant.kind.wood()
    }

    /// The grown fruit tree that stands on `q`, or under the open tile `q`.
    pub(super) fn fruit_tree_at(&self, q: Pos) -> Option<Pos> {
        if self.fruit_wood(q).is_some() {
            return Some(q);
        }
        let under = q.offset(0, 0, -1);
        let open = self.map.get(q).is_some_and(|t| t.shape() == Shape::Open);
        (open && self.fruit_wood(under).is_some()).then_some(under)
    }

    /// The base of whatever an order must have felled to use `q`: a tree
    /// or a grown fruit tree.
    pub(super) fn standing_at(&self, q: Pos) -> Option<Pos> {
        self.tree_base_at(q).or_else(|| self.fruit_tree_at(q))
    }

    pub(super) fn mark_fruit_tree(&mut self, p: Pos, on: bool) {
        if on {
            if self.fruit_wood(p).is_some() && !self.orchard.contains_key(&p) {
                self.orchard.insert(p, None);
                self.plants_version += 1;
            }
        } else if let Some(feller) = self.orchard.remove(&p) {
            self.plants_version += 1;
            if let Some(cid) = feller {
                self.drop_fell(cid);
            }
        }
    }

    /// The fruit tree half of [`World::mark_trees`]: a click marks one,
    /// a dragged area leaves them alone; unmarking takes any.
    pub(super) fn mark_orchard(&mut self, area: Area, on: bool, awaited: &BTreeSet<Pos>) {
        if on {
            if area.positions().count() == 1
                && let Some(p) = self.fruit_tree_at(area.min())
            {
                self.order_marks.remove(&p);
                self.mark_fruit_tree(p, true);
            }
            return;
        }
        let hit: Vec<Pos> = self
            .orchard
            .keys()
            .copied()
            .filter(|&p| area.contains(p))
            .collect();
        for p in hit {
            if self.dig_waits_on_tree(p) || awaited.contains(&p) {
                self.order_marks.insert(p);
            } else {
                self.order_marks.remove(&p);
                self.mark_fruit_tree(p, false);
            }
        }
    }

    /// Brings down a marked fruit tree: its ripe fruit, then its wood.
    pub(super) fn fell_fruit_tree(&mut self, at: Pos) {
        let plant = self.plants[&at];
        let wood = plant.kind.wood().expect("only fruit trees are marked");
        if let Some(fruit) = plant.kind.windfall().filter(|_| plant.ripe) {
            self.drop_goods(at, fruit, super::plants::FRUIT_PER_TREE);
        }
        self.drop_plant(at);
        self.goods_version += 1;
        self.drop_goods(at, wood, FRUIT_TREE_WOOD);
        self.events.push(Event::TreeFelled {
            at,
            wood: FRUIT_TREE_WOOD,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::{APPLES, APPLEWOOD, PEARS, PEARWOOD};
    use crate::world::plants::{FRUIT_PER_TREE, Plant, PlantKind};
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{
        Command, DigKind, DigOrder, Furniture, ItemKind, Piece, Priority, Stamp, Tile, ZoneKind,
        material,
    };

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    /// A grown fruit tree on open soil at `p`.
    fn fruit_tree(w: &mut World, p: Pos, kind: PlantKind, ripe: bool) {
        let soil = Tile::new(material::SOIL, Shape::Floor).with_revealed(true);
        w.map.set(p, soil);
        w.map.set(p.up(), Tile::new(material::AIR, Shape::Open));
        let plant = Plant {
            kind,
            age: kind.grown_at(),
            rest: 1,
            ripe,
            picker: None,
        };
        w.plants.insert(p, plant);
    }

    fn mark(w: &mut World, area: Area, on: bool) {
        w.apply(Command::MarkTrees { area, on });
    }

    fn woodcutter(w: &mut World) -> CitizenId {
        let cid = citizen(w, 2, 2);
        w.equip(cid, ItemKind::Axe);
        cid
    }

    fn run(w: &mut World, ticks: u32, done: impl Fn(&World) -> bool) {
        for _ in 0..ticks {
            if done(w) {
                return;
            }
            w.step();
            assert_eq!(w.trees_consistent(), Ok(()));
        }
        panic!("never happened");
    }

    fn lying(w: &World, m: MaterialId) -> u16 {
        let piles = w.piles.values().filter(|p| p.material == m);
        piles.map(|p| p.amount).sum()
    }

    #[test]
    fn a_dragged_area_leaves_fruit_trees_and_a_click_marks_one() {
        let mut w = hall();
        let p = at(10, 8);
        fruit_tree(&mut w, p, PlantKind::Apple, false);
        mark(&mut w, Area::new(at(8, 6), at(12, 10)), true);
        assert!(w.orchard.is_empty());
        mark(&mut w, Area::single(p), true);
        assert_eq!(w.orchard.keys().collect::<Vec<_>>(), [&p]);
        mark(&mut w, Area::new(at(8, 6), at(12, 10)), false);
        assert!(w.orchard.is_empty());
        mark(&mut w, Area::single(p.up()), true);
        assert!(w.orchard.contains_key(&p), "a click on the crown");
    }

    #[test]
    fn a_young_fruit_tree_or_a_bush_cannot_be_marked() {
        let mut w = hall();
        fruit_tree(&mut w, at(10, 8), PlantKind::Berrybush, false);
        fruit_tree(&mut w, at(12, 8), PlantKind::Pear, false);
        w.plants.get_mut(&at(12, 8)).unwrap().age = 1;
        mark(&mut w, Area::single(at(10, 8)), true);
        mark(&mut w, Area::single(at(12, 8)), true);
        assert!(w.orchard.is_empty());
    }

    #[test]
    fn felling_drops_the_ripe_fruit_and_the_trees_own_wood() {
        for (kind, wood, fruit) in [
            (PlantKind::Apple, APPLEWOOD, APPLES),
            (PlantKind::Pear, PEARWOOD, PEARS),
        ] {
            for ripe in [true, false] {
                let mut w = hall();
                let p = at(10, 8);
                fruit_tree(&mut w, p, kind, ripe);
                woodcutter(&mut w);
                mark(&mut w, Area::single(p), true);
                run(&mut w, 2000, |w| !w.plants.contains_key(&p));
                assert_eq!(lying(&w, wood), FRUIT_TREE_WOOD);
                assert_eq!(lying(&w, fruit), if ripe { FRUIT_PER_TREE } else { 0 });
                assert!(w.orchard.is_empty());
                assert!(w.citizens.iter().all(|(_, c)| c.fell.is_none()));
            }
        }
    }

    #[test]
    fn a_marked_fruit_tree_and_its_feller_survive_a_save_and_unmarking_stops_them() {
        let mut w = hall();
        let p = at(10, 8);
        fruit_tree(&mut w, p, PlantKind::Apple, false);
        woodcutter(&mut w);
        mark(&mut w, Area::single(p), true);
        run(&mut w, 2000, |w| w.orchard[&p].is_some());
        let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(back.orchard, w.orchard);
        mark(&mut back, Area::single(p), false);
        assert!(back.orchard.is_empty() && back.plants.contains_key(&p));
        assert!(back.citizens.iter().all(|(_, c)| c.fell.is_none()));
    }

    #[test]
    fn a_fruit_tree_in_the_way_of_an_order_is_felled_and_the_order_goes_on() {
        let p = at(10, 8);
        let area = Area::single(p);
        let stockpile = Command::SetStockpile { area, on: true };
        let zone = Command::SetZone {
            area,
            zone: Some(ZoneKind::Temple),
        };
        let farm = Command::SetFarm { area, on: true };
        for command in [stockpile, zone, farm] {
            let mut w = hall();
            fruit_tree(&mut w, p, PlantKind::Pear, false);
            woodcutter(&mut w);
            w.apply(command.clone());
            assert!(w.orchard.contains_key(&p), "{command:?}");
            assert!(!w.sites.contains_key(&p), "{command:?}");
            run(&mut w, 4000, |w| !w.plants.contains_key(&p));
            assert_eq!(lying(&w, PEARWOOD), FRUIT_TREE_WOOD, "{command:?}");
            assert!(w.orchard.is_empty() && w.order_marks.is_empty());
        }
    }

    #[test]
    fn a_piece_ordered_on_a_fruit_tree_waits_and_goes_up_after_it() {
        for piece in [Piece::Wall, Piece::Furniture(Furniture::Bed)] {
            let mut w = hall();
            let p = at(10, 8);
            fruit_tree(&mut w, p, PlantKind::Apple, false);
            woodcutter(&mut w);
            assert!(w.order_site(p, &[piece], Default::default()));
            assert!(w.orchard.contains_key(&p) && !w.sites.contains_key(&p));
            run(&mut w, 4000, |w| w.sites.contains_key(&p));
            assert!(!w.plants.contains_key(&p), "{piece:?}");
        }
    }

    #[test]
    fn a_stamp_over_a_fruit_tree_fells_it_first() {
        let mut w = hall();
        let p = at(10, 8);
        fruit_tree(&mut w, p, PlantKind::Apple, false);
        let mut cell = crate::Cell::at(0, 0, 0);
        cell.furniture = Some(Furniture::Bed);
        let stamp = Stamp::new("Bed", [cell]).expect("a stamp");
        let plan = w.plan_stamp(&stamp, p);
        assert!(plan.refused().is_empty());
        assert!(plan.fells().contains(&p));
        w.apply(Command::PlaceStamp {
            stamp,
            at: p,
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
        assert!(w.orchard.contains_key(&p) && w.sites.is_empty());
        w.drop_plant(p);
        assert!(w.sites.contains_key(&p), "the bed goes on");
    }

    #[test]
    fn a_stair_or_a_channel_on_a_fruit_tree_waits_for_the_woodcutter() {
        for kind in [DigKind::Stair, DigKind::Channel] {
            let mut w = hall();
            let p = at(10, 8);
            fruit_tree(&mut w, p, PlantKind::Apple, false);
            // Loading rebuilds what the tiles set by hand left stale.
            let mut w = World::load_bytes(&w.save_bytes()).expect("loads");
            let miner = citizen(&mut w, 3, 3);
            w.equip(miner, ItemKind::Pick);
            let area = Area::single(p);
            let order = DigOrder::new(kind);
            let dig = Command::Designate { area, order };
            // Ordering the dig flags the tile, so only its shape is compared.
            let shape = |w: &World| w.map.get(p).map(|t| t.shape());
            let before = shape(&w);
            w.apply(dig.clone());
            assert!(w.orchard.contains_key(&p), "{kind:?}");
            for _ in 0..1000 {
                w.step();
                assert!(w.citizens.get(miner).unwrap().job.is_none(), "{kind:?}");
            }
            assert_eq!(shape(&w), before, "{kind:?}");
            w.apply(Command::CancelDesignation { area });
            assert!(w.orchard.is_empty() && w.order_marks.is_empty(), "{kind:?}");
            w.apply(dig.clone());
            woodcutter(&mut w);
            run(&mut w, 4000, |w| !w.plants.contains_key(&p));
            assert_eq!(shape(&w), before, "felled before it is dug: {kind:?}");
            run(&mut w, 4000, |w| shape(w) != before);
        }
    }

    #[test]
    fn a_fruit_tree_that_is_gone_some_other_way_drops_its_mark() {
        let mut w = hall();
        let p = at(10, 8);
        fruit_tree(&mut w, p, PlantKind::Apple, false);
        woodcutter(&mut w);
        mark(&mut w, Area::single(p), true);
        run(&mut w, 2000, |w| w.orchard[&p].is_some());
        w.drop_plant(p);
        assert!(w.orchard.is_empty());
        assert!(w.citizens.iter().all(|(_, c)| c.fell.is_none()));
    }
}
