//! The trade panel: their goods and yours side by side, then the offer.

use super::*;
use crate::ui::{Block, Cell, Row, Tone, widgets};

const SIDE: f32 = 300.0;

/// A lot cell: its words and what clicking it adds; a blank when none.
fn lot(line: Option<PanelLine>) -> Cell {
    match line {
        Some((action, label)) => Cell::new(action, label),
        None => Cell::text(""),
    }
}

/// The trade screen: their goods at the left, yours at the right, each
/// with its value, then the offer and the buttons.
pub(crate) fn trade_page(world: &World) -> Page {
    let mut blocks = widgets::frame("Trade (5)", Vec::new());
    let note = |t: String| Block::Note(t, Tone::Normal);
    let Some(visit) = world.visit() else {
        blocks.push(Block::Empty("No caravan at the depot".to_string()));
        return Page { blocks };
    };
    let map = world.world_map();
    let town = &map.settlements[usize::from(visit.party.from)].name;
    blocks.push(note(format!(
        "Caravan from {town}, {} days left",
        visit.days_left
    )));
    if let Some(ask) = request_line(world, visit.party.from) {
        blocks.push(Block::Note(
            format!("{town} {}", ask.to_lowercase()),
            Tone::Warn,
        ));
    }
    let Some(broker) = world
        .holder(Post::Broker)
        .and_then(|id| world.citizens().get(id))
    else {
        blocks.push(Block::Note(
            "Appoint a broker to trade".to_string(),
            Tone::Warn,
        ));
        return Page { blocks };
    };
    blocks.push(note(format!(
        "Broker {}: presence {}, {}% off",
        hud::citizen_name(world, broker),
        broker.mind.attribute(sim::Attribute::Presence),
        world.broker_edge()
    )));
    blocks.push(Block::Line(vec![
        Cell::text("Their goods").tone(Tone::Dim).width(SIDE),
        Cell::text("Your goods").tone(Tone::Dim).width(SIDE),
    ]));
    let theirs: Vec<PanelLine> = visit
        .goods
        .iter()
        .flat_map(|&(m, n)| {
            let left = n - sim_amount(&visit.ask, m);
            lot_lines(
                world,
                Action::TradeLot(sim::TradeSide::Ask, m, true),
                m,
                u32::from(left),
                "",
            )
        })
        .collect();
    let mine: Vec<PanelLine> = world
        .trade_stock()
        .into_iter()
        .flat_map(|(m, n)| {
            let left = n.saturating_sub(u32::from(sim_amount(&visit.give, m)));
            let banned = if world.export_banned(m) {
                " (banned: fails the demand)"
            } else {
                ""
            };
            lot_lines(
                world,
                Action::TradeLot(sim::TradeSide::Give, m, true),
                m,
                left,
                banned,
            )
        })
        .collect();
    let rows: Vec<Row> = (0..theirs.len().max(mine.len()))
        .map(|i| Row {
            action: None,
            cells: vec![lot(theirs.get(i).cloned()), lot(mine.get(i).cloned())],
            flat: None,
        })
        .collect();
    blocks.push(widgets::table(&[("", SIDE), ("", SIDE)], rows));
    blocks.push(Block::Section("Offer".to_string()));
    for (side, list, word) in [
        (sim::TradeSide::Ask, &visit.ask, "Ask"),
        (sim::TradeSide::Give, &visit.give, "Give"),
    ] {
        for &(m, n) in list {
            blocks.push(Block::Line(vec![widgets::button(
                &format!("{word} {}", goods_line(world, m, u32::from(n))),
                Action::TradeLot(side, m, false),
            )]));
        }
    }
    blocks.push(note(format!(
        "You give {}, they ask {}",
        visit.give_value(),
        world.trade_price()
    )));
    let accept = match world.trade_blocked() {
        None => widgets::button("Accept", Action::TradeAccept),
        Some(why) => Cell::text(format!("Accept ({why})")).tone(Tone::Warn),
    };
    blocks.push(Block::Buttons(vec![
        accept,
        widgets::button("Clear", Action::TradeClear),
    ]));
    Page { blocks }
}

pub(crate) fn trade_rows(world: &World) -> Vec<PanelRow> {
    trade_page(world).flatten()
}

/// A side's goods to click, and under coins who struck them: the two
/// columns are too narrow for both on one line.
fn lot_lines(
    world: &World,
    action: Action,
    material: sim::MaterialId,
    units: u32,
    after: &str,
) -> Vec<PanelLine> {
    let worth = u64::from(units) * sim::unit_value(material);
    let name = render::material_name(material);
    let lot = (Some(action), format!("{name} {units} ({worth}){after}"));
    let stamp = world.coin_stamp(material).map(|s| (None, s));
    std::iter::once(lot).chain(stamp).collect()
}

/// A material, its units and what they are worth.
pub(crate) fn goods_line(world: &World, material: sim::MaterialId, units: u32) -> String {
    format!(
        "{} {units} ({})",
        render::goods_name(world, material),
        u64::from(units) * sim::unit_value(material)
    )
}

pub(crate) fn sim_amount(list: &[(sim::MaterialId, u16)], material: sim::MaterialId) -> u16 {
    list.iter()
        .find(|(m, _)| *m == material)
        .map_or(0, |&(_, n)| n)
}
