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
