use sim::{
    Area, BERRIES_PER_PICK, Command, Labors, Map, Need, PlantKind, Pos, REGROW_DAYS, Rng,
    SEASON_TICKS, Season, World, material,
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
    w.submit(Command::MarkForage {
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
fn fruit_trees_ripen_in_autumn_only() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Apple);
    run_to(&mut w, MIDSUMMER);
    assert!(!w.plants()[&BUSH].ripe, "apples are not ripe in summer");
    run_to(&mut w, SEASON_TICKS * 2 + 12 * 250);
    assert_eq!(w.season(), Season::Autumn);
    assert!(w.plants()[&BUSH].ripe);
}

#[test]
fn a_picker_gathers_ripe_berries_and_the_bush_ripens_again() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    gather(&mut w, BUSH, true);
    assert!(w.marked_plants().contains(&BUSH));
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
fn an_unmarked_bush_is_left_alone() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    run_to(&mut w, MIDSUMMER + 2000);
    assert!(w.plants()[&BUSH].ripe);
    assert_eq!(berries(&w), 0);
}

#[test]
fn unmarking_stops_the_picker() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Berrybush);
    gather(&mut w, BUSH, true);
    gather(&mut w, BUSH, false);
    run_to(&mut w, MIDSUMMER + 2000);
    assert_eq!(berries(&w), 0);
    assert!(w.marked_plants().is_empty());
}

#[test]
fn fruit_trees_cannot_be_marked_or_picked() {
    let mut w = surface();
    put(&mut w, BUSH, PlantKind::Pear);
    gather(&mut w, BUSH, true);
    assert!(w.marked_plants().is_empty());
    run_to(&mut w, SEASON_TICKS * 2 + 12 * 250);
    assert!(w.plants()[&BUSH].ripe, "ripe to see");
    assert_eq!(berries(&w), 0, "but not picked");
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
