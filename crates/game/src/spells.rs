//! The Spells panel: each citizen with the gift, their strain, and the
//! spells they know, each a Cast button showing its cost and risk, or why
//! it cannot be cast now.

use sim::{CitizenId, Command, SpellId, World};

use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use crate::{Action, PanelRow, hud};

/// One click in the Spells panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Click {
    Cast(CitizenId, SpellId),
}

pub const SPELL_NAMES: [&str; sim::SPELL_COUNT] = [
    "Warm Hands",
    "Cauterize",
    "Forge Sense",
    "Quench",
    "Cinderstrike",
    "Delve",
    "Knit Bone",
    "Stone Sense",
    "Mason's Hand",
    "Tremor",
    "Bind Wounds",
    "Mend",
    "Warding",
    "Cleanse",
    "Soothe",
    "Wither",
    "Rotbite",
    "Gnaw",
    "Blight",
    "Pall",
];

pub fn spell_name(spell: SpellId) -> &'static str {
    SPELL_NAMES[usize::from(spell.0)]
}

pub fn command(click: Click) -> Option<Command> {
    match click {
        Click::Cast(citizen, spell) => Some(Command::Cast { citizen, spell }),
    }
}

/// What a cast costs and risks, shown before it is ordered.
pub fn cost_words(world: &World, cid: CitizenId, spell: SpellId) -> String {
    let def = spell.def();
    let after = world
        .strain_of(cid)
        .saturating_add(def.strain)
        .min(sim::MAX_STRAIN);
    let taint = match def.effect {
        sim::SpellEffect::Raise { taint, .. } => taint,
        _ => 0,
    };
    let own = world.cast_corruption(def.school, taint, after);
    let mut text = format!(
        "charge {}, strain +{}, injury risk {}%",
        def.charge,
        def.strain,
        sim::injury_percent(after)
    );
    if own > 0 {
        text.push_str(&format!(", corruption +{own} to you and the land"));
    }
    if def.school == sim::WARDINGS {
        text.push_str(&format!(
            ", eases corruption {} within {} tiles, lifts curses in {} casts",
            sim::WARD_EASE,
            sim::WARD_REACH,
            sim::LIFT_CASTS
        ));
    }
    if let sim::SpellEffect::Raise { radius, .. } = def.effect {
        text.push_str(&format!(", raises the nearest grave within {radius} tiles"));
    }
    text
}

pub fn page(world: &World) -> Page {
    let charge = world.charge();
    let mut blocks = vec![Block::Header(Cell::text(format!(
        "Spells, charge {}/{}",
        charge.now, charge.size
    )))];
    for (cid, c) in world.citizens().iter() {
        if !world.has_aptitude(cid) {
            continue;
        }
        blocks.push(Block::Section(format!(
            "{}: arcane {}, strain {}/{}",
            hud::citizen_name(world, c),
            c.skills.arcane(),
            c.strain.level,
            sim::MAX_STRAIN
        )));
        let known: Vec<Row> = c
            .spells
            .list()
            .into_iter()
            .map(|spell| spell_row(world, cid, spell))
            .collect();
        if known.is_empty() {
            blocks.push(Block::Empty("Knows no spells".to_string()));
        } else {
            blocks.push(widgets::table(&[("", 140.0), ("", 330.0)], known));
        }
    }
    Page { blocks }
}

fn spell_row(world: &World, cid: CitizenId, spell: SpellId) -> Row {
    let name = spell_name(spell);
    let school = hud::SCHOOL_NAMES[usize::from(spell.school().0)];
    let blocks = world.spell_blocks(cid, spell);
    if blocks.is_empty() {
        return widgets::row(vec![
            widgets::button(
                &format!("Cast {name}"),
                Action::Spells(Click::Cast(cid, spell)),
            ),
            Cell::text(format!("{school}: {}", cost_words(world, cid, spell))).tone(Tone::Dim),
        ]);
    }
    let why: Vec<String> = blocks.iter().map(|&b| hud::block_words(b)).collect();
    widgets::row(vec![
        Cell::text(format!("{name} ({school}): {}", why.join(", "))).tone(Tone::Dim),
    ])
}

pub fn rows(world: &World) -> Vec<PanelRow> {
    page(world).flatten()
}
