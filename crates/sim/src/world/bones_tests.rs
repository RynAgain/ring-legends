use super::super::arms::stat;
use super::super::craft::{Product, WorkshopKind};
use super::super::testkit::{Z, citizen, folk, hall};
use super::*;
use crate::{
    Area, Command, Death, Effect, Furniture, ItemKind, Quality, ROT_PERIOD, STOCKPILE_CAPACITY,
    Species, unit_value,
};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// Units of `m` lying in piles.
fn lying(w: &World, m: MaterialId) -> u32 {
    let piles = w.piles.values().filter(|pile| pile.material == m);
    piles.map(|pile| u32::from(pile.amount)).sum()
}

fn passes(w: &mut World, n: u64) {
    for _ in 0..n * ROT_PERIOD {
        w.step();
    }
    assert_eq!(w.check_invariants(), Ok(()));
}

fn shop(w: &mut World, p: Pos, kind: WorkshopKind) {
    w.place_furniture(Area::single(p), Furniture::Workshop(kind));
    assert!(w.workshops.contains_key(&p), "{kind:?}");
}

fn larder(w: &mut World) {
    w.add_goods(at(38, 1), material::CURED, 2000);
    w.add_goods(at(38, 3), material::DRINK, 2000);
}

#[test]
fn a_big_animal_gives_more_bones_at_the_butcher() {
    let bones = |species: Species| {
        let mut w = hall();
        for x in 0..3 {
            citizen(&mut w, x, 1);
        }
        larder(&mut w);
        shop(&mut w, at(5, 5), WorkshopKind::Butcher);
        let id = w.add_animal(at(8, 5), species, None);
        w.kill_animal(id);
        let carcasses = lying(&w, material::CARCASS);
        w.queue_add(at(5, 5), 0, carcasses as u16);
        passes(&mut w, 2);
        assert_eq!(lying(&w, material::CARCASS), 0, "{species:?}");
        assert!(lying(&w, material::MEAT) > 0);
        (carcasses, lying(&w, material::BONE))
    };
    assert_eq!(bones(Species::Burrowhop), (1, 1));
    assert_eq!(bones(Species::Tuskhog), (4, 4));
}

#[test]
fn a_carcass_nobody_fetches_is_bones_after_some_days() {
    let mut w = hall();
    w.add_goods(at(3, 3), material::CARCASS, 30);
    let wait = u64::from(CARCASS_PASSES);
    passes(&mut w, wait - 1);
    let left = lying(&w, material::CARCASS);
    assert!(left > 15, "{left} still has meat on it");
    assert_eq!(lying(&w, material::BONE), 30 - left);
    passes(&mut w, 1);
    assert_eq!(lying(&w, material::CARCASS), 0);
    assert_eq!(lying(&w, material::BONE), 30);
    assert_eq!(w.piles[&at(3, 3)].material, material::BONE);
}

#[test]
fn a_carcass_in_a_store_or_spoken_for_is_not_bare_at_once() {
    let mut w = hall();
    w.set_stockpile(Area::single(at(3, 3)), true);
    w.add_goods(at(3, 3), material::CARCASS, 30);
    w.add_goods(at(9, 3), material::CARCASS, 30);
    for _ in 0..40 {
        for p in [at(3, 3), at(9, 3)] {
            w.piles.get_mut(&p).expect("a carcass").reserved = if p == at(9, 3) { 7 } else { 0 };
        }
        w.rot();
        if w.piles[&at(9, 3)].amount == 7 {
            break;
        }
    }
    assert_eq!(w.piles[&at(9, 3)].amount, 7, "the fetched ones stay");
    assert!(w.piles[&at(3, 3)].amount > 15, "a store keeps them longer");
    w.piles.get_mut(&at(9, 3)).unwrap().reserved = 0;
}

fn slain(change: impl FnOnce(&mut World)) -> Vec<(MaterialId, u16)> {
    let mut w = hall();
    w.place_beast(at(20, 8));
    change(&mut w);
    w.bury_monsters(|_| true);
    assert_eq!(w.check_invariants(), Ok(()));
    w.piles
        .values()
        .map(|pile| (pile.material, pile.amount))
        .collect()
}

#[test]
fn a_great_beast_leaves_bones_that_say_what_it_was() {
    for (kind, bones) in [
        (BeastKind::Wyrm, material::WYRM_BONE),
        (BeastKind::Giant, material::GIANT_BONE),
        (BeastKind::Roc, material::ROC_BONE),
        (BeastKind::Hydra, material::HYDRA_BONE),
        (BeastKind::Titan, material::TITAN_BONE),
    ] {
        let mut living = false;
        let got = slain(|w| {
            w.people.lore.beasts[0].kind = kind;
            living = !w.monster_stuff(&w.monsters.list[0]).is_mythical();
        });
        let want = living.then_some((bones, BEAST_BONES_LEFT));
        assert_eq!(got, Vec::from_iter(want), "{kind:?}");
        assert!(unit_value(bones) > 5 * unit_value(material::BONE));
        assert_eq!(material::class(bones), material::BEAST_BONE);
    }
}

#[test]
fn only_flesh_leaves_bones() {
    let of_a_forgotten = |mythical: bool| {
        slain(|w| {
            w.monsters.list[0].breed = MonsterBreed::Forgotten;
            for n in 0.. {
                w.monsters.list[0].name = format!("Test {n}");
                if w.monster_stuff(&w.monsters.list[0]).is_mythical() == mythical {
                    break;
                }
            }
        })
    };
    assert_eq!(
        of_a_forgotten(false),
        [(material::BEAST_BONE, BEAST_BONES_LEFT)]
    );
    assert_eq!(of_a_forgotten(true), []);
    let left = slain(|w| w.monsters.list[0].breed = MonsterBreed::CaveSpider);
    assert_eq!(left, []);
}

#[test]
fn a_demon_falls_apart_into_the_ash_of_what_it_was_made_of() {
    let mut kinds = Vec::new();
    for n in 0..60 {
        let mut ash = None;
        let left = slain(|w| {
            let m = &mut w.monsters.list[0];
            (m.breed, m.name) = (MonsterBreed::Demon, format!("Test {n}"));
            ash = w.monster_stuff(&w.monsters.list[0]).ash();
        });
        let ash = ash.expect("no demon is flesh");
        assert_eq!(left, [(ash, ASH_LEFT)]);
        if !kinds.contains(&ash) {
            kinds.push(ash);
        }
    }
    assert_eq!(kinds.len(), usize::from(material::ASHES), "{kinds:?}");
    // One that history tells of is a demon too.
    let left = slain(|w| w.people.lore.beasts[0].kind = BeastKind::Demon);
    assert!(matches!(left[..], [(m, ASH_LEFT)] if material::ash_kind(m).is_some()));
}

#[test]
fn ash_is_worth_more_than_the_best_cut_diamond() {
    let best = unit_value(material::cut_of(material::DIAMOND, material::CUTS - 1));
    for n in 0..material::ASHES {
        assert!(unit_value(material::ash_of(n)) > best);
    }
}

#[test]
fn bone_armour_is_weaker_than_iron() {
    for kind in [ItemKind::Helm, ItemKind::Mail, ItemKind::Greaves] {
        let cover = |m| match stat(kind, m, Quality::Plain) {
            Some(Effect::Cover(c)) => c,
            other => panic!("{kind:?}: {other:?}"),
        };
        let bone = cover(material::BONE);
        assert_eq!(bone, cover(material::LEATHER));
        for beast in material::BEAST_BONES {
            assert!(bone < cover(beast) && cover(beast) < cover(material::IRON_BAR));
        }
    }
    let arrow = |m| stat(ItemKind::Arrow, m, Quality::Plain);
    assert_eq!(arrow(material::BONE), arrow(material::WOOD));
}

#[test]
fn the_carpenter_works_bone_and_names_the_beast_it_is_from() {
    let mut w = hall();
    for x in 0..3 {
        citizen(&mut w, x, 1);
    }
    larder(&mut w);
    let p = at(5, 5);
    shop(&mut w, p, WorkshopKind::Carpenter);
    w.add_goods(at(8, 5), material::BONE, 30);
    w.add_goods(at(10, 5), material::WYRM_BONE, 12);
    let recipes = WorkshopKind::Carpenter.recipes();
    let bony = |m| [material::BONE, material::BEAST_BONE].contains(&m);
    let of_bone: Vec<usize> = (0..recipes.len())
        .filter(|&i| bony(recipes[i].input))
        .collect();
    assert_eq!(of_bone.len(), 10);
    for &i in &of_bone {
        w.queue_add(p, i as u8, 1);
    }
    passes(&mut w, 8);
    assert!(w.workshops[&p].queue.is_empty(), "all of them were made");
    for i in of_bone {
        let want = if recipes[i].input == material::BONE {
            material::BONE
        } else {
            material::WYRM_BONE
        };
        match recipes[i].product {
            Product::Item(kind) => assert!(
                w.items
                    .iter()
                    .any(|(_, it)| it.kind == kind && it.material == want),
                "{kind:?}"
            ),
            Product::Bulk { material, .. } => assert!(lying(&w, material) > 0),
            Product::Brew { .. } | Product::Set(_) => panic!("no such work from bone"),
        }
    }
}

#[test]
fn a_carving_is_worth_more_than_its_bone_and_can_be_sold() {
    assert!(unit_value(material::BONE_CARVING) > 2 * unit_value(material::BONE));
    assert!(unit_value(material::BEAST_CARVING) > unit_value(material::WYRM_BONE));
    let mut w = hall();
    w.add_goods(at(4, 4), material::BONE_CARVING, 3);
    w.add_goods(at(6, 4), material::BEAST_CARVING, 2);
    assert_eq!(
        w.trade_stock(),
        [(material::BONE_CARVING, 3), (material::BEAST_CARVING, 2)]
    );
}

/// Every order that takes goods, given to every bench, with a body among
/// them and nothing else to make bones from.
#[test]
fn no_order_and_no_time_makes_goods_of_a_citizen() {
    let mut w = hall();
    let who = folk(&mut w, 6);
    larder(&mut w);
    let (dead, person) = who[5];
    let grave = at(20, 5);
    w.citizens.get_mut(dead).unwrap().pos = grave;
    w.kill(dead, Death::Bled);
    w.update_mood();
    assert_eq!(w.remains()[&person].pos, grave);
    // A magma shop takes the same orders as the ordinary one.
    let kinds = WorkshopKind::ALL.into_iter().filter(|k| !k.needs_magma());
    for (i, kind) in kinds.enumerate() {
        let i = i as i32;
        let p = at(2 + 4 * (i % 9), 9 + 4 * (i / 9));
        shop(&mut w, p, kind);
        for recipe in 0..kind.recipes().len() {
            w.queue_add(p, recipe as u8, 1);
        }
    }
    let area = Area::single(grave);
    w.submit(Command::SetStockpile { area, on: true });
    w.submit(Command::MarkAnimals {
        area,
        order: Some(crate::AnimalOrder::Slaughter),
    });
    w.submit(Command::MarkGore { area, on: true });
    passes(&mut w, 2 * u64::from(CARCASS_PASSES));
    let left = &w.remains()[&person];
    assert_eq!((left.pos, left.trip), (grave, None));
    for m in [
        material::BONE,
        material::CARCASS,
        material::MEAT,
        material::HIDE,
    ] {
        assert_eq!(lying(&w, m), 0, "{m}");
    }
    assert!(!w.trade_stock().iter().any(|&(m, _)| m == material::BONE));
}

#[test]
fn bones_nobody_works_do_not_fill_the_stores() {
    let mut w = hall();
    for x in 0..6 {
        citizen(&mut w, x, 1);
    }
    larder(&mut w);
    w.set_stockpile(Area::new(at(20, 1), at(25, 2)), true);
    shop(&mut w, at(5, 5), WorkshopKind::Butcher);
    w.queue_add(at(5, 5), 0, 999);
    w.add_goods(at(10, 8), material::BONE, 300);
    w.add_goods(at(12, 8), material::WYRM_BONE, BEAST_BONES_LEFT);
    for _ in 0..12 {
        w.add_goods(at(6, 6), material::CARCASS, 20);
        passes(&mut w, 1);
    }
    let bones = lying(&w, material::BONE);
    assert!(lying(&w, material::MEAT) > 0, "the butcher worked");
    assert!(
        (BONES_KEPT..=BONES_KEPT + 40).contains(&bones),
        "{bones} bones"
    );
    let full = w.stockpile.iter().filter(|p| {
        let pile = w.piles.get(p);
        pile.is_some_and(|pile| pile.material == material::BONE)
    });
    let most = (BONES_KEPT + 40).div_ceil(u32::from(STOCKPILE_CAPACITY)) + 1;
    assert!(full.count() as u32 <= most);
    assert_eq!(
        lying(&w, material::WYRM_BONE),
        u32::from(BEAST_BONES_LEFT),
        "a beast's bones keep"
    );
}

#[test]
fn crumbled_bones_go_to_the_compost_bin() {
    let mut w = hall();
    citizen(&mut w, 1, 1);
    larder(&mut w);
    w.place_furniture(Area::single(at(5, 5)), Furniture::CompostBin);
    w.add_goods(at(8, 5), material::BONE, BONES_KEPT as u16 + 20);
    w.crumble_bones();
    assert_eq!(lying(&w, material::BONE), BONES_KEPT + 10);
    assert_eq!(w.scraps()[&at(8, 5)].amount, 10);
    passes(&mut w, 5);
    assert!(w.compost_stock().0 > 0, "fertilizer");
}
