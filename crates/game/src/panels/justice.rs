//! The justice panel and crime page rows.

use super::*;

/// Each crime, newest first, then the one picked with its evidence and
/// the verdicts open for it, each with what it does.
pub(crate) fn justice_rows(world: &World, picked: Option<u32>) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Justice (6)".to_string())]];
    let crimes = world.crimes();
    if crimes.is_empty() {
        rows.push(vec![(None, "No crimes".to_string())]);
    }
    let current = picked
        .filter(|&id| crimes.iter().any(|c| c.id == id))
        .or_else(|| crimes.last().map(|c| c.id));
    for c in crimes.iter().rev() {
        let mark = if current == Some(c.id) { "> " } else { "" };
        let who = if c.solved {
            c.culprit_name.as_str()
        } else {
            "unsolved"
        };
        rows.push(vec![(
            Some(Action::PickCrime(c.id)),
            format!(
                "{mark}Day {} {}: {who}, {}",
                c.tick / sim::DAY_TICKS + 1,
                c.kind.name(),
                crime_state(c)
            ),
        )]);
    }
    if let Some(c) = crimes.iter().find(|c| Some(c.id) == current) {
        rows.extend(crime_rows(world, c));
    }
    let mut held: Vec<_> = world
        .citizens()
        .iter()
        .filter_map(|(id, c)| c.jail.map(|j| (id, c, j)))
        .collect();
    held.sort_by_key(|(_, c, _)| c.arrived);
    for (id, c, j) in held {
        let days = j
            .until
            .saturating_sub(world.tick())
            .div_ceil(sim::DAY_TICKS);
        rows.push(vec![(
            Some(Action::SelectCitizen(id)),
            format!("Jailed: {}, {days} days left", hud::citizen_name(world, c)),
        )]);
    }
    rows
}

pub(crate) fn crime_state(c: &sim::Crime) -> String {
    match c.fate {
        Some(sim::Fate::Jailed(d)) => format!("jailed {d} days"),
        Some(sim::Fate::Exiled) => "exiled".to_string(),
        Some(sim::Fate::Pardoned) => "pardoned".to_string(),
        Some(sim::Fate::Gone) => "culprit gone".to_string(),
        None if c.solved => "awaiting your word".to_string(),
        None => "open".to_string(),
    }
}

/// Evidence and verdict buttons for one crime.
pub(crate) fn crime_rows(world: &World, c: &sim::Crime) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = Vec::new();
    if let Some(victim) = &c.victim {
        rows.push(vec![(None, format!("Victim: {victim}"))]);
    }
    rows.push(vec![(
        None,
        if c.witnesses.is_empty() {
            "Seen by no one".to_string()
        } else {
            format!("Seen by {}", c.witnesses.join(", "))
        },
    )]);
    if !c.solved {
        let line = if world.has_post(Post::Sheriff) {
            "The sheriff is investigating"
        } else {
            "Appoint a sheriff to name the culprit"
        };
        rows.push(vec![(None, line.to_string())]);
        return rows;
    }
    rows.push(vec![(None, format!("Culprit: {}", c.culprit_name))]);
    if !c.awaiting() {
        return rows;
    }
    let cells = world
        .citizens()
        .get(c.culprit)
        .map_or(0, |cit| world.free_cells(cit.pos).len());
    for days in sim::JAIL_CHOICES {
        rows.push(vec![
            (
                (cells > 0).then_some(Action::Sentence(c.id, sim::Verdict::Jail(days))),
                format!("Jail {days} days"),
            ),
            (
                None,
                format!("held in a cell, unhappy there; {cells} free cells"),
            ),
        ]);
    }
    rows.push(vec![
        (
            Some(Action::Sentence(c.id, sim::Verdict::Exile)),
            "Exile".to_string(),
        ),
        (None, "leaves the colony for good".to_string()),
    ]);
    rows.push(vec![
        (
            Some(Action::Sentence(c.id, sim::Verdict::Pardon)),
            "Pardon".to_string(),
        ),
        (None, "no punishment, the matter is closed".to_string()),
    ]);
    rows
}
