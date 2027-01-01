//! Worn magic rings and amulets. A citizen puts a magic item on from where
//! it lies free, up to two rings and one amulet, and each of its traits
//! (see [`crate::Magic`]) then does its work, as strong as the item's power:
//!
//! | Trait | What it changes |
//! |---|---|
//! | Smithing, Mining, Building | that skill's level, `+power` |
//! | Fighting | the fighting level at the blow, `+power` |
//! | Cold ward | the snow's cold thought, shrugged off |
//! | Fire ward | each fire step in flames is turned aside `power` times in 4 |
//! | Rot ward | corruption taken is lessened by `power` |
//! | Cheer | mood, `+power` while worn |
//! | Strain relief | stress eased `2 * power` more each mood look |
//! | Swiftness | each step takes a tick less, `power` times in 4 |
//! | Warding | the work a curse or corruption costs, a quarter less a point |
//!
//! Carrying has no matching number: hauling loads are one constant for every
//! hauler (`CARRY`), so the trait is held in the item and does nothing.
//! The item leaves the ground as the First Star does and is set down where the
//! wearer stands when they take it off, die or go.

use super::{CitizenId, Item, ItemId, ItemKind, Store, World};
use crate::Pos;
use crate::skills::LABORS;
use crate::{Rng, TraitEffect};

const RINGS_WORN: usize = 2;
const AMULETS_WORN: usize = 1;
const SPEED_SALT: u64 = 0x3c6e_f372_fe94_f82b;

/// What the items in `worn` add for `effect`.
pub(super) fn worn_power(items: &Store<Item>, worn: &[ItemId], effect: TraitEffect) -> u8 {
    worn.iter()
        .filter_map(|&i| items.get(i)?.magic)
        .map(|m| m.power_of(effect))
        .fold(0, u8::saturating_add)
}

impl World {
    /// What the magic `cid` wears adds for `effect`.
    pub fn charm_power(&self, cid: CitizenId, effect: TraitEffect) -> u8 {
        self.citizens
            .get(cid)
            .map_or(0, |c| worn_power(&self.items, &c.charms, effect))
    }

    /// Whether `cid` can put `item` on: a magic item lying free, with room
    /// for it among what they wear.
    pub fn can_wear(&self, cid: CitizenId, item: ItemId) -> bool {
        let (Some(c), Some(i)) = (self.citizens.get(cid), self.items.get(item)) else {
            return false;
        };
        let (room, kind) = match i.kind {
            ItemKind::MagicRing => (RINGS_WORN, ItemKind::MagicRing),
            ItemKind::Amulet => (AMULETS_WORN, ItemKind::Amulet),
            _ => return false,
        };
        let worn = c
            .charms
            .iter()
            .filter(|&&w| self.items.get(w).is_some_and(|w| w.kind == kind))
            .count();
        i.magic.is_some()
            && i.carrier.is_none()
            && self.item_at.get(&i.at).is_some_and(|l| l.contains(&item))
            && worn < room
    }

    /// Lays a magic ring or amulet of `magic` free at `at`, for the game's
    /// tests: the forge is the only other way to one.
    pub fn lay_magic_for_tests(&mut self, kind: ItemKind, magic: crate::Magic, at: Pos) -> ItemId {
        let item = self.items.insert(Item {
            kind,
            material: crate::material::GOLD,
            quality: super::Quality::Masterwork,
            brew: 0,
            maker: None,
            book: None,
            magic: Some(magic),
            artifact: None,
            at,
            carrier: None,
        });
        self.place_item(item, at);
        item
    }

    /// Lays an item of plain quality free at `at`, for the game's tests.
    pub fn lay_item_for_tests(
        &mut self,
        kind: ItemKind,
        material: crate::MaterialId,
        at: Pos,
    ) -> ItemId {
        self.make_item_capped(at, kind, material, 0, None, super::Quality::Plain)
    }

    /// The citizen takes the item from where it lies and puts it on.
    pub(super) fn wear_magic(&mut self, cid: CitizenId, item: ItemId) {
        if !self.can_wear(cid, item) {
            return;
        }
        self.lift_item(item);
        self.citizens
            .get_mut(cid)
            .expect("checked")
            .charms
            .push(item);
        self.refresh_charms(cid);
    }

    /// The citizen takes the item off and it lies where they stand.
    pub(super) fn remove_magic(&mut self, cid: CitizenId, item: ItemId) {
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        let Some(at) = c.charms.iter().position(|&w| w == item) else {
            return;
        };
        c.charms.remove(at);
        let pos = c.pos;
        self.place_item(item, pos);
        self.refresh_charms(cid);
    }

    /// A citizen about to die or leave sets down everything they wear.
    pub(super) fn drop_charms(&mut self, cid: CitizenId) {
        let worn = self.citizens.get(cid).map_or(vec![], |c| c.charms.clone());
        for item in worn {
            self.remove_magic(cid, item);
        }
    }

    /// Writes what worn magic adds to skills into the citizen's skills. The
    /// other traits are read where they act.
    pub(super) fn refresh_charms(&mut self, cid: CitizenId) {
        let Some(c) = self.citizens.get(cid) else {
            return;
        };
        let power = |e| worn_power(&self.items, &c.charms, e);
        let skills: Vec<_> = LABORS
            .iter()
            .map(|&l| (l, power(TraitEffect::Skill(l))))
            .collect();
        let fighting = power(TraitEffect::Fighting);
        let c = self.citizens.get_mut(cid).expect("checked");
        for (labor, levels) in skills {
            c.skills.set_charm(labor, levels);
        }
        c.skills.set_fighting_charm(fighting);
    }

    /// An item's magic was made again: whoever wears it feels the change.
    pub(super) fn refresh_wearers_of(&mut self, item: ItemId) {
        let wearers: Vec<_> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.charms.contains(&item))
            .map(|(id, _)| id)
            .collect();
        for cid in wearers {
            self.refresh_charms(cid);
        }
    }

    /// Whether Swiftness takes a tick off this step of `cid`'s.
    pub(super) fn swift_step(tick: u64, cid: CitizenId, power: u8) -> bool {
        power > 0
            && Rng::mixed(tick ^ SPEED_SALT ^ u64::from(cid.index()).rotate_left(17)).next_u64() % 4
                < u64::from(power)
    }
}

/// Test helpers: magic that does one thing, laid down and put on.
#[cfg(test)]
pub(super) mod kit {
    use super::*;
    use crate::{Magic, Pos, TRAITS, TraitId};

    /// An item of `power` whose one trait does `effect`.
    pub fn magic_of(effect: TraitEffect, power: u8) -> Magic {
        let at = TRAITS
            .iter()
            .position(|t| t.effect == effect)
            .expect("a trait does it");
        Magic {
            tiers: [power; 3],
            traits: [Some(TraitId(at as u8)), None],
            active: None,
        }
    }

    pub fn lay(w: &mut World, kind: ItemKind, magic: Option<Magic>, at: Pos) -> ItemId {
        let item = w.items.insert(Item {
            kind,
            material: crate::material::GOLD,
            quality: super::super::Quality::Masterwork,
            brew: 0,
            maker: None,
            book: None,
            magic,
            artifact: None,
            at,
            carrier: None,
        });
        w.place_item(item, at);
        item
    }

    /// Lays a magic ring of `power` for `effect` where `cid` stands and
    /// has them put it on.
    pub fn wear(w: &mut World, cid: CitizenId, effect: TraitEffect, power: u8) -> ItemId {
        let at = w.citizens.get(cid).expect("live").pos;
        let item = w.lay_magic_for_tests(ItemKind::MagicRing, magic_of(effect, power), at);
        w.submit(crate::Command::WearMagic { citizen: cid, item });
        w.apply_pending();
        assert!(w.citizens.get(cid).unwrap().charms.contains(&item));
        item
    }

    pub fn take_off(w: &mut World, cid: CitizenId, item: ItemId) {
        w.submit(crate::Command::RemoveMagic { citizen: cid, item });
        w.apply_pending();
    }
}

#[cfg(test)]
mod tests {
    use super::kit::*;
    use super::*;
    use crate::world::testkit::{self, Z};
    use crate::{Command, Labors, Pos};

    fn one() -> (World, CitizenId) {
        let mut w = testkit::hall();
        let cid = testkit::citizen(&mut w, 3, 3);
        (w, cid)
    }

    #[test]
    fn a_worn_skill_trait_lifts_that_skill_by_the_power_and_taking_it_off_reverts_it() {
        for labor in [Labors::SMITHING, Labors::MINING, Labors::BUILDING] {
            for power in 1..=4 {
                let (mut w, cid) = one();
                let level = |w: &World| w.citizens.get(cid).unwrap().skills.level(labor);
                let others = |w: &World| {
                    let s = w.citizens.get(cid).unwrap().skills;
                    (
                        s.level(Labors::HAULING),
                        s.level(Labors::CRAFTING),
                        s.fighting(),
                    )
                };
                let (before, rest) = (level(&w), others(&w));
                let item = wear(&mut w, cid, TraitEffect::Skill(labor), power);
                assert_eq!(level(&w), before + power, "{labor:?} {power}");
                assert_eq!(others(&w), rest, "only that skill");
                take_off(&mut w, cid, item);
                assert_eq!(level(&w), before);
            }
        }
    }

    #[test]
    fn a_worn_skill_trait_stops_at_the_top_level() {
        let (mut w, cid) = one();
        w.citizens
            .get_mut(cid)
            .unwrap()
            .skills
            .raise_for_tests(18, 0);
        wear(&mut w, cid, TraitEffect::Skill(Labors::MINING), 4);
        let s = w.citizens.get(cid).unwrap().skills;
        assert_eq!(s.level(Labors::MINING), crate::MAX_LEVEL);
        assert_eq!(s.level(Labors::BUILDING), 18);
    }

    #[test]
    fn a_worn_fighting_trait_lifts_the_fighting_at_the_blow() {
        let (mut w, cid) = one();
        let stats = |w: &World| w.citizen_stats(cid).level;
        assert_eq!(stats(&w), 0);
        let item = wear(&mut w, cid, TraitEffect::Fighting, 3);
        assert_eq!(stats(&w), 3);
        take_off(&mut w, cid, item);
        assert_eq!(stats(&w), 0);
    }

    #[test]
    fn two_traits_on_one_item_both_work_and_two_items_add_up() {
        let (mut w, cid) = one();
        let mut two = magic_of(TraitEffect::Fighting, 2);
        two.traits[1] = magic_of(TraitEffect::Skill(Labors::MINING), 2).traits[0];
        let at = Pos::new(3, 3, Z);
        let item = lay(&mut w, ItemKind::Amulet, Some(two), at);
        w.submit(Command::WearMagic { citizen: cid, item });
        w.apply_pending();
        wear(&mut w, cid, TraitEffect::Fighting, 1);
        assert_eq!(w.charm_power(cid, TraitEffect::Fighting), 3);
        assert_eq!(w.charm_power(cid, TraitEffect::Skill(Labors::MINING)), 2);
        assert_eq!(w.charm_power(cid, TraitEffect::Mood), 0);
        let s = w.citizens.get(cid).unwrap().skills;
        assert_eq!((s.fighting(), s.level(Labors::MINING)), (3, 2));
    }

    #[test]
    fn a_citizen_wears_two_rings_and_an_amulet_and_no_more() {
        let (mut w, cid) = one();
        let at = Pos::new(3, 3, Z);
        let magic = Some(magic_of(TraitEffect::Mood, 1));
        let worn = |w: &mut World, kind| {
            let item = lay(w, kind, magic, at);
            w.submit(Command::WearMagic { citizen: cid, item });
            w.apply_pending();
            w.citizens.get(cid).unwrap().charms.contains(&item)
        };
        let results = [
            worn(&mut w, ItemKind::MagicRing),
            worn(&mut w, ItemKind::MagicRing),
            worn(&mut w, ItemKind::MagicRing),
            worn(&mut w, ItemKind::Amulet),
            worn(&mut w, ItemKind::Amulet),
        ];
        assert_eq!(results, [true, true, false, true, false]);
        assert_eq!(w.charm_power(cid, TraitEffect::Mood), 3);
    }

    #[test]
    fn only_magic_items_lying_free_can_be_worn_and_by_one_wearer() {
        let (mut w, cid) = one();
        let other = testkit::citizen(&mut w, 4, 3);
        let at = Pos::new(3, 3, Z);
        let magic = Some(magic_of(TraitEffect::Mood, 1));
        let plain = lay(&mut w, ItemKind::MagicRing, None, at);
        let sword = lay(&mut w, ItemKind::Sword, magic, at);
        let table = lay(&mut w, ItemKind::Table, magic, at);
        for item in [plain, sword, table] {
            assert!(
                !w.can_wear(cid, item),
                "{:?}",
                w.items.get(item).unwrap().kind
            );
        }
        let ring = lay(&mut w, ItemKind::MagicRing, magic, at);
        assert!(w.can_wear(cid, ring));
        w.submit(Command::WearMagic {
            citizen: cid,
            item: ring,
        });
        w.apply_pending();
        assert!(!w.can_wear(other, ring), "already worn");
        w.submit(Command::WearMagic {
            citizen: other,
            item: ring,
        });
        w.apply_pending();
        assert!(w.citizens.get(other).unwrap().charms.is_empty());
        assert_eq!(w.items_consistent(), Ok(()));
        let ground = w.item_at.get(&at).cloned().unwrap_or_default();
        assert!(!ground.contains(&ring), "it left the ground");
    }

    #[test]
    fn taking_it_off_sets_it_down_where_the_wearer_stands() {
        let (mut w, cid) = one();
        let item = wear(&mut w, cid, TraitEffect::Mood, 2);
        w.citizens.get_mut(cid).unwrap().pos = Pos::new(7, 5, Z);
        take_off(&mut w, cid, item);
        assert!(w.citizens.get(cid).unwrap().charms.is_empty());
        let i = w.items.get(item).unwrap();
        assert_eq!(i.at, Pos::new(7, 5, Z));
        assert!(w.item_at.get(&i.at).is_some_and(|l| l.contains(&item)));
        assert_eq!(w.items_consistent(), Ok(()));
        let at = i.at;
        take_off(&mut w, cid, item);
        assert_eq!(w.item_at.get(&at).map(|l| l.len()), Some(1), "not twice");
    }

    #[test]
    fn a_citizen_who_leaves_or_dies_drops_what_they_wear() {
        let (mut w, cid) = one();
        let item = wear(&mut w, cid, TraitEffect::Mood, 2);
        w.drop_ring(cid);
        assert!(w.citizens.get(cid).unwrap().charms.is_empty());
        assert!(w.item_at.values().any(|l| l.contains(&item)));
        assert_eq!(w.charm_power(cid, TraitEffect::Mood), 0);
        assert_eq!(w.items_consistent(), Ok(()));
    }

    #[test]
    fn wearing_moves_the_state_hash_and_the_items_check_holds() {
        let (mut w, cid) = one();
        let h0 = w.state_hash();
        let item = wear(&mut w, cid, TraitEffect::Speed, 1);
        let h1 = w.state_hash();
        take_off(&mut w, cid, item);
        assert!(h0 != h1);
        assert_eq!(w.items_consistent(), Ok(()));
        w.citizens.get_mut(cid).unwrap().charms.push(item);
        assert!(w.items_consistent().is_err(), "on the ground and worn");
    }

    #[test]
    fn a_worn_warding_trims_the_extra_work_time_of_corruption_and_off_it_returns() {
        let (mut w, cid) = one();
        w.citizens.get_mut(cid).unwrap().corruption = crate::world::curses::CORRUPTED_AT;
        assert_eq!(w.curse_percent(cid), 110);
        let mut seen = Vec::new();
        for power in 1..=4 {
            let item = wear(&mut w, cid, TraitEffect::Warding, power);
            seen.push(w.curse_percent(cid));
            take_off(&mut w, cid, item);
            assert_eq!(w.curse_percent(cid), 110, "off again");
        }
        assert_eq!(seen, [107, 105, 102, 100]);
        let clean = testkit::citizen(&mut w, 5, 5);
        wear(&mut w, clean, TraitEffect::Warding, 4);
        assert_eq!(w.curse_percent(clean), 100, "never faster than usual");
    }

    #[test]
    fn a_worn_rot_ward_takes_off_the_corruption_and_off_it_returns() {
        let (mut w, cid) = one();
        let corruption = |w: &World| w.citizens.get(cid).unwrap().corruption;
        w.taint_citizen(cid, 3);
        assert_eq!(corruption(&w), 3);
        let item = wear(&mut w, cid, TraitEffect::ResistRot, 2);
        w.taint_citizen(cid, 3);
        assert_eq!(corruption(&w), 4, "3 - 2 more");
        w.taint_citizen(cid, 2);
        assert_eq!(corruption(&w), 4, "fully warded");
        take_off(&mut w, cid, item);
        w.taint_citizen(cid, 3);
        assert_eq!(corruption(&w), 7);
    }

    #[test]
    fn carrying_has_no_number_to_change_and_does_nothing() {
        let (mut w, cid) = one();
        let before = w.citizens.get(cid).unwrap().skills;
        let item = wear(&mut w, cid, TraitEffect::Carry, 4);
        assert_eq!(w.charm_power(cid, TraitEffect::Carry), 4);
        assert_eq!(w.citizens.get(cid).unwrap().skills, before);
        take_off(&mut w, cid, item);
    }

    #[test]
    fn remaking_a_worn_items_magic_reaches_the_wearer() {
        let (mut w, cid) = one();
        let item = wear(&mut w, cid, TraitEffect::Fighting, 1);
        w.items.get_mut(item).unwrap().magic = Some(magic_of(TraitEffect::Fighting, 4));
        w.refresh_wearers_of(item);
        assert_eq!(w.citizens.get(cid).unwrap().skills.fighting(), 4);
    }

    #[test]
    fn taking_off_one_of_two_worn_items_sets_that_one_down_where_they_stand() {
        let (mut w, cid) = one();
        let first = wear(&mut w, cid, TraitEffect::Fighting, 1);
        let second = wear(&mut w, cid, TraitEffect::Skill(Labors::MINING), 2);
        let at = w.citizens.get(cid).unwrap().pos;
        take_off(&mut w, cid, second);
        assert_eq!(w.citizens.get(cid).unwrap().charms, vec![first]);
        assert!(w.item_at.get(&at).is_some_and(|l| l.contains(&second)));
        assert_eq!(w.items.get(second).unwrap().at, at);
        assert_eq!(w.charm_power(cid, TraitEffect::Skill(Labors::MINING)), 0);
        assert_eq!(w.charm_power(cid, TraitEffect::Fighting), 1);
        assert_eq!(w.items_consistent(), Ok(()));
    }

    #[test]
    fn setting_down_everything_worn_leaves_it_all_on_the_ground() {
        let (mut w, cid) = one();
        let items = [
            wear(&mut w, cid, TraitEffect::Fighting, 1),
            wear(&mut w, cid, TraitEffect::Skill(Labors::MINING), 2),
        ];
        let at = w.citizens.get(cid).unwrap().pos;
        w.drop_charms(cid);
        assert!(w.citizens.get(cid).unwrap().charms.is_empty());
        let ground = w.item_at.get(&at).cloned().unwrap_or_default();
        for item in items {
            assert!(ground.contains(&item));
        }
        assert_eq!(w.charm_power(cid, TraitEffect::Fighting), 0);
        assert_eq!(w.items_consistent(), Ok(()));
    }

    fn swift_pattern(cid: CitizenId, power: u8) -> String {
        (0..64u64)
            .map(|t| {
                if World::swift_step(t, cid, power) {
                    '1'
                } else {
                    '0'
                }
            })
            .collect()
    }

    #[test]
    fn swiftness_takes_a_tick_off_in_proportion_to_its_power() {
        let (mut w, a) = one();
        let b = testkit::citizen(&mut w, 5, 3);
        let c = testkit::citizen(&mut w, 6, 3);
        let d = testkit::citizen(&mut w, 7, 3);
        for cid in [a, b, c, d] {
            assert_eq!(swift_pattern(cid, 0), "0".repeat(64));
            assert_eq!(swift_pattern(cid, 4), "1".repeat(64));
            let ones = |p| swift_pattern(cid, p).matches('1').count();
            assert!((8..=24).contains(&ones(1)), "{}", ones(1));
            assert!((24..=40).contains(&ones(2)), "{}", ones(2));
            assert!((40..=56).contains(&ones(3)), "{}", ones(3));
        }
        assert_eq!(
            swift_pattern(a, 2),
            "1100100110010110010101101101101100011001110110111011110100011111"
        );
        assert_eq!(
            swift_pattern(b, 2),
            "0000000100101011000001010101100010010010110000111101110100001001"
        );
        assert_eq!(
            swift_pattern(c, 2),
            "0011111111000101100010100100000100100101010101110011100001110101"
        );
        assert_eq!(
            swift_pattern(d, 2),
            "0000110000001001000110010000111000111000101111111111011000000000"
        );
        assert_eq!(
            swift_pattern(a, 1),
            "0100100110000110000000001100101100000001010010101000100100000000"
        );
    }

    #[test]
    fn the_item_check_flags_a_worn_thing_that_is_no_longer_magic() {
        let (mut w, cid) = one();
        let at = w.citizens.get(cid).unwrap().pos;
        let item = wear(&mut w, cid, TraitEffect::Mood, 1);
        assert_eq!(w.items_consistent(), Ok(()));
        let magic = w.items.get(item).unwrap().magic;
        w.items.get_mut(item).unwrap().kind = ItemKind::Sword;
        assert_eq!(w.items_consistent(), Err(at), "a sword with magic");
        w.items.get_mut(item).unwrap().kind = ItemKind::MagicRing;
        w.items.get_mut(item).unwrap().magic = None;
        assert_eq!(w.items_consistent(), Err(at), "a ring without magic");
        w.items.get_mut(item).unwrap().magic = magic;
        assert_eq!(w.items_consistent(), Ok(()));
    }
}
