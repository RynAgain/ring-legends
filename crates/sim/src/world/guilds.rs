//! Guilds (see 10). When enough citizens are skilled at one labor they
//! form a guild by themselves, one per labor. A guild asks the colony for
//! a Guildhall of some size by a deadline, and the colony is told up
//! front what failing costs: the members' mood. Meeting it lifts their
//! mood, and while the hall stands the members work a little faster at
//! their labor. A guild falls apart when its members drop below three.

use super::mood::ThoughtKind;
use super::{CitizenId, SEASON_TICKS, World, ZoneKind};
use crate::{DAY_TICKS, Event, LABORS, Labors, MAX_LEVEL, labor_index, trade};

/// Level at which a citizen counts as skilled for a guild.
pub const SKILLED_LEVEL: u8 = 5;
/// Skilled citizens a labor needs before its guild forms.
pub const FORM_MEMBERS: usize = 5;
/// A guild with fewer members than this falls apart.
pub const DISSOLVE_BELOW: usize = 3;
/// Days a guild gives the colony to raise its hall.
pub const GUILD_DAYS: u64 = 10;
/// Days a guild gives the colony for its first hall: time to settle, find
/// the stone and have the workers, before a failure costs anyone's mood.
pub const FIRST_GUILD_DAYS: u64 = 30;
/// Levels a member's skill counts as higher while the hall stands.
pub const HALL_LEVELS: u8 = 2;
/// Mood weight of the hall being built and of the demand failing, for the
/// players' warning text.
pub const HALL_MET_MOOD: i32 = 4;
pub const HALL_FAILED_MOOD: i32 = -3;
/// Days a guild waits after a failed demand before it asks again.
const REST_DAYS: u64 = 40;

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Guild {
    /// Which labor slot it is for (the position in [`LABORS`]).
    pub labor: u8,
    /// The skilled citizens, in id order.
    pub members: Vec<CitizenId>,
    /// Tiles of Guildhall the guild wants.
    pub tiles: u16,
    /// Tick the current demand is judged, if one stands.
    pub deadline: Option<u64>,
    /// Tick before which it will not ask again.
    pub rest_until: u64,
    /// A big enough Guildhall stood at the last daily check.
    pub hall: bool,
}

impl Guild {
    pub fn labor(&self) -> Labors {
        LABORS[usize::from(self.labor)]
    }

    pub fn name(&self) -> String {
        format!("{} guild", trade(self.labor()))
    }
}

impl World {
    pub fn guilds(&self) -> &[Guild] {
        &self.guilds
    }

    /// Levels a citizen's skill counts as higher for `labor` now.
    pub(super) fn guild_bonus(&self, cid: CitizenId, labor: Labors) -> u8 {
        let hall = self
            .guilds
            .iter()
            .any(|g| g.hall && g.labor() == labor && g.members.contains(&cid));
        if hall { HALL_LEVELS } else { 0 }
    }

    fn skilled_at(&self, labor: Labors) -> Vec<CitizenId> {
        self.citizens
            .iter()
            .filter(|(_, c)| c.skills.level(labor) >= SKILLED_LEVEL)
            .map(|(id, _)| id)
            .collect()
    }

    fn hall_stands(&self, tiles: u16) -> bool {
        self.zones.iter().any(|(_, z)| {
            z.kind == ZoneKind::Guildhall && z.area.positions().count() >= usize::from(tiles)
        })
    }

    fn members_think(&mut self, members: &[CitizenId], kind: ThoughtKind) {
        let now = self.tick;
        for &id in members {
            if let Some(c) = self.citizens.get_mut(id) {
                c.feelings.think(kind, now);
            }
        }
    }

    /// Once a day: guilds form, fall apart, and have their hall demand
    /// asked and judged.
    pub(super) fn judge_guilds(&mut self) {
        for (i, &labor) in LABORS.iter().enumerate() {
            if labor == Labors::HAULING {
                continue;
            }
            let skilled = self.skilled_at(labor);
            let at = self.guilds.iter().position(|g| usize::from(g.labor) == i);
            match at {
                None if skilled.len() >= FORM_MEMBERS => self.form_guild(i as u8, skilled),
                Some(at) if skilled.len() < DISSOLVE_BELOW => {
                    self.guilds.remove(at);
                    self.events.push(Event::GuildDisbanded { labor: i as u8 });
                }
                Some(at) => {
                    self.guilds[at].members = skilled;
                    self.judge_guild(at);
                }
                None => {}
            }
        }
    }

    /// Hauling is unskilled work every child does, so it has no guild. An
    /// old save's hauler guild goes quietly: no event and no thought.
    pub(crate) fn drop_hauler_guild(&mut self) {
        self.guilds
            .retain(|g| usize::from(g.labor) != labor_index(Labors::HAULING));
    }

    fn form_guild(&mut self, labor: u8, members: Vec<CitizenId>) {
        let tiles = 4 + members.len().min(usize::from(MAX_LEVEL)) as u16;
        self.events.push(Event::GuildFormed { labor });
        self.guilds.push(Guild {
            labor,
            members,
            tiles,
            deadline: Some(self.tick + FIRST_GUILD_DAYS * DAY_TICKS),
            rest_until: 0,
            hall: false,
        });
        self.guilds.sort_by_key(|g| g.labor);
    }

    fn judge_guild(&mut self, at: usize) {
        let g = self.guilds[at].clone();
        let hall = self.hall_stands(g.tiles);
        self.guilds[at].hall = hall;
        match g.deadline {
            Some(_) if hall => {
                self.guilds[at].deadline = None;
                self.members_think(&g.members, ThoughtKind::GuildhallBuilt);
                self.events.push(Event::GuildHallMet { labor: g.labor });
            }
            Some(due) if self.tick >= due => {
                self.guilds[at].deadline = None;
                self.guilds[at].rest_until = self.tick + REST_DAYS * DAY_TICKS;
                self.members_think(&g.members, ThoughtKind::GuildSlighted);
                self.events
                    .push(Event::GuildDemandFailed { labor: g.labor });
            }
            None if !hall && self.tick >= g.rest_until => {
                self.guilds[at].deadline = Some(self.tick + GUILD_DAYS * DAY_TICKS);
            }
            _ => {}
        }
    }

    /// Guilds one per labor, in labor order, each with members.
    pub(super) fn guilds_consistent(&self) -> bool {
        self.guilds.windows(2).all(|w| w[0].labor < w[1].labor)
            && self.guilds.iter().all(|g| {
                usize::from(g.labor) < LABORS.len()
                    && g.members.windows(2).all(|w| w[0] < w[1])
                    && !(g.hall && g.deadline.is_some())
            })
    }
}

const _: () = assert!(GUILD_DAYS * DAY_TICKS < SEASON_TICKS);

#[cfg(test)]
mod tests {
    use super::super::rooms::Zone;
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::{Area, Pos};

    fn skilled_colony() -> World {
        let mut w = testkit::hall();
        for x in 0..FORM_MEMBERS as i32 {
            let id = testkit::citizen(&mut w, x, 0);
            w.citizens
                .get_mut(id)
                .unwrap()
                .skills
                .raise_for_tests(SKILLED_LEVEL, 0);
        }
        w
    }

    fn slighted(w: &World) -> usize {
        w.citizens
            .iter()
            .filter(|(_, c)| {
                c.feelings
                    .top_thoughts(20)
                    .contains(&ThoughtKind::GuildSlighted)
            })
            .count()
    }

    fn judged(w: &mut World, tick: u64) {
        w.tick = tick;
        w.events.clear();
        w.judge_guilds();
    }

    fn failures(w: &World) -> usize {
        w.events
            .iter()
            .filter(|e| matches!(e, Event::GuildDemandFailed { .. }))
            .count()
    }

    #[test]
    fn a_new_guild_gives_a_month_then_rests_then_asks_again_for_ten_days() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        assert_eq!(w.guilds().len(), LABORS.len() - 1);
        let first = 1000 + FIRST_GUILD_DAYS * DAY_TICKS;
        assert!(w.guilds().iter().all(|g| g.deadline == Some(first)));

        judged(&mut w, first - 1);
        assert_eq!(failures(&w), 0);
        assert_eq!(slighted(&w), 0);

        judged(&mut w, first);
        assert_eq!(failures(&w), LABORS.len() - 1);
        assert_eq!(slighted(&w), 5);
        let rest = first + 40 * DAY_TICKS;
        assert!(
            w.guilds()
                .iter()
                .all(|g| g.deadline.is_none() && g.rest_until == rest)
        );

        judged(&mut w, rest - 1);
        assert!(w.guilds().iter().all(|g| g.deadline.is_none()));
        judged(&mut w, rest);
        let again = rest + GUILD_DAYS * DAY_TICKS;
        assert!(w.guilds().iter().all(|g| g.deadline == Some(again)));
    }

    #[test]
    fn hauling_never_forms_a_guild_but_mining_does() {
        let mut w = skilled_colony();
        assert!(w.citizens.iter().all(|(_, c)| {
            c.skills.level(Labors::HAULING) >= SKILLED_LEVEL
                && c.skills.level(Labors::MINING) >= SKILLED_LEVEL
        }));
        judged(&mut w, 1000);
        let hauling = labor_index(Labors::HAULING) as u8;
        assert!(w.guilds().iter().all(|g| g.labor != hauling));
        assert!(w.guilds().iter().any(|g| g.labor() == Labors::MINING));
        assert!(w.events.iter().all(|e| !matches!(
            e,
            Event::GuildFormed { labor } if *labor == hauling
        )));
        assert_eq!(
            w.events
                .iter()
                .filter(|e| matches!(e, Event::GuildFormed { .. }))
                .count(),
            LABORS.len() - 1
        );
    }

    #[test]
    fn a_saved_hauler_guild_loads_gone_and_quiet() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let hauling = labor_index(Labors::HAULING) as u8;
        let mut hauler = w.guilds()[0].clone();
        hauler.labor = hauling;
        w.guilds.push(hauler);
        w.guilds.sort_by_key(|g| g.labor);
        let others: Vec<Guild> = w
            .guilds
            .iter()
            .filter(|g| g.labor != hauling)
            .cloned()
            .collect();
        w.events.clear();
        let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(back.guilds(), others.as_slice());
        assert!(back.events.is_empty());
        assert_eq!(slighted(&back), 0);
        back.drop_hauler_guild();
        assert_eq!(back.guilds(), others.as_slice());
    }

    #[test]
    fn a_hall_before_the_deadline_spares_the_slight() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = 4 + FORM_MEMBERS as i32;
        w.zones.insert(Zone {
            kind: ZoneKind::Guildhall,
            area: Area::new(Pos::new(0, 5, Z), Pos::new(tiles - 1, 5, Z)),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
        });
        judged(&mut w, 1000 + 5 * DAY_TICKS);
        assert!(w.guilds().iter().all(|g| g.hall && g.deadline.is_none()));
        judged(&mut w, 1000 + FIRST_GUILD_DAYS * DAY_TICKS);
        assert_eq!(failures(&w), 0);
        assert_eq!(slighted(&w), 0);
    }
}
