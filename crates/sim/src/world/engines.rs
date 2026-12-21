//! Siege engines. A ballista shoots a straight line along the way it
//! faces; a catapult lobs stone over walls at anything 10 to 40 tiles
//! off and lands up to 2 tiles wide of it. Both are built from stock
//! like other furniture, but only fire when a citizen who hunts mans
//! them, and each shot takes one piece of ammunition fetched from a
//! stockpile: a ballista bolt, or a unit of stone. Ammunition is spent
//! when the operator picks it up. Engines fire by themselves at
//! raiders unless told to hold fire.

use std::collections::BTreeSet;

use super::body::random_hit;
use super::mechanism::Mech;
use super::{CitizenId, Furniture, ItemKind, RaiderId, World};
use crate::{Labors, LifeStage, Pos, Rng, Wound, material};

/// Ticks an engine takes to be ready again after a shot.
pub const RELOAD_TICKS: u16 = 200;
/// Tiles a ballista shoots along its line.
pub const BALLISTA_RANGE: i32 = 30;
/// Nearest and farthest tile a catapult throws to.
pub const CATAPULT_MIN: i32 = 10;
pub const CATAPULT_MAX: i32 = 40;
/// Tiles a catapult stone lands wide of its mark, at most.
pub const SCATTER: i32 = 2;
/// Injury points of a ballista bolt and of a catapult stone.
const BOLT_POINTS: u8 = 4;
const STONE_POINTS: u8 = 5;
/// Raiders this near an engine, in tiles, call its crew out.
const ALARM_RANGE: i32 = 50;
/// Ticks an operator waits at an engine with no foe in range.
const STAND_DOWN: u16 = 120;
const SHOT_SALT: u64 = 0x6a09_e667_f3bc_c908;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum EngineKind {
    Ballista,
    Catapult,
}

impl EngineKind {
    pub fn of(piece: Furniture) -> Option<EngineKind> {
        match piece {
            Furniture::Ballista => Some(EngineKind::Ballista),
            Furniture::Catapult => Some(EngineKind::Catapult),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            EngineKind::Ballista => "Ballista",
            EngineKind::Catapult => "Catapult",
        }
    }
}

/// A ballista or catapult standing on a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Engine {
    pub kind: EngineKind,
    /// East, west, south, north: a ballista's line. A catapult has none.
    pub facing: u8,
    pub hold_fire: bool,
    pub loaded: bool,
    /// Ticks until the next shot may be made.
    pub reload: u16,
}

/// A citizen's errand to man an engine: fetch ammunition from `from`,
/// bring it to the engine, then wait there to shoot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Crew {
    pub engine: Pos,
    pub from: Pos,
    pub carrying: bool,
    /// The bolt set aside, for a ballista. A catapult's stone is a unit
    /// reserved at `from` instead.
    pub item: Option<super::ItemId>,
    /// Ticks spent at the engine with nothing to shoot.
    pub idle: u16,
}

const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn reach(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

impl World {
    pub fn engines(&self) -> &std::collections::BTreeMap<Pos, Engine> {
        &self.engines
    }

    pub(super) fn add_engine(&mut self, at: Pos, piece: Furniture) {
        if let Some(kind) = EngineKind::of(piece) {
            self.engines.insert(
                at,
                Engine {
                    kind,
                    facing: 0,
                    hold_fire: false,
                    loaded: false,
                    reload: 0,
                },
            );
        }
    }

    pub(super) fn drop_engine(&mut self, at: Pos) {
        self.engines.remove(&at);
        let crew: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.crew.is_some_and(|k| k.engine == at))
            .map(|(id, _)| id)
            .collect();
        for cid in crew {
            self.drop_crew(cid);
        }
    }

    /// Turns a ballista to the next side, or holds or frees its fire.
    pub(super) fn config_engine(&mut self, at: Pos, turn: bool, hold_fire: bool) {
        let Some(e) = self.engines.get_mut(&at) else {
            return;
        };
        if turn && e.kind == EngineKind::Ballista {
            e.facing = (e.facing + 1) % 4;
        }
        e.hold_fire = hold_fire;
    }

    /// Who is on their way to or standing at the engine.
    pub fn engine_crew(&self, at: Pos) -> Option<CitizenId> {
        self.citizens
            .iter()
            .find(|(_, c)| c.crew.is_some_and(|k| k.engine == at))
            .map(|(id, _)| id)
    }

    fn manned(&self, at: Pos) -> bool {
        self.engine_crew(at).is_some_and(|cid| {
            self.citizens
                .get(cid)
                .is_some_and(|c| c.pos == at && c.path.is_empty())
        })
    }

    /// Tiles with a piece of ammunition free to take for the engine.
    fn ammo_spots(&self, kind: EngineKind) -> BTreeSet<Pos> {
        match kind {
            EngineKind::Ballista => self
                .item_at
                .iter()
                .filter(|(p, _)| self.stockpile.contains(p))
                .filter(|(_, ids)| ids.iter().any(|&i| self.free_bolt(i)))
                .map(|(&p, _)| p)
                .collect(),
            EngineKind::Catapult => self
                .piles
                .iter()
                .filter(|(p, pile)| {
                    self.stockpile.contains(p)
                        && material::matches(material::STONE, pile.material)
                        && pile.amount > pile.reserved
                })
                .map(|(&p, _)| p)
                .collect(),
        }
    }

    fn free_bolt(&self, id: super::ItemId) -> bool {
        self.items
            .get(id)
            .is_some_and(|i| i.kind == ItemKind::BallistaBolt && i.carrier.is_none())
    }

    /// Why the engine at `at` is not shooting, or that it is ready.
    pub fn engine_status(&self, at: Pos) -> &'static str {
        let Some(e) = self.engines.get(&at) else {
            return "";
        };
        let crewed = self.engine_crew(at).is_some();
        if e.hold_fire {
            "Holding fire"
        } else if !e.loaded && !crewed && self.ammo_spots(e.kind).is_empty() {
            "No ammo"
        } else if !crewed && !e.loaded {
            "No operator"
        } else if !e.loaded {
            "Fetching ammo"
        } else if !self.manned(at) {
            "No operator"
        } else if e.reload > 0 {
            "Reloading"
        } else {
            "Ready"
        }
    }

    fn foes_near(&self, at: Pos) -> bool {
        self.raiders.iter().any(|(_, r)| {
            !self.raider_hidden(r.band) && r.pos.z == at.z && reach(r.pos, at) <= ALARM_RANGE
        })
    }

    /// Sends an idle hunter to fetch ammunition for each engine that has
    /// foes about and no crew.
    pub(super) fn assign_crews(&mut self) {
        if self.engines.is_empty() || self.raiders.is_empty() {
            return;
        }
        let engines: Vec<(Pos, Engine)> = self.engines.iter().map(|(&p, &e)| (p, e)).collect();
        for (at, e) in engines {
            if e.hold_fire || self.engine_crew(at).is_some() || !self.foes_near(at) {
                continue;
            }
            let spots = self.ammo_spots(e.kind);
            if !e.loaded && spots.is_empty() {
                continue;
            }
            self.send_crew(at, e, &spots);
        }
    }

    fn send_crew(&mut self, at: Pos, e: Engine, spots: &BTreeSet<Pos>) {
        let goal: BTreeSet<Pos> = if e.loaded {
            BTreeSet::from([at])
        } else {
            spots.clone()
        };
        let mut best: Option<(i32, CitizenId)> = None;
        for (cid, c) in self.citizens.iter() {
            let eligible = c.idle()
                && c.crew.is_none()
                && c.labors.contains(Labors::HUNTING)
                && c.body.hands_free()
                && self.stage_of(cid) >= LifeStage::Adult
                && self.allowed_labors(cid).contains(Labors::HUNTING);
            let near = reach(c.pos, at);
            if eligible && best.is_none_or(|(d, _)| near < d) {
                best = Some((near, cid));
            }
        }
        let Some((_, cid)) = best else {
            return;
        };
        let start = self.citizens.get(cid).expect("live").pos;
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, start, &mut path, 0, |p| {
            goal.contains(&p).then_some((0, ()))
        });
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        let Some((from, _)) = found else {
            return;
        };
        c.crew = Some(Crew {
            engine: at,
            from,
            carrying: e.loaded,
            item: None,
            idle: 0,
        });
        if !e.loaded {
            self.claim_ammo(cid, e.kind, from);
        }
    }

    /// Sets one piece at `from` aside for `cid`.
    fn claim_ammo(&mut self, cid: CitizenId, kind: EngineKind, from: Pos) {
        match kind {
            EngineKind::Ballista => {
                let found = self
                    .item_at
                    .get(&from)
                    .and_then(|ids| ids.iter().copied().find(|&i| self.free_bolt(i)));
                if let Some(i) = found {
                    self.items.get_mut(i).expect("live").carrier = Some(cid);
                    self.citizens
                        .get_mut(cid)
                        .expect("live")
                        .crew
                        .as_mut()
                        .expect("set")
                        .item = Some(i);
                }
            }
            EngineKind::Catapult => {
                if let Some(p) = self.piles.get_mut(&from) {
                    p.reserved += 1;
                }
            }
        }
    }

    /// Gives back what the crew had set aside.
    pub(super) fn drop_crew(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let Some(job) = c.crew.take() else {
            return;
        };
        c.path.clear();
        if job.carrying {
            if let Some(i) = job.item {
                let at = self.citizens.get(cid).expect("live").pos;
                self.place_item(i, at);
            }
            return;
        }
        if let Some(i) = job.item {
            if let Some(i) = self.items.get_mut(i) {
                i.carrier = None;
            }
        } else if let Some(p) = self.piles.get_mut(&job.from) {
            p.reserved = p.reserved.saturating_sub(1);
        }
    }

    /// One tick of a crew member at the end of their path.
    pub(super) fn work_crew(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let (job, pos) = (c.crew.expect("called for crew"), c.pos);
        if self.mechs.contains_key(&job.engine) {
            self.work_load(cid, job);
            return;
        }
        if self.furniture.get(&job.engine) == Some(&Furniture::ScrewPump) {
            self.work_crank(cid, job);
            return;
        }
        if self.pushes_cart(job.engine) {
            self.work_push(cid, job);
            return;
        }
        let Some(e) = self.engines.get(&job.engine).copied() else {
            self.drop_crew(cid);
            return;
        };
        if e.hold_fire && !job.carrying {
            self.drop_crew(cid);
            return;
        }
        if !job.carrying && pos == job.from {
            self.take_ammo(cid, e.kind, job);
        } else if !job.carrying {
            self.drop_crew(cid);
        } else if pos != job.engine {
            self.walk_to_engine(cid, job);
        } else {
            self.stand_at_engine(cid, job, e);
        }
    }

    fn take_ammo(&mut self, cid: CitizenId, kind: EngineKind, job: Crew) {
        let taken = match kind {
            EngineKind::Ballista => job.item.is_some_and(|i| {
                self.lift_item(i);
                self.items.remove(i);
                true
            }),
            EngineKind::Catapult => match self.piles.get_mut(&job.from) {
                Some(p) if p.amount > 0 && p.reserved > 0 => {
                    p.amount -= 1;
                    p.reserved -= 1;
                    self.prune(job.from);
                    true
                }
                _ => false,
            },
        };
        if !taken {
            self.drop_crew(cid);
            return;
        }
        self.goods_version += 1;
        self.citizens.get_mut(cid).expect("live").crew = Some(Crew {
            carrying: true,
            item: None,
            ..job
        });
        self.walk_to_engine(cid, job);
    }

    pub(super) fn walk_to_engine(&mut self, cid: CitizenId, job: Crew) {
        let start = self.citizens.get(cid).expect("live").pos;
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, start, &mut path, 0, |p| {
            (p == job.engine).then_some((0, ()))
        });
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        if found.is_none() {
            c.crew = None;
            c.path.clear();
        }
    }

    fn stand_at_engine(&mut self, cid: CitizenId, job: Crew, e: Engine) {
        let engine = self.engines.get_mut(&job.engine).expect("checked");
        if !engine.loaded {
            engine.loaded = true;
            self.citizens.get_mut(cid).expect("live").crew = Some(Crew { idle: 0, ..job });
            return;
        }
        let foes = self.foes_near(job.engine);
        let idle = if foes && !e.hold_fire {
            0
        } else {
            job.idle + 1
        };
        let c = self.citizens.get_mut(cid).expect("live");
        if idle >= STAND_DOWN {
            c.crew = None;
            return;
        }
        c.crew = Some(Crew { idle, ..job });
    }

    /// Reloads and shoots every manned engine that has a foe in reach.
    pub(super) fn fire_engines(&mut self) {
        let spots: Vec<Pos> = self.engines.keys().copied().collect();
        for at in spots {
            let e = self.engines.get_mut(&at).expect("listed");
            e.reload = e.reload.saturating_sub(1);
            let e = *e;
            if !e.loaded || e.reload > 0 || e.hold_fire || !self.manned(at) {
                continue;
            }
            let mut rng = Rng::mixed(
                self.tick
                    ^ SHOT_SALT
                    ^ (at.x as u64).rotate_left(8)
                    ^ (at.y as u64).rotate_left(24),
            );
            let hit = match e.kind {
                EngineKind::Ballista => self.ballista_target(at, e.facing).map(|id| (id, None)),
                EngineKind::Catapult => self.catapult_target(at).map(|id| (id, Some(()))),
            };
            let Some((target, lobbed)) = hit else {
                continue;
            };
            let shooter = self.engine_crew(at);
            let engine = self.engines.get_mut(&at).expect("listed");
            engine.loaded = false;
            engine.reload = RELOAD_TICKS;
            if let Some(cid) = shooter {
                self.citizens
                    .get_mut(cid)
                    .expect("live")
                    .skills
                    .practice_fighting();
                self.drop_crew(cid);
            }
            match lobbed {
                None => self.strike_raider(e.kind, target, BOLT_POINTS, &mut rng),
                Some(()) => self.throw_stone(at, target, &mut rng),
            }
        }
    }

    /// The nearest raider on the line the ballista faces, with no wall
    /// between.
    fn ballista_target(&self, at: Pos, facing: u8) -> Option<RaiderId> {
        let (dx, dy) = DIRS[usize::from(facing % 4)];
        self.raiders
            .iter()
            .filter(|(_, r)| {
                let (rx, ry) = (r.pos.x - at.x, r.pos.y - at.y);
                !self.raider_hidden(r.band)
                    && r.pos.z == at.z
                    && rx * dx + ry * dy > 0
                    && rx * dy - ry * dx == 0
                    && self.clear_line(at, r.pos, BALLISTA_RANGE)
            })
            .min_by_key(|(id, r)| (reach(r.pos, at), *id))
            .map(|(id, _)| id)
    }

    /// The nearest raider between the catapult's least and greatest
    /// reach on its level. Walls do not matter.
    fn catapult_target(&self, at: Pos) -> Option<RaiderId> {
        self.raiders
            .iter()
            .filter(|(_, r)| {
                !self.raider_hidden(r.band)
                    && r.pos.z == at.z
                    && (CATAPULT_MIN..=CATAPULT_MAX).contains(&reach(r.pos, at))
            })
            .min_by_key(|(id, r)| (reach(r.pos, at), *id))
            .map(|(id, _)| id)
    }

    fn strike_raider(&mut self, kind: EngineKind, id: RaiderId, points: u8, rng: &mut Rng) {
        let (part, wound) = random_hit(rng);
        let name = self.fighter_name(super::blows::Who::Raider(id));
        self.log_combat(format!("A {} hits {name}", kind.name().to_lowercase()));
        let wound = if kind == EngineKind::Catapult {
            Wound::Break
        } else {
            wound
        };
        self.wound_raider(id, part, wound, points);
    }

    /// A stone lands within [`SCATTER`] tiles of the mark and hurts
    /// every raider on the tile it lands on.
    fn throw_stone(&mut self, from: Pos, mark: RaiderId, rng: &mut Rng) {
        let Some(target) = self.raiders.get(mark).map(|r| r.pos) else {
            return;
        };
        let land = Pos::new(
            target.x + rng.range_i32(-SCATTER, SCATTER + 1),
            target.y + rng.range_i32(-SCATTER, SCATTER + 1),
            target.z,
        );
        let hit: Vec<RaiderId> = self
            .raiders
            .iter()
            .filter(|(_, r)| r.pos == land)
            .map(|(id, _)| id)
            .collect();
        if hit.is_empty() {
            self.log_combat(format!(
                "A catapult stone from ({}, {}) lands wide",
                from.x, from.y
            ));
        }
        for id in hit {
            self.strike_raider(EngineKind::Catapult, id, STONE_POINTS, rng);
        }
    }

    /// Engines sit on floor, hold the facing they can have and crews
    /// point at engines that exist.
    pub(super) fn engines_consistent(&self) -> Result<(), Pos> {
        for (&at, e) in &self.engines {
            if EngineKind::of(self.furniture.get(&at).copied().unwrap_or(Furniture::Bed))
                != Some(e.kind)
                || e.facing > 3
            {
                return Err(at);
            }
        }
        for (_, c) in self.citizens.iter() {
            if let Some(k) = c.crew
                && !self.engines.contains_key(&k.engine)
                && self.furniture.get(&k.engine) != Some(&Furniture::ScrewPump)
                && !self.pushes_cart(k.engine)
                && !matches!(self.mechs.get(&k.engine), Some(Mech::Trap(_)))
            {
                return Err(k.engine);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fight::tests::{M, Z, scene};
    use crate::world::haul::Pile;

    fn at(dx: i32, dy: i32) -> Pos {
        Pos::new(M + dx, M + dy, Z)
    }

    /// One or two hunters near the middle, one raider two tiles east of the
    /// engine tile `at(-2, 0)`, and a ballista or catapult on that tile.
    fn yard(folk: usize, piece: Furniture) -> (World, Vec<CitizenId>) {
        let mut w = scene(folk, 1);
        let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
        for &id in &ids {
            w.citizens.get_mut(id).unwrap().labors = Labors::ALL;
        }
        w.furniture.insert(at(-2, 0), piece);
        w.add_engine(at(-2, 0), piece);
        (w, ids)
    }

    fn move_raider(w: &mut World, to: Pos) {
        let id = w.raiders.iter().next().unwrap().0;
        w.raiders.get_mut(id).unwrap().pos = to;
    }

    fn bolt(w: &mut World, p: Pos) -> super::super::ItemId {
        w.make_item(p, ItemKind::BallistaBolt, material::STONE, 0, None)
    }

    fn stones(w: &mut World, p: Pos, material: u16, amount: u16, reserved: u16) {
        w.piles.insert(
            p,
            Pile {
                material,
                amount,
                reserved,
                incoming: 0,
                age: 0,
            },
        );
    }

    fn crew_at(w: &mut World, cid: CitizenId, engine: Pos, from: Pos, carrying: bool) {
        w.citizens.get_mut(cid).unwrap().crew = Some(Crew {
            engine,
            from,
            carrying,
            item: None,
            idle: 0,
        });
    }

    fn engine_mut(w: &mut World) -> &mut Engine {
        w.engines.get_mut(&at(-2, 0)).unwrap()
    }

    #[test]
    fn manned_means_standing_at_the_engine_with_no_walk_left() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (cid, engine) = (ids[0], at(-2, 0));
        assert!(!w.manned(engine), "no crew");
        crew_at(&mut w, cid, engine, engine, true);
        assert!(!w.manned(engine), "crew far away, nothing left to walk");
        w.citizens.get_mut(cid).unwrap().pos = engine;
        w.citizens.get_mut(cid).unwrap().path = vec![at(0, 5)];
        assert!(!w.manned(engine), "at the tile but still walking");
        w.citizens.get_mut(cid).unwrap().path.clear();
        assert!(w.manned(engine));
    }

    #[test]
    fn ballista_ammo_is_a_free_bolt_in_a_stockpile() {
        let (mut w, _) = yard(1, Furniture::Ballista);
        let spot = at(-4, 2);
        assert!(w.ammo_spots(EngineKind::Ballista).is_empty());
        bolt(&mut w, at(3, 3));
        assert!(
            w.ammo_spots(EngineKind::Ballista).is_empty(),
            "not stockpiled"
        );
        w.stockpile.insert(spot);
        let other = w.make_item(spot, ItemKind::Chair, material::STONE, 0, None);
        assert!(w.ammo_spots(EngineKind::Ballista).is_empty(), "not a bolt");
        let b = bolt(&mut w, spot);
        assert_eq!(w.ammo_spots(EngineKind::Ballista), BTreeSet::from([spot]));
        assert!(w.free_bolt(b));
        assert!(!w.free_bolt(other));
        let cid = w.citizens.iter().next().unwrap().0;
        w.items.get_mut(b).unwrap().carrier = Some(cid);
        assert!(!w.free_bolt(b), "carried");
        assert!(w.ammo_spots(EngineKind::Ballista).is_empty());
    }

    #[test]
    fn catapult_ammo_is_unreserved_stone_in_a_stockpile() {
        let (mut w, _) = yard(1, Furniture::Catapult);
        let (good, tight, off, food) = (at(-4, 2), at(-5, 2), at(-6, 2), at(-7, 2));
        w.stockpile.extend([good, tight, food]);
        stones(&mut w, good, material::STONE, 3, 1);
        stones(&mut w, tight, material::STONE, 2, 2);
        stones(&mut w, off, material::STONE, 3, 0);
        stones(&mut w, food, material::FOOD, 3, 0);
        assert_eq!(w.ammo_spots(EngineKind::Catapult), BTreeSet::from([good]));
        assert!(w.ammo_spots(EngineKind::Ballista).is_empty());
    }

    #[test]
    fn status_tells_why_an_engine_is_not_shooting() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (cid, engine, spot) = (ids[0], at(-2, 0), at(-4, 2));
        assert_eq!(w.engine_status(at(9, 9)), "");
        assert_eq!(w.engine_status(engine), "No ammo");
        crew_at(&mut w, cid, engine, spot, false);
        assert_eq!(
            w.engine_status(engine),
            "Fetching ammo",
            "crewed, no ammo left"
        );
        w.citizens.get_mut(cid).unwrap().crew = None;
        w.stockpile.insert(spot);
        bolt(&mut w, spot);
        assert_eq!(w.engine_status(engine), "No operator");
        crew_at(&mut w, cid, engine, spot, false);
        assert_eq!(w.engine_status(engine), "Fetching ammo");
        w.citizens.get_mut(cid).unwrap().crew = None;
        engine_mut(&mut w).loaded = true;
        assert_eq!(
            w.engine_status(engine),
            "No operator",
            "loaded, nobody there"
        );
        crew_at(&mut w, cid, engine, engine, true);
        assert_eq!(w.engine_status(engine), "No operator", "crew still walking");
        w.citizens.get_mut(cid).unwrap().pos = engine;
        assert_eq!(w.engine_status(engine), "Ready");
        engine_mut(&mut w).reload = 1;
        assert_eq!(w.engine_status(engine), "Reloading");
        engine_mut(&mut w).hold_fire = true;
        assert_eq!(w.engine_status(engine), "Holding fire");
    }

    #[test]
    fn foes_are_near_within_fifty_tiles_on_the_same_level_and_in_view() {
        let (mut w, _) = yard(1, Furniture::Ballista);
        let engine = at(-2, 0);
        assert!(w.foes_near(engine));
        move_raider(&mut w, Pos::new(engine.x + ALARM_RANGE, engine.y, Z));
        assert!(w.foes_near(engine), "at the limit");
        move_raider(&mut w, Pos::new(engine.x, engine.y - ALARM_RANGE - 1, Z));
        assert!(!w.foes_near(engine), "just beyond");
        move_raider(&mut w, Pos::new(engine.x + 3, engine.y, Z + 1));
        assert!(!w.foes_near(engine), "another level");
        move_raider(&mut w, at(0, 0));
        w.bands[0].sneak = Some(crate::world::threats::Sneak {
            threat: crate::Threat::Thief,
            hidden: true,
            opening: 0,
        });
        assert!(!w.foes_near(engine), "hidden");
    }

    fn stock_bolt(w: &mut World) -> (Pos, super::super::ItemId) {
        let spot = at(-4, 2);
        w.stockpile.insert(spot);
        (spot, bolt(w, spot))
    }

    #[test]
    fn a_hunter_is_sent_to_fetch_a_bolt_for_an_engine_with_foes_about() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (spot, b) = stock_bolt(&mut w);
        w.assign_crews();
        let job = w.citizens.get(ids[0]).unwrap().crew.expect("sent");
        assert_eq!((job.engine, job.from), (at(-2, 0), spot));
        assert!(!job.carrying);
        assert_eq!(job.item, Some(b));
        assert_eq!(job.idle, 0);
        assert_eq!(w.items.get(b).unwrap().carrier, Some(ids[0]));
        assert_eq!(w.engine_crew(at(-2, 0)), Some(ids[0]));
    }

    #[test]
    fn a_crewed_engine_gets_no_second_crew() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        stock_bolt(&mut w);
        w.assign_crews();
        w.assign_crews();
        let crewed = ids
            .iter()
            .filter(|&&id| w.citizens.get(id).unwrap().crew.is_some())
            .count();
        assert_eq!(crewed, 1);
    }

    #[test]
    fn no_crew_is_sent_when_fire_is_held_or_no_foes_are_near() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        stock_bolt(&mut w);
        engine_mut(&mut w).hold_fire = true;
        w.assign_crews();
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_none(), "held");
        engine_mut(&mut w).hold_fire = false;
        move_raider(&mut w, at(0, 200));
        w.assign_crews();
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_none(), "no foes");
    }

    #[test]
    fn no_crew_is_sent_for_an_empty_engine_with_no_ammo_but_a_loaded_one_is_manned() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        w.assign_crews();
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_none(), "no ammo");
        engine_mut(&mut w).loaded = true;
        w.assign_crews();
        let job = w.citizens.get(ids[0]).unwrap().crew.expect("sent");
        assert!(job.carrying, "nothing to fetch");
        assert_eq!(job.from, at(-2, 0));
        assert_eq!(job.item, None);
    }

    #[test]
    fn a_catapult_crew_reserves_one_stone() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
        let spot = at(-4, 2);
        w.stockpile.insert(spot);
        stones(&mut w, spot, material::STONE, 3, 0);
        w.assign_crews();
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_some());
        assert_eq!(w.piles[&spot].reserved, 1);
        assert_eq!(w.piles[&spot].amount, 3);
    }

    #[test]
    fn a_loaded_engine_reserves_nothing() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
        let spot = at(-4, 2);
        w.stockpile.insert(spot);
        stones(&mut w, spot, material::STONE, 3, 0);
        engine_mut(&mut w).loaded = true;
        w.assign_crews();
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_some());
        assert_eq!(w.piles[&spot].reserved, 0);
    }

    #[test]
    fn a_busy_or_unfit_citizen_is_not_sent() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        stock_bolt(&mut w);
        let c = w.citizens.get_mut(ids[0]).unwrap();
        c.clean = Some(super::super::gore::Clean {
            at: at(0, 0),
            progress: 0,
        });
        w.assign_crews();
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_none(), "busy");
        let c = w.citizens.get_mut(ids[0]).unwrap();
        c.clean = None;
        c.labors = Labors::HAULING;
        w.assign_crews();
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_none(), "no hunting");
        let c = w.citizens.get_mut(ids[0]).unwrap();
        c.labors = Labors::ALL;
        c.crew = Some(Crew {
            engine: at(9, 9),
            from: at(9, 9),
            carrying: false,
            item: None,
            idle: 0,
        });
        w.assign_crews();
        assert_eq!(w.engine_crew(at(-2, 0)), None, "already on a crew");
    }

    #[test]
    fn the_nearest_hunter_goes_and_the_first_wins_a_tie() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        stock_bolt(&mut w);
        w.citizens.get_mut(ids[0]).unwrap().pos = at(-9, 0);
        w.citizens.get_mut(ids[1]).unwrap().pos = at(-3, 0);
        w.assign_crews();
        assert_eq!(w.engine_crew(at(-2, 0)), Some(ids[1]), "nearer");

        let (mut w, ids) = yard(2, Furniture::Ballista);
        stock_bolt(&mut w);
        w.citizens.get_mut(ids[0]).unwrap().pos = at(-3, 1);
        w.citizens.get_mut(ids[1]).unwrap().pos = at(-3, -1);
        w.assign_crews();
        assert_eq!(
            w.engine_crew(at(-2, 0)),
            Some(ids[0]),
            "tie goes to the first"
        );

        let (mut w, ids) = yard(2, Furniture::Ballista);
        stock_bolt(&mut w);
        w.citizens.get_mut(ids[0]).unwrap().pos = at(-3, 0);
        w.citizens.get_mut(ids[1]).unwrap().pos = at(-9, 0);
        w.assign_crews();
        assert_eq!(w.engine_crew(at(-2, 0)), Some(ids[0]), "first is nearer");
    }

    #[test]
    fn take_ammo_spends_the_bolt_and_sets_the_crew_off_carrying() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (spot, b) = stock_bolt(&mut w);
        w.assign_crews();
        let cid = ids[0];
        w.citizens.get_mut(cid).unwrap().pos = spot;
        let job = w.citizens.get(cid).unwrap().crew.unwrap();
        w.take_ammo(cid, EngineKind::Ballista, job);
        let now = w.citizens.get(cid).unwrap().crew.unwrap();
        assert!(now.carrying);
        assert_eq!(now.item, None);
        assert_eq!((now.engine, now.from), (job.engine, job.from));
        assert!(w.items.get(b).is_none(), "the bolt is spent");
        assert!(
            !w.citizens.get(cid).unwrap().path.is_empty(),
            "walking to it"
        );
    }

    #[test]
    fn take_ammo_takes_a_reserved_stone_or_gives_up() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
        let spot = at(-4, 2);
        w.stockpile.insert(spot);
        stones(&mut w, spot, material::STONE, 3, 0);
        w.assign_crews();
        let cid = ids[0];
        let job = w.citizens.get(cid).unwrap().crew.unwrap();
        w.take_ammo(cid, EngineKind::Catapult, job);
        assert_eq!((w.piles[&spot].amount, w.piles[&spot].reserved), (2, 0));
        assert!(w.citizens.get(cid).unwrap().crew.unwrap().carrying);

        let (mut w, ids) = yard(1, Furniture::Catapult);
        let cid = ids[0];
        w.stockpile.insert(spot);
        stones(&mut w, spot, material::STONE, 3, 0);
        let job = Crew {
            engine: at(-2, 0),
            from: spot,
            carrying: false,
            item: None,
            idle: 0,
        };
        w.citizens.get_mut(cid).unwrap().crew = Some(job);
        w.take_ammo(cid, EngineKind::Catapult, job);
        assert!(
            w.citizens.get(cid).unwrap().crew.is_none(),
            "nothing reserved"
        );
        assert_eq!(w.piles[&spot].amount, 3);
    }

    fn standing(w: &mut World, cid: CitizenId, idle: u16) -> Crew {
        let engine = at(-2, 0);
        let job = Crew {
            engine,
            from: engine,
            carrying: true,
            item: None,
            idle,
        };
        let c = w.citizens.get_mut(cid).unwrap();
        c.pos = engine;
        c.crew = Some(job);
        job
    }

    #[test]
    fn standing_at_an_empty_engine_loads_it_and_resets_the_wait() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let job = standing(&mut w, ids[0], 5);
        let e = *engine_mut(&mut w);
        w.stand_at_engine(ids[0], job, e);
        assert!(w.engines[&at(-2, 0)].loaded);
        assert_eq!(w.citizens.get(ids[0]).unwrap().crew.unwrap().idle, 0);
    }

    #[test]
    fn a_loaded_engine_waits_with_foes_about_and_stands_down_without() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        engine_mut(&mut w).loaded = true;
        let job = standing(&mut w, ids[0], 5);
        let e = *engine_mut(&mut w);
        w.stand_at_engine(ids[0], job, e);
        assert_eq!(
            w.citizens.get(ids[0]).unwrap().crew.unwrap().idle,
            0,
            "foes"
        );

        let held = Engine {
            hold_fire: true,
            ..e
        };
        w.stand_at_engine(ids[0], job, held);
        assert_eq!(
            w.citizens.get(ids[0]).unwrap().crew.unwrap().idle,
            6,
            "held"
        );

        move_raider(&mut w, at(0, 200));
        w.stand_at_engine(ids[0], job, e);
        assert_eq!(
            w.citizens.get(ids[0]).unwrap().crew.unwrap().idle,
            6,
            "no foes"
        );

        let last = standing(&mut w, ids[0], STAND_DOWN - 2);
        w.stand_at_engine(ids[0], last, e);
        assert_eq!(
            w.citizens.get(ids[0]).unwrap().crew.unwrap().idle,
            STAND_DOWN - 1
        );
        let last = standing(&mut w, ids[0], STAND_DOWN - 1);
        w.stand_at_engine(ids[0], last, e);
        assert!(w.citizens.get(ids[0]).unwrap().crew.is_none(), "stood down");
    }

    #[test]
    fn a_ballista_targets_the_nearest_raider_on_its_line_only() {
        let (mut w, _) = yard(1, Furniture::Ballista);
        let engine = at(-2, 0);
        move_raider(&mut w, at(5, 0));
        assert!(w.ballista_target(engine, 0).is_some(), "east, in line");
        assert!(w.ballista_target(engine, 1).is_none(), "west faces away");
        assert!(w.ballista_target(engine, 2).is_none(), "south");
        move_raider(&mut w, at(5, 1));
        assert!(w.ballista_target(engine, 0).is_none(), "off the line");
        move_raider(&mut w, Pos::new(engine.x, engine.y + 6, Z));
        assert!(w.ballista_target(engine, 2).is_some(), "south, in line");
        assert!(w.ballista_target(engine, 3).is_none(), "north faces away");
        move_raider(&mut w, Pos::new(engine.x + 6, engine.y, Z + 1));
        assert!(w.ballista_target(engine, 0).is_none(), "other level");
        move_raider(&mut w, Pos::new(engine.x + BALLISTA_RANGE + 1, engine.y, Z));
        assert!(w.ballista_target(engine, 0).is_none(), "out of range");
    }

    #[test]
    fn a_catapult_targets_raiders_between_its_least_and_greatest_reach() {
        let (mut w, _) = yard(1, Furniture::Catapult);
        let engine = at(-2, 0);
        for (dist, hit) in [
            (CATAPULT_MIN - 1, false),
            (CATAPULT_MIN, true),
            (CATAPULT_MAX, true),
            (CATAPULT_MAX + 1, false),
        ] {
            move_raider(&mut w, Pos::new(engine.x + dist, engine.y, Z));
            assert_eq!(w.catapult_target(engine).is_some(), hit, "{dist}");
        }
        move_raider(&mut w, Pos::new(engine.x + 12, engine.y, Z + 1));
        assert!(w.catapult_target(engine).is_none(), "other level");
    }

    #[test]
    fn a_manned_loaded_ballista_shoots_and_reloads() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let engine = at(-2, 0);
        move_raider(&mut w, at(5, 0));
        engine_mut(&mut w).loaded = true;
        standing(&mut w, ids[0], 0);
        w.fire_engines();
        let e = w.engines[&engine];
        assert!(!e.loaded);
        assert_eq!(e.reload, RELOAD_TICKS);
        assert!(
            w.citizens.get(ids[0]).unwrap().crew.is_none(),
            "crew released"
        );
        w.fire_engines();
        assert_eq!(w.engines[&engine].reload, RELOAD_TICKS - 1);
    }

    #[test]
    fn an_engine_does_not_shoot_unmanned_unloaded_held_or_reloading() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let engine = at(-2, 0);
        move_raider(&mut w, at(5, 0));
        engine_mut(&mut w).loaded = true;
        w.fire_engines();
        assert!(w.engines[&engine].loaded, "nobody there");
        standing(&mut w, ids[0], 0);
        engine_mut(&mut w).hold_fire = true;
        w.fire_engines();
        assert!(w.engines[&engine].loaded, "held");
        let e = engine_mut(&mut w);
        e.hold_fire = false;
        e.loaded = false;
        w.fire_engines();
        assert_eq!(w.engines[&engine].reload, 0);
        engine_mut(&mut w).loaded = true;
        engine_mut(&mut w).reload = 3;
        w.fire_engines();
        assert!(w.engines[&engine].loaded, "reloading");
        assert_eq!(w.engines[&engine].reload, 2);
    }

    #[test]
    fn engines_and_crews_are_consistent_only_when_they_match_the_map() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        assert_eq!(w.engines_consistent(), Ok(()));
        engine_mut(&mut w).facing = 4;
        assert_eq!(w.engines_consistent(), Err(at(-2, 0)));
        engine_mut(&mut w).facing = 3;
        assert_eq!(w.engines_consistent(), Ok(()));
        engine_mut(&mut w).kind = EngineKind::Catapult;
        assert_eq!(w.engines_consistent(), Err(at(-2, 0)));
        engine_mut(&mut w).kind = EngineKind::Ballista;
        crew_at(&mut w, ids[0], at(8, 8), at(8, 8), false);
        assert_eq!(w.engines_consistent(), Err(at(8, 8)));
        crew_at(&mut w, ids[0], at(-2, 0), at(-2, 0), false);
        assert_eq!(w.engines_consistent(), Ok(()));
    }

    #[test]
    fn config_turns_only_a_ballista_and_sets_hold_fire() {
        let (mut w, _) = yard(1, Furniture::Ballista);
        let engine = at(-2, 0);
        w.config_engine(engine, true, true);
        assert_eq!(
            (w.engines[&engine].facing, w.engines[&engine].hold_fire),
            (1, true)
        );
        w.config_engine(engine, false, false);
        assert_eq!(
            (w.engines[&engine].facing, w.engines[&engine].hold_fire),
            (1, false)
        );
        for _ in 0..3 {
            w.config_engine(engine, true, false);
        }
        assert_eq!(w.engines[&engine].facing, 0, "wraps");
        let (mut w, _) = yard(1, Furniture::Catapult);
        w.config_engine(engine, true, false);
        assert_eq!(w.engines[&engine].facing, 0);
    }
}
