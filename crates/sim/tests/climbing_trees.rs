use sim::{
    Area, Command, FELL_TICKS, FRUIT_PER_TREE, ItemKind, MOVE_TICKS, Map, PlantKind, Pos, Rng,
    SEASON_TICKS, TREE_LEVELS, TREE_TOP, TREE_WOOD, World, material,
};

const Z: i32 = 10;
const TREE: Pos = Pos::new(8, 8, Z);
const AUTUMN: u64 = SEASON_TICKS * 2;
const MIDSUMMER: u64 = SEASON_TICKS + 12 * 250;

fn surface() -> World {
    let map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
    let mut w = World::new(map);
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
    w.submit(Command::AddGoods {
        at: Pos::new(1, 0, Z),
        material: material::FOOD,
        amount: 90,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(2, 0, Z),
        material: material::DRINK,
        amount: 90,
    });
    w.apply_pending();
    w
}

fn orchard() -> World {
    let mut w = surface();
    w.submit(Command::PlantWild {
        at: TREE,
        kind: PlantKind::Pear,
        grown: true,
    });
    w.apply_pending();
    w
}

fn gather(w: &mut World, on: bool) {
    w.submit(Command::SetGather {
        area: Area::new(Pos::new(0, 0, Z), Pos::new(15, 15, Z)),
        on,
    });
    w.apply_pending();
}

fn step(w: &mut World) {
    w.step();
    w.check_invariants().unwrap();
}

fn run_to(w: &mut World, tick: u64) {
    while w.tick() < tick {
        step(w);
    }
}

fn pears(w: &World) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == material::PEARS)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn height(w: &World) -> Option<u16> {
    w.citizens()
        .iter()
        .find_map(|(_, c)| c.perch.map(|p| p.height))
}

fn ripe_orchard() -> World {
    let mut w = orchard();
    run_to(&mut w, MIDSUMMER);
    assert!(w.plants()[&TREE].ripe, "ripe to pick");
    w
}

#[test]
fn climbing_is_half_walking_speed() {
    assert_eq!(TREE_TOP, 2 * MOVE_TICKS as u16 * TREE_LEVELS);
}

#[test]
fn summer_fruit_is_picked_by_climbing_the_tree() {
    let mut w = ripe_orchard();
    gather(&mut w, true);
    let mut top = 0;
    let mut began = None;
    let mut reached = None;
    while pears(&w) == 0 {
        step(&mut w);
        assert!(w.tick() < MIDSUMMER + 1000, "never picked");
        if let Some(h) = height(&w) {
            top = top.max(h);
            began.get_or_insert(w.tick());
            if h == TREE_TOP {
                reached.get_or_insert(w.tick());
            }
        }
    }
    assert_eq!(top, TREE_TOP);
    assert_eq!(reached.unwrap() - began.unwrap(), u64::from(TREE_TOP));
    assert_eq!(pears(&w), u32::from(FRUIT_PER_TREE));
    assert!(!w.plants()[&TREE].ripe);
    assert!(w.plants()[&TREE].picker.is_none());
}

#[test]
fn the_picker_climbs_down_and_the_tree_stays_bare_till_next_year() {
    let mut w = ripe_orchard();
    gather(&mut w, true);
    while pears(&w) == 0 {
        step(&mut w);
        assert!(w.tick() < MIDSUMMER + 1000, "never picked");
    }
    for _ in 0..TREE_TOP + 2 {
        step(&mut w);
    }
    assert_eq!(height(&w), None, "down again");
    let citizen = w.citizens().iter().next().unwrap().1;
    assert_eq!(citizen.pos, TREE);
    run_to(&mut w, AUTUMN - 1);
    assert!(!w.plants()[&TREE].ripe, "no second crop this summer");
    gather(&mut w, false);
    run_to(&mut w, SEASON_TICKS * 4 + MIDSUMMER);
    assert!(w.plants()[&TREE].ripe, "ripe again a year on");
}

#[test]
fn fruit_nobody_picks_still_falls_in_autumn() {
    let mut w = ripe_orchard();
    run_to(&mut w, AUTUMN + 250);
    assert_eq!(pears(&w), u32::from(FRUIT_PER_TREE));
}

#[test]
fn a_free_stool_is_used_instead_of_climbing() {
    let mut w = ripe_orchard();
    w.submit(Command::AddItem {
        at: Pos::new(5, 5, Z),
        kind: ItemKind::Stool,
        material: material::WOOD,
    });
    gather(&mut w, true);
    let mut stood = false;
    while pears(&w) == 0 {
        step(&mut w);
        assert!(w.tick() < MIDSUMMER + 1000, "never picked");
        assert_eq!(height(&w), None, "no climbing with a stool");
        stood |= w
            .citizens()
            .iter()
            .any(|(_, c)| c.climb.is_some_and(|k| k.up));
    }
    assert!(stood);
    for _ in 0..200 {
        step(&mut w);
    }
    let (_, stool) = w
        .items()
        .iter()
        .find(|(_, i)| i.kind == ItemKind::Stool)
        .unwrap();
    assert!(stool.carrier.is_none());
    assert!(w.citizens().iter().all(|(_, c)| c.climb.is_none()));
}

#[test]
fn a_ladder_serves_for_fruit_too() {
    let mut w = ripe_orchard();
    w.submit(Command::AddItem {
        at: Pos::new(5, 5, Z),
        kind: ItemKind::Ladder,
        material: material::WOOD,
    });
    gather(&mut w, true);
    while pears(&w) == 0 {
        step(&mut w);
        assert!(w.tick() < MIDSUMMER + 1000, "never picked");
        assert_eq!(height(&w), None);
    }
}

#[test]
fn berries_are_picked_from_the_ground() {
    let mut w = surface();
    w.submit(Command::PlantWild {
        at: TREE,
        kind: PlantKind::Berrybush,
        grown: true,
    });
    w.apply_pending();
    gather(&mut w, true);
    let mut climbed = false;
    run_to(&mut w, MIDSUMMER + 1500);
    while w.tick() < MIDSUMMER + 3000 {
        step(&mut w);
        climbed |= height(&w).is_some();
    }
    assert!(!climbed);
    assert!(w.piles().values().any(|p| p.material == material::BERRIES));
}

fn tree_to_fell(grown: bool) -> World {
    let mut w = surface();
    w.submit(Command::PlantTree { at: TREE, grown });
    w.submit(Command::MarkTrees {
        area: Area::single(TREE),
        on: true,
    });
    w.apply_pending();
    w
}

#[test]
fn a_grown_tree_is_felled_from_above() {
    let mut w = tree_to_fell(true);
    let mut chopping_up = 0;
    let mut at_top = false;
    while w.trees().contains_key(&TREE) {
        step(&mut w);
        assert!(w.tick() < 2000, "never felled");
        at_top |= height(&w) == Some(TREE_TOP);
        if let Some(fell) = w.citizens().iter().find_map(|(_, c)| c.fell)
            && height(&w) == Some(TREE_TOP)
            && fell.progress > 0
        {
            chopping_up += 1;
        }
    }
    assert!(at_top);
    assert!(chopping_up > 0 && chopping_up < FELL_TICKS);
    let wood: u32 = w
        .piles()
        .values()
        .filter(|p| p.material == material::WOOD)
        .map(|p| u32::from(p.amount))
        .sum();
    assert_eq!(wood, u32::from(TREE_WOOD));
    assert_eq!(height(&w), None, "down with the tree");
}

#[test]
fn a_sapling_is_felled_from_the_ground() {
    let mut w = tree_to_fell(false);
    while w.trees().contains_key(&TREE) {
        step(&mut w);
        assert!(w.tick() < 2000, "never felled");
        assert_eq!(height(&w), None);
    }
}

#[test]
fn a_save_up_a_tree_loads_the_same() {
    let mut w = ripe_orchard();
    gather(&mut w, true);
    while height(&w).is_none_or(|h| h < 5) {
        step(&mut w);
        assert!(w.tick() < MIDSUMMER + 1000, "never climbed");
    }
    let mut copy = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(copy.state_hash(), w.state_hash());
    for _ in 0..200 {
        w.step();
        copy.step();
        assert_eq!(copy.state_hash(), w.state_hash());
    }
}
