//! Picks and axes. Mining needs a pick in hand and felling an axe. An
//! idle miner or woodcutter fetches the nearest free one and keeps it
//! while that labor stays on: nobody else may take it, and hauling leaves
//! it be. With the labor off, or when they leave or die, it goes back to
//! a stockpile, or lies where they fell. With none free, the work is
//! skipped and the citizen says why.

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
            ItemKind::Pick => self.open_jobs() > 0,
            _ => self.trees.values().any(|t| t.marked && t.feller.is_none()),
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
        let free = TOOLS.map(|(kind, ..)| self.free_tool(kind));
        let work = TOOLS.map(|(kind, ..)| self.tool_work(kind));
        let mut dead: [Vec<u32>; 2] = Default::default();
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
            let want = TOOLS.iter().enumerate().find(|&(n, &(_, labor, _))| {
                work[n] && self.takes(self.citizens.get(cid).expect("live"), labor)
            });
            let Some((n, &(kind, _, why))) = want else {
                self.citizens.get_mut(cid).expect("live").skipped = None;
                continue;
            };
            if held == Some(kind) {
                self.citizens.get_mut(cid).expect("live").skipped = None;
                continue;
            }
            if !free[n] {
                self.citizens.get_mut(cid).expect("live").skipped = Some(why);
                continue;
            }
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
