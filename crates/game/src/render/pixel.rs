//! The hand-made code art: palette, tile shapes and creature sprites, all
//! 32 pixels a tile. [`super::baked`] bakes these into the tiles drawn.

use super::wood;
use super::{CitizenLook, Folk, Goods, MechLook, Outfit, PlotLook, Rgb, TreeLook};
use sim::TreePart;
use sim::{
    BeastKind, CropKind, DigKind, Furniture, LifeStage, MaterialId, MechKind, MonsterBreed, Piece,
    Sex, Species, WorkshopKind, ZoneKind, material,
};

/// Pixels per tile edge.
pub const PX: i32 = 32;

pub(super) const OPEN_DARK: Rgb = [18, 20, 28];
pub(super) const GLYPH: Rgb = [235, 225, 195];
pub(super) const UNKNOWN: Rgb = [34, 32, 38];
pub(super) const DIGIT_BACK: Rgb = [16, 16, 20];
/// Digit plate of a designation no citizen can reach.
pub(super) const UNREACHABLE_BACK: Rgb = [150, 24, 24];

pub(super) const STOCKPILE_HATCH: Rgb = [70, 120, 190];
const FURROW: Rgb = [70, 50, 34];
const SPROUT: Rgb = [150, 214, 96];
const GOODS_EDGE: Rgb = [20, 18, 16];
const BED_FRAME: Rgb = [92, 60, 38];
const BED_PILLOW: Rgb = [232, 226, 210];
const BED_BLANKET: Rgb = [170, 52, 58];
/// Stamp preview colour of a cell with a bed.
pub const BED_GHOST: Rgb = BED_BLANKET;
const BENCH_FRAME: Rgb = [70, 50, 34];
const BENCH_TOP: Rgb = [140, 104, 66];
const LEAVES: Rgb = [52, 118, 58];
const LEAVES_DARK: Rgb = [34, 84, 40];
const TRUNK: Rgb = [96, 66, 40];
/// Grain, knots and limbs.
const TRUNK_DEEP: Rgb = scaled(TRUNK, 72);
/// Moss on the foot of a trunk.
const MOSS: Rgb = [84, 118, 52];
const FELL_MARK: Rgb = [236, 176, 48];
pub(super) use super::item_art::item_pixel;

/// Top-left corners of the goods blocks, filled in this order.
const GOODS_SLOTS: [(i32, i32); 4] = [(18, 18), (6, 18), (18, 6), (6, 6)];
const GOODS_SIDE: i32 = 8;

/// 3x5 digits 1 to 7, one row per entry, high bit on the left.
const DIGITS: [[u8; 5]; 7] = [
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b110, 0b001, 0b010, 0b100, 0b111],
    [0b110, 0b001, 0b010, 0b001, 0b110],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b110, 0b001, 0b110],
    [0b011, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
];

/// Colour of the priority digit in the tile's top-left corner, if this
/// pixel belongs to it: a dark plate with the digit on top, two pixels to
/// a dot.
pub(super) fn digit_pixel(level: u8, px: i32, py: i32, ink: Rgb, back: Rgb) -> Option<Rgb> {
    if !(1..=9).contains(&px) || !(1..=13).contains(&py) {
        return None;
    }
    let (dx, dy) = ((px - 2).div_euclid(2), (py - 2).div_euclid(2));
    let on = (0..3).contains(&dx)
        && (0..5).contains(&dy)
        && DIGITS[usize::from(level - 1)][dy as usize] >> (2 - dx) & 1 == 1;
    Some(if on { ink } else { back })
}

/// A block's colour: its stone, a little paler.
fn lighter(c: Rgb) -> Rgb {
    c.map(|v| v.saturating_add(24))
}

pub fn material_color(m: MaterialId) -> Rgb {
    if let Some(face) = wood::face(m) {
        return scale(face, 0.76);
    }
    match m {
        material::SOIL => [128, 92, 60],
        material::MUD => [92, 70, 52],
        material::ICE => [176, 208, 228],
        material::CAVERN_UPPER => [96, 84, 76],
        material::CAVERN_MIDDLE => [78, 70, 80],
        material::CAVERN_LOWER => [62, 56, 78],
        material::STONE => [126, 126, 134],
        material::ORE => [112, 104, 100],
        material::BLOCK => [150, 146, 138],
        material::WOOD => [120, 84, 50],
        material::WATER => [44, 92, 160],
        material::SANDSTONE => [172, 144, 102],
        material::LIMESTONE => [176, 172, 156],
        material::SHALE => [96, 96, 104],
        material::SLATE => [78, 86, 100],
        material::QUARTZITE => [192, 182, 176],
        material::GRANITE => [148, 128, 124],
        material::BASALT => [64, 64, 70],
        material::ALABASTER => [226, 222, 208],
        material::MARBLE => [208, 206, 214],
        material::OBSIDIAN => [40, 32, 50],
        material::DEEP_ROCK => [24, 20, 30],
        material::COPPER_ORE | material::TIN_ORE | material::IRON_ORE => [112, 104, 100],
        material::SILVER | material::GOLD => [106, 100, 96],
        material::SYLUVEL => [70, 80, 96],
        m if material::kind(m) == material::Kind::Gem => [96, 92, 102],
        m if material::block_stone(m).is_some() => lighter(material_color(
            material::block_stone(m).unwrap_or(material::STONE),
        )),
        _ => [200, 0, 200],
    }
}

/// The bright bits in a wall of ore, metal or gem, and how many in 37
/// pixels show them.
pub fn fleck(m: MaterialId) -> Option<(Rgb, u32)> {
    let rate = match material::kind(m) {
        material::Kind::Ore => 2,
        material::Kind::Precious => 3,
        material::Kind::Gem => 4,
        _ => return None,
    };
    let rate = if m == material::SYLUVEL { 6 } else { rate };
    Some((goods_color(m), rate))
}

pub fn goods_color(m: MaterialId) -> Rgb {
    if let Some(face) = wood::face(m) {
        let sawn = material::class(m) == material::PLANKS;
        return if sawn { scale(face, 1.12) } else { face };
    }
    match m {
        material::ORE => [222, 182, 64],
        material::FOOD => [196, 120, 64],
        material::DRINK => [80, 150, 230],
        material::BLOCK => [176, 176, 186],
        material::METAL => [196, 206, 220],
        material::COPPER_BAR => [200, 130, 90],
        material::TIN_BAR => [190, 190, 164],
        material::IRON_BAR => [128, 128, 138],
        material::BRONZE_BAR => [156, 116, 52],
        material::STEEL_BAR => [104, 140, 190],
        material::CHARCOAL => [70, 66, 72],
        m if material::block_stone(m).is_some() => lighter(goods_color(material::STONE)),
        material::WOOD => [168, 118, 70],
        material::CARCASS => [150, 70, 70],
        material::MEAT => [210, 80, 90],
        material::HAY => [206, 184, 96],
        material::MILK => [238, 238, 226],
        material::WOOL => [222, 214, 196],
        material::EGGS => [232, 214, 170],
        material::HIDE => [120, 84, 60],
        material::CLOTH => [200, 190, 226],
        material::LEATHER => [158, 104, 62],
        material::PAPER => [236, 232, 214],
        material::FLOUR => [240, 232, 208],
        material::MEDICINE => [120, 190, 140],
        material::PLANKS => [196, 150, 92],
        material::PARCHMENT => [214, 190, 140],
        material::INK => [36, 34, 60],
        material::BINDING => [120, 74, 44],
        material::BERRIES => [196, 38, 70],
        material::APPLES => [190, 52, 40],
        material::PEARS => [186, 190, 80],
        material::CURED => [150, 90, 60],
        material::SUNROOT => [232, 176, 56],
        material::DIMCAP => [178, 150, 214],
        material::SUNROOT_SEED => [196, 168, 108],
        material::DIMCAP_SEED => [140, 128, 160],
        material::GOLDGRAIN => [214, 188, 84],
        material::FLAX => [112, 150, 214],
        material::HOPVINE => [140, 190, 90],
        material::MIRECAP => [150, 120, 96],
        material::PALEMALT => [214, 206, 170],
        material::SILKCAP => [214, 228, 240],
        material::GOLDGRAIN_SEED => [180, 160, 100],
        material::FLAX_SEED => [110, 120, 150],
        material::HOPVINE_SEED => [120, 150, 100],
        material::MIRECAP_SEED => [120, 100, 90],
        material::PALEMALT_SEED => [170, 164, 140],
        material::SILKCAP_SEED => [158, 170, 184],
        material::MEAL => [226, 140, 90],
        material::GOOD_MEAL => [230, 154, 78],
        material::FINE_MEAL => [234, 170, 66],
        material::EXTRAVAGANT_MEAL => [240, 190, 58],
        material::BREW => [190, 130, 40],
        material::COPPER_ORE => [200, 112, 58],
        material::TIN_ORE => [188, 194, 198],
        material::IRON_ORE => [170, 86, 62],
        material::SILVER => [214, 218, 226],
        material::GOLD => [238, 198, 68],
        material::SYLUVEL => [150, 228, 242],
        material::AMETHYST => [164, 98, 214],
        material::GARNET => [156, 32, 54],
        material::SAPPHIRE => [52, 92, 224],
        material::RUBY => [224, 32, 62],
        material::DIAMOND => [232, 246, 255],
        material::OBSIDIAN => [88, 70, 112],
        m => scale(material_color(m), 1.3),
    }
}

/// A bed seen from above: a wooden frame and headboard, a pillow, the
/// sheet turned down and a striped blanket.
fn bed_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(5..=26).contains(&px) || !(2..=29).contains(&py) {
        return None;
    }
    Some(if px <= 6 || px >= 25 || py <= 3 || py >= 28 {
        BED_FRAME
    } else if py <= 5 {
        scale(BED_FRAME, 1.3)
    } else if py <= 11 {
        let pillow = (9..=22).contains(&px) && (6..=10).contains(&py);
        match pillow {
            true if px == 22 || py == 10 => scale(BED_PILLOW, 0.84),
            true => BED_PILLOW,
            false => scale(BED_PILLOW, 0.76),
        }
    } else if py <= 13 {
        scale(BED_PILLOW, 0.94)
    } else if py == 14 || px == 24 || py == 27 {
        scale(BED_BLANKET, 0.72)
    } else if py % 6 == 2 {
        scale(BED_BLANKET, 1.22)
    } else {
        BED_BLANKET
    })
}

/// A workbench of planks with a mark for what it makes in the middle.
fn bench_pixel(kind: WorkshopKind, px: i32, py: i32) -> Option<Rgb> {
    if !(4..=27).contains(&px) || !(8..=23).contains(&py) {
        return None;
    }
    let mark = match kind {
        WorkshopKind::Stonecutter => [176, 176, 186],
        WorkshopKind::Smelter => [230, 120, 40],
        WorkshopKind::Carpenter => [168, 118, 70],
        WorkshopKind::Forge => [200, 60, 40],
        WorkshopKind::Butcher => [178, 40, 48],
        WorkshopKind::Smokehouse => [96, 88, 84],
        WorkshopKind::Kitchen => [236, 160, 64],
        WorkshopKind::Brewery => [150, 100, 40],
        WorkshopKind::Mechanic => [150, 156, 170],
        WorkshopKind::Loom => [214, 206, 232],
        WorkshopKind::Tannery => [140, 92, 56],
        WorkshopKind::Scriptorium => [236, 228, 200],
        WorkshopKind::Quern => [196, 184, 150],
        WorkshopKind::Millstone => [206, 200, 186],
        WorkshopKind::Saw => [186, 140, 84],
        WorkshopKind::TripHammer => [150, 60, 40],
    };
    let in_mark = (12..=19).contains(&px) && (12..=19).contains(&py);
    Some(if px == 4 || px == 27 || py == 8 || py == 23 {
        BENCH_FRAME
    } else if in_mark && (px == 12 || px == 19 || py == 12 || py == 19) {
        scale(mark, 0.62)
    } else if in_mark && py == 13 {
        scale(mark, 1.2)
    } else if in_mark {
        mark
    } else if py == 13 || py == 18 {
        scale(BENCH_TOP, 0.84)
    } else if py == 22 {
        scale(BENCH_TOP, 0.7)
    } else {
        BENCH_TOP
    })
}

/// A ballista, drawn on the middle tile of its 3x3 footprint: a long
/// stock down the middle, a bow across the front and a bolt laid on it,
/// over the platform tiles around it.
fn ballista_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(1..=30).contains(&px) || !(1..=30).contains(&py) {
        return None;
    }
    let stock = (14..=17).contains(&px) && (6..=28).contains(&py);
    let bow = (3..=28).contains(&px) && (7..=9).contains(&py);
    let string = (4..=27).contains(&px) && py == 11 && !(14..=17).contains(&px);
    let bolt = (15..=16).contains(&px) && (2..=20).contains(&py);
    Some(if bolt {
        scale(BENCH_TOP, 1.3)
    } else if stock {
        BENCH_FRAME
    } else if bow {
        scale(BENCH_FRAME, 0.8)
    } else if string {
        scale(BENCH_TOP, 0.7)
    } else if px == 1 || px == 30 || py == 1 || py == 30 {
        scale(BENCH_FRAME, 0.7)
    } else {
        scale(BENCH_TOP, 0.9)
    })
}

/// A chair at three quarters: a slatted back, the seat, and legs below.
fn chair_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(9..=22).contains(&px) || !(5..=27).contains(&py) {
        return None;
    }
    let post = px <= 10 || px >= 21;
    Some(match py {
        // the back: two posts, a rail on top and slats between
        5..=14 if post => BENCH_FRAME,
        5 | 6 => BENCH_FRAME,
        7..=14 if px % 3 == 0 => scale(BENCH_TOP, 0.78),
        7..=14 => BENCH_TOP,
        // the seat: a cushion with a lit front edge
        15 => BENCH_FRAME,
        16..=19 if post => scale(BENCH_TOP, 0.86),
        16..=19 => scale(BENCH_TOP, 1.12),
        20 => scale(BENCH_TOP, 0.72),
        21 => BENCH_FRAME,
        // the legs, with shade between
        22..=26 if px <= 11 || px >= 20 => BENCH_FRAME,
        27 if px <= 11 || px >= 20 => scale(BENCH_FRAME, 0.7),
        _ => return None,
    })
}

/// A table at three quarters: a planked top, its apron and four legs.
fn table_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(2..=29).contains(&px) || !(6..=28).contains(&py) {
        return None;
    }
    let leg = px <= 4 || px >= 27;
    Some(match py {
        6 | 18 => BENCH_FRAME,
        _ if px == 2 || px == 29 => BENCH_FRAME,
        7..=17 if py == 12 => scale(BENCH_TOP, 0.84),
        7..=17 if px == 15 || px == 16 => scale(BENCH_TOP, 0.9),
        7..=17 => BENCH_TOP,
        19..=20 => scale(BENCH_TOP, 0.7),
        21..=27 if leg => BENCH_FRAME,
        28 if leg => scale(BENCH_FRAME, 0.7),
        _ => return None,
    })
}

pub(super) fn piece_pixel(piece: Furniture, px: i32, py: i32) -> Option<Rgb> {
    match piece {
        Furniture::Bed => bed_pixel(px, py),
        Furniture::Workshop(kind) => bench_pixel(kind, px, py),
        Furniture::Chair => chair_pixel(px, py),
        Furniture::Table => table_pixel(px, py),
        Furniture::Well => well_pixel(px, py),
        Furniture::CompostBin | Furniture::OfferingPlace => bin_pixel(px, py),
        Furniture::Annex
        | Furniture::Depot
        | Furniture::Bookcase
        | Furniture::WeaponRack
        | Furniture::ArmorStand
        | Furniture::ArcheryTarget
        | Furniture::Catapult => table_pixel(px, py),
        Furniture::Ballista => ballista_pixel(px, py),
        Furniture::Axle
        | Furniture::Gear
        | Furniture::WaterWheel
        | Furniture::Windmill
        | Furniture::Treadmill
        | Furniture::Motor
        | Furniture::Pump
        | Furniture::ScrewPump
        | Furniture::Bellows => power_pixel(piece, px, py),
        Furniture::Belt(facing) => belt_pixel(facing, px, py),
        Furniture::Chute => chute_pixel(px, py),
        Furniture::Lift => lift_pixel(px, py),
        Furniture::Track | Furniture::MotorTrack | Furniture::TrackStop => {
            track_pixel(piece, px, py)
        }
        Furniture::Cistern => cistern_pixel(px, py),
    }
}

/// A belt: a dark band along its way with a lighter arrow head, drawn for
/// the way it faces (0 east, 1 west, 2 south, 3 north).
fn belt_pixel(facing: u8, px: i32, py: i32) -> Option<Rgb> {
    let (along, across) = match facing % 4 {
        0 => (px, py),
        1 => (31 - px, py),
        2 => (py, px),
        _ => (31 - py, px),
    };
    let band = (8..24).contains(&across);
    let arrow = along >= 20 && (across - 16).abs() <= (30 - along).clamp(0, 7);
    if arrow && (7..25).contains(&across) {
        return Some(POWER_BRASS);
    }
    band.then_some(if along % 8 < 2 { MECH_IRON } else { MECH_WOOD })
}

/// A lift: an iron frame round a brass arrow pointing up.
fn lift_pixel(px: i32, py: i32) -> Option<Rgb> {
    let (dx, dy) = ((px - 16).abs(), (py - 16).abs());
    let arrow = dy < 8 && dx <= (py - 8).clamp(0, 6) && dx < 7 || dx < 2 && dy < 8;
    if arrow && dx < 7 {
        return Some(POWER_BRASS);
    }
    (dx < 13 && dy < 13 && (dx >= 11 || dy >= 11)).then_some(MECH_IRON)
}

/// Track: two rails over wooden sleepers. A motor track has a brass
/// strip between the rails and a stop a bar across them.
fn track_pixel(piece: Furniture, px: i32, py: i32) -> Option<Rgb> {
    if piece == Furniture::TrackStop && (13..19).contains(&py) && (5..27).contains(&px) {
        return Some(POWER_BRASS);
    }
    if piece == Furniture::MotorTrack && (15..17).contains(&px) && (2..30).contains(&py) {
        return Some(POWER_BRASS);
    }
    if (px == 9 || px == 10 || px == 21 || px == 22) && (1..31).contains(&py) {
        return Some(MECH_IRON);
    }
    (py % 6 < 2 && (7..25).contains(&px)).then_some(MECH_WOOD)
}

/// A chute: a square mouth with a dark hole.
fn chute_pixel(px: i32, py: i32) -> Option<Rgb> {
    let (dx, dy) = ((px - 16).abs(), (py - 16).abs());
    if dx < 5 && dy < 5 {
        return Some([20, 20, 24]);
    }
    (dx < 9 && dy < 9).then_some(MECH_IRON)
}

const POWER_BRASS: Rgb = [176, 148, 70];

/// An axle bar, a toothed gear, a wheel, sails, slats or a plain motor box.
fn power_pixel(piece: Furniture, px: i32, py: i32) -> Option<Rgb> {
    let (dx, dy) = (px - 16, py - 16);
    let d2 = dx * dx + dy * dy;
    match piece {
        Furniture::Axle => ((14..=17).contains(&py) && (1..=30).contains(&px))
            .then_some(if px % 8 < 2 { POWER_BRASS } else { MECH_WOOD }),
        Furniture::Gear => {
            let tooth = dx.abs() < 3 || dy.abs() < 3 || (dx.abs() - dy.abs()).abs() < 3;
            (d2 < 12 || (49..100).contains(&d2) || (100..169).contains(&d2) && tooth)
                .then_some(POWER_BRASS)
        }
        Furniture::WaterWheel => {
            (d2 < 12 || (121..169).contains(&d2) || (dx.abs() < 2 || dy.abs() < 2) && d2 < 169)
                .then_some(MECH_WOOD)
        }
        Furniture::Windmill => (d2 < 12
            || ((dx - dy).abs() < 3 || (dx + dy).abs() < 3) && d2 < 196)
            .then_some(if d2 < 12 { MECH_IRON } else { BENCH_TOP }),
        Furniture::Treadmill => ((3..=28).contains(&px) && (6..=25).contains(&py))
            .then_some(if py % 4 == 0 { MECH_IRON } else { MECH_WOOD }),
        Furniture::Pump => (d2 < 100 || ((14..=17).contains(&px) && py <= 6))
            .then_some(if d2 < 36 { PIPE_WATER } else { MECH_IRON }),
        Furniture::ScrewPump => {
            ((12..=19).contains(&px) && (3..=28).contains(&py)).then_some(if (px + py) % 6 < 3 {
                MECH_IRON
            } else {
                POWER_BRASS
            })
        }
        _ => ((6..=25).contains(&px) && (8..=23).contains(&py)).then_some(
            if (11..=20).contains(&px) && (11..=20).contains(&py) {
                POWER_BRASS
            } else {
                MECH_IRON
            },
        ),
    }
}

const MECH_IRON: Rgb = [150, 150, 158];
const MECH_WOOD: Rgb = [128, 92, 56];

/// A lever on a plate, a bridge of planks or a trap of spikes.
pub(super) fn mech_pixel(look: MechLook, px: i32, py: i32) -> Option<Rgb> {
    match look.kind {
        MechKind::Lever => lever_pixel(look.on, px, py),
        MechKind::Bridge => bridge_pixel(look.on, px, py),
        MechKind::Trap => trap_pixel(look.on, px, py),
        MechKind::CageTrap => cage_pixel(look, px, py),
        MechKind::StoneFallTrap => stone_fall_pixel(look.on, px, py),
        MechKind::WeaponTrap => weapon_trap_pixel(look.on, px, py),
        MechKind::Piston => piston_pixel(look, px, py),
        MechKind::PressurePlate => plate_pixel(look.on, px, py),
        MechKind::StockpileSensor => sensor_pixel(SENSOR_AMBER, look.on, px, py),
        MechKind::EnemySensor => sensor_pixel(SENSOR_RED, look.on, px, py),
        MechKind::WaterSensor => sensor_pixel(SENSOR_BLUE, look.on, px, py),
        MechKind::PlumbPipe => pipe_pixel(look.on, px, py),
        MechKind::Floodgate => floodgate_pixel(look.on, px, py),
        MechKind::Grate => grate_pixel(look.on, px, py),
        MechKind::Door => door_pixel(look.on, px, py),
        MechKind::Hatch => hatch_pixel(look.on, px, py),
    }
}

const PIPE_WATER: Rgb = [70, 120, 190];

/// A ring of iron round a bore, blue when full of water.
fn pipe_pixel(wet: bool, px: i32, py: i32) -> Option<Rgb> {
    let d = (px - 16).pow(2) + (py - 16).pow(2);
    if d > 10 * 10 {
        None
    } else if d > 7 * 7 {
        Some(MECH_IRON)
    } else {
        Some(if wet {
            PIPE_WATER
        } else {
            scale(MECH_IRON, 0.4)
        })
    }
}

/// Iron posts either side of a slab that drops across when shut.
fn floodgate_pixel(shut: bool, px: i32, py: i32) -> Option<Rgb> {
    if (3..=6).contains(&py) || (25..=28).contains(&py) {
        return Some(MECH_IRON);
    }
    (shut && (7..=24).contains(&py) && (3..29).contains(&px)).then_some(scale(MECH_WOOD, 0.8))
}

/// Bars along the tile, thicker when shut.
fn grate_pixel(shut: bool, px: i32, py: i32) -> Option<Rgb> {
    let frame = !(3..29).contains(&px) && (2..30).contains(&py);
    let bar = (4..28).contains(&py) && px % 6 < if shut { 3 } else { 1 };
    (frame || bar).then_some(MECH_IRON)
}

/// A plank door in a frame, with a lock plate when locked.
fn door_pixel(locked: bool, px: i32, py: i32) -> Option<Rgb> {
    if !(5..27).contains(&px) || !(3..29).contains(&py) {
        return None;
    }
    let frame = !(7..=24).contains(&px) || py < 5;
    if (13..=18).contains(&px) && (14..=18).contains(&py) && locked {
        return Some([200, 60, 50]);
    }
    Some(if frame {
        scale(MECH_WOOD, 0.7)
    } else {
        MECH_WOOD
    })
}

/// A square plank hatch with a ring, red when locked.
fn hatch_pixel(locked: bool, px: i32, py: i32) -> Option<Rgb> {
    if !(4..28).contains(&px) || !(4..28).contains(&py) {
        return None;
    }
    let ring = (px - 16).pow(2) + (py - 16).pow(2) <= 9;
    if ring {
        return Some(if locked { [200, 60, 50] } else { MECH_IRON });
    }
    Some(match py % 8 {
        0 => scale(MECH_WOOD, 0.7),
        _ => MECH_WOOD,
    })
}

const SENSOR_AMBER: Rgb = [220, 170, 60];
const SENSOR_RED: Rgb = [210, 70, 60];
const SENSOR_BLUE: Rgb = [70, 140, 220];

/// A flat slab that sinks darker when pressed.
fn plate_pixel(down: bool, px: i32, py: i32) -> Option<Rgb> {
    if !(6..=25).contains(&px) || !(6..=25).contains(&py) {
        return None;
    }
    let edge = px == 6 || px == 25 || py == 6 || py == 25;
    let base = if down { 0.55 } else { 0.9 };
    Some(scale(MECH_IRON, if edge { base * 0.7 } else { base }))
}

/// A post with an eye on top that glows while the sensor is on.
fn sensor_pixel(tint: Rgb, on: bool, px: i32, py: i32) -> Option<Rgb> {
    let (dx, dy) = (px - 16, py - 11);
    if dx * dx + dy * dy <= 30 {
        return Some(scale(tint, if on { 1.0 } else { 0.45 }));
    }
    ((14..=17).contains(&px) && (16..=26).contains(&py)).then_some(MECH_IRON)
}

/// The handle leans left when thrown and right when not.
fn lever_pixel(thrown: bool, px: i32, py: i32) -> Option<Rgb> {
    if (8..=23).contains(&px) && (22..=26).contains(&py) {
        return Some(scale(MECH_IRON, 0.6));
    }
    let lean = if thrown { -1 } else { 1 };
    let rise = 22 - py;
    let handle = (4..=22).contains(&py) && (px - (16 + lean * rise / 2)).abs() <= 1;
    let knob = (py - 4).abs() <= 2 && (px - (16 + lean * 9)).abs() <= 2;
    if knob {
        Some([200, 60, 50])
    } else {
        handle.then_some(MECH_IRON)
    }
}

/// Planks across the tile; a raised bridge shows only its rails.
fn bridge_pixel(raised: bool, px: i32, py: i32) -> Option<Rgb> {
    let rail = px <= 2 || px >= 29;
    if rail {
        return Some(scale(MECH_WOOD, 0.7));
    }
    if raised {
        return None;
    }
    Some(match py % 8 {
        0 => scale(MECH_WOOD, 0.7),
        7 => scale(MECH_WOOD, 1.15),
        _ => MECH_WOOD,
    })
}

/// A grid of spikes, shorter while the trap resets.
fn trap_pixel(ready: bool, px: i32, py: i32) -> Option<Rgb> {
    let (cx, cy) = ((px - 4).rem_euclid(8) - 3, (py - 4).rem_euclid(8) - 3);
    let height = if ready { 3 } else { 1 };
    let inside = (4..28).contains(&px) && (4..28).contains(&py);
    (inside && cx.abs() + cy.abs() < height).then_some(if ready {
        MECH_IRON
    } else {
        scale(MECH_IRON, 0.6)
    })
}

/// Iron bars round a floor plate, with a figure inside when it holds one.
fn cage_pixel(look: MechLook, px: i32, py: i32) -> Option<Rgb> {
    let inside = (4..28).contains(&px) && (4..28).contains(&py);
    if !inside {
        return None;
    }
    if look.facing > 0 && (px - 16).pow(2) + (py - 16).pow(2) <= 16 {
        return Some([200, 150, 110]);
    }
    let bar = (px - 4) % 6 == 0 || py == 4 || py == 27;
    let iron = if look.on {
        MECH_IRON
    } else {
        scale(MECH_IRON, 0.6)
    };
    bar.then_some(iron)
}

/// A block hung over the tile; rubble once it has fallen.
fn stone_fall_pixel(loaded: bool, px: i32, py: i32) -> Option<Rgb> {
    let size = if loaded { 9 } else { 4 };
    ((px - 16).abs() <= size && (py - 16).abs() <= size).then_some(if loaded {
        [140, 140, 148]
    } else {
        [100, 100, 106]
    })
}

/// A blade slanting across a plate, dull while it has none loaded.
fn weapon_trap_pixel(loaded: bool, px: i32, py: i32) -> Option<Rgb> {
    let inside = (4..28).contains(&px) && (4..28).contains(&py);
    let blade = (px - py).abs() <= 1 || (px + py - 31).abs() <= 1;
    (inside && blade).then_some(if loaded {
        [190, 195, 205]
    } else {
        scale(MECH_IRON, 0.6)
    })
}

/// An iron housing with an arrow along its facing, darker once extended.
fn piston_pixel(look: MechLook, px: i32, py: i32) -> Option<Rgb> {
    let housing = (3..29).contains(&px) && (3..29).contains(&py);
    if !housing {
        return None;
    }
    let (dx, dy) = ((px - 16), (py - 16));
    let (along, across) = match look.facing % 4 {
        0 => (dx, dy),
        1 => (-dx, dy),
        2 => (dy, dx),
        _ => (-dy, dx),
    };
    let arrow = (-8..=8).contains(&along) && across.abs() <= (8 - along).max(0) / 3 + 1;
    let base = if look.on {
        scale(MECH_IRON, 0.55)
    } else {
        MECH_IRON
    };
    Some(if arrow { [200, 60, 50] } else { base })
}

/// A few dark red splashes.
pub(super) fn gore_pixel(px: i32, py: i32) -> Option<Rgb> {
    const SPLASH: [(i32, i32, i32); 4] = [(9, 10, 4), (20, 8, 3), (14, 21, 5), (24, 24, 3)];
    SPLASH
        .iter()
        .any(|&(x, y, r)| (px - x).pow(2) + (py - y).pow(2) <= r * r)
        .then_some([120, 18, 18])
}

/// A stone ring round dark water.
fn well_pixel(px: i32, py: i32) -> Option<Rgb> {
    let (dx, dy) = (px - 16, py - 16);
    let d = dx * dx + dy * dy;
    match d {
        0..=90 => Some([40, 80, 140]),
        91..=170 => Some([120, 118, 112]),
        _ => None,
    }
}

/// A square stone tank of water.
fn cistern_pixel(px: i32, py: i32) -> Option<Rgb> {
    match px.min(31 - px).min(py).min(31 - py) {
        ..=2 => None,
        3..=5 => Some([120, 118, 112]),
        _ => Some([40, 80, 140]),
    }
}

/// A square box of dark rotting mulch.
fn bin_pixel(px: i32, py: i32) -> Option<Rgb> {
    match (px.min(31 - px).min(py).min(31 - py), (px + py) % 5) {
        (..=3, _) => None,
        (4..=6, _) => Some([112, 80, 48]),
        (_, 0) => Some([84, 70, 40]),
        _ => Some([58, 46, 30]),
    }
}

pub(super) fn piece_frame(piece: Furniture) -> Rgb {
    match piece {
        Furniture::Bed => BED_FRAME,
        Furniture::Workshop(_)
        | Furniture::Chair
        | Furniture::Table
        | Furniture::Well
        | Furniture::CompostBin
        | Furniture::Annex
        | Furniture::Depot
        | Furniture::Bookcase
        | Furniture::WeaponRack
        | Furniture::ArmorStand
        | Furniture::ArcheryTarget
        | Furniture::Ballista
        | Furniture::Catapult
        | Furniture::Axle
        | Furniture::Gear
        | Furniture::WaterWheel
        | Furniture::Windmill
        | Furniture::Treadmill
        | Furniture::Motor
        | Furniture::Pump
        | Furniture::ScrewPump
        | Furniture::Cistern
        | Furniture::Bellows
        | Furniture::Belt(_)
        | Furniture::Chute
        | Furniture::Lift
        | Furniture::Track
        | Furniture::MotorTrack
        | Furniture::TrackStop
        | Furniture::OfferingPlace => BENCH_FRAME,
    }
}

/// Colour of a piece's plan: its blanket, bench or block.
pub fn piece_color(piece: Piece) -> Rgb {
    match piece {
        Piece::Furniture(Furniture::Bed) => BED_BLANKET,
        Piece::Furniture(
            Furniture::Workshop(_)
            | Furniture::Chair
            | Furniture::Table
            | Furniture::Well
            | Furniture::CompostBin
            | Furniture::Annex
            | Furniture::Depot
            | Furniture::Bookcase
            | Furniture::WeaponRack
            | Furniture::ArmorStand
            | Furniture::ArcheryTarget
            | Furniture::Ballista
            | Furniture::Catapult
            | Furniture::Axle
            | Furniture::Gear
            | Furniture::WaterWheel
            | Furniture::Windmill
            | Furniture::Treadmill
            | Furniture::Motor
            | Furniture::Pump
            | Furniture::ScrewPump
            | Furniture::Cistern
            | Furniture::Bellows
            | Furniture::Belt(_)
            | Furniture::Chute
            | Furniture::Lift
            | Furniture::Track
            | Furniture::MotorTrack
            | Furniture::TrackStop
            | Furniture::OfferingPlace,
        ) => BENCH_TOP,
        Piece::Wall | Piece::Floor | Piece::Stair | Piece::Ramp => goods_color(material::BLOCK),
        Piece::Mechanism(_) => MECH_IRON,
    }
}

pub fn zone_color(kind: ZoneKind) -> Rgb {
    match kind {
        ZoneKind::Bedroom => [160, 100, 210],
        ZoneKind::Dormitory => [60, 180, 165],
        ZoneKind::Hospital => [225, 90, 90],
        ZoneKind::Pasture => [120, 190, 90],
        ZoneKind::Temple => [235, 200, 90],
        ZoneKind::Tavern => [210, 130, 60],
        ZoneKind::Jail => [150, 150, 165],
        ZoneKind::Guildhall => [90, 150, 220],
        ZoneKind::Vault => [230, 190, 40],
        ZoneKind::Tomb => [110, 110, 120],
        ZoneKind::Office => [120, 90, 60],
        ZoneKind::Library => [150, 120, 190],
        ZoneKind::Armory => [170, 80, 70],
        ZoneKind::Barracks => [150, 100, 60],
        ZoneKind::ArcheryRange => [90, 150, 80],
        ZoneKind::Warehouse => [190, 160, 110],
    }
}

/// Colour of a goods block if this pixel belongs to one, lit from the top
/// left.
pub(super) fn goods_pixel(goods: Goods, px: i32, py: i32) -> Option<Rgb> {
    let last = GOODS_SIDE - 1;
    GOODS_SLOTS[..usize::from(goods.fill)]
        .iter()
        .find(|&&(x, y)| (x..x + GOODS_SIDE).contains(&px) && (y..y + GOODS_SIDE).contains(&py))
        .map(|&(x, y)| {
            let (dx, dy) = (px - x, py - y);
            let c = goods_color(goods.material);
            if let Some(c) = wood_pile_pixel(goods.material, dx, dy) {
                c
            } else if dx == 0 || dy == 0 || dx == last || dy == last {
                GOODS_EDGE
            } else if dx == 1 || dy == 1 {
                scale(c, 1.2)
            } else if dx == last - 1 || dy == last - 1 {
                scale(c, 0.76)
            } else {
                c
            }
        })
}

/// A block of a wood kind: a log showing bark and its sawn end, or boards
/// stacked flat.
fn wood_pile_pixel(m: MaterialId, dx: i32, dy: i32) -> Option<Rgb> {
    let face = wood::face(m)?;
    if dx == GOODS_SIDE - 1 || dy == GOODS_SIDE - 1 {
        return Some(GOODS_EDGE);
    }
    if material::class(m) == material::PLANKS {
        let seam = if dy == 3 { 0.6 } else { 1.0 };
        let lit = if dy == 0 || dy == 4 { 1.2 } else { 1.0 };
        return Some(scale(face, seam * lit * wood::grain(m, dx * 2, dy)));
    }
    if dx < 3 {
        // The sawn end, a ring round the heart.
        let ring = if (dx, dy) == (1, 3) { 0.66 } else { 1.12 };
        return Some(scale(face, ring));
    }
    wood::bark(m, dx * 2, dy)
}

pub fn dig_color(kind: DigKind) -> Rgb {
    match kind {
        DigKind::Floor => [240, 200, 60],
        DigKind::Stair => [80, 200, 230],
        DigKind::Channel => [240, 130, 50],
        DigKind::Ramp => [110, 220, 110],
        DigKind::Remove => [200, 120, 230],
        DigKind::Deconstruct => [230, 90, 90],
    }
}

pub(super) fn scale(c: Rgb, f: f32) -> Rgb {
    c.map(|v| (f32::from(v) * f).clamp(0.0, 255.0) as u8)
}

pub(super) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t) as u8)
}

pub(super) fn noise(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ (z as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 12)
}

pub(super) fn is_stair_glyph(px: i32, py: i32) -> bool {
    (6..=25).contains(&px)
        && (6..=25).contains(&py)
        && ((px - py).abs() <= 1 || (px + py - (PX - 1)).abs() <= 1)
}

/// The outline of a triangle pointing up, two pixels thick.
pub(super) fn is_ramp_glyph(px: i32, py: i32) -> bool {
    let w = (2 * px - (PX - 1)).abs();
    (8..=23).contains(&py) && w <= 2 * (py - 8) + 1 && (py >= 22 || w >= 2 * (py - 8) - 3)
}

/// Dark furrows every eighth row, with a plant on each furrow: a green
/// sprout while growing, then a round crop in its colour once ripe.
/// Specks of fresh soil on a floor waiting for it.
const SOIL_ORDER: Rgb = [120, 84, 48];

pub(super) fn plot_pixel(look: PlotLook, px: i32, py: i32) -> Option<Rgb> {
    let (fx, fy) = (px % 8, py % 8);
    if look.soil {
        return ((fx + fy) % 4 == 0).then_some(SOIL_ORDER);
    }
    let dark = if look.fed { 0.6 } else { 1.0 };
    let furrow = match fy {
        2 => Some(scale(FURROW, dark)),
        3 => Some(scale(FURROW, 0.78 * dark)),
        _ => None,
    };
    let Some(kind) = look.crop else {
        return furrow;
    };
    if look.ripe {
        let crop = crop_color(kind);
        return match (fx, fy) {
            (3, 0) | (4, 0) | (3..=5, 1) => Some(scale(crop, 1.18)),
            (2..=5, 2) | (3..=4, 3) => Some(crop),
            _ => furrow,
        };
    }
    match (fx, fy) {
        (2, 0) | (6, 0) | (3, 0) | (5, 0) | (4, 1) | (4, 2) => Some(SPROUT),
        (3, 1) | (5, 1) => Some(scale(SPROUT, 0.7)),
        _ => furrow,
    }
}

pub fn crop_color(kind: CropKind) -> Rgb {
    match kind {
        CropKind::Sunroot => [232, 176, 56],
        CropKind::Dimcap => [178, 150, 214],
        CropKind::Goldgrain => [214, 188, 84],
        CropKind::Flax => [112, 150, 214],
        CropKind::Hopvine => [140, 190, 90],
        CropKind::Mirecap => [150, 120, 96],
        CropKind::Palemalt => [214, 206, 170],
        CropKind::Silkcap => [214, 228, 240],
    }
}

/// The notched corners of what is marked for felling.
pub(super) fn fell_corner(marked: bool, px: i32, py: i32) -> Option<Rgb> {
    let edge = |v: i32| !(4..=PX - 5).contains(&v);
    (marked && edge(px) && edge(py)).then_some(FELL_MARK)
}

const fn scaled(c: Rgb, percent: u32) -> Rgb {
    [
        (c[0] as u32 * percent / 100) as u8,
        (c[1] as u32 * percent / 100) as u8,
        (c[2] as u32 * percent / 100) as u8,
    ]
}

/// What sets one tree of a kind apart from another, one entry a look (see
/// [`super::tree_form`]). Lengths are pixels of a tile.
pub(super) struct Form {
    /// Which of the kind's four crown outlines.
    shape: u8,
    /// Crown size against the full one.
    size: f32,
    /// How far the crown leans off its stem, east when positive.
    lean: i32,
    /// Half the width of the trunk.
    pub half: i32,
    /// How light the leaves are, and how warm.
    tone: (f32, f32),
    /// How light the bark is.
    bark: f32,
}

#[rustfmt::skip]
pub(super) const FORMS: [Form; super::TREE_FORMS as usize] = [
    Form { shape: 0, size: 1.00, lean: 0, half: 4, tone: (1.00, 1.00), bark: 1.00 },
    Form { shape: 1, size: 0.94, lean: 2, half: 3, tone: (1.16, 1.14), bark: 1.18 },
    Form { shape: 2, size: 1.00, lean: -2, half: 5, tone: (0.82, 0.86), bark: 0.82 },
    Form { shape: 3, size: 0.86, lean: 1, half: 4, tone: (1.06, 0.88), bark: 0.94 },
    Form { shape: 1, size: 1.03, lean: -3, half: 5, tone: (0.90, 1.18), bark: 0.88 },
    Form { shape: 2, size: 0.80, lean: 3, half: 3, tone: (1.24, 1.02), bark: 1.10 },
    Form { shape: 3, size: 1.02, lean: -1, half: 4, tone: (0.94, 1.00), bark: 1.06 },
    Form { shape: 0, size: 0.84, lean: -2, half: 3, tone: (1.10, 1.28), bark: 0.90 },
];

pub(super) fn form(n: u8) -> &'static Form {
    &FORMS[usize::from(n) % FORMS.len()]
}

/// A sapling is a small tuft. A grown tree is a column of parts, one a
/// level: the base with flared roots, bare trunk, trunk with branches, and
/// a crown on a trunk stub; one with no room above is a single crown over a
/// trunk. The tree's form says how each of them is shaped. Trees marked for
/// felling get notched corners.
pub(super) fn tree_pixel(look: TreeLook, px: i32, py: i32) -> Option<Rgb> {
    if let Some(mark) = fell_corner(look.marked, px, py) {
        return Some(mark);
    }
    if look.cave {
        return mushroom_pixel(look, px, py);
    }
    let f = form(look.form);
    let c = match look.part {
        TreePart::Sapling => sapling_pixel(look, px, py),
        TreePart::Whole => crown_part(look, 3, 26, px, py),
        TreePart::Base => base_pixel(look.form, px, py),
        TreePart::Trunk => trunk_pixel(look.form, f.half, px, py),
        TreePart::Branch => branch_pixel(look.form, px, py),
        TreePart::Crown => crown_part(look, 0, 22, px, py),
    }?;
    if c == LEAVES || c == LEAVES_DARK {
        return Some(c);
    }
    // Everything else is wood.
    let (x, off) = (px - stem_lean(look, py), f.half);
    // Lit on the left, shaded out on the roots and limbs.
    let light = if x < 16 - off || x >= 16 + off {
        0.78
    } else if x < 18 - off {
        1.18
    } else {
        1.0
    };
    // Dark grain and knots show through the kind's own bark.
    let grain = if c == TRUNK_DEEP { 0.6 } else { 1.0 };
    Some(
        wood::bark(look.wood, x + shift(look.form), py + shift(look.form))
            .map_or(c, |bark| scale(bark, light * f.bark * grain)),
    )
}

/// Half the width of the trunk of a tree of form `n`, in pixels of a tile.
pub(crate) fn trunk_half(n: u8) -> i32 {
    form(n).half
}

/// Where a look starts in the bark's pattern.
fn shift(n: u8) -> i32 {
    i32::from(n) * 7
}

/// How far the stub under a crown has bent toward the crown at row `py`.
fn stem_lean(look: TreeLook, py: i32) -> i32 {
    let bent = matches!(look.part, TreePart::Crown | TreePart::Whole);
    if bent {
        form(look.form).lean * (31 - py).clamp(0, 8) / 8
    } else {
        0
    }
}

/// A crown, `down` rows lower than the top of the tile, over a stub of
/// trunk from row `stub`.
fn crown_part(look: TreeLook, down: i32, stub: i32, px: i32, py: i32) -> Option<Rgb> {
    let f = form(look.form);
    crown_leaf(look.wood, look.form, px, py - down).or_else(|| {
        let (x, half) = (px - stem_lean(look, py), f.half - 1);
        (py >= stub - 4 && (16 - half..16 + half).contains(&x)).then_some(if py % 7 == 2 {
            TRUNK_DEEP
        } else {
            TRUNK
        })
    })
}

/// The leaf at a pixel of a crown of `wood`: its outline is the kind's,
/// one of four, sized and leaned as the form says.
fn crown_leaf(wood: MaterialId, n: u8, px: i32, py: i32) -> Option<Rgb> {
    let f = form(n);
    // Back to where the pixel lies on the full, upright crown, which
    // shrinks toward its foot and faces the other way in half the looks.
    let mut x = (px as f32 + 0.5 - 16.0 - f.lean as f32) / f.size;
    if n >= super::TREE_FORMS / 2 {
        x = -x;
    }
    let x = x + 16.0;
    let y = 24.0 + (py as f32 + 0.5 - 24.0) / f.size;
    match wood {
        material::PINE => pine_leaf(f.shape, x, y),
        material::WILLOW => willow_leaf(f.shape, x, y),
        material::OAK => clumps(&OAK_CROWNS[usize::from(f.shape)], x, y, 0.22),
        material::BIRCH => {
            // A ragged edge and dark flecks, with no holes through it.
            let grain = noise((x as i32) / 2, (y as i32) / 2, 21 + i32::from(n));
            clumps(&BIRCH_CROWNS[usize::from(f.shape)], x, y, 0.28)
                .filter(|&c| c != LEAVES_DARK || !grain.is_multiple_of(3))
                .map(|c| if grain % 7 == 1 { LEAVES_DARK } else { c })
        }
        _ => clumps(&ROUND_CROWNS[usize::from(f.shape)], x, y, 0.2),
    }
}

/// Clumps of leaves as centre and radii.
type Clumps = [(f32, f32, f32, f32); 6];

const NONE: (f32, f32, f32, f32) = (0.0, 0.0, 0.0, 0.0);

/// A ball, a tall pear shape, a flat spread and a lumpy one.
#[rustfmt::skip]
const ROUND_CROWNS: [Clumps; 4] = [
    [(16.0, 13.0, 13.0, 12.5), NONE, NONE, NONE, NONE, NONE],
    [(16.0, 8.0, 8.0, 8.0), (16.0, 17.0, 11.0, 8.5), NONE, NONE, NONE, NONE],
    [(16.0, 16.0, 15.0, 8.0), (13.0, 11.0, 9.0, 7.0), NONE, NONE, NONE, NONE],
    [(11.0, 14.0, 9.0, 9.0), (21.0, 9.0, 8.0, 8.0), (20.0, 18.0, 9.0, 7.0), NONE, NONE, NONE],
];

/// Broad, tall, spreading and lopsided, all of round clumps.
#[rustfmt::skip]
const OAK_CROWNS: [Clumps; 4] = [
    [(8.0, 17.0, 7.0, 7.0), (23.0, 17.0, 7.0, 7.0), (10.0, 9.0, 7.0, 7.0),
     (21.0, 9.0, 7.0, 7.0), (16.0, 16.0, 9.0, 9.0), NONE],
    [(16.0, 6.0, 6.5, 6.0), (11.0, 12.0, 6.5, 6.5), (21.0, 12.0, 6.5, 6.5),
     (12.0, 19.0, 7.0, 6.5), (21.0, 19.0, 7.0, 6.5), NONE],
    [(6.5, 17.0, 6.5, 6.0), (25.5, 16.0, 6.5, 6.0), (11.0, 11.0, 7.0, 6.0),
     (21.0, 12.0, 8.0, 6.5), (16.0, 18.0, 8.0, 6.0), NONE],
    [(9.0, 11.0, 8.0, 8.0), (18.0, 7.0, 6.0, 6.0), (24.0, 15.0, 7.0, 6.0),
     (12.0, 20.0, 6.0, 5.0), (20.0, 20.0, 6.0, 5.0), (16.0, 14.0, 7.0, 7.0)],
];

/// Loose and narrow: an oval, three puffs, two heads and a spire with
/// side sprays.
#[rustfmt::skip]
const BIRCH_CROWNS: [Clumps; 4] = [
    [(16.0, 13.0, 10.0, 12.5), NONE, NONE, NONE, NONE, NONE],
    [(16.0, 7.0, 7.0, 6.5), (11.0, 15.0, 8.0, 6.0), (21.0, 19.0, 7.0, 6.0), NONE, NONE, NONE],
    [(11.0, 14.0, 7.0, 10.0), (21.0, 10.0, 7.0, 9.0), NONE, NONE, NONE, NONE],
    [(16.0, 10.0, 7.0, 10.0), (10.0, 17.0, 6.0, 5.0), (22.0, 15.0, 6.0, 5.0),
     (16.0, 20.0, 5.0, 4.0), NONE, NONE],
];

/// Leaves where any of `crown` covers, darker toward the edge of the clump
/// the pixel lies deepest in.
fn clumps(crown: &Clumps, x: f32, y: f32, rim: f32) -> Option<Rgb> {
    let depth = crown
        .iter()
        .filter(|c| c.2 > 0.0)
        .map(|&(cx, cy, rx, ry)| 1.0 - ((x - cx) / rx).powi(2) - ((y - cy) / ry).powi(2))
        .fold(-1.0, f32::max);
    (depth >= 0.0).then_some(if depth < rim { LEAVES_DARK } else { LEAVES })
}

/// Tiers of boughs: three, many narrow, two broad, or ragged and thin.
fn pine_leaf(shape: u8, x: f32, y: f32) -> Option<Rgb> {
    // Top row, rows a tier, half width at the top, widening a row and a
    // tier.
    let (top, tier, head, slope, tooth) = [
        (1.0, 9.0, 2.0, 0.34, 1.0),
        (0.0, 6.0, 1.0, 0.30, 0.9),
        (3.0, 11.0, 2.5, 0.52, 0.7),
        (1.0, 7.0, 0.5, 0.20, 1.5),
    ][usize::from(shape)];
    if !(top..28.0).contains(&y) {
        return None;
    }
    let step = (y - top) % tier;
    let half = head + (y - top) * slope + step * tooth;
    let across = (x - 16.0).abs();
    let rim = across > half - 2.0 || step < 1.0;
    (across <= half).then_some(if rim { LEAVES_DARK } else { LEAVES })
}

/// A dome that trails long strands below it.
fn willow_leaf(shape: u8, x: f32, y: f32) -> Option<Rgb> {
    let dome: Clumps = [
        [(16.0, 12.0, 13.0, 11.0), NONE, NONE, NONE, NONE, NONE],
        [(16.0, 12.0, 9.5, 11.5), NONE, NONE, NONE, NONE, NONE],
        [
            (16.0, 13.0, 15.0, 7.5),
            (16.0, 9.0, 8.0, 6.0),
            NONE,
            NONE,
            NONE,
            NONE,
        ],
        [
            (11.0, 11.0, 9.0, 9.0),
            (21.0, 15.0, 9.0, 8.0),
            NONE,
            NONE,
            NONE,
            NONE,
        ],
    ][usize::from(shape)];
    // Strands apart by `gap` and hanging down to about row `end`.
    let (gap, end, reach) = [
        (4, 28.0, 14.0),
        (3, 30.0, 10.0),
        (5, 26.0, 15.0),
        (4, 29.0, 13.0),
    ][usize::from(shape)];
    let column = x.floor() as i32;
    let end = end + column.rem_euclid(3) as f32;
    let trail = (x - 16.0).abs() <= reach && column.rem_euclid(gap) < 2 && (13.0..end).contains(&y);
    match clumps(&dome, x, y, 0.2) {
        Some(c) => Some(if trail { LEAVES_DARK } else { c }),
        None => trail.then_some(LEAVES),
    }
}

const STEM: Rgb = [208, 198, 170];
const SPORE: Rgb = [196, 176, 236];
/// The caps of the cavern mushrooms, and their undersides.
const CAPS: [(Rgb, Rgb); 4] = [
    ([112, 84, 170], [72, 52, 122]),
    ([76, 104, 172], [48, 68, 120]),
    ([150, 74, 138], [104, 46, 96]),
    ([66, 132, 138], [40, 90, 100]),
];

/// A giant mushroom of a cavern, one level a part: a pale stem on a swollen
/// foot, a stem with a collar, and a spotted cap over a short stem; one with
/// no room above is a small cap on a stem.
fn mushroom_pixel(look: TreeLook, px: i32, py: i32) -> Option<Rgb> {
    let f = form(look.form);
    let (cap, under) = CAPS[usize::from(f.shape)];
    let stem = |on: bool| stem_pixel(look.form, px - stem_lean(look, py), py, on);
    let half = f.half;
    match look.part {
        TreePart::Sapling => {
            let r = 5 + half;
            let (dx, dy) = ((px - 15) * 2 + 1 - f.lean, (py - 21) * 2);
            if dy <= 0 && dx * dx * 36 + dy * dy * r * r <= r * r * 36 {
                Some(cap)
            } else {
                ((15..=16).contains(&px) && (21..=26).contains(&py)).then_some(STEM)
            }
        }
        TreePart::Whole => cap_over_stem(look.form, px, py, 20, (10.0 + 5.0 * f.size) as i32)
            .or_else(|| stem(py >= 21)),
        TreePart::Base => {
            let flare = match py {
                ..=24 => 0,
                25..=27 => 1,
                28..=29 => 2,
                _ => 3,
            };
            if (16 - half - flare..16 + half + flare).contains(&px) {
                stem(true).or(Some(scale(STEM, 0.6)))
            } else {
                // Young ones at the foot of some.
                let (x, y) = if f.lean > 0 {
                    (px - 6, py - 27)
                } else {
                    (px - 25, py - 26)
                };
                if f.shape % 2 == 1 && y <= 0 && x * x + y * y * 2 <= 12 {
                    Some(cap)
                } else {
                    (f.shape % 2 == 1 && (0..=1).contains(&x) && (1..=4).contains(&y))
                        .then_some(STEM)
                }
            }
        }
        TreePart::Trunk => stem(true),
        TreePart::Branch => {
            // Shelves of fungus around the stem, or off one side of it.
            let (left, right, row) =
                [(6, 5, 11), (8, 2, 7), (2, 7, 16), (5, 4, 20)][usize::from(f.shape)];
            let shelf =
                (16 - half - left..16 + half + right).contains(&px) && (row..row + 4).contains(&py);
            if shelf {
                Some(if py == row + 3 { under } else { cap })
            } else {
                stem(true)
            }
        }
        TreePart::Crown => cap_over_stem(look.form, px, py, 27, (22.0 + 9.0 * f.size) as i32)
            .or_else(|| stem(py >= 28)),
    }
}

fn stem_pixel(n: u8, px: i32, py: i32, on: bool) -> Option<Rgb> {
    let half = form(n).half;
    let x = px - (16 - half);
    (on && (0..half * 2).contains(&x)).then(|| {
        if x < 2 {
            scale(STEM, 1.1)
        } else if x >= half * 2 - 2 {
            scale(STEM, 0.78)
        } else if (py + shift(n)) % 7 == 3 {
            scale(STEM, 0.9)
        } else {
            STEM
        }
    })
}

/// A spotted cap whose underside lies at row `rim`, `half` wide at most
/// (tiles are 32 wide, so 31 fills the tile): a dome, a tall bell, a flat
/// plate or a blunt cone by the form.
fn cap_over_stem(n: u8, px: i32, py: i32, rim: i32, half: i32) -> Option<Rgb> {
    let f = form(n);
    let (cap, under) = CAPS[usize::from(f.shape)];
    let (high, power) = [(1.0, 2.0), (1.1, 2.6), (0.55, 2.0), (1.05, 1.4)][usize::from(f.shape)];
    let height = (rim - 3) as f32 * high;
    let (dx, dy) = (px * 2 - (PX - 1) - f.lean * 2, (rim - py) * 2);
    if dy < 0 {
        return None;
    }
    if dy <= 3 {
        return (dx.abs() <= half).then_some(under);
    }
    let d = (dx.abs() as f32 / half as f32).powf(power) + (dy as f32 / (height * 2.0)).powf(power);
    if d > 1.0 {
        return None;
    }
    Some(if d > 0.8 {
        under
    } else if (px * 7 + py * 13 + shift(n)) % (9 + i32::from(n % 3) * 3) == 0 {
        SPORE
    } else {
        cap
    })
}

/// A tuft on a short stem: round, pointed for a pine, and in some looks
/// with a second, lower tuft.
fn sapling_pixel(look: TreeLook, px: i32, py: i32) -> Option<Rgb> {
    let f = form(look.form);
    let r = 3.0 + 4.0 * f.size * f.size;
    let (x, y) = (px as f32 - 15.5 - f.lean as f32 * 0.5, py as f32 - 16.0);
    let tuft = match (look.wood, f.shape) {
        (material::PINE, _) => (-r - 2.0..=r).contains(&y) && x.abs() <= (y + r + 2.0) * 0.45,
        (_, 1) => (x / (r * 0.7)).powi(2) + (y / (r * 1.2)).powi(2) <= 1.0,
        (_, 2) => {
            x * x + (y + 1.0) * (y + 1.0) <= r * r * 0.7
                || (x + 4.0).powi(2) + (y - 4.0).powi(2) <= 9.0
        }
        (_, 3) => (x / (r * 1.25)).powi(2) + (y / (r * 0.75)).powi(2) <= 1.0,
        _ => x * x + y * y <= r * r,
    };
    if tuft {
        Some(LEAVES)
    } else {
        ((15..=16).contains(&px) && (17..=25).contains(&py)).then_some(TRUNK)
    }
}

/// Bark with a lit left edge and dark grain, the same on every trunk level
/// so the column reads as one tree.
fn bark(n: u8, half: i32, px: i32, py: i32) -> Rgb {
    if px < 18 - half {
        scale(TRUNK, 1.25)
    } else if (px + py / 6 + i32::from(n)) % 3 == 0 {
        TRUNK_DEEP
    } else {
        TRUNK
    }
}

/// A trunk `half` wide either side, with the form's knots.
fn trunk_pixel(n: u8, half: i32, px: i32, py: i32) -> Option<Rgb> {
    (16 - half..16 + half).contains(&px).then(|| {
        let row = (py + shift(n)) % 16;
        if (px, row) == (16, 5) || (px, row) == (15, 12) || (px, row) == (14, 12) {
            TRUNK_DEEP
        } else {
            bark(n, half, px, py)
        }
    })
}

/// The foot of a trunk on the ground: roots flare out over the bottom rows,
/// and some trees have a sprig, a hollow or moss.
fn base_pixel(n: u8, px: i32, py: i32) -> Option<Rgb> {
    let f = form(n);
    let half = f.half;
    // Roots grip wider in some looks and start higher in others.
    let spread = 1 + i32::from(n % 3);
    let start = 22 + i32::from(f.shape);
    let flare = ((py - start + 3) / 3).clamp(0, 3) * spread;
    let sprig = if n % 2 == 1 {
        // A low twig with a few leaves.
        let side = if f.lean > 0 { -1 } else { 1 };
        let row = 9 + i32::from(f.shape) * 3;
        let out = (px - 16) * side;
        let tip = (out - half - 6, py - row + 3);
        if tip.0 * tip.0 + tip.1 * tip.1 <= 10 {
            Some(LEAVES)
        } else {
            ((half - 1..half + 6).contains(&out) && (py - (row - (out - half) / 2)).abs() <= 1)
                .then_some(TRUNK)
        }
    } else {
        None
    };
    if !(16 - half - flare..16 + half + flare).contains(&px) {
        return sprig;
    }
    if f.shape == 2 && (px - 16).pow(2) * 3 + (py - 17).pow(2) <= 14 {
        return Some(TRUNK_DEEP);
    }
    if f.shape == 1 && py > 22 && noise(px, py, i32::from(n)).is_multiple_of(3) {
        return Some(MOSS);
    }
    let outside = !(16 - half..16 + half).contains(&px);
    trunk_pixel(n, half, px, py).or_else(|| outside.then_some(TRUNK_DEEP))
}

/// A trunk with a limb to each side, rising, and leaves on the tips: how
/// high and how far each goes is the form's.
fn branch_pixel(n: u8, px: i32, py: i32) -> Option<Rgb> {
    let f = form(n);
    // Rows where the limbs leave the trunk and how far they reach, west
    // and east.
    let (mut west, mut east) = [
        ((20, 11), (20, 11)),
        ((24, 12), (13, 8)),
        ((16, 7), (23, 12)),
        ((13, 10), (19, 9)),
    ][usize::from(f.shape)];
    if n >= super::TREE_FORMS / 2 {
        std::mem::swap(&mut west, &mut east);
    }
    let left = px < 16;
    let (row, reach) = if left { west } else { east };
    let out = if left { 15 - px } else { px - 16 };
    let along = out - f.half + 1;
    let tip = (out - f.half - reach + 2, py - row + reach * 2 / 3 + 1);
    let r = 3.0 + f.size * 2.0;
    let d2 = (tip.0 * tip.0 + tip.1 * tip.1) as f32;
    if d2 <= r * r {
        return Some(if d2 > (r - 2.0) * (r - 2.0) {
            LEAVES_DARK
        } else {
            LEAVES
        });
    }
    if (0..reach).contains(&along) && (py - (row - along * 2 / 3)).abs() <= 1 {
        return Some(TRUNK_DEEP);
    }
    trunk_pixel(n, f.half, px, py)
}

/// What a trunk's side shows in first person, which is a third as wide as
/// it is tall on screen, so the bark's pattern is spread out across it.
pub(crate) fn trunk_side(look: TreeLook, x: i32, y: i32) -> Rgb {
    let f = form(look.form);
    // A mark painted round the trunk.
    if look.marked && (11..15).contains(&y) {
        return FELL_MARK;
    }
    let (column, row) = (x, y);
    let (x, y) = (x / 3 + shift(look.form), y + shift(look.form));
    if look.cave {
        let c = if y % 9 == 3 { 0.86 } else { 1.0 };
        return scale(STEM, c * if x % 5 == 0 { 0.92 } else { 1.0 });
    }
    let plain = if (x + y / 6) % 3 == 0 {
        TRUNK_DEEP
    } else {
        TRUNK
    };
    // Its own bark, drawn softer since it fills the screen close by, but
    // for a birch's dashes; paler or ruddier as the form says.
    let c = wood::bark(look.wood, x, y).map_or(plain, |c| {
        let soft = if look.wood == material::BIRCH {
            c
        } else {
            wood::bark(look.wood, 1, 2).map_or(c, |base| mix(base, c, 0.55))
        };
        scale(soft, f.bark)
    });
    let warm = 1.0 + (f.tone.1 - 1.0) * 0.6;
    let c = [scale([c[0]; 3], warm)[0], c[1], c[2]];
    // Moss climbing some trunks from the ground, and a knot on others.
    let (kx, ky) = (x % 13 - 6, (y + i32::from(look.form) * 5) % 31 - 15);
    // Ragged at its top, thickest at the ground.
    let reach = PX - 5 - (noise(column / 2, 0, 5) % 12) as i32;
    let moss = look.part == TreePart::Base && f.shape == 1 && row >= reach;
    if moss && noise(column, row / 2, 9) % 6 < (row - reach) as u32 + 2 {
        MOSS
    } else if f.shape >= 2 && kx == 0 && ky * ky <= 4 {
        scale(c, 0.72)
    } else {
        c
    }
}

/// The ground a grown tree's crown shades, offset down and to the right,
/// sized as the crown.
pub(super) fn tree_shadow(n: u8, px: i32, py: i32) -> bool {
    let f = form(n);
    let (dx, dy) = (px * 2 - (PX + 5) - f.lean * 2, py * 2 - (PX + 5));
    let r = (26.0 * f.size) as i32;
    dx * dx + dy * dy <= r * r
}

/// Lights a crown from the top left and clumps its leaves, in the tone of
/// the tree's form.
pub(super) fn shade_leaf(c: Rgb, kind: MaterialId, n: u8, px: i32, py: i32) -> Rgb {
    if c != LEAVES && c != LEAVES_DARK {
        return c;
    }
    let hue = match wood::leaves(kind) {
        Some((lit, _)) => lit,
        None => [52, 118, 58],
    };
    let (light, warm) = form(n).tone;
    let hue = scale(hue, light);
    let hue = [scale([hue[0]; 3], warm)[0], hue[1], hue[2]];
    let base = if c == LEAVES_DARK {
        scale(hue, 0.62)
    } else {
        hue
    };
    let light = 1.18 - (px + py) as f32 / (2 * PX) as f32 * 0.42;
    let seed = i32::from(n);
    let clump = noise(px / 4 + seed, py / 4, 9) % 4;
    let glint = noise(px + seed, py, 13).is_multiple_of(17) && c == LEAVES;
    let c = scale(base, light * (0.88 + clump as f32 * 0.07));
    if glint { scale(c, 1.25) } else { c }
}

/// Tame animals are drawn paler than their wild kin.
pub fn animal_color(species: Species, tame: bool) -> [u8; 3] {
    let wild = match species {
        Species::Fernstag => [184, 136, 84],
        Species::Burrowhop => [214, 204, 180],
        Species::Tuskhog => [104, 70, 52],
        Species::Pallidhop => [226, 224, 232],
        Species::Delvehog => [120, 108, 124],
        Species::Gloomback => [66, 58, 92],
        Species::GiantElk => [150, 108, 64],
        Species::Mammoth => [92, 62, 46],
        Species::GreatBoar => [74, 56, 48],
        Species::DireWolf => [112, 112, 118],
        Species::CaveBear => [84, 66, 54],
        Species::GiantEagle => [150, 120, 80],
        Species::GiantSpider => [48, 40, 56],
        Species::RiverBehemoth => [96, 118, 104],
    };
    if tame {
        wild.map(|c| c + (255 - c) / 3)
    } else {
        wild
    }
}

/// Sprites are drawn on a grid of this many pixels a side.
pub const SPRITE: usize = 32;

const CITIZEN: [&str; SPRITE] = [
    "................................",
    "................................",
    "...........oooooooooo...........",
    ".........oohhhhhhhhhhoo.........",
    "........ohhhHHhhhhHHhhho........",
    "........ohhHHhhhhhhHHhho........",
    ".......ohhhhhhhhhhhhhhhho.......",
    ".......ohhhhsssssssshhhho.......",
    ".......ohssssssssssssssho.......",
    ".......ohssessssssssessho.......",
    ".......oSssessssssssessSo.......",
    "........oSssssssssssssSo........",
    ".........oSSssssssssSSo.........",
    "..........ooSSSSSSSSoo..........",
    ".......ooooottttttttooooo.......",
    "......ottttttTTttTTtttttto......",
    ".....otttttttTttttTttttttto.....",
    ".....ottdttttttttttttttdtto.....",
    "....ottdotttttdttdtttttodtto....",
    "....otddotttttdttdtttttoddto....",
    "....otdoottttddttddttttoodto....",
    "....ossollllllkkkkllllllosso....",
    "....oSSoopppppPppPpppppooSSo....",
    ".....oo.oppppPppppPppppo.oo.....",
    "........oppppppooppppppo........",
    "........opppppo..opppppo........",
    "........oppPppo..oppPppo........",
    "........obbbbbo..obbbbbo........",
    ".......obbbbbbo..obbbbbbo.......",
    ".......oooooooo..oooooooo.......",
    "................................",
    "................................",
];

const CHILD: [&str; 21] = [
    ".....oooooo.....",
    "...oohhHhhhoo...",
    "..ohhHHhhhhHho..",
    "..ohhhssshhhho..",
    "..ohssssssssho..",
    "..oSsesssesSso..",
    "...oSssssSSo....",
    "....oSSSSSo.....",
    "...ooottoooo....",
    "..otttTTtttto...",
    ".ottotttttotto..",
    ".otdottttdodto..",
    ".osoottttdooso..",
    "..o.olllklo.o...",
    "....oppPppo.....",
    "....opppppo.....",
    "....opo.opo.....",
    "....opo.opo.....",
    "...obbo.obbo....",
    "...oooo.oooo....",
    "................",
];

const BABY: [&str; 9] = [
    "......oooo...",
    ".....osssso..",
    "..ooosessSo..",
    ".oTTTosSSo...",
    "oTTtTtooTo...",
    "otTTtTtTto...",
    ".odtTTtdo....",
    "..oooooo.....",
    ".............",
];

const FERNSTAG: [&str; SPRITE] = [
    "................................",
    "....................a.....a.....",
    "....................a..a..a.a...",
    ".....................a.a.a.a....",
    "......................aaaa......",
    ".......................aa.......",
    "......................oooo......",
    ".....................obbbbo.....",
    "....................obbbbebo....",
    "....................obbbbbbbo...",
    "...................obbbbbbbbbo..",
    "...................obbbbboooo...",
    "..................obbbbbo.......",
    ".....oo..........obbbbbo........",
    "....owwooooooooooobbbbbo........",
    "....owbbbbbbbbbbbbbbbbbo........",
    "...obbbbbbbbbbbbbbbbbbbo........",
    "...obbbbbbbbbbbbbbbbbbo.........",
    "...obbbbbbbbbbbbbbbbbbo.........",
    "...obbdbbbbbbbbbbbbbbbo.........",
    "....obddwwwwwwwwwwdbbo..........",
    ".....obbooooooooooobbo..........",
    ".....obbo.......obbobo..........",
    ".....obo........obo.obo.........",
    ".....obo........obo..obo........",
    "....obo.........obo..obo........",
    "....obo.........obo...obo.......",
    "....obo.........obo...obo.......",
    "....oko.........oko...oko.......",
    "....ooo.........ooo...ooo.......",
    "................................",
    "................................",
];

const BURROWHOP: [&str; SPRITE] = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "..................oo.oo.........",
    ".................owwoowo........",
    ".................owwoowo........",
    ".................owbowbo........",
    ".................obbobbo........",
    "................obbbbbbbo.......",
    "...............obbbbbbebo.......",
    "..........oooooobbbbbbbbbo......",
    "........oobbbbbbbbbbbbbbpo......",
    ".......obbbbbbbbbbbbbbbbo.......",
    "......obbbbbbbbbbbbbbbbo........",
    ".....wwbbbbbbbbbbbbbbbbo........",
    "....owwwbbbbbbbbbbbbbbo.........",
    ".....wwbbbbbbbbbbbbbbbo.........",
    "......obdbbbbwwwwwwbbo..........",
    ".......obbbbooooooobbo..........",
    "......obbbbbo.....obbo..........",
    "......ooooooo.....oooo..........",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
];

const TUSKHOG: [&str; SPRITE] = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "........o.o.o.o.................",
    ".......oooooooooooooo...........",
    ".....oobbbbbbbbbbbbbboo.........",
    "....obbbbbbbbbbbbbbbbbboo.......",
    "...obbbbbbbbbbbbbbbbbbbbboo.....",
    "..obbbbbbbbbbbbbbbbbbbbbbbbo....",
    "..obbbbbbbbbbbbbbbbbbbbbbebo....",
    ".obbbbbbbbbbbbbbbbbbbbbbbbbboo..",
    ".obbbbbbbbbbbbbbbbbbbbbbbbbbbpo.",
    ".obbbbbbbbbbbbbbbbbbbbbbbbbbbpo.",
    "..obbbbbbbbbbbbbbbbbbbbbbbbwwo..",
    "..obdbbbbbbbbbbbbbbbbbbbbbbwo...",
    "...obddbbbbbbbbbbbbbbbbbbdbo....",
    "....obbddddddddddddddddddbo.....",
    ".....obbboooooooooooobbbbo......",
    ".....obbbo.........obbbbo.......",
    ".....obbbo.........obbbo........",
    ".....obbbo.........obbbo........",
    ".....obbbo.........obbbo........",
    ".....okkko.........okkko........",
    ".....ooooo.........ooooo........",
    "................................",
    "................................",
    "................................",
    "................................",
];

/// Side of a great beast's drawing: one art pixel is one world pixel at its size.
pub const BIG: usize = 64;

const WYRM: [&str; BIG] = [
    "................................................................",
    "................................................................",
    ".......................t........................................",
    ".......................t.o......................................",
    "............666666.....ooloo....................11..............",
    "..........669998986llllohlbo.....................11.............",
    ".......llllllllllll9ssolsssso.....................111...........",
    ".ltllll9ssssssssssss8llobsso.......................131..........",
    "..stssss999998888988llloosooo.............111111....11..........",
    "....67988999888878ll9slsoosso...............11431...131.........",
    ".....687788888888llssllsobslbo................1331..121.........",
    "......6688878888llssllss7ollso.................1331..141........",
    "........688888ll8ss8lss87olbsso.................1331.131........",
    ".........6888llss78llss88obsbso..................13311331.......",
    "..........68llss888lss8888olbso..................13331ooo.o.....",
    "..........ll8ss888llss8788obbsso..................1ooobbboooo...",
    ".........llss99788lss88888obblso..................ohhlhhlleeo...",
    ".......ll.ss99988llss888887olbsso.................olhhhllbbpbo..",
    "......llss8999988lss8788888obsbso.................olbblbsooooo..",
    ".....llss9999888llss8888788obllso................oolbbbsbohlboop",
    "...ll.ss9999988llsss88888887olsbbo..............ohobbssssoblslbp",
    "..llss698999888lsss788888887olssso.............ohhlobssssossssso",
    ".llss699999788llsss888788888obblbbo............ohhhhooobsooototo",
    "ltss6998988788lsss88888887888olsbso...........ohhhhsHHooooototot",
    ".st6887887788llsss88888888887osbssso..........olbblsBBolssbbsso.",
    "....666877887lsss8887888888888ollbso..........olhhlsHBooooooooo.",
    ".......66687l8sss8888887888887olsbsso........ohhlhsHHSS.........",
    "..........66lsls88888888887888osbbsso........obbllsBBSS.........",
    "...........l.s8s887888888888878olbsbbo.......olhhlsHBS..........",
    "...........lsls99888878888818881bsb1so.1....ohhhhlsLBS..........",
    "..........l.s8s99877788178818881obl1so.1....obhhbssBSS..........",
    "...........sls9977777771881418141h131bo1...ohhhhlsHHSS..........",
    "...........l9s9877777771881318131b131s141..olhllssLLSS..........",
    "..........6ls987777166141812114ooo4221ooooobhhbbssBSS...........",
    "..........lls8777761..121oooooohhboooohhhllhhhllsHHSS...........",
    "..........lss7776613111oohhllllhlbllohhhhlllhhlssHLSS...........",
    ".........lls7776..131oohbbhlsbllsblobbhhbbllbbbsBBSS............",
    ".........lss766..14oohhhhhhhllhllhlolhhhhhhlbsssHLSS............",
    "........lls66....1ohlhhhhhhhhllhlbbolhllllsssssHHSS.............",
    "........lts...oooobbhhbohhbbhlbblbsolbssbsssssLBBSS.............",
    ".........st..olhhHlhooohooohlbblbboobssbssssHHHSSS..............",
    "...........oohhhHLSohlllllbobbbbbbolosbsssHHHBSSS...............",
    "..........ohbbhhBBohbbllssbbosbbsohhBSBBBBBSSSS.................",
    ".........ohhhhhhHohhhhhlblbbbolbbohhhhBSSSSSSSS.................",
    ".........olhhhlbBolhhhhlbbbbsobsHobbllbssssoSS..................",
    "........olbbhssssobbhhlobbsssoBBBobsblooossoSS..................",
    "........ollhssssollhooohooosssoHHobllohhbosoS...................",
    ".......ohhhbsssssolohlhlllbosoHLLBolohhlbboS....................",
    ".......obbbssssooolobbhhsssosoSSSSoobbhlssbo....................",
    "......ohhlsssoo..obolhhhbssosoSSSSSolhhlsbso....................",
    "......ollssso.....ohlllbssssoSSSSSSosbbsbsso....................",
    ".....obbssso......obhlbssssosSSS..osolssbsso....................",
    ".....ollsso.......ohhhbssssosso...ososslssso....................",
    "....ohlsso.......ohhllsssssosso....obolbssbso...................",
    "...obbsso........olhbsssssosso.....osobssssso...................",
    ".oohssoo.........ohlbssssolssso....obsolllsso...................",
    "olbsoo...........olsssssoobssso....ossolbbsso...................",
    ".ooo.............ossbsso.osssso.....obosbbsso...................",
    "..................ohooooo.olsso.....obsohooooo..................",
    "..................oohlllboobsso.....obsoohlllboo................",
    "..................olblssssossso.....ossollbbssso................",
    "..................oobss5t5t5to.......oooosss5t5t5t..............",
    "....................ooooo................ooooo..................",
    "................................................................",
];

const GIANT: [&str; BIG] = [
    "...............................6666666..........................",
    ".............................66098098866........................",
    "............................6899809798896.......................",
    "............................6809808788776.......................",
    "............................6087877777776...........11111111111.",
    "............................6877877777776...........15544444321.",
    ".............................66877777766o...........14453333521.",
    "..............................o6666666bso...........13315442121.",
    "..............................oblhhloooso...........14445422221.",
    ".............................ohooohhoooooo..........14554322221.",
    ".............................ololohbtpstpoo.........14433222221.",
    ".............................oollsossssohlbo........13224332221.",
    "..............................oososssssobsso........135444325221",
    "..............................oooossssssooo..........1143332121.",
    "..............................obsbssssooo............1443322221.",
    "...............................oosssoooo86.ooo.......1334422221.",
    "..........................ooo..69ooooo987oollllb.....1433322221.",
    "........................ooooooo609799787ohhhlllbb....1333225221.",
    "........................oollllb697787777ohhhlllsbs....13532121..",
    ".......................olollllh68788777ohllhhbbsss.....112221...",
    "......................ohlolllllh6687777ollbllbsssso....132221...",
    "......................obhollhhlhob66666obllbbssssso....111111...",
    ".....................olllolhlblllooooolhobbbssssssso...1321.....",
    "....................olhblolssbbbbbbblllbobbssssssbbso..1421.....",
    "....................obllsolllssssbsbsbbbsossssssbssso..1431.....",
    "...................ollblsolllllllssbssssllobbbbbbsssbo.1421.....",
    "...................obllsollhllbbbllsllllsssossssbbsbbso1321.....",
    "..................oblbsssollbbbbbblsbbbbssssosblbbbbbso1421.....",
    ".................ollllsssolbsbbbbbbsssbbsssssolbssbbsso1431.....",
    ".................obllssssobbbbllbbbsbbbbsssssosbbslssbbo421.....",
    ".................olbbssso.ollllsssssbbbssssssoosslbssbso321.....",
    ".................obllssso.olbllllllssssssssso..olbbbbsso321.....",
    ".................obbssso..obbllssssslooooosso..obsbbsssbo21.....",
    ".................obbssso.6666666666666666666666.olbbbbbso21.....",
    ".................obbssso.6098098998111998098986.obblbbsso21.....",
    ".................ossbsso.6087987891543188887976..olsbbsbbo......",
    "..................obsssso6877777771222177777776..osslsssso......",
    "..................obbbsso6666666666111666666666...olbblsso......",
    "..................obllssobOLBBHLBLLLHHHBLHLBBSO...obbbooooo.....",
    "..................obbbssooOBLLHBLLHHHHLLHHLBSSO....olohhllbo....",
    "..................obbsssooOLHBBBBHHHLLBHLBSSSSO....osoohosoo....",
    "..................obooosooOLLBHLBLLLBBLLBSSSSSO.....oollbsso....",
    "..................ooblsoooOLLLBSSSBBBSSSSSSSSSO......olsssso....",
    "..................obhbbsooOLLSSSSSBSSSSSSSSSSSO......obsssso....",
    "..................osbbssooOLBBSSSSSBBSSSSSSSSSO.......ooooo.....",
    "..................osssssooOBBBBSSSSBBSSSSSSSSSO.......1421......",
    "...................ossso.obOBSSSSSBSBSSSSSBSSSO.......1421......",
    "....................ooo..oblOLSSOOBBBSSSSOSSSSO.......1321......",
    ".........................olbOBSOssOBBSSSOlOBSOo......14321......",
    ".........................obbbOOsso.OBSSOhlbOSOo.......121.......",
    ".........................obbbbssso..OSOllbssOso........1........",
    ".........................olllbssso...Obssssssso.................",
    ".........................obllsssso...olssssssso.................",
    ".........................olbbsssso...olbssssso..................",
    ".........................obbbssso....obsbbssso..................",
    ".........................olblssso.....ollllsso..................",
    ".........................oblsssso.....olllssso..................",
    ".........................olbsssso.....olbbbsso..................",
    ".........................obooooooo....obslooooooo...............",
    ".........................oollllllbo....ooohlllblboo.............",
    ".........................obbbsbsssso...olbbbsblssbso............",
    "..........................ossssssso....ooobssssosoo.............",
    "...........................ooooooo......ooooooooo...............",
    "................................................................",
];

const ROC: [&str; BIG] = [
    "....................................lo..........................",
    "....................................lo..........................",
    "6............................lo.....lo.....lo...................",
    ".666..........................lo....olo....lo...................",
    "..6.666......................ollo..oblo...loo...................",
    "...66.6......................oblooollloo.oloo...................",
    "....666.....................olblloblslosolloso...lo.............",
    ".....666....................ollbllolblosslloso..lo..............",
    ".....6666..................obbbbslobblloblossboloo..............",
    "...6697966..................obsbbblosbloblobbsloso..............",
    "66667878866..ooo............olbbbbslobloslobslolso..............",
    ".66666687966ohbbo...........obbbsbbllololloblobsso.o............",
    "....6666998obhlbbo...........osbbbbblololoslobsssbooolo.........",
    "......66697ollbbsbo..........obbbbsbbllololobsoolllooo..........",
    ".......6866obbslsso..........osbslsbbllllloblloolosobo..........",
    "......60ooohobbbsbso..........ollbbbsbllllllloboobssoo..........",
    "......699oshlolbsbbbo.........obbssbsbbllloosbsobossoho.........",
    ".....69976obbosbbbbbso........obsbbbbbsbbbobolloobosobo.........",
    ".6666666668oslobbbsbbbo.......obsbbbsbsbbbsoboslolboobso........",
    ".....6668889olhobbbbsso........obbslbbbbsbbboboosobooooo........",
    "........6098olbosbbbsbbo.......osbbsbbsbsbbbsolbooohllobo11.....",
    "........6966ohhlobslbbbbo.......obsbsbbbbbsbsobbsohhhbsee4311...",
    "........6660olllsobbbbsbbo......osslsbsbsbssssobohlhbhb1p33431..",
    ".......66099olblbobbsllbbbo......obssbsbsssssssoolbhlbs13243p31.",
    ".....6669978hlbbsbobblbbsbbo.....osssbsssssssso.obbbssss11322331",
    "....66698778ohhssbbolbslbbbbo.....olbsssssssoo.ohobbssssso111231",
    "...66666668oobhhbbbosbsbbbsbbo....obssssssoo..ohhhobssss11111131",
    "..........666oohhbsbobbbslbbbbo....osbssoo...ohhlhlooooo13333211",
    "..........h6998oshhbbosbsblssbbo...ossoo.....obhhhsHSSS.1111111.",
    "..........6hh778obhhslobblslbbbbo...oo......ohhhhsBHSS........1.",
    "..........69shh86obhhssosbbbbbsbbo.........ohhhhbsHLSS..........",
    ".........68877shhobbshhobbbssbbbbbo...ooooohhhbhsHHSS...........",
    ".........6666678shhbsshhobsbsbbssso..obhlllhbhhbsHBSS...........",
    "........6.....6667shhobhhobbooooooooohhhblbhhhlsBHSS............",
    "..............667776shoosooobhllllbohhhhbhhhlbssHLSS............",
    "..............66776..6s7ohbhhhhlshbolhbhhlhlsssHHSS.............",
    "..............6676...6oobhhhlhblblbobhlllsssssHHSSS.............",
    "...............66.....ohhhhhbhhllbsolbbssssssHBLSS..............",
    "...............6.....ohhhhbhhhllslbobssbsssHBHSSS...............",
    ".....................olhlhhhhlsllbllobbssHBHBSSS................",
    "....................ohbhhhhlslbbbbslbLLLBHBSSSS.................",
    "....................ohhllhbhbbbbslbbbbSBSSSSsHLS................",
    "....................olslsbbbbbslbbbbslbbbbsbsLBS................",
    "....................osslbsbbslblbbslbbbbsbbssHBLS...............",
    "...................66obssssbhlhlshbbbbslbbbsBHLSS...............",
    ".................6660obssbhhhlbhllbbslbbbsssHLBSS...............",
    "..............66666690obbshhbhllbbsbsbbbsssHHLSSS...............",
    "............66806669807obhbhhhhlslooooossssHBLSS................",
    ".......6666680669660977BohllllsloohlbhbooHBHBSSS................",
    "...666699989960966008776.bbsssssohbhlbbboHLLBSS.................",
    "..608887787660769699776...sbbssobhhlllsbsoBSSSS.................",
    "...66666666089606088776...bssssollllbssssoSSS...................",
    ".......660897690608776......s111bssb111ssoSS....................",
    ".....6698877698608776.......15421bb13431o.......................",
    "...66977766680699876........14321os14321o.......................",
    "..6976666.609869776.........13221.o13231........................",
    "...66....6987689776..........1431..11321........................",
    "........6987608776...........1421..11421........................",
    ".......6987668776............1321...1311........................",
    "......6976669766.............1311...1131111.....................",
    ".....6766.6976................13111..113113111..................",
    "......6...686.................11311111.13111111.................",
    ".........686....................1311111.1311..1.................",
    "..........6......................1111....11111..................",
];

const HYDRA: [&str; BIG] = [
    ".............6...........ooooooooo..............................",
    ".............666........ohhllhheelo.6...........................",
    "..............666ooo....olhllboopoooo6..........................",
    ".............obblloooo..olbbbboblbsss666........................",
    "............ohhhhlbeebo.olbssbolbsoooo666ooo....................",
    "............olhhhboopoooobssssoooto.tohllloooo..................",
    "............obllssolsbbbsoosssssso..obllbbbeeso.................",
    "............ohbsssobbsooooloooooo...ohhlhhoopoooop..............",
    "............obsbssooooo.olllsLBS....ollbblolllbbso..............",
    "............ooossssstotothbbsBSS....olssbsosssooo6..............",
    ".6..........olboooooorroohhhsHBS....obsbbsooooo...6.............",
    "..6.........oblbbLooooooolhbsLBS....ooobsssstot.t.666...........",
    "..666.......osblsBSS...obbllsBSS....obloooooorroo..666ooo.......",
    "...666ooo..olhlbsLLS...olllssLLS...ohhhbsLooooooo.ohhhhoooo.....",
    "..ohlllooooobllbsLBS...olbbssLBS...olhhssHSS.....ohhhhlbeebo....",
    ".obbhlbseesolbsssSSS...ollbssBSS...ollbsBBS......obbhhsoopoooop.",
    ".olhhhboopooooplssBLS..ohhhlsLBS..ohhhllLLS......olhhbsohlbllso.",
    ".olllssolllbbsobssLBS..olllbsLBS..olhhhbLBS......olbsssobssoooo.",
    ".olbsssosssoooobssSSS..obbblsSSS..olbblsBSS......osssssoooto.t..",
    ".obssbsoootootlbsssBHS.olllsssBHS.ollhlsHBS......ooobssssso.....",
    ".ooosssssso.obbsbssBSS.olllssbLBSohhllbsLBS.....ohlhoooooo......",
    ".ossoooooo..obssbbssSBSollbbbsBSSobbhhssBSS.....ollbbsBSS.......",
    ".obbssLBS....obbbbssBSSolbblbsBSSolhhhssLBS....ohhhhssHSS.......",
    ".obsssBSS....obsbbbssSBobbllbssBLolblhssLBS....ohhhlsHLS........",
    ".obbsssSSS....olssbsssSBobllsssBSollssssBSS...ohbbhssBSS........",
    ".olbbbssBBS...obbllbssBSohlblbbBSohhhbbsHBS...ohhhhsHLS.........",
    ".obssbsssSSB..osbbsbbssBolbbbsssBollhlssLBS..ohhlhssLBS.........",
    ".ossbssssssSBS.obsssbssSolbsblssBobbllssBSS.ohlbhlssBSS.........",
    "..obsssbsssbBSBobbbbbbssolblhbssohhhllssLBSohhhhhssHLS..........",
    "..osssssssbbssBLobsblbssobbllbssolhhhlssLBSohhhhlssHSS..........",
    "...ossssssbssssSosblsssssollbsssobblbbssBSohbbhlssBBS...........",
    "....osssssbssbbssolbsblssohllbbsohhlhhssHohhhhhbssHSS...........",
    "....oosssssssbsbsobsbbsssollbbbsolhhhbssLolhhhbssHLS............",
    "......osssssbbssbossbssssobsbbbsolbbbsssohlbhlsssBSS............",
    ".......osssssssbbsolbsblsolhhllbollllsssohhhhlssHLS.............",
    "........ossssssbssossbbssolllllsolbbllsohhhhhsssHSS.............",
    ".........osssssssssossblsolbsbbsobllbbsobbhhbssBBS..............",
    "..........osssssssbolhhlsobblllbohhhhbohhhhhbssLBS..............",
    "...........osssssssobllbssolbbbbolllbsohhhlhsssHSS..............",
    "............ossssbsolbssssobllbbolbslsobllbbssBBS...............",
    ".............osbbbsolbooooooooooolbllbohhllhssLBS...............",
    "..............obbsoooohlllllllhlbooooohhhhhlssLBS...............",
    "..............oboohlbbhhbbllsbhbsbllsoohbbhbssBSS...............",
    "..............oohhhhbhhhhhhbbhhblhlbblloohhbssHBS...............",
    "............oohhlhhhllhhhhlbbllllbbblbblboosssLBS...............",
    "...........ohlbbhhbbllbbhlbsllbbbbsbbbssblsossBSS...............",
    "..........ohhhlhhhhhhllhhbbllblllbllbbbllbbbosHSS...............",
    "........ooolhhhlhhhhlblbbbbbbbbbbbbbbbllbsssoHLS................",
    "......oobohhbooooolbssbbssbbssbbssbbsslbsssbsoSS................",
    ".....ohlhLhhohhllbobbllbbllbbllbbllbbllsssbboLSS................",
    "....ohhhlBlohhllbbbobbbbbbbbbooooobbbbbssooolooo................",
    "...ohhbbhBobhhbblbssobssbbsoohbblboobbssolbbllbso...............",
    "..ohhhhhhBohhhhhbbbsobblbbbohhhhbbbossssolhhhlbso...............",
    "..olhhhbssolhhhlssssobbbbbohhhhlbbsbosssolhhhbsso...............",
    "..olbbssssolbblsssssosssssolbbhlssbsossobbllsssbso..............",
    "..ollsssssollhlsssssossssbollhhlsbssboHHollbssbsso..............",
    "..olbsssssolllbssssoLBssssolsblsbssbsoLSolbbsbssso..............",
    "..obbsssooobllsssssoBSSBBBosblsssssssoSSobssbbssso..............",
    "..obbsso..ohhbssssoSSSHLLHLolbsbbssssoSsoosblbssbbo.............",
    "...obbso..olbbssssoSSSSSSSSobbbbbssssosso.olbbbssso.............",
    "...oosso..obssboooooo.SSSSSSosbbsooooooo..obsboooooo............",
    ".....oobo..oboohllhsoo.......obbohlllllso..olohllllbo...........",
    ".......o....ooosssssto........obobsssssto..obosssssto...........",
    ".............ooooooo..........oooooooooo....oooooooo............",
];

const TITAN: [&str; BIG] = [
    "................................................................",
    "................................................................",
    "............................ooooooooooooo.......................",
    "............................ohollhlllllooo......................",
    "............................olhohllblhooso......................",
    "...........................ollllohhbbhlssso.....................",
    "...........................ooooooooooooooooo....................",
    "..........................oooooooooooooooooo....................",
    "...........................olllLLbbbssLLsso.....................",
    "...........................ollsHHsssssHHsso.....................",
    "...........................olbsbssssssssso......................",
    "...........................obbbsssssssssso......................",
    "...........................oobsssssssssso.......................",
    ".............................osoooooooooo.......................",
    "..............................oooooooooo........................",
    "...............................olllbssso......o.................",
    "...................ooo.........ohhlsssso..ooooloooo.............",
    ".................oohbsoooooooooohlhbsssooohllhllllbo............",
    "................obblssolllllllobblbsssssohhhhlslhlsbo...........",
    "...............olllbsbolhbhlllhollsssssohhhhhblblsbbbo..........",
    "..............obbbbbbsolhhblbbbolssssssol334444ooo443o..........",
    "..............olbhlhbsollhhhhlhobssssssolh332oohbboo2o..........",
    ".............ollslllssoblhlhllbbooosooolll43ohllbllbobo.........",
    "............ollbbllbssohllhhhhblsbboHhholl3ohlhlblbbbo..........",
    "............olllblbsssohbhhhhllbbbsLhlholbbolhhhbbbsso..........",
    "...........obbbbbbssssbbbbbbbbsssssbLbbobbobbbbbbssssso.........",
    "..........olbllllbssssoblbsbsssssssssHsbosolblllbssbsbso........",
    "..........olbllllsssssobbbsBsssssssssbLbsoossbbbbsbsssso........",
    ".........oblblllsssssollssssBssssssbbsLsssoosbblsLbsssbbo.......",
    "........olllbllsssssssolbssssBssssbsbHsssssosblsbbLssbsso.......",
    "........obbbbbsssssssoobblbsssssbsbbLbobssBsobssssLsssssso......",
    ".......oblllllsssssso..oblbblbBbsbbbLbbbbBssobbbslbLbsssso......",
    ".......oslbllssssssso..obsblbbsBbbbLbbbbbbsssobbsbbHssbssbo.....",
    ".......osblblsssssso...obbbbblbbbbLHsbbbBsssssolsbbbLssbsso.....",
    ".......osbbbbssssso.....olbbllbsbbLbbsooooosssobsbsbLlsssbso....",
    ".......ossssssssso.....ooblblbbsbLHboobbbbsoosoosssLssssssso....",
    ".......oblbbssLsso....olbollbbsssLsoblhhlbblsoo.olbLsbbsssso....",
    ".......obssbssLsso....oblolbssssssohbhhlhblbsbo.obbbsblsssso....",
    ".......ossbbsLssso...oll111111111olhbhhhllbbsbbo.obbsbbsssso....",
    "........obbbsLssso...olll13333333olhbhlllbbbsbso.ollbbbsssso....",
    "........osssssssso...osss1444434obbbbbbbssssssss4545454543so....",
    "........obbblbsssso..olbs1333233olhlhhllsbbbssbs4444444432so....",
    "........ollllssssso..ollbb122222ohllllbbsbbssbss3322222222so....",
    "........obllsssssso..ollbb111111olbbllbbsbbsssss4322222222o.....",
    "........obbssssssso..obbsbbbssssobblbbbbsbssssss3222222222o.....",
    "........osssoooooso..osssssssssssobsssssLsssssssobbbbssssso.....",
    "........ossobbbbsoo..obbbbbbsssssobbsbbblLsbssssolhlbooosso.....",
    ".........oolbllssso..olllblbsssssobssblbbHbsssssobboohlbooo.....",
    ".........oolblbbsso..olblllbssssssolbblll1L1ssssobohbhlblbo.....",
    ".........ollbbbsssso.obbblbsssssssolsll11L5311sbbohollolboso....",
    "..........ossssssso..osssssssssssoossb144443431ssobbbbbsssso....",
    "..........ossssssso..ollbssbssssso.oh13333332221sohlhlbsssso....",
    "...........ossssso...obbsbbbssssso.ol15444332221solsbsssssso....",
    "............ooooo....obssbbbssssso.ol13322222221sobsssssssso....",
    ".....................osbsbbbssssso.obb122222221ssoossssssso.....",
    "......................osssssssssso..oss1132211ssso.oosssoo......",
    "......................ollbbbssssso..obLls111ssssso...ooo........",
    "......................obbblbssssso...olHblbbssssso..............",
    "......................oooooooooooooo.oooLooooooooooo............",
    "......................olbllbbblblbbbo.ohlhllblllllhbo...........",
    "......................ossssssssssssso.obssssssssssssso..........",
    "......................obsssssssssssssoossssssssssssssso.........",
    "......................oooooooooooooooooooooooooooooooooo........",
    "........................ooooooooo.......ooooooooo...............",
];

const DEMON: [&str; BIG] = [
    ".......................OOO..............OOOOOOOOO...............",
    "............O.........OBBSOOOOOO........OLLBSOOOBO..............",
    "...........OLOO.......OOOOOLBBBO.......OLBSOO...OO..............",
    ".....66666OLBLBO.....OO....OOOBBO......OLSO.......O.............",
    ".....699444OBBSBO...OO........OLBO....OLBSO.....................",
    "....6994444OBBBBBO..O.........OBBO....OLSO......................",
    "....69442424OBSBBBO............OBBO..OLLSO..........r...........",
    "...6949244242OBBBBBO...........OBBBO.oLBSO..........r...........",
    "...44929422427OBSBBBO...........OBoooloooO..........rr..........",
    "..4422944248278OBBBBBO..........Oohlhlllbo..........rr..........",
    ".442298422428888OBSBBBO.........ohlhhhlobso.........rrf...rr....",
    "46229984284288888OBBBBBO........olhhhhbsoso.........rrf..rrr....",
    ".29788482842887888OBSBBBO......ohhhhhlssooooo.......rrfrrrrr....",
    "5687884288428888877OBBBBBO.....ollhllsssseep....r...rrffrrrr..r.",
    ".5668482874288888788OBSBBBO....osbbssssooooooop.rrrrrrffrrrr.rr.",
    "....64278742788888888OBBLSO.....olsssssohllllbp.rrrfffffffffrrr.",
    "....462878428887888888OLSBBO....ossssssolhllbso.rrrfffyyffffrrr.",
    "....42.668428888887888OBBLBBO....osssssolbsssso..rrfffyyyfffrrr.",
    "...4.2...64288888888877OLSBSO.....ooosoooootsto..rrfffyyyyffrrr.",
    "...42.....4298988888878OBBBSoooooohhhooohlbooof..rrffyyyyyffrrr.",
    "..442....642998878888888OLSBohlllolhlsohhlblso.y.rrrrryyyyrrrrr.",
    "..422...6942998888878888OBBBolhlbolbbohhhlbsso.....OHLrrrrrrr...",
    ".442...694929888888888788OSoollhbosssolllhsssbo....OLLLSSO......",
    ".422..69942988788888888887Ooollbllossosblbssbsbo..oOBSSSSO......",
    "442..689942888888788888887ololbbbhhoooolsssbsssboohhOOSOO.......",
    "422.6999942888888888788888obolllllhbbbosssssbsbsllhhbsOo........",
    "42.6999994287888888888878ollolhhhhbbbbhoossssbsblhlbssso........",
    "2269899884288887888888888ollolsshhbbbbbhhosssslblbsssso.........",
    "568888778428888888788888olllolbsssbbbsssssossssbssssso..........",
    ".56687887428888888888788oblbollblsssssbssssosssssssso...........",
    "....6687742887888888888ollbolhhhbbbsbbssssssosssssso............",
    "......66842888887888888oblbsolllsblsbbssssssoossssso............",
    "........64288888888788olllssolbsbbbsbbssssso..ooooo.............",
    ".........4278998877777oblsssobssssssssssssso....................",
    ".........4269977777777obssssosblbbbsbbssssso....................",
    "........4.269977777777osssssoolbbblsbsssssso....................",
    "........42.688777776666obbssoolllllsoooooso.....................",
    "........42.68777766....oblsssolssssohlllboo.....................",
    "........426987766......obssssobbblohhhlssbo.....................",
    "........4268766........ossbssosslohhhhlsbsbo....................",
    "........42666...........obbssoolbolhhhlbssso....................",
    "........426.............obsssoossolhhhlsssso....................",
    ".........5..............obsbsoobsollhhssssso....................",
    "..........5............oosbsssooohhlllssssso....................",
    ".....................oohlosssossolhhlssssso.....................",
    "....................ohlhhoosoossobbllssssso.....................",
    "...................ohhllsolobsssollllsssso......................",
    ".................oohhbsssobllsssolhhlsssso......................",
    "................ohllsssoolllbsssollhsssso.......................",
    "...............ohlbssoo.obllsssohhllsssso.......................",
    "..............ohlssso...obsbsssolllbssso........................",
    "..OOOOO......ohbbsoo....ossssssosblsssso........................",
    "..OLLBO.....ohbsso.......ossssssolsssssbo.......................",
    "..OLLSO...oohbsoo........oosssssossssbbso.......................",
    "..OLSSOooolbsso............osssssosssbssso......................",
    "..OBSSOlbsoooo..............osssssosssssso......................",
    "..OOBSOooo...................osOOOOosslsso......................",
    "....OSO.......................oOHLHBoOOOOso.....................",
    ".....OO........................OLLBSoOLLBOOOO...................",
    "...............................OBSSSOOLBSLLLBO..................",
    "...............................OOOOOOOBSSSSSSSO.................",
    ".....................................OOOOOOOOOO.................",
    ".............................................t.t................",
    "................................................................",
];

const FORGOTTEN_GIANT: [&str; BIG] = [
    "...............................6666666..........................",
    ".............................66098098866........................",
    "............................6899809798896.......................",
    "............................6809808788776.......................",
    "............................6087877777776...........11111111111.",
    "............................6877877777776...........15544444321.",
    ".............................66877777ee6o...........14453333521.",
    "..............................o666666pbso...........13315442121.",
    "..............................oblhhloooso...........14445422221.",
    ".............................ohooohhooooeo..........14554322221.",
    ".............................ololohbtpstpoo.........14433222221.",
    ".............................oollsossssohlbo........13224332221.",
    "..............................oososssssobsso........135444325221",
    "..............................oooossssssooo..........1143332121.",
    "..............................obsbssssooo............1443322221.",
    "...............................oosssoooo86.ooo.......1334422221.",
    "..........................ooo..69ooooo987oollllb.....1433322221.",
    "........................ooooooo609799787ohhhlllbb....1333225221.",
    "........................oollllb697787777ohhhlllsbs....13532121..",
    ".......................olollllh68788777ohllhhbbsss.....112221...",
    "......................ohlolllllh6687777ollbllbsssso....132221...",
    "......................obhollhhlhob66666ogllbbssssso....111111...",
    ".....................olllolhlbgllooogolhobbbssssssso...1321.....",
    "....................olhblolssbbbbbbblllbobbssssssbbso..1421.....",
    "....................obllsolllssgsbsbsbbbsgssssssbssso..1431.....",
    "...................ollblsolllllllssbssssllobbbbbbsssbo.1421.....",
    "...................gbllsollhllbbgllsllllsssossssbbsbbso1321.....",
    "..................oblbsssollbbbbbblsbbbbssssosblbbbbbso1421.....",
    ".................ollglsssolbsbbgbbbsssbbgssssolbssbbsso1431.....",
    ".................obllssssobbbbllbbbsbgbbsssssosbbslssbbo421.....",
    ".................olbbgsso.ollllssgssbbbssssssoosslbssbso321.....",
    ".................obllssso.olbglllllsssssssgso..olbbbbsso321.....",
    ".................obgssso..obbllssssslooooosso..obsbbsssbo21.....",
    ".................obbssso.6666666666666666666666.olbbbbbso21.....",
    ".................obbgsso.6098098998111998098986.obblbbsso21.....",
    ".................ossbsso.6087987891543188887976..olsbbsbbo......",
    "..................obsgsso6877777771222177777776..osslsssso......",
    "..................obbbsso6666666666111666666666...olbblsso......",
    "..................ogllssobOLBBHLBLLLHHHBLHLBBSO...obbbooooo.....",
    "..................obbbssooOBLLHBLLHHHHLLHHLBSSO....olohhllbo....",
    "..................obbsssooOLHBBBBHHHLLBHLBSSSSO....osoohosoo....",
    "..................obooosooOLLBHLBLLLBBLLBSSSSSO.....oollbsso....",
    "..................ooblsoooOLLLBSSSBBBSSSSSSSSSO......olsssso....",
    "..................obhbbsooOLLSSSSSBSSSSSSSSSSSO......obsssso....",
    "..................osbbssooOLBBSSSSSBBSSSSSSSSSO.......ooooo.....",
    "..................osssssooOBBBBSSSSBBSSSSSSSSSO.......1421......",
    "...................ossso.obOBSSSSSBSBSSSSSBSSSO.......1421......",
    "....................ooo..oblOLSSOOBBBSSSSOSSSSO.......1321......",
    ".........................olbOBSOssOBBSSSOlOBSOo......14321......",
    ".........................obbbOOsso.OBSSOhlbOSOo.......121.......",
    ".........................obbbbssso..OSOllbssOso........1........",
    ".........................olllbssso...Obssssssso.................",
    ".........................obllsssso...olssssssso.................",
    ".........................olbbsssso...olbssssso..................",
    ".........................obbbssso....obsbbssso..................",
    ".........................olblssso.....ollllsso..................",
    ".........................oblsssso.....olllssso..................",
    ".........................olbsssso.....olbbbsso..................",
    ".........................obooooooo....obslooooooo...............",
    ".........................oollllllbo....ooohlllblboo.............",
    ".........................obbbsbsssso...olbbbsblssbso............",
    "..........................ossssssso....ooobssssosoo.............",
    "...........................ooooooo......ooooooooo...............",
    "................................................................",
];

const FORGOTTEN_HYDRA: [&str; BIG] = [
    ".............6...........ooooooooo..............................",
    ".............666........ohhllhheelo.6...........................",
    "..............666ooo....olhlleoopoooo6..........................",
    ".............obblloooo..olbbeboblbsss666........................",
    "............ohhhhlbeebo.olbssbolbsoooo666ooo....................",
    "............olhhheoopoooobssssoooto.tohllloooo..................",
    "............obllesolsbbbsoosssssso..obllbbbeeso.................",
    "............ohbsssobbsooooloooooo...ohhlheoopoooop..............",
    "............obsbssooooo.olllsLBS....ollbelolllbbso..............",
    "............ooossssstotothbbsBSS....olssbsosssooo6..............",
    ".6..........olboooooorroohhhsHBS....obsbbsooooo...6.............",
    "..6.........oblbbLooooooolhbsLBS....ooobsssstot.t.666...........",
    "..666.......osblsBSS...obbllsBSS....obloooooorroo..666ooo.......",
    "...666ooo..olhlbsLLS...olllssLLS...ohhhbsLooooooo.ohhhhoooo.....",
    "..ohlllooooobllbsLBS...olbbssLBS...olhhssHSS.....ohhhhlbeebo....",
    ".obbhlbseesolbsssSSS...ollbssBSS...ollbsBBS......obbhheoopoooop.",
    ".olhhheoopooooplssBLS..ohhhlsLBS..ohhhllLLS......olhhesohlbllso.",
    ".olllesolllbbsobssLBS..olllbsLBS..olhhhbLBS......olbsssobssoooo.",
    ".olbsssosssoooobssSSS..obbblsSSS..olbblsBSS......osssssoooto.t..",
    ".obssbsoootootlbsssBHS.olllsssBHS.ollhlsHBS......ooobssssso.....",
    ".ooosssssso.obbsbssBSS.olllssbLBSohhllbsLBS.....ohlhoooooo......",
    ".ossoooooo..obssbbssSBSollbbbsBSSobbhhssBSS.....ollbbsBSS.......",
    ".obbssLBS....obbbbssBSSolbblbsBSSolhhhssLBS....ohhhhssHSS.......",
    ".obsssBSS....obsbbbssSBobbllbssBLolblhssLBS....ohhhlsHLS........",
    ".obbsssSSS....olssbsssSBobllsssBSollssssBSS...ohbbhssBSS........",
    ".olbbbssBBS...obbllbssBSohlblbbBSohhhbbsHBS...ohhhhsHLS.........",
    ".obssbsssSSB..osbbsbbssBolbbbsssBollhlssLBS..ohhlhssLBS.........",
    ".ossbssssssSBS.obsssbssSolbsblssBobbllssBSS.ohlbhlssBSS.........",
    "..obsssbsssbBSBobbbbbbssolblhbssohhhllssLBSohhhhhssHLS..........",
    "..osssssssbbssBLobsblbssobbllbssolhhhlssLBSohhhhlssHSS..........",
    "...ossssssbssssSosblsssssollbsssobblbbssBSohbbhlssBBS...........",
    "....osssssbssbbssolbsblssohllbbsohhlhhssHohhhhhbssHSS...........",
    "....oosssssssbsbsobsbbsssollbbbsolhhhbssLolhhhbssHLS............",
    "......osssssbbssbossbssssobsbbbsolbbbsssohlbhlsssBSS............",
    ".......osssssssbbsolbsblsolhhllbollllsssohhhhlssHLS.............",
    "........ossssssbssossbbssolllllsolbbllsohhhhhsssHSS.............",
    ".........osssssssssossblsolbsbbsobllbbsobbhhbssBBS..............",
    "..........osssssssbolhhlsobblllbohhhhbohhhhhbssLBS..............",
    "...........osssssssobllbssolbbbbolllbsohhhlhsssHSS..............",
    "............ossssbsolbssssobllbbolbslsobllbbssBBS...............",
    ".............osbbbsolbooooooooooolbllbohhllhssLBS...............",
    "..............obbsoooohlllllllhlbooooohhhhhlssLBS...............",
    "..............oboohlbbhhbbllsbhbsbllsoohbbhbssBSS...............",
    "..............oohhhhbhhhhhhgghhblhlbblloohhbssHBS...............",
    "............oohhlhhhgghhhhlbbllllbbblbblboosssLBS...............",
    "...........ohlbbhhbbllbbhlbsllbbbbsbbbssblsossBSS...............",
    "..........ohhhgghhhhhllhhbbllblllgglbbbllbbbosHSS...............",
    "........ooolhhhlhhhhlblbbbbbbbbbbbbbbbllbsssoHLS................",
    "......oobohhbooooolbssbbssbbssbbssbbsslbsssbsoSS................",
    ".....ohlhLhhohhllbobbllbbllbbllbbllbblggssbboLSS................",
    "....ohhhlBlohhllbbbobbbbggbbbooooobbbbbssooolooo................",
    "...ohhbbhBobhhbblbssobssbbsoohbblboobbssolbbllbso...............",
    "..ohhhhhhBohhhhhbbbsobblbbbohhhhbbbossssolhhhlbso...............",
    "..olhhhbssolhhhlssssobbbbbohhhhlbbsbosssolhhhbsso...............",
    "..olbbssssolbblsssssosssssolbbhlssbsossobbllsssbso..............",
    "..ollsssssollhlsssssossssbollhhlsbssboHHollbssbsso..............",
    "..olbsssssolllbssssoLBssssolsblsbssbsoLSolbbsbssso..............",
    "..obbsssooobllsssssoBSSBBBosblsssssssoSSobssbbssso..............",
    "..obbsso..ohhbssssoSSSHLLHLolbsbbssssoSsoosblbssbbo.............",
    "...obbso..olbbssssoSSSSSSSSobbbbbssssosso.olbbbssso.............",
    "...oosso..obssboooooo.SSSSSSosbbsooooooo..obsboooooo............",
    ".....oobo..oboohllhsoo.......obbohlllllso..olohllllbo...........",
    ".......o....ooosssssto........obobsssssto..obosssssto...........",
    ".............ooooooo..........oooooooooo....oooooooo............",
];

const FORGOTTEN_WYRM: [&str; BIG] = [
    "................................................................",
    "................................................................",
    ".......................t........................................",
    ".......................t.o......................................",
    "............666666.....ooloo....................11..............",
    "..........669998986llllohlbo.....................11.............",
    ".......llllllllllll9ssolsssso.....................111...........",
    ".ltllll9ssssssssssss8llobsso.......................131..........",
    "..stssss999998888988llloosooo.............111111....11..........",
    "....67988999888878ll9slsoosso...............11431...131.........",
    "....g687788888888llssllsobslbo................1331..121.........",
    "......6688878888llssllss7ollso.................1331..141........",
    "........688888ll8ss8lss87olbsso.................1331.131........",
    ".........6888llss78llss88obsbso..................13311331.......",
    "..........68llss888lss8888olbso..................13331ooo.o.....",
    "..........ll8ss888llss8788obbsso..................1ooobbboooo...",
    ".........llss99788lss88888obblso..................ohhlhplleeo...",
    ".......ll.ss99988llss888887olbsso.................olhhhlebbpbo..",
    "......llss8999988lss8788888obsbso.................olbblbsooooo..",
    ".....llss9999888llss8888788obllso................oolbbbsbohlboop",
    "...ll.ss9999988llsss88888887olsbbo..............ohobbssssoblslbp",
    "..llss698999888lsss788888887olssso.............ohhlobssssossssso",
    ".llss699999788llsss888788888obblbbo............ohhhhooobsooototo",
    "ltss6998988788lsss88888887888olsbso...........ohhhhsHHooooototot",
    ".st6887887788llsss88888888887osbssso..........olbblsBBolssbbsso.",
    "....666877887lsss8887888888888ollbso..........olhhlsHBooooooooo.",
    "...g...66687l8sss8888887888887olsbsso........ohhlhsHHSS.........",
    "..........66lsls88888888887888osbbsso........obbllsBBSS.........",
    "...........l.s8s887888888888878olbsbbo.......olhhlsHBS..........",
    "...........lsls99888878888818881bsb1so.1....ohhhhlsLBS..........",
    "..........l.s8s99877788178818881obl1so.1....obhhbssBSS..........",
    "...........sls9977777771881418141h131bo1...ohhhhlsHHSS..........",
    "...........l9s9877777771881318131b131s141..olhllssLLSS..........",
    "..........6ls987777166141812114ooo4221ooooobhhbbssBSS...........",
    "..........lls8777761..121oooooohhboooohhhllhhhllsHHSS...........",
    "..........lss7776613111oohhllllhlbllohhhhlllhhlssHLSS...........",
    ".........lls7776..131oohbbhlsbllsblobbhhbbllbbbsBBSS............",
    ".........lss766..14oohhhhhhhllhllhlolhhhhhhlbsssHLSS............",
    "........lls66..g.1oglhhghhhghllglbbglhllllsssssHHSS.............",
    "........lts...oooobbhhbohhbbhlbblbsolbssbsssssLBBSS.............",
    ".........st..olggHlggooggooggbbggboggssbssssHHHSSS..............",
    "...........oohhggLSggllgglbggbbggboggsbsssHHHBSSS...............",
    "..........ogbbhhBBohgbllssbbosbbsohhBSBBBBBSSSS.................",
    ".........ohhhhghHohhhhhlblbbbolbbohhhhBSSSSSSSS.................",
    ".........olhhhlbBolhhhhlbbbbsobsHobbllbssssoSS..................",
    "........olbbhssssobbhhlobbsssoBBBobsblooossoSS..................",
    "........ollgssssollhooohooosssoHHobllohhbosoS...................",
    ".......ohhhbsssssolohlhlllbosoHLLBolohhlbboS....................",
    ".......obbbssssooolobbhhsssosoSSSSoobbhlssbo....................",
    "......ohhlsssoo..obolhhhbssosoSSSSSolhhlsbso....................",
    "......olgssso.....ohlllbssssoSSSSSSosbbsbsso....................",
    ".....obbssso......obhlbssssosSSS..osolssbsso....................",
    ".....ollsso.......ohhhbssssosso...ososslssso....................",
    "....ohlsso.......ohhllsssssosso....obolbssbso...................",
    "...ogbsso........olhbsssssosso.....osobssssso...................",
    ".oohssoo.........ohlbssssolssso....obsolllsso...................",
    "olbsoo...........olsssssoobssso....ossolbbsso...................",
    ".ooo.............ossbsso.osssso.....obosbbsso...................",
    "..................ohooooo.olsso.....obsohooooo..................",
    "..................oohlllboobsso.....obsoohlllboo................",
    "..................olblssssossso.....ossollbbssso................",
    "..................oobss5t5t5to.......oooosss5t5t5t..............",
    "....................ooooo................ooooo..................",
    "................................................................",
];

const CAVE_SPIDER: [&str; SPRITE] = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    ".......o..o...o..o..............",
    "......oboobo.oboobo.............",
    "......obbobbooboobo.............",
    ".....obddbddoobbobbo...o........",
    ".....obooboobobdobbo.ooboo......",
    ".....oboobdodbbobbboobbbbbo.....",
    ".....odoobobobbbbbbbobbbebo.....",
    "....obo.obobbbbbbbbbbbbbbedo....",
    "....obo.odokbbbbbbbbbbbbbbo.....",
    "...obdooboodbbbbbbbbbddbddo.....",
    "...obo.obo.obbbbbbbbboodoo......",
    "...odo.odo.odbbbbbbbdo.o........",
    "....o...o...odddbdddo...........",
    ".............ooodooo............",
    "................o...............",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
];

const CAVE_CRAWLER: [&str; SPRITE] = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "..........................o...o.",
    ".........................oao.oao",
    ".........................oaooaao",
    ".........................oaooao.",
    "......o....o....o....o..ooaoao..",
    "....ooboooodooooboooodoobbbbbo..",
    "...obbbbbdddddbbbbbdddddbbbebo..",
    "..obbbbbdddddbbbbbdddddbbbbbbdo.",
    "..obbbbbdddddbbbbbddddddbbbbbo..",
    "..odbbbbdddddbbbbbddddddddbddo..",
    "...odbbdbddddddbbdbdddddoodoo...",
    "....okdokokdokokdokokdoko.o.....",
    "...okkookokookkkookokookko......",
    "...oko..oko..oko..oko..oko......",
    "...oko..oko..oko..oko..oko......",
    "....o....o....o....o....o.......",
    "................................",
    "................................",
    "................................",
    "................................",
];

/// RGBA pixels of a sprite drawn from `art`, one character a pixel; `.`
/// and space are clear and unknown characters fall back to `body`.
fn sprite(
    art: &[&str],
    side: usize,
    origin: (usize, usize),
    palette: &[(char, Rgb)],
    body: Rgb,
) -> Vec<u8> {
    let mut out = vec![0; side * side * 4];
    for (y, row) in art.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch == '.' || ch == ' ' {
                continue;
            }
            let c = palette.iter().find(|(k, _)| *k == ch).map_or(body, |p| p.1);
            let i = ((origin.1 + y) * side + origin.0 + x) * 4;
            out[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    out
}

/// The colours a citizen is painted in, and the tunic colour that stands
/// in for any other character.
pub(super) fn citizen_palette(look: CitizenLook) -> (Vec<(char, Rgb)>, Rgb) {
    let (skin, hair) = match look.folk {
        Folk::Men => ([232, 186, 150], [92, 58, 34]),
        Folk::Dwarf => ([213, 156, 117], [131, 61, 39]),
        Folk::Elf => ([231, 199, 166], [153, 116, 61]),
        Folk::Orc => ([143, 163, 112], [54, 61, 50]),
        Folk::Goblin => ([163, 181, 83], [65, 65, 42]),
        Folk::StagWildblood => ([192, 151, 103], [96, 67, 49]),
        Folk::HareWildblood => ([214, 198, 176], [135, 115, 104]),
        Folk::BoarWildblood => ([169, 148, 130], [71, 58, 49]),
        Folk::HalfElf => ([234, 192, 158], [122, 86, 47]),
    };
    let hair = if look.stage == LifeStage::Elder {
        [168, 164, 166]
    } else {
        hair
    };
    let tunic = match (look.stage, look.outfit) {
        (LifeStage::Baby, _) => [174, 87, 84],
        (LifeStage::Elder, Outfit::Tunic) => [132, 100, 164],
        (LifeStage::Child, Outfit::Tunic) => [80, 159, 121],
        (_, Outfit::Tunic) => [70, 130, 210],
        (_, Outfit::Apron) => [157, 111, 67],
        (_, Outfit::Coat) => [143, 72, 98],
        (_, Outfit::Leather) => [149, 98, 57],
        (_, Outfit::Mail) => [122, 142, 151],
        (_, Outfit::Plate) => [143, 164, 182],
    };
    let outline = [24, 20, 26];
    let palette = vec![
        ('o', outline),
        ('h', hair),
        ('H', mix(hair, [255; 3], 0.27)),
        ('s', skin),
        ('S', scale(skin, 0.81)),
        ('e', [30, 24, 24]),
        ('t', tunic),
        ('T', mix(tunic, [255; 3], 0.3)),
        ('d', scale(tunic, 0.62)),
        ('l', [70, 48, 32]),
        ('k', [200, 170, 80]),
        ('p', [64, 60, 70]),
        ('P', [92, 88, 100]),
        ('b', [70, 48, 32]),
    ];
    (palette, tunic)
}

pub fn citizen_sprite(look: CitizenLook) -> Vec<u8> {
    let (art, origin): (&[&str], _) = match look.stage {
        LifeStage::Baby => (&BABY, (10, 12)),
        LifeStage::Child => (&CHILD, (8, 10)),
        LifeStage::Adult | LifeStage::Elder => (&CITIZEN, (0, 0)),
    };
    let (palette, tunic) = citizen_palette(look);
    let (skin, hair, outline) = (palette[3].1, palette[1].1, palette[0].1);
    let mut out = sprite(art, SPRITE, origin, &palette, tunic);
    if look.stage == LifeStage::Baby {
        return out;
    }

    let adult = look.stage >= LifeStage::Adult;
    let face_y = if adult { 8 } else { 14 };
    let mut paint = |x: usize, y: usize, c: Rgb| {
        let i = (y * SPRITE + x) * 4;
        out[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
    };
    if look.sex == Sex::Female {
        let x = if adult { 23 } else { 20 };
        let highlight = mix(hair, [240, 218, 174], 0.28);
        for dy in 0..10 {
            let x = if dy < 4 { x } else { x + 1 };
            paint(x - 1, face_y + dy, outline);
            paint(x + 2, face_y + dy, outline);
            paint(x, face_y + dy, if dy == 8 { [215, 178, 92] } else { hair });
            paint(
                x + 1,
                face_y + dy,
                if dy % 2 == 0 { highlight } else { hair },
            );
        }
        paint(x + 1, face_y + 10, outline);
        paint(x + 2, face_y + 10, outline);
    }
    match look.folk {
        Folk::Elf | Folk::HalfElf | Folk::Goblin => {
            let x = if adult { 7 } else { 10 };
            let length = match look.folk {
                Folk::Goblin | Folk::Elf => 4,
                Folk::HalfElf => 2,
                _ => 3,
            };
            for dx in 0..length {
                let mut y = face_y + usize::from(dx < 2);
                // An elf's ears sweep up at the tips.
                if look.folk == Folk::Elf && dx == 0 {
                    y -= 2;
                } else if look.folk == Folk::Elf && dx == 1 {
                    y -= 1;
                }
                for side in [x - length + dx, SPRITE - 1 - (x - length + dx)] {
                    paint(side, y - 1, outline);
                    paint(side, y, skin);
                    paint(side, y + 1, scale(skin, 0.68));
                }
            }
        }
        Folk::Dwarf if adult => {
            for y in 11usize..=16 {
                let taper = y.saturating_sub(13);
                for x in (10 + taper)..(22 - taper) {
                    paint(
                        x,
                        y,
                        if x % 3 == 0 {
                            mix(hair, [255; 3], 0.2)
                        } else {
                            hair
                        },
                    );
                }
            }
        }
        Folk::Orc if adult => {
            // A wide mouth with a tusk rising at each end of it.
            for x in 13..=18 {
                paint(x, 12, [48, 56, 38]);
            }
            for x in [12, 19] {
                paint(x, 11, [250, 236, 190]);
                paint(x, 12, [250, 236, 190]);
            }
        }
        Folk::StagWildblood => {
            for side in [false, true] {
                let x = |x| if side { SPRITE - 1 - x } else { x };
                let antler = [214, 179, 132];
                for (dx, dy) in [
                    (10, 7),
                    (10, 6),
                    (9, 5),
                    (9, 4),
                    (8, 3),
                    (8, 2),
                    (10, 3),
                    (11, 2),
                    (11, 1),
                ] {
                    paint(x(dx), face_y - dy, antler);
                }
                paint(x(10), face_y - 1, hair);
            }
        }
        Folk::HareWildblood => {
            for x in [10, 20] {
                for dy in 2..=8 {
                    paint(x + 1, face_y - dy, if dy == 8 { outline } else { skin });
                    if dy < 8 {
                        paint(x, face_y - dy, outline);
                        paint(
                            x + 2,
                            face_y - dy,
                            if dy < 6 { [182, 128, 127] } else { hair },
                        );
                    }
                }
            }
        }
        Folk::BoarWildblood => {
            for x in [9, 22] {
                paint(x, face_y - 5, outline);
                paint(x, face_y - 4, hair);
                paint(x + 1, face_y - 3, skin);
            }
            for x in 13..19 {
                paint(
                    x,
                    face_y + 3,
                    if x == 14 || x == 17 { outline } else { hair },
                );
            }
        }
        _ => {}
    }
    if adult {
        dress_citizen(look.outfit, &mut paint);
    }
    let Some((width, height)) = folk_fit(look.folk) else {
        return out;
    };
    resize_citizen(&out, width, height)
}

fn dress_citizen(outfit: Outfit, paint: &mut impl FnMut(usize, usize, Rgb)) {
    match outfit {
        Outfit::Tunic => {}
        Outfit::Apron => {
            for y in 16..25 {
                for x in 12..20 {
                    paint(
                        x,
                        y,
                        if x == 12 || x == 19 {
                            [107, 72, 46]
                        } else {
                            [200, 160, 104]
                        },
                    );
                }
            }
            for x in 14..18 {
                paint(x, 22, [124, 86, 54]);
            }
        }
        Outfit::Coat => {
            for y in 16..25 {
                let hem = usize::from(y > 21);
                for x in [10 - hem, 11 - hem, 20 + hem, 21 + hem] {
                    paint(x, y, [191, 118, 111]);
                }
                paint(15, y, [80, 39, 62]);
            }
            for y in [16, 19, 22] {
                paint(16, y, [227, 190, 125]);
            }
        }
        Outfit::Leather | Outfit::Mail | Outfit::Plate => {
            let (dark, mid, light) = match outfit {
                Outfit::Leather => ([96, 58, 39], [142, 87, 49], [218, 158, 90]),
                Outfit::Mail => ([67, 82, 91], [111, 133, 143], [186, 205, 205]),
                Outfit::Plate => ([79, 96, 121], [153, 174, 195], [225, 236, 236]),
                _ => unreachable!(),
            };
            for y in 15..22 {
                for x in 9..23 {
                    let rim = x == 9 || x == 22 || y == 21;
                    let highlight = match outfit {
                        Outfit::Leather => (x == 11 || x == 20) && y % 2 == 0,
                        Outfit::Mail => (x + 2 * y) % 4 == 0,
                        Outfit::Plate => y == 15 || (y == 18 && (12..20).contains(&x)),
                        _ => false,
                    };
                    paint(
                        x,
                        y,
                        if rim {
                            dark
                        } else if highlight {
                            light
                        } else {
                            mid
                        },
                    );
                }
            }
            if outfit == Outfit::Plate {
                for y in 4..10 {
                    let inset = usize::from(y == 4) * 2;
                    for x in (9 + inset)..(23 - inset) {
                        let c = if y == 9 {
                            dark
                        } else if y == 4 || x == 14 {
                            light
                        } else {
                            mid
                        };
                        paint(x, y, c);
                    }
                }
                for x in [7, 8, 23, 24] {
                    paint(x, 16, light);
                    paint(x, 17, mid);
                }
            }
        }
    }
}

/// Reshape the common sprite while keeping its feet aligned with the tile.
/// The size a folk's body is stretched to on its sprite, if it is.
pub(super) fn folk_fit(folk: Folk) -> Option<(usize, usize)> {
    match folk {
        Folk::Dwarf => Some((34, 28)),
        Folk::Elf => Some((30, 34)),
        Folk::HalfElf => Some((30, 32)),
        Folk::Orc => Some((36, 34)),
        Folk::Goblin => Some((33, 24)),
        _ => None,
    }
}

fn resize_citizen(src: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0; SPRITE * SPRITE * 4];
    for y in 0..height {
        let dy = y as isize + SPRITE as isize - height as isize;
        if dy < 0 {
            continue;
        }
        for x in 0..width {
            let dx = x as isize + (SPRITE as isize - width as isize) / 2;
            if !(0..SPRITE as isize).contains(&dx) {
                continue;
            }
            let from = ((y * SPRITE / height) * SPRITE + x * SPRITE / width) * 4;
            let to = (dy as usize * SPRITE + dx as usize) * 4;
            out[to..to + 4].copy_from_slice(&src[from..from + 4]);
        }
    }
    out
}

pub fn animal_sprite(species: Species, tame: bool) -> Vec<u8> {
    let body = animal_color(species, tame);
    let art = match species {
        Species::Fernstag | Species::GiantElk => &FERNSTAG,
        Species::Burrowhop
        | Species::Pallidhop
        | Species::DireWolf
        | Species::GiantEagle
        | Species::GiantSpider => &BURROWHOP,
        Species::Tuskhog
        | Species::Delvehog
        | Species::Gloomback
        | Species::Mammoth
        | Species::GreatBoar
        | Species::CaveBear
        | Species::RiverBehemoth => &TUSKHOG,
    };
    sprite(
        art,
        SPRITE,
        (0, 0),
        &[
            ('o', scale(body, 0.35)),
            ('b', body),
            ('d', scale(body, 0.72)),
            ('k', scale(body, 0.5)),
            ('p', [70, 40, 40]),
            ('w', mix(body, [250, 244, 230], 0.6)),
            ('e', [16, 14, 14]),
            ('a', [226, 208, 170]),
        ],
        body,
    )
}

/// Which drawing a monster gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MonsterShape {
    CaveSpider,
    CaveCrawler,
    Beast(BeastKind),
}

/// A monster's picture: its drawing, and whether it is painted in the
/// sickly purple of a forgotten beast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MonsterLook {
    pub shape: MonsterShape,
    pub forgotten: bool,
}

const SPIDER_BODY: Rgb = [77, 51, 89];
const CRAWLER_BODY: Rgb = [128, 102, 64];
/// A forgotten beast has no kind, so it takes one of these bodies.
const FORGOTTEN_BODIES: [BeastKind; 3] = [BeastKind::Giant, BeastKind::Hydra, BeastKind::Wyrm];

impl MonsterLook {
    /// The look of a monster of `breed`. `lore_kind` is the kind of the
    /// lore beast a megabeast is; `seed` (the monster's id) picks a forgotten
    /// beast's body, so the same monster always looks the same.
    pub fn of(breed: MonsterBreed, lore_kind: BeastKind, seed: u32) -> MonsterLook {
        let (shape, forgotten) = match breed {
            MonsterBreed::CaveSpider => (MonsterShape::CaveSpider, false),
            MonsterBreed::CaveCrawler => (MonsterShape::CaveCrawler, false),
            MonsterBreed::Megabeast(_) => (MonsterShape::Beast(lore_kind), false),
            MonsterBreed::Forgotten => (
                MonsterShape::Beast(FORGOTTEN_BODIES[seed as usize % FORGOTTEN_BODIES.len()]),
                true,
            ),
            MonsterBreed::Demon => (MonsterShape::Beast(BeastKind::Demon), false),
        };
        MonsterLook { shape, forgotten }
    }

    /// Every look a monster can have.
    pub fn every() -> Vec<MonsterLook> {
        let look = |shape, forgotten| MonsterLook { shape, forgotten };
        let mut all = vec![
            look(MonsterShape::CaveSpider, false),
            look(MonsterShape::CaveCrawler, false),
            look(MonsterShape::Beast(BeastKind::Demon), false),
        ];
        all.extend(
            BeastKind::ALL
                .into_iter()
                .map(|kind| look(MonsterShape::Beast(kind), false)),
        );
        all.extend(
            FORGOTTEN_BODIES
                .into_iter()
                .map(|kind| look(MonsterShape::Beast(kind), true)),
        );
        all
    }

    /// Side of its square image: cave things are small, great beasts are
    /// drawn at their own size.
    pub fn side(self) -> usize {
        match self.shape {
            MonsterShape::Beast(_) => BIG,
            _ => SPRITE,
        }
    }
}

/// Outline, shadow, base, light and highlight of one material, lit from
/// the top left like the tree crowns.
fn ramp(base: Rgb) -> [Rgb; 5] {
    [
        mix(scale(base, 0.28), [16, 10, 28], 0.35),
        mix(scale(base, 0.58), [30, 20, 60], 0.2),
        base,
        mix(base, [255, 246, 220], 0.28),
        mix(base, [255, 250, 235], 0.58),
    ]
}

/// Body, belly or cloth, horn or beak or wood, and wing or hair, per kind.
fn beast_materials(kind: BeastKind, forgotten: bool) -> [Rgb; 4] {
    if forgotten {
        return [[118, 70, 150], [146, 124, 176], [84, 50, 110], [62, 36, 84]];
    }
    match kind {
        BeastKind::Wyrm => [[84, 108, 50], [226, 206, 150], [176, 138, 84], [66, 82, 56]],
        BeastKind::Roc => [
            [176, 122, 62],
            [232, 208, 160],
            [232, 178, 40],
            [112, 70, 38],
        ],
        BeastKind::Hydra => [
            [46, 142, 120],
            [170, 214, 176],
            [200, 190, 150],
            [28, 84, 86],
        ],
        BeastKind::Giant => [[190, 146, 112], [122, 84, 52], [150, 108, 60], [70, 48, 34]],
        BeastKind::Titan => [[128, 116, 100], [232, 170, 70], [96, 76, 52], [84, 92, 70]],
        BeastKind::Demon => [[170, 24, 28], [44, 32, 40], [120, 60, 40], [120, 26, 50]],
    }
}

/// The letters of a great beast's drawing: `osblh` body, `OSBLH` belly,
/// `12345` horn, `67890` wing, and the shared eye, fire and glow.
fn beast_palette(kind: BeastKind, forgotten: bool) -> Vec<(char, Rgb)> {
    let mut out = Vec::new();
    for (letters, base) in ["osblh", "OSBLH", "12345", "67890"]
        .into_iter()
        .zip(beast_materials(kind, forgotten))
    {
        out.extend(letters.chars().zip(ramp(base)));
    }
    let (eye, glow) = if forgotten {
        ([190, 255, 110], [150, 255, 130])
    } else {
        ([250, 220, 70], [255, 176, 60])
    };
    out.extend([
        ('e', eye),
        ('p', [14, 10, 16]),
        ('t', [240, 232, 210]),
        ('f', [255, 150, 30]),
        ('y', [255, 225, 90]),
        ('r', [214, 60, 24]),
        ('g', glow),
    ]);
    out
}

pub fn monster_sprite(look: MonsterLook) -> Vec<u8> {
    let kind = match look.shape {
        MonsterShape::CaveSpider => {
            return sprite(
                &CAVE_SPIDER,
                SPRITE,
                (0, 0),
                &cave_palette(SPIDER_BODY),
                SPIDER_BODY,
            );
        }
        MonsterShape::CaveCrawler => {
            return sprite(
                &CAVE_CRAWLER,
                SPRITE,
                (0, 0),
                &cave_palette(CRAWLER_BODY),
                CRAWLER_BODY,
            );
        }
        MonsterShape::Beast(kind) => kind,
    };
    let art = match (kind, look.forgotten) {
        (BeastKind::Giant, true) => &FORGOTTEN_GIANT,
        (BeastKind::Hydra, true) => &FORGOTTEN_HYDRA,
        (_, true) => &FORGOTTEN_WYRM,
        (BeastKind::Wyrm, _) => &WYRM,
        (BeastKind::Giant, _) => &GIANT,
        (BeastKind::Roc, _) => &ROC,
        (BeastKind::Hydra, _) => &HYDRA,
        (BeastKind::Titan, _) => &TITAN,
        (BeastKind::Demon, _) => &DEMON,
    };
    sprite(
        art,
        BIG,
        (0, 0),
        &beast_palette(kind, look.forgotten),
        [255, 0, 255],
    )
}

fn cave_palette(body: Rgb) -> [(char, Rgb); 9] {
    [
        ('o', scale(body, 0.3)),
        ('b', body),
        ('d', scale(body, 0.72)),
        ('k', scale(body, 0.5)),
        ('p', [60, 20, 24]),
        ('w', mix(body, [250, 244, 230], 0.45)),
        ('e', [250, 230, 90]),
        ('a', [226, 208, 170]),
        ('f', [255, 190, 60]),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_crop_is_drawn_in_the_colour_of_its_goods_and_no_two_crops_share_one() {
        let mut seen = Vec::new();
        for kind in sim::CropKind::ALL {
            let color = crop_color(kind);
            assert_eq!(color, goods_color(kind.material()), "{}", kind.name());
            assert!(!seen.contains(&color), "{} repeats a colour", kind.name());
            seen.push(color);
        }
    }

    use super::*;
    use crate::render::*;
    use sim::{Map, Pos, Rng, Shape, Tile};
    use std::sync::OnceLock;

    #[test]
    fn each_mechanism_looks_different_and_changes_with_its_state() {
        let image = |kind, on| {
            (0..PX * PX)
                .map(|i| {
                    mech_pixel(
                        MechLook {
                            kind,
                            on,
                            facing: 0,
                        },
                        i % PX,
                        i / PX,
                    )
                })
                .collect::<Vec<_>>()
        };
        let kinds = [
            MechKind::Lever,
            MechKind::Bridge,
            MechKind::Trap,
            MechKind::CageTrap,
            MechKind::StoneFallTrap,
            MechKind::WeaponTrap,
            MechKind::Piston,
        ];
        for (i, &a) in kinds.iter().enumerate() {
            assert_ne!(image(a, true), image(a, false), "{a:?} shows its state");
            assert!(image(a, false).iter().any(Option::is_some));
            for &b in &kinds[i + 1..] {
                assert_ne!(image(a, true), image(b, true));
            }
        }
    }

    fn art() -> &'static Baked {
        static ART: OnceLock<Baked> = OnceLock::new();
        ART.get_or_init(Baked::new)
    }

    fn look(part: TreePart) -> TreeLook {
        TreeLook {
            part,
            wood: material::WOOD,
            marked: false,
            cave: false,
            form: 0,
        }
    }

    fn cave_look(part: TreePart) -> TreeLook {
        TreeLook {
            cave: true,
            ..look(part)
        }
    }

    fn cave_tile(part: TreePart) -> Vec<Option<Rgb>> {
        (0..PX * PX)
            .map(|i| tree_pixel(cave_look(part), i % PX, i / PX))
            .collect()
    }

    fn tile(part: TreePart) -> Vec<Option<Rgb>> {
        (0..PX * PX)
            .map(|i| tree_pixel(look(part), i % PX, i / PX))
            .collect()
    }

    #[test]
    fn trees_draw_a_crown_or_a_tuft_and_marked_corners() {
        let sapling = TreeLook {
            part: TreePart::Sapling,
            wood: material::WOOD,
            marked: true,
            cave: false,
            form: 0,
        };
        assert!(tree_pixel(look(TreePart::Whole), 8, 14).is_some());
        assert_eq!(tree_pixel(sapling, 8, 14), None);
        assert!(tree_pixel(sapling, 15, 15).is_some());
        assert_eq!(tree_pixel(sapling, 0, 0), Some(FELL_MARK));
        assert_eq!(tree_pixel(look(TreePart::Whole), 0, 0), None);
    }

    #[test]
    fn each_tree_part_has_its_own_image_and_none_is_one_flat_colour() {
        let all = TreePart::ALL.map(tile);
        for (i, a) in all.iter().enumerate() {
            let colours: std::collections::BTreeSet<_> = a.iter().flatten().collect();
            assert!(colours.len() > 1, "{:?} is flat", TreePart::ALL[i]);
            assert!(
                a.iter().flatten().count() > 20,
                "{:?} is empty",
                TreePart::ALL[i]
            );
            for (j, b) in all.iter().enumerate().skip(i + 1) {
                assert_ne!(
                    a,
                    b,
                    "{:?} and {:?} match",
                    TreePart::ALL[i],
                    TreePart::ALL[j]
                );
            }
        }
    }

    #[test]
    fn a_fully_grown_tree_draws_a_different_tile_on_each_level() {
        let levels = sim::TREE_HEIGHT;
        let tiles: Vec<_> = (0..levels)
            .map(|l| tile(TreePart::at_level(l, levels)))
            .collect();
        for (i, a) in tiles.iter().enumerate() {
            assert!(tiles[i + 1..].iter().all(|b| a != b), "level {i} repeats");
        }
        assert!(levels > 1);
    }

    #[test]
    fn each_mushroom_part_has_its_own_image_unlike_any_tree_part() {
        let all = TreePart::ALL.map(cave_tile);
        let trees = TreePart::ALL.map(tile);
        for (i, a) in all.iter().enumerate() {
            let colours: std::collections::BTreeSet<_> = a.iter().flatten().collect();
            assert!(colours.len() > 1, "{:?} is flat", TreePart::ALL[i]);
            assert!(a.iter().flatten().count() > 20, "{:?}", TreePart::ALL[i]);
            assert!(
                trees.iter().all(|t| t != a),
                "{:?} is a tree",
                TreePart::ALL[i]
            );
            assert!(
                all[i + 1..].iter().all(|b| b != a),
                "{:?} repeats",
                TreePart::ALL[i]
            );
            for px in a.iter().flatten() {
                assert!(
                    ![LEAVES, LEAVES_DARK, TRUNK].contains(px),
                    "{:?} has tree colours",
                    TreePart::ALL[i]
                );
            }
        }
        let crown = all[5].iter().flatten().count();
        assert!(crown > 4 * all[0].iter().flatten().count());
    }

    #[test]
    fn each_form_of_a_tree_or_mushroom_draws_its_own_crown() {
        for base in [look(TreePart::Crown), cave_look(TreePart::Crown)] {
            let seen: std::collections::BTreeSet<_> = (0..super::super::TREE_FORMS)
                .map(|form| {
                    let tree = TreeLook { form, ..base };
                    (0..PX * PX)
                        .map(|i| tree_pixel(tree, i % PX, i / PX))
                        .collect::<Vec<_>>()
                })
                .collect();
            assert_eq!(seen.len(), usize::from(super::super::TREE_FORMS));
        }
    }

    #[test]
    fn every_form_of_a_marked_tree_has_the_felling_corners() {
        for form in 0..super::super::TREE_FORMS {
            for part in TreePart::ALL {
                let tree = TreeLook {
                    marked: true,
                    form,
                    ..look(part)
                };
                assert_eq!(tree_pixel(tree, 0, 0), Some(FELL_MARK), "{form} {part:?}");
            }
        }
    }

    #[test]
    fn a_marked_mushroom_gets_the_felling_corners_too() {
        let marked = TreeLook {
            marked: true,
            ..cave_look(TreePart::Crown)
        };
        assert_eq!(tree_pixel(marked, 0, 0), Some(FELL_MARK));
    }

    #[test]
    #[ignore = "writes pictures to $I113_OUT"]
    fn dump_the_mushroom_trees() {
        use super::super::preview::Canvas;
        let dir = std::path::PathBuf::from(std::env::var("I113_OUT").unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let rgba = |t: &[Option<Rgb>]| -> Vec<u8> {
            t.iter()
                .flat_map(|p| p.map_or([0, 0, 0, 0], |c| [c[0], c[1], c[2], 255]))
                .collect()
        };
        let side = PX as usize;
        let zoom = 6;
        let cell = (side + 2) * zoom;
        let mut c = Canvas::new(cell * 6, cell * 2);
        for (i, part) in TreePart::ALL.into_iter().enumerate() {
            c.blit((i * cell, 0), &rgba(&cave_tile(part)), side, zoom, false);
            c.blit((i * cell, cell), &rgba(&tile(part)), side, zoom, false);
        }
        let column = [TreePart::Crown, TreePart::Branch, TreePart::Base];
        c.save(&dir.join("mushroom_parts_6x.png"));
        let mut tower = Canvas::new(cell * 2, cell * 3);
        for (i, part) in column.into_iter().enumerate() {
            tower.blit((0, i * cell), &rgba(&cave_tile(part)), side, zoom, false);
        }
        tower.save(&dir.join("mushroom_tower_6x.png"));
    }

    #[test]
    fn a_sapling_is_still_one_small_tile() {
        let drawn = tile(TreePart::Sapling).iter().flatten().count();
        let crown = tile(TreePart::Crown).iter().flatten().count();
        assert!(drawn > 0 && drawn * 3 < crown, "{drawn} against {crown}");
        let rows: Vec<i32> = (0..PX * PX)
            .filter(|&i| tree_pixel(look(TreePart::Sapling), i % PX, i / PX).is_some())
            .map(|i| i / PX)
            .collect();
        assert!(rows.iter().max().unwrap() - rows.iter().min().unwrap() < PX / 2);
    }

    #[test]
    fn only_a_crown_casts_a_shadow() {
        let shades = |part| look(part).shades();
        assert!(shades(TreePart::Whole) && shades(TreePart::Crown));
        assert!(!shades(TreePart::Sapling) && !shades(TreePart::Trunk));
    }

    #[test]
    fn sprites_are_full_rows_and_tame_animals_differ() {
        for art in [&CITIZEN, &FERNSTAG, &BURROWHOP, &TUSKHOG] {
            assert!(art.iter().all(|row| row.chars().count() == SPRITE));
        }
        let sizes = [
            LifeStage::Baby,
            LifeStage::Child,
            LifeStage::Adult,
            LifeStage::Elder,
        ]
        .map(|stage| {
            let rgba = citizen_sprite(CitizenLook::colony(stage, Sex::Male, Outfit::Tunic));
            assert_eq!(rgba.len(), SPRITE * SPRITE * 4);
            rgba.as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] != 0)
                .count()
        });
        assert!(0 < sizes[0] && sizes[0] < sizes[1] && sizes[1] < sizes[2]);
        assert_ne!(
            citizen_sprite(CitizenLook::colony(
                LifeStage::Adult,
                Sex::Male,
                Outfit::Tunic
            )),
            citizen_sprite(CitizenLook::colony(
                LifeStage::Elder,
                Sex::Male,
                Outfit::Tunic
            ))
        );
        for species in Species::EVERY {
            assert_ne!(animal_sprite(species, false), animal_sprite(species, true));
        }
    }

    fn flat(rgba: &[u8]) -> bool {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] != 0)
            .all(|px| {
                *px == rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .find(|p| p[3] != 0)
                    .copied()
                    .unwrap()
            })
    }

    fn opaque(rgba: &[u8]) -> impl Iterator<Item = &[u8; 4]> {
        rgba.as_chunks::<4>().0.iter().filter(|px| px[3] != 0)
    }

    fn great_beasts() -> Vec<MonsterLook> {
        MonsterLook::every()
            .into_iter()
            .filter(|look| matches!(look.shape, MonsterShape::Beast(_)))
            .collect()
    }

    /// The colour a drawing uses most.
    fn dominant(rgba: &[u8]) -> [u8; 4] {
        let mut counts = std::collections::HashMap::new();
        for px in opaque(rgba) {
            *counts.entry(*px).or_insert(0) += 1;
        }
        counts
            .into_iter()
            .max_by_key(|&(px, n)| (n, px))
            .map(|(px, _)| px)
            .unwrap()
    }

    #[test]
    fn every_beast_kind_has_its_own_drawn_sprite() {
        let kinds = [BeastKind::Demon]
            .into_iter()
            .chain(BeastKind::ALL)
            .collect::<Vec<_>>();
        let images: Vec<_> = kinds
            .iter()
            .map(|&kind| monster_sprite(MonsterLook::of(MonsterBreed::Megabeast(0), kind, 0)))
            .collect();
        for (i, image) in images.iter().enumerate() {
            assert!(!flat(image), "{:?} is a flat blob", kinds[i]);
            for other in &images[i + 1..] {
                assert_ne!(image, other);
            }
        }
        for art in [
            &WYRM,
            &GIANT,
            &ROC,
            &HYDRA,
            &TITAN,
            &DEMON,
            &FORGOTTEN_GIANT,
            &FORGOTTEN_HYDRA,
            &FORGOTTEN_WYRM,
        ] {
            assert!(art.iter().all(|row| row.chars().count() == BIG));
        }
        for art in [&CAVE_SPIDER, &CAVE_CRAWLER] {
            assert!(art.iter().all(|row| row.chars().count() == SPRITE));
        }
    }

    #[test]
    fn great_beast_images_are_64_square_and_cave_ones_32() {
        for look in MonsterLook::every() {
            let side = match look.shape {
                MonsterShape::Beast(_) => 64,
                _ => 32,
            };
            assert_eq!(look.side(), side, "{look:?}");
            assert_eq!(monster_sprite(look).len(), side * side * 4, "{look:?}");
        }
    }

    #[test]
    fn every_great_beast_is_shaded_in_several_colours() {
        for look in great_beasts() {
            let image = monster_sprite(look);
            let colours: std::collections::HashSet<_> = opaque(&image).collect();
            assert!(colours.len() >= 4, "{look:?} has {} colours", colours.len());
        }
    }

    #[test]
    fn no_great_beast_has_a_flat_7_by_7_patch() {
        for look in great_beasts() {
            let image = monster_sprite(look);
            let at = |x: usize, y: usize| image[(y * BIG + x) * 4..][..4].to_vec();
            for y in 0..=BIG - 7 {
                for x in 0..=BIG - 7 {
                    let first = at(x, y);
                    let flat = first[3] != 0
                        && (0..7).all(|dy| (0..7).all(|dx| at(x + dx, y + dy) == first));
                    assert!(!flat, "{look:?} has a flat patch at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn each_beast_kind_has_its_own_main_colour() {
        let looks: Vec<_> = great_beasts();
        let main: Vec<_> = looks
            .iter()
            .map(|&l| dominant(&monster_sprite(l)))
            .collect();
        for (i, a) in looks.iter().enumerate() {
            for (j, b) in looks.iter().enumerate().skip(i + 1) {
                if !(a.forgotten && b.forgotten) {
                    assert_ne!(main[i], main[j], "{a:?} and {b:?} share a main colour");
                }
            }
        }
    }

    #[test]
    fn a_megabeast_is_drawn_as_its_lore_kind() {
        for kind in BeastKind::ALL {
            let look = MonsterLook::of(MonsterBreed::Megabeast(3), kind, 9);
            assert_eq!(look.shape, MonsterShape::Beast(kind));
        }
        assert_eq!(
            MonsterLook::of(MonsterBreed::Demon, BeastKind::Wyrm, 0).shape,
            MonsterShape::Beast(BeastKind::Demon)
        );
    }

    #[test]
    fn forgotten_beasts_vary_by_seed_and_keep_their_look() {
        let image = |seed| {
            monster_sprite(MonsterLook::of(
                MonsterBreed::Forgotten,
                BeastKind::Wyrm,
                seed,
            ))
        };
        let all: Vec<_> = (0..3).map(image).collect();
        assert_ne!(all[0], all[1]);
        assert_ne!(all[1], all[2]);
        assert_ne!(all[0], all[2]);
        for seed in 0..30 {
            assert_eq!(image(seed), image(seed));
            assert_eq!(image(seed), all[seed as usize % 3]);
        }
    }

    #[test]
    fn no_monster_breed_is_left_a_square() {
        let lore = BeastKind::Giant;
        let breeds = [
            MonsterBreed::CaveSpider,
            MonsterBreed::CaveCrawler,
            MonsterBreed::Megabeast(0),
            MonsterBreed::Forgotten,
            MonsterBreed::Demon,
        ];
        let every = MonsterLook::every();
        for breed in breeds {
            for seed in 0..6 {
                let look = MonsterLook::of(breed, lore, seed);
                assert!(every.contains(&look), "{breed:?} has no baked image");
                let image = monster_sprite(look);
                let drawn = image
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|px| px[3] != 0)
                    .count();
                let side = look.side();
                assert!(
                    0 < drawn && drawn < side * side * 3 / 4,
                    "{breed:?} fills its tile like a square"
                );
                assert!(!flat(&image));
            }
        }
        assert_ne!(
            monster_sprite(MonsterLook::of(MonsterBreed::CaveSpider, lore, 0)),
            monster_sprite(MonsterLook::of(MonsterBreed::CaveCrawler, lore, 0))
        );
    }

    #[test]
    fn adult_sprite_variants_have_distinct_pixels() {
        use std::collections::HashSet;
        let mut variants = HashSet::new();
        for folk in Folk::ALL {
            for sex in CitizenLook::SEXES {
                for outfit in Outfit::ALL {
                    let look = CitizenLook {
                        stage: LifeStage::Adult,
                        folk,
                        sex,
                        outfit,
                    };
                    let pixels = citizen_sprite(look);
                    assert_eq!(pixels.len(), SPRITE * SPRITE * 4);
                    assert!(variants.insert(pixels), "{look:?} duplicated a sprite");
                }
            }
        }
    }

    #[test]
    fn soil_under_the_sky_is_grass_and_walls_shade_the_floor_beside_them() {
        let mut map = seen_map(8);
        let stone = Tile::new(material::STONE, Shape::Wall).with_revealed(true);
        let (roofed, beside) = (Pos::new(10, 10, 8), Pos::new(4, 10, 8));
        map.set(roofed.up(), stone);
        map.set(beside.offset(-1, 0, 0), stone);
        let out = level(&map, 8, &[]);
        let green = |c: Rgb| c[1] > c[0] && c[1] > c[2];
        assert!(green(pixel(&map, &out, 4, 4, 8, 8)));
        assert!(
            !green(pixel(&map, &out, 10, 10, 8, 8)),
            "a roof turns grass to earth"
        );
        let near = pixel(&map, &out, 4, 10, 0, 8);
        let far = pixel(&map, &out, 4, 10, PX - 1, 8);
        assert!(
            brightness(near) < brightness(far) * 8 / 10,
            "{near:?} against {far:?}"
        );
    }

    fn mark(kind: DigKind) -> Mark {
        Mark {
            kind,
            priority: Priority::DEFAULT,
            blueprint: false,
            unreachable: false,
        }
    }

    #[test]
    fn unreachable_designations_get_a_red_plate() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let lost = Mark {
            unreachable: true,
            ..mark(DigKind::Floor)
        };
        let out = level(&map, 7, &[(p, lost)]);
        assert_eq!(pixel(&map, &out, 3, 3, 1, 1), UNREACHABLE_BACK);
    }

    /// A layered map with everything revealed, so tests see real tiles.
    fn seen_map(surface: i32) -> Map {
        let mut map = Map::layered(1, 1, 1, surface, &mut Rng::new(1));
        let all: Vec<Pos> = (0..map.volume()).map(|i| map.pos_of(i)).collect();
        for p in all {
            let t = map.get(p).unwrap();
            map.set(p, t.with_revealed(true));
        }
        map
    }

    fn level(map: &Map, z: i32, marks: &[(Pos, Mark)]) -> Vec<u8> {
        let (sx, sy, _) = map.size();
        let mut out = vec![0; (sx * PX * sy * PX * 4) as usize];
        let d = designations(map, marks.iter().copied(), z);
        draw_level(art(), map, &d, z, &mut out);
        out
    }

    fn pixel(map: &Map, out: &[u8], x: i32, y: i32, px: i32, py: i32) -> Rgb {
        let row = (map.size().0 * PX) as usize;
        let i = ((y * PX + py) as usize * row + (x * PX + px) as usize) * 4;
        [out[i], out[i + 1], out[i + 2]]
    }

    fn brightness(c: Rgb) -> u32 {
        c.iter().map(|&v| u32::from(v)).sum()
    }

    #[test]
    fn chunks_draw_the_same_pixels_as_the_whole_level() {
        let map = seen_map(8);
        let marks = designations(
            &map,
            [(Pos::new(20, 3, 7), mark(DigKind::Ramp))].into_iter(),
            7,
        );
        let mut whole = vec![0; (map.size().0 * PX * map.size().1 * PX * 4) as usize];
        draw_level(art(), &map, &marks, 7, &mut whole);
        let side = (CHUNK * PX) as usize;
        let mut chunk = vec![0; side * side * 4];
        draw_chunk(art(), &map, &marks, 7, false, (0, 0), &mut chunk);
        let row = (map.size().0 * PX) as usize;
        for y in 0..side {
            assert_eq!(
                chunk[y * side * 4..(y + 1) * side * 4],
                whole[y * row * 4..(y * row + side) * 4]
            );
        }
    }

    #[test]
    fn only_chunks_with_changes_are_dirty() {
        let mut map = Map::layered(2, 2, 1, 8, &mut Rng::new(1));
        let none = vec![Decor::default(); (map.size().0 * map.size().1) as usize];
        let mut cache = LevelCache::default();
        assert_eq!(cache.dirty_chunks(&map, &none, 8, false).len(), 4);
        assert!(cache.dirty_chunks(&map, &none, 8, false).is_empty());

        map.set(Pos::new(20, 3, 7), Tile::new(material::STONE, Shape::Floor));
        assert_eq!(
            cache.dirty_chunks(&map, &none, 8, false),
            vec![(1, 0)],
            "the level below shows through"
        );
        let marks = designations(
            &map,
            [(Pos::new(2, 30, 8), mark(DigKind::Floor))].into_iter(),
            8,
        );
        assert_eq!(cache.dirty_chunks(&map, &marks, 8, false), vec![(0, 1)]);
        assert_eq!(cache.dirty_chunks(&map, &marks, 7, false).len(), 4);
    }

    #[test]
    fn walls_are_brighter_than_floors_and_open_ghosts_are_darker_still() {
        let map = seen_map(8);
        let floor = level(&map, 8, &[]);
        let wall = level(&map, 7, &[]);
        let open = level(&map, 9, &[]);
        let f = brightness(pixel(&map, &floor, 4, 4, 5, 5));
        let w = brightness(pixel(&map, &wall, 4, 4, 5, 5));
        let o = brightness(pixel(&map, &open, 4, 4, 5, 5));
        assert!(w > f, "wall {w} floor {f}");
        assert!(f > o, "floor {f} open {o}");
    }

    #[test]
    fn designations_tint_their_tile_only() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let plain = level(&map, 7, &[]);
        let marked = level(&map, 7, &[(p, mark(DigKind::Channel))]);
        assert_ne!(
            pixel(&map, &plain, 3, 3, 16, 16),
            pixel(&map, &marked, 3, 3, 16, 16)
        );
        assert_eq!(
            pixel(&map, &plain, 4, 3, 16, 16),
            pixel(&map, &marked, 4, 3, 16, 16)
        );
        assert_eq!(
            pixel(&map, &marked, 3, 3, 0, 0),
            dig_color(DigKind::Channel)
        );
    }

    #[test]
    fn blueprints_keep_the_border_but_not_the_tint() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let plain = level(&map, 7, &[]);
        let plan = Mark {
            blueprint: true,
            ..mark(DigKind::Floor)
        };
        let planned = level(&map, 7, &[(p, plan)]);
        assert_eq!(
            pixel(&map, &plain, 3, 3, 16, 16),
            pixel(&map, &planned, 3, 3, 16, 16)
        );
        assert_eq!(pixel(&map, &planned, 3, 3, 0, 0), dig_color(DigKind::Floor));
    }

    #[test]
    fn priority_digit_is_drawn_in_the_corner() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 7);
        let one = level(
            &map,
            7,
            &[(
                p,
                Mark {
                    priority: Priority::HIGHEST,
                    ..mark(DigKind::Floor)
                },
            )],
        );
        let seven = level(
            &map,
            7,
            &[(
                p,
                Mark {
                    priority: Priority::LOWEST,
                    ..mark(DigKind::Floor)
                },
            )],
        );
        assert_eq!(pixel(&map, &one, 3, 3, 4, 2), dig_color(DigKind::Floor));
        assert_eq!(pixel(&map, &one, 3, 3, 2, 2), DIGIT_BACK);
        assert_eq!(pixel(&map, &seven, 3, 3, 2, 2), dig_color(DigKind::Floor));
    }

    #[test]
    fn unrevealed_rock_hides_its_material() {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        map.set(Pos::new(2, 2, 3), Tile::new(material::ORE, Shape::Wall));
        let out = level(&map, 3, &[]);
        let ore: Vec<Rgb> = (0..PX)
            .flat_map(|py| (0..PX).map(move |px| (px, py)))
            .map(|(px, py)| pixel(&map, &out, 2, 2, px, py))
            .collect();
        assert!(
            ore.iter()
                .all(|&c| brightness(c) < brightness(UNKNOWN) + 20)
        );
    }

    fn ground(map: &Map, z: i32, stock: &[Pos], piles: &[(Pos, Goods)]) -> Vec<u8> {
        let (sx, sy, _) = map.size();
        let mut decor = designations(map, std::iter::empty(), z);
        lay_ground(
            map,
            &mut decor,
            stock.iter().copied(),
            piles.iter().copied(),
            z,
        );
        let mut out = vec![0; (sx * PX * sy * PX * 4) as usize];
        draw_level(art(), map, &decor, z, &mut out);
        out
    }

    #[test]
    fn stockpiles_hatch_and_goods_draw_one_block_per_fill() {
        let map = seen_map(8);
        let p = Pos::new(3, 3, 8);
        let plain = level(&map, 8, &[]);
        let stock = ground(&map, 8, &[p], &[]);
        assert_ne!(
            pixel(&map, &plain, 3, 3, 4, 4),
            pixel(&map, &stock, 3, 3, 4, 4)
        );
        assert_eq!(
            pixel(&map, &plain, 4, 3, 4, 4),
            pixel(&map, &stock, 4, 3, 4, 4)
        );

        let two = Goods::new(material::ORE, 15).unwrap();
        let out = ground(&map, 8, &[], &[(p, two)]);
        let ore = goods_color(material::ORE);
        assert_eq!(pixel(&map, &out, 3, 3, 21, 21), ore);
        assert_eq!(pixel(&map, &out, 3, 3, 9, 21), ore);
        assert_eq!(pixel(&map, &out, 3, 3, 18, 18), GOODS_EDGE);
        assert_ne!(pixel(&map, &out, 3, 3, 21, 9), ore, "third slot is empty");
    }

    #[test]
    fn goods_changes_dirty_their_chunk() {
        let map = Map::layered(2, 2, 1, 8, &mut Rng::new(1));
        let mut cache = LevelCache::default();
        let mut decor = designations(&map, std::iter::empty(), 8);
        cache.dirty_chunks(&map, &decor, 8, false);
        let goods = Goods::new(material::STONE, 5).unwrap();
        lay_ground(
            &map,
            &mut decor,
            std::iter::empty(),
            [(Pos::new(20, 20, 8), goods)].into_iter(),
            8,
        );
        assert_eq!(cache.dirty_chunks(&map, &decor, 8, false), vec![(1, 1)]);
    }

    #[test]
    fn glyphs_mark_stairs_and_ramps() {
        let mut map = seen_map(8);
        let seen = |s| Tile::new(material::SOIL, s).with_revealed(true);
        map.set(Pos::new(2, 2, 8), seen(Shape::Stair));
        map.set(Pos::new(5, 2, 8), seen(Shape::Ramp));
        let out = level(&map, 8, &[]);
        assert_eq!(pixel(&map, &out, 2, 2, 6, 6), GLYPH);
        assert_eq!(pixel(&map, &out, 5, 2, 15, 8), GLYPH);
        assert_ne!(pixel(&map, &out, 5, 2, 15, 15), GLYPH, "ramps are hollow");
        assert_ne!(pixel(&map, &out, 6, 2, 6, 6), GLYPH);
    }

    #[test]
    fn furniture_and_sites_draw_over_a_zone_tint_that_covers_only_its_level() {
        let map = seen_map(8);
        let (sx, sy, _) = map.size();
        let draw = |pieces: &[Pos], sites: &[Pos], zones: &[(sim::Area, ZoneKind)]| {
            let mut decor = designations(&map, std::iter::empty(), 8);
            let shop = Furniture::Workshop(WorkshopKind::Smelter);
            lay_rooms(
                &map,
                &mut decor,
                pieces
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| (p, if i == 0 { Furniture::Bed } else { shop })),
                sites.iter().enumerate().map(|(i, &p)| {
                    (
                        p,
                        if i == 0 {
                            Piece::Furniture(Furniture::Bed)
                        } else {
                            Piece::Wall
                        },
                    )
                }),
                zones.iter().copied(),
                8,
            );
            let mut out = vec![0; (sx * PX * sy * PX * 4) as usize];
            draw_level(art(), &map, &decor, 8, &mut out);
            out
        };
        let plain = draw(&[], &[], &[]);
        let room = sim::Area::new(Pos::new(1, 1, 8), Pos::new(3, 2, 8));
        let below = sim::Area::new(Pos::new(5, 5, 7), Pos::new(6, 6, 7));
        let zoned = draw(
            &[Pos::new(2, 1, 8), Pos::new(6, 1, 8)],
            &[Pos::new(4, 4, 8), Pos::new(1, 5, 8)],
            &[(room, ZoneKind::Bedroom), (below, ZoneKind::Dormitory)],
        );
        assert_ne!(
            pixel(&map, &plain, 3, 2, 1, 1),
            pixel(&map, &zoned, 3, 2, 1, 1)
        );
        assert_eq!(
            pixel(&map, &plain, 4, 2, 1, 1),
            pixel(&map, &zoned, 4, 2, 1, 1)
        );
        assert_eq!(
            pixel(&map, &plain, 5, 5, 1, 1),
            pixel(&map, &zoned, 5, 5, 1, 1)
        );
        assert_eq!(pixel(&map, &zoned, 2, 1, 12, 8), BED_PILLOW);
        assert_eq!(pixel(&map, &zoned, 2, 1, 12, 21), BED_BLANKET);
        assert_eq!(pixel(&map, &zoned, 2, 1, 6, 20), BED_FRAME);
        assert_ne!(
            pixel(&map, &zoned, 4, 4, 6, 12),
            pixel(&map, &plain, 4, 4, 6, 12)
        );
        assert_ne!(pixel(&map, &zoned, 4, 4, 12, 8), BED_PILLOW);
        assert_eq!(pixel(&map, &zoned, 6, 1, 4, 16), BENCH_FRAME);
        assert_eq!(pixel(&map, &zoned, 6, 1, 8, 16), BENCH_TOP);
        assert_eq!(pixel(&map, &zoned, 6, 1, 15, 15), [230, 120, 40]);
        assert_ne!(
            pixel(&map, &zoned, 1, 5, 2, 6),
            pixel(&map, &plain, 1, 5, 2, 6)
        );
        assert_eq!(
            pixel(&map, &zoned, 1, 5, 15, 15),
            pixel(&map, &plain, 1, 5, 15, 15)
        );
    }
}
