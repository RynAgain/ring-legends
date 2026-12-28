//! Milestone-gate checks for M5 tail, M6 and M7.
use sim::{Atlas, Home, SIEGE_MIN_ADULTS};

#[test]
fn some_town_can_field_a_siege_army_in_most_worlds() {
    let mut reaching = 0;
    let mut best = 0;
    for seed in 1..=20u64 {
        let a = Atlas::generate(seed, 65);
        let most = (0..a.settlements.len() as u16)
            .map(|t| a.people.adults_at(Home::Town(t)).len())
            .max()
            .unwrap();
        best = best.max(most);
        if most >= SIEGE_MIN_ADULTS {
            reaching += 1;
        }
    }
    assert!(
        reaching >= 10,
        "no town reaches {SIEGE_MIN_ADULTS} adults; best {best}"
    );
}

mod mission {
    use sim::{
        ATLAS_SIZES, Atlas, CHUNK, Command, Event, Home, Map, MissionKind, Pos, Rng, World,
        WorldMap, material,
    };

    const SURFACE: i32 = 10;

    fn site(a: &Atlas) -> (u32, u32) {
        let town = &a.settlements[0];
        (0..a.size)
            .flat_map(|y| (0..a.size).map(move |x| (x, y)))
            .filter(|&(x, y)| a.can_settle(x, y))
            .find(|&s| {
                WorldMap::new(a, s)
                    .travel_days((town.x, town.y), s)
                    .is_some_and(|d| (3..8).contains(&d))
            })
            .expect("a site")
    }

    fn colony(a: &Atlas) -> World {
        let mut w = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
        w.set_migration(false);
        w.set_world_map(WorldMap::new(a, site(a)));
        w.set_people(a.people.clone());
        let people = a.people.adults_at(Home::Town(1));
        for (i, &person) in people.iter().take(8).enumerate() {
            w.submit(Command::SpawnPerson {
                at: Pos::new(CHUNK / 2 + i as i32, CHUNK / 2, SURFACE),
                person,
            });
        }
        for m in [material::FOOD, material::DRINK] {
            w.submit(Command::AddGoods {
                at: Pos::new(CHUNK / 2, CHUNK / 2 + 3, SURFACE),
                material: m,
                amount: 5000,
            });
        }
        w.submit(Command::PauseThreats { on: true });
        w.step();
        w
    }

    /// The goods a raid brings back, counted where they land.
    fn plunder(w: &World) -> u32 {
        w.stock(material::CLOTH) + w.stock(material::METAL)
    }

    #[test]
    fn a_won_raid_brings_its_loot_home_even_with_no_depot() {
        for seed in 1..=24u64 {
            let a = Atlas::generate(seed, ATLAS_SIZES[0]);
            if a.people.adults_at(Home::Town(1)).len() < 8 {
                continue;
            }
            let mut w = colony(&a);
            w.submit(Command::AddSquad);
            w.apply_pending();
            let ids: Vec<_> = w.citizens().iter().map(|(id, _)| id).take(4).collect();
            for citizen in ids {
                w.submit(Command::JoinSquad { squad: 0, citizen });
            }
            w.step();
            let Some(town) = (0..a.settlements.len() as u16)
                .filter(|&t| w.mission_blocked(0, t, MissionKind::Raid).is_none())
                .filter(|&t| !a.people.adults_at(Home::Town(t)).is_empty())
                .min_by_key(|&t| a.people.adults_at(Home::Town(t)).len())
            else {
                continue;
            };
            let before = plunder(&w);
            w.submit(Command::SendMission {
                squad: 0,
                town,
                kind: MissionKind::Raid,
            });
            for _ in 0..(40 * sim::DAY_TICKS) {
                w.step();
                let back = w
                    .events()
                    .iter()
                    .any(|e| matches!(e, Event::MissionReturned { won: true, .. }));
                if back {
                    assert!(
                        plunder(&w) > before,
                        "the loot came home with no depot (seed {seed})"
                    );
                    return;
                }
            }
        }
        panic!("no raid was won in 24 worlds");
    }

    #[test]
    fn a_won_rescue_brings_the_captive_home_in_the_party() {
        for seed in 1..=24u64 {
            let a = Atlas::generate(seed, ATLAS_SIZES[0]);
            if a.people.adults_at(Home::Town(1)).len() < 8 {
                continue;
            }
            let mut w = colony(&a);
            w.submit(Command::AddSquad);
            w.apply_pending();
            let ids: Vec<_> = w.citizens().iter().map(|(id, _)| id).take(6).collect();
            for citizen in ids {
                w.submit(Command::JoinSquad { squad: 0, citizen });
            }
            w.step();
            // A squad of six beats only a small town; the smallest with
            // anyone in it, as in the raid test.
            let Some(town) = (0..a.settlements.len() as u16)
                .filter(|&t| w.mission_blocked(0, t, MissionKind::Raid).is_none())
                .filter(|&t| !a.people.adults_at(Home::Town(t)).is_empty())
                .min_by_key(|&t| a.people.adults_at(Home::Town(t)).len())
            else {
                continue;
            };
            assert_eq!(
                w.mission_blocked(0, town, MissionKind::Rescue),
                Some("Holds no captive")
            );
            let year = a.years;
            let Some(captive) = (0..a.people.len() as sim::PersonId).find(|&p| {
                let person = a.people.get(p);
                person.alive() && person.stage(year) == sim::LifeStage::Child
            }) else {
                continue;
            };
            w.kidnap_for_tests(captive, town);
            assert_eq!(w.mission_blocked(0, town, MissionKind::Rescue), None);
            let before = w.citizens().len();
            w.submit(Command::SendMission {
                squad: 0,
                town,
                kind: MissionKind::Rescue,
            });
            for _ in 0..(40 * sim::DAY_TICKS) {
                w.step();
                let back = w.events().iter().find_map(|e| match e {
                    Event::MissionReturned { won, kind, .. } => Some((*won, *kind)),
                    _ => None,
                });
                let Some((won, kind)) = back else { continue };
                assert_eq!(kind, MissionKind::Rescue);
                if !won {
                    break;
                }
                assert!(
                    w.kidnapped().iter().all(|c| c.person != captive),
                    "the captive is no longer held (seed {seed})"
                );
                assert!(
                    w.citizens().iter().any(|(_, c)| c.person == Some(captive)),
                    "the rescued captive walks in with the party (seed {seed})"
                );
                assert!(w.citizens().len() > before - 6);
                return;
            }
        }
        panic!("no rescue was won in 24 worlds");
    }
}

mod knowledge {
    use sim::{ATLAS_SIZES, Atlas, Book, Drift, Folk, Knowledge, Known, Medium, Names, Subject};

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

    fn book(contents: Vec<Knowledge>, drift: Vec<Drift>) -> Book {
        Book {
            title: "Notes".into(),
            author: None,
            medium: Medium::Scroll,
            language: Folk::Men,
            contents,
            destroyed: false,
            copy_of: None,
            drift,
            taught_level: 0,
        }
    }

    #[test]
    fn a_map_entry_opens_its_town_to_the_reader() {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let n = names(&a);
        let mut known = Known::of_unread(&n);
        let town = (0..a.settlements.len() as u16)
            .find(|&t| !known.place(t))
            .expect("an unheard town");
        known.learn_from_book(&n, 0, &book(vec![Knowledge::Map(town)], vec![]));
        assert!(known.place(town));
        assert_eq!(known.learned_from_books, vec![(0, Knowledge::Map(town))]);
    }

    #[test]
    fn a_copyists_slip_teaches_the_name_shown_not_the_true_one() {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let n = names(&a);
        let base = Known::of_unread(&n);
        let found = a
            .people
            .history
            .entries()
            .iter()
            .enumerate()
            .find_map(|(i, e)| {
                let p = e.what.subjects().into_iter().find_map(|s| match s {
                    Subject::Person(p) if !base.person(p) => Some(p),
                    _ => None,
                })?;
                let q = (0..a.people.len() as u32).find(|&q| q != p && !base.person(q))?;
                Some((i, p, q))
            });
        let (entry, p, q) = found.expect("an entry naming someone unheard of");
        let slip = Drift {
            entry: 0,
            original: Subject::Person(p),
            shown: Subject::Person(q),
        };
        let mut known = Known::of_unread(&n);
        known.learn_from_book(
            &n,
            0,
            &book(vec![Knowledge::History(entry as u32)], vec![slip]),
        );
        assert!(known.person(q), "the shown name is learned");
        assert!(!known.person(p), "the true name is not");
    }
}
