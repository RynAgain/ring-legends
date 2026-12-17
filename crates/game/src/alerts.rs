//! Warnings for things that need the player: deaths, citizens close to
//! dying, supplies running out and citizens with nothing to do. Built
//! fresh from the world each time; [`Watch`] only remembers what the
//! world forgets (recent deaths, how long someone has stood idle).

use std::collections::BTreeMap;

use sim::{CitizenId, Death, Event, LifeStage, Need, Pos, Stage, World};

/// Ticks a death stays on the list.
pub const DEATH_SHOWN: u64 = 1_500;
/// Ticks a citizen must stand idle before they count as having nothing
/// to do, so the gaps between jobs do not raise it.
pub const IDLE_AFTER: u64 = 300;
/// Units of food, and of drink, each citizen should have in store.
pub const LOW_PER_CITIZEN: u32 = 10;
/// Deaths listed one by one before the rest are summed up.
const DEATHS_LISTED: usize = 3;
/// What is said of a baby or child lost, in place of a death.
pub const SPIRITED: &str = "Spirited away by a higher power";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub text: String,
    /// Where clicking it looks.
    pub at: Option<Pos>,
    pub urgent: bool,
}

#[derive(Debug, Default)]
pub struct Watch {
    /// No cause for a child spirited away.
    deaths: Vec<(u64, Pos, Option<Death>)>,
    idle_since: BTreeMap<CitizenId, u64>,
}

impl Watch {
    /// Notes this tick's events and who is idle. Call after every step.
    pub fn observe(&mut self, world: &World) {
        let now = world.tick();
        for e in world.events() {
            match *e {
                Event::CitizenDied { at, cause, .. } => self.deaths.push((now, at, Some(cause))),
                Event::CitizenSpiritedAway { at, .. } => self.deaths.push((now, at, None)),
                _ => {}
            }
        }
        self.deaths.retain(|&(t, ..)| now - t < DEATH_SHOWN);
        self.idle_since
            .retain(|&id, _| world.citizens().get(id).is_some_and(|c| c.idle()));
        for (id, c) in world.citizens().iter() {
            if c.idle() {
                self.idle_since.entry(id).or_insert(now);
            }
        }
    }

    pub fn alerts(&self, world: &World) -> Vec<Alert> {
        let mut out = Vec::new();
        if world.lost() {
            return out;
        }
        for &(_, at, cause) in self.deaths.iter().rev().take(DEATHS_LISTED) {
            out.push(Alert {
                text: cause.map_or(SPIRITED.to_owned(), |c| format!("Died of {}", died_of(c))),
                at: Some(at),
                urgent: true,
            });
        }
        if self.deaths.len() > DEATHS_LISTED {
            out.push(Alert {
                text: format!("{} more deaths", self.deaths.len() - DEATHS_LISTED),
                at: None,
                urgent: true,
            });
        }
        for need in Need::ALL {
            for (stage, urgent) in [(Stage::Critical, true), (Stage::Urgent, false)] {
                let hit: Vec<Pos> = world
                    .citizens()
                    .iter()
                    .filter(|(_, c)| c.needs.stage(need) == stage)
                    .map(|(_, c)| c.pos)
                    .collect();
                if let Some(&at) = hit.first() {
                    out.push(Alert {
                        text: format!("{} {}", hit.len(), state(need, stage)),
                        at: Some(at),
                        urgent,
                    });
                }
            }
        }
        let people = world.citizens().len() as u32;
        for (need, what) in [(Need::Hunger, "Food"), (Need::Thirst, "Drink")] {
            let left: u32 = need.relief().iter().map(|&m| world.stock(m)).sum();
            let watered = need == Need::Thirst && world.water_in_reach();
            if people > 0 && !watered && left < people * LOW_PER_CITIZEN {
                out.push(Alert {
                    text: format!("{what} is running low: {left} left"),
                    at: None,
                    urgent: left == 0,
                });
            }
        }
        let now = world.tick();
        let idle: Vec<Pos> = self
            .idle_since
            .iter()
            .filter(|&(&id, &since)| {
                now - since >= IDLE_AFTER && world.stage_of(id) >= LifeStage::Adult
            })
            .filter_map(|(&id, _)| world.citizens().get(id).map(|c| c.pos))
            .collect();
        if let Some(&at) = idle.first() {
            out.push(Alert {
                text: format!("{} with nothing to do", citizens(idle.len())),
                at: Some(at),
                urgent: false,
            });
        }
        out
    }
}

fn citizens(n: usize) -> String {
    if n == 1 {
        "1 citizen".into()
    } else {
        format!("{n} citizens")
    }
}

pub fn died_of(cause: Death) -> &'static str {
    match cause {
        Death::Need(Need::Hunger) => "hunger",
        Death::Need(Need::Thirst) => "thirst",
        Death::Need(Need::Sleep) => "exhaustion",
        Death::OldAge => "old age",
        Death::Slain => "wounds from raiders",
        Death::Fire => "fire",
        Death::Crushed => "being crushed",
    }
}

fn state(need: Need, stage: Stage) -> &'static str {
    match (need, stage == Stage::Critical) {
        (Need::Hunger, true) => "starving",
        (Need::Hunger, false) => "hungry",
        (Need::Thirst, true) => "dying of thirst",
        (Need::Thirst, false) => "thirsty",
        (Need::Sleep, true) => "about to collapse",
        (Need::Sleep, false) => "exhausted",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Command, Labors, Map, Rng, material};

    const Z: i32 = 10;

    fn world(citizens: i32) -> World {
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
        for x in 0..citizens {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(4 + x, 8, Z),
            });
        }
        w.apply_pending();
        w
    }

    fn run(w: &mut World, watch: &mut Watch, ticks: u64) {
        for _ in 0..ticks {
            w.step();
            watch.observe(w);
        }
    }

    fn texts(alerts: &[Alert]) -> Vec<&str> {
        alerts.iter().map(|a| a.text.as_str()).collect()
    }

    fn supply(w: &mut World, at: Pos, material: sim::MaterialId, amount: u16) {
        w.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
        w.apply_pending();
    }

    #[test]
    fn a_well_supplied_busy_colony_has_no_alerts() {
        let mut w = world(2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 40);
        supply(&mut w, Pos::new(1, 3, Z), material::DRINK, 40);
        let mut watch = Watch::default();
        run(&mut w, &mut watch, IDLE_AFTER - 10);
        assert_eq!(texts(&watch.alerts(&w)), Vec::<&str>::new());
    }

    #[test]
    fn low_supplies_and_idle_citizens_are_flagged() {
        let mut w = world(2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 5);
        let mut watch = Watch::default();
        run(&mut w, &mut watch, IDLE_AFTER + 10);
        let shown = watch.alerts(&w);
        assert!(
            texts(&shown).contains(&"Food is running low: 5 left"),
            "{shown:?}"
        );
        assert!(
            texts(&shown).contains(&"Drink is running low: 0 left"),
            "{shown:?}"
        );
        assert!(
            texts(&shown).contains(&"2 citizens with nothing to do"),
            "{shown:?}"
        );
        let drink = shown.iter().find(|a| a.text.starts_with("Drink")).unwrap();
        assert!(drink.urgent);
    }

    #[test]
    fn working_citizens_are_not_idle() {
        let mut w = world(1);
        let citizen = w.citizens().iter().next().unwrap().0;
        w.submit(Command::SetLabors {
            citizen,
            labors: Labors::ALL,
        });
        // Spread past gathering reach, so each stone is a trip of its own.
        for y in [2, 6, 10] {
            for x in [0, 4, 8, 12] {
                supply(&mut w, Pos::new(x, y, Z), material::STONE, 1);
            }
        }
        w.submit(Command::SetStockpile {
            area: sim::Area::new(Pos::new(0, 14, Z), Pos::new(15, 15, Z)),
            on: true,
        });
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 40);
        supply(&mut w, Pos::new(1, 7, Z), material::DRINK, 40);
        let mut watch = Watch::default();
        // Long enough that the moments between hauls add up past the limit.
        run(&mut w, &mut watch, IDLE_AFTER * 3);
        assert!(
            !w.citizens().iter().next().unwrap().1.idle(),
            "ran out of work"
        );
        assert!(
            !texts(&watch.alerts(&w))
                .iter()
                .any(|t| t.contains("nothing to do")),
            "{:?}",
            watch.alerts(&w)
        );
    }

    #[test]
    fn thirst_rises_to_an_alert_then_a_death_that_fades() {
        let mut w = world(2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 40);
        let mut watch = Watch::default();
        let thirst = Need::Thirst.def();
        run(&mut w, &mut watch, u64::from(thirst.critical) + 10);
        let shown = watch.alerts(&w);
        let dying = shown.iter().find(|a| a.text.ends_with("dying of thirst"));
        assert!(
            dying.is_some_and(|a| a.urgent && a.at.is_some()),
            "{shown:?}"
        );

        w.submit(Command::SpawnCitizen {
            at: Pos::new(12, 12, Z),
        });
        w.apply_pending();
        run(
            &mut w,
            &mut watch,
            u64::from(thirst.limit - thirst.critical),
        );
        let deaths = |watch: &Watch, w: &World| {
            watch
                .alerts(w)
                .iter()
                .filter(|a| a.text == "Died of thirst")
                .count()
        };
        assert_eq!(deaths(&watch, &w), 2);
        run(&mut w, &mut watch, DEATH_SHOWN);
        assert_eq!(deaths(&watch, &w), 0);
        assert_eq!(died_of(Death::OldAge), "old age");
        assert_eq!(died_of(Death::Need(Need::Sleep)), "exhaustion");
    }

    #[test]
    fn a_lost_child_is_spirited_away_and_idle_children_raise_nothing() {
        let mut w = world(1);
        w.set_people(sim::Register::lineage(3, 6));
        let reg = w.people();
        let child = reg
            .living()
            .into_iter()
            .find(|&id| (3..sim::ADULT_AGE).contains(&reg.get(id).age(reg.year)))
            .unwrap();
        w.submit(Command::SpawnPerson {
            at: Pos::new(10, 10, Z),
            person: child,
        });
        w.apply_pending();
        let mut watch = Watch::default();
        run(&mut w, &mut watch, IDLE_AFTER + 10);
        let idle = format!("{} with nothing to do", citizens(1));
        assert!(texts(&watch.alerts(&w)).contains(&idle.as_str()));
        let thirst = Need::Thirst.def();
        run(
            &mut w,
            &mut watch,
            u64::from(thirst.limit) - IDLE_AFTER - 500,
        );
        // Someone left alive, so the colony is not lost.
        w.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, Z),
        });
        run(&mut w, &mut watch, 600);
        let shown = watch.alerts(&w);
        assert_eq!(
            texts(&shown).iter().filter(|t| **t == SPIRITED).count(),
            1,
            "{shown:?}"
        );
        assert_eq!(
            texts(&shown)
                .iter()
                .filter(|t| **t == "Died of thirst")
                .count(),
            1
        );
    }
}
