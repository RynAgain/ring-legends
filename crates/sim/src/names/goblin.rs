//! Goblins: crude plain English from short hand-written lists. Nasty and
//! funny, never a slur and never aimed at a real group. The lists stay
//! short and every word is checked against the blocked terms by a test.

use super::{Lang, Root, capital, pick, r};
use crate::Rng;

const fn w(word: &'static str) -> Root {
    r(word, "")
}

const MALE: &[Root] = &[
    w("grub"),
    w("snag"),
    w("nib"),
    w("wort"),
    w("mudge"),
    w("gunk"),
    w("crud"),
    w("spud"),
    w("scab"),
    w("slop"),
    w("muck"),
    w("gob"),
    w("nub"),
    w("bogey"),
    w("stink"),
    w("sludge"),
    w("gristle"),
    w("scrap"),
    w("snot"),
    w("mold"),
    w("wart"),
    w("drip"),
    w("fester"),
    w("lump"),
    w("smudge"),
    w("pong"),
    w("dreg"),
    w("snivel"),
    w("tripe"),
];

const FEMALE: &[Root] = &[
    w("mags"),
    w("mildew"),
    w("drizzle"),
    w("pickle"),
    w("slime"),
    w("nettle"),
    w("tatty"),
    w("mucky"),
    w("bilge"),
    w("crumb"),
    w("dribble"),
    w("mizzle"),
    w("scrabble"),
    w("lardy"),
];

/// What a goblin is nicknamed for, then what it does or is.
const NICK_HEADS: &[Root] = &[
    w("tooth"),
    w("toe"),
    w("mud"),
    w("snot"),
    w("rat"),
    w("bone"),
    w("ditch"),
    w("slime"),
    w("fart"),
    w("belly"),
    w("nose"),
    w("rot"),
    w("mold"),
    w("bog"),
    w("gut"),
    w("scab"),
    w("sludge"),
    w("dung"),
    w("spit"),
    w("flea"),
    w("maggot"),
    w("mildew"),
    w("boot"),
    w("sock"),
    w("puddle"),
    w("gravy"),
    w("cabbage"),
    w("stew"),
    w("cheese"),
    w("onion"),
];

const NICK_TAILS: &[Root] = &[
    w("rot"),
    w("foot"),
    w("bucket"),
    w("licker"),
    w("gnaw"),
    w("chewer"),
    w("picker"),
    w("breath"),
    w("bottom"),
    w("snout"),
    w("belch"),
    w("muncher"),
    w("stew"),
    w("grub"),
    w("guts"),
    w("pit"),
    w("pot"),
    w("slurp"),
    w("scratcher"),
    w("sniffer"),
    w("gobbler"),
    w("wallow"),
    w("dribble"),
    w("boil"),
];

const ADJECTIVES: &[Root] = &[
    w("Gnawed"),
    w("Rotten"),
    w("Soggy"),
    w("Mouldy"),
    w("Stinking"),
    w("Damp"),
    w("Crooked"),
    w("Broken"),
    w("Boiled"),
    w("Spoiled"),
    w("Slimy"),
    w("Chewed"),
    w("Leaky"),
    w("Lumpy"),
    w("Rusty"),
    w("Cracked"),
    w("Oily"),
    w("Sticky"),
    w("Squashed"),
    w("Burnt"),
];

const THINGS: &[Root] = &[
    w("Bone"),
    w("Boot"),
    w("Tooth"),
    w("Pot"),
    w("Bucket"),
    w("Cheese"),
    w("Cabbage"),
    w("Rat"),
    w("Sock"),
    w("Puddle"),
    w("Gutter"),
    w("Toad"),
    w("Spoon"),
    w("Kettle"),
    w("Candle"),
    w("Barrel"),
    w("Ladle"),
    w("Trough"),
    w("Crust"),
    w("Stew"),
];

const FILTH: &[Root] = &[
    w("Mud"),
    w("Muck"),
    w("Slime"),
    w("Rat"),
    w("Bone"),
    w("Stink"),
    w("Rot"),
    w("Dung"),
    w("Snot"),
    w("Bog"),
    w("Porridge"),
    w("Gunk"),
];

const HOLES: &[Root] = &[
    w("hole"),
    w("pit"),
    w("den"),
    w("heap"),
    w("Hollow"),
    w("Burrow"),
    w("Midden"),
    w("Dump"),
    w("Sump"),
    w("Warren"),
];

pub(super) static LANG: Lang = Lang {
    given_heads: &[],
    land_heads: NICK_HEADS,
    male: MALE,
    female: FEMALE,
    family: NICK_TAILS,
    place: &[],
    realm: &[],
    realm_of: "Warrens of the",
};

/// A warren: a rotten thing ("Gnawed Bone") or a filthy hole ("Mudhole",
/// "Rat Midden").
pub(super) fn warren(rng: &mut Rng) -> String {
    if rng.chance(0.5) {
        let adjective = pick(rng, ADJECTIVES).word;
        return format!("{adjective} {}", pick(rng, THINGS).word);
    }
    let filth = pick(rng, FILTH).word;
    let hole = pick(rng, HOLES).word;
    if hole.starts_with(|c: char| c.is_ascii_uppercase()) {
        format!("{filth} {hole}")
    } else {
        capital(format!("{filth}{hole}"))
    }
}

/// Every word on the lists, for the test that checks each one.
#[cfg(test)]
pub(super) fn all_words() -> impl Iterator<Item = &'static str> {
    [
        MALE, FEMALE, NICK_HEADS, NICK_TAILS, ADJECTIVES, THINGS, FILTH, HOLES,
    ]
    .into_iter()
    .flatten()
    .map(|root| root.word)
}
