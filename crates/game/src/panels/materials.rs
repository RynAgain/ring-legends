//! The material picker: every building material in stock with its count,
//! and Any, one click to choose.

use super::*;
use crate::render::icons::Icon;
use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use sim::MaterialId;
use std::collections::BTreeMap;

/// What the open tool builds, for the page title.
fn tool_words(tool: Tool) -> &'static str {
    match tool {
        Tool::Build(Piece::Wall) => "walls",
        Tool::Build(Piece::Floor) => "floors",
        Tool::Replace => "replacing",
        Tool::Build(_) => "doors",
        _ => "stamps",
    }
}

/// Every specific building material in stock, in class order, with how
/// much of it lies about. The one chosen stays listed when none is left.
pub(crate) fn in_stock(world: &World, chosen: Option<MaterialId>) -> Vec<(MaterialId, u32)> {
    let mut found: BTreeMap<MaterialId, u32> = BTreeMap::new();
    for pile in world.piles().values() {
        if sim::BUILD_MATERIALS.contains(&sim::material::class(pile.material)) {
            *found.entry(pile.material).or_default() += u32::from(pile.amount);
        }
    }
    if let Some(m) = chosen {
        found.entry(m).or_default();
    }
    let order = |m: MaterialId| {
        let class = sim::material::class(m);
        sim::BUILD_MATERIALS.iter().position(|&b| b == class)
    };
    let mut list: Vec<_> = found
        .into_iter()
        .filter(|&(m, _)| order(m).is_some())
        .collect();
    list.sort_by_key(|&(m, _)| (order(m), m));
    list
}

/// The picker as a page.
pub(crate) fn page(world: &World, view: &View) -> Page {
    let chosen = view.material_for(view.tool);
    let mark = |on: bool| if on { " (chosen)" } else { "" };
    let mut rows = vec![Row {
        action: Some(Action::SetMaterial(None)),
        cells: vec![
            Cell::text(format!("Any{}", mark(chosen.is_none()))),
            Cell::text("nearest").tone(Tone::Dim),
        ],
        flat: Some((
            Some(Action::SetMaterial(None)),
            format!("Any{}", mark(chosen.is_none())),
        )),
    }];
    for (m, n) in in_stock(world, chosen) {
        let n = world.counted(n);
        let name = format!("{}{}", render::material_name(m), mark(chosen == Some(m)));
        rows.push(Row {
            action: Some(Action::SetMaterial(Some(m))),
            flat: Some((Some(Action::SetMaterial(Some(m))), format!("{name} {n}"))),
            cells: vec![
                Cell::text(name).icon(Icon::Goods(m)),
                Cell::text(n.to_string()).tone(if n == 0 { Tone::Dim } else { Tone::Normal }),
            ],
        });
    }
    let blocks: Vec<Block> = vec![
        widgets::table(&[("", 220.0), ("", 90.0)], rows),
        Block::Buttons(vec![widgets::button("Close", Action::Back)]),
    ];
    Page {
        blocks: widgets::frame(&format!("Material for {}", tool_words(view.tool)), blocks),
    }
}
