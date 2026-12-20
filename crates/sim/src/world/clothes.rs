//! Clothes. Each citizen wears one set that wears out a day at a time.
//! When it is nearly gone the citizen puts on a free set from the colony's
//! stock, and one with nothing left to wear goes ragged and unhappy.

use super::{CitizenId, ItemKind, World};
use crate::material;

/// Days a new set lasts.
pub const CLOTHES_DAYS: u16 = 30;
/// Days left at which a citizen looks for a new set.
pub const REPLACE_AT: u16 = 8;
/// Days left at which the set counts as tattered.
pub const TATTERED_AT: u16 = 3;

impl World {
    /// Days of wear a citizen has left in their clothes.
    pub fn clothes_left(&self, cid: CitizenId) -> u16 {
        self.citizens.get(cid).map_or(0, |c| c.clothes)
    }

    /// Citizens whose clothes are tattered or gone.
    pub fn tattered_count(&self) -> usize {
        self.citizens
            .iter()
            .filter(|(_, c)| c.clothes <= TATTERED_AT)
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

    /// One day's wear. Citizens due a set take a free one, in id order.
    pub(super) fn wear_clothes(&mut self) {
        let mut spare = self.free_clothes();
        let ids: Vec<CitizenId> = self.citizens.iter().map(|(id, _)| id).collect();
        for id in ids {
            let c = self.citizens.get_mut(id).expect("listed");
            c.clothes = c.clothes.saturating_sub(1);
            if c.clothes <= REPLACE_AT
                && let Some(item) = spare.pop()
            {
                c.clothes = CLOTHES_DAYS;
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
            h.write(u64::from(c.clothes));
        }
    }
}
