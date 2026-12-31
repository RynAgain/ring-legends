//! Orders over a tree. The tree is marked for felling and the order waits
//! until it is gone: a piece in `planned_sites`, a floor over open air in
//! `planned_roofs`, a farm plot in `planned_farms`. Zones and stockpiles
//! are placed at once and only mark.
//!
//! A mark an order set is kept in `order_marks`, apart from the player's,
//! so it comes off again when nothing wants the tree down any more.

use std::collections::BTreeSet;

use super::World;
use crate::{Furniture, MaterialId, Piece, Pos, ZoneKind};

/// The tiles `piece` at `p` stands on.
pub(super) fn footprint(p: Pos, piece: Piece) -> Vec<Pos> {
    match piece {
        Piece::Furniture(f) => f.footprint(p),
        _ => vec![p],
    }
}

/// Whether `piece` covers more than its own tile.
fn covers_more(piece: Piece) -> bool {
    matches!(
        piece,
        Piece::Furniture(Furniture::Workshop(_) | Furniture::Ballista)
    )
}

impl World {
    /// What waits for a tree to come down, a tile at a time, for drawing as
    /// planned. Farm plots are in [`World::planned_farms`].
    pub fn waiting_on_trees(&self) -> Vec<(Pos, Piece)> {
        let mut out = Vec::new();
        for (&p, choices) in &self.planned_sites {
            if !self.waits_on_tree_at(p) {
                continue;
            }
            out.push((p, choices[0]));
            if covers_more(choices[0]) {
                let annex = Piece::Furniture(Furniture::Annex);
                out.extend(
                    footprint(p, choices[0])
                        .into_iter()
                        .filter(|&q| q != p)
                        .map(|q| (q, annex)),
                );
            }
        }
        out.extend(
            self.planned_roofs
                .iter()
                .filter(|&&p| self.standing_at(p).is_some())
                .map(|&p| (p, Piece::Floor)),
        );
        out
    }

    /// The bases of the trees that stand where `piece` at `p` would.
    pub(super) fn trees_in_way(&self, p: Pos, piece: Piece) -> Vec<Pos> {
        footprint(p, piece)
            .into_iter()
            .filter_map(|q| self.standing_at(q))
            .collect()
    }

    /// Whether a piece is waiting at `p` for a tree.
    pub(super) fn waits_on_tree_at(&self, p: Pos) -> bool {
        self.planned_sites
            .get(&p)
            .is_some_and(|c| !self.trees_in_way(p, c[0]).is_empty())
    }

    /// The work tile of the bench waiting for a tree that will cover `p`.
    pub(super) fn waiting_bench_over(&self, p: Pos) -> Option<Pos> {
        if self.planned_sites.is_empty() {
            return None;
        }
        self.tiles_near(p).into_iter().find(|&a| {
            self.planned_sites
                .get(&a)
                .is_some_and(|c| covers_more(c[0]) && footprint(a, c[0]).contains(&p))
                && self.waits_on_tree_at(a)
        })
    }

    /// A player's or stamp's order for the first of `choices` at `p`: a
    /// site, or with a tree in the way a waiting order. Every other reason
    /// to refuse it holds now. Says whether the order was taken.
    pub(super) fn order_site(
        &mut self,
        p: Pos,
        choices: &[Piece],
        material: Option<MaterialId>,
    ) -> bool {
        // The first order on a tile stands, as with a site.
        if self.waits_on_tree_at(p) {
            return false;
        }
        let Some(fit) = choices
            .iter()
            .copied()
            .find(|&c| self.site_but_for_trees(p, c))
        else {
            return false;
        };
        if self.trees_in_way(p, fit).is_empty() {
            self.site_first_fit(p, choices, material);
            return self.sites.contains_key(&p);
        }
        let material = material.filter(|&m| fit.takes(m));
        self.keep_planned(p, choices.to_vec(), material);
        true
    }

    /// The trees a waiting order wants down, digs aside.
    pub(super) fn awaited_trees(&self) -> BTreeSet<Pos> {
        let mut trees: BTreeSet<Pos> = self.planned_farms.clone();
        for (&p, choices) in &self.planned_sites {
            trees.extend(self.trees_in_way(p, choices[0]));
        }
        trees.extend(
            self.planned_roofs
                .iter()
                .filter_map(|&p| self.standing_at(p)),
        );
        trees
    }

    /// Marks the tree based at `p` for an order. A mark already there
    /// stays whose it was.
    pub(super) fn order_mark(&mut self, p: Pos) {
        if let Some(tree) = self.trees.get_mut(&p)
            && !tree.marked
        {
            tree.marked = true;
            self.trees_version += 1;
            self.order_marks.insert(p);
        } else if self.fruit_tree_at(p) == Some(p) && !self.orchard.contains_key(&p) {
            self.mark_fruit_tree(p, true);
            self.order_marks.insert(p);
        }
    }

    /// Takes off the marks orders set on trees nothing wants down now.
    pub(super) fn release_tree_marks(&mut self) {
        if self.order_marks.is_empty() {
            return;
        }
        let awaited = self.awaited_trees();
        let done: Vec<Pos> = self
            .order_marks
            .iter()
            .copied()
            .filter(|&p| {
                !awaited.contains(&p)
                    && !self.dig_waits_on_tree(p)
                    && !self.stockpile.contains(&p)
                    && !self
                        .zones
                        .iter()
                        .any(|(_, z)| z.kind != ZoneKind::Pasture && z.area.contains(p))
            })
            .collect();
        for p in done {
            self.order_marks.remove(&p);
            let Some(tree) = self.trees.get_mut(&p) else {
                self.mark_fruit_tree(p, false);
                continue;
            };
            tree.marked = false;
            let feller = tree.feller;
            self.trees_version += 1;
            if let Some(cid) = feller {
                self.drop_fell(cid);
            }
        }
    }

    /// Goes ahead with what waited for the tree that was based at `base`.
    pub(super) fn settle_felled(&mut self, base: Pos) {
        self.order_marks.remove(&base);
        self.settle_planned_farm(base);
        let roofed = (1..super::trees::TREE_HEIGHT).any(|k| {
            self.planned_roofs
                .contains(&base.offset(0, 0, i32::from(k)))
        });
        self.site_after_felling(base);
        if roofed {
            self.settle_roofs();
        } else if !self.planned_sites.is_empty() {
            self.settle_raised();
        }
    }

    /// Sites the pieces that stood waiting for the tree based at `base`,
    /// walls and doors aside: [`World::settle_raised`] orders those.
    fn site_after_felling(&mut self, base: Pos) {
        let stood_on = |q: Pos| {
            (q.x, q.y) == (base.x, base.y)
                && (0..i32::from(super::trees::TREE_HEIGHT)).contains(&(q.z - base.z))
        };
        let ready: Vec<Pos> = self
            .planned_sites
            .iter()
            .filter(|&(&p, c)| {
                footprint(p, c[0]).into_iter().any(stood_on)
                    && !self.job_at.contains_key(&p)
                    && self.trees_in_way(p, c[0]).is_empty()
                    && !self.bench_waits_for_dig(p, c)
                    && !self.wall_pending(p)
            })
            .map(|(&p, _)| p)
            .collect();
        for p in ready {
            if let Some(choices) = self.planned_sites.remove(&p) {
                self.rooms_version += 1;
                let material = self.wished.remove(&p);
                self.site_first_fit(p, &choices, material);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{
        Area, Command, ItemKind, MechKind, Priority, Shape, Stamp, Tile, WorkshopKind, material,
    };

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn one(x: i32, y: i32) -> Area {
        Area::single(at(x, y))
    }

    /// Bare soil under the open sky at each spot, a tree on each.
    fn grove(w: &mut World, spots: &[Pos], grown: bool) {
        for &p in spots {
            w.map.set(
                p,
                Tile::new(material::SOIL, Shape::Floor).with_revealed(true),
            );
            for z in p.z + 1..w.map.size().2 {
                let air = Tile::new(material::STONE, Shape::Open).with_revealed(true);
                w.map.set(Pos::new(p.x, p.y, z), air);
            }
            w.plant_tree(p, grown);
            assert!(w.trees.contains_key(&p), "no tree at {p:?}");
        }
        w.reach.rebuild(&w.map);
    }

    fn wall(w: &mut World, x: i32, y: i32) {
        w.apply(Command::PlanWall {
            area: one(x, y),
            material: Some(material::BLOCK),
        });
    }

    fn cancel(w: &mut World, x: i32, y: i32) {
        w.apply(Command::CancelDesignation { area: one(x, y) });
    }

    fn mark(w: &mut World, x: i32, y: i32, on: bool) {
        w.apply(Command::MarkTrees {
            area: one(x, y),
            on,
        });
    }

    fn marked(w: &World, x: i32, y: i32) -> bool {
        w.trees[&at(x, y)].marked
    }

    fn wood(w: &World) -> u32 {
        w.items
            .iter()
            .filter(|(_, i)| i.material == material::WOOD)
            .count() as u32
            + w.piles
                .values()
                .filter(|p| p.material == material::WOOD)
                .map(|p| u32::from(p.amount))
                .sum::<u32>()
    }

    fn woodcutter(w: &mut World) {
        let cid = citizen(w, 2, 2);
        w.equip(cid, ItemKind::Axe);
    }

    fn step_until(w: &mut World, done: impl Fn(&World) -> bool) {
        for _ in 0..20_000 {
            if done(w) {
                return;
            }
            w.step();
        }
        panic!("never happened");
    }

    #[test]
    fn each_piece_over_a_tree_marks_it_and_is_sited_once_it_is_down() {
        let bed = Command::PlanFurniture {
            area: one(10, 8),
            furniture: Furniture::Bed,
        };
        let orders = [
            (
                Command::PlanWall {
                    area: one(10, 8),
                    material: None,
                },
                Piece::Wall,
            ),
            (
                Command::PlanFloor {
                    area: one(10, 8),
                    material: None,
                },
                Piece::Floor,
            ),
            (Command::PlanRamp { area: one(10, 8) }, Piece::Ramp),
            (bed, Piece::Furniture(Furniture::Bed)),
            (
                Command::PlanMechanism {
                    area: one(10, 8),
                    kind: MechKind::Door,
                },
                Piece::Mechanism(MechKind::Door),
            ),
        ];
        for (order, piece) in orders {
            for grown in [true, false] {
                let mut w = hall();
                grove(&mut w, &[at(10, 8)], grown);
                if piece == Piece::Mechanism(MechKind::Door) {
                    w.map.set(at(9, 8), Tile::new(material::STONE, Shape::Wall));
                    w.map
                        .set(at(11, 8), Tile::new(material::STONE, Shape::Wall));
                }
                w.apply(order.clone());
                assert!(marked(&w, 10, 8), "{piece:?}");
                assert!(w.planned_sites.contains_key(&at(10, 8)), "{piece:?}");
                assert!(w.sites.is_empty(), "no work while it stands: {piece:?}");
                assert_eq!(w.waiting_on_trees(), [(at(10, 8), piece)]);
                w.drop_tree(at(10, 8));
                assert_eq!(w.sites.get(&at(10, 8)).map(|s| s.piece), Some(piece));
                assert!(w.planned_sites.is_empty() && w.order_marks.is_empty());
            }
        }
    }

    #[test]
    fn felling_it_keeps_the_wood_and_the_picked_material() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        woodcutter(&mut w);
        wall(&mut w, 10, 8);
        let before = wood(&w);
        step_until(&mut w, |w| w.trees.is_empty());
        assert_eq!(
            w.sites.get(&at(10, 8)).and_then(|s| s.material),
            Some(material::BLOCK)
        );
        for _ in 0..50 {
            w.step();
        }
        assert!(wood(&w) > before);
    }

    #[test]
    fn a_workshop_waits_for_every_tree_under_it() {
        let mut w = hall();
        let kind = WorkshopKind::Carpenter;
        let foot = kind.footprint(at(10, 8));
        let (a, b) = (foot[0], foot[foot.len() - 1]);
        grove(&mut w, &[a, b], true);
        assert_eq!(w.bench_misfit(at(10, 8), kind), None);
        w.apply(Command::PlanFurniture {
            area: one(10, 8),
            furniture: Furniture::Workshop(kind),
        });
        assert!(w.trees[&a].marked && w.trees[&b].marked);
        assert_eq!(w.waiting_on_trees().len(), foot.len());
        w.drop_tree(a);
        assert!(w.sites.is_empty(), "one tree still stands");
        w.drop_tree(b);
        assert!(w.sites.contains_key(&at(10, 8)));
    }

    #[test]
    fn a_waiting_workshop_is_cancelled_from_any_of_its_tiles() {
        let mut w = hall();
        let kind = WorkshopKind::Carpenter;
        let foot = kind.footprint(at(10, 8));
        grove(&mut w, &[foot[0]], true);
        w.apply(Command::PlanFurniture {
            area: one(10, 8),
            furniture: Furniture::Workshop(kind),
        });
        let far = foot[foot.len() - 1];
        w.apply(Command::CancelDesignation {
            area: Area::single(far),
        });
        assert!(w.planned_sites.is_empty());
        assert!(!w.trees[&foot[0]].marked);
    }

    #[test]
    fn a_reason_other_than_the_tree_still_refuses_at_once() {
        let mut w = hall();
        let kind = WorkshopKind::Carpenter;
        let foot = kind.footprint(at(10, 8));
        grove(&mut w, &[foot[0]], true);
        let far = foot[foot.len() - 1];
        w.map.set(far, Tile::new(material::STONE, Shape::Wall));
        assert!(w.bench_misfit(at(10, 8), kind).is_some());
        w.apply(Command::PlanFurniture {
            area: one(10, 8),
            furniture: Furniture::Workshop(kind),
        });
        assert!(w.planned_sites.is_empty() && !w.trees[&foot[0]].marked);
    }

    #[test]
    fn a_farm_plot_appears_once_the_tree_is_down() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        w.apply(Command::SetFarm {
            area: one(10, 8),
            on: true,
        });
        assert!(marked(&w, 10, 8));
        assert!(w.planned_farms.contains(&at(10, 8)) && w.farms.is_empty());
        w.drop_tree(at(10, 8));
        assert!(w.farms.contains_key(&at(10, 8)) && w.planned_farms.is_empty());
    }

    #[test]
    fn a_floor_through_the_upper_part_of_a_tree_waits_for_it() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        let up = at(10, 8).up();
        w.map
            .set(Pos::new(11, 8, Z), Tile::new(material::STONE, Shape::Wall));
        w.apply(Command::PlanFloor {
            area: Area::single(up),
            material: None,
        });
        assert!(w.trees.contains_key(&at(10, 8)), "not gone for no wood");
        assert!(marked(&w, 10, 8));
        assert!(w.planned_roofs.contains(&up));
        w.drop_tree(at(10, 8));
        assert!(w.sites.contains_key(&up) && w.planned_roofs.is_empty());
    }

    #[test]
    fn a_floor_only_a_waiting_floor_would_hold_waits_with_it() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        let up = at(10, 8).up();
        let out = up.offset(-1, 0, 0);
        for p in [
            out,
            out.offset(-1, 0, 0),
            out.offset(0, -1, 0),
            out.offset(0, 1, 0),
        ] {
            w.map.set(
                p,
                Tile::new(material::STONE, Shape::Open).with_revealed(true),
            );
        }
        w.map
            .set(Pos::new(11, 8, Z), Tile::new(material::STONE, Shape::Wall));
        w.apply(Command::PlanFloor {
            area: Area::new(out, up),
            material: None,
        });
        assert!(w.planned_roofs.contains(&up) && w.planned_roofs.contains(&out));
        w.drop_tree(at(10, 8));
        assert!(w.sites.contains_key(&up) && w.sites.contains_key(&out));
    }

    #[test]
    fn zones_and_stockpiles_fell_their_trees_but_pastures_and_burrows_do_not() {
        for kind in [ZoneKind::Bedroom, ZoneKind::Tavern, ZoneKind::Pasture] {
            let mut w = hall();
            grove(&mut w, &[at(10, 8)], false);
            w.apply(Command::SetZone {
                area: Area::new(at(9, 7), at(11, 9)),
                zone: Some(kind),
            });
            assert!(w.zone_at(at(9, 7)).is_some(), "{kind:?}");
            assert_eq!(marked(&w, 10, 8), kind != ZoneKind::Pasture, "{kind:?}");
        }
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        w.apply(Command::AddBurrow);
        let burrow = *w.burrows().keys().next().expect("added");
        w.apply(Command::PaintBurrow {
            burrow,
            area: one(10, 8),
            on: true,
        });
        assert!(!marked(&w, 10, 8));
        w.apply(Command::SetStockpile {
            area: one(10, 8),
            on: true,
        });
        assert!(marked(&w, 10, 8));
    }

    #[test]
    fn a_stamp_waits_with_its_furniture() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        let mut cell = crate::Cell::at(0, 0, 0);
        cell.furniture = Some(Furniture::Bed);
        let stamp = Stamp::new("Bed", [cell]).expect("a stamp");
        assert!(w.plan_stamp(&stamp, at(10, 8)).refused().is_empty());
        w.apply(Command::PlaceStamp {
            stamp,
            at: at(10, 8),
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
        assert!(marked(&w, 10, 8) && w.sites.is_empty());
        w.drop_tree(at(10, 8));
        assert!(w.sites.contains_key(&at(10, 8)));
    }

    #[test]
    fn a_stamps_zone_and_stockpile_fell_their_trees() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8), at(11, 8)], false);
        let mut zone = crate::Cell::at(0, 0, 0);
        zone.zone = Some(ZoneKind::Bedroom);
        let mut pile = crate::Cell::at(1, 0, 0);
        pile.stockpile = true;
        let stamp = Stamp::new("Both", [zone, pile]).expect("a stamp");
        w.apply(Command::PlaceStamp {
            stamp,
            at: at(10, 8),
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
        assert!(marked(&w, 10, 8) && marked(&w, 11, 8));
    }

    #[test]
    fn cancel_takes_off_only_the_mark_the_order_set() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8), at(12, 8)], true);
        mark(&mut w, 12, 8, true);
        wall(&mut w, 10, 8);
        wall(&mut w, 12, 8);
        cancel(&mut w, 10, 8);
        cancel(&mut w, 12, 8);
        assert!(!marked(&w, 10, 8), "the order's");
        assert!(marked(&w, 12, 8), "the player's");
    }

    #[test]
    fn a_hand_mark_over_an_order_mark_becomes_the_players() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        wall(&mut w, 10, 8);
        mark(&mut w, 10, 8, true);
        cancel(&mut w, 10, 8);
        assert!(marked(&w, 10, 8));
    }

    #[test]
    fn unmarking_by_hand_does_not_strand_the_order() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8), at(12, 8)], true);
        mark(&mut w, 12, 8, true);
        wall(&mut w, 10, 8);
        wall(&mut w, 12, 8);
        mark(&mut w, 10, 8, false);
        mark(&mut w, 12, 8, false);
        assert!(marked(&w, 10, 8) && marked(&w, 12, 8));
        cancel(&mut w, 10, 8);
        cancel(&mut w, 12, 8);
        assert!(!marked(&w, 10, 8) && !marked(&w, 12, 8));
    }

    #[test]
    fn a_tree_two_orders_want_stays_marked_until_both_are_gone() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        wall(&mut w, 10, 8);
        w.apply(Command::SetStockpile {
            area: one(10, 8),
            on: true,
        });
        cancel(&mut w, 10, 8);
        assert!(marked(&w, 10, 8), "the stockpile still wants it");
        w.apply(Command::SetStockpile {
            area: one(10, 8),
            on: false,
        });
        assert!(!marked(&w, 10, 8));
    }

    #[test]
    fn an_awaited_tree_is_felled_before_a_nearer_marked_one() {
        let mut w = hall();
        grove(&mut w, &[at(5, 2), at(30, 8)], true);
        woodcutter(&mut w);
        mark(&mut w, 5, 2, true);
        wall(&mut w, 30, 8);
        step_until(&mut w, |w| w.trees.len() == 1);
        assert!(w.trees.contains_key(&at(5, 2)));
    }

    #[test]
    fn with_nobody_to_fell_it_the_order_waits() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        citizen(&mut w, 2, 2);
        wall(&mut w, 10, 8);
        for _ in 0..500 {
            w.step();
        }
        assert!(w.planned_sites.contains_key(&at(10, 8)) && w.sites.is_empty());
    }

    #[test]
    fn a_waiting_order_survives_a_save_and_is_hashed() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8), at(12, 8)], true);
        wall(&mut w, 10, 8);
        w.apply(Command::SetFarm {
            area: one(12, 8),
            on: true,
        });
        let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(back.state_hash(), w.state_hash());
        assert_eq!(back.planned_farms, w.planned_farms);
        assert_eq!(back.order_marks, w.order_marks);
        back.drop_tree(at(10, 8));
        assert!(back.sites.contains_key(&at(10, 8)));

        let hash = w.state_hash();
        w.order_marks.remove(&at(10, 8));
        assert_ne!(w.state_hash(), hash);
        w.order_marks.insert(at(10, 8));
        w.planned_farms.remove(&at(12, 8));
        assert_ne!(w.state_hash(), hash);
    }

    #[test]
    fn a_pasture_neither_marks_a_tree_nor_keeps_an_orders_mark() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        let version = w.trees_version;
        w.apply(Command::SetZone {
            area: one(10, 8),
            zone: Some(ZoneKind::Pasture),
        });
        assert_eq!(w.trees_version, version);
        wall(&mut w, 10, 8);
        assert!(marked(&w, 10, 8));
        cancel(&mut w, 10, 8);
        assert!(!marked(&w, 10, 8));
    }

    #[test]
    fn the_first_order_on_a_treed_tile_stands() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8), at(12, 8)], true);
        wall(&mut w, 10, 8);
        w.apply(Command::PlanFurniture {
            area: one(10, 8),
            furniture: Furniture::Bed,
        });
        assert_eq!(w.waiting_on_trees(), [(at(10, 8), Piece::Wall)]);
        let farm = Command::SetFarm {
            area: one(12, 8),
            on: true,
        };
        w.apply(farm.clone());
        let version = w.farms_version;
        w.apply(farm);
        assert_eq!(w.farms_version, version);
    }

    #[test]
    fn a_workshop_is_not_sited_while_any_of_its_tiles_holds_a_tree() {
        let kind = WorkshopKind::Carpenter;
        let bench = Piece::Furniture(Furniture::Workshop(kind));
        let spot = at(10, 8);
        let under = footprint(spot, bench)
            .into_iter()
            .find(|&q| q != spot)
            .expect("more than one tile");
        let mut w = hall();
        grove(&mut w, &[under], true);
        assert!(w.site_but_for_trees(spot, bench));
        assert!(!w.fits_site(spot, bench));
        w.apply(Command::PlanFurniture {
            area: Area::single(spot),
            furniture: Furniture::Workshop(kind),
        });
        w.settle_planned(spot.offset(-1, 0, 0));
        assert!(w.planned_sites.contains_key(&spot) && w.sites.is_empty());
    }

    #[test]
    fn a_material_the_piece_cannot_be_made_of_is_not_kept() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        w.apply(Command::PlanWall {
            area: one(10, 8),
            material: Some(material::SOIL),
        });
        assert!(w.planned_sites.contains_key(&at(10, 8)) && w.wished.is_empty());
    }

    #[test]
    fn a_waiting_plot_is_dropped_if_the_ground_no_longer_takes_one() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        w.apply(Command::SetFarm {
            area: one(10, 8),
            on: true,
        });
        w.map.set(
            at(10, 8),
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
        w.drop_tree(at(10, 8));
        assert!(w.farms.is_empty() && w.planned_farms.is_empty());
    }

    #[test]
    fn autoplay_does_not_take_a_treed_tile_for_a_trap() {
        let mut w = hall();
        grove(&mut w, &[at(10, 8)], true);
        assert!(!w.free_floor(at(10, 8)));
        assert!(w.free_floor(at(11, 8)));
    }

    #[test]
    fn no_sapling_comes_up_under_a_bench_still_to_be_built() {
        let kind = WorkshopKind::Carpenter;
        let spot = at(10, 8);
        let tiles = footprint(spot, Piece::Furniture(Furniture::Workshop(kind)));
        let mut w = hall();
        grove(&mut w, &tiles, true);
        w.trees.clear();
        w.apply(Command::PlanFurniture {
            area: Area::single(spot),
            furniture: Furniture::Workshop(kind),
        });
        assert!(w.sites.contains_key(&spot));
        for q in tiles {
            w.plant_tree(q, false);
        }
        assert!(w.trees.is_empty(), "{:?}", w.trees.keys());
    }

    #[test]
    fn a_tree_already_under_a_sited_bench_keeps_it_from_being_put_up() {
        let kind = WorkshopKind::Loom;
        let spot = at(10, 8);
        let under = footprint(spot, Piece::Furniture(Furniture::Workshop(kind)))
            .into_iter()
            .find(|&q| q != spot)
            .expect("more than one tile");
        let mut w = hall();
        grove(&mut w, &[under], true);
        w.trees.clear();
        w.apply(Command::PlanFurniture {
            area: Area::single(spot),
            furniture: Furniture::Workshop(kind),
        });
        assert!(w.sites.contains_key(&spot));
        // As an older save can hold one: a sapling under a planned bench.
        w.trees.insert(
            under,
            super::super::trees::Tree {
                growth: 0,
                marked: false,
                feller: None,
            },
        );
        citizen(&mut w, 2, 2);
        w.piles.insert(
            at(3, 3),
            super::super::haul::Pile {
                material: material::WOOD,
                amount: 4,
                reserved: 0,
                incoming: 0,
                age: 0,
            },
        );
        step_until(&mut w, |w| w.sites.is_empty());
        assert!(w.workshops.is_empty() && w.furniture.is_empty());
        assert_eq!(w.check_invariants(), Ok(()));
    }
}
