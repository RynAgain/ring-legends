//! What worldgen's figures want and remember: goals, grudges, wars, ruins
//! and great works (see 02, History). Records of what came of it go in
//! the history; this is the state that drives the next year.

use crate::people::PersonId;
use crate::settlement::{FactionId, SettlementId};

/// What a notable figure is trying to do with their life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GoalKind {
    /// To rule `realm`, a seat someone else holds.
    GainSeat { realm: FactionId },
    /// To see `target` dead.
    Avenge { target: PersonId },
    /// To see a ruined place lived in again.
    Reclaim { place: SettlementId },
    /// To make something that outlasts them.
    GreatWork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Goal {
    pub who: PersonId,
    pub kind: GoalKind,
    pub since: i32,
}

/// Why one person holds something against another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Cause {
    RivalCrowned,
    KinSlain,
    LandTaken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Grudge {
    pub holder: PersonId,
    pub against: PersonId,
    pub cause: Cause,
    pub since: i32,
}

/// A war between two realms; `a` declared it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct War {
    pub a: FactionId,
    pub b: FactionId,
    pub since: i32,
    pub battles: u8,
}

/// A place nobody lives in since `since`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Ruin {
    pub place: SettlementId,
    pub since: i32,
    /// The realm that lived there, and the one that ruined it.
    pub was: FactionId,
    pub by: FactionId,
}

/// The books a town keeps. A ruined town's library is a ruined library:
/// what is left of it lies in the open for anyone who settles nearby.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Library {
    pub place: SettlementId,
    pub books: Vec<crate::BookId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Work {
    Sword,
    Crown,
    Harp,
    Hammer,
    Cup,
    Mask,
}

impl Work {
    pub const ALL: [Work; 6] = [
        Work::Sword,
        Work::Crown,
        Work::Harp,
        Work::Hammer,
        Work::Cup,
        Work::Mask,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Work::Sword => "Sword",
            Work::Crown => "Crown",
            Work::Harp => "Harp",
            Work::Hammer => "Hammer",
            Work::Cup => "Cup",
            Work::Mask => "Mask",
        }
    }
}

/// Who has an artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Holder {
    Person(PersonId),
    Place(SettlementId),
    Lost,
    /// In the colony, as an item; see `world::artifacts`.
    Colony,
}

/// How an artifact came to the colony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Arrival {
    /// A visiting scholar gave it.
    Gift,
    /// A visiting scholar sold it.
    Trade,
    /// A fallen raider carried it.
    Loot,
    /// Found where a town fell.
    Ruin,
}

/// What the colony did while it kept an artifact, that adds to its legend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Feat {
    Raid,
    Beast,
}

/// A great work made by a real figure. The seam for doc 05: items and
/// sites of power can name an artifact by its index here.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Artifact {
    pub name: String,
    pub work: Work,
    pub maker: PersonId,
    pub made: i32,
    pub holder: Holder,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Lore {
    pub goals: Vec<Goal>,
    pub grudges: Vec<Grudge>,
    pub wars: Vec<War>,
    /// Pairs of realms and the year their last war ended.
    pub peaces: Vec<(FactionId, FactionId, i32)>,
    pub ruins: Vec<Ruin>,
    pub artifacts: Vec<Artifact>,
    /// The books of each town that has any, written when worldgen ends.
    pub libraries: Vec<Library>,
    pub beasts: Vec<crate::beast::Megabeast>,
    /// Towns whose history visiting scholars have told the colony.
    pub taught: Vec<SettlementId>,
    /// Every book ever written, by id. A destroyed book stays listed.
    pub books: Vec<crate::Book>,
    /// The books the colony has read, in order. `Known` is rebuilt from it.
    pub read: Vec<crate::BookId>,
    /// The books the colony lost, in order, and how.
    pub lost: Vec<(crate::BookId, crate::LossReason)>,
}

impl Lore {
    pub fn is_ruin(&self, place: SettlementId) -> bool {
        self.ruins.iter().any(|r| r.place == place)
    }

    /// The books the town of `place` keeps, destroyed ones too.
    pub fn library_of(&self, place: SettlementId) -> &[crate::BookId] {
        self.libraries
            .iter()
            .find(|l| l.place == place)
            .map_or(&[], |l| &l.books)
    }

    pub fn goal_of(&self, who: PersonId) -> Option<&Goal> {
        self.goals.iter().find(|g| g.who == who)
    }

    pub fn at_war(&self, realm: FactionId) -> bool {
        self.wars.iter().any(|w| w.a == realm || w.b == realm)
    }

    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.hash(&mut h);
        h.finish()
    }
}
