//! Making things by hand at a bench, in first person. What goes in comes
//! from the citizen's slots and from what the bench holds already.

use super::bag::Load;
use super::craft::{Craft, Product, Workshop, woody};
use super::items::takes_gem;
use super::{CitizenId, ItemKind, World};
use crate::{MaterialId, Pos, material};

/// What keeps the played citizen from making something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lack {
    /// Units of a material they have not brought.
    Goods(MaterialId, u16),
    /// More kinds of food.
    Kinds(u8),
    /// An empty barrel.
    Barrel,
    /// The item to set a gem in.
    Item(ItemKind),
    /// Magma and water beside the bench.
    Cast,
    Arcane,
    /// A machine makes it, not a hand.
    Power,
    /// Magma in reach of a bench that works by it.
    Magma,
}

/// What goes onto the bench for one order.
struct Batch {
    /// What lies on the bench comes off first.
    fresh: bool,
    /// Units from each slot.
    take: Vec<(usize, u16)>,
    barrel: Option<usize>,
}

impl World {
    /// The bench `at` is part of, when the played citizen can work there.
    pub fn bench_near(&self, at: Pos) -> Option<Pos> {
        let cid = self.played()?;
        let bench = self.workshop_at(at)?;
        let c = self.citizens.get(cid)?;
        (c.errand.is_none()
            && self.by_hand(cid, bench)
            && self.able(cid, self.workshops[&bench].kind.labor()))
        .then_some(bench)
    }

    /// Whether `cid` is played and stands at the bench or beside it.
    pub(super) fn by_hand(&self, cid: CitizenId, bench: Pos) -> bool {
        let (Some(c), Some(shop)) = (self.citizens.get(cid), self.workshops.get(&bench)) else {
            return false;
        };
        c.played
            && shop
                .kind
                .footprint(bench)
                .into_iter()
                .any(|p| p.z == c.pos.z && (p.x - c.pos.x).abs().max((p.y - c.pos.y).abs()) <= 1)
    }

    /// Whether the played citizen could make one of `recipe` now at the
    /// bench `at` is part of, which has to be near them.
    pub fn can_make(&self, at: Pos, recipe: u8) -> Result<(), Lack> {
        let bench = self.bench_near(at).ok_or(Lack::Power)?;
        self.batch(bench, recipe).map(|_| ())
    }

    fn batch(&self, bench: Pos, recipe: u8) -> Result<Batch, Lack> {
        let shop = &self.workshops[&bench];
        let index = usize::from(recipe);
        let made = shop
            .kind
            .recipes()
            .get(index)
            .filter(|_| !shop.kind.powered());
        let made = *made.ok_or(Lack::Power)?;
        let cid = self.played().ok_or(Lack::Power)?;
        let arcane = self.citizens.get(cid).expect("live").skills.arcane();
        if matches!(made.product, Product::Item(k) if k.is_magic()) && arcane == 0 {
            return Err(Lack::Arcane);
        }
        if self.magma_out(bench) {
            return Err(Lack::Magma);
        }
        let same = shop.recipe == recipe;
        if made.input == material::WATER {
            let batch = Batch {
                fresh: !same,
                take: Vec::new(),
                barrel: None,
            };
            return if self.can_cast(bench) {
                Ok(batch)
            } else {
                Err(Lack::Cast)
            };
        }

        let bag = self.bag.as_ref();
        let hand = bag.map_or(0, |b| usize::from(b.hand));
        let slots = || {
            let others = (0..super::BAG_SLOTS).filter(move |&n| n != hand);
            let all = std::iter::once(hand).chain(others);
            all.filter_map(move |n| Some((n, bag?.slots[n]?)))
        };
        let goods: Vec<(usize, MaterialId, u16)> = slots()
            .filter_map(|(n, load)| match load {
                Load::Goods { material, amount } => Some((n, material, amount)),
                Load::Item(_) => None,
            })
            .collect();
        // A batch of stone or metal is all of one kind, so each load is
        // tried as the one it starts with.
        let fresh = (0..goods.len().max(1)).map(|turn| (true, turn));
        let part = (same && shop.held > 0).then_some((false, 0));
        let mut most = None;
        for (fresh, turn) in part.into_iter().chain(fresh) {
            let mut filled = shop.clone();
            filled.refused.clear();
            if fresh {
                filled.recipe = recipe;
                (filled.held, filled.held_as) = (0, 0);
                filled.mix.clear();
            }
            let mut goods = goods.clone();
            goods.rotate_left(turn);
            let take = fill(&mut filled, &mut goods);
            if filled.supplied() {
                let brings = made.brings().filter(|_| !same || shop.barrel.is_none());
                let barrel = brings
                    .map(|kind| {
                        let fits = |load| {
                            matches!(load, Load::Item(id) if self.items.get(id).is_some_and(|i| {
                                i.kind == kind && i.brew == 0 && takes_gem(&self.jewels, id, i)
                            }))
                        };
                        let found = slots().find(|&(_, load)| fits(load)).map(|(n, _)| n);
                        found.ok_or(match kind {
                            ItemKind::Barrel => Lack::Barrel,
                            kind => Lack::Item(kind),
                        })
                    })
                    .transpose()?;
                return Ok(Batch {
                    fresh,
                    take,
                    barrel,
                });
            }
            if most
                .as_ref()
                .is_none_or(|m: &Workshop| m.held < filled.held)
            {
                most = Some(filled);
            }
        }
        let most = most.expect("tried at least once");
        let short = made.parts().find_map(|(m, n)| {
            let left = n.saturating_sub(most.holds_of(index, m));
            (left > 0).then_some((m, left))
        });
        let (m, left) = short.expect("not supplied");
        let has: u16 = goods
            .iter()
            .filter(|g| material::matches(m, g.1))
            .map(|g| g.2)
            .sum();
        let on_bench = if same { shop.held } else { 0 };
        if made.mixed() && has + on_bench >= made.cost {
            let mut kinds: Vec<u8> = most.mix.iter().map(|k| material::food_group(k.0)).collect();
            kinds.sort_unstable();
            kinds.dedup();
            return Err(Lack::Kinds(made.kinds.saturating_sub(kinds.len() as u8)));
        }
        Err(Lack::Goods(m, left))
    }

    /// Lays one batch on the bench and sets the citizen to it, in the
    /// place of whoever was there. Called when it can be made.
    pub(super) fn take_bench(&mut self, cid: CitizenId, bench: Pos, recipe: u8) {
        if let Some(other) = self.workshops[&bench].worker {
            self.drop_craft(other);
        }
        let Ok(batch) = self.batch(bench, recipe) else {
            return;
        };
        if self.workshops[&bench].recipe != recipe {
            self.switch_recipe(bench, recipe);
        } else if batch.fresh && self.workshops[&bench].held > 0 {
            self.return_batch(bench);
        }
        for (n, units) in batch.take {
            let slot = &mut self.bag.as_mut().expect("has slots").slots[n];
            let Some(Load::Goods { material, amount }) = slot else {
                unreachable!("goods");
            };
            let m = *material;
            *amount -= units;
            if *amount == 0 {
                *slot = None;
            }
            add(self.workshops.get_mut(&bench).expect("near"), m, units);
        }
        if let Some(n) = batch.barrel {
            let slot = self.bag.as_mut().expect("has slots").slots[n].take();
            let Some(Load::Item(id)) = slot else {
                unreachable!("an item");
            };
            let item = self.items.get_mut(id).expect("live");
            (item.at, item.carrier) = (bench, None);
            self.workshops.get_mut(&bench).expect("near").barrel = Some(id);
        }
        self.goods_version += 1;
        self.rooms_version += 1;
        let shop = self.workshops.get_mut(&bench).expect("near");
        // What the fort ordered is made by this as well.
        let ordered = shop
            .queue
            .iter()
            .any(|l| l.recipe == recipe && l.left() > 0);
        shop.from_queue = ordered;
        shop.orders = 1;
        shop.worker = Some(cid);
        self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
            shop: bench,
            fetch: None,
            barrel: None,
            writing: false,
        });
    }

    /// The fort goes on with its own orders at a bench the player left.
    pub(super) fn leave_bench(&mut self, bench: Pos) {
        if let Some(shop) = self.workshops.get_mut(&bench)
            && shop.worker.is_none()
        {
            shop.orders = 0;
            self.rooms_version += 1;
        }
    }
}

fn add(shop: &mut Workshop, m: MaterialId, units: u16) {
    if shop.recipe().blend() {
        shop.add_mix(m, units);
        return;
    }
    if shop.held == 0 || !woody(m) {
        shop.held_as = m;
    }
    shop.held += units;
}

/// Puts what it takes from `goods` on the bench, and says how much from
/// which slot.
fn fill(shop: &mut Workshop, goods: &mut [(usize, MaterialId, u16)]) -> Vec<(usize, u16)> {
    let recipe = shop.recipe();
    let mut take = Vec::new();
    loop {
        let before = shop.held;
        for (slot, m, left) in goods.iter_mut() {
            let uniform = shop.held > 0 && !recipe.blend() && !woody(recipe.input);
            let held_as = if uniform { shop.stuff() } else { 0 };
            let units = shop.want(held_as, false).of(*m).min(*left);
            if units > 0 {
                add(shop, *m, units);
                *left -= units;
                take.push((*slot, units));
            }
        }
        if shop.held == before {
            return take;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Lack, Load};
    use crate::world::testkit::{Z, citizen, hall};
    use crate::world::{Furniture, QueueLine, WorkshopKind, World};
    use crate::{
        Area, CitizenId, Command, Deed, ItemKind, Labors, MaterialId, Pos, Quality, material,
    };

    const CHAIR: u8 = 0;
    const TABLE: u8 = 1;

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn give(w: &mut World, command: Command) {
        w.submit(command);
        w.apply_pending();
        assert_eq!(w.check_invariants(), Ok(()));
    }

    fn steps(w: &mut World, n: u32) {
        for _ in 0..n {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()), "tick {}", w.tick());
        }
    }

    fn until(w: &mut World, done: impl Fn(&World) -> bool) {
        for _ in 0..1000 {
            if done(w) {
                return;
            }
            steps(w, 1);
        }
        panic!("not in 1000 ticks");
    }

    /// Someone played beside a bench at (8, 5).
    fn played(kind: WorkshopKind) -> (World, CitizenId, Pos) {
        let mut w = hall();
        let bench = at(8, 5);
        let furniture = Furniture::Workshop(kind);
        let area = Area::single(bench);
        give(&mut w, Command::PlaceFurniture { area, furniture });
        let low = kind.footprint(bench).into_iter().map(|p| p.x).min();
        let c = citizen(&mut w, low.expect("covers tiles") - 1, 5);
        give(&mut w, Command::Play { citizen: Some(c) });
        (w, c, bench)
    }

    fn hold(w: &mut World, slot: usize, material: MaterialId, amount: u16) {
        let bag = w.bag.as_mut().expect("played");
        bag.slots[slot] = Some(Load::Goods { material, amount });
    }

    fn slot(w: &World, slot: usize) -> Option<Load> {
        w.bag().expect("played").slots[slot]
    }

    fn make(w: &mut World, at: Pos, recipe: u8, on: bool) {
        let deed = Deed::Make { recipe, on };
        give(w, Command::Do { at, deed });
    }

    fn made(w: &World, kind: ItemKind) -> usize {
        w.items().iter().filter(|(_, i)| i.kind == kind).count()
    }

    #[test]
    fn one_is_made_of_what_is_in_the_slots_and_teaches() {
        let (mut w, c, bench) = played(WorkshopKind::Carpenter);
        assert_eq!(
            w.can_make(bench, TABLE),
            Err(Lack::Goods(material::WOOD, 2))
        );
        hold(&mut w, 3, material::WOOD, 1);
        assert_eq!(
            w.can_make(bench, TABLE),
            Err(Lack::Goods(material::WOOD, 1))
        );
        hold(&mut w, 3, material::WOOD, 5);
        let skill = w.citizens.get(c).expect("live").skills;
        make(&mut w, bench, TABLE, false);
        assert!(matches!(slot(&w, 3), Some(Load::Goods { amount: 3, .. })));
        steps(&mut w, 5);
        let (p, _, far) = w.at_work().expect("at it");
        assert!(p == bench && far > 0.0 && far < 1.0);
        until(&mut w, |w| made(w, ItemKind::Table) == 1);
        steps(&mut w, 200);
        assert_eq!(made(&w, ItemKind::Table), 1, "one was asked for");
        assert_eq!(w.at_work(), None);
        assert!(matches!(slot(&w, 3), Some(Load::Goods { amount: 3, .. })));
        assert_ne!(w.citizens.get(c).expect("live").skills, skill);
        assert_eq!(w.workshops[&bench].orders, 0);
    }

    #[test]
    fn on_and_on_goes_until_the_wood_is_gone_or_the_player_stops() {
        let (mut w, _, bench) = played(WorkshopKind::Carpenter);
        hold(&mut w, 0, material::WOOD, 3);
        make(&mut w, bench, CHAIR, true);
        until(&mut w, |w| made(w, ItemKind::Chair) == 1);
        steps(&mut w, 5);
        assert!(w.at_work().is_some(), "the next one");
        until(&mut w, |w| made(w, ItemKind::Chair) == 3);
        steps(&mut w, 5);
        assert!(w.deeds(bench).contains(&Deed::Take), "over the bench");
        assert_eq!((w.at_work(), slot(&w, 0)), (None, None));

        hold(&mut w, 0, material::WOOD, 3);
        make(&mut w, bench, CHAIR, true);
        steps(&mut w, 10);
        let far = w.at_work().expect("at it").2;
        give(&mut w, Command::LetGo);
        steps(&mut w, 100);
        assert_eq!(made(&w, ItemKind::Chair), 3);
        let go_on = Deed::Make {
            recipe: CHAIR,
            on: true,
        };
        assert_eq!(w.first_deed(bench), Some(go_on), "half done");
        make(&mut w, bench, CHAIR, true);
        assert_eq!(w.at_work().expect("again").2, far);
    }

    #[test]
    fn walking_off_leaves_the_bench_to_the_fort() {
        let (mut w, c, bench) = played(WorkshopKind::Carpenter);
        let other = citizen(&mut w, 20, 5);
        hold(&mut w, 0, material::WOOD, 2);
        make(&mut w, bench, CHAIR, true);
        let to = w.citizens.get(c).expect("live").pos.offset(-2, 0, 0);
        give(&mut w, Command::Walk { to });
        steps(&mut w, 30);
        assert_eq!(w.workshops[&bench].worker, None);
        assert_eq!(w.can_make(bench, CHAIR), Err(Lack::Power), "too far");
        give(
            &mut w,
            Command::QueueAdd {
                at: bench,
                recipe: CHAIR,
                count: 1,
            },
        );
        until(&mut w, |w| w.workshops[&bench].worker == Some(other));
        until(&mut w, |w| made(w, ItemKind::Chair) == 1);
    }

    #[test]
    fn what_the_fort_ordered_is_made_by_hand_as_well() {
        let (mut w, _, bench) = played(WorkshopKind::Carpenter);
        let (recipe, count) = (TABLE, 2);
        let at = bench;
        give(&mut w, Command::QueueAdd { at, recipe, count });
        hold(&mut w, 0, material::WOOD, 2);
        make(&mut w, bench, TABLE, false);
        until(&mut w, |w| made(w, ItemKind::Table) == 1);
        let left: Vec<u16> = w.workshops[&bench]
            .queue
            .iter()
            .map(QueueLine::left)
            .collect();
        assert_eq!(left, [1]);
        // Something nobody ordered leaves the queue as it is.
        hold(&mut w, 0, material::WOOD, 1);
        make(&mut w, bench, CHAIR, false);
        until(&mut w, |w| made(w, ItemKind::Chair) == 1);
        assert_eq!(w.workshops[&bench].queue[0].left(), 1);
    }

    #[test]
    fn a_batch_of_stone_is_all_of_one_kind() {
        let (mut w, _, bench) = played(WorkshopKind::Stonecutter);
        hold(&mut w, 0, material::GRANITE, 1);
        hold(&mut w, 1, material::MARBLE, 1);
        assert_eq!(
            w.can_make(bench, TABLE + 1),
            Err(Lack::Goods(material::STONE, 1))
        );
        hold(&mut w, 1, material::MARBLE, 3);
        make(&mut w, bench, TABLE + 1, false);
        assert!(matches!(slot(&w, 0), Some(Load::Goods { amount: 1, .. })));
        assert!(matches!(slot(&w, 1), Some(Load::Goods { amount: 1, .. })));
        until(&mut w, |w| made(w, ItemKind::Table) == 1);
        let table = w.items().iter().find(|(_, i)| i.kind == ItemKind::Table);
        assert_eq!(table.expect("made").1.material, material::MARBLE);
    }

    #[test]
    fn brewing_takes_an_empty_barrel_from_the_slots() {
        let (mut w, _, bench) = played(WorkshopKind::Brewery);
        hold(&mut w, 0, material::SUNROOT, 2);
        assert_eq!(w.can_make(bench, 0), Err(Lack::Barrel));
        let p = w
            .citizens
            .get(w.played().expect("played"))
            .expect("live")
            .pos;
        w.make_item_capped(p, ItemKind::Barrel, material::WOOD, 0, None, Quality::Plain);
        let deed = Deed::Take;
        give(&mut w, Command::Do { at: p, deed });
        make(&mut w, bench, 0, false);
        assert_eq!((slot(&w, 0), slot(&w, 1)), (None, None));
        until(&mut w, |w| w.items().iter().any(|(_, i)| i.brew > 0));
    }

    #[test]
    fn a_meal_wants_kinds_and_a_machine_wants_power() {
        let (mut w, _, bench) = played(WorkshopKind::Kitchen);
        let kinds = |w: &World, n: u8| {
            let recipes = w.workshops[&bench].kind.recipes();
            recipes.iter().position(|r| r.kinds == n).expect("a meal") as u8
        };
        let good = kinds(&w, 2);
        hold(&mut w, 0, material::MEAT, 10);
        assert_eq!(w.can_make(bench, good), Err(Lack::Kinds(1)));
        hold(&mut w, 1, material::BERRIES, 10);
        make(&mut w, bench, good, false);
        assert!(w.workshops[&bench].supplied());
        until(&mut w, |w| w.at_work().is_none());
        assert!(w.piles.contains_key(&bench), "dinner");

        let (mut w, _, bench) = played(WorkshopKind::Saw);
        hold(&mut w, 0, material::WOOD, 5);
        assert_eq!(w.can_make(bench, 0), Err(Lack::Power));
    }

    #[test]
    fn magic_wants_the_skill_for_it() {
        let (mut w, _, bench) = played(WorkshopKind::Forge);
        let recipes = WorkshopKind::Forge.recipes();
        let ring = recipes.iter().position(|r| r.input == material::WOOD);
        hold(&mut w, 0, material::WOOD, 2);
        let ring = ring.expect("a wooden ring") as u8;
        assert_eq!(w.can_make(bench, ring), Err(Lack::Arcane));
        assert_eq!(w.can_make(bench, 9), Err(Lack::Cast));
        let c = w.played().expect("played");
        assert!(w.able(c, Labors::SMITHING));
    }

    #[test]
    fn the_player_takes_the_bench_from_another() {
        let (mut w, c, bench) = played(WorkshopKind::Carpenter);
        let other = citizen(&mut w, 20, 5);
        w.add_goods(at(20, 6), material::WOOD, 4);
        let (recipe, count) = (TABLE, 1);
        give(
            &mut w,
            Command::QueueAdd {
                at: bench,
                recipe,
                count,
            },
        );
        until(&mut w, |w| w.workshops[&bench].progress > 3);
        assert_eq!(w.workshops[&bench].worker, Some(other));
        make(&mut w, bench, TABLE, false);
        assert_eq!(w.workshops[&bench].worker, Some(c));
        assert!(w.workshops[&bench].progress > 3, "goes on with theirs");
        until(&mut w, |w| made(w, ItemKind::Table) == 1);
    }
}
