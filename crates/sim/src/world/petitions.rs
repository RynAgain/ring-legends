//! Migrants who reach the map edge wait there and ask to come in (see 15).
//! The player accepts, turns them away, or lets the days run out; either
//! way of not taking them sends them home on the road they came by.

use super::World;
use crate::{Event, Happened, Party, PartyId, Pos, Purpose, SettlementId, VisitorKind};

/// Days a petition waits for an answer before the migrants leave.
pub const PETITION_DAYS: u8 = 5;
/// Standing lost with their faction when the player turns migrants away.
pub const TURN_AWAY_STANDING: i8 = 2;
/// Standing lost, over the usual, when allies' migrants are turned away.
pub const TURN_AWAY_ALLY_STANDING: i8 = 4;
/// Years back from the latest record that still count as a reason to leave.
const REASON_YEARS: i32 = 10;

/// Why a family left home, taken from the register's history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Reason {
    /// A megabeast fell on their town.
    Beast,
    /// Their town was fought over.
    Battle,
}

/// Migrants waiting at the edge for an answer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Petition {
    pub party: Party,
    pub at: Pos,
    pub days_left: u8,
    pub reason: Option<Reason>,
    /// Set when they ask to stay a few days, not to join.
    pub visitor: Option<VisitorKind>,
}

impl World {
    pub fn petitions(&self) -> &[Petition] {
        &self.petitions
    }

    /// The party waits at `at` for an answer.
    pub(super) fn raise_petition(&mut self, party: Party, at: Pos) {
        let visitor = match party.purpose {
            Purpose::Visitor(kind) => Some(kind),
            _ => None,
        };
        let reason = self
            .leaving_reason(party.from)
            .filter(|_| visitor.is_none());
        if visitor.is_none() {
            self.events.push(Event::PetitionRaised {
                party: party.id,
                from: party.from,
                count: party.members.len() as u16,
            });
        }
        self.petitions.push(Petition {
            party,
            at,
            days_left: PETITION_DAYS,
            reason,
            visitor,
        });
    }

    /// The latest recent happening at their town that would send a family
    /// away.
    fn leaving_reason(&self, town: SettlementId) -> Option<Reason> {
        let entries = self.people.history.entries();
        let latest = entries.last()?.year;
        entries
            .iter()
            .rev()
            .take_while(|e| e.year >= latest - REASON_YEARS)
            .find_map(|e| match e.what {
                Happened::BeastRavaged { place, .. } if place == town => Some(Reason::Beast),
                Happened::Battle {
                    attacker,
                    defender,
                    fallen,
                    ..
                } if fallen > 0 && (attacker == town || defender == town) => Some(Reason::Battle),
                _ => None,
            })
    }

    pub(super) fn answer_petition(&mut self, id: PartyId, accept: bool) {
        let Some(i) = self.petitions.iter().position(|p| p.party.id == id) else {
            return;
        };
        let Petition {
            party, at, visitor, ..
        } = self.petitions.remove(i);
        if let Some(kind) = visitor {
            if accept {
                self.begin_stay(party, kind, at);
            } else {
                self.turn_visitors_away(party, kind);
            }
            return;
        }
        if accept {
            self.welcome_party(&party, at);
            return;
        }
        let faction = self.world_map.settlements[usize::from(party.from)].faction;
        if !self.world_map.factions[usize::from(faction)].is_warren() {
            let lost = if self.world_map.holds(faction, crate::TreatyKind::Alliance) {
                TURN_AWAY_ALLY_STANDING
            } else {
                TURN_AWAY_STANDING
            };
            let standing = &mut self.world_map.standing[usize::from(faction)];
            *standing = standing.saturating_sub(lost).max(-100);
        }
        self.events.push(Event::MigrantsTurnedAway {
            party: party.id,
            from: party.from,
            count: party.members.len() as u16,
        });
        self.send_home(party);
    }

    /// Once a day each petition has a day less; under raid the migrants
    /// pass by, and at none left they go home.
    pub(super) fn age_petitions(&mut self) {
        for petition in std::mem::take(&mut self.petitions) {
            let Petition {
                party,
                at,
                days_left,
                reason,
                visitor,
            } = petition;
            if self.under_raid() {
                self.pass_by(party);
            } else if days_left <= 1 {
                if let Some(kind) = visitor {
                    self.turn_visitors_away(party, kind);
                    continue;
                }
                self.events.push(Event::PetitionLapsed {
                    party: party.id,
                    from: party.from,
                    count: party.members.len() as u16,
                });
                self.send_home(party);
            } else {
                self.petitions.push(Petition {
                    party,
                    at,
                    days_left: days_left - 1,
                    reason,
                    visitor,
                });
            }
        }
    }

    pub(super) fn send_home(&mut self, mut party: Party) {
        party.turn_back(&self.world_map);
        if party.arrived() {
            self.settle_party(&party);
        } else {
            self.world_map.parties.push(party);
        }
    }

    pub(super) fn petition_violation(&self) -> Option<PartyId> {
        self.petitions.iter().find_map(|p| {
            let on_road = p.party.members.iter().all(|&m| {
                (m as usize) < self.people.len()
                    && self.people.get(m).alive()
                    && self.people.get(m).home == crate::Home::Road
            });
            (!on_road || p.days_left == 0).then_some(p.party.id)
        })
    }
}
