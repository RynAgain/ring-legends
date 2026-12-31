//! M8 gate checks that need raiders, the insides of the world or whole
//! machines running. The ones that only need the public interface are in
//! `tests/gate_m8.rs`.

use super::PRISON_DAYS;
use super::fight::tests::{M, Z, scene};
use super::mechanism::{Held, TRAP_RESET, TRAP_SPENT};
use super::{Furniture, Mech, MechKind, World};
use crate::{Area, Command, DAY_TICKS, Pos, ZoneKind, material};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn put(w: &mut World, p: Pos, f: Furniture) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(p),
        furniture: f,
    });
    w.apply_pending();
}

fn mech(w: &mut World, p: Pos, kind: MechKind) {
    w.submit(Command::PlaceMechanism {
        area: Area::single(p),
        kind,
    });
    w.apply_pending();
}

fn link(w: &mut World, source: Pos, target: Pos) {
    w.submit(Command::LinkSignal {
        source,
        target,
        on: true,
    });
    w.apply_pending();
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
    }
}

/// Reads every sensor now: ticks move to the next multiple of 20.
fn poll(w: &mut World) {
    w.tick = (w.tick / 20 + 1) * 20;
    w.tick_mechanisms();
}

fn raider_at(w: &World) -> Pos {
    w.raiders.iter().next().expect("a raider").1.pos
}

fn sensor_on(w: &World, p: Pos) -> bool {
    match w.mechanisms().get(&p) {
        Some(Mech::Sensor(s)) => s.on,
        other => panic!("no sensor at {p:?}: {other:?}"),
    }
}

fn plate_down(w: &World, p: Pos) -> bool {
    match w.mechanisms().get(&p) {
        Some(Mech::Plate(pl)) => pl.down,
        other => panic!("no plate at {p:?}: {other:?}"),
    }
}

mod signals {
    use super::*;

    #[test]
    fn a_plate_is_pressed_by_a_raider_only_and_drives_its_door() {
        let mut w = scene(1, 1);
        let on = raider_at(&w);
        let door = at(M + 3, M + 3);
        mech(&mut w, on, MechKind::PressurePlate);
        mech(&mut w, door, MechKind::Door);
        link(&mut w, on, door);
        let citizen = at(M - 4, M);
        mech(&mut w, citizen, MechKind::PressurePlate);
        w.spring_traps();
        assert!(plate_down(&w, on), "a raider presses it");
        assert!(!plate_down(&w, citizen), "a citizen does not");
        assert!(w.barred(door), "the linked door locked");
        let id = w.raiders.iter().next().unwrap().0;
        w.raiders.remove(id);
        w.spring_traps();
        assert!(!plate_down(&w, on));
        assert!(!w.barred(door), "it opens when the plate comes up");
    }

    #[test]
    fn a_sink_with_two_sources_is_on_while_either_is() {
        let mut w = scene(1, 1);
        let (a, b) = (at(M + 1, M + 1), at(M + 2, M + 2));
        let door = at(M + 3, M + 3);
        mech(&mut w, a, MechKind::PressurePlate);
        mech(&mut w, b, MechKind::PressurePlate);
        mech(&mut w, door, MechKind::Door);
        link(&mut w, a, door);
        link(&mut w, b, door);
        assert_eq!(w.sources_of(door).len(), 2);
        assert_eq!(w.why_off(door), "every linked source is off");
        let id = w.raiders.iter().next().unwrap().0;
        w.raiders.get_mut(id).unwrap().pos = a;
        w.spring_traps();
        assert!(w.barred(door));
        w.raiders.get_mut(id).unwrap().pos = b;
        w.spring_traps();
        assert!(!plate_down(&w, a) && plate_down(&w, b));
        assert!(w.barred(door), "still on while the second plate is down");
        w.raiders.get_mut(id).unwrap().pos = at(M, M);
        w.spring_traps();
        assert!(!w.barred(door));
    }

    #[test]
    fn a_stockpile_sensor_trips_at_ninety_percent_and_not_at_eighty_nine() {
        let mut w = scene(1, 0);
        let (p, q) = (at(M + 1, M + 1), at(M + 2, M + 1));
        w.submit(Command::SetStockpile {
            area: Area::new(p, q),
            on: true,
        });
        w.apply_pending();
        let s = at(M + 1, M + 4);
        mech(&mut w, s, MechKind::StockpileSensor);
        w.submit(Command::SetSensor {
            at: s,
            watch: Some(p),
            level: 3,
        });
        w.apply_pending();
        w.add_goods(p, material::STONE, 40);
        w.add_goods(q, material::STONE, 31);
        poll(&mut w);
        assert!(!sensor_on(&w, s), "71 of 80 is 88.75 percent");
        assert_eq!(w.sensor_reason(s), "the stockpile has room");
        w.add_goods(q, material::STONE, 1);
        poll(&mut w);
        assert!(sensor_on(&w, s), "72 of 80 is 90 percent");
        assert_eq!(w.sensor_reason(s), "tripped");
        let sensor_off = Pos::new(M + 1, M + 5, Z);
        mech(&mut w, sensor_off, MechKind::StockpileSensor);
        poll(&mut w);
        assert!(
            !sensor_on(&w, sensor_off),
            "pointed at nothing it stays off"
        );
        assert_eq!(w.sensor_reason(sensor_off), "no stockpile is linked");
    }

    #[test]
    fn an_enemy_sensor_sees_raiders_in_range_or_in_the_zone() {
        let mut w = scene(1, 1);
        let r = raider_at(&w);
        let s = at(M + 1, M + 5);
        mech(&mut w, s, MechKind::EnemySensor);
        let door = at(M + 3, M + 6);
        mech(&mut w, door, MechKind::Door);
        link(&mut w, s, door);
        let far = Pos::new(r.x + 6, r.y, Z);
        w.submit(Command::SetSensor {
            at: s,
            watch: Some(far),
            level: 3,
        });
        w.apply_pending();
        poll(&mut w);
        assert!(!sensor_on(&w, s), "6 tiles away is out of range");
        assert!(!w.barred(door));
        let near = Pos::new(r.x + 5, r.y, Z);
        w.submit(Command::SetSensor {
            at: s,
            watch: Some(near),
            level: 3,
        });
        w.apply_pending();
        poll(&mut w);
        assert!(sensor_on(&w, s), "5 tiles away is in range");
        assert!(w.barred(door), "the sensor drove its door");
        w.submit(Command::SetZone {
            area: Area::new(at(M + 5, M + 5), at(M + 6, M + 6)),
            zone: Some(ZoneKind::Barracks),
        });
        w.apply_pending();
        w.submit(Command::SetSensor {
            at: s,
            watch: Some(at(M + 5, M + 5)),
            level: 3,
        });
        w.apply_pending();
        poll(&mut w);
        assert!(!sensor_on(&w, s), "inside a zone only the zone counts");
        let id = w.raiders.iter().next().unwrap().0;
        w.raiders.get_mut(id).unwrap().pos = at(M + 6, M + 6);
        poll(&mut w);
        assert!(sensor_on(&w, s));
    }

    #[test]
    fn a_water_sensor_trips_at_its_level_and_a_citizen_resets_a_hand_trap() {
        let mut w = scene(1, 0);
        let wet = at(M + 4, M + 4);
        let s = at(M + 4, M + 6);
        let door = at(M + 6, M + 6);
        mech(&mut w, s, MechKind::WaterSensor);
        mech(&mut w, door, MechKind::Door);
        link(&mut w, s, door);
        w.submit(Command::SetSensor {
            at: s,
            watch: Some(wet),
            level: 4,
        });
        w.apply_pending();
        poll(&mut w);
        assert!(!sensor_on(&w, s));
        assert_eq!(w.sensor_reason(s), "water is below the level");
        w.fluid.depth.insert(wet, 3);
        poll(&mut w);
        assert!(!sensor_on(&w, s), "3 is under the level 4");
        w.fluid.depth.insert(wet, 4);
        poll(&mut w);
        assert!(sensor_on(&w, s) && w.barred(door));
        w.fluid.depth.remove(&wet);
        poll(&mut w);
        assert!(!sensor_on(&w, s) && !w.barred(door));

        let trap = at(M + 2, M + 2);
        mech(&mut w, trap, MechKind::Trap);
        w.submit(Command::SetTrapReset {
            at: trap,
            by_hand: true,
        });
        w.apply_pending();
        w.fire_trap(trap);
        assert_eq!(w.trap_at(trap).unwrap().ready_at, TRAP_SPENT);
        assert_eq!(w.trap_status(trap), "Waiting for a rearm");
        for _ in 0..800 {
            w.step();
            if w.trap_status(trap) == "Ready" {
                break;
            }
        }
        assert_eq!(w.trap_status(trap), "Ready", "a citizen rearmed it");
        let auto = at(M + 2, M + 3);
        mech(&mut w, auto, MechKind::Trap);
        w.fire_trap(auto);
        assert_eq!(w.trap_status(auto), "Resetting");
        assert_eq!(w.trap_at(auto).unwrap().ready_at, w.tick + TRAP_RESET);
        run(&mut w, TRAP_RESET);
        assert_eq!(w.trap_status(auto), "Ready");
        w.submit(Command::SetTrapReset {
            at: trap,
            by_hand: false,
        });
        w.apply_pending();
        assert!(!w.trap_at(trap).unwrap().by_hand);
    }

    #[test]
    fn sensors_and_plates_survive_a_save() {
        let mut w = scene(1, 1);
        let on = raider_at(&w);
        mech(&mut w, on, MechKind::PressurePlate);
        let door = at(M + 3, M + 3);
        mech(&mut w, door, MechKind::Door);
        link(&mut w, on, door);
        let s = at(M + 1, M + 5);
        mech(&mut w, s, MechKind::WaterSensor);
        w.submit(Command::SetSensor {
            at: s,
            watch: Some(at(M + 4, M + 4)),
            level: 5,
        });
        w.apply_pending();
        w.spring_traps();
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.state_hash(), w.state_hash());
        assert!(plate_down(&back, on) && back.barred(door));
        let Some(Mech::Sensor(sensor)) = back.mechanisms().get(&s) else {
            panic!("the sensor came back");
        };
        assert_eq!((sensor.level, sensor.watch), (5, Some(at(M + 4, M + 4))));
    }
}

mod traps2 {
    use super::*;

    fn jail(w: &mut World, cells: Area) {
        w.submit(Command::SetZone {
            area: cells,
            zone: Some(ZoneKind::Jail),
        });
        w.apply_pending();
    }

    #[test]
    fn a_cage_catches_a_raider_and_a_citizen_carries_them_to_a_cell() {
        let mut w = scene(1, 1);
        let on = raider_at(&w);
        mech(&mut w, on, MechKind::CageTrap);
        jail(&mut w, Area::new(at(M + 6, M + 6), at(M + 7, M + 6)));
        w.spring_traps();
        assert_eq!(w.raiders.len(), 0, "the raider is out of the fight");
        assert!(matches!(w.trap_at(on).unwrap().held, Some(Held::Raider(_))));
        assert_eq!(w.trap_status(on), "Holding a catch");
        for _ in 0..1500 {
            w.step();
            if !w.prisoners().is_empty() {
                break;
            }
        }
        assert_eq!(w.prisoners().len(), 1, "jailed");
        let cell = w.prisoners()[0].cell;
        assert!(w.cell_is_jail(cell));
        assert!(w.trap_at(on).unwrap().held.is_none());
        let until = w.prisoners()[0].until;
        assert!(
            until > w.tick + (PRISON_DAYS - 1) * DAY_TICKS,
            "days are served from now"
        );
        assert!(until <= w.tick + PRISON_DAYS * DAY_TICKS);
    }

    #[test]
    fn two_prisoners_never_share_a_cell_and_with_no_free_cell_the_catch_waits() {
        let mut w = scene(2, 2);
        let spots: Vec<Pos> = w.raiders.iter().map(|(_, r)| r.pos).collect();
        for &p in &spots {
            mech(&mut w, p, MechKind::CageTrap);
        }
        jail(&mut w, Area::single(at(M + 6, M + 6)));
        w.spring_traps();
        for _ in 0..(PRISON_DAYS * DAY_TICKS / 2) {
            w.step();
        }
        assert_eq!(w.prisoners().len(), 1, "one cell, one prisoner");
        let held = spots
            .iter()
            .filter(|&&p| w.trap_at(p).is_some_and(|t| t.held.is_some()))
            .count();
        assert_eq!(held, 1, "the other is still in its cage");
        jail(&mut w, Area::new(at(M + 6, M + 6), at(M + 7, M + 6)));
        for _ in 0..2500 {
            w.step();
            if w.prisoners().len() == 2 {
                break;
            }
        }
        let cells: std::collections::BTreeSet<Pos> = w.prisoners().iter().map(|c| c.cell).collect();
        assert_eq!(w.prisoners().len(), 2);
        assert_eq!(cells.len(), 2);
    }

    #[test]
    fn a_prisoner_walks_free_after_the_days_with_history_and_standing() {
        let mut w = scene(1, 1);
        let on = raider_at(&w);
        let person = w.raiders.iter().next().unwrap().1.person;
        let faction = match w.people.get(person).allegiance {
            crate::Allegiance::Faction(f) => f,
            other => panic!("a raider of a faction, not {other:?}"),
        };
        mech(&mut w, on, MechKind::CageTrap);
        jail(&mut w, Area::single(at(M + 6, M + 6)));
        w.spring_traps();
        for _ in 0..1500 {
            w.step();
            if !w.prisoners().is_empty() {
                break;
            }
        }
        assert_eq!(w.prisoners().len(), 1);
        let standing = w.world_map.standing[usize::from(faction)];
        let served = w.prisoners()[0].until - w.tick;
        assert!(served <= PRISON_DAYS * DAY_TICKS);
        assert!(served > (PRISON_DAYS - 1) * DAY_TICKS);
        run(&mut w, served - 5);
        assert_eq!(w.prisoners().len(), 1, "not yet");
        run(&mut w, 200);
        assert!(w.prisoners().is_empty(), "released");
        assert_eq!(
            w.world_map.standing[usize::from(faction)],
            standing.saturating_add(2).min(100)
        );
        assert!(
            w.people
                .history
                .entries()
                .iter()
                .any(|e| e.what == crate::Happened::ColonyRelease { person }),
            "the release is in the history"
        );
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.state_hash(), w.state_hash());
    }

    #[test]
    fn prisoners_survive_a_save() {
        let mut w = scene(1, 1);
        let on = raider_at(&w);
        mech(&mut w, on, MechKind::CageTrap);
        jail(&mut w, Area::single(at(M + 6, M + 6)));
        w.spring_traps();
        for _ in 0..1500 {
            w.step();
            if !w.prisoners().is_empty() {
                break;
            }
        }
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.prisoners(), w.prisoners());
        assert_eq!(back.state_hash(), w.state_hash());
    }

    #[test]
    fn a_wild_beast_is_caged_and_let_go_wild_or_tame() {
        for tame in [false, true] {
            let mut w = scene(1, 0);
            let cage = at(M + 3, M + 3);
            mech(&mut w, cage, MechKind::CageTrap);
            w.submit(Command::SpawnAnimal {
                at: cage,
                species: crate::Species::Fernstag,
            });
            w.apply_pending();
            let before = w.animals.len();
            assert_eq!(before, 1);
            w.spring_traps();
            assert_eq!(w.animals.len(), 0, "taken into the cage");
            assert!(matches!(
                w.trap_at(cage).unwrap().held,
                Some(Held::Beast(crate::Species::Fernstag))
            ));
            w.submit(Command::OpenCage { at: cage, tame });
            w.apply_pending();
            assert!(w.trap_at(cage).unwrap().held.is_none());
            assert_eq!(w.animals.len(), 1);
            let tamed = w.animals.iter().next().unwrap().1.tame();
            assert_eq!(tamed, tame);
            assert_eq!(w.trap_status(cage), "Ready");
        }
    }

    #[test]
    fn a_stone_fall_trap_needs_a_stone_hurts_the_cross_and_leaves_it() {
        let mut w = scene(1, 2);
        let spots: Vec<Pos> = w.raiders.iter().map(|(_, r)| r.pos).collect();
        let (on, beside) = (spots[0], spots[1]);
        assert_eq!(beside.x - on.x, 1);
        mech(&mut w, on, MechKind::StoneFallTrap);
        assert_eq!(w.trap_status(on), "Nothing to load");
        w.fire_trap(on);
        assert!(w.piles().get(&on).is_none(), "an empty trap does nothing");
        let health = |w: &World| -> Vec<u8> { w.raiders.iter().map(|(_, r)| r.health()).collect() };
        let before = health(&w);
        if let Some(Mech::Trap(t)) = w.mechs.get_mut(&on) {
            t.stone = true;
        }
        assert_eq!(w.trap_status(on), "Ready");
        w.fire_trap(on);
        assert!(
            health(&w).iter().zip(&before).all(|(a, b)| a < b),
            "both hurt"
        );
        assert!(!w.trap_at(on).unwrap().stone);
        assert_eq!(w.piles().get(&on).map(|p| p.amount), Some(1));
        assert_eq!(w.trap_at(on).unwrap().ready_at, w.tick + TRAP_RESET);
    }

    #[test]
    fn a_citizen_bringing_a_stone_to_a_trap_is_not_an_invariant_violation() {
        let mut w = scene(1, 1);
        let on = raider_at(&w);
        mech(&mut w, on, MechKind::StoneFallTrap);
        let cid = w.citizens.iter().next().unwrap().0;
        w.citizens.get_mut(cid).unwrap().crew = Some(super::super::engines::Crew {
            role: super::super::engines::CrewRole::Operator,
            engine: on,
            from: on,
            carrying: true,
            item: None,
            idle: 0,
        });
        w.check_invariants().unwrap();
    }

    #[test]
    fn an_idle_hauler_is_sent_to_fetch_a_stone_for_an_empty_stone_fall_trap() {
        let mut w = scene(1, 0);
        let cid = w.citizens.iter().next().unwrap().0;
        w.citizens.get_mut(cid).unwrap().labors = crate::Labors::ALL;
        let trap = at(M + 3, M + 3);
        mech(&mut w, trap, MechKind::StoneFallTrap);
        let spot = at(M + 1, M + 1);
        w.stockpile.insert(spot);
        w.piles.insert(
            spot,
            super::super::haul::Pile {
                material: material::STONE,
                amount: 2,
                reserved: 0,
                incoming: 0,
                age: 0,
            },
        );
        w.assign_loaders();
        let job = w.citizens.get(cid).unwrap().crew.expect("sent");
        assert_eq!(job.role, super::super::engines::CrewRole::Operator);
        assert_eq!((job.engine, job.from, job.carrying), (trap, spot, false));
        assert_eq!(w.piles[&spot].reserved, 1, "the stone is set aside");
        assert!(!w.citizens.get(cid).unwrap().path.is_empty(), "on the way");
    }

    #[test]
    fn a_weapon_trap_swings_three_times_and_the_weapon_wears_out() {
        let mut w = scene(1, 1);
        let on = raider_at(&w);
        mech(&mut w, on, MechKind::WeaponTrap);
        assert_eq!(w.trap_status(on), "Nothing to load");
        if let Some(Mech::Trap(t)) = w.mechs.get_mut(&on) {
            t.arm = Some(super::super::mechanism::Arm {
                kind: crate::ItemKind::Sword,
                material: material::METAL,
                quality: crate::Quality::Plain,
                uses: 1,
            });
        }
        let id = w.raiders.iter().next().unwrap().0;
        let before = w.raiders.get(id).unwrap().health();
        w.fire_trap(on);
        assert!(
            w.raiders.get(id).is_none_or(|r| r.health() < before),
            "three swings hurt or kill"
        );
        assert!(
            w.trap_at(on).unwrap().arm.is_none(),
            "the last use broke it"
        );
        assert_eq!(w.trap_at(on).unwrap().ready_at, w.tick + TRAP_RESET);
        assert_eq!(w.trap_status(on), "Nothing to load");
    }
}

mod cisterns {
    use super::*;
    use crate::world::fluid::CISTERN_DRAW_PERIOD;

    fn colony() -> World {
        scene(1, 0)
    }

    fn cistern(w: &mut World, p: Pos, held: u16) {
        put(w, p, Furniture::Cistern);
        w.fluid.cisterns.insert(p, held);
        w.fluid.plumb_stale = true;
    }

    #[test]
    fn a_drink_takes_one_unit_and_an_empty_cistern_is_no_longer_a_well() {
        let mut w = colony();
        let c = at(M + 2, M + 2);
        let stand = at(M + 3, M + 2);
        cistern(&mut w, c, 2);
        assert_eq!(w.drink_cistern(stand), Some(c));
        w.draw_cistern(c);
        assert_eq!(w.cistern_stored(c), Some(1));
        w.draw_cistern(c);
        assert_eq!(w.cistern_stored(c), Some(0));
        assert_eq!(w.drink_cistern(stand), None, "dry");
        w.draw_cistern(c);
        assert_eq!(w.cistern_stored(c), Some(0), "never below nothing");
        assert!(!w.irrigated(stand));
    }

    #[test]
    fn nobody_draws_from_a_cistern_with_a_well_beside_them() {
        let mut w = colony();
        let c = at(M + 2, M + 2);
        cistern(&mut w, c, 50);
        w.furniture.insert(at(M + 4, M + 2), Furniture::Well);
        assert_eq!(w.drink_cistern(at(M + 3, M + 2)), None);
        assert_eq!(w.drink_cistern(at(M + 1, M + 2)), Some(c));
    }

    #[test]
    fn a_cistern_fed_run_with_an_open_end_loses_a_unit_each_draw_period() {
        let mut w = colony();
        let c = at(M + 2, M + 2);
        cistern(&mut w, c, 100);
        for x in M + 3..=M + 5 {
            mech(&mut w, at(x, M + 2), MechKind::PlumbPipe);
        }
        run(&mut w, 100);
        let at_start = w.cistern_stored(c).unwrap();
        assert!(w.pipe_wet(at(M + 5, M + 2)), "the cistern feeds the run");
        run(&mut w, CISTERN_DRAW_PERIOD * 10);
        let lost = at_start - w.cistern_stored(c).unwrap();
        assert_eq!(lost, 10, "one unit a period");
    }

    #[test]
    fn a_run_with_a_well_beside_it_never_draws_the_cistern() {
        let mut w = colony();
        let c = at(M + 2, M + 2);
        cistern(&mut w, c, 100);
        for x in M + 3..=M + 5 {
            mech(&mut w, at(x, M + 2), MechKind::PlumbPipe);
        }
        w.furniture.insert(at(M + 6, M + 2), Furniture::Well);
        w.fluid.plumb_stale = true;
        run(&mut w, CISTERN_DRAW_PERIOD * 6);
        assert_eq!(w.cistern_stored(c), Some(100));
    }

    #[test]
    fn a_cistern_that_runs_dry_dries_its_pipe_run() {
        let mut w = colony();
        let c = at(M + 2, M + 2);
        cistern(&mut w, c, 3);
        for x in M + 3..=M + 5 {
            mech(&mut w, at(x, M + 2), MechKind::PlumbPipe);
        }
        run(&mut w, CISTERN_DRAW_PERIOD * 6);
        assert_eq!(w.cistern_stored(c), Some(0));
        run(&mut w, 300);
        assert!(!w.pipe_wet(at(M + 5, M + 2)), "no water, no run");
    }

    #[test]
    fn taking_a_pump_or_a_cistern_away_clears_what_it_held() {
        let mut w = colony();
        let c = at(M + 2, M + 2);
        cistern(&mut w, c, 40);
        w.pump_removed(c);
        assert!(w.fluid.cisterns.is_empty());
        assert!(w.fluid.plumb_stale);
        let p = at(M + 5, M + 5);
        put(&mut w, p, Furniture::Pump);
        w.fluid.pumped.insert(p.up(), 3);
        w.fluid.plumb_stale = false;
        w.pump_removed(p);
        assert!(w.fluid.pumped.is_empty());
        assert!(w.fluid.plumb_stale);
    }
}

mod heat {
    use super::*;
    use crate::Season;
    use crate::world::farm::SEASON_TICKS;
    use crate::world::heat::EVAPORATE_PERIOD;
    use crate::world::hunt::ROT_PERIOD;

    #[test]
    fn open_sky_follows_the_season_and_a_cellar_does_not() {
        let mut w = scene(1, 0);
        let (sky, cellar) = (at(M, M), Pos::new(M, M, Z - 1));
        let mut skies = std::collections::BTreeSet::new();
        let mut cellars = std::collections::BTreeSet::new();
        for _ in 0..8 {
            run(&mut w, SEASON_TICKS / 2);
            skies.insert(w.temperature_at(sky));
            cellars.insert(w.temperature_at(cellar));
        }
        assert!(
            skies.len() > 1,
            "the day's weather moves the sky: {skies:?}"
        );
        assert_eq!(cellars.len(), 1, "the cellar never moves: {cellars:?}");
    }

    fn rotted(chill: i16) -> u16 {
        let mut w = scene(1, 0);
        let p = at(M + 2, M + 2);
        w.add_goods(p, material::MEAT, 100);
        run(&mut w, 1);
        for pass in 1..=20 {
            w.tick = pass * ROT_PERIOD;
            w.heat.chunks.iter_mut().for_each(|c| *c = chill);
            w.rot();
        }
        w.piles.get(&p).map_or(0, |pile| pile.amount)
    }

    #[test]
    fn a_cold_pile_rots_on_every_other_pass_only() {
        let (warm, cold) = (rotted(30), rotted(0));
        assert!(
            cold > warm + 10,
            "a cellar keeps food: {cold} against {warm}"
        );
    }

    #[test]
    fn reserved_units_never_rot() {
        let mut w = scene(1, 0);
        let p = at(M + 2, M + 2);
        w.add_goods(p, material::MEAT, 40);
        w.piles.get_mut(&p).unwrap().reserved = 40;
        for pass in 1..=20 {
            w.tick = pass * ROT_PERIOD;
            w.rot();
        }
        assert_eq!(w.piles.get(&p).unwrap().amount, 40);
    }

    fn summer_tick() -> u64 {
        (1..4 * SEASON_TICKS)
            .step_by(EVAPORATE_PERIOD as usize)
            .find(|&t| Season::at(t) == Season::Summer)
            .expect("a summer")
    }

    #[test]
    fn shallow_open_water_dries_in_summer_and_nothing_else_does() {
        let (open, deep, roofed, piped) = (
            at(M + 1, M + 1),
            at(M + 3, M + 1),
            at(M + 5, M + 1),
            at(M + 7, M + 1),
        );
        let roof = Pos::new(roofed.x, roofed.y, Z + 1);
        let build = || {
            let mut w = scene(1, 0);
            w.fluid.depth.insert(open, 2);
            w.fluid.depth.insert(deep, 3);
            w.fluid.depth.insert(roofed, 2);
            w.fluid.depth.insert(piped, 2);
            w.fluid.feeds.insert(piped, 7);
            w.map.set(
                roof,
                crate::Tile::new(material::STONE, crate::Shape::Wall).with_revealed(true),
            );
            w
        };
        let mut w = build();
        w.tick = summer_tick();
        w.evaporate();
        assert_eq!(w.water_depth(open), 1, "a unit dried");
        assert_eq!(w.water_depth(deep), 3, "too deep");
        assert_eq!(w.water_depth(roofed), 2, "under a roof");
        assert_eq!(w.water_depth(piped), 2, "fed by a pipe");
        for season in [Season::Spring, Season::Autumn, Season::Winter] {
            let mut w = build();
            w.tick = (0..4 * SEASON_TICKS)
                .step_by(EVAPORATE_PERIOD as usize)
                .find(|&t| Season::at(t) == season)
                .unwrap();
            w.evaporate();
            assert_eq!(w.water_depth(open), 2, "{season:?}");
        }
    }
}

mod conveyors {
    use super::*;
    use crate::{Map, Rng, Tile, WorkshopKind};
    use crate::{MaterialId, Shape};

    const SURFACE: i32 = 10;

    fn flat(x: i32, y: i32) -> Pos {
        at(x, y)
    }

    /// A 16 by 16 surface with a citizen at the corner, a wheel at (2, 5)
    /// fed from (2, 4), axles (3..=8, 5), `motors` motors under them, and
    /// belts east along y = 6 from x = 3 to x = 5. `dug` is a hole one
    /// level down at (9, 9).
    pub(super) fn yard(motors: i32) -> World {
        let mut map = Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1));
        let below = Pos::new(9, 9, SURFACE - 1);
        map.set(below, Tile::new(0, Shape::Floor).with_revealed(true));
        let mut w = World::new(map);
        w.set_migration(false);
        w.submit(Command::PauseThreats { on: true });
        w.submit(Command::SpawnCitizen { at: at(0, 0) });
        w.submit(Command::AddItem {
            at: at(0, 0),
            kind: crate::ItemKind::Pick,
            material: material::STONE,
        });
        for m in [material::FOOD, material::DRINK] {
            w.submit(Command::AddGoods {
                at: at(0, 1),
                material: m,
                amount: 2000,
            });
        }
        w.apply_pending();
        put(&mut w, flat(2, 5), Furniture::WaterWheel);
        for x in 3..=8 {
            put(&mut w, flat(x, 5), Furniture::Axle);
        }
        for i in 0..motors {
            put(&mut w, flat(4 + i, 4), Furniture::Motor);
        }
        for x in 3..=5 {
            put(&mut w, flat(x, 6), Furniture::Belt(0));
        }
        w
    }

    pub(super) fn step(w: &mut World) {
        w.submit(Command::PourWater {
            area: Area::single(at(2, 4)),
            on: true,
        });
        w.step();
    }

    /// A stockpile at `area` that takes stone only, so the citizen's food
    /// does not claim it.
    fn stock(w: &mut World, corner: Pos) {
        let area = Area::new(corner, at(corner.x + 1, corner.y + 1));
        w.submit(Command::SetZone {
            area,
            zone: Some(ZoneKind::Warehouse),
        });
        w.submit(Command::SetWarehouse {
            at: corner,
            filter: Some(material::STONE),
            priority: 0,
        });
        w.apply_pending();
    }

    fn lay(w: &mut World, p: Pos, material: MaterialId, amount: u16) {
        w.belt_loads.insert(
            p,
            super::super::BeltLoad {
                material,
                amount,
                progress: 0,
            },
        );
    }

    /// Ticks until the stockpile tile at `to` holds `material`, up to `max`.
    fn arrival(w: &mut World, to: Pos, max: u32) -> Option<u32> {
        (1..=max).find(|_| {
            step(w);
            w.piles
                .get(&to)
                .is_some_and(|p| p.amount > 0 && p.material == material::STONE)
        })
    }

    fn timed(motors: i32) -> Option<u32> {
        let mut w = yard(motors);
        stock(&mut w, at(6, 6));
        lay(&mut w, at(3, 6), material::STONE, 5);
        arrival(&mut w, at(6, 6), 400)
    }

    #[test]
    fn a_stack_crosses_a_tile_in_ten_ticks_at_full_power_and_slower_when_short() {
        let full = timed(0).expect("arrives");
        assert!((30..=45).contains(&full), "3 belts at 10 ticks: {full}");
        let short = timed(5).expect("arrives, slowly");
        assert!(
            short > full + 10,
            "short power slows the belt: {full} -> {short}"
        );
    }

    #[test]
    fn with_no_power_a_belt_never_moves_its_stack_but_a_chute_does() {
        let mut w = yard(0);
        w.submit(Command::PourWater {
            area: Area::single(at(2, 4)),
            on: false,
        });
        w.apply_pending();
        stock(&mut w, at(6, 6));
        lay(&mut w, at(3, 6), material::STONE, 5);
        for _ in 0..300 {
            w.step();
        }
        assert!(
            w.piles
                .get(&at(6, 6))
                .is_none_or(|p| p.material != material::STONE)
        );
        assert_eq!(w.belt_loads[&at(3, 6)].amount, 5);
        let mut w = yard(0);
        put(&mut w, at(9, 9), Furniture::Chute);
        lay(&mut w, at(9, 9), material::STONE, 4);
        for _ in 0..40 {
            w.step();
        }
        let below = Pos::new(9, 9, SURFACE - 1);
        assert_eq!(w.piles.get(&below).map(|p| p.amount), Some(4));
        assert!(w.belt_loads.is_empty());
    }

    #[test]
    fn a_belt_says_why_its_stack_waits() {
        let mut w = yard(0);
        lay(&mut w, at(5, 6), material::STONE, 5);
        let why = |w: &World| w.belt_info(at(5, 6)).expect("a belt").stalled;
        assert_eq!(why(&w), "Ends at nothing");
        w.submit(Command::SetStockpile {
            area: Area::single(at(6, 6)),
            on: true,
        });
        w.apply_pending();
        w.add_goods(at(6, 6), material::WOOD, 3);
        assert_eq!(why(&w), "Stockpile holds other goods");
        w.piles.get_mut(&at(6, 6)).unwrap().material = material::STONE;
        w.piles.get_mut(&at(6, 6)).unwrap().amount = 40;
        assert_eq!(why(&w), "Stockpile is full");
        w.piles.remove(&at(6, 6));
        assert_eq!(why(&w), "");
        lay(&mut w, at(4, 6), material::STONE, 1);
        assert_eq!(w.belt_info(at(3, 6)).unwrap().stalled, "");
        lay(&mut w, at(3, 6), material::STONE, 1);
        assert_eq!(w.belt_info(at(3, 6)).unwrap().stalled, "Next tile is full");
        put(&mut w, at(7, 6), Furniture::Belt(1));
        w.belt_loads.remove(&at(7, 6));
        put(&mut w, at(6, 7), Furniture::Belt(3));
        lay(&mut w, at(6, 7), material::STONE, 1);
        w.belt_loads.clear();
        put(&mut w, at(6, 6), Furniture::Belt(1));
        lay(&mut w, at(5, 6), material::STONE, 1);
        assert_eq!(why(&w), "Faces back at the belt");
        assert!(w.belt_info(at(0, 0)).is_none());
    }

    #[test]
    fn a_warehouse_filter_turns_other_goods_away_at_the_belt_end() {
        let mut w = yard(0);
        w.submit(Command::SetZone {
            area: Area::new(at(6, 6), at(7, 7)),
            zone: Some(ZoneKind::Warehouse),
        });
        w.submit(Command::SetWarehouse {
            at: at(6, 6),
            filter: Some(material::WOOD),
            priority: 1,
        });
        w.apply_pending();
        lay(&mut w, at(5, 6), material::STONE, 5);
        assert_eq!(
            w.belt_info(at(5, 6)).unwrap().stalled,
            "Warehouse takes other goods"
        );
        lay(&mut w, at(5, 6), material::WOOD, 5);
        assert_eq!(w.belt_info(at(5, 6)).unwrap().stalled, "");
    }

    fn bench(orders: u16) -> World {
        let mut w = yard(0);
        put(
            &mut w,
            at(6, 6),
            Furniture::Workshop(WorkshopKind::Millstone),
        );
        w.submit(Command::QueueAdd {
            at: at(6, 6),
            recipe: 0,
            count: orders,
        });
        w.apply_pending();
        w
    }

    #[test]
    fn a_saw_fed_oak_by_belt_cuts_oak_planks() {
        let mut w = yard(0);
        put(&mut w, at(6, 6), Furniture::Workshop(WorkshopKind::Saw));
        w.submit(Command::QueueAdd {
            at: at(6, 6),
            recipe: 0,
            count: 1,
        });
        w.apply_pending();
        let cost = w.workshops[&at(6, 6)].recipe().cost;
        lay(&mut w, at(5, 6), material::OAK, cost);
        let oak = material::planks_of(material::OAK);
        for _ in 0..400 {
            step(&mut w);
        }
        assert!(w.piles().values().any(|p| p.material == oak));
        assert!(w.piles().values().all(|p| p.material != material::PLANKS));
    }

    #[test]
    fn a_bench_with_wood_or_metal_switched_off_takes_no_kind_of_it() {
        for (bench, class, kind) in [
            (WorkshopKind::Saw, material::WOOD, material::OAK),
            (
                WorkshopKind::TripHammer,
                material::METAL,
                material::IRON_BAR,
            ),
        ] {
            let mut w = yard(0);
            put(&mut w, at(6, 6), Furniture::Workshop(bench));
            let recipes = bench.recipes();
            let recipe = recipes.iter().position(|r| r.input == class).expect("one");
            w.apply(Command::QueueAdd {
                at: at(6, 6),
                recipe: recipe as u8,
                count: 1,
            });
            w.apply(Command::SetIngredient {
                at: at(6, 6),
                material: class,
                allowed: false,
            });
            assert!(w.workshops[&at(6, 6)].refused.contains(&class));
            lay(&mut w, at(5, 6), kind, 5);
            assert_eq!(
                w.belt_info(at(5, 6)).unwrap().stalled,
                "Workshop wants other input",
                "{bench:?}"
            );
            w.drop_goods(at(2, 2), kind, 5);
            for _ in 0..400 {
                step(&mut w);
            }
            let shop = &w.workshops[&at(6, 6)];
            assert_eq!((shop.held, shop.orders), (0, 1), "{bench:?}");
        }
    }

    #[test]
    fn a_belt_ending_at_a_bench_feeds_the_order_waiting_there() {
        let mut w = bench(0);
        lay(&mut w, at(5, 6), material::SUNROOT, 2);
        assert_eq!(
            w.belt_info(at(5, 6)).unwrap().stalled,
            "Workshop has no orders"
        );
        let mut w = bench(1);
        lay(&mut w, at(5, 6), material::STONE, 2);
        assert_eq!(
            w.belt_info(at(5, 6)).unwrap().stalled,
            "Workshop wants other input"
        );
        let mut w = bench(1);
        lay(&mut w, at(5, 6), material::SUNROOT, 2);
        assert_eq!(w.belt_info(at(5, 6)).unwrap().stalled, "");
        for _ in 0..25 {
            step(&mut w);
        }
        assert!(w.belt_loads.is_empty(), "the stack went in");
        let held = w.workshops.values().map(|s| s.held).max().unwrap_or(0);
        assert!(held >= 2 || w.piles.is_empty(), "held {held}");
    }

    #[test]
    fn a_belt_feeds_a_kitchen_any_base_food_up_to_the_kinds_it_needs() {
        let mut w = yard(0);
        put(&mut w, at(7, 7), Furniture::Workshop(WorkshopKind::Kitchen));
        w.submit(Command::QueueAdd {
            at: at(7, 7),
            recipe: 2,
            count: 1,
        });
        w.apply_pending();
        lay(&mut w, at(5, 6), material::FLOUR, 2);
        assert_eq!(
            w.belt_info(at(5, 6)).unwrap().stalled,
            "Workshop wants other input"
        );
        let mut w = yard(0);
        put(&mut w, at(7, 7), Furniture::Workshop(WorkshopKind::Kitchen));
        w.submit(Command::QueueAdd {
            at: at(7, 7),
            recipe: 2,
            count: 1,
        });
        w.apply_pending();
        lay(&mut w, at(5, 6), material::SUNROOT, 6);
        assert_eq!(w.belt_info(at(5, 6)).unwrap().stalled, "");
        for _ in 0..25 {
            step(&mut w);
        }
        let shop = &w.workshops[&at(7, 7)];
        assert_eq!(shop.mix, [(material::SUNROOT, 3)], "a unit kept for a kind");
        assert_eq!(shop.held, 3);
        lay(&mut w, at(5, 6), material::SUNROOT, 1);
        assert_eq!(
            w.belt_info(at(5, 6)).unwrap().stalled,
            "Workshop has its input"
        );
        w.belt_loads.clear();
        lay(&mut w, at(5, 6), material::MEAT, 5);
        assert_eq!(w.belt_info(at(5, 6)).unwrap().stalled, "");
        for _ in 0..25 {
            step(&mut w);
        }
        let shop = &w.workshops[&at(7, 7)];
        assert_eq!(shop.mix, [(material::SUNROOT, 3), (material::MEAT, 1)]);
        assert_eq!(shop.held, 4);
    }

    #[test]
    fn a_chute_with_nothing_to_land_on_holds_its_stack() {
        let mut w = yard(0);
        put(&mut w, at(11, 11), Furniture::Chute);
        lay(&mut w, at(11, 11), material::STONE, 4);
        assert_eq!(
            w.belt_info(at(11, 11)).unwrap().stalled,
            "Nothing to land on"
        );
        for _ in 0..60 {
            w.step();
        }
        assert_eq!(w.belt_loads[&at(11, 11)].amount, 4);
    }

    #[test]
    fn taking_up_a_belt_gives_its_goods_back_to_the_ground() {
        let mut w = yard(0);
        lay(&mut w, at(4, 6), material::STONE, 7);
        w.drop_furniture(at(4, 6));
        assert!(!w.belt_loads.contains_key(&at(4, 6)));
        assert_eq!(
            w.piles
                .values()
                .filter(|p| p.material == material::STONE)
                .map(|p| u32::from(p.amount))
                .sum::<u32>(),
            7
        );
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_stack_on_a_belt_is_saved_and_hashed() {
        let mut w = yard(0);
        lay(&mut w, at(4, 6), material::STONE, 7);
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.belt_loads, w.belt_loads);
        assert_eq!(back.state_hash(), w.state_hash());
        let empty = yard(0);
        assert_ne!(
            empty.state_hash(),
            w.state_hash(),
            "the load is in the hash"
        );
    }

    fn food_in(w: &World, corner: Pos) -> u32 {
        (0..2)
            .flat_map(|dx| (0..2).map(move |dy| at(corner.x + dx, corner.y + dy)))
            .filter_map(|p| w.piles.get(&p))
            .filter(|p| p.material == material::FOOD)
            .map(|p| u32::from(p.amount))
            .sum()
    }

    fn warehouse(w: &mut World, corner: Pos, filter: Option<MaterialId>, priority: u8) {
        w.submit(Command::SetZone {
            area: Area::new(corner, at(corner.x + 1, corner.y + 1)),
            zone: Some(ZoneKind::Warehouse),
        });
        w.submit(Command::SetWarehouse {
            at: corner,
            filter,
            priority,
        });
        w.apply_pending();
    }

    #[test]
    fn a_warehouse_needs_four_tiles_is_a_stockpile_and_clearing_it_frees_the_tiles() {
        let mut w = yard(0);
        w.submit(Command::SetZone {
            area: Area::new(at(6, 6), at(7, 6)),
            zone: Some(ZoneKind::Warehouse),
        });
        w.apply_pending();
        assert!(w.zone_at(at(6, 6)).is_none(), "two tiles are too few");
        assert!(!w.stockpile.contains(&at(6, 6)));
        warehouse(&mut w, at(6, 6), None, 1);
        assert!(w.stockpile.contains(&at(7, 7)));
        w.submit(Command::SetZone {
            area: Area::new(at(6, 6), at(7, 7)),
            zone: None,
        });
        w.apply_pending();
        assert!(w.zone_at(at(6, 6)).is_none());
        assert!(!w.stockpile.contains(&at(7, 7)), "no longer a stockpile");
        warehouse(&mut w, at(6, 6), None, 1);
        w.submit(Command::SetZone {
            area: Area::new(at(6, 6), at(7, 7)),
            zone: Some(ZoneKind::Temple),
        });
        w.apply_pending();
        assert!(!w.stockpile.contains(&at(6, 6)), "replaced by another zone");
        w.check_invariants().unwrap();
    }

    #[test]
    fn the_priority_is_clamped_and_the_filter_is_kept_and_saved() {
        let mut w = yard(0);
        warehouse(&mut w, at(6, 6), Some(material::WOOD), 9);
        let (_, z) = w.zone_at(at(7, 7)).expect("a zone");
        assert_eq!((z.filter, z.priority), (Some(material::WOOD), 2));
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        let (_, z) = back.zone_at(at(7, 7)).expect("a zone");
        assert_eq!((z.filter, z.priority), (Some(material::WOOD), 2));
        assert_eq!(back.state_hash(), w.state_hash());
        w.submit(Command::SetWarehouse {
            at: at(0, 0),
            filter: None,
            priority: 0,
        });
        w.apply_pending();
        let (_, z) = w.zone_at(at(7, 7)).unwrap();
        assert_eq!(
            z.priority, 2,
            "a tile outside any warehouse changes nothing"
        );
    }

    #[test]
    fn haulers_fill_the_higher_priority_warehouse_first_and_keep_off_other_goods() {
        let mut w = yard(0);
        warehouse(&mut w, at(6, 6), None, 0);
        warehouse(&mut w, at(11, 11), None, 2);
        for _ in 0..150 {
            w.step();
        }
        let (low, high) = (food_in(&w, at(6, 6)), food_in(&w, at(11, 11)));
        assert!(high > 0, "the far warehouse of priority 2 is filled");
        assert_eq!(low, 0, "the near one of priority 0 waits: {low}");
        let mut w = yard(0);
        warehouse(&mut w, at(6, 6), Some(material::STONE), 2);
        for _ in 0..300 {
            w.step();
        }
        assert_eq!(food_in(&w, at(6, 6)), 0, "the filter keeps food out");
    }

    #[test]
    fn a_hauler_lays_its_load_on_a_powered_belt_that_ends_at_the_warehouse() {
        let mut w = yard(0);
        for x in 3..=5 {
            w.drop_furniture(at(x, 6));
            put(&mut w, at(x, 6), Furniture::Axle);
            put(&mut w, at(x, 7), Furniture::Belt(0));
        }
        warehouse(&mut w, at(6, 6), None, 2);
        w.submit(Command::AddGoods {
            at: at(2, 7),
            material: material::STONE,
            amount: 20,
        });
        let mut seen = false;
        for _ in 0..400 {
            step(&mut w);
            seen |= !w.belt_loads.is_empty();
        }
        assert!(seen, "some stack rode a belt");
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_warehouse_stamps_as_w_and_reads_back() {
        let mut w = yard(0);
        warehouse(&mut w, at(6, 6), None, 1);
        put(&mut w, at(3, 8), Furniture::Belt(2));
        put(&mut w, at(4, 8), Furniture::Chute);
        let stamp = w
            .capture(Area::new(at(3, 6), at(7, 8)), "Dock")
            .expect("captured");
        let text = stamp.to_text();
        assert!(text.contains('w'), "{text}");
        assert!(text.contains("Belt2") && text.contains("Chute"), "{text}");
        let back = crate::Stamp::from_text(&text).expect("reads");
        assert_eq!(back.zones(at(0, 0)), stamp.zones(at(0, 0)));
        assert_eq!(back.cells(), stamp.cells());
        assert!(
            stamp
                .zones(at(0, 0))
                .iter()
                .any(|(_, k)| *k == ZoneKind::Warehouse)
        );
    }
}

mod carts {
    use super::conveyors::{step, yard};
    use super::*;
    use crate::MaterialId;
    use crate::world::{CART_CAPACITY, Cart};

    fn cart_of(material: MaterialId, amount: u16) -> Cart {
        Cart {
            material,
            amount,
            heading: 4,
            progress: 0,
            returning: false,
            entry_z: Z,
        }
    }

    /// Three motor tracks (or plain tracks) along y = 6 from x = 3, a stop
    /// at (6, 6) and a stone-only warehouse at (7, 6).
    fn rail(motor: bool) -> World {
        let mut w = yard(0);
        for x in 3..=5 {
            w.drop_furniture(at(x, 6));
            put(
                &mut w,
                at(x, 6),
                if motor {
                    Furniture::MotorTrack
                } else {
                    Furniture::Track
                },
            );
        }
        put(&mut w, at(6, 6), Furniture::TrackStop);
        w.submit(Command::SetZone {
            area: Area::new(at(7, 6), at(8, 7)),
            zone: Some(ZoneKind::Warehouse),
        });
        w.submit(Command::SetWarehouse {
            at: at(7, 6),
            filter: Some(material::STONE),
            priority: 0,
        });
        w.apply_pending();
        w
    }

    fn stone_at_stop(w: &World) -> u32 {
        w.piles
            .iter()
            .filter(|(p, pile)| p.x >= 7 && pile.material == material::STONE)
            .map(|(_, pile)| u32::from(pile.amount))
            .sum()
    }

    fn deliver(w: &mut World, max: u32) -> Option<u32> {
        (1..=max).find(|_| {
            step(w);
            stone_at_stop(w) == 10
        })
    }

    #[test]
    fn a_cart_on_motor_track_rolls_to_the_stop_unloads_and_rolls_back() {
        let mut w = rail(true);
        w.carts.insert(at(3, 6), cart_of(material::STONE, 10));
        let t = deliver(&mut w, 200).expect("delivered");
        assert!((25..=80).contains(&t), "three tiles at 10 ticks: {t}");
        for _ in 0..300 {
            step(&mut w);
        }
        let (&p, c) = w.carts.iter().next().expect("one cart");
        assert_eq!(c.amount, 0, "empty after the stop");
        assert!(w.furniture.contains_key(&p));
        w.check_invariants().unwrap();
    }

    #[test]
    fn motor_track_without_power_holds_its_cart_and_says_so() {
        let mut w = rail(true);
        w.carts.insert(at(3, 6), cart_of(material::STONE, 10));
        for _ in 0..200 {
            w.step();
        }
        assert!(w.carts.contains_key(&at(3, 6)), "it has not moved");
        assert_eq!(stone_at_stop(&w), 0);
        assert_eq!(w.cart_info(at(3, 6)).unwrap().why, "No power");
    }

    #[test]
    fn plain_track_waits_for_a_pusher_then_a_citizen_pushes_it_slowly() {
        let mut w = rail(false);
        w.carts.insert(at(3, 6), cart_of(material::STONE, 10));
        assert_eq!(w.cart_info(at(3, 6)).unwrap().why, "Waiting for a pusher");
        let t = deliver(&mut w, 1500).expect("pushed all the way");
        assert!(t > 60, "a pusher moves it at half speed or less: {t}");
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_stop_with_a_full_stockpile_keeps_its_cart_and_says_so() {
        let mut w = rail(true);
        for x in 7..=8 {
            for y in 6..=7 {
                w.add_goods(at(x, y), material::STONE, 40);
            }
        }
        w.carts.insert(at(6, 6), cart_of(material::STONE, 10));
        for _ in 0..50 {
            w.step();
        }
        assert_eq!(w.carts[&at(6, 6)].amount, 10);
        assert_eq!(w.cart_info(at(6, 6)).unwrap().why, "Stockpile is full");
    }

    #[test]
    fn a_stop_beside_a_warehouse_of_other_goods_does_not_unload() {
        let mut w = rail(true);
        w.carts.insert(at(6, 6), cart_of(material::WOOD, 10));
        for _ in 0..50 {
            w.step();
        }
        assert_eq!(w.carts[&at(6, 6)].amount, 10, "the filter turns it away");
    }

    #[test]
    fn a_cart_costs_two_wood_and_a_metal_and_gives_them_back_with_its_load() {
        let mut w = rail(true);
        w.submit(Command::PlaceCart {
            at: at(3, 6),
            on: true,
        });
        w.apply_pending();
        assert!(w.carts.is_empty(), "no wood or metal in the piles");
        w.add_goods(at(1, 3), material::WOOD, 5);
        w.add_goods(at(2, 3), material::METAL, 1);
        w.submit(Command::PlaceCart {
            at: at(0, 6),
            on: true,
        });
        w.apply_pending();
        assert!(w.carts.is_empty(), "not on track");
        w.submit(Command::PlaceCart {
            at: at(3, 6),
            on: true,
        });
        w.apply_pending();
        assert_eq!(w.carts.len(), 1);
        assert_eq!(w.piles[&at(1, 3)].amount, 3);
        assert!(w.piles.get(&at(2, 3)).is_none_or(|p| p.amount == 0));
        w.submit(Command::PlaceCart {
            at: at(3, 6),
            on: true,
        });
        w.apply_pending();
        assert_eq!(w.carts.len(), 1, "one cart to a tile");
        w.carts.get_mut(&at(3, 6)).unwrap().amount = 4;
        w.carts.get_mut(&at(3, 6)).unwrap().material = material::STONE;
        w.submit(Command::PlaceCart {
            at: at(3, 6),
            on: false,
        });
        w.apply_pending();
        assert!(w.carts.is_empty());
        let total = |m: MaterialId| -> u32 {
            w.piles
                .values()
                .filter(|p| p.material == m)
                .map(|p| u32::from(p.amount))
                .sum()
        };
        assert_eq!(total(material::WOOD), 5);
        assert_eq!(total(material::METAL), 1);
        assert_eq!(total(material::STONE), 4);
    }

    #[test]
    fn removing_the_track_takes_the_cart_with_it_and_the_goods_fall() {
        let mut w = rail(true);
        w.carts.insert(at(4, 6), cart_of(material::STONE, 7));
        w.drop_furniture(at(4, 6));
        assert!(w.carts.is_empty());
        let stone: u32 = w
            .piles
            .values()
            .filter(|p| p.material == material::STONE)
            .map(|p| u32::from(p.amount))
            .sum();
        assert_eq!(stone, 7);
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_cart_holds_ten_and_a_hauler_loads_a_stack_into_an_empty_cart() {
        assert_eq!(CART_CAPACITY, 10);
        let mut w = rail(true);
        w.carts.insert(at(3, 6), cart_of(0, 0));
        w.submit(Command::AddGoods {
            at: at(2, 6),
            material: material::STONE,
            amount: 10,
        });
        let mut loaded = false;
        for _ in 0..500 {
            step(&mut w);
            loaded |= w.carts.values().any(|c| c.amount > 0);
        }
        assert!(loaded, "the hauler put stone in the cart");
        assert!(stone_at_stop(&w) > 0, "and it reached the stockpile");
    }

    fn raider_hurt_after_cart(standing_on_track: bool) -> bool {
        let mut w = scene(0, 1);
        let r = raider_at(&w);
        let id = w.raiders.iter().next().map(|(i, _)| i).unwrap();
        put(&mut w, Pos::new(r.x - 3, r.y + 1, Z), Furniture::WaterWheel);
        for dx in -2..=0 {
            put(&mut w, Pos::new(r.x + dx, r.y + 1, Z), Furniture::Axle);
            put(&mut w, Pos::new(r.x + dx, r.y, Z), Furniture::MotorTrack);
        }
        w.carts
            .insert(Pos::new(r.x - 2, r.y, Z), cart_of(material::STONE, 3));
        let spot = if standing_on_track {
            r
        } else {
            Pos::new(r.x, r.y + 4, Z)
        };
        for _ in 0..80 {
            w.submit(Command::PourWater {
                area: Area::single(Pos::new(r.x - 3, r.y + 2, Z)),
                on: true,
            });
            let raider = w.raiders.get_mut(id).expect("alive");
            raider.pos = spot;
            raider.move_cooldown = 1000;
            w.step();
            if w.raiders.get(id).is_none() {
                return true;
            }
        }
        !w.raiders.get(id).unwrap().body.is_whole()
    }

    #[test]
    fn a_rolling_cart_cuts_a_raider_in_its_way_and_leaves_one_off_the_track_alone() {
        assert!(
            raider_hurt_after_cart(true),
            "the cart rolled onto the raider"
        );
        assert!(!raider_hurt_after_cart(false), "nobody else was there");
    }
}

mod lifts {
    use super::conveyors::yard;
    use super::*;
    use crate::{Shape, Tile};

    const LOW: i32 = Z - 1;

    fn low(x: i32, y: i32) -> Pos {
        Pos::new(x, y, LOW)
    }

    /// The conveyor yard with a floored cavity one level down under
    /// x 0..9, y 3..9, and a lift column at (3, 6). `power_low` gives the
    /// cavity its own wheel, axles and water.
    fn shaft(power_low: bool) -> World {
        let mut w = yard(0);
        for x in 0..9 {
            for y in 3..9 {
                w.map
                    .set(low(x, y), Tile::new(0, Shape::Floor).with_revealed(true));
            }
        }
        w.drop_furniture(at(3, 6));
        put(&mut w, at(3, 6), Furniture::Lift);
        put(&mut w, low(3, 6), Furniture::Lift);
        if power_low {
            put(&mut w, low(2, 5), Furniture::WaterWheel);
            put(&mut w, low(3, 5), Furniture::Axle);
        }
        w
    }

    fn pour_low(w: &mut World) {
        w.submit(Command::PourWater {
            area: Area::single(low(2, 4)),
            on: true,
        });
        w.step();
    }

    fn flag(w: &World, p: Pos) -> bool {
        w.map.get(p).is_some_and(|t| t.lift())
    }

    #[test]
    fn a_lift_tile_runs_when_it_has_power_and_stops_when_it_loses_it() {
        let mut w = shaft(false);
        for _ in 0..30 {
            w.submit(Command::PourWater {
                area: Area::single(at(2, 4)),
                on: true,
            });
            pour_low(&mut w);
        }
        assert!(flag(&w, at(3, 6)), "the surface tile has an axle beside it");
        assert!(!flag(&w, low(3, 6)), "the lower tile has no network");
        assert_eq!(w.cart_info(low(3, 6)).map(|i| i.why), Some(""));
        w.submit(Command::PourWater {
            area: Area::single(at(2, 4)),
            on: false,
        });
        for _ in 0..40 {
            w.step();
        }
        assert!(!flag(&w, at(3, 6)), "no water, no wheel, no lift");
        w.check_invariants().unwrap();
    }

    fn descends(power_low: bool) -> Option<u64> {
        let mut w = shaft(power_low);
        w.submit(Command::Designate {
            area: Area::single(low(9, 5)),
            order: crate::DigOrder::new(crate::DigKind::Floor),
        });
        let mut last = None;
        for _ in 0..600 {
            w.submit(Command::PourWater {
                area: Area::single(at(2, 4)),
                on: true,
            });
            pour_low(&mut w);
            let c = w.citizens.iter().next().unwrap().1;
            if c.pos.z == LOW {
                last = Some(w.tick);
                assert_eq!(
                    c.move_cooldown,
                    crate::LIFT_TICKS,
                    "a lift step costs {} ticks",
                    crate::LIFT_TICKS
                );
                break;
            }
        }
        last
    }

    #[test]
    fn a_citizen_rides_a_running_lift_down_and_pays_twenty_ticks_for_the_level() {
        assert!(descends(true).is_some(), "walked down by the lift");
    }

    #[test]
    fn with_the_lower_tile_unpowered_nobody_can_use_the_lift() {
        assert!(descends(false).is_none(), "the shaft is closed");
    }

    #[test]
    fn a_cart_rides_a_running_lift_to_track_on_the_level_below() {
        let mut w = shaft(true);
        put(&mut w, at(4, 6), Furniture::Track);
        put(&mut w, low(4, 6), Furniture::Track);
        w.carts.insert(
            at(3, 6),
            super::super::Cart {
                material: material::STONE,
                amount: 5,
                heading: 4,
                progress: 0,
                returning: false,
                entry_z: Z,
            },
        );
        let mut at_low = None;
        for _ in 0..400 {
            w.submit(Command::PourWater {
                area: Area::single(at(2, 4)),
                on: true,
            });
            pour_low(&mut w);
            if w.carts.keys().any(|p| p.z == LOW) {
                at_low = Some(w.tick);
                break;
            }
        }
        assert!(at_low.is_some(), "the cart came down");
        w.check_invariants().unwrap();
    }
}

/// Rules the mutation run found no test for.
mod mutation_gaps {
    use super::conveyors::{step, yard};
    use super::*;
    use crate::{MaterialId, WorkshopKind};

    #[test]
    fn a_treadmill_turns_for_a_fed_tame_animal_and_not_a_hungry_one() {
        let mut w = scene(0, 0);
        put(&mut w, at(M + 2, M + 2), Furniture::Treadmill);
        put(&mut w, at(M + 3, M + 2), Furniture::Axle);
        w.submit(Command::SpawnTame {
            at: at(M + 2, M + 3),
            species: crate::Species::Tuskhog,
        });
        w.apply_pending();
        let ids: Vec<_> = w.animals.iter().map(|(id, _)| id).collect();
        assert_eq!(ids.len(), 1);
        let supply = |w: &mut World, hunger: u32| {
            for _ in 0..12 {
                let a = w.animals.get_mut(ids[0]).unwrap();
                a.pos = at(M + 2, M + 3);
                a.hunger = hunger;
                w.step();
            }
            w.power_info(at(M + 2, M + 2)).unwrap().supply
        };
        assert!(supply(&mut w, 0) > 0, "a fed animal walks it");
        assert_eq!(supply(&mut w, 3_001), 0, "a hungry one will not");
    }

    #[test]
    fn a_world_loaded_between_power_reads_keeps_the_supply_it_had() {
        let mut w = scene(0, 0);
        put(&mut w, at(M + 2, M + 2), Furniture::Treadmill);
        put(&mut w, at(M + 3, M + 2), Furniture::Axle);
        w.submit(Command::SpawnTame {
            at: at(M + 2, M + 3),
            species: crate::Species::Tuskhog,
        });
        w.apply_pending();
        let id = w.animals.iter().map(|(id, _)| id).next().unwrap();
        for _ in 0..12 {
            w.animals.get_mut(id).unwrap().pos = at(M + 2, M + 3);
            w.step();
        }
        while w.tick % 10 != 6 {
            w.step();
        }
        let before = w.power_info(at(M + 2, M + 2)).unwrap().supply;
        assert!(before > 0);
        w.animals.get_mut(id).unwrap().pos = at(M + 2, M + 6);
        let mut back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.power_info(at(M + 2, M + 2)).unwrap().supply, before);
        for _ in 0..30 {
            w.step();
            back.step();
            assert_eq!(w.state_hash(), back.state_hash());
        }
    }

    #[test]
    fn a_stack_the_stockpile_only_half_takes_keeps_the_rest_on_the_belt() {
        let mut w = yard(0);
        let area = Area::new(at(6, 6), at(7, 7));
        w.submit(Command::SetZone {
            area,
            zone: Some(ZoneKind::Warehouse),
        });
        w.submit(Command::SetWarehouse {
            at: at(6, 6),
            filter: Some(material::STONE),
            priority: 0,
        });
        w.apply_pending();
        w.belt_loads.insert(
            at(5, 6),
            super::super::BeltLoad {
                material: material::STONE as MaterialId,
                amount: 45,
                progress: 0,
            },
        );
        for _ in 0..60 {
            step(&mut w);
        }
        assert_eq!(w.piles.get(&at(6, 6)).map(|p| p.amount), Some(40));
        assert_eq!(w.belt_loads.get(&at(5, 6)).map(|l| l.amount), Some(5));
    }

    #[test]
    fn a_chute_drops_its_stack_in_ten_ticks() {
        let mut w = yard(0);
        put(&mut w, at(9, 9), Furniture::Chute);
        w.belt_loads.insert(
            at(9, 9),
            super::super::BeltLoad {
                material: material::STONE,
                amount: 4,
                progress: 0,
            },
        );
        let below = Pos::new(9, 9, 9);
        let mut landed = None;
        for t in 1..=40 {
            w.step();
            if landed.is_none() && w.piles.contains_key(&below) {
                landed = Some(t);
            }
        }
        let t = landed.expect("it lands");
        assert!((9..=12).contains(&t), "ten ticks, not twenty: {t}");
    }

    #[test]
    fn an_unpowered_millstone_makes_nothing() {
        let mut w = yard(0);
        put(
            &mut w,
            at(3, 8),
            Furniture::Workshop(WorkshopKind::Millstone),
        );
        w.submit(Command::AddGoods {
            at: at(1, 2),
            material: material::SUNROOT,
            amount: 4,
        });
        w.submit(Command::QueueAdd {
            at: at(3, 8),
            recipe: 0,
            count: 2,
        });
        w.apply_pending();
        w.submit(Command::PourWater {
            area: Area::single(at(2, 4)),
            on: false,
        });
        for _ in 0..800 {
            w.step();
            assert!(
                w.events().iter().all(|e| !matches!(
                    e,
                    crate::Event::Crafted { material: m, .. } if *m == material::FLOUR
                )),
                "no power, no flour"
            );
        }
    }

    #[test]
    fn a_standing_fire_warms_its_chunk_by_four() {
        let mut lit = scene(0, 0);
        let mut bare = scene(0, 0);
        let p = at(M + 2, M + 2);
        for w in [&mut lit, &mut bare] {
            run(w, 97);
        }
        lit.fires.left.insert(p, 8);
        for w in [&mut lit, &mut bare] {
            run(w, 30);
        }
        assert_eq!(lit.temperature_at(p), bare.temperature_at(p) + 4);
    }

    #[test]
    fn a_trap_fires_when_its_sensor_comes_on_and_not_when_it_goes_off() {
        let mut w = scene(1, 0);
        let wet = at(M + 4, M + 4);
        let s = at(M + 4, M + 6);
        let trap = at(M + 2, M + 2);
        mech(&mut w, s, MechKind::WaterSensor);
        mech(&mut w, trap, MechKind::Trap);
        link(&mut w, s, trap);
        w.submit(Command::SetSensor {
            at: s,
            watch: Some(wet),
            level: 1,
        });
        w.apply_pending();
        poll(&mut w);
        assert_eq!(w.trap_status(trap), "Ready");
        w.fluid.depth.insert(wet, 2);
        poll(&mut w);
        assert_eq!(w.trap_status(trap), "Resetting", "on: it fires");
        run(&mut w, TRAP_RESET + 5);
        assert_eq!(w.trap_status(trap), "Ready");
        w.fluid.depth.remove(&wet);
        poll(&mut w);
        assert!(!sensor_on(&w, s));
        assert_eq!(w.trap_status(trap), "Ready", "off: it does not fire");
    }

    #[test]
    fn emptying_a_cistern_by_a_drink_marks_its_pipes_stale_at_once() {
        let mut w = scene(1, 0);
        let c = at(M + 2, M + 2);
        put(&mut w, c, Furniture::Cistern);
        w.fluid.cisterns.insert(c, 2);
        w.fluid.plumb_stale = false;
        w.draw_cistern(c);
        assert!(!w.fluid.plumb_stale, "still holds one");
        w.draw_cistern(c);
        assert!(w.fluid.plumb_stale, "now empty, the runs must be re-read");
    }
}
