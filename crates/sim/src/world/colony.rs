//! The colony as a whole. It is lost once no citizen is left alive; the
//! map, buildings and goods stay. Settlers sent to reclaim it walk in at
//! a random edge of the map with the provisions they carry. Its people
//! pair, have children and grow up at the register's odds, spread over
//! the days of the year.

use super::{Arms, Body, Bonds, Citizen, CitizenId, Expecting, Feelings, Revelry, World};
use crate::people::{DENIED_SHARE, PAIRING_CHANCE};
use crate::{
    Allegiance, DAYS_PER_YEAR, Death, Event, Home, Labors, LifeStage, MaterialId, Needs,
    PREGNANCY_TICKS, PersonId, Pos, Rng, SEASON_TICKS, YEAR_TICKS,
};
use crate::{Attribute, Folk, Mind, Skills};

const SETTLE_SALT: u64 = 0x6a09_e667_f3bc_c909;
const YEAR_SALT: u64 = 0xbb67_ae85_84ca_a73b;
const AGE_SALT: u64 = 0x3c6e_f372_fe94_f82b;
const LIFE_SALT: u64 = 0xa54f_f53a_5f1d_36f1;

/// The attribute a labor's work speed leans on, if any.
fn leans_on(labor: Labors) -> Option<Attribute> {
    if labor == Labors::MINING || labor == Labors::HAULING {
        Some(Attribute::Strength)
    } else if labor == Labors::CRAFTING {
        Some(Attribute::Focus)
    } else {
        None
    }
}

impl World {
    /// No citizen is left alive.
    pub fn lost(&self) -> bool {
        self.lost
    }

    /// Where a citizen is in their life; citizens with no register
    /// entry are adults.
    pub fn stage_of(&self, cid: CitizenId) -> LifeStage {
        self.citizens
            .get(cid)
            .and_then(|c| c.person)
            .map_or(LifeStage::Adult, |p| {
                self.people.get(p).stage(self.people.year)
            })
    }

    /// Age in whole years, for citizens in the register.
    pub fn age_of(&self, cid: CitizenId) -> Option<i32> {
        let person = self.citizens.get(cid)?.person?;
        Some(self.people.get(person).age(self.people.year))
    }

    /// Folk and age in whole years, for citizens in the register.
    fn who_of(&self, cid: CitizenId) -> Option<(Folk, i32)> {
        let person = self.people.get(self.citizens.get(cid)?.person?);
        Some((person.folk, person.age(self.people.year)))
    }

    /// The labors a citizen is old enough for.
    pub fn allowed_labors(&self, cid: CitizenId) -> Labors {
        self.who_of(cid)
            .map_or(Labors::ALL, |(folk, age)| Labors::for_age(folk, age))
    }

    /// Ticks a piece of `labor` work of `base` ticks takes this citizen,
    /// from their skill and age.
    pub(super) fn work_ticks(&self, cid: CitizenId, labor: Labors, base: u32) -> u32 {
        let level = self.citizens.get(cid).map_or(0, |c| c.skills.level(labor));
        let level = (level + self.guild_bonus(cid, labor)).min(crate::MAX_LEVEL);
        let ticks = crate::work_ticks(base, level, self.who_of(cid));
        let speed = self
            .citizens
            .get(cid)
            .zip(leans_on(labor))
            .map_or(100, |(c, attribute)| c.mind.speed(attribute));
        (ticks * self.strain_slowdown(cid) * self.cold_slowdown(cid))
            .div_ceil(speed * 100)
            .max(1)
    }

    /// A tick of work teaches the citizen.
    pub(super) fn practice(&mut self, cid: CitizenId, labor: Labors) {
        if let Some(c) = self.citizens.get_mut(cid) {
            c.skills.practice(labor);
        }
    }

    /// Settles living strangers among the citizens until there are `n`.
    #[doc(hidden)]
    pub fn fill_for_tests(&mut self, n: usize) {
        let at: Vec<Pos> = self.citizens.iter().map(|(_, c)| c.pos).collect();
        let strangers: Vec<PersonId> = (0..self.people.len() as PersonId)
            .rev()
            .filter(|&id| {
                let p = self.people.get(id);
                p.gone.is_none() && matches!(p.home, Home::Town(_))
            })
            .step_by(3)
            .take(n.saturating_sub(at.len()))
            .collect();
        for (i, person) in strangers.into_iter().enumerate() {
            self.add_citizen(at[i % at.len()], Some(person));
        }
    }

    /// Brings in this very person.
    #[doc(hidden)]
    pub fn settle_for_tests(&mut self, person: PersonId, at: Pos) -> CitizenId {
        self.add_citizen(at, Some(person))
    }

    pub(super) fn add_citizen(&mut self, at: Pos, person: Option<PersonId>) -> CitizenId {
        let labors = person.map_or(Labors::default(), |p| {
            let person = self.people.get(p);
            Labors::starting(person.folk, person.age(self.people.year))
        });
        let skills = person.map_or(Skills::default(), |p| {
            let years = self.people.get(p).skill_years(self.people.year);
            Skills::from_years(self.people.seed, p, years)
        });
        let mind = person.map_or(Mind::plain(), |p| Mind::of(&self.people, p));
        if let Some(p) = person {
            self.people.resettle(p, Home::Colony, Allegiance::Colony);
        }
        let faith = self.faith_of(person);
        let citizen = self.citizens.insert(Citizen {
            pos: at,
            job: None,
            path: Vec::new(),
            move_cooldown: 0,
            labors,
            haul: None,
            needs: Needs::staggered(self.spawned),
            errand: None,
            build: None,
            craft: None,
            fell: None,
            clean: None,
            engrave: None,
            smooth: None,
            clothes: super::clothes::CLOTHES_DAYS,
            clad: crate::material::CLOTH,
            pack: Vec::new(),
            carry: None,
            bears: None,
            mourns: None,
            sets: Default::default(),
            hunt: None,
            farm: None,
            compost: None,
            pray: None,
            arms: Arms::default(),
            faith,
            revel: None,
            revelry: Revelry {
                last: self.tick,
                ..Revelry::default()
            },
            reading: None,
            crew: None,
            read_last: self.tick,
            had_read: Vec::new(),
            lore_taken: 0,
            languages: Vec::new(),
            joined: self.tick,
            forage: None,
            pull: None,
            arrived: self.spawned,
            person,
            expecting: None,
            skills,
            mind,
            envoy: None,
            body: Body::default(),
            doctor: false,
            care: None,
            priorities: [crate::Priority::DEFAULT; 11],
            roles: Vec::new(),
            override_labors: Labors::NONE,
            burrow: None,
            no_housing: false,
            burn: 0,
            climb: None,
            tool: None,
            skipped: None,
            perch: None,
            feelings: Feelings::default(),
            bonds: Bonds::default(),
            jail: None,
            strain: Default::default(),
            spells: Default::default(),
            ring_mark: Default::default(),
            charms: Vec::new(),
            curse: None,
            corruption: 0,
            played: false,
        });
        self.spawned += 1;
        self.reach_version += 1;
        self.lost = false;
        self.bear_curse(citizen);
        self.holder_brings_ring(person, at);
        self.holder_brings_lesser_rings(person, at);
        self.teach_gifted(citizen);
        citizen
    }

    /// A living person from the register who is not yet a citizen.
    pub(super) fn spawn_person(&mut self, at: Pos, person: PersonId) -> Option<CitizenId> {
        let free = (person as usize) < self.people.len()
            && self.people.get(person).alive()
            && !self
                .world_map
                .parties
                .iter()
                .any(|party| party.members.contains(&person))
            && !self.citizens.iter().any(|(_, c)| c.person == Some(person));
        if self.map.walkable(at) && free {
            let citizen = self.add_citizen(at, Some(person));
            self.events.push(Event::CitizenSpawned { citizen, at });
            Some(citizen)
        } else {
            self.events.push(Event::SpawnRejected { at });
            None
        }
    }

    /// A person come to the site from elsewhere, dressed for its climate.
    pub(super) fn spawn_arrival(&mut self, at: Pos, person: PersonId) {
        if let Some(citizen) = self.spawn_person(at, person) {
            self.dress_for_site(citizen);
        }
    }

    /// The world's daily step. Elders may die of age on any day, at the
    /// yearly odds spread over the year. Each season the colony's standing
    /// with every faction eases toward neutral and towns may send migrants.
    /// Parties walk a day. At the turn of the year
    /// the rest of the register lives a year off the map.
    pub(super) fn pass_day(&mut self) {
        self.chronicle_founding();
        self.roll_needs_log();
        self.wear_clothes();
        self.settle_estates();
        self.hand_out_jewels();
        self.count_ring_day();
        self.grow_plants();
        self.turn_ice();
        let mut rng = Rng::mixed(self.tick ^ AGE_SALT);
        let mut dying = Vec::new();
        for (id, c) in self.citizens.iter() {
            let Some(person) = c.person else { continue };
            let denied = if self.person_seeks(person) {
                DENIED_SHARE
            } else {
                1.0
            };
            let odds = self.people.age_death_odds_of(person) * denied
                / if c.ring_mark.keeps_alive() { 1.5 } else { 1.0 };
            if odds > 0.0 && rng.chance(odds / DAYS_PER_YEAR as f32) {
                dying.push(id);
            }
        }
        for id in dying {
            self.kill(id, Death::OldAge);
        }
        self.heal_wounds();
        self.fade_gore();
        self.age_petitions();
        self.stay_day();
        self.travel();
        self.ask_the_waiting();
        self.visit_day();
        self.expire_treaties();
        self.keep_hostile();
        self.run_requests();
        self.run_wars();
        self.spread_word();
        if self.tick.is_multiple_of(SEASON_TICKS) {
            self.world_map.drift();
            self.record_wealth();
            self.rise_rank();
            self.send_migrants();
            self.send_defectors();
            self.send_caravans();
            self.send_first_ruler();
            self.send_noble();
            self.send_visitors();
            self.make_demand();
            self.make_post_demands();
            self.realms_declare();
            self.send_raid();
            self.send_threats();
        }
        if self.tick.is_multiple_of(YEAR_TICKS) {
            let kept: Vec<PersonId> = self
                .citizens
                .iter()
                .filter_map(|(_, c)| c.person)
                .chain(self.raiding_people())
                .chain(self.stay.iter().flat_map(|s| s.party.members.clone()))
                .chain(
                    self.world_map
                        .parties
                        .iter()
                        .flat_map(|p| p.members.clone()),
                )
                .chain(self.petitions.iter().flat_map(|p| p.party.members.clone()))
                .collect();
            let rulers = crate::rule::rulers(&self.world_map.factions);
            self.people
                .pass_year(&mut Rng::mixed(self.tick ^ YEAR_SALT), &kept, &rulers);
            self.come_of_age();
            self.start_deeds();
        }
        self.live_together(&mut Rng::mixed(self.tick ^ LIFE_SALT));
        self.succeed_rulers();
        self.citizens_take_up_lesser_rings();
        self.seat_ruler();
        self.judge_demand();
        self.judge_post_demands();
        self.judge_guilds();
    }

    /// Children who turned adult this year take up the usual labors.
    fn come_of_age(&mut self) {
        let year = self.people.year;
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(cid).expect("live");
            if let Some(p) = c.person
                && self.people.get(p).age(year) == self.people.get(p).folk.adult_age()
            {
                c.labors = Labors::default();
            }
        }
    }

    /// One day of colony life: children due are born, single adults may
    /// pair and couples may conceive, each at the yearly odds over the
    /// days of the year. Both parents must live in the colony.
    fn live_together(&mut self, rng: &mut Rng) {
        let folk: Vec<(CitizenId, PersonId)> = self
            .citizens
            .iter()
            .filter_map(|(id, c)| Some((id, c.person?)))
            .collect();
        let due: Vec<(CitizenId, PersonId, Expecting)> = folk
            .iter()
            .filter_map(|&(id, p)| {
                let e = self.citizens.get(id).expect("live").expecting?;
                (e.due <= self.tick).then_some((id, p, e))
            })
            .collect();
        for (mother, person, e) in due {
            self.deliver_baby(mother, person, e, rng);
        }
        let citizen_of = |p: PersonId| folk.iter().find(|f| f.1 == p).map(|f| f.0);
        let single: Vec<PersonId> = folk
            .iter()
            .map(|f| f.1)
            .filter(|&p| self.people.single(p))
            .collect();
        for &a in &single {
            if rng.chance(PAIRING_CHANCE / DAYS_PER_YEAR as f32)
                && let friends = self.friends_in(a, &single)
                && let Some(b) = self
                    .people
                    .find_partner(a, &friends, rng)
                    .or_else(|| self.people.find_partner(a, &single, rng))
            {
                self.people.pair(a, b);
                self.events.push(Event::Paired {
                    a: citizen_of(a).expect("in the colony"),
                    b: citizen_of(b).expect("in the colony"),
                });
            }
        }
        for &(mother, person) in &folk {
            let (father, dad, yearly) = match self.people.father_for(person) {
                Some(father) => {
                    let Some(dad) = citizen_of(father) else {
                        continue;
                    };
                    (Some(father), Some(dad), self.people.birth_odds(person))
                }
                None => match self.people.alone_odds(person) {
                    Some(odds) => (None, None, odds),
                    None => continue,
                },
            };
            let c = self.citizens.get(mother).expect("live");
            if c.expecting.is_none()
                && rng.chance(yearly / DAYS_PER_YEAR as f32)
                && !self.people.past_cap(person)
            {
                self.citizens.get_mut(mother).expect("live").expecting = Some(Expecting {
                    father,
                    due: self.tick + PREGNANCY_TICKS,
                });
                self.events.push(Event::Conceived {
                    mother,
                    father: dad,
                });
            }
        }
    }

    pub(super) fn deliver_baby(
        &mut self,
        mother: CitizenId,
        person: PersonId,
        e: Expecting,
        rng: &mut Rng,
    ) {
        self.citizens.get_mut(mother).expect("live").expecting = None;
        let baby = self.people.birth(person, e.father, rng);
        let at = self.citizens.get(mother).expect("live").pos;
        let citizen = self.add_citizen(at, Some(baby));
        self.events.push(Event::CitizenBorn {
            citizen,
            mother,
            at,
        });
    }

    /// The mother carrying a baby, when both are in the colony.
    pub fn baby_carrier(&self, citizen: CitizenId) -> Option<CitizenId> {
        if self.stage_of(citizen) != LifeStage::Baby {
            return None;
        }
        let person = self.citizens.get(citizen)?.person?;
        let mother = self.people.get(person).mother?;
        self.citizens
            .iter()
            .find(|(_, c)| c.person == Some(mother))
            .map(|(id, _)| id)
    }

    pub(super) fn carry_babies(&mut self) {
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            if let Some(carrier) = self.baby_carrier(cid) {
                let at = self.citizens.get(carrier).expect("live").pos;
                self.citizens.get_mut(cid).expect("live").pos = at;
            }
        }
    }

    /// The tiles round the edge of the map, clockwise from the north-west
    /// corner.
    pub(super) fn edge(&self) -> Vec<(i32, i32)> {
        let (sx, sy, _) = self.map.size();
        (0..sx)
            .map(|x| (x, 0))
            .chain((1..sy).map(|y| (sx - 1, y)))
            .chain((0..sx - 1).rev().map(|x| (x, sy - 1)))
            .chain((1..sy - 1).rev().map(|y| (0, y)))
            .collect()
    }

    /// Marks the colony lost when the last citizen is gone.
    pub(super) fn note_death(&mut self) {
        if self.citizens.is_empty() && !self.lost {
            self.lost = true;
            self.events.push(Event::ColonyLost);
        }
    }

    /// Settlers arrive together at the first walkable edge tile from a
    /// random point along the edge, one with a way to the colony if any.
    /// They are people from the register not already in the colony, as many
    /// as it has.
    pub(super) fn send_settlers(&mut self, count: u16, provisions: &[(MaterialId, u16)]) {
        let edge = self.edge();
        let mut rng = Rng::mixed(self.tick ^ SETTLE_SALT);
        let start = rng.range_i32(0, edge.len() as i32) as usize;
        let ground = || {
            (0..edge.len())
                .map(|i| edge[(start + i) % edge.len()])
                .filter_map(|(x, y)| self.ground(x, y))
        };
        let home = self.colony_home();
        let Some(at) = ground()
            .find(|&p| home.is_some() && self.reach.region(&self.map, p) == home)
            .or_else(|| ground().next())
        else {
            self.events.push(Event::SettlersTurnedBack);
            return;
        };
        let mut taken: Vec<PersonId> = self.citizens.iter().filter_map(|(_, c)| c.person).collect();
        taken.extend(&self.exiled);
        taken.extend(self.kidnapped.iter().map(|c| c.person));
        let party = self.people.party(usize::from(count), &mut rng, &taken);
        for i in 0..usize::from(count) {
            let citizen = self.add_citizen(at, party.get(i).copied());
            self.dress_for_site(citizen);
            self.events.push(Event::CitizenSpawned { citizen, at });
        }
        for &(material, amount) in provisions {
            self.drop_goods(at, material, amount);
        }
        self.goods_version += 1;
        self.events.push(Event::SettlersArrived { at, count });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_speed_leans_on_strength_or_focus() {
        assert_eq!(leans_on(Labors::MINING), Some(Attribute::Strength));
        assert_eq!(leans_on(Labors::HAULING), Some(Attribute::Strength));
        assert_eq!(leans_on(Labors::CRAFTING), Some(Attribute::Focus));
        assert_eq!(leans_on(Labors::FARMING), None);
        assert_eq!(leans_on(Labors::BUILDING), None);
        assert_eq!(leans_on(Labors::NONE), None);
    }

    #[test]
    fn a_couple_seldom_conceives_on_any_one_day() {
        // A year of chances is spread over its days, so hundred single
        // days give a handful of pregnancies, not dozens.
        let conceived = (0..100u64)
            .filter(|&seed| {
                let towns = [(Folk::Men, crate::Allegiance::Independent)];
                let mut w = crate::world::testkit::hall();
                w.people = crate::Register::genesis(5, &towns).0;
                for p in 0..2 {
                    w.add_citizen(Pos::new(p as i32, 0, 10), Some(p));
                }
                w.people.pair(0, 1);
                w.live_together(&mut Rng::mixed(seed));
                w.events
                    .iter()
                    .any(|e| matches!(e, Event::Conceived { .. }))
            })
            .count();
        assert!(conceived < 10, "{conceived}");
    }

    #[test]
    fn colony_orcs_and_wildblood_conceive_only_while_men_outnumber_them() {
        let conceives = |folk: Folk, men: usize| {
            let mut towns = vec![(folk, crate::Allegiance::Independent)];
            towns.extend(vec![(Folk::Men, crate::Allegiance::Independent); men]);
            let mut w = crate::world::testkit::hall();
            w.people = crate::Register::genesis(5, &towns).0;
            // Genesis alternates the sexes, so 0 is a woman and 1 a man.
            for p in 0..2 {
                w.add_citizen(Pos::new(p as i32, 0, 10), Some(p));
            }
            w.people.pair(0, 1);
            let mut rng = Rng::new(3);
            (0..20 * DAYS_PER_YEAR).any(|_| {
                w.live_together(&mut rng);
                w.events
                    .iter()
                    .any(|e| matches!(e, Event::Conceived { .. }))
            })
        };
        for folk in [Folk::Orc, Folk::BoarWildblood] {
            assert!(!conceives(folk, 0), "{folk:?} with no men");
            assert!(conceives(folk, 2), "{folk:?} beside men");
        }
        assert!(conceives(Folk::Dwarf, 0), "dwarves are not capped");
    }

    #[test]
    fn pairing_is_a_chance_spread_over_the_days_of_a_year() {
        const TRIALS: u64 = 60;
        let widowed_world = || {
            let mut w = crate::world::fight::tests::scene(13, 0);
            let here: Vec<_> = w.citizens.iter().filter_map(|(_, c)| c.person).collect();
            for &p in &here {
                if let Some(q) = w.people.get(p).partner
                    && !here.contains(&q)
                {
                    w.people.end(q, crate::Gone::Died);
                }
            }
            let widowed: Vec<_> = here
                .iter()
                .filter_map(|&p| w.people.get(p).partner)
                .enumerate()
                .filter(|&(i, _)| i == 0 || i == 2)
                .map(|(_, q)| q)
                .collect();
            for q in widowed {
                w.people.end(q, crate::Gone::Died);
            }
            w
        };
        let paired = |w: &World| w.events.iter().any(|e| matches!(e, Event::Paired { .. }));
        let (mut soon, mut within, mut late) = (0, 0, 0);
        for seed in 0..TRIALS {
            let mut w = widowed_world();
            let singles = w
                .citizens
                .iter()
                .filter(|(_, c)| c.person.is_some_and(|p| w.people.single(p)))
                .count();
            assert!(singles >= 2, "two were widowed, {singles} single");
            let mut rng = Rng::new(seed);
            for day in 0..300 {
                w.live_together(&mut rng);
                if paired(&w) {
                    if day < 3 {
                        soon += 1;
                    }
                    if day >= 30 {
                        late += 1;
                    }
                    within += 1;
                    break;
                }
            }
        }
        assert!(
            soon <= TRIALS / 6,
            "{soon} of {TRIALS} paired in the first 3 days"
        );
        assert!(late > 0, "every pairing came in the first month");
        assert!(
            within >= TRIALS / 2,
            "{within} of {TRIALS} paired within 300 days"
        );
    }
}
