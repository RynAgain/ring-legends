//! The Housing panel: the rules in order and how to change them, the moves
//! the rules would make, and the citizens held out of housing. Everything
//! is a click.

use sim::{CitizenId, Command, Housing, HousingRule, MoveWhy, World};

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
pub fn rows(world: &World) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Housing (;)".to_string())]];
    let rules = &world.housing().rules;
    for (i, &rule) in rules.iter().enumerate() {
        let mut row: PanelRow = vec![(None, format!("{}. {}", i + 1, rule_name(world, rule)))];
        if i > 0 {
            row.push((Some(Action::Housing(Click::Up(i))), "Up".to_string()));
        }
        row.push((Some(Action::Housing(Click::Drop(i))), "Drop".to_string()));
        rows.push(row);
    }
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
        rows.push(
            group
                .iter()
                .map(|&r| {
                    (
                        Some(Action::Housing(Click::Add(r))),
                        format!("Add {}", rule_name(world, r)),
                    )
                })
                .collect(),
        );
    }
    let moves = world.housing_moves();
    if !moves.is_empty() {
        rows.push(vec![
            (None, format!("Moves ({})", moves.len())),
            (
                Some(Action::Housing(Click::AcceptAll)),
                "Accept all".to_string(),
            ),
            (
                Some(Action::Housing(Click::DismissAll)),
                "Dismiss all".to_string(),
            ),
        ]);
    }
    for mv in moves {
        let (Some(c), Some(from), Some(to)) = (
            world.citizens().get(mv.citizen),
            world.zones().get(mv.from),
            world.zones().get(mv.to),
        ) else {
            continue;
        };
        let (a, b) = (from.area.min(), to.area.min());
        rows.push(vec![
            (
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
            (
                Some(Action::Housing(Click::Accept(mv.citizen))),
                "Accept".to_string(),
            ),
            (
                Some(Action::Housing(Click::Dismiss(mv.citizen))),
                "Dismiss".to_string(),
            ),
        ]);
    }
    for (id, c) in world.citizens().iter().filter(|(_, c)| c.no_housing) {
        rows.push(vec![
            (
                None,
                format!("{}: held out", crate::hud::citizen_name(world, c)),
            ),
            (
                Some(Action::Housing(Click::LetIn(id))),
                "Let in".to_string(),
            ),
        ]);
    }
    rows
}
