//! Settlements: places on the world map where a people lives, and the
//! coarse map a colony keeps of the world around it to reckon travel by
//! (see 14). Towns of Men stand on meadows, river valleys and coasts,
//! never two close together.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::atlas::{Atlas, Biome, hash, place_name};

pub type SettlementId = u16;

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
        };
        map.days_away = map
            .settlements
            .iter()
            .map(|s| map.travel_days(site, (s.x, s.y)))
            .collect();
        map
    }

    pub fn crossing(&self, x: u32, y: u32) -> u8 {
        self.days[(y * self.size + x) as usize]
    }

    /// Days on the quickest way from `from` to `to`, stepping to any of the
    /// eight neighbouring regions and paying for each region entered. None
    /// when water cuts them off.
    pub fn travel_days(&self, from: (u32, u32), to: (u32, u32)) -> Option<u32> {
        if self.days.is_empty() {
            return None;
        }
        let index = |(x, y): (u32, u32)| (y * self.size + x) as usize;
        let mut best = vec![u32::MAX; self.days.len()];
        let mut open = BinaryHeap::new();
        best[index(from)] = 0;
        open.push(Reverse((0, from)));
        while let Some(Reverse((d, at))) = open.pop() {
            if at == to {
                return Some(d);
            }
            if d > best[index(at)] {
                continue;
            }
            for n in neighbours(self.size, at.0, at.1) {
                let cost = self.crossing(n.0, n.1);
                let next = d + u32::from(cost);
                if cost > 0 && next < best[index(n)] {
                    best[index(n)] = next;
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
