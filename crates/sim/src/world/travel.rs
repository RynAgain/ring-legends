//! Parties walking between the towns and the colony (see 14 and 15).
//! Towns whose faction is friendly with the colony send families of
//! migrants, more often the fuller the town and the more the colony's
//! wealth has grown, and in larger waves the richer it is. Under raid
//! none set out and those arriving pass the colony by. They walk the world map and
//! come onto the play area at the edge facing the way they came.

use super::World;
use crate::{Event, Home, Party, PersonId, Pos, Purpose, Rng, SettlementId, TOWN_ROOM};

const MIGRANT_SALT: u64 = 0x510e_527f_ade6_82d1;
/// Seasonal odds that a full town sends migrants; a town half full sends
/// half as often.
pub const MIGRANT_CHANCE: f32 = 0.25;
/// A faction must stand at least this well with the colony to send them.
pub const MIGRANT_STANDING: i8 = 11;
/// Most people in one party of migrants.
pub const MIGRANT_MAX: usize = 6;
/// Standing gained with a faction when its migrants arrive.
pub const MIGRANT_GOODWILL: i8 = 5;

impl World {
    pub fn parties(&self) -> &[Party] {
        &self.world_map.parties
    }

    /// A raid is on the map or about to arrive. False until the raids
    /// step makes it so.
    pub fn under_raid(&self) -> bool {
        self.raid
    }

    /// Stands in for the raids step in tests.
    pub fn set_raid_for_tests(&mut self, on: bool) {
        self.raid = on;
    }

    /// Each town whose faction is friendly may send families, a wave of
    /// them when the colony is rich.
    pub(super) fn send_migrants(&mut self) {
        if self.lost || self.citizens.is_empty() || self.under_raid() {
            return;
        }
        let factor = self.wealth_factor();
        let mut rng = Rng::mixed(self.tick ^ MIGRANT_SALT);
        for t in 0..self.world_map.settlements.len() as SettlementId {
            let town = &self.world_map.settlements[usize::from(t)];
            let standing = self.world_map.standing[usize::from(town.faction)];
            let full = self.people.living_at(Home::Town(t)) as f32 / TOWN_ROOM as f32;
            if standing < MIGRANT_STANDING || self.world_map.days_away[usize::from(t)].is_none() {
                continue;
            }
            for _ in 0..self.wave_size() {
                let odds = (MIGRANT_CHANCE * full.min(1.0) * factor).min(1.0);
                if !rng.chance(odds) {
                    continue;
                }
                let adults = self.people.adults_at(Home::Town(t));
                if adults.is_empty() {
                    break;
                }
                let pick = adults[rng.range_i32(0, adults.len() as i32) as usize];
                let mut members = self.people.family(pick);
                members.truncate(MIGRANT_MAX);
                self.set_out(Purpose::Migrants, members, t);
            }
        }
    }

    fn set_out(&mut self, purpose: Purpose, members: Vec<PersonId>, from: SettlementId) {
        let town = &self.world_map.settlements[usize::from(from)];
        let Some(route) = self.world_map.route((town.x, town.y), self.world_map.site) else {
            return;
        };
        for &p in &members {
            self.people.set_home(p, Home::Road);
        }
        let id = self.world_map.next_party;
        self.world_map.next_party += 1;
        let count = members.len() as u16;
        let party = Party::new(id, purpose, members, from, route, &self.world_map);
        self.world_map.parties.push(party);
        self.events.push(Event::PartySetOut {
            party: id,
            purpose,
            from,
            count,
        });
    }

    /// Every party walks a day; those at the end of their route arrive.
    pub(super) fn travel(&mut self) {
        let mut parties = std::mem::take(&mut self.world_map.parties);
        for party in &mut parties {
            party.walk(&self.world_map);
        }
        let (done, walking): (Vec<Party>, Vec<Party>) =
            parties.into_iter().partition(|p| p.arrived());
        self.world_map.parties = walking;
        for mut party in done {
            if party.homeward {
                self.settle_party(&party);
            } else if self.under_raid() {
                self.pass_by(party);
            } else if let Some(at) = self.entry(party.last_step()) {
                self.welcome_party(&party, at);
            } else {
                party.turn_back(&self.world_map);
                self.events.push(Event::PartyTurnedBack { party: party.id });
                self.world_map.parties.push(party);
            }
        }
    }

    /// Migrants who find the colony under raid walk on to the nearest
    /// other town of their faction they can reach, or back home.
    fn pass_by(&mut self, mut party: Party) {
        let map = &self.world_map;
        let faction = map.settlements[usize::from(party.from)].faction;
        let nearest = (0..map.settlements.len() as SettlementId)
            .filter(|&t| t != party.from && map.settlements[usize::from(t)].faction == faction)
            .filter_map(|t| Some((map.days_away[usize::from(t)]?, t)))
            .min();
        let route = nearest.and_then(|(_, t)| {
            let town = &map.settlements[usize::from(t)];
            Some((t, map.route(map.site, (town.x, town.y))?))
        });
        if let Some((to, route)) = route {
            party.pass_on(to, route, &self.world_map);
            self.events.push(Event::MigrantsPassedBy {
                party: party.id,
                from: party.from,
                to,
                count: party.members.len() as u16,
            });
        } else {
            party.turn_back(&self.world_map);
        }
        if party.arrived() {
            // The town shares the colony's region: no road to walk.
            self.settle_party(&party);
        } else {
            self.world_map.parties.push(party);
        }
    }

    fn settle_party(&mut self, party: &Party) {
        let town = party.destination();
        for &p in &party.members {
            self.people.set_home(p, Home::Town(town));
        }
        self.events.push(Event::PartyHome {
            party: party.id,
            from: town,
        });
    }

    fn welcome_party(&mut self, party: &Party, at: Pos) {
        let living: Vec<PersonId> = party
            .members
            .iter()
            .copied()
            .filter(|&p| self.people.get(p).alive())
            .collect();
        for &p in &living {
            self.spawn_person(at, p);
        }
        let faction = self.world_map.settlements[usize::from(party.from)].faction;
        let s = &mut self.world_map.standing[usize::from(faction)];
        *s = s.saturating_add(MIGRANT_GOODWILL).min(100);
        self.events.push(Event::MigrantsArrived {
            from: party.from,
            at,
            count: living.len() as u16,
        });
    }

    /// The first ground along the map edge nearest the side facing
    /// `region`, the world map region a party walks in from.
    pub(super) fn entry(&self, region: (u32, u32)) -> Option<Pos> {
        let (sx, sy, _) = self.map.size();
        let site = self.world_map.site;
        let side = |from: u32, to: u32, size: i32| match from.cmp(&to) {
            std::cmp::Ordering::Less => size - 1,
            std::cmp::Ordering::Equal => size / 2,
            std::cmp::Ordering::Greater => 0,
        };
        let aim = (side(site.0, region.0, sx), side(site.1, region.1, sy));
        let mut edge = self.edge();
        edge.sort_by_key(|&(x, y)| (x - aim.0).abs() + (y - aim.1).abs());
        edge.into_iter().find_map(|(x, y)| self.ground(x, y))
    }
}
