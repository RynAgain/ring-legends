use sim::{
    Area, Command, CropKind, DigKind, DigOrder, Event, Furniture, GROW_PERIOD, Map, MaterialId,
    Pos, Shape, Tile, World, material,
};

const MEAT: MaterialId = material::MEAT;

/// A closed pocket of stone floor (4..=8, 5, 5) under a stone roof.
fn cave() -> World {
    cave_of(&[])
}

/// The cave with soil floor on the tiles `soil`.
fn cave_of(soil: &[i32]) -> World {
    let floor = |x: i32| {
        if soil.contains(&x) {
            material::SOIL
        } else {
            material::STONE
        }
    };
    let mut map = Map::new(1, 1, 1, Tile::new(material::AIR, Shape::Open));
    let (sx, sy, _) = map.size();
    for z in 0..=6 {
        for y in 0..sy {
            for x in 0..sx {
                map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Wall));
            }
        }
    }
    for x in 4..=8 {
        map.set(Pos::new(x, 5, 5), Tile::new(floor(x), Shape::Floor));
    }
    map.reveal_from([Pos::new(4, 5, 5)]);
    World::new(map)
}

fn at(x: i32) -> Pos {
    Pos::new(x, 5, 5)
}

fn bin(w: &mut World, p: Pos) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(p),
        furniture: Furniture::CompostBin,
    });
    w.apply_pending();
}

fn goods(w: &mut World, p: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at: p,
        material,
        amount,
    });
    w.apply_pending();
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

/// Runs until `done`, failing after `limit` ticks.
fn until(w: &mut World, limit: u64, done: impl Fn(&World) -> bool) {
    for _ in 0..limit {
        if done(w) {
            return;
        }
        w.step();
        w.check_invariants().unwrap();
    }
    panic!("not done by tick {}", w.tick());
}

/// A cave with a bin at x 4, rotting meat at x 6 and two citizens.
fn rotting_cave() -> World {
    rotting_cave_of(&[])
}

fn rotting_cave_of(soil: &[i32]) -> World {
    let mut w = cave_of(soil);
    for x in [7, 8] {
        w.submit(Command::SpawnCitizen { at: at(x) });
    }
    bin(&mut w, at(4));
    goods(&mut w, at(6), MEAT, 200);
    w
}

fn stocked(w: &World) -> bool {
    let (f, s) = w.compost_stock();
    f > 0 && s > 0
}

#[test]
fn rotted_meat_goes_to_the_bin_and_turns_into_fertilizer_and_soil() {
    let mut w = rotting_cave();
    until(&mut w, 8000, |w| !w.scraps().is_empty());
    until(&mut w, 8000, |w| w.bins()[&at(4)].rotted > 0);
    assert_eq!(w.compost_stock(), (0, 0), "a batch takes days");
    let began = w.bins()[&at(4)].started;
    until(&mut w, 8000, stocked);
    assert!(w.tick() >= began + sim::COMPOST_TICKS);
}

#[test]
fn rot_vanishes_when_there_is_no_bin() {
    let mut w = cave();
    w.submit(Command::SpawnCitizen { at: at(7) });
    goods(&mut w, at(6), MEAT, 200);
    run(&mut w, 2600);
    assert!(w.piles()[&at(6)].amount < 200, "it rotted");
    assert!(w.scraps().is_empty() && w.bins().is_empty());
}

#[test]
fn the_bin_and_its_contents_are_not_wealth() {
    let mut w = rotting_cave();
    let before = w.wealth();
    assert_eq!(before, 200, "meat counts, the bin does not");
    until(&mut w, 12000, stocked);
    let in_piles: u64 = w.piles().values().map(|p| u64::from(p.amount)).sum();
    assert_eq!(w.wealth(), in_piles, "only meat on the ground");
    assert!(w.compost_stock().0 + w.compost_stock().1 > 0);
}

#[test]
fn scraps_never_sit_in_a_stockpile() {
    let mut w = rotting_cave();
    w.submit(Command::SetStockpile {
        area: Area::single(at(5)),
        on: true,
    });
    until(&mut w, 12000, stocked);
    assert!(w.piles().keys().all(|p| *p != at(4)), "no goods in the bin");
    assert!(w.piles().values().all(|p| p.material == MEAT));
}

#[test]
fn soil_turns_a_stone_floor_into_soil_and_dimcap_can_grow_on_it() {
    let mut w = rotting_cave();
    until(&mut w, 12000, stocked);
    let (_, soil) = w.compost_stock();
    w.submit(Command::SpreadSoil {
        area: Area::single(at(8)),
        on: true,
    });
    w.apply_pending();
    assert!(w.soil_orders().contains_key(&at(8)));
    until(&mut w, 2000, |w| {
        w.map().get(at(8)).unwrap().material() == material::SOIL
    });
    assert!(w.soil_orders().is_empty());
    assert!(w.compost_stock().1 < soil || w.bins()[&at(4)].soil < soil);
    assert_eq!(w.map().get(at(8)).unwrap().shape(), Shape::Floor);
}

#[test]
fn soil_is_not_ordered_onto_what_is_not_bare_rock() {
    let mut w = rotting_cave();
    bin(&mut w, at(5));
    w.submit(Command::SpreadSoil {
        area: sim::Area::new(at(4), at(8)),
        on: true,
    });
    w.apply_pending();
    let ordered: Vec<Pos> = w.soil_orders().keys().copied().collect();
    assert_eq!(ordered, vec![at(6), at(7), at(8)]);
    w.submit(Command::SpreadSoil {
        area: sim::Area::new(at(4), at(8)),
        on: false,
    });
    w.apply_pending();
    assert!(w.soil_orders().is_empty());
}

#[test]
fn fertilizer_speeds_growth_and_raises_the_yield() {
    let mut w = rotting_cave_of(&[5]);
    w.submit(Command::SpawnCitizen { at: at(7) });
    w.submit(Command::SetFarm {
        area: Area::single(at(5)),
        on: true,
    });
    w.submit(Command::SetFertilize {
        area: Area::single(at(5)),
        on: true,
    });
    w.apply_pending();
    assert_eq!(w.crop_for(at(5)), Some(CropKind::Dimcap));
    assert!(w.farms()[&at(5)].fertilize);
    until(&mut w, 12000, |w| w.fertilized_left(at(5)) > 0);
    assert!(w.fertilized_left(at(5)) <= sim::FERTILIZED_TICKS);
    goods(&mut w, at(7), material::DIMCAP_SEED, 1);
    until(&mut w, 2000, |w| w.farms()[&at(5)].crop.is_some());
    run(&mut w, 10 * GROW_PERIOD);
    let growth = w.farms()[&at(5)].crop.unwrap().growth;
    assert!((18..=22).contains(&growth), "twice as fast, got {growth}");
    let mut amount = 0;
    for _ in 0..8000 {
        w.step();
        for e in w.events() {
            if let Event::Harvested { amount: n, .. } = e {
                amount = *n;
            }
        }
        if amount > 0 {
            break;
        }
    }
    assert_eq!(amount, CropKind::Dimcap.harvest() + 1);
}

#[test]
fn compost_state_survives_a_save_and_changes_the_hash() {
    let mut w = rotting_cave();
    let empty = w.state_hash();
    until(&mut w, 12000, stocked);
    w.submit(Command::SpreadSoil {
        area: Area::single(at(8)),
        on: true,
    });
    w.submit(Command::SetFarm {
        area: Area::single(at(5)),
        on: true,
    });
    w.submit(Command::SetFertilize {
        area: Area::single(at(5)),
        on: true,
    });
    w.apply_pending();
    assert_ne!(w.state_hash(), empty);
    let hash = w.state_hash();
    let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.state_hash(), hash);
    assert_eq!(loaded.bins(), w.bins());
    assert_eq!(loaded.soil_orders(), w.soil_orders());
    let mut a = w;
    let mut b = loaded;
    run(&mut a, 600);
    run(&mut b, 600);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn digging_out_the_last_bin_clears_its_scraps_and_errands() {
    let mut w = rotting_cave();
    let home = w.citizens().iter().next().unwrap().1.pos;
    w.submit(Command::AddItem {
        at: home,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    until(&mut w, 8000, |w| !w.scraps().is_empty());
    w.submit(Command::Designate {
        area: Area::single(at(4)),
        order: DigOrder::new(DigKind::Channel),
    });
    until(&mut w, 3000, |w| w.bins().is_empty());
    assert!(w.scraps().is_empty());
    assert!(w.citizens().iter().all(|(_, c)| c.compost.is_none()));
    run(&mut w, 200);
}

fn errand_citizen(w: &World, kind: sim::CompostKind) -> Option<sim::CitizenId> {
    w.citizens()
        .iter()
        .find(|(_, c)| c.compost.is_some_and(|k| k.kind == kind))
        .map(|(id, _)| id)
}

/// Runs a cave with a stocked bin until a citizen has an errand of `kind`.
fn errand_of(w: &mut World, kind: sim::CompostKind) -> sim::CitizenId {
    until(w, 20000, |w| errand_citizen(w, kind).is_some());
    errand_citizen(w, kind).unwrap()
}

#[test]
fn dropping_a_plot_or_an_order_or_a_labor_gives_the_taken_stock_back() {
    let order = |w: &mut World| {
        w.submit(Command::SetFarm {
            area: Area::single(at(5)),
            on: true,
        });
        w.submit(Command::SetFertilize {
            area: Area::single(at(5)),
            on: true,
        });
        w.submit(Command::SpreadSoil {
            area: Area::single(at(8)),
            on: true,
        });
        w.apply_pending();
    };

    let mut w = rotting_cave_of(&[5]);
    until(&mut w, 12000, stocked);
    order(&mut w);
    let cid = errand_of(&mut w, sim::CompostKind::Fertilizer);
    let (taken, _) = w.compost_stock();
    w.submit(Command::SetFarm {
        area: Area::single(at(5)),
        on: false,
    });
    run(&mut w, 2);
    assert!(w.citizens().get(cid).unwrap().compost.is_none());
    assert_eq!(w.compost_stock().0, taken + 1, "the fertilizer is back");

    let mut w = rotting_cave_of(&[5]);
    until(&mut w, 12000, stocked);
    order(&mut w);
    let cid = errand_of(&mut w, sim::CompostKind::Soil);
    let (_, taken) = w.compost_stock();
    w.submit(Command::SpreadSoil {
        area: Area::single(at(8)),
        on: false,
    });
    run(&mut w, 2);
    assert!(w.citizens().get(cid).unwrap().compost.is_none());
    assert_eq!(w.compost_stock().1, taken + 1, "the soil is back");

    let mut w = rotting_cave_of(&[5]);
    until(&mut w, 12000, stocked);
    order(&mut w);
    let cid = errand_of(&mut w, sim::CompostKind::Fertilizer);
    let (taken, _) = w.compost_stock();
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    run(&mut w, 2);
    assert!(w.citizens().get(cid).unwrap().compost.is_none());
    assert_eq!(w.compost_stock().0, taken + 1, "a labor off returns it");
}
