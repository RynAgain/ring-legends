use sim::{
    AnimalOrder, Area, Command, DigKind, DigOrder, Furniture, LoadError, Map, Pos, Rng,
    SAVE_VERSION, Species, WorkshopKind, World, ZoneKind, material,
};

const Z: i32 = 10;
const SIDE: i32 = 32;

/// A colony with something of everything going on: digging, hauling,
/// farming, felling, hunting, taming, a workshop and housing.
fn busy() -> World {
    let mut w = World::new(Map::layered(2, 2, 1, Z, &mut Rng::new(7)));
    let mut rng = Rng::new(11);
    for _ in 0..12 {
        let at = Pos::new(rng.range_i32(0, SIDE), rng.range_i32(0, SIDE), Z);
        w.submit(Command::SpawnCitizen { at });
    }
    for species in Species::ALL.into_iter().cycle().take(10) {
        let at = Pos::new(rng.range_i32(0, SIDE), rng.range_i32(0, SIDE), Z);
        w.submit(Command::SpawnAnimal { at, species });
    }
    for _ in 0..20 {
        let at = Pos::new(rng.range_i32(0, SIDE), rng.range_i32(0, SIDE), Z);
        w.submit(Command::PlantTree { at, grown: true });
    }
    for (i, kind) in sim::PlantKind::ALL.into_iter().cycle().take(15).enumerate() {
        let at = Pos::new(1 + i as i32 * 2, 14, Z);
        w.submit(Command::PlantWild {
            at,
            kind,
            grown: i % 3 != 0,
        });
    }
    w.submit(Command::SetGather {
        area: Area::new(Pos::new(0, 14, Z), Pos::new(SIDE - 1, 14, Z)),
        on: true,
    });
    for (material, x) in [
        (material::FOOD, 2),
        (material::DRINK, 3),
        (material::SUNROOT_SEED, 4),
        (material::WOOD, 5),
    ] {
        w.submit(Command::AddGoods {
            at: Pos::new(x, 2, Z),
            material,
            amount: 60,
        });
    }
    let all = Area::new(Pos::new(0, 0, Z), Pos::new(SIDE - 1, SIDE - 1, Z));
    w.submit(Command::Designate {
        area: Area::new(Pos::new(20, 20, Z - 3), Pos::new(24, 24, Z)),
        order: DigOrder::new(DigKind::Stair),
    });
    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(8, 8, Z), Pos::new(12, 12, Z)),
        on: true,
    });
    w.submit(Command::SetFarm {
        area: Area::new(Pos::new(14, 2, Z), Pos::new(18, 6, Z)),
        on: true,
    });
    w.submit(Command::MarkTrees {
        area: all,
        on: true,
    });
    w.submit(Command::MarkAnimals {
        area: Area::new(Pos::new(0, 0, Z), Pos::new(15, SIDE - 1, Z)),
        order: Some(AnimalOrder::Tame),
    });
    w.submit(Command::MarkAnimals {
        area: Area::new(Pos::new(16, 0, Z), Pos::new(SIDE - 1, SIDE - 1, Z)),
        order: Some(AnimalOrder::Slaughter),
    });
    w.submit(Command::PlaceFurniture {
        area: Area::single(Pos::new(2, 12, Z)),
        furniture: Furniture::Workshop(WorkshopKind::ALL[0]),
    });
    w.submit(Command::QueueAdd {
        at: Pos::new(2, 12, Z),
        recipe: 0,
        count: 5,
    });
    w.submit(Command::PlanFurniture {
        area: Area::new(Pos::new(26, 2, Z), Pos::new(28, 2, Z)),
        furniture: Furniture::Bed,
    });
    w.submit(Command::SetZone {
        area: Area::new(Pos::new(26, 2, Z), Pos::new(29, 4, Z)),
        zone: Some(ZoneKind::Dormitory),
    });
    w
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
    }
}

#[test]
fn a_loaded_world_matches_the_saved_one_and_runs_on_identically() {
    // Early with digs and fetches under way, and later once settled.
    for save_at in [300, 1_200, 4_000] {
        let mut w = busy();
        run(&mut w, save_at);
        assert!(!w.citizens().is_empty());

        let mut loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.tick(), w.tick());
        assert_eq!(loaded.state_hash(), w.state_hash());
        // Clients cache by it, so a reset could pass for an old value.
        assert_eq!(loaded.reach_version(), w.reach_version());
        loaded.check_invariants().unwrap();

        for round in 0..15 {
            for world in [&mut w, &mut loaded] {
                world.submit(Command::Designate {
                    area: Area::new(Pos::new(4 + round, 24, Z - 1), Pos::new(6 + round, 28, Z)),
                    order: DigOrder::new(DigKind::Channel),
                });
                run(world, 100);
            }
            assert_eq!(
                loaded.state_hash(),
                w.state_hash(),
                "saved at {save_at}, differs at {}",
                w.tick()
            );
            assert_eq!(loaded.events(), w.events());
        }
    }
}

#[test]
fn a_three_by_three_ballista_survives_a_save() {
    let mut w = busy();
    w.step();
    let at = (3..SIDE - 3)
        .flat_map(|y| (3..SIDE - 3).map(move |x| Pos::new(x, y, Z)))
        .find(|&p| w.piece_misfit(p, Furniture::Ballista).is_none() && p.y > 16)
        .expect("room for a ballista");
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Ballista,
    });
    run(&mut w, 600);
    assert!(w.engines().contains_key(&at), "the ballista stands");
    let tiles = Furniture::Ballista.footprint(at);
    assert_eq!(tiles.len(), 9);
    for t in tiles.iter().filter(|&&t| t != at) {
        assert_eq!(w.furniture().get(t), Some(&Furniture::Annex), "{t:?}");
        assert_eq!(w.engine_at(*t), Some(at));
    }
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.engines().get(&at), w.engines().get(&at));
    assert_eq!(loaded.engine_at(at.offset(1, 1, 0)), Some(at));
    assert_eq!(loaded.state_hash(), w.state_hash());
    loaded.check_invariants().unwrap();
}

#[test]
fn orders_still_waiting_are_kept_in_a_save() {
    let mut w = busy();
    run(&mut w, 10);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 1, Z),
    });
    let mut loaded = World::load_bytes(&w.save_bytes()).unwrap();
    let before = loaded.citizens().len();
    loaded.step();
    assert_eq!(loaded.citizens().len(), before + 1);
}

#[test]
fn damaged_or_foreign_saves_are_refused() {
    let mut w = busy();
    run(&mut w, 500);
    let bytes = w.save_bytes();

    assert_eq!(World::load_bytes(b"").err(), Some(LoadError::NotASave));
    assert_eq!(
        World::load_bytes(b"PNG\0\0\0\0\0rest").err(),
        Some(LoadError::NotASave)
    );

    let mut newer = bytes.clone();
    newer[4..8].copy_from_slice(&(SAVE_VERSION + 1).to_le_bytes());
    assert_eq!(
        World::load_bytes(&newer).err(),
        Some(LoadError::Version(SAVE_VERSION + 1))
    );

    for cut in [9, bytes.len() / 2, bytes.len() - 1] {
        assert!(
            matches!(World::load_bytes(&bytes[..cut]), Err(LoadError::Corrupt(_))),
            "cut at {cut}"
        );
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(matches!(
        World::load_bytes(&longer),
        Err(LoadError::Corrupt(_))
    ));
}

#[test]
fn a_world_map_saves_and_loads_back_whole() {
    let atlas = sim::Atlas::generate(5, 65);
    let bytes = atlas.save_bytes();
    assert_eq!(sim::Atlas::load_bytes(&bytes), Ok(atlas));
    let cut = sim::Atlas::load_bytes(&bytes[..bytes.len() - 1]);
    assert!(matches!(cut, Err(LoadError::Corrupt(_))), "{cut:?}");
    let colony = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1))).save_bytes();
    assert_eq!(sim::Atlas::load_bytes(&colony), Err(LoadError::NotASave));
}
