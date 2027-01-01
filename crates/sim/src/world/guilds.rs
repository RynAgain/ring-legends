//! Guilds (see 10). When enough citizens are skilled at one labor they
//! form a guild by themselves, one per labor. A guild asks the colony for
//! a Guildhall of some size by a deadline, and the colony is told up
//! front what failing costs: the members' mood. Meeting it lifts their
//! mood, and while the hall stands the members work a little faster at
//! their labor. A guild falls apart when its members drop below three.

use super::mood::ThoughtKind;
use super::writing::labor_name;
use super::{CitizenId, SEASON_TICKS, World, ZoneKind};
use crate::atlas::hash;
use crate::{
    BookId, DAY_TICKS, Event, LABORS, Labors, MAX_LEVEL, Medium, PersonId, Pos, Rng, labor_index,
    trade,
};

/// Level at which a citizen counts as skilled for a guild.
pub const SKILLED_LEVEL: u8 = 7;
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
/// A book a guest leaves never lifts a skill past this level.
pub const BOOK_LEVEL_CAP: u8 = 12;
/// A book lifts a skill by 1 up to this many levels.
pub const BOOK_MAX_GAIN: i32 = 3;
/// A stay with a guild's hall to visit leaves a book one time in this
/// many. Guests already must be best at the labor of a guild whose hall
/// stands, a few per year at most, so this keeps a book to a few a
/// decade: a head start for new hands, not a shelf of lessons.
pub const BOOK_ONE_IN: u64 = 3;
const BOOK_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;
const LESSON_SALT: u64 = 0x5be0_cd19_137e_2179;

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

impl World {
    /// Guests going home may have visited a guild's hall: the first of
    /// them whose best labor is that of a guild with a standing hall may
    /// leave a book there, once in [`BOOK_ONE_IN`] stays.
    pub(super) fn guests_visit_halls(&mut self, members: &[PersonId], stay: u32) {
        let roll = hash(self.tick ^ BOOK_SALT, 44, i64::from(stay), 0);
        if !roll.is_multiple_of(BOOK_ONE_IN) {
            return;
        }
        for &guest in members {
            let Some((labor, level)) = self.people.top_skill(guest) else {
                continue;
            };
            let slot = labor_index(labor) as u8;
            if !self.guilds.iter().any(|g| g.hall && g.labor == slot) {
                continue;
            }
            let hall = self
                .zones
                .iter()
                .filter(|(_, z)| z.kind == ZoneKind::Guildhall && z.guild == Some(slot))
                .flat_map(|(_, z)| z.area.positions())
                .find(|&p| self.map.walkable(p));
            if let Some(at) = hall {
                self.leave_guild_book(guest, slot, level, at);
                return;
            }
        }
    }

    /// The guest writes down what they know of their labor and leaves it
    /// at the hall. It can teach up to the guest's own level.
    fn leave_guild_book(&mut self, guest: PersonId, slot: u8, level: u8, at: Pos) {
        let language = self.people.get(guest).folk.speech();
        let title = format!("On {}", labor_name(LABORS[usize::from(slot)]));
        let item = self.write_book(
            at,
            title,
            Some(guest),
            Medium::Scroll,
            language,
            vec![crate::Knowledge::Lore(slot)],
        );
        self.grade_wide_book(item);
        if let Some(book) = self.items.get(item).and_then(|i| i.book) {
            self.people.lore.books[book as usize].taught_level = level;
        }
    }

    /// A reader of a guest's guild book learns its labor by 1 to 3
    /// levels, never past the guest's level nor [`BOOK_LEVEL_CAP`], and
    /// only the first time any book of that labor is read.
    pub(super) fn learn_from_guild_book(&mut self, cid: crate::CitizenId, book: BookId) {
        let Some(b) = self.people.lore.books.get(book as usize) else {
            return;
        };
        let cap = b.taught_level.min(BOOK_LEVEL_CAP);
        let Some(slot) = b.contents.iter().find_map(|k| match k {
            crate::Knowledge::Lore(s) if cap > 0 && usize::from(*s) < LABORS.len() => Some(*s),
            _ => None,
        }) else {
            return;
        };
        let mut rng = Rng::mixed(u64::from(cid.index()) << 32 ^ u64::from(book) ^ LESSON_SALT);
        let gain = rng.range_i32(1, BOOK_MAX_GAIN + 1) as u8;
        let c = self.citizens.get_mut(cid).expect("live");
        if c.lore_taken & (1 << slot) != 0 {
            return;
        }
        c.lore_taken |= 1 << slot;
        c.skills.teach(LABORS[usize::from(slot)], gain, cap);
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

    fn hall_for(w: &mut World, slot: u8, stands: bool) -> Pos {
        w.guilds.push(Guild {
            labor: slot,
            members: Vec::new(),
            tiles: 1,
            deadline: None,
            rest_until: 0,
            hall: stands,
        });
        let at = Pos::new(0, 8 + i32::from(slot), Z);
        w.zones.insert(Zone {
            kind: ZoneKind::Guildhall,
            area: Area::single(at),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: Some(slot),
        });
        at
    }

    /// A world with a guest, their best labor's slot and their level there.
    fn guest() -> (World, PersonId, u8, u8) {
        let mut w = testkit::hall();
        testkit::folk(&mut w, 1);
        let (who, labor, level) = w
            .people
            .living()
            .into_iter()
            .find_map(|p| w.people.top_skill(p).map(|(l, lv)| (p, l, lv)))
            .expect("someone with a skill");
        (w, who, labor_index(labor) as u8, level)
    }

    fn books_at(w: &World, at: Pos) -> Vec<BookId> {
        w.items_at(at)
            .iter()
            .filter_map(|&i| w.items.get(i)?.book)
            .collect()
    }

    fn visits(w: &mut World, who: PersonId, from: u32, to: u32) -> u32 {
        (from..to)
            .filter(|&stay| {
                let before = w.people.lore.books.len();
                w.guests_visit_halls(&[who], stay);
                w.people.lore.books.len() > before
            })
            .count() as u32
    }

    fn lesson(w: &mut World, slot: u8, level: u8) -> BookId {
        w.leave_guild_book(0, slot, level, Pos::new(1, 7, Z));
        w.people.lore.books.len() as BookId - 1
    }

    fn reader(w: &mut World, x: i32, level: u8) -> crate::CitizenId {
        let id = testkit::citizen(w, x, 1);
        let c = w.citizens.get_mut(id).unwrap();
        c.skills.raise_for_tests(level, 0);
        id
    }

    fn level(w: &World, id: crate::CitizenId, slot: u8) -> u8 {
        w.citizens
            .get(id)
            .unwrap()
            .skills
            .level(LABORS[usize::from(slot)])
    }

    #[test]
    fn a_guest_of_a_guild_with_a_hall_leaves_a_book_there_one_stay_in_three() {
        let (mut w, who, slot, lv) = guest();
        let at = hall_for(&mut w, slot, true);
        let n = visits(&mut w, who, 0, 300);
        assert!((60..=140).contains(&n), "{n} books in 300 stays");
        let book = books_at(&w, at)[0];
        let b = &w.people.lore.books[book as usize];
        assert_eq!(b.contents, vec![crate::Knowledge::Lore(slot)]);
        assert_eq!((b.author, b.taught_level), (Some(who), lv));
        assert!(b.title.starts_with("On "));
    }

    #[test]
    fn no_book_without_a_standing_hall_of_the_guests_own_labor() {
        let (mut w, who, slot, _) = guest();
        assert_eq!(visits(&mut w, who, 0, 100), 0);
        hall_for(&mut w, slot, false);
        assert_eq!(visits(&mut w, who, 0, 100), 0);
        let mut other = guest().0;
        hall_for(&mut other, (slot + 1) % 10, true);
        assert_eq!(visits(&mut other, who, 0, 100), 0);
    }

    #[test]
    fn a_guild_book_lifts_its_labor_by_one_to_three_levels() {
        let (mut w, ..) = guest();
        let mut seen = [false; 4];
        for i in 0..40 {
            let id = reader(&mut w, i, 2);
            let book = lesson(&mut w, 0, 9);
            w.learn_from_guild_book(id, book);
            let gained = level(&w, id, 0) - 2;
            assert!((1..=3).contains(&gained), "gained {gained}");
            seen[usize::from(gained)] = true;
            assert_eq!(level(&w, id, 1), 2);
        }
        assert_eq!(seen, [false, true, true, true]);
    }

    #[test]
    fn a_guild_book_never_lifts_past_the_guests_level() {
        let (mut w, ..) = guest();
        for i in 0..30 {
            let id = reader(&mut w, i, 0);
            let book = lesson(&mut w, 0, 1);
            w.learn_from_guild_book(id, book);
            assert_eq!(level(&w, id, 0), 1);
        }
        let id = reader(&mut w, 30, 3);
        let book = lesson(&mut w, 0, 2);
        w.learn_from_guild_book(id, book);
        assert_eq!(level(&w, id, 0), 3);
    }

    #[test]
    fn a_guild_book_never_lifts_past_level_twelve_whatever_the_guest_knows() {
        let (mut w, ..) = guest();
        for i in 0..30 {
            let id = reader(&mut w, i, 11);
            let book = lesson(&mut w, 0, 20);
            w.learn_from_guild_book(id, book);
            assert_eq!(level(&w, id, 0), 12);
        }
        let id = reader(&mut w, 30, 12);
        let book = lesson(&mut w, 0, 20);
        w.learn_from_guild_book(id, book);
        assert_eq!(level(&w, id, 0), 12);
        let id = reader(&mut w, 31, 14);
        w.learn_from_guild_book(id, book);
        assert_eq!(level(&w, id, 0), 14);
    }

    #[test]
    fn a_labor_teaches_once_even_from_another_book_but_each_labor_teaches() {
        let (mut w, ..) = guest();
        let id = reader(&mut w, 0, 0);
        let first = lesson(&mut w, 0, 10);
        w.learn_from_guild_book(id, first);
        let after = level(&w, id, 0);
        assert!(after > 0);
        let second = lesson(&mut w, 0, 10);
        w.learn_from_guild_book(id, second);
        w.learn_from_guild_book(id, first);
        assert_eq!(level(&w, id, 0), after);
        let other = lesson(&mut w, 1, 10);
        w.learn_from_guild_book(id, other);
        assert!(level(&w, id, 1) > 0);
        assert_eq!(level(&w, id, 0), after);
    }

    #[test]
    fn a_plain_book_or_one_that_teaches_nothing_leaves_skills_alone() {
        let (mut w, ..) = guest();
        let id = reader(&mut w, 0, 2);
        let at = Pos::new(1, 7, Z);
        w.write_book(
            at,
            "On Mining".into(),
            None,
            Medium::Scroll,
            crate::Folk::Men,
            vec![crate::Knowledge::Lore(0)],
        );
        let plain = w.people.lore.books.len() as BookId - 1;
        w.learn_from_guild_book(id, plain);
        let zero = lesson(&mut w, 0, 0);
        w.learn_from_guild_book(id, zero);
        assert_eq!(
            (level(&w, id, 0), w.citizens.get(id).unwrap().lore_taken),
            (2, 0)
        );
    }

    #[test]
    fn reading_the_book_at_the_hall_teaches_once_and_is_enjoyed_every_time() {
        let mut w = testkit::hostile_colony(0, 1);
        let (id, _) = w.citizens.iter().next().unwrap();
        let at = w.citizens.get(id).unwrap().pos;
        w.zones.insert(Zone {
            kind: ZoneKind::Guildhall,
            area: Area::single(at),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: Some(0),
        });
        w.leave_guild_book(0, 0, 6, at);
        let book = books_at(&w, at)[0];
        assert_eq!(w.library_book_ids(), vec![book]);
        assert!(w.reading_spots().contains(&at));
        w.citizens.get_mut(id).unwrap().skills.raise_for_tests(0, 0);
        let mut enjoyed = Vec::new();
        for _ in 0..2 {
            w.citizens.get_mut(id).unwrap().reading =
                Some(super::super::library::Reading { at, book, left: 1 });
            w.work_reading(id);
            let c = w.citizens.get(id).unwrap();
            enjoyed.push(c.feelings.top_thoughts(20).contains(&ThoughtKind::Read(1)));
        }
        assert_eq!(enjoyed, [true, true]);
        let c = w.citizens.get(id).unwrap();
        assert!((1..=3).contains(&c.skills.level(Labors::MINING)));
    }

    #[test]
    fn a_guild_without_a_hall_zone_gets_no_book_in_a_hall_of_another_labor() {
        let (mut w, who, slot, _) = guest();
        w.guilds.push(Guild {
            labor: slot,
            members: Vec::new(),
            tiles: 1,
            deadline: None,
            rest_until: 0,
            hall: true,
        });
        w.zones.insert(Zone {
            kind: ZoneKind::Guildhall,
            area: Area::single(Pos::new(0, 8, Z)),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: Some((slot + 1) % 10),
        });
        assert_eq!(visits(&mut w, who, 0, 100), 0);
    }

    #[test]
    fn readers_of_one_book_gain_differently_by_who_they_are() {
        let (mut w, ..) = guest();
        let book = lesson(&mut w, 0, 9);
        let mut seen = [false; 4];
        for i in 0..40 {
            let id = reader(&mut w, i, 2);
            w.learn_from_guild_book(id, book);
            seen[usize::from(level(&w, id, 0) - 2)] = true;
        }
        assert_eq!(seen, [false, true, true, true]);
    }

    #[test]
    fn a_labor_past_the_first_teaches_once_and_marks_its_own_bit() {
        let (mut w, ..) = guest();
        let id = reader(&mut w, 0, 0);
        let first = lesson(&mut w, 3, 10);
        w.learn_from_guild_book(id, first);
        assert_eq!(w.citizens.get(id).unwrap().lore_taken, 1 << 3);
        let after = level(&w, id, 3);
        assert!(after > 0);
        let second = lesson(&mut w, 3, 10);
        for _ in 0..3 {
            w.learn_from_guild_book(id, second);
        }
        assert_eq!(level(&w, id, 3), after);
        let other = lesson(&mut w, 5, 10);
        w.learn_from_guild_book(id, other);
        assert_eq!(w.citizens.get(id).unwrap().lore_taken, 1 << 3 | 1 << 5);
    }

    #[test]
    fn a_book_of_a_labor_that_does_not_exist_leaves_skills_alone() {
        let (mut w, ..) = guest();
        let id = reader(&mut w, 0, 2);
        w.write_book(
            Pos::new(1, 7, Z),
            "On nothing".into(),
            None,
            Medium::Scroll,
            crate::Folk::Men,
            vec![crate::Knowledge::Lore(LABORS.len() as u8)],
        );
        let book = w.people.lore.books.len() as BookId - 1;
        w.people.lore.books[book as usize].taught_level = 5;
        w.learn_from_guild_book(id, book);
        assert_eq!(w.citizens.get(id).unwrap().lore_taken, 0);
        assert_eq!(level(&w, id, 0), 2);
    }

    #[test]
    fn what_a_citizen_took_from_books_is_part_of_the_state_hash() {
        let hashed = |taken: u16| {
            let mut w = testkit::hall();
            let id = testkit::citizen(&mut w, 0, 0);
            w.citizens.get_mut(id).unwrap().lore_taken = taken;
            w.state_hash()
        };
        assert_ne!(hashed(1), hashed(2));
        assert_ne!(hashed(0), hashed(1));
    }

    fn stay_ends(w: &mut World, who: PersonId, id: u32) -> bool {
        let party = crate::Party {
            id,
            purpose: crate::Purpose::Visitor(crate::VisitorKind::Performer),
            members: vec![who],
            from: 0,
            route: vec![(0, 0), (5, 5)],
            leg: 0,
            days_left: 0,
            homeward: false,
            bound_for: None,
            treaty: None,
            agreed: None,
        };
        let before = w.people.lore.books.len();
        w.stay = Some(super::super::Stay {
            party,
            kind: crate::VisitorKind::Performer,
            at: Pos::new(0, 0, Z),
            days_left: 1,
            offers: Vec::new(),
        });
        w.stay_day();
        w.people.lore.books.len() > before
    }

    fn ended(w: &World) -> usize {
        w.events()
            .iter()
            .filter(|e| matches!(e, Event::VisitEnded { .. }))
            .count()
    }

    #[test]
    fn a_stay_that_ends_is_told_and_its_guest_may_leave_a_book_at_the_hall() {
        let (mut w, who, slot, _) = guest();
        w.set_world_map(crate::WorldMap::new(
            &crate::Atlas::generate(5, 65),
            (32, 32),
        ));
        let at = hall_for(&mut w, slot, true);
        let left = (0..60).filter(|&id| stay_ends(&mut w, who, id)).count();
        assert_eq!(ended(&w), 60);
        assert!(w.stay().is_none());
        assert!((10..=30).contains(&left), "{left} books in 60 stays");
        assert_eq!(books_at(&w, at).len(), left);
    }

    #[test]
    fn no_book_is_left_at_the_hall_while_a_raid_is_on() {
        let (mut w, who, slot, _) = guest();
        w.set_world_map(crate::WorldMap::new(
            &crate::Atlas::generate(5, 65),
            (32, 32),
        ));
        hall_for(&mut w, slot, true);
        w.raid = true;
        assert!(w.under_raid());
        assert!((0..60).all(|id| !stay_ends(&mut w, who, id)));
        assert_eq!(ended(&w), 60);
    }

    #[test]
    fn an_idle_reader_who_is_due_goes_to_the_hall_to_read_its_book() {
        let mut w = testkit::hostile_colony(0, 1);
        let (id, _) = w.citizens.iter().next().unwrap();
        let at = w.citizens.get(id).unwrap().pos;
        w.zones.insert(Zone {
            kind: ZoneKind::Guildhall,
            area: Area::single(at),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: Some(0),
        });
        let own = w.citizens.get(id).unwrap().person.expect("a person");
        w.leave_guild_book(own, 0, 6, at);
        let book = books_at(&w, at)[0];
        let c = w.citizens.get_mut(id).unwrap();
        c.skills.raise_for_tests(3, 0);
        c.read_last = 0;
        let mut sent = None;
        for t in 0..60 {
            w.tick = crate::READ_EVERY + t;
            w.assign_readings();
            if let Some(r) = w.citizens.get(id).unwrap().reading {
                sent = Some(r);
                break;
            }
        }
        let r = sent.expect("a due idle reader is sent");
        assert_eq!((r.at, r.book), (at, book));
    }
}
