use super::*;
use crate::world::fight::tests::{M, Z as FIELD, scene};
use crate::world::testkit::{Z, citizen, hall};
use crate::{BodyPart, CitizenId, Command, DebugAction, DebugEvent, Labors, Species};

const LEG: BodyPart = BodyPart::Leg;

fn cut(w: &mut World, cid: CitizenId, points: u8) {
    w.citizens
        .get_mut(cid)
        .unwrap()
        .body
        .hurt_part(LEG, Wound::Cut, points);
}

/// Somebody with a cut of `points` walks from x 2 to x 32 along row 3.
fn walker(points: u8) -> (World, CitizenId) {
    let mut w = hall();
    // Past the turn of the day, when a cut may clot.
    w.tick = 1;
    let cid = citizen(&mut w, 2, 3);
    let c = w.citizens.get_mut(cid).unwrap();
    c.labors = Labors::NONE;
    c.path = (3..=32).rev().map(|x| Pos::new(x, 3, Z)).collect();
    if points > 0 {
        cut(&mut w, cid, points);
    }
    (w, cid)
}

fn walk_on(w: &mut World, cid: CitizenId, x: i32) {
    for _ in 0..240 {
        if w.citizens.get(cid).unwrap().pos.x >= x {
            return;
        }
        w.step();
    }
    panic!("never got to {x}");
}

/// Tiles of row 3 with blood, and all of it.
fn on_row(w: &World) -> (usize, u32) {
    let row = w.blood().iter().filter(|(p, _)| p.y == 3);
    (
        row.clone().count(),
        row.map(|(_, m)| u32::from(m.amount)).sum(),
    )
}

#[test]
fn who_bleeds_leaves_a_trail_and_a_deeper_wound_more_of_it() {
    let trails: Vec<_> = [0, 2, 3, 4]
        .map(|points| {
            let (mut w, cid) = walker(points);
            walk_on(&mut w, cid, 31);
            on_row(&w)
        })
        .to_vec();
    assert_eq!(trails[0], (0, 0));
    let (light, bad, grave) = (trails[1], trails[2], trails[3]);
    assert!((4..=14).contains(&light.0), "every few tiles: {light:?}");
    assert!(bad.0 >= 29 && grave.0 >= 29, "every tile: {trails:?}");
    assert!(light.1 * 3 < bad.1 && bad.1 * 3 < grave.1 * 2, "{trails:?}");
}

#[test]
fn a_trail_ends_where_the_bleeding_does() {
    let (mut w, cid) = walker(4);
    walk_on(&mut w, cid, 15);
    w.citizens.get_mut(cid).unwrap().body.bind(5);
    walk_on(&mut w, cid, 31);
    let last = w.blood().keys().map(|p| p.x).max();
    assert!((14..=16).contains(&last.unwrap()), "{last:?}");
}

#[test]
fn blood_gathers_under_who_lies_bleeding_and_under_who_dies() {
    let mut w = hall();
    let cid = citizen(&mut w, 5, 5);
    let at = Pos::new(5, 5, Z);
    w.citizens.get_mut(cid).unwrap().labors = Labors::NONE;
    cut(&mut w, cid, 3);
    let amounts: Vec<u8> = (0..4)
        .map(|_| {
            for _ in 0..35 {
                w.tick += 1;
                w.run_blood();
            }
            w.blood()[&at].amount
        })
        .collect();
    assert!(
        amounts[0] < amounts[1] && amounts[1] < amounts[2],
        "{amounts:?}"
    );
    assert!(amounts[3] >= POOL_AT, "{amounts:?}");

    let other = citizen(&mut w, 20, 5);
    w.kill(other, Death::Slain);
    assert_eq!(w.blood()[&Pos::new(20, 5, Z)].amount, POOL_AT);
    let old = citizen(&mut w, 22, 5);
    w.kill(old, Death::OldAge);
    assert!(!w.blood().contains_key(&Pos::new(22, 5, Z)));
}

#[test]
fn a_blow_splashes_and_a_burn_does_not() {
    let mut w = hall();
    let hurt = |w: &mut World, x, wound, points| {
        let cid = citizen(w, x, 5);
        w.injure(cid, LEG, wound, points, Death::Slain);
        w.blood().get(&Pos::new(x, 5, Z)).map_or(0, |m| m.amount)
    };
    assert_eq!(hurt(&mut w, 1, Wound::Burn, 3), 0);
    let light = hurt(&mut w, 3, Wound::Cut, 1);
    let deep = hurt(&mut w, 5, Wound::Cut, 4);
    let blunt = hurt(&mut w, 7, Wound::Break, 4);
    assert!(light > 0 && light < SPLASH_AT);
    assert!((SPLASH_AT..POOL_AT).contains(&deep));
    assert!(blunt > 0 && blunt < deep);
}

fn lie(w: &mut World, x: i32, amount: u8) -> Pos {
    let p = Pos::new(x, 9, Z);
    w.add_blood(p, BloodKind::Blood, amount);
    p
}

fn days_pass(w: &mut World, days: u64) {
    for _ in 0..days * DAY_TICKS {
        w.tick += 1;
        w.run_blood();
    }
}

#[test]
fn drops_go_in_a_day_splashes_in_three_and_pools_in_five_and_dry_before() {
    let mut w = hall();
    let drop = lie(&mut w, 1, 1);
    let splash = lie(&mut w, 2, SPLASH_AT);
    let pool = lie(&mut w, 3, POOL_AT);
    let mut looks = vec![0];
    days_pass(&mut w, 1);
    assert!(!w.blood().contains_key(&drop));
    looks.push(w.blood_seen()[&pool].dry);
    days_pass(&mut w, 1);
    assert!(w.blood().contains_key(&splash));
    days_pass(&mut w, 1);
    assert!(!w.blood().contains_key(&splash));
    looks.push(w.blood_seen()[&pool].dry);
    days_pass(&mut w, 1);
    looks.push(w.blood_seen()[&pool].dry);
    assert_eq!(looks, [0, 0, 2, 3], "it dries");
    days_pass(&mut w, 1);
    assert!(w.blood().is_empty());
}

#[test]
fn rain_washes_open_ground_sooner_and_not_under_a_roof() {
    let mut w = scene(1, 0);
    w.submit(Command::Debug(DebugAction::Event(DebugEvent::Rain)));
    w.apply_pending();
    assert_eq!(w.weather(), crate::world::Weather::Rain);
    let open = Pos::new(3, 3, FIELD);
    let under = Pos::new(6, 3, FIELD);
    let stone = crate::Tile::new(crate::material::STONE, Shape::Floor);
    w.map.set(under.offset(0, 0, 1), stone);
    for p in [open, under] {
        w.add_blood(p, BloodKind::Blood, SPLASH_AT);
    }
    let left = DAY_TICKS - w.tick % DAY_TICKS - 1;
    for _ in 0..left {
        w.tick += 1;
        w.run_blood();
    }
    assert!(!w.blood().contains_key(&open), "{left} ticks of rain");
    assert!(w.blood().contains_key(&under));
}

#[test]
fn fresh_snow_covers_it() {
    let mut w = scene(1, 0);
    w.submit(Command::Debug(DebugAction::Event(DebugEvent::Snow)));
    w.apply_pending();
    assert_eq!(w.weather(), crate::world::Weather::Snow);
    let open = Pos::new(3, 3, FIELD);
    w.add_blood(open, BloodKind::Blood, POOL_AT);
    for _ in w.tick % DAY_TICKS..DAY_TICKS - 1 {
        w.tick += 1;
        w.run_blood();
    }
    assert!(w.blood().is_empty());
}

#[test]
fn a_trail_is_cleaned_when_ordered_and_only_then() {
    let (mut w, cid) = walker(3);
    walk_on(&mut w, cid, 12);
    w.citizens.get_mut(cid).unwrap().body.bind(5);
    let (tiles, _) = on_row(&w);
    assert!(tiles > 8);
    citizen(&mut w, 2, 5);
    for _ in 0..60 {
        w.step();
        assert!(w.citizens().iter().all(|(_, c)| c.clean.is_none()));
    }
    assert_eq!(on_row(&w).0, tiles);
    let area = crate::Area::new(Pos::new(0, 3, Z), Pos::new(39, 3, Z));
    w.submit(Command::MarkGore { area, on: true });
    while !w.blood().is_empty() {
        w.step();
        w.check_invariants().unwrap();
        assert!(w.tick < DAY_TICKS * 5 / 2, "{:?}", on_row(&w));
    }
}

#[test]
fn running_water_and_a_dug_out_floor_take_it() {
    let mut w = hall();
    let wet = lie(&mut w, 1, POOL_AT);
    let dug = lie(&mut w, 3, POOL_AT);
    let dry = lie(&mut w, 5, POOL_AT);
    w.fluid.depth.insert(wet, 1);
    w.map
        .set(dug, crate::Tile::new(crate::material::STONE, Shape::Open));
    days_pass(&mut w, 1);
    assert_eq!(w.blood().keys().copied().collect::<Vec<_>>(), [dry]);
    w.add_blood(wet, BloodKind::Blood, 4);
    assert!(!w.blood().contains_key(&wet), "none stays in water");
}

#[test]
fn the_cap_holds_and_the_newest_stay() {
    let mut w = hall();
    for k in 0..BLOOD_CAP as i32 + 1 {
        if k == 200 {
            for m in w.blood.marks.values_mut() {
                m.age = 50;
            }
        }
        w.add_blood(Pos::new(k % 40, k / 40, 7), BloodKind::Blood, 1);
    }
    assert!(w.blood().len() <= BLOOD_CAP);
    assert!(w.blood().len() >= BLOOD_CAP - CAP_CUT);
    let young = w.blood().values().filter(|m| m.age == 0).count();
    assert_eq!(young, BLOOD_CAP + 1 - 200);
}

#[test]
fn beasts_leave_what_they_are_made_of_and_smoke_leaves_nothing() {
    for (stuff, kind) in [
        (Stuff::Fire, Some(BloodKind::Embers)),
        (Stuff::Salt, Some(BloodKind::Dust)),
        (Stuff::Gold, Some(BloodKind::Metal)),
        (Stuff::Obsidian, Some(BloodKind::Glass)),
        (Stuff::Ice, Some(BloodKind::Ice)),
        (Stuff::Blood, Some(BloodKind::Blood)),
        (Stuff::Mist, None),
        (Stuff::Smoke, None),
        (Stuff::Shadow, None),
    ] {
        let mut w = hall();
        let p = Pos::new(9, 9, Z);
        w.place_demon_of(stuff, p);
        w.monsters_bleed_at(p, Wound::Cut, 4);
        assert_eq!(w.blood().get(&p).map(|m| m.kind), kind, "{stuff:?}");
        // It bleeds on where it goes, and for a day.
        let q = p.offset(5, 0, 0);
        w.monsters.list[0].pos = q;
        days_pass(&mut w, 1);
        assert_eq!(w.blood().get(&q).map(|m| m.kind), kind, "{stuff:?}");
        days_pass(&mut w, 1);
        assert!(w.blood.cuts.is_empty());
        let far = q.offset(5, 0, 0);
        w.monsters.list[0].pos = far;
        w.bury_monsters(|_| true);
        assert_eq!(w.blood().get(&far).map(|m| m.kind), kind, "{stuff:?}");
    }
}

#[test]
fn whom_a_beast_mauls_bleeds_and_so_does_a_beast_raiders_strike() {
    let killer = |threat| crate::world::prowl::Killer {
        name: "The hydra".into(),
        cause: crate::DeathCause::Raiding,
        beast: None,
        threat,
    };
    let mut w = scene(0, 2);
    let ids: Vec<_> = w.raiders.iter().map(|(id, r)| (id, r.pos)).collect();
    assert!(!w.maul_raider(ids[0].0, &killer(0), LEG, Wound::Cut, 2));
    assert_eq!(w.blood()[&ids[0].1].amount, 3);
    assert!(w.maul_raider(ids[1].0, &killer(0), BodyPart::Head, Wound::Cut, 50));
    assert!(w.blood()[&ids[1].1].amount >= POOL_AT);

    let mut w = hall();
    let (hop, mammoth) = (Pos::new(3, 9, Z), Pos::new(6, 9, Z));
    let small = w.add_animal(hop, Species::Burrowhop, None);
    let big = w.add_animal(mammoth, Species::Mammoth, None);
    assert!(w.maul_animal(small, "The hydra"));
    assert!(!w.maul_animal(big, "The hydra"), "one wound");
    assert!(w.blood().contains_key(&hop) && w.blood().contains_key(&mammoth));
    assert_eq!(w.blood.cuts.len(), 1, "a giant bleeds on");

    // Raiders alone with a beast: some of the blood is the beast's.
    let mut w = swords();
    let citizens: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
    for id in citizens {
        w.kill(id, Death::OldAge);
    }
    w.place_megabeast(crate::BeastKind::Hydra, Pos::new(M, M + 1, FIELD));
    let bled = (0..600).any(|_| {
        w.step();
        !w.blood.cuts.is_empty()
    });
    assert!(bled, "raiders cut it");
}

#[test]
fn animals_bleed_and_a_big_one_more() {
    let mut w = hall();
    let mut dies = |species, x| {
        let p = Pos::new(x, 9, Z);
        let id = w.add_animal(p, species, None);
        w.kill_animal(id);
        w.blood()[&p].amount
    };
    let small = dies(Species::Burrowhop, 3);
    let big = dies(Species::Mammoth, 6);
    assert!(small < POOL_AT && big > POOL_AT, "{small} {big}");
    let p = Pos::new(9, 9, Z);
    let wolf = w.add_animal(p, Species::DireWolf, None);
    w.trap_giants(p, 1);
    w.animals.get_mut(wolf).expect("lives").pos = p.offset(4, 0, 0);
    days_pass(&mut w, 1);
    assert!(w.blood().contains_key(&p.offset(4, 0, 0)));
}

/// A raid of eight with swords on twelve.
fn swords() -> World {
    let mut w = scene(12, 8);
    for i in 0..w.raiders.slot_count() {
        let id = w.raiders.id_at(i).unwrap();
        w.raiders.get_mut(id).unwrap().gear.push(crate::Gear {
            kind: crate::ItemKind::Sword,
            material: crate::material::IRON_BAR,
        });
    }
    w
}

/// A raid, and one a beast walks into: the same with blood on the ground and without.
#[test]
fn a_fight_ends_the_same_with_and_without_blood() {
    for beast in [false, true] {
        ends_the_same(beast);
    }
}

fn ends_the_same(beast: bool) {
    let [mut with, mut without] = [(); 2].map(|()| {
        let mut w = swords();
        if beast {
            w.place_megabeast(crate::BeastKind::Hydra, Pos::new(M, M + 2, FIELD));
        }
        w
    });
    without.stop_blood_for_tests();
    let mut most = 0;
    for _ in 0..1_500 {
        with.step();
        without.step();
        most = most.max(with.blood().len());
        assert_eq!(with.events(), without.events(), "tick {}", with.tick);
    }
    assert!(most > 10, "{most} tiles: they did not fight");
    assert!(without.blood().is_empty());
    with.stop_blood_for_tests();
    assert_eq!(with.state_hash(), without.state_hash());
}

#[test]
fn blood_and_cuts_are_in_the_save_and_the_hash() {
    let mut w = hall();
    let p = lie(&mut w, 4, 5);
    w.place_demon_of(Stuff::Fire, p);
    let before = w.state_hash();
    w.monsters_bleed_at(p, Wound::Cut, 3);
    assert_ne!(w.state_hash(), before);
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.blood(), w.blood());
    assert_eq!(back.blood.cuts, w.blood.cuts);
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.blood_seen().len(), 1, "seen at once");
}

#[test]
fn old_marks_of_the_crushed_load_as_pools_of_their_age() {
    let mut w = hall();
    w.tick = 30 * DAY_TICKS;
    let (new, old) = (Pos::new(3, 3, Z), Pos::new(6, 3, Z));
    w.gore.insert(new, 28 * DAY_TICKS);
    w.gore.insert(old, 20 * DAY_TICKS);
    w.scrub.extend([new, old]);
    for version in [89, 109, 110] {
        let mut back = World::load_bytes(&w.save_bytes_as(version)).expect("an old save loads");
        let want = BloodMark {
            kind: BloodKind::Blood,
            amount: MOST_BLOOD,
            age: 2 * DAY_TICKS as u16,
        };
        assert_eq!(back.blood().iter().collect::<Vec<_>>(), [(&new, &want)]);
        assert_eq!(back.scrub_marks().iter().collect::<Vec<_>>(), [&new]);
        assert!(back.gore.is_empty());
        back.step();
    }
}

#[test]
fn what_is_seen_changes_in_batches() {
    let mut w = swords();
    let (mut changed, mut shown, mut before) = (0, 0, w.blood().clone());
    let mut version = w.blood_version();
    for _ in 0..600 {
        w.step();
        changed += u32::from(*w.blood() != before);
        before = w.blood().clone();
        shown += u32::from(w.blood_version() != version);
        version = w.blood_version();
    }
    assert!(changed > 60, "{changed}");
    assert!(shown <= 60, "{shown}");
}
