//! Plain-English names and cost text for pieces, items, crops and seasons.

use super::*;

pub(crate) fn linked_text(tiles: usize) -> String {
    match tiles {
        0 => "anywhere".to_string(),
        1 => "1 linked tile".to_string(),
        n => format!("{n} linked tiles"),
    }
}

pub(crate) fn season_name(season: Season) -> &'static str {
    match season {
        Season::Spring => "Spring",
        Season::Summer => "Summer",
        Season::Autumn => "Autumn",
        Season::Winter => "Winter",
    }
}

pub(crate) fn crop_name(kind: CropKind) -> &'static str {
    kind.name()
}

pub(crate) fn piece_name(piece: Piece) -> &'static str {
    match piece {
        Piece::Furniture(Furniture::Bed) => "bed",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Stonecutter)) => "stonecutter",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Smelter)) => "smelter",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter)) => "carpenter",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)) => "forge",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Butcher)) => "butcher",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Smokehouse)) => "smokehouse",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Kitchen)) => "kitchen",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Brewery)) => "brewery",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Mechanic)) => "mechanic",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Loom)) => "loom",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Tannery)) => "tannery",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Scriptorium)) => "scriptorium",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Quern)) => "quern",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Millstone)) => "millstone",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Saw)) => "saw",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::TripHammer)) => "trip-hammer",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Jeweler)) => "jeweler",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaForge)) => "magma forge",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaSmelter)) => "magma smelter",
        Piece::Furniture(Furniture::Bellows) => "bellows",
        Piece::Furniture(Furniture::Belt(_)) => "belt",
        Piece::Furniture(Furniture::Chute) => "chute",
        Piece::Furniture(Furniture::Lift) => "lift",
        Piece::Furniture(Furniture::Track) => "track",
        Piece::Furniture(Furniture::MotorTrack) => "motor track",
        Piece::Furniture(Furniture::TrackStop) => "track stop",
        Piece::Furniture(Furniture::Bookcase) => "bookcase",
        Piece::Furniture(Furniture::WeaponRack) => "weapon rack",
        Piece::Furniture(Furniture::ArmorStand) => "armor stand",
        Piece::Furniture(Furniture::ArcheryTarget) => "archery target",
        Piece::Furniture(Furniture::Ballista) => "ballista",
        Piece::Furniture(Furniture::Catapult) => "catapult",
        Piece::Furniture(Furniture::Axle) => "axle",
        Piece::Furniture(Furniture::Gear) => "gear",
        Piece::Furniture(Furniture::WaterWheel) => "water wheel",
        Piece::Furniture(Furniture::Windmill) => "windmill",
        Piece::Furniture(Furniture::Treadmill) => "treadmill",
        Piece::Furniture(Furniture::Motor) => "motor",
        Piece::Furniture(Furniture::Pump) => "pump",
        Piece::Furniture(Furniture::ScrewPump) => "screw pump",
        Piece::Furniture(Furniture::Cistern) => "cistern",
        Piece::Furniture(Furniture::Annex) => "bench",
        Piece::Furniture(Furniture::Chair) => "chair",
        Piece::Furniture(Furniture::Table) => "table",
        Piece::Furniture(Furniture::Well) => "well",
        Piece::Furniture(Furniture::CompostBin) => "compost bin",
        Piece::Furniture(Furniture::Depot) => "trade depot",
        Piece::Furniture(Furniture::OfferingPlace) => "offering place",
        Piece::Furniture(Furniture::Coffin) => "coffin",
        Piece::Furniture(Furniture::Statue) => "statue",
        Piece::Furniture(Furniture::Chest) => "chest",
        Piece::Furniture(Furniture::Wardrobe) => "wardrobe",
        Piece::Wall => "wall",
        Piece::Floor => "floor",
        Piece::Stair => "stair",
        Piece::Ramp => "ramp",
        Piece::Mechanism(MechKind::Lever) => "lever",
        Piece::Mechanism(MechKind::Bridge) => "bridge",
        Piece::Mechanism(MechKind::Trap) => "spike trap",
        Piece::Mechanism(MechKind::CageTrap) => "cage trap",
        Piece::Mechanism(MechKind::StoneFallTrap) => "stone-fall trap",
        Piece::Mechanism(MechKind::WeaponTrap) => "weapon trap",
        Piece::Mechanism(MechKind::Piston) => "piston wall",
        Piece::Mechanism(MechKind::PlumbPipe) => "pipe",
        Piece::Mechanism(MechKind::Floodgate) => "floodgate",
        Piece::Mechanism(MechKind::Grate) => "grate",
        Piece::Mechanism(MechKind::Door) => "door",
        Piece::Mechanism(MechKind::Hatch) => "hatch",
        Piece::Mechanism(MechKind::PressurePlate) => "pressure plate",
        Piece::Mechanism(MechKind::StockpileSensor) => "stockpile sensor",
        Piece::Mechanism(MechKind::EnemySensor) => "enemy sensor",
        Piece::Mechanism(MechKind::WaterSensor) => "water sensor",
    }
}

pub(crate) fn mech_look(mech: &Mech, tick: u64, wet: bool) -> render::MechLook {
    let on = match mech {
        Mech::PlumbPipe => wet,
        Mech::Floodgate(g) | Mech::Grate(g) | Mech::Door(g) | Mech::Hatch(g) => g.shut,
        Mech::Lever(l) => l.thrown,
        Mech::Bridge(b) => b.raised,
        Mech::Trap(t) => t.ready(tick),
        Mech::Piston(p) => p.extended,
        Mech::Plate(p) => p.down,
        Mech::Sensor(s) => s.on,
    };
    let facing = match mech {
        Mech::Piston(p) => p.facing,
        Mech::Trap(t) => u8::from(t.held.is_some()),
        _ => 0,
    };
    render::MechLook {
        kind: mech.kind(),
        on,
        facing,
    }
}

pub(crate) fn item_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Chair => "chair",
        ItemKind::Table => "table",
        ItemKind::Bed => "bed",
        ItemKind::Barrel => "barrel",
        ItemKind::Box => "box",
        ItemKind::Pick => "pick",
        ItemKind::Axe => "axe",
        ItemKind::Mechanism => "mechanism",
        ItemKind::Stool => "stool",
        ItemKind::Ladder => "ladder",
        ItemKind::Drum => "drum",
        ItemKind::Pipe => "pipe",
        ItemKind::Book => "book",
        ItemKind::Sword => "sword",
        ItemKind::Spear => "spear",
        ItemKind::Hammer => "war hammer",
        ItemKind::Bow => "bow",
        ItemKind::Shield => "shield",
        ItemKind::Helm => "helm",
        ItemKind::Mail => "mail",
        ItemKind::Greaves => "greaves",
        ItemKind::Clothes => "clothes",
        ItemKind::WinterClothes => "winter clothes",
        ItemKind::Ring => "ring",
        ItemKind::MagicRing => "magic ring",
        ItemKind::Amulet => "magic amulet",
        ItemKind::Arrow => "arrow",
        ItemKind::Bolt => "bolt",
        ItemKind::BallistaBolt => "ballista bolt",
        ItemKind::Coffin => "coffin",
        ItemKind::Statue => "statue",
        ItemKind::PlainRing => "plain ring",
        ItemKind::PlainAmulet => "plain amulet",
        ItemKind::Crown => "crown",
        ItemKind::Chest => "chest",
        ItemKind::Wardrobe => "wardrobe",
    }
}

/// An item with what it is made of. The metal says enough of plain
/// jewellery: "gold ring", where one with power is a "gold magic ring".
pub(crate) fn made_item(material: sim::MaterialId, kind: ItemKind) -> String {
    format!("{} {}", render::made_of(material), bare_name(kind))
}

fn bare_name(kind: ItemKind) -> &'static str {
    let name = item_name(kind);
    name.strip_prefix("plain ").unwrap_or(name)
}

/// What a thing's name ends with when a gem is set in it, or nothing.
pub(crate) fn set_with(gem: Option<sim::MaterialId>) -> String {
    gem.map_or(String::new(), |g| {
        let a = if sim::material::ash_kind(g).is_some() {
            ""
        } else {
            "a "
        };
        format!(" set with {a}{}", render::material_name(g))
    })
}

pub(crate) fn quality_name(q: Quality) -> &'static str {
    match q {
        Quality::Plain => "plain",
        Quality::Good => "good",
        Quality::Fine => "fine",
        Quality::Superior => "superior",
        Quality::Masterwork => "masterwork",
    }
}

/// What one order makes, for example "2 block" or "1 wood chair".
pub(crate) fn product_text(recipe: Recipe) -> String {
    match recipe.product {
        Product::Bulk { material, .. } if sim::material::is_coins(material) => {
            render::material_name(material).to_owned()
        }
        Product::Bulk { material, makes } => {
            format!("{makes} {}", render::material_name(material))
        }
        Product::Brew { makes } => format!("{makes} brew"),
        Product::Item(kind) if recipe.input == sim::material::METAL => {
            format!("1 {}, any metal", item_name(kind))
        }
        Product::Item(kind) => {
            format!("1 {}", made_item(recipe.input, kind))
        }
        Product::Set(kind) => format!("1 {} set with a gem", bare_name(kind)),
    }
}

/// The recipe line of a workshop page, for example "Makes 2 block from 1 stone".
/// Casting takes magma and water beside the forge, so it has no count.
pub(crate) fn recipe_text(product: &str, recipe: Recipe) -> String {
    if recipe.input == sim::material::WATER {
        return format!("Casts {product} from magma and water");
    }
    format!("Makes {product} from {}", input_text(recipe))
}

/// What a recipe takes, for example "1 stone", "3 any food" or "4 any food,
/// 2 kinds of food at least".
pub(crate) fn input_text(recipe: Recipe) -> String {
    let what = cost_word(recipe.input);
    if let Product::Set(kind) = recipe.product {
        format!("{} {what} + 1 {}", recipe.cost, bare_name(kind))
    } else if let Some((second, n)) = recipe.also {
        format!("{} {what} + {n} {}", recipe.cost, cost_word(second))
    } else if recipe.kinds > 1 {
        format!(
            "{} {what}, {} kinds of food at least",
            recipe.cost, recipe.kinds
        )
    } else {
        format!("{} {what}", recipe.cost)
    }
}

/// A material as a cost names it: a cost in plain metal takes any bar.
pub(crate) fn cost_word(m: sim::MaterialId) -> &'static str {
    if m == sim::material::METAL {
        "any metal"
    } else {
        render::material_name(m)
    }
}

/// One part of a cost, for example "2 stone or ore".
pub(crate) fn part_text(part: &sim::Part) -> String {
    if part.materials == sim::BUILD_MATERIALS {
        return format!("{} of any material", part.amount);
    }
    let names: Vec<_> = part.materials.iter().map(|&m| cost_word(m)).collect();
    format!("{} {}", part.amount, names.join(" or "))
}

/// What a piece costs, for example "2 stone or ore + 1 any metal".
pub(crate) fn cost_text(piece: Piece) -> String {
    let mechanism = matches!(piece, Piece::Mechanism(_)) && piece.item().is_some();
    if let Some(kind) = piece.item()
        && !mechanism
    {
        return format!("1 {} of any material", item_name(kind));
    }
    let made = mechanism.then(|| "1 mechanism".to_string());
    let parts = piece.cost().iter().map(part_text);
    made.into_iter()
        .chain(parts)
        .collect::<Vec<_>>()
        .join(" + ")
}
