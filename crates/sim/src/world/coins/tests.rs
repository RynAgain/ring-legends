use super::super::testkit::{self, Z};
use super::*;
use crate::{
    Area, Command, Event, Furniture, ItemKind, Party, Pos, Post, Product, Purpose, TradeSide,
    WorkshopKind, ZoneKind,
};

const COINS: [(MaterialId, MaterialId); 4] = [
    (m::COPPER_BAR, m::COPPER_COINS),
    (m::SILVER, m::SILVER_COINS),
    (m::GOLD, m::GOLD_COINS),
    (m::SYLUVEL, m::SYLUVEL_COINS),
];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn store(w: &mut World, x: i32, kind: Option<ZoneKind>) -> Pos {
    let p = at(x, 8);
    w.set_stockpile(Area::single(p), true);
    w.set_zone(Area::single(p), kind);
    p
}

fn forge(w: &mut World) -> Pos {
    let p = at(10, 5);
    let piece = Furniture::Workshop(WorkshopKind::Forge);
    w.furniture.insert(p, piece);
    w.add_workshop(p, piece);
    w.name_fort("Kelmor");
    p
}

fn recipe(coins: MaterialId) -> u8 {
    let makes = |p| matches!(p, Product::Bulk { material, .. } if material == coins);
    let recipes = WorkshopKind::Forge.recipes();
    recipes
        .iter()
        .position(|r| makes(r.product))
        .expect("struck") as u8
}

fn coins_of(w: &World) -> Vec<(MaterialId, u16)> {
    let piles = w.piles.values().filter(|p| m::is_coins(p.material));
    piles.map(|p| (p.material, p.amount)).collect()
}

/// Steps until the fort has `n` coins in piles nobody carries from.
fn until_struck(w: &mut World, n: u16) {
    for _ in 0..4000 {
        if coins_of(w).iter().map(|c| c.1).sum::<u16>() >= n {
            return;
        }
        w.step();
    }
    panic!("no coins were struck");
}

#[test]
fn a_bar_of_each_metal_is_struck_and_bears_the_forts_name_and_year() {
    for (bar, coins) in COINS {
        let mut w = testkit::hall();
        let bench = forge(&mut w);
        testkit::citizen(&mut w, 9, 5);
        w.queue_add(bench, recipe(coins), 2);
        for (i, (other, _)) in COINS.into_iter().enumerate() {
            w.drop_goods(at(2 + i as i32, 3), other, 3);
        }
        until_struck(&mut w, 2);
        let struck = coins_of(&w);
        assert!(struck.iter().all(|c| m::class(c.0) == coins), "{struck:?}");
        let year = w.people.year;
        assert_eq!(w.mint_of(struck[0].0), Some(Mint::Fort(year)));
        assert_eq!(w.coin_stamp(struck[0].0), Some(format!("Kelmor, {year}")));
        for (other, _) in COINS {
            let left = if other == bar { 1 } else { 3 };
            assert_eq!(w.stock(other), left, "{other}");
        }
    }
}

#[test]
fn an_order_waits_for_its_own_metal() {
    let mut w = testkit::hall();
    let bench = forge(&mut w);
    testkit::citizen(&mut w, 9, 5);
    w.queue_add(bench, recipe(m::GOLD_COINS), 1);
    w.drop_goods(at(3, 3), m::SILVER, 3);
    for _ in 0..600 {
        w.step();
    }
    assert!(coins_of(&w).is_empty());
    assert_eq!(w.stock(m::SILVER), 3);
    w.drop_goods(at(5, 3), m::GOLD, 1);
    until_struck(&mut w, 1);
}

#[test]
fn the_coin_recipes_stand_behind_all_but_later_furniture() {
    let recipes = WorkshopKind::Forge.recipes();
    let mut last: Vec<Product> = recipes.iter().map(|r| r.product).collect();
    use ItemKind::{Box, Chest, Statue, Wardrobe};
    let later = [Box, Statue, Chest, Wardrobe].map(Product::Item);
    while last.last().is_some_and(|p| later.contains(p)) {
        last.pop();
    }
    let last = last.split_off(last.len() - 4);
    let want = COINS.map(|(_, material)| Product::Bulk { material, makes: 1 });
    assert_eq!(last, want);
    for (_, coins) in COINS {
        let i = usize::from(recipe(coins));
        assert!(WorkshopKind::Forge.base_recipes().contains(&i));
    }
}

#[test]
fn every_year_has_its_own_stamp_and_pile() {
    let mut w = testkit::hall();
    w.people.year = 251;
    let old = w.strike(m::SILVER_COINS);
    assert_eq!(w.strike(m::SILVER_COINS), old);
    assert_eq!(w.strike(old), old, "struck once");
    assert_eq!(m::coin_stamp(w.strike(m::GOLD_COINS)), m::coin_stamp(old));
    w.people.year = 252;
    let new = w.strike(m::SILVER_COINS);
    assert_ne!(old, new);
    assert_eq!(w.coin_stamp(old).as_deref(), Some("251"));
    w.name_fort("Kelmor");
    assert_eq!(w.coin_stamp(old).as_deref(), Some("Kelmor, 251"));
    assert_eq!(w.coin_stamp(new).as_deref(), Some("Kelmor, 252"));
    assert_eq!(w.coin_stamp(m::SILVER), None);
    assert_eq!(w.coin_stamp(m::SILVER_COINS), None);
    assert!(w.add_goods(at(3, 3), old, 2));
    assert!(!w.add_goods(at(3, 3), new, 2), "two years on one tile");
}

/// The point of coins: a tile of them beats a tile of bars, and of the
/// plain things a smith makes from the bar.
#[test]
fn a_tile_of_coins_holds_more_than_a_tile_of_bars_or_plain_items() {
    use crate::world::wealth::item_value;
    use crate::{ITEMS_PER_TILE, ItemKind, Quality, STOCKPILE_CAPACITY};
    for (bar, coins) in COINS {
        let tile = u64::from(STOCKPILE_CAPACITY);
        let of_coins = tile * unit_value(coins);
        assert_eq!(
            of_coins * 100,
            tile * unit_value(bar) * crate::COIN_PERCENT,
            "{bar}"
        );
        assert!(of_coins >= tile * unit_value(bar) * 3 / 2);
        for kind in [ItemKind::Pick, ItemKind::MagicRing, ItemKind::Amulet] {
            let plain = item_value(bar, Quality::Plain) * ITEMS_PER_TILE as u64;
            assert!(of_coins > plain, "{kind:?}");
        }
    }
}

#[test]
fn coins_count_as_wealth_on_one_line_for_each_metal() {
    use crate::WealthSource;
    let mut w = testkit::hall();
    let before = w.wealth();
    for (year, x) in [(251, 3), (252, 4)] {
        w.people.year = year;
        let coins = w.strike(m::SILVER_COINS);
        w.add_goods(at(x, 3), coins, 5);
    }
    let worth = 10 * unit_value(m::SILVER_COINS);
    assert_eq!(w.wealth(), before + worth);
    let line = (WealthSource::Goods(m::SILVER_COINS), worth);
    assert!(w.wealth_sources().contains(&line));
}

/// A pile of plain silver coins at (4, 3) and the hauler to store it.
fn hauled(kinds: &[(i32, Option<ZoneKind>)]) -> (World, Vec<Pos>) {
    let mut w = testkit::hall();
    let stores = kinds.iter().map(|&(x, k)| store(&mut w, x, k)).collect();
    testkit::citizen(&mut w, 3, 3);
    let coins = w.strike(m::SILVER_COINS);
    w.add_goods(at(4, 3), coins, 6);
    (w, stores)
}

fn steps(w: &mut World, n: u32) {
    for _ in 0..n {
        w.step();
    }
}

fn amount(w: &World, p: Pos) -> u16 {
    w.piles.get(&p).map_or(0, |p| p.amount)
}

#[test]
fn coins_go_to_the_vault_first_and_elsewhere_without_one() {
    let (mut w, at) = hauled(&[(5, None), (25, Some(ZoneKind::Vault))]);
    steps(&mut w, 600);
    assert_eq!((amount(&w, at[0]), amount(&w, at[1])), (0, 6));

    let (mut w, at) = hauled(&[(5, None), (25, Some(ZoneKind::Office))]);
    steps(&mut w, 600);
    assert_eq!((amount(&w, at[0]), amount(&w, at[1])), (6, 0), "no vault");

    let (mut w, at) = hauled(&[(5, None), (25, Some(ZoneKind::Vault))]);
    w.add_goods(at[1], m::GOLD, 40);
    steps(&mut w, 600);
    assert_eq!(amount(&w, at[0]), 6, "the vault is full");
}

#[test]
fn coins_stored_before_the_vault_was_built_move_into_it() {
    let (mut w, at) = hauled(&[(5, None), (25, None)]);
    steps(&mut w, 600);
    assert_eq!(amount(&w, at[0]), 6);
    w.set_zone(Area::single(at[1]), Some(ZoneKind::Vault));
    steps(&mut w, 600);
    assert_eq!((amount(&w, at[0]), amount(&w, at[1])), (0, 6));
}

#[test]
fn a_thief_of_the_fort_takes_coins_but_not_out_of_a_vault() {
    for (zone, left) in [(None, 5), (Some(ZoneKind::Vault), 6)] {
        let mut w = testkit::hall();
        let p = store(&mut w, 12, zone);
        let coins = w.strike(m::SILVER_COINS);
        w.add_goods(p, coins, 6);
        let thief = testkit::citizen(&mut w, 11, 8);
        w.steal(thief);
        assert_eq!(amount(&w, p), left);
    }
}

/// A caravan from `from` at the depot, with a broker to deal with it.
fn caravan(w: &mut World, from: SettlementId) {
    let home = w.people.living()[0];
    let (cid, pos) = w.citizens.iter().map(|(i, c)| (i, c.pos)).next().unwrap();
    let party = Party {
        id: 0,
        purpose: Purpose::Raid,
        members: vec![home],
        from,
        route: Vec::new(),
        leg: 0,
        days_left: 0,
        homeward: false,
        bound_for: None,
        treaty: None,
        agreed: None,
    };
    w.begin_visit(&party, pos);
    w.appoint(Post::Broker, cid);
}

#[test]
fn towns_bring_their_own_coins_within_the_loads_worth() {
    let mut w = testkit::hostile_colony(0, 3);
    let towns = w.world_map().settlements.clone();
    let (mut silver, mut copper) = (0, 0);
    for (i, t) in towns.iter().enumerate() {
        caravan(&mut w, i as SettlementId);
        let goods = w.visit().unwrap().goods.clone();
        let biome = w.world_map.biome(t.x, t.y);
        let mut before = biome.map_or_else(
            || crate::world::CARAVAN_LOAD.to_vec(),
            crate::world::trade::biome_goods,
        );
        before.push((m::SILKCAP_SEED, 10));
        assert!(goods_value(&goods) <= goods_value(&before), "{}", t.name);
        assert!(goods.contains(&(m::SILKCAP_SEED, 10)));
        let coins: Vec<_> = goods.iter().filter(|g| m::is_coins(g.0)).collect();
        if t.kind != SettlementKind::Town {
            assert!(coins.is_empty(), "{:?}", t.kind);
            continue;
        }
        assert_eq!(coins.len(), 1, "{}", t.name);
        assert_eq!(w.coin_stamp(coins[0].0), Some(t.name.clone()));
        match m::class(coins[0].0) {
            m::SILVER_COINS => silver += 1,
            m::COPPER_COINS => copper += 1,
            other => panic!("{other}"),
        }
    }
    assert!(silver > 0 && copper > 0, "{silver} and {copper}");
}

#[test]
fn coins_are_bartered_by_value_both_ways_and_keep_their_stamp() {
    let mut w = testkit::hostile_colony(0, 3);
    let towns = &w.world_map().settlements;
    let town = towns.iter().position(|t| t.kind == SettlementKind::Town);
    let town = town.unwrap() as SettlementId;
    let name = towns[usize::from(town)].name.clone();
    caravan(&mut w, town);
    let is_coins = |g: &&(MaterialId, u16)| m::is_coins(g.0);
    let theirs = w.visit().unwrap().goods.iter().find(is_coins).unwrap().0;
    let ours = w.strike(m::GOLD_COINS);
    let spot = w.visit().unwrap().depot.offset(1, 1, 0);
    w.add_goods(spot, ours, 3);
    for (side, material) in [(TradeSide::Ask, theirs), (TradeSide::Give, ours)] {
        w.trade_lot(side, material, true);
    }
    let visit = w.visit().unwrap();
    assert_eq!(visit.give_value(), 3 * unit_value(m::GOLD_COINS));
    assert!(visit.ask_value() > 0);
    w.trade_accept();
    assert!(matches!(w.events().last(), Some(Event::Traded { .. })));
    let held = coins_of(&w);
    assert_eq!(held.len(), 1);
    assert_eq!(w.coin_stamp(held[0].0), Some(name));
}

#[test]
fn the_auto_fort_strikes_no_coins() {
    let mut w = testkit::hall();
    forge(&mut w);
    for i in 0..5 {
        testkit::citizen(&mut w, 1 + i, 1);
    }
    for (i, (bar, _)) in COINS.into_iter().enumerate() {
        w.drop_goods(at(14 + i as i32, 3), bar, 30);
    }
    let coins = COINS.map(|(_, c)| recipe(c));
    use crate::AutoPart;
    use crate::world::autofort::PartCfg;
    let plans =
        crate::world::autoplan_ops::plan_production(&w, &PartCfg::new(AutoPart::Production));
    let orders: Vec<Command> = plans.into_iter().flat_map(|p| p.commands).collect();
    assert!(!orders.is_empty(), "it uses the forge");
    for c in orders {
        if let Command::KeepSet { recipe, .. } | Command::QueueAdd { recipe, .. } = c {
            assert!(!coins.contains(&recipe));
        }
    }
}

#[test]
fn worlds_from_before_coins_load_unchanged() {
    let mut w = testkit::hostile_colony(0, 3);
    steps(&mut w, 20);
    w.belongings.clear();
    // Older saves have no list of rings.
    w.people.rings.clear();
    // Books in older worlds stay plain.
    w.book_state.graded = false;
    // Nobody in older saves has a winter set.
    let everyone: Vec<_> = w.citizens.iter().map(|(cid, _)| cid).collect();
    for cid in everyone {
        w.citizens.get_mut(cid).expect("there").sets = Default::default();
    }
    for version in [89, 90, 91] {
        let old = World::load_bytes(&w.save_bytes_as(version)).expect("loads");
        assert_eq!(old.state_hash(), w.state_hash(), "version {version}");
        assert!(old.coinage.mints.is_empty() && old.coinage.fort.is_empty());
        assert_eq!(old.save_bytes(), w.save_bytes());
    }
}

#[test]
fn a_save_keeps_the_forts_name_and_the_stamps() {
    let mut w = testkit::hall();
    w.name_fort("Kelmor");
    let coins = w.strike(m::SILVER_COINS);
    w.add_goods(at(3, 3), coins, 5);
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.coin_stamp(coins), w.coin_stamp(coins));
}
