//! The missions panel: pick a squad, a kind and a town, then send the
//! squad. Squads away are listed below with how far they have got.
//! Everything is a click.

use sim::{Command, MissionKind, SettlementId, World};

use crate::{Action, PanelRow};

/// Towns the panel lists, nearest first.
const TOWNS_SHOWN: usize = 14;

/// What is picked for the next mission.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Draft {
    pub squad: Option<usize>,
    pub town: Option<SettlementId>,
    pub kind: MissionKind,
}

impl Default for Draft {
    fn default() -> Draft {
        Draft {
            squad: None,
            town: None,
            kind: MissionKind::Raid,
        }
    }
}

/// One click in the missions panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Squad(usize),
    Town(SettlementId),
    Kind(MissionKind),
    Send,
}

impl Draft {
    pub fn pick(&mut self, pick: Pick) {
        match pick {
            Pick::Squad(i) => self.squad = Some(i),
            Pick::Town(t) => self.town = Some(t),
            Pick::Kind(k) => self.kind = k,
            Pick::Send => {}
        }
    }

    pub fn is_picked(&self, pick: Pick) -> bool {
        match pick {
            Pick::Squad(i) => self.squad == Some(i),
            Pick::Town(t) => self.town == Some(t),
            Pick::Kind(k) => self.kind == k,
            Pick::Send => false,
        }
    }

    /// The squad the panel shows: the one picked, else the first.
    fn squad(&self, world: &World) -> Option<usize> {
        self.squad
            .filter(|&i| i < world.squads().len())
            .or_else(|| (!world.squads().is_empty()).then_some(0))
    }

    /// The town the panel shows: the one picked, else the nearest.
    fn town(&self, world: &World) -> Option<SettlementId> {
        self.town.or_else(|| near_towns(world).first().copied())
    }
}

/// The order a click makes, if it makes one.
pub fn command(world: &World, draft: &Draft, pick: Pick) -> Option<Command> {
    if pick != Pick::Send {
        return None;
    }
    let (squad, town) = (draft.squad(world)?, draft.town(world)?);
    world
        .mission_blocked(squad, town, draft.kind)
        .is_none()
        .then_some(Command::SendMission {
            squad: squad as u32,
            town,
            kind: draft.kind,
        })
}

/// Towns the colony can reach, nearest first.
fn near_towns(world: &World) -> Vec<SettlementId> {
    let map = world.world_map();
    let mut towns: Vec<(u32, SettlementId)> = (0..map.settlements.len() as SettlementId)
        .filter_map(|t| Some((map.days_away[usize::from(t)]?, t)))
        .collect();
    towns.sort();
    towns
        .into_iter()
        .take(TOWNS_SHOWN)
        .map(|(_, t)| t)
        .collect()
}

fn mark(on: bool) -> &'static str {
    if on { "> " } else { "" }
}

/// Squads, kinds, towns and the send button, then the squads away.
pub fn rows(world: &World, draft: &Draft) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Missions (8)".to_string())]];
    let (squad, town) = (draft.squad(world), draft.town(world));
    for (i, s) in world.squads().iter().enumerate() {
        rows.push(vec![(
            Some(Action::Mission(Pick::Squad(i))),
            format!(
                "{}{}: {} members",
                mark(squad == Some(i)),
                s.name,
                s.members.len()
            ),
        )]);
    }
    for kind in MissionKind::ALL {
        rows.push(vec![(
            Some(Action::Mission(Pick::Kind(kind))),
            format!("{}{}", mark(draft.kind == kind), kind.name()),
        )]);
    }
    let map = world.world_map();
    for t in near_towns(world) {
        let s = &map.settlements[usize::from(t)];
        let days = map.days_away[usize::from(t)].unwrap_or(0);
        rows.push(vec![(
            Some(Action::Mission(Pick::Town(t))),
            format!(
                "{}{}, {}: {days} days",
                mark(town == Some(t)),
                s.name,
                map.factions[usize::from(s.faction)].name
            ),
        )]);
    }
    let blocked = match (squad, town) {
        (Some(squad), Some(town)) => world.mission_blocked(squad, town, draft.kind),
        (None, _) => Some("No squad"),
        (_, None) => Some("No town"),
    };
    rows.push(vec![match blocked {
        Some(why) => (None, format!("Send squad: {why}")),
        None => (Some(Action::Mission(Pick::Send)), "Send squad".to_string()),
    }]);
    for m in world.missions() {
        let days = world
            .world_map()
            .parties
            .iter()
            .find(|p| p.id == m.party)
            .map_or(0, |p| p.days_to_go(world.world_map()));
        rows.push(vec![(
            None,
            format!(
                "{}: {} {}, {}, {days} days",
                m.squad,
                m.kind.name(),
                map.settlements[usize::from(m.town)].name,
                m.state()
            ),
        )]);
    }
    rows
}
