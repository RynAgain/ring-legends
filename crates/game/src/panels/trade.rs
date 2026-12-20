//! The trade panel rows.

use super::*;

/// The trade screen: their goods at the left, yours at the right, each
/// with its value, then the offer and the buttons.
pub(crate) fn trade_rows(world: &World) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Trade (5)".to_string())]];
    let Some(visit) = world.visit() else {
        rows.push(vec![(None, "No caravan at the depot".to_string())]);
        return rows;
    };
    let map = world.world_map();
    let town = &map.settlements[usize::from(visit.party.from)].name;
    rows.push(vec![(
        None,
        format!("Caravan from {town}, {} days left", visit.days_left),
    )]);
    if let Some(ask) = request_line(world, visit.party.from) {
        rows.push(vec![(None, format!("{town} {}", ask.to_lowercase()))]);
    }
    let Some(broker) = world
        .holder(Post::Broker)
        .and_then(|id| world.citizens().get(id))
    else {
        rows.push(vec![(None, "Appoint a broker to trade".to_string())]);
        return rows;
    };
    rows.push(vec![(
        None,
        format!(
            "Broker {}: presence {}, {}% off",
            hud::citizen_name(world, broker),
            broker.mind.attribute(sim::Attribute::Presence),
            world.broker_edge()
        ),
    )]);
    rows.push(vec![
        (None, "Their goods".to_string()),
        (None, "Your goods".to_string()),
    ]);
    let theirs: Vec<PanelLine> = visit
        .goods
        .iter()
        .map(|&(m, n)| {
            let left = n - sim_amount(&visit.ask, m);
            (
                Some(Action::TradeLot(sim::TradeSide::Ask, m, true)),
                goods_line(m, u32::from(left)),
            )
        })
        .collect();
    let mine: Vec<PanelLine> = world
        .trade_stock()
        .into_iter()
        .map(|(m, n)| {
            let left = n.saturating_sub(u32::from(sim_amount(&visit.give, m)));
            (
                Some(Action::TradeLot(sim::TradeSide::Give, m, true)),
                if world.export_banned(m) {
                    format!("{} (banned: fails the demand)", goods_line(m, left))
                } else {
                    goods_line(m, left)
                },
            )
        })
        .collect();
    for i in 0..theirs.len().max(mine.len()) {
        let blank = || (None, String::new());
        rows.push(vec![
            theirs.get(i).cloned().unwrap_or_else(blank),
            mine.get(i).cloned().unwrap_or_else(blank),
        ]);
    }
    rows.push(vec![(None, "Offer".to_string())]);
    for (side, list, word) in [
        (sim::TradeSide::Ask, &visit.ask, "Ask"),
        (sim::TradeSide::Give, &visit.give, "Give"),
    ] {
        for &(m, n) in list {
            rows.push(vec![(
                Some(Action::TradeLot(side, m, false)),
                format!("{word} {}", goods_line(m, u32::from(n))),
            )]);
        }
    }
    rows.push(vec![(
        None,
        format!(
            "You give {}, they ask {}",
            visit.give_value(),
            world.trade_price()
        ),
    )]);
    let accept = match world.trade_blocked() {
        None => (Some(Action::TradeAccept), "Accept".to_string()),
        Some(why) => (None, format!("Accept ({why})")),
    };
    rows.push(vec![
        accept,
        (Some(Action::TradeClear), "Clear".to_string()),
    ]);
    rows
}

/// A material, its units and what they are worth.
pub(crate) fn goods_line(material: sim::MaterialId, units: u32) -> String {
    format!(
        "{} {units} ({})",
        render::material_name(material),
        u64::from(units) * sim::unit_value(material)
    )
}

pub(crate) fn sim_amount(list: &[(sim::MaterialId, u16)], material: sim::MaterialId) -> u16 {
    list.iter()
        .find(|(m, _)| *m == material)
        .map_or(0, |&(_, n)| n)
}
