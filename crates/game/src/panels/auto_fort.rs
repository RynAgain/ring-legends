//! The auto fort panel: a form of presets and a level row a part, then the
//! advice, the pending list and what auto did.

use super::*;
use crate::ui::{Block, Cell, Row, Tone, widgets};

const LEVEL: f32 = 56.0;
const COLUMNS: [(&str, f32); 7] = [
    ("Part", 230.0),
    ("Off", LEVEL),
    ("Advise", LEVEL),
    ("Plan", LEVEL),
    ("Auto", LEVEL),
    ("Area", 90.0),
    ("", 90.0),
];

/// Lets the table give up width in a narrow hub.
fn squeezable(table: Block) -> Block {
    let table = widgets::flex(table, &[0], 60.0);
    let table = widgets::flex(table, &[1, 2, 3, 4], 32.0);
    widgets::flex(table, &[5, 6], 50.0)
}

/// One part: its name, the level cells with the current one lit, then
/// the area buttons. Parts with fewer levels keep the area under its heading.
fn part_row(world: &World, part: sim::AutoPart) -> Row {
    let level = world.auto_level(part);
    let name = format!(
        "{} (max {}/day)",
        part.name(),
        world.auto_caps(part).per_day
    );
    let mut cells = vec![Cell::text(name)];
    for l in 0..=part.max_level() {
        let text = if l == level {
            format!("[{l}]")
        } else {
            l.to_string()
        };
        cells.push(widgets::toggle(
            &text,
            l == level,
            Action::AutoLevel(part, l),
        ));
    }
    for _ in part.max_level()..3 {
        cells.push(Cell::text(""));
    }
    cells.push(Cell::new(Some(Action::AutoSetArea(part)), "Set area"));
    if world.auto_area(part).is_some() {
        cells.push(Cell::new(Some(Action::AutoClearArea(part)), "Clear area"));
    }
    Row {
        action: None,
        cells,
        flat: None,
    }
}

/// The phase the director has the colony in, and why.
fn phase_line(world: &World) -> Block {
    let days = world.tick().saturating_sub(world.auto_phase_since()) / sim::DAY_TICKS;
    let text = format!(
        "Phase: {} ({days} days), {}. {}",
        world.auto_phase().name(),
        world.auto_phase().goal(),
        world.auto_phase_why()
    );
    Block::Line(vec![Cell::text(text)])
}

/// One room kind: where it goes, with the current Favour lit.
fn favour_line(world: &World, room: sim::RoomFor) -> Block {
    let now = world.auto_favour(room);
    let mut cells = vec![Cell::text(format!("{} favour", room.name()))];
    for favour in sim::Favour::ALL {
        let text = if favour == now {
            format!("[{}]", favour.name())
        } else {
            favour.name().to_string()
        };
        cells.push(widgets::toggle(
            &text,
            favour == now,
            Action::AutoFavour(room, favour),
        ));
    }
    Block::Line(cells)
}

/// The auto fort panel: the presets, a row a part with its level buttons
/// and area, the advice, the pending list and what auto did, newest first.
pub(crate) fn auto_fort_page(world: &World) -> Page {
    let presets: Vec<Cell> = sim::Preset::ALL
        .iter()
        .map(|&p| Cell::new(Some(Action::AutoPreset(p)), p.name()))
        .collect();
    let parts: Vec<Row> = sim::AutoPart::ALL
        .iter()
        .map(|&part| part_row(world, part))
        .collect();
    let mut body = vec![
        Block::Buttons(presets),
        phase_line(world),
        squeezable(widgets::table(&COLUMNS, parts)),
    ];
    body.extend(sim::RoomFor::ALL.map(|room| favour_line(world, room)));
    let mut blocks = widgets::frame("Auto fort (')", body);
    for a in world.auto_advice() {
        let text = format!("{}: {}", a.part.name(), a.label);
        blocks.push(Block::Line(vec![Cell::new(a.at.map(Action::Goto), text)]));
    }
    let pending = world.auto_pending();
    if !pending.is_empty() {
        blocks.push(Block::Line(vec![
            Cell::text(format!("Pending ({})", pending.len())).tone(Tone::Warn),
            widgets::button("Accept all", Action::AutoAcceptAll),
        ]));
    }
    for p in pending {
        blocks.push(Block::Line(vec![
            Cell::new(
                p.at.map(Action::Goto),
                format!("{}: {}", p.part.name(), p.label),
            ),
            widgets::button("Accept", Action::AutoAccept(p.id)),
            widgets::button("Reject", Action::AutoReject(p.id)),
        ]));
    }
    for d in world.auto_log().take(10) {
        let mut row = vec![
            Cell::new(
                d.at.map(Action::Goto),
                format!("auto: {}: {}", d.part.name().to_lowercase(), d.label),
            )
            .tone(Tone::Dim),
        ];
        if d.can_undo() {
            row.push(widgets::button("Undo", Action::AutoUndo(d.id)));
        }
        blocks.push(Block::Line(row));
    }
    Page { blocks }
}

pub(crate) fn auto_fort_rows(world: &World) -> Vec<PanelRow> {
    auto_fort_page(world).flatten()
}
