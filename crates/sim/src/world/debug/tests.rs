use super::*;
use crate::save::ELECTION_VERSION;
use crate::world::Mech;
use crate::world::mechanism::Held;
use crate::world::testkit::{Z, citizen, hall, hostile_colony};
use crate::{
    Allegiance, BodyPart, DigOrder, Event, Folk, Furniture, Labors, MAX_LEVEL, Piece, Register,
    World, Wound, material, save_debug_used,
};

fn act(w: &mut World, action: DebugAction) {
    w.submit(Command::Debug(action));
    w.apply_pending();
}

fn event(w: &mut World, event: DebugEvent) {
    assert_eq!(w.debug_blocked(event), None, "{event:?}");
    act(w, DebugAction::Event(event));
}

#[test]
fn an_empty_fort_blocks_every_event_and_a_blocked_one_does_nothing() {
    let mut w = hall();
    for e in DebugEvent::ALL {
        assert_eq!(w.debug_blocked(e), Some("nobody in the fort"), "{e:?}");
    }
    act(&mut w, DebugAction::Event(DebugEvent::Raid));
    assert!(!w.debug_used());
    citizen(&mut w, 1, 1);
    assert_eq!(
        w.debug_blocked(DebugEvent::Caravan),
        Some("no town can reach the fort")
    );
    assert_eq!(w.debug_blocked(DebugEvent::Rain), Some("no climate here"));
    assert_eq!(
        w.debug_blocked(DebugEvent::Birth),
        Some("no adult can have a child")
    );
}

#[test]
fn a_called_raid_caravan_or_newcomers_arrive_at_once() {
    for e in [DebugEvent::Raid, DebugEvent::Siege] {
        let mut w = hostile_colony(-80, 6);
        event(&mut w, e);
        assert!(w.under_raid(), "{e:?}");
        assert!(w.world_map.parties.is_empty(), "{e:?}");
        assert_eq!(w.debug_blocked(e), Some("a raid is already out"));
        w.step();
        w.check_invariants().unwrap();
    }
    let mut w = hostile_colony(0, 6);
    event(&mut w, DebugEvent::Newcomers);
    assert!(w.petitions().iter().any(|p| p.asked()));
    event(&mut w, DebugEvent::Caravan);
    assert!(w.events().iter().any(|e| matches!(
        e,
        Event::CaravanArrived { .. } | Event::CaravanTurnedAway { .. }
    )));
    w.step();
    w.check_invariants().unwrap();
}

#[test]
fn weather_can_be_forced_for_the_day() {
    let mut w = hostile_colony(0, 2);
    for (e, sky) in [
        (DebugEvent::Rain, Weather::Rain),
        (DebugEvent::Snow, Weather::Snow),
        (DebugEvent::ClearSky, Weather::Clear),
    ] {
        if w.weather() != sky {
            event(&mut w, e);
        }
        assert_eq!(w.weather(), sky);
        assert_eq!(w.debug_blocked(e), Some("already so"));
    }
}

#[test]
fn a_birth_a_mood_a_theft_an_assault_and_an_election_happen_when_called() {
    let mut w = hall();
    w.people = Register::genesis(5, &[(Folk::Men, Allegiance::Independent)]).0;
    let folk: Vec<_> = (0..3)
        .map(|p| (w.add_citizen(Pos::new(p as i32, 0, Z), Some(p)), p))
        .collect();
    w.people.pair(0, 1);
    let before = w.citizens().iter().count();
    event(&mut w, DebugEvent::Birth);
    assert_eq!(w.citizens().iter().count(), before + 1);

    act(
        &mut w,
        DebugAction::Skill {
            citizen: folk[0].0,
            labor: crate::skills::labor_index(Labors::SMITHING) as u8,
            level: MAX_LEVEL,
        },
    );
    event(&mut w, DebugEvent::StrangeMood);
    assert_eq!(
        w.debug_blocked(DebugEvent::StrangeMood),
        Some("a strange mood is already on")
    );

    event(&mut w, DebugEvent::Election);
    assert!(w.holder(crate::Post::Leader).is_some());

    assert_eq!(
        w.debug_blocked(DebugEvent::Theft),
        Some("nobody is near stored goods")
    );
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(1, 1, Z)),
        on: true,
    });
    act(
        &mut w,
        DebugAction::Goods {
            at: Pos::new(1, 1, Z),
            material: material::FOOD,
            amount: 10,
        },
    );
    let seen = w.events().len();
    event(&mut w, DebugEvent::Theft);
    event(&mut w, DebugEvent::Assault);
    assert!(w.events().len() > seen);
    w.step();
    w.check_invariants().unwrap();
}

#[test]
fn things_are_placed_healed_and_killed() {
    let mut w = hall();
    let at = Pos::new(3, 3, Z);
    for animal in [None, Some(Species::ALL[0])] {
        act(
            &mut w,
            DebugAction::Spawn {
                at,
                animal,
                tame: false,
            },
        );
    }
    assert_eq!(w.citizens().iter().count(), 1);
    assert_eq!(w.animals().iter().count(), 1);
    act(
        &mut w,
        DebugAction::Goods {
            at,
            material: material::WOOD,
            amount: 50,
        },
    );
    assert_eq!(w.stock(material::WOOD), 50);
    act(
        &mut w,
        DebugAction::Items {
            at,
            kind: ItemKind::ALL[0],
            material: material::METAL,
            count: u16::MAX,
        },
    );
    assert_eq!(w.items().iter().count(), usize::from(MOST_ITEMS));

    let (id, _) = w.citizens.iter().next().unwrap();
    w.citizens.get_mut(id).unwrap().body = crate::Body::wounded_for_tests();
    let area = Area::new(Pos::new(0, 0, Z), Pos::new(15, 15, Z));
    act(&mut w, DebugAction::Heal { area });
    assert_eq!(w.citizens.get(id).unwrap().body, Default::default());
    act(&mut w, DebugAction::Kill { area });
    assert_eq!(w.citizens().iter().count(), 0);
    assert_eq!(w.animals().iter().count(), 0);
    w.check_invariants().unwrap();
}

#[test]
fn a_citizens_needs_and_mood_can_be_set() {
    let mut w = hall();
    let id = citizen(&mut w, 1, 1);
    let value = Need::Thirst.def().critical;
    act(
        &mut w,
        DebugAction::Need {
            citizen: id,
            need: Need::Thirst,
            value,
        },
    );
    act(
        &mut w,
        DebugAction::Stress {
            citizen: id,
            stress: u16::MAX,
        },
    );
    let c = w.citizens.get(id).unwrap();
    assert_eq!(c.needs.get(Need::Thirst), value);
    assert_eq!(c.feelings.stress, crate::STRESS_MAX);
}

#[test]
fn fire_water_and_magma_are_filled_and_taken_away() {
    let mut w = hall();
    let p = Pos::new(5, 5, Z);
    let area = Area::single(p);
    act(&mut w, DebugAction::Water { area, on: true });
    assert!(w.water_depth(p) > 0);
    act(&mut w, DebugAction::Water { area, on: false });
    assert_eq!(w.water_depth(p), 0);
    act(&mut w, DebugAction::Magma { area, on: true });
    assert!(w.magma_depth(p) > 0);
    act(&mut w, DebugAction::Magma { area, on: false });
    assert_eq!(w.magma_depth(p), 0);
    act(&mut w, DebugAction::Fire { area, on: false });
    assert!(w.fires().is_empty());
}

#[test]
fn finishing_work_digs_and_builds_everything_planned() {
    let mut w = hall();
    citizen(&mut w, 1, 1);
    let rock = Pos::new(41, 5, Z);
    let bed = Pos::new(8, 8, Z);
    w.submit(Command::Designate {
        area: Area::single(rock),
        order: DigOrder::new(DigKind::Floor),
    });
    w.submit(Command::AddGoods {
        at: Pos::new(2, 2, Z),
        material: material::WOOD,
        amount: 20,
    });
    w.submit(Command::PlanPiece {
        area: Area::single(bed),
        piece: Piece::Furniture(Furniture::Bed),
        materials: Default::default(),
    });
    w.apply_pending();
    assert!(!w.sites.is_empty());
    act(&mut w, DebugAction::FinishWork);
    assert!(w.jobs.iter().all(|(_, j)| j.blueprint));
    assert!(w.sites.is_empty());
    assert_eq!(w.map.get(rock).unwrap().shape(), crate::Shape::Floor);
    w.step();
    w.check_invariants().unwrap();
}

#[test]
fn the_whole_map_can_be_shown() {
    let mut w = hall();
    citizen(&mut w, 1, 1);
    let dark = Pos::new(60, 60, Z);
    assert!(!w.map.get(dark).unwrap().revealed());
    act(&mut w, DebugAction::Reveal);
    assert!(w.map.get(dark).unwrap().revealed());
}

#[test]
fn a_debug_action_marks_the_save_and_older_saves_load_unmarked() {
    let mut w = hall();
    citizen(&mut w, 1, 1);
    let marked = |bytes: &[u8]| save_debug_used(&bytes[..8], *bytes.last().unwrap());
    assert!(!marked(&w.save_bytes()));
    let old = World::load_bytes(&w.save_bytes_as(ELECTION_VERSION)).unwrap();
    assert!(!old.debug_used());
    assert_eq!(old.state_hash(), w.state_hash());

    act(&mut w, DebugAction::Jump);
    assert!(w.debug_used());
    let bytes = w.save_bytes();
    assert!(marked(&bytes));
    assert!(World::load_bytes(&bytes).unwrap().debug_used());
}

#[test]
fn bodies_in_a_save_do_not_set_the_debug_mark() {
    let mut w = hall();
    let (cid, _) = crate::world::testkit::folk(&mut w, 4)[1];
    w.people.set_age(1, 40);
    w.kill(cid, crate::Death::Bled);
    assert_eq!(w.remains().len(), 1);
    let marked = |bytes: &[u8]| save_debug_used(&bytes[..8], *bytes.last().unwrap());
    let bytes = w.save_bytes();
    assert!(!marked(&bytes));
    let back = World::load_bytes(&bytes).unwrap();
    assert!(!back.debug_used());
    assert_eq!(back.state_hash(), w.state_hash());
}

#[test]
fn a_called_raid_and_the_beasts_are_healed_and_killed_for_real() {
    let mut w = hostile_colony(-80, 6);
    event(&mut w, DebugEvent::Raid);
    let raiders: Vec<_> = w
        .raiders
        .iter()
        .map(|(id, r)| (id, r.person, r.pos))
        .collect();
    assert!(!raiders.is_empty());
    let hurt = raiders[0].0;
    w.raiders.get_mut(hurt).unwrap().body = crate::Body::wounded_for_tests();
    let area = Area::single(raiders[0].2);
    act(&mut w, DebugAction::Heal { area });
    assert_eq!(w.raiders.get(hurt).unwrap().body, Default::default());
    for &(_, _, pos) in &raiders {
        act(
            &mut w,
            DebugAction::Kill {
                area: Area::single(pos),
            },
        );
    }
    assert!(w.raiders.is_empty() && w.bands.is_empty() && !w.raid_out());
    for &(_, person, _) in &raiders {
        assert!(!w.people.get(person).alive());
    }

    let at = w.citizens().iter().next().unwrap().1.pos;
    w.wake_demon(at);
    w.put_beast_for_tests(at);
    let size = w.monsters.list[1].size;
    w.monsters.list[1]
        .body
        .hurt_part(BodyPart::Leg, Wound::Cut, size / 2);
    let area = Area::single(at);
    act(&mut w, DebugAction::Heal { area });
    assert_eq!(w.monsters.list[1].body, Default::default());
    let seen = w.events().len();
    act(&mut w, DebugAction::Kill { area });
    assert!(w.monsters.list.is_empty());
    assert!(w.people.lore.beasts.last().unwrap().slain.is_some());
    let slain = w.events()[seen..]
        .iter()
        .filter(|e| matches!(e, Event::MonsterSlain { .. }));
    assert_eq!(slain.count(), 2);
    w.step();
    w.check_invariants().unwrap();
}

#[test]
fn guests_traders_the_waiting_and_the_held_die_too() {
    let mut w = hostile_colony(0, 6);
    event(&mut w, DebugEvent::Newcomers);
    let petition = w.petitions()[0].clone();
    // From any town: the party may be all the grown people of its own.
    let mut others = (0..w.world_map().settlements.len() as u16)
        .flat_map(|t| w.people.adults_at(crate::Home::Town(t)))
        .filter(|p| !petition.party.members.contains(p))
        .collect::<Vec<_>>()
        .into_iter();
    let at = w.citizens().iter().next().unwrap().1.pos;
    let party = |p| {
        let mut party = petition.party.clone();
        party.members = vec![p];
        party
    };
    let guest = others.next().unwrap();
    let trader = others.next().unwrap();
    let jailed = others.next().unwrap();
    let caged = others.next().unwrap();
    w.begin_stay_for_tests(party(guest), crate::VisitorKind::Performer, at);
    w.begin_visit_for_tests(&party(trader), at);
    w.prisoners.push(crate::Prisoner {
        person: jailed,
        cell: at,
        until: u64::MAX,
    });
    let mut trap = crate::Trap::new(crate::MechKind::CageTrap);
    trap.held = Some(Held::Raider(caged));
    w.mechs.insert(at, Mech::Trap(trap));

    let pen = Pos::new(at.x + 1, at.y, at.z);
    let mut trap = crate::Trap::new(crate::MechKind::CageTrap);
    trap.held = Some(Held::Beast(crate::Species::Fernstag));
    w.mechs.insert(pen, Mech::Trap(trap));
    let animals = w.animals().iter().count();
    let carcasses = |w: &World| {
        w.piles()
            .values()
            .filter(|g| g.material == material::CARCASS)
            .map(|g| u32::from(g.amount))
            .sum::<u32>()
    };
    let before = carcasses(&w);
    act(
        &mut w,
        DebugAction::Kill {
            area: Area::single(pen),
        },
    );
    assert!(w.trap_at(pen).unwrap().held.is_none());
    assert!(carcasses(&w) > before && w.animals().iter().count() <= animals);

    let spot = w.stay_spot().unwrap_or(at);
    for p in [spot, at, petition.at] {
        act(
            &mut w,
            DebugAction::Kill {
                area: Area::single(p),
            },
        );
    }
    assert!(w.stay().is_none() && w.visit().is_none());
    assert!(w.petitions().is_empty() && w.prisoners().is_empty());
    for p in [guest, trader, jailed, caged]
        .into_iter()
        .chain(petition.party.members)
    {
        assert!(!w.people.get(p).alive(), "{p}");
    }
}
