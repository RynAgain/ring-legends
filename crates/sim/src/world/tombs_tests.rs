use super::super::testkit::{Z, cellar, hall};
use super::*;
use crate::{
    Command, Death, FRIEND_AT, Happened, Home, ItemKind, Piece, Post, Register, ThoughtKind, Tile,
    material,
};

const DAY: u64 = crate::DAY_TICKS;

/// Grown people of one town at these tiles, all of them haulers.
fn crowd(w: &mut World, spots: &[Pos]) -> Vec<(CitizenId, PersonId)> {
    w.people = Register::lineage(7, 6);
    let adults = w.people.adults_at(Home::Town(0));
    spots
        .iter()
        .zip(adults)
        .map(|(&at, person)| (w.add_citizen(at, Some(person)), person))
        .collect()
}

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

pub(crate) fn tomb(w: &mut World, from: Pos, to: Pos) {
    w.submit(Command::SetZone {
        area: crate::Area::new(from, to),
        zone: Some(ZoneKind::Tomb),
    });
    w.apply_pending();
}

pub(crate) fn coffin(w: &mut World, p: Pos) {
    w.place_furniture(crate::Area::single(p), Furniture::Coffin);
    assert!(w.has_coffin(p));
}

pub(crate) fn dies(w: &mut World, cid: CitizenId) {
    w.kill(cid, Death::Bled);
    w.update_mood();
}

/// Steps until `done`, with the world whole at each step.
pub(crate) fn until(w: &mut World, most: u32, done: impl Fn(&World) -> bool) {
    for _ in 0..most {
        if done(w) {
            return;
        }
        w.step();
        assert_eq!(w.check_invariants(), Ok(()));
    }
    panic!("still waiting after {most} ticks");
}

fn steps(w: &mut World, n: u32) {
    for _ in 0..n {
        w.step();
        assert_eq!(w.check_invariants(), Ok(()));
    }
}

fn lifted(w: &World, who: PersonId) -> bool {
    w.remains()
        .get(&who)
        .and_then(|r| r.trip)
        .is_some_and(|t| t.lifted)
}

#[test]
fn a_body_lies_where_the_person_died() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(30, 4)]);
    w.tick = 77;
    dies(&mut w, c[0].0);
    let r = &w.remains()[&c[0].1];
    assert_eq!((r.pos, r.died), (at(3, 4), 77));
    assert_eq!(w.bodies_at(at(3, 4)).collect::<Vec<_>>(), [c[0].1]);
    steps(&mut w, 200);
    assert_eq!(w.remains()[&c[0].1].pos, at(3, 4), "no tomb, so it waits");
}

#[test]
fn the_young_and_the_nameless_leave_no_body() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4)]);
    w.people.set_age(c[0].1, 5);
    let hand = super::super::testkit::citizen(&mut w, 8, 8);
    w.kill(c[0].0, Death::Bled);
    w.kill(hand, Death::Bled);
    assert!(w.remains().is_empty());
}

#[test]
fn magma_leaves_no_body_and_takes_one_that_lies_there() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(9, 9), at(30, 4)]);
    w.kill(c[1].0, Death::Bled);
    w.pour_magma(crate::Area::single(at(3, 4)), true);
    w.kill(c[0].0, Death::Bled);
    assert_eq!(w.remains().len(), 1);
    w.pour_magma(crate::Area::single(at(9, 9)), true);
    w.settle_remains();
    assert!(w.remains().is_empty());
}

#[test]
fn the_drowned_are_washed_to_the_nearest_dry_floor() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(30, 4)]);
    w.pour_water(crate::Area::new(at(2, 3), at(4, 5)), true);
    assert!(w.water_depth(at(3, 4)) >= WASH_DEPTH);
    w.kill(c[0].0, Death::Bled);
    let p = w.remains()[&c[0].1].pos;
    assert!(w.map.walkable(p) && w.water_depth(p) < WASH_DEPTH);
    assert_eq!((p.x - 3).abs() + (p.y - 4).abs(), 2, "{p:?}");
}

#[test]
fn a_wall_built_on_a_body_or_a_floor_dug_away_moves_it() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), Pos::new(9, 9, Z + 1), at(30, 4)]);
    w.kill(c[0].0, Death::Bled);
    w.kill(c[1].0, Death::Bled);
    w.close_tile(at(3, 4), Tile::new(material::STONE, Shape::Wall), at(4, 4));
    assert_eq!(w.remains()[&c[0].1].pos, at(4, 4));
    w.map.set(
        Pos::new(9, 9, Z + 1),
        Tile::new(material::STONE, Shape::Open),
    );
    w.settle_remains();
    assert_eq!(
        w.remains()[&c[1].1].pos,
        at(9, 9),
        "fell to the floor below"
    );
}

#[test]
fn a_body_is_carried_to_a_tomb_on_another_level() {
    let (mut w, _) = cellar(at(0, 4));
    let c = crowd(&mut w, &[at(1, 1), at(2, 2), at(3, 3)]);
    let up = Pos::new(3, 3, Z + 1);
    tomb(&mut w, up, up);
    dies(&mut w, c[0].0);
    until(&mut w, 600, |w| lifted(w, c[0].1));
    assert!(w.bodies_at(at(1, 1)).next().is_none(), "off the ground");
    until(&mut w, 600, |w| w.buried_at(up) == Some(c[0].1));
    assert!(w.remains().is_empty());
}

#[test]
fn a_body_waits_and_is_buried_when_a_tomb_is_zoned_later() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(6, 4), at(3, 8), at(6, 8)]);
    dies(&mut w, c[0].0);
    dies(&mut w, c[1].0);
    steps(&mut w, 300);
    assert_eq!(w.remains().len(), 2);
    tomb(&mut w, at(12, 4), at(12, 4));
    until(&mut w, 600, |w| w.buried_at(at(12, 4)).is_some());
    steps(&mut w, 200);
    assert_eq!(w.remains().len(), 1, "one grave, one body");
    assert!(w.remains().values().all(|r| r.trip.is_none()));
    tomb(&mut w, at(14, 4), at(15, 4));
    until(&mut w, 600, |w| w.remains().is_empty());
    assert_eq!(w.tombs.len(), 2);
}

#[test]
fn a_coffin_is_taken_before_a_nearer_plain_grave() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(4, 5), at(5, 5)]);
    tomb(&mut w, at(6, 4), at(16, 4));
    coffin(&mut w, at(16, 4));
    dies(&mut w, c[0].0);
    until(&mut w, 600, |w| w.remains().is_empty());
    assert_eq!(w.buried_at(at(16, 4)), Some(c[0].1));
}

#[test]
fn kin_lie_together_even_when_a_coffin_waits_elsewhere() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(4, 5)]);
    let who = c[0].1;
    let mother = w.people.get(who).mother.expect("has a mother");
    w.housing.rules = vec![crate::HousingRule::Family];
    tomb(&mut w, at(6, 4), at(8, 4));
    tomb(&mut w, at(6, 9), at(8, 9));
    w.tombs.insert(at(8, 9), mother);
    coffin(&mut w, at(6, 4));
    dies(&mut w, c[0].0);
    until(&mut w, 600, |w| w.remains().is_empty());
    let grave = w.tombs.iter().find(|(_, p)| **p == who).unwrap().0;
    assert_eq!(grave.y, 9);
}

#[test]
fn no_two_haulers_go_for_one_body_or_one_grave() {
    let mut w = hall();
    let spots: Vec<Pos> = (0..10).map(|x| at(x, 2)).collect();
    let c = crowd(&mut w, &spots);
    tomb(&mut w, at(20, 2), at(21, 3));
    for &(cid, _) in &c[..3] {
        dies(&mut w, cid);
    }
    let mut most = 0;
    for _ in 0..600 {
        w.step();
        assert_eq!(w.check_invariants(), Ok(()));
        let bearers = w.citizens.iter().filter(|(_, c)| c.bears.is_some());
        let who: Vec<_> = bearers.map(|(_, c)| c.bears.unwrap()).collect();
        assert_eq!(who.len(), who.iter().collect::<BTreeSet<_>>().len());
        most = most.max(who.len());
        if w.remains().is_empty() {
            break;
        }
    }
    assert_eq!(most, 3, "one bearer for each body");
    assert_eq!(w.tombs.len(), 3);
}

/// One on the way with a body in their arms, and their number.
fn carrying() -> (World, CitizenId, PersonId) {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(4, 5)]);
    tomb(&mut w, at(25, 4), at(26, 4));
    dies(&mut w, c[0].0);
    until(&mut w, 600, |w| {
        lifted(w, c[0].1) && w.citizens.get(c[1].0).unwrap().pos.x > 8
    });
    (w, c[1].0, c[0].1)
}

fn put_down(w: &World, who: PersonId, p: Pos) {
    let r = &w.remains()[&who];
    assert_eq!((r.pos, r.trip), (p, None));
    assert_eq!(w.check_invariants(), Ok(()));
}

#[test]
fn a_bearer_who_dies_is_called_up_or_stops_hauling_puts_the_body_down() {
    let (mut w, cid, who) = carrying();
    let p = w.citizens.get(cid).unwrap().pos;
    w.kill(cid, Death::Bled);
    put_down(&w, who, p);
    assert_eq!(w.remains().len(), 2);

    let (mut w, cid, who) = carrying();
    let p = w.citizens.get(cid).unwrap().pos;
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::MINING,
    });
    w.apply_pending();
    put_down(&w, who, p);

    let (mut w, cid, who) = carrying();
    w.add_squad();
    w.join_squad(0, cid);
    w.order_at(0, at(2, 12));
    until(&mut w, 60, |w| w.remains()[&who].trip.is_none());
    assert!(w.remains()[&who].pos.x > 8, "where the order found them");
}

#[test]
fn a_bearer_whose_way_is_closed_puts_the_body_down() {
    let (mut w, cid, who) = carrying();
    for y in 0..16 {
        let wall = Tile::new(material::STONE, Shape::Wall);
        w.close_tile(at(20, y), wall, at(19, y));
    }
    until(&mut w, 200, |w| w.remains()[&who].trip.is_none());
    assert!(w.citizens.get(cid).unwrap().bears.is_none());
    steps(&mut w, 100);
    assert!(w.remains()[&who].trip.is_none(), "no way, so it waits");
}

#[test]
fn unzoning_the_grave_on_the_way_lets_the_body_wait() {
    let (mut w, _, who) = carrying();
    w.submit(Command::SetZone {
        area: crate::Area::new(at(25, 4), at(26, 4)),
        zone: None,
    });
    until(&mut w, 60, |w| w.remains()[&who].trip.is_none());
}

#[test]
fn nobody_fetches_a_body_out_of_fire() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(14, 5)]);
    tomb(&mut w, at(18, 4), at(18, 4));
    dies(&mut w, c[0].0);
    w.fires.left.insert(at(4, 4), 8);
    w.assign_burials();
    assert!(w.remains()[&c[0].1].trip.is_none());
    w.fires.left.clear();
    w.assign_burials();
    assert!(w.remains()[&c[0].1].trip.is_some());
    w.fires.left.insert(at(4, 4), 8);
    w.settle_remains();
    assert!(w.remains()[&c[0].1].trip.is_none(), "called back");
}

#[test]
fn nobody_fetches_a_body_from_a_raiders_feet() {
    let mut w = super::super::fight::tests::scene(3, 1);
    let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
    let (_, r) = w.raiders.iter().next().unwrap();
    let spot = r.pos.offset(-2, 0, 0);
    w.citizens.get_mut(ids[0]).unwrap().pos = spot;
    let who = w.citizens.get(ids[0]).unwrap().person.unwrap();
    w.kill(ids[0], Death::Slain);
    tomb(&mut w, spot.offset(0, 4, 0), spot.offset(1, 4, 0));
    w.assign_burials();
    assert!(w.remains()[&who].trip.is_none());
    w.raiders = Default::default();
    w.assign_burials();
    assert!(w.remains()[&who].trip.is_some());
}

#[test]
fn a_post_holders_burial_is_written_once_and_only_when_they_are_buried() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(4, 5)]);
    w.posts[Post::Manager.code()] = Some(c[0].0);
    let written = |w: &World| {
        let all = w.people.history.entries().iter();
        all.filter(|e| matches!(e.what, Happened::ColonyBurial { .. }))
            .count()
    };
    let before = written(&w);
    dies(&mut w, c[0].0);
    steps(&mut w, 50);
    assert_eq!(written(&w), before);
    tomb(&mut w, at(6, 4), at(9, 4));
    until(&mut w, 600, |w| w.remains().is_empty());
    assert_eq!(written(&w), before + 1);
    let grave = *w.tombs.iter().next().unwrap().0;
    w.close_tile(
        grave,
        Tile::new(material::STONE, Shape::Wall),
        grave.offset(0, 1, 0),
    );
    assert_eq!(w.remains()[&c[0].1].pos, grave.offset(0, 1, 0));
    until(&mut w, 600, |w| w.remains().is_empty());
    assert_eq!(written(&w), before + 1, "moved, not buried again");
}

#[test]
fn taking_the_coffin_away_leaves_the_dead_in_a_plain_grave() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(4, 5)]);
    let grave = at(6, 4);
    tomb(&mut w, grave, grave);
    w.put_coffin_for_tests(grave, material::WOOD);
    dies(&mut w, c[0].0);
    until(&mut w, 600, |w| w.remains().is_empty());
    w.take_down(grave, c[1].0);
    assert!(!w.has_coffin(grave));
    assert_eq!(w.buried_at(grave), Some(c[0].1));
    assert!(w.items.iter().any(|(_, i)| i.kind == ItemKind::Coffin));
}

/// Someone, their kin and a friend of theirs, and one more the friend is
/// no kin of.
pub(crate) fn mourned() -> (World, [(CitizenId, PersonId); 4]) {
    let mut w = hall();
    w.people = Register::lineage(7, 6);
    let all = w.people.adults_at(Home::Town(0));
    let kin = |a: PersonId, b: PersonId| w.people.direct_kin(a, b);
    let (dead, near) = all
        .iter()
        .flat_map(|&a| all.iter().map(move |&b| (a, b)))
        .find(|&(a, b)| a != b && kin(a, b))
        .expect("kin in one town");
    let mut apart = all
        .iter()
        .copied()
        .filter(|&p| p != dead && p != near && !kin(p, dead) && !kin(p, near));
    let friend = apart.next().expect("others too");
    let other = apart.find(|&p| !kin(p, friend)).expect("and more");
    let who = [dead, near, friend, other];
    let mut i = 0;
    let ids = who.map(|p| {
        i += 1;
        w.people.set_age(p, 30);
        (w.add_citizen(at(i, 0), Some(p)), p)
    });
    let c = w.citizens.get_mut(ids[2].0).unwrap();
    c.bonds.shift(dead, FRIEND_AT);
    (w, ids)
}

pub(crate) fn griefs(w: &World, cid: CitizenId) -> Vec<(ThoughtKind, u64)> {
    use ThoughtKind::*;
    let c = w.citizens.get(cid).unwrap();
    let all = c.feelings.thoughts.iter();
    all.filter(|t| {
        matches!(
            t.kind,
            KinDied | KinBuried | KinCoffined | FriendDied | FriendBuried | FriendCoffined
        )
    })
    .map(|t| (t.kind, t.until))
    .collect()
}

#[test]
fn grief_is_heavy_while_the_body_lies_and_light_once_buried() {
    for (boxed, kin_kind, friend_kind) in [
        (false, ThoughtKind::KinBuried, ThoughtKind::FriendBuried),
        (true, ThoughtKind::KinCoffined, ThoughtKind::FriendCoffined),
    ] {
        let (mut w, [dead, kin, friend, _]) = mourned();
        let died = w.tick;
        dies(&mut w, dead.0);
        assert_eq!(griefs(&w, kin.0), [(ThoughtKind::KinDied, died + 20 * DAY)]);
        assert_eq!(
            griefs(&w, friend.0),
            [(ThoughtKind::FriendDied, died + 12 * DAY)]
        );
        steps(&mut w, 30);
        if boxed {
            coffin(&mut w, at(2, 2));
        }
        tomb(&mut w, at(2, 2), at(2, 2));
        until(&mut w, 600, |w| w.remains().is_empty());
        assert_eq!(griefs(&w, kin.0), [(kin_kind, died + 10 * DAY)]);
        assert_eq!(griefs(&w, friend.0), [(friend_kind, died + 6 * DAY)]);
    }
}

#[test]
fn a_late_burial_ends_the_grief_and_a_second_death_is_not_eased_by_the_first() {
    let (mut w, [dead, kin, friend, _]) = mourned();
    dies(&mut w, dead.0);
    w.tick += 11 * DAY;
    w.entomb(dead.1, at(2, 2));
    assert!(griefs(&w, kin.0).is_empty());
    assert!(griefs(&w, friend.0).is_empty());

    let (mut w, [dead, _, friend, other]) = mourned();
    let c = w.citizens.get_mut(friend.0).unwrap();
    c.bonds.shift(other.1, FRIEND_AT);
    dies(&mut w, dead.0);
    w.events.clear();
    dies(&mut w, other.0);
    w.entomb(dead.1, at(2, 2));
    assert_eq!(griefs(&w, friend.0)[0].0, ThoughtKind::FriendDied);
    w.entomb(other.1, at(3, 2));
    let left: Vec<_> = griefs(&w, friend.0).iter().map(|g| g.0).collect();
    assert_eq!(left, [ThoughtKind::FriendBuried]);
}

#[test]
fn a_world_saved_on_the_way_goes_on_the_same() {
    let (mut w, cid, who) = carrying();
    let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.citizens.get(cid).unwrap().bears, Some(who));
    for _ in 0..120 {
        w.step();
        back.step();
        assert_eq!(back.state_hash(), w.state_hash());
    }
    assert!(w.remains().is_empty(), "buried in both");
}

#[test]
fn a_world_of_version_89_keeps_its_graves_and_has_no_bodies() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(4, 5)]);
    tomb(&mut w, at(6, 4), at(9, 4));
    let dead = w.people.get(c[0].1).mother.unwrap();
    w.tombs.insert(at(7, 4), dead);
    w.mourn_old_graves();
    let old = World::load_bytes(&w.save_bytes_as(89)).expect("loads");
    assert_eq!(old.buried_at(at(7, 4)), Some(dead));
    assert!(old.remains().is_empty());
    assert_eq!(old.state_hash(), w.state_hash());
}

#[test]
fn bodies_cost_no_search_without_a_body_a_grave_or_a_hauler() {
    let mut w = hall();
    let c = crowd(&mut w, &[at(3, 4), at(4, 5)]);
    w.record_searches(true);
    tomb(&mut w, at(6, 4), at(9, 9));
    w.assign_burials();
    assert!(w.take_search_visits().is_empty(), "nobody is dead");
    w.set_zone(crate::Area::new(at(6, 4), at(9, 9)), None);
    w.kill(c[0].0, Death::Bled);
    w.take_search_visits();
    w.assign_burials();
    assert!(w.take_search_visits().is_empty(), "no grave");
    tomb(&mut w, at(6, 4), at(9, 9));
    w.assign_burials();
    assert_eq!(w.take_search_visits().len(), 2, "one grave, one hauler");
}

#[test]
fn many_bodies_start_few_trips_a_pass() {
    let mut w = hall();
    let spots: Vec<Pos> = (0..14).map(|x| at(x, 2)).collect();
    let c = crowd(&mut w, &spots);
    tomb(&mut w, at(20, 2), at(26, 3));
    for &(cid, _) in &c[..7] {
        w.kill(cid, Death::Bled);
    }
    w.assign_burials();
    let on_way = w.remains().values().filter(|r| r.trip.is_some()).count();
    assert_eq!(on_way, TRIPS_PER_PASS);
}

#[test]
fn a_coffin_is_made_where_beds_are_and_planned_from_the_item() {
    assert_eq!(
        Piece::Furniture(Furniture::Coffin).item(),
        Some(ItemKind::Coffin)
    );
    let makes = |r: &crate::Recipe| r.product == crate::Product::Item(ItemKind::Coffin);
    let shops: Vec<_> = crate::WorkshopKind::ALL
        .into_iter()
        .filter(|shop| shop.recipes().iter().any(makes))
        .collect();
    use crate::WorkshopKind::{Carpenter, Forge, MagmaForge, Stonecutter, TripHammer};
    assert_eq!(
        shops,
        [Stonecutter, Carpenter, Forge, TripHammer, MagmaForge]
    );
    let later_made = |r: &crate::Recipe| {
        use ItemKind::{Box, Chest, Statue, Wardrobe};
        [Box, Chest, Statue, Wardrobe]
            .map(crate::Product::Item)
            .contains(&r.product)
    };
    for shop in [Stonecutter, Carpenter, Forge] {
        let list = shop.recipes();
        let first = list.iter().position(makes).unwrap();
        let later = list[first..].iter().skip_while(|r| makes(r));
        let coins = |r: &&crate::Recipe| match r.product {
            crate::Product::Bulk { material, .. } => crate::material::is_coins(material),
            _ => false,
        };
        let of_bone = |r: &&crate::Recipe| {
            let class = crate::material::class(r.input);
            [crate::material::BONE, crate::material::BEAST_BONE].contains(&class)
        };
        let later = later.skip_while(coins).skip_while(of_bone);
        assert!(later.clone().all(later_made), "after all saved ones");
        assert!(later.count() > 0);
    }
}

#[test]
fn a_raging_citizen_beside_a_coffin_breaks_something_else() {
    let mut w = hall();
    let id = w.add_citizen(at(10, 8), None);
    w.furniture.insert(at(11, 8), Furniture::Coffin);
    w.furniture.insert(at(14, 8), Furniture::Chair);
    w.tantrum(id, 100);
    assert!(w.furniture.contains_key(&at(11, 8)));
    assert!(!w.furniture.contains_key(&at(14, 8)));
    assert!(w.sites.contains_key(&at(14, 8)));
    w.tantrum(id, 100);
    assert!(w.furniture.contains_key(&at(11, 8)), "not even as the last");
}
