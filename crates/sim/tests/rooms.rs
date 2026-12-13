use sim::{
    Area, BED_REST_PER_TICK, CitizenId, Command, DigKind, DigOrder, Event, Furniture, Map, NEEDS,
    Need, Pos, Shape, Tile, World, ZoneKind, material,
};

/// A walled-in 8 by 5 floor room at z 5, citizens along the bottom row,
/// food and drink in the corners.
fn room(citizens: i32) -> World {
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
    for (at, material) in [
        (Pos::new(7, 0, 5), material::FOOD),
        (Pos::new(7, 1, 5), material::DRINK),
    ] {
        w.submit(Command::AddGoods {
            at,
            material,
            amount: 100,
        });
    }
    w
}

fn bed(w: &mut World, at: Pos) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Bed,
    });
}

fn zone(w: &mut World, a: Pos, b: Pos, zone: Option<ZoneKind>) {
    w.submit(Command::SetZone {
        area: Area::new(a, b),
        zone,
    });
}

fn ids(w: &World) -> Vec<CitizenId> {
    w.citizens().iter().map(|(id, _)| id).collect()
}

/// Steps the world, calling `each` after every tick.
fn run(w: &mut World, ticks: u64, mut each: impl FnMut(&World)) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend_from_slice(w.events());
        w.check_invariants().unwrap();
        each(w);
    }
    events
}

fn sleeping_in_bed(w: &World) -> usize {
    ids(w)
        .into_iter()
        .filter(|&id| {
            w.asleep(id)
                && w.furniture()
                    .contains_key(&w.citizens().get(id).unwrap().pos)
        })
        .count()
}

fn sleeping_on_ground(w: &World) -> usize {
    ids(w).into_iter().filter(|&id| w.asleep(id)).count() - sleeping_in_bed(w)
}

const SLEEP_SEEK: u64 = NEEDS[Need::Sleep as usize].seek as u64;

#[test]
fn dormitory_beds_hold_one_sleeper_each_and_the_rest_sleep_rough() {
    // Citizens 0 and 2 get sleepy within a few ticks of each other.
    let mut w = room(3);
    bed(&mut w, Pos::new(3, 4, 5));
    zone(
        &mut w,
        Pos::new(0, 3, 5),
        Pos::new(7, 4, 5),
        Some(ZoneKind::Dormitory),
    );
    let (mut in_bed, mut rough) = (0, 0);
    run(&mut w, SLEEP_SEEK + 100, |w| {
        in_bed = in_bed.max(sleeping_in_bed(w));
        rough = rough.max(sleeping_on_ground(w));
    });
    assert_eq!(in_bed, 1);
    assert_eq!(rough, 1, "the second sleeper finds the bed taken");
}

#[test]
fn a_bed_rests_faster_than_the_ground() {
    let woke_at = |with_bed: bool| {
        let mut w = room(1);
        if with_bed {
            bed(&mut w, Pos::new(3, 4, 5));
            zone(
                &mut w,
                Pos::new(3, 4, 5),
                Pos::new(3, 4, 5),
                Some(ZoneKind::Dormitory),
            );
        }
        let mut tick = None;
        run(&mut w, SLEEP_SEEK * 2, |w| {
            if tick.is_none()
                && w.events().iter().any(|e| {
                    matches!(
                        e,
                        Event::NeedMet {
                            need: Need::Sleep,
                            ..
                        }
                    )
                })
            {
                tick = Some(w.tick());
            }
        });
        tick.expect("woke up")
    };
    let (bed, ground) = (woke_at(true), woke_at(false));
    let nap = |rate: u16| SLEEP_SEEK / u64::from(rate);
    assert!(bed < SLEEP_SEEK + nap(BED_REST_PER_TICK) + 30, "bed {bed}");
    assert!(
        ground >= SLEEP_SEEK + nap(sim::REST_PER_TICK),
        "ground {ground}"
    );
}

#[test]
fn the_first_sleeper_claims_a_free_bedroom_and_keeps_it() {
    let mut w = room(2);
    bed(&mut w, Pos::new(6, 4, 5));
    zone(
        &mut w,
        Pos::new(5, 3, 5),
        Pos::new(7, 4, 5),
        Some(ZoneKind::Bedroom),
    );
    // Citizen 1 is sleepy first, at about tick 2000; citizen 0 at 4000.
    let events = run(&mut w, SLEEP_SEEK + 100, |_| {});
    let first = ids(&w)[1];
    let claims: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::BedroomClaimed { citizen, .. } => Some(*citizen),
            _ => None,
        })
        .collect();
    assert_eq!(claims, vec![first]);
    let (zid, _) = w.zone_at(Pos::new(6, 4, 5)).unwrap();
    assert_eq!(w.bedroom_of(first), Some(zid));
    let other = ids(&w)[0];
    assert!(w.asleep(other));
    assert_ne!(w.citizens().get(other).unwrap().pos, Pos::new(6, 4, 5));
}

#[test]
fn beds_outside_any_zone_are_not_slept_in() {
    let mut w = room(1);
    bed(&mut w, Pos::new(3, 4, 5));
    let mut in_bed = 0;
    run(&mut w, SLEEP_SEEK + 100, |w| {
        in_bed = in_bed.max(sleeping_in_bed(w))
    });
    assert_eq!(in_bed, 0);
    assert_eq!(sleeping_on_ground(&w), 1);
}

#[test]
fn death_frees_the_bedroom() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for x in 0..4 {
        map.set(Pos::new(x, 0, 5), Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, 5),
    });
    bed(&mut w, Pos::new(3, 0, 5));
    zone(
        &mut w,
        Pos::new(3, 0, 5),
        Pos::new(3, 0, 5),
        Some(ZoneKind::Bedroom),
    );
    let limit = u64::from(NEEDS[Need::Thirst as usize].limit);
    run(&mut w, SLEEP_SEEK + 20, |_| {});
    assert!(w.bedroom_of(ids(&w)[0]).is_some());
    run(&mut w, limit - SLEEP_SEEK, |_| {});
    assert!(w.citizens().is_empty(), "no drink anywhere");
    assert_eq!(w.zones().iter().next().unwrap().1.owner, None);
}

#[test]
fn digging_out_a_bed_tile_removes_the_bed() {
    let mut w = room(1);
    let at = Pos::new(3, 4, 5);
    bed(&mut w, at);
    run(&mut w, 1, |_| {});
    assert_eq!(w.furniture().len(), 1);
    w.submit(Command::Designate {
        area: Area::single(at),
        order: DigOrder::new(DigKind::Stair),
    });
    run(&mut w, 200, |_| {});
    assert!(w.furniture().is_empty());
}

#[test]
fn furniture_only_goes_on_plain_floor() {
    let mut w = room(0);
    bed(&mut w, Pos::new(9, 9, 5));
    bed(&mut w, Pos::new(1, 1, 5));
    bed(&mut w, Pos::new(1, 1, 5));
    run(&mut w, 1, |_| {});
    assert_eq!(
        w.furniture().keys().copied().collect::<Vec<_>>(),
        [Pos::new(1, 1, 5)]
    );
}

#[test]
fn a_box_of_beds_fills_only_the_floor() {
    let mut w = room(0);
    w.submit(Command::PlaceFurniture {
        area: Area::new(Pos::new(6, 3, 5), Pos::new(9, 4, 5)),
        furniture: Furniture::Bed,
    });
    run(&mut w, 1, |_| {});
    assert_eq!(w.furniture().len(), 4);
}

#[test]
fn a_new_zone_replaces_the_ones_it_touches() {
    let mut w = room(0);
    zone(
        &mut w,
        Pos::new(0, 0, 5),
        Pos::new(1, 1, 5),
        Some(ZoneKind::Bedroom),
    );
    zone(
        &mut w,
        Pos::new(3, 0, 5),
        Pos::new(4, 1, 5),
        Some(ZoneKind::Bedroom),
    );
    zone(
        &mut w,
        Pos::new(1, 1, 5),
        Pos::new(3, 1, 5),
        Some(ZoneKind::Dormitory),
    );
    run(&mut w, 1, |_| {});
    let kinds: Vec<_> = w.zones().iter().map(|(_, z)| z.kind).collect();
    assert_eq!(kinds, [ZoneKind::Dormitory]);
    zone(&mut w, Pos::new(2, 1, 5), Pos::new(2, 1, 5), None);
    run(&mut w, 1, |_| {});
    assert!(w.zones().is_empty());
}
