//! Weather. Each day is clear, rain, snow or a storm, drawn from the
//! site's climate with a seed of the day, so it needs no saved state: the
//! same tick always gives the same sky and wind. Rain and snow fall only on tiles
//! open to the sky. A cold spell freezes the surface of lakes into ice,
//! which citizens walk on and which thaws again in warm days.
//!
//! A world with no climate (no atlas behind it) has fair weather and no ice.

use std::collections::BTreeSet;

use super::World;
use crate::{DAY_TICKS, Map, Pos, Rng, Season, Shape, Tile, material};

const SALT: u64 = 0x7e47_4e12_5ca1_0d33;
/// Degrees added to the site's yearly average in each season.
const SEASON_WARMTH: [i32; 4] = [0, 10, 0, -12];
/// Days vary by up to this many degrees either way.
const SWING: i32 = 4;
/// Lakes freeze on a day this cold or colder, and thaw on one this warm.
const FREEZE_AT: i32 = -3;
const THAW_AT: i32 = 3;
/// Share of days with precipitation at a site with rain 100.
const WETTEST: f32 = 0.6;
/// Share of warm wet days that are storms.
const STORMY: f32 = 0.2;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
        let climate = self.climate()?;
        let season = Season::at(self.tick) as usize;
        let mut rng = Rng::mixed((self.tick / DAY_TICKS) ^ SALT);
        let swing = rng.range_i32(-SWING, SWING + 1);
        Some(i32::from(climate.temperature) + SEASON_WARMTH[season] + swing)
    }

    pub fn weather(&self) -> Weather {
        let (Some(climate), Some(degrees)) = (self.climate(), self.temperature()) else {
            return Weather::Clear;
        };
        let mut rng = Rng::mixed((self.tick / DAY_TICKS) ^ SALT ^ 1);
        if !rng.chance(f32::from(climate.rain) / 100.0 * WETTEST) {
            Weather::Clear
        } else if degrees <= 0 {
            Weather::Snow
        } else if rng.chance(STORMY) {
            Weather::Storm
        } else {
            Weather::Rain
        }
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
                    self.close_tile(p, water, landing);
                } else {
                    self.map.set(p, water);
                }
                self.ice.tiles.remove(&p);
                changed = true;
            }
        }
        if changed {
            self.reach_changed();
        }
    }

    fn reach_changed(&mut self) {
        self.reach.rebuild(&self.map);
        self.reach_version += 1;
    }
}

impl World {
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
    use super::super::build::Site;
    use super::super::testkit::{self, Z};
    use super::super::{Furniture, Mech, Piece, animals::Species};
    use super::*;
    use crate::ThoughtKind;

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
                14, 12, 6, 11, 6, 13, 10, 14, 10, 8, 8, 10, 13, 14, 13, 7, 14, 14, 10, 6, 19, 23,
                16, 24, 17, 20, 16, 20, 19, 23, 19, 18, 17, 19, 17, 20, 18, 16, 16, 18, 6, 10, 13,
                7, 9, 9, 9, 9, 12, 12, 11, 6, 13, 13, 9, 7, 8, 12, 10, 12, -4, 1, -3, -2, -2, -1,
                0, -6, -3, -4, -4, -5, -3, -3, -3, -5, -2, -4, -5, 0
            ]
        );
    }

    #[test]
    fn the_weather_of_a_day_is_drawn_from_the_climate() {
        let mut w = climate_world(10, 100);
        assert_eq!(
            letters(&mut w, 160),
            "crcrcctcctrcccccccrccrccrcrcrcrctrccrrtrtrrrrcccrcrrrctccccrrrrtrrcccrtrtccrccrrcrctrcccrccrrrtcrcrctrrcrcrrccrrrrrrcrcrcsrscsssssstcsssccscsssssssscssccccccssc"
        );
        let mut w = climate_world(-5, 50);
        assert_eq!(
            letters(&mut w, 160),
            "cccsccsccccccccccccccsccsccccccccsccccssccrrccccccrcccccccccrrctcrcccrtccccccccrcsccccccsccscsccscscccsccccsccscsccscccscscscsscscsscccccccccssscscsccsccccccscc"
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
                material: None,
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
}
