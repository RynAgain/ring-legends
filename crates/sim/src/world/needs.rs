//! Hunger, thirst and sleep.
//!
//! Each need rises by one a tick through four stages. Past `seek` an idle
//! citizen goes to meet it, past `urgent` they drop their work for it when
//! relief can be reached, and at `limit` hunger and thirst kill while
//! sleepiness makes them sleep where they stand. Citizens sleep on the
//! spot until beds exist.

use super::{CitizenId, ItemId, World, items, water};
use crate::{Death, Event, Gone, LifeStage, MaterialId, Pos, material};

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
            material::MEAT | material::SUNROOT | material::DIMCAP => 1_500,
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
    material::FOOD,
    material::CURED,
    material::MEAT,
    material::SUNROOT,
    material::DIMCAP,
    material::BERRIES,
    material::APPLES,
    material::PEARS,
];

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
    fn pressing(self) -> impl Iterator<Item = (Need, Stage)> {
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
            if self.stage_of(cid) == LifeStage::Baby {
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
        let citizen = self.citizens.remove(cid).expect("live");
        if let Some(person) = citizen.person {
            self.mourned.push((cid, person));
            self.people.end(person, Gone::Died);
            if !young {
                self.bury(cid, person, citizen.pos);
            }
        }
        self.reach_version += 1;
        let at = citizen.pos;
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
    /// `urgent`. Nobody leaves work for relief they cannot reach.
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
        let mut drink = relief_in(self, Need::Thirst.relief());
        self.refresh_water();
        drink.resize(self.water.regions.len(), false);
        for (d, &w) in drink.iter_mut().zip(&self.water.regions) {
            *d |= w;
        }
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            if c.errand.is_some() {
                continue;
            }
            let (start, busy) = (c.pos, !c.idle());
            for (need, stage) in c.needs.pressing() {
                if busy && stage < Stage::Urgent {
                    continue;
                }
                let m = need.relief();
                if m.is_empty() {
                    self.abandon(cid);
                    let mut path =
                        std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                    let at = self.find_bed(cid, start, &mut path);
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
                    continue;
                }
                self.abandon(cid);
                let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                let (piles, furniture, wells) = (&self.piles, &self.furniture, self.water.wells);
                let cisterns = &self.fluid.cisterns;
                let (items, item_at) = (&self.items, &self.item_at);
                let found = self.search.best(&self.map, start, &mut path, 0, |p| {
                    let pile = piles.get(&p).is_some_and(|pile| {
                        m.contains(&pile.material) && pile.amount > pile.reserved
                    });
                    let water = need == Need::Thirst
                        && water::can_drink_at(&self.map, furniture, cisterns, wells, p);
                    let barrel =
                        need == Need::Thirst && items::full_barrel_in(items, item_at, p).is_some();
                    (pile || water || barrel).then_some((0, ()))
                });
                let c = self.citizens.get_mut(cid).expect("live");
                c.path = path;
                if let Some((at, _)) = found {
                    c.errand = Some(Errand { need, at });
                    break;
                }
            }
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
        if errand.need == Need::Hunger && self.sit_to_eat(cid, eaten) {
            return;
        }
        if errand.need == Need::Hunger && self.seat_count() > 0 {
            let now = self.tick;
            let c = self.citizens.get_mut(cid).expect("live");
            c.feelings.think(super::mood::ThoughtKind::AteStanding, now);
        }
        let c = self.citizens.get_mut(cid).expect("live");
        c.needs.set(errand.need, errand.need.left_after(eaten));
        self.relish(cid, eaten);
        self.log_use(errand.need);
        self.events.push(Event::NeedMet {
            citizen: cid,
            need: errand.need,
        });
    }

    /// Notes that a citizen had something they like.
    pub(super) fn relish(&mut self, cid: CitizenId, material: MaterialId) {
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
                .filter(|p| p.material == m)
                .map(|p| u32::from(p.amount))
                .sum::<u32>()
    }
}
