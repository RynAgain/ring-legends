//! The work grid rows.

use super::*;

/// A labor toggle on the citizen card: "[x] Mining", "[ ] Mining", or
/// "Mining (too young)".
pub(crate) fn labor_label(world: &World, id: CitizenId, labor: Labors) -> Option<String> {
    let c = world.citizens().get(id)?;
    let name = LABORS.iter().find(|(l, _)| *l == labor).map_or("", |l| l.1);
    Some(if !world.allowed_labors(id).contains(labor) {
        format!("{name} (young)")
    } else if c.labors.contains(labor) {
        format!("[x] {name}")
    } else {
        format!("[ ] {name}")
    })
}

/// The cell text for a labor a citizen holds at `level`, or does not.
pub(crate) fn work_cell_text(on: bool, level: u8) -> String {
    if on { level.to_string() } else { "-".into() }
}

pub(crate) const WORK_HEADS: [&str; 11] = [
    "Min", "Hau", "Bui", "Cra", "Woo", "Hun", "Far", "Tam", "Wri", "Smi", "Med",
];

/// Header, then a row for each citizen with name and a priority per labor.
pub(crate) fn work_rows(world: &World, attention: bool) -> Vec<PanelRow> {
    let mut head: PanelRow = vec![(None, "Work (F6)".to_string())];
    head.extend(WORK_HEADS.iter().map(|h| (None, h.to_string())));
    let mut rows = vec![head, vec![sort_cell(attention)]];
    for (id, c) in hud::sorted_citizens(world, attention) {
        let mut row: PanelRow =
            vec![(Some(Action::SelectCitizen(id)), hud::citizen_name(world, c))];
        for (labor, _) in LABORS {
            let text = work_cell_text(c.labors.contains(labor), c.priority(labor).level());
            let open = world.allowed_labors(id).contains(labor);
            row.push((open.then_some(Action::WorkCell(id, labor)), text));
        }
        rows.push(row);
    }
    rows
}

pub(crate) fn work_lines(world: &World) -> Vec<(Option<Action>, String)> {
    work_rows(world, false)
        .into_iter()
        .map(|row| row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "))
        .map(|l| (None, l))
        .collect()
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
