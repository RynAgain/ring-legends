//! Statues. One is made as an item at the stonecutter or the forge and set
//! up like a chair. Each shows a person, a beast or a fight from a record
//! the colony knows, chosen the way an engraving is, and that stays with
//! the item wherever it goes.

use super::{ItemId, ItemKind, World};
use crate::{BeastKind, Entry, Folk, Happened, PersonId, Pos, Quality, Rng, material, plain};

/// Points a statue adds to its room, before its material and the cut.
pub const STATUE_POINTS: u32 = 3;
/// Points each step of quality adds.
pub const STATUE_QUALITY_POINTS: u32 = 2;
/// Tiles around a statue where its beauty is felt.
pub const STATUE_REACH: i32 = 2;
/// Longest line kept about a statue.
const LINE_LEN: usize = 90;
/// Chance in percent that it shows something since the founding.
const OWN_YEARS: u64 = 50;
const STATUE_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;

/// How a person is shown.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Pose {
    /// A weapon held high.
    Fighting,
    /// Crowned, with a sceptre.
    Ruling,
    /// Over an open book.
    Reading,
    /// With a hammer in the hand.
    Making,
    /// On one knee, the head bowed.
    Mourned,
    /// A staff in the hand and an arm stretched out.
    Leading,
}

impl Pose {
    pub const ALL: [Pose; 6] = [
        Pose::Fighting,
        Pose::Ruling,
        Pose::Reading,
        Pose::Making,
        Pose::Mourned,
        Pose::Leading,
    ];
}

/// What a statue shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Likeness {
    Person(Folk, Pose),
    Beast(BeastKind),
    /// Someone of the folk against the beast.
    Fight(Folk, BeastKind),
}

/// What one statue shows and the record it is of.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Statue {
    pub shows: Likeness,
    pub line: String,
}

/// The line cut to [`LINE_LEN`] at the end of a word.
fn short(line: &str) -> String {
    let line: String = line
        .trim_end_matches('.')
        .chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect();
    if line.len() <= LINE_LEN {
        return line;
    }
    let cut = line[..LINE_LEN].rfind(' ').unwrap_or(LINE_LEN);
    format!("{}...", line[..cut].trim_end_matches([',', ':']))
}

/// What a statue of `m` and `quality` is worth to its room.
pub fn statue_points(m: crate::MaterialId, quality: Quality) -> u32 {
    STATUE_POINTS + material::finish(m) + STATUE_QUALITY_POINTS * quality as u32
}

impl World {
    /// What a statue shows. None for an item that is no statue, and for a
    /// statue that was carried off and brought back.
    pub fn statue(&self, item: ItemId) -> Option<&Statue> {
        self.statues.get(&item)
    }

    /// What the statue standing at `p` shows.
    pub fn statue_at(&self, p: Pos) -> Option<&Statue> {
        self.statue(*self.placed.get(&p)?)
    }

    /// Room points of the statue standing at `p`, 0 if none does.
    pub(super) fn statue_worth(&self, p: Pos) -> u32 {
        (self.placed.get(&p))
            .and_then(|&id| self.items.get(id))
            .filter(|i| i.kind == ItemKind::Statue)
            .map_or(0, |i| statue_points(i.material, i.quality))
    }

    /// Chooses what the new statue `item` shows.
    pub(super) fn carve_statue(&mut self, item: ItemId) {
        let seed = self.tick ^ u64::from(item.index()) << 24 ^ STATUE_SALT;
        let statue = self.chosen_statue(&mut Rng::mixed(seed));
        self.statues.insert(item, statue);
    }

    fn chosen_statue(&self, rng: &mut Rng) -> Statue {
        let names = self.record_names();
        let known = crate::Known::of(&names, true);
        let mut told: Vec<(&Entry, Likeness)> = Vec::new();
        let mut founded = 0;
        for e in self.people.history.entries() {
            if matches!(e.what, Happened::ColonyFounded { .. }) {
                founded = told.len();
            }
            if let Some(shows) = self.likeness(&e.what).filter(|_| known.sees(e)) {
                told.push((e, shows));
            }
        }
        if told.is_empty() {
            return Statue {
                shows: Likeness::Person(self.colony_folk(), Pose::Leading),
                line: "The colony was founded here".to_owned(),
            };
        }
        let own = rng.next_u64() % 100 < OWN_YEARS && founded < told.len();
        let from = if own { &told[founded..] } else { &told[..] };
        let (entry, shows) = from[(rng.next_u64() % from.len() as u64) as usize];
        Statue {
            shows,
            line: short(&plain(&entry.sentence(&names))),
        }
    }

    /// The folk of the first citizen the history knows.
    fn colony_folk(&self) -> Folk {
        let first = self.citizens.iter().find_map(|(_, c)| c.person);
        first.map_or(Folk::Men, |p| self.people.get(p).folk)
    }

    /// How a record is shown, for one with a person or a beast in it.
    fn likeness(&self, what: &Happened) -> Option<Likeness> {
        use Happened as H;
        let person = |p: PersonId, pose| Some(Likeness::Person(self.people.get(p).folk, pose));
        let kind = |b: u16| {
            let beast = self.people.lore.beasts.get(usize::from(b));
            beast.map(|b| b.kind)
        };
        let town = |s: crate::SettlementId| {
            let map = &self.world_map;
            map.factions[usize::from(map.settlements[usize::from(s)].faction)].folk
        };
        match *what {
            H::Founded { by, .. } | H::Reclaimed { by, .. } => person(by, Pose::Leading),
            H::ColonyFounded { .. } => Some(Likeness::Person(self.colony_folk(), Pose::Leading)),
            H::RingHeld { holder: p, .. }
            | H::RingPassed { new: p, .. }
            | H::RingSeized { by: p, .. }
            | H::RingWorn { person: p }
            | H::LesserRingGiven { to: p, .. }
            | H::LesserRingPassed { new: p, .. }
            | H::LesserRingArrived { person: p, .. }
            | H::RingHandedDown { new: p, .. }
            | H::RingTakenUp { new: p, .. }
            | H::RingCameHome { person: p, .. }
            | H::RingLooted { new: p, .. }
            | H::StarTaken { new: p, .. }
            | H::Crowned { person: p, .. }
            | H::Succeeded { new: p, .. } => person(p, Pose::Ruling),
            H::MasterNamed { person: p, .. }
            | H::KeeperNamed { person: p }
            | H::OrderFounded { first: p }
            | H::TongueLearned { who: p, .. }
            | H::BookWritten {
                author: Some(p), ..
            }
            | H::BookCopied {
                copyist: Some(p), ..
            } => person(p, Pose::Reading),
            H::MasterworkMade { maker, .. } | H::ArtifactMade { maker, .. } => {
                person(maker, Pose::Making)
            }
            H::ArtifactColony {
                act: crate::ArtifactAct::Forged(p),
                ..
            } => person(p, Pose::Making),
            H::Died { person: p, .. }
            | H::ColonyBurial { person: p }
            | H::ColonyThrall { person: p }
            | H::ChildTaken { person: p, .. }
            | H::DeniedDeath { person: p } => person(p, Pose::Mourned),
            H::MissionFallen { person: p, .. }
            | H::SoughtDeath { person: p, .. }
            | H::Betrayal { traitor: p, .. } => person(p, Pose::Fighting),
            H::RaidLeft { .. } => Some(Likeness::Person(self.colony_folk(), Pose::Fighting)),
            H::Battle {
                attacker,
                defender,
                won,
                ..
            } => {
                let victor = town(if won { attacker } else { defender });
                Some(Likeness::Person(victor, Pose::Fighting))
            }
            H::SoughtBeast { person: p, beast } => {
                Some(Likeness::Fight(self.people.get(p).folk, kind(beast)?))
            }
            H::BeastSlain { beast } => Some(Likeness::Fight(self.colony_folk(), kind(beast)?)),
            H::HeroSlewDemon { hero, .. } => Some(Likeness::Fight(
                self.people.get(hero).folk,
                BeastKind::Demon,
            )),
            H::BeastWoke { beast }
            | H::BeastRavaged { beast, .. }
            | H::BeastFreed { beast }
            | H::CavernBroken { beast, .. } => Some(Likeness::Beast(kind(beast)?)),
            H::DugTooDeep { .. } => Some(Likeness::Beast(BeastKind::Demon)),
            _ => None,
        }
    }

    /// Forgets what statues showed that are gone from the map.
    pub(super) fn forget_statues(&mut self) {
        let items = &self.items;
        self.statues.retain(|&id, _| items.get(id).is_some());
    }

    pub(super) fn hash_statues(&self, h: &mut super::Fnv) {
        for (id, s) in &self.statues {
            h.write(u64::from(id.index()));
            h.write(super::fingerprint(&s.shows));
            for b in s.line.bytes() {
                h.write(u64::from(b));
            }
        }
    }

    /// Sets up a statue of `made` at `at` that shows `shows`.
    #[doc(hidden)]
    pub fn put_statue_for_tests(
        &mut self,
        at: Pos,
        made: crate::MaterialId,
        shows: Likeness,
        level: u8,
    ) {
        let id = self.lay_statue_for_tests(at, made, shows, level);
        self.lift_item(id);
        self.placed.insert(at, id);
        self.place_furniture(crate::Area::single(at), super::Furniture::Statue);
    }

    /// Lays a loose statue at `at`.
    #[doc(hidden)]
    pub fn lay_statue_for_tests(
        &mut self,
        at: Pos,
        made: crate::MaterialId,
        shows: Likeness,
        level: u8,
    ) -> ItemId {
        let id = self.make_item(at, ItemKind::Statue, made, level, None);
        self.statues.get_mut(&id).expect("just carved").shows = shows;
        id
    }
}

#[cfg(test)]
#[path = "statues_tests.rs"]
mod tests;
