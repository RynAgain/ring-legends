use std::collections::BTreeSet;

use super::super::testkit::{self, Z};
use super::*;
use crate::{ATLAS_SIZES, Atlas, WorldMap};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A hall in a world with years behind it, founded in its last one.
fn lived_in() -> World {
    let mut w = testkit::hall();
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let site = (0..a.size * a.size)
        .map(|i| (i % a.size, i / a.size))
        .find(|&(x, y)| a.can_settle(x, y) && WorldMap::new(&a, (x, y)).days_away[0].is_some())
        .expect("a site");
    w.set_world_map(WorldMap::new(&a, site));
    w.set_people(a.people.clone());
    let year = w.people.history.entries().last().map_or(0, |e| e.year);
    let founded = Happened::ColonyFounded {
        x: 1,
        y: 2,
        people: 7,
    };
    w.people.history.push(year, founded);
    w.people
        .history
        .push(year, Happened::BeastSlain { beast: 0 });
    w
}

fn made(w: &mut World, tick: u64) -> Statue {
    w.tick = tick;
    let id = w.make_item(at(3, 3), ItemKind::Statue, material::STONE, 0, None);
    w.statue(id).cloned().expect("it shows something")
}

#[test]
fn statues_show_what_the_colony_knows_and_often_its_own_deeds() {
    let mut w = lived_in();
    testkit::citizen(&mut w, 1, 1);
    w.fill_for_tests(30);
    let all: Vec<Statue> = (0..200).map(|t| made(&mut w, t)).collect();
    let names = w.record_names();
    let known = crate::Known::of(&names, true);
    let told: BTreeSet<String> = (w.people.history.entries().iter())
        .filter(|e| known.sees(e))
        .map(|e| short(&plain(&e.sentence(&names))))
        .collect();
    for s in &all {
        assert!(told.contains(&s.line), "{}", s.line);
        assert!(s.line.len() <= LINE_LEN + 3, "{}", s.line);
    }
    let of = |f: fn(&Likeness) -> bool| all.iter().filter(|s| f(&s.shows)).count();
    assert!(of(|s| matches!(s, Likeness::Person(..))) > 20);
    assert!(of(|s| matches!(s, Likeness::Beast(..) | Likeness::Fight(..))) > 20);
    let own: Vec<String> = (w.people.history.entries().iter())
        .skip_while(|e| !matches!(e.what, Happened::ColonyFounded { .. }))
        .map(|e| short(&plain(&e.sentence(&names))))
        .collect();
    let own = all.iter().filter(|s| own.contains(&s.line)).count();
    assert!(own > 60, "{own} of its own");
    let poses: BTreeSet<_> = all.iter().map(|s| format!("{:?}", s.shows)).collect();
    assert!(poses.len() > 6, "{poses:?}");
}

#[test]
fn a_world_without_a_past_shows_the_founding() {
    let mut w = testkit::hall();
    let s = made(&mut w, 5);
    assert_eq!(s.line, "The colony was founded here");
    assert_eq!(s.shows, Likeness::Person(Folk::Men, Pose::Leading));
}

#[test]
fn what_it_shows_stays_with_it_through_a_save_and_until_it_is_gone() {
    let mut w = lived_in();
    let plain = w.state_hash();
    let shows = Likeness::Beast(BeastKind::Roc);
    w.put_statue_for_tests(at(4, 4), material::GOLD, shows, 3);
    assert_eq!(w.statue_at(at(4, 4)).unwrap().shows, shows);
    assert!(w.items_at(at(4, 4)).is_empty());
    assert_ne!(w.state_hash(), plain);
    let mut w = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(w.statue_at(at(4, 4)).unwrap().shows, shows);
    let id = w.placed[&at(4, 4)];
    w.drop_furniture(at(4, 4));
    w.forget_statues();
    assert_eq!(w.statue(id).unwrap().shows, shows, "taken down");
    w.lift_item(id);
    w.items.remove(id);
    w.forget_statues();
    assert!(w.statues.is_empty());
}

#[test]
fn a_statue_ordered_from_the_build_menu_is_set_up_from_its_item() {
    let mut w = testkit::hall();
    let shows = Likeness::Person(Folk::Dwarf, Pose::Making);
    let id = w.lay_statue_for_tests(at(2, 2), material::MARBLE, shows, 0);
    let who = testkit::citizen(&mut w, 3, 2);
    w.citizens.get_mut(who).unwrap().labors = crate::Labors::ALL;
    w.submit(crate::Command::PlanFurniture {
        area: crate::Area::single(at(8, 5)),
        furniture: crate::Furniture::Statue,
    });
    for _ in 0..2_000 {
        w.step();
        if w.statue_at(at(8, 5)).is_some() {
            break;
        }
    }
    assert_eq!(w.placed.get(&at(8, 5)), Some(&id));
    assert_eq!(w.statue_at(at(8, 5)).unwrap().shows, shows);
}

fn zone_of(w: &mut World, kind: crate::ZoneKind) -> crate::ZoneId {
    w.submit(crate::Command::SetZone {
        area: crate::Area::new(at(3, 3), at(9, 9)),
        zone: Some(kind),
    });
    w.apply_pending();
    w.zones().iter().next().expect("a zone").0
}

#[test]
fn a_statue_adds_to_its_room_the_beauty_around_it_and_the_wealth_of_the_fort() {
    let mut w = testkit::hall();
    let zone = zone_of(&mut w, crate::ZoneKind::ThroneRoom);
    let value = |w: &World| w.room_value(w.zones().get(zone).unwrap());
    let (w_, _, _) = w.map.size();
    let beauty = |w: &World, p: Pos| w.beauty_grid(Z)[(p.y * w_ + p.x) as usize];
    let points = |w: &World, p: Pos| {
        let i = w.items.get(w.placed[&p]).unwrap();
        statue_points(i.material, i.quality)
    };
    let (bare, worth) = (value(&w), w.wealth());
    let shows = Likeness::Person(Folk::Elf, Pose::Ruling);
    w.put_statue_for_tests(at(5, 5), material::MARBLE, shows, 0);
    let marble = points(&w, at(5, 5));
    assert_eq!(value(&w), bare + marble);
    assert!(beauty(&w, at(7, 7)) > 0 && beauty(&w, at(5, 5)) == beauty(&w, at(7, 7)));
    assert_eq!(beauty(&w, at(8, 5)), 0, "too far");
    assert!(w.wealth() > worth);
    w.put_statue_for_tests(at(6, 8), material::SYLUVEL, shows, 0);
    let fine = points(&w, at(6, 8));
    assert!(marble > 0 && fine > 0);
    assert_eq!(value(&w), bare + marble + fine);
    w.put_statue_for_tests(at(12, 5), material::GOLD, shows, 0);
    assert_eq!(value(&w), bare + marble + fine, "outside the room");
    w.drop_furniture(at(5, 5));
    assert_eq!(value(&w), bare + fine);
}

#[test]
fn points_rise_with_the_material_and_with_the_cut() {
    let worth = |m| statue_points(m, Quality::Plain);
    let order = [
        material::STONE,
        material::MARBLE,
        material::GOLD,
        material::SYLUVEL,
    ];
    assert!(order.windows(2).all(|m| worth(m[0]) < worth(m[1])));
    let cuts: Vec<u32> = [Quality::Plain, Quality::Masterwork]
        .map(|q| statue_points(material::STONE, q))
        .to_vec();
    assert!(cuts[0] < cuts[1]);
}

/// What `who` thinks of the place at each look over `days` from now on.
fn glad_days(w: &mut World, who: crate::CitizenId, days: u64) -> Vec<crate::ThoughtKind> {
    use crate::ThoughtKind::{FinePlace, GrandPlace};
    let mut found = Vec::new();
    let mut held = false;
    let from = w.tick;
    for tick in (from..from + days * crate::DAY_TICKS).step_by(25) {
        w.tick = tick;
        let feelings = &mut w.citizens.get_mut(who).unwrap().feelings;
        feelings.thoughts.retain(|t| t.until > tick);
        w.feel_place(who, tick);
        let thoughts = &w.citizens.get(who).unwrap().feelings.thoughts;
        let now = (thoughts.iter()).find(|t| matches!(t.kind, FinePlace | GrandPlace));
        if let Some(t) = now.filter(|_| !held) {
            found.push(t.kind);
        }
        held = now.is_some();
    }
    found
}

#[test]
fn a_fine_place_gladdens_a_little_and_once_in_three_days() {
    use crate::ThoughtKind::{FinePlace, GrandPlace};
    let mut w = testkit::hall();
    let who = testkit::citizen(&mut w, 6, 6);
    zone_of(&mut w, crate::ZoneKind::Tavern);
    assert_eq!(glad_days(&mut w, who, 9), [], "a plain tavern");
    let shows = Likeness::Beast(BeastKind::Giant);
    w.put_statue_for_tests(at(4, 4), material::SYLUVEL, shows, 0);
    w.put_statue_for_tests(at(8, 4), material::SYLUVEL, shows, 0);
    assert_eq!(glad_days(&mut w, who, 9), [FinePlace; 3]);
    for x in 3..=9 {
        w.put_statue_for_tests(at(x, 9), material::SYLUVEL, shows, 0);
    }
    assert_eq!(glad_days(&mut w, who, 9), [GrandPlace; 3]);
    assert_eq!((FinePlace.weight(), GrandPlace.weight()), (1, 2));
}

#[test]
fn passing_statues_outside_a_room_gladdens_and_sleep_or_a_full_mind_does_not() {
    use crate::ThoughtKind::FinePlace;
    let mut w = testkit::hall();
    let who = testkit::citizen(&mut w, 20, 6);
    assert_eq!(glad_days(&mut w, who, 3), []);
    let shows = Likeness::Beast(BeastKind::Giant);
    w.put_statue_for_tests(at(18, 4), material::SYLUVEL, shows, 0);
    w.put_statue_for_tests(at(22, 4), material::SYLUVEL, shows, 0);
    assert_eq!(glad_days(&mut w, who, 3), [FinePlace]);
    w.citizens.get_mut(who).unwrap().pos = at(25, 6);
    assert_eq!(glad_days(&mut w, who, 3), [], "too far to see");
    w.citizens.get_mut(who).unwrap().pos = at(20, 6);
    let c = w.citizens.get_mut(who).unwrap();
    c.errand = Some(crate::Errand {
        need: crate::Need::Sleep,
        at: c.pos,
    });
    assert!(w.asleep(who));
    assert_eq!(glad_days(&mut w, who, 3), [], "asleep");
}

#[test]
fn a_room_is_called_by_its_value() {
    use crate::{FINE_ROOM, GRAND_ROOM, SPLENDID_ROOM, Worth};
    let words =
        [0, FINE_ROOM - 1, FINE_ROOM, GRAND_ROOM - 1, GRAND_ROOM].map(|v| Worth::of(v).word());
    assert_eq!(words, ["plain", "plain", "fine", "fine", "grand"]);
    assert_eq!(Worth::of(SPLENDID_ROOM - 1), Worth::Grand);
    assert_eq!(Worth::of(SPLENDID_ROOM), Worth::Splendid);
}
