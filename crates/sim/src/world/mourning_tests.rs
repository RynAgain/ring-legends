use super::super::testkit::{Z, citizen, hall};
use super::super::tombs::tests::{coffin, dies, griefs, mourned, tomb, until};
use super::*;
use crate::{Area, Citizen, Command, Furniture, material};

const DAY: u64 = DAY_TICKS;

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

type Someone = (CitizenId, PersonId);

/// Someone in a coffin in a tomb at 20, 8, with one of their kin, a friend
/// and a stranger to them who live on, food and drink at hand.
fn buried() -> (World, [Someone; 4]) {
    let (mut w, all) = mourned();
    for m in [material::FOOD, material::DRINK] {
        w.add_goods(at(2, 12 + i32::from(m == material::FOOD)), m, 5000);
    }
    coffin(&mut w, at(20, 8));
    tomb(&mut w, at(20, 8), at(20, 8));
    dies(&mut w, all[0].0);
    until(&mut w, 900, |w| w.remains().is_empty());
    (w, all)
}

fn get(w: &World, c: Someone) -> &Citizen {
    w.citizens.get(c.0).unwrap()
}

fn has(w: &World, c: Someone, kind: ThoughtKind) -> bool {
    get(w, c).feelings.thoughts.iter().any(|t| t.kind == kind)
}

#[test]
fn kin_and_a_friend_stand_at_the_grave_together_and_are_eased() {
    let (mut w, [dead, kin, friend, other]) = buried();
    let tie = w.tie(dead.1, kin.1).expect("kin");
    assert_ne!(tie, Tie::Friend);
    assert_eq!(
        w.mourners_of(dead.1).collect::<Vec<_>>(),
        [(kin.0, tie), (friend.0, Tie::Friend)]
    );
    let before = [kin, friend].map(|c| griefs(&w, c.0)[0]);
    until(&mut w, 800, |w| {
        assert_eq!(get(w, other).mourns, None, "not theirs to mourn");
        [kin, friend]
            .iter()
            .all(|c| w.mourning_at(c.0) == Some(at(20, 8)))
    });
    for c in [kin, friend] {
        let p = get(&w, c).pos;
        assert!((p.x - 20).abs() <= 1 && (p.y - 8).abs() <= 1, "{p:?}");
        assert_eq!(w.mourning_for(c.0), Some(dead.1));
        assert!(!get(&w, c).idle());
    }
    until(&mut w, 300, |w| w.mourning.visits.is_empty());
    for (c, before) in [kin, friend].into_iter().zip(before) {
        assert!(has(&w, c, ThoughtKind::VisitedGrave));
        let after = griefs(&w, c.0)[0];
        assert_eq!(after.0, before.0);
        let left = before.1 - w.tick;
        assert!(after.1 <= w.tick + left / 2 + 2, "{before:?} {after:?}");
    }
    assert!(!has(&w, other, ThoughtKind::VisitedGrave));
}

#[test]
fn visits_come_less_and_less_often_then_once_a_year_on_the_day_of_death() {
    let who = citizen(&mut hall(), 1, 1);
    let of = |kin| Mourner {
        who,
        kin,
        came: None,
    };
    let mut g = Grave {
        at: Some(at(0, 0)),
        died: Some(5 * DAY + 77),
        buried: 7 * DAY + 10,
        held: 0,
        next: 7 * DAY + 10,
        kin_only: false,
        mourners: vec![of(true), of(false)],
    };
    let mut seen = Vec::new();
    for _ in 0..7 {
        g.close(g.next + DAY);
        seen.push((g.next, g.awaits(&of(false))));
    }
    let after = |d: u64, friends| ((7 + d) * DAY + 10, friends);
    let year = |n: u64| (5 * DAY + n * YEAR_TICKS, false);
    let want = [
        after(3, true),
        after(8, true),
        after(20, true),
        after(50, false),
        year(1),
        year(2),
        year(3),
    ];
    assert_eq!(seen, want);

    g.mourners = vec![of(false)];
    g.close(g.next + DAY);
    assert_eq!(g.next, u64::MAX, "friends do not keep the day");
}

#[test]
fn kin_come_to_every_gathering_of_the_first_days_and_nobody_between() {
    let (mut w, [_, kin, friend, _]) = buried();
    let first = w.tick;
    let mut days = BTreeSet::new();
    for _ in 0..12 * DAY {
        w.step();
        for c in [kin, friend] {
            if w.mourning_at(c.0).is_some() {
                days.insert((w.tick - first) / DAY);
            }
        }
    }
    let near = |d: u64| days.iter().any(|&x| x == d || x == d + 1);
    assert!(near(0) && near(3) && near(8), "{days:?}");
    assert!(
        ![2, 5, 6, 7, 10, 11].iter().any(|d| days.contains(d)),
        "{days:?}"
    );
}

#[test]
fn nobody_goes_during_an_alert_and_those_there_leave_at_once() {
    let (mut w, [_, kin, friend, _]) = buried();
    w.submit(Command::AddBurrow);
    w.submit(Command::PaintBurrow {
        burrow: 0,
        area: Area::new(at(0, 0), at(8, 15)),
        on: true,
    });
    w.apply_pending();
    w.raise_alert(0, false);
    for _ in 0..DAY {
        w.step();
        assert!(w.mourning.visits.is_empty());
    }
    w.apply(Command::ReleaseAlert);
    until(&mut w, 800, |w| w.mourning_at(kin.0).is_some());
    w.raise_alert(0, false);
    for _ in 0..super::super::ASSIGN_PERIOD {
        w.step();
    }
    for c in [kin, friend] {
        assert_eq!(get(&w, c).mourns, None);
        assert!(!has(&w, c, ThoughtKind::VisitedGrave), "cut short");
    }
}

#[test]
fn danger_at_the_grave_or_on_the_way_keeps_mourners_off() {
    let (mut w, [_, kin, ..]) = buried();
    w.fires.left.insert(at(20, 7), 8);
    w.assign_mourning();
    assert!(w.mourning.visits.is_empty(), "fire at the grave");
    w.fires.left.clear();
    for y in 0..16 {
        w.fires.left.insert(at(12, y), 8);
    }
    w.citizens.get_mut(kin.0).unwrap().pos = at(4, 8);
    assert!(w.way_to_grave(kin.0, at(20, 8), &BTreeSet::new()).is_none());
    w.fires.left.clear();
    until(&mut w, 800, |w| w.mourning_at(kin.0).is_some());
    w.fires.left.insert(at(20, 7), 8);
    w.assign_mourning();
    assert_eq!(get(&w, kin).mourns, None, "called away");
}

#[test]
fn a_grave_in_a_narrow_passage_is_visited_too() {
    let (mut w, [_, kin, ..]) = buried();
    for x in 14..=23 {
        for y in [7, 9] {
            let wall = crate::Tile::new(material::STONE, crate::Shape::Wall);
            w.map.set(at(x, y), wall);
        }
    }
    w.reach.rebuild(&w.map);
    until(&mut w, 800, |w| w.mourning_at(kin.0).is_some());
}

#[test]
fn need_work_a_post_and_a_burrow_come_before_a_visit() {
    let (mut w, [_, kin, ..]) = buried();
    w.mourning.visits.clear();
    let id = kin.0;
    w.abandon(id);
    assert!(w.may_mourn(id));
    let c = w.citizens.get_mut(id).unwrap();
    c.needs.set(crate::Need::Thirst, 60_000);
    assert!(!w.may_mourn(id), "thirsty");
    w.citizens.get_mut(id).unwrap().needs = Default::default();
    w.citizens.get_mut(id).unwrap().arms.duty = Some(super::super::Duty::Go {
        at: at(1, 1),
        left: 9,
    });
    assert!(!w.may_mourn(id), "on duty");
    w.citizens.get_mut(id).unwrap().arms.duty = None;
    assert!(w.may_mourn(id));
    w.submit(Command::AddBurrow);
    w.submit(Command::PaintBurrow {
        burrow: 0,
        area: Area::new(at(0, 0), at(8, 15)),
        on: true,
    });
    w.submit(Command::AssignBurrow {
        citizen: id,
        burrow: Some(0),
    });
    w.apply_pending();
    assert!(w.way_to_grave(id, at(20, 8), &BTreeSet::new()).is_none());
}

#[test]
fn a_mourner_keeps_their_temper_at_the_grave() {
    let (mut w, [_, kin, ..]) = buried();
    until(&mut w, 800, |w| w.mourning_at(kin.0).is_some());
    w.furniture.insert(at(21, 9), Furniture::Chair);
    for _ in 0..40 {
        let c = w.citizens.get_mut(kin.0).unwrap();
        c.feelings.stress = crate::STRESS_MAX;
        w.step();
        if get(&w, kin).mourns.is_none() {
            break;
        }
        assert!(w.furniture.contains_key(&at(21, 9)));
        assert!(!has(&w, kin, ThoughtKind::LostControl));
    }
    assert!(w.furniture.contains_key(&at(20, 8)));
}

#[test]
fn a_partner_grieves_and_mourns_as_the_closest_kin() {
    let mut w = hall();
    let ids = super::super::testkit::folk(&mut w, 2);
    let (dead, left) = (ids[0], ids[1]);
    w.people.pair(dead.1, left.1);
    w.citizens.get_mut(dead.0).unwrap().pos = at(12, 8);
    dies(&mut w, dead.0);
    assert_eq!(w.grief_for(left.0, dead.1), Some(ThoughtKind::KinDied));
    let r = &w.remains[&dead.1];
    assert_eq!(r.mourners, [(left.0, true)]);
    tomb(&mut w, at(20, 8), at(20, 8));
    until(&mut w, 900, |w| w.remains().is_empty());
    assert_eq!(
        w.mourners_of(dead.1).collect::<Vec<_>>(),
        [(left.0, Tie::Partner)]
    );
}

#[test]
fn a_dug_up_grave_keeps_its_mourners_for_the_next() {
    let (mut w, [dead, kin, friend, _]) = buried();
    w.displace_remains(at(20, 8), at(21, 8));
    assert_eq!(w.mourners_of(dead.1).count(), 2);
    assert_eq!(w.mourning.graves[&dead.1].at, None);
    w.assign_mourning();
    assert!(w.mourning.visits.is_empty(), "no grave to stand at");
    until(&mut w, 900, |w| w.remains().is_empty());
    until(&mut w, 900, |w| {
        w.mourning_at(kin.0).is_some() && w.mourning_at(friend.0).is_some()
    });
}

#[test]
fn a_visit_is_saved_and_goes_on_the_same() {
    let (mut w, [_, kin, ..]) = buried();
    until(&mut w, 800, |w| get(w, kin).mourns.is_some());
    let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    for _ in 0..4 * DAY {
        w.step();
        back.step();
        assert_eq!(back.state_hash(), w.state_hash());
    }
    assert!(has(&back, kin, ThoughtKind::VisitedGrave));
}

#[test]
fn a_grave_of_an_older_save_is_mourned_too() {
    let (w, [dead, kin, friend, _]) = buried();
    for version in [103, 108, 109] {
        let mut old = World::load_bytes(&w.save_bytes_as(version)).expect("loads");
        let all: Vec<_> = old.mourners_of(dead.1).map(|m| m.0).collect();
        assert_eq!(all, [kin.0, friend.0]);
        assert_eq!(old.died_at(dead.1), None);
        let most = (OLD_GRAVES_DAYS + 2) * DAY;
        until(&mut old, most as u32, |w| w.mourning_at(kin.0).is_some());
    }
}

#[test]
fn without_an_open_gathering_nobody_is_looked_for() {
    let (mut w, _) = mourned();
    w.record_searches(true);
    w.rebuild_mourning();
    assert_eq!(w.mourning.soonest, u64::MAX);
    w.assign_mourning();
    assert!(w.take_search_visits().is_empty());
    assert_eq!(w.mourning.fingerprint(), Mourning::default().fingerprint());
}
