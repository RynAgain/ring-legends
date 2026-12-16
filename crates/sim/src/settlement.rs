//! Settlements: places on the world map where a people lives, and the
//! coarse map a colony keeps of the world around it to reckon travel by
//! (see 14). Towns of Men stand on meadows, river valleys and coasts,
//! never two close together, and each belongs to a faction (see 15).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::atlas::{Atlas, Biome, hash, place_name};
use crate::party::Party;
use crate::people::Home;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SettlementKind {
    /// A town of Men.
    Town,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Settlement {
    pub name: String,
    pub kind: SettlementKind,
    pub x: u32,
    pub y: u32,
    pub faction: FactionId,
}

/// A realm of towns.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Faction {
    pub name: String,
    /// Its seat first.
    pub towns: Vec<SettlementId>,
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
    let mut factions: Vec<Faction> = (0..count)
        .map(|f| Faction {
            name: format!("Realm of {}", place_name(hash(seed, 23, f as i64, 0))),
            towns: Vec::new(),
        })
        .collect();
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
                name: place_name(hash(atlas.seed, 22, towns.len() as i64, 0)),
                kind: SettlementKind::Town,
                x,
                y,
                faction: 0,
            });
        }
    }
    towns
}

/// How well a region suits a town of Men; none for water, hills and
/// mountains.
fn town_score(atlas: &Atlas, x: u32, y: u32) -> Option<u32> {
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

fn neighbours(size: u32, x: u32, y: u32) -> impl Iterator<Item = (u32, u32)> {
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

/// What a colony knows of the world beyond its edge: the days to cross
/// each region, the settlements and where the colony stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WorldMap {
    pub size: u32,
    /// [`crossing_days`] per region, row by row; 0 cannot be crossed.
    days: Vec<u8>,
    pub settlements: Vec<Settlement>,
    pub site: (u32, u32),
    /// Days from the colony to each settlement, reckoned at founding.
    pub days_away: Vec<Option<u32>>,
    pub factions: Vec<Faction>,
    pub relations: Relations,
    /// How each faction stands with the colony, -100 to 100.
    pub standing: Vec<i8>,
    /// Parties on their way to the colony or home from it.
    pub parties: Vec<Party>,
    pub next_party: u32,
    /// What the colony has agreed with factions.
    pub treaties: Vec<Treaty>,
}

impl WorldMap {
    pub fn new(atlas: &Atlas, site: (u32, u32)) -> WorldMap {
        let mut map = WorldMap {
            size: atlas.size,
            days: atlas
                .regions()
                .iter()
                .map(|r| crossing_days(r.biome, r.river))
                .collect(),
            settlements: atlas.settlements.clone(),
            site,
            days_away: Vec::new(),
            factions: atlas.factions.clone(),
            relations: atlas.relations.clone(),
            standing: vec![0; atlas.factions.len()],
            parties: Vec::new(),
            next_party: 0,
            treaties: Vec::new(),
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
            {
                let s = &mut self.standing[usize::from(town.faction)];
                *s = (*s + FOUNDER_GOODWILL).min(MOST_GOODWILL.max(*s));
            }
        }
    }

    /// With no news, every standing eases one step toward neutral, but an
    /// ally's does not.
    pub fn drift(&mut self) {
        for f in 0..self.standing.len() {
            if !self.holds(f as FactionId, TreatyKind::Alliance) {
                self.standing[f] -= self.standing[f].signum();
            }
        }
    }

    pub fn holds(&self, faction: FactionId, kind: TreatyKind) -> bool {
        self.treaties
            .iter()
            .any(|t| t.faction == faction && t.kind == kind)
    }

    /// How many times more often a faction's towns send migrants.
    pub fn migration_boost(&self, faction: FactionId) -> f32 {
        if self.holds(faction, TreatyKind::Migration) {
            2.0
        } else {
            1.0
        }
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
