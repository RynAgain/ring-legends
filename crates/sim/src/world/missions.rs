//! Missions (see 14). A squad of the colony is sent to a town: it leaves
//! the map as a party, fights the town's defenders off the map as two
//! armies, and walks home with what it won. Members who fall die with a
//! line in the history; the wounded come home hurt. A squad that conquers
//! holds the town for a month, and then the town pays the colony tribute.
//! A warren is never held: a raid that wins there kills every goblin in
//! it, its demon king too, and carries off his artifact with the loot.

use super::squads::Worn;
use super::{CitizenId, World};
use crate::army::{ARMY_MAX, Army, ArmyGoal, clash};
use crate::grievance::Grievance;
use crate::lore::Holder;
use crate::{
    Allegiance, BodyPart, DeathCause, Event, Happened, Home, MissionKind, Party, PartyId, PersonId,
    Pos, Purpose, Rng, SettlementId, Skills, Wound,
};

const MISSION_SALT: u64 = 0x5be0_cd19_137e_2179;
/// Days a conquering squad holds the town before it pays tribute.
pub const CONQUER_DAYS: u8 = 30;
/// Standing lost with the town's realm by sending a squad against it.
const MISSION_ANGER: i8 = -20;
/// Value of goods a raid takes for each adult of the town.
const LOOT_PER_ADULT: u64 = 40;
/// Exhaustion a demand for tribute adds to the war.
const TRIBUTE_TIRES: u8 = 15;
/// Odds a member falls in a battle won and in one lost.
const FALL_WON: f32 = 0.06;
const FALL_LOST: f32 = 0.4;
/// Odds an old orc of the squad falls in any battle, won or lost.
const SEEKER_FALLS: f32 = 0.9;
/// Odds a member who lives is hurt.
const HURT_ODDS: f32 = 0.35;
/// Share of the town's adults that fall in a battle won and in one lost.
const TOWN_FALLS_WON: f32 = 0.3;
const TOWN_FALLS_LOST: f32 = 0.08;
/// Damage points of a wound got on a mission.
const WOUND_DAMAGE: u8 = 3;

/// What a member took away: the arms they wore and their skills.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kit {
    pub person: PersonId,
    pub worn: Vec<Worn>,
    pub skills: Skills,
}

/// A squad away on a mission, kept by the party that carries it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Mission {
    pub party: PartyId,
    pub town: SettlementId,
    pub kind: MissionKind,
    /// Name of the squad they rejoin on coming home.
    pub squad: String,
    /// Fighting strength they set out with.
    pub strength: u16,
    pub kit: Vec<Kit>,
    pub fought: bool,
    pub won: bool,
    /// Days of the occupation left, for a conquest.
    pub stay_left: u8,
    /// Value of the goods they bring home.
    pub loot: u64,
    pub captive: Option<PersonId>,
    pub wounded: Vec<PersonId>,
    pub fallen: u8,
}

impl Mission {
    /// What the mission is doing, for the panel.
    pub fn state(&self) -> &'static str {
        match (self.fought, self.won) {
            (false, _) => "on the way",
            (true, true) if self.stay_left > 0 => "holding the town",
            (true, true) => "coming home",
            (true, false) => "beaten, coming home",
        }
    }
}

impl World {
    pub fn missions(&self) -> &[Mission] {
        &self.missions
    }

    /// The route to the town and the entry tile on the colony's map, when
    /// there is a way.
    fn mission_way(&self, town: SettlementId) -> Option<Vec<(u32, u32)>> {
        let t = self.world_map.settlements.get(usize::from(town))?;
        let route = self.world_map.route(self.world_map.site, (t.x, t.y))?;
        (route.len() >= 2 && self.entry(route[1]).is_some()).then_some(route)
    }

    /// Why the squad cannot be sent to the town on this mission, if so.
    pub fn mission_blocked(
        &self,
        squad: usize,
        town: SettlementId,
        kind: MissionKind,
    ) -> Option<&'static str> {
        let Some(s) = self.squads.get(squad) else {
            return Some("No squad");
        };
        if self.lost {
            return Some("The colony is lost");
        }
        if s.members.is_empty() {
            return Some("Squad has no members");
        }
        if self.missions.iter().any(|m| m.squad == s.name) {
            return Some("Squad is away");
        }
        if self.citizens.len() <= s.members.len() {
            return Some("Needs a citizen to stay");
        }
        let map = &self.world_map;
        let Some(t) = map.settlements.get(usize::from(town)) else {
            return Some("No such town");
        };
        if !matches!(map.days_away.get(usize::from(town)), Some(Some(_))) {
            return Some("Across water");
        }
        if self.mission_way(town).is_none() {
            return Some("No way there");
        }
        let faction = t.faction;
        match kind {
            MissionKind::Raid if map.treaties.iter().any(|t| t.faction == faction) => {
                Some("Has a treaty")
            }
            MissionKind::Raid => None,
            MissionKind::Conquer if t.kind.is_goblin() => Some("Warrens are razed, not held"),
            MissionKind::Tribute | MissionKind::Conquer if !self.at_war_with(faction) => {
                Some("Needs a war")
            }
            MissionKind::Conquer if map.tributaries.iter().any(|t| t.town == town) => {
                Some("Already pays tribute")
            }
            MissionKind::Tribute | MissionKind::Conquer => None,
            MissionKind::Rescue if !self.kidnapped.iter().any(|c| c.by == town) => {
                Some("Holds no captive")
            }
            MissionKind::Rescue => None,
            MissionKind::Recover
                if self.artifact_at(town).is_none() && !self.ring_lies_at(town) =>
            {
                Some("Holds no artifact")
            }
            MissionKind::Recover => None,
        }
    }

    /// An artifact the town holds, by its index.
    pub fn artifact_at(&self, town: SettlementId) -> Option<usize> {
        self.people
            .lore
            .artifacts
            .iter()
            .position(|a| a.holder == Holder::Place(town))
    }

    /// The squad leaves the map at once, as a party bound for the town.
    pub(super) fn send_mission(&mut self, squad: usize, town: SettlementId, kind: MissionKind) {
        if self.mission_blocked(squad, town, kind).is_some() {
            return;
        }
        let route = self.mission_way(town).expect("not blocked");
        let name = self.squads[squad].name.clone();
        let (mut people, mut kit, mut strength) = (Vec::new(), Vec::new(), 0.0);
        for cid in self.squads[squad].members.clone() {
            let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
                continue;
            };
            let c = self.citizens.get_mut(cid).expect("live");
            let worn = std::mem::take(&mut c.arms.worn);
            strength += 1.0 + 0.3 * worn.len() as f32 + 0.1 * f32::from(c.skills.fighting());
            kit.push(Kit {
                person,
                worn,
                skills: c.skills,
            });
            people.push(person);
            self.take_off_map(cid);
        }
        let party = self.world_map.next_party;
        self.missions.push(Mission {
            party,
            town,
            kind,
            squad: name,
            strength: strength.round() as u16,
            kit,
            fought: false,
            won: false,
            stay_left: 0,
            loot: 0,
            captive: None,
            wounded: Vec::new(),
            fallen: 0,
        });
        self.reach_version += 1;
        self.set_out(Purpose::Mission(kind), people, town, route);
        let faction = self.world_map.settlements[usize::from(town)].faction;
        self.add_standing(faction, MISSION_ANGER);
    }

    pub(super) fn take_off_map(&mut self, cid: CitizenId) {
        self.abandon(cid);
        self.shed(cid, |_| false);
        self.leave_squad(cid);
        self.disown(cid);
        self.forget_crafter(cid);
        self.drop_ring(cid);
        self.unpack(cid);
        self.citizens.remove(cid);
    }

    /// The party is at the town: it fights on the first day, and a
    /// conquering party that won stays on until the month is out.
    pub(super) fn mission_arrives(&mut self, mut party: Party) {
        let Some(i) = self.missions.iter().position(|m| m.party == party.id) else {
            party.turn_back(&self.world_map);
            self.world_map.parties.push(party);
            return;
        };
        let first = !self.missions[i].fought;
        if first {
            self.mission_fight(i, &mut party);
        }
        if party.members.is_empty() {
            self.missions.remove(i);
            return;
        }
        let m = &mut self.missions[i];
        let (town, kind) = (m.town, m.kind);
        if kind == MissionKind::Conquer && m.won {
            if !first {
                m.stay_left = m.stay_left.saturating_sub(1);
            }
            if m.stay_left > 0 {
                self.world_map.parties.push(party);
                return;
            }
            self.mark_tributary(town);
            self.mission_done(i, &party);
        }
        party.turn_back(&self.world_map);
        self.world_map.parties.push(party);
    }

    fn mission_done(&mut self, i: usize, party: &Party) {
        let m = self.missions[i].clone();
        self.chronicle(Happened::MissionDone {
            kind: m.kind,
            town: m.town,
            won: m.won,
            fallen: m.fallen,
        });
        self.events.push(Event::MissionFought {
            party: party.id,
            town: m.town,
            kind: m.kind,
            won: m.won,
            fallen: m.fallen,
        });
    }

    fn mission_fight(&mut self, i: usize, party: &mut Party) {
        let (town, kind) = (self.missions[i].town, self.missions[i].kind);
        let faction = self.world_map.settlements[usize::from(town)].faction;
        let adults = self.people.adults_at(Home::Town(town));
        let defenders = (adults.len() / 2 + 2).min(usize::from(ARMY_MAX));
        let goal = match kind {
            MissionKind::Raid | MissionKind::Tribute => ArmyGoal::Loot,
            MissionKind::Rescue => ArmyGoal::Capture,
            MissionKind::Recover => ArmyGoal::Artifact,
            MissionKind::Conquer => ArmyGoal::Conquer,
        };
        let mut attack = Army::new(goal, usize::from(self.missions[i].strength));
        let mut defend = Army::new(ArmyGoal::Destroy, defenders);
        let mut rng =
            Rng::mixed(self.tick ^ MISSION_SALT ^ u64::from(party.id).wrapping_mul(0x9E37_79B9));
        let result = clash(&mut attack, &mut defend, &mut rng);
        let won = result.attacker_won;
        let fall = match (won, result.decisive) {
            (true, true) => FALL_WON / 2.0,
            (true, false) => FALL_WON,
            (false, _) => FALL_LOST,
        };
        self.members_fall(i, party, fall, &mut rng);
        let town_fell = self.town_falls(faction, &adults, won, &mut rng);
        let survivors = defenders.saturating_sub(town_fell) as u16;
        self.war_battle(town, defenders as u16, survivors, 0);
        self.missions[i].fought = true;
        self.missions[i].won = won;
        if won {
            self.mission_wins(i, party, adults.len());
        }
        let conquering = won && kind == MissionKind::Conquer && !party.members.is_empty();
        if conquering {
            self.missions[i].stay_left = CONQUER_DAYS;
        } else {
            self.mission_done(i, party);
        }
    }

    /// Members fall, or live and are hurt; a squad that wins keeps one.
    fn members_fall(&mut self, i: usize, party: &mut Party, odds: f32, rng: &mut Rng) {
        let (town, kind) = (self.missions[i].town, self.missions[i].kind);
        let mut dead = Vec::new();
        for &p in &party.members {
            let seeker = self.person_seeks(p);
            if rng.chance(if seeker { odds.max(SEEKER_FALLS) } else { odds }) {
                dead.push(p);
            } else if rng.chance(HURT_ODDS) {
                self.missions[i].wounded.push(p);
            }
        }
        if odds < FALL_LOST && dead.len() == party.members.len() {
            dead.pop();
        }
        for p in dead {
            let seeker = self.person_seeks(p);
            self.leave_to_home(p);
            self.people.die(p, DeathCause::Expedition);
            if seeker {
                self.chronicle(Happened::SoughtDeath {
                    person: p,
                    against: None,
                });
            }
            self.chronicle(Happened::MissionFallen {
                person: p,
                town,
                kind,
            });
            party.members.retain(|&m| m != p);
            let m = &mut self.missions[i];
            m.kit.retain(|k| k.person != p);
            m.wounded.retain(|&w| w != p);
            m.fallen += 1;
        }
    }

    /// Adults of the town fall; its ruler is spared. Returns how many.
    fn town_falls(
        &mut self,
        faction: crate::FactionId,
        adults: &[PersonId],
        won: bool,
        rng: &mut Rng,
    ) -> usize {
        let ruler = self.world_map.factions[usize::from(faction)].ruler;
        let mut pool: Vec<PersonId> = adults
            .iter()
            .copied()
            .filter(|&p| Some(p) != ruler)
            .collect();
        let share = if won { TOWN_FALLS_WON } else { TOWN_FALLS_LOST };
        let count = ((adults.len() as f32 * share).round() as usize).min(pool.len());
        for _ in 0..count {
            let at = rng.range_i32(0, pool.len() as i32) as usize;
            let dead = pool.remove(at);
            self.people.die(dead, DeathCause::Sacked);
            self.slew(faction, dead);
        }
        count
    }

    /// What a won battle brings, by the kind of mission.
    fn mission_wins(&mut self, i: usize, party: &mut Party, adults: usize) {
        let (town, kind) = (self.missions[i].town, self.missions[i].kind);
        let faction = self.world_map.settlements[usize::from(town)].faction;
        match kind {
            MissionKind::Raid => {
                if !self.world_map.settlements[usize::from(town)]
                    .kind
                    .is_goblin()
                {
                    self.wronged(faction, Grievance::Raid { town });
                }
                self.missions[i].loot = adults as u64 * LOOT_PER_ADULT;
                if self.world_map.settlements[usize::from(town)]
                    .kind
                    .is_goblin()
                {
                    self.exterminate(town, party.members.first().copied());
                }
            }
            MissionKind::Tribute => {
                self.wronged(faction, Grievance::Tribute { town });
                let tired = self.world_map.war_with(faction).map_or(0, |w| w.exhaustion);
                self.missions[i].loot = self.war_base() * (50 + u64::from(tired)) / 100;
                self.tire_war(faction, TRIBUTE_TIRES);
            }
            MissionKind::Rescue => {
                let at = self.kidnapped.iter().position(|c| c.by == town);
                if let Some(c) = at.map(|at| self.kidnapped.remove(at)) {
                    self.people
                        .resettle(c.person, Home::Road, Allegiance::Colony);
                    party.members.push(c.person);
                    self.missions[i].captive = Some(c.person);
                }
            }
            MissionKind::Recover => {
                if let (Some(a), Some(&holder)) = (self.artifact_at(town), party.members.first()) {
                    self.people.lore.artifacts[a].holder = Holder::Person(holder);
                    let artifact = a as u16;
                    self.wronged(faction, Grievance::Artifact { artifact });
                }
            }
            MissionKind::Conquer => {}
        }
    }

    /// Every goblin of the warren `town` dies. The demon king among them is
    /// written slain by `hero`, who takes what he held.
    fn exterminate(&mut self, town: SettlementId, hero: Option<PersonId>) {
        for p in self.people.living() {
            let q = self.people.get(p);
            if q.home != Home::Town(town) || q.allegiance == Allegiance::Colony {
                continue;
            }
            let demon = q.demon;
            let by = hero.filter(|_| demon);
            self.people.die(p, DeathCause::Slain { by });
            let Some(hero) = by else {
                continue;
            };
            self.chronicle(Happened::HeroSlewDemon { hero, demon: p });
            for a in &mut self.people.lore.artifacts {
                if a.holder == Holder::Person(p) {
                    a.holder = Holder::Person(hero);
                }
            }
        }
    }

    fn tire_war(&mut self, faction: crate::FactionId, by: u8) {
        if let Some(w) = self
            .world_map
            .wars
            .iter_mut()
            .find(|w| w.faction == faction)
        {
            w.exhaustion = w.exhaustion.saturating_add(by).min(100);
        }
    }

    /// The squad walks onto the map with what it won, and rejoins.
    pub(super) fn mission_returns(&mut self, party: &Party, at: Pos) {
        let Some(i) = self.missions.iter().position(|m| m.party == party.id) else {
            self.welcome_party_home(party, at);
            return;
        };
        let m = self.missions.remove(i);
        for &p in &party.members {
            self.spawn_person(at, p);
            self.restore_member(&m, p);
        }
        self.receive_goods(m.loot);
        if m.kind == MissionKind::Raid && m.won {
            for &p in &party.members {
                self.loot_artifacts(p, at);
            }
        }
        if m.kind == MissionKind::Recover && m.won {
            self.bring_ring_home(m.town, at);
        }
        self.events.push(Event::MissionReturned {
            town: m.town,
            kind: m.kind,
            won: m.won,
            fallen: m.fallen,
            at,
        });
    }

    fn welcome_party_home(&mut self, party: &Party, at: Pos) {
        for &p in &party.members {
            self.spawn_person(at, p);
        }
    }

    /// Gives a returned member back their arms, skills and squad, and
    /// their wound if they got one.
    fn restore_member(&mut self, m: &Mission, person: PersonId) {
        let Some(cid) = self
            .citizens
            .iter()
            .find(|(_, c)| c.person == Some(person))
            .map(|(id, _)| id)
        else {
            return;
        };
        if let Some(k) = m.kit.iter().find(|k| k.person == person) {
            let c = self.citizens.get_mut(cid).expect("live");
            c.arms.worn = k.worn.clone();
            c.skills = k.skills;
            if let Some(s) = self.squads.iter().position(|s| s.name == m.squad) {
                self.join_squad(s, cid);
            }
        }
        if m.wounded.contains(&person) {
            let c = self.citizens.get_mut(cid).expect("live");
            c.body.hurt_part(BodyPart::Torso, Wound::Cut, WOUND_DAMAGE);
        }
    }

    pub(super) fn hash_missions(&self, h: &mut super::Fnv) {
        for m in &self.missions {
            h.write(u64::from(m.party));
            h.write(u64::from(m.town) << 8 | m.kind as u64);
            h.write(u64::from(m.strength));
            h.write(u64::from(m.fought) << 1 | u64::from(m.won));
            h.write(u64::from(m.stay_left) << 8 | u64::from(m.fallen));
            h.write(m.loot);
            h.write(m.captive.map_or(u64::MAX, u64::from));
            for k in &m.kit {
                h.write(u64::from(k.person));
                h.write(k.worn.len() as u64);
                h.write(k.skills.hash_word());
            }
            for &w in &m.wounded {
                h.write(u64::from(w));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fight::tests::scene;
    use super::*;
    use crate::Death;

    #[test]
    fn a_won_raid_on_a_warren_kills_every_goblin_and_takes_the_demons_artifact() {
        let mut w = scene(2, 0);
        let seat = w
            .world_map
            .factions
            .iter()
            .find(|f| f.is_warren() && f.ruler.is_some_and(|r| w.people.get(r).alive()))
            .map(|f| f.towns[0])
            .expect("a warren with its demon");
        let demon = w.world_map.factions
            [usize::from(w.world_map.settlements[usize::from(seat)].faction)]
        .ruler
        .expect("a demon");
        let held = |w: &World, who: PersonId| {
            w.people
                .lore
                .artifacts
                .iter()
                .position(|a| a.holder == Holder::Person(who))
        };
        let artifact = held(&w, demon).expect("a demon king holds an artifact");
        let hero = w
            .citizens
            .iter()
            .find_map(|(_, c)| c.person)
            .expect("a citizen");
        let brood: Vec<_> = w
            .people
            .living()
            .into_iter()
            .filter(|&p| p != demon && w.people.get(p).home == Home::Town(seat))
            .collect();
        w.exterminate(seat, Some(hero));
        assert!(!w.people.get(demon).alive());
        assert_eq!(
            w.people.get(demon).cause,
            Some(DeathCause::Slain { by: Some(hero) })
        );
        for p in brood {
            let q = w.people.get(p);
            assert_eq!(q.cause, q.gone.map(|_| DeathCause::Slain { by: None }));
        }
        assert!(
            w.people
                .living()
                .iter()
                .all(|&p| w.people.get(p).home != Home::Town(seat))
        );
        assert_eq!(held(&w, hero), Some(artifact));
        let slew = w
            .people
            .history
            .entries()
            .iter()
            .any(|e| e.what == Happened::HeroSlewDemon { hero, demon });
        assert!(slew, "the hero is written in the history");
    }

    #[test]
    fn the_adults_who_fall_when_a_town_is_taken_died_sacked_and_the_ruler_lives() {
        let mut w = scene(2, 0);
        let faction = w
            .world_map
            .factions
            .iter()
            .position(|f| !f.is_warren() && f.ruler.is_some())
            .expect("a town realm") as crate::FactionId;
        let town = w.world_map.factions[usize::from(faction)].towns[0];
        let adults = w.people.adults_at(Home::Town(town));
        let ruler = w.world_map.factions[usize::from(faction)].ruler;
        let n = w.town_falls(faction, &adults, true, &mut Rng::new(3));
        assert!(n > 0);
        let fell: Vec<_> = adults
            .iter()
            .filter(|&&p| w.people.get(p).cause == Some(DeathCause::Sacked))
            .collect();
        assert_eq!(fell.len(), n);
        assert!(ruler.is_none_or(|r| w.people.get(r).alive()));
    }

    #[test]
    fn a_citizen_who_dies_in_the_colony_keeps_the_colonys_cause() {
        let mut w = scene(2, 0);
        let (cid, person) = w
            .citizens
            .iter()
            .find_map(|(id, c)| c.person.map(|p| (id, p)))
            .expect("a citizen");
        w.kill(cid, Death::Fire);
        assert_eq!(
            w.people.get(person).cause,
            Some(DeathCause::Colony(Death::Fire))
        );
    }

    /// A squad of `n` people of `folk` and `age`, as the colony's raid
    /// mission, falling at `odds`. Returns how many fell and how many
    /// deaths sought were told.
    fn squad_falls(folk: crate::Folk, age: i32, n: usize, odds: f32) -> (usize, usize) {
        let mut w = scene(0, 0);
        let town = (1..w.world_map.settlements.len() as crate::SettlementId)
            .find(|&t| w.people.adults_at(Home::Town(t)).len() >= n + 2)
            .expect("a populous town");
        let members: Vec<_> = w.people.adults_at(Home::Town(town))[..n].to_vec();
        for &p in &members {
            w.people.set_folk(p, folk);
            w.people.set_age(p, age);
        }
        let route = vec![(0, 0), (1, 0)];
        let mut party = Party::new(0, Purpose::Raid, members.clone(), town, route, &w.world_map);
        w.missions.push(Mission {
            party: 0,
            town,
            kind: MissionKind::Raid,
            squad: String::new(),
            strength: 1,
            kit: Vec::new(),
            fought: false,
            won: false,
            stay_left: 0,
            loot: 0,
            captive: None,
            wounded: Vec::new(),
            fallen: 0,
        });
        w.members_fall(0, &mut party, odds, &mut Rng::new(5));
        let told = w
            .people
            .history
            .entries()
            .iter()
            .filter(|e| matches!(e.what, Happened::SoughtDeath { .. }))
            .count();
        (n - party.members.len(), told)
    }

    #[test]
    fn old_orcs_of_a_squad_fall_in_any_battle_and_are_told_as_deaths_sought() {
        let (fell, told) = squad_falls(crate::Folk::Orc, 46, 20, 0.0);
        assert!((16..=19).contains(&fell), "{fell}");
        assert_eq!(told, fell);
        let (fell, told) = squad_falls(crate::Folk::Orc, 46, 20, FALL_WON);
        assert!((16..=19).contains(&fell), "{fell}");
        assert_eq!(told, fell);
        assert_eq!(squad_falls(crate::Folk::Orc, 44, 20, 0.0), (0, 0));
        assert_eq!(squad_falls(crate::Folk::Men, 69, 20, 0.0), (0, 0));
        let (fell, told) = squad_falls(crate::Folk::Men, 30, 20, FALL_LOST);
        assert!(fell > 0 && told == 0, "{fell} {told}");
    }

    #[test]
    fn members_who_fall_die_on_the_mission_and_leave_the_party() {
        let mut w = scene(2, 0);
        let town = w.world_map.factions[0].towns[0];
        let band: Vec<PersonId> = w
            .people
            .adults_at(Home::Town(town))
            .into_iter()
            .take(3)
            .collect();
        assert_eq!(band.len(), 3);
        let kind = MissionKind::Raid;
        w.missions.push(Mission {
            party: 1,
            town,
            kind,
            squad: String::new(),
            strength: 3,
            kit: Vec::new(),
            fought: false,
            won: false,
            stay_left: 0,
            loot: 0,
            captive: None,
            wounded: Vec::new(),
            fallen: 0,
        });
        let mut party = Party::new(
            1,
            Purpose::Mission(kind),
            band.clone(),
            town,
            Vec::new(),
            &w.world_map,
        );
        w.members_fall(0, &mut party, 1.0, &mut Rng::new(5));
        assert!(party.members.is_empty());
        assert_eq!(w.missions[0].fallen, 3);
        for p in band {
            assert_eq!(w.people.get(p).cause, Some(DeathCause::Expedition));
        }
    }
}
