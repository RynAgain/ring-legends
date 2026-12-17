//! What the site picker draws over the world map: where the towns and
//! warrens stand, which realm holds each region and the roads between.
//! Display only: nothing here is saved or read by the sim.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::newworld::{MAP_PX, preview};
use bevy::prelude::{Resource, Vec2};
use sim::{Atlas, FactionId, SettlementKind, WorldMap};

/// Regions across the zoomed view: the clicked region and the land around.
pub const ZOOM_SPAN: u32 = 25;
/// How near a click or hover must be to a landmark to count as on it.
const LANDMARK_PX: f32 = 6.0;

/// Colours told apart by people who confuse red and green (Okabe-Ito, then
/// more), one per faction in turn.
const PALETTE: [[u8; 3]; 12] = [
    [230, 159, 0],
    [86, 180, 233],
    [0, 158, 115],
    [240, 228, 66],
    [0, 114, 178],
    [213, 94, 0],
    [204, 121, 167],
    [148, 103, 189],
    [23, 190, 207],
    [140, 86, 75],
    [188, 189, 34],
    [255, 255, 255],
];
const ROAD: [u8; 3] = [245, 232, 170];
const TINT: f32 = 0.3;
const BORDER_TINT: f32 = 0.85;

pub fn faction_color(faction: FactionId) -> [u8; 3] {
    PALETTE[usize::from(faction) % PALETTE.len()]
}

/// A square of regions on the map: the whole of it, or a zoomed part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub x0: u32,
    pub y0: u32,
    pub span: u32,
}

impl Window {
    pub fn whole(size: u32) -> Window {
        Window {
            x0: 0,
            y0: 0,
            span: size,
        }
    }

    /// The zoomed view around a region, slid back onto the map at the edges.
    pub fn around(size: u32, (x, y): (u32, u32)) -> Window {
        let span = ZOOM_SPAN.min(size);
        let origin = |v: u32| v.saturating_sub(span / 2).min(size - span);
        Window {
            x0: origin(x),
            y0: origin(y),
            span,
        }
    }

    pub fn contains(self, (x, y): (u32, u32)) -> bool {
        (self.x0..self.x0 + self.span).contains(&x) && (self.y0..self.y0 + self.span).contains(&y)
    }

    /// The region under a point given as a share across the map picture.
    pub fn cell(self, at: Vec2) -> (u32, u32) {
        let pick = |v: f32, o: u32| o + ((v * self.span as f32) as u32).min(self.span - 1);
        (pick(at.x, self.x0), pick(at.y, self.y0))
    }

    /// Screen pixels one region takes in the map picture.
    pub fn cell_px(self) -> f32 {
        MAP_PX / self.span as f32
    }

    /// The middle of a region in map picture pixels.
    pub fn centre_px(self, (x, y): (u32, u32)) -> Vec2 {
        let px = self.cell_px();
        Vec2::new(
            (x as f32 - self.x0 as f32 + 0.5) * px,
            (y as f32 - self.y0 as f32 + 0.5) * px,
        )
    }

    /// Regions within reach of a pointer for a landmark to count.
    fn reach(self) -> u32 {
        (LANDMARK_PX / self.cell_px()).ceil() as u32
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landmark {
    pub name: String,
    pub kind: SettlementKind,
    pub at: (u32, u32),
    pub faction: FactionId,
}

/// One road: the regions of the quickest way between two seats or a town
/// and its seat, both ends included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Road {
    pub cells: Vec<(u32, u32)>,
}

/// Landmarks, territory and roads of a world, worked out once.
///
/// Towers do not exist yet. When they do they join `landmarks` as a new
/// kind, drawn and named like the rest.
#[derive(Resource)]
pub struct Overlay {
    size: u32,
    base: Vec<u8>,
    pub landmarks: Vec<Landmark>,
    /// The faction whose nearest town (in travel days) is closest, per
    /// region; none for land and water no town can walk to.
    pub owner: Vec<Option<FactionId>>,
    pub roads: Vec<Road>,
    factions: Vec<(String, sim::Folk)>,
}

fn around(size: u32, (x, y): (u32, u32)) -> impl Iterator<Item = (u32, u32)> {
    (-1i64..=1)
        .flat_map(|dy| (-1i64..=1).map(move |dx| (dx, dy)))
        .filter(|&d| d != (0, 0))
        .filter_map(move |(dx, dy)| {
            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
            (nx >= 0 && ny >= 0 && nx < size as i64 && ny < size as i64)
                .then_some((nx as u32, ny as u32))
        })
}

/// Each region goes to the faction of the town fewest travel days away,
/// the earlier town first on a tie. Costs are those of `WorldMap::route`.
fn territory(map: &WorldMap) -> Vec<Option<FactionId>> {
    let size = map.size;
    let index = |(x, y): (u32, u32)| (y * size + x) as usize;
    let mut owner = vec![None; (size * size) as usize];
    let mut best = vec![u32::MAX; owner.len()];
    let mut open = BinaryHeap::new();
    for (i, town) in map.settlements.iter().enumerate() {
        open.push(Reverse((0u32, i, (town.x, town.y))));
    }
    while let Some(Reverse((days, town, at))) = open.pop() {
        if owner[index(at)].is_some() {
            continue;
        }
        owner[index(at)] = Some(map.settlements[town].faction);
        best[index(at)] = days;
        for n in around(size, at) {
            let cost = u32::from(map.crossing(n.0, n.1));
            if cost > 0 && owner[index(n)].is_none() && days + cost < best[index(n)] {
                best[index(n)] = days + cost;
                open.push(Reverse((days + cost, town, n)));
            }
        }
    }
    owner
}

/// The road rule: every town has the quickest way to its faction's seat,
/// and the seats of factions whose lands touch have one to each other.
fn roads(map: &WorldMap, owner: &[Option<FactionId>]) -> Vec<Road> {
    let at = |id: u16| {
        let town = &map.settlements[usize::from(id)];
        (town.x, town.y)
    };
    let mut links: Vec<((u32, u32), (u32, u32))> = Vec::new();
    for faction in &map.factions {
        let Some((&seat, rest)) = faction.towns.split_first() else {
            continue;
        };
        links.extend(rest.iter().map(|&t| (at(t), at(seat))));
    }
    let size = map.size;
    let mut touching = vec![false; map.factions.len() * map.factions.len()];
    for y in 0..size {
        for x in 0..size {
            let Some(a) = owner[(y * size + x) as usize] else {
                continue;
            };
            for n in around(size, (x, y)) {
                if let Some(b) = owner[(n.1 * size + n.0) as usize]
                    && a < b
                {
                    touching[usize::from(a) * map.factions.len() + usize::from(b)] = true;
                }
            }
        }
    }
    for a in 0..map.factions.len() {
        for b in a + 1..map.factions.len() {
            if touching[a * map.factions.len() + b]
                && let (Some(&sa), Some(&sb)) =
                    (map.factions[a].towns.first(), map.factions[b].towns.first())
            {
                links.push((at(sa), at(sb)));
            }
        }
    }
    links
        .into_iter()
        .filter_map(|(from, to)| map.route(from, to))
        .map(|cells| Road { cells })
        .collect()
}

impl Overlay {
    pub fn build(atlas: &Atlas) -> Overlay {
        // Any site will do: only the travel costs and the towns are used,
        // so take a corner, from which the search stops at once.
        let map = WorldMap::new(atlas, (0, 0));
        let owner = territory(&map);
        let roads = roads(&map, &owner);
        Overlay {
            size: atlas.size,
            base: preview(atlas),
            landmarks: atlas
                .settlements
                .iter()
                .map(|s| Landmark {
                    name: s.name.clone(),
                    kind: s.kind,
                    at: (s.x, s.y),
                    faction: s.faction,
                })
                .collect(),
            owner,
            roads,
            factions: atlas
                .factions
                .iter()
                .map(|f| (f.name.clone(), f.folk))
                .collect(),
        }
    }

    fn owner_at(&self, (x, y): (u32, u32)) -> Option<FactionId> {
        self.owner[(y * self.size + x) as usize]
    }

    /// The landmark nearest a region, if one is within the window's reach.
    pub fn landmark_near(&self, window: Window, cell: (u32, u32)) -> Option<&Landmark> {
        let reach = window.reach();
        self.landmarks
            .iter()
            .filter(|l| l.at.0.abs_diff(cell.0).max(l.at.1.abs_diff(cell.1)) <= reach)
            .min_by_key(|l| {
                (
                    l.at.0.abs_diff(cell.0).pow(2) + l.at.1.abs_diff(cell.1).pow(2),
                    l.at,
                )
            })
    }

    /// The faction's name and people, e.g. "Realm of Oakmoor (Human)".
    pub fn faction_name(&self, faction: FactionId) -> String {
        let (name, folk) = &self.factions[usize::from(faction)];
        format!("{name} ({})", folk.name())
    }

    /// What pointing at a region tells: the landmark or else the realm.
    pub fn hover_line(&self, window: Window, cell: (u32, u32)) -> String {
        self.line(self.landmark_near(window, cell), cell)
    }

    /// The same for exactly one region, as the site panel gives it.
    pub fn here_line(&self, cell: (u32, u32)) -> String {
        self.line(self.landmarks.iter().find(|l| l.at == cell), cell)
    }

    fn line(&self, landmark: Option<&Landmark>, cell: (u32, u32)) -> String {
        if let Some(l) = landmark {
            return format!(
                "{} {}, {}",
                l.kind.name(),
                l.name,
                self.faction_name(l.faction)
            );
        }
        self.owner_at(cell)
            .map(|f| self.faction_name(f))
            .unwrap_or_default()
    }

    /// The picture of a window: terrain, realm tints with stronger borders,
    /// then roads. `k` pixels to a region.
    pub fn paint(&self, window: Window, k: u32) -> Vec<u8> {
        let side = (window.span * k) as usize;
        let mut out = vec![255u8; side * side * 4];
        for cy in 0..window.span {
            for cx in 0..window.span {
                let cell = (window.x0 + cx, window.y0 + cy);
                let colour = self.cell_colour(cell);
                for py in 0..k {
                    for px in 0..k {
                        let at = (((cy * k + py) as usize) * side + (cx * k + px) as usize) * 4;
                        out[at..at + 3].copy_from_slice(&colour);
                    }
                }
            }
        }
        for road in &self.roads {
            for pair in road.cells.windows(2) {
                draw_line(&mut out, side, window, k, pair[0], pair[1]);
            }
        }
        out
    }

    fn cell_colour(&self, cell: (u32, u32)) -> [u8; 3] {
        let at = ((cell.1 * self.size + cell.0) * 4) as usize;
        let mut colour = [self.base[at], self.base[at + 1], self.base[at + 2]];
        if let Some(f) = self.owner_at(cell) {
            let edge = around(self.size, cell)
                .filter(|n| n.0 == cell.0 || n.1 == cell.1)
                .any(|n| self.owner_at(n) != Some(f));
            let share = if edge { BORDER_TINT } else { TINT };
            let tint = faction_color(f);
            for (c, t) in colour.iter_mut().zip(tint) {
                *c = (f32::from(*c) * (1.0 - share) + f32::from(t) * share) as u8;
            }
        }
        colour
    }
}

/// A road segment between the middles of two neighbouring regions.
fn draw_line(out: &mut [u8], side: usize, window: Window, k: u32, a: (u32, u32), b: (u32, u32)) {
    let thick = (k / 5).max(1) as i64;
    let middle = |(x, y): (u32, u32)| {
        (
            (x as i64 - window.x0 as i64) * k as i64 + k as i64 / 2,
            (y as i64 - window.y0 as i64) * k as i64 + k as i64 / 2,
        )
    };
    let (from, to) = (middle(a), middle(b));
    let steps = k as i64;
    for s in 0..=steps {
        let x = from.0 + (to.0 - from.0) * s / steps - thick / 2;
        let y = from.1 + (to.1 - from.1) * s / steps - thick / 2;
        for dy in 0..thick {
            for dx in 0..thick {
                let (px, py) = (x + dx, y + dy);
                if px >= 0 && py >= 0 && (px as usize) < side && (py as usize) < side {
                    let at = (py as usize * side + px as usize) * 4;
                    out[at..at + 3].copy_from_slice(&ROAD);
                }
            }
        }
    }
}

/// Pixels a region takes in a picture of a window, so the picture is at
/// least as sharp as the map it fills.
pub fn pixels_per_region(window: Window) -> u32 {
    (MAP_PX / window.span as f32).ceil() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: std::ops::Range<u64> = 1..9;

    fn worlds() -> impl Iterator<Item = (Atlas, Overlay)> {
        SEEDS.map(|seed| {
            let atlas = Atlas::generate(seed, 65);
            let overlay = Overlay::build(&atlas);
            (atlas, overlay)
        })
    }

    #[test]
    fn every_town_and_warren_is_a_landmark_with_its_name_and_realm() {
        let mut warrens = 0;
        for (atlas, overlay) in worlds() {
            assert_eq!(overlay.landmarks.len(), atlas.settlements.len());
            for (s, l) in atlas.settlements.iter().zip(&overlay.landmarks) {
                assert_eq!(
                    (&l.name, l.kind, l.at, l.faction),
                    (&s.name, s.kind, (s.x, s.y), s.faction)
                );
                let line = overlay.here_line(l.at);
                let realm = &atlas.factions[usize::from(s.faction)].name;
                assert!(
                    line.starts_with(&format!("{} {}, {realm}", s.kind.name(), s.name)),
                    "{line}"
                );
                warrens += usize::from(s.kind == SettlementKind::Warren);
            }
        }
        assert!(warrens > 0, "some world has warrens");
    }

    #[test]
    fn a_pointer_near_a_landmark_names_it_and_far_from_one_names_the_realm() {
        let (atlas, overlay) = worlds().next().unwrap();
        let whole = Window::whole(atlas.size);
        let town = &overlay.landmarks[0];
        let beside = (town.at.0 + 1, town.at.1);
        assert_eq!(overlay.landmark_near(whole, beside), Some(town));
        let zoomed = Window::around(atlas.size, town.at);
        assert_eq!(
            overlay.landmark_near(zoomed, (town.at.0 + 2, town.at.1)),
            None
        );
        let far = (0..atlas.size)
            .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
            .find(|&c| {
                overlay.landmark_near(whole, c).is_none()
                    && overlay.owner[(c.1 * atlas.size + c.0) as usize].is_some()
            })
            .expect("some claimed land holds no landmark");
        let line = overlay.hover_line(whole, far);
        assert!(
            line.starts_with("Realm of ") || line.starts_with("Warrens of "),
            "{line}"
        );
        assert_eq!(overlay.hover_line(whole, (0, 0)), "");
    }

    #[test]
    fn each_town_owns_its_region_and_each_realm_has_a_colour_of_its_own() {
        for (atlas, overlay) in worlds() {
            for s in &atlas.settlements {
                assert_eq!(
                    overlay.owner[(s.y * atlas.size + s.x) as usize],
                    Some(s.faction)
                );
            }
        }
        let mut seen = PALETTE.to_vec();
        seen.dedup();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), PALETTE.len());
        assert!(PALETTE.len() >= sim::MAX_FACTIONS);
        assert_ne!(faction_color(0), faction_color(1));
    }

    #[test]
    fn every_town_has_the_quickest_road_to_its_seat_at_the_route_cost() {
        let mut roads_seen = 0;
        for (atlas, overlay) in worlds() {
            let map = WorldMap::new(&atlas, (0, 0));
            for faction in &atlas.factions {
                let Some((&seat, rest)) = faction.towns.split_first() else {
                    continue;
                };
                let seat = &atlas.settlements[usize::from(seat)];
                for &t in rest {
                    let town = &atlas.settlements[usize::from(t)];
                    let (from, to) = ((town.x, town.y), (seat.x, seat.y));
                    let road = overlay
                        .roads
                        .iter()
                        .find(|r| r.cells.first() == Some(&from) && r.cells.last() == Some(&to));
                    match map.travel_days(from, to) {
                        Some(days) => {
                            let road = road.expect("a road where a way exists");
                            let paid: u32 = road.cells[1..]
                                .iter()
                                .map(|&(x, y)| u32::from(map.crossing(x, y)))
                                .sum();
                            assert_eq!(paid, days);
                            assert!(
                                road.cells.windows(2).all(|p| p[0].0.abs_diff(p[1].0) <= 1
                                    && p[0].1.abs_diff(p[1].1) <= 1)
                            );
                            roads_seen += 1;
                        }
                        None => assert!(road.is_none(), "no road across water"),
                    }
                }
            }
        }
        assert!(roads_seen > 0);
    }

    #[test]
    fn seats_of_neighbouring_realms_are_joined_and_distant_ones_are_not_forced() {
        let mut joined = 0;
        for (atlas, overlay) in worlds() {
            let seat = |f: usize| {
                let s = &atlas.settlements[usize::from(atlas.factions[f].towns[0])];
                (s.x, s.y)
            };
            let size = atlas.size;
            for a in 0..atlas.factions.len() {
                for b in a + 1..atlas.factions.len() {
                    let touch = (0..size)
                        .flat_map(|y| (0..size).map(move |x| (x, y)))
                        .any(|c| {
                            overlay.owner[(c.1 * size + c.0) as usize] == Some(a as u16)
                                && around(size, c).any(|n| {
                                    overlay.owner[(n.1 * size + n.0) as usize] == Some(b as u16)
                                })
                        });
                    let road = overlay.roads.iter().any(|r| {
                        r.cells.first() == Some(&seat(a)) && r.cells.last() == Some(&seat(b))
                    });
                    let way = WorldMap::new(&atlas, (0, 0))
                        .route(seat(a), seat(b))
                        .is_some();
                    assert_eq!(road, touch && way);
                    joined += usize::from(road);
                }
            }
        }
        assert!(joined > 0);
    }

    #[test]
    fn the_picture_paints_roads_over_tinted_ground() {
        let (atlas, overlay) = worlds().find(|(_, o)| !o.roads.is_empty()).unwrap();
        let whole = Window::whole(atlas.size);
        let pixels = overlay.paint(whole, 4);
        assert_eq!(pixels.len(), (atlas.size * 4 * atlas.size * 4 * 4) as usize);
        let at = |(x, y): (u32, u32)| {
            let i = (((y * 4 + 2) * atlas.size * 4 + x * 4 + 2) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let road = &overlay.roads[0];
        assert!(road.cells.iter().all(|&c| at(c) == ROAD));
        let owned = (0..atlas.size)
            .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
            .find(|&c| {
                overlay.owner_at(c).is_some()
                    && !road.cells.contains(&c)
                    && overlay.roads.iter().all(|r| !r.cells.contains(&c))
            })
            .unwrap();
        let bare = [
            overlay.base[((owned.1 * atlas.size + owned.0) * 4) as usize],
            overlay.base[((owned.1 * atlas.size + owned.0) * 4) as usize + 1],
            overlay.base[((owned.1 * atlas.size + owned.0) * 4) as usize + 2],
        ];
        assert_ne!(at(owned), bare, "claimed land is tinted");
        let sea = (0, 0);
        assert!(overlay.owner_at(sea).is_none());
        assert_eq!(at(sea), [overlay.base[0], overlay.base[1], overlay.base[2]]);
    }

    #[test]
    fn the_zoomed_window_holds_its_region_and_stays_on_the_map() {
        let size = 65;
        let w = Window::around(size, (30, 30));
        assert_eq!((w.span, w.x0, w.y0), (ZOOM_SPAN, 18, 18));
        assert!(
            w.contains((30, 30))
                && w.contains((18, 42))
                && !w.contains((17, 30))
                && !w.contains((43, 30))
        );
        assert_eq!(
            Window::around(size, (0, 64)),
            Window {
                x0: 0,
                y0: 40,
                span: ZOOM_SPAN
            }
        );
        assert_eq!(Window::around(size, (64, 0)).x0, 40);
        assert_eq!(Window::whole(size).cell(Vec2::new(0.0, 0.999)), (0, 64));
        assert_eq!(w.cell(Vec2::new(0.5, 0.5)), (30, 30));
        assert_eq!(w.cell(Vec2::new(0.0, 0.0)), (18, 18));
        let c = w.centre_px((18, 18));
        assert_eq!(c, Vec2::splat(w.cell_px() / 2.0));
        assert_eq!(pixels_per_region(Window::whole(257)), 2);
        assert_eq!(pixels_per_region(w), 21);
    }

    #[test]
    fn a_realm_border_is_tinted_harder_than_its_inside() {
        let (atlas, overlay) = worlds().next().unwrap();
        let size = atlas.size;
        let blend = |cell: (u32, u32), share: f32| {
            let at = ((cell.1 * size + cell.0) * 4) as usize;
            let tint = faction_color(overlay.owner_at(cell).unwrap());
            [0, 1, 2].map(|c| {
                (f32::from(overlay.base[at + c]) * (1.0 - share) + f32::from(tint[c]) * share) as u8
            })
        };
        let (mut edge, mut inside) = (0, 0);
        for cell in (0..size).flat_map(|y| (0..size).map(move |x| (x, y))) {
            let Some(f) = overlay.owner_at(cell) else {
                continue;
            };
            let on_edge = around(size, cell)
                .filter(|n| n.0 == cell.0 || n.1 == cell.1)
                .any(|n| overlay.owner_at(n) != Some(f));
            let share = if on_edge { BORDER_TINT } else { TINT };
            assert_eq!(overlay.cell_colour(cell), blend(cell, share));
            if on_edge { edge += 1 } else { inside += 1 }
        }
        assert!(edge > 0 && inside > 0);
    }
}
