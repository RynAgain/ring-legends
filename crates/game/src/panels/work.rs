//! The work grid rows.

use super::*;
use crate::render::icons::Icon;
use crate::ui::{Block, Cell, Page, Row, Tone, widgets};

/// A labor on the citizen card with its priority: "Mining 1" (1 is done
/// first, 7 last), "Mining off", or "Mining (young)".
pub(crate) fn labor_label(world: &World, id: CitizenId, labor: Labors) -> Option<String> {
    let c = world.citizens().get(id)?;
    let name = LABORS.iter().find(|(l, _)| *l == labor).map_or("", |l| l.1);
    Some(if !world.allowed_labors(id).contains(labor) {
        format!("{name} (young)")
    } else if c.labors.contains(labor) {
        format!("{name} {}", c.priority(labor).level())
    } else {
        format!("{name} off")
    })
}

/// The cell text for a labor a citizen holds at `level`, or does not.
pub(crate) fn work_cell_text(on: bool, level: u8) -> String {
    if on { level.to_string() } else { "-".into() }
}

const WORK_HEADS: [&str; 11] = [
    "Min", "Hau", "Bui", "Cra", "Woo", "Hun", "Far", "Tam", "Wri", "Smi", "Med",
];

/// Wide enough for a labor's icon; its short name shows on hover.
const HEAD_WIDTH: f32 = 30.0;
/// What a labor column is squeezed to in a narrow hub.
const HEAD_LEAST: f32 = 21.0;
/// What the name column is squeezed to in a narrow hub.
const NAME_LEAST: f32 = 56.0;

/// Citizens a table runs before its heading is drawn again, so a long
/// grid keeps its labor names in view.
const HEAD_EVERY: usize = 12;

fn level_tone(on: bool, level: u8) -> Tone {
    match (on, level) {
        (false, _) => Tone::Dim,
        (true, 1) => Tone::Good,
        _ => Tone::Normal,
    }
}

fn work_row(world: &World, id: CitizenId, c: &sim::Citizen) -> Row {
    let mut cells = vec![Cell::new(
        Some(Action::SelectCitizen(id)),
        hud::citizen_name(world, c),
    )];
    for (labor, _) in LABORS {
        let on = c.labors.contains(labor);
        let level = c.priority(labor).level();
        let open = world.allowed_labors(id).contains(labor);
        let mut cell = Cell::text(work_cell_text(on, level)).tone(level_tone(on, level));
        if open {
            cell.action = Some(Action::WorkCell(id, labor));
            cell.alt = Some(Action::WorkCellLower(id, labor));
        }
        cells.push(cell);
    }
    widgets::row(cells)
}

/// The work grid: a column a labor, a row a citizen, the ones needing
/// attention first in a big colony. A click raises a priority number
/// (off, 1 to 7, off) and a right click lowers it.
pub(crate) fn work_page(world: &World, turned: bool) -> Page {
    let attention = sorts_by_attention(world.citizens().len(), turned);
    let mut cols: Vec<(&str, f32)> = vec![("Name", 130.0)];
    cols.extend(WORK_HEADS.iter().map(|&h| (h, HEAD_WIDTH)));
    let mut icons = vec![None];
    icons.extend((0..WORK_HEADS.len() as u8).map(|i| Some(Icon::Labor(i))));
    let (sort, how) = sort_cell(attention);
    let mut blocks = vec![
        Block::Header(Cell::text("Work (F6)")),
        Block::Line(vec![Cell::new(sort, how)]),
    ];
    let rows: Vec<Row> = hud::sorted_citizens(world, attention)
        .into_iter()
        .map(|(id, c)| work_row(world, id, c))
        .collect();
    for chunk in rows.chunks(HEAD_EVERY) {
        let table = widgets::with_icons(widgets::table(&cols, chunk.to_vec()), &icons);
        let table = widgets::flex(table, &[0], NAME_LEAST);
        blocks.push(widgets::flex(
            table,
            &(1..=WORK_HEADS.len()).collect::<Vec<_>>(),
            HEAD_LEAST,
        ));
    }
    Page { blocks }
}

pub(crate) fn work_rows(world: &World, turned: bool) -> Vec<PanelRow> {
    work_page(world, turned).flatten()
}

pub(crate) fn work_lines(world: &World) -> Vec<(Option<Action>, String)> {
    work_rows(world, false)
        .into_iter()
        .map(|row| row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "))
        .map(|l| (None, l))
        .collect()
}

/// A right click: a number goes to the one before, 1 goes off, off goes
/// to the lowest number.
pub(crate) fn work_cell_lower_command(
    world: &World,
    citizen: CitizenId,
    labor: Labors,
) -> Option<Command> {
    let c = world.citizens().get(citizen)?;
    if !world.allowed_labors(citizen).contains(labor) {
        return None;
    }
    if !c.labors.contains(labor) {
        return Some(Command::SetLaborPriority {
            citizen,
            labor,
            priority: Priority::LOWEST,
        });
    }
    let level = c.priority(labor).level();
    if level == Priority::HIGHEST.level() {
        return Some(Command::SetLabors {
            citizen,
            labors: c.labors.toggle(labor),
        });
    }
    Some(Command::SetLaborPriority {
        citizen,
        labor,
        priority: Priority::new(level - 1),
    })
}

/// Off goes to priority 1, a number to the next, and 7 to off.
pub(crate) fn work_cell_command(
    world: &World,
    citizen: CitizenId,
    labor: Labors,
) -> Option<Command> {
    let c = world.citizens().get(citizen)?;
    if !world.allowed_labors(citizen).contains(labor) {
        return None;
    }
    if !c.labors.contains(labor) {
        return Some(Command::SetLaborPriority {
            citizen,
            labor,
            priority: Priority::HIGHEST,
        });
    }
    let level = c.priority(labor).level();
    if level == Priority::LOWEST.level() {
        return Some(Command::SetLabors {
            citizen,
            labors: c.labors.toggle(labor),
        });
    }
    Some(Command::SetLaborPriority {
        citizen,
        labor,
        priority: Priority::new(level + 1),
    })
}
