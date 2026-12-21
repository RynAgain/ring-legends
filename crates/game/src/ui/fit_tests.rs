//! Every page, tab and bar drawn at every window and UI size fits the
//! list or region it is drawn in. The width is the model in `fit`; a
//! region that scrolls (the lists) only has to fit across.

use super::fit;
use super::inspector::{self, CardTab, ShopTab};
use super::shell::{Hub, Layout};
use crate::tests::{test_view, world_sim};
use crate::*;

const WINDOWS: [(f32, f32); 3] = [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)];
const SCALES: [f32; 3] = [100.0, 125.0, 150.0];
/// What the dock is assumed to take up when the regions are laid out.
const DOCK: f32 = 140.0;

fn layouts() -> Vec<(String, Layout)> {
    let mut all = Vec::new();
    for (w, h) in WINDOWS {
        for percent in SCALES {
            let size = Vec2::new(w, h) / (percent / 100.0);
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
fn colony(n: i32) -> Sim {
    let map = Map::layered(4, 4, 1, 10, &mut sim::Rng::new(3));
    let mut sim = Sim::running(World::new(map));
    sim.world.set_migration(false);
    for i in 0..n {
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2 + i % 16 * 3, 2 + i / 16 * 3, 10),
        });
    }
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

fn card_pages(sim: &Sim, fails: &mut Vec<String>, tag: &str) {
    let mut views = Vec::new();
    let id = sim.world.citizens().iter().next().map(|(id, _)| id);
    for tab in CardTab::ALL {
        let mut view = test_view();
        view.selected = id;
        view.card_tab = tab;
        views.push((format!("card {tab:?}"), view));
    }
    let Some((&at, _)) = sim.world.workshops().iter().next() else {
        return;
    };
    for tab in ShopTab::ALL {
        let mut view = test_view();
        view.site_page = Some(hud::SitePage::Workshop(at));
        view.shop_tab = tab;
        views.push((format!("shop {tab:?}"), view));
    }
    for (name, view) in &views {
        let Some(page) = inspector::page(sim, view) else {
            continue;
        };
        for (at, layout) in layouts() {
            let lines = page.lines_in(layout.card_room());
            check(
                fails,
                &format!("{name} {tag}"),
                &at,
                &lines,
                layout.card_room(),
                false,
            );
        }
    }
}

#[test]
fn every_inspector_tab_fits_the_column_at_every_size() {
    let mut fails = Vec::new();
    for n in [30, 250] {
        let mut sim = colony(n);
        let _ = crate::tests::place_shop(&mut sim, WorkshopKind::Forge);
        card_pages(&sim, &mut fails, &format!("{n} citizens"));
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
