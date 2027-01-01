//! Skills: one per labor, level 0 to 20, learned by doing that labor's
//! work. A citizen keeps their skills for life.
//!
//! Every tick of work earns one point of experience. At a labor, going from
//! level n to n+1 costs about 10/3 * (n+1)^2 points: level 10 takes 1,281 in
//! all (a year or so of steady work) and level 20 takes 9,562. Fighting and
//! arcane earn far less, so they cost 40 * (n+1) instead.
//!
//! Work takes `base * slow / (100 + 3 * level)` ticks, rounded up and at
//! least 1, where `slow` is 100 for anyone under old age (70 for men). So level 10 works
//! 30% faster, level 20 about 38% faster. Elders work
//! slower: for men `slow` is 125 at 70 and rises 2 a year to 160 (the other
//! folk climb over their own old age), so an elder of
//! level 0 takes a quarter longer than an adult. Crafting skill also
//! lifts the quality of what is made (see [`shift_roll`]).

use crate::{Folk, Labors, PersonId, Rng};

pub const MAX_LEVEL: u8 = 20;
/// Levels the First Star lifts the wearer's best skill, up to [`MAX_LEVEL`].
pub const RING_BOOST: u8 = 5;
const STUDY_STEP: u16 = 40;
/// Skills from the years: a person gets one level per two years past 10.
pub(crate) const LEARNING_AGE: i32 = 10;
const SKILLED_LABORS: usize = 3;
const SKILL_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;
/// The labors in skill order, one per labor bit.
pub const LABORS: [Labors; 11] = [
    Labors::MINING,
    Labors::HAULING,
    Labors::BUILDING,
    Labors::CRAFTING,
    Labors::WOODCUTTING,
    Labors::HUNTING,
    Labors::FARMING,
    Labors::TAMING,
    Labors::WRITING,
    Labors::SMITHING,
    Labors::MEDICINE,
];

/// Experience from `level` to the next at a labor.
fn labor_step(level: u8) -> u16 {
    let next = u16::from(level) + 1;
    10 * next * next / 3
}

/// Experience from `level` to the next at fighting and arcane.
fn study_step(level: u8) -> u16 {
    STUDY_STEP * (u16::from(level) + 1)
}

/// Which of the labor slots `labor` is (the position in [`LABORS`]).
pub fn labor_index(labor: Labors) -> usize {
    labor.bits().trailing_zeros() as usize
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Skills {
    level: [u8; 11],
    /// Experience toward the next level.
    xp: [u16; 11],
    /// Fighting is no labor, so it keeps its own level and experience.
    fighting: u8,
    fighting_xp: u16,
    /// The tenth slot: Arcane, learned only by those with aptitude.
    arcane: u8,
    arcane_xp: u16,
    /// The labor the First Star lifts and holds, as its slot plus one; 0 when
    /// the ring is not worn.
    ring: u8,
    /// Levels worn magic adds per labor and to fighting; see [`crate::Magic`].
    charm: [u8; 11],
    fighting_charm: u8,
}

impl Skills {
    /// What a person of `age` knows from their years: one level per two
    /// years past 10, spread 50/30/20 over three labors drawn from the
    /// person and the world seed, none above level 20.
    pub fn from_years(world_seed: u64, person: PersonId, age: i32) -> Skills {
        let mut skills = Skills::default();
        let mut budget = ((age - LEARNING_AGE) / 2).max(0) as u32;
        if budget == 0 {
            return skills;
        }
        let mut rng = Rng::mixed(world_seed ^ u64::from(person).rotate_left(21) ^ SKILL_SALT);
        let mut free: Vec<usize> = (0..LABORS.len()).collect();
        let shares = [50, 30, 20];
        let total = budget;
        for (i, share) in shares.iter().enumerate().take(SKILLED_LABORS) {
            let pick = rng.next_u64() as usize % free.len();
            let labor = free.swap_remove(pick);
            let levels = if i + 1 == SKILLED_LABORS {
                budget
            } else {
                total * share / 100
            };
            let levels = levels.min(u32::from(MAX_LEVEL)).min(budget);
            skills.level[labor] = levels as u8;
            budget -= levels;
        }
        skills
    }

    /// Every level added up.
    pub fn total(&self) -> u32 {
        self.level.iter().map(|&l| u32::from(l)).sum()
    }

    fn index(labor: Labors) -> usize {
        labor_index(labor)
    }

    /// The level at work, with the ring's lift when it is this labor and
    /// the lift of worn magic.
    pub fn level(&self, labor: Labors) -> u8 {
        let i = Self::index(labor);
        let ring = if usize::from(self.ring) == i + 1 {
            RING_BOOST
        } else {
            0
        };
        (self.level[i] + ring + self.charm[i]).min(MAX_LEVEL)
    }

    /// What worn magic adds to `labor`, as set by [`Skills::set_charm`].
    pub fn charm(&self, labor: Labors) -> u8 {
        self.charm[Self::index(labor)]
    }

    /// Sets the levels worn magic adds to `labor` (none to take it off).
    pub fn set_charm(&mut self, labor: Labors, levels: u8) {
        self.charm[Self::index(labor)] = levels;
    }

    pub fn set_fighting_charm(&mut self, levels: u8) {
        self.fighting_charm = levels;
    }

    /// The labor the First Star lifts and holds, while it is worn.
    pub fn ring_labor(&self) -> Option<Labors> {
        usize::from(self.ring).checked_sub(1).map(|i| LABORS[i])
    }

    pub fn set_ring_labor(&mut self, labor: Option<Labors>) {
        self.ring = labor.map_or(0, |l| Self::index(l) as u8 + 1);
    }

    /// Their best labor still short of the top, earned level only; the
    /// first of equals in labor order.
    pub fn best_unmaxed(&self) -> Option<Labors> {
        let mut best: Option<(usize, u8)> = None;
        for (i, &level) in self.level.iter().enumerate() {
            if level > 0 && level < MAX_LEVEL && best.is_none_or(|(_, b)| level > b) {
                best = Some((i, level));
            }
        }
        best.map(|(i, _)| LABORS[i])
    }

    /// Every skill is at the top by earned level, the ring's lift not
    /// counted. Arcane counts only for one with the gift, who alone can
    /// raise it.
    pub fn all_maxed(&self, gifted: bool) -> bool {
        self.level.iter().all(|&l| l >= MAX_LEVEL)
            && self.fighting >= MAX_LEVEL
            && (!gifted || self.arcane >= MAX_LEVEL)
    }

    /// Sets the level of the labor at `index` of [`LABORS`], its experience
    /// starting over.
    pub fn set_level(&mut self, index: usize, level: u8) {
        if let Some(l) = self.level.get_mut(index) {
            *l = level.min(MAX_LEVEL);
            self.xp[index] = 0;
        }
    }

    /// One tick of work at `labor` earns a point.
    pub fn practice(&mut self, labor: Labors) {
        let i = Self::index(labor);
        if self.level[i] >= MAX_LEVEL {
            return;
        }
        self.xp[i] += 1;
        if self.xp[i] >= labor_step(self.level[i]) {
            self.xp[i] = 0;
            self.level[i] += 1;
        }
    }

    /// What a book adds to `labor`: as many ticks of practice as `points`,
    /// none at an earned level of `cap` or more.
    pub(crate) fn study(&mut self, labor: Labors, points: u32, cap: u8) {
        for _ in 0..points {
            if self.level[Self::index(labor)] < cap {
                self.practice(labor);
            }
        }
    }

    /// Carries labor experience saved on the old curve, the one fighting and
    /// arcane still use, over to the new one: levels stay, and each labor
    /// keeps the same share of the way to its next.
    pub(crate) fn rescale_labor_experience(&mut self) {
        for (xp, &level) in self.xp.iter_mut().zip(&self.level) {
            let kept = u32::from(*xp) * u32::from(labor_step(level));
            *xp = (kept / u32::from(study_step(level))) as u16;
        }
    }

    /// A book lifts the earned level of `labor` by up to `gain`, but not
    /// past `cap`. Returns the levels gained, 0 when already at the cap.
    pub fn teach(&mut self, labor: Labors, gain: u8, cap: u8) -> u8 {
        let i = Self::index(labor);
        let to = self.level[i].saturating_add(gain).min(cap.min(MAX_LEVEL));
        let got = to.saturating_sub(self.level[i]);
        self.level[i] += got;
        got
    }

    /// Fighting at the blow, with the lift of worn magic.
    pub fn fighting(&self) -> u8 {
        (self.fighting + self.fighting_charm).min(MAX_LEVEL)
    }

    /// Every craft and fighting at the top but not arcane, for tests of a
    /// Keeper without the gift.
    #[cfg(test)]
    pub(crate) fn max_crafts(&mut self) {
        self.level = [MAX_LEVEL; 11];
        self.fighting = MAX_LEVEL;
    }

    /// Every level at the top, for tests that need a Keeper.
    #[cfg(test)]
    pub(crate) fn max_everything(&mut self) {
        self.level = [MAX_LEVEL; 11];
        self.fighting = MAX_LEVEL;
        self.arcane = MAX_LEVEL;
    }

    /// Every craft at `level` and the arcane skill at `arcane`, so a gifted
    /// citizen can cast. For the soak.
    pub fn raise_for_tests(&mut self, level: u8, arcane: u8) {
        self.level = [level.min(MAX_LEVEL); 11];
        self.arcane = arcane.min(MAX_LEVEL);
    }

    /// One blow struck earns a point of fighting.
    pub fn practice_fighting(&mut self) {
        if self.fighting >= MAX_LEVEL {
            return;
        }
        self.fighting_xp += 1;
        if self.fighting_xp >= study_step(self.fighting) {
            self.fighting_xp = 0;
            self.fighting += 1;
        }
    }

    pub fn arcane(&self) -> u8 {
        self.arcane
    }

    /// One tick of study earns a point of arcane skill, but only for a
    /// person with aptitude.
    pub fn practice_arcane(&mut self, aptitude: bool) {
        if !aptitude || self.arcane >= MAX_LEVEL {
            return;
        }
        self.arcane_xp += 1;
        if self.arcane_xp >= study_step(self.arcane) {
            self.arcane_xp = 0;
            self.arcane += 1;
        }
    }

    /// Their best skills, highest first, ties in labor order, skipping
    /// level 0.
    pub fn best(&self, count: usize) -> Vec<(Labors, u8)> {
        let mut all: Vec<(Labors, u8)> = LABORS
            .iter()
            .map(|&l| (l, self.level(l)))
            .filter(|&(_, level)| level > 0)
            .collect();
        all.sort_by_key(|&(_, level)| std::cmp::Reverse(level));
        all.truncate(count);
        all
    }

    /// Mixes into the state hash.
    pub fn hash_word(&self) -> u64 {
        let mut h = 0u64;
        for i in 0..LABORS.len() {
            h = h.rotate_left(8) ^ u64::from(self.level[i]) ^ u64::from(self.xp[i]) << 40;
        }
        h = h.rotate_left(8) ^ u64::from(self.fighting) ^ u64::from(self.fighting_xp) << 40;
        h.rotate_left(8)
            ^ u64::from(self.arcane)
            ^ u64::from(self.arcane_xp) << 40
            ^ u64::from(self.ring) << 56
            ^ self
                .charm
                .iter()
                .fold(u64::from(self.fighting_charm), |h, &c| {
                    h.rotate_left(5) ^ u64::from(c)
                })
    }
}

/// Ticks a piece of work of `base` ticks takes for `level`, for a folk
/// and age.
pub fn work_ticks(base: u32, level: u8, who: Option<(Folk, i32)>) -> u32 {
    let slow = who.map_or(100, |(folk, age)| slowness(folk, age));
    (base * slow).div_ceil(100 + 3 * u32::from(level)).max(1)
}

/// Percent of the usual time an age takes: 100 under old age, then 125
/// and two more a year up to 160, for men; the others take the same
/// climb over their own old age.
pub fn slowness(folk: Folk, age: i32) -> u32 {
    let old = folk.old_age();
    if age < old {
        100
    } else {
        let years_old = (age - old) as u32 * 70 / old as u32;
        (125 + 2 * years_old).min(160)
    }
}

/// Lifts a quality roll of `0..100` by crafting skill: one point a
/// level, so level 20 adds 20 and the roll stays under 100.
pub fn shift_roll(roll: u32, level: u8) -> u32 {
    (roll + u32::from(level)).min(99)
}

/// The skill's name for a labor, as a person is called by it.
pub fn trade(labor: Labors) -> &'static str {
    match labor {
        Labors::MINING => "Miner",
        Labors::HAULING => "Hauler",
        Labors::BUILDING => "Builder",
        Labors::CRAFTING => "Crafter",
        Labors::WOODCUTTING => "Woodcutter",
        Labors::HUNTING => "Hunter",
        Labors::FARMING => "Farmer",
        Labors::WRITING => "Scribe",
        Labors::SMITHING => "Smith",
        Labors::MEDICINE => "Doctor",
        _ => "Tamer",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points of work until `level` rises, from none at it.
    fn points_to_rise(level: u8, practice: fn(&mut Skills), read: fn(&Skills) -> u8) -> u32 {
        let mut s = Skills {
            level: [level; 11],
            fighting: level,
            arcane: level,
            ..Skills::default()
        };
        let mut points = 0;
        while read(&s) == level {
            practice(&mut s);
            points += 1;
        }
        points
    }

    fn mine(s: &mut Skills) {
        s.practice(Labors::MINING);
    }

    fn mining(s: &Skills) -> u8 {
        s.level[0]
    }

    #[test]
    fn a_labor_level_costs_ten_thirds_of_the_square_of_the_next() {
        let mut total = 0;
        for level in 0..MAX_LEVEL {
            let next = u32::from(level) + 1;
            let points = points_to_rise(level, mine, mining);
            assert_eq!(points, 10 * next * next / 3, "level {level}");
            total += points;
            let want = match level + 1 {
                5 => 182,
                10 => 1_281,
                15 => 4_130,
                20 => 9_562,
                _ => continue,
            };
            assert_eq!(total, want, "to level {next}");
        }
    }

    #[test]
    fn fighting_and_arcane_keep_the_straight_line() {
        for level in 0..MAX_LEVEL {
            let want = 40 * (u32::from(level) + 1);
            let fought = points_to_rise(level, Skills::practice_fighting, |s| s.fighting);
            let studied = points_to_rise(level, |s| s.practice_arcane(true), |s| s.arcane);
            assert_eq!((fought, studied), (want, want), "level {level}");
        }
    }

    #[test]
    fn old_experience_carries_over_with_no_level_gained_or_lost() {
        for level in [0u8, 1, 4, 8, 11, 12, 15, 19] {
            let old = study_step(level);
            for had in [0, 1, old / 4, old / 2, old - 1] {
                let mut s = Skills {
                    level: [level; 11],
                    xp: [had; 11],
                    ..Skills::default()
                };
                (s.fighting, s.fighting_xp) = (level, had);
                (s.arcane, s.arcane_xp) = (level, had);
                s.rescale_labor_experience();
                assert_eq!((s.level, s.fighting, s.arcane), ([level; 11], level, level));
                assert_eq!((s.fighting_xp, s.arcane_xp), (had, had));
                let step = labor_step(level);
                assert!(s.xp.iter().all(|&xp| xp < step), "{level} {had}");
                let share = |xp: u16, of: u16| f64::from(xp) / f64::from(of);
                let drift = share(had, old) - share(s.xp[0], step);
                assert!(
                    (0.0..1.0 / f64::from(step)).contains(&drift),
                    "{level} {had}"
                );
                mine(&mut s);
                let rose = u8::from(s.xp[0] == 0);
                assert_eq!(s.level[0], level + rose);
                assert!(rose == 0 || had == old - 1 || step < 8, "{level} {had}");
            }
        }
    }

    #[test]
    fn a_maxed_labor_has_nothing_to_carry_over() {
        let mut s = Skills {
            level: [MAX_LEVEL; 11],
            ..Skills::default()
        };
        s.rescale_labor_experience();
        assert_eq!((s.level, s.xp), ([MAX_LEVEL; 11], [0; 11]));
    }

    fn skilled() -> Skills {
        let mut s = Skills::default();
        s.raise_for_tests(7, 3);
        s
    }

    #[test]
    fn level_adds_earned_ring_and_worn_magic_and_stops_at_the_top() {
        let mut s = skilled();
        let mining = Labors::MINING;
        assert_eq!(s.level(mining), 7);
        s.set_charm(mining, 2);
        assert_eq!(s.level(mining), 9);
        s.set_ring_labor(Some(mining));
        assert_eq!(s.level(mining), 7 + RING_BOOST + 2);
        assert_eq!(s.level(Labors::BUILDING), 7, "only that labor");
        s.set_charm(mining, 9);
        assert_eq!(s.level(mining), MAX_LEVEL);
    }

    #[test]
    fn charm_reads_back_what_was_set_for_that_labor_only() {
        let mut s = skilled();
        for (n, &l) in LABORS.iter().enumerate() {
            s.set_charm(l, n as u8 + 1);
        }
        for (n, &l) in LABORS.iter().enumerate() {
            assert_eq!(s.charm(l), n as u8 + 1, "{l:?}");
        }
        s.set_charm(Labors::MINING, 0);
        assert_eq!(s.charm(Labors::MINING), 0);
    }

    #[test]
    fn the_hash_sees_every_worn_charm_and_the_fighting_charm() {
        for base in [Skills::default(), skilled()] {
            let mut seen = std::collections::HashSet::new();
            assert!(seen.insert(base.hash_word()));
            for slot in 0..=LABORS.len() {
                for power in 1..=4u8 {
                    let mut s = base;
                    match LABORS.get(slot) {
                        Some(&l) => s.set_charm(l, power),
                        None => s.set_fighting_charm(power),
                    }
                    assert!(seen.insert(s.hash_word()), "slot {slot} power {power}");
                }
            }
        }
    }

    #[test]
    fn the_hash_keeps_a_charm_that_overlaps_the_bits_of_an_earlier_one() {
        let hash = |first, second| {
            let mut s = Skills::default();
            s.set_charm(LABORS[0], first);
            s.set_charm(LABORS[1], second);
            s.hash_word()
        };
        assert_ne!(hash(1, 32), hash(0, 32));
    }
}
