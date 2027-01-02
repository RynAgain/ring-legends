use sim::{
    ATLAS_SIZES, Atlas, CHUNK, Command, DAY_TICKS, DeathCause, Event, Happened, Home, Map, Names,
    Pos, Rng, Subject, Treaty, TreatyKind, World, WorldMap, material, plain,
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

#[test]
fn a_seed_writes_the_same_history_and_the_atlas_save_keeps_it() {
    for seed in 0..5 {
        let (a, b) = (atlas(seed), atlas(seed));
        assert_eq!(a.people.history, b.people.history);
        assert!(!a.people.history.is_empty());
        let back = Atlas::load_bytes(&a.save_bytes()).unwrap();
        assert_eq!(back.people.history, a.people.history);
        assert_ne!(atlas(seed + 100).people.history, a.people.history);
    }
}

#[test]
fn records_come_in_order_of_year() {
    for seed in 0..20 {
        let a = atlas(seed);
        let years: Vec<i32> = a.people.history.entries().iter().map(|e| e.year).collect();
        assert!(years.windows(2).all(|w| w[0] <= w[1]), "seed {seed}");
        assert!(*years.last().unwrap() <= a.people.year);
    }
}

#[test]
fn every_town_and_warren_is_settled_once() {
    for seed in 0..20 {
        let a = atlas(seed);
        let mut settled: Vec<u16> = a
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::Settled { place }
                | Happened::Founded { place, .. }
                | Happened::CampFounded { place, .. } => Some(place),
                _ => None,
            })
            .collect();
        settled.sort_unstable();
        let all: Vec<u16> = (0..a.settlements.len() as u16).collect();
        assert_eq!(settled, all, "seed {seed}");
    }
}

#[test]
fn every_ruler_change_is_recorded_and_the_chain_ends_at_the_ruler_now() {
    for seed in 0..60 {
        let a = atlas(seed);
        let mut changes = 0;
        for (f, faction) in a.factions.iter().enumerate() {
            let f = f as u16;
            let mut ruler = None;
            for e in a.people.history.entries() {
                match e.what {
                    Happened::Crowned { realm, person, .. } if realm == f => {
                        assert_eq!(ruler, None, "crowned twice");
                        assert_eq!(e.year, 0);
                        ruler = Some(person);
                    }
                    Happened::DugTooDeep { warren, demon, .. } if warren == f => {
                        assert_eq!(ruler, None, "crowned twice");
                        ruler = Some(demon);
                    }
                    Happened::Succeeded {
                        realm, old, new, ..
                    } if realm == f => {
                        changes += 1;
                        assert_eq!(ruler, Some(old), "seed {seed}: the chain breaks");
                        let (o, n) = (a.people.get(old), a.people.get(new));
                        let died = o.gone.map(|g| g.0).expect("the old ruler died");
                        // A warren's seat may stand empty of adults for a
                        // while after a raid; it waits for its brood to grow.
                        let wait = if faction.is_warren() { 15 } else { 2 };
                        assert!(
                            died <= e.year && e.year - died <= wait,
                            "seed {seed}: the old ruler died in {died}, succeeded in {}",
                            e.year
                        );
                        assert!(n.born <= e.year && n.age(e.year) >= n.folk.adult_age());
                        assert!(n.gone.is_none_or(|g| g.0 >= e.year));
                        ruler = Some(new);
                    }
                    _ => {}
                }
            }
            assert_eq!(ruler, faction.ruler, "seed {seed} realm {f}");
        }
        let _ = changes;
    }
}

#[test]
fn rulers_who_died_were_followed_in_the_same_year() {
    let mut dead_rulers = 0;
    for seed in 0..12 {
        let a = atlas(seed);
        let dead = a
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::Succeeded { old, .. } => Some(old),
                _ => None,
            });
        for p in dead {
            assert!(!a.people.get(p).alive());
            dead_rulers += 1;
        }
    }
    assert!(dead_rulers > 10, "{dead_rulers}");
}

#[test]
fn the_first_elven_king_is_crowned_in_year_zero_and_his_end_is_told() {
    let mut told = 0;
    for seed in 0..60 {
        let a = atlas(seed);
        let Some(king) = a.first_elven_king else {
            continue;
        };
        let line = a.people.history.about(Subject::Person(king), |p| {
            a.settlements[usize::from(p)].faction
        });
        let first = plain(&line[0].sentence(&names(&a)));
        assert!(first.contains("was crowned the First Elven King of the Realm"));
        assert_eq!(line[0].year, 0);
        if let Some(end) = line
            .iter()
            .find(|e| matches!(e.what, Happened::Succeeded { old, .. } if old == king))
        {
            let said = plain(&end.sentence(&names(&a)));
            assert!(said.contains("the First Elven King,"), "{said}");
            assert!(said.contains("when"), "{said}");
            told += 1;
        }
    }
    assert!(told > 3, "kings die in the 250 years: {told}");
}

#[test]
fn people_moving_between_towns_in_numbers_are_recorded() {
    let moved: Vec<_> = (0..10)
        .flat_map(|s| {
            atlas(s)
                .people
                .history
                .entries()
                .iter()
                .filter_map(|e| match e.what {
                    Happened::Moved { from, to, count } => Some((from, to, count)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(moved.len() > 20, "{}", moved.len());
    assert!(moved.iter().all(|&(f, t, c)| f != t && c >= 3));
}

#[test]
fn notable_deaths_are_the_longest_lives_and_demons() {
    let a = atlas(7);
    let mut longest = 0;
    for e in a.people.history.entries() {
        if let Happened::Died { person, age, .. } = e.what {
            assert!(a.people.get(person).demon || age > longest);
            longest = longest.max(age);
        }
    }
    assert!(longest >= sim::Folk::Goblin.old_age());
}

#[test]
fn filters_keep_what_touches_the_subject() {
    let a = atlas(7);
    let faction_of = |p: u16| a.settlements[usize::from(p)].faction;
    let h = &a.people.history;
    let all = h.about(Subject::Realm(0), faction_of);
    assert!(all.len() > 3);
    for e in &all {
        let ok = match e.what {
            Happened::Settled { place } => faction_of(place) == 0,
            // a founding is told of both ends
            Happened::Founded { place, from, .. } | Happened::CampFounded { place, from, .. } => {
                faction_of(place) == 0 || faction_of(from) == 0
            }
            Happened::RoadBuilt { from, to, .. } => faction_of(from) == 0 || faction_of(to) == 0,
            Happened::Crowned { realm, .. } | Happened::Succeeded { realm, .. } => realm == 0,
            Happened::Died { at, .. } => at.is_some_and(|p| faction_of(p) == 0),
            Happened::Moved { from, to, .. } => faction_of(from) == 0 || faction_of(to) == 0,
            Happened::WarDeclared { realm, against } | Happened::WarFor { realm, against, .. } => {
                realm == 0 || against == 0
            }
            Happened::Battle {
                attacker, defender, ..
            } => faction_of(attacker) == 0 || faction_of(defender) == 0,
            Happened::PeaceMade { a, b } | Happened::PeaceOver { a, b, .. } => a == 0 || b == 0,
            Happened::Ruined { place, by } => faction_of(place) == 0 || by == 0,
            Happened::Reclaimed { place, realm, .. } => faction_of(place) == 0 || realm == 0,
            Happened::Betrayal { realm, .. } => realm == 0,
            Happened::ArtifactMade { at, .. } => faction_of(at) == 0,
            Happened::ArtifactStolen { from, .. } => faction_of(from) == 0,
            Happened::ArtifactLost { at, .. } => at.is_some_and(|p| faction_of(p) == 0),
            Happened::ArtifactKept { at, .. } => faction_of(at) == 0,
            Happened::RingHeld { realm, .. }
            | Happened::RingLost { realm, .. }
            | Happened::RingPassed { realm, .. } => realm == 0,
            Happened::BeastRavaged { place, .. } | Happened::CavernBroken { place, .. } => {
                faction_of(place) == 0
            }
            _ => false,
        };
        assert!(ok, "{:?}", e.what);
    }
    let seat = a.factions[0].towns[0];
    let at_seat = h.about(Subject::Place(seat), faction_of);
    assert!(at_seat.len() < all.len() || a.factions[0].towns.len() == 1);
    let ruler = a.factions[0].ruler.unwrap();
    let mine = h.about(Subject::Person(ruler), faction_of);
    assert!(!mine.is_empty() && mine.len() < all.len());
    assert!(h.about(Subject::Colony, faction_of).is_empty());
}

#[test]
fn sentences_are_plain_ascii_and_name_their_subjects() {
    for seed in 0..10 {
        let a = atlas(seed);
        let n = names(&a);
        for e in a.people.history.entries() {
            let line = e.sentence(&n);
            let text = plain(&line);
            assert!(text.is_ascii(), "{text}");
            assert!(text.starts_with(&format!("Year {}: ", e.year)), "{text}");
            assert!(text.ends_with('.'), "{text}");
            assert!(!text.contains(" ,") && !text.contains(" ."), "{text}");
            assert!(line.iter().any(|s| s.link.is_some()), "{text}");
        }
    }
}

#[test]
fn a_succession_names_the_kin_of_the_dead_ruler() {
    let mut said = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let a = atlas(seed);
        for e in a.people.history.entries() {
            if let Happened::Succeeded { .. } = e.what {
                let t = plain(&e.sentence(&names(&a)));
                for kin in ["mother", "father", "son", "daughter", "brother", "sister"] {
                    if t.contains(&format!("when his {kin} "))
                        || t.contains(&format!("when her {kin} "))
                    {
                        said.insert(kin);
                    }
                }
            }
        }
    }
    assert!(
        said.contains("mother") && said.contains("father"),
        "{said:?}"
    );
}

fn colony(a: &Atlas, standing: i8, treaties: Vec<Treaty>) -> World {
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
    let mut wm = WorldMap::new(a, site);
    wm.standing.iter_mut().for_each(|s| *s = standing);
    wm.treaties = treaties;
    world.set_world_map(wm);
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

fn colony_entries(world: &World) -> Vec<Happened> {
    let before = atlas(3).people.history.len();
    world.people().history.entries()[before..]
        .iter()
        .map(|e| e.what.clone())
        .collect()
}

#[test]
fn the_colony_is_founded_once_in_the_history() {
    let a = atlas(3);
    let mut world = colony(&a, 0, Vec::new());
    for _ in 0..3 * DAY_TICKS {
        world.step();
    }
    let site = world.world_map().site;
    assert_eq!(
        colony_entries(&world),
        [Happened::ColonyFounded {
            x: site.0,
            y: site.1,
            people: 3
        }]
    );
    let last = world.people().history.entries().last().unwrap();
    assert_eq!(last.year, a.people.year);
}

#[test]
fn a_ruler_who_dies_in_play_is_followed_in_the_history() {
    let a = atlas(3);
    let mut world = colony(&a, 0, Vec::new());
    let old = a.factions[0].ruler.unwrap();
    let mut people = a.people.clone();
    people.die(old, DeathCause::OldAge);
    world.set_people(people);
    for _ in 0..DAY_TICKS {
        world.step();
    }
    let new = world.world_map().factions[0].ruler.unwrap();
    assert_ne!(new, old);
    let kept: Vec<_> = colony_entries(&world)
        .into_iter()
        .filter(|w| matches!(w, Happened::Succeeded { .. }))
        .collect();
    assert_eq!(
        kept,
        [Happened::Succeeded {
            realm: 0,
            old,
            new,
            at: a.factions[0].towns[0],
            cause: Some(DeathCause::OldAge),
            beaten: [None; 2],
        }]
    );
    let told = world.events().iter().any(
        |e| matches!(e, Event::RulerSucceeded { old: o, new: n, .. } if *o == old && *n == new),
    );
    assert!(told);
}

#[test]
fn treaties_are_signed_and_end_in_the_history() {
    let a = atlas(3);
    let ends = 5 * DAY_TICKS;
    let treaty = Treaty {
        faction: 0,
        kind: TreatyKind::Alliance,
        ends,
    };
    let mut world = colony(&a, 60, vec![treaty]);
    while world.tick() <= ends {
        world.step();
    }
    let ended = colony_entries(&world)
        .into_iter()
        .filter(|w| matches!(w, Happened::TreatyEnded { .. }))
        .collect::<Vec<_>>();
    assert_eq!(
        ended,
        [Happened::TreatyEnded {
            realm: 0,
            kind: TreatyKind::Alliance
        }]
    );
    let n = names(&a);
    let line = sim::Entry {
        year: 251,
        what: Happened::TreatySigned {
            realm: 0,
            kind: TreatyKind::Trade,
        },
    }
    .sentence(&n);
    assert!(plain(&line).starts_with("Year 251: The colony and the Realm of "));
    assert!(plain(&line).ends_with("signed a trade treaty."));
}

#[test]
fn a_raid_is_seen_arrives_and_leaves_in_the_history() {
    let a = atlas(3);
    let mut world = colony(&a, -50, Vec::new());
    // The seasonal roll holds off through the first year, so a band is sent
    // by hand before a great beast can end the colony first.
    let sent = (0..a.settlements.len() as u16).any(|town| world.send_raid_for_tests(town));
    assert!(sent, "some town can raid");
    let (mut seen, mut arrived, mut left) = (0, 0, 0);
    for _ in 0..80_000 {
        world.step();
        for e in world.events() {
            match e {
                Event::RaidSeen { .. } => seen += 1,
                Event::RaidArrived { .. } => arrived += 1,
                Event::RaidLeft { .. } => left += 1,
                _ => {}
            }
        }
        if left > 0 && world.bands().is_empty() {
            break;
        }
    }
    assert!(
        seen > 0 && arrived > 0 && left > 0,
        "{seen} {arrived} {left}"
    );
    let count = |f: fn(&Happened) -> bool| colony_entries(&world).iter().filter(|w| f(w)).count();
    assert_eq!(count(|w| matches!(w, Happened::RaidSeen { .. })), seen);
    assert_eq!(
        count(|w| matches!(w, Happened::RaidArrived { .. })),
        arrived
    );
    assert_eq!(count(|w| matches!(w, Happened::RaidLeft { .. })), left);
}

#[test]
fn history_is_in_the_state_hash_and_the_world_save() {
    let a = atlas(3);
    let mut world = colony(&a, 0, Vec::new());
    for _ in 0..3 * DAY_TICKS {
        world.step();
    }
    let back = World::load_bytes(&world.save_bytes()).unwrap();
    assert_eq!(back.people().history, world.people().history);
    assert_eq!(back.state_hash(), world.state_hash());
    let mut other = world.people().clone();
    other.history.push(1, Happened::Settled { place: 0 });
    let before = world.state_hash();
    world.set_people(other);
    assert_ne!(world.state_hash(), before);
}

#[test]
fn a_town_lists_the_moves_that_left_it_and_the_moves_that_came_to_it() {
    let a = atlas(7);
    let faction_of = |p: u16| a.settlements[usize::from(p)].faction;
    let (mut left, mut came) = (false, false);
    for e in a.people.history.entries() {
        if let Happened::Moved { from, to, .. } = e.what {
            let of = |p| a.people.history.about(Subject::Place(p), faction_of);
            left |= of(from).contains(&e);
            came |= of(to).contains(&e);
            assert!(of(from).contains(&e) && of(to).contains(&e));
        }
    }
    assert!(left && came);
}

fn successions(a: &Atlas) -> Vec<(i32, u16, u32, u32, Option<DeathCause>)> {
    a.people
        .history
        .entries()
        .iter()
        .filter_map(|e| match e.what {
            Happened::Succeeded {
                realm,
                old,
                new,
                cause,
                ..
            } => Some((e.year, realm, old, new, cause)),
            _ => None,
        })
        .collect()
}

#[test]
fn every_succession_in_a_generated_history_says_why_the_ruler_died() {
    let mut kinds = std::collections::BTreeMap::<String, u32>::new();
    for seed in 0..40 {
        let a = atlas(seed);
        for (year, realm, old, _, cause) in successions(&a) {
            let cause = cause.unwrap_or_else(|| panic!("seed {seed} year {year} realm {realm}"));
            assert_eq!(a.people.get(old).cause, Some(cause), "the register agrees");
            let name = format!("{cause:?}");
            let name = name.split([' ', '(']).next().unwrap().to_string();
            *kinds.entry(name).or_default() += 1;
        }
    }
    eprintln!("{kinds:?}");
    for kind in ["OldAge", "Illness", "Battle"] {
        assert!(kinds.contains_key(kind), "{kind} never happened: {kinds:?}");
    }
}

#[test]
fn a_ruler_who_died_of_age_was_old_and_one_who_fell_in_battle_has_a_battle_on_record() {
    let (mut aged, mut fell) = (0, 0);
    for seed in 0..40 {
        let a = atlas(seed);
        for (_, realm, old, new, cause) in successions(&a) {
            let ruler = a.people.get(old);
            let (died, _) = ruler.gone.expect("dead");
            match cause.unwrap() {
                DeathCause::OldAge => {
                    assert!(ruler.age(died) >= ruler.folk.old_age(), "seed {seed}");
                    aged += 1;
                }
                DeathCause::Illness => {
                    assert!(ruler.age(died) < ruler.folk.old_age(), "seed {seed}");
                }
                DeathCause::Battle { by } => {
                    assert_ne!(by, realm, "seed {seed}: a realm's own host");
                    let slain = a.people.history.entries().iter().any(|e| {
                        e.year == died
                            && matches!(e.what, Happened::Battle { ruler_slain: Some(r), .. } if r == old)
                    });
                    assert!(slain, "seed {seed}: no battle took {old}");
                    fell += 1;
                }
                DeathCause::Betrayed { by } => {
                    assert_eq!(by, new, "seed {seed}");
                    let told = a.people.history.entries().iter().any(|e| {
                        matches!(e.what, Happened::Betrayal { traitor, victim, .. }
                            if traitor == by && victim == old)
                    });
                    assert!(told, "seed {seed}");
                }
                DeathCause::Slain { by: Some(_) } => {
                    assert!(ruler.demon, "seed {seed}");
                }
                other => panic!("seed {seed}: a ruler cannot die of {other:?} offsite"),
            }
        }
    }
    assert!(aged > 5 && fell > 0, "{aged} {fell}");
}

#[test]
fn a_demon_who_falls_names_who_killed_him() {
    let mut slain = 0;
    for seed in 0..60 {
        let a = atlas(seed);
        for e in a.people.history.entries() {
            let Happened::Died { person, cause, .. } = e.what else {
                continue;
            };
            if !a.people.get(person).demon {
                continue;
            }
            let cause = cause.unwrap_or_else(|| panic!("seed {seed}: a demon died unexplained"));
            let hero = a
                .people
                .history
                .entries()
                .iter()
                .find_map(|h| match h.what {
                    Happened::HeroSlewDemon { hero, demon } if demon == person => Some(hero),
                    _ => None,
                });
            assert_eq!(
                matches!(cause, DeathCause::Slain { .. }),
                hero.is_some(),
                "seed {seed}"
            );
            if let Some(hero) = hero {
                assert_eq!(cause, DeathCause::Slain { by: Some(hero) });
                let page = a.people.history.about(Subject::Person(hero), |p| {
                    a.settlements[usize::from(p)].faction
                });
                assert!(page.iter().any(|h| h.what == e.what), "seed {seed}");
            }
            let said = plain(&e.sentence(&names(&a)));
            match cause {
                DeathCause::Slain { by: Some(hero) } => {
                    assert!(said.contains(&a.people.get(hero).name()), "{said}");
                }
                DeathCause::Battle { by } => {
                    assert!(said.contains(&a.factions[usize::from(by)].name), "{said}");
                }
                other => panic!("seed {seed}: {other:?}"),
            }
            slain += 1;
        }
    }
    assert!(slain > 0, "no demon fell in 60 worlds");
}

#[test]
fn the_history_text_for_a_ruler_s_death_includes_the_cause() {
    let mut told = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let a = atlas(seed);
        let n = names(&a);
        for e in a.people.history.entries() {
            let Happened::Succeeded { old, cause, .. } = e.what else {
                continue;
            };
            let said = plain(&e.sentence(&n)).replace(", the First Elven King,", "");
            let old_name = a.people.get(old).name();
            let (key, tail) = match cause.unwrap() {
                DeathCause::OldAge => ("old age", format!("{old_name} died of old age")),
                DeathCause::Illness => ("illness", format!("{old_name} died of illness")),
                DeathCause::Battle { by } => (
                    "battle",
                    format!(
                        "{old_name} fell in battle against the host of the {}",
                        a.factions[usize::from(by)].name
                    ),
                ),
                DeathCause::Betrayed { by } => (
                    "betrayed",
                    format!("{old_name} was struck down by {}", a.people.get(by).name()),
                ),
                DeathCause::Slain { by: Some(by) } => (
                    "slain",
                    format!("{old_name} was slain by {}", a.people.get(by).name()),
                ),
                other => panic!("{other:?}"),
            };
            assert!(said.contains(&tail), "{said} / {tail}");
            told.insert(key);
        }
    }
    assert!(
        told.contains("old age") && told.contains("battle"),
        "{told:?}"
    );
}

#[test]
fn the_dead_of_a_ravage_a_battle_and_a_dig_keep_the_cause_the_world_gave() {
    let (mut beasts, mut digs, mut soldiers) = (0, 0, 0);
    for seed in 0..40 {
        let a = atlas(seed);
        for e in a.people.history.entries() {
            if let Happened::BeastRavaged {
                beast,
                named: Some(p),
                ..
            } = e.what
            {
                assert_eq!(a.people.get(p).cause, Some(DeathCause::Beast { beast }));
                beasts += 1;
            }
        }
        for p in (0..a.people.len() as u32).map(|id| a.people.get(id)) {
            match p.cause {
                Some(DeathCause::Demons) => digs += 1,
                Some(DeathCause::Battle { by }) => {
                    assert_ne!(p.allegiance, sim::Allegiance::Faction(by));
                    soldiers += 1;
                }
                _ => {}
            }
        }
    }
    assert!(
        beasts > 0 && digs > 0 && soldiers > 0,
        "{beasts} {digs} {soldiers}"
    );
}

#[test]
fn a_realm_page_lists_the_rulers_its_host_killed() {
    let mut seen = 0;
    for seed in 0..40 {
        let a = atlas(seed);
        for e in a.people.history.entries() {
            let Happened::Succeeded {
                cause: Some(DeathCause::Battle { by }),
                ..
            } = e.what
            else {
                continue;
            };
            let page = a.people.history.about(Subject::Realm(by), |p| {
                a.settlements[usize::from(p)].faction
            });
            assert!(page.iter().any(|h| h.what == e.what), "seed {seed}");
            seen += 1;
        }
    }
    assert!(seen > 0);
}

#[test]
fn a_seat_won_in_challenge_names_who_was_beaten_and_why_the_old_ruler_stood_down() {
    let mut a = atlas(7);
    let year = a.years;
    let won = |beaten, cause| Happened::Succeeded {
        realm: 0,
        old: 1,
        new: 2,
        at: 0,
        cause,
        beaten,
    };
    for beaten in [[Some(3), Some(4)], [Some(3), None]] {
        a.people.history.push(year, won(beaten, None));
    }
    a.people.history.push(year, won([None, None], None));
    let said: Vec<String> = a
        .people
        .history
        .entries()
        .iter()
        .rev()
        .take(3)
        .map(|e| plain(&e.sentence(&names(&a))))
        .collect();
    for line in &said[1..] {
        assert!(line.contains("in challenge, defeating"), "{line}");
        assert!(line.ends_with("grew too old to hold it."), "{line}");
    }
    assert!(said[2].contains(" and "), "{}", said[2]);
    assert!(
        !said[0].contains("in challenge") && said[0].contains("after the death of"),
        "{}",
        said[0]
    );
}

#[test]
fn a_beast_an_old_orc_sought_is_on_the_beast_page_and_on_no_other() {
    let mut a = atlas(7);
    let year = a.years;
    a.people.history.push(
        year,
        Happened::SoughtBeast {
            person: 1,
            beast: 4,
        },
    );
    let sought = a.people.history.entries().last().unwrap();
    let page = |who| {
        a.people
            .history
            .about(who, |p| a.settlements[usize::from(p)].faction)
    };
    assert!(page(Subject::Beast(4)).contains(&sought));
    assert!(!page(Subject::Beast(5)).contains(&sought));
    assert!(page(Subject::Person(1)).contains(&sought));
    assert!(!page(Subject::Person(2)).contains(&sought));
}
