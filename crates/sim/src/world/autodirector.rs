//! The auto fort's director (see AUTOFORT-DIRECTOR.md): one phase for the
//! whole colony, read once a day, that sets what the parts aim at. The
//! parts still fix their own shortfalls; the director decides how hard
//! each pushes and which levels rooms go on (the Favour setting).

use super::autodefence::defence_state;
use super::autofort::AutoPart;
use super::autoplan::{RoomFor, distance};
use super::{Fnv, World};
use crate::{DAY_TICKS, Pos, WAVE_WEALTH, ZoneKind};

/// Tick of the day the director reads the colony, before the first part.
const DIRECTOR_PASS: u64 = 5;
/// Days a phase lasts before it may move on. A starving colony drops back
/// at once.
const MIN_DAYS: u64 = 3;
/// Days of food and drink that let the colony grow.
const STOCK_OK_DAYS: u32 = 5;
/// Days of food or drink left below which the colony goes back to basics.
const STOCK_LOW_DAYS: u32 = 2;
/// Citizens at which the colony counts as worth defending.
const FORTIFY_PEOPLE: usize = 15;
/// Wealth at which it counts as worth raiding.
const FORTIFY_WEALTH: u64 = 4 * WAVE_WEALTH;

/// What the colony is working toward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    /// The first beds and a roof, on the surface.
    Found,
    /// Everyone slept and fed before anything else.
    Settle,
    /// Room for migrants: more rooms a day, more spare beds.
    Grow,
    /// One way in, a shelter, an alert that raises itself.
    Fortify,
    /// Settled and safe: dig down and spread.
    Deep,
}

impl Phase {
    pub const ALL: [Phase; 5] = [
        Phase::Found,
        Phase::Settle,
        Phase::Grow,
        Phase::Fortify,
        Phase::Deep,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Phase::Found => "Found",
            Phase::Settle => "Settle",
            Phase::Grow => "Grow",
            Phase::Fortify => "Fortify",
            Phase::Deep => "Deep",
        }
    }

    /// What the parts are asked to do in it.
    pub fn goal(self) -> &'static str {
        match self {
            Phase::Found => "first beds, on the surface",
            Phase::Settle => "beds, food and drink for everyone",
            Phase::Grow => "rooms ahead of migrants",
            Phase::Fortify => "one way in, a shelter, an alert",
            Phase::Deep => "dig down and spread",
        }
    }

    /// Rooms a day, digs a day, mining jobs a day and spare beds, for the
    /// parts that take them from the director.
    fn profile(self) -> Profile {
        let (layout, dig, mining, spare_beds) = match self {
            Phase::Found => (1, 1, 3, 2),
            Phase::Settle => (1, 1, 3, 2),
            Phase::Grow => (2, 1, 2, 4),
            Phase::Fortify => (1, 1, 3, 2),
            Phase::Deep => (2, 2, 2, 3),
        };
        Profile {
            layout,
            dig,
            mining,
            spare_beds,
        }
    }
}

struct Profile {
    layout: u8,
    dig: u8,
    mining: u8,
    spare_beds: usize,
}

/// Where a kind of room goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Favour {
    /// The surface level first.
    Surface,
    /// Levels under the surface first.
    DugIn,
    /// Whichever level is nearest the colony's core.
    Mixed,
}

impl Favour {
    pub const ALL: [Favour; 3] = [Favour::Surface, Favour::DugIn, Favour::Mixed];

    pub fn name(self) -> &'static str {
        match self {
            Favour::Surface => "Surface",
            Favour::DugIn => "Dug-in",
            Favour::Mixed => "Mixed",
        }
    }

    fn default_for(room: RoomFor) -> Favour {
        match room {
            RoomFor::Beds => Favour::DugIn,
            RoomFor::Seats | RoomFor::Store => Favour::Mixed,
            RoomFor::Bay => Favour::Surface,
        }
    }
}

/// What the director reads each day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reading {
    pub people: usize,
    /// Beds short of the people, spare beds not counted.
    pub beds_short: usize,
    /// Bedroom and dormitory zones, furnished or not.
    pub bedrooms_zoned: usize,
    pub food_days: Option<u32>,
    pub drink_days: Option<u32>,
    pub wealth: u64,
    /// Sieges and raids seen so far.
    pub threats: u32,
    /// Sieges and raids seen since the phase began.
    pub new_threats: u32,
    pub ways_in: usize,
    pub sheltered: bool,
    pub days_in_phase: u64,
}

impl Reading {
    fn starving(&self) -> bool {
        let low = |d: Option<u32>| d.is_some_and(|d| d < STOCK_LOW_DAYS);
        low(self.food_days) || low(self.drink_days)
    }

    fn fed(&self) -> bool {
        let ok = |d: Option<u32>| d.is_none_or(|d| d >= STOCK_OK_DAYS);
        ok(self.food_days) && ok(self.drink_days)
    }
}

/// The phase the colony moves to, and why, if the reading says it should.
pub(super) fn next_phase(phase: Phase, r: &Reading) -> Option<(Phase, &'static str)> {
    let rested = r.days_in_phase >= MIN_DAYS;
    if r.starving() && !matches!(phase, Phase::Found | Phase::Settle) {
        return Some((Phase::Settle, "Food or drink is running out"));
    }
    match phase {
        Phase::Found => {
            let housed = r.beds_short == 0 || r.bedrooms_zoned * 2 >= r.people;
            (r.people > 0 && housed).then_some((Phase::Settle, "Bedrooms are made"))
        }
        Phase::Settle if r.beds_short > 0 && r.bedrooms_zoned == 0 => {
            Some((Phase::Found, "No bedroom is left"))
        }
        Phase::Settle => {
            (rested && r.fed()).then_some((Phase::Grow, "Food and drink last five days"))
        }
        Phase::Grow if !rested => None,
        Phase::Grow => {
            if r.threats > 0 {
                Some((Phase::Fortify, "A raid or siege has come"))
            } else if r.wealth >= FORTIFY_WEALTH {
                Some((Phase::Fortify, "The colony is worth raiding"))
            } else if r.people >= FORTIFY_PEOPLE {
                Some((Phase::Fortify, "The colony is big enough to defend"))
            } else {
                None
            }
        }
        Phase::Fortify => (rested && r.ways_in <= 1 && r.sheltered)
            .then_some((Phase::Deep, "One way in and a shelter")),
        Phase::Deep => {
            if r.new_threats > 0 {
                Some((Phase::Fortify, "A new raid or siege has come"))
            } else if r.ways_in > 1 {
                Some((Phase::Fortify, "A second way in is open"))
            } else {
                None
            }
        }
    }
}

const ROOMS: usize = 4;

fn room_index(room: RoomFor) -> usize {
    RoomFor::ALL
        .iter()
        .position(|&r| r == room)
        .expect("listed")
}

/// The director's saved state.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Director {
    phase: Phase,
    since: u64,
    why: String,
    /// The level the colony began on, the top of its ground.
    surface: Option<i32>,
    favour: [Favour; ROOMS],
    sieges_seen: u32,
    raids_seen: u32,
    siege_on: bool,
    raid_on: bool,
    /// Sieges and raids seen when the phase began.
    mark: u32,
}

impl Default for Director {
    fn default() -> Self {
        Director {
            phase: Phase::Found,
            since: 0,
            why: "The colony is new".to_string(),
            surface: None,
            favour: RoomFor::ALL.map(Favour::default_for),
            sieges_seen: 0,
            raids_seen: 0,
            siege_on: false,
            raid_on: false,
            mark: 0,
        }
    }
}

impl Director {
    pub(super) fn hash_into(&self, h: &mut Fnv) {
        h.write(self.phase as u64);
        h.write(self.since);
        for b in self.why.bytes() {
            h.write(u64::from(b));
        }
        h.write(self.surface.map_or(u64::MAX, |z| z as u64));
        for f in self.favour {
            h.write(f as u64);
        }
        h.write(u64::from(self.sieges_seen));
        h.write(u64::from(self.raids_seen));
        h.write(u64::from(self.siege_on));
        h.write(u64::from(self.raid_on));
        h.write(u64::from(self.mark));
    }

    fn threats(&self) -> u32 {
        self.sieges_seen + self.raids_seen
    }
}

impl World {
    pub fn auto_phase(&self) -> Phase {
        self.autofort.director.phase
    }

    /// Why the colony is in its phase, in words.
    pub fn auto_phase_why(&self) -> &str {
        &self.autofort.director.why
    }

    pub fn auto_phase_since(&self) -> u64 {
        self.autofort.director.since
    }

    /// What the player set for a room kind.
    pub fn auto_favour(&self, room: RoomFor) -> Favour {
        self.autofort.director.favour[room_index(room)]
    }

    /// What applies now: the setting, except that a new colony builds on
    /// the surface whatever it says.
    pub(super) fn favour_now(&self, room: RoomFor) -> Favour {
        match self.autofort.director.phase {
            Phase::Found => Favour::Surface,
            _ => self.auto_favour(room),
        }
    }

    pub(super) fn set_auto_favour(&mut self, room: RoomFor, favour: Favour) {
        self.autofort.director.favour[room_index(room)] = favour;
    }

    /// Counts one more raid seen, as a band at the gate would, for the
    /// tests.
    pub fn see_raid_for_tests(&mut self) {
        self.autofort.director.raids_seen += 1;
    }

    /// Puts the colony in a phase, for the tests.
    pub fn set_auto_phase_for_tests(&mut self, phase: Phase) {
        self.autofort.director.phase = phase;
    }

    /// The level the colony began on: the highest a citizen has stood.
    pub fn colony_surface(&self) -> Option<i32> {
        self.autofort
            .director
            .surface
            .or_else(|| self.citizens.iter().map(|(_, c)| c.pos.z).max())
    }

    pub(super) fn spare_beds(&self) -> usize {
        self.autofort.director.phase.profile().spare_beds
    }

    /// A part's cap for the day: the director's for the parts it steers.
    pub(super) fn director_cap(&self, part: AutoPart, base: u8) -> u8 {
        let p = self.autofort.director.phase.profile();
        match part {
            AutoPart::Layout => p.layout,
            AutoPart::Dig => p.dig,
            AutoPart::Mining => p.mining,
            _ => base,
        }
    }

    /// Whether the colony wants a level under its surface and has none.
    pub(super) fn wants_depth(&self, deepest: i32) -> bool {
        let Some(surface) = self.colony_surface() else {
            return false;
        };
        self.favour_now(RoomFor::Beds) == Favour::DugIn && deepest >= surface
    }

    /// Levels to search for a room, best first: the favoured side first,
    /// then the rest by nearness to the core. Levels the colony has dug
    /// count, though nobody stands there yet.
    pub(super) fn levels_for(&self, core: Pos, room: RoomFor) -> Vec<i32> {
        let mut zs: Vec<i32> = self.site_levels(core);
        for (z, walk, _) in self.levels_near(core) {
            if walk >= 6 && !zs.contains(&z) {
                zs.push(z);
            }
        }
        let surface = self.colony_surface().unwrap_or(core.z);
        let near = |z: i32| (distance(Pos::new(0, 0, z), Pos::new(0, 0, core.z)), z);
        let side = |z: i32| match self.favour_now(room) {
            Favour::Surface => z < surface,
            Favour::DugIn => z >= surface,
            Favour::Mixed => false,
        };
        zs.sort_by_key(|&z| (side(z), near(z)));
        zs.truncate(3);
        zs
    }

    fn director_reading(&self) -> Reading {
        let d = &self.autofort.director;
        let report = self.needs_report();
        let (ways_in, sheltered) = defence_state(self);
        Reading {
            people: self.citizens.iter().count(),
            beds_short: report.beds.need().saturating_sub(report.beds.have()),
            bedrooms_zoned: self
                .zones
                .iter()
                .filter(|(_, z)| matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Dormitory))
                .count(),
            food_days: report.food.days_left,
            drink_days: report.drink.days_left,
            wealth: self.wealth(),
            threats: d.threats(),
            new_threats: d.threats().saturating_sub(d.mark),
            ways_in,
            sheltered,
            days_in_phase: self.tick.saturating_sub(d.since) / DAY_TICKS,
        }
    }

    /// Counts sieges and raids as they arrive.
    fn watch_threats(&mut self) {
        let siege = self.bands.iter().any(|b| b.siege.is_some());
        let raid = self
            .bands
            .iter()
            .any(|b| b.siege.is_none() && b.sneak.is_none() && !b.hidden());
        let d = &mut self.autofort.director;
        d.sieges_seen += u32::from(siege && !d.siege_on);
        d.raids_seen += u32::from(raid && !d.raid_on);
        d.siege_on = siege;
        d.raid_on = raid;
    }

    /// The director's daily look. It idles while every part is off.
    pub(super) fn run_director(&mut self) {
        if self.tick % DAY_TICKS != DIRECTOR_PASS
            || AutoPart::ALL.iter().all(|&p| self.auto_level(p) == 0)
        {
            return;
        }
        self.watch_threats();
        if self.autofort.director.surface.is_none() {
            self.autofort.director.surface = self.colony_surface();
        }
        let reading = self.director_reading();
        let d = &self.autofort.director;
        if let Some((phase, why)) = next_phase(d.phase, &reading) {
            let d = &mut self.autofort.director;
            d.phase = phase;
            d.why = why.to_string();
            d.since = self.tick;
            d.mark = d.threats();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{Z, citizen};
    use super::*;
    use crate::{Command, FixGoal, Map, Shape, Tile, material};

    fn reading() -> Reading {
        Reading {
            people: 7,
            beds_short: 0,
            bedrooms_zoned: 7,
            food_days: Some(10),
            drink_days: Some(10),
            wealth: 0,
            threats: 0,
            new_threats: 0,
            ways_in: 0,
            sheltered: false,
            days_in_phase: 5,
        }
    }

    fn goes(phase: Phase, r: &Reading) -> Option<Phase> {
        next_phase(phase, r).map(|(p, _)| p)
    }

    #[test]
    fn found_waits_for_bedrooms() {
        let short = Reading {
            beds_short: 1,
            bedrooms_zoned: 3,
            ..reading()
        };
        assert_eq!(goes(Phase::Found, &short), None);
        let zoned = Reading {
            beds_short: 7,
            bedrooms_zoned: 4,
            ..reading()
        };
        assert_eq!(goes(Phase::Found, &zoned), Some(Phase::Settle));
        assert_eq!(goes(Phase::Found, &reading()), Some(Phase::Settle));
        let empty = Reading {
            people: 0,
            ..reading()
        };
        assert_eq!(goes(Phase::Found, &empty), None);
    }

    #[test]
    fn settle_falls_back_to_found_when_no_bedroom_is_left() {
        let r = Reading {
            beds_short: 4,
            bedrooms_zoned: 0,
            days_in_phase: 0,
            ..reading()
        };
        assert_eq!(goes(Phase::Settle, &r), Some(Phase::Found));
        let some = Reading {
            bedrooms_zoned: 1,
            ..r
        };
        assert_eq!(goes(Phase::Settle, &some), None);
    }

    #[test]
    fn settle_grows_once_rested_and_fed() {
        assert_eq!(goes(Phase::Settle, &reading()), Some(Phase::Grow));
        let new = Reading {
            days_in_phase: 2,
            ..reading()
        };
        assert_eq!(goes(Phase::Settle, &new), None);
        let thin = Reading {
            drink_days: Some(4),
            ..reading()
        };
        assert_eq!(goes(Phase::Settle, &thin), None);
        let unknown = Reading {
            food_days: None,
            drink_days: None,
            ..reading()
        };
        assert_eq!(goes(Phase::Settle, &unknown), Some(Phase::Grow));
    }

    #[test]
    fn grow_fortifies_for_a_threat_for_wealth_or_for_size() {
        assert_eq!(goes(Phase::Grow, &reading()), None);
        let seen = Reading {
            threats: 1,
            ..reading()
        };
        let rich = Reading {
            wealth: FORTIFY_WEALTH,
            ..reading()
        };
        let big = Reading {
            people: FORTIFY_PEOPLE,
            ..reading()
        };
        for r in [seen, rich, big] {
            assert_eq!(goes(Phase::Grow, &r), Some(Phase::Fortify));
        }
        let fresh = Reading {
            threats: 1,
            days_in_phase: 1,
            ..reading()
        };
        assert_eq!(goes(Phase::Grow, &fresh), None);
    }

    #[test]
    fn fortify_ends_with_one_way_in_and_a_shelter() {
        let done = Reading {
            ways_in: 1,
            sheltered: true,
            ..reading()
        };
        assert_eq!(goes(Phase::Fortify, &done), Some(Phase::Deep));
        let open = Reading {
            ways_in: 2,
            ..done.clone()
        };
        assert_eq!(goes(Phase::Fortify, &open), None);
        let bare = Reading {
            sheltered: false,
            ..done
        };
        assert_eq!(goes(Phase::Fortify, &bare), None);
    }

    #[test]
    fn deep_goes_back_for_a_new_threat_or_a_second_way_in() {
        assert_eq!(goes(Phase::Deep, &reading()), None);
        let raid = Reading {
            threats: 2,
            new_threats: 1,
            ..reading()
        };
        assert_eq!(goes(Phase::Deep, &raid), Some(Phase::Fortify));
        let open = Reading {
            ways_in: 2,
            ..reading()
        };
        assert_eq!(goes(Phase::Deep, &open), Some(Phase::Fortify));
    }

    #[test]
    fn running_out_of_food_sends_later_phases_back_to_settle() {
        let low = Reading {
            food_days: Some(1),
            days_in_phase: 0,
            ..reading()
        };
        for phase in [Phase::Grow, Phase::Fortify, Phase::Deep] {
            assert_eq!(goes(phase, &low), Some(Phase::Settle), "{phase:?}");
        }
        assert_eq!(goes(Phase::Settle, &low), None);
    }

    /// A hall of two levels with citizens on the top one, and a smaller
    /// floor a level under it.
    fn two_levels() -> World {
        let mut map = Map::new(4, 4, 1, Tile::new(material::STONE, Shape::Wall));
        let floor = Tile::new(material::STONE, Shape::Floor);
        for (z, xs, ys) in [
            (Z, 0..40, 0..16),
            (Z + 1, 0..40, 0..16),
            (Z - 1, 8..24, 4..14),
        ] {
            for y in ys {
                for x in xs.clone() {
                    map.set(Pos::new(x, y, z), floor);
                }
            }
        }
        map.reveal_from([
            Pos::new(0, 0, Z),
            Pos::new(0, 0, Z + 1),
            Pos::new(8, 4, Z - 1),
        ]);
        World::new(map)
    }

    fn crowd(w: &mut World) {
        for x in 10..16 {
            citizen(w, x, 8);
        }
        w.add_citizen(Pos::new(12, 9, Z - 1), None);
    }

    #[test]
    fn favour_orders_the_levels_a_room_is_looked_for_on() {
        let mut w = two_levels();
        crowd(&mut w);
        let core = w.colony_core().unwrap();
        let top = w.colony_surface().unwrap();
        w.set_auto_phase_for_tests(Phase::Settle);
        let first = |w: &World, room| w.levels_for(core, room)[0];
        w.set_auto_favour(RoomFor::Beds, Favour::Surface);
        assert_eq!(first(&w, RoomFor::Beds), top);
        w.set_auto_favour(RoomFor::Beds, Favour::DugIn);
        assert_eq!(first(&w, RoomFor::Beds), top - 1);
        w.set_auto_phase_for_tests(Phase::Found);
        assert_eq!(first(&w, RoomFor::Beds), top);
    }

    #[test]
    fn favour_moves_the_bedroom_to_another_level() {
        let mut w = two_levels();
        crowd(&mut w);
        w.set_auto_phase_for_tests(Phase::Settle);
        let level = |w: &mut World, favour| {
            w.set_auto_favour(RoomFor::Beds, favour);
            w.preview_fix(FixGoal::Beds).and_then(|p| p.at).map(|p| p.z)
        };
        let top = w.colony_surface().unwrap();
        assert_eq!(level(&mut w, Favour::Surface), Some(top));
        assert_eq!(level(&mut w, Favour::DugIn), Some(top - 1));
    }

    #[test]
    fn the_director_settles_in_a_day_and_moves_on_by_the_rules() {
        let mut w = two_levels();
        crowd(&mut w);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Layout,
            level: 1,
        });
        assert_eq!(w.auto_phase(), Phase::Found);
        for _ in 0..DAY_TICKS {
            w.step();
        }
        assert_eq!(w.auto_phase(), Phase::Found);
        assert_eq!(w.auto_phase_why(), "The colony is new");
    }
}
