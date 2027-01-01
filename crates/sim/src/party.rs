//! Parties: people on the move over the world map with a purpose (see
//! 14). A party walks a fixed route region by region, a region taking its
//! crossing days, and every day it is a day nearer, so it cannot stall.

use crate::people::PersonId;
use crate::settlement::{SettlementId, WorldMap};
use crate::treaty::TreatyKind;

pub type PartyId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Purpose {
    /// Leaving a town to live in the colony.
    Migrants,
    /// Independent travellers seeking a new home.
    Defectors(Shelter),
    /// A citizen sent to a town to ask for a treaty. Its route runs from
    /// the colony to the town.
    Envoy,
    /// A trader from a town with goods for the colony.
    Caravan,
    /// Fighters out to loot the colony.
    Raid,
    /// A few who mean to slip in unseen (see `world/threats.rs`).
    Sneak(Threat),
    /// A noble sent by the realm to take the noble post.
    Noble,
    /// Guests bound for the tavern, who stay a few days and go home.
    Visitor(VisitorKind),
    /// A squad of the colony sent to a town (see `world/missions.rs`).
    Mission(MissionKind),
    /// The ruler of the realm, come to live in the colony.
    Ruler,
}

/// What a squad is sent to a town to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MissionKind {
    /// Take goods from the town.
    Raid,
    /// Demand goods of a realm the colony is at war with.
    Tribute,
    /// Bring home a child the town's realm carried off.
    Rescue,
    /// Take back an artifact the town holds.
    Recover,
    /// Hold the town for a month, so it pays the colony tribute.
    Conquer,
}

impl MissionKind {
    pub const ALL: [MissionKind; 5] = [
        MissionKind::Raid,
        MissionKind::Tribute,
        MissionKind::Rescue,
        MissionKind::Recover,
        MissionKind::Conquer,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MissionKind::Raid => "Raid",
            MissionKind::Tribute => "Demand tribute",
            MissionKind::Rescue => "Rescue",
            MissionKind::Recover => "Recover",
            MissionKind::Conquer => "Conquer",
        }
    }
}

/// What a sneaking party is after.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Threat {
    /// Takes goods or a book from the stockpiles and runs.
    Thief,
    /// Carries off a child found alone.
    Snatcher,
    /// Lies in wait at the edge and strikes whoever passes.
    Ambush,
    /// Slips in for the First Star, from the wearer's hand or where it lies.
    RingThief,
}

impl Threat {
    pub fn name(self) -> &'static str {
        match self {
            Threat::Thief => "Thief",
            Threat::Snatcher => "Snatcher",
            Threat::Ambush => "Ambusher",
            Threat::RingThief => "Ring thief",
        }
    }
}

/// What sort of guests they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum VisitorKind {
    Performer,
    Scholar,
    Mercenary,
    MonsterHunter,
    /// Who comes with the noble to a town or city.
    Household,
}

impl VisitorKind {
    pub fn name(self) -> &'static str {
        match self {
            VisitorKind::Performer => "performer",
            VisitorKind::Scholar => "scholar",
            VisitorKind::Mercenary => "mercenary",
            VisitorKind::MonsterHunter => "monster hunter",
            VisitorKind::Household => "attendant",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            VisitorKind::Performer => "performers",
            VisitorKind::Scholar => "scholars",
            VisitorKind::Mercenary => "mercenaries",
            VisitorKind::MonsterHunter => "monster hunters",
            VisitorKind::Household => "attendants",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Shelter {
    Wandering,
    Colony,
    Town(SettlementId),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Party {
    pub id: PartyId,
    pub purpose: Purpose,
    pub members: Vec<PersonId>,
    /// The town it set out from. Ordinary migrants may go back there.
    pub from: SettlementId,
    /// Regions from where it set out to where it is going, both included.
    pub route: Vec<(u32, u32)>,
    /// The region of the route it is crossing now.
    pub leg: usize,
    /// Days left to cross it.
    pub days_left: u8,
    /// Ordinary migrants walking back to `from` or on to `bound_for`,
    /// not to the colony.
    pub homeward: bool,
    /// The other town it walks on to when it passes the colony by.
    pub bound_for: Option<SettlementId>,
    /// What an envoy asks for.
    pub treaty: Option<TreatyKind>,
    /// The town's answer to an envoy, once it has given it.
    pub agreed: Option<bool>,
}

impl Party {
    pub fn new(
        id: PartyId,
        purpose: Purpose,
        members: Vec<PersonId>,
        from: SettlementId,
        route: Vec<(u32, u32)>,
        map: &WorldMap,
    ) -> Party {
        let mut party = Party {
            id,
            purpose,
            members,
            from,
            route,
            leg: 0,
            days_left: 0,
            homeward: false,
            bound_for: None,
            treaty: None,
            agreed: None,
        };
        party.enter(1, map);
        party
    }

    fn enter(&mut self, leg: usize, map: &WorldMap) {
        self.leg = leg;
        self.days_left = self.route.get(leg).map_or(0, |&(x, y)| map.crossing(x, y));
    }

    /// At the end of its route.
    pub fn arrived(&self) -> bool {
        self.leg >= self.route.len()
    }

    /// At the colony end of its walk: migrants and caravans when they
    /// arrive, envoys when they come back.
    pub fn bound_for_colony(&self) -> bool {
        self.homeward == self.walks_out()
    }

    /// Its route runs from the colony to the town.
    fn walks_out(&self) -> bool {
        matches!(self.purpose, Purpose::Envoy | Purpose::Mission(_))
    }

    /// One day's walk.
    pub fn walk(&mut self, map: &WorldMap) {
        if self.arrived() {
            return;
        }
        self.days_left -= 1;
        if self.days_left == 0 {
            self.enter(self.leg + 1, map);
        }
    }

    pub(crate) fn head_for(&mut self, shelter: Shelter, route: Vec<(u32, u32)>, map: &WorldMap) {
        self.purpose = Purpose::Defectors(shelter);
        self.route = route;
        self.enter(1, map);
    }

    /// Turns round and walks the way it came.
    pub fn turn_back(&mut self, map: &WorldMap) {
        self.route.reverse();
        self.homeward = !self.homeward;
        self.enter(1, map);
    }

    /// Walks on from the colony to settle in another town.
    pub fn pass_on(&mut self, to: SettlementId, route: Vec<(u32, u32)>, map: &WorldMap) {
        self.route = route;
        self.homeward = true;
        self.bound_for = Some(to);
        self.enter(1, map);
    }

    /// The town it settles in when it arrives homeward.
    pub fn destination(&self) -> SettlementId {
        self.bound_for.unwrap_or(self.from)
    }

    pub fn days_to_go(&self, map: &WorldMap) -> u32 {
        if self.arrived() {
            return 0;
        }
        u32::from(self.days_left)
            + self.route[self.leg + 1..]
                .iter()
                .map(|&(x, y)| u32::from(map.crossing(x, y)))
                .sum::<u32>()
    }

    /// The region it walks in from at the end of its route.
    pub fn last_step(&self) -> (u32, u32) {
        let n = self.route.len();
        self.route[n.saturating_sub(2)]
    }

    /// Where it is now.
    pub fn at(&self) -> (u32, u32) {
        self.route[self.leg.min(self.route.len() - 1)]
    }

    /// Walking a region it can cross, with days left that fit it.
    pub fn moving(&self, map: &WorldMap) -> bool {
        if self.arrived() {
            return true;
        }
        let (x, y) = self.route[self.leg];
        let cost = map.crossing(x, y);
        self.leg >= 1 && self.days_left >= 1 && self.days_left <= cost
    }
}
