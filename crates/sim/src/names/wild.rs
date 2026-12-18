//! Wildblood: one small tongue per stock, near the sounds of the animal kin.

use super::{Lang, r};

pub(super) static STAG: Lang = Lang {
    given_heads: STAG_HEADS,
    land_heads: STAG_HEADS,
    male: &[
        r("orn", "horn"),
        r("ar", "leaper"),
        r("eth", "watcher"),
        r("aul", "caller"),
    ],
    female: &[
        r("ia", "doe"),
        r("ena", "calm one"),
        r("ora", "caller"),
        r("ile", "leaf-fall"),
    ],
    family: &[
        r("hallow", "glade"),
        r("rill", "stream"),
        r("wyn", "bough"),
        r("barrow", "hill"),
    ],
    place: &[
        r("hallow", "glade"),
        r("rill", "stream"),
        r("wyn", "bough"),
        r("barrow", "hill"),
    ],
    realm: &[
        r("weald", "forest-realm"),
        r("holt", "wood-realm"),
        r("shaw", "small wood"),
        r("hanger", "hillside wood"),
        r("frith", "woodland"),
        r("coombe", "wooded valley"),
        r("brake", "thicket-land"),
        r("dingle", "wooded dell"),
        r("hurst", "wooded hill"),
        r("copse", "small wood"),
    ],
    realm_of: "Realm of",
};

const STAG_HEADS: &[super::Root] = &[
    r("hollo", "holly"),
    r("morra", "moss"),
    r("dewen", "dew"),
    r("antar", "antler"),
    r("ferrow", "fern"),
    r("aldra", "alder"),
    r("oram", "dawn"),
    r("brenna", "bracken"),
    r("wynd", "wind"),
];

pub(super) static HARE: Lang = Lang {
    given_heads: HARE_HEADS,
    land_heads: HARE_HEADS,
    male: &[
        r("ik", "runner"),
        r("ek", "jumper"),
        r("op", "sprinter"),
        r("iz", "nibbler"),
        r("at", "dodger"),
    ],
    female: &[
        r("ita", "runner"),
        r("eka", "jumper"),
        r("opa", "sprinter"),
        r("iza", "nibbler"),
        r("ata", "dodger"),
    ],
    family: &[
        r("furrow", "field-row"),
        r("tuft", "grass tuft"),
        r("mound", "mound"),
        r("dell", "dell"),
    ],
    place: &[
        r("furrow", "field-row"),
        r("tuft", "grass tuft"),
        r("mound", "mound"),
        r("dell", "dell"),
    ],
    realm: &[
        r("leas", "meadows"),
        r("downs", "high meadows"),
        r("wold", "open upland"),
        r("mead", "meadow"),
        r("croft", "field-land"),
        r("garth", "enclosed field"),
        r("ley", "pasture"),
        r("sward", "grassland"),
        r("fallow", "resting field"),
        r("pasture", "grazing land"),
    ],
    realm_of: "Realm of",
};

const HARE_HEADS: &[super::Root] = &[
    r("fid", "swift"),
    r("pim", "clover"),
    r("tek", "burrow"),
    r("zel", "wheat"),
    r("kip", "hop"),
    r("lev", "leaf"),
    r("wib", "twitch"),
    r("tam", "meadow"),
    r("dez", "dart"),
];

pub(super) static BOAR: Lang = Lang {
    given_heads: BOAR_HEADS,
    land_heads: BOAR_HEADS,
    male: &[
        r("ugh", "digger"),
        r("orm", "charger"),
        r("ogg", "bulk"),
        r("ump", "shover"),
        r("urr", "rumbler"),
    ],
    female: &[
        r("ugha", "digger"),
        r("orma", "charger"),
        r("ogga", "bulk"),
        r("umpa", "shover"),
        r("urra", "rumbler"),
    ],
    family: &[
        r("wallow", "mud pool"),
        r("thicket", "thicket"),
        r("mire", "mire"),
        r("scrub", "scrub"),
    ],
    place: &[
        r("wallow", "mud pool"),
        r("thicket", "thicket"),
        r("mire", "mire"),
        r("scrub", "scrub"),
    ],
    realm: &[
        r("fen", "fen"),
        r("heath", "heath"),
        r("carr", "boggy wood"),
        r("moss", "bog"),
        r("moor", "moor"),
        r("slough", "mud-land"),
        r("tarn", "pool-land"),
        r("dene", "wooded valley"),
        r("wash", "flooded land"),
        r("sedge", "sedge-land"),
    ],
    realm_of: "Realm of",
};

const BOAR_HEADS: &[super::Root] = &[
    r("bram", "bramble"),
    r("gors", "gorse"),
    r("tusk", "tusk"),
    r("mast", "acorns"),
    r("root", "root"),
    r("mudd", "mud"),
    r("burr", "bristle"),
];
