//! M8 gate checks that need raiders, the insides of the world or whole
//! machines running. The ones that only need the public interface are in
//! `tests/gate_m8.rs`.

use super::fight::tests::{M, Z, scene};
use super::mechanism::{Held, TRAP_RESET, TRAP_SPENT};
use super::{Furniture, Mech, MechKind, World};
use super::PRISON_DAYS;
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
        assert!(!sensor_on(&w, sensor_off), "pointed at nothing it stays off");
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
        assert!(matches!(
            w.trap_at(on).unwrap().held,
            Some(Held::Raider(_))
        ));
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
        assert!(until > w.tick + (PRISON_DAYS - 1) * DAY_TICKS, "days are served from now");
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
        let cells: std::collections::BTreeSet<Pos> =
            w.prisoners().iter().map(|c| c.cell).collect();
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
        assert!(health(&w).iter().zip(&before).all(|(a, b)| a < b), "both hurt");
        assert!(!w.trap_at(on).unwrap().stone);
        assert_eq!(w.piles().get(&on).map(|p| p.amount), Some(1));
        assert_eq!(w.trap_at(on).unwrap().ready_at, w.tick + TRAP_RESET);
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
        assert!(w.trap_at(on).unwrap().arm.is_none(), "the last use broke it");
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
        assert!(skies.len() > 1, "the day's weather moves the sky: {skies:?}");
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
        assert!(cold > warm + 10, "a cellar keeps food: {cold} against {warm}");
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
