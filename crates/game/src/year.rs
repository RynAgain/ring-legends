//! How far along the year the land looks: by the warmth of the last weeks
//! rather than the calendar, in steps of a few days.

use sim::{DAY_TICKS, DAYS_PER_YEAR, SNOW_MOST, World};

/// The look of the whole site. All zero is high summer, as is a site
/// without a climate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Year {
    /// How much has died back: leaves fallen and grass withered, to 4.
    pub bare: u8,
    /// How far leaves have turned, to 4.
    pub turn: u8,
    /// New green and flowers, to 2.
    pub fresh: u8,
    /// Yellowed by heat and want of rain, to 3.
    pub dry: u8,
    /// How much of the ground snow hides, to 4, which is all of it.
    pub cover: u8,
}

/// Snow this deep and deeper is the next cover.
const COVERS: [u16; 4] = [1, SNOW_MOST / 16, SNOW_MOST / 5, SNOW_MOST * 2 / 5];

/// How much of the ground snow of this depth hides.
pub fn cover(depth: u16) -> u8 {
    COVERS.iter().filter(|&&from| depth >= from).count() as u8
}

/// Days the warmth is averaged over, and those it takes to be dry.
const LATELY: i64 = 10;
const DROUGHT: i64 = 20;
/// Days into the year of the middle of summer and of winter.
const MIDSUMMER: i64 = 60;
const MIDWINTER: i64 = 140;
const YEAR: i64 = DAYS_PER_YEAR as i64;
/// Days over which what is left of one half of the year gives way to the
/// other half.
const PASSING: i64 = 12;

/// The same parts as [`Year`], of 0 to 1 each.
type Parts = [f32; 3];

/// How far `at` has come from `from` to `to`.
fn way(at: f32, from: f32, to: f32) -> f32 {
    ((at - from) / (to - from)).clamp(0.0, 1.0)
}

struct Site<'a> {
    world: &'a World,
    mean: f32,
}

impl Site<'_> {
    fn warmth(&self, day: i64, over: i64) -> f32 {
        let on = |d: i64| {
            // The days before the founding were like those of the next year.
            let day = if d < 0 { d + YEAR } else { d };
            self.world.warmth_on(day as u64).unwrap_or(0)
        };
        let sum: i32 = (day - over + 1..=day).map(on).sum();
        sum as f32 / (over * 100) as f32
    }

    /// Leaves fallen, turned and new on a day of the half of the year that
    /// began on `start`. Only the coldest or warmest yet counts, so nothing
    /// that has turned goes back in a mild week.
    fn half(&self, start: i64, day: i64, cooling: bool) -> Parts {
        let days = (start..=day).map(|d| self.warmth(d, LATELY));
        let summer = self.mean + 11.0;
        // Where no frost comes leaves stay on, and green.
        let sheds = way(self.mean, 19.0, 15.0);
        if cooling {
            let at = days.fold(f32::MAX, f32::min);
            let by = at - (summer - 18.5).min(0.0);
            [way(by, 9.0, 3.0) * sheds, way(by, 17.0, 11.0) * sheds, 0.0]
        } else {
            let at = days.fold(f32::MIN, f32::max);
            let by = at - (summer - 14.0).min(0.0);
            let new = way(by, 5.0, 8.0) * (1.0 - way(by, 13.0, 17.0));
            [way(by, 8.0, 2.0) * sheds, 0.0, new]
        }
    }

    fn parts(&self, day: i64) -> Parts {
        let past = |mid: i64| (day - mid).rem_euclid(YEAR);
        let cooling = past(MIDSUMMER) < past(MIDWINTER);
        let gone = past(MIDSUMMER).min(past(MIDWINTER));
        let now = self.half(day - gone, day, cooling);
        if gone >= PASSING {
            return now;
        }
        let end = day - gone - 1;
        let was = self.half(end - YEAR / 2 + 1, end, !cooling);
        let share = (gone + 1) as f32 / (PASSING + 1) as f32;
        [0, 1, 2].map(|i| was[i] + (now[i] - was[i]) * share)
    }
}

impl Year {
    pub fn of(world: &World) -> Year {
        Year {
            cover: cover(world.snow_depth()),
            ..Year::on(world, world.tick() / DAY_TICKS)
        }
    }

    /// The look of a day counted from the founding, without snow.
    fn on(world: &World, day: u64) -> Year {
        let Some(climate) = world.world_map().climate else {
            return Year::default();
        };
        let site = Site {
            world,
            mean: f32::from(climate.temperature),
        };
        let day = day as i64;
        let [bare, turn, fresh] = site.parts(day);
        let hot = way(site.warmth(day, DROUGHT), 15.0, 26.0);
        let dry = hot * way(f32::from(climate.rain), 65.0, 25.0);
        let step = |part: f32, most: f32| (part * most).round() as u8;
        Year {
            bare: step(bare, 4.0),
            turn: step(turn, 4.0),
            fresh: step(fresh, 2.0),
            dry: step(dry, 3.0),
            cover: 0,
        }
    }

    /// This look with no snow on it.
    pub fn tone(self) -> Year {
        Year { cover: 0, ..self }
    }

    /// Whether unripe fruit hangs on what bears it.
    pub fn sets_fruit(self) -> bool {
        self.fresh == 0 && self.bare == 0
    }

    /// The parts as shares of 1.
    pub fn bare(self) -> f32 {
        f32::from(self.bare) / 4.0
    }

    pub fn turn(self) -> f32 {
        f32::from(self.turn) / 4.0
    }

    pub fn fresh(self) -> f32 {
        f32::from(self.fresh) / 2.0
    }

    pub fn dry(self) -> f32 {
        f32::from(self.dry) / 3.0
    }
}

/// [`Year::of`], worked out once a day.
#[derive(Default)]
pub struct Almanac(Option<((u64, u64), Year)>);

impl Almanac {
    /// The look of `world`, which the sim of `era` holds.
    pub fn year(&mut self, era: u64, world: &World) -> Year {
        let key = (era, world.tick() / DAY_TICKS);
        if self.0.is_none_or(|(was, _)| was != key) {
            self.0 = Some((key, Year::of(world)));
        }
        let (_, year) = self.0.expect("just set");
        Year {
            cover: cover(world.snow_depth()),
            ..year
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Climate, Map, Shape, Tile, material};

    fn world(temperature: i8, rain: u8) -> World {
        let map = Map::new(2, 2, 2, Tile::new(material::STONE, Shape::Wall));
        let mut world = World::new(map);
        let mut lands = world.world_map().clone();
        lands.climate = Some(Climate { temperature, rain });
        world.set_world_map(lands);
        world
    }

    fn years(temperature: i8, rain: u8) -> Vec<Year> {
        let w = world(temperature, rain);
        (0..20 * DAYS_PER_YEAR).map(|d| Year::on(&w, d)).collect()
    }

    /// How much of a part there is in each season, of 1 at most.
    fn by_season(days: &[Year], part: impl Fn(Year) -> f32) -> [f32; 4] {
        [0, 1, 2, 3].map(|season| {
            let of = days.chunks(40).skip(season).step_by(4).flatten();
            let (sum, count) = of.fold((0.0, 0), |(s, n), &y| (s + part(y), n + 1));
            sum / count as f32
        })
    }

    #[test]
    fn a_warm_land_stays_green_and_a_cold_one_is_bare_for_longer() {
        let lands = [(24, 8), (16, 25), (10, 50), (-2, 50), (-10, 30)];
        let bare = lands.map(|(warm, rain)| by_season(&years(warm, rain), Year::bare));
        let [desert, steppe, meadow, mountains, tundra] = bare;
        assert_eq!(desert, [0.0; 4]);
        assert!(steppe[3] > 0.2 && steppe[3] < 0.8 && meadow[3] > 0.8);
        for land in [steppe, meadow, mountains, tundra] {
            assert!(land[1] < 0.05, "{land:?}");
        }
        assert!(meadow[0] < 0.4 && mountains[0] > 0.5 && tundra[0] > 0.5);
    }

    #[test]
    fn leaves_turn_early_where_it_is_cold() {
        let turns = [-10, 10, 16].map(|warm| {
            let days = years(warm, 50);
            let first = days.chunks(DAYS_PER_YEAR as usize).map(|year| {
                let after = year.iter().skip(MIDSUMMER as usize);
                after.take_while(|y| y.turn == 0).count()
            });
            first.sum::<usize>() / 20
        });
        assert!(turns[0] + 3 < turns[1], "{turns:?}");
        assert!(turns[1] + 5 < turns[2], "{turns:?}");
    }

    #[test]
    fn only_heat_without_rain_yellows_a_land() {
        let dry = |warm, rain| by_season(&years(warm, rain), Year::dry)[1];
        assert!(dry(16, 25) > 0.7, "steppe");
        assert!(dry(10, 50) < 0.3 && dry(14, 80) == 0.0);
    }

    #[test]
    fn the_land_turns_in_few_steps_and_never_back() {
        for (warm, rain) in [(-10, 30), (0, 50), (10, 50), (16, 25), (24, 8)] {
            let days = years(warm, rain);
            let steps = days.windows(2).filter(|d| d[0] != d[1]).count();
            assert!(steps <= 24 * 20, "{warm}: {steps} in 20 years");
            for year in days.chunks(DAYS_PER_YEAR as usize) {
                let autumn = (MIDSUMMER + PASSING) as usize..MIDWINTER as usize;
                let leaves = year[autumn].windows(2);
                assert!(leaves.clone().all(|d| d[0].bare <= d[1].bare), "{warm}");
                assert!(leaves.clone().all(|d| d[0].turn <= d[1].turn), "{warm}");
            }
        }
    }

    #[test]
    fn snow_covers_more_the_deeper_it_lies() {
        assert_eq!([0, 1, 100, 250, 1000].map(cover), [0, 1, 2, 3, 4]);
    }
}
