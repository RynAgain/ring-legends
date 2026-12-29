//! The maths of a blow and the combat log (see 14). A fighter's weapon
//! sets the damage, their strength scales it, and armour on the part
//! struck takes some off; fighting skill and agility, less the guard of
//! a shield, set the chance to land it. A bow with arrows left shoots
//! from a distance. Every blow adds a plain line to a capped log.

use std::collections::VecDeque;

use super::arms::{Effect, Gear, gear_word, stat};
use super::body::random_hit;
use super::{CitizenId, ItemKind, Quality, RaiderId, World};
use crate::{Attribute, BodyPart, Death, MaterialId, Pos, Rng, Wound};

/// Lines the combat log keeps.
pub const LOG_CAP: usize = 200;
/// Tiles a bow shoots across.
pub const BOW_RANGE: i32 = 8;
/// Arrows a raider with a bow carries, and the most a citizen's quiver holds.
pub const QUIVER: u8 = 12;
/// A raider with this much harm is down: they stop fighting and run.
pub const DOWN_AT: u8 = 3;
const BASE_HIT: f32 = 0.6;
/// Damage a fist does.
const FIST: i32 = 3;
/// Damage that makes one point of injury.
const POINT: i32 = 6;

/// A fighter's skill and build.
#[derive(Clone, Copy)]
pub(super) struct Stats {
    pub level: u8,
    pub agility: i32,
    /// Percent of the usual strength.
    pub power: i32,
}

impl Stats {
    /// What a raider has: no training to speak of and middling build.
    pub const RAIDER: Stats = Stats {
        level: 0,
        agility: 10,
        power: 100,
    };
}

#[derive(Clone, Copy)]
pub(super) struct Weapon {
    pub kind: ItemKind,
    pub material: MaterialId,
    damage: i32,
}

/// What a fighter wields and wears, as numbers.
#[derive(Clone, Default)]
pub(super) struct Kit {
    pub weapon: Option<Weapon>,
    /// Cover on each part, in the order of [`BodyPart`].
    cover: [i32; 4],
    /// A shield makes the fighter harder to hit.
    guard: i32,
    pub ammo: u8,
    /// Percent more (or less) damage that cutting and battering blows do
    /// against this body, for what a creature is made of.
    edge: i32,
    blunt: i32,
}

impl Kit {
    pub fn new(pieces: impl Iterator<Item = (ItemKind, MaterialId, Quality)>, ammo: u8) -> Kit {
        let mut kit = Kit {
            ammo,
            ..Kit::default()
        };
        for (kind, material, quality) in pieces {
            match stat(kind, material, quality) {
                Some(Effect::Damage(d)) if !matches!(kind, ItemKind::Arrow | ItemKind::Bolt) => {
                    let damage = i32::from(d);
                    if kit.weapon.is_none_or(|w| w.damage < damage) {
                        kit.weapon = Some(Weapon {
                            kind,
                            material,
                            damage,
                        });
                    }
                }
                Some(Effect::Cover(c)) => {
                    let c = i32::from(c);
                    match kind {
                        ItemKind::Helm => kit.cover[BodyPart::Head as usize] += c,
                        ItemKind::Mail => kit.cover[BodyPart::Torso as usize] += c,
                        ItemKind::Greaves => kit.cover[BodyPart::Leg as usize] += c,
                        _ => {
                            kit.cover[BodyPart::Arm as usize] += c;
                            kit.guard += c;
                        }
                    }
                }
                _ => {}
            }
        }
        kit
    }

    /// A creature's hide: the same cover on every part, and no weapon.
    pub fn hide(cover: i32) -> Kit {
        Kit {
            cover: [cover; 4],
            ..Kit::default()
        }
    }

    /// A creature made of something that takes cuts and batterings
    /// unevenly (see `beastform.rs`).
    pub fn stuff(cover: i32, edge: i32, blunt: i32) -> Kit {
        Kit {
            edge,
            blunt,
            ..Kit::hide(cover)
        }
    }

    pub fn of_gear(gear: &[Gear], ammo: u8) -> Kit {
        Kit::new(
            gear.iter().map(|g| (g.kind, g.material, Quality::Plain)),
            ammo,
        )
    }

    /// A bow with an arrow to put on it.
    pub fn shoots(&self) -> bool {
        self.ammo > 0 && self.weapon.is_some_and(|w| w.kind == ItemKind::Bow)
    }
}

pub(super) enum Outcome {
    Miss,
    /// Armour turned it.
    Glance(BodyPart),
    Hurt(BodyPart, Wound, u8),
}

/// One blow from `by` (with `kit`) against someone wearing `against`.
pub(super) fn resolve(rng: &mut Rng, by: Stats, kit: &Kit, against: &Kit) -> Outcome {
    let chance = BASE_HIT + 0.02 * f32::from(by.level) + 0.02 * (by.agility - 10) as f32
        - 0.01 * against.guard as f32;
    if !rng.chance(chance.clamp(0.1, 0.95)) {
        return Outcome::Miss;
    }
    let (part, wound) = random_hit(rng);
    let (wound, damage) = match kit.weapon {
        Some(w) => (wound, w.damage),
        None => (Wound::Break, FIST),
    };
    let make = 100
        + if wound == Wound::Cut {
            against.edge
        } else {
            against.blunt
        };
    let net = damage * by.power / 100 * make / 100 - against.cover[part as usize];
    if net <= 0 {
        Outcome::Glance(part)
    } else {
        Outcome::Hurt(part, wound, (net / POINT).max(1) as u8)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Who {
    Citizen(CitizenId),
    Raider(RaiderId),
}

/// A blow decided this tick, to be dealt out with the others.
pub(super) struct Strike {
    pub by: Who,
    pub at: Who,
    pub result: Outcome,
    pub weapon: Option<Weapon>,
    pub shot: bool,
}

fn part_word(part: BodyPart) -> &'static str {
    match part {
        BodyPart::Head => "head",
        BodyPart::Torso => "torso",
        BodyPart::Arm => "arm",
        BodyPart::Leg => "leg",
    }
}

fn weapon_phrase(w: Weapon) -> String {
    format!("a {} {}", gear_word(w.material), w.kind.name())
}

/// The log line for a blow.
fn line(by: &str, at: &str, strike: &Strike) -> String {
    let shot = if strike.shot { "shoots" } else { "strikes" };
    match strike.result {
        Outcome::Miss => format!("{by} misses {at}"),
        Outcome::Glance(part) => {
            format!(
                "{by} {shot} {at}'s {} but the armour holds",
                part_word(part)
            )
        }
        Outcome::Hurt(part, wound, _) => {
            let part = part_word(part);
            match (strike.weapon, strike.shot) {
                (None, _) => format!("{by} punches {at}'s {part}"),
                (Some(w), true) => format!("{by} shoots {at}'s {part} with {}", weapon_phrase(w)),
                (Some(w), false) => {
                    let verb = if wound == Wound::Cut {
                        "cuts"
                    } else {
                        "batters"
                    };
                    format!("{by} {verb} {at}'s {part} with {}", weapon_phrase(w))
                }
            }
        }
    }
}

impl World {
    /// The last lines of the combat log, oldest first.
    pub fn combat_log(&self) -> &VecDeque<String> {
        &self.combat_log
    }

    pub(super) fn log_combat(&mut self, text: String) {
        if self.combat_log.len() >= LOG_CAP {
            self.combat_log.pop_front();
        }
        self.combat_log.push_back(text);
    }

    pub(super) fn fighter_name(&self, who: Who) -> String {
        let person = match who {
            Who::Citizen(id) => self.citizens.get(id).and_then(|c| c.person),
            Who::Raider(id) => self.raiders.get(id).map(|r| r.person),
        };
        person.map_or_else(
            || "Someone".to_string(),
            |p| self.people.get(p).given.clone(),
        )
    }

    /// What a citizen fights with: what they wear and any weapon they are
    /// carrying, else their fists. A worn bow shoots from a quiver that
    /// never empties.
    pub(super) fn citizen_kit(&self, id: CitizenId) -> Kit {
        let c = self.citizens.get(id);
        let held = c
            .and_then(|c| c.carry)
            .filter(|k| k.carrying)
            .and_then(|k| self.items.get(k.item));
        let worn = c.map(|c| c.arms.worn.as_slice()).unwrap_or_default();
        let ammo = if worn.iter().any(|w| w.kind == ItemKind::Bow) {
            c.map_or(0, |c| c.arms.ammo)
        } else {
            0
        };
        let pieces = held
            .map(|i| (i.kind, i.material, i.quality))
            .into_iter()
            .chain(worn.iter().map(|w| (w.kind, w.material, w.quality)));
        Kit::new(pieces, ammo)
    }

    pub(super) fn citizen_stats(&self, id: CitizenId) -> Stats {
        let c = self.citizens.get(id).expect("live");
        Stats {
            level: c.skills.fighting(),
            agility: c.mind.attribute(Attribute::Agility),
            power: c.mind.speed(Attribute::Strength) as i32,
        }
    }

    pub(super) fn raider_kit(&self, id: RaiderId) -> Kit {
        let r = self.raiders.get(id).expect("live");
        Kit::of_gear(&r.gear, r.ammo)
    }

    /// Nearest of `targets` a shooter at `from` can see and reach.
    pub(super) fn shot_at(&self, from: Pos, targets: &[(CitizenId, Pos)]) -> Option<CitizenId> {
        targets
            .iter()
            .filter(|&&(_, p)| self.clear_line(from, p, BOW_RANGE))
            .min_by_key(|&&(_, p)| (p.x - from.x).pow(2) + (p.y - from.y).pow(2))
            .map(|&(id, _)| id)
    }

    /// Deals out the tick's blows: log them, spend arrows, train
    /// fighters and wound whoever was hurt.
    pub(super) fn deal_blows(&mut self, strikes: Vec<Strike>) {
        for strike in strikes {
            let (by, at) = (self.fighter_name(strike.by), self.fighter_name(strike.at));
            let text = line(&by, &at, &strike);
            self.log_combat(text);
            match strike.by {
                Who::Citizen(id) => {
                    if let Some(c) = self.citizens.get_mut(id) {
                        c.skills.practice_fighting();
                        if strike.shot {
                            c.arms.ammo = c.arms.ammo.saturating_sub(1);
                        }
                    }
                }
                Who::Raider(id) => {
                    if let Some(r) = self.raiders.get_mut(id)
                        && strike.shot
                    {
                        r.ammo = r.ammo.saturating_sub(1);
                    }
                }
            }
            let Outcome::Hurt(part, wound, points) = strike.result else {
                continue;
            };
            match strike.at {
                Who::Citizen(id) => {
                    let wearer = self.the_one().wearer == Some(id);
                    let person = self.citizens.get(id).and_then(|c| c.person);
                    let died = self.injure(id, part, wound, points, Death::Slain);
                    if died
                        && wearer
                        && let Who::Raider(by) = strike.by
                    {
                        self.raiders_take_ring(person, by);
                    }
                }
                Who::Raider(id) => self.wound_raider(id, part, wound, points),
            }
        }
    }

    /// Hurts a raider, and slays them if that is the end of them.
    pub(super) fn wound_raider(&mut self, id: RaiderId, part: BodyPart, wound: Wound, points: u8) {
        let Some(r) = self.raiders.get_mut(id) else {
            return;
        };
        r.body.hurt_part(part, wound, points);
        if r.body.lethal() {
            self.slay_raider(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;

    #[test]
    fn a_body_takes_cuts_and_batterings_by_what_it_is_made_of() {
        let by = Stats {
            level: 10,
            agility: 10,
            power: 100,
        };
        let sword = Kit::new(
            [(ItemKind::Sword, crate::material::IRON_BAR, Quality::Plain)].into_iter(),
            0,
        );
        let (mut cuts, mut breaks) = (0, 0);
        for seed in 0..400 {
            let blow = |against: &Kit| resolve(&mut Rng::mixed(seed), by, &sword, against);
            let (plain, odd) = (blow(&Kit::hide(4)), blow(&Kit::stuff(4, -100, 100)));
            match (plain, odd) {
                (Outcome::Hurt(_, Wound::Break, a), Outcome::Hurt(_, Wound::Break, b)) => {
                    breaks += 1;
                    assert!(b > a, "a battering does more to a brittle body");
                }
                (Outcome::Hurt(_, Wound::Cut, _), Outcome::Glance(_)) => cuts += 1,
                (Outcome::Miss, Outcome::Miss) => {}
                _ => panic!("same blow, same part and wound"),
            }
        }
        assert!(cuts > 20 && breaks > 20, "{cuts} cuts, {breaks} batterings");
    }

    fn first_blow(by: Stats, against: &Kit) -> Outcome {
        let mut rng = Rng::new(7);
        for _ in 0..200 {
            let o = resolve(&mut rng, by, &Kit::default(), against);
            if !matches!(o, Outcome::Miss) {
                return o;
            }
        }
        panic!("every blow missed");
    }

    #[test]
    fn a_fist_hurts_bare_skin() {
        assert!(matches!(
            first_blow(Stats::RAIDER, &Kit::default()),
            Outcome::Hurt(_, Wound::Break, 1)
        ));
    }

    #[test]
    fn cover_as_big_as_the_blow_turns_it() {
        assert!(matches!(
            first_blow(Stats::RAIDER, &Kit::hide(FIST)),
            Outcome::Glance(_)
        ));
        assert!(matches!(
            first_blow(Stats::RAIDER, &Kit::hide(FIST + 5)),
            Outcome::Glance(_)
        ));
    }

    #[test]
    fn cover_one_short_of_the_blow_still_hurts() {
        assert!(matches!(
            first_blow(Stats::RAIDER, &Kit::hide(FIST - 1)),
            Outcome::Hurt(_, _, 1)
        ));
    }

    #[test]
    fn a_stronger_arm_hurts_more() {
        let strong = Stats {
            power: 600,
            ..Stats::RAIDER
        };
        match first_blow(strong, &Kit::default()) {
            Outcome::Hurt(_, _, points) => assert_eq!(points, 3),
            _ => panic!("a hurt"),
        }
    }
}
