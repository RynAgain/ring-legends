//! A person's life, told from what the history and the register keep.

use sim::{
    ATLAS_SIZES, Atlas, CHUNK, Command, DAY_TICKS, Death, DeathCause, Happened, Home, Map, Mark,
    Names, Pos, Rng, Step, Subject, Trace, World, WorldMap, life_of, material, plain,
};

const SURFACE: i32 = 10;

fn atlas(seed: u64) -> Atlas {
    Atlas::generate(seed, ATLAS_SIZES[0])
}

fn names(a: &Atlas) -> Names<'_> {
    Names {
        people: &a.people,
        settlements: &a.settlements,
        factions: &a.factions,
        first_king: a.first_elven_king,
        length: a.years,
        history_seed: a.history_seed,
    }
}

fn told(n: &Names, who: u32, step: Step) -> String {
    plain(&step.sentence(n, who))
}

#[test]
fn a_life_runs_from_the_birth_to_the_death_and_its_cause_in_order() {
    let (mut dead, mut living, mut taken) = (0, 0, 0);
    for seed in 0..4 {
        let a = atlas(seed);
        let n = names(&a);
        for who in 0..a.people.len() as u32 {
            let p = a.people.get(who);
            let life = life_of(&n, who);
            let Some(Step::Born { year, .. }) = life.first().copied() else {
                panic!("seed {seed}: {who} begins with no birth");
            };
            assert_eq!(year, p.born);
            assert!(life.windows(2).all(|w| w[0].year() <= w[1].year()));
            let ends = life
                .iter()
                .filter(|s| matches!(s, Step::Died { .. } | Step::Taken { .. }))
                .count();
            // a record can follow a death (the heirloom is kept the year after)
            let last = life.iter().rev().find(|s| !matches!(s, Step::Record(_)));
            match (p.gone, last.copied()) {
                (None, last) => {
                    assert!(!matches!(
                        last,
                        Some(Step::Died { .. } | Step::Taken { .. })
                    ));
                    living += 1;
                }
                (
                    Some((gone, _)),
                    Some(Step::Died {
                        year, age, cause, ..
                    }),
                ) => {
                    assert_eq!((year, age, cause), (gone, p.age(gone), p.cause));
                    assert_eq!(ends, 1, "seed {seed}: {who} ends twice");
                    dead += 1;
                }
                (Some((gone, _)), Some(Step::Taken { year })) => {
                    assert_eq!((year, ends), (gone, 1));
                    taken += 1;
                }
                (gone, last) => panic!("seed {seed}: {who} {gone:?} {last:?}"),
            }
        }
    }
    assert!(dead > 100 && living > 100, "{dead} {living} {taken}");
}

#[test]
fn the_death_names_the_cause_and_the_age() {
    let a = atlas(3);
    let n = names(&a);
    let who = (0..a.people.len() as u32)
        .find(|&i| a.people.get(i).cause == Some(DeathCause::OldAge))
        .expect("someone died of old age");
    let p = a.people.get(who);
    let (year, _) = p.gone.unwrap();
    let step = *life_of(&n, who).last().unwrap();
    let said = told(&n, who, step);
    let at = match p.home {
        Home::Town(t) => format!(" in {}", a.settlements[usize::from(t)].name),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        said,
        format!(
            "Year {year}: {} died of old age at the age of {}{at}.",
            p.name(),
            p.age(year)
        )
    );
}

#[test]
fn a_life_is_told_in_a_sentence_for_every_kind_of_step() {
    let a = atlas(3);
    let n = names(&a);
    let kid = (0..a.people.len() as u32)
        .find(|&i| {
            let p = a.people.get(i);
            p.mother.is_some() && p.father.is_some()
        })
        .unwrap();
    let k = a.people.get(kid);
    let (mother, father) = (k.mother.unwrap(), k.father.unwrap());
    let name = |id: u32| a.people.get(id).name();
    let town = |t: u16| a.settlements[usize::from(t)].name.clone();
    let year = k.born;
    let said = |step: Step| told(&n, kid, step);
    let born = |at| said(Step::Born { year, at });
    assert_eq!(
        born(Home::Town(2)),
        format!(
            "Year {year}: {} was born in {} to {} and {}.",
            name(kid),
            town(2),
            name(mother),
            name(father)
        )
    );
    assert!(born(Home::Colony).contains("was born in the colony to"));
    assert!(born(Home::Road).contains("was born on the road to"));
    let id = (0..a.people.len() as u32)
        .find(|&i| {
            let p = a.people.get(i);
            p.mother.is_none() && p.father.is_none()
        })
        .unwrap();
    assert_eq!(
        told(
            &n,
            id,
            Step::Born {
                year: -9,
                at: Home::Town(1)
            }
        ),
        format!("Year -9: {} was born in {}.", name(id), town(1))
    );
    let lone = (0..a.people.len() as u32).find(|&i| {
        let p = a.people.get(i);
        p.mother.is_some() && p.father.is_none()
    });
    if let Some(lone) = lone {
        let born = told(
            &n,
            lone,
            Step::Born {
                year: 0,
                at: Home::Colony,
            },
        );
        assert_eq!(
            born,
            format!(
                "Year 0: {} was born in the colony to {}.",
                name(lone),
                name(a.people.get(lone).mother.unwrap())
            )
        );
    }

    let moved = |from, to| {
        said(Step::Done(Trace {
            person: kid,
            year,
            what: Mark::Moved { from, to },
        }))
    };
    let me = name(kid);
    assert_eq!(
        moved(Home::Town(0), Home::Town(1)),
        format!("Year {year}: {me} moved from {} to {}.", town(0), town(1))
    );
    assert_eq!(
        moved(Home::Road, Home::Town(1)),
        format!("Year {year}: {me} settled in {}.", town(1))
    );
    assert_eq!(
        moved(Home::Colony, Home::Town(1)),
        format!("Year {year}: {me} left the colony for {}.", town(1))
    );
    assert_eq!(
        moved(Home::Town(0), Home::Colony),
        format!("Year {year}: {me} joined the colony.")
    );
    assert_eq!(
        moved(Home::Town(0), Home::Road),
        format!("Year {year}: {me} took to the road.")
    );

    let fought = |attacked, won, fell, led| {
        said(Step::Done(Trace {
            person: kid,
            year,
            what: Mark::Fought {
                attacker: 0,
                defender: 1,
                attacked,
                won,
                fell,
                led,
            },
        }))
    };
    let (t0, t1) = (town(0), town(1));
    assert_eq!(
        fought(true, true, false, false),
        format!("Year {year}: {me} fought in the attack from {t0} on {t1} and won the day.")
    );
    assert_eq!(
        fought(false, false, false, true),
        format!(
            "Year {year}: {me} led the host in the defence of {t1} against {t0} and lost the day."
        )
    );
    assert!(fought(true, true, true, false).ends_with("and fell on the winning side."));
    assert!(fought(true, false, true, false).ends_with("and fell on the losing side."));

    let child = a.people.children(mother).next().unwrap();
    let kind = if a.people.get(child).sex == sim::Sex::Male {
        "son"
    } else {
        "daughter"
    };
    assert_eq!(
        told(&n, mother, Step::Child { year, child }),
        format!(
            "Year {year}: {} had a {kind} named {}.",
            name(mother),
            name(child)
        )
    );
    let other = (0..a.people.len() as u32)
        .find(|&i| {
            a.people.get(i).sex != a.people.get(child).sex && a.people.get(i).mother.is_some()
        })
        .unwrap();
    let opposite = if kind == "son" { "daughter" } else { "son" };
    assert!(
        told(&n, mother, Step::Child { year, child: other })
            .contains(&format!("had a {opposite} named"))
    );

    assert_eq!(
        said(Step::Taken { year }),
        format!("Year {year}: {me} was spirited away as a child.")
    );
    let slain = said(Step::Died {
        year,
        age: 31,
        cause: None,
        at: Home::Road,
    });
    assert_eq!(
        slain,
        format!("Year {year}: {me} died at the age of 31 on the road.")
    );
    let colony = said(Step::Died {
        year,
        age: 31,
        cause: Some(DeathCause::Colony(Death::OldAge)),
        at: Home::Colony,
    });
    assert_eq!(
        colony,
        format!("Year {year}: {me} died in the colony at the age of 31.")
    );
    let unknown = said(Step::Died {
        year,
        age: 31,
        cause: None,
        at: Home::Colony,
    });
    assert_eq!(
        unknown,
        format!("Year {year}: {me} died at the age of 31 in the colony.")
    );
}

#[test]
fn a_step_names_the_places_it_tells_of() {
    let a = atlas(3);
    let n = names(&a);
    let trace = |what| {
        Step::Done(Trace {
            person: 0,
            year: 1,
            what,
        })
    };
    let moved = trace(Mark::Moved {
        from: Home::Town(2),
        to: Home::Colony,
    });
    assert_eq!(moved.subjects(), [Subject::Place(2), Subject::Colony]);
    let road = trace(Mark::Moved {
        from: Home::Road,
        to: Home::Town(4),
    });
    assert_eq!(road.subjects(), [Subject::Place(4)]);
    let fought = trace(Mark::Fought {
        attacker: 3,
        defender: 5,
        attacked: true,
        won: true,
        fell: false,
        led: false,
    });
    assert_eq!(fought.subjects(), [Subject::Place(3), Subject::Place(5)]);
    assert_eq!(
        Step::Born {
            year: 0,
            at: Home::Road
        }
        .subjects(),
        Vec::<Subject>::new()
    );
    assert_eq!(Step::Taken { year: 0 }.subjects(), Vec::<Subject>::new());
    assert_eq!(
        Step::Child { year: 0, child: 7 }.subjects(),
        [Subject::Person(7)]
    );
    let _ = &n;
}

#[test]
fn where_a_person_was_born_is_where_their_first_move_began() {
    let a = atlas(3);
    let n = names(&a);
    let (mut moved, mut stayed) = (0, 0);
    for who in 0..a.people.len() as u32 {
        let first = a.people.history.traces_of(who).find_map(|t| match t.what {
            Mark::Moved { from, .. } => Some(from),
            Mark::Fought { .. } => None,
        });
        let Step::Born { at, .. } = life_of(&n, who)[0] else {
            panic!("no birth");
        };
        match first {
            Some(from) => {
                assert_eq!(at, from);
                moved += 1;
            }
            None => {
                assert_eq!(at, a.people.get(who).home);
                stayed += 1;
            }
        }
    }
    assert!(moved > 100 && stayed > 100, "{moved} {stayed}");
}

#[test]
fn every_move_is_a_real_change_of_home_and_the_last_one_is_where_they_live() {
    for seed in 0..4 {
        let a = atlas(seed);
        for who in 0..a.people.len() as u32 {
            let mut at = None;
            for t in a.people.history.traces_of(who) {
                if let Mark::Moved { from, to } = t.what {
                    assert_ne!(from, to);
                    assert!(at.is_none_or(|h| h == from), "seed {seed}: {who} jumped");
                    at = Some(to);
                }
            }
            if let Some(home) = at {
                assert_eq!(home, a.people.get(who).home, "seed {seed}: {who}");
            }
        }
    }
}

#[test]
fn a_fighter_named_in_a_battle_has_it_in_their_life_and_every_fallen_one_is_named() {
    let (mut fell, mut led, mut hero, mut fighters) = (0, 0, 0, 0);
    for seed in 0..40 {
        let a = atlas(seed);
        let n = names(&a);
        let mut fallen = 0usize;
        for e in a.people.history.entries() {
            if let Happened::Battle { fallen: f, .. } = e.what {
                fallen += usize::from(f);
            }
        }
        let mut named = 0;
        for who in 0..a.people.len() as u32 {
            for t in a.people.history.traces_of(who) {
                let Mark::Fought {
                    attacker,
                    defender,
                    won,
                    fell: died,
                    led: leader,
                    ..
                } = t.what
                else {
                    continue;
                };
                fighters += 1;
                let battle = a.people.history.entries().iter().any(|e| {
                    e.year == t.year
                        && matches!(e.what, Happened::Battle { attacker: x, defender: y, .. }
                            if (x, y) == (attacker, defender))
                });
                assert!(battle, "seed {seed}: {who} fought in no battle on record");
                let life = life_of(&n, who);
                assert!(life.contains(&Step::Done(*t)), "seed {seed}: {who}");
                let p = a.people.get(who);
                if died {
                    named += 1;
                    assert_eq!(p.gone.map(|g| g.0), Some(t.year));
                    assert!(matches!(
                        p.cause,
                        Some(DeathCause::Battle { .. } | DeathCause::Slain { .. })
                    ));
                    fell += 1;
                } else {
                    // one who lived through the battle may still die of age that year
                    assert!(
                        !matches!(
                            p.cause,
                            Some(DeathCause::Battle { .. } | DeathCause::Slain { .. })
                        ) || p.gone.is_none_or(|g| g.0 != t.year)
                    );
                }
                if leader {
                    led += 1;
                }
                if won && !died && !leader {
                    hero += 1;
                }
            }
        }
        assert_eq!(
            named, fallen,
            "seed {seed}: the fallen of the records are named"
        );
    }
    assert!(
        fell > 100 && led > 50 && hero > 0 && fighters > fell,
        "{fell} {led} {hero} {fighters}"
    );
}

#[test]
fn a_ruler_s_life_shows_the_seat_taken_and_the_one_lost() {
    let (mut crowned, mut succeeded) = (0, 0);
    for seed in 0..10 {
        let a = atlas(seed);
        let n = names(&a);
        for e in a.people.history.entries() {
            match e.what {
                Happened::Crowned { person, .. } => {
                    assert!(life_of(&n, person).contains(&Step::Record(e)));
                    crowned += 1;
                }
                Happened::Succeeded { old, new, .. } => {
                    for who in [old, new] {
                        let life = life_of(&n, who);
                        assert!(life.contains(&Step::Record(e)), "seed {seed}: {who}");
                    }
                    let says = told(&n, new, Step::Record(e));
                    assert!(says.contains(&a.people.get(new).name()));
                    succeeded += 1;
                }
                _ => {}
            }
        }
    }
    assert!(crowned > 10 && succeeded > 50, "{crowned} {succeeded}");
}

#[test]
fn a_maker_s_life_lists_the_work_and_a_long_life_has_one_death() {
    let (mut works, mut demons) = (0, 0);
    for seed in 0..10 {
        let a = atlas(seed);
        let n = names(&a);
        for e in a.people.history.entries() {
            match e.what {
                Happened::ArtifactMade { maker, .. } => {
                    let life = life_of(&n, maker);
                    assert!(life.contains(&Step::Record(e)), "seed {seed}");
                    works += 1;
                }
                Happened::Died { person, .. } => {
                    let deaths = life_of(&n, person)
                        .iter()
                        .filter(|s| {
                            matches!(s, Step::Died { .. })
                                || matches!(s, Step::Record(e) if matches!(e.what, Happened::Died { .. }))
                        })
                        .count();
                    assert_eq!(deaths, 1, "seed {seed}: {person} dies twice");
                    demons += 1;
                }
                _ => {}
            }
        }
    }
    assert!(works > 20 && demons > 20, "{works} {demons}");
}

#[test]
fn each_child_is_a_step_in_the_parent_s_life_in_the_year_of_the_birth() {
    let a = atlas(3);
    let n = names(&a);
    let mut seen = 0;
    for who in 0..a.people.len() as u32 {
        let kids: Vec<_> = a.people.children(who).collect();
        let steps: Vec<_> = life_of(&n, who)
            .into_iter()
            .filter_map(|s| match s {
                Step::Child { year, child } => Some((year, child)),
                _ => None,
            })
            .collect();
        assert_eq!(steps.len(), kids.len());
        for (year, child) in steps {
            assert!(kids.contains(&child));
            assert_eq!(year, a.people.get(child).born);
            seen += 1;
        }
    }
    assert!(seen > 500, "{seen}");
}

fn colony(a: &Atlas) -> World {
    let mut world = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
    world.set_migration(false);
    let town = &a.settlements[0];
    let site = (0..a.size)
        .flat_map(|y| (0..a.size).map(move |x| (x, y)))
        .filter(|&(x, y)| a.can_settle(x, y))
        .find(|&s| {
            WorldMap::new(a, s)
                .travel_days((town.x, town.y), s)
                .is_some_and(|d| (6..12).contains(&d))
        })
        .expect("a site");
    world.set_world_map(WorldMap::new(a, site));
    world.set_people(a.people.clone());
    let adults = a.people.adults_at(Home::Town(1));
    for (i, &person) in adults.iter().take(3).enumerate() {
        world.submit(Command::SpawnPerson {
            at: Pos::new(CHUNK / 2 + i as i32, CHUNK / 2, SURFACE),
            person,
        });
    }
    for m in [material::FOOD, material::DRINK] {
        world.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2 + 3, CHUNK / 2 + 3, SURFACE),
            material: m,
            amount: 3000,
        });
    }
    world
}

#[test]
fn a_colony_citizen_s_life_covers_the_play_years() {
    let a = atlas(3);
    let mut world = colony(&a);
    for _ in 0..3 * DAY_TICKS {
        world.step();
    }
    let adults = a.people.adults_at(Home::Town(1));
    let who = adults[0];
    let before = a.people.get(who).home;
    let mut people = world.people().clone();
    let year = people.year;
    people
        .history
        .push(year, Happened::ColonyAssault { person: who });
    people.die(who, DeathCause::Colony(Death::Slain));
    let n = Names {
        people: &people,
        settlements: &a.settlements,
        factions: &a.factions,
        first_king: a.first_elven_king,
        length: a.years,
        history_seed: a.history_seed,
    };
    let life = life_of(&n, who);
    let joined = life.iter().find_map(|s| match s {
        Step::Done(Trace {
            what: Mark::Moved { from, to },
            year: y,
            ..
        }) => Some((*from, *to, *y)),
        _ => None,
    });
    assert_eq!(joined, Some((before, Home::Colony, year)));
    assert!(life.iter().any(
        |s| matches!(s, Step::Record(e) if matches!(e.what, Happened::ColonyAssault { person } if person == who))
    ));
    let Some(Step::Died { cause, at, .. }) = life.last().copied() else {
        panic!("no death");
    };
    assert_eq!(
        (cause, at),
        (Some(DeathCause::Colony(Death::Slain)), Home::Colony)
    );
    let order: Vec<u8> = life
        .iter()
        .map(|s| match s {
            Step::Born { .. } => 0,
            Step::Died { .. } => 2,
            _ => 1,
        })
        .collect();
    assert!(order.windows(2).all(|w| w[0] <= w[1]), "{order:?}");
}

#[test]
fn a_fallen_fighter_is_on_the_side_of_the_town_they_lived_in() {
    let mut checked = 0;
    for seed in 0..6 {
        let a = atlas(seed);
        for who in 0..a.people.len() as u32 {
            for t in a.people.history.traces_of(who) {
                let Mark::Fought {
                    attacker,
                    defender,
                    attacked,
                    fell: true,
                    led: false,
                    ..
                } = t.what
                else {
                    continue;
                };
                let home = a.people.get(who).home;
                let town = if attacked { attacker } else { defender };
                assert_eq!(home, Home::Town(town), "seed {seed}: {who}");
                checked += 1;
            }
        }
    }
    assert!(checked > 200, "{checked}");
}

#[test]
fn the_colony_is_told_only_the_steps_at_places_it_knows() {
    let a = atlas(3);
    let n = names(&a);
    let known = sim::Known::of(&n, true);
    let all = sim::Known::of(&n, false);
    let unknown = (0..a.settlements.len() as u16)
        .find(|&p| !known.place(p))
        .expect("an unknown town");
    let move_to = |from, to| {
        Step::Done(Trace {
            person: 0,
            year: 1,
            what: Mark::Moved { from, to },
        })
    };
    let left = move_to(Home::Colony, Home::Town(unknown));
    assert!(!left.seen_by(&known));
    assert!(left.seen_by(&all));
    assert!(move_to(Home::Road, Home::Colony).seen_by(&known));
    assert!(Step::Child { year: 0, child: 1 }.seen_by(&known));
}

/// How many elf men in the worlds of `seeds` gave one, two and more ears.
fn ear_fathers(seeds: std::ops::Range<u64>) -> [usize; 4] {
    let mut by_ears = [0; 4];
    for seed in seeds {
        let a = atlas(seed);
        for who in 0..a.people.len() as u32 {
            let ears = a.people.ears_given(who);
            if ears > 0 {
                let p = a.people.get(who);
                assert!(p.folk == sim::Folk::Elf && p.sex == sim::Sex::Male);
                by_ears[usize::from(ears).min(3)] += 1;
            }
        }
    }
    by_ears
}

#[test]
fn over_many_worlds_a_second_ear_child_is_rare_and_never_a_third() {
    let [_, first, second, third] = ear_fathers(0..16);
    assert!(first >= 100, "{first} elf men gave one ear in 16 worlds");
    assert!(second >= 1, "no elf man gave his last ear");
    assert!(second * 20 < first, "{second} gave two of {first}");
    assert_eq!(third, 0, "an elf man gave a third ear");
}

#[test]
fn an_ear_child_has_a_father_and_no_mother_and_a_place_in_a_life() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        if seen.len() == 4 {
            break;
        }
        let a = atlas(seed);
        let n = names(&a);
        ear_children(&a, &n, &mut seen);
    }
    assert_eq!(seen.len(), 4, "a son and a daughter of both ears: {seen:?}");
}

fn ear_children(a: &Atlas, n: &Names, seen: &mut std::collections::BTreeSet<String>) {
    for who in 0..a.people.len() as u32 {
        for child in a.people.children(who) {
            let k = a.people.get(child);
            if !k.ear_child() {
                continue;
            }
            let father = a.people.get(who);
            assert_eq!((k.mother, k.father), (None, Some(who)));
            assert_eq!(
                (k.folk, k.family.as_str()),
                (sim::Folk::Elf, father.family.as_str())
            );
            assert!(!k.genesis() && a.people.born_of(child).is_none());
            let kind = if k.sex == sim::Sex::Male {
                "son"
            } else {
                "daughter"
            };
            let ear = a.people.ear_of(who, child).unwrap();
            let step = Step::Child {
                year: k.born,
                child,
            };
            let step_said = told(n, who, step);
            let said = match ear {
                1 => format!("gave an ear for a {kind} named"),
                2 => format!("gave the last ear for a {kind} named"),
                n => panic!("a third ear, {n}"),
            };
            seen.insert(said.clone());
            assert_eq!(
                step_said,
                format!(
                    "Year {}: {} {said} {}.",
                    k.born,
                    a.people.get(who).name(),
                    k.name()
                )
            );
            assert!(
                life_of(n, who).contains(&step),
                "the life page keeps the ear"
            );
            let Step::Born { year, at } = life_of(n, child)[0] else {
                panic!("no birth")
            };
            let born = told(n, child, Step::Born { year, at });
            assert!(born.ends_with(&format!(" to {}.", father.name())), "{born}");
        }
    }
}
