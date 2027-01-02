//! Hunger, thirst and sleep.
//!
//! Each need rises by one a tick through four stages. Past `seek` an idle
//! citizen goes to meet it, past `urgent` they drop their work for it when
//! relief can be reached, and at `limit` hunger and thirst kill while
//! sleepiness makes them sleep where they stand. Citizens sleep on the
//! spot until beds exist.

use super::autoplan::distance;
use super::{CitizenId, ItemId, World, items, water};
use crate::{Death, DeathCause, Event, Happened, LifeStage, MaterialId, Pos, material};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Need {
    Hunger,
    Thirst,
    Sleep,
}

impl Need {
    pub const ALL: [Need; 3] = [Need::Hunger, Need::Thirst, Need::Sleep];

    pub fn def(self) -> &'static NeedDef {
        &NEEDS[self as usize]
    }

    /// Goods that meet this need, one unit at a time. Sleep needs none.
    pub fn relief(self) -> &'static [MaterialId] {
        match self {
            Need::Hunger => EDIBLE,
            Need::Thirst => &[material::DRINK, material::BREW],
            Need::Sleep => &[],
        }
    }

    /// Where the need stands after one unit of `m`. Meals and rations
    /// meet hunger in full; cured meat and raw food leave a citizen
    /// hungry again sooner.
    pub fn left_after(self, m: MaterialId) -> u16 {
        match m {
            material::CURED => 1_000,
            material::MEAT | material::SUNROOT | material::DIMCAP | material::MIRECAP => 1_500,
            material::BERRIES | material::APPLES | material::PEARS => 1_500,
            _ => 0,
        }
    }
}

/// Stage thresholds of one need, in ticks since it was last met.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct NeedDef {
    pub seek: u16,
    pub urgent: u16,
    pub critical: u16,
    pub limit: u16,
}

/// Everything a hungry citizen eats. Raw meat is eaten as it is.
pub const EDIBLE: &[MaterialId] = &[
    material::MEAL,
    material::GOOD_MEAL,
    material::FINE_MEAL,
    material::EXTRAVAGANT_MEAL,
    material::FOOD,
    material::CURED,
    material::MEAT,
    material::SUNROOT,
    material::DIMCAP,
    material::MIRECAP,
    material::BERRIES,
    material::APPLES,
    material::PEARS,
];

/// How a hungry citizen ranks what they eat, 0 the best: the better the
/// tier of a meal, the lower. Everything else ranks with a basic meal.
pub(super) fn diet_rank(m: MaterialId) -> u8 {
    4 - material::meal_tier(m).max(1)
}

pub const NEEDS: [NeedDef; 3] = [
    NeedDef {
        seek: 3_000,
        urgent: 6_000,
        critical: 9_000,
        limit: 12_000,
    },
    NeedDef {
        seek: 2_000,
        urgent: 4_000,
        critical: 6_000,
        limit: 8_000,
    },
    NeedDef {
        seek: 4_000,
        urgent: 7_000,
        critical: 9_000,
        limit: 10_000,
    },
];

/// Sleepiness a sleeping citizen loses each tick.
pub const REST_PER_TICK: u16 = 10;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Stage {
    Fine,
    Seek,
    Urgent,
    Critical,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Needs([u16; 3]);

impl Needs {
    /// Start values spread by `n`, so a group does not all get hungry on
    /// the same tick.
    pub(super) fn staggered(n: u32) -> Needs {
        Needs(Need::ALL.map(|need| {
            let spread = [1_237, 733, 2_003][need as usize];
            (n.wrapping_mul(spread) % u32::from(need.def().seek)) as u16
        }))
    }

    pub fn get(self, need: Need) -> u16 {
        self.0[need as usize]
    }

    pub(super) fn set(&mut self, need: Need, value: u16) {
        self.0[need as usize] = value.min(need.def().limit);
    }

    pub fn stage(self, need: Need) -> Stage {
        let (v, d) = (self.get(need), need.def());
        if v >= d.critical {
            Stage::Critical
        } else if v >= d.urgent {
            Stage::Urgent
        } else if v >= d.seek {
            Stage::Seek
        } else {
            Stage::Fine
        }
    }

    /// Ticks until the next stage, or until the limit in the last one.
    pub fn ticks_to_next(self, need: Need) -> u16 {
        let d = need.def();
        let next = match self.stage(need) {
            Stage::Fine => d.seek,
            Stage::Seek => d.urgent,
            Stage::Urgent => d.critical,
            Stage::Critical => d.limit,
        };
        next - self.get(need)
    }

    /// The needs past `seek`, most pressing first.
    pub(super) fn pressing(self) -> impl Iterator<Item = (Need, Stage)> {
        let mut order = Need::ALL.map(|n| (n, self.stage(n)));
        order.sort_by_key(|&(n, stage)| (std::cmp::Reverse(stage), n));
        order.into_iter().filter(|(_, s)| *s >= Stage::Seek)
    }
}

/// A trip to meet a need: to a pile of relief goods, or a spot to sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Errand {
    pub need: Need,
    pub at: Pos,
}

impl World {
    /// Whether the citizen is asleep: on their sleep spot with no steps left.
    pub fn asleep(&self, cid: CitizenId) -> bool {
        self.citizens.get(cid).is_some_and(|c| {
            c.path.is_empty()
                && c.errand
                    .is_some_and(|e| e.need == Need::Sleep && e.at == c.pos)
        })
    }

    /// Puts the citizen to sleep at `at`, tired enough to stay there a while.
    #[doc(hidden)]
    pub fn sleep_for_tests(&mut self, cid: CitizenId, at: Pos) {
        let c = self.citizens.get_mut(cid).expect("live");
        c.needs.set(Need::Sleep, Need::Sleep.def().urgent);
        c.pos = at;
        c.path.clear();
        c.errand = Some(Errand {
            need: Need::Sleep,
            at,
        });
    }

    /// Raises every need by a tick, rests sleepers, puts the exhausted to
    /// sleep and lets the starved and parched die.
    pub(super) fn update_needs(&mut self) {
        let mut dead = Vec::new();
        let mut collapsed = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            // Babies are fed and rested by whoever carries them.
            if self.stage_of(cid) == LifeStage::Baby || self.is_undead(cid) {
                continue;
            }
            let asleep = self.asleep(cid);
            let rest = if asleep && self.in_bed(self.citizens.get(cid).expect("live").pos) {
                super::BED_REST_PER_TICK
            } else {
                REST_PER_TICK
            };
            let c = self.citizens.get_mut(cid).expect("live");
            for need in [Need::Hunger, Need::Thirst] {
                c.needs.set(need, c.needs.get(need).saturating_add(1));
                if c.needs.get(need) >= need.def().limit {
                    dead.push((cid, need));
                }
            }
            if asleep {
                let left = c.needs.get(Need::Sleep).saturating_sub(rest);
                c.needs.set(Need::Sleep, left);
                if left == 0 {
                    c.errand = None;
                    self.events.push(Event::NeedMet {
                        citizen: cid,
                        need: Need::Sleep,
                    });
                }
            } else {
                c.needs.set(Need::Sleep, c.needs.get(Need::Sleep) + 1);
                if c.needs.get(Need::Sleep) >= Need::Sleep.def().limit {
                    collapsed.push(cid);
                }
            }
        }
        for cid in collapsed {
            self.abandon(cid);
            let c = self.citizens.get_mut(cid).expect("live");
            c.errand = Some(Errand {
                need: Need::Sleep,
                at: c.pos,
            });
        }
        dead.dedup_by_key(|(cid, _)| *cid);
        for (cid, need) in dead {
            self.kill(cid, Death::Need(need));
        }
    }

    /// Takes a citizen from the colony. A baby or child is spirited away
    /// by a higher power instead of dying, and no cause is told.
    pub(super) fn kill(&mut self, cid: CitizenId, cause: Death) {
        if cause == Death::Slain {
            self.director_loss();
        }
        let young = self.stage_of(cid) < LifeStage::Adult;
        self.abandon(cid);
        self.shed(cid, |_| false);
        self.leave_squad(cid);
        self.disown(cid);
        self.forget_crafter(cid);
        self.drop_ring(cid);
        self.unpack(cid);
        let citizen = self.citizens.remove(cid).expect("live");
        self.leave_clothes(&citizen);
        if let Some(person) = citizen.person {
            self.mourned.push((cid, person));
            let seeker = self.person_seeks(person);
            // Before the register parts them from their partner.
            self.saw_death(person, cause == Death::Slain);
            self.pass_things_on(person, citizen.pos);
            self.people.die(person, DeathCause::Colony(cause));
            match cause {
                Death::Slain if seeker => self.chronicle(Happened::SoughtDeath {
                    person,
                    against: None,
                }),
                Death::OldAge if seeker => self.chronicle(Happened::DeniedDeath { person }),
                _ => {}
            }
            if !young {
                self.lay_out(cid, person, citizen.pos);
            }
        }
        self.reach_version += 1;
        let at = citizen.pos;
        if !young {
            self.death_blood(at, cause);
        }
        self.events.push(if young {
            Event::CitizenSpiritedAway { citizen: cid, at }
        } else {
            Event::CitizenDied {
                citizen: cid,
                at,
                cause,
            }
        });
        self.note_death();
    }

    /// Sends citizens with a pressing need to meet it. Idle citizens go
    /// once a need is past `seek`, busy ones drop their work past
    /// `urgent`. Nobody leaves work for relief they cannot reach, and
    /// nobody up a tree with a raider or giant near comes down before a
    /// need is critical. A sleepy citizen whose reachable beds are all
    /// taken waits for one until the need is critical. Those the alert holds meet needs inside the
    /// shelter, sleeping where they are without a bed there, and leave it
    /// only for food or drink once the need is urgent.
    pub(super) fn assign_errands(&mut self) {
        let relief_in = |w: &World, m: &[MaterialId]| {
            w.regions_with(|w, mark| {
                for (&p, pile) in &w.piles {
                    if m.contains(&pile.material) && pile.amount > pile.reserved {
                        mark(p);
                    }
                }
                if m.contains(&material::BREW) {
                    for &p in w.item_at.keys().filter(|&&p| w.full_barrel_at(p).is_some()) {
                        mark(p);
                    }
                }
            })
        };
        let food = relief_in(self, Need::Hunger.relief());
        // The best meal on the ground: a hungry citizen walks on to it
        // past a plainer one, and stops looking when they find one.
        let top_meal = self
            .piles
            .values()
            .filter(|p| Need::Hunger.relief().contains(&p.material) && p.amount > p.reserved)
            .map(|p| diet_rank(p.material))
            .min()
            .unwrap_or(0);
        let mut drink = relief_in(self, Need::Thirst.relief());
        self.refresh_water();
        drink.resize(self.water.regions.len(), false);
        for (d, &w) in drink.iter_mut().zip(&self.water.regions) {
            *d |= w;
        }
        let shelter: Option<std::collections::BTreeSet<Pos>> = self
            .alert
            .shelter
            .filter(|_| self.alert.raised)
            .and_then(|b| self.burrows.get(&b))
            .map(|b| b.tiles.clone());
        let in_shelter = |need: Need| {
            shelter
                .as_ref()
                .is_some_and(|tiles| tiles.iter().any(|&p| self.relief_at(need, p)))
        };
        let shelter_has = [in_shelter(Need::Hunger), in_shelter(Need::Thirst)];
        let mut stranded = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            if c.errand.is_some() || c.played {
                continue;
            }
            let (start, busy) = (c.pos, !c.idle());
            // Climbing down beside a foe is how the treed get caught.
            let treed = c.perch.is_some() && (self.raider_near(start) || self.giant_near(start));
            let held = shelter.as_ref().filter(|_| self.alert.held.contains(&cid));
            let kept_in = held.is_some() || c.jail.is_some();
            for (need, stage) in c.needs.pressing() {
                if (busy && stage < self.leaves_post_at(cid)) || (treed && stage < Stage::Critical)
                {
                    continue;
                }
                let m = need.relief();
                if m.is_empty() {
                    if held.is_some_and(|tiles| !tiles.contains(&start)) {
                        continue;
                    }
                    let mut path = Vec::new();
                    let (found, occupied) = self.find_bed(cid, start, &mut path);
                    let at = found.filter(|bed| held.is_none_or(|tiles| tiles.contains(bed)));
                    // A bed that is only busy frees up; the floor is for
                    // when none can be reached, or the need turns critical.
                    if at.is_none() && occupied && held.is_none() && stage < Stage::Critical {
                        continue;
                    }
                    self.abandon(cid);
                    let c = self.citizens.get_mut(cid).expect("live");
                    if at.is_none() {
                        path.clear();
                    }
                    c.path = path;
                    c.errand = Some(Errand {
                        need,
                        at: at.unwrap_or(start),
                    });
                    break;
                }
                let table = if need == Need::Hunger { &food } else { &drink };
                if !self.in_regions(table, start) {
                    if stage >= Stage::Urgent && table.contains(&true) {
                        stranded.push((cid, need, start, !kept_in));
                    }
                    continue;
                }
                let kept = held.filter(|_| stage < Stage::Urgent);
                if kept.is_some() && !shelter_has[need as usize] {
                    continue;
                }
                self.abandon(cid);
                let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                let mut search = std::mem::take(&mut self.search);
                let found = search.best(&self.map, start, &mut path, top_meal, |p| {
                    (kept.is_none_or(|tiles| tiles.contains(&p)) && self.relief_at(need, p))
                        .then(|| (self.relief_rank(need, p), ()))
                });
                self.search = search;
                let c = self.citizens.get_mut(cid).expect("live");
                c.path = path;
                if let Some((at, _)) = found {
                    c.errand = Some(Errand { need, at });
                    break;
                }
            }
        }
        for &(_, need, start, may_dig) in &stranded {
            let table = if need == Need::Hunger { &food } else { &drink };
            if may_dig {
                self.dig_way_out(start, table);
            }
        }
        self.pull_way_out(&stranded, &food, &drink);
        self.cut_off = stranded
            .into_iter()
            .map(|(cid, need, ..)| (cid, need))
            .collect();
    }

    /// Those shut off from food or drink send for a lever they can walk to
    /// that opens a door or hatch onto it: one adult, the one stranded if
    /// nobody there is free.
    fn pull_way_out(
        &mut self,
        stranded: &[(CitizenId, Need, Pos, bool)],
        food: &[bool],
        drink: &[bool],
    ) {
        let from = self.opening_stage();
        for &(cid, need, start, _) in stranded {
            let c = self.citizens.get(cid).expect("live");
            if c.jail.is_some() || c.needs.stage(need) < from {
                continue;
            }
            let Some(region) = self.reach.region(&self.map, start) else {
                continue;
            };
            let table = if need == Need::Hunger { food } else { drink };
            let best = self
                .mechs
                .iter()
                .filter(|&(&p, _)| {
                    self.reach.region(&self.map, p) == Some(region)
                        && self.lever_leads_to(p, region, table)
                })
                .map(|(&p, m)| (m.puller().is_none(), distance(p, start), p))
                .min();
            let Some((true, _, lever)) = best else {
                continue;
            };
            self.queue_pull(lever);
            self.assign_pulls();
            let spot = self.pull_spot(lever);
            if self.mechs.get(&lever).is_some_and(|m| m.puller().is_none())
                && self.stage_of(cid) == LifeStage::Adult
                && self.may_work(cid, spot)
            {
                self.abandon(cid);
                self.assign_pulls();
            }
        }
    }

    /// Whether `p` holds food (for hunger) or drink (for thirst) free to take.
    pub(super) fn relief_at(&self, need: Need, p: Pos) -> bool {
        let m = need.relief();
        let pile = self
            .piles
            .get(&p)
            .is_some_and(|pile| m.contains(&pile.material) && pile.amount > pile.reserved);
        let thirst = need == Need::Thirst
            && (water::can_drink_at(
                &self.map,
                &self.furniture,
                &self.fluid.cisterns,
                self.water.wells,
                p,
            ) || items::full_barrel_in(&self.items, &self.item_at, p).is_some());
        pile || thirst
    }

    /// How much a citizen would rather eat what lies on `p`: 0 for the
    /// best meal, up to [`diet_rank`] of a plain one. Drink has no rank.
    fn relief_rank(&self, need: Need, p: Pos) -> u8 {
        match self.piles.get(&p) {
            Some(pile) if need == Need::Hunger => diet_rank(pile.material),
            _ => 0,
        }
    }

    /// Eats or drinks for a citizen who has reached the end of an errand.
    /// Sleepers are handled by [`World::update_needs`].
    pub(super) fn work_errand(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let (at, errand) = (c.pos, c.errand.expect("called for errands"));
        if errand.need == Need::Hunger && self.eat_at_seat(cid) {
            return;
        }
        let m = errand.need.relief();
        if m.is_empty() {
            if at != errand.at {
                self.citizens.get_mut(cid).expect("live").errand = None;
            }
            return;
        }
        let drinks = errand.need == Need::Thirst && self.drinks_at(at);
        let barrel = if errand.need == Need::Thirst {
            self.full_barrel_at(at)
        } else {
            None
        };
        let c = self.citizens.get_mut(cid).expect("live");
        c.errand = None;
        if at != errand.at {
            return;
        }
        if drinks {
            c.needs.set(Need::Thirst, 0);
            if let Some(cistern) = self.drink_cistern(at) {
                self.draw_cistern(cistern);
            }
            self.relish(cid, material::WATER);
            self.events.push(Event::NeedMet {
                citizen: cid,
                need: Need::Thirst,
            });
            return;
        }
        let Some(pile) = self
            .piles
            .get_mut(&at)
            .filter(|p| m.contains(&p.material) && p.amount > p.reserved)
        else {
            if let Some(barrel) = barrel {
                self.items.get_mut(barrel).expect("live").brew -= 1;
                c.needs.set(Need::Thirst, 0);
                self.relish(cid, material::BREW);
                self.log_use(Need::Thirst);
                self.goods_version += 1;
                self.events.push(Event::NeedMet {
                    citizen: cid,
                    need: Need::Thirst,
                });
            }
            return;
        };
        pile.amount -= 1;
        let eaten = pile.material;
        self.prune(at);
        self.goods_version += 1;
        let played = self.citizens.get(cid).expect("live").played;
        if errand.need == Need::Hunger && !played && self.sit_to_eat(cid, eaten) {
            return;
        }
        self.had(cid, errand.need, eaten);
    }

    /// What one unit of `m`, had standing, does for `need`.
    pub(super) fn had(&mut self, cid: CitizenId, need: Need, m: MaterialId) {
        let standing = need == Need::Hunger && self.seat_count() > 0;
        let now = self.tick;
        let c = self.citizens.get_mut(cid).expect("live");
        if standing {
            c.feelings.think(super::mood::ThoughtKind::AteStanding, now);
        }
        // Poor food does not make the full hungry.
        let left = need.left_after(m).min(c.needs.get(need));
        c.needs.set(need, left);
        self.relish(cid, m);
        self.log_use(need);
        self.events.push(Event::NeedMet { citizen: cid, need });
    }

    /// Notes that a citizen had something they like.
    pub(super) fn relish(&mut self, cid: CitizenId, material: MaterialId) {
        let tier = material::meal_tier(material);
        if tier > 1 {
            let now = self.tick;
            if let Some(c) = self.citizens.get_mut(cid) {
                c.feelings.set_meal(tier, now);
            }
        }
        if self
            .citizens
            .get(cid)
            .is_some_and(|c| c.mind.likes_good(material))
        {
            self.events.push(Event::Relished {
                citizen: cid,
                material,
            });
        }
    }

    /// A barrel with brew in it lying free on `p`.
    pub(super) fn full_barrel_at(&self, p: Pos) -> Option<ItemId> {
        items::full_barrel_in(&self.items, &self.item_at, p)
    }

    /// Food and drink units on the ground and in stockpiles. Brew in
    /// barrels counts.
    pub fn stock(&self, m: MaterialId) -> u32 {
        let in_barrels: u32 = if m == material::BREW {
            let used = self.items_in_use();
            self.items
                .iter()
                .filter(|(id, _)| !used.contains(id))
                .map(|(_, i)| u32::from(i.brew))
                .sum()
        } else {
            0
        };
        in_barrels
            + self
                .piles
                .values()
                .filter(|p| material::matches(m, p.material))
                .map(|p| u32::from(p.amount))
                .sum::<u32>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{Z, cellar, citizen, folk, hall};
    use crate::{Area, Command, ItemKind, Shape, Tile};

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn errand_of(w: &World, cid: CitizenId) -> Option<Errand> {
        w.citizens.get(cid).expect("live").errand
    }

    fn pressed(w: &mut World, cid: CitizenId, need: Need) {
        let seek = need.def().seek;
        w.citizens
            .get_mut(cid)
            .expect("live")
            .needs
            .set(need, seek + 1);
    }

    #[test]
    fn only_those_who_like_a_good_relish_it() {
        let mut w = hall();
        let ids = folk(&mut w, 30);
        let goods = [
            material::BREW,
            material::PEARS,
            material::MEAT,
            material::WATER,
        ];
        let mut likers = 0;
        for &(cid, _) in &ids {
            for m in goods {
                let before = w.events().len();
                w.relish(cid, m);
                let liked = w.citizens.get(cid).expect("live").mind.likes_good(m);
                let told = w.events()[before..]
                    .iter()
                    .filter(|e| matches!(e, Event::Relished { citizen, material } if *citizen == cid && *material == m))
                    .count();
                assert_eq!(told, usize::from(liked));
                likers += told;
            }
        }
        assert!(likers > 0);
    }

    #[test]
    fn the_hungry_go_to_food_not_to_water() {
        let mut w = hall();
        w.map
            .set(at(3, 1), Tile::new(material::WATER, Shape::Liquid));
        let c = citizen(&mut w, 2, 1);
        w.add_goods(at(30, 10), material::FOOD, 2);
        pressed(&mut w, c, Need::Hunger);
        w.assign_errands();
        assert_eq!(
            errand_of(&w, c),
            Some(Errand {
                need: Need::Hunger,
                at: at(30, 10)
            })
        );
    }

    #[test]
    fn the_thirsty_go_to_drink_water_or_a_full_barrel() {
        let mut w = hall();
        let c = citizen(&mut w, 2, 1);
        w.add_goods(at(30, 10), material::DRINK, 2);
        pressed(&mut w, c, Need::Thirst);
        w.assign_errands();
        assert_eq!(
            errand_of(&w, c),
            Some(Errand {
                need: Need::Thirst,
                at: at(30, 10)
            })
        );

        let mut w = hall();
        let c = citizen(&mut w, 2, 1);
        let barrel = w.make_item(at(30, 10), ItemKind::Barrel, material::WOOD, 0, None);
        w.items.get_mut(barrel).expect("live").brew = 3;
        pressed(&mut w, c, Need::Thirst);
        w.assign_errands();
        assert_eq!(
            errand_of(&w, c),
            Some(Errand {
                need: Need::Thirst,
                at: at(30, 10)
            })
        );

        let mut w = hall();
        w.map
            .set(at(3, 1), Tile::new(material::WATER, Shape::Liquid));
        let c = citizen(&mut w, 2, 1);
        pressed(&mut w, c, Need::Thirst);
        w.assign_errands();
        assert_eq!(
            errand_of(&w, c),
            Some(Errand {
                need: Need::Thirst,
                at: at(2, 1)
            })
        );
    }

    /// A citizen walled in with drink in stock elsewhere is not left to die
    /// of thirst: either they get a way out (a dig job) or an errand.
    #[test]
    fn a_walled_in_thirsty_citizen_is_not_left_to_die() {
        let mut w = hall();
        w.add_goods(at(30, 10), material::DRINK, 20);
        let c = citizen(&mut w, 5, 5);
        for y in 4..=6 {
            for x in 4..=6 {
                if (x, y) != (5, 5) {
                    w.map.set(
                        at(x, y),
                        Tile::new(material::STONE, Shape::Wall).with_revealed(true),
                    );
                }
            }
        }
        w.reach.rebuild(&w.map);
        pressed(&mut w, c, Need::Thirst);
        w.citizens
            .get_mut(c)
            .expect("live")
            .needs
            .set(Need::Thirst, Need::Thirst.def().critical);
        for _ in 0..200 {
            w.step();
        }
        let way_out = errand_of(&w, c).is_some()
            || w.jobs.iter().any(|(_, j)| j.is_open())
            || w.citizens.get(c).is_some_and(|c| c.job.is_some());
        assert!(way_out, "idle, sealed in, drink 25 tiles away, no way out");
    }

    fn sealed_in(drink_at: Pos) -> (World, CitizenId) {
        let mut w = hall();
        w.add_goods(drink_at, material::DRINK, 20);
        let c = citizen(&mut w, 5, 5);
        for y in 4..=6 {
            for x in 4..=6 {
                if (x, y) != (5, 5) {
                    w.map.set(
                        at(x, y),
                        Tile::new(material::STONE, Shape::Wall).with_revealed(true),
                    );
                }
            }
        }
        w.reach.rebuild(&w.map);
        let urgent = Need::Thirst.def().urgent;
        w.citizens
            .get_mut(c)
            .expect("live")
            .needs
            .set(Need::Thirst, urgent);
        (w, c)
    }

    #[test]
    fn a_walled_in_citizen_digs_out_and_drinks() {
        let (mut w, c) = sealed_in(at(30, 10));
        citizen(&mut w, 10, 8);
        w.submit(crate::Command::AddItem {
            at: at(10, 5),
            kind: ItemKind::Pick,
            material: material::STONE,
        });
        let mut drank = false;
        for _ in 0..2000 {
            w.step();
            drank |= w
                .citizens
                .get(c)
                .is_some_and(|c| c.needs.get(Need::Thirst) < Need::Thirst.def().seek);
        }
        assert!(w.citizens.get(c).is_some(), "died of thirst");
        assert!(drank, "never drank");
    }

    #[test]
    fn a_cut_off_citizen_is_reported_and_advised_on() {
        let (mut w, c) = sealed_in(at(30, 10));
        w.assign_errands();
        assert_eq!(w.needs_report().cut_off, vec![(c, Need::Thirst)]);
        w.submit(crate::Command::SetAutoLevel {
            part: crate::AutoPart::Machines,
            level: 1,
        });
        let day = crate::DAY_TICKS;
        while w.tick() < 2 * day {
            w.step();
            if w.auto_advice()
                .iter()
                .any(|a| a.label.contains("cut off from drink"))
            {
                return;
            }
        }
        panic!("no advice: {:?}", w.auto_advice());
    }

    #[test]
    fn a_held_citizen_is_not_dug_out_of_a_sealed_shelter() {
        let (mut w, c) = sealed_in(at(30, 10));
        w.submit(crate::Command::AddBurrow);
        w.apply_pending();
        let burrow = *w.burrows.keys().next().expect("added");
        w.submit(crate::Command::PaintBurrow {
            burrow,
            area: crate::Area::single(at(5, 5)),
            on: true,
        });
        w.apply_pending();
        w.raise_alert(burrow, false);
        assert!(w.alert.held.contains(&c));
        w.assign_errands();
        assert_eq!(w.needs_report().cut_off, vec![(c, Need::Thirst)]);
        assert!(w.job_at.is_empty(), "the seal was dug through");
    }

    #[test]
    fn a_prisoner_is_not_dug_out_of_a_walled_cell() {
        let (mut w, c) = sealed_in(at(30, 10));
        w.citizens.get_mut(c).expect("live").jail = Some(crate::world::Jail {
            cell: at(5, 5),
            until: u64::MAX,
            crime: 0,
        });
        w.assign_errands();
        assert_eq!(w.needs_report().cut_off, vec![(c, Need::Thirst)]);
        assert!(w.job_at.is_empty(), "the cell wall was dug through");
    }

    #[test]
    fn nobody_is_cut_off_from_relief_that_is_not_there() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        w.map.set(at(6, 5), Tile::new(material::STONE, Shape::Wall));
        w.citizens
            .get_mut(c)
            .expect("live")
            .needs
            .set(Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert!(w.needs_report().cut_off.is_empty());
    }

    #[test]
    fn the_way_out_is_queued_once() {
        let (mut w, _) = sealed_in(at(30, 10));
        w.assign_errands();
        let queued = w.jobs.iter().count();
        assert!(queued > 0);
        w.assign_errands();
        assert_eq!(w.jobs.iter().count(), queued);
    }

    #[test]
    fn no_errand_for_relief_that_is_not_there() {
        let mut w = hall();
        w.map
            .set(at(3, 1), Tile::new(material::WATER, Shape::Liquid));
        let c = citizen(&mut w, 2, 1);
        pressed(&mut w, c, Need::Hunger);
        w.assign_errands();
        assert_eq!(errand_of(&w, c), None);
    }

    #[test]
    fn drinking_from_a_barrel_uses_a_swallow_and_stirs_the_goods_version() {
        let mut w = hall();
        let c = citizen(&mut w, 30, 10);
        let barrel = w.make_item(at(30, 10), ItemKind::Barrel, material::WOOD, 0, None);
        w.items.get_mut(barrel).expect("live").brew = 3;
        pressed(&mut w, c, Need::Thirst);
        w.citizens.get_mut(c).expect("live").errand = Some(Errand {
            need: Need::Thirst,
            at: at(30, 10),
        });
        let version = w.goods_version;
        w.work_errand(c);
        assert_eq!(w.items.get(barrel).expect("live").brew, 2);
        assert_eq!(w.citizens.get(c).expect("live").needs.get(Need::Thirst), 0);
        assert_eq!(w.goods_version, version + 1);
        assert!(errand_of(&w, c).is_none());
    }

    #[test]
    fn eating_uses_a_unit_and_sets_what_is_left() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        w.add_goods(at(5, 5), material::PEARS, 2);
        pressed(&mut w, c, Need::Hunger);
        w.citizens.get_mut(c).expect("live").errand = Some(Errand {
            need: Need::Hunger,
            at: at(5, 5),
        });
        let version = w.goods_version;
        w.work_errand(c);
        assert_eq!(w.piles[&at(5, 5)].amount, 1);
        assert_eq!(
            w.citizens.get(c).expect("live").needs.get(Need::Hunger),
            Need::Hunger.left_after(material::PEARS)
        );
        assert_eq!(w.goods_version, version + 1);
    }

    #[test]
    fn a_citizen_up_a_tree_stays_up_for_a_need_while_a_dire_wolf_is_near() {
        let treed = |wolf: bool| {
            let mut w = crate::world::fight::tests::scene(1, 0);
            let cid = w.citizens.iter().next().expect("someone").0;
            let c = w.citizens.get_mut(cid).unwrap();
            c.perch = Some(super::super::Perch {
                height: super::super::TREE_TOP,
                down: false,
            });
            c.needs.set(Need::Sleep, Need::Sleep.def().urgent);
            let at = c.pos;
            if wolf {
                w.spawn_animal(at.offset(3, 0, 0), crate::Species::DireWolf, false);
            }
            w.assign_errands();
            let c = w.citizens.get(cid).unwrap();
            (c.errand.is_some(), c.perch.is_some())
        };
        assert_eq!(
            treed(false),
            (true, false),
            "with no wolf about they climb down and go"
        );
        assert_eq!(treed(true), (false, true), "they wait it out");
    }

    fn sheltered_at(w: &mut World, cid: CitizenId) {
        w.submit(crate::Command::AddBurrow);
        w.apply_pending();
        let burrow = *w.burrows.keys().next().expect("added");
        w.submit(crate::Command::PaintBurrow {
            burrow,
            area: crate::Area::new(at(1, 1), at(4, 2)),
            on: true,
        });
        w.apply_pending();
        w.raise_alert(burrow, false);
        assert!(w.sheltered(cid), "the alert holds them");
    }

    #[test]
    fn a_held_citizen_eats_what_the_shelter_has_and_not_the_store_outside() {
        let mut w = hall();
        let c = citizen(&mut w, 2, 1);
        sheltered_at(&mut w, c);
        w.add_goods(at(30, 10), material::FOOD, 2);
        pressed(&mut w, c, Need::Hunger);
        w.assign_errands();
        assert_eq!(errand_of(&w, c), None, "the food is outside");
        w.add_goods(at(4, 1), material::FOOD, 2);
        w.assign_errands();
        assert_eq!(
            errand_of(&w, c),
            Some(Errand {
                need: Need::Hunger,
                at: at(4, 1)
            })
        );
    }

    #[test]
    fn a_held_citizen_starving_leaves_the_shelter_for_food() {
        let mut w = hall();
        let c = citizen(&mut w, 2, 1);
        sheltered_at(&mut w, c);
        w.add_goods(at(30, 10), material::FOOD, 2);
        let critical = Need::Hunger.def().critical;
        w.citizens
            .get_mut(c)
            .expect("live")
            .needs
            .set(Need::Hunger, critical + 1);
        w.assign_errands();
        assert!(errand_of(&w, c).is_some());
    }

    fn bedroom_at(w: &mut World, bed: Pos, owner: Option<CitizenId>) {
        let kind = if owner.is_some() {
            crate::ZoneKind::Bedroom
        } else {
            crate::ZoneKind::Dormitory
        };
        w.submit(crate::Command::SetZone {
            area: crate::Area::single(bed),
            zone: Some(kind),
        });
        w.submit(crate::Command::PlaceFurniture {
            area: crate::Area::single(bed),
            furniture: crate::Furniture::Bed,
        });
        w.apply_pending();
        if let Some(c) = owner {
            let (zone, _) = w.zone_at(bed).expect("zone");
            w.submit(crate::Command::AssignBedroom {
                zone,
                citizen: Some(c),
            });
            w.apply_pending();
        }
    }

    fn sleeper_spot(w: &mut World, cid: CitizenId, ticks: u64) -> Option<Pos> {
        for _ in 0..ticks {
            w.step();
            if w.asleep(cid) {
                return Some(w.citizens.get(cid).expect("live").pos);
            }
        }
        None
    }

    #[test]
    fn a_sleepy_citizen_walks_to_their_own_bed_and_sleeps_there() {
        let mut w = hall();
        let c = citizen(&mut w, 30, 8);
        bedroom_at(&mut w, at(2, 2), Some(c));
        pressed(&mut w, c, Need::Sleep);
        let spot = sleeper_spot(&mut w, c, 400);
        assert_eq!(spot, Some(at(2, 2)));
        assert!(w.in_bed(at(2, 2)));
    }

    #[test]
    fn a_busy_citizen_with_a_bedroom_sleeps_in_the_bed_not_on_the_way() {
        let mut w = hall();
        let c = citizen(&mut w, 30, 8);
        bedroom_at(&mut w, at(2, 2), Some(c));
        w.submit(crate::Command::AddItem {
            at: at(30, 8),
            kind: ItemKind::Pick,
            material: material::STONE,
        });
        w.map
            .set(at(34, 8), Tile::new(material::STONE, Shape::Wall));
        w.reach.rebuild(&w.map);
        w.submit(crate::Command::Designate {
            area: crate::Area::single(at(34, 8)),
            order: crate::DigOrder::new(crate::DigKind::Floor),
        });
        for _ in 0..30 {
            w.step();
        }
        assert!(!w.citizens.get(c).unwrap().idle(), "busy");
        let urgent = Need::Sleep.def().urgent;
        w.citizens
            .get_mut(c)
            .unwrap()
            .needs
            .set(Need::Sleep, urgent + 1);
        let mut on_floor = false;
        for _ in 0..600 {
            w.step();
            on_floor |= w.asleep(c) && !w.in_bed(w.citizens.get(c).unwrap().pos);
            if w.asleep(c) {
                break;
            }
        }
        assert!(!on_floor);
        assert_eq!(w.citizens.get(c).unwrap().pos, at(2, 2));
        assert!(w.asleep(c));
    }

    #[test]
    fn with_no_beds_a_sleepy_citizen_sleeps_where_they_stand() {
        let mut w = hall();
        let c = citizen(&mut w, 30, 8);
        pressed(&mut w, c, Need::Sleep);
        assert_eq!(sleeper_spot(&mut w, c, 100), Some(at(30, 8)));
    }

    #[test]
    fn a_taken_bed_is_waited_for_until_the_need_is_critical() {
        let mut w = hall();
        let (a, b) = (citizen(&mut w, 2, 2), citizen(&mut w, 30, 8));
        bedroom_at(&mut w, at(2, 2), None);
        pressed(&mut w, a, Need::Sleep);
        assert_eq!(sleeper_spot(&mut w, a, 100), Some(at(2, 2)));
        pressed(&mut w, b, Need::Sleep);
        for _ in 0..100 {
            w.citizens.get_mut(a).unwrap().needs.set(Need::Sleep, 5_000);
            w.step();
        }
        assert_eq!(errand_of(&w, b), None);
        assert!(w.asleep(a));
        let urgent = Need::Sleep.def().urgent;
        w.citizens
            .get_mut(b)
            .unwrap()
            .needs
            .set(Need::Sleep, urgent);
        for _ in 0..100 {
            w.citizens.get_mut(a).unwrap().needs.set(Need::Sleep, 5_000);
            w.step();
        }
        assert_eq!(errand_of(&w, b), None);
        let critical = Need::Sleep.def().critical;
        w.citizens
            .get_mut(b)
            .unwrap()
            .needs
            .set(Need::Sleep, critical);
        let spot = sleeper_spot(&mut w, b, 100);
        assert!(spot.is_some_and(|p| !w.in_bed(p)));
    }

    #[test]
    fn the_better_the_meal_the_better_the_rank() {
        let ranks: Vec<_> = material::MEALS.iter().map(|&m| diet_rank(m)).collect();
        assert_eq!(ranks, [3, 2, 1, 0]);
        for m in [
            material::SUNROOT,
            material::MEAT,
            material::CURED,
            material::FOOD,
        ] {
            assert_eq!(diet_rank(m), 3, "plain food ranks with a basic meal");
        }
        for m in material::MEALS {
            assert!(EDIBLE.contains(&m), "{m}");
            assert_eq!(Need::Hunger.left_after(m), 0, "{m}");
        }
    }

    const INSIDE: Pos = Pos::new(1, 3, Z);
    const OUTSIDE: Pos = Pos::new(1, 3, Z + 1);

    fn shut_in(lever: Pos) -> (World, Pos, CitizenId) {
        let (mut w, hatch) = cellar(lever);
        let c = idler(&mut w, 3, 3);
        w.pull_lever(lever);
        assert!(w.barred(hatch));
        (w, hatch, c)
    }

    /// A citizen on the lower floor who does no work, so nobody digs out.
    fn idler(w: &mut World, x: i32, y: i32) -> CitizenId {
        let c = citizen(w, x, y);
        w.citizens.get_mut(c).expect("live").labors = crate::Labors::NONE;
        c
    }

    fn parched(w: &mut World, c: CitizenId, need: Need, stage_from: u16) {
        w.citizens
            .get_mut(c)
            .expect("live")
            .needs
            .set(need, stage_from + 1);
    }

    fn pulling(w: &World, c: CitizenId) -> Option<Pos> {
        w.citizens.get(c).expect("live").pull
    }

    #[test]
    fn the_shut_in_get_out_by_the_lever_inside_when_thirsty_or_hungry() {
        for need in [Need::Thirst, Need::Hunger] {
            let (mut w, hatch, c) = shut_in(INSIDE);
            parched(&mut w, c, need, need.def().urgent);
            for _ in 0..600 {
                w.step();
                w.check_invariants().unwrap();
            }
            assert!(!w.barred(hatch), "{need:?}: still shut in");
            let left = w.citizens.get(c).expect("alive").needs.get(need);
            assert!(left < need.def().seek, "{need:?}: not met");
        }
    }

    #[test]
    fn a_lever_outside_keeps_them_locked_in() {
        let (mut w, hatch, c) = shut_in(OUTSIDE);
        parched(&mut w, c, Need::Thirst, Need::Thirst.def().urgent);
        for _ in 0..600 {
            w.step();
        }
        assert!(w.barred(hatch));
        assert_eq!(pulling(&w, c), None);
    }

    #[test]
    fn a_shut_hatch_stays_shut_while_those_inside_have_food_and_drink() {
        let (mut w, hatch, c) = shut_in(INSIDE);
        w.add_goods(Pos::new(2, 2, Z), material::DRINK, 20);
        w.add_goods(Pos::new(3, 2, Z), material::FOOD, 20);
        parched(&mut w, c, Need::Thirst, Need::Thirst.def().critical);
        parched(&mut w, c, Need::Hunger, Need::Hunger.def().critical);
        for _ in 0..600 {
            w.step();
            assert!(w.barred(hatch));
        }
    }

    #[test]
    fn a_lever_is_only_pulled_from_urgent_need_and_critical_with_a_great_monster_about() {
        let def = Need::Thirst.def();
        for (beast, at, pulled) in [
            (false, def.seek, false),
            (false, def.urgent, true),
            (true, def.urgent, false),
            (true, def.critical, true),
        ] {
            let (mut w, _, c) = shut_in(INSIDE);
            if beast {
                w.place_beast(Pos::new(1, 1, Z + 1));
            }
            parched(&mut w, c, Need::Thirst, at);
            w.assign_errands();
            assert_eq!(pulling(&w, c), pulled.then_some(INSIDE), "{beast} {at}");
        }
    }

    #[test]
    fn a_busy_citizen_drops_their_work_to_pull_and_an_idle_one_goes_instead() {
        for spare in [false, true] {
            let (mut w, _, c) = shut_in(INSIDE);
            w.citizens.get_mut(c).expect("live").labors = crate::Labors::ALL;
            w.submit(Command::Designate {
                area: Area::single(Pos::new(8, 0, Z)),
                order: crate::DigOrder::new(crate::DigKind::Floor),
            });
            w.apply_pending();
            let job = w.job_at[&Pos::new(8, 0, Z)];
            w.jobs.get_mut(job).expect("live").worker = Some(c);
            w.citizens.get_mut(c).expect("live").job = Some(job);
            let other = spare.then(|| idler(&mut w, 4, 3));
            parched(&mut w, c, Need::Thirst, Need::Thirst.def().urgent);
            w.assign_errands();
            let puller = other.unwrap_or(c);
            assert_eq!(pulling(&w, puller), Some(INSIDE), "{spare}");
            assert_eq!(w.citizens.get(c).expect("live").job.is_some(), spare);
        }
    }

    #[test]
    fn one_person_goes_for_a_pocket_of_the_thirsty() {
        let (mut w, _, c) = shut_in(INSIDE);
        let d = idler(&mut w, 4, 3);
        for id in [c, d] {
            parched(&mut w, id, Need::Thirst, Need::Thirst.def().urgent);
        }
        w.assign_errands();
        w.assign_errands();
        let pulls = [c, d]
            .iter()
            .filter(|&&id| pulling(&w, id).is_some())
            .count();
        assert_eq!(pulls, 1);
    }

    #[test]
    fn no_one_is_sent_to_the_lever_for_a_prisoners_thirst() {
        let (mut w, _, c) = shut_in(INSIDE);
        w.citizens.get_mut(c).expect("live").jail = Some(crate::world::Jail {
            cell: Pos::new(3, 3, Z),
            until: u64::MAX,
            crime: 0,
        });
        let d = idler(&mut w, 4, 3);
        parched(&mut w, c, Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert_eq!(pulling(&w, d), None);
    }

    #[test]
    fn a_lever_already_being_pulled_takes_no_one_else_off_their_work() {
        let (mut w, _, c) = shut_in(INSIDE);
        w.citizens.get_mut(c).expect("live").labors = crate::Labors::ALL;
        w.submit(Command::Designate {
            area: Area::single(Pos::new(8, 0, Z)),
            order: crate::DigOrder::new(crate::DigKind::Floor),
        });
        w.apply_pending();
        let job = w.job_at[&Pos::new(8, 0, Z)];
        w.jobs.get_mut(job).expect("live").worker = Some(c);
        w.citizens.get_mut(c).expect("live").job = Some(job);
        let d = idler(&mut w, 4, 3);
        w.queue_pull(INSIDE);
        w.assign_pulls();
        assert_eq!(pulling(&w, d), Some(INSIDE));
        parched(&mut w, c, Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert!(w.citizens.get(c).expect("live").job.is_some());
    }

    #[test]
    fn a_jailed_citizen_or_a_child_never_goes_to_the_lever() {
        let (mut w, _, c) = shut_in(INSIDE);
        w.citizens.get_mut(c).expect("live").jail = Some(crate::world::Jail {
            cell: Pos::new(3, 3, Z),
            until: u64::MAX,
            crime: 0,
        });
        parched(&mut w, c, Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert_eq!(pulling(&w, c), None, "jailed");

        let (mut w, _) = cellar(INSIDE);
        w.set_people(crate::Register::lineage(3, 6));
        let reg = w.people();
        let person = reg
            .living()
            .into_iter()
            .find(|&p| reg.get(p).stage(reg.year) == LifeStage::Child)
            .expect("a child");
        let child = w.add_citizen(Pos::new(3, 3, Z), Some(person));
        w.pull_lever(INSIDE);
        parched(&mut w, child, Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert_eq!(pulling(&w, child), None, "a child");
        let grown = idler(&mut w, 4, 3);
        w.assign_errands();
        assert_eq!(pulling(&w, grown), Some(INSIDE), "an adult goes for them");
    }

    #[test]
    fn a_lever_that_opens_onto_nothing_wanted_is_left_alone() {
        let (mut w, hatch, c) = shut_in(OUTSIDE);
        let (door, closet, lever) = (Pos::new(8, 2, Z), Pos::new(9, 2, Z), Pos::new(2, 2, Z));
        for p in [door, closet] {
            w.map.set(p, Tile::new(material::STONE, Shape::Floor));
        }
        w.map.reveal_from([closet]);
        w.reach.rebuild(&w.map);
        for (p, kind) in [
            (door, crate::MechKind::Door),
            (lever, crate::MechKind::Lever),
        ] {
            w.submit(Command::PlaceMechanism {
                area: Area::single(p),
                kind,
            });
        }
        w.submit(Command::LinkSignal {
            source: lever,
            target: door,
            on: true,
        });
        w.apply_pending();
        w.pull_lever(lever);
        assert!(w.barred(door) && w.barred(hatch) && w.lever_opens_barrier(lever));
        parched(&mut w, c, Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert_eq!(pulling(&w, c), None);
        w.add_goods(closet, material::DRINK, 5);
        w.assign_errands();
        assert_eq!(pulling(&w, c), Some(lever), "drink behind the door");
    }
}
