//! Who hunts whom. Monsters and giants choose from one list of everyone
//! alive on the map, and what they hunt runs from them or fights back.

use super::blows::{Kit, Outcome, Stats, Who, resolve};
use super::fight::{distance, near};
use super::monster::{EAT_TICKS, LEASH, MonsterBreed, part_word};
use super::{AnimalId, CitizenId, RaiderId, World};
use crate::{ArmyPlan, DeathCause, Event, LifeStage, Pos, Species, Wound};

/// Tiles by which an animal must be nearer than a person to be taken
/// first.
const PEOPLE_FIRST: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Prey {
    Citizen(CitizenId),
    Raider(RaiderId),
    Monster(u32),
    Animal(AnimalId),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Quarry {
    pub who: Prey,
    pub pos: Pos,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Hunter {
    /// A megabeast or forgotten beast.
    Great,
    Demon,
    /// A cave creature, which keeps near where it woke.
    Fauna(Pos),
    /// A giant animal that fights; only an aggressive one hunts more than
    /// citizens.
    Giant {
        aggressive: bool,
    },
}

/// Who did a killing that is none of the colony's doing.
pub(super) struct Killer {
    pub name: String,
    pub cause: DeathCause,
    /// The megabeast whose legend counts the people it kills.
    pub beast: Option<u16>,
    /// Fighters it takes to stand against it.
    pub threat: usize,
}

impl World {
    /// Everyone on the map who may be hunted: people first, then monsters
    /// and animals. Visitors go here once they walk the map.
    pub(super) fn quarry_about(&self) -> Vec<Quarry> {
        let mut about = Vec::new();
        about.extend(
            self.citizens
                .iter()
                .filter(|&(id, c)| {
                    self.stage_of(id) != LifeStage::Baby
                        && !c.perch.is_some_and(|p| p.out_of_reach())
                })
                .map(|(id, c)| Quarry {
                    who: Prey::Citizen(id),
                    pos: c.pos,
                }),
        );
        about.extend(
            self.raiders
                .iter()
                .filter(|(_, r)| !self.raider_hidden(r.band))
                .map(|(id, r)| Quarry {
                    who: Prey::Raider(id),
                    pos: r.pos,
                }),
        );
        about.extend(self.monsters.list.iter().map(|m| Quarry {
            who: Prey::Monster(m.id),
            pos: m.pos,
        }));
        about.extend(self.animals.iter().map(|(id, a)| Quarry {
            who: Prey::Animal(id),
            pos: a.pos,
        }));
        about
    }

    /// The table of who hunts what.
    pub(super) fn hunts(&self, hunter: Hunter, q: Quarry) -> bool {
        if let Hunter::Fauna(lair) = hunter
            && distance(q.pos, lair) > LEASH * LEASH
        {
            return false;
        }
        let small = |id| self.animals.get(id).is_some_and(|a| !a.species.is_giant());
        match (hunter, q.who) {
            (Hunter::Giant { aggressive }, Prey::Raider(_)) => aggressive,
            (_, Prey::Citizen(_) | Prey::Raider(_)) => true,
            (Hunter::Great | Hunter::Demon, Prey::Animal(_)) => true,
            (Hunter::Fauna(_), Prey::Animal(id)) => small(id),
            (Hunter::Giant { aggressive }, Prey::Animal(id)) => aggressive && small(id),
            (Hunter::Great | Hunter::Demon, Prey::Monster(id)) => {
                self.monsters.list.iter().any(|m| {
                    m.id == id
                        && match (hunter, &m.breed) {
                            (Hunter::Demon, b) => *b != MonsterBreed::Demon,
                            (_, b) => b.is_fauna() || *b == MonsterBreed::Demon,
                        }
                })
            }
            (_, Prey::Monster(_)) => false,
        }
    }

    /// How much a hunter at `at` would rather have `q`: lower is sooner.
    pub(super) fn quarry_rank(&self, at: Pos, q: Quarry) -> u8 {
        let apart = (q.pos.x - at.x)
            .abs()
            .max((q.pos.y - at.y).abs())
            .max((q.pos.z - at.z).abs());
        let beast = match q.who {
            Prey::Citizen(_) | Prey::Raider(_) => false,
            Prey::Animal(_) => true,
            Prey::Monster(id) => self
                .monsters
                .list
                .iter()
                .any(|m| m.id == id && m.breed.is_fauna()),
        };
        (apart + if beast { PEOPLE_FIRST } else { 0 }).clamp(0, 254) as u8
    }

    /// The nearest monster in sight that hunts `who`, standing at `at`.
    pub(super) fn monster_seen(&self, who: Prey, at: Pos) -> Option<Pos> {
        let q = Quarry { who, pos: at };
        self.monsters
            .list
            .iter()
            .filter(|m| near(at, m.pos) && self.hunts(m.hunter(), q) && self.sees(at, m.pos))
            .map(|m| m.pos)
            .min_by_key(|&p| distance(at, p))
    }

    /// The beasts and aggressive giants a raider at `at` sees, and how
    /// many fighters it takes to stand against them.
    pub(super) fn raider_dangers(&self, id: RaiderId, at: Pos) -> (Vec<Pos>, usize) {
        let q = Quarry {
            who: Prey::Raider(id),
            pos: at,
        };
        let mut spots = Vec::new();
        let mut threat = 0;
        for m in &self.monsters.list {
            if near(at, m.pos) && self.hunts(m.hunter(), q) && self.sees(at, m.pos) {
                spots.push(m.pos);
                threat += usize::from(m.size) / 6 + 1;
            }
        }
        for (_, a) in self.animals.iter() {
            if let Some(g) = a.species.giant()
                && g.temper == super::animals::Temper::Aggressive
                && a.fights()
                && near(at, a.pos)
                && self.sees(at, a.pos)
            {
                spots.push(a.pos);
                threat += usize::from(g.size) / 2 + 1;
            }
        }
        (spots, threat)
    }

    /// One blow of `stats` at a raider. Whether it killed them.
    pub(super) fn maul_raider(
        &mut self,
        id: RaiderId,
        killer: &Killer,
        part: crate::BodyPart,
        wound: Wound,
        points: u8,
    ) -> bool {
        let Some(r) = self.raiders.get_mut(id) else {
            return false;
        };
        // A wound that bled on would be laid at the colony's door.
        let bled = r.body.is_bleeding();
        r.body.hurt_part(part, wound, points);
        let (at, dead) = (r.pos, r.body.lethal());
        if !dead && !bled {
            r.body.staunch();
        }
        self.splash(at, wound, points);
        if !dead {
            return false;
        }
        self.raider_mauled(id, killer);
        true
    }

    /// A raider killed by something other than the colony: their body is
    /// laid out as any raider's, but it is no deed or wrong of the colony,
    /// and they count neither in the band's size nor its losses to it.
    fn raider_mauled(&mut self, id: RaiderId, killer: &Killer) {
        let who = self.fighter_name(Who::Raider(id));
        let r = self.raiders.remove(id).expect("live");
        if self.person_seeks(r.person) {
            self.chronicle(crate::Happened::SoughtDeath {
                person: r.person,
                against: None,
            });
        }
        self.people.die(r.person, killer.cause);
        self.log_combat(format!("{} kills {who}", killer.name));
        if let Some(b) = killer.beast {
            self.people.lore.beasts[usize::from(b)].kills += 1;
        }
        self.drop_belongings(&r);
        self.loot_artifacts(r.person, r.pos);
        self.lay_out_stranger(r.person, r.pos);
        self.death_blood(r.pos, crate::Death::Mauled);
        let folk = self.people.get(r.person).folk;
        let present = self
            .raiders
            .iter()
            .filter(|(_, o)| o.band == r.band)
            .count();
        let Some(band) = self.bands.iter_mut().find(|b| b.party == r.band) else {
            return;
        };
        band.size = band.size.saturating_sub(1);
        let from = band.from;
        let flees = !band.routed && present > 0 && present < killer.threat;
        if flees {
            band.routed = true;
            band.army.set_plan(ArmyPlan::Retreat);
        }
        // Those of one band killed at once are told of together.
        match self.events.last_mut() {
            Some(Event::BeastKilledRaiders {
                by,
                folk: f,
                from: town,
                count,
                ..
            }) if *by == killer.name && *f == folk && *town == from => *count += 1,
            _ => self.events.push(Event::BeastKilledRaiders {
                by: killer.name.clone(),
                folk,
                from,
                count: 1,
                at: r.pos,
            }),
        }
        if flees {
            self.events.push(Event::RaidFled { from });
        }
        // With no raider left the fight, which ends bands, no longer runs.
        if self.raiders.is_empty() {
            self.finish_bands();
        }
    }

    /// One blow at an animal: a giant takes as many as from a hunter,
    /// anything else dies. Nothing is left of it for the kitchen. Whether
    /// it died.
    pub(super) fn maul_animal(&mut self, id: AnimalId, killer: &str) -> bool {
        let Some(a) = self.animals.get_mut(id) else {
            return false;
        };
        if let Some(g) = a.species.giant() {
            a.wounds += 1;
            if a.wounds < g.health {
                self.giant_bleeds(id, 1);
                return false;
            }
        }
        let party: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.hunt.is_some_and(|h| h.animal == id))
            .map(|(cid, _)| cid)
            .collect();
        for member in party {
            self.drop_hunt(member);
        }
        let a = self.animals.remove(id).expect("live");
        self.carcass_blood(a.pos, a.species.carcass());
        if a.tame() {
            let species: Species = a.species;
            self.log_combat(format!("{killer} kills a tame {}", species.name()));
            self.events.push(Event::BeastKilledAnimal {
                by: killer.to_string(),
                species,
                at: a.pos,
            });
        }
        true
    }

    /// A monster's blow at another monster.
    pub(super) fn maul_monster(&mut self, id: u32, by: &str, stats: Stats, rng: &mut crate::Rng) {
        let Some(i) = self.monsters.list.iter().position(|m| m.id == id) else {
            return;
        };
        let m = &self.monsters.list[i];
        let (name, against) = (m.name.clone(), self.monster_kit(m));
        let result = resolve(rng, stats, &Kit::default(), &against);
        self.log_combat(match result {
            Outcome::Miss => format!("{by} misses {name}"),
            Outcome::Glance(part) => {
                format!("{by} strikes {name}'s {} to no harm", part_word(part))
            }
            Outcome::Hurt(part, _, _) => format!("{by} strikes {name}'s {}", part_word(part)),
        });
        if let Outcome::Hurt(part, wound, points) = result {
            self.monsters.list[i].body.hurt_beast(part, wound, points);
            self.monster_bleeds(id, wound, points);
        }
    }

    /// A monster that ate stands over it a while.
    pub(super) fn monster_eats(&mut self, i: usize) {
        let m = &mut self.monsters.list[i];
        m.move_cooldown = EAT_TICKS;
        m.path.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BeastKind;
    use crate::world::fight::tests::{M, Z as FIELD, scene};
    use crate::world::monster::Monster;
    use crate::world::testkit::{self, Z};

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    /// Where the first monster means to walk, after one think.
    fn aim(w: &mut World) -> Pos {
        for _ in 0..10 {
            w.tick += 1;
            let about = w.quarry_about();
            w.monsters_think(&about);
            if let Some(&end) = w.monsters.list[0].path.first() {
                return end;
            }
        }
        panic!("it goes nowhere");
    }

    #[test]
    fn a_hydra_beside_a_burrowhop_kills_it_and_leaves_no_meat() {
        let mut w = testkit::hall();
        w.place_megabeast(BeastKind::Hydra, at(10, 3));
        let hop = w.add_animal(at(11, 3), Species::Burrowhop, None);
        let items = w.items.len();
        for _ in 0..400 {
            w.tick += 1;
            let about = w.quarry_about();
            w.monsters_trade_blows(&about, &[]);
        }
        assert!(w.animals.get(hop).is_none());
        assert_eq!(w.items.len(), items);
        assert_eq!(w.people.lore.beasts[0].kills, 0, "animals do not count");
        assert!(w.monsters.list[0].move_cooldown > 0, "it eats");
        assert!(w.events.is_empty(), "a wild one is no news");
    }

    #[test]
    fn a_tame_animal_killed_is_told() {
        let mut w = testkit::hall();
        let hog = w.add_animal(at(11, 3), Species::Tuskhog, Some(at(11, 3)));
        assert!(w.maul_animal(hog, "The hydra"));
        assert!(matches!(
            w.events[..],
            [Event::BeastKilledAnimal {
                species: Species::Tuskhog,
                ..
            }]
        ));
    }

    #[test]
    fn a_deer_runs_from_a_beast_it_sees() {
        let mut w = testkit::hall();
        w.place_megabeast(BeastKind::Hydra, at(10, 3));
        let deer = w.add_animal(at(14, 3), Species::Fernstag, None);
        for _ in 0..20 {
            w.tick += 1;
            w.think_animals();
        }
        let a = w.animals.get(deer).expect("live");
        assert!(a.fleeing);
        assert!(a.path.first().is_some_and(|p| p.x > 14), "{:?}", a.path);
    }

    #[test]
    fn a_person_is_chosen_before_an_animal_about_as_near() {
        for (citizen, deer, west) in [(14, 24, true), (12, 22, false)] {
            let mut w = testkit::hall();
            w.place_megabeast(BeastKind::Hydra, at(20, 3));
            testkit::citizen(&mut w, citizen, 3);
            w.add_animal(at(deer, 3), Species::Fernstag, None);
            let end = aim(&mut w);
            assert_eq!(end.x < 20, west, "citizen {citizen} deer {deer}: {end:?}");
        }
    }

    #[test]
    fn great_beasts_leave_each_other_alone_unless_one_is_a_demon() {
        let mut w = testkit::hall();
        w.place_megabeast(BeastKind::Hydra, at(10, 3));
        w.place_megabeast(BeastKind::Titan, at(11, 3));
        w.place_beast(at(12, 3));
        let about = w.quarry_about();
        let q = about
            .iter()
            .find(|q| q.who == Prey::Monster(w.monsters.list[0].id))
            .copied()
            .expect("there");
        assert!(!w.hunts(Hunter::Great, q));
        assert!(w.hunts(Hunter::Demon, q));
        assert!(!w.hunts(Hunter::Fauna(at(10, 3)), q));
    }

    #[test]
    fn a_cave_creature_keeps_near_home() {
        let mut w = testkit::hall();
        w.add_monster(Monster::cave_spider(at(3, 3), 0));
        let near_home = w.add_animal(at(8, 3), Species::Burrowhop, None);
        let away = w.add_animal(at(3 + LEASH + 1, 3), Species::Burrowhop, None);
        let giant = w.add_animal(at(9, 3), Species::Mammoth, None);
        let lair = Hunter::Fauna(at(3, 3));
        let q = |id: AnimalId| Quarry {
            who: Prey::Animal(id),
            pos: w.animals.get(id).expect("live").pos,
        };
        assert!(w.hunts(lair, q(near_home)));
        assert!(!w.hunts(lair, q(away)));
        assert!(!w.hunts(lair, q(giant)), "too big for it");
    }

    #[test]
    fn a_beast_roams_past_an_animal_it_cannot_reach() {
        let mut w = testkit::hall();
        w.place_megabeast(BeastKind::Hydra, at(10, 3));
        let pen = at(16, 3);
        for (dx, dy) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            w.map.set(
                pen.offset(dx, dy, 0),
                crate::Tile::new(crate::material::STONE, crate::Shape::Wall),
            );
        }
        w.add_animal(pen, Species::Fernstag, None);
        aim(&mut w);
    }

    /// A hydra among `raiders` raiders on open ground.
    fn met(raiders: usize) -> World {
        let mut w = scene(0, raiders);
        // The field is 16 wide, so stand them in two ranks.
        let ids: Vec<RaiderId> = w.raiders.iter().map(|(id, _)| id).collect();
        for (i, id) in ids.into_iter().enumerate() {
            let i = i as i32;
            let r = w.raiders.get_mut(id).expect("live");
            r.pos = Pos::new(M - 1 + i % 7, M + i / 7, FIELD);
        }
        w.place_megabeast(BeastKind::Hydra, Pos::new(M - 2, M, FIELD));
        w
    }

    #[test]
    fn raiders_and_a_beast_fight_and_the_killing_is_not_the_colonys() {
        let mut w = met(14);
        let standing = w.world_map.standing.clone();
        let feuds = format!("{:?}", w.people.feuds);
        let (mut harmed, mut told, mut dead) = (false, 0, Vec::new());
        for _ in 0..1500 {
            let before: Vec<_> = w.raiders.iter().map(|(_, r)| r.person).collect();
            w.step();
            assert_eq!(w.check_invariants(), Ok(()), "tick {}", w.tick);
            for e in &w.events {
                if let Event::BeastKilledRaiders { count, .. } = e {
                    told += usize::from(*count);
                }
                assert!(!matches!(e, Event::RaiderSlain { .. }));
            }
            dead.extend(
                before
                    .into_iter()
                    .filter(|&p| w.people.get(p).cause.is_some()),
            );
            harmed |= w.monsters.list.first().is_none_or(|m| m.body.harm() > 0);
        }
        assert!(harmed, "the raiders strike it");
        assert!(told > 0, "it kills raiders");
        assert_eq!(told, dead.len());
        let placed = w.people.lore.beasts.last().expect("placed");
        assert_eq!(usize::from(placed.kills), told);
        assert!(dead.iter().all(|&p| w.strangers.lying.contains_key(&p)));
        assert_eq!(w.world_map.standing, standing);
        assert_eq!(format!("{:?}", w.people.feuds), feuds);
    }

    #[test]
    fn a_few_raiders_run_from_a_beast() {
        let mut w = met(2);
        let hydra = w.monsters.list[0].pos;
        let far = |w: &World| {
            w.raiders
                .iter()
                .map(|(_, r)| distance(r.pos, hydra))
                .collect::<Vec<_>>()
        };
        let before = far(&w);
        for id in 0..2 {
            let id = w.raiders.id_at(id).expect("two of them");
            assert!(w.raider_meets_beasts(id));
            let path = &w.raiders.get(id).expect("live").path;
            let end = *path.first().expect("they run");
            assert!(distance(end, hydra) > before[0].min(before[1]));
        }
    }

    #[test]
    fn an_aggressive_giant_takes_a_raider() {
        let mut w = scene(0, 2);
        let wolf = w.add_animal(Pos::new(M - 1, M, FIELD), Species::DireWolf, None);
        let start: usize = w.raiders.iter().map(|(_, r)| usize::from(r.health())).sum();
        for _ in 0..600 {
            w.step();
        }
        let after: usize = w.raiders.iter().map(|(_, r)| usize::from(r.health())).sum();
        let wounded = w.animals.get(wolf).is_none_or(|a| a.wounds > 0);
        assert!(after < start || wounded, "{start} {after}");
    }
}
