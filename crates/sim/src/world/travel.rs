//! Parties walking between the towns and the colony (see 14 and 15).
//! Towns whose faction is friendly with the colony send families of
//! migrants, more often the fuller the town and the more the colony's
//! wealth has grown, and in larger waves the richer it is. Under raid
//! none set out and those arriving pass the colony by. They walk the world map and
//! come onto the play area at the edge facing the way they came.

use super::World;
use super::raid::RAID_WARNING_DAYS;
use crate::{
    Allegiance, Event, Home, Party, PersonId, Pos, Purpose, Rng, SettlementId, SettlementKind,
    Shelter, TOWN_ROOM, TreatyKind, VisitorKind,
};

const MIGRANT_SALT: u64 = 0x510e_527f_ade6_82d1;
const DEFECTION_SALT: u64 = 0x2d18_5954_a0bd_a71f;
/// Seasonal chance per town, with crowded towns up to twice as likely.
const DEFECTION_CHANCE: f32 = 0.06;
/// Ticks between warming one more route.
pub(super) const ROUTE_WARM_PERIOD: u64 = 8;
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

    /// Works out one route between a town and the colony's site every few
    /// ticks, so the first season that sends parties finds them ready
    /// instead of searching for all of them in one tick.
    pub(super) fn warm_routes(&mut self) {
        let towns = self.world_map.settlements.len();
        if towns == 0 {
            return;
        }
        let step = (self.tick / ROUTE_WARM_PERIOD) as usize;
        let town = &self.world_map.settlements[step / 2 % towns];
        let (town, site) = ((town.x, town.y), self.world_map.site);
        let _ = if step.is_multiple_of(2) {
            self.world_map.route(town, site)
        } else {
            self.world_map.route(site, town)
        };
    }

    /// Each season the stage sets how many families the colony draws, each
    /// from a friendly town: a fuller town and an ally more likely. Under
    /// a migration treaty a second family comes along.
    pub(super) fn send_migrants(&mut self) {
        if self.lost || self.citizens.is_empty() || self.under_raid() {
            return;
        }
        let mut towns = Vec::new();
        for t in 0..self.world_map.settlements.len() as SettlementId {
            let town = &self.world_map.settlements[usize::from(t)];
            let standing = self.world_map.standing[usize::from(town.faction)];
            let full = self.people.living_at(Home::Town(t)) as f32 / TOWN_ROOM as f32;
            if standing < MIGRANT_STANDING
                || self.world_map.declared(town.faction)
                || self.world_map.days_away[usize::from(t)].is_none()
            {
                continue;
            }
            let Some(route) = self.world_map.route((town.x, town.y), self.world_map.site) else {
                continue;
            };
            if route.len() < 2 {
                continue;
            }
            let boost = self.world_map.migration_boost(town.faction);
            let weight = ((full.min(1.0) * boost * 1000.0) as i32).max(1);
            towns.push((t, weight, route));
        }
        let mut rng = Rng::mixed(self.tick ^ MIGRANT_SALT);
        let mut left = self.rank.stage().newcomers;
        while left > 0 {
            towns.retain(|&(t, ..)| !self.people.adults_at(Home::Town(t)).is_empty());
            let total: i32 = towns.iter().map(|&(_, w, _)| w).sum();
            if total == 0 {
                break;
            }
            let mut roll = rng.range_i32(0, total);
            let (t, _, route) = towns
                .iter()
                .find(|&&(_, w, _)| {
                    roll -= w;
                    roll < 0
                })
                .expect("a roll under the total")
                .clone();
            let realm = self.world_map.settlements[usize::from(t)].faction;
            let treaty = self.world_map.holds(realm, TreatyKind::Migration);
            for _ in 0..1 + usize::from(treaty) {
                let adults = self.people.adults_at(Home::Town(t));
                if adults.is_empty() {
                    break;
                }
                let pick = adults[rng.range_i32(0, adults.len() as i32) as usize];
                let mut members = self.people.family(pick);
                members.truncate(MIGRANT_MAX);
                self.set_out(Purpose::Migrants, members, t, route.clone());
            }
            left -= 1;
        }
    }

    /// Whether the settlement is a warren or camp whose faction a demon rules: its
    /// people do not leave while the demon lives (see 14, step 7).
    fn demon_rules(&self, settlement: SettlementId) -> bool {
        let town = &self.world_map.settlements[usize::from(settlement)];
        town.kind.is_goblin()
            && self.world_map.factions[usize::from(town.faction)]
                .ruler
                .filter(|&r| (r as usize) < self.people.len())
                .is_some_and(|r| self.people.get(r).demon && self.people.get(r).alive())
    }

    pub(super) fn send_defectors(&mut self) {
        let mut rng = Rng::mixed(self.tick ^ DEFECTION_SALT);
        for from in 0..self.world_map.settlements.len() as SettlementId {
            let home = Home::Town(from);
            if self.demon_rules(from) {
                continue;
            }
            let population = self.people.living_at(home);
            if population < 10
                || !rng.chance(
                    DEFECTION_CHANCE * (1.0 + (population as f32 / TOWN_ROOM as f32).min(1.0)),
                )
            {
                continue;
            }
            let adults: Vec<PersonId> = self
                .people
                .adults_at(home)
                .into_iter()
                .filter(|id| !self.people.get(*id).demon)
                .collect();
            if adults.is_empty() {
                continue;
            }
            let pick = adults[rng.range_i32(0, adults.len() as i32) as usize];
            self.begin_defection(from, pick, rng.range_i32(0, i32::MAX) as u32);
        }
    }

    fn begin_defection(&mut self, from: SettlementId, pick: PersonId, step: u32) {
        let town = &self.world_map.settlements[usize::from(from)];
        let start = (town.x, town.y);
        if let Some(next) = self.world_map.step_from(start, step) {
            self.set_out(
                Purpose::Defectors(Shelter::Wandering),
                self.people.family(pick),
                from,
                vec![start, next],
            );
        }
    }

    pub(super) fn set_out(
        &mut self,
        purpose: Purpose,
        members: Vec<PersonId>,
        from: SettlementId,
        route: Vec<(u32, u32)>,
    ) {
        for &p in &members {
            let allegiance = match purpose {
                Purpose::Defectors(_) => Allegiance::Independent,
                Purpose::Migrants
                | Purpose::Envoy
                | Purpose::Caravan
                | Purpose::Noble
                | Purpose::Ruler
                | Purpose::Mission(_)
                | Purpose::Visitor(_) => self.people.get(p).allegiance,
                Purpose::Raid | Purpose::Sneak(_) => {
                    Allegiance::Faction(self.world_map.settlements[usize::from(from)].faction)
                }
            };
            self.people.resettle(p, Home::Road, allegiance);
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
        let world_map = &self.world_map;
        let seen: Vec<Party> = parties
            .iter()
            .filter(|p| {
                p.purpose == Purpose::Raid
                    && !p.homeward
                    && !p.arrived()
                    && p.days_to_go(world_map) == RAID_WARNING_DAYS
            })
            .cloned()
            .collect();
        for party in &seen {
            self.note_raid(party);
        }
        let (done, walking): (Vec<Party>, Vec<Party>) =
            parties.into_iter().partition(|p| p.arrived());
        self.world_map.parties = walking;
        for party in done {
            self.arrive_party(party);
        }
    }

    /// What a party at the end of its route does.
    pub(super) fn arrive_party(&mut self, mut party: Party) {
        let colony_bound = party.bound_for_colony();
        if party.purpose == Purpose::Raid {
            self.raid_arrives(party);
        } else if let Purpose::Sneak(threat) = party.purpose {
            self.sneak_arrives(party, threat);
        } else if let Purpose::Defectors(destination) = party.purpose {
            self.finish_defector_leg(party, destination);
        } else if party.purpose == Purpose::Envoy && !colony_bound {
            self.envoy_at_town(&mut party);
            self.world_map.parties.push(party);
        } else if matches!(party.purpose, Purpose::Mission(_)) && !colony_bound {
            self.mission_arrives(party);
        } else if !colony_bound {
            self.settle_party(&party);
        } else if self.under_raid()
            && !matches!(party.purpose, Purpose::Envoy | Purpose::Mission(_))
        {
            if matches!(
                party.purpose,
                Purpose::Caravan | Purpose::Noble | Purpose::Ruler | Purpose::Visitor(_)
            ) {
                party.turn_back(&self.world_map);
                self.world_map.parties.push(party);
            } else {
                self.pass_by(party);
            }
        } else if let Some(at) = self.welcome_entry(party.last_step()) {
            self.welcome_arrival(party, at);
        } else {
            party.turn_back(&self.world_map);
            self.events.push(Event::PartyTurnedBack { party: party.id });
            self.world_map.parties.push(party);
        }
    }

    /// Migrants who find the colony under raid walk on to the nearest
    /// other town of their faction they can reach, or back home.
    pub(super) fn pass_by(&mut self, mut party: Party) {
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

    pub(super) fn settle_party(&mut self, party: &Party) {
        let town = party.destination();
        let faction = self.world_map.settlements[usize::from(town)].faction;
        for &p in &party.members {
            self.people
                .resettle(p, Home::Town(town), Allegiance::Faction(faction));
        }
        self.events.push(Event::PartyHome {
            party: party.id,
            from: town,
        });
    }

    /// A party reaching the colony's edge: envoys come home, caravans
    /// unload and turn back, everyone else settles.
    fn welcome_arrival(&mut self, mut party: Party, at: Pos) {
        match party.purpose {
            Purpose::Envoy => self.envoy_returns(&party, at),
            Purpose::Mission(_) => self.mission_returns(&party, at),
            Purpose::Caravan => {
                if !self.caravan_arrives(&mut party, at) {
                    self.world_map.parties.push(party);
                }
            }
            Purpose::Migrants => self.wait_at_edge(party, at),
            // The noble's household is not asked in.
            Purpose::Visitor(VisitorKind::Household) => {
                self.begin_stay(party, VisitorKind::Household, at);
            }
            Purpose::Visitor(_) => self.raise_petition(party, at),
            Purpose::Noble => self.noble_arrives(&party, at),
            Purpose::Ruler => self.ruler_arrives(&party, at),
            _ => self.welcome_party(&party, at),
        }
    }

    pub(super) fn welcome_party(&mut self, party: &Party, at: Pos) {
        let mut count = 0;
        for &p in &party.members {
            if self.people.get(p).alive() {
                self.spawn_arrival(at, p);
                count += 1;
            }
        }
        let event = match party.purpose {
            Purpose::Migrants => {
                let faction = self.world_map.settlements[usize::from(party.from)].faction;
                if !self.world_map.factions[usize::from(faction)].is_warren() {
                    let standing = &mut self.world_map.standing[usize::from(faction)];
                    *standing = standing.saturating_add(MIGRANT_GOODWILL).min(100);
                }
                Event::MigrantsArrived {
                    from: party.from,
                    at,
                    count,
                }
            }
            Purpose::Raid | Purpose::Sneak(_) | Purpose::Noble | Purpose::Ruler => return,
            Purpose::Defectors(_) => Event::DefectorsArrived {
                from: party.from,
                at,
                count,
            },
            Purpose::Envoy | Purpose::Caravan | Purpose::Mission(_) | Purpose::Visitor(_) => {
                unreachable!("see welcome_arrival")
            }
        };
        self.events.push(event);
    }

    fn finish_defector_leg(&mut self, party: Party, destination: Shelter) {
        match destination {
            Shelter::Colony if !self.lost && !self.citizens.is_empty() && !self.under_raid() => {
                if let Some(at) = self.welcome_entry(party.last_step()) {
                    self.wait_at_edge(party, at);
                    return;
                }
            }
            Shelter::Town(town) if self.town_has_room(town, party.members.len()) => {
                let faction = self.world_map.settlements[usize::from(town)].faction;
                for &person in &party.members {
                    self.people
                        .resettle(person, Home::Town(town), Allegiance::Faction(faction));
                }
                self.events.push(Event::DefectorsSettled {
                    from: party.from,
                    town,
                    count: party.members.len() as u16,
                });
                return;
            }
            _ => {}
        }
        self.seek_shelter(party);
    }

    /// Defectors with nowhere to stop head for another home, or wander.
    pub(super) fn seek_shelter(&mut self, mut party: Party) {
        let at = party.at();
        let map = &self.world_map;
        if let Some((next, route)) = self.find_shelter(&party) {
            party.head_for(next, route, map);
        } else {
            // The region just entered has a path back to the previous
            // one, so a family always has a place to wander next.
            let next = map
                .step_from(
                    at,
                    party.id.wrapping_add((self.tick / crate::DAY_TICKS) as u32),
                )
                .unwrap_or_else(|| party.last_step());
            party.head_for(Shelter::Wandering, vec![at, next], map);
        }
        self.world_map.parties.push(party);
    }

    fn town_has_room(&self, town: SettlementId, count: usize) -> bool {
        self.people.living_at(Home::Town(town)) + count <= TOWN_ROOM
    }

    pub(super) fn find_shelter(&self, party: &Party) -> Option<(Shelter, Vec<(u32, u32)>)> {
        let map = &self.world_map;
        let at = party.at();
        let old_faction = map.settlements[usize::from(party.from)].faction;
        let mut towns: Vec<_> = map
            .settlements
            .iter()
            .enumerate()
            .filter(|(_, town)| {
                town.kind == SettlementKind::Town
                    && town.faction != old_faction
                    && (town.x, town.y) != at
            })
            .map(|(id, town)| (id as SettlementId, (town.x, town.y)))
            .collect();
        towns.sort_by_key(|&(_, (x, y))| x.abs_diff(at.0).max(y.abs_diff(at.1)));
        let living = self.people.living_by_town(map.settlements.len());
        let town = || {
            towns.iter().find_map(|&(id, site)| {
                if living[usize::from(id)] + party.members.len() <= TOWN_ROOM {
                    map.route(at, site).map(|route| (Shelter::Town(id), route))
                } else {
                    None
                }
            })
        };
        let colony = || {
            if !self.lost
                && !self.citizens.is_empty()
                && party.agreed != Some(false)
                && at != map.site
                && let Some(route) = map.route(at, map.site)
                && self.entry(route[route.len() - 2]).is_some()
            {
                return Some((Shelter::Colony, route));
            }
            None
        };
        // Some parties seek the player colony first. Others seek a
        // nearby town, with the colony as a fallback.
        if party.id.is_multiple_of(2) {
            colony().or_else(town)
        } else {
            town().or_else(colony)
        }
    }

    /// The first ground along the map edge nearest the side facing
    /// `region`, the world map region a party walks in from.
    pub(super) fn entry(&self, region: (u32, u32)) -> Option<Pos> {
        self.edge_from(region).next()
    }

    /// Like [`World::entry`], for someone coming to the colony: the nearest
    /// such tile with a way to it, if there is one.
    pub(super) fn welcome_entry(&self, region: (u32, u32)) -> Option<Pos> {
        self.home_entry(region).or_else(|| self.entry(region))
    }

    /// The first edge ground from the side facing `region` with a way to
    /// the colony.
    pub(super) fn home_entry(&self, region: (u32, u32)) -> Option<Pos> {
        let home = self.colony_home()?;
        self.edge_from(region)
            .find(|&p| self.reach.region(&self.map, p) == Some(home))
    }

    /// The walk region the colony lives in.
    pub(super) fn colony_home(&self) -> Option<u32> {
        let tiles = self.stockpile.iter().chain(self.furniture.keys()).copied();
        self.home_among(tiles.chain(self.citizens.iter().map(|(_, c)| c.pos)))
    }

    /// The ground along the map edge, nearest the side facing `region`
    /// first.
    fn edge_from(&self, region: (u32, u32)) -> impl Iterator<Item = Pos> {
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
        edge.into_iter().filter_map(|(x, y)| self.ground(x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit;
    use super::*;
    use crate::{
        ATLAS_SIZES, Atlas, Folk, Gone, Map, Register, SEASON_TICKS, Tile, Violation, WorldMap,
    };

    fn world() -> (Atlas, World) {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let site = (0..a.size * a.size)
            .map(|i| (i % a.size, i / a.size))
            .find(|&(x, y)| a.can_settle(x, y) && WorldMap::new(&a, (x, y)).days_away[0].is_some())
            .expect("a site town 0 can reach");
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.set_migration(false);
        w.set_world_map(WorldMap::new(&a, site));
        w.set_people(a.people.clone());
        (a, w)
    }

    fn defectors_from(w: &mut World, town: SettlementId) -> Party {
        let t = &w.world_map.settlements[usize::from(town)];
        let route = w.world_map.route((t.x, t.y), w.world_map.site).unwrap();
        let pick = w.people.adults_at(Home::Town(town))[0];
        w.people.resettle(pick, Home::Road, Allegiance::Independent);
        Party::new(
            0,
            Purpose::Defectors(Shelter::Colony),
            vec![pick],
            town,
            route,
            &w.world_map,
        )
    }

    /// The hall's upper floor as home, with a one-tile ledge on the east
    /// edge of the map that nothing leads to.
    fn ledge() -> (World, Pos, (u32, u32)) {
        let mut w = testkit::hall();
        let ledge = Pos::new(63, 32, testkit::Z);
        let floor = w.map.get(Pos::new(0, 0, testkit::Z)).unwrap();
        w.map.set(ledge, floor);
        // Open sky over the hall and the ledge, so the edge has ground.
        let open = Tile::new(crate::material::STONE, crate::Shape::Open);
        let over_hall = (0..40).flat_map(|x| (0..16).map(move |y| (x, y, testkit::Z + 2)));
        let over_ledge = [(ledge.x, ledge.y, testkit::Z + 1)];
        for (x, y, from) in over_hall.chain(over_ledge) {
            for z in from..w.map.size().2 {
                w.map.set(Pos::new(x, y, z), open);
            }
        }
        w.reach.rebuild(&w.map);
        let east = (w.world_map.site.0 + 1, w.world_map.site.1);
        (w, ledge, east)
    }

    fn upper(x: i32, y: i32) -> Pos {
        Pos::new(x, y, testkit::Z + 1)
    }

    #[test]
    fn each_stage_sends_its_number_of_families() {
        let (_, mut w) = world();
        testkit::citizen(&mut w, 0, 0);
        let realms: Vec<_> = (w.world_map.settlements.iter())
            .map(|t| t.faction)
            .collect();
        for realm in realms {
            w.world_map.standing[usize::from(realm)] = MIGRANT_STANDING;
        }
        assert_eq!(crate::STAGES.map(|s| s.newcomers), [1, 1, 2, 2, 3]);
        for stage in &crate::STAGES {
            w.rank = stage.rank;
            w.world_map.parties.clear();
            w.send_migrants();
            let sent = w.world_map.parties.len();
            assert_eq!(sent, usize::from(stage.newcomers), "{}", stage.name);
            w.tick += SEASON_TICKS;
        }
    }

    #[test]
    fn those_coming_to_the_colony_skip_a_cut_off_ledge() {
        let (mut w, ledge, east) = ledge();
        w.add_citizen(upper(5, 5), None);
        assert_eq!(w.entry(east), Some(ledge), "raiders still come this way");
        assert_eq!(w.welcome_entry(east), Some(upper(39, 0)));
        w.receive_goods(3000);
        assert!(w.piles.keys().all(|&p| p != ledge), "{:?}", w.piles.keys());
        assert!(!w.piles.is_empty());
    }

    #[test]
    fn the_stores_say_where_home_is_when_everyone_is_away() {
        let (mut w, ledge, east) = ledge();
        w.add_citizen(ledge, None);
        w.stockpile.insert(upper(5, 5));
        assert_eq!(w.welcome_entry(east), Some(upper(39, 0)));
    }

    #[test]
    fn settlers_are_not_put_on_a_cut_off_ledge() {
        for tick in 0..40 {
            let (mut w, ledge, _) = ledge();
            let first = w.add_citizen(upper(5, 5), None);
            w.tick = tick;
            w.send_settlers(1, &[]);
            let home = w.citizens.get(first).unwrap().pos;
            for (_, c) in w.citizens.iter() {
                assert_ne!(c.pos, ledge, "tick {tick}");
                assert!(w.connected(c.pos, home), "{:?}", c.pos);
            }
        }
    }

    #[test]
    fn with_no_way_from_any_edge_they_arrive_as_before() {
        let (mut w, ledge, east) = ledge();
        let pocket = Pos::new(20, 40, testkit::Z);
        let floor = w.map.get(Pos::new(0, 0, testkit::Z)).unwrap();
        w.map.set(pocket, floor);
        w.reach.rebuild(&w.map);
        w.stockpile.insert(pocket);
        w.add_citizen(pocket, None);
        assert_eq!(w.home_entry(east), None);
        assert_eq!(w.welcome_entry(east), Some(ledge));
    }

    #[test]
    fn arriving_families_are_not_put_on_a_cut_off_ledge() {
        for defectors in [true, false] {
            let (_, mut w) = world();
            let home = Pos::new(8, 8, 10);
            let founder = w.people.adults_at(Home::Town(1))[0];
            w.spawn_person(home, founder);
            w.add_citizen(home, None);
            let envoy = w.citizens.iter().next().unwrap().0;
            let mut party = defectors_from(&mut w, 0);
            if !defectors {
                party.purpose = Purpose::Migrants;
            }
            while !party.arrived() {
                party.walk(&w.world_map);
            }
            let from = party.last_step();
            let at = w.entry(from).unwrap();
            let ledge = Pos::new(at.x, at.y, at.z + 3);
            let floor = Tile::new(crate::material::STONE, crate::Shape::Floor);
            w.map.set(ledge, floor);
            w.reach.rebuild(&w.map);
            assert_eq!(w.entry(from), Some(ledge));
            assert_eq!(w.envoy_blocked(envoy, 0), None);
            w.world_map.parties.push(party);
            w.travel();
            let way = w.envoy_way(0).expect("a way out").1;
            assert!(w.connected(way, home), "{way:?}");
            let waits = w.petitions[0].at;
            assert!(w.connected(waits, home), "{defectors} {waits:?}");
        }
    }

    #[test]
    fn a_town_under_ten_loses_nobody() {
        let (_, mut w) = world();
        let mut adults = 0;
        for p in w.people.living() {
            if w.people.get(p).home != Home::Town(0) {
                continue;
            }
            if adults < 9 && w.people.adults_at(Home::Town(0)).contains(&p) {
                adults += 1;
            } else {
                w.people.end(p, Gone::Died);
            }
        }
        assert_eq!(w.people.living_at(Home::Town(0)), 9);
        for season in 1..300 {
            w.tick = season * SEASON_TICKS;
            w.send_defectors();
        }
        assert!(w.world_map.parties.iter().all(|p| p.from != 0));
        assert!(w.world_map.parties.iter().any(|p| p.from != 0));
    }

    #[test]
    fn a_town_takes_defectors_only_while_it_has_room() {
        let (_, w) = world();
        let room = TOWN_ROOM - w.people.living_at(Home::Town(1));
        assert!(w.town_has_room(1, room));
        assert!(!w.town_has_room(1, room + 1));
    }

    #[test]
    fn folk_is_part_of_the_world_state() {
        let hash = |folk| {
            let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
            w.set_people(Register::seeded_lineage(
                7,
                &[(folk, Allegiance::Independent); 3],
            ));
            w.state_hash()
        };
        assert_ne!(hash(Folk::Men), hash(Folk::Dwarf));
    }

    #[test]
    fn defectors_on_the_road_belong_to_no_faction() {
        let (_, mut w) = world();
        let party = defectors_from(&mut w, 0);
        let member = party.members[0];
        w.world_map.parties.push(party);
        assert_eq!(w.check_invariants(), Ok(()));
        w.people
            .resettle(member, Home::Road, Allegiance::Faction(0));
        assert_eq!(
            w.check_invariants(),
            Err(Violation::PartyStalled { party: 0 })
        );
    }

    #[test]
    fn nobody_on_the_road_is_spawned_on_the_map() {
        let (_, mut w) = world();
        let party = defectors_from(&mut w, 0);
        let member = party.members[0];
        w.world_map.parties.push(party);
        w.spawn_person(Pos::new(8, 8, 10), member);
        assert!(w.citizens.is_empty());
        assert_eq!(w.people.get(member).home, Home::Road);
    }
}
