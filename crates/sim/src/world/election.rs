//! The leader is elected: every adult citizen but the noble votes for one
//! of the others not in jail, and the most voted leads. A tie goes to the higher score
//! from all voters, then to who arrived first.

use std::cmp::Reverse;

use super::posts::Post;
use super::{CitizenId, World};
use crate::{Attribute, DAY_TICKS, Event, Facet, LifeStage, PersonId, YEAR_TICKS};

/// Day of the colony's first election.
pub const FIRST_ELECTION_DAY: u64 = 40;
/// Days from one election to the next.
pub const ELECTION_DAYS: u64 = YEAR_TICKS / DAY_TICKS;
/// Days until a new election once the leader is gone.
pub const REPLACE_LEADER_DAYS: u64 = 3;

// What a voter weighs in a candidate.
const BOND_WEIGHT: i32 = 1;
const FAMILY_WEIGHT: i32 = 20;
/// For each point of presence over 10.
const PRESENCE_WEIGHT: i32 = 2;
const MOOD_WEIGHT: i32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Election {
    /// Day of the next vote; none until the colony's first day passes.
    next: Option<u64>,
    /// Who got votes at the last one, the most first.
    votes: Vec<(CitizenId, u16)>,
}

impl World {
    /// Days until the next election, once one is set.
    pub fn days_to_election(&self) -> Option<u64> {
        let today = self.tick / DAY_TICKS;
        self.election.next.map(|day| day.saturating_sub(today))
    }

    /// The votes of the last election, the most first.
    pub fn leader_votes(&self) -> &[(CitizenId, u16)] {
        &self.election.votes
    }

    /// Once a day: sets the date of the next vote, brings it forward when
    /// the leader is gone, and holds it when it is due.
    pub(super) fn election_day(&mut self) {
        let today = self.tick / DAY_TICKS;
        let led = self
            .holder(Post::Leader)
            .is_some_and(|l| self.citizens.get(l).is_some());
        // An older save keeps the leader the player picked until the next
        // yearly date.
        let mut next = self.election.next.unwrap_or_else(|| {
            let mut day = FIRST_ELECTION_DAY;
            while led && day <= today {
                day += ELECTION_DAYS;
            }
            day
        });
        if !led && today >= FIRST_ELECTION_DAY {
            next = next.clamp(today, today + REPLACE_LEADER_DAYS);
        }
        if today >= next {
            self.hold_election();
            next = today + ELECTION_DAYS;
        }
        self.election.next = Some(next);
    }

    /// Votes today and counts the year to the next vote from now.
    pub(super) fn elect_now(&mut self) {
        self.election.next = Some(self.tick / DAY_TICKS + ELECTION_DAYS);
        self.hold_election();
    }

    fn hold_election(&mut self) {
        let voters: Vec<CitizenId> = self
            .citizens
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| self.stage_of(id) >= LifeStage::Adult && Some(id) != self.noble())
            .collect();
        let candidates: Vec<CitizenId> = (voters.iter().copied())
            .filter(|&id| self.citizens.get(id).is_some_and(|c| c.jail.is_none()))
            .collect();
        // Votes and summed score of each candidate, in the order of `candidates`.
        let mut tally = vec![(0u16, 0i32); candidates.len()];
        for &voter in &voters {
            let mut choice: Option<(i32, Reverse<u32>, usize)> = None;
            for (i, &other) in candidates.iter().enumerate() {
                if other == voter {
                    continue;
                }
                let score = self.regard_for_leader(voter, other);
                tally[i].1 += score;
                let key = (score, Reverse(self.arrival(other)), i);
                if choice.is_none_or(|best| (key.0, key.1) > (best.0, best.1)) {
                    choice = Some(key);
                }
            }
            if let Some((_, _, i)) = choice {
                tally[i].0 += 1;
            }
        }
        let mut order: Vec<usize> = (0..candidates.len()).collect();
        order.sort_by_key(|&i| {
            let (votes, score) = tally[i];
            (Reverse(votes), Reverse(score), self.arrival(candidates[i]))
        });
        let Some(&first) = order.first() else {
            return;
        };
        let winner = candidates[first];
        let gave_up = self.post_of(winner).filter(|&p| p != Post::Leader);
        if let Some(post) = gave_up {
            self.posts[post.code()] = None;
        }
        self.posts[Post::Leader.code()] = Some(winner);
        self.election.votes = order
            .iter()
            .filter(|&&i| tally[i].0 > 0)
            .map(|&i| (candidates[i], tally[i].0))
            .collect();
        self.events.push(Event::LeaderElected {
            citizen: winner,
            votes: tally[first].0,
            gave_up,
        });
    }

    fn arrival(&self, cid: CitizenId) -> u32 {
        self.citizens.get(cid).map_or(u32::MAX, |c| c.arrived)
    }

    fn regard_for_leader(&self, voter: CitizenId, candidate: CitizenId) -> i32 {
        let (Some(v), Some(c)) = (self.citizens.get(voter), self.citizens.get(candidate)) else {
            return 0;
        };
        let (mut bond, mut family) = (0, false);
        if let (Some(a), Some(b)) = (v.person, c.person) {
            bond = i32::from(v.bonds.score(b));
            family = self.close_family(a, b);
        }
        BOND_WEIGHT * bond
            + FAMILY_WEIGHT * i32::from(family)
            + PRESENCE_WEIGHT * (c.mind.attribute(Attribute::Presence) - 10)
            + MOOD_WEIGHT * c.feelings.mood_score(c.mind.facet(Facet::Temper))
    }

    /// Partners, parent and child, or sharing a parent.
    fn close_family(&self, a: PersonId, b: PersonId) -> bool {
        let (x, y) = (self.people.get(a), self.people.get(b));
        let shares = |p: Option<PersonId>, q: Option<PersonId>| p.is_some() && p == q;
        x.partner == Some(b)
            || x.mother == Some(b)
            || x.father == Some(b)
            || y.mother == Some(a)
            || y.father == Some(a)
            || shares(x.mother, y.mother)
            || shares(x.father, y.father)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{citizen, folk, hall};
    use crate::{Bond, Command, Jail, Pos, Rng};

    /// A hall with `n` adults who have nothing to tell them apart.
    fn alike(n: i32) -> (World, Vec<CitizenId>) {
        let mut w = hall();
        let ids = (0..n).map(|x| citizen(&mut w, x, 0)).collect();
        (w, ids)
    }

    fn vote_on(w: &mut World, day: u64) {
        w.tick = day * DAY_TICKS;
        w.election_day();
    }

    fn likes(w: &mut World, voter: CitizenId, other: PersonId, score: i16) {
        let c = w.citizens.get_mut(voter).expect("live");
        c.bonds.list.retain(|b| b.other != other);
        c.bonds.list.push(Bond { other, score });
    }

    #[test]
    fn a_new_fort_elects_a_leader_on_the_first_date() {
        let (mut w, ids) = alike(3);
        w.tick = FIRST_ELECTION_DAY * DAY_TICKS - DAY_TICKS - 1;
        w.step();
        assert_eq!(w.holder(Post::Leader), None);
        assert_eq!(w.days_to_election(), Some(1));
        w.tick = FIRST_ELECTION_DAY * DAY_TICKS - 1;
        w.step();
        assert_eq!(w.holder(Post::Leader), Some(ids[0]));
        assert!(w.events().iter().any(|e| matches!(
            e,
            Event::LeaderElected {
                votes: 2,
                gave_up: None,
                ..
            }
        )));
        assert_eq!(w.days_to_election(), Some(ELECTION_DAYS));
    }

    #[test]
    fn a_tie_goes_to_who_arrived_first() {
        let (mut w, ids) = alike(2);
        vote_on(&mut w, FIRST_ELECTION_DAY);
        assert_eq!(w.leader_votes(), [(ids[0], 1), (ids[1], 1)]);
        assert_eq!(w.holder(Post::Leader), Some(ids[0]));
    }

    #[test]
    fn an_empty_fort_and_a_lone_adult_vote_without_breaking() {
        let mut w = hall();
        vote_on(&mut w, FIRST_ELECTION_DAY);
        assert_eq!(w.holder(Post::Leader), None);
        let lone = citizen(&mut w, 1, 1);
        for day in 1..=REPLACE_LEADER_DAYS + 1 {
            vote_on(&mut w, FIRST_ELECTION_DAY + day);
        }
        assert_eq!(w.holder(Post::Leader), Some(lone));
        assert!(w.leader_votes().is_empty());
    }

    #[test]
    fn the_best_liked_wins_and_the_same_world_gives_the_same_winner() {
        let run = || {
            let mut w = hall();
            let folk = folk(&mut w, 4);
            for &(voter, person) in &folk {
                if person != folk[2].1 {
                    likes(&mut w, voter, folk[2].1, 40);
                }
            }
            vote_on(&mut w, FIRST_ELECTION_DAY);
            (w.holder(Post::Leader), folk[2].0, w.state_hash())
        };
        let (first, liked, hash) = run();
        assert_eq!(first, Some(liked));
        assert_eq!(run(), (first, liked, hash));
    }

    #[test]
    fn family_counts_for_a_candidate() {
        let mut w = hall();
        let parents = folk(&mut w, 2);
        let child = w
            .people
            .birth(parents[0].1, Some(parents[1].1), &mut Rng::new(1));
        let child = w.add_citizen(Pos::new(5, 0, 5), Some(child));
        let c = w.citizens.get(parents[0].0).expect("live");
        let own = PRESENCE_WEIGHT * (c.mind.attribute(Attribute::Presence) - 10)
            + MOOD_WEIGHT * c.feelings.mood_score(c.mind.facet(Facet::Temper));
        assert_eq!(
            w.regard_for_leader(child, parents[0].0),
            FAMILY_WEIGHT + own
        );
    }

    #[test]
    fn neither_a_child_nor_the_noble_votes_or_wins() {
        let mut w = hall();
        let folk = folk(&mut w, 3);
        let baby = w.people.birth(folk[0].1, Some(folk[1].1), &mut Rng::new(1));
        let child = w.add_citizen(Pos::new(5, 0, 5), Some(baby));
        w.posts[Post::Noble.code()] = Some(folk[2].0);
        for &(voter, _) in &folk {
            likes(&mut w, voter, baby, 40);
            likes(&mut w, voter, folk[2].1, 40);
        }
        vote_on(&mut w, FIRST_ELECTION_DAY);
        let votes = w.leader_votes();
        assert_eq!(votes.iter().map(|v| v.1).sum::<u16>(), 2);
        assert!(votes.iter().all(|v| v.0 != child && v.0 != folk[2].0));
    }

    #[test]
    fn the_jailed_vote_but_get_no_votes_and_a_leader_jailed_later_stays() {
        let (mut w, ids) = alike(3);
        let jail = |w: &mut World, who| {
            w.citizens.get_mut(who).expect("live").jail = Some(Jail {
                cell: Pos::new(0, 0, 0),
                until: u64::MAX,
                crime: 0,
            });
        };
        jail(&mut w, ids[0]);
        vote_on(&mut w, FIRST_ELECTION_DAY);
        assert_eq!(w.holder(Post::Leader), Some(ids[1]));
        assert_eq!(w.leader_votes(), [(ids[1], 2), (ids[2], 1)]);
        jail(&mut w, ids[1]);
        vote_on(&mut w, FIRST_ELECTION_DAY + 1);
        assert_eq!(w.holder(Post::Leader), Some(ids[1]));
    }

    #[test]
    fn the_winner_gives_up_another_post() {
        let (mut w, ids) = alike(3);
        w.posts[Post::Sheriff.code()] = Some(ids[0]);
        vote_on(&mut w, FIRST_ELECTION_DAY);
        assert_eq!(w.holder(Post::Leader), Some(ids[0]));
        assert_eq!(w.holder(Post::Sheriff), None);
        assert!(w.events().iter().any(|e| matches!(
            e,
            Event::LeaderElected {
                gave_up: Some(Post::Sheriff),
                ..
            }
        )));
    }

    #[test]
    fn a_dead_leader_is_replaced_within_days() {
        let (mut w, ids) = alike(3);
        vote_on(&mut w, FIRST_ELECTION_DAY);
        w.citizens.remove(ids[0]);
        w.clear_lost_posts();
        let gone = FIRST_ELECTION_DAY + 10;
        vote_on(&mut w, gone);
        assert_eq!(w.days_to_election(), Some(REPLACE_LEADER_DAYS));
        vote_on(&mut w, gone + REPLACE_LEADER_DAYS - 1);
        assert_eq!(w.holder(Post::Leader), None);
        vote_on(&mut w, gone + REPLACE_LEADER_DAYS);
        assert_eq!(w.holder(Post::Leader), Some(ids[1]));
    }

    #[test]
    fn the_player_neither_appoints_nor_removes_the_leader() {
        let (mut w, ids) = alike(3);
        w.submit(Command::Appoint {
            post: Post::Leader,
            citizen: ids[1],
        });
        w.apply_pending();
        assert_eq!(w.holder(Post::Leader), None);
        vote_on(&mut w, FIRST_ELECTION_DAY);
        for command in [
            Command::Dismiss { post: Post::Leader },
            Command::Appoint {
                post: Post::Sheriff,
                citizen: ids[0],
            },
        ] {
            w.submit(command);
        }
        w.apply_pending();
        assert_eq!(w.holder(Post::Leader), Some(ids[0]));
        assert_eq!(w.holder(Post::Sheriff), None);
    }

    #[test]
    fn a_save_before_an_election_gives_the_same_result_and_an_older_one_keeps_its_leader() {
        let (mut w, ids) = alike(3);
        vote_on(&mut w, FIRST_ELECTION_DAY - 1);
        let mut loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.state_hash(), w.state_hash());
        vote_on(&mut w, FIRST_ELECTION_DAY);
        vote_on(&mut loaded, FIRST_ELECTION_DAY);
        assert_eq!(loaded.state_hash(), w.state_hash());

        let (mut w, _) = alike(3);
        w.posts[Post::Leader.code()] = Some(ids[2]);
        w.tick = 100 * DAY_TICKS;
        let mut old =
            World::load_bytes(&w.save_bytes_as(crate::save::ELECTION_VERSION - 1)).expect("loads");
        vote_on(&mut old, 101);
        assert_eq!(old.holder(Post::Leader), Some(ids[2]));
        assert_eq!(
            old.days_to_election(),
            Some(FIRST_ELECTION_DAY + ELECTION_DAYS - 101)
        );
    }
}
