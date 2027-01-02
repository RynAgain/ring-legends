//! Every page, tab and bar drawn at every window and UI size fits the
//! list or region it is drawn in. The width is the model in `fit`; a
//! region that scrolls (the lists) only has to fit across.

use super::inspector::{self, CardTab, ShopTab};
use super::shell::{Hub, Layout};
use super::{fit, float};
use crate::tests::{test_view, world_sim};
use crate::*;

const WINDOWS: [(f32, f32); 3] = [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)];
const SCALES: [f32; 3] = [100.0, 125.0, 150.0];
/// What the dock is assumed to take up when the regions are laid out.
const DOCK: f32 = 140.0;

pub(super) fn layouts() -> Vec<(String, Layout)> {
    let mut all = Vec::new();
    for (w, h) in WINDOWS {
        for percent in SCALES {
            let window = Vec2::new(w, h);
            let size = window / super::screen::play_scale(window, percent / 100.0);
            all.push((
                format!("{w}x{h} at {percent}%"),
                Layout::compute(size, 44.0, DOCK),
            ));
        }
    }
    all
}

/// The same colony the real map would hold: `n` citizens and a pile of
/// every counted good.
pub(super) fn colony(n: i32) -> Sim {
    let map = Map::layered(4, 4, 1, 10, &mut sim::Rng::new(3));
    let mut sim = Sim::running(World::new(map));
    sim.world.set_migration(false);
    for i in 0..n {
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2 + i % 16 * 3, 2 + i / 16 * 3, 10),
        });
    }
    sim.world.submit(Command::AddSquad);
    sim.world.submit(Command::SetLoadout {
        squad: 0,
        slot: sim::Slot::Hand,
        want: sim::Want::BestForFoe,
    });
    for (_, goods) in crate::panels::stock::LEDGER {
        for (_, materials) in goods.iter() {
            for &material in materials.iter() {
                sim.world.submit(Command::AddGoods {
                    at: Pos::new(8, 11, 10),
                    material,
                    amount: 65_000,
                });
            }
        }
    }
    sim.world.apply_pending();
    sim
}

#[test]
fn the_material_page_fits_with_every_material_in_stock() {
    use sim::WorkshopKind::{Carpenter, Forge, Stonecutter};
    let sim = colony(1);
    let shop = |kind| Piece::Furniture(Furniture::Workshop(kind));
    let mut fails = Vec::new();
    for piece in [
        Piece::Wall,
        shop(Carpenter),
        shop(Stonecutter),
        shop(Forge),
        Piece::Mechanism(sim::MechKind::Floodgate),
    ] {
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(piece)));
        assert_eq!(view.panel, Some(Panel::Materials));
        let page = panels::side_page(&sim, &view);
        for (at, layout) in layouts() {
            let lines = page.lines_in(layout.hub_room());
            check(
                &mut fails,
                &format!("material {piece:?}"),
                &at,
                &lines,
                layout.hub_room(),
                false,
            );
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

/// Panels that are a hub tab, then Settings.
fn panels() -> Vec<Panel> {
    let mut all: Vec<Panel> = Hub::ALL.iter().flat_map(|h| h.tabs().to_vec()).collect();
    all.push(Panel::Settings);
    all
}

fn check(
    fails: &mut Vec<String>,
    what: &str,
    at: &str,
    lines: &[ui::Line],
    room: f32,
    reading: bool,
) {
    let need = fit::lines_least(lines, reading);
    if need > room + 0.01 {
        let worst = lines
            .iter()
            .enumerate()
            .max_by(|a, b| {
                fit::line_least(a.1, a.0 == 0, reading).total_cmp(&fit::line_least(
                    b.1,
                    b.0 == 0,
                    reading,
                ))
            })
            .map(|(_, l)| {
                l.cells
                    .iter()
                    .map(|c| c.label.clone())
                    .collect::<Vec<_>>()
                    .join("|")
            })
            .unwrap_or_default();
        fails.push(format!(
            "{what} @ {at}: needs {need:.0} of {room:.0} ({worst:.60})"
        ));
    }
}

fn hub_pages(sim: &Sim, fails: &mut Vec<String>, tag: &str) {
    let mut views = Vec::new();
    for panel in panels() {
        let mut view = test_view();
        view.panel = Some(panel);
        views.push((format!("{panel:?}"), view));
        if panel == Panel::Settings {
            let mut keys = test_view();
            keys.panel = Some(panel);
            keys.keys_page = true;
            views.push(("Keys".to_string(), keys));
        }
    }
    for kind in [sim::ZoneKind::Bedroom, sim::ZoneKind::Office] {
        let mut view = test_view();
        view.panel = Some(Panel::Assign);
        view.pending = Some(stamps::Pending {
            kind,
            commands: Vec::new(),
        });
        views.push((format!("Assign {kind:?}"), view));
    }
    let mut picked = test_view();
    picked.panel = Some(Panel::Debug);
    picked.selected = sim.world.citizens().iter().next().map(|c| c.0);
    picked.act(Action::Cheat(Cheat::Jump(sim::YEAR_TICKS)));
    views.push(("Debug with a citizen".to_string(), picked));
    let mut menu = test_view();
    menu.panel = Some(Panel::StampPick);
    for n in 0..40 {
        let name = format!("Captured {n}: the long hall beside the eastern stair");
        let text = format!("stamp {name}\nlevel 0\nmmm\n");
        menu.stamps.push(sim::Stamp::from_text(&text).unwrap());
    }
    menu.stamp = menu.stamps.len() - 1;
    views.push(("Stamp menu".to_string(), menu));
    for (name, view) in &views {
        let page = panels::side_page(sim, view);
        let reading = view.panel == Some(Panel::History);
        for (at, layout) in layouts() {
            let lines = page.lines_in(layout.hub_room());
            check(
                fails,
                &format!("hub {name} {tag}"),
                &at,
                &lines,
                layout.hub_room(),
                reading,
            );
        }
    }
}

#[test]
fn every_hub_page_fits_the_hub_at_every_size() {
    let mut fails = Vec::new();
    for n in [30, 250] {
        hub_pages(&colony(n), &mut fails, &format!("{n} citizens"));
    }
    hub_pages(&world_sim(), &mut fails, "world");
    fails.sort();
    fails.dedup();
    assert!(
        fails.is_empty(),
        "{} overflow:\n{}",
        fails.len(),
        fails.join("\n")
    );
}

/// Every site page a colony can hold, built the way a player gets them:
/// a workshop, each mechanism, the power pieces and one of each zone.
fn site_pages(sim: &mut Sim) -> Vec<(String, hud::SitePage)> {
    use hud::SitePage;
    let mut pages = Vec::new();
    let start = sim.world.citizens().iter().next().unwrap().1.pos;
    for (i, furniture) in [
        Furniture::Axle,
        Furniture::Gear,
        Furniture::WaterWheel,
        Furniture::Windmill,
        Furniture::Motor,
        Furniture::Pump,
        Furniture::Cistern,
        Furniture::Belt(2),
    ]
    .into_iter()
    .enumerate()
    {
        let at = start.offset(-3 + i as i32 % 7, 3 + i as i32 / 7, 0);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture,
        });
        sim.world.apply_pending();
        if sim.world.furniture().get(&at) == Some(&furniture) {
            pages.push((format!("{furniture:?}"), SitePage::Power(at)));
        }
    }
    for _ in 0..12 {
        sim.world.step();
    }
    let shop = crate::tests::place_shop(sim, WorkshopKind::Forge);
    pages.push(("Workshop".to_string(), SitePage::Workshop(shop)));
    let mut taken = vec![shop];
    for kind in [
        MechKind::Lever,
        MechKind::Piston,
        MechKind::Floodgate,
        MechKind::Grate,
        MechKind::Door,
        MechKind::Trap,
        MechKind::CageTrap,
        MechKind::StockpileSensor,
        MechKind::PressurePlate,
    ] {
        let at = crate::tests::place_mech_wide(sim, kind, &taken);
        taken.push(at);
        let page = match kind {
            MechKind::Piston => SitePage::Piston(at),
            MechKind::Floodgate | MechKind::Grate | MechKind::Door => SitePage::Gate(at),
            k if k.is_trap() => SitePage::Sink(at),
            _ => SitePage::Lever(at),
        };
        pages.push((format!("{kind:?}"), page));
    }
    let (sx, sy, _) = sim.world.map().size();
    for (i, kind) in [ZoneKind::Bedroom, ZoneKind::Library, ZoneKind::Warehouse]
        .into_iter()
        .enumerate()
    {
        let min = Pos::new(sx / 2 + 6 + 4 * i as i32, sy / 2 + 6, 10);
        let mut view = test_view();
        view.act(Action::Pick(Tool::Zone(Some(kind))));
        if let Some(command) = view.command(Area::new(min, min.offset(1, 1, 0))) {
            sim.world.submit(command);
            sim.world.apply_pending();
        }
        sim.world.submit(Command::SetStockpile {
            area: Area::single(min),
            on: true,
        });
        sim.world.apply_pending();
        if kind == ZoneKind::Library {
            stock_library(sim, min);
        }
        if let Some((id, _)) = sim.world.zone_at(min) {
            pages.push((
                format!("{kind:?}"),
                match kind {
                    ZoneKind::Bedroom => SitePage::Bedroom(id),
                    ZoneKind::Library => SitePage::Library(id),
                    _ => SitePage::Warehouse(id),
                },
            ));
        }
    }
    let who: Vec<_> = sim
        .world
        .citizens()
        .iter()
        .map(|(id, _)| id)
        .take(3)
        .collect();
    let room = Pos::new(sx / 2 + 6, sy / 2 + 6, 10);
    if let Some((zone, _)) = sim.world.zone_at(room) {
        for &citizen in &who {
            sim.world.submit(Command::AssignBedroom {
                zone,
                citizen: Some(citizen),
            });
        }
        sim.world.apply_pending();
    }
    for &id in &who {
        sim.world.own_for_tests(
            id,
            &[
                material::BONE_CARVING,
                material::BEAST_CARVING,
                material::SILVER_COINS,
            ],
        );
    }
    for (x, piece) in [Furniture::Chest, Furniture::Wardrobe]
        .into_iter()
        .enumerate()
    {
        let at = room.offset(x as i32, 1, 0);
        sim.world.put_made_for_tests(at, piece, material::STEEL_BAR);
        assert!(!sim.world.piece_owners(at).is_empty());
        pages.push((format!("{piece:?}"), SitePage::Chest(at)));
    }
    let store = Pos::new(sx / 2 + 6, sy / 2 + 10, 10);
    sim.world.submit(Command::SetStockpile {
        area: Area::new(store, store.offset(2, 0, 0)),
        on: true,
    });
    sim.world.apply_pending();
    if sim.world.stockpile().contains(&store) {
        pages.push(("Store".to_string(), SitePage::Store(store)));
    }
    let pit = store.offset(0, 2, 0);
    sim.world.submit(Command::SetZone {
        area: Area::single(pit),
        zone: Some(ZoneKind::BurialPit),
    });
    sim.world.apply_pending();
    let people = sim.world.people();
    let others: Vec<_> = (0..people.len() as sim::PersonId)
        .filter(|&p| people.get(p).alive() && !matches!(people.get(p).home, sim::Home::Colony))
        .take(sim::PIT_HOLDS + 3)
        .collect();
    for (i, &who) in others.iter().enumerate() {
        if i < sim::PIT_HOLDS {
            sim.world.bury_stranger_for_tests(who, pit);
        } else {
            sim.world
                .put_stranger_for_tests(who, pit.offset(1, 0, 0), i % 2 == 0);
        }
    }
    let (zone, _) = sim.world.zone_at(pit).expect("the pit");
    pages.push(("Pit".to_string(), SitePage::Zone(zone)));
    pages.push(("Bodies".to_string(), SitePage::Bodies(pit.offset(1, 0, 0))));
    pages.push(("Book".to_string(), SitePage::Book(0)));
    pages.push((
        "Beast".to_string(),
        SitePage::Beast(crate::beastlore::Great::Lore(0), None),
    ));
    pages
}

/// More books than a page shows, some with long names.
fn stock_library(sim: &mut Sim, at: Pos) {
    let ids: Vec<_> = sim.world.citizens().iter().map(|(id, _)| id).collect();
    for citizen in ids {
        let post = sim::Post::Librarian;
        if sim.world.holder(post).is_none() {
            sim.world.submit(Command::Appoint { post, citizen });
            sim.world.apply_pending();
        }
    }
    for i in 0..40 {
        let title = ["Songs", "A Short Account of the Long Winter at Hollow Ford"];
        sim.world.write_book(
            at,
            title[i % 2].to_string(),
            None,
            sim::Medium::Codex,
            [sim::Folk::Men, sim::Folk::Orc][i / 2 % 2],
            vec![sim::Knowledge::Lore(0)],
        );
    }
}

/// Every drawn view of the inspector: each citizen tab, each tab of a
/// placed workshop and every other site page that has anything to show.
/// Returns how many it drew, so a fixture that stopped placing things
/// cannot let the test pass on nothing.
fn card_pages(sim: &mut Sim, fails: &mut Vec<String>, tag: &str) -> Vec<String> {
    let mut views = Vec::new();
    let id = sim.world.citizens().iter().next().map(|(id, _)| id);
    for tab in CardTab::ALL {
        let mut view = test_view();
        view.selected = id;
        view.card_tab = tab;
        views.push((format!("card {tab:?}"), view));
    }
    let pages = site_pages(sim);
    assert!(
        !sim.world.workshops().is_empty(),
        "the fixture holds no workshop"
    );
    for (name, page) in pages {
        let tabs: &[ShopTab] = match page {
            hud::SitePage::Workshop(_) => &ShopTab::ALL,
            _ => &[ShopTab::Setup],
        };
        for &tab in tabs {
            let mut view = test_view();
            view.site_page = Some(page);
            view.store_at = page.zone().and_then(|id| {
                let area = sim.world.zones().get(id)?.area;
                let mut store = sim.world.stockpile().iter().copied();
                store.find(|&p| area.contains(p))
            });
            view.shop_tab = tab;
            views.push((format!("{name} {tab:?}"), view));
        }
    }
    let mut drawn = Vec::new();
    for (name, view) in &views {
        let site = view.site_page.is_some();
        let page = if site {
            float::page(sim, view).map(|(_, blocks)| super::Page { blocks })
        } else {
            inspector::page(sim, view)
        };
        let Some(page) = page else {
            continue;
        };
        drawn.push(name.clone());
        for (at, layout) in layouts() {
            let room = if site {
                float::room(&layout)
            } else {
                layout.card_room()
            };
            let lines = page.lines_in(room);
            check(fails, &format!("{name} {tag}"), &at, &lines, room, false);
        }
    }
    drawn
}

#[test]
fn every_inspector_tab_fits_the_column_at_every_size() {
    let mut fails = Vec::new();
    for n in [30, 250] {
        let mut sim = colony(n);
        let drawn = card_pages(&mut sim, &mut fails, &format!("{n} citizens"));
        for tab in CardTab::ALL {
            let name = format!("card {tab:?}");
            assert!(drawn.contains(&name), "{name} was not drawn: {drawn:?}");
        }
        for tab in ShopTab::ALL {
            let name = format!("Workshop {tab:?}");
            assert!(drawn.contains(&name), "{name} was not drawn: {drawn:?}");
        }
        for want in [
            "Lever",
            "Piston",
            "Floodgate",
            "Trap",
            "Gear",
            "Pump",
            "Warehouse",
            "Store",
        ] {
            assert!(
                drawn.iter().any(|d| d.starts_with(want)),
                "no {want} page was drawn: {drawn:?}"
            );
        }
    }
    fails.sort();
    fails.dedup();
    assert!(
        fails.is_empty(),
        "{} overflow:\n{}",
        fails.len(),
        fails.join("\n")
    );
}

#[test]
fn the_page_of_a_mourned_grave_fits_at_every_size() {
    let sim = crate::fps::mourning_shots::hall();
    let mut fails = Vec::new();
    for &grave in sim.world.graves().keys() {
        let mut view = test_view();
        view.site_page = Some(hud::SitePage::Grave(grave));
        let (_, blocks) = float::page(&sim, &view).expect("a page");
        let page = super::Page { blocks };
        for (size, layout) in layouts() {
            let room = float::room(&layout);
            let lines = page.lines_in(room);
            check(&mut fails, "grave", &size, &lines, room, false);
        }
    }
    assert!(fails.is_empty(), "{fails:?}");
}

#[test]
fn the_gear_tab_fits_with_the_longest_jewellery_at_every_size() {
    use sim::{ItemKind, Quality, material};
    let mut sim = colony(30);
    let (id, c) = sim.world.citizens().iter().next().expect("one");
    let at = c.pos;
    let gem = material::cut_of(material::AMETHYST, 1);
    for n in 0..8 {
        let kind = [ItemKind::PlainAmulet, ItemKind::PlainRing][n % 2];
        let item = sim.world.lay_item_for_tests(kind, material::SYLUVEL, at);
        sim.world.set_gem_for_tests(item, gem, Quality::Masterwork);
        if n == 0 {
            sim.world
                .submit(sim::Command::WearJewel { citizen: id, item });
            sim.world.apply_pending();
        }
    }
    let mut view = test_view();
    view.selected = Some(id);
    view.card_tab = CardTab::Gear;
    let page = inspector::page(&sim, &view).expect("a card");
    let mut fails = Vec::new();
    for (size, layout) in layouts() {
        let room = layout.card_room();
        let lines = page.lines_in(room);
        check(&mut fails, "gear", &size, &lines, room, false);
    }
    assert!(
        fails.is_empty(),
        "{}",
        fails.join(
            "
"
        )
    );
}

#[test]
fn every_workshop_fits_with_large_counts_at_every_size() {
    let mut fails = Vec::new();
    for kind in WorkshopKind::ALL {
        let mut sim = colony(3);
        let at = crate::tests::place_shop(&mut sim, kind);
        for tab in ShopTab::ALL {
            let mut view = test_view();
            view.site_page = Some(hud::SitePage::Workshop(at));
            view.shop_tab = tab;
            let (_, blocks) = float::page(&sim, &view).expect("a workshop page");
            let page = super::Page { blocks };
            for (size, layout) in layouts() {
                let room = float::room(&layout);
                let name = format!("{kind:?} {tab:?}");
                check(&mut fails, &name, &size, &page.lines_in(room), room, false);
            }
        }
    }
    fails.sort();
    fails.dedup();
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}
