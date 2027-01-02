//! Ley charge and caster strain (see 05). The colony's region holds a pool
//! of charge that every caster shares; each cast spends one. A caster
//! builds strain with each cast and sheds it on rest days. Strain is the
//! caster's body and nerve, apart from mood stress (see [`super::mood`]).

use super::{CitizenId, World};
use crate::arcane::{CastBlock, ROT, SchoolId, WARDINGS};
use crate::{DAY_TICKS, Death, Rng, magic, material as m};

/// Ticks between ley passes: the pool refills and rest days count once a
/// day, off the day-turn tick.
pub const LEY_PERIOD: u64 = DAY_TICKS;
/// Where in the period the pass falls.
pub(super) const LEY_BEAT: u64 = 17;
/// Charge a cast takes.
pub const CAST_CHARGE: u16 = 1;
/// Charge the pool regains each day, up to its size.
const REFILL_PER_DAY: u16 = 1;
/// Charge one focus gem holds beyond the ley.
pub const FOCUS_CHARGE: u16 = 10;
/// Strain at which a caster can cast no more.
pub const MAX_STRAIN: u8 = 100;
/// Below this strain a cast never hurts.
pub const SAFE_STRAIN: u8 = 40;
/// Injury chance in percent at [`MAX_STRAIN`].
const TOP_RISK: u32 = 25;
/// Strain beyond this taints the land.
pub const TAINT_STRAIN: u8 = 80;
const STRAIN_SALT: u64 = 0x5be0_cd19_137e_2179;
/// Damage of the bruise a strained cast leaves.
const STRAIN_DAMAGE: u8 = 2;

/// A caster's strain.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Strain {
    /// 0 to [`MAX_STRAIN`].
    pub level: u8,
    /// Cast today, so the day does not count as rest.
    pub cast_today: bool,
}

/// The shared charge of the colony's region.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Charge {
    /// Charge left to cast with.
    pub now: u16,
    /// What the pool refills to: ley strength plus focus gems.
    pub size: u16,
    /// The region's corruption, 0 to 100, moved by casters.
    pub corruption: u8,
    /// A Wardings cast was made today, which cures corruption.
    pub warded_today: bool,
}

/// Chance in percent that a cast at `strain` injures the caster.
pub fn injury_percent(strain: u8) -> u32 {
    if strain <= SAFE_STRAIN {
        return 0;
    }
    let over = u32::from(strain.min(MAX_STRAIN) - SAFE_STRAIN);
    over * TOP_RISK / u32::from(MAX_STRAIN - SAFE_STRAIN)
}

/// Why a cast is held back by charge or strain, if it is.
pub fn limit_blocks(charge: u16, strain: u8) -> Vec<CastBlock> {
    let mut blocks = Vec::new();
    if charge < CAST_CHARGE {
        blocks.push(CastBlock::NoCharge);
    }
    if strain >= MAX_STRAIN {
        blocks.push(CastBlock::TooStrained);
    }
    blocks
}

impl Charge {
    /// A full pool for a region of `ley` strength and `corruption`.
    pub fn for_region(ley: u8, corruption: u8) -> Charge {
        Charge {
            now: u16::from(ley),
            size: u16::from(ley),
            corruption,
            warded_today: false,
        }
    }

    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        h.write(u64::from(self.now) | u64::from(self.size) << 16);
        h.write(u64::from(self.corruption) | u64::from(self.warded_today) << 8);
    }
}

impl World {
    /// The charge the colony's region has, for the UI.
    pub fn charge(&self) -> Charge {
        self.charge
    }

    /// Strain of a citizen, 0 to 100.
    pub fn strain_of(&self, cid: CitizenId) -> u8 {
        self.citizens.get(cid).map_or(0, |c| c.strain.level)
    }

    /// Every reason charge or strain stops `cid` casting; empty means
    /// neither does. Aptitude and schooling are [`crate::cast_blocks`].
    pub fn limit_blocks(&self, cid: CitizenId) -> Vec<CastBlock> {
        limit_blocks(self.charge.now, self.strain_of(cid))
    }

    /// Spends charge and builds `cost` strain for a cast of `school`. This
    /// is the seam for spells, and the only way charge is spent. Fails
    /// with the first limit when the pool or the caster has nothing left.
    pub fn spend_charge(
        &mut self,
        cid: CitizenId,
        school: SchoolId,
        cost: u8,
    ) -> Result<(), CastBlock> {
        self.spend_spell(cid, school, CAST_CHARGE, cost)
    }

    /// [`Self::spend_charge`] for a spell that takes `charge` from the pool.
    pub(super) fn spend_spell(
        &mut self,
        cid: CitizenId,
        school: SchoolId,
        charge: u16,
        cost: u8,
    ) -> Result<(), CastBlock> {
        if let Some(&block) = self.limit_blocks(cid).first() {
            return Err(block);
        }
        if self.charge.now < charge {
            return Err(CastBlock::NoCharge);
        }
        self.charge.now -= charge;
        let Some(c) = self.citizens.get_mut(cid) else {
            return Err(CastBlock::NoAptitude);
        };
        c.strain.level = c.strain.level.saturating_add(cost).min(MAX_STRAIN);
        c.strain.cast_today = true;
        let strain = c.strain.level;
        if school == WARDINGS {
            self.charge.warded_today = true;
        }
        if school == ROT || strain > TAINT_STRAIN {
            self.charge.corruption = (self.charge.corruption + 1).min(100);
            self.taint_citizen(cid, 1);
        }
        self.maybe_injure_caster(cid, strain);
        Ok(())
    }

    fn maybe_injure_caster(&mut self, cid: CitizenId, strain: u8) {
        let mut rng = Rng::mixed(self.tick ^ STRAIN_SALT ^ u64::from(cid.index()).rotate_left(21));
        if u32::from(rng.next_u64() as u8) % 100 < injury_percent(strain) {
            self.bruise_citizen(cid, STRAIN_DAMAGE, Death::Strained);
        }
    }

    /// The daily pass: the pool refills, rest days ease strain, and
    /// Wardings cure a point of corruption.
    pub(super) fn run_ley(&mut self) {
        let focus = self.focus_gems();
        let size = self.ley_strength() + focus * FOCUS_CHARGE;
        self.charge.size = size;
        self.charge.now = (self.charge.now + REFILL_PER_DAY).min(size);
        if self.charge.warded_today {
            self.charge.corruption = self.charge.corruption.saturating_sub(1);
        }
        self.charge.warded_today = false;
        for index in 0..self.citizens.slot_count() {
            let Some(id) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(id).expect("live");
            if !c.strain.cast_today {
                c.strain.level = c.strain.level.saturating_sub(1);
            }
            c.strain.cast_today = false;
        }
    }

    fn ley_strength(&self) -> u16 {
        u16::from(self.world_map.ley)
    }

    /// Gems of tier 3 or more that hold magic: a focus stores charge.
    fn focus_gems(&self) -> u16 {
        let gems = [m::SAPPHIRE, m::RUBY, m::DIAMOND];
        self.items
            .iter()
            .filter(|(_, i)| {
                i.magic.is_some()
                    && (gems.contains(&i.material) || m::ash_kind(i.material).is_some())
                    && magic::material_tier(i.material) >= 3
            })
            .count() as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::body::{BodyPart, Wound};
    use crate::{Command, Event, Map, Pos, World};

    #[test]
    fn a_strain_injury_that_kills_is_logged_as_strained_and_starts_no_recovery() {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.set_migration(false);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(3, 3, 10),
        });
        w.step();
        let cid = w.citizens.iter().map(|(id, _)| id).next().unwrap();
        for part in [
            BodyPart::Head,
            BodyPart::Torso,
            BodyPart::Arm,
            BodyPart::Leg,
        ] {
            w.citizens
                .get_mut(cid)
                .unwrap()
                .body
                .hurt_part(part, Wound::Break, 5);
        }
        w.events.clear();
        for tick in 0..400 {
            w.tick = tick;
            w.maybe_injure_caster(cid, MAX_STRAIN);
            if w.citizens.get(cid).is_none() {
                break;
            }
        }
        assert!(w.citizens.get(cid).is_none(), "an injury landed");
        let causes: Vec<_> = w
            .events()
            .iter()
            .filter_map(|e| match e {
                Event::CitizenDied { cause, .. } => Some(*cause),
                _ => None,
            })
            .collect();
        assert_eq!(causes, [Death::Strained]);
        assert_eq!(w.recovery_days_left(), 0);
    }

    #[test]
    fn a_cast_at_full_strain_injures_exactly_when_the_roll_is_under_the_risk() {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.set_migration(false);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(3, 3, 10),
        });
        w.step();
        let cid = w.citizens.iter().map(|(id, _)| id).next().unwrap();
        let risk = injury_percent(MAX_STRAIN);
        let (mut hurt, mut at_risk) = (0, 0);
        for tick in 0..2000 {
            w.tick = tick;
            w.citizens.get_mut(cid).unwrap().body = Default::default();
            w.maybe_injure_caster(cid, MAX_STRAIN);
            let roll = Rng::mixed(tick ^ STRAIN_SALT ^ u64::from(cid.index()).rotate_left(21))
                .next_u64() as u8;
            let roll = u32::from(roll) % 100;
            at_risk += u32::from(roll == risk);
            let injured = !w.citizens.get(cid).unwrap().body.is_whole();
            assert_eq!(injured, roll < risk, "tick {tick}, roll {roll}");
            hurt += u32::from(injured);
        }
        assert!(at_risk > 0, "a roll landed on the risk itself");
        assert!(hurt > 0 && hurt < 2000);
    }
}
