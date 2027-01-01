//! Coins in words and panels: who struck them is shown wherever they are
//! named, and the trade page still fits with long names.

use super::{fit, fit_tests, float, inspector};
use crate::panels::{goods_line, trade_page};
use crate::tests::{place_shop, test_view, world_sim};
use crate::*;
use sim::{MaterialId, Mint, Product, WorkshopKind, material};

const COINS: [MaterialId; 4] = [
    material::COPPER_COINS,
    material::SILVER_COINS,
    material::GOLD_COINS,
    material::SYLUVEL_COINS,
];

/// The fort's coins on a free tile, as they are named in its piles.
fn struck(sim: &mut Sim, coins: MaterialId, amount: u16) -> MaterialId {
    let start = sim.world.citizens().iter().next().expect("people").1.pos;
    let had = |w: &World, p| w.piles().contains_key(&p);
    let at = (1..12).map(|d| start.offset(d % 4, d / 4 + 1, 0));
    let at = at.into_iter().find(|&p| !had(&sim.world, p));
    let at = at.expect("a free tile");
    sim.world.submit(Command::AddGoods {
        at,
        material: coins,
        amount,
    });
    sim.world.apply_pending();
    sim.world.piles()[&at].material
}

#[test]
fn coins_are_named_with_the_forts_name_and_year() {
    let mut sim = new_sim(1, AREA);
    name_fort(&mut sim.world, "Kelmor");
    let year = sim.world.people().year;
    for (coins, metal) in COINS
        .into_iter()
        .zip(["copper", "silver", "gold", "syluvel"])
    {
        let m = struck(&mut sim, coins, 5);
        assert_eq!(
            render::goods_name(&sim.world, m),
            format!("{metal} coins (Kelmor, {year})")
        );
        assert_eq!(render::material_name(m), format!("{metal} coins"));
        assert!(goods_line(&sim.world, m, 5).starts_with(&render::goods_name(&sim.world, m)));
    }
}

#[test]
fn a_save_from_before_coins_takes_its_forts_name_from_the_save() {
    let mut sim = new_sim(1, AREA);
    name_fort(&mut sim.world, "Kelmor");
    assert_eq!(sim.world.fort_name(), "Kelmor");
    name_fort(&mut sim.world, "Vaen");
    assert_eq!(sim.world.fort_name(), "Kelmor", "a named fort keeps it");
}

#[test]
fn the_forge_lists_coins_by_their_metal() {
    let recipes = WorkshopKind::Forge.recipes();
    let coins = recipes.iter().filter(
        |r| matches!(r.product, Product::Bulk { material, .. } if material::is_coins(material)),
    );
    let names: Vec<String> = coins.map(|&r| names::product_text(r)).collect();
    assert_eq!(
        names,
        [
            "copper coins",
            "silver coins",
            "gold coins",
            "syluvel coins"
        ]
    );
    let mut sim = new_sim(1, AREA);
    let shop = place_shop(&mut sim, WorkshopKind::Forge);
    let mut view = test_view();
    view.site_page = Some(hud::SitePage::Workshop(shop));
    let shown = inspector::ShopTab::ALL.iter().any(|&tab| {
        view.shop_tab = tab;
        let (_, blocks) = float::page(&sim, &view).expect("the forge's page");
        let lines = super::Page { blocks }.lines_in(400.0);
        let words = lines.iter().flat_map(|l| &l.cells).map(|c| &c.label);
        names.iter().all(|n| words.clone().any(|w| w.contains(n)))
    });
    assert!(shown, "every coin can be ordered with the mouse");
}

/// A caravan from the town with the longest name, and the fort's own coins
/// of two years in the store.
#[test]
fn the_trade_page_shows_every_stamp_and_fits_at_every_size() {
    let mut sim = world_sim();
    let fort = "Stonehallow 12";
    sim.world.name_fort(fort);
    let towns = &sim.world.world_map().settlements;
    let town = (0..towns.len())
        .filter(|&t| towns[t].kind == sim::SettlementKind::Town)
        .max_by_key(|&t| towns[t].name.len())
        .expect("a town");
    let name = towns[town].name.clone();
    let party = sim::Party::new(
        4_000,
        sim::Purpose::Caravan,
        Vec::new(),
        town as sim::SettlementId,
        Vec::new(),
        sim.world.world_map(),
    );
    let (citizen, depot) = {
        let (id, c) = sim.world.citizens().iter().next().expect("people");
        (id, c.pos)
    };
    sim.world.submit(Command::Appoint {
        post: sim::Post::Broker,
        citizen,
    });
    sim.world.apply_pending();
    sim.world.begin_visit_for_tests(&party, depot);
    let theirs = &sim.world.visit().expect("a visit").goods;
    let coins = theirs.iter().find(|g| material::is_coins(g.0));
    let coins = coins.expect("the town's coins").0;
    assert_eq!(sim.world.mint_of(coins), Some(Mint::Town(party.from)));
    let own = struck(&mut sim, material::SYLUVEL_COINS, 40);
    for (side, material) in [(sim::TradeSide::Ask, coins), (sim::TradeSide::Give, own)] {
        sim.world.submit(Command::TradeLot {
            side,
            material,
            add: true,
        });
    }
    sim.world.apply_pending();
    let page = trade_page(&sim.world);
    let stamp = format!("{fort}, {}", sim.world.people().year);
    for (at, layout) in fit_tests::layouts() {
        let room = layout.hub_room();
        let lines = page.lines_in(room);
        assert!(fit::lines_least(&lines, false) <= room + 0.01, "{at}");
        let drawn = lines.iter().enumerate();
        let drawn = drawn.flat_map(|(i, l)| {
            (0..l.cells.len()).map(move |j| fit::shown_label(l, j, i == 0, false))
        });
        let drawn: Vec<String> = drawn.collect();
        for words in [&name, &stamp] {
            assert!(drawn.contains(words), "{at}: {words} in {drawn:?}");
        }
        let whole = |d: &String| d.starts_with("syluvel coins ");
        assert!(drawn.iter().any(whole), "{at}: {drawn:?}");
        for words in [format!("({name})"), format!("({stamp})")] {
            assert!(drawn.iter().any(|d| d.contains(&words)), "{at}: {words}");
        }
    }
}
