use sim::{
    Area, Command, Death, Event, Furniture, Map, Pos, Rng, Shape, Species, Tile, World, material,
};

const Z: i32 = 10;

fn world() -> World {
    shaped(|_| {})
}

fn shaped(f: impl FnOnce(&mut Map)) -> World {
    let mut map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
    f(&mut map);
    World::new(map)
}

fn run(w: &mut World, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend(w.events().iter().cloned());
        w.check_invariants().unwrap();
    }
    events
}

fn light(w: &mut World, at: Pos) {
    w.submit(Command::LightFire {
        area: Area::single(at),
        on: true,
    });
    w.apply_pending();
}

fn tree(w: &mut World, at: Pos) {
    w.submit(Command::PlantTree { at, grown: true });
    w.apply_pending();
}

#[test]
fn bare_ground_burns_briefly_and_goes_out() {
    let mut w = world();
    let at = Pos::new(8, 8, Z);
    light(&mut w, at);
    assert!(w.fire_at(at) > 0);
    run(&mut w, 15);
    assert!(w.fire_at(at) > 0, "went out at once");
    run(&mut w, 40);
    assert_eq!(w.fire_at(at), 0);
    assert!(w.fires().is_empty());
}

#[test]
fn fire_spreads_along_trees_and_burns_them_away() {
    let mut w = world();
    let row: Vec<Pos> = (4..14).map(|x| Pos::new(x, 8, Z)).collect();
    for &p in &row {
        tree(&mut w, p);
    }
    assert!(row.iter().all(|p| w.trees().contains_key(p)));
    light(&mut w, row[0]);
    let events = run(&mut w, 2000);
    let gone = row.iter().filter(|p| !w.trees().contains_key(p)).count();
    assert!(gone >= 5, "only {gone} of 10 trees burnt");
    assert!(events.iter().any(|e| matches!(e, Event::BurntOut { .. })));
    assert!(w.fires().is_empty(), "the fire never ended");
}

#[test]
fn fire_does_not_jump_a_gap_of_bare_ground() {
    let mut w = world();
    let (a, b) = (Pos::new(4, 8, Z), Pos::new(7, 8, Z));
    tree(&mut w, a);
    tree(&mut w, b);
    light(&mut w, a);
    run(&mut w, 1000);
    assert!(!w.trees().contains_key(&a));
    assert!(w.trees().contains_key(&b), "fire crossed a gap");
}

#[test]
fn furniture_and_wood_burn_but_a_well_does_not() {
    let mut w = shaped(|m| {
        m.set(
            Pos::new(10, 8, Z),
            Tile::new(material::WATER, Shape::Liquid),
        )
    });
    let (bed, well, wood) = (Pos::new(4, 8, Z), Pos::new(5, 8, Z), Pos::new(6, 8, Z));
    for (at, furniture) in [(bed, Furniture::Bed), (well, Furniture::Well)] {
        w.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture,
        });
    }
    w.submit(Command::AddGoods {
        at: wood,
        material: material::WOOD,
        amount: 3,
    });
    w.apply_pending();
    assert!(w.furniture().contains_key(&well), "the well was not placed");
    assert!(w.flammable(bed) && w.flammable(wood) && !w.flammable(well));
    light(&mut w, bed);
    run(&mut w, 1500);
    assert!(!w.furniture().contains_key(&bed), "the bed survived");
    assert!(w.furniture().contains_key(&well), "the well burnt");
    assert!(w.piles().get(&wood).is_none_or(|p| p.amount <= 3));
}

#[test]
fn a_wood_pile_loses_a_unit_each_step_it_burns() {
    let mut w = world();
    let at = Pos::new(6, 8, Z);
    w.submit(Command::AddGoods {
        at,
        material: material::WOOD,
        amount: 20,
    });
    w.apply_pending();
    light(&mut w, at);
    run(&mut w, 1000);
    let left = w.piles().get(&at).map_or(0, |p| p.amount);
    assert!((20 - 8..20).contains(&left), "{left} left");
}

#[test]
fn water_puts_a_fire_out_and_keeps_it_out() {
    let mut w = world();
    let at = Pos::new(8, 8, Z);
    tree(&mut w, at);
    light(&mut w, at);
    w.submit(Command::PourWater {
        area: Area::single(at),
        on: true,
    });
    run(&mut w, 30);
    assert_eq!(w.fire_at(at), 0, "burns in water");
    assert!(w.trees().contains_key(&at), "the tree burnt anyway");
    light(&mut w, at);
    assert_eq!(w.fire_at(at), 0, "lit a wet tile");
}

#[test]
fn putting_fire_out_by_command() {
    let mut w = world();
    let at = Pos::new(8, 8, Z);
    tree(&mut w, at);
    light(&mut w, at);
    w.submit(Command::LightFire {
        area: Area::single(at),
        on: false,
    });
    run(&mut w, 200);
    assert!(w.trees().contains_key(&at));
}

#[test]
fn walls_and_lakes_do_not_burn() {
    let (wall, lake) = (Pos::new(8, 8, Z), Pos::new(9, 8, Z));
    let mut w = shaped(|m| {
        m.set(wall, Tile::new(material::STONE, Shape::Wall));
        m.set(lake, Tile::new(material::WATER, Shape::Liquid));
    });
    light(&mut w, wall);
    light(&mut w, lake);
    assert!(w.fires().is_empty());
}

#[test]
fn a_citizen_walled_in_with_a_fire_burns_to_death() {
    let at = Pos::new(8, 8, Z);
    let mut w = shaped(|m| {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            m.set(
                at.offset(dx, dy, 0),
                Tile::new(material::STONE, Shape::Wall),
            );
        }
    });
    w.submit(Command::SpawnCitizen { at });
    w.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Bed,
    });
    w.apply_pending();
    light(&mut w, at);
    let events = run(&mut w, 300);
    assert!(
        events.iter().any(|e| matches!(
            e,
            Event::CitizenDied {
                cause: Death::Fire,
                ..
            }
        )),
        "{events:?}"
    );
}

#[test]
fn a_citizen_out_of_the_flames_heals() {
    let mut w = world();
    let at = Pos::new(8, 8, Z);
    w.submit(Command::SpawnCitizen { at });
    w.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.apply_pending();
    let id = w.citizens().iter().next().unwrap().0;
    light(&mut w, at);
    run(&mut w, 6);
    let burnt = w.citizens().get(id).map_or(0, |c| c.burn);
    assert!(burnt >= 1);
    run(&mut w, 100);
    if let Some(c) = w.citizens().get(id) {
        assert_eq!(c.burn, 0, "never healed");
    }
}

#[test]
fn fire_kills_an_animal_standing_in_it() {
    let mut w = world();
    w.set_migration(false);
    let at = Pos::new(8, 8, Z);
    w.submit(Command::SpawnAnimal {
        at,
        species: Species::Tuskhog,
    });
    w.apply_pending();
    assert_eq!(w.animals().len(), 1);
    light(&mut w, at);
    let events = run(&mut w, 12);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::AnimalBurnt { .. }))
    );
    assert_eq!(w.animals().len(), 0);
}

#[test]
fn fire_is_in_the_hash_and_the_save() {
    let mut a = world();
    let before = a.state_hash();
    light(&mut a, Pos::new(8, 8, Z));
    assert_ne!(a.state_hash(), before);
    let mut b = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(b.state_hash(), a.state_hash());
    run(&mut a, 200);
    run(&mut b, 200);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn burns_are_in_the_hash() {
    let mut a = world();
    let at = Pos::new(8, 8, Z);
    a.submit(Command::SpawnCitizen { at });
    a.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    a.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    a.apply_pending();
    let mut b = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    light(&mut a, at);
    light(&mut b, at);
    run(&mut a, 20);
    run(&mut b, 20);
    assert_eq!(a.state_hash(), b.state_hash());
    b.submit(Command::LightFire {
        area: Area::single(at),
        on: false,
    });
    run(&mut b, 1);
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn a_fire_catches_on_a_neighbour_about_a_third_of_the_time() {
    let mut w = world();
    let mut trees = Vec::new();
    for x in (1..14).step_by(3) {
        for y in (1..15).step_by(2) {
            let (fire, fuel) = (Pos::new(x, y, Z), Pos::new(x + 1, y, Z));
            tree(&mut w, fuel);
            light(&mut w, fire);
            assert!(w.fire_at(fire) > 0, "no fire at {fire:?}");
            trees.push(fuel);
        }
    }
    run(&mut w, 10);
    let caught = trees.iter().filter(|p| w.fire_at(**p) > 0).count();
    let share = caught as f32 / trees.len() as f32;
    assert!(
        (0.2..0.5).contains(&share),
        "{caught} of {} caught",
        trees.len()
    );
}

fn walled_in_with_a_bed(at: Pos) -> World {
    let mut w = shaped(|m| {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            m.set(
                at.offset(dx, dy, 0),
                Tile::new(material::STONE, Shape::Wall),
            );
        }
    });
    w.submit(Command::SpawnCitizen { at });
    w.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: at,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Bed,
    });
    w.apply_pending();
    light(&mut w, at);
    w
}

#[test]
fn the_sixth_step_in_the_flames_is_the_last() {
    let at = Pos::new(8, 8, Z);
    let mut w = walled_in_with_a_bed(at);
    let early = run(&mut w, 50);
    assert!(
        !early.iter().any(|e| matches!(e, Event::CitizenDied { .. })),
        "died before six steps"
    );
    let late = run(&mut w, 10);
    assert!(
        late.iter().any(|e| matches!(
            e,
            Event::CitizenDied {
                cause: Death::Fire,
                ..
            }
        )),
        "still alive after six steps"
    );
}

#[test]
fn a_citizen_caught_in_flames_drops_the_job() {
    let mut w = world();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 8, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 8, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 8, Z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(14, 8, Z)),
        order: sim::DigOrder::new(sim::DigKind::Stair),
    });
    w.apply_pending();
    let cid = w.citizens().iter().next().unwrap().0;
    let mut had = false;
    let mut lost = false;
    let mut lit = false;
    for _ in 0..40 {
        if had && !lit {
            lit = true;
            w.submit(Command::LightFire {
                area: Area::new(Pos::new(0, 0, Z), Pos::new(10, 15, Z)),
                on: true,
            });
        }
        w.step();
        let has = w.citizens().get(cid).unwrap().job.is_some();
        lost |= had && !has;
        had |= has;
    }
    assert!(had, "the citizen never took the job");
    assert!(lost, "the citizen kept the job in the flames");
}

#[test]
fn a_new_outbreak_is_announced_once_and_spreading_is_not() {
    let mut w = world();
    let row: Vec<Pos> = (4..10).map(|x| Pos::new(x, 8, Z)).collect();
    for &p in &row {
        tree(&mut w, p);
    }
    light(&mut w, row[0]);
    let started = |events: &[Event]| {
        events
            .iter()
            .filter(|e| matches!(e, Event::FireStarted { .. }))
            .count()
    };
    let first = run(&mut w, 1);
    assert_eq!(started(&first), 1);
    assert!(first.contains(&Event::FireStarted { at: row[0] }));
    light(&mut w, row[3]);
    let seen = run(&mut w, 60);
    assert_eq!(
        started(&seen),
        0,
        "burning already, and spreading is not new"
    );
    for _ in 0..200 {
        w.step();
    }
    assert!(w.fires().is_empty(), "burnt out");
    light(&mut w, row[0]);
    assert_eq!(started(&run(&mut w, 1)), 1, "a second outbreak");
}
