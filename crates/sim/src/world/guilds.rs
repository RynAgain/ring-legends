//! Guilds (see 10). When enough citizens are skilled at one labor they
//! form a guild by themselves, one per labor. A guild asks the colony for
//! a Guildhall of some size by a deadline, and the colony is told up
//! front what failing costs: the members' mood. Meeting it lifts their
//! mood, and while the hall stands the members work a little faster at
//! their labor. A guild falls apart when its members drop below three.

use super::mood::ThoughtKind;
use super::{CitizenId, SEASON_TICKS, World, ZoneKind};
use crate::Pos;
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

    /// Whether a Guildhall given to the guild of `labor` has `tiles` tiles.
    fn hall_stands(&self, labor: u8, tiles: u16) -> bool {
        self.zones.iter().any(|(_, z)| {
            z.kind == ZoneKind::Guildhall
                && z.guild == Some(labor)
                && z.area.positions().count() >= usize::from(tiles)
        })
    }

    /// Gives the guildhall at `at` to the guild of that labor slot, or to
    /// none. The hall counts at the next daily check.
    pub(super) fn set_guildhall(&mut self, at: Pos, guild: Option<u8>) {
        if guild.is_some_and(|l| !self.guilds.iter().any(|g| g.labor == l)) {
            return;
        }
        let Some((id, _)) = self
            .zone_at(at)
            .filter(|(_, z)| z.kind == ZoneKind::Guildhall)
        else {
            return;
        };
        self.zones.get_mut(id).expect("live").guild = guild;
    }

    /// A guild that falls apart leaves its halls to nobody.
    fn release_halls(&mut self, labor: u8) {
        let halls: Vec<_> = self
            .zones
            .iter()
            .filter(|(_, z)| z.guild == Some(labor))
            .map(|(id, _)| id)
            .collect();
        for id in halls {
            self.zones.get_mut(id).expect("live").guild = None;
        }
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
                    self.release_halls(i as u8);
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
        let hall = self.hall_stands(g.labor, g.tiles);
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
            && self.zones.iter().all(|(_, z)| {
                z.guild
                    .is_none_or(|l| self.guilds.iter().any(|g| g.labor == l))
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

    fn raise_hall(w: &mut World, y: i32, tiles: i32) -> Pos {
        w.zones.insert(Zone {
            kind: ZoneKind::Guildhall,
            area: Area::new(Pos::new(0, y, Z), Pos::new(tiles - 1, y, Z)),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: None,
        });
        Pos::new(0, y, Z)
    }

    fn full(w: &World) -> i32 {
        w.guilds()[0].tiles as i32
    }

    fn met(w: &World, labor: u8) -> bool {
        w.guilds().iter().find(|g| g.labor == labor).unwrap().hall
    }

    fn bonus(w: &World, labor: Labors) -> u8 {
        let (id, _) = w.citizens.iter().next().unwrap();
        w.guild_bonus(id, labor)
    }

    #[test]
    fn a_hall_before_the_deadline_spares_only_its_own_guild() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = full(&w);
        let at = raise_hall(&mut w, 5, tiles);
        w.set_guildhall(at, Some(0));
        judged(&mut w, 1000 + 5 * DAY_TICKS);
        assert!(met(&w, 0));
        assert!(w.guilds()[0].deadline.is_none());
        assert!(
            w.guilds()[1..]
                .iter()
                .all(|g| !g.hall && g.deadline.is_some())
        );
        assert_eq!(bonus(&w, Labors::MINING), HALL_LEVELS);
        assert_eq!(bonus(&w, Labors::BUILDING), 0);
        judged(&mut w, 1000 + FIRST_GUILD_DAYS * DAY_TICKS);
        assert_eq!(failures(&w), LABORS.len() - 2);
        assert!(
            !w.events
                .iter()
                .any(|e| matches!(e, Event::GuildDemandFailed { labor: 0 }))
        );
    }

    #[test]
    fn an_unassigned_hall_meets_no_guild() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = full(&w);
        raise_hall(&mut w, 5, tiles);
        judged(&mut w, 1000 + DAY_TICKS);
        assert!(w.guilds().iter().all(|g| !g.hall && g.deadline.is_some()));
        assert_eq!(bonus(&w, Labors::MINING), 0);
    }

    #[test]
    fn a_hall_too_small_for_its_guild_does_not_meet_it() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = full(&w);
        let at = raise_hall(&mut w, 5, tiles - 1);
        w.set_guildhall(at, Some(0));
        judged(&mut w, 1000 + DAY_TICKS);
        assert!(!met(&w, 0));
        let at = raise_hall(&mut w, 7, tiles);
        w.set_guildhall(at, Some(0));
        judged(&mut w, 1000 + 2 * DAY_TICKS);
        assert!(met(&w, 0));
    }

    #[test]
    fn reassigning_a_hall_moves_the_met_state_and_the_bonus_at_the_next_check() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = full(&w);
        let at = raise_hall(&mut w, 5, tiles);
        w.set_guildhall(at, Some(0));
        judged(&mut w, 1000 + DAY_TICKS);
        assert!(met(&w, 0) && !met(&w, 2));
        w.set_guildhall(at, Some(2));
        assert!(met(&w, 0));
        assert_eq!(bonus(&w, Labors::MINING), HALL_LEVELS);
        judged(&mut w, 1000 + 2 * DAY_TICKS);
        assert!(!met(&w, 0) && met(&w, 2));
        assert_eq!(bonus(&w, Labors::MINING), 0);
        assert_eq!(bonus(&w, Labors::BUILDING), HALL_LEVELS);
        w.set_guildhall(at, None);
        judged(&mut w, 1000 + 3 * DAY_TICKS);
        assert!(w.guilds().iter().all(|g| !g.hall));
    }

    #[test]
    fn a_disbanded_guild_leaves_its_hall_unassigned() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = full(&w);
        let mine = raise_hall(&mut w, 5, tiles);
        let build = raise_hall(&mut w, 7, tiles);
        w.set_guildhall(mine, Some(0));
        w.set_guildhall(build, Some(2));
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        for id in ids {
            w.citizens.get_mut(id).unwrap().skills.raise_for_tests(0, 0);
        }
        judged(&mut w, 1000 + DAY_TICKS);
        assert!(w.guilds().is_empty());
        assert!(w.zones.iter().all(|(_, z)| z.guild.is_none()));
        assert!(w.guilds_consistent());
    }

    #[test]
    fn only_the_disbanded_guilds_hall_is_released() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = full(&w);
        let mine = raise_hall(&mut w, 5, tiles);
        let build = raise_hall(&mut w, 7, tiles);
        w.set_guildhall(mine, Some(0));
        w.set_guildhall(build, Some(2));
        w.guilds.retain(|g| g.labor != 0);
        w.release_halls(0);
        assert_eq!(w.zone_at(mine).unwrap().1.guild, None);
        assert_eq!(w.zone_at(build).unwrap().1.guild, Some(2));
    }

    #[test]
    fn deleting_the_hall_loses_it_and_the_guild_asks_again() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let tiles = full(&w);
        let at = raise_hall(&mut w, 5, tiles);
        w.set_guildhall(at, Some(0));
        judged(&mut w, 1000 + DAY_TICKS);
        assert!(met(&w, 0));
        w.set_zone(Area::single(at), None);
        judged(&mut w, 1000 + 2 * DAY_TICKS);
        assert!(!met(&w, 0));
        assert_eq!(bonus(&w, Labors::MINING), 0);
        assert!(w.guilds()[0].deadline.is_some());
    }

    #[test]
    fn a_hall_goes_only_to_a_live_guild_and_only_a_guildhall_takes_one() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let at = raise_hall(&mut w, 5, 4);
        let hauling = labor_index(Labors::HAULING) as u8;
        w.set_guildhall(at, Some(hauling));
        assert_eq!(w.zone_at(at).unwrap().1.guild, None);
        w.set_guildhall(at, Some(0));
        assert_eq!(w.zone_at(at).unwrap().1.guild, Some(0));
        w.set_guildhall(Pos::new(0, 9, Z), Some(0));
        w.zones.insert(Zone {
            kind: ZoneKind::Library,
            area: Area::single(Pos::new(0, 9, Z)),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: None,
        });
        w.set_guildhall(Pos::new(0, 9, Z), Some(0));
        assert_eq!(w.zone_at(Pos::new(0, 9, Z)).unwrap().1.guild, None);
    }

    #[test]
    fn the_set_guildhall_command_assigns_and_saves_survive() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let at = raise_hall(&mut w, 5, 4);
        w.submit(crate::Command::SetGuildhall { at, guild: Some(0) });
        w.apply_pending();
        assert_eq!(w.zone_at(at).unwrap().1.guild, Some(0));
        let back = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(back.zone_at(at).unwrap().1.guild, Some(0));
        let given = w.state_hash();
        w.set_guildhall(at, None);
        assert_ne!(given, w.state_hash());
    }

    #[test]
    fn a_hall_given_to_a_missing_guild_is_inconsistent() {
        let mut w = skilled_colony();
        judged(&mut w, 1000);
        let at = raise_hall(&mut w, 5, 4);
        assert!(w.guilds_consistent());
        w.set_guildhall(at, Some(0));
        assert!(w.guilds_consistent());
        w.guilds.remove(0);
        assert!(!w.guilds_consistent());
    }
}
