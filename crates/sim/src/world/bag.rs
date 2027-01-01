//! What the player's citizen carries in first person: nine slots, each one
//! item or one load of goods. Nobody else has them. Whoever the player
//! stops being keeps a pick or axe as anyone may and lays the rest down.

use super::tools::Tool;
use super::{CARRY, CitizenId, ItemId, ItemKind, Need, World};
use crate::{MaterialId, Pos, material};

pub const BAG_SLOTS: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Load {
    Item(ItemId),
    Goods { material: MaterialId, amount: u16 },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Bag {
    pub who: CitizenId,
    pub slots: [Option<Load>; BAG_SLOTS],
    /// The slot in hand.
    pub hand: u8,
}

impl World {
    pub fn bag(&self) -> Option<&Bag> {
        self.bag.as_ref()
    }

    /// What the played citizen has in hand.
    pub fn in_hand(&self) -> Option<Load> {
        let bag = self.bag.as_ref()?;
        bag.slots[usize::from(bag.hand)]
    }

    /// Gives `cid` the slots, with the tool they hold in the first free one.
    pub(super) fn open_bag(&mut self, cid: CitizenId) {
        if let Some(who) = self.bag.as_ref().map(|b| b.who)
            && who != cid
        {
            self.unpack(who);
        }
        let bag = self.bag.get_or_insert(Bag {
            who: cid,
            slots: [None; BAG_SLOTS],
            hand: 0,
        });
        let c = self.citizens.get_mut(cid).expect("live");
        let Some(tool) = c.tool.filter(|t| t.held) else {
            self.drop_tool(cid);
            return;
        };
        match bag.slots.iter_mut().find(|s| s.is_none()) {
            Some(slot) => {
                *slot = Some(Load::Item(tool.item));
                c.tool = None;
            }
            None => self.drop_tool(cid),
        }
    }

    /// Puts a pick or axe from the slots in their hand, for a life of their
    /// own: the one in hand if it is one.
    pub(super) fn keep_tool(&mut self, cid: CitizenId) {
        if self.citizens.get(cid).expect("live").tool.is_some() {
            return;
        }
        let Some(bag) = self.bag.as_mut().filter(|b| b.who == cid) else {
            return;
        };
        let items = &self.items;
        let tool = |slot: &Option<Load>| match *slot {
            Some(Load::Item(id)) => items
                .get(id)
                .filter(|i| matches!(i.kind, ItemKind::Pick | ItemKind::Axe))
                .map(|_| id),
            _ => None,
        };
        let hand = usize::from(bag.hand);
        let Some((n, item)) = std::iter::once(hand)
            .chain(0..BAG_SLOTS)
            .find_map(|n| Some((n, tool(&bag.slots[n])?)))
        else {
            return;
        };
        bag.slots[n] = None;
        self.citizens.get_mut(cid).expect("live").tool = Some(Tool { item, held: true });
    }

    /// Lays down everything in `cid`'s slots and takes the slots away.
    pub(super) fn unpack(&mut self, cid: CitizenId) {
        let Some(bag) = self.bag.take_if(|b| b.who == cid) else {
            return;
        };
        let at = self.citizens.get(cid).expect("live").pos;
        for load in bag.slots.into_iter().flatten() {
            self.lay_down(load, at);
        }
    }

    fn lay_down(&mut self, load: Load, at: Pos) {
        match load {
            Load::Item(item) => self.place_item(item, at),
            Load::Goods { material, amount } => self.drop_goods(at, material, amount),
        }
    }

    pub(super) fn hold_slot(&mut self, slot: u8) {
        if usize::from(slot) >= BAG_SLOTS || self.bag.as_ref().is_none_or(|b| b.hand == slot) {
            return;
        }
        self.let_go();
        self.bag.as_mut().expect("has slots").hand = slot;
    }

    /// The played citizen lays down what is in hand.
    pub(super) fn drop_hand(&mut self) {
        let Some(cid) = self.played() else {
            return;
        };
        let at = self.citizens.get(cid).expect("live").pos;
        let Some(bag) = &mut self.bag else {
            return;
        };
        if let Some(load) = bag.slots[usize::from(bag.hand)].take() {
            self.lay_down(load, at);
        }
    }

    /// The first item at `at` free to be taken up.
    pub fn item_to_take(&self, at: Pos) -> Option<ItemId> {
        let used = self.items_in_use();
        self.item_at.get(&at)?.iter().copied().find(|i| {
            self.items
                .get(*i)
                .is_some_and(|item| item.carrier.is_none())
                && !used.contains(i)
        })
    }

    /// Where an item would go: the hand if it is empty, else the first
    /// free slot.
    fn free_slot(&self) -> Option<usize> {
        let bag = self.bag.as_ref()?;
        std::iter::once(usize::from(bag.hand))
            .chain(0..BAG_SLOTS)
            .find(|&n| bag.slots[n].is_none())
    }

    /// Where units of `m` would go, and how many fit there.
    fn slot_for(&self, m: MaterialId) -> Option<(usize, u16)> {
        let bag = self.bag.as_ref()?;
        let part = bag.slots.iter().enumerate().find_map(|(n, s)| match *s {
            Some(Load::Goods { material, amount }) if material == m && amount < CARRY => {
                Some((n, CARRY - amount))
            }
            _ => None,
        });
        part.or_else(|| Some((self.free_slot()?, CARRY)))
    }

    pub(super) fn can_take_item(&self, at: Pos) -> bool {
        self.free_slot().is_some() && self.item_to_take(at).is_some()
    }

    /// Units of the goods at `at` the citizen could take up now.
    pub fn takes_up(&self, at: Pos) -> u16 {
        let Some(pile) = self.piles.get(&at) else {
            return 0;
        };
        let free = pile.amount.saturating_sub(pile.reserved);
        self.slot_for(pile.material)
            .map_or(0, |(_, room)| room.min(free))
    }

    pub(super) fn take_item(&mut self, cid: CitizenId, at: Pos) {
        let (Some(slot), Some(item)) = (self.free_slot(), self.item_to_take(at)) else {
            return;
        };
        self.claim_item(item, cid);
        self.lift_item(item);
        self.bag.as_mut().expect("has a slot").slots[slot] = Some(Load::Item(item));
    }

    pub(super) fn take_units(&mut self, at: Pos, most: u16) {
        let taken = self.takes_up(at).min(most);
        if taken == 0 {
            return;
        }
        let pile = self.piles.get_mut(&at).expect("has goods");
        let material = pile.material;
        let (slot, _) = self.slot_for(material).expect("has room");
        self.piles.get_mut(&at).expect("has goods").amount -= taken;
        self.prune(at);
        self.goods_version += 1;
        let slot = &mut self.bag.as_mut().expect("has a slot").slots[slot];
        let had = match *slot {
            Some(Load::Goods { amount, .. }) => amount,
            _ => 0,
        };
        *slot = Some(Load::Goods {
            material,
            amount: had + taken,
        });
    }

    /// What is in hand to meet `need` with.
    pub(super) fn relief_in_hand(&self, need: Need) -> Option<MaterialId> {
        match self.in_hand()? {
            Load::Goods { material, .. } => need.relief().contains(&material).then_some(material),
            Load::Item(i) => {
                (need == Need::Thirst && self.items.get(i)?.brew > 0).then_some(material::BREW)
            }
        }
    }

    /// Eats or drinks one unit of what is in hand.
    pub(super) fn relieve_from_hand(&mut self, cid: CitizenId, need: Need) {
        let Some(m) = self.relief_in_hand(need) else {
            return;
        };
        let bag = self.bag.as_mut().expect("something is in hand");
        let slot = &mut bag.slots[usize::from(bag.hand)];
        match slot {
            Some(Load::Goods { amount, .. }) if *amount > 1 => *amount -= 1,
            Some(Load::Item(i)) => self.items.get_mut(*i).expect("live").brew -= 1,
            _ => *slot = None,
        }
        self.goods_version += 1;
        self.had(cid, need, m);
    }

    pub(super) fn hash_bag(&self, h: &mut super::Fnv) {
        let Some(bag) = &self.bag else {
            return;
        };
        h.write(u64::from(bag.who.index()));
        h.write(u64::from(bag.hand));
        for slot in &bag.slots {
            h.write(match *slot {
                None => u64::MAX,
                Some(Load::Item(i)) => u64::from(i.index()),
                Some(Load::Goods { material, amount }) => {
                    1 << 40 | u64::from(material) << 16 | u64::from(amount)
                }
            });
        }
    }

    /// Whether `id` is in the slots, and rightly.
    pub(super) fn bagged(&self, id: ItemId) -> bool {
        self.bag.as_ref().is_some_and(|b| {
            b.slots.contains(&Some(Load::Item(id)))
                && self.items.get(id).is_some_and(|i| i.carrier == Some(b.who))
        })
    }

    /// The slots belong to someone here, and no load of goods is empty or
    /// over what one carries.
    pub(super) fn bag_consistent(&self) -> Result<(), Pos> {
        let Some(bag) = &self.bag else {
            return Ok(());
        };
        let Some(c) = self.citizens.get(bag.who) else {
            return Err(Pos::default());
        };
        let fits = bag.slots.iter().flatten().all(|load| match *load {
            Load::Item(i) => self.bagged(i),
            Load::Goods { amount, .. } => (1..=CARRY).contains(&amount),
        });
        if fits && usize::from(bag.hand) < BAG_SLOTS {
            Ok(())
        } else {
            Err(c.pos)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CARRY, Load};
    use crate::world::testkit::{Z, citizen, hall};
    use crate::world::{Deed, Need, World};
    use crate::{Area, CitizenId, Command, Death, ItemId, ItemKind, Pos, Quality, material};

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn give(w: &mut World, command: Command) {
        w.submit(command);
        w.apply_pending();
        assert_eq!(w.check_invariants(), Ok(()));
    }

    fn act(w: &mut World, at: Pos, deed: Deed) {
        give(w, Command::Do { at, deed });
    }

    fn lay(w: &mut World, p: Pos, kind: ItemKind) -> ItemId {
        w.make_item_capped(p, kind, material::STONE, 0, None, Quality::Plain)
    }

    fn load(m: crate::MaterialId, amount: u16) -> Option<Load> {
        let material = m;
        Some(Load::Goods { material, amount })
    }

    /// A hall with someone played at (5, 5).
    fn played() -> (World, CitizenId) {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        give(&mut w, Command::Play { citizen: Some(c) });
        (w, c)
    }

    #[test]
    fn goods_are_taken_up_by_the_load_and_laid_down() {
        let (mut w, _) = played();
        let (heap, here) = (at(6, 5), at(5, 5));
        w.add_goods(heap, material::STONE, 24);
        assert_eq!(w.deeds(heap), [Deed::TakeLoad, Deed::TakeOne]);
        act(&mut w, heap, Deed::TakeOne);
        act(&mut w, heap, Deed::TakeLoad);
        // The rest of the first load fills before a second slot starts.
        act(&mut w, heap, Deed::TakeLoad);
        let slots = w.bag().expect("played").slots;
        assert_eq!(slots[0], load(material::STONE, CARRY));
        assert_eq!(slots[1], load(material::STONE, CARRY));
        assert_eq!(w.piles[&heap].amount, 4);
        act(&mut w, heap, Deed::TakeLoad);
        assert!(!w.piles.contains_key(&heap));
        give(&mut w, Command::HoldSlot { slot: 2 });
        assert_eq!(w.in_hand(), load(material::STONE, 4));
        act(&mut w, here, Deed::Drop);
        assert_eq!(w.in_hand(), None);
        assert_eq!(w.piles[&here].amount, 4);
        give(&mut w, Command::HoldSlot { slot: 9 });
        assert_eq!(w.bag().expect("played").hand, 2, "there are nine");
    }

    #[test]
    fn goods_others_are_coming_for_are_left() {
        let (mut w, _) = played();
        w.add_goods(at(6, 5), material::STONE, 6);
        w.piles.get_mut(&at(6, 5)).expect("there").reserved = 4;
        assert_eq!(w.takes_up(at(6, 5)), 2);
        w.piles.get_mut(&at(6, 5)).expect("there").reserved = 6;
        assert_eq!(w.deeds(at(6, 5)), []);
    }

    #[test]
    fn nine_things_fill_the_slots() {
        let (mut w, c) = played();
        let heap = at(6, 5);
        for _ in 0..10 {
            lay(&mut w, heap, ItemKind::Sword);
        }
        for _ in 0..9 {
            assert_eq!(w.deeds(heap), [Deed::Take]);
            act(&mut w, heap, Deed::Take);
        }
        assert_eq!(w.deeds(heap), []);
        act(&mut w, heap, Deed::Take);
        assert_eq!(w.items_at(heap).len(), 1);
        let carried = w.items().iter().filter(|(_, i)| i.carrier == Some(c));
        assert_eq!(carried.count(), 9);
    }

    #[test]
    fn what_is_in_hand_is_eaten_and_drunk() {
        let (mut w, c) = played();
        let here = at(5, 5);
        w.add_goods(at(6, 5), material::PEARS, 2);
        let barrel = lay(&mut w, at(4, 5), ItemKind::Barrel);
        w.items.get_mut(barrel).expect("made").brew = 1;
        act(&mut w, at(6, 5), Deed::TakeLoad);
        act(&mut w, at(4, 5), Deed::Take);
        for need in [Need::Hunger, Need::Thirst] {
            let needs = &mut w.citizens.get_mut(c).expect("live").needs;
            needs.set(need, need.def().seek);
        }
        let need = |w: &World, n| w.citizens.get(c).expect("live").needs.get(n);
        assert!(w.deeds(here).contains(&Deed::EatHeld));
        act(&mut w, here, Deed::EatHeld);
        let left = need(&w, Need::Hunger);
        assert_eq!(left, Need::Hunger.left_after(material::PEARS));
        // Eating raw food again does not make them hungrier.
        let needs = &mut w.citizens.get_mut(c).expect("live").needs;
        needs.set(Need::Hunger, 10);
        act(&mut w, here, Deed::EatHeld);
        assert_eq!(need(&w, Need::Hunger), 10);
        assert_eq!(w.in_hand(), None, "the last one");
        give(&mut w, Command::HoldSlot { slot: 1 });
        assert!(!w.deeds(here).contains(&Deed::EatHeld));
        act(&mut w, here, Deed::DrinkHeld);
        assert_eq!(need(&w, Need::Thirst), 0);
        assert_eq!(w.in_hand(), Some(Load::Item(barrel)), "empty, but kept");
        assert!(!w.deeds(here).contains(&Deed::DrinkHeld));
    }

    #[test]
    fn leaving_keeps_a_pick_and_drops_the_rest() {
        let (mut w, c) = played();
        let here = at(5, 5);
        w.add_goods(here, material::PEARS, 2);
        let pick = lay(&mut w, here, ItemKind::Pick);
        let sword = lay(&mut w, here, ItemKind::Sword);
        for deed in [Deed::TakeLoad, Deed::Take, Deed::Take] {
            act(&mut w, here, deed);
        }
        assert!(w.items_at(here).is_empty());
        give(&mut w, Command::LiveOn);
        assert_eq!(w.played(), None);
        let tool = |w: &World| w.citizens.get(c).expect("live").tool;
        assert!(tool(&w).is_some_and(|t| t.item == pick && t.held));
        let slots = w.bag().expect("still theirs").slots;
        assert_eq!(slots.iter().flatten().count(), 2);
        // Taking over again puts the pick back in the slots.
        give(&mut w, Command::Play { citizen: Some(c) });
        assert_eq!(tool(&w), None);
        let slots = w.bag().expect("played").slots;
        assert_eq!(slots.iter().flatten().count(), 3);
        give(&mut w, Command::LiveOn);
        give(&mut w, Command::Play { citizen: None });
        assert!(w.bag().is_none());
        assert!(tool(&w).is_some_and(|t| t.item == pick && t.held));
        assert_eq!(w.items_at(here), [sword]);
        assert_eq!(w.piles[&here].amount, 2);
    }

    #[test]
    fn becoming_someone_else_empties_the_slots_of_the_first() {
        let (mut w, _) = played();
        let other = citizen(&mut w, 9, 5);
        w.add_goods(at(5, 5), material::PEARS, 2);
        act(&mut w, at(5, 5), Deed::TakeLoad);
        give(
            &mut w,
            Command::Play {
                citizen: Some(other),
            },
        );
        let bag = w.bag().expect("played");
        assert_eq!((bag.who, bag.slots), (other, [None; 9]));
        assert_eq!(w.piles[&at(5, 5)].amount, 2);
    }

    #[test]
    fn the_dead_and_the_jailed_leave_what_they_carried() {
        for jailed in [false, true] {
            let mut w = hall();
            let c = crate::world::testkit::folk(&mut w, 1)[0].0;
            give(&mut w, Command::Play { citizen: Some(c) });
            let here = w.citizens.get(c).expect("live").pos;
            w.add_goods(here, material::PEARS, 2);
            act(&mut w, here, Deed::TakeLoad);
            if jailed {
                let area = Area::single(at(30, 10));
                let zone = Some(crate::ZoneKind::Jail);
                give(&mut w, Command::SetZone { area, zone });
                w.commit_crime(crate::CrimeKind::Theft, c, None);
                w.crimes[0].solved = true;
                w.sentence(0, crate::Verdict::Jail(2));
            } else {
                w.kill(c, Death::Slain);
            }
            assert!(w.bag().is_none());
            assert_eq!(w.check_invariants(), Ok(()));
            assert_eq!(w.piles[&here].amount, 2);
        }
    }

    #[test]
    fn a_loaded_fort_has_the_slots_laid_down() {
        let (mut w, c) = played();
        let here = at(5, 5);
        w.add_goods(here, material::PEARS, 2);
        let pick = lay(&mut w, here, ItemKind::Pick);
        let empty = w.state_hash();
        act(&mut w, here, Deed::TakeLoad);
        act(&mut w, here, Deed::Take);
        assert_ne!(w.state_hash(), empty);
        let back = World::load_bytes(&w.save_bytes()).expect("loads");
        assert!(back.bag().is_none());
        assert_eq!(back.piles[&here].amount, 2);
        let tool = back.citizens.get(c).expect("live").tool;
        assert!(tool.is_some_and(|t| t.item == pick && t.held));
        // Forts saved before there were slots load too.
        let old = hall().save_bytes_as(82);
        assert!(World::load_bytes(&old).expect("loads").bag().is_none());
    }
}
