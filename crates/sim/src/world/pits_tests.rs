use super::super::testkit::{Z, folk, hall};
use super::*;
use crate::{Area, Command, Death, Home, Register, ThoughtKind};

const DAY: u64 = crate::DAY_TICKS;

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn zone(w: &mut World, from: Pos, to: Pos, kind: ZoneKind) {
    w.submit(Command::SetZone {
        area: Area::new(from, to),
        zone: Some(kind),
    });
    w.apply_pending();
}

/// A hall with `haulers` people and `n` raiders' bodies in rows from the
/// top, and who they are.
fn field(haulers: usize, n: usize) -> (World, Vec<PersonId>) {
    let mut w = hall();
    w.people = Register::lineage(7, 6);
    let adults = w.people.adults_at(Home::Town(0));
    assert!(adults.len() >= haulers + n, "{}", adults.len());
    for (i, &p) in adults[..haulers].iter().enumerate() {
        w.add_citizen(at(2 + i as i32, 14), Some(p));
    }
    let dead = adults[haulers..haulers + n].to_vec();
    for (i, &p) in dead.iter().enumerate() {
        let i = i as i32;
        w.put_raider_for_tests(p, 0, at(2 + i % 20, 2 + i / 20));
        w.tick += 1;
        let id = w.raiders.iter().last().expect("put").0;
        w.slay_raider(id);
    }
    assert_eq!(w.check_invariants(), Ok(()));
    (w, dead)
}

fn steps(w: &mut World, n: u64) {
    for _ in 0..n {
        w.step();
        assert_eq!(w.check_invariants(), Ok(()));
    }
}

fn out(w: &World) -> usize {
    w.remains().values().filter(|r| r.trip.is_some()).count()
}

fn in_pits(w: &World) -> usize {
    w.pits().values().map(Vec::len).sum()
}

#[test]
fn a_slain_raider_leaves_a_body_nobody_mourns_and_nobody_is_sent_for() {
    let (mut w, dead) = field(4, 2);
    let worth = w.wealth();
    assert_eq!(w.bodies_at(at(2, 2)).collect::<Vec<_>>(), [dead[0]]);
    assert!(w.is_stranger(dead[0]) && !w.only_bones(dead[0]));
    zone(&mut w, at(10, 10), at(12, 12), ZoneKind::Tomb);
    w.record_searches(true);
    w.assign_burials();
    assert!(w.take_search_visits().is_empty(), "no pit, no search");
    assert_eq!(out(&w), 0);
    steps(&mut w, 300);
    assert_eq!(w.remains().len(), 2);
    assert!(w.graves().is_empty(), "a tomb is for the colony's own");
    assert!(w.remains().values().all(|r| r.mourners.is_empty()));
    assert_eq!(w.wealth(), worth, "a body is no goods");
}

#[test]
fn a_pit_takes_many_to_a_tile_and_the_colony_s_own_go_first() {
    let (mut w, dead) = field(6, 12);
    let own = w.citizens.iter().next().expect("one").0;
    let person = w.citizens.get(own).expect("live").person.expect("one");
    w.kill(own, Death::Bled);
    zone(&mut w, at(10, 10), at(11, 10), ZoneKind::BurialPit);
    zone(&mut w, at(14, 10), at(14, 10), ZoneKind::Tomb);
    w.assign_burials();
    assert!(w.remains()[&person].trip.is_some(), "their own first");
    assert_eq!(out(&w), 1 + TRIPS_AT_ONCE);
    for _ in 0..4000 {
        if w.remains().is_empty() {
            break;
        }
        steps(&mut w, 1);
        assert!(out(&w) <= 1 + TRIPS_AT_ONCE);
    }
    assert_eq!(w.buried_at(at(14, 10)), Some(person));
    assert_eq!(in_pits(&w), 12);
    assert!(w.pits().values().all(|held| held.len() <= PIT_HOLDS));
    let held: Vec<PersonId> = w.pits().values().flatten().copied().collect();
    assert!(dead.iter().all(|who| held.contains(who)));
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.pits(), w.pits());
}

#[test]
fn a_full_pit_asks_for_nobody_and_a_dug_up_one_lays_bones_out() {
    let (mut w, _) = field(6, PIT_HOLDS + 2);
    let pit = at(10, 10);
    zone(&mut w, pit, pit, ZoneKind::BurialPit);
    for _ in 0..4000 {
        if in_pits(&w) == PIT_HOLDS {
            break;
        }
        steps(&mut w, 1);
    }
    assert_eq!(w.remains().len(), 2);
    w.record_searches(true);
    w.assign_burials();
    assert!(w.take_search_visits().is_empty(), "the pit is full");
    w.displace_remains(pit, at(11, 10));
    assert!(w.pits().is_empty());
    let out: Vec<PersonId> = w.bodies_at(at(11, 10)).collect();
    assert_eq!(out.len(), PIT_HOLDS);
    assert!(out.iter().all(|&who| w.only_bones(who)));
    assert_eq!(w.check_invariants(), Ok(()));
}

#[test]
fn a_body_left_lying_is_bones_and_then_gone() {
    let (mut w, dead) = field(1, 1);
    let died = w.remains()[&dead[0]].died;
    w.tick = died + BODY_DAYS * DAY - 1;
    w.settle_remains();
    assert!(!w.only_bones(dead[0]));
    w.tick += 1;
    w.settle_remains();
    assert!(w.only_bones(dead[0]));
    w.tick += BONE_DAYS * DAY - 1;
    w.settle_remains();
    assert_eq!(w.remains().len(), 1);
    w.tick += 1;
    w.settle_remains();
    assert!(w.remains().is_empty() && w.strangers.is_empty());
    assert!(w.piles().is_empty(), "nobody's bones are goods");
}

#[test]
fn of_too_many_bodies_the_oldest_are_bones_and_the_colony_s_own_stay() {
    let (mut w, dead) = field(3, 2 * BODIES_KEPT + 2);
    let own = w.citizens.iter().next().expect("one").0;
    let person = w.citizens.get(own).expect("live").person.expect("one");
    w.kill(own, Death::Bled);
    w.settle_remains();
    let bones: Vec<PersonId> = dead
        .iter()
        .copied()
        .filter(|&who| w.only_bones(who))
        .collect();
    assert_eq!(bones, dead[2..2 + BODIES_KEPT], "the oldest");
    assert_eq!(w.remains().len(), 2 * BODIES_KEPT + 1);
    w.tick += 100 * DAY;
    w.settle_remains();
    w.tick += 100 * DAY;
    w.settle_remains();
    assert_eq!(w.remains().keys().collect::<Vec<_>>(), [&person]);
}

#[test]
fn a_body_in_sight_saddens_a_little_and_bones_do_not() {
    let sad = |w: &mut World| {
        let (id, c) = w.citizens.iter().next().expect("one");
        let _ = c;
        w.by_strange_dead(id)
    };
    let (mut w, dead) = field(1, 1);
    assert!(!sad(&mut w), "too far to see");
    let id = w.citizens.iter().next().expect("one").0;
    w.citizens.get_mut(id).expect("live").pos = at(2 + SEEN_FROM, 2);
    assert!(sad(&mut w));
    assert_eq!(ThoughtKind::StrangersDead.weight(), -1);
    steps(&mut w, 30);
    let thinks = |w: &World| {
        let c = w.citizens.get(id).expect("live");
        (c.feelings.thoughts.iter())
            .filter(|t| t.kind == ThoughtKind::StrangersDead)
            .count()
    };
    assert_eq!(thinks(&w), 1);
    w.strangers.lying.insert(dead[0], Some(w.tick));
    w.citizens.get_mut(id).expect("live").pos = at(3, 2);
    assert!(!sad(&mut w), "only bones");
}

#[test]
fn a_bearer_with_a_stranger_goes_on_the_same_after_a_load() {
    let (mut w, _) = field(4, 5);
    zone(&mut w, at(20, 13), at(21, 13), ZoneKind::BurialPit);
    for _ in 0..400 {
        if w.remains()
            .values()
            .any(|r| r.trip.is_some_and(|t| t.lifted))
        {
            break;
        }
        w.step();
    }
    let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
    for _ in 0..200 {
        w.step();
        back.step();
        assert_eq!(back.state_hash(), w.state_hash());
    }
    assert!(in_pits(&w) > 0);
}

#[test]
fn guests_who_die_here_leave_their_bodies() {
    let mut w = hall();
    let who = folk(&mut w, 1)[0].1;
    w.lay_out_stranger(who, at(5, 5));
    assert_eq!(w.bodies_at(at(5, 5)).collect::<Vec<_>>(), [who]);
}
