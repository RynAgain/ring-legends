//! Demons: an invented dark tongue of the underworld, harsh and heavy. It
//! shares nothing with Tolkien's Black Speech but a harshness of sound.

use super::{Lang, Root, r};

const HEADS: &[Root] = &[
    r("ghurz", "grave"),
    r("khorv", "blood"),
    r("zakhr", "night"),
    r("ashkel", "ember"),
    r("urzak", "void"),
    r("vokhr", "hunger"),
    r("zhurn", "rot"),
    r("ghesk", "bone"),
    r("zhakh", "cinder"),
    r("okhr", "oath"),
    r("ulzh", "ruin"),
    r("kharg", "chain"),
    r("ashvor", "throne"),
    r("gharr", "maw"),
    r("ezkh", "wound"),
];

pub(super) static LANG: Lang = Lang {
    given_heads: HEADS,
    land_heads: HEADS,
    male: &[
        r("ug", "bound"),
        r("ul", "sovereign"),
        r("ukh", "scourge"),
        r("azh", "burner"),
        r("orth", "devourer"),
        r("ezh", "whisperer"),
    ],
    female: &[
        r("uga", "bound"),
        r("ula", "sovereign"),
        r("ekha", "scourge"),
        r("azha", "burner"),
        r("orsa", "devourer"),
        r("ezha", "whisperer"),
    ],
    family: &[
        r("zhul", "pit"),
        r("ghar", "hold"),
        r("khur", "gate"),
        r("uzh", "hall"),
    ],
    place: &[
        r("zhul", "pit"),
        r("ghar", "hold"),
        r("khur", "gate"),
        r("uzh", "hall"),
    ],
    realm: &[
        r("kharaz", "dominion"),
        r("urzhol", "empire"),
        r("ashgur", "abyss"),
        r("morzul", "ruin"),
        r("vhaal", "throne-land"),
        r("szarok", "furnace"),
        r("nekhar", "pale waste"),
        r("oruzh", "burning plain"),
        r("tharaz", "dread reach"),
        r("drazhul", "pit-realm"),
    ],
    realm_of: "Realm of",
};
