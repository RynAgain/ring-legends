//! Weather. Each day is clear, rain, snow or a storm, drawn from the
//! site's climate with a seed of the day, so it needs no saved state: the
//! same tick always gives the same sky and wind. Rain and snow fall only on tiles
//! open to the sky. A cold spell freezes the surface of lakes into ice,
//! which citizens walk on and which thaws again in warm days.
//!
//! A world with no climate (no atlas behind it) has fair weather and no ice.

use std::collections::{BTreeMap, BTreeSet};

use super::{AnimalId, CitizenId, Furniture, Mech, World};
use crate::path::for_each_step;
use crate::{DAY_TICKS, DAYS_PER_YEAR, Map, Pos, Rng, Season, Shape, Tile, material};

const SALT: u64 = 0x7e47_4e12_5ca1_0d33;
const SPELL_SALT: u64 = 0x31c9_a80b_66d2_f417;
/// Degrees added to the site's yearly average in each season.
const SEASON_WARMTH: [i32; 4] = [0, 10, 0, -12];
/// Hundredths of a degree in the middle of each season. A little past
/// [`SEASON_WARMTH`], as the days near the next season lean toward it and
/// the average of the whole season must come out the same.
const MID_WARMTH: [i64; 4] = [12, 1102, 12, -1325];
/// Days before and after the first of a season over which the warmth turns.
const TURN_DAYS: i64 = 10;
/// Days from the middle of a warm or cold spell to that of the next, and
/// the most hundredths of a degree it adds or takes.
const SPELL_DAYS: u64 = 4;
const SPELL: i32 = 500;
/// A day's own hundredths of a degree on top, either way.
const SWING: i32 = 120;
/// Lakes freeze on a day this cold or colder, and thaw on one this warm.
const FREEZE_AT: i32 = -3;
const THAW_AT: i32 = 3;
/// Share of days with precipitation at a site with rain 100.
const WETTEST: f32 = 0.6;
/// Share of warm wet days that are storms.
const STORMY: f32 = 0.2;

/// Who a thaw can cut off.
#[derive(Clone, Copy)]
enum Walker {
    Citizen(CitizenId),
    Animal(AnimalId),
}

/// What a site's weather draws from.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Climate {
    /// Average temperature in degrees Celsius.
    pub temperature: i8,
    /// 0 (none) to 100 (soaked).
    pub rain: u8,
}

impl Climate {
    /// Hundredths of a degree on a day counted from the founding.
    fn hundredths_on(self, day: u64) -> i32 {
        let year = (day % DAYS_PER_YEAR) as i64;
        let long = (DAYS_PER_YEAR / 4) as i64;
        let season = (year / long) as usize;
        // Twice the days since the season began, at noon.
        let noon = year % long * 2 + 1;
        // How far from the middle of `season` to that of `beside` the turn
        // is, in parts of `whole`.
        let (beside, past, whole) = if noon < TURN_DAYS * 2 {
            ((season + 3) % 4, TURN_DAYS * 2 - noon, TURN_DAYS * 4)
        } else if noon > (long - TURN_DAYS) * 2 {
            let past = noon - (long - TURN_DAYS) * 2;
            ((season + 1) % 4, past, TURN_DAYS * 4)
        } else {
            (season, 0, TURN_DAYS * 4)
        };
        let far = MID_WARMTH[beside] - MID_WARMTH[season];
        // Slow, fast, slow.
        let eased = past * past * (3 * whole - 2 * past);
        let warmth = MID_WARMTH[season] + far * eased / whole.pow(3);

        let spell = |n: u64| Rng::mixed(n ^ SPELL_SALT).range_i32(-SPELL, SPELL + 1);
        let (n, on) = (day / SPELL_DAYS, (day % SPELL_DAYS) as i32);
        let days = SPELL_DAYS as i32;
        let spell = (spell(n) * (days - on) + spell(n + 1) * on) / days;
        let swing = Rng::mixed(day ^ SALT).range_i32(-SWING, SWING + 1);
        i32::from(self.temperature) * 100 + warmth as i32 + spell + swing
    }

    /// Degrees on a day counted from the founding.
    pub(super) fn degrees_on(self, day: u64) -> i32 {
        (self.hundredths_on(day) + 50).div_euclid(100)
    }

    pub(super) fn weather_on(self, day: u64) -> Weather {
        let degrees = self.degrees_on(day);
        let mut rng = Rng::mixed(day ^ SALT ^ 1);
        if !rng.chance(f32::from(self.rain) / 100.0 * WETTEST) {
            Weather::Clear
        } else if degrees <= 0 {
            Weather::Snow
        } else if rng.chance(STORMY) {
            Weather::Storm
        } else {
            Weather::Rain
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Weather {
    Clear,
    Rain,
    Snow,
    Storm,
}

impl Weather {
    pub fn words(self) -> &'static str {
        match self {
            Weather::Clear => "Clear",
            Weather::Rain => "Rain",
            Weather::Snow => "Snow",
            Weather::Storm => "Storm",
        }
    }

    /// Something falls from the sky.
    pub fn falls(self) -> bool {
        self != Weather::Clear
    }

    /// Chance per fire step that open-air flames go out.
    fn douse(self) -> f32 {
        match self {
            Weather::Clear => 0.0,
            Weather::Snow => 0.25,
            Weather::Rain => 0.5,
            Weather::Storm => 1.0,
        }
    }

    /// What is left of a fire's chance to spread to an open-air tile.
    fn spread_left(self) -> f32 {
        match self {
            Weather::Clear => 1.0,
            Weather::Snow | Weather::Rain => 0.5,
            Weather::Storm => 0.25,
        }
    }
}

/// The day's wind, which turns windmills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wind {
    Calm,
    Breeze,
    Gale,
}

impl Wind {
    pub fn words(self) -> &'static str {
        match self {
            Wind::Calm => "Calm",
            Wind::Breeze => "Breeze",
            Wind::Gale => "Gale",
        }
    }

    /// Power units a windmill gives in this wind.
    pub fn units(self) -> u32 {
        match self {
            Wind::Calm => 0,
            Wind::Breeze => 4,
            Wind::Gale => 10,
        }
    }
}

/// Which lakes are frozen, kept so the thaw knows where to look.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Ice {
    pub(super) frozen: bool,
    pub(super) tiles: BTreeSet<Pos>,
}

/// Whether nothing but air lies above `p`.
pub(super) fn open_sky(map: &Map, p: Pos) -> bool {
    (p.z + 1..map.size().2).all(|z| {
        map.get(Pos::new(p.x, p.y, z))
            .is_some_and(|t| t.shape() == Shape::Open)
    })
}

impl World {
    pub(super) fn climate(&self) -> Option<Climate> {
        self.world_map.climate
    }

    /// Whether the site's usual winter day is below freezing and wet
    /// enough to snow.
    pub(super) fn winter_snows(&self) -> bool {
        self.climate().is_some_and(|c| {
            c.rain > 0 && i32::from(c.temperature) + SEASON_WARMTH[Season::Winter as usize] <= 0
        })
    }

    /// Degrees on the day the tick falls in, if the site has a climate.
    pub fn temperature(&self) -> Option<i32> {
        self.climate().map(|c| c.degrees_on(self.tick / DAY_TICKS))
    }

    /// Hundredths of a degree the last days had on average, the `days`
    /// before today and today, if the site has a climate.
    pub fn warmth_lately(&self, days: u64) -> Option<i32> {
        let climate = self.climate()?;
        let today = self.tick / DAY_TICKS;
        let from = today.saturating_sub(days);
        let sum: i32 = (from..=today).map(|d| climate.hundredths_on(d)).sum();
        Some(sum / (today - from + 1) as i32)
    }

    pub fn weather(&self) -> Weather {
        let day = self.tick / DAY_TICKS;
        self.debug.sky_on(day).unwrap_or_else(|| {
            self.climate()
                .map_or(Weather::Clear, |climate| climate.weather_on(day))
        })
    }

    /// The wind on the day the tick falls in. Storms are always gales.
    pub fn wind(&self) -> Wind {
        if self.weather() == Weather::Storm {
            return Wind::Gale;
        }
        let mut rng = Rng::mixed((self.tick / DAY_TICKS) ^ SALT ^ 2);
        match rng.range_i32(0, 10) {
            0..=3 => Wind::Calm,
            4..=7 => Wind::Breeze,
            _ => Wind::Gale,
        }
    }

    pub fn open_sky(&self, p: Pos) -> bool {
        open_sky(&self.map, p)
    }

    /// Whether a lake has frozen over.
    pub fn frozen(&self) -> bool {
        self.ice.frozen
    }

    /// Whether `p` is lake ice.
    pub fn is_ice(&self, p: Pos) -> bool {
        self.ice.tiles.contains(&p)
    }

    /// Whether weather is falling on `p`.
    pub fn exposed(&self, p: Pos) -> bool {
        self.weather().falls() && self.open_sky(p)
    }

    /// Chance that a flame at `p` goes out this fire step.
    pub(super) fn douse_at(&self, p: Pos) -> f32 {
        if self.open_sky(p) {
            self.weather().douse()
        } else {
            0.0
        }
    }

    /// What is left of a fire's chance to spread to `p`.
    pub(super) fn spread_left_at(&self, p: Pos) -> f32 {
        if self.open_sky(p) {
            self.weather().spread_left()
        } else {
            1.0
        }
    }

    /// Whether the open ground is frozen, or will be by the day's end:
    /// the lakes are iced over, or today is at or below freezing.
    pub(super) fn frost(&self) -> bool {
        self.ice.frozen || self.temperature().is_some_and(|d| d <= FREEZE_AT)
    }

    /// Whether a sunroot on `p` cannot grow, the ground being frozen
    /// under the open sky.
    pub(super) fn ground_frozen(&self, p: Pos) -> bool {
        self.ice.frozen && self.open_sky(p)
    }

    /// Once a day: freezes lakes in a cold spell and thaws them in a warm
    /// one.
    pub(super) fn turn_ice(&mut self) {
        let Some(degrees) = self.temperature() else {
            return;
        };
        if degrees <= FREEZE_AT {
            self.ice.frozen = true;
        } else if degrees >= THAW_AT {
            self.ice.frozen = false;
        }
        if self.ice.frozen {
            self.freeze_lakes();
        } else if !self.ice.tiles.is_empty() {
            self.thaw_lakes();
        }
    }

    fn freeze_lakes(&mut self) {
        let lakes = self.water.tiles(&self.map).to_vec();
        let mut changed = false;
        for p in lakes {
            let open = self
                .map
                .get(p)
                .is_some_and(|t| t.material() == material::WATER && t.shape() == Shape::Liquid);
            if open && open_sky(&self.map, p) {
                self.map.set(
                    p,
                    Tile::new(material::ICE, Shape::Floor).with_revealed(true),
                );
                self.ice.tiles.insert(p);
                changed = true;
            }
        }
        if changed {
            self.reach_changed();
        }
    }

    /// Melts the ice nobody stands on and nothing was built on. Ice under a
    /// stockpile melts too: the tile leaves it and its pile moves aside.
    /// Whoever the melt cuts off from home is brought back to it.
    fn thaw_lakes(&mut self) {
        let busy: BTreeSet<Pos> = self
            .citizens
            .iter()
            .map(|(_, c)| c.pos)
            .chain(self.animals.iter().map(|(_, a)| a.pos))
            .collect();
        let melting: Vec<Pos> = self
            .ice
            .tiles
            .iter()
            .copied()
            .filter(|p| !busy.contains(p))
            .collect();
        // Who could walk where before the melt, and the ground next to it.
        let region = |p| self.reach.region(&self.map, p);
        let citizens: Vec<(Walker, u32)> = self
            .citizens
            .iter()
            .filter_map(|(id, c)| Some((Walker::Citizen(id), region(c.pos)?)))
            .chain(
                self.animals
                    .iter()
                    .filter(|(_, a)| a.tame())
                    .filter_map(|(id, a)| Some((Walker::Animal(id), region(a.pos)?))),
            )
            .collect();
        let mut shores: Vec<(u32, Pos)> = Vec::new();
        for &p in &melting {
            if let Some(r) = region(p) {
                for_each_step(&self.map, p, |n| shores.push((r, n)));
            }
        }
        let mut changed = false;
        for p in melting {
            let t = self.map.get(p);
            if t.is_none_or(|t| t.material() != material::ICE) {
                self.ice.tiles.remove(&p);
            } else if !self.furniture.contains_key(&p)
                && !self.mechs.contains_key(&p)
                && !self.sites.contains_key(&p)
            {
                let stocked = self.stockpile.contains(&p);
                if !stocked && (self.piles.contains_key(&p) || !self.items_at(p).is_empty()) {
                    continue;
                }
                let water = Tile::new(material::WATER, Shape::Liquid).with_revealed(true);
                if stocked {
                    // Its stockpile, pile and hauls go the way they do when a wall is built there.
                    let Some(landing) = self.landing_beside(p) else {
                        continue;
                    };
                    self.close_tile_unlinked(p, water, landing);
                } else {
                    self.map.set(p, water);
                }
                self.ice.tiles.remove(&p);
                changed = true;
            }
        }
        if changed {
            self.reach_changed();
            self.bring_ashore(&citizens, &shores);
        }
    }

    /// Moves each of `walkers` the melt cut off from home to the nearest
    /// safe tile of it. `shores` is the ground that was next to the ice.
    /// Those who ended up in a camp with a bed or a stockpile stay, as
    /// does an animal in its pasture.
    fn bring_ashore(&mut self, walkers: &[(Walker, u32)], shores: &[(u32, Pos)]) {
        let region = |p| self.reach.region(&self.map, p);
        let camps: BTreeSet<u32> = self
            .stockpile
            .iter()
            .chain(
                self.furniture
                    .iter()
                    .filter(|&(_, &f)| f == Furniture::Bed)
                    .map(|(p, _)| p),
            )
            .filter(|p| !self.ice.tiles.contains(p))
            .filter_map(|&p| region(p))
            .collect();
        let pastures = self.pasture_areas();
        let mut homes = BTreeMap::new();
        let mut cut_off: Vec<(Walker, Pos, u32)> = Vec::new();
        for &(walker, before) in walkers {
            let at = match walker {
                Walker::Citizen(id) => self.citizens.get(id).expect("live").pos,
                Walker::Animal(id) => self.animals.get(id).expect("live").pos,
            };
            let home = *homes.entry(before).or_insert_with(|| {
                self.home_among(shores.iter().filter(|s| s.0 == before).map(|s| s.1))
            });
            let Some(home) = home else { continue };
            let penned =
                matches!(walker, Walker::Animal(_)) && pastures.iter().any(|a| a.contains(at));
            if region(at).is_some_and(|r| r != home && !camps.contains(&r)) && !penned {
                cut_off.push((walker, at, home));
            }
        }
        if cut_off.is_empty() {
            return;
        }
        let mut landings: Vec<Option<((i32, i32), Pos)>> = vec![None; cut_off.len()];
        for i in 0..self.map.volume() {
            let p = self.map.pos_of(i);
            let Some(r) = region(p) else { continue };
            for (best, &(_, at, home)) in landings.iter_mut().zip(&cut_off) {
                let far = ((p.z - at.z).abs(), (p.x - at.x).abs() + (p.y - at.y).abs());
                if r == home && best.is_none_or(|(b, _)| far < b) && self.safe_landing(p) {
                    *best = Some((far, p));
                }
            }
        }
        for ((walker, ..), landing) in cut_off.into_iter().zip(landings) {
            let Some((_, to)) = landing else { continue };
            match walker {
                Walker::Citizen(id) => {
                    self.citizens.get_mut(id).expect("live").pos = to;
                    self.abandon(id);
                }
                Walker::Animal(id) => {
                    let a = self.animals.get_mut(id).expect("live");
                    a.pos = to;
                    a.path.clear();
                }
            }
        }
    }

    /// Whether someone can be put on the walkable tile `p` unasked.
    fn safe_landing(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| t.revealed())
            && self.water_depth(p) == 0
            && self.magma_depth(p) == 0
            && !self.fires.left.contains_key(&p)
            && !matches!(self.mechs.get(&p), Some(Mech::Trap(_)))
            && !self.ice.tiles.contains(&p)
    }

    fn reach_changed(&mut self) {
        self.reach.rebuild(&self.map);
        self.reach_version += 1;
    }
}

impl World {
    /// The region among those of `tiles` that is home: the one holding most
    /// stockpile and furniture tiles, or the biggest of those that tie.
    pub(super) fn home_among(&self, tiles: impl IntoIterator<Item = Pos>) -> Option<u32> {
        let region = |p| self.reach.region(&self.map, p);
        let mut built: BTreeMap<u32, u32> = BTreeMap::new();
        for &p in self.stockpile.iter().chain(self.furniture.keys()) {
            if !self.ice.tiles.contains(&p)
                && let Some(r) = region(p)
            {
                *built.entry(r).or_default() += 1;
            }
        }
        // The first of equals wins: region numbers differ after a load.
        let mut best: Option<((u32, u32), u32)> = None;
        for r in tiles.into_iter().filter_map(region) {
            let rank = (built.get(&r).copied().unwrap_or(0), self.reach.size_of(r));
            if best.is_none_or(|(b, _)| rank > b) {
                best = Some((rank, r));
            }
        }
        best.map(|(_, r)| r)
    }

    /// How the weather feels to a citizen standing at `p`, if it does.
    pub(super) fn weather_thought(&self, p: Pos) -> Option<super::ThoughtKind> {
        match self.weather() {
            Weather::Rain | Weather::Storm if self.open_sky(p) => {
                Some(super::ThoughtKind::SoakedInRain)
            }
            Weather::Snow if self.open_sky(p) => Some(super::ThoughtKind::Cold),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::animals::Species;
    use super::super::build::Site;
    use super::super::testkit::{self, Z};
    use super::super::{Errand, Jail, ManEdit, MechKind, Need, Order, Piece, ZoneKind};
    use super::*;
    use crate::reach::probe;
    use crate::{Area, Command, Labors, LifeStage, ThoughtKind};

    fn climate_world(temperature: i8, rain: u8) -> World {
        let mut w = testkit::hall();
        w.world_map.climate = Some(Climate { temperature, rain });
        w
    }

    fn letters(w: &mut World, days: u64) -> String {
        (0..days)
            .map(|d| {
                w.tick = d * DAY_TICKS;
                match w.weather() {
                    Weather::Clear => 'c',
                    Weather::Rain => 'r',
                    Weather::Snow => 's',
                    Weather::Storm => 't',
                }
            })
            .collect()
    }

    /// Opens the sky over `p`.
    fn open_above(w: &mut World, p: Pos) {
        for z in p.z + 1..w.map.size().2 {
            w.map.set(
                Pos::new(p.x, p.y, z),
                Tile::new(material::STONE, Shape::Open),
            );
        }
    }

    /// A hall with three lake tiles under open sky and one under a roof.
    fn lake() -> World {
        let mut w = climate_world(0, 0);
        for x in 10..14 {
            let p = Pos::new(x, 3, Z);
            w.map.set(p, Tile::new(material::WATER, Shape::Liquid));
            if x < 13 {
                open_above(&mut w, p);
            }
        }
        w
    }

    const LAKE: [i32; 3] = [10, 11, 12];

    fn lake_pos(x: i32) -> Pos {
        Pos::new(x, 3, Z)
    }

    /// Picks the site's climate so the day of the current tick is exactly
    /// `degrees`.
    fn set_degrees(w: &mut World, degrees: i32) {
        w.world_map.climate = Some(Climate {
            temperature: 0,
            rain: 0,
        });
        let base = w.temperature().unwrap();
        w.world_map.climate = Some(Climate {
            temperature: (degrees - base) as i8,
            rain: 0,
        });
        assert_eq!(w.temperature(), Some(degrees));
    }

    fn kind_at(w: &World, x: i32) -> (crate::MaterialId, Shape) {
        let t = w.map.get(lake_pos(x)).unwrap();
        (t.material(), t.shape())
    }

    fn frozen_lake() -> World {
        let mut w = lake();
        set_degrees(&mut w, -10);
        w.turn_ice();
        assert!(w.frozen());
        w
    }

    #[test]
    fn only_open_water_freezes_not_other_liquid_or_water_that_became_a_floor() {
        let mut w = lake();
        w.water.tiles(&w.map);
        w.map
            .set(lake_pos(10), Tile::new(material::STONE, Shape::Liquid));
        w.map
            .set(lake_pos(11), Tile::new(material::WATER, Shape::Floor));
        set_degrees(&mut w, -10);
        w.turn_ice();
        assert!(w.frozen());
        assert_eq!(kind_at(&w, 10), (material::STONE, Shape::Liquid));
        assert_eq!(kind_at(&w, 11), (material::WATER, Shape::Floor));
        assert_eq!(kind_at(&w, 12), (material::ICE, Shape::Floor));
    }

    #[test]
    fn a_site_without_climate_has_fair_weather_and_no_degrees() {
        let mut w = testkit::hall();
        w.world_map.climate = None;
        assert_eq!(w.temperature(), None);
        assert_eq!(w.weather(), Weather::Clear);
        w.turn_ice();
        assert!(!w.frozen());
    }

    #[test]
    fn degrees_follow_the_season_and_the_day() {
        let mut w = climate_world(10, 100);
        let temps: Vec<i32> = (0..crate::DAYS_PER_YEAR)
            .step_by(2)
            .map(|d| {
                w.tick = d * DAY_TICKS;
                w.temperature().unwrap()
            })
            .collect();
        assert_eq!(
            temps,
            [
                -2, 5, 10, 8, 8, 5, 5, 10, 15, 10, 7, 8, 5, 7, 6, 11, 14, 13, 11, 11, 10, 14, 19,
                22, 25, 24, 21, 22, 23, 22, 22, 22, 17, 19, 18, 21, 22, 21, 20, 16, 15, 11, 11, 11,
                13, 13, 14, 11, 10, 9, 6, 10, 11, 9, 8, 6, 6, 7, 9, 6, 3, -1, -1, 0, 0, -2, -7, -6,
                -4, -5, -2, -5, -7, -8, -9, -4, 0, -3, -3, 2
            ]
        );
    }

    #[test]
    fn each_season_is_as_warm_as_it_was_and_none_begins_with_a_jump() {
        let climate = Climate::default();
        let years = 200;
        for (season, warmth) in (0..).zip(SEASON_WARMTH) {
            let days = (0..years).flat_map(|y| (0..40).map(move |d| (y * 4 + season) * 40 + d));
            let sum: i64 = days.map(|d| i64::from(climate.hundredths_on(d))).sum();
            let off = sum as f64 / (years * 4000) as f64 - f64::from(warmth);
            assert!(off.abs() < 0.15, "season {season} is off by {off}");
        }
        for day in 1..years * DAYS_PER_YEAR {
            let (was, is) = (climate.hundredths_on(day - 1), climate.hundredths_on(day));
            assert!(was.abs_diff(is) < 700, "day {day}: {was} to {is}");
        }
    }

    /// Days a year that are cold or warm enough to matter stay about as many.
    #[test]
    fn as_many_days_freeze_as_when_each_season_had_one_warmth() {
        const YEARS: u64 = 40;
        println!(
            "land mean rain: snow days, frozen days, frozen in spring, a year, before and after"
        );
        for (land, temperature, rain) in [
            ("Tundra", -10, 30),
            ("Tundra", -6, 40),
            ("Mountains", -2, 50),
            ("Mountains", 2, 50),
            ("Hills", 6, 50),
            ("Forest", 8, 60),
            ("Meadow", 10, 50),
            ("Meadow", 13, 50),
            ("Wetland", 14, 80),
            ("Steppe", 16, 25),
            ("Desert", 24, 8),
        ] {
            let climate = Climate { temperature, rain };
            let mut counts = [(0u64, 0u64, 0u64); 2];
            let mut frozen = [false; 2];
            for day in 0..YEARS * DAYS_PER_YEAR {
                let season = (day / 40 % 4) as usize;
                let swing = Rng::mixed(day ^ SALT).range_i32(-4, 5);
                let was = i32::from(temperature) + SEASON_WARMTH[season] + swing;
                let wet = climate.weather_on(day).falls();
                for (i, degrees) in [was, climate.degrees_on(day)].into_iter().enumerate() {
                    frozen[i] = degrees <= FREEZE_AT || frozen[i] && degrees < THAW_AT;
                    counts[i].0 += u64::from(wet && degrees <= 0);
                    counts[i].1 += u64::from(frozen[i]);
                    counts[i].2 += u64::from(frozen[i] && season == 0);
                }
            }
            let a_year = |n: u64| n as f64 / YEARS as f64;
            let [(snow, ice, spring), (snow_now, ice_now, spring_now)] =
                counts.map(|(s, i, f)| (a_year(s), a_year(i), a_year(f)));
            println!(
                "{land} {temperature} {rain}: {snow:.1} -> {snow_now:.1}, {ice:.1} -> {ice_now:.1}, {spring:.1} -> {spring_now:.1}"
            );
            assert!((snow - snow_now).abs() < 5.0, "{land} {temperature}");
            assert!((ice - ice_now).abs() < 20.0, "{land} {temperature}");
        }
    }

    #[test]
    fn the_weather_of_a_day_is_drawn_from_the_climate() {
        let mut w = climate_world(10, 100);
        assert_eq!(
            letters(&mut w, 160),
            "crcrcctcctrcccccccrccrccrcrcrcrctrccrrtrtrrrrcccrcrrrctccccrrrrtrrcccrtrtccrccrrcrctrcccrccrrrtcrcrctrrcrcrrccrrrrrrcrcrcrsscssssssscsssccscsssssssscssccccccsrc"
        );
        let mut w = climate_world(-5, 50);
        assert_eq!(
            letters(&mut w, 160),
            "cccsccsccccccccccccccsccsccccccccsccccssccsrccccccrcccccccccrrctcrcccrtccccccccscsccccccsccscsccscscccsccccsccscsccscccscscscsscscsscccccccccssscscsccsccccccscc"
        );
        let mut w = climate_world(10, 0);
        assert!(letters(&mut w, 160).chars().all(|c| c == 'c'));
    }

    #[test]
    fn weather_has_words_and_falls_unless_clear() {
        let words =
            [Weather::Clear, Weather::Rain, Weather::Snow, Weather::Storm].map(Weather::words);
        assert_eq!(words, ["Clear", "Rain", "Snow", "Storm"]);
        assert!(!Weather::Clear.falls());
        assert!(Weather::Rain.falls() && Weather::Snow.falls() && Weather::Storm.falls());
    }

    #[test]
    fn open_sky_needs_only_open_tiles_above() {
        let mut w = climate_world(0, 0);
        let p = Pos::new(3, 3, Z);
        assert!(!w.open_sky(p), "the hall has a floor above");
        open_above(&mut w, p);
        assert!(w.open_sky(p));
        assert!(open_sky(&w.map, p));
        let (_, _, depth) = w.map.size();
        w.map.set(
            Pos::new(3, 3, depth - 1),
            Tile::new(material::STONE, Shape::Wall),
        );
        assert!(!w.open_sky(p), "a roof at the very top counts");
    }

    #[test]
    fn exposed_needs_weather_falling_on_open_sky() {
        let mut w = climate_world(-100, 100);
        let open = Pos::new(3, 3, Z);
        let covered = Pos::new(4, 4, Z);
        open_above(&mut w, open);
        w.tick = (0..200)
            .map(|d| d * DAY_TICKS)
            .find(|&t| {
                w.tick = t;
                w.weather().falls()
            })
            .unwrap();
        assert!(w.exposed(open));
        assert!(!w.exposed(covered));
        w.tick = (0..200)
            .map(|d| d * DAY_TICKS)
            .find(|&t| {
                w.tick = t;
                !w.weather().falls()
            })
            .unwrap();
        assert!(!w.exposed(open));
    }

    #[test]
    fn the_weather_feels_cold_or_soaking_only_under_the_open_sky() {
        let open = Pos::new(3, 3, Z);
        let covered = Pos::new(4, 4, Z);
        for (temperature, wanted) in [
            (-100, Weather::Snow),
            (100, Weather::Rain),
            (100, Weather::Storm),
        ] {
            let mut w = climate_world(temperature, 100);
            open_above(&mut w, open);
            w.tick = (0..400)
                .map(|d| d * DAY_TICKS)
                .find(|&t| {
                    w.tick = t;
                    w.weather() == wanted
                })
                .unwrap();
            let feeling = if wanted == Weather::Snow {
                ThoughtKind::Cold
            } else {
                ThoughtKind::SoakedInRain
            };
            assert_eq!(w.weather_thought(open), Some(feeling));
            assert_eq!(w.weather_thought(covered), None);
        }
        let mut w = climate_world(100, 0);
        open_above(&mut w, open);
        assert_eq!(w.weather_thought(open), None);
    }

    #[test]
    fn a_cold_day_freezes_open_lake_water_to_ice() {
        let mut w = lake();
        set_degrees(&mut w, FREEZE_AT);
        let version = w.reach_version;
        w.turn_ice();
        assert!(w.frozen());
        for x in LAKE {
            assert_eq!(kind_at(&w, x), (material::ICE, Shape::Floor));
            assert!(w.is_ice(lake_pos(x)));
            assert!(w.map.get(lake_pos(x)).unwrap().revealed());
        }
        assert_eq!(kind_at(&w, 13), (material::WATER, Shape::Liquid));
        assert!(!w.is_ice(lake_pos(13)), "the roofed water stays open");
        assert!(!w.is_ice(Pos::new(0, 0, Z)));
        assert_eq!(w.reach_version, version + 1);
        w.turn_ice();
        assert_eq!(w.reach_version, version + 1, "nothing more to freeze");
    }

    #[test]
    fn a_day_just_above_freezing_leaves_the_lake_open() {
        let mut w = lake();
        set_degrees(&mut w, FREEZE_AT + 1);
        w.turn_ice();
        assert!(!w.frozen());
        assert_eq!(kind_at(&w, 10), (material::WATER, Shape::Liquid));
    }

    #[test]
    fn a_mild_day_keeps_the_ice_and_a_warm_day_thaws_it() {
        let mut w = frozen_lake();
        set_degrees(&mut w, THAW_AT - 1);
        w.turn_ice();
        assert!(w.frozen());
        assert_eq!(kind_at(&w, 10), (material::ICE, Shape::Floor));
        let version = w.reach_version;
        set_degrees(&mut w, THAW_AT);
        w.turn_ice();
        assert!(!w.frozen());
        for x in LAKE {
            assert_eq!(kind_at(&w, x), (material::WATER, Shape::Liquid));
            assert!(!w.is_ice(lake_pos(x)));
            assert!(w.map.get(lake_pos(x)).unwrap().revealed());
        }
        assert_eq!(w.reach_version, version + 1);
        w.turn_ice();
        assert_eq!(w.reach_version, version + 1, "nothing more to thaw");
    }

    #[test]
    fn ice_bears_what_stands_on_it_and_what_was_built_on_it() {
        let mut w = frozen_lake();
        testkit::citizen(&mut w, 10, 3);
        w.map
            .set(Pos::new(10, 3, Z), Tile::new(material::ICE, Shape::Floor));
        w.spawn_animal(lake_pos(11), Species::Fernstag, false);
        w.furniture.insert(lake_pos(12), Furniture::Well);
        let set = Pos::new(13, 3, Z);
        w.map.set(set, Tile::new(material::ICE, Shape::Floor));
        w.ice.tiles.insert(set);
        w.sites.insert(
            set,
            Site {
                piece: Piece::Floor,
                delivered: Default::default(),
                builder: None,
                progress: 0,
                item: None,
                material: Default::default(),
                lead: [0; crate::BUILD_MATERIALS.len()],
            },
        );
        let heap = Pos::new(14, 3, Z);
        w.map.set(heap, Tile::new(material::ICE, Shape::Floor));
        w.ice.tiles.insert(heap);
        w.add_goods(heap, material::STONE, 3);
        let door = Pos::new(15, 3, Z);
        w.map.set(door, Tile::new(material::ICE, Shape::Floor));
        w.ice.tiles.insert(door);
        w.mechs
            .insert(door, Mech::Door(super::super::plumb::Gate::default()));
        set_degrees(&mut w, 20);
        w.turn_ice();
        assert_eq!(w.mechs_consistent(), Ok(()));
        for p in [lake_pos(10), lake_pos(11), lake_pos(12), set, heap, door] {
            assert_eq!(w.map.get(p).unwrap().material(), material::ICE, "{p:?}");
            assert!(w.is_ice(p), "{p:?}");
        }
    }

    #[test]
    fn a_flooded_stockpile_tile_keeps_the_invariants() {
        let mut w = frozen_lake();
        w.stockpile.insert(lake_pos(10));
        set_degrees(&mut w, 20);
        w.turn_ice();
        assert_eq!(kind_at(&w, 10), (material::WATER, Shape::Liquid));
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn melting_ice_leaves_its_stockpile_and_moves_the_pile_off() {
        let mut w = frozen_lake();
        let (empty, piled) = (lake_pos(10), lake_pos(11));
        for p in [empty, piled] {
            w.stockpile.insert(p);
        }
        w.add_goods(piled, material::STONE, 3);
        set_degrees(&mut w, 20);
        w.turn_ice();
        assert_eq!(kind_at(&w, 10), (material::WATER, Shape::Liquid));
        assert_eq!(kind_at(&w, 11), (material::WATER, Shape::Liquid));
        assert!(w.stockpile.is_empty());
        assert!(!w.piles.contains_key(&piled));
        assert_eq!(w.piles.values().map(|p| p.amount).sum::<u16>(), 3);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn melting_ice_does_not_leave_a_loose_item_in_the_water() {
        let mut w = frozen_lake();
        let p = lake_pos(10);
        let item = w.items.insert(crate::Item {
            kind: crate::ItemKind::Barrel,
            material: material::STONE,
            quality: crate::Quality::Plain,
            brew: 0,
            maker: None,
            book: None,
            magic: None,
            artifact: None,
            at: p,
            carrier: None,
        });
        w.place_item(item, p);
        set_degrees(&mut w, 20);
        w.turn_ice();
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn ice_melts_once_the_loose_item_on_it_is_gone() {
        let mut w = frozen_lake();
        let p = lake_pos(10);
        let item = w.items.insert(crate::Item {
            kind: crate::ItemKind::Barrel,
            material: material::STONE,
            quality: crate::Quality::Plain,
            brew: 0,
            maker: None,
            book: None,
            magic: None,
            artifact: None,
            at: p,
            carrier: None,
        });
        w.place_item(item, p);
        set_degrees(&mut w, 20);
        w.turn_ice();
        assert_eq!(w.map.get(p).unwrap().material(), material::ICE);
        w.lift_item(item);
        w.items.remove(item);
        w.turn_ice();
        assert_eq!(w.map.get(p).unwrap().material(), material::WATER);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn ice_that_is_no_longer_ice_is_forgotten_not_melted() {
        let mut w = frozen_lake();
        let p = lake_pos(10);
        w.map.set(p, Tile::new(material::STONE, Shape::Floor));
        let version = w.reach_version;
        set_degrees(&mut w, 20);
        w.turn_ice();
        assert!(!w.is_ice(p));
        assert_eq!(kind_at(&w, 10), (material::STONE, Shape::Floor));
        assert_eq!(kind_at(&w, 11), (material::WATER, Shape::Liquid));
        assert_eq!(w.reach_version, version + 1);
    }

    #[test]
    fn only_a_tile_that_is_open_water_freezes() {
        let mut w = lake();
        let p = lake_pos(10);
        w.map.set(p, Tile::new(material::WATER, Shape::Floor));
        w.water.forget(lake_pos(11));
        w.water.forget(lake_pos(12));
        set_degrees(&mut w, -10);
        w.turn_ice();
        assert!(!w.is_ice(p));
        assert_eq!(kind_at(&w, 10), (material::WATER, Shape::Floor));
    }

    #[test]
    fn frozen_ground_is_only_frozen_under_open_sky() {
        let mut w = frozen_lake();
        assert!(w.ground_frozen(lake_pos(10)));
        assert!(!w.ground_frozen(lake_pos(13)));
        w.ice.frozen = false;
        assert!(!w.ground_frozen(lake_pos(10)));
    }

    /// The hall with `xs` by `ys` turned to open water, then frozen.
    fn iced(xs: std::ops::RangeInclusive<i32>, ys: std::ops::RangeInclusive<i32>) -> World {
        let mut w = climate_world(0, 0);
        for x in xs {
            for y in ys.clone() {
                let p = Pos::new(x, y, Z);
                w.map.set(p, Tile::new(material::WATER, Shape::Liquid));
                open_above(&mut w, p);
            }
        }
        set_degrees(&mut w, -10);
        w.turn_ice();
        w
    }

    fn pond() -> World {
        iced(10..=29, 2..=13)
    }

    /// The pond with a stockpile, piles, hauls under way and a dig on the
    /// ice, ready to melt.
    fn stocked_pond() -> World {
        let mut w = pond();
        for (id, ..) in testkit::folk(&mut w, 4) {
            w.citizens.get_mut(id).unwrap().labors = Labors::HAULING;
        }
        for x in 12..20 {
            for y in 3..7 {
                w.stockpile.insert(floor(x, y));
            }
        }
        for x in 12..15 {
            w.add_goods(floor(x, 3), material::STONE, 3);
            w.add_goods(floor(x, 9), material::WOOD, 2);
        }
        w.add_goods(floor(2, 2), material::STONE, 3);
        w.assign_hauls();
        w.apply(Command::Designate {
            area: Area::single(floor(16, 5)),
            order: crate::DigOrder::new(crate::DigKind::Channel),
        });
        assert!(w.job_at.contains_key(&floor(16, 5)), "a dig on the ice");
        assert!(w.citizens.iter().any(|(_, c)| c.haul.is_some()));
        w
    }

    /// The stocked pond after a thaw, and the regions rebuilt in it.
    fn melted(each_tile: bool) -> (World, usize) {
        let mut w = stocked_pond();
        set_degrees(&mut w, 20);
        probe::EACH_TILE.set(each_tile);
        probe::REBUILDS.set(0);
        w.turn_ice();
        let rebuilds = probe::REBUILDS.get();
        probe::EACH_TILE.set(false);
        (w, rebuilds)
    }

    #[test]
    fn a_thaw_rebuilds_the_walk_regions_once_for_all_its_stocked_tiles() {
        let (w, rebuilds) = melted(false);
        assert!(w.stockpile.is_empty(), "every stocked tile melted");
        assert_eq!(rebuilds, 1);
        assert_eq!(melted(true).1, 33, "one a tile and the last, as before");
    }

    #[test]
    fn a_thaw_rebuilding_once_leaves_the_world_a_rebuild_a_tile_did() {
        let (once, each) = (melted(false).0, melted(true).0);
        assert_eq!(once.state_hash(), each.state_hash());
        assert_eq!(once.events(), each.events());
        assert_eq!(once.reach_version(), each.reach_version());
        assert!(once.save_bytes() == each.save_bytes(), "the saves differ");
        for i in 0..once.map.volume() {
            let p = once.map.pos_of(i);
            assert_eq!(
                once.reach.region(&once.map, p),
                each.reach.region(&each.map, p),
                "{p:?}"
            );
        }
        assert_eq!(once.check_invariants(), Ok(()));
    }

    /// A river across the whole hall, `west` at x 15 to 17.
    fn river() -> World {
        iced(15..=17, 0..=15)
    }

    fn thaw(w: &mut World) {
        set_degrees(w, 20);
        w.turn_ice();
    }

    fn floor(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn put(w: &mut World, cid: CitizenId, at: Pos) {
        let c = w.citizens.get_mut(cid).unwrap();
        c.pos = at;
        c.path.clear();
    }

    fn pos(w: &World, cid: CitizenId) -> Pos {
        w.citizens.get(cid).unwrap().pos
    }

    #[test]
    fn a_thaw_brings_a_lone_walker_far_out_to_the_shore() {
        let mut w = pond();
        let cid = testkit::citizen(&mut w, 20, 8);
        thaw(&mut w);
        assert!(w.connected(pos(&w, cid), floor(0, 0)), "{:?}", pos(&w, cid));
        assert_eq!(w.check_invariants(), Ok(()));
        // The floe they left melts on the next warm day.
        w.turn_ice();
        assert_eq!(w.map.get(floor(20, 8)).unwrap().material(), material::WATER);
    }

    #[test]
    fn everyone_a_thaw_moves_keeps_the_invariants() {
        let mut w = pond();
        let ids: Vec<CitizenId> = testkit::folk(&mut w, 6).into_iter().map(|f| f.0).collect();
        let mother = ids[0];
        let person = w.citizens.get(mother).unwrap().person.unwrap();
        w.people.set_age(person, 30);
        let child = w.people.birth(person, None, &mut Rng::new(1));
        let baby = w.add_citizen(floor(0, 0), Some(child));
        assert_eq!(w.stage_of(baby), LifeStage::Baby);
        for &id in &ids {
            let person = w.citizens.get(id).unwrap().person.unwrap();
            w.people.set_age(person, 30);
        }
        let [_, hauler, soldier, sleeper, prisoner, operator] = ids[..] else {
            unreachable!()
        };
        w.submit(Command::AddSquad);
        w.submit(Command::JoinSquad {
            squad: 0,
            citizen: soldier,
        });
        w.submit(Command::OrderSquad {
            squad: 0,
            order: Some(Order::Move(floor(35, 8))),
        });
        w.apply_pending();
        w.assign_squads();
        assert!(w.citizens.get(soldier).unwrap().arms.duty.is_some());
        w.furniture.insert(floor(35, 3), Furniture::Catapult);
        w.add_engine(floor(35, 3), Furniture::Catapult);
        w.man_edit(
            floor(35, 3),
            ManEdit::Seat {
                seat: 0,
                who: Some(operator),
            },
        );
        w.assign_crews();
        assert!(w.citizens.get(operator).unwrap().crew.is_some());
        w.add_goods(floor(2, 2), material::STONE, 3);
        w.stockpile.insert(floor(5, 2));
        for &id in &ids {
            w.citizens.get_mut(id).unwrap().labors = Labors::NONE;
        }
        w.citizens.get_mut(hauler).unwrap().labors = Labors::HAULING;
        w.assign_hauls();
        w.citizens
            .get_mut(hauler)
            .unwrap()
            .haul
            .as_mut()
            .unwrap()
            .carrying = true;
        w.piles.clear();
        let bed = floor(20, 6);
        w.furniture.insert(bed, Furniture::Bed);
        w.citizens.get_mut(sleeper).unwrap().errand = Some(Errand {
            need: Need::Sleep,
            at: bed,
        });
        w.citizens.get_mut(prisoner).unwrap().jail = Some(Jail {
            cell: floor(30, 8),
            until: u64::MAX,
            crime: 0,
        });
        let spots = [
            (mother, floor(19, 8)),
            (baby, floor(19, 8)),
            (hauler, floor(20, 8)),
            (soldier, floor(21, 8)),
            (sleeper, bed),
            (prisoner, floor(22, 8)),
            (operator, floor(23, 8)),
        ];
        for (id, at) in spots {
            put(&mut w, id, at);
        }
        thaw(&mut w);
        for (id, _) in spots {
            assert!(w.connected(pos(&w, id), floor(0, 0)), "{:?}", pos(&w, id));
        }
        assert_eq!(pos(&w, baby), pos(&w, mother));
        let c = w.citizens.get(sleeper).unwrap();
        assert!(c.errand.is_none(), "up from the bed left on the ice");
        assert!(w.citizens.get(hauler).unwrap().haul.is_none());
        assert_eq!(w.piles.values().map(|p| p.amount).sum::<u16>(), 3);
        assert!(w.citizens.get(soldier).unwrap().arms.duty.is_none());
        assert!(w.citizens.get(operator).unwrap().crew.is_none());
        assert!(
            w.citizens.get(prisoner).unwrap().jail.is_some(),
            "still held"
        );
        assert_eq!(w.check_invariants(), Ok(()));
        w.assign_squads();
        w.assign_crews();
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_thaw_takes_nobody_off_their_errand_on_dry_land() {
        let mut w = pond();
        let cid = testkit::citizen(&mut w, 2, 2);
        let errand = Some(Errand {
            need: Need::Sleep,
            at: floor(2, 2),
        });
        w.citizens.get_mut(cid).unwrap().errand = errand;
        thaw(&mut w);
        assert_eq!(pos(&w, cid), floor(2, 2));
        assert_eq!(w.citizens.get(cid).unwrap().errand, errand);
    }

    #[test]
    fn the_far_bank_is_brought_home_to_the_stores_however_big_it_is() {
        let mut w = river();
        // The east bank is the bigger one; the west one holds the stores.
        w.stockpile.insert(floor(2, 2));
        w.stockpile.insert(floor(3, 2));
        let cid = testkit::citizen(&mut w, 30, 8);
        w.furniture.insert(floor(31, 8), Furniture::Chair);
        thaw(&mut w);
        assert!(w.connected(pos(&w, cid), floor(2, 2)), "{:?}", pos(&w, cid));
        assert_eq!(pos(&w, cid), floor(14, 8), "the nearest tile of home");
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn with_nothing_built_the_bigger_bank_is_home() {
        let mut w = river();
        let cid = testkit::citizen(&mut w, 2, 8);
        thaw(&mut w);
        assert_eq!(pos(&w, cid), floor(18, 8));
    }

    #[test]
    fn a_camp_across_the_river_with_a_bed_or_a_stockpile_is_left_alone() {
        for bed in [true, false] {
            let mut w = river();
            for x in 0..4 {
                w.stockpile.insert(floor(x, 2));
            }
            if bed {
                w.furniture.insert(floor(31, 8), Furniture::Bed);
            } else {
                w.stockpile.insert(floor(31, 8));
            }
            let cid = testkit::citizen(&mut w, 30, 8);
            thaw(&mut w);
            assert_eq!(pos(&w, cid), floor(30, 8), "bed {bed}");
        }
    }

    #[test]
    fn a_bed_left_on_a_floe_makes_it_no_camp() {
        let mut w = pond();
        w.furniture.insert(floor(20, 8), Furniture::Bed);
        let cid = testkit::citizen(&mut w, 20, 8);
        thaw(&mut w);
        assert!(w.connected(pos(&w, cid), floor(0, 0)));
    }

    #[test]
    fn tame_animals_come_home_but_not_from_a_pasture_and_wild_ones_never() {
        let mut w = river();
        w.stockpile.insert(floor(2, 2));
        let spots = [floor(30, 4), floor(30, 8), floor(30, 12)];
        // A pasture holds animals, not people.
        let herder = testkit::citizen(&mut w, 30, 8);
        w.spawn_animal(spots[0], Species::Fernstag, true);
        w.spawn_animal(spots[1], Species::Fernstag, true);
        w.spawn_animal(spots[2], Species::Fernstag, false);
        w.submit(Command::SetZone {
            area: Area::single(spots[1]),
            zone: Some(ZoneKind::Pasture),
        });
        w.apply_pending();
        thaw(&mut w);
        let at: Vec<Pos> = w.animals.iter().map(|(_, a)| a.pos).collect();
        assert!(w.connected(at[0], floor(2, 2)), "{at:?}");
        assert_eq!(at[1..], spots[1..]);
        assert!(w.connected(pos(&w, herder), floor(2, 2)));
    }

    #[test]
    fn home_is_never_across_a_wall_that_was_there_before_the_thaw() {
        let mut w = climate_world(0, 0);
        for y in 0..16 {
            for z in Z..w.map.size().2 {
                w.map
                    .set(Pos::new(8, y, z), Tile::new(material::STONE, Shape::Wall));
            }
        }
        // A small pool west of the wall, a big one east of it.
        for x in (2..=3).chain(12..=29) {
            for y in 2..=13 {
                let p = floor(x, y);
                w.map.set(p, Tile::new(material::WATER, Shape::Liquid));
                open_above(&mut w, p);
            }
        }
        set_degrees(&mut w, -10);
        w.turn_ice();
        w.stockpile.insert(floor(5, 5));
        let cid = testkit::citizen(&mut w, 20, 8);
        assert!(!w.connected(floor(10, 0), floor(0, 0)));
        assert!(w.ice.tiles.contains(&floor(2, 2)));
        thaw(&mut w);
        assert!(
            w.connected(pos(&w, cid), floor(10, 0)),
            "{:?}",
            pos(&w, cid)
        );
    }

    #[test]
    fn nobody_is_put_on_ice_that_is_still_frozen() {
        let mut w = pond();
        let near = testkit::citizen(&mut w, 10, 8);
        let far = testkit::citizen(&mut w, 12, 8);
        thaw(&mut w);
        assert_eq!(pos(&w, near), floor(10, 8));
        assert_eq!(pos(&w, far), floor(9, 8));
    }

    #[test]
    fn nobody_is_put_on_an_unsafe_or_unseen_tile() {
        type Spoil = fn(&mut World, Pos);
        let spoils: [(&str, Spoil); 6] = [
            ("water", |w, p| {
                w.fluid.depth.insert(p, 3);
            }),
            ("magma", |w, p| {
                w.fluid.magma.insert(p, 3);
            }),
            ("fire", |w, p| {
                w.fires.left.insert(p, 9);
            }),
            ("trap", |w, p| w.install_mechanism(p, MechKind::Trap)),
            ("shut", |w, p| {
                let t = w.map.get(p).unwrap();
                w.map.set(p, t.with_blocked(true));
            }),
            ("unseen", |w, p| {
                let t = w.map.get(p).unwrap();
                w.map.set(p, t.with_revealed(false));
            }),
        ];
        for (what, spoil) in spoils {
            let mut w = pond();
            let cid = testkit::citizen(&mut w, 12, 8);
            for x in [8, 9] {
                for y in 6..=10 {
                    spoil(&mut w, floor(x, y));
                }
            }
            thaw(&mut w);
            assert_eq!(pos(&w, cid), floor(7, 8), "{what}");
        }
    }
}
