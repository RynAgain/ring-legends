//! Bodies and care. A citizen's hurt is a short list of injuries, each on
//! one body part with a severity of 1 to [`MAX_SEVERITY`]. A cut that is
//! bad enough bleeds, and a bleeding injury worsens, a point a day at
//! most, until it clots, the citizen lies in a hospital bed or a doctor
//! binds it; one that reaches the top bleeds the citizen dead.
//! Injuries mend a point at a time, faster once treated and fastest
//! treated in a hospital bed. A bad leg slows, a bad arm leaves a citizen
//! unable to work or fight, and a bad enough head or torso kills.
//!
//! A hurt citizen who needs care walks to a free bed in a hospital zone.
//! A citizen marked as a doctor goes to the nearest patient who is not yet
//! treated and tends them where they lie.
//!
//! The rot is the other thing a doctor treats: a citizen whose corruption
//! has reached [`CORRUPTED_AT`] is sick, except the undead, who only rot
//! away. The sick go to hospital beds like the hurt. Each treatment eases
//! their corruption, by [`MEDICINE_EASE`] and one unit of medicine from
//! the stores, or by [`BARE_EASE`] when there is none.

use super::{CORRUPTED_AT, Citizen, CitizenId, Furniture, HEALTH, HURT_AT, World, ZoneKind};
use crate::{Death, Labors, Pos, Rng, material};

/// The worst an injury gets.
pub const MAX_SEVERITY: u8 = 5;
/// The most harm one part of a great beast takes.
pub(super) const BEAST_PART: u8 = 2 * MAX_SEVERITY;
/// A limb this hurt slows the citizen, and an arm this hurt cannot work.
pub const BAD_AT: u8 = 2;
/// A leg this hurt is crawled on.
const CRAWL_AT: u8 = 4;
/// Ticks between bleeding steps.
pub const BLEED_PERIOD: u64 = 250;
/// Chance per bleeding step that a cut clots on its own. Every blade wound
/// bleeds, and at this chance a raid leaves about as many dead as when four
/// in ten did not.
const CLOT_CHANCE: f32 = 0.65;
/// Ticks a doctor takes to treat a patient.
pub const TREAT_TICKS: u8 = 20;
/// Arcane levels that each shave a tick off a healing cast.
const CAST_FASTEST: u8 = 10;
/// Corruption a treatment takes off the sick with a unit of medicine.
pub const MEDICINE_EASE: u8 = 10;
/// Corruption a treatment takes off the sick with no medicine to give.
pub const BARE_EASE: u8 = 2;
/// Days an injury takes to mend a point: untreated, treated, and treated
/// in a hospital bed.
const MEND_DAYS: [u8; 3] = [3, 2, 1];
const BLEED_SALT: u64 = 0x3c6e_f372_fe94_f82b;
const HIT_SALT: u64 = 0xa54f_f53a_5f1d_36f1;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum BodyPart {
    Head,
    Torso,
    Arm,
    Leg,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Wound {
    Cut,
    Break,
    Burn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Injury {
    pub part: BodyPart,
    pub wound: Wound,
    pub severity: u8,
    pub bleeding: bool,
    pub treated: bool,
    /// Days resting toward the next point of mending.
    pub days: u8,
}

impl Injury {
    /// The injury in words, with no numbers.
    pub fn words(&self) -> String {
        let grade = match self.severity {
            0..=1 => "light ",
            2..=3 => "",
            _ => "grave ",
        };
        let what = match (self.wound, self.part) {
            (_, part) if self.bleeding => format!("bleeding {}", part_word(part)),
            (Wound::Cut, part) => format!("cut {}", part_word(part)),
            (Wound::Burn, part) => format!("burnt {}", part_word(part)),
            (Wound::Break, BodyPart::Head) => "cracked skull".to_string(),
            (Wound::Break, BodyPart::Torso) => "broken ribs".to_string(),
            (Wound::Break, part) => format!("broken {}", part_word(part)),
        };
        format!("{grade}{what}")
    }
}

fn part_word(part: BodyPart) -> &'static str {
    match part {
        BodyPart::Head => "head",
        BodyPart::Torso => "torso",
        BodyPart::Arm => "arm",
        BodyPart::Leg => "leg",
    }
}

/// What a citizen is doing about injuries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Care {
    /// Walking to, or lying in, a hospital bed.
    Patient { bed: Pos },
    /// Walking to a patient, or treating them.
    Doctor { patient: CitizenId, left: u8 },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Body {
    injuries: Vec<Injury>,
}

impl Body {
    pub fn injuries(&self) -> &[Injury] {
        &self.injuries
    }

    /// A body with one bad cut, for tests of what shows the hurt.
    pub fn wounded_for_tests() -> Body {
        Body {
            injuries: vec![Injury {
                part: BodyPart::Leg,
                wound: Wound::Cut,
                severity: MAX_SEVERITY,
                bleeding: false,
                treated: false,
                days: 0,
            }],
        }
    }

    pub fn is_whole(&self) -> bool {
        self.injuries.is_empty()
    }

    /// All severities added up.
    pub fn harm(&self) -> u8 {
        let sum: u32 = self.injuries.iter().map(|i| u32::from(i.severity)).sum();
        sum.min(u32::from(u8::MAX)) as u8
    }

    fn worst(&self, part: BodyPart) -> u8 {
        self.injuries
            .iter()
            .filter(|i| i.part == part)
            .map(|i| i.severity)
            .max()
            .unwrap_or(0)
    }

    /// Hurt enough to walk slower and to stay out of fights.
    pub fn hurt(&self) -> bool {
        self.harm() >= HURT_AT
    }

    /// Extra ticks a step takes: a bad leg or a bad hurt slows, a ruined
    /// leg more.
    pub fn slowness(&self) -> u32 {
        let leg = self.worst(BodyPart::Leg);
        if leg >= CRAWL_AT {
            2
        } else {
            u32::from(self.hurt() || leg >= BAD_AT)
        }
    }

    /// Whether the arms can still work.
    pub fn hands_free(&self) -> bool {
        self.worst(BodyPart::Arm) < BAD_AT
    }

    pub fn can_fight(&self) -> bool {
        !self.hurt() && self.hands_free()
    }

    /// How fast it bleeds: the severities of all that bleeds.
    pub fn bleeds(&self) -> u8 {
        let open = self.injuries.iter().filter(|i| i.bleeding);
        open.map(|i| i.severity).fold(0, u8::saturating_add)
    }

    pub fn is_bleeding(&self) -> bool {
        self.injuries.iter().any(|i| i.bleeding)
    }

    /// Bad enough to want a bed: bleeding, or a point past a scratch.
    pub fn needs_care(&self) -> bool {
        self.injuries
            .iter()
            .any(|i| i.bleeding || i.severity >= BAD_AT)
    }

    /// Bad enough, and not yet seen by a doctor.
    pub fn needs_doctor(&self) -> bool {
        self.injuries
            .iter()
            .any(|i| !i.treated && (i.bleeding || i.severity >= BAD_AT))
    }

    pub(super) fn lethal(&self) -> bool {
        self.worst(BodyPart::Head) >= MAX_SEVERITY
            || self.worst(BodyPart::Torso) >= MAX_SEVERITY
            || self.harm() >= HEALTH
            || self
                .injuries
                .iter()
                .any(|i| i.bleeding && i.severity >= MAX_SEVERITY)
    }

    /// Adds `damage` to the injury of that part and kind, or makes one.
    pub fn hurt_part(&mut self, part: BodyPart, wound: Wound, damage: u8) {
        self.add_harm(part, wound, damage, MAX_SEVERITY);
    }

    /// Stops every wound bleeding.
    pub(super) fn staunch(&mut self) {
        for i in &mut self.injuries {
            i.bleeding = false;
        }
    }

    /// The same for a great beast, each part of which takes
    /// [`BEAST_PART`] points whatever mix of blows deals them.
    pub(super) fn hurt_beast(&mut self, part: BodyPart, wound: Wound, damage: u8) {
        let on_part = self.injuries.iter().filter(|i| i.part == part);
        let room = BEAST_PART.saturating_sub(on_part.map(|i| i.severity).sum());
        if room > 0 {
            self.add_harm(part, wound, damage.min(room), BEAST_PART);
        }
    }

    fn add_harm(&mut self, part: BodyPart, wound: Wound, damage: u8, most: u8) {
        let at = self
            .injuries
            .iter()
            .position(|i| i.part == part && i.wound == wound);
        let injury = match at {
            Some(i) => &mut self.injuries[i],
            None => {
                self.injuries.push(Injury {
                    part,
                    wound,
                    severity: 0,
                    bleeding: false,
                    treated: false,
                    days: 0,
                });
                self.injuries.last_mut().expect("just pushed")
            }
        };
        injury.severity = injury.severity.saturating_add(damage).min(most);
        injury.treated = false;
        injury.days = 0;
        injury.bleeding |= wound == Wound::Cut && injury.severity >= BAD_AT;
    }

    /// Bleeding injuries worsen or clot.
    pub(super) fn bleed_step(&mut self, rng: &mut Rng) {
        for i in self.injuries.iter_mut().filter(|i| i.bleeding) {
            if rng.chance(CLOT_CHANCE) {
                i.bleeding = false;
            } else {
                i.severity = (i.severity + 1).min(MAX_SEVERITY);
            }
        }
    }

    /// A spell binds the injuries no worse than `cap`, as a doctor does.
    pub(super) fn bind(&mut self, cap: u8) {
        for i in self.injuries.iter_mut().filter(|i| i.severity <= cap) {
            i.bleeding = false;
            i.treated = true;
        }
    }

    /// A spell mends `points` of every injury no worse than `cap`, of the
    /// broken ones only when `breaks`.
    pub(super) fn ease(&mut self, breaks: bool, cap: u8, points: u8) {
        for i in &mut self.injuries {
            if i.severity <= cap && (!breaks || i.wound == Wound::Break) {
                i.severity -= points.min(i.severity);
                i.days = 0;
            }
        }
        self.injuries.retain(|i| i.severity > 0);
    }

    /// Whether a binding spell that reaches `cap` has an untreated bad
    /// injury to take.
    pub(super) fn bindable(&self, cap: u8) -> bool {
        self.injuries
            .iter()
            .any(|i| i.severity <= cap && !i.treated && (i.bleeding || i.severity >= BAD_AT))
    }

    /// Whether a mending spell that reaches `cap` has a bad injury to mend.
    pub(super) fn mendable(&self, breaks: bool, cap: u8) -> bool {
        self.injuries.iter().any(|i| {
            i.severity <= cap && i.severity >= BAD_AT && (!breaks || i.wound == Wound::Break)
        })
    }

    /// Lying in a hospital bed stops the bleeding; only a doctor's binding
    /// marks an injury treated.
    fn first_aid(&mut self) {
        for i in &mut self.injuries {
            i.bleeding = false;
        }
    }

    /// A doctor binds every injury: bleeding stops and mending speeds up.
    fn treat(&mut self) {
        for i in &mut self.injuries {
            i.bleeding = false;
            i.treated = true;
        }
    }

    /// A day passes: each injury that is not bleeding rests toward mending
    /// a point.
    fn mend_day(&mut self, in_hospital: bool) {
        for i in &mut self.injuries {
            if i.bleeding {
                continue;
            }
            i.days += 1;
            let rate = match (i.treated, in_hospital) {
                (true, true) => 2,
                (true, false) => 1,
                _ => 0,
            };
            if i.days >= MEND_DAYS[rate] {
                i.days = 0;
                i.severity -= 1;
            }
        }
        self.injuries.retain(|i| i.severity > 0);
    }

    /// A body with this much harm spread over torso, head and legs.
    #[cfg(test)]
    pub(crate) fn of_harm(harm: u8) -> Body {
        let mut body = Body::default();
        let mut left = harm;
        for part in [BodyPart::Torso, BodyPart::Head, BodyPart::Leg] {
            let n = left.min(MAX_SEVERITY - 1);
            if n > 0 {
                body.hurt_part(part, Wound::Break, n);
            }
            left -= n;
        }
        body
    }

    /// Mixes into the state hash.
    pub fn hash_word(&self) -> u64 {
        let mut h = self.injuries.len() as u64;
        for i in &self.injuries {
            h = h.rotate_left(7)
                ^ (i.part as u64)
                ^ (i.wound as u64) << 2
                ^ u64::from(i.severity) << 4
                ^ u64::from(i.bleeding) << 8
                ^ u64::from(i.treated) << 9
                ^ u64::from(i.days) << 10;
        }
        h
    }
}

/// Where a blow lands.
pub(super) fn random_part(rng: &mut Rng) -> BodyPart {
    let mut roll = rng.range_i32(0, 10) as u32;
    for (part, odds) in PART_ODDS {
        if roll < odds {
            return part;
        }
        roll -= odds;
    }
    unreachable!("the odds come to ten")
}

/// Blows in ten that land on each part.
pub(super) const PART_ODDS: [(BodyPart, u32); 4] = [
    (BodyPart::Head, 1),
    (BodyPart::Torso, 3),
    (BodyPart::Arm, 3),
    (BodyPart::Leg, 3),
];

impl Citizen {
    /// A marked doctor who can still do the work of medicine.
    fn is_doctor(&self) -> bool {
        self.doctor && self.labors.contains(Labors::MEDICINE)
    }

    /// Sick with the rot: corrupted past [`CORRUPTED_AT`], and not undead.
    pub fn sick(&self) -> bool {
        self.corruption >= CORRUPTED_AT && self.curse.is_none_or(|k| k.kind.lifts())
    }

    /// Wants a hospital bed: hurt enough, or sick.
    pub fn needs_care(&self) -> bool {
        self.body.needs_care() || self.sick()
    }

    /// Wants a doctor: an untreated injury, or sick.
    pub fn needs_doctor(&self) -> bool {
        self.body.needs_doctor() || self.sick()
    }
}

impl World {
    /// Hurts a citizen by `damage` on a random part, and kills them if
    /// that is the end of them. Returns whether they died.
    pub(super) fn wound_citizen(
        &mut self,
        cid: CitizenId,
        wound: Wound,
        damage: u8,
        cause: Death,
    ) -> bool {
        let mut rng = Rng::mixed(
            self.tick ^ HIT_SALT ^ u64::from(cid.index()).rotate_left(17) ^ u64::from(damage),
        );
        self.injure(cid, random_part(&mut rng), wound, damage, cause)
    }

    /// A blow that breaks and does not bleed, so alone it cannot be the end
    /// of anyone.
    pub(super) fn bruise_citizen(&mut self, cid: CitizenId, damage: u8, cause: Death) -> bool {
        self.wound_citizen(cid, Wound::Break, damage, cause)
    }

    /// Adds an injury, and kills the citizen if it is too much. Returns
    /// whether they died.
    pub(super) fn injure(
        &mut self,
        cid: CitizenId,
        part: BodyPart,
        wound: Wound,
        damage: u8,
        cause: Death,
    ) -> bool {
        let Some(c) = self.citizens.get_mut(cid) else {
            return false;
        };
        let (at, damage) = (c.pos, c.mind.soften(damage));
        c.body.hurt_part(part, wound, damage);
        let dead = c.body.lethal();
        self.splash(at, wound, damage);
        if dead {
            self.kill(cid, cause);
            return true;
        }
        false
    }

    /// Whether a doctor is among the citizens.
    pub fn has_doctor(&self) -> bool {
        self.citizens.iter().any(|(_, c)| c.doctor)
    }

    /// Units of medicine in the stores that no hauler has claimed.
    pub fn medicine_units(&self) -> u32 {
        self.piles
            .values()
            .filter(|p| p.material == material::MEDICINE)
            .map(|p| u32::from(p.amount.saturating_sub(p.reserved)))
            .sum()
    }

    /// Whether a hospital has a bed.
    pub fn has_hospital_bed(&self) -> bool {
        self.hospital_beds().next().is_some()
    }

    fn hospital_beds(&self) -> impl Iterator<Item = Pos> + '_ {
        let wards: Vec<_> = self
            .zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Hospital)
            .map(|(_, z)| &z.area)
            .collect();
        self.furniture
            .iter()
            .filter(|(_, f)| **f == Furniture::Bed)
            .map(|(&p, _)| p)
            .filter(move |&p| wards.iter().any(|a| a.contains(p)))
    }

    pub(super) fn in_hospital(&self, p: Pos) -> bool {
        self.zone_at(p)
            .is_some_and(|(_, z)| z.kind == ZoneKind::Hospital)
    }

    /// Bleeding injuries worsen or clot.
    pub(super) fn bleed(&mut self) {
        let mut dead = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(cid).expect("live");
            if !c.body.is_bleeding() {
                continue;
            }
            let mut rng = Rng::mixed(self.tick ^ BLEED_SALT ^ u64::from(cid.index()));
            c.body.bleed_step(&mut rng);
            if c.body.lethal() {
                dead.push(cid);
            }
        }
        for cid in dead {
            self.kill(cid, Death::Bled);
        }
        self.raiders_bleed();
    }

    /// Raiders' bleeding injuries worsen or clot too.
    fn raiders_bleed(&mut self) {
        let mut dead = Vec::new();
        for index in 0..self.raiders.slot_count() {
            let Some(id) = self.raiders.id_at(index) else {
                continue;
            };
            let r = self.raiders.get_mut(id).expect("live");
            if !r.body.is_bleeding() {
                continue;
            }
            let mut rng = Rng::mixed(self.tick ^ BLEED_SALT ^ u64::from(id.index()).rotate_left(9));
            r.body.bleed_step(&mut rng);
            if r.body.lethal() {
                dead.push(id);
            }
        }
        for id in dead {
            self.slay_raider(id);
        }
    }

    /// Injuries mend a day's worth.
    pub(super) fn heal_wounds(&mut self) {
        for index in 0..self.citizens.slot_count() {
            let Some(id) = self.citizens.id_at(index) else {
                continue;
            };
            let at = self.citizens.get(id).expect("live").pos;
            let in_hospital = self.in_hospital(at) && self.in_bed(at);
            let c = self.citizens.get_mut(id).expect("live");
            c.body.mend_day(in_hospital);
        }
    }

    pub(super) fn drop_care(&mut self, cid: CitizenId) {
        self.citizens.get_mut(cid).expect("live").care = None;
    }

    /// Sends the hurt to hospital beds, then doctors to the untreated.
    pub(super) fn assign_care(&mut self) {
        self.send_patients();
        self.send_doctors();
    }

    fn send_patients(&mut self) {
        // Finding the hospital beds is the costly part; skip it when no one is hurt.
        if !self
            .citizens
            .iter()
            .any(|(_, c)| c.care.is_none() && c.errand.is_none() && c.needs_care())
        {
            return;
        }
        let mut free: std::collections::BTreeSet<Pos> = self.hospital_beds().collect();
        if free.is_empty() {
            return;
        }
        for (_, c) in self.citizens.iter() {
            if let Some(Care::Patient { bed }) = c.care {
                free.remove(&bed);
            }
        }
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            if c.care.is_some() || c.errand.is_some() || !c.needs_care() || c.played {
                continue;
            }
            let start = c.pos;
            let beds: std::collections::BTreeSet<Pos> = free
                .iter()
                .copied()
                .filter(|&p| self.connected(start, p))
                .collect();
            if beds.is_empty() {
                continue;
            }
            self.abandon(cid);
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let found = self.search.best(&self.map, start, &mut path, 0, |p| {
                beds.contains(&p).then_some((0, ()))
            });
            let c = self.citizens.get_mut(cid).expect("live");
            c.path = path;
            if let Some((bed, _)) = found {
                c.care = Some(Care::Patient { bed });
                free.remove(&bed);
            } else {
                c.path.clear();
            }
        }
    }

    fn send_doctors(&mut self) {
        let mut claimed: std::collections::BTreeSet<CitizenId> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| match c.care {
                Some(Care::Doctor { patient, .. }) => Some(patient),
                _ => None,
            })
            .collect();
        for index in 0..self.citizens.slot_count() {
            let Some(doc) = self.citizens.id_at(index) else {
                continue;
            };
            let d = self.citizens.get(doc).expect("live");
            let free = d.care.is_none() && d.errand.is_none() && !d.played;
            let healer = !d.is_doctor() && d.idle() && Self::is_healer(d) && d.body.hands_free();
            if !(d.is_doctor() || healer)
                || !free
                || !(d.body.can_fight() || healer)
                || !(self.stage_of(doc) == crate::LifeStage::Adult
                    || healer && self.stage_of(doc) == crate::LifeStage::Elder)
                || healer && self.raider_near(d.pos)
            {
                continue;
            }
            let start = d.pos;
            let mut waiting: std::collections::BTreeMap<Pos, CitizenId> = Default::default();
            for (id, c) in self.citizens.iter() {
                let wanted = if healer {
                    self.healing_spell(doc, id).is_some()
                } else {
                    id != doc && c.needs_doctor()
                };
                if !claimed.contains(&id) && wanted && self.connected(start, c.pos) {
                    waiting.entry(c.pos).or_insert(id);
                }
            }
            if waiting.is_empty() {
                continue;
            }
            self.abandon(doc);
            let mut path = std::mem::take(&mut self.citizens.get_mut(doc).expect("live").path);
            let found = self.search.best(&self.map, start, &mut path, 0, |p| {
                waiting.contains_key(&p).then_some((0, ()))
            });
            let treat = if healer {
                u32::from(
                    TREAT_TICKS
                        - self
                            .citizens
                            .get(doc)
                            .expect("live")
                            .skills
                            .arcane()
                            .min(CAST_FASTEST),
                )
            } else {
                self.work_ticks(doc, Labors::MEDICINE, u32::from(TREAT_TICKS))
            };
            let d = self.citizens.get_mut(doc).expect("live");
            d.path = path;
            if let Some((at, _)) = found {
                let patient = waiting[&at];
                d.care = Some(Care::Doctor {
                    patient,
                    left: treat.min(u32::from(u8::MAX)) as u8,
                });
                claimed.insert(patient);
            } else {
                d.path.clear();
            }
        }
    }

    /// One tick of care for a citizen at the end of their path.
    pub(super) fn work_care(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let (at, care) = (c.pos, c.care.expect("called for care"));
        match care {
            Care::Patient { bed } => {
                if at != bed || !c.needs_care() {
                    self.drop_care(cid);
                } else if c.body.is_bleeding() {
                    self.citizens.get_mut(cid).expect("live").body.first_aid();
                }
            }
            Care::Doctor { patient, left } => {
                let Some(p) = self.citizens.get(patient).filter(|p| p.needs_doctor()) else {
                    self.drop_care(cid);
                    return;
                };
                let there = p.pos;
                let healer = !c.is_doctor() && Self::is_healer(c);
                if healer && self.raider_near(at) {
                    self.drop_care(cid);
                } else if at.z != there.z
                    || (at.x - there.x).abs() > 1
                    || (at.y - there.y).abs() > 1
                {
                    self.follow_patient(cid, there);
                } else if left > 1 {
                    self.practice(cid, Labors::MEDICINE);
                    self.citizens.get_mut(cid).expect("live").care = Some(Care::Doctor {
                        patient,
                        left: left - 1,
                    });
                } else {
                    if !healer {
                        self.treat_patient(patient);
                    } else if let Some(spell) = self.healing_spell(cid, patient) {
                        self.cast_spell(cid, spell);
                    }
                    self.drop_care(cid);
                }
            }
        }
    }

    /// A doctor's treatment: injuries are bound, and the sick take medicine
    /// from the stores when there is some.
    fn treat_patient(&mut self, patient: CitizenId) {
        let sick = self.citizens.get(patient).expect("live").sick();
        let ease = if sick && self.medicine_units() > 0 {
            self.take_goods(material::MEDICINE, 1);
            self.goods_version += 1;
            MEDICINE_EASE
        } else {
            BARE_EASE
        };
        let p = self.citizens.get_mut(patient).expect("live");
        p.body.treat();
        if sick {
            p.corruption = p.corruption.saturating_sub(ease);
        }
    }

    fn follow_patient(&mut self, doc: CitizenId, to: Pos) {
        let start = self.citizens.get(doc).expect("live").pos;
        let mut path = std::mem::take(&mut self.citizens.get_mut(doc).expect("live").path);
        let found = self.search.best(&self.map, start, &mut path, 0, |p| {
            (p == to).then_some((0, ()))
        });
        let d = self.citizens.get_mut(doc).expect("live");
        d.path = path;
        if found.is_none() {
            d.path.clear();
            d.care = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Command, Event, Map, Shape, Tile, material};

    fn at(x: i32) -> Pos {
        Pos::new(x, 5, 5)
    }

    /// A closed corridor of floor from x 2 to 16 with a citizen at each
    /// of `citizens`, and food and drink at the far end.
    fn ward(citizens: &[i32]) -> World {
        let mut map = Map::new(1, 1, 1, Tile::new(material::AIR, Shape::Open));
        let (sx, sy, _) = map.size();
        for z in 0..=6 {
            for y in 0..sy {
                for x in 0..sx {
                    map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Wall));
                }
            }
        }
        for x in 2..=15 {
            map.set(at(x), Tile::new(material::STONE, Shape::Floor));
        }
        map.reveal_from([at(2)]);
        let mut w = World::new(map);
        for &x in citizens {
            w.submit(Command::SpawnCitizen { at: at(x) });
        }
        for (m, x) in [(material::FOOD, 15), (material::DRINK, 14)] {
            w.submit(Command::AddGoods {
                at: at(x),
                material: m,
                amount: 100,
            });
        }
        w.apply_pending();
        w
    }

    fn ids(w: &World) -> Vec<CitizenId> {
        (0..w.citizens.slot_count())
            .filter_map(|i| w.citizens.id_at(i))
            .collect()
    }

    fn hurt(w: &mut World, id: CitizenId, part: BodyPart, wound: Wound, damage: u8) {
        w.citizens
            .get_mut(id)
            .unwrap()
            .body
            .hurt_part(part, wound, damage);
    }

    fn hospital(w: &mut World, beds: &[i32]) {
        w.submit(Command::SetZone {
            area: Area::new(at(beds[0]), at(*beds.last().unwrap())),
            zone: Some(ZoneKind::Hospital),
        });
        for &x in beds {
            w.submit(Command::PlaceFurniture {
                area: Area::single(at(x)),
                furniture: Furniture::Bed,
            });
        }
        w.apply_pending();
        assert!(w.has_hospital_bed());
    }

    fn run(w: &mut World, ticks: u64) {
        for _ in 0..ticks {
            w.step();
            w.check_invariants().unwrap();
        }
    }

    fn one(part: BodyPart, wound: Wound, severity: u8) -> Body {
        let mut b = Body::default();
        b.hurt_part(part, wound, severity);
        b
    }

    #[test]
    fn a_cut_bleeds_from_two_but_breaks_and_burns_never() {
        assert!(!one(BodyPart::Arm, Wound::Cut, 1).is_bleeding());
        assert!(one(BodyPart::Arm, Wound::Cut, 2).is_bleeding());
        assert!(!one(BodyPart::Arm, Wound::Break, 4).is_bleeding());
        assert!(!one(BodyPart::Leg, Wound::Burn, 5).is_bleeding());
        let mut b = one(BodyPart::Leg, Wound::Cut, 1);
        b.hurt_part(BodyPart::Leg, Wound::Cut, 1);
        assert!(b.is_bleeding(), "a worsening cut starts to bleed");
    }

    #[test]
    fn the_same_part_and_kind_merge_up_to_the_cap_and_new_damage_resets_care() {
        let mut b = one(BodyPart::Leg, Wound::Break, 2);
        b.hurt_part(BodyPart::Leg, Wound::Cut, 1);
        b.hurt_part(BodyPart::Arm, Wound::Break, 1);
        assert_eq!(b.injuries().len(), 3);
        b.hurt_part(BodyPart::Leg, Wound::Break, 9);
        assert_eq!(b.injuries().len(), 3);
        assert_eq!(b.injuries()[0].severity, MAX_SEVERITY);
        assert_eq!(b.harm(), MAX_SEVERITY + 1 + 1);
        b.treat();
        b.mend_day(false);
        assert!(b.injuries().iter().all(|i| i.treated && i.days == 1));
        b.hurt_part(BodyPart::Leg, Wound::Break, 1);
        let leg = b.injuries()[0];
        assert!(!leg.treated && leg.days == 0);
        assert!(b.injuries()[2].treated, "other injuries keep their care");
    }

    fn days_to_mend_a_point(treated: bool, in_hospital: bool) -> u8 {
        let mut b = one(BodyPart::Arm, Wound::Break, 3);
        if treated {
            b.treat();
        }
        for day in 1..=10 {
            b.mend_day(in_hospital);
            if b.harm() == 2 {
                return day;
            }
        }
        panic!("never mended");
    }

    #[test]
    fn injuries_mend_a_point_in_three_two_or_one_days() {
        assert_eq!(days_to_mend_a_point(false, false), 3);
        assert_eq!(days_to_mend_a_point(false, true), 3);
        assert_eq!(days_to_mend_a_point(true, false), 2);
        assert_eq!(days_to_mend_a_point(true, true), 1);
    }

    #[test]
    fn bleeding_never_mends_and_a_mended_injury_goes() {
        let mut b = one(BodyPart::Torso, Wound::Cut, 2);
        for _ in 0..30 {
            b.mend_day(true);
        }
        assert_eq!(b.harm(), 2);
        b.treat();
        assert!(!b.is_bleeding());
        b.mend_day(true);
        b.mend_day(true);
        assert!(b.is_whole(), "{:?}", b.injuries());
        assert_eq!(b.hash_word(), Body::default().hash_word());
    }

    #[test]
    fn a_bad_leg_slows_a_bad_arm_stops_work_and_hurt_stops_fighting() {
        let slow = |part, severity| one(part, Wound::Break, severity).slowness();
        assert_eq!(slow(BodyPart::Leg, 1), 0);
        assert_eq!(slow(BodyPart::Leg, 2), 1);
        assert_eq!(slow(BodyPart::Leg, 3), 1);
        assert_eq!(slow(BodyPart::Leg, 4), 2);
        assert_eq!(slow(BodyPart::Arm, 4), 0);
        assert!(one(BodyPart::Arm, Wound::Break, 1).hands_free());
        assert!(!one(BodyPart::Arm, Wound::Break, 2).hands_free());
        assert!(!one(BodyPart::Arm, Wound::Break, 2).can_fight());
        assert!(one(BodyPart::Leg, Wound::Break, 4).can_fight());
        let mut b = Body::default();
        b.hurt_part(BodyPart::Leg, Wound::Break, 1);
        b.hurt_part(BodyPart::Torso, Wound::Break, 1);
        b.hurt_part(BodyPart::Head, Wound::Break, 1);
        b.hurt_part(BodyPart::Arm, Wound::Break, 1);
        assert_eq!(b.harm(), HURT_AT - 1);
        assert!(b.can_fight());
        b.hurt_part(BodyPart::Leg, Wound::Burn, 1);
        assert!(b.hurt() && !b.can_fight());
        assert_eq!(b.slowness(), 1);
    }

    #[test]
    fn care_is_wanted_from_two_or_while_bleeding_and_doctors_skip_the_treated() {
        assert!(!one(BodyPart::Arm, Wound::Break, 1).needs_care());
        assert!(one(BodyPart::Arm, Wound::Break, 2).needs_care());
        assert!(one(BodyPart::Arm, Wound::Break, 2).needs_doctor());
        let mut b = one(BodyPart::Arm, Wound::Break, 2);
        b.treat();
        assert!(b.needs_care() && !b.needs_doctor());
    }

    #[test]
    fn head_torso_at_the_top_and_total_harm_kill_but_a_ruined_limb_does_not() {
        let mut w = ward(&[3, 4, 5, 6, 7]);
        let id = ids(&w);
        assert!(!w.injure(id[0], BodyPart::Head, Wound::Break, 4, Death::Slain));
        assert!(w.injure(id[0], BodyPart::Head, Wound::Break, 1, Death::Slain));
        assert!(!w.injure(id[1], BodyPart::Torso, Wound::Break, 4, Death::Slain));
        assert!(w.injure(id[1], BodyPart::Torso, Wound::Break, 1, Death::Slain));
        assert!(!w.injure(id[2], BodyPart::Leg, Wound::Break, 5, Death::Slain));
        assert!(!w.injure(id[2], BodyPart::Arm, Wound::Break, 4, Death::Slain));
        assert!(w.injure(id[2], BodyPart::Torso, Wound::Break, 1, Death::Slain));
        assert!(w.citizens.get(id[2]).is_none());
        assert!(!w.injure(id[3], BodyPart::Leg, Wound::Break, 5, Death::Slain));
        assert!(!w.injure(id[3], BodyPart::Arm, Wound::Break, 4, Death::Slain));
        assert!(w.injure(id[3], BodyPart::Torso, Wound::Burn, 1, Death::Slain));
        assert!(!w.injure(id[4], BodyPart::Arm, Wound::Break, 5, Death::Slain));
        assert!(w.citizens.contains(id[4]));
    }

    #[test]
    fn a_bleeding_injury_at_the_top_kills_at_once() {
        let mut w = ward(&[3]);
        let id = ids(&w)[0];
        assert!(w.injure(id, BodyPart::Leg, Wound::Cut, 5, Death::Slain));
    }

    #[test]
    fn a_bleeding_cut_worsens_or_clots_and_the_untreated_can_bleed_dead() {
        let mut bled = 0;
        let mut clotted = 0;
        for salt in 0..40u64 {
            let mut w = ward(&[3 + (salt % 8) as i32]);
            let id = ids(&w)[0];
            hurt(&mut w, id, BodyPart::Leg, Wound::Cut, 2);
            for step in 1..=12 {
                w.tick = salt * 1000 + step * BLEED_PERIOD;
                let before = w.citizens.get(id).map(|c| c.body.harm());
                w.bleed();
                let Some(c) = w.citizens.get(id) else {
                    bled += 1;
                    assert!(w.events().iter().any(|e| matches!(
                        e,
                        Event::CitizenDied {
                            cause: Death::Bled,
                            ..
                        }
                    )));
                    break;
                };
                if !c.body.is_bleeding() {
                    clotted += 1;
                    assert_eq!(Some(c.body.harm()), before, "a clot does not worsen it");
                    break;
                }
                assert_eq!(Some(c.body.harm()), before.map(|h| h + 1));
            }
        }
        assert!(bled > 0 && clotted > 0, "{bled} bled, {clotted} clotted");
        assert_eq!(bled + clotted, 40);
    }

    #[test]
    fn bleeding_is_the_same_for_the_same_tick() {
        let make = || {
            let mut w = ward(&[3]);
            let id = ids(&w)[0];
            hurt(&mut w, id, BodyPart::Torso, Wound::Cut, 2);
            w.tick = 350;
            w.bleed();
            w.state_hash()
        };
        assert_eq!(make(), make());
    }

    #[test]
    fn the_hurt_go_to_a_free_hospital_bed_never_two_to_one() {
        let mut w = ward(&[3, 4, 5]);
        hospital(&mut w, &[9, 11]);
        for id in ids(&w) {
            hurt(&mut w, id, BodyPart::Leg, Wound::Break, 2);
        }
        run(&mut w, 400);
        let mut at_bed: Vec<Pos> = ids(&w)
            .iter()
            .filter_map(|&id| w.citizens.get(id))
            .filter_map(|c| match c.care {
                Some(Care::Patient { bed }) => Some(bed),
                _ => None,
            })
            .collect();
        at_bed.sort();
        assert_eq!(at_bed, [at(9), at(11)], "two beds, two patients");
        let lying = ids(&w)
            .iter()
            .filter_map(|&id| w.citizens.get(id))
            .filter(|c| c.pos == at(9) || c.pos == at(11))
            .count();
        assert_eq!(lying, 2);
    }

    #[test]
    fn an_unhurt_citizen_is_never_sent_to_a_hospital_bed_and_a_hurt_one_is() {
        let mut w = ward(&[3]);
        hospital(&mut w, &[9]);
        let id = ids(&w)[0];
        let mut path = Vec::new();
        assert_eq!(w.find_bed(id, at(3), &mut path).0, None);
        hurt(&mut w, id, BodyPart::Leg, Wound::Break, 2);
        assert_eq!(w.find_bed(id, at(3), &mut path).0, Some(at(9)));
        let mut scratch = ward(&[3]);
        hospital(&mut scratch, &[9]);
        let id = ids(&scratch)[0];
        hurt(&mut scratch, id, BodyPart::Leg, Wound::Break, 1);
        assert_eq!(scratch.find_bed(id, at(3), &mut path).0, None, "a scratch");
    }

    #[test]
    fn a_patient_heals_faster_in_a_hospital_bed_once_treated() {
        let mut w = ward(&[9]);
        hospital(&mut w, &[9]);
        let id = ids(&w)[0];
        hurt(&mut w, id, BodyPart::Arm, Wound::Break, 3);
        w.citizens.get_mut(id).unwrap().body.treat();
        w.heal_wounds();
        assert_eq!(w.citizens.get(id).unwrap().body.harm(), 2, "one day abed");
        let mut away = ward(&[4]);
        hospital(&mut away, &[9]);
        let id = ids(&away)[0];
        hurt(&mut away, id, BodyPart::Arm, Wound::Break, 3);
        away.citizens.get_mut(id).unwrap().body.treat();
        away.heal_wounds();
        assert_eq!(away.citizens.get(id).unwrap().body.harm(), 3, "not abed");
    }

    fn doctor(w: &mut World, id: CitizenId, on: bool) {
        w.submit(Command::SetDoctor { citizen: id, on });
        w.apply_pending();
    }

    #[test]
    fn a_doctor_walks_to_the_untreated_and_treats_them_in_twenty_ticks() {
        let mut w = ward(&[3, 12]);
        let (doc, patient) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        hurt(&mut w, patient, BodyPart::Leg, Wound::Cut, 2);
        assert!(w.citizens.get(patient).unwrap().body.is_bleeding());
        let mut treated_at = None;
        for t in 0..300u64 {
            w.step();
            let Some(p) = w.citizens.get(patient) else {
                break;
            };
            if p.body.injuries().iter().all(|i| i.treated) {
                treated_at = Some(t);
                break;
            }
        }
        let treated_at = treated_at.expect("treated");
        assert!(treated_at >= u64::from(TREAT_TICKS), "{treated_at}");
        let p = w.citizens.get(patient).unwrap();
        assert!(!p.body.is_bleeding());
        assert_eq!(w.citizens.get(doc).unwrap().care, None);
    }

    #[test]
    fn a_doctor_does_not_treat_themselves_or_the_claimed_or_with_hurt_arms() {
        let mut w = ward(&[3]);
        let doc = ids(&w)[0];
        doctor(&mut w, doc, true);
        hurt(&mut w, doc, BodyPart::Leg, Wound::Break, 2);
        run(&mut w, 100);
        assert_eq!(w.citizens.get(doc).unwrap().care, None, "not themselves");

        let mut w = ward(&[3, 4, 14]);
        let (a, b, patient) = (ids(&w)[0], ids(&w)[1], ids(&w)[2]);
        doctor(&mut w, a, true);
        doctor(&mut w, b, true);
        hurt(&mut w, patient, BodyPart::Leg, Wound::Break, 2);
        w.assign_care();
        let cares: Vec<_> = [a, b]
            .into_iter()
            .filter(|&d| matches!(w.citizens.get(d).unwrap().care, Some(Care::Doctor { .. })))
            .collect();
        assert_eq!(cares.len(), 1, "one doctor a patient");

        let mut w = ward(&[3, 14]);
        let (doc, patient) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        hurt(&mut w, doc, BodyPart::Arm, Wound::Break, 2);
        hurt(&mut w, patient, BodyPart::Leg, Wound::Break, 2);
        w.assign_care();
        assert_eq!(w.citizens.get(doc).unwrap().care, None, "arms hurt");
    }

    #[test]
    fn taking_the_flag_or_the_patient_away_drops_the_care() {
        let mut w = ward(&[3, 14]);
        let (doc, patient) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        hurt(&mut w, patient, BodyPart::Leg, Wound::Break, 2);
        w.assign_care();
        assert!(w.citizens.get(doc).unwrap().care.is_some());
        doctor(&mut w, doc, false);
        assert_eq!(w.citizens.get(doc).unwrap().care, None);
        assert!(!w.has_doctor());

        doctor(&mut w, doc, true);
        w.assign_care();
        assert!(w.citizens.get(doc).unwrap().care.is_some());
        w.kill(patient, Death::Slain);
        run(&mut w, 40);
        assert_eq!(w.citizens.get(doc).unwrap().care, None);
    }

    #[test]
    fn a_doctor_follows_a_patient_who_moves() {
        let mut w = ward(&[3, 14]);
        let (doc, patient) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        hurt(&mut w, patient, BodyPart::Leg, Wound::Break, 2);
        w.assign_care();
        run(&mut w, 5);
        w.citizens.get_mut(patient).unwrap().pos = at(4);
        w.citizens.get_mut(patient).unwrap().path.clear();
        run(&mut w, 120);
        let p = w.citizens.get(patient).unwrap();
        assert!(p.body.injuries().iter().all(|i| i.treated));
    }

    #[test]
    fn without_a_doctor_a_cut_can_bleed_out_and_with_one_it_is_survived() {
        let outcome = |with_doctor: bool, seed: u64| {
            let mut w = ward(&[3, 4]);
            let (doc, patient) = (ids(&w)[0], ids(&w)[1]);
            w.tick = seed * 7919;
            if with_doctor {
                doctor(&mut w, doc, true);
            }
            hurt(&mut w, patient, BodyPart::Torso, Wound::Cut, 3);
            run(&mut w, 1200);
            w.citizens.contains(patient)
        };
        let alone = (0..40).filter(|&s| !outcome(false, s)).count();
        let tended = (0..12).filter(|&s| !outcome(true, s)).count();
        assert!(alone > 0, "someone bleeds out untended");
        assert_eq!(tended, 0, "a doctor beside them saves a mid cut");
    }

    #[test]
    fn an_untreated_minor_cut_leaves_a_day_to_find_help() {
        for seed in 0..60u64 {
            let mut w = ward(&[3]);
            let id = ids(&w)[0];
            w.tick = seed * 7919;
            hurt(&mut w, id, BodyPart::Arm, Wound::Cut, 2);
            run(&mut w, crate::DAY_TICKS);
            assert!(w.citizens.contains(id), "seed {seed} bled out inside a day");
        }
    }

    #[test]
    fn a_bleeding_patient_who_reaches_a_hospital_bed_stops_bleeding_untreated() {
        let mut w = ward(&[3]);
        hospital(&mut w, &[14]);
        let id = ids(&w)[0];
        hurt(&mut w, id, BodyPart::Leg, Wound::Break, 2);
        for _ in 0..400 {
            w.step();
            if w.citizens.get(id).unwrap().pos == at(14) {
                break;
            }
        }
        assert_eq!(w.citizens.get(id).unwrap().pos, at(14), "walked to the bed");
        hurt(&mut w, id, BodyPart::Arm, Wound::Cut, 2);
        assert!(w.citizens.get(id).unwrap().body.is_bleeding());
        w.step();
        let c = w.citizens.get(id).unwrap();
        assert!(!c.body.is_bleeding(), "still bleeding in bed");
        assert!(c.body.needs_doctor(), "first aid is not a doctor's binding");
        assert!(c.body.injuries().iter().all(|i| !i.treated));
    }

    #[test]
    fn a_doctor_heals_faster_than_the_bed_alone() {
        let day = |treated: bool| {
            let mut w = ward(&[9]);
            hospital(&mut w, &[9]);
            let id = ids(&w)[0];
            hurt(&mut w, id, BodyPart::Arm, Wound::Cut, 3);
            let b = &mut w.citizens.get_mut(id).unwrap().body;
            if treated {
                b.treat();
            } else {
                b.first_aid();
            }
            for _ in 0..3 {
                w.heal_wounds();
            }
            w.citizens.get(id).unwrap().body.harm()
        };
        assert_eq!(day(false), 2, "the bed alone: a point in three days");
        assert_eq!(day(true), 0, "a doctor and the bed: a point a day");
    }

    #[test]
    fn injuries_care_and_the_hospital_are_saved_and_hashed() {
        let mut w = ward(&[3, 4]);
        hospital(&mut w, &[9]);
        let (a, b) = (ids(&w)[0], ids(&w)[1]);
        let clean = w.state_hash();
        hurt(&mut w, a, BodyPart::Leg, Wound::Cut, 2);
        let hurt_hash = w.state_hash();
        assert_ne!(clean, hurt_hash);
        doctor(&mut w, b, true);
        assert_ne!(w.state_hash(), hurt_hash, "the doctor flag counts");
        w.assign_care();
        let with_care = w.state_hash();
        assert!(w.citizens.get(a).unwrap().care.is_some());
        assert_ne!(with_care, hurt_hash);
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.state_hash(), with_care);
        let ca = loaded.citizens.get(a).unwrap();
        assert_eq!(ca.body, w.citizens.get(a).unwrap().body);
        assert_eq!(ca.care, w.citizens.get(a).unwrap().care);
        assert!(loaded.citizens.get(b).unwrap().doctor);
        assert!(loaded.has_hospital_bed());
        let (mut x, mut y) = (w, loaded);
        run(&mut x, 300);
        run(&mut y, 300);
        assert_eq!(x.state_hash(), y.state_hash());
    }

    #[test]
    fn injury_words_carry_no_numbers() {
        let b = one(BodyPart::Torso, Wound::Break, 5);
        assert_eq!(b.injuries()[0].words(), "grave broken ribs");
        assert_eq!(
            one(BodyPart::Arm, Wound::Cut, 1).injuries()[0].words(),
            "light cut arm"
        );
        assert_eq!(
            one(BodyPart::Leg, Wound::Cut, 2).injuries()[0].words(),
            "bleeding leg"
        );
        assert_eq!(
            one(BodyPart::Head, Wound::Break, 3).injuries()[0].words(),
            "cracked skull"
        );
        assert_eq!(
            one(BodyPart::Arm, Wound::Burn, 3).injuries()[0].words(),
            "burnt arm"
        );
    }

    #[test]
    fn a_body_is_whole_until_hurt() {
        let mut b = Body::default();
        assert!(b.is_whole());
        b.hurt_part(BodyPart::Arm, Wound::Cut, 1);
        assert!(!b.is_whole());
    }

    #[test]
    fn the_body_hash_is_fixed_by_each_injury_field() {
        let inj = |part, wound, severity, bleeding, treated, days| Injury {
            part,
            wound,
            severity,
            bleeding,
            treated,
            days,
        };
        let bodies = [
            vec![],
            vec![inj(BodyPart::Leg, Wound::Burn, 3, false, false, 0)],
            vec![inj(BodyPart::Arm, Wound::Break, 2, false, true, 0)],
            vec![inj(BodyPart::Head, Wound::Cut, 1, true, false, 1)],
            vec![inj(BodyPart::Torso, Wound::Cut, 4, false, false, 2)],
            vec![
                inj(BodyPart::Torso, Wound::Break, 5, true, true, 3),
                inj(BodyPart::Head, Wound::Burn, 2, false, false, 1),
            ],
        ];
        let got: Vec<u64> = bodies
            .into_iter()
            .map(|injuries| Body { injuries }.hash_word())
            .collect();
        assert_eq!(got, [0, 187, 678, 1424, 2241, 470696]);
    }

    #[test]
    fn blows_land_on_every_part_by_the_roll() {
        let mut counts = [0; 4];
        let mut rng = Rng::new(9);
        for _ in 0..10_000 {
            counts[random_part(&mut rng) as usize] += 1;
        }
        for (got, want) in counts.into_iter().zip([1000i32, 3000, 3000, 3000]) {
            assert!((got - want).abs() < 200, "{counts:?}");
        }
    }

    #[test]
    fn a_part_of_a_beast_takes_ten_points_from_one_kind_of_blow_or_two() {
        let mut one = Body::default();
        let mut two = Body::default();
        for i in 0..20 {
            one.hurt_beast(BodyPart::Leg, Wound::Cut, 3);
            let wound = if i % 2 == 0 { Wound::Cut } else { Wound::Break };
            two.hurt_beast(BodyPart::Leg, wound, 3);
        }
        assert_eq!((one.harm(), two.harm()), (BEAST_PART, BEAST_PART));
        one.hurt_beast(BodyPart::Head, Wound::Cut, 250);
        assert_eq!(one.harm(), 2 * BEAST_PART);
    }

    #[test]
    fn a_blow_reports_whether_it_killed() {
        let mut w = ward(&[5, 6]);
        let [a, b] = ids(&w)[..] else { panic!() };
        assert!(!w.wound_citizen(a, Wound::Cut, 1, Death::OldAge));
        assert!(w.citizens.get(a).is_some());
        assert!(!w.citizens.get(a).unwrap().body.is_whole());
        assert!(w.wound_citizen(b, Wound::Cut, 200, Death::OldAge));
        assert!(w.citizens.get(b).is_none());
    }

    use super::super::needs::Errand;
    use super::super::rooms::Zone;
    use super::super::testkit::{self, Z};
    use crate::Need;

    fn hall_bed(w: &mut World, p: Pos, hospital: bool) {
        w.furniture.insert(p, Furniture::Bed);
        if hospital {
            w.zones.insert(Zone {
                kind: ZoneKind::Hospital,
                area: Area::single(p),
                owner: None,
                locked: false,
                shared: Vec::new(),
                filter: None,
                priority: 0,
                guild: None,
            });
        }
    }

    fn walker(w: &mut World, x: i32, y: i32) -> CitizenId {
        testkit::citizen(w, x, y)
    }

    fn hurt_cut(w: &mut World, id: CitizenId) {
        hurt(w, id, BodyPart::Leg, Wound::Cut, 2);
    }

    fn needing_care(w: &mut World, id: CitizenId) {
        hurt(w, id, BodyPart::Arm, Wound::Break, 2);
    }

    #[test]
    fn a_bed_counts_only_inside_a_hospital() {
        let mut w = testkit::hall();
        assert!(!w.has_hospital_bed());
        hall_bed(&mut w, Pos::new(3, 3, Z), false);
        assert!(!w.has_hospital_bed(), "a bed outside a hospital");
        assert!(!w.in_hospital(Pos::new(3, 3, Z)));
        hall_bed(&mut w, Pos::new(5, 3, Z), true);
        assert!(w.has_hospital_bed());
        assert!(w.in_hospital(Pos::new(5, 3, Z)));
    }

    #[test]
    fn a_doctor_is_found_among_the_citizens() {
        let mut w = testkit::hall();
        let id = walker(&mut w, 3, 3);
        assert!(!w.has_doctor());
        w.citizens.get_mut(id).unwrap().doctor = true;
        assert!(w.has_doctor());
    }

    #[test]
    fn mending_in_a_hospital_needs_a_bed_in_it() {
        let mut w = testkit::hall();
        let on_ward_bed = walker(&mut w, 3, 3);
        let on_floor_of_ward = walker(&mut w, 5, 3);
        let on_other_bed = walker(&mut w, 7, 3);
        hall_bed(&mut w, Pos::new(3, 3, Z), true);
        w.zones.insert(Zone {
            kind: ZoneKind::Hospital,
            area: Area::single(Pos::new(5, 3, Z)),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: None,
        });
        hall_bed(&mut w, Pos::new(7, 3, Z), false);
        for id in [on_ward_bed, on_floor_of_ward, on_other_bed] {
            hurt(&mut w, id, BodyPart::Arm, Wound::Break, 3);
            w.citizens.get_mut(id).unwrap().body.treat();
        }
        w.heal_wounds();
        let harm = |id| w.citizens.get(id).unwrap().body.harm();
        assert_eq!(harm(on_ward_bed), 2);
        assert_eq!(harm(on_floor_of_ward), 3);
        assert_eq!(harm(on_other_bed), 3);
    }

    #[test]
    fn the_hurt_who_are_busy_or_not_hurt_enough_stay_put() {
        let mut w = testkit::hall();
        hall_bed(&mut w, Pos::new(20, 8, Z), true);
        let doc_patient = walker(&mut w, 1, 1);
        let errand = walker(&mut w, 2, 1);
        let scratched = walker(&mut w, 3, 1);
        let free = walker(&mut w, 4, 1);
        let other = walker(&mut w, 5, 1);
        for id in [doc_patient, errand, free] {
            needing_care(&mut w, id);
        }
        hurt(&mut w, scratched, BodyPart::Arm, Wound::Break, 1);
        w.citizens.get_mut(doc_patient).unwrap().care = Some(Care::Doctor {
            patient: other,
            left: 5,
        });
        w.citizens.get_mut(errand).unwrap().errand = Some(Errand {
            need: Need::Sleep,
            at: Pos::new(9, 9, Z),
        });
        w.send_patients();
        let care = |id| w.citizens.get(id).unwrap().care;
        assert_eq!(
            care(doc_patient),
            Some(Care::Doctor {
                patient: other,
                left: 5
            })
        );
        assert_eq!(care(errand), None);
        assert_eq!(care(scratched), None);
        assert_eq!(
            care(free),
            Some(Care::Patient {
                bed: Pos::new(20, 8, Z)
            })
        );
    }

    #[test]
    fn a_doctor_leaves_the_claimed_and_the_busy_alone() {
        let mut w = testkit::hall();
        let patient = walker(&mut w, 20, 8);
        needing_care(&mut w, patient);
        let first = walker(&mut w, 1, 1);
        let second = walker(&mut w, 2, 1);
        let errand = walker(&mut w, 3, 1);
        let nursing = walker(&mut w, 4, 1);
        for id in [first, second, errand, nursing] {
            w.citizens.get_mut(id).unwrap().doctor = true;
        }
        let claim = Care::Doctor {
            patient,
            left: TREAT_TICKS,
        };
        w.citizens.get_mut(first).unwrap().care = Some(claim);
        w.citizens.get_mut(errand).unwrap().errand = Some(Errand {
            need: Need::Sleep,
            at: Pos::new(9, 9, Z),
        });
        let bed = Care::Patient {
            bed: Pos::new(9, 9, Z),
        };
        w.citizens.get_mut(nursing).unwrap().care = Some(bed);
        w.send_doctors();
        let care = |id| w.citizens.get(id).unwrap().care;
        assert_eq!(care(first), Some(claim));
        assert_eq!(care(second), None, "already claimed");
        assert_eq!(care(errand), None);
        assert_eq!(care(nursing), Some(bed));
    }

    #[test]
    fn a_doctor_on_an_errand_or_nursing_does_not_take_a_waiting_patient() {
        let mut w = testkit::hall();
        let patient = walker(&mut w, 20, 8);
        needing_care(&mut w, patient);
        let errand = walker(&mut w, 3, 1);
        let nursing = walker(&mut w, 4, 1);
        for id in [errand, nursing] {
            w.citizens.get_mut(id).unwrap().doctor = true;
        }
        w.citizens.get_mut(errand).unwrap().errand = Some(Errand {
            need: Need::Sleep,
            at: Pos::new(9, 9, Z),
        });
        let bed = Care::Patient {
            bed: Pos::new(9, 9, Z),
        };
        w.citizens.get_mut(nursing).unwrap().care = Some(bed);
        w.send_doctors();
        let care = |id| w.citizens.get(id).unwrap().care;
        assert_eq!(care(errand), None);
        assert_eq!(care(nursing), Some(bed));
    }

    #[test]
    fn a_free_doctor_takes_an_unclaimed_patient() {
        let mut w = testkit::hall();
        let patient = walker(&mut w, 20, 8);
        needing_care(&mut w, patient);
        let doc = walker(&mut w, 1, 1);
        w.citizens.get_mut(doc).unwrap().doctor = true;
        w.send_doctors();
        assert_eq!(
            w.citizens.get(doc).unwrap().care,
            Some(Care::Doctor {
                patient,
                left: TREAT_TICKS
            })
        );
    }

    #[test]
    fn a_patient_keeps_the_bed_only_while_lying_in_it_and_hurt() {
        let bed = Pos::new(3, 3, Z);
        let mut w = testkit::hall();
        let lying = walker(&mut w, 3, 3);
        let walking = walker(&mut w, 6, 3);
        let healed = walker(&mut w, 3, 3);
        for id in [lying, walking] {
            needing_care(&mut w, id);
        }
        for id in [lying, walking, healed] {
            w.citizens.get_mut(id).unwrap().care = Some(Care::Patient { bed });
            w.work_care(id);
        }
        assert_eq!(
            w.citizens.get(lying).unwrap().care,
            Some(Care::Patient { bed })
        );
        assert_eq!(w.citizens.get(walking).unwrap().care, None);
        assert_eq!(w.citizens.get(healed).unwrap().care, None);
    }

    /// A doctor at `doc` with `left` ticks of work, and a patient at
    /// `patient`; the doctor's care afterwards.
    fn treat_step(doc: Pos, patient: Pos, left: u8) -> (Option<Care>, bool, usize) {
        let mut w = testkit::hall();
        let d = w.add_citizen(doc, None);
        let p = w.add_citizen(patient, None);
        needing_care(&mut w, p);
        w.citizens.get_mut(d).unwrap().care = Some(Care::Doctor { patient: p, left });
        w.work_care(d);
        let c = w.citizens.get(d).unwrap();
        let treated = w.citizens.get(p).unwrap().body.injuries()[0].treated;
        (c.care, treated, c.path.len())
    }

    #[test]
    fn a_doctor_beside_the_patient_counts_down_then_treats() {
        let patient = Pos::new(11, 8, Z);
        let doc = |dx, dy| Pos::new(11 + dx, 8 + dy, Z);
        for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1)] {
            let (care, treated, _) = treat_step(doc(dx, dy), patient, 3);
            let p = patient;
            assert_eq!(
                care,
                Some(Care::Doctor {
                    patient: care_patient(care),
                    left: 2
                }),
                "{dx} {dy} {p:?}"
            );
            assert!(!treated);
        }
        let (care, treated, _) = treat_step(doc(1, 0), patient, 2);
        assert!(matches!(care, Some(Care::Doctor { left: 1, .. })));
        assert!(!treated);
        let (care, treated, _) = treat_step(doc(1, 0), patient, 1);
        assert_eq!(care, None);
        assert!(treated);
    }

    fn care_patient(care: Option<Care>) -> CitizenId {
        match care {
            Some(Care::Doctor { patient, .. }) => patient,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_doctor_out_of_reach_follows_instead_of_treating() {
        let patient = Pos::new(12, 8, Z);
        for (dx, dy) in [(2, 0), (-2, 0), (0, 2), (0, -2), (-5, 0), (0, 5)] {
            let doc = Pos::new(12 + dx, 8 + dy, Z);
            let (care, treated, path) = treat_step(doc, patient, 3);
            assert!(
                matches!(care, Some(Care::Doctor { left: 3, .. })),
                "{dx} {dy}"
            );
            assert!(!treated);
            assert!(path > 0, "{dx} {dy} walks");
        }
        let (care, treated, _) = treat_step(Pos::new(12, 8, Z + 1), patient, 3);
        assert_eq!(care, None, "no way up to another level");
        assert!(!treated);
    }

    #[test]
    fn blows_fall_by_tick_citizen_and_damage() {
        let mut out = String::new();
        for tick in [0u64, 1, 7, 100, 1234, 99_999, 1 << 20, 3_000_017] {
            for index in 0..3 {
                for damage in 1..=3u8 {
                    let mut w = testkit::hall();
                    let ids: Vec<_> = (0..3).map(|i| testkit::citizen(&mut w, i, 0)).collect();
                    w.tick = tick;
                    w.wound_citizen(ids[index], Wound::Cut, damage, Death::Slain);
                    let i = w.citizens.get(ids[index]).unwrap().body.injuries()[0];
                    out.push(match i.part {
                        BodyPart::Head => 'h',
                        BodyPart::Torso => 't',
                        BodyPart::Arm => 'a',
                        BodyPart::Leg => 'l',
                    });
                }
            }
        }
        assert_eq!(
            out,
            "alhtlhthalhlahllahhtalaathllltttlhllhlltlaalallttttahtlathattttataaaaalt"
        );
    }

    #[test]
    fn bleeding_steps_fall_by_tick_and_citizen() {
        let mut out = String::new();
        for tick in [0u64, 50, 100, 350, 1234, 5000, 99_950, 1 << 20, 3_000_050] {
            let mut w = testkit::hall();
            let ids: Vec<_> = (0..6).map(|i| testkit::citizen(&mut w, i, 0)).collect();
            for &id in &ids {
                hurt_cut(&mut w, id);
            }
            w.tick = tick;
            w.bleed();
            for &id in &ids {
                let i = w.citizens.get(id).unwrap().body.injuries()[0];
                out.push_str(&format!(
                    "{}{}",
                    i.severity,
                    if i.bleeding { 'b' } else { 'c' }
                ));
            }
            out.push(' ');
        }
        assert_eq!(
            out,
            "2c2c2c2c3b3b 2c2c2c2c3b2c 3b2c3b3b3b3b 2c3b2c3b2c2c 2c2c2c2c3b2c 2c2c2c3b2c3b 2c2c2c2c2c2c 2c2c2c3b2c2c 2c2c2c3b2c2c "
        );
    }

    #[test]
    fn the_hash_tells_two_injuries_with_care_and_days_apart() {
        let injury = |days| Injury {
            part: BodyPart::Head,
            wound: Wound::Cut,
            severity: 1,
            bleeding: false,
            treated: false,
            days,
        };
        let body = Body {
            injuries: vec![injury(0), injury(2)],
        };
        assert_eq!(body.hash_word(), 32784);
    }

    fn rot(w: &mut World, id: CitizenId, corruption: u8) {
        w.citizens.get_mut(id).unwrap().corruption = corruption;
    }

    fn medicine(w: &mut World, at_x: i32, amount: u16) {
        w.submit(Command::AddGoods {
            at: at(at_x),
            material: material::MEDICINE,
            amount,
        });
        w.apply_pending();
    }

    fn corruption(w: &World, id: CitizenId) -> u8 {
        w.citizens.get(id).unwrap().corruption
    }

    #[test]
    fn the_rot_is_sickness_from_the_sickened_mark_but_not_for_the_undead() {
        let mut w = ward(&[3, 4, 5]);
        let [a, b, c] = [ids(&w)[0], ids(&w)[1], ids(&w)[2]];
        rot(&mut w, a, CORRUPTED_AT - 1);
        rot(&mut w, b, CORRUPTED_AT);
        let sick = |w: &World, id| w.citizens.get(id).unwrap().sick();
        assert!(!sick(&w, a));
        assert!(sick(&w, b));
        let curse = |kind| crate::Curse {
            kind,
            days: 0,
            cure: 0,
            raised_from: None,
        };
        w.citizens.get_mut(b).unwrap().curse = Some(curse(crate::CurseKind::Vampire));
        assert!(sick(&w, b), "a curse that Wardings lift can be nursed");
        w.citizens.get_mut(b).unwrap().curse = Some(curse(crate::CurseKind::Undead));
        assert!(!sick(&w, b), "the undead only rot away");
        rot(&mut w, c, 90);
        let c = w.citizens.get(c).unwrap();
        assert!(c.needs_care() && c.needs_doctor());
        let b = w.citizens.get(b).unwrap();
        assert!(!b.needs_care() && !b.needs_doctor());
    }

    #[test]
    fn a_sick_citizen_walks_to_a_hospital_bed_and_stays_while_sick() {
        let mut w = ward(&[3, 6]);
        hospital(&mut w, &[10, 11]);
        let (sick, well) = (ids(&w)[0], ids(&w)[1]);
        rot(&mut w, sick, 40);
        run(&mut w, 200);
        let c = w.citizens.get(sick).unwrap();
        assert_eq!(c.pos, at(10), "the sick lie in the hospital bed");
        assert_eq!(c.care, Some(Care::Patient { bed: at(10) }));
        assert_eq!(corruption(&w, sick), 40, "no doctor, no cure");
        let c = w.citizens.get(well).unwrap();
        assert_eq!(c.care, None);
        assert!(c.pos != at(10) && c.pos != at(11), "the well keep out");
    }

    #[test]
    fn a_sick_and_a_wounded_citizen_take_a_bed_each() {
        let mut w = ward(&[3, 4]);
        hospital(&mut w, &[10, 11]);
        let (sick, wounded) = (ids(&w)[0], ids(&w)[1]);
        rot(&mut w, sick, 40);
        hurt(&mut w, wounded, BodyPart::Leg, Wound::Break, 3);
        run(&mut w, 200);
        let mut beds: Vec<Pos> = [sick, wounded]
            .iter()
            .map(|&id| match w.citizens.get(id).unwrap().care {
                Some(Care::Patient { bed }) => bed,
                other => panic!("not lying in a bed: {other:?}"),
            })
            .collect();
        beds.sort();
        assert_eq!(beds, [at(10), at(11)]);
    }

    #[test]
    fn a_doctor_treats_the_sick_with_medicine_and_the_stock_goes_down() {
        let mut w = ward(&[3, 6]);
        hospital(&mut w, &[10, 11]);
        medicine(&mut w, 13, 5);
        let (doc, sick) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        rot(&mut w, sick, 40);
        assert_eq!(w.medicine_units(), 5);
        for _ in 0..400 {
            w.step();
            if corruption(&w, sick) < 40 {
                break;
            }
        }
        assert_eq!(corruption(&w, sick), 40 - MEDICINE_EASE);
        assert_eq!(w.medicine_units(), 4, "one unit is used up");
        run(&mut w, 400);
        assert_eq!(corruption(&w, sick), 40 - 2 * MEDICINE_EASE);
        assert_eq!(w.medicine_units(), 3);
    }

    #[test]
    fn a_cured_patient_leaves_the_bed_and_the_doctor_leaves_them() {
        let mut w = ward(&[3, 6]);
        hospital(&mut w, &[10]);
        medicine(&mut w, 13, 5);
        let (doc, sick) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        rot(&mut w, sick, CORRUPTED_AT + MEDICINE_EASE - 1);
        run(&mut w, 600);
        let c = w.citizens.get(sick).unwrap();
        assert_eq!(c.corruption, CORRUPTED_AT - 1);
        assert_eq!(c.care, None);
        assert_eq!(w.citizens.get(doc).unwrap().care, None);
        assert_eq!(w.medicine_units(), 4, "only the one dose");
    }

    #[test]
    fn with_no_medicine_a_doctor_still_treats_but_eases_less() {
        let mut w = ward(&[3, 6]);
        hospital(&mut w, &[10]);
        let (doc, sick) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        rot(&mut w, sick, 40);
        for _ in 0..400 {
            w.step();
            if corruption(&w, sick) < 40 {
                break;
            }
        }
        assert_eq!(corruption(&w, sick), 38);
        assert_eq!(w.medicine_units(), 0);
    }

    #[test]
    fn medicine_that_a_hauler_has_claimed_is_not_given() {
        let mut w = ward(&[3]);
        medicine(&mut w, 13, 3);
        medicine(&mut w, 12, 2);
        assert_eq!(w.medicine_units(), 5, "food and drink are not medicine");
        w.piles.get_mut(&at(13)).unwrap().reserved = 2;
        assert_eq!(w.medicine_units(), 3);
        w.piles.get_mut(&at(13)).unwrap().reserved = 3;
        assert_eq!(w.medicine_units(), 2);
    }

    #[test]
    fn treating_the_hurt_who_are_not_sick_leaves_medicine_and_corruption_alone() {
        let mut w = ward(&[3, 6]);
        hospital(&mut w, &[10]);
        medicine(&mut w, 13, 2);
        let (doc, wounded) = (ids(&w)[0], ids(&w)[1]);
        doctor(&mut w, doc, true);
        rot(&mut w, wounded, CORRUPTED_AT - 1);
        hurt(&mut w, wounded, BodyPart::Leg, Wound::Break, 3);
        run(&mut w, 300);
        let c = w.citizens.get(wounded).unwrap();
        assert!(c.body.injuries().iter().all(|i| i.treated));
        assert_eq!(c.corruption, CORRUPTED_AT - 1);
        assert_eq!(w.medicine_units(), 2);
    }

    #[test]
    fn without_a_doctor_nobody_treats_and_with_no_hospital_the_sick_keep_their_bed() {
        let mut w = ward(&[3]);
        let id = ids(&w)[0];
        rot(&mut w, id, 60);
        w.zones.insert(crate::Zone {
            kind: ZoneKind::Bedroom,
            area: Area::single(at(14)),
            owner: Some(id),
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: None,
        });
        w.furniture.insert(at(14), Furniture::Bed);
        medicine(&mut w, 13, 3);
        let mut path = Vec::new();
        assert_eq!(w.find_bed(id, at(3), &mut path).0, Some(at(14)));
        run(&mut w, 300);
        assert_eq!(w.citizens.get(id).unwrap().care, None, "no hospital bed");
        assert_eq!(corruption(&w, id), 60);
        assert_eq!(w.medicine_units(), 3, "no doctor, no medicine used");
    }

    #[test]
    fn the_hurt_and_sick_pick_a_hospital_bed_over_a_nearer_bedroom_or_dormitory() {
        for sick in [true, false] {
            let mut w = ward(&[3]);
            let id = ids(&w)[0];
            if sick {
                rot(&mut w, id, 50);
            } else {
                hurt(&mut w, id, BodyPart::Leg, Wound::Break, 3);
            }
            let zone = |kind, x, owner| crate::Zone {
                kind,
                area: Area::single(at(x)),
                owner,
                locked: false,
                shared: Vec::new(),
                filter: None,
                priority: 0,
                guild: None,
            };
            w.zones.insert(zone(ZoneKind::Bedroom, 5, Some(id)));
            w.zones.insert(zone(ZoneKind::Dormitory, 4, None));
            w.zones.insert(zone(ZoneKind::Hospital, 13, None));
            for x in [4, 5, 13] {
                w.furniture.insert(at(x), Furniture::Bed);
            }
            let mut path = Vec::new();
            assert_eq!(w.find_bed(id, at(3), &mut path).0, Some(at(13)));
            w.furniture.remove(&at(13));
            assert_eq!(w.find_bed(id, at(3), &mut path).0, Some(at(5)), "own room");
            w.zones.get_mut(w.zone_at(at(5)).unwrap().0).unwrap().owner = None;
            assert_eq!(w.find_bed(id, at(3), &mut path).0, Some(at(4)), "dormitory");
        }
    }

    #[test]
    fn the_well_and_the_slightly_corrupt_never_take_a_hospital_bed() {
        let mut w = ward(&[3, 4]);
        hospital(&mut w, &[9]);
        let (a, b) = (ids(&w)[0], ids(&w)[1]);
        rot(&mut w, b, CORRUPTED_AT - 1);
        let mut path = Vec::new();
        for id in [a, b] {
            assert_eq!(w.find_bed(id, at(3), &mut path).0, None);
        }
        run(&mut w, 100);
        assert!(
            ids(&w)
                .iter()
                .all(|&id| w.citizens.get(id).unwrap().care.is_none())
        );
    }

    #[test]
    fn a_medicine_stock_is_a_material_the_kitchen_makes() {
        let kitchen = crate::WorkshopKind::Kitchen;
        let makes: Vec<_> = kitchen
            .recipes()
            .iter()
            .filter(|r| r.stock() == crate::Stock::Bulk(material::MEDICINE))
            .map(|r| (r.input, r.cost, r.makes()))
            .collect();
        assert_eq!(makes, [(material::BERRIES, 3, 1), (material::DIMCAP, 3, 1)]);
    }

    #[test]
    fn a_dose_of_medicine_is_taken_once_and_marks_the_goods_changed() {
        let mut w = ward(&[3]);
        let id = ids(&w)[0];
        medicine(&mut w, 13, 1);
        rot(&mut w, id, 50);
        let before = w.goods_version();
        w.treat_patient(id);
        assert_eq!(corruption(&w, id), 50 - MEDICINE_EASE);
        assert_eq!(w.medicine_units(), 0);
        assert_eq!(w.goods_version(), before + 1);
        w.treat_patient(id);
        assert_eq!(corruption(&w, id), 50 - MEDICINE_EASE - BARE_EASE);
        assert_eq!(w.goods_version(), before + 1, "nothing taken with none");
        rot(&mut w, id, 1);
        w.treat_patient(id);
        assert_eq!(corruption(&w, id), 1, "the well are not eased");
    }

    #[test]
    fn a_mend_reaches_a_bad_injury_and_a_breaking_one_only_a_break() {
        let cut = one(BodyPart::Arm, Wound::Cut, 2);
        let brk = one(BodyPart::Leg, Wound::Break, 2);
        assert!(cut.mendable(false, 5), "any bad wound");
        assert!(!cut.mendable(true, 5), "not a break");
        assert!(brk.mendable(true, 5));
        assert!(brk.mendable(false, 5));
        assert!(!brk.mendable(false, 1), "not as deep as it goes");
        assert!(
            !one(BodyPart::Leg, Wound::Break, 1).mendable(false, 5),
            "a scratch"
        );
        assert!(
            !one(BodyPart::Leg, Wound::Break, 5).mendable(false, 4),
            "too grave"
        );
    }

    #[test]
    fn an_elder_doctor_is_not_sent_to_a_patient() {
        let mut w = testkit::hall();
        let patient = walker(&mut w, 20, 8);
        needing_care(&mut w, patient);
        w.people = crate::Register::lineage(7, 6);
        let doc = w.add_citizen(Pos::new(1, 1, Z), Some(0));
        w.citizens.get_mut(doc).unwrap().doctor = true;
        w.people.year = 1000;
        assert_eq!(w.stage_of(doc), crate::LifeStage::Elder);
        w.send_doctors();
        assert_eq!(w.citizens.get(doc).unwrap().care, None);
        w.people.year = 0;
        assert_eq!(w.stage_of(doc), crate::LifeStage::Adult);
        w.send_doctors();
        assert!(w.citizens.get(doc).unwrap().care.is_some());
    }
}
