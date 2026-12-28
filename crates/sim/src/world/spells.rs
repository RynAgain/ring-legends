//! Spells (see 05). A citizen learns a spell from a teacher, a citizen who
//! knows it, when both are idle and close, or from an arcane book. A cast
//! spends charge and builds strain through [`World::spend_spell`], then
//! works on the tiles around the caster through the system it belongs to.

use super::body::BAD_AT;
use super::leycharge::MAX_STRAIN;
use super::{CitizenId, ThoughtKind, World};
use crate::arcane::{CastBlock, Effect, SPELL_COUNT, SpellId, WARDINGS, cast_blocks, has_aptitude};
use crate::book::{BookId, Knowledge};
use crate::{Area, BodyPart, DAY_TICKS, DigKind, DigOrder, MAX_SEVERITY, Pos, Rng, Wound};

/// Ticks between teaching passes.
pub const TEACH_PERIOD: u64 = DAY_TICKS / 6;
/// Where in the period the pass falls.
pub(super) const TEACH_BEAT: u64 = 29;
/// Tiles apart a teacher and a learner may stand.
const TEACH_REACH: i32 = 3;
/// Points of arcane study a cast gives.
const CAST_STUDY: u16 = 12;
/// Arcane levels it takes to reach one worse grade of injury.
const HEAL_CAP_LEVELS: u8 = 5;
/// Arcane levels it takes to mend one more point a cast.
const HEAL_POINT_LEVELS: u8 = 10;
const FIRST_SPELL_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;
const PRACTICE_POINTS: u16 = 20;

fn near(a: Pos, b: Pos, radius: i32) -> bool {
    a.z == b.z && (a.x - b.x).abs().max((a.y - b.y).abs()) <= radius
}

impl World {
    /// Whether `cid` has the gift for magic.
    pub fn has_aptitude(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .and_then(|c| c.person)
            .is_some_and(|p| has_aptitude(self.people.seed, p))
    }

    /// Trains a gifted citizen up to casting, for the soak: every craft at
    /// the foundation level and a first point of arcane.
    pub fn train_caster_for_tests(&mut self, cid: CitizenId) {
        if !self.has_aptitude(cid) {
            return;
        }
        if let Some(c) = self.citizens.get_mut(cid) {
            c.skills
                .raise_for_tests(crate::FOUNDATION_LEVEL, 1.max(c.skills.arcane()));
        }
    }

    /// Every reason `cid` cannot cast `spell` now; empty means it can.
    pub fn spell_blocks(&self, cid: CitizenId, spell: SpellId) -> Vec<CastBlock> {
        let Some(c) = self.citizens.get(cid) else {
            return vec![CastBlock::NoAptitude];
        };
        let mut blocks = Vec::new();
        if !c.spells.knows(spell) {
            blocks.push(CastBlock::NotLearned);
        }
        blocks.extend(cast_blocks(
            &c.skills,
            self.has_aptitude(cid),
            spell.school(),
        ));
        if self.charge.now < spell.def().charge {
            blocks.push(CastBlock::NoCharge);
        }
        if let Effect::Raise { radius, .. } = spell.def().effect
            && self.grave_near(c.pos, radius).is_none()
        {
            blocks.push(CastBlock::NoGrave);
        }
        if c.strain.level >= MAX_STRAIN {
            blocks.push(CastBlock::TooStrained);
        }
        blocks
    }

    /// Casts `spell` for `cid` if nothing blocks it.
    pub(super) fn cast_spell(&mut self, cid: CitizenId, spell: SpellId) {
        if !self.spell_blocks(cid, spell).is_empty() {
            return;
        }
        let def = spell.def();
        if self
            .spend_spell(cid, def.school, def.charge, def.strain)
            .is_err()
        {
            return;
        }
        self.study_arcane(cid, CAST_STUDY);
        self.work_effect(cid, def.effect);
        if def.school == WARDINGS {
            self.ward_cure(cid);
        }
    }

    /// The worst injury a healing spell of `cid` reaches: light ones for a
    /// beginner, grave ones for a master.
    fn heal_cap(&self, cid: CitizenId) -> u8 {
        let level = self.citizens.get(cid).map_or(0, |c| c.skills.arcane());
        (BAD_AT + level / HEAL_CAP_LEVELS).min(MAX_SEVERITY)
    }

    /// Points of severity a mending spell of `cid` takes off.
    fn heal_points(&self, cid: CitizenId) -> u8 {
        let level = self.citizens.get(cid).map_or(0, |c| c.skills.arcane());
        1 + level / HEAL_POINT_LEVELS
    }

    /// Whether `c` has the makings of a healer: a spell learned and some
    /// arcane skill.
    pub(super) fn is_healer(c: &super::Citizen) -> bool {
        c.spells.bits() != 0 && c.skills.arcane() > 0
    }

    /// The healing spell `wizard` can cast now that does `patient` good.
    pub(super) fn healing_spell(&self, wizard: CitizenId, patient: CitizenId) -> Option<SpellId> {
        let body = &self.citizens.get(patient)?.body;
        let cap = self.heal_cap(wizard);
        SpellId::all().find(|&s| {
            let helps = match s.def().effect {
                Effect::Bind(_) => body.bindable(cap),
                Effect::Mend { breaks, .. } => body.mendable(breaks, cap),
                _ => false,
            };
            helps && self.spell_blocks(wizard, s).is_empty()
        })
    }

    /// Gives `points` of arcane study to a caster with the gift.
    fn study_arcane(&mut self, cid: CitizenId, points: u16) {
        let gift = self.has_aptitude(cid);
        if let Some(c) = self.citizens.get_mut(cid) {
            for _ in 0..points {
                c.skills.practice_arcane(gift);
            }
        }
    }

    /// The citizen learns `spell`, and with it a first point of arcane
    /// skill, which is what a first lesson is.
    pub(super) fn learn_spell(&mut self, cid: CitizenId, spell: SpellId) {
        if !self.has_aptitude(cid) {
            return;
        }
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        if c.spells.knows(spell) {
            return;
        }
        c.spells.learn(spell);
        while c.skills.arcane() == 0 {
            c.skills.practice_arcane(true);
        }
    }

    fn work_effect(&mut self, cid: CitizenId, effect: Effect) {
        let Some(at) = self.citizens.get(cid).map(|c| c.pos) else {
            return;
        };
        match effect {
            Effect::Warm(r) => self.cheer(at, r, ThoughtKind::Warmed),
            Effect::Ward(r) => self.cheer(at, r, ThoughtKind::Warded),
            Effect::Bind(r) => {
                let cap = self.heal_cap(cid);
                self.each_near(at, r, |c| c.body.bind(cap));
            }
            Effect::Mend { radius, breaks } => {
                let (cap, points) = (self.heal_cap(cid), self.heal_points(cid));
                self.each_near(at, radius, |c| c.body.ease(breaks, cap, points));
            }
            Effect::Practice(labor) => {
                for _ in 0..PRACTICE_POINTS {
                    self.practice(cid, labor);
                }
            }
            Effect::Delve(r) => {
                let area = Area::new(at.offset(-r, -r, 0), at.offset(r, r, 0));
                self.designate(area, DigOrder::new(DigKind::Floor));
            }
            Effect::Quench(r) => self.quench_area(at, r),
            Effect::Smite {
                radius,
                wound,
                points,
            } => self.smite(at, radius, wound, points),
            Effect::Wither { radius, taint } => {
                self.wither(at, radius);
                self.charge.corruption = (self.charge.corruption + taint).min(100);
            }
            Effect::Raise { radius, taint } => self.raise_thrall(cid, radius, taint),
            Effect::Cleanse(n) => {
                self.charge.corruption = self.charge.corruption.saturating_sub(n);
            }
            Effect::Ease { radius, strain } => {
                let ids: Vec<CitizenId> = self
                    .citizens
                    .iter()
                    .filter(|&(id, c)| id != cid && near(at, c.pos, radius))
                    .map(|(id, _)| id)
                    .collect();
                for id in ids {
                    let c = self.citizens.get_mut(id).expect("live");
                    c.strain.level = c.strain.level.saturating_sub(strain);
                }
            }
        }
    }

    fn cheer(&mut self, at: Pos, radius: i32, thought: ThoughtKind) {
        let now = self.tick;
        self.each_near(at, radius, |c| c.feelings.think(thought, now));
    }

    fn each_near(&mut self, at: Pos, radius: i32, mut act: impl FnMut(&mut super::Citizen)) {
        for index in 0..self.citizens.slot_count() {
            let Some(id) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(id).expect("live");
            if near(at, c.pos, radius) {
                act(c);
            }
        }
    }

    fn quench_area(&mut self, at: Pos, radius: i32) {
        let out: Vec<Pos> = self
            .fires
            .left
            .keys()
            .copied()
            .filter(|&p| near(at, p, radius))
            .collect();
        for p in out {
            self.fires.left.remove(&p);
        }
    }

    fn smite(&mut self, at: Pos, radius: i32, wound: Wound, points: u8) {
        let hit: Vec<_> = self
            .raiders
            .iter()
            .filter(|(_, r)| near(at, r.pos, radius))
            .map(|(id, _)| id)
            .collect();
        for id in hit {
            self.wound_raider(id, BodyPart::Torso, wound, points);
        }
    }

    fn wither(&mut self, at: Pos, radius: i32) {
        let dying: Vec<Pos> = self
            .plants
            .keys()
            .copied()
            .filter(|&p| near(at, p, radius))
            .collect();
        for p in dying {
            self.drop_plant(p);
        }
        self.plants_version += 1;
    }

    /// Teachers pass a spell to idle learners close by.
    pub(super) fn run_teaching(&mut self) {
        let mut lessons: Vec<(CitizenId, SpellId)> = Vec::new();
        let gifted: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(id, c)| c.idle() && self.has_aptitude(*id))
            .map(|(id, _)| id)
            .collect();
        for &teacher in &gifted {
            let t = self.citizens.get(teacher).expect("live");
            let known = t.spells;
            for &pupil in &gifted {
                if pupil == teacher || lessons.iter().any(|&(p, _)| p == pupil) {
                    continue;
                }
                let p = self.citizens.get(pupil).expect("live");
                let teaches = known.list().into_iter().find(|&s| !p.spells.knows(s));
                if near(t.pos, p.pos, TEACH_REACH)
                    && let Some(s) = teaches
                {
                    lessons.push((pupil, s));
                }
            }
        }
        for (pupil, spell) in lessons {
            self.learn_spell(pupil, spell);
        }
    }

    /// Someone with the gift arrives knowing one spell, drawn from their
    /// person; it is where the colony's first teacher comes from.
    pub(super) fn teach_gifted(&mut self, cid: CitizenId) {
        let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
            return;
        };
        let mut rng = Rng::mixed(u64::from(person).rotate_left(11) ^ FIRST_SPELL_SALT);
        let spell = SpellId((rng.next_u64() % SPELL_COUNT as u64) as u8);
        self.learn_spell(cid, spell);
    }

    /// A reader with the gift learns the spells an arcane book holds.
    pub(super) fn learn_from_arcane_book(&mut self, cid: CitizenId, book: BookId) {
        let Some(b) = self.people.lore.books.get(book as usize) else {
            return;
        };
        let spells: Vec<SpellId> = b
            .contents
            .iter()
            .filter_map(|k| match k {
                Knowledge::Arcane(s) if usize::from(*s) < SPELL_COUNT => Some(SpellId(*s as u8)),
                _ => None,
            })
            .collect();
        for s in spells {
            self.learn_spell(cid, s);
        }
    }

    pub(super) fn hash_spells(&self, h: &mut super::Fnv) {
        for (_, c) in self.citizens.iter() {
            h.write(u64::from(c.spells.bits()));
        }
    }
}
