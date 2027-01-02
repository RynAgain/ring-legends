//! The actions of the Debug panel. Events start through the code that
//! starts them in play, without waiting for their odds, and every action
//! marks the fort's save.

use serde::{Deserialize, Serialize};

use super::mechanism::Held;
use super::{Expecting, Mech, Weather, travel};
use crate::{
    Area, Command, DAY_TICKS, Death, DeathCause, DigKind, Home, ItemKind, LifeStage, MaterialId,
    Need, PersonId, Pos, Rng, SettlementId, Species, TreatyKind,
};

const DEBUG_SALT: u64 = 0x9e6c_63d0_876a_68e5;
/// The most loose things one action makes.
const MOST_ITEMS: u16 = 100;
/// Passes of finishing work, for digs that follow a vein and blueprints
/// that wait on a dig.
const FINISH_PASSES: usize = 100;

/// An event the panel can start at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugEvent {
    Raid,
    Siege,
    GreatBeast,
    Demon,
    Caravan,
    Newcomers,
    StrangeMood,
    Rain,
    Snow,
    ClearSky,
    Theft,
    Assault,
    Birth,
    Election,
}

impl DebugEvent {
    pub const ALL: [DebugEvent; 14] = [
        DebugEvent::Raid,
        DebugEvent::Siege,
        DebugEvent::GreatBeast,
        DebugEvent::Demon,
        DebugEvent::Caravan,
        DebugEvent::Newcomers,
        DebugEvent::StrangeMood,
        DebugEvent::Rain,
        DebugEvent::Snow,
        DebugEvent::ClearSky,
        DebugEvent::Theft,
        DebugEvent::Assault,
        DebugEvent::Birth,
        DebugEvent::Election,
    ];

    pub fn name(self) -> &'static str {
        match self {
            DebugEvent::Raid => "Raid",
            DebugEvent::Siege => "Siege",
            DebugEvent::GreatBeast => "Great beast",
            DebugEvent::Demon => "Demon",
            DebugEvent::Caravan => "Caravan",
            DebugEvent::Newcomers => "Newcomers",
            DebugEvent::StrangeMood => "Strange mood",
            DebugEvent::Rain => "Rain",
            DebugEvent::Snow => "Snow",
            DebugEvent::ClearSky => "Clear sky",
            DebugEvent::Theft => "Theft",
            DebugEvent::Assault => "Assault",
            DebugEvent::Birth => "Birth",
            DebugEvent::Election => "Election",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugAction {
    Event(DebugEvent),
    /// A new citizen, or with `animal` an animal of that species.
    Spawn {
        at: Pos,
        animal: Option<Species>,
        tame: bool,
    },
    Goods {
        at: Pos,
        material: MaterialId,
        amount: u16,
    },
    Items {
        at: Pos,
        kind: ItemKind,
        material: MaterialId,
        count: u16,
    },
    /// Every citizen, animal, raider and monster in the area is made whole.
    Heal {
        area: Area,
    },
    /// Every person and animal in the area dies.
    Kill {
        area: Area,
    },
    Skill {
        citizen: crate::CitizenId,
        /// Index into [`crate::skills::LABORS`].
        labor: u8,
        level: u8,
    },
    Need {
        citizen: crate::CitizenId,
        need: Need,
        value: u16,
    },
    /// Sets stress and forgets every thought and sulk.
    Stress {
        citizen: crate::CitizenId,
        stress: u16,
    },
    Fire {
        area: Area,
        on: bool,
    },
    Water {
        area: Area,
        on: bool,
    },
    Magma {
        area: Area,
        on: bool,
    },
    /// Finishes every designated dig and building site.
    FinishWork,
    /// Shows the whole map.
    Reveal,
    /// Time is about to be run ahead. It only marks the fort.
    Jump,
}

/// What the Debug panel leaves in a save. The load list reads `used` from
/// the last byte, where the save writes it once more.
#[derive(Default, Serialize, Deserialize, Hash)]
pub(super) struct DebugState {
    /// A day and the weather forced on it.
    sky: Option<(u64, Weather)>,
    used: bool,
}

impl DebugState {
    pub(super) fn sky_on(&self, day: u64) -> Option<Weather> {
        self.sky.filter(|&(d, _)| d == day).map(|(_, w)| w)
    }
}

impl super::World {
    /// Whether a debug action was ever used in this fort.
    pub fn debug_used(&self) -> bool {
        self.debug.used
    }

    pub(super) fn debug_act(&mut self, action: DebugAction) {
        if let DebugAction::Event(event) = action
            && self.debug_blocked(event).is_some()
        {
            return;
        }
        self.debug.used = true;
        match action {
            DebugAction::Event(event) => self.debug_event(event),
            DebugAction::Spawn { at, animal, tame } => match animal {
                None => self.apply(Command::SpawnCitizen { at }),
                Some(species) => self.spawn_animal(at, species, tame),
            },
            DebugAction::Goods {
                at,
                material,
                amount,
            } => self.apply(Command::AddGoods {
                at,
                material,
                amount,
            }),
            DebugAction::Items {
                at,
                kind,
                material,
                count,
            } => {
                for _ in 0..count.min(MOST_ITEMS) {
                    self.apply(Command::AddItem { at, kind, material });
                }
            }
            DebugAction::Heal { area } => self.debug_heal(area),
            DebugAction::Kill { area } => self.debug_kill(area),
            DebugAction::Skill {
                citizen,
                labor,
                level,
            } => {
                if let Some(c) = self.citizens.get_mut(citizen) {
                    c.skills.set_level(usize::from(labor), level);
                }
            }
            DebugAction::Need {
                citizen,
                need,
                value,
            } => {
                if let Some(c) = self.citizens.get_mut(citizen) {
                    c.needs.set(need, value);
                }
            }
            DebugAction::Stress { citizen, stress } => {
                if let Some(c) = self.citizens.get_mut(citizen) {
                    c.feelings.stress = stress.min(super::mood::STRESS_MAX);
                    c.feelings.sulk = 0;
                    c.feelings.thoughts.clear();
                }
            }
            DebugAction::Fire { area, on } => self.light_fire(area, on),
            DebugAction::Water { area, on } => self.pour_water(area, on),
            DebugAction::Magma { area, on } => self.pour_magma(area, on),
            DebugAction::FinishWork => self.debug_finish_work(),
            DebugAction::Reveal => self.debug_reveal(),
            DebugAction::Jump => {}
        }
    }

    /// Why `event` cannot happen now.
    pub fn debug_blocked(&self, event: DebugEvent) -> Option<&'static str> {
        if self.lost {
            return Some("the fort has fallen");
        }
        if self.citizens.is_empty() {
            return Some("nobody in the fort");
        }
        let none = |ok: bool, why: &'static str| (!ok).then_some(why);
        match event {
            DebugEvent::Raid | DebugEvent::Siege if self.raid_out() => {
                Some("a raid is already out")
            }
            DebugEvent::Raid => none(
                self.debug_raiders(false).is_some(),
                "no town can field a band",
            ),
            DebugEvent::Siege => none(self.debug_raiders(true).is_some(), "no town is big enough"),
            DebugEvent::Caravan | DebugEvent::Newcomers if self.under_raid() => {
                Some("the fort is under raid")
            }
            DebugEvent::Caravan | DebugEvent::Newcomers => none(
                self.debug_travellers().is_some(),
                "no town can reach the fort",
            ),
            DebugEvent::GreatBeast if self.monsters.great_here() => {
                Some("a great beast is already here")
            }
            DebugEvent::GreatBeast => {
                none(self.beast_to_call().is_some(), "no great beast is loose")
            }
            DebugEvent::Demon if !self.demon_sleeps() => Some("the deep is already broken"),
            DebugEvent::Demon => none(self.deep_ground().is_some(), "the deep is not dug open"),
            DebugEvent::StrangeMood if self.relics.strange.is_some() => {
                Some("a strange mood is already on")
            }
            DebugEvent::StrangeMood => none(
                !self.mood_candidates().is_empty(),
                "no skilled smith or crafter",
            ),
            DebugEvent::Rain | DebugEvent::Snow | DebugEvent::ClearSky => {
                if self.climate().is_none() {
                    Some("no climate here")
                } else {
                    none(self.weather() != sky_of(event), "already so")
                }
            }
            DebugEvent::Theft => none(self.debug_thief().is_some(), "nobody is near stored goods"),
            DebugEvent::Assault => none(
                self.debug_assault().is_some(),
                "no two people are close enough",
            ),
            DebugEvent::Birth => none(self.debug_mother().is_some(), "no adult can have a child"),
            DebugEvent::Election => none(
                self.citizens
                    .iter()
                    .any(|(id, _)| self.stage_of(id) >= LifeStage::Adult),
                "no adult can vote",
            ),
        }
    }

    /// Starts an event [`Self::debug_blocked`] lets through.
    fn debug_event(&mut self, event: DebugEvent) {
        let mut rng = Rng::mixed(self.tick ^ DEBUG_SALT);
        match event {
            DebugEvent::Raid | DebugEvent::Siege => {
                let siege = event == DebugEvent::Siege;
                let Some(from) = self.debug_raiders(siege) else {
                    return;
                };
                let adults = self.people.adults_at(Home::Town(from));
                let size = match self.siege_size(adults.len()).filter(|_| siege) {
                    Some(size) => size,
                    None => (adults.len() / super::RAID_SHARE).clamp(2, super::RAID_MAX),
                };
                if self.send_band(from, adults, size) {
                    self.arrive_now();
                }
            }
            DebugEvent::Caravan | DebugEvent::Newcomers => {
                let Some((town, route)) = self.debug_travellers() else {
                    return;
                };
                let adults = self.people.adults_at(Home::Town(town));
                let pick = adults[rng.range_i32(0, adults.len() as i32) as usize];
                if event == DebugEvent::Caravan {
                    self.set_out(super::Purpose::Caravan, vec![pick], town, route);
                } else {
                    let mut members = self.people.family(pick);
                    members.truncate(travel::MIGRANT_MAX);
                    self.set_out(super::Purpose::Migrants, members, town, route);
                }
                let waiting = self.petitions.len();
                self.arrive_now();
                // Called newcomers ask now, not at the season's end.
                if self.petitions.len() > waiting {
                    self.ask(waiting);
                }
            }
            DebugEvent::GreatBeast => {
                if let Some((beast, at)) = self.beast_to_call() {
                    self.beast_arrives(beast, at);
                }
            }
            DebugEvent::Demon => {
                if let Some(at) = self.deep_ground() {
                    self.wake_demon(at);
                }
            }
            DebugEvent::StrangeMood => {
                let moved = self.mood_candidates();
                let (citizen, person) = moved[rng.range_i32(0, moved.len() as i32) as usize];
                self.strike_mood(citizen, person, &mut rng);
            }
            DebugEvent::Rain | DebugEvent::Snow | DebugEvent::ClearSky => {
                self.debug.sky = Some((self.tick / DAY_TICKS, sky_of(event)));
            }
            DebugEvent::Theft => {
                if let Some(thief) = self.debug_thief() {
                    self.steal(thief);
                }
            }
            DebugEvent::Assault => {
                if let Some(culprit) = self.debug_assault() {
                    self.strike_nearest(culprit);
                }
            }
            DebugEvent::Birth => {
                if let Some((mother, person, expecting)) = self.debug_mother() {
                    self.deliver_baby(mother, person, expecting, &mut rng);
                }
            }
            DebugEvent::Election => self.elect_now(),
        }
    }

    /// The party just set out arrives at once.
    fn arrive_now(&mut self) {
        let mut party = self.world_map.parties.pop().expect("just set out");
        party.leg = party.route.len();
        party.days_left = 0;
        self.arrive_party(party);
    }

    /// The town a called raid comes from: a hostile one if any can field
    /// it, else the nearest that can.
    fn debug_raiders(&self, siege: bool) -> Option<SettlementId> {
        let map = &self.world_map;
        let hostile = self.raid_sources();
        let mut towns: Vec<(bool, u32, SettlementId)> = (0..map.settlements.len() as SettlementId)
            .filter_map(|t| Some((!hostile.contains(&t), map.days_away[usize::from(t)]?, t)))
            .collect();
        towns.sort_unstable();
        towns.into_iter().map(|(_, _, t)| t).find(|&t| {
            let adults = self.people.adults_at(Home::Town(t)).len();
            if siege {
                self.siege_size(adults).is_some()
            } else {
                adults >= super::RAID_MIN_ADULTS
            }
        })
    }

    /// The town a called caravan or newcomers come from, and their way: a
    /// trading one first, then the nearest.
    fn debug_travellers(&self) -> Option<(SettlementId, Vec<(u32, u32)>)> {
        let map = &self.world_map;
        let mut towns: Vec<(bool, u32, SettlementId)> = (0..map.settlements.len() as SettlementId)
            .filter_map(|t| {
                let faction = map.settlements[usize::from(t)].faction;
                let trades = map
                    .treaties
                    .iter()
                    .any(|x| x.faction == faction && x.kind == TreatyKind::Trade);
                let days = map.days_away[usize::from(t)]?;
                (!map.declared(faction)).then_some((!trades, days, t))
            })
            .collect();
        towns.sort_unstable();
        towns.into_iter().find_map(|(_, _, t)| {
            if self.people.adults_at(Home::Town(t)).is_empty() {
                return None;
            }
            let town = &map.settlements[usize::from(t)];
            let route = map.route((town.x, town.y), map.site)?;
            (route.len() >= 2).then_some((t, route))
        })
    }

    fn debug_thief(&self) -> Option<crate::CitizenId> {
        self.citizens
            .iter()
            .find(|&(id, c)| {
                self.stage_of(id) >= LifeStage::Adult && self.theft_target(c.pos).is_some()
            })
            .map(|(id, _)| id)
    }

    fn debug_assault(&self) -> Option<crate::CitizenId> {
        self.citizens
            .iter()
            .find(|&(id, c)| {
                self.stage_of(id) >= LifeStage::Adult
                    && !self.is_keeper(id)
                    && self.victim_near(id, c.pos).is_some()
            })
            .map(|(id, _)| id)
    }

    /// Whoever is carrying a child, else one who could be.
    fn debug_mother(&self) -> Option<(crate::CitizenId, PersonId, Expecting)> {
        let folk = || {
            self.citizens
                .iter()
                .filter_map(|(id, c)| Some((id, c.person?, c.expecting)))
        };
        if let Some((id, person, Some(e))) = folk().find(|f| f.2.is_some()) {
            return Some((id, person, e));
        }
        folk().find_map(|(id, person, _)| {
            if self.stage_of(id) != LifeStage::Adult || self.people.past_cap(person) {
                return None;
            }
            let father = match self.people.father_for(person) {
                Some(f) if folk().any(|x| x.1 == f) => Some(f),
                Some(_) => return None,
                None => {
                    self.people.alone_odds(person)?;
                    None
                }
            };
            Some((
                id,
                person,
                Expecting {
                    father,
                    due: self.tick,
                },
            ))
        })
    }

    fn debug_heal(&mut self, area: Area) {
        let people: Vec<_> = self.citizens.iter().map(|(id, _)| id).collect();
        for id in people {
            let c = self.citizens.get_mut(id).expect("just listed");
            if area.contains(c.pos) {
                c.body = Default::default();
            }
        }
        let beasts: Vec<_> = self.animals.iter().map(|(id, _)| id).collect();
        for id in beasts {
            let a = self.animals.get_mut(id).expect("just listed");
            if area.contains(a.pos) {
                a.wounds = Default::default();
            }
        }
        let raiders: Vec<_> = self.raiders.iter().map(|(id, _)| id).collect();
        for id in raiders {
            let r = self.raiders.get_mut(id).expect("just listed");
            if area.contains(r.pos) {
                r.body = Default::default();
            }
        }
        for m in &mut self.monsters.list {
            if area.contains(m.pos) {
                m.body = Default::default();
            }
        }
    }

    fn debug_kill(&mut self, area: Area) {
        let people: Vec<_> = self
            .citizens
            .iter()
            .filter(|(_, c)| area.contains(c.pos))
            .map(|(id, _)| id)
            .collect();
        for id in people {
            if self.citizens.get(id).is_some() {
                self.kill(id, Death::Bled);
            }
        }
        let beasts: Vec<_> = self
            .animals
            .iter()
            .filter(|(_, a)| area.contains(a.pos))
            .map(|(id, _)| id)
            .collect();
        for id in beasts {
            self.kill_animal(id);
        }
        let raiders: Vec<_> = self
            .raiders
            .iter()
            .filter(|(_, r)| area.contains(r.pos))
            .map(|(id, _)| id)
            .collect();
        for id in raiders {
            self.slay_raider(id);
        }
        // With no raider left the fight, which ends bands, no longer runs.
        self.finish_bands();
        self.bury_monsters(|m| area.contains(m.pos));
        self.debug_kill_outsiders(area);
    }

    /// The people on the map who are neither citizens nor raiders: guests,
    /// traders, those waiting at the edge, and the caged and jailed.
    fn debug_kill_outsiders(&mut self, area: Area) {
        let mut dead: Vec<(PersonId, Pos)> = Vec::new();
        let spot = self.stay_spot();
        if let Some(stay) = &self.stay
            && area.contains(spot.unwrap_or(stay.at))
        {
            let at = spot.unwrap_or(stay.at);
            dead.extend(stay.party.members.iter().map(|&p| (p, at)));
            self.stay = None;
        }
        if let Some(visit) = &self.visit
            && area.contains(visit.depot)
        {
            dead.extend(visit.party.members.iter().map(|&p| (p, visit.depot)));
            self.visit = None;
        }
        self.petitions.retain(|p| {
            let here = area.contains(p.at);
            if here {
                dead.extend(p.party.members.iter().map(|&who| (who, p.at)));
            }
            !here
        });
        self.prisoners.retain(|p| {
            let here = area.contains(p.cell);
            if here {
                dead.push((p.person, p.cell));
            }
            !here
        });
        let mut beasts: Vec<(Pos, crate::Species)> = Vec::new();
        for (&p, mech) in &mut self.mechs {
            if let Mech::Trap(trap) = mech
                && area.contains(p)
            {
                match trap.held.take() {
                    Some(Held::Raider(person)) => dead.push((person, p)),
                    Some(Held::Beast(species)) => beasts.push((p, species)),
                    None => {}
                }
            }
        }
        // A caged beast is only its kind: made an animal again to die as one.
        for (p, species) in beasts {
            let id = self.add_animal(p, species, None);
            self.kill_animal(id);
        }
        for (person, at) in dead {
            if self.people.get(person).alive() {
                self.people.die(person, DeathCause::Colony(Death::Bled));
                self.lay_out_stranger(person, at);
            }
        }
    }

    /// Finishes digs and sites until none are left that can be.
    fn debug_finish_work(&mut self) {
        let Some(hand) = self.citizens.iter().map(|(id, _)| id).next() else {
            return;
        };
        for _ in 0..FINISH_PASSES {
            let digs: Vec<_> = self
                .jobs
                .iter()
                .filter(|(_, j)| !j.blueprint)
                .map(|(id, j)| (id, j.kind))
                .collect();
            let sites: Vec<Pos> = self.sites.keys().copied().collect();
            if digs.is_empty() && sites.is_empty() {
                return;
            }
            // Deconstructions first, so a dig does not take the floor from
            // under one.
            let mut digs = digs;
            digs.sort_by_key(|&(_, kind)| kind != DigKind::Deconstruct);
            for (job, _) in digs {
                let Some(worker) = self.jobs.get(job).map(|j| j.worker) else {
                    continue;
                };
                if let Some(worker) = worker {
                    self.abandon(worker);
                }
                self.abandon(hand);
                self.count_open(job, -1);
                self.jobs.get_mut(job).expect("live").worker = Some(hand);
                self.citizens.get_mut(hand).expect("live").job = Some(job);
                self.finish(hand, job);
            }
            for site in sites {
                self.finish_site(site);
            }
        }
    }

    fn debug_reveal(&mut self) {
        let (sx, sy, sz) = self.map.size();
        for z in 0..sz {
            for y in 0..sy {
                for x in 0..sx {
                    let p = Pos::new(x, y, z);
                    if let Some(t) = self.map.get(p) {
                        self.map.set(p, t.with_revealed(true));
                    }
                }
            }
        }
    }
}

fn sky_of(event: DebugEvent) -> Weather {
    match event {
        DebugEvent::Rain => Weather::Rain,
        DebugEvent::Snow => Weather::Snow,
        _ => Weather::Clear,
    }
}

#[cfg(test)]
mod tests;
