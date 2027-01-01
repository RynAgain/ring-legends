//! Settlements: places on the world map where a people lives, and the
//! coarse map a colony keeps of the world around it to reckon travel by
//! (see 14). Towns of Men stand on meadows, river valleys and coasts,
//! never two close together, and each belongs to a faction (see 15).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Mutex;

use crate::atlas::{Atlas, Biome, hash};
use crate::names::{self, Tongue};
use crate::party::Party;
use crate::people::{Folk, Home, PersonId};
use crate::road::{self, Road};
use crate::treaty::{Treaty, TreatyKind};

pub type SettlementId = u16;
pub type FactionId = u16;

/// About one faction for this many towns.
pub const TOWNS_PER_FACTION: usize = 3;
pub const MIN_FACTIONS: usize = 2;
pub const MAX_FACTIONS: usize = 8;
/// What each founder adds to the colony's standing with their faction,
/// and the most founders can add together.
pub const FOUNDER_GOODWILL: i8 = 10;
pub const MOST_GOODWILL: i8 = 50;

/// No two towns stand this many regions apart or closer.
pub const TOWN_SPACING: u32 = 4;
/// Land regions for each town a world starts with.
pub const LAND_PER_TOWN: usize = 300;
pub const MIN_TOWNS: usize = 3;
pub const MAX_TOWNS: usize = 24;

/// No two warrens stand this many regions apart or closer.
pub const WARREN_SPACING: u32 = 3;
/// Hill and mountain regions for each warren a world starts with.
pub const UPLAND_PER_WARREN: usize = 120;
pub const MAX_WARRENS: usize = 12;
/// About one goblin faction for this many warrens.
pub const WARRENS_PER_FACTION: usize = 3;
/// How a goblin faction stands with the colony, and with the realms of Men.
pub const WARREN_STANDING: i8 = -80;
/// Days of word travelling for each day of walking, so word is slower than
/// a party on the road.
pub const WORD_SLOWNESS: u32 = 3;
/// Wealth the colony needs before anyone far off speaks of it.
pub const FAME_WEALTH: u64 = 600;
/// A settlement that hears nothing for this many years forgets the colony.
pub const FORGET_YEARS: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SettlementKind {
    /// A town of Men.
    Town,
    /// A goblin warren, under hills and mountains.
    Warren,
    /// A smaller goblin place a warren's spill-over founds nearby.
    Camp,
}

impl SettlementKind {
    /// "Town" or "Warren", for panels.
    pub fn name(self) -> &'static str {
        match self {
            SettlementKind::Town => "Town",
            SettlementKind::Warren => "Warren",
            SettlementKind::Camp => "Camp",
        }
    }

    /// Warrens and camps: places of goblins.
    pub fn is_goblin(self) -> bool {
        self != SettlementKind::Town
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Settlement {
    pub name: String,
    pub kind: SettlementKind,
    pub x: u32,
    pub y: u32,
    pub faction: FactionId,
}

/// Who takes over when a ruler dies (see 15, Rulers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SuccessionLaw {
    Bloodline,
    NamedHeir,
    EldersChoose,
    Strongest,
}

impl SuccessionLaw {
    pub const ALL: [SuccessionLaw; 4] = [
        SuccessionLaw::Bloodline,
        SuccessionLaw::NamedHeir,
        SuccessionLaw::EldersChoose,
        SuccessionLaw::Strongest,
    ];

    /// The law a people usually keeps.
    pub fn usual(folk: Folk) -> SuccessionLaw {
        match folk {
            Folk::Men | Folk::HalfElf => SuccessionLaw::Bloodline,
            Folk::Elf => SuccessionLaw::NamedHeir,
            Folk::Orc | Folk::Goblin => SuccessionLaw::Strongest,
            Folk::Dwarf | Folk::StagWildblood | Folk::HareWildblood | Folk::BoarWildblood => {
                SuccessionLaw::EldersChoose
            }
        }
    }

    /// The law in words.
    pub fn name(self) -> &'static str {
        match self {
            SuccessionLaw::Bloodline => "bloodline",
            SuccessionLaw::NamedHeir => "named heir",
            SuccessionLaw::EldersChoose => "elders choose",
            SuccessionLaw::Strongest => "the strongest",
        }
    }
}

/// How many times more often an allied realm's towns send migrants.
pub const ALLY_MIGRANT_BOOST: f32 = 1.5;

/// A realm of towns.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Faction {
    pub name: String,
    /// The people who founded it; a faction of warrens is goblin.
    pub folk: Folk,
    /// Its seat first.
    pub towns: Vec<SettlementId>,
    /// Who rules it: a living adult of the seat, or a demon (see 15).
    pub ruler: Option<PersonId>,
    pub law: SuccessionLaw,
    /// Under the named heir law, who the ruler named.
    pub named_heir: Option<PersonId>,
}

impl Faction {
    /// Warren factions start hostile to the colony and hold their grudge.
    pub fn is_warren(&self) -> bool {
        self.folk == Folk::Goblin
    }
}

/// How factions stand with each other, -100 to 100, the same both ways.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Relations {
    count: u16,
    scores: Vec<i8>,
}

impl Relations {
    pub fn new(count: u16) -> Relations {
        Relations {
            count,
            scores: vec![0; usize::from(count) * usize::from(count)],
        }
    }

    pub fn get(&self, a: FactionId, b: FactionId) -> i8 {
        self.scores[usize::from(a) * usize::from(self.count) + usize::from(b)]
    }

    pub fn set(&mut self, a: FactionId, b: FactionId, score: i8) {
        let n = usize::from(self.count);
        self.scores[usize::from(a) * n + usize::from(b)] = score;
        self.scores[usize::from(b) * n + usize::from(a)] = score;
    }

    /// Room for one more faction, neutral to all; gives its id.
    pub fn grow(&mut self) -> FactionId {
        let was = self.clone();
        *self = Relations::new(was.count + 1);
        for a in 0..was.count {
            for b in 0..was.count {
                self.set(a, b, was.get(a, b));
            }
        }
        was.count
    }
}

/// A relation in words (see 15).
pub fn standing(score: i8) -> &'static str {
    match score {
        ..=-51 => "hostile",
        -50..=-11 => "wary",
        -10..=10 => "neutral",
        11..=50 => "friendly",
        _ => "warm",
    }
}

/// Groups towns into factions by nearness: the best-placed towns seed
/// them and every other town joins the nearest seat. Neighbouring
/// factions feel more strongly about each other, either way.
pub fn form_factions(seed: u64, towns: &mut [Settlement]) -> (Vec<Faction>, Relations) {
    if towns.is_empty() {
        return (Vec::new(), Relations::default());
    }
    let count = towns
        .len()
        .div_ceil(TOWNS_PER_FACTION)
        .clamp(MIN_FACTIONS, MAX_FACTIONS)
        .min(towns.len());
    let seats: Vec<(u32, u32)> = towns[..count].iter().map(|t| (t.x, t.y)).collect();
    let apart = |a: (u32, u32), b: (u32, u32)| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1));
    let mut factions: Vec<Faction> = Vec::new();
    for f in 0..count {
        let name = names::realm_avoiding(Tongue::Men, hash(seed, 23, f as i64, 0), |n| {
            factions.iter().any(|other| other.name == n)
        });
        factions.push(Faction {
            name,
            folk: Folk::Men,
            towns: Vec::new(),
            ruler: None,
            law: SuccessionLaw::Bloodline,
            named_heir: None,
        });
    }
    for (i, town) in towns.iter_mut().enumerate() {
        let f = (0..count)
            .min_by_key(|&f| apart(seats[f], (town.x, town.y)))
            .expect("at least one faction");
        town.faction = f as FactionId;
        factions[f].towns.push(i as SettlementId);
    }
    let mut relations = Relations::new(count as u16);
    for a in 0..count {
        for b in a + 1..count {
            let feeling = (hash(seed, 24, a as i64, b as i64) % 121) as i32 - 60;
            let near = feeling * 30 / (10 + apart(seats[a], seats[b]) as i32);
            relations.set(a as FactionId, b as FactionId, near.clamp(-100, 100) as i8);
        }
    }
    (factions, relations)
}

/// Towns of Men for a world, best sites first: meadows, then river
/// valleys and coasts, about one for every [`LAND_PER_TOWN`] land
/// regions.
pub fn place_towns(atlas: &Atlas) -> Vec<Settlement> {
    let size = atlas.size;
    let land = atlas
        .regions()
        .iter()
        .filter(|r| !r.biome.is_water())
        .count();
    let want = (land / LAND_PER_TOWN).clamp(MIN_TOWNS, MAX_TOWNS);
    let mut sites: Vec<(u32, u64, u32, u32)> = (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let score = town_score(atlas, x, y)?;
            Some((score, hash(atlas.seed, 21, x as i64, y as i64), x, y))
        })
        .collect();
    sites.sort_by_key(|&(score, tie, ..)| (Reverse(score), tie));
    let mut towns: Vec<Settlement> = Vec::new();
    for (_, _, x, y) in sites {
        if towns.len() == want {
            break;
        }
        if towns
            .iter()
            .all(|t| t.x.abs_diff(x).max(t.y.abs_diff(y)) > TOWN_SPACING)
        {
            towns.push(Settlement {
                name: names::place_avoiding(
                    Tongue::Men,
                    hash(atlas.seed, 22, towns.len() as i64, 0),
                    |n| towns.iter().any(|t| t.name == n),
                ),
                kind: SettlementKind::Town,
                x,
                y,
                faction: 0,
            });
        }
    }
    towns
}

/// Goblin warrens for a world, best sites first: hills, with mountains and
/// more hills around them. Goblins dislike the sun and the world map has no
/// caverns yet, so they live under the high ground. Warrens keep clear of
/// `towns` and of each other. `asked` is how many the world was set to have;
/// fewer stand if the high ground has no more room.
pub fn place_warrens(atlas: &Atlas, towns: &[Settlement], asked: Option<usize>) -> Vec<Settlement> {
    let size = atlas.size;
    let upland = atlas
        .regions()
        .iter()
        .filter(|r| matches!(r.biome, Biome::Hills | Biome::Mountains))
        .count();
    let want = asked.unwrap_or((upland / UPLAND_PER_WARREN).clamp(1, MAX_WARRENS));
    let mut sites: Vec<(u32, u64, u32, u32)> = (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let score = warren_score(atlas, x, y)?;
            Some((score, hash(atlas.seed, 26, x as i64, y as i64), x, y))
        })
        .collect();
    sites.sort_by_key(|&(score, tie, ..)| (Reverse(score), tie));
    let apart = |t: &Settlement, x: u32, y: u32| t.x.abs_diff(x).max(t.y.abs_diff(y));
    let mut warrens: Vec<Settlement> = Vec::new();
    for (_, _, x, y) in sites {
        if warrens.len() == want {
            break;
        }
        let clear = warrens.iter().all(|w| apart(w, x, y) > WARREN_SPACING)
            && towns.iter().all(|t| apart(t, x, y) > 1);
        if clear {
            warrens.push(Settlement {
                name: names::place_avoiding(
                    Tongue::Goblin,
                    hash(atlas.seed, 27, warrens.len() as i64, 0),
                    |n| towns.iter().chain(&warrens).any(|t| t.name == n),
                ),
                kind: SettlementKind::Warren,
                x,
                y,
                faction: 0,
            });
        }
    }
    warrens
}

/// How well a region suits a warren; none below the hills.
pub(crate) fn warren_score(atlas: &Atlas, x: u32, y: u32) -> Option<u32> {
    let base = match atlas.get(x, y).biome {
        Biome::Hills => 3,
        Biome::Mountains => 2,
        _ => return None,
    };
    let high = neighbours(atlas.size, x, y)
        .filter(|&(nx, ny)| matches!(atlas.get(nx, ny).biome, Biome::Hills | Biome::Mountains))
        .count() as u32;
    Some(base + high)
}

/// Groups warrens into goblin factions the way [`form_factions`] groups
/// towns, numbering them from `first`. Every goblin faction starts hostile to
/// every realm of Men; goblin factions feel little about each other.
/// `relations` grows to hold them.
pub fn form_warren_factions(
    seed: u64,
    warrens: &mut [Settlement],
    first_settlement: usize,
    first: usize,
    relations: &Relations,
    realms: &[Faction],
) -> (Vec<Faction>, Relations) {
    if warrens.is_empty() {
        return (Vec::new(), relations.clone());
    }
    let count = warrens
        .len()
        .div_ceil(WARRENS_PER_FACTION)
        .min(warrens.len());
    let apart = |a: &Settlement, b: &Settlement| a.x.abs_diff(b.x).max(a.y.abs_diff(b.y));
    let seats: Vec<Settlement> = warrens[..count].to_vec();
    let mut factions: Vec<Faction> = Vec::new();
    for f in 0..count {
        let name = names::realm_avoiding(Tongue::Goblin, hash(seed, 28, f as i64, 0), |n| {
            realms.iter().chain(&factions).any(|other| other.name == n)
        });
        factions.push(Faction {
            name,
            folk: Folk::Goblin,
            towns: Vec::new(),
            ruler: None,
            law: SuccessionLaw::Bloodline,
            named_heir: None,
        });
    }
    for (i, warren) in warrens.iter_mut().enumerate() {
        let f = (0..count)
            .min_by_key(|&f| apart(&seats[f], warren))
            .expect("at least one faction");
        warren.faction = (first + f) as FactionId;
        factions[f]
            .towns
            .push((first_settlement + i) as SettlementId);
    }
    let total = first + count;
    let mut grown = Relations::new(total as u16);
    for a in 0..first {
        for b in 0..first {
            grown.set(
                a as FactionId,
                b as FactionId,
                relations.get(a as FactionId, b as FactionId),
            );
        }
        for g in first..total {
            grown.set(a as FactionId, g as FactionId, WARREN_STANDING);
        }
    }
    for a in first..total {
        for b in a + 1..total {
            let feeling = (hash(seed, 29, a as i64, b as i64) % 41) as i32 - 20;
            grown.set(a as FactionId, b as FactionId, feeling as i8);
        }
    }
    (factions, grown)
}

/// How well a region suits a town of Men; none for water, hills and
/// mountains.
pub(crate) fn town_score(atlas: &Atlas, x: u32, y: u32) -> Option<u32> {
    let here = atlas.get(x, y);
    let base = match here.biome {
        Biome::Meadow => 4,
        Biome::Forest | Biome::Steppe => 1,
        Biome::Wetland | Biome::Desert | Biome::Tundra => 0,
        Biome::Ocean | Biome::Lake | Biome::Hills | Biome::Mountains => return None,
    };
    let coast =
        neighbours(atlas.size, x, y).any(|(nx, ny)| atlas.get(nx, ny).biome == Biome::Ocean);
    Some(base + 3 * u32::from(here.river) + 2 * u32::from(coast))
}

pub(crate) fn neighbours(size: u32, x: u32, y: u32) -> impl Iterator<Item = (u32, u32)> {
    (-1i64..=1)
        .flat_map(|dy| (-1i64..=1).map(move |dx| (dx, dy)))
        .filter(|&d| d != (0, 0))
        .filter_map(move |(dx, dy)| {
            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
            (nx >= 0 && ny >= 0 && nx < size as i64 && ny < size as i64)
                .then_some((nx as u32, ny as u32))
        })
}

/// Days to cross a region: by biome, a day more over a river, none for
/// open water, which cannot be crossed without boats.
pub fn crossing_days(biome: Biome, river: bool) -> u8 {
    let days = match biome {
        Biome::Ocean | Biome::Lake => return 0,
        Biome::Meadow | Biome::Steppe | Biome::Desert => 1,
        Biome::Forest | Biome::Wetland | Biome::Tundra => 2,
        Biome::Hills => 3,
        Biome::Mountains => 4,
    };
    days + u8::from(river)
}

/// Days to cross a region by road: half the days of the biome, rounded up,
/// and no extra day for a river, which the road bridges. A meadow, steppe or
/// desert region is a day either way, so a road gains there only at rivers.
pub fn road_days(biome: Biome) -> u8 {
    crossing_days(biome, false)
        .div_ceil(2)
        .max(u8::from(!biome.is_water()))
}

type Region = (u32, u32);
type Routes = BTreeMap<(Region, Region), Option<Vec<Region>>>;

/// Remembered routes between regions. Not part of the map's identity: it
/// compares equal, hashes to nothing and clones empty.
#[derive(Debug, Default)]
struct RouteCache(Mutex<Routes>);

impl Clone for RouteCache {
    fn clone(&self) -> Self {
        RouteCache::default()
    }
}

impl PartialEq for RouteCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for RouteCache {}

impl std::hash::Hash for RouteCache {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

/// What a colony knows of the world beyond its edge: the days to cross
/// each region, the settlements and where the colony stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WorldMap {
    pub size: u32,
    /// [`crossing_days`] per region, row by row; 0 cannot be crossed.
    days: Vec<u8>,
    /// Routes already worked out; `days` never changes, so they stay true.
    #[serde(skip)]
    routes: RouteCache,
    pub settlements: Vec<Settlement>,
    /// Biome of each region, row by row, for what a town trades.
    biomes: Vec<Biome>,
    pub site: (u32, u32),
    /// Ley strength and corruption of the colony's region, 0 to 100.
    pub ley: u8,
    pub corruption: u8,
    /// Days from the colony to each settlement, reckoned at founding.
    pub days_away: Vec<Option<u32>>,
    pub factions: Vec<Faction>,
    pub relations: Relations,
    /// How each faction stands with the colony, -100 to 100.
    pub standing: Vec<i8>,
    /// The ruler of the first elf realm, who holds the First Star at the start of
    /// history (see 05); none in a world with no elf realm.
    pub first_elven_king: Option<PersonId>,
    /// Years of history worldgen ran and the seed it ran from.
    pub history_years: i32,
    pub history_seed: u64,
    /// The tick each settlement last heard word of the colony, if it knows
    /// of it (see 14, "Word spreads").
    pub heard: Vec<Option<u64>>,
    /// The tick the colony became worth speaking of, while it is.
    pub famous_since: Option<u64>,
    /// Parties on their way to the colony or home from it.
    pub parties: Vec<Party>,
    pub next_party: u32,
    /// What the colony has agreed with factions.
    pub treaties: Vec<Treaty>,
    /// Realms the colony has declared Hostile, by faction (see 15).
    pub declared: Vec<bool>,
    /// Wars the colony is in, one per realm.
    pub wars: Vec<crate::ColonyWar>,
    /// Conquered towns that pay the colony tribute.
    pub tributaries: Vec<crate::Tributary>,
    /// What towns have asked the colony to send, one per town.
    pub requests: Vec<crate::ExportRequest>,
    /// The roads of the world; `days` already counts them.
    pub roads: Vec<Road>,
    /// What the site's weather draws from; none in a world with no atlas.
    pub climate: Option<crate::Climate>,
}

impl WorldMap {
    pub fn new(atlas: &Atlas, site: (u32, u32)) -> WorldMap {
        let on_road = road::grid(atlas.size, &atlas.roads);
        let mut map = WorldMap {
            size: atlas.size,
            days: atlas
                .regions()
                .iter()
                .zip(&on_road)
                .map(|(r, &road)| {
                    if road {
                        road_days(r.biome)
                    } else {
                        crossing_days(r.biome, r.river)
                    }
                })
                .collect(),
            routes: RouteCache::default(),
            biomes: atlas.regions().iter().map(|r| r.biome).collect(),
            settlements: atlas.settlements.clone(),
            site,
            ley: atlas.get(site.0, site.1).ley,
            corruption: atlas.get(site.0, site.1).corruption,
            days_away: Vec::new(),
            factions: atlas.factions.clone(),
            relations: atlas.relations.clone(),
            standing: atlas
                .factions
                .iter()
                .map(|f| if f.is_warren() { WARREN_STANDING } else { 0 })
                .collect(),
            first_elven_king: atlas.first_elven_king,
            history_years: atlas.years,
            history_seed: atlas.history_seed,
            heard: vec![None; atlas.settlements.len()],
            famous_since: None,
            parties: Vec::new(),
            next_party: 0,
            treaties: Vec::new(),
            declared: vec![false; atlas.factions.len()],
            wars: Vec::new(),
            tributaries: Vec::new(),
            requests: Vec::new(),
            roads: atlas.roads.clone(),
            climate: Some(crate::Climate {
                temperature: atlas.get(site.0, site.1).temperature,
                rain: atlas.get(site.0, site.1).rain,
            }),
        };
        map.days_away = map
            .settlements
            .iter()
            .map(|s| map.travel_days(site, (s.x, s.y)))
            .collect();
        map
    }

    /// Founders who came from a town bring the colony goodwill with its
    /// faction.
    pub fn welcome(&mut self, homes: impl IntoIterator<Item = Home>) {
        for home in homes {
            if let Home::Town(t) = home
                && let Some(town) = self.settlements.get(usize::from(t))
                && !self.factions[usize::from(town.faction)].is_warren()
            {
                let s = &mut self.standing[usize::from(town.faction)];
                *s = (*s + FOUNDER_GOODWILL).min(MOST_GOODWILL.max(*s));
            }
        }
    }

    /// With no news, every standing eases one step toward neutral, but an
    /// ally's does not, and goblin factions hold their grudge.
    pub fn drift(&mut self) {
        for f in 0..self.standing.len() {
            if !self.factions[f].is_warren() && !self.holds(f as FactionId, TreatyKind::Alliance) {
                self.standing[f] -= self.standing[f].signum();
            }
        }
    }

    /// The faction stands so ill with the colony that its people mean it
    /// harm.
    pub fn hostile(&self, faction: FactionId) -> bool {
        self.standing[usize::from(faction)] < -50 || self.declared(faction)
    }

    /// The colony has declared the faction Hostile and not made peace.
    pub fn declared(&self, faction: FactionId) -> bool {
        self.declared
            .get(usize::from(faction))
            .copied()
            .unwrap_or(false)
    }

    /// The war with the faction, if the colony is in one.
    pub fn war_with(&self, faction: FactionId) -> Option<&crate::ColonyWar> {
        self.wars.iter().find(|w| w.faction == faction)
    }

    /// What the town asks of the colony, if it asks.
    pub fn request_of(&self, town: SettlementId) -> Option<&crate::ExportRequest> {
        self.requests.iter().find(|r| r.town == town)
    }

    /// Whether the settlement has heard of the colony and not forgotten it.
    pub fn knows_of_colony(&self, settlement: SettlementId) -> bool {
        self.heard
            .get(usize::from(settlement))
            .is_some_and(Option::is_some)
    }

    /// Settlements that know of the colony and whose faction means it harm,
    /// nearest first: where raids come from (see 14).
    pub fn hostile_who_know(&self) -> Vec<SettlementId> {
        let mut out: Vec<SettlementId> = (0..self.settlements.len() as SettlementId)
            .filter(|&t| {
                self.knows_of_colony(t) && self.hostile(self.settlements[usize::from(t)].faction)
            })
            .collect();
        out.sort_by_key(|&t| (self.days_away[usize::from(t)].unwrap_or(u32::MAX), t));
        out
    }

    /// Word of the colony, once a day (see 14). While its wealth is
    /// [`FAME_WEALTH`] or more, word spreads outward: a settlement hears
    /// [`WORD_SLOWNESS`] days for every day's walk away it is, counted from
    /// when the colony became worth speaking of, and keeps hearing while
    /// that holds. One that hears nothing for [`FORGET_YEARS`] forgets.
    /// None can hear across water.
    pub fn spread_word(&mut self, tick: u64, wealth: u64) {
        if wealth >= FAME_WEALTH {
            let since = *self.famous_since.get_or_insert(tick);
            for (heard, days) in self.heard.iter_mut().zip(&self.days_away) {
                let Some(days) = days else { continue };
                let wait = u64::from(*days * WORD_SLOWNESS) * crate::DAY_TICKS;
                if tick - since >= wait {
                    *heard = Some(tick);
                }
            }
        } else {
            self.famous_since = None;
        }
        let forget = FORGET_YEARS * crate::YEAR_TICKS;
        for heard in &mut self.heard {
            if heard.is_some_and(|at| tick - at >= forget) {
                *heard = None;
            }
        }
    }

    pub fn holds(&self, faction: FactionId, kind: TreatyKind) -> bool {
        self.treaties
            .iter()
            .any(|t| t.faction == faction && t.kind == kind)
    }

    /// How much likelier migrants are to come from a faction's towns.
    pub fn migration_boost(&self, faction: FactionId) -> f32 {
        let mut boost = 1.0;
        if self.holds(faction, TreatyKind::Migration) {
            boost *= 2.0;
        }
        if self.holds(faction, TreatyKind::Alliance) {
            boost *= ALLY_MIGRANT_BOOST;
        }
        boost
    }

    /// Signs a treaty, replacing one of the same kind with the faction.
    pub fn sign(&mut self, faction: FactionId, kind: TreatyKind, ends: u64) {
        self.treaties
            .retain(|t| !(t.faction == faction && t.kind == kind));
        self.treaties.push(Treaty {
            faction,
            kind,
            ends,
        });
    }

    #[cfg(test)]
    pub(crate) fn set_biome_for_tests(&mut self, biome: Biome) {
        self.biomes = vec![biome];
    }

    /// The biome of a region, when the map has one.
    pub fn biome(&self, x: u32, y: u32) -> Option<Biome> {
        self.biomes.get((y * self.size + x) as usize).copied()
    }

    pub fn crossing(&self, x: u32, y: u32) -> u8 {
        self.days[(y * self.size + x) as usize]
    }

    pub(crate) fn step_from(&self, at: (u32, u32), pick: u32) -> Option<(u32, u32)> {
        let steps: Vec<_> = neighbours(self.size, at.0, at.1)
            .filter(|&(x, y)| self.crossing(x, y) > 0)
            .collect();
        (!steps.is_empty()).then(|| steps[pick as usize % steps.len()])
    }

    /// Days on the quickest way from `from` to `to`, stepping to any of the
    /// eight neighbouring regions and paying for each region entered. None
    /// when water cuts them off.
    pub fn travel_days(&self, from: (u32, u32), to: (u32, u32)) -> Option<u32> {
        let route = self.route(from, to)?;
        Some(
            route[1..]
                .iter()
                .map(|&(x, y)| u32::from(self.crossing(x, y)))
                .sum(),
        )
    }

    /// The regions on the quickest way from `from` to `to`, both included.
    pub fn route(&self, from: (u32, u32), to: (u32, u32)) -> Option<Vec<(u32, u32)>> {
        let mut known = self.routes.0.lock().expect("route cache");
        known
            .entry((from, to))
            .or_insert_with(|| self.find_route(from, to))
            .clone()
    }

    fn find_route(&self, from: (u32, u32), to: (u32, u32)) -> Option<Vec<(u32, u32)>> {
        if self.days.is_empty() {
            return None;
        }
        let index = |(x, y): (u32, u32)| (y * self.size + x) as usize;
        let mut best = vec![u32::MAX; self.days.len()];
        let mut came = vec![from; self.days.len()];
        let mut open = BinaryHeap::new();
        best[index(from)] = 0;
        open.push(Reverse((0, from)));
        while let Some(Reverse((d, at))) = open.pop() {
            if at == to {
                let mut route = vec![to];
                while *route.last().expect("not empty") != from {
                    route.push(came[index(*route.last().expect("not empty"))]);
                }
                route.reverse();
                return Some(route);
            }
            if d > best[index(at)] {
                continue;
            }
            for n in neighbours(self.size, at.0, at.1) {
                let cost = self.crossing(n.0, n.1);
                let next = d + u32::from(cost);
                if cost > 0 && next < best[index(n)] {
                    best[index(n)] = next;
                    came[index(n)] = at;
                    open.push(Reverse((next, n)));
                }
            }
        }
        None
    }
}

/// The compass point from `from` to `to`, north up.
pub fn direction(from: (u32, u32), to: (u32, u32)) -> &'static str {
    let (dx, dy) = (to.0 as i64 - from.0 as i64, to.1 as i64 - from.1 as i64);
    let ns = if dy * 5 < -dx.abs() * 2 {
        "north"
    } else if dy * 5 > dx.abs() * 2 {
        "south"
    } else {
        ""
    };
    let ew = if dx * 5 > dy.abs() * 2 {
        "east"
    } else if dx * 5 < -dy.abs() * 2 {
        "west"
    } else {
        ""
    };
    match (ns, ew) {
        ("", "") => "here",
        (a, "") => a,
        ("", b) => b,
        ("north", "east") => "north-east",
        ("north", _) => "north-west",
        (_, "east") => "south-east",
        _ => "south-west",
    }
}
