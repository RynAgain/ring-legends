//! The justice panel and crime page.

use super::*;
use crate::ui::{Block, Cell, Row, Tone, widgets};

const COLUMNS: [(&str, f32); 4] = [
    ("Day", 56.0),
    ("Crime", 150.0),
    ("Culprit", 150.0),
    ("State", 190.0),
];

/// A row a crime: the picked one lit. Read as the one old line.
fn crime_row(c: &sim::Crime, picked: bool) -> Row {
    let who = if c.solved {
        c.culprit_name.as_str()
    } else {
        "unsolved"
    };
    let day = c.tick / sim::DAY_TICKS + 1;
    let state = crime_state(c);
    let tone = if picked { Tone::Good } else { Tone::Normal };
    let mark = if picked { "> " } else { "" };
    let action = Some(Action::PickCrime(c.id));
    Row {
        action,
        cells: [
            format!("{mark}{day}"),
            c.kind.name().to_string(),
            who.to_string(),
            state.clone(),
        ]
        .into_iter()
        .map(|t| Cell::text(t).tone(tone))
        .collect(),
        flat: Some((
            action,
            format!("{mark}Day {day} {}: {who}, {state}", c.kind.name()),
        )),
    }
}

/// Each crime, newest first, then the one picked with its evidence and
/// the verdicts open for it, each with what it does.
pub(crate) fn justice_page(world: &World, picked: Option<u32>) -> Page {
    let mut blocks = widgets::frame("Justice (6)", judge_blocks(world));
    let crimes = world.crimes();
    if crimes.is_empty() {
        blocks.push(Block::Empty("No crimes".to_string()));
    }
    let current = picked
        .filter(|&id| crimes.iter().any(|c| c.id == id))
        .or_else(|| crimes.last().map(|c| c.id));
    let rows: Vec<Row> = crimes
        .iter()
        .rev()
        .map(|c| crime_row(c, current == Some(c.id)))
        .collect();
    if !rows.is_empty() {
        blocks.push(widgets::table(&COLUMNS, rows));
    }
    if let Some(c) = crimes.iter().find(|c| Some(c.id) == current) {
        blocks.extend(crime_blocks(world, c));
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
        blocks.push(Block::Line(vec![widgets::link(
            &format!(
                "Jailed: {}, {days} days left, offences: {}",
                hud::citizen_name(world, c),
                world.offences(id)
            ),
            Action::SelectCitizen(id),
        )]));
    }
    Page { blocks }
}

/// The automatic judge's switch and the jail days it gives, two to a
/// line.
fn judge_blocks(world: &World) -> Vec<Block> {
    let on = world.auto_judge();
    let mut blocks = vec![Block::Line(vec![widgets::toggle(
        &format!("Automatic judge: {}", if on { "on" } else { "off" }),
        on,
        Action::ToggleAutoJudge,
    )])];
    let days = world.jail_days();
    let mut cells = Vec::new();
    for (rung, label) in ["1st", "2nd", "3rd", "Later"].into_iter().enumerate() {
        let (rung, d) = (rung as u8, days[rung]);
        let unit = if d == 1 { "day" } else { "days" };
        cells.push(Cell::text(format!("{label}: {d} {unit}")).width(110.0));
        cells.push(Cell::new(Some(Action::JailDays(rung, d - 1)), "-"));
        cells.push(Cell::new(Some(Action::JailDays(rung, d + 1)), "+"));
        if rung % 2 == 1 {
            blocks.push(Block::Line(std::mem::take(&mut cells)));
        }
    }
    blocks
}

pub(crate) fn justice_rows(world: &World, picked: Option<u32>) -> Vec<PanelRow> {
    justice_page(world, picked).flatten()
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
#[cfg(test)]
pub(crate) fn crime_rows(world: &World, c: &sim::Crime) -> Vec<PanelRow> {
    Page {
        blocks: crime_blocks(world, c),
    }
    .flatten()
}

fn crime_blocks(world: &World, c: &sim::Crime) -> Vec<Block> {
    let note = |t: String| Block::Note(t, Tone::Normal);
    let mut blocks: Vec<Block> = Vec::new();
    if let Some(victim) = &c.victim {
        blocks.push(note(format!("Victim: {victim}")));
    }
    blocks.push(note(if c.witnesses.is_empty() {
        "Seen by no one".to_string()
    } else {
        format!("Seen by {}", c.witnesses.join(", "))
    }));
    if !c.solved {
        let line = if world.has_post(Post::Sheriff) {
            "The sheriff is investigating"
        } else {
            "Appoint a sheriff to name the culprit"
        };
        blocks.push(Block::Note(line.to_string(), Tone::Warn));
        return blocks;
    }
    let offences = match world.citizens().get(c.culprit) {
        Some(_) => format!(", offences: {}", world.offences(c.culprit)),
        None => String::new(),
    };
    blocks.push(note(format!("Culprit: {}{offences}", c.culprit_name)));
    if !c.awaiting() {
        return blocks;
    }
    let cells = world
        .citizens()
        .get(c.culprit)
        .map_or(0, |cit| world.free_cells(cit.pos).len());
    let verdict = |label: &str, action: Option<Action>, what: String| {
        Block::Line(vec![
            Cell::new(action, label),
            Cell::text(what).tone(Tone::Dim),
        ])
    };
    for days in sim::JAIL_CHOICES {
        blocks.push(verdict(
            &format!("Jail {days} days"),
            (cells > 0).then_some(Action::Sentence(c.id, sim::Verdict::Jail(days))),
            format!("held in a cell, unhappy there; {cells} free cells"),
        ));
    }
    blocks.push(verdict(
        "Exile",
        Some(Action::Sentence(c.id, sim::Verdict::Exile)),
        "leaves the colony for good".to_string(),
    ));
    blocks.push(verdict(
        "Pardon",
        Some(Action::Sentence(c.id, sim::Verdict::Pardon)),
        "no punishment, the matter is closed".to_string(),
    ));
    blocks
}
