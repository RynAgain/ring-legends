//! The hand-made code art: palette, tile shapes and creature sprites, all
//! 32 pixels a tile. [`super::baked`] bakes these into the tiles drawn.

use super::{CitizenLook, Folk, Goods, ItemLook, MechLook, Outfit, PlotLook, Rgb, TreeLook};
use sim::{
    CropKind, DigKind, Furniture, ItemKind, LifeStage, MaterialId, MechKind, Piece, Sex, Species,
    WorkshopKind, ZoneKind, material,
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
const FELL_MARK: Rgb = [236, 176, 48];
/// 5x5 item shapes, one row per entry, high bit on the left.
fn item_glyph(kind: ItemKind) -> [u8; 5] {
    match kind {
        ItemKind::Chair => [0b10000, 0b10000, 0b11111, 0b10001, 0b10001],
        ItemKind::Table => [0b11111, 0b11111, 0b01010, 0b01010, 0b01010],
        ItemKind::Bed => [0b00000, 0b10011, 0b11111, 0b11111, 0b10001],
        ItemKind::Barrel => [0b01110, 0b10001, 0b11111, 0b10001, 0b01110],
        ItemKind::Pick => [0b11111, 0b10101, 0b00100, 0b00100, 0b00100],
        ItemKind::Mechanism => [0b01110, 0b11011, 0b10101, 0b11011, 0b01110],
        ItemKind::Axe => [0b11010, 0b11110, 0b11010, 0b00010, 0b00010],
        ItemKind::Stool => [0b00000, 0b11111, 0b10001, 0b10001, 0b10001],
        ItemKind::Ladder => [0b10001, 0b11111, 0b10001, 0b11111, 0b10001],
        ItemKind::Drum => [0b01110, 0b11111, 0b10001, 0b10001, 0b01110],
        ItemKind::Pipe => [0b00001, 0b00010, 0b00100, 0b01000, 0b10000],
        ItemKind::Book => [0b01110, 0b11011, 0b11011, 0b11011, 0b01110],
        ItemKind::Sword => [0b00100, 0b00100, 0b00100, 0b11111, 0b00100],
        ItemKind::Spear => [0b00100, 0b01110, 0b00100, 0b00100, 0b00100],
        ItemKind::Bow => [0b01100, 0b10010, 0b10001, 0b10010, 0b01100],
        ItemKind::Shield => [0b11111, 0b11111, 0b11111, 0b01110, 0b00100],
        ItemKind::Helm => [0b01110, 0b11111, 0b10001, 0b10001, 0b00000],
        ItemKind::Mail => [0b11011, 0b11111, 0b01110, 0b01110, 0b01110],
        ItemKind::Greaves => [0b11011, 0b11011, 0b11011, 0b11011, 0b11011],
        ItemKind::Arrow => [0b00001, 0b00010, 0b00100, 0b01000, 0b11100],
        ItemKind::Bolt => [0b00000, 0b00100, 0b11111, 0b00100, 0b00000],
        ItemKind::BallistaBolt => [0b00000, 0b01110, 0b11111, 0b01110, 0b00000],
    }
}

/// An item is its shape, drawn two pixels to a dot, in its material's
/// colour on a dark plate in the middle of the tile, with a block in the
/// corner when more lie under it.
pub(super) fn item_pixel(look: ItemLook, px: i32, py: i32) -> Option<Rgb> {
    let color = goods_color(look.material);
    if look.more && (23..=27).contains(&px) && (23..=27).contains(&py) {
        let edge = px == 23 || py == 23 || px == 27 || py == 27;
        return Some(if edge { GOODS_EDGE } else { color });
    }
    if !(9..=22).contains(&px) || !(9..=22).contains(&py) {
        return None;
    }
    let dot = |x: i32, y: i32| {
        let (dx, dy) = ((x - 11).div_euclid(2), (y - 11).div_euclid(2));
        (0..5).contains(&dx)
            && (0..5).contains(&dy)
            && item_glyph(look.kind)[dy as usize] >> (4 - dx) & 1 == 1
    };
    Some(if dot(px, py) {
        if !dot(px, py - 1) || !dot(px - 1, py) {
            scale(color, 1.18)
        } else {
            color
        }
    } else if dot(px - 1, py - 1) {
        scale(GOODS_EDGE, 2.2)
    } else {
        GOODS_EDGE
    })
}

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

pub fn material_color(m: MaterialId) -> Rgb {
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
        material::MYTHRIL => [70, 80, 96],
        m if material::kind(m) == material::Kind::Gem => [96, 92, 102],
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
    let rate = if m == material::MYTHRIL { 6 } else { rate };
    Some((goods_color(m), rate))
}

pub fn goods_color(m: MaterialId) -> Rgb {
    match m {
        material::ORE => [222, 182, 64],
        material::FOOD => [196, 120, 64],
        material::DRINK => [80, 150, 230],
        material::BLOCK => [176, 176, 186],
        material::METAL => [196, 206, 220],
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
        material::MEAL => [226, 140, 90],
        material::BREW => [190, 130, 40],
        material::COPPER_ORE => [200, 112, 58],
        material::TIN_ORE => [188, 194, 198],
        material::IRON_ORE => [170, 86, 62],
        material::SILVER => [214, 218, 226],
        material::GOLD => [238, 198, 68],
        material::MYTHRIL => [150, 228, 242],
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
    if !(6..=25).contains(&px) || !(3..=28).contains(&py) {
        return None;
    }
    Some(if px == 6 || px == 25 || py == 3 || py == 28 {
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

/// A chair seen from above: a seat with a back along the top.
fn chair_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(9..=22).contains(&px) || !(6..=25).contains(&py) {
        return None;
    }
    Some(if py <= 9 || px == 9 || px == 22 || py == 25 {
        BENCH_FRAME
    } else if py == 10 {
        scale(BENCH_TOP, 0.72)
    } else if py == 17 {
        scale(BENCH_TOP, 0.86)
    } else {
        BENCH_TOP
    })
}

/// A table seen from above: a wide plank top with a dark rim.
fn table_pixel(px: i32, py: i32) -> Option<Rgb> {
    if !(2..=29).contains(&px) || !(6..=25).contains(&py) {
        return None;
    }
    Some(if px == 2 || px == 29 || py == 6 || py == 25 {
        BENCH_FRAME
    } else if py == 12 || py == 19 {
        scale(BENCH_TOP, 0.86)
    } else if py == 24 {
        scale(BENCH_TOP, 0.72)
    } else {
        BENCH_TOP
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
        | Furniture::Ballista
        | Furniture::Catapult => table_pixel(px, py),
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
        Furniture::Axle => (py >= 14 && py <= 17 && px >= 1 && px <= 30).then_some(if px % 8 < 2 {
            POWER_BRASS
        } else {
            MECH_WOOD
        }),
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
        Furniture::Treadmill => (px >= 3 && px <= 28 && py >= 6 && py <= 25)
            .then_some(if py % 4 == 0 { MECH_IRON } else { MECH_WOOD }),
        Furniture::Pump => (d2 < 100 || (px >= 14 && px <= 17 && py <= 6)).then_some(if d2 < 36 {
            PIPE_WATER
        } else {
            MECH_IRON
        }),
        Furniture::ScrewPump => {
            (px >= 12 && px <= 19 && py >= 3 && py <= 28).then_some(if (px + py) % 6 < 3 {
                MECH_IRON
            } else {
                POWER_BRASS
            })
        }
        _ => (px >= 6 && px <= 25 && py >= 8 && py <= 23).then_some(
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
    let frame = px < 7 || px > 24 || py < 5;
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
            if dx == 0 || dy == 0 || dx == last || dy == last {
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

pub fn dig_color(kind: DigKind) -> Rgb {
    match kind {
        DigKind::Floor => [240, 200, 60],
        DigKind::Stair => [80, 200, 230],
        DigKind::Channel => [240, 130, 50],
        DigKind::Ramp => [110, 220, 110],
        DigKind::Remove => [200, 120, 230],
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
    }
}

/// A sapling is a small tuft, a grown tree a round crown over a trunk.
/// Trees marked for felling get notched corners.
pub(super) fn tree_pixel(look: TreeLook, px: i32, py: i32) -> Option<Rgb> {
    let edge = |v: i32| !(4..=PX - 5).contains(&v);
    if look.marked && edge(px) && edge(py) {
        return Some(FELL_MARK);
    }
    let (dx, dy) = (px * 2 - (PX - 1), py * 2 - (PX - 1));
    let d2 = dx * dx + dy * dy;
    if look.grown {
        if d2 <= 26 * 26 {
            Some(if d2 > 22 * 22 { LEAVES_DARK } else { LEAVES })
        } else if (14..=17).contains(&px) && py >= 26 {
            Some(TRUNK)
        } else {
            None
        }
    } else if d2 <= 10 * 10 {
        Some(LEAVES)
    } else {
        ((15..=16).contains(&px) && (21..=25).contains(&py)).then_some(TRUNK)
    }
}

/// The ground a grown tree's crown shades, offset down and to the right.
pub(super) fn tree_shadow(px: i32, py: i32) -> bool {
    let (dx, dy) = (px * 2 - (PX + 5), py * 2 - (PX + 5));
    dx * dx + dy * dy <= 26 * 26
}

/// Lights a crown from the top left and clumps its leaves, varied per tree.
pub(super) fn shade_leaf(c: Rgb, seed: u32, px: i32, py: i32) -> Rgb {
    if c != LEAVES && c != LEAVES_DARK {
        return c;
    }
    let hue = [[52, 118, 58], [62, 126, 50], [44, 108, 66]][(seed % 3) as usize];
    let base = if c == LEAVES_DARK {
        scale(hue, 0.62)
    } else {
        hue
    };
    let light = 1.18 - (px + py) as f32 / (2 * PX) as f32 * 0.42;
    let clump = noise(px / 4 + seed as i32, py / 4, 9) % 4;
    let glint = noise(px + seed as i32, py, 13).is_multiple_of(17) && c == LEAVES;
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

/// RGBA pixels of a sprite drawn from `art`, one character a pixel; `.`
/// and space are clear and unknown characters fall back to `body`.
fn sprite(art: &[&str], origin: (usize, usize), palette: &[(char, Rgb)], body: Rgb) -> Vec<u8> {
    let mut out = vec![0; SPRITE * SPRITE * 4];
    for (y, row) in art.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch == '.' || ch == ' ' {
                continue;
            }
            let c = palette.iter().find(|(k, _)| *k == ch).map_or(body, |p| p.1);
            let i = ((origin.1 + y) * SPRITE + origin.0 + x) * 4;
            out[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    out
}

pub fn citizen_sprite(look: CitizenLook) -> Vec<u8> {
    let (art, origin): (&[&str], _) = match look.stage {
        LifeStage::Baby => (&BABY, (10, 12)),
        LifeStage::Child => (&CHILD, (8, 10)),
        LifeStage::Adult | LifeStage::Elder => (&CITIZEN, (0, 0)),
    };
    let (skin, hair) = match look.folk {
        Folk::Men => ([232, 186, 150], [92, 58, 34]),
        Folk::Dwarf => ([213, 156, 117], [131, 61, 39]),
        Folk::Elf => ([231, 199, 166], [153, 116, 61]),
        Folk::Orc => ([143, 163, 112], [54, 61, 50]),
        Folk::Goblin => ([163, 181, 83], [65, 65, 42]),
        Folk::StagWildblood => ([192, 151, 103], [96, 67, 49]),
        Folk::HareWildblood => ([214, 198, 176], [135, 115, 104]),
        Folk::BoarWildblood => ([169, 148, 130], [71, 58, 49]),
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
    let mut out = sprite(
        art,
        origin,
        &[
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
        ],
        tunic,
    );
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
        Folk::Elf | Folk::Goblin => {
            let x = if adult { 7 } else { 10 };
            let length = if look.folk == Folk::Goblin { 4 } else { 3 };
            for dx in 0..length {
                let y = face_y + usize::from(dx < 2);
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
            for x in [11, 20] {
                paint(x, 11, [244, 225, 173]);
                paint(x, 12, [214, 197, 149]);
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
    let (width, height) = match look.folk {
        Folk::Dwarf => (34, 28),
        Folk::Elf => (30, 34),
        Folk::Orc => (36, 34),
        Folk::Goblin => (33, 24),
        _ => return out,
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
        Species::Fernstag => &FERNSTAG,
        Species::Burrowhop | Species::Pallidhop => &BURROWHOP,
        Species::Tuskhog | Species::Delvehog | Species::Gloomback => &TUSKHOG,
    };
    sprite(
        art,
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

#[cfg(test)]
mod tests {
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

    #[test]
    fn trees_draw_a_crown_or_a_tuft_and_marked_corners() {
        let grown = TreeLook {
            grown: true,
            marked: false,
        };
        let sapling = TreeLook {
            grown: false,
            marked: true,
        };
        assert!(tree_pixel(grown, 8, 14).is_some());
        assert_eq!(tree_pixel(sapling, 8, 14), None);
        assert!(tree_pixel(sapling, 15, 15).is_some());
        assert_eq!(tree_pixel(sapling, 0, 0), Some(FELL_MARK));
        assert_eq!(tree_pixel(grown, 0, 0), None);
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

    #[test]
    fn items_draw_their_shape_in_their_material_and_a_dot_for_more() {
        let chair = ItemLook {
            kind: ItemKind::Chair,
            material: material::WOOD,
            more: false,
        };
        let wood = goods_color(material::WOOD);
        assert_eq!(item_pixel(chair, 12, 12), Some(wood));
        assert_eq!(item_pixel(chair, 14, 11), Some(GOODS_EDGE));
        assert_eq!(item_pixel(chair, 9, 9), Some(GOODS_EDGE));
        assert_eq!(item_pixel(chair, 25, 25), None);
        let pile = ItemLook {
            more: true,
            ..chair
        };
        assert_eq!(item_pixel(pile, 25, 25), Some(wood));
        let shapes: std::collections::BTreeSet<_> =
            ItemKind::ALL.into_iter().map(item_glyph).collect();
        assert_eq!(shapes.len(), ItemKind::ALL.len());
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
