//! The auto fort panel rows.

use super::*;

/// The auto fort panel: the presets, a row a part with its level buttons
/// and area, the advice, the pending list and what auto did, newest first.
pub(crate) fn auto_fort_rows(world: &World) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Auto fort (')".to_string())]];
    rows.push(
        sim::Preset::ALL
            .iter()
            .map(|&p| (Some(Action::AutoPreset(p)), p.name().to_string()))
            .collect(),
    );
    for part in sim::AutoPart::ALL {
        let level = world.auto_level(part);
        let mut row: PanelRow = vec![(
            None,
            format!(
                "{} (max {}/day)",
                part.name(),
                world.auto_caps(part).per_day
            ),
        )];
        for l in 0..=part.max_level() {
            let text = if l == level {
                format!("[{l}]")
            } else {
                l.to_string()
            };
            row.push((Some(Action::AutoLevel(part, l)), text));
        }
        row.push((Some(Action::AutoSetArea(part)), "Set area".to_string()));
        if world.auto_area(part).is_some() {
            row.push((Some(Action::AutoClearArea(part)), "Clear area".to_string()));
        }
        rows.push(row);
    }
    for a in world.auto_advice() {
        let text = format!("{}: {}", a.part.name(), a.label);
        rows.push(vec![(a.at.map(Action::Goto), text)]);
    }
    let pending = world.auto_pending();
    if !pending.is_empty() {
        rows.push(vec![
            (None, format!("Pending ({})", pending.len())),
            (Some(Action::AutoAcceptAll), "Accept all".to_string()),
        ]);
    }
    for p in pending {
        rows.push(vec![
            (
                p.at.map(Action::Goto),
                format!("{}: {}", p.part.name(), p.label),
            ),
            (Some(Action::AutoAccept(p.id)), "Accept".to_string()),
            (Some(Action::AutoReject(p.id)), "Reject".to_string()),
        ]);
    }
    for d in world.auto_log().take(10) {
        let mut row = vec![(
            d.at.map(Action::Goto),
            format!("auto: {}: {}", d.part.name().to_lowercase(), d.label),
        )];
        if d.can_undo() {
            row.push((Some(Action::AutoUndo(d.id)), "Undo".to_string()));
        }
        rows.push(row);
    }
    rows
}
