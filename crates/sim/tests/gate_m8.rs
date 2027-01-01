//! Milestone-gate checks for M8: power, pressure, signals, pumps, mills,
//! temperature, conveyors, traps, lifts and carts, and the m8fix follow-ups.
use sim::{
    Area, Command, DigKind, DigOrder, Furniture, Map, MechKind, Pos, Rng, Shape, Tile,
    WorkshopKind, World, material,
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
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, Z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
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
        let mut open = yard();
        put(&mut open, at(2, 2), Furniture::Windmill);
        line(&mut open, 3, 2, 1);
        for _ in 0..30 {
            run(&mut roofed, 12);
            run(&mut open, 12);
            if open.wind() != Wind::Calm {
                break;
            }
            run(&mut roofed, DAY_TICKS - 12);
            run(&mut open, DAY_TICKS - 12);
        }
        assert_ne!(open.wind(), Wind::Calm, "a windy day comes");
        assert!(open.power_info(at(2, 2)).unwrap().supply > 0);
        assert_eq!(
            roofed.power_info(at(2, 2)).unwrap().supply,
            0,
            "on a windy day the roof still stops it"
        );
        assert_eq!(roofed.power_info(at(2, 2)).unwrap().why, "Roofed over");
    }

    #[test]
    fn the_line_loss_comes_off_what_motors_get() {
        let mut w = wheeled(10);
        put(&mut w, at(3, 6), Furniture::Motor);
        put(&mut w, at(4, 6), Furniture::Motor);
        wet_run(&mut w, 12);
        let seen = w.power_ratio(at(3, 6));
        assert!(seen.abs_diff(90) <= 1, "10 units less 1 lost: {seen}");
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
        assert_eq!(WorkshopKind::ALL.len(), 17);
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
        assert!(
            !w.pipe_wet(at(7, 4)) && !w.pipe_wet(at(8, 4)),
            "downstream dry"
        );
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
            m.set(
                at(9, 9),
                Tile::new(material::STONE, Shape::Stair).with_revealed(true),
            );
        });
        mech(&mut w, at(6, 5), MechKind::Door);
        mech(&mut w, at(9, 9), MechKind::Hatch);
        mech(&mut w, at(7, 7), MechKind::Hatch);
        assert!(
            w.mechanisms().get(&at(7, 7)).is_none(),
            "a hatch needs a stair"
        );
        for p in [at(6, 5), at(9, 9)] {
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

    /// A wall down x = 8 with a gap at y = 5, filled by a grate or left open.
    fn grate_wall(grate: bool) -> World {
        let mut w = yard_with(|m| {
            for y in 0..16 {
                if y != 5 {
                    m.set(
                        at(8, y),
                        Tile::new(material::STONE, Shape::Wall).with_revealed(true),
                    );
                }
            }
        });
        if grate {
            mech(&mut w, at(8, 5), MechKind::Grate);
        }
        w
    }

    #[test]
    fn water_flows_through_a_grate_but_walkers_do_not() {
        let mut w = grate_wall(true);
        assert!(w.mechanisms().get(&at(8, 5)).is_some());
        assert!(w.barred(at(8, 5)), "a fresh grate bars walkers");
        assert!(!w.connected(at(7, 5), at(9, 5)));
        w.submit(Command::SetGate {
            at: at(8, 5),
            shut: false,
        });
        w.apply_pending();
        assert!(w.barred(at(8, 5)), "a grate cannot be opened");
        for _ in 0..300 {
            w.submit(Command::PourWater {
                area: Area::single(at(7, 5)),
                on: true,
            });
            w.step();
        }
        assert!(w.water_depth(at(8, 5)) > 0, "water in the grate");
        assert!(w.water_depth(at(9, 5)) > 0, "water past the grate");
        assert!(
            grate_wall(false).connected(at(7, 5), at(9, 5)),
            "the gap is open without it"
        );
    }

    #[test]
    fn a_dire_wolf_cannot_cross_a_grate() {
        let mut w = grate_wall(true);
        w.submit(Command::SpawnAnimal {
            at: at(12, 5),
            species: sim::Species::DireWolf,
        });
        w.apply_pending();
        run(&mut w, 1500);
        assert!(
            w.animals().iter().all(|(_, a)| a.pos.x > 8),
            "the wolf stays east of the grate"
        );
    }

    #[test]
    fn a_grate_survives_a_save_round_trip_still_barring_walkers() {
        let mut w = grate_wall(true);
        run(&mut w, 5);
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.state_hash(), w.state_hash());
        assert!(matches!(
            loaded.mechanisms().get(&at(8, 5)),
            Some(sim::Mech::Grate(_))
        ));
        assert!(loaded.barred(at(8, 5)));
        assert!(!loaded.connected(at(7, 5), at(9, 5)));
    }

    #[test]
    fn a_lever_link_shuts_a_gate_and_dropping_the_gate_unlinks_it() {
        let mut w = yard();
        mech(&mut w, at(2, 2), MechKind::Lever);
        mech(&mut w, at(5, 2), MechKind::Door);
        w.submit(Command::LinkLever {
            lever: at(2, 2),
            target: at(5, 2),
            on: true,
        });
        w.apply_pending();
        w.submit(Command::PullLever { lever: at(2, 2) });
        for _ in 0..600 {
            w.step();
            if w.barred(at(5, 2)) {
                break;
            }
        }
        assert!(w.barred(at(5, 2)));
        w.submit(Command::LinkLever {
            lever: at(2, 2),
            target: at(5, 2),
            on: false,
        });
        w.apply_pending();
        w.submit(Command::PullLever { lever: at(2, 2) });
        for _ in 0..600 {
            w.step();
            if !w.barred(at(5, 2)) {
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

mod pumps {
    use super::*;
    use sim::{CISTERN_CAPACITY, PUMP_LIFT, SCREW_LIFT};

    fn above(x: i32) -> Pos {
        at(x, 4).up()
    }

    /// Pours 7 deep water at (2, 4) every tick, as a lake would hold.
    fn wet_run(w: &mut World, ticks: u64) {
        for _ in 0..ticks {
            w.submit(Command::PourWater {
                area: Area::single(at(2, 4)),
                on: true,
            });
            w.step();
        }
    }

    /// A wheel at (2, 5) beside the water, `1 + extra` axles from (3, 5)
    /// with a motor under each extra one, and `piece` at (3, 4) with floor
    /// above it for an outlet. `wall` shuts the outlet.
    fn pumpyard(piece: Furniture, extra: i32, wall: bool) -> World {
        let mut w = yard_with(|m| {
            for x in 3..9 {
                let shape = if wall && x == 3 {
                    Shape::Wall
                } else {
                    Shape::Floor
                };
                m.set(
                    at(x, 4).up(),
                    Tile::new(material::STONE, shape).with_revealed(true),
                );
            }
        });
        put(&mut w, at(2, 5), Furniture::WaterWheel);
        for i in 0..=extra {
            put(&mut w, at(3 + i, 5), Furniture::Axle);
        }
        for i in 1..=extra {
            put(&mut w, at(3 + i, 6), Furniture::Motor);
        }
        put(&mut w, at(3, 4), piece);
        w
    }

    #[test]
    fn a_pump_at_full_power_wets_a_pipe_run_one_level_up() {
        let mut w = pumpyard(Furniture::Pump, 0, false);
        for x in 3..=8 {
            mech(&mut w, above(x), MechKind::PlumbPipe);
        }
        wet_run(&mut w, 600);
        let info = w.pump_info(at(3, 4)).unwrap();
        assert_eq!((info.rate as u32, info.why), (PUMP_LIFT, "Pumping"));
        assert!((3..=8).all(|x| w.pipe_wet(above(x))));
        assert!(w.water_depth(above(8)) > 0, "the open end is kept wet");
        assert_eq!(w.pump_info(at(2, 5)), None, "not a pump");
    }

    #[test]
    fn half_power_halves_the_lift_exactly_over_ten_passes() {
        let mut got = Vec::new();
        for extra in [0, 3] {
            let mut w = pumpyard(Furniture::Pump, extra, false);
            put(&mut w, above(3), Furniture::Cistern);
            wet_run(&mut w, 30);
            let start = w.cistern_stored(above(3)).unwrap();
            wet_run(&mut w, 100);
            got.push(w.cistern_stored(above(3)).unwrap() - start);
        }
        assert_eq!(got, vec![PUMP_LIFT as u16 * 10, PUMP_LIFT as u16 * 5]);
    }

    #[test]
    fn a_pump_without_power_water_or_outlet_says_why() {
        let mut w = yard_with(|m| make_lake(m, at(2, 4)));
        put(&mut w, at(3, 4), Furniture::Pump);
        run(&mut w, 30);
        let info = w.pump_info(at(3, 4)).unwrap();
        assert_eq!((info.rate, info.why), (0, "No axle"));
        put(&mut w, at(3, 5), Furniture::Axle);
        run(&mut w, 30);
        let info = w.pump_info(at(3, 4)).unwrap();
        assert_eq!((info.rate, info.why), (0, "No power"));
        let mut dry = pumpyard(Furniture::Pump, 0, false);
        run(&mut dry, 30);
        assert_eq!(dry.pump_info(at(3, 4)).unwrap().why, "No water to draw");
        let mut walled = pumpyard(Furniture::Pump, 0, true);
        wet_run(&mut walled, 30);
        assert_eq!(walled.pump_info(at(3, 4)).unwrap().why, "No outlet above");
    }

    #[test]
    fn a_pump_fills_a_cistern_to_the_brim_and_then_says_it_is_full() {
        let mut w = pumpyard(Furniture::Pump, 0, false);
        put(&mut w, above(3), Furniture::Cistern);
        assert_eq!(w.cistern_stored(above(3)), Some(0));
        wet_run(&mut w, 600);
        assert_eq!(w.cistern_stored(above(3)), Some(CISTERN_CAPACITY));
        let info = w.pump_info(at(3, 4)).unwrap();
        assert_eq!((info.rate, info.why), (0, "Cistern full"));
        assert_eq!(w.cistern_stored(at(3, 4)), None, "not a cistern");
    }

    #[test]
    fn a_pipe_beside_a_filled_cistern_is_wet_and_beside_an_empty_one_dry() {
        let mut w = pumpyard(Furniture::Pump, 0, false);
        put(&mut w, above(3), Furniture::Cistern);
        for x in 4..=6 {
            mech(&mut w, above(x), MechKind::PlumbPipe);
        }
        run(&mut w, 300);
        assert!(
            (4..=6).all(|x| !w.pipe_wet(above(x))),
            "an empty cistern gives none"
        );
        wet_run(&mut w, 400);
        assert!((4..=6).all(|x| w.pipe_wet(above(x))));
        assert!(
            w.irrigated(above(7)),
            "a plot beside the wet end is watered"
        );
        assert!(!w.irrigated(above(8)));
    }

    #[test]
    fn removing_a_pump_dries_the_run_it_fed() {
        let mut w = pumpyard(Furniture::Pump, 0, false);
        mech(&mut w, above(3), MechKind::PlumbPipe);
        wet_run(&mut w, 200);
        assert!(w.pipe_wet(above(3)));
        remove(&mut w, at(3, 4));
        run(&mut w, 300);
        assert!(!w.pipe_wet(above(3)), "the run dries when the pump goes");
        assert_eq!(w.pump_info(at(3, 4)), None);
    }

    #[test]
    fn a_screw_pump_without_power_is_turned_by_hand_at_half_speed() {
        let mut w = yard_with(|m| {
            m.set(
                above(3),
                Tile::new(material::STONE, Shape::Floor).with_revealed(true),
            );
        });
        put(&mut w, at(3, 5), Furniture::Axle);
        put(&mut w, at(3, 4), Furniture::ScrewPump);
        let mut cranked = false;
        for _ in 0..400 {
            w.submit(Command::PourWater {
                area: Area::single(at(2, 4)),
                on: true,
            });
            w.step();
            let info = w.pump_info(at(3, 4)).unwrap();
            if info.cranked {
                assert_eq!(info.rate, 1, "3 lift at half speed");
                cranked = true;
            }
        }
        assert!(cranked, "a hauler came to turn it");
        assert!(w.water_depth(above(3)) > 0, "it lifted water one level");
        put(&mut w, at(2, 5), Furniture::WaterWheel);
        wet_run(&mut w, 40);
        let info = w.pump_info(at(3, 4)).unwrap();
        assert_eq!((info.rate as u32, info.cranked), (SCREW_LIFT, false));
    }

    #[test]
    fn cisterns_and_a_running_pump_survive_a_save() {
        let mut w = pumpyard(Furniture::Pump, 0, false);
        put(&mut w, above(4), Furniture::Cistern);
        mech(&mut w, above(5), MechKind::PlumbPipe);
        wet_run(&mut w, 150);
        let stored = w.cistern_stored(above(4)).unwrap();
        assert!(stored > 0);
        let mut back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.cistern_stored(above(4)), Some(stored));
        assert_eq!(back.state_hash(), w.state_hash());
        wet_run(&mut back, 100);
        wet_run(&mut w, 100);
        assert_eq!(back.state_hash(), w.state_hash());
        assert_eq!(back.cistern_stored(above(4)), w.cistern_stored(above(4)));
    }
}

mod mills {
    use super::*;
    use sim::{Event, ItemKind, Quality};

    fn wet_step(w: &mut World) {
        w.submit(Command::PourWater {
            area: Area::single(at(2, 4)),
            on: true,
        });
        w.step();
    }

    fn goods(w: &mut World, m: sim::MaterialId, n: u16) {
        w.submit(Command::AddGoods {
            at: at(1, 2),
            material: m,
            amount: n,
        });
        w.apply_pending();
    }

    fn order(w: &mut World, p: Pos, recipe: u8, orders: u16) {
        w.submit(Command::QueueAdd {
            at: p,
            recipe,
            count: orders,
        });
        w.apply_pending();
    }

    /// A wheel at (2, 5) with `len` axles from (3, 5) and a motor under
    /// each axle after the first.
    fn powered(len: i32) -> World {
        let mut w = yard();
        put(&mut w, at(2, 5), Furniture::WaterWheel);
        for i in 0..len {
            put(&mut w, at(3 + i, 5), Furniture::Axle);
            if i > 0 {
                put(&mut w, at(3 + i, 6), Furniture::Motor);
            }
        }
        w
    }

    /// Ticks until a workshop event matching `done`, `None` after `max`.
    fn until(w: &mut World, max: u64, done: impl Fn(&Event) -> bool) -> Option<u64> {
        for t in 1..=max {
            wet_step(w);
            if w.events().iter().any(&done) {
                return Some(t);
            }
        }
        None
    }

    fn flour(e: &Event) -> bool {
        matches!(e, Event::Crafted { material, amount: 2, .. } if *material == material::FLOUR)
    }

    fn milled(len: i32) -> Option<u64> {
        let mut w = powered(len);
        put(
            &mut w,
            at(3, 6),
            Furniture::Workshop(WorkshopKind::Millstone),
        );
        goods(&mut w, material::SUNROOT, 2);
        order(&mut w, at(3, 6), 0, 1);
        until(&mut w, 600, flour)
    }

    #[test]
    fn a_millstone_makes_two_flour_alone_and_slows_as_power_falls_short() {
        let full = milled(1).expect("full power mills");
        let half = milled(4).expect("half power still mills");
        assert!(
            (15..=25).contains(&(half - full)),
            "20 ticks at full, 40 at half: {full} against {half}"
        );
        let quarter = milled(10).expect("a quarter still mills");
        assert!(quarter > half + 20, "slower again: {half} -> {quarter}");
    }

    #[test]
    fn a_millstone_with_no_power_never_works_and_says_why() {
        let mut w = yard();
        put(
            &mut w,
            at(3, 6),
            Furniture::Workshop(WorkshopKind::Millstone),
        );
        run(&mut w, 12);
        assert_eq!(w.power_info(at(3, 6)).unwrap().why, "No axle");
        put(&mut w, at(3, 5), Furniture::Axle);
        goods(&mut w, material::SUNROOT, 2);
        order(&mut w, at(3, 6), 0, 1);
        for _ in 0..400 {
            wet_step(&mut w);
            assert!(!w.events().iter().any(flour), "no power, no flour");
        }
        assert_eq!(w.power_info(at(3, 6)).unwrap().why, "No power");
        assert_eq!(w.power_ratio(at(3, 6)), 0);
    }

    #[test]
    fn a_powered_shop_with_no_orders_or_no_input_says_so() {
        let mut w = powered(1);
        put(
            &mut w,
            at(3, 6),
            Furniture::Workshop(WorkshopKind::Millstone),
        );
        for _ in 0..40 {
            wet_step(&mut w);
        }
        assert_eq!(w.power_info(at(3, 6)).unwrap().why, "No orders");
        order(&mut w, at(3, 6), 0, 1);
        for _ in 0..40 {
            wet_step(&mut w);
        }
        assert_eq!(w.power_info(at(3, 6)).unwrap().why, "Waiting for input");
    }

    #[test]
    fn a_trip_hammer_never_makes_better_than_fine() {
        let mut w = powered(1);
        put(
            &mut w,
            at(3, 6),
            Furniture::Workshop(WorkshopKind::TripHammer),
        );
        goods(&mut w, material::METAL, 30);
        order(&mut w, at(3, 6), 0, 10);
        let mut made = 0;
        for _ in 0..4000 {
            wet_step(&mut w);
            for e in w.events() {
                if let Event::ItemMade { kind, quality, .. } = e {
                    assert_eq!(*kind, ItemKind::Pick);
                    assert!(*quality <= Quality::Fine, "{quality:?}");
                    made += 1;
                }
            }
        }
        assert!(made >= 3, "the hammer worked: {made}");
    }

    #[test]
    fn a_quern_grinds_by_hand_and_needs_no_power() {
        let mut w = yard();
        put(&mut w, at(3, 6), Furniture::Workshop(WorkshopKind::Quern));
        goods(&mut w, material::SUNROOT, 2);
        order(&mut w, at(3, 6), 0, 1);
        let done = |e: &Event| matches!(e, Event::Crafted { material, amount: 1, .. } if *material == material::FLOUR);
        let t = until(&mut w, 1500, done).expect("a hand makes flour");
        assert!(t > 100, "a hand takes its 120 ticks: {t}");
        assert!(!WorkshopKind::Quern.powered());
        assert!(WorkshopKind::Millstone.powered() && WorkshopKind::Saw.powered());
        assert!(WorkshopKind::TripHammer.powered() && !WorkshopKind::Forge.powered());
    }

    fn long_line() -> World {
        let mut w = powered(1);
        for x in 4..=8 {
            put(&mut w, at(x, 5), Furniture::Axle);
        }
        w
    }

    fn forged(bellows: bool) -> u64 {
        let mut w = long_line();
        if bellows {
            put(&mut w, at(8, 6), Furniture::Bellows);
        }
        put(&mut w, at(10, 6), Furniture::Workshop(WorkshopKind::Forge));
        goods(&mut w, material::METAL, 2);
        order(&mut w, at(10, 6), 0, 1);
        until(&mut w, 1500, |e| matches!(e, Event::ItemMade { .. })).expect("the forge finishes")
    }

    #[test]
    fn a_bellows_beside_a_forge_speeds_it_up_and_a_lone_one_says_why() {
        let plain = forged(false);
        let blown = forged(true);
        assert!(blown < plain, "{blown} against {plain}");
        assert!(
            plain - blown >= 15,
            "a third of the work is saved: {blown} vs {plain}"
        );
        let mut w = long_line();
        put(&mut w, at(8, 6), Furniture::Bellows);
        for _ in 0..30 {
            wet_step(&mut w);
        }
        assert_eq!(
            w.power_info(at(8, 6)).unwrap().why,
            "No forge or smelter beside"
        );
    }

    #[test]
    fn a_millstone_mid_order_survives_a_save_and_finishes_the_same() {
        let mut w = powered(1);
        put(
            &mut w,
            at(3, 6),
            Furniture::Workshop(WorkshopKind::Millstone),
        );
        goods(&mut w, material::SUNROOT, 2);
        order(&mut w, at(3, 6), 0, 1);
        for _ in 0..25 {
            wet_step(&mut w);
        }
        assert!(w.workshops()[&at(3, 6)].held > 0, "loaded and working");
        let mut back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.state_hash(), w.state_hash());
        let (a, b) = (until(&mut w, 600, flour), until(&mut back, 600, flour));
        assert!(a.is_some());
        assert_eq!(a, b);
        assert_eq!(back.state_hash(), w.state_hash());
    }
}

mod temperature {
    use super::*;
    use sim::{Event, SEASON_TICKS};

    /// Walls the four sides of `p`, so fluid set there stays put.
    fn basin(m: &mut Map, p: Pos) {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            m.set(
                p.offset(dx, dy, 0),
                Tile::new(material::STONE, Shape::Wall).with_revealed(true),
            );
        }
    }

    fn forge_world(orders: u16) -> World {
        let mut w = yard();
        put(&mut w, at(8, 8), Furniture::Workshop(WorkshopKind::Forge));
        w.submit(Command::QueueAdd {
            at: at(8, 8),
            recipe: 0,
            count: orders,
        });
        w.apply_pending();
        w
    }

    #[test]
    fn the_grid_is_worked_out_on_the_first_pass_and_underground_stays_steady() {
        let mut w = yard();
        let (sky, cellar) = (at(4, 4), Pos::new(4, 4, Z - 1));
        assert!(w.open_sky(sky) && !w.open_sky(cellar));
        run(&mut w, 101);
        let steady = w.temperature_at(cellar);
        let mut sky_seen = std::collections::BTreeSet::new();
        for _ in 0..8 {
            run(&mut w, SEASON_TICKS / 2);
            assert_eq!(w.temperature_at(cellar), steady, "the cellar never moves");
            sky_seen.insert(w.temperature_at(sky));
        }
        assert_eq!(
            sky_seen.len(),
            1,
            "no climate here, so one mild day: {sky_seen:?}"
        );
        assert!(
            steady < *sky_seen.iter().next().unwrap(),
            "a cellar is cooler than the day"
        );
    }

    #[test]
    fn a_working_forge_warms_its_chunk_by_six_and_one_with_no_orders_adds_nothing() {
        let mut busy = forge_world(1);
        let mut idle = forge_world(0);
        let mut bare = yard();
        for w in [&mut busy, &mut idle, &mut bare] {
            run(w, 101);
        }
        let p = at(8, 8);
        assert_eq!(busy.temperature_at(p), bare.temperature_at(p) + 6);
        assert_eq!(idle.temperature_at(p), bare.temperature_at(p));
        assert_eq!(
            busy.temperature_at(Pos::new(8, 8, Z - 1)),
            bare.temperature_at(Pos::new(8, 8, Z - 1))
        );
    }

    #[test]
    fn sources_in_one_chunk_never_add_more_than_forty_degrees() {
        let tiles: Vec<Pos> = (0..5)
            .flat_map(|x| (0..5).map(move |y| at(x + 5, y + 5)))
            .collect();
        let build = |forges: i32, magma: bool| {
            let mut w = yard();
            for i in 0..forges {
                let p = at(2 + (i % 2) * 8, 2 + (i / 2) * 8);
                put(&mut w, p, Furniture::Workshop(WorkshopKind::Forge));
                w.submit(Command::QueueAdd {
                    at: p,
                    recipe: 0,
                    count: 1,
                });
                w.apply_pending();
            }
            if magma {
                w.fill_magma(&tiles[..3]);
            }
            run(&mut w, 101);
            w.temperature_at(at(8, 8))
        };
        let bare = build(0, false);
        let forges = build(4, false) - bare;
        let magma = build(0, true) - bare;
        assert_eq!(forges, 24, "four forges, six each");
        assert!(magma > 0 && magma < 40);
        assert!(forges + magma > 40, "more than the cap would give");
        assert_eq!(build(4, true) - bare, 40, "capped");
    }

    #[test]
    fn temperature_survives_a_save() {
        let mut w = forge_world(1);
        run(&mut w, 150);
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        for z in [Z - 1, Z] {
            assert_eq!(
                back.temperature_at(at(3, 3).offset(0, 0, z - Z)),
                w.temperature_at(at(3, 3).offset(0, 0, z - Z))
            );
        }
        assert_eq!(back.state_hash(), w.state_hash());
    }

    fn forged(magma: bool, bellows: bool) -> u64 {
        let mut w = powered_line(magma);
        if bellows {
            put(&mut w, at(8, 6), Furniture::Bellows);
        }
        put(&mut w, at(10, 6), Furniture::Workshop(WorkshopKind::Forge));
        if magma {
            w.fill_magma(&[at(12, 8)]);
        }
        w.submit(Command::AddGoods {
            at: at(1, 2),
            material: material::METAL,
            amount: 2,
        });
        w.submit(Command::QueueAdd {
            at: at(10, 6),
            recipe: 0,
            count: 1,
        });
        w.apply_pending();
        for t in 1..=2000 {
            w.submit(Command::PourWater {
                area: Area::single(at(2, 4)),
                on: true,
            });
            w.step();
            if w.events()
                .iter()
                .any(|e| matches!(e, Event::ItemMade { .. }))
            {
                return t;
            }
        }
        panic!("never forged");
    }

    fn powered_line(magma: bool) -> World {
        let mut w = yard_with(|m| {
            if magma {
                basin(m, at(12, 8));
            }
        });
        put(&mut w, at(2, 5), Furniture::WaterWheel);
        for x in 3..=8 {
            put(&mut w, at(x, 5), Furniture::Axle);
        }
        w
    }

    #[test]
    fn a_forge_beside_magma_works_in_half_the_time_and_stacks_with_a_bellows() {
        let plain = forged(false, false);
        let hot = forged(true, false);
        let both = forged(true, true);
        assert!(plain - hot >= 30, "about half the work: {plain} -> {hot}");
        assert!(both < hot, "a bellows adds to it: {hot} -> {both}");
    }

    fn cast_world(magma: bool, water: bool) -> World {
        let mut w = yard_with(|m| {
            basin(m, at(10, 10));
            basin(m, at(6, 6));
        });
        put(&mut w, at(8, 8), Furniture::Workshop(WorkshopKind::Forge));
        if magma {
            w.fill_magma(&[at(10, 10)]);
        }
        if water {
            w.submit(Command::PourWater {
                area: Area::single(at(6, 6)),
                on: true,
            });
        }
        w.submit(Command::QueueAdd {
            at: at(8, 8),
            recipe: 9,
            count: 1,
        });
        w.apply_pending();
        w
    }

    fn cast_in(w: &mut World, ticks: u64) -> bool {
        for _ in 0..ticks {
            w.step();
            if w.events().iter().any(|e| {
                matches!(e, Event::Crafted { material, amount: 2, .. } if *material == material::OBSIDIAN)
            }) {
                return true;
            }
        }
        false
    }

    #[test]
    fn a_forge_with_magma_and_water_close_casts_obsidian_and_spends_one_of_each() {
        let mut w = cast_world(true, true);
        let magma0: u32 = w.magma().values().map(|&d| u32::from(d)).sum();
        let water0: u32 = w.flowing_water().values().map(|&d| u32::from(d)).sum();
        assert!(cast_in(&mut w, 1500), "obsidian is cast");
        let magma1: u32 = w.magma().values().map(|&d| u32::from(d)).sum();
        let water1: u32 = w.flowing_water().values().map(|&d| u32::from(d)).sum();
        assert_eq!(magma1 + 1, magma0);
        assert!(water1 < water0);
        for (m, wt) in [(true, false), (false, true), (false, false)] {
            let mut w = cast_world(m, wt);
            assert!(!cast_in(&mut w, 1500), "magma {m} water {wt} casts nothing");
        }
    }
}
