//! The helpers that stand units on a world, for tests of what lists them.

use sim::{
    Atlas, Body, Command, Map, Party, PersonId, Pos, Purpose, Shape, Tile, VisitorKind, World,
    WorldMap, material,
};

const Z: i32 = 0;

fn world() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for x in 0..4 {
        map.set(Pos::new(x, 0, 0), Tile::new(material::STONE, Shape::Floor));
    }
    let mut w = World::new(map);
    let atlas = Atlas::generate(5, 65);
    w.set_world_map(WorldMap::new(&atlas, (32, 32)));
    for x in 0..2 {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 0, 0),
        });
    }
    w.apply_pending();
    w
}

fn people(_: &World) -> Vec<PersonId> {
    vec![11, 12]
}

fn party(id: u32, members: Vec<PersonId>) -> Party {
    Party {
        id,
        purpose: Purpose::Visitor(VisitorKind::Performer),
        members,
        from: 0,
        route: Vec::new(),
        leg: 0,
        days_left: 0,
        homeward: false,
        bound_for: None,
        treaty: None,
        agreed: None,
    }
}

#[test]
fn a_wounded_body_is_hurt_and_not_whole() {
    let body = Body::wounded_for_tests();
    assert!(!body.is_whole());
    assert!(body.hurt());
    assert_eq!(body.injuries().len(), 1);
    assert!(Body::default().is_whole());
}

#[test]
fn a_put_beast_stands_where_asked_with_a_fresh_id_each_time() {
    let mut w = world();
    let (a, b) = (Pos::new(3, 4, Z), Pos::new(5, 6, Z));
    let first = w.put_beast_for_tests(a);
    let second = w.put_beast_for_tests(b);
    assert_ne!(first, second);
    assert_eq!(w.monsters().len(), 2);
    let at = |id| w.monsters().iter().find(|m| m.id == id).unwrap().pos;
    assert_eq!(at(first), a);
    assert_eq!(at(second), b);
}

#[test]
fn a_put_raider_is_on_the_map_for_its_band() {
    let mut w = world();
    let person = people(&w)[0];
    let at = Pos::new(7, 8, Z);
    w.put_raider_for_tests(person, 77, at);
    let (_, r) = w.raiders().iter().next().unwrap();
    assert_eq!((r.pos, r.person, r.band), (at, person, 77));
}

#[test]
fn a_stay_and_a_visit_are_set_by_their_helpers() {
    let mut w = world();
    assert!(w.stay().is_none() && w.visit().is_none());
    let who = people(&w);
    let at = Pos::new(9, 9, Z);
    w.begin_stay_for_tests(party(1, vec![who[0]]), VisitorKind::Performer, at);
    let stay = w.stay().unwrap();
    assert_eq!(stay.party.members, vec![who[0]]);
    assert_eq!(stay.at, at);
    w.begin_visit_for_tests(&party(2, vec![who[1]]), at);
    let visit = w.visit().unwrap();
    assert_eq!(visit.party.members, vec![who[1]]);
    assert_eq!(visit.depot, at);
}
