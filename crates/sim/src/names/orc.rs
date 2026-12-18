//! Orcs: an invented tongue, blunt and guttural.

use super::{Lang, Root, r};

const HEADS: &[Root] = &[
    r("grak", "blood"),
    r("hurm", "fist"),
    r("krosh", "skull"),
    r("mag", "strong"),
    r("vrog", "charge"),
    r("brug", "hide"),
    r("rukk", "tusk"),
    r("nogg", "club"),
    r("yarg", "scream"),
    r("dorg", "boar"),
];

pub(super) static LANG: Lang = Lang {
    given_heads: HEADS,
    land_heads: HEADS,
    male: &[
        r("ak", "hunter"),
        r("ok", "breaker"),
        r("rek", "slayer"),
        r("mak", "eater"),
        r("nak", "runner"),
        r("bak", "biter"),
    ],
    female: &[
        r("gra", "mother"),
        r("ka", "huntress"),
        r("na", "runner"),
        r("sha", "claw"),
        r("ma", "biter"),
    ],
    family: &[
        r("gash", "band"),
        r("mok", "pack"),
        r("skar", "scar"),
        r("vrek", "horde"),
        r("hok", "hill"),
    ],
    place: &[
        r("hok", "hill"),
        r("bar", "pen"),
        r("gash", "camp"),
        r("skar", "cliff"),
        r("gor", "gorge"),
    ],
    realm: &[
        r("ragg", "horde-land"),
        r("grosh", "host"),
        r("hurg", "war-land"),
        r("gruum", "clan-land"),
        r("skrag", "crag-land"),
        r("nurg", "pit-land"),
        r("bolzug", "war-camp"),
        r("dregg", "scrap-land"),
        r("morag", "blood-land"),
        r("zorg", "wasteland"),
    ],
    realm_of: "Realm of",
};
