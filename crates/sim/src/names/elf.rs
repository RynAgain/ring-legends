//! Elves: an invented tongue of soft, vowel-rich roots.

use super::{Lang, Root, r};

const HEADS: &[Root] = &[
    r("sylu", "star"),
    r("aveli", "river"),
    r("oreya", "dawn"),
    r("fenae", "leaf"),
    r("ysara", "moon"),
    r("ilevi", "song"),
    r("naeli", "rain"),
    r("shaeli", "wind"),
    r("eshae", "dusk"),
    r("lysae", "willow"),
    r("miyra", "dream"),
    r("seliu", "summer"),
    r("ayeli", "spring"),
    r("hylae", "winter"),
    r("orasu", "autumn"),
    r("faelu", "bird"),
    r("nyvae", "deer"),
    r("aelu", "light"),
    r("sinae", "mist"),
    r("imae", "memory"),
];

pub(super) static LANG: Lang = Lang {
    given_heads: HEADS,
    land_heads: HEADS,
    male: &[
        r("orel", "keeper"),
        r("avil", "walker"),
        r("ysen", "singer"),
        r("uvan", "friend"),
        r("ethal", "wise one"),
        r("olis", "dreamer"),
        r("ainer", "rider"),
    ],
    female: &[
        r("ira", "voice"),
        r("ysa", "gift"),
        r("eva", "blossom"),
        r("olei", "dancer"),
        r("ilae", "kin"),
        r("una", "keeper"),
        r("ethe", "wise one"),
    ],
    family: &[
        r("vinae", "grove"),
        r("sorae", "hall"),
        r("aluen", "pool"),
        r("velis", "home"),
        r("mirae", "bough"),
        r("ossel", "hill"),
        r("ethys", "ford"),
    ],
    place: &[
        r("vinae", "grove"),
        r("sorae", "hall"),
        r("aluen", "pool"),
        r("velis", "home"),
        r("mirae", "bough"),
        r("ossel", "hill"),
        r("ethys", "ford"),
    ],
    realm: &[r("oraen", "realm"), r("sillae", "wood"), r("avaen", "vale")],
    realm_of: "Realm of",
};
