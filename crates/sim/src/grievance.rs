//! Wrongs one realm has really done another, or the colony has done a
//! realm: why wars are fought, and what a peace can settle (doc 02).

use crate::history::Subject;
use crate::people::{Allegiance, PersonId, Register};
use crate::settlement::{Faction, FactionId, Settlement, SettlementId};

/// What a war is over. New kinds go at the end: saves keep them by place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Grievance {
    /// A ruler, or a ruler's kin, slain.
    Slain {
        who: PersonId,
    },
    /// A town taken and not given back.
    Town {
        place: SettlementId,
    },
    Artifact {
        artifact: u16,
    },
    Ring {
        ring: u32,
    },
    Star,
    /// A treaty the colony broke by going to war.
    Treaty,
    /// Tribute the colony takes from a town.
    Tribute {
        town: SettlementId,
    },
    /// A town the colony raided.
    Raid {
        town: SettlementId,
    },
    /// No wrong: the realm wants what the colony has.
    Greed,
}

/// What a peace between realms made of the war's grievance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Outcome {
    /// The wronged realm has it again.
    Regained,
    /// The other side still has it.
    Kept,
    /// Neither of them has it now.
    Lost,
    /// The other side's ruler fell for it.
    Avenged,
    Unanswered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Wrong {
    pub to: FactionId,
    /// The realm that did it; none for the colony.
    pub by: Option<FactionId>,
    pub what: Grievance,
    pub since: i32,
    /// Wars fought over it, and the year the last was declared.
    pub wars: u8,
    pub fought: Option<i32>,
    pub avenged: bool,
}

/// Saved last, behind the world or the atlas that has them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Feuds {
    pub wrongs: Vec<Wrong>,
    /// What each realm's last war on the colony was over.
    pub colony: Vec<(FactionId, Grievance)>,
}

/// Years after a war before the same wrong can start another.
const REST_YEARS: i32 = 40;
/// A wrong starts no more wars than this.
const MOST_WARS: u8 = 2;
/// A wrong nobody has gone to war over is let go after this long.
const FORGOTTEN_YEARS: i32 = 60;

impl Feuds {
    /// Writes a wrong down, once for each thing between two sides.
    pub fn note(&mut self, to: FactionId, by: Option<FactionId>, what: Grievance, year: i32) {
        if by == Some(to) {
            return;
        }
        let known = |w: &Wrong| (w.to, w.by, w.what) == (to, by, what);
        if !self.wrongs.iter().any(known) {
            self.wrongs.push(Wrong {
                to,
                by,
                what,
                since: year,
                wars: 0,
                fought: None,
                avenged: false,
            });
        }
    }

    /// The newest standing wrong `by` did `to` that may start a war.
    pub fn ripe(&self, to: FactionId, by: FactionId, year: i32) -> Option<usize> {
        (self.wrongs.iter().enumerate())
            .filter(|(_, w)| w.to == to && w.by == Some(by))
            .filter(|(_, w)| w.fought.is_none_or(|when| year - when >= REST_YEARS))
            .max_by_key(|(_, w)| w.since)
            .map(|(i, _)| i)
    }

    pub fn fight(&mut self, i: usize, year: i32) -> Grievance {
        let w = &mut self.wrongs[i];
        w.wars += 1;
        w.fought = Some(year);
        w.what
    }

    /// `to` has killed the ruler of `by`: its dead are paid for.
    pub fn avenge(&mut self, to: FactionId, by: FactionId) {
        for w in &mut self.wrongs {
            if (w.to, w.by) == (to, Some(by)) && matches!(w.what, Grievance::Slain { .. }) {
                w.avenged = true;
            }
        }
    }

    pub(crate) fn colony_war(&mut self, realm: FactionId, why: Grievance) {
        self.colony.retain(|c| c.0 != realm);
        self.colony.push((realm, why));
    }

    pub fn colony_reason(&self, realm: FactionId) -> Option<Grievance> {
        self.colony.iter().find(|c| c.0 == realm).map(|c| c.1)
    }
}

/// The realm that has the thing a wrong is about, if any does.
fn holder(what: Grievance, people: &Register, settlements: &[Settlement]) -> Option<FactionId> {
    let realm = |p: PersonId| match people.get(p).allegiance {
        Allegiance::Faction(f) if people.get(p).alive() => Some(f),
        _ => None,
    };
    let town =
        |t: SettlementId| (!people.lore.is_ruin(t)).then(|| settlements[usize::from(t)].faction);
    match what {
        Grievance::Town { place } => town(place),
        Grievance::Artifact { artifact } => {
            match people.lore.artifacts[usize::from(artifact)].holder {
                crate::lore::Holder::Person(p) => realm(p),
                crate::lore::Holder::Place(t) => town(t),
                _ => None,
            }
        }
        Grievance::Ring { ring } => people.rings[ring as usize].holder().and_then(realm),
        Grievance::Star => people
            .ring
            .filter(|_| !people.ring_lost && !people.ring_colony)
            .and_then(realm),
        _ => None,
    }
}

/// Whether what `w` is about is still not put right.
fn stands(w: &Wrong, people: &Register, settlements: &[Settlement]) -> bool {
    let Some(by) = w.by else {
        return true;
    };
    match w.what {
        Grievance::Slain { .. } => !w.avenged,
        // A ruined town is not given back, whoever ruined it.
        Grievance::Town { place } if people.lore.is_ruin(place) => true,
        what => holder(what, people, settlements) == Some(by),
    }
}

/// Lets go of what has been put right, fought over enough, or forgotten,
/// and of realms with no town left.
pub(crate) fn prune(people: &mut Register, settlements: &[Settlement], factions: &[Faction]) {
    let year = people.year;
    let wars: Vec<_> = people.lore.wars.clone();
    let mut wrongs = std::mem::take(&mut people.feuds.wrongs);
    wrongs.retain(|w| {
        let Some(by) = w.by else {
            return true;
        };
        let fighting = (wars.iter()).any(|x| (x.a, x.b) == (w.to, by) && w.fought == Some(x.since));
        // A war's own wrong waits for its peace to say what came of it.
        fighting
            || (stands(w, people, settlements)
                && w.wars < MOST_WARS
                && (w.fought.is_some() || year - w.since < FORGOTTEN_YEARS)
                && !factions[usize::from(w.to)].towns.is_empty()
                && !factions[usize::from(by)].towns.is_empty())
    });
    people.feuds.wrongs = wrongs;
}

/// What the peace of the war `a` declared on `b` in `since` made of its
/// grievance, if it had one. A settled wrong is forgotten.
pub(crate) fn settle(
    people: &mut Register,
    settlements: &[Settlement],
    a: FactionId,
    b: FactionId,
    since: i32,
) -> Option<(Grievance, i32, Outcome)> {
    let i = (people.feuds.wrongs.iter())
        .position(|w| (w.to, w.by, w.fought) == (a, Some(b), Some(since)))?;
    let w = people.feuds.wrongs[i];
    let outcome = if matches!(w.what, Grievance::Slain { .. }) {
        if w.avenged {
            Outcome::Avenged
        } else {
            Outcome::Unanswered
        }
    } else if stands(&w, people, settlements) {
        Outcome::Kept
    } else if holder(w.what, people, settlements) == Some(a) {
        Outcome::Regained
    } else {
        Outcome::Lost
    };
    if !matches!(outcome, Outcome::Kept | Outcome::Unanswered) || w.wars >= MOST_WARS {
        people.feuds.wrongs.remove(i);
    }
    Some((w.what, w.since, outcome))
}

impl Grievance {
    /// What the record of a war over this is filed under, besides the realms.
    pub fn subject(self) -> Option<Subject> {
        match self {
            Grievance::Slain { who } => Some(Subject::Person(who)),
            Grievance::Town { place: t }
            | Grievance::Tribute { town: t }
            | Grievance::Raid { town: t } => Some(Subject::Place(t)),
            Grievance::Artifact { artifact } => Some(Subject::Artifact(artifact)),
            Grievance::Ring { ring } => Some(Subject::LesserRing(ring)),
            Grievance::Star => Some(Subject::Ring),
            Grievance::Treaty | Grievance::Greed => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_is_written_once_rests_after_a_war_and_starts_only_so_many() {
        let mut feuds = Feuds::default();
        let what = Grievance::Slain { who: 7 };
        feuds.note(1, Some(2), what, 10);
        feuds.note(1, Some(2), what, 12);
        feuds.note(1, Some(1), what, 12);
        assert_eq!(feuds.wrongs.len(), 1);
        assert_eq!(feuds.ripe(2, 1, 20), None, "only the wronged realm");
        let i = feuds.ripe(1, 2, 20).expect("ripe");
        assert_eq!(feuds.fight(i, 20), what);
        assert_eq!(feuds.ripe(1, 2, 20 + REST_YEARS - 1), None);
        assert_eq!(feuds.ripe(1, 2, 20 + REST_YEARS), Some(i));
    }

    #[test]
    fn only_the_newest_wrong_is_fought_over_and_a_slain_ruler_avenges_the_dead() {
        let mut feuds = Feuds::default();
        feuds.note(1, Some(2), Grievance::Star, 5);
        feuds.note(1, Some(2), Grievance::Slain { who: 7 }, 9);
        assert_eq!(feuds.ripe(1, 2, 30), Some(1));
        feuds.avenge(1, 2);
        assert!(!feuds.wrongs[0].avenged, "a star is not avenged by blood");
        assert!(feuds.wrongs[1].avenged);
    }
}
