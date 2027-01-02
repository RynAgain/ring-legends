//! Books people write of their own wish (see 04, Books). Now and then a
//! grown citizen wants to tell of their craft, their life, an old home,
//! somebody they lost or a thing they were here for. They write it in
//! their free time, after the player's orders and the librarian's.

use std::collections::{BTreeMap, BTreeSet};

use super::craft::Craft;
use super::monster::{Monster, MonsterBreed};
use super::writing::{WriteKind, WriteOrder, labor_name};
use super::{CitizenId, World, ZoneKind};
use crate::book::{Knowledge, Medium};
use crate::history::Mark;
use crate::ownbook::{Fact, Foe, OwnForm, Tie, Voice, Word, own_form};
use crate::{
    Attribute, BookId, DAY_TICKS, DAYS_PER_YEAR, Event, Facet, Gone, Happened, Home, ItemId,
    Labors, LifeStage, PersonId, Pos, Rng, SettlementId, Sex, YEAR_TICKS,
};

/// Ticks between two looks for a bench.
const LOOK_PERIOD: u64 = 50;
/// How long a wish with no free bench, paper or hour lasts.
const WISH_LASTS: u64 = 10 * DAY_TICKS;
/// The least time between two wishes of one person.
const WISH_REST: u64 = YEAR_TICKS;
/// Ticks of writing before the writer gets up to see what else there is.
const SITTING: u32 = 200;
/// Wishes a year for each citizen and each point of `wish_weight`, in
/// thousandths.
const WISHES_PER_WEIGHT: u64 = 12;
/// A fort of more people than this has no more wishes.
const WISHFUL: u64 = 80;
/// The level from which a craft fills a book.
const MASTER_LEVEL: u8 = 10;
/// For this many years a new book keeps others of its kind away.
const LATELY: i32 = 6;
/// What happened in the fort that is kept to write of.
const MOMENTS: usize = 40;
/// Fallen of one fight that are kept by name.
const FALLEN: usize = 12;
/// A show this good, heard by this many, is worth a book.
const GREAT_SHOW: (u8, u8) = (4, 8);
/// Rooms this wet on this many tiles are a flood.
const FLOOD: (u8, usize) = (2, 6);
const WISH_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;

/// A book somebody wants to write, as it will read.
#[derive(Debug, Clone, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) struct Wish {
    writer: CitizenId,
    title: String,
    words: Vec<Knowledge>,
    medium: Medium,
    /// When they wished for it or last wrote on it.
    since: u64,
    /// The scriptorium whose first order it is.
    bench: Option<Pos>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum Open {
    Raid(SettlementId),
    Beast(u32),
}

/// A thing that happened to the whole fort.
#[derive(Debug, Clone, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
struct Moment {
    tick: u64,
    year: i32,
    facts: Vec<Fact>,
    fallen: Vec<PersonId>,
    /// Who struck at the beast.
    struck: Vec<PersonId>,
    /// While it is not over.
    open: Option<Open>,
}

#[derive(Debug, Clone, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) struct Wishes {
    pub(super) on: bool,
    wish: Option<Wish>,
    /// When the last wish of each person came.
    last: BTreeMap<PersonId, u64>,
    moments: Vec<Moment>,
    /// Partners and friends people lost here: the register parts them.
    lost: BTreeMap<PersonId, Vec<(PersonId, Tie)>>,
    /// Books begun so far.
    count: u32,
}

impl Default for Wishes {
    fn default() -> Wishes {
        Wishes {
            on: true,
            wish: None,
            last: BTreeMap::new(),
            moments: Vec::new(),
            lost: BTreeMap::new(),
            count: 0,
        }
    }
}

impl Wishes {
    /// Nothing for a fort with no wish and nothing to tell.
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        if *self != Wishes::default() {
            h.write(super::fingerprint(self));
        }
    }

    fn push(&mut self, moment: Moment) {
        if self.moments.len() >= MOMENTS {
            self.moments.remove(0);
        }
        self.moments.push(moment);
    }

    fn open(&mut self, what: Open) -> Option<&mut Moment> {
        let mut open = self.moments.iter_mut().rev();
        open.find(|m| m.open == Some(what))
    }
}

/// A moment as somebody lived it.
struct Seen {
    year: i32,
    /// Somebody close to them fell.
    close: bool,
    facts: Vec<Fact>,
}

/// One book somebody could write.
struct Draft {
    /// How much it weighs in their life.
    weight: i32,
    form: OwnForm,
    to: Option<(PersonId, Tie)>,
    facts: Vec<Fact>,
    titles: Vec<String>,
}

fn foe_of(m: &Monster) -> Option<Foe> {
    let name = m.name.split([',', ' ']).next().unwrap_or("");
    match m.breed {
        MonsterBreed::Megabeast(b) => Some(Foe::Great(b)),
        MonsterBreed::Forgotten => Some(Foe::Forgotten(Word::new(name))),
        MonsterBreed::Demon => Some(Foe::Demon(Word::new(name))),
        _ => None,
    }
}

// What happens to the fort.
impl World {
    fn moment(&self, fact: Fact, open: Option<Open>) -> Moment {
        Moment {
            tick: self.tick,
            year: self.people.year,
            facts: vec![fact],
            fallen: Vec::new(),
            struck: Vec::new(),
            open,
        }
    }

    pub(super) fn saw_raid(&mut self, from: SettlementId, count: u16, siege: bool) {
        let year = self.people.year;
        let fact = Fact::Raid {
            from,
            year,
            count,
            siege,
        };
        let moment = self.moment(fact, Some(Open::Raid(from)));
        self.wishes.push(moment);
    }

    pub(super) fn saw_raid_end(&mut self, from: SettlementId, survivors: u16, loot: bool) {
        if let Some(m) = self.wishes.open(Open::Raid(from)) {
            m.open = None;
            if let Some(&Fact::Raid { count, .. }) = m.facts.first() {
                m.facts.push(Fact::RaidOver {
                    from,
                    count,
                    survivors,
                    loot,
                });
            }
        }
    }

    pub(super) fn saw_monster(&mut self, m: &Monster) {
        let Some(foe) = foe_of(m) else {
            return;
        };
        let fact = Fact::Beast {
            foe,
            year: self.people.year,
            struck: false,
        };
        let moment = self.moment(fact, Some(Open::Beast(m.id)));
        self.wishes.push(moment);
    }

    pub(super) fn saw_strike(&mut self, by: CitizenId, monster: u32) {
        let person = self.citizens.get(by).and_then(|c| c.person);
        let moment = self.wishes.open(Open::Beast(monster));
        if let (Some(person), Some(m)) = (person, moment)
            && !m.struck.contains(&person)
        {
            m.struck.push(person);
        }
    }

    pub(super) fn saw_monster_fall(&mut self, m: &Monster) {
        if let Some(foe) = foe_of(m)
            && let Some(moment) = self.wishes.open(Open::Beast(m.id))
        {
            moment.open = None;
            moment.facts.push(Fact::BeastDead { foe, with: None });
        }
    }

    pub(super) fn saw_show(&mut self, who: PersonId, form: u16, audience: u8, score: u8) {
        if score >= GREAT_SHOW.0 && audience >= GREAT_SHOW.1 {
            let fact = Fact::Show {
                year: self.people.year,
                who,
                form,
                audience,
                mine: false,
            };
            let moment = self.moment(fact, None);
            self.wishes.push(moment);
        }
    }

    /// Before the register forgets who was close to `person`.
    pub(super) fn saw_death(&mut self, person: PersonId, slain: bool) {
        let partner = self.people.get(person).partner;
        let friends = self.citizens.iter().filter_map(|(_, c)| {
            let near = c.bonds.friends().any(|f| f == person);
            c.person.filter(|_| near)
        });
        let friends = friends.filter(|&f| !self.people.direct_kin(f, person));
        let close = friends.map(|f| (f, Tie::Friend));
        let close = close.chain(partner.map(|p| (p, Tie::Partner)));
        for (who, tie) in close.collect::<Vec<_>>() {
            self.wishes.lost.entry(who).or_default().push((person, tie));
        }
        self.wishes.lost.remove(&person);
        self.wishes.last.remove(&person);
        if slain {
            for m in &mut self.wishes.moments {
                if m.open.is_some() && m.fallen.len() < FALLEN {
                    m.fallen.push(person);
                }
            }
        }
    }

    /// Water standing in the rooms, once a year at most.
    fn look_for_flood(&mut self) {
        let now = self.tick;
        let recent = self.wishes.moments.iter().any(|m| {
            matches!(m.facts.first(), Some(Fact::Flood { .. })) && m.tick + YEAR_TICKS > now
        });
        if recent || self.fluid.depth.is_empty() {
            return;
        }
        let room = |kind| {
            !matches!(
                kind,
                ZoneKind::Pasture | ZoneKind::Tomb | ZoneKind::BurialPit | ZoneKind::ArcheryRange
            )
        };
        let mut wet = BTreeSet::new();
        for (_, zone) in self.zones().iter().filter(|(_, z)| room(z.kind)) {
            let (min, max) = (zone.area.min(), zone.area.max());
            for z in min.z..=max.z {
                for y in min.y..=max.y {
                    let row = (min.x..=max.x).map(|x| Pos::new(x, y, z));
                    wet.extend(row.filter(|&p| self.water_depth(p) >= FLOOD.0));
                }
            }
        }
        if wet.len() >= FLOOD.1 {
            let year = self.people.year;
            let moment = self.moment(Fact::Flood { year }, None);
            self.wishes.push(moment);
        }
    }
}

// The wish and its bench.
impl World {
    /// Whether people write books of their own wish.
    pub fn own_books(&self) -> bool {
        self.wishes.on
    }

    /// Who writes a book of their own wish, or waits to, and its title.
    pub fn open_wish(&self) -> Option<(CitizenId, &str)> {
        let wish = self.wishes.wish.as_ref()?;
        Some((wish.writer, &wish.title))
    }

    pub(super) fn set_own_books(&mut self, on: bool) {
        self.wishes.on = on;
        if !on {
            self.end_wish();
        }
    }

    /// One look a day at who wants to write, and at what there is to tell.
    pub(super) fn wishes_day(&mut self) {
        self.look_for_flood();
        let gone = |w: &World, o| match o {
            Open::Beast(id) => !w.monsters.list.iter().any(|m| m.id == id),
            Open::Raid(from) => !w.bands.iter().any(|b| b.from == from),
        };
        for i in 0..self.wishes.moments.len() {
            if self.wishes.moments[i].open.is_some_and(|o| gone(self, o)) {
                self.wishes.moments[i].open = None;
            }
        }
        if !self.wishes.on || self.wishes.wish.is_some() {
            return;
        }
        let people = self.citizens.iter().count() as u64;
        let once = 1000 * DAYS_PER_YEAR * people.max(WISHFUL) / WISHFUL;
        let mut wishing = None;
        for (cid, _) in self.citizens.iter() {
            let weight = self.wish_weight(cid);
            let mut rng = Rng::mixed(self.tick ^ u64::from(cid.index()) << 32 ^ WISH_SALT);
            if weight > 0 && rng.next_u64() % once < weight * WISHES_PER_WEIGHT {
                wishing = Some(cid);
                break;
            }
        }
        if let Some(cid) = wishing {
            self.start_wish(cid);
        }
    }

    /// How much a citizen leans to writing; 0 for who may not. More for
    /// the skilled, the old, the thoughtful and who lived through much.
    fn wish_weight(&self, cid: CitizenId) -> u64 {
        let c = self.citizens.get(cid).expect("live");
        let Some(person) = c.person.filter(|_| self.may_wish(cid)) else {
            return 0;
        };
        let rested = self.wishes.last.get(&person);
        if rested.is_some_and(|&t| t + WISH_REST > self.tick) {
            return 0;
        }
        let best = c.skills.best(1).first().map_or(0, |b| b.1);
        let mind = [Attribute::Wits, Attribute::Focus].map(|a| c.mind.attribute(a));
        let thought = mind.iter().sum::<i32>() / 2 + c.mind.facet(Facet::Curiosity);
        let old = self.stage_of(cid) == LifeStage::Elder;
        let lost = self.wishes.lost.get(&person).map_or(0, Vec::len);
        let saw = self.wishes.moments.iter().filter(|m| m.tick >= c.joined);
        1 + u64::from(best / 5)
            + (thought - 16).clamp(0, 12) as u64 / 4
            + 3 * u64::from(old)
            + (lost + saw.count()).min(6) as u64 / 2
    }

    /// Whether `cid` is grown and their profile lets them write.
    fn may_wish(&self, cid: CitizenId) -> bool {
        self.stage_of(cid) >= LifeStage::Adult && self.allowed_labors(cid).contains(Labors::WRITING)
    }

    /// Lets `cid` wish to write what weighs most on them. Nobody with
    /// nothing to tell wishes.
    pub fn start_wish(&mut self, cid: CitizenId) -> bool {
        let count = self.wishes.count;
        let Some((title, words, medium)) = self.own_book(cid, count) else {
            return false;
        };
        let person = self.citizens.get(cid).and_then(|c| c.person);
        let since = self.tick;
        self.wishes.last.extend(person.map(|p| (p, since)));
        self.wishes.count += 1;
        self.wishes.wish = Some(Wish {
            writer: cid,
            title,
            words,
            medium,
            since,
            bench: None,
        });
        true
    }

    /// The title and words of the book `cid` wishes to write.
    pub(super) fn wish_of(&self, cid: CitizenId) -> Option<(String, Vec<Knowledge>)> {
        let wish = self.wishes.wish.as_ref().filter(|w| w.writer == cid)?;
        Some((wish.title.clone(), wish.words.clone()))
    }

    /// Whether the first order at `at` is a wish.
    pub(super) fn is_wish_bench(&self, at: Pos) -> bool {
        self.wishes
            .wish
            .as_ref()
            .is_some_and(|w| w.bench == Some(at))
    }

    /// Takes the wish off its bench; they still have it.
    pub(super) fn withdraw_wish(&mut self) {
        let wish = self.wishes.wish.as_mut();
        if let Some(at) = wish.and_then(|w| w.bench.take()) {
            self.take_first_order(at);
        }
    }

    fn end_wish(&mut self) {
        self.withdraw_wish();
        self.wishes.wish = None;
    }

    /// The player ended what was written at `at`.
    pub(super) fn wish_cleared(&mut self, at: Pos) {
        if self.is_wish_bench(at) {
            self.wishes.wish = None;
        }
    }

    /// The book is there.
    pub(super) fn wish_written(&mut self, cid: CitizenId, item: Option<ItemId>, at: Pos) {
        self.wishes.wish = None;
        if let Some(book) = item.and_then(|i| self.items.get(i)?.book) {
            self.events.push(Event::OwnBookWritten {
                citizen: cid,
                book,
                at,
            });
        }
    }

    /// Sends who wishes to write to a free bench when they have nothing
    /// else to do, and away from it for anything that comes before.
    pub(super) fn run_wishes(&mut self) {
        let Some(wish) = &self.wishes.wish else {
            return;
        };
        let (cid, medium, since, bench) = (wish.writer, wish.medium, wish.since, wish.bench);
        let Some(writing) = self.citizens.get(cid).map(|c| c.craft.is_some()) else {
            self.end_wish();
            return;
        };
        let writing = writing && self.is_scribe(cid) && bench.is_some();
        if self.tick >= since + WISH_LASTS || !self.may_wish(cid) {
            self.end_wish();
            return;
        }
        if let Some(at) = bench {
            let first = self.workshops.get(&at).and_then(|w| w.writes.first());
            if !first.is_some_and(|o| matches!(o.kind, WriteKind::Own(_))) {
                self.wishes.wish.as_mut().expect("open").bench = None;
                return;
            }
            let begun = self.workshops[&at].write_progress > 0;
            if self.player_waits() || !writing && !begun {
                self.withdraw_wish();
                return;
            }
        }
        if writing {
            if self.undisturbed(cid) {
                self.wishes.wish.as_mut().expect("open").since = self.tick;
            } else {
                self.drop_craft(cid);
            }
            return;
        }
        if !self.free_hand(cid) {
            return;
        }
        let at = match bench {
            Some(at) => at,
            None => {
                if !self.tick.is_multiple_of(LOOK_PERIOD)
                    || self.player_waits()
                    || self.librarian.order.is_some()
                {
                    return;
                }
                let Some(at) = self.spare_benches().and_then(|b| b.for_medium(medium)) else {
                    return;
                };
                at
            }
        };
        self.sit_down(cid, at, medium);
    }

    fn sit_down(&mut self, cid: CitizenId, at: Pos, medium: Medium) {
        let free = self.workshops.get(&at).is_some_and(|w| w.admits(cid));
        let person = self.citizens.get(cid).and_then(|c| c.person);
        let (true, Some(person)) = (free, person) else {
            return;
        };
        let spot = BTreeSet::from([at]);
        if self.walk_to_place(cid, &spot, &mut BTreeMap::new()) != Some(at) {
            return;
        }
        let shop = self.workshops.get_mut(&at).expect("free");
        shop.worker = Some(cid);
        let wish = self.wishes.wish.as_mut().expect("open");
        if wish.bench != Some(at) {
            wish.bench = Some(at);
            let kind = WriteKind::Own(person);
            shop.writes.insert(0, WriteOrder { kind, medium });
            self.rooms_version += 1;
        }
        self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
            shop: at,
            fetch: None,
            barrel: None,
            writing: true,
        });
    }

    /// Whether a writer has sat long enough and looks up.
    pub(super) fn sitting_over(&self, at: Pos) -> bool {
        self.is_wish_bench(at)
            && (self.workshops.get(&at)).is_some_and(|w| w.write_progress.is_multiple_of(SITTING))
    }
}

// What they write.
impl World {
    /// What `other` was to `person`, kin before friends.
    pub(super) fn tie(&self, person: PersonId, other: PersonId) -> Option<Tie> {
        let (me, them) = (self.people.get(person), self.people.get(other));
        let mine = |p: Option<PersonId>| p == Some(person);
        let shared = |a: Option<PersonId>, b: Option<PersonId>| a.is_some() && a == b;
        if me.partner == Some(other) {
            Some(Tie::Partner)
        } else if mine(them.mother) || mine(them.father) {
            Some(Tie::Child)
        } else if me.mother == Some(other) || me.father == Some(other) {
            Some(Tie::Parent)
        } else if shared(me.mother, them.mother) || shared(me.father, them.father) {
            Some(Tie::Sibling)
        } else {
            self.lost_tie(person, other)
        }
    }

    /// What `dead`, who died here, was to `person` by choice: a partner or
    /// a friend. The register parts them at a death.
    pub(super) fn lost_tie(&self, person: PersonId, dead: PersonId) -> Option<Tie> {
        let lost = self.wishes.lost.get(&person).into_iter().flatten();
        let ties = lost.filter(|l| l.0 == dead).map(|l| l.1);
        ties.min_by_key(|&t| t as u8)
    }

    /// The dead whose end `person` knows of: who died in the fort after
    /// they came, or in the town they lived in then.
    fn known_dead(&self, person: PersonId, came: i32) -> Vec<(PersonId, Tie)> {
        let me = self.people.get(person);
        let mut out: Vec<(PersonId, Tie)> = Vec::new();
        let parents = [me.mother, me.father].into_iter().flatten();
        let mut near: Vec<PersonId> = self.people.children(person).chain(parents).collect();
        if let Some(mother) = me.mother {
            near.extend(self.people.children(mother).filter(|&p| p != person));
        }
        let lost = self.wishes.lost.get(&person).into_iter().flatten();
        near.extend(lost.map(|l| l.0));
        for other in near {
            let p = self.people.get(other);
            let Some((year, how)) = p.gone else {
                continue;
            };
            let untold = p.cause.is_none() && how == Gone::Died;
            let here = p.home == Home::Colony && year >= came;
            let there = year <= came && self.home_in(person, year) == Some(p.home);
            let old_enough = year - me.born >= me.folk.adult_age() / 3;
            if (here || there)
                && old_enough
                && !untold
                && !out.iter().any(|o| o.0 == other)
                && let Some(tie) = self.tie(person, other)
            {
                out.push((other, tie));
            }
        }
        out
    }

    /// Where `person` lived in `year`; before their first move, the home
    /// they moved from.
    fn home_in(&self, person: PersonId, year: i32) -> Option<Home> {
        let mut home = None;
        for t in self.people.history.traces_of(person) {
            if let Mark::Moved { from, to } = t.what {
                if home.is_none() {
                    home = Some(from);
                }
                if t.year < year {
                    home = Some(to);
                }
            }
        }
        home.or(Some(self.people.get(person).home))
    }

    fn lost_fact(&self, who: PersonId, tie: Tie) -> Option<Fact> {
        let p = self.people.get(who);
        let year = p.gone?.0;
        Some(Fact::Lost {
            who,
            tie,
            year,
            age: p.age(year),
            cause: p.cause,
        })
    }

    /// The moments of the fort `cid` was here and grown for, and how each
    /// reads in their own book, the newest first.
    fn lived_through(&self, cid: CitizenId, person: PersonId) -> Vec<Seen> {
        let me = self.people.get(person);
        let joined = self.citizens.get(cid).map_or(0, |c| c.joined);
        let saw = |m: &&Moment| {
            m.open.is_none() && m.tick >= joined && m.year - me.born >= me.folk.adult_age()
        };
        let mut out = Vec::new();
        for m in self.wishes.moments.iter().rev().filter(saw) {
            let mut facts = m.facts.clone();
            let mut mates = m.struck.iter().filter(|&&p| p != person);
            let mate = mates.find(|&&p| self.people.get(p).alive());
            for fact in &mut facts {
                match fact {
                    Fact::Beast { struck, .. } => *struck = m.struck.contains(&person),
                    Fact::BeastDead { with, .. } => *with = mate.copied(),
                    Fact::Show { who, mine, .. } => *mine = *who == person,
                    _ => {}
                }
            }
            let fight = matches!(facts[0], Fact::Raid { .. } | Fact::Beast { .. });
            let mut fell: Vec<Fact> = (m.fallen.iter())
                .map(|&who| Fact::Fell {
                    who,
                    tie: self.tie(person, who),
                })
                .collect();
            fell.sort_by_key(|f| matches!(f, Fact::Fell { tie: None, .. }));
            fell.truncate(3);
            if fight && fell.is_empty() {
                fell.push(Fact::NoneFell);
            }
            facts.splice(1..1, fell);
            out.push(Seen {
                year: m.year,
                close: m.fallen.iter().any(|&f| self.tie(person, f).is_some()),
                facts,
            });
        }
        if let Some(founded @ Fact::Founded { year, .. }) = self.founding(joined) {
            out.push(Seen {
                year,
                close: false,
                facts: vec![founded],
            });
        }
        out
    }

    /// The founding, for who was there.
    fn founding(&self, joined: u64) -> Option<Fact> {
        let mut entries = self.people.history.entries().iter();
        let found = (joined < DAY_TICKS).then(|| {
            entries.find_map(|e| match e.what {
                Happened::ColonyFounded { people, .. } => Some(Fact::Founded {
                    year: e.year,
                    people,
                }),
                _ => None,
            })
        });
        found.flatten()
    }

    /// How many books of `form` were written here of late, at most 4.
    fn lately(&self, form: OwnForm) -> i32 {
        let books = self.people.lore.books.iter().filter(|b| {
            let Some(Knowledge::Own(Fact::Opens { form: f, year, .. })) = b.contents.first() else {
                return false;
            };
            *f == form && b.copy_of.is_none() && year + LATELY > self.people.year
        });
        books.take(4).count() as i32
    }

    /// The book that weighs most on `cid`, `count` books after the first.
    fn own_book(&self, cid: CitizenId, count: u32) -> Option<(String, Vec<Knowledge>, Medium)> {
        if self.world_map.settlements.is_empty() {
            return None;
        }
        let c = self.citizens.get(cid)?;
        let person = c.person?;
        let me = self.people.get(person);
        let mut rng = Rng::mixed(self.tick ^ u64::from(person) << 24 ^ WISH_SALT);
        let mut drafts = self.drafts(cid, person);
        for d in &mut drafts {
            d.weight += (rng.next_u64() % 12) as i32 - 4 * self.lately(d.form);
        }
        drafts.sort_by_key(|d| std::cmp::Reverse(d.weight));
        let books = &self.people.lore.books;
        let taken: BTreeSet<&str> = books.iter().map(|b| b.title.as_str()).collect();
        let (draft, title) = drafts.into_iter().find_map(|d| {
            let from = rng.next_u64() as usize;
            let n = d.titles.len();
            let mut titles = (0..n).map(|i| &d.titles[(from + i) % n]);
            let title = titles.find(|t| !taken.contains(t.as_str()))?.clone();
            Some((d, title))
        })?;
        let fort = Word::new(self.fort_name());
        let year = self.people.year;
        let mut words = vec![Knowledge::Own(Fact::Opens {
            form: draft.form,
            voice: self.voice(cid),
            roll: (rng.next_u64() as u32) << 8 | count & 0xff,
            year,
            age: me.age(year),
            fort,
            to: draft.to,
        })];
        words.extend(draft.facts.iter().map(|&f| Knowledge::Own(f)));
        words.push(Knowledge::Own(Fact::Closes));
        // What a book of lore or of hymns holds, so it teaches as they do.
        for fact in &draft.facts {
            match *fact {
                Fact::Skill { labor, .. } if draft.form == OwnForm::Craft => {
                    words.push(Knowledge::Lore(labor));
                }
                Fact::Hymn { god } => words.push(Knowledge::Belief(god)),
                _ => {}
            }
        }
        let medium = match draft.form {
            OwnForm::Letter | OwnForm::Verses => Medium::Scroll,
            _ => Medium::Codex,
        };
        Some((title, words, medium))
    }

    fn voice(&self, cid: CitizenId) -> Voice {
        let mind = &self.citizens.get(cid).expect("live").mind;
        let facet = |f| mind.facet(f) - 10;
        [
            (facet(Facet::Sociability), Voice::Warm),
            (facet(Facet::Temper), Voice::Fierce),
            (facet(Facet::Courage), Voice::Proud),
            (-facet(Facet::Courage), Voice::Wary),
            (facet(Facet::Curiosity), Voice::Curious),
            (facet(Facet::Diligence), Voice::Stern),
        ]
        .into_iter()
        .filter(|v| v.0 >= 3)
        .max_by_key(|v| v.0)
        .map_or(Voice::Plain, |v| v.1)
    }

    /// Everything they could write, each once in their life.
    fn drafts(&self, cid: CitizenId, person: PersonId) -> Vec<Draft> {
        let me = self.people.get(person);
        let lore = &self.people.lore;
        let mine: Vec<&crate::Book> = (lore.books.iter())
            .filter(|b| b.author == Some(person) && b.copy_of.is_none() && own_form(b).is_some())
            .collect();
        let wrote = |fact: &Fact| {
            let fact = Knowledge::Own(*fact);
            mine.iter().any(|b| b.contents.get(1) == Some(&fact))
        };
        let last = |form| {
            let of = mine.iter().filter(|b| own_form(b) == Some(form));
            of.filter_map(|b| match b.contents.first() {
                Some(Knowledge::Own(Fact::Opens { year, .. })) => Some(*year),
                _ => None,
            })
            .max()
        };
        let now = self.people.year;
        let ago = |form, years| last(form).is_none_or(|y| now - y >= years);
        let traces = self.people.history.traces_of(person);
        let came = traces.filter(|t| {
            matches!(
                t.what,
                Mark::Moved {
                    to: Home::Colony,
                    ..
                }
            )
        });
        let came = came.last().map_or(me.born, |t| t.year);
        let dead = self.known_dead(person, came);
        let saw = self.lived_through(cid, person);
        let mut out = self.craft_draft(cid, person);
        if ago(OwnForm::Memoir, 15) {
            out.extend(self.memoir_draft(cid, person, came, &dead, &saw));
        }
        out.extend(saw.iter().map(|seen| self.account_draft(person, seen)));
        if ago(OwnForm::Verses, 4) {
            out.extend(self.verses_draft(cid, person, &dead));
        }
        out.extend(self.old_home_draft(person, &dead));
        for &(who, tie) in &dead {
            out.extend(self.letter_draft(cid, person, (who, tie), &dead, &saw));
        }
        out.retain(|d| !wrote(&d.facts[0]));
        out
    }

    fn town(&self, at: SettlementId) -> &str {
        &self.world_map.settlements[usize::from(at)].name
    }

    fn fort_or(&self) -> String {
        match self.fort_name() {
            "" => "the Fort".to_string(),
            name => name.to_string(),
        }
    }

    fn craft_draft(&self, cid: CitizenId, person: PersonId) -> Vec<Draft> {
        let c = self.citizens.get(cid).expect("live");
        let Some(&(labor, level)) = c.skills.best(1).first() else {
            return Vec::new();
        };
        if level < MASTER_LEVEL {
            return Vec::new();
        }
        let slot = crate::skills::labor_index(labor) as u8;
        let others = self.citizens.iter().filter(|(id, _)| *id != cid);
        let best = others.map(|(_, o)| o.skills.level(labor)).max() < Some(level);
        let mut facts = vec![Fact::Skill {
            labor: slot,
            level,
            best,
        }];
        let tips = crate::ownwords::tips(slot).len() as u64;
        let mut rng = Rng::mixed(u64::from(person) << 8 ^ u64::from(slot) ^ WISH_SALT);
        let mut left: Vec<u8> = (0..tips as u8).collect();
        for _ in 0..(1 + level / 5).min(left.len() as u8) {
            let which = left.swap_remove((rng.next_u64() % left.len() as u64) as usize);
            facts.push(Fact::Tip { labor: slot, which });
        }
        let made = self.people.history.entries().iter();
        let made: Vec<_> = made
            .filter_map(|e| match e.what {
                Happened::MasterworkMade { maker, kind } if maker == person => Some((e.year, kind)),
                _ => None,
            })
            .collect();
        if [Labors::CRAFTING, Labors::SMITHING].contains(&labor)
            && let Some(&(year, kind)) = made.last()
        {
            let count = made.len() as u16;
            facts.push(Fact::Masterworks { count, year, kind });
        }
        // A craft that has such a book already needs another less.
        let has = |b: &&crate::Book| {
            b.copy_of.is_none()
                && own_form(b) == Some(OwnForm::Craft)
                && b.contents.contains(&Knowledge::Lore(slot))
        };
        let others = self.people.lore.books.iter().filter(has).count().min(3);
        let (trade, me) = (labor_name(labor), self.people.get(person));
        let (name, fort) = (me.name(), self.fort_or());
        vec![Draft {
            weight: i32::from(level - MASTER_LEVEL) * 2
                + 12
                + 8 * i32::from(best)
                + 4 * made.len().min(3) as i32
                - 6 * others as i32,
            form: OwnForm::Craft,
            to: None,
            facts,
            titles: vec![
                format!("{trade}, by {name}"),
                format!("What I Know of {trade}, by {}", me.given),
                format!("{trade} at {fort}"),
                format!("The {trade} Book of {name}"),
                format!("{}'s {trade}", me.given),
                format!("{trade}: a Book from {fort}"),
            ],
        }]
    }

    fn memoir_draft(
        &self,
        cid: CitizenId,
        person: PersonId,
        came: i32,
        dead: &[(PersonId, Tie)],
        saw: &[Seen],
    ) -> Option<Draft> {
        let c = self.citizens.get(cid)?;
        let me = self.people.get(person);
        let history = &self.people.history;
        let mut dated: Vec<(i32, u8, Fact)> = Vec::new();
        let mut home = None;
        let mut moves = Vec::new();
        for t in history.traces_of(person) {
            match t.what {
                Mark::Moved {
                    from,
                    to: Home::Colony,
                } => {
                    home = home.or(Some(from));
                    let first = c.joined < DAY_TICKS;
                    let year = t.year;
                    moves.push((year, 1, Fact::Came { year, from, first }));
                }
                Mark::Moved { from, to } => {
                    home = home.or(Some(from));
                    let year = t.year;
                    moves.push((year, 1, Fact::Moved { year, from, to }));
                }
                Mark::Fought {
                    attacker,
                    defender,
                    attacked,
                    won,
                    led,
                    ..
                } => dated.push((
                    t.year,
                    2,
                    Fact::Battle {
                        year: t.year,
                        attacker,
                        defender,
                        attacked,
                        won,
                        led,
                    },
                )),
            }
        }
        let fought = dated.len();
        dated.drain(..fought.saturating_sub(2));
        dated.extend(moves.drain(moves.len().saturating_sub(4)..));
        let at = home.unwrap_or(me.home);
        let born = Fact::Born {
            year: me.born,
            at,
            mother: me.mother,
            father: me.father,
        };
        let children: Vec<PersonId> = self.people.children(person).collect();
        for &who in children.iter().take(if children.len() > 4 { 2 } else { 4 }) {
            let year = self.people.get(who).born;
            dated.push((year, 4, Fact::Child { who, year }));
        }
        if let Some(who) = me.partner {
            // Nobody wrote down when: before the children, or else late.
            let year = children
                .first()
                .map_or(self.people.year, |&k| self.people.get(k).born);
            dated.push((year, 3, Fact::Married { who }));
        }
        if children.len() > 4 {
            let year = children.iter().map(|&k| self.people.get(k).born).max();
            let n = children.len() as u16;
            dated.push((year.unwrap_or(0), 5, Fact::Children(n)));
        }
        let mut lost: Vec<(u8, Fact)> = (dead.iter())
            .filter_map(|&(who, tie)| Some((tie as u8, self.lost_fact(who, tie)?)))
            .collect();
        lost.sort_by_key(|l| l.0);
        for (_, fact) in lost.iter().take(4) {
            if let Fact::Lost { year, .. } = *fact {
                dated.push((year, 6, *fact));
            }
        }
        let mut big: Vec<(i32, i32, Fact)> = (saw.iter())
            .map(|seen| (self.moment_weight(seen), seen.year, seen.facts[0]))
            .filter(|(_, _, f)| !matches!(f, Fact::Founded { .. }))
            .collect();
        big.sort_by_key(|b| std::cmp::Reverse(b.0));
        dated.extend(big.iter().take(2).map(|&(_, year, f)| (year, 7, f)));
        dated.sort_by_key(|d| (d.0, d.1));
        let mut facts = vec![born];
        facts.extend(dated.iter().map(|d| d.2));
        let friends = c.bonds.friends().filter(|&f| self.people.get(f).alive());
        let friend = friends.max_by_key(|&f| c.bonds.score(f));
        facts.extend(friend.map(|who| Fact::Friend { who }));
        if let Some(&(labor, level)) = c.skills.best(1).first().filter(|b| b.1 >= 5) {
            facts.push(Fact::Skill {
                labor: crate::skills::labor_index(labor) as u8,
                level,
                best: false,
            });
        }
        facts.extend(c.faith.deity.map(|god| Fact::Faith { god }));
        if facts.len() < 5 {
            return None;
        }
        let old = self.stage_of(cid) == LifeStage::Elder;
        let (name, fort) = (me.name(), self.fort_or());
        let own = if me.sex == Sex::Male {
            "Himself"
        } else {
            "Herself"
        };
        let mut titles = vec![
            format!("The Life of {name}"),
            format!("{name}, by {own}"),
            format!("{} Years, by {name}", me.age(self.people.year)),
            format!("My Years at {fort}, by {name}"),
            format!("I, {name}"),
        ];
        if let Home::Town(t) = at {
            titles.push(format!("From {} to {fort}, by {}", self.town(t), me.given));
            titles.push(format!("{} of {}", me.given, self.town(t)));
        }
        Some(Draft {
            weight: 6
                + facts.len() as i32 / 2
                + 12 * i32::from(old)
                + 2 * lost.len().min(4) as i32
                + (self.people.year - came).clamp(0, 10) / 2,
            form: OwnForm::Memoir,
            to: None,
            facts,
            titles,
        })
    }

    fn moment_weight(&self, seen: &Seen) -> i32 {
        let base = match seen.facts[0] {
            Fact::Raid { siege: true, .. } => 24,
            Fact::Raid { .. } => 14,
            Fact::Beast { struck: true, .. } => 38,
            Fact::Beast { .. } => 22,
            Fact::Flood { .. } => 18,
            Fact::Show { mine: true, .. } => 24,
            Fact::Show { .. } => 12,
            _ => 14,
        };
        base + 10 * i32::from(seen.close) - 2 * (self.people.year - seen.year).clamp(0, 8)
    }

    fn account_draft(&self, person: PersonId, seen: &Seen) -> Draft {
        let facts = &seen.facts;
        let fort = self.fort_or();
        let given = &self.people.get(person).given;
        let titles = match facts[0] {
            Fact::Raid {
                from, year, siege, ..
            } => {
                let town = self.town(from);
                let what = if siege { "Siege" } else { "Raid" };
                vec![
                    format!("The {what} of Year {year}"),
                    format!("When {town} Came to {fort}"),
                    format!("{town} at the Gate, {year}"),
                    format!("The {what} by {town}, as {given} Saw It"),
                ]
            }
            Fact::Beast { foe, year, .. } => {
                let beasts = &self.people.lore.beasts;
                let name = match &foe {
                    Foe::Great(b) => beasts[usize::from(*b)].name.as_str(),
                    Foe::Forgotten(w) | Foe::Demon(w) => w.get(),
                };
                let mut titles = vec![
                    format!("{name} at {fort}"),
                    format!("The Coming of {name}, {year}"),
                    format!("{name}, as {given} Saw It"),
                ];
                if facts.iter().any(|f| matches!(f, Fact::BeastDead { .. })) {
                    titles.push(format!("The Fall of {name}"));
                }
                titles
            }
            Fact::Flood { year } => vec![
                format!("The Flood of Year {year}"),
                format!("Water in {fort}, {year}"),
                format!("The Year the Water Came, by {given}"),
            ],
            Fact::Show { year, who, .. } => {
                let who = &self.people.get(who).given;
                vec![
                    format!("The Great Feast of Year {year}"),
                    format!("The Night of {who}, {year}"),
                    format!("A Night at {fort}, {year}"),
                ]
            }
            _ => {
                let year = seen.year;
                vec![
                    format!("The Founding of {fort}"),
                    format!("The First Day, {year}"),
                    format!("How {fort} Began, by {given}"),
                    format!("Year {year}, by {given}"),
                ]
            }
        };
        Draft {
            weight: self.moment_weight(seen),
            form: OwnForm::Account,
            to: None,
            facts: facts.clone(),
            titles,
        }
    }

    fn verses_draft(
        &self,
        cid: CitizenId,
        person: PersonId,
        dead: &[(PersonId, Tie)],
    ) -> Vec<Draft> {
        let c = self.citizens.get(cid).expect("live");
        let given = &self.people.get(person).given;
        let fort = self.fort_or();
        let mut parts: Vec<(Fact, Vec<String>)> = Vec::new();
        if let Some(god) = c.faith.deity
            && let Some(known) = self.people.pantheon.get(usize::from(god))
        {
            let name = &known.name;
            let titles = vec![
                format!("Hymns to {name}"),
                format!("{name}, Hear {given}"),
                format!("Songs for {name}, by {given}"),
                format!("{given}'s Hymns to {name}"),
            ];
            parts.push((Fact::Hymn { god }, titles));
        }
        if let Some(&(who, _)) = dead.last() {
            let who_name = &self.people.get(who).given;
            let titles = vec![
                format!("Songs for {who_name}"),
                format!("{who_name}, by {given}"),
                format!("Verses after {who_name}"),
            ];
            parts.push((Fact::LostVerse { who }, titles));
        }
        if let Some((at, _, _)) = self.longest_home(person) {
            let titles = vec![
                format!("Songs of {}", self.town(at)),
                format!("{} in Verse, by {given}", self.town(at)),
            ];
            parts.push((Fact::HomeVerse { at }, titles));
        }
        let trade = c.skills.best(1).first().copied().filter(|b| b.1 >= 5);
        if let Some((labor, _)) = trade {
            let titles = vec![format!("{} Songs, by {given}", labor_name(labor))];
            let labor = crate::skills::labor_index(labor) as u8;
            parts.push((Fact::CraftVerse { labor }, titles));
        }
        let titles = vec![
            format!("Songs of {fort}"),
            format!("{fort} at Night, by {given}"),
            format!("Verses of {given}"),
        ];
        parts.push((Fact::FortVerse, titles));
        if parts.len() < 3 {
            return Vec::new();
        }
        let first = (u64::from(person) % parts.len() as u64) as usize;
        let first = if matches!(parts[0].0, Fact::Hymn { .. }) && !person.is_multiple_of(3) {
            0
        } else {
            first
        };
        let (fact, titles) = parts.remove(first);
        let mut facts = vec![fact];
        facts.extend(parts.iter().take(3).map(|p| p.0));
        let presence = c.mind.attribute(Attribute::Presence);
        vec![Draft {
            weight: 8 + presence + c.mind.facet(Facet::Curiosity) / 2,
            form: OwnForm::Verses,
            to: None,
            facts,
            titles,
        }]
    }

    /// The town `person` lived in longest and well enough to remember,
    /// for how many years, and when they left it.
    fn longest_home(&self, person: PersonId) -> Option<(SettlementId, i32, i32)> {
        let me = self.people.get(person);
        let mut best: Option<(SettlementId, i32, i32)> = None;
        let mut since = me.born;
        for t in self.people.history.traces_of(person) {
            let Mark::Moved { from, .. } = t.what else {
                continue;
            };
            if let Home::Town(at) = from {
                let years = t.year - since;
                let remembers = t.year - me.born >= 6 && years >= 5;
                if remembers && best.is_none_or(|b| b.1 < years) {
                    best = Some((at, years, t.year));
                }
            }
            since = t.year;
        }
        best
    }

    fn old_home_draft(&self, person: PersonId, dead: &[(PersonId, Tie)]) -> Option<Draft> {
        let (at, years, left) = self.longest_home(person)?;
        let me = self.people.get(person);
        let town = &self.world_map.settlements[usize::from(at)];
        let mut facts = vec![
            Fact::Place {
                at,
                kind: town.kind,
                realm: town.faction,
            },
            Fact::Stayed { at, years, left },
        ];
        let mut kin: Vec<PersonId> = [me.mother, me.father].into_iter().flatten().collect();
        if let Some(mother) = me.mother {
            kin.extend(self.people.children(mother).filter(|&p| p != person));
        }
        let there = kin.iter().filter(|&&k| {
            let p = self.people.get(k);
            p.alive() && p.home == Home::Town(at)
        });
        let there: Vec<Fact> = there
            .filter_map(|&who| {
                Some(Fact::LeftBehind {
                    who,
                    tie: self.tie(person, who)?,
                    at,
                })
            })
            .take(3)
            .collect();
        let buried = dead.iter().filter(|(p, _)| {
            let p = self.people.get(*p);
            p.home == Home::Town(at)
        });
        let buried: Vec<Fact> = buried
            .filter_map(|&(who, tie)| self.lost_fact(who, tie))
            .take(2)
            .collect();
        if there.is_empty() && buried.is_empty() {
            return None;
        }
        let weight = 8 + years.min(40) / 4 + 2 * there.len() as i32;
        facts.extend(there);
        facts.extend(buried);
        let (name, given) = (&town.name, &me.given);
        Some(Draft {
            weight,
            form: OwnForm::OldHome,
            to: None,
            facts,
            titles: vec![
                format!("Remembering {name}"),
                format!("{name} As It Was"),
                format!("When {given} Lived in {name}"),
                format!("{name}, Year {left}"),
                format!("The Way Back to {name}"),
                format!("A Small Book of {name}, by {given}"),
            ],
        })
    }

    fn letter_draft(
        &self,
        cid: CitizenId,
        person: PersonId,
        (who, tie): (PersonId, Tie),
        dead: &[(PersonId, Tie)],
        saw: &[Seen],
    ) -> Option<Draft> {
        let c = self.citizens.get(cid)?;
        let lost = self.lost_fact(who, tie)?;
        let Fact::Lost { year: died, .. } = lost else {
            return None;
        };
        let mut facts = vec![lost];
        for child in self.people.children(person) {
            let year = self.people.get(child).born;
            if year > died {
                facts.push(Fact::Child { who: child, year });
            }
        }
        let since = self
            .people
            .history
            .traces_of(person)
            .find_map(|t| match t.what {
                Mark::Moved {
                    from,
                    to: Home::Colony,
                } if t.year > died => Some(Fact::Came {
                    year: t.year,
                    from,
                    first: false,
                }),
                _ => None,
            });
        facts.extend(since);
        let later = dead
            .iter()
            .filter(|(p, _)| *p != who)
            .filter_map(|&(p, tie)| {
                let gone = self.people.get(p).gone?.0;
                (gone > died).then(|| self.lost_fact(p, tie)).flatten()
            });
        facts.extend(later.take(2));
        let news = saw.iter().filter(|s| s.year > died).map(|s| s.facts[0]);
        facts.extend(news.take(2));
        let friends = c.bonds.friends().filter(|&f| self.people.get(f).alive());
        facts.extend(friends.take(1).map(|who| Fact::Friend { who }));
        let trade = c.skills.best(1).first().filter(|b| b.1 >= 5).copied();
        facts.extend(trade.map(|(labor, level)| Fact::Skill {
            labor: crate::skills::labor_index(labor) as u8,
            level,
            best: false,
        }));
        if facts.len() < 3 {
            return None;
        }
        let close = match tie {
            Tie::Partner | Tie::Child => 32,
            Tie::Parent | Tie::Sibling => 22,
            Tie::Friend => 18,
        };
        let (them, me) = (self.people.get(who), self.people.get(person));
        let (given, by) = (&them.given, &me.given);
        Some(Draft {
            weight: close - (self.people.year - died).clamp(0, 12),
            form: OwnForm::Letter,
            to: Some((who, tie)),
            facts,
            titles: vec![
                format!("Letter to {}", them.name()),
                format!("To {given}, from {by}"),
                format!("For {}", them.name()),
                format!("{by}'s Letter to {given}"),
                format!("To {given}, Year {}", self.people.year),
            ],
        })
    }

    /// How much a memoir or a letter moves a reader: 1, 2 for who knew
    /// the writer, 3 for kin and friends. 0 for other books and their own.
    pub(super) fn moved_by(&self, cid: CitizenId, book: BookId) -> i8 {
        let Some(c) = self.citizens.get(cid) else {
            return 0;
        };
        let Some(b) = self.people.lore.books.get(book as usize) else {
            return 0;
        };
        let moving = matches!(own_form(b), Some(OwnForm::Memoir | OwnForm::Letter));
        let (true, Some(reader)) = (moving, c.person) else {
            return 0;
        };
        let Some(writer) = b.author else {
            return 1;
        };
        if writer == reader {
            return 0;
        }
        let w = self.people.get(writer);
        let came = self.people.year - ((self.tick - c.joined) / YEAR_TICKS) as i32;
        let met = w.home == Home::Colony && w.gone.is_none_or(|(year, _)| year > came);
        if self.tie(reader, writer).is_some() || c.bonds.friends().any(|f| f == writer) {
            3
        } else if met {
            2
        } else {
            1
        }
    }
}

#[cfg(test)]
#[path = "wishes_tests.rs"]
mod tests;
