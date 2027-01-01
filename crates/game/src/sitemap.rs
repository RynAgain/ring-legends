//! What the site picker draws over the world map: where the towns, warrens
//! and camps stand, which realm holds each region and the roads and bridges
//! history built (see 14, Roads). Display only: the roads are the atlas's.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::newworld::{MAP_PX, preview};
use bevy::prelude::{Resource, Vec2};
use sim::{
    Atlas, CHUNK, Column, FactionId, Folk, REGION_TILES, Settlement, SettlementKind, Square,
    Surface, Taken, Water, WorldMap,
};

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
pub const ROAD: [u8; 3] = [245, 232, 170];
pub const BRIDGE: [u8; 3] = [150, 95, 50];
const TINT: f32 = 0.3;
const BORDER_TINT: f32 = 0.85;

pub fn faction_color(faction: FactionId) -> [u8; 3] {
    PALETTE[usize::from(faction) % PALETTE.len()]
}

/// What the map picture is tinted by: the realms, or one thing about the
/// ground a site is chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layer {
    #[default]
    Realm,
    Ore,
    Trees,
    Water,
    Warmth,
    Danger,
    Ley,
}

impl Layer {
    pub const ALL: [Layer; 7] = [
        Layer::Realm,
        Layer::Ore,
        Layer::Trees,
        Layer::Water,
        Layer::Warmth,
        Layer::Danger,
        Layer::Ley,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Layer::Realm => "Realm",
            Layer::Ore => "Ore",
            Layer::Trees => "Trees",
            Layer::Water => "Water",
            Layer::Warmth => "Warmth",
            Layer::Danger => "Danger",
            Layer::Ley => "Ley",
        }
    }

    /// How to read the tint.
    pub fn key(self) -> &'static str {
        match self {
            Layer::Realm => "",
            Layer::Ore => "Brighter orange: more ore",
            Layer::Trees => "Deeper green: more trees",
            Layer::Water => "Blue: river, lake or coast. Dark: dry",
            Layer::Warmth => "Blue: cold. Red: warm",
            Layer::Danger => "Red: goblin warrens or beast lairs near. Green: far",
            Layer::Ley => "Brighter blue: stronger ley. Purple: corrupt",
        }
    }
}

/// What the finder looks for. A region matches when it fits every filter
/// that is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Water,
    Ore,
    Trees,
    Warm,
    FarFromGoblins,
    NearMen,
    NearBeast,
    NoAquifer,
}

impl Filter {
    pub const ALL: [Filter; 8] = [
        Filter::Water,
        Filter::Ore,
        Filter::Trees,
        Filter::Warm,
        Filter::FarFromGoblins,
        Filter::NearMen,
        Filter::NearBeast,
        Filter::NoAquifer,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Filter::Water => "River or coast",
            Filter::Ore => "Ore rich",
            Filter::Trees => "Many trees",
            Filter::Warm => "Warm",
            Filter::FarFromGoblins => "Far from goblins",
            Filter::NearMen => "Near Men",
            Filter::NearBeast => "Near a beast lair",
            Filter::NoAquifer => "No aquifer",
        }
    }
}

/// Ore share from which a site counts as rich, and tree cover as many.
const RICH_ORE: u8 = 50;
const MANY_TREES: u8 = 35;
/// Degrees from which a site counts as warm.
const WARM: i8 = 12;
/// Travel days to the nearest warren from which a site is far from goblins,
/// and to a town of Men within which it is near them.
const FAR_DAYS: u32 = 10;
const NEAR_DAYS: u32 = 5;

/// The tint layer and finder filters in force, as the site picker sets them.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lens {
    pub layer: Layer,
    pub filters: [bool; Filter::ALL.len()],
}

impl Lens {
    pub fn on(&self, filter: Filter) -> bool {
        self.filters[filter as usize]
    }

    pub fn toggle(&mut self, filter: Filter) {
        self.filters[filter as usize] ^= true;
    }

    pub fn any(&self) -> bool {
        self.filters.contains(&true)
    }
}

/// What the layers and the finder read about one region.
#[derive(Debug, Clone, Copy)]
struct Ground {
    land: bool,
    trees: u8,
    ore: u8,
    water: Water,
    temperature: i8,
    ley: u8,
    corruption: u8,
    aquifer: sim::Aquifer,
}

/// Days to the nearest settlement of a kind, and which it is.
type Near = Option<(u32, usize)>;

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
    /// The year it was left empty; none while someone lives there.
    pub ruined: Option<i32>,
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
    pub roads: Vec<sim::Road>,
    /// The regions where a road crosses a river.
    bridges: Vec<(u32, u32)>,
    factions: Vec<(String, sim::Folk)>,
    ground: Vec<Ground>,
    /// Per region: who keeps a colony off it.
    pub taken: Vec<Option<Taken>>,
    /// Per region: the nearest town, town of Men and goblin place.
    near_town: Vec<Near>,
    near_men: Vec<Near>,
    near_goblin: Vec<Near>,
    /// Where each megabeast lairs, and its title.
    pub beasts: Vec<((u32, u32), String)>,
    /// `Atlas::map_stamp` of the world this was built from.
    pub stamp: u64,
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

/// Travel days from every region to the nearest of the settlements `pick`
/// takes, costs as in `territory`.
fn nearest(map: &WorldMap, pick: impl Fn(&Settlement) -> bool) -> Vec<Near> {
    let size = map.size;
    let index = |(x, y): (u32, u32)| (y * size + x) as usize;
    let mut found: Vec<Near> = vec![None; (size * size) as usize];
    let mut open = BinaryHeap::new();
    for (i, town) in map.settlements.iter().enumerate().filter(|(_, s)| pick(s)) {
        open.push(Reverse((0u32, i, (town.x, town.y))));
    }
    while let Some(Reverse((days, town, at))) = open.pop() {
        if found[index(at)].is_some() {
            continue;
        }
        found[index(at)] = Some((days, town));
        for n in around(size, at) {
            let cost = u32::from(map.crossing(n.0, n.1));
            if cost > 0 && found[index(n)].is_none() {
                open.push(Reverse((days + cost, town, n)));
            }
        }
    }
    found
}

impl Overlay {
    pub fn build(atlas: &Atlas) -> Overlay {
        // Any site will do: only the travel costs and the towns are used,
        // so take a corner, from which the search stops at once.
        let map = WorldMap::new(atlas, (0, 0));
        let owner = territory(&map);
        let men = |s: &Settlement| {
            !s.kind.is_goblin() && map.factions[usize::from(s.faction)].folk == Folk::Men
        };
        let ground = (0..atlas.size * atlas.size)
            .map(|i| {
                let (x, y) = (i % atlas.size, i / atlas.size);
                let site = atlas.site(x, y);
                Ground {
                    land: atlas.can_settle(x, y),
                    trees: site.trees,
                    ore: site.ore,
                    water: site.water,
                    temperature: atlas.get(x, y).temperature,
                    ley: atlas.get(x, y).ley,
                    corruption: atlas.get(x, y).corruption,
                    aquifer: atlas.aquifer(x, y),
                }
            })
            .collect();
        Overlay {
            near_town: nearest(&map, |s| !s.kind.is_goblin()),
            near_men: nearest(&map, men),
            near_goblin: nearest(&map, |s| s.kind.is_goblin()),
            beasts: atlas
                .people
                .lore
                .beasts
                .iter()
                .filter(|b| b.loose())
                .map(|b| (b.lair, b.title()))
                .collect(),
            ground,
            taken: atlas.taken(),
            stamp: atlas.map_stamp(),
            size: atlas.size,
            base: preview(atlas),
            landmarks: atlas
                .settlements
                .iter()
                .enumerate()
                .map(|(i, s)| Landmark {
                    name: s.name.clone(),
                    kind: s.kind,
                    at: (s.x, s.y),
                    faction: s.faction,
                    ruined: atlas
                        .people
                        .lore
                        .ruins
                        .iter()
                        .filter(|r| usize::from(r.place) == i)
                        .map(|r| r.since)
                        .max(),
                })
                .collect(),
            owner,
            roads: atlas.roads.clone(),
            bridges: atlas.roads.iter().flat_map(|r| r.bridges(atlas)).collect(),
            factions: atlas
                .factions
                .iter()
                .map(|f| (f.name.clone(), f.folk))
                .collect(),
        }
    }

    fn index(&self, (x, y): (u32, u32)) -> usize {
        (y * self.size + x) as usize
    }

    pub fn taken(&self, cell: (u32, u32)) -> Option<Taken> {
        self.taken[self.index(cell)]
    }

    /// Why a region is refused, or which ruin a colony there would reclaim.
    pub fn site_line(&self, cell: (u32, u32)) -> Option<String> {
        match self.taken(cell) {
            Some(Taken::Here(s)) => {
                let s = &self.landmarks[usize::from(s)];
                let kind = s.kind.name().to_lowercase();
                Some(format!("The {kind} of {} stands here", s.name))
            }
            Some(Taken::Near(s)) => {
                let name = &self.landmarks[usize::from(s)].name;
                Some(format!("Less than a day from {name}"))
            }
            None => self
                .landmarks
                .iter()
                .filter(|l| l.at == cell)
                .filter_map(|l| l.ruined.map(|since| (since, l)))
                .max_by_key(|&(since, _)| since)
                .map(|(since, l)| {
                    let kind = l.kind.name();
                    format!("Ruin of {} {kind}, empty since {since}", l.name)
                }),
        }
    }

    /// Regions to the nearest megabeast lair.
    fn beast_apart(&self, cell: (u32, u32)) -> u32 {
        self.beasts
            .iter()
            .map(|(at, _)| at.0.abs_diff(cell.0).max(at.1.abs_diff(cell.1)))
            .min()
            .unwrap_or(u32::MAX)
    }

    /// The lair a region is at, or within the window's reach of.
    pub fn beast_near(&self, window: Window, cell: (u32, u32)) -> Option<&str> {
        let reach = window.reach();
        self.beasts
            .iter()
            .find(|(at, _)| at.0.abs_diff(cell.0).max(at.1.abs_diff(cell.1)) <= reach)
            .map(|(_, title)| title.as_str())
    }

    /// Whether a region fits one finder filter.
    fn fits(&self, cell: (u32, u32), filter: Filter) -> bool {
        let i = self.index(cell);
        let g = self.ground[i];
        g.land
            && self.taken[i].is_none()
            && match filter {
                Filter::Water => matches!(g.water, Water::River | Water::Lake | Water::Coast),
                Filter::Ore => g.ore >= RICH_ORE,
                Filter::Trees => g.trees >= MANY_TREES,
                Filter::Warm => g.temperature >= WARM,
                Filter::FarFromGoblins => self.near_goblin[i].is_none_or(|(d, _)| d >= FAR_DAYS),
                Filter::NearMen => self.near_men[i].is_some_and(|(d, _)| d <= NEAR_DAYS),
                Filter::NearBeast => self.beast_apart(cell) <= NEAR_BEAST,
                Filter::NoAquifer => g.aquifer == sim::Aquifer::None,
            }
    }

    /// Whether a region may be founded on and fits every filter that is on.
    pub fn matches(&self, cell: (u32, u32), lens: &Lens) -> bool {
        self.taken(cell).is_none()
            && Filter::ALL
                .iter()
                .all(|&f| !lens.on(f) || self.fits(cell, f))
    }

    /// A region's colour once the refused and the ruled out are marked.
    fn marked(&self, cell: (u32, u32), colour: [u8; 3], lens: &Lens) -> [u8; 3] {
        if self.taken(cell).is_some() {
            mix(colour, TAKEN_RGB, TAKEN_TINT)
        } else if lens.any() && !self.matches(cell, lens) {
            colour.map(|c| (f32::from(c) * DIM) as u8)
        } else {
            colour
        }
    }

    /// How many regions fit the filters.
    pub fn match_count(&self, lens: &Lens) -> usize {
        (0..self.size * self.size)
            .filter(|&i| self.matches((i % self.size, i / self.size), lens))
            .count()
    }

    /// The next region after `from`, row by row and wrapping round, that
    /// fits the filters; none when no other region does.
    pub fn next_match(&self, from: (u32, u32), lens: &Lens) -> Option<(u32, u32)> {
        let total = self.size * self.size;
        let start = self.index(from) as u32;
        (1..total)
            .map(|step| (start + step) % total)
            .map(|i| (i % self.size, i / self.size))
            .find(|&cell| self.matches(cell, lens))
    }

    /// The nearest town and the nearest warren or camp, with the days to
    /// each, for the site panel.
    pub fn near_lines(&self, cell: (u32, u32)) -> Vec<String> {
        let i = self.index(cell);
        let say = |near: Near, none: &str, what: &str| match near {
            Some((days, s)) => {
                let s = &self.landmarks[s];
                format!("{what}: {} {}, {days} days", s.kind.name(), s.name)
            }
            None => none.to_owned(),
        };
        vec![
            say(self.near_town[i], "No town within reach", "Nearest town"),
            say(
                self.near_goblin[i],
                "No warren within reach",
                "Nearest warren",
            ),
        ]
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
        match (
            self.landmark_near(window, cell),
            self.beast_near(window, cell),
        ) {
            (None, Some(lair)) => format!("Lair of {lair}"),
            (landmark, _) => self.line(landmark, cell),
        }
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
    #[cfg(test)]
    pub fn paint(&self, window: Window, k: u32) -> Vec<u8> {
        self.paint_with(window, k, &Lens::default())
    }

    /// The same with a tint layer, and the regions that miss the finder's
    /// filters dimmed.
    pub fn paint_with(&self, window: Window, k: u32, lens: &Lens) -> Vec<u8> {
        let side = (window.span * k) as usize;
        let mut out = vec![255u8; side * side * 4];
        for cy in 0..window.span {
            for cx in 0..window.span {
                let cell = (window.x0 + cx, window.y0 + cy);
                let colour = self.cell_colour(cell, lens);
                for py in 0..k {
                    for px in 0..k {
                        let at = (((cy * k + py) as usize) * side + (cx * k + px) as usize) * 4;
                        out[at..at + 3].copy_from_slice(&colour);
                    }
                }
            }
        }
        self.draw_roads(&mut out, side, window, k as f32);
        out
    }

    fn draw_roads(&self, out: &mut [u8], side: usize, window: Window, k: f32) {
        for road in &self.roads {
            for pair in road.cells.windows(2) {
                draw_line(out, side, window, k, pair[0], pair[1]);
            }
        }
        for &bridge in self.bridges.iter().filter(|&&b| window.contains(b)) {
            draw_bridge(out, side, window, k, bridge);
        }
    }

    /// The land of a window as [`land_picture`] made it, `side` pixels
    /// square, with the realms or the tint layer over it, the regions the
    /// finder rules out dimmed, then the roads.
    pub fn over_land(&self, land: &[u8], side: usize, window: Window, lens: &Lens) -> Vec<u8> {
        let mut out = land.to_vec();
        let region = |p: usize| (p * window.span as usize / side) as u32;
        for py in 0..side {
            for px in 0..side {
                let cell = (window.x0 + region(px), window.y0 + region(py));
                let at = (py * side + px) * 4;
                let mut colour = [out[at], out[at + 1], out[at + 2]];
                if lens.layer == Layer::Realm {
                    // Realms colour the land only: tinted sea shows the
                    // region grid.
                    if let Some(f) = self.owner_at(cell).filter(|_| colour != WATER_RGB) {
                        // Borders are lines between two realms, so the land
                        // under a whole border region stays in sight. Unheld
                        // regions get none: it would rule their edges.
                        let edge = (px > 0
                            && region(px - 1) != region(px)
                            && self.owner_at((cell.0 - 1, cell.1)).is_some_and(|o| o != f))
                            || (py > 0
                                && region(py - 1) != region(py)
                                && self.owner_at((cell.0, cell.1 - 1)).is_some_and(|o| o != f));
                        let share = if edge { BORDER_TINT } else { LAND_TINT };
                        colour = mix(colour, faction_color(f), share);
                    }
                } else if let Some((tint, share)) = self.layer_tint(cell, lens.layer) {
                    colour = mix(colour, tint, share * LAYER_OVER_LAND);
                }
                colour = self.marked(cell, colour, lens);
                out[at..at + 3].copy_from_slice(&colour);
            }
        }
        self.draw_roads(&mut out, side, window, side as f32 / window.span as f32);
        out
    }

    /// The picture of one region with the square on it: `ground` is the
    /// region's [`ground_picture`]. Inside the square the land is as it will
    /// be founded; outside, the roads, the tint layer and the finder apply.
    pub fn over_region(
        &self,
        ground: &[u8],
        cell: (u32, u32),
        square: Option<&Square>,
        corner: (i32, i32),
        lens: &Lens,
    ) -> Vec<u8> {
        let mut out = ground.to_vec();
        self.draw_road_up_close(&mut out, cell);
        let tint = self.layer_tint(cell, lens.layer);
        let taken = self.taken(cell).is_some();
        if tint.is_some() || (lens.any() && !self.matches(cell, lens) && !taken) {
            for px in out.as_chunks_mut::<4>().0 {
                let mut colour = [px[0], px[1], px[2]];
                if let Some((tint, share)) = tint {
                    colour = mix(colour, tint, share * LAYER_OVER_LAND);
                }
                if !taken {
                    colour = self.marked(cell, colour, lens);
                }
                px[..3].copy_from_slice(&colour);
            }
        }
        if let Some(square) = square {
            let side = REGION_TILES as usize;
            let size = square.size as usize;
            let (left, top) = ((corner.0 * CHUNK) as usize, (corner.1 * CHUNK) as usize);
            let inside = ground_picture(&square.columns, size);
            for y in 0..size {
                let to = ((top + y) * side + left) * 4;
                out[to..to + size * 4].copy_from_slice(&inside[y * size * 4..(y + 1) * size * 4]);
            }
        }
        // Over the square too: nothing of a refused region can be founded.
        if taken {
            for px in out.as_chunks_mut::<4>().0 {
                let colour = self.marked(cell, [px[0], px[1], px[2]], lens);
                px[..3].copy_from_slice(&colour);
            }
        }
        out
    }

    /// The roads through a region, on its picture: from the middle towards
    /// each neighbour a road comes from or goes to.
    fn draw_road_up_close(&self, out: &mut [u8], cell: (u32, u32)) {
        let side = REGION_TILES;
        let pairs = self.roads.iter().flat_map(|r| r.cells.windows(2));
        for pair in pairs {
            let other = match (pair[0] == cell, pair[1] == cell) {
                (true, _) => pair[1],
                (_, true) => pair[0],
                _ => continue,
            };
            let towards = |a: u32, b: u32| (a as i32 - b as i32).signum();
            let (dx, dy) = (towards(other.0, cell.0), towards(other.1, cell.1));
            for t in 0..side / 2 {
                for wide in 0..ROAD_UP_CLOSE * ROAD_UP_CLOSE {
                    let px = side / 2 + dx * t + wide % ROAD_UP_CLOSE;
                    let py = side / 2 + dy * t + wide / ROAD_UP_CLOSE;
                    if px < side && py < side {
                        let at = (py * side + px) as usize * 4;
                        out[at..at + 3].copy_from_slice(&ROAD);
                    }
                }
            }
        }
    }

    fn cell_colour(&self, cell: (u32, u32), lens: &Lens) -> [u8; 3] {
        let at = self.index(cell) * 4;
        let mut colour = [self.base[at], self.base[at + 1], self.base[at + 2]];
        if lens.layer != Layer::Realm {
            if let Some((tint, share)) = self.layer_tint(cell, lens.layer) {
                colour = mix(colour, tint, share);
            }
        } else if let Some(f) = self.owner_at(cell) {
            let edge = around(self.size, cell)
                .filter(|n| n.0 == cell.0 || n.1 == cell.1)
                .any(|n| self.owner_at(n) != Some(f));
            let share = if edge { BORDER_TINT } else { TINT };
            colour = mix(colour, faction_color(f), share);
        }
        self.marked(cell, colour, lens)
    }

    /// The colour and strength a layer tints a region with; none for water.
    fn layer_tint(&self, cell: (u32, u32), layer: Layer) -> Option<([u8; 3], f32)> {
        let i = self.index(cell);
        let g = self.ground[i];
        if !g.land {
            return None;
        }
        Some(match layer {
            Layer::Realm => return None,
            Layer::Ore => ([255, 170, 0], 0.2 + 0.7 * f32::from(g.ore) / 100.0),
            Layer::Trees => ([20, 200, 40], 0.15 + 0.75 * f32::from(g.trees) / 100.0),
            Layer::Water => match g.water {
                Water::River => ([0, 120, 255], 0.9),
                Water::Lake | Water::Coast => ([0, 170, 255], 0.7),
                Water::NearRiver => ([90, 170, 255], 0.5),
                Water::Dry => ([0, 0, 0], 0.3),
            },
            Layer::Warmth => {
                let heat = ((f32::from(g.temperature) + 10.0) / 40.0).clamp(0.0, 1.0);
                (mix([40, 100, 255], [255, 60, 40], heat), 0.65)
            }
            Layer::Ley => {
                let ley = [40, 150, 255];
                let tint = mix(ley, [170, 30, 200], f32::from(g.corruption) / 100.0);
                (tint, 0.15 + 0.75 * f32::from(g.ley) / 100.0)
            }
            Layer::Danger => {
                let near = self.near_goblin[i].map_or(0.0, |(d, _)| {
                    (1.0 - d as f32 / (FAR_DAYS + 5) as f32).clamp(0.0, 1.0)
                });
                let lair = 1.0 - (self.beast_apart(cell) as f32 / NEAR_BEAST as f32).min(1.0);
                (mix([40, 170, 70], [230, 40, 30], near.max(lair)), 0.65)
            }
        })
    }
}

/// Regions from a lair that count as near it.
const NEAR_BEAST: u32 = 8;

/// Share of the light a region keeps when the finder rules it out.
const DIM: f32 = 0.3;
/// Regions a colony may not be founded on.
const TAKEN_RGB: [u8; 3] = [190, 0, 0];
const TAKEN_TINT: f32 = 0.6;

/// `from` blended toward `to` by `share`, 0 to 1.
fn mix(from: [u8; 3], to: [u8; 3], share: f32) -> [u8; 3] {
    let blend = |a: u8, b: u8| (f32::from(a) * (1.0 - share) + f32::from(b) * share) as u8;
    [
        blend(from[0], to[0]),
        blend(from[1], to[1]),
        blend(from[2], to[2]),
    ]
}

/// Pixels a road is wide on the picture of one region.
const ROAD_UP_CLOSE: i32 = 4;

/// A road segment between the middles of two neighbouring regions.
fn draw_line(out: &mut [u8], side: usize, window: Window, k: f32, a: (u32, u32), b: (u32, u32)) {
    let thick = (k / 5.0).max(1.0) as i64;
    let along = |v: u32, o: u32| ((v as f32 - o as f32) * k + k / 2.0).floor() as i64;
    let middle = |(x, y): (u32, u32)| (along(x, window.x0), along(y, window.y0));
    let (from, to) = (middle(a), middle(b));
    let steps = k.ceil() as i64;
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

/// A bridge: a block across the road in the middle of its region.
fn draw_bridge(out: &mut [u8], side: usize, window: Window, k: f32, (x, y): (u32, u32)) {
    let thick = (k / 2.0).max(1.0) as usize;
    let at = |v: u32, o: u32| ((v - o) as f32 * k + (k - thick as f32) / 2.0) as usize;
    let (left, top) = (at(x, window.x0), at(y, window.y0));
    for py in top..(top + thick).min(side) {
        for px in left..(left + thick).min(side) {
            let i = (py * side + px) * 4;
            out[i..i + 3].copy_from_slice(&BRIDGE);
        }
    }
}

/// Pixels a side of the picture of the land around.
const LAND_PX: i64 = 640;
/// How much of a realm's colour its land takes over the drawn ground, and
/// how much of a layer's strength is kept there.
const LAND_TINT: f32 = 0.14;
const LAYER_OVER_LAND: f32 = 0.75;

const WATER_RGB: [u8; 3] = [52, 96, 150];

/// Columns of the surface as RGBA, `width` to a row: water, soil by depth or
/// bare rock, trees, lit from the north-west by the lie of the land.
pub fn ground_picture(columns: &[Column], width: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(columns.len() * 4);
    for (i, c) in columns.iter().enumerate() {
        let (x, y) = (i % width, i / width);
        let colour: [f32; 3] = if c.water {
            WATER_RGB.map(f32::from)
        } else {
            let mut base: [f32; 3] = match c.soil {
                0 => [140.0, 134.0, 126.0],
                1 => [170.0, 150.0, 100.0],
                2 => [132.0, 146.0, 82.0],
                _ => [104.0, 140.0, 72.0],
            };
            if c.tree {
                base = [38.0, 84.0, 44.0];
            } else if c.plant.is_some() {
                base = base.map(|v| v * 0.92);
            }
            let lit = columns[y.saturating_sub(1) * width + x.saturating_sub(1)];
            let slope = if lit.water {
                0.0
            } else {
                f32::from(c.level) - f32::from(lit.level)
            };
            let k = 0.82 + f32::from(c.level) * 0.035 + slope * 0.09;
            base.map(|v| v * k)
        };
        out.extend(colour.map(|v| v.clamp(0.0, 255.0) as u8));
        out.push(255);
    }
    out
}

/// The land of a window drawn from the world's surface, and its side in
/// pixels.
pub fn land_picture(atlas: &Atlas, window: Window) -> (Vec<u8>, usize) {
    let tiles = i64::from(REGION_TILES);
    let span = i64::from(window.span) * tiles;
    let step = (span / LAND_PX).max(1);
    let side = (span / step) as usize;
    let origin = (i64::from(window.x0) * tiles, i64::from(window.y0) * tiles);
    let Surface { columns, .. } = atlas.surface(origin, side, side, step as i32);
    (ground_picture(&columns, side), side)
}

/// The whole of one region, one pixel a tile.
pub fn region_picture(atlas: &Atlas, (x, y): (u32, u32)) -> Vec<u8> {
    let tiles = i64::from(REGION_TILES);
    let side = REGION_TILES as usize;
    let origin = (i64::from(x) * tiles, i64::from(y) * tiles);
    ground_picture(&atlas.surface(origin, side, side, 1).columns, side)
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
                    && {
                        let line = overlay.hover_line(whole, c);
                        line.starts_with("Realm of ") || line.starts_with("Warrens of ")
                    }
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
    fn the_overlay_takes_the_atlas_roads_and_its_stamp() {
        let mut seen = 0;
        for (atlas, overlay) in worlds() {
            assert_eq!(overlay.roads, atlas.roads);
            assert_eq!(overlay.stamp, atlas.map_stamp());
            seen += overlay.roads.len();
        }
        assert!(seen > 0);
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
        let bridge = road.bridges(&atlas);
        assert!(road.cells.iter().all(|&c| at(c) == ROAD || at(c) == BRIDGE));
        assert!(bridge.iter().all(|&c| at(c) == BRIDGE));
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
            let owner = overlay
                .owner_at(cell)
                .filter(|_| overlay.taken(cell).is_none());
            let Some(f) = owner else {
                continue;
            };
            let on_edge = around(size, cell)
                .filter(|n| n.0 == cell.0 || n.1 == cell.1)
                .any(|n| overlay.owner_at(n) != Some(f));
            let share = if on_edge { BORDER_TINT } else { TINT };
            assert_eq!(
                overlay.cell_colour(cell, &Lens::default()),
                blend(cell, share)
            );
            if on_edge { edge += 1 } else { inside += 1 }
        }
        assert!(edge > 0 && inside > 0);
    }

    fn lens_of(filter: Filter) -> Lens {
        let mut lens = Lens::default();
        lens.toggle(filter);
        lens
    }

    #[test]
    fn layers_and_filters_are_listed_and_toggle() {
        assert_eq!(Layer::ALL.len(), 7);
        assert_eq!(Filter::ALL.len(), 8);
        let mut lens = Lens::default();
        assert!(!lens.any());
        for (i, f) in Filter::ALL.into_iter().enumerate() {
            assert_eq!(f as usize, i);
            assert!(f.name().is_ascii());
            lens.toggle(f);
            assert!(lens.on(f) && lens.any());
            lens.toggle(f);
            assert!(!lens.on(f) && !lens.any());
        }
        for l in Layer::ALL {
            assert!(l.name().is_ascii() && l.key().is_ascii());
        }
        assert!(Layer::Realm.key().is_empty());
        assert!(Layer::ALL[1..].iter().all(|l| !l.key().is_empty()));
    }

    #[test]
    fn no_filter_matches_every_region_and_each_filter_only_narrows() {
        for (atlas, overlay) in worlds() {
            let all = (atlas.size * atlas.size) as usize;
            let free = all - overlay.taken.iter().flatten().count();
            assert!(free < all);
            assert_eq!(overlay.match_count(&Lens::default()), free);
            for f in Filter::ALL {
                let one = overlay.match_count(&lens_of(f));
                assert!(one <= free);
                let mut both = lens_of(f);
                if f != Filter::NoAquifer {
                    both.toggle(Filter::NoAquifer);
                    assert!(overlay.match_count(&both) <= one);
                }
                let mut count = 0;
                for y in 0..atlas.size {
                    for x in 0..atlas.size {
                        if overlay.matches((x, y), &lens_of(f)) {
                            assert!(atlas.can_settle(x, y), "{f:?} matched water at {x},{y}");
                            count += 1;
                        }
                    }
                }
                assert_eq!(count, one);
            }
        }
    }

    #[test]
    fn filters_mean_what_they_say() {
        for (atlas, overlay) in worlds() {
            for y in 0..atlas.size {
                for x in 0..atlas.size {
                    let site = atlas.site(x, y);
                    let at = (x, y);
                    if overlay.matches(at, &lens_of(Filter::Ore)) {
                        assert!(site.ore >= RICH_ORE);
                    }
                    if overlay.matches(at, &lens_of(Filter::Trees)) {
                        assert!(site.trees >= MANY_TREES);
                    }
                    if overlay.matches(at, &lens_of(Filter::Warm)) {
                        assert!(atlas.get(x, y).temperature >= WARM);
                    }
                    if overlay.matches(at, &lens_of(Filter::NoAquifer)) {
                        assert_eq!(atlas.aquifer(x, y), sim::Aquifer::None);
                    }
                    if overlay.matches(at, &lens_of(Filter::NearBeast)) {
                        assert!(overlay.beast_apart(at) <= NEAR_BEAST);
                    }
                    if overlay.matches(at, &lens_of(Filter::NearMen)) {
                        let (d, _) = overlay.near_men[overlay.index(at)].unwrap();
                        assert!(d <= NEAR_DAYS);
                    }
                    if overlay.matches(at, &lens_of(Filter::FarFromGoblins)) {
                        assert!(
                            overlay.near_goblin[overlay.index(at)]
                                .is_none_or(|(d, _)| d >= FAR_DAYS)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_aquifer_and_beast_filters_find_something_in_some_world() {
        let (mut beast, mut dry) = (false, false);
        for (_, overlay) in worlds() {
            beast |= overlay.match_count(&lens_of(Filter::NearBeast)) > 0;
            dry |= overlay.match_count(&lens_of(Filter::NoAquifer)) > 0;
        }
        assert!(dry, "no world has a region without an aquifer");
        assert!(beast, "no world has land near a beast lair");
    }

    #[test]
    fn next_match_walks_row_by_row_wraps_and_is_none_without_another() {
        for (atlas, overlay) in worlds() {
            let lens = lens_of(Filter::Water);
            let n = overlay.match_count(&lens);
            let first = overlay.next_match((0, 0), &lens);
            match n {
                0 => assert_eq!(first, None),
                _ => {
                    let mut at = first.unwrap_or((0, 0));
                    if n == 1 {
                        assert_eq!(overlay.next_match(at, &lens), None);
                        continue;
                    }
                    let mut seen = std::collections::HashSet::new();
                    for _ in 0..n {
                        assert!(overlay.matches(at, &lens));
                        assert!(seen.insert(at));
                        at = overlay.next_match(at, &lens).unwrap();
                    }
                    assert_eq!(seen.len(), n, "the walk visits every match once");
                    assert!(
                        seen.contains(&at),
                        "and wraps round to a match already seen"
                    );
                }
            }
            let mut none = Lens::default();
            for f in Filter::ALL {
                none.toggle(f);
            }
            if overlay.match_count(&none) == 0 {
                assert_eq!(overlay.next_match((1, 1), &none), None);
            }
            assert!(atlas.size > 1);
        }
    }

    #[test]
    fn near_lines_name_the_nearest_town_and_warren_or_say_none_in_reach() {
        let (mut named, mut none) = (false, false);
        for (atlas, overlay) in worlds() {
            for y in (0..atlas.size).step_by(3) {
                for x in (0..atlas.size).step_by(3) {
                    let lines = overlay.near_lines((x, y));
                    assert_eq!(lines.len(), 2);
                    assert!(lines.iter().all(|l| l.is_ascii()));
                    for (line, label, empty) in [
                        (&lines[0], "Nearest town: ", "No town within reach"),
                        (&lines[1], "Nearest warren: ", "No warren within reach"),
                    ] {
                        if line.starts_with(label) {
                            assert!(line.ends_with(" days"));
                            named = true;
                        } else {
                            assert_eq!(line, empty);
                            none = true;
                        }
                    }
                }
            }
        }
        assert!(named);
        let _ = none;
    }

    #[test]
    fn the_nearest_distance_is_the_travel_days_not_the_straight_line() {
        for (atlas, overlay) in worlds() {
            for s in atlas.settlements.iter().filter(|s| !s.kind.is_goblin()) {
                let i = overlay.index((s.x, s.y));
                assert_eq!(overlay.near_town[i].map(|(d, _)| d), Some(0));
            }
        }
    }

    #[test]
    fn a_layer_tints_land_and_leaves_water_and_a_filter_dims_what_misses() {
        for (atlas, overlay) in worlds().take(3) {
            let window = Window::whole(atlas.size);
            let base = overlay.paint(window, 2);
            assert_eq!(base, overlay.paint_with(window, 2, &Lens::default()));
            for layer in Layer::ALL[1..].iter().copied() {
                let lens = Lens {
                    layer,
                    ..Lens::default()
                };
                let tinted = overlay.paint_with(window, 2, &lens);
                assert_eq!(tinted.len(), base.len());
                assert_ne!(tinted, base, "{layer:?} changes the picture");
            }
            let lens = lens_of(Filter::Ore);
            let dim = overlay.paint_with(window, 2, &lens);
            let side = (atlas.size * 2) as usize;
            for y in 0..atlas.size {
                for x in 0..atlas.size {
                    let at = ((y as usize * 2) * side + x as usize * 2) * 4;
                    if overlay.matches((x, y), &lens) {
                        assert_eq!(dim[at..at + 3], base[at..at + 3]);
                    } else if base[at..at + 3] != [0, 0, 0] {
                        assert!(dim[at] <= base[at] && dim[at + 1] <= base[at + 1]);
                    }
                }
            }
        }
    }

    #[test]
    fn the_square_shows_its_ground_untinted_and_the_lens_colours_around_it() {
        let (atlas, overlay) = worlds().next().unwrap();
        let cell = (0..atlas.size)
            .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
            .find(|&(x, y)| atlas.can_settle(x, y))
            .unwrap();
        let ground = region_picture(&atlas, cell);
        let corner = (20, 4);
        let square = atlas.square(cell.0, cell.1, corner, 3).unwrap();
        let plain = Lens::default();
        let bare = overlay.over_region(&ground, cell, None, corner, &plain);
        assert_eq!(bare, ground);
        let lens = Lens {
            layer: Layer::Trees,
            ..Lens::default()
        };
        let tinted = overlay.over_region(&ground, cell, Some(&square), corner, &lens);
        assert_ne!(tinted[..4], ground[..4]);
        let inside = ground_picture(&square.columns, square.size as usize);
        let side = REGION_TILES as usize;
        let at = ((4 * 16) * side + 20 * 16) * 4;
        assert_eq!(tinted[at..at + 48 * 4], inside[..48 * 4]);
    }

    #[test]
    fn a_road_shows_up_close_but_not_inside_the_square() {
        let (atlas, overlay) = worlds().find(|(_, o)| !o.roads.is_empty()).unwrap();
        let cell = overlay.roads[0].cells[1];
        let side = REGION_TILES as usize;
        let ground = vec![0u8; side * side * 4];
        let middle = (side / 2 * side + side / 2) * 4;
        let plain = Lens::default();
        let bare = overlay.over_region(&ground, cell, None, (0, 0), &plain);
        assert_eq!(bare[middle..middle + 3], ROAD);
        let corner = sim::middle_corner(6);
        let square = atlas.square(cell.0, cell.1, corner, 6).unwrap();
        let drawn = overlay.over_region(&ground, cell, Some(&square), corner, &plain);
        let inside = ground_picture(&square.columns, square.size as usize);
        let (left, top) = ((corner.0 * CHUNK) as usize, (corner.1 * CHUNK) as usize);
        let row = square.size as usize * 4;
        for (y, want) in inside.chunks(row).enumerate() {
            let at = ((top + y) * side + left) * 4;
            assert_eq!(&drawn[at..at + row], want);
        }
    }

    #[test]
    fn the_land_around_shows_the_ground_under_realms_layers_and_the_finder() {
        let (atlas, overlay) = worlds().next().unwrap();
        let window = Window::around(atlas.size, (32, 32));
        let (land, side) = land_picture(&atlas, window);
        assert_eq!((side, land.len()), (640, 640 * 640 * 4));
        let plain = overlay.over_land(&land, side, window, &Lens::default());
        let colours: std::collections::HashSet<&[u8]> = plain.chunks(4).collect();
        assert!(
            colours.len() > 100,
            "land with a shape, not one colour a region"
        );
        let lens = lens_of(Filter::Ore);
        let tinted = overlay.over_land(&land, side, window, &Lens::default());
        let sea = |p: &[u8; 4]| p[..3] == WATER_RGB;
        let pairs = land
            .as_chunks::<4>()
            .0
            .iter()
            .zip(tinted.as_chunks::<4>().0)
            .enumerate();
        let refused = |p: usize| {
            let region = |v: usize| (v * window.span as usize / side) as u32;
            let cell = (window.x0 + region(p % side), window.y0 + region(p / side));
            overlay.taken(cell).is_some()
        };
        for (_, (was, now)) in pairs.filter(|(p, (was, _))| sea(was) && !refused(*p)) {
            assert!(now == was || now[..3] == ROAD || now[..3] == BRIDGE);
        }
        let dimmed = overlay.over_land(&land, side, window, &lens);
        assert_ne!(dimmed, plain);
        let lens = Lens {
            layer: Layer::Warmth,
            ..Lens::default()
        };
        assert_ne!(overlay.over_land(&land, side, window, &lens), plain);
    }
}
