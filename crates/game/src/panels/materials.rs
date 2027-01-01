//! The material picker: every building material in stock with its count,
//! and Any, one click to choose.

use super::*;
use crate::render::icons::Icon;
use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use sim::{MaterialId, MechKind};
use std::collections::BTreeMap;

/// What the open tool builds, for the page title.
fn tool_words(tool: Tool) -> &'static str {
    match tool {
        Tool::Build(Piece::Wall) => "walls",
        Tool::Build(Piece::Floor) => "floors",
        Tool::Replace => "replacing",
        Tool::Build(Piece::Mechanism(MechKind::Door | MechKind::Hatch)) => "doors",
        Tool::Build(_) => tool.name().trim_start_matches("Build: "),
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

/// The picker as a page: one list, or one for each part of a piece of two.
pub(crate) fn page(world: &World, view: &View) -> Page {
    let parts = view::parts(view.tool);
    let picks = view.picks_for(view.tool);
    let mut blocks: Vec<Block> = Vec::new();
    if parts.len() > 1 {
        for (i, part) in parts.iter().enumerate() {
            blocks.push(list(
                world,
                &crate::names::part_text(part),
                part.materials,
                picks.for_part(part),
                Action::PartAny(i as u8),
            ));
        }
    } else {
        blocks.push(list(
            world,
            "",
            parts
                .first()
                .map_or(&sim::BUILD_MATERIALS[..], |p| p.materials),
            picks.iter().next(),
            Action::SetMaterial(None),
        ));
    }
    blocks.push(Block::Buttons(vec![widgets::button("Close", Action::Back)]));
    Page {
        blocks: widgets::frame(&format!("Material for {}", tool_words(view.tool)), blocks),
    }
}

/// Any, then what is in stock of the `classes` one part takes.
fn list(
    world: &World,
    head: &str,
    classes: &[MaterialId],
    chosen: Option<MaterialId>,
    any: Action,
) -> Block {
    let mark = |on: bool| if on { " (chosen)" } else { "" };
    let mut rows = vec![Row {
        action: Some(any),
        cells: vec![
            Cell::text(format!("Any{}", mark(chosen.is_none()))),
            Cell::text("nearest").tone(Tone::Dim),
        ],
        flat: Some((Some(any), format!("Any{}", mark(chosen.is_none())))),
    }];
    let stock = in_stock(world, chosen)
        .into_iter()
        .filter(|&(m, _)| classes.contains(&sim::material::class(m)));
    for (m, n) in stock {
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
    widgets::table(&[(head, 220.0), ("", 90.0)], rows)
}
