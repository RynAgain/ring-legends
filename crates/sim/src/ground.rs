//! The ground of a play area, made from the world map region it is
//! settled in: hills in whole levels joined by ramps, soil over stone,
//! ore veins as rich as the site, and trees and animals by biome.

use crate::atlas::{hash, layered};
use crate::map::VEIN_EVERY;
use crate::{Atlas, Biome, CHUNK, Map, Pos, Rng, Shape, Species, Tile, material};

/// Open levels kept over the highest ground.
pub const SKY: i32 = 4;
/// Size of the hills, in tiles between noise lattice points.
const HILL_CELL: f32 = 40.0;
/// Most of a sapling-free surface a forest covers at the start.
const MAX_TREE_CHANCE: f32 = 0.3;
/// The flat ground the embark needs around its start: citizens stand on
/// the first row, supplies on the rows below.
const CAMP: (i32, i32, i32) = (3, 0, 3);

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

/// A play area ready to found a colony on.
#[derive(Debug, Clone)]
pub struct Ground {
    pub map: Map,
    /// Middle of the first row of flat ground the embark camps on.
    pub start: Pos,
    pub trees: Vec<Pos>,
    pub animals: Vec<(Pos, Species)>,
}

impl Atlas {
    /// The ground of a `chunks` by `chunks` area at a site, `depth` chunks
    /// deep. The same site always gives the same ground.
    pub fn ground(&self, x: u32, y: u32, chunks: i32, depth: i32) -> Ground {
        let seed = self.site_seed(x, y);
        let terrain = self.get(x, y).biome.terrain();
        let mut map = Map::new(chunks, chunks, depth, Tile::new(material::AIR, Shape::Open));
        let (sx, sy, sz) = map.size();
        let low = sz - SKY - terrain.relief;
        assert!(
            low > terrain.soil,
            "{depth} chunks is too shallow for the relief"
        );
        let heights = heights(seed, sx, sy, low, terrain.relief);
        let at = |x: i32, y: i32| heights[(y * sx + x) as usize];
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
                for z in 0..h {
                    let m = if z >= h - soil {
                        material::SOIL
                    } else {
                        material::STONE
                    };
                    map.set(Pos::new(x, y, z), Tile::new(m, Shape::Wall));
                }
                let higher = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    (0..sx).contains(&nx) && (0..sy).contains(&ny) && at(nx, ny) > h
                });
                let m = if soil > 0 {
                    material::SOIL
                } else {
                    material::STONE
                };
                let shape = if higher { Shape::Ramp } else { Shape::Floor };
                map.set(Pos::new(x, y, h), Tile::new(m, shape));
            }
        }
        let mut rng = Rng::mixed(seed);
        let stone: i32 = (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .map(|(x, y)| at(x, y) - soil(at(x, y)))
            .sum();
        let richness = (self.site(x, y).ore as f32 / 35.0).clamp(0.2, 3.0);
        let veins = ((stone / VEIN_EVERY) as f32 * richness) as i32;
        map.carve_veins(
            veins.max(1),
            &mut rng,
            |rng| {
                let (x, y) = (rng.range_i32(0, sx), rng.range_i32(0, sy));
                Pos::new(x, y, rng.range_i32(0, at(x, y) - soil(at(x, y))))
            },
            |map, next| {
                map.get(next).is_some_and(|t| {
                    t.shape() == Shape::Wall
                        && matches!(t.material(), material::STONE | material::ORE)
                })
            },
        );
        map.reveal_from_sky();
        let start = camp(&map);
        let in_camp = |p: Pos| {
            (p.x - start.x).abs() <= CAMP.0 && (start.y - CAMP.1..=start.y + CAMP.2).contains(&p.y)
        };
        let chance = (self.site(x, y).trees as f32 / 200.0).min(MAX_TREE_CHANCE);
        let mut rng = Rng::mixed(hash(seed, 11, 0, 0));
        let trees = (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .filter_map(|(x, y)| map.top(x, y))
            .filter(|&p| {
                let soil_floor = map
                    .get(p)
                    .is_some_and(|t| t.material() == material::SOIL && t.shape() == Shape::Floor);
                rng.chance(chance) && soil_floor && !in_camp(p)
            })
            .collect();
        let mut rng = Rng::mixed(hash(seed, 12, 0, 0));
        let total: u32 = terrain.fauna.iter().sum();
        let count = terrain.animals * (chunks * chunks) as usize / 16;
        let animals = (0..count)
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
                let at = map.top(rng.range_i32(0, sx), rng.range_i32(0, sy))?;
                Some((at, species))
            })
            .collect();
        Ground {
            map,
            start,
            trees,
            animals,
        }
    }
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
        .or_else(|| map.top(sx / 2, sy / 2))
        .expect("every column has ground")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::for_each_step;
    use std::collections::HashSet;

    fn site(biome: Biome) -> (Atlas, u32, u32) {
        for seed in 0..40 {
            let atlas = Atlas::generate(seed, 65);
            for y in 0..atlas.size {
                for x in 0..atlas.size {
                    if atlas.get(x, y).biome == biome {
                        return (atlas, x, y);
                    }
                }
            }
        }
        panic!("no {biome:?} site in 40 worlds");
    }

    fn ground(biome: Biome) -> Ground {
        let (atlas, x, y) = site(biome);
        atlas.ground(x, y, 3, 2)
    }

    fn tops(map: &Map) -> Vec<Pos> {
        let (sx, sy, _) = map.size();
        (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .map(|(x, y)| map.top(x, y).expect("ground in every column"))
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
        for biome in [Biome::Mountains, Biome::Hills, Biome::Meadow] {
            let g = ground(biome);
            let tops = tops(&g.map);
            let (sx, _, _) = g.map.size();
            for (i, &p) in tops.iter().enumerate() {
                let (x, y) = (i as i32 % sx, i as i32 / sx);
                let higher = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    g.map.top(x + dx, y + dy).is_some_and(|q| {
                        assert!((q.z - p.z).abs() <= 1, "{biome:?} cliff at {p:?}");
                        q.z > p.z
                    })
                });
                let shape = g.map.get(p).unwrap().shape();
                assert_eq!(shape == Shape::Ramp, higher, "{biome:?} at {p:?}");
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
                "{biome:?} has unreachable ground"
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
        assert!(tops(&mountains.map).iter().all(|p| p.z < sz - SKY + 1));
    }

    #[test]
    fn soil_lies_over_stone_and_mountain_tops_are_bare() {
        let meadow = ground(Biome::Meadow);
        let p = meadow.start;
        let soil = Biome::Meadow.terrain().soil;
        let at = |z| meadow.map.get(Pos::new(p.x, p.y, z)).unwrap().material();
        assert_eq!(at(p.z), material::SOIL);
        assert_eq!(at(p.z - soil), material::SOIL);
        assert!(matches!(
            at(p.z - soil - 1),
            material::STONE | material::ORE
        ));
        let mountains = ground(Biome::Mountains);
        let peak = tops(&mountains.map)
            .into_iter()
            .max_by_key(|p| p.z)
            .unwrap();
        assert_eq!(mountains.map.get(peak).unwrap().material(), material::STONE);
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
        assert!(ground(Biome::Desert).trees.is_empty());
    }

    #[test]
    fn animals_follow_the_biome() {
        let desert = ground(Biome::Desert);
        assert!(!desert.animals.is_empty());
        assert!(desert.animals.iter().all(|&(_, s)| s == Species::Burrowhop));
        let forest = ground(Biome::Forest);
        assert_eq!(forest.animals.len(), 14 * 9 / 16);
        assert!(
            forest
                .animals
                .iter()
                .all(|&(p, _)| forest.map.top(p.x, p.y) == Some(p))
        );
    }

    #[test]
    fn richer_sites_hold_more_ore() {
        let share = |atlas: &Atlas, x, y| {
            let tiles = atlas.ground(x, y, 3, 2).map.tiles().to_vec();
            let ore = tiles
                .iter()
                .filter(|t| t.material() == material::ORE)
                .count();
            let rock = tiles
                .iter()
                .filter(|t| t.material() == material::STONE)
                .count()
                + ore;
            ore as f32 / rock as f32
        };
        let atlas = Atlas::generate(3, 65);
        let land: Vec<(u32, u32)> = (0..65)
            .flat_map(|y| (0..65).map(move |x| (x, y)))
            .filter(|&(x, y)| atlas.can_settle(x, y))
            .collect();
        let poor = *land
            .iter()
            .min_by_key(|&&(x, y)| atlas.site(x, y).ore)
            .unwrap();
        let rich = *land
            .iter()
            .max_by_key(|&&(x, y)| atlas.site(x, y).ore)
            .unwrap();
        assert!(share(&atlas, rich.0, rich.1) > 3.0 * share(&atlas, poor.0, poor.1));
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
}
