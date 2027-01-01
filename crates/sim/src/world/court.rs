//! The ruler at the capital (see 15, Rulers). Once the colony is a Capital
//! with the rooms a court needs, the ruling realm's own ruler comes to live
//! in it and takes the noble post. When that ruler dies the heir follows.
//! The old seat stays a town under a steward, and the elected leader is
//! left alone.

use super::posts::Post;
use super::{CitizenId, Furniture, Rank, World, ZoneKind};
use crate::{
    Allegiance, DAY_TICKS, Event, FactionId, Home, PersonId, Pos, Purpose, SEASON_TICKS,
    SettlementId, VisitorKind,
};

/// A room or seat the ruler will not do without.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CourtNeed {
    ThroneRoom,
    /// A bedroom with a bed, the ruler's own.
    Bedroom,
    /// A chair at a table.
    Table,
}

impl CourtNeed {
    pub fn text(self) -> &'static str {
        match self {
            CourtNeed::ThroneRoom => "a throne room with a chair",
            CourtNeed::Bedroom => "a bedroom with a bed of their own",
            CourtNeed::Table => "a chair at a table",
        }
    }
}

impl World {
    /// The realm whose capital the colony is, once its ruler has come.
    pub fn capital_of(&self) -> Option<FactionId> {
        self.capital_of
    }

    /// The citizen who rules the realm whose capital this is.
    pub fn resident_ruler(&self) -> Option<CitizenId> {
        let realm = self.capital_of?;
        let ruler = self.world_map.factions[usize::from(realm)].ruler?;
        self.citizen_of(ruler)
    }

    /// What the holder of the noble post is called.
    pub fn noble_title(&self) -> &'static str {
        if self.noble().is_some() && self.noble() == self.resident_ruler() {
            "Monarch"
        } else {
            self.rank().title()
        }
    }

    pub fn set_rank_for_tests(&mut self, rank: Rank) {
        self.rank = rank;
    }

    /// The realm that rules the colony's lands, if any does.
    pub fn ruled_by(&self) -> Option<FactionId> {
        self.ruling_realm().map(|(_, realm)| realm)
    }

    fn citizen_of(&self, person: PersonId) -> Option<CitizenId> {
        (self.citizens.iter())
            .find(|(_, c)| c.person == Some(person))
            .map(|(id, _)| id)
    }

    /// What the court lacks. Before the ruler is here a bedroom nobody
    /// has will do; after, it must be the ruler's and shared with kin only.
    pub fn court_needs(&self) -> Vec<CourtNeed> {
        let mut out = Vec::new();
        let chair = |p: &Pos| self.furniture.get(p) == Some(&Furniture::Chair);
        let throne = |p: Pos| {
            (self.zones.iter()).any(|(_, z)| z.kind == ZoneKind::ThroneRoom && z.area.contains(p))
        };
        if !(self.furniture.keys()).any(|p| chair(p) && throne(*p)) {
            out.push(CourtNeed::ThroneRoom);
        }
        let ruler = self.resident_ruler();
        let kin = ruler
            .and_then(|id| self.citizens.get(id))
            .and_then(|c| c.person);
        let bedroom = match ruler {
            Some(id) => self.bedroom_of(id).is_some_and(|zone| {
                let z = self.zones.get(zone).expect("live");
                self.beds_in(z.area) > 0
                    && z.shared.iter().all(|&s| {
                        let other = self.citizens.get(s).and_then(|c| c.person);
                        other.is_some_and(|o| {
                            let person = self.people.get(o);
                            [person.partner, person.mother, person.father].contains(&kin)
                        })
                    })
            }),
            None => self.free_bedroom().is_some(),
        };
        if !bedroom {
            out.push(CourtNeed::Bedroom);
        }
        let at_table = |p: &Pos| {
            [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(x, y)| {
                let next = Pos::new(p.x + x, p.y + y, p.z);
                self.furniture.get(&next) == Some(&Furniture::Table)
            })
        };
        if !(self.furniture.keys()).any(|p| chair(p) && !throne(*p) && at_table(p)) {
            out.push(CourtNeed::Table);
        }
        out
    }

    fn free_bedroom(&self) -> Option<super::ZoneId> {
        (self.zones.iter())
            .find(|(_, z)| {
                z.kind == ZoneKind::Bedroom
                    && z.owner.is_none()
                    && z.shared.is_empty()
                    && self.beds_in(z.area) > 0
            })
            .map(|(id, _)| id)
    }

    /// Each season: a Capital under a realm at peace, with the rooms
    /// standing, is sent that realm's ruler.
    pub(super) fn send_first_ruler(&mut self) {
        if self.rank < Rank::Capital || self.capital_of.is_some() || !self.court_needs().is_empty()
        {
            return;
        }
        if let Some((_, realm)) = self.ruling_realm() {
            self.send_ruler(realm);
        }
    }

    /// Sets the ruler of `realm` out for the colony with their household,
    /// unless they are on the way or one of the colony, or the realm is
    /// at war with it.
    fn send_ruler(&mut self, realm: FactionId) {
        if self.lost
            || self.citizens.is_empty()
            || self.under_raid()
            || self.world_map.declared(realm)
        {
            return;
        }
        let faction = &self.world_map.factions[usize::from(realm)];
        let Some(ruler) = faction.ruler else {
            return;
        };
        let seat = faction.towns.first().copied();
        let person = self.people.get(ruler);
        if !person.alive()
            || person.demon
            || person.allegiance == Allegiance::Colony
            || (self.world_map.parties.iter()).any(|p| p.members.contains(&ruler))
        {
            return;
        }
        let home = match person.home {
            Home::Town(town) => Some(town),
            _ => None,
        };
        let nearest = self.ruling_realm().map(|(town, _)| town);
        let from = [home, seat, nearest];
        let Some((town, route)) = from
            .into_iter()
            .flatten()
            .find_map(|t: SettlementId| Some((t, self.route_from(t)?)))
        else {
            return;
        };
        // A court travels post: however far the seat, no more than a season
        // of the road is left ahead of them.
        let season = SEASON_TICKS / DAY_TICKS;
        let ahead = |r: &[(u32, u32)]| -> u64 {
            (r[1..].iter())
                .map(|&(x, y)| u64::from(self.world_map.crossing(x, y)))
                .sum()
        };
        let mut route = route;
        while route.len() > 2 && ahead(&route) >= season {
            route.remove(0);
        }
        let mut members = vec![ruler];
        members.extend(self.household_of(town, ruler));
        self.set_out(Purpose::Ruler, members, town, route);
    }

    /// The ruler walks in, and the colony is their capital from now on. A
    /// realm that declared war while they were on the road has them back.
    pub(super) fn ruler_arrives(&mut self, party: &crate::Party, at: Pos) {
        let ruler = party.members[0];
        let realm = (0..self.world_map.factions.len() as FactionId)
            .find(|&f| self.world_map.factions[usize::from(f)].ruler == Some(ruler));
        let Some(realm) = realm.filter(|&r| !self.world_map.declared(r)) else {
            self.settle_party(party);
            return;
        };
        if self.arrive_with_household(party, at).is_none() {
            return;
        }
        // The noble's demand goes with the noble's place.
        self.demand = None;
        self.capital_of = Some(realm);
        self.seat_ruler();
        if let Some(citizen) = self.resident_ruler() {
            self.events.push(Event::MonarchArrived { citizen });
        }
    }

    /// Once a day at a capital: the ruler holds the noble post and has a
    /// bedroom while one is free; an heir living elsewhere sets out. The
    /// elected leader keeps that post and takes the other after it.
    pub(super) fn seat_ruler(&mut self) {
        let Some(realm) = self.capital_of else {
            return;
        };
        let Some(id) = self.resident_ruler() else {
            self.send_ruler(realm);
            return;
        };
        if self.holder(Post::Leader) == Some(id) {
            return;
        }
        if self.noble() != Some(id) {
            for slot in &mut self.posts {
                if *slot == Some(id) {
                    *slot = None;
                }
            }
            self.posts[Post::Noble.code()] = Some(id);
        }
        if self.bedroom_of(id).is_none()
            && let Some(zone) = self.free_bedroom()
        {
            self.assign_bedroom(zone, Some(id));
        }
    }

    /// The attendants of a noble or ruler visit as guests, and the first
    /// of the party joins the colony.
    pub(super) fn arrive_with_household(
        &mut self,
        party: &crate::Party,
        at: Pos,
    ) -> Option<CitizenId> {
        let mut alone = party.clone();
        let household = alone.members.split_off(1);
        self.welcome_party(&alone, at);
        if !household.is_empty() {
            let mut guests = party.clone();
            guests.id = self.world_map.next_party;
            self.world_map.next_party += 1;
            guests.members = household;
            guests.purpose = Purpose::Visitor(VisitorKind::Household);
            self.begin_stay(guests, VisitorKind::Household, at);
        }
        self.citizen_of(party.members[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Death;
    use crate::world::nobles::tests::{realm, zoned};
    use crate::world::testkit::Z;

    fn at(x: i32) -> Pos {
        Pos::new(x, 4, Z)
    }

    /// A throne room, a spare bedroom and a chair at a table.
    fn rooms(w: &mut World) {
        zoned(w, ZoneKind::ThroneRoom, 1);
        w.furniture.insert(at(1), Furniture::Chair);
        zoned(w, ZoneKind::Bedroom, 3);
        w.furniture.insert(at(3), Furniture::Bed);
        w.furniture.insert(at(5), Furniture::Table);
        w.furniture.insert(at(6), Furniture::Chair);
    }

    /// A Capital under a realm of Men, its court ready, and the realm.
    fn capital() -> (World, FactionId) {
        let mut w = realm();
        w.rank = Rank::Capital;
        rooms(&mut w);
        // The hall is roofed in rock: open one column at the edge to walk in by.
        let open = crate::Tile::new(crate::material::AIR, crate::Shape::Open);
        for z in Z + 1..w.map.size().2 {
            w.map.set(Pos::new(0, 0, z), open);
        }
        w.rebuild_scratch();
        let realm = w.ruled_by().expect("a realm rules here");
        (w, realm)
    }

    fn ruler(w: &World, realm: FactionId) -> PersonId {
        w.world_map.factions[usize::from(realm)]
            .ruler
            .expect("ruled")
    }

    /// Passes days until the ruler is one of the colony.
    fn wait(w: &mut World) -> CitizenId {
        for _ in 0..SEASON_TICKS / DAY_TICKS {
            if let Some(id) = w.resident_ruler() {
                return id;
            }
            w.tick += DAY_TICKS;
            w.pass_day();
        }
        panic!("no ruler within a season");
    }

    #[test]
    fn a_capital_sees_its_ruler_come_sit_ask_die_and_the_heir_follow() {
        let (mut w, realm) = capital();
        let first = ruler(&w, realm);
        w.send_first_ruler();
        let (mut sat, mut asked) = (None, false);
        for day in 1..=2 * SEASON_TICKS / DAY_TICKS {
            w.tick = day * DAY_TICKS;
            w.pass_day();
            let Some(id) = w.resident_ruler() else {
                continue;
            };
            let person = w.citizens.get(id).and_then(|c| c.person);
            if person == Some(first) {
                assert_eq!(w.noble(), Some(id));
                assert_eq!(w.noble_title(), "Monarch");
                assert!(w.bedroom_of(id).is_some());
                sat = Some(id);
                if w.demand().is_some() {
                    asked = true;
                    w.kill(id, Death::OldAge);
                }
            }
        }
        assert!(sat.is_some() && asked);
        let heir = ruler(&w, realm);
        assert_ne!(heir, first);
        let id = w.resident_ruler().expect("the heir came");
        assert_eq!(w.citizens.get(id).and_then(|c| c.person), Some(heir));
        assert_eq!(w.noble(), Some(id));
        assert_eq!(w.capital_of(), Some(realm));
        let came = (w.events.iter())
            .filter(|e| matches!(e, Event::MonarchArrived { .. }))
            .count();
        assert_eq!(came, 2);
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.capital_of(), Some(realm));
        let hash = w.state_hash();
        w.capital_of = None;
        assert_ne!(w.state_hash(), hash);
    }

    #[test]
    fn a_ruler_wants_a_crown_first_then_rings_and_amulets() {
        use crate::{Ask, ItemKind, WorkshopKind};
        use std::collections::BTreeSet;
        let (mut w, _) = capital();
        assert!(w.court_needs().is_empty());
        let asked = |w: &mut World| {
            let ask = |tick| {
                w.tick = tick;
                match w.ruler_ask() {
                    Some(Ask::Make { kind, total }) => Some((kind, total)),
                    _ => None,
                }
            };
            (0..80).filter_map(ask).collect::<BTreeSet<_>>()
        };
        assert!(asked(&mut w).is_empty());
        let free = w
            .furniture
            .keys()
            .next_back()
            .expect("rooms")
            .offset(0, 3, 0);
        w.place_furniture(
            crate::Area::single(free),
            Furniture::Workshop(WorkshopKind::Jeweler),
        );
        assert_eq!(asked(&mut w), BTreeSet::from([(ItemKind::Crown, 1)]));
        w.make_item(at(1), ItemKind::Crown, crate::material::GOLD, 0, None);
        let want = crate::world::nobles::ADORNMENTS.map(|kind| (kind, 4));
        assert_eq!(asked(&mut w), BTreeSet::from(want));
    }

    #[test]
    fn nobody_sets_out_until_the_rooms_stand_nor_in_a_war() {
        let mut w = realm();
        w.rank = Rank::Capital;
        let all = [CourtNeed::ThroneRoom, CourtNeed::Bedroom, CourtNeed::Table];
        assert_eq!(w.court_needs(), all);
        w.send_first_ruler();
        assert!(w.parties().is_empty());

        rooms(&mut w);
        assert!(w.court_needs().is_empty());
        let realm = w.ruled_by().expect("a realm rules here");
        w.world_map.declared[usize::from(realm)] = true;
        w.send_first_ruler();
        assert!(w.parties().is_empty());
        w.world_map.declared[usize::from(realm)] = false;
        w.send_first_ruler();
        assert_eq!(w.parties()[0].purpose, Purpose::Ruler);
        assert_eq!(w.parties()[0].members[0], ruler(&w, realm));
        w.send_noble();
        assert_eq!(w.parties().len(), 1);
    }

    #[test]
    fn a_lost_room_is_asked_for_and_the_ruler_stays() {
        let (mut w, realm) = capital();
        w.send_first_ruler();
        let id = wait(&mut w);
        w.furniture.remove(&at(1));
        w.demand = None;
        w.make_demand();
        let demand = *w.demand().expect("asked");
        assert_eq!(demand.ask, crate::Ask::Court(CourtNeed::ThroneRoom));
        assert_eq!(demand.realm, realm);
        let standing = w.world_map.standing[usize::from(realm)];
        w.tick = demand.deadline;
        w.judge_demand();
        assert!(w.world_map.standing[usize::from(realm)] < standing);
        w.seat_ruler();
        assert_eq!(w.resident_ruler(), Some(id));
        assert!(w.parties().iter().all(|p| p.purpose != Purpose::Ruler));
    }

    #[test]
    fn a_child_of_the_ruler_born_here_takes_the_seat_at_once() {
        let (mut w, realm) = capital();
        w.world_map.factions[usize::from(realm)].law = crate::SuccessionLaw::Bloodline;
        w.send_first_ruler();
        let id = wait(&mut w);
        let old = w.citizens.get(id).and_then(|c| c.person).expect("a person");
        // The eldest inherits, so the children born before die first.
        for older in w.people.children(old).collect::<Vec<_>>() {
            w.people.die(older, crate::DeathCause::OldAge);
        }
        let child = w.people.birth(old, None, &mut crate::Rng::mixed(1));
        // Long enough for an elf to grow up.
        w.people.year += 100;
        let born = w.add_citizen(at(0), Some(child));
        w.kill(id, Death::OldAge);
        w.succeed_rulers();
        w.seat_ruler();
        assert_eq!(ruler(&w, realm), child);
        assert_eq!(w.noble(), Some(born));
        assert!(w.parties().iter().all(|p| p.purpose != Purpose::Ruler));
    }

    #[test]
    fn older_saves_load_with_no_ruler_and_the_mark_stays_the_last_byte() {
        for used in [false, true] {
            let (mut w, realm) = capital();
            if used {
                w.debug_act(crate::DebugAction::Spawn {
                    at: at(8),
                    animal: None,
                    tame: false,
                });
            }
            let check = |bytes: Vec<u8>, capital: Option<FactionId>| {
                let last = *bytes.last().expect("bytes");
                assert_eq!(crate::save_debug_used(&bytes, last), used);
                let loaded = World::load_bytes(&bytes).expect("loads");
                assert_eq!(loaded.debug_used(), used);
                assert_eq!(loaded.capital_of(), capital);
            };
            check(w.save_bytes_as(89), None);
            check(w.save_bytes_as(90), None);
            w.capital_of = Some(realm);
            check(w.save_bytes(), Some(realm));
        }
    }
}
