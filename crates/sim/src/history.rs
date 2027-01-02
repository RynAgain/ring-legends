//! The world's history: a list of typed records, one per thing worth
//! telling (see 02, Events). There is no text in a record; sentences are
//! made from it on demand, so the list stays small and can be filtered by
//! realm, place or person. Worldgen writes the first 250 years and play
//! keeps adding to the same list.
//!
//! Wars are abstract: a declaration, battles settled by the size of the
//! towns, a peace. There is no army model.

use std::hash::{Hash, Hasher};

use crate::ItemKind;
use crate::grievance::{Grievance, Outcome};
use crate::lore::{Arrival, Feat};
use crate::people::{DeathCause, Home, Person, PersonId, Register, Sex};
use crate::settlement::{Faction, FactionId, Settlement, SettlementId, SettlementKind};
use crate::treaty::TreatyKind;
use crate::worldgen::deeds::DEMONS_RISEN;

mod life;
pub use life::{Step, life_of};

/// What a record can be about, and what the history can be asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Subject {
    Realm(FactionId),
    Place(SettlementId),
    Person(PersonId),
    /// A great work, by its index in `Lore.artifacts`.
    Artifact(u16),
    /// A megabeast, by its index in `Lore.beasts`.
    Beast(u16),
    /// The ring called the First Star.
    Ring,
    /// A book, by its id in `Lore.books`.
    Book(u32),
    /// The player's colony.
    Colony,
    /// A lesser ring, by its index in the register's rings.
    LesserRing(u32),
}

/// Why a figure turned on their ruler, drawn from what was true of the
/// realm and the two of them that year (see worldgen's `betrayals`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Motive {
    /// No more than the wish for the seat.
    Ambition,
    /// The named heir, who would not wait.
    Heir,
    /// Kin of `old`, whom the victim followed on the seat.
    PassedOver { old: PersonId },
    /// Kin of the dead of a war, blamed on the victim.
    Avenging,
    /// The realm lost a battle at its town `at` not long before.
    LostBattle { at: SettlementId },
    /// The realm was at war with `by`, whose gold was said to have bought them.
    Bribed { by: FactionId },
}

/// How the ruler was killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Method {
    Poison,
    Knife,
    /// The traitor, who lived in the town `from` away from the seat, rose
    /// with its people.
    Revolt {
        from: SettlementId,
    },
    /// In the camp, while the realm was at war.
    Camp,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Happened {
    /// A town or warren that stood from the first year.
    Settled {
        place: SettlementId,
    },
    /// A household left `from` and founded a town, which joined its realm.
    Founded {
        place: SettlementId,
        from: SettlementId,
        by: PersonId,
        people: u16,
    },
    /// The ring called the First Star was in `holder`'s hand when history began.
    RingHeld {
        realm: FactionId,
        holder: PersonId,
    },
    /// The holder of the First Star died with no heir to take the seat, so the
    /// ring has no hand until the realm seats a ruler.
    RingLost {
        realm: FactionId,
        old: PersonId,
    },
    /// The ring called the First Star went to the next ruler when its holder died.
    RingPassed {
        realm: FactionId,
        old: PersonId,
        new: PersonId,
    },
    /// The holder of the First Star died at `at`, and the ring lay where they fell.
    RingFell {
        old: PersonId,
        at: SettlementId,
    },
    /// The nearest realm to a fallen ring took it up for its ruler.
    RingSeized {
        realm: FactionId,
        by: PersonId,
        at: SettlementId,
    },
    /// Thieves or raiders carried the First Star out of the colony to a realm.
    RingStolen {
        realm: FactionId,
        by: PersonId,
    },
    /// A squad of the colony brought the First Star home from a place.
    RingRecovered {
        place: SettlementId,
    },
    /// A realm heard that the colony holds the First Star.
    RingRumour {
        realm: FactionId,
    },
    /// The colony answered an envoy who asked for the First Star.
    RingAnswered {
        realm: FactionId,
        gave: bool,
    },
    /// A colonist put on the First Star.
    RingWorn {
        person: PersonId,
    },
    /// A colonist took off the First Star, or let it go on leaving the colony.
    RingRemoved {
        person: PersonId,
    },
    /// Raiders or thieves slew the colonist wearing the First Star and took it.
    RingTaken {
        person: PersonId,
    },
    /// A lesser ring of an element was given to an elven prince or princess.
    LesserRingGiven {
        element: crate::Element,
        realm: FactionId,
        to: PersonId,
        /// Indexes into [`crate::TRAITS`] rolled for the ring.
        traits: [Option<u8>; 2],
    },
    /// A lesser ring went to the holder's child when the holder died.
    LesserRingPassed {
        element: crate::Element,
        old: PersonId,
        new: PersonId,
    },
    /// A lesser ring's holder died with no living child, so it has no hand.
    LesserRingLost {
        element: crate::Element,
        old: PersonId,
    },
    /// A lesser ring came to the colony on the hand of a colonist.
    LesserRingArrived {
        element: crate::Element,
        person: PersonId,
    },
    /// A master wizard named a wizard at the top of their skill a master.
    MasterNamed {
        by: PersonId,
        person: PersonId,
    },
    /// A colonist wore the First Star and it had no hold on them: a Keeper.
    KeeperNamed {
        person: PersonId,
    },
    /// An order of master wizards was founded, the first time or anew.
    OrderFounded {
        first: PersonId,
    },
    /// A realm's first ruler took the seat.
    Crowned {
        realm: FactionId,
        person: PersonId,
        at: SettlementId,
    },
    /// A ruler died of `cause` and the heir took the seat the same year.
    Succeeded {
        realm: FactionId,
        old: PersonId,
        new: PersonId,
        at: SettlementId,
        cause: Option<DeathCause>,
        /// The best of those who lost the seat in challenge, when it was
        /// won in one.
        #[serde(default)]
        beaten: [Option<PersonId>; 2],
    },
    /// A demon fell, or someone lived longer than anyone before.
    Died {
        person: PersonId,
        at: Option<SettlementId>,
        age: i32,
        cause: Option<DeathCause>,
    },
    /// People moved between towns, over the last years, in numbers.
    Moved {
        from: SettlementId,
        to: SettlementId,
        count: u16,
    },
    /// The colony rose to a higher rank under its realm.
    ColonyRose {
        rank: crate::Rank,
        realm: FactionId,
    },
    ColonyFounded {
        x: u32,
        y: u32,
        people: u16,
    },
    /// A colonist struck another and was named for it.
    ColonyAssault {
        person: PersonId,
    },
    /// A colonist was sent away for good.
    ColonyExile {
        person: PersonId,
    },
    /// A caged raider was let out of the colony's jail.
    ColonyRelease {
        person: PersonId,
    },
    /// A colonist who held a post was laid in a tomb.
    ColonyBurial {
        person: PersonId,
    },
    /// A person joined the colony bearing a curse.
    ColonyCursed {
        person: PersonId,
        curse: crate::CurseKind,
    },
    /// Wardings lifted a curse from a colonist.
    ColonyCurseLifted {
        person: PersonId,
        curse: crate::CurseKind,
    },
    /// A colonist's caster raised this dead person's grave as a thrall.
    ColonyThrall {
        person: PersonId,
    },
    /// The colony raised its alert while raiders were on the map.
    AlertRaised,
    /// The colony lifted its alert while raiders were on the map.
    AlertReleased,
    RaidSeen {
        from: SettlementId,
        count: u16,
    },
    RaidArrived {
        from: SettlementId,
        count: u16,
    },
    RaidLeft {
        from: SettlementId,
        survivors: u16,
        loot: u32,
    },
    /// Thieves, snatchers or an ambush from a town were seen.
    SneakSeen {
        from: SettlementId,
        threat: crate::Threat,
        count: u16,
    },
    /// A child of the colony was carried off to a realm's town.
    ChildTaken {
        person: PersonId,
        realm: FactionId,
    },
    TreatySigned {
        realm: FactionId,
        kind: TreatyKind,
    },
    TreatyEnded {
        realm: FactionId,
        kind: TreatyKind,
    },
    /// The colony declared the realm Hostile.
    ColonyHostile {
        realm: FactionId,
    },
    /// The colony made peace with the realm.
    ColonyPeace {
        realm: FactionId,
    },
    /// The realm went to war with the colony.
    ColonyWar {
        realm: FactionId,
    },
    /// A war with the colony ended with tribute, `by_realm` or by the colony.
    WarTribute {
        realm: FactionId,
        value: u32,
        by_realm: bool,
    },
    /// A squad of the colony came back from a town, or was beaten there.
    MissionDone {
        kind: crate::MissionKind,
        town: SettlementId,
        won: bool,
        fallen: u8,
    },
    /// A member of a squad on a mission fell at a town.
    MissionFallen {
        person: PersonId,
        town: SettlementId,
        kind: crate::MissionKind,
    },
    /// A war with the colony died away after a year without a battle.
    WarLapsed {
        realm: FactionId,
    },
    /// The colony's realm sent an army against a realm at war with it.
    ReliefCame {
        realm: FactionId,
        enemy: FactionId,
    },
    /// A band left a warren and pitched a goblin camp on free ground, which
    /// joined the warren's realm.
    CampFounded {
        place: SettlementId,
        from: SettlementId,
        people: u16,
    },
    /// A road was finished between two places, `regions` long, `bridges`
    /// of them over rivers.
    RoadBuilt {
        from: SettlementId,
        to: SettlementId,
        regions: u16,
        bridges: u16,
    },
    WarDeclared {
        realm: FactionId,
        against: FactionId,
    },
    /// `attacker` marched on `defender`; `fallen` counts the dead of both
    /// sides, all of them real people.
    Battle {
        attacker: SettlementId,
        defender: SettlementId,
        won: bool,
        fallen: u16,
        ruler_slain: Option<PersonId>,
    },
    /// An old orc went to seek death in battle and found it, against the
    /// host of a realm or, with no realm, at the colony.
    SoughtDeath {
        person: PersonId,
        against: Option<FactionId>,
    },
    /// An old orc of a realm at peace went to seek death in battle against
    /// a megabeast, by its index in `Lore.beasts`, and found it.
    SoughtBeast {
        person: PersonId,
        beast: u16,
    },
    /// An old orc who sought death in battle died in bed instead.
    DeniedDeath {
        person: PersonId,
    },
    PeaceMade {
        a: FactionId,
        b: FactionId,
    },
    /// A place was emptied by the realm `by`.
    Ruined {
        place: SettlementId,
        by: FactionId,
    },
    /// Settlers came back to a ruin; it joined `realm`.
    Reclaimed {
        place: SettlementId,
        by: PersonId,
        realm: FactionId,
    },
    /// A figure killed their ruler and took the seat.
    Betrayal {
        realm: FactionId,
        traitor: PersonId,
        victim: PersonId,
        motive: Motive,
        method: Method,
    },
    ArtifactMade {
        artifact: u16,
        maker: PersonId,
        at: SettlementId,
    },
    ArtifactStolen {
        artifact: u16,
        from: SettlementId,
        by: PersonId,
    },
    ArtifactLost {
        artifact: u16,
        at: Option<SettlementId>,
    },
    /// A dead holder's work went to their child.
    ArtifactPassed {
        artifact: u16,
        old: PersonId,
        new: PersonId,
    },
    /// A dead holder's work went to their town.
    ArtifactKept {
        artifact: u16,
        old: PersonId,
        at: SettlementId,
    },
    /// Something that came of an artifact in the colony.
    ArtifactColony {
        artifact: u16,
        act: ArtifactAct,
    },
    /// A megabeast took a lair.
    BeastWoke {
        beast: u16,
    },
    /// A megabeast fell on a place and killed `fallen` people, `named` the
    /// first of them.
    BeastRavaged {
        beast: u16,
        place: SettlementId,
        fallen: u16,
        named: Option<PersonId>,
    },
    /// The colony slew a megabeast that came to it.
    BeastSlain {
        beast: u16,
    },
    /// `place` of the realm `from` dug too deep and became the seat of the
    /// warren realm `warren` under the demon king `demon`, who came up with
    /// a brood, or with the demons from beast `first_beast` on loose.
    DugTooDeep {
        place: SettlementId,
        from: FactionId,
        warren: FactionId,
        demon: PersonId,
        first_beast: Option<u16>,
    },
    /// `hero` slew the demon king `demon` in battle.
    HeroSlewDemon {
        hero: PersonId,
        demon: PersonId,
    },
    /// A colonist made a masterwork.
    MasterworkMade {
        maker: PersonId,
        kind: ItemKind,
    },
    BookWritten {
        book: u32,
        author: Option<PersonId>,
    },
    BookCopied {
        book: u32,
        original: u32,
        copyist: Option<PersonId>,
    },
    /// A book was destroyed, or carried off and not seen again.
    /// A citizen learned the tongue of another folk.
    TongueLearned {
        who: PersonId,
        folk: crate::Folk,
    },
    BookLost {
        book: u32,
        reason: crate::LossReason,
    },
    /// Reading a book made a place known to the colony.
    PlaceLearned {
        place: SettlementId,
        book: u32,
    },
    /// Digging let a bound megabeast out of its cavern.
    BeastFreed {
        beast: u16,
    },
    /// A town dug down into a cavern and let a bound megabeast out.
    CavernBroken {
        place: SettlementId,
        beast: u16,
    },
    /// The First Star left the elven ruler `old`: sickness and age come
    /// back to the elves. `now` is its holder, or its last one.
    BlessingLost {
        old: PersonId,
        now: PersonId,
        hands: StarHands,
    },
    /// An elven ruler has the First Star again. `old` and `hands` say where
    /// it was.
    BlessingBack {
        old: PersonId,
        hands: StarHands,
        now: PersonId,
        realm: FactionId,
    },
    /// A ring of the elements is made for a child of an elven ruler.
    RingForged {
        ring: u32,
        element: crate::Element,
        realm: FactionId,
        child: PersonId,
        traits: [Option<u8>; 2],
    },
    /// A ring goes to its dead holder's next of kin.
    RingHandedDown {
        ring: u32,
        element: crate::Element,
        made_for: PersonId,
        old: PersonId,
        new: PersonId,
    },
    /// A ring's holder leaves no kin to take it.
    RingWithoutHeir {
        ring: u32,
        element: crate::Element,
        made_for: PersonId,
        old: PersonId,
    },
    /// Years later an orphan is adopted, or a house raised, to take it.
    RingTakenUp {
        ring: u32,
        element: crate::Element,
        made_for: PersonId,
        old: PersonId,
        new: PersonId,
        adopted: bool,
    },
    /// A ring's holder falls in battle and the winners take it.
    RingLooted {
        ring: u32,
        element: crate::Element,
        made_for: PersonId,
        old: PersonId,
        new: PersonId,
        realm: FactionId,
        won_back: bool,
    },
    /// A ring's holder brings it to the colony.
    RingCameHome {
        ring: u32,
        element: crate::Element,
        made_for: PersonId,
        person: PersonId,
    },
    /// The First Star's holder falls in battle and the winners take it.
    StarTaken {
        old: PersonId,
        new: PersonId,
        realm: FactionId,
        from: FactionId,
        won_back: bool,
    },
    /// `realm` declared war on `against`: over what, and the year of it.
    /// None is bad blood, with no wrong to name.
    WarFor {
        realm: FactionId,
        against: FactionId,
        why: Option<(Grievance, i32)>,
    },
    /// `a` and `b` made peace, and this came of what `a` went to war over.
    PeaceOver {
        a: FactionId,
        b: FactionId,
        what: Grievance,
        since: i32,
        outcome: Outcome,
    },
    /// `realm` went to war with the colony over this.
    ColonyWarFor {
        realm: FactionId,
        why: Grievance,
        since: i32,
    },
}

/// Who has the First Star: its holder, nobody since they died, or the colony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum StarHands {
    Held,
    Lost,
    Colony,
}

/// What happened to an artifact in the colony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ArtifactAct {
    Arrived(crate::Arrival),
    /// The colony did a feat while it was kept.
    Feat(crate::Feat),
    /// A scholar studied it and learned what it is.
    Studied(PersonId),
    /// A colonist in a strange mood made it.
    Forged(PersonId),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub year: i32,
    pub what: Happened,
}

/// What one person did that the world's list of records leaves out: there
/// are thousands of moves and fighters in a world, and a list that long
/// would bury the wars and rulers. A person's life (see `life`) joins
/// these back in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Trace {
    pub person: PersonId,
    pub year: i32,
    pub what: Mark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Mark {
    /// Went to live somewhere else.
    Moved { from: Home, to: Home },
    /// Was named among the fighters of a battle: the fallen, the rulers
    /// who led the hosts and the hero of the day. The rest of a town's
    /// adults stand in the battle only as a count.
    Fought {
        attacker: SettlementId,
        defender: SettlementId,
        /// Fought on the side that marched.
        attacked: bool,
        /// The side they fought on won the day.
        won: bool,
        fell: bool,
        /// Led the host.
        led: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct History {
    entries: Vec<Entry>,
    /// The longest life that ended so far, in years.
    longest: i32,
    /// The moves and battles of single lives, oldest first.
    #[serde(default)]
    traces: Vec<Trace>,
}

impl History {
    pub fn push(&mut self, year: i32, what: Happened) {
        self.entries.push(Entry { year, what });
    }

    pub(crate) fn trace(&mut self, person: PersonId, year: i32, what: Mark) {
        self.traces.push(Trace { person, year, what });
    }

    /// What `who` did that the records leave out, oldest first.
    pub fn traces_of(&self, who: PersonId) -> impl Iterator<Item = &Trace> {
        self.traces.iter().filter(move |t| t.person == who)
    }

    pub fn trace_count(&self) -> usize {
        self.traces.len()
    }

    /// Slips records into their years, after any record of the same year.
    /// Returns where each old entry went, so what points at an entry by its
    /// place in the list can follow it.
    pub(crate) fn insert_dated(&mut self, new: Vec<Entry>) -> Vec<u32> {
        let old = std::mem::take(&mut self.entries);
        let mut moved = Vec::with_capacity(old.len());
        let mut new = new.into_iter().peekable();
        for entry in old {
            while let Some(early) = new.next_if(|n| n.year < entry.year) {
                self.entries.push(early);
            }
            moved.push(self.entries.len() as u32);
            self.entries.push(entry);
        }
        self.entries.extend(new);
        moved
    }

    /// Oldest first.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Notes a life that ended at `age`; true when it beat every one
    /// before it.
    pub(crate) fn beats_longest(&mut self, age: i32) -> bool {
        let beaten = age > self.longest;
        if beaten {
            self.longest = age;
        }
        beaten
    }

    /// A number that differs when any record does, for the state hash.
    pub fn fingerprint(&self) -> u64 {
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        self.hash(&mut h);
        h.0
    }

    /// The records that touch `who`, oldest first. `faction_of` says which
    /// realm a settlement belongs to.
    pub fn about(
        &self,
        who: Subject,
        faction_of: impl Fn(SettlementId) -> FactionId,
    ) -> Vec<&Entry> {
        self.entries
            .iter()
            .filter(|e| e.what.touches(who, &faction_of))
            .collect()
    }

    /// Masterworks `who` has made, as the history tells it.
    pub fn masterworks_by(&self, who: PersonId) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e.what, Happened::MasterworkMade { maker, .. } if maker == who))
            .count()
    }

    /// Whether the colony has a founding on record yet.
    pub fn colony_founded(&self) -> bool {
        self.entries
            .iter()
            .rev()
            .any(|e| matches!(e.what, Happened::ColonyFounded { .. }))
    }
}

struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

impl Happened {
    /// Whether this record says who has the First Star or where it lies.
    pub fn tells_ring_place(&self) -> bool {
        matches!(
            self,
            Happened::RingHeld { .. }
                | Happened::RingFell { .. }
                | Happened::RingSeized { .. }
                | Happened::RingPassed { .. }
                | Happened::RingStolen { .. }
        )
    }

    fn touches(&self, who: Subject, faction_of: &impl Fn(SettlementId) -> FactionId) -> bool {
        let place = |p: SettlementId| match who {
            Subject::Place(w) => w == p,
            Subject::Realm(f) => faction_of(p) == f,
            _ => false,
        };
        let person = |p: PersonId| who == Subject::Person(p);
        let realm = |f: FactionId| who == Subject::Realm(f);
        let artifact = |a: u16| who == Subject::Artifact(a);
        match *self {
            Happened::Settled { place: p } => place(p),
            Happened::Founded {
                place: p, from, by, ..
            } => place(p) || place(from) || person(by),
            Happened::RingHeld { realm: f, holder } => {
                who == Subject::Ring || realm(f) || person(holder)
            }
            Happened::RingLost { realm: f, old } => who == Subject::Ring || realm(f) || person(old),
            Happened::RingPassed { realm: f, old, new } => {
                who == Subject::Ring || realm(f) || person(old) || person(new)
            }
            Happened::RingFell { old, at } => who == Subject::Ring || person(old) || place(at),
            Happened::BlessingLost { old, now, .. } => {
                who == Subject::Ring || person(old) || person(now)
            }
            Happened::BlessingBack {
                old, now, realm: f, ..
            } => who == Subject::Ring || realm(f) || person(old) || person(now),
            Happened::RingSeized { realm: f, by, at } => {
                who == Subject::Ring || realm(f) || person(by) || place(at)
            }
            Happened::RingStolen { realm: f, by } => {
                who == Subject::Ring || who == Subject::Colony || realm(f) || person(by)
            }
            Happened::RingRecovered { place: p } => {
                who == Subject::Ring || who == Subject::Colony || place(p)
            }
            Happened::RingRumour { realm: f } | Happened::RingAnswered { realm: f, .. } => {
                who == Subject::Ring || who == Subject::Colony || realm(f)
            }
            Happened::LesserRingGiven {
                element,
                realm: f,
                to,
                ..
            } => who == Subject::LesserRing(element as u32) || realm(f) || person(to),
            Happened::LesserRingPassed { element, old, new } => {
                who == Subject::LesserRing(element as u32) || person(old) || person(new)
            }
            Happened::LesserRingLost { element, old } => {
                who == Subject::LesserRing(element as u32) || person(old)
            }
            Happened::LesserRingArrived { element, person: p } => {
                who == Subject::LesserRing(element as u32) || who == Subject::Colony || person(p)
            }
            Happened::RingForged {
                ring,
                realm: f,
                child,
                ..
            } => who == Subject::LesserRing(ring) || realm(f) || person(child),
            Happened::RingHandedDown {
                ring,
                made_for,
                old,
                new,
                ..
            }
            | Happened::RingTakenUp {
                ring,
                made_for,
                old,
                new,
                ..
            } => who == Subject::LesserRing(ring) || person(made_for) || person(old) || person(new),
            Happened::RingWithoutHeir {
                ring,
                made_for,
                old,
                ..
            } => who == Subject::LesserRing(ring) || person(made_for) || person(old),
            Happened::RingLooted {
                ring,
                made_for,
                old,
                new,
                realm: f,
                ..
            } => {
                who == Subject::LesserRing(ring)
                    || realm(f)
                    || person(made_for)
                    || person(old)
                    || person(new)
            }
            Happened::RingCameHome {
                ring,
                made_for,
                person: p,
                ..
            } => {
                who == Subject::LesserRing(ring)
                    || who == Subject::Colony
                    || person(made_for)
                    || person(p)
            }
            Happened::StarTaken {
                old,
                new,
                realm: f,
                from,
                ..
            } => who == Subject::Ring || realm(f) || realm(from) || person(old) || person(new),
            Happened::RingWorn { person: p }
            | Happened::RingRemoved { person: p }
            | Happened::RingTaken { person: p } => who == Subject::Ring || person(p),
            Happened::MasterNamed { by, person: p } => person(by) || person(p),
            Happened::OrderFounded { first } => person(first),
            Happened::KeeperNamed { person: p } => who == Subject::Ring || person(p),
            Happened::Crowned {
                realm: f,
                person: p,
                at,
            } => realm(f) || person(p) || place(at),
            Happened::Succeeded {
                realm: f,
                old,
                new,
                at,
                cause,
                beaten,
            } => {
                realm(f)
                    || person(old)
                    || person(new)
                    || beaten.iter().flatten().any(|&b| person(b))
                    || place(at)
                    || cause.and_then(culprit) == Some(who)
            }
            Happened::Died {
                person: p,
                at,
                cause,
                ..
            } => person(p) || at.is_some_and(place) || cause.and_then(culprit) == Some(who),
            Happened::Moved { from, to, .. } => place(from) || place(to),
            Happened::ColonyFounded { .. } | Happened::AlertRaised | Happened::AlertReleased => {
                who == Subject::Colony
            }
            Happened::ColonyRose { realm: f, .. } => who == Subject::Colony || realm(f),
            Happened::ColonyAssault { person: p }
            | Happened::ColonyExile { person: p }
            | Happened::ColonyRelease { person: p }
            | Happened::ColonyBurial { person: p }
            | Happened::ColonyCursed { person: p, .. }
            | Happened::ColonyCurseLifted { person: p, .. }
            | Happened::ColonyThrall { person: p } => who == Subject::Colony || person(p),
            Happened::RaidSeen { from, .. }
            | Happened::RaidArrived { from, .. }
            | Happened::RaidLeft { from, .. }
            | Happened::SneakSeen { from, .. } => who == Subject::Colony || place(from),
            Happened::ChildTaken {
                person: p,
                realm: f,
            } => who == Subject::Colony || person(p) || realm(f),
            Happened::MissionDone { town, .. } => who == Subject::Colony || place(town),
            Happened::MissionFallen {
                person: p, town, ..
            } => who == Subject::Colony || person(p) || place(town),
            Happened::TreatySigned { realm: f, .. }
            | Happened::TreatyEnded { realm: f, .. }
            | Happened::ColonyHostile { realm: f }
            | Happened::ColonyPeace { realm: f }
            | Happened::ColonyWar { realm: f }
            | Happened::WarTribute { realm: f, .. }
            | Happened::WarLapsed { realm: f } => who == Subject::Colony || realm(f),
            Happened::ReliefCame { realm: f, enemy } => {
                who == Subject::Colony || realm(f) || realm(enemy)
            }
            Happened::CampFounded { place: p, from, .. } => place(p) || place(from),
            Happened::RoadBuilt { from, to, .. } => place(from) || place(to),
            Happened::WarDeclared { realm: f, against } => realm(f) || realm(against),
            Happened::WarFor {
                realm: f,
                against,
                why,
            } => {
                let about = why.and_then(|(what, _)| what.subject());
                realm(f) || realm(against) || about == Some(who)
            }
            Happened::PeaceOver { a, b, what, .. } => {
                realm(a) || realm(b) || what.subject() == Some(who)
            }
            Happened::ColonyWarFor { realm: f, why, .. } => {
                who == Subject::Colony || realm(f) || why.subject() == Some(who)
            }
            Happened::Battle {
                attacker,
                defender,
                ruler_slain,
                ..
            } => place(attacker) || place(defender) || ruler_slain.is_some_and(person),
            Happened::SoughtDeath { person: p, against } => person(p) || against.is_some_and(realm),
            Happened::SoughtBeast { person: p, beast } => person(p) || who == Subject::Beast(beast),
            Happened::DeniedDeath { person: p } => person(p),
            Happened::PeaceMade { a, b } => realm(a) || realm(b),
            Happened::Ruined { place: p, by } => place(p) || realm(by),
            Happened::Reclaimed {
                place: p,
                by,
                realm: f,
            } => place(p) || person(by) || realm(f),
            Happened::Betrayal {
                realm: f,
                traitor,
                victim,
                motive,
                method,
            } => {
                realm(f)
                    || person(traitor)
                    || person(victim)
                    || match motive {
                        Motive::PassedOver { old } => person(old),
                        Motive::LostBattle { at } => place(at),
                        Motive::Bribed { by } => realm(by),
                        Motive::Ambition | Motive::Heir | Motive::Avenging => false,
                    }
                    || matches!(method, Method::Revolt { from } if place(from))
            }
            Happened::ArtifactMade {
                artifact: a,
                maker,
                at,
            } => artifact(a) || person(maker) || place(at),
            Happened::ArtifactStolen {
                artifact: a,
                from,
                by,
            } => artifact(a) || place(from) || person(by),
            Happened::ArtifactLost { artifact: a, at } => artifact(a) || at.is_some_and(place),
            Happened::ArtifactPassed {
                artifact: a,
                old,
                new,
            } => artifact(a) || person(old) || person(new),
            Happened::ArtifactKept {
                artifact: a,
                old,
                at,
            } => artifact(a) || person(old) || place(at),
            Happened::ArtifactColony { artifact: a, act } => {
                artifact(a)
                    || who == Subject::Colony
                    || matches!(act, ArtifactAct::Studied(p) | ArtifactAct::Forged(p) if person(p))
            }
            Happened::BeastWoke { beast } => who == Subject::Beast(beast),
            Happened::BeastFreed { beast } => {
                who == Subject::Colony || who == Subject::Beast(beast)
            }
            Happened::CavernBroken { place: p, beast } => place(p) || who == Subject::Beast(beast),
            Happened::BeastSlain { beast } => {
                who == Subject::Colony || who == Subject::Beast(beast)
            }
            Happened::BeastRavaged {
                beast,
                place: p,
                named,
                ..
            } => who == Subject::Beast(beast) || place(p) || named.is_some_and(person),
            Happened::DugTooDeep {
                place: p,
                from,
                warren,
                demon,
                first_beast,
            } => {
                place(p)
                    || realm(from)
                    || realm(warren)
                    || person(demon)
                    || first_beast.is_some_and(
                        |b| matches!(who, Subject::Beast(x) if (b..b + DEMONS_RISEN).contains(&x)),
                    )
            }
            Happened::HeroSlewDemon { hero, demon } => person(hero) || person(demon),
            Happened::MasterworkMade { maker, .. } => who == Subject::Colony || person(maker),
            Happened::BookWritten { book, author } => {
                who == Subject::Book(book) || author.is_some_and(person)
            }
            Happened::BookCopied {
                book,
                original,
                copyist,
            } => {
                who == Subject::Book(book)
                    || who == Subject::Book(original)
                    || copyist.is_some_and(person)
            }
            Happened::TongueLearned { who: w, .. } => person(w),
            Happened::BookLost { book, .. } => who == Subject::Book(book),
            Happened::PlaceLearned { place: p, book } => place(p) || who == Subject::Book(book),
        }
    }

    /// Everyone and everything the record names, for what a reader knows
    /// to decide whether to be told of it.
    pub fn subjects(&self) -> Vec<Subject> {
        use Subject::{Artifact, Colony, Person, Place, Realm};
        match *self {
            Happened::Settled { place } => vec![Place(place)],
            Happened::Founded {
                place, from, by, ..
            } => vec![Place(place), Place(from), Person(by)],
            Happened::RingHeld { realm, holder } => {
                vec![Subject::Ring, Realm(realm), Person(holder)]
            }
            Happened::RingLost { realm, old } => vec![Subject::Ring, Realm(realm), Person(old)],
            Happened::RingFell { old, at } => vec![Subject::Ring, Person(old), Place(at)],
            Happened::BlessingLost { old, now, hands } => {
                let mut said = vec![Subject::Ring, Person(old), Person(now)];
                if hands == StarHands::Colony {
                    said.push(Colony);
                }
                said
            }
            Happened::BlessingBack {
                old,
                hands,
                now,
                realm,
            } => {
                let mut said = vec![Subject::Ring, Person(old), Person(now), Realm(realm)];
                if hands == StarHands::Colony {
                    said.push(Colony);
                }
                said
            }
            Happened::RingSeized { realm, by, at } => {
                vec![Subject::Ring, Realm(realm), Person(by), Place(at)]
            }
            Happened::RingStolen { realm, by } => {
                vec![Subject::Ring, Subject::Colony, Realm(realm), Person(by)]
            }
            Happened::RingRecovered { place } => {
                vec![Subject::Ring, Subject::Colony, Place(place)]
            }
            Happened::RingRumour { realm } | Happened::RingAnswered { realm, .. } => {
                vec![Subject::Ring, Subject::Colony, Realm(realm)]
            }
            Happened::RingWorn { person }
            | Happened::RingRemoved { person }
            | Happened::RingTaken { person } => {
                vec![Subject::Ring, Person(person)]
            }
            Happened::RingPassed { realm, old, new } => {
                vec![Subject::Ring, Realm(realm), Person(old), Person(new)]
            }
            Happened::LesserRingGiven { realm, to, .. } => vec![Realm(realm), Person(to)],
            Happened::LesserRingPassed { old, new, .. } => vec![Person(old), Person(new)],
            Happened::LesserRingLost { old, .. } => vec![Person(old)],
            Happened::LesserRingArrived { person, .. } => vec![Subject::Colony, Person(person)],
            Happened::RingForged {
                ring, realm, child, ..
            } => vec![Subject::LesserRing(ring), Realm(realm), Person(child)],
            Happened::RingHandedDown {
                ring,
                made_for,
                old,
                new,
                ..
            }
            | Happened::RingTakenUp {
                ring,
                made_for,
                old,
                new,
                ..
            } => vec![
                Subject::LesserRing(ring),
                Person(made_for),
                Person(old),
                Person(new),
            ],
            Happened::RingWithoutHeir {
                ring,
                made_for,
                old,
                ..
            } => vec![Subject::LesserRing(ring), Person(made_for), Person(old)],
            Happened::RingLooted {
                ring,
                made_for,
                old,
                new,
                realm,
                ..
            } => vec![
                Subject::LesserRing(ring),
                Realm(realm),
                Person(made_for),
                Person(old),
                Person(new),
            ],
            Happened::RingCameHome {
                ring,
                made_for,
                person,
                ..
            } => vec![
                Subject::LesserRing(ring),
                Subject::Colony,
                Person(made_for),
                Person(person),
            ],
            Happened::StarTaken {
                old,
                new,
                realm,
                from,
                ..
            } => vec![
                Subject::Ring,
                Realm(realm),
                Realm(from),
                Person(old),
                Person(new),
            ],
            Happened::MasterNamed { by, person } => vec![Person(by), Person(person)],
            Happened::OrderFounded { first } => vec![Person(first)],
            Happened::KeeperNamed { person } => vec![Subject::Ring, Person(person)],
            Happened::Crowned { realm, person, at } => {
                vec![Realm(realm), Person(person), Place(at)]
            }
            Happened::Succeeded {
                realm,
                old,
                new,
                at,
                cause,
                beaten,
            } => [Realm(realm), Person(old), Person(new), Place(at)]
                .into_iter()
                .chain(beaten.iter().flatten().map(|&b| Person(b)))
                .chain(cause.and_then(culprit))
                .collect(),
            Happened::Died {
                person, at, cause, ..
            } => [Person(person)]
                .into_iter()
                .chain(at.map(Place))
                .chain(cause.and_then(culprit))
                .collect(),
            Happened::Moved { from, to, .. } => vec![Place(from), Place(to)],
            Happened::ColonyFounded { .. } | Happened::AlertRaised | Happened::AlertReleased => {
                vec![Colony]
            }
            Happened::ColonyRose { realm, .. } => vec![Colony, Realm(realm)],
            Happened::ColonyAssault { person }
            | Happened::ColonyExile { person }
            | Happened::ColonyRelease { person }
            | Happened::ColonyBurial { person }
            | Happened::ColonyCursed { person, .. }
            | Happened::ColonyCurseLifted { person, .. }
            | Happened::ColonyThrall { person } => {
                vec![Colony, Person(person)]
            }
            Happened::RaidSeen { from, .. }
            | Happened::RaidArrived { from, .. }
            | Happened::RaidLeft { from, .. }
            | Happened::SneakSeen { from, .. } => vec![Colony, Place(from)],
            Happened::ChildTaken { person, realm } => vec![Colony, Person(person), Realm(realm)],
            Happened::MissionDone { town, .. } => vec![Colony, Place(town)],
            Happened::MissionFallen { person, town, .. } => {
                vec![Colony, Person(person), Place(town)]
            }
            Happened::TreatySigned { realm, .. }
            | Happened::TreatyEnded { realm, .. }
            | Happened::ColonyHostile { realm }
            | Happened::ColonyPeace { realm }
            | Happened::ColonyWar { realm }
            | Happened::WarTribute { realm, .. }
            | Happened::WarLapsed { realm } => vec![Colony, Realm(realm)],
            Happened::ReliefCame { realm, enemy } => vec![Colony, Realm(realm), Realm(enemy)],
            Happened::CampFounded { place, from, .. } => vec![Place(place), Place(from)],
            Happened::RoadBuilt { from, to, .. } => vec![Place(from), Place(to)],
            Happened::WarDeclared { realm, against } => vec![Realm(realm), Realm(against)],
            Happened::WarFor {
                realm,
                against,
                why,
            } => [Realm(realm), Realm(against)]
                .into_iter()
                .chain(why.and_then(|(what, _)| what.subject()))
                .collect(),
            Happened::PeaceOver { a, b, what, .. } => [Realm(a), Realm(b)]
                .into_iter()
                .chain(what.subject())
                .collect(),
            Happened::ColonyWarFor { realm, why, .. } => [Colony, Realm(realm)]
                .into_iter()
                .chain(why.subject())
                .collect(),
            Happened::Battle {
                attacker,
                defender,
                ruler_slain,
                ..
            } => [Place(attacker), Place(defender)]
                .into_iter()
                .chain(ruler_slain.map(Person))
                .collect(),
            Happened::SoughtDeath { person, against } => [Person(person)]
                .into_iter()
                .chain(against.map(Realm))
                .collect(),
            Happened::SoughtBeast { person, beast } => vec![Person(person), Subject::Beast(beast)],
            Happened::DeniedDeath { person } => vec![Person(person)],
            Happened::PeaceMade { a, b } => vec![Realm(a), Realm(b)],
            Happened::Ruined { place, by } => vec![Place(place), Realm(by)],
            Happened::Reclaimed { place, by, realm } => {
                vec![Place(place), Person(by), Realm(realm)]
            }
            Happened::Betrayal {
                realm,
                traitor,
                victim,
                motive,
                method,
            } => {
                let mut out = vec![Realm(realm), Person(traitor), Person(victim)];
                match motive {
                    Motive::PassedOver { old } => out.push(Person(old)),
                    Motive::LostBattle { at } => out.push(Place(at)),
                    Motive::Bribed { by } => out.push(Realm(by)),
                    Motive::Ambition | Motive::Heir | Motive::Avenging => {}
                }
                if let Method::Revolt { from } = method {
                    out.push(Place(from));
                }
                out
            }
            Happened::ArtifactMade {
                artifact,
                maker,
                at,
            } => vec![Artifact(artifact), Person(maker), Place(at)],
            Happened::ArtifactStolen { artifact, from, by } => {
                vec![Artifact(artifact), Place(from), Person(by)]
            }
            Happened::ArtifactLost { artifact, at } => [Artifact(artifact)]
                .into_iter()
                .chain(at.map(Place))
                .collect(),
            Happened::ArtifactPassed { artifact, old, new } => {
                vec![Artifact(artifact), Person(old), Person(new)]
            }
            Happened::ArtifactKept { artifact, old, at } => {
                vec![Artifact(artifact), Person(old), Place(at)]
            }
            Happened::ArtifactColony { artifact, act } => {
                let who = match act {
                    ArtifactAct::Studied(p) | ArtifactAct::Forged(p) => Some(Person(p)),
                    _ => None,
                };
                [Artifact(artifact), Colony]
                    .into_iter()
                    .chain(who)
                    .collect()
            }
            Happened::BeastWoke { beast } => vec![Subject::Beast(beast)],
            Happened::BeastFreed { beast } => vec![Colony, Subject::Beast(beast)],
            Happened::CavernBroken { place, beast } => vec![Place(place), Subject::Beast(beast)],
            Happened::BeastSlain { beast } => vec![Colony, Subject::Beast(beast)],
            Happened::BeastRavaged {
                beast,
                place,
                named,
                ..
            } => [Subject::Beast(beast), Place(place)]
                .into_iter()
                .chain(named.map(Person))
                .collect(),
            Happened::DugTooDeep {
                place,
                from,
                warren,
                demon,
                first_beast,
            } => [Place(place), Realm(from), Realm(warren), Person(demon)]
                .into_iter()
                .chain(
                    first_beast
                        .into_iter()
                        .flat_map(|b| (b..b + DEMONS_RISEN).map(Subject::Beast)),
                )
                .collect(),
            Happened::HeroSlewDemon { hero, demon } => vec![Person(hero), Person(demon)],
            Happened::MasterworkMade { maker, .. } => vec![Colony, Person(maker)],
            Happened::BookWritten { book, author } => [Subject::Book(book)]
                .into_iter()
                .chain(author.map(Person))
                .collect(),
            Happened::BookCopied {
                book,
                original,
                copyist,
            } => [Subject::Book(book), Subject::Book(original)]
                .into_iter()
                .chain(copyist.map(Person))
                .collect(),
            Happened::TongueLearned { who, .. } => vec![Person(who)],
            Happened::BookLost { book, .. } => vec![Subject::Book(book)],
            Happened::PlaceLearned { place, book } => vec![Place(place), Subject::Book(book)],
        }
    }
}

/// A piece of a sentence; a link names something the viewer can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seg {
    pub text: String,
    pub link: Option<Subject>,
}

/// Everything a sentence needs to name people and places.
pub struct Names<'a> {
    pub people: &'a Register,
    pub settlements: &'a [Settlement],
    pub factions: &'a [Faction],
    pub first_king: Option<PersonId>,
    /// Years of history worldgen ran, and the seed it ran from.
    pub length: i32,
    pub history_seed: u64,
}

impl Names<'_> {
    pub fn faction_of(&self, place: SettlementId) -> FactionId {
        self.settlements[usize::from(place)].faction
    }

    fn person(&self, id: PersonId) -> &Person {
        self.people.get(id)
    }
}

struct Line(Vec<Seg>);

impl Line {
    fn text(mut self, text: impl Into<String>) -> Line {
        self.0.push(Seg {
            text: text.into(),
            link: None,
        });
        self
    }

    fn link(mut self, text: impl Into<String>, link: Subject) -> Line {
        self.0.push(Seg {
            text: text.into(),
            link: Some(link),
        });
        self
    }

    fn person(self, names: &Names, id: PersonId, at: Option<SettlementId>) -> Line {
        let line = self.link(names.person(id).name(), Subject::Person(id));
        match at {
            Some(p) => line.text("of").place(names, p),
            None => line,
        }
    }

    fn place(self, names: &Names, id: SettlementId) -> Line {
        self.link(
            names.settlements[usize::from(id)].name.clone(),
            Subject::Place(id),
        )
    }

    /// "The ring of fire made for X", linked to the ring's page; rings have
    /// no names of their own yet.
    fn ring(
        self,
        names: &Names,
        the: &str,
        ring: u32,
        element: crate::Element,
        made_for: PersonId,
    ) -> Line {
        self.link(
            format!("{the} ring of {}", element.name()),
            Subject::LesserRing(ring),
        )
        .text("made for")
        .person(names, made_for, None)
    }

    /// The thing a war is over, by name.
    fn thing(self, names: &Names, what: Grievance) -> Line {
        match what {
            Grievance::Slain { who } => self.text("the death of").person(names, who, None),
            Grievance::Town { place } => self.place(names, place),
            Grievance::Artifact { artifact } => self.link(
                names.people.lore.artifacts[usize::from(artifact)]
                    .name
                    .clone(),
                Subject::Artifact(artifact),
            ),
            Grievance::Ring { ring } => {
                let r = names.people.rings[ring as usize];
                self.ring(names, "the", ring, r.element, r.made_for)
            }
            Grievance::Star => self.link("the First Star", Subject::Ring),
            Grievance::Treaty => self.text("the broken treaty"),
            Grievance::Tribute { town } => self.text("the tribute from").place(names, town),
            Grievance::Raid { town } => self.text("the raid on").place(names, town),
            Grievance::Greed => self.text("what the colony holds"),
        }
    }

    /// Why a war began, ending the sentence.
    fn over(self, names: &Names, what: Grievance, since: i32) -> Line {
        match what {
            Grievance::Slain { .. } => self
                .text("over")
                .thing(names, what)
                .text(format!("in year {since}.")),
            Grievance::Town { .. } => self
                .text("over the loss of")
                .thing(names, what)
                .text(format!("in year {since}.")),
            Grievance::Artifact { .. } => self
                .text("over")
                .thing(names, what)
                .text(format!(", stolen in year {since}.")),
            Grievance::Ring { .. } | Grievance::Star => self
                .text("over")
                .thing(names, what)
                .text(format!(", taken in year {since}.")),
            Grievance::Treaty => self.text(format!("over the treaty broken in year {since}.")),
            Grievance::Tribute { .. } | Grievance::Raid { .. } => self
                .text("over")
                .thing(names, what)
                .text(format!("in year {since}.")),
            Grievance::Greed => self.text("for no wrong done them, only for what it holds."),
        }
    }

    /// What a peace made of the war's grievance, ending the sentence.
    fn came_of(
        self,
        names: &Names,
        what: Grievance,
        outcome: Outcome,
        a: FactionId,
        b: FactionId,
    ) -> Line {
        match outcome {
            Outcome::Regained => self
                .thing(names, what)
                .text("is back with the")
                .realm(names, a)
                .text("."),
            Outcome::Kept => match what {
                Grievance::Town { .. } => self.thing(names, what).text("was not given back."),
                _ => self
                    .text("the")
                    .realm(names, b)
                    .text("kept")
                    .thing(names, what)
                    .text("."),
            },
            Outcome::Lost => self
                .text("neither side holds")
                .thing(names, what)
                .text("now."),
            Outcome::Avenged => self.thing(names, what).text("was avenged."),
            Outcome::Unanswered => self.thing(names, what).text("went unanswered."),
        }
    }

    fn realm(self, names: &Names, id: FactionId) -> Line {
        self.link(
            names.factions[usize::from(id)].name.clone(),
            Subject::Realm(id),
        )
    }
}

/// Why a realm went to war with the colony, as plain words from "over" on.
pub(crate) fn colony_war_words(names: &Names, why: Grievance, since: i32) -> String {
    let line = match why {
        Grievance::Star => Line(Vec::new())
            .text("for")
            .thing(names, why)
            .text(", which the colony holds."),
        Grievance::Ring { .. } => Line(Vec::new())
            .text("for")
            .thing(names, why)
            .text(", which the colony holds."),
        _ => Line(Vec::new()).over(names, why, since),
    };
    plain(&line.0)
}

/// What killed them, as the verb phrase after the dead person's name.
fn cause_phrase(line: Line, names: &Names, cause: DeathCause) -> Line {
    match cause {
        DeathCause::OldAge => line.text("died of old age"),
        DeathCause::Illness => line.text("died of illness"),
        DeathCause::Battle { by } => line
            .text("fell in battle against the host of the")
            .realm(names, by),
        DeathCause::Betrayed { by } => line.text("was struck down by").person(names, by, None),
        DeathCause::Beast { beast } => {
            let b = &names.people.lore.beasts[usize::from(beast)];
            line.text("was killed by")
                .link(b.title(), Subject::Beast(beast))
        }
        DeathCause::Demons => line.text("died when the dark came up from the deep"),
        DeathCause::Slain { by: Some(by) } => line.text("was slain by").person(names, by, None),
        DeathCause::Slain { by: None } => line.text("was put to the sword by the colony"),
        DeathCause::Sacked => line.text("fell when the colony took the town"),
        DeathCause::Expedition => line.text("fell on a mission of the colony"),
        DeathCause::Raiding => line.text("was slain raiding the colony"),
        DeathCause::Colony(_) => line.text("died in the colony"),
    }
}

/// How the betrayal was done, after the victim's title.
fn method_phrase(line: Line, names: &Names, method: Method) -> Line {
    match method {
        Method::Poison => line.text(", with poison at a feast"),
        Method::Knife => line.text(", with a knife in the night"),
        Method::Revolt { from } => line
            .text(", in open revolt with the people of")
            .place(names, from),
        Method::Camp => line.text(", in the camp in the midst of the war"),
    }
}

/// Why it was done, as a second sentence.
fn motive_phrase(line: Line, names: &Names, traitor: PersonId, motive: Motive) -> Line {
    let he = if names.person(traitor).sex == Sex::Male {
        "He"
    } else {
        "She"
    };
    match motive {
        Motive::Ambition => line.text(format!("{he} coveted the seat.")),
        Motive::Heir => line.text(format!(
            "{he} was the named heir and would not wait for the seat."
        )),
        Motive::PassedOver { old } => line
            .text(format!("{he} was kin of"))
            .person(names, old, None)
            .text(", whom the ruler had followed on the seat, and never forgave it."),
        Motive::Avenging => line.text(format!(
            "{he} held the ruler to blame for kin lost in the wars."
        )),
        Motive::LostBattle { at } => line
            .text(format!("{he} blamed the ruler for the defeat at"))
            .place(names, at)
            .text("."),
        Motive::Bribed { by } => line
            .text(format!("{he} was said to have taken the gold of the"))
            .realm(names, by)
            .text(", then at war with the realm."),
    }
}

/// The subject, other than the dead, that a death names.
fn culprit(cause: DeathCause) -> Option<Subject> {
    match cause {
        DeathCause::Battle { by } => Some(Subject::Realm(by)),
        DeathCause::Betrayed { by } | DeathCause::Slain { by: Some(by) } => {
            Some(Subject::Person(by))
        }
        DeathCause::Beast { beast } => Some(Subject::Beast(beast)),
        _ => None,
    }
}

/// How `old` was kin to `new`, said from `new`'s side ("his mother").
fn kin(names: &Names, new: PersonId, old: PersonId) -> Option<String> {
    let (n, o) = (names.person(new), names.person(old));
    let his = if n.sex == Sex::Male { "his" } else { "her" };
    let (mother_or_father, son_or_daughter, brother_or_sister) = if o.sex == Sex::Male {
        ("father", "son", "brother")
    } else {
        ("mother", "daughter", "sister")
    };
    if n.mother == Some(old) || n.father == Some(old) {
        return Some(format!("{his} {mother_or_father}"));
    }
    if o.mother == Some(new) || o.father == Some(new) {
        return Some(format!("{his} {son_or_daughter}"));
    }
    let share = |a: Option<PersonId>, b: Option<PersonId>| a.is_some() && a == b;
    if share(n.mother, o.mother) || share(n.father, o.father) {
        return Some(format!("{his} {brother_or_sister}"));
    }
    None
}

fn plural(count: u16, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

impl Entry {
    /// The record as a sentence, in pieces so names can be clicked.
    pub fn sentence(&self, names: &Names) -> Vec<Seg> {
        let line = Line(Vec::new()).text(format!("Year {}:", self.year));
        match self.what {
            Happened::Settled { place } => {
                let s = &names.settlements[usize::from(place)];
                let folk = names.factions[usize::from(s.faction)].folk.name();
                let (verb, what) = match s.kind {
                    SettlementKind::Warren => ("was dug by", "The warren of"),
                    SettlementKind::Camp => ("was pitched by", "The camp of"),
                    SettlementKind::Town => ("was settled by", "The town of"),
                };
                line.text(what)
                    .place(names, place)
                    .text(format!("{verb} {folk} folk of the"))
                    .realm(names, s.faction)
                    .text(".")
            }
            Happened::Founded {
                place,
                from,
                by,
                people,
            } => line
                .text("The town of")
                .place(names, place)
                .text("was founded by")
                .person(names, by, Some(from))
                .text(format!(
                    "and {}, who left their home to settle new ground in the",
                    plural(people - 1, "other", "others")
                ))
                .realm(names, names.faction_of(place))
                .text("."),
            Happened::RingHeld { realm, holder } => {
                let king = names.first_king == Some(holder);
                let line = line
                    .link(crate::FIRST_STAR_TITLE, Subject::Ring)
                    .text(if king {
                        ", the ring of the First Elven King, was held by"
                    } else {
                        ", was held by"
                    });
                line.person(names, holder, None)
                    .text("who rules the")
                    .realm(names, realm)
                    .text(".")
            }
            Happened::RingLost { realm, old } => line
                .link("The First Star", Subject::Ring)
                .text("lay with the dead")
                .person(names, old, None)
                .text("when the")
                .realm(names, realm)
                .text("had no heir to take the seat."),
            Happened::RingFell { old, at } => line
                .link("The First Star", Subject::Ring)
                .text("lay where")
                .person(names, old, None)
                .text("fell, at")
                .place(names, at)
                .text("."),
            Happened::BlessingLost { old, now, hands } => {
                let line = line
                    .text("The elves lost the blessing of")
                    .link("the First Star", Subject::Ring)
                    .text(".")
                    .person(names, old, None)
                    .text("held it, and");
                let line = match hands {
                    StarHands::Held => line.text("now").person(names, now, None).text("has it."),
                    StarHands::Lost => line.text("now no hand holds it."),
                    StarHands::Colony => line
                        .text("now the")
                        .link("colony", Subject::Colony)
                        .text("has it."),
                };
                line.text("Elves sicken and grow old again.")
            }
            Happened::RingForged {
                ring,
                element,
                realm,
                child,
                traits,
            } => {
                let named: Vec<&str> = traits
                    .into_iter()
                    .flatten()
                    .filter_map(|t| crate::TRAITS.get(usize::from(t)))
                    .map(|t| t.name)
                    .collect();
                let gift = if named.is_empty() {
                    ".".to_string()
                } else {
                    format!(", a ring of {}.", named.join(" and "))
                };
                line.link(
                    format!("A ring of {}", element.name()),
                    Subject::LesserRing(ring),
                )
                .text("was made for")
                .person(names, child, None)
                .text("of the")
                .realm(names, realm)
                .text(gift)
            }
            Happened::RingHandedDown {
                ring,
                element,
                made_for,
                old,
                new,
            } => line
                .ring(names, "The", ring, element, made_for)
                .text("passed from")
                .person(names, old, None)
                .text("to")
                .person(names, new, None)
                .text("."),
            Happened::RingWithoutHeir {
                ring,
                element,
                made_for,
                old,
            } => line
                .ring(names, "The", ring, element, made_for)
                .text("was left with no kin to take it when")
                .person(names, old, None)
                .text("was gone."),
            Happened::RingTakenUp {
                ring,
                element,
                made_for,
                old,
                new,
                adopted,
            } => {
                let line = if adopted {
                    line.person(names, new, None)
                        .text(", an orphan, was adopted and took")
                } else {
                    line.text("The house of")
                        .person(names, new, None)
                        .text("was raised to nobility and took")
                };
                line.ring(names, "the", ring, element, made_for)
                    .text("that")
                    .person(names, old, None)
                    .text("left.")
            }
            Happened::RingLooted {
                ring,
                element,
                made_for,
                old,
                new,
                realm,
                won_back,
            } => line
                .person(names, new, None)
                .text("of the")
                .realm(names, realm)
                .text(if won_back { "won back" } else { "took" })
                .ring(names, "the", ring, element, made_for)
                .text("when")
                .person(names, old, None)
                .text("fell in battle."),
            Happened::RingCameHome {
                ring,
                element,
                made_for,
                person,
            } => line
                .person(names, person, None)
                .text("brought")
                .ring(names, "the", ring, element, made_for)
                .text("to the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::StarTaken {
                old,
                new,
                realm,
                won_back,
                ..
            } => line
                .person(names, new, None)
                .text("of the")
                .realm(names, realm)
                .text(if won_back { "won back" } else { "took" })
                .link("the First Star", Subject::Ring)
                .text("when")
                .person(names, old, None)
                .text("fell in battle."),
            Happened::BlessingBack {
                old,
                hands,
                now,
                realm,
            } => {
                let line = line
                    .text("The blessing of")
                    .link("the First Star", Subject::Ring)
                    .text("came back to the elves.");
                let line = match hands {
                    StarHands::Held => line.person(names, old, None).text("held it, and"),
                    StarHands::Lost => line
                        .text("It lay lost after")
                        .person(names, old, None)
                        .text(", and"),
                    StarHands::Colony => line
                        .text("The")
                        .link("colony", Subject::Colony)
                        .text("held it, and"),
                };
                line.text("now")
                    .person(names, now, None)
                    .text("who rules the")
                    .realm(names, realm)
                    .text("holds it. No elf falls ill or dies of age.")
            }
            Happened::RingSeized { realm, by, at } => line
                .person(names, by, None)
                .text("of the")
                .realm(names, realm)
                .text("took up")
                .link("the First Star", Subject::Ring)
                .text("from")
                .place(names, at)
                .text("."),
            Happened::RingStolen { realm, by } => line
                .person(names, by, None)
                .text("of the")
                .realm(names, realm)
                .text("carried")
                .link("the First Star", Subject::Ring)
                .text("out of the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::RingRecovered { place } => line
                .text("A squad of the")
                .link("colony", Subject::Colony)
                .text("brought")
                .link("the First Star", Subject::Ring)
                .text("home from")
                .place(names, place)
                .text("."),
            Happened::RingRumour { realm } => line
                .text("The")
                .realm(names, realm)
                .text("heard that the")
                .link("colony", Subject::Colony)
                .text("holds")
                .link("the First Star", Subject::Ring)
                .text("."),
            Happened::RingAnswered { realm, gave } => line
                .text("An envoy of the")
                .realm(names, realm)
                .text("asked the")
                .link("colony", Subject::Colony)
                .text("for")
                .link("the First Star", Subject::Ring)
                .text(if gave {
                    "and it was given."
                } else {
                    "and was refused."
                }),
            Happened::RingWorn { person } => line
                .person(names, person, None)
                .text("put on")
                .link("the First Star", Subject::Ring)
                .text("."),
            Happened::RingTaken { person } => line
                .text("Raiders slew")
                .person(names, person, None)
                .text("and took")
                .link("the First Star", Subject::Ring)
                .text("."),
            Happened::RingRemoved { person } => line
                .person(names, person, None)
                .text("took off")
                .link("the First Star", Subject::Ring)
                .text("."),
            Happened::RingPassed { realm, old, new } => line
                .link("The First Star", Subject::Ring)
                .text(", the ring of the First Elven King, passed from")
                .person(names, old, None)
                .text("to")
                .person(names, new, None)
                .text("who rules the")
                .realm(names, realm)
                .text("."),
            Happened::LesserRingGiven {
                element,
                realm,
                to,
                traits,
            } => {
                let named: Vec<&str> = traits
                    .into_iter()
                    .flatten()
                    .filter_map(|t| crate::TRAITS.get(usize::from(t)))
                    .map(|t| t.name)
                    .collect();
                let gift = if named.is_empty() {
                    ".".to_string()
                } else {
                    format!(", a ring of {}.", named.join(" and "))
                };
                line.text(format!(
                    "The lesser ring of {} was given to",
                    element.name()
                ))
                .person(names, to, None)
                .text("of the")
                .realm(names, realm)
                .text(gift)
            }
            Happened::LesserRingPassed { element, old, new } => line
                .text(format!("The lesser ring of {} passed from", element.name()))
                .person(names, old, None)
                .text("to")
                .person(names, new, None)
                .text("."),
            Happened::LesserRingLost { element, old } => line
                .text(format!(
                    "The lesser ring of {} lay with the dead",
                    element.name()
                ))
                .person(names, old, None)
                .text(", who left no child."),
            Happened::LesserRingArrived { element, person } => line
                .text(format!(
                    "The lesser ring of {} came to the colony on",
                    element.name()
                ))
                .person(names, person, None)
                .text("."),
            Happened::MasterNamed { by, person } => line
                .person(names, by, None)
                .text("named")
                .person(names, person, None)
                .text("a master wizard."),
            Happened::KeeperNamed { person } => line
                .person(names, person, None)
                .text("is a Keeper: the")
                .link("the First Star", Subject::Ring)
                .text("has no hold on them."),
            Happened::OrderFounded { first } => line
                .person(names, first, None)
                .text("founded an order of master wizards."),
            Happened::Crowned { realm, person, at } => {
                let demon = names.person(person).demon;
                let king = names.first_king == Some(person);
                let title = if king {
                    "the First Elven King"
                } else {
                    "ruler"
                };
                let line = if demon { line.text("The demon") } else { line };
                line.person(names, person, Some(at))
                    .text(format!("was crowned {title} of the"))
                    .realm(names, realm)
                    .text(".")
            }
            Happened::Succeeded {
                realm,
                old,
                new,
                at,
                cause,
                beaten,
            } if beaten[0].is_some() => {
                let line = line
                    .person(names, new, Some(at))
                    .text("won the seat of the")
                    .realm(names, realm)
                    .text("in challenge, defeating");
                let line = match beaten {
                    [Some(first), Some(second)] => line
                        .person(names, first, None)
                        .text("and")
                        .person(names, second, None),
                    [Some(one), None] | [None, Some(one)] => line.person(names, one, None),
                    [None, None] => line,
                };
                let line = line.text(", when").person(names, old, None);
                match cause {
                    Some(cause) => cause_phrase(line, names, cause).text("."),
                    None => line.text("grew too old to hold it."),
                }
            }
            Happened::Succeeded {
                realm,
                old,
                new,
                at,
                cause: Some(cause),
                ..
            } => {
                let line = line
                    .person(names, new, Some(at))
                    .text("became ruler of the")
                    .realm(names, realm);
                let line = match kin(names, new, old) {
                    Some(k) => line.text(format!("when {k}")),
                    None => line.text("when"),
                }
                .person(names, old, None);
                let line = if names.first_king == Some(old) {
                    line.text(", the First Elven King,")
                } else {
                    line
                };
                cause_phrase(line, names, cause).text(".")
            }
            Happened::Succeeded {
                realm,
                old,
                new,
                at,
                cause: None,
                ..
            } => {
                let line = line
                    .person(names, new, Some(at))
                    .text("became ruler of the")
                    .realm(names, realm);
                let line = match kin(names, new, old) {
                    Some(k) => line
                        .text(format!("after the death of {k},"))
                        .person(names, old, None),
                    None => line.text("after the death of").person(names, old, None),
                };
                let line = if names.first_king == Some(old) {
                    line.text(", the First Elven King")
                } else {
                    line
                };
                line.text(".")
            }
            Happened::Died {
                person,
                at,
                age,
                cause,
            } => {
                let p = names.person(person);
                if p.demon {
                    let line = line.text("The demon").person(names, person, at);
                    match cause {
                        Some(c) => cause_phrase(line, names, c).text("."),
                        None => line.text("was slain."),
                    }
                } else {
                    line.person(names, person, at).text(format!(
                        "died at the age of {age}, the longest life the world had known."
                    ))
                }
            }
            Happened::Moved { from, to, count } => {
                let line = line
                    .text(format!("{} moved from", plural(count, "person", "people")))
                    .place(names, from)
                    .text("to")
                    .place(names, to);
                if names.faction_of(from) == names.faction_of(to) {
                    line.text("in the last ten years.")
                } else {
                    line.text("in the last ten years, leaving the")
                        .realm(names, names.faction_of(from))
                        .text("for the")
                        .realm(names, names.faction_of(to))
                        .text(".")
                }
            }
            Happened::ColonyFounded { x, y, people } => {
                line.link("The colony", Subject::Colony).text(format!(
                    "was founded by {} at region {x}, {y}.",
                    plural(people, "settler", "settlers")
                ))
            }
            Happened::ColonyAssault { person } => line
                .person(names, person, None)
                .text("struck another settler of the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::ColonyExile { person } => line
                .person(names, person, None)
                .text("was exiled from the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::ColonyRelease { person } => line
                .person(names, person, None)
                .text("was released from the jail of the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::ColonyBurial { person } => line
                .person(names, person, None)
                .text("was laid in a tomb of the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::ColonyCursed { person, curse } => line.person(names, person, None).text(
                format!("joined the colony under the {} curse.", curse.name()),
            ),
            Happened::ColonyCurseLifted { person, curse } => line.person(names, person, None).text(
                format!("was freed of the {} curse by Wardings.", curse.name()),
            ),
            Happened::ColonyThrall { person } => line
                .person(names, person, None)
                .text("was raised from a grave as a thrall of the Rot."),
            Happened::AlertRaised => line
                .text("The")
                .link("colony", Subject::Colony)
                .text("raised the alert."),
            Happened::AlertReleased => line
                .text("The")
                .link("colony", Subject::Colony)
                .text("lifted the alert."),
            Happened::RaidSeen { from, count } => line
                .text(format!("{} raiders from", count))
                .place(names, from)
                .text("were seen on the road to the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::RaidArrived { from, count } => line
                .text(format!("{count} raiders from"))
                .place(names, from)
                .text("reached the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::SneakSeen {
                from,
                threat,
                count,
            } => line
                .text(match threat {
                    crate::Threat::Thief => format!("{count} thieves from"),
                    crate::Threat::Snatcher => format!("{count} snatchers from"),
                    crate::Threat::Ambush => format!("An ambush of {count} from"),
                    crate::Threat::RingThief => format!("{count} after the First Star from"),
                })
                .place(names, from)
                .text("was seen near the")
                .link("colony", Subject::Colony)
                .text("."),
            Happened::ChildTaken { person, realm } => line
                .person(names, person, None)
                .text("was carried off from the")
                .link("colony", Subject::Colony)
                .text("by snatchers of the")
                .realm(names, realm)
                .text("."),
            Happened::RaidLeft {
                from,
                survivors,
                loot,
            } => line
                .text("The raiders from")
                .place(names, from)
                .text(format!(
                    "left the colony: {survivors} lived, carrying goods worth {loot}."
                )),
            Happened::ColonyRose { rank, realm } => line
                .link("The colony", Subject::Colony)
                .text(format!("rose to a {} of the", rank.name().to_lowercase()))
                .realm(names, realm)
                .text("."),
            Happened::TreatySigned { realm, kind } => line
                .link("The colony", Subject::Colony)
                .text("and the")
                .realm(names, realm)
                .text(format!("signed a {} treaty.", kind.name().to_lowercase())),
            Happened::TreatyEnded { realm, kind } => line
                .text(format!(
                    "The {} treaty between the",
                    kind.name().to_lowercase()
                ))
                .realm(names, realm)
                .text("and the")
                .link("colony", Subject::Colony)
                .text("ended."),
            Happened::CampFounded {
                place,
                from,
                people,
            } => line
                .text("A band of")
                .text(plural(people, "goblin", "goblins"))
                .text("left the warren of")
                .place(names, from)
                .text("and pitched the camp of")
                .place(names, place)
                .text("for the")
                .realm(names, names.faction_of(place))
                .text("."),
            Happened::RoadBuilt {
                from,
                to,
                regions,
                bridges,
            } => {
                let line = if names.faction_of(from) == names.faction_of(to) {
                    line.text("The")
                        .realm(names, names.faction_of(from))
                        .text("finished a road from")
                        .place(names, from)
                        .text("to")
                        .place(names, to)
                } else {
                    line.text("A road was finished between")
                        .place(names, from)
                        .text("of the")
                        .realm(names, names.faction_of(from))
                        .text("and")
                        .place(names, to)
                        .text("of the")
                        .realm(names, names.faction_of(to))
                };
                let over = match bridges {
                    0 => String::new(),
                    n => format!(", with {}", plural(n, "bridge", "bridges")),
                };
                line.text(format!(", {regions} regions long{over}."))
            }
            Happened::ColonyHostile { realm } => line
                .link("The colony", Subject::Colony)
                .text("declared the")
                .realm(names, realm)
                .text("Hostile."),
            Happened::ColonyPeace { realm } => line
                .link("The colony", Subject::Colony)
                .text("made peace with the")
                .realm(names, realm)
                .text("."),
            Happened::ColonyWar { realm } => line
                .text("The")
                .realm(names, realm)
                .text("went to war with the colony."),
            Happened::WarTribute {
                realm,
                value,
                by_realm,
            } => {
                let line = if by_realm {
                    line.text("The").realm(names, realm).text("paid the colony")
                } else {
                    line.link("The colony", Subject::Colony)
                        .text("paid the")
                        .realm(names, realm)
                };
                line.text(format!("{value} in goods to end the war."))
            }
            Happened::MissionDone {
                kind,
                town,
                won,
                fallen,
            } => {
                let verb = match kind {
                    crate::MissionKind::Raid => "raided",
                    crate::MissionKind::Tribute => "demanded tribute of",
                    crate::MissionKind::Rescue => "went to rescue a captive from",
                    crate::MissionKind::Recover => "went to recover an artifact from",
                    crate::MissionKind::Conquer => "conquered",
                };
                let end = match (won, fallen) {
                    (true, 0) => "and won, with none lost.".to_string(),
                    (true, n) => format!("and won, with {n} lost."),
                    (false, 0) => "and was beaten.".to_string(),
                    (false, n) => format!("and was beaten, with {n} lost."),
                };
                line.text("A squad of the")
                    .link("colony", Subject::Colony)
                    .text(verb)
                    .place(names, town)
                    .text(end)
            }
            Happened::MissionFallen { person, town, .. } => line
                .person(names, person, None)
                .text("of the")
                .link("colony", Subject::Colony)
                .text("fell at")
                .place(names, town)
                .text("."),
            Happened::WarLapsed { realm } => line
                .text("The war between the colony and the")
                .realm(names, realm)
                .text("died away."),
            Happened::ReliefCame { realm, enemy } => line
                .text("The army of the")
                .realm(names, realm)
                .text("came to the colony's aid against the")
                .realm(names, enemy)
                .text("."),
            Happened::WarDeclared { realm, against } => line
                .text("The")
                .realm(names, realm)
                .text("declared war on the")
                .realm(names, against)
                .text("."),
            Happened::WarFor {
                realm,
                against,
                why,
            } => {
                let line = line
                    .text("The")
                    .realm(names, realm)
                    .text("declared war on the")
                    .realm(names, against);
                match why {
                    Some((what, since)) => line.over(names, what, since),
                    None => line.text("out of bad blood, with no wrong to name."),
                }
            }
            Happened::PeaceOver {
                a,
                b,
                what,
                outcome,
                ..
            } => line
                .text("The")
                .realm(names, a)
                .text("and the")
                .realm(names, b)
                .text("made peace;")
                .came_of(names, what, outcome, a, b),
            Happened::ColonyWarFor { realm, why, since } => line
                .text("The")
                .realm(names, realm)
                .text("went to war with the colony")
                .text(colony_war_words(names, why, since)),
            Happened::Battle {
                attacker,
                defender,
                won,
                fallen,
                ruler_slain,
            } => {
                let line = line
                    .text("The people of")
                    .place(names, attacker)
                    .text("marched on")
                    .place(names, defender)
                    .text(if won {
                        "and won the field;"
                    } else {
                        "and were beaten back;"
                    })
                    .text(format!("{} fell", plural(fallen, "person", "people")));
                match ruler_slain {
                    Some(r) => line
                        .text(", among them the ruler")
                        .person(names, r, None)
                        .text("."),
                    None => line.text("."),
                }
            }
            Happened::SoughtDeath { person, against } => {
                let line = line
                    .person(names, person, None)
                    .text(", old and grey, went to seek death in battle");
                match against {
                    Some(realm) => line
                        .text("against the host of the")
                        .realm(names, realm)
                        .text("and found it."),
                    None => line.text("at the colony and found it."),
                }
            }
            Happened::SoughtBeast { person, beast } => {
                let b = &names.people.lore.beasts[usize::from(beast)];
                line.person(names, person, None)
                    .text(", old and grey, went to seek death in battle against")
                    .link(b.title(), Subject::Beast(beast))
                    .text("and found it.")
            }
            Happened::DeniedDeath { person } => {
                let his = if names.person(person).sex == Sex::Male {
                    "his"
                } else {
                    "her"
                };
                line.person(names, person, None).text(format!(
                    ", old and grey, was denied {his} death in battle and died in bed."
                ))
            }
            Happened::PeaceMade { a, b } => line
                .text("The")
                .realm(names, a)
                .text("and the")
                .realm(names, b)
                .text("made peace."),
            Happened::Ruined { place, by } => {
                let what = match names.settlements[usize::from(place)].kind {
                    SettlementKind::Warren => "The warren of",
                    SettlementKind::Camp => "The camp of",
                    SettlementKind::Town => "The town of",
                };
                line.text(what)
                    .place(names, place)
                    .text("was ruined by the")
                    .realm(names, by)
                    .text(".")
            }
            Happened::Reclaimed { place, by, realm } => line
                .person(names, by, None)
                .text("and others settled the ruins of")
                .place(names, place)
                .text("again, for the")
                .realm(names, realm)
                .text("."),
            Happened::Betrayal {
                realm,
                traitor,
                victim,
                motive,
                method,
            } => {
                let line = line.person(names, traitor, None);
                let line = match kin(names, traitor, victim) {
                    Some(k) => line.text(format!(", {k},")),
                    None => line,
                };
                let line = line
                    .text("betrayed and slew")
                    .person(names, victim, None)
                    .text(", ruler of the")
                    .realm(names, realm);
                let line = method_phrase(line, names, method).text(".");
                motive_phrase(line, names, traitor, motive)
            }
            Happened::ArtifactMade {
                artifact,
                maker,
                at,
            } => {
                let a = &names.people.lore.artifacts[usize::from(artifact)];
                line.person(names, maker, Some(at))
                    .text("made")
                    .link(a.name.clone(), Subject::Artifact(artifact))
                    .text(format!(", a great {}.", a.work.name().to_lowercase()))
            }
            Happened::ArtifactStolen { artifact, from, by } => {
                let a = &names.people.lore.artifacts[usize::from(artifact)];
                line.link(a.name.clone(), Subject::Artifact(artifact))
                    .text("was taken from")
                    .place(names, from)
                    .text("by")
                    .person(names, by, None)
                    .text(".")
            }
            Happened::ArtifactLost { artifact, at } => {
                let a = &names.people.lore.artifacts[usize::from(artifact)];
                let line = line
                    .link(a.name.clone(), Subject::Artifact(artifact))
                    .text("was lost");
                match at {
                    Some(p) => line.text("with the fall of").place(names, p).text("."),
                    None => line.text("."),
                }
            }
            Happened::ArtifactPassed { artifact, old, new } => {
                let a = &names.people.lore.artifacts[usize::from(artifact)];
                line.link(a.name.clone(), Subject::Artifact(artifact))
                    .text("passed from")
                    .person(names, old, None)
                    .text("to their child")
                    .person(names, new, None)
                    .text(".")
            }
            Happened::ArtifactKept { artifact, old, at } => {
                let a = &names.people.lore.artifacts[usize::from(artifact)];
                line.link(a.name.clone(), Subject::Artifact(artifact))
                    .text("was left by")
                    .person(names, old, None)
                    .text("to")
                    .place(names, at)
                    .text(".")
            }
            Happened::ArtifactColony { artifact, act } => {
                let a = &names.people.lore.artifacts[usize::from(artifact)];
                let line = line.link(a.name.clone(), Subject::Artifact(artifact));
                let colony = |line: Line, words: &str| {
                    line.text(words)
                        .link("the colony", Subject::Colony)
                        .text(".")
                };
                match act {
                    ArtifactAct::Arrived(Arrival::Gift) => colony(line, "was given to"),
                    ArtifactAct::Arrived(Arrival::Trade) => colony(line, "was sold to"),
                    ArtifactAct::Arrived(Arrival::Loot) => {
                        colony(line, "was taken from a fallen raider by")
                    }
                    ArtifactAct::Arrived(Arrival::Ruin) => colony(line, "was found in a ruin by"),
                    ArtifactAct::Feat(Feat::Raid) => {
                        colony(line, "grew in fame when a raid was beaten by")
                    }
                    ArtifactAct::Feat(Feat::Beast) => {
                        colony(line, "grew in fame when a megabeast was slain by")
                    }
                    ArtifactAct::Studied(p) => line
                        .text("was studied and named by")
                        .person(names, p, None)
                        .text("."),
                    ArtifactAct::Forged(p) => line
                        .text("was made by")
                        .person(names, p, None)
                        .text("in a strange mood."),
                }
            }
            Happened::BeastWoke { beast } => {
                let b = &names.people.lore.beasts[usize::from(beast)];
                let what = if b.layer == 0 {
                    "took a lair far from any town."
                } else {
                    "was bound in a deep cavern far from any town."
                };
                line.link(b.title(), Subject::Beast(beast)).text(what)
            }
            Happened::BeastFreed { beast } => {
                let b = &names.people.lore.beasts[usize::from(beast)];
                line.link("The colony", Subject::Colony)
                    .text("dug into the cavern of")
                    .link(b.title(), Subject::Beast(beast))
                    .text("and let it out.")
            }
            Happened::CavernBroken { place, beast } => {
                let b = &names.people.lore.beasts[usize::from(beast)];
                line.place(names, place)
                    .text("dug into the cavern of")
                    .link(b.title(), Subject::Beast(beast))
                    .text("and let it out.")
            }
            Happened::BeastSlain { beast } => {
                let b = &names.people.lore.beasts[usize::from(beast)];
                line.link("The colony", Subject::Colony)
                    .text("slew")
                    .link(b.title(), Subject::Beast(beast))
                    .text(".")
            }
            Happened::BeastRavaged {
                beast,
                place,
                fallen,
                named,
            } => {
                let b = &names.people.lore.beasts[usize::from(beast)];
                let line = line
                    .link(b.title(), Subject::Beast(beast))
                    .text("fell on")
                    .place(names, place)
                    .text(format!("and killed {}", plural(fallen, "person", "people")));
                match named {
                    Some(p) => line.text(", among them").person(names, p, None).text("."),
                    None => line.text("."),
                }
            }
            Happened::DugTooDeep {
                place,
                from,
                warren,
                demon,
                first_beast,
            } => {
                let line = line
                    .text("The people of")
                    .place(names, place)
                    .text("of the")
                    .realm(names, from)
                    .text("dug too deep");
                match first_beast {
                    None => line
                        .text("and")
                        .person(names, demon, None)
                        .text("rose from the dark with a brood and made it the seat of the")
                        .realm(names, warren)
                        .text("."),
                    Some(b) => {
                        let mut line = line.text(", and demons came up out of the dark:");
                        for i in 0..DEMONS_RISEN {
                            let beast = b + i;
                            let title = names.people.lore.beasts[usize::from(beast)].name.clone();
                            if i > 0 {
                                line = line.text(if i + 1 == DEMONS_RISEN { "and" } else { "," });
                            }
                            line = line.link(title, Subject::Beast(beast));
                        }
                        line.text(".")
                            .person(names, demon, None)
                            .text("rules it now as the seat of the")
                            .realm(names, warren)
                            .text(".")
                    }
                }
            }
            Happened::HeroSlewDemon { hero, demon } => line
                .person(names, hero, None)
                .text("slew the demon")
                .person(names, demon, None)
                .text("and is remembered as a great hero."),
            Happened::MasterworkMade { maker, kind } => line
                .person(names, maker, None)
                .text(format!("made a masterwork {}.", kind.name())),
            Happened::BookWritten { book, author } => {
                let line = line.link(book_title(names, book), Subject::Book(book));
                match author {
                    Some(a) => line.text("was written by").person(names, a, None).text("."),
                    None => line.text("was written."),
                }
            }
            Happened::BookCopied {
                book,
                original,
                copyist,
            } => {
                let line = line
                    .link(book_title(names, book), Subject::Book(book))
                    .text("was copied from")
                    .link(book_title(names, original), Subject::Book(original));
                match copyist {
                    Some(c) => line.text("by").person(names, c, None).text("."),
                    None => line.text("."),
                }
            }
            Happened::TongueLearned { who, folk } => line
                .person(names, who, None)
                .text(format!("learned the tongue of {}.", folk.name())),
            Happened::BookLost { book, reason } => line
                .link(book_title(names, book), Subject::Book(book))
                .text(reason.words()),
            Happened::PlaceLearned { place, book } => line
                .place(names, place)
                .text("became known from")
                .link(book_title(names, book), Subject::Book(book))
                .text("."),
        }
        .0
    }
}

fn book_title(names: &Names, book: u32) -> String {
    names.people.lore.books[book as usize].title.clone()
}

/// A sentence as one string.
pub fn plain(line: &[Seg]) -> String {
    let mut out = String::new();
    for seg in line {
        let glued = seg.text.starts_with([',', '.', ';', ':']);
        if !out.is_empty() && !glued {
            out.push(' ');
        }
        out.push_str(&seg.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_death_names_the_realm_person_or_beast_that_caused_it() {
        assert_eq!(
            culprit(DeathCause::Battle { by: 2 }),
            Some(Subject::Realm(2))
        );
        assert_eq!(
            culprit(DeathCause::Slain { by: Some(7) }),
            Some(Subject::Person(7))
        );
        assert_eq!(
            culprit(DeathCause::Beast { beast: 3 }),
            Some(Subject::Beast(3))
        );
        assert_eq!(culprit(DeathCause::OldAge), None);
    }

    fn founded(year: i32, first: PersonId) -> Entry {
        Entry {
            year,
            what: Happened::OrderFounded { first },
        }
    }

    fn firsts(history: &History) -> Vec<(i32, PersonId)> {
        history
            .entries()
            .iter()
            .map(|e| match e.what {
                Happened::OrderFounded { first } => (e.year, first),
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn new_records_go_after_old_ones_of_the_same_year() {
        let mut history = History::default();
        for (year, first) in [(1, 10), (2, 20), (3, 30)] {
            history.push(year, founded(year, first).what);
        }
        let moved = history.insert_dated(vec![founded(2, 99), founded(3, 98), founded(4, 97)]);
        assert_eq!(
            firsts(&history),
            [(1, 10), (2, 20), (2, 99), (3, 30), (3, 98), (4, 97)]
        );
        assert_eq!(moved, [0, 1, 3]);
    }
}
