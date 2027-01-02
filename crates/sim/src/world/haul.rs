//! Bulk goods on the ground, floor stockpiles and hauling.
//!
//! Goods are quantities of one material per tile, not items (see
//! `items.rs` for those). A haul is
//! owned by the citizen doing it. It reserves the amount it will take at
//! the source and the room it will fill at the stockpile, so two haulers
//! never plan on the same units or the same space.

use std::collections::{BTreeMap, BTreeSet};

use super::belts::{WAREHOUSE_TOP, warehouse_in};
use super::stores::{StoreBin, room};
use super::{Citizen, CitizenId, World};
use crate::{Area, Event, Labors, MaterialId, Pos, ZoneKind, material as m};

/// Units a citizen carries in one trip.
pub const CARRY: u16 = 10;
/// Units one stockpile tile holds.
pub const STOCKPILE_CAPACITY: u16 = 40;
/// Trips one assignment pass hands out. When a lot of goods appear at
/// once, the rest wait for the next pass rather than spike one tick.
pub const HAUL_TRIPS_PER_PASS: usize = 12;
/// Further piles a hauler with a light load picks up on the way.
pub const GATHER: usize = 3;
/// How far, in tiles either way on the same level, those piles may lie
/// from the first. Close enough that the walk between them is short.
pub const GATHER_REACH: i32 = 3;
/// Tidying trips one assignment pass hands out to idle haulers.
pub const TIDY_TRIPS_PER_PASS: usize = 4;
/// How far apart, in tiles either way, two stacks may lie and still be
/// merged: the same stockpile, not one across the map.
pub const TIDY_REACH: i32 = 12;

/// Bulk goods of one material lying on a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pile {
    pub material: MaterialId,
    pub amount: u16,
    /// Units a hauler has claimed and will pick up.
    pub reserved: u16,
    /// Units haulers are bringing here.
    pub incoming: u16,
    /// Rot passes since the oldest goods here were laid down.
    pub age: u16,
}

impl Pile {
    pub(super) fn idle(&self) -> bool {
        self.amount == 0 && self.reserved == 0 && self.incoming == 0
    }

    pub(super) fn accepts(&self, material: MaterialId) -> bool {
        self.material == material || self.idle()
    }
}

/// Idle citizens with one labor, by tile and by region, for one
/// assignment pass.
pub(super) struct Waiting {
    at: BTreeMap<Pos, Vec<CitizenId>>,
    /// Citizens left per region label. A search for one in a region with
    /// none left would cover the whole region for nothing.
    left: Vec<u32>,
}

impl Waiting {
    pub(super) fn is_empty(&self) -> bool {
        self.at.is_empty()
    }

    pub(super) fn any_in(&self, region: u32) -> bool {
        self.left[region as usize] > 0
    }

    pub(super) fn holds(&self, at: Pos, cid: CitizenId) -> bool {
        self.at.get(&at).is_some_and(|ids| ids.contains(&cid))
    }

    fn left_in(&self, region: u32) -> usize {
        self.left[region as usize] as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Haul {
    /// The next pile to pick up from, while not yet carrying.
    pub from: Pos,
    pub to: Pos,
    pub material: MaterialId,
    /// Units bound for `to`, all of them in hand once carrying.
    pub amount: u16,
    /// Units reserved at `from`.
    pub take: u16,
    /// Units already in hand from earlier piles.
    pub held: u16,
    /// Piles to pick up from after `from`, in order, with the units
    /// reserved at each.
    pub stops: [Option<(Pos, u16)>; GATHER],
    /// Picked up and on the way to `to`.
    pub carrying: bool,
}

impl Haul {
    /// A haul from one pile.
    pub fn single(from: Pos, to: Pos, material: MaterialId, amount: u16) -> Haul {
        Haul {
            from,
            to,
            material,
            amount,
            take: amount,
            held: 0,
            stops: [None; GATHER],
            carrying: false,
        }
    }

    /// The piles this haul still has units reserved at.
    pub fn pickups(&self) -> impl Iterator<Item = (Pos, u16)> + '_ {
        let first = (!self.carrying).then_some((self.from, self.take));
        first
            .into_iter()
            .chain(self.stops.iter().flatten().copied())
    }

    pub fn touches(&self, p: Pos) -> bool {
        self.to == p || self.pickups().any(|(q, _)| q == p)
    }
}

impl World {
    pub fn piles(&self) -> &std::collections::BTreeMap<Pos, Pile> {
        &self.piles
    }

    pub fn stockpile(&self) -> &std::collections::BTreeSet<Pos> {
        &self.stockpile
    }

    /// Changes whenever goods or stockpiles change, so clients know when
    /// to redraw.
    pub fn goods_version(&self) -> u64 {
        self.goods_version
    }

    /// Units on the ground outside stockpiles.
    pub fn loose_goods(&self) -> u32 {
        self.piles
            .iter()
            .filter(|(p, _)| !self.stockpile.contains(p))
            .map(|(_, pile)| u32::from(pile.amount))
            .sum()
    }

    /// Adds goods to the pile at `p`. Fails when a different material
    /// already lies or is expected there.
    pub(super) fn add_goods(&mut self, p: Pos, material: MaterialId, amount: u16) -> bool {
        if amount == 0 {
            return true;
        }
        let pile = self.piles.entry(p).or_insert(Pile {
            material,
            amount: 0,
            reserved: 0,
            incoming: 0,
            age: 0,
        });
        if !pile.accepts(material) {
            return false;
        }
        pile.material = material;
        pile.amount = pile.amount.saturating_add(amount);
        self.goods_version += 1;
        true
    }

    /// Adds goods at `p`, or at the nearest walkable tile that takes them.
    /// Goods with nowhere to go are lost.
    pub(super) fn drop_goods(&mut self, p: Pos, material: MaterialId, amount: u16) {
        if self.map.walkable(p)
            && room!(self).takes(p, material)
            && self.add_goods(p, material, amount)
        {
            return;
        }
        let mut path = std::mem::take(&mut self.scratch_path);
        let room = room!(self);
        // The search starts on `p` itself, which has just failed.
        let found = self.search.best(&self.map, p, &mut path, 0, |q| {
            (q != p && room.takes(q, material)).then_some((0, ()))
        });
        self.scratch_path = path;
        if let Some((q, _)) = found {
            self.add_goods(q, material, amount);
        }
    }

    pub(super) fn prune(&mut self, p: Pos) {
        if self.piles.get(&p).is_some_and(Pile::idle) {
            self.piles.remove(&p);
        }
    }

    pub(super) fn set_stockpile(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let changed = if on {
                self.map
                    .get(p)
                    .is_some_and(|t| t.walkable() && t.revealed())
                    && !self.farms.contains_key(&p)
                    && !self.planned_farms.contains(&p)
                    && self.stockpile.insert(p)
            } else {
                self.stockpile.remove(&p)
            };
            if changed {
                self.goods_version += 1;
                if on {
                    self.order_mark(p);
                } else {
                    self.store_wants.remove(&p);
                    self.free_bin(p);
                }
            }
        }
        if !on {
            self.release_hauls(|h| area.contains(h.to));
            self.release_carries(|_, k| area.contains(k.to));
            self.prune_links();
        }
    }

    /// Drops every haul that `affected` picks out. Carried goods go down
    /// where the hauler stands.
    pub(super) fn release_hauls(&mut self, affected: impl Fn(&Haul) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.haul.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_haul(cid);
        }
    }

    /// Ends a citizen's haul, releasing its reservations.
    pub(super) fn drop_haul(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(haul) = citizen.haul.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        if let Some(dest) = self.piles.get_mut(&haul.to) {
            dest.incoming -= haul.amount;
        }
        self.prune(haul.to);
        for (p, n) in haul.pickups() {
            if let Some(src) = self.piles.get_mut(&p) {
                src.reserved -= n;
            }
            self.prune(p);
        }
        let held = if haul.carrying {
            haul.amount
        } else {
            haul.held
        };
        self.drop_goods(at, haul.material, held);
        self.goods_version += 1;
    }

    /// Moves the goods and items on `p` to `to`, cancelling hauls that
    /// touch `p`.
    /// Used when the tile under them disappears.
    pub(super) fn displace_goods(&mut self, p: Pos, to: Pos) {
        self.release_hauls(|h| h.touches(p));
        self.release_builds(|b| b.fetch.is_some_and(|f| !f.carrying && f.from == p));
        self.release_crafts(|c| c.fetch.is_some_and(|f| !f.carrying && f.from == p));
        self.release_farms(|f| f.seed.is_some_and(|s| !s.carrying && s.from == p));
        let bin = self.store_bins.remove(&p);
        if self.stockpile.remove(&p) {
            self.goods_version += 1;
            self.store_wants.remove(&p);
            self.prune_links();
        }
        if let Some(pile) = self.piles.remove(&p) {
            self.goods_version += 1;
            if bin.is_some() {
                self.tip_out(to, pile);
            } else {
                self.drop_goods(to, pile.material, pile.amount);
            }
        }
        self.displace_items(p, to);
        self.displace_remains(p, to);
        if let Some(bin) = bin {
            self.place_item(bin, to);
        }
    }

    /// Fallen fruit is carried off only from the Gather zone; outside it,
    /// or with no zone, it stays and rots. Other goods go from anywhere.
    fn may_haul(&self, p: Pos, material: MaterialId) -> bool {
        !super::hunt::FRUIT.contains(&material) || self.gather_zone.contains(&p)
    }

    /// Gives idle haulers hauls. Each loose pile with unclaimed goods
    /// looks for a stockpile tile with room, then for its nearest idle
    /// hauler, so one search per trip is short however many haulers
    /// wait, and the long search to a stockpile is shared by every trip
    /// from the same pile.
    pub(super) fn assign_hauls(&mut self) {
        if self.stockpile.is_empty() || self.piles.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::HAULING);
        if waiting.is_empty() {
            return;
        }
        // An empty stockpile tile takes any material, a used one only its
        // own while it has room. Knowing this up front spares a search of
        // a whole region to learn its stockpiles are full.
        let mut takes_any = vec![false; self.reach.labels()];
        let mut takes: BTreeSet<(u32, MaterialId)> = BTreeSet::new();
        // Coins stored before there was a vault are carried into it.
        let vault = if self.piles.values().any(|p| m::is_coins(p.material)) {
            self.vault_tiles()
        } else {
            BTreeSet::new()
        };
        let to_vault = |p: &Pos, pile: &Pile| {
            m::is_coins(pile.material) && !vault.is_empty() && !vault.contains(p)
        };
        let mut takes_kind: BTreeSet<(u32, StoreBin)> = BTreeSet::new();
        let left = room!(self);
        for &p in &self.stockpile {
            let begun = self.piles.get(&p).filter(|pile| !pile.idle());
            if begun.is_some_and(|q| left.goods_over(p, q.material, q.amount + q.incoming) == 0) {
                continue;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            match (begun, left.bin(p)) {
                (Some(pile), _) => {
                    takes.insert((region, pile.material));
                }
                (None, None) => takes_any[region as usize] = true,
                (None, Some(bin)) if self.items_at(p).is_empty() => {
                    takes_kind.insert((region, bin));
                }
                (None, Some(_)) => {}
            }
        }
        let has_room = |region: u32, material| {
            takes_any[region as usize]
                || takes.contains(&(region, material))
                || takes_kind.contains(&(region, StoreBin::for_goods(material)))
        };
        let sources: Vec<Pos> = self
            .piles
            .iter()
            .filter(|&(p, pile)| {
                pile.amount > pile.reserved
                    && (!self.stockpile.contains(p) || to_vault(p, pile))
                    && self.may_haul(*p, pile.material)
            })
            .map(|(&p, _)| p)
            .filter(|&p| {
                self.reach
                    .region(&self.map, p)
                    .is_some_and(|r| waiting.any_in(r))
            })
            .collect();
        let mut no_room: Vec<(u32, MaterialId)> = Vec::new();
        let mut trips = 0;
        // Start each pass at a different pile, so the trip budget does
        // not always favour the same corner of the map.
        let first = (self.tick / super::ASSIGN_PERIOD) as usize % sources.len().max(1);
        let order = || sources[first..].iter().chain(&sources[..first]).copied();
        // A pile nobody may haul is still searched while a later one of its
        // kind can be hauled: finding no room for it bars that one too.
        let last: BTreeMap<(u32, MaterialId), usize> = order()
            .enumerate()
            .filter_map(|(i, from)| {
                let region = self.reach.region(&self.map, from)?;
                let hauled = self.gives_to(from).is_none()
                    && !self.stockpile.contains(&from)
                    && self.may_take(from, region, &waiting);
                hauled.then(|| ((region, self.piles[&from].material), i))
            })
            .collect();
        for (i, from) in order().enumerate() {
            let material = self.piles[&from].material;
            let region = self.reach.region(&self.map, from).expect("walkable");
            // Products bound for linked tiles do not tell whether the
            // rest of the region has room.
            let only = if self.stockpile.contains(&from) {
                Some(vault.clone())
            } else {
                self.gives_to(from).cloned()
            };
            let room = match &only {
                Some(to) => self.room_in(to, material, region),
                None => has_room(region, material) && !no_room.contains(&(region, material)),
            };
            if !room || !waiting.any_in(region) {
                continue;
            }
            if !self.may_take(from, region, &waiting)
                && (only.is_some() || last.get(&(region, material)).is_none_or(|&l| l <= i))
            {
                continue;
            }
            let pile = self.piles[&from];
            // Gathered into an earlier trip this pass.
            if pile.amount == pile.reserved {
                continue;
            }
            let most = (HAUL_TRIPS_PER_PASS - trips).min(waiting.left_in(region));
            let (plan, full) = self.plan_trips(
                from,
                material,
                pile.amount - pile.reserved,
                most,
                only.as_ref(),
            );
            if full && only.is_none() {
                no_room.push((region, material));
            }
            let haulers = self.nearest_waiting(from, plan.len(), &mut waiting);
            for ((to, amount), (cid, path)) in plan.into_iter().zip(haulers) {
                trips += 1;
                let mut haul = Haul::single(from, to, material, amount);
                if only.is_none() {
                    self.gather(&mut haul, region);
                }
                self.begin_haul(cid, path, haul);
            }
            if waiting.is_empty() || trips == HAUL_TRIPS_PER_PASS {
                break;
            }
        }
        if trips < HAUL_TRIPS_PER_PASS {
            self.tidy_stacks(&mut waiting);
        }
    }

    /// Idle haulers with nothing to carry merge part-filled stacks of one
    /// material on one level of a store, the smallest onto the largest
    /// that takes it whole, so a tile empties for other goods. A stack
    /// only ever grows by this, and boxed goods never leave their box for
    /// the open floor, so no pair moves back and forth. Runs on
    /// the hauling pass only, over the part-filled tiles, a few trips at
    /// most.
    fn tidy_stacks(&mut self, waiting: &mut Waiting) {
        let warehouses = self.has_warehouse();
        // By region, store level, material and height.
        let mut groups: BTreeMap<_, Vec<(bool, u16, Pos)>> = BTreeMap::new();
        for &p in &self.stockpile {
            let Some(pile) = self.piles.get(&p) else {
                continue;
            };
            // Empty and full stacks need no tidying: a tile with goods
            // and no claims is the only kind a haul can move or fill.
            if pile.reserved != 0 || pile.incoming != 0 {
                continue;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let level = if warehouses {
                warehouse_in(&self.zones, p).map_or(1, |z| z.priority)
            } else {
                1
            };
            // Coins in a vault are not merged onto a stack outside it.
            let safe = m::is_coins(pile.material) && self.in_vault(p);
            groups
                .entry((region, level, pile.material, p.z, safe))
                .or_default()
                .push((self.store_bins.contains_key(&p), pile.amount, p));
        }
        let mut trips = 0;
        for stacks in groups.values_mut() {
            stacks.sort_unstable();
            let Some(&(_, small, from)) = stacks.first() else {
                continue;
            };
            let material = self.piles[&from].material;
            let left = room!(self);
            let Some(&(.., to)) = stacks.iter().skip(1).rev().find(|&&(_, n, q)| {
                (q.x - from.x).abs().max((q.y - from.y).abs()) <= TIDY_REACH
                    && small <= left.goods_over(q, material, n)
            }) else {
                continue;
            };
            let Some((cid, path)) = self.nearest_waiting(from, 1, waiting).pop() else {
                continue;
            };
            self.begin_haul(
                cid,
                path,
                Haul::single(from, to, material, small.min(CARRY)),
            );
            trips += 1;
            if trips == TIDY_TRIPS_PER_PASS {
                break;
            }
        }
    }

    /// Hands `haul` to a citizen: reserves the goods at the sources and
    /// the room at the stockpile tile.
    pub(super) fn begin_haul(&mut self, cid: CitizenId, path: Vec<Pos>, haul: Haul) {
        let material = haul.material;
        let mut age = 0;
        for (p, n) in haul.pickups() {
            let source = self.piles.get_mut(&p).expect("source");
            source.reserved += n;
            age = age.max(source.age);
        }
        let pile = self.piles.entry(haul.to).or_insert(Pile {
            material,
            amount: 0,
            reserved: 0,
            incoming: 0,
            age: 0,
        });
        pile.material = material;
        pile.incoming += haul.amount;
        // Goods keep their age when moved, so hauling does not freshen
        // them.
        pile.age = pile.age.max(age);
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.path = path;
        citizen.haul = Some(haul);
    }

    /// Up to `most` trips taking `amount` of `material` from `from`, each
    /// at most a load, to the nearest stockpile tiles with room, nearest
    /// first, from one search. Also whether the search ran out of room in
    /// the region before the goods ran out.
    pub(super) fn plan_trips(
        &mut self,
        from: Pos,
        material: MaterialId,
        mut amount: u16,
        most: usize,
        only: Option<&BTreeSet<Pos>>,
    ) -> (Vec<(Pos, u16)>, bool) {
        let mut plan = Vec::new();
        if most == 0 {
            return (plan, false);
        }
        let mut path = std::mem::take(&mut self.scratch_path);
        let (piles, stockpile, zones) = (&self.piles, &self.stockpile, &self.zones);
        let left_on = room!(self);
        // Warehouses are filled in order of priority, plain stockpiles
        // counting as 1; without any, one search serves.
        // A level no warehouse could take the goods at is not searched: its
        // search would only flood the region to find nothing.
        let warehouses = self.has_warehouse();
        let mut open = Vec::new();
        let levels: &[Option<u8>] = if warehouses {
            for level in [WAREHOUSE_TOP, 1, 0] {
                if level == 1
                    || zones.iter().any(|(_, z)| {
                        z.kind == ZoneKind::Warehouse
                            && z.priority == level
                            && z.filter
                                .is_none_or(|f| crate::material::matches(f, material))
                    })
                {
                    open.push(Some(level));
                }
            }
            &open
        } else {
            &[None]
        };
        let mut full = true;
        // Goods lying in a district go to its own stores first, then to
        // any store.
        // Coins go to a vault first, if there is one.
        let vault = (only.is_none() && m::is_coins(material))
            .then(|| self.vault_tiles())
            .filter(|v| !v.is_empty());
        let home = if vault.is_some() {
            vault.as_ref()
        } else if only.is_none() {
            self.burrows
                .values()
                .find(|b| b.tiles.contains(&from))
                .map(|b| &b.tiles)
        } else {
            None
        };
        let passes: &[Option<bool>] = if home.is_some() {
            &[Some(true), Some(false)]
        } else {
            &[None]
        };
        let region = self.reach.region(&self.map, from);
        // Room the stockpile tile `p` offers this pass and level, 0 if it
        // is not one to fill now.
        let room_at = |p: Pos, pass: Option<bool>, level: Option<u8>| -> u16 {
            if only.is_some_and(|o| !o.contains(&p)) {
                return 0;
            }
            if let (Some(inside), Some(tiles)) = (pass, home)
                && tiles.contains(&p) != inside
            {
                return 0;
            }
            let store = if warehouses {
                warehouse_in(zones, p)
            } else {
                None
            };
            if level.is_some_and(|l| l != store.map_or(1, |z| z.priority))
                || store
                    .and_then(|z| z.filter)
                    .is_some_and(|f| !crate::material::matches(f, material))
            {
                return 0;
            }
            left_on.goods(p, material)
        };
        // How late a tile is filled: boxes first, and a tile already
        // holding this material before an empty one.
        let turn = |p: Pos| {
            let begun = piles.get(&p).is_some_and(|q| q.material == material);
            2 * usize::from(!left_on.bins.contains_key(&p)) + usize::from(!begun)
        };
        'passes: for &pass in passes {
            for &level in levels {
                // Counting the tiles with room in the region lets a search
                // skip a region with none, and stop once it has seen the
                // last of them, instead of covering the whole region.
                let mut unseen = [0; 4];
                let mut offers: Vec<(Pos, u16, usize)> = Vec::new();
                for &p in stockpile {
                    if self.reach.region(&self.map, p) != region {
                        continue;
                    }
                    let room = room_at(p, pass, level);
                    if room > 0 {
                        let turn = turn(p);
                        unseen[turn] += 1;
                        offers.push((p, room, turn));
                    }
                }
                let mut left = offers.len();
                if left == 0 {
                    continue;
                }
                // Tiles met before the last one of an earlier turn wait
                // here, nearest first, so goods top up part-filled stacks
                // before they start a new tile.
                let mut spare: [Vec<(Pos, u16)>; 4] = Default::default();
                let mut drained = false;
                let fill = |p: Pos, mut room: u16, amount: &mut u16, plan: &mut Vec<_>| {
                    while room > 0 && *amount > 0 && plan.len() < most {
                        let load = (*amount).min(room).min(CARRY);
                        plan.push((p, load));
                        (room, *amount) = (room - load, *amount - load);
                    }
                };
                let done = self.search.best(&self.map, from, &mut path, 0, |p| {
                    let i = offers.binary_search_by_key(&p, |o| o.0).ok()?;
                    let (_, room, turn) = offers[i];
                    left -= 1;
                    unseen[turn] -= 1;
                    spare[turn].push((p, room));
                    for (unseen, spare) in unseen.iter().zip(&mut spare) {
                        for (q, room) in std::mem::take(spare) {
                            fill(q, room, &mut amount, &mut plan);
                        }
                        if *unseen > 0 {
                            break;
                        }
                    }
                    if amount == 0 || plan.len() == most {
                        return Some((0, ()));
                    }
                    drained = left == 0;
                    drained.then_some((0, ()))
                });
                let done = done.filter(|_| !drained || amount == 0 || plan.len() == most);
                if pass != Some(true) {
                    full &= done.is_none();
                }
                if done.is_some() {
                    break 'passes;
                }
            }
        }
        self.scratch_path = path;
        (plan, full)
    }

    /// Tops up a light load from piles of the same material close to
    /// its first, nearest first, as far as a load and the room at its
    /// stockpile tile allow. Looks the tiles up directly, so it costs no
    /// search; the short walks between piles are found on the way.
    fn gather(&self, haul: &mut Haul, region: u32) {
        let room = room!(self).goods(haul.to, haul.material);
        let mut most = CARRY.min(room).saturating_sub(haul.amount);
        if most == 0 {
            return;
        }
        let from = haul.from;
        let mut near: Vec<(i32, Pos, u16)> = Vec::new();
        for dy in -GATHER_REACH..=GATHER_REACH {
            for dx in -GATHER_REACH..=GATHER_REACH {
                let q = from.offset(dx, dy, 0);
                let Some(pile) = self.piles.get(&q) else {
                    continue;
                };
                let free = pile.amount - pile.reserved;
                if q != from
                    && free > 0
                    && pile.material == haul.material
                    && !self.stockpile.contains(&q)
                    && self.may_haul(q, pile.material)
                    && self.gives_to(q).is_none()
                    && self.reach.region(&self.map, q) == Some(region)
                {
                    near.push((dx.abs().max(dy.abs()), q, free));
                }
            }
        }
        near.sort_unstable();
        for (stop, (_, q, free)) in haul.stops.iter_mut().zip(near) {
            if most == 0 {
                break;
            }
            let n = free.min(most);
            *stop = Some((q, n));
            haul.amount += n;
            most -= n;
        }
    }

    /// Whether one of `tiles` in `region` has room for `material`.
    fn room_in(&self, tiles: &BTreeSet<Pos>, material: MaterialId, region: u32) -> bool {
        tiles.iter().any(|&p| {
            room!(self).goods(p, material) > 0 && self.reach.region(&self.map, p) == Some(region)
        })
    }

    pub(super) fn waiting(&self, labor: Labors) -> Waiting {
        let outdoors = [Labors::WOODCUTTING, Labors::HUNTING, Labors::TAMING];
        self.waiting_where(|cid, c| {
            self.takes(c, labor) && !(outdoors.contains(&labor) && self.sheltered(cid))
        })
    }

    /// Idle citizens `fit` accepts, by tile and region.
    pub(super) fn waiting_where(&self, fit: impl Fn(CitizenId, &Citizen) -> bool) -> Waiting {
        let mut waiting = Waiting {
            at: BTreeMap::new(),
            left: vec![0; self.reach.labels()],
        };
        for (cid, c) in self.citizens.iter() {
            if c.idle()
                && fit(cid, c)
                && let Some(r) = self.reach.region(&self.map, c.pos)
            {
                waiting.at.entry(c.pos).or_default().push(cid);
                waiting.left[r as usize] += 1;
            }
        }
        waiting
    }

    /// Takes up to `n` waiting citizens nearest to `pile` off `waiting`,
    /// nearest first, with their paths to it, from one search. Steps are
    /// symmetric, so the search runs from the pile and each path is
    /// turned around.
    pub(super) fn nearest_waiting(
        &mut self,
        pile: Pos,
        n: usize,
        waiting: &mut Waiting,
    ) -> Vec<(CitizenId, Vec<Pos>)> {
        let Some(region) = self.reach.region(&self.map, pile) else {
            return Vec::new();
        };
        let n = n.min(waiting.left_in(region));
        self.take_nearest(pile, pile, region, n, waiting, |_, _| true)
    }

    /// Like [`World::nearest_waiting`], for work at `spot` that the
    /// citizens meet at `pile`.
    pub(super) fn nearest_waiting_for(
        &mut self,
        spot: Pos,
        pile: Pos,
        waiting: &mut Waiting,
    ) -> Option<(CitizenId, Vec<Pos>)> {
        let region = self.reach.region(&self.map, pile)?;
        let n = 1.min(waiting.left_in(region));
        self.take_nearest(spot, pile, region, n, waiting, |_, _| true)
            .pop()
    }

    /// The waiting citizen `fit` accepts nearest to `pile`, taken off
    /// `waiting`, with their path to it. Callers check one of them waits
    /// in the pile's region first, or the search covers all of it.
    pub(super) fn nearest_fit(
        &mut self,
        spot: Pos,
        pile: Pos,
        waiting: &mut Waiting,
        fit: impl Fn(CitizenId, &Citizen) -> bool,
    ) -> Option<(CitizenId, Vec<Pos>)> {
        let region = self.reach.region(&self.map, pile)?;
        self.take_nearest(spot, pile, region, 1, waiting, fit).pop()
    }

    /// Whether any citizen waiting in `region` may work at `spot` and passes
    /// `keep`. When none does, a search from the pile would cover the whole
    /// region and find nobody, so callers skip it.
    pub(super) fn anyone_fits(
        &self,
        spot: Pos,
        region: u32,
        waiting: &Waiting,
        keep: &impl Fn(CitizenId, &Citizen) -> bool,
    ) -> bool {
        waiting.at.iter().any(|(&p, ids)| {
            self.reach.region(&self.map, p) == Some(region)
                && ids.iter().any(|&id| {
                    self.citizens.get(id).is_some_and(|c| {
                        self.alert.may_work(id, c, &self.burrows, spot) && keep(id, c)
                    })
                })
        })
    }

    /// Whether anyone waiting in `region` may work at `spot`.
    pub(super) fn may_take(&self, spot: Pos, region: u32, waiting: &Waiting) -> bool {
        self.anyone_fits(spot, region, waiting, &|_, _| true)
    }

    /// Whether anyone waiting, in any region, may work at `spot`.
    pub(super) fn may_be_taken(&self, spot: Pos, waiting: &Waiting) -> bool {
        waiting.at.values().flatten().any(|&id| {
            self.citizens
                .get(id)
                .is_some_and(|c| self.alert.may_work(id, c, &self.burrows, spot))
        })
    }

    /// `spot` is where the work is, which a burrow must hold; `pile` is
    /// where the citizens are sent first.
    fn take_nearest(
        &mut self,
        spot: Pos,
        pile: Pos,
        region: u32,
        n: usize,
        waiting: &mut Waiting,
        keep: impl Fn(CitizenId, &Citizen) -> bool,
    ) -> Vec<(CitizenId, Vec<Pos>)> {
        if n == 0 || !self.anyone_fits(spot, region, waiting, &keep) {
            return Vec::new();
        }
        let mut back = std::mem::take(&mut self.scratch_path);
        let mut taken: Vec<(CitizenId, Pos)> = Vec::new();
        let at = &mut waiting.at;
        let (citizens, burrows, alert) = (&self.citizens, &self.burrows, &self.alert);
        self.search.best(&self.map, pile, &mut back, 0, |p| {
            let here = at.get_mut(&p)?;
            let mut i = 0;
            while i < here.len() && taken.len() < n {
                let free = citizens
                    .get(here[i])
                    .is_some_and(|c| alert.may_work(here[i], c, burrows, spot) && keep(here[i], c));
                if free {
                    taken.push((here.remove(i), p));
                } else {
                    i += 1;
                }
            }
            if here.is_empty() {
                at.remove(&p);
            }
            (taken.len() == n).then_some((0, ()))
        });
        waiting.left[region as usize] -= taken.len() as u32;
        let out = taken
            .into_iter()
            .map(|(cid, from)| {
                self.search.path_to(&self.map, from, &mut back);
                (cid, walk_back(pile, &back))
            })
            .collect();
        self.scratch_path = back;
        out
    }
}

/// A citizen's path to `pile` from `back`, the path the other way: `back`
/// runs from their tile to the step next to the pile, and they want the
/// pile first and their own tile left out.
fn walk_back(pile: Pos, back: &[Pos]) -> Vec<Pos> {
    let mut path: Vec<Pos> = back.iter().skip(1).rev().copied().collect();
    if !back.is_empty() {
        path.insert(0, pile);
    }
    path
}

impl World {
    /// Picks up or delivers for a hauler who has reached the end of a path.
    pub(super) fn work_haul(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, haul) = (citizen.pos, citizen.haul.expect("called for haulers"));
        if !haul.carrying {
            if at != haul.from {
                self.drop_haul(cid);
                return;
            }
            let src = self.piles.get_mut(&haul.from).expect("reserved piles stay");
            src.amount -= haul.take;
            src.reserved -= haul.take;
            self.prune(haul.from);
            self.goods_version += 1;
            let mut next = haul;
            next.held += haul.take;
            match haul.stops[0] {
                Some((p, n)) => {
                    next.from = p;
                    next.take = n;
                    next.stops.rotate_left(1);
                    next.stops[GATHER - 1] = None;
                }
                None => {
                    next.take = 0;
                    next.carrying = true;
                }
            }
            if next.carrying && (self.lay_on_belt(cid, &next) || self.lay_on_cart(cid, &next)) {
                let citizen = self.citizens.get_mut(cid).expect("live");
                citizen.path.clear();
                citizen.haul = None;
                return;
            }
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let to = if next.carrying { next.to } else { next.from };
            let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.haul = Some(next);
            if found.is_none() {
                self.drop_haul(cid);
            }
        } else if at == haul.to {
            let dest = self.piles.get_mut(&haul.to).expect("expected piles stay");
            dest.amount += haul.amount;
            dest.incoming -= haul.amount;
            self.goods_version += 1;
            self.citizens.get_mut(cid).expect("live").haul = None;
            self.events.push(Event::Hauled {
                to: haul.to,
                material: haul.material,
                amount: haul.amount,
            });
        } else {
            self.drop_haul(cid);
        }
    }

    /// Checks pile reservations against the hauls that hold them.
    pub(super) fn goods_consistent(&self) -> Result<(), Pos> {
        let mut expect: std::collections::BTreeMap<Pos, (u16, u16)> = Default::default();
        for (_, c) in self.citizens.iter() {
            let Some(h) = c.haul else { continue };
            if c.job.is_some() || h.amount == 0 {
                return Err(c.pos);
            }
            let picking: u16 = h.pickups().map(|(_, n)| n).sum();
            let in_hand = if h.carrying { h.amount } else { h.held };
            if in_hand + picking != h.amount
                || (h.carrying && (h.held != h.amount || h.stops.iter().any(Option::is_some)))
            {
                return Err(c.pos);
            }
            for (p, n) in h.pickups() {
                expect.entry(p).or_default().0 += n;
                if self.piles.get(&p).is_none_or(|q| q.material != h.material) {
                    return Err(p);
                }
            }
            expect.entry(h.to).or_default().1 += h.amount;
            if c.build.is_some() {
                return Err(c.pos);
            }
            if self
                .piles
                .get(&h.to)
                .is_none_or(|p| p.material != h.material)
            {
                return Err(h.to);
            }
        }
        for (_, c) in self.citizens.iter() {
            let Some(f) = c
                .build
                .and_then(|b| b.fetch)
                .or(c.craft.and_then(|c| c.fetch))
                .or(c.farm.and_then(|f| f.seed))
            else {
                continue;
            };
            if !f.carrying {
                expect.entry(f.from).or_default().0 += f.amount;
                if self
                    .piles
                    .get(&f.from)
                    .is_none_or(|p| p.material != f.material)
                {
                    return Err(f.from);
                }
            }
        }
        for (_, c) in self.citizens.iter() {
            let Some(k) = c.crew else { continue };
            // A loader waiting by a ballista holds no pile.
            let waiting = k.role == super::engines::CrewRole::Waiting;
            if !k.carrying && k.item.is_none() && !waiting {
                expect.entry(k.from).or_default().0 += super::engines::reserve_of(k.role);
            }
        }
        for (&p, pile) in &self.piles {
            let (reserved, incoming) = expect.get(&p).copied().unwrap_or_default();
            if pile.idle()
                || pile.reserved > pile.amount
                || (pile.reserved, pile.incoming) != (reserved, incoming)
                || !self.map.walkable(p)
            {
                return Err(p);
            }
        }
        if let Some(&p) = expect.keys().find(|p| !self.piles.contains_key(p)) {
            return Err(p);
        }
        if let Some(&p) = self.stockpile.iter().find(|&&p| !self.map.walkable(p)) {
            return Err(p);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{self, Z};
    use crate::{ASSIGN_PERIOD, Area, Command, Furniture, Shape, Tile, material};

    /// A hall with a burrow over the east end and a citizen at `home`.
    fn walled_in_waiter(home: Pos) -> (World, CitizenId) {
        let mut w = testkit::hall();
        let cid = w.add_citizen(home, None);
        w.submit(Command::AddBurrow);
        w.submit(Command::PaintBurrow {
            burrow: 0,
            area: Area::new(Pos::new(30, 0, Z), Pos::new(39, 15, Z)),
            on: true,
        });
        w.apply_pending();
        w.record_searches(true);
        (w, cid)
    }

    fn search_runs(w: &mut World) -> usize {
        w.take_search_visits().len()
    }

    #[test]
    fn nobody_waiting_who_may_work_there_costs_no_search() {
        let (mut w, cid) = walled_in_waiter(Pos::new(2, 2, Z));
        w.submit(Command::AssignBurrow {
            citizen: cid,
            burrow: Some(0),
        });
        w.apply_pending();
        let mut waiting = w.waiting_where(|_, _| true);
        let spot = Pos::new(10, 10, Z);
        assert!(w.nearest_waiting_for(spot, spot, &mut waiting).is_none());
        assert_eq!(search_runs(&mut w), 0);
        assert!(waiting.holds(Pos::new(2, 2, Z), cid), "still waiting");
    }

    #[test]
    fn a_waiter_who_may_work_there_is_found_by_a_search() {
        let (mut w, cid) = walled_in_waiter(Pos::new(2, 2, Z));
        let spot = Pos::new(10, 10, Z);
        let mut waiting = w.waiting_where(|_, _| true);
        let (found, path) = w.nearest_waiting_for(spot, spot, &mut waiting).unwrap();
        assert_eq!(found, cid);
        assert_eq!(path.first(), Some(&spot));
        assert_eq!(search_runs(&mut w), 1);

        w.submit(Command::AssignBurrow {
            citizen: cid,
            burrow: Some(0),
        });
        w.apply_pending();
        let mut waiting = w.waiting_where(|_, _| true);
        let inside = Pos::new(32, 4, Z);
        let found = w.nearest_waiting_for(inside, inside, &mut waiting);
        assert_eq!(found.map(|f| f.0), Some(cid), "the burrow holds the spot");
        assert_eq!(search_runs(&mut w), 1);
    }

    #[test]
    fn nobody_the_caller_accepts_costs_no_search() {
        let (mut w, _) = walled_in_waiter(Pos::new(2, 2, Z));
        let spot = Pos::new(10, 10, Z);
        let mut waiting = w.waiting_where(|_, _| true);
        assert!(
            w.nearest_fit(spot, spot, &mut waiting, |_, _| false)
                .is_none()
        );
        assert_eq!(search_runs(&mut w), 0);
        assert!(
            w.nearest_fit(spot, spot, &mut waiting, |_, _| true)
                .is_some()
        );
        assert_eq!(search_runs(&mut w), 1);
    }

    #[test]
    fn one_waiter_who_may_work_there_among_barred_ones_gets_the_search() {
        let (mut w, first) = walled_in_waiter(Pos::new(2, 2, Z));
        let second = w.add_citizen(Pos::new(4, 4, Z), None);
        let free = w.add_citizen(Pos::new(2, 2, Z), None);
        for cid in [first, second] {
            w.submit(Command::AssignBurrow {
                citizen: cid,
                burrow: Some(0),
            });
        }
        w.apply_pending();
        let spot = Pos::new(10, 10, Z);
        let mut waiting = w.waiting_where(|_, _| true);
        let found = w.nearest_waiting_for(spot, spot, &mut waiting);
        assert_eq!(found.map(|f| f.0), Some(free));
        assert_eq!(search_runs(&mut w), 1);
    }

    #[test]
    fn a_waiter_in_another_region_does_not_count() {
        let (mut w, barred) = walled_in_waiter(Pos::new(2, 2, Z));
        for y in 0..16 {
            w.map
                .set(Pos::new(20, y, Z), Tile::new(material::STONE, Shape::Wall));
        }
        w.reach.rebuild(&w.map);
        let free = w.add_citizen(Pos::new(35, 2, Z), None);
        w.submit(Command::AssignBurrow {
            citizen: barred,
            burrow: Some(0),
        });
        w.apply_pending();
        let spot = Pos::new(10, 10, Z);
        let mut waiting = w.waiting_where(|_, _| true);
        assert!(w.nearest_waiting_for(spot, spot, &mut waiting).is_none());
        assert_eq!(search_runs(&mut w), 0);
        assert!(waiting.holds(Pos::new(35, 2, Z), free));
    }

    fn burrow_in(w: &mut World, cid: CitizenId, burrow: u32) {
        w.submit(Command::AssignBurrow {
            citizen: cid,
            burrow: Some(burrow),
        });
        w.apply_pending();
    }

    /// A second waiter who may work only in the far south west corner.
    fn add_bystander(w: &mut World) {
        let cid = w.add_citizen(Pos::new(4, 4, Z), None);
        w.submit(Command::AddBurrow);
        w.submit(Command::PaintBurrow {
            burrow: 1,
            area: Area::new(Pos::new(0, 14, Z), Pos::new(1, 15, Z)),
            on: true,
        });
        burrow_in(w, cid, 1);
    }

    fn lay(w: &mut World, x: i32, amount: u16) -> Pos {
        let p = Pos::new(x, 2, Z);
        assert!(w.add_goods(p, material::STONE, amount));
        p
    }

    #[test]
    fn piles_nobody_may_haul_are_not_searched_for_room() {
        let (mut w, cid) = walled_in_waiter(Pos::new(2, 2, Z));
        burrow_in(&mut w, cid, 0);
        w.stockpile.insert(Pos::new(10, 10, Z));
        for x in [2, 4, 6] {
            lay(&mut w, x, 1);
        }
        w.assign_hauls();
        assert_eq!(search_runs(&mut w), 0);
        assert!(w.citizens.get(cid).unwrap().haul.is_none());
    }

    #[test]
    fn a_pile_nobody_may_haul_still_bars_later_ones_once_the_stores_run_out() {
        let (mut w, cid) = walled_in_waiter(Pos::new(2, 2, Z));
        burrow_in(&mut w, cid, 0);
        // A second waiter lets a pass plan two loads, more than the one
        // stone of room the store has.
        add_bystander(&mut w);
        let store = Pos::new(10, 10, Z);
        w.stockpile.insert(store);
        assert!(w.add_goods(store, material::STONE, STOCKPILE_CAPACITY - 1));
        lay(&mut w, 2, 5);
        lay(&mut w, 32, 1);
        w.assign_hauls();
        assert_eq!(search_runs(&mut w), 1);
        assert!(w.citizens.get(cid).unwrap().haul.is_none());
    }

    #[test]
    fn the_last_pile_is_not_searched_once_its_hauler_is_taken() {
        let (mut w, cid) = walled_in_waiter(Pos::new(2, 2, Z));
        burrow_in(&mut w, cid, 0);
        add_bystander(&mut w);
        for x in [10, 11] {
            w.stockpile.insert(Pos::new(x, 10, Z));
        }
        let first = lay(&mut w, 32, 1);
        lay(&mut w, 34, CARRY + 1);
        w.assign_hauls();
        assert_eq!(w.citizens.get(cid).unwrap().haul.unwrap().from, first);
        assert_eq!(search_runs(&mut w), 2);
    }

    #[test]
    fn a_linked_pile_does_not_keep_an_unlinked_one_searched_for() {
        let (mut w, cid) = walled_in_waiter(Pos::new(2, 2, Z));
        burrow_in(&mut w, cid, 0);
        let tile = Pos::new(10, 10, Z);
        w.stockpile.insert(tile);
        lay(&mut w, 2, 1);
        let linked = lay(&mut w, 32, 1);
        w.add_workshop(linked, Furniture::Workshop(crate::WorkshopKind::Carpenter));
        w.workshops.get_mut(&linked).unwrap().give_to.insert(tile);
        w.assign_hauls();
        assert_eq!(w.citizens.get(cid).unwrap().haul.unwrap().from, linked);
        assert_eq!(search_runs(&mut w), 2);
    }

    #[test]
    fn a_linked_pile_nobody_may_haul_is_not_searched_for_room() {
        let (mut w, cid) = walled_in_waiter(Pos::new(2, 2, Z));
        burrow_in(&mut w, cid, 0);
        let tile = Pos::new(10, 10, Z);
        w.stockpile.insert(tile);
        let linked = lay(&mut w, 2, 1);
        w.add_workshop(linked, Furniture::Workshop(crate::WorkshopKind::Carpenter));
        w.workshops.get_mut(&linked).unwrap().give_to.insert(tile);
        let free = lay(&mut w, 32, 1);
        w.assign_hauls();
        assert_eq!(w.citizens.get(cid).unwrap().haul.unwrap().from, free);
        assert_eq!(search_runs(&mut w), 2);
    }

    #[test]
    fn each_pass_starts_one_pile_further_on() {
        let piles: Vec<Pos> = (0..4).map(|i| Pos::new(10 + 3 * i, 8, Z)).collect();
        for pass in 0..4 {
            let mut w = testkit::hall();
            let cid = testkit::citizen(&mut w, 2, 2);
            w.submit(Command::SetStockpile {
                area: Area::single(Pos::new(30, 2, Z)),
                on: true,
            });
            w.apply_pending();
            for &p in &piles {
                w.drop_goods(p, material::STONE, 1);
            }
            w.tick = pass * ASSIGN_PERIOD;
            w.assign_hauls();
            let trip = w.citizens.get(cid).unwrap().haul.expect("a trip");
            assert_eq!(trip.from, piles[pass as usize], "pass {pass}");
        }
    }
}
