//! Rank and nobles (see 10 and 15). The colony's rank rises with its
//! wealth, people and working places. From a village on, the realm nearest the colony
//! sends a noble, who takes the noble post. A noble makes one demand at a
//! time, with a deadline; the colony is told up front what failing costs:
//! the noble's mood and the colony's standing with the realm. Never jail
//! or violence.

use super::mood::ThoughtKind;
use super::posts::Post;
use super::{CitizenId, CourtNeed, SEASON_TICKS, World, ZoneKind};
use super::{Furniture, unit_value};
use crate::LifeStage;
use crate::{
    Event, FactionId, Happened, Home, ItemKind, MaterialId, PersonId, Purpose, Rng, SettlementId,
    VisitorKind, WorkshopKind, material as m,
};

const DEMAND_SALT: u64 = 0x4b1d_9a3c_07e2_5f68;
const POST_DEMAND_SALT: u64 = 0x2f91_c6d4_7a08_b3e5;
const NOBLE_SALT: u64 = 0x7c52_e0a1_d396_b84f;
/// Days a demand waits before it is judged.
pub const DEMAND_DAYS: u64 = 10;
/// Standing lost with the noble's realm when a demand fails, and gained
/// when it is met.
pub const DEMAND_FAILED_STANDING: i8 = 4;
pub const DEMAND_MET_STANDING: i8 = 2;
/// Tiles a ruler asks of a room beyond what a noble of the rank does.
const RULER_EXTRA_TILES: u16 = 8;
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
/// Jewellery a noble may ask for too, once a jeweler's workshop stands.
pub(super) const ADORNMENTS: [ItemKind; 2] = [ItemKind::PlainRing, ItemKind::PlainAmulet];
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
    /// Families a season who ask to join.
    pub newcomers: u8,
    /// Attendants who come with the noble and stay as guests.
    pub household: u8,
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
        household: 0,
    },
    RankStage {
        rank: Rank::Village,
        name: "Village",
        title: "Baron",
        wealth: 6_000,
        people: 20,
        places: &[Place::Tavern, Place::Temple],
        newcomers: 1,
        household: 0,
    },
    RankStage {
        rank: Rank::Town,
        name: "Town",
        title: "Count",
        wealth: 14_000,
        people: 45,
        places: &[Place::Depot, Place::GuildHall],
        newcomers: 2,
        household: 2,
    },
    RankStage {
        rank: Rank::City,
        name: "City",
        title: "Duke",
        wealth: 30_000,
        people: 75,
        places: &[Place::Library, Place::Hospital],
        newcomers: 2,
        household: 3,
    },
    RankStage {
        rank: Rank::Capital,
        name: "Capital",
        title: "Duke",
        wealth: 60_000,
        people: 110,
        places: &[Place::Barracks, Place::Vault],
        newcomers: 3,
        household: 3,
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

    /// The room, in tiles, and the count of new items a noble of this
    /// rank asks for.
    pub fn noble_asks(self) -> (u16, u16) {
        let n = self as u16;
        (8 * n, 2 * n)
    }

    /// The count of new jewellery a noble of this rank asks for. It takes
    /// dearer metal than the other things, so it is half as many.
    pub fn jewel_asks(self) -> u16 {
        self.noble_asks().1 / 2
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
    /// This many beds in the colony.
    Beds { total: u16 },
    /// This many workshops in the colony.
    Workshops { total: u16 },
    /// Free goods worth at least this much in the piles.
    Goods { worth: u64 },
    /// A room or seat of the court the ruler has lost.
    Court(CourtNeed),
}

/// Demands open at once in the colony, guilds apart.
pub const MOST_DEMANDS: usize = 2;
/// Trade goods a broker asks for, more for each rank.
const GOODS_STEP: u64 = 25;

/// What the holder of a post asks for. It stays with the post, whoever
/// holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PostDemand {
    pub post: Post,
    pub ask: Ask,
    /// The ruling realm whose standing is at stake, if any rules here.
    pub realm: Option<FactionId>,
    pub deadline: u64,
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
        self.met(d.ask)
    }

    fn met(&self, ask: Ask) -> bool {
        match ask {
            Ask::Room { kind, tiles } => self
                .zones
                .iter()
                .any(|(_, z)| z.kind == kind && z.area.positions().count() >= usize::from(tiles)),
            Ask::Make { kind, total } => self.items_of(kind) >= u32::from(total),
            Ask::NoExport { .. } => false,
            Ask::Beds { total } => self.furniture_count(|f| f == Furniture::Bed) >= total,
            Ask::Workshops { total } => {
                self.furniture_count(|f| matches!(f, Furniture::Workshop(_))) >= total
            }
            Ask::Goods { worth } => self.goods_worth() >= worth,
            Ask::Court(need) => !self.court_needs().contains(&need),
        }
    }

    fn furniture_count(&self, of: impl Fn(Furniture) -> bool) -> u16 {
        self.furniture.values().filter(|&&f| of(f)).count() as u16
    }

    fn goods_worth(&self) -> u64 {
        let stock = self.trade_stock().into_iter();
        stock.map(|(m, n)| u64::from(n) * unit_value(m)).sum()
    }

    pub fn post_demands(&self) -> &[PostDemand] {
        &self.post_demands
    }

    /// Opens a demand of a post, for tests of the panel that shows it.
    pub fn post_demand_for_tests(&mut self, post: Post, ask: Ask) {
        let realm = self.ruling_realm().map(|(_, f)| f);
        let deadline = self.tick + DEMAND_DAYS * crate::DAY_TICKS;
        self.post_demands.push(PostDemand {
            post,
            ask,
            realm,
            deadline,
        });
    }

    /// What the post would ask for now: only what its work is about, and
    /// only from the rank where the post starts to ask.
    fn post_ask(&self, post: Post) -> Option<Ask> {
        let from = match post {
            Post::Leader => Rank::Village,
            Post::Sheriff | Post::Broker => Rank::Town,
            Post::Manager | Post::Bookkeeper | Post::Librarian => Rank::City,
            Post::Liaison | Post::Noble => return None,
        };
        if self.rank < from {
            return None;
        }
        let no_room = |kind| {
            let tiles = 4;
            let ask = Ask::Room { kind, tiles };
            let zoned = (self.zones.iter())
                .any(|(_, z)| z.kind == kind && z.area.positions().count() >= usize::from(tiles));
            (!zoned).then_some(ask)
        };
        match post {
            Post::Leader => {
                let mouths = (self.citizens.iter())
                    .filter(|&(id, _)| self.stage_of(id) != LifeStage::Baby)
                    .count() as u16;
                if self.furniture_count(|f| f == Furniture::Bed) < mouths {
                    Some(Ask::Beds { total: mouths })
                } else {
                    no_room(ZoneKind::Tavern)
                }
            }
            Post::Sheriff => no_room(ZoneKind::Jail),
            Post::Broker => Some(Ask::Goods {
                worth: self.goods_worth() + GOODS_STEP * self.rank as u64,
            }),
            Post::Manager => Some(Ask::Workshops {
                total: self.furniture_count(|f| matches!(f, Furniture::Workshop(_))) + 1,
            }),
            Post::Bookkeeper => no_room(ZoneKind::Office),
            Post::Librarian => no_room(ZoneKind::Library),
            Post::Liaison | Post::Noble => None,
        }
    }

    /// Each season, after the noble, post holders with a want ask for it
    /// while there is room for one more demand.
    pub(super) fn make_post_demands(&mut self) {
        let mut wants: Vec<(Post, Ask)> = Post::ALL
            .into_iter()
            .filter(|&p| self.has_post(p) && self.post_demands.iter().all(|d| d.post != p))
            .filter_map(|p| Some((p, self.post_ask(p)?)))
            .collect();
        let mut rng = Rng::mixed(self.tick ^ POST_DEMAND_SALT);
        let realm = self.ruling_realm().map(|(_, f)| f);
        let deadline = self.tick + DEMAND_DAYS * crate::DAY_TICKS;
        while !wants.is_empty()
            && usize::from(self.demand.is_some()) + self.post_demands.len() < MOST_DEMANDS
        {
            let (post, ask) = wants.swap_remove(rng.range_i32(0, wants.len() as i32) as usize);
            self.post_demands.push(PostDemand {
                post,
                ask,
                realm,
                deadline,
            });
            self.events.push(Event::PostDemandMade { post, ask });
        }
    }

    /// Once a day: each met demand is thanked, each past its deadline
    /// paid for. While nobody holds the post its demand waits, and its
    /// days do not run out.
    pub(super) fn judge_post_demands(&mut self) {
        for d in self.post_demands.clone() {
            if !self.has_post(d.post) {
                if let Some(d) = self.post_demands.iter_mut().find(|o| o.post == d.post) {
                    d.deadline += crate::DAY_TICKS;
                }
                continue;
            }
            let ask = d.ask;
            if self.met(ask) {
                self.close_post_demand(d, ThoughtKind::DemandMet, DEMAND_MET_STANDING);
                self.events.push(Event::PostDemandMet { post: d.post, ask });
            } else if self.tick >= d.deadline {
                self.fail_post_demand(d);
            }
        }
    }

    pub(super) fn refuse_post_demand(&mut self, post: Post) {
        if self.has_post(post)
            && let Some(&d) = self.post_demands.iter().find(|d| d.post == post)
        {
            self.fail_post_demand(d);
        }
    }

    /// Failing costs the holder's mood, and standing unless the realm is
    /// at war with the colony.
    fn fail_post_demand(&mut self, d: PostDemand) {
        let war = d.realm.is_some_and(|r| self.world_map.declared(r));
        let cost = if war { 0 } else { -DEMAND_FAILED_STANDING };
        self.close_post_demand(d, ThoughtKind::DemandFailed, cost);
        self.events.push(Event::PostDemandFailed {
            post: d.post,
            ask: d.ask,
        });
    }

    fn close_post_demand(&mut self, d: PostDemand, thought: ThoughtKind, standing: i8) {
        self.post_demands.retain(|o| o.post != d.post);
        self.post_thinks(d.post, thought);
        if let Some(realm) = d.realm {
            self.add_standing(realm, standing);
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
        self.send_household();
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
            || self.capital_of.is_some()
            || self.lost
            || self.citizens.is_empty()
            || self.under_raid()
            || self
                .world_map
                .parties
                .iter()
                .any(|p| matches!(p.purpose, Purpose::Noble | Purpose::Ruler))
        {
            return;
        }
        let Some((town, realm)) = self.ruling_realm() else {
            return;
        };
        if self.world_map.declared(realm) {
            return;
        }
        let Some(route) = self.route_from(town) else {
            return;
        };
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
        let mut members = vec![pick];
        members.extend(self.household_of(town, pick));
        self.set_out(Purpose::Noble, members, town, route);
    }

    pub(super) fn route_from(&self, town: SettlementId) -> Option<Vec<(u32, u32)>> {
        let t = &self.world_map.settlements[usize::from(town)];
        let route = self.world_map.route((t.x, t.y), self.world_map.site)?;
        (route.len() >= 2).then_some(route)
    }

    /// The attendants this stage gives the noble: their own first, then
    /// others of the ruling town.
    pub(super) fn household_of(&self, town: SettlementId, noble: PersonId) -> Vec<PersonId> {
        let want = usize::from(self.rank.stage().household);
        let rulers = crate::rule::rulers(&self.world_map.factions);
        let own = (self.people.get(noble).partner.into_iter()).chain(self.people.children(noble));
        let mut out = Vec::new();
        for p in own.chain(self.people.adults_at(Home::Town(town))) {
            let person = self.people.get(p);
            if out.len() < want
                && p != noble
                && !out.contains(&p)
                && person.alive()
                && !person.demon
                && person.home == Home::Town(town)
                && !rulers.contains(&p)
            {
                out.push(p);
            }
        }
        out
    }

    /// A seated noble's household comes to visit as the colony rises.
    fn send_household(&mut self) {
        let Some(noble) = self
            .noble()
            .and_then(|id| self.citizens.get(id))
            .and_then(|c| c.person)
        else {
            return;
        };
        let Some((town, realm)) = self.ruling_realm() else {
            return;
        };
        if self.world_map.declared(realm) {
            return;
        }
        let members = self.household_of(town, noble);
        let Some(route) = self.route_from(town).filter(|_| !members.is_empty()) else {
            return;
        };
        let kind = VisitorKind::Household;
        self.set_out(Purpose::Visitor(kind), members, town, route);
    }

    /// The noble walks in and takes the post, unless the ruler has come
    /// to live here meanwhile.
    pub(super) fn noble_arrives(&mut self, party: &crate::Party, at: crate::Pos) {
        if let Some(citizen) = self.arrive_with_household(party, at)
            && self.capital_of.is_none()
        {
            self.posts[Post::Noble.code()] = Some(citizen);
            self.events.push(Event::NobleArrived { citizen });
        }
    }

    /// Each season a noble with no demand makes one.
    pub(super) fn make_demand(&mut self) {
        if self.demand.is_some()
            || !self.has_post(Post::Noble)
            || self.post_demands.len() >= MOST_DEMANDS
        {
            return;
        }
        let ruler = self.noble().is_some() && self.noble() == self.resident_ruler();
        let home = self.capital_of.filter(|_| ruler);
        let Some(realm) = home.or_else(|| self.ruled_by()) else {
            return;
        };
        if self.world_map.declared(realm) {
            return;
        }
        if ruler {
            if let Some(ask) = self.ruler_ask() {
                self.open_demand(ask, realm);
            }
            return;
        }
        let (tiles, more) = self.rank.noble_asks();
        let mut rng = Rng::mixed(self.tick ^ DEMAND_SALT);
        let roll = rng.range_i32(0, if self.allow_bans { 3 } else { 2 });
        let ask = match roll {
            0 => Ask::Room {
                kind: ROOMS[rng.range_i32(0, ROOMS.len() as i32) as usize],
                tiles,
            },
            1 => {
                let mut kinds = MAKEABLE.to_vec();
                if self.has_jeweler() {
                    kinds.extend(ADORNMENTS);
                }
                let kind = kinds[rng.range_i32(0, kinds.len() as i32) as usize];
                let more = if kind.is_jewellery() {
                    self.rank.jewel_asks()
                } else {
                    more
                };
                Ask::Make {
                    kind,
                    total: self.items_of(kind) as u16 + more,
                }
            }
            _ => Ask::NoExport {
                material: BANNABLE[rng.range_i32(0, BANNABLE.len() as i32) as usize],
            },
        };
        self.open_demand(ask, realm);
    }

    fn has_jeweler(&self) -> bool {
        let mut shops = self.workshops.values();
        shops.any(|w| w.kind == WorkshopKind::Jeweler)
    }

    /// A lost room of the court first; else a bigger throne room, a
    /// bigger bedroom, jewellery where it can be made or an export ban,
    /// whichever is not met already. Jewellery is a crown while the colony
    /// has none, then rings and amulets.
    pub(super) fn ruler_ask(&self) -> Option<Ask> {
        if let Some(&need) = self.court_needs().first() {
            return Some(Ask::Court(need));
        }
        let tiles = self.rank.noble_asks().0 + RULER_EXTRA_TILES;
        let mut asks: Vec<Ask> = [ZoneKind::ThroneRoom, ZoneKind::Bedroom]
            .into_iter()
            .map(|kind| Ask::Room { kind, tiles })
            .filter(|&ask| !self.met(ask))
            .collect();
        let mut rng = Rng::mixed(self.tick ^ DEMAND_SALT);
        if self.has_jeweler() {
            asks.push(match self.items_of(ItemKind::Crown) {
                0 => Ask::Make {
                    kind: ItemKind::Crown,
                    total: 1,
                },
                _ => {
                    let kind = ADORNMENTS[rng.range_i32(0, ADORNMENTS.len() as i32) as usize];
                    Ask::Make {
                        kind,
                        total: self.items_of(kind) as u16 + self.rank.jewel_asks(),
                    }
                }
            });
        }
        if self.allow_bans {
            let material = BANNABLE[rng.range_i32(0, BANNABLE.len() as i32) as usize];
            asks.push(Ask::NoExport { material });
        }
        (!asks.is_empty()).then(|| asks[rng.range_i32(0, asks.len() as i32) as usize])
    }

    fn open_demand(&mut self, ask: Ask, realm: FactionId) {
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
        if !self.has_post(Post::Noble) || self.world_map.declared(d.realm) {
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
        self.post_thinks(Post::Noble, kind);
    }

    fn post_thinks(&mut self, post: Post, kind: ThoughtKind) {
        let now = self.tick;
        if let Some(c) = self.holder(post).and_then(|id| self.citizens.get_mut(id)) {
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
pub(super) mod tests {
    use super::*;
    use crate::world::guilds::Guild;
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{ATLAS_SIZES, Area, Atlas, Command, Pos, WorldMap};
    use std::collections::BTreeSet;

    pub(in crate::world) fn zoned(w: &mut World, kind: ZoneKind, x: i32) {
        let at = Pos::new(x, 4, Z);
        w.submit(Command::SetZone {
            area: Area::new(at, at),
            zone: Some(kind),
        });
        w.apply_pending();
    }

    /// The hall on a site the first town can reach, people and all.
    pub(in crate::world) fn realm() -> World {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let site = (0..a.size * a.size)
            .map(|i| (i % a.size, i / a.size))
            .find(|&(x, y)| a.can_settle(x, y) && WorldMap::new(&a, (x, y)).days_away[0].is_some())
            .expect("a site town 0 can reach");
        let mut w = hall();
        w.set_migration(false);
        w.set_world_map(WorldMap::new(&a, site));
        w.set_people(a.people.clone());
        citizen(&mut w, 0, 0);
        w
    }

    fn noble_party(w: &World) -> crate::Party {
        let parties = w.parties().iter();
        let mut noble = parties.filter(|p| p.purpose == Purpose::Noble);
        noble.next().expect("a noble set out").clone()
    }

    #[test]
    fn a_household_comes_with_the_noble_at_town_and_city_and_stays_as_guests() {
        for (rank, want) in [(Rank::Village, 0), (Rank::Town, 2), (Rank::City, 3)] {
            let mut w = realm();
            w.rank = rank;
            w.send_noble();
            let party = noble_party(&w);
            assert_eq!(party.members.len(), 1 + want, "{rank:?}");
            w.world_map.parties.clear();
            w.noble_arrives(&party, Pos::new(0, 1, Z));
            assert_eq!(w.citizens().len(), 2, "the noble only");
            assert!(w.noble().is_some());
            let guests = w.stay().map_or(0, |s| s.party.members.len());
            assert_eq!(guests, want);
            assert!(w.stay().is_none_or(|s| s.kind == VisitorKind::Household));
        }
    }

    #[test]
    fn a_seated_nobles_household_visits_as_the_colony_rises() {
        let mut w = realm();
        w.rank = Rank::Village;
        w.send_noble();
        let party = noble_party(&w);
        w.world_map.parties.clear();
        w.noble_arrives(&party, Pos::new(0, 1, Z));
        w.rank = Rank::Town;
        w.send_household();
        let kinds: Vec<_> = w.parties().iter().map(|p| p.purpose).collect();
        assert_eq!(kinds, [Purpose::Visitor(VisitorKind::Household)]);
    }

    #[test]
    fn a_realm_at_war_sends_no_noble_and_asks_nothing() {
        let mut w = realm();
        w.rank = Rank::Town;
        let (_, realm) = w.ruling_realm().expect("a realm rules here");
        w.world_map.declared[usize::from(realm)] = true;
        w.send_noble();
        assert!(w.parties().is_empty());

        w.posts[Post::Noble.code()] = w.citizens.iter().next().map(|(id, _)| id);
        w.make_demand();
        assert!(w.demand().is_none());

        w.world_map.declared[usize::from(realm)] = false;
        w.make_demand();
        assert!(w.demand().is_some());
        w.world_map.declared[usize::from(realm)] = true;
        let standing = w.world_map.standing[usize::from(realm)];
        w.judge_demand();
        assert!(w.demand().is_none());
        assert_eq!(w.world_map.standing[usize::from(realm)], standing);
    }

    #[test]
    fn a_nobles_demands_grow_with_the_stage() {
        let asks: Vec<_> = STAGES[1..].iter().map(|s| s.rank.noble_asks()).collect();
        assert_eq!(asks, [(8, 2), (16, 4), (24, 6), (32, 8)]);
        let mut w = realm();
        w.rank = Rank::City;
        w.posts[Post::Noble.code()] = w.citizens.iter().next().map(|(id, _)| id);
        let mut rooms = 0;
        for tick in 0..40 {
            w.tick = tick;
            w.demand = None;
            w.make_demand();
            match w.demand().expect("asked").ask {
                Ask::Room { tiles, .. } => {
                    assert_eq!(tiles, 24);
                    rooms += 1;
                }
                Ask::Make { total, .. } => assert_eq!(total, 6),
                _ => {}
            }
        }
        assert!(rooms > 0);
    }

    #[test]
    fn a_noble_wants_jewellery_only_where_a_jeweler_works() {
        let mut w = realm();
        w.rank = Rank::City;
        w.posts[Post::Noble.code()] = w.citizens.iter().next().map(|(id, _)| id);
        let asked = |w: &mut World| {
            let ask = |tick| {
                (w.tick, w.demand) = (tick, None);
                w.make_demand();
                w.demand().expect("asked").ask
            };
            (0..80).map(ask).collect::<Vec<_>>()
        };
        let jewels = |asks: &[Ask]| {
            let asks = asks.iter().filter_map(|a| match a {
                Ask::Make { kind, total } if kind.is_jewellery() => Some((*kind, *total)),
                _ => None,
            });
            asks.collect::<BTreeSet<_>>()
        };
        assert!(jewels(&asked(&mut w)).is_empty());
        let shop = Furniture::Workshop(WorkshopKind::Jeweler);
        w.place_furniture(crate::Area::single(Pos::new(4, 4, Z)), shop);
        assert!(w.has_jeweler());
        let asks = asked(&mut w);
        let want = BTreeSet::from(ADORNMENTS.map(|kind| (kind, 3)));
        assert_eq!(jewels(&asks), want);
        let plain = |a: &Ask| matches!(a, Ask::Make { kind, total: 6 } if MAKEABLE.contains(kind));
        assert!(asks.iter().any(plain), "other things are still wanted");

        w.demand = Some(Demand {
            ask: Ask::Make {
                kind: ItemKind::PlainRing,
                total: 2,
            },
            realm: w.ruling_realm().expect("a realm").1,
            deadline: w.tick + crate::DAY_TICKS,
            broken: false,
        });
        let at = Pos::new(1, 1, Z);
        for (metal, met) in [(m::SILVER, false), (m::GOLD, true)] {
            w.make_item(at, ItemKind::PlainRing, metal, 0, None);
            w.judge_demand();
            assert_eq!(w.demand().is_none(), met);
        }
    }

    /// A village with a leader and a sheriff and no beds, jail or tavern.
    fn officered(rank: Rank) -> (World, Vec<crate::CitizenId>) {
        let mut w = realm();
        let mut ids = vec![w.citizens.iter().next().expect("one").0];
        ids.extend((1..7).map(|x| citizen(&mut w, x, 0)));
        w.rank = rank;
        (w, ids)
    }

    #[test]
    fn each_post_asks_only_what_its_work_is_about_from_its_rank() {
        let (mut w, _) = officered(Rank::Village);
        assert_eq!(w.post_ask(Post::Leader), Some(Ask::Beds { total: 7 }));
        assert_eq!(w.post_ask(Post::Sheriff), None);
        w.rank = Rank::Town;
        assert_eq!(w.post_ask(Post::Librarian), None);
        let room = |kind| Some(Ask::Room { kind, tiles: 4 });
        assert_eq!(w.post_ask(Post::Sheriff), room(ZoneKind::Jail));
        let goods = Some(Ask::Goods { worth: 50 });
        assert_eq!(w.post_ask(Post::Broker), goods);
        assert_eq!(w.post_ask(Post::Manager), None);
        w.rank = Rank::City;
        let shop = Some(Ask::Workshops { total: 1 });
        assert_eq!(w.post_ask(Post::Manager), shop);
        assert_eq!(w.post_ask(Post::Bookkeeper), room(ZoneKind::Office));
        assert_eq!(w.post_ask(Post::Librarian), room(ZoneKind::Library));
        assert_eq!(w.post_ask(Post::Liaison), None);
        for x in 0..7 {
            w.furniture.insert(Pos::new(x, 6, Z), Furniture::Bed);
        }
        assert_eq!(w.post_ask(Post::Leader), room(ZoneKind::Tavern));
    }

    #[test]
    fn no_more_than_two_demands_are_open() {
        let (mut w, ids) = officered(Rank::City);
        for (post, &id) in Post::ALL.into_iter().zip(&ids) {
            w.posts[post.code()] = Some(id);
        }
        w.make_demand();
        w.make_post_demands();
        assert!(w.demand().is_some());
        assert_eq!(w.post_demands().len(), 1);
        w.demand = None;
        w.post_demands.clear();
        w.make_post_demands();
        w.make_post_demands();
        assert_eq!(w.post_demands().len(), MOST_DEMANDS);
        assert_ne!(w.post_demands()[0].post, w.post_demands()[1].post);
        w.make_demand();
        assert!(w.demand().is_none());
    }

    #[test]
    fn a_demand_stays_with_the_post_and_failing_it_costs_its_holder() {
        let (mut w, ids) = officered(Rank::Village);
        let (_, realm) = w.ruling_realm().expect("a realm rules here");
        w.posts[Post::Leader.code()] = Some(ids[0]);
        w.make_post_demands();
        assert_eq!(w.post_demands()[0].post, Post::Leader);
        // An election hands it on.
        w.posts[Post::Leader.code()] = Some(ids[1]);
        let standing = w.world_map.standing[usize::from(realm)];
        w.judge_post_demands();
        assert_eq!(w.post_demands().len(), 1, "not due yet");
        w.tick = w.post_demands()[0].deadline;
        w.judge_post_demands();
        assert!(w.post_demands().is_empty());
        let after = w.world_map.standing[usize::from(realm)];
        assert_eq!(after, standing - DEMAND_FAILED_STANDING);
        let leader = w.citizens.get(ids[1]).expect("leads");
        assert!(leader.jail.is_none());
        let thought = |id| {
            let c = w.citizens.get(id).expect("here");
            c.feelings
                .thoughts
                .iter()
                .any(|t| t.kind == ThoughtKind::DemandFailed)
        };
        assert!(thought(ids[1]) && !thought(ids[0]));
    }

    #[test]
    fn a_demand_waits_while_nobody_holds_the_post() {
        let (mut w, ids) = officered(Rank::Village);
        let (_, realm) = w.ruling_realm().expect("a realm rules here");
        w.posts[Post::Leader.code()] = Some(ids[0]);
        w.make_post_demands();
        let open = w.post_demands()[0];
        let standing = w.world_map.standing[usize::from(realm)];
        w.posts[Post::Leader.code()] = None;
        w.tick = open.deadline;
        w.judge_post_demands();
        w.submit(Command::RefusePostDemand { post: Post::Leader });
        w.apply_pending();
        let waiting = w.post_demands()[0];
        assert_eq!(waiting.deadline, open.deadline + crate::DAY_TICKS);
        assert_eq!(w.world_map.standing[usize::from(realm)], standing);
    }

    #[test]
    fn at_war_a_failed_post_demand_costs_mood_only() {
        let (mut w, ids) = officered(Rank::Village);
        let (_, realm) = w.ruling_realm().expect("a realm rules here");
        w.posts[Post::Leader.code()] = Some(ids[0]);
        w.make_post_demands();
        w.world_map.declared[usize::from(realm)] = true;
        let standing = w.world_map.standing[usize::from(realm)];
        w.tick = w.post_demands()[0].deadline;
        w.judge_post_demands();
        assert!(w.post_demands().is_empty());
        assert_eq!(w.world_map.standing[usize::from(realm)], standing);
        let leader = w.citizens.get(ids[0]).expect("leads");
        let failed = |t: &crate::world::mood::Thought| t.kind == ThoughtKind::DemandFailed;
        assert!(leader.feelings.thoughts.iter().any(failed));
    }

    #[test]
    fn a_met_demand_is_thanked_and_open_ones_survive_a_save() {
        let (mut w, ids) = officered(Rank::Village);
        w.posts[Post::Leader.code()] = Some(ids[0]);
        w.make_post_demands();
        let open = w.post_demands().to_vec();
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.post_demands(), open);
        for x in 0..7 {
            w.furniture.insert(Pos::new(x, 6, Z), Furniture::Bed);
        }
        w.judge_post_demands();
        assert!(w.post_demands().is_empty());
        let leader = w.citizens.get(ids[0]).expect("leads");
        assert!(
            leader
                .feelings
                .thoughts
                .iter()
                .any(|t| t.kind == ThoughtKind::DemandMet)
        );
    }

    #[test]
    fn a_refused_post_demand_fails_at_once() {
        let (mut w, ids) = officered(Rank::Village);
        w.posts[Post::Leader.code()] = Some(ids[0]);
        w.make_post_demands();
        w.submit(Command::RefusePostDemand { post: Post::Leader });
        w.apply_pending();
        assert!(w.post_demands().is_empty());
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
