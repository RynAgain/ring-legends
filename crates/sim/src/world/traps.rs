//! The cage, stone-fall and weapon traps, which share a [`Trap`] with
//! the spike trap (see mechanism.rs). A raider or beast stepping on a
//! loaded one, or a linked source firing it, springs it. Citizens never
//! step one off.
//!
//! - A cage catches one raider or wild animal and holds them. A citizen
//!   carries a caged raider to a free Jail cell as a prisoner; a caged
//!   beast is let go wild or tame by command. There is no ransom.
//! - A stone-fall trap drops its loaded stone on its tile and the four
//!   beside it, and leaves the stone lying there.
//! - A weapon trap swings the weapon loaded in it [`WEAPON_HITS`] times
//!   a trigger, and the weapon wears down.
//!
//! A citizen who hauls loads a stone or a weapon from a stockpile, as a
//! crew fetches ammunition for an engine.

use std::collections::BTreeSet;

use super::arms::{Effect, stat};
use super::mechanism::{Arm, Held, Mech, MechKind, Trap};
use super::{BodyPart, CitizenId, Crew, CrewRole, RaiderId, World, Wound};
use crate::Happened;
use crate::{Allegiance, Death, LifeStage, Pos, material};

/// Injury points of a falling stone, on the torso.
pub const STONE_DAMAGE: u8 = 8;
/// Blows a weapon trap lands per trigger.
pub const WEAPON_HITS: u8 = 3;
/// Triggers a loaded weapon lasts.
pub const WEAPON_USES: u8 = 12;
/// Days a caged raider is held in a cell.
pub const PRISON_DAYS: u64 = 5;
/// Standing a realm gains when its caged raider walks free.
const RELEASE_STANDING: i8 = 2;

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const SWING_PARTS: [BodyPart; 3] = [BodyPart::Torso, BodyPart::Leg, BodyPart::Arm];

/// A raider held in a Jail cell, until their days are served.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Prisoner {
    pub person: crate::PersonId,
    pub cell: Pos,
    pub until: u64,
}

impl World {
    pub fn prisoners(&self) -> &[Prisoner] {
        &self.prisoners
    }

    /// The trap at `at`, if there is one.
    pub fn trap_at(&self, at: Pos) -> Option<&Trap> {
        match self.mechs.get(&at) {
            Some(Mech::Trap(t)) => Some(t),
            _ => None,
        }
    }

    /// Catches the first raider, or else wild animal, on the cage at `p`.
    pub(super) fn cage_catch(&mut self, p: Pos) {
        let raider = self
            .raiders
            .iter()
            .find(|(_, r)| r.pos == p)
            .map(|(id, _)| id);
        let held = if let Some(id) = raider {
            Held::Raider(self.capture_raider(id, p))
        } else if let Some(species) = self.capture_beast(p) {
            Held::Beast(species)
        } else {
            return;
        };
        if let Some(Mech::Trap(t)) = self.mechs.get_mut(&p) {
            t.held = Some(held);
        }
    }

    fn capture_raider(&mut self, id: RaiderId, p: Pos) -> crate::PersonId {
        let band = self.raiders.get(id).expect("live").band;
        self.band_hurt_at(band, &[p]);
        let r = self.raiders.remove(id).expect("live");
        self.drop_belongings(&r);
        r.person
    }

    fn capture_beast(&mut self, p: Pos) -> Option<crate::Species> {
        let (id, species) = self
            .animals
            .iter()
            .find(|(_, a)| a.pos == p && !a.tame())
            .map(|(id, a)| (id, a.species))?;
        if let Some(cid) = self.animals.get(id).expect("live").hunter {
            self.drop_hunt(cid);
        }
        self.animals.remove(id);
        Some(species)
    }

    /// Wild animals walk into cages too; nothing else treats them as
    /// stepping on a trap.
    pub(super) fn cages_catch_beasts(&mut self) {
        let steps: BTreeSet<Pos> = self
            .animals
            .iter()
            .filter(|(_, a)| !a.tame() && self.mechs.contains_key(&a.pos))
            .map(|(_, a)| a.pos)
            .collect();
        for p in steps {
            let cage = self
                .trap_at(p)
                .is_some_and(|t| t.kind == MechKind::CageTrap);
            if cage && !self.linked(p) {
                self.fire_trap(p);
            }
        }
    }

    /// Lets out what the cage at `at` holds: a beast wild or tame, a
    /// raider free.
    pub(super) fn open_cage(&mut self, at: Pos, tame: bool) {
        let Some(Mech::Trap(t)) = self.mechs.get_mut(&at) else {
            return;
        };
        let Some(held) = t.held.take() else {
            return;
        };
        if let Held::Beast(species) = held {
            self.spawn_animal(at, species, tame);
        }
    }

    /// A citizen has come to the cage: its raider goes to a free cell.
    pub(super) fn jail_prisoner(&mut self, at: Pos) {
        let Some(&Mech::Trap(Trap {
            held: Some(Held::Raider(person)),
            ..
        })) = self.mechs.get(&at)
        else {
            return;
        };
        let Some(&cell) = self.free_cells(at).first() else {
            return;
        };
        self.prisoners.push(Prisoner {
            person,
            cell,
            until: self.tick + PRISON_DAYS * crate::DAY_TICKS,
        });
        if let Some(Mech::Trap(t)) = self.mechs.get_mut(&at) {
            t.held = None;
        }
    }

    /// Frees prisoners whose days are served or whose cell is no longer a
    /// jail.
    pub(super) fn release_caged(&mut self) {
        let now = self.tick;
        let (kept, freed): (Vec<Prisoner>, Vec<Prisoner>) = std::mem::take(&mut self.prisoners)
            .into_iter()
            .partition(|c| now < c.until && self.cell_is_jail(c.cell));
        self.prisoners = kept;
        for c in freed {
            self.chronicle(Happened::ColonyRelease { person: c.person });
            self.warm_faction_of(c.person);
        }
    }

    /// Freeing a realm's raider eases that realm a little.
    fn warm_faction_of(&mut self, person: crate::PersonId) {
        if let Allegiance::Faction(faction) = self.people.get(person).allegiance {
            self.add_standing(faction, RELEASE_STANDING);
        }
    }

    pub(super) fn stone_fall(&mut self, p: Pos) {
        if let Some(Mech::Trap(t)) = self.mechs.get_mut(&p) {
            t.stone = false;
        }
        for q in std::iter::once(p).chain(SIDES.iter().map(|&(dx, dy)| p.offset(dx, dy, 0))) {
            self.hit_tile(p, q, BodyPart::Torso, Wound::Break, STONE_DAMAGE);
        }
        self.drop_goods(p, material::STONE, 1);
    }

    pub(super) fn weapon_swing(&mut self, p: Pos) {
        let Some(Mech::Trap(t)) = self.mechs.get_mut(&p) else {
            return;
        };
        let Some(mut arm) = t.arm else {
            return;
        };
        arm.uses = arm.uses.saturating_sub(1);
        t.arm = (arm.uses > 0).then_some(arm);
        let points = match stat(arm.kind, arm.material, arm.quality) {
            Some(Effect::Damage(d)) => (d / 4).clamp(1, 5) as u8,
            _ => 1,
        };
        for hit in 0..WEAPON_HITS {
            let part = SWING_PARTS[usize::from(hit) % SWING_PARTS.len()];
            self.hit_tile(p, p, part, arm.kind.blow().wound(), points);
        }
    }

    /// Hurts everyone on `q`; the band of a raider hurt learns the trap
    /// at `trap`.
    fn hit_tile(&mut self, trap: Pos, q: Pos, part: BodyPart, wound: Wound, points: u8) {
        let folk: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.pos == q)
            .map(|(id, _)| id)
            .collect();
        for cid in folk {
            self.injure(cid, part, wound, points, Death::Trapped);
        }
        let raiders: Vec<RaiderId> = self
            .raiders
            .iter()
            .filter(|(_, r)| r.pos == q)
            .map(|(id, _)| id)
            .collect();
        for id in raiders {
            let band = self.raiders.get(id).expect("live").band;
            self.band_hurt_at(band, &[trap]);
            self.wound_raider(id, part, wound, points);
        }
        for m in self.monsters.list.iter_mut().filter(|m| m.pos == q) {
            m.body.hurt_beast(part, wound, points);
        }
        self.monsters_bleed_at(q, wound, points);
        self.trap_giants(q, 1);
    }

    /// Why a trap is not ready, or that it is.
    pub fn trap_status(&self, at: Pos) -> &'static str {
        let Some(t) = self.trap_at(at) else {
            return "";
        };
        if t.ready_at == super::mechanism::TRAP_SPENT {
            "Waiting for a rearm"
        } else if t.kind == MechKind::CageTrap && t.held.is_some() {
            "Holding a catch"
        } else if t.wants_load() && self.loader_on(at) {
            "Fetching a load"
        } else if t.wants_load() && self.load_spots(t.kind).is_empty() {
            "Nothing to load"
        } else if t.wants_load() {
            "Needs a load"
        } else if self.tick < t.ready_at {
            "Resetting"
        } else {
            "Ready"
        }
    }

    fn loader_on(&self, at: Pos) -> bool {
        self.citizens
            .iter()
            .any(|(_, c)| c.crew.is_some_and(|j| j.engine == at))
    }

    fn free_weapon(&self, id: super::ItemId) -> bool {
        self.items.get(id).is_some_and(|i| {
            i.carrier.is_none()
                && i.kind.arms_category() == Some(super::arms::ArmsCategory::Weapons)
        })
    }

    /// Tiles with a stone or weapon free to take for a trap of `kind`.
    fn load_spots(&self, kind: MechKind) -> BTreeSet<Pos> {
        if kind == MechKind::WeaponTrap {
            return self
                .item_at
                .iter()
                .filter(|(p, _)| self.stockpile.contains(p))
                .filter(|(_, ids)| ids.iter().any(|&i| self.free_weapon(i)))
                .map(|(&p, _)| p)
                .collect();
        }
        self.piles
            .iter()
            .filter(|(p, pile)| {
                self.stockpile.contains(p)
                    && material::matches(material::STONE, pile.material)
                    && pile.amount > pile.reserved
            })
            .map(|(&p, _)| p)
            .collect()
    }

    /// Sends an idle hauler to fetch a stone or weapon for each trap
    /// that wants one and has no one on the way.
    pub(super) fn assign_loaders(&mut self) {
        let wants: Vec<(Pos, MechKind)> = self
            .mechs
            .iter()
            .filter_map(|(&p, m)| match m {
                Mech::Trap(t) if t.wants_load() && !self.loader_on(p) => Some((p, t.kind)),
                _ => None,
            })
            .collect();
        for (at, kind) in wants {
            let spots = self.load_spots(kind);
            if !spots.is_empty() {
                self.send_loader(at, kind, &spots);
            }
        }
    }

    fn send_loader(&mut self, at: Pos, kind: MechKind, spots: &BTreeSet<Pos>) {
        let mut best: Option<(i32, CitizenId)> = None;
        for (cid, c) in self.citizens.iter() {
            let eligible = c.idle()
                && c.crew.is_none()
                && c.pull.is_none()
                && c.labors.contains(crate::Labors::HAULING)
                && c.body.hands_free()
                && self.stage_of(cid) >= LifeStage::Adult
                && self.allowed_labors(cid).contains(crate::Labors::HAULING);
            let near = (c.pos.x - at.x).abs().max((c.pos.y - at.y).abs());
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
            spots.contains(&p).then_some((0, ()))
        });
        let Some((from, _)) = found else {
            self.citizens.get_mut(cid).expect("live").path = path;
            return;
        };
        let item = (kind == MechKind::WeaponTrap)
            .then(|| {
                self.item_at
                    .get(&from)
                    .and_then(|ids| ids.iter().copied().find(|&i| self.free_weapon(i)))
            })
            .flatten();
        if kind == MechKind::WeaponTrap && item.is_none() {
            self.citizens.get_mut(cid).expect("live").path = path;
            return;
        }
        if let Some(i) = item {
            self.items.get_mut(i).expect("live").carrier = Some(cid);
        } else if let Some(pile) = self.piles.get_mut(&from) {
            pile.reserved += 1;
        }
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        c.crew = Some(Crew {
            role: CrewRole::Operator,
            engine: at,
            from,
            carrying: false,
            item,
            idle: 0,
        });
    }

    /// One tick of a citizen fetching or bringing a load to a trap.
    pub(super) fn work_load(&mut self, cid: CitizenId, job: Crew) {
        let pos = self.citizens.get(cid).expect("live").pos;
        let wanted = self.trap_at(job.engine).is_some_and(|t| t.wants_load());
        if !wanted {
            self.drop_crew(cid);
        } else if !job.carrying && pos == job.from {
            self.take_load(cid, job);
        } else if !job.carrying {
            self.drop_crew(cid);
        } else if pos != job.engine {
            self.walk_to_engine(cid, job);
        } else {
            self.put_load(cid, job);
        }
    }

    fn take_load(&mut self, cid: CitizenId, job: Crew) {
        let taken = match job.item {
            Some(i) => {
                self.lift_item(i);
                true
            }
            None => match self.piles.get_mut(&job.from) {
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
        let job = Crew {
            carrying: true,
            ..job
        };
        self.citizens.get_mut(cid).expect("live").crew = Some(job);
        self.walk_to_engine(cid, job);
    }

    fn put_load(&mut self, cid: CitizenId, job: Crew) {
        let arm = job.item.map(|i| {
            let it = self.items.remove(i).expect("carried items are live");
            Arm {
                kind: it.kind,
                material: it.material,
                quality: it.quality,
                uses: WEAPON_USES,
            }
        });
        if let Some(Mech::Trap(t)) = self.mechs.get_mut(&job.engine) {
            if arm.is_some() {
                t.arm = arm;
            } else {
                t.stone = true;
            }
        }
        self.citizens.get_mut(cid).expect("live").crew = None;
    }

    pub(super) fn hash_prisoners(&self, h: &mut super::Fnv) {
        for c in &self.prisoners {
            h.write(u64::from(c.person));
            h.pos(c.cell);
            h.write(c.until);
        }
    }
}
