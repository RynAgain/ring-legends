//! Rank and nobles (see 10 and 15). The colony's rank rises with its
//! wealth and people. From a barony on, the realm nearest the colony
//! sends a noble, who takes the noble post. A noble makes one demand at a
//! time, with a deadline; the colony is told up front what failing costs:
//! the noble's mood and the colony's standing with the realm. Never jail
//! or violence.

use super::mood::ThoughtKind;
use super::posts::Post;
use super::{CitizenId, SEASON_TICKS, World, ZoneKind};
use crate::{
    Event, FactionId, Happened, Home, ItemKind, MaterialId, Purpose, Rng, SettlementId,
    material as m,
};

const DEMAND_SALT: u64 = 0x4b1d_9a3c_07e2_5f68;
const NOBLE_SALT: u64 = 0x7c52_e0a1_d396_b84f;
/// Days a demand waits before it is judged.
pub const DEMAND_DAYS: u64 = 10;
/// Standing lost with the noble's realm when a demand fails, and gained
/// when it is met.
pub const DEMAND_FAILED_STANDING: i8 = 4;
pub const DEMAND_MET_STANDING: i8 = 2;
/// Wealth that earns each rank, as multiples of the migrant wave step.
const BARONY_WEALTH: u64 = super::wealth::WAVE_WEALTH;
const COUNTY_WEALTH: u64 = 3 * super::wealth::WAVE_WEALTH;
const DUCHY_WEALTH: u64 = 6 * super::wealth::WAVE_WEALTH;
/// Goods a noble may ban the export of.
const BANNABLE: [MaterialId; 5] = [m::WOOD, m::STONE, m::METAL, m::CLOTH, m::LEATHER];

/// Whether selling `sold` counts as selling `named`, in a ban or a town's
/// request: metal means a bar of any metal, wood and planks any kind.
pub(super) fn covers(named: MaterialId, sold: MaterialId) -> bool {
    named == sold || (matches!(named, m::METAL | m::WOOD | m::PLANKS) && m::class(sold) == named)
}
/// Items a noble may ask to see made.
const MAKEABLE: [ItemKind; 5] = [
    ItemKind::Barrel,
    ItemKind::Stool,
    ItemKind::Ladder,
    ItemKind::Pick,
    ItemKind::Axe,
];
/// Rooms a noble may ask for.
const ROOMS: [ZoneKind; 3] = [ZoneKind::Bedroom, ZoneKind::Dormitory, ZoneKind::Hospital];

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Rank {
    Outpost,
    Barony,
    County,
    Duchy,
}

impl Rank {
    pub fn name(self) -> &'static str {
        match self {
            Rank::Outpost => "Outpost",
            Rank::Barony => "Barony",
            Rank::County => "County",
            Rank::Duchy => "Duchy",
        }
    }

    /// What the noble of this rank is called.
    pub fn title(self) -> &'static str {
        match self {
            Rank::Outpost => "Noble",
            Rank::Barony => "Baron",
            Rank::County => "Count",
            Rank::Duchy => "Duke",
        }
    }

    /// The rank after this one.
    pub fn next(self) -> Option<Rank> {
        match self {
            Rank::Outpost => Some(Rank::Barony),
            Rank::Barony => Some(Rank::County),
            Rank::County => Some(Rank::Duchy),
            Rank::Duchy => None,
        }
    }

    /// Wealth and citizens needed to reach this rank.
    pub fn needs(self) -> (u64, usize) {
        match self {
            Rank::Outpost => (0, 0),
            Rank::Barony => (BARONY_WEALTH, 10),
            Rank::County => (COUNTY_WEALTH, 20),
            Rank::Duchy => (DUCHY_WEALTH, 30),
        }
    }
}

/// A place the colony has to keep working to rise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Tavern,
    Temple,
    /// A trade depot, with a broker to run it.
    Depot,
    /// A guild and its hall.
    GuildHall,
    /// A library with a book in it.
    Library,
    Hospital,
    Barracks,
    Vault,
}

impl Place {
    pub const ALL: [Place; 8] = [
        Place::Tavern,
        Place::Temple,
        Place::Depot,
        Place::GuildHall,
        Place::Library,
        Place::Hospital,
        Place::Barracks,
        Place::Vault,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Place::Tavern => "tavern",
            Place::Temple => "temple",
            Place::Depot => "depot with a broker",
            Place::GuildHall => "guildhall",
            Place::Library => "library with a book",
            Place::Hospital => "hospital",
            Place::Barracks => "barracks",
            Place::Vault => "vault",
        }
    }
}

/// What a noble asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Ask {
    /// A zone of this kind covering at least this many tiles.
    Room { kind: ZoneKind, tiles: u16 },
    /// This many items of the kind standing in the colony in all.
    Make { kind: ItemKind, total: u16 },
    /// No export of this good until the deadline.
    NoExport { material: MaterialId },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Demand {
    pub ask: Ask,
    /// The realm whose standing is at stake.
    pub realm: FactionId,
    pub deadline: u64,
    /// An export ban was broken.
    pub broken: bool,
}

impl World {
    pub fn rank(&self) -> Rank {
        self.rank
    }

    pub fn noble(&self) -> Option<CitizenId> {
        self.holder(Post::Noble)
    }

    pub fn demand(&self) -> Option<&Demand> {
        self.demand.as_ref()
    }

    /// Whether nobles may ban exports (a policy of the colony).
    pub fn allows_bans(&self) -> bool {
        self.allow_bans
    }

    /// Whether a noble's mandate bans exporting the good now. Trade code
    /// asks this before it sells.
    pub fn export_banned(&self, material: MaterialId) -> bool {
        self.demand.is_some_and(
            |d| matches!(d.ask, Ask::NoExport { material: banned } if covers(banned, material)),
        )
    }

    /// Trade code calls this when a banned good is sold abroad anyway.
    pub fn note_export(&mut self, material: MaterialId) {
        if self.export_banned(material)
            && let Some(d) = &mut self.demand
        {
            d.broken = true;
        }
    }

    pub(super) fn set_allow_bans(&mut self, on: bool) {
        self.allow_bans = on;
    }

    /// Whether the demand is met now (a ban is met only by the deadline).
    pub fn demand_met(&self, d: &Demand) -> bool {
        match d.ask {
            Ask::Room { kind, tiles } => self
                .zones
                .iter()
                .any(|(_, z)| z.kind == kind && z.area.positions().count() >= usize::from(tiles)),
            Ask::Make { kind, total } => self.items_of(kind) >= u32::from(total),
            Ask::NoExport { .. } => false,
        }
    }

    /// Whether the place stands and can be used now.
    pub fn place_works(&self, place: Place) -> bool {
        let zone = |kind| {
            self.zones
                .iter()
                .any(|(_, z)| z.kind == kind && z.area.positions().any(|p| self.map.walkable(p)))
        };
        match place {
            Place::Tavern => zone(ZoneKind::Tavern),
            Place::Temple => zone(ZoneKind::Temple),
            Place::Depot => self.depot().is_some() && self.has_post(Post::Broker),
            Place::GuildHall => self.guilds.iter().any(|g| g.hall),
            Place::Library => (self.zones.iter())
                .any(|(id, z)| z.kind == ZoneKind::Library && !self.zone_books(id).is_empty()),
            Place::Hospital => zone(ZoneKind::Hospital),
            Place::Barracks => zone(ZoneKind::Barracks),
            Place::Vault => zone(ZoneKind::Vault),
        }
    }

    fn items_of(&self, kind: ItemKind) -> u32 {
        self.items.iter().filter(|(_, i)| i.kind == kind).count() as u32
    }

    /// Each season the colony may rise a rank.
    pub(super) fn rise_rank(&mut self) {
        let Some(next) = self.rank.next() else {
            return;
        };
        let (wealth, people) = next.needs();
        let now = self.wealth_log.last().copied().unwrap_or(0);
        if now < wealth || self.citizens.len() < people {
            return;
        }
        self.rank = next;
        if let Some(realm) = self.ruling_realm().map(|(_, f)| f) {
            self.chronicle(Happened::ColonyRose { rank: next, realm });
        }
        self.events.push(Event::RankRose { rank: next });
        if next == Rank::Duchy {
            self.events.push(Event::MonarchArrived);
        }
    }

    /// The nearest town of a realm of Men, and its realm: the one that
    /// rules the colony's lands.
    pub(super) fn ruling_realm(&self) -> Option<(SettlementId, FactionId)> {
        let map = &self.world_map;
        (0..map.settlements.len())
            .filter(|&t| !map.factions[usize::from(map.settlements[t].faction)].is_warren())
            .filter_map(|t| Some((map.days_away[t]?, t)))
            .min()
            .map(|(_, t)| (t as SettlementId, map.settlements[t].faction))
    }

    /// With no noble, the ruling realm sends one once the colony is a
    /// barony.
    pub(super) fn send_noble(&mut self) {
        if self.rank < Rank::Barony
            || self.has_post(Post::Noble)
            || self.lost
            || self.citizens.is_empty()
            || self.under_raid()
            || self
                .world_map
                .parties
                .iter()
                .any(|p| p.purpose == Purpose::Noble)
        {
            return;
        }
        let Some((town, _)) = self.ruling_realm() else {
            return;
        };
        let t = &self.world_map.settlements[usize::from(town)];
        let Some(route) = self.world_map.route((t.x, t.y), self.world_map.site) else {
            return;
        };
        if route.len() < 2 {
            return;
        }
        let rulers = crate::rule::rulers(&self.world_map.factions);
        let adults: Vec<_> = self
            .people
            .adults_at(Home::Town(town))
            .into_iter()
            .filter(|p| !self.people.get(*p).demon && !rulers.contains(p))
            .collect();
        if adults.is_empty() {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ NOBLE_SALT);
        let pick = adults[rng.range_i32(0, adults.len() as i32) as usize];
        self.set_out(Purpose::Noble, vec![pick], town, route);
    }

    /// The noble walks in and takes the post.
    pub(super) fn noble_arrives(&mut self, party: &crate::Party, at: crate::Pos) {
        self.welcome_party(party, at);
        let person = party.members[0];
        let found = self
            .citizens
            .iter()
            .find(|(_, c)| c.person == Some(person))
            .map(|(id, _)| id);
        if let Some(citizen) = found {
            self.posts[Post::Noble.code()] = Some(citizen);
            self.events.push(Event::NobleArrived { citizen });
        }
    }

    /// Each season a noble with no demand makes one.
    pub(super) fn make_demand(&mut self) {
        if self.demand.is_some() || !self.has_post(Post::Noble) {
            return;
        }
        let Some((_, realm)) = self.ruling_realm() else {
            return;
        };
        let n = self.rank as u16;
        let mut rng = Rng::mixed(self.tick ^ DEMAND_SALT);
        let roll = rng.range_i32(0, if self.allow_bans { 3 } else { 2 });
        let ask = match roll {
            0 => Ask::Room {
                kind: ROOMS[rng.range_i32(0, ROOMS.len() as i32) as usize],
                tiles: 4 + 4 * n,
            },
            1 => {
                let kind = MAKEABLE[rng.range_i32(0, MAKEABLE.len() as i32) as usize];
                Ask::Make {
                    kind,
                    total: self.items_of(kind) as u16 + 1 + n,
                }
            }
            _ => Ask::NoExport {
                material: BANNABLE[rng.range_i32(0, BANNABLE.len() as i32) as usize],
            },
        };
        let demand = Demand {
            ask,
            realm,
            deadline: self.tick + DEMAND_DAYS * crate::DAY_TICKS,
            broken: false,
        };
        self.demand = Some(demand);
        self.events.push(Event::DemandMade { ask, realm });
    }

    /// Once a day: a demand met is thanked, one past its deadline (or
    /// refused) is paid for, and one whose noble is gone is dropped.
    pub(super) fn judge_demand(&mut self) {
        let Some(d) = self.demand else {
            return;
        };
        if !self.has_post(Post::Noble) {
            self.demand = None;
            return;
        }
        let ban = matches!(d.ask, Ask::NoExport { .. });
        let due = self.tick >= d.deadline;
        if d.broken || (due && !ban && !self.demand_met(&d)) {
            self.fail_demand();
        } else if (ban && due) || (!ban && self.demand_met(&d)) {
            self.demand = None;
            self.noble_thinks(ThoughtKind::DemandMet);
            self.add_standing(d.realm, DEMAND_MET_STANDING);
            self.events.push(Event::DemandMet { ask: d.ask });
        }
    }

    /// The player refuses the demand now, taking what failing costs.
    pub(super) fn refuse_demand(&mut self) {
        if self.demand.is_some() {
            self.fail_demand();
        }
    }

    fn fail_demand(&mut self) {
        let Some(d) = self.demand.take() else {
            return;
        };
        self.noble_thinks(ThoughtKind::DemandFailed);
        self.add_standing(d.realm, -DEMAND_FAILED_STANDING);
        self.events.push(Event::DemandFailed { ask: d.ask });
    }

    fn noble_thinks(&mut self, kind: ThoughtKind) {
        let now = self.tick;
        if let Some(c) = self
            .holder(Post::Noble)
            .and_then(|id| self.citizens.get_mut(id))
        {
            c.feelings.think(kind, now);
        }
    }

    /// The noble post needs a barony.
    pub(super) fn nobles_consistent(&self) -> bool {
        !self.has_post(Post::Noble) || self.rank >= Rank::Barony
    }
}

const _: () = assert!(DEMAND_DAYS * crate::DAY_TICKS < SEASON_TICKS);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::hall;
    use crate::{Area, Command, Pos};

    #[test]
    fn a_place_works_once_it_is_zoned() {
        let mut w = hall();
        assert!(Place::ALL.iter().all(|&p| !w.place_works(p)));
        let at = Pos::new(2, 2, crate::world::testkit::Z);
        w.submit(Command::SetZone {
            area: Area::new(at, at),
            zone: Some(ZoneKind::Tavern),
        });
        w.apply_pending();
        assert!(w.place_works(Place::Tavern));
        assert!(!w.place_works(Place::Temple));
    }

    #[test]
    fn a_ban_on_metal_covers_a_bar_of_any_metal_and_no_other_good() {
        let mut w = hall();
        w.demand = Some(Demand {
            ask: Ask::NoExport { material: m::METAL },
            realm: 0,
            deadline: 1,
            broken: false,
        });
        for bar in [m::METAL, m::COPPER_BAR, m::TIN_BAR, m::IRON_BAR] {
            assert!(w.export_banned(bar), "{bar}");
        }
        for other in [m::ORE, m::GOLD, m::WOOD] {
            assert!(!w.export_banned(other), "{other}");
        }
        w.note_export(m::TIN_BAR);
        assert!(w.demand.is_some_and(|d| d.broken));
    }

    #[test]
    fn a_ban_on_wood_or_planks_covers_every_kind() {
        for kind in m::WOOD_KINDS {
            assert!(covers(m::WOOD, kind), "{kind}");
            assert!(covers(m::PLANKS, m::planks_of(kind)), "{kind}");
            assert!(!covers(m::WOOD, m::planks_of(kind)), "{kind}");
            assert!(!covers(m::PLANKS, kind), "{kind}");
            assert!(!covers(kind, m::WOOD), "{kind}");
        }
    }

    #[test]
    fn a_ban_on_stone_still_names_only_plain_stone() {
        assert!(covers(m::STONE, m::STONE));
        assert!(!covers(m::STONE, m::GRANITE));
        assert!(!covers(m::IRON_BAR, m::TIN_BAR));
    }
}
