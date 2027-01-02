use sim::{ATLAS_SIZES, Atlas, Happened, Method, Motive, Names, plain};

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

/// Whether `realm` was at war with `other` (or anyone, if none) in `year`,
/// read back from the declarations and peaces of the history.
fn at_war(a: &Atlas, year: i32, realm: u16, other: Option<u16>) -> bool {
    let mut open: Vec<(u16, u16)> = Vec::new();
    for e in a
        .people
        .history
        .entries()
        .iter()
        .take_while(|e| e.year <= year)
    {
        match e.what {
            Happened::WarDeclared { realm: x, against }
            | Happened::WarFor {
                realm: x, against, ..
            } => open.push((x, against)),
            Happened::PeaceMade { a, b } | Happened::PeaceOver { a, b, .. } => {
                open.retain(|&(x, y)| !((x == a && y == b) || (x == b && y == a)));
            }
            _ => {}
        }
    }
    open.iter().any(|&(x, y)| match other {
        Some(o) => (x == realm && y == o) || (y == realm && x == o),
        None => x == realm || y == realm,
    })
}

#[test]
fn every_betrayal_tells_a_true_motive_and_method_in_its_text() {
    let (mut total, mut seen) = (0, std::collections::HashSet::new());
    for seed in 0..300 {
        let a = Atlas::generate(seed, ATLAS_SIZES[0]);
        let es = a.people.history.entries();
        for (i, e) in es.iter().enumerate() {
            let Happened::Betrayal {
                realm,
                traitor,
                victim,
                motive,
                method,
            } = e.what
            else {
                continue;
            };
            total += 1;
            let text = plain(&e.sentence(&names(&a)));
            let after = &es[..i];
            let have = |s: &str| text.contains(s);
            assert!(have(&a.people.get(traitor).name()), "{text}");
            assert!(have(&a.people.get(victim).name()), "{text}");
            match motive {
                Motive::Ambition => assert!(have("coveted the seat"), "{text}"),
                Motive::Heir => assert!(have("named heir"), "{text}"),
                Motive::PassedOver { old } => {
                    assert!(have(&a.people.get(old).name()) && have("followed on the seat"));
                    assert!(after.iter().any(|x| matches!(x.what,
                        Happened::Succeeded { realm: r, old: o, new, .. }
                            if r == realm && o == old && new == victim)));
                }
                Motive::Avenging => assert!(have("kin lost in the wars"), "{text}"),
                Motive::LostBattle { at } => {
                    assert!(have("the defeat at"), "{text}");
                    assert!(after.iter().any(|x| e.year - x.year <= 10
                        && matches!(x.what, Happened::Battle { attacker, defender, won, .. }
                            if (!won && attacker == at) || (won && defender == at))));
                }
                Motive::Bribed { by } => {
                    assert!(have("the gold of the"), "{text}");
                    assert!(at_war(&a, e.year, realm, Some(by)), "{text}");
                }
            }
            match method {
                Method::Poison => assert!(have("poison at a feast"), "{text}"),
                Method::Knife => assert!(have("knife in the night"), "{text}"),
                Method::Revolt { from } => {
                    assert!(have("open revolt"), "{text}");
                    assert_eq!(a.settlements[usize::from(from)].faction, realm);
                }
                Method::Camp => {
                    assert!(have("in the camp"), "{text}");
                    assert!(at_war(&a, e.year, realm, None), "{text}");
                }
            }
            seen.insert(std::mem::discriminant(&motive));
        }
    }
    assert!(total >= 8, "{total} betrayals");
    assert!(
        seen.len() >= 3,
        "{} distinct motives in {total}",
        seen.len()
    );
}

fn said(a: &Atlas, motive: Motive, method: Method, traitor: u32, victim: u32) -> String {
    let mut h = sim::History::default();
    h.push(
        7,
        Happened::Betrayal {
            realm: 0,
            traitor,
            victim,
            motive,
            method,
        },
    );
    plain(&h.entries()[0].sentence(&names(a)))
}

#[test]
fn each_motive_and_method_reads_as_its_own_account() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let (t, v, o) = (10, 11, 12);
    let n = |p: u32| a.people.get(p).name();
    let he = if a.people.get(t).sex == sim::Sex::Male {
        "He"
    } else {
        "She"
    };
    let realm = &a.factions[0].name;
    let head = format!(
        "Year 7: {} betrayed and slew {}, ruler of the {realm}",
        n(t),
        n(v)
    );
    let place = &a.settlements[2].name;
    let enemy = &a.factions[1].name;
    let by = |method| said(&a, Motive::Ambition, method, t, v);
    assert_eq!(
        by(Method::Poison),
        format!("{head}, with poison at a feast. {he} coveted the seat.")
    );
    assert_eq!(
        by(Method::Knife),
        format!("{head}, with a knife in the night. {he} coveted the seat.")
    );
    assert_eq!(
        by(Method::Revolt { from: 2 }),
        format!("{head}, in open revolt with the people of {place}. {he} coveted the seat.")
    );
    assert_eq!(
        by(Method::Camp),
        format!("{head}, in the camp in the midst of the war. {he} coveted the seat.")
    );
    let because = |motive| said(&a, motive, Method::Knife, t, v);
    let tail = format!("{head}, with a knife in the night.");
    assert_eq!(
        because(Motive::Heir),
        format!("{tail} {he} was the named heir and would not wait for the seat.")
    );
    assert_eq!(
        because(Motive::PassedOver { old: o }),
        format!(
            "{tail} {he} was kin of {}, whom the ruler had followed on the seat, and never forgave it.",
            n(o)
        )
    );
    assert_eq!(
        because(Motive::Avenging),
        format!("{tail} {he} held the ruler to blame for kin lost in the wars.")
    );
    assert_eq!(
        because(Motive::LostBattle { at: 2 }),
        format!("{tail} {he} blamed the ruler for the defeat at {place}.")
    );
    assert_eq!(
        because(Motive::Bribed { by: 1 }),
        format!(
            "{tail} {he} was said to have taken the gold of the {enemy}, then at war with the realm."
        )
    );
}

#[test]
fn a_traitor_who_is_kin_to_the_victim_is_said_to_be() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let child = (0..a.people.len() as u32)
        .find(|&p| a.people.get(p).father.is_some())
        .expect("a child");
    let father = a.people.get(child).father.unwrap();
    let text = said(&a, Motive::Ambition, Method::Knife, child, father);
    let his = if a.people.get(child).sex == sim::Sex::Male {
        "his"
    } else {
        "her"
    };
    let name = a.people.get(child).name();
    assert!(
        text.starts_with(&format!("Year 7: {name} , {his} father, betrayed and slew"))
            || text.starts_with(&format!("Year 7: {name}, {his} father, betrayed and slew")),
        "{text}"
    );
}

#[test]
fn a_betrayal_links_every_person_realm_and_place_it_names() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let mut h = sim::History::default();
    h.push(
        7,
        Happened::Betrayal {
            realm: 0,
            traitor: 10,
            victim: 11,
            motive: Motive::PassedOver { old: 12 },
            method: Method::Revolt { from: 2 },
        },
    );
    let linked: Vec<sim::Subject> = h.entries()[0]
        .sentence(&names(&a))
        .into_iter()
        .filter_map(|s| s.link)
        .collect();
    use sim::Subject::{Person, Place, Realm};
    for s in [Realm(0), Person(10), Person(11), Person(12), Place(2)] {
        assert!(linked.contains(&s), "{s:?}");
    }
    for s in [Realm(0), Person(10), Person(11), Person(12), Place(2)] {
        assert!(h.entries()[0].what.subjects().contains(&s), "{s:?}");
        assert_eq!(h.about(s, |_| 9).len(), 1, "{s:?}");
    }
    for s in [Realm(1), Person(13), Place(3)] {
        assert!(h.about(s, |_| 9).is_empty(), "{s:?}");
    }
    let touch = |motive, method| {
        let mut h = sim::History::default();
        h.push(
            7,
            Happened::Betrayal {
                realm: 0,
                traitor: 10,
                victim: 11,
                motive,
                method,
            },
        );
        (
            h.about(Realm(1), |_| 9).len() == 1,
            h.about(Place(2), |_| 9).len() == 1,
            h.about(Person(12), |_| 9).len() == 1,
            h.entries()[0].what.subjects().len(),
        )
    };
    assert_eq!(
        touch(Motive::Bribed { by: 1 }, Method::Knife),
        (true, false, false, 4)
    );
    assert_eq!(
        touch(Motive::LostBattle { at: 2 }, Method::Knife),
        (false, true, false, 4)
    );
    assert_eq!(
        touch(Motive::PassedOver { old: 12 }, Method::Camp),
        (false, false, true, 4)
    );
    assert_eq!(
        touch(Motive::Heir, Method::Revolt { from: 2 }),
        (false, true, false, 4)
    );
    assert_eq!(
        touch(Motive::Avenging, Method::Poison),
        (false, false, false, 3)
    );
}
