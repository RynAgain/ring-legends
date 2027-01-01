//! Siege engines. A ballista shoots a straight line along the way it
//! faces; a catapult lobs stone over walls at anything 10 to 40 tiles
//! off and lands up to 2 tiles wide of it. Both are built from stock
//! like other furniture and only fire when citizens who hunt man them.
//! A catapult has one operator, who fetches a unit of stone from a
//! stockpile and shoots it. A ballista is a 3 by 3 machine with two crew
//! who stand on its rear row, behind the side it fires on: the shooter in
//! the middle, and a loader at its side who fetches wood from a
//! stockpile, makes bolts at the machine (up to [`BALLISTA_AMMO`] are
//! kept on it) and keeps the shooter supplied. With one of the two
//! missing, a ballista does not fire. Engines fire by themselves at
//! raiders unless told to hold fire.

use std::collections::BTreeSet;

use super::body::random_part;
use super::mechanism::Mech;
use super::{CitizenId, Furniture, ItemKind, RaiderId, World};
use crate::{Labors, LifeStage, Pos, Rng, Wound, material};

/// Ticks an engine takes to be ready again after a shot.
pub const RELOAD_TICKS: u16 = 200;
/// Bolts a ballista keeps ready at most.
pub const BALLISTA_AMMO: u8 = 5;
/// Wood a bolt is made from, and ticks the loader takes to make one.
const BOLT_WOOD: u16 = 2;

/// What a crew member still on the way to a pile has set aside there: the
/// wood of one bolt for a ballista's loader, a stone for a catapult's
/// operator.
pub(super) fn reserve_of(role: CrewRole) -> u16 {
    if role == CrewRole::Fetching {
        BOLT_WOOD
    } else {
        1
    }
}
const BOLT_TICKS: u16 = 60;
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
    /// A catapult's stone in place.
    pub loaded: bool,
    /// Bolts made and waiting, for a ballista.
    pub ammo: u8,
    /// Ticks until the next shot may be made.
    pub reload: u16,
}

/// What a citizen on an engine's crew is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CrewRole {
    /// A catapult's operator, who fetches its stone, and a ballista's
    /// shooter, who fetches nothing.
    Operator,
    /// A ballista's loader on the way to the wood.
    Fetching,
    /// A ballista's loader at its post, making a bolt from the wood.
    Making,
    /// A ballista's loader at its post, with no wood to work.
    Waiting,
    /// Walking to take over an assigned post; its `idle` says which.
    Relief,
    /// An assigned operator at a catapult with no stone to throw.
    Standing,
}

/// A citizen's errand to man an engine: fetch ammunition from `from`,
/// bring it to the engine, then wait there to shoot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Crew {
    pub role: CrewRole,
    pub engine: Pos,
    pub from: Pos,
    pub carrying: bool,
    /// An item set aside for the crew, for other users of the crew.
    /// An engine's ammunition is reserved at `from` instead.
    pub item: Option<super::ItemId>,
    /// Ticks spent at the engine with nothing to shoot, or a loader's
    /// ticks into making a bolt.
    pub idle: u16,
}

const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn reach(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// The tile a crew member of the engine at `at` stands on. A ballista's
/// shooter stands in the middle of its rear row, behind the side it fires
/// on, and its loader at the end of that row to the right of the line.
/// Every other engine is worked from its own tile.
pub(super) fn crew_post(at: Pos, e: &Engine, loader: bool) -> Pos {
    if e.kind != EngineKind::Ballista {
        return at;
    }
    let (dx, dy) = DIRS[usize::from(e.facing % 4)];
    if loader {
        at.offset(-dx - dy, -dy + dx, 0)
    } else {
        at.offset(-dx, -dy, 0)
    }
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
                    ammo: 0,
                    reload: 0,
                },
            );
            for q in piece.footprint(at).into_iter().filter(|&q| q != at) {
                self.furniture.insert(q, Furniture::Annex);
            }
        }
    }

    /// The middle tile of the engine that has a tile at `p`, if one does.
    pub fn engine_at(&self, p: Pos) -> Option<Pos> {
        if self.engines.contains_key(&p) {
            return Some(p);
        }
        if self.furniture.get(&p) != Some(&Furniture::Annex) {
            return None;
        }
        self.tiles_near(p).into_iter().find(|a| {
            self.engines.get(a).is_some_and(|e| {
                e.kind == EngineKind::Ballista && Furniture::Ballista.footprint(*a).contains(&p)
            })
        })
    }

    /// The middle tile of the bench or engine that has a tile at `p`, or `p`.
    pub(super) fn anchor_at(&self, p: Pos) -> Pos {
        self.workshop_at(p)
            .or_else(|| self.engine_at(p))
            .unwrap_or(p)
    }

    pub(super) fn drop_engine(&mut self, at: Pos) {
        if let Some(e) = self.engines.remove(&at)
            && e.kind == EngineKind::Ballista
        {
            for q in Furniture::Ballista.footprint(at) {
                if self.furniture.get(&q) == Some(&Furniture::Annex) {
                    self.furniture.remove(&q);
                }
            }
            self.rooms_version += 1;
        }
        self.posted.remove(&at);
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

    /// The shooter or operator of the engine, or with `loader` its ballista
    /// loader.
    pub fn engine_hand(&self, at: Pos, loader: bool) -> Option<CitizenId> {
        self.citizens
            .iter()
            .find(|(_, c)| {
                c.crew.is_some_and(|k| {
                    k.engine == at
                        && k.role != CrewRole::Relief
                        && !matches!(k.role, CrewRole::Operator | CrewRole::Standing) == loader
                })
            })
            .map(|(id, _)| id)
    }

    /// The tile the engine's shooter or operator, or with `loader` its
    /// ballista loader, stands on.
    pub fn engine_post(&self, at: Pos, loader: bool) -> Option<Pos> {
        self.engines.get(&at).map(|e| crew_post(at, e, loader))
    }

    fn stand_of(&self, job: Crew) -> Pos {
        self.engines.get(&job.engine).map_or(job.engine, |e| {
            let loader = match job.role {
                CrewRole::Operator | CrewRole::Standing => false,
                CrewRole::Relief => job.idle == 1,
                CrewRole::Fetching | CrewRole::Making | CrewRole::Waiting => true,
            };
            crew_post(job.engine, e, loader)
        })
    }

    fn manned(&self, at: Pos) -> bool {
        let post = self.engine_post(at, false).unwrap_or(at);
        self.engine_hand(at, false).is_some_and(|cid| {
            self.citizens
                .get(cid)
                .is_some_and(|c| c.pos == post && c.path.is_empty())
        })
    }

    /// Tiles with ammunition free to take for the engine: a unit of stone
    /// for a catapult, wood for a bolt for a ballista.
    pub(super) fn ammo_spots(&self, kind: EngineKind) -> BTreeSet<Pos> {
        let (material, units) = match kind {
            EngineKind::Ballista => (material::WOOD, BOLT_WOOD),
            EngineKind::Catapult => (material::STONE, 1),
        };
        self.piles
            .iter()
            .filter(|(p, pile)| {
                self.stockpile.contains(p)
                    && material::matches(material, pile.material)
                    && pile.amount >= pile.reserved + units
            })
            .map(|(&p, _)| p)
            .collect()
    }

    /// A machine placed without the building of it.
    pub fn put_engine_for_tests(&mut self, at: Pos, piece: Furniture) {
        for q in piece.footprint(at) {
            let floor = crate::Tile::new(material::STONE, crate::Shape::Floor);
            self.map.set(q, floor.with_revealed(true));
            let here = if q == at { piece } else { Furniture::Annex };
            self.furniture.insert(q, here);
            self.trees.remove(&q);
            self.plants.remove(&q);
        }
        self.add_engine(at, piece);
        self.reach = crate::reach::Reach::new(&self.map);
    }

    /// Why the engine at `at` is not shooting, or that it is ready.
    pub fn engine_status(&self, at: Pos) -> &'static str {
        let Some(e) = self.engines.get(&at) else {
            return "";
        };
        if e.hold_fire {
            return "Holding fire";
        }
        if e.kind == EngineKind::Ballista {
            return self.ballista_status(at, e);
        }
        let crewed = self.engine_crew(at).is_some();
        if !e.loaded && !crewed && self.ammo_spots(e.kind).is_empty() {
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

    fn ballista_status(&self, at: Pos, e: &Engine) -> &'static str {
        let loader = self.engine_hand(at, true).is_some();
        if e.ammo == 0 && !loader && self.ammo_spots(e.kind).is_empty() {
            "No wood"
        } else if self.engine_hand(at, false).is_none() {
            "No shooter"
        } else if !loader {
            "No loader"
        } else if !self.manned(at) {
            "Shooter on the way"
        } else if e.ammo == 0 {
            "Making bolts"
        } else if e.reload > 0 {
            "Reloading"
        } else {
            "Ready"
        }
    }

    pub(super) fn foes_near(&self, at: Pos) -> bool {
        self.raiders.iter().any(|(_, r)| {
            !self.raider_hidden(r.band) && r.pos.z == at.z && reach(r.pos, at) <= ALARM_RANGE
        })
    }

    /// Sends idle hunters to each engine that has foes about and lacks
    /// crew: one to fetch ammunition for a catapult, and for a ballista a
    /// loader for wood and a shooter for its post.
    pub(super) fn assign_crews(&mut self) {
        self.man_engines();
        if self.engines.is_empty() || self.raiders.is_empty() {
            return;
        }
        let engines: Vec<(Pos, Engine)> = self.engines.iter().map(|(&p, &e)| (p, e)).collect();
        for (at, e) in engines {
            if e.hold_fire || !self.foes_near(at) {
                continue;
            }
            if e.kind == EngineKind::Ballista {
                self.crew_ballista(at, e);
                continue;
            }
            if self.post_kept(at, 0) || self.engine_crew(at).is_some() {
                continue;
            }
            let spots = self.ammo_spots(e.kind);
            if !e.loaded && spots.is_empty() {
                continue;
            }
            self.send_crew(at, e, &spots);
        }
    }

    /// The loader goes for wood while the machine has room for bolts, and
    /// the shooter goes to its post once there is a bolt or a loader.
    fn crew_ballista(&mut self, at: Pos, e: Engine) {
        let mut loading = self.engine_hand(at, true).is_some();
        let spots = self.ammo_spots(e.kind);
        if !loading
            && !self.post_kept(at, 1)
            && e.ammo < BALLISTA_AMMO
            && !spots.is_empty()
            && let Some((_, from)) = self.send_hand(at, &spots, CrewRole::Fetching, false)
        {
            self.claim_ammo(e.kind, from);
            loading = true;
        }
        if !self.post_kept(at, 0)
            && self.engine_hand(at, false).is_none()
            && (e.ammo > 0 || loading)
        {
            let post = BTreeSet::from([crew_post(at, &e, false)]);
            self.send_hand(at, &post, CrewRole::Operator, true);
        }
    }

    fn send_crew(&mut self, at: Pos, e: Engine, spots: &BTreeSet<Pos>) {
        let goal = if e.loaded {
            BTreeSet::from([at])
        } else {
            spots.clone()
        };
        if let Some((_, from)) = self.send_hand(at, &goal, CrewRole::Operator, e.loaded)
            && !e.loaded
        {
            self.claim_ammo(e.kind, from);
        }
    }

    /// Sends the nearest idle hunter to the nearest tile of `goal` on a
    /// crew of the engine at `at`.
    fn send_hand(
        &mut self,
        at: Pos,
        goal: &BTreeSet<Pos>,
        role: CrewRole,
        carrying: bool,
    ) -> Option<(CitizenId, Pos)> {
        let mut best: Option<(i32, CitizenId)> = None;
        for (cid, c) in self.citizens.iter() {
            let eligible = c.idle()
                && c.crew.is_none()
                && self.held_to(cid).is_none()
                && c.labors.contains(Labors::HUNTING)
                && c.body.hands_free()
                && self.stage_of(cid) >= LifeStage::Adult
                && self.allowed_labors(cid).contains(Labors::HUNTING);
            let near = reach(c.pos, at);
            if eligible && best.is_none_or(|(d, _)| near < d) {
                best = Some((near, cid));
            }
        }
        let (_, cid) = best?;
        let from = self.route(cid, goal)?;
        self.citizens.get_mut(cid).expect("live").crew = Some(Crew {
            role,
            engine: at,
            from,
            carrying,
            item: None,
            idle: 0,
        });
        Some((cid, from))
    }

    /// Sets `cid` walking to the nearest tile of `goal`, and says which.
    fn route(&mut self, cid: CitizenId, goal: &BTreeSet<Pos>) -> Option<Pos> {
        let start = self.citizens.get(cid).expect("live").pos;
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, start, &mut path, 0, |p| {
            goal.contains(&p).then_some((0, ()))
        });
        self.citizens.get_mut(cid).expect("live").path = path;
        found.map(|(from, _)| from)
    }

    /// Sets the ammunition at `from` aside for `cid`.
    pub(super) fn claim_ammo(&mut self, kind: EngineKind, from: Pos) {
        let units = match kind {
            EngineKind::Ballista => BOLT_WOOD,
            EngineKind::Catapult => 1,
        };
        if let Some(p) = self.piles.get_mut(&from) {
            p.reserved += units;
        }
    }

    /// Gives back what the crew had set aside.
    pub(super) fn drop_crew(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let Some(job) = c.crew.take() else {
            return;
        };
        c.path.clear();
        let here = c.pos;
        match job.role {
            CrewRole::Making => self.drop_goods(here, material::WOOD, BOLT_WOOD),
            CrewRole::Waiting | CrewRole::Relief | CrewRole::Standing => {}
            CrewRole::Fetching => {
                if let Some(p) = self.piles.get_mut(&job.from) {
                    p.reserved = p.reserved.saturating_sub(BOLT_WOOD);
                }
            }
            CrewRole::Operator if job.carrying => {
                if let Some(i) = job.item {
                    self.place_item(i, here);
                }
            }
            CrewRole::Operator => {
                if let Some(i) = job.item {
                    if let Some(i) = self.items.get_mut(i) {
                        i.carrier = None;
                    }
                } else if let Some(p) = self.piles.get_mut(&job.from) {
                    p.reserved = p.reserved.saturating_sub(1);
                }
            }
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
        if e.hold_fire && !job.carrying && !self.assigned_here(cid, job.engine) {
            self.drop_crew(cid);
            return;
        }
        if job.role == CrewRole::Relief {
            self.work_relief(cid, job, e);
        } else if job.role == CrewRole::Standing {
            self.work_standing(cid, job, e);
        } else if matches!(job.role, CrewRole::Making | CrewRole::Waiting) {
            self.work_loader(cid, job, e);
        } else if !job.carrying && pos == job.from {
            self.take_ammo(cid, e.kind, job);
        } else if !job.carrying {
            self.drop_crew(cid);
        } else if pos != self.stand_of(job) {
            self.walk_to_engine(cid, job);
        } else {
            self.stand_at_engine(cid, job, e);
        }
    }

    fn take_ammo(&mut self, cid: CitizenId, kind: EngineKind, job: Crew) {
        let units = match kind {
            EngineKind::Ballista => BOLT_WOOD,
            EngineKind::Catapult => 1,
        };
        let taken = match self.piles.get_mut(&job.from) {
            Some(p) if p.amount >= units && p.reserved >= units => {
                p.amount -= units;
                p.reserved -= units;
                self.prune(job.from);
                true
            }
            _ => false,
        };
        if !taken {
            self.drop_crew(cid);
            return;
        }
        self.goods_version += 1;
        let job = Crew {
            carrying: true,
            item: None,
            role: if kind == EngineKind::Ballista {
                CrewRole::Making
            } else {
                job.role
            },
            ..job
        };
        self.citizens.get_mut(cid).expect("live").crew = Some(job);
        self.walk_to_engine(cid, job);
    }

    pub(super) fn walk_to_engine(&mut self, cid: CitizenId, job: Crew) {
        let post = BTreeSet::from([self.stand_of(job)]);
        if self.route(cid, &post).is_none() {
            if self.assigned_here(cid, job.engine) {
                self.lost_way(cid, job.engine);
                return;
            }
            let c = self.citizens.get_mut(cid).expect("live");
            c.crew = None;
            c.path.clear();
        }
    }

    fn stand_at_engine(&mut self, cid: CitizenId, job: Crew, e: Engine) {
        let engine = self.engines.get_mut(&job.engine).expect("checked");
        if e.kind == EngineKind::Catapult && !engine.loaded {
            engine.loaded = true;
            self.citizens.get_mut(cid).expect("live").crew = Some(Crew { idle: 0, ..job });
            return;
        }
        let foes = self.foes_near(job.engine);
        let idle = if (foes && !e.hold_fire) || self.assigned_here(cid, job.engine) {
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

    /// A ballista's loader: makes a bolt from the wood it brought, then
    /// stands by and goes for more wood while foes are about and the
    /// machine has room.
    fn work_loader(&mut self, cid: CitizenId, job: Crew, e: Engine) {
        let pos = self.citizens.get(cid).expect("live").pos;
        if pos != self.stand_of(job) {
            self.walk_to_engine(cid, job);
            return;
        }
        if job.role == CrewRole::Making {
            let made = job.idle + 1;
            let next = if made < BOLT_TICKS {
                Crew { idle: made, ..job }
            } else {
                let engine = self.engines.get_mut(&job.engine).expect("checked");
                engine.ammo = (engine.ammo + 1).min(BALLISTA_AMMO);
                Crew {
                    role: CrewRole::Waiting,
                    carrying: false,
                    idle: 0,
                    ..job
                }
            };
            self.citizens.get_mut(cid).expect("live").crew = Some(next);
            return;
        }
        let foes = self.foes_near(job.engine);
        let held = self.assigned_here(cid, job.engine);
        let idle = if foes || held { 0 } else { job.idle + 1 };
        if idle >= STAND_DOWN {
            self.citizens.get_mut(cid).expect("live").crew = None;
            return;
        }
        self.citizens.get_mut(cid).expect("live").crew = Some(Crew { idle, ..job });
        // With no raiders an assigned loader fills the machine, looking
        // for wood now and then.
        let looks = foes || (held && self.tick.is_multiple_of(super::ASSIGN_PERIOD * 5));
        if !looks || e.ammo >= BALLISTA_AMMO {
            return;
        }
        let spots = self.ammo_spots(e.kind);
        if spots.is_empty() {
            return;
        }
        if let Some(from) = self.route(cid, &spots) {
            self.citizens.get_mut(cid).expect("live").crew = Some(Crew {
                role: CrewRole::Fetching,
                from,
                carrying: false,
                idle: 0,
                ..job
            });
            self.claim_ammo(e.kind, from);
        }
    }

    /// Reloads and shoots every manned engine that has a foe in reach. A
    /// ballista needs its loader as well as its shooter.
    pub(super) fn fire_engines(&mut self) {
        let spots: Vec<Pos> = self.engines.keys().copied().collect();
        for at in spots {
            let e = self.engines.get_mut(&at).expect("listed");
            e.reload = e.reload.saturating_sub(1);
            let e = *e;
            let ready = match e.kind {
                EngineKind::Ballista => e.ammo > 0 && self.engine_hand(at, true).is_some(),
                EngineKind::Catapult => e.loaded,
            };
            if !ready || e.reload > 0 || e.hold_fire || !self.manned(at) {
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
            let shooter = self.engine_hand(at, false);
            let engine = self.engines.get_mut(&at).expect("listed");
            engine.reload = RELOAD_TICKS;
            match e.kind {
                EngineKind::Ballista => engine.ammo -= 1,
                EngineKind::Catapult => engine.loaded = false,
            }
            if let Some(cid) = shooter {
                self.citizens
                    .get_mut(cid)
                    .expect("live")
                    .skills
                    .practice_fighting();
                if e.kind == EngineKind::Catapult {
                    if self.assigned_here(cid, at) {
                        let c = self.citizens.get_mut(cid).expect("live");
                        if let Some(k) = c.crew.as_mut() {
                            k.role = CrewRole::Standing;
                        }
                    } else {
                        self.drop_crew(cid);
                    }
                }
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
        let part = random_part(rng);
        let name = self.fighter_name(super::blows::Who::Raider(id));
        self.log_combat(format!("A {} hits {name}", kind.name().to_lowercase()));
        let wound = if kind == EngineKind::Catapult {
            Wound::Break
        } else {
            ItemKind::BallistaBolt.blow().wound()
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
                || e.ammo > BALLISTA_AMMO
            {
                return Err(at);
            }
            if e.kind == EngineKind::Ballista
                && Furniture::Ballista
                    .footprint(at)
                    .into_iter()
                    .any(|q| q != at && self.furniture.get(&q) != Some(&Furniture::Annex))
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
    use crate::{Area, Piece};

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

    fn wood(w: &mut World, p: Pos, amount: u16) {
        stones(w, p, material::WOOD, amount, 0);
        w.stockpile.insert(p);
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
            role: CrewRole::Operator,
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
        let (mut w, ids) = yard(1, Furniture::Catapult);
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
    fn a_ballista_is_manned_by_its_shooter_on_the_rear_tile_not_its_middle() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (cid, engine) = (ids[0], at(-2, 0));
        crew_at(&mut w, cid, engine, engine, true);
        w.citizens.get_mut(cid).unwrap().pos = engine;
        assert!(!w.manned(engine), "the middle is not the post");
        w.citizens.get_mut(cid).unwrap().pos = at(-3, 0);
        assert!(w.manned(engine));
        let c = w.citizens.get_mut(cid).unwrap();
        c.crew.as_mut().unwrap().role = CrewRole::Waiting;
        assert!(!w.manned(engine), "a loader does not man it");
    }

    #[test]
    fn ballista_ammo_is_two_unreserved_wood_in_a_stockpile() {
        let (mut w, _) = yard(1, Furniture::Ballista);
        let (good, one, tight, off, stone) =
            (at(-4, 2), at(-5, 2), at(-6, 2), at(-7, 2), at(-8, 2));
        w.stockpile.extend([good, one, tight, stone]);
        stones(&mut w, good, material::WOOD, 3, 1);
        stones(&mut w, one, material::WOOD, 1, 0);
        stones(&mut w, tight, material::WOOD, 3, 2);
        stones(&mut w, off, material::WOOD, 9, 0);
        stones(&mut w, stone, material::STONE, 9, 0);
        assert_eq!(w.ammo_spots(EngineKind::Ballista), BTreeSet::from([good]));
        assert!(w.ammo_spots(EngineKind::Catapult).len() == 1, "the stone");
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
    fn status_tells_why_a_catapult_is_not_shooting() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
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
        wood_or_stone(&mut w, spot);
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

    fn wood_or_stone(w: &mut World, spot: Pos) {
        w.stockpile.insert(spot);
        stones(w, spot, material::STONE, 3, 0);
    }

    #[test]
    fn status_tells_why_a_ballista_is_not_shooting() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        let (engine, spot) = (at(-2, 0), at(-4, 2));
        assert_eq!(w.engine_status(engine), "No wood");
        wood(&mut w, spot, 4);
        assert_eq!(w.engine_status(engine), "No shooter");
        crew_as(&mut w, ids[0], CrewRole::Waiting, at(-3, 1));
        assert_eq!(w.engine_status(engine), "No shooter", "loader only");
        crew_as(&mut w, ids[1], CrewRole::Operator, at(-3, 0));
        assert_eq!(w.engine_status(engine), "Making bolts");
        w.citizens.get_mut(ids[0]).unwrap().crew = None;
        assert_eq!(w.engine_status(engine), "No loader", "shooter only");
        crew_as(&mut w, ids[0], CrewRole::Waiting, at(-3, 1));
        w.citizens.get_mut(ids[1]).unwrap().path = vec![at(0, 5)];
        assert_eq!(w.engine_status(engine), "Shooter on the way");
        w.citizens.get_mut(ids[1]).unwrap().path.clear();
        engine_mut(&mut w).ammo = 1;
        assert_eq!(w.engine_status(engine), "Ready");
        engine_mut(&mut w).reload = 1;
        assert_eq!(w.engine_status(engine), "Reloading");
        engine_mut(&mut w).hold_fire = true;
        assert_eq!(w.engine_status(engine), "Holding fire");
    }

    /// Puts `cid` on the engine's crew in `role`, standing on `pos`.
    fn crew_as(w: &mut World, cid: CitizenId, role: CrewRole, pos: Pos) {
        let engine = at(-2, 0);
        let c = w.citizens.get_mut(cid).unwrap();
        c.pos = pos;
        c.path.clear();
        c.crew = Some(Crew {
            role,
            engine,
            from: pos,
            carrying: role != CrewRole::Fetching,
            item: None,
            idle: 0,
        });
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

    fn stock_wood(w: &mut World) -> Pos {
        let spot = at(-4, 2);
        wood(w, spot, 4);
        spot
    }

    fn stock_stone(w: &mut World) -> Pos {
        let spot = at(-4, 2);
        wood_or_stone(w, spot);
        spot
    }

    #[test]
    fn a_loader_is_sent_for_wood_and_a_shooter_to_the_rear_tile_with_foes_about() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        let spot = stock_wood(&mut w);
        w.assign_crews();
        let engine = at(-2, 0);
        let loader = w.engine_hand(engine, true).expect("loader sent");
        let shooter = w.engine_hand(engine, false).expect("shooter sent");
        assert_ne!(loader, shooter);
        assert!(ids.contains(&loader) && ids.contains(&shooter));
        let job = w.citizens.get(loader).unwrap().crew.unwrap();
        assert_eq!(
            (job.engine, job.from, job.role),
            (engine, spot, CrewRole::Fetching)
        );
        assert!(!job.carrying);
        assert_eq!(w.piles[&spot].reserved, BOLT_WOOD);
        let job = w.citizens.get(shooter).unwrap().crew.unwrap();
        assert_eq!(
            (job.from, job.role, job.carrying),
            (at(-3, 0), CrewRole::Operator, true)
        );
        assert_eq!(job.idle, 0);
    }

    #[test]
    fn a_lone_hunter_loads_a_ballista_and_never_fires_it() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        stock_wood(&mut w);
        w.assign_crews();
        let engine = at(-2, 0);
        assert_eq!(w.engine_hand(engine, true), Some(ids[0]), "loads first");
        assert_eq!(w.engine_hand(engine, false), None);
        engine_mut(&mut w).ammo = 3;
        move_raider(&mut w, at(5, 0));
        w.fire_engines();
        assert_eq!(w.engines[&engine].ammo, 3, "no shooter, no shot");
        w.drop_crew(ids[0]);
        crew_as(&mut w, ids[0], CrewRole::Operator, at(-3, 0));
        w.fire_engines();
        assert_eq!(w.engines[&engine].ammo, 3, "a shooter alone does not fire");
        assert_eq!(w.engines[&engine].reload, 0);
    }

    #[test]
    fn a_shooter_goes_only_when_there_is_a_bolt_or_a_loader() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        w.assign_crews();
        assert!(
            w.citizens.get(ids[0]).unwrap().crew.is_none(),
            "no wood, no bolt"
        );
        engine_mut(&mut w).ammo = 1;
        w.assign_crews();
        let job = w.citizens.get(ids[0]).unwrap().crew.expect("sent");
        assert_eq!((job.role, job.from), (CrewRole::Operator, at(-3, 0)));
    }

    #[test]
    fn a_full_ballista_gets_no_loader() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        stock_wood(&mut w);
        engine_mut(&mut w).ammo = BALLISTA_AMMO;
        w.assign_crews();
        assert_eq!(w.engine_hand(at(-2, 0), true), None);
        assert!(w.engine_hand(at(-2, 0), false).is_some());
        assert_eq!(
            ids.iter()
                .filter(|&&i| w.citizens.get(i).unwrap().crew.is_some())
                .count(),
            1
        );
    }

    #[test]
    fn a_crewed_engine_gets_no_second_crew() {
        let (mut w, ids) = yard(2, Furniture::Catapult);
        stock_stone(&mut w);
        w.assign_crews();
        w.assign_crews();
        let crewed = ids
            .iter()
            .filter(|&&id| w.citizens.get(id).unwrap().crew.is_some())
            .count();
        assert_eq!(crewed, 1);
    }

    #[test]
    fn a_crewed_ballista_gets_no_second_loader_or_shooter() {
        let (mut w, ids) = yard(3, Furniture::Ballista);
        stock_wood(&mut w);
        w.assign_crews();
        w.assign_crews();
        let crewed = ids
            .iter()
            .filter(|&&id| w.citizens.get(id).unwrap().crew.is_some())
            .count();
        assert_eq!(crewed, 2);
    }

    #[test]
    fn no_crew_is_sent_when_fire_is_held_or_no_foes_are_near() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        stock_wood(&mut w);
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
        let (mut w, ids) = yard(1, Furniture::Catapult);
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
        stock_wood(&mut w);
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
            role: CrewRole::Operator,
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
        let (mut w, ids) = yard(2, Furniture::Catapult);
        stock_stone(&mut w);
        w.citizens.get_mut(ids[0]).unwrap().pos = at(-9, 0);
        w.citizens.get_mut(ids[1]).unwrap().pos = at(-3, 0);
        w.assign_crews();
        assert_eq!(w.engine_crew(at(-2, 0)), Some(ids[1]), "nearer");

        let (mut w, ids) = yard(2, Furniture::Catapult);
        stock_stone(&mut w);
        w.citizens.get_mut(ids[0]).unwrap().pos = at(-3, 1);
        w.citizens.get_mut(ids[1]).unwrap().pos = at(-3, -1);
        w.assign_crews();
        assert_eq!(
            w.engine_crew(at(-2, 0)),
            Some(ids[0]),
            "tie goes to the first"
        );

        let (mut w, ids) = yard(2, Furniture::Catapult);
        stock_stone(&mut w);
        w.citizens.get_mut(ids[0]).unwrap().pos = at(-3, 0);
        w.citizens.get_mut(ids[1]).unwrap().pos = at(-9, 0);
        w.assign_crews();
        assert_eq!(w.engine_crew(at(-2, 0)), Some(ids[0]), "first is nearer");
    }

    #[test]
    fn take_ammo_spends_the_wood_and_sends_the_loader_to_its_post() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let spot = stock_wood(&mut w);
        w.assign_crews();
        let cid = ids[0];
        w.citizens.get_mut(cid).unwrap().pos = spot;
        let job = w.citizens.get(cid).unwrap().crew.unwrap();
        w.take_ammo(cid, EngineKind::Ballista, job);
        let now = w.citizens.get(cid).unwrap().crew.unwrap();
        assert!(now.carrying);
        assert_eq!(now.role, CrewRole::Making);
        assert_eq!((now.engine, now.from), (job.engine, job.from));
        assert_eq!((w.piles[&spot].amount, w.piles[&spot].reserved), (2, 0));
        assert!(
            !w.citizens.get(cid).unwrap().path.is_empty(),
            "walking to it"
        );
        assert_eq!(
            *w.citizens.get(cid).unwrap().path.last().unwrap(),
            at(-3, 1)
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
            role: CrewRole::Operator,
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
            role: CrewRole::Operator,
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
    fn standing_at_an_empty_catapult_loads_it_and_resets_the_wait() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
        let job = standing(&mut w, ids[0], 5);
        let e = *engine_mut(&mut w);
        w.stand_at_engine(ids[0], job, e);
        assert!(w.engines[&at(-2, 0)].loaded);
        assert_eq!(w.citizens.get(ids[0]).unwrap().crew.unwrap().idle, 0);
    }

    #[test]
    fn a_ballista_shooter_does_not_load_the_machine_by_standing() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let job = standing(&mut w, ids[0], 5);
        let e = *engine_mut(&mut w);
        w.stand_at_engine(ids[0], job, e);
        assert!(!w.engines[&at(-2, 0)].loaded);
        assert_eq!(w.engines[&at(-2, 0)].ammo, 0);
        assert_eq!(
            w.citizens.get(ids[0]).unwrap().crew.unwrap().idle,
            0,
            "foes"
        );
    }

    #[test]
    fn a_loaded_engine_waits_with_foes_about_and_stands_down_without() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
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
    fn a_manned_ballista_with_a_loader_shoots_a_bolt_and_reloads_and_the_shooter_stays() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        let engine = at(-2, 0);
        move_raider(&mut w, at(5, 0));
        engine_mut(&mut w).ammo = 2;
        crew_as(&mut w, ids[0], CrewRole::Operator, at(-3, 0));
        crew_as(&mut w, ids[1], CrewRole::Waiting, at(-3, 1));
        w.fire_engines();
        let e = w.engines[&engine];
        assert_eq!((e.ammo, e.reload), (1, RELOAD_TICKS));
        assert!(
            w.citizens.get(ids[0]).unwrap().crew.is_some(),
            "stays at its post"
        );
        assert!(w.citizens.get(ids[1]).unwrap().crew.is_some());
        w.fire_engines();
        assert_eq!(w.engines[&engine].reload, RELOAD_TICKS - 1);
        assert_eq!(w.engines[&engine].ammo, 1, "reloading");
    }

    #[test]
    fn a_manned_loaded_catapult_throws_and_releases_its_crew() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
        let engine = at(-2, 0);
        move_raider(&mut w, Pos::new(engine.x + CATAPULT_MIN + 1, engine.y, Z));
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
    }

    #[test]
    fn an_engine_does_not_shoot_unmanned_unloaded_held_or_reloading() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
        let engine = at(-2, 0);
        move_raider(&mut w, Pos::new(engine.x + CATAPULT_MIN + 1, engine.y, Z));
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
    fn a_ballista_does_not_shoot_without_a_bolt_a_loader_or_its_shooter_at_the_post() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        let engine = at(-2, 0);
        move_raider(&mut w, at(5, 0));
        crew_as(&mut w, ids[0], CrewRole::Operator, at(-3, 0));
        crew_as(&mut w, ids[1], CrewRole::Waiting, at(-3, 1));
        w.fire_engines();
        assert_eq!(w.engines[&engine].reload, 0, "no bolt");
        engine_mut(&mut w).ammo = 1;
        w.citizens.get_mut(ids[0]).unwrap().pos = engine;
        w.fire_engines();
        assert_eq!(w.engines[&engine].ammo, 1, "the shooter is off its post");
        w.citizens.get_mut(ids[0]).unwrap().pos = at(-3, 0);
        engine_mut(&mut w).reload = 3;
        w.fire_engines();
        assert_eq!(w.engines[&engine].ammo, 1, "reloading");
        engine_mut(&mut w).hold_fire = true;
        engine_mut(&mut w).reload = 0;
        w.fire_engines();
        assert_eq!(w.engines[&engine].ammo, 1, "held");
        engine_mut(&mut w).hold_fire = false;
        w.fire_engines();
        assert_eq!(w.engines[&engine].ammo, 0, "everything in place");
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
        engine_mut(&mut w).ammo = BALLISTA_AMMO + 1;
        assert_eq!(w.engines_consistent(), Err(at(-2, 0)));
        engine_mut(&mut w).ammo = BALLISTA_AMMO;
        w.furniture.remove(&at(-1, 1));
        assert_eq!(
            w.engines_consistent(),
            Err(at(-2, 0)),
            "a tile of it is gone"
        );
        w.furniture.insert(at(-1, 1), Furniture::Annex);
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

    #[test]
    fn a_ballista_covers_three_by_three_and_every_tile_leads_to_it() {
        let (mut w, _) = yard(0, Furniture::Ballista);
        let engine = at(-2, 0);
        assert_eq!(Furniture::Ballista.footprint(engine).len(), 9);
        assert_eq!(Furniture::Catapult.footprint(engine), vec![engine]);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let p = at(-2 + dx, dy);
                assert_eq!(w.engine_at(p), Some(engine), "{dx} {dy}");
                assert_eq!(w.anchor_at(p), engine);
                let want = if (dx, dy) == (0, 0) {
                    Furniture::Ballista
                } else {
                    Furniture::Annex
                };
                assert_eq!(w.furniture[&p], want);
            }
        }
        assert_eq!(w.engine_at(at(0, 0)), None, "two off");
        assert_eq!(w.engine_at(at(-2, 2)), None);
        assert_eq!(w.engine_at(at(-4, 0)), None);
        assert_eq!(w.furniture.len(), 9);
        w.drop_furniture(at(-1, 1));
        assert!(w.furniture.is_empty(), "a corner takes the whole machine");
        assert!(w.engines.is_empty());
    }

    #[test]
    fn a_catapult_stays_one_tile() {
        let (w, _) = yard(0, Furniture::Catapult);
        assert_eq!(w.furniture.len(), 1);
        assert_eq!(w.engine_at(at(-2, 0)), Some(at(-2, 0)));
        assert_eq!(w.engine_at(at(-1, 0)), None);
    }

    #[test]
    fn the_crew_stand_behind_the_side_of_fire_on_each_facing() {
        let (mut w, _) = yard(0, Furniture::Ballista);
        let engine = at(-2, 0);
        // (facing, shooter, loader), as offsets from the middle tile.
        for (facing, shooter, loader) in [
            (0u8, (-1, 0), (-1, 1)),
            (1, (1, 0), (1, -1)),
            (2, (0, -1), (-1, -1)),
            (3, (0, 1), (1, 1)),
        ] {
            engine_mut(&mut w).facing = facing;
            let (s, l) = (
                w.engine_post(engine, false).unwrap(),
                w.engine_post(engine, true).unwrap(),
            );
            assert_eq!(
                s,
                engine.offset(shooter.0, shooter.1, 0),
                "shooter {facing}"
            );
            assert_eq!(l, engine.offset(loader.0, loader.1, 0), "loader {facing}");
            assert_ne!(s, l);
            assert!(Furniture::Ballista.footprint(engine).contains(&s));
            assert!(Furniture::Ballista.footprint(engine).contains(&l));
            let (dx, dy) = DIRS[usize::from(facing)];
            assert_eq!((s.x - engine.x) * dx + (s.y - engine.y) * dy, -1, "behind");
            assert_eq!((l.x - engine.x) * dx + (l.y - engine.y) * dy, -1, "behind");
        }
        assert_eq!(w.engine_post(at(9, 9), false), None);
        let (w, _) = yard(0, Furniture::Catapult);
        assert_eq!(w.engine_post(engine, true), Some(engine));
        assert_eq!(w.engine_post(engine, false), Some(engine));
    }

    #[test]
    fn turning_a_ballista_moves_the_posts_and_the_shooter_follows() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let engine = at(-2, 0);
        crew_as(&mut w, ids[0], CrewRole::Operator, at(-3, 0));
        assert!(w.manned(engine));
        w.config_engine(engine, true, false);
        assert!(!w.manned(engine), "its rear is now east");
        w.work_crew(ids[0]);
        assert_eq!(
            *w.citizens.get(ids[0]).unwrap().path.first().unwrap(),
            at(-1, 0)
        );
    }

    #[test]
    fn the_goods_check_counts_a_loaders_two_reserved_wood_and_a_catapult_hands_one_stone() {
        let (mut w, _) = yard(1, Furniture::Ballista);
        let spot = stock_wood(&mut w);
        w.assign_crews();
        assert_eq!(w.piles[&spot].reserved, BOLT_WOOD);
        assert_eq!(w.goods_consistent(), Ok(()));
        w.piles.get_mut(&spot).unwrap().reserved = 1;
        assert_eq!(w.goods_consistent(), Err(spot));

        let (mut w, _) = yard(1, Furniture::Catapult);
        let spot = stock_stone(&mut w);
        w.assign_crews();
        assert_eq!(w.piles[&spot].reserved, 1);
        assert_eq!(w.goods_consistent(), Ok(()));
    }

    #[test]
    fn the_last_two_wood_in_a_pile_make_a_bolt() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let spot = at(-4, 2);
        wood(&mut w, spot, 2);
        w.assign_crews();
        let cid = ids[0];
        let job = w.citizens.get(cid).unwrap().crew.unwrap();
        w.take_ammo(cid, EngineKind::Ballista, job);
        assert_eq!(
            w.citizens.get(cid).unwrap().crew.unwrap().role,
            CrewRole::Making
        );
        assert!(!w.piles.contains_key(&spot), "the pile is used up");
    }

    #[test]
    fn a_bolt_made_for_a_full_ballista_is_not_counted_past_the_limit() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (cid, engine) = (ids[0], at(-2, 0));
        engine_mut(&mut w).ammo = BALLISTA_AMMO;
        let hand = crew_post(engine, &w.engines[&engine], true);
        crew_as(&mut w, cid, CrewRole::Making, hand);
        w.citizens.get_mut(cid).unwrap().crew.as_mut().unwrap().idle = BOLT_TICKS - 1;
        w.work_crew(cid);
        assert_eq!(w.engines[&engine].ammo, BALLISTA_AMMO);
    }

    #[test]
    fn a_ballista_with_bolts_and_both_crew_survives_a_save() {
        let (mut w, ids) = yard(2, Furniture::Ballista);
        let engine = at(-2, 0);
        engine_mut(&mut w).ammo = 3;
        let post = crew_post(engine, &w.engines[&engine], false);
        let hand = crew_post(engine, &w.engines[&engine], true);
        crew_as(&mut w, ids[0], CrewRole::Operator, post);
        crew_as(&mut w, ids[1], CrewRole::Making, hand);
        w.check_invariants().expect("a sound scene");
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.engines.get(&engine), w.engines.get(&engine));
        assert_eq!(loaded.engines[&engine].ammo, 3);
        for (i, role) in [(0, CrewRole::Operator), (1, CrewRole::Making)] {
            assert_eq!(
                loaded.citizens.get(ids[i]).unwrap().crew.unwrap().role,
                role
            );
        }
        assert_eq!(loaded.engine_at(engine.offset(-1, 1, 0)), Some(engine));
        assert_eq!(loaded.state_hash(), w.state_hash());
        loaded.engines_consistent().unwrap();
    }

    #[test]
    fn a_loader_makes_a_bolt_from_wood_and_goes_for_more() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (cid, engine, spot) = (ids[0], at(-2, 0), stock_wood(&mut w));
        w.assign_crews();
        assert_eq!(
            w.citizens.get(cid).unwrap().crew.unwrap().role,
            CrewRole::Fetching
        );
        let c = w.citizens.get_mut(cid).unwrap();
        c.pos = spot;
        c.path.clear();
        w.work_crew(cid);
        assert_eq!(
            w.citizens.get(cid).unwrap().crew.unwrap().role,
            CrewRole::Making
        );
        assert_eq!(w.piles[&spot].amount, 2, "two wood spent");
        let c = w.citizens.get_mut(cid).unwrap();
        c.pos = at(-3, 1);
        c.path.clear();
        for tick in 1..BOLT_TICKS {
            w.work_crew(cid);
            assert_eq!(w.engines[&engine].ammo, 0, "tick {tick}");
        }
        assert_eq!(
            w.citizens.get(cid).unwrap().crew.unwrap().idle,
            BOLT_TICKS - 1
        );
        w.work_crew(cid);
        assert_eq!(w.engines[&engine].ammo, 1);
        let job = w.citizens.get(cid).unwrap().crew.unwrap();
        assert_eq!(
            (job.role, job.carrying, job.idle),
            (CrewRole::Waiting, false, 0)
        );
        w.work_crew(cid);
        let job = w.citizens.get(cid).unwrap().crew.unwrap();
        assert_eq!(
            (job.role, job.from),
            (CrewRole::Fetching, spot),
            "more wood is left"
        );
        assert_eq!(w.piles[&spot].reserved, BOLT_WOOD);
    }

    #[test]
    fn a_loader_with_no_wood_or_a_full_machine_stands_by_and_stands_down_without_foes() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let (cid, engine) = (ids[0], at(-2, 0));
        crew_as(&mut w, cid, CrewRole::Waiting, at(-3, 1));
        w.work_crew(cid);
        assert_eq!(
            w.citizens.get(cid).unwrap().crew.unwrap().role,
            CrewRole::Waiting
        );
        stock_wood(&mut w);
        engine_mut(&mut w).ammo = BALLISTA_AMMO;
        w.work_crew(cid);
        assert_eq!(
            w.citizens.get(cid).unwrap().crew.unwrap().role,
            CrewRole::Waiting,
            "full"
        );
        move_raider(&mut w, at(0, 200));
        crew_as(&mut w, cid, CrewRole::Waiting, at(-3, 1));
        w.citizens.get_mut(cid).unwrap().crew.as_mut().unwrap().idle = STAND_DOWN - 1;
        w.work_crew(cid);
        assert!(w.citizens.get(cid).unwrap().crew.is_none(), "stood down");
        assert_eq!(w.engine_hand(engine, true), None);
    }

    #[test]
    fn dropping_a_loader_gives_back_its_reserve_or_its_wood() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let spot = stock_wood(&mut w);
        w.assign_crews();
        assert_eq!(w.piles[&spot].reserved, BOLT_WOOD);
        w.drop_crew(ids[0]);
        assert_eq!(w.piles[&spot].reserved, 0);
        crew_as(&mut w, ids[0], CrewRole::Waiting, at(-3, 1));
        w.drop_crew(ids[0]);
        assert_eq!(w.piles[&spot].reserved, 0, "waiting holds nothing");
        crew_as(&mut w, ids[0], CrewRole::Making, at(-3, 1));
        w.drop_crew(ids[0]);
        assert_eq!(
            w.piles[&at(-3, 1)].amount,
            BOLT_WOOD,
            "the wood is set down"
        );
    }

    #[test]
    fn a_ballista_needs_its_whole_footprint_free_to_place_or_plan() {
        let mut w = scene(0, 1);
        let p = at(-2, 0);
        w.furniture.insert(at(-1, 1), Furniture::Bed);
        w.place_furniture(Area::single(p), Furniture::Ballista);
        assert!(w.engines.is_empty(), "a bed is in the footprint");
        assert_eq!(w.furniture.len(), 1);
        assert_eq!(
            w.piece_misfit(p, Furniture::Ballista),
            Some("Something is built in the way")
        );
        w.furniture.clear();
        assert_eq!(w.piece_misfit(p, Furniture::Ballista), None);
        w.plan(Area::single(p), Piece::Furniture(Furniture::Ballista));
        assert!(w.sites.contains_key(&p));
        assert!(
            !w.fits_site(at(-3, -1), Piece::Furniture(Furniture::Bed)),
            "planned over"
        );
        assert_eq!(
            w.piece_misfit(at(-1, 0), Furniture::Ballista),
            Some("A plan is in the way")
        );
        w.drop_planned_bench_over(at(-1, 1));
        assert!(w.sites.is_empty(), "any tile drops the plan");
        w.place_furniture(Area::single(p), Furniture::Ballista);
        assert_eq!(w.engines.len(), 1);
        assert_eq!(w.furniture.len(), 9);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn an_annex_tile_leads_only_to_a_ballista_that_covers_it() {
        let (mut w, _) = yard(0, Furniture::Catapult);
        let lone = at(-1, 0);
        w.furniture.insert(lone, Furniture::Annex);
        assert_eq!(w.engine_at(lone), None, "a catapult has no annex tiles");
        assert_eq!(w.engine_at(at(-2, 0)), Some(at(-2, 0)));
    }

    #[test]
    fn taking_a_ballista_away_bumps_the_rooms_version_once() {
        let (mut w, _) = yard(0, Furniture::Ballista);
        for q in Furniture::Ballista.footprint(at(-2, 0)) {
            if q != at(-2, 0) {
                w.furniture.insert(q, Furniture::Annex);
            }
        }
        let before = w.rooms_version;
        w.drop_engine(at(-2, 0));
        assert_eq!(w.rooms_version, before + 1);
        assert!(!w.furniture.contains_key(&at(-1, 1)), "annex tiles go");
    }

    #[test]
    fn taking_ammo_marks_the_goods_changed_once() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let spot = stock_wood(&mut w);
        w.assign_crews();
        let job = w.citizens.get(ids[0]).unwrap().crew.unwrap();
        let before = w.goods_version;
        w.take_ammo(ids[0], EngineKind::Ballista, job);
        assert_eq!(w.goods_version, before + 1);
        assert_eq!(w.piles[&spot].amount, 2);
    }

    /// A lone item for the crew to carry, lifted if `carried`.
    fn crew_item(w: &mut World, cid: CitizenId, carried: bool) -> crate::world::ItemId {
        let item = w.make_item(at(-4, 2), crate::ItemKind::Sword, material::METAL, 0, None);
        w.items.get_mut(item).unwrap().carrier = Some(cid);
        if carried {
            w.lift_item(item);
        }
        item
    }

    #[test]
    fn dropping_an_operator_sets_down_a_carried_item_and_frees_a_claimed_one() {
        let (mut w, ids) = yard(1, Furniture::Catapult);
        let (cid, engine) = (ids[0], at(-2, 0));
        let item = crew_item(&mut w, cid, true);
        let here = at(-3, 0);
        w.citizens.get_mut(cid).unwrap().pos = here;
        crew_at(&mut w, cid, engine, at(-4, 2), true);
        w.citizens.get_mut(cid).unwrap().crew.as_mut().unwrap().item = Some(item);
        w.drop_crew(cid);
        let it = w.items.get(item).unwrap();
        assert_eq!(
            (it.at, it.carrier),
            (here, None),
            "set down where they stand"
        );
        assert!(w.item_at[&here].contains(&item));

        let item = crew_item(&mut w, cid, false);
        crew_at(&mut w, cid, engine, at(-4, 2), false);
        w.citizens.get_mut(cid).unwrap().crew.as_mut().unwrap().item = Some(item);
        w.drop_crew(cid);
        let it = w.items.get(item).unwrap();
        assert_eq!((it.at, it.carrier), (at(-4, 2), None), "left where it lay");
        assert!(w.item_at[&at(-4, 2)].contains(&item));
        assert!(!w.item_at[&here].contains(&item));

        let spot = at(-4, 3);
        stones(&mut w, spot, material::STONE, 3, 1);
        crew_at(&mut w, cid, engine, spot, false);
        w.drop_crew(cid);
        assert_eq!(
            w.piles[&spot].reserved, 0,
            "the reserved stone is given back"
        );
    }

    #[test]
    fn a_waiting_loader_counts_its_idle_ticks_and_a_fetching_one_starts_afresh() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let cid = ids[0];
        move_raider(&mut w, at(0, 200));
        crew_as(&mut w, cid, CrewRole::Waiting, at(-3, 1));
        w.citizens.get_mut(cid).unwrap().crew.as_mut().unwrap().idle = 3;
        w.work_crew(cid);
        assert_eq!(w.citizens.get(cid).unwrap().crew.unwrap().idle, 4);

        move_raider(&mut w, at(0, 0));
        let spot = stock_wood(&mut w);
        crew_as(&mut w, cid, CrewRole::Waiting, at(-3, 1));
        w.citizens.get_mut(cid).unwrap().crew.as_mut().unwrap().idle = 5;
        w.work_crew(cid);
        let job = w.citizens.get(cid).unwrap().crew.unwrap();
        assert_eq!(job.role, CrewRole::Fetching);
        assert_eq!((job.from, job.carrying, job.idle), (spot, false, 0));
    }

    #[test]
    fn the_hash_tells_apart_each_engine_and_crew_field() {
        let (mut w, ids) = yard(1, Furniture::Ballista);
        let base = w.state_hash();
        let engine = at(-2, 0);
        let mut seen = vec![base];
        let tweaks: [fn(&mut Engine); 5] = [
            |e| e.facing = 1,
            |e| e.hold_fire = true,
            |e| e.loaded = true,
            |e| e.ammo = 1,
            |e| e.reload = 1,
        ];
        for tweak in tweaks {
            let mut v = World::load_bytes(&w.save_bytes()).unwrap();
            tweak(v.engines.get_mut(&engine).unwrap());
            seen.push(v.state_hash());
        }
        crew_as(&mut w, ids[0], CrewRole::Operator, engine);
        let crewed = w.state_hash();
        seen.push(crewed);
        let crew_tweaks: [fn(&mut Crew); 3] = [
            |k| k.carrying = !k.carrying,
            |k| k.idle = 1,
            |k| k.role = CrewRole::Making,
        ];
        for tweak in crew_tweaks {
            let mut v = World::load_bytes(&w.save_bytes()).unwrap();
            tweak(v.citizens.get_mut(ids[0]).unwrap().crew.as_mut().unwrap());
            seen.push(v.state_hash());
        }
        let count = seen.len();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), count, "every field changes the hash");
    }
}
