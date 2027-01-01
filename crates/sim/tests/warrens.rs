use sim::{
    ATLAS_SIZES, Atlas, Biome, DAY_TICKS, FAME_WEALTH, FORGET_YEARS, Folk, Home, MAX_WARRENS,
    SettlementKind, SuccessionLaw, WARREN_SPACING, WARREN_STANDING, WORD_SLOWNESS, WorldMap,
    YEAR_TICKS,
};

fn worlds() -> Vec<Atlas> {
    (0..6).map(|s| Atlas::generate(s, ATLAS_SIZES[0])).collect()
}

fn warrens(a: &Atlas) -> Vec<(usize, &sim::Settlement)> {
    a.settlements
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == SettlementKind::Warren)
        .collect()
}

/// Towns that dug too deep and are warrens now.
fn dug(a: &Atlas) -> Vec<u16> {
    (a.people.history.entries().iter())
        .filter_map(|e| match e.what {
            sim::Happened::DugTooDeep { place, .. } => Some(place),
            _ => None,
        })
        .collect()
}

#[test]
fn warrens_stand_under_hills_and_mountains_apart_from_each_other_and_towns() {
    let mut found = 0;
    for a in worlds() {
        let dug = dug(&a);
        let ws: Vec<_> = (warrens(&a).into_iter())
            .filter(|(i, _)| !dug.contains(&(*i as u16)))
            .collect();
        assert!(ws.len() <= MAX_WARRENS);
        found += ws.len();
        for (i, (_, w)) in ws.iter().enumerate() {
            assert!(matches!(
                a.get(w.x, w.y).biome,
                Biome::Hills | Biome::Mountains
            ));
            assert!(!w.name.is_empty() && w.name.is_ascii());
            for (_, v) in &ws[i + 1..] {
                assert!(w.x.abs_diff(v.x).max(w.y.abs_diff(v.y)) > WARREN_SPACING);
            }
            for t in a
                .settlements
                .iter()
                .filter(|t| t.kind == SettlementKind::Town)
            {
                assert_ne!((t.x, t.y), (w.x, w.y));
            }
        }
        assert_eq!(
            warrens(&a).len(),
            warrens(&Atlas::generate(a.seed, a.size)).len()
        );
    }
    assert!(found >= 6, "{found}");
    let big = Atlas::generate(1, ATLAS_SIZES[1]);
    assert!(warrens(&big).len() > warrens(&Atlas::generate(1, ATLAS_SIZES[0])).len());
}

#[test]
fn towns_come_before_warrens_and_goblin_factions_hold_only_warrens() {
    for a in worlds() {
        let dug = dug(&a);
        let first = (0..a.settlements.len())
            .position(|i| {
                a.settlements[i].kind == SettlementKind::Warren && !dug.contains(&(i as u16))
            })
            .unwrap();
        // Towns and camps founded during history are added after the warrens.
        let initial = a
            .people
            .history
            .entries()
            .iter()
            .filter(|e| e.year == 0 && matches!(e.what, sim::Happened::Settled { .. }))
            .count();
        assert!(
            a.settlements[first..initial]
                .iter()
                .all(|s| s.kind == SettlementKind::Warren)
        );
        assert!(
            (initial..a.settlements.len())
                .all(|i| a.settlements[i].kind != SettlementKind::Warren
                    || dug.contains(&(i as u16)))
        );
        for (f, faction) in a.factions.iter().enumerate() {
            assert!(!faction.towns.is_empty());
            for &t in &faction.towns {
                let s = &a.settlements[usize::from(t)];
                assert_eq!(usize::from(s.faction), f);
                assert_eq!(s.kind.is_goblin(), faction.is_warren());
            }
            if faction.is_warren() {
                assert!(faction.name.starts_with("Warrens of "));
                assert_eq!(faction.folk, Folk::Goblin);
            }
        }
    }
}

#[test]
fn goblins_live_only_in_warrens_and_breed_there() {
    let mut lived = 0;
    for a in worlds() {
        let mut born_in_warren = 0;
        for id in a.people.living() {
            let p = a.people.get(id);
            let Home::Town(t) = p.home else {
                panic!("{p:?}")
            };
            let in_warren = a.settlements[usize::from(t)].kind.is_goblin();
            assert_eq!(p.folk == Folk::Goblin, in_warren, "{}", p.name());
            if in_warren && !p.genesis() {
                born_in_warren += 1;
            }
        }
        // A warren whose line has died out, but for a demon, stands empty.
        let lives = |f: u16| {
            (a.people.living().into_iter()).any(|id| {
                let p = a.people.get(id);
                !p.demon && p.warren == Some(f)
            })
        };
        let ws: Vec<_> = (warrens(&a).into_iter())
            .filter(|(_, w)| lives(w.faction))
            .collect();
        let full = ws
            .iter()
            .filter(|(t, _)| a.people.living_at(Home::Town(*t as u16)) >= 10)
            .count();
        // A lone warren may be a small one.
        assert!(
            ws.len() < 2 || full * 4 >= ws.len(),
            "{full} of {}",
            ws.len()
        );
        let floor = if ws.len() < 2 { 0 } else { 10 };
        assert!(ws.is_empty() || born_in_warren > floor, "{born_in_warren}");
        lived += usize::from(!ws.is_empty());
    }
    assert!(lived >= 4, "goblins live on in only {lived} worlds");
}

#[test]
fn warren_factions_start_hostile_and_hold_their_grudge() {
    for a in worlds() {
        let mut map = WorldMap::new(&a, (0, 0));
        for (f, faction) in a.factions.iter().enumerate() {
            if faction.is_warren() {
                assert_eq!(map.standing[f], WARREN_STANDING);
                assert!(map.hostile(f as u16));
                for g in 0..a.factions.iter().take_while(|g| !g.is_warren()).count() {
                    assert!(a.relations.get(f as u16, g as u16) <= -51);
                }
            } else {
                assert!(!map.hostile(f as u16));
            }
        }
        let before = map.standing.clone();
        map.drift();
        let warren = a.factions.iter().position(|f| f.is_warren()).unwrap();
        assert_eq!(map.standing[warren], before[warren]);
        let (t, _) = warrens(&a)[0];
        map.welcome([Home::Town(t as u16)]);
        assert_eq!(map.standing, before);
    }
}

fn famous_map() -> (Atlas, WorldMap) {
    let a = Atlas::generate(3, ATLAS_SIZES[1]);
    let site = (a.settlements[0].x, a.settlements[0].y);
    let map = WorldMap::new(&a, site);
    (a, map)
}

#[test]
fn word_reaches_near_settlements_before_far_ones() {
    let (_, mut map) = famous_map();
    let mut order: Vec<(u32, usize)> = map
        .days_away
        .iter()
        .enumerate()
        .filter_map(|(i, d)| Some((((*d)?), i)))
        .collect();
    order.sort();
    let (near, far) = (order[0], *order.last().unwrap());
    assert!(far.0 > near.0 + 2, "{near:?} {far:?}");
    let mut heard_at = vec![None; map.settlements.len()];
    for day in 0..(far.0 as u64 * 4) {
        let tick = 1000 + day * DAY_TICKS;
        map.spread_word(tick, FAME_WEALTH);
        for (i, at) in heard_at.iter_mut().enumerate() {
            if at.is_none() && map.knows_of_colony(i as u16) {
                *at = Some(day);
            }
        }
    }
    for &(d, i) in &order {
        assert_eq!(
            heard_at[i],
            Some(u64::from(d * WORD_SLOWNESS)),
            "settlement {i}"
        );
    }
    for (i, d) in map.days_away.iter().enumerate() {
        assert_eq!(d.is_some(), map.knows_of_colony(i as u16));
    }
}

#[test]
fn a_poor_colony_is_not_spoken_of_and_word_fades_after_five_years() {
    let (_, mut map) = famous_map();
    for day in 0..400 {
        map.spread_word(day * DAY_TICKS, FAME_WEALTH - 1);
    }
    assert!(map.heard.iter().all(Option::is_none));
    assert_eq!(map.famous_since, None);
    let t0 = 10_000;
    for day in 0..400 {
        map.spread_word(t0 + day * DAY_TICKS, FAME_WEALTH);
    }
    let last = t0 + 399 * DAY_TICKS;
    assert!(map.heard.iter().any(Option::is_some));
    map.spread_word(last + FORGET_YEARS * YEAR_TICKS - 1, 0);
    assert!(map.heard.iter().any(Option::is_some), "not yet forgotten");
    map.spread_word(last + FORGET_YEARS * YEAR_TICKS, 0);
    assert!(
        map.heard.iter().all(Option::is_none),
        "forgotten on the day"
    );
    assert!(!map.knows_of_colony(0));
}

#[test]
fn hostile_settlements_that_know_are_listed_nearest_first() {
    let (a, mut map) = famous_map();
    assert!(map.hostile_who_know().is_empty());
    for day in 0..4000 {
        map.spread_word(day * DAY_TICKS, FAME_WEALTH);
    }
    let list = map.hostile_who_know();
    assert!(!list.is_empty());
    for &t in &list {
        assert!(a.settlements[usize::from(t)].kind.is_goblin());
    }
    let days: Vec<_> = list
        .iter()
        .map(|&t| map.days_away[usize::from(t)])
        .collect();
    assert!(days.windows(2).all(|w| w[0] <= w[1]));
    let reachable = (0..a.settlements.len())
        .filter(|&t| a.settlements[t].kind.is_goblin() && map.days_away[t].is_some())
        .count();
    assert_eq!(list.len(), reachable);
}

#[test]
fn a_rich_colony_becomes_known_as_the_world_clock_runs() {
    use sim::{CHUNK, Command, Map, Pos, Rng, SEASON_TICKS, World, material};
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let site = (a.settlements[0].x, a.settlements[0].y);
    let mut world = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    world.set_migration(false);
    let mut wm = WorldMap::new(&a, site);
    wm.standing.iter_mut().for_each(|s| *s = 0);
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    world.submit(Command::SpawnPerson {
        at: Pos::new(CHUNK / 2, CHUNK / 2, 10),
        person: a.people.adults_at(Home::Town(1))[0],
    });
    for m in [material::FOOD, material::DRINK, material::GOLD] {
        world.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2 + 2, CHUNK / 2, 10),
            material: m,
            amount: 2000,
        });
    }
    let hash = world.state_hash();
    for _ in 0..SEASON_TICKS * 2 {
        world.step();
    }
    let map = world.world_map();
    assert!(map.famous_since.is_some());
    assert!(map.heard.iter().any(Option::is_some));
    assert_ne!(world.state_hash(), hash);
    let back = World::load_bytes(&world.save_bytes()).unwrap();
    assert_eq!(back.world_map().heard, map.heard);
    assert_eq!(back.state_hash(), world.state_hash());
}

/// A warren faction whose demon still lives (hunts may have slain others).
fn demon_warren(a: &Atlas) -> usize {
    a.factions
        .iter()
        .position(|f| {
            f.is_warren()
                && a.people.get(f.ruler.unwrap()).demon
                && !adults_of(a, f.towns[0], f.ruler.unwrap()).is_empty()
        })
        .expect("a warren whose demon lives and whose seat has adults")
}

/// The first small world with such a warren.
fn demon_world() -> Atlas {
    (0..40)
        .map(|s| Atlas::generate(s, ATLAS_SIZES[0]))
        .find(|a| {
            a.factions.iter().any(|f| {
                f.is_warren()
                    && a.people.get(f.ruler.unwrap()).demon
                    && !adults_of(a, f.towns[0], f.ruler.unwrap()).is_empty()
            })
        })
        .expect("a world with a living demon and goblins at its seat")
}

fn ruled_world(a: &Atlas) -> sim::World {
    use sim::{Map, Rng, World};
    let mut world = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    world.set_migration(false);
    world.set_world_map(WorldMap::new(a, (0, 0)));
    world.set_people(a.people.clone());
    world
}

#[test]
fn every_faction_has_a_living_adult_ruler_of_its_seat_or_a_demon() {
    for a in worlds() {
        for (f, faction) in a.factions.iter().enumerate() {
            let ruler = a.people.get(faction.ruler.expect("a ruler"));
            let anyone = (a.people.living().into_iter())
                .any(|id| a.people.get(id).allegiance == sim::Allegiance::Faction(f as u16));
            if faction.is_warren() && !anyone {
                // A stilled warren whose line died out keeps its last ruler.
                assert!(a.people.stilled.contains(&(f as u16)));
                continue;
            }
            assert!(ruler.alive());
            assert_eq!(ruler.home, Home::Town(faction.towns[0]));
            assert_eq!(ruler.allegiance, sim::Allegiance::Faction(f as u16));
            if faction.is_warren() {
                assert_eq!(ruler.demon, !a.people.stilled.contains(&(f as u16)));
            } else {
                assert!(!ruler.demon);
            }
            if !faction.is_warren() {
                assert!(ruler.age(a.people.year) >= ruler.folk.adult_age());
            }
        }
        assert_eq!(
            a.people
                .living()
                .iter()
                .filter(|&&id| a.people.get(id).demon)
                .count(),
            a.factions
                .iter()
                .enumerate()
                .filter(|(i, f)| f.is_warren() && !a.people.stilled.contains(&(*i as u16)))
                .count()
        );
    }
}

#[test]
fn demons_are_not_a_folk_of_realms_do_not_age_and_never_pair() {
    let mut checked = 0;
    for a in worlds() {
        assert!(
            a.factions
                .iter()
                .filter(|f| !f.is_warren())
                .all(|f| f.folk != Folk::Goblin)
        );
        let mut reg = a.people.clone();
        let Some(demon) = a
            .factions
            .iter()
            .find(|f| f.is_warren() && a.people.get(f.ruler.unwrap()).demon)
            .map(|f| f.ruler.unwrap())
        else {
            continue;
        };
        checked += 1;
        let mut rng = sim::Rng::new(5);
        for _ in 0..400 {
            reg.pass_year(&mut rng, &[], &[]);
        }
        assert!(reg.get(demon).alive());
        assert_eq!(reg.get(demon).partner, None);
        assert!(reg.get(demon).age(reg.year) > 1000);
    }
    assert!(checked >= 4, "{checked} worlds with a living demon");
}

fn adults_of(a: &Atlas, seat: u16, not: u32) -> Vec<u32> {
    a.people
        .living()
        .into_iter()
        .filter(|&id| {
            let p = a.people.get(id);
            p.home == Home::Town(seat)
                && p.age(a.people.year) >= p.folk.adult_age()
                && !p.demon
                && id != not
        })
        .collect()
}

fn oldest(a: &Atlas, ids: &[u32]) -> u32 {
    *ids.iter()
        .min_by_key(|&&id| (a.people.get(id).born, id))
        .unwrap()
}

/// A world whose faction `f` rules by `law`, with its ruler dead a day.
fn run_law(a: &Atlas, f: usize, law: SuccessionLaw) -> (sim::World, u32, u32) {
    let mut map = WorldMap::new(a, (0, 0));
    map.factions[f].law = law;
    let old = map.factions[f].ruler.unwrap();
    let mut reg = a.people.clone();
    reg.end(old, sim::Gone::Died);
    let mut world = ruled_world(a);
    world.set_world_map(map);
    world.set_people(reg);
    for _ in 0..sim::DAY_TICKS {
        world.step();
    }
    let new = world.world_map().factions[f].ruler.unwrap();
    (world, old, new)
}

#[test]
fn a_dead_ruler_is_replaced_the_same_day_with_an_event() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let (world, old, new) = run_law(&a, 0, SuccessionLaw::EldersChoose);
    assert_ne!(old, new);
    assert!(world.people().get(new).alive());
    assert!(world.events().iter().any(|e| matches!(e,
        sim::Event::RulerSucceeded { faction: 0, old: o, new: n } if *o == old && *n == new)));
}

#[test]
fn bloodline_goes_to_the_eldest_child_then_a_sibling_then_the_oldest_adult() {
    let (mut kids, mut sibs, mut oldest_fallback) = (0, 0, 0);
    for seed in 0..16 {
        let a = Atlas::generate(seed, ATLAS_SIZES[0]);
        for (f, faction) in a
            .factions
            .iter()
            .enumerate()
            .filter(|(_, f)| !f.is_warren())
        {
            let old = faction.ruler.unwrap();
            let seat = faction.towns[0];
            let ours = |c: &u32| {
                let p = a.people.get(*c);
                p.alive()
                    && p.age(a.people.year) >= p.folk.adult_age()
                    && p.allegiance == sim::Allegiance::Faction(f as u16)
            };
            let children: Vec<u32> = a.people.children(old).filter(ours).collect();
            let siblings: Vec<u32> = [a.people.get(old).mother, a.people.get(old).father]
                .into_iter()
                .flatten()
                .flat_map(|p| a.people.children(p))
                .filter(|&c| c != old && ours(&c))
                .collect();
            let mut dead = a.people.clone();
            dead.end(old, sim::Gone::Died);
            let got = dead.heir(SuccessionLaw::Bloodline, old, f as u16, seat, None);
            if !children.is_empty() {
                assert_eq!(got, Some(oldest(&a, &children)));
                kids += 1;
            } else if !siblings.is_empty() {
                assert_eq!(got, Some(oldest(&a, &siblings)));
                sibs += 1;
            } else {
                assert_eq!(got, Some(oldest(&a, &adults_of(&a, seat, old))));
                oldest_fallback += 1;
            }
        }
    }
    assert!(
        kids > 0 && sibs + oldest_fallback > 0,
        "{kids} {sibs} {oldest_fallback}"
    );
}

#[test]
fn elders_choose_the_adult_of_the_seat_with_the_most_skill() {
    for seed in 0..6 {
        let a = Atlas::generate(seed, ATLAS_SIZES[0]);
        let f = 0;
        let seat = a.factions[f].towns[0];
        let old = a.factions[f].ruler.unwrap();
        let skill = |id: u32| {
            sim::Skills::from_years(a.seed, id, a.people.get(id).skill_years(a.people.year)).total()
        };
        let best = adults_of(&a, seat, old)
            .into_iter()
            .map(skill)
            .max()
            .unwrap();
        let mut dead = a.people.clone();
        dead.end(old, sim::Gone::Died);
        let got = dead
            .heir(SuccessionLaw::EldersChoose, old, f as u16, seat, None)
            .unwrap();
        assert_eq!(skill(got), best);
        assert_ne!(got, old);
        assert_eq!(got, a.people.most_skilled(seat, old).unwrap());
    }
}

#[test]
fn a_named_heir_is_named_at_once_and_renamed_the_day_the_heir_dies() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let f = 0;
    let mut map = WorldMap::new(&a, (0, 0));
    map.factions[f].law = SuccessionLaw::NamedHeir;
    let mut world = ruled_world(&a);
    world.set_world_map(map);
    for _ in 0..sim::DAY_TICKS {
        world.step();
    }
    let ruler = world.world_map().factions[f].ruler.unwrap();
    let heir = world.world_map().factions[f]
        .named_heir
        .expect("named on day one");
    assert_ne!(heir, ruler);
    let seat = a.factions[f].towns[0];
    assert_eq!(heir, a.people.most_skilled(seat, ruler).unwrap());
    let mut reg = world.people().clone();
    reg.end(heir, sim::Gone::Died);
    world.set_people(reg);
    for _ in 0..sim::DAY_TICKS {
        world.step();
    }
    let again = world.world_map().factions[f].named_heir.unwrap();
    assert_ne!(again, heir);
    assert!(world.people().get(again).alive());
    assert_eq!(world.world_map().factions[f].ruler, Some(ruler));
    let mut reg = world.people().clone();
    reg.end(ruler, sim::Gone::Died);
    world.set_people(reg);
    for _ in 0..sim::DAY_TICKS {
        world.step();
    }
    assert_eq!(world.world_map().factions[f].ruler, Some(again));
}

#[test]
fn with_nobody_named_the_oldest_adult_of_the_seat_takes_over() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let seat = a.factions[0].towns[0];
    let old = a.factions[0].ruler.unwrap();
    let mut dead = a.people.clone();
    dead.end(old, sim::Gone::Died);
    let got = dead
        .heir(SuccessionLaw::NamedHeir, old, 0, seat, None)
        .unwrap();
    assert_eq!(got, oldest(&a, &adults_of(&a, seat, old)));
}

#[test]
fn the_strongest_is_the_oldest_of_the_realms_folk_at_the_seat_and_goblins_keep_it_after_the_demon()
{
    {
        let a = demon_world();
        let f = demon_warren(&a);
        assert_eq!(a.factions[f].law, SuccessionLaw::Strongest);
        let seat = a.factions[f].towns[0];
        let (world, demon, new) = run_law(&a, f, SuccessionLaw::Strongest);
        let p = world.people().get(new);
        assert!(!p.demon && p.folk == Folk::Goblin && p.alive());
        assert_eq!(p.home, Home::Town(seat));
        assert_eq!(new, oldest(&a, &adults_of(&a, seat, demon)));
        assert_eq!(a.people.get(demon).gone, None);
        assert_eq!(
            world.people().get(demon).gone.map(|g| g.1),
            Some(sim::Gone::Died)
        );
        assert_eq!(world.world_map().factions[f].law, SuccessionLaw::Strongest);
    }
}

#[test]
fn each_people_has_its_usual_law() {
    use SuccessionLaw::*;
    for (folk, law) in [
        (Folk::Men, Bloodline),
        (Folk::Dwarf, EldersChoose),
        (Folk::Elf, NamedHeir),
        (Folk::Orc, Strongest),
        (Folk::Goblin, Strongest),
        (Folk::StagWildblood, EldersChoose),
        (Folk::HareWildblood, EldersChoose),
        (Folk::BoarWildblood, EldersChoose),
    ] {
        assert_eq!(SuccessionLaw::usual(folk), law);
    }
}

#[test]
fn about_one_realm_in_ten_breaks_with_its_peoples_law_and_goblins_never_do() {
    let (mut realms, mut odd) = (0, 0);
    for seed in 0..400 {
        let a = Atlas::generate(seed, ATLAS_SIZES[0]);
        for faction in &a.factions {
            if faction.is_warren() {
                assert_eq!(faction.law, SuccessionLaw::Strongest);
            } else {
                realms += 1;
                odd += usize::from(faction.law != SuccessionLaw::usual(faction.folk));
            }
        }
    }
    let share = odd as f32 / realms as f32;
    assert!((0.05..0.16).contains(&share), "{odd} of {realms}");
}

#[test]
fn a_living_ruler_stays_and_the_ruler_is_in_the_hash() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let mut world = ruled_world(&a);
    let before = world.state_hash();
    for _ in 0..sim::DAY_TICKS * 3 {
        world.step();
    }
    assert!(
        world
            .events()
            .iter()
            .all(|e| !matches!(e, sim::Event::RulerSucceeded { .. }))
    );
    let mut map = world.world_map().clone();
    map.factions[0].ruler = a.factions[1].ruler;
    world.set_world_map(map);
    assert_ne!(world.state_hash(), before);
    let mut map = world.world_map().clone();
    let h = world.state_hash();
    map.first_elven_king = None;
    world.set_world_map(map);
    assert_ne!(world.state_hash(), h);
}

#[test]
fn every_world_with_two_realms_has_an_elf_realm_crowned_the_king_in_year_zero() {
    for seed in 0..300 {
        let a = Atlas::generate(seed, ATLAS_SIZES[0]);
        let first = a
            .factions
            .iter()
            .position(|f| f.folk == Folk::Elf)
            .expect("an elf realm");
        let king = a.first_elven_king.expect("a king");
        let crowned = a
            .people
            .history
            .entries()
            .iter()
            .find_map(|e| match e.what {
                sim::Happened::Crowned { realm, person, .. } if realm as usize == first => {
                    Some((e.year, person))
                }
                _ => None,
            });
        assert_eq!(crowned, Some((0, king)), "seed {seed}");
        let k = a.people.get(king);
        assert_eq!(k.sex, sim::Sex::Male);
        assert_eq!(k.folk, Folk::Elf);
        assert_eq!(k.allegiance, sim::Allegiance::Faction(first as u16));
        assert_eq!(WorldMap::new(&a, (0, 0)).first_elven_king, Some(king));
    }
}

#[test]
fn a_named_heir_takes_power_even_when_not_the_oldest() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let seat = a.factions[0].towns[0];
    let old = a.factions[0].ruler.unwrap();
    let adults = adults_of(&a, seat, old);
    let top = oldest(&a, &adults);
    let named = *adults.iter().find(|&&id| id != top).unwrap();
    let mut dead = a.people.clone();
    dead.end(old, sim::Gone::Died);
    let got = dead.heir(SuccessionLaw::NamedHeir, old, 0, seat, Some(named));
    assert_eq!(got, Some(named));
    dead.end(named, sim::Gone::Died);
    let got = dead.heir(SuccessionLaw::NamedHeir, old, 0, seat, Some(named));
    assert_ne!(got, Some(named));
}

#[test]
fn the_strongest_is_of_the_old_rulers_folk_even_when_another_folk_is_older() {
    let a = demon_world();
    let f = demon_warren(&a);
    let seat = a.factions[f].towns[0];
    let old = a.factions[f].ruler.unwrap();
    let mut reg = a.people.clone();
    reg.end(old, sim::Gone::Died);
    let goblin = oldest(&a, &adults_of(&a, seat, old));
    let stranger = a
        .people
        .living()
        .into_iter()
        .filter(|&id| {
            let p = a.people.get(id);
            p.folk != Folk::Goblin
                && !p.demon
                && p.age(a.people.year) >= p.folk.adult_age()
                && p.born < a.people.get(goblin).born
        })
        .min_by_key(|&id| (a.people.get(id).born, id))
        .expect("an older adult of another folk");
    reg.set_home(stranger, Home::Town(seat));
    let got = reg.heir(SuccessionLaw::Strongest, old, f as u16, seat, None);
    assert_eq!(got, Some(goblin));
}

#[test]
fn the_hash_sees_when_the_colony_became_famous() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let mut world = ruled_world(&a);
    let mut map = world.world_map().clone();
    map.famous_since = Some(5);
    world.set_world_map(map.clone());
    let h = world.state_hash();
    map.famous_since = Some(6);
    world.set_world_map(map);
    assert_ne!(world.state_hash(), h);
}

#[test]
fn only_goblins_not_demons_or_warren_dwellers_are_founders() {
    let mut moved = 0;
    for seed in 0..6 {
        let a = Atlas::generate(seed, ATLAS_SIZES[0]);
        assert!(!a.people.warrens.is_empty());
        let warrens: Vec<u16> = a
            .settlements
            .iter()
            .enumerate()
            .filter(|(_, s)| s.kind.is_goblin())
            .map(|(i, _)| i as u16)
            .collect();
        assert_eq!(a.people.warrens, warrens);
        let all = a.people.party(100_000, &mut sim::Rng::new(seed), &[]);
        assert!(!all.is_empty());
        let mut goblin_elsewhere = false;
        for &id in &all {
            let p = a.people.get(id);
            assert!(!p.demon, "a demon is a founder");
            if let Home::Town(t) = p.home {
                assert!(!warrens.contains(&t), "a warren goblin is a founder");
            }
            goblin_elsewhere |= p.folk == Folk::Goblin;
        }
        assert!(!goblin_elsewhere || all.len() > 1);
        let mut reg = a.people.clone();
        let Some(g) = warrens
            .iter()
            .flat_map(|&w| reg.adults_at(Home::Town(w)))
            .find(|&id| !reg.get(id).demon)
        else {
            continue;
        };
        moved += 1;
        reg.set_home(g, Home::Town(0));
        let all = reg.party(100_000, &mut sim::Rng::new(seed), &[]);
        assert!(all.contains(&g), "a goblin living in a town may found");
        reg.set_home(g, Home::Road);
        assert!(
            reg.party(100_000, &mut sim::Rng::new(seed), &[])
                .contains(&g)
        );
    }
    assert!(moved >= 4, "a warren adult in only {moved} worlds");
}

#[test]
fn goblins_are_generally_disliked_and_nobody_else_is() {
    for folk in [
        Folk::Men,
        Folk::Dwarf,
        Folk::Elf,
        Folk::Orc,
        Folk::StagWildblood,
        Folk::HareWildblood,
        Folk::BoarWildblood,
    ] {
        assert!(!folk.disliked(), "{folk:?}");
    }
    assert!(Folk::Goblin.disliked());
}

#[test]
fn founders_and_migrants_give_a_warren_faction_no_goodwill() {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let mut map = WorldMap::new(&a, (0, 0));
    let before = map.standing.clone();
    let homes: Vec<Home> = a
        .settlements
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == SettlementKind::Warren)
        .map(|(i, _)| Home::Town(i as u16))
        .collect();
    assert!(!homes.is_empty());
    map.welcome(homes.iter().copied().cycle().take(40));
    assert_eq!(map.standing, before);
    for (f, faction) in a.factions.iter().enumerate() {
        if faction.is_warren() {
            assert!(map.hostile(f as u16));
        }
    }
}

type Watched = (Vec<(u16, Vec<u32>)>, Vec<(u16, u16)>);

/// A world with the colony far from the towns, running `seasons` seasons,
/// returning the defector parties that set out (from, members).
fn watch_defectors(
    mut world: sim::World,
    seasons: u64,
    mut each_day: impl FnMut(&mut sim::World),
) -> Watched {
    let mut out = Vec::new();
    let mut settled = Vec::new();
    let mut last_day = u64::MAX;
    for _ in 0..sim::SEASON_TICKS * seasons {
        world.step();
        let day = world.tick() / DAY_TICKS;
        if day != last_day {
            last_day = day;
            each_day(&mut world);
        }
        for e in world.events().to_vec() {
            if let sim::Event::DefectorsSettled { from, town, .. } = e {
                settled.push((from, town));
            }
            if let sim::Event::PartySetOut {
                party,
                purpose: sim::Purpose::Defectors(_),
                from,
                ..
            } = e
                && let Some(p) = world.parties().iter().find(|p| p.id == party)
            {
                out.push((from, p.members.clone()));
            }
        }
    }
    (out, settled)
}

fn full_warren_world(a: &Atlas, f: usize) -> sim::World {
    let mut world = ruled_world(a);
    let mut reg = a.people.clone();
    let seat = a.factions[f].towns[0];
    let adults = reg.adults_at(Home::Town(seat));
    assert!(adults.len() >= 2);
    for &t in &a.factions[f].towns {
        let have = reg.living_at(Home::Town(t));
        let camp = a.settlements[usize::from(t)].kind == SettlementKind::Camp;
        assert!(have > 0 || camp);
    }
    world.set_people(std::mem::take(&mut reg));
    world
}

#[test]
fn no_goblin_defects_while_a_demon_rules_and_some_do_once_it_is_gone() {
    let a = (0..8)
        .map(|s| Atlas::generate(s, ATLAS_SIZES[0]))
        .find(|a| {
            a.factions.iter().any(|fa| {
                fa.is_warren()
                    && a.people.get(fa.ruler.unwrap()).demon
                    && fa
                        .towns
                        .iter()
                        .any(|&t| a.people.living_at(Home::Town(t)) >= 10)
            })
        })
        .expect("a warren with 10 living");
    let f = demon_warren(&a);
    let warren_towns = &a.factions[f].towns;
    let demon = a.factions[f].ruler.unwrap();
    assert!(a.people.get(demon).demon);

    let world = full_warren_world(&a, f);
    let (early, _) = watch_defectors(world, 60, |_| {});
    assert!(
        early.iter().all(|(from, _)| !a
            .people
            .warrens
            .iter()
            .any(|w| w == from && a.settlements[usize::from(*w)].faction == f as u16)),
        "a goblin defected under a demon"
    );

    let mut world = full_warren_world(&a, f);
    let mut reg = world.people().clone();
    reg.end(demon, sim::Gone::Died);
    world.set_people(reg);
    let (late, settled) = watch_defectors(world, 120, |_| {});
    let from_warrens: Vec<_> = late
        .iter()
        .filter(|(from, _)| warren_towns.contains(from))
        .collect();
    assert!(!from_warrens.is_empty(), "no goblin household defected");
    for (_, members) in &from_warrens {
        for &m in members {
            assert!((m as usize) >= a.people.len() || !a.people.get(m).demon);
        }
    }
    for &(from, town) in &settled {
        assert_eq!(a.settlements[usize::from(town)].kind, SettlementKind::Town);
        if warren_towns.contains(&from) {
            assert_ne!(a.settlements[usize::from(town)].faction, f as u16);
        }
    }
    assert!(
        settled.iter().any(|(from, _)| warren_towns.contains(from)),
        "no warren household settled in a town: {settled:?}"
    );
}
