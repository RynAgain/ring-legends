//! The words at the top of a citizen's page: how they look, what they are
//! like, what they are good at, what they have been through, and whom they
//! love or cannot stand. Put together from many parts picked by the
//! person's own number, so one person always reads the same and two do not
//! (see 12, How a person looks). Only what the world knows is told, and the
//! looks are read from the same [`CitizenLook`] every drawing is made from.

use crate::beastlore::{a_or_an, cap, number, pick};
use crate::render::{self, CitizenLook, Hurt};
use sim::{
    Attribute, BodyPart, Citizen, CitizenId, Facet, HairStyle, Known, LifeStage, Mark, Mind, Names,
    PersonId, Rng, Sex, Step, Trace, World,
};

const PEOPLE_SALT: u64 = 0x71c4_0be9_52d8_f3a7;
/// The most traits of the mind one page tells of, the strongest first.
const TRAITS: usize = 4;
/// Friends or rivals named before the rest are only counted.
const NAMED: usize = 3;

/// The words that stand for a person in a sentence.
struct Who {
    name: String,
    he: &'static str,
    his: &'static str,
    him: &'static str,
}

impl Who {
    fn cap(&self) -> String {
        cap(self.he)
    }

    /// The name or "he", so sentences do not all begin alike.
    fn start(&self, rng: &mut Rng) -> String {
        if rng.range_i32(0, 3) == 0 {
            self.name.clone()
        } else {
            self.cap()
        }
    }
}

/// "a", "a and b", "a, b and c".
pub(crate) fn list(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// Names up to [`NAMED`], then how many more.
fn named(names: &[String]) -> String {
    if names.len() <= NAMED {
        return list(names);
    }
    let more = names.len() - NAMED + 1;
    format!(
        "{} and {} others",
        names[..NAMED - 1].join(", "),
        number(more as i32)
    )
}

/// What a page tells that takes a walk through the whole history to know.
pub(crate) struct Told {
    /// See [`describe`].
    pub(crate) about: Vec<String>,
    /// The steps of the life, oldest first.
    pub(crate) life: Vec<String>,
    /// Living children by name, then those who are gone.
    pub(crate) children: [Vec<String>; 2],
}

/// Ticks a page's words stand before they are put together again.
const FRESH: u64 = 256;

type Key = (u64, u64, CitizenId, u64, CitizenLook);

thread_local! {
    static LAST: std::cell::RefCell<Option<(Key, std::rc::Rc<Told>)>> =
        const { std::cell::RefCell::new(None) };
}

/// The page is drawn anew every frame, and the history is long: the words
/// of the last person asked for are kept.
pub(crate) fn told(
    sim: &crate::Sim,
    id: CitizenId,
    c: &Citizen,
    look: &CitizenLook,
) -> std::rc::Rc<Told> {
    let world = &sim.world;
    let names = crate::legends::names_of_world(world);
    let key = (sim.era, names.history_seed, id, world.tick() / FRESH, *look);
    LAST.with_borrow_mut(|last| {
        if let Some((k, told)) = last
            && *k == key
        {
            return told.clone();
        }
        let told = std::rc::Rc::new(tell(world, &names, id, c, look));
        *last = Some((key, told.clone()));
        told
    })
}

fn tell(world: &World, names: &Names, id: CitizenId, c: &Citizen, look: &CitizenLook) -> Told {
    let mut told = Told {
        about: describe(world, id, c, look),
        life: Vec::new(),
        children: Default::default(),
    };
    if let Some(person) = c.person {
        // Ground with no world around it has people but none of their towns.
        if !names.settlements.is_empty() {
            let known = Known::of(names, true);
            let name = names.people.get(person).name();
            let he = match look.sex {
                Sex::Female => "She",
                Sex::Male => "He",
            };
            told.life = sim::life_of(names, person)
                .iter()
                .filter(|step| step.seen_by(&known))
                .map(|step| {
                    // The page is headed with the name.
                    let said = sim::plain(&step.sentence(names, person));
                    said.replacen(&format!(": {name} "), &format!(": {he} "), 1)
                })
                .collect();
        }
        for child in names.people.children(person) {
            let p = names.people.get(child);
            told.children[usize::from(p.gone.is_some())].push(p.name());
        }
    }
    told
}

/// The page's words, a paragraph each.
pub(crate) fn describe(
    world: &World,
    id: CitizenId,
    c: &Citizen,
    look: &CitizenLook,
) -> Vec<String> {
    let names = crate::legends::names_of_world(world);
    let key = c.person.map_or(u64::from(c.arrived) << 32, u64::from);
    let mut rng = Rng::mixed(names.history_seed ^ PEOPLE_SALT ^ key.wrapping_mul(0x9e37_79b9));
    let (he, his, him) = match look.sex {
        Sex::Female => ("she", "her", "her"),
        Sex::Male => ("he", "his", "him"),
    };
    let person = c.person.map(|p| names.people.get(p));
    let who = Who {
        name: person.map_or_else(
            || crate::hud::citizen_name(world, c),
            |p| p.given.to_string(),
        ),
        he,
        his,
        him,
    };
    let age = person.map(|p| p.age(world.year()));
    let mut out = vec![looks(&mut rng, &who, look, age)];
    let baby = look.stage == LifeStage::Baby;
    let mut rest = vec![nature(&mut rng, &who, &c.mind, baby)];
    if look.stage >= LifeStage::Child {
        rest.push(trades(&mut rng, &who, world, id, c));
    }
    rest.push(past(&mut rng, &who, world, &names, id, c));
    if rng.range_i32(0, 3) == 0 {
        rest.swap(0, 1);
    }
    rest.push(loves(&mut rng, &who, &names, c, baby));
    out.extend(rest.into_iter().filter(|p| !p.is_empty()));
    out
}

/// What a tall, lean or strong body is called, in the order English puts
/// them.
fn frame(look: &CitizenLook) -> Vec<&'static str> {
    let l = &look.looks;
    let of = |v: i8, low, high| match v {
        ..0 => Some(low),
        0 => None,
        _ => Some(high),
    };
    [
        of(l.height, "short", "tall"),
        of(l.girth, "lean", "stout"),
        of(l.strength, "weak", "strong"),
        of(l.toughness, "frail", "tough"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// How they look. Every feature named here is one the large drawing shows.
fn looks(rng: &mut Rng, who: &Who, look: &CitizenLook, age: Option<i32>) -> String {
    let l = &look.looks;
    let (name, his) = (&who.name, who.his);
    let folk = match (look.folk.name().to_lowercase().as_str(), look.stage) {
        (f, LifeStage::Baby) => format!("{f} baby"),
        (f, LifeStage::Child) => format!("{f} child"),
        (f, LifeStage::Elder) => format!("{f} elder"),
        ("human", LifeStage::Adult) => match look.sex {
            Sex::Female => "woman".to_string(),
            Sex::Male => "man".to_string(),
        },
        (f, LifeStage::Adult) => f.to_string(),
    };
    let years = age.map_or(String::new(), |a| match a {
        0 => " not yet a year old".to_string(),
        1 => ", one year old".to_string(),
        a => format!(", {a} years old"),
    });
    if look.stage == LifeStage::Baby {
        let skin = l.skin_word(look.folk);
        return match rng.range_i32(0, 2) {
            0 => format!(
                "{name} is {}{years}, all {skin} cheeks and a wisp of {} hair.",
                a_or_an(&folk),
                l.hair_word()
            ),
            _ => format!(
                "Still {}{years}, {name} has {skin} skin and a little {} hair.",
                a_or_an(&folk),
                l.hair_word()
            ),
        };
    }
    let words = frame(look);
    let body = if words.is_empty() {
        format!("{} of middling height and build", a_or_an(&folk))
    } else {
        a_or_an(&format!("{} {folk}", words.join(", ")))
    };
    let skin = l.skin_word(look.folk);
    let eyes = l.eyes.word();
    let (face, nose) = (l.face.word(), l.nose.word());
    let hair = l.style.words(&l.hair_word());
    let crown = match (l.beard.words(), l.style) {
        // A bald head says nothing of the colour, so the beard does.
        (Some(b), HairStyle::Bald) => {
            let colour = l.hair_word();
            let noun = if b.contains("beard") {
                "beard"
            } else {
                "moustache"
            };
            let b = b.replacen(noun, &format!("{colour} {noun}"), 1);
            let b = b.replacen(
                &format!("a {colour}"),
                &format!("{} {colour}", article(&colour)),
                1,
            );
            format!("{hair} and {b}")
        }
        (Some(b), _) => format!("{hair} and {b}"),
        (None, _) => hair,
    };
    let he = who.cap();
    let mut out = match rng.range_i32(0, 4) {
        0 => format!(
            "{name} is {body}{years}. {he} has {} {face} face with {} {nose} nose and {eyes} eyes, {skin} skin, and {crown}.",
            article(face),
            article(nose)
        ),
        1 => format!(
            "{name}'s face is {face} and {skin}, with {eyes} eyes over {} {nose} nose. {he} is {body}{years}, and has {crown}.",
            article(nose)
        ),
        2 => format!(
            "You would know {name} by {his} {}. {he} is {body}{years}, {skin} of skin and {face} of face, and looks at you with {eyes} eyes along {} {nose} nose.",
            crown.strip_prefix("a ").unwrap_or(&crown),
            article(nose)
        ),
        _ => format!(
            "{} {eyes} eyes look out of {name}'s {face} {skin} face, on either side of {} {nose} nose. {he} is {body}{years}, and has {crown}.",
            pick(rng, &["Two", "A pair of"]),
            article(nose)
        ),
    };
    let marks: Vec<String> = l
        .marks
        .iter()
        .flatten()
        .map(|m| m.words().to_string())
        .collect();
    if !marks.is_empty() {
        let m = list(&marks);
        // The first mark is the one that runs in the family.
        let alone = l.marks[0].is_none();
        out += &match rng.range_i32(0, 3) {
            1 => format!(
                " There is no mistaking {}: {he_} has {m}.",
                who.him,
                he_ = who.he
            ),
            2 if alone => format!(" {} tells {} from {his} kin.", cap(&m), who.him),
            _ => format!(" {he} has {m}."),
        };
    }
    match l.ears_lost {
        0 => {}
        1 => {
            out += &format!(
                " One ear is gone, {}.",
                pick(rng, &["given for a child", "the price of a child"])
            );
        }
        _ => out += &format!(" Both ears are gone, given for {his} children."),
    }
    match l.presence {
        1.. => {
            out += &format!(
                " {he} {}.",
                pick(
                    rng,
                    &[
                        "stands like someone used to being listened to",
                        "holds the whole room without raising a hand",
                        "stands straight, and others make way",
                    ]
                )
            );
        }
        ..0 => {
            out += &format!(
                " {he} {}.",
                pick(
                    rng,
                    &[
                        "stoops a little, and is easy to overlook",
                        "stands as if hoping not to be noticed",
                        "could cross a hall without anyone seeing",
                    ]
                )
            );
        }
        0 => {}
    }
    out += " ";
    out += &clothes(rng, who, look);
    for (part, hurt) in look.hurts.iter().enumerate() {
        if let Some(w) = wound(part, *hurt, his) {
            out += &format!(" {w}");
        }
    }
    out
}

fn article(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

fn clothes(rng: &mut Rng, who: &Who, look: &CitizenLook) -> String {
    let k = &look.kit;
    let he = who.cap();
    let mut worn = Vec::new();
    for (what, name) in [
        (k.helm, "helm"),
        (k.mail, "mail shirt"),
        (k.greaves, "pair of greaves"),
        (k.shield, "shield"),
    ] {
        if let Some(m) = what {
            worn.push(a_or_an(&if name.starts_with("pair") {
                format!("pair of {} greaves", render::made_of(m))
            } else {
                format!("{} {name}", render::made_of(m))
            }));
        }
    }
    for (jewel, name) in [
        (k.jewels.crown, "crown"),
        (k.jewels.amulet, "amulet"),
        (k.jewels.ring, "ring"),
    ] {
        if let Some(j) = jewel {
            let piece = a_or_an(&format!("{} {name}", render::made_of(j.metal)));
            worn.push(piece + &crate::names::set_with(j.gem));
        }
    }
    let l = &look.looks;
    // Mail covers the cloth under it.
    let cloth = (k.mail.is_none()).then(|| {
        let dye = l.cloth.word();
        let coat = format!("a thick, fur-lined {dye} coat");
        let what = match (l.dress, look.winter) {
            (sim::Dress::Apron, true) => format!("an apron over {coat}"),
            (_, true) => coat,
            (sim::Dress::Tunic, _) => a_or_an(&format!("{dye} tunic")),
            (sim::Dress::Apron, _) => format!("an apron over {dye}"),
            (sim::Dress::Coat, _) => a_or_an(&format!("long {dye} coat")),
        };
        if l.trim == l.cloth {
            what
        } else {
            format!("{what} edged with {}", l.trim.word())
        }
    });
    match (cloth, worn.is_empty()) {
        (Some(c), true) => match rng.range_i32(0, 3) {
            0 => format!("{he} goes about in {c}."),
            1 => format!("{he} wears {c}."),
            _ => format!("Most days {} is in {c}.", who.he),
        },
        (Some(c), false) => format!("{he} wears {c}, and has on {}.", list(&worn)),
        (None, _) => format!("{he} is armed in {}.", list(&worn)),
    }
}

/// A wound that shows, by its part of the body in [`BodyPart`]'s order.
fn wound(part: usize, hurt: Hurt, his: &str) -> Option<String> {
    let at = match part {
        p if p == BodyPart::Head as usize => "head",
        p if p == BodyPart::Torso as usize => "chest",
        p if p == BodyPart::Arm as usize => "arm",
        _ => "leg",
    };
    Some(match hurt {
        Hurt::None => return None,
        Hurt::Cut => format!("There is an open cut on {his} {at}."),
        Hurt::Break => format!("{} {at} is broken.", cap(his)),
        Hurt::Burn => format!("{} {at} is burned.", cap(his)),
        Hurt::Dressed => format!("{} {at} is bandaged.", cap(his)),
    })
}

/// What can be said of a trait of the mind, by whether it is high.
fn trait_words(at: usize, high: bool) -> &'static [&'static str] {
    match (at, high) {
        (0, true) => &["is quick on the feet", "moves fast and lands light"],
        (0, false) => &["is clumsy", "trips over things that are not there"],
        (1, true) => &["does not tire", "can work all day and then walk home"],
        (1, false) => &["tires easily", "is out of breath before the others"],
        (2, true) => &["keeps to a task until it is done", "is hard to distract"],
        (2, false) => &["is scatterbrained", "forgets what the other hand is doing"],
        (3, true) => &["has sharp wits", "sees the answer before the others do"],
        (3, false) => &["is slow-witted", "needs a thing explained twice"],
        (4, true) => &["has a strong will", "does not give up"],
        (4, false) => &["is weak-willed", "gives way when pushed"],
        (5, true) => &["is quick to anger", "has a temper that wants little waking"],
        (5, false) => &["is slow to anger", "takes an insult calmly"],
        (6, true) => &["is bold", "walks towards trouble"],
        (6, false) => &["is easily scared", "would rather be behind a door"],
        (7, true) => &["likes company", "talks to everybody"],
        (7, false) => &["keeps apart from the others", "prefers to be alone"],
        (8, true) => &["works hard", "does not like to sit idle"],
        (8, false) => &["would sooner rest than work", "is idle if allowed to be"],
        (9, true) => &["is greedy", "counts what others have"],
        (9, false) => &["is generous", "gives things away"],
        (10, true) => &["is curious", "wants to know how everything works"],
        _ => &["is set in old ways", "has no use for new ideas"],
    }
}

/// Whether others are glad of a trait.
fn good(at: usize, high: bool) -> bool {
    high != matches!(at, 5 | 9)
}

/// What can be said of a mind too young for work or judgement.
fn baby_words(at: usize, high: bool) -> Option<&'static str> {
    Some(match (at, high) {
        (5, true) => "cries loudly when crossed",
        (5, false) => "seldom cries",
        (6, true) => "is not afraid of anything yet",
        (6, false) => "is easily startled",
        (7, true) => "is happiest with people about",
        (7, false) => "is content to be left alone",
        (10, true) => "reaches for everything",
        (10, false) => "likes each day to be like the last",
        _ => return None,
    })
}

/// Body traits that show are told with the looks, and not here.
fn nature(rng: &mut Rng, who: &Who, mind: &Mind, baby: bool) -> String {
    let middle = 10;
    let mut traits: Vec<(i32, usize, bool)> = [
        Attribute::Agility,
        Attribute::Endurance,
        Attribute::Focus,
        Attribute::Wits,
        Attribute::Will,
    ]
    .iter()
    .map(|&a| mind.attribute(a))
    .chain(Facet::ALL.iter().map(|&f| mind.facet(f)))
    .enumerate()
    .filter(|&(i, v)| (v - middle).abs() >= 4 && (!baby || baby_words(i, v > middle).is_some()))
    .map(|(i, v)| ((v - middle).abs(), i, v > middle))
    .collect();
    traits.sort_by_key(|&(gap, i, _)| (std::cmp::Reverse(gap), i));
    traits.truncate(TRAITS);
    let mut out = Vec::new();
    for pair in traits.chunks(2) {
        let said: Vec<&str> = pair
            .iter()
            .map(|&(_, i, high)| match baby_words(i, high) {
                Some(said) if baby => said,
                _ => pick(rng, trait_words(i, high)),
            })
            .collect();
        let start = if out.is_empty() {
            who.name.clone()
        } else {
            who.start(rng)
        };
        out.push(match (pair, said.as_slice()) {
            ([a, b], [x, y]) => {
                let join = if good(a.1, a.2) == good(b.1, b.2) {
                    "and"
                } else {
                    "but"
                };
                format!("{start} {x}, {join} {y}.")
            }
            (_, all) => format!("{start} {}.", all[0]),
        });
    }
    if out.is_empty() && baby {
        out.push(format!("{} is an easy baby.", who.name));
    } else if out.is_empty() {
        out.push(format!(
            "{} {}.",
            who.name,
            pick(
                rng,
                &[
                    "is even-tempered, and gets along with most",
                    "is neither bold nor timid, and takes things as they come",
                ]
            )
        ));
    }
    let words = mind.words();
    if !baby && let Some(tastes) = words.lines().find_map(|l| l.strip_prefix("likes ")) {
        out.push(match rng.range_i32(0, 3) {
            0 => format!("{} is fond of {tastes}.", who.cap()),
            1 => format!("Nothing pleases {} like {tastes}.", who.him),
            _ => format!("{} likes {tastes}.", who.cap()),
        });
    }
    out.join(" ")
}

/// How good a skill is, as "a fine miner".
fn skilled(level: u8, trade: &str) -> String {
    let word = match level {
        0..=3 => "passable",
        4..=7 => "decent",
        8..=12 => "fine",
        13..=17 => "superb",
        _ => "peerless",
    };
    format!("a {word} {trade}")
}

fn trades(rng: &mut Rng, who: &Who, world: &World, id: CitizenId, c: &Citizen) -> String {
    let mut out = Vec::new();
    let best: Vec<String> = c
        .skills
        .best(3)
        .into_iter()
        .map(|(labor, level)| skilled(level, &sim::trade(labor).to_lowercase()))
        .collect();
    let (name, he) = (&who.name, who.cap());
    out.push(match best.as_slice() {
        [] => format!(
            "{name} {}.",
            pick(rng, &["has learned no trade yet", "has no trade so far"])
        ),
        [one] => match rng.range_i32(0, 2) {
            0 => format!("{name} is {one}, and has no other trade."),
            _ => format!(
                "The one thing {name} has learned is a trade: {} is {one}.",
                who.he
            ),
        },
        [first, rest @ ..] => match rng.range_i32(0, 3) {
            0 => format!("{name} is {first}, and also {}.", list(rest)),
            1 => format!(
                "At work {name} is {first} before all else, then {}.",
                list(rest)
            ),
            _ => format!(
                "Give {name} work and you have {first}. {he} is {} too.",
                list(rest)
            ),
        },
    });
    match c.skills.fighting() {
        0..=3 => {}
        4..=9 => out.push(format!("{he} can handle a weapon.")),
        _ => out.push(format!("{he} is dangerous with a weapon.")),
    }
    if c.person
        .is_some_and(|p| sim::has_aptitude(world.people().seed, p))
    {
        out.push(match c.skills.arcane() {
            0 => format!("{he} was born with a gift for magic and has not learned to use it."),
            _ => format!("{he} was born with a gift for magic, and has practised it."),
        });
    }
    if let Some(post) = world.post_of(id) {
        out.push(format!(
            "{he} serves the fort as {}.",
            post.name().to_lowercase()
        ));
    }
    let made = c
        .person
        .map_or(0, |p| world.people().history.masterworks_by(p));
    if made > 0 {
        let n = number(i32::try_from(made).unwrap_or(i32::MAX));
        let works = if made == 1 {
            "masterwork"
        } else {
            "masterworks"
        };
        out.push(match rng.range_i32(0, 2) {
            0 => format!("{} {works} came from {} hands.", cap(&n), who.his),
            _ => format!("{he} has made {n} {works}."),
        });
    }
    out.join(" ")
}

/// Steps of a life counted for the page.
#[derive(Default)]
struct Life {
    born: Option<(i32, Option<String>)>,
    moves: i32,
    joined: Option<i32>,
    battles: i32,
    won: i32,
    led: i32,
}

fn life(names: &Names, person: PersonId) -> Life {
    if names.settlements.is_empty() {
        return Life::default();
    }
    let known = Known::of(names, true);
    let mut life = Life::default();
    for step in sim::life_of(names, person) {
        let seen = step.seen_by(&known);
        match step {
            Step::Born { year, at } => {
                let at = match at {
                    sim::Home::Town(t) if seen => {
                        Some(names.settlements[usize::from(t)].name.clone())
                    }
                    sim::Home::Colony => Some("the colony".to_string()),
                    _ => None,
                };
                life.born = Some((year, at));
            }
            Step::Done(Trace { year, what, .. }) => match what {
                Mark::Moved {
                    to: sim::Home::Colony,
                    ..
                } => life.joined = Some(year),
                Mark::Moved { .. } => life.moves += 1,
                Mark::Fought { won, led, .. } => {
                    life.battles += 1;
                    life.won += i32::from(won);
                    life.led += i32::from(led);
                }
            },
            _ => {}
        }
    }
    life
}

fn times(n: i32) -> String {
    match n {
        1 => "once".to_string(),
        2 => "twice".to_string(),
        n => format!("{} times", number(n)),
    }
}

fn past(
    rng: &mut Rng,
    who: &Who,
    world: &World,
    names: &Names,
    id: CitizenId,
    c: &Citizen,
) -> String {
    let mut out = Vec::new();
    let (name, he) = (&who.name, who.cap());
    if let Some(person) = c.person {
        let life = life(names, person);
        if let Some((year, at)) = &life.born {
            let at = at.as_ref().map_or(String::new(), |a| format!(" in {a}"));
            out.push(match rng.range_i32(0, 3) {
                0 => format!("{name} was born{at} in the year {year}."),
                1 => format!("{name}'s life began{at} in the year {year}."),
                _ => format!("In the year {year} {name} was born{at}."),
            });
        }
        let moves = match life.moves {
            0 => None,
            1 => Some("moved house once".to_string()),
            n => Some(format!("lived in {} places since", number(n))),
        };
        let here = life.joined.map(|y| match life.born {
            Some((born, _)) if born == y => "the same year".to_string(),
            _ => format!("in {y}"),
        });
        match (moves, here) {
            (Some(m), Some(y)) => {
                out.push(format!("{he} {m}, then joined the colony {y}."));
            }
            (None, Some(y)) => out.push(format!("{he} joined the colony {y}.")),
            (Some(m), None) => out.push(format!("{he} {m}.")),
            (None, None) => {}
        }
        if life.battles > 0 {
            let won = match (life.won, life.battles) {
                (0, 1) => "and lost".to_string(),
                (0, _) => "and never won".to_string(),
                (w, b) if w == b && b == 1 => "and won".to_string(),
                (w, b) if w == b => "and won every time".to_string(),
                (w, _) => format!("and won {}", times(w)),
            };
            out.push(match rng.range_i32(0, 2) {
                0 => format!("{he} went to war {}, {won}.", times(life.battles)),
                _ => format!("{he} has stood in battle {}, {won}.", times(life.battles)),
            });
            if life.led > 0 {
                out.push(format!("{he} led the host {}.", times(life.led)));
            }
        }
        let lost = names
            .people
            .children(person)
            .filter(|&k| names.people.get(k).gone.is_some())
            .count() as i32;
        if lost > 0 {
            let child = if lost == 1 { "child" } else { "children" };
            out.push(format!("{he} has lost {} {child}.", number(lost)));
        }
    }
    match world.offences(id) {
        0 => {}
        1 => out.push(format!("{he} has been judged for a crime.")),
        n => out.push(format!(
            "{he} has been judged for {} crimes.",
            number(n as i32)
        )),
    }
    if let Some(k) = c.curse {
        let days = k.days as i32;
        out.push(format!(
            "For {} {} {} has borne a curse: {}.",
            number(days),
            if days == 1 { "day" } else { "days" },
            who.he,
            k.kind.name()
        ));
    }
    if c.ring_mark.days > 0 {
        let days = c.ring_mark.days as i32;
        out.push(format!(
            "{he} has worn the First Star for {} {}.",
            number(days),
            if days == 1 { "day" } else { "days" }
        ));
    }
    out.join(" ")
}

fn loves(rng: &mut Rng, who: &Who, names: &Names, c: &Citizen, baby: bool) -> String {
    let (name, he, his) = (&who.name, who.cap(), who.his);
    let people = names.people;
    let called = |ids: Vec<PersonId>| {
        ids.iter()
            .map(|&p| people.get(p).name())
            .collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    if let Some(person) = c.person {
        let p = people.get(person);
        if let Some(partner) = p.partner {
            let mate = people.get(partner);
            let m = mate.name();
            out.push(if mate.gone.is_some() {
                format!("{name} was married to {m}, who is gone.")
            } else {
                match rng.range_i32(0, 3) {
                    0 => format!("{name} is married to {m}."),
                    1 => format!("{name} shares {his} life with {m}."),
                    _ => format!("{name} and {m} are married."),
                }
            });
        }
        let children: Vec<String> = people
            .children(person)
            .filter(|&k| people.get(k).gone.is_none())
            .map(|k| people.get(k).given.clone())
            .collect();
        if !children.is_empty() {
            out.push(if children.len() == 1 {
                format!("{he} has one child, {}.", children[0])
            } else {
                format!(
                    "{he} has {} children: {}.",
                    number(children.len() as i32),
                    named(&children)
                )
            });
        } else if p.partner.is_none() {
            let parents = called(
                [p.mother, p.father]
                    .into_iter()
                    .flatten()
                    .filter(|&k| people.get(k).gone.is_none())
                    .collect(),
            );
            if !parents.is_empty() {
                out.push(format!("{name} is the child of {}.", list(&parents)));
            }
        }
    }
    let friends = called(c.bonds.friends().collect());
    let rivals = called(c.bonds.rivals().collect());
    if friends.is_empty() && baby {
        // Too young to be missing any.
    } else if friends.is_empty() {
        out.push(format!(
            "{he} {}.",
            pick(
                rng,
                &[
                    "has no close friend in the fort yet",
                    "has yet to make a close friend here",
                ]
            )
        ));
    } else {
        let f = named(&friends);
        out.push(match rng.range_i32(0, 3) {
            0 => format!("{he} is close to {f}."),
            1 => format!(
                "{} closest {} {f}.",
                cap(his),
                if friends.len() == 1 {
                    "friend is"
                } else {
                    "friends are"
                }
            ),
            _ => format!(
                "{he} counts {f} as {}.",
                if friends.len() == 1 {
                    "a friend"
                } else {
                    "friends"
                }
            ),
        });
    }
    if !rivals.is_empty() {
        let r = named(&rivals);
        out.push(match rng.range_i32(0, 3) {
            0 => format!("{he} cannot stand {r}."),
            1 => format!("There is bad blood between {} and {r}.", who.him),
            _ => format!("{he} has no kind word for {r}."),
        });
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Outfit;
    use crate::render::body::portrait::portrait;
    use crate::systems::citizen_look_now;
    use sim::{Beard, Dress, Dye, Eyes, Face, FaceMark, Folk, Hair, Looks, Nose, material};
    use std::collections::BTreeSet;

    fn crowd(seed: u64) -> World {
        let mut world = crate::tests::world_sim_seeded(seed).world;
        world.fill_for_tests(60);
        world
    }

    fn pages(world: &World) -> Vec<(CitizenLook, Vec<String>)> {
        world
            .citizens()
            .iter()
            .map(|(id, c)| {
                let look = citizen_look_now(world, id, c);
                (look, describe(world, id, c, &look))
            })
            .collect()
    }

    #[test]
    fn the_same_person_is_told_and_drawn_the_same_and_others_are_not() {
        let (a, b) = (pages(&crowd(3)), pages(&crowd(3)));
        assert!(a.len() >= 60);
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.1, b.1);
            assert!(portrait(a.0) == portrait(b.0));
        }
        let words: BTreeSet<_> = a.iter().map(|p| &p.1).collect();
        assert_eq!(words.len(), a.len(), "two people read alike");
        let drawn: BTreeSet<_> = a.iter().map(|p| portrait(p.0)).collect();
        assert!(
            drawn.len() * 20 >= a.len() * 19,
            "{} drawings of {}",
            drawn.len(),
            a.len()
        );
    }

    #[test]
    fn the_words_are_plain_whole_sentences() {
        for seed in [3, 8] {
            for (look, page) in pages(&crowd(seed)) {
                let least = if look.stage == LifeStage::Baby { 3 } else { 4 };
                assert!(page.len() >= least, "{page:?}");
                for text in page {
                    assert!(text.is_ascii(), "{text}");
                    assert!(text.ends_with('.'), "{text}");
                    assert!(text.starts_with(|c: char| c.is_ascii_uppercase()), "{text}");
                    for bad in [
                        "  ",
                        "..",
                        " ,",
                        " .",
                        " a a",
                        " a e",
                        " a i",
                        " a o",
                        "{",
                        " with a shaved",
                        "brew and brew",
                    ] {
                        assert!(!text.contains(bad), "{bad:?} in {text}");
                    }
                    for s in text.split(". ") {
                        assert!(s.starts_with(|c: char| c.is_ascii_uppercase()), "{s:?}");
                    }
                }
            }
        }
    }

    type Change = Box<dyn Fn(&mut CitizenLook)>;
    type SetBuild = fn(&mut Looks, i8);

    /// Every value of `all`, each told by its word and drawn like no other.
    fn told_and_drawn<T: Copy + 'static>(
        what: &str,
        base: CitizenLook,
        all: impl IntoIterator<Item = T>,
        set: fn(&mut CitizenLook, T),
        word: impl Fn(T) -> String,
    ) {
        let mut seen: Vec<(String, Vec<[u8; 3]>)> = Vec::new();
        for value in all {
            let mut look = base;
            set(&mut look, value);
            let word = word(value);
            let who = Who {
                name: "Ada".into(),
                he: "she",
                his: "her",
                him: "her",
            };
            for turn in 0..8 {
                let text = looks(&mut Rng::mixed(turn), &who, &look, Some(30));
                assert!(
                    text.to_lowercase().contains(&word),
                    "{what}: no {word:?} in {text}"
                );
            }
            let dots = portrait(look);
            for (other, d) in &seen {
                assert!(*d != dots, "{what}: {word} is drawn as {other}");
            }
            seen.push((word, dots));
        }
    }

    #[test]
    fn every_feature_named_changes_the_drawing() {
        for folk in Folk::ALL {
            let mut base = CitizenLook {
                folk,
                ..CitizenLook::colony(LifeStage::Adult, Sex::Female, Outfit::Tunic)
            };
            base.looks.hair = Hair::Auburn;
            base.looks.style = HairStyle::Short;
            base.looks.cloth = Dye::Teal;
            base.looks.trim = Dye::Red;
            let f = format!("{folk:?}");
            let s = str::to_string;
            told_and_drawn(
                &f,
                base,
                Eyes::ALL,
                |l, v| l.looks.eyes = v,
                |v| s(v.word()),
            );
            told_and_drawn(
                &f,
                base,
                Nose::ALL,
                |l, v| l.looks.nose = v,
                |v| s(v.word()),
            );
            told_and_drawn(
                &f,
                base,
                Face::ALL,
                |l, v| l.looks.face = v,
                |v| s(v.word()),
            );
            told_and_drawn(
                &f,
                base,
                Hair::ALL,
                |l, v| l.looks.hair = v,
                |v| s(v.word()),
            );
            told_and_drawn(
                &f,
                base,
                Dye::ALL,
                |l, v| l.looks.cloth = v,
                |v| s(v.word()),
            );
            told_and_drawn(&f, base, Dye::ALL, |l, v| l.looks.trim = v, |v| s(v.word()));
            told_and_drawn(
                &f,
                base,
                FaceMark::ALL,
                |l, v| l.looks.marks[0] = Some(v),
                |v| s(v.words()),
            );
            told_and_drawn(
                &f,
                base,
                HairStyle::ALL,
                |l, v| l.looks.style = v,
                |v| {
                    let words = v.words("auburn");
                    words.strip_prefix("a ").unwrap_or(&words).to_string()
                },
            );
            told_and_drawn(
                &f,
                base,
                [Dress::Tunic, Dress::Apron, Dress::Coat],
                |l, v| {
                    l.looks.dress = v;
                    l.outfit = match v {
                        Dress::Tunic => Outfit::Tunic,
                        Dress::Apron => Outfit::Apron,
                        Dress::Coat => Outfit::Coat,
                    };
                },
                |v| s(["tunic", "apron", "coat"][v as usize]),
            );
            told_and_drawn(
                &f,
                base,
                0..5,
                |l, v| l.looks.skin = v,
                |v| {
                    let mut l = base.looks;
                    l.skin = v;
                    s(l.skin_word(folk))
                },
            );
            told_and_drawn(
                &f,
                base,
                0..4,
                |l, v| l.looks.grey = v,
                |v| s(["auburn", "greying auburn", "grey", "white"][v as usize]),
            );
            let build: [(&str, SetBuild); 4] = [
                ("short tall", |l, v| l.height = v),
                ("lean stout", |l, v| l.girth = v),
                ("weak strong", |l, v| l.strength = v),
                ("frail tough", |l, v| l.toughness = v),
            ];
            for (words, set) in build {
                let (low, high) = words.split_once(' ').unwrap();
                let change = |word: &str, v: i8| {
                    let mut look = base;
                    set(&mut look.looks, v);
                    told_and_drawn(word, look, [()], |_, ()| (), |()| s(word));
                    portrait(look)
                };
                let (low, high, plain) = (change(low, -1), change(high, 1), portrait(base));
                assert!(low != high && low != plain && high != plain, "{words}");
            }
        }
        let man = CitizenLook::colony(LifeStage::Adult, Sex::Male, Outfit::Tunic);
        told_and_drawn(
            "beard",
            man,
            Beard::ALL,
            |l, v| l.looks.beard = v,
            |v| v.words().unwrap_or_default().to_string(),
        );
    }

    #[test]
    fn a_lost_ear_a_wound_and_armour_change_words_and_drawing() {
        let mut elf = CitizenLook::colony(LifeStage::Adult, Sex::Male, Outfit::Tunic);
        elf.folk = Folk::Elf;
        let mut changes: Vec<(&str, Change)> = vec![
            ("a thick, fur-lined ", Box::new(|l| l.winter = true)),
            ("one ear is gone", Box::new(|l| l.looks.ears_lost = 1)),
            ("both ears are gone", Box::new(|l| l.looks.ears_lost = 2)),
            (
                "an iron helm",
                Box::new(|l| l.kit.helm = Some(material::IRON_BAR)),
            ),
            (
                "an iron mail shirt",
                Box::new(|l| l.kit.mail = Some(material::IRON_BAR)),
            ),
            (
                "pair of copper greaves",
                Box::new(|l| l.kit.greaves = Some(material::COPPER_BAR)),
            ),
            (
                "a copper shield",
                Box::new(|l| l.kit.shield = Some(material::COPPER_BAR)),
            ),
        ];
        for (part, name) in ["head", "chest", "arm", "leg"].into_iter().enumerate() {
            for (hurt, word) in [
                (Hurt::Cut, "an open cut on his "),
                (Hurt::Break, " is broken"),
                (Hurt::Burn, " is burned"),
                (Hurt::Dressed, " is bandaged"),
            ] {
                let word: &'static str = if hurt == Hurt::Cut {
                    format!("{word}{name}").leak()
                } else {
                    format!("his {name}{word}").leak()
                };
                changes.push((word, Box::new(move |l| l.hurts[part] = hurt)));
            }
        }
        for (word, change) in &changes {
            told_and_drawn(word, elf, [()], |_, ()| (), |()| String::new());
            let mut look = elf;
            change(&mut look);
            told_and_drawn(
                word,
                look,
                [()],
                |_, ()| (),
                |()| word.replace("his ", "her "),
            );
            assert!(portrait(look) != portrait(elf), "{word}");
        }
    }

    /// `cargo test -p game -- read_the_pages --ignored --nocapture`
    #[test]
    #[ignore = "prints pages to be read"]
    fn read_the_pages() {
        for seed in [3, 8] {
            for (look, page) in pages(&crowd(seed)).iter().step_by(4) {
                println!("--- {:?} {:?} {:?}", look.folk, look.sex, look.stage);
                for text in page {
                    println!("{text}\n");
                }
            }
        }
    }
}
