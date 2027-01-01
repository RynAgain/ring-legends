//! Housing policy. The player orders the rules, the sim hands out free
//! bedrooms by them. A room the player assigns by hand is locked to that
//! citizen until they free it. Nobody is moved out of a room to make way
//! for someone the rules rank higher, or because a better one is free:
//! such moves are only listed, for the player to accept or dismiss.
//!
//! The same rules hand out offices, workshop benches (a crafter's
//! workplace) and, through [`World::buried_at`], tombs. Everything runs only
//! when rooms, regions or the year change, never per tick.

use std::collections::BTreeMap;

use super::{CitizenId, Furniture, RoleId, World, ZoneId, ZoneKind};
use crate::{Event, Labors, PersonId, Pos};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum HousingRule {
    /// Citizens with this labor first.
    Labor(Labors),
    /// Citizens holding this role first.
    Role(RoleId),
    /// Earlier arrivals first.
    Seniority,
    /// Spouses share a room, and children stay with their parents until
    /// grown. Otherwise rooms near kin come first.
    Family,
    /// Rooms nearest the citizen's bench, or their role's main work area.
    NearWork,
    /// Rooms inside the citizen's burrow first.
    NearDistrict,
}

/// Why a move is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MoveWhy {
    Family,
    NearWork,
    District,
}

/// A move the rules would make, waiting for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HousingMove {
    pub citizen: CitizenId,
    pub from: ZoneId,
    pub to: ZoneId,
    pub why: MoveWhy,
}

/// Tiles nearer a better room must gain before a move is listed, so
/// nobody is offered a move for a step.
const MOVE_GAIN: u32 = 8;

/// Listed moves are capped, so the panel stays readable.
const MOVES_LISTED: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Housing {
    /// Applied in order. A later rule only decides between citizens every
    /// earlier rule ranks alike.
    pub rules: Vec<HousingRule>,
}

impl HousingRule {
    fn code(self) -> u64 {
        match self {
            HousingRule::Labor(l) => u64::from(l.bits()),
            HousingRule::Role(r) => 1 << 40 | u64::from(r),
            HousingRule::Seniority => u64::MAX - 1,
            HousingRule::Family => u64::MAX - 3,
            HousingRule::NearWork => u64::MAX - 4,
            HousingRule::NearDistrict => u64::MAX - 5,
        }
    }

    /// Whether the rule places citizens in rooms rather than ranking them.
    fn places(self) -> bool {
        matches!(
            self,
            HousingRule::Family | HousingRule::NearWork | HousingRule::NearDistrict
        )
    }

    fn why(self) -> MoveWhy {
        match self {
            HousingRule::NearWork => MoveWhy::NearWork,
            HousingRule::NearDistrict => MoveWhy::District,
            _ => MoveWhy::Family,
        }
    }

    /// How much better a room must score on this rule to be worth a move.
    fn gain(self) -> u32 {
        if self == HousingRule::NearDistrict {
            1
        } else {
            MOVE_GAIN
        }
    }
}

impl Housing {
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        for rule in &self.rules {
            h.write(rule.code());
        }
        h.write(u64::MAX - 2);
    }

    fn has(&self, rule: HousingRule) -> bool {
        self.rules.contains(&rule)
    }
}

impl Default for Housing {
    fn default() -> Housing {
        Housing {
            rules: vec![HousingRule::Seniority],
        }
    }
}

/// What one housing pass looks up again and again.
struct Setting {
    by_person: BTreeMap<PersonId, CitizenId>,
    /// The first bed of each bedroom, and how many it has.
    beds: BTreeMap<ZoneId, (Pos, usize)>,
    /// Middle of the workshops, farms and stockpile.
    crafting: Option<Pos>,
    farming: Option<Pos>,
    hauling: Option<Pos>,
}

pub(super) fn middle(tiles: impl Iterator<Item = Pos>) -> Option<Pos> {
    let (mut n, mut x, mut y, mut z) = (0i64, 0i64, 0i64, 0);
    for p in tiles {
        n += 1;
        x += i64::from(p.x);
        y += i64::from(p.y);
        z = p.z;
    }
    (n > 0).then(|| Pos {
        x: (x / n) as i32,
        y: (y / n) as i32,
        z,
    })
}

impl World {
    pub fn housing(&self) -> &Housing {
        &self.housing
    }

    /// Moves the rules would make, waiting for a yes.
    pub fn housing_moves(&self) -> &[HousingMove] {
        &self.housing_moves
    }

    pub(super) fn set_housing(&mut self, housing: Housing) {
        self.housing = housing;
        self.rooms_version += 1;
    }

    pub(super) fn set_no_housing(&mut self, citizens: &[CitizenId], flag: bool) {
        for &cid in citizens {
            if let Some(c) = self.citizens.get_mut(cid) {
                c.no_housing = flag;
            }
        }
        self.rooms_version += 1;
    }

    pub(super) fn accept_housing_moves(&mut self, citizens: &[CitizenId]) {
        let moves = std::mem::take(&mut self.housing_moves);
        for mv in moves {
            if citizens.is_empty() || citizens.contains(&mv.citizen) {
                self.apply_move(mv);
            } else {
                self.housing_moves.push(mv);
            }
        }
    }

    pub(super) fn dismiss_housing_moves(&mut self, citizens: &[CitizenId]) {
        let moves = std::mem::take(&mut self.housing_moves);
        for mv in moves {
            if citizens.is_empty() || citizens.contains(&mv.citizen) {
                self.housing_dismissed.insert((mv.citizen, mv.to));
            } else {
                self.housing_moves.push(mv);
            }
        }
    }

    pub(super) fn hash_housing(&self, h: &mut super::Fnv) {
        for mv in &self.housing_moves {
            h.write(u64::from(mv.citizen.index()) << 32 | u64::from(mv.from.index()));
            h.write(u64::from(mv.to.index()) << 8 | mv.why as u64);
        }
        for &(c, z) in &self.housing_dismissed {
            h.write(u64::from(c.index()) << 32 | u64::from(z.index()));
        }
    }

    /// Locks a bedroom or office to `citizen`, who leaves any other of
    /// the same kind, or frees and unlocks it for `None`.
    pub(super) fn assign_bedroom(&mut self, zone: ZoneId, citizen: Option<CitizenId>) {
        let Some(kind) = self.zones.get(zone).map(|z| z.kind) else {
            return;
        };
        if !matches!(kind, ZoneKind::Bedroom | ZoneKind::Office)
            || citizen.is_some_and(|c| !self.citizens.contains(c))
        {
            return;
        }
        if let Some(c) = citizen {
            let old = if kind == ZoneKind::Bedroom {
                self.leave_shares(c);
                self.bedroom_of(c)
            } else {
                self.office_of(c)
            };
            if let Some(old) = old {
                let z = self.zones.get_mut(old).expect("live");
                z.owner = None;
                z.locked = false;
            }
            self.citizens.get_mut(c).expect("checked").no_housing = false;
        }
        let z = self.zones.get_mut(zone).expect("checked");
        z.owner = citizen;
        z.locked = citizen.is_some();
        self.rooms_version += 1;
        if let Some(citizen) = citizen {
            self.events.push(Event::BedroomAssigned { citizen, zone });
        }
    }

    /// Hands out free bedrooms, offices and benches by the rules, and
    /// lists the moves they would make. Runs only when rooms, rules,
    /// citizens, regions or the year have changed since the last time.
    pub(super) fn assign_housing(&mut self) {
        let key = (self.rooms_version, self.reach_version, self.people.year);
        if self.housed == Some(key) {
            return;
        }
        let set = self.housing_setting();
        self.mend_shares();
        self.assign_benches();
        self.house_homeless(&set);
        self.assign_offices();
        self.list_moves(&set);
        self.housed = Some((self.rooms_version, self.reach_version, self.people.year));
    }

    fn housing_setting(&self) -> Setting {
        let by_person = self
            .citizens
            .iter()
            .filter_map(|(id, c)| Some((c.person?, id)))
            .collect();
        let mut beds: BTreeMap<ZoneId, (Pos, usize)> = BTreeMap::new();
        for (&p, _) in self.furniture.iter().filter(|(_, f)| **f == Furniture::Bed) {
            if let Some((id, z)) = self.zone_at(p)
                && z.kind == ZoneKind::Bedroom
            {
                beds.entry(id).or_insert((p, 0)).1 += 1;
            }
        }
        Setting {
            by_person,
            beds,
            crafting: middle(self.workshops.keys().copied()),
            farming: middle(self.farms.keys().copied()),
            hauling: middle(self.stockpile.iter().copied()),
        }
    }

    /// The rules that apply to a citizen: their district's, or the
    /// colony's.
    fn rules_of(&self, cid: CitizenId) -> Vec<HousingRule> {
        self.district_housing(cid)
            .unwrap_or(&self.housing)
            .rules
            .clone()
    }

    /// Sort key for who is served first: one number per ranking rule.
    fn rank_of(&self, cid: CitizenId, rules: &[HousingRule]) -> Vec<u32> {
        let c = self.citizens.get(cid).expect("live");
        rules
            .iter()
            .filter(|r| !r.places())
            .map(|rule| match *rule {
                HousingRule::Labor(l) => u32::from(!c.labors.contains(l)),
                HousingRule::Role(r) => u32::from(!c.roles.contains(&r)),
                _ => c.arrived,
            })
            .collect()
    }

    /// Whether `a` and `b` may share a room: spouses, or a child and a
    /// parent.
    fn kin_share(&self, a: CitizenId, b: CitizenId) -> bool {
        let (Some(pa), Some(pb)) = (
            self.citizens.get(a).and_then(|c| c.person),
            self.citizens.get(b).and_then(|c| c.person),
        ) else {
            return false;
        };
        let (x, y) = (self.people.get(pa), self.people.get(pb));
        let child_of = |child: &crate::Person, parent: PersonId, who| {
            self.stage_of(who) <= crate::LifeStage::Child
                && (child.mother == Some(parent) || child.father == Some(parent))
        };
        x.partner == Some(pb) || child_of(x, pb, a) || child_of(y, pa, b)
    }

    /// Everyone kin to `cid` in the colony: spouse, parents, children.
    fn kin_of(&self, cid: CitizenId, set: &Setting) -> Vec<CitizenId> {
        let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
            return Vec::new();
        };
        let p = self.people.get(person);
        let mut kin: Vec<CitizenId> = p
            .partner
            .into_iter()
            .chain(p.mother)
            .chain(p.father)
            .filter_map(|q| set.by_person.get(&q).copied())
            .collect();
        for (&q, &id) in &set.by_person {
            let other = self.people.get(q);
            if other.mother == Some(person) || other.father == Some(person) {
                kin.push(id);
            }
        }
        kin
    }

    /// Frees an ownerless room's first sharer to own it, and sends home
    /// sharers who no longer belong: children grown up, or a spouse gone.
    fn mend_shares(&mut self) {
        let rooms: Vec<ZoneId> = self
            .zones
            .iter()
            .filter(|(_, z)| !z.shared.is_empty())
            .map(|(id, _)| id)
            .collect();
        for id in rooms {
            let z = self.zones.get(id).expect("live");
            if z.owner.is_none() && !z.locked {
                let first = z.shared[0];
                let z = self.zones.get_mut(id).expect("live");
                z.shared.remove(0);
                z.owner = Some(first);
                self.rooms_version += 1;
            }
            let z = self.zones.get(id).expect("live");
            let members: Vec<CitizenId> = z
                .owner
                .into_iter()
                .chain(z.shared.iter().copied())
                .collect();
            let stay: Vec<CitizenId> = z
                .shared
                .iter()
                .copied()
                .filter(|&s| members.iter().any(|&m| m != s && self.kin_share(s, m)))
                .collect();
            let z = self.zones.get_mut(id).expect("live");
            if stay.len() != z.shared.len() {
                z.shared = stay;
                self.rooms_version += 1;
            }
        }
    }

    /// Joins `cid` to the room of a spouse, or of a parent while they are
    /// a child, if it has a bed to spare.
    fn try_share(&mut self, cid: CitizenId, set: &Setting) -> bool {
        for kin in self.kin_of(cid, set) {
            if !self.kin_share(cid, kin) || self.stage_of(kin) <= crate::LifeStage::Child {
                continue;
            }
            let Some(zone) = self.sleeps_in(kin) else {
                continue;
            };
            if self.spare_bed(zone, set) {
                self.zones.get_mut(zone).expect("live").shared.push(cid);
                self.rooms_version += 1;
                self.events
                    .push(Event::BedroomAssigned { citizen: cid, zone });
                return true;
            }
        }
        false
    }

    /// Whether an owned bedroom has more beds than sleepers.
    fn spare_bed(&self, zone: ZoneId, set: &Setting) -> bool {
        let Some(z) = self.zones.get(zone) else {
            return false;
        };
        let beds = set.beds.get(&zone).map_or(0, |b| b.1);
        z.owner.is_some() && 1 + z.shared.len() < beds
    }

    /// Where a citizen works: their bench, else the middle of their
    /// role's main work area.
    fn workplace(&self, cid: CitizenId, set: &Setting) -> Option<Pos> {
        if let Some((&at, _)) = self.workshops.iter().find(|(_, w)| w.owner == Some(cid)) {
            return Some(at);
        }
        let c = self.citizens.get(cid)?;
        let role = self.roles.get(c.roles.first()?)?;
        let main = crate::LABORS
            .iter()
            .filter(|&&l| role.labors.contains(l))
            .min_by_key(|&&l| role.priorities[crate::skills::labor_index(l)].level())?;
        match *main {
            Labors::CRAFTING => set.crafting,
            Labors::FARMING => set.farming,
            Labors::HAULING => set.hauling,
            _ => None,
        }
    }

    /// How well the room with its first bed at `bed` suits `cid` under
    /// each placing rule, in rule order. Lower is better.
    fn place_scores(
        &self,
        cid: CitizenId,
        rules: &[HousingRule],
        bed: Pos,
        set: &Setting,
    ) -> Vec<u32> {
        rules
            .iter()
            .filter(|r| r.places())
            .map(|rule| match rule {
                HousingRule::NearWork => self
                    .workplace(cid, set)
                    .map_or(0, |w| distance(w, bed) as u32),
                HousingRule::NearDistrict => {
                    let inside = self
                        .citizens
                        .get(cid)
                        .and_then(|c| c.burrow)
                        .and_then(|b| self.burrows.get(&b))
                        .is_none_or(|b| b.tiles.contains(&bed));
                    u32::from(!inside)
                }
                _ => self
                    .kin_of(cid, set)
                    .into_iter()
                    .filter_map(|k| self.sleeps_in(k))
                    .filter_map(|z| set.beds.get(&z))
                    .map(|b| distance(b.0, bed) as u32)
                    .min()
                    .unwrap_or(0),
            })
            .collect()
    }

    /// Gives crafters a bench each, nearest first, when their rules look
    /// to their workplace.
    fn assign_benches(&mut self) {
        let mut free: Vec<(Pos, u32)> = self
            .workshops
            .iter()
            .filter(|(_, w)| w.owner.is_none())
            .filter_map(|(&p, _)| Some((p, self.reach.region(&self.map, p)?)))
            .collect();
        if free.is_empty() {
            return;
        }
        let mut crafters: Vec<(Vec<u32>, CitizenId)> = self
            .citizens
            .iter()
            .filter(|(id, c)| {
                c.labors.contains(Labors::CRAFTING)
                    && !c.no_housing
                    && self.stage_of(*id) >= crate::LifeStage::Adult
                    && self.rules_of(*id).contains(&HousingRule::NearWork)
                    && !self.workshops.values().any(|w| w.owner == Some(*id))
            })
            .map(|(id, _)| (self.rank_of(id, &self.rules_of(id)), id))
            .collect();
        crafters.sort_by_key(|(rank, id)| (rank.clone(), id.index()));
        for (_, cid) in crafters {
            let at = self.citizens.get(cid).expect("live").pos;
            let Some(region) = self.reach.region(&self.map, at) else {
                continue;
            };
            let nearest = free
                .iter()
                .enumerate()
                .filter(|(_, b)| b.1 == region)
                .min_by_key(|(_, b)| (distance(at, b.0), b.0))
                .map(|(i, _)| i);
            let Some(i) = nearest else {
                continue;
            };
            let (bench, _) = free.swap_remove(i);
            self.workshops.get_mut(&bench).expect("listed").owner = Some(cid);
            self.rooms_version += 1;
            if free.is_empty() {
                break;
            }
        }
    }

    /// Free bedrooms to citizens without one, the rules' first pick
    /// first, each the best-placed room they can walk to.
    fn house_homeless(&mut self, set: &Setting) {
        let mut free: Vec<ZoneId> = set
            .beds
            .keys()
            .copied()
            .filter(|&id| {
                self.zones
                    .get(id)
                    .is_some_and(|z| z.owner.is_none() && z.shared.is_empty())
            })
            .collect();
        let mut homeless: Vec<(Vec<u32>, CitizenId)> = self
            .citizens
            .iter()
            .filter(|&(id, c)| {
                !c.no_housing
                    && self.sleeps_in(id).is_none()
                    && self.stage_of(id) != crate::LifeStage::Baby
            })
            .map(|(id, _)| (self.rank_of(id, &self.rules_of(id)), id))
            .collect();
        homeless.sort_by_key(|(rank, id)| (rank.clone(), id.index()));
        for (_, cid) in homeless {
            let rules = self.rules_of(cid);
            if rules.contains(&HousingRule::Family) && self.try_share(cid, set) {
                continue;
            }
            if free.is_empty() {
                continue;
            }
            let at = self.citizens.get(cid).expect("live").pos;
            let Some(region) = self.reach.region(&self.map, at) else {
                continue;
            };
            let nearest = free
                .iter()
                .enumerate()
                .filter(|&(_, &z)| {
                    let bed = set.beds[&z].0;
                    self.reach.region(&self.map, bed) == Some(region)
                        && self.may_take_room(cid, bed)
                })
                .min_by_key(|&(_, &z)| {
                    let bed = set.beds[&z].0;
                    (
                        self.place_scores(cid, &rules, bed, set),
                        self.room_cost(cid, at, bed),
                    )
                })
                .map(|(i, _)| i);
            let Some(i) = nearest else {
                continue;
            };
            let zone = free.swap_remove(i);
            self.zones.get_mut(zone).expect("live").owner = Some(cid);
            self.rooms_version += 1;
            self.events
                .push(Event::BedroomAssigned { citizen: cid, zone });
        }
    }

    /// Offices to post holders who need one, nearest first.
    fn assign_offices(&mut self) {
        let mut free: Vec<(ZoneId, Pos, u32)> = self
            .zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Office && z.owner.is_none())
            .filter_map(|(id, z)| {
                let at = z.area.min();
                Some((id, at, self.reach.region(&self.map, at)?))
            })
            .collect();
        if free.is_empty() {
            return;
        }
        let mut seekers: Vec<(Vec<u32>, CitizenId)> = self
            .citizens
            .iter()
            .filter(|&(id, c)| {
                !c.no_housing
                    && self.office_of(id).is_none()
                    && self.post_of(id).is_some_and(|p| p.needs_office())
            })
            .map(|(id, _)| (self.rank_of(id, &self.rules_of(id)), id))
            .collect();
        seekers.sort_by_key(|(rank, id)| (rank.clone(), id.index()));
        for (_, cid) in seekers {
            let at = self.citizens.get(cid).expect("live").pos;
            let Some(region) = self.reach.region(&self.map, at) else {
                continue;
            };
            let nearest = free
                .iter()
                .enumerate()
                .filter(|(_, o)| o.2 == region)
                .min_by_key(|(_, o)| (distance(at, o.1), o.1))
                .map(|(i, _)| i);
            let Some(i) = nearest else {
                continue;
            };
            let (zone, _, _) = free.swap_remove(i);
            self.zones.get_mut(zone).expect("live").owner = Some(cid);
            self.rooms_version += 1;
            self.events
                .push(Event::BedroomAssigned { citizen: cid, zone });
            if free.is_empty() {
                break;
            }
        }
    }

    /// Lists, for each housed citizen in a room the rules rank below
    /// another they could have, the move to it. Hand-assigned rooms are
    /// left alone.
    fn list_moves(&mut self, set: &Setting) {
        self.housing_dismissed
            .retain(|&(c, z)| self.citizens.contains(c) && self.zones.contains(z));
        let mut moves = Vec::new();
        let free: Vec<ZoneId> = set
            .beds
            .keys()
            .copied()
            .filter(|&id| {
                self.zones
                    .get(id)
                    .is_some_and(|z| z.owner.is_none() && z.shared.is_empty())
            })
            .collect();
        let ids: Vec<CitizenId> = self.citizens.iter().map(|(id, _)| id).collect();
        for cid in ids {
            if moves.len() >= MOVES_LISTED {
                break;
            }
            let rules = self.rules_of(cid);
            if !rules.iter().any(|r| r.places()) || self.citizens.get(cid).expect("live").no_housing
            {
                continue;
            }
            let Some(from) = self.sleeps_in(cid) else {
                continue;
            };
            if self.zones.get(from).expect("live").locked {
                continue;
            }
            let at = self.citizens.get(cid).expect("live").pos;
            let Some(region) = self.reach.region(&self.map, at) else {
                continue;
            };
            let mut options = free.clone();
            if rules.contains(&HousingRule::Family) {
                options.extend(
                    self.kin_of(cid, set)
                        .into_iter()
                        .filter(|&k| self.kin_share(cid, k))
                        .filter_map(|k| self.sleeps_in(k))
                        .filter(|&z| z != from && self.spare_bed(z, set)),
                );
            }
            let Some(&(from_bed, _)) = set.beds.get(&from) else {
                continue;
            };
            let here = self.place_scores(cid, &rules, from_bed, set);
            let placing: Vec<HousingRule> = rules.iter().copied().filter(|r| r.places()).collect();
            let best = options
                .into_iter()
                .filter(|z| !self.housing_dismissed.contains(&(cid, *z)))
                .filter(|z| {
                    let bed = set.beds[z].0;
                    self.reach.region(&self.map, bed) == Some(region)
                        && self.may_take_room(cid, bed)
                })
                .filter_map(|z| {
                    let there = self.place_scores(cid, &rules, set.beds[&z].0, set);
                    let why = better(&placing, &here, &there)?;
                    Some((there, z, why))
                })
                .min_by_key(|(there, z, _)| (there.clone(), z.index()));
            if let Some((_, to, why)) = best {
                moves.push(HousingMove {
                    citizen: cid,
                    from,
                    to,
                    why,
                });
            }
        }
        self.housing_moves = moves;
    }

    /// Takes one listed move, if the rooms are still as listed.
    fn apply_move(&mut self, mv: HousingMove) {
        let set = self.housing_setting();
        let Some(c) = self.citizens.get(mv.citizen) else {
            return;
        };
        if c.no_housing || self.sleeps_in(mv.citizen) != Some(mv.from) {
            return;
        }
        let Some(to) = self.zones.get(mv.to) else {
            return;
        };
        let free = to.owner.is_none() && to.shared.is_empty();
        if !free && !self.spare_bed(mv.to, &set) {
            return;
        }
        self.leave_shares(mv.citizen);
        if let Some(z) = self.zones.get_mut(mv.from)
            && z.owner == Some(mv.citizen)
        {
            z.owner = None;
            z.locked = false;
        }
        let z = self.zones.get_mut(mv.to).expect("checked");
        if free {
            z.owner = Some(mv.citizen);
        } else {
            z.shared.push(mv.citizen);
        }
        self.rooms_version += 1;
        self.events.push(Event::BedroomAssigned {
            citizen: mv.citizen,
            zone: mv.to,
        });
    }

    /// Whether a tomb zone already holds one of `person`'s kin.
    pub(super) fn tomb_has_kin(&self, zone: ZoneId, person: PersonId) -> bool {
        let Some(z) = self.zones.get(zone) else {
            return false;
        };
        let me = self.people.get(person);
        z.area
            .positions()
            .filter_map(|p| self.tombs.get(&p))
            .any(|&g| {
                let other = self.people.get(g);
                me.partner == Some(g)
                    || me.mother == Some(g)
                    || me.father == Some(g)
                    || other.mother == Some(person)
                    || other.father == Some(person)
            })
    }

    /// Whether the colony's rules keep the dead with their kin.
    pub(super) fn buries_with_kin(&self) -> bool {
        self.housing.has(HousingRule::Family)
    }
}

/// The first placing rule on which `there` beats `here` by enough, if no
/// earlier one makes it worse.
fn better(placing: &[HousingRule], here: &[u32], there: &[u32]) -> Option<MoveWhy> {
    for ((rule, &h), &t) in placing.iter().zip(here).zip(there) {
        if t + rule.gain() <= h {
            return Some(rule.why());
        }
        if t > h {
            return None;
        }
    }
    None
}

impl World {
    /// Whether the citizen may be given the room at `bed`. A district
    /// with housing rules of its own lets its citizens take any room.
    fn may_take_room(&self, cid: CitizenId, bed: Pos) -> bool {
        self.district_housing(cid).is_some() || self.may_work(cid, bed)
    }

    /// Distance to a room, with rooms outside the citizen's district
    /// last.
    fn room_cost(&self, cid: CitizenId, at: Pos, bed: Pos) -> i32 {
        let outside = self.district_housing(cid).is_some() && !self.may_work_at_all(cid, bed);
        distance(at, bed) + if outside { 10_000 } else { 0 }
    }

    fn district_housing(&self, cid: CitizenId) -> Option<&Housing> {
        let burrow = self.citizens.get(cid)?.burrow?;
        self.burrows.get(&burrow)?.housing.as_ref()
    }

    fn may_work_at_all(&self, cid: CitizenId, at: Pos) -> bool {
        self.citizens
            .get(cid)
            .is_some_and(|c| c.may_work_at(&self.burrows, at))
    }
}

fn distance(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs() + 4 * (a.z - b.z).abs()
}
