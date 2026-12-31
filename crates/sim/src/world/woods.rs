//! Tests of wood kinds from the standing tree to what is made of it.

use super::testkit::{self, Z};
use super::*;
use crate::material::{self, BIRCH, OAK, PINE, WILLOW, WOOD, WOOD_KINDS};
use crate::{Area, Biome, Climate, Map, MaterialId, Rng};

const GROUND: i32 = 5;

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// An open yard in a mild climate of `biome`.
fn yard(biome: Biome) -> World {
    let mut w = World::new(Map::layered(1, 1, 1, GROUND, &mut Rng::new(3)));
    w.world_map.climate = Some(Climate {
        temperature: 10,
        rain: 50,
    });
    w.world_map.set_biome_for_tests(biome);
    w
}

/// A tile of the yard whose tree is of `kind`.
fn spot(w: &World, kind: MaterialId) -> Pos {
    let side = w.map.size().0 - 2;
    (4..side)
        .flat_map(|y| (4..side).map(move |x| Pos::new(x, y, GROUND)))
        .find(|&p| w.tree_wood(p) == kind)
        .expect("the kind grows here")
}

/// A grown tree on open soil at `p`.
fn plant(w: &mut World, p: Pos) {
    let soil = Tile::new(material::SOIL, Shape::Floor).with_revealed(true);
    let ground = w.map.get(p).expect("on the map").material();
    if material::cavern_layer(ground).is_none() {
        w.map.set(p, soil);
        for up in 1..4 {
            w.map
                .set(p.offset(0, 0, up), Tile::new(material::AIR, Shape::Open));
        }
    }
    w.submit(Command::PlantTree { at: p, grown: true });
    w.apply_pending();
    assert!(w.trees().contains_key(&p));
}

/// Fells the tree at `p` and returns what its wood is, all of one kind.
fn fell(w: &mut World, p: Pos) -> MaterialId {
    let cid = w.add_citizen(Pos::new(2, 2, GROUND), None);
    w.equip(cid, ItemKind::Axe);
    w.submit(Command::MarkTrees {
        area: Area::new(p, p),
        on: true,
    });
    step_until(w, |w| !w.trees().contains_key(&p));
    let mut kinds: Vec<MaterialId> = w.piles().values().map(|pile| pile.material).collect();
    kinds.dedup();
    assert_eq!(kinds.len(), 1, "{kinds:?}");
    kinds[0]
}

fn step_until(w: &mut World, done: impl Fn(&World) -> bool) {
    for _ in 0..30_000 {
        if done(w) {
            return;
        }
        w.step();
    }
    panic!("never happened");
}

#[test]
fn felling_a_tree_gives_the_wood_of_its_kind() {
    for (biome, kind) in [
        (Biome::Meadow, OAK),
        (Biome::Meadow, BIRCH),
        (Biome::Meadow, WILLOW),
        (Biome::Steppe, PINE),
    ] {
        let mut w = yard(biome);
        let p = spot(&w, kind);
        plant(&mut w, p);
        assert_eq!(fell(&mut w, p), kind);
    }
}

#[test]
fn a_mushroom_tree_gives_fungus_wood() {
    let mut w = yard(Biome::Meadow);
    let p = Pos::new(8, 8, GROUND);
    let open = Tile::new(material::AIR, Shape::Open);
    w.map.set(
        p,
        Tile::new(material::CAVERN_UPPER, Shape::Floor).with_revealed(true),
    );
    w.map.set(p.offset(0, 0, 1), open);
    w.map.set(p.offset(0, 0, 2), open);
    w.map
        .set(p.offset(0, 0, 3), Tile::new(material::STONE, Shape::Wall));
    plant(&mut w, p);
    assert_eq!(w.tree_wood(p), material::FUNGUS_WOOD);
    let (base, _) = w.remove_tree(p).expect("a tree");
    assert_eq!(w.tree_wood(base), material::FUNGUS_WOOD);
}

#[test]
fn a_standing_tree_keeps_its_kind_through_saves_and_work_beside_it() {
    let mut w = yard(Biome::Forest);
    let p = spot(&w, PINE);
    plant(&mut w, p);
    let mut w = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(w.tree_wood(p), PINE);
    let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
    let water = Tile::new(material::WATER, Shape::Liquid).with_revealed(true);
    w.map.set(p.offset(1, 0, 0), floor);
    w.map.set(p.offset(-1, 0, 0), floor.with_built(true));
    w.map.set(p.offset(0, 1, 0), water);
    w.map
        .set(p.offset(0, -1, -1), Tile::new(material::MUD, Shape::Floor));
    assert_eq!(w.tree_wood(p), PINE);
    assert_eq!(fell(&mut w, p), PINE);
}

#[test]
fn the_same_site_grows_the_same_trees_and_every_kind_it_should() {
    let kinds = |w: &World| -> Vec<MaterialId> {
        (0..32)
            .flat_map(|y| (0..32).map(move |x| Pos::new(x, y, GROUND)))
            .map(|p| w.tree_wood(p))
            .collect()
    };
    let first = kinds(&yard(Biome::Meadow));
    assert_eq!(first, kinds(&yard(Biome::Meadow)));
    for kind in [OAK, BIRCH, WILLOW] {
        assert!(first.contains(&kind), "{kind}");
    }
    assert!(!first.contains(&PINE));
    let mut frozen = yard(Biome::Meadow);
    frozen.world_map.climate = Some(Climate {
        temperature: -10,
        rain: 50,
    });
    assert!(kinds(&frozen).iter().all(|&m| m == PINE || m == BIRCH));
    let mut bare = yard(Biome::Meadow);
    bare.world_map.climate = None;
    assert!(kinds(&bare).iter().all(|&m| m == WOOD));
}

#[test]
fn an_old_save_loads_with_kinds_for_its_trees_and_its_wood_left_plain() {
    let mut w = yard(Biome::Meadow);
    let p = spot(&w, BIRCH);
    plant(&mut w, p);
    w.drop_goods(Pos::new(2, 3, GROUND), WOOD, 5);
    let old = w.save_bytes_as(79);
    let w = World::load_bytes(&old).expect("loads");
    assert_eq!(w.tree_wood(p), BIRCH);
    assert_eq!(w.piles()[&Pos::new(2, 3, GROUND)].material, WOOD);
}

fn carpenter(w: &mut World, x: i32, product: Product, input: MaterialId) -> Pos {
    let p = at(x, 5);
    let piece = Furniture::Workshop(WorkshopKind::Carpenter);
    w.furniture.insert(p, piece);
    w.add_workshop(p, piece);
    let recipe = WorkshopKind::Carpenter
        .recipes()
        .iter()
        .position(|r| r.input == input && r.product == product)
        .expect("a recipe");
    w.queue_add(p, recipe as u8, 1);
    p
}

fn made(w: &World, kind: ItemKind) -> Vec<MaterialId> {
    let made = w.items.iter().filter(|(_, i)| i.kind == kind);
    made.map(|(_, i)| i.material).collect()
}

#[test]
fn a_bed_made_of_a_kind_of_wood_stays_of_it() {
    for kind in WOOD_KINDS {
        let mut w = testkit::hall();
        carpenter(&mut w, 10, Product::Item(ItemKind::Bed), WOOD);
        w.drop_goods(at(2, 3), kind, 20);
        testkit::citizen(&mut w, 5, 5);
        step_until(&mut w, |w| !made(w, ItemKind::Bed).is_empty());
        assert_eq!(made(&w, ItemKind::Bed), [kind]);
    }
}

#[test]
fn a_bed_keeps_its_wood_when_set_up_saved_and_taken_down() {
    let mut w = testkit::hall();
    w.make_item(at(3, 3), ItemKind::Bed, OAK, 0, None);
    let cid = testkit::citizen(&mut w, 5, 5);
    let p = at(10, 8);
    w.add_site(p, Piece::Furniture(Furniture::Bed));
    step_until(&mut w, |w| w.furniture.contains_key(&p));
    let mut w = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(w.furniture_made(p), OAK);
    w.take_down(p, cid);
    assert!(!w.furniture.contains_key(&p));
    assert_eq!(made(&w, ItemKind::Bed), [OAK]);
}

#[test]
fn furniture_put_together_from_parts_remembers_them() {
    for stuff in WOOD_KINDS.into_iter().chain([material::GRANITE]) {
        let mut w = testkit::hall();
        w.drop_goods(at(2, 3), stuff, 2);
        let cid = testkit::citizen(&mut w, 5, 5);
        let p = at(10, 8);
        w.add_site(p, Piece::Furniture(Furniture::CompostBin));
        step_until(&mut w, |w| w.furniture.contains_key(&p));
        let mut w = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(w.furniture_made(p), stuff);
        assert_eq!(w.furniture_material(p), WOOD, "values are as before");
        w.take_down(p, cid);
        let back: u16 = w
            .piles
            .values()
            .filter(|pile| pile.material == stuff)
            .map(|pile| pile.amount)
            .sum();
        assert_eq!(back, 2, "{stuff}");
        assert!(w.part_made.is_empty());
    }
}

#[test]
fn a_bench_of_wood_and_metal_looks_of_its_wood_and_returns_both() {
    let mut w = testkit::hall();
    w.drop_goods(at(2, 3), material::WILLOW, 2);
    w.drop_goods(at(3, 3), material::TIN_BAR, 1);
    let cid = testkit::citizen(&mut w, 5, 5);
    let p = at(10, 8);
    let bench = Furniture::Workshop(WorkshopKind::Carpenter);
    w.add_site(p, Piece::Furniture(bench));
    step_until(&mut w, |w| w.furniture.contains_key(&p));
    let annexes: Vec<Pos> = w
        .furniture
        .iter()
        .filter(|&(_, &f)| f == Furniture::Annex)
        .map(|(&q, _)| q)
        .collect();
    assert!(!annexes.is_empty());
    for q in annexes.into_iter().chain([p]) {
        assert_eq!(w.furniture_made(q), material::WILLOW);
    }
    w.take_down(p, cid);
    let lies = |m| w.piles.values().any(|pile| pile.material == m);
    assert!(lies(material::WILLOW) && lies(material::TIN_BAR));
}

#[test]
fn every_recipe_and_piece_asking_for_wood_takes_each_kind() {
    let woody = |m| matches!(m, WOOD | material::PLANKS);
    let inputs: Vec<MaterialId> = WorkshopKind::ALL
        .iter()
        .flat_map(|k| k.recipes())
        .flat_map(|r| r.parts())
        .map(|(m, _)| m)
        .filter(|&m| woody(m))
        .collect();
    assert!(inputs.contains(&WOOD));
    for kind in WOOD_KINDS {
        for &input in &inputs {
            let have = if input == WOOD {
                kind
            } else {
                material::planks_of(kind)
            };
            assert!(material::matches(input, have), "{input} {kind}");
        }
        let door = Piece::Mechanism(MechKind::Door);
        for piece in [
            Piece::Wall,
            Piece::Floor,
            Piece::Stair,
            Piece::Ramp,
            door,
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Loom)),
            Piece::Furniture(Furniture::Bookcase),
            Piece::Furniture(Furniture::Catapult),
            Piece::Furniture(Furniture::Axle),
        ] {
            assert!(piece.takes(kind), "{piece:?} {kind}");
        }
    }
}

#[test]
fn a_little_of_five_kinds_still_makes_a_bed() {
    let mut w = testkit::hall();
    let bench = carpenter(&mut w, 10, Product::Item(ItemKind::Bed), WOOD);
    let cost = WorkshopKind::Carpenter.recipes()[usize::from(w.workshops[&bench].recipe)].cost;
    assert!(
        (2..=5).contains(&cost),
        "one of each kind cannot fill {cost}"
    );
    for (x, kind) in (2..).zip(&WOOD_KINDS[..5]) {
        w.drop_goods(at(x, 3), *kind, 1);
    }
    testkit::citizen(&mut w, 5, 5);
    step_until(&mut w, |w| !made(w, ItemKind::Bed).is_empty());
    assert!(WOOD_KINDS.contains(&made(&w, ItemKind::Bed)[0]));
    let left: u16 = w.piles.values().map(|pile| pile.amount).sum();
    assert_eq!(left, 5 - cost);
}

#[test]
fn a_kind_that_fills_a_batch_alone_is_taken_first() {
    let mut w = testkit::hall();
    carpenter(&mut w, 10, Product::Item(ItemKind::Bed), WOOD);
    w.drop_goods(at(2, 3), OAK, 1);
    w.drop_goods(at(30, 8), BIRCH, 20);
    testkit::citizen(&mut w, 5, 5);
    step_until(&mut w, |w| !made(w, ItemKind::Bed).is_empty());
    assert_eq!(made(&w, ItemKind::Bed), [BIRCH]);
}

#[test]
fn planks_are_of_the_kind_of_their_logs() {
    for kind in WOOD_KINDS.into_iter().chain([WOOD]) {
        let planks = material::planks_of(kind);
        assert_eq!(material::class(planks), material::PLANKS);
        assert_eq!(material::wood_kind(planks), material::wood_kind(kind));
    }
}

#[test]
fn a_wall_asked_of_one_kind_takes_no_other() {
    let mut w = testkit::hall();
    w.drop_goods(at(2, 3), BIRCH, 5);
    testkit::citizen(&mut w, 5, 5);
    let p = at(10, 8);
    w.add_site_of(p, Piece::Wall, Some(OAK));
    for _ in 0..500 {
        w.step();
    }
    assert!(w.sites.contains_key(&p));
    assert_eq!(w.site_short_of(p), Some(OAK));
    w.drop_goods(at(3, 3), OAK, 5);
    step_until(&mut w, |w| !w.sites.contains_key(&p));
    assert_eq!(w.map.get(p).expect("inside").material(), OAK);
}
