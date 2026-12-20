//! Milestone-gate checks for M8: power, pressure, signals, pumps, mills,
//! temperature, conveyors, traps, lifts and carts, and the m8fix follow-ups.
use sim::{
    Area, Command, DigKind, DigOrder, Furniture, Map, MechKind, Pos, Rng, Shape, Tile, World,
    WorkshopKind, material,
};

const Z: i32 = 10;

/// A surface world 16 by 16 with one citizen in the corner and food and
/// drink to last. Open sky above, rock below. `edit` shapes the map first.
fn yard_with(edit: impl FnOnce(&mut Map)) -> World {
    let mut map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
    edit(&mut map);
    let mut w = World::new(map);
    w.set_migration(false);
    w.submit(Command::PauseThreats { on: true });
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    for m in [material::FOOD, material::DRINK] {
        w.submit(Command::AddGoods {
            at: Pos::new(0, 1, Z),
            material: m,
            amount: 2000,
        });
    }
    w.apply_pending();
    w
}

fn yard() -> World {
    yard_with(|_| {})
}

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn put(w: &mut World, p: Pos, furniture: Furniture) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(p),
        furniture,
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

fn make_lake(map: &mut Map, p: Pos) {
    map.set(
        p,
        Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
    );
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
    }
    w.check_invariants().unwrap();
}

/// Has the citizen dig the tile out, which takes any piece on it with it.
fn remove(w: &mut World, p: Pos) {
    w.submit(Command::Designate {
        area: Area::single(p),
        order: DigOrder::new(DigKind::Channel),
    });
    for _ in 0..2000 {
        w.step();
        if !w.furniture().contains_key(&p) && !w.mechanisms().contains_key(&p) {
            return;
        }
    }
    panic!("{p:?} was never dug out");
}

mod power {
    use super::*;
    use sim::{DAY_TICKS, Wind};

    /// An axle line along y from x to x + len - 1.
    fn line(w: &mut World, x: i32, y: i32, len: i32) {
        for i in 0..len {
            put(w, at(x + i, y), Furniture::Axle);
        }
    }

    /// Runs the world while keeping 7 deep water poured at (2, 4), the
    /// tile beside the wheel, when there is a wheel.
    fn wet_run(w: &mut World, ticks: u64) {
        for _ in 0..ticks {
            if w.furniture().get(&at(2, 5)) == Some(&Furniture::WaterWheel) {
                w.submit(Command::PourWater {
                    area: Area::single(at(2, 4)),
                    on: true,
                });
            }
            w.step();
        }
    }

    /// A wheel with 2 deep water beside it, on a line of `len` axles.
    fn wheeled(len: i32) -> World {
        let mut w = yard();
        put(&mut w, at(2, 5), Furniture::WaterWheel);
        line(&mut w, 3, 5, len);
        w
    }

    #[test]
    fn two_axle_lines_are_two_networks_and_a_gap_splits_one() {
        let mut w = yard();
        line(&mut w, 1, 3, 3);
        line(&mut w, 1, 8, 3);
        run(&mut w, 12);
        let a = w.power_net_tiles(at(1, 3)).to_vec();
        let b = w.power_net_tiles(at(1, 8)).to_vec();
        assert_eq!(a.len(), 3);
        assert_eq!(b.len(), 3);
        assert!(a.iter().all(|p| !b.contains(p)));
        let mut w = yard();
        line(&mut w, 1, 3, 2);
        line(&mut w, 4, 3, 2);
        run(&mut w, 12);
        assert_eq!(w.power_net_tiles(at(1, 3)).len(), 2);
        put(&mut w, at(3, 3), Furniture::Gear);
        run(&mut w, 12);
        assert_eq!(w.power_net_tiles(at(1, 3)).len(), 5);
    }

    #[test]
    fn a_machine_touching_two_lines_joins_them_and_removing_a_piece_splits() {
        let mut w = yard();
        line(&mut w, 1, 3, 2);
        put(&mut w, at(3, 3), Furniture::Motor);
        line(&mut w, 4, 3, 2);
        run(&mut w, 12);
        assert_eq!(w.power_net_tiles(at(1, 3)).len(), 5);
        remove(&mut w, at(3, 3));
        run(&mut w, 12);
        assert_eq!(w.power_net_tiles(at(1, 3)).len(), 2);
    }

    #[test]
    fn a_water_wheel_gives_ten_only_beside_water_two_deep() {
        let mut w = wheeled(1);
        wet_run(&mut w, 12);
        let info = w.power_info(at(2, 5)).unwrap();
        assert_eq!(info.supply, 10);
        assert_eq!(info.why, "Turning");
        let mut dry = yard();
        put(&mut dry, at(2, 5), Furniture::WaterWheel);
        line(&mut dry, 3, 5, 1);
        run(&mut dry, 12);
        assert_eq!(dry.power_info(at(2, 5)).unwrap().supply, 0);
    }

    #[test]
    fn a_windmill_follows_the_days_wind_and_stops_under_a_roof() {
        let mut seen = [false; 3];
        let mut w = yard();
        put(&mut w, at(2, 2), Furniture::Windmill);
        line(&mut w, 3, 2, 1);
        for _ in 0..30 {
            run(&mut w, 12);
            let want = match w.wind() {
                Wind::Calm => 0,
                Wind::Breeze => 4,
                Wind::Gale => 10,
            };
            assert_eq!(w.power_info(at(2, 2)).unwrap().supply, want);
            seen[want as usize / 4] = true;
            run(&mut w, DAY_TICKS - 12);
        }
        assert!(seen.iter().all(|&s| s), "calm, breeze and gale all happen");
        let mut roofed = yard_with(|m| {
            for x in 1..5 {
                m.set(at(x, 2).up(), Tile::new(material::STONE, Shape::Wall));
            }
        });
        put(&mut roofed, at(2, 2), Furniture::Windmill);
        line(&mut roofed, 3, 2, 1);
        run(&mut roofed, 12);
        assert_eq!(roofed.power_info(at(2, 2)).unwrap().supply, 0);
    }

    #[test]
    fn a_motor_slows_by_supply_over_demand_never_under_a_quarter() {
        for (motors, want) in [(2, 100u8), (3, 66), (5, 40), (8, 25)] {
            let mut w = wheeled(motors);
            for i in 0..motors {
                put(&mut w, at(3 + i, 6), Furniture::Motor);
            }
            wet_run(&mut w, 12);
            let seen = w.power_ratio(at(3, 6));
            assert!(
                seen.abs_diff(want) <= 1,
                "{motors} motors: {seen} vs {want}"
            );
        }
    }

    #[test]
    fn a_motor_alone_says_no_axle_and_on_a_dead_net_no_power() {
        let mut w = yard();
        put(&mut w, at(5, 5), Furniture::Motor);
        run(&mut w, 12);
        assert_eq!(w.power_ratio(at(5, 5)), 0);
        assert_eq!(w.power_info(at(5, 5)).unwrap().why, "No axle");
        line(&mut w, 6, 5, 1);
        run(&mut w, 12);
        assert_eq!(w.power_info(at(5, 5)).unwrap().why, "No power");
        assert_eq!(w.power_ratio(at(3, 3)), 0, "a bare tile has no ratio");
    }

    #[test]
    fn a_long_line_loses_a_unit_per_ten_axles() {
        let mut w = wheeled(10);
        wet_run(&mut w, 12);
        assert_eq!(w.power_info(at(3, 5)).unwrap().lost, 1);
        let mut w = wheeled(9);
        wet_run(&mut w, 12);
        assert_eq!(w.power_info(at(3, 5)).unwrap().lost, 0);
    }

    #[test]
    fn taking_away_the_source_drops_the_ratio_and_a_treadmill_needs_an_animal() {
        let mut w = wheeled(1);
        put(&mut w, at(4, 5), Furniture::Motor);
        wet_run(&mut w, 12);
        assert_eq!(w.power_ratio(at(4, 5)), 100);
        remove(&mut w, at(2, 5));
        wet_run(&mut w, 12);
        assert_eq!(w.power_ratio(at(4, 5)), 0);
        let mut t = yard();
        put(&mut t, at(2, 5), Furniture::Treadmill);
        line(&mut t, 3, 5, 1);
        run(&mut t, 12);
        assert_eq!(t.power_info(at(2, 5)).unwrap().supply, 0);
    }

    #[test]
    fn power_survives_a_save_and_the_hash_matches() {
        let mut w = wheeled(3);
        put(&mut w, at(6, 5), Furniture::Motor);
        wet_run(&mut w, 12);
        let before = w.power_info(at(6, 5)).unwrap();
        let mut back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.state_hash(), w.state_hash());
        wet_run(&mut back, 12);
        wet_run(&mut w, 12);
        assert_eq!(back.power_info(at(6, 5)), Some(before));
        assert_eq!(back.state_hash(), w.state_hash());
    }

    #[test]
    fn the_furniture_codes_and_tile_bits_are_unique() {
        let mut all = vec![
            Furniture::Axle,
            Furniture::Gear,
            Furniture::WaterWheel,
            Furniture::Windmill,
            Furniture::Treadmill,
            Furniture::Motor,
            Furniture::Pump,
            Furniture::ScrewPump,
            Furniture::Cistern,
            Furniture::Bellows,
            Furniture::Chute,
            Furniture::Lift,
            Furniture::Track,
            Furniture::MotorTrack,
            Furniture::TrackStop,
        ];
        all.push(Furniture::Belt(0));
        for kind in WorkshopKind::ALL {
            all.push(Furniture::Workshop(kind));
        }
        let mut codes: Vec<u64> = all.iter().map(|f| f.code()).collect();
        let n = codes.len();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), n);
        assert_eq!(WorkshopKind::ALL.len(), 16);
        let t = Tile::new(material::STONE, Shape::Floor);
        assert!(!t.blocked() && !t.lift());
        let b = t.with_blocked(true);
        assert!(b.blocked() && !b.lift());
        let l = t.with_lift(true);
        assert!(l.lift() && !l.blocked());
        let both = b.with_lift(true);
        assert!(both.blocked() && both.lift());
        assert!(!both.with_blocked(false).blocked() && both.with_blocked(false).lift());
        assert_eq!(both.material(), material::STONE);
        assert_eq!(both.shape(), Shape::Floor);
    }
}

mod pressure {
    use super::*;
    use sim::Mech;

    /// A lake at (2, 4) and a run of pipes from x 3 to `to` along y 4.
    fn plumbed(to: i32, gate: Option<i32>) -> World {
        let mut w = yard_with(|m| {
            make_lake(m, at(2, 4));
            m.set(at(3, 4).up(), Tile::new(material::STONE, Shape::Floor));
        });
        for x in 3..=to {
            let kind = if gate == Some(x) {
                MechKind::Floodgate
            } else {
                MechKind::PlumbPipe
            };
            mech(&mut w, at(x, 4), kind);
        }
        w
    }

    fn gate_shut(w: &World, p: Pos) -> bool {
        w.mechanisms().get(&p).and_then(Mech::gate).unwrap().shut
    }

    #[test]
    fn a_run_beside_a_lake_fills_and_a_pipe_above_the_lake_stays_dry() {
        let mut w = plumbed(9, None);
        mech(&mut w, at(3, 4).up(), MechKind::PlumbPipe);
        run(&mut w, 600);
        for x in 3..=9 {
            assert!(w.pipe_wet(at(x, 4)), "pipe {x}");
        }
        assert!(w.water_depth(at(9, 4)) > 0, "the end is kept wet");
        assert!(!w.pipe_wet(at(3, 4).up()), "above the lake level");
    }

    #[test]
    fn a_pipe_with_no_source_is_dry() {
        let mut w = yard();
        for x in 3..9 {
            mech(&mut w, at(x, 4), MechKind::PlumbPipe);
        }
        run(&mut w, 300);
        assert!((3..9).all(|x| !w.pipe_wet(at(x, 4))));
    }

    #[test]
    fn a_shut_floodgate_cuts_the_run_and_opening_it_restores_it() {
        let mut w = plumbed(8, Some(6));
        run(&mut w, 600);
        assert!(w.pipe_wet(at(7, 4)) && w.pipe_wet(at(8, 4)), "open passes");
        w.submit(Command::SetGate {
            at: at(6, 4),
            shut: true,
        });
        run(&mut w, 700);
        assert!(w.pipe_wet(at(4, 4)) && w.pipe_wet(at(5, 4)), "upstream wet");
        assert!(!w.pipe_wet(at(7, 4)) && !w.pipe_wet(at(8, 4)), "downstream dry");
        assert_eq!(w.water_depth(at(6, 4)), 0, "no water in the shut gate");
        w.submit(Command::SetGate {
            at: at(6, 4),
            shut: false,
        });
        run(&mut w, 700);
        assert!(w.pipe_wet(at(8, 4)));
    }

    #[test]
    fn a_shut_grate_door_and_hatch_bar_walkers_and_unlocking_frees_them() {
        let mut w = yard_with(|m| {
            m.set(at(9, 9), Tile::new(material::STONE, Shape::Stair).with_revealed(true));
        });
        mech(&mut w, at(5, 5), MechKind::Grate);
        mech(&mut w, at(6, 5), MechKind::Door);
        mech(&mut w, at(9, 9), MechKind::Hatch);
        mech(&mut w, at(7, 7), MechKind::Hatch);
        assert!(w.mechanisms().get(&at(7, 7)).is_none(), "a hatch needs a stair");
        for p in [at(5, 5), at(6, 5), at(9, 9)] {
            assert!(!w.barred(p));
            w.submit(Command::SetGate { at: p, shut: true });
            w.apply_pending();
            assert!(w.barred(p), "{p:?}");
            assert!(gate_shut(&w, p));
        }
        w.submit(Command::SetGate {
            at: at(6, 5),
            shut: false,
        });
        w.apply_pending();
        assert!(!w.barred(at(6, 5)));
        run(&mut w, 50);
    }

    #[test]
    fn a_citizen_standing_on_a_gate_is_moved_off_when_it_shuts() {
        let mut w = yard();
        mech(&mut w, at(0, 0), MechKind::Door);
        w.submit(Command::SetGate {
            at: at(0, 0),
            shut: true,
        });
        w.apply_pending();
        let c = w.citizens().iter().next().unwrap().1.pos;
        assert_ne!(c, at(0, 0));
        run(&mut w, 20);
    }

    #[test]
    fn a_floodgate_and_a_pipe_fit_only_on_floor() {
        let mut w = yard_with(|m| m.set(at(4, 4), Tile::new(material::STONE, Shape::Wall)));
        mech(&mut w, at(4, 4), MechKind::PlumbPipe);
        mech(&mut w, at(4, 4), MechKind::Floodgate);
        assert!(w.mechanisms().get(&at(4, 4)).is_none());
        mech(&mut w, at(5, 4), MechKind::Floodgate);
        assert!(w.mechanisms().get(&at(5, 4)).is_some());
    }

    #[test]
    fn a_lever_link_shuts_a_gate_and_dropping_the_gate_unlinks_it() {
        let mut w = yard();
        mech(&mut w, at(2, 2), MechKind::Lever);
        mech(&mut w, at(4, 2), MechKind::Grate);
        mech(&mut w, at(5, 2), MechKind::Door);
        for t in [at(4, 2), at(5, 2)] {
            w.submit(Command::LinkLever {
                lever: at(2, 2),
                target: t,
                on: true,
            });
        }
        w.apply_pending();
        w.submit(Command::PullLever { lever: at(2, 2) });
        for _ in 0..600 {
            w.step();
            if w.barred(at(4, 2)) {
                break;
            }
        }
        assert!(w.barred(at(4, 2)) && w.barred(at(5, 2)));
        w.submit(Command::LinkLever {
            lever: at(2, 2),
            target: at(5, 2),
            on: false,
        });
        w.apply_pending();
        w.submit(Command::PullLever { lever: at(2, 2) });
        for _ in 0..600 {
            w.step();
            if !w.barred(at(4, 2)) {
                break;
            }
        }
        assert!(!w.barred(at(4, 2)));
        assert!(w.barred(at(5, 2)), "the unlinked door stays shut");
    }

    #[test]
    fn gates_and_pipe_runs_survive_a_save() {
        let mut w = plumbed(8, Some(6));
        mech(&mut w, at(5, 6), MechKind::Door);
        w.submit(Command::SetGate {
            at: at(6, 4),
            shut: true,
        });
        w.submit(Command::SetGate {
            at: at(5, 6),
            shut: true,
        });
        run(&mut w, 400);
        let mut back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.state_hash(), w.state_hash());
        assert!(back.barred(at(5, 6)));
        run(&mut back, 700);
        run(&mut w, 700);
        assert_eq!(back.state_hash(), w.state_hash());
        assert!(back.pipe_wet(at(5, 4)) && !back.pipe_wet(at(8, 4)));
    }
}
