//! What water looks like, worked out from what the game knows already:
//! which water a tile belongs to, how deep it is, where its shore lies and
//! which way it runs. For drawing alone: nothing here is saved or changes
//! the game.
//!
//! The ground keeps no such thing. A river and the sea are the same open
//! water on one level, so they are told apart by width, and the sea from a
//! lake by what lies round the colony on its map of the world. That map
//! does not say which way a river runs either: it is taken to run down its
//! own course to the open water it meets, or else out on the side where
//! the nearest sea or lake lies.

use super::*;
use bevy::image::{ImageAddressMode, ImageSamplerDescriptor};
use bevy::render::storage::ShaderBuffer;
use sim::{Biome, WorldMap};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Sea,
    Lake,
    River,
    Pond,
    /// Water that flows through a place dug or flooded, 1 to 7 deep.
    Channel,
}

/// The water on one tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Water {
    pub(crate) kind: Kind,
    /// 0 to 1.
    pub(crate) depth: f32,
    /// The sides and corners that are shore, as [`render::shore_banks`].
    pub(crate) shore: u8,
}

/// Open water this far from every shore, in tiles, is wider than a river.
const WIDE: f32 = 3.0;
/// Narrow water shorter than this is no river.
const LONG: i32 = 14;
/// Open water of fewer tiles, clear of the map's edge, is a pond.
const SMALL: usize = 220;
/// How far from the shore, in tiles, water still gets deeper.
pub(crate) const REACH: f32 = 7.0;
/// Points a tile has across it in the picture the shaders read.
pub(crate) const FINE: usize = 2;

const AROUND: [(i32, i32); 8] = [
    (0, -1),
    (1, 0),
    (0, 1),
    (-1, 0),
    (1, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
];

/// The open water of a map, seen down its columns.
#[derive(Default)]
pub(crate) struct Waters {
    pub(crate) wide: usize,
    pub(crate) tall: usize,
    /// The level of the open water in each column, or -1.
    level: Vec<i32>,
    shore: Vec<u8>,
    kind: Vec<Kind>,
    /// Tiles to the nearest shore at each of the finer points: below 0 on
    /// land, and never over [`REACH`].
    off: Vec<f32>,
    /// Which way a river runs, nothing elsewhere; each at most 1 long.
    run: Vec<Vec2>,
    /// How much waves rise: 1 at sea, 0 on a pond.
    swell: Vec<f32>,
}

impl Waters {
    /// Where the open water of `map` is and its shores, looking on `only`
    /// those levels; [`Waters::name`] settles the rest.
    fn found(map: &Map, only: Option<(i32, i32)>) -> Waters {
        let (sx, sy, _) = map.size();
        let n = (sx * sy) as usize;
        let mut w = Waters {
            wide: sx as usize,
            tall: sy as usize,
            level: levels(map, only),
            shore: vec![0; n],
            ..default()
        };
        for i in 0..n {
            let inner =
                |&side: &(i32, i32)| w.beside(i, side).is_none_or(|q| w.level[q] == w.level[i]);
            if w.level[i] >= 0 && !AROUND.iter().all(inner) {
                let (x, y) = (i as i32 % sx, i as i32 / sx);
                w.shore[i] = render::shore_banks(map, Pos::new(x, y, w.level[i]));
            }
        }
        w
    }

    #[cfg(test)]
    pub(crate) fn of(map: &Map, world: &WorldMap) -> Waters {
        let mut w = Waters::found(map, None);
        w.name(world);
        w
    }

    /// The tiles that are shore to some water.
    fn banks(&self) -> Vec<bool> {
        let mut bank = vec![false; self.shore.len()];
        for (i, &shore) in self.shore.iter().enumerate() {
            for (bit, &side) in AROUND.iter().enumerate() {
                if shore >> bit & 1 == 1
                    && let Some(q) = self.beside(i, side)
                {
                    bank[q] = true;
                }
            }
        }
        bank
    }

    fn beside(&self, i: usize, (dx, dy): (i32, i32)) -> Option<usize> {
        let (x, y) = ((i % self.wide) as i32 + dx, (i / self.wide) as i32 + dy);
        ((0..self.wide as i32).contains(&x) && (0..self.tall as i32).contains(&y))
            .then(|| y as usize * self.wide + x as usize)
    }

    /// Water tiles beside `i`.
    fn wet(&self, i: usize) -> impl Iterator<Item = (usize, (i32, i32))> + '_ {
        AROUND
            .into_iter()
            .filter_map(move |side| Some((self.beside(i, side)?, side)))
            .filter(|&(q, _)| self.level[q] >= 0)
    }

    fn at_edge(&self, i: usize) -> bool {
        let (x, y) = (i % self.wide, i / self.wide);
        x == 0 || y == 0 || x + 1 == self.wide || y + 1 == self.tall
    }

    /// The pieces of water that `of` is true for, each joined up.
    fn bodies(&self, of: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.level.len()];
        let mut out = Vec::new();
        for start in 0..seen.len() {
            if seen[start] || self.level[start] < 0 || !of(start) {
                continue;
            }
            seen[start] = true;
            let mut body = vec![start];
            let mut next = 0;
            while let Some(&i) = body.get(next) {
                next += 1;
                for (q, _) in self.wet(i) {
                    if !seen[q] && of(q) {
                        seen[q] = true;
                        body.push(q);
                    }
                }
            }
            out.push(body);
        }
        out
    }

    /// Steps over water from `starts` to each tile `of` is true for.
    fn steps(&self, starts: &[usize], of: impl Fn(usize) -> bool) -> Vec<u32> {
        let mut far = vec![u32::MAX; self.level.len()];
        let mut queue: VecDeque<usize> = starts.iter().copied().collect();
        for &i in starts {
            far[i] = 0;
        }
        while let Some(i) = queue.pop_front() {
            for (q, _) in self.wet(i) {
                if far[q] == u32::MAX && of(q) {
                    far[q] = far[i] + 1;
                    queue.push_back(q);
                }
            }
        }
        far
    }

    /// Tiles from the middle of tile `i` to the nearest shore.
    pub(crate) fn offshore(&self, i: usize) -> f32 {
        let (x, y) = (i % self.wide * FINE, i / self.wide * FINE);
        let row = self.wide * FINE;
        let mid = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| self.off[(y + b) * row + x + a]);
        mid.iter().sum::<f32>() / 4.0
    }

    /// The shore's distance and the swell at a spot of the map, as the
    /// shaders find them in [`Waters::picture`].
    pub(crate) fn sample(&self, at: Vec2) -> (f32, f32) {
        let fine = at * FINE as f32 - 0.5;
        let (from, part) = (fine.floor(), fine - fine.floor());
        let point = |dx: i32, dy: i32| {
            let edge = |v: f32, n: usize| (v as i32).clamp(0, (n * FINE) as i32 - 1) as usize;
            let (x, y) = (
                edge(from.x + dx as f32, self.wide),
                edge(from.y + dy as f32, self.tall),
            );
            let swell = self.swell[y / FINE * self.wide + x / FINE];
            Vec2::new(self.off[y * self.wide * FINE + x], swell)
        };
        let north = point(0, 0).lerp(point(1, 0), part.x);
        let south = point(0, 1).lerp(point(1, 1), part.x);
        north.lerp(south, part.y).into()
    }

    /// Settles which water each tile is, and which way the rivers run.
    fn name(&mut self, world: &WorldMap) {
        let n = self.level.len();
        self.kind = vec![Kind::Pond; n];
        self.run = vec![Vec2::ZERO; n];
        self.swell = vec![0.0; n];
        self.off = offshore(&self.banks(), self.wide, self.tall);
        let open: Vec<usize> = (0..self.level.len())
            .filter(|&i| self.level[i] >= 0 && self.offshore(i) >= WIDE - 0.3)
            .collect();
        let near = self.steps(&open, |_| true);
        let wide = |i: usize| near[i] <= WIDE as u32 + 1;
        let mut mouths: Vec<usize> = Vec::new();
        for body in self.bodies(wide) {
            let edge = body.iter().any(|&i| self.at_edge(i));
            let kind = if body.len() < SMALL && !edge {
                Kind::Pond
            } else {
                self.sea_or_lake(&body, world)
            };
            for &i in &body {
                self.kind[i] = kind;
                self.swell[i] = match kind {
                    Kind::Sea => 1.0,
                    Kind::Lake => 0.4,
                    _ => 0.0,
                };
            }
            if kind != Kind::Pond && body.len() > mouths.len() {
                mouths = body;
            }
        }
        for body in self.bodies(|i| !wide(i)) {
            let span = |of: fn(usize, usize) -> usize| {
                let at = body.iter().map(|&i| of(i, self.wide) as i32);
                at.clone().max().unwrap_or(0) - at.min().unwrap_or(0) + 1
            };
            if span(|i, w| i % w).max(span(|i, w| i / w)) < LONG {
                // A cove of what it opens on, or else a pool.
                let kind = body
                    .iter()
                    .flat_map(|&i| self.wet(i))
                    .find(|&(q, _)| wide(q))
                    .map(|(q, _)| (self.kind[q], self.swell[q]));
                let (kind, swell) = kind.unwrap_or((Kind::Pond, 0.0));
                for &i in &body {
                    (self.kind[i], self.swell[i]) = (kind, swell);
                }
                continue;
            }
            self.river(&body, &near, &mouths, world);
        }
        self.soften();
    }

    /// The sea and a lake look alike on the ground: the regions round the
    /// colony say which there are, and where there are both, the one on
    /// that side of the map is meant.
    fn sea_or_lake(&self, body: &[usize], world: &WorldMap) -> Kind {
        let count = body.len() as f32;
        let middle = body.iter().fold(Vec2::ZERO, |s, &i| {
            s + Vec2::new((i % self.wide) as f32, (i / self.wide) as f32) / count
        });
        let way = middle - Vec2::new(self.wide as f32, self.tall as f32) / 2.0;
        let (x, y) = (world.site.0 as i32, world.site.1 as i32);
        let round = AROUND.into_iter().chain([(0, 0)]);
        let best = round
            .filter_map(|(dx, dy)| {
                let (x, y) = (x + dx, y + dy);
                let on = |v: i32| (0..world.size as i32).contains(&v);
                let there = (on(x) && on(y)).then(|| world.biome(x as u32, y as u32))??;
                let kind = match there {
                    Biome::Ocean => Kind::Sea,
                    Biome::Lake => Kind::Lake,
                    _ => return None,
                };
                let side = Vec2::new(dx as f32, dy as f32).normalize_or_zero();
                Some((side.dot(way), kind))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        best.map_or(Kind::Lake, |(_, kind)| kind)
    }

    fn river(&mut self, body: &[usize], near: &[u32], mouths: &[usize], world: &WorldMap) {
        let inside: std::collections::HashSet<usize> = body.iter().copied().collect();
        let sea: std::collections::HashSet<usize> = mouths.iter().copied().collect();
        let meets = |i: usize| self.wet(i).any(|(q, _)| sea.contains(&q));
        let mut ends: Vec<usize> = body.iter().copied().filter(|&i| meets(i)).collect();
        if ends.is_empty() {
            let way = downhill(world);
            let along = |i: usize| {
                let at = Vec2::new((i % self.wide) as f32, (i / self.wide) as f32);
                at.dot(way)
            };
            let edge: Vec<usize> = body.iter().copied().filter(|&i| self.at_edge(i)).collect();
            let from = if edge.is_empty() { body } else { &edge };
            let last = from
                .iter()
                .copied()
                .max_by(|&a, &b| along(a).total_cmp(&along(b)));
            ends = last.into_iter().collect();
        }
        let far = self.steps(&ends, |i| inside.contains(&i));
        debug_assert!(body.iter().all(|&i| near[i] > WIDE as u32));
        for &i in body {
            self.kind[i] = Kind::River;
            self.swell[i] = 0.15;
            let pull = self.wet(i).fold(Vec2::ZERO, |sum, (q, (dx, dy))| {
                if !inside.contains(&q) || far[q] == u32::MAX {
                    return sum;
                }
                let drop = far[i] as f32 - far[q] as f32;
                sum + Vec2::new(dx as f32, dy as f32).normalize() * drop
            });
            self.run[i] = pull.normalize_or_zero();
        }
    }

    /// Evens out a river's bends and lets its water slow where it meets
    /// the sea.
    fn soften(&mut self) {
        for _ in 0..4 {
            let (mut run, mut swell) = (self.run.clone(), self.swell.clone());
            for i in (0..self.level.len()).filter(|&i| self.level[i] >= 0) {
                let (mut r, mut s, mut n) = (self.run[i], self.swell[i], 1.0);
                for (q, _) in self.wet(i) {
                    r += self.run[q];
                    s += self.swell[q];
                    n += 1.0;
                }
                (run[i], swell[i]) = (r / n, s / n);
            }
            (self.run, self.swell) = (run, swell);
        }
        for (i, &kind) in self.kind.iter().enumerate() {
            if kind == Kind::River {
                self.run[i] = self.run[i].normalize_or_zero() * self.run[i].length().max(0.6);
            }
        }
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        ((0..self.wide as i32).contains(&x) && (0..self.tall as i32).contains(&y))
            .then(|| y as usize * self.wide + x as usize)
    }

    /// The water on `p`, with `flow` what runs there.
    pub(crate) fn at(&self, p: Pos, flow: u8) -> Option<Water> {
        if flow > 0 {
            return Some(Water {
                kind: Kind::Channel,
                depth: f32::from(flow) / f32::from(DEEPEST),
                shore: 0,
            });
        }
        let i = self.index(p.x, p.y).filter(|&i| self.level[i] == p.z)?;
        Some(Water {
            kind: self.kind[i],
            depth: (self.offshore(i) / REACH).clamp(0.0, 1.0),
            shore: self.shore[i],
        })
    }

    /// Which way the river on `p` runs.
    pub(crate) fn run(&self, p: Pos) -> Vec2 {
        self.index(p.x, p.y).map_or(Vec2::ZERO, |i| self.run[i])
    }

    /// What the shaders read, [`FINE`] points a tile: the shore's distance,
    /// the swell and the way it runs, each squeezed into a byte.
    pub(crate) fn picture(&self) -> Vec<u8> {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let row = self.wide * FINE;
        let mut out = Vec::with_capacity(self.off.len() * 4);
        for (i, &off) in self.off.iter().enumerate() {
            let tile = i / row / FINE * self.wide + i % row / FINE;
            out.extend([
                byte((off + 1.0) / (REACH + 1.0)),
                byte(self.swell[tile]),
                byte(self.run[tile].x * 0.5 + 0.5),
                byte(self.run[tile].y * 0.5 + 0.5),
            ]);
        }
        out
    }
}

/// The most water a tile holds.
pub(crate) const DEEPEST: u8 = 7;

/// The way the nearest sea or lake lies from the colony, or south.
fn downhill(world: &WorldMap) -> Vec2 {
    let (x, y) = (world.site.0 as f32, world.site.1 as f32);
    let mut best = (f32::MAX, Vec2::Y);
    for ry in 0..world.size {
        for rx in 0..world.size {
            let to = Vec2::new(rx as f32 - x, ry as f32 - y);
            let water = matches!(world.biome(rx, ry), Some(Biome::Ocean | Biome::Lake));
            if water && to != Vec2::ZERO && to.length() < best.0 {
                best = (to.length(), to.normalize());
            }
        }
    }
    best.1
}

/// The highest open water of each column, looking at `only` those levels.
fn levels(map: &Map, only: Option<(i32, i32)>) -> Vec<i32> {
    let (sx, sy, sz) = map.size();
    let (low, high) = only.unwrap_or((0, sz - 1));
    let mut out = vec![-1; (sx * sy) as usize];
    for z in low..=high {
        for y in 0..sy {
            for x in 0..sx {
                let tile = map.get(Pos::new(x, y, z)).expect("inside the map");
                if tile.shape() == Shape::Liquid {
                    out[(y * sx + x) as usize] = z;
                }
            }
        }
    }
    out
}

fn span(map: &Map) -> Option<(i32, i32)> {
    let (sx, sy, sz) = map.size();
    let wet = |z: i32| {
        (0..sx * sy).any(|i| {
            map.get(Pos::new(i % sx, i / sx, z))
                .is_some_and(|t| t.shape() == Shape::Liquid || t.material() == sim::material::ICE)
        })
    };
    let low = (0..sz).find(|&z| wet(z))?;
    Some((low, (low..sz).rev().find(|&z| wet(z))?))
}

/// Tiles from each fine point to the nearest bank: below 0 on the banks.
fn offshore(bank: &[bool], wide: usize, tall: usize) -> Vec<f32> {
    let (w, h) = (wide * FINE, tall * FINE);
    let on = |x: usize, y: usize| bank[y / FINE * wide + x / FINE];
    let half = 0.5 / FINE as f32;
    let mut near: Vec<(i32, i32)> = vec![(1000, 1000); w * h];
    for y in 0..h {
        for x in 0..w {
            if on(x, y) {
                near[y * w + x] = (0, 0);
            }
        }
    }
    // Each point takes the nearest bank its neighbours know of, down the
    // map and then back up.
    let look = |near: &mut Vec<(i32, i32)>, x: usize, y: usize, from: &[(i32, i32)]| {
        let size = |(a, b): (i32, i32)| a * a + b * b;
        let mut best = near[y * w + x];
        for &(dx, dy) in from {
            let (qx, qy) = (x as i32 + dx, y as i32 + dy);
            if (0..w as i32).contains(&qx) && (0..h as i32).contains(&qy) {
                let (a, b) = near[qy as usize * w + qx as usize];
                if size((a + dx, b + dy)) < size(best) {
                    best = (a + dx, b + dy);
                }
            }
        }
        near[y * w + x] = best;
    };
    for y in 0..h {
        for x in 0..w {
            look(&mut near, x, y, &[(-1, 0), (0, -1), (-1, -1), (1, -1)]);
        }
        for x in (0..w).rev() {
            look(&mut near, x, y, &[(1, 0)]);
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            look(&mut near, x, y, &[(1, 0), (0, 1), (1, 1), (-1, 1)]);
        }
        for x in 0..w {
            look(&mut near, x, y, &[(-1, 0)]);
        }
    }
    near.iter()
        .map(|&(a, b)| {
            let far = (a as f32).hypot(b as f32) / FINE as f32;
            if far == 0.0 {
                -half
            } else {
                (far - half).min(REACH)
            }
        })
        .collect()
}

/// The water of the fort in play, looked over again only when its open
/// water or a shore changed.
#[derive(Resource, Default)]
pub(crate) struct Survey {
    /// The colony and the map's version last looked at.
    of: Option<(u64, u64)>,
    /// The lowest and highest level with open water or ice when this colony
    /// began: water comes to no other.
    span: Option<(i32, i32)>,
    pub(crate) waters: Waters,
    /// [`Waters::picture`] as the shaders read it.
    pub(crate) picture: Handle<Image>,
    /// Chance, which the shaders make ripples and foam of.
    pub(crate) noise: Handle<Image>,
    /// Seconds of play, which the shaders move the water by: it stands
    /// still when the game does.
    pub(crate) clock: Handle<ShaderBuffer>,
    secs: f32,
}

/// The clock the shaders read starts over after this long, before its
/// numbers get too coarse to move by.
pub(crate) const ROUND: f64 = 36_000.0;

impl Survey {
    /// The seconds the shaders were last told, out of the buffer itself.
    #[cfg(test)]
    pub(crate) fn told(&self, buffers: &Assets<ShaderBuffer>) -> Vec<u8> {
        use bevy::render::storage::ShaderBufferData;
        match &buffers.get(&self.clock).expect("a clock").data {
            ShaderBufferData::Initialized { data, .. } => data.to_vec(),
            _ => panic!("no seconds"),
        }
    }

    fn tell(&mut self, secs: f64, buffers: &mut Assets<ShaderBuffer>) {
        let secs = (secs % ROUND) as f32;
        let told = || ShaderBuffer::new(vec![secs], RenderAssetUsages::RENDER_WORLD);
        if self.clock == Handle::default() {
            self.clock = buffers.add(told());
        } else if self.secs != secs {
            let _ = buffers.insert(&self.clock, told());
        }
        self.secs = secs;
    }
}

pub(crate) fn survey(
    sim: Res<Sim>,
    mut survey: ResMut<Survey>,
    rain: Option<Res<crate::rain::Rain>>,
    images: Option<ResMut<Assets<Image>>>,
    buffers: Option<ResMut<Assets<ShaderBuffer>>>,
) {
    if let Some(mut buffers) = buffers {
        survey.tell(rain.map_or(0.0, |r| r.secs), &mut buffers);
    }
    let map = sim.world.map();
    let now = (sim.era, map.version());
    if survey.of == Some(now) {
        return;
    }
    let same = survey.of.is_some_and(|(era, _)| era == sim.era);
    survey.of = Some(now);
    if same && survey.span.is_none() {
        return;
    }
    let mut waters = Waters::found(map, survey.span.filter(|_| same));
    if same && waters.level == survey.waters.level && waters.shore == survey.waters.shore {
        return;
    }
    waters.name(sim.world.world_map());
    if !same {
        survey.span = span(map);
    }
    survey.waters = waters;
    if let Some(mut images) = images {
        survey.picture = images.add(image(&survey.waters));
        if survey.noise == Handle::default() {
            survey.noise = images.add(noise());
        }
    }
}

/// The chance of a cell of noise, 0 to 1, which starts over every 256.
pub(crate) fn roll(x: i32, y: i32) -> f32 {
    let h =
        ((x & 255) as u32).wrapping_mul(0x9e37_79b1) ^ ((y & 255) as u32).wrapping_mul(0x85eb_ca77);
    let h = (h ^ h >> 15).wrapping_mul(0xc2b2_ae3d);
    ((h ^ h >> 13) & 0xffff) as f32 / 65535.0
}

fn noise() -> Image {
    let cells = (0..256).flat_map(|y| (0..256).map(move |x| roll(x, y)));
    let mut image = Image::new(
        Extent3d {
            width: 256,
            height: 256,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        cells.map(|v| (v * 255.0).round() as u8).collect(),
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn image(waters: &Waters) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: (waters.wide * FINE) as u32,
            height: (waters.tall * FINE) as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        waters.picture(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

#[cfg(test)]
#[path = "water_tests.rs"]
pub(crate) mod tests;
