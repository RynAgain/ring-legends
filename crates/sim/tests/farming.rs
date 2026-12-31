use sim::{
    Area, Command, CropKind, DigKind, DigOrder, Event, GROW_PERIOD, Map, MaterialId, Pos, Rng,
    SEASON_TICKS, Season, Shape, Tile, World, material,
};

fn on_ground(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn farm(w: &mut World, at: Pos) {
    w.submit(Command::SetFarm {
        area: Area::single(at),
        on: true,
    });
    w.apply_pending();
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
    w.apply_pending();
}

fn planted(e: &Event) -> bool {
    matches!(e, Event::Planted { .. })
}

fn harvested(e: &Event) -> bool {
    matches!(e, Event::Harvested { .. })
}

fn run(w: &mut World, ticks: u64, done: fn(&Event) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        let stop = w.events().iter().any(done);
        events.extend_from_slice(w.events());
        if stop {
            break;
        }
    }
    events
}

/// Stone with a closed pocket of soil floor at z 5 under a stone roof,
/// plus floor at z 6 from (4, 5) to (6, 5) with nothing above it.
fn cave() -> World {
    cave_of(material::SOIL)
}

/// The cave with `floor` under the plots at z 5.
fn cave_of(floor: MaterialId) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::AIR, Shape::Open));
    let (sx, sy, _) = map.size();
    for z in 0..=6 {
        for y in 0..sy {
            for x in 0..sx {
                map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Wall));
            }
        }
    }
    for x in 4..=6 {
        map.set(Pos::new(x, 5, 5), Tile::new(floor, Shape::Floor));
        map.set(Pos::new(x, 5, 6), Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from([Pos::new(4, 5, 5), Pos::new(4, 5, 6)]);
    World::new(map)
}

#[test]
fn a_farmer_plants_a_surface_plot_and_harvests_sunroot() {
    let z = 10;
    let mut w = World::new(Map::layered(1, 1, 1, z, &mut Rng::new(1)));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    let plot = Pos::new(6, 6, z);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(3, 3, z), material::SUNROOT_SEED, 1);
    assert_eq!(w.crop_for(plot), Some(CropKind::Sunroot));
    w.submit(Command::SetStockpile {
        area: Area::single(plot),
        on: true,
    });
    w.apply_pending();
    assert!(!w.stockpile().contains(&plot), "no stockpile on a plot");
    let ripe = u64::from(CropKind::Sunroot.ripe_at()) * GROW_PERIOD;
    let events = run(&mut w, ripe + 500, harvested);
    let planted = events
        .iter()
        .any(|e| matches!(e, Event::Planted { at, crop: CropKind::Sunroot } if *at == plot));
    assert!(planted);
    assert!(events.iter().any(harvested), "harvested by {}", w.tick());
    assert!(w.tick() >= ripe);
    assert_eq!(
        on_ground(&w, material::SUNROOT),
        CropKind::Sunroot.harvest().into()
    );
    assert!(w.farms()[&plot].crop.is_none());
    assert_eq!(
        on_ground(&w, material::SUNROOT_SEED),
        CropKind::Sunroot.seeds().into()
    );
    let skills = w.citizens().iter().next().unwrap().1.skills;
    assert_ne!(skills, sim::Skills::default());
}

#[test]
fn without_a_seed_nothing_is_planted() {
    let z = 10;
    let mut w = World::new(Map::layered(1, 1, 1, z, &mut Rng::new(1)));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    farm(&mut w, Pos::new(6, 6, z));
    goods(&mut w, Pos::new(3, 3, z), material::DIMCAP_SEED, 5);
    assert!(!run(&mut w, 600, planted).iter().any(planted));
    assert!(
        w.farms()
            .values()
            .all(|p| p.crop.is_none() && p.farmer.is_none())
    );
    assert_eq!(on_ground(&w, material::DIMCAP_SEED), 5);
}

#[test]
fn sunroot_waits_for_spring_while_dimcap_is_planted_in_winter() {
    assert_eq!(Season::at(3 * SEASON_TICKS), Season::Winter);
    let z = 10;
    let mut w = World::new(Map::layered(1, 1, 1, z, &mut Rng::new(1)));
    while w.tick() < 3 * SEASON_TICKS {
        w.step();
    }
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    for material in [material::FOOD, material::DRINK] {
        goods(&mut w, Pos::new(1, i32::from(material), z), material, 200);
    }
    let plot = Pos::new(6, 6, z);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(3, 3, z), material::SUNROOT_SEED, 1);
    let events = run(&mut w, SEASON_TICKS - 100, planted);
    assert!(!events.iter().any(planted), "planted at {}", w.tick());
    let events = run(&mut w, 600, planted);
    assert!(events.iter().any(planted));
    assert_eq!(w.season(), Season::Spring);

    let mut w = cave();
    while w.tick() < 3 * SEASON_TICKS {
        w.step();
    }
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 5, 5),
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 5, 5),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 5, 5),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    farm(&mut w, Pos::new(6, 5, 5));
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 1);
    assert!(run(&mut w, 300, planted).iter().any(planted));
    assert_eq!(w.season(), Season::Winter);
}

#[test]
fn a_roofed_stone_plot_grows_dimcap() {
    let mut w = cave();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 5, 5),
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 5, 5),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 5, 5),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 1);
    assert_eq!(w.crop_for(plot), Some(CropKind::Dimcap));
    let ripe = u64::from(CropKind::Dimcap.ripe_at()) * GROW_PERIOD;
    run(&mut w, ripe + 500, harvested);
    assert_eq!(
        on_ground(&w, material::DIMCAP),
        CropKind::Dimcap.harvest().into()
    );
}

#[test]
fn stone_under_the_sky_cannot_be_farmed() {
    let mut w = cave();
    let open = Pos::new(5, 5, 6);
    farm(&mut w, open);
    assert_eq!(w.crop_for(open), None);
    assert!(w.farms().is_empty());
}

#[test]
fn opening_the_roof_over_a_soil_plot_turns_it_to_sunroot_and_over_mud_ends_it() {
    for (floor, left, crop) in [
        (material::SOIL, 1, Some(CropKind::Sunroot)),
        (material::MUD, 0, None),
    ] {
        let mut w = cave_of(floor);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(4, 5, 6),
        });
        w.submit(Command::AddItem {
            at: Pos::new(4, 5, 6),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        w.submit(Command::AddItem {
            at: Pos::new(4, 5, 6),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
        });
        let plot = Pos::new(5, 5, 5);
        farm(&mut w, plot);
        assert_eq!(w.farms().len(), 1);
        assert_eq!(w.crop_for(plot), Some(CropKind::Dimcap));
        w.submit(Command::Designate {
            area: Area::single(plot.up()),
            order: DigOrder::new(DigKind::Channel),
        });
        let dug = |e: &Event| matches!(e, Event::TileDug { .. });
        run(&mut w, 500, dug);
        assert_eq!(w.map().get(plot.up()).unwrap().shape(), Shape::Open);
        assert_eq!(w.farms().len(), left, "floor {floor}");
        assert_eq!(w.crop_for(plot), crop, "floor {floor}");
    }
}

#[test]
fn a_dark_plot_needs_soil_or_mud_and_bare_stone_grows_nothing() {
    for (floor, crop) in [
        (material::SOIL, Some(CropKind::Dimcap)),
        (material::MUD, Some(CropKind::Dimcap)),
        (material::STONE, None),
    ] {
        let mut w = cave_of(floor);
        let plot = Pos::new(6, 5, 5);
        assert_eq!(w.crop_for(plot), crop, "floor {floor}");
        farm(&mut w, plot);
        assert_eq!(w.farms().len(), usize::from(crop.is_some()));
    }
}

#[test]
fn mud_under_the_sky_grows_nothing_and_soil_grows_sunroot() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::AIR, Shape::Open));
    for z in 0..=4 {
        for x in 0..4 {
            map.set(Pos::new(x, 0, z), Tile::new(material::STONE, Shape::Wall));
        }
    }
    map.set(Pos::new(0, 0, 5), Tile::new(material::SOIL, Shape::Floor));
    map.set(Pos::new(1, 0, 5), Tile::new(material::MUD, Shape::Floor));
    map.set(Pos::new(2, 0, 5), Tile::new(material::STONE, Shape::Floor));
    map.reveal_from([Pos::new(0, 0, 5)]);
    let w = World::new(map);
    assert_eq!(w.crop_for(Pos::new(0, 0, 5)), Some(CropKind::Sunroot));
    assert_eq!(w.crop_for(Pos::new(1, 0, 5)), None);
    assert_eq!(w.crop_for(Pos::new(2, 0, 5)), None);
}

#[test]
fn every_crop_has_its_own_seed_and_a_harvest_returns_three() {
    assert_eq!(CropKind::Sunroot.seed(), material::SUNROOT_SEED);
    assert_eq!(CropKind::Dimcap.seed(), material::DIMCAP_SEED);
    assert_eq!(CropKind::Sunroot.seeds(), 3);
    assert_eq!(CropKind::Dimcap.seeds(), 3);
}

#[test]
fn a_dimcap_harvest_leaves_three_dimcap_seeds_and_no_other_seed() {
    let mut w = cave();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 5, 5),
    });
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 1);
    let ripe = u64::from(CropKind::Dimcap.ripe_at()) * GROW_PERIOD;
    let events = run(&mut w, ripe + 500, harvested);
    assert!(events.iter().any(harvested));
    assert_eq!(on_ground(&w, material::DIMCAP_SEED), 3);
    assert_eq!(on_ground(&w, material::SUNROOT_SEED), 0);
}

#[test]
fn a_farmer_replants_one_of_the_three_seeds_at_once() {
    let mut w = cave();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 5, 5),
    });
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 1);
    let ripe = u64::from(CropKind::Dimcap.ripe_at()) * GROW_PERIOD;
    run(&mut w, ripe + 500, harvested);
    assert_eq!(on_ground(&w, material::DIMCAP_SEED), 3);
    run(&mut w, 400, planted);
    assert!(w.farms()[&plot].crop.is_some(), "replanted");
    assert_eq!(on_ground(&w, material::DIMCAP_SEED), 2);
}

#[test]
fn a_year_on_one_sunroot_plot_brings_seven_harvests_and_none_in_winter() {
    let z = 10;
    let mut w = World::new(Map::layered(1, 1, 1, z, &mut Rng::new(1)));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, z),
    });
    for material in [material::FOOD, material::DRINK] {
        goods(&mut w, Pos::new(1, i32::from(material), z), material, 200);
    }
    farm(&mut w, Pos::new(6, 6, z));
    goods(&mut w, Pos::new(3, 3, z), material::SUNROOT_SEED, 1);
    let mut harvests = [0; 4];
    while w.tick() < 4 * SEASON_TICKS {
        w.step();
        if w.events().iter().any(harvested) {
            harvests[w.season() as usize] += 1;
        }
    }
    w.check_invariants().unwrap();
    assert_eq!(harvests, [3, 3, 1, 0]);
}
