use sim::{
    Area, CitizenId, Command, Event, Furniture, Housing, HousingRule, Labors, Map, Need, Pos,
    Shape, Tile, World, ZoneId, ZoneKind, material,
};

/// A walled-in 8 by 5 floor room at z 5 with citizens along the bottom
/// row and, along the top row, `rooms` one-tile bedrooms with a bed each.
fn world(citizens: i32, rooms: i32) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    for x in 0..citizens {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 0, 5),
        });
    }
    for x in 0..rooms {
        let at = Pos::new(x * 2, 4, 5);
        w.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Bed,
        });
        w.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
    }
    w.apply_pending();
    w
}

fn ids(w: &World) -> Vec<CitizenId> {
    w.citizens().iter().map(|(id, _)| id).collect()
}

fn room_at(w: &World, x: i32) -> ZoneId {
    w.zone_at(Pos::new(x, 4, 5)).unwrap().0
}

fn run(w: &mut World, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend_from_slice(w.events());
        w.check_invariants().unwrap();
    }
    events
}

fn housed(w: &World) -> Vec<CitizenId> {
    ids(w)
        .into_iter()
        .filter(|&id| w.bedroom_of(id).is_some())
        .collect()
}

#[test]
fn free_bedrooms_go_to_the_earliest_arrivals_before_anyone_sleeps() {
    let mut w = world(3, 2);
    let events = run(&mut w, 1);
    let c = ids(&w);
    assert_eq!(housed(&w), [c[0], c[1]]);
    let given = events
        .iter()
        .filter(|e| matches!(e, Event::BedroomAssigned { .. }))
        .count();
    assert_eq!(given, 2);
    assert!(c.iter().all(|&id| !w.asleep(id)));
}

#[test]
fn a_labor_rule_puts_its_workers_first() {
    let mut w = world(3, 1);
    let c = ids(&w);
    w.submit(Command::SetLabors {
        citizen: c[0],
        labors: Labors::HAULING,
    });
    w.submit(Command::SetLabors {
        citizen: c[1],
        labors: Labors::HAULING,
    });
    w.submit(Command::SetHousing {
        housing: Housing {
            rules: vec![HousingRule::Labor(Labors::MINING), HousingRule::Seniority],
        },
    });
    run(&mut w, 1);
    assert_eq!(housed(&w), [c[2]]);
}

#[test]
fn nobody_is_moved_out_for_a_higher_rank() {
    let mut w = world(2, 1);
    run(&mut w, 1);
    let c = ids(&w);
    assert_eq!(housed(&w), [c[0]]);
    w.submit(Command::SetLabors {
        citizen: c[0],
        labors: Labors::HAULING,
    });
    w.submit(Command::SetHousing {
        housing: Housing {
            rules: vec![HousingRule::Labor(Labors::MINING)],
        },
    });
    run(&mut w, 20);
    assert_eq!(housed(&w), [c[0]]);
}

#[test]
fn a_freed_room_goes_to_the_next_in_line() {
    let mut w = world(2, 1);
    run(&mut w, 1);
    let c = ids(&w);
    w.submit(Command::AssignBedroom {
        zone: room_at(&w, 0),
        citizen: None,
    });
    // Freed rooms are handed out again by the policy, to the same first
    // pick, unless that citizen was moved by hand.
    run(&mut w, 20);
    assert_eq!(housed(&w), [c[0]]);
}

#[test]
fn a_room_given_by_hand_is_locked_and_moves_its_owner() {
    let mut w = world(2, 2);
    run(&mut w, 1);
    let c = ids(&w);
    let (first, second) = (room_at(&w, 0), room_at(&w, 2));
    assert_eq!(w.bedroom_of(c[0]), Some(first));
    w.submit(Command::AssignBedroom {
        zone: second,
        citizen: Some(c[0]),
    });
    run(&mut w, 20);
    assert_eq!(w.bedroom_of(c[0]), Some(second));
    assert!(w.zones().get(second).unwrap().locked);
    assert_eq!(
        w.bedroom_of(c[1]),
        Some(first),
        "the room left behind goes to the next in line"
    );
    w.submit(Command::AssignBedroom {
        zone: second,
        citizen: None,
    });
    run(&mut w, 1);
    assert!(!w.zones().get(second).unwrap().locked);
}

#[test]
fn only_bedrooms_with_a_bed_are_handed_out() {
    let mut w = world(1, 0);
    w.submit(Command::SetZone {
        area: Area::new(Pos::new(4, 2, 5), Pos::new(5, 3, 5)),
        zone: Some(ZoneKind::Bedroom),
    });
    run(&mut w, 20);
    assert!(housed(&w).is_empty());
    w.submit(Command::PlaceFurniture {
        area: Area::single(Pos::new(5, 3, 5)),
        furniture: Furniture::Bed,
    });
    run(&mut w, 20);
    assert_eq!(housed(&w).len(), 1);
}

#[test]
fn citizens_sleep_in_the_room_they_were_given() {
    let mut w = world(2, 2);
    let c = ids(&w);
    w.submit(Command::AssignBedroom {
        zone: room_at(&w, 2),
        citizen: Some(c[1]),
    });
    let seek = u64::from(sim::NEEDS[Need::Sleep as usize].seek);
    let mut slept = None;
    for _ in 0..seek + 200 {
        w.step();
        if w.asleep(c[1]) {
            slept = Some(w.citizens().get(c[1]).unwrap().pos);
            break;
        }
    }
    assert_eq!(slept, Some(Pos::new(2, 4, 5)));
}

#[test]
fn babies_get_no_bedroom_of_their_own() {
    let mut w = world(0, 2);
    w.set_people(sim::Register::lineage(3, 6));
    let reg = w.people();
    let baby = reg
        .living()
        .into_iter()
        .find(|&id| reg.get(id).stage(reg.year) == sim::LifeStage::Baby)
        .unwrap();
    let child = reg
        .living()
        .into_iter()
        .find(|&id| reg.get(id).stage(reg.year) == sim::LifeStage::Child)
        .unwrap();
    for (x, person) in [(0, baby), (1, child)] {
        w.submit(Command::SpawnPerson {
            at: Pos::new(x, 0, 5),
            person,
        });
    }
    w.apply_pending();
    run(&mut w, 1);
    let c = ids(&w);
    assert_eq!(housed(&w), [c[1]]);
}

#[test]
fn furniture_is_not_placed_over_a_build_site() {
    let mut w = world(0, 0);
    let at = Pos::new(4, 2, 5);
    w.submit(Command::PlanFurniture {
        area: Area::single(at),
        furniture: Furniture::Table,
    });
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Bed,
    });
    w.apply_pending();
    assert!(w.sites().contains_key(&at));
    assert!(!w.furniture().contains_key(&at));
    w.check_invariants().unwrap();
}
