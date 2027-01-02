//! What the colony has done to a realm, and what its wars are over (doc 02).

use super::World;
use crate::grievance::Grievance;
use crate::history::{Happened, Names};
use crate::lesser::RingHands;
use crate::people::PersonId;
use crate::settlement::FactionId;

impl World {
    /// Writes down a deed of the colony's against `realm`.
    pub(super) fn wronged(&mut self, realm: FactionId, what: Grievance) {
        let year = self.people.year;
        self.people.feuds.note(realm, None, what, year);
    }

    /// The colony killed `who` of `realm`: a wrong if they ruled it or were
    /// the ruler's kin.
    pub(super) fn slew(&mut self, realm: FactionId, who: PersonId) {
        let Some(ruler) = self.world_map.factions[usize::from(realm)].ruler else {
            return;
        };
        let kin = || {
            self.people.children(ruler).any(|c| c == who)
                || self.people.family(ruler).contains(&who)
                || self.people.get(ruler).mother == Some(who)
                || self.people.get(ruler).father == Some(who)
        };
        if who == ruler || kin() {
            self.wronged(realm, Grievance::Slain { who });
        }
    }

    /// What `realm` goes to war with the colony over, and the year of it: its
    /// newest real wrong, or else plain greed for what the colony holds.
    pub(super) fn colony_grievance(&self, realm: FactionId) -> (Grievance, i32) {
        let year = self.people.year;
        let feuds = &self.people.feuds;
        let wrong = (feuds.wrongs.iter())
            .filter(|w| w.to == realm && w.by.is_none())
            .max_by_key(|w| w.since);
        if let Some(w) = wrong {
            return (w.what, w.since);
        }
        if self.ring_wanted_by(realm) {
            return (Grievance::Star, year);
        }
        let ring = (self.people.rings.iter())
            .position(|r| r.taken_from == Some(realm) && matches!(r.hands, RingHands::Colony(_)));
        match ring {
            Some(i) => (Grievance::Ring { ring: i as u32 }, year),
            None => (Grievance::Greed, year),
        }
    }

    /// The war with `realm` is over: what it was fought for is done with.
    pub(super) fn forget_colony_war(&mut self, realm: FactionId) {
        let Some(why) = self.people.feuds.colony_reason(realm) else {
            return;
        };
        let feuds = &mut self.people.feuds;
        feuds.colony.retain(|c| c.0 != realm);
        (feuds.wrongs).retain(|w| (w.to, w.by, w.what) != (realm, None, why));
    }

    /// "over ..." in words, for a war a realm declared on the colony.
    pub fn war_words(&self, realm: FactionId) -> Option<String> {
        let entry =
            self.people.history.entries().iter().rev().find(
                |e| matches!(e.what, Happened::ColonyWarFor { realm: r, .. } if r == realm),
            )?;
        let (why, since) = match entry.what {
            Happened::ColonyWarFor { why, since, .. } => (why, since),
            _ => return None,
        };
        self.people
            .feuds
            .colony_reason(realm)
            .filter(|&r| r == why)?;
        let names = Names {
            people: &self.people,
            settlements: &self.world_map.settlements,
            factions: &self.world_map.factions,
            first_king: None,
            length: 0,
            history_seed: 0,
        };
        Some(crate::history::colony_war_words(&names, why, since))
    }
}

#[cfg(test)]
mod tests {
    use super::super::fight::tests::scene;
    use super::*;
    use crate::{Event, Home, SettlementId};

    /// A realm of townsfolk strong and angry enough to declare war.
    fn angry_realm(w: &mut World) -> FactionId {
        let f = (0..w.world_map.factions.len() as FactionId)
            .find(|&f| {
                let faction = &w.world_map.factions[usize::from(f)];
                !faction.is_warren() && w.capital_of != Some(f) && !faction.towns.is_empty()
            })
            .expect("a realm");
        w.world_map.standing[usize::from(f)] = -100;
        f
    }

    #[test]
    fn a_war_on_the_colony_names_what_the_colony_did_or_else_its_greed() {
        let mut w = scene(2, 0);
        let f = angry_realm(&mut w);
        assert_eq!(w.colony_grievance(f).0, Grievance::Greed);

        let town = w.world_map.factions[usize::from(f)].towns[0];
        w.mark_tributary(town);
        assert_eq!(w.colony_grievance(f).0, Grievance::Town { place: town });

        let ruler = w.world_map.factions[usize::from(f)].ruler.expect("a ruler");
        w.people.year += 1;
        w.slew(f, ruler);
        assert_eq!(w.colony_grievance(f).0, Grievance::Slain { who: ruler });
    }

    #[test]
    fn the_war_is_told_with_its_reason_and_peace_ends_the_grievance() {
        let mut w = scene(2, 0);
        let f = angry_realm(&mut w);
        let town = w.world_map.factions[usize::from(f)].towns[0];
        w.mark_tributary(town);
        let what = Grievance::Town { place: town };
        w.start_war(f);
        w.people.feuds.colony_war(f, what);
        w.chronicle(Happened::ColonyWarFor {
            realm: f,
            why: what,
            since: w.people.year,
        });
        let name = w.world_map.settlements[usize::from(town)].name.clone();
        let words = w.war_words(f).expect("a reason");
        assert!(
            words.starts_with(&format!("over the loss of {name} in year ")),
            "{words}"
        );

        w.end_war(f);
        assert_eq!(w.war_words(f), None);
        assert!(w.people.feuds.wrongs.iter().all(|x| x.what != what));
        assert!(w.events.iter().any(|e| matches!(e, Event::WarEnded { .. })));
    }

    #[test]
    fn a_strong_angry_realm_declares_over_its_wrong() {
        let mut w = scene(2, 0);
        let strong = (0..w.world_map.settlements.len() as SettlementId).find(|&t| {
            let realm = w.world_map.settlements[usize::from(t)].faction;
            !w.world_map.factions[usize::from(realm)].is_warren()
                && w.capital_of != Some(realm)
                && w.siege_size(w.people.adults_at(Home::Town(t)).len())
                    .is_some()
        });
        let town = strong.expect("a strong town");
        let f = w.world_map.settlements[usize::from(town)].faction;
        w.world_map.standing[usize::from(f)] = -100;
        let settlements = w.world_map.settlements.len();
        w.world_map.heard.resize(settlements, None);
        w.world_map.heard[usize::from(town)] = Some(0);
        w.wronged(f, Grievance::Raid { town });
        w.realms_declare();
        assert!(w.at_war_with(f), "the realm declares");
        let words = w.war_words(f).expect("a reason");
        assert!(words.starts_with("over the raid on "), "{words}");
    }

    #[test]
    fn declaring_hostile_on_a_partner_breaks_a_treaty() {
        let mut w = scene(2, 0);
        let f = angry_realm(&mut w);
        w.world_map.standing[usize::from(f)] = 0;
        w.world_map.treaties.push(crate::Treaty {
            faction: f,
            kind: crate::TreatyKind::Trade,
            ends: u64::MAX,
        });
        w.declare_hostile(f);
        assert_eq!(w.colony_grievance(f).0, Grievance::Treaty);
    }

    #[test]
    fn wrongs_are_saved_and_an_older_save_holds_none() {
        let mut w = scene(2, 0);
        let f = angry_realm(&mut w);
        w.wronged(f, Grievance::Greed);
        w.people.feuds.colony_war(f, Grievance::Greed);
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.people.feuds, w.people.feuds);
        let old = World::load_bytes(&w.save_bytes_as(104)).expect("an old save loads");
        assert_eq!(old.people.feuds, Default::default());
        assert_eq!(old.war_words(f), None);
        // 106 kept the strangers' bodies and no wrongs.
        let mut before = w.save_bytes_as(106);
        assert!(before.len() < w.save_bytes().len());
        let old = World::load_bytes(&before).expect("a 106 save loads");
        assert_eq!(old.people.feuds, Default::default());
        before[4..8].copy_from_slice(&107u32.to_le_bytes());
        assert!(World::load_bytes(&before).is_err(), "107 keeps them");

        let mut atlas = crate::Atlas::generate(5, crate::ATLAS_SIZES[0]);
        atlas.people.feuds.note(1, Some(2), Grievance::Star, 7);
        let back = crate::Atlas::load_bytes(&atlas.save_bytes()).expect("loads");
        assert_eq!(back.people.feuds, atlas.people.feuds);
    }
}
