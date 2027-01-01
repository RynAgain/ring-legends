//! Coarse temperature. One value per 16 by 16 chunk per level, worked out
//! again every `HEAT_PERIOD` ticks from the weather and what burns. A
//! chunk under open sky takes the day's temperature; one under a roof or
//! underground sits near half the yearly average, which hardly moves.
//! Working forges, smelters, kitchens and smokehouses, fires and magma
//! warm every chunk within `HEAT_REACH` tiles of them.
//!
//! A pile under `COLD` degrees rots half as fast, which makes a cellar.
//! Shallow poured water under open sky dries up in summer. A forge or
//! smelter beside magma works twice as fast, and a forge beside magma and
//! water casts obsidian.

use super::craft::WorkshopKind;
use super::{Furniture, World};
use crate::{Pos, Season};

/// Tiles to a side of one chunk.
pub const CHUNK: i32 = 16;
/// Ticks between temperature passes.
pub const HEAT_PERIOD: u64 = 100;
/// Tiles a heat source reaches.
pub const HEAT_REACH: i32 = 5;
/// A pile under this many degrees rots at half speed.
pub const COLD: i32 = 10;
/// Ticks between evaporation passes.
pub const EVAPORATE_PERIOD: u64 = 200;
/// Water this deep or less can dry up.
const SHALLOW: u8 = 2;
/// Tiles from a forge to the magma that fires it, and to the fluids it casts.
pub const MAGMA_REACH: i32 = 2;
/// Most degrees the sources in one chunk add.
const MAX_WARMING: u16 = 40;
const FORGE_WARMTH: u16 = 6;
const FIRE_WARMTH: u16 = 4;
const MAGMA_WARMTH: u16 = 2;
/// Degrees of the day when the site has no climate.
const MILD: i32 = 15;

/// Degrees in each chunk, level after level, kept so a loaded game keeps
/// the cellars it had.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Heat {
    pub(super) chunks: Vec<i16>,
    /// What the sources add, worked in place each pass.
    #[serde(skip)]
    warming: Vec<u16>,
}

impl Heat {
    pub(super) fn is_unset(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Whether the chunk holding `p` is under `COLD` degrees.
    pub(super) fn cold_at(&self, size: (i32, i32, i32), p: Pos) -> bool {
        chunk_index(size, p)
            .and_then(|i| self.chunks.get(i))
            .is_some_and(|&degrees| i32::from(degrees) < COLD)
    }
}

/// Where the chunk holding `p` sits in the list, if `p` is on the map.
fn chunk_index((w, h, d): (i32, i32, i32), p: Pos) -> Option<usize> {
    if p.x < 0 || p.y < 0 || p.z < 0 || p.x >= w || p.y >= h || p.z >= d {
        return None;
    }
    let (across, rows) = (chunks_across(w), chunks_across(h));
    Some(((p.z * rows + p.y / CHUNK) * across + p.x / CHUNK) as usize)
}

fn chunks_across(size: i32) -> i32 {
    (size + CHUNK - 1) / CHUNK
}

impl World {
    fn chunk_at(&self, p: Pos) -> Option<usize> {
        chunk_index(self.map.size(), p)
    }

    /// Degrees at `p`: its chunk's value, or the day's outdoors before the
    /// first pass.
    pub fn temperature_at(&self, p: Pos) -> i32 {
        self.chunk_at(p)
            .and_then(|i| self.heat.chunks.get(i))
            .map_or_else(
                || self.temperature().unwrap_or(MILD),
                |&degrees| i32::from(degrees),
            )
    }

    /// Degrees a chunk starts from, before any source warms it.
    fn base_degrees(&self, centre: Pos, outdoors: i32) -> i32 {
        if self.open_sky(centre) {
            return outdoors;
        }
        let yearly = self.climate().map_or(MILD, |c| i32::from(c.temperature));
        5 + yearly / 2
    }

    pub(super) fn run_heat(&mut self) {
        let (w, h, d) = self.map.size();
        let (across, rows) = (chunks_across(w), chunks_across(h));
        let count = (across * rows * d) as usize;
        let outdoors = self.temperature().unwrap_or(MILD);
        let mut heat = std::mem::take(&mut self.heat);
        heat.chunks.resize(count, 0);
        heat.warming.clear();
        heat.warming.resize(count, 0);
        for z in 0..d {
            for cy in 0..rows {
                for cx in 0..across {
                    let centre = Pos::new(
                        (cx * CHUNK + CHUNK / 2).min(w - 1),
                        (cy * CHUNK + CHUNK / 2).min(h - 1),
                        z,
                    );
                    let at = ((z * rows + cy) * across + cx) as usize;
                    heat.chunks[at] = self.base_degrees(centre, outdoors) as i16;
                }
            }
        }
        for (&p, shop) in &self.workshops {
            let fired = matches!(
                shop.kind,
                WorkshopKind::Forge
                    | WorkshopKind::Smelter
                    | WorkshopKind::Kitchen
                    | WorkshopKind::Smokehouse
                    | WorkshopKind::MagmaForge
                    | WorkshopKind::MagmaSmelter
            );
            if fired && shop.orders > 0 && !self.magma_out(p) {
                self.warm(&mut heat.warming, p, FORGE_WARMTH);
            }
        }
        for &p in self.fires.left.keys() {
            self.warm(&mut heat.warming, p, FIRE_WARMTH);
        }
        for &p in self.fluid.magma.keys() {
            self.warm(&mut heat.warming, p, MAGMA_WARMTH);
        }
        for (degrees, &added) in heat.chunks.iter_mut().zip(&heat.warming) {
            *degrees += added.min(MAX_WARMING) as i16;
        }
        self.heat = heat;
    }

    /// Adds `warmth` to every chunk a source at `p` reaches.
    fn warm(&self, warming: &mut [u16], p: Pos, warmth: u16) {
        let mut seen = [usize::MAX; 4];
        for (dx, dy) in [
            (-HEAT_REACH, -HEAT_REACH),
            (HEAT_REACH, -HEAT_REACH),
            (-HEAT_REACH, HEAT_REACH),
            (HEAT_REACH, HEAT_REACH),
        ] {
            let Some(at) = self.chunk_at(Pos::new(
                (p.x + dx).clamp(0, self.map.size().0 - 1),
                (p.y + dy).clamp(0, self.map.size().1 - 1),
                p.z,
            )) else {
                continue;
            };
            if !seen.contains(&at) {
                seen[seen.iter().position(|&s| s == usize::MAX).expect("room")] = at;
                warming[at] = warming[at].saturating_add(warmth);
            }
        }
    }

    /// Shallow poured water in the open dries a unit in summer.
    pub(super) fn evaporate(&mut self) {
        if Season::at(self.tick) != Season::Summer {
            return;
        }
        let dry: Vec<Pos> = self
            .fluid
            .depth
            .iter()
            .filter(|&(&p, &d)| {
                d <= SHALLOW && !self.fluid.feeds.contains_key(&p) && self.open_sky(p)
            })
            .map(|(&p, _)| p)
            .collect();
        for p in dry {
            self.draw_pumped(p, 1);
        }
    }

    /// The nearest tile within `MAGMA_REACH` of `at` (on its level or the
    /// one below) that holds some of the fluid in `layer`.
    fn fluid_near(&self, layer: &std::collections::BTreeMap<Pos, u8>, at: Pos) -> Option<Pos> {
        if layer.is_empty() {
            return None;
        }
        (at.z - 1..=at.z)
            .flat_map(|z| {
                (-MAGMA_REACH..=MAGMA_REACH).flat_map(move |dy| {
                    (-MAGMA_REACH..=MAGMA_REACH).map(move |dx| Pos::new(at.x + dx, at.y + dy, z))
                })
            })
            .find(|q| layer.contains_key(q))
    }

    /// Whether a bench with its work tile at `at` has magma in reach.
    fn magma_near(&self, at: Pos) -> bool {
        self.fluid_near(&self.fluid.magma, at).is_some()
    }

    /// Whether the bench at `at` is a forge or smelter fired by magma.
    pub fn magma_forge(&self, at: Pos) -> bool {
        self.workshops.get(&at).is_some_and(|w| w.kind.blown()) && self.magma_near(at)
    }

    /// Whether the bench at `at` works by magma and has none in reach.
    pub fn magma_out(&self, at: Pos) -> bool {
        self.workshops
            .get(&at)
            .is_some_and(|w| w.kind.needs_magma())
            && !self.magma_near(at)
    }

    /// The benches that work by magma and have none in reach.
    pub fn cold_shops(&self) -> impl Iterator<Item = (Pos, WorkshopKind)> {
        let kinds = self.workshops.iter().map(|(&p, w)| (p, w.kind));
        kinds.filter(|&(p, _)| self.magma_out(p))
    }

    /// Whether `piece` has the magma it needs to be put at `at`.
    pub(super) fn magma_fits(&self, at: Pos, piece: Furniture) -> bool {
        !matches!(piece, Furniture::Workshop(k) if k.needs_magma()) || self.magma_near(at)
    }

    /// Whether the forge at `at` has magma and water close enough to cast.
    pub(super) fn can_cast(&self, at: Pos) -> bool {
        self.magma_near(at) && self.fluid_near(&self.fluid.depth, at).is_some()
    }

    /// Takes the unit of magma and of water one casting uses.
    pub(super) fn draw_cast(&mut self, at: Pos) {
        if let Some(q) = self.fluid_near(&self.fluid.magma, at) {
            self.draw_magma(q, 1);
        }
        if let Some(q) = self.fluid_near(&self.fluid.depth, at) {
            self.draw_pumped(q, 1);
        }
    }
}

#[cfg(test)]
#[path = "magma_tests.rs"]
mod magma_tests;
