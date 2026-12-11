use std::collections::BTreeMap;
use std::fmt;

use crate::path::Search;
use crate::{Area, Command, DigKind, Event, Id, Map, Pos, Shape, Store, Tile, material};

/// Ticks a citizen waits between steps.
pub const MOVE_TICKS: u32 = 3;
/// Ticks of work to dig one tile.
pub const DIG_TICKS: u32 = 20;
/// Job assignment runs every this many ticks.
pub const ASSIGN_PERIOD: u64 = 10;

pub type CitizenId = Id<Citizen>;
pub type JobId = Id<Job>;

#[derive(Debug, Clone)]
pub struct Citizen {
    pub pos: Pos,
    pub job: Option<JobId>,
    /// Remaining steps in reverse order: the next step is the last element.
    pub path: Vec<Pos>,
    pub move_cooldown: u32,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub target: Pos,
    pub kind: DigKind,
    pub worker: Option<CitizenId>,
    pub progress: u32,
}

/// A broken rule of the world state. Soak tests fail on any of these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    CitizenNotOnWalkable { citizen: CitizenId, at: Pos },
    CitizenJobMissing { citizen: CitizenId, job: JobId },
    ReservationMismatch { job: JobId },
    DesignationMismatch { at: Pos },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Violation::CitizenNotOnWalkable { citizen, at } => {
                write!(
                    f,
                    "citizen {citizen:?} stands on a non-walkable tile at {at:?}"
                )
            }
            Violation::CitizenJobMissing { citizen, job } => {
                write!(
                    f,
                    "citizen {citizen:?} holds job {job:?}, which does not exist or is not theirs"
                )
            }
            Violation::ReservationMismatch { job } => {
                write!(
                    f,
                    "job {job:?} is reserved by a citizen who does not hold it"
                )
            }
            Violation::DesignationMismatch { at } => {
                write!(f, "designation flag and job list disagree at {at:?}")
            }
        }
    }
}

pub struct World {
    tick: u64,
    map: Map,
    citizens: Store<Citizen>,
    jobs: Store<Job>,
    job_at: BTreeMap<Pos, JobId>,
    open_jobs: usize,
    pending: Vec<Command>,
    applying: Vec<Command>,
    events: Vec<Event>,
    search: Search,
    unreachable_stamps: Vec<u32>,
}

impl World {
    pub fn new(map: Map) -> World {
        let search = Search::new(map.volume());
        World {
            tick: 0,
            map,
            citizens: Store::new(),
            jobs: Store::new(),
            job_at: BTreeMap::new(),
            open_jobs: 0,
            pending: Vec::new(),
            applying: Vec::new(),
            events: Vec::new(),
            search,
            unreachable_stamps: Vec::new(),
        }
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn citizens(&self) -> &Store<Citizen> {
        &self.citizens
    }

    pub fn jobs(&self) -> &Store<Job> {
        &self.jobs
    }

    /// Events produced by the most recent [`World::step`].
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Queues a command. It applies at the start of the next step.
    pub fn submit(&mut self, command: Command) {
        self.pending.push(command);
    }

    /// Applies queued commands now, without advancing the tick, so a
    /// paused client still sees its orders. Equivalent to letting the next
    /// [`World::step`] apply them.
    pub fn apply_pending(&mut self) {
        std::mem::swap(&mut self.pending, &mut self.applying);
        let mut applying = std::mem::take(&mut self.applying);
        for command in applying.drain(..) {
            self.apply(command);
        }
        self.applying = applying;
    }

    pub fn step(&mut self) {
        self.events.clear();
        self.apply_pending();

        if self.tick.is_multiple_of(ASSIGN_PERIOD) {
            self.assign_jobs();
        }
        self.move_citizens();
        self.work();
        self.tick += 1;

        #[cfg(debug_assertions)]
        if self.tick.is_multiple_of(100)
            && let Err(v) = self.check_invariants()
        {
            panic!("tick {}: {v}", self.tick);
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::SpawnCitizen { at } => {
                if self.map.walkable(at) {
                    let citizen = self.citizens.insert(Citizen {
                        pos: at,
                        job: None,
                        path: Vec::new(),
                        move_cooldown: 0,
                    });
                    self.events.push(Event::CitizenSpawned { citizen, at });
                } else {
                    self.events.push(Event::SpawnRejected { at });
                }
            }
            Command::Designate { area, kind } => self.designate(area, kind),
            Command::CancelDesignation { area } => self.cancel(area),
        }
    }

    fn designate(&mut self, area: Area, kind: DigKind) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let tile = self.map.get(p).expect("area is clamped to the map");
            if tile.designated() || !kind.can_dig(tile.shape()) {
                continue;
            }
            self.map.set(p, tile.with_designated(true));
            let job = self.jobs.insert(Job {
                target: p,
                kind,
                worker: None,
                progress: 0,
            });
            self.job_at.insert(p, job);
            self.open_jobs += 1;
        }
    }

    fn cancel(&mut self, area: Area) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let Some(job_id) = self.job_at.remove(&p) else {
                continue;
            };
            let job = self
                .jobs
                .remove(job_id)
                .expect("job_at points at live jobs");
            match job.worker {
                Some(c) => {
                    let citizen = self.citizens.get_mut(c).expect("workers are live");
                    citizen.job = None;
                    citizen.path.clear();
                }
                None => self.open_jobs -= 1,
            }
            let tile = self.map.get(p).expect("area is clamped to the map");
            self.map.set(p, tile.with_designated(false));
            self.events.push(Event::JobCancelled { job: job_id });
        }
    }

    /// Each idle citizen, in id order, takes the nearest reachable open job.
    /// Citizens in a region that already failed to reach any job skip the
    /// search, so unreachable designations stay cheap.
    fn assign_jobs(&mut self) {
        self.unreachable_stamps.clear();
        for index in 0..self.citizens.slot_count() {
            if self.open_jobs == 0 {
                return;
            }
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get(cid).expect("id_at returns live ids");
            if citizen.job.is_some() {
                continue;
            }
            let start = citizen.pos;
            if self
                .unreachable_stamps
                .iter()
                .any(|&s| self.search.visited_by(&self.map, start, s))
            {
                continue;
            }

            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let (map, jobs, job_at) = (&self.map, &self.jobs, &self.job_at);
            let found = self.search.nearest(map, start, &mut path, |p| {
                open_job_workable_from(map, jobs, job_at, p)
            });
            match found {
                Some((_, job_id)) => {
                    let job = self.jobs.get_mut(job_id).expect("found jobs are live");
                    job.worker = Some(cid);
                    self.open_jobs -= 1;
                    let citizen = self.citizens.get_mut(cid).expect("live");
                    citizen.job = Some(job_id);
                    citizen.path = path;
                    self.events.push(Event::JobAssigned {
                        job: job_id,
                        citizen: cid,
                    });
                }
                None => {
                    self.citizens.get_mut(cid).expect("live").path = path;
                    self.unreachable_stamps.push(self.search.last_stamp());
                }
            }
        }
    }

    fn move_citizens(&mut self) {
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get_mut(cid).expect("live");
            let Some(&next) = citizen.path.last() else {
                continue;
            };
            if citizen.move_cooldown > 0 {
                citizen.move_cooldown -= 1;
                continue;
            }
            if self.map.walkable(next) {
                citizen.pos = next;
                citizen.path.pop();
                citizen.move_cooldown = MOVE_TICKS - 1;
            } else {
                self.abandon(cid);
            }
        }
    }

    fn work(&mut self) {
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get(cid).expect("live");
            let Some(job_id) = citizen.job else {
                continue;
            };
            if !citizen.path.is_empty() {
                continue;
            }
            let at = citizen.pos;
            let job = self.jobs.get(job_id).expect("citizen jobs are live");
            if !workable_from(&self.map, at, job.target, job.kind) {
                self.abandon(cid);
                continue;
            }
            let job = self.jobs.get_mut(job_id).expect("live");
            job.progress += 1;
            if job.progress >= DIG_TICKS {
                self.finish(cid, job_id);
            }
        }
    }

    fn finish(&mut self, cid: CitizenId, job_id: JobId) {
        let job = self.jobs.remove(job_id).expect("live");
        self.job_at.remove(&job.target);
        let tile = self.map.get(job.target).expect("jobs are inside the map");
        match job.kind {
            DigKind::Floor => self
                .map
                .set(job.target, Tile::new(tile.material(), Shape::Floor)),
            DigKind::Stair => self
                .map
                .set(job.target, Tile::new(tile.material(), Shape::Stair)),
            DigKind::Ramp => self
                .map
                .set(job.target, Tile::new(tile.material(), Shape::Ramp)),
            DigKind::Channel => {
                self.map
                    .set(job.target, Tile::new(material::AIR, Shape::Open));
                let below = job.target.down();
                if let Some(t) = self.map.get(below)
                    && t.shape() == Shape::Wall
                {
                    self.map.set(below, t.with_shape(Shape::Ramp));
                }
                self.step_aside_from(job.target, cid);
            }
        }
        self.citizens.get_mut(cid).expect("live").job = None;
        self.events.push(Event::TileDug {
            at: job.target,
            material: tile.material(),
            kind: job.kind,
        });
    }

    /// Anyone standing on a tile that just stopped being walkable drops to
    /// the tile below if they can stand there, or steps onto the worker's
    /// tile otherwise.
    fn step_aside_from(&mut self, at: Pos, worker: CitizenId) {
        if self.map.walkable(at) {
            return;
        }
        let worker_pos = self.citizens.get(worker).expect("live").pos;
        let landing = if self.map.walkable(at.down()) {
            at.down()
        } else {
            worker_pos
        };
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get_mut(cid).expect("live");
            if citizen.pos == at {
                citizen.pos = landing;
                if citizen.job.is_some() {
                    self.abandon(cid);
                } else {
                    citizen.path.clear();
                }
            }
        }
    }

    fn abandon(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.path.clear();
        let Some(job_id) = citizen.job.take() else {
            return;
        };
        self.jobs.get_mut(job_id).expect("live").worker = None;
        self.open_jobs += 1;
        self.events.push(Event::JobAbandoned {
            job: job_id,
            citizen: cid,
        });
    }

    pub fn check_invariants(&self) -> Result<(), Violation> {
        for (cid, c) in self.citizens.iter() {
            if !self.map.walkable(c.pos) {
                return Err(Violation::CitizenNotOnWalkable {
                    citizen: cid,
                    at: c.pos,
                });
            }
            if let Some(job) = c.job
                && self.jobs.get(job).is_none_or(|j| j.worker != Some(cid))
            {
                return Err(Violation::CitizenJobMissing { citizen: cid, job });
            }
        }
        let mut open = 0;
        for (jid, job) in self.jobs.iter() {
            match job.worker {
                Some(c) => {
                    if self.citizens.get(c).is_none_or(|c| c.job != Some(jid)) {
                        return Err(Violation::ReservationMismatch { job: jid });
                    }
                }
                None => open += 1,
            }
            let flagged = self.map.get(job.target).is_some_and(Tile::designated);
            if !flagged || self.job_at.get(&job.target) != Some(&jid) {
                return Err(Violation::DesignationMismatch { at: job.target });
            }
        }
        let designated = self.map.tiles().iter().filter(|t| t.designated()).count();
        if designated != self.jobs.len()
            || self.job_at.len() != self.jobs.len()
            || open != self.open_jobs
        {
            let at = self
                .map
                .tiles()
                .iter()
                .position(|t| t.designated())
                .map_or(Pos::default(), |i| self.map.pos_of(i));
            return Err(Violation::DesignationMismatch { at });
        }
        Ok(())
    }

    /// Hash of the full simulation state. Equal worlds hash equal, and
    /// replay tests compare these.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::new();
        h.write(self.tick);
        for t in self.map.tiles() {
            h.write(u64::from(t.bits()));
        }
        for (id, c) in self.citizens.iter() {
            h.write(u64::from(id.index()));
            h.write(u64::from(id.generation()));
            h.pos(c.pos);
            h.write(c.job.map_or(u64::MAX, |j| u64::from(j.index())));
            h.write(c.path.len() as u64);
            h.write(u64::from(c.move_cooldown));
        }
        for (id, j) in self.jobs.iter() {
            h.write(u64::from(id.index()));
            h.pos(j.target);
            h.write(j.kind as u64);
            h.write(j.worker.map_or(u64::MAX, |c| u64::from(c.index())));
            h.write(u64::from(j.progress));
        }
        h.finish()
    }
}

/// An open job workable from `p`, if any. A citizen works a tile from any
/// horizontal neighbour, or a stair from the stair directly above it.
fn open_job_workable_from(
    map: &Map,
    jobs: &Store<Job>,
    job_at: &BTreeMap<Pos, JobId>,
    p: Pos,
) -> Option<JobId> {
    const AROUND: [(i32, i32, i32); 9] = [
        (0, 0, -1),
        (-1, -1, 0),
        (0, -1, 0),
        (1, -1, 0),
        (-1, 0, 0),
        (1, 0, 0),
        (-1, 1, 0),
        (0, 1, 0),
        (1, 1, 0),
    ];
    for (dx, dy, dz) in AROUND {
        let target = p.offset(dx, dy, dz);
        if !map.get(target).is_some_and(Tile::designated) {
            continue;
        }
        let Some(&job_id) = job_at.get(&target) else {
            continue;
        };
        let job = jobs.get(job_id).expect("job_at points at live jobs");
        if job.worker.is_none() && workable_from(map, p, target, job.kind) {
            return Some(job_id);
        }
    }
    None
}

fn workable_from(map: &Map, at: Pos, target: Pos, kind: DigKind) -> bool {
    at.touches_horizontally(target)
        || (kind == DigKind::Stair
            && at == target.up()
            && map.get(at).is_some_and(|t| t.shape() == Shape::Stair))
}

struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn pos(&mut self, p: Pos) {
        self.write(p.x as u64);
        self.write(p.y as u64);
        self.write(p.z as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
