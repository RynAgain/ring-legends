//! Weather. Each day is clear, rain, snow or a storm, drawn from the
//! site's climate with a seed of the day, so it needs no saved state: the
//! same tick always gives the same sky. Rain and snow fall only on tiles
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
    fn climate(&self) -> Option<Climate> {
        self.world_map.climate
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

    /// Melts the ice nobody stands on and nothing was built on.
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
                && !self.sites.contains_key(&p)
                && !self.piles.contains_key(&p)
            {
                self.map.set(
                    p,
                    Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
                );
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
    use super::*;
    use crate::DAYS_PER_YEAR;
    use crate::world::testkit::{Z, hall};

    fn sky(temperature: i8, rain: u8) -> (String, String) {
        let mut w = hall();
        w.world_map.climate = Some(Climate { temperature, rain });
        let mut degrees = String::new();
        let mut skies = String::new();
        for day in 0..DAYS_PER_YEAR {
            w.tick = u64::from(day) * DAY_TICKS;
            degrees.push_str(&format!("{},", w.temperature().expect("climate")));
            skies.push(match w.weather() {
                Weather::Clear => 'c',
                Weather::Rain => 'r',
                Weather::Snow => 's',
                Weather::Storm => 't',
            });
        }
        (degrees, skies)
    }

    const WARM_DEGREES: &str = "14,14,12,9,6,7,11,14,6,9,13,9,10,6,14,7,10,7,8,6,18,23,20,19,23,17,24,19,23,18,17,20,24,16,24,24,20,18,16,21,9,9,13,7,6,9,14,14,7,7,10,12,6,8,10,11,9,9,13,13,-3,1,-4,-3,-5,1,-3,-4,-5,-6,-2,-6,-4,0,-6,-4,-6,1,-4,-6,";
    const WARM_SKIES: &str =
        "crcrcctcctrcccccccrccrccrcrcrcrctrccrrtrtrrrrcccrcrrrctccccrsrsssrcccssssccsccss";
    const COLD_DEGREES: &str = "-6,-6,-8,-11,-14,-13,-9,-6,-14,-11,-7,-11,-10,-14,-6,-13,-10,-13,-12,-14,-2,3,0,-1,3,-3,4,-1,3,-2,-3,0,4,-4,4,4,0,-2,-4,1,-11,-11,-7,-13,-14,-11,-6,-6,-13,-13,-10,-8,-14,-12,-10,-9,-11,-11,-7,-7,-23,-19,-24,-23,-25,-19,-23,-24,-25,-26,-22,-26,-24,-20,-26,-24,-26,-19,-24,-26,";
    const COLD_SKIES: &str =
        "cccsccsccccccccccccccrccrccccccccsccccsrccssccccccscccccccccsscscscccssccccccccs";

    #[test]
    fn days_follow_the_climate_and_season() {
        assert_eq!(sky(10, 100), (WARM_DEGREES.into(), WARM_SKIES.into()));
        assert_eq!(sky(-10, 50), (COLD_DEGREES.into(), COLD_SKIES.into()));
    }

    #[test]
    fn no_climate_means_fair_weather_and_no_degrees() {
        let w = hall();
        assert_eq!(w.temperature(), None);
        assert_eq!(w.weather(), Weather::Clear);
        assert!(!w.exposed(Pos::new(3, 3, Z)));
    }

    #[test]
    fn the_weather_has_words_and_effects() {
        let all = [Weather::Clear, Weather::Rain, Weather::Snow, Weather::Storm];
        assert_eq!(all.map(Weather::words), ["Clear", "Rain", "Snow", "Storm"]);
        assert_eq!(all.map(Weather::falls), [false, true, true, true]);
        assert_eq!(all.map(Weather::douse), [0.0, 0.5, 0.25, 1.0]);
        assert_eq!(all.map(Weather::spread_left), [1.0, 0.5, 0.5, 0.25]);
    }

    #[test]
    fn open_sky_needs_open_air_all_the_way_up() {
        let mut w = hall();
        let top = w.map.size().2;
        let p = Pos::new(3, 3, Z);
        assert!(!open_sky(&w.map, p));
        for z in Z + 1..top {
            w.map
                .set(Pos::new(3, 3, z), Tile::new(material::STONE, Shape::Open));
        }
        assert!(open_sky(&w.map, p));
        assert!(w.open_sky(p));
        assert!(open_sky(&w.map, Pos::new(3, 3, top - 1)));
        w.map.set(
            Pos::new(3, 3, top - 1),
            Tile::new(material::STONE, Shape::Floor),
        );
        assert!(!open_sky(&w.map, p));
        assert!(!open_sky(&w.map, Pos::new(50, 3, Z)));
    }

    #[test]
    fn ice_flags_and_tiles_are_reported() {
        let mut w = hall();
        let p = Pos::new(3, 3, Z);
        assert!(!w.frozen());
        assert!(!w.is_ice(p));
        w.ice.frozen = true;
        w.ice.tiles.insert(p);
        assert!(w.frozen());
        assert!(w.is_ice(p));
        assert!(!w.is_ice(Pos::new(4, 3, Z)));
    }

    fn on_day(w: &mut World, want: Weather) {
        w.world_map.climate = Some(Climate {
            temperature: 10,
            rain: 100,
        });
        w.tick = (0..DAYS_PER_YEAR)
            .map(|d| u64::from(d) * DAY_TICKS)
            .find(|&t| {
                w.tick = t;
                w.weather() == want
            })
            .expect("such a day");
    }

    fn open_above(w: &mut World, p: Pos) {
        for z in p.z + 1..w.map.size().2 {
            w.map.set(
                Pos::new(p.x, p.y, z),
                Tile::new(material::STONE, Shape::Open),
            );
        }
    }

    #[test]
    fn weather_falls_only_where_the_sky_is_open() {
        let (open, roofed) = (Pos::new(3, 3, Z), Pos::new(6, 3, Z));
        let mut w = hall();
        open_above(&mut w, open);
        assert!(w.open_sky(open));
        assert!(!w.open_sky(roofed));
        on_day(&mut w, Weather::Clear);
        assert!(!w.exposed(open));
        assert_eq!(w.douse_at(open), 0.0);
        assert_eq!(w.spread_left_at(open), 1.0);
        on_day(&mut w, Weather::Rain);
        assert!(w.exposed(open));
        assert!(!w.exposed(roofed));
        assert_eq!(w.douse_at(open), 0.5);
        assert_eq!(w.douse_at(roofed), 0.0);
        assert_eq!(w.spread_left_at(open), 0.5);
        assert_eq!(w.spread_left_at(roofed), 1.0);
        assert_eq!(
            w.weather_thought(open),
            Some(crate::world::ThoughtKind::SoakedInRain)
        );
        assert_eq!(w.weather_thought(roofed), None);
        on_day(&mut w, Weather::Storm);
        assert_eq!(
            w.weather_thought(open),
            Some(crate::world::ThoughtKind::SoakedInRain)
        );
        assert_eq!(w.weather_thought(roofed), None);
        on_day(&mut w, Weather::Snow);
        assert_eq!(
            w.weather_thought(open),
            Some(crate::world::ThoughtKind::Cold)
        );
        assert_eq!(w.weather_thought(roofed), None);
        on_day(&mut w, Weather::Clear);
        assert_eq!(w.weather_thought(open), None);
    }

    #[test]
    fn frozen_ground_needs_a_freeze_and_open_sky() {
        let (open, roofed) = (Pos::new(3, 3, Z), Pos::new(6, 3, Z));
        let mut w = hall();
        open_above(&mut w, open);
        assert!(!w.ground_frozen(open));
        w.ice.frozen = true;
        assert!(w.ground_frozen(open));
        assert!(!w.ground_frozen(roofed));
        w.ice.frozen = false;
        assert!(!w.ground_frozen(roofed));
    }

    fn lake(w: &mut World, at: &[Pos]) {
        for &p in at {
            w.map.set(
                p,
                Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
            );
            open_above(w, p);
        }
    }

    fn day_at(w: &mut World, degrees: i32) {
        w.world_map.climate = Some(Climate {
            temperature: 10,
            rain: 0,
        });
        w.tick = (0..DAYS_PER_YEAR)
            .map(|d| u64::from(d) * DAY_TICKS)
            .find(|&t| {
                w.tick = t;
                w.temperature() == Some(degrees)
            })
            .expect("such a day");
    }

    #[test]
    fn lakes_freeze_at_minus_three_and_hold_until_warm() {
        let mut w = hall();
        let (a, roofed) = (Pos::new(3, 3, Z), Pos::new(6, 3, Z));
        lake(&mut w, &[a, roofed]);
        w.map
            .set(roofed.up(), Tile::new(material::STONE, Shape::Floor));
        day_at(&mut w, -2);
        w.turn_ice();
        assert!(!w.frozen());
        day_at(&mut w, -3);
        let reach = w.reach_version;
        w.turn_ice();
        assert!(w.frozen());
        assert!(w.is_ice(a));
        assert!(!w.is_ice(roofed));
        assert_eq!(w.map.get(a).map(|t| t.material()), Some(material::ICE));
        assert_eq!(
            w.map.get(roofed).map(|t| t.material()),
            Some(material::WATER)
        );
        assert_eq!(w.reach_version, reach + 1);
        w.turn_ice();
        assert_eq!(w.reach_version, reach + 1);
        day_at(&mut w, 1);
        w.turn_ice();
        assert!(w.frozen());
        day_at(&mut w, 6);
        w.turn_ice();
        assert!(!w.frozen());
        assert!(!w.is_ice(a));
        assert_eq!(w.map.get(a).map(|t| t.material()), Some(material::WATER));
        assert_eq!(w.reach_version, reach + 2);
    }

    #[test]
    fn thaws_leave_ice_that_is_in_use() {
        use crate::world::build::{Piece, Site};
        use crate::world::{Furniture, testkit};
        let mut w = hall();
        let spots: Vec<Pos> = (0..6).map(|i| Pos::new(3 + i, 3, Z)).collect();
        lake(&mut w, &spots);
        day_at(&mut w, -3);
        w.turn_ice();
        assert!(spots.iter().all(|&p| w.is_ice(p)));
        w.furniture.insert(spots[1], Furniture::Bed);
        w.sites.insert(
            spots[2],
            Site {
                piece: Piece::Stair,
                delivered: Default::default(),
                builder: None,
                progress: 0,
                item: None,
            },
        );
        w.submit(crate::Command::AddGoods {
            at: spots[3],
            material: material::WOOD,
            amount: 1,
        });
        w.step();
        testkit::citizen(&mut w, 3, 3);
        w.map
            .set(spots[5], Tile::new(material::STONE, Shape::Floor));
        day_at(&mut w, 6);
        w.turn_ice();
        let kept: Vec<bool> = spots.iter().map(|&p| w.is_ice(p)).collect();
        assert_eq!(kept, [true, true, true, true, false, false]);
        assert_eq!(
            w.map.get(spots[4]).map(|t| t.material()),
            Some(material::WATER)
        );
        assert_eq!(
            w.map.get(spots[5]).map(|t| t.material()),
            Some(material::STONE)
        );
        w.turn_ice();
        assert!(w.is_ice(spots[0]));
    }

    fn step_cooldown(w: &mut World, to: Pos) -> u32 {
        let c = super::super::testkit::citizen(w, 3, 8);
        let citizen = w.citizens.get_mut(c).unwrap();
        citizen.path = vec![to];
        w.move_citizens();
        let citizen = w.citizens.get(c).unwrap();
        assert_eq!(citizen.pos, to);
        let cooldown = citizen.move_cooldown;
        w.citizens.remove(c);
        cooldown
    }

    #[test]
    fn snow_slows_a_step_into_the_open_by_a_tick() {
        let (open, roofed) = (Pos::new(4, 8, Z), Pos::new(2, 8, Z));
        let mut w = hall();
        open_above(&mut w, open);
        on_day(&mut w, Weather::Clear);
        let base = step_cooldown(&mut w, open);
        assert_eq!(step_cooldown(&mut w, roofed), base);
        on_day(&mut w, Weather::Snow);
        assert_eq!(step_cooldown(&mut w, open), base + 1);
        assert_eq!(step_cooldown(&mut w, roofed), base);
    }
}
