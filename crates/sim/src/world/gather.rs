//! Where people stand when they are not working. A trip to a tavern, a
//! temple or a library goes to a tile nobody else has, a seat first. One
//! with nothing to do who is left there, or on somebody else's tile,
//! strolls a short way off.
//!
//! A stroll has its own path, apart from [`super::Citizen::path`], so every
//! work search sees a stroller as idle and standing where they are.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{CitizenId, Furniture, MOVE_TICKS, World, ZoneKind};
use crate::atlas::hash;
use crate::path::for_each_step;
use crate::{LifeStage, Pos, Rng, Shape};

/// Ticks between one look at whether to move off and the next.
const STROLL_EVERY: u64 = 50;
/// The longest walk of one stroll.
const STROLL_STEPS: u8 = 16;
/// Ways looked for in one pass. Each is a search, and a crowd of hundreds
/// would otherwise make one tick several times as long.
const STROLL_SEARCHES: usize = 2;
/// Mixed into the tick to pick where a stroller goes.
const STROLL_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;

pub(super) type Strolls = BTreeMap<CitizenId, Vec<Pos>>;

impl World {
    /// How many visitors are at, or on their way to, each tile.
    pub(super) fn visit_claims(&self) -> BTreeMap<Pos, u16> {
        let mut claims = BTreeMap::new();
        let visits = self.citizens.iter().flat_map(|(_, c)| {
            [
                c.revel.map(|v| v.at),
                c.pray.map(|v| v.at),
                c.reading.map(|v| v.at),
            ]
        });
        for at in visits.flatten().chain(self.diners.values().map(|d| d.seat)) {
            *claims.entry(at).or_default() += 1;
        }
        claims
    }

    /// Sets `cid` walking to the best tile of `spots` they can reach, and
    /// claims it: a free seat, else a free tile, else the one with fewest
    /// visitors; the nearest among equals. One search.
    pub(super) fn walk_to_place(
        &mut self,
        cid: CitizenId,
        spots: &BTreeSet<Pos>,
        claims: &mut BTreeMap<Pos, u16>,
    ) -> Option<Pos> {
        let start = self.citizens.get(cid).expect("live").pos;
        let ranks: BTreeMap<Pos, u8> = spots
            .iter()
            .filter(|&&p| self.connected(start, p))
            .map(|&p| {
                let rank = match claims.get(&p) {
                    None if self.furniture.get(&p) == Some(&Furniture::Chair) => 0,
                    None => 1,
                    Some(&n) => n.saturating_add(1).min(250) as u8,
                };
                (p, rank)
            })
            .collect();
        let best = ranks.values().min().copied()?;
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, start, &mut path, best, |p| {
            ranks.get(&p).map(|&rank| (rank, ()))
        });
        self.citizens.get_mut(cid).expect("live").path = path;
        let (at, _) = found?;
        *claims.entry(at).or_default() += 1;
        Some(at)
    }

    /// Whether `cid` has nothing to do and nothing to keep them put.
    pub(super) fn may_stroll(&self, cid: CitizenId) -> bool {
        let Some(c) = self.citizens.get(cid) else {
            return false;
        };
        c.idle()
            && c.path.is_empty()
            && !c.needs_care()
            && !self.due_on_post(cid)
            && !self.raider_near(c.pos)
            && !self.giant_near(c.pos)
            && self.stage_of(cid) != LifeStage::Baby
    }

    pub(super) fn strolls_allowed(&self) -> bool {
        !self.alert.raised && !self.under_raid()
    }

    /// The tiles of the places people visit.
    fn gathering_tiles(&self) -> BTreeSet<Pos> {
        let offerings = self
            .furniture
            .iter()
            .filter(|(_, f)| **f == Furniture::OfferingPlace)
            .map(|(&p, _)| p);
        let zones = self
            .zones
            .iter()
            .filter(|(_, z)| {
                matches!(
                    z.kind,
                    ZoneKind::Tavern | ZoneKind::Temple | ZoneKind::Library | ZoneKind::Guildhall
                )
            })
            .flat_map(|(_, z)| z.area.positions());
        offerings.chain(zones).collect()
    }

    /// Moves off the idle who stand in a place others come to visit, or
    /// on the same tile as somebody else.
    pub(super) fn assign_strolls(&mut self) {
        if !self.strolls_allowed() {
            return;
        }
        let beats = STROLL_EVERY / super::ASSIGN_PERIOD;
        let beat = self.tick / super::ASSIGN_PERIOD;
        let mut due: Vec<CitizenId> = self
            .citizens
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| (beat + u64::from(id.index())).is_multiple_of(beats))
            .filter(|id| !self.strolls.contains_key(id) && self.may_stroll(*id))
            .collect();
        if due.is_empty() {
            return;
        }
        let mut stood: BTreeMap<Pos, u16> = BTreeMap::new();
        for (id, c) in self.citizens.iter() {
            if self.stage_of(id) != LifeStage::Baby && !self.strolls.contains_key(&id) {
                *stood.entry(c.pos).or_default() += 1;
            }
        }
        let gathering = self.gathering_tiles();
        let mut taken: BTreeSet<Pos> = self.visit_claims().into_keys().collect();
        taken.extend(stood.keys());
        taken.extend(self.strolls.values().filter_map(|p| p.first()));
        // Each pass starts further along, so those with nowhere to go do
        // not hold up the rest.
        let first = (self.tick / STROLL_EVERY) as usize * STROLL_SEARCHES % due.len();
        due.rotate_left(first);
        let mut searches = 0;
        for cid in due {
            let at = self.citizens.get(cid).expect("listed").pos;
            let seated = self.furniture.get(&at) == Some(&Furniture::Chair);
            let shared = stood[&at] > 1;
            if !shared && (seated || !gathering.contains(&at)) {
                continue;
            }
            if searches == STROLL_SEARCHES {
                break;
            }
            searches += 1;
            let Some(path) = self.stroll_from(cid, shared, &gathering, &taken) else {
                continue;
            };
            taken.insert(path[0]);
            // Whoever is left has the tile to themselves.
            *stood.get_mut(&at).expect("they stand there") -= 1;
            self.strolls.insert(cid, path);
        }
    }

    /// Whether a stroll may end on `p`.
    pub(super) fn may_rest(&self, cid: CitizenId, p: Pos, gathering: &BTreeSet<Pos>) -> bool {
        let chair = match self.furniture.get(&p) {
            None => false,
            Some(Furniture::Chair) => true,
            Some(_) => return false,
        };
        let wall = |dx, dy| {
            self.map
                .get(p.offset(dx, dy, 0))
                .is_none_or(|t| t.shape() == Shape::Wall)
        };
        let doorway = (wall(1, 0) && wall(-1, 0)) || (wall(0, 1) && wall(0, -1));
        let stair = self
            .map
            .get(p)
            .is_none_or(|t| matches!(t.shape(), Shape::Stair | Shape::Ramp));
        let private = self.zones.iter().any(|(_, z)| {
            matches!(
                z.kind,
                ZoneKind::Bedroom | ZoneKind::Jail | ZoneKind::Hospital
            ) && z.area.contains(p)
                && !z.houses(cid)
        });
        !doorway
            && !stair
            && !private
            && (chair || !gathering.contains(&p))
            && !self.farms.contains_key(&p)
            && !self.planned_farms.contains(&p)
            && !self.mechs.contains_key(&p)
            && self.may_work(cid, p)
    }

    /// Where a stroll is drawn toward: home, a free seat or a friend, one
    /// of the three by chance, and where they stand if they have none.
    /// The second value says they mean to sit.
    fn stroll_aim(&self, cid: CitizenId, taken: &BTreeSet<Pos>, rng: &mut Rng) -> (Pos, bool) {
        let c = self.citizens.get(cid).expect("live");
        let from = c.pos;
        let far =
            |p: Pos| (p.x - from.x).abs().max((p.y - from.y).abs()) + 8 * (p.z - from.z).abs();
        let home = || {
            let beds = |kind| {
                self.zones
                    .iter()
                    .filter(move |(_, z)| z.kind == kind)
                    .filter(|(_, z)| kind == ZoneKind::Dormitory || z.houses(cid))
                    .filter_map(|(_, z)| super::housing::middle(z.area.positions()))
                    .min_by_key(|&p| far(p))
            };
            beds(ZoneKind::Bedroom).or_else(|| beds(ZoneKind::Dormitory))
        };
        let seat = || {
            self.furniture
                .iter()
                .filter(|&(p, f)| {
                    *f == Furniture::Chair && !taken.contains(p) && self.connected(from, *p)
                })
                .map(|(&p, _)| p)
                .min_by_key(|&p| far(p))
        };
        let friend = |rng: &mut Rng| {
            let friends: BTreeSet<_> = c.bonds.friends().collect();
            let at: Vec<Pos> = self
                .citizens
                .iter()
                .filter(|(_, o)| o.person.is_some_and(|p| friends.contains(&p)))
                .map(|(_, o)| o.pos)
                .filter(|&p| self.connected(from, p))
                .collect();
            (!at.is_empty()).then(|| at[rng.next_u64() as usize % at.len()])
        };
        let aim = match rng.next_u64() % 3 {
            0 => home().map(|p| (p, false)),
            1 => seat().map(|p| (p, true)),
            _ => friend(rng).map(|p| (p, false)),
        };
        aim.or_else(|| home().map(|p| (p, false)))
            .unwrap_or((from, false))
    }

    /// The steps of a stroll, the next one last: to a tile nobody has, as
    /// near the aim as [`STROLL_STEPS`] reach. Nobody indoors goes out. One
    /// who shares a tile and finds nowhere else stands apart in the place
    /// they are in.
    fn stroll_from(
        &self,
        cid: CitizenId,
        shared: bool,
        gathering: &BTreeSet<Pos>,
        taken: &BTreeSet<Pos>,
    ) -> Option<Vec<Pos>> {
        let start = self.citizens.get(cid).expect("live").pos;
        let mut rng = Rng::mixed(hash(self.tick ^ STROLL_SALT, 42, i64::from(cid.index()), 0));
        let (aim, sit) = self.stroll_aim(cid, taken, &mut rng);
        let indoors = !self.open_sky(start);
        let mut came: BTreeMap<Pos, Pos> = BTreeMap::from([(start, start)]);
        let mut queue = VecDeque::from([(start, 0u8)]);
        // The flag marks a tile to stand on only for want of another.
        let mut best: Option<((bool, i32), Pos)> = None;
        while let Some((p, steps)) = queue.pop_front() {
            if p != start {
                let off = (p.x - aim.x).abs().max((p.y - aim.y).abs()) + 8 * (p.z - aim.z).abs();
                // Some spread, so those drawn to one place stand about it.
                let spread = if sit && p == aim {
                    0
                } else {
                    1 + (rng.next_u64() % 4) as i32
                };
                let rank = |last: bool| (last, off + spread);
                let better = |last| best.is_none_or(|(score, _)| rank(last) < score);
                if better(false) && !taken.contains(&p) {
                    if self.may_rest(cid, p, gathering) {
                        best = Some((rank(false), p));
                    } else if shared && better(true) && self.may_rest(cid, p, &BTreeSet::new()) {
                        best = Some((rank(true), p));
                    }
                }
            }
            if steps == STROLL_STEPS {
                continue;
            }
            for_each_step(&self.map, p, |n| {
                if !(indoors && self.open_sky(n)) {
                    came.entry(n).or_insert_with(|| {
                        queue.push_back((n, steps + 1));
                        p
                    });
                }
            });
        }
        let mut at = best?.1;
        let mut path = Vec::new();
        while at != start {
            path.push(at);
            at = came[&at];
        }
        Some(path)
    }

    /// One tick of the stroll of a citizen with no path of their own. Any
    /// work, need or danger ends it where they are.
    pub(super) fn step_stroll(&mut self, cid: CitizenId) {
        let go = self.strolls_allowed() && self.may_stroll(cid);
        let next = self.strolls.get(&cid).and_then(|p| p.last().copied());
        let Some(next) = next.filter(|&n| go && self.map.walkable(n)) else {
            self.drop_stroll(cid);
            return;
        };
        let c = self.citizens.get_mut(cid).expect("live");
        if c.move_cooldown > 0 {
            c.move_cooldown -= 1;
            return;
        }
        c.pos = next;
        // Half the pace of someone with somewhere to be.
        c.move_cooldown = 2 * MOVE_TICKS - 1 + c.body.slowness();
        let path = self.strolls.get_mut(&cid).expect("just read");
        path.pop();
        if path.is_empty() {
            self.drop_stroll(cid);
        }
    }

    pub(super) fn drop_stroll(&mut self, cid: CitizenId) {
        self.strolls.remove(&cid);
    }

    pub(super) fn hash_strolls(&self, h: &mut super::Fnv) {
        for (&cid, path) in &self.strolls {
            h.write(u64::from(cid.index()));
            h.write(path.len() as u64);
            for &p in path {
                h.pos(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fight::tests::populous_town;
    use crate::world::squads::Duty;
    use crate::{
        ATLAS_SIZES, Area, Atlas, Command, DAY_TICKS, Folk, Home, Map, Medium, REVEL_EVERY, Tile,
        material,
    };

    const Z: i32 = 10;

    fn folk(n: usize) -> World {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let mut w = World::new(Map::layered(2, 2, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
        w.set_people(a.people.clone());
        for (i, &p) in a
            .people
            .adults_at(Home::Town(populous_town(&a, n)))
            .iter()
            .take(n)
            .enumerate()
        {
            w.submit(Command::SpawnPerson {
                at: Pos::new(3 + i as i32 % 12, 3 + i as i32 / 12, Z),
                person: p,
            });
        }
        for m in [material::FOOD, material::DRINK] {
            w.submit(Command::AddGoods {
                at: Pos::new(5, 14, Z),
                material: m,
                amount: 3000,
            });
        }
        w.step();
        w
    }

    fn zone(w: &mut World, kind: ZoneKind, from: (i32, i32), to: (i32, i32)) {
        w.submit(Command::SetZone {
            area: Area::new(Pos::new(from.0, from.1, Z), Pos::new(to.0, to.1, Z)),
            zone: Some(kind),
        });
        w.step();
    }

    fn ids(w: &World) -> Vec<CitizenId> {
        w.citizens.iter().map(|(id, _)| id).collect()
    }

    fn visiting(w: &World) -> Vec<Pos> {
        w.citizens
            .iter()
            .filter_map(|(_, c)| c.revel.map(|v| v.at).or(c.pray.map(|v| v.at)))
            .collect()
    }

    /// Calls `send` on later assignment ticks, nobody moving, until all go.
    fn send_all(w: &mut World, send: fn(&mut World)) {
        w.tick = REVEL_EVERY * 2;
        for id in ids(w) {
            let c = w.citizens.get_mut(id).unwrap();
            c.revelry.last = 0;
            c.faith.prayed = 0;
        }
        for _ in 0..100 {
            send(w);
            if visiting(w).len() == w.citizens.len() {
                return;
            }
            w.tick += super::super::ASSIGN_PERIOD;
        }
        panic!("not all went");
    }

    fn walk_there(w: &mut World) {
        for _ in 0..300 {
            if w.citizens.iter().all(|(_, c)| c.path.is_empty()) {
                return;
            }
            w.move_citizens();
        }
        panic!("still walking");
    }

    fn distinct(at: &[Pos]) -> usize {
        at.iter().collect::<BTreeSet<_>>().len()
    }

    #[test]
    fn twelve_visitors_to_a_45_tile_tavern_stand_on_12_tiles() {
        let mut w = folk(12);
        zone(&mut w, ZoneKind::Tavern, (10, 10), (18, 14));
        assert_eq!(w.tavern_spots().len(), 45);
        send_all(&mut w, World::assign_revels);
        walk_there(&mut w);
        let stand: Vec<Pos> = w.citizens.iter().map(|(_, c)| c.pos).collect();
        assert_eq!(distinct(&stand), 12, "{stand:?}");
        assert!(stand.iter().all(|p| w.tavern_spots().contains(p)));
        assert_eq!(stand, visiting(&w));
    }

    #[test]
    fn seats_are_taken_first_even_when_they_are_farthest() {
        let mut w = folk(4);
        zone(&mut w, ZoneKind::Tavern, (10, 10), (18, 14));
        let chairs: Vec<Pos> = (0..3).map(|i| Pos::new(18, 12 + i, Z)).collect();
        for &p in &chairs {
            w.furniture.insert(p, Furniture::Chair);
        }
        send_all(&mut w, World::assign_revels);
        let at = visiting(&w);
        assert!(chairs.iter().all(|p| at.contains(p)), "{at:?}");
        assert_eq!(distinct(&at), 4);
    }

    #[test]
    fn a_full_tavern_is_shared_evenly_and_nobody_waits() {
        let mut w = folk(5);
        zone(&mut w, ZoneKind::Tavern, (10, 10), (11, 10));
        send_all(&mut w, World::assign_revels);
        let at = visiting(&w);
        let mut counts: Vec<usize> = w
            .tavern_spots()
            .iter()
            .map(|s| at.iter().filter(|&p| p == s).count())
            .collect();
        counts.sort_unstable();
        assert_eq!(counts, [2, 3]);
        for _ in 0..DAY_TICKS {
            w.step();
        }
        assert!(visiting(&w).is_empty(), "every visit ends");
    }

    #[test]
    fn a_chair_out_of_reach_does_not_stop_the_trip() {
        let mut w = folk(1);
        zone(&mut w, ZoneKind::Tavern, (10, 10), (12, 10));
        let chair = Pos::new(12, 10, Z);
        w.furniture.insert(chair, Furniture::Chair);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let p = chair.offset(dx, dy, 0);
            w.map.set(p, Tile::new(material::STONE, Shape::Wall));
        }
        w.reach = crate::reach::Reach::new(&w.map);
        send_all(&mut w, World::assign_revels);
        assert_eq!(visiting(&w), [Pos::new(10, 10, Z)]);
    }

    #[test]
    fn believers_spread_over_a_temple() {
        let mut w = folk(6);
        zone(&mut w, ZoneKind::Temple, (10, 10), (12, 12));
        assert!(w.citizens.iter().all(|(_, c)| c.faith.deity.is_some()));
        send_all(&mut w, World::assign_prayers);
        walk_there(&mut w);
        let stand: Vec<Pos> = w.citizens.iter().map(|(_, c)| c.pos).collect();
        assert_eq!(distinct(&stand), 6, "{stand:?}");
    }

    #[test]
    fn a_tile_claimed_for_one_kind_of_visit_is_taken_for_the_others() {
        let mut w = folk(2);
        zone(&mut w, ZoneKind::Temple, (10, 10), (11, 10));
        zone(&mut w, ZoneKind::Tavern, (10, 10), (11, 10));
        let [a, b] = ids(&w)[..] else { panic!() };
        w.citizens.get_mut(a).unwrap().pray = Some(crate::Pray {
            at: Pos::new(10, 10, Z),
            left: 60,
        });
        let mut claims = w.visit_claims();
        let spots = w.tavern_spots();
        assert_eq!(
            w.walk_to_place(b, &spots, &mut claims),
            Some(Pos::new(11, 10, Z))
        );
    }

    #[test]
    fn readers_spread_over_a_library() {
        let mut w = folk(4);
        zone(&mut w, ZoneKind::Library, (10, 10), (12, 12));
        w.write_book(
            Pos::new(10, 10, Z),
            "On Mining".into(),
            None,
            Medium::Scroll,
            Folk::Men,
            vec![crate::Knowledge::Lore(0)],
        );
        for id in ids(&w) {
            let c = w.citizens.get_mut(id).unwrap();
            c.languages = vec![Folk::Men];
            c.read_last = 0;
            for _ in 0..10_000 {
                c.skills.practice(crate::Labors::CRAFTING);
            }
        }
        w.tick = REVEL_EVERY * 40;
        for _ in 0..100 {
            w.assign_readings();
            w.tick += super::super::ASSIGN_PERIOD;
        }
        let at: Vec<Pos> = w
            .citizens
            .iter()
            .filter_map(|(_, c)| c.reading.map(|r| r.at))
            .collect();
        assert_eq!((at.len(), distinct(&at)), (4, 4), "{at:?}");
    }

    fn positions(w: &World) -> Vec<Pos> {
        w.citizens.iter().map(|(_, c)| c.pos).collect()
    }

    /// Everyone on `at`, doing nothing.
    fn crowd(w: &mut World, at: Pos) {
        for id in ids(w) {
            let c = w.citizens.get_mut(id).unwrap();
            c.pos = at;
            c.path.clear();
        }
    }

    #[test]
    fn the_idle_on_one_tile_spread_out_within_a_day() {
        let mut w = folk(12);
        crowd(&mut w, Pos::new(16, 16, Z));
        for _ in 0..DAY_TICKS {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
        }
        let at = positions(&w);
        assert_eq!(distinct(&at), 12, "{at:?}");
    }

    #[test]
    fn the_idle_shut_in_a_tavern_still_stand_apart() {
        let mut w = folk(4);
        zone(&mut w, ZoneKind::Tavern, (14, 14), (18, 18));
        let wall = Tile::new(material::STONE, Shape::Wall);
        for i in 13..=19 {
            for p in [(i, 13), (i, 19), (13, i), (19, i)] {
                w.map.set(Pos::new(p.0, p.1, Z), wall);
            }
        }
        w.reach.rebuild(&w.map);
        for id in ids(&w) {
            w.citizens.get_mut(id).unwrap().revelry.last = u64::MAX;
        }
        crowd(&mut w, Pos::new(16, 16, Z));
        for _ in 0..DAY_TICKS {
            w.step();
        }
        let at = positions(&w);
        assert_eq!(distinct(&at), 4, "{at:?}");
        // Alone on a tile there, nobody shuffles about inside for nothing.
        let id = ids(&w)[0];
        let gathering = w.gathering_tiles();
        let none = BTreeSet::new();
        assert_eq!(w.stroll_from(id, false, &gathering, &none), None);
        assert!(w.stroll_from(id, true, &gathering, &none).is_some());
    }

    #[test]
    fn a_crowd_moves_off_a_few_at_a_time_and_each_in_turn() {
        let mut w = folk(30);
        crowd(&mut w, Pos::new(16, 16, Z));
        let mut pass = |tick| {
            w.strolls.clear();
            w.tick = tick;
            w.assign_strolls();
            w.strolls.keys().copied().collect::<Vec<_>>()
        };
        let first = pass(STROLL_EVERY);
        assert_eq!(first.len(), STROLL_SEARCHES);
        assert_ne!(pass(2 * STROLL_EVERY), first);
    }

    #[test]
    fn one_already_strolling_keeps_their_way() {
        let (mut w, id) = strolling();
        let at = w.citizens.get(id).unwrap().pos;
        zone(&mut w, ZoneKind::Tavern, (at.x, at.y), (at.x, at.y));
        let path = w.strolls[&id].clone();
        for _ in 0..10 {
            w.tick += super::super::ASSIGN_PERIOD;
            w.assign_strolls();
        }
        assert_eq!(w.strolls[&id], path);
    }

    #[test]
    fn one_posted_to_an_engine_is_not_sent_on_a_visit() {
        let mut w = folk(2);
        zone(&mut w, ZoneKind::Tavern, (10, 10), (11, 10));
        zone(&mut w, ZoneKind::Temple, (13, 10), (14, 10));
        zone(&mut w, ZoneKind::Library, (16, 10), (17, 10));
        w.write_book(
            Pos::new(16, 10, Z),
            "On Mining".into(),
            None,
            Medium::Scroll,
            Folk::Men,
            vec![crate::Knowledge::Lore(0)],
        );
        let [posted, free] = ids(&w)[..] else {
            panic!()
        };
        let mut posting = crate::world::manning::Posting::default();
        posting.seats.push(Some(posted));
        w.posted.insert(Pos::new(1, 1, Z), posting);
        for send in [
            World::assign_revels,
            World::assign_prayers,
            World::assign_readings,
        ] {
            for id in ids(&w) {
                let c = w.citizens.get_mut(id).unwrap();
                c.revel = None;
                c.pray = None;
                c.reading = None;
                c.path.clear();
                c.revelry.last = 0;
                c.faith.prayed = 0;
                c.read_last = 0;
                c.languages = vec![Folk::Men];
                for _ in 0..10_000 {
                    c.skills.practice(crate::Labors::CRAFTING);
                }
            }
            w.tick = REVEL_EVERY * 40;
            let mut went = false;
            for _ in 0..100 {
                send(&mut w);
                let c = w.citizens.get(posted).unwrap();
                assert!(c.revel.is_none() && c.pray.is_none() && c.reading.is_none());
                let c = w.citizens.get(free).unwrap();
                went |= c.revel.is_some() || c.pray.is_some() || c.reading.is_some();
                w.tick += super::super::ASSIGN_PERIOD;
            }
            assert!(went, "the other one does go");
        }
    }

    #[test]
    fn a_lone_idler_leaves_a_tavern_but_not_a_seat_or_open_floor() {
        let mut w = folk(1);
        zone(&mut w, ZoneKind::Tavern, (14, 14), (16, 16));
        let id = ids(&w)[0];
        w.citizens.get_mut(id).unwrap().revelry.last = u64::MAX;
        let run = |w: &mut World, at: Pos| {
            crowd(w, at);
            for _ in 0..DAY_TICKS {
                w.step();
            }
            positions(w)[0]
        };
        let corner = Pos::new(14, 14, Z);
        let left = run(&mut w, corner);
        assert!(!w.tavern_spots().contains(&left), "{left:?}");
        w.furniture.insert(corner, Furniture::Chair);
        assert_eq!(run(&mut w, corner), corner);
        let open = Pos::new(25, 25, Z);
        assert_eq!(run(&mut w, open), open);
    }

    /// Two on one tile with a stroll just begun by the first.
    fn strolling() -> (World, CitizenId) {
        let mut w = folk(2);
        // Beds some way off, so the stroll is a long one.
        zone(&mut w, ZoneKind::Dormitory, (26, 16), (28, 18));
        crowd(&mut w, Pos::new(16, 16, Z));
        for _ in 0..DAY_TICKS {
            w.step();
            if let Some(&id) = w.strolls.keys().next() {
                return (w, id);
            }
        }
        panic!("nobody strolled");
    }

    #[test]
    fn a_stroller_takes_work_at_once() {
        let (mut w, id) = strolling();
        assert!(w.citizens.get(id).unwrap().idle());
        let other = ids(&w).into_iter().find(|&o| o != id).unwrap();
        w.citizens.get_mut(other).unwrap().labors = crate::Labors::default();
        w.citizens.get_mut(id).unwrap().labors = crate::Labors::HAULING;
        let at = w.citizens.get(id).unwrap().pos;
        let pile = Pos::new(at.x + 3, at.y, Z);
        w.submit(Command::AddGoods {
            at: pile,
            material: material::STONE,
            amount: 1,
        });
        w.submit(Command::SetStockpile {
            area: Area::single(Pos::new(2, 2, Z)),
            on: true,
        });
        let mut ticks = 0;
        while w.citizens.get(id).unwrap().haul.is_none() {
            w.step();
            ticks += 1;
            assert!(ticks <= 2 * super::super::ASSIGN_PERIOD, "not taken");
        }
        w.step();
        assert!(!w.strolls.contains_key(&id));
    }

    #[test]
    fn work_danger_and_posts_end_a_stroll_where_it_is() {
        let ends = |change: &dyn Fn(&mut World, CitizenId)| {
            let (mut w, id) = strolling();
            let at = w.citizens.get(id).unwrap().pos;
            change(&mut w, id);
            for _ in 0..2 * MOVE_TICKS + 2 {
                w.move_citizens();
            }
            assert!(!w.strolls.contains_key(&id));
            assert_eq!(w.citizens.get(id).unwrap().pos, at);
        };
        ends(&|w, id| {
            w.citizens.get_mut(id).unwrap().arms.duty = Some(Duty::Go {
                at: Pos::new(1, 1, Z),
                left: 10,
            });
        });
        ends(&|w, _| w.alert.raised = true);
        ends(&|w, _| w.raid = true);
        ends(&|w, id| {
            w.citizens.get_mut(id).unwrap().body = crate::Body::wounded_for_tests();
        });
        ends(&|w, id| {
            let pos = w.citizens.get(id).unwrap().pos.offset(4, 0, 0);
            w.raiders.insert(crate::world::raid::Raider {
                pos,
                person: 0,
                band: 77,
                body: crate::Body::default(),
                gear: Vec::new(),
                ammo: 0,
                path: Vec::new(),
                move_cooldown: 0,
                loot: None,
                leaving: false,
            });
        });
        ends(&|w, id| {
            let pos = w.citizens.get(id).unwrap().pos.offset(4, 0, 0);
            w.spawn_animal(pos, crate::Species::DireWolf, false);
            assert!(w.giant_near(pos));
        });
        ends(&|w, _| w.people.year = -1000);
        ends(&|w, id| {
            let mut posting = crate::world::manning::Posting::default();
            posting.seats.push(Some(id));
            w.posted.insert(Pos::new(1, 1, Z), posting);
        });
        ends(&|w, id| w.citizens.get_mut(id).unwrap().feelings.sulk = 100);
        ends(&|w, id| {
            w.citizens.get_mut(id).unwrap().errand = Some(crate::world::Errand {
                need: crate::world::needs::Need::Sleep,
                at: Pos::new(1, 1, Z),
            });
        });
    }

    #[test]
    fn nobody_sets_off_from_a_post_on_duty_or_in_an_alert() {
        let held = |change: &dyn Fn(&mut World)| {
            let mut w = folk(2);
            crowd(&mut w, Pos::new(16, 16, Z));
            change(&mut w);
            for _ in 0..10 {
                w.tick += super::super::ASSIGN_PERIOD;
                w.assign_strolls();
            }
            w.strolls.len()
        };
        assert_eq!(held(&|_| {}), 1, "one of two moves off");
        assert_eq!(held(&|w| w.alert.raised = true), 0);
        assert_eq!(
            held(&|w| {
                for id in ids(w) {
                    w.citizens.get_mut(id).unwrap().arms.duty = Some(Duty::Go {
                        at: Pos::new(1, 1, Z),
                        left: 10,
                    });
                }
            }),
            0
        );
        assert_eq!(
            held(&|w| {
                let mut posting = crate::world::manning::Posting::default();
                posting.seats.extend(ids(w).into_iter().map(Some));
                w.posted.insert(Pos::new(1, 1, Z), posting);
            }),
            0
        );
    }

    #[test]
    fn a_stroll_ends_off_plots_doorways_stairs_and_other_rooms() {
        let mut w = folk(2);
        let [a, b] = ids(&w)[..] else { panic!() };
        let none = BTreeSet::new();
        let p = Pos::new(20, 20, Z);
        assert!(w.may_rest(a, p, &none));
        assert!(!w.may_rest(a, p, &BTreeSet::from([p])), "a gathering place");
        w.furniture.insert(p, Furniture::Chair);
        assert!(w.may_rest(a, p, &BTreeSet::from([p])), "but for a seat");
        w.furniture.insert(p, Furniture::Bed);
        assert!(!w.may_rest(a, p, &none));
        w.furniture.remove(&p);
        w.planned_farms.insert(p);
        assert!(!w.may_rest(a, p, &none));
        w.planned_farms.clear();
        w.farms.insert(p, Default::default());
        assert!(!w.may_rest(a, p, &none));
        w.farms.clear();
        w.mechs.insert(p, crate::world::mechanism::Mech::PlumbPipe);
        assert!(!w.may_rest(a, p, &none));
        w.mechs.clear();
        w.burrows.insert(1, Default::default());
        w.citizens.get_mut(a).unwrap().burrow = Some(1);
        assert!(!w.may_rest(a, p, &none), "outside their burrow");
        w.citizens.get_mut(a).unwrap().burrow = None;
        zone(&mut w, ZoneKind::Bedroom, (20, 20), (20, 20));
        let room = w.zones.id_at(0).unwrap();
        w.zones.get_mut(room).unwrap().owner = Some(b);
        assert!(!w.may_rest(a, p, &none));
        assert!(w.may_rest(b, p, &none));
        w.zones.remove(room);
        let wall = Tile::new(material::STONE, Shape::Wall);
        w.map.set(p.offset(1, 0, 0), wall);
        assert!(w.may_rest(a, p, &none), "one wall beside is no doorway");
        w.map.set(p.offset(-1, 0, 0), wall);
        assert!(!w.may_rest(a, p, &none));
        let s = Pos::new(8, 20, Z);
        w.map.set(s, Tile::new(material::STONE, Shape::Stair));
        assert!(!w.may_rest(a, s, &none));
    }

    #[test]
    fn nobody_indoors_strolls_out_under_the_sky() {
        let mut w = folk(1);
        let id = ids(&w)[0];
        let start = w.citizens.get(id).unwrap().pos;
        // A roof over them and everywhere west of them.
        let (_, height, _) = w.map.size();
        for x in 0..=start.x {
            for y in 0..height {
                w.map.set(
                    Pos::new(x, y, Z + 1),
                    Tile::new(material::STONE, Shape::Wall),
                );
            }
        }
        assert!(!w.open_sky(start));
        let none = BTreeSet::new();
        for tick in 0..50 {
            w.tick = tick;
            let path = w
                .stroll_from(id, false, &none, &none)
                .expect("indoors west");
            assert!(path.iter().all(|&p| !w.open_sky(p)), "{path:?}");
        }
    }

    #[test]
    fn a_save_in_the_middle_of_a_visit_and_a_stroll_goes_on_the_same() {
        let mut w = folk(8);
        zone(&mut w, ZoneKind::Tavern, (10, 10), (13, 12));
        let mut ticks = 0;
        while visiting(&w).is_empty() || w.strolls.is_empty() {
            w.step();
            ticks += 1;
            assert!(ticks < 20 * DAY_TICKS, "never both at once");
        }
        let mut loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.strolls, w.strolls);
        assert_eq!(loaded.state_hash(), w.state_hash());
        for _ in 0..DAY_TICKS {
            w.step();
            loaded.step();
        }
        assert_eq!(loaded.state_hash(), w.state_hash());
    }

    #[test]
    fn a_save_from_before_strolls_loads_with_nobody_out() {
        let mut w = folk(3);
        w.set_auto_judge(false);
        w.belongings.clear();
        // Older saves have no list of rings.
        w.people.rings.clear();
        let old = World::load_bytes(&w.save_bytes_as(79)).unwrap();
        assert!(old.strolls.is_empty());
        assert_eq!(old.state_hash(), w.state_hash());
    }

    #[test]
    fn the_same_seed_gives_the_same_strolls_and_they_are_in_the_hash() {
        let (mut a, id) = strolling();
        let (b, _) = strolling();
        assert_eq!(a.state_hash(), b.state_hash());
        a.strolls.remove(&id);
        assert_ne!(a.state_hash(), b.state_hash());
    }
}
