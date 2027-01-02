//! What a citizen has of their own: a few small things, and a chest and a
//! wardrobe in the bedroom they sleep in.
//!
//! Things are kept by person, not as goods on a tile, so no hauler,
//! trader or count of the stores ever sees them. Where they lie follows
//! from the rooms: in the owner's chest when there is one, else on the
//! owner. A chest that goes, or a room given to someone else, moves
//! nothing that could be lost or counted twice.

use super::wealth::unit_value;
use super::{CitizenId, Furniture, ThoughtKind, World, ZoneId};
use crate::{Allegiance, MaterialId, PersonId, Pos, Rng, material as m};

const KEEPSAKE_SALT: u64 = 0x5be0_cd19_137e_2179;
const TAKE_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;

/// Small things one citizen owns at most.
const MOST_THINGS: usize = 3;
/// One keepsake in so many is a coin of the owner's realm.
const COIN_ODDS: i32 = 4;
/// One keepsake in so many is a beast carving.
const BEAST_ODDS: i32 = 12;
/// Chance that someone with a chest and room in it takes a small thing on
/// waking: about one a season.
const TAKE_CHANCE: f32 = 0.08;
/// What must stay in the stores of a small thing when one is taken.
const CARVINGS_LEFT: u32 = 3;
const COINS_LEFT: u32 = 20;

/// Whether a citizen could have `m` for their own.
fn is_small_thing(material: MaterialId) -> bool {
    matches!(material, m::BONE_CARVING | m::BEAST_CARVING) || m::is_coins(material)
}

impl World {
    /// The small things `cid` owns.
    pub fn things_of(&self, cid: CitizenId) -> &[MaterialId] {
        let person = self.citizens.get(cid).and_then(|c| c.person);
        person
            .and_then(|p| self.belongings.get(&p))
            .map_or(&[], Vec::as_slice)
    }

    #[doc(hidden)]
    pub fn own_for_tests(&mut self, cid: CitizenId, things: &[MaterialId]) {
        if let Some(person) = self.citizens.get(cid).and_then(|c| c.person) {
            self.belongings.insert(person, things.to_vec());
        }
    }

    /// Those who sleep in a bedroom, the owner first.
    fn sleepers(&self, room: ZoneId) -> Vec<CitizenId> {
        let z = self.zones.get(room).expect("live");
        z.owner
            .into_iter()
            .chain(z.shared.iter().copied())
            .filter(|&c| self.citizens.get(c).is_some())
            .collect()
    }

    /// The chest or wardrobe `cid` has in the bedroom they sleep in. The
    /// pieces there go round its sleepers in turn, so with fewer of them
    /// some share one.
    pub fn own_piece(&self, cid: CitizenId, piece: Furniture) -> Option<Pos> {
        let room = self.sleeps_in(cid)?;
        let area = self.zones.get(room)?.area;
        let stand: Vec<Pos> = area
            .positions()
            .filter(|p| self.furniture.get(p) == Some(&piece))
            .collect();
        let place = self.sleepers(room).iter().position(|&c| c == cid)?;
        (!stand.is_empty()).then(|| stand[place % stand.len()])
    }

    /// Whose chest or wardrobe stands at `at`.
    pub fn piece_owners(&self, at: Pos) -> Vec<CitizenId> {
        let Some(&piece @ (Furniture::Chest | Furniture::Wardrobe)) = self.furniture.get(&at)
        else {
            return Vec::new();
        };
        let Some((room, _)) = self.zone_at(at) else {
            return Vec::new();
        };
        let mut all = self.sleepers(room);
        all.retain(|&c| self.own_piece(c, piece) == Some(at));
        all
    }

    /// Whether `cid`'s spare clothes hang in a wardrobe.
    pub fn hangs_clothes(&self, cid: CitizenId) -> bool {
        self.own_piece(cid, Furniture::Wardrobe).is_some()
    }

    /// The one thing a newcomer brings from home.
    pub(super) fn bring_keepsake(&mut self, cid: CitizenId) {
        let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
            return;
        };
        if self.belongings.contains_key(&person) {
            return;
        }
        let mut rng = Rng::mixed(KEEPSAKE_SALT ^ u64::from(person).rotate_left(31));
        let seat = match self.people.get(person).allegiance {
            Allegiance::Faction(f) => self
                .world_map
                .factions
                .get(usize::from(f))
                .and_then(|f| f.towns.first().copied()),
            _ => None,
        };
        let thing = match seat {
            Some(town) if rng.range_i32(0, COIN_ODDS) == 0 => self.town_coin(town),
            _ if rng.range_i32(0, BEAST_ODDS) == 0 => m::BEAST_CARVING,
            _ => m::BONE_CARVING,
        };
        self.belongings.insert(person, vec![thing]);
    }

    /// Someone woke in their own bedroom: they change if their clothes are
    /// due or the season asks for the other set, and may take something for their chest.
    pub(super) fn wake_among_things(&mut self, cid: CitizenId) {
        if self.hangs_clothes(cid) {
            self.change_for_season(cid, self.winter_wear());
            if self.normal_left(cid) <= super::clothes::REPLACE_AT {
                self.change_from_pack(cid);
            }
        }
        if self.own_piece(cid, Furniture::Chest).is_none() {
            return;
        }
        self.maybe_take_a_thing(cid);
        // So small a joy never crowds out another thought.
        let full = |c: &super::Citizen| c.feelings.thoughts.len() >= super::mood::MAX_THOUGHTS;
        if !self.things_of(cid).is_empty() && !self.citizens.get(cid).is_some_and(full) {
            self.feel(cid, ThoughtKind::OwnThings);
        }
    }

    fn feel(&mut self, cid: CitizenId, kind: ThoughtKind) {
        let now = self.tick;
        if let Some(c) = self.citizens.get_mut(cid) {
            c.feelings.think(kind, now);
        }
    }

    fn maybe_take_a_thing(&mut self, cid: CitizenId) {
        let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
            return;
        };
        let mut rng = Rng::mixed(self.tick ^ TAKE_SALT ^ u64::from(person).rotate_left(31));
        if self.things_of(cid).len() >= MOST_THINGS || !rng.chance(TAKE_CHANCE) {
            return;
        }
        let Some(p) = self.spare_thing_for(cid) else {
            return;
        };
        let pile = self.piles.get_mut(&p).expect("just found");
        pile.amount -= 1;
        let thing = pile.material;
        self.prune(p);
        self.goods_version += 1;
        self.belongings.entry(person).or_default().push(thing);
        self.feel(cid, ThoughtKind::NewThing);
    }

    /// The pile the finest small thing `cid` has none of yet can be taken
    /// from: one in the stores the fort has no other use for.
    fn spare_thing_for(&self, cid: CitizenId) -> Option<Pos> {
        let own = self.things_of(cid);
        self.piles
            .iter()
            .filter(|&(p, pile)| {
                is_small_thing(pile.material)
                    && pile.amount > pile.reserved
                    && !own.contains(&pile.material)
                    && self.stockpile.contains(p)
                    && !self.in_vault(*p)
                    && self.can_spare(pile.material)
            })
            .max_by_key(|&(&p, pile)| (unit_value(pile.material), std::cmp::Reverse(p)))
            .map(|(&p, _)| p)
    }

    /// Whether the player, a trade or a demand has a claim on `thing`.
    fn can_spare(&self, thing: MaterialId) -> bool {
        let free: u32 = self
            .piles
            .values()
            .filter(|p| p.material == thing)
            .map(|p| u32::from(p.amount - p.reserved.min(p.amount)))
            .sum();
        let left = if m::is_coins(thing) {
            COINS_LEFT
        } else {
            CARVINGS_LEFT
        };
        let traded = self.visit.as_ref().is_some_and(|v| {
            let offers = v.ask.iter().chain(&v.give);
            offers.into_iter().any(|&(g, _)| g == thing)
        });
        free > left && !traded && !self.thing_demanded(thing) && !self.thing_ordered(thing)
    }

    fn thing_demanded(&self, thing: MaterialId) -> bool {
        use super::Ask;
        let goods = |a: Ask| matches!(a, Ask::Goods { .. });
        self.export_banned(thing)
            || self.demand.is_some_and(|d| goods(d.ask))
            || self.post_demands.iter().any(|d| goods(d.ask))
    }

    /// Whether a bench has an order out for `thing` or is to keep a stock
    /// of it.
    fn thing_ordered(&self, thing: MaterialId) -> bool {
        let plain = m::class(thing);
        self.workshops.values().any(|w| {
            let recipes = w.kind.recipes();
            let makes = |r: u8| {
                recipes.get(usize::from(r)).is_some_and(|r| {
                    matches!(r.product, super::craft::Product::Bulk { material, .. }
                        if m::class(material) == plain)
                })
            };
            (w.orders > 0 && makes(w.recipe))
                || w.queue.iter().any(|q| makes(q.recipe))
                || w.keeps.iter().any(|k| makes(k.recipe))
        })
    }

    /// Hands what the dead `person` owned to their partner, then their
    /// children from the eldest, then other kin in the fort, each up to
    /// what one may own. What nobody takes lies at `at` for the stores.
    pub(super) fn pass_things_on(&mut self, person: PersonId, at: Pos) {
        let Some(mut things) = self.belongings.remove(&person) else {
            return;
        };
        for heir in self.heirs_of(person) {
            let own = self.belongings.entry(heir).or_default();
            while own.len() < MOST_THINGS
                && let Some(thing) = things.pop()
            {
                own.push(thing);
            }
            if own.is_empty() {
                self.belongings.remove(&heir);
            }
        }
        for thing in things {
            self.drop_goods(at, thing, 1);
        }
    }

    fn heirs_of(&self, person: PersonId) -> Vec<PersonId> {
        let dead = self.people.get(person);
        let parents = [dead.mother, dead.father];
        let mut heirs: Vec<(u8, i32, PersonId)> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| c.person)
            .filter(|&p| p != person && self.people.get(p).alive())
            .filter_map(|p| {
                let other = self.people.get(p);
                let theirs = [other.mother, other.father];
                let rank = if dead.partner == Some(p) {
                    0
                } else if theirs.contains(&Some(person)) {
                    1
                } else if parents.contains(&Some(p))
                    || parents.iter().flatten().any(|q| theirs.contains(&Some(*q)))
                    || theirs.iter().flatten().any(|&q| {
                        let parent = self.people.get(q);
                        [parent.mother, parent.father].contains(&Some(person))
                    })
                {
                    2
                } else {
                    return None;
                };
                Some((rank, other.born, p))
            })
            .collect();
        heirs.sort_unstable();
        heirs.into_iter().map(|(_, _, p)| p).collect()
    }

    /// Those who died away from the fort leave what they own to their kin
    /// at home.
    pub(super) fn settle_estates(&mut self) {
        let dead: Vec<PersonId> = self
            .belongings
            .keys()
            .copied()
            .filter(|&p| !self.people.get(p).alive())
            .collect();
        for person in dead {
            self.leave_to_home(person);
        }
    }

    /// Passes on what `person`, who is not at the fort, owned. With nobody
    /// and no store there it waits.
    pub(super) fn leave_to_home(&mut self, person: PersonId) {
        let store = self.stockpile.iter().copied().find(|&p| !self.in_vault(p));
        let someone = || self.citizens.iter().next().map(|(_, c)| c.pos);
        if let Some(at) = store.or_else(someone) {
            self.pass_things_on(person, at);
        }
    }

    /// A chest at `at` was smashed or burnt. What was in it is saved, but
    /// its owners feel it.
    pub(super) fn chest_wrecked(&mut self, at: Pos) {
        if self.furniture.get(&at) != Some(&Furniture::Chest) {
            return;
        }
        for cid in self.piece_owners(at) {
            if !self.things_of(cid).is_empty() {
                self.feel(cid, ThoughtKind::LostThing);
            }
        }
    }

    /// Who keeps something in the chest at `at` a thief could take.
    fn thing_to_rob(&self, at: Pos) -> Option<CitizenId> {
        if self.furniture.get(&at) != Some(&Furniture::Chest) {
            return None;
        }
        let owners = self.piece_owners(at).into_iter();
        owners
            .filter(|&c| !self.things_of(c).is_empty())
            .max_by_key(|&c| self.things_of(c).len())
    }

    /// The chests with something in them.
    pub(super) fn chests_to_rob(&self) -> Vec<Pos> {
        let chests = self
            .furniture
            .iter()
            .filter(|(_, f)| **f == Furniture::Chest);
        chests
            .map(|(&p, _)| p)
            .filter(|&p| self.thing_to_rob(p).is_some())
            .collect()
    }

    /// Takes the finest thing out of the chest at `at`.
    pub(super) fn rob_chest(&mut self, at: Pos) -> Option<MaterialId> {
        let cid = self.thing_to_rob(at)?;
        let person = self.citizens.get(cid)?.person?;
        let own = self.belongings.get_mut(&person)?;
        let best = (0..own.len()).max_by_key(|&i| unit_value(own[i]))?;
        let thing = own.remove(best);
        if own.is_empty() {
            self.belongings.remove(&person);
        }
        self.feel(cid, ThoughtKind::LostThing);
        Some(thing)
    }

    pub(super) fn hash_belongings(&self, h: &mut super::Fnv) {
        for (&person, things) in &self.belongings {
            h.write(u64::from(person));
            for &thing in things {
                h.write(u64::from(thing));
            }
        }
    }
}

#[cfg(test)]
#[path = "belongings_tests.rs"]
mod tests;
