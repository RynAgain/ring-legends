//! Clothes. Each citizen has one normal set, and where it gets cold one
//! winter set too. They wear winter clothes in the cold part of the year and
//! the normal ones in the rest, and only the set that is on wears out. The
//! other hangs in their wardrobe, or is in their pack.
//!
//! When a set is nearly gone the citizen takes a spare from their own pack,
//! if they came with one (at home, when it hangs in a wardrobe), or else a
//! free set from the colony's stock. Whoever has nothing left goes ragged and
//! unhappy, and whoever is out in the frost without winter clothes gets cold.
//! Everyday leather keeps out a little of it.

use super::{Citizen, CitizenId, ItemKind, ThoughtKind, World, Worn};
use crate::{DAY_TICKS, DAYS_PER_YEAR, Labors, MaterialId, Quality, Rng, material};

const DRESS_SALT: u64 = 0x31c7_a5d2_0e94_b6f3;

/// Days a new set lasts.
pub const CLOTHES_DAYS: u16 = 60;
/// Days left at which a citizen looks for a new set.
pub const REPLACE_AT: u16 = 8;
/// Days left at which the set counts as tattered.
pub const TATTERED_AT: u16 = 3;
/// Days a new winter set lasts. It is worn for a third to two thirds of the
/// year.
pub const WINTER_DAYS: u16 = 120;
/// Spare sets someone who arrives brings: with the set they have on, clothes
/// for nearly two years. Where it gets cold one of them is a winter set.
pub const ARRIVAL_SPARES: usize = 5;

/// Hundredths of a degree at which winter clothes come out, as soon as a day
/// this cold is [`AHEAD`] days off or less.
const PUT_ON_AT: i32 = 200;
const AHEAD: i64 = 5;
/// They are put away once no day as cold as this is left before summer.
const PUT_AWAY_AT: i32 = 300;
/// Days into the year of the middle of summer and of winter.
const MIDSUMMER: i64 = 60;
const MIDWINTER: i64 = 140;
/// Days a citizen with a wardrobe may take to come home and change.
const GRACE: u64 = 2;

/// Degrees at which it freezes, and at which winter clothes are too warm.
const FROST: i32 = 0;
const HOT: i32 = 18;
/// How cold someone is, to this much. It grows by 2 every time they are
/// found out in the frost without winter clothes, by 1 in leather, and
/// passes by 1.
const CHILL_MOST: u8 = 20;
/// This cold, work outdoors takes [`CHILLED_PERCENT`] of its time.
pub const CHILLED_AT: u8 = 10;
const CHILLED_PERCENT: u32 = 125;

/// Work done for the most part under the open sky.
const OUTDOOR: [Labors; 4] = [
    Labors::WOODCUTTING,
    Labors::HUNTING,
    Labors::FARMING,
    Labors::TAMING,
];

/// The set a citizen does not have on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PutAway {
    pub made: MaterialId,
    /// Days of wear left in it.
    pub left: u16,
}

/// What a citizen has besides [`Citizen::clothes`].
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Sets {
    /// The set they have on is their winter one.
    pub winter_on: bool,
    /// The other set: the normal one while the winter one is on.
    pub away: Option<PutAway>,
    /// How cold they are, for want of winter clothes.
    pub chill: u8,
}

impl Citizen {
    /// The days left in the normal set and in the winter set. None left is as
    /// good as no set.
    fn days_left(&self) -> [u16; 2] {
        let away = self.sets.away.map_or(0, |a| a.left);
        match self.sets.winter_on {
            true => [away, self.clothes],
            false => [self.clothes, away],
        }
    }

    pub(super) fn swap_sets(&mut self) {
        let other = self.sets.away.take().unwrap_or(PutAway {
            made: material::CLOTH,
            left: 0,
        });
        if self.clothes > 0 {
            self.sets.away = Some(PutAway {
                made: self.clad,
                left: self.clothes,
            });
        }
        (self.clad, self.clothes) = (other.made, other.left);
        self.sets.winter_on = !self.sets.winter_on;
    }

    /// Gives them a new set in place of the one of its kind.
    fn give_set(&mut self, winter: bool, made: MaterialId) {
        let left = if winter { WINTER_DAYS } else { CLOTHES_DAYS };
        if self.sets.winter_on == winter {
            (self.clad, self.clothes) = (made, left);
        } else {
            self.sets.away = Some(PutAway { made, left });
        }
    }

    /// How much sooner they do work outdoors than any other: the lower, the
    /// more of an outdoor worker.
    fn indoors(&self) -> (i32, std::cmp::Reverse<u8>, i32) {
        let held = |outdoor: bool| {
            crate::LABORS
                .into_iter()
                .filter(move |l| OUTDOOR.contains(l) == outdoor && self.labors.contains(*l))
        };
        let soonest = |outdoor| {
            let levels = held(outdoor).map(|l| i32::from(self.priority(l).level()));
            levels.min().unwrap_or(9)
        };
        let best = |outdoor| {
            let skills = held(outdoor).map(|l| i32::from(self.skills.level(l)));
            skills.max().unwrap_or(0)
        };
        (
            soonest(true) - soonest(false),
            std::cmp::Reverse(self.sets.chill),
            best(false) - best(true),
        )
    }
}

impl World {
    /// Days of wear a citizen has left in their clothes.
    pub fn clothes_left(&self, cid: CitizenId) -> u16 {
        self.citizens.get(cid).map_or(0, |c| c.clothes)
    }

    /// Whether the citizen's clothes are of warm leather.
    pub fn clad_warm(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .is_some_and(|c| c.clad == material::LEATHER)
    }

    /// Whether the set the citizen has on is their winter one.
    pub fn in_winter_clothes(&self, cid: CitizenId) -> bool {
        self.citizens.get(cid).is_some_and(|c| c.sets.winter_on)
    }

    /// The set the citizen owns and has not on.
    pub fn set_away(&self, cid: CitizenId) -> Option<PutAway> {
        self.citizens.get(cid).and_then(|c| c.sets.away)
    }

    /// Days of wear left in the citizen's normal set, worn or not.
    pub fn normal_left(&self, cid: CitizenId) -> u16 {
        self.citizens.get(cid).map_or(0, |c| c.days_left()[0])
    }

    /// Days of wear left in the citizen's winter set, worn or not.
    pub fn winter_left(&self, cid: CitizenId) -> u16 {
        self.citizens.get(cid).map_or(0, |c| c.days_left()[1])
    }

    /// Whether the usual winter day here is freezing, so that everyone wants
    /// winter clothes.
    pub fn gets_cold(&self) -> bool {
        self.winter_degrees().is_some_and(|d| d <= FROST)
    }

    /// Whether it is the part of the year for winter clothes.
    pub fn winter_wear(&self) -> bool {
        self.winter_wear_on(self.tick / DAY_TICKS)
    }

    /// Once in winter clothes nobody changes back before the middle of
    /// winter, and once out of them nobody puts them on again before that of
    /// summer, so a mild or a cold week changes nothing.
    fn winter_wear_on(&self, day: u64) -> bool {
        if !self.gets_cold() {
            return false;
        }
        const YEAR: i64 = DAYS_PER_YEAR as i64;
        let day = day as i64;
        let warmth = |d: i64| {
            // The days before the founding were like those of the next year.
            let d = if d < 0 { d + YEAR } else { d };
            self.warmth_on(d as u64).unwrap_or(i32::MAX)
        };
        let since = |mid: i64| (day - mid).rem_euclid(YEAR);
        if since(MIDSUMMER) < since(MIDWINTER) {
            return (day - since(MIDSUMMER)..=day + AHEAD).any(|d| warmth(d) <= PUT_ON_AT);
        }
        let summer = day + YEAR - since(MIDSUMMER);
        (day..summer).any(|d| warmth(d) <= PUT_AWAY_AT)
    }

    /// Days until the next part of the year for winter clothes, 0 in it, if
    /// it is `within` so many.
    pub fn winter_wear_within(&self, within: u64) -> Option<u64> {
        let today = self.tick / DAY_TICKS;
        self.gets_cold().then_some(())?;
        (0..=within).find(|d| self.winter_wear_on(today + d))
    }

    /// Spare sets in a citizen's pack.
    pub fn pack_sets(&self, cid: CitizenId) -> usize {
        self.citizens.get(cid).map_or(0, |c| c.pack.len())
    }

    /// Dresses a citizen who has just arrived for the site: leather where
    /// winter brings snow, cloth elsewhere, one set on and spares packed.
    pub(super) fn dress_for_site(&mut self, cid: CitizenId) {
        let made_of = if self.winter_snows() {
            material::LEATHER
        } else {
            material::CLOTH
        };
        // Each arrives with the set they have on worn a different amount, so
        // the colony's sets do not all fall due on one day.
        let mut rng = Rng::mixed(self.tick ^ DRESS_SALT ^ u64::from(cid.index()).rotate_left(17));
        let worn = rng.range_i32(i32::from(CLOTHES_DAYS / 2), i32::from(CLOTHES_DAYS) + 1);
        let (cold, winter) = (self.gets_cold(), self.winter_wear());
        let winter_left = rng.range_i32(i32::from(WINTER_DAYS * 3 / 4), i32::from(WINTER_DAYS) + 1);
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        c.clad = made_of;
        c.clothes = worn as u16;
        c.sets = Sets {
            away: cold.then_some(PutAway {
                made: material::LEATHER,
                left: winter_left as u16,
            }),
            ..Sets::default()
        };
        if winter {
            c.swap_sets();
        }
        c.pack = vec![
            Worn {
                kind: ItemKind::Clothes,
                material: made_of,
                quality: Quality::Plain,
            };
            ARRIVAL_SPARES - usize::from(cold)
        ];
        self.bring_keepsake(cid);
    }

    /// Whether the citizen's clothes are tattered or gone.
    pub fn tattered(&self, cid: CitizenId) -> bool {
        self.clothes_left(cid) <= TATTERED_AT
    }

    /// Citizens whose clothes are tattered or gone.
    pub fn tattered_count(&self) -> usize {
        self.citizens
            .iter()
            .filter(|&(id, _)| self.tattered(id))
            .count()
    }

    /// Citizens who have no normal set left to put on, or nearly none.
    pub fn due_clothes_count(&self) -> usize {
        self.citizens
            .iter()
            .filter(|(_, c)| wants(c, false))
            .count()
    }

    /// Citizens without a winter set, or nearly so, where it gets cold.
    pub fn due_winter_clothes_count(&self) -> usize {
        if !self.gets_cold() {
            return 0;
        }
        self.citizens.iter().filter(|(_, c)| wants(c, true)).count()
    }

    /// Spare normal sets lying in the colony, cloth or leather.
    pub fn spare_clothes(&self) -> usize {
        self.spare_sets(ItemKind::Clothes)
    }

    /// Spare winter sets lying in the colony, cloth or leather.
    pub fn spare_winter_clothes(&self) -> usize {
        self.spare_sets(ItemKind::WinterClothes)
    }

    fn spare_sets(&self, kind: ItemKind) -> usize {
        [material::CLOTH, material::LEATHER]
            .iter()
            .map(|&m| self.item_count(kind, m))
            .sum()
    }

    /// Takes a spare normal set from the citizen's pack, if there is one.
    pub(super) fn change_from_pack(&mut self, cid: CitizenId) -> bool {
        let Some(c) = self.citizens.get_mut(cid) else {
            return false;
        };
        let Some(set) = c.pack.pop() else {
            return false;
        };
        c.give_set(false, set.material);
        true
    }

    /// Puts on the set for the season, or the only one they have.
    pub(super) fn change_for_season(&mut self, cid: CitizenId, winter: bool) {
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        let [normal, warm] = c.days_left();
        if (warm > 0 && (winter || normal == 0)) != c.sets.winter_on {
            c.swap_sets();
        }
    }

    /// One day's wear of the set that is on, and a change of clothes for
    /// those who need one. Those with a wardrobe change when they next wake
    /// at home, but wait for it no longer than [`GRACE`] and not in frost,
    /// and go in tatters for it no longer than anyone.
    pub(super) fn wear_clothes(&mut self) {
        let today = self.tick / DAY_TICKS;
        let winter = self.winter_wear_on(today);
        let cold = self.gets_cold();
        let now = self.freezing() || self.winter_wear_on(today.saturating_sub(GRACE)) == winter;
        let ids: Vec<CitizenId> = self.citizens.iter().map(|(id, _)| id).collect();
        let mut short = [Vec::new(), Vec::new()];
        for id in ids {
            let c = self.citizens.get_mut(id).expect("listed");
            c.clothes = c.clothes.saturating_sub(1);
            let [normal, _] = c.days_left();
            let worn = !c.sets.winter_on;
            let change = (c.sets.away.is_some() || c.sets.winter_on)
                && (c.sets.winter_on != winter || c.clothes == 0);
            if change && (now || c.clothes == 0 || !self.hangs_clothes(id)) {
                self.change_for_season(id, winter);
            }
            if normal <= REPLACE_AT {
                let has_spare = self.pack_sets(id) > 0;
                let can_wait = has_spare && (normal > TATTERED_AT || !worn);
                if !(can_wait && self.hangs_clothes(id)) {
                    self.change_from_pack(id);
                }
            }
            let c = self.citizens.get(id).expect("listed");
            for (list, warm) in short.iter_mut().zip([false, true]) {
                if wants(c, warm) && (cold || !warm) {
                    list.push((c.indoors(), id));
                }
            }
        }
        if short.iter().all(Vec::is_empty) {
            return;
        }
        let [spare, warm] = self.free_clothes();
        let [normal, cold] = short;
        for (mut list, spare, kind) in [(normal, spare, false), (cold, warm, true)] {
            list.sort_unstable();
            for ((_, id), item) in list.into_iter().zip(spare) {
                let made_of = self.items.get(item).expect("listed").material;
                let c = self.citizens.get_mut(id).expect("listed");
                c.give_set(kind, made_of);
                self.change_for_season(id, winter);
                self.lift_item(item);
                self.items.remove(item);
            }
        }
    }

    /// Free normal and free winter sets, the first to take first.
    fn free_clothes(&self) -> [Vec<crate::ItemId>; 2] {
        let used = self.items_in_use();
        let mut out = [Vec::new(), Vec::new()];
        for (id, i) in self.items.iter() {
            let list = match i.kind {
                ItemKind::Clothes => 0,
                ItemKind::WinterClothes => 1,
                _ => continue,
            };
            if i.carrier.is_none() && !used.contains(&id) {
                out[list].push(id);
            }
        }
        out
    }

    /// Whether it freezes today where people want winter clothes.
    fn freezing(&self) -> bool {
        self.gets_cold() && self.temperature().is_some_and(|d| d <= FROST)
    }

    /// How a citizen takes the day's warmth in what they have on. Looked at
    /// every [`super::mood::MOOD_PERIOD`] ticks. With a `ward` against the
    /// cold they never freeze.
    pub(super) fn feel_the_cold(&mut self, cid: CitizenId, ward: bool) -> Option<ThoughtKind> {
        let c = self.citizens.get(cid)?;
        let (on, leather, chill) = (c.sets.winter_on, c.clad == material::LEATHER, c.sets.chill);
        if on && self.temperature().is_some_and(|d| d >= HOT) {
            return Some(ThoughtKind::TooWarm);
        }
        let cold = !on && !ward && self.freezing() && self.open_sky(c.pos);
        if !cold && chill == 0 {
            return None;
        }
        let c = self.citizens.get_mut(cid)?;
        if !cold {
            c.sets.chill -= 1;
            return None;
        }
        let bite = if leather { 1 } else { 2 };
        c.sets.chill = (chill + bite).min(CHILL_MOST);
        Some(ThoughtKind::Freezing(bite as i8 * 2 - 1))
    }

    /// Whether the cold has got to the citizen.
    pub fn chilled(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .is_some_and(|c| c.sets.chill >= CHILLED_AT)
    }

    /// Percent of the usual time work takes someone who is out in the cold
    /// without winter clothes.
    pub(super) fn cold_slowdown(&self, cid: CitizenId) -> u32 {
        let out =
            |c: &Citizen| c.sets.chill >= CHILLED_AT && !c.sets.winter_on && self.open_sky(c.pos);
        match self.citizens.get(cid).is_some_and(out) {
            true => CHILLED_PERCENT,
            false => 100,
        }
    }

    /// The dead leave both their sets where they fell, but for one worn more
    /// than half out.
    pub(super) fn leave_clothes(&mut self, dead: &Citizen) {
        let on = PutAway {
            made: dead.clad,
            left: dead.clothes,
        };
        let sets = [
            (Some(on), dead.sets.winter_on),
            (dead.sets.away, !dead.sets.winter_on),
        ];
        for (set, winter) in sets {
            let (kind, most) = match winter {
                true => (ItemKind::WinterClothes, WINTER_DAYS),
                false => (ItemKind::Clothes, CLOTHES_DAYS),
            };
            if let Some(set) = set.filter(|s| s.left >= most / 2) {
                self.make_item_capped(dead.pos, kind, set.made, 0, None, Quality::Plain);
            }
        }
    }

    /// The sets of those who have more to say than that they wear a normal
    /// one.
    pub fn sets_to_save(&self) -> Vec<(CitizenId, Sets)> {
        let all = self.citizens.iter().map(|(id, c)| (id, c.sets));
        all.filter(|(_, s)| *s != Sets::default()).collect()
    }

    pub(crate) fn take_saved_sets(&mut self, sets: Vec<(CitizenId, Sets)>) {
        for (id, sets) in sets {
            if let Some(c) = self.citizens.get_mut(id) {
                c.sets = sets;
            }
        }
    }

    pub(super) fn hash_clothes(&self, h: &mut super::Fnv) {
        for (_, c) in self.citizens.iter() {
            h.write(u64::from(c.clothes) | u64::from(c.clad) << 16);
            let Sets {
                winter_on,
                away,
                chill,
            } = c.sets;
            h.write(u64::from(winter_on) | u64::from(chill) << 8);
            if let Some(a) = away {
                h.write(u64::from(a.left) | u64::from(a.made) << 16);
            }
            for set in &c.pack {
                h.write(u64::from(set.material));
            }
        }
    }
}

/// Whether someone lacks a normal or a `winter` set that will last.
fn wants(c: &Citizen, winter: bool) -> bool {
    c.days_left()[usize::from(winter)] <= REPLACE_AT && (winter || c.pack.is_empty())
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::super::weather::Climate;
    use super::*;
    use crate::{Command, Pos, Register};

    fn world_in(temperature: i8, rain: u8) -> World {
        let mut w = testkit::hall();
        w.world_map.climate = Some(Climate { temperature, rain });
        w
    }

    fn arrive(w: &mut World, x: i32) -> CitizenId {
        let id = testkit::citizen(w, x, 0);
        w.dress_for_site(id);
        id
    }

    #[test]
    fn winter_snow_needs_frost_and_rain() {
        // Winter is 12 degrees colder than the year's mean.
        assert!(world_in(12, 1).winter_snows());
        assert!(world_in(-100, 100).winter_snows());
        assert!(!world_in(13, 100).winter_snows());
        assert!(!world_in(-100, 0).winter_snows());
        assert!(!testkit::hall().winter_snows());
    }

    #[test]
    fn arrivals_dress_for_the_site() {
        let mut snowy = world_in(0, 50);
        let id = arrive(&mut snowy, 0);
        assert!(snowy.clad_warm(id));
        assert_eq!(snowy.citizens.get(id).unwrap().clad, material::LEATHER);
        for mut w in [world_in(13, 50), world_in(0, 0), testkit::hall()] {
            let id = arrive(&mut w, 0);
            assert!(w.in_winter_clothes(id) || !w.clad_warm(id));
            let c = w.citizens.get(id).unwrap();
            assert!(c.pack.iter().all(|s| s.material == material::CLOTH));
        }
    }

    #[test]
    fn arrivals_carry_spares_and_their_sets_wear_unevenly() {
        let mut w = testkit::hall();
        let mut left = Vec::new();
        for x in 0..30 {
            let id = arrive(&mut w, x);
            assert_eq!(w.pack_sets(id), ARRIVAL_SPARES);
            let c = w.citizens.get(id).unwrap();
            assert!(
                c.pack
                    .iter()
                    .all(|s| s.kind == ItemKind::Clothes && s.material == material::CLOTH)
            );
            left.push(w.clothes_left(id));
        }
        assert!(
            left.iter()
                .all(|&d| (CLOTHES_DAYS / 2..=CLOTHES_DAYS).contains(&d))
        );
        assert!(left.iter().any(|&d| d < CLOTHES_DAYS));
        left.sort_unstable();
        left.dedup();
        assert!(left.len() >= 5, "{left:?}");
        let gone = testkit::citizen(&mut w, 31, 0);
        w.citizens.remove(gone);
        assert_eq!(w.pack_sets(gone), 0);
        assert!(!w.clad_warm(gone));
    }

    #[test]
    fn an_arrival_dressed_twice_gets_one_pack() {
        let mut w = testkit::hall();
        let id = arrive(&mut w, 0);
        w.dress_for_site(id);
        assert_eq!(w.pack_sets(id), ARRIVAL_SPARES);
    }

    #[test]
    fn a_spawned_person_arrives_dressed_but_a_founder_does_not() {
        let mut w = testkit::hall();
        w.people = Register::lineage(5, 6);
        let founder = testkit::citizen(&mut w, 0, 0);
        w.submit(Command::SpawnPerson {
            at: Pos::new(3, 3, Z),
            person: w.people.living()[0],
        });
        w.apply_pending();
        let (id, _) = w
            .citizens
            .iter()
            .find(|&(id, _)| id != founder)
            .expect("the arrival");
        assert_eq!(w.pack_sets(id), ARRIVAL_SPARES);
        assert_eq!(w.pack_sets(founder), 0);
    }

    #[test]
    fn a_returning_citizen_is_not_dressed_again() {
        let mut w = testkit::hall();
        w.people = Register::lineage(5, 6);
        let who = w.people.living()[0];
        let id = w.spawn_person(Pos::new(3, 3, Z), who).expect("spawned");
        assert_eq!(w.pack_sets(id), 0);
        assert_eq!(w.clothes_left(id), CLOTHES_DAYS);
        assert!(w.spawn_person(Pos::new(3, 3, Z), who).is_none());
    }

    #[test]
    fn a_party_that_walks_in_arrives_dressed() {
        let mut w = world_in(0, 50);
        w.people = Register::lineage(5, 6);
        let party = crate::Party {
            id: 0,
            purpose: crate::Purpose::Raid,
            members: w.people.living()[..2].to_vec(),
            from: 0,
            route: Vec::new(),
            leg: 0,
            days_left: 0,
            homeward: false,
            bound_for: None,
            treaty: None,
            agreed: None,
        };
        w.welcome_party(&party, Pos::new(3, 3, Z));
        assert_eq!(w.citizens.len(), 2);
        for (id, _) in w.citizens.iter() {
            assert_eq!(w.pack_sets(id), ARRIVAL_SPARES - 1);
            assert!(w.clad_warm(id) && w.winter_left(id) > 0);
        }
    }

    #[test]
    fn settlers_arrive_dressed() {
        let mut w = World::new(crate::Map::layered(1, 1, 1, 10, &mut crate::Rng::new(1)));
        w.world_map.climate = Some(Climate {
            temperature: 0,
            rain: 50,
        });
        w.people = Register::lineage(5, 6);
        w.send_settlers(3, &[]);
        assert_eq!(w.citizens.len(), 3);
        for (id, _) in w.citizens.iter() {
            assert_eq!(w.pack_sets(id), ARRIVAL_SPARES - 1);
            assert!(w.clad_warm(id) && w.winter_left(id) > 0);
        }
    }

    #[test]
    fn a_worn_out_set_is_swapped_for_one_from_the_pack_first() {
        let mut w = testkit::hall();
        let id = arrive(&mut w, 0);
        w.citizens.get_mut(id).unwrap().clothes = REPLACE_AT + 2;
        w.wear_clothes();
        assert_eq!(w.clothes_left(id), REPLACE_AT + 1);
        assert_eq!(w.pack_sets(id), ARRIVAL_SPARES);
        w.make_item(
            Pos::new(2, 2, Z),
            ItemKind::Clothes,
            material::LEATHER,
            0,
            None,
        );
        w.wear_clothes();
        assert_eq!(w.clothes_left(id), CLOTHES_DAYS);
        assert_eq!(w.pack_sets(id), ARRIVAL_SPARES - 1);
        assert_eq!(w.spare_clothes(), 1);
        assert_eq!(w.citizens.get(id).unwrap().clad, material::CLOTH);
    }

    #[test]
    fn a_pack_of_leather_makes_the_citizen_warm() {
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 0, 0);
        w.citizens.get_mut(id).unwrap().clothes = REPLACE_AT + 1;
        w.citizens.get_mut(id).unwrap().pack.push(Worn {
            kind: ItemKind::Clothes,
            material: material::LEATHER,
            quality: Quality::Plain,
        });
        assert!(!w.clad_warm(id));
        w.wear_clothes();
        assert!(w.clad_warm(id));
    }

    #[test]
    fn a_stock_set_clothes_the_citizen_in_what_it_is_made_of() {
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 0, 0);
        w.citizens.get_mut(id).unwrap().clothes = REPLACE_AT + 1;
        w.make_item(
            Pos::new(2, 2, Z),
            ItemKind::Clothes,
            material::LEATHER,
            0,
            None,
        );
        w.wear_clothes();
        assert!(w.clad_warm(id));
        assert_eq!(w.clothes_left(id), CLOTHES_DAYS);
        assert_eq!(w.spare_clothes(), 0);
    }

    #[test]
    fn with_no_pack_and_no_stock_the_set_runs_out() {
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 0, 0);
        w.citizens.get_mut(id).unwrap().clothes = 1;
        w.wear_clothes();
        assert_eq!(w.clothes_left(id), 0);
        w.wear_clothes();
        assert_eq!(w.clothes_left(id), 0);
    }

    #[test]
    fn what_is_worn_and_packed_is_in_the_state_hash() {
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 0, 0);
        let hash = |w: &World| {
            let mut h = super::super::Fnv::new();
            w.hash_clothes(&mut h);
            h.finish()
        };
        let plain = hash(&w);
        w.citizens.get_mut(id).unwrap().clad = material::LEATHER;
        let leather = hash(&w);
        assert_ne!(plain, leather);
        w.citizens.get_mut(id).unwrap().pack.push(Worn {
            kind: ItemKind::Clothes,
            material: material::CLOTH,
            quality: Quality::Plain,
        });
        let packed = hash(&w);
        assert_ne!(leather, packed);
        w.citizens.get_mut(id).unwrap().pack[0].material = material::LEATHER;
        assert_ne!(packed, hash(&w));
    }

    #[test]
    fn dressing_survives_a_save() {
        let mut w = world_in(0, 50);
        let id = arrive(&mut w, 0);
        w.citizens.get_mut(id).unwrap().sets.chill = 3;
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.pack_sets(id), ARRIVAL_SPARES - 1);
        assert!(back.clad_warm(id));
        let sets = |w: &World| w.citizens.get(id).unwrap().sets;
        assert_eq!(sets(&back), sets(&w));
        assert!(sets(&back).away.is_some());
        assert_eq!(back.state_hash(), w.state_hash());
    }

    /// Two years of days from the middle of a summer.
    fn years() -> std::ops::Range<u64> {
        MIDSUMMER as u64..MIDSUMMER as u64 + 2 * DAYS_PER_YEAR
    }

    fn day(w: &mut World, day: u64) {
        w.tick = day * DAY_TICKS;
        w.wear_clothes();
    }

    fn put(w: &mut World, kind: ItemKind, n: i32) {
        for i in 0..n {
            w.make_item(Pos::new(i % 30, 5, Z), kind, material::CLOTH, 0, None);
        }
    }

    fn sets_of(w: &World, id: CitizenId) -> Sets {
        w.citizens.get(id).unwrap().sets
    }

    #[test]
    fn all_change_before_the_frost_and_back_in_spring_once_a_year() {
        for temperature in [4, 6, 8, 10, 12] {
            let mut w = world_in(temperature, 50);
            w.tick = years().start * DAY_TICKS;
            let ids: Vec<_> = (0..6).map(|x| arrive(&mut w, x)).collect();
            put(&mut w, ItemKind::Clothes, 20);
            put(&mut w, ItemKind::WinterClothes, 20);
            let mut changes = Vec::new();
            for d in years() {
                let before: Vec<Sets> = ids.iter().map(|&id| sets_of(&w, id)).collect();
                day(&mut w, d);
                let frost = w.warmth_on(d).unwrap() <= 0;
                // Autumn and winter to its middle, or the rest of the year.
                let autumn = (MIDSUMMER..MIDWINTER).contains(&((d % DAYS_PER_YEAR) as i64));
                for (&id, old) in ids.iter().zip(&before) {
                    let now = sets_of(&w, id);
                    assert!(!frost || now.winter_on, "{temperature}: day {d} in frost");
                    if now.winter_on != old.winter_on {
                        changes.push((id, d / DAYS_PER_YEAR, now.winter_on));
                        assert_eq!(now.winter_on, autumn, "{temperature}: day {d}");
                    } else if let Some((old, now)) = old.away.zip(now.away) {
                        assert!(now.left >= old.left, "the one put away does not wear");
                    }
                }
            }
            for id in ids {
                let of = |on| changes.iter().filter(|c| c.0 == id && c.2 == on).count();
                assert_eq!((of(true), of(false)), (2, 2), "{temperature}: {changes:?}");
            }
        }
    }

    #[test]
    fn where_it_is_mild_nobody_wants_winter_clothes() {
        let mut w = world_in(13, 50);
        let ids: Vec<_> = (0..4).map(|x| arrive(&mut w, x)).collect();
        assert!(!w.gets_cold() && w.winter_wear_within(DAYS_PER_YEAR).is_none());
        put(&mut w, ItemKind::WinterClothes, 6);
        put(&mut w, ItemKind::Clothes, 12);
        for d in years() {
            day(&mut w, d);
            assert_eq!(w.due_winter_clothes_count(), 0);
            for &id in &ids {
                assert!(w.normal_left(id) > TATTERED_AT);
                assert_eq!(sets_of(&w, id), Sets::default());
            }
        }
        assert_eq!(w.spare_winter_clothes(), 6, "nobody took one");
    }

    #[test]
    fn the_cold_part_of_the_year_is_known_before_it_comes() {
        let mut w = world_in(6, 50);
        w.tick = MIDSUMMER as u64 * DAY_TICKS;
        let ahead = w.winter_wear_within(DAYS_PER_YEAR).expect("it gets cold");
        assert!((1..DAYS_PER_YEAR).contains(&ahead) && !w.winter_wear());
        w.tick += ahead * DAY_TICKS;
        assert!(w.winter_wear());
        assert_eq!(w.winter_wear_within(0), Some(0));
        w.tick -= DAY_TICKS;
        assert_eq!(w.winter_wear_within(0), None);
    }

    /// Nobody waits for wear to take the set they lack, and nobody takes a
    /// second of a kind.
    #[test]
    fn what_is_missing_is_taken_from_stock_at_once_and_only_once() {
        let mut w = world_in(6, 50);
        let id = testkit::citizen(&mut w, 0, 0);
        assert_eq!(w.due_winter_clothes_count(), 1);
        put(&mut w, ItemKind::WinterClothes, 3);
        put(&mut w, ItemKind::Clothes, 3);
        day(&mut w, 60);
        assert_eq!(w.winter_left(id), WINTER_DAYS);
        assert!(!w.in_winter_clothes(id), "it hangs until the cold");
        assert_eq!((w.spare_clothes(), w.spare_winter_clothes()), (3, 2));
        assert_eq!(w.due_winter_clothes_count(), 0);
        day(&mut w, 61);
        assert_eq!((w.spare_clothes(), w.spare_winter_clothes()), (3, 2));
    }

    #[test]
    fn those_who_work_outside_get_the_first_winter_sets() {
        let mut w = world_in(6, 50);
        let ids: Vec<_> = (0..4).map(|x| testkit::citizen(&mut w, x, 0)).collect();
        for (i, &id) in ids.iter().enumerate() {
            let c = w.citizens.get_mut(id).unwrap();
            c.labors = match i {
                1 | 3 => Labors::FARMING,
                _ => Labors::CRAFTING,
            };
        }
        put(&mut w, ItemKind::WinterClothes, 2);
        day(&mut w, 0);
        let has: Vec<bool> = ids.iter().map(|&id| w.winter_left(id) > 0).collect();
        assert_eq!(has, [false, true, false, true]);
    }

    /// Opens the sky over where a citizen stands and sets a day of frost.
    fn out_in_the_frost(w: &mut World, x: i32) {
        let depth = w.map.size().2;
        for z in Z + 1..depth {
            let air = crate::Tile::new(material::STONE, crate::Shape::Open);
            w.map.set(Pos::new(x, 0, z), air);
        }
        let cold = (0..DAYS_PER_YEAR).find(|&d| w.warmth_on(d).unwrap() <= -300);
        w.tick = cold.expect("a day of frost") * DAY_TICKS;
    }

    #[test]
    fn frost_slows_only_those_who_are_out_in_it_without_winter_clothes() {
        let mut w = world_in(4, 0);
        let [out, leather, warm, inside] = [0, 1, 2, 3].map(|x| testkit::citizen(&mut w, x, 0));
        for x in 0..3 {
            out_in_the_frost(&mut w, x);
        }
        w.citizens.get_mut(leather).unwrap().clad = material::LEATHER;
        let c = w.citizens.get_mut(warm).unwrap();
        c.give_set(true, material::CLOTH);
        c.swap_sets();
        let look = |w: &mut World, id| w.feel_the_cold(id, false);
        assert_eq!(look(&mut w, out), Some(ThoughtKind::Freezing(3)));
        assert_eq!(look(&mut w, leather), Some(ThoughtKind::Freezing(1)));
        assert_eq!(look(&mut w, warm), None);
        assert_eq!(look(&mut w, inside), None);
        assert_eq!(w.feel_the_cold(out, true), None, "a ward keeps it off");
        assert_eq!(w.cold_slowdown(out), 100, "not at once");
        for _ in 0..5 {
            look(&mut w, out);
            look(&mut w, leather);
        }
        assert_eq!(w.cold_slowdown(out), CHILLED_PERCENT);
        assert_eq!(w.cold_slowdown(leather), 100, "leather holds longer");
        assert!(w.chilled(out) && !w.chilled(warm));
        for _ in 0..100 {
            look(&mut w, out);
        }
        assert!(sets_of(&w, out).chill <= CHILL_MOST);
        assert!(w.citizens.get(out).is_some(), "nobody dies of it");
        w.citizens.get_mut(out).unwrap().pos = Pos::new(5, 0, Z);
        assert_eq!(w.cold_slowdown(out), 100, "work under a roof is as ever");
        for _ in 0..CHILL_MOST {
            look(&mut w, out);
        }
        assert_eq!(sets_of(&w, out).chill, 0, "warm again");
    }

    #[test]
    fn winter_clothes_are_too_warm_on_a_hot_day() {
        let mut w = world_in(11, 50);
        let id = testkit::citizen(&mut w, 0, 0);
        let hot = (0..DAYS_PER_YEAR).find(|&d| w.warmth_on(d).unwrap() >= 1900);
        w.tick = hot.expect("a hot day") * DAY_TICKS;
        assert_eq!(w.feel_the_cold(id, false), None);
        let c = w.citizens.get_mut(id).unwrap();
        (c.sets.winter_on, c.sets.away) = (true, None);
        assert_eq!(w.feel_the_cold(id, false), Some(ThoughtKind::TooWarm));
    }

    /// With nothing else to put on they keep the winter set on in summer,
    /// and go back to the other kind when one is gone.
    #[test]
    fn they_wear_the_only_set_they_have() {
        let mut w = world_in(6, 50);
        let id = testkit::citizen(&mut w, 0, 0);
        w.citizens.get_mut(id).unwrap().clothes = 1;
        w.citizens.get_mut(id).unwrap().sets.away = Some(PutAway {
            made: material::CLOTH,
            left: 40,
        });
        day(&mut w, 60);
        assert!(w.in_winter_clothes(id));
        assert_eq!((w.normal_left(id), w.winter_left(id)), (0, 40));
        put(&mut w, ItemKind::Clothes, 1);
        day(&mut w, 61);
        assert!(!w.in_winter_clothes(id));
        assert_eq!((w.normal_left(id), w.winter_left(id)), (CLOTHES_DAYS, 39));
    }

    #[test]
    fn the_dead_leave_both_their_sets() {
        let mut w = world_in(6, 50);
        let ids = [0, 1].map(|x| testkit::citizen(&mut w, x, 0));
        for id in ids {
            let c = w.citizens.get_mut(id).unwrap();
            c.give_set(true, material::LEATHER);
        }
        w.citizens.get_mut(ids[1]).unwrap().clothes = CLOTHES_DAYS / 2 - 1;
        for id in ids {
            w.kill(id, crate::Death::OldAge);
        }
        assert_eq!(w.item_count(ItemKind::Clothes, material::CLOTH), 1);
        assert_eq!(w.item_count(ItemKind::WinterClothes, material::LEATHER), 2);
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_winter_set_takes_four_at_the_loom_and_the_tannery() {
        use crate::{Product, WorkshopKind};
        for (shop, of) in [
            (WorkshopKind::Loom, material::CLOTH),
            (WorkshopKind::Tannery, material::LEATHER),
        ] {
            let list = shop.recipes();
            let cost = |kind| {
                let r = list.iter().find(|r| r.product == Product::Item(kind));
                r.map(|r| (r.input, r.cost)).expect("made here")
            };
            assert_eq!(cost(ItemKind::WinterClothes), (of, 4));
            assert!(cost(ItemKind::Clothes).1 < 4);
            let last = list.last().unwrap().product;
            assert_eq!(
                last,
                Product::Item(ItemKind::WinterClothes),
                "old orders hold"
            );
        }
    }

    #[test]
    fn people_in_an_old_save_keep_what_they_wear() {
        let mut w = world_in(6, 50);
        let id = testkit::citizen(&mut w, 0, 0);
        let c = w.citizens.get_mut(id).unwrap();
        (c.clad, c.clothes) = (material::LEATHER, 33);
        let mut old = World::load_bytes(&w.save_bytes_as(108)).expect("an old save loads");
        assert_eq!(old.state_hash(), w.state_hash());
        assert_eq!((old.clothes_left(id), old.clad_warm(id)), (33, true));
        assert_eq!(old.due_winter_clothes_count(), 1);
        put(&mut old, ItemKind::WinterClothes, 1);
        day(&mut old, 60);
        assert_eq!(
            (old.normal_left(id), old.winter_left(id)),
            (32, WINTER_DAYS)
        );
    }
}
