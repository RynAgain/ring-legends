//! Rank and nobles (see 10 and 15). The colony's rank rises with its
//! wealth, people and working places. From a village on, the realm nearest the colony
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

/// Stages of the colony, saved by position.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Rank {
    Settlement,
    Village,
    Town,
    City,
    Capital,
}

/// What a stage takes and brings.
pub struct RankStage {
    pub rank: Rank,
    pub name: &'static str,
    /// What the noble is called at this stage.
    pub title: &'static str,
    pub wealth: u64,
    pub people: usize,
    /// Places this stage adds to those that must work.
    pub places: &'static [Place],
    /// Families a season who ask to join. Not read yet.
    pub newcomers: u8,
}

/// The ladder, lowest first.
pub const STAGES: [RankStage; 5] = [
    RankStage {
        rank: Rank::Settlement,
        name: "Settlement",
        title: "Noble",
        wealth: 0,
        people: 0,
        places: &[],
        newcomers: 1,
    },
    RankStage {
        rank: Rank::Village,
        name: "Village",
        title: "Baron",
        wealth: 6_000,
        people: 20,
        places: &[Place::Tavern, Place::Temple],
        newcomers: 1,
    },
    RankStage {
        rank: Rank::Town,
        name: "Town",
        title: "Count",
        wealth: 14_000,
        people: 45,
        places: &[Place::Depot, Place::GuildHall],
        newcomers: 2,
    },
    RankStage {
        rank: Rank::City,
        name: "City",
        title: "Duke",
        wealth: 30_000,
        people: 75,
        places: &[Place::Library, Place::Hospital],
        newcomers: 2,
    },
    RankStage {
        rank: Rank::Capital,
        name: "Capital",
        title: "Duke",
        wealth: 60_000,
        people: 110,
        places: &[Place::Barracks, Place::Vault],
        newcomers: 3,
    },
];

impl Rank {
    pub fn stage(self) -> &'static RankStage {
        &STAGES[self as usize]
    }

    pub fn name(self) -> &'static str {
        self.stage().name
    }

    /// What the noble of this rank is called.
    pub fn title(self) -> &'static str {
        self.stage().title
    }

    /// The rank after this one.
    pub fn next(self) -> Option<Rank> {
        STAGES.get(self as usize + 1).map(|s| s.rank)
    }

    /// Wealth and citizens needed to reach this rank.
    pub fn needs(self) -> (u64, usize) {
        (self.stage().wealth, self.stage().people)
    }

    /// Every place that must work to reach this rank.
    pub fn places(self) -> impl Iterator<Item = Place> {
        STAGES[..=self as usize]
            .iter()
            .flat_map(|s| s.places.iter().copied())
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
        if now < wealth
            || self.citizens.len() < people
            || !next.places().all(|p| self.place_works(p))
        {
            return;
        }
        self.rank = next;
        if let Some(realm) = self.ruling_realm().map(|(_, f)| f) {
            self.chronicle(Happened::ColonyRose { rank: next, realm });
        }
        self.events.push(Event::RankRose { rank: next });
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
    /// village.
    pub(super) fn send_noble(&mut self) {
        if self.rank < Rank::Village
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

    /// The noble post needs a village.
    pub(super) fn nobles_consistent(&self) -> bool {
        !self.has_post(Post::Noble) || self.rank >= Rank::Village
    }
}

const _: () = assert!(DEMAND_DAYS * crate::DAY_TICKS < SEASON_TICKS);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::guilds::Guild;
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{ATLAS_SIZES, Area, Atlas, Command, Furniture, Pos};

    fn zoned(w: &mut World, kind: ZoneKind, x: i32) {
        let at = Pos::new(x, 4, Z);
        w.submit(Command::SetZone {
            area: Area::new(at, at),
            zone: Some(kind),
        });
        w.apply_pending();
    }

    #[test]
    fn each_stage_waits_for_its_places() {
        let mut w = hall();
        let atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        w.set_people(atlas.people.clone());
        let ids: Vec<_> = (0..110).map(|i| citizen(&mut w, i % 40, i / 40)).collect();
        w.wealth_log.push(u64::MAX);
        let rise = |w: &mut World, to: Rank| {
            w.rise_rank();
            assert_eq!(w.rank(), to);
        };
        rise(&mut w, Rank::Settlement);
        zoned(&mut w, ZoneKind::Tavern, 1);
        rise(&mut w, Rank::Settlement);
        zoned(&mut w, ZoneKind::Temple, 3);
        rise(&mut w, Rank::Village);

        w.furniture.insert(Pos::new(5, 6, Z), Furniture::Depot);
        w.guilds.push(Guild {
            labor: 0,
            members: Vec::new(),
            tiles: 1,
            deadline: None,
            rest_until: 0,
            hall: true,
        });
        rise(&mut w, Rank::Village);
        w.posts[Post::Broker.code()] = Some(ids[0]);
        rise(&mut w, Rank::Town);

        zoned(&mut w, ZoneKind::Library, 7);
        zoned(&mut w, ZoneKind::Hospital, 9);
        rise(&mut w, Rank::Town);
        w.book_item(Pos::new(7, 4, Z), 0);
        rise(&mut w, Rank::City);

        zoned(&mut w, ZoneKind::Barracks, 11);
        rise(&mut w, Rank::City);
        zoned(&mut w, ZoneKind::Vault, 13);
        rise(&mut w, Rank::Capital);
        assert_eq!(Rank::Capital.next(), None);
    }

    #[test]
    fn a_rank_saved_before_the_five_keeps_its_step() {
        let mut w = hall();
        // The third of the old four, Duchy, is City, not Capital.
        w.rank = Rank::City;
        assert_eq!(w.rank as u8, 3);
        let old = World::load_bytes(&w.save_bytes_as(87)).expect("loads");
        assert_eq!(old.rank(), Rank::City);
    }

    #[test]
    fn a_place_works_once_it_is_zoned() {
        let mut w = hall();
        assert!(Place::ALL.iter().all(|&p| !w.place_works(p)));
        let at = Pos::new(2, 2, Z);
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
