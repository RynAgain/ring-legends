//! What the Layout, Dig and Mining parts of the auto fort would do. Each
//! plan reads the world and its part's settings and changes nothing. They
//! pick their own sites near the colony core on revealed tiles; the part's
//! area, if set, only limits them.

use std::collections::{BTreeSet, HashMap, VecDeque};

use super::World;
use super::autofort::{AutoPart, PartCfg, Proposal};
use super::layout::{self, Placement, Target};
use crate::{
    Aquifer, Area, Command, DAY_TICKS, DigKind, DigOrder, Furniture, Piece, Pos, Priority, Select,
    Shape, Stamp, Tile, WorkshopKind, material,
};

/// Boxes of this half-width around the core are searched, nearest first.
const RINGS: [i32; 4] = [6, 12, 20, 30];
/// Levels searched for a site, nearest to the core's first.
const SITE_LEVELS: usize = 3;
/// Placements asked of the layout per box; the first clear of hazards wins.
const SITE_TRIES: usize = 6;
/// Days in Found with no site for a bedroom before trees are felled for one.
const FOUND_STUCK_DAYS: u64 = 15;
/// Days before the same room kind is planned again.
const WAIT_DAYS: u64 = 3;
/// Half-width of the box around the core that Dig and Mining look at.
const WINDOW: i32 = 24;
/// Open dig jobs past which Dig and Mining add no more.
const OPEN_DIG_MAX: usize = 16;
/// A level with fewer free wall tiles than this has no room for Layout.
const FREE_MIN: usize = 120;
/// A level with fewer walkable tiles than this is not opened up yet.
const OPEN_MIN: usize = 6;
/// Length of the corridor that opens a new level.
const OPEN_LENGTH: i32 = 6;
/// Length of a tunnel dug for stone.
const TUNNEL_LENGTH: i32 = 4;
/// Stone and block kept in stock, plus one per room still to build.
const STONE_LOW: u32 = 20;
/// Ore and metal kept in stock.
const ORE_LOW: u32 = 10;
/// Tiles a hazard may be from a dig: two tiles of rock stay between.
pub(super) const HAZARD_GAP: i32 = 2;
/// How Layout's advice ends when no room it can build was found.
const NO_ROOM: &str = ", no room found";
/// Benches a colony is given one of each, in this order, before rooms. The
/// forge and smelter only once [`World::bench_wanted`] says there is work
/// and input for them; the forge leads so that a colony short of axes or
/// picks gets its tools before the other benches.
const STARTER_BENCHES: [WorkshopKind; 6] = [
    WorkshopKind::Forge,
    WorkshopKind::Carpenter,
    WorkshopKind::Stonecutter,
    WorkshopKind::Brewery,
    WorkshopKind::Kitchen,
    WorkshopKind::Smelter,
];

const BEDROOM: &str = include_str!("../../../../assets/stamps/bedroom.txt");
const FAMILY_SUITE: &str = include_str!("../../../../assets/stamps/family-suite.txt");
const DINING_HALL: &str = include_str!("../../../../assets/stamps/dining-hall.txt");
const WORKSHOP_BAY: &str = include_str!("../../../../assets/stamps/workshop-bay.txt");
const STORE_ROOM: &str = include_str!("../../../../assets/stamps/store-room.txt");
const HOSPITAL: &str = include_str!("../../../../assets/stamps/hospital.txt");
/// Citizens from which a colony wants a hospital before anyone is hurt.
const HOSPITAL_FROM: usize = 5;

fn stamp(text: &str) -> Stamp {
    Stamp::from_text(text).expect("starter stamps are valid")
}

pub(super) fn advice(label: String, at: Option<Pos>) -> Proposal {
    Proposal {
        label,
        at,
        commands: Vec::new(),
        undo: Vec::new(),
    }
}

pub(super) fn dig(area: Area, select: Select) -> Command {
    Command::Designate {
        area,
        order: DigOrder::new(DigKind::Floor).select(select),
    }
}

pub(super) fn cancel(area: Area) -> Command {
    Command::CancelDesignation { area }
}

/// The part of `a` inside `b`, if `b` is set.
pub(super) fn clip(a: Area, b: Option<Area>) -> Option<Area> {
    let Some(b) = b else {
        return Some(a);
    };
    let min = Pos::new(
        a.min().x.max(b.min().x),
        a.min().y.max(b.min().y),
        a.min().z.max(b.min().z),
    );
    let max = Pos::new(
        a.max().x.min(b.max().x),
        a.max().y.min(b.max().y),
        a.max().z.min(b.max().z),
    );
    (min.x <= max.x && min.y <= max.y && min.z <= max.z).then(|| Area::new(min, max))
}

/// The tiles a stamp placed at `at` takes.
fn block(stamp: &Stamp, at: Pos) -> Area {
    let (w, h, d) = stamp.size();
    Area::new(at.offset(0, 0, 1 - d), at.offset(w - 1, h - 1, 0))
}

pub(super) fn distance(a: Pos, b: Pos) -> i64 {
    let (dx, dy, dz) = (
        i64::from(a.x - b.x),
        i64::from(a.y - b.y),
        i64::from(a.z - b.z) * 8,
    );
    dx * dx + dy * dy + dz * dz
}

/// The tile columns of the window around `core`, clamped to the map.
pub(super) fn window(world: &World, core: Pos) -> impl Iterator<Item = (i32, i32)> {
    let (w, h, _) = world.map.size();
    let (x0, x1) = ((core.x - WINDOW).max(0), (core.x + WINDOW).min(w - 1));
    let (y0, y1) = ((core.y - WINDOW).max(0), (core.y + WINDOW).min(h - 1));
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
}

impl World {
    /// The middle of the colony: the average spot of its citizens, on the
    /// level of the citizen nearest to it.
    pub(super) fn colony_core(&self) -> Option<Pos> {
        let n = self.citizens.iter().count() as i64;
        if n == 0 {
            return None;
        }
        let (sx, sy) = self.citizens.iter().fold((0i64, 0i64), |(x, y), (_, c)| {
            (x + i64::from(c.pos.x), y + i64::from(c.pos.y))
        });
        let mid = Pos::new((sx / n) as i32, (sy / n) as i32, 0);
        self.citizens
            .iter()
            .map(|(_, c)| c.pos)
            .min_by_key(|&p| (distance(Pos::new(p.x, p.y, 0), mid), p))
    }

    /// Whether water, magma, a cavern or the deep floor lies within the
    /// gap of `p`, or `p` itself seeps.
    pub(super) fn near_hazard(&self, p: Pos) -> bool {
        #[cfg(test)]
        hazard::ASKED.with_borrow_mut(|asked| asked.push(p));
        if self.map.get(p).is_none_or(|t| t.aquifer() != Aquifer::None) {
            return true;
        }
        (-1..=1).any(|dz| {
            (-HAZARD_GAP..=HAZARD_GAP).any(|dy| {
                (-HAZARD_GAP..=HAZARD_GAP).any(|dx| {
                    let q = p.offset(dx, dy, dz);
                    self.map.get(q).is_some_and(|t| {
                        t.shape() == Shape::Liquid
                            || material::cavern_layer(t.material()).is_some()
                            || t.material() == material::DEEP_ROCK
                    }) || self.water_depth(q) > 0
                        || self.magma_depth(q) > 0
                })
            })
        })
    }

    /// A tile the auto fort may dig: rock wall nobody marked or built.
    pub(super) fn diggable(&self, p: Pos, t: Tile) -> bool {
        t.shape() == Shape::Wall
            && !t.designated()
            && !t.built()
            && (material::dug(t.material()).is_some()
                || material::kind(t.material()) == material::Kind::Soil)
            && !self.is_manual(p)
            && !self.near_hazard(p)
    }

    fn walkable_at(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| t.walkable())
    }

    /// Whether Layout found no room it could build on its last pass, so
    /// Dig opens new rock for it.
    pub(super) fn layout_stuck(&self) -> bool {
        self.auto_advice()
            .iter()
            .any(|a| a.part == AutoPart::Layout && a.label.ends_with(NO_ROOM))
    }

    /// Whether a room of this kind waits in the pending list or was made
    /// in the last few days.
    fn layout_waiting(&self, kind: &str) -> bool {
        let recent = self.tick.saturating_sub(WAIT_DAYS * DAY_TICKS);
        let named = |label: &str| label.starts_with(kind);
        self.auto_pending()
            .iter()
            .any(|p| p.part == AutoPart::Layout && named(&p.label))
            || self
                .auto_log()
                .any(|d| d.part == AutoPart::Layout && d.tick >= recent && named(&d.label))
    }

    /// Levels with a tile the citizens can walk to in the window around
    /// `core`, with those walkable and the free wall counts, deepest
    /// first. A cavern nobody has dug into is not one of them.
    pub(super) fn levels_near(&self, core: Pos) -> Vec<(i32, usize, usize)> {
        let depth = self.map.size().2;
        let ours: BTreeSet<u32> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| self.reach.region(&self.map, c.pos))
            .collect();
        let mut out = Vec::new();
        for z in 0..depth {
            let (mut walk, mut free) = (0, 0);
            for (x, y) in window(self, core) {
                let p = Pos::new(x, y, z);
                let Some(t) = self.map.get(p) else {
                    continue;
                };
                if t.walkable() {
                    if self
                        .reach
                        .region(&self.map, p)
                        .is_some_and(|r| ours.contains(&r))
                    {
                        walk += 1;
                    }
                } else if t.revealed() && t.shape() == Shape::Wall && !t.designated() {
                    free += 1;
                }
            }
            if walk > 0 {
                out.push((z, walk, free));
            }
        }
        out
    }

    /// Levels the citizens stand on, nearest the core's first.
    pub(super) fn site_levels(&self, core: Pos) -> Vec<i32> {
        let zs: BTreeSet<i32> = self.citizens.iter().map(|(_, c)| c.pos.z).collect();
        let mut zs: Vec<i32> = zs.into_iter().collect();
        zs.sort_by_key(|&z| ((z - core.z).abs(), z));
        zs.truncate(SITE_LEVELS);
        zs
    }

    /// Build pieces a new room may take: the stone, block, ore and wood
    /// in stock that no site waits for. With nothing waiting any room
    /// may go, so a colony short of stock still builds one at a time
    /// and Mining digs for what it takes.
    fn room_budget(&self) -> usize {
        let stock: u32 = [
            material::STONE,
            material::BLOCK,
            material::ORE,
            material::WOOD,
        ]
        .iter()
        .map(|&m| self.stock(m))
        .sum();
        let waiting = self.sites.values().filter(|s| s.short_of_stuff()).count()
            + self.planned_sites.values().map(Vec::len).sum::<usize>();
        if waiting == 0 {
            return usize::MAX;
        }
        (stock as usize).saturating_sub(waiting)
    }

    /// The nearest place for `stamp` the colony has the stuff to build:
    /// boxes around the core grow ring by ring on each level, a spot near
    /// a hazard is passed over, and of the spots a box offers the one with
    /// the fewest walls, floors, roofs and doors to put up wins. Rock dug
    /// out takes nothing, so a room dug in is cheapest. This is the search
    /// of one box (`ring` tiles round the core, on level `z`).
    fn find_in_box(
        &self,
        cfg: &PartCfg,
        core: Pos,
        stamp: &Stamp,
        (r, z): (i32, i32),
    ) -> Option<Placement> {
        let around = Area::new(
            Pos::new(core.x - r, core.y - r, z),
            Pos::new(core.x + r, core.y + r, z),
        );
        let area = around
            .clamped(self.map.size())
            .and_then(|a| clip(a, cfg.area))?;
        let budget = self.room_budget();
        let found = layout::fill_gapped(self, area, stamp, Target::Count(SITE_TRIES));
        let clear = |p: &Placement| {
            let tiles = block(&p.stamp, p.at).positions();
            !tiles
                .chain(p.corridor.iter().copied())
                .any(|q| self.near_hazard(q))
        };
        found
            .into_iter()
            .filter(clear)
            .map(|p| (self.build_pieces(&p), p))
            .filter(|&(n, _)| n <= budget)
            .min_by_key(|(n, _)| *n)
            .map(|(_, p)| p)
    }
}

impl World {
    /// The pieces builders put up for a placement, each taking one unit.
    fn build_pieces(&self, p: &Placement) -> usize {
        let n = self.plan_stamp(&p.stamp, p.at).counts;
        n.walls + n.doors + n.floors + n.roofs
    }
}

/// A room for what the colony is short of: beds, seats, a workshop bay or
/// a store. One room a pass; the other shortfalls are advice.
pub(super) fn plan_layout(world: &World, cfg: &PartCfg) -> Vec<Proposal> {
    plan_rooms(world, cfg, None)
}

/// What a room is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RoomFor {
    Beds,
    Seats,
    Bay,
    Store,
}

impl RoomFor {
    pub const ALL: [RoomFor; 4] = [RoomFor::Beds, RoomFor::Seats, RoomFor::Bay, RoomFor::Store];

    pub fn name(self) -> &'static str {
        match self {
            RoomFor::Beds => "Bedrooms",
            RoomFor::Seats => "Dining halls",
            RoomFor::Bay => "Workshops",
            RoomFor::Store => "Stores",
        }
    }
}

/// [`plan_layout`], or for one shortfall only, as the player's fix asks:
/// that one ignores the wait after a room of the same kind.
pub(super) fn plan_rooms(world: &World, cfg: &PartCfg, only: Option<RoomFor>) -> Vec<Proposal> {
    let Some(mut scan) = RoomScan::begin(world, cfg, only) else {
        return Vec::new();
    };
    loop {
        if let Some(found) = scan.step(world, i64::MAX) {
            return found;
        }
    }
}

/// The search for a site for one room, a box at a time.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct SiteScan {
    room: RoomFor,
    stamp: Stamp,
    why: String,
    levels: Vec<i32>,
    /// The next box: ring `next / levels`, level `next % levels`.
    next: usize,
}

/// A Layout pass worked through over several ticks: the shortfalls it
/// still has to find a site for, and what it has found so far. Spreading
/// it keeps one tick from paying for every box the pass searches.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct RoomScan {
    only: Option<RoomFor>,
    core: Pos,
    wants: VecDeque<(RoomFor, Stamp, String)>,
    out: Vec<Proposal>,
    placed: bool,
    site: Option<SiteScan>,
    pub(super) cfg: PartCfg,
}

impl RoomScan {
    /// A pass over the colony's shortfalls; `None` with no colony.
    pub(super) fn begin(world: &World, cfg: &PartCfg, only: Option<RoomFor>) -> Option<RoomScan> {
        let core = world.colony_core()?;
        let report = world.needs_report();
        let mut wants: Vec<(RoomFor, Stamp, String)> = Vec::new();
        let short = (report.beds.need() + world.spare_beds()).saturating_sub(report.beds.have());
        if short > 0 {
            let text = if short >= 2 { FAMILY_SUITE } else { BEDROOM };
            wants.push((RoomFor::Beds, stamp(text), format!("{short} beds short")));
        }
        // The wounded only rest and heal in a hospital bed; without one they
        // bleed out in a bed or on the floor. Not a fix's room, so only a pass.
        if only.is_none()
            && let Some(why) = world.hospital_wanted()
        {
            wants.push((RoomFor::Beds, stamp(HOSPITAL), why));
        }
        let seats = report.seats.have.unwrap_or(0);
        if seats < report.seats.peak_eaters {
            let short = report.seats.peak_eaters - seats;
            wants.push((
                RoomFor::Seats,
                stamp(DINING_HALL),
                format!("{short} seats short"),
            ));
        }
        if report.workshops.iter().any(|w| w.needs_bay) {
            wants.push((
                RoomFor::Bay,
                stamp(WORKSHOP_BAY),
                "A workshop needs a bay".to_string(),
            ));
        }
        if report.stores.iter().any(|s| s.fill_percent >= 90) {
            wants.push((
                RoomFor::Store,
                stamp(STORE_ROOM),
                "A store is nearly full".to_string(),
            ));
        }
        Some(RoomScan {
            only,
            core,
            wants: wants.into(),
            out: Vec::new(),
            placed: false,
            site: None,
            cfg: cfg.clone(),
        })
    }

    /// Searches boxes until `tiles` of box are spent, then stops; the
    /// proposals once every shortfall has had its search.
    pub(super) fn step(&mut self, world: &World, tiles: i64) -> Option<Vec<Proposal>> {
        let mut spent = 0;
        loop {
            let Some(site) = &mut self.site else {
                let Some((room, stamp, why)) = self.wants.pop_front() else {
                    return Some(self.finish(world));
                };
                if self.only.is_some_and(|o| o != room) {
                    continue;
                }
                if self.only.is_none() && world.layout_waiting(stamp.name()) {
                    continue;
                }
                if self.placed {
                    self.out.push(advice(why, None));
                    continue;
                }
                let levels = world.levels_for(self.core, room);
                self.site = Some(SiteScan {
                    room,
                    stamp,
                    why,
                    levels,
                    next: 0,
                });
                continue;
            };
            let boxes = site.levels.len() * RINGS.len();
            if site.next >= boxes {
                let why = format!("{}{NO_ROOM}", site.why);
                self.out.push(advice(why, None));
                self.site = None;
                continue;
            }
            let r = RINGS[site.next / site.levels.len()];
            let cost = i64::from(2 * r + 1).pow(2);
            if spent > 0 && spent + cost > tiles {
                return None;
            }
            spent += cost;
            let z = site.levels[site.next % site.levels.len()];
            site.next += 1;
            if let Some(found) = world.find_in_box(&self.cfg, self.core, &site.stamp, (r, z)) {
                self.placed = true;
                self.out
                    .push(layout_proposal(&site.stamp, &site.why, found));
                self.site = None;
            }
        }
    }

    fn finish(&mut self, world: &World) -> Vec<Proposal> {
        let (core, only, cfg) = (self.core, self.only, &self.cfg);
        let (placed, mut out) = (self.placed, std::mem::take(&mut self.out));
        // Found waits on bedrooms, and a forest leaves no clear ground for
        // one until trees are felled.
        if !placed
            && world.auto_phase() == super::autodirector::Phase::Found
            && world.tick.saturating_sub(world.auto_phase_since()) >= FOUND_STUCK_DAYS * DAY_TICKS
            && only.is_none_or(|o| o == RoomFor::Beds)
            && out.iter().any(|p| {
                p.commands.is_empty() && p.label.ends_with(NO_ROOM) && p.label.contains("bed")
            })
            && let Some(felling) = world.clear_for_bedroom(core)
        {
            out.push(felling);
        }
        // After the rooms, so a day's one room goes to beds first.
        if only.is_none_or(|o| o == RoomFor::Bay)
            && let Some(bench) = world.starter_bench(cfg, core)
        {
            out.push(bench);
        }
        out
    }
}

impl World {
    /// Marks the trees on the nearest bare ground big enough for a bedroom
    /// when standing trees are what leaves no site, so the loggers clear
    /// it. Waits while some tree is still marked.
    fn clear_for_bedroom(&self, core: Pos) -> Option<Proposal> {
        if self.trees.values().any(|t| t.marked) {
            return None;
        }
        let stamp = stamp(BEDROOM);
        let (w, h, _) = stamp.size();
        let m = stamp.margin();
        let ours: BTreeSet<u32> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| self.reach.region(&self.map, c.pos))
            .collect();
        let mut best: Option<(usize, i64, Vec<Pos>)> = None;
        let origin = (core.x - WINDOW, core.y - WINDOW);
        // The window, and as far past it as a box reaches.
        let side = 2 * WINDOW + w.max(h) + 2 * m;
        for z in self.levels_for(core, RoomFor::Beds) {
            // A box with no tree is never felled for.
            if !self.trees.keys().any(|t| t.z == z) {
                continue;
            }
            // Boxes overlap, so each tile's answer is worked out once:
            // whether it holds a tree, or `None` where no bedroom may go.
            let mut seen = vec![None; (side * side) as usize];
            let mut ground_at = |tx: i32, ty: i32| {
                *seen[((ty - origin.1) * side + tx - origin.0) as usize].get_or_insert_with(|| {
                    let p = Pos::new(tx, ty, z);
                    #[cfg(test)]
                    felling::ASKED.with_borrow_mut(|asked| asked.push(p));
                    let ground = self.map.get(p).is_some_and(|t| t.shape() == Shape::Floor)
                        && self
                            .reach
                            .region(&self.map, p)
                            .is_some_and(|r| ours.contains(&r));
                    let tree = self.trees.contains_key(&p);
                    let free = if tree {
                        !self.is_manual(p)
                    } else {
                        ground && self.tile_free(p)
                    };
                    (ground && free).then_some(tree)
                })
            };
            for (x, y) in window(self, core) {
                for (bw, bh) in [(w + 2 * m, h + 2 * m), (h + 2 * m, w + 2 * m)] {
                    let mut trees = Vec::new();
                    let bare = (x..x + bw).all(|tx| {
                        (y..y + bh).all(|ty| {
                            let tree = ground_at(tx, ty);
                            if tree == Some(true) {
                                trees.push(Pos::new(tx, ty, z));
                            }
                            tree.is_some()
                        })
                    });
                    if !bare || trees.is_empty() {
                        continue;
                    }
                    let key = (trees.len(), distance(Pos::new(x, y, z), core));
                    if best.as_ref().is_none_or(|b| key < (b.0, b.1)) {
                        best = Some((key.0, key.1, trees));
                    }
                }
            }
        }
        let (_, _, trees) = best?;
        let mark = |on: bool| -> Vec<Command> {
            trees
                .iter()
                .map(|&p| Command::MarkTrees {
                    area: Area::single(p),
                    on,
                })
                .collect()
        };
        Some(Proposal {
            label: format!("Fell {} trees where a bedroom would go", trees.len()),
            at: Some(trees[0]),
            commands: mark(true),
            undo: mark(false),
        })
    }

    /// Why the colony wants a hospital, if it has no hospital zone yet and
    /// someone needs care or it has [`HOSPITAL_FROM`] citizens.
    fn hospital_wanted(&self) -> Option<String> {
        if self
            .zones
            .iter()
            .any(|(_, z)| z.kind == crate::ZoneKind::Hospital)
        {
            return None;
        }
        let hurt = self
            .citizens
            .iter()
            .filter(|(_, c)| c.body.needs_care())
            .count();
        if hurt > 0 {
            Some(format!("{hurt} hurt and no hospital"))
        } else if self.citizens.len() >= HOSPITAL_FROM {
            Some("No hospital for the wounded".to_string())
        } else {
            None
        }
    }

    /// Whether a starter bench is worth building now. The forge waits for
    /// picks or axes to run short with metal or ore to make them from, and
    /// the smelter for ore with a forge to feed.
    fn bench_wanted(&self, kind: WorkshopKind) -> bool {
        match kind {
            WorkshopKind::Forge => {
                !super::autoplan_ops::tools_short(self).is_empty()
                    && self.stock(material::METAL) + self.stock(material::ORE) > 0
            }
            WorkshopKind::Smelter => {
                self.stock(material::ORE) > 0
                    && self.stock(material::METAL) < ORE_LOW
                    && self.has_bench(WorkshopKind::Forge)
            }
            _ => true,
        }
    }

    /// Whether the colony has a `kind` bench, built or planned.
    pub(super) fn has_bench(&self, kind: WorkshopKind) -> bool {
        let piece = Piece::Furniture(Furniture::Workshop(kind));
        self.workshops.values().any(|w| w.kind == kind)
            || self.sites.values().any(|s| s.piece == piece)
            || self.planned_sites.values().any(|v| v.contains(&piece))
    }

    /// The first starter bench the colony lacks.
    fn starter_bench(&self, cfg: &PartCfg, core: Pos) -> Option<Proposal> {
        let kind = STARTER_BENCHES
            .into_iter()
            .find(|&k| !self.has_bench(k) && self.bench_wanted(k))?;
        self.new_bench((AutoPart::Layout, cfg), core, kind)
    }

    /// A `kind` bench on the bare floor nearest the core with its whole
    /// footprint free and clear of hazards.
    pub(super) fn new_bench(
        &self,
        (part, cfg): (AutoPart, &PartCfg),
        core: Pos,
        kind: WorkshopKind,
    ) -> Option<Proposal> {
        let name = format!("{kind:?} workshop");
        if self.did_lately(part, &name, WAIT_DAYS) {
            return None;
        }
        // Footprints overlap, so each tile's answer is worked out once.
        let ground = std::cell::RefCell::new(HashMap::new());
        let good = |q: Pos| {
            *ground
                .borrow_mut()
                .entry(q)
                .or_insert_with(|| self.floor_is_free(q, false) && !self.near_hazard(q))
        };
        let fits = |at: Pos| {
            let foot = kind.footprint(at);
            cfg.area.is_none_or(|a| foot.iter().all(|&q| a.contains(q)))
                && foot.iter().all(|&q| good(q))
                && self.bench_misfit(at, kind).is_none()
        };
        let mut spots: Vec<Pos> = self
            .site_levels(core)
            .into_iter()
            .flat_map(|z| window(self, core).map(move |(x, y)| Pos::new(x, y, z)))
            .collect();
        spots.sort_by_key(|&at| (distance(at, core), at));
        let at = spots.into_iter().find(|&at| fits(at));
        let Some(at) = at else {
            return Some(advice(format!("{name}: no room for a bench"), None));
        };
        let foot = kind.footprint(at);
        let area = Area::new(foot[0], foot[foot.len() - 1]);
        Some(Proposal {
            label: format!("{name}: the colony has none"),
            at: Some(at),
            commands: vec![Command::PlanFurniture {
                area: Area::single(at),
                furniture: Furniture::Workshop(kind),
            }],
            undo: vec![cancel(area)],
        })
    }
}

fn layout_proposal(stamp: &Stamp, why: &str, site: Placement) -> Proposal {
    let mut commands: Vec<Command> = site
        .corridor
        .iter()
        .map(|&p| dig(Area::single(p), Select::All))
        .collect();
    commands.push(Command::PlaceStamp {
        stamp: site.stamp.clone(),
        at: site.at,
        priority: Priority::DEFAULT,
        blueprint: false,
        owner: None,
        material: None,
    });
    let mut undo: Vec<Command> = site
        .corridor
        .iter()
        .map(|&p| cancel(Area::single(p)))
        .collect();
    undo.push(cancel(block(&site.stamp, site.at)));
    Proposal {
        label: format!("{}: {why}", stamp.name()),
        at: Some(site.at),
        commands,
        undo,
    }
}

/// Stairs to a new level, or a corridor to open one, when no level has
/// room left for Layout. Stops two tiles off water, magma and caverns.
pub(super) fn plan_dig(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let Some(core) = world.colony_core() else {
        return Vec::new();
    };
    if world.open_jobs() >= OPEN_DIG_MAX || !world.stairwells().is_empty() {
        return Vec::new();
    }
    let levels = world.levels_near(core);
    let deep_wanted = levels
        .first()
        .is_some_and(|&(z, _, _)| world.wants_depth(z));
    let roomy = levels.iter().any(|&(_, _, free)| free >= FREE_MIN);
    if !deep_wanted && !world.layout_stuck() && roomy {
        return Vec::new();
    }
    if let Some(&(z, _, _)) = levels.iter().find(|&&(_, walk, _)| walk < OPEN_MIN) {
        return open_level(world, core, z);
    }
    let Some(&(deepest, _, _)) = levels.first() else {
        return Vec::new();
    };
    stairs_down(world, core, deepest)
}

fn open_level(world: &World, core: Pos, z: i32) -> Vec<Proposal> {
    let Some(start) = nearest_walkable(world, core, z) else {
        return Vec::new();
    };
    let tunnel = [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .find_map(|(dx, dy)| {
            let line = tunnel_from(world, start, dx, dy, OPEN_LENGTH)?;
            (line.len() as i32 == OPEN_LENGTH).then_some(line)
        });
    match tunnel {
        Some(line) => {
            let area = Area::new(line[0], line[line.len() - 1]);
            vec![Proposal {
                label: format!("Open level {z} with a corridor"),
                at: Some(start),
                commands: vec![dig(area, Select::All)],
                undo: vec![cancel(area)],
            }]
        }
        None => vec![advice(
            format!("Level {z} cannot be opened safely"),
            Some(start),
        )],
    }
}

/// Up to `length` diggable tiles in a line from beside `from`, stepping
/// by (dx, dy), stopping at the first that is not diggable.
fn tunnel_from(world: &World, from: Pos, dx: i32, dy: i32, length: i32) -> Option<Vec<Pos>> {
    let line: Vec<Pos> = (1..=length)
        .map(|k| from.offset(dx * k, dy * k, 0))
        .take_while(|&p| world.map.get(p).is_some_and(|t| world.diggable(p, t)))
        .collect();
    (!line.is_empty()).then_some(line)
}

fn nearest_walkable(world: &World, core: Pos, z: i32) -> Option<Pos> {
    window(world, core)
        .map(|(x, y)| Pos::new(x, y, z))
        .filter(|&p| world.walkable_at(p) && !world.is_manual(p))
        .min_by_key(|&p| (distance(p, core), p))
}

fn stairs_down(world: &World, core: Pos, deepest: i32) -> Vec<Proposal> {
    let Some(top) = shaft_top(world, core, deepest) else {
        return Vec::new();
    };
    let below = top.down();
    if world.map.get(below).is_none() {
        return Vec::new();
    }
    if world.near_hazard(below) {
        let text = format!("Dig stopped: water or a cavern is near level {}", below.z);
        return vec![advice(text, Some(top))];
    }
    let area = Area::new(below, top);
    vec![Proposal {
        label: format!("Stairs down to level {}", below.z),
        at: Some(top),
        commands: vec![Command::PlanStairwell { area }],
        undo: vec![cancel(area)],
    }]
}

/// The stair on the deepest level to extend, else the bare floor tile
/// there nearest the core.
fn shaft_top(world: &World, core: Pos, z: i32) -> Option<Pos> {
    window(world, core)
        .map(|(x, y)| Pos::new(x, y, z))
        .filter_map(|p| {
            let shape = world.map.get(p)?.shape();
            let bare = shape == Shape::Floor
                && !world.furniture.contains_key(&p)
                && !world.sites.contains_key(&p)
                && !world.planned_sites.contains_key(&p)
                && world.zone_at(p).is_none()
                && !world.stockpile.contains(&p)
                && !world.farms.contains_key(&p);
            let usable = (shape == Shape::Stair || bare) && !world.is_manual(p);
            usable.then_some(((shape != Shape::Stair, distance(p, core)), p))
        })
        .min()
        .map(|(_, p)| p)
}

/// Digs along known veins when ore is low, and a tunnel through stone
/// when stone is, nearest the core first. Only revealed tiles; the hazard
/// gap holds. Says so when ore is low and no vein is known.
pub(super) fn plan_mining(world: &World, cfg: &PartCfg) -> Vec<Proposal> {
    let Some(core) = world.colony_core() else {
        return Vec::new();
    };
    if world.open_jobs() >= OPEN_DIG_MAX {
        return Vec::new();
    }
    let demand = (world.sites.len() + world.planned_sites.len()) as u32;
    let stone = world.stock(material::STONE) + world.stock(material::BLOCK);
    let low_stone = stone < STONE_LOW + demand;
    let low_ore = world.stock(material::ORE) + world.stock(material::METAL) < ORE_LOW;
    let near = mining_candidates(world, cfg, core);
    let mut out = Vec::new();
    if low_ore {
        let mut chosen: Vec<Pos> = Vec::new();
        for &p in near
            .iter()
            .filter(|&&p| is_kind(world, p, material::Kind::Ore))
        {
            if chosen.iter().all(|&c| distance(c, p) > 9) {
                chosen.push(p);
                out.push(Proposal {
                    label: "Dig along an ore vein".to_string(),
                    at: Some(p),
                    commands: vec![dig(Area::single(p), Select::Vein)],
                    undo: vec![cancel(Area::single(p))],
                });
            }
        }
        if chosen.is_empty() {
            out.push(advice(
                "Ore is low and no ore vein is known".to_string(),
                None,
            ));
        }
    }
    if low_stone && let Some(tunnel) = stone_tunnel(world, &near) {
        let area = Area::new(tunnel[0], tunnel[tunnel.len() - 1]);
        out.push(Proposal {
            label: "Tunnel for stone".to_string(),
            at: Some(tunnel[0]),
            commands: vec![dig(area, Select::All)],
            undo: vec![cancel(area)],
        });
    }
    out
}

fn is_kind(world: &World, p: Pos, kind: material::Kind) -> bool {
    world
        .map
        .get(p)
        .is_some_and(|t| material::kind(t.material()) == kind)
}

/// Revealed diggable tiles beside open ground within the window, on the
/// levels the colony walks, nearest first.
fn mining_candidates(world: &World, cfg: &PartCfg, core: Pos) -> Vec<Pos> {
    let mut out: Vec<Pos> = Vec::new();
    for (z, _, _) in world.levels_near(core) {
        for (x, y) in window(world, core) {
            let p = Pos::new(x, y, z);
            let Some(t) = world.map.get(p) else {
                continue;
            };
            let inside = cfg.area.is_none_or(|a| a.contains(p));
            // `diggable` looks over every tile round `p` for hazards, so
            // the four neighbours are asked first.
            if inside && t.revealed() && open_side(world, p).is_some() && world.diggable(p, t) {
                out.push(p);
            }
        }
    }
    out.sort_by_key(|&p| (distance(p, core), p));
    out
}

/// The step from `p` to a walkable neighbour on its level, if one.
pub(super) fn open_side(world: &World, p: Pos) -> Option<(i32, i32)> {
    [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .find(|&(dx, dy)| world.walkable_at(p.offset(dx, dy, 0)))
}

fn stone_tunnel(world: &World, near: &[Pos]) -> Option<Vec<Pos>> {
    near.iter()
        .filter(|&&p| is_kind(world, p, material::Kind::Stone))
        .find_map(|&p| {
            let (dx, dy) = open_side(world, p)?;
            let mut line = vec![p];
            line.extend(tunnel_from(world, p, -dx, -dy, TUNNEL_LENGTH - 1).unwrap_or_default());
            Some(line)
        })
}

/// Records the tiles `clear_for_bedroom` worked out.
#[cfg(test)]
mod felling {
    use crate::Pos;
    use std::cell::RefCell;

    thread_local! {
        pub static ASKED: RefCell<Vec<Pos>> = const { RefCell::new(Vec::new()) };
    }
}

/// Records the tiles `near_hazard` looked round.
#[cfg(test)]
mod hazard {
    use crate::Pos;
    use std::cell::RefCell;

    thread_local! {
        pub static ASKED: RefCell<Vec<Pos>> = const { RefCell::new(Vec::new()) };
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{Z, citizen, hall};
    use super::*;

    /// The rock walls of the hall's long side, beside its floor.
    fn side_wall() -> impl Iterator<Item = Pos> {
        (0..40).map(|x| Pos::new(x, 16, Z))
    }

    #[test]
    fn mining_tunnels_rock_but_not_a_wall_builders_put_up() {
        let mut w = hall();
        citizen(&mut w, 20, 14);
        let cfg = PartCfg::new(AutoPart::Mining);
        let tunnel = |w: &World| {
            plan_mining(w, &cfg)
                .into_iter()
                .find(|p| p.label == "Tunnel for stone")
        };
        let rock = tunnel(&w).expect("rock to tunnel").at.expect("placed");
        assert_eq!(rock.y, 16);
        for p in side_wall() {
            let t = w.map.get(p).expect("inside");
            w.map.set(p, t.with_built(true));
        }
        let x_wall = (0..16).map(|y| Pos::new(40, y, Z));
        for p in x_wall {
            let t = w.map.get(p).expect("inside");
            w.map.set(p, t.with_built(true));
        }
        assert_eq!(tunnel(&w), None, "only built walls are left");
    }

    #[test]
    fn mining_looks_for_hazards_only_beside_open_ground() {
        let mut w = hall();
        citizen(&mut w, 20, 14);
        let core = w.colony_core().expect("citizens");
        hazard::ASKED.take();
        let near = mining_candidates(&w, &PartCfg::new(AutoPart::Mining), core);
        let asked = hazard::ASKED.take();
        assert!(!near.is_empty());
        assert!(near.iter().all(|p| asked.contains(p)));
        assert!(asked.iter().all(|&p| open_side(&w, p).is_some()));
    }

    #[test]
    fn soil_is_dug_like_rock_though_it_gives_nothing() {
        let w = hall();
        let p = Pos::new(20, 16, Z);
        let soil = Tile::new(material::SOIL, Shape::Wall).with_revealed(true);
        assert!(w.diggable(p, soil));
        assert!(!w.diggable(p, soil.with_built(true)));
        assert!(!w.diggable(p, Tile::new(material::SOIL, Shape::Floor)));
    }

    fn forest(w: &mut World) {
        for z in [Z, Z + 1] {
            for y in 0..16 {
                for x in 0..40 {
                    w.trees.insert(
                        Pos::new(x, y, z),
                        crate::world::trees::Tree {
                            growth: crate::GROWN_AT,
                            marked: false,
                            feller: None,
                        },
                    );
                }
            }
        }
    }

    fn felled(w: &World) -> Option<Proposal> {
        plan_layout(w, &PartCfg::new(AutoPart::Layout))
            .into_iter()
            .find(|p| p.label.starts_with("Fell"))
    }

    #[test]
    fn a_forest_with_no_bedroom_site_gets_trees_marked_once_found_has_waited() {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        forest(&mut w);
        w.tick = (FOUND_STUCK_DAYS - 1) * DAY_TICKS;
        assert!(felled(&w).is_none(), "not stuck for long enough yet");
        w.tick = FOUND_STUCK_DAYS * DAY_TICKS;
        let fell = felled(&w).expect("trees to fell for a bedroom");
        assert!(!fell.commands.is_empty());
        assert!(
            fell.commands
                .iter()
                .all(|c| matches!(c, Command::MarkTrees { on: true, .. }))
        );
        for c in &fell.commands {
            w.apply(c.clone());
        }
        assert!(felled(&w).is_none(), "waits while those trees stand");
    }

    #[test]
    fn felling_for_a_bedroom_asks_about_each_tile_once_across_overlapping_boxes() {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        forest(&mut w);
        let core = w.colony_core().expect("a colony");
        felling::ASKED.take();
        w.clear_for_bedroom(core).expect("trees to fell");
        let asked = felling::ASKED.take();
        let tiles: BTreeSet<Pos> = asked.iter().copied().collect();
        assert!(!asked.is_empty());
        assert_eq!(asked.len(), tiles.len());
    }

    #[test]
    fn a_tree_on_ground_the_player_edited_is_not_marked() {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        forest(&mut w);
        let core = w.colony_core().expect("a colony");
        let first = w.clear_for_bedroom(core).expect("trees to fell");
        let kept = first.at.expect("a tree");
        w.note_manual(&Command::Designate {
            area: Area::single(kept),
            order: crate::DigOrder::new(DigKind::Floor),
        });
        let next = w.clear_for_bedroom(core).expect("other trees to fell");
        let marks =
            |c: &Command| matches!(c, Command::MarkTrees { area, .. } if area.contains(kept));
        assert!(!next.commands.iter().any(marks));
    }

    #[test]
    fn a_level_with_no_tree_is_not_searched_for_trees_to_fell() {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        let core = w.colony_core().expect("a colony");
        felling::ASKED.take();
        assert!(w.clear_for_bedroom(core).is_none());
        assert_eq!(felling::ASKED.take(), Vec::new());
    }

    /// The trees `clear_for_bedroom` should pick, checking every tile of
    /// every box afresh.
    fn fewest_trees(w: &World, core: Pos) -> Option<Vec<Pos>> {
        let (bw, bh, _) = stamp(BEDROOM).size();
        let m = stamp(BEDROOM).margin();
        let ours: BTreeSet<u32> = w
            .citizens
            .iter()
            .filter_map(|(_, c)| w.reach.region(&w.map, c.pos))
            .collect();
        let mut best: Option<((usize, i64), Vec<Pos>)> = None;
        for z in w.levels_for(core, RoomFor::Beds) {
            for (x, y) in window(w, core) {
                for (bw, bh) in [(bw + 2 * m, bh + 2 * m), (bh + 2 * m, bw + 2 * m)] {
                    let tiles: Vec<Pos> = (x..x + bw)
                        .flat_map(|tx| (y..y + bh).map(move |ty| Pos::new(tx, ty, z)))
                        .collect();
                    let bare = tiles.iter().all(|&p| {
                        w.map.get(p).is_some_and(|t| t.shape() == Shape::Floor)
                            && w.reach.region(&w.map, p).is_some_and(|r| ours.contains(&r))
                            && if w.trees.contains_key(&p) {
                                !w.is_manual(p)
                            } else {
                                w.tile_free(p)
                            }
                    });
                    let trees: Vec<Pos> = tiles
                        .into_iter()
                        .filter(|p| w.trees.contains_key(p))
                        .collect();
                    if !bare || trees.is_empty() {
                        continue;
                    }
                    let key = (trees.len(), distance(Pos::new(x, y, z), core));
                    if best.as_ref().is_none_or(|b| key < b.0) {
                        best = Some((key, trees));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    #[test]
    fn felling_looks_across_the_whole_window_on_a_wide_map() {
        const SURFACE: i32 = 10;
        let mut map = crate::Map::layered(6, 6, 1, SURFACE, &mut crate::Rng::new(3));
        let mid = Pos::new(50, 50, SURFACE);
        map.reveal_from([mid]);
        let mut w = World::new(map);
        w.apply(Command::SpawnCitizen { at: mid });
        let tree = crate::world::trees::Tree {
            growth: crate::GROWN_AT,
            marked: false,
            feller: None,
        };
        w.trees.insert(mid.offset(8, 3, 0), tree);
        let core = w.colony_core().expect("a colony");
        let want = fewest_trees(&w, core).expect("a box round the tree");
        assert!(w.clear_for_bedroom(core).is_some());
        assert_eq!(want, vec![mid.offset(8, 3, 0)]);
    }

    #[test]
    fn no_bedroom_is_cleared_on_ground_no_citizen_can_reach() {
        let mut w = hall();
        for y in 0..16 {
            let wall = crate::Tile::new(crate::material::STONE, Shape::Wall);
            w.map.set(Pos::new(20, y, Z), wall);
        }
        w.reach.rebuild(&w.map);
        citizen(&mut w, 2, 2);
        let tree = crate::world::trees::Tree {
            growth: crate::GROWN_AT,
            marked: false,
            feller: None,
        };
        w.trees.insert(Pos::new(30, 8, Z), tree);
        let core = w.colony_core().expect("a colony");
        assert!(w.clear_for_bedroom(core).is_none());
    }

    #[test]
    fn felling_picks_the_same_trees_as_checking_every_box_afresh() {
        let mut found = 0;
        for seed in 0..40u64 {
            let mut rng = crate::Rng::mixed(seed);
            let mut w = hall();
            citizen(&mut w, 2 + rng.range_i32(0, 30), 1 + rng.range_i32(0, 12));
            let tree = crate::world::trees::Tree {
                growth: crate::GROWN_AT,
                marked: false,
                feller: None,
            };
            let thick = rng.range_i32(2, 40);
            for y in 0..16 {
                for x in 0..40 {
                    let p = Pos::new(x, y, Z);
                    let roll = rng.range_i32(0, 200);
                    if roll < thick {
                        w.trees.insert(p, tree);
                    } else if roll >= 198 {
                        w.stockpile.insert(p);
                    }
                }
            }
            // Ground the player edited by hand keeps its trees.
            let at = Pos::new(rng.range_i32(0, 30), rng.range_i32(0, 10), Z);
            w.note_manual(&Command::Designate {
                area: Area::new(at, at.offset(9, 5, 0)),
                order: crate::DigOrder::new(DigKind::Floor),
            });
            assert!(w.is_manual(at));
            let core = w.colony_core().expect("a colony");
            let got = w.clear_for_bedroom(core).map(|p| {
                p.commands
                    .iter()
                    .map(|c| match c {
                        Command::MarkTrees { area, on: true } => area.positions().next().unwrap(),
                        other => panic!("{other:?}"),
                    })
                    .collect::<Vec<_>>()
            });
            let want = fewest_trees(&w, core);
            found += usize::from(want.is_some());
            assert_eq!(got, want, "seed {seed}");
        }
        assert!(found > 10, "{found} layouts had a box to clear");
    }

    #[test]
    fn felling_for_a_bedroom_is_only_for_found_and_a_blocked_site() {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        w.tick = FOUND_STUCK_DAYS * DAY_TICKS;
        assert!(felled(&w).is_none(), "bare ground has a site");
        forest(&mut w);
        w.set_auto_phase_for_tests(super::super::autodirector::Phase::Settle);
        assert!(felled(&w).is_none(), "only Found waits on a first bedroom");
    }

    /// A forest hides every site, so the whole search runs and fails.
    fn no_site_world() -> World {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        forest(&mut w);
        w
    }

    #[test]
    fn a_pass_stepped_a_few_boxes_at_a_time_finds_what_the_whole_pass_does() {
        let w = no_site_world();
        let cfg = PartCfg::new(AutoPart::Layout);
        let whole = plan_layout(&w, &cfg);
        assert!(whole.iter().any(|p| p.label.ends_with(NO_ROOM)));
        let mut scan = RoomScan::begin(&w, &cfg, None).expect("a colony");
        let mut steps = 1;
        let stepped = loop {
            if let Some(found) = scan.step(&w, 4000) {
                break found;
            }
            steps += 1;
            // Two steps when this was written.
            assert!(steps < 100, "the scan never finished");
        };
        assert!(steps > 1, "a failing search takes more than one tick");
        assert_eq!(stepped, whole);
    }

    #[test]
    fn a_step_always_scans_a_box_even_when_it_is_over_the_tile_budget() {
        let w = no_site_world();
        let mut scan = RoomScan::begin(&w, &PartCfg::new(AutoPart::Layout), None).unwrap();
        let mut steps = 0;
        while scan.step(&w, 1).is_none() {
            steps += 1;
            assert!(steps < 1000, "each step must make progress");
        }
        assert!(steps + 1 >= RINGS.len(), "one box a step");
    }

    #[test]
    fn a_step_scans_boxes_while_their_tiles_sum_to_the_budget_and_no_more() {
        let w = no_site_world();
        let cfg = PartCfg::new(AutoPart::Layout);
        let boxes_after = |tiles: i64| {
            let mut scan = RoomScan::begin(&w, &cfg, None).unwrap();
            assert!(scan.step(&w, tiles).is_none());
            let site = scan.site.expect("still searching");
            (site.next, site.levels.len())
        };
        let levels = boxes_after(1).1;
        let cost = |i: usize| i64::from(2 * RINGS[i / levels] + 1).pow(2);
        let first_two = cost(0) + cost(1);
        assert_eq!(
            boxes_after(first_two).0,
            2,
            "boxes that just fit are scanned"
        );
        assert_eq!(boxes_after(first_two + cost(2) - 1).0, 2, "the sum counts");
    }

    #[test]
    fn the_layout_pass_runs_over_ticks_and_posts_its_advice_when_done() {
        let mut w = no_site_world();
        w.apply(Command::SetAutoLevel {
            part: AutoPart::Layout,
            level: 1,
        });
        w.tick = DAY_TICKS + 20;
        w.run_auto_fort();
        assert!(w.autofort.layout_scan.is_some(), "not all in one tick");
        assert!(!w.layout_stuck(), "advice waits for the whole pass");
        let mut ticks = 1;
        while w.autofort.layout_scan.is_some() {
            w.tick += 1;
            w.run_auto_fort();
            ticks += 1;
            assert!(ticks < 40, "done before Dig's tick");
        }
        assert!(w.layout_stuck(), "the pass found no room");
    }

    fn area(a: (i32, i32, i32), b: (i32, i32, i32)) -> Area {
        Area::new(Pos::new(a.0, a.1, a.2), Pos::new(b.0, b.1, b.2))
    }

    #[test]
    fn clip_keeps_what_lies_inside_the_limit_and_nothing_if_it_misses() {
        let a = area((0, 0, 0), (10, 10, 10));
        assert_eq!(clip(a, None), Some(a));
        let inside = area((3, 4, 5), (20, 20, 20));
        assert_eq!(clip(a, Some(inside)), Some(area((3, 4, 5), (10, 10, 10))));
        let below = area((-5, -6, -7), (6, 7, 8));
        assert_eq!(clip(a, Some(below)), Some(area((0, 0, 0), (6, 7, 8))));
        assert_eq!(
            clip(a, Some(area((10, 10, 10), (12, 12, 12)))).map(Area::min),
            Some(Pos::new(10, 10, 10))
        );
        assert_eq!(clip(a, Some(area((11, 0, 0), (12, 10, 10)))), None, "x");
        assert_eq!(clip(a, Some(area((0, 11, 0), (10, 12, 10)))), None, "y");
        assert_eq!(clip(a, Some(area((0, 0, 11), (10, 10, 12)))), None, "z");
        assert_eq!(clip(a, Some(area((-3, 0, 0), (-1, 10, 10)))), None, "-x");
        assert_eq!(clip(a, Some(area((0, -3, 0), (10, -1, 10)))), None, "-y");
        assert_eq!(clip(a, Some(area((0, 0, -3), (10, 10, -1)))), None, "-z");
    }

    #[test]
    fn a_stamp_takes_the_box_from_its_anchor_down_and_across() {
        let stamp = Stamp::from_text("stamp Room\nlevel 0\nmm.\nMMs\nlevel -1\n..u\n").unwrap();
        assert_eq!(stamp.size(), (3, 2, 2));
        let at = Pos::new(10, 8, Z);
        assert_eq!(block(&stamp, at), area((10, 8, Z - 1), (12, 9, Z)));
    }

    #[test]
    fn distance_is_squared_with_a_level_counting_eight_tiles() {
        let o = Pos::new(0, 0, 0);
        assert_eq!(distance(o, o), 0);
        assert_eq!(distance(Pos::new(3, 4, 0), o), 25);
        assert_eq!(distance(o, Pos::new(3, 4, 0)), 25);
        assert_eq!(distance(Pos::new(0, 0, 1), o), 64);
        let (a, b) = (Pos::new(1, 2, 3), Pos::new(4, 6, 8));
        assert_eq!(distance(a, b), 9 + 16 + 40 * 40);
        assert_eq!(distance(b, a), distance(a, b));
        assert_eq!(
            distance(Pos::new(5, 7, 9), Pos::new(2, 3, 4)),
            9 + 16 + 1600
        );
    }

    #[test]
    fn the_window_is_cut_off_at_the_map_edge() {
        let w = hall();
        let (mw, mh, _) = w.map.size();
        let bounds = |core: Pos| {
            let cols: Vec<(i32, i32)> = window(&w, core).collect();
            let xs = cols.iter().map(|c| c.0);
            let ys = cols.iter().map(|c| c.1);
            (
                (xs.clone().min().unwrap(), xs.max().unwrap()),
                (ys.clone().min().unwrap(), ys.max().unwrap()),
                cols.len() as i32,
            )
        };
        let mid = Pos::new(30, 31, Z);
        assert_eq!(bounds(mid), ((6, 54), (7, 55), 49 * 49));
        assert_eq!(bounds(Pos::new(2, 3, Z)), ((0, 26), (0, 27), 27 * 28));
        let far = Pos::new(mw - 3, mh - 2, Z);
        let (x0, y0) = (mw - 3 - WINDOW, mh - 2 - WINDOW);
        assert_eq!(
            bounds(far),
            ((x0, mw - 1), (y0, mh - 1), (mw - x0) * (mh - y0))
        );
    }

    #[test]
    fn the_colony_core_is_the_citizen_nearest_the_average_spot() {
        let core = |spots: [(i32, i32); 3]| {
            let mut w = hall();
            for (x, y) in spots {
                citizen(&mut w, x, y);
            }
            w.colony_core().map(|p| (p.x, p.y))
        };
        assert_eq!(core([(0, 10), (20, 10), (2, 10)]), Some((2, 10)), "x");
        assert_eq!(core([(10, 0), (10, 15), (10, 2)]), Some((10, 2)), "y");
        assert_eq!(hall().colony_core(), None);
    }

    #[test]
    fn a_colony_short_of_axes_with_metal_builds_its_forge_before_other_benches() {
        let mut w = hall();
        for x in 2..9 {
            citizen(&mut w, x, 8);
        }
        for _ in 0..4 {
            w.make_item(
                Pos::new(3, 8, Z),
                crate::ItemKind::Axe,
                material::METAL,
                0,
                None,
            );
        }
        let core = w.colony_core().expect("citizens");
        let cfg = PartCfg::new(AutoPart::Layout);
        let first = |w: &World| w.starter_bench(&cfg, core).expect("a bench").label;
        assert!(first(&w).starts_with("Carpenter"), "no metal, no forge yet");
        w.add_goods(Pos::new(5, 8, Z), material::METAL, 10);
        assert!(first(&w).starts_with("Forge"), "{}", first(&w));
    }

    fn wants(w: &World, only: Option<RoomFor>) -> Vec<(RoomFor, String)> {
        let scan = RoomScan::begin(w, &PartCfg::new(AutoPart::Layout), only).expect("a colony");
        scan.wants.into_iter().map(|(r, _, why)| (r, why)).collect()
    }

    fn dorm(w: &mut World, beds: i32) {
        for x in 0..beds {
            w.furniture.insert(Pos::new(x, 3, Z), Furniture::Bed);
        }
        w.apply(Command::SetZone {
            area: Area::new(Pos::new(0, 3, Z), Pos::new(beds - 1, 3, Z)),
            zone: Some(crate::ZoneKind::Dormitory),
        });
    }

    #[test]
    fn a_pass_asks_for_bedrooms_for_the_people_and_the_spare_beds_less_what_stands() {
        let mut w = hall();
        for x in [2, 4, 6] {
            citizen(&mut w, x, 1);
        }
        let report = w.needs_report();
        let (need, spare) = (report.beds.need(), w.spare_beds());
        assert!(need >= 3 && need != 2 && spare >= 1, "{need} {spare}");
        let beds: Vec<_> = wants(&w, None)
            .into_iter()
            .filter(|(r, _)| *r == RoomFor::Beds)
            .collect();
        assert_eq!(
            beds,
            vec![(RoomFor::Beds, format!("{} beds short", need + spare))]
        );
        dorm(&mut w, (need + spare) as i32);
        assert_eq!(w.needs_report().beds.have(), need + spare);
        assert!(wants(&w, None).iter().all(|(r, _)| *r != RoomFor::Beds));
    }

    #[test]
    fn a_pass_asks_for_dining_seats_only_below_the_peak_of_eaters() {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        dorm(&mut w, 8);
        assert!(wants(&w, None).is_empty(), "nobody eats yet");
        for _ in 0..5 {
            w.needs_log.used(super::super::needs::Need::Hunger, 10);
        }
        for x in [10, 12] {
            w.furniture.insert(Pos::new(x, 5, Z), Furniture::Chair);
            w.furniture.insert(Pos::new(x + 1, 5, Z), Furniture::Table);
        }
        assert_eq!(w.seat_count(), 2);
        assert_eq!(
            wants(&w, None),
            vec![(RoomFor::Seats, "3 seats short".to_string())]
        );
        for x in [14, 16, 18] {
            w.furniture.insert(Pos::new(x, 5, Z), Furniture::Chair);
            w.furniture.insert(Pos::new(x + 1, 5, Z), Furniture::Table);
        }
        assert_eq!(w.seat_count(), 5);
        assert!(wants(&w, None).is_empty(), "as many seats as eaters");
    }

    #[test]
    fn a_pass_asks_for_a_store_only_once_one_is_nearly_full() {
        use crate::world::haul::Pile;
        let mut w = hall();
        citizen(&mut w, 2, 1);
        dorm(&mut w, 8);
        for x in [20, 21] {
            w.stockpile.insert(Pos::new(x, 9, Z));
        }
        assert!(wants(&w, None).is_empty(), "an empty stockpile");
        for x in [20, 21] {
            w.piles.insert(
                Pos::new(x, 9, Z),
                Pile {
                    material: material::STONE,
                    amount: crate::world::STOCKPILE_CAPACITY,
                    reserved: 0,
                    incoming: 0,
                    age: 0,
                },
            );
        }
        assert_eq!(
            wants(&w, None),
            vec![(RoomFor::Store, "A store is nearly full".to_string())]
        );
    }

    #[test]
    fn a_scan_over_two_levels_takes_each_ring_on_both_before_the_next() {
        let w = no_site_world();
        let mut scan = RoomScan::begin(&w, &PartCfg::new(AutoPart::Layout), None).unwrap();
        assert!(scan.step(&w, 1).is_none());
        let site = scan.site.as_mut().expect("still searching");
        site.levels = vec![Z, Z + 1];
        site.next = 0;
        let cost = |r: i32| i64::from(2 * r + 1).pow(2);
        assert!(scan.step(&w, 2 * cost(RINGS[0])).is_none());
        assert_eq!(scan.site.as_ref().unwrap().next, 2);
        assert!(scan.step(&w, cost(RINGS[1]) * 2).is_none());
        assert_eq!(scan.site.as_ref().unwrap().next, 4, "ring 1 on both levels");
    }

    fn stuck(w: &mut World) {
        w.tick = FOUND_STUCK_DAYS * DAY_TICKS;
    }

    fn felled_by(w: &World, only: Option<RoomFor>) -> bool {
        let mut scan = RoomScan::begin(w, &PartCfg::new(AutoPart::Layout), only).unwrap();
        let mut found = None;
        for _ in 0..200 {
            found = scan.step(w, 4000);
            if found.is_some() {
                break;
            }
        }
        found
            .expect("the search ends")
            .iter()
            .any(|p| p.label.starts_with("Fell"))
    }

    #[test]
    fn a_fix_for_bedrooms_fells_trees_but_a_fix_for_another_room_does_not() {
        let mut w = no_site_world();
        stuck(&mut w);
        assert!(felled_by(&w, Some(RoomFor::Beds)));
        assert!(felled_by(&w, None));
        assert!(!felled_by(&w, Some(RoomFor::Seats)));
    }

    #[test]
    fn only_a_bedroom_with_no_room_calls_for_felling_not_any_advice() {
        let mut w = no_site_world();
        dorm(&mut w, 8);
        for _ in 0..5 {
            w.needs_log.used(super::super::needs::Need::Hunger, 10);
        }
        stuck(&mut w);
        assert_eq!(
            wants(&w, None).iter().map(|w| w.0).collect::<Vec<_>>(),
            vec![RoomFor::Seats],
            "only a dining hall is short"
        );
        assert!(!felled_by(&w, None), "no bedroom is stuck");
    }

    fn find_at(w: &World, core: Pos, r: i32) -> Option<Placement> {
        let stamp = stamp("stamp T\nlevel 0\nMM\nMM\n");
        w.find_in_box(&PartCfg::new(AutoPart::Layout), core, &stamp, (r, Z))
    }

    /// Two levels of broken ground: halls, rock, pits, pools, cavern
    /// moss, trees and stockpiles, all explored.
    fn broken_world(seed: u64) -> World {
        let mut rng = crate::Rng::new(seed);
        let mut w = World::new(crate::Map::new(
            3,
            3,
            1,
            Tile::new(material::STONE, Shape::Wall),
        ));
        let mut put = |w: &mut World, z: i32, count: usize, side: i32, tile: Tile| {
            for _ in 0..count {
                let (x, y) = (rng.range_i32(0, 48), rng.range_i32(0, 48));
                let (a, b) = (rng.range_i32(1, side), rng.range_i32(1, side));
                for p in Area::new(Pos::new(x, y, z), Pos::new(x + a, y + b, z)).positions() {
                    if w.map.get(p).is_some() {
                        w.map.set(p, tile);
                    }
                }
            }
        };
        for z in [Z, Z + 1] {
            let more = seed as usize % 3;
            put(&mut w, z, 12, 16, Tile::new(material::STONE, Shape::Floor));
            put(
                &mut w,
                z,
                3 * more,
                6,
                Tile::new(material::AIR, Shape::Open),
            );
            put(
                &mut w,
                z,
                more,
                4,
                Tile::new(material::WATER, Shape::Liquid),
            );
            put(
                &mut w,
                z,
                more,
                4,
                Tile::new(material::DEEP_ROCK, Shape::Wall),
            );
        }
        for z in 0..w.map.size().2 {
            for y in 0..48 {
                for x in 0..48 {
                    let p = Pos::new(x, y, z);
                    if let Some(t) = w.map.get(p) {
                        w.map.set(p, t.with_revealed(true));
                    }
                }
            }
        }
        w.reach.rebuild(&w.map);
        let floors: Vec<Pos> = Area::new(Pos::new(0, 0, Z), Pos::new(47, 47, Z))
            .positions()
            .filter(|&p| w.map.get(p).is_some_and(|t| t.walkable()))
            .collect();
        for _ in 0..40 {
            let p = floors[rng.range_i32(0, floors.len() as i32) as usize];
            if rng.chance(0.5) {
                w.stockpile.insert(p);
            } else {
                w.trees.insert(
                    p,
                    crate::world::trees::Tree {
                        growth: crate::GROWN_AT,
                        marked: false,
                        feller: None,
                    },
                );
            }
        }
        for _ in 0..4 {
            w.add_citizen(floors[rng.range_i32(0, floors.len() as i32) as usize], None);
        }
        w
    }

    /// A fill plans a spot only as far as it takes to turn it down or dig
    /// to it; every box still picks the site that whole plans picked.
    #[test]
    fn a_box_search_picks_the_sites_that_planning_every_spot_whole_picked() {
        let stamps = [
            BEDROOM,
            FAMILY_SUITE,
            DINING_HALL,
            WORKSHOP_BAY,
            STORE_ROOM,
            HOSPITAL,
        ];
        let cfg = PartCfg::new(AutoPart::Layout);
        let (mut found, mut none) = (0, 0);
        for seed in 0..6 {
            let w = broken_world(seed);
            // Two stamps a world: every stamp in two worlds.
            for i in [seed as usize, (seed as usize + 3) % 6] {
                let stamp = stamp(stamps[i]);
                let core = Pos::new(8 + 6 * i as i32, 40 - 6 * i as i32, Z);
                for (r, z) in RINGS.into_iter().flat_map(|r| [(r, Z), (r, Z + 1)]) {
                    let around = Area::new(
                        Pos::new(core.x - r, core.y - r, z),
                        Pos::new(core.x + r, core.y + r, z),
                    );
                    let area = around.clamped(w.map.size()).expect("on the map");
                    let look = || {
                        (
                            layout::fill(&w, area, &stamp, Target::Count(SITE_TRIES)),
                            w.find_in_box(&cfg, core, &stamp, (r, z)),
                        )
                    };
                    let bare = look();
                    layout::probe::WHOLE.set(true);
                    let whole = look();
                    layout::probe::WHOLE.set(false);
                    assert_eq!(bare, whole, "seed {seed} stamp {i} ring {r} level {z}");
                    if bare.1.is_some() {
                        found += 1;
                    } else {
                        none += 1;
                    }
                }
            }
        }
        assert!(found > 10 && none > 10, "{found} found, {none} not");
    }

    fn take_rows(w: &mut World, ys: std::ops::Range<i32>) {
        for y in ys {
            for x in 0..40 {
                w.stockpile.insert(Pos::new(x, y, Z));
            }
        }
    }

    #[test]
    fn a_box_search_stays_inside_the_ring_round_the_core_on_both_sides() {
        let mut w = hall();
        citizen(&mut w, 2, 1);
        let free = find_at(&w, Pos::new(20, 12, Z), 6).expect("room in the open hall");
        assert!(
            free.at.y >= 6,
            "no further north than the ring: {:?}",
            free.at
        );
        take_rows(&mut w, 6..16);
        assert_eq!(
            find_at(&w, Pos::new(20, 12, Z), 6),
            None,
            "ring 6 is all taken"
        );
        let mut w = hall();
        citizen(&mut w, 2, 1);
        take_rows(&mut w, 0..10);
        assert_eq!(
            find_at(&w, Pos::new(20, 3, Z), 6),
            None,
            "ring 6 is all taken"
        );
        take_rows(&mut w, 10..11);
        assert_eq!(find_at(&w, Pos::new(20, 3, Z), 6), None);
        let mut w = hall();
        citizen(&mut w, 2, 1);
        assert!(find_at(&w, Pos::new(20, 3, Z), 6).is_some());
    }

    fn level(w: &mut World, part: AutoPart, level: u8) {
        w.apply(Command::SetAutoLevel { part, level });
    }

    fn layout_world() -> World {
        let mut w = no_site_world();
        level(&mut w, AutoPart::Layout, 1);
        w
    }

    fn stale(w: &mut World, parts: &[AutoPart]) {
        for &part in parts {
            w.post_advice_for_tests(part);
        }
    }

    fn advice_of(w: &World) -> Vec<AutoPart> {
        w.auto_advice().iter().map(|a| a.part).collect()
    }

    fn due(part: AutoPart) -> u64 {
        DAY_TICKS + 20 + part.index() as u64 * (DAY_TICKS / AutoPart::ALL.len() as u64)
    }

    #[test]
    fn a_layout_pass_under_way_keeps_its_advice_and_drops_other_advice_it_replaces() {
        let mut w = layout_world();
        stale(&mut w, &[AutoPart::Layout, AutoPart::Mining]);
        w.tick = due(AutoPart::Layout);
        w.run_auto_fort();
        assert!(w.autofort.layout_scan.is_some());
        assert_eq!(advice_of(&w), vec![AutoPart::Layout, AutoPart::Mining]);
    }

    #[test]
    fn a_part_that_is_off_loses_its_advice_whatever_it_is() {
        for part in [AutoPart::Layout, AutoPart::Mining] {
            let mut w = layout_world();
            level(&mut w, part, 0);
            stale(&mut w, &[AutoPart::Layout, AutoPart::Mining, AutoPart::Dig]);
            w.tick = due(part);
            w.run_auto_fort();
            let left: Vec<_> = [AutoPart::Layout, AutoPart::Mining, AutoPart::Dig]
                .into_iter()
                .filter(|&p| p != part)
                .collect();
            assert_eq!(advice_of(&w), left, "{part:?}");
        }
    }

    #[test]
    fn a_layout_pass_with_no_colony_clears_only_its_own_advice() {
        let mut w = hall();
        level(&mut w, AutoPart::Layout, 1);
        stale(&mut w, &[AutoPart::Layout, AutoPart::Mining]);
        w.tick = due(AutoPart::Layout);
        w.run_auto_fort();
        assert_eq!(advice_of(&w), vec![AutoPart::Mining]);
    }

    #[test]
    fn a_placed_fort_plan_takes_the_layout_advice_and_no_other() {
        const SURFACE: i32 = 20;
        let mut map = crate::Map::layered(3, 3, 2, SURFACE, &mut crate::Rng::new(3));
        let mid = Pos::new(crate::CHUNK, crate::CHUNK, SURFACE);
        map.reveal_from([mid]);
        let mut w = World::new(map);
        w.apply(Command::SpawnCitizen { at: mid });
        w.apply(Command::PlaceFortPhase { phase: 0 });
        assert!(w.fort_has_plan());
        level(&mut w, AutoPart::Layout, 1);
        stale(&mut w, &[AutoPart::Layout, AutoPart::Mining]);
        w.tick = due(AutoPart::Layout);
        w.run_auto_fort();
        assert_eq!(advice_of(&w), vec![AutoPart::Mining]);
        assert!(w.autofort.layout_scan.is_none(), "no rooms of its own");
    }

    #[test]
    fn a_layout_pass_under_way_is_dropped_when_layout_is_switched_off() {
        let mut w = layout_world();
        w.tick = due(AutoPart::Layout);
        w.run_auto_fort();
        assert!(w.autofort.layout_scan.is_some());
        level(&mut w, AutoPart::Layout, 0);
        w.tick += 1;
        w.run_auto_fort();
        assert!(w.autofort.layout_scan.is_none());
        assert!(
            w.auto_advice().is_empty(),
            "a pass switched off posts nothing"
        );
    }
}
