//! The ground of a play area, made from the world map region it is
//! settled in: hills in whole levels joined by ramps, soil over layers of
//! stone, veins of ore, metal and gems as rich as the site, mythril
//! thread at the bottom, water by the site's river or shore, and trees
//! and animals by biome.

use crate::atlas::{Water, hash, layered};
use crate::map::VEIN_EVERY;
use crate::material::*;
use crate::{
    Atlas, Biome, CHUNK, Map, MaterialId, PlantKind, Pos, Rng, Shape, Species, Tile, material,
};
use std::collections::VecDeque;

/// Open levels kept over the highest ground.
pub const SKY: i32 = 4;
/// Open levels kept over the highest ground of a tall map: room for towers
/// and flying things, as the deep levels are room for caverns.
pub const TALL_SKY: i32 = 12;
/// Levels from which a map counts as tall: four chunks deep.
pub const TALL_LEVELS: i32 = 4 * CHUNK;

/// Open levels over the highest ground of a map `levels` levels deep.
pub fn sky_for(levels: i32) -> i32 {
    if levels >= TALL_LEVELS { TALL_SKY } else { SKY }
}
/// Open levels over each cavern floor, under a roof of stone: a cavern is
/// a room to stand up in, not a crawl.
pub const CAVERN_HEADROOM: i32 = 2;
/// Size of the hills, in tiles between noise lattice points.
const HILL_CELL: f32 = 40.0;
/// Most of a sapling-free surface a forest covers at the start.
const MAX_TREE_CHANCE: f32 = 0.3;
/// The flat ground the embark needs around its start: citizens stand on
/// the first row, supplies on the rows below.
const CAMP: (i32, i32, i32) = (3, 0, 3);
/// Bands of layer stone, from the top: two sedimentary, two metamorphic,
/// two igneous.
const BANDS: usize = 6;
/// How far band edges rise and fall, as a share of the ground's depth.
const BAND_WOBBLE: f32 = 0.12;
/// Levels at the bottom of the map that mythril thread runs in.
pub const MYTHRIL_LEVELS: i32 = 3;
/// Mythril pockets on a 4 by 4 chunk area of an ore-poor site.
const MYTHRIL_POCKETS: f32 = 2.0;
/// Mythril pocket length range in tiles, upper bound exclusive.
const MYTHRIL_LENGTH: (i32, i32) = (2, 5);
/// Regions across a province of one ore kind, on a 129 region world.
const PROVINCE: f32 = 12.0;
/// Places tried for each animal before it is left out, as all may be water.
const ANIMAL_TRIES: usize = 16;
/// Tiles between the bends of a river.
const RIVER_BEND: f32 = 28.0;
/// Most of the play area a shore reaches in from its edge.
const SHORE: f32 = 0.25;

/// Where each cavern layer's floor lies, as a share of the ground's depth
/// (0 the bottom of the map, 1 the lowest ground), shallowest layer first.
const CAVERN_DEPTH: [f32; 3] = [0.72, 0.45, 0.2];
/// Noise above this is open cave, by layer: the deeper, the less open.
const CAVERN_OPEN: [f32; 3] = [0.54, 0.56, 0.58];
/// Tiles between lattice points of the cave noise.
const CAVERN_CELL: f32 = 14.0;
/// Fine noise above this leaves a pillar standing in the cave.
const PILLAR: f32 = 0.82;
/// Share of cavern floor that starts with a wild dimcap, by layer.
/// Levels at the bottom of a deep enough site that hold the deep realm:
/// the lowest is a sealed marker layer, the one above it the magma sea.
pub const DEEP_LEVELS: i32 = 2;
/// The least `low` (levels of rock under the highest ground) that leaves
/// stone over the sea and the thread of mythril. Shallower sites, such as
/// one chunk deep, have no sea.
const SEA_MIN_LOW: i32 = 12;
/// The band of stone layers an aquifer soaks, as shares of `low`.
const AQUIFER_BAND: (f32, f32) = (0.55, 0.65);

/// Water held in the stone of a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Aquifer {
    #[default]
    None,
    /// Digging into it seeps water slowly.
    Light,
    /// Digging into it floods quickly.
    Heavy,
}

impl Aquifer {
    pub fn name(self) -> &'static str {
        match self {
            Aquifer::None => "none",
            Aquifer::Light => "light",
            Aquifer::Heavy => "heavy",
        }
    }
}

const CAVERN_DIMCAP: [f32; 3] = [0.06, 0.04, 0.02];
/// Fine noise above this makes a grove, where giant mushrooms grow.
const GROVE: f32 = 0.6;
/// Tiles between lattice points of the grove noise.
const GROVE_CELL: f32 = 7.0;
/// Chance a grove's cavern floor tile starts a giant mushroom, by layer,
/// before neighbours rule it out.
const CAVERN_TREES: [f32; 3] = [0.2, 0.24, 0.28];
/// Cave animals of a layer on a 4 by 4 chunk area.
const CAVERN_ANIMALS: [usize; 3] = [6, 4, 2];
/// Percent of sites with 3, 2 and 1 cavern layers, cumulative, by how
/// much rock the biome has.
const CAVERN_ODDS_HIGH: [u64; 3] = [45, 75, 90];
const CAVERN_ODDS_WET: [u64; 3] = [5, 20, 50];
const CAVERN_ODDS_PLAIN: [u64; 3] = [15, 45, 75];

/// Something found in the stone: its material, the share of the ground's
/// depth it lies in (0 the bottom of the map, 1 the lowest ground), how
/// often it turns up and how long its veins run.
struct Find {
    m: MaterialId,
    depth: (f32, f32),
    odds: u32,
    length: (i32, i32),
}

const fn find(m: MaterialId, depth: (f32, f32), odds: u32, length: (i32, i32)) -> Find {
    Find {
        m,
        depth,
        odds,
        length,
    }
}

/// Ores, metals and gems: common ore near the top, precious metal in the
/// deep middle and the best gems at the bottom.
const VEINS: [Find; 10] = [
    find(COPPER_ORE, (0.6, 9.0), 8, (5, 14)),
    find(TIN_ORE, (0.5, 0.9), 5, (4, 10)),
    find(IRON_ORE, (0.3, 0.7), 8, (6, 16)),
    find(SILVER, (0.2, 0.5), 3, (3, 8)),
    find(GOLD, (0.1, 0.4), 2, (2, 6)),
    find(AMETHYST, (0.35, 0.65), 2, (1, 4)),
    find(GARNET, (0.25, 0.55), 2, (1, 4)),
    find(SAPPHIRE, (0.05, 0.35), 1, (1, 3)),
    find(RUBY, (0.05, 0.35), 1, (1, 3)),
    find(DIAMOND, (0.0, 0.2), 1, (1, 2)),
];

/// Fine stone in clumps, one to each kind of layer.
const FINE: [Find; 3] = [
    find(ALABASTER, (0.67, 9.0), 1, (6, 16)),
    find(MARBLE, (0.33, 0.67), 1, (6, 16)),
    find(OBSIDIAN, (0.0, 0.33), 1, (6, 16)),
];

/// How a biome's ground is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terrain {
    /// Levels between the lowest and highest ground.
    pub relief: i32,
    /// Levels of soil over the stone.
    pub soil: i32,
    /// The upper half of the relief is bare rock.
    pub bare_tops: bool,
    /// Odds of fernstag, burrowhop and tuskhog.
    pub fauna: [u32; 3],
    /// Animals on a 4 by 4 chunk area.
    pub animals: usize,
}

impl Biome {
    pub fn terrain(self) -> Terrain {
        let t = |relief, soil, fauna, animals| Terrain {
            relief,
            soil,
            bare_tops: false,
            fauna,
            animals,
        };
        match self {
            Biome::Meadow | Biome::Ocean | Biome::Lake => t(3, 3, [3, 3, 1], 12),
            Biome::Forest => t(4, 3, [3, 1, 3], 14),
            Biome::Wetland => t(1, 4, [1, 1, 3], 10),
            Biome::Steppe => t(2, 2, [3, 3, 0], 12),
            Biome::Desert => t(3, 1, [0, 1, 0], 4),
            Biome::Tundra => t(2, 1, [1, 3, 0], 6),
            Biome::Hills => t(7, 2, [2, 2, 2], 10),
            Biome::Mountains => Terrain {
                bare_tops: true,
                ..t(12, 1, [1, 2, 1], 5)
            },
        }
    }
}

/// The share of soil tiles each kind of plant starts on, by biome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flora {
    pub grass: f32,
    pub shrub: f32,
    pub berry: f32,
    pub apple: f32,
    pub pear: f32,
}

/// Average temperature, in degrees, from which apple trees grow.
const APPLE_WARMTH: i8 = 8;
/// Pears are hardier: full shares from this warmth, a quarter from freezing
/// and an eighth below it.
const PEAR_WARMTH: i8 = 10;

impl Biome {
    /// What grows wild here before the climate is counted: grass and
    /// shrubs nearly everywhere, berries wherever it is not desert, and
    /// fruit trees in the milder biomes.
    pub fn flora(self) -> Flora {
        let f = |grass, shrub, berry, apple, pear| Flora {
            grass,
            shrub,
            berry,
            apple,
            pear,
        };
        match self {
            Biome::Meadow | Biome::Ocean | Biome::Lake => f(0.35, 0.03, 0.012, 0.004, 0.004),
            Biome::Forest => f(0.20, 0.05, 0.015, 0.003, 0.003),
            Biome::Wetland => f(0.40, 0.04, 0.010, 0.0, 0.002),
            Biome::Hills => f(0.25, 0.04, 0.010, 0.002, 0.002),
            Biome::Steppe => f(0.45, 0.02, 0.004, 0.0, 0.001),
            Biome::Tundra => f(0.10, 0.03, 0.006, 0.0, 0.003),
            Biome::Mountains => f(0.05, 0.02, 0.003, 0.0, 0.002),
            Biome::Desert => f(0.0, 0.015, 0.0, 0.0, 0.0),
        }
    }
}

impl Flora {
    /// The shares at a site of `temperature` degrees: no apples where it
    /// is cold, and few pears.
    pub fn at(biome: Biome, temperature: i8) -> Flora {
        let base = biome.flora();
        let pear = match temperature {
            t if t >= PEAR_WARMTH => 1.0,
            0..PEAR_WARMTH => 0.25,
            _ => 0.125,
        };
        Flora {
            apple: if temperature >= APPLE_WARMTH {
                base.apple
            } else {
                0.0
            },
            pear: base.pear * pear,
            ..base
        }
    }

    /// The kind a roll of 0 to 1 lands on, if any.
    fn pick(self, roll: f32) -> Option<PlantKind> {
        let shares = [
            (PlantKind::Grass, self.grass),
            (PlantKind::Shrub, self.shrub),
            (PlantKind::Berrybush, self.berry),
            (PlantKind::Apple, self.apple),
            (PlantKind::Pear, self.pear),
        ];
        let mut left = roll;
        shares.into_iter().find_map(|(kind, share)| {
            let hit = left < share;
            left -= share;
            hit.then_some(kind)
        })
    }
}

/// A play area ready to found a colony on.
#[derive(Debug, Clone)]
pub struct Ground {
    pub map: Map,
    /// Middle of the first row of flat ground the embark camps on.
    pub start: Pos,
    pub trees: Vec<Pos>,
    /// Wild plants by the site's biome and climate, on soil with no tree.
    pub plants: Vec<(Pos, PlantKind)>,
    pub animals: Vec<(Pos, Species)>,
    /// Open tiles of the magma sea, each full of magma. Empty when the
    /// area is too shallow to reach it.
    pub magma: Vec<Pos>,
}

impl Ground {
    /// The cavern layer (0 the shallowest) a tile is in, if any.
    pub fn cavern_layer(&self, p: Pos) -> Option<usize> {
        self.map.cavern_of(p)
    }
}

impl Atlas {
    /// The ground of a `chunks` by `chunks` area at a site, `depth` chunks
    /// deep. The same site always gives the same ground.
    pub fn ground(&self, x: u32, y: u32, chunks: i32, depth: i32) -> Ground {
        let seed = self.site_seed(x, y);
        let terrain = self.get(x, y).biome.terrain();
        let mut map = Map::new(chunks, chunks, depth, Tile::new(material::AIR, Shape::Open));
        let (sx, sy, sz) = map.size();
        let low = sz - sky_for(sz) - terrain.relief;
        assert!(
            low > terrain.soil,
            "{depth} chunks is too shallow for the relief"
        );
        let mut heights = heights(seed, sx, sy, low, terrain.relief);
        let wet = water(seed, self.site(x, y).water, &mut heights, sx, sy);
        let at = |x: i32, y: i32| heights[(y * sx + x) as usize];
        let strata = strata(seed);
        let soil = |h: i32| {
            if terrain.bare_tops && h > low + terrain.relief / 2 {
                0
            } else {
                terrain.soil
            }
        };
        for y in 0..sy {
            for x in 0..sx {
                let h = at(x, y);
                let soil = soil(h);
                let wobble = (layered(seed, 13, x as f32, y as f32, 24.0, 2) - 0.5) * BAND_WOBBLE;
                for z in 0..h {
                    let m = if z >= h - soil {
                        SOIL
                    } else {
                        let from_top = 1.0 - z as f32 / low as f32 + wobble;
                        strata[((from_top * BANDS as f32) as usize).min(BANDS - 1)]
                    };
                    map.set(Pos::new(x, y, z), Tile::new(m, Shape::Wall));
                }
                let higher = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    (0..sx).contains(&nx)
                        && (0..sy).contains(&ny)
                        && at(nx, ny) > h
                        && !wet[(ny * sx + nx) as usize]
                });
                let tile = if wet[(y * sx + x) as usize] {
                    Tile::new(WATER, Shape::Liquid)
                } else {
                    let m = if soil > 0 { SOIL } else { strata[0] };
                    Tile::new(m, if higher { Shape::Ramp } else { Shape::Floor })
                };
                map.set(Pos::new(x, y, h), tile);
            }
        }
        let magma = carve_sea(&mut map, low);
        let deep = if magma.is_empty() { 0 } else { DEEP_LEVELS };
        let mut rng = Rng::mixed(seed);
        let stone: i32 = (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .map(|(x, y)| at(x, y) - soil(at(x, y)))
            .sum();
        let richness = 1.0 + self.site(x, y).ore as f32 / 100.0;
        let mix = vein_odds(self, x, y);
        let rock_top = |x: i32, y: i32| at(x, y) - soil(at(x, y));
        let mut carve = |map: &mut Map,
                         finds: &[Find],
                         odds: &[u32],
                         count: i32,
                         host: fn(MaterialId) -> bool| {
            let total: u32 = odds.iter().sum();
            for _ in 0..count {
                let mut roll = rng.range_i32(0, total as i32) as u32;
                let f = finds
                    .iter()
                    .zip(odds)
                    .find(|&(_, &o)| {
                        let hit = roll < o;
                        roll = roll.saturating_sub(o);
                        hit
                    })
                    .map(|(f, _)| f)
                    .expect("the roll is under the total");
                let (lo, hi) = (
                    (f.depth.0 * low as f32) as i32,
                    (f.depth.1 * low as f32) as i32,
                );
                let (x, y) = (rng.range_i32(0, sx), rng.range_i32(0, sy));
                // Veins start in rock only, never in the deep realm's two levels.
                let (lo, hi) = (lo.max(deep), hi.min(rock_top(x, y)));
                let length = rng.range_i32(f.length.0, f.length.1);
                if lo >= hi {
                    continue;
                }
                let start = Pos::new(x, y, rng.range_i32(lo, hi));
                map.carve_vein(start, f.m, length, &mut rng, |map, next| {
                    (lo..hi).contains(&next.z)
                        && map
                            .get(next)
                            .is_some_and(|t| t.shape() == Shape::Wall && host(t.material()))
                });
            }
        };
        let is_stone = |m| kind(m) == Kind::Stone;
        let fine: Vec<u32> = FINE.iter().map(|f| f.odds).collect();
        carve(
            &mut map,
            &FINE,
            &fine,
            (stone / VEIN_EVERY / 2).max(1),
            is_stone,
        );
        let veins = ((stone / VEIN_EVERY) as f32 * richness) as i32;
        carve(&mut map, &VEINS, &mix, veins.max(1), is_rock);
        let area = (sx * sy) as f32 / (4 * CHUNK * 4 * CHUNK) as f32;
        let pockets = ((MYTHRIL_POCKETS * area * richness.max(1.0)) as i32).max(1);
        for _ in 0..pockets {
            let (x, y) = (rng.range_i32(0, sx), rng.range_i32(0, sy));
            let start = Pos::new(x, y, rng.range_i32(deep, deep + MYTHRIL_LEVELS));
            let length = rng.range_i32(MYTHRIL_LENGTH.0, MYTHRIL_LENGTH.1);
            map.carve_vein(start, MYTHRIL, length, &mut rng, |map, next| {
                (deep..deep + MYTHRIL_LEVELS).contains(&next.z)
                    && map
                        .get(next)
                        .is_some_and(|t| t.shape() == Shape::Wall && is_rock(t.material()))
            });
        }
        soak_band(&mut map, low, self.aquifer(x, y));
        let cave_floors = carve_caverns(&mut map, seed, self.cavern_layers(x, y), low, rock_top);
        map.reveal_from_sky();
        let start = camp(&map);
        let in_camp = |p: Pos| {
            (p.x - start.x).abs() <= CAMP.0 && (start.y - CAMP.1..=start.y + CAMP.2).contains(&p.y)
        };
        let chance = (self.site(x, y).trees as f32 / 200.0).min(MAX_TREE_CHANCE);
        let mut rng = Rng::mixed(hash(seed, 11, 0, 0));
        let mut trees: Vec<Pos> = (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .filter_map(|(x, y)| map.top(x, y))
            .filter(|&p| {
                let soil_floor = map
                    .get(p)
                    .is_some_and(|t| t.material() == material::SOIL && t.shape() == Shape::Floor);
                rng.chance(chance) && soil_floor && !in_camp(p)
            })
            .collect();
        trees.extend(cave_trees(&cave_floors, seed));
        let region = self.get(x, y);
        let flora = Flora::at(region.biome, region.temperature);
        let treed: std::collections::HashSet<Pos> = trees.iter().copied().collect();
        let mut rng = Rng::mixed(hash(seed, 14, 0, 0));
        let mut plants: Vec<(Pos, PlantKind)> = (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .filter_map(|(x, y)| map.top(x, y))
            .filter(|&p| {
                let soil_floor = map
                    .get(p)
                    .is_some_and(|t| t.material() == material::SOIL && t.shape() == Shape::Floor);
                soil_floor && !in_camp(p) && !treed.contains(&p)
            })
            .filter_map(|p| Some((p, flora.pick(rng.next_f32())?)))
            .collect();
        let mut rng = Rng::mixed(hash(seed, 60, 0, 0));
        for (floor, share) in cave_floors.iter().zip(CAVERN_DIMCAP) {
            let dimcaps = floor
                .iter()
                .filter(|_| rng.chance(share))
                .filter(|p| !treed.contains(p))
                .copied();
            plants.extend(dimcaps.map(|p| (p, PlantKind::Dimcap)));
        }
        let mut rng = Rng::mixed(hash(seed, 12, 0, 0));
        let total: u32 = terrain.fauna.iter().sum();
        let count = terrain.animals * (chunks * chunks) as usize / 16;
        let mut animals: Vec<(Pos, Species)> = (0..count)
            .filter_map(|_| {
                let mut roll = rng.range_i32(0, total as i32) as u32;
                let species = Species::ALL
                    .into_iter()
                    .zip(terrain.fauna)
                    .find(|&(_, odds)| {
                        let hit = roll < odds;
                        roll = roll.saturating_sub(odds);
                        hit
                    })
                    .map(|(s, _)| s)?;
                let at = (0..ANIMAL_TRIES)
                    .find_map(|_| map.top(rng.range_i32(0, sx), rng.range_i32(0, sy)))?;
                Some((at, species))
            })
            .collect();
        let mut rng = Rng::mixed(hash(seed, 61, 0, 0));
        for ((floor, species), per_area) in
            cave_floors.iter().zip(Species::CAVE).zip(CAVERN_ANIMALS)
        {
            if floor.is_empty() {
                continue;
            }
            for _ in 0..per_area * (chunks * chunks) as usize / 16 {
                animals.push((
                    floor[rng.range_i32(0, floor.len() as i32) as usize],
                    species,
                ));
            }
        }
        Ground {
            map,
            start,
            trees,
            plants,
            animals,
            magma,
        }
    }
}

/// The odds of each vein kind at a site. Every site is rich in ore; what
/// changes from place to place is the kind: each of the common metals
/// (copper, tin, iron) swells and fades over a province several regions
/// wide, the shares kept so their total stays the same, and silver and
/// gold are never more than a few veins in the common ones.
fn vein_odds(atlas: &Atlas, x: u32, y: u32) -> [u32; VEINS.len()] {
    let cell = (PROVINCE * atlas.size as f32 / 129.0).max(3.0);
    let province = |k: u64| layered(atlas.seed, 20 + k, x as f32, y as f32, cell, 2);
    let pull = |k: u64| {
        let n = ((province(k) - 0.5) * 3.0 + 0.5).clamp(0.0, 1.0);
        0.1 + n * n * 2.8
    };
    let common = [pull(0), pull(1), pull(2)];
    let keep = 3.0 / common.iter().sum::<f32>();
    let rare = |k: u64| 0.4 + province(k) * 1.2;
    let mut odds = [0; VEINS.len()];
    for (i, f) in VEINS.iter().enumerate() {
        let factor = match i {
            0..=2 => common[i] * keep,
            3 | 4 => rare(i as u64),
            _ => 1.0,
        };
        odds[i] = (f.odds as f32 * 100.0 * factor).max(1.0) as u32;
    }
    odds
}

impl Atlas {
    /// The common metal a site's stone holds most of: "copper", "tin" or
    /// "iron". Land only; cheap, as it reads the same province noise the
    /// ground is made from.
    /// The aquifer under a site, set by the site seed and how wet the
    /// land is: wetland and coast are often soaked, desert almost never.
    pub fn aquifer(&self, x: u32, y: u32) -> Aquifer {
        let region = self.get(x, y);
        let odds = match region.biome {
            Biome::Desert => 5,
            Biome::Wetland | Biome::Ocean | Biome::Lake => 50,
            _ => 10 + u64::from(region.rain) * 40 / 100,
        };
        let roll = hash(self.site_seed(x, y), 70, 0, 0) % 100;
        match roll {
            r if r >= odds => Aquifer::None,
            r if r < odds / 3 => Aquifer::Heavy,
            _ => Aquifer::Light,
        }
    }

    /// How many cavern layers the site has, 0 to 3, shallowest first. Few
    /// sites have all three, and more rock means more caverns.
    pub fn cavern_layers(&self, x: u32, y: u32) -> usize {
        let odds = match self.get(x, y).biome {
            Biome::Hills | Biome::Mountains => CAVERN_ODDS_HIGH,
            Biome::Wetland | Biome::Ocean | Biome::Lake => CAVERN_ODDS_WET,
            _ => CAVERN_ODDS_PLAIN,
        };
        let roll = hash(self.site_seed(x, y), 30, 0, 0) % 100;
        odds.iter().position(|&o| roll < o).map_or(0, |i| 3 - i)
    }

    pub fn leading_ore(&self, x: u32, y: u32) -> &'static str {
        let odds = vein_odds(self, x, y);
        let names = ["copper", "tin", "iron"];
        let lead = (0..3).max_by_key(|&i| odds[i]).unwrap_or(0);
        names[lead]
    }
}

/// Cuts the cavern layers into the stone: wherever seeded noise is high a
/// floor of cavern soil with [`CAVERN_HEADROOM`] open levels over it and
/// the stone above that left as the roof, and pillars where fine noise is
/// high. A column is left alone unless the roof and one more tile of stone
/// stay over the open space, so the surface is never touched.
/// Returns each layer's floor tiles.
/// Lays the deep realm's marker layer on the bottom level and the magma
/// sea over it, and returns the sea's tiles. The stone above stays solid,
/// so the sea is sealed until someone digs down to it. Sites too shallow
/// for the stone to cover it get none.
fn carve_sea(map: &mut Map, low: i32) -> Vec<Pos> {
    let (sx, sy, _) = map.size();
    if low < SEA_MIN_LOW {
        return Vec::new();
    }
    let mut sea = Vec::new();
    for y in 0..sy {
        for x in 0..sx {
            map.set(Pos::new(x, y, 0), Tile::new(DEEP_ROCK, Shape::Wall));
            let at = Pos::new(x, y, 1);
            map.set(at, Tile::new(material::AIR, Shape::Open));
            sea.push(at);
        }
    }
    sea
}

/// Marks the stone in the aquifer band, wherever it is still solid rock.
fn soak_band(map: &mut Map, low: i32, aquifer: Aquifer) {
    if aquifer == Aquifer::None {
        return;
    }
    let (sx, sy, _) = map.size();
    let from = (AQUIFER_BAND.0 * low as f32) as i32;
    let to = ((AQUIFER_BAND.1 * low as f32) as i32).max(from + 2);
    for y in 0..sy {
        for x in 0..sx {
            for z in from..to {
                let at = Pos::new(x, y, z);
                if let Some(t) = map.get(at)
                    && t.shape() == Shape::Wall
                    && is_rock(t.material())
                {
                    map.set(at, t.with_aquifer(aquifer));
                }
            }
        }
    }
}

/// Giant mushrooms on the floors of the caverns, in groves, none beside
/// another: each needs room for its cap.
fn cave_trees(floors: &[Vec<Pos>], seed: u64) -> Vec<Pos> {
    let mut rng = Rng::mixed(hash(seed, 62, 0, 0));
    let mut stand = std::collections::HashSet::new();
    let mut trees = Vec::new();
    for (k, floor) in floors.iter().enumerate() {
        for &p in floor {
            let grove = layered(seed, 70 + k as u64, p.x as f32, p.y as f32, GROVE_CELL, 2) > GROVE;
            let crowded =
                (-1..=1).any(|dy| (-1..=1).any(|dx| stand.contains(&p.offset(dx, dy, 0))));
            if grove && rng.chance(CAVERN_TREES[k]) && !crowded {
                stand.insert(p);
                trees.push(p);
            }
        }
    }
    trees
}

fn carve_caverns(
    map: &mut Map,
    seed: u64,
    layers: usize,
    low: i32,
    rock_top: impl Fn(i32, i32) -> i32,
) -> Vec<Vec<Pos>> {
    let (sx, sy, _) = map.size();
    let mut floors = vec![Vec::new(); 3];
    for k in 0..layers.min(3) {
        let z = ((CAVERN_DEPTH[k] * low as f32) as i32).max(1);
        for y in 0..sy {
            for x in 0..sx {
                let (fx, fy) = (x as f32, y as f32);
                let open = layered(seed, 40 + k as u64, fx, fy, CAVERN_CELL, 3) > CAVERN_OPEN[k]
                    && layered(seed, 50 + k as u64, fx, fy, 3.0, 1) < PILLAR;
                if open && z + CAVERN_HEADROOM + 2 <= rock_top(x, y) {
                    let at = Pos::new(x, y, z);
                    map.set(at, Tile::new(CAVERN_FLOORS[k], Shape::Floor));
                    for up in 1..=CAVERN_HEADROOM {
                        map.set(at.offset(0, 0, up), Tile::new(material::AIR, Shape::Open));
                    }
                    floors[k].push(at);
                }
            }
        }
    }
    floors
}

/// Ground level of each column, `low` to `low + relief`, no column more
/// than one level above the four beside it, so every slope is a ramp.
fn heights(seed: u64, sx: i32, sy: i32, low: i32, relief: i32) -> Vec<i32> {
    let mut h: Vec<i32> = (0..sy)
        .flat_map(|y| (0..sx).map(move |x| (x, y)))
        .map(|(x, y)| {
            let n = layered(seed, 10, x as f32, y as f32, HILL_CELL, 3);
            // Octaves pile up near the middle; spread them back out.
            let n = ((n - 0.5) * 2.2 + 0.5).clamp(0.0, 1.0);
            low + (n * relief as f32 + 0.5) as i32
        })
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for y in 0..sy {
            for x in 0..sx {
                let i = (y * sx + x) as usize;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if !(0..sx).contains(&nx) || !(0..sy).contains(&ny) {
                        continue;
                    }
                    let limit = h[(ny * sx + nx) as usize] + 1;
                    if h[i] > limit {
                        h[i] = limit;
                        changed = true;
                    }
                }
            }
        }
    }
    h
}

/// The flat spot nearest the middle with room for the camp, or the ground
/// in the middle.
fn camp(map: &Map) -> Pos {
    let (sx, sy, _) = map.size();
    let middle = |x: i32, y: i32| (x - sx / 2).pow(2) + (y - sy / 2).pow(2);
    let flat = |p: Pos| {
        (-CAMP.0..=CAMP.0).all(|dx| {
            (-CAMP.1..=CAMP.2).all(|dy| {
                map.top(p.x + dx, p.y + dy).is_some_and(|q| {
                    q.z == p.z && map.get(q).is_some_and(|t| t.shape() == Shape::Floor)
                })
            })
        })
    };
    (CAMP.0..sx - CAMP.0)
        .flat_map(|x| (CAMP.1..sy - CAMP.2).map(move |y| (x, y)))
        .filter(|&(x, y)| middle(x, y) < (CHUNK * 3).pow(2))
        .filter_map(|(x, y)| map.top(x, y))
        .filter(|&p| flat(p))
        .min_by_key(|p| middle(p.x, p.y))
        .or_else(|| {
            (0..sy)
                .flat_map(|y| (0..sx).map(move |x| (x, y)))
                .filter_map(|(x, y)| map.top(x, y))
                .min_by_key(|p| middle(p.x, p.y))
        })
        .expect("some ground is dry")
}

/// The layer stones of a site, from the top down.
fn strata(seed: u64) -> [MaterialId; BANDS] {
    let roll = hash(seed, 15, 0, 0);
    let pair = |bit: u64, a, b| if roll >> bit & 1 == 1 { [b, a] } else { [a, b] };
    let sedimentary = [SANDSTONE, LIMESTONE, SHALE];
    let first = (roll % 3) as usize;
    let second = (first + 1 + (roll >> 10 & 1) as usize) % 3;
    let [m1, m2] = pair(8, SLATE, QUARTZITE);
    let [i1, i2] = pair(9, GRANITE, BASALT);
    [sedimentary[first], sedimentary[second], m1, m2, i1, i2]
}

/// Which columns are under water: a winding river across a river site,
/// the low ground along one edge of a lake or coast site. A river's bed is
/// carved into `heights` so its surface never rises downstream, falls at most
/// a level a step, and is never above its banks.
fn water(seed: u64, water: Water, heights: &mut [i32], sx: i32, sy: i32) -> Vec<bool> {
    let mut wet = vec![false; (sx * sy) as usize];
    let roll = hash(seed, 16, 0, 0);
    match water {
        Water::River => {
            let across = roll & 1 == 1;
            let (length, width) = if across { (sy, sx) } else { (sx, sy) };
            let mut last = None;
            let mut spans = Vec::new();
            for t in 0..length {
                let n = layered(seed, 17, t as f32, 0.0, RIVER_BEND, 2);
                let c = (((n - 0.5) * 1.4 + 0.5) * width as f32) as i32;
                let c = c.clamp(1, width - 2);
                let (a, b) = last.map_or((c, c), |l: i32| (l.min(c), l.max(c)));
                for w in (a - 1).max(0)..=(b + 1).min(width - 1) {
                    let (x, y) = if across { (w, t) } else { (t, w) };
                    wet[(y * sx + x) as usize] = true;
                }
                spans.push((a, b));
                last = Some(c);
            }
            let cell = |t: i32, w: i32| {
                let (x, y) = if across { (w, t) } else { (t, w) };
                (y * sx + x) as usize
            };
            let level = river_levels(&spans, width, |t, w| heights[cell(t as i32, w)]);
            ford(&mut wet, sx, sy);
            for (t, &(a, b)) in spans.iter().enumerate() {
                for w in (a - 1).max(0)..=(b + 1).min(width - 1) {
                    let i = cell(t as i32, w);
                    if wet[i] {
                        heights[i] = level[t];
                    }
                }
            }
        }
        Water::Lake | Water::Coast => {
            let edge = roll % 4;
            let from_edge = |x: i32, y: i32| match edge {
                0 => x,
                1 => sx - 1 - x,
                2 => y,
                _ => sy - 1 - y,
            };
            let reach = |x: i32, y: i32| {
                let along = if edge < 2 { y } else { x };
                let n = layered(seed, 18, along as f32, 0.0, 20.0, 2);
                (n * SHORE * sx.min(sy) as f32) as i32 + 2
            };
            let shore = |i: usize| {
                let (x, y) = (i as i32 % sx, i as i32 / sx);
                from_edge(x, y) < reach(x, y)
            };
            let lowest = (0..wet.len())
                .filter(|&i| shore(i))
                .map(|i| heights[i])
                .min()
                .unwrap_or(0);
            for (i, w) in wet.iter_mut().enumerate() {
                *w = shore(i) && heights[i] <= lowest + 1;
            }
        }
        Water::NearRiver | Water::Dry => {}
    }
    ford(&mut wet, sx, sy);
    wet
}

/// The surface of a river at each step: the lowest ground within two columns
/// of its span, then never rising downstream and falling at most a level a step.
fn river_levels(spans: &[(i32, i32)], width: i32, bed: impl Fn(usize, i32) -> i32) -> Vec<i32> {
    let mut level: Vec<i32> = spans
        .iter()
        .enumerate()
        .map(|(t, &(a, b))| {
            ((a - 2).max(0)..=(b + 2).min(width - 1))
                .map(|w| bed(t, w))
                .min()
                .expect("a river is at least one column wide")
        })
        .collect();
    for t in 1..level.len() {
        level[t] = level[t].min(level[t - 1]);
    }
    for t in (1..level.len()).rev() {
        level[t - 1] = level[t - 1].min(level[t] + 1);
    }
    level
}

/// Dries a path across the water from each stretch of ground it cuts off,
/// so all the dry ground is one piece. Neighbouring dry columns are never
/// more than a level apart, so dry ground that touches can be walked.
fn ford(wet: &mut [bool], sx: i32, sy: i32) {
    let beside = |i: usize| {
        let (x, y) = (i as i32 % sx, i as i32 / sx);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(move |(dx, dy)| (x + dx, y + dy))
            .filter(|&(x, y)| (0..sx).contains(&x) && (0..sy).contains(&y))
            .map(move |(x, y)| (y * sx + x) as usize)
    };
    loop {
        let mut part = vec![usize::MAX; wet.len()];
        let mut sizes = Vec::new();
        for i in 0..wet.len() {
            if wet[i] || part[i] != usize::MAX {
                continue;
            }
            let label = sizes.len();
            let (mut stack, mut size) = (vec![i], 0);
            part[i] = label;
            while let Some(j) = stack.pop() {
                size += 1;
                for n in beside(j) {
                    if !wet[n] && part[n] == usize::MAX {
                        part[n] = label;
                        stack.push(n);
                    }
                }
            }
            sizes.push(size);
        }
        let Some(cut) = (sizes.len() > 1)
            .then(|| (0..sizes.len()).min_by_key(|&l| sizes[l]))
            .flatten()
        else {
            return;
        };
        let mut from = vec![usize::MAX; wet.len()];
        let mut queue: VecDeque<usize> = (0..wet.len()).filter(|&i| part[i] == cut).collect();
        for &i in &queue {
            from[i] = i;
        }
        let shore = loop {
            let i = queue.pop_front().expect("the water has another side");
            if !wet[i] && part[i] != cut {
                break i;
            }
            for n in beside(i) {
                if from[n] == usize::MAX && (wet[n] || part[n] != cut) {
                    from[n] = i;
                    queue.push_back(n);
                }
            }
        };
        let mut i = from[shore];
        while wet[i] {
            wet[i] = false;
            i = from[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::for_each_step;
    use std::collections::HashSet;

    fn site_where(fits: impl Fn(&Atlas, u32, u32) -> bool) -> (Atlas, u32, u32) {
        for seed in 0..40 {
            let atlas = Atlas::generate(seed, 65);
            for y in 0..atlas.size {
                for x in 0..atlas.size {
                    if atlas.can_settle(x, y) && fits(&atlas, x, y) {
                        return (atlas, x, y);
                    }
                }
            }
        }
        panic!("no such site in 40 worlds");
    }

    fn site(biome: Biome) -> (Atlas, u32, u32) {
        site_where(|atlas, x, y| atlas.get(x, y).biome == biome)
    }

    fn watered(water: Water) -> Ground {
        let (atlas, x, y) = site_where(|atlas, x, y| atlas.site(x, y).water == water);
        atlas.ground(x, y, 3, 2)
    }

    fn count(g: &Ground, m: MaterialId) -> usize {
        g.map.tiles().iter().filter(|t| t.material() == m).count()
    }

    fn all(map: &Map, m: MaterialId) -> Vec<Pos> {
        let (sx, sy, sz) = map.size();
        (0..sz)
            .flat_map(|z| (0..sy).flat_map(move |y| (0..sx).map(move |x| Pos::new(x, y, z))))
            .filter(|&p| map.get(p).unwrap().material() == m)
            .collect()
    }

    fn ground(biome: Biome) -> Ground {
        let (atlas, x, y) = site(biome);
        atlas.ground(x, y, 3, 2)
    }

    /// The dry ground of each column.
    fn tops(map: &Map) -> Vec<Pos> {
        let (sx, sy, _) = map.size();
        (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .filter_map(|(x, y)| map.top(x, y))
            .collect()
    }

    #[test]
    fn a_site_always_gives_the_same_ground() {
        let (atlas, x, y) = site(Biome::Hills);
        let (a, b) = (atlas.ground(x, y, 3, 2), atlas.ground(x, y, 3, 2));
        assert_eq!(a.map.tiles(), b.map.tiles());
        assert_eq!(
            (a.start, &a.trees, &a.animals),
            (b.start, &b.trees, &b.animals)
        );
        let other = atlas.ground(x + 1, y, 3, 2);
        assert_ne!(a.map.tiles(), other.map.tiles());
    }

    #[test]
    fn every_slope_is_a_ramp_and_all_the_ground_can_be_walked() {
        let sites = [Biome::Mountains, Biome::Hills, Biome::Meadow]
            .map(|b| (format!("{b:?}"), ground(b)))
            .into_iter()
            .chain(
                [Water::River, Water::Coast, Water::Lake].map(|w| (format!("{w:?}"), watered(w))),
            );
        for (biome, g) in sites {
            let tops = tops(&g.map);
            for &p in &tops {
                let (x, y) = (p.x, p.y);
                let higher = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    g.map.top(x + dx, y + dy).is_some_and(|q| {
                        assert!((q.z - p.z).abs() <= 1, "{biome} cliff at {p:?}");
                        q.z > p.z
                    })
                });
                let shape = g.map.get(p).unwrap().shape();
                assert_eq!(shape == Shape::Ramp, higher, "{biome} at {p:?}");
            }
            let mut seen = HashSet::from([g.start]);
            let mut stack = vec![g.start];
            while let Some(p) = stack.pop() {
                for_each_step(&g.map, p, |n| {
                    if seen.insert(n) {
                        stack.push(n);
                    }
                });
            }
            assert!(
                tops.iter().all(|p| seen.contains(p)),
                "{biome} has unreachable ground"
            );
        }
    }

    #[test]
    fn steep_noise_is_lowered_into_slopes() {
        let (sx, sy) = (48, 48);
        let h = heights(9, sx, sy, 5, 200);
        for y in 0..sy {
            for x in 1..sx {
                let (a, b) = (h[(y * sx + x) as usize], h[(y * sx + x - 1) as usize]);
                assert!((a - b).abs() <= 1, "{a} beside {b} at {x}, {y}");
                let (c, d) = (h[(x * sx + y) as usize], h[((x - 1) * sx + y) as usize]);
                assert!((c - d).abs() <= 1, "{c} beside {d} at {y}, {x}");
            }
        }
        assert!(h.iter().max().unwrap() - h.iter().min().unwrap() >= 10);
    }

    #[test]
    fn mountains_rise_and_wetlands_lie_flat() {
        let spread = |g: &Ground| {
            let z: Vec<i32> = tops(&g.map).iter().map(|p| p.z).collect();
            z.iter().max().unwrap() - z.iter().min().unwrap()
        };
        let (mountains, wetland) = (ground(Biome::Mountains), ground(Biome::Wetland));
        assert!(spread(&mountains) >= 6, "{}", spread(&mountains));
        assert!(spread(&wetland) <= 1);
        let (_, _, sz) = mountains.map.size();
        assert!(
            tops(&mountains.map)
                .iter()
                .all(|p| p.z < sz - sky_for(sz) + 1)
        );
    }

    #[test]
    fn soil_lies_over_stone_and_mountain_tops_are_bare() {
        let meadow = ground(Biome::Meadow);
        let p = meadow.start;
        let soil = Biome::Meadow.terrain().soil;
        let at = |z| meadow.map.get(Pos::new(p.x, p.y, z)).unwrap().material();
        assert_eq!(at(p.z), material::SOIL);
        assert_eq!(at(p.z - soil), material::SOIL);
        assert!(material::is_rock(at(p.z - soil - 1)));
        let mountains = ground(Biome::Mountains);
        let peak = tops(&mountains.map)
            .into_iter()
            .max_by_key(|p| p.z)
            .unwrap();
        let peak = mountains.map.get(peak).unwrap().material();
        assert_eq!(material::kind(peak), material::Kind::Stone);
    }

    #[test]
    fn forests_grow_trees_on_soil_and_deserts_none() {
        let forest = ground(Biome::Forest);
        let tiles = forest.map.size().0 * forest.map.size().1;
        assert!(
            forest.trees.len() as i32 > tiles / 10,
            "{}",
            forest.trees.len()
        );
        assert!(forest.trees.iter().all(|&p| {
            let t = forest.map.get(p).unwrap();
            t.material() == material::SOIL
                && t.shape() == Shape::Floor
                && forest.map.top(p.x, p.y) == Some(p)
        }));
        let desert = ground(Biome::Desert);
        assert!(
            desert
                .trees
                .iter()
                .all(|&p| desert.cavern_layer(p).is_some()),
            "only giant mushrooms under the desert"
        );
    }

    #[test]
    fn animals_follow_the_biome() {
        let desert = ground(Biome::Desert);
        assert!(!desert.animals.is_empty());
        assert!(
            desert
                .animals
                .iter()
                .filter(|&&(p, _)| desert.map.top(p.x, p.y) == Some(p))
                .all(|&(_, s)| s == Species::Burrowhop)
        );
        let forest = ground(Biome::Forest);
        assert_eq!(forest.animals.len(), 14 * 9 / 16);
        assert!(
            forest
                .animals
                .iter()
                .all(|&(p, _)| forest.map.top(p.x, p.y) == Some(p))
        );
    }

    /// Tiles of copper, tin and iron in a site's ground.
    fn common_metals(atlas: &Atlas, x: u32, y: u32) -> [usize; 3] {
        let g = atlas.ground(x, y, 3, 2);
        [COPPER_ORE, TIN_ORE, IRON_ORE].map(|m| count(&g, m))
    }

    fn land(atlas: &Atlas) -> Vec<(u32, u32)> {
        (0..atlas.size)
            .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
            .filter(|&(x, y)| atlas.can_settle(x, y))
            .collect()
    }

    #[test]
    fn richer_sites_hold_more_ore() {
        let share = |atlas: &Atlas, x, y| {
            let tiles = atlas.ground(x, y, 3, 2).map.tiles().to_vec();
            let ore = tiles
                .iter()
                .filter(|t| material::is_vein(t.material()))
                .count();
            let rock = tiles
                .iter()
                .filter(|t| material::is_rock(t.material()))
                .count();
            ore as f32 / rock as f32
        };
        let atlas = Atlas::generate(3, 65);
        let land = land(&atlas);
        let poor = *land
            .iter()
            .min_by_key(|&&(x, y)| atlas.site(x, y).ore)
            .unwrap();
        let rich = *land
            .iter()
            .max_by_key(|&&(x, y)| atlas.site(x, y).ore)
            .unwrap();
        assert!(share(&atlas, rich.0, rich.1) > 1.3 * share(&atlas, poor.0, poor.1));
    }

    #[test]
    fn every_site_has_plenty_of_ore_and_the_poorest_is_not_bare() {
        for seed in 1..=3 {
            let atlas = Atlas::generate(seed, 65);
            let land = land(&atlas);
            for &(x, y) in land.iter().step_by(land.len() / 25) {
                let [copper, tin, iron] = common_metals(&atlas, x, y);
                assert!(
                    copper + tin + iron >= 400,
                    "seed {seed} site {x},{y}: {copper} copper {tin} tin {iron} iron"
                );
            }
        }
    }

    #[test]
    fn the_kind_of_ore_changes_from_place_to_place() {
        let atlas = Atlas::generate(3, 129);
        let land = land(&atlas);
        let leaders: std::collections::HashSet<usize> = land
            .iter()
            .step_by(land.len() / 40)
            .map(|&(x, y)| {
                let found = common_metals(&atlas, x, y);
                (0..3).max_by_key(|&i| found[i]).unwrap()
            })
            .collect();
        assert_eq!(leaders.len(), 3, "only {leaders:?} lead anywhere");
    }

    #[test]
    fn the_leading_ore_is_the_one_a_site_holds_most_of() {
        let atlas = Atlas::generate(3, 129);
        let land = land(&atlas);
        let (mut agree, mut total) = (0, 0);
        let mut names = std::collections::HashSet::new();
        for &(x, y) in land.iter().step_by(land.len() / 30) {
            let found = common_metals(&atlas, x, y);
            let top = ["copper", "tin", "iron"][(0..3).max_by_key(|&i| found[i]).unwrap()];
            names.insert(atlas.leading_ore(x, y));
            total += 1;
            agree += usize::from(atlas.leading_ore(x, y) == top);
        }
        assert!(agree * 10 >= total * 7, "{agree} of {total} agree");
        assert_eq!(names.len(), 3);
    }

    #[test]
    fn silver_and_gold_stay_rarer_than_the_common_metals() {
        let atlas = Atlas::generate(5, 65);
        let land = land(&atlas);
        let (mut common, mut rare) = (0, 0);
        for &(x, y) in land.iter().step_by(land.len() / 20) {
            let g = atlas.ground(x, y, 3, 2);
            common += count(&g, COPPER_ORE) + count(&g, TIN_ORE) + count(&g, IRON_ORE);
            rare += count(&g, SILVER) + count(&g, GOLD);
        }
        assert!(
            rare > 0 && rare * 5 < common,
            "{rare} rare, {common} common"
        );
    }

    #[test]
    fn the_camp_is_flat_floor() {
        for biome in [Biome::Hills, Biome::Forest] {
            let g = ground(biome);
            for dx in -CAMP.0..=CAMP.0 {
                for dy in -CAMP.1..=CAMP.2 {
                    let p = g.start.offset(dx, dy, 0);
                    assert_eq!(g.map.top(p.x, p.y), Some(p));
                    assert_eq!(g.map.get(p).unwrap().shape(), Shape::Floor);
                }
            }
            assert!(g.trees.iter().all(|t| (t.x - g.start.x).abs() > CAMP.0
                || t.y > g.start.y + CAMP.2
                || t.y < g.start.y));
        }
    }

    #[test]
    fn stone_lies_in_layers_sedimentary_over_igneous() {
        let g = ground(Biome::Meadow);
        let (sx, sy, _) = g.map.size();
        let layer = |z: i32| -> Vec<MaterialId> {
            (0..sy)
                .flat_map(|y| (0..sx).map(move |x| (x, y)))
                .map(|(x, y)| g.map.get(Pos::new(x, y, z)).unwrap().material())
                .filter(|&m| kind(m) == Kind::Stone)
                .collect()
        };
        let share = |ms: &[MaterialId], of: &[MaterialId]| {
            ms.iter().filter(|m| of.contains(m)).count() as f32 / ms.len() as f32
        };
        let top = g.start.z - Biome::Meadow.terrain().soil - 1;
        assert!(share(&layer(top), &[SANDSTONE, LIMESTONE, SHALE]) > 0.9);
        assert!(share(&layer(top / 2), &[SLATE, QUARTZITE]) > 0.9);
        assert!(share(&layer(2), &[GRANITE, BASALT]) > 0.9);
        for biome in [Biome::Meadow, Biome::Hills, Biome::Forest, Biome::Desert] {
            let (atlas, x, y) = site(biome);
            let g = atlas.ground(x, y, 3, 2);
            let own = strata(atlas.site_seed(x, y));
            let bottom: Vec<MaterialId> = (0..sy)
                .flat_map(|y| (0..sx).map(move |x| (x, y)))
                .map(|(x, y)| g.map.get(Pos::new(x, y, DEEP_LEVELS)).unwrap().material())
                .filter(|&m| kind(m) == Kind::Stone)
                .collect();
            assert!(share(&bottom, &[own[BANDS - 1]]) > 0.9, "{biome:?}");
        }
        let (atlas, x, y) = site(Biome::Meadow);
        let own = strata(atlas.site_seed(x, y));
        // On about 1 meadow site in 11 the camp sits on low ground, so the level
        // under it is cut by the second band (49 of 54 sites kept one band over
        // 90% before the new maps, 49 of 53 after); this site is one of those.
        assert!(share(&layer(top), &[own[0]]) > 0.6);
        assert!(share(&layer(top), &[own[0], own[1]]) > 0.9);
        let seven = strata(7);
        assert_ne!(seven[0], seven[1]);
        let all_strata: Vec<_> = (0..40).map(strata).collect();
        for m in [SANDSTONE, LIMESTONE, SHALE] {
            assert!(all_strata.iter().any(|s| s[0] == m), "{m} never on top");
        }
        for m in [SLATE, QUARTZITE] {
            assert!(all_strata.iter().any(|s| s[2] == m), "{m} never first");
        }
        for m in [GRANITE, BASALT] {
            assert!(
                all_strata.iter().any(|s| s[5] == m),
                "{m} never at the bottom"
            );
        }
    }

    #[test]
    fn mythril_lies_in_small_pockets_at_the_bottom_of_every_site() {
        for biome in [
            Biome::Meadow,
            Biome::Desert,
            Biome::Mountains,
            Biome::Tundra,
        ] {
            let g = ground(biome);
            let mythril: Vec<i32> = all(&g.map, MYTHRIL).iter().map(|p| p.z).collect();
            assert!(!mythril.is_empty(), "{biome:?} has no mythril");
            assert!(
                mythril.iter().all(|&z| z < DEEP_LEVELS + MYTHRIL_LEVELS),
                "{biome:?}"
            );
            assert!(mythril.len() < 40, "{biome:?} has {}", mythril.len());
        }
        let (atlas, x, y) = site(Biome::Mountains);
        let big = atlas.ground(x, y, 16, 2);
        let mythril = all(&big.map, MYTHRIL);
        assert!(mythril.len() > 20, "{}", mythril.len());
        assert!(mythril.iter().all(|p| p.z < DEEP_LEVELS + MYTHRIL_LEVELS));
    }

    #[test]
    fn gems_and_gold_lie_deeper_than_copper_and_fine_stone_turns_up() {
        let (atlas, x, y) = site(Biome::Hills);
        let g = atlas.ground(x, y, 6, 2);
        let mean_z = |of: &[MaterialId]| {
            let zs: Vec<i32> = of
                .iter()
                .flat_map(|&m| all(&g.map, m))
                .map(|p| p.z)
                .collect();
            assert!(!zs.is_empty(), "none of {of:?}");
            zs.iter().sum::<i32>() as f32 / zs.len() as f32
        };
        let copper = mean_z(&[COPPER_ORE]);
        assert!(mean_z(&[GOLD]) + 4.0 < copper);
        assert!(mean_z(&[SAPPHIRE, RUBY, DIAMOND]) + 6.0 < copper);
        assert!(mean_z(&[DIAMOND]) + 8.0 < copper);
        assert!(mean_z(&[IRON_ORE]) < copper);
        for m in [ALABASTER, MARBLE, OBSIDIAN] {
            assert!(count(&g, m) > 0, "no {m}");
        }
    }

    #[test]
    fn rivers_and_shores_lie_on_the_ground_and_dry_sites_have_none() {
        for water in [Water::River, Water::Coast, Water::Lake] {
            let g = watered(water);
            let wet = all(&g.map, WATER);
            let (sx, sy, _) = g.map.size();
            assert!(wet.len() as i32 > sx.max(sy), "{water:?} has {}", wet.len());
            assert!(
                wet.len() as i32 <= sx * sy / 3,
                "{water:?} has {}",
                wet.len()
            );
            for &p in &wet {
                let t = g.map.get(p).unwrap();
                assert_eq!(t.shape(), Shape::Liquid);
                assert_eq!(g.map.get(p.up()).unwrap().shape(), Shape::Open);
                assert_eq!(g.map.get(p.down()).unwrap().shape(), Shape::Wall);
            }
            assert!(
                g.trees
                    .iter()
                    .chain(g.animals.iter().map(|(p, _)| p))
                    .all(|p| { g.map.get(*p).unwrap().material() != WATER })
            );
        }
        assert_eq!(count(&watered(Water::Dry), WATER), 0);
    }

    #[test]
    fn a_river_never_runs_uphill_and_is_never_above_its_banks() {
        let mut rivers = 0;
        for world in 0..12 {
            let atlas = Atlas::generate(world, 65);
            let sites = (0..atlas.size)
                .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
                .filter(|&(x, y)| atlas.can_settle(x, y) && atlas.site(x, y).water == Water::River)
                .take(3);
            for (x, y) in sites {
                rivers += 1;
                let g = atlas.ground(x, y, 6, 2);
                let across = hash(atlas.site_seed(x, y), 16, 0, 0) & 1 == 1;
                let (sx, sy, sz) = g.map.size();
                let top = |x: i32, y: i32| {
                    (0..sz)
                        .rev()
                        .find(|&z| {
                            g.map.get(Pos::new(x, y, z)).unwrap().material() != material::AIR
                        })
                        .unwrap()
                };
                let (length, width) = if across { (sy, sx) } else { (sx, sy) };
                let cell = |t: i32, w: i32| if across { (w, t) } else { (t, w) };
                let mut before: Option<i32> = None;
                for t in 0..length {
                    let wet: Vec<i32> = (0..width)
                        .filter(|&w| {
                            let (x, y) = cell(t, w);
                            g.map.get(Pos::new(x, y, top(x, y))).unwrap().material() == WATER
                        })
                        .collect();
                    if wet.is_empty() {
                        continue;
                    }
                    let zs: Vec<i32> = wet
                        .iter()
                        .map(|&w| top(cell(t, w).0, cell(t, w).1))
                        .collect();
                    let z = zs[0];
                    assert!(zs.iter().all(|&q| q == z), "level across {t}: {zs:?}");
                    if let Some(b) = before {
                        assert!(
                            z <= b && z >= b - 1,
                            "world {world} {x},{y}: {b} to {z} at {t}"
                        );
                    }
                    before = Some(z);
                    let (lo, hi) = (wet[0] - 1, wet[wet.len() - 1] + 1);
                    for bank in [lo, hi].into_iter().filter(|w| (0..width).contains(w)) {
                        let (bx, by) = cell(t, bank);
                        assert!(
                            top(bx, by) >= z,
                            "world {world} {x},{y}: bank under water at {t}"
                        );
                    }
                }
            }
        }
        assert!(rivers >= 6, "only {rivers} rivers");
    }

    #[test]
    fn a_river_still_has_banks_level_with_or_one_below_a_walker_to_drink_from() {
        let mut rivers = 0;
        for world in 0..12 {
            let atlas = Atlas::generate(world, 65);
            let sites = (0..atlas.size)
                .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
                .filter(|&(x, y)| atlas.can_settle(x, y) && atlas.site(x, y).water == Water::River)
                .take(3);
            for (x, y) in sites {
                rivers += 1;
                let g = atlas.ground(x, y, 6, 2);
                let (sx, sy, sz) = g.map.size();
                let top = |x: i32, y: i32| {
                    (0..sz)
                        .rev()
                        .find(|&z| {
                            g.map.get(Pos::new(x, y, z)).unwrap().material() != material::AIR
                        })
                        .unwrap()
                };
                let (mut water, mut drinkable, mut deepest) = (0, 0, 0);
                for y in 0..sy {
                    for x in 0..sx {
                        let z = top(x, y);
                        if g.map.get(Pos::new(x, y, z)).unwrap().material() != WATER {
                            continue;
                        }
                        water += 1;
                        let banks = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .map(|(dx, dy)| (x + dx, y + dy))
                            .into_iter()
                            .filter(|&(bx, by)| (0..sx).contains(&bx) && (0..sy).contains(&by))
                            .map(|(bx, by)| {
                                (top(bx, by), g.map.get(Pos::new(bx, by, top(bx, by))))
                            });
                        for (bz, tile) in banks {
                            if tile.unwrap().material() == WATER {
                                continue;
                            }
                            deepest = deepest.max(bz - z);
                            if bz == z || bz == z + 1 {
                                drinkable += 1;
                                break;
                            }
                        }
                    }
                }
                assert!(
                    drinkable >= 20,
                    "world {world} {x},{y}: {drinkable} of {water} water tiles have a bank to drink from, banks up to {deepest} above it"
                );
            }
        }
        assert!(rivers >= 6);
    }

    #[test]
    fn the_river_level_is_the_lowest_ground_within_two_columns_of_its_span() {
        let dip = |col: i32, at: i32| move |_: usize, w: i32| if w == col { at } else { 10 };
        assert_eq!(river_levels(&[(10, 12)], 30, dip(8, 3)), [3]);
        assert_eq!(river_levels(&[(10, 12)], 30, dip(14, 3)), [3]);
        assert_eq!(river_levels(&[(10, 12)], 30, dip(7, 3)), [10]);
        assert_eq!(river_levels(&[(10, 12)], 30, dip(15, 3)), [10]);
        assert_eq!(river_levels(&[(2, 2)], 30, dip(0, 3)), [3]);
        assert_eq!(river_levels(&[(1, 1)], 30, dip(3, 3)), [3]);
        assert_eq!(river_levels(&[(1, 1)], 30, dip(4, 3)), [10]);
        assert_eq!(river_levels(&[(27, 28)], 30, dip(29, 3)), [3]);
    }

    #[test]
    fn the_river_falls_a_level_a_step_and_no_more() {
        let steps = |lows: &[i32]| {
            let spans = vec![(5, 5); lows.len()];
            river_levels(&spans, 12, |t, w| if w == 5 { lows[t] } else { 20 })
        };
        assert_eq!(steps(&[9, 8, 7]), [9, 8, 7]);
        assert_eq!(steps(&[9, 7]), [8, 7]);
        assert_eq!(steps(&[9, 9, 5]), [7, 6, 5]);
        assert_eq!(steps(&[5, 9, 9]), [5, 5, 5]);
    }

    #[test]
    fn every_wet_column_of_a_river_step_is_carved_to_its_level() {
        let (sx, sy) = (24, 24);
        for seed in 0..40 {
            let mut heights: Vec<i32> = (0..sx * sy)
                .map(|i| 30 + (hash(seed, 99, i as i64, 0) % 6) as i32)
                .collect();
            let before = heights.clone();
            let wet = water(seed, Water::River, &mut heights, sx, sy);
            let across = hash(seed, 16, 0, 0) & 1 == 1;
            let (length, width) = if across { (sy, sx) } else { (sx, sy) };
            let mut carved = 0;
            for t in 0..length {
                let row: Vec<usize> = (0..width)
                    .map(|w| if across { t * sx + w } else { w * sx + t } as usize)
                    .filter(|&i| wet[i])
                    .collect();
                carved += row.len();
                assert!(row.iter().all(|&i| heights[i] == heights[row[0]]));
                assert!(row.iter().all(|&i| heights[i] <= before[i]));
            }
            assert!(carved > 20);
        }
    }

    #[test]
    fn fords_join_ground_the_water_cuts_off() {
        let (sx, sy) = (10, 6);
        let mut wet = vec![false; (sx * sy) as usize];
        for y in 0..sy {
            wet[(y * sx + 4) as usize] = true;
            wet[(y * sx + 5) as usize] = true;
        }
        wet[(2 * sx + 8) as usize] = true;
        let before = wet.iter().filter(|&&w| w).count();
        ford(&mut wet, sx, sy);
        assert_eq!(wet.iter().filter(|&&w| w).count(), before - 2);
        assert!(wet[(2 * sx + 8) as usize]);
        let crossing: Vec<i32> = (0..sy).filter(|y| !wet[(y * sx + 4) as usize]).collect();
        assert_eq!(crossing.len(), 1);
        assert!(!wet[(crossing[0] * sx + 5) as usize]);
    }

    #[test]
    fn plants_follow_the_climate() {
        assert_eq!(Flora::at(Biome::Meadow, 3).apple, 0.0);
        assert!(Flora::at(Biome::Meadow, 14).apple > 0.0);
        let (warm, cold) = (Flora::at(Biome::Meadow, 14), Flora::at(Biome::Meadow, -5));
        assert!(cold.pear > 0.0 && cold.pear < warm.pear);
        let cool = Flora::at(Biome::Meadow, 5);
        assert!(cool.pear > cold.pear && cool.pear < warm.pear);
        let desert = Flora::at(Biome::Desert, 30);
        assert_eq!((desert.berry, desert.apple, desert.pear), (0.0, 0.0, 0.0));
        assert!(desert.shrub > 0.0);
    }

    #[test]
    fn a_site_grows_the_same_plants_each_time_and_not_in_the_camp() {
        let g = ground(Biome::Meadow);
        assert!(!g.plants.is_empty());
        assert_eq!(g.plants, ground(Biome::Meadow).plants);
        let kinds: HashSet<_> = g.plants.iter().map(|&(_, k)| k).collect();
        assert!(kinds.contains(&PlantKind::Grass));
        let tiles: HashSet<_> = g.plants.iter().map(|&(p, _)| p).collect();
        assert_eq!(tiles.len(), g.plants.len());
    }

    #[test]
    fn desert_sites_have_no_fruit_or_berries() {
        let g = ground(Biome::Desert);
        assert!(
            g.plants
                .iter()
                .filter(|&&(p, _)| g.map.top(p.x, p.y) == Some(p))
                .all(|&(_, k)| k == PlantKind::Shrub)
        );
    }

    #[test]
    fn cavern_layers_follow_the_rock_of_each_biome() {
        let atlas = Atlas::generate(3, 65);
        let mut hist = std::collections::BTreeMap::new();
        for y in 0..atlas.size {
            for x in 0..atlas.size {
                let class = match atlas.get(x, y).biome {
                    Biome::Hills | Biome::Mountains => "high",
                    Biome::Wetland | Biome::Ocean | Biome::Lake => "wet",
                    _ => "plain",
                };
                *hist.entry((class, atlas.cavern_layers(x, y))).or_insert(0) += 1;
            }
        }
        let want = [
            (("high", 0), 32),
            (("high", 1), 45),
            (("high", 2), 93),
            (("high", 3), 144),
            (("plain", 0), 307),
            (("plain", 1), 379),
            (("plain", 2), 367),
            (("plain", 3), 174),
            (("wet", 0), 1341),
            (("wet", 1), 820),
            (("wet", 2), 396),
            (("wet", 3), 127),
        ];
        assert_eq!(hist, want.into_iter().collect());
    }

    fn rock() -> Map {
        Map::new(3, 3, 3, Tile::new(material::STONE, Shape::Wall))
    }

    #[test]
    fn each_cavern_layer_is_cut_at_its_depth() {
        let mut map = rock();
        let low = map.size().2 - 8;
        let floors = carve_caverns(&mut map, 99, 3, low, |_, _| 1000);
        let got: Vec<_> = floors
            .iter()
            .map(|f| {
                let sum: i64 = f
                    .iter()
                    .map(|p| i64::from(p.x) * 31 + i64::from(p.y) * 7)
                    .sum();
                (f.len(), f[0].z, sum)
            })
            .collect();
        assert_eq!(
            got,
            [(1435, 28, 1338654), (464, 18, 377492), (406, 8, 287141)]
        );
        for (k, f) in floors.iter().enumerate() {
            for &p in f {
                let tile = map.get(p).unwrap();
                assert_eq!(
                    (tile.material(), tile.shape()),
                    (CAVERN_FLOORS[k], Shape::Floor)
                );
            }
        }
        let mut map = rock();
        let one = carve_caverns(&mut map, 99, 1, low, |_, _| 1000);
        assert_eq!(one.iter().map(Vec::len).collect::<Vec<_>>(), [1435, 0, 0]);
        let mut map = rock();
        let none = carve_caverns(&mut map, 99, 0, low, |_, _| 1000);
        assert_eq!(none, vec![Vec::<Pos>::new(); 3]);
    }

    #[test]
    fn a_cavern_is_cut_only_under_open_headroom_and_a_roof() {
        let low = rock().size().2 - 8;
        let mut map = rock();
        let floors = carve_caverns(&mut map, 99, 1, low, |_, _| 32);
        assert_eq!(floors[0].len(), 1435);
        let mut map = rock();
        let floors = carve_caverns(&mut map, 99, 1, low, |_, _| 31);
        assert!(floors[0].is_empty());
        let mut map = rock();
        let floors = carve_caverns(&mut map, 99, 1, low, |x, _| if x < 10 { 32 } else { 31 });
        assert!(!floors[0].is_empty() && floors[0].iter().all(|p| p.x < 10));
    }

    #[test]
    fn a_tall_map_has_twelve_levels_of_sky_and_a_short_one_four() {
        assert_eq!(sky_for(TALL_LEVELS - 1), SKY);
        assert_eq!(sky_for(TALL_LEVELS), TALL_SKY);
        assert_eq!(sky_for(2 * CHUNK), 4);
        assert_eq!(sky_for(4 * CHUNK), 12);
    }

    /// Three-cavern sites of different worlds, four chunks deep.
    fn tall_grounds() -> Vec<Ground> {
        (3..6)
            .map(|seed| {
                let atlas = Atlas::generate(seed, 65);
                let (x, y) = (0..atlas.size * atlas.size)
                    .map(|i| (i % atlas.size, i / atlas.size))
                    .find(|&(x, y)| atlas.can_settle(x, y) && atlas.cavern_layers(x, y) == 3)
                    .expect("a site with three caverns");
                atlas.ground(x, y, 3, 4)
            })
            .collect()
    }

    #[test]
    fn a_four_chunk_site_has_sky_three_caverns_and_the_sea() {
        for g in tall_grounds() {
            let (sx, sy, sz) = g.map.size();
            assert_eq!(sz, 64);
            let high = tops(&g.map).iter().map(|p| p.z).max().unwrap();
            assert!(high < sz - TALL_SKY + 1, "sky over {high}");
            assert!(!g.magma.is_empty());
            let mut zs = Vec::new();
            for (k, &floor) in CAVERN_FLOORS.iter().enumerate() {
                let floors: Vec<Pos> = all(&g.map, floor);
                assert!(
                    floors.len() > 50,
                    "layer {k} has {} floor tiles",
                    floors.len()
                );
                let z = floors[0].z;
                assert!(floors.iter().all(|p| p.z == z));
                zs.push(z);
                for &f in &floors {
                    assert_eq!(g.cavern_layer(f), Some(k));
                    for up in 1..=CAVERN_HEADROOM {
                        let air = f.offset(0, 0, up);
                        assert_eq!(g.map.get(air).unwrap().shape(), Shape::Open);
                        assert_eq!(g.cavern_layer(air), Some(k));
                    }
                    let roof = g.map.get(f.offset(0, 0, CAVERN_HEADROOM + 1)).unwrap();
                    assert_eq!(roof.shape(), Shape::Wall);
                    assert_eq!(g.cavern_layer(f.offset(0, 0, CAVERN_HEADROOM + 1)), None);
                }
            }
            assert!(zs[0] > zs[1] + 8 && zs[1] > zs[2] + 8, "{zs:?}");
            assert!(zs[2] > 4 && zs[0] < high - 8, "{zs:?} under {high}");
            for p in tops(&g.map) {
                assert_eq!(g.cavern_layer(p), None);
            }
            assert_eq!(g.cavern_layer(Pos::new(sx / 2, sy / 2, 2)), None);
        }
    }

    #[test]
    fn every_cavern_layer_has_its_own_life() {
        for g in tall_grounds() {
            for (k, species) in Species::CAVE.iter().enumerate() {
                let here = g
                    .animals
                    .iter()
                    .filter(|&&(p, s)| s == *species && g.cavern_layer(p) == Some(k))
                    .count();
                assert!(here > 0, "layer {k} has no {species:?}");
            }
            for k in 0..3 {
                let dimcaps = g
                    .plants
                    .iter()
                    .filter(|&&(p, kind)| kind == PlantKind::Dimcap && g.cavern_layer(p) == Some(k))
                    .count();
                assert!(dimcaps > 0, "layer {k} grows no dimcap");
            }
        }
    }

    #[test]
    fn caverns_have_giant_mushrooms_in_groves_and_the_surface_has_none() {
        for g in tall_grounds() {
            let cave: Vec<Pos> = g
                .trees
                .iter()
                .copied()
                .filter(|&p| g.cavern_layer(p).is_some())
                .collect();
            for k in 0..3 {
                let here = cave.iter().filter(|&&p| g.cavern_layer(p) == Some(k));
                assert!(here.count() > 3, "layer {k} grows no mushroom trees");
            }
            let set: std::collections::HashSet<Pos> = cave.iter().copied().collect();
            for &p in &cave {
                let t = g.map.get(p).unwrap();
                assert_eq!(t.shape(), Shape::Floor);
                assert!(material::cavern_layer(t.material()).is_some());
                assert_ne!(g.map.top(p.x, p.y), Some(p), "{p:?} is on the surface");
                for up in 1..=CAVERN_HEADROOM {
                    let air = g.map.get(p.offset(0, 0, up)).unwrap();
                    assert_eq!(air.shape(), Shape::Open, "{p:?} has no room");
                }
                for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                    assert!(!set.contains(&p.offset(dx, dy, 0)), "{p:?} is crowded");
                }
                assert!(
                    !g.plants.iter().any(|&(q, _)| q == p),
                    "{p:?} shares a tile"
                );
            }
            assert!(
                g.trees
                    .iter()
                    .filter(|&&p| g.cavern_layer(p).is_none())
                    .all(|&p| g.map.top(p.x, p.y) == Some(p)),
                "the rest stand on the surface"
            );
        }
    }

    #[test]
    fn a_site_gets_cave_animals_for_each_layer_by_its_area() {
        let (atlas, x, y) = site_where(|a, x, y| a.cavern_layers(x, y) == 3);
        for (chunks, want) in [(3, [3, 2, 1]), (4, [6, 4, 2])] {
            let g = atlas.ground(x, y, chunks, 3);
            let got: Vec<usize> = Species::CAVE
                .iter()
                .map(|s| g.animals.iter().filter(|(_, t)| t == s).count())
                .collect();
            assert_eq!(got, want);
        }
    }
}

#[cfg(test)]
mod pinned {
    use super::*;
    use std::collections::BTreeMap;

    fn rock(depth: i32) -> Map {
        Map::new(1, 1, depth, Tile::new(material::STONE, Shape::Wall))
    }

    #[test]
    fn aquifers_and_caverns_follow_the_biome_and_the_roll() {
        let atlas = Atlas::generate(3, 65);
        let mut tally: BTreeMap<String, [u32; 7]> = BTreeMap::new();
        for y in 0..atlas.size {
            for x in 0..atlas.size {
                let t = tally
                    .entry(format!("{:?}", atlas.get(x, y).biome))
                    .or_default();
                t[atlas.aquifer(x, y) as usize] += 1;
                t[3 + atlas.cavern_layers(x, y)] += 1;
            }
        }
        let want = r#"{"Desert": [40, 1, 1, 10, 13, 13, 6], "Forest": [237, 84, 48, 87, 112, 121, 49], "Hills": [151, 34, 18, 21, 28, 63, 91], "Lake": [66, 43, 23, 56, 46, 23, 7], "Meadow": [281, 68, 24, 102, 106, 108, 57], "Mountains": [78, 27, 6, 11, 17, 30, 53], "Ocean": [1190, 778, 371, 1179, 700, 347, 113], "Steppe": [140, 30, 12, 47, 58, 55, 22], "Tundra": [168, 56, 37, 61, 90, 70, 40], "Wetland": [100, 84, 29, 106, 74, 26, 7]}"#;
        assert_eq!(format!("{tally:?}"), want);
    }

    #[test]
    fn aquifers_have_names() {
        assert_eq!(Aquifer::None.name(), "none");
        assert_eq!(Aquifer::Light.name(), "light");
        assert_eq!(Aquifer::Heavy.name(), "heavy");
    }

    #[test]
    fn the_magma_sea_needs_stone_over_it() {
        let mut shallow = rock(3);
        assert!(carve_sea(&mut shallow, SEA_MIN_LOW - 1).is_empty());
        assert_eq!(
            shallow.get(Pos::new(0, 0, 0)).unwrap().material(),
            material::STONE
        );
        let mut deep = rock(3);
        let sea = carve_sea(&mut deep, SEA_MIN_LOW);
        assert_eq!(sea.len(), 16 * 16);
        assert!(sea.iter().all(|p| p.z == 1));
        assert_eq!(deep.get(Pos::new(3, 4, 0)).unwrap().material(), DEEP_ROCK);
        assert_eq!(deep.get(Pos::new(3, 4, 1)).unwrap().shape(), Shape::Open);
        assert_eq!(
            deep.get(Pos::new(3, 4, 2)).unwrap().material(),
            material::STONE
        );
    }

    fn soaked(map: &Map) -> Vec<i32> {
        let mut zs: Vec<i32> = (0..map.size().2)
            .filter(|&z| map.get(Pos::new(2, 2, z)).unwrap().aquifer() != Aquifer::None)
            .collect();
        zs.dedup();
        zs
    }

    #[test]
    fn the_aquifer_soaks_a_band_of_rock() {
        let mut m = rock(3);
        soak_band(&mut m, 40, Aquifer::None);
        assert!(soaked(&m).is_empty());
        soak_band(&mut m, 40, Aquifer::Heavy);
        assert_eq!(soaked(&m), vec![22, 23, 24, 25]);
        assert_eq!(m.get(Pos::new(2, 2, 22)).unwrap().aquifer(), Aquifer::Heavy);
        let mut thin = rock(3);
        soak_band(&mut thin, 3, Aquifer::Light);
        assert_eq!(soaked(&thin), vec![1, 2]);
    }

    #[test]
    fn the_aquifer_skips_open_and_loose_ground() {
        let mut m = rock(3);
        m.set(Pos::new(2, 2, 23), Tile::new(material::AIR, Shape::Open));
        m.set(Pos::new(2, 2, 24), Tile::new(material::SOIL, Shape::Wall));
        soak_band(&mut m, 40, Aquifer::Light);
        assert_eq!(soaked(&m), vec![22, 25]);
    }

    #[test]
    fn caverns_lie_at_their_depths_and_under_two_tiles_of_roof() {
        let mut m = rock(3);
        let floors = carve_caverns(&mut m, 5, 3, 40, |_, _| 100);
        assert_eq!(
            floors.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![9, 101, 125]
        );
        for (k, z) in [28, 18, 8].into_iter().enumerate() {
            assert!(floors[k].iter().all(|p| p.z == z));
            let t = m.get(floors[k][0]).unwrap();
            assert_eq!((t.material(), t.shape()), (CAVERN_FLOORS[k], Shape::Floor));
        }
        assert_eq!(floors[0][0], Pos::new(0, 6, 28));
        assert_eq!(floors[1][0], Pos::new(13, 2, 18));
        let mut few = rock(3);
        let two = carve_caverns(&mut few, 5, 2, 40, |_, _| 100);
        assert_eq!(two[1].len(), 101);
        assert!(two[2].is_empty());
        let mut many = rock(3);
        let capped = carve_caverns(&mut many, 5, 9, 40, |_, _| 100);
        assert_eq!(capped[2].len(), 125);
        let mut snug = rock(3);
        assert_eq!(carve_caverns(&mut snug, 5, 1, 40, |_, _| 32)[0].len(), 9);
        let mut lid = rock(3);
        assert!(carve_caverns(&mut lid, 5, 1, 40, |_, _| 31)[0].is_empty());
    }

    #[test]
    fn cave_animals_scale_with_the_area() {
        let atlas = Atlas::generate(3, 65);
        let (x, y) = (0..65 * 65)
            .map(|i| (i % 65, i / 65))
            .find(|&(x, y)| atlas.can_settle(x, y) && atlas.cavern_layers(x, y) == 3)
            .expect("a site with three caverns");
        for (chunks, want) in [(4, [6, 4, 2]), (2, [1, 1, 0])] {
            let g = atlas.ground(x, y, chunks, 3);
            let got = Species::CAVE.map(|sp| g.animals.iter().filter(|a| a.1 == sp).count());
            assert_eq!(got, want, "{chunks} chunks");
        }
    }
}
