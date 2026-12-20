//! The Housing panel: the rules in order and how to change them, the moves
//! the rules would make, and the citizens held out of housing. Everything
//! is a click.

use sim::{CitizenId, Command, Housing, HousingRule, MoveWhy, World};

use crate::ui::{Block, Cell, Page, widgets};
use crate::{Action, LABORS, PanelRow};

/// One click in the Housing panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Click {
    /// Moves the rule at this place one up.
    Up(usize),
    Drop(usize),
    Add(HousingRule),
    Accept(CitizenId),
    AcceptAll,
    Dismiss(CitizenId),
    DismissAll,
    /// Lets a citizen held out of housing back in.
    LetIn(CitizenId),
}

fn rule_name(world: &World, rule: HousingRule) -> String {
    match rule {
        HousingRule::Labor(l) => {
            let name = LABORS
                .iter()
                .find(|&&(x, _)| x == l)
                .map_or("", |&(_, n)| n);
            format!("Labor: {name}")
        }
        HousingRule::Role(r) => {
            let name = world.roles().get(&r).map_or("gone", |r| r.name.as_str());
            format!("Role: {name}")
        }
        HousingRule::Seniority => "Earliest arrivals".to_string(),
        HousingRule::Family => "Family together".to_string(),
        HousingRule::NearWork => "Near work".to_string(),
        HousingRule::NearDistrict => "Near district".to_string(),
    }
}

fn why_name(why: MoveWhy) -> &'static str {
    match why {
        MoveWhy::Family => "family",
        MoveWhy::NearWork => "near work",
        MoveWhy::District => "district",
    }
}

/// The order a click makes, if it makes one.
pub fn command(world: &World, click: Click) -> Option<Command> {
    let edited = |rules: Vec<HousingRule>| {
        Some(Command::SetHousing {
            housing: Housing { rules },
        })
    };
    let mut rules = world.housing().rules.clone();
    match click {
        Click::Up(i) if i > 0 && i < rules.len() => {
            rules.swap(i, i - 1);
            edited(rules)
        }
        Click::Drop(i) if i < rules.len() => {
            rules.remove(i);
            edited(rules)
        }
        Click::Add(rule) if !rules.contains(&rule) => {
            rules.push(rule);
            edited(rules)
        }
        Click::Accept(citizen) => Some(Command::AcceptHousingMoves {
            citizens: vec![citizen],
        }),
        Click::AcceptAll => Some(Command::AcceptHousingMoves {
            citizens: Vec::new(),
        }),
        Click::Dismiss(citizen) => Some(Command::DismissHousingMoves {
            citizens: vec![citizen],
        }),
        Click::DismissAll => Some(Command::DismissHousingMoves {
            citizens: Vec::new(),
        }),
        Click::LetIn(citizen) => Some(Command::SetNoHousing {
            citizens: vec![citizen],
            flag: false,
        }),
        _ => None,
    }
}

/// Rules, then what can be added, the listed moves, and who is held out.
pub fn page(world: &World) -> Page {
    let mut blocks = vec![Block::Header(Cell::text("Housing (;)"))];
    let rules = &world.housing().rules;
    let ordered = rules
        .iter()
        .enumerate()
        .map(|(i, &rule)| {
            let mut cells = vec![Cell::text(format!("{}. {}", i + 1, rule_name(world, rule)))];
            if i > 0 {
                cells.push(widgets::button("Up", Action::Housing(Click::Up(i))));
            }
            cells.push(widgets::button("Drop", Action::Housing(Click::Drop(i))));
            widgets::row(cells)
        })
        .collect();
    blocks.push(widgets::table(
        &[("", 260.0), ("", 50.0), ("", 60.0)],
        ordered,
    ));
    let mut addable: Vec<HousingRule> = vec![
        HousingRule::Seniority,
        HousingRule::Family,
        HousingRule::NearWork,
        HousingRule::NearDistrict,
    ];
    addable.extend(LABORS.iter().map(|&(l, _)| HousingRule::Labor(l)));
    addable.extend(world.roles().keys().map(|&r| HousingRule::Role(r)));
    addable.retain(|r| !rules.contains(r));
    for group in addable.chunks(3) {
        blocks.push(Block::Buttons(
            group
                .iter()
                .map(|&r| {
                    widgets::button(
                        &format!("Add {}", rule_name(world, r)),
                        Action::Housing(Click::Add(r)),
                    )
                })
                .collect(),
        ));
    }
    blocks.extend(move_blocks(world));
    let held = world
        .citizens()
        .iter()
        .filter(|(_, c)| c.no_housing)
        .map(|(id, c)| {
            widgets::row(vec![
                Cell::text(format!("{}: held out", crate::hud::citizen_name(world, c))),
                widgets::button("Let in", Action::Housing(Click::LetIn(id))),
            ])
        })
        .collect();
    blocks.push(widgets::table(&[("", 300.0), ("", 70.0)], held));
    Page { blocks }
}

fn move_blocks(world: &World) -> Vec<Block> {
    let moves = world.housing_moves();
    if moves.is_empty() {
        return Vec::new();
    }
    let mut blocks = vec![Block::Line(vec![
        Cell::text(format!("Moves ({})", moves.len())),
        widgets::button("Accept all", Action::Housing(Click::AcceptAll)),
        widgets::button("Dismiss all", Action::Housing(Click::DismissAll)),
    ])];
    let listed = moves
        .iter()
        .filter_map(|mv| {
            let c = world.citizens().get(mv.citizen)?;
            let from = world.zones().get(mv.from)?;
            let to = world.zones().get(mv.to)?;
            let (a, b) = (from.area.min(), to.area.min());
            Some(widgets::row(vec![
                Cell::new(
                    Some(Action::Goto(b)),
                    format!(
                        "{}: room {},{} to room {},{} ({})",
                        crate::hud::citizen_name(world, c),
                        a.x,
                        a.y,
                        b.x,
                        b.y,
                        why_name(mv.why)
                    ),
                ),
                widgets::button("Accept", Action::Housing(Click::Accept(mv.citizen))),
                widgets::button("Dismiss", Action::Housing(Click::Dismiss(mv.citizen))),
            ]))
        })
        .collect();
    blocks.push(widgets::table(
        &[("", 300.0), ("", 70.0), ("", 70.0)],
        listed,
    ));
    blocks
}

pub fn rows(world: &World) -> Vec<PanelRow> {
    page(world).flatten()
}
