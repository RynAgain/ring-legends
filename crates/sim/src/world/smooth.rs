//! Smoothing. A Smooth order on a revealed wall or floor of natural stone
//! sends a citizen who mines or crafts, whichever stands nearer, to grind
//! it flat. A smoothed tile is saved and hashed, adds to its room's value,
//! and is what an Engrave order waits for.

use std::collections::BTreeSet;

use super::{CitizenId, Furniture, Mech, World, Zone};
use crate::{Area, Labors, MaterialId, Pos, Shape, material};

/// Ticks of work to smooth one tile.
pub const SMOOTH_TICKS: u32 = 20;
/// Room points of an engraving before its cut.
pub(super) const CUT_POINTS: u32 = 3;
/// Room value from which a room is called grand, and splendid. From
/// [`super::FINE_ROOM`] on it is fine.
pub const GRAND_ROOM: u32 = 60;
pub const SPLENDID_ROOM: u32 = 150;
/// Smoothers one assignment pass sends out.
const SMOOTH_TRIPS_PER_PASS: usize = 4;

/// A citizen smoothing a tile from `stand`, the tile or one next to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Smooth {
    pub at: Pos,
    pub stand: Pos,
    pub progress: u32,
}

/// What a room's value is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Worth {
    Plain,
    Fine,
    Grand,
    Splendid,
}

impl Worth {
    pub fn of(value: u32) -> Worth {
        match value {
            SPLENDID_ROOM.. => Worth::Splendid,
            GRAND_ROOM.. => Worth::Grand,
            super::FINE_ROOM.. => Worth::Fine,
            _ => Worth::Plain,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Worth::Plain => "plain",
            Worth::Fine => "fine",
            Worth::Grand => "grand",
            Worth::Splendid => "splendid",
        }
    }
}

impl World {
    /// Orders the stone in the area smoothed, or takes the order back.
    pub(super) fn mark_smooth(&mut self, area: Area, on: bool) {
        for p in area.positions() {
            if !on {
                if self.smooth.remove(&p) {
                    self.drop_smoothers_at(p);
                }
            } else if self.smoothable(p) && !self.smoothed.contains(&p) {
                self.smooth.insert(p);
            }
        }
    }

    /// Whether `p` is revealed natural stone that is not smoothed yet.
    fn smoothable(&self, p: Pos) -> bool {
        self.engravable(p) && self.map.get(p).is_some_and(|t| t.revealed())
    }

    /// Whether `p` is stone that could be smoothed and has no order yet.
    pub(super) fn smooth_open(&self, p: Pos) -> bool {
        self.smoothable(p) && !self.smoothed.contains(&p) && !self.smooth.contains(&p)
    }

    /// A room and the ring of wall around it, where smoothing and
    /// engraving count toward its value.
    pub(super) fn room_box(&self, zone: &Zone) -> Area {
        let (min, max) = (zone.area.min(), zone.area.max());
        Area::new(min.offset(-1, -1, 0), max.offset(1, 1, 0))
            .clamped(self.map.size())
            .unwrap_or(zone.area)
    }

    /// The tiles ordered smoothed.
    pub fn smooth_marks(&self) -> &BTreeSet<Pos> {
        &self.smooth
    }

    /// Whether the tile has been smoothed.
    pub fn is_smoothed(&self, p: Pos) -> bool {
        self.smoothed.contains(&p)
    }

    /// The smoothed tiles.
    pub fn smoothed_tiles(&self) -> &BTreeSet<Pos> {
        &self.smoothed
    }

    /// What a room is worth: a point for each smoothed tile, three and the
    /// cut for each engraved one, a point for each chair, table or
    /// bookcase, and more for fine things: each built floor, door, chair
    /// and table counts by what it is made of, each statue by that and by
    /// its cut, a gem set in any piece, and the books there by a share of
    /// what they are worth.
    pub fn room_value(&self, zone: &Zone) -> u32 {
        let tiles: u32 = self
            .room_box(zone)
            .positions()
            .map(|p| {
                let cut = self
                    .engravings
                    .get(&p)
                    .map_or(0, |e| CUT_POINTS + e.quality as u32);
                let door = self
                    .door_material(p)
                    .map_or(0, |m| material::finish(m).saturating_sub(1));
                u32::from(self.smoothed.contains(&p)) + cut + door
            })
            .sum();
        let floors: u32 = zone
            .area
            .positions()
            .filter_map(|p| self.map.get(p).filter(|t| t.shape() == Shape::Floor))
            .map(|t| material::finish(t.material()).saturating_sub(1))
            .sum();
        let pieces: u32 = zone
            .area
            .positions()
            .map(|p| match self.furniture.get(&p) {
                Some(f) if f.adorns() => material::finish(self.furniture_material(p)).div_ceil(2),
                Some(Furniture::Statue) => self.statue_worth(p),
                _ => 0,
            })
            .sum();
        let gems = zone
            .area
            .positions()
            .filter(|&p| self.gem_at(p).is_some())
            .count() as u32;
        let books: u32 = zone
            .area
            .positions()
            .flat_map(|p| self.items_at(p))
            .map(|&i| self.book_worth(i))
            .sum();
        let books = books / super::book_worth::ROOM_SHARE;
        tiles + floors + pieces + gems * super::jewels::ROOM_GEM + books
    }

    /// What the door or hatch at `p` is made of, when one stands there.
    pub fn door_material(&self, p: Pos) -> Option<MaterialId> {
        let mech = self.mechs.get(&p)?;
        matches!(mech, Mech::Door(_) | Mech::Hatch(_))
            .then(|| self.door_made.get(&p).copied().unwrap_or(material::WOOD))
    }

    /// What the furniture at `p` is made of: its item's material when it
    /// was set up from one, else wood.
    pub fn furniture_material(&self, p: Pos) -> MaterialId {
        self.placed
            .get(&p)
            .and_then(|&id| self.items.get(id))
            .map_or(material::WOOD, |item| item.material)
    }

    /// What the furniture at `p` looks to be made of: its item's material,
    /// else what its largest part was built of, else wood. A look only:
    /// values go by [`furniture_material`](Self::furniture_material).
    pub fn furniture_made(&self, p: Pos) -> MaterialId {
        let p = match self.furniture.get(&p) {
            Some(Furniture::Annex) => self.workshop_at(p).or_else(|| self.engine_at(p)),
            _ => None,
        }
        .unwrap_or(p);
        let largest = || {
            let parts = self.part_made.get(&p)?;
            let cost = crate::Piece::Furniture(*self.furniture.get(&p)?).cost();
            let (_, &m) = cost.iter().zip(parts).max_by_key(|(c, _)| c.amount)?;
            Some(m)
        };
        self.placed
            .get(&p)
            .and_then(|&id| self.items.get(id))
            .map(|item| item.material)
            .or_else(largest)
            .unwrap_or(material::WOOD)
    }

    fn drop_smoothers_at(&mut self, p: Pos) {
        let smoothers: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.smooth.is_some_and(|s| s.at == p))
            .map(|(id, _)| id)
            .collect();
        for cid in smoothers {
            self.drop_smooth(cid);
        }
    }

    pub(super) fn drop_smooth(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        if citizen.smooth.take().is_some() {
            citizen.path.clear();
        }
    }

    /// Sends idle miners and crafters to the nearest ordered tile nobody is
    /// smoothing.
    pub(super) fn assign_smooths(&mut self) {
        if self.smooth.is_empty() {
            return;
        }
        let taken: BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| c.smooth.map(|s| s.at))
            .collect();
        let open: Vec<Pos> = self
            .smooth
            .iter()
            .copied()
            .filter(|p| !taken.contains(p))
            .collect();
        let mut waiting = self
            .waiting_where(|_, c| self.takes(c, Labors::MINING) || self.takes(c, Labors::CRAFTING));
        let mut trips = 0;
        for at in open {
            if waiting.is_empty() || trips == SMOOTH_TRIPS_PER_PASS {
                break;
            }
            let Some(stand) = self.engrave_stands(at).find(|&s| {
                let region = self.reach.region(&self.map, s);
                region.is_some_and(|r| waiting.any_in(r))
            }) else {
                continue;
            };
            let Some((cid, path)) = self.nearest_waiting(stand, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.smooth = Some(Smooth {
                at,
                stand,
                progress: 0,
            });
        }
    }

    /// Grinds the tile a smoother stands at, marking it smoothed when done.
    pub(super) fn work_smooth(&mut self, cid: CitizenId) {
        let labor = self.smoothing_labor(cid);
        let needed = self.work_ticks(cid, labor, SMOOTH_TICKS);
        let citizen = self.citizens.get_mut(cid).expect("live");
        let (pos, job) = (citizen.pos, citizen.smooth.expect("called for smoothers"));
        if pos != job.stand || !self.smooth.contains(&job.at) {
            self.drop_smooth(cid);
            return;
        }
        citizen.skills.practice(labor);
        if job.progress + 1 < needed {
            citizen.smooth = Some(Smooth {
                progress: job.progress + 1,
                ..job
            });
            return;
        }
        citizen.smooth = None;
        self.smooth.remove(&job.at);
        self.smoothed.insert(job.at);
        self.rooms_version += 1;
    }

    /// The labor a smoother works with: mining when they hold it.
    fn smoothing_labor(&self, cid: CitizenId) -> Labors {
        let c = self.citizens.get(cid).expect("live");
        if c.labors.contains(Labors::MINING) {
            Labors::MINING
        } else {
            Labors::CRAFTING
        }
    }

    /// A dug tile is no longer smooth stone.
    pub(super) fn forget_smooth(&mut self, p: Pos) {
        self.smoothed.remove(&p);
        if self.smooth.remove(&p) {
            self.drop_smoothers_at(p);
        }
    }

    pub(super) fn hash_smooth(&self, h: &mut super::Fnv) {
        for &p in &self.smooth {
            h.pos(p);
        }
        for &p in &self.smoothed {
            h.pos(p);
        }
        for &p in &self.planned_smooth {
            h.pos(p);
        }
        for (_, c) in self.citizens.iter() {
            if let Some(s) = c.smooth {
                h.pos(s.at);
                h.write(u64::from(s.progress));
            }
        }
    }

    /// Smoothers only on tiles still ordered smoothed.
    pub(super) fn smooth_consistent(&self) -> Result<(), Pos> {
        for (_, c) in self.citizens.iter() {
            if let Some(s) = c.smooth
                && !self.smooth.contains(&s.at)
            {
                return Err(s.at);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::autofort::{AutoPart, PartCfg};
    use super::super::autoplan_life::plan_bedroom;
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::{Map, Post, Rank, Tile, ZoneKind};

    /// A room of floor, 3 by 2 from 10,10, dug in solid rock, with one
    /// citizen in it. The corners of its walls are at 9,9, 13,9, 9,12 and 13,12.
    fn dug_room() -> (World, CitizenId) {
        dug(&[])
    }

    /// The same, with more floor dug elsewhere before anyone looked.
    fn dug(more: &[Pos]) -> (World, CitizenId) {
        let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 10..12 {
            for x in 10..13 {
                map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
            }
        }
        map.reveal_from([Pos::new(11, 11, Z)]);
        for &p in more {
            let floor = Tile::new(material::STONE, Shape::Floor);
            map.set(p, floor.with_revealed(true));
        }
        let mut w = World::new(map);
        let cid = testkit::citizen(&mut w, 11, 11);
        w.citizens.get_mut(cid).unwrap().labors = Labors::ALL;
        (w, cid)
    }

    fn corners() -> [Pos; 4] {
        [(9, 9), (13, 9), (9, 12), (13, 12)].map(|(x, y)| Pos::new(x, y, Z))
    }

    fn walls() -> Area {
        Area::new(Pos::new(9, 9, Z), Pos::new(13, 12, Z))
    }

    #[test]
    fn a_dug_room_is_smoothed_and_engraved_corners_and_all() {
        let (mut w, _) = dug_room();
        w.mark_smooth(walls(), true);
        assert!(corners().iter().all(|p| w.smooth.contains(p)), "revealed");
        for _ in 0..6000 {
            w.step();
        }
        assert!(w.smooth.is_empty(), "left: {:?}", w.smooth);
        assert!(walls().positions().all(|p| w.smoothed.contains(&p)));
        w.mark_engrave(walls(), true);
        for _ in 0..12000 {
            w.step();
        }
        assert!(w.engrave.is_empty(), "left: {:?}", w.engrave);
        assert!(corners().iter().all(|&p| w.engraving(p).is_some()));
    }

    /// The bedroom over the dug room, and what the auto fort does next.
    fn next_step(w: &World) -> String {
        plan_bedroom(w, &PartCfg::new(AutoPart::BedroomQuality))[0]
            .label
            .clone()
    }

    fn bedroom(w: &mut World, owner: CitizenId) {
        let area = Area::new(Pos::new(10, 10, Z), Pos::new(12, 11, Z));
        w.set_zone(area, Some(ZoneKind::Bedroom));
        w.furniture.insert(Pos::new(12, 11, Z), Furniture::Bed);
        let (zone, _) = w.zone_at(area.min()).expect("zone");
        // As the auto fort does it: not locked by the player.
        w.zones.get_mut(zone).expect("zone").owner = Some(owner);
        // The noble's room is raised the furthest.
        w.posts[Post::Noble.code()] = Some(owner);
        w.rank = Rank::Village;
    }

    #[test]
    fn the_auto_forts_bedroom_goes_on_past_the_smoothing() {
        let (mut w, cid) = dug_room();
        bedroom(&mut w, cid);
        let first = plan_bedroom(&w, &PartCfg::new(AutoPart::BedroomQuality));
        assert!(first[0].label.starts_with("Smooth"), "{}", first[0].label);
        for c in first[0].commands.clone() {
            w.submit(c);
        }
        for _ in 0..6000 {
            w.step();
        }
        let next = next_step(&w);
        assert!(next.starts_with("Engrave"), "{next}, left: {:?}", w.smooth);
    }

    #[test]
    fn an_order_nobody_can_reach_does_not_hold_up_the_room() {
        let (mut w, cid) = dug_room();
        bedroom(&mut w, cid);
        let corner = Pos::new(9, 9, Z);
        let room = w.zones().iter().next().expect("zone").1.clone();
        let rest: Vec<Pos> = w.room_box(&room).positions().collect();
        w.smoothed.extend(rest);
        w.smoothed.remove(&corner);
        w.smooth.insert(corner);
        let waiting = next_step(&w);
        assert!(
            !waiting.starts_with("Engrave"),
            "{waiting}: somebody can get there"
        );
        // The one floor that corners it is walled up again.
        w.map
            .set(Pos::new(10, 10, Z), Tile::new(material::STONE, Shape::Wall));
        w.step();
        assert!(w.engrave_stands(corner).next().is_none());
        assert!(w.smooth.contains(&corner));
        let next = next_step(&w);
        assert!(
            next.starts_with("Engrave"),
            "the corner holds it up: {next}"
        );
    }

    #[test]
    fn a_sealed_hollow_behind_a_corner_does_not_keep_it_rough() {
        let (mut w, _) = dug(&[Pos::new(14, 9, Z)]);
        w.mark_smooth(walls(), true);
        for _ in 0..6000 {
            w.step();
        }
        assert!(walls().positions().all(|p| w.smoothed.contains(&p)));
    }
}
