//! Item sprites: a 12x12 picture per kind, drawn two pixels to a dot, so
//! each fills about 24 of the tile's 32 pixels. Up to three of a kind-mix
//! on one tile are drawn as a small stack.

use super::pixel::{goods_color, mix, scale};
use super::wood;
use super::{ItemLook, Rgb};
use sim::{ItemKind, MaterialId, Quality, material};

/// Dots to a side of a picture.
const DOTS: i32 = 12;
/// Where the picture's corner sits in the tile, in pixels.
const ORIGIN: i32 = 4;

const OUTLINE: Rgb = [20, 18, 16];
const GOLD: Rgb = [214, 170, 50];
const SPARKLE: Rgb = [255, 250, 220];

/// One picture, a letter per dot. `m`, `l` and `d` are the material mid,
/// light and dark; `k` is the outline; `w`/`W` wood; `s` string; `p` paper;
/// `v` and `u` a wet cover; `b` water; `r` red cloth; `g` gold; `f` feather; `.` is empty.
type Art = [&'static str; 12];

fn art(kind: ItemKind) -> Art {
    match kind {
        ItemKind::Chair => [
            ".kk.........",
            ".kmk........",
            ".kmk........",
            ".kmk........",
            ".kmk........",
            ".kmkkkkkkk..",
            ".kmmmmmmmmk.",
            ".kllllllllk.",
            ".kkkkkkkkkk.",
            ".kmk....kmk.",
            ".kmk....kmk.",
            ".kkk....kkk.",
        ],
        ItemKind::Table => [
            "............",
            "............",
            "kkkkkkkkkkkk",
            "kllllllllllk",
            "kmmmmmmmmmmk",
            "kkkkkkkkkkkk",
            ".kmk....kmk.",
            ".kmk....kmk.",
            ".kmk....kmk.",
            ".kmk....kmk.",
            ".kkk....kkk.",
            "............",
        ],
        ItemKind::Bed => [
            "............",
            ".kk.........",
            ".kmk........",
            ".kmkkkkkkk..",
            ".kmkppprrrk.",
            ".kmkppprrrk.",
            ".kmkrrrrrrk.",
            ".kmmmmmmmmk.",
            ".kmkkkkkkkk.",
            ".kmk....kmk.",
            ".kkk....kkk.",
            "............",
        ],
        ItemKind::Coffin => [
            "............",
            "...kkkkkk...",
            "..kllllllk..",
            ".kmmmmmmmmk.",
            ".kmkkkkkkmk.",
            ".kmmmkkmmmk.",
            "..kmmkkmmk..",
            "..kmmkkmmk..",
            "...kmmmmk...",
            "...kddddk...",
            "...kkkkkk...",
            "............",
        ],
        ItemKind::Statue => [
            "....kkkk....",
            "...kllmdk...",
            "...kmmddk...",
            "..kkkmdkkk..",
            ".klmmmmmmdk.",
            ".kmkmmmdkdk.",
            ".kmklmmdkdk.",
            "..k.kmmdkk..",
            "...kllmddk..",
            "..kkkkkkkkk.",
            "..klmmmmmdk.",
            "..kkkkkkkkk.",
        ],
        ItemKind::Chest => [
            "............",
            "............",
            ".kkkkkkkkkk.",
            "kllklllkllmk",
            "kmmkmmmkmmmk",
            "kmmkmggkmmdk",
            "kkkkkggkkkkk",
            "kmmkmkkkmmdk",
            "kmmkmmmkmmdk",
            "kddkdddkdddk",
            "kkkkkkkkkkkk",
            "............",
        ],
        ItemKind::Wardrobe => [
            ".kkkkkkkkkk.",
            ".kllllllllk.",
            ".kkkkkkkkkk.",
            "..klmkklmk..",
            "..kmmkkmmk..",
            "..kmmkkmmk..",
            "..kmggggmk..",
            "..kmmkkmmk..",
            "..kmmkkmmk..",
            "..kmdkkmdk..",
            "..kkkkkkkk..",
            "..kk....kk..",
        ],
        ItemKind::Barrel => [
            "............",
            "...kkkkkk...",
            "..kmmmmmmk..",
            ".kmmllllmmk.",
            ".kssssssssk.",
            ".kmllllllmk.",
            ".kmllllllmk.",
            ".kmllllllmk.",
            ".kssssssssk.",
            ".kmmllllmmk.",
            "..kmmmmmmk..",
            "...kkkkkk...",
        ],
        ItemKind::Pick => [
            "............",
            "..kkkkkkkk..",
            ".kmllllllmk.",
            "kmmkkkkkkmmk",
            "kmk.kwwk.kmk",
            "kk..kwwk..kk",
            "....kwWk....",
            "....kwWk....",
            "....kwWk....",
            "....kwWk....",
            "....kwwk....",
            "....kkkk....",
        ],
        ItemKind::Mechanism => [
            "....kkkk....",
            "..k.kmmk.k..",
            ".kmkkllkkmk.",
            ".kmmmllmmmk.",
            "kkmmkkkkmmkk",
            "kmmmk..kmmmk",
            "kmmmk..kmmmk",
            "kkmmkkkkmmkk",
            ".kmmmmmmmmk.",
            ".kmkkmmkkmk.",
            "..k.kmmk.k..",
            "....kkkk....",
        ],
        ItemKind::Axe => [
            "............",
            "......kkk...",
            "....kkmmmk..",
            "...kmmmllmk.",
            "...kmmmllmk.",
            "...kmmmkkk..",
            "....kwwk....",
            "....kwWk....",
            "....kwWk....",
            "....kwWk....",
            "....kwwk....",
            "....kkkk....",
        ],
        ItemKind::Stool => [
            "............",
            "............",
            "............",
            "............",
            ".kkkkkkkkkk.",
            "kllllllllllk",
            "kmmmmmmmmmmk",
            ".kkkkkkkkkk.",
            "..kmk..kmk..",
            "..kmk..kmk..",
            "..kmk..kmk..",
            "..kkk..kkk..",
        ],
        ItemKind::Ladder => [
            "..kmk..kmk..",
            "..kllllllk..",
            "..kmk..kmk..",
            "..kmk..kmk..",
            "..kllllllk..",
            "..kmk..kmk..",
            "..kmk..kmk..",
            "..kllllllk..",
            "..kmk..kmk..",
            "..kmk..kmk..",
            "..kllllllk..",
            "..kkk..kkk..",
        ],
        ItemKind::Drum => [
            "............",
            "..kkkkkkkk..",
            ".kppppppppk.",
            ".kkkkkkkkkk.",
            ".kmmmmmmmmk.",
            ".kmsmmmmsmk.",
            ".kssmmmmssk.",
            ".kmmsmmsmmk.",
            ".kmmmssmmmk.",
            ".kmmmmmmmmk.",
            "..kkkkkkkk..",
            "............",
        ],
        ItemKind::Pipe => [
            ".........kk.",
            "........kmmk",
            ".......kmllk",
            "......kmdlk.",
            ".....kmmlk..",
            "....kmdlk...",
            "...kmmlk....",
            "..kmdlk.....",
            ".kmmlk......",
            "kmllk.......",
            "kmmk........",
            ".kk.........",
        ],
        ItemKind::Book => [
            "............",
            "..kkkkkkkk..",
            ".kmmmmmmmmk.",
            ".kmllllllmk.",
            ".kmlkkkklmk.",
            ".kmllllllmk.",
            ".kmlkkkklmk.",
            ".kmllllllmk.",
            ".kmmmmmmmmk.",
            ".kppppppppk.",
            "..kkkkkkkk..",
            "............",
        ],
        ItemKind::Sword => [
            ".....kk.....",
            "....klmk....",
            "....klmk....",
            "....klmk....",
            "....klmk....",
            "....klmk....",
            "....klmk....",
            ".kggggggggk.",
            ".kkkkwwkkkk.",
            "....kwwk....",
            "....kwwk....",
            "....kggk....",
        ],
        ItemKind::Box => [
            "............",
            "..kkkkkkkkk.",
            ".kllllllllkk",
            ".kdddddddkmk",
            ".kdddddddkmk",
            "kkkkkkkkkkmk",
            "kmlllgglmkmk",
            "kmmmmggmmkmk",
            "kkkkkkkkkkmk",
            "kmllllllmkk.",
            "kmmmmmmmmk..",
            "kkkkkkkkkk..",
        ],
        ItemKind::Hammer => [
            "kkkkkkkkkk..",
            "kllklllllkk.",
            "kllkmmmmmmmk",
            "kllkmmmmmmdk",
            "klmkddddddk.",
            "kkkkkwwkkk..",
            "....kwwk....",
            "....kwWk....",
            "....kwWk....",
            "....kwWk....",
            "....krrk....",
            "....kggk....",
        ],
        ItemKind::Spear => [
            ".....kk.....",
            "....kllk....",
            "...klmmlk...",
            "...klmmlk...",
            "....kmmk....",
            "...kkwwkk...",
            "....kwwk....",
            "....kwWk....",
            "....kwWk....",
            "....kwWk....",
            "....kwwk....",
            "....kkkk....",
        ],
        ItemKind::Bow => [
            "....kkwws...",
            "...kmlk.s...",
            "..kmlk..s...",
            ".kmlk...s...",
            ".kmlk...s...",
            ".kmlk...s...",
            ".kmlk...s...",
            ".kmlk...s...",
            "..kmlk..s...",
            "...kmlk.s...",
            "....kkmms...",
            "............",
        ],
        ItemKind::Shield => [
            "............",
            ".kkkkkkkkkk.",
            "kllmmmmmmllk",
            "klmmmmmmmmlk",
            "klmmmggmmmlk",
            "klmmmggmmmlk",
            "klmmmmmmmmlk",
            ".klmmmmmmlk.",
            "..klmmmmlk..",
            "...klmmlk...",
            "....kmmk....",
            ".....kk.....",
        ],
        ItemKind::Helm => [
            "............",
            "....kkkk....",
            "...kllllk...",
            "..kllmmmmk..",
            ".kllmmmmmmk.",
            ".klmmmmmmmk.",
            ".kmmmmmmmmk.",
            ".kmkkkkkkmk.",
            ".kmk....kmk.",
            ".kmk....kmk.",
            ".kkk....kkk.",
            "............",
        ],
        ItemKind::Mail => [
            "............",
            ".kkk....kkk.",
            "kmmmkkkkmmmk",
            "kmlmmmmmmlmk",
            "kkmlmlmlmmkk",
            ".kmmlmlmlmk.",
            ".kmlmlmlmmk.",
            ".kmmlmlmlmk.",
            ".kmlmlmlmmk.",
            ".kmmlmlmlmk.",
            ".kkkkkkkkkk.",
            "............",
        ],
        ItemKind::MagicRing => [
            "............",
            "....kkkk....",
            "...kllmmk...",
            "..kmk..kmk..",
            ".kmk....kmk.",
            ".kmk....kdk.",
            ".kmk....kdk.",
            ".kmmk..kmdk.",
            "..kmmkkmdk..",
            "...kmmddk...",
            "....kkkk....",
            "............",
        ],
        ItemKind::Amulet => [
            "..s......s..",
            "..s......s..",
            "...s....s...",
            "...s....s...",
            "....s..s....",
            ".....ss.....",
            "....kkkk....",
            "...kllmmk...",
            "...klmmdk...",
            "...kmmddk...",
            "....kddk....",
            ".....kk.....",
        ],
        // A band that lies flat, where the magic ring stands up.
        ItemKind::PlainRing => [
            "............",
            "............",
            "............",
            "...kkkkkk...",
            "..klllmmmk..",
            ".klkkkkkkdk.",
            ".klk....kdk.",
            ".kmmkkkkddk.",
            "..kmmmmddk..",
            "...kkkkkk...",
            "............",
            "............",
        ],
        // A loop of chain in its own metal and a small shield of a pendant.
        ItemKind::PlainAmulet => [
            "..lm....md..",
            ".l........d.",
            ".m........m.",
            ".l........d.",
            "..m......m..",
            "...l....d...",
            "....m..m....",
            "...kkkkkk...",
            "..klllmmdk..",
            "..kllmmddk..",
            "...kmmddk...",
            "....kkkk....",
        ],
        ItemKind::Crown => [
            "............",
            "kk...kk...kk",
            "klk.kllk.kmk",
            "kllkkllkkmdk",
            "klmmlmmmmmdk",
            "klmmmmmmmmdk",
            "klmmmmmmmddk",
            "kllllllmmmmk",
            "kddddddddddk",
            "kkkkkkkkkkkk",
            "............",
            "............",
        ],
        ItemKind::Clothes => [
            "............",
            ".kk......kk.",
            "kmmkkkkkkmmk",
            "kmmmlllmmmmk",
            ".kmmmmmmmmk.",
            "..kmmmmmmk..",
            "..kmlmmmmk..",
            "..kmmmmmmk..",
            "..kmmmmmmk..",
            "..kkkkkkkk..",
            "............",
            "............",
        ],
        ItemKind::WinterClothes => [
            "...kkkkkk...",
            ".kkllllllkk.",
            "kmmlllllkmmk",
            "kmmmkllkmmmk",
            "kmmmmllmmmmk",
            "kllmmllmmllk",
            ".kkmmllmmkk.",
            "..kmmllmmk..",
            "..kmmllmmk..",
            "..kmmllmmk..",
            "..kllllllk..",
            "..kkkkkkkk..",
        ],
        ItemKind::Ring => [
            "............",
            "............",
            "....kkkk....",
            "...kmllmk...",
            "..kml..lmk..",
            "..km....mk..",
            "..km....mk..",
            "..kmd..dmk..",
            "...kmddmk...",
            "....kkkk....",
            "............",
            "............",
        ],
        ItemKind::Greaves => [
            "............",
            ".kkkkkkkkkk.",
            ".kllk..kllk.",
            ".klmk..klmk.",
            ".kmmk..kmmk.",
            ".kllk..kllk.",
            ".klmk..klmk.",
            ".kmmk..kmmk.",
            "kkmmk..kmmkk",
            "kmmmk..kmmmk",
            "kmmmk..kmmmk",
            "kkkkk..kkkkk",
        ],
        ItemKind::Arrow => [
            ".....k......",
            "....klk.....",
            "...kllmk....",
            "....kmk.....",
            ".....w......",
            ".....w......",
            ".....w......",
            ".....w......",
            ".....w......",
            "....fwf.....",
            "...ffwff....",
            "..fffwfff...",
        ],
        ItemKind::Bolt => [
            "............",
            "............",
            "............",
            "............",
            ".........k..",
            "........kmk.",
            ".ff.wwwwlmmk",
            ".ff.wwwwlmmk",
            "........kmk.",
            ".........k..",
            "............",
            "............",
        ],
        ItemKind::BallistaBolt => [
            ".....kk.....",
            "....kllk....",
            "...klmmlk...",
            "..klmmmmlk..",
            "...kkmmkk...",
            ".....ww.....",
            "....kwwk....",
            "....kwWk....",
            "....kwWk....",
            ".WWkkwwkkWW.",
            ".WWk.ww.kWW.",
            "....kwwk....",
        ],
    }
}

/// What a bone worker makes looks the part and not like metal: points with
/// the bone's own end, a skull for a helm, ribs and long bones to wear.
fn bone_item(kind: ItemKind) -> Option<Art> {
    Some(match kind {
        ItemKind::Arrow => [
            ".....k......",
            "....klk.....",
            "....klk.....",
            "...kllmk....",
            "...klmdk....",
            "....kwk.....",
            ".....w......",
            ".....w......",
            ".....w......",
            "....fwf.....",
            "...ffwff....",
            "..fffwfff...",
        ],
        ItemKind::Bolt => [
            "............",
            "............",
            "............",
            "............",
            ".......kkk..",
            "......kllkk.",
            ".ff.wwkkllmk",
            ".ff.wwkkmmdk",
            "......kmmkk.",
            ".......kkk..",
            "............",
            "............",
        ],
        ItemKind::Helm => [
            "kk........kk",
            "klk.kkkk.kmk",
            "kllkllllkmmk",
            ".kllllmmmmk.",
            "..kllmmmmk..",
            "..klmmmmmk..",
            "..kkkmmkkk..",
            "..kkkmmkkk..",
            "..kmmkkmdk..",
            "...kmmmdk...",
            "...kkmdkk...",
            ".....kk.....",
        ],
        ItemKind::Mail => [
            ".kkk....kkk.",
            "kllmkkkkmmdk",
            "klllmllmmmdk",
            "kmkkkllkkkdk",
            "kllmkllkmmdk",
            ".kkkkllkkkk.",
            ".kllmllmmdk.",
            ".kkkkllkkkk.",
            ".kllmllmmdk.",
            ".wwwwwwwwww.",
            "..kmmkkmdk..",
            "..kkkk.kkk..",
        ],
        ItemKind::Greaves => [
            "kkkkk..kkkkk",
            "kllmk..kllmk",
            "kkmkk..kkmkk",
            "wwwwk..wwwwk",
            ".klmk..klmk.",
            ".klmk..klmk.",
            ".klmk..klmk.",
            ".klmk..klmk.",
            "wwwwk..wwwwk",
            "kkmkk..kkmkk",
            "klmdk..klmdk",
            "kkkkk..kkkkk",
        ],
        _ => return None,
    })
}

/// A book dark with water, drops on its cover and a puddle under it.
const WET_BOOK_ART: Art = [
    "............",
    "..kkkkkkkk..",
    ".kvvvvvvvvk.",
    ".kvbuuuuuvk.",
    ".kvukkkkuvk.",
    ".kvuuuuubvk.",
    ".kvukkkkbvk.",
    ".kvbuuuuuvk.",
    ".kvvvvvvvvk.",
    ".kpppppppbk.",
    "bbkkkkkkkkbb",
    ".bbbbbbbbbb.",
];

/// The picture of an item made of `material`.
fn art_of(kind: ItemKind, material: MaterialId) -> Art {
    let bone = matches!(
        material::class(material),
        material::BONE | material::BEAST_BONE
    );
    let own = match kind {
        ItemKind::Book if material == super::WET_BOOK => Some(WET_BOOK_ART),
        _ if bone => bone_item(kind),
        _ => None,
    };
    own.unwrap_or_else(|| art(kind))
}

fn dot_color(c: u8, material: MaterialId, quality: Quality) -> Option<Rgb> {
    let base = goods_color(material);
    Some(match c {
        b'm' => base,
        b'l' => scale(base, 1.3),
        b'd' => scale(base, 0.6),
        b'k' if quality == Quality::Masterwork => GOLD,
        b'k' => OUTLINE,
        b'w' => [130, 90, 52],
        b'W' => [172, 126, 78],
        b's' => [225, 220, 200],
        b'p' => [226, 214, 180],
        b'v' => [66, 44, 34],
        b'u' => [92, 62, 46],
        b'b' => [84, 140, 196],
        b'r' => [170, 52, 58],
        b'g' => GOLD,
        b'f' => [240, 240, 235],
        _ => return None,
    })
}

/// The six shapes a good's icon takes, six dots to a side, in the same
/// letters as the item pictures.
type Shape = [&'static str; 6];

const LUMP: Shape = ["..kk..", ".kllk.", "kllmmk", "kmmmdk", ".kddk.", "..kk.."];
const ROUND: Shape = ["..gg..", ".kllk.", "klmmmk", "kmmmdk", ".kddk.", "..kk.."];
const LOG: Shape = [".kkkk.", "kllllk", "kmllmk", "kmmmmk", "kddddk", ".kkkk."];
const INGOT: Shape = ["......", ".kkkk.", "kllllk", "kmmmmk", "kddddk", "......"];
const PLANK: Shape = ["kkkkkk", "kllllk", "kkkkkk", "kmmmmk", "kddddk", "kkkkkk"];
const SACK: Shape = [".kmmk.", "..kk..", ".kllk.", "kllmmk", "kmmmdk", ".kkkk."];
const DROP: Shape = ["..kk..", "..kk..", ".kllk.", "kllmmk", "kmmmdk", ".kkkk."];
const COIN: Shape = [".kkkk.", "kllllk", "klkkmk", "klkkmk", "kmmmdk", ".kkkk."];
const ROUGH: Shape = ["..kk..", ".klmk.", "klmdmk", "kdmlmk", "kkdmdk", "..kkk."];
const BRILLIANT: Shape = [".kkkk.", "kllmmk", "kmlmdk", ".kmdk.", "..kk..", "......"];
const ASH: Shape = ["......", "..kk..", ".kllk.", "kllmmk", "klmmdk", "kkkkkk"];
const SHEET: Shape = ["kkkkk.", "kllllk", "kmmmmk", "kmmmmk", "kddddk", ".kkkkk"];
const BONE: Shape = [".kk...", "kllk..", "kkllkk", "..kmmk", "..kmdk", "...kk."];
const FIGURE: Shape = [".kk...", "kllk.k", "klmkkm", "kllmmk", ".kmmdk", "kkkkkk"];

/// The shape a good is drawn as: what it looks like in a pile.
fn goods_shape(material: MaterialId) -> &'static Shape {
    match material {
        m if material::is_coins(m) => &COIN,
        m if material::is_rough_gem(m) || m == material::GEM => &ROUGH,
        m if material::class(m) == material::CUT_GEM => &BRILLIANT,
        m if material::class(m) == material::DEMON_ASH => &ASH,
        m if material::is_bar(m) => &INGOT,
        m if material::class(m) == material::WOOD => &LOG,
        m if material::class(m) == material::PLANKS => &PLANK,
        material::BONE_CARVING | material::BEAST_CARVING => &FIGURE,
        m if super::bone_art::is_bony(m) => &BONE,
        material::DRINK
        | material::BREW
        | material::MEDICINE
        | material::MILK
        | material::INK
        | material::WATER => &DROP,
        material::FLOUR
        | material::HAY
        | material::SUNROOT_SEED
        | material::DIMCAP_SEED
        | material::GOLDGRAIN_SEED
        | material::FLAX_SEED
        | material::HOPVINE_SEED
        | material::MIRECAP_SEED
        | material::PALEMALT_SEED
        | material::SILKCAP_SEED
        | material::GOLDGRAIN => &SACK,
        material::WOOL
        | material::FLAX
        | material::SILKCAP
        | material::HIDE
        | material::CLOTH
        | material::LEATHER
        | material::PAPER
        | material::PARCHMENT
        | material::BINDING => &SHEET,
        material::FOOD
        | material::MEAL
        | material::GOOD_MEAL
        | material::FINE_MEAL
        | material::EXTRAVAGANT_MEAL
        | material::MEAT
        | material::CURED
        | material::CARCASS
        | material::SUNROOT
        | material::DIMCAP
        | material::MIRECAP
        | material::HOPVINE
        | material::PALEMALT
        | material::BERRIES
        | material::APPLES
        | material::PEARS
        | material::EGGS => &ROUND,
        _ => &LUMP,
    }
}

/// The dot of a good's icon, `dx`, `dy` from its corner.
pub(super) fn goods_icon_pixel(material: MaterialId, dx: usize, dy: usize) -> Option<Rgb> {
    let c = *goods_shape(material).get(dy)?.as_bytes().get(dx)?;
    if c == b'g' {
        return Some([70, 150, 70]);
    }
    let wood = wood::face(material);
    // A log's end is its face, the rest of it bark.
    if let Some(face) = wood.filter(|_| material::class(material) == material::WOOD) {
        let shade = match c {
            b'l' => 1.2,
            b'm' if dx > 2 => return wood::bark(material, dx as i32 * 5, dy as i32 * 5),
            b'd' if dx > 2 => return wood::bark(material, dx as i32 * 5, dy as i32 * 5),
            b'm' => 0.9,
            b'd' => 0.66,
            _ => return dot_color(c, material, Quality::Plain),
        };
        return Some(scale(face, shade));
    }
    dot_color(c, material, Quality::Plain)
}

/// A sparkle over the top corner of Fine and better work: one dot, then a
/// plus.
fn sparkle(quality: Quality, dx: i32, dy: i32) -> bool {
    match quality {
        Quality::Plain | Quality::Good => false,
        Quality::Fine => (dx, dy) == (10, 1),
        _ => matches!((dx, dy), (10, 0) | (9, 1) | (10, 1) | (11, 1) | (10, 2)),
    }
}

/// Where a gem is set in the picture: the upper left of its four dots.
fn gem_spot(kind: ItemKind) -> Option<(i32, i32)> {
    Some(match kind {
        ItemKind::Chair => (5, 6),
        ItemKind::Table => (5, 3),
        ItemKind::Bed => (5, 6),
        ItemKind::Coffin => (5, 5),
        ItemKind::Statue => (5, 9),
        ItemKind::Chest => (5, 3),
        ItemKind::Wardrobe => (5, 1),
        ItemKind::Sword => (5, 7),
        ItemKind::Hammer => (6, 2),
        ItemKind::Spear => (5, 5),
        ItemKind::Shield => (5, 4),
        ItemKind::Helm => (5, 3),
        ItemKind::PlainRing => (5, 3),
        ItemKind::PlainAmulet => (5, 8),
        ItemKind::Crown => (5, 5),
        _ => return None,
    })
}

/// The pixel of a gem set in a picture, with its dark edge.
fn gem_pixel(kind: ItemKind, gem: MaterialId, px: i32, py: i32) -> Option<Rgb> {
    let (sx, sy) = gem_spot(kind)?;
    let (x, y) = (px - sx * 2, py - sy * 2);
    let out = |v: i32| !(0..4).contains(&v);
    if !(-2..6).contains(&x) || !(-2..6).contains(&y) || (out(x) && out(y)) {
        return None;
    }
    let base = goods_color(gem);
    Some(match x + y {
        _ if out(x) || out(y) => scale(base, 0.38),
        0 | 1 => mix(base, [255; 3], 0.75),
        2 | 3 => base,
        _ => scale(base, 0.68),
    })
}

/// The pixel of one item's picture, `px`, `py` from its corner.
fn sprite_pixel(
    kind: ItemKind,
    material: MaterialId,
    quality: Quality,
    gem: Option<MaterialId>,
    px: i32,
    py: i32,
) -> Option<Rgb> {
    if let Some(c) = gem.and_then(|g| gem_pixel(kind, g, px, py)) {
        return Some(c);
    }
    let (dx, dy) = (px.div_euclid(2), py.div_euclid(2));
    if !(0..DOTS).contains(&dx) || !(0..DOTS).contains(&dy) {
        return None;
    }
    if sparkle(quality, dx, dy) {
        return Some(SPARKLE);
    }
    let c = art_of(kind, material)[dy as usize]
        .as_bytes()
        .get(dx as usize)
        .copied()?;
    let c_rgb = dot_color(c, material, quality)?;
    // The grain shows on what is made of a wood kind.
    let grained = matches!(c, b'm' | b'l' | b'd');
    Some(if grained {
        scale(c_rgb, wood::grain(material, px, py))
    } else {
        c_rgb
    })
}

/// Shifts of the pictures in a stack of 1, 2 or 3, back to front.
fn stack_shifts(count: usize) -> &'static [(i32, i32)] {
    match count {
        1 => &[(0, 0)],
        2 => &[(-4, -3), (4, 3)],
        _ => &[(-4, -4), (4, -4), (0, 4)],
    }
}

const MORE_BLOCK: std::ops::RangeInclusive<i32> = 26..=30;

/// One pixel of the items on a tile: up to three pictures, the top item in
/// front, and a block in the corner when more lie under them.
pub(in crate::render) fn item_pixel(look: ItemLook, px: i32, py: i32) -> Option<Rgb> {
    if look.more && MORE_BLOCK.contains(&px) && MORE_BLOCK.contains(&py) {
        let edge = [px, py]
            .iter()
            .any(|v| *v == *MORE_BLOCK.start() || *v == *MORE_BLOCK.end());
        return Some(if edge {
            OUTLINE
        } else {
            goods_color(look.material)
        });
    }
    let below = look.below.iter().flatten();
    let layers: Vec<_> = std::iter::once((look.kind, look.material))
        .chain(below.copied())
        .collect();
    let shifts = stack_shifts(layers.len());
    layers
        .iter()
        .enumerate()
        .find_map(|(i, &(kind, material))| {
            let (sx, sy) = shifts[shifts.len() - 1 - i];
            let quality = if i == 0 { look.quality } else { Quality::Plain };
            let gem = look.gem.filter(|_| i == 0);
            let (px, py) = (px - ORIGIN - sx, py - ORIGIN - sy);
            sprite_pixel(kind, material, quality, gem, px, py)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::material;

    fn look(kind: ItemKind) -> ItemLook {
        ItemLook {
            kind,
            material: material::WOOD,
            quality: Quality::Plain,
            below: [None, None],
            more: false,
            gem: None,
        }
    }

    fn picture(kind: ItemKind) -> Vec<Option<Rgb>> {
        (0..32)
            .flat_map(|y| (0..32).map(move |x| (x, y)))
            .map(|(x, y)| item_pixel(look(kind), x, y))
            .collect()
    }

    #[test]
    fn every_item_kind_has_a_full_size_picture_of_its_own() {
        let mut seen = Vec::new();
        for kind in ItemKind::ALL {
            let rows = art(kind);
            assert!(rows.iter().all(|r| r.len() == DOTS as usize), "{kind:?}");
            let drawn = picture(kind);
            assert!(drawn.iter().flatten().count() > 20, "{kind:?} is empty");
            assert!(!seen.contains(&drawn), "{kind:?} repeats a picture");
            seen.push(drawn);
        }
    }

    #[test]
    fn bone_goods_have_a_shape_of_their_own() {
        for kind in [
            ItemKind::Arrow,
            ItemKind::Bolt,
            ItemKind::Helm,
            ItemKind::Mail,
            ItemKind::Greaves,
        ] {
            let rows = bone_item(kind).unwrap();
            assert!(rows.iter().all(|r| r.len() == DOTS as usize), "{kind:?}");
            assert_eq!(art_of(kind, material::WYRM_BONE), rows, "{kind:?}");
            assert_ne!(art_of(kind, material::WOOD), rows, "{kind:?}");
            assert_ne!(art_of(kind, material::IRON_BAR), rows, "{kind:?}");
        }
        assert_eq!(
            art_of(ItemKind::Sword, material::BONE),
            art(ItemKind::Sword)
        );
        let shapes = [material::BONE, material::BONE_CARVING, material::STONE];
        let [bone, carving, stone] = shapes.map(goods_shape);
        assert!(bone != carving && bone != stone && carving != stone);
    }

    #[test]
    fn a_gem_shows_in_each_thing_it_can_be_set_in() {
        let sets = sim::WorkshopKind::Jeweler.recipes().iter();
        let sets = sets.filter_map(|r| match r.product {
            sim::Product::Set(kind) => Some(kind),
            _ => None,
        });
        for kind in sets {
            let mut seen = vec![picture(kind)];
            let gems = material::GEMS.map(|g| material::cut_of(g, 1));
            let ashes = (0..material::ASHES).map(material::ash_of);
            for gem in gems.into_iter().chain(ashes) {
                let mut set = look(kind);
                set.gem = Some(gem);
                let now = (0..32 * 32).map(|i| item_pixel(set, i % 32, i / 32));
                let now: Vec<_> = now.collect();
                assert!(!seen.contains(&now), "{kind:?} with {gem}");
                seen.push(now);
            }
        }
    }

    #[test]
    fn a_stack_shows_each_item_and_better_work_shows_more() {
        let mut stack = look(ItemKind::Sword);
        stack.below = [Some((ItemKind::Bow, material::WOOD)), None];
        let both = (0..32 * 32)
            .filter_map(|i| item_pixel(stack, i % 32, i / 32))
            .count();
        let one = picture(ItemKind::Sword).iter().flatten().count();
        assert!(both > one);
        let mut fine = look(ItemKind::Sword);
        fine.quality = Quality::Masterwork;
        assert_ne!(picture(ItemKind::Sword), {
            (0..32 * 32)
                .map(|i| item_pixel(fine, i % 32, i / 32))
                .collect::<Vec<_>>()
        });
    }

    #[test]
    #[ignore = "writes pictures to $I172_OUT"]
    fn dump_the_metals() {
        use super::super::preview::Canvas;
        use super::super::{Goods, pixel::goods_pixel};
        let dir = std::path::PathBuf::from(std::env::var("I172_OUT").unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let metals = [
            material::COPPER_BAR,
            material::TIN_BAR,
            material::IRON_BAR,
            material::BRONZE_BAR,
            material::STEEL_BAR,
            material::CHARCOAL,
            material::SILVER,
            material::GOLD,
            material::SYLUVEL,
        ];
        let kinds = [
            ItemKind::Sword,
            ItemKind::Hammer,
            ItemKind::Spear,
            ItemKind::Helm,
            ItemKind::Pick,
            ItemKind::Mail,
            ItemKind::Shield,
        ];
        let tile = |f: &dyn Fn(i32, i32) -> Option<Rgb>| -> Vec<u8> {
            (0..32 * 32)
                .map(|i| f(i % 32, i / 32))
                .flat_map(|p| p.map_or([0, 0, 0, 0], |c| [c[0], c[1], c[2], 255]))
                .collect()
        };
        for zoom in [1, 4] {
            let cell = 34 * zoom;
            let mut c = Canvas::new(cell * (2 + kinds.len()), cell * metals.len());
            for (row, &m) in metals.iter().enumerate() {
                let pile = Goods::new(m, 100).unwrap();
                let y = row * cell;
                c.blit(
                    (0, y),
                    &tile(&|x, y| goods_pixel(pile, x, y)),
                    32,
                    zoom,
                    false,
                );
                let icon = tile(&|x, y| goods_icon_pixel(m, x as usize / 5, y as usize / 5));
                c.blit((cell, y), &icon, 32, zoom, false);
                if m == material::CHARCOAL {
                    continue;
                }
                for (k, &kind) in kinds.iter().enumerate() {
                    let item = ItemLook {
                        material: m,
                        ..look(kind)
                    };
                    let art = tile(&|x, y| item_pixel(item, x, y));
                    c.blit(((2 + k) * cell, y), &art, 32, zoom, false);
                }
            }
            c.save(&dir.join(format!("metals_{zoom}x.png")));
        }
    }
}
