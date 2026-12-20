//! Sieges (see 03). A big raid party from a realm the colony has
//! declared hostile walks onto the map as a siege band. On arrival it
//! asks whether the colony's goods and people can be walked to. If so it
//! assaults. If not it besieges, trying in turn to dig in, to lay
//! ladders against a wall and, last, to camp at the edge and starve the
//! colony out. Each way has a time limit, the whole siege lasts at most
//! a season, and a band that gets nowhere retreats.

use std::collections::BTreeSet;

use super::World;
use super::raid::{Band, RAID_MAX};
use crate::{ARMY_MAX, ArmyPlan, DAY_TICKS, Event, Pos, SettlementId, Shape, Tile, material};

/// Fewest and most fighters in a siege army, by the size of its realm.
pub const SIEGE_MIN: usize = 20;
pub const SIEGE_MAX: usize = 60;
/// Adults a settlement needs before it can lay siege.
pub const SIEGE_MIN_ADULTS: usize = 40;
/// Ticks between looks at whether the colony can be walked to.
const CHECK_TICKS: u64 = 20;
/// Ticks one digger takes over a tile of rock or soil.
const DIG_TICKS: u64 = 20;
/// Longest each way is tried; starving the colony out ends the siege.
const DIG_LIMIT: u64 = 6 * DAY_TICKS;
const LADDER_LIMIT: u64 = DAY_TICKS;
const STARVE_LIMIT: u64 = 20 * DAY_TICKS;
/// Reserve comes on the map when fewer than this many fighters are left.
const REINFORCE_BELOW: usize = ARMY_MAX as usize * 3 / 4;

/// How a siege means to get in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Way {
    Dig,
    Ladder,
    Starve,
}

impl Way {
    /// What the besiegers are doing, as the colony reads it.
    pub fn words(self, toward: &str) -> String {
        match self {
            Way::Dig => format!("digging toward the {toward}"),
            Way::Ladder => "laying ladders".to_owned(),
            Way::Starve => "waiting to starve you out".to_owned(),
        }
    }

    fn limit(self) -> u64 {
        match self {
            Way::Dig => DIG_LIMIT,
            Way::Ladder => LADDER_LIMIT,
            Way::Starve => STARVE_LIMIT,
        }
    }
}

/// Which way `to` lies from `from`, as a compass word.
pub fn compass(from: Pos, to: Pos) -> &'static str {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if dx.abs() >= dy.abs() {
        if dx >= 0 { "east" } else { "west" }
    } else if dy >= 0 {
        "south"
    } else {
        "north"
    }
}

/// A siege band's plan for getting in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Siege {
    pub way: Way,
    /// Ticks spent on this way.
    pub way_age: u64,
    /// The camp at the map edge, where the band came on and rests.
    pub camp: Pos,
    /// The nearest thing worth taking when the siege began.
    pub aim: Pos,
    /// How far the tunnel has got.
    pub front: Pos,
}

impl Siege {
    /// "digging toward the east".
    pub fn words(&self) -> String {
        self.way.words(compass(self.front, self.aim))
    }
}

impl Band {
    /// Ticks the band may stay on the map.
    pub fn stay(&self) -> u64 {
        if self.siege.is_some() {
            crate::ARMY_STAY
        } else {
            super::raid::RAID_STAY
        }
    }

    /// "loot, digging toward the east".
    pub fn words(&self) -> String {
        match &self.siege {
            Some(s) if self.army.plan == ArmyPlan::Siege => {
                format!("{}, {}", self.army.goal.name(), s.words())
            }
            _ => self.army.words(),
        }
    }
}

impl World {
    /// Whether a settlement can send a siege army, and how many.
    pub(super) fn siege_size(&self, adults: usize) -> Option<usize> {
        (adults >= SIEGE_MIN_ADULTS).then(|| (adults / 2).clamp(SIEGE_MIN, SIEGE_MAX))
    }

    /// Sends a siege army from `from` at once, for the soak.
    pub fn send_siege_for_tests(&mut self, from: SettlementId) -> bool {
        let adults = self.people.adults_at(crate::Home::Town(from));
        let Some(size) = self.siege_size(adults.len()) else {
            return false;
        };
        self.send_band(from, adults, size)
    }

    /// Goods, loose things and people a raider would walk to.
    fn prizes(&self) -> BTreeSet<Pos> {
        let used = self.items_in_use();
        let mut out: BTreeSet<Pos> = self
            .piles
            .iter()
            .filter(|(_, p)| p.amount > p.reserved && super::wealth::unit_value(p.material) > 0)
            .map(|(&at, _)| at)
            .collect();
        out.extend(
            self.items
                .iter()
                .filter(|(i, it)| {
                    it.carrier.is_none() && it.kind != crate::ItemKind::Book && !used.contains(i)
                })
                .map(|(_, it)| it.at),
        );
        out.extend(
            self.citizens
                .iter()
                .filter(|(_, c)| !c.perch.is_some_and(|p| p.out_of_reach()))
                .map(|(_, c)| c.pos),
        );
        out
    }

    /// The camp, and what the band is after, for a siege that begins at `at`.
    pub(super) fn begin_siege(&self, at: Pos) -> Siege {
        let aim = self
            .prizes()
            .into_iter()
            .min_by_key(|p| (p.x - at.x).abs() + (p.y - at.y).abs())
            .unwrap_or(at);
        Siege {
            way: Way::Dig,
            way_age: 0,
            camp: at,
            aim,
            front: at,
        }
    }

    /// Whether a raider at `from` can walk to any of `prizes`.
    fn can_reach(&mut self, from: Pos, prizes: &BTreeSet<Pos>) -> bool {
        let mut path = Vec::new();
        self.search
            .best(&self.map, from, &mut path, 0, |p| {
                prizes.contains(&p).then_some((0, ()))
            })
            .is_some()
    }

    /// One tick of every siege band: reserve comes on, and a band that
    /// has not got in tries its next way.
    pub(super) fn siege_tick(&mut self) {
        for i in 0..self.bands.len() {
            if self.bands[i].siege.is_none() {
                continue;
            }
            self.reinforce(i);
            if self.bands[i].army.plan == ArmyPlan::Siege {
                self.besiege(i);
            }
        }
    }

    fn present(&self, i: usize) -> usize {
        let id = self.bands[i].party;
        self.raiders.iter().filter(|(_, r)| r.band == id).count()
    }

    /// Brings the reserve onto the map once the first wave has thinned.
    fn reinforce(&mut self, i: usize) {
        let band = &self.bands[i];
        let live = !band.routed && !matches!(band.army.plan, ArmyPlan::Retreat | ArmyPlan::Home);
        if band.reserve.is_empty() || !live || !self.tick.is_multiple_of(CHECK_TICKS) {
            return;
        }
        let present = self.present(i);
        if present >= REINFORCE_BELOW {
            return;
        }
        let (id, camp) = (band.party, band.siege.as_ref().expect("siege").camp);
        let n = (usize::from(ARMY_MAX) - present).min(band.reserve.len());
        for _ in 0..n {
            let person = self.bands[i].reserve.pop().expect("counted");
            self.put_raider(person, id, camp);
        }
        self.bands[i].size += n as u16;
    }

    fn besiege(&mut self, i: usize) {
        let siege = self.bands[i].siege.as_mut().expect("siege");
        if siege.way_age == 0 || self.tick.is_multiple_of(CHECK_TICKS) {
            let camp = siege.camp;
            let prizes = self.prizes();
            if self.can_reach(camp, &prizes) {
                self.bands[i].army.set_plan(ArmyPlan::Assault);
                return;
            }
        }
        let from = self.bands[i].from;
        let siege = self.bands[i].siege.as_mut().expect("siege");
        siege.way_age += 1;
        let (way, age) = (siege.way, siege.way_age);
        if age == 1 {
            let (at, aim) = (siege.front, siege.aim);
            self.events.push(Event::SiegePlan { from, way, at, aim });
        }
        let given_up = match way {
            Way::Dig => age >= way.limit() || self.dig_step(i),
            Way::Ladder => {
                if age == 1 {
                    self.lay_ladder(i);
                }
                age >= way.limit()
            }
            Way::Starve => age >= way.limit(),
        };
        if !given_up {
            return;
        }
        match way {
            Way::Dig => self.next_way(i, Way::Ladder),
            Way::Ladder => self.next_way(i, Way::Starve),
            Way::Starve => self.bands[i].army.set_plan(ArmyPlan::Retreat),
        }
    }

    fn next_way(&mut self, i: usize, way: Way) {
        let siege = self.bands[i].siege.as_mut().expect("siege");
        siege.way = way;
        siege.way_age = 0;
    }

    /// The diggers take a tile of the way in between them. True when the
    /// tunnel can go no further.
    fn dig_step(&mut self, i: usize) -> bool {
        let diggers = (self.present(i) / 8).clamp(1, 5) as u64;
        if !self.tick.is_multiple_of((DIG_TICKS / diggers).max(1)) {
            return false;
        }
        let siege = self.bands[i].siege.as_ref().expect("siege");
        let (front, aim) = (siege.front, siege.aim);
        let (dx, dy) = ((aim.x - front.x).signum(), (aim.y - front.y).signum());
        let mut steps = [(dx, 0), (0, dy)];
        if (aim.y - front.y).abs() > (aim.x - front.x).abs() {
            steps.reverse();
        }
        for (sx, sy) in steps.into_iter().filter(|&s| s != (0, 0)) {
            let next = front.offset(sx, sy, 0);
            let Some(tile) = self.map.get(next) else {
                continue;
            };
            if !self.map.walkable(next) {
                if tile.shape() != Shape::Wall
                    || self.job_at.contains_key(&next)
                    || self.mechs.contains_key(&next)
                    || self.sites.contains_key(&next)
                {
                    continue;
                }
                let floor = Tile::new(material::left(tile.material()), Shape::Floor);
                self.map.set(next, floor.with_revealed(true));
                self.reach.link(&self.map, next);
                self.reach_version += 1;
            }
            self.bands[i].siege.as_mut().expect("siege").front = next;
            return false;
        }
        true
    }

    /// Sets a ladder against a wall where one would join the camp's
    /// ground to ground the colony stands on: stairs on the two levels
    /// of the wall, beside ground the band can walk and a ledge it
    /// cannot yet.
    fn lay_ladder(&mut self, i: usize) {
        let camp = self.bands[i].siege.as_ref().expect("siege").camp;
        let Some(here) = self.reach.region(&self.map, camp) else {
            return;
        };
        let theirs: BTreeSet<u32> = self
            .prizes()
            .into_iter()
            .filter_map(|p| self.reach.region(&self.map, p))
            .filter(|&r| r != here)
            .collect();
        let (sx, sy, sz) = self.map.size();
        let mut best: Option<(i32, Pos)> = None;
        for z in 1..sz {
            for y in 0..sy {
                for x in 0..sx {
                    let ledge = Pos::new(x, y, z);
                    if !self.map.walkable(ledge)
                        || !self
                            .reach
                            .region(&self.map, ledge)
                            .is_some_and(|r| theirs.contains(&r))
                    {
                        continue;
                    }
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let rung = ledge.offset(dx, dy, 0);
                        if let Some(from) = self.ladder_from(rung, here, camp) {
                            let near = (from.x - camp.x).abs() + (from.y - camp.y).abs();
                            if best.is_none_or(|(d, _)| near < d) {
                                best = Some((near, rung));
                            }
                        }
                    }
                }
            }
        }
        let Some((_, rung)) = best else {
            return;
        };
        for p in [rung.down(), rung] {
            self.map.set(
                p,
                Tile::new(material::WOOD, Shape::Stair).with_revealed(true),
            );
        }
        self.reach.rebuild(&self.map);
        self.reach_version += 1;
    }

    /// Ground beside `rung`, one level down, that the camp can walk to,
    /// when `rung` and the tile below it are free to take a ladder.
    fn ladder_from(&self, rung: Pos, here: u32, camp: Pos) -> Option<Pos> {
        let free = |p: Pos| {
            self.map.get(p).is_some_and(|t| t.shape() != Shape::Liquid)
                && !self.map.walkable(p)
                && !self.job_at.contains_key(&p)
                && !self.mechs.contains_key(&p)
                && !self.sites.contains_key(&p)
        };
        if !free(rung) || !free(rung.down()) {
            return None;
        }
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dy)| rung.offset(dx, dy, -1))
            .filter(|&p| self.map.walkable(p) && self.reach.region(&self.map, p) == Some(here))
            .min_by_key(|p| (p.x - camp.x).abs() + (p.y - camp.y).abs())
    }
}

/// Whether a party this big is a siege army.
pub(super) fn is_siege_size(members: usize) -> bool {
    members > RAID_MAX
}

#[cfg(test)]
mod size_tests {
    use super::*;
    use crate::{Map, Rng};

    #[test]
    fn a_town_sends_an_army_from_forty_adults_of_half_its_adults_within_bounds() {
        let w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        assert_eq!(w.siege_size(39), None);
        assert_eq!(w.siege_size(40), Some(20));
        assert_eq!(w.siege_size(50), Some(25));
        assert_eq!(w.siege_size(200), Some(SIEGE_MAX));
    }
}
