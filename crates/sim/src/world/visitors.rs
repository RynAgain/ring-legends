//! Visitors (see 14). Friendly towns send guests to a colony that has a
//! tavern: performers, scholars, mercenaries and monster hunters. They
//! ask at the edge like migrants, stay a few days at the tavern, eating
//! and drinking its stock, and go home. They are people of the register
//! on the road, not citizens: they take no labor and none of the
//! colony's housing. Now and then one asks to stay for good.

use super::World;
use super::mood::ThoughtKind;
use super::needs::Need;
use super::tavern::REVEL_TICKS;
use super::travel::MIGRANT_STANDING;
use crate::atlas::hash;
use crate::{Event, Home, Party, PersonId, Pos, Purpose, Rng, SettlementId, VisitorKind};

/// Days guests stay once let in.
pub const VISIT_DAYS: u8 = 6;
/// One stay in this many ends with a guest asking to join.
pub const JOIN_ONE_IN: u32 = 4;
/// Seasonal odds that a friendly town sends guests.
const VISIT_CHANCE: f32 = 0.5;
/// Most people in one group of guests.
const VISIT_MAX: i32 = 3;
/// A beast lair this many regions or fewer from the colony brings hunters.
const BEAST_NEAR: u32 = 12;
const VISIT_SALT: u64 = 0x3c6e_f372_fe94_f82b;
const JOIN_SALT: u64 = 0xa54f_f53a_5f1d_36f1;
const SHOW_SALT: u64 = 0x510e_527f_ade6_82d2;

/// Guests lodging at the tavern.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stay {
    pub party: Party,
    pub kind: VisitorKind,
    /// Where they came in, which is where one who joins asks.
    pub at: Pos,
    pub days_left: u8,
}

impl World {
    /// The guests at the tavern, if any are.
    pub fn stay(&self) -> Option<&Stay> {
        self.stay.as_ref()
    }

    /// Where the guests sit: the first tile of a tavern.
    pub fn stay_spot(&self) -> Option<Pos> {
        self.stay.as_ref()?;
        self.tavern_spots().into_iter().next()
    }

    fn visitors_expected(&self) -> bool {
        self.stay.is_some()
            || self.petitions.iter().any(|p| p.visitor.is_some())
            || self
                .world_map
                .parties
                .iter()
                .any(|p| matches!(p.purpose, Purpose::Visitor(_)))
    }

    fn beast_near(&self) -> bool {
        let (sx, sy) = self.world_map.site;
        self.people
            .lore
            .beasts
            .iter()
            .any(|b| b.lair.0.abs_diff(sx).max(b.lair.1.abs_diff(sy)) <= BEAST_NEAR)
    }

    /// Each season a friendly town may send a group of guests, one group
    /// at a time and only to a colony with a tavern.
    pub(super) fn send_visitors(&mut self) {
        if self.lost
            || self.citizens.is_empty()
            || self.under_raid()
            || self.visitors_expected()
            || self.tavern_spots().is_empty()
        {
            return;
        }
        let map = &self.world_map;
        let towns: Vec<SettlementId> = (0..map.settlements.len() as SettlementId)
            .filter(|&t| {
                let town = &map.settlements[usize::from(t)];
                map.standing[usize::from(town.faction)] >= MIGRANT_STANDING
                    && map.days_away[usize::from(t)].is_some()
            })
            .collect();
        let mut rng = Rng::mixed(self.tick ^ VISIT_SALT);
        if towns.is_empty() || !rng.chance(VISIT_CHANCE) {
            return;
        }
        let from = towns[rng.range_i32(0, towns.len() as i32) as usize];
        let town = &map.settlements[usize::from(from)];
        let Some(route) = map.route((town.x, town.y), map.site) else {
            return;
        };
        let adults: Vec<PersonId> = self
            .people
            .adults_at(Home::Town(from))
            .into_iter()
            .filter(|&p| !self.people.get(p).demon)
            .collect();
        if route.len() < 2 || adults.is_empty() {
            return;
        }
        let mut kinds = vec![
            VisitorKind::Performer,
            VisitorKind::Scholar,
            VisitorKind::Mercenary,
        ];
        if self.beast_near() {
            kinds.push(VisitorKind::MonsterHunter);
        }
        let kind = kinds[rng.range_i32(0, kinds.len() as i32) as usize];
        let want = 1 + rng.range_i32(0, VISIT_MAX) as usize;
        let start = rng.range_i32(0, adults.len() as i32) as usize;
        let members: Vec<PersonId> = adults
            .iter()
            .cycle()
            .skip(start)
            .take(want.min(adults.len()))
            .copied()
            .collect();
        self.set_out(Purpose::Visitor(kind), members, from, route);
    }

    /// The guests are let in. A scholar tells the colony the history of
    /// their home realm.
    pub(super) fn begin_stay(&mut self, party: Party, kind: VisitorKind, at: Pos) {
        if self.stay.is_some() {
            self.send_home(party);
            return;
        }
        if kind == VisitorKind::Scholar && !self.people.lore.taught.contains(&party.from) {
            self.people.lore.taught.push(party.from);
        }
        self.events.push(Event::VisitStarted {
            from: party.from,
            kind,
            count: party.members.len() as u16,
        });
        self.stay = Some(Stay {
            party,
            kind,
            at,
            days_left: VISIT_DAYS,
        });
    }

    /// Turning guests away costs no standing with their town.
    pub(super) fn turn_visitors_away(&mut self, party: Party, kind: VisitorKind) {
        self.events.push(Event::VisitTurnedAway {
            from: party.from,
            kind,
            count: party.members.len() as u16,
        });
        self.send_home(party);
    }

    /// One day of the stay: each guest eats and drinks what the tavern
    /// has. With no tavern left, or under raid, they leave at once.
    pub(super) fn stay_day(&mut self) {
        let Some(mut stay) = self.stay.take() else {
            return;
        };
        if self.under_raid() || self.tavern_spots().is_empty() {
            stay.days_left = 0;
        } else {
            for _ in &stay.party.members {
                self.take_fare(Need::Hunger);
                self.take_fare(Need::Thirst);
            }
            stay.days_left -= 1;
        }
        if stay.days_left > 0 {
            self.stay = Some(stay);
        } else {
            self.end_stay(stay);
        }
    }

    fn end_stay(&mut self, mut stay: Stay) {
        self.events.push(Event::VisitEnded {
            from: stay.party.from,
            kind: stay.kind,
            count: stay.party.members.len() as u16,
        });
        let roll = hash(self.tick ^ JOIN_SALT, 42, i64::from(stay.party.id), 0);
        let ask = roll % u64::from(JOIN_ONE_IN) == 0 && !self.under_raid();
        if ask && !stay.party.members.is_empty() {
            let i = (roll / u64::from(JOIN_ONE_IN)) as usize % stay.party.members.len();
            let who = stay.party.members.remove(i);
            let mut joiner = stay.party.clone();
            joiner.id = self.world_map.next_party;
            self.world_map.next_party += 1;
            joiner.members = vec![who];
            joiner.purpose = Purpose::Migrants;
            self.raise_petition(joiner, stay.at);
        }
        if !stay.party.members.is_empty() {
            self.send_home(stay.party);
        }
    }

    /// Visiting performers give a show to the revellers at the tavern,
    /// with the art forms of their own folk.
    pub(super) fn guests_perform(&mut self) {
        let Some(stay) = &self.stay else {
            return;
        };
        if stay.kind != VisitorKind::Performer {
            return;
        }
        let now = self.tick;
        let spots = self.tavern_spots();
        let audience: Vec<_> = self
            .citizens
            .iter()
            .filter(|&(_, c)| c.revel.is_some() && spots.contains(&c.pos))
            .map(|(id, _)| id)
            .collect();
        let heard_lately = audience.iter().any(|&id| {
            let h = self.citizens.get(id).expect("live").revelry.heard;
            h != 0 && now.saturating_sub(h) < u64::from(REVEL_TICKS)
        });
        if audience.is_empty() || heard_lately {
            return;
        }
        let members = &stay.party.members;
        let roll = hash(now ^ SHOW_SALT, 43, i64::from(stay.party.id), 0);
        let who = members[roll as usize % members.len()];
        let folk = self.people.get(who).folk;
        let forms: Vec<usize> = self
            .people
            .arts_of(folk)
            .into_iter()
            .filter(|&i| match self.people.arts[i].instrument {
                Some(kind) => self.instrument_in_stock(kind),
                None => true,
            })
            .collect();
        if forms.is_empty() {
            return;
        }
        for id in audience {
            let a = self.citizens.get_mut(id).expect("live");
            a.revelry.heard = now;
            a.feelings.think(ThoughtKind::HeardVisitors, now);
        }
    }
}
