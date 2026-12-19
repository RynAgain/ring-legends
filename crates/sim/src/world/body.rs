//! Bodies and care. A citizen's hurt is a short list of injuries, each on
//! one body part with a severity of 1 to [`MAX_SEVERITY`]. A cut that is
//! bad enough bleeds, and a bleeding injury worsens until it clots or a
//! doctor binds it; one that reaches the top bleeds the citizen dead.
//! Injuries mend a point at a time, faster once treated and fastest
//! treated in a hospital bed. A bad leg slows, a bad arm leaves a citizen
//! unable to work or fight, and a bad enough head or torso kills.
//!
//! A hurt citizen who needs care walks to a free bed in a hospital zone.
//! A citizen marked as a doctor goes to the nearest patient who is not yet
//! treated and tends them where they lie.

use super::{CitizenId, Furniture, HEALTH, HURT_AT, World, ZoneKind};
use crate::{Death, Pos, Rng};

/// The worst an injury gets.
pub const MAX_SEVERITY: u8 = 5;
/// A limb this hurt slows the citizen, and an arm this hurt cannot work.
pub const BAD_AT: u8 = 2;
/// A leg this hurt is crawled on.
const CRAWL_AT: u8 = 4;
/// Ticks between bleeding steps.
pub const BLEED_PERIOD: u64 = 50;
/// Chance per bleeding step that a cut clots on its own.
const CLOT_CHANCE: f32 = 0.35;
/// Ticks a doctor takes to treat a patient.
pub const TREAT_TICKS: u8 = 20;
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

    fn lethal(&self) -> bool {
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
        injury.severity = (injury.severity + damage).min(MAX_SEVERITY);
        injury.treated = false;
        injury.days = 0;
        injury.bleeding |= wound == Wound::Cut && injury.severity >= BAD_AT;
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

/// A blow's place and kind, from one roll each.
fn random_hit(rng: &mut Rng) -> (BodyPart, Wound) {
    let part = match rng.range_i32(0, 10) {
        0 => BodyPart::Head,
        1..=3 => BodyPart::Torso,
        4..=6 => BodyPart::Arm,
        _ => BodyPart::Leg,
    };
    let wound = if rng.chance(0.6) {
        Wound::Cut
    } else {
        Wound::Break
    };
    (part, wound)
}

impl World {
    /// Hurts a citizen by `damage` on a random part, and kills them if
    /// that is the end of them. Returns whether they died.
    pub(super) fn wound_citizen(&mut self, cid: CitizenId, damage: u8, cause: Death) -> bool {
        let mut rng = Rng::mixed(
            self.tick ^ HIT_SALT ^ u64::from(cid.index()).rotate_left(17) ^ u64::from(damage),
        );
        let (part, wound) = random_hit(&mut rng);
        self.injure(cid, part, wound, damage, cause)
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
        c.body.hurt_part(part, wound, c.mind.soften(damage));
        if c.body.lethal() {
            self.kill(cid, cause);
            return true;
        }
        false
    }

    /// Whether a doctor is among the citizens.
    pub fn has_doctor(&self) -> bool {
        self.citizens.iter().any(|(_, c)| c.doctor)
    }

    /// Whether a hospital has a bed.
    pub fn has_hospital_bed(&self) -> bool {
        self.hospital_beds().next().is_some()
    }

    fn hospital_beds(&self) -> impl Iterator<Item = Pos> + '_ {
        self.furniture
            .iter()
            .filter(|(_, f)| **f == Furniture::Bed)
            .map(|(&p, _)| p)
            .filter(|&p| self.in_hospital(p))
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
            for i in c.body.injuries.iter_mut().filter(|i| i.bleeding) {
                if rng.chance(CLOT_CHANCE) {
                    i.bleeding = false;
                } else {
                    i.severity = (i.severity + 1).min(MAX_SEVERITY);
                }
            }
            if c.body.lethal() {
                dead.push(cid);
            }
        }
        for cid in dead {
            self.kill(cid, Death::Bled);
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
            if c.care.is_some() || c.errand.is_some() || !c.body.needs_care() {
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
            let free = d.care.is_none() && d.errand.is_none();
            if !d.doctor
                || !free
                || !d.body.can_fight()
                || self.stage_of(doc) != crate::LifeStage::Adult
            {
                continue;
            }
            let start = d.pos;
            let mut waiting: std::collections::BTreeMap<Pos, CitizenId> = Default::default();
            for (id, c) in self.citizens.iter() {
                if id != doc
                    && !claimed.contains(&id)
                    && c.body.needs_doctor()
                    && self.connected(start, c.pos)
                {
                    waiting.entry(c.pos).or_insert(id);
                }
            }
            if waiting.is_empty() {
                return;
            }
            self.abandon(doc);
            let mut path = std::mem::take(&mut self.citizens.get_mut(doc).expect("live").path);
            let found = self.search.best(&self.map, start, &mut path, 0, |p| {
                waiting.contains_key(&p).then_some((0, ()))
            });
            let d = self.citizens.get_mut(doc).expect("live");
            d.path = path;
            if let Some((at, _)) = found {
                let patient = waiting[&at];
                d.care = Some(Care::Doctor {
                    patient,
                    left: TREAT_TICKS,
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
                if at != bed || !c.body.needs_care() {
                    self.drop_care(cid);
                }
            }
            Care::Doctor { patient, left } => {
                let Some(p) = self.citizens.get(patient).filter(|p| p.body.needs_doctor()) else {
                    self.drop_care(cid);
                    return;
                };
                let there = p.pos;
                if at.z != there.z || (at.x - there.x).abs() > 1 || (at.y - there.y).abs() > 1 {
                    self.follow_patient(cid, there);
                } else if left > 1 {
                    self.citizens.get_mut(cid).expect("live").care = Some(Care::Doctor {
                        patient,
                        left: left - 1,
                    });
                } else {
                    self.citizens.get_mut(patient).expect("live").body.treat();
                    self.drop_care(cid);
                }
            }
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
