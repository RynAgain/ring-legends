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
/// How many times a level step takes as long as a sideways one.
const LEVEL_COST: u64 = 4;
/// Longest each way is tried; starving the colony out ends the siege.
const DIG_LIMIT: u64 = 6 * DAY_TICKS;
const LADDER_LIMIT: u64 = DAY_TICKS;
const STARVE_LIMIT: u64 = 20 * DAY_TICKS;
/// Reserve comes on the map when fewer than this many fighters are left.
const REINFORCE_BELOW: usize = ARMY_MAX as usize * 3 / 4;

/// What taking a tile into the tunnel came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tunnel {
    /// The diggers are through and the front moves on.
    Open,
    /// A sturdy wall still holds; the diggers keep at it.
    Chewing,
    /// They cannot dig it.
    Blocked,
}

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
    /// Digging turns spent on the wall in front of the tunnel.
    #[serde(default)]
    pub chew: u8,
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

    /// Goods and loose things worth a raid, and people a raider would walk to.
    fn prizes(&self) -> BTreeSet<Pos> {
        let used = self.items_in_use();
        let mut out: BTreeSet<Pos> = self
            .piles
            .iter()
            .filter(|(_, p)| {
                p.amount > p.reserved && super::raid::raid_goods(p.material, 1).is_some()
            })
            .map(|(&at, _)| at)
            .collect();
        out.extend(
            self.items
                .iter()
                .filter(|(i, it)| {
                    it.carrier.is_none()
                        && it.kind != crate::ItemKind::Book
                        && !used.contains(i)
                        && self.raid_item(*i).is_some()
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
            chew: 0,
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
    ///
    /// The tunnel goes sideways toward the aim first, then up or down to
    /// the aim's level, slowly. A tile with a door, a site or a job on it
    /// is gone round, not stopped at, and built metal is never dug.
    fn dig_step(&mut self, i: usize) -> bool {
        if !self.siege_dig().digs() {
            return true;
        }
        let siege = self.bands[i].siege.as_ref().expect("siege");
        if !self.siege_dig().digs_levels() && siege.aim.z != siege.front.z {
            // Level digging never changes level, so the way cannot lead there.
            return true;
        }
        let diggers = (self.present(i) / 8).clamp(1, 5) as u64;
        let every = (DIG_TICKS / diggers).max(1);
        if !self.tick.is_multiple_of(every) {
            return false;
        }
        let siege = self.bands[i].siege.as_ref().expect("siege");
        let (front, aim) = (siege.front, siege.aim);
        let (dx, dy) = ((aim.x - front.x).signum(), (aim.y - front.y).signum());
        let mut toward = [(dx, 0), (0, dy)];
        if (aim.y - front.y).abs() > (aim.x - front.x).abs() {
            toward.reverse();
        }
        let toward = toward.into_iter().filter(|&s| s != (0, 0));
        for (sx, sy) in toward.clone() {
            let next = front.offset(sx, sy, 0);
            match self.tunnel_into(i, next) {
                Tunnel::Open => {
                    self.advance_front(i, next);
                    return false;
                }
                Tunnel::Chewing => return false,
                Tunnel::Blocked => {}
            }
        }
        let dz = (aim.z - front.z).signum();
        if dz != 0 && self.siege_dig().digs_levels() && self.stairs_to(front, dz) {
            if self.tick.is_multiple_of(every * LEVEL_COST) {
                let next = front.offset(0, 0, dz);
                self.cut_stairs(front, next);
                self.advance_front(i, next);
            }
            return false;
        }
        let goes: Vec<(i32, i32)> = toward.collect();
        let mut around: Vec<(i32, Pos)> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .filter(|s| !goes.contains(s))
            .map(|(sx, sy)| front.offset(sx, sy, 0))
            .filter(|&p| !self.map.walkable(p) && self.siege_can_dig(p))
            .map(|p| ((aim.x - p.x).abs() + (aim.y - p.y).abs(), p))
            .collect();
        around.sort();
        let Some(&(_, next)) = around.first() else {
            return true;
        };
        if self.tunnel_into(i, next) == Tunnel::Open {
            self.advance_front(i, next);
        }
        false
    }

    /// The tunnel reaches `to`, and the next wall starts fresh.
    fn advance_front(&mut self, i: usize, to: Pos) {
        let siege = self.bands[i].siege.as_mut().expect("siege");
        siege.front = to;
        siege.chew = 0;
    }

    /// Whether the diggers can dig out the wall at `p`: built or natural
    /// wall, no metal, nothing sited, ordered or fitted there.
    fn siege_can_dig(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| {
            t.shape() == Shape::Wall && !material::is_bar(t.material()) && !self.held_by_work(p)
        })
    }

    /// Whether a job, a site or a mechanism holds the tile.
    fn held_by_work(&self, p: Pos) -> bool {
        self.job_at.contains_key(&p) || self.mechs.contains_key(&p) || self.sites.contains_key(&p)
    }

    /// Takes the tile `p` into the tunnel: walks onto open ground, digs
    /// out a wall a turn at a time, as many turns as it is sturdy.
    fn tunnel_into(&mut self, i: usize, p: Pos) -> Tunnel {
        let Some(tile) = self.map.get(p) else {
            return Tunnel::Blocked;
        };
        if self.map.walkable(p) {
            return Tunnel::Open;
        }
        if !self.siege_can_dig(p) {
            return Tunnel::Blocked;
        }
        let siege = self.bands[i].siege.as_mut().expect("siege");
        siege.chew = siege.chew.saturating_add(1);
        if u32::from(siege.chew) < material::dig_turns(tile.material()) {
            return Tunnel::Chewing;
        }
        let floor = Tile::new(material::left(tile.material()), Shape::Floor);
        self.map.set(p, floor.with_revealed(true));
        self.reach.link(&self.map, p);
        self.reach_version += 1;
        self.drop_dug(p, tile);
        Tunnel::Open
    }

    /// Whether stairs can join `from` to the tile a level up or down
    /// (`dz` is 1 or -1): both are stairs or tiles the diggers may turn
    /// into stairs, which leaves out metal and anything fitted or sited.
    fn stairs_to(&self, from: Pos, dz: i32) -> bool {
        let to = from.offset(0, 0, dz);
        [from, to].into_iter().all(|p| {
            self.map.get(p).is_some_and(|t| match t.shape() {
                Shape::Stair => true,
                Shape::Floor => !material::is_bar(t.material()) && !self.held_by_work(p),
                _ => self.siege_can_dig(p),
            })
        })
    }

    /// Turns `from` and `to`, a level apart, into one stair.
    fn cut_stairs(&mut self, from: Pos, to: Pos) {
        for p in [from, to] {
            let tile = self.map.get(p).expect("checked");
            if tile.shape() != Shape::Stair {
                let made = Tile::new(material::left(tile.material()), Shape::Stair);
                self.map.set(p, made.with_revealed(true));
            }
            self.reach.link(&self.map, p);
            self.drop_dug(p, tile);
        }
        self.reach_version += 1;
    }

    /// Rock a siege digs out drops a unit on the spot, as a miner's does.
    fn drop_dug(&mut self, p: Pos, old: Tile) {
        if old.shape() == Shape::Wall
            && let Some(goods) = material::dug(old.material())
        {
            self.drop_goods(p, goods, 1);
        }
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

#[cfg(test)]
mod dig_tests {
    use super::*;
    use crate::world::mechanism::{Mech, MechKind};
    use crate::{Area, Army, ArmyGoal, Command, DigKind, DigOrder, Map, Piece, SiegeDig, Site};

    const Z: i32 = 5;

    fn rock() -> World {
        let mut w = World::new(Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall)));
        w.set_siege_dig(Some(SiegeDig::Full));
        w
    }

    fn floor_at(w: &mut World, p: Pos, m: crate::MaterialId) {
        w.map.set(p, Tile::new(m, Shape::Floor).with_revealed(true));
    }

    fn wall_at(w: &mut World, p: Pos, m: crate::MaterialId) {
        w.map.set(p, Tile::new(m, Shape::Wall).with_revealed(true));
    }

    /// A siege band with its camp and aim, and nobody on the map.
    fn besieged(w: &mut World, camp: Pos, aim: Pos) {
        floor_at(w, camp, material::STONE);
        floor_at(w, aim, material::STONE);
        w.reach.rebuild(&w.map);
        let mut army = Army::new(ArmyGoal::Loot, 8);
        army.set_plan(ArmyPlan::Siege);
        w.bands.push(Band {
            party: 1,
            from: 0,
            route: Vec::new(),
            size: 8,
            army,
            gone: Vec::new(),
            loot: 0,
            routed: false,
            hazards: Vec::new(),
            siege: Some(Siege {
                way: Way::Dig,
                way_age: 0,
                camp,
                aim,
                front: camp,
                chew: 0,
            }),
            reserve: Vec::new(),
            sneak: None,
        });
    }

    fn front(w: &World) -> Pos {
        w.bands[0].siege.as_ref().unwrap().front
    }

    /// Ticks until the tunnel reaches the aim, or None when it gives up
    /// or has not got there in `limit` ticks.
    fn ticks_to_aim(w: &mut World, limit: u64) -> Option<u64> {
        let aim = w.bands[0].siege.as_ref().unwrap().aim;
        for t in 0..limit {
            w.tick = t;
            if w.dig_step(0) {
                return None;
            }
            if front(w) == aim {
                return Some(t);
            }
        }
        None
    }

    fn joined(w: &World, a: Pos, b: Pos) -> bool {
        let (ra, rb) = (w.reach.region(&w.map, a), w.reach.region(&w.map, b));
        ra.is_some() && ra == rb
    }

    fn sideways(len: i32) -> World {
        let mut w = rock();
        besieged(&mut w, Pos::new(2, 5, Z), Pos::new(2 + len, 5, Z));
        w
    }

    #[test]
    fn a_tunnel_goes_sideways_a_tile_every_dig_time() {
        let mut w = sideways(5);
        let took = ticks_to_aim(&mut w, 10_000).expect("gets there");
        assert_eq!(took, 4 * DIG_TICKS);
        assert!(joined(&w, Pos::new(2, 5, Z), Pos::new(7, 5, Z)));
    }

    /// Each rock tile the tunnel goes through leaves one unit of it.
    #[test]
    fn a_siege_tunnel_drops_the_rock_it_digs() {
        let mut w = sideways(5);
        wall_at(&mut w, Pos::new(4, 5, Z), material::IRON_ORE);
        ticks_to_aim(&mut w, 10_000).expect("gets there");
        let mut got: Vec<_> = w.piles.values().map(|p| (p.material, p.amount)).collect();
        got.sort();
        let mut want = vec![
            (material::STONE, 1),
            (material::STONE, 1),
            (material::STONE, 1),
            (material::IRON_ORE, 1),
        ];
        want.sort();
        assert_eq!(got, want, "one unit on each tile dug");
    }

    #[test]
    fn more_diggers_dig_faster_up_to_five() {
        for (raiders, every) in [
            (0, 20),
            (7, 20),
            (8, 20),
            (15, 20),
            (16, 10),
            (24, 6),
            (32, 5),
            (40, 4),
            (80, 4),
        ] {
            let mut w = sideways(3);
            for person in 0..raiders {
                w.put_raider(person, 1, Pos::new(2, 5, Z));
            }
            let took = ticks_to_aim(&mut w, 10_000).expect("gets there");
            assert_eq!(took, 2 * every, "{raiders} raiders");
        }
    }

    #[test]
    fn a_level_step_costs_clearly_more_than_a_sideways_one() {
        let mut w = rock();
        besieged(&mut w, Pos::new(5, 5, Z + 3), Pos::new(5, 5, Z));
        let down = ticks_to_aim(&mut w, 100_000).expect("a camp above reaches a buried aim");
        let mut side = sideways(3);
        let flat = ticks_to_aim(&mut side, 10_000).expect("gets there");
        assert_eq!(down, 2 * LEVEL_COST * DIG_TICKS);
        assert!(down > 3 * flat, "{down} against {flat}");
        assert!(joined(&w, Pos::new(5, 5, Z + 3), Pos::new(5, 5, Z)));
    }

    #[test]
    fn a_camp_below_digs_up_to_a_colony_above() {
        let mut w = rock();
        besieged(&mut w, Pos::new(5, 5, Z), Pos::new(5, 5, Z + 2));
        assert!(ticks_to_aim(&mut w, 100_000).is_some());
        assert!(joined(&w, Pos::new(5, 5, Z), Pos::new(5, 5, Z + 2)));
        assert_eq!(
            w.map.get(Pos::new(5, 5, Z + 1)).unwrap().shape(),
            Shape::Stair
        );
        let stone: u16 = w.piles.values().map(|p| p.amount).sum();
        assert_eq!(stone, 1, "the wall cut into a stair");
    }

    #[test]
    fn a_siege_digs_across_then_down_to_a_colony_off_to_the_side_and_below() {
        let mut w = rock();
        besieged(&mut w, Pos::new(3, 5, Z + 2), Pos::new(7, 9, Z));
        assert!(ticks_to_aim(&mut w, 200_000).is_some());
        assert!(joined(&w, Pos::new(3, 5, Z + 2), Pos::new(7, 9, Z)));
    }

    #[test]
    fn digging_down_keeps_the_stair_a_walker_can_use() {
        let mut w = rock();
        besieged(&mut w, Pos::new(5, 5, Z + 1), Pos::new(5, 5, Z));
        ticks_to_aim(&mut w, 100_000).expect("gets there");
        for z in [Z, Z + 1] {
            let t = w.map.get(Pos::new(5, 5, z)).unwrap();
            assert_eq!(t.shape(), Shape::Stair);
            assert!(t.revealed());
        }
        assert!(w.reach.matches(&w.map));
    }

    /// A corridor along y 5 from x 2 to 10 with the tile at x 6 changed
    /// by `block`.
    fn corridor(block: impl Fn(&mut World, Pos)) -> World {
        let mut w = rock();
        besieged(&mut w, Pos::new(2, 5, Z), Pos::new(10, 5, Z));
        for x in 2..=10 {
            floor_at(&mut w, Pos::new(x, 5, Z), material::STONE);
        }
        w.reach.rebuild(&w.map);
        block(&mut w, Pos::new(6, 5, Z));
        w
    }

    #[test]
    fn a_locked_door_across_the_way_is_gone_round() {
        let mut w = corridor(|w, p| {
            w.install_mechanism(p, MechKind::Door);
            w.apply(Command::SetGate { at: p, shut: true });
        });
        assert!(!w.map.walkable(Pos::new(6, 5, Z)));
        assert!(ticks_to_aim(&mut w, 100_000).is_some());
        assert!(joined(&w, Pos::new(2, 5, Z), Pos::new(10, 5, Z)));
        assert!(matches!(
            w.mechs.get(&Pos::new(6, 5, Z)),
            Some(Mech::Door(_))
        ));
    }

    #[test]
    fn a_tunnel_ending_at_a_job_or_a_site_or_a_mechanism_goes_on() {
        for what in 0..3 {
            let mut w = rock();
            besieged(&mut w, Pos::new(2, 5, Z), Pos::new(9, 5, Z));
            let p = Pos::new(5, 5, Z);
            wall_at(&mut w, p, material::STONE);
            match what {
                0 => w.designate(Area::single(p), DigOrder::new(DigKind::Floor)),
                1 => {
                    w.sites.insert(
                        p,
                        Site {
                            piece: Piece::Wall,
                            delivered: [0; crate::BUILD_MATERIALS.len()],
                            builder: None,
                            progress: 0,
                            item: None,
                            material: Default::default(),
                            lead: [0; crate::BUILD_MATERIALS.len()],
                        },
                    );
                }
                _ => {
                    w.map.set(p, Tile::new(material::STONE, Shape::Floor));
                    w.install_mechanism(p, MechKind::Lever);
                    wall_at(&mut w, p, material::STONE);
                }
            }
            let held = match what {
                0 => w.job_at.contains_key(&p),
                1 => w.sites.contains_key(&p),
                _ => w.mechs.contains_key(&p),
            };
            assert!(held, "case {what}");
            assert!(!w.siege_can_dig(p), "case {what}");
            assert!(ticks_to_aim(&mut w, 100_000).is_some(), "case {what}");
            assert!(
                joined(&w, Pos::new(2, 5, Z), Pos::new(9, 5, Z)),
                "case {what}"
            );
        }
    }

    #[test]
    fn the_diggers_give_up_when_nothing_round_is_diggable() {
        let mut w = rock();
        besieged(&mut w, Pos::new(5, 5, Z), Pos::new(9, 5, Z));
        for p in [
            Pos::new(6, 5, Z),
            Pos::new(5, 6, Z),
            Pos::new(5, 4, Z),
            Pos::new(4, 5, Z),
        ] {
            wall_at(&mut w, p, material::METAL);
        }
        w.tick = 0;
        assert!(w.dig_step(0));
        assert_eq!(front(&w), Pos::new(5, 5, Z));
    }

    #[test]
    fn a_sturdier_wall_takes_more_digging_turns() {
        let time_through = |m: crate::MaterialId| {
            let mut w = sideways(4);
            for x in 3..=5 {
                wall_at(&mut w, Pos::new(x, 5, Z), m);
            }
            ticks_to_aim(&mut w, 100_000).expect("built walls dig")
        };
        let rock_time = {
            let mut w = sideways(4);
            ticks_to_aim(&mut w, 10_000).unwrap()
        };
        assert_eq!(time_through(material::STONE), rock_time);
        assert_eq!(time_through(material::WOOD), rock_time);
        assert_eq!(time_through(material::SOIL), rock_time);
        let mut last = rock_time;
        for m in [material::BLOCK, material::GRANITE, material::OBSIDIAN] {
            let turns = u64::from(material::dig_turns(m));
            assert!(turns > 1, "material {m}");
            let t = time_through(m);
            assert_eq!(t, 3 * turns * DIG_TICKS, "material {m}");
            assert!(t >= last);
            last = t;
        }
        let slowest = time_through(material::DEEP_ROCK);
        assert!(slowest > last);
    }

    #[test]
    fn a_metal_wall_cannot_be_dug_but_a_metal_floor_is_walked() {
        let mut w = rock();
        let at = Pos::new(4, 4, Z);
        wall_at(&mut w, at, material::METAL);
        assert!(!w.siege_can_dig(at));
        assert_eq!(w.tunnel_into(0, at), Tunnel::Blocked);
        assert_eq!(w.map.get(at).unwrap().shape(), Shape::Wall);
        wall_at(&mut w, at, material::STONE);
        assert!(w.siege_can_dig(at));
        floor_at(&mut w, at, material::METAL);
        assert!(!w.siege_can_dig(at), "floors are not dug, they are walked");
        assert_eq!(w.tunnel_into(0, at), Tunnel::Open);
    }

    #[test]
    fn nothing_but_a_wall_is_dug_and_off_the_map_is_not_a_tile() {
        let mut w = rock();
        let open = Pos::new(4, 4, Z);
        w.map.set(open, Tile::new(material::AIR, Shape::Open));
        assert!(!w.siege_can_dig(open));
        assert_eq!(w.tunnel_into(0, open), Tunnel::Blocked);
        assert_eq!(w.tunnel_into(0, Pos::new(-1, 0, Z)), Tunnel::Blocked);
        assert!(!w.siege_can_dig(Pos::new(-1, 0, Z)));
    }

    #[test]
    fn stairs_need_both_ends_free_of_metal_and_of_work() {
        let mut w = rock();
        let (a, b) = (Pos::new(4, 4, Z), Pos::new(4, 4, Z - 1));
        floor_at(&mut w, a, material::STONE);
        assert!(w.stairs_to(a, -1));
        wall_at(&mut w, b, material::METAL);
        assert!(!w.stairs_to(a, -1), "a metal wall is not dug through");
        floor_at(&mut w, b, material::METAL);
        assert!(!w.stairs_to(a, -1), "a metal floor is not cut into stairs");
        floor_at(&mut w, b, material::STONE);
        assert!(w.stairs_to(a, -1), "a stone floor is");
        floor_at(&mut w, a, material::METAL);
        assert!(
            !w.stairs_to(a, -1),
            "nor is the metal floor the tunnel stands on"
        );
        w.map.set(a, Tile::new(material::METAL, Shape::Stair));
        assert!(w.stairs_to(a, -1), "a stair already there needs no cutting");
        w.map.set(b, Tile::new(material::AIR, Shape::Open));
        assert!(!w.stairs_to(a, -1), "open air is not dug");
        w.map.set(b, Tile::new(material::STONE, Shape::Stair));
        assert!(w.stairs_to(a, -1), "stairs already in place stand");
    }

    #[test]
    fn floors_with_work_on_them_are_not_cut_into_stairs() {
        let mut w = rock();
        let (a, b) = (Pos::new(4, 4, Z), Pos::new(4, 4, Z - 1));
        floor_at(&mut w, a, material::STONE);
        floor_at(&mut w, b, material::STONE);
        assert!(w.stairs_to(a, -1));
        w.install_mechanism(b, MechKind::Lever);
        assert!(!w.stairs_to(a, -1));
        let mut w = rock();
        floor_at(&mut w, a, material::STONE);
        floor_at(&mut w, b, material::STONE);
        w.install_mechanism(a, MechKind::Lever);
        assert!(!w.stairs_to(a, -1));
    }

    /// A 3 by 3 room at z 5 (floor and open air), cased in `m`: walls
    /// round it, a roof over it and a floor under, with the camp outside.
    fn cased_colony(m: crate::MaterialId) -> World {
        let mut w = rock();
        let (cx, cy): (i32, i32) = (16, 16);
        for y in cy - 2..=cy + 2 {
            for x in cx - 2..=cx + 2 {
                let ring = (x - cx).abs() == 2 || (y - cy).abs() == 2;
                let tile = if ring { Shape::Wall } else { Shape::Floor };
                w.map
                    .set(Pos::new(x, y, Z), Tile::new(m, tile).with_revealed(true));
                wall_at(&mut w, Pos::new(x, y, Z + 1), m);
                wall_at(&mut w, Pos::new(x, y, Z - 1), m);
            }
        }
        let aim = Pos::new(cx, cy, Z);
        besieged(&mut w, Pos::new(3, 16, Z), aim);
        w
    }

    #[test]
    fn a_colony_cased_in_metal_is_not_dug_into() {
        let mut w = cased_colony(material::METAL);
        let aim = Pos::new(16, 16, Z);
        for t in 0..60_000 {
            w.tick = t;
            w.dig_step(0);
        }
        assert!(!joined(&w, Pos::new(3, 16, Z), aim));
        let room = [
            Pos::new(16, 16, Z),
            Pos::new(15, 16, Z),
            Pos::new(16, 17, Z),
        ];
        assert!(room.iter().all(|&p| !joined(&w, Pos::new(3, 16, Z), p)));
    }

    #[test]
    fn the_same_colony_cased_in_stone_is_dug_into() {
        let mut w = cased_colony(material::STONE);
        assert!(ticks_to_aim(&mut w, 200_000).is_some());
        assert!(joined(&w, Pos::new(3, 16, Z), Pos::new(16, 16, Z)));
    }

    #[test]
    fn a_camp_above_or_below_a_metal_cased_colony_cannot_cut_in() {
        for camp_z in [Z + 4, Z - 3] {
            let mut w = cased_colony(material::METAL);
            let aim = Pos::new(16, 16, Z);
            w.bands[0].siege.as_mut().unwrap().camp = Pos::new(16, 16, camp_z);
            w.bands[0].siege.as_mut().unwrap().front = Pos::new(16, 16, camp_z);
            floor_at(&mut w, Pos::new(16, 16, camp_z), material::STONE);
            w.reach.rebuild(&w.map);
            for t in 0..60_000 {
                w.tick = t;
                w.dig_step(0);
            }
            assert!(
                !joined(&w, Pos::new(16, 16, camp_z), aim),
                "camp at {camp_z}"
            );
        }
    }

    #[test]
    fn a_stone_roof_over_a_colony_is_cut_through_from_above() {
        let mut w = rock();
        let aim = Pos::new(16, 16, Z);
        floor_at(&mut w, aim, material::STONE);
        w.map
            .set(aim.up(), Tile::new(material::STONE, Shape::Floor));
        besieged(&mut w, Pos::new(16, 16, Z + 3), aim);
        assert!(ticks_to_aim(&mut w, 200_000).is_some());
        assert!(joined(&w, Pos::new(16, 16, Z + 3), aim));
    }

    #[test]
    fn digging_follows_the_difficulty_until_the_player_picks() {
        let mut w = rock();
        w.set_siege_dig(None);
        for (d, m) in [
            (crate::Difficulty::Gentle, SiegeDig::Off),
            (crate::Difficulty::Standard, SiegeDig::Level),
            (crate::Difficulty::Harsh, SiegeDig::Full),
        ] {
            w.set_difficulty(d);
            assert_eq!(w.siege_dig(), m);
            assert!(!w.siege_dig_picked());
            w.set_siege_dig(Some(SiegeDig::Off));
            assert_eq!(w.siege_dig(), SiegeDig::Off);
            assert!(w.siege_dig_picked());
            w.set_siege_dig(None);
        }
        w.submit(Command::SetSiegeDig {
            mode: Some(SiegeDig::Full),
        });
        w.apply_pending();
        assert_eq!(w.siege_dig(), SiegeDig::Full);
    }

    #[test]
    fn the_pick_changes_the_state_hash_and_the_modes_say_what_they_allow() {
        let mut w = rock();
        let mut seen = Vec::new();
        for m in [
            None,
            Some(SiegeDig::Off),
            Some(SiegeDig::Level),
            Some(SiegeDig::Full),
        ] {
            w.set_siege_dig(m);
            seen.push(w.state_hash());
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 4);
        assert_eq!(SiegeDig::ALL.map(SiegeDig::name), ["Off", "Level", "Full"]);
        assert_eq!(SiegeDig::ALL.map(SiegeDig::digs), [false, true, true]);
        assert_eq!(
            SiegeDig::ALL.map(SiegeDig::digs_levels),
            [false, false, true]
        );
    }

    #[test]
    fn the_pick_is_saved() {
        let mut w = rock();
        w.set_siege_dig(Some(SiegeDig::Full));
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.siege_dig(), SiegeDig::Full);
        assert!(back.siege_dig_picked());
        w.set_siege_dig(None);
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert!(!back.siege_dig_picked());
    }

    #[test]
    fn with_digging_off_the_siege_gives_up_the_dig_at_once_and_digs_nothing() {
        let mut w = sideways(3);
        w.set_siege_dig(Some(SiegeDig::Off));
        w.tick = 0;
        w.besiege(0);
        assert_eq!(front(&w), Pos::new(2, 5, Z));
        assert!(!joined(&w, Pos::new(2, 5, Z), Pos::new(7, 5, Z)));
        assert_eq!(w.bands[0].siege.as_ref().unwrap().way, Way::Ladder);
    }

    #[test]
    fn with_level_digging_the_tunnel_goes_across_but_never_changes_level() {
        let mut w = sideways(3);
        w.set_siege_dig(Some(SiegeDig::Level));
        assert!(ticks_to_aim(&mut w, 10_000).is_some());
        let mut w = rock();
        w.set_siege_dig(Some(SiegeDig::Level));
        besieged(&mut w, Pos::new(5, 5, Z + 1), Pos::new(5, 5, Z));
        for t in 0..20_000 {
            w.tick = t;
            w.dig_step(0);
        }
        assert!(!joined(&w, Pos::new(5, 5, Z + 1), Pos::new(5, 5, Z)));
        assert_eq!(front(&w).z, Z + 1);
    }

    #[test]
    fn with_level_digging_an_aim_on_another_level_is_given_up_at_once() {
        let mut w = rock();
        w.set_siege_dig(Some(SiegeDig::Level));
        besieged(&mut w, Pos::new(5, 5, Z + 1), Pos::new(9, 5, Z));
        w.tick = 0;
        assert!(w.dig_step(0), "gives up the dig on the first turn");
        assert_eq!(front(&w), Pos::new(5, 5, Z + 1), "nothing was dug");
        let mut w = rock();
        w.set_siege_dig(Some(SiegeDig::Full));
        besieged(&mut w, Pos::new(5, 5, Z + 1), Pos::new(9, 5, Z));
        w.tick = 0;
        assert!(!w.dig_step(0), "full digging goes on");
    }

    #[test]
    fn with_full_digging_the_tunnel_changes_level() {
        let mut w = rock();
        besieged(&mut w, Pos::new(5, 5, Z + 1), Pos::new(5, 5, Z));
        assert!(ticks_to_aim(&mut w, 100_000).is_some());
        assert_eq!(front(&w).z, Z);
    }

    #[test]
    fn metal_stays_undiggable_in_every_mode() {
        for m in SiegeDig::ALL {
            let mut w = rock();
            w.set_siege_dig(Some(m));
            besieged(&mut w, Pos::new(5, 5, Z), Pos::new(9, 5, Z));
            for y in 0..32 {
                wall_at(&mut w, Pos::new(7, y, Z), material::METAL);
            }
            for t in 0..20_000 {
                w.tick = t;
                w.dig_step(0);
            }
            assert!(!joined(&w, Pos::new(5, 5, Z), Pos::new(9, 5, Z)), "{m:?}");
        }
    }

    #[test]
    fn a_siege_band_ticks_its_dig_through_besiege() {
        let mut w = sideways(3);
        w.tick = 0;
        w.besiege(0);
        assert_eq!(front(&w), Pos::new(3, 5, Z));
    }
}
