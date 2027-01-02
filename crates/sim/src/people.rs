//! The register of people: everyone in the world with a name, parents and
//! a life. The genesis set has no parents; everyone else descends from it
//! through a lineage pass run a year at a time when the world is made.
//! Everyone has a home, a town or the colony; people mostly pair with
//! someone of their own town and children are born at their mother's.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::atlas::hash;
use crate::history::{Happened, History, StarHands};
use crate::names::{self, Role, Tongue};
use crate::settlement::{Faction, FactionId, SettlementId, SuccessionLaw};
use crate::skills::{LEARNING_AGE, Skills};
use crate::{Labors, Rng};

pub type PersonId = u32;

/// People in the genesis set of each town, half of them women.
pub const GENESIS_PER_TOWN: u32 = 30;
/// Couples in a hundred whose children take a surname new to them both, and
/// a hybrid of their two surnames.
const NEW_SURNAME: u32 = 5;
const HYBRID_SURNAME: u32 = 25;
/// Elves at year 0, shared by the elf towns in place of
/// [`GENESIS_PER_TOWN`]: so few children would leave a realm of ten
/// standing still for centuries.
pub const ELF_GENESIS: u32 = 200;
/// Elves a year-0 elf town is given at most, when worldgen finds room
/// for enough towns: a town of 200 would rally armies no warren can meet,
/// and one this small is not yet crowded enough to send settlers out.
pub const ELF_TOWN_START: u32 = 34;
/// Men at year 0, shared by the realm of Men like the elves, so the two
/// start level.
pub const MEN_GENESIS: u32 = 200;
/// Men a year-0 town of Men is given at most; see [`ELF_TOWN_START`].
pub const MEN_TOWN_START: u32 = 34;
/// Most living wildblood (the three stocks together) there may be for each
/// living man or elf: their births stop at it. Under
/// [`ORCS_PER_MAN_OR_ELF`], since at one for one they still outnumbered the
/// other folks in some worlds.
pub const WILD_PER_MAN_OR_ELF: f32 = 0.5;
/// The same for orcs. Higher than [`WILD_PER_MAN_OR_ELF`]: at a half a
/// world's orcs could die out.
pub const ORCS_PER_MAN_OR_ELF: f32 = 1.0;

/// Whether one more of a folk capped at `ratio`, of `n` living, fits beside
/// `kin` living men and elves.
fn one_more_fits(n: u32, kin: u32, ratio: f32) -> bool {
    (n + 1) as f32 <= ratio * kin as f32
}
/// Share of the children of an elf and a man who are born elves; the rest
/// are half-elves.
pub const ELF_OF_MIXED: f32 = 0.2;
/// Years the lineage pass runs, about ten generations.
pub const HISTORY_YEARS: i32 = 250;
/// The lengths of history worldgen offers, in years.
pub const HISTORY_LENGTHS: [i32; 4] = [50, 125, 250, 500];
/// Three seasons from conception to birth.
pub const PREGNANCY_TICKS: u64 = crate::SEASON_TICKS * 3;
/// Four seasons of 10,000 ticks.
pub const YEAR_TICKS: u64 = crate::SEASON_TICKS * 4;
/// The world steps once a day: 40 days a season (see 14).
pub const DAY_TICKS: u64 = 250;
pub const DAYS_PER_YEAR: u64 = YEAR_TICKS / DAY_TICKS;
/// Living people a town holds before its births slow to nothing.
pub const TOWN_ROOM: usize = 100;
/// Goblins breed this many times faster than their years alone give.
/// The peoples whose numbers the history graph follows.
pub const GRAPHED_FOLK: [Folk; 6] = [
    Folk::Men,
    Folk::Dwarf,
    Folk::Elf,
    Folk::Orc,
    Folk::Goblin,
    Folk::HalfElf,
];

const WARREN_BREEDING: f32 = 0.8;
/// Odds that a search for a partner may end in an elf and a man; the rest
/// of the time an elf looks only among elves and half-elves.
const ELF_WEDS_OUT: f32 = 0.15;
/// Ears an elf man has to give for a child.
pub const EARS: u8 = 2;
/// Yearly odds that a grown elf man chooses to give an ear for a child.
const EAR_CHOICE: f32 = 0.0006;
/// The share of those who gave one ear and would give the last.
const LAST_EAR: f32 = 0.25;
/// Widest age gap between partners, in men's years, stretched over the
/// folk's childhood. An elf and a man may be any years apart.
const MOST_YEARS_APART: i32 = 20;
/// Share of the yearly odds of a child an elf woman with no man takes up
/// alone: elves may conceive without a father if they choose.
const ELF_ALONE: f32 = 0.25;
/// Share of the children of a half-elf and a man who are men.
const HALF_ELF_AND_MAN_HAVE_A_MAN: f32 = 0.75;
/// Share of the children of a half-elf and an elf who are elves.
const HALF_ELF_AND_ELF_HAVE_AN_ELF: f32 = 0.3;
/// What an elf born with no father is said to be born of.
const ELF_SIRES: [&str; 16] = [
    "the north wind",
    "the first frost",
    "the spring rain",
    "the moonlight",
    "the morning mist",
    "the oldest oak",
    "the deep river",
    "the falling snow",
    "the summer storm",
    "the evening star",
    "the turning leaves",
    "the sea foam",
    "the mountain stream",
    "the wild rose",
    "the dawn",
    "the silver birch",
];
/// Share of pairings looked for outside one's own town; the one who
/// pairs away moves to their partner's.
const AWAY_SHARE: f32 = 0.2;
/// Yearly odds that an unpaired adult finds a partner.
pub const PAIRING_CHANCE: f32 = 0.35;
/// Partners tried for each unpaired adult each year.
const PAIRING_TRIES: usize = 12;
/// Share of couples of one sex.
const SAME_SEX_SHARE: f32 = 0.05;
/// Yearly odds of a child for a couple with none, with room to spare.
const BIRTH_CHANCE: f32 = 0.3;
/// Folk who may have more children than this raise big families anyway,
/// and do not strive for two or three.
const SMALL_FAMILY: u32 = 4;
/// Yearly odds that an adult under old age dies early.
const EARLY_DEATH: f32 = 0.004;
/// Yearly odds of dying of age rise by this much each year past old age,
/// for men; other folk stretch the curve over their own old age.
const AGE_DEATH_STEP: f32 = 0.05;
/// An orc seeks death in battle from this share of its old age (nine
/// tenths), which is its life span in the table of 12.
/// Salt for the natural strength of a challenger.
const MIGHT_SALT: u64 = 0x6d69_6768_7421;
/// Natural strength runs from 0 to this, less one: a few years of skill.
const MIGHT_NATURAL: u64 = 12;

const SEEKS_DEATH_SHARE: (i32, i32) = (9, 10);
/// An orc who seeks a death in battle dies of age or illness at this
/// share of the usual odds: it is denied its death in bed only rarely.
pub const DENIED_SHARE: f32 = 0.2;
/// Men's old age, the yardstick the other folk's curves are stretched by.
const MEN_OLD_AGE: i32 = 70;
/// Men's adult age, the yardstick for the ages of childhood.
const MEN_ADULT_AGE: i32 = 16;
/// Years between notes of how many people moved from town to town.
const MOVES_EVERY: i32 = 10;
/// The fewest who moved the same way in those years to be worth a record.
const MOVES_WORTH_NOTING: u16 = 3;

/// Where a person is in their life, by their people's ages (see 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LifeStage {
    Baby,
    Child,
    Adult,
    Elder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Sex {
    Female,
    Male,
}

/// Ancestry stays with a person as they move between homes and factions.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Folk {
    #[default]
    Men,
    Dwarf,
    Elf,
    Orc,
    Goblin,
    StagWildblood,
    HareWildblood,
    BoarWildblood,
    HalfElf,
}

impl Folk {
    /// Age at which a person is grown, from the lifespan table in 12.
    /// Wildblood live as men do.
    pub fn adult_age(self) -> i32 {
        match self {
            Self::Dwarf => 30,
            Self::Elf => 60,
            Self::HalfElf => 20,
            Self::Orc => 12,
            Self::Goblin => 10,
            _ => MEN_ADULT_AGE,
        }
    }

    /// Age at which a person is old (see 12).
    pub fn old_age(self) -> i32 {
        match self {
            Self::Dwarf => 200,
            Self::Elf => 600,
            Self::HalfElf => 180,
            Self::Orc => 50,
            Self::Goblin => 40,
            _ => MEN_OLD_AGE,
        }
    }

    /// Whether a person of this folk and age seeks a death in battle: only
    /// orcs, from nine tenths of their old age.
    pub fn seeks_death(self, age: i32) -> bool {
        self == Self::Orc && age * SEEKS_DEATH_SHARE.1 >= self.old_age() * SEEKS_DEATH_SHARE.0
    }

    /// A men's age of childhood stretched to this folk's years, in
    /// proportion to how soon it is grown.
    fn childhood(self, men_age: i32) -> i32 {
        (men_age * self.adult_age() + MEN_ADULT_AGE / 2) / MEN_ADULT_AGE
    }

    /// Nobody pairs younger.
    pub fn pairing_age(self) -> i32 {
        self.childhood(18)
    }

    /// A child may haul from this age and farm from the next; every other
    /// labor waits for adulthood (see 13).
    pub fn hauling_age(self) -> i32 {
        self.childhood(6)
    }

    pub fn farming_age(self) -> i32 {
        self.childhood(10)
    }

    /// Age from which a person's years count toward skills.
    pub fn learning_age(self) -> i32 {
        self.childhood(LEARNING_AGE)
    }

    /// A woman has no children past this age; in proportion to old age.
    pub fn last_child_age(self) -> i32 {
        (45 * self.old_age() + MEN_OLD_AGE / 2) / MEN_OLD_AGE
    }

    /// Yearly odds of a child for a couple with none: men's odds spread
    /// over this folk's years of bearing, so a short-lived folk has its
    /// children sooner and a long-lived one later.
    pub fn birth_chance(self) -> f32 {
        let men_years = 45 - 18;
        let years = self.last_child_age() - self.pairing_age();
        BIRTH_CHANCE * men_years as f32 / years.max(1) as f32
    }

    /// Most children a couple has (see 12).
    pub fn children_per_family(self) -> u32 {
        match self {
            Self::Dwarf => 4,
            Self::Elf => 2,
            Self::HalfElf => 3,
            Self::Orc => 6,
            Self::Goblin => 8,
            _ => 4,
        }
    }

    /// Yearly odds that an adult under old age dies early, in proportion
    /// to the folk's years so an elf is not worn down by a man's odds.
    pub fn early_death_odds(self) -> f32 {
        EARLY_DEATH * MEN_OLD_AGE as f32 / self.old_age() as f32
    }

    /// Yearly odds of dying of age: nothing under old age, then five
    /// points more each year for men, the same curve stretched over a
    /// longer or shorter old age for the others.
    pub fn age_death_odds(self, age: i32) -> f32 {
        if age < self.old_age() {
            return 0.0;
        }
        let years_old = (age - self.old_age() + 1) as f32;
        years_old * AGE_DEATH_STEP * MEN_OLD_AGE as f32 / self.old_age() as f32
    }

    /// The folk that start a world as one pool shared over their towns
    /// instead of [`GENESIS_PER_TOWN`] each: the pool, and the most a town
    /// is given when worldgen finds room.
    pub fn genesis_pool(self) -> Option<(u32, u32)> {
        match self {
            Self::Elf => Some((ELF_GENESIS, ELF_TOWN_START)),
            Self::Men => Some((MEN_GENESIS, MEN_TOWN_START)),
            _ => None,
        }
    }

    pub fn is_wildblood(self) -> bool {
        matches!(
            self,
            Self::StagWildblood | Self::HareWildblood | Self::BoarWildblood
        )
    }

    /// Whether a person of this folk may pair with one of `other`: each
    /// folk keeps to its own, the three wildblood stocks count as one, and
    /// elves, men and half-elves are the only folk who pair across.
    pub fn pairs_with(self, other: Folk) -> bool {
        self == other || (self.is_wildblood() && other.is_wildblood()) || self.pairs_across(other)
    }

    /// Elves, men and half-elves: the pairs of folk who may be any years
    /// apart.
    fn pairs_across(self, other: Folk) -> bool {
        let kin = |f: Folk| matches!(f, Self::Elf | Self::Men | Self::HalfElf);
        self != other && kin(self) && kin(other)
    }

    /// The folk whose tongue a person speaks and writes: half-elves grow
    /// up speaking the tongue of men.
    pub fn speech(self) -> Folk {
        match self {
            Self::HalfElf => Self::Men,
            folk => folk,
        }
    }

    /// Whether the peoples of the world generally dislike this folk. A seam
    /// only: no opinion system reads it yet (see 14, step 7).
    pub fn disliked(self) -> bool {
        self == Folk::Goblin
    }

    pub const ALL: [Self; 9] = [
        Self::Men,
        Self::Dwarf,
        Self::Elf,
        Self::Orc,
        Self::Goblin,
        Self::StagWildblood,
        Self::HareWildblood,
        Self::BoarWildblood,
        Self::HalfElf,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Men => "Human",
            Self::Dwarf => "Dwarf",
            Self::Elf => "Elf",
            Self::Orc => "Orc",
            Self::Goblin => "Goblin",
            Self::StagWildblood => "Stag wildblood",
            Self::HareWildblood => "Hare wildblood",
            Self::BoarWildblood => "Boar wildblood",
            Self::HalfElf => "Half-elf",
        }
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Allegiance {
    #[default]
    Independent,
    Faction(FactionId),
    Colony,
}

/// Where a person lives.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Home {
    Town(SettlementId),
    Colony,
    /// Walking with a party; the lineage pass leaves them be.
    Road,
}

/// How a person left the living.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Gone {
    Died,
    /// What happens to a baby or child in place of dying. They never
    /// come back.
    SpiritedAway,
}

/// Why a grown person died, as far as the world's own code knows. Colony
/// citizens keep the colony's own `Death`; the rest die offsite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum DeathCause {
    OldAge,
    /// A grown person's early death in the yearly pass.
    Illness,
    /// Fell in a battle against the host of realm `by`.
    Battle {
        by: FactionId,
    },
    /// Struck down by `by`, who took the seat.
    Betrayed {
        by: PersonId,
    },
    /// Killed in a megabeast's ravaging (index into the beast lore).
    Beast {
        beast: u16,
    },
    /// Died when a town dug too deep and the dark came up.
    Demons,
    /// Put to the sword when a colony's party took the warren, by the hero
    /// of the party where one is named.
    Slain {
        by: Option<PersonId>,
    },
    /// Fell when a colony's party took the town.
    Sacked,
    /// Fell on a colony's mission.
    Expedition,
    /// Slain raiding the colony.
    Raiding,
    /// Died in the colony.
    Colony(crate::Death),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Person {
    pub given: String,
    pub family: String,
    pub sex: Sex,
    pub folk: Folk,
    pub allegiance: Allegiance,
    /// Year of birth; the genesis set is born before year 0.
    pub born: i32,
    pub gone: Option<(i32, Gone)>,
    /// Why they died; none for a child spirited away, or when the death
    /// was written without a cause.
    pub cause: Option<DeathCause>,
    pub mother: Option<PersonId>,
    pub father: Option<PersonId>,
    pub partner: Option<PersonId>,
    pub home: Home,
    /// A demon does not age and dies only by violence (see 15, Rulers).
    pub demon: bool,
    /// The warren a goblin's line comes from, wherever they live now; when
    /// that warren's demon dies the line has no more children.
    #[serde(default)]
    pub warren: Option<FactionId>,
}

impl Person {
    pub fn name(&self) -> String {
        format!("{} {}", self.given, self.family)
    }

    /// The tongue the name is in: demons have their own.
    pub fn tongue(&self) -> Tongue {
        if self.demon {
            Tongue::Demon
        } else {
            self.folk.tongue()
        }
    }

    /// What the given and family names mean, as "Aldric means old ruler;
    /// Hollowmere means hollow lake". None when neither has a meaning.
    pub fn name_meaning(&self) -> Option<String> {
        let tongue = self.tongue();
        let parts: Vec<String> = [
            (&self.given, Role::Given(self.sex)),
            (&self.family, Role::Family),
        ]
        .into_iter()
        .filter_map(|(word, role)| {
            let mean = names::meaning(tongue, role, word)?;
            Some(format!("{word} means {mean}"))
        })
        .collect();
        (!parts.is_empty()).then(|| parts.join("; "))
    }

    pub fn alive(&self) -> bool {
        self.gone.is_none()
    }

    pub fn age(&self, year: i32) -> i32 {
        year - self.born
    }

    /// Whether they are an old orc, seeking a death in battle.
    pub fn seeks_death(&self, year: i32) -> bool {
        !self.demon && self.folk.seeks_death(self.age(year))
    }

    pub fn stage(&self, year: i32) -> LifeStage {
        match self.age(year) {
            ..1 => LifeStage::Baby,
            age if age < self.folk.adult_age() => LifeStage::Child,
            age if age < self.folk.old_age() => LifeStage::Adult,
            _ => LifeStage::Elder,
        }
    }

    /// Age as a man would count it for skills: the years of learning
    /// stretched to the folk's adult age, so an elf learns as slowly as
    /// she grows.
    pub fn skill_years(&self, year: i32) -> i32 {
        let age = self.age(year);
        let learning = self.folk.learning_age();
        if age < learning {
            return age;
        }
        LEARNING_AGE + (age - learning) * MEN_ADULT_AGE / self.folk.adult_age()
    }

    /// Whether they are grown and not yet old.
    pub fn in_prime(&self, year: i32) -> bool {
        self.stage(year) == LifeStage::Adult
    }

    pub fn genesis(&self) -> bool {
        self.mother.is_none() && self.father.is_none()
    }

    /// Whether an elf man had them with no mother, for an ear.
    pub fn ear_child(&self) -> bool {
        self.mother.is_none() && self.father.is_some()
    }

    pub(crate) fn parents(&self) -> impl Iterator<Item = PersonId> {
        self.mother.into_iter().chain(self.father)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct StarState {
    holder: PersonId,
    hands: StarHands,
    /// The holder rules an elven realm: the elves have the blessing.
    blessed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Register {
    people: Vec<Person>,
    /// Children each mother has had with her present partner.
    kids: Vec<u32>,
    /// The year it is now.
    pub year: i32,
    /// The world's seed, for what is drawn from a person's id.
    pub seed: u64,
    /// Settlements that are goblin warrens: nobody whose home is one may
    /// be picked as a founder (see 14).
    #[serde(default)]
    pub warrens: Vec<SettlementId>,
    /// Warrens whose demon has been killed: their line has no more children.
    #[serde(default)]
    pub stilled: Vec<FactionId>,
    /// Living goblins a warren holds before its births stop; a town's
    /// room when unset.
    #[serde(default)]
    pub warren_room: Option<usize>,
    /// Most goblins the world holds: the warrens at year 0 times their
    /// room. Camps share it. No limit when unset (older worlds).
    #[serde(default)]
    pub goblin_cap: Option<usize>,
    /// What happened in the world, worldgen and play alike (see 02).
    pub history: History,
    /// Goals, grudges, wars, ruins and great works of the history.
    #[serde(default)]
    pub lore: crate::lore::Lore,
    /// Who holds the First Star (see 05). While the colony has the ring it is an
    /// item (`world/ring.rs`) and this is the last holder before it.
    pub ring: Option<PersonId>,
    /// The holder of the ring died with no heir and the loss is written;
    /// cleared when the ring passes on.
    #[serde(default)]
    pub ring_lost: bool,
    /// Where the ring lies while no one holds it, until a realm takes it
    /// up or the colony brings it home.
    #[serde(default)]
    pub ring_at: Option<SettlementId>,
    /// The colony has the ring; `ring` is then the last holder before it.
    #[serde(default)]
    pub ring_colony: bool,
    /// Where the First Star is, as last weighed; see [`Self::weigh_star`].
    /// Not saved: a load weighs it again, writing nothing.
    #[serde(skip)]
    star: Option<StarState>,
    /// The four single rings of saves before [`Self::rings`], read only to
    /// move them there; see [`Self::adopt_old_rings`].
    #[serde(default)]
    pub(crate) old_rings: [Option<PersonId>; 4],
    #[serde(default)]
    pub(crate) old_magic: [Option<crate::Magic>; 4],
    #[serde(default)]
    pub(crate) old_colony: [bool; 4],
    /// Every lesser ring of the elements, oldest first (see 05). Saved
    /// behind the world, not here, so old saves still read.
    #[serde(skip)]
    pub rings: Vec<crate::LesserRing>,
    /// Wrongs between realms, and with the colony; saved behind the rings.
    #[serde(skip)]
    pub feuds: crate::grievance::Feuds,
    /// Lets the daily look at the rings stop early.
    #[serde(skip)]
    pub(crate) rings_seen: crate::lesser::Seen,
    /// The order of master wizards (see 05).
    #[serde(default)]
    pub order: crate::WizardOrder,
    /// The gods of each people, made with the world (see 10, Religion).
    #[serde(default)]
    pub pantheon: Vec<crate::faith::Deity>,
    /// The dances, poems and music of each people, made with the world.
    #[serde(default)]
    pub arts: Vec<crate::arts::ArtForm>,
    /// People who moved from one town to another since the last note.
    moves: BTreeMap<(SettlementId, SettlementId), u16>,
}

impl Register {
    /// The genesis set, spread over `towns`, and its descendants over
    /// [`HISTORY_YEARS`].
    pub fn lineage(seed: u64, towns: SettlementId) -> Register {
        Self::seeded_lineage(
            seed,
            &vec![(Folk::Men, Allegiance::Independent); usize::from(towns)],
        )
    }

    /// A register with towns of every folk; wildblood are born only beside
    /// enough men and elves.
    #[doc(hidden)]
    pub fn every_folk_for_tests(seed: u64) -> Register {
        let towns: Vec<_> = Folk::ALL
            .into_iter()
            .chain([Folk::Men, Folk::Men, Folk::Elf, Folk::Elf])
            .chain(Folk::ALL)
            .map(|f| (f, Allegiance::Independent))
            .collect();
        Self::seeded_lineage(seed, &towns)
    }

    pub(crate) fn seeded_lineage(seed: u64, towns: &[(Folk, Allegiance)]) -> Register {
        let (mut reg, mut rng) = Register::genesis(seed, towns);
        for _ in 0..HISTORY_YEARS {
            reg.pass_year(&mut rng, &[], &[]);
        }
        reg
    }

    #[cfg(test)]
    pub(crate) fn set_age(&mut self, id: PersonId, age: i32) {
        self.people[id as usize].born = self.year - age;
    }

    #[cfg(test)]
    pub(crate) fn set_folk(&mut self, id: PersonId, folk: Folk) {
        self.people[id as usize].folk = folk;
    }

    #[cfg(test)]
    pub(crate) fn of_people(people: Vec<Person>) -> Register {
        Register {
            kids: vec![0; people.len()],
            people,
            ..Register::default()
        }
    }

    /// Only the genesis set, and the rng to carry on the lineage with.
    pub(crate) fn genesis(seed: u64, towns: &[(Folk, Allegiance)]) -> (Register, Rng) {
        assert!(!towns.is_empty(), "people need a town");
        let mut rng = Rng::mixed(hash(seed, 20, 0, 0));
        let mut reg = Register {
            seed,
            ..Register::default()
        };
        let mut pools: Vec<(Folk, u32, u32)> = [Folk::Men, Folk::Elf]
            .into_iter()
            .filter_map(|folk| {
                let (pool, _) = folk.genesis_pool()?;
                let count = towns.iter().filter(|(f, _)| *f == folk).count() as u32;
                Some((folk, pool, count))
            })
            .collect();
        let mut homes = Vec::new();
        for (town, &(folk, _)) in towns.iter().enumerate() {
            let count = if let Some((_, left, in_towns)) = pools.iter_mut().find(|p| p.0 == folk) {
                let share = left.div_ceil(*in_towns);
                *left -= share;
                *in_towns -= 1;
                share
            } else {
                GENESIS_PER_TOWN
            };
            homes.extend(std::iter::repeat_n(town as SettlementId, count as usize));
        }
        let mut surnames: HashMap<Tongue, (Vec<String>, HashSet<String>)> = HashMap::new();
        for (i, &town) in homes.iter().enumerate() {
            let i = i as u32;
            let (folk, allegiance) = towns[usize::from(town)];
            let sex = if i.is_multiple_of(2) {
                Sex::Female
            } else {
                Sex::Male
            };
            let tongue = folk.tongue();
            let (all, taken) = surnames
                .entry(tongue)
                .or_insert_with(|| (names::families(tongue), HashSet::new()));
            let mut family = names::family(tongue, &mut rng);
            // A name already a founder's is swapped for a free one, drawn on
            // a stream of its own so the rest of the history draws as before.
            if !taken.insert(family.clone()) {
                let mut own = Rng::mixed(hash(seed, 150, i.into(), 0));
                family = names::family_unused(tongue, &mut own, all, taken);
                taken.insert(family.clone());
            }
            let given = names::given(tongue, &mut rng, sex, &family);
            let born = -rng.range_i32(folk.pairing_age(), folk.childhood(35));
            reg.people.push(Person {
                given,
                family,
                sex,
                folk,
                allegiance,
                born,
                gone: None,
                cause: None,
                mother: None,
                father: None,
                partner: None,
                home: Home::Town(town),
                demon: false,
                warren: match (folk, allegiance) {
                    (Folk::Goblin, Allegiance::Faction(f)) => Some(f),
                    _ => None,
                },
            });
            reg.kids.push(0);
        }
        (reg, rng)
    }

    /// One year of deaths, pairings and births for everyone but `kept`,
    /// whose lives a colony runs itself. A ruler in `rulers` never leaves
    /// their seat to follow a partner; the partner comes to them.
    pub fn pass_year(&mut self, rng: &mut Rng, kept: &[PersonId], rulers: &[PersonId]) {
        self.year += 1;
        let year = self.year;
        let free = |id: &PersonId| !kept.contains(id);
        for id in self.living().into_iter().filter(free) {
            let p = &self.people[id as usize];
            let elder = p.stage(year) == LifeStage::Elder;
            let odds = if p.demon {
                0.0
            } else if elder {
                self.age_death_odds_of(id)
            } else if p.stage(year) == LifeStage::Adult && !self.keeps_from_sickness(p.folk) {
                p.folk.early_death_odds()
            } else {
                0.0
            };
            let seeker = p.seeks_death(year) && !rulers.contains(&id);
            let odds = if seeker { odds * DENIED_SHARE } else { odds };
            if rng.chance(odds) {
                self.die(
                    id,
                    if elder {
                        DeathCause::OldAge
                    } else {
                        DeathCause::Illness
                    },
                );
                if seeker {
                    self.history
                        .push(year, Happened::DeniedDeath { person: id });
                }
            }
        }
        let single: Vec<PersonId> = self
            .living()
            .into_iter()
            .filter(|&id| free(&id) && self.single(id))
            .collect();
        let mut by_home: BTreeMap<Home, Vec<PersonId>> = BTreeMap::new();
        for &id in &single {
            by_home
                .entry(self.people[id as usize].home)
                .or_default()
                .push(id);
        }
        let goblins: Vec<PersonId> = single
            .iter()
            .copied()
            .filter(|&id| self.people[id as usize].folk == Folk::Goblin)
            .collect();
        let others: Vec<PersonId> = single
            .iter()
            .copied()
            .filter(|&id| self.people[id as usize].folk != Folk::Goblin)
            .collect();
        for &a in &single {
            // Goblins pair among goblins, so the warrens stay goblin.
            let away = if self.people[a as usize].folk == Folk::Goblin {
                &goblins
            } else {
                &others
            };
            let pool = if rng.chance(AWAY_SHARE) {
                away
            } else {
                &by_home[&self.people[a as usize].home]
            };
            if rng.chance(PAIRING_CHANCE)
                && let Some(b) = self.find_partner(a, pool, rng)
                && !(rulers.contains(&a) && rulers.contains(&b))
            {
                self.pair(a, b);
                if rulers.contains(&b) {
                    self.move_to(a, b);
                } else {
                    self.move_to(b, a);
                }
            }
        }
        let mut living: BTreeMap<Home, usize> = BTreeMap::new();
        for id in self.living() {
            *living.entry(self.people[id as usize].home).or_default() += 1;
        }
        let (warrens, warren_room) = (self.warrens.clone(), self.warren_room);
        let full = |home: Home| match home {
            Home::Town(t) if warrens.contains(&t) => warren_room.unwrap_or(TOWN_ROOM),
            _ => TOWN_ROOM,
        };
        let room = |home: Home| 1.0 - (living[&home] as f32 / full(home) as f32).min(1.0);
        let mut goblins = self
            .living()
            .into_iter()
            .filter(|&id| self.people[id as usize].folk == Folk::Goblin)
            .count();
        let (mut wild, mut orcs, mut kin) = (0u32, 0u32, 0u32);
        for id in self.living() {
            match self.people[id as usize].folk {
                f if f.is_wildblood() => wild += 1,
                Folk::Orc => orcs += 1,
                Folk::Men | Folk::Elf => kin += 1,
                _ => {}
            }
        }
        let mothers: Vec<(PersonId, Option<PersonId>, f32)> = self
            .living()
            .into_iter()
            .filter(free)
            .filter_map(|id| match self.father_for(id) {
                Some(father) => free(&father).then(|| (id, Some(father), self.birth_odds(id))),
                None => self.alone_odds(id).map(|odds| (id, None, odds)),
            })
            .collect();
        for (mother, father, odds) in mothers {
            let goblin = self.people[mother as usize].folk == Folk::Goblin;
            if goblin && self.goblin_cap.is_some_and(|cap| goblins >= cap) {
                continue;
            }
            let kind = self.people[mother as usize].folk;
            if (kind.is_wildblood() && !one_more_fits(wild, kin, WILD_PER_MAN_OR_ELF))
                || (kind == Folk::Orc && !one_more_fits(orcs, kin, ORCS_PER_MAN_OR_ELF))
            {
                continue;
            }
            let home = self.people[mother as usize].home;
            let room = if self.strives(mother) {
                1.0
            } else {
                room(home)
            };
            let lucky = rng.chance(odds * room);
            if living[&home] >= full(home) {
                continue;
            }
            if lucky {
                let child = self.birth(mother, father, rng);
                match self.people[child as usize].folk {
                    Folk::Goblin => goblins += 1,
                    f if f.is_wildblood() => wild += 1,
                    Folk::Orc => orcs += 1,
                    Folk::Men | Folk::Elf => kin += 1,
                    _ => {}
                }
            }
        }
        for id in self.living().into_iter().filter(free) {
            let home = self.people[id as usize].home;
            if self.gives_an_ear(id) && living[&home] < full(home) {
                let mut luck = Rng::mixed(hash(self.seed, 72, i64::from(id), i64::from(year)));
                self.ear_child(id, &mut luck);
                *living.entry(home).or_default() += 1;
            }
        }
        if self.year % MOVES_EVERY == 0 {
            self.note_moves();
        }
    }

    /// Whether the elves have the blessing of the First Star: no full elf
    /// sickens or dies of illness or age.
    pub fn ring_keeps_elves(&self) -> bool {
        self.star.is_some_and(|s| s.blessed)
    }

    /// The one check for the blessing: whether someone of `folk` is kept
    /// from sickness and age.
    pub fn keeps_from_sickness(&self, folk: Folk) -> bool {
        folk == Folk::Elf && self.ring_keeps_elves()
    }

    /// Looks again at who has the First Star, and writes it in the history
    /// when the elves lose the blessing or get it back; returns whether it
    /// did. To be called after the ring or a seat changes hands. The first
    /// look, of a new or a loaded world, writes nothing. A holder who died
    /// this year still counts, because the heir takes the ring the same
    /// day, so there is no gap between kings when the old die off.
    pub fn weigh_star(&mut self, factions: &[Faction]) -> bool {
        let Some(holder) = self.ring else {
            return false;
        };
        let hands = if self.ring_colony {
            StarHands::Colony
        } else if self.ring_lost {
            StarHands::Lost
        } else {
            StarHands::Held
        };
        let alive = self
            .people
            .get(holder as usize)
            .is_some_and(|p| p.gone.is_none_or(|(year, _)| year >= self.year));
        let realm = factions
            .iter()
            .position(|f| f.folk == Folk::Elf && f.ruler == Some(holder))
            .filter(|_| hands == StarHands::Held && alive);
        let now = StarState {
            holder,
            hands,
            blessed: realm.is_some(),
        };
        let Some(was) = self.star.replace(now) else {
            return false;
        };
        let what = match (was.blessed, realm) {
            (true, None) => Happened::BlessingLost {
                old: was.holder,
                now: holder,
                hands,
            },
            (false, Some(realm)) => Happened::BlessingBack {
                old: was.holder,
                hands: was.hands,
                now: holder,
                realm: realm as FactionId,
            },
            _ => return false,
        };
        self.history.push(self.year, what);
        true
    }

    /// Yearly odds that `id` dies of age: the folk's curve, nothing for one
    /// [`Self::keeps_from_sickness`].
    pub fn age_death_odds_of(&self, id: PersonId) -> f32 {
        let p = &self.people[id as usize];
        if self.keeps_from_sickness(p.folk) {
            return 0.0;
        }
        p.folk.age_death_odds(p.age(self.year))
    }

    /// Someone from `pool` who may pair with `a`, tried a few at random;
    /// now and then one of the same sex.
    pub fn find_partner(&self, a: PersonId, pool: &[PersonId], rng: &mut Rng) -> Option<PersonId> {
        if pool.is_empty() {
            return None;
        }
        let same = rng.chance(SAME_SEX_SHARE);
        let sex = self.people[a as usize].sex;
        let folk = self.people[a as usize].folk;
        let open = rng.chance(ELF_WEDS_OUT);
        for _ in 0..PAIRING_TRIES {
            let b = pool[rng.range_i32(0, pool.len() as i32) as usize];
            if (self.people[b as usize].sex == sex) != same || !self.can_pair(a, b) {
                continue;
            }
            let other = self.people[b as usize].folk;
            let elvish = |f: Folk| matches!(f, Folk::Elf | Folk::HalfElf);
            let weds_out =
                (folk == Folk::Elf || other == Folk::Elf) && elvish(folk) != elvish(other);
            if !weds_out || open {
                return Some(b);
            }
        }
        None
    }

    /// Makes `a` and `b` partners, with no children together yet.
    pub fn pair(&mut self, a: PersonId, b: PersonId) {
        self.people[a as usize].partner = Some(b);
        self.people[b as usize].partner = Some(a);
        self.kids[a as usize] = 0;
        self.kids[b as usize] = 0;
    }

    /// Gives a person with no partner one parent, or none, and a year of
    /// birth.
    #[cfg(test)]
    pub(crate) fn set_kin_for_tests(&mut self, id: PersonId, mother: Option<PersonId>, born: i32) {
        let p = &mut self.people[id as usize];
        (p.mother, p.father, p.partner, p.born) = (mother, None, None, born);
    }

    /// The partner of a woman young enough for children, if he is a man.
    pub fn father_for(&self, mother: PersonId) -> Option<PersonId> {
        let p = &self.people[mother as usize];
        let father = p.partner?;
        (p.alive()
            && p.sex == Sex::Female
            && self.people[father as usize].sex == Sex::Male
            && p.age(self.year) <= p.folk.last_child_age())
        .then_some(father)
    }

    /// Yearly odds that an elf woman with no man for a partner has a child
    /// with no father; `None` for anyone else.
    pub fn alone_odds(&self, mother: PersonId) -> Option<f32> {
        let p = &self.people[mother as usize];
        (p.alive()
            && p.folk == Folk::Elf
            && p.sex == Sex::Female
            && p.age(self.year) >= p.folk.pairing_age()
            && p.age(self.year) <= p.folk.last_child_age()
            && self.father_for(mother).is_none())
        .then(|| self.birth_odds(mother) * ELF_ALONE)
    }

    /// Yearly odds of a child for a mother with room to spare, falling
    /// with each child she already has with her partner.
    pub fn birth_odds(&self, mother: PersonId) -> f32 {
        let most = self.people[mother as usize].folk.children_per_family();
        let had = self.kids[mother as usize].min(most);
        let folk = self.people[mother as usize].folk;
        if self.is_stilled(mother) {
            return 0.0;
        }
        let breeding = if folk == Folk::Goblin {
            WARREN_BREEDING
        } else {
            1.0
        };
        let falling = 1.0 - had as f32 / most as f32;
        let striving = self.strives(mother);
        folk.birth_chance() * breeding * if striving { 1.0 } else { falling }
    }

    /// Whether `mother` and her partner have a child and want more.
    pub fn strives(&self, mother: PersonId) -> bool {
        let had = self.kids[mother as usize];
        had > 0 && had < self.family_goal(mother)
    }

    /// The children a couple with a child already strives for, two or
    /// three by their own luck: a mother with no partner has no goal, nor
    /// has a folk of big families, the orcs and goblins. Past it the odds
    /// fall as they always have, to the folk's most.
    pub fn family_goal(&self, mother: PersonId) -> u32 {
        let p = &self.people[mother as usize];
        let most = p.folk.children_per_family();
        let Some(partner) = p.partner else {
            return 0;
        };
        if most > SMALL_FAMILY {
            return 0;
        }
        let luck = hash(self.seed, 70, i64::from(mother), i64::from(partner));
        (2 + luck % 2).min(u64::from(most)) as u32
    }

    /// Whether `id` is of a warren whose demon is dead.
    pub fn is_stilled(&self, id: PersonId) -> bool {
        self.people[id as usize]
            .warren
            .is_some_and(|line| self.stilled.contains(&line))
    }

    /// Whether a child of `mother` would take her folk past
    /// [`WILD_PER_MAN_OR_ELF`] or [`ORCS_PER_MAN_OR_ELF`], counting everyone
    /// living.
    pub(crate) fn past_cap(&self, mother: PersonId) -> bool {
        let kind = self.get(mother).folk;
        let ratio = match kind {
            Folk::Orc => ORCS_PER_MAN_OR_ELF,
            f if f.is_wildblood() => WILD_PER_MAN_OR_ELF,
            _ => return false,
        };
        let (mut same, mut kin) = (0, 0);
        for id in self.living() {
            match self.people[id as usize].folk {
                Folk::Men | Folk::Elf => kin += 1,
                f if f == kind || (f.is_wildblood() && kind.is_wildblood()) => same += 1,
                _ => {}
            }
        }
        !one_more_fits(same, kin, ratio)
    }

    /// The surname of a child of `mother` and `father` who takes the folk of
    /// `follow`. It depends only on the couple and the child's tongue, so
    /// full siblings share it.
    fn child_family(
        &self,
        mother: PersonId,
        father: PersonId,
        follow: PersonId,
        folk: Folk,
    ) -> String {
        let tongue = folk.tongue();
        // An elder sibling's name stands, so couples of old saves stay whole.
        let sibling = self.people[mother as usize + 1..].iter().rev().find(|c| {
            c.mother == Some(mother) && c.father == Some(father) && c.folk.tongue() == tongue
        });
        if let Some(sibling) = sibling {
            return sibling.family.clone();
        }
        let (m, f) = (self.get(mother), self.get(father));
        if m.folk.tongue() != f.folk.tongue() {
            return self.get(follow).family.clone();
        }
        let mut luck = Rng::mixed(hash(self.seed, 150, mother.into(), father.into()));
        let (first, second) = if luck.chance(0.5) {
            (&m.family, &f.family)
        } else {
            (&f.family, &m.family)
        };
        if names::splits(tongue, first) && names::splits(tongue, second) {
            let roll = luck.range_i32(0, 100) as u32;
            if roll < NEW_SURNAME {
                return names::family(tongue, &mut luck);
            }
            if roll < NEW_SURNAME + HYBRID_SURNAME
                && let Some(name) = names::hybrid(tongue, first, second)
                    .or_else(|| names::hybrid(tongue, second, first))
            {
                return name;
            }
        }
        first.clone()
    }

    /// A child born now to `mother` and `father` at her home, named by
    /// [`Self::child_family`]; with no father, after the mother.
    pub fn birth(&mut self, mother: PersonId, father: Option<PersonId>, rng: &mut Rng) -> PersonId {
        let sex = if rng.chance(0.5) {
            Sex::Female
        } else {
            Sex::Male
        };
        let (family, ancestry) = match father {
            None => (self.get(mother).family.clone(), self.get(mother).folk),
            Some(father) => {
                let (follow, folk) = self.parent_to_follow(mother, father, rng);
                (self.child_family(mother, father, follow, folk), folk)
            }
        };
        let allegiance = self.get(mother).allegiance;
        let person = Person {
            given: names::given(ancestry.tongue(), rng, sex, &family),
            family,
            sex,
            folk: ancestry,
            allegiance,
            born: self.year,
            gone: None,
            cause: None,
            mother: Some(mother),
            father,
            partner: None,
            home: self.people[mother as usize].home,
            demon: false,
            warren: self.people[mother as usize].warren,
        };
        self.people.push(person);
        self.kids.push(0);
        self.kids[mother as usize] += 1;
        (self.people.len() - 1) as PersonId
    }

    /// Whether `id`, if a grown elf man at home in a town, chooses this
    /// year to give an ear for a child: now and then for the first, and
    /// rarely for the last of his two; never a third.
    pub fn gives_an_ear(&self, id: PersonId) -> bool {
        let p = &self.people[id as usize];
        if p.folk != Folk::Elf
            || p.sex != Sex::Male
            || p.demon
            || !p.alive()
            || p.age(self.year) < p.folk.pairing_age()
            || !matches!(p.home, Home::Town(_))
        {
            return false;
        }
        let mut rng = Rng::mixed(hash(self.seed, 71, i64::from(id), i64::from(self.year)));
        if !rng.chance(EAR_CHOICE) {
            return false;
        }
        match self.ears_given(id) {
            0 => true,
            n if n < EARS => rng.chance(LAST_EAR),
            _ => false,
        }
    }

    /// The ears `id` has given for children.
    pub fn ears_given(&self, id: PersonId) -> u8 {
        self.children(id)
            .filter(|&c| self.people[c as usize].ear_child())
            .count() as u8
    }

    /// Which ear of `father` the child `child` cost, counting from one;
    /// none when `child` was not got by an ear.
    pub fn ear_of(&self, father: PersonId, child: PersonId) -> Option<u8> {
        let c = &self.people[child as usize];
        (c.ear_child() && c.father == Some(father)).then(|| {
            1 + self
                .children(father)
                .filter(|&k| k < child && self.people[k as usize].ear_child())
                .count() as u8
        })
    }

    /// A child an elf man has by giving an ear, with no mother: an elf
    /// of his family, at his home and of his allegiance.
    pub fn ear_child(&mut self, father: PersonId, rng: &mut Rng) -> PersonId {
        let sex = if rng.chance(0.5) {
            Sex::Female
        } else {
            Sex::Male
        };
        let dad = &self.people[father as usize];
        let (family, allegiance, home, warren) =
            (dad.family.clone(), dad.allegiance, dad.home, dad.warren);
        let person = Person {
            given: names::given(Folk::Elf.tongue(), rng, sex, &family),
            family,
            sex,
            folk: Folk::Elf,
            allegiance,
            born: self.year,
            gone: None,
            cause: None,
            mother: None,
            father: Some(father),
            partner: None,
            home,
            demon: false,
            warren,
        };
        self.people.push(person);
        self.kids.push(0);
        (self.people.len() - 1) as PersonId
    }

    /// What the ears `id` gave show: the words for a missing ear or two.
    pub fn ears_words(&self, id: PersonId) -> Option<&'static str> {
        match self.ears_given(id) {
            0 => None,
            1 => Some("Missing an ear"),
            _ => Some("Missing both ears"),
        }
    }

    /// The parent a child of `mother` and `father` takes its family name
    /// from, and the child's folk. An elf and a man have an elf one time
    /// in five and a half-elf otherwise; a half-elf and a man have a man
    /// three times in four; a half-elf and an elf an elf three times in ten.
    /// Any other couple's child follows either parent, half and half.
    fn parent_to_follow(
        &self,
        mother: PersonId,
        father: PersonId,
        rng: &mut Rng,
    ) -> (PersonId, Folk) {
        let folk = |id: PersonId| self.get(id).folk;
        let of = |f: Folk| if folk(mother) == f { mother } else { father };
        let either = |rng: &mut Rng| if rng.chance(0.5) { mother } else { father };
        let (mf, ff) = (folk(mother), folk(father));
        let has = |f: Folk| mf == f || ff == f;
        if mf == ff || !mf.pairs_across(ff) {
            let p = either(rng);
            return (p, folk(p));
        }
        if has(Folk::Elf) && has(Folk::Men) {
            return if rng.chance(ELF_OF_MIXED) {
                (of(Folk::Elf), Folk::Elf)
            } else {
                (of(Folk::Men), Folk::HalfElf)
            };
        }
        let (other, odds) = if has(Folk::Men) {
            (Folk::Men, HALF_ELF_AND_MAN_HAVE_A_MAN)
        } else {
            (Folk::Elf, HALF_ELF_AND_ELF_HAVE_AN_ELF)
        };
        if rng.chance(odds) {
            (of(other), other)
        } else {
            (of(Folk::HalfElf), Folk::HalfElf)
        }
    }

    /// Takes a person from the living. A baby or child is spirited away,
    /// whatever `how` says: children never die.
    pub fn end(&mut self, id: PersonId, how: Gone) {
        self.finish(id, how, None);
    }

    /// An adult dies of `cause`; a child is spirited away as in `end`.
    pub fn die(&mut self, id: PersonId, cause: DeathCause) {
        self.finish(id, Gone::Died, Some(cause));
    }

    fn finish(&mut self, id: PersonId, how: Gone, cause: Option<DeathCause>) {
        let year = self.year;
        let p = &mut self.people[id as usize];
        let how = if p.stage(year) < LifeStage::Adult {
            Gone::SpiritedAway
        } else {
            how
        };
        p.gone = Some((year, how));
        p.cause = cause.filter(|_| how == Gone::Died);
        if p.demon
            && let Some(line) = p.warren
            && !self.stilled.contains(&line)
        {
            self.stilled.push(line);
        }
        let p = &mut self.people[id as usize];
        let (age, demon, home, elder) = (
            p.age(year),
            p.demon,
            p.home,
            p.stage(year) == LifeStage::Elder,
        );
        if let Some(partner) = p.partner.take() {
            self.people[partner as usize].partner = None;
        }
        if how == Gone::Died && (demon || elder) {
            let longest = !demon && self.history.beats_longest(age);
            if demon || longest {
                let at = match home {
                    Home::Town(town) => Some(town),
                    _ => None,
                };
                let cause = self.people[id as usize].cause;
                self.history.push(
                    year,
                    Happened::Died {
                        person: id,
                        at,
                        age,
                        cause,
                    },
                );
            }
        }
    }

    /// Moves `mover` to where `stay` lives, with their allegiance, and
    /// keeps count of people changing towns.
    fn move_to(&mut self, mover: PersonId, stay: PersonId) {
        let (from, home, allegiance) = {
            let (m, s) = (self.get(mover), self.get(stay));
            (m.home, s.home, s.allegiance)
        };
        self.resettle(mover, home, allegiance);
        if let (Home::Town(from), Home::Town(to)) = (from, home)
            && from != to
        {
            *self.moves.entry((from, to)).or_default() += 1;
        }
    }

    /// Writes down the ways enough people moved, then starts counting again.
    fn note_moves(&mut self) {
        for ((from, to), count) in std::mem::take(&mut self.moves) {
            if count >= MOVES_WORTH_NOTING {
                self.history
                    .push(self.year, Happened::Moved { from, to, count });
            }
        }
    }

    /// A demon of ages past, living at `home` and ruling there. It has no
    /// kin and never pairs.
    pub(crate) fn add_demon(
        &mut self,
        rng: &mut Rng,
        home: Home,
        allegiance: Allegiance,
    ) -> PersonId {
        let given = names::given(Tongue::Demon, rng, Sex::Male, "the Undying");
        self.people.push(Person {
            given,
            family: "the Undying".to_owned(),
            sex: Sex::Male,
            folk: Folk::Goblin,
            allegiance,
            born: -1000,
            gone: None,
            cause: None,
            mother: None,
            father: None,
            partner: None,
            home,
            demon: true,
            warren: match allegiance {
                Allegiance::Faction(f) => Some(f),
                _ => None,
            },
        });
        self.kids.push(0);
        (self.people.len() - 1) as PersonId
    }

    /// A grown goblin of `sex` come up with a demon to `home`, of the line
    /// of `warren`.
    pub(crate) fn add_goblin(
        &mut self,
        rng: &mut Rng,
        home: Home,
        warren: FactionId,
        sex: Sex,
    ) -> PersonId {
        let family = names::family(Tongue::Goblin, rng);
        let given = names::given(Tongue::Goblin, rng, sex, &family);
        let folk = Folk::Goblin;
        let born = self.year - rng.range_i32(folk.pairing_age(), folk.last_child_age());
        self.people.push(Person {
            given,
            family,
            sex,
            folk,
            allegiance: Allegiance::Faction(warren),
            born,
            gone: None,
            cause: None,
            mother: None,
            father: None,
            partner: None,
            home,
            demon: false,
            warren: Some(warren),
        });
        self.kids.push(0);
        (self.people.len() - 1) as PersonId
    }

    /// `id` comes under the demon of `warren` at `home` and is of its
    /// line from now on, so a goblin of a stilled line may breed again.
    pub(crate) fn join_warren(&mut self, id: PersonId, home: Home, warren: FactionId) {
        self.resettle(id, home, Allegiance::Faction(warren));
        self.people[id as usize].warren = Some(warren);
    }

    /// Living adults of `folk`'s seat, oldest first, ties by id. Demons
    /// do not count.
    fn seat_adults(&self, seat: SettlementId) -> Vec<PersonId> {
        let year = self.year;
        let mut out: Vec<PersonId> = (0..self.people.len() as PersonId)
            .filter(|&id| {
                let p = self.get(id);
                p.alive()
                    && !p.demon
                    && p.home == Home::Town(seat)
                    && p.stage(year) >= LifeStage::Adult
            })
            .collect();
        out.sort_by_key(|&id| (self.get(id).born, id));
        out
    }

    /// Years of skill someone has, the stand-in for what they have learned:
    /// skills of those off the map are reckoned from their years.
    fn skill_total(&self, id: PersonId) -> u32 {
        Skills::from_years(self.seed, id, self.get(id).skill_years(self.year)).total()
    }

    /// The adult of the seat with the most skill in total, the oldest if
    /// tied; never `not`.
    pub fn most_skilled(&self, seat: SettlementId, not: PersonId) -> Option<PersonId> {
        self.most_skilled_of(self.seat_adults(seat), not)
    }

    fn most_skilled_of(&self, adults: Vec<PersonId>, not: PersonId) -> Option<PersonId> {
        adults
            .into_iter()
            .filter(|&id| id != not)
            .max_by_key(|&id| {
                (
                    self.skill_total(id),
                    std::cmp::Reverse((self.get(id).born, id)),
                )
            })
    }

    /// Who rules `faction` (seated at `seat`) after `old` under `law`.
    /// `named` is the heir the ruler named. The strongest is the oldest of
    /// the faction's own folk at the seat, until strength and martial skill
    /// exist for people off the map.
    pub fn heir(
        &self,
        law: SuccessionLaw,
        old: PersonId,
        faction: FactionId,
        seat: SettlementId,
        named: Option<PersonId>,
    ) -> Option<PersonId> {
        self.heir_not(law, old, faction, seat, named, &[], false)
    }

    /// As [`Register::heir`], but never one of `ruling`: nobody rules two
    /// realms, so a named heir who has since taken another seat is passed over.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn heir_not(
        &self,
        law: SuccessionLaw,
        old: PersonId,
        faction: FactionId,
        seat: SettlementId,
        named: Option<PersonId>,
        ruling: &[PersonId],
        colony_kin: bool,
    ) -> Option<PersonId> {
        let mut adults = self.seat_adults(seat);
        adults.retain(|c| !ruling.contains(c));
        let year = self.year;
        let grown = |c: &PersonId| {
            let p = self.get(*c);
            p.alive()
                && *c != old
                && !ruling.contains(c)
                && (colony_kin || p.allegiance != Allegiance::Colony)
                && p.stage(year) >= LifeStage::Adult
        };
        let eldest = |mut kin: Vec<PersonId>| {
            kin.retain(grown);
            kin.into_iter().min_by_key(|&c| (self.get(c).born, c))
        };
        let oldest = adults.first().copied();
        match law {
            SuccessionLaw::Bloodline => {
                let in_faction = |c: &PersonId| {
                    let of = self.get(*c).allegiance;
                    of == Allegiance::Faction(faction) || (colony_kin && of == Allegiance::Colony)
                };
                let kids: Vec<_> = self.children(old).filter(in_faction).collect();
                let siblings: Vec<_> = self
                    .get(old)
                    .parents()
                    .flat_map(|p| self.children(p))
                    .filter(in_faction)
                    .collect();
                eldest(kids).or_else(|| eldest(siblings)).or(oldest)
            }
            SuccessionLaw::NamedHeir => named.filter(grown).or(oldest),
            SuccessionLaw::EldersChoose => self.most_skilled_of(adults.clone(), old).or(oldest),
            SuccessionLaw::Strongest => {
                let folk = self.get(old).folk;
                adults
                    .iter()
                    .copied()
                    .find(|&id| id != old && self.get(id).folk == folk)
                    .or(oldest)
            }
        }
    }

    /// How strong someone is in a challenge for a seat: what they have
    /// learned over their years (fighting is not kept for people off the
    /// map, so years stand in), a share of natural strength drawn from the
    /// person and the world seed, and half of it once they are old.
    pub fn might(&self, id: PersonId) -> u32 {
        let mut rng = crate::Rng::mixed(self.seed ^ u64::from(id).rotate_left(11) ^ MIGHT_SALT);
        let total = self.skill_total(id) + (rng.next_u64() % MIGHT_NATURAL) as u32;
        match self.get(id).stage(self.year) {
            LifeStage::Elder => total / 2,
            _ => total,
        }
    }

    /// The winner of the challenge for the seat of an orc realm, with the
    /// two best who lost to them: any adult of any folk but goblin who
    /// lives in the seat town, never `old`, a ruler, one of the colony, or
    /// an orc who seeks death, who would have to give the seat up again the
    /// next day. The strongest wins; the earlier born, then the lower id, wins a tie.
    pub(crate) fn challenge(
        &self,
        seat: SettlementId,
        old: PersonId,
        ruling: &[PersonId],
    ) -> Option<(PersonId, [Option<PersonId>; 2])> {
        let mut field: Vec<PersonId> = self
            .seat_adults(seat)
            .into_iter()
            .filter(|&c| {
                let p = self.get(c);
                c != old
                    && !ruling.contains(&c)
                    && p.folk != Folk::Goblin
                    && p.allegiance != Allegiance::Colony
                    && !p.seeks_death(self.year)
            })
            .collect();
        field.sort_by_cached_key(|&c| (std::cmp::Reverse(self.might(c)), self.get(c).born, c));
        let mut lost = field.iter().skip(1).copied();
        Some((*field.first()?, [lost.next(), lost.next()]))
    }

    /// A first ruler for a seat: its oldest adult of `folk`, a man when
    /// `man` asks, else the oldest adult.
    pub(crate) fn first_ruler(
        &self,
        seat: SettlementId,
        folk: Folk,
        man: bool,
    ) -> Option<PersonId> {
        let adults = self.seat_adults(seat);
        let fits = |id: &&PersonId| {
            let p = self.get(**id);
            p.folk == folk && (!man || p.sex == Sex::Male)
        };
        adults.iter().find(fits).or(adults.first()).copied()
    }

    /// The First Elven King: an adult elven man of the seat, or, when the
    /// seat's elves have all paired away or died, the oldest one living
    /// anywhere, who moves to the seat to take the crown.
    pub(crate) fn first_king(
        &mut self,
        seat: SettlementId,
        allegiance: Allegiance,
    ) -> Option<PersonId> {
        let year = self.year;
        let elf_man = |p: &Person| p.folk == Folk::Elf && p.sex == Sex::Male;
        let at_seat = self
            .seat_adults(seat)
            .into_iter()
            .find(|&id| elf_man(self.get(id)));
        let king = at_seat.or_else(|| {
            self.living()
                .into_iter()
                .filter(|&id| {
                    let p = self.get(id);
                    elf_man(p) && !p.demon && p.stage(year) >= LifeStage::Adult
                })
                .min_by_key(|&id| (self.get(id).born, id))
        })?;
        self.resettle(king, Home::Town(seat), allegiance);
        Some(king)
    }

    pub fn set_home(&mut self, id: PersonId, home: Home) {
        self.people[id as usize].home = home;
    }

    pub(crate) fn resettle(&mut self, id: PersonId, home: Home, allegiance: Allegiance) {
        let year = self.year;
        let person = &mut self.people[id as usize];
        let from = std::mem::replace(&mut person.home, home);
        person.allegiance = allegiance;
        if from != home {
            let what = crate::history::Mark::Moved { from, to: home };
            self.history.trace(id, year, what);
        }
    }

    /// The living who call `home` home.
    pub fn living_at(&self, home: Home) -> usize {
        self.people
            .iter()
            .filter(|p| p.alive() && p.home == home)
            .count()
    }

    /// The living of each of `GRAPHED_FOLK`, by one pass over everyone.
    pub fn living_by_folk(&self) -> [u32; 6] {
        let mut counts = [0; 6];
        for p in self.people.iter().filter(|p| p.alive()) {
            if let Some(i) = GRAPHED_FOLK.iter().position(|&f| f == p.folk) {
                counts[i] += 1;
            }
        }
        counts
    }

    /// The living in each town, by one pass over everyone.
    pub fn living_by_town(&self, towns: usize) -> Vec<usize> {
        let mut counts = vec![0; towns];
        for p in self.people.iter().filter(|p| p.alive()) {
            if let Home::Town(t) = p.home
                && let Some(n) = counts.get_mut(usize::from(t))
            {
                *n += 1;
            }
        }
        counts
    }

    pub fn get(&self, id: PersonId) -> &Person {
        &self.people[id as usize]
    }

    pub fn len(&self) -> usize {
        self.people.len()
    }

    pub fn is_empty(&self) -> bool {
        self.people.is_empty()
    }

    pub fn living(&self) -> Vec<PersonId> {
        (0..self.people.len() as PersonId)
            .filter(|&id| self.people[id as usize].alive())
            .collect()
    }

    /// A person and their partner, if they have one.
    pub fn household(&self, id: PersonId) -> Vec<PersonId> {
        std::iter::once(id).chain(self.get(id).partner).collect()
    }

    /// Up to `count` living adults under old age, none of them `taken`,
    /// picked at random with partners kept together where they fit.
    pub fn party(&self, count: usize, rng: &mut Rng, taken: &[PersonId]) -> Vec<PersonId> {
        let pool =
            self.founding_pool(|p| !matches!(p.home, Home::Town(t) if self.warrens.contains(&t)));
        self.draw_party(pool, count, rng, taken)
    }

    /// Like [`Register::party`], but only from people living in `towns`,
    /// never one of `rulers` (not even as half of a couple).
    pub fn party_from(
        &self,
        towns: &[SettlementId],
        rulers: &[PersonId],
        count: usize,
        rng: &mut Rng,
    ) -> Vec<PersonId> {
        let mut pool =
            self.founding_pool(|p| matches!(p.home, Home::Town(t) if towns.contains(&t)));
        pool.retain(|id| !rulers.contains(id));
        self.draw_party(pool, count, rng, rulers)
    }

    /// Living adults under old age who are not demons and pass `fits`.
    fn founding_pool(&self, fits: impl Fn(&Person) -> bool) -> Vec<PersonId> {
        let year = self.year;
        (0..self.people.len() as PersonId)
            .filter(|&id| {
                let p = self.get(id);
                p.alive() && !p.demon && fits(p) && p.in_prime(year)
            })
            .collect()
    }

    fn draw_party(
        &self,
        mut pool: Vec<PersonId>,
        count: usize,
        rng: &mut Rng,
        taken: &[PersonId],
    ) -> Vec<PersonId> {
        let mut out = Vec::new();
        while out.len() < count && !pool.is_empty() {
            let id = pool.swap_remove(rng.range_i32(0, pool.len() as i32) as usize);
            let group: Vec<PersonId> = self
                .household(id)
                .into_iter()
                .filter(|p| !taken.contains(p) && !out.contains(p))
                .collect();
            if out.len() + group.len() <= count {
                pool.retain(|p| !group.contains(p));
                out.extend(group);
            }
        }
        out
    }

    /// Their best skills, as the years give them, highest first.
    pub fn top_skill(&self, id: PersonId) -> Option<(Labors, u8)> {
        Skills::from_years(self.seed, id, self.get(id).skill_years(self.year))
            .best(1)
            .first()
            .copied()
    }

    /// A living person, their partner and their children under adult age,
    /// those of them who share the person's home.
    pub fn family(&self, id: PersonId) -> Vec<PersonId> {
        let year = self.year;
        let home = self.get(id).home;
        let mut out = self.household(id);
        let kids: Vec<PersonId> = out
            .iter()
            .flat_map(|&p| self.children(p))
            .filter(|&c| {
                let k = self.get(c);
                k.alive() && k.home == home && k.stage(year) < LifeStage::Adult
            })
            .collect();
        for k in kids {
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out.retain(|&p| self.get(p).alive() && self.get(p).home == home);
        out
    }

    /// Living adults under old age at `home`.
    pub fn adults_at(&self, home: Home) -> Vec<PersonId> {
        let year = self.year;
        (0..self.people.len() as PersonId)
            .filter(|&id| {
                let p = self.get(id);
                p.alive() && p.home == home && p.in_prime(year)
            })
            .collect()
    }

    pub fn children(&self, id: PersonId) -> impl Iterator<Item = PersonId> + '_ {
        (0..self.people.len() as PersonId).filter(move |&c| {
            let p = &self.people[c as usize];
            p.mother == Some(id) || p.father == Some(id)
        })
    }

    /// Alive, unpaired and of pairing age.
    pub fn single(&self, id: PersonId) -> bool {
        let p = &self.people[id as usize];
        p.alive() && !p.demon && p.partner.is_none() && p.age(self.year) >= p.folk.pairing_age()
    }

    /// Parent, child, sibling or partner.
    pub fn direct_kin(&self, a: PersonId, b: PersonId) -> bool {
        let (pa, pb) = (&self.people[a as usize], &self.people[b as usize]);
        let shared = |x: Option<PersonId>, y: Option<PersonId>| x.is_some() && x == y;
        pa.partner == Some(b)
            || pa.parents().any(|p| p == b)
            || pb.parents().any(|p| p == a)
            || shared(pa.mother, pb.mother)
            || shared(pa.father, pb.father)
    }

    /// Both single and not close kin.
    pub fn can_pair(&self, a: PersonId, b: PersonId) -> bool {
        a != b
            && self.single(a)
            && self.single(b)
            && self.people[a as usize]
                .folk
                .pairs_with(self.people[b as usize].folk)
            && self.close_in_years(a, b)
            && !self.close_kin(a, b)
    }

    /// The part of nature an elf born of no father is said to be born of,
    /// the same for them every time; `None` for anyone with a father or
    /// of the first people.
    pub fn born_of(&self, id: PersonId) -> Option<&'static str> {
        let p = &self.people[id as usize];
        (p.mother.is_some() && p.father.is_none()).then(|| {
            ELF_SIRES[(hash(self.seed, 63, i64::from(id), 0) % ELF_SIRES.len() as u64) as usize]
        })
    }

    /// Whether `a` and `b` are near enough in age to pair, by their folk's
    /// years; an elf, a man and a half-elf always are with each other.
    fn close_in_years(&self, a: PersonId, b: PersonId) -> bool {
        let (pa, pb) = (&self.people[a as usize], &self.people[b as usize]);
        pa.folk.pairs_across(pb.folk)
            || (pa.born - pb.born).abs() <= pa.folk.childhood(MOST_YEARS_APART)
    }

    /// Parents, children, siblings, grandparents, grandchildren, aunts and
    /// uncles, nieces and nephews, and first cousins.
    pub fn close_kin(&self, a: PersonId, b: PersonId) -> bool {
        let up = |id: PersonId| {
            let mut out = [None; 7];
            out[0] = Some(id);
            for (i, p) in self.people[id as usize].parents().enumerate() {
                out[1 + i * 3] = Some(p);
                for (j, g) in self.people[p as usize].parents().enumerate() {
                    out[2 + i * 3 + j] = Some(g);
                }
            }
            out
        };
        let (a, b) = (up(a), up(b));
        a.iter().flatten().any(|p| b.contains(&Some(*p)))
    }
}

#[cfg(test)]
mod tests {
    fn couples_in_one_town(count: usize) -> Register {
        let mut people: Vec<Person> = (0..count).map(|_| born_at(Folk::Men, -25)).collect();
        for pair in (0..count).step_by(2) {
            people[pair + 1].sex = Sex::Male;
            people[pair].partner = Some(pair as PersonId + 1);
            people[pair + 1].partner = Some(pair as PersonId);
        }
        let mut r = Register::of_people(people);
        r.year = 0;
        r
    }

    #[test]
    fn the_yearly_pass_tells_old_age_from_early_death() {
        let mut r = couples_in_one_town(40);
        let mut rng = Rng::mixed(5);
        for _ in 0..120 {
            r.pass_year(&mut rng, &[], &[]);
        }
        let (mut aged, mut early) = (0, 0);
        for p in &r.people {
            let Some((year, Gone::Died)) = p.gone else {
                continue;
            };
            if p.age(year) >= p.folk.old_age() {
                assert_eq!(p.cause, Some(DeathCause::OldAge));
                aged += 1;
            } else {
                assert_eq!(p.cause, Some(DeathCause::Illness));
                early += 1;
            }
        }
        assert!(aged > 0 && early > 0, "{aged} {early}");
    }

    #[test]
    fn a_death_keeps_its_cause_and_a_child_has_none() {
        let mut r = couples_in_one_town(4);
        r.people.push(born_at(Folk::Men, 0));
        let child = r.people.len() as PersonId - 1;
        r.die(0, DeathCause::Beast { beast: 3 });
        assert_eq!(r.get(0).cause, Some(DeathCause::Beast { beast: 3 }));
        r.die(child, DeathCause::Raiding);
        assert_eq!(r.get(child).gone, Some((0, Gone::SpiritedAway)));
        assert_eq!(r.get(child).cause, None);
        r.end(1, Gone::Died);
        assert_eq!(r.get(1).cause, None);
    }

    fn births_in_a_year(count: usize) -> usize {
        let mut r = couples_in_one_town(count);
        let mut rng = Rng::mixed(11);
        r.pass_year(&mut rng, &[], &[]);
        r.people.len() - count
    }

    #[test]
    fn a_year_passed_moves_the_register_on() {
        let mut r = couples_in_one_town(40);
        let mut rng = Rng::mixed(11);
        r.pass_year(&mut rng, &[], &[]);
        assert_eq!(r.year, 1);
        assert!(r.people.len() > 40, "a town with room has births");
    }

    #[test]
    fn a_full_town_has_no_births() {
        assert_eq!(births_in_a_year(TOWN_ROOM + 20), 0);
    }

    #[test]
    fn only_a_warren_town_is_full_at_the_warren_room() {
        let births = |warrens: Vec<SettlementId>| {
            let mut r = couples_in_one_town(40);
            r.warrens = warrens;
            r.warren_room = Some(10);
            r.pass_year(&mut Rng::mixed(11), &[], &[]);
            r.people.len() - 40
        };
        assert!(births(vec![1]) >= 1, "town 0 is no warren, so it has room");
        assert_eq!(births(vec![0]), 0, "warren town 0 is past its room of 10");
    }

    #[test]
    fn birth_odds_scale_by_the_room_left_as_a_product() {
        let roomy = births_in_a_year(20);
        assert!(roomy >= 1, "{roomy} births with room to spare");
        let nearly_full = births_in_a_year(TOWN_ROOM - 2);
        assert!(nearly_full <= 3, "{nearly_full} births with 2% room left");
    }

    #[test]
    fn a_couple_with_a_child_strives_for_two_or_three() {
        let mut r = couples_in_one_town(40);
        let mut goals = [0; 4];
        for woman in (0..40).step_by(2) {
            let goal = r.family_goal(woman);
            assert!((2..=3).contains(&goal), "goal {goal}");
            assert_eq!(goal, r.family_goal(woman), "the same every time");
            goals[goal as usize] += 1;
        }
        assert!(
            goals[2] > 0 && goals[3] > 0,
            "both goals are chosen {goals:?}"
        );
        let chance = Folk::Men.birth_chance();
        let woman = (0..40).step_by(2).find(|&w| r.family_goal(w) == 3).unwrap();
        for (had, odds) in [(0, chance), (1, chance), (2, chance), (3, chance * 0.25)] {
            r.kids[woman as usize] = had;
            assert!((r.birth_odds(woman) - odds).abs() < 1e-6, "{had} children");
            assert_eq!(r.strives(woman), (1..3).contains(&had), "{had} children");
        }
        r.kids[woman as usize] = 4;
        assert_eq!(r.birth_odds(woman), 0.0, "the folk's most still holds");
        r.people[woman as usize].partner = None;
        r.kids[woman as usize] = 1;
        assert_eq!(r.family_goal(woman), 0, "no partner, no goal");
        assert!((r.birth_odds(woman) - chance * 0.75).abs() < 1e-6);
    }

    #[test]
    fn elves_strive_for_their_two_and_goblins_and_orcs_for_no_goal() {
        let couple = |folk: Folk| {
            let mut man = born_at(folk, 0);
            man.sex = Sex::Male;
            let mut woman = born_at(folk, 0);
            woman.partner = Some(1);
            man.partner = Some(0);
            let mut r = Register::of_people(vec![woman, man]);
            r.kids[0] = 1;
            r
        };
        let elves = couple(Folk::Elf);
        assert_eq!(elves.family_goal(0), 2);
        assert!((elves.birth_odds(0) - Folk::Elf.birth_chance()).abs() < 1e-6);
        let halves = couple(Folk::HalfElf);
        assert!((2..=3).contains(&halves.family_goal(0)));
        for folk in [Folk::Goblin, Folk::Orc] {
            let r = couple(folk);
            assert_eq!(r.family_goal(0), 0, "{folk:?}");
            assert!(!r.strives(0));
            let falling = 1.0 - 1.0 / folk.children_per_family() as f32;
            let breeding = if folk == Folk::Goblin {
                WARREN_BREEDING
            } else {
                1.0
            };
            assert!((r.birth_odds(0) - folk.birth_chance() * breeding * falling).abs() < 1e-6);
        }
    }

    #[test]
    fn a_couple_striving_for_more_is_not_slowed_by_a_crowded_town() {
        let births = |had: u32| {
            let mut r = couples_in_one_town(80);
            for woman in (0..80).step_by(2) {
                r.kids[woman] = had;
            }
            r.pass_year(&mut Rng::mixed(11), &[], &[]);
            r.people.len() - 80
        };
        let (striving, settled) = (births(1), births(0));
        assert!(striving >= 8, "{striving} births from couples with a child");
        assert!(settled <= 6, "{settled} births from couples with none");
    }

    #[test]
    fn striving_births_still_stop_at_a_full_town() {
        let mut r = couples_in_one_town(TOWN_ROOM);
        for woman in (0..TOWN_ROOM).step_by(2) {
            r.kids[woman] = 1;
        }
        for _ in 0..3 {
            r.pass_year(&mut Rng::mixed(11), &[], &[]);
        }
        let living = r.living().len();
        assert!(living <= TOWN_ROOM, "{living} in a town of {TOWN_ROOM}");
    }

    #[test]
    fn each_year_passed_is_counted() {
        let (mut reg, mut rng) = Register::genesis(3, &[(Folk::Men, Allegiance::Independent)]);
        let start = reg.year;
        for n in 1..=3 {
            reg.pass_year(&mut rng, &[], &[]);
            assert_eq!(reg.year, start + n);
        }
    }

    use super::*;
    use crate::names_block::blocked;

    const TEST_TOWNS: SettlementId = 6;

    fn reg() -> Register {
        Register::lineage(5, TEST_TOWNS)
    }

    #[test]
    fn the_same_seed_gives_the_same_people() {
        assert_eq!(reg(), reg());
        assert_ne!(reg(), Register::lineage(6, TEST_TOWNS));
    }

    #[test]
    fn everyone_but_the_genesis_set_has_two_parents_born_before_them() {
        let r = reg();
        assert!(r.len() > 1_000, "{}", r.len());
        for id in 0..r.len() as PersonId {
            let p = r.get(id);
            assert_eq!(p.genesis(), id < MEN_GENESIS, "{id}");
            if let (Some(m), Some(f)) = (p.mother, p.father) {
                let (m, f) = (r.get(m), r.get(f));
                assert_eq!((m.sex, f.sex), (Sex::Female, Sex::Male));
                for parent in [m, f] {
                    assert!(
                        p.born - parent.born >= Folk::Men.pairing_age(),
                        "{} at {}",
                        parent.name(),
                        p.born
                    );
                }
                assert!(p.born - m.born <= Folk::Men.last_child_age());
            } else {
                assert!(p.mother.is_none() && p.father.is_none());
            }
        }
    }

    #[test]
    fn the_world_ends_with_a_living_people_of_every_age() {
        let r = reg();
        let living = r.living();
        assert!(
            (200..=TEST_TOWNS as usize * TOWN_ROOM + 100).contains(&living.len()),
            "{}",
            living.len()
        );
        let ages: Vec<i32> = living.iter().map(|&id| r.get(id).age(r.year)).collect();
        assert!(ages.iter().any(|&a| a < Folk::Men.adult_age()));
        assert!(ages.iter().filter(|&&a| a >= Folk::Men.adult_age()).count() > 100);
        assert!(ages.iter().any(|&a| a >= Folk::Men.old_age() - 10));
        assert!(ages.iter().all(|&a| a < Folk::Men.old_age() + 30));
        let deepest = (0..r.len() as PersonId)
            .map(|id| generation(&r, id))
            .max()
            .unwrap();
        assert!(deepest >= 7, "{deepest}");
    }

    #[test]
    fn partners_are_adults_of_pairing_age_and_never_close_kin() {
        let r = reg();
        let mut couples = 0;
        for id in r.living() {
            let p = r.get(id);
            if let Some(q) = p.partner {
                couples += 1;
                assert_eq!(r.get(q).partner, Some(id));
                assert!(r.get(q).alive());
                assert!(!r.close_kin(id, q));
                assert!(p.age(r.year) >= Folk::Men.pairing_age());
            }
        }
        assert!(couples > 50, "{couples}");
        let kids_with_parents: Vec<PersonId> = (MEN_GENESIS..r.len() as PersonId).collect();
        for &c in kids_with_parents.iter().take(200) {
            let p = r.get(c);
            for parent in p.parents() {
                assert!(r.close_kin(c, parent));
                if let Some(g) = r.get(parent).mother {
                    assert!(r.close_kin(c, g));
                }
            }
        }
    }

    #[test]
    fn close_kin_covers_siblings_and_cousins_but_not_second_cousins() {
        let mut rng = Rng::new(1);
        let mut r = Register::default();
        let mut person = |r: &mut Register, sex, mother, father| {
            r.people.push(Person {
                given: names::given(Tongue::Men, &mut rng, sex, "Test"),
                family: "Test".into(),
                sex,
                folk: Folk::Men,
                allegiance: Allegiance::Independent,
                born: 0,
                gone: None,
                cause: None,
                mother,
                father,
                partner: None,
                home: Home::Town(0),
                demon: false,
                warren: None,
            });
            (r.people.len() - 1) as PersonId
        };
        let (gm, gf) = (
            person(&mut r, Sex::Female, None, None),
            person(&mut r, Sex::Male, None, None),
        );
        let (a, b) = (
            person(&mut r, Sex::Female, Some(gm), Some(gf)),
            person(&mut r, Sex::Male, Some(gm), Some(gf)),
        );
        let (x, y) = (
            person(&mut r, Sex::Male, None, None),
            person(&mut r, Sex::Female, None, None),
        );
        let c1 = person(&mut r, Sex::Female, Some(a), Some(x));
        let c2 = person(&mut r, Sex::Male, Some(y), Some(b));
        let (z, w) = (
            person(&mut r, Sex::Male, None, None),
            person(&mut r, Sex::Female, None, None),
        );
        let s1 = person(&mut r, Sex::Female, Some(c1), Some(z));
        let s2 = person(&mut r, Sex::Male, Some(w), Some(c2));
        assert!(r.close_kin(a, b), "siblings");
        assert!(r.close_kin(c1, c2), "first cousins");
        assert!(r.close_kin(c1, gm), "grandparent");
        assert!(r.close_kin(c1, b), "uncle");
        assert!(!r.close_kin(s1, s2), "second cousins");
        assert!(!r.close_kin(x, y));
    }

    #[test]
    fn children_are_spirited_away_never_killed() {
        let mut r = reg();
        let child = r
            .living()
            .into_iter()
            .find(|&id| r.get(id).age(r.year) < Folk::Men.adult_age())
            .unwrap();
        r.end(child, Gone::Died);
        assert_eq!(r.get(child).gone, Some((r.year, Gone::SpiritedAway)));
        let adult = r
            .living()
            .into_iter()
            .find(|&id| r.get(id).partner.is_some())
            .unwrap();
        let partner = r.get(adult).partner.unwrap();
        r.end(adult, Gone::Died);
        assert_eq!(r.get(adult).gone, Some((r.year, Gone::Died)));
        assert_eq!(r.get(partner).partner, None);
        let all = Register::lineage(5, TEST_TOWNS);
        assert!((0..all.len() as PersonId).all(|id| {
            let p = all.get(id);
            match p.gone {
                Some((y, Gone::Died)) => y - p.born >= Folk::Men.adult_age(),
                _ => true,
            }
        }));
    }

    #[test]
    fn a_slain_demon_stills_its_warrens_line_wherever_they_live() {
        let (mut reg, mut rng) = Register::genesis(
            4,
            &[
                (Folk::Goblin, Allegiance::Faction(1)),
                (Folk::Goblin, Allegiance::Faction(2)),
                (Folk::Men, Allegiance::Faction(0)),
            ],
        );
        let mother_of = |reg: &Register, town: u32| {
            (town * GENESIS_PER_TOWN..(town + 1) * GENESIS_PER_TOWN)
                .find(|&id| reg.get(id).sex == Sex::Female)
                .unwrap()
        };
        let (a, b, men) = (mother_of(&reg, 0), mother_of(&reg, 1), mother_of(&reg, 2));
        assert_eq!(reg.get(a).warren, Some(1));
        assert_eq!(reg.get(b).warren, Some(2));
        assert_eq!(reg.get(men).warren, None);
        let before = reg.birth_odds(a);
        assert!(before > 0.0 && reg.birth_odds(b) > 0.0);
        let demon = reg.add_demon(&mut rng, Home::Town(0), Allegiance::Faction(1));
        assert_eq!(reg.get(demon).warren, Some(1));
        assert!(reg.stilled.is_empty());
        reg.end(men, Gone::Died);
        assert!(reg.stilled.is_empty(), "an ordinary death stills no one");
        let kid = reg.birth(a, Some(reg.father_for(a).unwrap_or(a + 1)), &mut rng);
        assert_eq!(reg.get(kid).warren, Some(1), "a child keeps the line");
        reg.end(demon, Gone::Died);
        assert_eq!(reg.stilled, vec![1]);
        reg.end(demon, Gone::Died);
        assert_eq!(reg.stilled, vec![1], "written once");
        reg.set_home(a, Home::Town(2));
        assert!(reg.is_stilled(a) && reg.is_stilled(kid));
        assert_eq!(reg.birth_odds(a), 0.0, "even in another town");
        assert_eq!(reg.birth_odds(kid), 0.0);
        assert!(!reg.is_stilled(b) && reg.birth_odds(b) > 0.0);
        assert!(!reg.is_stilled(men));
    }

    #[test]
    fn living_by_folk_counts_only_the_living_of_each_graphed_folk() {
        let (mut reg, _) = Register::genesis(
            4,
            &[
                (Folk::Goblin, Allegiance::Faction(1)),
                (Folk::Men, Allegiance::Faction(0)),
            ],
        );
        let g = GENESIS_PER_TOWN;
        assert_eq!(reg.living_by_folk(), [MEN_GENESIS, 0, 0, 0, g, 0]);
        reg.end(0, Gone::Died);
        assert_eq!(reg.living_by_folk()[4], g - 1);
        assert_eq!(reg.living_by_folk()[0], MEN_GENESIS);
        reg.set_folk(1, Folk::HalfElf);
        reg.set_folk(2, Folk::StagWildblood);
        let by = reg.living_by_folk();
        assert_eq!(
            (by[4], by[5]),
            (g - 3, 1),
            "a half-elf has a line of its own"
        );
        assert_eq!(
            by.iter().sum::<u32>(),
            MEN_GENESIS + g - 2,
            "wildblood have none"
        );
    }

    #[test]
    fn each_folk_pairs_with_its_own_and_only_elves_men_and_half_elves_across() {
        let wild = [
            Folk::StagWildblood,
            Folk::HareWildblood,
            Folk::BoarWildblood,
        ];
        let kin = [Folk::Elf, Folk::Men, Folk::HalfElf];
        for a in Folk::ALL {
            for b in Folk::ALL {
                let allowed = a == b
                    || (wild.contains(&a) && wild.contains(&b))
                    || (kin.contains(&a) && kin.contains(&b));
                assert_eq!(a.pairs_with(b), allowed, "{a:?} with {b:?}");
            }
        }
        let mut reg = Register {
            people: vec![born_at(Folk::Elf, 0), born_at(Folk::Orc, 0)],
            kids: vec![0, 0],
            year: 100,
            ..Register::default()
        };
        reg.people[1].sex = Sex::Male;
        assert!(!reg.can_pair(0, 1), "an elf and an orc");
        reg.people[1].folk = Folk::Men;
        assert!(reg.can_pair(0, 1), "an elf and a man");
        reg.people[1].folk = Folk::Dwarf;
        assert_eq!(reg.find_partner(0, &[1, 1, 1], &mut Rng::new(2)), None);
    }

    #[test]
    fn an_elf_and_a_man_pair_a_little_more_than_one_time_in_ten() {
        let mut people = vec![born_at(Folk::Elf, 0)];
        people.extend((0..6).map(|_| {
            let mut man = born_at(Folk::Men, 0);
            man.sex = Sex::Male;
            man
        }));
        let mut reg = Register::of_people(people);
        reg.year = 100;
        let pool: Vec<PersonId> = (1..7).collect();
        let tries = 6000;
        let paired = (0..tries)
            .filter(|&i| reg.find_partner(0, &pool, &mut Rng::mixed(i)).is_some())
            .count();
        let rate = paired as f32 / tries as f32;
        let wanted = ELF_WEDS_OUT * (1.0 - SAME_SEX_SHARE);
        assert!((rate - wanted).abs() < 0.015, "{rate} against {wanted}");
        assert!(rate > 0.12, "more often than the old tenth: {rate}");
        let own = born_at(Folk::Elf, 0);
        let mut elves = vec![own.clone()];
        elves.extend((0..6).map(|_| {
            let mut man = own.clone();
            man.sex = Sex::Male;
            man
        }));
        let mut reg = Register::of_people(elves);
        reg.year = 100;
        let kin = (0..tries)
            .filter(|&i| reg.find_partner(0, &pool, &mut Rng::mixed(i)).is_some())
            .count();
        assert!(
            kin > tries as usize * 9 / 10,
            "an elf finds an elf at once: {kin}"
        );
    }

    #[test]
    fn the_elf_and_men_towns_each_share_two_hundred_at_genesis() {
        let towns = [
            (Folk::Men, Allegiance::Faction(0)),
            (Folk::Elf, Allegiance::Faction(1)),
            (Folk::Dwarf, Allegiance::Faction(2)),
            (Folk::Elf, Allegiance::Faction(1)),
            (Folk::Elf, Allegiance::Faction(1)),
            (Folk::Men, Allegiance::Faction(0)),
        ];
        let (reg, _) = Register::genesis(7, &towns);
        let count = |town: SettlementId| {
            (0..reg.len() as PersonId)
                .filter(|&id| reg.get(id).home == Home::Town(town))
                .count()
        };
        let g = GENESIS_PER_TOWN as usize;
        assert_eq!([0, 1, 2, 3, 4, 5].map(count), [100, 67, g, 67, 66, 100]);
        let of = |folk| reg.people.iter().filter(move |p| p.folk == folk);
        assert_eq!(of(Folk::Elf).count(), ELF_GENESIS as usize);
        assert_eq!(of(Folk::Men).count(), MEN_GENESIS as usize);
        assert_eq!(of(Folk::Dwarf).count(), g);
        let women = (0..reg.len() as PersonId).filter(|&id| reg.get(id).sex == Sex::Female);
        assert_eq!(women.count(), reg.len() / 2);
    }

    #[test]
    fn an_elf_woman_with_no_man_may_conceive_alone_and_the_child_is_hers() {
        let mut reg = Register {
            people: vec![born_at(Folk::Elf, 0), born_at(Folk::Men, 0)],
            kids: vec![0, 0],
            year: Folk::Elf.pairing_age(),
            ..Register::default()
        };
        let alone = reg.alone_odds(0).expect("an elf woman of age");
        assert!((alone - reg.birth_odds(0) * ELF_ALONE).abs() < 1e-6);
        assert_eq!(reg.alone_odds(1), None, "a woman of men");
        reg.year -= 1;
        assert_eq!(reg.alone_odds(0), None, "too young");
        reg.year = Folk::Elf.last_child_age() + 1;
        assert_eq!(reg.alone_odds(0), None, "too old");
        reg.year = 100;
        let kid = reg.birth(0, None, &mut Rng::new(4));
        let p = reg.get(kid);
        assert_eq!((p.folk, p.father, p.mother), (Folk::Elf, None, Some(0)));
        assert_eq!(p.family, reg.get(0).family);
        assert!(!p.genesis());
        let sire = reg.born_of(kid).expect("born of nature");
        assert!(ELF_SIRES.contains(&sire));
        assert_eq!(reg.born_of(kid), Some(sire), "the same each time");
        assert_eq!(reg.born_of(0), None, "of the first people");
        let kids: Vec<PersonId> = (0..40)
            .map(|_| reg.birth(0, None, &mut Rng::new(4)))
            .collect();
        let sires: std::collections::BTreeSet<_> =
            kids.iter().filter_map(|&k| reg.born_of(k)).collect();
        assert!(sires.len() > 5, "{sires:?}");
        reg.people[1].sex = Sex::Male;
        reg.people[1].folk = Folk::Elf;
        reg.pair(0, 1);
        assert_eq!(reg.alone_odds(0), None, "she has a man");
    }

    #[test]
    fn partners_are_close_in_age_but_an_elf_and_a_man_may_be_any_years_apart() {
        let mut reg = Register {
            people: vec![
                born_at(Folk::Men, 0),
                born_at(Folk::Men, 20),
                born_at(Folk::Men, 21),
            ],
            kids: vec![0; 3],
            year: 200,
            ..Register::default()
        };
        assert!(reg.can_pair(0, 1), "20 years apart");
        assert!(!reg.can_pair(0, 2), "21 years apart");
        reg.people[0].folk = Folk::Dwarf;
        reg.people[2].folk = Folk::Dwarf;
        assert!(reg.can_pair(0, 2), "a dwarf's 20 years are longer");
        reg.people[0].folk = Folk::Elf;
        reg.people[2].folk = Folk::Men;
        reg.people[0].born = -300;
        assert!(reg.can_pair(0, 2), "an elf and a man");
        reg.people[2].folk = Folk::HalfElf;
        assert!(reg.can_pair(0, 2), "an elf and a half-elf");
        reg.people[0].folk = Folk::Men;
        assert!(reg.can_pair(0, 2), "a man and a half-elf");
        reg.people[0].folk = Folk::HalfElf;
        assert!(!reg.can_pair(0, 2), "two half-elves keep to their years");
    }

    #[test]
    fn an_elf_mostly_turns_down_a_man_but_not_a_half_elf() {
        let mut reg = Register {
            people: vec![born_at(Folk::Elf, 0), born_at(Folk::Men, 0)],
            kids: vec![0, 0],
            year: 100,
            ..Register::default()
        };
        reg.people[1].sex = Sex::Male;
        let mut rng = Rng::new(9);
        let took = (0..2000)
            .filter(|_| reg.find_partner(0, &[1], &mut rng).is_some())
            .count();
        let expected = 2000.0 * (1.0 - SAME_SEX_SHARE) * ELF_WEDS_OUT;
        assert!(
            (took as f32 - expected).abs() < 50.0,
            "{took} against {expected}"
        );
        reg.people[0].folk = Folk::Men;
        let took = (0..200)
            .filter(|_| reg.find_partner(0, &[1], &mut rng).is_some())
            .count();
        assert!(took > 180, "two men of men: {took}");
        reg.people[0].folk = Folk::Elf;
        reg.people[1].folk = Folk::HalfElf;
        let took = (0..200)
            .filter(|_| reg.find_partner(0, &[1], &mut rng).is_some())
            .count();
        assert!(took > 180, "an elf takes a half-elf as an elf: {took}");
    }

    #[test]
    fn a_fifth_of_the_children_of_an_elf_and_a_man_are_elves_and_the_rest_half_elves() {
        let mut reg = Register {
            people: vec![born_at(Folk::Elf, 0), born_at(Folk::Men, 0)],
            kids: vec![0, 0],
            ..Register::default()
        };
        reg.people[1].sex = Sex::Male;
        let mut rng = Rng::new(11);
        let kids: Vec<PersonId> = (0..2000).map(|_| reg.birth(0, Some(1), &mut rng)).collect();
        let elves = kids
            .iter()
            .filter(|&&k| reg.get(k).folk == Folk::Elf)
            .count();
        assert!((340..460).contains(&elves), "{elves} of 2000");
        for &k in &kids {
            let p = reg.get(k);
            assert!(matches!(p.folk, Folk::Elf | Folk::HalfElf), "{:?}", p.folk);
            let parent = if p.folk == Folk::Elf { 0 } else { 1 };
            assert_eq!(
                p.family,
                reg.get(parent).family,
                "the family name goes with the folk"
            );
        }
        reg.people[0].folk = Folk::HareWildblood;
        reg.people[1].folk = Folk::StagWildblood;
        let others: Vec<PersonId> = (0..200).map(|_| reg.birth(0, Some(1), &mut rng)).collect();
        assert!(
            others
                .iter()
                .any(|&k| reg.get(k).folk == Folk::HareWildblood)
        );
        assert!(
            others
                .iter()
                .any(|&k| reg.get(k).folk == Folk::StagWildblood)
        );
    }

    #[test]
    fn three_in_four_children_of_a_half_elf_and_a_man_are_men() {
        let mut reg = Register {
            people: vec![born_at(Folk::HalfElf, 0), born_at(Folk::Men, 0)],
            kids: vec![0, 0],
            ..Register::default()
        };
        reg.people[1].sex = Sex::Male;
        reg.people[1].family = "Man".into();
        let mut rng = Rng::new(12);
        let mut born = |reg: &mut Register, folk: Folk| {
            let kids: Vec<PersonId> = (0..2000).map(|_| reg.birth(0, Some(1), &mut rng)).collect();
            let n = kids.iter().filter(|&&k| reg.get(k).folk == folk).count();
            (kids, n)
        };
        let (kids, men) = born(&mut reg, Folk::Men);
        assert!((1400..1600).contains(&men), "{men} men of 2000");
        // Both parents are named as men are, so the surname is the couple's
        // and does not follow the folk a child takes.
        let surname = reg.get(kids[0]).family.clone();
        assert!(["Test", "Man"].contains(&surname.as_str()), "{surname}");
        for &k in &kids {
            let p = reg.get(k);
            assert!(matches!(p.folk, Folk::Men | Folk::HalfElf), "{:?}", p.folk);
            assert_eq!(p.family, surname);
            assert_eq!(p.tongue(), Tongue::Men, "a half-elf is named as men are");
        }
        reg.people[1].folk = Folk::Elf;
        let (_, elves) = born(&mut reg, Folk::Elf);
        assert!((520..680).contains(&elves), "{elves} elves of 2000");
        reg.people[1].folk = Folk::HalfElf;
        let (_, halves) = born(&mut reg, Folk::HalfElf);
        assert_eq!(halves, 2000);
    }

    #[test]
    fn half_elves_live_between_men_and_elves_and_speak_as_men() {
        let h = Folk::HalfElf;
        assert_eq!(h.children_per_family(), 3);
        assert_eq!(h.speech(), Folk::Men);
        assert_eq!(Folk::Elf.speech(), Folk::Elf);
        let mut reg = Register {
            people: vec![born_at(h, 0)],
            kids: vec![0],
            year: 40,
            ..Register::default()
        };
        assert_eq!(reg.alone_odds(0), None, "no half-elf conceives alone");
        reg.people[0].folk = Folk::Elf;
        reg.year = 100;
        assert!(reg.alone_odds(0).is_some());
        assert!(Folk::Men.old_age() < h.old_age() && h.old_age() < Folk::Elf.old_age());
    }

    #[test]
    fn goblins_breed_a_little_less_than_men() {
        let (reg, _) = Register::genesis(
            4,
            &[
                (Folk::Goblin, Allegiance::Faction(1)),
                (Folk::Men, Allegiance::Faction(0)),
            ],
        );
        let goblin = (0..GENESIS_PER_TOWN)
            .find(|&i| reg.get(i).sex == Sex::Female)
            .unwrap();
        let odds = reg.birth_odds(goblin);
        assert!((odds - Folk::Goblin.birth_chance() * WARREN_BREEDING).abs() < 1e-6);
    }

    #[test]
    fn a_demon_is_named_in_the_dark_tongue_and_holds_no_blocked_term() {
        let mut reg = Register::default();
        let mut rng = Rng::new(3);
        for _ in 0..200 {
            let demon = reg.add_demon(&mut rng, Home::Town(0), Allegiance::Independent);
            let p = reg.get(demon);
            assert!(!blocked(&p.name()));
            assert_eq!(p.tongue(), Tongue::Demon);
            assert!(p.name_meaning().is_some_and(|m| !m.contains("Undying")));
        }
    }

    #[test]
    fn a_person_is_named_in_their_folks_tongue_and_can_say_what_it_means() {
        let folks = [
            (Folk::Men, true),
            (Folk::Elf, true),
            (Folk::Dwarf, true),
            (Folk::Orc, true),
            (Folk::Goblin, false),
            (Folk::StagWildblood, true),
        ];
        for (folk, meant) in folks {
            let reg = Register::seeded_lineage(5, &[(folk, Allegiance::Independent)]);
            assert!(reg.people.iter().all(|p| p.folk == folk));
            assert!(
                reg.people
                    .iter()
                    .all(|p| p.name_meaning().is_some() == meant),
                "{folk:?}"
            );
        }
    }

    /// `count` couples of men, she a Silverberg and he a Steinhof.
    fn surnamed_couples(count: usize) -> Register {
        let mut r = couples_in_one_town(count * 2);
        for (i, p) in r.people.iter_mut().enumerate() {
            p.family = if i % 2 == 0 { "Silverberg" } else { "Steinhof" }.into();
        }
        r
    }

    fn surname_of_a_child(r: &mut Register, mother: PersonId, rng: &mut Rng) -> String {
        let child = r.birth(mother, Some(mother + 1), rng);
        r.get(child).family.clone()
    }

    #[test]
    fn full_siblings_share_a_surname_and_some_couples_make_a_new_one() {
        let mut r = surnamed_couples(600);
        let mut rng = Rng::new(3);
        let (mut own, mut hybrid, mut new) = (0, 0, 0);
        for mother in (0..1200).step_by(2) {
            let first = surname_of_a_child(&mut r, mother, &mut rng);
            for _ in 0..3 {
                assert_eq!(surname_of_a_child(&mut r, mother, &mut rng), first);
            }
            match first.as_str() {
                "Silverberg" | "Steinhof" => own += 1,
                "Silverhof" | "Steinberg" => hybrid += 1,
                _ => new += 1,
            }
            assert!(names::splits(Tongue::Men, &first), "{first}");
        }
        assert!(
            own > hybrid && hybrid > 0 && new > 0,
            "{own} {hybrid} {new}"
        );
    }

    #[test]
    fn a_hybrid_surname_shows_its_meaning_on_its_bearer() {
        let mut r = surnamed_couples(100);
        let mut rng = Rng::new(3);
        let child = (0..200)
            .step_by(2)
            .find_map(|mother| {
                let child = r.birth(mother, Some(mother + 1), &mut rng);
                (r.get(child).family == "Silverhof").then_some(child)
            })
            .expect("a Silverhof");
        let words = r.get(child).name_meaning().expect("meant");
        assert!(
            words.ends_with("Silverhof means silver farmstead"),
            "{words}"
        );
    }

    #[test]
    fn the_same_couple_gives_the_same_surname_every_time() {
        let names = || {
            let mut r = surnamed_couples(50);
            let mut rng = Rng::new(3);
            (0..100)
                .step_by(2)
                .map(|m| surname_of_a_child(&mut r, m, &mut rng))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(), names());
    }

    #[test]
    fn an_elder_sibling_s_surname_stands_as_in_an_old_save() {
        let mut r = surnamed_couples(1);
        let mut rng = Rng::new(3);
        surname_of_a_child(&mut r, 0, &mut rng);
        r.people[2].family = "Oldname".into();
        assert_eq!(surname_of_a_child(&mut r, 0, &mut rng), "Oldname");
    }

    #[test]
    fn only_a_full_sibling_of_the_same_tongue_hands_down_its_surname() {
        let mut r = surnamed_couples(2);
        let mut rng = Rng::new(3);
        surname_of_a_child(&mut r, 0, &mut rng);
        let elder = r.people.len() - 1;
        r.people[elder].family = "Oldname".into();
        r.people[elder].father = Some(3);
        assert_ne!(surname_of_a_child(&mut r, 0, &mut rng), "Oldname");
        r.people.truncate(elder + 1);
        r.people[elder].father = Some(1);
        r.people[elder].folk = Folk::Dwarf;
        assert_ne!(surname_of_a_child(&mut r, 0, &mut rng), "Oldname");
    }

    #[test]
    fn a_surname_that_does_not_split_or_is_of_another_tongue_is_passed_whole() {
        for (folk, odd) in [(Folk::Men, "Oldname"), (Folk::Dwarf, "Brakgald")] {
            let mut r = surnamed_couples(300);
            let mut rng = Rng::new(3);
            for mother in (0..600).step_by(2) {
                r.people[mother + 1].folk = folk;
                r.people[mother + 1].family = odd.into();
                let name = surname_of_a_child(&mut r, mother as PersonId, &mut rng);
                assert!(name == "Silverberg" || name == odd, "{folk:?} {name}");
            }
        }
    }

    #[test]
    fn founders_of_a_tongue_each_have_their_own_surname() {
        let folk = [Folk::Men, Folk::Elf, Folk::Dwarf, Folk::Orc];
        let towns: Vec<_> = folk.map(|f| (f, Allegiance::Independent)).to_vec();
        let (r, _) = Register::genesis(5, &towns);
        let names: std::collections::HashSet<_> = r.people.iter().map(|p| &p.family).collect();
        assert_eq!(names.len(), r.people.len());
        let full = vec![(Folk::BoarWildblood, Allegiance::Independent); 12];
        let (r, _) = Register::genesis(5, &full);
        let names: std::collections::HashSet<_> = r.people.iter().map(|p| &p.family).collect();
        assert!(r.people.len() > names::families(Tongue::Boar).len());
        assert_eq!(names.len(), names::families(Tongue::Boar).len());
    }

    #[test]
    fn names_follow_the_sex_rules() {
        let r = reg();
        for id in 0..r.len() as PersonId {
            let p = r.get(id);
            assert!(p.given.is_ascii() && p.family.is_ascii());
            let last = p.given.chars().last().unwrap();
            assert_eq!("aeiou".contains(last), p.sex == Sex::Female, "{}", p.given);
            // A child has a parent's surname, or, where both parents' surnames
            // split in one tongue, a hybrid or a new one of that tongue.
            if let Some(f) = p.father {
                let (m, f) = (r.get(p.mother.unwrap()), r.get(f));
                if p.family != m.family && p.family != f.family {
                    let tongue = p.folk.tongue();
                    for name in [&p.family, &m.family, &f.family] {
                        assert!(names::splits(tongue, name), "{name} of {}", p.name());
                    }
                }
            }
        }
    }

    #[test]
    fn history_takes_only_adults_keeps_families_small_and_uses_both_family_names() {
        let r = reg();
        assert!(
            (0..r.len() as PersonId).all(|id| r.get(id).gone.is_none_or(|(_, g)| g == Gone::Died))
        );
        let mut from_mother = 0;
        let mut from_father = 0;
        for id in MEN_GENESIS..r.len() as PersonId {
            let p = r.get(id);
            let (m, f) = (p.mother.unwrap(), p.father.unwrap());
            let full = r
                .children(m)
                .filter(|&c| r.get(c).father == Some(f))
                .count() as u32;
            assert!(
                full <= Folk::Men.children_per_family(),
                "{} has {full}",
                r.get(m).name()
            );
            if r.get(m).family != r.get(f).family {
                if p.family == r.get(m).family {
                    from_mother += 1;
                } else if p.family == r.get(f).family {
                    from_father += 1;
                }
            }
        }
        assert!(
            from_mother > 100 && from_father > 100,
            "{from_mother} {from_father}"
        );
    }

    #[test]
    fn nobody_pairs_before_eighteen() {
        let person = |sex, born| Person {
            given: "Test".into(),
            family: "Test".into(),
            sex,
            folk: Folk::Men,
            allegiance: Allegiance::Independent,
            born,
            gone: None,
            cause: None,
            mother: None,
            father: None,
            partner: None,
            home: Home::Town(0),
            demon: false,
            warren: None,
        };
        let mut r = Register {
            people: vec![person(Sex::Female, 0), person(Sex::Male, -20)],
            kids: vec![0, 0],
            year: Folk::Men.pairing_age() - 1,
            ..Register::default()
        };
        assert!(!r.can_pair(0, 1));
        r.year += 1;
        assert!(r.can_pair(0, 1));
    }

    const FOLKS: [Folk; 5] = [Folk::Men, Folk::Dwarf, Folk::Elf, Folk::Orc, Folk::Goblin];

    fn born_at(folk: Folk, born: i32) -> Person {
        Person {
            given: "Test".into(),
            family: "Test".into(),
            sex: Sex::Female,
            folk,
            allegiance: Allegiance::Independent,
            born,
            gone: None,
            cause: None,
            mother: None,
            father: None,
            partner: None,
            home: Home::Town(0),
            demon: false,
            warren: None,
        }
    }

    #[test]
    fn each_folk_has_its_own_adult_and_old_age() {
        let table = [
            (Folk::Men, 16, 70),
            (Folk::Dwarf, 30, 200),
            (Folk::Elf, 60, 600),
            (Folk::Orc, 12, 50),
            (Folk::Goblin, 10, 40),
            (Folk::HalfElf, 20, 180),
        ];
        for (folk, adult, old) in table {
            assert_eq!((folk.adult_age(), folk.old_age()), (adult, old), "{folk:?}");
            let p = born_at(folk, 0);
            assert_eq!(p.stage(adult - 1), LifeStage::Child, "{folk:?}");
            assert_eq!(p.stage(adult), LifeStage::Adult, "{folk:?}");
            assert_eq!(p.stage(old - 1), LifeStage::Adult, "{folk:?}");
            assert_eq!(p.stage(old), LifeStage::Elder, "{folk:?}");
        }
        assert_eq!(Folk::StagWildblood.adult_age(), 16);
        assert_eq!(Folk::HareWildblood.old_age(), 70);
        assert_eq!(Folk::BoarWildblood.adult_age(), 16);
        let elf = born_at(Folk::Elf, 0);
        assert_eq!(elf.stage(30), LifeStage::Child);
        assert_eq!(elf.stage(60), LifeStage::Adult);
        assert_eq!(born_at(Folk::Dwarf, 0).stage(200), LifeStage::Elder);
    }

    #[test]
    fn the_ages_of_childhood_scale_with_adulthood() {
        let ages = |f: Folk| {
            (
                f.hauling_age(),
                f.farming_age(),
                f.learning_age(),
                f.pairing_age(),
                f.last_child_age(),
            )
        };
        assert_eq!(ages(Folk::Men), (6, 10, 10, 18, 45));
        assert_eq!(ages(Folk::Dwarf), (11, 19, 19, 34, 129));
        assert_eq!(ages(Folk::Elf), (23, 38, 38, 68, 386));
        assert_eq!(ages(Folk::Orc), (5, 8, 8, 14, 32));
        assert_eq!(ages(Folk::Goblin), (4, 6, 6, 11, 26));
    }

    #[test]
    fn death_odds_are_zero_under_old_age_and_stretch_with_it() {
        for folk in FOLKS {
            assert_eq!(folk.age_death_odds(folk.old_age() - 1), 0.0, "{folk:?}");
            assert!(folk.age_death_odds(folk.old_age()) > 0.0, "{folk:?}");
        }
        let close = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(close(Folk::Men.age_death_odds(70), 0.05));
        assert!(close(Folk::Men.age_death_odds(75), 0.30));
        assert!(close(Folk::Elf.age_death_odds(600), 0.05 * 70.0 / 600.0));
        assert!(close(
            Folk::Elf.age_death_odds(610),
            11.0 * 0.05 * 70.0 / 600.0
        ));
        assert!(close(Folk::Goblin.age_death_odds(40), 0.05 * 70.0 / 40.0));
        assert!(close(Folk::Men.early_death_odds(), 0.004));
        assert!(close(Folk::Elf.early_death_odds(), 0.004 * 70.0 / 600.0));
        assert!(close(Folk::Goblin.early_death_odds(), 0.004 * 70.0 / 40.0));
    }

    #[test]
    fn only_orcs_seek_death_and_only_from_nine_tenths_of_their_old_age() {
        assert_eq!(Folk::Orc.old_age(), 50);
        assert!(!Folk::Orc.seeks_death(44));
        assert!(Folk::Orc.seeks_death(45));
        assert!(Folk::Orc.seeks_death(46));
        assert!(Folk::Orc.seeks_death(90));
        for folk in FOLKS.into_iter().filter(|&f| f != Folk::Orc) {
            let ninetenths = (folk.old_age() * 9 + 9) / 10;
            assert!(!folk.seeks_death(ninetenths), "{folk:?}");
            assert!(!folk.seeks_death(folk.old_age() * 3), "{folk:?}");
        }
        let mut orc = born_at(Folk::Orc, -45);
        assert!(orc.seeks_death(0));
        assert!(!born_at(Folk::Orc, -44).seeks_death(0));
        orc.demon = true;
        assert!(!orc.seeks_death(0));
    }

    fn old_orcs(count: usize, age: i32) -> Register {
        let mut r = Register::of_people((0..count).map(|_| born_at(Folk::Orc, -age)).collect());
        r.year = 0;
        r
    }

    #[test]
    fn an_old_orc_rarely_dies_in_bed_and_the_history_says_it_was_denied() {
        let mut r = old_orcs(1000, 55);
        r.pass_year(&mut Rng::mixed(3), &[], &[]);
        let dead: Vec<PersonId> = (0..1000).filter(|&id| !r.get(id).alive()).collect();
        let odds = Folk::Orc.age_death_odds(56);
        assert!(odds > 0.4, "{odds}");
        assert!(
            (50..130).contains(&dead.len()),
            "denied share, not the usual {odds}: {}",
            dead.len()
        );
        let told = (r.history.entries().iter())
            .filter(|e| matches!(e.what, Happened::DeniedDeath { .. }))
            .count();
        assert_eq!(told, dead.len());
        assert!(
            dead.iter()
                .all(|&id| r.get(id).cause == Some(DeathCause::OldAge))
        );
    }

    #[test]
    fn an_orc_under_nine_tenths_or_of_another_folk_dies_as_usual() {
        let mut young = old_orcs(1000, 43);
        young.pass_year(&mut Rng::mixed(3), &[], &[]);
        assert!(
            young
                .history
                .entries()
                .iter()
                .all(|e| !matches!(e.what, Happened::DeniedDeath { .. }))
        );
        let mut men = Register::of_people((0..200).map(|_| born_at(Folk::Men, -100)).collect());
        men.year = 0;
        men.pass_year(&mut Rng::mixed(3), &[], &[]);
        assert!(
            (0..200).all(|id| !men.get(id).alive()),
            "men past 100 all die"
        );
        assert!(
            men.history
                .entries()
                .iter()
                .all(|e| !matches!(e.what, Happened::DeniedDeath { .. }))
        );
    }

    #[test]
    fn an_orc_ruler_is_not_told_of_as_denied() {
        let mut r = old_orcs(300, 60);
        let rulers: Vec<PersonId> = (0..300).collect();
        r.pass_year(&mut Rng::mixed(5), &[], &rulers);
        assert!((0..300).any(|id| !r.get(id).alive()));
        assert!(
            r.history
                .entries()
                .iter()
                .all(|e| !matches!(e.what, Happened::DeniedDeath { .. }))
        );
    }

    #[test]
    fn elves_past_old_age_do_not_die_of_it_while_an_elven_ruler_holds_the_first_star() {
        let mut r = Register::of_people(vec![
            born_at(Folk::Elf, -1000),
            born_at(Folk::Elf, -1000),
            born_at(Folk::Men, -80),
        ]);
        r.year = 0;
        assert!(r.age_death_odds_of(1) > 0.0);
        r.ring = Some(0);
        r.weigh_star(&[seat(Folk::Elf, 0)]);
        assert!(r.ring_keeps_elves());
        assert_eq!(r.age_death_odds_of(1), 0.0);
        assert!(r.age_death_odds_of(2) > 0.0, "men still age");
        let mut rng = Rng::mixed(7);
        for _ in 0..50 {
            r.pass_year(&mut rng, &[], &[]);
        }
        assert!(r.get(1).alive());
    }

    #[test]
    fn old_age_returns_when_no_elven_ruler_holds_the_first_star() {
        let mut r = Register::of_people(vec![
            born_at(Folk::Elf, -1000),
            born_at(Folk::Elf, -1000),
            born_at(Folk::Men, 0),
        ]);
        r.year = 0;
        let realms = [seat(Folk::Elf, 0), seat(Folk::Men, 2), seat(Folk::Men, 1)];
        let mut weighed = |set: &dyn Fn(&mut Register)| {
            r.ring = Some(0);
            (r.ring_lost, r.ring_colony) = (false, false);
            r.weigh_star(&realms);
            assert!(r.ring_keeps_elves());
            set(&mut r);
            r.weigh_star(&realms);
            assert!(!r.ring_keeps_elves());
            assert!(r.age_death_odds_of(1) > 0.0);
        };
        weighed(&|r| r.ring = Some(2));
        weighed(&|r| r.ring = Some(1));
        weighed(&|r| r.ring_lost = true);
        weighed(&|r| r.ring_colony = true);
    }

    #[test]
    fn a_king_dying_leaves_no_gap_for_the_old_to_die_in() {
        let mut r = Register::of_people(vec![
            born_at(Folk::Elf, -1000),
            born_at(Folk::Elf, -1000),
            born_at(Folk::Elf, -1000),
        ]);
        r.year = 0;
        let realms = [seat(Folk::Elf, 0)];
        r.ring = Some(0);
        r.end(0, Gone::Died);
        assert!(!r.get(0).alive());
        r.weigh_star(&realms);
        assert!(r.ring_keeps_elves());
        assert_eq!(r.age_death_odds_of(1), 0.0);
        r.year = 1;
        r.weigh_star(&realms);
        assert!(
            !r.ring_keeps_elves(),
            "a holder long dead with no heir keeps nothing"
        );
    }

    fn seat(folk: Folk, ruler: PersonId) -> Faction {
        Faction {
            name: "Realm".into(),
            folk,
            towns: vec![0],
            ruler: Some(ruler),
            law: SuccessionLaw::Bloodline,
            named_heir: None,
        }
    }

    /// Who fell ill and died of it over `years`, of the elves and of the
    /// half-elves.
    fn ill(r: &mut Register, rng: &mut Rng, factions: &[Faction], years: u32) -> (usize, usize) {
        let dead = |r: &Register, folk| {
            (0..r.len() as PersonId)
                .filter(|&id| {
                    r.get(id).folk == folk && r.get(id).cause == Some(DeathCause::Illness)
                })
                .count()
        };
        let before = (dead(r, Folk::Elf), dead(r, Folk::HalfElf));
        for _ in 0..years {
            r.pass_year(rng, &[], &[0, 1]);
            r.weigh_star(factions);
        }
        (
            dead(r, Folk::Elf) - before.0,
            dead(r, Folk::HalfElf) - before.1,
        )
    }

    #[test]
    fn the_first_star_keeps_elves_from_illness_only_while_an_elven_ruler_has_it() {
        // 0 rules the elves, 1 rules the men, then elves and half-elves.
        let mut people = vec![born_at(Folk::Elf, -100), born_at(Folk::Men, -20)];
        people.extend((0..4000).map(|i| {
            let folk = if i % 2 == 0 { Folk::Elf } else { Folk::HalfElf };
            born_at(folk, -60)
        }));
        let mut r = Register::of_people(people);
        r.year = 0;
        let realms = [seat(Folk::Elf, 0), seat(Folk::Men, 1)];
        let mut rng = Rng::mixed(11);
        r.ring = Some(0);
        r.weigh_star(&realms);
        let (elves, half) = ill(&mut r, &mut rng, &realms, 15);
        assert_eq!(elves, 0);
        assert!(half > 0, "a half-elf still falls ill");
        r.ring = Some(1);
        r.weigh_star(&realms);
        assert!(ill(&mut r, &mut rng, &realms, 15).0 > 0);
        r.ring = Some(0);
        r.weigh_star(&realms);
        assert_eq!(ill(&mut r, &mut rng, &realms, 15).0, 0);
        let told: Vec<&Happened> = (r.history.entries().iter())
            .map(|e| &e.what)
            .filter(|w| {
                matches!(
                    w,
                    Happened::BlessingLost { .. } | Happened::BlessingBack { .. }
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                &Happened::BlessingLost {
                    old: 0,
                    now: 1,
                    hands: StarHands::Held
                },
                &Happened::BlessingBack {
                    old: 1,
                    hands: StarHands::Held,
                    now: 0,
                    realm: 0
                },
            ]
        );
        // An elf who rules no realm gets the elves nothing by holding it.
        r.ring = Some(2);
        r.weigh_star(&realms);
        assert!(ill(&mut r, &mut rng, &realms, 15).0 > 0);
    }

    #[test]
    fn elves_can_still_die_other_ways_while_the_first_star_is_held() {
        let mut r = Register::of_people(vec![born_at(Folk::Elf, -1000), born_at(Folk::Elf, -1000)]);
        r.year = 0;
        r.ring = Some(0);
        r.end(1, Gone::Died);
        assert!(!r.get(1).alive());
    }

    #[test]
    fn births_scale_with_the_years_of_bearing_and_the_family_cap() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(close(Folk::Men.birth_chance(), 0.3));
        assert!(close(Folk::Dwarf.birth_chance(), 0.3 * 27.0 / 95.0));
        assert!(close(Folk::Elf.birth_chance(), 0.3 * 27.0 / 318.0));
        assert!(close(Folk::Orc.birth_chance(), 0.3 * 27.0 / 18.0));
        assert!(close(Folk::Goblin.birth_chance(), 0.3 * 27.0 / 15.0));
        let caps: Vec<u32> = FOLKS.iter().map(|f| f.children_per_family()).collect();
        assert_eq!(caps, [4, 4, 2, 6, 8]);
        let mut r = Register {
            people: vec![born_at(Folk::Elf, 0)],
            kids: vec![2],
            ..Register::default()
        };
        assert_eq!(r.birth_odds(0), 0.0);
        r.kids[0] = 1;
        assert!(close(r.birth_odds(0), Folk::Elf.birth_chance() * 0.5));
    }

    #[test]
    fn a_woman_has_no_children_past_her_folks_last_child_age() {
        let mut r = Register::default();
        let mut man = born_at(Folk::Elf, 0);
        man.sex = Sex::Male;
        r.people = vec![born_at(Folk::Elf, 0), man];
        r.kids = vec![0, 0];
        r.people[0].partner = Some(1);
        r.people[1].partner = Some(0);
        r.year = Folk::Elf.last_child_age();
        assert_eq!(r.father_for(0), Some(1));
        r.year += 1;
        assert_eq!(r.father_for(0), None);
    }

    #[test]
    fn the_cap_lets_a_count_reach_the_ratio_and_no_more() {
        assert!(one_more_fits(0, 1, 1.0));
        assert!(!one_more_fits(1, 1, 1.0));
        assert!(one_more_fits(49, 100, 0.5));
        assert!(!one_more_fits(50, 100, 0.5));
        assert!(!one_more_fits(0, 0, 1.0));
    }

    #[test]
    fn wildblood_and_orcs_are_born_only_while_men_and_elves_outnumber_them() {
        let born = |folk: Folk, kin: &[Folk]| {
            let mut towns = vec![(folk, Allegiance::Independent)];
            towns.extend(kin.iter().map(|&f| (f, Allegiance::Independent)));
            let (mut reg, mut rng) = Register::genesis(5, &towns);
            let start = reg.len();
            for _ in 0..30 {
                reg.pass_year(&mut rng, &[], &[]);
            }
            (start..reg.len())
                .filter(|&i| reg.people[i].folk == folk)
                .count()
        };
        for folk in [Folk::Orc, Folk::StagWildblood, Folk::HareWildblood] {
            assert_eq!(born(folk, &[]), 0, "{folk:?} with no men or elves");
            assert!(born(folk, &[Folk::Men; 6]) > 0, "{folk:?} beside men");
        }
        assert!(born(Folk::Dwarf, &[]) > 0, "dwarves are not capped");
        assert!(born(Folk::Goblin, &[]) > 0, "goblins are not capped");
    }

    #[test]
    fn orcs_may_be_as_many_as_men_and_elves_and_wildblood_only_half() {
        let towns =
            [Folk::Orc, Folk::StagWildblood, Folk::Elf].map(|f| (f, Allegiance::Independent));
        let (mut reg, mut rng) = Register::genesis(5, &towns);
        // Twenty orcs and twenty wildblood beside 28 elves: over half as
        // many, under as many.
        for (folk, keep) in [(Folk::Orc, 20), (Folk::StagWildblood, 20), (Folk::Elf, 28)] {
            let of_folk: Vec<PersonId> = reg
                .living()
                .into_iter()
                .filter(|&id| reg.get(id).folk == folk)
                .collect();
            assert!(of_folk.len() >= keep, "{folk:?}");
            for &id in &of_folk[keep..] {
                reg.end(id, Gone::Died);
            }
        }
        let first = |reg: &Register, folk: Folk| {
            let mut living = reg.living().into_iter();
            living.find(|&id| reg.get(id).folk == folk).unwrap()
        };
        assert!(!reg.past_cap(first(&reg, Folk::Orc)));
        assert!(reg.past_cap(first(&reg, Folk::StagWildblood)));
        let start = reg.len();
        for _ in 0..3 {
            reg.pass_year(&mut rng, &[], &[]);
        }
        let born = |folk: Folk| {
            reg.people[start..]
                .iter()
                .filter(|p| p.folk == folk)
                .count()
        };
        assert!(born(Folk::Orc) > 0);
        assert_eq!(born(Folk::StagWildblood), 0);
    }

    #[test]
    fn genesis_people_start_between_pairing_age_and_thirty_five_scaled() {
        for folk in FOLKS {
            let (reg, _) = Register::genesis(3, &[(folk, Allegiance::Independent)]);
            let per_town = folk
                .genesis_pool()
                .map_or(GENESIS_PER_TOWN, |(pool, _)| pool);
            assert_eq!(reg.len(), per_town as usize);
            for id in 0..reg.len() as PersonId {
                let age = reg.get(id).age(0);
                assert!(
                    (folk.pairing_age()..folk.childhood(35)).contains(&age),
                    "{folk:?} {age}"
                );
                assert_eq!(reg.get(id).stage(0), LifeStage::Adult);
            }
        }
    }

    #[test]
    fn every_folk_survives_the_years_of_history_in_numbers_like_mens() {
        let living = |folk| {
            let mut towns = vec![(folk, Allegiance::Independent); 4];
            if folk != Folk::Men {
                towns.extend([(Folk::Men, Allegiance::Independent); 6]);
            }
            let reg = Register::seeded_lineage(7, &towns);
            let own = |id: &PersonId| reg.get(*id).folk == folk;
            reg.living().iter().filter(|id| own(id)).count()
        };
        let men = living(Folk::Men);
        for folk in FOLKS {
            let n = living(folk);
            assert!(n * 3 >= men && n <= men * 3, "{folk:?} {n} against {men}");
        }
    }

    #[test]
    fn skill_years_stretch_the_years_of_learning() {
        let years = |folk, age| born_at(folk, 0).skill_years(age);
        for age in [0, 9, 10, 30, 90] {
            assert_eq!(years(Folk::Men, age), age);
        }
        assert_eq!(years(Folk::Elf, 37), 37);
        assert_eq!(years(Folk::Elf, 38), 10);
        assert_eq!(years(Folk::Elf, 60), 15);
        assert_eq!(years(Folk::Elf, 160), 10 + 122 * 16 / 60);
        assert_eq!(years(Folk::Goblin, 6), 10);
        assert_eq!(years(Folk::Goblin, 16), 10 + 10 * 16 / 10);
        let seed = 9;
        let adult_elf = Skills::from_years(seed, 1, years(Folk::Elf, 60)).total();
        let adult_man = Skills::from_years(seed, 1, years(Folk::Men, 60)).total();
        assert!(adult_elf < adult_man);
    }

    #[test]
    fn a_child_of_any_folk_who_would_die_is_spirited_away() {
        let mut r = Register {
            people: vec![born_at(Folk::Elf, 0), born_at(Folk::Goblin, 0)],
            kids: vec![0, 0],
            year: 20,
            ..Default::default()
        };
        r.end(0, Gone::Died);
        r.end(1, Gone::Died);
        assert_eq!(r.get(0).gone, Some((20, Gone::SpiritedAway)));
        assert_eq!(r.get(1).gone, Some((20, Gone::Died)));
    }

    fn generation(r: &Register, id: PersonId) -> u32 {
        let p = r.get(id);
        p.parents().map(|q| generation(r, q) + 1).max().unwrap_or(0)
    }

    fn folks(list: &[(Folk, Sex, i32)]) -> Register {
        let people: Vec<Person> = list
            .iter()
            .map(|&(folk, sex, born)| Person {
                sex,
                ..born_at(folk, born)
            })
            .collect();
        Register {
            kids: vec![0; people.len()],
            people,
            year: 100,
            seed: 3,
            ..Register::default()
        }
    }

    #[test]
    fn a_child_ended_is_spirited_away_and_an_adult_dies() {
        let mut r = folks(&[
            (Folk::Men, Sex::Male, 90),
            (Folk::Men, Sex::Male, 60),
            (Folk::Men, Sex::Male, 60),
        ]);
        r.people[1].partner = Some(2);
        r.people[2].partner = Some(1);
        r.end(0, Gone::Died);
        assert_eq!(r.get(0).gone, Some((100, Gone::SpiritedAway)));
        r.end(1, Gone::Died);
        assert_eq!(r.get(1).gone, Some((100, Gone::Died)));
        assert_eq!(r.get(2).partner, None);
        assert_eq!(r.get(1).partner, None);
        assert!(r.history.is_empty());
    }

    #[test]
    fn only_demons_and_record_elders_have_their_deaths_written() {
        let mut r = folks(&[
            (Folk::Men, Sex::Male, 20),
            (Folk::Men, Sex::Male, 20),
            (Folk::Men, Sex::Male, 40),
            (Folk::Men, Sex::Male, 60),
            (Folk::Men, Sex::Male, 80),
        ]);
        r.people[2].demon = true;
        r.end(3, Gone::Died);
        assert_eq!(r.history.len(), 0);
        r.end(0, Gone::Died);
        assert_eq!(r.history.len(), 1);
        r.end(1, Gone::Died);
        assert_eq!(r.history.len(), 1);
        r.end(2, Gone::Died);
        assert_eq!(r.history.len(), 2);
        r.end(4, Gone::Died);
        assert_eq!(r.history.len(), 2);
    }

    #[test]
    fn a_death_is_not_written_when_the_person_was_taken_another_way() {
        let mut r = folks(&[(Folk::Men, Sex::Male, 10)]);
        r.people[0].demon = true;
        r.end(0, Gone::SpiritedAway);
        assert_eq!(r.get(0).gone, Some((100, Gone::SpiritedAway)));
        assert!(r.history.is_empty());
    }

    #[test]
    fn the_first_king_is_an_adult_elf_man_at_the_seat_or_the_eldest_living() {
        let elf = |born| (Folk::Elf, Sex::Male, born);
        let mut r = folks(&[
            (Folk::Men, Sex::Male, 20),
            (Folk::Elf, Sex::Female, 0),
            elf(95),
            elf(30),
            elf(10),
            elf(20),
        ]);
        r.people[5].demon = true;
        r.people[3].home = Home::Town(1);
        r.people[4].home = Home::Town(2);
        r.people[5].home = Home::Town(2);
        assert_eq!(r.first_king(0, Allegiance::Independent), Some(4));
        assert_eq!(r.get(4).home, Home::Town(0));
        let mut r2 = r.clone();
        r2.people[4].home = Home::Town(0);
        r2.people[3].home = Home::Town(0);
        assert_eq!(r2.first_king(0, Allegiance::Independent), Some(4));
        let mut r3 = folks(&[elf(95), elf(20)]);
        r3.people[1].demon = true;
        r3.people[0].home = Home::Town(1);
        assert_eq!(r3.first_king(0, Allegiance::Independent), None);
        let mut r4 = folks(&[(Folk::Elf, Sex::Male, 40), elf(10)]);
        r4.people[0].home = Home::Town(1);
        r4.people[1].home = Home::Town(1);
        assert_eq!(r4.first_king(0, Allegiance::Independent), Some(1));
        let mut r5 = folks(&[elf(10), elf(40)]);
        r5.people[0].gone = Some((90, Gone::Died));
        r5.people[0].home = Home::Town(1);
        r5.people[1].home = Home::Town(1);
        assert_eq!(r5.first_king(0, Allegiance::Independent), Some(1));
        let mut r6 = folks(&[elf(10), elf(30)]);
        r6.people[0].home = Home::Town(1);
        r6.people[1].home = Home::Town(1);
        assert_eq!(r6.first_king(0, Allegiance::Independent), Some(0));
    }

    #[test]
    fn a_top_skill_comes_from_the_years() {
        let r = folks(&[(Folk::Men, Sex::Male, 0), (Folk::Men, Sex::Male, 99)]);
        let (labor, level) = r.top_skill(0).expect("a grown person has a skill");
        assert!(level > 0);
        assert_eq!(
            Some((labor, level)),
            Skills::from_years(3, 0, 100).best(1).first().copied()
        );
        assert_eq!(r.top_skill(1), None);
    }

    #[test]
    fn direct_kin_is_parent_child_sibling_or_partner() {
        let mut r = folks(&[(Folk::Men, Sex::Male, 0); 8]);
        r.people[2].mother = Some(0);
        r.people[2].father = Some(1);
        r.people[3].mother = Some(0);
        r.people[4].father = Some(1);
        r.people[5].mother = Some(6);
        r.people[5].father = Some(7);
        r.people[6].partner = Some(7);
        let yes = [
            (0, 2),
            (2, 0),
            (1, 2),
            (2, 1),
            (2, 3),
            (3, 2),
            (2, 4),
            (4, 2),
            (6, 7),
        ];
        for (a, b) in yes {
            assert!(r.direct_kin(a, b), "{a} {b}");
        }
        let no = [(0, 1), (3, 4), (5, 2), (0, 5), (4, 5), (3, 5), (0, 7)];
        for (a, b) in no {
            assert!(!r.direct_kin(a, b), "{a} {b}");
        }
        assert!(r.direct_kin(6, 5));
    }

    #[test]
    fn goblins_stop_being_born_at_the_world_cap() {
        let goblins = |r: &Register| {
            r.living()
                .into_iter()
                .filter(|&id| r.get(id).folk == Folk::Goblin)
                .count()
        };
        let run = |capped: bool| {
            let (mut r, mut rng) =
                Register::genesis(7, &[(Folk::Goblin, Allegiance::Independent); 4]);
            let start = goblins(&r);
            r.goblin_cap = capped.then_some(start);
            let mut most = start;
            for _ in 0..60 {
                r.pass_year(&mut rng, &[], &[]);
                most = most.max(goblins(&r));
            }
            (start, most)
        };
        let (start, most) = run(true);
        assert_eq!(most, start, "no births at the cap");
        let (start, most) = run(false);
        assert!(most > start, "{most} > {start}: births go on without a cap");
    }

    fn field() -> Register {
        let mut people = vec![born_at(Folk::Orc, -30)];
        for i in 0..14 {
            let folk = [Folk::Orc, Folk::Men, Folk::Dwarf][i % 3];
            people.push(born_at(folk, -(31 + (i as i32) * 5 % 12)));
        }
        Register::of_people(people)
    }

    fn by_might(r: &Register) -> Vec<PersonId> {
        let mut all: Vec<PersonId> = (1..r.len() as PersonId).collect();
        all.sort_by_key(|&c| (std::cmp::Reverse(r.might(c)), r.get(c).born, c));
        all
    }

    #[test]
    fn might_grows_with_learning_and_halves_in_old_age() {
        let mut r = field();
        let id = 1;
        let mights = |r: &mut Register, age| {
            r.set_age(id, age);
            r.might(id)
        };
        assert!(mights(&mut r, 30) > mights(&mut r, 12), "learning adds");
        assert!(
            mights(&mut r, 49) > mights(&mut r, 60),
            "the old are half as strong"
        );
        r.set_age(id, 40);
        assert_eq!(r.might(id), r.might(id), "the same every time");
        assert!(
            (1..14)
                .map(|c| r.might(c))
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 3,
            "natural strength tells people apart"
        );
    }

    #[test]
    fn might_is_a_fixed_draw_from_the_seed_the_person_and_the_years() {
        let mut r = field();
        r.seed = 0x5eed_1234_abcd;
        let grown: Vec<u32> = (1..15).map(|c| r.might(c)).collect();
        assert_eq!(grown, [24, 13, 6, 20, 17, 9, 25, 25, 4, 25, 15, 16, 21, 18]);
        r.set_age(1, 70);
        assert_eq!(r.might(1), 25, "half of the grown strength");
    }

    #[test]
    fn the_strongest_adult_of_the_seat_wins_a_challenge_and_the_next_two_lose_to_them() {
        let r = field();
        let order = by_might(&r);
        let (won, beaten) = r.challenge(0, 0, &[]).expect("a winner");
        assert_eq!((won, beaten), (order[0], [Some(order[1]), Some(order[2])]));
        let two = Register::of_people(vec![
            born_at(Folk::Orc, -30),
            born_at(Folk::Men, -30),
            born_at(Folk::Orc, -33),
        ]);
        let (won, beaten) = two.challenge(0, 0, &[]).expect("a winner");
        assert!(beaten[0].is_some());
        assert_eq!(beaten[1], None);
        assert_ne!(Some(won), beaten[0]);
        let alone = Register::of_people(vec![born_at(Folk::Orc, -30), born_at(Folk::Men, -30)]);
        assert_eq!(alone.challenge(0, 0, &[]), Some((1, [None, None])));
        let empty = Register::of_people(vec![born_at(Folk::Orc, -30)]);
        assert_eq!(empty.challenge(0, 0, &[]), None);
    }

    #[test]
    fn nobody_unfit_to_hold_the_seat_is_in_the_challenge_however_strong() {
        let base = field();
        let order = by_might(&base);
        let top = order[0];
        type Spoil = fn(&mut Register, PersonId);
        let spoils: [(&str, Spoil); 8] = [
            ("goblin", |r, c| r.set_folk(c, Folk::Goblin)),
            ("colony", |r, c| {
                r.people[c as usize].allegiance = Allegiance::Colony
            }),
            ("child", |r, c| r.set_age(c, 5)),
            ("elsewhere", |r, c| r.set_home(c, Home::Town(1))),
            ("dead", |r, c| r.end(c, Gone::Died)),
            ("demon", |r, c| r.people[c as usize].demon = true),
            ("away", |r, c| r.set_home(c, Home::Road)),
            ("the old ruler", |_, _| {}),
        ];
        for (what, spoil) in spoils {
            let mut r = base.clone();
            let mut old = 0;
            if what == "the old ruler" {
                old = top;
            } else {
                spoil(&mut r, top);
            }
            let (won, beaten) = r.challenge(0, old, &[]).expect("a winner");
            assert_ne!(won, top, "{what} won");
            assert!(!beaten.contains(&Some(top)), "{what} lost");
        }
        let (won, beaten) = base.challenge(0, 0, &[top]).expect("a winner");
        assert_eq!(
            (won, beaten[0]),
            (order[1], Some(order[2])),
            "a ruler elsewhere"
        );
    }

    fn orc_realm(r: &Register, law: SuccessionLaw) -> crate::Faction {
        let _ = r;
        crate::Faction {
            name: "Orcs".into(),
            folk: Folk::Orc,
            towns: vec![0],
            ruler: Some(0),
            law,
            named_heir: None,
        }
    }

    #[test]
    fn a_dead_orc_ruler_hands_the_seat_to_the_winner_of_a_challenge() {
        let mut r = field();
        let order = by_might(&r);
        r.end(0, Gone::Died);
        let mut realms = [orc_realm(&r, SuccessionLaw::Strongest)];
        let done = crate::rule::succeed(&mut r, &mut realms);
        assert_eq!(realms[0].ruler, Some(order[0]));
        assert_eq!(done.len(), 1);
        let told: Vec<_> = r
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::Succeeded { new, beaten, .. } => Some((new, beaten)),
                _ => None,
            })
            .collect();
        assert_eq!(told, [(order[0], [Some(order[1]), Some(order[2])])]);
    }

    #[test]
    fn only_orc_realms_that_follow_the_strongest_pass_the_seat_by_challenge() {
        let heir_of = |folk, law| {
            let mut r = field();
            r.end(0, Gone::Died);
            let mut f = orc_realm(&r, law);
            f.folk = folk;
            let mut realms = [f];
            crate::rule::succeed(&mut r, &mut realms);
            let beaten = r.history.entries().iter().any(|e| {
                matches!(
                    e.what,
                    Happened::Succeeded {
                        beaten: [Some(_), _],
                        ..
                    }
                )
            });
            (realms[0].ruler, beaten, by_might(&r)[0])
        };
        let (ruler, beaten, strongest) = heir_of(Folk::Orc, SuccessionLaw::Strongest);
        assert!(beaten && ruler == Some(strongest));
        for (folk, law) in [
            (Folk::Men, SuccessionLaw::Strongest),
            (Folk::Orc, SuccessionLaw::Bloodline),
            (Folk::Orc, SuccessionLaw::EldersChoose),
            (Folk::Goblin, SuccessionLaw::Strongest),
        ] {
            let (ruler, beaten, _) = heir_of(folk, law);
            assert!(!beaten, "{folk:?} {law:?} challenged");
            assert!(ruler.is_some_and(|x| x != 0));
        }
    }

    #[test]
    fn an_orc_ruler_old_enough_to_seek_death_gives_up_the_seat_to_the_winner() {
        let mut r = field();
        let order = by_might(&r);
        let run = |r: &mut Register| {
            let mut realms = [orc_realm(r, SuccessionLaw::Strongest)];
            let done = crate::rule::succeed(r, &mut realms);
            (realms[0].ruler, done.len())
        };
        assert_eq!(run(&mut r), (Some(0), 0), "a ruler of 30 holds the seat");
        r.set_age(0, 44);
        assert_eq!(run(&mut r), (Some(0), 0), "a ruler of 44 holds the seat");
        r.set_age(0, 45);
        let (ruler, n) = run(&mut r);
        assert_eq!((ruler, n), (Some(order[0]), 1));
        assert!(r.get(0).alive(), "he is not dead, only no ruler");
        let done = r.history.entries().iter().rev().find_map(|e| match e.what {
            Happened::Succeeded { old, cause, .. } => Some((old, cause)),
            _ => None,
        });
        assert_eq!(done, Some((0, None)));
    }

    #[test]
    fn a_ruler_who_gave_up_the_seat_is_no_longer_counted_and_the_others_still_are() {
        let mut r = field();
        let order = by_might(&r);
        let (top, dead) = (order[0], order[5]);
        r.set_age(0, 45);
        r.end(dead, Gone::Died);
        let mut realms: Vec<_> = [0, dead, top]
            .into_iter()
            .map(|ruler| crate::Faction {
                ruler: Some(ruler),
                ..orc_realm(&r, SuccessionLaw::Strongest)
            })
            .collect();
        crate::rule::succeed(&mut r, &mut realms);
        let rulers: Vec<_> = realms.iter().map(|f| f.ruler).collect();
        assert_eq!(rulers[0], Some(order[1]), "the strongest but a ruler");
        assert_eq!(rulers[2], Some(top), "a ruler elsewhere keeps the seat");
        assert!(rulers[1].is_some_and(|x| x != top), "and is not won over");
    }

    #[test]
    fn two_old_orcs_do_not_trade_the_seat_and_a_younger_one_takes_it() {
        let old_orcs = || vec![born_at(Folk::Orc, -45), born_at(Folk::Orc, -45)];
        let mut r = Register::of_people(old_orcs());
        let mut realms = [orc_realm(&r, SuccessionLaw::Strongest)];
        assert!(crate::rule::succeed(&mut r, &mut realms).is_empty());
        assert_eq!(realms[0].ruler, Some(0));

        let mut people = old_orcs();
        people.push(born_at(Folk::Orc, -20));
        let mut r = Register::of_people(people);
        assert!(r.might(1) > r.might(2), "the old one is the stronger");
        let mut realms = [orc_realm(&r, SuccessionLaw::Strongest)];
        assert_eq!(crate::rule::succeed(&mut r, &mut realms).len(), 1);
        assert_eq!(realms[0].ruler, Some(2));
        assert!(crate::rule::succeed(&mut r, &mut realms).is_empty());
    }

    #[test]
    fn an_old_orc_ruler_with_nobody_to_challenge_keeps_the_seat() {
        let mut r = Register::of_people(vec![born_at(Folk::Orc, -46), born_at(Folk::Goblin, -30)]);
        let mut realms = [orc_realm(&r, SuccessionLaw::Strongest)];
        assert!(crate::rule::succeed(&mut r, &mut realms).is_empty());
        assert_eq!(realms[0].ruler, Some(0));
        assert!(r.history.entries().is_empty());
    }

    fn elf_man(born: i32) -> Person {
        let mut man = born_at(Folk::Elf, born);
        man.sex = Sex::Male;
        man.family = "Silverleaf".into();
        man.home = Home::Town(3);
        man.allegiance = Allegiance::Faction(2);
        man
    }

    /// How many of `draws` years (each a seed) an elf man `id` of `r`
    /// gives an ear.
    fn ears_in(r: &Register, id: PersonId, draws: u64) -> usize {
        let mut r = r.clone();
        (0..draws)
            .filter(|&seed| {
                r.seed = seed;
                r.gives_an_ear(id)
            })
            .count()
    }

    #[test]
    fn an_elf_man_gives_an_ear_for_a_child_with_a_father_and_no_mother() {
        let mut r = Register::of_people(vec![elf_man(-100), elf_man(-90)]);
        r.year = 7;
        let first = r.ear_child(0, &mut Rng::new(1));
        let kid = r.get(first);
        assert_eq!((kid.mother, kid.father, kid.partner), (None, Some(0), None));
        assert_eq!((kid.folk, kid.family.as_str()), (Folk::Elf, "Silverleaf"));
        assert_eq!(
            (kid.home, kid.allegiance),
            (Home::Town(3), Allegiance::Faction(2))
        );
        assert!(kid.alive() && !kid.demon && kid.born == 7);
        assert!(
            kid.ear_child() && !kid.genesis(),
            "a child of a father only"
        );
        assert_eq!(r.born_of(first), None, "no sire of nature");
        assert_eq!(r.kids.len(), r.people.len());
        assert_eq!(r.children(0).collect::<Vec<_>>(), vec![first]);
        assert_eq!(r.children(1).count(), 0);
        assert!(!r.get(0).ear_child() && !r.get(1).ear_child());
        assert_eq!((r.ears_given(0), r.ears_given(1)), (1, 0));
        assert_eq!(r.ears_words(0), Some("Missing an ear"));
        assert_eq!(r.ears_words(1), None);

        let last = r.ear_child(0, &mut Rng::new(2));
        assert_eq!(r.ears_given(0), 2);
        assert_eq!(r.ears_words(0), Some("Missing both ears"));
        assert_eq!(r.ear_of(0, first), Some(1));
        assert_eq!(r.ear_of(0, last), Some(2));
        assert_eq!(r.ear_of(1, last), None, "not his");
        assert_eq!(r.ear_of(0, 1), None, "not got by an ear");
        let born = r.birth(0, Some(1), &mut Rng::new(3));
        assert!(!r.get(born).ear_child());
        assert_eq!(r.ear_of(0, born), None, "a mother's child is no ear child");
        assert_eq!(r.ears_given(0), 2);
    }

    #[test]
    fn only_a_grown_living_elf_man_at_home_in_a_town_may_give_an_ear() {
        let pairing = Folk::Elf.pairing_age();
        let one = |edit: &dyn Fn(&mut Person)| {
            let mut man = elf_man(-pairing);
            edit(&mut man);
            ears_in(&Register::of_people(vec![man]), 0, 20_000)
        };
        let hits = one(&|_| ());
        assert!(
            (3..60).contains(&hits),
            "{hits} ears in 20000 years, odds {EAR_CHOICE}"
        );
        assert_eq!(one(&|m| m.folk = Folk::Men), 0, "not a man");
        assert_eq!(one(&|m| m.folk = Folk::HalfElf), 0, "not a half-elf");
        assert_eq!(one(&|m| m.sex = Sex::Female), 0, "not a woman");
        assert_eq!(one(&|m| m.demon = true), 0, "not a demon");
        assert_eq!(one(&|m| m.gone = Some((0, Gone::Died))), 0, "not the dead");
        assert_eq!(one(&|m| m.born += 1), 0, "not a boy");
        assert_eq!(one(&|m| m.home = Home::Road), 0, "not on the road");
        assert_eq!(one(&|m| m.home = Home::Colony), 0, "not in the colony");
    }

    #[test]
    fn the_last_ear_is_given_more_rarely_and_a_third_never() {
        let mut r = Register::of_people(vec![elf_man(-100)]);
        let first = ears_in(&r, 0, 200_000);
        assert!((60..200).contains(&first), "{first} firsts of 200000");
        r.ear_child(0, &mut Rng::new(1));
        let last = ears_in(&r, 0, 200_000);
        assert!((10..70).contains(&last), "{last} last ears of 200000");
        assert!(last * 2 < first);
        r.ear_child(0, &mut Rng::new(2));
        assert_eq!(ears_in(&r, 0, 200_000), 0, "never a third");
    }

    #[test]
    fn a_year_passes_with_ear_children_only_while_the_town_has_room() {
        let town =
            |men: usize| Register::of_people((0..men).map(|_| elf_man(-100)).collect::<Vec<_>>());
        let (mut roomy, mut crowded) = (0, 0);
        for seed in 0..300 {
            let mut r = town(60);
            r.seed = seed;
            r.pass_year(&mut Rng::mixed(seed), &[], &[]);
            roomy += r.people.iter().filter(|p| p.ear_child()).count();
            let mut r = town(TOWN_ROOM);
            r.seed = seed;
            r.pass_year(&mut Rng::mixed(seed), &[], &[]);
            crowded += r.people.iter().filter(|p| p.ear_child()).count();
        }
        assert!(
            roomy > 3,
            "{roomy} ear children among 60 elf men in 300 years"
        );
        assert_eq!(crowded, 0, "a full town has no ear children");
        for seed in 0..3000 {
            let mut r = town(TOWN_ROOM - 1);
            r.seed = seed;
            r.pass_year(&mut Rng::mixed(seed), &[], &[]);
            assert!(r.living().len() <= TOWN_ROOM, "seed {seed}");
        }
    }

    #[test]
    fn a_kept_elf_man_gives_no_ear_in_a_year_the_register_passes() {
        let mut r = Register::of_people((0..60).map(|_| elf_man(-100)).collect());
        let kept: Vec<PersonId> = (0..60).collect();
        for _ in 0..300 {
            r.pass_year(&mut Rng::mixed(9), &kept, &[]);
        }
        assert!(r.people.iter().all(|p| !p.ear_child()));
    }

    /// Orcs and men, `n` of each living.
    fn orcs_and_men_in_equal_numbers() -> (Register, Rng, usize) {
        // Orc towns come last, so the men's children are born first.
        let mut towns = vec![(Folk::Men, Allegiance::Independent); 6];
        towns.extend([(Folk::Orc, Allegiance::Independent); 6]);
        let (mut reg, rng) = Register::genesis(5, &towns);
        let of = |reg: &Register, folk: Folk| -> Vec<PersonId> {
            let living = reg.living().into_iter();
            living.filter(|&id| reg.get(id).folk == folk).collect()
        };
        let n = of(&reg, Folk::Orc).len().min(of(&reg, Folk::Men).len());
        for folk in [Folk::Orc, Folk::Men] {
            for id in of(&reg, folk).split_off(n) {
                reg.end(id, Gone::Died);
            }
        }
        (reg, rng, n)
    }

    #[test]
    fn a_world_with_an_orc_for_every_man_can_hold_no_more() {
        let (reg, _, n) = orcs_and_men_in_equal_numbers();
        assert!(n > 0);
        let living = reg.living().into_iter();
        let mut orcs = living.filter(|&id| reg.get(id).folk == Folk::Orc);
        assert!(reg.past_cap(orcs.next().unwrap()));
    }

    #[test]
    fn a_years_newborns_count_toward_the_orc_cap_at_once() {
        let (mut reg, mut rng, _) = orcs_and_men_in_equal_numbers();
        let start = reg.len();
        reg.pass_year(&mut rng, &[], &[]);
        let born = |folk: Folk| {
            reg.people[start..]
                .iter()
                .filter(|p| p.folk == folk)
                .count()
        };
        let living = |folks: &[Folk]| {
            let alive = reg.living().into_iter();
            alive
                .filter(|&id| folks.contains(&reg.get(id).folk))
                .count()
        };
        // Men born this year make room for orcs born this year, and the
        // orcs fill that room and no more.
        assert!(born(Folk::Orc) > 0);
        assert_eq!(living(&[Folk::Orc]), living(&[Folk::Men, Folk::Elf]));
    }
}
