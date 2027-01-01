//! The world map: one region per cell, generated from a seed. Height comes
//! from layered noise shaped into a continent, rivers from draining that
//! height to the sea, rain from wind carried west to east over the land, and
//! temperature from latitude and height. Only `+ - * /` and `sqrt` are used
//! on floats, so a seed gives the same map on every machine.

use crate::people::{HISTORY_YEARS, Register};
use crate::rng::Rng;
use crate::settlement::{
    Faction, Relations, Settlement, SettlementId, WorldMap, form_factions, form_warren_factions,
    neighbours, place_towns, place_warrens,
};
use crate::worldgen::Worldgen;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// World map widths offered at worldgen. Odd, so the map has a centre row
/// and column.
pub const ATLAS_SIZES: [u32; 3] = [65, 129, 257];
/// Height of the sea surface, on the 0 to 1000 height scale.
pub const SEA_LEVEL: u16 = 400;
pub const HILLS_AT: u16 = 680;
pub const MOUNTAINS_AT: u16 = 800;
/// A land cell this far below the water drained over it holds a lake.
const LAKE_DEPTH: u16 = 8;
/// Height of the land, before chains of mountains, past which it rises slowly.
const HIGH_LAND: f32 = 0.7;
/// Chains are a little lower than when one continent held all the land.
const RIDGE_SCALE: f32 = 0.9;
/// How much of the edge falloff chains ignore when they rise (0 to 0.5).
const LIFT_FREED: f32 = 0.3;
/// Share of the map below the sea before basins fill.
const SEA_SHARE: f32 = 0.55;
/// Land cells this many cells' worth of rain drain through carry a river,
/// per 129 cells of map width.
const RIVER_FLOW: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Biome {
    Ocean,
    Lake,
    Meadow,
    Forest,
    Wetland,
    Steppe,
    Desert,
    Tundra,
    Hills,
    Mountains,
}

impl Biome {
    pub const ALL: [Biome; 10] = [
        Biome::Ocean,
        Biome::Lake,
        Biome::Meadow,
        Biome::Forest,
        Biome::Wetland,
        Biome::Steppe,
        Biome::Desert,
        Biome::Tundra,
        Biome::Hills,
        Biome::Mountains,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Biome::Ocean => "ocean",
            Biome::Lake => "lake",
            Biome::Meadow => "meadow",
            Biome::Forest => "forest",
            Biome::Wetland => "wetland",
            Biome::Steppe => "steppe",
            Biome::Desert => "desert",
            Biome::Tundra => "tundra",
            Biome::Hills => "hills",
            Biome::Mountains => "mountains",
        }
    }

    pub fn is_water(self) -> bool {
        matches!(self, Biome::Ocean | Biome::Lake)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Region {
    /// 0 to 1000; the sea is at [`SEA_LEVEL`].
    pub height: u16,
    /// The surface of the water over this cell: its height on dry land,
    /// higher over a lake, and never lower downstream.
    pub water: u16,
    /// Average temperature in degrees Celsius.
    pub temperature: i8,
    /// 0 (none) to 100 (soaked).
    pub rain: u8,
    pub biome: Biome,
    pub river: bool,
    /// A volcano stands here; every world has at least one.
    pub volcano: bool,
    /// The cell this one drains into; ocean cells drain into themselves.
    pub down: u32,
    /// Ley strength, 0 to 100 (see `ley.rs`).
    pub ley: u8,
    /// Corruption, 0 to 100; never on water.
    pub corruption: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Atlas {
    /// The land seed: terrain, where towns can stand and who is near whom.
    pub seed: u64,
    /// The history seed: peoples, laws, families and everything that
    /// happened over the years (see 14, History seed).
    pub history_seed: u64,
    /// Years of history run so far; 0 for a bare land.
    pub years: i32,
    pub size: u32,
    pub name: String,
    regions: Vec<Region>,
    pub settlements: Vec<Settlement>,
    pub factions: Vec<Faction>,
    pub relations: Relations,
    /// Everyone who has lived in the world.
    pub people: Register,
    /// The ruler of the first elf realm (see 15, Rulers).
    pub first_elven_king: Option<crate::PersonId>,
    /// Roads built over the years of history, oldest first (see 14).
    pub roads: Vec<crate::road::Road>,
    /// Where the ley gathers, and the lines joining the strong ones (nodes
    /// by index). Land seed only.
    pub ley_nodes: Vec<crate::ley::LeyNode>,
    pub ley_lines: Vec<[u32; 2]>,
    /// Who holds each region, row by row; empty until history has run a
    /// year (see `territory.rs`).
    #[serde(default)]
    pub territory: Vec<Option<crate::FactionId>>,
    /// The counts this world was asked to be made with.
    #[serde(default)]
    pub settings: crate::WorldSettings,
}

/// A volcano per 100 regions of width, at least one, apart from each other.
const VOLCANO_SPACING: i64 = 6;

/// Stands volcanoes on the land, mountains first, then hills, then
/// anywhere dry, picking among equals by hash so a seed always makes the
/// same ones.
fn raise_volcanoes(seed: u64, size: u32, want: Option<usize>, regions: &mut [Region]) {
    let want = want.unwrap_or(1 + size as usize / 100);
    let mut land: Vec<(u64, usize)> = (0..regions.len())
        .filter(|&i| !regions[i].biome.is_water())
        .map(|i| {
            let tier = match regions[i].biome {
                Biome::Mountains => 2,
                Biome::Hills => 1,
                _ => 0,
            };
            let roll = Rng::mixed(seed ^ 0x0701_CA40 ^ ((i as u64) << 20)).next_u64() >> 8;
            ((tier << 56) | roll, i)
        })
        .collect();
    land.sort_unstable_by_key(|&(key, i)| (Reverse(key), i));
    let n = size as i64;
    let mut placed: Vec<(i64, i64)> = Vec::new();
    for (_, i) in land {
        let at = (i as i64 % n, i as i64 / n);
        if placed
            .iter()
            .any(|&(x, y)| (x - at.0).abs().max((y - at.1).abs()) < VOLCANO_SPACING)
        {
            continue;
        }
        regions[i].volcano = true;
        placed.push(at);
        if placed.len() == want {
            break;
        }
    }
}

/// Why a land region may not be founded on: someone lives on it, or less
/// than a day's travel away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    Here(SettlementId),
    Near(SettlementId),
}

/// The travel days a new site keeps from anyone living.
const KEEP_OFF: u32 = 1;

/// Per region, who of `lived` is under `days` of travel from it.
fn within(
    map: &WorldMap,
    lived: impl Iterator<Item = SettlementId>,
    days: u32,
) -> Vec<Option<Taken>> {
    let size = map.size;
    let index = |(x, y): (u32, u32)| (y * size + x) as usize;
    let mut taken = vec![None; (size * size) as usize];
    let mut open = BinaryHeap::new();
    for i in lived {
        let s = &map.settlements[usize::from(i)];
        open.push(Reverse((0, i, (s.x, s.y))));
    }
    // Walked backwards from each place: a trip from `n` through `at` pays
    // for entering `at`.
    while let Some(Reverse((d, who, at))) = open.pop() {
        if taken[index(at)].is_some() {
            continue;
        }
        taken[index(at)] = Some(if d == 0 {
            Taken::Here(who)
        } else {
            Taken::Near(who)
        });
        let next = d + u32::from(map.crossing(at.0, at.1));
        if next >= days {
            continue;
        }
        for n in neighbours(size, at.0, at.1) {
            if map.crossing(n.0, n.1) > 0 && taken[index(n)].is_none() {
                open.push(Reverse((next, who, n)));
            }
        }
    }
    taken
}

/// What a site to settle offers, from its region and the ones around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteInfo {
    /// Share of the ground under trees, 0 to 100.
    pub trees: u8,
    /// How much ore the stone holds, 0 to 100.
    pub ore: u8,
    pub water: Water,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Water {
    River,
    /// A river within [`WATER_REACH`] regions, or the sea or a lake across
    /// an edge.
    Lake,
    Coast,
    NearRiver,
    Dry,
}

/// How far, in regions, a site looks for water nearby.
pub const WATER_REACH: i64 = 2;

impl Atlas {
    /// A number that changes whenever anything the world map draws
    /// changes: a settlement (kind, place, realm, name), a road or bridge,
    /// or a realm's list of places. The map redraws when it differs from
    /// the one drawn last, whatever the town count did.
    pub fn map_stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.settlements.hash(&mut h);
        for f in &self.factions {
            f.towns.hash(&mut h);
        }
        self.territory.hash(&mut h);
        for r in &self.roads {
            (r.from, r.to, r.year).hash(&mut h);
            r.cells.hash(&mut h);
        }
        h.finish()
    }

    /// A world whose land and history both come from `seed`, with the
    /// default history length.
    pub fn generate(seed: u64, size: u32) -> Atlas {
        Atlas::generate_with(seed, seed, size, HISTORY_YEARS)
    }

    /// `generate`, with the counts of `settings`.
    pub fn generate_settled(seed: u64, size: u32, settings: crate::WorldSettings) -> Atlas {
        let land = Atlas::generate_land_with(seed, size, settings);
        Atlas::run_history(land, seed, HISTORY_YEARS)
    }

    /// A finished world: land from `land`, history from `history`.
    pub fn generate_with(land: u64, history: u64, size: u32, years: i32) -> Atlas {
        Atlas::run_history(Atlas::generate_land(land, size), history, years)
    }

    /// `years` of history from `history` on `land`, then the finished world.
    pub fn run_history(land: Atlas, history: u64, years: i32) -> Atlas {
        let mut run = Worldgen::start(land, history);
        for _ in 0..years {
            run.step();
        }
        run.finish()
    }

    /// The land only, from the land seed alone: terrain, the towns' sites and
    /// the realms they fall into by nearness. No people, no history.
    pub fn generate_land(seed: u64, size: u32) -> Atlas {
        Atlas::generate_land_with(seed, size, crate::WorldSettings::default())
    }

    /// `generate_land`, with the counts of `settings`, which the atlas keeps
    /// for the history to follow.
    pub fn generate_land_with(seed: u64, size: u32, settings: crate::WorldSettings) -> Atlas {
        assert!(size >= 3, "a world needs at least 3 by 3 regions");
        let n = size as usize;
        let heights = shape(seed, size);
        let (water, down, order) = drain(&heights, size);
        let rain = rainfall(seed, size, &heights);
        let mut flow: Vec<f32> = rain.iter().map(|&r| 0.2 + r).collect();
        for &i in order.iter().rev() {
            let d = down[i] as usize;
            if d != i {
                flow[d] += flow[i];
            }
        }
        let river_flow = RIVER_FLOW * size as f32 / 129.0;
        let mut regions = Vec::with_capacity(n * n);
        for i in 0..n * n {
            let (h, y) = (heights[i], (i / n) as u32);
            let temperature = temperature(seed, size, i, h, y);
            let ocean = water[i] < SEA_LEVEL;
            let lake = !ocean && water[i] >= h + LAKE_DEPTH;
            let biome = match () {
                _ if ocean => Biome::Ocean,
                _ if lake => Biome::Lake,
                _ => land_biome(h, temperature, rain[i]),
            };
            regions.push(Region {
                height: h,
                water: water[i],
                temperature,
                rain: (rain[i] * 100.0) as u8,
                biome,
                river: !biome.is_water() && flow[i] >= river_flow,
                volcano: false,
                down: down[i],
                ley: 0,
                corruption: 0,
            });
        }
        let (ley_nodes, ley_lines) = crate::ley::grow(seed, size, &mut regions);
        raise_volcanoes(seed, size, settings.volcanoes(), &mut regions);
        let mut atlas = Atlas {
            seed,
            history_seed: 0,
            years: 0,
            size,
            name: place_name(seed),
            regions,
            settlements: Vec::new(),
            factions: Vec::new(),
            relations: Relations::default(),
            people: Register::default(),
            first_elven_king: None,
            roads: Vec::new(),
            ley_nodes,
            ley_lines,
            territory: Vec::new(),
            settings,
        };
        let mut towns = place_towns(&atlas);
        let (mut factions, relations) = form_factions(seed, &mut towns);
        let mut warrens = place_warrens(&atlas, &towns, settings.warrens());
        let (goblin_factions, relations) = form_warren_factions(
            seed,
            &mut warrens,
            towns.len(),
            factions.len(),
            &relations,
            &factions,
        );
        factions.extend(goblin_factions);
        atlas.relations = relations;
        atlas.factions = factions;
        atlas.settlements = towns.into_iter().chain(warrens).collect();
        atlas
    }

    /// Settling on water is refused; everything else can be settled.
    pub fn can_settle(&self, x: u32, y: u32) -> bool {
        x < self.size && y < self.size && !self.get(x, y).biome.is_water()
    }

    /// The regions a colony may not be founded on though they are land, row
    /// by row. A settlement that is not a ruin, as the world map draws it,
    /// is lived in. Walks the whole map, so work it out once.
    pub fn taken(&self) -> Vec<Option<Taken>> {
        // Any site will do: only the travel costs and the places are used.
        let map = WorldMap::new(self, (0, 0));
        let lived =
            (0..self.settlements.len() as SettlementId).filter(|&i| !self.people.lore.is_ruin(i));
        within(&map, lived, KEEP_OFF)
    }

    pub fn site(&self, x: u32, y: u32) -> SiteInfo {
        let here = self.get(x, y);
        let cover = match here.biome {
            Biome::Forest => 55,
            Biome::Wetland => 30,
            Biome::Hills => 20,
            Biome::Meadow => 10,
            Biome::Steppe | Biome::Mountains => 4,
            Biome::Tundra => 2,
            Biome::Desert | Biome::Ocean | Biome::Lake => 0,
        };
        let trees = (cover as f32 * (0.5 + here.rain as f32 / 100.0)).min(100.0) as u8;
        let above = here.height.saturating_sub(SEA_LEVEL) as f32 / 600.0;
        let veins = layered(self.seed, 8, x as f32, y as f32, 6.0, 2);
        let ore = if here.biome.is_water() {
            0
        } else {
            ((veins * 0.6 + above * 0.5) * 100.0).clamp(0.0, 100.0) as u8
        };
        let mut water = if here.river { Water::River } else { Water::Dry };
        for dy in -WATER_REACH..=WATER_REACH {
            for dx in -WATER_REACH..=WATER_REACH {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= self.size as i64 || ny >= self.size as i64 {
                    continue;
                }
                let other = self.get(nx as u32, ny as u32);
                // The ground has a shore only towards a region across
                // one of its edges (see surface.rs).
                let edge = dx.abs() + dy.abs() == 1;
                let found = match other.biome {
                    Biome::Lake if edge => Water::Lake,
                    Biome::Ocean if edge => Water::Coast,
                    _ if other.river => Water::NearRiver,
                    _ => Water::Dry,
                };
                if rank(found) < rank(water) {
                    water = found;
                }
            }
        }
        SiteInfo { trees, ore, water }
    }

    /// The seed for a colony settled at a site, so the same site of the
    /// same world always starts the same way.
    pub fn site_seed(&self, x: u32, y: u32) -> u64 {
        hash(self.seed, 9, x as i64, y as i64)
    }

    pub fn get(&self, x: u32, y: u32) -> &Region {
        &self.regions[(y * self.size + x) as usize]
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
}

fn rank(water: Water) -> u8 {
    match water {
        Water::River => 0,
        Water::Lake => 1,
        Water::Coast => 2,
        Water::NearRiver => 3,
        Water::Dry => 4,
    }
}

/// A world's name, or a town of Men's, from the seed.
pub fn place_name(seed: u64) -> String {
    crate::names::place(crate::names::Tongue::Men, seed)
}

fn land_biome(height: u16, temperature: i8, rain: f32) -> Biome {
    match () {
        _ if height >= MOUNTAINS_AT => Biome::Mountains,
        _ if height >= HILLS_AT => Biome::Hills,
        _ if temperature < -4 => Biome::Tundra,
        _ if rain < 0.2 => Biome::Desert,
        _ if rain < 0.36 => Biome::Steppe,
        _ if rain > 0.72 && height < SEA_LEVEL + 60 => Biome::Wetland,
        _ if rain > 0.52 => Biome::Forest,
        _ => Biome::Meadow,
    }
}

pub(crate) fn hash(seed: u64, layer: u64, x: i64, y: i64) -> u64 {
    let mut z = seed
        ^ layer.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (x as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (y as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn lattice(seed: u64, layer: u64, x: i64, y: i64) -> f32 {
    (hash(seed, layer, x, y) >> 40) as f32 / (1u64 << 24) as f32
}

/// Smooth value noise, 0 to 1, with lattice points `cell` apart.
fn value(seed: u64, layer: u64, x: f32, y: f32, cell: f32) -> f32 {
    let (fx, fy) = (x / cell, y / cell);
    let (ix, iy) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - ix, fy - iy);
    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let (ix, iy) = (ix as i64, iy as i64);
    let at = |dx, dy| lattice(seed, layer, ix + dx, iy + dy);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// Octaves of value noise, each half the size and weight of the last.
pub(crate) fn layered(seed: u64, layer: u64, x: f32, y: f32, cell: f32, octaves: u32) -> f32 {
    let (mut sum, mut weight, mut total, mut cell) = (0.0, 1.0, 0.0, cell);
    for octave in 0..octaves {
        sum += weight * value(seed, layer * 16 + octave as u64, x, y, cell);
        total += weight;
        weight *= 0.5;
        cell *= 0.5;
    }
    sum / total
}

/// Heights 0 to 1000: noise, pulled down towards the map edge so the land
/// is a continent in a sea, with ridged noise raising mountain chains. The
/// outermost ring is always sea, so every river has somewhere to end.
fn shape(seed: u64, size: u32) -> Vec<u16> {
    let n = size as usize;
    let scale = size as f32 / 129.0;
    let mid = (size - 1) as f32 / 2.0;
    let (ridge_cell, ridge_power, spurs) = mountain_style(seed);
    let masses = landmasses(seed);
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32, y as f32);
            let base = layered(seed, 1, fx, fy, 40.0 * scale, 5);
            let chain = |layer, cell: f32| {
                1.0 - (2.0 * layered(seed, layer, fx, fy, cell * scale, 3) - 1.0).abs()
            };
            // A second, finer set of chains makes separate ranges and spurs
            // where one set would make a single long wall.
            let ridge = chain(2, ridge_cell).max(chain(7, ridge_cell * 0.55) * spurs);
            // Chains rise only in patches, each patch its own range.
            let patch = ((layered(seed, 8, fx, fy, 20.0 * scale, 2) - 0.35) * 5.0).clamp(0.0, 1.0);
            let ridge = ridge * patch;
            // Warping the distance to the edge keeps the coast from tracing a circle.
            let wx = layered(seed, 5, fx, fy, 56.0 * scale, 2) - 0.5;
            let wy = layered(seed, 6, fx, fy, 56.0 * scale, 2) - 0.5;
            let (px, py) = ((fx - mid) / mid + wx * 0.5, (fy - mid) / mid + wy * 0.5);
            // Distance to the nearest landmass's middle, 1 at its shore.
            let edge = masses
                .iter()
                .map(|&(cx, cy, radius)| {
                    let (dx, dy) = (px - cx, py - cy);
                    (dx * dx + dy * dy).sqrt() / radius
                })
                .fold(f32::MAX, f32::min)
                .min(1.0);
            let land = 0.66 + (base - 0.5) * 1.5 - edge * edge * 0.5;
            // Chains are lifted by how far inland a place is, not by the
            // edge falloff, so the main range is not drawn to the middle.
            let lift = ((land + edge * edge * LIFT_FREED - 0.42) * 4.0).clamp(0.0, 1.0);
            // The highest ground comes from the chains, not from one tall
            // middle, so a world can hold several ranges.
            let land = land.min(HIGH_LAND) + (land - HIGH_LAND).max(0.0) * 0.25;
            let h = land * 0.8
                + 0.04
                + ridge * ridge * ridge * ridge * ridge_power * RIDGE_SCALE * lift;
            out.push((h.clamp(0.0, 0.999) * 1000.0) as i32);
        }
    }
    // Shift every height so the same share of each world is sea, however
    // high or low its noise came out.
    let mut sorted = out.clone();
    sorted.sort_unstable();
    let shift = SEA_LEVEL as i32 - sorted[(sorted.len() as f32 * SEA_SHARE) as usize];
    out.iter()
        .enumerate()
        .map(|(i, &h)| {
            let h = (h + shift).clamp(0, 999) as u16;
            let (x, y) = (i % n, i / n);
            let rim = x == 0 || y == 0 || x == n - 1 || y == n - 1;
            if rim { h.min(SEA_LEVEL - 1) } else { h }
        })
        .collect()
}

/// Where the land stands: `(x, y, radius)` of each landmass, in halves of the
/// map's width from its middle. Half of all worlds are one continent, a
/// quarter are two, a quarter an archipelago of several islands.
fn landmasses(seed: u64) -> Vec<(f32, f32, f32)> {
    let unit = |k: i64| (hash(seed, 43, k, 0) >> 40) as f32 / (1u64 << 24) as f32;
    let style = unit(0);
    if style < 0.5 {
        return vec![(0.0, 0.0, 1.0)];
    }
    if style < 0.75 {
        let angle = unit(1) * 3.1;
        let (ax, ay) = (angle_cos(angle) * 0.42, angle_sin(angle) * 0.42);
        return vec![(ax, ay, 0.62), (-ax, -ay, 0.62)];
    }
    let islands = 4 + (unit(1) * 3.0) as i64;
    (0..islands)
        .map(|i| {
            let angle = (i as f32 + unit(2 + i * 3)) * std::f32::consts::TAU / islands as f32;
            let reach = 0.35 + unit(3 + i * 3) * 0.3;
            let radius = 0.3 + unit(4 + i * 3) * 0.2;
            (angle_cos(angle) * reach, angle_sin(angle) * reach, radius)
        })
        .collect()
}

/// Cosine and sine from a short series, since only `+ - * /` and `sqrt` are
/// used on floats so every machine draws the same map. `angle` is in
/// 0 to 2 pi.
fn angle_sin(angle: f32) -> f32 {
    let pi = std::f32::consts::PI;
    let (x, flip) = if angle > pi {
        (angle - pi, -1.0)
    } else {
        (angle, 1.0)
    };
    // Bhaskara's approximation on 0 to pi.
    flip * 16.0 * x * (pi - x) / (5.0 * pi * pi - 4.0 * x * (pi - x))
}

fn angle_cos(angle: f32) -> f32 {
    let turn = if angle > 3.0 * std::f32::consts::FRAC_PI_2 {
        std::f32::consts::TAU
    } else {
        0.0
    };
    angle_sin(angle + std::f32::consts::FRAC_PI_2 - turn)
}

/// How mountainous a world is, from its seed: the width between chains of
/// mountains, how high they rise and how much the finer chains count. Some
/// worlds get a few great ranges, some many small ones, some hardly any.
fn mountain_style(seed: u64) -> (f32, f32, f32) {
    let unit = |k: i64| (hash(seed, 40, k, 0) >> 40) as f32 / (1u64 << 24) as f32;
    (
        18.0 + unit(0) * 22.0,
        0.4 + unit(1) * 0.4,
        0.5 + unit(2) * 0.45,
    )
}

/// How far a world leans from the usual climate: extra rain (a lush or a
/// dry world) and extra warmth in degrees (a cold or a hot one).
fn climate_lean(seed: u64) -> (f32, f32) {
    let unit = |k: i64| (hash(seed, 41, k, 0) >> 40) as f32 / (1u64 << 24) as f32;
    ((unit(0) - 0.5) * 0.24, (unit(1) - 0.5) * 8.0)
}

/// Floods inward from the map edge, lowest first, ties in a scattered order
/// so rivers wander across flats instead of running in straight lines. Each cell drains into
/// the cell the flood reached it from, so every cell drains to the edge,
/// and a basin fills up to the rim it overflows at. Returns the water
/// level over each cell, where it drains and the order cells were reached.
fn drain(heights: &[u16], size: u32) -> (Vec<u16>, Vec<u32>, Vec<usize>) {
    let n = size as usize;
    let mut water = vec![u16::MAX; n * n];
    let mut down = vec![u32::MAX; n * n];
    let mut order = Vec::with_capacity(n * n);
    let mut open = BinaryHeap::new();
    for i in 0..n * n {
        let (x, y) = (i % n, i / n);
        if x == 0 || y == 0 || x == n - 1 || y == n - 1 {
            water[i] = heights[i];
            down[i] = i as u32;
            open.push(Reverse((heights[i], hash(0, 7, i as i64, 0), i)));
        }
    }
    while let Some(Reverse((level, _, i))) = open.pop() {
        if level > water[i] {
            continue;
        }
        order.push(i);
        let (x, y) = ((i % n) as i64, (i / n) as i64);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= n as i64 || ny >= n as i64 {
                continue;
            }
            let j = ny as usize * n + nx as usize;
            if down[j] != u32::MAX {
                continue;
            }
            water[j] = heights[j].max(level);
            down[j] = if water[i] < SEA_LEVEL && water[j] < SEA_LEVEL {
                j as u32
            } else {
                i as u32
            };
            open.push(Reverse((water[j], hash(0, 7, j as i64, 0), j)));
        }
    }
    (water, down, order)
}

/// Rain 0 to 1. Wind blows west to east: it picks up wet air over the sea
/// and loses it over land, most where the land climbs, so the far side of
/// a range is dry.
fn rainfall(seed: u64, size: u32, heights: &[u16]) -> Vec<f32> {
    let n = size as usize;
    let scale = size as f32 / 129.0;
    let (wetness, _) = climate_lean(seed);
    let mut wind = vec![0.0f32; n * n];
    for y in 0..n {
        let mut air: f32 = 1.0;
        let mut last = heights[y * n];
        for x in 0..n {
            let i = y * n + x;
            let h = heights[i];
            if h < SEA_LEVEL {
                air = (air + 0.08 / scale).min(1.0);
            } else {
                let climb = h.saturating_sub(last) as f32 / 1000.0;
                air = (air * (1.0 - 0.01 / scale) - climb * 1.1).max(0.0);
            }
            last = h;
            wind[i] = air;
        }
    }
    // Rows are carried apart, so air from a few rows either side is mixed
    // in to keep one row's ridge from striping the map.
    let mut out = vec![0.0; n * n];
    for y in 0..n {
        for x in 0..n {
            let rows = y.saturating_sub(3)..(y + 4).min(n);
            let count = rows.len() as f32;
            let air = rows.map(|r| wind[r * n + x]).sum::<f32>() / count;
            let local = layered(seed, 3, x as f32, y as f32, 24.0 * scale, 3);
            out[y * n + x] = (air * 0.6 + local * 0.55 - 0.1 + wetness).clamp(0.0, 1.0);
        }
    }
    out
}

/// Warm at the middle row, cold at the top and bottom edges, 5 degrees
/// colder for every 100 height above the sea.
fn temperature(seed: u64, size: u32, i: usize, height: u16, y: u32) -> i8 {
    let mid = (size - 1) as f32 / 2.0;
    let from_pole = 1.0 - (y as f32 - mid).abs() / mid;
    let above = height.saturating_sub(SEA_LEVEL) as f32;
    let n = size as usize;
    let jitter = layered(
        seed,
        4,
        (i % n) as f32,
        y as f32,
        16.0 * size as f32 / 129.0,
        2,
    ) * 6.0
        - 3.0;
    (-16.0 + 46.0 * from_pole - above * 0.05 + jitter + climate_lean(seed).1).clamp(-60.0, 60.0)
        as i8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_always_makes_the_same_map_and_another_seed_a_different_one() {
        let a = Atlas::generate(7, 65);
        assert_eq!(a, Atlas::generate(7, 65));
        assert_ne!(a.regions, Atlas::generate(8, 65).regions);
        assert_eq!(a.regions().len(), 65 * 65);
    }

    /// Sizes of the separate mountain ranges of a world.
    fn ranges(atlas: &Atlas) -> Vec<usize> {
        let n = atlas.size as i64;
        let mountain = |i: i64| atlas.regions[i as usize].biome == Biome::Mountains;
        let mut seen = vec![false; (n * n) as usize];
        let mut sizes = Vec::new();
        for start in (0..n * n).filter(|&i| mountain(i)) {
            if seen[start as usize] {
                continue;
            }
            let (mut stack, mut size) = (vec![start], 0);
            seen[start as usize] = true;
            while let Some(i) = stack.pop() {
                size += 1;
                for (dx, dy) in [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (-1, -1),
                    (1, -1),
                    (-1, 1),
                ] {
                    let (x, y) = (i % n + dx, i / n + dy);
                    let j = y * n + x;
                    if (0..n).contains(&x)
                        && (0..n).contains(&y)
                        && mountain(j)
                        && !seen[j as usize]
                    {
                        seen[j as usize] = true;
                        stack.push(j);
                    }
                }
            }
            sizes.push(size);
        }
        sizes
    }

    #[test]
    fn worlds_differ_in_their_mountains_and_climate() {
        let worlds: Vec<Atlas> = (1..=16).map(|s| Atlas::generate(s, 129)).collect();
        let share = |a: &Atlas, b: Biome| {
            a.regions.iter().filter(|r| r.biome == b).count() as f32 / a.regions.len() as f32
        };
        let mountain: Vec<f32> = worlds.iter().map(|a| share(a, Biome::Mountains)).collect();
        let (low, high) = (
            mountain.iter().cloned().fold(f32::MAX, f32::min),
            mountain.iter().cloned().fold(f32::MIN, f32::max),
        );
        assert!(high - low > 0.05, "mountain share only {low} to {high}");
        let counts: std::collections::HashSet<usize> = worlds
            .iter()
            .map(|a| ranges(a).iter().filter(|&&s| s >= 6).count())
            .collect();
        assert!(counts.len() >= 4, "range counts {counts:?}");
        for (seed, a) in worlds.iter().enumerate() {
            let big = ranges(a).iter().filter(|&&s| s >= 6).count();
            assert!(big >= 2, "seed {} has {big} ranges", seed + 1);
        }
        for b in [Biome::Desert, Biome::Forest, Biome::Tundra] {
            let shares: Vec<f32> = worlds.iter().map(|a| share(a, b)).collect();
            let (low, high) = (
                shares.iter().cloned().fold(f32::MAX, f32::min),
                shares.iter().cloned().fold(f32::MIN, f32::max),
            );
            assert!(high > low + 0.04, "{b:?} share only {low} to {high}");
        }
    }

    #[test]
    fn mountains_form_several_ranges_not_one_mass() {
        let worlds: Vec<Vec<usize>> = (1..=20)
            .map(|s| {
                let mut r = ranges(&Atlas::generate(s, 129));
                r.retain(|&size| size >= 6);
                r.sort_unstable_by(|a, b| b.cmp(a));
                r
            })
            .collect();
        let count = worlds.iter().map(Vec::len).sum::<usize>() as f32 / 20.0;
        assert!(count >= 4.8, "{count} ranges a world");
        let lone = worlds
            .iter()
            .map(|r| r[0] as f32 / r.iter().sum::<usize>() as f32)
            .sum::<f32>()
            / 20.0;
        assert!(lone <= 0.7, "the largest range is {lone} of the mountains");
    }

    #[test]
    fn some_worlds_are_wet_or_warm_and_others_dry_or_cold() {
        let worlds: Vec<(Atlas, (f32, f32))> = (1..=20)
            .map(|s| (Atlas::generate(s, 65), climate_lean(s)))
            .collect();
        let mean = |a: &Atlas, f: fn(&Region) -> f32| {
            a.regions.iter().map(f).sum::<f32>() / a.regions.len() as f32
        };
        let by = |pick: fn(&(f32, f32)) -> f32, high: bool| {
            worlds
                .iter()
                .max_by(|a, b| {
                    let (x, y) = (pick(&a.1), pick(&b.1));
                    if high {
                        x.total_cmp(&y)
                    } else {
                        y.total_cmp(&x)
                    }
                })
                .unwrap()
        };
        let wet = |r: &Region| r.rain as f32;
        let warm = |r: &Region| r.temperature as f32;
        let (lush, dry) = (by(|l| l.0, true), by(|l| l.0, false));
        assert!(mean(&lush.0, wet) > mean(&dry.0, wet) + 8.0);
        let (hot, cold) = (by(|l| l.1, true), by(|l| l.1, false));
        assert!(mean(&hot.0, warm) > mean(&cold.0, warm) + 4.0);
    }

    #[test]
    fn every_seed_has_its_own_mountain_style() {
        let styles: Vec<(f32, f32, f32)> = (1..=20).map(mountain_style).collect();
        for k in 0..3 {
            let v: Vec<f32> = styles.iter().map(|s| [s.0, s.1, s.2][k]).collect();
            let (low, high) = (
                v.iter().cloned().fold(f32::MAX, f32::min),
                v.iter().cloned().fold(f32::MIN, f32::max),
            );
            assert!(high - low > 0.2 * high, "style only {low} to {high}");
        }
    }

    /// Capping plain land and adding spurs only nudge the mountain share
    /// (about 5.9% of a world, 6.7% with no cap, 5.4% with no spurs), so
    /// this pins the average over 20 worlds to a narrow band.
    #[test]
    fn mountains_cover_about_six_in_a_hundred_regions() {
        let share: f32 = (1..=20)
            .map(|s| {
                let a = Atlas::generate(s, 65);
                let m = a.regions.iter().filter(|r| r.biome == Biome::Mountains);
                m.count() as f32 / a.regions.len() as f32
            })
            .sum::<f32>()
            / 20.0;
        assert!((0.056..0.063).contains(&share), "mountain share {share}");
    }

    #[test]
    fn every_world_has_a_volcano_on_dry_land_and_the_same_ones_each_time() {
        for size in [33, 65, 129] {
            for seed in 0..12 {
                let atlas = Atlas::generate_land(seed, size);
                let at: Vec<usize> = (0..atlas.regions().len())
                    .filter(|&i| atlas.regions()[i].volcano)
                    .collect();
                assert!(!at.is_empty(), "seed {seed} size {size} has no volcano");
                assert!(at.len() <= 1 + size as usize / 100);
                assert!(at.iter().all(|&i| !atlas.regions()[i].biome.is_water()));
                assert_eq!(atlas, Atlas::generate_land(seed, size));
            }
        }
    }

    #[test]
    fn the_edge_is_sea_and_the_land_is_a_continent() {
        for seed in 1..=8 {
            let atlas = Atlas::generate(seed, 129);
            let s = atlas.size;
            for k in 0..s {
                for (x, y) in [(k, 0), (0, k), (k, s - 1), (s - 1, k)] {
                    assert_eq!(atlas.get(x, y).biome, Biome::Ocean, "seed {seed}");
                }
            }
            let land = atlas
                .regions()
                .iter()
                .filter(|r| !r.biome.is_water())
                .count();
            let share = land as f32 / atlas.regions().len() as f32;
            assert!((0.3..0.75).contains(&share), "seed {seed}: land {share}");
        }
    }

    #[test]
    fn water_runs_downhill_to_the_sea_and_rivers_join_on_the_way() {
        let atlas = Atlas::generate(3, 129);
        let rivers = atlas.regions().iter().filter(|r| r.river).count();
        assert!(rivers > 30, "{rivers} river cells");
        for start in 0..atlas.regions().len() {
            let (mut i, mut steps) = (start, 0);
            while atlas.regions[i].biome != Biome::Ocean {
                let next = atlas.regions[i].down as usize;
                assert_ne!(next, i, "a land cell drains into itself");
                let d = i.abs_diff(next);
                assert!(d == 1 || d == atlas.size as usize, "drains to a neighbour");
                assert!(atlas.regions[next].water <= atlas.regions[i].water);
                assert!(atlas.regions[i].water >= atlas.regions[i].height);
                i = next;
                steps += 1;
                assert!(steps < atlas.regions().len(), "drain loops");
            }
        }
        let fed = atlas
            .regions()
            .iter()
            .filter(|r| r.river)
            .filter(|r| {
                let d = &atlas.regions[r.down as usize];
                d.river || d.biome.is_water()
            })
            .count();
        assert_eq!(fed, rivers, "a river flows into a river, a lake or the sea");
    }

    #[test]
    fn the_poles_are_cold_the_middle_warm_and_peaks_colder_than_shores() {
        let atlas = Atlas::generate(5, 129);
        let row = |y: u32| -> f32 {
            (0..atlas.size)
                .map(|x| atlas.get(x, y).temperature as f32)
                .sum::<f32>()
                / atlas.size as f32
        };
        assert!(row(64) > row(10) + 25.0, "{} vs {}", row(64), row(10));
        assert!(row(64) > row(118) + 25.0);
        let polar = (0..atlas.size).flat_map(|x| [(x, 8), (x, 120)]);
        assert!(
            polar
                .clone()
                .all(|(x, y)| atlas.get(x, y).biome != Biome::Desert)
        );
        let peak = atlas.regions().iter().max_by_key(|r| r.height).unwrap();
        assert!(peak.biome == Biome::Mountains && peak.temperature < 20);
    }

    #[test]
    fn every_biome_turns_up_across_a_few_worlds() {
        let mut seen = std::collections::HashSet::new();
        for seed in 1..=6 {
            seen.extend(Atlas::generate(seed, 129).regions().iter().map(|r| r.biome));
        }
        for biome in Biome::ALL {
            assert!(seen.contains(&biome), "no {}", biome.name());
        }
    }

    #[test]
    fn worlds_are_named_from_the_seed_in_letters_only() {
        let a = Atlas::generate(11, 65);
        assert_eq!(a.name, Atlas::generate(11, 65).name);
        let names: std::collections::HashSet<_> = (0..40).map(place_name).collect();
        assert!(names.len() > 35, "{} distinct of 40", names.len());
        for n in &names {
            assert!(
                n.len() >= 3 && n.chars().all(|c| c.is_ascii_alphabetic()),
                "{n}"
            );
            assert!(n.starts_with(|c: char| c.is_ascii_uppercase()));
        }
    }

    #[test]
    fn sites_read_trees_ore_and_water_from_the_land_around() {
        let atlas = Atlas::generate(4, 129);
        let all = || (0..atlas.size).flat_map(|y| (0..atlas.size).map(move |x| (x, y)));
        let land: Vec<_> = all().filter(|&(x, y)| atlas.can_settle(x, y)).collect();
        assert!(!atlas.can_settle(0, 0), "the sea cannot be settled");
        let mean = |biome: Biome, f: &dyn Fn(SiteInfo) -> u32| {
            let at: Vec<_> = land
                .iter()
                .filter(|&&(x, y)| atlas.get(x, y).biome == biome)
                .collect();
            at.iter().map(|&&(x, y)| f(atlas.site(x, y))).sum::<u32>() / at.len().max(1) as u32
        };
        let trees = |s: SiteInfo| s.trees as u32;
        assert!(mean(Biome::Forest, &trees) > 3 * mean(Biome::Steppe, &trees).max(1));
        let ore = |s: SiteInfo| s.ore as u32;
        assert!(mean(Biome::Mountains, &ore) > mean(Biome::Meadow, &ore) + 10);
        for &(x, y) in &land {
            let site = atlas.site(x, y);
            assert_eq!(site.water == Water::River, atlas.get(x, y).river);
        }
        let coast = land.iter().find(|&&(x, y)| {
            !atlas.get(x, y).river && (x > 0 && atlas.get(x - 1, y).biome == Biome::Ocean)
        });
        let &(x, y) = coast.unwrap();
        assert!(matches!(atlas.site(x, y).water, Water::Lake | Water::Coast));
        assert_ne!(atlas.site_seed(x, y), atlas.site_seed(x + 1, y));
    }

    #[test]
    fn land_far_downwind_of_a_range_is_drier_than_its_windward_side() {
        let heights = {
            let mut h = vec![300; 64 * 64];
            for y in 0..64 {
                for x in 4..60 {
                    h[y * 64 + x] = if (28..32).contains(&x) { 950 } else { 450 };
                }
            }
            h
        };
        let rain = rainfall(1, 64, &heights);
        let side = |x0: usize| -> f32 {
            (0..64)
                .flat_map(|y| (x0..x0 + 6).map(move |x| y * 64 + x))
                .map(|i| rain[i])
                .sum::<f32>()
        };
        assert!(side(20) > side(34) * 1.5, "{} vs {}", side(20), side(34));
    }

    fn at(atlas: &Atlas, i: SettlementId) -> usize {
        let s = &atlas.settlements[usize::from(i)];
        (s.y * atlas.size + s.x) as usize
    }

    fn lived(atlas: &Atlas) -> impl Iterator<Item = SettlementId> + '_ {
        (0..atlas.settlements.len() as SettlementId).filter(|&i| !atlas.people.lore.is_ruin(i))
    }

    #[test]
    fn a_living_town_warren_and_camp_are_taken_and_the_region_beside_is_free() {
        use crate::SettlementKind::{Camp, Town, Warren};
        let mut left = vec![Town, Warren, Camp];
        for seed in 0..36 {
            let atlas = Atlas::generate(seed, 65);
            let taken = atlas.taken();
            let map = WorldMap::new(&atlas, (0, 0));
            for i in lived(&atlas) {
                let s = &atlas.settlements[usize::from(i)];
                assert_eq!(taken[at(&atlas, i)], Some(Taken::Here(i)), "{}", s.name);
                let beside = neighbours(atlas.size, s.x, s.y).find(|&n| {
                    atlas.can_settle(n.0, n.1)
                        && lived(&atlas).all(|o| {
                            let o = &atlas.settlements[usize::from(o)];
                            (o.x, o.y) != n
                        })
                });
                let Some(n) = beside else { continue };
                assert!(map.travel_days(n, (s.x, s.y)).unwrap() >= KEEP_OFF);
                assert_eq!(taken[(n.1 * atlas.size + n.0) as usize], None);
                left.retain(|&k| k != s.kind);
            }
            if left.is_empty() {
                return;
            }
        }
        panic!("no seed has a living {left:?}");
    }

    #[test]
    fn taken_follows_the_travel_days_of_the_world() {
        let atlas = Atlas::generate(5, 65);
        let map = WorldMap::new(&atlas, (0, 0));
        let days = 4;
        let taken = within(&map, lived(&atlas), days);
        let mut near = 0;
        for y in 0..atlas.size {
            for x in 0..atlas.size {
                let beside: Vec<_> = lived(&atlas)
                    .filter(|&i| {
                        let s = &atlas.settlements[usize::from(i)];
                        s.x.abs_diff(x) < days && s.y.abs_diff(y) < days
                    })
                    .collect();
                let close = |i: SettlementId| {
                    let s = &atlas.settlements[usize::from(i)];
                    atlas.can_settle(x, y)
                        && map
                            .travel_days((x, y), (s.x, s.y))
                            .is_some_and(|d| d < days)
                };
                let got = taken[(y * atlas.size + x) as usize];
                assert_eq!(got.is_some(), beside.into_iter().any(close), "{x},{y}");
                if let Some(Taken::Near(i)) = got {
                    assert!(close(i), "{x},{y}");
                    near += 1;
                }
            }
        }
        assert!(near > 0);
    }

    #[test]
    fn a_ruin_is_free_until_someone_lives_on_it_again() {
        let (mut atlas, ruin) = (0..36)
            .find_map(|seed| {
                let atlas = Atlas::generate(seed, 65);
                let taken = atlas.taken();
                let ruin = atlas
                    .people
                    .lore
                    .ruins
                    .iter()
                    .map(|r| r.place)
                    .find(|&p| taken[at(&atlas, p)].is_none());
                ruin.map(|p| (atlas, p))
            })
            .expect("a world with an empty ruin");
        let mut warren = atlas.settlements[usize::from(ruin)].clone();
        warren.kind = crate::SettlementKind::Warren;
        atlas.settlements.push(warren);
        let new = (atlas.settlements.len() - 1) as SettlementId;
        assert_eq!(atlas.taken()[at(&atlas, ruin)], Some(Taken::Here(new)));
    }
}
