use sim::{
    Area, BERRIES_PER_PICK, Command, FRUIT_PER_TREE, Labors, Map, Need, PlantKind, Pos,
    REGROW_DAYS, Rng, SEASON_TICKS, Season, World, material,
};

const Z: i32 = 10;

/// A 16 by 16 soil surface with one citizen and food to last the test.
fn surface() -> World {
    surface_with_citizen_at(Pos::new(0, 0, Z))
}

fn surface_with_citizen_at(at: Pos) -> World {
    let map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen { at });
    w.submit(Command::AddGoods {
        at: Pos::new(1, 0, Z),
        material: material::FOOD,
        amount: 60,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(2, 0, Z),
        material: material::DRINK,
        amount: 60,
    });
    w.apply_pending();
    w
}

fn put(w: &mut World, at: Pos, kind: PlantKind) {
    w.submit(Command::PlantWild {
        at,
        kind,
        grown: true,
    });
    w.apply_pending();
}

fn gather(w: &mut World, at: Pos, on: bool) {
    w.submit(Command::SetGather {
        area: Area::single(at),
        on,
    });
    w.apply_pending();
}

fn run_to(w: &mut World, tick: u64) {
    while w.tick() < tick {
        w.step();
        w.check_invariants().unwrap();
    }
}

fn berries(w: &World) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == material::BERRIES)
        .map(|p| u32::from(p.amount))
        .sum()
}

const BUSH: Pos = Pos::new(8, 8, Z);
/// Summer, past the days a bush needs to ripen.
const MIDSUMMER: u64 = SEASON_TICKS + 8 * 250;

#[test]
fn berries_ripen_in_summer_and_are_gone_by_winter() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    run_to(&mut w, SEASON_TICKS - 250);
    assert!(!w.plants()[&BUSH].ripe, "none in spring");
    run_to(&mut w, MIDSUMMER);
    assert_eq!(w.season(), Season::Summer);
    assert!(w.plants()[&BUSH].ripe, "ripe in summer");
    run_to(&mut w, SEASON_TICKS * 3 + 250);
    assert_eq!(w.season(), Season::Winter);
    assert!(!w.plants()[&BUSH].ripe, "bare in winter");
}

#[test]
fn fruit_trees_ripen_in_summer_and_bear_nothing_in_winter() {
    for kind in [PlantKind::Apple, PlantKind::Pear] {
        let mut w = surface();
        put(&mut w, BUSH, kind);
        run_to(&mut w, SEASON_TICKS - 250);
        assert!(!w.plants()[&BUSH].ripe, "no fruit in spring");
        run_to(&mut w, MIDSUMMER + 4 * 250);
        assert_eq!(w.season(), Season::Summer);
        assert!(w.plants()[&BUSH].ripe, "{kind:?} ripe in summer");
        run_to(&mut w, SEASON_TICKS * 3 + 250);
        assert_eq!(w.season(), Season::Winter);
        assert!(!w.plants()[&BUSH].ripe, "no fruit in winter");
        assert_eq!(fruit(&w, kind), 0);
    }
}

fn fruit(w: &World, kind: PlantKind) -> u32 {
    let material = kind.windfall().expect("a fruit tree");
    w.piles()
        .values()
        .filter(|p| p.material == material)
        .map(|p| u32::from(p.amount))
        .sum()
}

const AUTUMN: u64 = SEASON_TICKS * 2;

#[test]
fn ripe_fruit_falls_under_its_tree_in_autumn() {
    for (kind, material) in [
        (PlantKind::Apple, material::APPLES),
        (PlantKind::Pear, material::PEARS),
    ] {
        let mut w = surface();
        put(&mut w, BUSH, kind);
        run_to(&mut w, AUTUMN - 250);
        assert!(w.plants()[&BUSH].ripe);
        assert_eq!(fruit(&w, kind), 0, "still on the tree in summer");
        run_to(&mut w, AUTUMN + 250);
        assert!(!w.plants()[&BUSH].ripe);
        assert_eq!(fruit(&w, kind), u32::from(FRUIT_PER_TREE));
        let at = w.piles().iter().find(|(_, p)| p.material == material);
        assert_eq!(at.map(|(&p, _)| p), Some(BUSH), "under the tree");
    }
}

#[test]
fn a_tree_drops_one_crop_a_year() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Apple);
    let mut most = 0;
    while w.tick() < SEASON_TICKS * 3 {
        w.step();
        most = most.max(fruit(&w, PlantKind::Apple));
    }
    assert_eq!(
        most,
        u32::from(FRUIT_PER_TREE),
        "one crop, no more in autumn"
    );
}

#[test]
fn a_young_tree_drops_no_fruit() {
    let mut w = surface();
    w.submit(Command::PlantWild {
        at: BUSH,
        kind: PlantKind::Apple,
        grown: false,
    });
    w.apply_pending();
    run_to(&mut w, SEASON_TICKS * 3);
    assert_eq!(fruit(&w, PlantKind::Apple), 0);
}

#[test]
fn fruit_comes_only_from_a_tree_that_bore_it() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    put(&mut w, Pos::new(3, 3, Z), PlantKind::Shrub);
    run_to(&mut w, SEASON_TICKS * 3 + 250);
    assert_eq!(fruit(&w, PlantKind::Apple) + fruit(&w, PlantKind::Pear), 0);
}

#[test]
fn fallen_fruit_is_food_and_rots_on_the_ground() {
    for m in [material::APPLES, material::PEARS] {
        assert!(Need::Hunger.relief().contains(&m));
        assert!(Need::Hunger.left_after(m) > 0);
        assert!(sim::PERISHABLE.contains(&m));
    }
}

#[test]
fn fallen_fruit_left_on_the_ground_rots_away() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Apple);
    run_to(&mut w, AUTUMN + 250);
    assert!(fruit(&w, PlantKind::Apple) > 0);
    run_to(&mut w, SEASON_TICKS * 8);
    assert_eq!(fruit(&w, PlantKind::Apple), 0, "rotted");
}

#[test]
fn a_picker_gathers_ripe_berries_and_the_bush_ripens_again() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    gather(&mut w, BUSH, true);
    assert!(w.gather_zone().contains(&BUSH));
    run_to(&mut w, SEASON_TICKS + 3 * 250);
    assert_eq!(berries(&w), 0, "nothing to pick before it is ripe");
    let mut picked_at = None;
    while w.tick() < SEASON_TICKS * 2 && picked_at.is_none() {
        w.step();
        w.check_invariants().unwrap();
        if berries(&w) > 0 {
            picked_at = Some(w.tick());
        }
    }
    let picked_at = picked_at.expect("a citizen picked the ripe bush");
    assert_eq!(berries(&w), u32::from(BERRIES_PER_PICK));
    assert!(!w.plants()[&BUSH].ripe);
    assert!(w.citizens().iter().all(|(_, c)| c.forage.is_none()));
    let again = picked_at + (u64::from(REGROW_DAYS) + 2) * 250;
    while w.tick() < again && !w.plants()[&BUSH].ripe {
        w.step();
    }
    assert!(w.plants()[&BUSH].ripe, "it ripens again");
    assert!(w.tick() >= picked_at + u64::from(REGROW_DAYS) * 250 - 250);
}

#[test]
fn a_bush_outside_the_zone_is_left_alone() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    run_to(&mut w, MIDSUMMER + 2000);
    assert!(w.plants()[&BUSH].ripe);
    assert_eq!(berries(&w), 0);
}

#[test]
fn clearing_the_zone_stops_the_picker() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    gather(&mut w, BUSH, true);
    gather(&mut w, BUSH, false);
    run_to(&mut w, MIDSUMMER + 2000);
    assert_eq!(berries(&w), 0);
    assert!(w.gather_zone().is_empty());
}

#[test]
fn the_zone_picks_again_every_year_without_marking() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    gather(&mut w, BUSH, true);
    let year = SEASON_TICKS * 4;
    let mut picks = Vec::new();
    let mut was_ripe = false;
    while w.tick() < year * 2 + SEASON_TICKS * 2 {
        w.step();
        let ripe = w.plants()[&BUSH].ripe;
        if was_ripe && !ripe && w.season() != Season::Winter {
            picks.push(w.tick());
        }
        was_ripe = ripe;
    }
    assert!(w.gather_zone().contains(&BUSH));
    for (from, to) in [(0, year), (year, year * 2), (year * 2, year * 3)] {
        assert!(
            picks.iter().any(|t| (from..to).contains(t)),
            "picked in the year from {from}: {picks:?}"
        );
    }
    let regrown = picks
        .windows(2)
        .filter(|w| w[1] - w[0] < SEASON_TICKS)
        .count();
    assert!(regrown >= 1, "picked more than once in a season: {picks:?}");
}

#[test]
fn only_the_zone_is_gathered() {
    let mut w = surface();
    let (inside, outside) = (Pos::new(4, 4, Z), Pos::new(6, 11, Z));
    put(&mut w, inside, PlantKind::Berrybush);
    put(&mut w, outside, PlantKind::Berrybush);
    gather(&mut w, inside, true);
    run_to(&mut w, MIDSUMMER + 2000);
    assert!(w.plants()[&outside].ripe, "left on the bush");
    assert!(!w.plants()[&inside].ripe, "picked");
    assert!(w.piles().keys().all(|p| p.y < 8), "{:?}", w.piles().keys());
}

/// One citizen who only farms, a stockpile at the corner and a pear
/// tree whose fruit has fallen.
fn after_the_fall(zone: Option<Pos>) -> World {
    let mut w = surface();
    let id = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: id,
        labors: Labors::FARMING,
    });
    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(14, 14, Z), Pos::new(15, 15, Z)),
        on: true,
    });
    put(&mut w, BUSH, PlantKind::Pear);
    if let Some(at) = zone {
        gather(&mut w, at, true);
    }
    run_to(&mut w, AUTUMN + 250 * 3);
    w
}

#[test]
fn fallen_fruit_in_the_zone_is_carried_to_the_stockpile() {
    let w = after_the_fall(Some(BUSH));
    let stored: u32 = w
        .stockpile()
        .iter()
        .filter_map(|p| w.piles().get(p))
        .filter(|p| p.material == material::PEARS)
        .map(|p| u32::from(p.amount))
        .sum();
    assert!(stored > 0, "gathered fruit is stored");
    assert!(w.stock(material::PEARS) > 0);
}

#[test]
fn fallen_fruit_outside_the_zone_is_not_gathered() {
    let w = after_the_fall(Some(Pos::new(2, 2, Z)));
    assert!(fruit(&w, PlantKind::Pear) > 0);
    assert!(
        w.piles()
            .get(&BUSH)
            .is_some_and(|p| p.material == material::PEARS)
    );
    let none = after_the_fall(None);
    assert!(
        none.piles()
            .get(&BUSH)
            .is_some_and(|p| p.material == material::PEARS)
    );
}

#[test]
fn a_picker_needs_the_farming_labor() {
    let mut w = surface();
    let id = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: id,
        labors: Labors::ALL.toggle(Labors::FARMING),
    });
    put(&mut w, BUSH, PlantKind::Berrybush);
    gather(&mut w, BUSH, true);
    run_to(&mut w, MIDSUMMER + 2000);
    assert_eq!(berries(&w), 0);
}

#[test]
fn berries_meet_hunger() {
    assert!(Need::Hunger.relief().contains(&material::BERRIES));
    assert!(Need::Hunger.left_after(material::BERRIES) > 0);
}

#[test]
fn plants_only_spread_from_plants() {
    let mut w = surface();
    run_to(&mut w, SEASON_TICKS - 250);
    assert!(w.plants().is_empty(), "no plants come from nowhere");
    put(&mut w, BUSH, PlantKind::Grass);
    run_to(&mut w, SEASON_TICKS * 2 - 250);
    assert!(w.plants().len() > 1, "grass spreads");
    let kinds = w.plants().values().map(|p| p.kind).collect::<Vec<_>>();
    assert!(kinds.iter().all(|&k| k == PlantKind::Grass));
    let reach = 2 * (SEASON_TICKS as i32 * 2 / 250);
    assert!(w.plants().keys().all(|p| (p.x - 8).abs() <= reach));
}

#[test]
fn nothing_spreads_in_winter() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Grass);
    run_to(&mut w, SEASON_TICKS * 3);
    let before = w.plants().len();
    run_to(&mut w, SEASON_TICKS * 4 - 250);
    assert_eq!(w.plants().len(), before);
}

#[test]
fn a_farm_plot_clears_the_plants_under_it() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Shrub);
    w.submit(Command::SetFarm {
        area: Area::single(BUSH),
        on: true,
    });
    w.apply_pending();
    run_to(&mut w, 250);
    assert!(!w.plants().contains_key(&BUSH));
}

#[test]
fn the_plants_are_in_the_hash() {
    let (mut a, mut b) = (surface(), surface());
    assert_eq!(a.state_hash(), b.state_hash());
    put(&mut a, BUSH, PlantKind::Berrybush);
    assert_ne!(a.state_hash(), b.state_hash());
    put(&mut b, BUSH, PlantKind::Berrybush);
    assert_eq!(a.state_hash(), b.state_hash());
    gather(&mut a, BUSH, true);
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn a_bush_that_loses_its_berries_mid_pick_makes_none() {
    let winter = SEASON_TICKS * 3;
    let mut w = surface_with_citizen_at(Pos::new(8, 7, Z));
    put(&mut w, BUSH, PlantKind::Berrybush);
    run_to(&mut w, winter - 14);
    assert!(w.plants()[&BUSH].ripe, "still ripe at the end of autumn");
    gather(&mut w, BUSH, true);
    run_to(&mut w, winter - 1);
    assert!(
        w.plants()[&BUSH].picker.is_some(),
        "picking when winter comes"
    );
    run_to(&mut w, winter + 60);
    assert!(!w.plants()[&BUSH].ripe, "winter strips the bush");
    assert_eq!(berries(&w), 0, "no berries from a bare bush");
    assert!(w.plants()[&BUSH].picker.is_none(), "the picker gave up");
}

fn farm(w: &mut World, at: Pos) {
    w.submit(Command::SetFarm {
        area: Area::single(at),
        on: true,
    });
    w.apply_pending();
}

#[test]
fn a_gather_zone_can_be_painted_over_a_farm_plot_and_keeps_both() {
    let mut w = surface();
    farm(&mut w, BUSH);
    gather(&mut w, BUSH, true);
    assert!(w.gather_zone().contains(&BUSH));
    assert!(w.farms().contains_key(&BUSH));
    let mut other = surface();
    gather(&mut other, BUSH, true);
    farm(&mut other, BUSH);
    assert!(other.gather_zone().contains(&BUSH));
    assert!(other.farms().contains_key(&BUSH));
    gather(&mut w, BUSH, false);
    assert!(w.farms().contains_key(&BUSH), "unpainting keeps the farm");
}

#[test]
fn fruit_lying_on_a_farm_tile_in_the_zone_is_carried_by_the_gatherer() {
    let mut w = surface();
    let id = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: id,
        labors: Labors::FARMING,
    });
    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(14, 14, Z), Pos::new(15, 15, Z)),
        on: true,
    });
    put(&mut w, BUSH, PlantKind::Pear);
    run_to(&mut w, AUTUMN + 250 * 3);
    assert!(
        w.piles()
            .get(&BUSH)
            .is_some_and(|p| p.material == material::PEARS)
    );
    farm(&mut w, BUSH);
    gather(&mut w, BUSH, true);
    let later = w.tick() + 250 * 3;
    run_to(&mut w, later);
    assert!(
        w.plants().contains_key(&BUSH) && w.orchard().contains_key(&BUSH),
        "the tree waits for a woodcutter"
    );
    assert!(w.stock(material::PEARS) > 0, "carried off the farm tile");
    assert!(w.planned_farms().contains(&BUSH), "the farm waits for it");
}

#[test]
fn the_zone_is_in_the_hash() {
    let (mut a, b) = (surface(), surface());
    gather(&mut a, BUSH, true);
    assert_ne!(a.state_hash(), b.state_hash());
}

/// A farmer alone, with a stockpile at the far corner.
fn farmer_with_stockpile() -> World {
    let mut w = surface();
    let id = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: id,
        labors: Labors::FARMING,
    });
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(14, 14, Z)),
        on: true,
    });
    w.apply_pending();
    w
}

fn goods(w: &mut World, at: Pos, material: sim::MaterialId) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount: 5,
    });
    w.apply_pending();
}

#[test]
fn the_zone_carries_only_berries_and_fruit() {
    let mut w = farmer_with_stockpile();
    let at = Pos::new(4, 4, Z);
    goods(&mut w, at, material::WOOD);
    gather(&mut w, at, true);
    run_to(&mut w, 400);
    assert_eq!(w.piles()[&at].amount, 5, "wood is left where it lies");
}

#[test]
fn goods_already_in_a_stockpile_are_not_carried_again() {
    let mut w = farmer_with_stockpile();
    let at = Pos::new(14, 14, Z);
    goods(&mut w, at, material::BERRIES);
    gather(&mut w, at, true);
    for _ in 0..200 {
        w.step();
        assert!(w.citizens().iter().all(|(_, c)| c.haul.is_none()));
    }
}

#[test]
fn clearing_the_zone_mid_pick_sends_the_picker_away() {
    let mut w = surface_with_citizen_at(Pos::new(8, 7, Z));
    put(&mut w, BUSH, PlantKind::Berrybush);
    gather(&mut w, BUSH, true);
    while w.plants()[&BUSH].picker.is_none() {
        w.step();
        assert!(w.tick() < SEASON_TICKS * 3, "never picked");
    }
    gather(&mut w, BUSH, false);
    assert!(w.plants()[&BUSH].picker.is_none());
    assert!(w.citizens().iter().all(|(_, c)| c.forage.is_none()));
    w.check_invariants().unwrap();
}

#[test]
fn fruit_on_a_stockpile_never_rots_but_loose_fruit_and_stored_berries_do() {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    for x in [2, 3, 4] {
        w.submit(Command::SetStockpile {
            area: Area::single(Pos::new(x, 2, Z)),
            on: true,
        });
    }
    for (x, m) in [
        (2, material::APPLES),
        (3, material::PEARS),
        (4, material::BERRIES),
        (8, material::APPLES),
        (9, material::PEARS),
    ] {
        w.submit(Command::AddGoods {
            at: Pos::new(x, 2, Z),
            material: m,
            amount: 8,
        });
    }
    w.apply_pending();
    run_to(&mut w, SEASON_TICKS * 4);
    let left = |x| w.piles().get(&Pos::new(x, 2, Z)).map_or(0, |p| p.amount);
    assert_eq!(left(2), 8, "stored apples keep");
    assert_eq!(left(3), 8, "stored pears keep");
    assert_eq!(left(4), 0, "stored berries still rot");
    assert_eq!(left(8), 0, "loose apples rot");
    assert_eq!(left(9), 0, "loose pears rot");
}
