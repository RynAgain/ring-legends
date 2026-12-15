use sim::{
    ADULT_AGE, Command, Event, Gone, ItemKind, Map, NEEDS, Need, OLD_AGE, PersonId, Pos, Register,
    Rng, Species, World, YEAR_TICKS, material,
};

const Z: i32 = 10;

/// A 16 by 16 soil surface at z 10 with the people of a world.
fn surface() -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.set_migration(false);
    w.set_people(Register::lineage(3));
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
            p.partner.is_some() && p.age(people.year) >= ADULT_AGE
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
    let reg = Register::lineage(3);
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
    let reg = Register::lineage(3);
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
