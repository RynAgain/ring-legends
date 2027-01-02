//! The stock panel: a ledger of goods by category, then the colony.

use super::*;
use crate::render::icons::Icon;
use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use sim::MaterialId;

type Goods = &'static [(&'static str, &'static [MaterialId])];

/// Every counted good in exactly one category. Food and drink hold only
/// what a citizen can eat or drink.
pub(crate) const LEDGER: &[(&str, Goods)] = &[
    (
        "Food and drink",
        &[
            ("Meals", &[material::MEAL]),
            ("Good meals", &[material::GOOD_MEAL]),
            ("Fine meals", &[material::FINE_MEAL]),
            ("Extravagant meals", &[material::EXTRAVAGANT_MEAL]),
            ("Food", &[material::FOOD]),
            ("Cured meat", &[material::CURED]),
            ("Meat", &[material::MEAT]),
            (
                "Crops",
                &[material::SUNROOT, material::DIMCAP, material::MIRECAP],
            ),
            ("Berries", &[material::BERRIES]),
            ("Fruit", &[material::APPLES, material::PEARS]),
            ("Drink", &[material::DRINK]),
            ("Brew", &[material::BREW]),
        ],
    ),
    (
        "Farm and animals",
        &[
            (
                "Seeds",
                &[
                    material::SUNROOT_SEED,
                    material::DIMCAP_SEED,
                    material::GOLDGRAIN_SEED,
                    material::FLAX_SEED,
                    material::HOPVINE_SEED,
                    material::MIRECAP_SEED,
                    material::PALEMALT_SEED,
                    material::SILKCAP_SEED,
                ],
            ),
            (
                "Grain and hops",
                &[material::GOLDGRAIN, material::HOPVINE, material::PALEMALT],
            ),
            ("Flour", &[material::FLOUR]),
            ("Hay", &[material::HAY]),
            ("Carcasses", &[material::CARCASS]),
            ("Milk", &[material::MILK]),
            ("Eggs", &[material::EGGS]),
        ],
    ),
    (
        "Cloth and leather",
        &[
            ("Wool", &[material::WOOL]),
            ("Hides", &[material::HIDE]),
            ("Flax", &[material::FLAX]),
            ("Silkcap", &[material::SILKCAP]),
            ("Cloth", &[material::CLOTH]),
            ("Leather", &[material::LEATHER]),
        ],
    ),
    (
        "Books",
        &[
            ("Paper", &[material::PAPER]),
            ("Parchment", &[material::PARCHMENT]),
            ("Ink", &[material::INK]),
            ("Bindings", &[material::BINDING]),
        ],
    ),
    (
        "Materials",
        &[
            ("Wood", &[material::WOOD]),
            ("Wood: oak", &[material::OAK]),
            ("Wood: birch", &[material::BIRCH]),
            ("Wood: pine", &[material::PINE]),
            ("Wood: willow", &[material::WILLOW]),
            ("Wood: fungus wood", &[material::FUNGUS_WOOD]),
            ("Wood: applewood", &[material::APPLEWOOD]),
            ("Wood: pearwood", &[material::PEARWOOD]),
            ("Planks", &[material::PLANKS]),
            ("Charcoal", &[material::CHARCOAL]),
            ("Medicine", &[material::MEDICINE]),
            ("Bones", &[material::BONE]),
            ("Beast bones", &material::BEAST_BONES),
            (
                "Bone carvings",
                &[material::BONE_CARVING, material::BEAST_CARVING],
            ),
            ("Blocks", &[material::BLOCK]),
            ("Metal", &[material::METAL]),
            ("Copper", &[material::COPPER_BAR]),
            ("Tin", &[material::TIN_BAR]),
            ("Iron", &[material::IRON_BAR]),
            ("Bronze", &[material::BRONZE_BAR]),
            ("Steel", &[material::STEEL_BAR]),
            (
                "Fine stone",
                &[material::ALABASTER, material::MARBLE, material::OBSIDIAN],
            ),
            (
                "Gems",
                &[
                    material::AMETHYST,
                    material::GARNET,
                    material::SAPPHIRE,
                    material::RUBY,
                    material::DIAMOND,
                ],
            ),
            ("Cut gems", &[material::CUT_GEM]),
            ("Demon ash", &[material::DEMON_ASH]),
            ("Silver", &[material::SILVER]),
            ("Gold", &[material::GOLD]),
            ("Syluvel", &[material::SYLUVEL]),
            ("Copper coins", &[material::COPPER_COINS]),
            ("Silver coins", &[material::SILVER_COINS]),
            ("Gold coins", &[material::GOLD_COINS]),
            ("Syluvel coins", &[material::SYLUVEL_COINS]),
        ],
    ),
];

const NAME_WIDTH: f32 = 170.0;
const COUNT_WIDTH: f32 = 60.0;
/// The words after a count, such as where loose goods lie.
const NOTE_WIDTH: f32 = 230.0;

fn ledger_row(cells: Vec<Cell>) -> Row {
    Row {
        action: None,
        cells,
        flat: None,
    }
}

fn goods_row(world: &World, name: &str, goods: &[MaterialId]) -> Row {
    let n: u32 = goods.iter().map(|&m| world.stock(m)).sum();
    let n = world.counted(n);
    let tone = if n == 0 { Tone::Dim } else { Tone::Normal };
    let name = match goods.first() {
        Some(&m) => Cell::text(name).icon(Icon::Goods(m)),
        None => Cell::text(name),
    };
    ledger_row(vec![name, Cell::text(n.to_string()).tone(tone)])
}

fn ledger_table(rows: Vec<Row>) -> Block {
    let table = widgets::table(
        &[("", NAME_WIDTH), ("", COUNT_WIDTH), ("", NOTE_WIDTH)],
        rows,
    );
    widgets::flex(table, &[0, 2], 60.0)
}

fn count_row(name: &str, n: impl ToString) -> Row {
    ledger_row(vec![Cell::text(name), Cell::text(n.to_string())])
}

/// The stock panel as a page: a table a category, then the colony.
pub(crate) fn stock_page(sim: &Sim) -> Page {
    let world = &sim.world;
    let mut blocks = vec![Block::Header(Cell::text("Stock (F3)"))];
    for (category, goods) in LEDGER {
        blocks.push(Block::Section((*category).to_string()));
        let mut rows: Vec<Row> = goods
            .iter()
            // A kind of wood is part of the Wood row, so it shows only
            // when there is some.
            .filter(|(_, ms)| !material::WOOD_KINDS.contains(&ms[0]) || world.stock(ms[0]) > 0)
            .map(|(name, ms)| goods_row(world, name, ms))
            .collect();
        if *category == "Food and drink" {
            let water = if world.water_in_reach() { "yes" } else { "no" };
            rows.push(count_row("Water", water));
        }
        blocks.push(ledger_table(rows));
    }
    blocks.push(Block::Section("Things".to_string()));
    blocks.push(ledger_table(things_rows(world)));
    blocks.push(Block::Section("Colony".to_string()));
    blocks.extend(colony_blocks(sim));
    Page { blocks }
}

fn things_rows(world: &World) -> Vec<Row> {
    let mut rows = vec![count_row("Items", world.items().len())];
    rows.extend(
        sim::ArmsCategory::ALL
            .iter()
            .map(|&c| count_row(c.name(), world.arms_count(c))),
    );
    let stored: u32 = world
        .stockpile()
        .iter()
        .filter_map(|p| world.piles().get(p))
        .map(|pile| u32::from(pile.amount))
        .sum();
    rows.push(ledger_row(vec![
        Cell::text("Loose goods"),
        Cell::text(world.loose_goods().to_string()),
        Cell::text(format!(
            "{stored} in {} stockpile tiles",
            world.stockpile().len()
        ))
        .tone(Tone::Dim),
    ]));
    rows
}

fn colony_blocks(sim: &Sim) -> Vec<Block> {
    let world = &sim.world;
    let beds = world
        .furniture()
        .values()
        .filter(|&&f| f == Furniture::Bed)
        .count();
    let rooms = world
        .zones()
        .iter()
        .filter(|(_, z)| z.kind == ZoneKind::Bedroom);
    let (bedrooms, taken) = rooms.fold((0, 0), |(n, t), (_, z)| {
        (n + 1, t + usize::from(z.owner.is_some()))
    });
    let note = |text: String| Block::Note(text, Tone::Normal);
    vec![
        ledger_table(vec![count_row("Wealth", world.wealth())]),
        note(format!("Folk {}", hud::folk_mix_text(world))),
        note(format!(
            "Dig jobs {} ({} waiting, {} planned, {} unreachable)",
            world.jobs().len(),
            world.open_jobs(),
            world.jobs().iter().filter(|(_, j)| j.blueprint).count(),
            world.unreachable_jobs().len()
        )),
        note(format!(
            "Beds {beds} built, {} to build   Bedrooms {taken} of {bedrooms} taken",
            world.sites().values().filter(|s| s.piece == BED).count()
        )),
        note(format!(
            "Workshops {}, {} orders   Farm plots {}",
            world.workshops().len(),
            world
                .workshops()
                .values()
                .map(|w| u32::from(w.orders))
                .sum::<u32>(),
            world.farms().len()
        )),
        note(format!(
            "Trees {}   Animals {} ({} tame)   Deaths {}",
            world.trees().len(),
            world.animals().len(),
            world.animals().iter().filter(|(_, a)| a.tame()).count(),
            sim.deaths
        )),
    ]
}
