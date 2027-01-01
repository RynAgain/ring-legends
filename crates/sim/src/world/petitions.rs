//! Families who reach the map edge wait there to ask to come in (see 15).
//! The colony is asked once a season, on its last day, about all who wait.
//! The player accepts, turns them away, or lets the days run out; migrants
//! not taken go home, defectors wander on. Guests ask as they arrive, and a guest who
//! would stay for good asks apart from the families.

use super::World;
use crate::{
    Allegiance, Event, Happened, Home, Party, PartyId, Pos, Purpose, SEASON_TICKS, SettlementId,
    VisitorKind,
};

/// Days a petition waits for an answer before the migrants leave.
pub const PETITION_DAYS: u8 = 5;
/// Standing lost with their faction when the player turns migrants away.
pub const TURN_AWAY_STANDING: i8 = 2;
/// Standing lost, over the usual, when allies' migrants are turned away.
pub const TURN_AWAY_ALLY_STANDING: i8 = 4;
/// Years back from the latest record that still count as a reason to leave.
const REASON_YEARS: i32 = 10;

/// Why they ask: what drove a family from home, by the register's history,
/// or a stay at the tavern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Reason {
    /// A megabeast fell on their town.
    Beast,
    /// Their town was fought over.
    Battle,
    /// A guest at the tavern who would stay for good.
    Guest,
}

/// A party waiting at the edge.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Petition {
    pub party: Party,
    pub at: Pos,
    /// Days left to answer; 0 until the colony has been asked.
    pub days_left: u8,
    pub reason: Option<Reason>,
    /// Set when they ask to stay a few days, not to join.
    pub visitor: Option<VisitorKind>,
}

impl Petition {
    /// Whether the question has been put to the player.
    pub fn asked(&self) -> bool {
        self.days_left > 0
    }

    /// A guest of the tavern who asks to stay for good.
    pub fn guest_staying(&self) -> bool {
        self.reason == Some(Reason::Guest)
    }

    /// Asking to join on the season's card, unlike either kind of guest.
    pub fn family(&self) -> bool {
        self.visitor.is_none() && !self.guest_staying()
    }

    /// Belonging to no realm, they wander on if not taken.
    pub fn defectors(&self) -> bool {
        matches!(self.party.purpose, Purpose::Defectors(_))
    }
}

impl World {
    pub fn petitions(&self) -> &[Petition] {
        &self.petitions
    }

    /// The party waits at `at` for the season's question.
    pub(super) fn wait_at_edge(&mut self, party: Party, at: Pos) {
        let visitor = match party.purpose {
            Purpose::Visitor(kind) => Some(kind),
            _ => None,
        };
        let reason = self
            .leaving_reason(party.from)
            .filter(|_| visitor.is_none());
        self.petitions.push(Petition {
            party,
            at,
            days_left: 0,
            reason,
            visitor,
        });
    }

    /// Guests ask at once.
    pub(super) fn raise_petition(&mut self, party: Party, at: Pos) {
        self.wait_at_edge(party, at);
        self.ask(self.petitions.len() - 1);
    }

    /// A guest of the tavern asks at once to stay for good.
    pub(super) fn raise_guest_petition(&mut self, party: Party, at: Pos) {
        self.raise_petition(party, at);
        let p = self.petitions.last_mut().expect("just raised");
        p.reason = Some(Reason::Guest);
    }

    /// [`World::raise_guest_petition`], for tests of the card that asks.
    pub fn ask_to_stay_for_tests(&mut self, party: Party, at: Pos) {
        self.raise_guest_petition(party, at);
    }

    /// Puts `party`'s question at once, for tests of the cards that ask.
    pub fn ask_for_tests(&mut self, party: Party, at: Pos) {
        self.raise_petition(party, at);
    }

    pub(super) fn ask(&mut self, index: usize) {
        let p = &mut self.petitions[index];
        p.days_left = PETITION_DAYS;
        if p.visitor.is_none() {
            let defectors = p.defectors();
            self.events.push(Event::PetitionRaised {
                party: p.party.id,
                from: p.party.from,
                count: p.party.members.len() as u16,
                defectors,
            });
        }
    }

    /// On the last day of a season, after the day's walking, the colony is
    /// asked about everyone who waits. The season's families all set out on
    /// its first day, so this has in the same season everyone from less than
    /// a season's walk away; farther families arrive on any day of a later
    /// one, and nobody waits more than a season to be asked.
    pub(super) fn ask_the_waiting(&mut self) {
        if !(self.tick + crate::DAY_TICKS).is_multiple_of(SEASON_TICKS)
            || self.lost
            || self.citizens.is_empty()
        {
            return;
        }
        for i in 0..self.petitions.len() {
            if !self.petitions[i].asked() {
                self.ask(i);
            }
        }
    }

    /// The latest recent happening at their town that would send a family
    /// away.
    fn leaving_reason(&self, town: SettlementId) -> Option<Reason> {
        let entries = self.people.history.entries();
        let latest = entries.last()?.year;
        entries
            .iter()
            .rev()
            .take_while(|e| e.year >= latest - REASON_YEARS)
            .find_map(|e| match e.what {
                Happened::BeastRavaged { place, .. } if place == town => Some(Reason::Beast),
                Happened::Battle {
                    attacker,
                    defender,
                    fallen,
                    ..
                } if fallen > 0 && (attacker == town || defender == town) => Some(Reason::Battle),
                _ => None,
            })
    }

    pub(super) fn answer_petition(&mut self, id: PartyId, accept: bool) {
        let Some(i) = self
            .petitions
            .iter()
            .position(|p| p.party.id == id && p.asked())
        else {
            return;
        };
        let Petition {
            mut party,
            at,
            visitor,
            reason,
            ..
        } = self.petitions.remove(i);
        party.members.retain(|&m| self.people.get(m).alive());
        if party.members.is_empty() {
            return;
        }
        if let Some(kind) = visitor {
            if accept {
                self.begin_stay(party, kind, at);
            } else {
                self.turn_visitors_away(party, kind);
            }
            return;
        }
        if accept {
            // Something may have been built where they wait, or they may
            // be cut off there; with no edge to stand on at all they
            // leave, as if unanswered.
            let here = self.reach.region(&self.map, at);
            let way = if self.map.walkable(at) && here == self.colony_home() {
                Some(at)
            } else {
                self.home_entry(party.last_step())
                    .or_else(|| self.map.walkable(at).then_some(at))
                    .or_else(|| self.entry(party.last_step()))
            };
            match way {
                Some(at) => self.welcome_party(&party, at),
                None => self.give_up(Petition {
                    party,
                    at,
                    visitor,
                    days_left: 0,
                    reason,
                }),
            }
            return;
        }
        if matches!(party.purpose, Purpose::Defectors(_)) {
            self.refuse_defectors(party);
            return;
        }
        let faction = self.world_map.settlements[usize::from(party.from)].faction;
        let standing = self.world_map.standing[usize::from(faction)];
        self.world_map.standing[usize::from(faction)] = self.turned_away(faction, standing);
        self.events.push(Event::MigrantsTurnedAway {
            party: party.id,
            from: party.from,
            count: party.members.len() as u16,
        });
        self.send_home(party);
    }

    /// Answers every family that has asked to join.
    pub(super) fn answer_all_petitions(&mut self, accept: bool) {
        let asked: Vec<PartyId> = self
            .petitions
            .iter()
            .filter(|p| p.asked() && p.family())
            .map(|p| p.party.id)
            .collect();
        for id in asked {
            self.answer_petition(id, accept);
        }
    }

    /// Where standing with `faction` goes when a family of it is turned away.
    fn turned_away(&self, faction: u16, standing: i8) -> i8 {
        if self.world_map.factions[usize::from(faction)].is_warren() {
            return standing;
        }
        let lost = if self.world_map.holds(faction, crate::TreatyKind::Alliance) {
            TURN_AWAY_ALLY_STANDING
        } else {
            TURN_AWAY_STANDING
        };
        standing.saturating_sub(lost).max(-100)
    }

    /// The standing, over every realm, that turning these families away
    /// would cost. Defectors belong to none.
    pub fn turn_away_cost(&self, parties: &[PartyId]) -> u32 {
        let mut standing = self.world_map.standing.clone();
        for p in &self.petitions {
            if parties.contains(&p.party.id) && p.party.purpose == Purpose::Migrants {
                let faction = self.world_map.settlements[usize::from(p.party.from)].faction;
                let s = &mut standing[usize::from(faction)];
                *s = self.turned_away(faction, *s);
            }
        }
        (self.world_map.standing.iter().zip(&standing))
            .map(|(&was, &is)| (i32::from(was) - i32::from(is)) as u32)
            .sum()
    }

    /// Once a day each asked petition has a day less, and at none left the
    /// party leaves. A raid or a lost colony sends every waiting family off
    /// with no question and no standing lost.
    pub(super) fn age_petitions(&mut self) {
        for mut petition in std::mem::take(&mut self.petitions) {
            petition
                .party
                .members
                .retain(|&m| self.people.get(m).alive());
            if petition.party.members.is_empty() {
                continue;
            }
            let gone = self.lost || self.citizens.is_empty();
            if self.under_raid() {
                if petition.defectors() {
                    self.defectors_move_on(petition.party);
                } else {
                    self.pass_by(petition.party);
                }
            } else if petition.days_left == 1 || (gone && petition.visitor.is_none()) {
                self.give_up(petition);
            } else {
                petition.days_left = petition.days_left.saturating_sub(1);
                self.petitions.push(petition);
            }
        }
    }

    /// Nobody answered.
    fn give_up(&mut self, petition: Petition) {
        let party = petition.party;
        if let Some(kind) = petition.visitor {
            self.turn_visitors_away(party, kind);
        } else if matches!(party.purpose, Purpose::Defectors(_)) {
            self.refuse_defectors(party);
        } else {
            self.events.push(Event::PetitionLapsed {
                party: party.id,
                from: party.from,
                count: party.members.len() as u16,
            });
            self.send_home(party);
        }
    }

    /// Refused or left waiting, they do not seek the colony again.
    fn refuse_defectors(&mut self, mut party: Party) {
        party.agreed = Some(false);
        self.defectors_move_on(party);
    }

    fn defectors_move_on(&mut self, party: Party) {
        self.events.push(Event::DefectorsMovedOn {
            from: party.from,
            count: party.members.len() as u16,
        });
        self.seek_shelter(party);
    }

    pub(super) fn send_home(&mut self, mut party: Party) {
        party.turn_back(&self.world_map);
        if party.arrived() {
            self.settle_party(&party);
        } else {
            self.world_map.parties.push(party);
        }
    }

    /// A member who died since the last day's step is dropped at the next.
    pub(super) fn petition_violation(&self) -> Option<PartyId> {
        self.petitions.iter().find_map(|p| {
            let kind = match p.party.purpose {
                Purpose::Migrants | Purpose::Defectors(_) => p.visitor.is_none(),
                Purpose::Visitor(kind) => p.visitor == Some(kind) && p.asked(),
                _ => false,
            };
            let on_road = p.party.members.iter().all(|&m| {
                (m as usize) < self.people.len() && {
                    let person = self.people.get(m);
                    !person.alive()
                        || person.home == Home::Road
                            && (!p.defectors() || person.allegiance == Allegiance::Independent)
                }
            });
            (!kind || !on_road).then_some(p.party.id)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ATLAS_SIZES, Atlas, DAY_TICKS, Gone, Map, Rng, SAVE_VERSION, Shelter, TreatyKind,
        Violation, WorldMap,
    };

    const ASKING_DAY: u64 = SEASON_TICKS - DAY_TICKS;

    fn world() -> World {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let site = (0..a.size * a.size)
            .map(|i| (i % a.size, i / a.size))
            .find(|&(x, y)| a.can_settle(x, y) && WorldMap::new(&a, (x, y)).days_away[0].is_some())
            .expect("a site town 0 can reach");
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.set_migration(false);
        let mut wm = WorldMap::new(&a, site);
        wm.standing.iter_mut().for_each(|s| *s = 60);
        w.set_world_map(wm);
        w.set_people(a.people.clone());
        let founder = w.people.adults_at(Home::Town(1))[0];
        w.spawn_person(Pos::new(8, 8, 10), founder);
        w
    }

    /// One adult of town 0 at the edge, waiting to be asked about.
    fn waiting(w: &mut World, purpose: Purpose) -> PartyId {
        let t = &w.world_map.settlements[0];
        let route = w.world_map.route((t.x, t.y), w.world_map.site).unwrap();
        let pick = w.people.adults_at(Home::Town(0))[0];
        let allegiance = if matches!(purpose, Purpose::Defectors(_)) {
            Allegiance::Independent
        } else {
            w.people.get(pick).allegiance
        };
        w.people.resettle(pick, Home::Road, allegiance);
        let id = w.world_map.next_party;
        w.world_map.next_party += 1;
        let mut party = Party::new(id, purpose, vec![pick], 0, route, &w.world_map);
        while !party.arrived() {
            party.walk(&w.world_map);
        }
        w.wait_at_edge(party, Pos::new(0, 8, 10));
        id
    }

    fn defectors(w: &mut World) -> PartyId {
        waiting(w, Purpose::Defectors(Shelter::Colony))
    }

    fn ask(w: &mut World) {
        w.tick = ASKING_DAY;
        w.ask_the_waiting();
    }

    fn standing(w: &World) -> i8 {
        let faction = w.world_map.settlements[0].faction;
        w.world_map.standing[usize::from(faction)]
    }

    fn walking(w: &World, id: PartyId) -> &Party {
        let p = w.world_map.parties.iter().find(|p| p.id == id);
        p.expect("on the road")
    }

    /// Moves the one waiting party onto a tile nothing leads to.
    fn cut_off_spot(w: &mut World) -> Pos {
        let spot = Pos::new(8, 8, 2);
        let floor = crate::Tile::new(crate::material::STONE, crate::Shape::Floor);
        w.map.set(spot, floor);
        w.reach.rebuild(&w.map);
        w.petitions[0].at = spot;
        spot
    }

    #[test]
    fn a_family_with_no_way_from_any_edge_comes_in_where_it_waits() {
        let mut w = world();
        let id = defectors(&mut w);
        let spot = cut_off_spot(&mut w);
        let (sx, sy, sz) = w.map.size();
        for x in 0..sx {
            for y in 0..sy {
                for z in 0..sz {
                    if x == 0 || y == 0 || x == sx - 1 || y == sy - 1 {
                        wall(&mut w, Pos::new(x, y, z));
                    }
                }
            }
        }
        w.reach.rebuild(&w.map);
        ask(&mut w);
        w.answer_petition(id, true);
        assert_eq!(w.citizens.len(), 2);
        assert!(w.citizens.iter().any(|(_, c)| c.pos == spot));
    }

    #[test]
    fn a_family_waiting_under_a_new_wall_comes_in_by_the_edge_with_no_home_to_aim_for() {
        let mut w = world();
        let id = defectors(&mut w);
        ask(&mut w);
        w.stockpile.clear();
        w.furniture.clear();
        let spot = w.petitions[0].at;
        wall(&mut w, spot);
        w.reach.rebuild(&w.map);
        w.answer_petition(id, true);
        assert_eq!(w.citizens.len(), 2);
        assert!(w.citizens.iter().all(|(_, c)| c.pos != spot));
    }

    #[test]
    fn a_family_cut_off_where_it_waits_comes_in_by_another_edge() {
        for cut in [false, true] {
            let mut w = world();
            let id = defectors(&mut w);
            let spot = if cut {
                cut_off_spot(&mut w)
            } else {
                Pos::new(0, 8, 10)
            };
            ask(&mut w);
            w.answer_petition(id, true);
            let home = Pos::new(8, 8, 10);
            assert_eq!(w.citizens.len(), 2);
            for (_, c) in w.citizens.iter() {
                assert!(w.connected(c.pos, home), "{cut} {:?}", c.pos);
            }
            let kept = w.citizens.iter().any(|(_, c)| c.pos == spot);
            assert!(cut || kept, "where they waited");
        }
    }

    #[test]
    fn families_wait_unasked_until_the_last_day_of_the_season() {
        let mut w = world();
        let first = waiting(&mut w, Purpose::Migrants);
        let second = defectors(&mut w);
        for day in 0..u64::from(PETITION_DAYS) * 2 {
            w.tick = day * DAY_TICKS;
            w.age_petitions();
            w.ask_the_waiting();
        }
        assert!(
            w.petitions.iter().all(|p| !p.asked()),
            "none lapsed unasked"
        );
        assert_eq!(w.petitions.len(), 2);
        w.events.clear();
        ask(&mut w);
        assert!(w.petitions.iter().all(|p| p.days_left == PETITION_DAYS));
        let raised: Vec<(PartyId, bool)> = w
            .events
            .iter()
            .filter_map(|e| match *e {
                Event::PetitionRaised {
                    party, defectors, ..
                } => Some((party, defectors)),
                _ => None,
            })
            .collect();
        assert_eq!(raised, [(first, false), (second, true)]);
        // A latecomer waits for the next season, and asking again leaves
        // the others' days alone.
        w.age_petitions();
        let late = waiting(&mut w, Purpose::Migrants);
        w.events.clear();
        w.tick = ASKING_DAY + DAY_TICKS;
        w.ask_the_waiting();
        assert!(w.events.is_empty());
        w.tick = ASKING_DAY + SEASON_TICKS;
        w.ask_the_waiting();
        assert_eq!(w.events.len(), 1);
        let days: Vec<(PartyId, u8)> = (w.petitions.iter())
            .map(|p| (p.party.id, p.days_left))
            .collect();
        assert_eq!(
            days,
            [
                (first, PETITION_DAYS - 1),
                (second, PETITION_DAYS - 1),
                (late, PETITION_DAYS)
            ]
        );
    }

    #[test]
    fn a_family_not_yet_asked_about_cannot_be_answered() {
        let mut w = world();
        let id = waiting(&mut w, Purpose::Migrants);
        w.answer_petition(id, true);
        w.answer_all_petitions(true);
        assert_eq!(w.citizens.len(), 1);
        assert_eq!(w.petitions.len(), 1);
    }

    #[test]
    fn accepted_defectors_join_and_no_standing_moves() {
        let mut w = world();
        let id = defectors(&mut w);
        let member = w.petitions[0].party.members[0];
        ask(&mut w);
        let before = w.world_map.standing.clone();
        w.events.clear();
        w.answer_petition(id, true);
        assert_eq!(w.people.get(member).home, Home::Colony);
        assert_eq!(w.citizens.len(), 2);
        assert_eq!(w.world_map.standing, before);
        assert!(
            w.events
                .iter()
                .any(|e| matches!(e, Event::DefectorsArrived { count: 1, .. }))
        );
    }

    #[test]
    fn defectors_not_taken_wander_on_and_never_come_back() {
        for lapse in [false, true] {
            let mut w = world();
            let id = defectors(&mut w);
            ask(&mut w);
            let before = w.world_map.standing.clone();
            w.events.clear();
            if lapse {
                for _ in 0..PETITION_DAYS {
                    w.age_petitions();
                }
            } else {
                w.answer_petition(id, false);
            }
            assert!(w.petitions.is_empty());
            assert_eq!(w.world_map.standing, before, "{lapse}");
            assert_eq!(
                w.events,
                [Event::DefectorsMovedOn { from: 0, count: 1 }],
                "{lapse}"
            );
            for _ in 0..400 {
                let party = walking(&w, id);
                assert_ne!(party.purpose, Purpose::Defectors(Shelter::Colony));
                w.travel();
                if w.world_map.parties.iter().all(|p| p.id != id) {
                    break;
                }
            }
            assert!(w.petitions.is_empty(), "they did not ask again");
            assert_eq!(w.check_invariants(), Ok(()));
        }
    }

    #[test]
    fn a_raid_sends_the_waiting_off_at_no_cost() {
        let mut w = world();
        let family = waiting(&mut w, Purpose::Migrants);
        let others = defectors(&mut w);
        let member = w.petitions[0].party.members[0];
        let before = standing(&w);
        w.set_raid_for_tests(true);
        w.age_petitions();
        assert!(w.petitions.is_empty());
        assert_eq!(standing(&w), before);
        // Migrants go to another town of their realm or home.
        assert_ne!(w.people.get(member).home, Home::Colony);
        assert!(
            w.people.get(member).home != Home::Road
                || w.world_map
                    .parties
                    .iter()
                    .any(|p| p.id == family && p.homeward)
        );
        assert!(matches!(walking(&w, others).purpose, Purpose::Defectors(_)));
        // Not refused, so the colony stays open to them.
        assert_eq!(walking(&w, others).agreed, None);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn defectors_reaching_a_raided_colony_walk_past() {
        let mut w = world();
        let id = defectors(&mut w);
        let party = w.petitions.remove(0).party;
        w.set_raid_for_tests(true);
        w.world_map.parties.push(party);
        w.travel();
        assert!(w.petitions.is_empty());
        assert!(walking(&w, id).purpose != Purpose::Defectors(Shelter::Colony));
    }

    #[test]
    fn a_lost_colony_is_not_asked_and_the_waiting_leave() {
        for asked in [false, true] {
            let mut w = world();
            let family = waiting(&mut w, Purpose::Migrants);
            let others = defectors(&mut w);
            if asked {
                ask(&mut w);
            }
            let before = standing(&w);
            w.lost = true;
            w.events.clear();
            ask(&mut w);
            assert!(w.events.is_empty(), "no question");
            w.age_petitions();
            assert!(w.petitions.is_empty());
            assert_eq!(standing(&w), before);
            assert!(walking(&w, family).homeward);
            assert!(matches!(walking(&w, others).purpose, Purpose::Defectors(_)));
            assert_eq!(w.check_invariants(), Ok(()));
        }
    }

    #[test]
    fn a_death_while_waiting_drops_the_person_and_then_the_family() {
        let mut w = world();
        let id = waiting(&mut w, Purpose::Migrants);
        let first = w.petitions[0].party.members[0];
        let second = w.people.adults_at(Home::Town(0))[0];
        let allegiance = w.people.get(second).allegiance;
        w.people.resettle(second, Home::Road, allegiance);
        w.petitions[0].party.members.push(second);
        w.people.end(first, Gone::Died);
        assert_eq!(w.check_invariants(), Ok(()));
        w.age_petitions();
        assert_eq!(w.petitions[0].party.members, [second]);
        ask(&mut w);
        w.people.end(second, Gone::Died);
        w.events.clear();
        w.answer_petition(id, true);
        assert_eq!(w.citizens.len(), 1);
        assert!(w.petitions.is_empty() && w.events.is_empty());

        waiting(&mut w, Purpose::Migrants);
        let only = w.petitions[0].party.members[0];
        w.people.end(only, Gone::Died);
        w.age_petitions();
        assert!(w.petitions.is_empty());
    }

    #[test]
    fn waiting_families_survive_a_save_and_older_saves_still_load() {
        let mut w = world();
        waiting(&mut w, Purpose::Migrants);
        defectors(&mut w);
        // Older saves have no list of rings.
        w.people.rings.clear();
        // Older saves load with the automatic judge off.
        w.set_auto_judge(false);
        for version in [SAVE_VERSION - 1, SAVE_VERSION] {
            let bytes = w.save_bytes_as(version);
            let loaded = World::load_bytes(&bytes).expect("loads");
            assert_eq!(loaded.petitions(), w.petitions());
            assert_eq!(loaded.state_hash(), w.state_hash());
        }
        // A question already open in a 75 save can still be answered.
        ask(&mut w);
        let id = w.petitions[0].party.id;
        let bytes = w.save_bytes_as(75);
        let mut loaded = World::load_bytes(&bytes).expect("loads");
        loaded.answer_petition(id, true);
        assert_eq!(loaded.citizens.len(), 2);
    }

    /// A guest of town 0 whose stay ended with asking to stay for good.
    fn guest(w: &mut World) -> PartyId {
        for _ in 0..64 {
            let id = waiting(w, Purpose::Visitor(VisitorKind::Scholar));
            let asked = w.petitions.pop().expect("waiting");
            assert_eq!(asked.party.id, id);
            w.begin_stay_for_tests(asked.party, VisitorKind::Scholar, asked.at);
            w.stay_day();
            if let Some(p) = w.petitions.iter().find(|p| p.guest_staying()) {
                return p.party.id;
            }
            w.world_map.parties.clear();
        }
        panic!("no guest asked to stay");
    }

    #[test]
    fn a_guest_who_would_stay_asks_at_once_and_all_answers_skip_them() {
        for accept in [true, false] {
            let mut w = world();
            waiting(&mut w, Purpose::Migrants);
            waiting(&mut w, Purpose::Migrants);
            let id = guest(&mut w);
            let asked: Vec<bool> = w.petitions.iter().map(Petition::asked).collect();
            assert_eq!(asked, [false, false, true]);
            assert!(!w.petitions[2].family() && w.petitions[2].visitor.is_none());
            assert_eq!(w.check_invariants(), Ok(()));
            ask(&mut w);
            let before = standing(&w);
            w.answer_all_petitions(accept);
            assert_eq!(w.petitions.len(), 1);
            assert_eq!(w.petitions[0].party.id, id);
            let (lost, joined) = if accept {
                (-2 * crate::MIGRANT_GOODWILL, 2)
            } else {
                (2 * TURN_AWAY_STANDING, 0)
            };
            assert_eq!(standing(&w), before - lost);
            assert_eq!(w.citizens.len(), 1 + joined);
        }
    }

    #[test]
    fn the_guests_own_answer_takes_them_in_or_sends_them_home() {
        for accept in [true, false] {
            let mut w = world();
            let id = guest(&mut w);
            let before = standing(&w);
            assert_eq!(w.turn_away_cost(&[id]), 2);
            w.answer_petition(id, accept);
            assert!(w.petitions.is_empty());
            if accept {
                assert_eq!(w.citizens.len(), 2);
            } else {
                assert_eq!(standing(&w), before - TURN_AWAY_STANDING);
                walking(&w, id);
            }
        }
    }

    #[test]
    fn a_guests_question_is_saved_and_hashed() {
        let mut w = world();
        waiting(&mut w, Purpose::Migrants);
        guest(&mut w);
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.petitions(), w.petitions());
        assert!(loaded.petitions()[1].guest_staying());
        assert_eq!(loaded.state_hash(), w.state_hash());
        let hash = w.state_hash();
        w.petitions[1].reason = None;
        assert_ne!(w.state_hash(), hash);
    }

    #[test]
    fn the_asks_the_card_tests_use_put_their_question_at_once() {
        for stays in [false, true] {
            let mut w = world();
            waiting(&mut w, Purpose::Migrants);
            let p = w.petitions.pop().expect("waiting");
            if stays {
                w.ask_to_stay_for_tests(p.party, p.at);
            } else {
                w.ask_for_tests(p.party, p.at);
            }
            let asked: Vec<(bool, bool)> = (w.petitions.iter())
                .map(|p| (p.asked(), p.guest_staying()))
                .collect();
            assert_eq!(asked, [(true, stays)]);
        }
    }

    #[test]
    fn what_a_waiting_party_is_shows_in_the_hash() {
        let mut w = world();
        defectors(&mut w);
        let hash = w.state_hash();
        w.petitions[0].party.purpose = Purpose::Migrants;
        assert_ne!(w.state_hash(), hash);
    }

    #[test]
    fn a_broken_petition_is_found() {
        let mut w = world();
        let id = defectors(&mut w);
        assert_eq!(w.check_invariants(), Ok(()));
        let broken = Err(Violation::PartyStalled { party: id });
        let member = w.petitions[0].party.members[0];
        w.people
            .resettle(member, Home::Road, Allegiance::Faction(0));
        assert_eq!(w.check_invariants(), broken, "a defector with a realm");
        w.people
            .resettle(member, Home::Town(0), Allegiance::Independent);
        assert_eq!(w.check_invariants(), broken, "not on the road");
        w.people
            .resettle(member, Home::Road, Allegiance::Independent);
        w.petitions[0].party.purpose = Purpose::Caravan;
        assert_eq!(w.check_invariants(), broken, "nothing that asks");
        w.petitions[0].party.purpose = Purpose::Visitor(VisitorKind::Scholar);
        assert_eq!(w.check_invariants(), broken, "guests without their kind");
        w.petitions[0].visitor = Some(VisitorKind::Scholar);
        assert_eq!(w.check_invariants(), broken, "guests ask as they come");
        w.petitions[0].days_left = 1;
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn turning_all_away_costs_what_each_would_and_the_label_knows() {
        let mut w = world();
        let ids = [
            waiting(&mut w, Purpose::Migrants),
            waiting(&mut w, Purpose::Migrants),
            defectors(&mut w),
        ];
        ask(&mut w);
        assert_eq!(
            w.turn_away_cost(&ids),
            2 * u32::from(TURN_AWAY_STANDING as u8)
        );
        assert_eq!(w.turn_away_cost(&ids[..1]), 2);
        assert_eq!(w.turn_away_cost(&ids[2..]), 0);
        let faction = w.world_map.settlements[0].faction;
        w.world_map.standing[usize::from(faction)] = -99;
        assert_eq!(w.turn_away_cost(&ids), 1, "standing has a floor");
        w.world_map.standing[usize::from(faction)] = 60;
        w.world_map.treaties.push(crate::Treaty {
            faction,
            kind: TreatyKind::Alliance,
            ends: u64::MAX,
        });
        assert_eq!(w.turn_away_cost(&ids), 8);
        w.answer_all_petitions(false);
        assert_eq!(standing(&w), 52);
        assert!(w.petitions.is_empty());
        assert_eq!(w.citizens.len(), 1);
    }

    #[test]
    fn accepting_all_takes_in_every_asked_family_but_no_guests() {
        let mut w = world();
        waiting(&mut w, Purpose::Migrants);
        defectors(&mut w);
        waiting(&mut w, Purpose::Visitor(VisitorKind::Performer));
        w.ask(2);
        ask(&mut w);
        let before = standing(&w);
        w.answer_all_petitions(true);
        assert_eq!(w.citizens.len(), 3);
        assert_eq!(standing(&w), before + crate::MIGRANT_GOODWILL);
        assert_eq!(w.petitions.len(), 1);
        assert!(w.petitions[0].visitor.is_some());
    }

    fn wall(w: &mut World, at: Pos) {
        let rock = crate::Tile::new(crate::material::STONE, crate::Shape::Wall);
        w.map.set(at, rock);
    }

    #[test]
    fn a_yes_brings_them_in_though_their_spot_was_built_over() {
        let mut w = world();
        let id = waiting(&mut w, Purpose::Migrants);
        ask(&mut w);
        let at = w.petitions[0].at;
        wall(&mut w, at);
        let before = w.citizens.len();
        w.answer_petition(id, true);
        assert_eq!(w.citizens.len(), before + 1);
    }

    #[test]
    fn a_yes_with_no_way_in_sends_them_off_and_loses_nobody() {
        let mut w = world();
        let id = waiting(&mut w, Purpose::Migrants);
        ask(&mut w);
        let who = w.petitions[0].party.members[0];
        let (sx, sy, sz) = w.map.size();
        for x in 0..sx {
            for y in 0..sy {
                for z in 0..sz {
                    if x == 0 || y == 0 || x == sx - 1 || y == sy - 1 {
                        wall(&mut w, Pos::new(x, y, z));
                    }
                }
            }
        }
        let before = w.citizens.len();
        w.answer_petition(id, true);
        assert_eq!(w.citizens.len(), before);
        assert!(w.petitions.is_empty());
        let walking = w.world_map.parties.iter().any(|p| p.members.contains(&who));
        assert!(walking || w.people.get(who).home != Home::Road);
    }

    #[test]
    fn refused_defectors_never_choose_the_colony_again() {
        let mut w = world();
        let id = defectors(&mut w);
        ask(&mut w);
        w.answer_petition(id, false);
        let refused = walking(&w, id).agreed;
        let t = &w.world_map.settlements[0];
        let route = w.world_map.route((t.x, t.y), w.world_map.site).unwrap();
        // An even party id looks to the colony before the towns.
        let mut back = Party::new(
            1000,
            Purpose::Defectors(Shelter::Wandering),
            vec![w.people.adults_at(Home::Town(0))[0]],
            0,
            route,
            &w.world_map,
        );
        let colony = |w: &World, p: &Party| matches!(w.find_shelter(p), Some((Shelter::Colony, _)));
        assert!(colony(&w, &back), "open to those never refused");
        back.agreed = refused;
        assert!(!colony(&w, &back));
    }

    #[test]
    fn a_colony_with_nobody_in_it_is_not_asked() {
        let mut w = world();
        waiting(&mut w, Purpose::Migrants);
        let founder = w.citizens.iter().next().unwrap().0;
        w.kill(founder, crate::Death::OldAge);
        w.lost = false;
        w.events.clear();
        ask(&mut w);
        assert!(w.events.is_empty());
        assert!(!w.petitions[0].asked());
    }
}
