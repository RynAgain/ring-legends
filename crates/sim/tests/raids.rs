use sim::{
    ATLAS_SIZES, Atlas, CHUNK, Command, DAY_TICKS, Event, Gone, Home, Map, Pos, Purpose,
    RAID_ANGER, RAID_MAX, RAID_SHARE, RAID_STANDING, RAID_WARNING_DAYS, Rng, Violation, World,
    WorldMap, material,
};

const SURFACE: i32 = 10;
const HOSTILE: i8 = RAID_STANDING - 30;

fn atlas() -> Atlas {
    Atlas::generate(1, ATLAS_SIZES[0])
}

fn site(a: &Atlas) -> (u32, u32) {
    let town = &a.settlements[0];
    (0..a.size)
        .flat_map(|y| (0..a.size).map(move |x| (x, y)))
        .filter(|&(x, y)| a.can_settle(x, y))
        .find(|&s| {
            let map = WorldMap::new(a, s);
            map.travel_days((town.x, town.y), s)
                .is_some_and(|d| (6..12).contains(&d))
        })
        .expect("a site")
}

/// A colony of `folk` citizens, in a world where every faction stands at
/// `standing` with it.
fn colony(a: &Atlas, standing: i8, folk: usize) -> World {
    let mut world = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
    world.set_migration(false);
    let mut wm = WorldMap::new(a, site(a));
    wm.standing.iter_mut().for_each(|s| *s = standing);
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    let adults = a.people.adults_at(Home::Town(1));
    for (i, &person) in adults.iter().take(folk).enumerate() {
        world.submit(Command::SpawnPerson {
            at: Pos::new(CHUNK / 2 + i as i32, CHUNK / 2, SURFACE),
            person,
        });
    }
    for material in [material::FOOD, material::DRINK] {
        world.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2 + 3, CHUNK / 2 + 3, SURFACE),
            material,
            amount: 3000,
        });
    }
    world.step();
    world
}

#[derive(Default, Debug)]
struct Tally {
    set_out: u32,
    seen: u32,
    arrived: u32,
    arrived_count: u32,
    left: u32,
    left_survivors: u32,
    home: u32,
    home_survivors: u32,
    home_loot: u64,
    slain_raiders: u32,
    raids: Vec<u32>,
}

fn tally(world: &World, t: &mut Tally) {
    for e in world.events() {
        match *e {
            Event::PartySetOut {
                party,
                purpose: Purpose::Raid,
                ..
            } => {
                t.set_out += 1;
                t.raids.push(party);
            }
            Event::RaidSeen { .. } => t.seen += 1,
            Event::RaidArrived { count, .. } => {
                t.arrived += 1;
                t.arrived_count += u32::from(count);
            }
            Event::RaidLeft { survivors, .. } => {
                t.left += 1;
                t.left_survivors += u32::from(survivors);
            }
            // A sneak party home is told with the same event.
            Event::RaidHome {
                party,
                survivors,
                loot,
                ..
            } if t.raids.contains(&party) => {
                t.home += 1;
                t.home_survivors += u32::from(survivors);
                t.home_loot += u64::from(loot);
            }
            Event::RaiderSlain { .. } => t.slain_raiders += 1,
            _ => {}
        }
    }
}

/// A raid that arrives sours its faction, which would bring the next
/// raid sooner; give the standing back so the run sees one raid as the
/// standing drifts, as it did before raids soured it.
fn forgive_arrivals(world: &mut World) {
    let from: Vec<_> = world
        .events()
        .iter()
        .filter_map(|e| match *e {
            Event::RaidArrived { from, .. } => Some(from),
            _ => None,
        })
        .collect();
    for town in from {
        let mut wm = world.world_map().clone();
        let faction = usize::from(wm.settlements[usize::from(town)].faction);
        if !wm.factions[faction].is_warren() {
            wm.standing[faction] += RAID_ANGER;
        }
        world.set_world_map(wm);
    }
}

/// The seasonal roll holds off through the first year and the threat
/// budget with it, so a band is sent by hand before a great beast can end
/// the colony first.
fn send_a_raid(world: &mut World) {
    let towns = world.world_map().settlements.len() as u16;
    let sent = (0..towns).any(|town| world.send_raid_for_tests(town));
    assert!(sent, "some town can raid");
}

/// Runs until one raid has been home, checking invariants as it goes.
fn run_one_raid(world: &mut World) -> Tally {
    let mut t = Tally::default();
    send_a_raid(world);
    tally(world, &mut t);
    for _ in 0..80_000 {
        world.step();
        tally(world, &mut t);
        forgive_arrivals(world);
        if t.set_out >= 1 {
            world.set_threat_budget_for_tests(0);
        }
        if world.tick().is_multiple_of(10) {
            assert_eq!(world.check_invariants(), Ok(()), "tick {}", world.tick());
        }
        if t.home > 0 && world.bands().is_empty() && world.parties().is_empty() {
            break;
        }
    }
    t
}

#[test]
fn only_hostile_reachable_settlements_that_know_of_the_colony_are_raid_sources() {
    let a = atlas();
    let mut hostile = colony(&a, RAID_STANDING, 1);
    let mut unheard = hostile.world_map().clone();
    unheard.heard.iter_mut().for_each(|h| *h = None);
    hostile.set_world_map(unheard);
    assert!(hostile.raid_sources().is_empty(), "nobody has heard of it");
    let mut heard = hostile.world_map().clone();
    heard.heard.iter_mut().for_each(|h| *h = Some(0));
    hostile.set_world_map(heard);
    let sources = hostile.raid_sources();
    assert!(!sources.is_empty());
    for t in sources {
        assert!(hostile.world_map().days_away[usize::from(t)].is_some());
    }
    let mut calm = colony(&a, RAID_STANDING + 1, 1);
    let mut heard = calm.world_map().clone();
    heard.heard.iter_mut().for_each(|h| *h = Some(0));
    calm.set_world_map(heard);
    assert!(calm.raid_sources().is_empty());
}

#[test]
fn a_friendly_world_never_raids() {
    let a = atlas();
    let mut world = colony(&a, 0, 3);
    for _ in 0..60_000 {
        world.step();
        // Warrens are hostile whatever the standing; only realms must stay
        // friendly, so every raid source, party and band is a warren's.
        let wm = world.world_map();
        let warren =
            |t: u16| wm.factions[usize::from(wm.settlements[usize::from(t)].faction)].is_warren();
        assert!(world.raid_sources().into_iter().all(warren));
        assert!(
            wm.parties
                .iter()
                .filter(|p| p.purpose == Purpose::Raid)
                .all(|p| warren(p.from))
        );
        assert!(world.bands().iter().all(|b| warren(b.from)));
    }
}

#[test]
fn a_raid_marches_arrives_fights_and_goes_home_smaller() {
    let a = atlas();
    let mut world = colony(&a, HOSTILE, 8);
    let t = run_one_raid(&mut world);
    assert!(t.set_out >= 1, "{t:?}");
    assert!(t.seen >= 1, "the colony was warned: {t:?}");
    assert!(t.seen <= t.set_out, "warned once a raid: {t:?}");
    assert!(t.arrived >= 1, "{t:?}");
    assert!(t.left >= 1, "{t:?}");
    assert!(t.arrived_count >= 2 && t.arrived_count <= RAID_MAX as u32 * t.arrived);
    assert!(t.left_survivors <= t.arrived_count);
    assert_eq!(t.home_survivors, t.left_survivors, "{t:?}");
    assert_eq!(world.check_invariants(), Ok(()), "no stalled party or band");
}

#[test]
fn raiders_who_fall_die_in_the_register() {
    let a = atlas();
    let mut world = colony(&a, HOSTILE, 8);
    let t = run_one_raid(&mut world);
    let fallen = t.arrived_count - t.left_survivors;
    assert_eq!(t.slain_raiders, fallen, "{t:?}");
    let people = world.people();
    let dead_raiders = (0..people.len() as u32)
        .filter(|&p| matches!(people.get(p).gone, Some((_, Gone::Died))))
        .count() as u32;
    assert!(dead_raiders >= fallen);
}

#[test]
fn loot_comes_home_as_plunder() {
    let a = atlas();
    let mut world = colony(&a, HOSTILE, 8);
    let t = run_one_raid(&mut world);
    let plunder: u64 = (0..world.world_map().settlements.len() as u16)
        .map(|s| world.plunder(s))
        .sum();
    assert_eq!(plunder, t.home_loot, "{t:?}");
}

#[test]
fn a_raid_within_sight_counts_as_under_raid() {
    let a = atlas();
    let mut world = colony(&a, HOSTILE, 8);
    assert!(!world.under_raid());
    send_a_raid(&mut world);
    let mut warned = false;
    for _ in 0..80_000 {
        world.step();
        let near = world.parties().iter().any(|p| {
            p.purpose == Purpose::Raid
                && !p.homeward
                && p.days_to_go(world.world_map()) <= RAID_WARNING_DAYS
        });
        if near || !world.bands().is_empty() {
            assert!(world.under_raid());
            warned = true;
        }
        let far = world
            .parties()
            .iter()
            .filter(|p| p.purpose == Purpose::Raid && !p.homeward)
            .all(|p| p.days_to_go(world.world_map()) > RAID_WARNING_DAYS);
        if world.bands().is_empty() && far {
            assert!(!world.under_raid());
        }
        if warned && world.bands().is_empty() && world.tick().is_multiple_of(DAY_TICKS) {
            break;
        }
    }
    assert!(warned);
}

#[test]
fn the_test_stand_in_still_works() {
    let a = atlas();
    let mut world = colony(&a, 0, 1);
    world.set_raid_for_tests(true);
    assert!(world.under_raid());
    world.set_raid_for_tests(false);
    assert!(!world.under_raid());
}

#[test]
fn the_same_world_raids_the_same_way() {
    let a = atlas();
    let run = || {
        let mut world = colony(&a, HOSTILE, 8);
        for _ in 0..30_000 {
            world.step();
        }
        world.state_hash()
    };
    assert_eq!(run(), run());
}

#[test]
fn a_misplaced_raider_is_a_violation() {
    let v = Violation::RaiderMisplaced {
        at: Pos::new(1, 2, 3),
    };
    assert!(v.to_string().contains("raider"));
    assert!(
        Violation::RaidStalled { party: 4 }
            .to_string()
            .contains("band")
    );
}

#[test]
fn a_band_is_a_quarter_of_the_adults_at_least_two_and_at_most_the_cap() {
    let a = atlas();
    let mut checked = 0;
    // The seasonal roll holds off through the colony's first year, so the
    // size is read from a band sent by hand, one per fresh colony.
    for town in 0..a.settlements.len() as u16 {
        let mut world = colony(&a, HOSTILE, 8);
        let adults = world.people().adults_at(Home::Town(town)).len();
        if !world.send_raid_for_tests(town) {
            continue;
        }
        let band = world.world_map().parties.last().expect("set out");
        assert_eq!(
            band.members.len(),
            (adults / RAID_SHARE).clamp(2, RAID_MAX),
            "town {town} of {adults} adults"
        );
        checked += 1;
    }
    assert!(checked >= 2);
}
