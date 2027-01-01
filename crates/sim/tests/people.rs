use sim::{
    CitizenId, Command, DAY_TICKS, Death, Event, Folk, Gone, ItemKind, Labors, LifeStage, Map,
    NEEDS, Need, PREGNANCY_TICKS, Person, PersonId, Pos, Post, Register, Rng, Sex, Species, World,
    YEAR_TICKS, material,
};

const Z: i32 = 10;
/// Men's ages, for the worlds these tests use (see 12).
const ADULT_AGE: i32 = 16;
const OLD_AGE: i32 = 70;
const PAIRING_AGE: i32 = 18;

/// A 16 by 16 soil surface at z 10 with the people of a world.
fn surface() -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.set_migration(false);
    w.set_people(Register::lineage(8, 6));
    w
}

fn run(w: &mut World, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend(w.events().iter().cloned());
    }
    events
}

fn paired_adult(people: &Register) -> PersonId {
    people
        .living()
        .into_iter()
        .find(|&id| {
            let p = people.get(id);
            let year = people.year;
            p.in_prime(year) && p.partner.is_some_and(|q| people.get(q).in_prime(year))
        })
        .expect("a couple")
}

#[test]
fn a_person_joins_once_and_their_death_goes_in_the_register() {
    let mut w = surface();
    let person = paired_adult(w.people());
    let partner = w.people().get(person).partner.unwrap();
    let dead = (0..w.people().len() as PersonId)
        .find(|&id| !w.people().get(id).alive())
        .unwrap();
    let at = Pos::new(8, 8, Z);
    for p in [person, person, dead, w.people().len() as PersonId] {
        w.submit(Command::SpawnPerson { at, person: p });
    }
    w.submit(Command::SpawnPerson {
        at: Pos::new(8, 8, Z + 3),
        person: partner,
    });
    w.apply_pending();
    let rejected = w
        .events()
        .iter()
        .filter(|e| matches!(e, Event::SpawnRejected { .. }))
        .count();
    assert_eq!(rejected, 4);
    assert_eq!(w.citizens().len(), 1);
    let (_, c) = w.citizens().iter().next().unwrap();
    assert_eq!(c.person, Some(person));
    let year = w.year();
    run(&mut w, u64::from(NEEDS[Need::Thirst as usize].limit) + 50);
    assert!(w.citizens().is_empty());
    assert_eq!(w.people().get(person).gone, Some((year, Gone::Died)));
    assert_eq!(w.people().get(partner).partner, None);
}

#[test]
fn the_year_turns_every_four_seasons() {
    let mut w = surface();
    let year = w.year();
    run(&mut w, YEAR_TICKS - 1);
    assert_eq!(w.year(), year);
    run(&mut w, 1);
    assert_eq!(w.year(), year + 1);
    assert_eq!(w.tick(), YEAR_TICKS);
}

#[test]
fn settlers_are_living_adults_not_already_in_the_colony() {
    let mut w = surface();
    let founder = paired_adult(w.people());
    w.submit(Command::SpawnPerson {
        at: Pos::new(8, 8, Z),
        person: founder,
    });
    w.submit(Command::SendSettlers {
        count: 6,
        provisions: Vec::new(),
    });
    w.apply_pending();
    let mut people: Vec<PersonId> = w.citizens().iter().filter_map(|(_, c)| c.person).collect();
    assert_eq!(people.len(), 7);
    people.sort();
    people.dedup();
    assert_eq!(people.len(), 7);
    let reg = w.people();
    for &id in &people {
        let p = reg.get(id);
        assert!(p.alive() && p.age(reg.year) >= ADULT_AGE);
        let partner = p.partner.filter(|q| people.contains(q));
        // Only someone brought as a partner may be past old age.
        assert!(p.age(reg.year) < OLD_AGE || partner.is_some() || id == founder);
    }
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.people(), w.people());
}

#[test]
fn a_party_keeps_couples_together_and_leaves_out_who_is_taken() {
    let reg = Register::lineage(3, 6);
    let taken = [paired_adult(&reg)];
    let mut together = 0;
    for seed in 0..20 {
        let party = reg.party(7, &mut Rng::new(seed), &taken);
        assert_eq!(party.len(), 7);
        assert!(!party.contains(&taken[0]));
        for &id in &party {
            assert_eq!(party.iter().filter(|&&p| p == id).count(), 1);
            if let Some(partner) = reg.get(id).partner
                && party.contains(&partner)
            {
                together += 1;
            }
        }
        assert_eq!(party, reg.party(7, &mut Rng::new(seed), &taken));
    }
    assert!(together > 0);
    assert!(
        Register::default()
            .party(5, &mut Rng::new(1), &[])
            .is_empty()
    );
}

#[test]
fn embark_items_and_tame_animals_arrive_where_asked() {
    let mut w = surface();
    let at = Pos::new(4, 4, Z);
    w.submit(Command::AddItem {
        at,
        kind: ItemKind::Pick,
        material: material::METAL,
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 4, Z + 3),
        kind: ItemKind::Axe,
        material: material::METAL,
    });
    w.submit(Command::SpawnTame {
        at,
        species: Species::Tuskhog,
    });
    w.apply_pending();
    let items: Vec<_> = w
        .items()
        .iter()
        .map(|(_, i)| (i.kind, i.material, i.at))
        .collect();
    assert_eq!(items, [(ItemKind::Pick, material::METAL, at)]);
    let animals: Vec<_> = w
        .animals()
        .iter()
        .map(|(_, a)| (a.species, a.home))
        .collect();
    assert_eq!(animals, [(Species::Tuskhog, Some(at))]);
}

#[test]
fn a_party_draws_only_living_adults_and_never_splits_a_couple() {
    let reg = Register::lineage(3, 6);
    let all = reg.party(10_000, &mut Rng::new(1), &[]);
    for &id in &all {
        let p = reg.get(id);
        assert!(p.alive() && p.age(reg.year) >= ADULT_AGE, "{p:?}");
    }
    let eligible = reg.living().into_iter().filter(|&id| {
        let age = reg.get(id).age(reg.year);
        (ADULT_AGE..OLD_AGE).contains(&age)
    });
    assert!(eligible.into_iter().all(|id| all.contains(&id)));

    let a = paired_adult(&reg);
    let b = reg.get(a).partner.unwrap();
    let everyone_else: Vec<PersonId> = (0..reg.len() as PersonId)
        .filter(|&id| id != a && id != b)
        .collect();
    assert!(reg.party(1, &mut Rng::new(1), &everyone_else).is_empty());
    let mut both = reg.party(2, &mut Rng::new(1), &everyone_else);
    both.sort();
    assert_eq!(both, [a.min(b), a.max(b)]);
    let mut taken = everyone_else.clone();
    taken.push(a);
    assert_eq!(reg.party(5, &mut Rng::new(1), &taken), [b]);
}

#[test]
fn settlers_never_bring_someone_already_in_the_colony() {
    let mut w = surface();
    let founder = paired_adult(w.people());
    w.submit(Command::SpawnPerson {
        at: Pos::new(8, 8, Z),
        person: founder,
    });
    w.submit(Command::SendSettlers {
        count: 2000,
        provisions: Vec::new(),
    });
    w.apply_pending();
    let mut people: Vec<PersonId> = w.citizens().iter().filter_map(|(_, c)| c.person).collect();
    let n = people.len();
    people.sort();
    people.dedup();
    assert_eq!(people.len(), n);
}

#[test]
fn life_stages_follow_the_ages_of_men() {
    let reg = Register::lineage(3, 6);
    let p = reg.get(0);
    let at = |age: i32| p.stage(p.born + age);
    assert_eq!(at(0), LifeStage::Baby);
    assert_eq!(at(1), LifeStage::Child);
    assert_eq!(at(ADULT_AGE - 1), LifeStage::Child);
    assert_eq!(at(ADULT_AGE), LifeStage::Adult);
    assert_eq!(at(OLD_AGE - 1), LifeStage::Adult);
    assert_eq!(at(OLD_AGE), LifeStage::Elder);
    assert_eq!(Folk::Men.age_death_odds(OLD_AGE - 1), 0.0);
    assert!(Folk::Men.age_death_odds(OLD_AGE) > 0.0);
    assert!(Folk::Men.age_death_odds(OLD_AGE + 10) > Folk::Men.age_death_odds(OLD_AGE));
}

#[test]
fn the_world_off_the_map_lives_on_but_leaves_citizens_to_the_colony() {
    let mut reg = Register::lineage(3, 6);
    // Every third person, so some kept women have partners who are not.
    let kept: Vec<PersonId> = reg.living().into_iter().step_by(3).collect();
    let before: Vec<_> = kept.iter().map(|&id| reg.get(id).clone()).collect();
    let (len, living) = (reg.len(), reg.living().len());
    let mut rng = Rng::new(9);
    for _ in 0..60 {
        reg.pass_year(&mut rng, &kept, &[]);
    }
    for (&id, was) in kept.iter().zip(&before) {
        let p = reg.get(id);
        assert!(p.alive(), "{p:?}");
        let partner_left = was.partner.is_some_and(|q| !reg.get(q).alive());
        if !partner_left {
            assert_eq!(p.partner, was.partner);
        }
    }
    let born: Vec<PersonId> = (len as PersonId..reg.len() as PersonId).collect();
    assert!(!born.is_empty());
    for id in born {
        let p = reg.get(id);
        assert!(
            ![p.mother, p.father]
                .into_iter()
                .flatten()
                .any(|parent| kept.contains(&parent))
        );
    }
    let died = (0..len as PersonId)
        .filter(|&id| !kept.contains(&id) && !reg.get(id).alive())
        .count();
    assert!(died > len - living);
}

#[test]
fn elders_in_the_colony_die_of_old_age_and_younger_citizens_do_not() {
    let mut w = surface();
    let mut people = w.people().clone();
    let living = people.living();
    let old = *living
        .iter()
        .min_by_key(|&&id| people.get(id).born)
        .unwrap();
    let young = *living
        .iter()
        .max_by_key(|&&id| people.get(id).born)
        .unwrap();
    // The youngest just short of old age, which leaves the oldest past 120.
    people.year = people.get(young).born + OLD_AGE - 2;
    assert!(people.get(old).age(people.year) > 120);
    let year = people.year;
    w.set_people(people);
    for (x, person) in [(6, old), (10, young)] {
        w.submit(Command::SpawnPerson {
            at: Pos::new(x, 8, Z),
            person,
        });
    }
    for (m, x) in [(material::FOOD, 7), (material::DRINK, 9)] {
        w.submit(Command::AddGoods {
            at: Pos::new(x, 9, Z),
            material: m,
            amount: 400,
        });
    }
    w.apply_pending();
    let events = run(&mut w, YEAR_TICKS - DAY_TICKS);
    let deaths: Vec<Death> = events
        .iter()
        .filter_map(|e| match e {
            Event::CitizenDied { cause, .. } => Some(*cause),
            _ => None,
        })
        .collect();
    assert_eq!(deaths, [Death::OldAge]);
    assert_eq!(w.people().get(old).gone, Some((year, Gone::Died)));
    let (_, left) = w.citizens().iter().next().unwrap();
    assert_eq!(left.person, Some(young));
    assert_eq!(w.year(), year);
}

#[test]
fn old_age_odds_are_spread_over_the_days_of_the_year() {
    let mut w = surface();
    let mut people = w.people().clone();
    let living = people.living();
    let near_old = |reg: &Register| -> Vec<PersonId> {
        living
            .iter()
            .copied()
            .filter(|&id| (OLD_AGE..OLD_AGE + 3).contains(&reg.get(id).age(reg.year)))
            .collect()
    };
    let start = people.year;
    people.year = (start..start + 80)
        .max_by_key(|&y| {
            people.year = y;
            near_old(&people).len()
        })
        .unwrap();
    let elders = near_old(&people);
    assert!(elders.len() >= 10, "{}", elders.len());
    w.set_people(people);
    for (i, &person) in elders.iter().enumerate() {
        w.submit(Command::SpawnPerson {
            at: Pos::new(i as i32 % 16, 4 + i as i32 / 16, Z),
            person,
        });
    }
    for (m, x) in [(material::FOOD, 3), (material::DRINK, 12)] {
        w.submit(Command::AddGoods {
            at: Pos::new(x, 12, Z),
            material: m,
            amount: 3000,
        });
    }
    w.apply_pending();
    let old_age = run(&mut w, YEAR_TICKS - DAY_TICKS)
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::CitizenDied {
                    cause: Death::OldAge,
                    ..
                }
            )
        })
        .count();
    // At 5 to 15% a year each, a few die; at the yearly odds every day, nearly all.
    assert!(old_age < elders.len() / 2, "{old_age} of {}", elders.len());
}

/// Young singles and couples with food and drink for years, who would
/// pair and have children off the map if the register's year reached
/// them. Returns the party, the register length before and the events of
/// three years.
/// The colony, the party, who they were, the register length before
/// and each tick's events.
type Young = (
    World,
    Vec<PersonId>,
    Vec<Person>,
    PersonId,
    Vec<(u64, Event)>,
);

fn young_colony() -> Young {
    let mut w = surface();
    let reg = w.people();
    let year = reg.year;
    let young = |id: &PersonId| (20..40).contains(&reg.get(*id).age(year));
    let mut party: Vec<PersonId> = reg
        .living()
        .into_iter()
        .filter(|id| young(id) && reg.get(*id).partner.is_none())
        .take(8)
        .collect();
    let mut wives: Vec<PersonId> = reg.living().into_iter().filter(young).collect();
    let children = |id: PersonId| {
        (0..reg.len() as PersonId)
            .filter(|&c| reg.get(c).mother == Some(id))
            .count()
    };
    wives.sort_by_key(|&id| (children(id), reg.get(id).age(year), id));
    for id in wives {
        if let Some(q) = reg.get(id).partner
            && reg.get(id).sex == Sex::Female
            && reg.get(q).sex == Sex::Male
            && party.len() + 2 <= 14
        {
            party.extend([id, q]);
        }
    }
    let before: Vec<_> = party.iter().map(|&id| w.people().get(id).clone()).collect();
    for (i, &person) in party.iter().enumerate() {
        w.submit(Command::SpawnPerson {
            at: Pos::new(2 + i as i32, 8, Z),
            person,
        });
    }
    for (m, x) in [(material::FOOD, 3), (material::DRINK, 12)] {
        w.submit(Command::AddGoods {
            at: Pos::new(x, 12, Z),
            material: m,
            amount: 3000,
        });
    }
    w.apply_pending();
    let len = w.people().len() as PersonId;
    let mut events = Vec::new();
    for _ in 0..3 * YEAR_TICKS {
        w.step();
        events.extend(w.events().iter().map(|e| (w.tick(), e.clone())));
    }
    (w, party, before, len, events)
}

#[test]
fn the_turn_of_the_year_leaves_citizens_to_the_colony() {
    let (w, party, before, len, timed) = young_colony();
    let events: Vec<Event> = timed.into_iter().map(|(_, e)| e).collect();
    let born = events
        .iter()
        .filter(|e| matches!(e, Event::CitizenBorn { .. }))
        .count();
    // A young woman's partner may be old enough to die of age.
    let died = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::CitizenDied {
                    cause: Death::OldAge,
                    ..
                }
            )
        })
        .count();
    assert_eq!(w.citizens().len(), party.len() + born - died);
    let person_of = |c| w.citizens().get(c).unwrap().person.unwrap();
    let paired: Vec<PersonId> = events
        .iter()
        .filter_map(|e| match *e {
            Event::Paired { a, b } => Some([person_of(a), person_of(b)]),
            _ => None,
        })
        .flatten()
        .collect();
    let reg = w.people();
    for (&id, was) in party.iter().zip(&before) {
        let widowed = !reg.get(id).alive() || was.partner.is_some_and(|q| !reg.get(q).alive());
        if !widowed && !paired.contains(&id) {
            assert_eq!(reg.get(id).partner, was.partner, "{}", was.name());
        }
    }
    let in_colony: Vec<PersonId> = w.citizens().iter().filter_map(|(_, c)| c.person).collect();
    for id in len..reg.len() as PersonId {
        let p = reg.get(id);
        let colony_born = [p.mother, p.father]
            .into_iter()
            .flatten()
            .any(|parent| party.contains(&parent));
        assert_eq!(colony_born, in_colony.contains(&id), "{}", p.name());
    }
}

#[test]
fn colony_couples_pair_and_have_babies_beside_the_mother() {
    let (w, party, _, _, timed) = young_colony();
    let reg = w.people();
    let person = |c| w.citizens().get(c).unwrap().person.unwrap();
    // Each mother conceives once per child, from a father in the colony,
    // and gives birth a pregnancy later.
    let mut carrying: Vec<(CitizenId, CitizenId, u64)> = Vec::new();
    let mut conceived = 0;
    for (tick, e) in &timed {
        match *e {
            Event::Conceived { mother, father } => {
                let father = father.expect("a father in a colony of men");
                conceived += 1;
                assert!(!carrying.iter().any(|c| c.0 == mother));
                assert_eq!(reg.get(person(mother)).partner, Some(person(father)));
                carrying.push((mother, father, *tick));
            }
            Event::CitizenBorn {
                citizen, mother, ..
            } => {
                let i = carrying.iter().position(|c| c.0 == mother).unwrap();
                let (_, father, at) = carrying.swap_remove(i);
                assert_eq!(tick - at, PREGNANCY_TICKS);
                assert_eq!(reg.get(person(citizen)).father, Some(person(father)));
            }
            Event::Paired { a, b } => {
                let (a, b) = (person(a), person(b));
                assert!(reg.get(a).partner == Some(b) || !reg.get(b).alive());
            }
            _ => {}
        }
    }
    assert!(conceived >= 3, "{conceived}");
    let events: Vec<Event> = timed.into_iter().map(|(_, e)| e).collect();
    let mut born = 0;
    let mut paired = 0;
    for e in &events {
        match *e {
            Event::CitizenBorn {
                citizen,
                mother,
                at,
            } => {
                born += 1;
                let baby = w.citizens().get(citizen).unwrap();
                let p = reg.get(baby.person.unwrap());
                let m = w.citizens().get(mother).unwrap().person.unwrap();
                assert_eq!(p.mother, Some(m));
                assert_eq!(p.home, sim::Home::Colony);
                assert!(p.father.is_none_or(|f| party.contains(&f)));
                assert!(w.map().walkable(at));
            }
            Event::Paired { a, b } => {
                paired += 1;
                let (a, b) = (
                    w.citizens().get(a).unwrap().person.unwrap(),
                    w.citizens().get(b).unwrap().person.unwrap(),
                );
                assert!(!reg.close_kin(a, b));
                assert!(reg.get(a).age(reg.year) >= PAIRING_AGE);
            }
            _ => {}
        }
    }
    assert!(born >= 2, "{born} born");
    assert!(paired >= 1, "{paired} paired");
    for (id, c) in w.citizens().iter() {
        if let Some(e) = c.expecting {
            let p = reg.get(c.person.unwrap());
            assert_eq!(p.sex, Sex::Female);
            assert!(e.father.is_none() || p.partner == e.father);
            assert!(e.due > w.tick() && e.due <= w.tick() + PREGNANCY_TICKS);
            assert_ne!(w.stage_of(id), LifeStage::Child);
        }
    }
}

/// Someone living whose age is in `ages`.
fn aged(people: &Register, ages: std::ops::Range<i32>) -> PersonId {
    people
        .living()
        .into_iter()
        .find(|&id| ages.contains(&people.get(id).age(people.year)))
        .expect("someone of that age")
}

#[test]
fn children_take_only_the_labors_their_age_allows_and_start_with_none() {
    let mut w = surface();
    let ages = [
        (0..1, Labors::NONE),
        (1..6, Labors::NONE),
        (6..10, Labors::HAULING),
    ];
    let older = [
        (10..16, Labors::HAULING.with(Labors::FARMING)),
        (20..60, Labors::ALL),
    ];
    let mut cases = Vec::new();
    for (i, (range, allowed)) in ages.into_iter().chain(older).enumerate() {
        let person = aged(w.people(), range);
        w.submit(Command::SpawnPerson {
            at: Pos::new(2 + i as i32, 4, Z),
            person,
        });
        cases.push((person, allowed));
    }
    w.apply_pending();
    let of = |w: &World, person| {
        w.citizens()
            .iter()
            .find(|(_, c)| c.person == Some(person))
            .map(|(id, c)| (id, c.labors))
            .unwrap()
    };
    for &(person, allowed) in &cases {
        let (id, labors) = of(&w, person);
        let adult = allowed == Labors::ALL;
        assert_eq!(
            labors,
            if adult {
                Labors::default()
            } else {
                Labors::NONE
            }
        );
        assert_eq!(w.allowed_labors(id), allowed);
        w.submit(Command::SetLabors {
            citizen: id,
            labors: Labors::ALL,
        });
    }
    w.apply_pending();
    for &(person, allowed) in &cases {
        assert_eq!(of(&w, person).1, allowed);
    }
    assert!(w.check_invariants().is_ok());
}

#[test]
fn a_child_comes_of_age_with_the_usual_labors() {
    let mut w = surface();
    let person = aged(w.people(), ADULT_AGE - 1..ADULT_AGE);
    w.submit(Command::SpawnPerson {
        at: Pos::new(4, 4, Z),
        person,
    });
    w.apply_pending();
    let id = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: id,
        labors: Labors::HAULING,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(4, 5, Z),
        material: material::FOOD,
        amount: 100,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(5, 4, Z),
        material: material::DRINK,
        amount: 100,
    });
    run(&mut w, YEAR_TICKS - 1);
    assert_eq!(w.citizens().get(id).unwrap().labors, Labors::HAULING);
    assert_eq!(w.stage_of(id), LifeStage::Child);
    run(&mut w, 1);
    assert_eq!(w.stage_of(id), LifeStage::Adult);
    assert_eq!(w.citizens().get(id).unwrap().labors, Labors::default());
}

#[test]
fn a_baby_is_carried_by_its_mother_and_needs_nothing() {
    let mut w = surface();
    let reg = w.people();
    let baby = reg
        .living()
        .into_iter()
        .find(|&id| {
            let p = reg.get(id);
            p.stage(reg.year) == LifeStage::Baby && p.mother.is_some_and(|m| reg.get(m).alive())
        })
        .expect("a baby with a living mother");
    let mother = reg.get(baby).mother.unwrap();
    w.submit(Command::SpawnPerson {
        at: Pos::new(2, 2, Z),
        person: baby,
    });
    w.submit(Command::SpawnPerson {
        at: Pos::new(12, 12, Z),
        person: mother,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(6, 2, Z),
        material: material::FOOD,
        amount: 50,
    });
    w.apply_pending();
    let find = |w: &World, p| {
        w.citizens()
            .iter()
            .find(|(_, c)| c.person == Some(p))
            .unwrap()
            .0
    };
    let (b, m) = (find(&w, baby), find(&w, mother));
    let needs = w.citizens().get(b).unwrap().needs;
    let mut moved = false;
    for _ in 0..u64::from(NEEDS[Need::Hunger as usize].seek) + 2_000 {
        w.step();
        let (bc, mc) = (w.citizens().get(b).unwrap(), w.citizens().get(m).unwrap());
        assert_eq!(bc.pos, mc.pos);
        assert!(bc.idle());
        moved |= mc.pos != Pos::new(12, 12, Z);
    }
    assert!(moved, "the mother went for food");
    assert_eq!(w.citizens().get(b).unwrap().needs, needs);
    assert_eq!(w.stage_of(b), LifeStage::Baby);
}

#[test]
fn a_child_who_would_die_is_spirited_away_instead() {
    let mut w = surface();
    let child = aged(w.people(), 3..ADULT_AGE);
    w.submit(Command::SpawnPerson {
        at: Pos::new(4, 4, Z),
        person: child,
    });
    w.apply_pending();
    let year = w.year();
    let events = run(&mut w, u64::from(NEEDS[Need::Thirst as usize].limit) + 50);
    assert!(w.citizens().is_empty());
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::CitizenDied { .. }))
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::CitizenSpiritedAway { .. }))
            .count(),
        1
    );
    assert_eq!(w.people().get(child).gone, Some((year, Gone::SpiritedAway)));
}

#[test]
fn a_labor_past_a_citizens_age_breaks_an_invariant() {
    let mut w = surface();
    let person = aged(w.people(), 20..60);
    w.submit(Command::SpawnPerson {
        at: Pos::new(4, 4, Z),
        person,
    });
    w.apply_pending();
    assert!(w.check_invariants().is_ok());
    let mut people = w.people().clone();
    people.year = people.get(person).born + Folk::Men.farming_age();
    w.set_people(people);
    let id = w.citizens().iter().next().unwrap().0;
    assert_eq!(
        w.check_invariants(),
        Err(sim::Violation::LaborTooYoung { citizen: id })
    );
}

#[test]
fn a_woman_whose_partner_is_off_the_map_does_not_conceive() {
    let mut w = surface();
    let reg = w.people();
    let year = reg.year;
    let mothers: Vec<PersonId> = reg
        .living()
        .into_iter()
        .filter(|&id| {
            let p = reg.get(id);
            p.sex == Sex::Female
                && (20..35).contains(&p.age(year))
                && p.partner.is_some_and(|q| reg.get(q).sex == Sex::Male)
        })
        .take(8)
        .collect();
    assert!(mothers.len() >= 4, "{}", mothers.len());
    for (i, &person) in mothers.iter().enumerate() {
        w.submit(Command::SpawnPerson {
            at: Pos::new(2 + i as i32, 8, Z),
            person,
        });
    }
    for (m, x) in [(material::FOOD, 3), (material::DRINK, 12)] {
        w.submit(Command::AddGoods {
            at: Pos::new(x, 12, Z),
            material: m,
            amount: 3000,
        });
    }
    let events = run(&mut w, 3 * YEAR_TICKS);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Conceived { .. } | Event::CitizenBorn { .. }))
    );
    assert!(w.citizens().iter().all(|(_, c)| c.expecting.is_none()));
}

#[test]
fn a_post_holder_who_dies_in_the_day_pass_leaves_the_post_empty_that_step() {
    const POSTS: [Post; 6] = [
        Post::Liaison,
        Post::Manager,
        Post::Bookkeeper,
        Post::Broker,
        Post::Sheriff,
        Post::Librarian,
    ];
    let mut hit = 0;
    // The day pass draws the same dice every run, so which holder dies
    // on which day depends on the age odds; scan ages for a death at tick 500.
    // A day's odds are a 160th of the year's, so the ages go up two at a time.
    for extra in (0..800).step_by(2) {
        let mut w = surface();
        let mut people = w.people().clone();
        let mut old = people.living();
        old.sort_by_key(|&id| people.get(id).born);
        old.truncate(POSTS.len());
        let youngest = old.iter().map(|&id| people.get(id).born).max().unwrap();
        people.year = youngest + OLD_AGE + extra;
        w.set_people(people);
        for (i, &person) in old.iter().enumerate() {
            w.submit(Command::SpawnPerson {
                at: Pos::new(4 + i as i32, 8, Z),
                person,
            });
        }
        for (m, x) in [(material::FOOD, 7), (material::DRINK, 9)] {
            w.submit(Command::AddGoods {
                at: Pos::new(x, 9, Z),
                material: m,
                amount: 400,
            });
        }
        w.apply_pending();
        let ids: Vec<CitizenId> = w.citizens().iter().map(|(id, _)| id).collect();
        for (&post, &citizen) in POSTS.iter().zip(&ids) {
            w.submit(Command::Appoint { post, citizen });
        }
        for _ in 0..500 {
            w.step();
            let died = w
                .events()
                .iter()
                .any(|e| matches!(e, Event::CitizenDied { .. }));
            let emptied = w
                .events()
                .iter()
                .filter(|e| matches!(e, Event::PostEmpty { .. }))
                .count();
            if died && w.tick() == 500 {
                assert!(emptied > 0, "no PostEmpty on the step the holder died");
                hit += 1;
            }
            for post in POSTS {
                if let Some(c) = w.holder(post) {
                    assert!(w.citizens().iter().any(|(id, _)| id == c));
                }
            }
        }
    }
    assert!(hit > 0, "no holder died on the day pass at tick 500");
}
