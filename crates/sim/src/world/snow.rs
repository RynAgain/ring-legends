//! Snow on the ground. It lies equally deep on everything under the open
//! sky, so one depth does for the whole site, and only the tiles someone
//! took snow from are kept apart. It is there to be seen and taken: nothing
//! walks slower in it or gets wet by it.

use std::collections::BTreeMap;

use super::weather::{Climate, Weather};
use super::{DAY_TICKS, World};
use crate::{DAYS_PER_YEAR, Pos, Shape};

/// The deepest snow lies.
pub const SNOW_MOST: u16 = 1000;
/// Ticks between passes of falling and melting snow.
const PERIOD: u64 = 25;
const PASSES: u64 = DAY_TICKS / PERIOD;
/// What falls in a pass, a fifth of the most in a day.
const FALL: u16 = 20;
/// What a pass melts for each degree above freezing, twice that in rain.
const MELT: u16 = 4;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Snow {
    pub(super) depth: u16,
    /// How much less lies where some was taken.
    pub(super) taken: BTreeMap<Pos, u16>,
    /// Goes up with each tile taken from.
    #[serde(skip)]
    takes: u64,
}

impl Snow {
    fn pass(&mut self, degrees: i32, sky: Weather) {
        if sky == Weather::Snow {
            let over = (self.depth + FALL).saturating_sub(SNOW_MOST);
            self.depth = (self.depth + FALL).min(SNOW_MOST);
            if over > 0 {
                self.taken.retain(|_, less| {
                    *less = less.saturating_sub(over);
                    *less > 0
                });
            }
            return;
        }
        let rain = if sky.falls() { 2 } else { 1 };
        let melt = degrees.clamp(0, 60) as u16 * MELT * rain;
        if melt == 0 || self.depth == 0 {
            return;
        }
        let depth = self.depth.saturating_sub(melt);
        self.depth = depth;
        self.taken.retain(|_, less| {
            *less = (*less).min(depth);
            *less > 0
        });
    }
}

impl World {
    /// How deep snow lies where none was taken, up to [`SNOW_MOST`].
    pub fn snow_depth(&self) -> u16 {
        self.snow.depth
    }

    /// How deep snow lies on the tile at `p`: on floors, stairs, ramps, the
    /// tops of walls and ice, with nothing but air above.
    pub fn snow_at(&self, p: Pos) -> u16 {
        let holds = |s: Shape| !matches!(s, Shape::Open | Shape::Liquid);
        let bare = self.snow.depth == 0 || !self.map.get(p).is_some_and(|t| holds(t.shape()));
        if bare || !self.open_sky(p) {
            return 0;
        }
        self.snow.depth - self.snow.taken.get(&p).copied().unwrap_or(0)
    }

    /// The tiles snow was taken from, and how much less of it lies there.
    pub fn snow_taken(&self) -> &BTreeMap<Pos, u16> {
        &self.snow.taken
    }

    /// Goes up with each tile snow is taken from.
    pub fn snow_takes(&self) -> u64 {
        self.snow.takes
    }

    /// Takes up to `most` of the snow at `p` and says how much that was.
    pub fn take_snow(&mut self, p: Pos, most: u16) -> u16 {
        let got = self.snow_at(p).min(most);
        if got > 0 {
            *self.snow.taken.entry(p).or_default() += got;
            self.snow.takes += 1;
        }
        got
    }

    pub(super) fn run_snow(&mut self) {
        if !self.tick.is_multiple_of(PERIOD) {
            return;
        }
        if let Some(degrees) = self.temperature() {
            let sky = self.weather();
            self.snow.pass(degrees, sky);
        }
    }

    /// The snow of the days before, for a save from before it lay.
    pub(crate) fn snow_from_days_before(&mut self) {
        if let Some(climate) = self.climate() {
            self.snow.depth = depth_by(climate, self.tick);
        }
    }
}

/// How deep the snow of a year before `tick` lies at it.
fn depth_by(climate: Climate, tick: u64) -> u16 {
    let today = tick / DAY_TICKS;
    let mut snow = Snow::default();
    for day in today.saturating_sub(DAYS_PER_YEAR)..=today {
        let (degrees, sky) = (climate.degrees_on(day), climate.weather_on(day));
        let passes = match day {
            d if d == today => tick % DAY_TICKS / PERIOD + 1,
            _ => PASSES,
        };
        (0..passes).for_each(|_| snow.pass(degrees, sky));
    }
    snow.depth
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::{Season, Tile, material};

    fn world(temperature: i8, rain: u8) -> World {
        let mut w = testkit::hall();
        w.world_map.climate = Some(Climate { temperature, rain });
        w
    }

    fn open_above(w: &mut World, p: Pos) {
        for z in p.z + 1..w.map.size().2 {
            let air = Tile::new(material::STONE, Shape::Open);
            w.map.set(Pos::new(p.x, p.y, z), air);
        }
    }

    /// Each day's depth at its end, for `days` days.
    fn depths(w: &mut World, days: u64) -> Vec<u16> {
        (0..days)
            .map(|d| {
                for t in 0..DAY_TICKS {
                    w.tick = d * DAY_TICKS + t;
                    w.run_snow();
                }
                w.snow.depth
            })
            .collect()
    }

    #[test]
    fn snow_builds_up_while_it_snows_and_melts_by_warmth() {
        let mut w = world(5, 60);
        let depth = depths(&mut w, 2 * DAYS_PER_YEAR);
        let mut melted = false;
        for d in 1..depth.len() {
            w.tick = d as u64 * DAY_TICKS;
            let (was, is) = (depth[d - 1], depth[d]);
            match (w.weather(), w.temperature().unwrap()) {
                (Weather::Snow, _) => assert!(is > was || is == SNOW_MOST),
                (_, ..=0) => assert_eq!(is, was, "frost keeps it"),
                (_, warm) if was > 0 => {
                    assert!(is < was, "day {d}");
                    melted |= warm < 4 && is > 0;
                }
                _ => assert_eq!(is, 0),
            }
        }
        assert!(melted, "a mild day leaves some");
        let in_season = |s: Season| {
            let days = (0..).zip(&depth);
            let of = days.filter(|(d, _)| Season::at(d * DAY_TICKS) == s);
            of.map(|(_, &d)| d).max().unwrap()
        };
        assert_eq!(in_season(Season::Summer), 0);
        assert!(in_season(Season::Winter) > 400);
    }

    #[test]
    fn snow_lies_only_under_the_open_sky() {
        let (open, roofed) = (Pos::new(3, 3, Z), Pos::new(4, 4, Z));
        let water = Pos::new(5, 3, Z);
        let mut w = world(-20, 50);
        open_above(&mut w, open);
        open_above(&mut w, water);
        w.map.set(water, Tile::new(material::WATER, Shape::Liquid));
        w.snow.depth = 300;
        assert_eq!(w.snow_at(open), 300);
        assert_eq!(w.snow_at(roofed), 0);
        assert_eq!(w.snow_at(open.offset(0, 0, 1)), 0, "none hangs in the air");
        assert_eq!(w.snow_at(water), 0, "open water swallows it");
        w.map.set(water, Tile::new(material::ICE, Shape::Floor));
        assert_eq!(w.snow_at(water), 300);
    }

    #[test]
    fn a_tile_stays_bare_where_snow_was_taken_until_it_snows_again() {
        let p = Pos::new(3, 3, Z);
        let mut w = world(-20, 50);
        open_above(&mut w, p);
        w.snow.depth = 300;
        assert_eq!(w.take_snow(p, 200), 200);
        assert_eq!(w.take_snow(p, 200), 100, "no more than lies there");
        assert_eq!((w.snow_at(p), w.take_snow(p, 9)), (0, 0));
        w.snow.pass(-5, Weather::Clear);
        assert_eq!(w.snow_at(p), 0);
        w.snow.pass(-5, Weather::Snow);
        assert_eq!((w.snow_at(p), w.snow.depth), (FALL, 300 + FALL));
        for _ in 0..SNOW_MOST / FALL {
            w.snow.pass(-5, Weather::Snow);
        }
        assert_eq!(w.snow_at(p), SNOW_MOST, "it fills up again");
        assert!(w.snow.taken.is_empty());
        w.take_snow(p, 50);
        while w.snow.depth > 0 {
            w.snow.pass(5, Weather::Clear);
            assert!(w.snow_at(p) <= w.snow.depth);
        }
        assert!(w.snow.taken.is_empty(), "nothing is kept once it is gone");
    }

    #[test]
    fn an_old_save_has_the_snow_of_the_days_before() {
        for (temperature, rain) in [(-12, 60), (2, 50), (6, 80), (25, 50)] {
            let mut w = world(temperature, rain);
            for t in 0..DAY_TICKS * 155 + 60 {
                w.tick = t;
                w.run_snow();
            }
            let depth = w.snow.depth;
            w.snow = Snow::default();
            for version in [102, 103, 106] {
                let old = World::load_bytes(&w.save_bytes_as(version)).expect("an old save loads");
                assert_eq!(old.snow.depth, depth, "{temperature} C, version {version}");
            }
            w.snow.depth = depth;
            w.snow.taken.insert(Pos::new(3, 4, 5), 7);
            let new = World::load_bytes(&w.save_bytes()).expect("loads");
            assert_eq!(new.state_hash(), w.state_hash());
        }
    }
}
