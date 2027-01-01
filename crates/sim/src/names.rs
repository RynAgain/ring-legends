//! One tongue per folk (see 12, Languages and names). A name is built from
//! roots, so it can say what it means; goblins are the exception, since
//! their names are plain crude English. Every name is checked against the
//! blocked terms and drawn again from the same stream on a hit.

use std::collections::HashSet;

use crate::Rng;
use crate::atlas::hash;
use crate::names_block::blocked;
use crate::people::{Folk, Sex};

mod demon;
mod dwarf;
mod elf;
mod goblin;
mod men;
mod orc;
mod wild;

/// A word of a tongue and what it means.
pub struct Root {
    pub word: &'static str,
    pub mean: &'static str,
}

const fn r(word: &'static str, mean: &'static str) -> Root {
    Root { word, mean }
}

/// The root lists a tongue builds its names from. A given name is a head and
/// a tail (or a tail alone when `given_heads` is empty); family, place and
/// realm names are a land head and a tail of their own kind.
pub(crate) struct Lang {
    given_heads: &'static [Root],
    land_heads: &'static [Root],
    male: &'static [Root],
    female: &'static [Root],
    family: &'static [Root],
    place: &'static [Root],
    realm: &'static [Root],
    realm_of: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tongue {
    Men,
    Elf,
    Dwarf,
    Orc,
    Goblin,
    Demon,
    Stag,
    Hare,
    Boar,
}

impl Tongue {
    pub const ALL: [Tongue; 9] = [
        Tongue::Men,
        Tongue::Elf,
        Tongue::Dwarf,
        Tongue::Orc,
        Tongue::Goblin,
        Tongue::Demon,
        Tongue::Stag,
        Tongue::Hare,
        Tongue::Boar,
    ];

    fn lang(self) -> &'static Lang {
        match self {
            Tongue::Men => &men::LANG,
            Tongue::Elf => &elf::LANG,
            Tongue::Dwarf => &dwarf::LANG,
            Tongue::Orc => &orc::LANG,
            Tongue::Goblin => &goblin::LANG,
            Tongue::Demon => &demon::LANG,
            Tongue::Stag => &wild::STAG,
            Tongue::Hare => &wild::HARE,
            Tongue::Boar => &wild::BOAR,
        }
    }
}

impl Folk {
    pub fn tongue(self) -> Tongue {
        match self {
            Folk::Men | Folk::HalfElf => Tongue::Men,
            Folk::Dwarf => Tongue::Dwarf,
            Folk::Elf => Tongue::Elf,
            Folk::Orc => Tongue::Orc,
            Folk::Goblin => Tongue::Goblin,
            Folk::StagWildblood => Tongue::Stag,
            Folk::HareWildblood => Tongue::Hare,
            Folk::BoarWildblood => Tongue::Boar,
        }
    }
}

/// Which part of a name a word is, so its meaning is read from the right roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Given(Sex),
    Family,
    Place,
    Realm,
}

fn pick<'a>(rng: &mut Rng, list: &'a [Root]) -> &'a Root {
    &list[rng.range_i32(0, list.len() as i32) as usize]
}

/// A head and tail that do not repeat each other, in lower case.
fn pair(rng: &mut Rng, heads: &[Root], tails: &[Root]) -> String {
    loop {
        let head = if heads.is_empty() {
            None
        } else {
            Some(pick(rng, heads))
        };
        let tail = pick(rng, tails);
        match head {
            None => return tail.word.to_owned(),
            Some(h) if !repeats(h, tail) => return format!("{}{}", h.word, tail.word),
            Some(_) => {}
        }
    }
}

fn repeats(head: &Root, tail: &Root) -> bool {
    (!head.mean.is_empty() && head.mean == tail.mean)
        || head.word.contains(tail.word)
        || tail.word.contains(head.word)
}

fn capital(mut word: String) -> String {
    word[..1].make_ascii_uppercase();
    word
}

fn tails_of(lang: &Lang, sex: Sex) -> &'static [Root] {
    match sex {
        Sex::Female => lang.female,
        Sex::Male => lang.male,
    }
}

fn given_once(tongue: Tongue, rng: &mut Rng, sex: Sex) -> String {
    let lang = tongue.lang();
    capital(pair(rng, lang.given_heads, tails_of(lang, sex)))
}

fn family_once(tongue: Tongue, rng: &mut Rng) -> String {
    let lang = tongue.lang();
    capital(pair(rng, lang.land_heads, lang.family))
}

fn place_once(tongue: Tongue, rng: &mut Rng, realm: bool) -> String {
    let lang = tongue.lang();
    if tongue == Tongue::Goblin {
        return goblin::warren(rng);
    }
    let tails = if realm { lang.realm } else { lang.place };
    capital(pair(rng, lang.land_heads, tails))
}

/// Whether `given` may go with `family`: clean alone and joined either way.
fn joins(given: &str, family: &str) -> bool {
    !blocked(given)
        && !blocked(&format!("{given}{family}"))
        && !blocked(&format!("{family}{given}"))
}

/// Draws of a given name before one that is only clean by itself will do,
/// for a surname from outside the generators that no given name can join.
const GIVEN_TRIES: u32 = 1000;

/// A given name that, joined to `family` either way round, holds no blocked
/// term; a hit draws again from the same stream.
pub fn given(tongue: Tongue, rng: &mut Rng, sex: Sex, family: &str) -> String {
    for _ in 0..GIVEN_TRIES {
        let given = given_once(tongue, rng, sex);
        if joins(&given, family) {
            return given;
        }
    }
    loop {
        let given = given_once(tongue, rng, sex);
        if !blocked(&given) {
            return given;
        }
    }
}

/// Whether a woman and a man of this tongue each have a given name that
/// joins to `family`. No surname is handed out without one.
fn nameable(tongue: Tongue, family: &str) -> bool {
    let lang = tongue.lang();
    [Sex::Female, Sex::Male].into_iter().all(|sex| {
        let tails = tails_of(lang, sex);
        if lang.given_heads.is_empty() {
            return tails
                .iter()
                .any(|t| joins(&capital(t.word.to_owned()), family));
        }
        lang.given_heads.iter().any(|head| {
            tails
                .iter()
                .filter(|t| !repeats(head, t))
                .any(|t| joins(&format!("{}{}", head.word, t.word), family))
        })
    })
}

fn usable(tongue: Tongue, family: &str) -> bool {
    !blocked(family) && nameable(tongue, family)
}

/// A family (or clan) name with no blocked term in it.
pub fn family(tongue: Tongue, rng: &mut Rng) -> String {
    loop {
        let out = family_once(tongue, rng);
        if usable(tongue, &out) {
            return out;
        }
    }
}

/// Every surname [`family`] can draw, each once, in the order of the lists.
pub(crate) fn families(tongue: Tongue) -> Vec<String> {
    let lang = tongue.lang();
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for head in lang.land_heads {
        for tail in lang.family.iter().filter(|t| !repeats(head, t)) {
            let name = capital(format!("{}{}", head.word, tail.word));
            if usable(tongue, &name) && seen.insert(name.clone()) {
                all.push(name);
            }
        }
    }
    all
}

/// A family name of `all` not in `taken`; any family name once none is left.
pub(crate) fn family_unused(
    tongue: Tongue,
    rng: &mut Rng,
    all: &[String],
    taken: &HashSet<String>,
) -> String {
    let free: Vec<&String> = all.iter().filter(|n| !taken.contains(*n)).collect();
    if free.is_empty() {
        return family(tongue, rng);
    }
    free[rng.range_i32(0, free.len() as i32) as usize].clone()
}

/// The first part and ending a surname of a rooted tongue is built from.
fn family_roots(tongue: Tongue, name: &str) -> Option<(&'static Root, &'static Root)> {
    if tongue == Tongue::Goblin {
        return None;
    }
    let lang = tongue.lang();
    let lower = name.to_ascii_lowercase();
    lang.land_heads.iter().find_map(|head| {
        let rest = lower.strip_prefix(head.word)?;
        let tail = lang.family.iter().find(|t| t.word == rest)?;
        Some((head, tail))
    })
}

/// Whether `name` is a surname made of this tongue's roots.
pub(crate) fn splits(tongue: Tongue, name: &str) -> bool {
    family_roots(tongue, name).is_some()
}

/// A new surname from the first part of `first` and the ending of `second`;
/// none when either does not split, or the join is no new clean name.
pub(crate) fn hybrid(tongue: Tongue, first: &str, second: &str) -> Option<String> {
    let (head, _) = family_roots(tongue, first)?;
    let (_, tail) = family_roots(tongue, second)?;
    let out = capital(format!("{}{}", head.word, tail.word));
    (!repeats(head, tail) && usable(tongue, &out) && out != first && out != second).then_some(out)
}

/// The name of a town or warren of this folk, drawn from `seed`; a blocked
/// hit draws again from a seed made from it.
pub fn place(tongue: Tongue, seed: u64) -> String {
    place_avoiding(tongue, seed, |_| false)
}

/// Like [`place`], and a name for which `taken` is true is drawn again the
/// same way, so no two places of a world share a name.
pub fn place_avoiding(tongue: Tongue, seed: u64, taken: impl Fn(&str) -> bool) -> String {
    (0..)
        .map(|attempt| Rng::mixed(hash(seed, 10, attempt, 0)))
        .map(|mut rng| place_once(tongue, &mut rng, false))
        .find(|name| !blocked(name) && !taken(name))
        .expect("some name is clean")
}

/// The whole name of a realm of this folk ("Realm of Eichenland").
pub fn realm(tongue: Tongue, seed: u64) -> String {
    realm_avoiding(tongue, seed, |_| false)
}

/// Like [`realm`], and a name for which `taken` is true is drawn again the
/// same way, so no two realms of a world share a name.
pub fn realm_avoiding(tongue: Tongue, seed: u64, taken: impl Fn(&str) -> bool) -> String {
    let of = tongue.lang().realm_of;
    (0..)
        .map(|attempt| Rng::mixed(hash(seed, 12, attempt, 0)))
        .map(|mut rng| format!("{of} {}", place_once(tongue, &mut rng, true)))
        .find(|name| !blocked(name) && !taken(name))
        .expect("some name is clean")
}

/// What `name` means, as the meanings of its roots in order ("old ruler").
/// Goblin names are plain English and have none.
pub fn meaning(tongue: Tongue, role: Role, name: &str) -> Option<String> {
    if tongue == Tongue::Goblin {
        return None;
    }
    let lang = tongue.lang();
    let (heads, tails) = match role {
        Role::Given(sex) => (lang.given_heads, tails_of(lang, sex)),
        Role::Family => (lang.land_heads, lang.family),
        Role::Place => (lang.land_heads, lang.place),
        Role::Realm => (lang.land_heads, lang.realm),
    };
    let lower = name.to_ascii_lowercase();
    if heads.is_empty() {
        return tails
            .iter()
            .find(|t| t.word == lower)
            .map(|t| t.mean.to_owned());
    }
    heads.iter().find_map(|h| {
        let rest = lower.strip_prefix(h.word)?;
        let tail = tails.iter().find(|t| t.word == rest)?;
        Some(format!("{} {}", h.mean, tail.mean))
    })
}

/// What a realm's whole name means, leaving out the "Realm of".
pub fn realm_meaning(tongue: Tongue, name: &str) -> Option<String> {
    let rest = name.strip_prefix(tongue.lang().realm_of)?.trim_start();
    meaning(tongue, Role::Realm, rest)
}

/// The elvish name of the First Star.
pub fn first_star() -> String {
    capital(format!("{}{}", elf::ANI.word, elf::SYLU.word))
}

/// What [`first_star`] means.
pub fn first_star_meaning() -> String {
    format!("{} {}", elf::ANI.mean, elf::SYLU.mean)
}

/// Every root word of every tongue, for the tests of the blocked list.
#[cfg(test)]
pub(crate) fn all_root_words() -> Vec<String> {
    let mut out = Vec::new();
    for tongue in Tongue::ALL {
        let lang = tongue.lang();
        for list in [
            lang.given_heads,
            lang.land_heads,
            lang.male,
            lang.female,
            lang.family,
            lang.place,
            lang.realm,
        ] {
            out.extend(list.iter().map(|root| root.word.to_owned()));
        }
    }
    out.extend(goblin::all_words().map(str::to_ascii_lowercase));
    out.push(elf::ANI.word.to_owned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: u64 = 20_000;

    /// Every join the generators can make, one tongue at a time.
    fn assert_clean(tongue: Tongue) {
        let mut rng = Rng::new(7 + tongue as u64);
        for i in 0..SAMPLE {
            let family = family(tongue, &mut rng);
            for sex in [Sex::Female, Sex::Male] {
                let given = given(tongue, &mut rng, sex, &family);
                assert!(!blocked(&format!("{given} {family}")), "{given} {family}");
                assert!(!blocked(&format!("{family}{given}")));
                assert!(!blocked(&format!("{given}{family}")));
            }
            let town = place(tongue, i);
            let land = realm(tongue, i);
            assert!(!blocked(&town) && !blocked(&land), "{town} {land}");
            assert!(!blocked(&format!("{land}{town}")), "{land}{town}");
        }
    }

    #[test]
    fn the_first_star_is_named_from_elvish_roots() {
        assert_eq!(first_star_meaning(), "first star");
        assert!(crate::FIRST_STAR_TITLE.starts_with(&first_star()));
        assert!(!blocked(&first_star()));
    }

    #[test]
    fn men_names_hold_no_blocked_term() {
        assert_clean(Tongue::Men);
    }

    #[test]
    fn elf_names_hold_no_blocked_term() {
        assert_clean(Tongue::Elf);
    }

    #[test]
    fn dwarf_names_hold_no_blocked_term() {
        assert_clean(Tongue::Dwarf);
    }

    #[test]
    fn orc_names_hold_no_blocked_term() {
        assert_clean(Tongue::Orc);
    }

    #[test]
    fn goblin_names_hold_no_blocked_term() {
        assert_clean(Tongue::Goblin);
    }

    #[test]
    fn demon_names_hold_no_blocked_term() {
        assert_clean(Tongue::Demon);
    }

    #[test]
    fn wildblood_names_hold_no_blocked_term() {
        for tongue in [Tongue::Stag, Tongue::Hare, Tongue::Boar] {
            assert_clean(tongue);
        }
    }

    #[test]
    fn every_goblin_word_passes_on_its_own() {
        let bad: Vec<_> = goblin::all_words().filter(|w| blocked(w)).collect();
        assert!(bad.is_empty(), "goblin words {bad:?}");
    }

    #[test]
    fn a_blocked_draw_is_drawn_again_from_the_same_stream() {
        let mut hits = 0;
        for tongue in Tongue::ALL {
            for seed in 0..200_000u64 {
                let raw = family_once(tongue, &mut Rng::new(seed));
                if !blocked(&raw) {
                    continue;
                }
                hits += 1;
                let (a, b) = (
                    family(tongue, &mut Rng::new(seed)),
                    family(tongue, &mut Rng::new(seed)),
                );
                assert_eq!(a, b, "the redraw is deterministic");
                assert!(!blocked(&a));
                assert_ne!(a, raw);
                break;
            }
        }
        assert!(hits > 0, "no tongue can spell a blocked term to test with");
    }

    #[test]
    fn a_hybrid_takes_the_first_part_of_one_surname_and_the_ending_of_the_other() {
        let join = |a, b| hybrid(Tongue::Men, a, b);
        assert_eq!(join("Silverberg", "Steinhof").as_deref(), Some("Silverhof"));
        assert_eq!(join("Steinhof", "Silverberg").as_deref(), Some("Steinberg"));
        assert_eq!(join("Silverberg", "Silverhof"), None, "one of the two");
        assert_eq!(join("Silverhof", "Silverberg"), None, "one of the two");
        assert_eq!(join("Silverberg", "Oldname"), None);
        assert_eq!(join("Oldname", "Silverberg"), None);
        assert_eq!(join("Wildberg", "Steinwood").as_deref(), Some("Wildwood"));
        assert_eq!(join("Woodberg", "Steinwood"), None, "no such first part");
        assert_eq!(join("Silverberg", "Steinberg"), None, "one of the two");
        assert_eq!(hybrid(Tongue::Goblin, "Mudfoot", "Ratpot"), None);
    }

    #[test]
    fn no_hybrid_says_the_same_root_twice() {
        let mut held_back = 0;
        for tongue in Tongue::ALL.into_iter().filter(|&t| t != Tongue::Goblin) {
            let lang = tongue.lang();
            let name = |h: &Root, t: &Root| capital(format!("{}{}", h.word, t.word));
            for head in lang.land_heads {
                for tail in lang.family.iter().filter(|t| repeats(head, t)) {
                    let first = lang.family.iter().find(|t| !repeats(head, t));
                    let second = lang.land_heads.iter().find(|h| !repeats(h, tail));
                    if let (Some(a), Some(b)) = (first, second) {
                        held_back += 1;
                        assert_eq!(hybrid(tongue, &name(head, a), &name(b, tail)), None);
                    }
                }
            }
        }
        assert!(held_back > 0, "no tongue has a repeating pair to test with");
    }

    #[test]
    fn no_hybrid_holds_a_blocked_term() {
        let mut held_back = 0;
        for tongue in Tongue::ALL.into_iter().filter(|&t| t != Tongue::Goblin) {
            let lang = tongue.lang();
            for head in lang.land_heads {
                for tail in lang.family {
                    let joined = capital(format!("{}{}", head.word, tail.word));
                    if !blocked(&joined) {
                        continue;
                    }
                    held_back += 1;
                    let first = lang
                        .family
                        .iter()
                        .map(|t| capital(format!("{}{}", head.word, t.word)))
                        .find(|n| !blocked(n));
                    let second = lang
                        .land_heads
                        .iter()
                        .map(|h| capital(format!("{}{}", h.word, tail.word)))
                        .find(|n| !blocked(n));
                    if let (Some(a), Some(b)) = (first, second) {
                        assert_eq!(hybrid(tongue, &a, &b), None);
                    }
                }
            }
        }
        assert!(
            held_back > 0,
            "no tongue can spell a blocked term to test with"
        );
    }

    #[test]
    fn every_surname_of_every_tongue_has_a_first_name_for_both_sexes() {
        for tongue in Tongue::ALL {
            let lang = tongue.lang();
            for head in lang.land_heads {
                for tail in lang.family.iter().filter(|t| !repeats(head, t)) {
                    let name = capital(format!("{}{}", head.word, tail.word));
                    assert!(
                        blocked(&name) || nameable(tongue, &name),
                        "{tongue:?} {name}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_surname_that_no_first_name_joins_does_not_hang() {
        let held = "Bogden";
        assert!(!blocked(held) && !nameable(Tongue::Boar, held));
        let name = given(Tongue::Boar, &mut Rng::new(1), Sex::Female, held);
        assert!(!blocked(&name));
    }

    #[test]
    fn an_unused_surname_is_drawn_until_none_is_left() {
        let all = families(Tongue::Boar);
        let mut taken: HashSet<String> = ["Elsewhere".to_owned()].into();
        let mut rng = Rng::new(1);
        for _ in 0..all.len() {
            let name = family_unused(Tongue::Boar, &mut rng, &all, &taken);
            assert!(taken.insert(name));
        }
        let spare = family_unused(Tongue::Boar, &mut rng, &all, &taken);
        assert!(taken.contains(&spare));
    }

    #[test]
    fn a_given_name_that_joins_into_a_blocked_term_is_drawn_again() {
        let held = family_once(Tongue::Men, &mut Rng::new(1));
        let mut redrawn = 0;
        for seed in 0..50_000u64 {
            let raw = given_once(Tongue::Men, &mut Rng::new(seed), Sex::Male);
            if blocked(&format!("{raw}{held}")) || blocked(&format!("{held}{raw}")) {
                let got = given(Tongue::Men, &mut Rng::new(seed), Sex::Male, &held);
                assert!(!blocked(&format!("{got}{held}")));
                assert_ne!(got, raw);
                redrawn += 1;
            }
        }
        let tricky = "Ass";
        let mut rng = Rng::new(3);
        let got = given(Tongue::Men, &mut rng, Sex::Male, tricky);
        assert!(!blocked(&format!("{got}{tricky}")));
        let _ = redrawn;
    }

    #[test]
    fn a_taken_name_is_drawn_again_the_same_way_every_time() {
        for tongue in Tongue::ALL {
            let first = realm(tongue, 5);
            let again = realm_avoiding(tongue, 5, |n| n == first);
            assert_ne!(again, first);
            assert_eq!(again, realm_avoiding(tongue, 5, |n| n == first));
            let town = place(tongue, 5);
            let other = place_avoiding(tongue, 5, |n| n == town);
            assert_ne!(other, town);
            assert_eq!(other, place_avoiding(tongue, 5, |n| n == town));
            assert_eq!(realm_avoiding(tongue, 5, |_| false), first);
        }
    }

    #[test]
    fn every_rooted_tongue_has_ten_or_more_realm_endings() {
        for tongue in Tongue::ALL.into_iter().filter(|&t| t != Tongue::Goblin) {
            assert!(tongue.lang().realm.len() >= 10, "{tongue:?}");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_names() {
        for tongue in Tongue::ALL {
            assert_eq!(place(tongue, 9), place(tongue, 9));
            assert_eq!(realm(tongue, 9), realm(tongue, 9));
            let a = given(tongue, &mut Rng::new(4), Sex::Female, "X");
            assert_eq!(a, given(tongue, &mut Rng::new(4), Sex::Female, "X"));
        }
    }

    #[test]
    fn no_two_roots_make_the_same_word_with_different_meanings() {
        for tongue in Tongue::ALL.into_iter().filter(|&t| t != Tongue::Goblin) {
            let lang = tongue.lang();
            let sets = [
                (lang.given_heads, lang.male),
                (lang.given_heads, lang.female),
                (lang.land_heads, lang.family),
                (lang.land_heads, lang.place),
                (lang.land_heads, lang.realm),
            ];
            for (heads, tails) in sets {
                let mut seen = std::collections::HashMap::new();
                for h in heads {
                    for t in tails.iter().filter(|t| !repeats(h, t)) {
                        let word = format!("{}{}", h.word, t.word);
                        let means = format!("{} {}", h.mean, t.mean);
                        let old = seen.insert(word.clone(), means.clone());
                        assert!(old.is_none_or(|o| o == means), "{tongue:?} {word}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_name_in_a_rooted_tongue_shows_its_meaning() {
        for tongue in Tongue::ALL.into_iter().filter(|&t| t != Tongue::Goblin) {
            let mut rng = Rng::new(5);
            for i in 0..300u64 {
                let sex = if i % 2 == 0 { Sex::Male } else { Sex::Female };
                let name = given(tongue, &mut rng, sex, "");
                assert!(meaning(tongue, Role::Given(sex), &name).is_some(), "{name}");
                let name = family(tongue, &mut rng);
                assert!(meaning(tongue, Role::Family, &name).is_some(), "{name}");
                let name = place(tongue, i);
                assert!(meaning(tongue, Role::Place, &name).is_some(), "{name}");
                let name = realm(tongue, i);
                assert!(realm_meaning(tongue, &name).is_some(), "{name}");
            }
        }
        assert_eq!(meaning(Tongue::Goblin, Role::Family, "Mudfoot"), None);
    }

    #[test]
    fn a_name_says_what_its_roots_mean() {
        assert_eq!(
            meaning(Tongue::Men, Role::Given(Sex::Male), "Aldric").as_deref(),
            Some("old ruler")
        );
        assert_eq!(
            meaning(Tongue::Men, Role::Family, "Steinhof").as_deref(),
            Some("stone farmstead")
        );
        assert_eq!(meaning(Tongue::Men, Role::Family, "Zzz"), None);
    }

    #[test]
    fn women_end_on_a_vowel_and_men_on_a_consonant_in_the_rooted_tongues() {
        for tongue in Tongue::ALL.into_iter().filter(|&t| t != Tongue::Goblin) {
            let mut rng = Rng::new(2);
            for _ in 0..500 {
                for (sex, vowel) in [(Sex::Female, true), (Sex::Male, false)] {
                    let name = given(tongue, &mut rng, sex, "");
                    let last = name.chars().last().unwrap();
                    assert_eq!("aeiou".contains(last), vowel, "{tongue:?} {name}");
                }
            }
        }
    }

    #[test]
    fn names_are_ascii_letters_and_spaces_with_a_capital() {
        for tongue in Tongue::ALL {
            let mut rng = Rng::new(1);
            for i in 0..300u64 {
                let all = [
                    given(tongue, &mut rng, Sex::Male, ""),
                    family(tongue, &mut rng),
                    place(tongue, i),
                    realm(tongue, i),
                ];
                for n in all {
                    assert!(
                        n.chars().all(|c| c.is_ascii_alphabetic() || c == ' '),
                        "{n}"
                    );
                    assert!(n.starts_with(|c: char| c.is_ascii_uppercase()), "{n}");
                }
            }
        }
    }

    #[test]
    fn no_tongue_uses_words_from_the_black_speech() {
        const NOT_OURS: [&str; 14] = [
            "nazg", "durb", "gimb", "thrak", "burz", "ghash", "uruk", "krimp", "snaga", "agh",
            "lug", "skai", "khuz", "khaz",
        ];
        for tongue in Tongue::ALL {
            let lang = tongue.lang();
            for list in [
                lang.given_heads,
                lang.land_heads,
                lang.male,
                lang.female,
                lang.family,
                lang.place,
                lang.realm,
            ] {
                for root in list {
                    assert!(
                        !NOT_OURS.iter().any(|n| root.word.contains(n)),
                        "{}",
                        root.word
                    );
                }
            }
        }
    }
}
