//! The crop picker on farm plots, and the crops beyond sunroot and dimcap.

use sim::{
    Area, Command, CropKind, Event, Furniture, GROW_PERIOD, ItemKind, Map, MaterialId, Need, Pos,
    Product, Rng, Season, Shape, Tile, WorkshopKind, World, material,
};

const Z: i32 = 10;
const SURFACE: [CropKind; 4] = [
    CropKind::Sunroot,
    CropKind::Goldgrain,
    CropKind::Flax,
    CropKind::Hopvine,
];
const CAVE: [CropKind; 4] = [
    CropKind::Dimcap,
    CropKind::Mirecap,
    CropKind::Palemalt,
    CropKind::Silkcap,
];

fn on_ground(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
    w.apply_pending();
}

fn farm(w: &mut World, at: Pos) {
    w.submit(Command::SetFarm {
        area: Area::single(at),
        on: true,
    });
    w.apply_pending();
}

fn pick(w: &mut World, at: Pos, crop: Option<CropKind>, field: bool) {
    w.submit(Command::SetPlotCrop { at, crop, field });
    w.apply_pending();
}

fn run(w: &mut World, ticks: u64, done: impl Fn(&Event) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        let stop = w.events().iter().any(&done);
        events.extend_from_slice(w.events());
        if stop {
            break;
        }
    }
    events
}

fn planted(e: &Event) -> bool {
    matches!(e, Event::Planted { .. })
}

fn harvested(e: &Event) -> bool {
    matches!(e, Event::Harvested { .. })
}

/// Open ground at z 10 with a farmer, the plot at (6, 6) and seeds nearby.
fn field() -> (World, Pos) {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    w.apply_pending();
    (w, Pos::new(6, 6, Z))
}

/// A closed pocket of soil at z 5 under stone, plots at x 4 to 6 on y 5,
/// with a farmer; `open` is an x whose roof is cut away to the sky.
fn cave(open: Option<i32>) -> World {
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
        map.set(Pos::new(x, 5, 5), Tile::new(material::SOIL, Shape::Floor));
        map.set(Pos::new(x, 5, 6), Tile::new(material::STONE, Shape::Floor));
    }
    if let Some(x) = open {
        map.set(Pos::new(x, 5, 6), Tile::new(material::AIR, Shape::Open));
    }
    map.reveal_from([Pos::new(4, 5, 5), Pos::new(4, 5, 6)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 5, 5),
    });
    w.apply_pending();
    w
}

#[test]
fn every_crop_has_its_numbers_and_its_light() {
    // kind, name, surface, ripe, harvest, crop, seed
    let table = [
        (CropKind::Sunroot, "sunroot", true, 30, 3),
        (CropKind::Dimcap, "dimcap", false, 40, 2),
        (CropKind::Goldgrain, "goldgrain", true, 36, 4),
        (CropKind::Flax, "flax", true, 28, 3),
        (CropKind::Hopvine, "hopvine", true, 32, 3),
        (CropKind::Mirecap, "mirecap", false, 44, 3),
        (CropKind::Palemalt, "palemalt", false, 36, 3),
        (CropKind::Silkcap, "silkcap", false, 40, 3),
    ];
    assert_eq!(table.len(), CropKind::ALL.len());
    let goods = [
        (material::SUNROOT, material::SUNROOT_SEED),
        (material::DIMCAP, material::DIMCAP_SEED),
        (material::GOLDGRAIN, material::GOLDGRAIN_SEED),
        (material::FLAX, material::FLAX_SEED),
        (material::HOPVINE, material::HOPVINE_SEED),
        (material::MIRECAP, material::MIRECAP_SEED),
        (material::PALEMALT, material::PALEMALT_SEED),
        (material::SILKCAP, material::SILKCAP_SEED),
    ];
    for ((kind, name, surface, ripe, harvest), (crop, seed)) in table.into_iter().zip(goods) {
        assert_eq!(CropKind::ALL[table_index(kind)], kind);
        assert_eq!(kind.name(), name);
        assert_eq!(kind.surface(), surface, "{name}");
        assert_eq!(kind.ripe_at(), ripe, "{name}");
        assert_eq!(kind.harvest(), harvest, "{name}");
        assert_eq!(kind.material(), crop, "{name}");
        assert_eq!(kind.seed(), seed, "{name}");
        assert_eq!(kind.seeds(), 3, "{name}");
    }
}

fn table_index(kind: CropKind) -> usize {
    CropKind::ALL.iter().position(|&k| k == kind).unwrap()
}

#[test]
fn crops_are_planted_in_their_seasons() {
    let spring_summer = [Season::Spring, Season::Summer];
    for kind in CropKind::ALL {
        for season in Season::ALL {
            let want = match kind {
                CropKind::Sunroot | CropKind::Goldgrain | CropKind::Flax => {
                    spring_summer.contains(&season)
                }
                CropKind::Hopvine => season != Season::Winter,
                _ => true,
            };
            assert_eq!(kind.plants_in(season), want, "{} {season:?}", kind.name());
        }
    }
}

#[test]
fn a_plot_offers_only_the_crops_that_grow_in_its_light() {
    let (mut w, plot) = field();
    farm(&mut w, plot);
    assert_eq!(w.crops_for(plot), SURFACE);
    assert_eq!(w.crops_for(Pos::new(2, 2, Z + 1)), Vec::<CropKind>::new());
    let mut w = cave(None);
    assert_eq!(w.crops_for(Pos::new(5, 5, 5)), CAVE);
    pick(&mut w, Pos::new(5, 5, 5), Some(CropKind::Flax), false);
    farm(&mut w, Pos::new(5, 5, 5));
    pick(&mut w, Pos::new(5, 5, 5), Some(CropKind::Flax), false);
    assert_eq!(w.farms()[&Pos::new(5, 5, 5)].pick, None, "not offered");
    pick(&mut w, Pos::new(5, 5, 5), Some(CropKind::Mirecap), false);
    assert_eq!(w.plot_crop(Pos::new(5, 5, 5)), Some(CropKind::Mirecap));
    pick(&mut w, Pos::new(5, 5, 5), None, false);
    assert_eq!(w.plot_crop(Pos::new(5, 5, 5)), Some(CropKind::Dimcap));
}

#[test]
fn a_picked_crop_is_the_only_one_planted() {
    let mut w = cave(None);
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    pick(&mut w, plot, Some(CropKind::Palemalt), false);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 2);
    goods(&mut w, Pos::new(5, 5, 5), material::PALEMALT_SEED, 1);
    let events = run(&mut w, 600, planted);
    assert!(
        events.contains(&Event::Planted {
            at: plot,
            crop: CropKind::Palemalt
        }),
        "{events:?}"
    );
    assert_eq!(on_ground(&w, material::DIMCAP_SEED), 2, "dimcap untouched");
    assert_eq!(on_ground(&w, material::PALEMALT_SEED), 0);
}

#[test]
fn auto_plants_what_the_light_gives() {
    let mut w = cave(None);
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(5, 5, 5), material::PALEMALT_SEED, 2);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 1);
    assert_eq!(w.farms()[&plot].pick, None);
    let events = run(&mut w, 600, planted);
    assert!(events.contains(&Event::Planted {
        at: plot,
        crop: CropKind::Dimcap
    }));
    assert_eq!(on_ground(&w, material::PALEMALT_SEED), 2);
}

#[test]
fn a_plot_with_no_seed_of_its_pick_waits_and_plants_nothing_else() {
    let mut w = cave(None);
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    pick(&mut w, plot, Some(CropKind::Mirecap), false);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 3);
    let events = run(&mut w, 800, planted);
    assert!(events.is_empty());
    assert!(w.farms()[&plot].crop.is_none());
    assert!(w.farms()[&plot].farmer.is_none());
    assert_eq!(on_ground(&w, material::DIMCAP_SEED), 3);
    goods(&mut w, Pos::new(5, 5, 5), material::MIRECAP_SEED, 1);
    let events = run(&mut w, 800, planted);
    assert!(events.contains(&Event::Planted {
        at: plot,
        crop: CropKind::Mirecap
    }));
}

#[test]
fn a_new_pick_turns_back_a_farmer_fetching_the_old_seed() {
    let mut w = cave(None);
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 2);
    for _ in 0..200 {
        w.step();
        if w.farms()[&plot].farmer.is_some() {
            break;
        }
    }
    assert!(w.farms()[&plot].farmer.is_some(), "sent for the seed");
    let before = w.farms_version();
    pick(&mut w, plot, Some(CropKind::Palemalt), false);
    assert!(w.farms()[&plot].farmer.is_none(), "turned back");
    assert!(w.farms_version() > before);
    w.check_invariants().unwrap();
    let before = w.farms_version();
    pick(&mut w, plot, Some(CropKind::Palemalt), false);
    assert_eq!(w.farms_version(), before, "the same pick changes nothing");
}

#[test]
fn a_pick_leaves_a_growing_crop_alone() {
    let mut w = cave(None);
    let plot = Pos::new(6, 5, 5);
    farm(&mut w, plot);
    goods(&mut w, Pos::new(5, 5, 5), material::DIMCAP_SEED, 1);
    run(&mut w, 600, planted);
    pick(&mut w, plot, Some(CropKind::Mirecap), false);
    let crop = w.farms()[&plot].crop.expect("still growing");
    assert_eq!(crop.kind, CropKind::Dimcap);
}

#[test]
fn a_field_takes_the_pick_where_it_fits_and_a_plot_alone_takes_it_alone() {
    let mut w = cave(Some(5));
    for x in 4..=6 {
        farm(&mut w, Pos::new(x, 5, 5));
    }
    let (a, b, c) = (Pos::new(4, 5, 5), Pos::new(5, 5, 5), Pos::new(6, 5, 5));
    assert_eq!(w.crops_for(b), SURFACE, "the open plot is a surface plot");
    assert_eq!(w.farm_field(a), vec![a, b, c]);
    assert_eq!(w.farm_field(Pos::new(0, 0, 0)), Vec::<Pos>::new());
    pick(&mut w, a, Some(CropKind::Palemalt), false);
    let picks = |w: &World| [a, b, c].map(|p| w.farms()[&p].pick);
    assert_eq!(picks(&w), [Some(CropKind::Palemalt), None, None]);
    pick(&mut w, c, Some(CropKind::Mirecap), true);
    assert_eq!(
        picks(&w),
        [Some(CropKind::Mirecap), None, Some(CropKind::Mirecap)],
        "the open plot is skipped"
    );
}

#[test]
fn a_field_is_the_plots_joined_side_by_side_on_one_level() {
    let (mut w, _) = field();
    let at = |x, y| Pos::new(x, y, Z);
    for p in [at(5, 5), at(6, 5), at(6, 6), at(8, 8), at(7, 7)] {
        farm(&mut w, p);
    }
    let mut joined = w.farm_field(at(6, 5));
    assert_eq!(joined[0], at(6, 5), "the plot asked about comes first");
    joined.sort();
    assert_eq!(joined, vec![at(5, 5), at(6, 5), at(6, 6)]);
    assert_eq!(
        w.farm_field(at(8, 8)),
        vec![at(8, 8)],
        "diagonals are apart"
    );
}

#[test]
fn a_pick_for_the_wrong_light_or_no_plot_is_ignored() {
    let (mut w, plot) = field();
    farm(&mut w, plot);
    pick(&mut w, plot, Some(CropKind::Mirecap), false);
    assert_eq!(w.farms()[&plot].pick, None);
    pick(&mut w, plot, Some(CropKind::Flax), false);
    assert_eq!(w.farms()[&plot].pick, Some(CropKind::Flax));
    pick(&mut w, Pos::new(1, 1, Z), Some(CropKind::Flax), false);
    assert_eq!(w.farms().len(), 1, "no plot made by a pick");
}

#[test]
fn each_crop_grows_is_harvested_and_leaves_goods_and_seeds() {
    for kind in CropKind::ALL {
        let (mut w, plot, seeds_at) = if kind.surface() {
            let (w, plot) = field();
            (w, plot, Pos::new(3, 3, Z))
        } else {
            (cave(None), Pos::new(6, 5, 5), Pos::new(5, 5, 5))
        };
        farm(&mut w, plot);
        pick(&mut w, plot, Some(kind), false);
        goods(&mut w, seeds_at, kind.seed(), 1);
        let ripe = u64::from(kind.ripe_at()) * GROW_PERIOD;
        let events = run(&mut w, ripe + 800, harvested);
        let name = kind.name();
        assert!(
            events.contains(&Event::Planted {
                at: plot,
                crop: kind
            }),
            "{name} planted"
        );
        assert!(
            events.contains(&Event::Harvested {
                at: plot,
                crop: kind,
                amount: kind.harvest()
            }),
            "{name} harvested by {}",
            w.tick()
        );
        assert!(w.tick() >= ripe, "{name} took its time");
        assert_eq!(on_ground(&w, kind.material()), u32::from(kind.harvest()));
        assert_eq!(on_ground(&w, kind.seed()), 3, "{name} seeds");
    }
}

fn recipe_for(kind: WorkshopKind, input: MaterialId) -> u8 {
    kind.recipes()
        .iter()
        .position(|r| r.uses(input))
        .unwrap_or_else(|| panic!("{kind:?} has no recipe for {input}")) as u8
}

fn bench(w: &mut World, at: Pos, kind: WorkshopKind, recipe: u8) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Workshop(kind),
    });
    w.submit(Command::QueueAdd {
        at,
        recipe,
        count: 1,
    });
    w.apply_pending();
}

fn crafted(e: &Event) -> bool {
    matches!(e, Event::Crafted { .. })
}

fn made(crop: MaterialId, kind: WorkshopKind, product: MaterialId, amount: u32) {
    let (mut w, _) = field();
    goods(&mut w, Pos::new(2, 2, Z), crop, 2);
    bench(&mut w, Pos::new(5, 5, Z), kind, recipe_for(kind, crop));
    let events = run(&mut w, 1_500, crafted);
    assert!(events.iter().any(crafted), "{kind:?} made nothing");
    assert_eq!(on_ground(&w, product), amount, "{kind:?}");
    assert_eq!(on_ground(&w, crop), 0, "{kind:?} used the crop");
}

fn brewed(crop: MaterialId, makes: u32) {
    let (mut w, _) = field();
    goods(&mut w, Pos::new(2, 2, Z), crop, 2);
    w.submit(Command::AddItem {
        at: Pos::new(3, 2, Z),
        kind: ItemKind::Barrel,
        material: material::WOOD,
    });
    w.apply_pending();
    let kind = WorkshopKind::Brewery;
    bench(&mut w, Pos::new(5, 5, Z), kind, recipe_for(kind, crop));
    assert!(run(&mut w, 1_500, crafted).iter().any(crafted));
    let brew: u32 = w.items().iter().map(|(_, i)| u32::from(i.brew)).sum();
    assert_eq!(brew, makes);
    assert_eq!(on_ground(&w, crop), 0);
}

#[test]
fn goldgrain_is_milled_cooked_and_brewed() {
    made(material::GOLDGRAIN, WorkshopKind::Quern, material::FLOUR, 2);
    made(
        material::GOLDGRAIN,
        WorkshopKind::Kitchen,
        material::MEAL,
        2,
    );
    brewed(material::GOLDGRAIN, 3);
    let mill = WorkshopKind::Millstone;
    let r = mill.recipes()[usize::from(recipe_for(mill, material::GOLDGRAIN))];
    assert_eq!(r.cost, 2);
    assert_eq!(r.ticks, 60);
    assert!(matches!(
        r.product,
        Product::Bulk {
            material: material::FLOUR,
            makes: 3
        }
    ));
}

#[test]
fn flax_and_silkcap_are_woven_into_cloth() {
    made(material::FLAX, WorkshopKind::Loom, material::CLOTH, 1);
    made(material::SILKCAP, WorkshopKind::Loom, material::CLOTH, 1);
}

#[test]
fn hopvine_and_palemalt_are_brewed() {
    brewed(material::HOPVINE, 3);
    brewed(material::PALEMALT, 3);
}

#[test]
fn mirecap_is_cooked_and_eaten_as_it_is() {
    made(material::MIRECAP, WorkshopKind::Kitchen, material::MEAL, 2);
    assert!(Need::Hunger.relief().contains(&material::MIRECAP));
    assert_eq!(Need::Hunger.left_after(material::MIRECAP), 1_500);
    for m in [
        material::GOLDGRAIN,
        material::FLAX,
        material::HOPVINE,
        material::SILKCAP,
    ] {
        assert!(!Need::Hunger.relief().contains(&m), "{m} is not raw food");
    }
}

#[test]
fn a_saved_pick_comes_back_and_a_plot_with_none_loads_as_auto() {
    let mut w = cave(None);
    let (a, b) = (Pos::new(5, 5, 5), Pos::new(6, 5, 5));
    farm(&mut w, a);
    farm(&mut w, b);
    pick(&mut w, a, Some(CropKind::Palemalt), false);
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.farms()[&a].pick, Some(CropKind::Palemalt));
    assert_eq!(back.farms()[&b].pick, None);
    assert_eq!(back.plot_crop(b), Some(CropKind::Dimcap));
}

#[test]
fn a_new_crop_and_its_seed_are_worth_something_and_flax_more() {
    for kind in CropKind::ALL {
        assert!(sim::unit_value(kind.material()) >= 1, "{}", kind.name());
        assert_eq!(sim::unit_value(kind.seed()), 1, "{} seed", kind.name());
    }
    assert_eq!(sim::unit_value(material::FLAX), 2);
    assert_eq!(sim::unit_value(material::SILKCAP), 2);
    assert_eq!(sim::unit_value(material::GOLDGRAIN), 1);
    assert_eq!(sim::unit_value(material::HOPVINE), 1);
    assert_eq!(sim::unit_value(material::MIRECAP), 1);
    assert_eq!(sim::unit_value(material::PALEMALT), 1);
}

#[test]
fn a_field_reaches_each_of_the_four_sides_of_a_plot() {
    let (mut w, _) = field();
    let at = |x, y| Pos::new(x, y, Z);
    let mid = at(6, 6);
    let arms = [at(7, 6), at(5, 6), at(6, 7), at(6, 5)];
    farm(&mut w, mid);
    for a in arms {
        farm(&mut w, a);
        assert!(w.farm_field(a).contains(&mid), "{a:?} joins the middle");
        assert!(w.farm_field(mid).contains(&a), "the middle joins {a:?}");
    }
    assert_eq!(w.farm_field(mid).len(), 5);
}
