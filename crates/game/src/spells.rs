//! The Spells panel: each citizen with the gift, their strain, and the
//! spells they know, each a Cast button showing its cost and risk, or why
//! it cannot be cast now.

use sim::{CitizenId, Command, SpellId, World};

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

pub fn rows(world: &World) -> Vec<PanelRow> {
    let charge = world.charge();
    let mut rows: Vec<PanelRow> = vec![vec![(
        None,
        format!("Spells, charge {}/{}", charge.now, charge.size),
    )]];
    for (cid, c) in world.citizens().iter() {
        if !world.has_aptitude(cid) {
            continue;
        }
        rows.push(vec![(
            None,
            format!(
                "{}: arcane {}, strain {}/{}",
                hud::citizen_name(world, c),
                c.skills.arcane(),
                c.strain.level,
                sim::MAX_STRAIN
            ),
        )]);
        for spell in c.spells.list() {
            let name = spell_name(spell);
            let school = hud::SCHOOL_NAMES[usize::from(spell.school().0)];
            let blocks = world.spell_blocks(cid, spell);
            let row = if blocks.is_empty() {
                vec![
                    (
                        Some(Action::Spells(Click::Cast(cid, spell))),
                        format!("Cast {name}"),
                    ),
                    (None, format!("{school}: {}", cost_words(world, cid, spell))),
                ]
            } else {
                let why: Vec<String> = blocks.iter().map(|&b| hud::block_words(b)).collect();
                vec![(None, format!("{name} ({school}): {}", why.join(", ")))]
            };
            rows.push(row);
        }
        if c.spells.list().is_empty() {
            rows.push(vec![(None, "Knows no spells".to_string())]);
        }
    }
    rows
}
