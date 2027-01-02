//! Books people write of their own wish (see 04, Books). What such a book
//! tells is kept as facts: who, where and when, as they stood when it was
//! written. The words are made from the facts each time it is opened, always
//! the same ones, so they stay right when the people in them are long dead.

use crate::history::{Names, Seg, Subject};
use crate::ownwords::{self as words, Words};
use crate::people::{DeathCause, Home, PersonId, Sex};
use crate::settlement::{FactionId, SettlementId, SettlementKind};
use crate::world::{ItemKind, Need};
use crate::{Book, Death, Knowledge, Rng, SPHERES};

/// A short name kept inside a fact, for what no register holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Word([u8; 24]);

impl Word {
    /// Empty when the name is too long to keep whole.
    pub fn new(name: &str) -> Word {
        let mut bytes = [0; 24];
        if let Some(room) = bytes.get_mut(..name.len()) {
            room.copy_from_slice(name.as_bytes());
        }
        Word(bytes)
    }

    pub fn get(&self) -> &str {
        let end = self.0.iter().position(|&b| b == 0).unwrap_or(self.0.len());
        std::str::from_utf8(&self.0[..end]).unwrap_or("")
    }
}

impl std::fmt::Debug for Word {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?}", self.get())
    }
}

/// What sort of book it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum OwnForm {
    Craft,
    Memoir,
    Account,
    Verses,
    OldHome,
    Letter,
}

/// How the writer talks, from what is strongest in them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Voice {
    Plain,
    Warm,
    Fierce,
    Wary,
    Curious,
    Proud,
    Stern,
}

/// What somebody was to the writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Tie {
    Partner,
    Child,
    Parent,
    Sibling,
    Friend,
}

impl Tie {
    pub fn word(self, sex: Sex) -> &'static str {
        let man = sex == Sex::Male;
        match self {
            Tie::Partner if man => "husband",
            Tie::Partner => "wife",
            Tie::Child if man => "son",
            Tie::Child => "daughter",
            Tie::Parent if man => "father",
            Tie::Parent => "mother",
            Tie::Sibling if man => "brother",
            Tie::Sibling => "sister",
            Tie::Friend => "friend",
        }
    }

    /// What the writer was to them.
    fn back(self) -> Tie {
        match self {
            Tie::Child => Tie::Parent,
            Tie::Parent => Tie::Child,
            tie => tie,
        }
    }
}

/// A great monster the fort fought.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Foe {
    /// A beast of the lore, by its place there.
    Great(u16),
    Forgotten(Word),
    Demon(Word),
}

/// One thing a book of this sort tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Fact {
    /// Always the first: what the book is, and how it is told.
    Opens {
        form: OwnForm,
        voice: Voice,
        /// Picks the words; no two books of a fort have the same.
        roll: u32,
        year: i32,
        age: i32,
        /// The fort's name then.
        fort: Word,
        /// Whom a letter is to.
        to: Option<(PersonId, Tie)>,
    },
    Born {
        year: i32,
        at: Home,
        mother: Option<PersonId>,
        father: Option<PersonId>,
    },
    Moved {
        year: i32,
        from: Home,
        to: Home,
    },
    Battle {
        year: i32,
        attacker: SettlementId,
        defender: SettlementId,
        attacked: bool,
        won: bool,
        led: bool,
    },
    /// Came to the fort; `first` with those who founded it.
    Came {
        year: i32,
        from: Home,
        first: bool,
    },
    Married {
        who: PersonId,
    },
    Child {
        who: PersonId,
        year: i32,
    },
    /// This many children, when there are too many to name.
    Children(u16),
    Lost {
        who: PersonId,
        tie: Tie,
        year: i32,
        age: i32,
        cause: Option<DeathCause>,
    },
    Friend {
        who: PersonId,
    },
    Skill {
        labor: u8,
        level: u8,
        /// Nobody in the fort was better.
        best: bool,
    },
    /// A piece of advice on a craft, by its place in the list of it.
    Tip {
        labor: u8,
        which: u8,
    },
    Masterworks {
        count: u16,
        year: i32,
        kind: ItemKind,
    },
    Faith {
        god: u16,
    },
    Raid {
        from: SettlementId,
        year: i32,
        count: u16,
        siege: bool,
    },
    RaidOver {
        from: SettlementId,
        count: u16,
        survivors: u16,
        loot: bool,
    },
    /// Fell in what the book tells of.
    Fell {
        who: PersonId,
        tie: Option<Tie>,
    },
    /// Nobody of the fort did.
    NoneFell,
    Beast {
        foe: Foe,
        year: i32,
        struck: bool,
    },
    BeastDead {
        foe: Foe,
        /// Another who fought it.
        with: Option<PersonId>,
    },
    Flood {
        year: i32,
    },
    Show {
        year: i32,
        who: PersonId,
        form: u16,
        audience: u8,
        /// The writer was the one who performed.
        mine: bool,
    },
    Founded {
        year: i32,
        people: u16,
    },
    /// An old home as it was.
    Place {
        at: SettlementId,
        kind: SettlementKind,
        realm: FactionId,
    },
    /// How long the writer lived there.
    Stayed {
        at: SettlementId,
        years: i32,
        left: i32,
    },
    /// Kin who live there still.
    LeftBehind {
        who: PersonId,
        tie: Tie,
        at: SettlementId,
    },
    Hymn {
        god: u16,
    },
    FortVerse,
    HomeVerse {
        at: SettlementId,
    },
    CraftVerse {
        labor: u8,
    },
    LostVerse {
        who: PersonId,
    },
    /// Always the last.
    Closes,
}

impl Fact {
    /// The people, places and realms it names. The writer is not one of
    /// them: no copyist gets the name on the cover wrong.
    pub fn subjects(&self) -> Vec<Subject> {
        let home = |h: Home| match h {
            Home::Town(t) => Some(Subject::Place(t)),
            _ => None,
        };
        let person = |p: Option<PersonId>| p.map(Subject::Person);
        let of = |found: [Option<Subject>; 3]| found.into_iter().flatten().collect();
        match *self {
            Fact::Born {
                at, mother, father, ..
            } => of([home(at), person(mother), person(father)]),
            Fact::Moved { from, to, .. } => of([home(from), home(to), None]),
            Fact::Battle {
                attacker, defender, ..
            } => vec![Subject::Place(attacker), Subject::Place(defender)],
            Fact::Came { from, .. } => of([home(from), None, None]),
            Fact::Opens {
                to: Some((who, _)), ..
            }
            | Fact::Married { who }
            | Fact::Child { who, .. }
            | Fact::Friend { who }
            | Fact::Fell { who, .. }
            | Fact::Show { who, .. }
            | Fact::LostVerse { who } => vec![Subject::Person(who)],
            Fact::Lost { who, cause, .. } => {
                let by = match cause {
                    Some(DeathCause::Battle { by }) => Some(Subject::Realm(by)),
                    Some(DeathCause::Betrayed { by } | DeathCause::Slain { by: Some(by) }) => {
                        Some(Subject::Person(by))
                    }
                    Some(DeathCause::Beast { beast }) => Some(Subject::Beast(beast)),
                    _ => None,
                };
                of([Some(Subject::Person(who)), by, None])
            }
            Fact::Raid { from, .. } | Fact::RaidOver { from, .. } => vec![Subject::Place(from)],
            Fact::Beast {
                foe: Foe::Great(b), ..
            } => vec![Subject::Beast(b)],
            Fact::BeastDead { foe, with } => {
                let beast = match foe {
                    Foe::Great(b) => Some(Subject::Beast(b)),
                    _ => None,
                };
                of([beast, person(with), None])
            }
            Fact::Place { at, realm, .. } => vec![Subject::Place(at), Subject::Realm(realm)],
            Fact::Stayed { at, .. } | Fact::HomeVerse { at } => vec![Subject::Place(at)],
            Fact::LeftBehind { who, at, .. } => vec![Subject::Person(who), Subject::Place(at)],
            _ => Vec::new(),
        }
    }
}

/// What the book is, if it is one of these.
pub fn own_form(book: &Book) -> Option<OwnForm> {
    book.contents.iter().find_map(|k| match k {
        Knowledge::Own(Fact::Opens { form, .. }) => Some(*form),
        _ => None,
    })
}

/// A number in words while it is short.
fn count(n: i32) -> String {
    const SMALL: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    usize::try_from(n)
        .ok()
        .and_then(|i| SMALL.get(i))
        .map_or_else(|| n.to_string(), |w| w.to_string())
}

fn a_while(years: i32) -> String {
    match years {
        ..=0 => "less than a year".to_string(),
        1 => "a year".to_string(),
        n => format!("{} years", count(n)),
    }
}

fn in_year(year: i32) -> String {
    if year < 0 {
        "before the years were counted".to_string()
    } else {
        format!("in year {year}")
    }
}

fn a_work(kind: ItemKind) -> String {
    let name = kind.name();
    match kind {
        ItemKind::Mail => "a coat of mail".to_string(),
        ItemKind::Greaves => "a pair of greaves".to_string(),
        ItemKind::Clothes => "a set of clothes".to_string(),
        ItemKind::WinterClothes => "a set of winter clothes".to_string(),
        _ if name.starts_with(['a', 'e', 'i', 'o', 'u']) => format!("an {name}"),
        _ => format!("a {name}"),
    }
}

/// The names a template may use, each as pieces that can be links.
struct Slots(Vec<(&'static str, Vec<Seg>)>);

impl Slots {
    fn text(&mut self, slot: &'static str, text: impl Into<String>) -> &mut Slots {
        let (text, link) = (text.into(), None);
        self.0.push((slot, vec![Seg { text, link }]));
        self
    }

    fn fill(&self, template: &str) -> Vec<Seg> {
        let mut out: Vec<Seg> = Vec::new();
        let mut starts = true;
        let mut rest = template;
        while !rest.is_empty() {
            let (piece, after) = match rest.strip_prefix('{') {
                Some(r) => {
                    let (slot, after) = r.split_once('}').expect("a closed slot");
                    let found = self.0.iter().rev().find(|(s, _)| *s == slot);
                    (found.expect("a known slot").1.clone(), after)
                }
                None => {
                    let end = rest.find('{').unwrap_or(rest.len());
                    let text = rest[..end].trim().to_string();
                    (vec![Seg { text, link: None }], &rest[end..])
                }
            };
            for mut seg in piece {
                if seg.text.is_empty() {
                    continue;
                }
                if starts {
                    let first = seg.text.remove(0).to_ascii_uppercase();
                    seg.text.insert(0, first);
                }
                starts = seg.text.ends_with(['.', '?', '!']);
                out.push(seg);
            }
            rest = after;
        }
        out
    }
}

/// The first words of each sentence of `line`, lower case.
fn openings(line: &str) -> impl Iterator<Item = (String, String)> + '_ {
    line.split_inclusive(['.', '?', '!', ':'])
        .filter_map(|sentence| {
            let mut all = sentence.split_whitespace();
            let clean = |w: &str| {
                w.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase()
            };
            let one = clean(all.next()?);
            let two = format!("{one} {}", all.next().map(clean).unwrap_or_default());
            Some((one, two))
        })
}

/// Tells one book.
struct Teller<'a> {
    names: &'a Names<'a>,
    rng: Rng,
    form: OwnForm,
    voice: Voice,
    /// Picks the first and the last words, in turn from book to book.
    turn: usize,
    used: Vec<String>,
    /// The templates it has used.
    told: Vec<&'static str>,
    /// The year it was written.
    now: i32,
    swaps: Vec<(Subject, Subject)>,
    slots: Slots,
}

impl Teller<'_> {
    /// The subject as this book has it, where a copyist slipped.
    fn told(&self, who: Subject) -> Subject {
        let slip = self.swaps.iter().find(|(was, _)| *was == who);
        slip.map_or(who, |&(_, now)| now)
    }

    fn link(&mut self, slot: &'static str, who: Subject) {
        let who = self.told(who);
        let n = self.names;
        let text = match who {
            Subject::Person(p) => n.people.get(p).name(),
            Subject::Place(p) => n.settlements[usize::from(p)].name.clone(),
            Subject::Realm(f) => n.factions[usize::from(f)].name.clone(),
            Subject::Beast(b) => n.people.lore.beasts[usize::from(b)].title(),
            _ => String::new(),
        };
        let link = Some(who);
        self.slots.0.push((slot, vec![Seg { text, link }]));
    }

    /// Names a person, and fits the small words to them.
    fn person(&mut self, slot: &'static str, who: PersonId, tie: Tie) {
        self.link(slot, Subject::Person(who));
        let Subject::Person(p) = self.told(Subject::Person(who)) else {
            return;
        };
        let sex = self.names.people.get(p).sex;
        let [he, his, him] = if sex == Sex::Male {
            ["he", "his", "him"]
        } else {
            ["she", "her", "her"]
        };
        self.slots.text("he", he).text("his", his).text("him", him);
        self.slots.text("tie", tie.word(sex));
    }

    fn place(&mut self, slot: &'static str, at: Home) {
        match at {
            Home::Town(t) => self.link(slot, Subject::Place(t)),
            Home::Colony => {
                let fort = self.slots.0.iter().find(|(s, _)| *s == "fort").cloned();
                self.slots.0.push((slot, fort.expect("set first").1));
            }
            Home::Road => {
                self.slots.text(slot, "the road");
            }
        }
    }

    fn when(&mut self, year: i32) {
        self.slots.text("in_year", in_year(year));
    }

    /// How somebody died, to follow "died".
    fn how(&mut self, cause: Option<DeathCause>) {
        let plain = match cause {
            None => "",
            Some(DeathCause::OldAge | DeathCause::Colony(Death::OldAge)) => "of old age",
            Some(DeathCause::Illness) => "of an illness",
            Some(DeathCause::Battle { by }) => {
                self.link("killer", Subject::Realm(by));
                "in battle against the {killer}"
            }
            Some(DeathCause::Betrayed { by } | DeathCause::Slain { by: Some(by) }) => {
                self.link("killer", Subject::Person(by));
                "at the hand of {killer}"
            }
            Some(DeathCause::Beast { beast }) => {
                self.link("killer", Subject::Beast(beast));
                "when {killer} came"
            }
            Some(DeathCause::Demons) => "when the dark came up from the deep",
            Some(DeathCause::Slain { by: None }) => "by the swords of our own fort",
            Some(DeathCause::Sacked) => "when our own fort took the town",
            Some(DeathCause::Expedition) => "on a mission for the fort",
            Some(DeathCause::Raiding) => "on a raid against this fort",
            Some(DeathCause::Colony(d)) => match d {
                Death::Need(Need::Hunger) => "of hunger",
                Death::Need(Need::Thirst) => "of thirst",
                Death::Need(Need::Sleep) => "worn out from want of sleep",
                Death::Slain => "in the fighting here",
                Death::Fire => "in a fire",
                Death::Bled => "of an open wound",
                Death::Crushed => "under a moving wall",
                Death::Mauled => "mauled by an animal",
                Death::Beaten => "from a beating",
                Death::Strained => "from a spell that went wrong",
                Death::Trapped => "in one of our own traps",
                _ => "of a wasting of the body",
            },
        };
        let how = self.slots.fill_low(plain);
        self.slots.0.push(("how", how));
    }

    fn foe(&mut self, foe: Foe) {
        match foe {
            Foe::Great(b) => self.link("beast", Subject::Beast(b)),
            Foe::Forgotten(name) => {
                self.slots
                    .text("beast", format!("the forgotten beast {}", name.get()));
            }
            Foe::Demon(name) => {
                self.slots
                    .text("beast", format!("the demon {}", name.get()));
            }
        }
        let short = match foe {
            Foe::Great(b) => self.names.people.lore.beasts[usize::from(b)].name.clone(),
            Foe::Forgotten(name) | Foe::Demon(name) => name.get().to_string(),
        };
        self.slots.text("it", short);
    }

    fn trade(&mut self, labor: u8) {
        let name = crate::world::labor_title(labor).to_lowercase();
        self.slots.text("trade", name);
    }

    /// One of `options` the book has not used whose sentences begin least
    /// like those it has, with some luck in it.
    fn pick(&mut self, options: Words) -> Vec<Seg> {
        let from = self.rng.next_u64() as usize % options.len();
        let mut best: Option<(u32, &'static str, Vec<Seg>)> = None;
        for i in 0..options.len() {
            let template = options[(from + i) % options.len()];
            let line = self.slots.fill(template);
            let said = crate::history::plain(&line);
            let mut before = self.used.last().cloned().unwrap_or_default();
            let mut cost = (self.rng.next_u64() % 8) as u32;
            cost += 60 * u32::from(self.told.contains(&template));
            for (one, two) in openings(&said) {
                cost += 9 * u32::from(self.used.contains(&two));
                cost += 2 * u32::from(self.used.contains(&one));
                cost += 4 * u32::from(before.split(' ').next() == Some(&one));
                before = two;
            }
            if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
                best = Some((cost, template, line));
            }
        }
        let (_, template, line) = best.expect("options");
        self.told.push(template);
        self.note(&line);
        line
    }

    fn note(&mut self, line: &[Seg]) {
        for (one, two) in openings(&crate::history::plain(line)) {
            self.used.push(one);
            self.used.push(two);
        }
    }

    /// The line of `options` whose turn it is.
    fn take(&mut self, options: Words) -> Vec<Seg> {
        let line = self.slots.fill(options[self.turn % options.len()]);
        self.note(&line);
        line
    }

    fn verse(&mut self, options: &[[&str; 2]]) -> Vec<Vec<Seg>> {
        let from = self.rng.next_u64() as usize % options.len();
        let fresh = (0..options.len()).map(|i| options[(from + i) % options.len()]);
        let mut fresh = fresh.filter(|v| !self.used.iter().any(|u| u == v[0]));
        let chosen = fresh.next().unwrap_or(options[from]);
        self.used.push(chosen[0].to_string());
        chosen.iter().map(|l| self.slots.fill(l)).collect()
    }

    /// What `fact` says, a paragraph or the lines of a verse.
    fn say(&mut self, fact: Fact) -> Vec<Vec<Seg>> {
        let base = self.slots.0.len();
        let lines = self.say_open(fact);
        // The writer, the fort and a letter's reader stay named.
        if !matches!(fact, Fact::Opens { .. }) {
            self.slots.0.truncate(base);
        }
        lines
    }

    fn say_open(&mut self, fact: Fact) -> Vec<Vec<Seg>> {
        let letter = self.form == OwnForm::Letter;
        let account = self.form == OwnForm::Account;
        let line = match fact {
            Fact::Opens { to, year, age, .. } => {
                self.when(year);
                self.slots.text("age", age.to_string());
                if let Some((who, tie)) = to {
                    self.person("to", who, tie);
                    let Subject::Person(p) = self.told(Subject::Person(who)) else {
                        return Vec::new();
                    };
                    let given = self.names.people.get(p).given.clone();
                    self.slots.text("dear", given);
                }
                self.take(words::opens(self.form))
            }
            Fact::Born {
                year,
                at,
                mother,
                father,
            } => {
                self.when(year);
                self.place("place", at);
                if let Some(m) = mother {
                    self.link("mother", Subject::Person(m));
                }
                if let Some(f) = father {
                    self.link("father", Subject::Person(f));
                }
                let both = mother.is_some() && father.is_some();
                self.pick(words::born(at == Home::Colony, both))
            }
            Fact::Moved { year, from, to } => {
                self.when(year);
                self.place("from", from);
                self.place("to", to);
                self.pick(words::moved(from, to))
            }
            Fact::Battle {
                year,
                attacker,
                defender,
                attacked,
                won,
                led,
            } => {
                self.when(year);
                self.link("attacker", Subject::Place(attacker));
                self.link("defender", Subject::Place(defender));
                let mut line = self.pick(words::battle(attacked));
                line.extend(self.pick(words::battle_end(won)));
                if led {
                    line.extend(self.pick(words::LED));
                }
                line
            }
            Fact::Came { year, from, first } => {
                self.when(year);
                self.place("from", from);
                let from_town = matches!(from, Home::Town(_));
                self.pick(words::came(letter, first, from_town))
            }
            Fact::Married { who } => {
                self.person("who", who, Tie::Partner);
                self.pick(if letter {
                    words::MARRIED_SINCE
                } else {
                    words::MARRIED
                })
            }
            Fact::Child { who, year } => {
                self.when(year);
                self.person("who", who, Tie::Child);
                self.pick(if letter {
                    words::CHILD_SINCE
                } else {
                    words::CHILD
                })
            }
            Fact::Children(n) => {
                self.slots.text("n", count(i32::from(n)));
                self.pick(words::CHILDREN)
            }
            Fact::Lost {
                who,
                tie,
                year,
                age,
                cause,
            } => {
                self.when(year);
                self.person("who", who, tie);
                self.how(cause);
                self.slots.text("age", age.to_string());
                let to = match fact_to(self) {
                    Some(to) => to == self.told(Subject::Person(who)),
                    None => false,
                };
                let grown = self.names.people.get(who).folk.adult_age();
                let child = cause.is_none() && age < grown;
                self.slots.text("years", a_while(self.now - year));
                self.pick(if to {
                    if cause.is_none() {
                        words::YOU_LEFT
                    } else {
                        words::YOU_DIED
                    }
                } else if child {
                    words::LOST_CHILD
                } else if cause.is_none() {
                    words::LOST_UNTOLD
                } else if letter {
                    words::LOST_SINCE
                } else {
                    words::LOST
                })
            }
            Fact::Friend { who } => {
                self.person("who", who, Tie::Friend);
                self.pick(if letter {
                    words::FRIEND_SINCE
                } else {
                    words::FRIEND
                })
            }
            Fact::Skill { labor, best, .. } => {
                self.trade(labor);
                self.pick(words::skill(self.form, best))
            }
            Fact::Tip { labor, which } => {
                let tips = words::tips(labor);
                let line = self.slots.fill(tips[usize::from(which) % tips.len()]);
                self.note(&line);
                line
            }
            Fact::Masterworks {
                count: n,
                year,
                kind,
            } => {
                self.when(year);
                self.slots.text("work", a_work(kind));
                self.slots.text("n", count(i32::from(n)));
                self.pick(if n == 1 {
                    words::MASTERWORK
                } else {
                    words::MASTERWORKS
                })
            }
            Fact::Faith { god } => {
                self.god(god);
                self.pick(words::FAITH)
            }
            Fact::Raid {
                from,
                year,
                count: n,
                siege,
            } => {
                self.when(year);
                self.link("from", Subject::Place(from));
                self.slots.text("n", count(i32::from(n)));
                self.pick(words::raid(account, letter, siege, n == 1))
            }
            Fact::RaidOver {
                from,
                count: n,
                survivors,
                loot,
            } => {
                self.link("from", Subject::Place(from));
                self.slots.text("n", count(i32::from(survivors)));
                let mut line = self.pick(match survivors {
                    0 => words::RAID_NONE_LEFT,
                    1 => words::RAID_ONE_LEFT,
                    s if s < n => words::RAID_SOME_LEFT,
                    _ => words::RAID_ALL_LEFT,
                });
                if survivors > 0 {
                    line.extend(self.pick(if loot {
                        words::RAID_LOOT
                    } else {
                        words::RAID_NO_LOOT
                    }));
                }
                line
            }
            Fact::Fell { who, tie } => {
                self.person("who", who, tie.unwrap_or(Tie::Friend));
                let them = self.names.people.get(who);
                let lost = them.gone.filter(|g| g.1 == crate::Gone::SpiritedAway);
                if let Some((year, _)) = lost {
                    self.when(year);
                }
                self.pick(if lost.is_some() && tie.is_some() {
                    words::LOST_CHILD
                } else if lost.is_some() {
                    words::FELL_CHILD
                } else if tie.is_some() {
                    words::FELL_CLOSE
                } else {
                    words::FELL
                })
            }
            Fact::NoneFell => self.pick(words::NONE_FELL),
            Fact::Beast { foe, year, struck } => {
                self.when(year);
                self.foe(foe);
                let mut line = self.pick(words::beast(account, letter));
                if struck {
                    line.extend(self.pick(words::STRUCK));
                } else if account {
                    line.extend(self.pick(words::WATCHED));
                }
                line
            }
            Fact::BeastDead { foe, with } => {
                self.foe(foe);
                let mut line = self.pick(words::BEAST_DEAD);
                if let Some(who) = with {
                    self.person("who", who, Tie::Friend);
                    line.extend(self.pick(words::FOUGHT_TOO));
                }
                line
            }
            Fact::Flood { year } => {
                self.when(year);
                let mut line = self.pick(words::FLOOD);
                if account {
                    line.extend(self.pick(words::FLOOD_MORE));
                }
                line
            }
            Fact::Show {
                year,
                who,
                form,
                audience,
                mine,
            } => {
                self.when(year);
                self.person("who", who, Tie::Friend);
                let form = self.names.people.arts.get(usize::from(form));
                let (name, verb) = form.map_or(("an old piece", "played"), |f| {
                    (f.name.as_str(), words::verb(f.kind))
                });
                self.slots.text("form", name).text("performed", verb);
                self.slots.text("n", count(i32::from(audience)));
                let mut line = self.pick(if mine { words::MY_SHOW } else { words::SHOW });
                if account {
                    line.extend(self.pick(words::SHOW_MORE));
                }
                line
            }
            Fact::Founded { year, people } => {
                self.when(year);
                self.slots.text("n", count(i32::from(people)));
                let mut line = self.pick(words::FOUNDED);
                if account {
                    line.extend(self.pick(words::FOUNDED_MORE));
                }
                line
            }
            Fact::Place { at, kind, realm } => {
                self.link("place", Subject::Place(at));
                self.link("realm", Subject::Realm(realm));
                self.pick(words::place(kind))
            }
            Fact::Stayed { at, years, left } => {
                self.when(left);
                self.link("place", Subject::Place(at));
                self.slots.text("years", a_while(years));
                self.pick(words::STAYED)
            }
            Fact::LeftBehind { who, tie, at } => {
                self.person("who", who, tie);
                self.link("place", Subject::Place(at));
                self.pick(words::LEFT_BEHIND)
            }
            Fact::Hymn { god } => {
                self.god(god);
                let sphere = self.names.people.pantheon.get(usize::from(god));
                let sphere = sphere.map_or(0, |g| usize::from(g.sphere));
                let mut lines = self.verse(words::HYMNS);
                let own = words::SPHERE_VERSES[sphere % SPHERES.len()];
                lines.extend(self.verse(&own));
                return lines;
            }
            Fact::FortVerse => return self.verse(words::FORT_VERSES),
            Fact::HomeVerse { at } => {
                self.link("place", Subject::Place(at));
                return self.verse(words::HOME_VERSES);
            }
            Fact::CraftVerse { labor } => {
                return self.verse(words::craft_verse(labor));
            }
            Fact::LostVerse { who } => {
                let who = self.told(Subject::Person(who));
                if let Subject::Person(p) = who {
                    let text = self.names.people.get(p).given.clone();
                    let link = Some(who);
                    self.slots.0.push(("who", vec![Seg { text, link }]));
                }
                return self.verse(words::LOST_VERSES);
            }
            Fact::Closes => {
                if self.form == OwnForm::Verses {
                    return self.verse(words::LAST_VERSES);
                }
                self.take(words::closes(self.form))
            }
        };
        vec![line]
    }

    fn god(&mut self, god: u16) {
        let found = self.names.people.pantheon.get(usize::from(god));
        let (name, sphere) = found.map_or(("my god", SPHERES[0]), |g| {
            (g.name.as_str(), SPHERES[usize::from(g.sphere)])
        });
        self.slots.text("god", name).text("sphere", sphere);
    }
}

impl Slots {
    /// As `fill`, for words that go inside a sentence.
    fn fill_low(&self, template: &str) -> Vec<Seg> {
        let mut out = self.fill(template);
        if let Some(first) = out.first_mut().filter(|s| s.link.is_none()) {
            let low = first.text.remove(0).to_ascii_lowercase();
            first.text.insert(0, low);
        }
        out
    }
}

/// What the writer could add a word of their own about.
fn mood(fact: Fact) -> Option<words::Mood> {
    Some(match fact {
        Fact::Lost { .. } | Fact::Fell { tie: Some(_), .. } => words::Mood::Sad,
        Fact::Child { .. } | Fact::Children(_) => words::Mood::Kin,
        Fact::Tip { .. } => words::Mood::Tip,
        Fact::Raid { .. } | Fact::Battle { .. } | Fact::Beast { .. } | Fact::Flood { .. } => {
            words::Mood::Deed
        }
        _ => return None,
    })
}

/// Whom the letter being told is to.
fn fact_to(teller: &Teller) -> Option<Subject> {
    let slot = teller.slots.0.iter().find(|(s, _)| *s == "to")?;
    slot.1.first()?.link
}

/// The words of a book people wrote of their own wish: each line with the
/// entry of its contents it tells. What is not a fact is left out.
pub fn own_words(names: &Names, book: &Book) -> Vec<(usize, Vec<Seg>)> {
    let opens = book.contents.iter().find_map(|k| match *k {
        Knowledge::Own(Fact::Opens {
            form,
            voice,
            roll,
            year,
            fort,
            to,
            ..
        }) => Some((form, voice, roll, year, fort, to)),
        _ => None,
    });
    let Some((form, voice, roll, year, fort, to)) = opens else {
        return Vec::new();
    };
    let mut slots = Slots(Vec::new());
    match fort.get() {
        "" => slots.text("fort", "the fort"),
        name => slots.text("fort", name),
    };
    if let Some(p) = book.author {
        let writer = names.people.get(p);
        slots.0.push((
            "me",
            vec![Seg {
                text: writer.name(),
                link: Some(Subject::Person(p)),
            }],
        ));
        slots.text("given", writer.given.clone());
        let was = to.map_or(Tie::Friend, |(_, tie)| tie.back());
        slots.text("yours", was.word(writer.sex));
    } else {
        slots.text("me", "one who would not say").text("given", "");
        slots.text("yours", "friend");
    }
    let mut teller = Teller {
        names,
        rng: Rng::mixed(u64::from(roll) | 1 << 40),
        form,
        voice,
        turn: (roll & 0xff) as usize,
        used: Vec::new(),
        told: Vec::new(),
        now: year,
        swaps: Vec::new(),
        slots,
    };
    let facts: Vec<(usize, Fact)> = (book.contents.iter().enumerate())
        .filter_map(|(at, k)| match *k {
            Knowledge::Own(fact) => Some((at, fact)),
            _ => None,
        })
        .collect();
    // An aside, or two in a long book.
    let fit: Vec<usize> = (facts.iter().enumerate())
        .filter_map(|(n, (_, fact))| mood(*fact).map(|_| n))
        .collect();
    let half = fit.len() / 2;
    let asides: Vec<usize> = match fit.len() {
        0 => Vec::new(),
        n @ 1..=5 => vec![fit[teller.turn % n]],
        _ => vec![fit[teller.turn % half], fit[half + teller.turn % half]],
    };
    let skill = facts.iter().find_map(|&(_, fact)| match fact {
        Fact::Skill { labor, .. } => Some(labor),
        _ => None,
    });
    if let Some(labor) = skill {
        teller.trade(labor);
    }
    let mut lines = Vec::new();
    for (n, &(at, fact)) in facts.iter().enumerate() {
        teller.swaps = book.swaps(at);
        let mut said = teller.say(fact);
        if let Some(mood) = mood(fact).filter(|_| asides.contains(&n)) {
            let aside = teller.pick(words::aside(teller.voice, mood));
            said.last_mut().expect("a line").extend(aside);
        }
        lines.extend(said.into_iter().map(|l| (at, l)));
    }
    lines
}
