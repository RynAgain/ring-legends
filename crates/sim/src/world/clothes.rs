//! Clothes. Each citizen wears one set that wears out a day at a time.
//! When it is nearly gone the citizen puts on a spare from their own pack,
//! if they came with one (at home, when it hangs in a wardrobe), or else a
//! free set from the colony's stock, and one with nothing left to wear goes
//! ragged and unhappy. Leather sets are warm; people who arrive at a site
//! with snow come in leather.

use super::{CitizenId, ItemKind, World, Worn};
use crate::{Quality, Rng, material};

const DRESS_SALT: u64 = 0x31c7_a5d2_0e94_b6f3;

/// Days a new set lasts.
pub const CLOTHES_DAYS: u16 = 60;
/// Days left at which a citizen looks for a new set.
pub const REPLACE_AT: u16 = 8;
/// Days left at which the set counts as tattered.
pub const TATTERED_AT: u16 = 3;
/// Spare sets in the pack of someone who arrives: with the set they have
/// on, clothes for nearly two years.
pub const ARRIVAL_SPARES: usize = 5;

impl World {
    /// Days of wear a citizen has left in their clothes.
    pub fn clothes_left(&self, cid: CitizenId) -> u16 {
        self.citizens.get(cid).map_or(0, |c| c.clothes)
    }

    /// Whether the citizen's clothes keep out the cold.
    pub fn clad_warm(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .is_some_and(|c| c.clad == material::LEATHER)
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
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        c.clad = made_of;
        c.clothes = worn as u16;
        c.pack = vec![
            Worn {
                kind: ItemKind::Clothes,
                material: made_of,
                quality: Quality::Plain,
            };
            ARRIVAL_SPARES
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

    /// Citizens who are due a new set.
    pub fn due_clothes_count(&self) -> usize {
        self.citizens
            .iter()
            .filter(|(_, c)| c.clothes <= REPLACE_AT)
            .count()
    }

    /// Spare sets lying in the colony, cloth or leather.
    pub fn spare_clothes(&self) -> usize {
        [material::CLOTH, material::LEATHER]
            .iter()
            .map(|&m| self.item_count(ItemKind::Clothes, m))
            .sum()
    }

    /// Puts on a spare set from the citizen's pack, if there is one.
    pub(super) fn change_from_pack(&mut self, cid: CitizenId) -> bool {
        let Some(c) = self.citizens.get_mut(cid) else {
            return false;
        };
        let Some(set) = c.pack.pop() else {
            return false;
        };
        c.clothes = CLOTHES_DAYS;
        c.clad = set.material;
        true
    }

    /// One day's wear. Citizens due a set take a free one, in id order.
    /// Those with a spare in their wardrobe change when they next wake at
    /// home, but go in tatters for it no longer than anyone.
    pub(super) fn wear_clothes(&mut self) {
        let mut spare = self.free_clothes();
        let ids: Vec<CitizenId> = self.citizens.iter().map(|(id, _)| id).collect();
        for id in ids {
            let c = self.citizens.get_mut(id).expect("listed");
            c.clothes = c.clothes.saturating_sub(1);
            if c.clothes > REPLACE_AT {
                continue;
            }
            let can_wait = !c.pack.is_empty() && c.clothes > TATTERED_AT;
            if can_wait && self.hangs_clothes(id) || self.change_from_pack(id) {
                continue;
            }
            if let Some(item) = spare.pop() {
                let made_of = self.items.get(item).expect("listed").material;
                let c = self.citizens.get_mut(id).expect("listed");
                c.clothes = CLOTHES_DAYS;
                c.clad = made_of;
                self.lift_item(item);
                self.items.remove(item);
            }
        }
    }

    /// Free sets, the first to take last.
    fn free_clothes(&self) -> Vec<crate::ItemId> {
        let used = self.items_in_use();
        let mut out: Vec<crate::ItemId> = self
            .items
            .iter()
            .filter(|(id, i)| {
                i.kind == ItemKind::Clothes && i.carrier.is_none() && !used.contains(id)
            })
            .map(|(id, _)| id)
            .collect();
        out.reverse();
        out
    }

    pub(super) fn hash_clothes(&self, h: &mut super::Fnv) {
        for (_, c) in self.citizens.iter() {
            h.write(u64::from(c.clothes) | u64::from(c.clad) << 16);
            for set in &c.pack {
                h.write(u64::from(set.material));
            }
        }
    }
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
            assert!(!w.clad_warm(id));
            assert_eq!(w.citizens.get(id).unwrap().clad, material::CLOTH);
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
            assert_eq!(w.pack_sets(id), ARRIVAL_SPARES);
            assert!(w.clad_warm(id));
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
            assert_eq!(w.pack_sets(id), ARRIVAL_SPARES);
            assert!(w.clad_warm(id));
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
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.pack_sets(id), ARRIVAL_SPARES);
        assert!(back.clad_warm(id));
        assert_eq!(back.state_hash(), w.state_hash());
    }
}
