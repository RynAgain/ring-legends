//! Picks and axes. Mining needs a pick in hand and felling an axe. An
//! idle miner or woodcutter fetches the nearest free one and keeps it
//! while that labor stays on: nobody else may take it, and hauling leaves
//! it be. With the labor off, or when they leave or die, it goes back to
//! a stockpile, or lies where they fell. With none free, the work is
//! skipped and the citizen says why. A citizen with both labors who finds
//! no pick free takes a free axe for marked trees, and keeps the tool in
//! hand while its work waits.

use super::digorder::Waits;
use super::{CitizenId, ItemId, ItemKind, World};
use crate::{Labors, Pos};

/// The pick or axe a citizen fetches or holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tool {
    pub item: ItemId,
    /// In hand; else on the way to pick it up.
    pub held: bool,
}

/// Why an idle citizen passed over work they hold the labor for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Skipped {
    NoPick,
    NoAxe,
}

impl Skipped {
    pub fn words(self) -> &'static str {
        match self {
            Skipped::NoPick => "skipped 'Mine': no pick available",
            Skipped::NoAxe => "skipped 'Fell tree': no axe available",
        }
    }
}

const TOOLS: [(ItemKind, Labors, Skipped); 2] = [
    (ItemKind::Pick, Labors::MINING, Skipped::NoPick),
    (ItemKind::Axe, Labors::WOODCUTTING, Skipped::NoAxe),
];

impl World {
    /// Whether `cid` has `kind` in hand.
    pub(super) fn holds(&self, cid: CitizenId, kind: ItemKind) -> bool {
        self.citizens
            .get(cid)
            .and_then(|c| c.tool)
            .is_some_and(|t| t.held && self.items.get(t.item).is_some_and(|i| i.kind == kind))
    }

    /// Whether a tool of `kind` lies free to be fetched.
    fn free_tool(&self, kind: ItemKind) -> bool {
        self.items
            .iter()
            .any(|(_, i)| i.kind == kind && i.carrier.is_none() && i.brew == 0)
    }

    /// Whether `kind` has work waiting for someone to take.
    fn tool_work(&self, kind: ItemKind) -> bool {
        match kind {
            ItemKind::Pick => {
                let waits = Waits::new(&self.trees, &self.orchard, &self.dig_depth, &self.job_at);
                self.open_jobs() > 0
                    && self
                        .jobs
                        .iter()
                        .any(|(_, j)| j.is_open() && !waits.holds(j))
            }
            _ => {
                self.trees.values().any(|t| t.marked && t.feller.is_none())
                    || self.orchard.values().any(Option::is_none)
            }
        }
    }

    /// Whether an open job waits on a pick or axe nobody has or can
    /// fetch, for the hover on the job.
    pub fn lacks_tool(&self, kind: ItemKind) -> bool {
        let labor = if kind == ItemKind::Pick {
            Labors::MINING
        } else {
            Labors::WOODCUTTING
        };
        !self.free_tool(kind)
            && !self.citizens.iter().any(|(_, c)| {
                c.labors.contains(labor)
                    && c.tool
                        .is_some_and(|t| self.items.get(t.item).is_some_and(|i| i.kind == kind))
            })
    }

    /// The tool kind of the item a citizen holds or fetches.
    pub fn tool_kind(&self, cid: CitizenId) -> Option<ItemKind> {
        let t = self.citizens.get(cid)?.tool?;
        self.items.get(t.item).map(|i| i.kind)
    }

    /// Sends idle miners and woodcutters for a tool, puts back tools whose
    /// labor is off, and notes who finds none.
    pub(super) fn assign_tools(&mut self) {
        self.ensure_dig_depth();
        let free = TOOLS.map(|(kind, ..)| self.free_tool(kind));
        let work = TOOLS.map(|(kind, ..)| self.tool_work(kind));
        let mut dead: [Vec<u32>; 2] = Default::default();
        let mut have = [0usize; 2];
        for (cid, _) in self.citizens.iter() {
            if let Some(n) = (0..TOOLS.len()).find(|&n| self.tool_kind(cid) == Some(TOOLS[n].0)) {
                have[n] += 1;
            }
        }
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            if !c.idle() {
                continue;
            }
            let held = self.tool_kind(cid);
            if let Some((_, labor, _)) = TOOLS.iter().find(|(k, ..)| Some(*k) == held)
                && !c.labors.contains(*labor)
            {
                self.put_tool_away(cid);
                continue;
            }
            let wanted: Vec<usize> = (0..TOOLS.len())
                .filter(|&n| {
                    work[n] && self.takes(self.citizens.get(cid).expect("live"), TOOLS[n].1)
                })
                .collect();
            let Some(&first) = wanted.first() else {
                self.citizens.get_mut(cid).expect("live").skipped = None;
                continue;
            };
            // Keep the tool in hand, else take whichever wanted kind is
            // free, so a pick shortage never keeps a free axe from them.
            // One of several holders of a kind trades for a wanted kind
            // nobody has, so a long dig queue never leaves trees standing.
            let held_n = wanted.iter().copied().find(|&n| held == Some(TOOLS[n].0));
            let n = match held_n {
                Some(h) => {
                    let trade = wanted
                        .iter()
                        .copied()
                        .find(|&n| n != h && free[n] && have[n] == 0 && have[h] > 1);
                    let Some(n) = trade else {
                        self.citizens.get_mut(cid).expect("live").skipped = None;
                        continue;
                    };
                    n
                }
                None => {
                    let Some(&n) = wanted.iter().find(|&&n| free[n]) else {
                        self.citizens.get_mut(cid).expect("live").skipped = Some(TOOLS[first].2);
                        continue;
                    };
                    n
                }
            };
            have[n] += 1;
            let kind = TOOLS[n].0;
            if held.is_some() {
                self.drop_tool(cid);
            }
            self.fetch_tool(cid, kind, &mut dead[n]);
        }
    }

    /// Claims the nearest free tool of `kind` and sets off for it.
    ///
    /// A search that finds none and covers everything its start reaches
    /// leaves its stamp in `dead`. A later citizen standing on a tile that
    /// search visited would find none too, since tools are only claimed
    /// during the pass, so it skips the search.
    fn fetch_tool(&mut self, cid: CitizenId, kind: ItemKind, dead: &mut Vec<u32>) {
        let start = self.citizens.get(cid).expect("live").pos;
        let mut path = std::mem::take(&mut self.scratch_path);
        let hopeless = dead
            .iter()
            .any(|&stamp| self.search.visited_by(&self.map, start, stamp));
        #[cfg(test)]
        let hopeless = hopeless && !probe::SHORTCUT_OFF.get();
        #[cfg(test)]
        if !hopeless {
            probe::SEARCHES.set(probe::SEARCHES.get() + 1);
        }
        let found = if hopeless {
            None
        } else {
            self.item_for(start, kind, &mut path)
        };
        if found.is_none() && !hopeless && self.search.exhausted() {
            dead.push(self.search.last_stamp());
        }
        let c = self.citizens.get_mut(cid).expect("live");
        let Some((_, item)) = found else {
            self.scratch_path = path;
            c.skipped = Some(if kind == ItemKind::Pick {
                Skipped::NoPick
            } else {
                Skipped::NoAxe
            });
            return;
        };
        std::mem::swap(&mut c.path, &mut path);
        self.scratch_path = path;
        c.skipped = None;
        c.tool = Some(Tool { item, held: false });
        self.claim_item(item, cid);
    }

    /// Picks the tool up on arrival, or lets it go if it is gone.
    pub(super) fn work_tool(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let (at, tool) = (c.pos, c.tool.expect("called for tool fetchers"));
        if self.items.get(tool.item).is_some_and(|i| i.at == at) {
            self.lift_item(tool.item);
            self.citizens.get_mut(cid).expect("live").tool = Some(Tool { held: true, ..tool });
        } else {
            self.drop_tool(cid);
        }
    }

    /// Puts a tool down where the citizen stands, free for anyone.
    pub(super) fn drop_tool(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let Some(tool) = c.tool.take() else {
            return;
        };
        let at: Pos = c.pos;
        self.release_item(tool.item, at, tool.held);
    }

    /// Takes a tool whose labor is off to a stockpile, else sets it down.
    fn put_tool_away(&mut self, cid: CitizenId) {
        let item = self.citizens.get(cid).and_then(|c| c.tool).map(|t| t.item);
        if let Some(item) = item
            && self.carry_to_stockpile(cid, item, true)
        {
            self.citizens.get_mut(cid).expect("live").tool = None;
        } else {
            self.drop_tool(cid);
        }
    }
}

#[cfg(test)]
impl World {
    /// Puts a new `kind` in `cid`'s hand, for tests that start mid-work.
    pub(super) fn equip(&mut self, cid: CitizenId, kind: ItemKind) {
        let at = self.citizens.get(cid).expect("live").pos;
        let item = self.make_item(at, kind, crate::material::STONE, 0, None);
        self.claim_item(item, cid);
        self.lift_item(item);
        self.citizens.get_mut(cid).expect("live").tool = Some(Tool { item, held: true });
    }
}

/// Test switches for the dead-search shortcut in `fetch_tool`.
#[cfg(test)]
mod probe {
    use std::cell::Cell;

    thread_local! {
        /// Searches `fetch_tool` ran (not skipped).
        pub static SEARCHES: Cell<u32> = const { Cell::new(0) };
        /// Run every search in full, as if there were no shortcut.
        pub static SHORTCUT_OFF: Cell<bool> = const { Cell::new(false) };
    }
}

#[cfg(test)]
mod tests {
    use super::probe::{SEARCHES, SHORTCUT_OFF};
    use super::{CitizenId, Skipped};
    use crate::world::squads::{SLOTS, Want, Worn};
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{
        Area, Command, DigKind, DigOrder, ItemKind, Labors, Map, Pos, Quality, Rng, World, material,
    };

    const S: i32 = 10;

    fn miner(w: &mut World, x: i32, y: i32) -> CitizenId {
        let cid = citizen(w, x, y);
        w.citizens.get_mut(cid).expect("live").labors = Labors::MINING;
        cid
    }

    fn open_job(w: &mut World) {
        w.submit(Command::Designate {
            area: Area::new(Pos::new(45, 5, Z), Pos::new(45, 5, Z)),
            order: DigOrder::new(DigKind::Floor),
        });
        w.apply_pending();
    }

    /// Ticks for a squad member with no duty to fetch a pick and dig a
    /// wall out, then to carry a load of ten to a stockpile.
    fn work_ticks(armed: bool) -> (u64, u64) {
        let mut w = hall();
        let cid = miner(&mut w, 2, 2);
        w.submit(Command::PauseThreats { on: true });
        w.submit(Command::AddSquad);
        w.submit(Command::JoinSquad {
            squad: 0,
            citizen: cid,
        });
        w.apply_pending();
        if armed {
            for (slot, kind) in SLOTS.into_iter().zip([
                ItemKind::Sword,
                ItemKind::Shield,
                ItemKind::Helm,
                ItemKind::Mail,
                ItemKind::Greaves,
            ]) {
                w.submit(Command::SetLoadout {
                    squad: 0,
                    slot,
                    want: Want::Kind(kind),
                });
            }
            w.apply_pending();
            let worn = [
                ItemKind::Helm,
                ItemKind::Mail,
                ItemKind::Greaves,
                ItemKind::Shield,
                ItemKind::Sword,
            ]
            .map(|kind| Worn {
                kind,
                material: material::STEEL_BAR,
                quality: Quality::Plain,
            });
            w.citizens.get_mut(cid).expect("live").arms.worn = worn.to_vec();
        }
        w.make_item(Pos::new(20, 8, Z), ItemKind::Pick, material::STONE, 0, None);
        let wall = Pos::new(40, 8, Z);
        w.submit(Command::Designate {
            area: Area::single(wall),
            order: DigOrder::new(DigKind::Floor),
        });
        w.apply_pending();
        let until = |w: &mut World, done: &dyn Fn(&World) -> bool| {
            let from = w.tick;
            while !done(w) {
                w.step();
                assert!(w.tick - from < 5_000, "never done");
            }
            w.tick - from
        };
        let dug = until(&mut w, &|w| w.map.walkable(wall));
        w.citizens.get_mut(cid).expect("live").labors = Labors::HAULING;
        let store = Pos::new(30, 2, Z);
        w.submit(Command::SetStockpile {
            area: Area::new(store, store.offset(1, 0, 0)),
            on: true,
        });
        w.apply_pending();
        w.drop_goods(Pos::new(5, 12, Z), material::WOOD, 10);
        let hauled = until(&mut w, &|w| {
            w.piles().iter().any(|(p, pile)| {
                p.y == store.y && pile.material == material::WOOD && pile.amount == 10
            })
        });
        assert_eq!(
            w.citizens.get(cid).expect("live").arms.worn.len(),
            armed as usize * 5
        );
        (dug, hauled)
    }

    #[test]
    fn full_steel_and_a_sword_slow_no_work_or_hauling() {
        let bare = work_ticks(false);
        assert!(bare.0 > 0 && bare.1 > 0);
        assert_eq!(work_ticks(true), bare);
    }

    /// Miners on the surface of a layered map, and a pick sealed in rock.
    fn yard_with_buried_pick(folk: i32) -> World {
        let mut map = Map::layered(2, 2, 1, S, &mut Rng::new(5));
        for (dx, dy) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            map.set(
                Pos::new(20 + dx, 20 + dy, S),
                crate::Tile::new(material::STONE, crate::Shape::Wall),
            );
        }
        let mut w = World::new(map);
        w.set_migration(false);
        w.submit(Command::PauseThreats { on: true });
        for i in 0..folk {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(2 + i, 2, S),
            });
        }
        for m in [material::FOOD, material::DRINK] {
            w.submit(Command::AddGoods {
                at: Pos::new(0, 1, S),
                material: m,
                amount: 2000,
            });
        }
        w.apply_pending();
        w.make_item(
            Pos::new(20, 20, S),
            ItemKind::Pick,
            material::STONE,
            0,
            None,
        );
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        for id in ids {
            w.citizens.get_mut(id).expect("live").labors = Labors::MINING;
        }
        for x in [9, 12, 15] {
            w.submit(Command::Designate {
                area: Area::new(Pos::new(x, 9, S - 2), Pos::new(x, 9, S)),
                order: DigOrder::new(DigKind::Stair),
            });
        }
        w.apply_pending();
        w
    }

    #[test]
    fn an_unreachable_pick_leaves_every_idle_miner_without_one_after_one_search() {
        SHORTCUT_OFF.set(false);
        let mut w = yard_with_buried_pick(5);
        assert!(w.free_tool(ItemKind::Pick), "the pick is free");
        SEARCHES.set(0);
        w.assign_tools();
        assert_eq!(SEARCHES.get(), 1, "the first search failed for the rest");
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        assert_eq!(ids.len(), 5);
        for id in ids {
            let c = w.citizens.get(id).unwrap();
            assert!(c.tool.is_none());
            assert_eq!(c.skipped, Some(Skipped::NoPick));
        }
    }

    #[test]
    fn without_the_shortcut_every_miner_searches() {
        SHORTCUT_OFF.set(true);
        let mut w = yard_with_buried_pick(5);
        SEARCHES.set(0);
        w.assign_tools();
        SHORTCUT_OFF.set(false);
        assert_eq!(SEARCHES.get(), 5);
    }

    #[test]
    fn a_pick_reachable_only_from_another_region_is_still_found_there() {
        SHORTCUT_OFF.set(false);
        let mut w = hall();
        for y in 0..16 {
            for z in [Z, Z + 1] {
                w.map.set(
                    Pos::new(20, y, z),
                    crate::Tile::new(material::STONE, crate::Shape::Wall),
                );
            }
        }
        let west = miner(&mut w, 2, 2);
        let east = miner(&mut w, 30, 2);
        let pick = w.make_item(Pos::new(31, 2, Z), ItemKind::Pick, material::STONE, 0, None);
        open_job(&mut w);
        SEARCHES.set(0);
        w.assign_tools();
        assert_eq!(SEARCHES.get(), 2, "the west dead end did not stop the east");
        assert!(w.citizens.get(west).unwrap().tool.is_none());
        assert_eq!(w.citizens.get(west).unwrap().skipped, Some(Skipped::NoPick));
        assert_eq!(
            w.citizens.get(east).unwrap().tool.map(|t| t.item),
            Some(pick)
        );
    }

    #[test]
    fn the_shortcut_changes_no_state() {
        let run = |off: bool| {
            SHORTCUT_OFF.set(off);
            let mut w = yard_with_buried_pick(8);
            for _ in 0..300 {
                w.step();
            }
            SHORTCUT_OFF.set(false);
            w.state_hash()
        };
        assert_eq!(run(false), run(true));
    }

    /// #116: with picks short, a citizen who also cuts wood takes the free
    /// axe instead of skipping every job.
    #[test]
    fn a_pick_shortage_does_not_keep_a_free_axe_from_a_woodcutter() {
        let mut w = hall();
        let all = Labors::MINING.with(Labors::WOODCUTTING);
        let folk: Vec<_> = (0..3).map(|i| citizen(&mut w, 2 + i, 2)).collect();
        for &cid in &folk {
            w.citizens.get_mut(cid).expect("live").labors = all;
        }
        let pick = w.make_item(Pos::new(5, 5, Z), ItemKind::Pick, material::STONE, 0, None);
        let axe = w.make_item(Pos::new(6, 5, Z), ItemKind::Axe, material::STONE, 0, None);
        open_job(&mut w);
        w.trees.insert(
            Pos::new(8, 8, Z),
            crate::world::trees::Tree {
                growth: crate::world::trees::GROWN_AT,
                marked: true,
                feller: None,
            },
        );
        w.assign_tools();
        w.assign_tools();
        let tools: Vec<_> = folk
            .iter()
            .map(|&c| w.citizens.get(c).unwrap().tool.map(|t| t.item))
            .collect();
        assert!(tools.contains(&Some(pick)), "{tools:?}");
        assert!(tools.contains(&Some(axe)), "{tools:?}");
        let idle = folk
            .iter()
            .filter(|&&c| w.citizens.get(c).unwrap().tool.is_none())
            .count();
        assert_eq!(idle, 1, "the third finds no tool left");
    }

    fn marked_tree(w: &mut World) {
        w.map.set(
            Pos::new(8, 8, Z),
            crate::Tile::new(material::SOIL, crate::Shape::Floor),
        );
        w.trees.insert(
            Pos::new(8, 8, Z),
            crate::world::trees::Tree {
                growth: crate::world::trees::GROWN_AT,
                marked: true,
                feller: None,
            },
        );
    }

    /// #137: with a pick for everyone and dig work queued, a free axe was
    /// never fetched, so marked trees stood for ever.
    #[test]
    fn one_of_several_pick_holders_trades_for_an_axe_when_trees_are_marked() {
        let mut w = hall();
        let all = Labors::MINING.with(Labors::WOODCUTTING);
        let folk: Vec<_> = (0..3).map(|i| citizen(&mut w, 2 + i, 2)).collect();
        for &cid in &folk {
            w.citizens.get_mut(cid).expect("live").labors = all;
            w.equip(cid, ItemKind::Pick);
        }
        let axe = w.make_item(Pos::new(6, 5, Z), ItemKind::Axe, material::STONE, 0, None);
        open_job(&mut w);
        marked_tree(&mut w);
        w.assign_tools();
        let axes: Vec<_> = folk
            .iter()
            .filter(|&&c| w.tool_kind(c) == Some(ItemKind::Axe))
            .collect();
        assert_eq!(axes.len(), 1, "one goes for the axe");
        assert_eq!(w.citizens.get(*axes[0]).unwrap().tool.unwrap().item, axe);
        let picks = folk
            .iter()
            .filter(|&&c| w.tool_kind(c) == Some(ItemKind::Pick))
            .count();
        assert_eq!(picks, 2, "the rest keep digging");
    }

    #[test]
    fn pick_holders_keep_their_picks_when_no_axe_is_free() {
        let mut w = hall();
        let all = Labors::MINING.with(Labors::WOODCUTTING);
        let folk: Vec<_> = (0..3).map(|i| citizen(&mut w, 2 + i, 2)).collect();
        for &cid in &folk {
            w.citizens.get_mut(cid).expect("live").labors = all;
            w.equip(cid, ItemKind::Pick);
        }
        open_job(&mut w);
        marked_tree(&mut w);
        w.assign_tools();
        assert!(folk.iter().all(|&c| w.tool_kind(c) == Some(ItemKind::Pick)));
    }

    #[test]
    fn a_lone_pick_holder_keeps_the_pick_while_trees_are_marked() {
        let mut w = hall();
        let cid = citizen(&mut w, 2, 2);
        w.citizens.get_mut(cid).expect("live").labors = Labors::MINING.with(Labors::WOODCUTTING);
        w.equip(cid, ItemKind::Pick);
        w.make_item(Pos::new(6, 5, Z), ItemKind::Axe, material::STONE, 0, None);
        open_job(&mut w);
        marked_tree(&mut w);
        w.assign_tools();
        assert_eq!(w.tool_kind(cid), Some(ItemKind::Pick));
    }

    #[test]
    fn a_marked_tree_is_felled_while_the_dig_queue_is_long() {
        let mut w = hall();
        let all = Labors::MINING.with(Labors::WOODCUTTING);
        for i in 0..4 {
            let cid = citizen(&mut w, 2 + i, 2);
            w.citizens.get_mut(cid).expect("live").labors = all;
            w.make_item(
                Pos::new(3 + i, 5, Z),
                ItemKind::Pick,
                material::STONE,
                0,
                None,
            );
        }
        w.make_item(Pos::new(9, 5, Z), ItemKind::Axe, material::STONE, 0, None);
        w.submit(Command::Designate {
            area: Area::new(Pos::new(10, 0, Z), Pos::new(39, 15, Z)),
            order: DigOrder::new(DigKind::Channel),
        });
        w.apply_pending();
        marked_tree(&mut w);
        for _ in 0..crate::YEAR_TICKS / 4 {
            w.step();
            if w.trees.is_empty() {
                break;
            }
        }
        assert!(w.trees.is_empty(), "felled within a season");
        assert!(w.open_jobs() > 100, "while the dig queue was still long");
    }

    #[test]
    fn a_citizen_keeps_the_axe_in_hand_while_pick_work_waits() {
        let mut w = hall();
        let cid = citizen(&mut w, 2, 2);
        w.citizens.get_mut(cid).expect("live").labors = Labors::MINING.with(Labors::WOODCUTTING);
        w.equip(cid, ItemKind::Axe);
        w.make_item(Pos::new(5, 5, Z), ItemKind::Pick, material::STONE, 0, None);
        open_job(&mut w);
        w.trees.insert(
            Pos::new(8, 8, Z),
            crate::world::trees::Tree {
                growth: crate::world::trees::GROWN_AT,
                marked: true,
                feller: None,
            },
        );
        w.assign_tools();
        assert_eq!(w.tool_kind(cid), Some(ItemKind::Axe));
    }
}
