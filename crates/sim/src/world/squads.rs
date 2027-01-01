//! Squads (see 14). A squad is a named group of adults with a loadout,
//! a schedule and an order. Members fetch the arms the loadout asks for
//! from wherever they lie and wear them; the blows maths reads what is
//! worn. On Train they drill at a barracks, or at an archery range if
//! they carry a bow. Members on Patrol or Station walk their beat, and
//! an order to kill a raider or move to a tile beats the schedule. With
//! the alert at Fight every squad with a station goes to it. Squad
//! members fight to their orders and flee only when badly hurt. Tame
//! animals can join a squad and bite raiders by species.

use std::collections::BTreeSet;

use super::animals::{AnimalId, Species};
use super::arms::{ArmsCategory, Effect, Slot};
use super::blows::{Kit, QUIVER};
use super::{AlertLevel, CitizenId, ItemId, ItemKind, RaiderId, World, ZoneKind};
use crate::{BodyPart, LifeStage, MaterialId, Pos, Quality, Rng, Wound};

/// Squads a colony can have.
pub const MAX_SQUADS: usize = 10;
/// Members a squad can have.
pub const MAX_MEMBERS: usize = 12;
/// Ticks of one drill before the next is chosen.
const DRILL_TICKS: u16 = 200;
/// Ticks between the points of fighting a drill earns.
const DRILL_BEAT: u16 = 20;
/// Ticks a member stands at a station or patrol stop.
const STAND_TICKS: u16 = 150;
/// A squad member flees once this hurt.
pub const SQUAD_FLEE_AT: u8 = 8;
/// Ticks between a war animal's bites.
const BITE_TICKS: u64 = 10;
/// A bow wearer with fewer arrows than this goes to fetch more.
const REFILL_BELOW: u8 = 6;
const PATROL_SALT: u64 = 0x2b99_a3c1_6d0f_4e57;

/// The slots a loadout names, in the order they are shown.
pub const SLOTS: [Slot; 5] = [
    Slot::Hand,
    Slot::OffHand,
    Slot::Head,
    Slot::Body,
    Slot::Legs,
];

pub fn slot_name(slot: Slot) -> &'static str {
    match slot {
        Slot::Hand => "Weapon",
        Slot::OffHand => "Shield",
        Slot::Head => "Head",
        Slot::Body => "Body",
        Slot::Legs => "Legs",
    }
}

/// The kinds that can fill a slot, for the loadout buttons.
pub fn kinds_for(slot: Slot) -> &'static [ItemKind] {
    match slot {
        Slot::Hand => &[
            ItemKind::Sword,
            ItemKind::Spear,
            ItemKind::Hammer,
            ItemKind::Bow,
        ],
        Slot::OffHand => &[ItemKind::Shield],
        Slot::Head => &[ItemKind::Helm],
        Slot::Body => &[ItemKind::Mail],
        Slot::Legs => &[ItemKind::Greaves],
    }
}

/// What a squad wants worn in one slot.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Want {
    #[default]
    Nothing,
    /// The best piece lying about for the slot.
    Any,
    Kind(ItemKind),
    /// The weapon that hurts the foes now on the map most. Saves keep a
    /// choice's place in this list: a new one goes last.
    BestForFoe,
}

impl Want {
    pub fn name(self) -> &'static str {
        match self {
            Want::Nothing => "none",
            Want::Any => "any",
            Want::Kind(kind) => kind.name(),
            Want::BestForFoe => "best for the foe",
        }
    }

    /// The next choice for a slot, going round.
    pub fn next(self, slot: Slot) -> Want {
        let kinds = kinds_for(slot);
        match self {
            Want::Nothing => Want::Any,
            Want::Any => Want::Kind(kinds[0]),
            Want::Kind(k) => kinds
                .iter()
                .position(|&x| x == k)
                .and_then(|i| kinds.get(i + 1))
                .map_or(
                    if slot == Slot::Hand {
                        Want::BestForFoe
                    } else {
                        Want::Nothing
                    },
                    |&k| Want::Kind(k),
                ),
            Want::BestForFoe => Want::Nothing,
        }
    }

    fn fits(self, kind: ItemKind) -> bool {
        match self {
            Want::Nothing => false,
            Want::Any | Want::BestForFoe => true,
            Want::Kind(k) => k == kind,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Schedule {
    /// Civilian work, unless the alert is at Fight.
    Off,
    Train,
    /// Walks about the tiles of a burrow.
    Patrol(u32),
    /// Stands at a tile.
    Station(Pos),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Order {
    Kill(RaiderId),
    Move(Pos),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Squad {
    pub name: String,
    pub members: Vec<CitizenId>,
    /// Tame animals that follow the squad to a fight.
    pub animals: Vec<AnimalId>,
    /// What is wanted in each of [`SLOTS`].
    pub loadout: [Want; 5],
    pub schedule: Schedule,
    pub order: Option<Order>,
    /// Members fetch what the loadout lacks until all have it.
    pub equipping: bool,
}

impl Squad {
    fn want(&self, slot: Slot) -> Want {
        self.loadout[SLOTS.iter().position(|&s| s == slot).expect("a slot")]
    }
}

/// One piece worn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Worn {
    pub kind: ItemKind,
    pub material: MaterialId,
    pub quality: Quality,
}

/// What a squad member is doing on the squad's business.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Duty {
    /// Walking to a piece of arms to wear.
    Fetch {
        item: ItemId,
        at: Pos,
    },
    /// Walking to a tile, then standing there.
    Go {
        at: Pos,
        left: u16,
    },
    Drill {
        at: Pos,
        left: u16,
    },
}

/// What a citizen wears and the squad duty they are on.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Arms {
    pub worn: Vec<Worn>,
    pub duty: Option<Duty>,
    /// Arrows in the quiver of a worn bow.
    pub ammo: u8,
}

/// Damage points of a bite.
fn bite(species: Species) -> u8 {
    match species {
        Species::Burrowhop | Species::Pallidhop | Species::Fernstag => 1,
        Species::Tuskhog | Species::Delvehog => 2,
        Species::Gloomback => 3,
        giant => giant.giant().map_or(1, |g| g.attack.max(1)),
    }
}

impl World {
    pub fn squads(&self) -> &[Squad] {
        &self.squads
    }

    /// The squad a citizen is in.
    pub fn squad_of(&self, cid: CitizenId) -> Option<usize> {
        self.squads.iter().position(|s| s.members.contains(&cid))
    }

    pub(super) fn add_squad(&mut self) {
        if self.squads.len() >= MAX_SQUADS {
            return;
        }
        let name = format!("Squad {}", self.squads.len() + 1);
        self.squads.push(Squad {
            name,
            members: Vec::new(),
            animals: Vec::new(),
            loadout: [Want::Nothing; 5],
            schedule: Schedule::Off,
            order: None,
            equipping: false,
        });
    }

    pub(super) fn remove_squad(&mut self, squad: usize) {
        if squad < self.squads.len() {
            self.squads.remove(squad);
        }
    }

    pub(super) fn squad_edit(&mut self, squad: usize, edit: impl FnOnce(&mut Squad)) {
        if let Some(s) = self.squads.get_mut(squad) {
            edit(s);
        }
    }

    pub(super) fn order_at(&mut self, squad: usize, at: Pos) {
        let raider = self
            .raiders
            .iter()
            .find(|(_, r)| {
                !self.raider_hidden(r.band)
                    && r.pos.z == at.z
                    && (r.pos.x - at.x).abs() <= 1
                    && (r.pos.y - at.y).abs() <= 1
            })
            .map(|(id, _)| id);
        let order = raider.map_or(Order::Move(at), Order::Kill);
        self.squad_edit(squad, |s| s.order = Some(order));
    }

    /// Puts an adult in a squad, out of any other.
    pub(super) fn join_squad(&mut self, squad: usize, cid: CitizenId) {
        if squad >= self.squads.len() || self.squads[squad].members.len() >= MAX_MEMBERS {
            return;
        }
        if self.stage_of(cid) != LifeStage::Adult || self.citizens.get(cid).is_none() {
            return;
        }
        if self.is_keeper(cid) {
            return;
        }
        self.leave_squad(cid);
        self.squads[squad].members.push(cid);
    }

    pub(super) fn leave_squad(&mut self, cid: CitizenId) {
        for s in &mut self.squads {
            s.members.retain(|&m| m != cid);
        }
        if self.citizens.get(cid).is_some() {
            self.drop_duty(cid);
        }
    }

    /// Adds a tame animal to a squad, or takes it out.
    pub(super) fn squad_animal(&mut self, squad: usize, animal: AnimalId, on: bool) {
        let tame = self.animals.get(animal).is_some_and(|a| a.tame());
        for s in &mut self.squads {
            s.animals.retain(|&a| a != animal);
        }
        if on && tame && squad < self.squads.len() {
            self.squads[squad].animals.push(animal);
        }
    }

    pub(super) fn drop_duty(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        if c.arms.duty.take().is_some() {
            c.path.clear();
        }
    }

    /// Each squad member with the raider they are ordered to kill, if any.
    pub(super) fn squad_ranks(&self) -> std::collections::BTreeMap<CitizenId, Option<RaiderId>> {
        let mut out = std::collections::BTreeMap::new();
        for s in &self.squads {
            let target = match s.order {
                Some(Order::Kill(r))
                    if self
                        .raiders
                        .get(r)
                        .is_some_and(|x| !self.raider_hidden(x.band)) =>
                {
                    Some(r)
                }
                _ => None,
            };
            for &m in &s.members {
                out.insert(m, target);
            }
        }
        out
    }

    /// The raider a citizen's squad is ordered to kill.
    pub(super) fn kill_order_of(&self, cid: CitizenId) -> Option<RaiderId> {
        self.squad_ranks().get(&cid).copied().flatten()
    }

    /// Tame animals in squads close with the nearest raider in sight and
    /// bite it now and then.
    pub(super) fn war_animals_bite(&mut self, foes: &[(RaiderId, Pos)]) {
        let beasts: Vec<AnimalId> = self
            .squads
            .iter()
            .flat_map(|s| s.animals.iter().copied())
            .collect();
        for id in beasts {
            let a = self.animals.get(id).expect("pruned");
            let (at, species) = (a.pos, a.species);
            let Some(&(raider, p)) = foes
                .iter()
                .filter(|&&(_, p)| {
                    (p.x - at.x).abs() <= 8 && (p.y - at.y).abs() <= 8 && p.z == at.z
                })
                .min_by_key(|&&(_, p)| (p.x - at.x).pow(2) + (p.y - at.y).pow(2))
            else {
                continue;
            };
            let beside = (p.x - at.x).abs() <= 1 && (p.y - at.y).abs() <= 1;
            let beat = (self.tick + u64::from(id.index())).is_multiple_of(BITE_TICKS);
            if beside {
                let a = self.animals.get_mut(id).expect("live");
                a.path.clear();
                a.rest = 0;
                if beat && self.raiders.get(raider).is_some() {
                    let text = format!("A {} bites {}", species.name(), self.raider_name(raider));
                    self.log_combat(text);
                    self.wound_raider(raider, BodyPart::Torso, Wound::Cut, bite(species));
                }
            } else if beat || self.animals.get(id).expect("live").path.is_empty() {
                let mut path = Vec::new();
                self.search
                    .best(&self.map, at, &mut path, 0, |q| (q == p).then_some((0, ())));
                if !path.is_empty() {
                    path.remove(0);
                }
                let a = self.animals.get_mut(id).expect("live");
                a.path = path;
                a.rest = 0;
                a.fleeing = false;
            }
        }
    }

    fn raider_name(&self, id: RaiderId) -> String {
        self.raiders.get(id).map_or_else(
            || "a raider".to_string(),
            |r| self.people.get(r.person).given.clone(),
        )
    }

    /// Whether a squad member can fight: grown, arms working and not
    /// badly hurt.
    pub(super) fn squad_can_fight(&self, cid: CitizenId) -> bool {
        self.fit_stage(cid)
            && self
                .citizens
                .get(cid)
                .is_some_and(|c| c.body.hands_free() && c.body.harm() < SQUAD_FLEE_AT)
    }

    /// Puts a citizen's worn pieces on the ground where they stand.
    pub(super) fn shed(&mut self, cid: CitizenId, keep: impl Fn(&Worn) -> bool) {
        let c = self.citizens.get_mut(cid).expect("live");
        let (at, all) = (c.pos, std::mem::take(&mut c.arms.worn));
        let (kept, shed): (Vec<Worn>, Vec<Worn>) = all.into_iter().partition(|w| keep(w));
        c.arms.worn = kept;
        for w in shed {
            let item = self.items.insert(super::Item {
                kind: w.kind,
                material: w.material,
                quality: w.quality,
                brew: 0,
                maker: None,
                book: None,
                magic: None,
                artifact: None,
                at,
                carrier: None,
            });
            self.gem_to_item(cid, item, w.kind);
            self.place_item(item, at);
        }
    }

    /// Prunes the dead, shapes each member's duty and gear. Runs on the
    /// assignment beat, before others take the idle for work.
    pub(super) fn assign_squads(&mut self) {
        self.prune_squads();
        let mut taken = BTreeSet::new();
        let mut claimed: BTreeSet<ItemId> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| match c.arms.duty {
                Some(Duty::Fetch { item, .. }) => Some(item),
                _ => None,
            })
            .collect();
        for (_, c) in self.citizens.iter() {
            if let Some(Duty::Drill { at, .. }) = c.arms.duty {
                taken.insert(at);
            }
        }
        for index in 0..self.squads.len() {
            for m in 0..self.squads[index].members.len() {
                let cid = self.squads[index].members[m];
                self.assign_member(index, cid, &mut taken, &mut claimed);
            }
        }
        for i in 0..self.squads.len() {
            let fetching = self.squads[i].members.iter().any(|&m| {
                self.citizens
                    .get(m)
                    .is_some_and(|c| matches!(c.arms.duty, Some(Duty::Fetch { .. })))
            });
            self.squads[i].equipping &= fetching;
        }
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let mine = self.squad_of(cid);
            let c = self.citizens.get(cid).expect("live");
            if c.arms.worn.is_empty() {
                continue;
            }
            match mine {
                None => self.shed(cid, |_| false),
                Some(s) => {
                    let squad = self.squads[s].clone();
                    self.shed(cid, |w| {
                        w.kind
                            .slot()
                            .is_some_and(|slot| squad.want(slot).fits(w.kind))
                    });
                }
            }
        }
    }

    fn prune_squads(&mut self) {
        for i in 0..self.squads.len() {
            let alive: Vec<CitizenId> = self.squads[i]
                .members
                .iter()
                .copied()
                .filter(|&m| self.citizens.get(m).is_some() && !self.is_keeper(m))
                .collect();
            let beasts: Vec<AnimalId> = self.squads[i]
                .animals
                .iter()
                .copied()
                .filter(|&a| self.animals.get(a).is_some_and(|a| a.tame()))
                .collect();
            let s = &mut self.squads[i];
            s.members = alive;
            s.animals = beasts;
            if let Some(Order::Kill(r)) = s.order
                && self.raiders.get(r).is_none()
            {
                s.order = None;
            }
        }
    }

    /// What a member should be doing, if anything.
    fn wanted_duty(
        &mut self,
        index: usize,
        cid: CitizenId,
        taken: &mut BTreeSet<Pos>,
        claimed: &mut BTreeSet<ItemId>,
    ) -> Option<Duty> {
        let squad = self.squads[index].clone();
        let c = self.citizens.get(cid).expect("live");
        let (at, mut path) = (c.pos, Vec::new());
        let bow = c.arms.worn.iter().any(|w| w.kind == ItemKind::Bow);
        let low = c.arms.ammo < REFILL_BELOW;
        if squad.equipping
            && let Some(duty) = self.fetch_duty(&squad, cid, claimed)
        {
            return Some(duty);
        }
        if bow
            && low
            && let Some(duty) = self.arrow_duty(cid, claimed)
        {
            return Some(duty);
        }
        let stand = |at: Pos| Duty::Go {
            at,
            left: STAND_TICKS,
        };
        match (squad.order, squad.schedule) {
            (Some(Order::Move(p)), _) => return Some(stand(p)),
            (_, Schedule::Station(p)) => return Some(stand(p)),
            (_, Schedule::Patrol(b)) => {
                let tiles = &self.burrows.get(&b)?.tiles;
                let mut rng = Rng::mixed(self.tick ^ PATROL_SALT ^ u64::from(cid.index()));
                let n = (rng.next_u64() % tiles.len().max(1) as u64) as usize;
                return tiles.iter().nth(n).map(|&p| stand(p));
            }
            (_, Schedule::Train) => {}
            _ => return None,
        }
        let range = bow && self.zone_has_target();
        let kind = if range {
            ZoneKind::ArcheryRange
        } else {
            ZoneKind::Barracks
        };
        let spots: BTreeSet<Pos> = self
            .zones
            .iter()
            .filter(|(_, z)| z.kind == kind)
            .flat_map(|(_, z)| z.area.positions())
            .filter(|&p| self.map.walkable(p) && !taken.contains(&p))
            .collect();
        let found = self.search.best(&self.map, at, &mut path, 0, |p| {
            spots.contains(&p).then_some((0, ()))
        });
        found.map(|(p, _)| {
            taken.insert(p);
            Duty::Drill {
                at: p,
                left: DRILL_TICKS,
            }
        })
    }

    /// Whether an archery target stands inside an archery range.
    fn zone_has_target(&self) -> bool {
        self.furniture.iter().any(|(&p, f)| {
            *f == super::Furniture::ArcheryTarget
                && self
                    .zone_at(p)
                    .is_some_and(|(_, z)| z.kind == ZoneKind::ArcheryRange)
        })
    }

    /// A trip to the nearest free arrow in a stockpile or armory.
    fn arrow_duty(&self, cid: CitizenId, claimed: &mut BTreeSet<ItemId>) -> Option<Duty> {
        let start = self.citizens.get(cid).expect("live").pos;
        let used = self.items_in_use();
        let found = self
            .items
            .iter()
            .filter(|(id, i)| {
                i.kind == ItemKind::Arrow
                    && i.carrier.is_none()
                    && !used.contains(id)
                    && !claimed.contains(id)
                    && self.arrow_store(i.at)
            })
            .filter(|(_, i)| self.connected(start, i.at))
            .min_by_key(|(id, i)| ((i.at.x - start.x).abs() + (i.at.y - start.y).abs(), *id));
        let (item, at) = found.map(|(id, i)| (id, i.at))?;
        claimed.insert(item);
        Some(Duty::Fetch { item, at })
    }

    fn arrow_store(&self, p: Pos) -> bool {
        self.stockpile.contains(&p)
            || self
                .zone_at(p)
                .is_some_and(|(_, z)| z.kind == ZoneKind::Armory)
    }

    /// Fills the quiver from the free arrows on the tile, up to [`QUIVER`].
    fn take_arrows(&mut self, cid: CitizenId, at: Pos) {
        let used = self.items_in_use();
        let free: Vec<ItemId> = self
            .items_at(at)
            .iter()
            .copied()
            .filter(|&id| {
                !used.contains(&id)
                    && self
                        .items
                        .get(id)
                        .is_some_and(|i| i.kind == ItemKind::Arrow && i.carrier.is_none())
            })
            .collect();
        for id in free {
            let have = self.citizens.get(cid).expect("live").arms.ammo;
            if have >= QUIVER {
                break;
            }
            self.lift_item(id);
            self.items.remove(id);
            self.citizens.get_mut(cid).expect("live").arms.ammo = have + 1;
        }
    }

    /// The bodies of the raiders in the open and the monsters on the map.
    fn foe_kits(&self) -> Vec<Kit> {
        let raiders = self.raiders.iter();
        let mut kits: Vec<Kit> = raiders
            .filter(|(_, r)| !self.raider_hidden(r.band))
            .map(|(id, _)| self.raider_kit(id))
            .collect();
        kits.extend(self.monsters.list.iter().map(|m| self.monster_kit(m)));
        kits
    }

    /// A trip to the nearest free piece the loadout lacks.
    fn fetch_duty(
        &mut self,
        squad: &Squad,
        cid: CitizenId,
        claimed: &mut BTreeSet<ItemId>,
    ) -> Option<Duty> {
        let c = self.citizens.get(cid).expect("live");
        let start = c.pos;
        let worn = c.arms.worn.clone();
        let used = self.items_in_use();
        for slot in SLOTS {
            let want = squad.want(slot);
            let foes = if want == Want::BestForFoe {
                self.foe_kits()
            } else {
                Vec::new()
            };
            if want == Want::Nothing || worn.iter().any(|w| w.kind.slot() == Some(slot)) {
                continue;
            }
            let mut best: Option<((u32, u16, bool), ItemId)> = None;
            for (id, item) in self.items.iter() {
                let fits = item.kind.slot() == Some(slot)
                    && item.kind.arms_category() != Some(ArmsCategory::Ammo)
                    && want.fits(item.kind);
                if !fits
                    || item.carrier.is_some()
                    || item.brew != 0
                    || used.contains(&id)
                    || claimed.contains(&id)
                    || !self.connected(start, item.at)
                {
                    continue;
                }
                let power = match item.arms_stat() {
                    Some(Effect::Damage(d) | Effect::Cover(d)) => d,
                    None => 0,
                };
                let on_foes = foes
                    .iter()
                    .map(|f| f.hurt_by(item.kind, item.material, item.quality))
                    .sum();
                // Of two as strong, the one that leaves a bleeding wound.
                let bleeds = want == Want::BestForFoe && item.kind.blow().wound() == Wound::Cut;
                let worth = (on_foes, power, bleeds);
                if best.is_none_or(|(b, _)| worth > b) {
                    best = Some((worth, id));
                }
            }
            if let Some((_, item)) = best {
                claimed.insert(item);
                let at = self.items.get(item).expect("live").at;
                return Some(Duty::Fetch { item, at });
            }
        }
        None
    }

    fn assign_member(
        &mut self,
        index: usize,
        cid: CitizenId,
        taken: &mut BTreeSet<Pos>,
        claimed: &mut BTreeSet<ItemId>,
    ) {
        if !self.squad_can_fight(cid) || self.due_on_post(cid) {
            return;
        }
        let squad = &self.squads[index];
        let forced = squad.order.is_some()
            || squad.equipping
            || (self.alert.level == AlertLevel::Fight
                && self.alert.raised
                && matches!(squad.schedule, Schedule::Station(_)));
        let c = self.citizens.get(cid).expect("live");
        if c.played {
            return;
        }
        let current = c.arms.duty;
        let idle = c.idle();
        if current.is_none() && !idle && !forced {
            return;
        }
        let patrolling = matches!(squad.schedule, Schedule::Patrol(_))
            && squad.order.is_none()
            && !squad.equipping;
        if patrolling && matches!(current, Some(Duty::Go { .. })) {
            return;
        }
        // The item this citizen is already walking to is theirs to keep.
        let own = match current {
            Some(Duty::Fetch { item, .. }) => Some(item),
            _ => None,
        };
        if let Some(item) = own {
            claimed.remove(&item);
        }
        let wanted = self.wanted_duty(index, cid, taken, claimed);
        if let Some(item) = own {
            claimed.insert(item);
        }
        let Some(want) = wanted else {
            if current.is_some() {
                self.drop_duty(cid);
            }
            return;
        };
        if let (Some(Duty::Go { at, .. }), Duty::Go { at: to, left }) = (current, want)
            && at == to
        {
            self.citizens.get_mut(cid).expect("live").arms.duty = Some(Duty::Go { at, left });
            return;
        }
        if current.is_some_and(|d| std::mem::discriminant(&d) == std::mem::discriminant(&want))
            && matches!(want, Duty::Drill { .. } | Duty::Fetch { .. })
        {
            return;
        }
        if !idle || current.is_some() {
            self.abandon(cid);
        }
        let (to, start) = match want {
            Duty::Fetch { at, .. } | Duty::Go { at, .. } | Duty::Drill { at, .. } => {
                (at, self.citizens.get(cid).expect("live").pos)
            }
        };
        let mut path = Vec::new();
        if to != start {
            let found = self.search.best(&self.map, start, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            if found.is_none() {
                return;
            }
        }
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        c.arms.duty = Some(want);
    }

    /// One tick of squad duty for a citizen at the end of their path.
    pub(super) fn work_duty(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let tick = self.tick;
        match c.arms.duty.expect("called for duty") {
            Duty::Fetch { item, at } => {
                if c.pos != at {
                    c.arms.duty = None;
                    return;
                }
                c.arms.duty = None;
                let here = self
                    .items
                    .get(item)
                    .is_some_and(|i| i.at == at && i.carrier.is_none())
                    && self.items_at(at).contains(&item);
                let arrow = self
                    .items
                    .get(item)
                    .is_some_and(|i| i.kind == ItemKind::Arrow);
                if here && arrow {
                    self.take_arrows(cid, at);
                } else if here {
                    self.lift_item(item);
                    let i = self.items.remove(item).expect("live");
                    self.gem_to_gear(cid, item, i.kind);
                    self.citizens
                        .get_mut(cid)
                        .expect("live")
                        .arms
                        .worn
                        .push(Worn {
                            kind: i.kind,
                            material: i.material,
                            quality: i.quality,
                        });
                }
            }
            Duty::Go { at, left } => {
                if c.pos != at || left <= 1 {
                    c.arms.duty = None;
                } else {
                    c.arms.duty = Some(Duty::Go { at, left: left - 1 });
                }
            }
            Duty::Drill { at, left } => {
                if c.pos != at {
                    c.arms.duty = None;
                    return;
                }
                if tick.is_multiple_of(u64::from(DRILL_BEAT)) {
                    c.skills.practice_fighting();
                }
                c.arms.duty = (left > 1).then_some(Duty::Drill { at, left: left - 1 });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fight::tests::{M, Z, scene};
    use crate::{BodyPart, Command, Death, Map, Wound, material as m};

    fn plain(citizens: i32) -> World {
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        for x in 0..citizens {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(M + x, M, Z),
            });
        }
        w.apply_pending();
        w
    }

    fn first(w: &World) -> CitizenId {
        w.citizens.iter().next().unwrap().0
    }

    #[test]
    fn a_squad_member_stops_fighting_at_eight_harm_and_not_before() {
        let mut w = plain(1);
        let id = first(&w);
        assert!(w.squad_can_fight(id));
        for (part, n) in [(BodyPart::Torso, 5), (BodyPart::Head, 2)] {
            let c = w.citizens.get_mut(id).unwrap();
            c.body.hurt_part(part, Wound::Burn, n);
        }
        let harm = w.citizens.get(id).unwrap().body.harm();
        assert_eq!(harm, SQUAD_FLEE_AT - 1);
        assert!(w.squad_can_fight(id), "harm {harm} still fights");
        let c = w.citizens.get_mut(id).unwrap();
        c.body.hurt_part(BodyPart::Leg, Wound::Burn, 1);
        assert_eq!(c.body.harm(), SQUAD_FLEE_AT);
        assert!(!w.squad_can_fight(id));
    }

    #[test]
    fn a_squad_member_with_a_broken_arm_cannot_fight() {
        let mut w = plain(1);
        let id = first(&w);
        w.citizens
            .get_mut(id)
            .unwrap()
            .body
            .hurt_part(BodyPart::Arm, Wound::Break, 3);
        assert!(!w.squad_can_fight(id));
    }

    fn lay(w: &mut World, kind: ItemKind, metal: MaterialId) -> ItemId {
        w.make_item(Pos::new(M + 2, M, Z), kind, metal, 0, None)
    }

    fn fetched(w: &mut World, want: Want) -> Option<ItemId> {
        let squad = Squad {
            name: String::new(),
            members: Vec::new(),
            animals: Vec::new(),
            loadout: [
                want,
                Want::Nothing,
                Want::Nothing,
                Want::Nothing,
                Want::Nothing,
            ],
            schedule: Schedule::Off,
            order: None,
            equipping: true,
        };
        let id = first(w);
        match w.fetch_duty(&squad, id, &mut BTreeSet::new()) {
            Some(Duty::Fetch { item, .. }) => Some(item),
            _ => None,
        }
    }

    #[test]
    fn best_for_the_foe_takes_the_weapon_that_hurts_what_is_on_the_map() {
        let mut w = plain(1);
        let sword = lay(&mut w, ItemKind::Sword, m::IRON_BAR);
        let hammer = lay(&mut w, ItemKind::Hammer, m::IRON_BAR);
        let steel_spear = lay(&mut w, ItemKind::Spear, m::STEEL_BAR);
        let best = |w: &mut World| fetched(w, Want::BestForFoe);
        assert_eq!(best(&mut w), Some(steel_spear), "no foe: the strongest");
        assert_eq!(fetched(&mut w, Want::Kind(ItemKind::Sword)), Some(sword));
        for (stuff, want) in [
            (crate::Stuff::Iron, hammer),
            (crate::Stuff::Obsidian, hammer),
            (crate::Stuff::Gold, steel_spear),
        ] {
            w.monsters.list.clear();
            w.place_demon_of(stuff, Pos::new(M + 9, M, Z));
            assert_eq!(best(&mut w), Some(want), "{stuff:?}");
        }
        w.monsters.list.clear();
        w.items.remove(steel_spear);
        assert_eq!(best(&mut w), Some(sword), "as strong, and it bleeds");
    }

    /// The places a save of version 85 holds of a kind, a setting and a
    /// forge line.
    #[test]
    fn a_save_from_before_the_hammer_keeps_its_weapons_and_settings() {
        for (kind, place) in [
            (ItemKind::Sword, 12u8),
            (ItemKind::Spear, 13),
            (ItemKind::Bow, 14),
            (ItemKind::Amulet, 25),
        ] {
            assert_eq!(postcard::to_stdvec(&kind).unwrap(), [place], "{kind:?}");
            let want = Want::Kind(kind);
            assert_eq!(postcard::to_stdvec(&want).unwrap(), [2, place]);
        }
        let mut w = plain(1);
        // As an old save loads.
        w.set_auto_judge(false);
        let id = first(&w);
        for kind in [ItemKind::Sword, ItemKind::Spear, ItemKind::Bow] {
            lay(&mut w, kind, m::IRON_BAR);
            w.citizens.get_mut(id).unwrap().arms.worn.push(Worn {
                kind,
                material: m::STEEL_BAR,
                quality: Quality::Plain,
            });
        }
        w.add_squad();
        w.squads[0].loadout[0] = Want::Kind(ItemKind::Spear);
        let old = World::load_bytes(&w.save_bytes_as(85)).expect("an old save loads");
        assert_eq!(old.state_hash(), w.state_hash());
        assert_eq!(old.squads[0].loadout[0], Want::Kind(ItemKind::Spear));
        assert_eq!(
            old.citizens.get(id).unwrap().arms.worn,
            w.citizens.get(id).unwrap().arms.worn
        );
        for kind in [ItemKind::Sword, ItemKind::Spear, ItemKind::Bow] {
            assert_eq!(old.items.iter().filter(|(_, i)| i.kind == kind).count(), 1);
        }
    }

    #[test]
    fn a_soldier_with_a_weapon_keeps_it_when_a_better_one_for_the_foe_lies_about() {
        let mut w = plain(1);
        lay(&mut w, ItemKind::Hammer, m::IRON_BAR);
        let id = first(&w);
        w.citizens.get_mut(id).unwrap().arms.worn.push(Worn {
            kind: ItemKind::Sword,
            material: m::IRON_BAR,
            quality: Quality::Plain,
        });
        w.place_demon_of(crate::Stuff::Iron, Pos::new(M + 9, M, Z));
        assert_eq!(fetched(&mut w, Want::BestForFoe), None);
    }

    #[test]
    fn a_dead_member_sheds_gear_where_they_fell_and_leaves_the_squad() {
        let mut w = plain(1);
        let id = first(&w);
        w.add_squad();
        w.join_squad(0, id);
        let at = w.citizens.get(id).unwrap().pos;
        w.citizens.get_mut(id).unwrap().arms.worn.push(Worn {
            kind: ItemKind::Sword,
            material: crate::material::METAL,
            quality: Quality::Plain,
        });
        w.kill(id, Death::Slain);
        assert!(w.squads[0].members.is_empty());
        let dropped: Vec<_> = w
            .items
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Sword && i.at == at && i.carrier.is_none())
            .collect();
        assert_eq!(dropped.len(), 1);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_move_order_walks_the_squad_to_the_tile_and_a_station_holds_it() {
        let mut w = plain(2);
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        w.add_squad();
        for &id in &ids {
            w.join_squad(0, id);
        }
        let goal = Pos::new(M + 5, M + 3, Z);
        w.order_at(0, goal);
        assert_eq!(w.squads[0].order, Some(Order::Move(goal)));
        for _ in 0..200 {
            w.step();
        }
        let at_goal = |w: &World| {
            ids.iter()
                .filter(|&&id| w.citizens.get(id).unwrap().pos == goal)
                .count()
        };
        assert!(at_goal(&w) >= 1, "someone reaches the tile");
        w.squads[0].order = None;
        let post = Pos::new(M - 5, M + 3, Z);
        w.squads[0].schedule = Schedule::Station(post);
        for _ in 0..300 {
            w.step();
        }
        let posted = ids
            .iter()
            .filter(|&&id| w.citizens.get(id).unwrap().pos == post)
            .count();
        assert!(posted >= 1, "someone stands at the post");
    }

    #[test]
    fn a_kill_order_names_a_visible_raider_and_a_hidden_one_is_ignored() {
        let mut w = scene(4, 1);
        let (rid, at) = {
            let (id, r) = w.raiders.iter().next().unwrap();
            (id, r.pos)
        };
        w.add_squad();
        w.order_at(0, at);
        assert_eq!(w.squads[0].order, Some(Order::Kill(rid)));
        w.squads[0].order = None;
        let band = w.raiders.get(rid).unwrap().band;
        w.bands.iter_mut().find(|b| b.party == band).unwrap().sneak =
            Some(crate::world::threats::Sneak {
                threat: crate::Threat::Thief,
                hidden: true,
                opening: 0,
            });
        assert!(w.raider_hidden(band));
        w.order_at(0, at);
        assert_eq!(w.squads[0].order, Some(Order::Move(at)));
    }

    #[test]
    fn drilling_at_a_barracks_earns_fighting_experience() {
        let mut w = plain(1);
        let id = first(&w);
        w.add_squad();
        w.join_squad(0, id);
        w.squads[0].schedule = Schedule::Train;
        w.submit(Command::SetZone {
            area: crate::Area::new(Pos::new(M + 3, M, Z), Pos::new(M + 4, M + 1, Z)),
            zone: Some(ZoneKind::Barracks),
        });
        let before = w.citizens.get(id).unwrap().skills.fighting();
        for _ in 0..3000 {
            w.step();
        }
        let after = w.citizens.get(id).unwrap().skills.fighting();
        assert!(after > before, "{before} -> {after}");
    }

    #[test]
    fn no_barracks_means_no_drill_and_no_experience() {
        let mut w = plain(1);
        let id = first(&w);
        w.add_squad();
        w.join_squad(0, id);
        w.squads[0].schedule = Schedule::Train;
        for _ in 0..3000 {
            w.step();
        }
        assert_eq!(w.citizens.get(id).unwrap().skills.fighting(), 0);
    }

    #[test]
    fn a_squads_war_animal_bites_the_raider_beside_it() {
        let mut w = scene(2, 1);
        let (rid, at) = {
            let (id, r) = w.raiders.iter().next().unwrap();
            (id, r.pos)
        };
        w.add_squad();
        w.submit(Command::SpawnTame {
            at: Pos::new(at.x, at.y + 1, Z),
            species: Species::ALL[0],
        });
        w.apply_pending();
        let beast = w.animals.iter().map(|(id, _)| id).next().unwrap();
        w.squad_animal(0, beast, true);
        let before = w.raiders.get(rid).unwrap().health();
        let mut bitten = false;
        for _ in 0..60 {
            w.tick += 1;
            w.war_animals_bite(&[(rid, at)]);
            bitten |= w.raiders.get(rid).is_none_or(|r| r.health() < before);
        }
        assert!(bitten, "the animal bit nobody");
    }

    #[test]
    fn a_child_never_counts_as_able_to_fight() {
        let mut w = plain(0);
        w.set_people(crate::Register::lineage(3, 6));
        let reg = w.people();
        let pick = |stage| {
            reg.living()
                .into_iter()
                .find(|&id| reg.get(id).stage(reg.year) == stage)
                .expect("someone")
        };
        let (child, adult) = (pick(LifeStage::Child), pick(LifeStage::Adult));
        for (x, person) in [(2, child), (3, adult)] {
            w.submit(crate::Command::SpawnPerson {
                at: Pos::new(x, 2, 10),
                person,
            });
        }
        w.apply_pending();
        let of = |p| {
            w.citizens()
                .iter()
                .find(|(_, c)| c.person == Some(p))
                .unwrap()
                .0
        };
        assert!(!w.squad_can_fight(of(child)));
        assert!(w.squad_can_fight(of(adult)));
    }
}
