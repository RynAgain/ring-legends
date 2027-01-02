//! Workshops. A workshop is furniture, planned and built like a bed. It
//! holds a count of orders. A citizen with the crafting labor fetches the
//! recipe's input a load at a time, works it at the bench and leaves the
//! product there, where haulers pick it up like any loose goods. A
//! workshop's profile can name who may work there, and links can tie
//! it to stockpiles it takes input from or gives products to. A standing
//! order keeps a stock of the product: whenever the colony has fewer
//! units than that, the workshop gets orders to make up the gap. A
//! workshop knows a few recipes and works one at a time. Some make bulk
//! goods, others finished items. A bench covers several tiles around its
//! work tile, which is the tile its record, orders and crafter belong to;
//! the rest are annex furniture that goes with it. A profile can also set
//! the skill a crafter needs, and a bench in a burrow can fetch input only
//! from piles in that burrow.

use std::collections::{BTreeMap, BTreeSet};

use super::bones::BUTCHER_BONES;
use super::haul::{Pile, Waiting};
use super::items::Quality;
use super::{Citizen, CitizenId, Fetch, Furniture, ItemFetch, ItemId, ItemKind, World};
use crate::{Event, Labors, MAX_LEVEL, Magic, MaterialId, Pos, Skills, material};

/// Crafters one assignment pass sends out.
pub const CRAFT_TRIPS_PER_PASS: usize = 8;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum WorkshopKind {
    Stonecutter,
    Smelter,
    Carpenter,
    Forge,
    Butcher,
    Smokehouse,
    Kitchen,
    Brewery,
    /// Makes mechanisms, which levers, bridges and traps are built with.
    Mechanic,
    /// Weaves wool into cloth.
    Loom,
    /// Cures hides into leather.
    Tannery,
    /// Makes paper, parchment, ink and bindings, which books are made of.
    Scriptorium,
    /// Hand mill: sunroot into flour, worked by a citizen.
    Quern,
    /// Powered mill: sunroot into flour. See [`super::mills`].
    Millstone,
    /// Powered saw: wood into planks. See [`super::mills`].
    Saw,
    /// Powered forge, a little rougher than hand work. See
    /// [`super::mills`].
    TripHammer,
    /// Cuts gems. See [`super::jewels`].
    Jeweler,
    /// A forge that works only while magma is in reach. See [`super::heat`].
    MagmaForge,
    /// A smelter of the same kind.
    MagmaSmelter,
}

/// What an order makes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Product {
    Bulk {
        material: MaterialId,
        makes: u16,
    },
    /// One item made of the recipe's input.
    Item(ItemKind),
    /// Fills an empty barrel with `makes` units of brew.
    Brew {
        makes: u16,
    },
    /// Sets the input, a cut gem, in a finished item of the kind.
    Set(ItemKind),
}

/// Units of brew a batch puts in a barrel, by what it is brewed from.
const SUNROOT_BREW: u16 = 3;
const DIMCAP_BREW: u16 = 2;
const BERRY_BREW: u16 = 2;
const FRUIT_BREW: u16 = 3;
const GRAIN_BREW: u16 = 3;
const HOP_BREW: u16 = 3;
const MALT_BREW: u16 = 3;

/// The kitchen's meal tiers, basic to extravagant: base ingredients one
/// order takes, the fewest different food groups (kinds) among them, the meals it makes
/// and the ticks of work. Tune a tier here.
const BASIC_INPUT: u16 = 2;
const BASIC_KINDS: u8 = 0;
const BASIC_MAKES: u16 = 2;
const BASIC_TICKS: u32 = 60;
const GOOD_INPUT: u16 = 3;
const GOOD_KINDS: u8 = 0;
const GOOD_MAKES: u16 = 2;
const GOOD_TICKS: u32 = 70;
const FINE_INPUT: u16 = 4;
const FINE_KINDS: u8 = 2;
const FINE_MAKES: u16 = 2;
const FINE_TICKS: u32 = 80;
const EXTRAVAGANT_INPUT: u16 = 6;
const EXTRAVAGANT_KINDS: u8 = 3;
const EXTRAVAGANT_MAKES: u16 = 2;
const EXTRAVAGANT_TICKS: u32 = 100;

/// A kind of thing the colony keeps a count of.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Stock {
    Bulk(MaterialId),
    Item(ItemKind, MaterialId),
}

/// What one order takes and makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Recipe {
    pub input: MaterialId,
    pub cost: u16,
    /// The fewest different materials the `cost` units must be, for a
    /// recipe that takes [`material::BASE_FOOD`]; 0 for any other.
    pub kinds: u8,
    pub ticks: u32,
    pub product: Product,
    /// A second ingredient and its units, for a recipe that takes two.
    pub also: Option<(MaterialId, u16)>,
}

impl Recipe {
    /// One bar of `a` and one of `b` smelted together.
    const fn alloy(
        a: MaterialId,
        b: MaterialId,
        ticks: u32,
        output: MaterialId,
        makes: u16,
    ) -> Recipe {
        Recipe {
            also: Some((b, 1)),
            ..Recipe::bulk(a, 1, ticks, output, makes)
        }
    }

    const fn bulk(
        input: MaterialId,
        cost: u16,
        ticks: u32,
        output: MaterialId,
        makes: u16,
    ) -> Recipe {
        Recipe {
            input,
            cost,
            kinds: 0,
            ticks,
            product: Product::Bulk {
                material: output,
                makes,
            },
            also: None,
        }
    }

    const fn item(input: MaterialId, cost: u16, ticks: u32, kind: ItemKind) -> Recipe {
        Recipe {
            input,
            cost,
            kinds: 0,
            ticks,
            product: Product::Item(kind),
            also: None,
        }
    }

    const fn brew(input: MaterialId, cost: u16, ticks: u32, makes: u16) -> Recipe {
        Recipe {
            input,
            cost,
            kinds: 0,
            ticks,
            product: Product::Brew { makes },
            also: None,
        }
    }

    /// A meal from `cost` base ingredients, at least `kinds` of them
    /// different, in any mix.
    const fn meal(cost: u16, kinds: u8, ticks: u32, output: MaterialId, makes: u16) -> Recipe {
        Recipe {
            kinds,
            ..Recipe::bulk(material::BASE_FOOD, cost, ticks, output, makes)
        }
    }

    const fn set(kind: ItemKind) -> Recipe {
        Recipe {
            product: Product::Set(kind),
            ..Recipe::item(material::CUT_GEM, 1, super::jewels::SET_TICKS, kind)
        }
    }

    /// The kind of finished item a crafter brings to the bench for it.
    pub fn brings(&self) -> Option<ItemKind> {
        match self.product {
            Product::Brew { .. } => Some(ItemKind::Barrel),
            Product::Set(kind) => Some(kind),
            Product::Bulk { .. } | Product::Item(_) => None,
        }
    }

    /// Whether the recipe takes any base food, in a mix.
    pub fn mixed(&self) -> bool {
        self.input == material::BASE_FOOD
    }

    /// Every ingredient and the units of it one order takes.
    pub fn parts(&self) -> impl Iterator<Item = (MaterialId, u16)> + use<> {
        [Some((self.input, self.cost)), self.also]
            .into_iter()
            .flatten()
    }

    /// Units of all ingredients one order takes.
    pub fn total(&self) -> u16 {
        self.parts().map(|(_, n)| n).sum()
    }

    /// Whether a batch holds more than one material.
    pub(super) fn blend(&self) -> bool {
        self.mixed() || self.also.is_some()
    }

    /// Whether `m` is one of the ingredients a bench can be told not to
    /// take for this recipe. A recipe for any metal takes each metal.
    pub fn uses(&self, m: MaterialId) -> bool {
        self.parts().any(|(i, _)| {
            i == m
                || i == material::METAL && material::is_bar(m)
                || matches!(
                    i,
                    material::WOOD | material::PLANKS | material::GEM | material::CUT_GEM
                ) && material::matches(i, m)
        }) || self.mixed() && material::is_base_food(m)
    }

    pub fn stock(&self) -> Stock {
        match self.product {
            // An alloy is kept and counted as itself, not as any bar.
            Product::Bulk { material, .. } if self.also.is_some() => Stock::Bulk(material),
            Product::Bulk { material, .. } => Stock::Bulk(material::class(material)),
            Product::Brew { .. } => Stock::Bulk(material::BREW),
            Product::Item(kind) | Product::Set(kind) => Stock::Item(kind, self.input),
        }
    }

    /// Units one order makes.
    pub fn makes(&self) -> u16 {
        match self.product {
            Product::Bulk { makes, .. } | Product::Brew { makes } => makes,
            Product::Item(_) | Product::Set(_) => 1,
        }
    }
}

/// Stone and bars one statue takes, and the ticks to carve or cast it.
const STATUE_STONE: u16 = 3;
const STATUE_BARS: u16 = 3;
const STATUE_TICKS: u32 = 200;

const STONECUTTER: &[Recipe] = &[
    Recipe::bulk(material::STONE, 2, 60, material::BLOCK, 2),
    Recipe::item(material::STONE, 1, 80, ItemKind::Chair),
    Recipe::item(material::STONE, 2, 100, ItemKind::Table),
    Recipe::item(material::STONE, 3, 100, ItemKind::Bed),
    Recipe::item(material::STONE, 1, 80, ItemKind::Mechanism),
    Recipe::item(material::STONE, 3, 100, ItemKind::Coffin),
    Recipe::item(
        material::STONE,
        STATUE_STONE,
        STATUE_TICKS,
        ItemKind::Statue,
    ),
    Recipe::item(material::STONE, 2, 90, ItemKind::Chest),
    Recipe::item(material::STONE, 3, 100, ItemKind::Wardrobe),
];
const SMELTER: &[Recipe] = &[
    Recipe::bulk(material::ORE, 2, 80, material::METAL, 1),
    // Alloys take named bars and are only made when ordered.
    Recipe::alloy(
        material::COPPER_BAR,
        material::TIN_BAR,
        100,
        material::BRONZE_BAR,
        2,
    ),
    Recipe::alloy(
        material::IRON_BAR,
        material::CHARCOAL,
        120,
        material::STEEL_BAR,
        1,
    ),
    Recipe::bulk(material::WOOD, 1, 60, material::CHARCOAL, 1),
];
const CARPENTER: &[Recipe] = &[
    Recipe::item(material::WOOD, 1, 60, ItemKind::Chair),
    Recipe::item(material::WOOD, 2, 80, ItemKind::Table),
    Recipe::item(material::WOOD, 3, 90, ItemKind::Bed),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Barrel),
    Recipe::item(material::WOOD, 1, 50, ItemKind::Stool),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Ladder),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Drum),
    Recipe::item(material::WOOD, 1, 60, ItemKind::Pipe),
    Recipe::item(material::WOOD, 2, 80, ItemKind::Bow),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Spear),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Shield),
    Recipe::item(material::WOOD, 1, 40, ItemKind::Arrow),
    Recipe::item(material::WOOD, 2, 60, ItemKind::BallistaBolt),
    Recipe::item(material::WOOD, 3, 90, ItemKind::Coffin),
    Recipe::item(material::BONE, 1, 40, ItemKind::Arrow),
    Recipe::item(material::BONE, 1, 40, ItemKind::Bolt),
    Recipe::bulk(material::BONE, 2, 80, material::BONE_CARVING, 1),
    Recipe::item(material::BONE, 2, 80, ItemKind::Helm),
    Recipe::item(material::BONE, 6, 120, ItemKind::Mail),
    Recipe::item(material::BONE, 4, 100, ItemKind::Greaves),
    Recipe::bulk(material::BEAST_BONE, 1, 80, material::BEAST_CARVING, 1),
    Recipe::item(material::BEAST_BONE, 1, 80, ItemKind::Helm),
    Recipe::item(material::BEAST_BONE, 3, 120, ItemKind::Mail),
    Recipe::item(material::BEAST_BONE, 2, 100, ItemKind::Greaves),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Box),
    Recipe::item(material::WOOD, 2, 80, ItemKind::Chest),
    Recipe::item(material::WOOD, 3, 90, ItemKind::Wardrobe),
];
/// The metals a forge order can name, besides any metal.
const METALS: [MaterialId; 5] = [
    material::COPPER_BAR,
    material::TIN_BAR,
    material::IRON_BAR,
    material::BRONZE_BAR,
    material::STEEL_BAR,
];

/// How many of `list` take a bar of any metal.
const fn metal_recipes(list: &[Recipe]) -> usize {
    let (mut i, mut n) = (0, 0);
    while i < list.len() {
        if list[i].input == material::METAL {
            n += 1;
        }
        i += 1;
    }
    n
}

const fn with_metals(list: &[Recipe]) -> usize {
    list.len() + METALS.len() * metal_recipes(list)
}

/// [`FORGE_BASE`], then each of its metal recipes again for each of
/// [`METALS`], then [`FORGE_LATER`], [`FORGE_LAST`], [`FORGE_COINS`],
/// [`FORGE_BOX`], [`FORGE_STATUES`] and [`FORGE_CHEST`] the same way. Saves
/// keep a recipe's place in this list: a new forge recipe or metal goes
/// after all that are here.
const fn forge_recipes<const N: usize>() -> [Recipe; N] {
    let mut out = [FORGE_BASE[0]; N];
    let mut at = 0;
    let mut part = 0;
    while part < 7 {
        let list = [
            FORGE_BASE,
            FORGE_LATER,
            FORGE_LAST,
            FORGE_COINS,
            FORGE_BOX,
            FORGE_STATUES,
            FORGE_CHEST,
        ][part];
        let mut i = 0;
        while i < list.len() {
            out[at] = list[i];
            at += 1;
            i += 1;
        }
        let mut m = 0;
        while m < METALS.len() {
            let mut i = 0;
            while i < list.len() {
                if list[i].input == material::METAL {
                    out[at] = Recipe {
                        input: METALS[m],
                        ..list[i]
                    };
                    at += 1;
                }
                i += 1;
            }
            m += 1;
        }
        part += 1;
    }
    out
}

const FORGE: &[Recipe] = &forge_recipes::<
    {
        with_metals(FORGE_BASE)
            + with_metals(FORGE_LATER)
            + with_metals(FORGE_LAST)
            + with_metals(FORGE_COINS)
            + with_metals(FORGE_BOX)
            + with_metals(FORGE_STATUES)
            + with_metals(FORGE_CHEST)
    },
>();

const FORGE_LATER: &[Recipe] = &[Recipe::item(material::METAL, 2, 100, ItemKind::Hammer)];

const FORGE_LAST: &[Recipe] = &[Recipe::item(material::METAL, 3, 120, ItemKind::Coffin)];

/// Ticks to strike one bar into coins.
const COIN_TICKS: u32 = 40;

const fn coins(metal: MaterialId, coins: MaterialId) -> Recipe {
    Recipe::bulk(metal, 1, COIN_TICKS, coins, 1)
}

const FORGE_COINS: &[Recipe] = &[
    coins(material::COPPER_BAR, material::COPPER_COINS),
    coins(material::SILVER, material::SILVER_COINS),
    coins(material::GOLD, material::GOLD_COINS),
    coins(material::SYLUVEL, material::SYLUVEL_COINS),
];

const FORGE_BOX: &[Recipe] = &[Recipe::item(material::METAL, 2, 100, ItemKind::Box)];

const FORGE_STATUES: &[Recipe] = &[
    Recipe::item(material::METAL, STATUE_BARS, STATUE_TICKS, ItemKind::Statue),
    Recipe::item(
        material::SILVER,
        STATUE_BARS,
        STATUE_TICKS,
        ItemKind::Statue,
    ),
    Recipe::item(material::GOLD, STATUE_BARS, STATUE_TICKS, ItemKind::Statue),
    Recipe::item(
        material::SYLUVEL,
        STATUE_BARS,
        STATUE_TICKS,
        ItemKind::Statue,
    ),
];

const FORGE_CHEST: &[Recipe] = &[
    Recipe::item(material::METAL, 2, 100, ItemKind::Chest),
    Recipe::item(material::METAL, 3, 120, ItemKind::Wardrobe),
];

const FORGE_BASE: &[Recipe] = &[
    Recipe::item(material::METAL, 1, 90, ItemKind::Pick),
    Recipe::item(material::METAL, 1, 90, ItemKind::Axe),
    Recipe::item(material::METAL, 2, 100, ItemKind::Sword),
    Recipe::item(material::METAL, 1, 80, ItemKind::Spear),
    Recipe::item(material::METAL, 2, 100, ItemKind::Shield),
    Recipe::item(material::METAL, 1, 80, ItemKind::Helm),
    Recipe::item(material::METAL, 3, 120, ItemKind::Mail),
    Recipe::item(material::METAL, 2, 100, ItemKind::Greaves),
    Recipe::item(material::METAL, 1, 40, ItemKind::Bolt),
    // Casting takes the magma and water beside the forge, not goods.
    Recipe::bulk(material::WATER, 0, 100, material::OBSIDIAN, 2),
    // Magic items: the maker needs arcane skill too (see `crate::magic`).
    Recipe::item(material::WOOD, 1, 120, ItemKind::MagicRing),
    Recipe::item(material::SILVER, 1, 140, ItemKind::MagicRing),
    Recipe::item(material::METAL, 1, 140, ItemKind::MagicRing),
    Recipe::item(material::GOLD, 1, 160, ItemKind::MagicRing),
    Recipe::item(material::SYLUVEL, 1, 200, ItemKind::MagicRing),
    Recipe::item(material::WOOD, 2, 140, ItemKind::Amulet),
    Recipe::item(material::SILVER, 2, 160, ItemKind::Amulet),
    Recipe::item(material::METAL, 2, 160, ItemKind::Amulet),
    Recipe::item(material::GOLD, 2, 180, ItemKind::Amulet),
    Recipe::item(material::SYLUVEL, 2, 240, ItemKind::Amulet),
];

const BUTCHER: &[Recipe] = &[Recipe::bulk(material::CARCASS, 1, 50, material::MEAT, 3)];
const SMOKEHOUSE: &[Recipe] = &[Recipe::bulk(material::MEAT, 3, 80, material::CURED, 3)];
/// Meals take any base food in a mix; the first four lines are the tiers
/// and the first is the basic meal.
const KITCHEN: &[Recipe] = &[
    Recipe::meal(
        BASIC_INPUT,
        BASIC_KINDS,
        BASIC_TICKS,
        material::MEAL,
        BASIC_MAKES,
    ),
    Recipe::meal(
        GOOD_INPUT,
        GOOD_KINDS,
        GOOD_TICKS,
        material::GOOD_MEAL,
        GOOD_MAKES,
    ),
    Recipe::meal(
        FINE_INPUT,
        FINE_KINDS,
        FINE_TICKS,
        material::FINE_MEAL,
        FINE_MAKES,
    ),
    Recipe::meal(
        EXTRAVAGANT_INPUT,
        EXTRAVAGANT_KINDS,
        EXTRAVAGANT_TICKS,
        material::EXTRAVAGANT_MEAL,
        EXTRAVAGANT_MAKES,
    ),
    Recipe::bulk(material::BERRIES, 3, 60, material::MEDICINE, 1),
    Recipe::bulk(material::DIMCAP, 3, 60, material::MEDICINE, 1),
];
const MECHANIC: &[Recipe] = &[
    Recipe::item(material::METAL, 1, 70, ItemKind::Mechanism),
    Recipe::item(material::WOOD, 1, 60, ItemKind::Mechanism),
];
const LOOM: &[Recipe] = &[
    Recipe::bulk(material::WOOL, 2, 70, material::CLOTH, 1),
    Recipe::item(material::CLOTH, 2, 80, ItemKind::Bed),
    Recipe::item(material::CLOTH, 2, 80, ItemKind::Clothes),
    Recipe::bulk(material::FLAX, 2, 70, material::CLOTH, 1),
    Recipe::bulk(material::SILKCAP, 2, 70, material::CLOTH, 1),
    Recipe::item(material::CLOTH, 4, 120, ItemKind::WinterClothes),
];
const TANNERY: &[Recipe] = &[
    Recipe::bulk(material::HIDE, 1, 70, material::LEATHER, 1),
    Recipe::item(material::LEATHER, 2, 80, ItemKind::Bed),
    Recipe::item(material::LEATHER, 2, 80, ItemKind::Clothes),
    Recipe::item(material::LEATHER, 4, 120, ItemKind::WinterClothes),
];
const SCRIPTORIUM: &[Recipe] = &[
    Recipe::bulk(material::HAY, 2, 60, material::PAPER, 2),
    Recipe::bulk(material::WOOD, 2, 70, material::PAPER, 2),
    Recipe::bulk(material::HIDE, 1, 70, material::PARCHMENT, 2),
    Recipe::bulk(material::WOOD, 2, 60, material::INK, 2),
    Recipe::bulk(material::LEATHER, 1, 60, material::BINDING, 2),
];
/// Saves keep a recipe's place in this list: new ones go last.
const JEWELER: &[Recipe] = &[
    Recipe::bulk(
        material::GEM,
        1,
        super::jewels::CUT_TICKS,
        material::CUT_GEM,
        1,
    ),
    Recipe::item(material::SILVER, 1, 120, ItemKind::PlainRing),
    Recipe::item(material::SILVER, 2, 160, ItemKind::PlainAmulet),
    Recipe::item(material::SILVER, 3, 240, ItemKind::Crown),
    Recipe::item(material::GOLD, 1, 120, ItemKind::PlainRing),
    Recipe::item(material::GOLD, 2, 160, ItemKind::PlainAmulet),
    Recipe::item(material::GOLD, 3, 240, ItemKind::Crown),
    Recipe::item(material::SYLUVEL, 1, 160, ItemKind::PlainRing),
    Recipe::item(material::SYLUVEL, 2, 220, ItemKind::PlainAmulet),
    Recipe::item(material::SYLUVEL, 3, 320, ItemKind::Crown),
    // A line here is all it takes for a gem to go in another kind.
    Recipe::set(ItemKind::PlainRing),
    Recipe::set(ItemKind::PlainAmulet),
    Recipe::set(ItemKind::Crown),
    Recipe::set(ItemKind::Chair),
    Recipe::set(ItemKind::Table),
    Recipe::set(ItemKind::Bed),
    Recipe::set(ItemKind::Coffin),
    Recipe::set(ItemKind::Sword),
    Recipe::set(ItemKind::Hammer),
    Recipe::set(ItemKind::Spear),
    Recipe::set(ItemKind::Shield),
    Recipe::set(ItemKind::Helm),
    Recipe::set(ItemKind::Statue),
    Recipe::set(ItemKind::Chest),
    Recipe::set(ItemKind::Wardrobe),
];
const QUERN: &[Recipe] = &[
    Recipe::bulk(material::SUNROOT, 2, 120, material::FLOUR, 1),
    Recipe::bulk(material::GOLDGRAIN, 2, 120, material::FLOUR, 2),
];
const MILLSTONE: &[Recipe] = &[
    Recipe::bulk(material::SUNROOT, 2, 60, material::FLOUR, 2),
    Recipe::bulk(material::GOLDGRAIN, 2, 60, material::FLOUR, 3),
];
const SAW: &[Recipe] = &[Recipe::bulk(material::WOOD, 1, 50, material::PLANKS, 2)];
const BREWERY: &[Recipe] = &[
    Recipe::brew(material::SUNROOT, 2, 90, SUNROOT_BREW),
    Recipe::brew(material::DIMCAP, 2, 90, DIMCAP_BREW),
    // Wine, cider and perry are all brew: the barrel holds one drink.
    Recipe::brew(material::BERRIES, 3, 90, BERRY_BREW),
    Recipe::brew(material::APPLES, 3, 90, FRUIT_BREW),
    Recipe::brew(material::PEARS, 3, 90, FRUIT_BREW),
    Recipe::brew(material::GOLDGRAIN, 2, 90, GRAIN_BREW),
    Recipe::brew(material::HOPVINE, 2, 90, HOP_BREW),
    Recipe::brew(material::PALEMALT, 2, 90, MALT_BREW),
];

impl WorkshopKind {
    fn forges(self) -> bool {
        matches!(
            self,
            WorkshopKind::Forge | WorkshopKind::TripHammer | WorkshopKind::MagmaForge
        )
    }

    /// Levels of skill its even heat is worth to the quality of what is made
    /// there of `stuff`.
    pub fn lift(self, stuff: MaterialId) -> u8 {
        match (self, stuff) {
            (WorkshopKind::MagmaForge, material::SYLUVEL) => 5,
            (WorkshopKind::MagmaForge, _) => 3,
            _ => 0,
        }
    }

    /// Whether it stands and works only where magma is in reach.
    pub fn needs_magma(self) -> bool {
        matches!(self, WorkshopKind::MagmaForge | WorkshopKind::MagmaSmelter)
    }

    /// Where the recipes that are not another one in a named metal are in
    /// [`Self::recipes`].
    pub fn base_recipes(self) -> Vec<usize> {
        (0..self.recipes().len())
            .filter(|&i| self.base_of(i) == i)
            .collect()
    }

    /// The metals this bench can be ordered to use.
    pub fn order_metals(self) -> &'static [MaterialId] {
        if self.forges() { &METALS } else { &[] }
    }

    /// The recipe that makes what `base` makes from `metal`: `base` itself
    /// for any metal, or when it takes no metal.
    pub fn in_metal(self, base: usize, metal: Option<MaterialId>) -> usize {
        let recipes = self.recipes();
        match (metal, recipes.get(base)) {
            (Some(m), Some(b)) if b.input == material::METAL => recipes
                .iter()
                .position(|r| r.input == m && r.product == b.product)
                .unwrap_or(base),
            _ => base,
        }
    }

    /// The base recipe `index` is, or is a named metal of.
    pub fn base_of(self, index: usize) -> usize {
        let recipes = self.recipes();
        if !self.order_metals().contains(&recipes[index].input) {
            return index;
        }
        recipes
            .iter()
            .position(|r| r.input == material::METAL && r.product == recipes[index].product)
            .unwrap_or(index)
    }

    pub const ALL: [WorkshopKind; 19] = [
        WorkshopKind::Stonecutter,
        WorkshopKind::Smelter,
        WorkshopKind::Carpenter,
        WorkshopKind::Forge,
        WorkshopKind::Butcher,
        WorkshopKind::Smokehouse,
        WorkshopKind::Kitchen,
        WorkshopKind::Brewery,
        WorkshopKind::Mechanic,
        WorkshopKind::Loom,
        WorkshopKind::Tannery,
        WorkshopKind::Scriptorium,
        WorkshopKind::Quern,
        WorkshopKind::Millstone,
        WorkshopKind::Saw,
        WorkshopKind::TripHammer,
        WorkshopKind::Jeweler,
        WorkshopKind::MagmaForge,
        WorkshopKind::MagmaSmelter,
    ];

    /// The labor working here needs and trains: smithing at the metal
    /// shops, crafting elsewhere.
    pub fn labor(self) -> Labors {
        match self {
            WorkshopKind::Smelter
            | WorkshopKind::Forge
            | WorkshopKind::TripHammer
            | WorkshopKind::MagmaForge
            | WorkshopKind::MagmaSmelter => Labors::SMITHING,
            _ => Labors::CRAFTING,
        }
    }

    /// What the workshop can make. The first is what a new one works.
    pub fn recipes(self) -> &'static [Recipe] {
        match self {
            WorkshopKind::Stonecutter => STONECUTTER,
            WorkshopKind::Smelter | WorkshopKind::MagmaSmelter => SMELTER,
            WorkshopKind::Carpenter => CARPENTER,
            WorkshopKind::Forge | WorkshopKind::MagmaForge => FORGE,
            WorkshopKind::Butcher => BUTCHER,
            WorkshopKind::Smokehouse => SMOKEHOUSE,
            WorkshopKind::Kitchen => KITCHEN,
            WorkshopKind::Brewery => BREWERY,
            WorkshopKind::Mechanic => MECHANIC,
            WorkshopKind::Loom => LOOM,
            WorkshopKind::Tannery => TANNERY,
            WorkshopKind::Scriptorium => SCRIPTORIUM,
            WorkshopKind::Quern => QUERN,
            WorkshopKind::Millstone => MILLSTONE,
            WorkshopKind::Saw => SAW,
            WorkshopKind::TripHammer => FORGE,
            WorkshopKind::Jeweler => JEWELER,
        }
    }

    /// How far the bench reaches from its work tile, across and down.
    pub fn half_size(self) -> (i32, i32) {
        match self {
            WorkshopKind::Butcher
            | WorkshopKind::Smokehouse
            | WorkshopKind::Mechanic
            | WorkshopKind::Tannery
            | WorkshopKind::Scriptorium
            | WorkshopKind::Jeweler => (1, 0),
            WorkshopKind::Quern
            | WorkshopKind::Millstone
            | WorkshopKind::Saw
            | WorkshopKind::TripHammer => (0, 0),
            _ => (1, 1),
        }
    }

    /// Every tile of the bench, the work tile `at` in the middle.
    pub fn footprint(self, at: Pos) -> Vec<Pos> {
        let (hx, hy) = self.half_size();
        let mut tiles = Vec::new();
        for dy in -hy..=hy {
            for dx in -hx..=hx {
                tiles.push(at.offset(dx, dy, 0));
            }
        }
        tiles
    }
}

/// The most tiles a bench reaches from its work tile on either axis.
const BENCH_REACH: i32 = 1;

/// Which way a stockpile is linked to a workshop.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Link {
    /// Input comes only from linked tiles.
    TakeFrom,
    /// Products lying on the workshop go only to linked tiles.
    GiveTo,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Workshop {
    pub kind: WorkshopKind,
    /// Index into the kind's recipes of the one it works now. Set from the
    /// build queue and keep list when the bench is idle.
    pub recipe: u8,
    /// Orders of the current recipe still to make now.
    pub orders: u16,
    /// Whether the current orders are the front of the build queue, not a
    /// keep line.
    pub from_queue: bool,
    /// One-off orders, made front first.
    pub queue: Vec<QueueLine>,
    /// Standing targets, one line a recipe.
    pub keeps: Vec<KeepLine>,
    /// Input brought for the current order.
    pub held: u16,
    /// The exact material of the input held, when it is one of a class
    /// the recipe takes. 0 when nothing is held.
    pub held_as: MaterialId,
    /// What a mixed batch holds, by material. Empty for any other recipe.
    pub mix: Vec<(MaterialId, u16)>,
    pub worker: Option<CitizenId>,
    /// The crafter this bench is their workplace, given by housing. It
    /// only anchors where they live near; anyone allowed may still work it.
    pub owner: Option<CitizenId>,
    pub progress: u32,
    /// The citizens who may work here. Empty lets in every crafter.
    pub allowed: BTreeSet<CitizenId>,
    /// Stockpile tiles input comes from. Empty takes from anywhere.
    pub take_from: BTreeSet<Pos>,
    /// Stockpile tiles products go to. Empty sends them anywhere.
    pub give_to: BTreeSet<Pos>,
    /// The empty barrel, or the item to set a gem in, brought for the batch.
    pub barrel: Option<ItemId>,
    /// Ingredients this workshop will not take. Only inputs of its own
    /// recipes can be named, so seeds never are.
    pub refused: BTreeSet<MaterialId>,
    /// The lowest crafting skill that works here.
    pub min_skill: u8,
    /// The highest crafting skill that works here. [`MAX_LEVEL`] is no cap.
    pub max_skill: u8,
    /// Fetches input only from piles in the burrow the bench stands in.
    pub burrow_input: bool,
    /// Books waiting to be written here (a scriptorium).
    pub writes: Vec<super::writing::WriteOrder>,
    /// Ticks of work on the first of them.
    pub write_progress: u32,
}

/// One order in a workshop's build queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QueueLine {
    pub recipe: u8,
    /// Units to make in all.
    pub count: u16,
    /// Units made so far.
    pub made: u16,
}

impl QueueLine {
    pub fn left(&self) -> u16 {
        self.count.saturating_sub(self.made)
    }
}

/// A standing target: keep this many units of a recipe's product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KeepLine {
    pub recipe: u8,
    pub keep: u16,
}

/// The exact materials a bench's lines name. Held apart from the lines, so
/// older saves read as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct LineKinds {
    /// By queue line, 0 for any. Lines past the end name none.
    queue: Vec<MaterialId>,
    /// By the recipe of a keep line that names one.
    keeps: BTreeMap<u8, MaterialId>,
}

impl LineKinds {
    pub(super) fn hash_words(&self) -> impl Iterator<Item = u64> + '_ {
        let queue = self.queue.iter().map(|&m| u64::from(m));
        let keeps = self.keeps.iter();
        [self.queue.len() as u64]
            .into_iter()
            .chain(queue)
            .chain(keeps.map(|(&r, &m)| u64::from(r) << 32 | u64::from(m)))
    }
}

/// Whether a line of a recipe taking `input` can name which kind of it.
/// Metal has its own recipes, and a mixed meal takes what there is.
pub fn takes_kinds(input: MaterialId) -> bool {
    matches!(
        input,
        material::STONE
            | material::ORE
            | material::BLOCK
            | material::WOOD
            | material::PLANKS
            | material::BEAST_BONE
            | material::GEM
            | material::CUT_GEM
    )
}

/// Whether goods of `m` serve a recipe taking `input`: of its class, and
/// the same material as what the bench already holds (`held_as`, 0 for
/// nothing).
/// The kind a material counts as for a recipe's `kinds`: its food group,
/// or itself when it has none.
fn kind_of(m: MaterialId) -> (u8, MaterialId) {
    match material::food_group(m) {
        0 => (0, m),
        g => (g, 0),
    }
}

fn accepts(input: MaterialId, held_as: MaterialId, m: MaterialId) -> bool {
    material::matches(input, m) && (held_as == 0 || held_as == m)
}

/// Wood or planks: a batch takes any kind of them, as the kinds differ
/// in looks only.
pub(super) fn woody(m: MaterialId) -> bool {
    matches!(material::class(m), material::WOOD | material::PLANKS)
}

/// What a load fetched for a batch may be: how many units of a material.
pub(super) struct Want {
    input: MaterialId,
    held_as: MaterialId,
    /// Units the batch still needs.
    left: u16,
    /// Different food groups the whole batch must hold, at least.
    kinds: usize,
    /// The materials a mixed batch holds so far.
    have: Vec<MaterialId>,
    /// The units of each ingredient still to bring, for a recipe with two.
    pair: Vec<(MaterialId, u16)>,
    refused: BTreeSet<MaterialId>,
}

impl Want {
    /// Units of `m` to fetch, 0 when it will not do. A mixed batch takes any
    /// base food but keeps a unit free for each kind it still lacks, so it
    /// can always be finished with the kinds it must hold.
    pub(super) fn of(&self, m: MaterialId) -> u16 {
        if self.refused.contains(&m) {
            return 0;
        }
        if !self.pair.is_empty() {
            let part = self.pair.iter().find(|&&(i, _)| material::matches(i, m));
            return part.map_or(0, |&(_, n)| n);
        }
        if self.input != material::BASE_FOOD {
            return if accepts(self.input, self.held_as, m) {
                self.left
            } else {
                0
            };
        }
        if !material::matches(self.input, m) {
            return 0;
        }
        let held: BTreeSet<u8> = self.have.iter().map(|&h| material::food_group(h)).collect();
        let lacking = self.kinds.saturating_sub(held.len());
        let new = !held.contains(&material::food_group(m));
        let after = lacking - usize::from(new && lacking > 0);
        self.left.saturating_sub(after as u16)
    }
}

/// Who a workshop takes as crafters: its profile and its skill range.
struct Crafters {
    allowed: BTreeSet<CitizenId>,
    low: u8,
    high: u8,
    /// The labor the bench's work needs and trains.
    labor: Labors,
    /// The recipe is magic, so a crafter needs some arcane skill.
    arcane: bool,
}

impl Crafters {
    fn admits(&self, cid: CitizenId, skills: &Skills) -> bool {
        (self.allowed.is_empty() || self.allowed.contains(&cid))
            && (self.low..=self.high).contains(&skills.level(self.labor))
            && (!self.arcane || skills.arcane() > 0)
    }

    /// Whether anyone at all is let in.
    fn open(&self) -> bool {
        self.allowed.is_empty() && self.low == 0 && self.high >= MAX_LEVEL && !self.arcane
    }
}

impl Workshop {
    fn new(kind: WorkshopKind) -> Workshop {
        Workshop {
            kind,
            recipe: 0,
            orders: 0,
            from_queue: false,
            queue: Vec::new(),
            keeps: Vec::new(),
            held: 0,
            held_as: 0,
            mix: Vec::new(),
            worker: None,
            owner: None,
            progress: 0,
            allowed: BTreeSet::new(),
            take_from: BTreeSet::new(),
            give_to: BTreeSet::new(),
            barrel: None,
            refused: BTreeSet::new(),
            min_skill: 0,
            max_skill: MAX_LEVEL,
            burrow_input: false,
            writes: Vec::new(),
            write_progress: 0,
        }
    }

    /// Whether the recipe at `index` takes an ingredient the workshop
    /// allows.
    pub fn allows(&self, index: usize) -> bool {
        let recipe = &self.kind.recipes()[index];
        if recipe.mixed() {
            let open = material::BASE_FOODS
                .iter()
                .filter(|m| !self.refused.contains(m))
                .map(|&m| material::food_group(m))
                .collect::<BTreeSet<_>>()
                .len();
            open >= usize::from(recipe.kinds).max(1)
        } else {
            recipe.parts().all(|(i, _)| !self.refuses(i))
        }
    }

    /// Whether the ingredient is switched off. Metal switched off is every
    /// metal; wood, planks and gems switched off are every kind.
    pub(super) fn refuses(&self, m: MaterialId) -> bool {
        let class = if material::is_bar(m) {
            material::METAL
        } else if material::is_rough_gem(m) {
            material::GEM
        } else if material::wood_kind(m).is_some() {
            material::class(m)
        } else {
            m
        };
        self.refused.contains(&m) || self.refused.contains(&class)
    }

    /// Units of `m` in the batch on the bench, 0 when it is for another
    /// recipe than `index`.
    pub(super) fn holds_of(&self, index: usize, m: MaterialId) -> u16 {
        if usize::from(self.recipe) != index {
            return 0;
        }
        self.load()
            .iter()
            .filter(|&&(k, _)| material::matches(m, k))
            .map(|&(_, n)| n)
            .sum()
    }

    /// What the bench holds for its batch, by material.
    fn load(&self) -> Vec<(MaterialId, u16)> {
        if self.held == 0 {
            Vec::new()
        } else if self.mix.is_empty() {
            vec![(self.stuff(), self.held)]
        } else {
            self.mix.clone()
        }
    }

    /// Adds `amount` units of `m` to a mixed batch.
    pub(super) fn add_mix(&mut self, m: MaterialId, amount: u16) {
        self.held += amount;
        match self.mix.iter_mut().find(|(k, _)| *k == m) {
            Some((_, n)) => *n += amount,
            None => self.mix.push((m, amount)),
        }
    }

    /// What one load may bring for the batch now. `held_as` is the material
    /// a part batch is held to, 0 for none; `fresh` plans the batch as if it
    /// held nothing.
    pub(super) fn want(&self, held_as: MaterialId, fresh: bool) -> Want {
        let recipe = self.recipe();
        let mixed = recipe.mixed();
        let index = usize::from(self.recipe);
        let pair = if recipe.also.is_some() {
            recipe
                .parts()
                .map(|(m, n)| {
                    let held = if fresh { 0 } else { self.holds_of(index, m) };
                    (m, n.saturating_sub(held))
                })
                .collect()
        } else {
            Vec::new()
        };
        Want {
            input: recipe.input,
            held_as,
            left: if fresh {
                recipe.cost
            } else {
                recipe.total() - self.held
            },
            pair,
            kinds: usize::from(recipe.kinds),
            have: if mixed && !fresh {
                self.mix.iter().map(|&(m, _)| m).collect()
            } else {
                Vec::new()
            },
            refused: self.refused.clone(),
        }
    }

    /// The kind of item the batch about to start still has to be brought.
    pub(super) fn wants_item(&self) -> Option<ItemKind> {
        self.recipe().brings().filter(|_| self.barrel.is_none())
    }

    pub fn recipe(&self) -> Recipe {
        self.kind.recipes()[usize::from(self.recipe)]
    }

    /// The first recipe of this bench that `makes` accepts.
    pub fn recipe_for(&self, makes: impl Fn(&Recipe) -> bool) -> Option<u8> {
        self.kind.recipes().iter().position(makes).map(|i| i as u8)
    }

    /// What the keep lines that make the same stock as `recipe` ask the
    /// colony to hold in all: lines for one product add up.
    pub fn keep_goal(&self, recipe: u8) -> u32 {
        let recipes = self.kind.recipes();
        let Some(want) = recipes.get(usize::from(recipe)).map(Recipe::stock) else {
            return 0;
        };
        self.keeps
            .iter()
            .filter(|k| recipes[usize::from(k.recipe)].stock() == want)
            .map(|k| u32::from(k.keep))
            .sum()
    }

    /// True when the bench has no queue, no keep and no job running.
    pub fn is_idle(&self) -> bool {
        self.queue.is_empty() && self.keeps.is_empty() && self.orders == 0
    }

    /// The keep target for `recipe`, 0 when there is none.
    pub fn keep_of(&self, recipe: u8) -> u16 {
        self.keeps
            .iter()
            .find(|k| k.recipe == recipe)
            .map_or(0, |k| k.keep)
    }

    /// The queue line the bench is working.
    fn worked_line(&self) -> Option<usize> {
        self.queue
            .iter()
            .position(|l| l.recipe == self.recipe && l.left() > 0)
    }

    /// Counts one made unit against the queue line being worked, and says
    /// which line that ended.
    pub(super) fn finish_one(&mut self) -> Option<usize> {
        self.orders = self.orders.saturating_sub(1);
        if self.from_queue
            && let Some(i) = self.worked_line()
        {
            self.queue[i].made += 1;
            if self.queue[i].left() == 0 {
                self.queue.remove(i);
                return Some(i);
            }
        }
        None
    }

    pub fn links(&self, link: Link) -> &BTreeSet<Pos> {
        match link {
            Link::TakeFrom => &self.take_from,
            Link::GiveTo => &self.give_to,
        }
    }

    fn links_mut(&mut self, link: Link) -> &mut BTreeSet<Pos> {
        match link {
            Link::TakeFrom => &mut self.take_from,
            Link::GiveTo => &mut self.give_to,
        }
    }

    pub fn supplied(&self) -> bool {
        self.held >= self.recipe().total()
    }

    /// The exact material of the input held, or the recipe's own input.
    pub fn stuff(&self) -> MaterialId {
        if self.held > 0 && self.held_as != 0 {
            self.held_as
        } else {
            self.recipe().input
        }
    }

    pub fn admits(&self, cid: CitizenId) -> bool {
        self.allowed.is_empty() || self.allowed.contains(&cid)
    }

    pub fn admits_level(&self, level: u8) -> bool {
        (self.min_skill..=self.max_skill).contains(&level)
    }

    fn crafters(&self) -> Crafters {
        Crafters {
            allowed: self.allowed.clone(),
            low: self.min_skill,
            high: self.max_skill,
            labor: self.kind.labor(),
            arcane: matches!(self.recipe().product, Product::Item(k) if k.is_magic()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Craft {
    pub shop: Pos,
    pub fetch: Option<Fetch>,
    /// An empty barrel, or an item to set a gem in, on its way to the
    /// workshop. A craft has at most one of a fetch and a barrel.
    pub barrel: Option<ItemFetch>,
    /// Writing a book, not crafting; the workshop's write queue is the work.
    pub writing: bool,
}

/// Why a workshop is not making anything right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// A crafter is at it.
    Working,
    /// No orders and no standing order.
    NoOrders,
    /// A standing order, and the stock already meets it.
    Enough,
    /// The profile and skill range let nobody in.
    Nobody,
    /// No input of any recipe it may work: the first recipe's input.
    NoInput(MaterialId),
    /// Every ingredient it could use is switched off.
    Refused(MaterialId),
    /// The batch is supplied but no empty barrel lies free.
    NoBarrel,
    /// The same for a gem and the item it goes in.
    NoItem(ItemKind),
    /// Everything is ready; a crafter has yet to come.
    Crafter,
    /// It works by magma, and none is in reach.
    NoMagma,
}

/// What a bench could take now: the goods nobody has claimed that it can
/// reach, held to its linked stockpiles and burrow, and the free barrels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BenchStock {
    goods: BTreeMap<MaterialId, u32>,
    /// Empty barrels a brewery can get; 0 for any other bench.
    pub barrels: u32,
    /// A brewery with no barrel on the bench and none it can get.
    pub no_barrel: bool,
}

impl BenchStock {
    /// Units of every material that will do for `input`.
    pub fn of(&self, input: MaterialId) -> u32 {
        self.goods
            .iter()
            .filter(|&(&m, _)| material::matches(input, m))
            .map(|(_, &n)| n)
            .sum()
    }

    /// Each material that will do for `input`, with its units.
    pub fn kinds(&self, input: MaterialId) -> impl Iterator<Item = (MaterialId, u32)> + '_ {
        self.goods
            .iter()
            .filter(move |&(&m, _)| material::matches(input, m))
            .map(|(&m, &n)| (m, n))
    }

    /// The units `shop`, whose stock this is, could put into its recipe
    /// `index`, and whether that is short of one order; `None` for casting,
    /// which takes no goods. An input switched off is left out.
    pub fn for_recipe(&self, shop: &Workshop, index: usize) -> Option<(u32, bool)> {
        let recipe = shop.kind.recipes()[index];
        if recipe.input == material::WATER {
            return None;
        }
        let holds = shop.held > 0 && usize::from(shop.recipe) == index;
        let held = if holds { u32::from(shop.held) } else { 0 };
        let cost = u32::from(recipe.cost);
        if recipe.mixed() {
            let open = || {
                self.goods
                    .iter()
                    .filter(|&(&m, _)| material::is_base_food(m) && !shop.refused.contains(&m))
            };
            let have: u32 = open().map(|(_, &n)| n).sum();
            let groups: BTreeSet<u8> = open()
                .map(|(&m, _)| m)
                .chain(shop.mix.iter().filter(|_| holds).map(|&(m, _)| m))
                .map(material::food_group)
                .collect();
            let short = held < cost
                && (have + held < cost || groups.len() < usize::from(recipe.kinds).max(1));
            return Some((have, short));
        }
        if !shop.allows(index) {
            return Some((0, true));
        }
        let takes = |input: MaterialId, m: MaterialId| {
            material::matches(input, m) && !shop.refused.contains(&m)
        };
        let open = |input: MaterialId| -> u32 {
            self.goods
                .iter()
                .filter(|&(&m, _)| takes(input, m))
                .map(|(_, &n)| n)
                .sum()
        };
        if recipe.also.is_some() {
            let short = recipe
                .parts()
                .any(|(m, n)| open(m) + u32::from(shop.holds_of(index, m)) < u32::from(n));
            return Some((open(recipe.input), short));
        }
        // A batch is all of one material, so one of them has to fill it;
        // wood of any kind will do together.
        if woody(recipe.input) {
            let have = open(recipe.input);
            return Some((have, held < cost && have + held < cost));
        }
        let fills = |(&m, &n): (&MaterialId, &u32)| {
            let part = if holds && shop.stuff() == m { held } else { 0 };
            takes(recipe.input, m) && n + part >= cost
        };
        let short = held < cost && !self.goods.iter().any(fills);
        Some((open(recipe.input), short))
    }
}

impl World {
    /// The piles of a material `takes` accepts that a bench in `region`
    /// may still claim, inside `limit` when it has one.
    fn open_piles<'a>(
        &'a self,
        region: Option<u32>,
        limit: Option<&'a BTreeSet<Pos>>,
        takes: impl Fn(MaterialId) -> bool + 'a,
    ) -> impl Iterator<Item = &'a Pile> {
        self.piles
            .iter()
            .filter(move |&(q, pile)| {
                takes(pile.material)
                    && pile.amount > pile.reserved
                    && limit.is_none_or(|tiles| tiles.contains(q))
                    && self.reach.region(&self.map, *q) == region
            })
            .map(|(_, pile)| pile)
    }

    /// What the bench at `at` could take now, for its page.
    pub fn bench_stock(&self, at: Pos) -> BenchStock {
        let mut stock = BenchStock::default();
        let Some(shop) = self.workshops.get(&at) else {
            return stock;
        };
        let region = self.reach.region(&self.map, at);
        let limit = self.input_limit(at);
        for pile in self.open_piles(region, limit.as_ref(), |_| true) {
            *stock.goods.entry(pile.material).or_default() +=
                u32::from(pile.amount - pile.reserved);
        }
        if shop.kind == WorkshopKind::Brewery {
            stock.barrels = region
                .and_then(|r| {
                    self.free_items_by_region()
                        .get(&(r, ItemKind::Barrel))
                        .copied()
                })
                .unwrap_or(0);
            stock.no_barrel = stock.barrels == 0 && shop.barrel.is_none();
        }
        stock
    }

    /// What stops recipe `recipe` of the bench at `at` from starting
    /// now, `None` when nothing does.
    pub fn line_wait(&self, at: Pos, recipe: u8) -> Option<Wait> {
        let shop = self.workshops.get(&at)?;
        if usize::from(recipe) >= shop.kind.recipes().len() {
            return None;
        }
        let region = self.reach.region(&self.map, at);
        let limit = self.input_limit(at);
        let has = |input: MaterialId, refused: &BTreeSet<MaterialId>, kinds: usize| {
            let mut seen = BTreeSet::new();
            let takes = |m| material::matches(input, m) && !refused.contains(&m);
            self.open_piles(region, limit.as_ref(), takes).any(|pile| {
                seen.insert(kind_of(pile.material));
                seen.len() >= kinds
            })
        };
        let free = self.bench_items_by_region();
        let item_free = |kind| region.is_some_and(|r| free.contains_key(&(r, kind)));
        let enough = |m: MaterialId, refused: &BTreeSet<MaterialId>, units: u16| {
            let takes = |k: MaterialId| material::matches(m, k) && !refused.contains(&k);
            self.open_piles(region, limit.as_ref(), takes)
                .map(|p| u32::from(p.amount - p.reserved))
                .sum::<u32>()
                >= u32::from(units) + region.map_or(0, |r| self.claimed(at, r, m))
        };
        self.line_blocker(at, recipe, has, enough, item_free)
    }

    /// How many of what recipe `recipe` of the bench at `at` makes the
    /// colony holds now.
    pub fn line_have(&self, at: Pos, recipe: u8) -> u32 {
        let Some(r) = self
            .workshops
            .get(&at)
            .and_then(|w| w.kind.recipes().get(usize::from(recipe)))
        else {
            return 0;
        };
        self.stock_by_kind().get(&r.stock()).copied().unwrap_or(0)
    }

    /// Why the workshop at `at` waits, for the panel and for tests.
    pub fn workshop_wait(&self, at: Pos) -> Option<Wait> {
        let shop = self.workshops.get(&at)?;
        if shop.worker.is_some() {
            return Some(Wait::Working);
        }
        if self.magma_out(at) {
            return Some(Wait::NoMagma);
        }
        let stock = self.stock_by_kind();
        let recipes = shop.kind.recipes();
        let keeps = shop.keeps.iter().filter(|k| {
            let have = stock.get(&recipes[usize::from(k.recipe)].stock());
            shop.keep_goal(k.recipe) > have.copied().unwrap_or(0)
        });
        let mut lines: Vec<u8> = shop
            .queue
            .iter()
            .filter(|l| l.left() > 0)
            .map(|l| l.recipe)
            .collect();
        lines.extend(keeps.map(|k| k.recipe));
        if lines.is_empty() && shop.orders == 0 {
            return Some(if shop.keeps.is_empty() {
                Wait::NoOrders
            } else {
                Wait::Enough
            });
        }
        if lines.is_empty() {
            lines.push(shop.recipe);
        }
        if self.qualified_crafters(at) == 0 {
            return Some(Wait::Nobody);
        }
        let blockers: Vec<Option<Wait>> = lines.iter().map(|&r| self.line_wait(at, r)).collect();
        match blockers.iter().position(Option::is_none) {
            Some(_) => Some(Wait::Crafter),
            None => blockers[0],
        }
    }

    pub fn workshops(&self) -> &BTreeMap<Pos, Workshop> {
        &self.workshops
    }

    /// Adds the workshop record for a piece put at `at`.
    pub(super) fn add_workshop(&mut self, at: Pos, piece: Furniture) {
        if let Furniture::Workshop(kind) = piece {
            self.workshops.insert(at, Workshop::new(kind));
            for q in kind.footprint(at).into_iter().filter(|&q| q != at) {
                self.furniture.insert(q, Furniture::Annex);
            }
        }
    }

    /// The work tile of the bench that has a tile at `p`, if one does.
    pub fn workshop_at(&self, p: Pos) -> Option<Pos> {
        if self.workshops.contains_key(&p) {
            return Some(p);
        }
        if self.furniture.get(&p) != Some(&Furniture::Annex) {
            return None;
        }
        self.tiles_near(p).into_iter().find(|a| {
            self.workshops
                .get(a)
                .is_some_and(|w| w.kind.footprint(*a).contains(&p))
        })
    }

    /// `at` as the work tile of the bench it is part of.
    pub(super) fn bench_of(&self, at: Pos) -> Pos {
        self.workshop_at(at).unwrap_or(at)
    }

    /// The work tile of the planned bench that will cover `p`, if any.
    pub(super) fn planned_bench_over(&self, p: Pos) -> Option<Pos> {
        self.tiles_near(p)
            .into_iter()
            .find(|a| {
                self.sites.get(a).is_some_and(|s| {
                    matches!(s.piece, crate::Piece::Furniture(f @ (Furniture::Workshop(_) | Furniture::Ballista))
                        if f.footprint(*a).contains(&p))
                })
            })
            .or_else(|| self.waiting_bench_over(p))
    }

    pub(super) fn tiles_near(&self, p: Pos) -> Vec<Pos> {
        let mut near = Vec::new();
        for dy in -BENCH_REACH..=BENCH_REACH {
            for dx in -BENCH_REACH..=BENCH_REACH {
                near.push(p.offset(dx, dy, 0));
            }
        }
        near
    }

    /// Whether the tiles of `piece` around its middle tile `at` (not `at`
    /// itself) are bare floor with nothing planned on them.
    pub(super) fn room_around(&self, at: Pos, piece: Furniture) -> bool {
        piece
            .footprint(at)
            .into_iter()
            .filter(|&q| q != at)
            .all(|q| self.bench_tile_misfit(at, q).is_none())
    }

    /// Why a `kind` bench cannot be planned with its work tile at `at`:
    /// the first tile of its footprint that is not bare floor. `None`
    /// when it fits.
    pub fn bench_misfit(&self, at: Pos, kind: WorkshopKind) -> Option<&'static str> {
        self.piece_misfit(at, Furniture::Workshop(kind))
    }

    /// As [`World::bench_misfit`], for any piece that covers more than a tile.
    pub fn piece_misfit(&self, at: Pos, piece: Furniture) -> Option<&'static str> {
        piece
            .footprint(at)
            .into_iter()
            .find_map(|q| self.bench_tile_misfit(at, q))
            .or_else(|| (!self.magma_fits(at, piece)).then_some("Needs magma in reach"))
    }

    fn bench_tile_misfit(&self, at: Pos, q: Pos) -> Option<&'static str> {
        if !self.site_ground(q, crate::Piece::Furniture(Furniture::Bed)) {
            Some("Needs bare floor")
        } else if self.farms.contains_key(&q) || self.planned_farms.contains(&q) {
            Some("A farm plot is in the way")
        } else if self.furniture.contains_key(&q) || self.mechs.contains_key(&q) {
            Some("Something is built in the way")
        } else if self.sites.contains_key(&q)
            || self.waits_on_tree_at(q)
            || self.planned_bench_over(q).is_some_and(|a| a != at)
        {
            Some("A plan is in the way")
        } else {
            None
        }
    }

    /// Cancels the planned bench that would cover `p`.
    pub(super) fn drop_planned_bench_over(&mut self, p: Pos) {
        if let Some(a) = self.planned_bench_over(p) {
            self.drop_site(a);
        }
    }

    /// Removes the workshop at `at`, sending its crafter off and putting
    /// the input it held back on the ground.
    pub(super) fn drop_workshop(&mut self, at: Pos) {
        let Some(worker) = self.workshops.get(&at).map(|w| w.worker) else {
            return;
        };
        if let Some(cid) = worker {
            self.drop_craft(cid);
        }
        let shop = self.workshops.remove(&at).expect("checked");
        self.line_kinds.remove(&at);
        for q in shop.kind.footprint(at) {
            if self.furniture.get(&q) == Some(&Furniture::Annex) {
                self.furniture.remove(&q);
            }
        }
        self.rooms_version += 1;
        self.drop_load(at, shop.load());
        if let Some(barrel) = shop.barrel {
            self.place_item(barrel, at);
        }
    }

    /// Ends the job being worked when its line is gone.
    fn revalidate(&mut self, at: Pos) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        let live = if shop.from_queue {
            shop.queue
                .iter()
                .any(|l| l.recipe == shop.recipe && l.left() > 0)
        } else {
            shop.keeps.iter().any(|k| k.recipe == shop.recipe)
        };
        let by_hand = shop.worker.is_some_and(|c| self.by_hand(c, at));
        let live = live || by_hand;
        let shop = self.workshops.get_mut(&at).expect("checked");
        self.rooms_version += 1;
        if !live {
            shop.orders = 0;
            let recipe = shop.recipe;
            if let Some(cid) = shop.worker.filter(|&c| !self.is_scribe(c)) {
                self.drop_craft(cid);
            }
            if self.workshops[&at].worker.is_none() {
                self.switch_recipe(at, recipe);
            }
        }
        self.pick_jobs();
    }

    /// The exact material queue line `index` of the bench at `at` names.
    pub fn queue_kind(&self, at: Pos, index: usize) -> Option<MaterialId> {
        let m = *self.line_kinds.get(&at)?.queue.get(index)?;
        (m != 0).then_some(m)
    }

    /// The exact material the keep line of `recipe` names.
    pub fn keep_kind(&self, at: Pos, recipe: u8) -> Option<MaterialId> {
        self.line_kinds.get(&at)?.keeps.get(&recipe).copied()
    }

    /// The exact material the line the bench works names, 0 for any.
    fn line_kind(&self, at: Pos) -> MaterialId {
        let shop = &self.workshops[&at];
        let named = if shop.from_queue {
            shop.worked_line().and_then(|i| self.queue_kind(at, i))
        } else {
            self.keep_kind(at, shop.recipe)
        };
        named.unwrap_or(0)
    }

    /// `stuff` as a line of `recipe` can name it, 0 when it cannot.
    fn named_kind(&self, at: Pos, recipe: u8, stuff: MaterialId) -> MaterialId {
        let input = self
            .workshops
            .get(&at)
            .and_then(|w| w.kind.recipes().get(usize::from(recipe)))
            .map(|r| r.input);
        match input {
            Some(input) if takes_kinds(input) && material::matches(input, stuff) => stuff,
            _ => 0,
        }
    }

    /// Changes the names kept for the queue of the bench at `at`, one for
    /// each of its `lines` before the change.
    fn edit_queue_kinds(&mut self, at: Pos, lines: usize, edit: impl FnOnce(&mut Vec<MaterialId>)) {
        let mut kinds = self.line_kinds.remove(&at).unwrap_or_default();
        kinds.queue.resize(lines, 0);
        edit(&mut kinds.queue);
        while kinds.queue.last() == Some(&0) {
            kinds.queue.pop();
        }
        if kinds != LineKinds::default() {
            self.line_kinds.insert(at, kinds);
        }
    }

    /// Forgets the name of a queue line that has gone; `lines` counts it.
    pub(super) fn drop_queue_kind(&mut self, at: Pos, lines: usize, index: usize) {
        self.edit_queue_kinds(at, lines, |q| {
            q.remove(index);
        });
    }

    /// Queues as [`World::queue_add`] does, naming the material to use.
    pub(super) fn queue_add_of(&mut self, at: Pos, recipe: u8, count: u16, stuff: MaterialId) {
        let named = self.named_kind(at, recipe, stuff);
        let lines = self.workshops.get(&at).map_or(0, |w| w.queue.len());
        self.queue_add(at, recipe, count);
        if named != 0
            && self
                .workshops
                .get(&at)
                .is_some_and(|w| w.queue.len() > lines)
        {
            self.edit_queue_kinds(at, lines + 1, |q| q[lines] = named);
        }
    }

    /// Sets a keep line as [`World::keep_set`] does, and what it names;
    /// 0 is any.
    pub(super) fn keep_set_of(&mut self, at: Pos, recipe: u8, keep: u16, stuff: MaterialId) {
        let named = self.named_kind(at, recipe, stuff);
        self.keep_set(at, recipe, keep);
        if !self
            .workshops
            .get(&at)
            .is_some_and(|w| w.keep_of(recipe) > 0)
        {
            return;
        }
        let mut kinds = self.line_kinds.remove(&at).unwrap_or_default();
        if named == 0 {
            kinds.keeps.remove(&recipe);
        } else {
            kinds.keeps.insert(recipe, named);
        }
        if kinds != LineKinds::default() {
            self.line_kinds.insert(at, kinds);
        }
        self.rooms_version += 1;
    }

    /// Puts `count` of recipe `recipe` at the back of the build queue.
    pub(super) fn queue_add(&mut self, at: Pos, recipe: u8, count: u16) {
        let cap = self.orders_cap();
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if usize::from(recipe) >= shop.kind.recipes().len() || count == 0 {
            return;
        }
        shop.queue.push(QueueLine {
            recipe,
            count: count.min(cap),
            made: 0,
        });
        self.rooms_version += 1;
        self.pick_jobs();
    }

    pub(super) fn queue_remove(&mut self, at: Pos, index: usize) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        let lines = shop.queue.len();
        if index < lines {
            shop.queue.remove(index);
            self.drop_queue_kind(at, lines, index);
            self.revalidate(at);
        }
    }

    /// Moves the queue line at `index` to `to`, the lines between shifting.
    pub(super) fn queue_move(&mut self, at: Pos, index: usize, to: usize) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        let lines = shop.queue.len();
        if index < lines && to < lines {
            let line = shop.queue.remove(index);
            shop.queue.insert(to, line);
            self.edit_queue_kinds(at, lines, |q| {
                let kind = q.remove(index);
                q.insert(to, kind);
            });
            self.rooms_version += 1;
        }
    }

    /// Sets the total of a queue line. At or under what it has made, the
    /// line ends.
    pub(super) fn queue_set_count(&mut self, at: Pos, index: usize, count: u16) {
        let cap = self.orders_cap();
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        let lines = shop.queue.len();
        let Some(line) = shop.queue.get_mut(index) else {
            return;
        };
        line.count = count.min(cap.max(line.count));
        if line.left() == 0 {
            shop.queue.remove(index);
            self.drop_queue_kind(at, lines, index);
        }
        self.revalidate(at);
    }

    pub(super) fn queue_clear(&mut self, at: Pos) {
        if let Some(shop) = self.workshops.get_mut(&at) {
            shop.queue.clear();
            self.edit_queue_kinds(at, 0, |_| {});
            self.revalidate(at);
        }
    }

    /// Sets the units of `recipe`'s product the bench keeps; 0 ends the
    /// line. Other lines stay as they are.
    pub(super) fn keep_set(&mut self, at: Pos, recipe: u8, keep: u16) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if usize::from(recipe) >= shop.kind.recipes().len() {
            return;
        }
        match shop.keeps.iter().position(|k| k.recipe == recipe) {
            Some(i) if keep == 0 => {
                shop.keeps.remove(i);
                if let Some(kinds) = self.line_kinds.get_mut(&at) {
                    kinds.keeps.remove(&recipe);
                    if *kinds == LineKinds::default() {
                        self.line_kinds.remove(&at);
                    }
                }
            }
            Some(i) => shop.keeps[i].keep = keep,
            None if keep > 0 => shop.keeps.push(KeepLine { recipe, keep }),
            None => return,
        }
        self.revalidate(at);
    }

    /// Adds `citizen` to or takes them off the profile of the workshop at
    /// `at`. A crafter the profile no longer admits stops.
    pub(super) fn set_allowed(&mut self, at: Pos, citizen: CitizenId, allowed: bool) {
        if allowed && self.citizens.get(citizen).is_none() {
            return;
        }
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if allowed {
            shop.allowed.insert(citizen);
        } else {
            shop.allowed.remove(&citizen);
        }
        self.rooms_version += 1;
        if let Some(cid) = shop.worker.filter(|&cid| !shop.admits(cid)) {
            self.drop_craft(cid);
        }
    }

    /// Sets the crafting skills that work at `at`, `min` to `max`. A
    /// crafter outside them stops.
    pub(super) fn set_skill_range(&mut self, at: Pos, min: u8, max: u8) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        let max = max.min(MAX_LEVEL);
        shop.min_skill = min.min(max);
        shop.max_skill = max;
        self.rooms_version += 1;
        let (low, high, labor) = (shop.min_skill, shop.max_skill, shop.kind.labor());
        let worker = shop.worker.filter(|&cid| {
            self.citizens
                .get(cid)
                .is_some_and(|c| !(low..=high).contains(&c.skills.level(labor)))
        });
        if let Some(cid) = worker {
            self.drop_craft(cid);
        }
    }

    /// Limits the input of the bench at `at` to piles in its burrow, or
    /// lifts the limit.
    pub(super) fn set_burrow_input(&mut self, at: Pos, on: bool) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        shop.burrow_input = on;
        self.rooms_version += 1;
        self.release_unlinked_fetches();
    }

    /// The tiles input may come from, or none when anywhere will do:
    /// the linked stockpiles, held to the burrows the bench stands in
    /// when it is set to fetch from them only.
    pub(super) fn input_limit(&self, at: Pos) -> Option<BTreeSet<Pos>> {
        let shop = &self.workshops[&at];
        let linked = (!shop.take_from.is_empty()).then(|| shop.take_from.clone());
        let burrow = shop.burrow_input.then(|| {
            self.burrows
                .values()
                .filter(|b| b.tiles.contains(&at))
                .flat_map(|b| b.tiles.iter().copied())
                .collect::<BTreeSet<Pos>>()
        });
        match (linked, burrow) {
            (Some(l), Some(b)) if !b.is_empty() => Some(l.intersection(&b).copied().collect()),
            (l, Some(b)) if !b.is_empty() => l.or(Some(b)),
            (l, _) => l,
        }
    }

    fn input_ok(&self, at: Pos, from: Pos) -> bool {
        self.input_limit(at)
            .is_none_or(|tiles| tiles.contains(&from))
    }

    /// How many citizens could work the bench at `at`: crafters its
    /// profile and skill range let in.
    pub fn qualified_crafters(&self, at: Pos) -> usize {
        let Some(shop) = self.workshops.get(&at) else {
            return 0;
        };
        let crafters = shop.crafters();
        self.citizens
            .iter()
            .filter(|&(id, c)| {
                self.allowed_labors(id).contains(crafters.labor) && crafters.admits(id, &c.skills)
            })
            .count()
    }

    /// The stockpile tiles joined to `p` side by side on its level, or
    /// none when `p` is not stockpile.
    pub fn stockpile_patch(&self, p: Pos) -> BTreeSet<Pos> {
        let mut patch = BTreeSet::new();
        let mut open = vec![p];
        // A warehouse is a store of its own, however it touches others.
        let any_warehouse = self.has_warehouse();
        let warehouse = self.warehouse_area(p);
        while let Some(q) = open.pop() {
            if !self.stockpile.contains(&q) || patch.contains(&q) {
                continue;
            }
            let same = match warehouse {
                Some(area) => area.contains(q),
                None => !any_warehouse || self.warehouse_area(q).is_none(),
            };
            if same && patch.insert(q) {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    open.push(q.offset(dx, dy, 0));
                }
            }
        }
        patch
    }

    /// Links the stockpile joined to `tile` to the workshop at `at`, or
    /// unlinks it. Tiles added to the stockpile later are not linked
    /// until it is linked again.
    pub(super) fn link_stockpile(&mut self, at: Pos, tile: Pos, link: Link, on: bool) {
        let patch = self.stockpile_patch(tile);
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if patch.is_empty() {
            return;
        }
        let links = shop.links_mut(link);
        if on {
            links.extend(patch);
        } else {
            links.retain(|p| !patch.contains(p));
        }
        self.rooms_version += 1;
        self.release_unlinked_fetches();
    }

    /// Unlinks tiles that are no longer stockpile.
    pub(super) fn prune_links(&mut self) {
        let stockpile = &self.stockpile;
        let mut changed = false;
        for shop in self.workshops.values_mut() {
            for link in [Link::TakeFrom, Link::GiveTo] {
                let links = shop.links_mut(link);
                let before = links.len();
                links.retain(|p| stockpile.contains(p));
                changed |= links.len() != before;
            }
        }
        if changed {
            self.rooms_version += 1;
            self.release_unlinked_fetches();
        }
    }

    /// Drops crafts still on the way to input their workshop no longer
    /// takes from.
    pub(super) fn release_unlinked_fetches(&mut self) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| {
                c.craft.is_some_and(|craft| {
                    craft
                        .fetch
                        .is_some_and(|f| !f.carrying && !self.input_ok(craft.shop, f.from))
                })
            })
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_craft(cid);
        }
    }

    /// The tiles goods lying on a workshop at `from` must go to, when it
    /// gives only to linked stockpiles.
    pub(super) fn gives_to(&self, from: Pos) -> Option<&BTreeSet<Pos>> {
        self.workshops
            .get(&from)
            .map(|w| &w.give_to)
            .filter(|g| !g.is_empty())
    }

    /// Switches the idle workshop at `at` to another of its recipes, and the
    /// input it held goes back on the ground.
    pub(super) fn switch_recipe(&mut self, at: Pos, recipe: u8) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        let (load, held) = (shop.load(), shop.held);
        let barrel = shop.barrel.take();
        shop.recipe = recipe;
        shop.orders = 0;
        shop.held = 0;
        shop.held_as = 0;
        shop.mix.clear();
        shop.progress = 0;
        self.rooms_version += 1;
        if held > 0 {
            self.goods_version += 1;
            self.drop_load(at, load);
        }
        if let Some(barrel) = barrel {
            self.place_item(barrel, at);
        }
    }

    /// Lets the workshop at `at` take an ingredient, or stops it. A
    /// crafter working a recipe that uses it stops.
    pub(super) fn set_ingredient(&mut self, at: Pos, material: MaterialId, allowed: bool) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if !shop.kind.recipes().iter().any(|r| r.uses(material)) {
            return;
        }
        if allowed {
            shop.refused.remove(&material);
        } else {
            shop.refused.insert(material);
        }
        self.rooms_version += 1;
        let worker = shop
            .worker
            .filter(|_| !shop.allows(usize::from(shop.recipe)));
        if let Some(cid) = worker {
            self.drop_craft(cid);
        }
    }

    /// What the colony holds of each product, piles, hands, items and brew
    /// in barrels.
    fn stock_by_kind(&self) -> BTreeMap<Stock, u32> {
        let mut stock: BTreeMap<Stock, u32> = BTreeMap::new();
        // A bar counts as metal and as itself.
        let mut bulk = |m: MaterialId, n: u16| {
            let class = material::class(m);
            *stock.entry(Stock::Bulk(class)).or_default() += u32::from(n);
            if material::is_bar(m) && m != class {
                *stock.entry(Stock::Bulk(m)).or_default() += u32::from(n);
            }
        };
        for pile in self.piles.values() {
            bulk(pile.material, pile.amount);
        }
        for (_, c) in self.citizens.iter() {
            if let Some(h) = c.haul {
                let in_hand = if h.carrying { h.amount } else { h.held };
                bulk(h.material, in_hand);
            }
        }
        let used = self.items_in_use();
        for (id, item) in self.items.iter().filter(|(id, _)| !used.contains(id)) {
            if self.jewels.set.contains_key(&id) {
                let set = Stock::Item(item.kind, material::CUT_GEM);
                *stock.entry(set).or_default() += 1;
            }
            *stock.entry(Stock::Bulk(material::BREW)).or_default() += u32::from(item.brew);
            let class = material::class(item.material);
            *stock.entry(Stock::Item(item.kind, class)).or_default() += 1;
            // An order for one metal counts only that metal.
            if material::is_bar(item.material) && item.material != class {
                *stock
                    .entry(Stock::Item(item.kind, item.material))
                    .or_default() += 1;
            }
        }
        stock
    }

    /// What stops recipe `index` of `shop` right now, `None` when it can
    /// start: the ingredient is off, none can be had, or nothing to put it in.
    fn line_blocker(
        &self,
        at: Pos,
        index: u8,
        has: impl Fn(MaterialId, &BTreeSet<MaterialId>, usize) -> bool,
        enough: impl Fn(MaterialId, &BTreeSet<MaterialId>, u16) -> bool,
        item_free: impl Fn(ItemKind) -> bool,
    ) -> Option<Wait> {
        let shop = &self.workshops[&at];
        let recipe = shop.kind.recipes()[usize::from(index)];
        if !shop.allows(usize::from(index)) {
            let off = recipe.parts().find(|&(m, _)| shop.refuses(m));
            return Some(Wait::Refused(off.map_or(recipe.input, |(m, _)| m)));
        }
        let holds = shop.held > 0 && shop.recipe == index;
        if recipe.also.is_some() {
            // A load on its way to this bench is reserved, so a line being
            // worked is not short.
            let busy = shop.worker.is_some() && shop.recipe == index;
            let short = recipe.parts().find(|&(m, n)| {
                let left = n.saturating_sub(shop.holds_of(usize::from(index), m));
                left > 0 && !enough(m, &shop.refused, left)
            });
            if let Some((m, _)) = short.filter(|_| !busy) {
                return Some(Wait::NoInput(m));
            }
        } else if !holds {
            let ok = if recipe.input == material::WATER {
                self.can_cast(at)
            } else {
                has(
                    recipe.input,
                    &shop.refused,
                    usize::from(recipe.kinds).max(1),
                )
            };
            if !ok {
                return Some(Wait::NoInput(recipe.input));
            }
        }
        let there = shop.barrel.is_some() && shop.recipe == index;
        let missing = recipe.brings().filter(|&k| !there && !item_free(k))?;
        Some(match missing {
            ItemKind::Barrel => Wait::NoBarrel,
            kind => Wait::NoItem(kind),
        })
    }

    /// Settles what each idle workshop works next: the front of its build
    /// queue, else the keep line furthest below its target. A line that
    /// cannot start for want of input or an item is skipped for now.
    fn pick_jobs(&mut self) {
        if self
            .workshops
            .values()
            .all(|w| w.queue.is_empty() && w.keeps.is_empty())
        {
            return;
        }
        let supplies = self.unreserved_by_region();
        let free = self.bench_items_by_region();
        let mut stock = self.stock_by_kind();
        let cap = self.orders_cap();
        let at_list: Vec<Pos> = self.workshops.keys().copied().collect();
        for at in at_list {
            let shop = &self.workshops[&at];
            if shop.queue.is_empty() && shop.keeps.is_empty() {
                continue;
            }
            if shop.worker.is_some() {
                if !shop.from_queue && shop.orders > 0 {
                    let r = shop.recipe();
                    *stock.entry(r.stock()).or_default() +=
                        u32::from(shop.orders) * u32::from(r.makes());
                }
                continue;
            }
            // What lies on it half done stays until the magma is back.
            if self.magma_out(at) {
                continue;
            }
            let region = self.reach.region(&self.map, at);
            let limit = self.input_limit(at);
            let item_free = |kind| region.is_some_and(|r| free.contains_key(&(r, kind)));
            let blocked = |index: u8| {
                self.line_blocker(
                    at,
                    index,
                    |m, refused, kinds| {
                        region.is_some_and(|r| {
                            self.input_kinds(limit.as_ref(), r, m, refused, kinds, &supplies)
                        })
                    },
                    |m, refused, units| {
                        region.is_some_and(|r| {
                            self.input_units(at, limit.as_ref(), r, m, refused, &supplies)
                                >= u32::from(units)
                        })
                    },
                    item_free,
                )
                .is_some()
            };
            let from_queue = |ignore_blocked: bool| {
                shop.queue
                    .iter()
                    .find(|l| l.left() > 0 && (ignore_blocked || !blocked(l.recipe)))
                    .map(|l| (l.recipe, l.left().min(cap), true))
            };
            let from_keeps = |ignore_blocked: bool| {
                let mut pick = None;
                let mut best = 0;
                for k in &shop.keeps {
                    let r = shop.kind.recipes()[usize::from(k.recipe)];
                    let have = stock.get(&r.stock()).copied().unwrap_or(0);
                    let gap = shop.keep_goal(k.recipe).saturating_sub(have);
                    if gap > best && (ignore_blocked || !blocked(k.recipe)) {
                        best = gap;
                        let needed = gap.div_ceil(u32::from(r.makes())).min(u32::from(cap));
                        pick = Some((k.recipe, needed as u16, false));
                    }
                }
                pick
            };
            let pick = from_queue(false)
                .or_else(|| from_keeps(false))
                .or_else(|| from_queue(true))
                .or_else(|| from_keeps(true));
            let (recipe, orders, from_queue) = pick.unwrap_or((shop.recipe, 0, false));
            if recipe != shop.recipe {
                self.switch_recipe(at, recipe);
            }
            let shop = self.workshops.get_mut(&at).expect("listed");
            if (shop.orders, shop.from_queue) != (orders, from_queue) {
                shop.orders = orders;
                shop.from_queue = from_queue;
                self.rooms_version += 1;
            }
            if !from_queue && orders > 0 {
                let r = shop.recipe();
                *stock.entry(r.stock()).or_default() += u32::from(orders) * u32::from(r.makes());
            }
        }
    }

    /// Takes a citizen who is gone off every workshop profile.
    pub(super) fn forget_crafter(&mut self, cid: CitizenId) {
        for shop in self.workshops.values_mut() {
            if shop.allowed.remove(&cid) {
                self.rooms_version += 1;
            }
        }
    }

    /// Ends a citizen's craft, releasing the workshop and any load.
    pub(super) fn drop_craft(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(craft) = citizen.craft.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        if let Some(shop) = self.workshops.get_mut(&craft.shop) {
            shop.worker = None;
        }
        if let Some(fetch) = craft.fetch {
            self.release_fetch(at, fetch);
        }
        if let Some(f) = craft.barrel {
            self.release_item(f.item, at, f.carrying);
        }
    }

    /// The labor the citizen's bench work needs: crafting when they are
    /// at none.
    pub(super) fn craft_labor(&self, cid: CitizenId) -> Labors {
        self.citizens
            .get(cid)
            .and_then(|c| c.craft)
            .and_then(|k| self.workshops.get(&k.shop))
            .map_or(Labors::CRAFTING, |w| w.kind.labor())
    }

    pub(super) fn release_crafts(&mut self, affected: impl Fn(&Craft) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.craft.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_craft(cid);
        }
    }

    /// Sends idle crafters to workshops with orders and nobody working.
    /// A supplied workshop gets its nearest crafter. One still short
    /// looks for its nearest pile of input, and the crafter nearest that
    /// pile fetches from it. As with builds, regions with no crafter or
    /// no input left are skipped without a search, and so are workshops
    /// whose profile admits nobody waiting there.
    pub(super) fn assign_crafts(&mut self) {
        if self.workshops.is_empty() {
            return;
        }
        self.pick_jobs();
        let open: Vec<Pos> = self
            .workshops
            .iter()
            .filter(|&(&p, w)| {
                w.orders > 0
                    && w.worker.is_none()
                    && !(w.kind.powered() && w.supplied())
                    && !self.magma_out(p)
            })
            .map(|(&p, _)| p)
            .collect();
        if open.is_empty() {
            return;
        }
        let mut labors: Vec<Labors> = open
            .iter()
            .map(|p| self.workshops[p].kind.labor())
            .collect();
        labors.dedup();
        let mut waiting = self.waiting_where(|_, c| labors.iter().any(|&l| self.takes(c, l)));
        if waiting.is_empty() {
            return;
        }
        let mut supplies = self.unreserved_by_region();
        let wanting = |p: &Pos| self.workshops[p].wants_item().is_some();
        let mut free = if open.iter().any(wanting) {
            self.bench_items_by_region()
        } else {
            BTreeMap::new()
        };
        let mut trips = 0;
        for p in open {
            if waiting.is_empty() || trips == CRAFT_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !self.can_start(p, region, &supplies) {
                // One of two ingredients is gone: the other goes back, so
                // another order can have it.
                let shop = &self.workshops[&p];
                if shop.held > 0 && shop.recipe().also.is_some() {
                    self.return_batch(p);
                    supplies = self.unreserved_by_region();
                }
                continue;
            }
            let shop = &self.workshops[&p];
            let (recipe, supplied, held) = (shop.recipe(), shop.supplied(), shop.held);
            let blend = recipe.blend();
            let wants_item = shop.wants_item();
            let crafters = shop.crafters();
            let limit = self.input_limit(p);
            if !waiting.any_in(region) || !self.admits_waiting(p, &crafters, region, &waiting) {
                continue;
            }
            let (meet, fetch, barrel) = if let Some(kind) = wants_item.filter(|_| supplied) {
                if free.get(&(region, kind)).is_none_or(|&l| l == 0) {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let found = self.bench_item_for(p, kind, &mut path);
                self.scratch_path = path;
                let (at, item) = found.expect("the region has one free");
                (
                    at,
                    None,
                    Some(ItemFetch {
                        item,
                        carrying: false,
                    }),
                )
            } else if supplied {
                (p, None, None)
            } else {
                let input = recipe.input;
                let refused = &self.workshops[&p].refused;
                if recipe.also.is_none()
                    && !self.input_kinds(limit.as_ref(), region, input, refused, 1, &supplies)
                {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let held_as = if held > 0 && !blend {
                    Some(self.workshops[&p].stuff())
                        .filter(|m| !refused.contains(m))
                        .unwrap_or(0)
                } else {
                    0
                };
                let held_as = self.batch_of(held_as, limit.as_ref(), region, &supplies);
                // A wood batch goes on with any kind and is never put back;
                // a fresh one takes a kind that fills it, when one does.
                let any_kind = woody(input) && !blend;
                let switching = held > 0 && held_as == 0 && !blend && !any_kind;
                let mut wants = self.workshops[&p].want(held_as, switching);
                let mut finishing = if switching || (any_kind && held == 0) {
                    let off = &self.workshops[&p].refused;
                    self.finishing(limit.as_ref(), region, recipe, off, &supplies)
                } else {
                    BTreeSet::new()
                };
                // Nothing else can fill a whole batch: keep the part one.
                if switching && finishing.is_empty() {
                    self.scratch_path = path;
                    continue;
                }
                // The kind its line names, while this load can be of it: any
                // of it for wood, else enough for a whole batch.
                let named = self.line_kind(p);
                if named != 0 && !blend && !self.workshops[&p].refuses(named) {
                    let usable = if any_kind {
                        self.input_in(limit.as_ref(), region, named, &supplies)
                    } else if switching {
                        finishing.contains(&named)
                    } else if held == 0 {
                        let off = &self.workshops[&p].refused;
                        let full = self.finishing(limit.as_ref(), region, recipe, off, &supplies);
                        full.contains(&named)
                    } else {
                        false
                    };
                    if usable {
                        finishing = BTreeSet::from([named]);
                        if any_kind {
                            wants = self.workshops[&p].want(0, false);
                        }
                    }
                }
                let found = self.supply_for(
                    p,
                    |m| {
                        if (switching || !finishing.is_empty()) && !finishing.contains(&m) {
                            0
                        } else {
                            wants.of(m)
                        }
                    },
                    |q| limit.as_ref().is_none_or(|tiles| tiles.contains(&q)),
                    &mut path,
                );
                self.scratch_path = path;
                if found.is_none() && blend {
                    // The kinds it lacks are gone: put the batch back, so
                    // the bench starts again when they are there.
                    if held > 0 {
                        self.return_batch(p);
                        supplies = self.unreserved_by_region();
                    }
                    continue;
                }
                let fetch = found.expect("the region has unreserved input");
                if switching {
                    self.return_batch(p);
                    // What came back off the bench is there for the next.
                    supplies = self.unreserved_by_region();
                }
                (fetch.from, Some(fetch), None)
            };
            let found = self.nearest_fit(p, meet, &mut waiting, |cid, c| {
                c.labors.contains(crafters.labor) && crafters.admits(cid, &c.skills)
            });
            let Some((cid, path)) = found else {
                continue;
            };
            trips += 1;
            if let Some(fetch) = fetch {
                *supplies
                    .get_mut(&(region, fetch.material))
                    .expect("counted") -= u32::from(fetch.amount);
                self.reserve(fetch);
            }
            if let Some(f) = barrel {
                let kind = wants_item.expect("a barrel is for a wanted item");
                *free.get_mut(&(region, kind)).expect("counted") -= 1;
                self.claim_item(f.item, cid);
            }
            self.workshops.get_mut(&p).expect("open").worker = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.craft = Some(Craft {
                shop: p,
                fetch,
                barrel,
                writing: false,
            });
        }
    }

    /// Puts the part batch a bench holds back on the ground, for the bench
    /// to start again with other stone.
    pub(super) fn return_batch(&mut self, p: Pos) {
        let shop = self.workshops.get_mut(&p).expect("open");
        let load = shop.load();
        shop.held = 0;
        shop.held_as = 0;
        shop.mix.clear();
        self.rooms_version += 1;
        self.goods_version += 1;
        self.drop_load(p, load);
    }

    /// Puts a bench's batch on the ground at `at`.
    fn drop_load(&mut self, at: Pos, load: Vec<(MaterialId, u16)>) {
        for (m, n) in load {
            self.drop_goods(at, m, n);
        }
    }

    /// The material a batch holding `held_as` goes on with: the same,
    /// or any of the recipe's class once none of it is left to bring, so
    /// a bench is never stuck on a part batch.
    fn batch_of(
        &self,
        held_as: MaterialId,
        limit: Option<&BTreeSet<Pos>>,
        region: u32,
        supplies: &BTreeMap<(u32, MaterialId), u32>,
    ) -> MaterialId {
        if held_as != 0 && self.input_in(limit, region, held_as, supplies) {
            held_as
        } else {
            0
        }
    }

    /// The materials of the recipe's class with enough for a whole batch.
    /// A bench puts a part batch down only for one of these: for less it
    /// would swap between two short stones for ever.
    fn finishing(
        &self,
        limit: Option<&BTreeSet<Pos>>,
        region: u32,
        recipe: Recipe,
        refused: &BTreeSet<MaterialId>,
        supplies: &BTreeMap<(u32, MaterialId), u32>,
    ) -> BTreeSet<MaterialId> {
        let mut units: BTreeMap<MaterialId, u32> = BTreeMap::new();
        if let Some(tiles) = limit {
            for q in tiles {
                if let Some(pile) = self.piles.get(q)
                    && self.reach.region(&self.map, *q) == Some(region)
                {
                    *units.entry(pile.material).or_default() +=
                        u32::from(pile.amount - pile.reserved);
                }
            }
        } else {
            let here = supplies.range((region, 0)..=(region, MaterialId::MAX));
            units.extend(here.map(|(&(_, m), &l)| (m, l)));
        }
        units.retain(|&m, l| {
            material::matches(recipe.input, m)
                && !refused.contains(&m)
                && *l >= u32::from(recipe.cost)
        });
        units.into_keys().collect()
    }

    /// Whether `m` itself, not just some of its class, can be had for the
    /// workshop: unreserved in the region, or on a tile of its input limit.
    /// A part batch held to plain stone, a class as well as a material,
    /// takes nothing else.
    fn input_in(
        &self,
        limit: Option<&BTreeSet<Pos>>,
        region: u32,
        m: MaterialId,
        supplies: &BTreeMap<(u32, MaterialId), u32>,
    ) -> bool {
        let Some(tiles) = limit else {
            return supplies.get(&(region, m)).is_some_and(|&l| l > 0);
        };
        tiles.iter().any(|q| {
            self.piles.get(q).is_some_and(|pile| {
                pile.material == m
                    && pile.amount > pile.reserved
                    && self.reach.region(&self.map, *q) == Some(region)
            })
        })
    }

    /// Whether `kinds` different kinds (food groups) of `input`, none of them
    /// `refused`, can be had for the workshop.
    fn input_kinds(
        &self,
        limit: Option<&BTreeSet<Pos>>,
        region: u32,
        input: MaterialId,
        refused: &BTreeSet<MaterialId>,
        kinds: usize,
        supplies: &BTreeMap<(u32, MaterialId), u32>,
    ) -> bool {
        let takes = |m: MaterialId| material::matches(input, m) && !refused.contains(&m);
        let Some(tiles) = limit else {
            return supplies
                .range((region, 0)..=(region, MaterialId::MAX))
                .filter(|&(&(_, m), &l)| l > 0 && takes(m))
                .map(|(&(_, m), _)| kind_of(m))
                .collect::<BTreeSet<_>>()
                .len()
                >= kinds;
        };
        let mut seen = BTreeSet::new();
        tiles.iter().any(|q| {
            self.piles.get(q).is_some_and(|pile| {
                takes(pile.material)
                    && pile.amount > pile.reserved
                    && self.reach.region(&self.map, *q) == Some(region)
                    && {
                        seen.insert(kind_of(pile.material));
                        seen.len() >= kinds
                    }
            })
        })
    }

    /// Units of `m` in `region` that two-input batches on other benches
    /// with a crafter still have to bring. A batch takes both its inputs
    /// when it starts, so two benches never each haul off one of them.
    fn claimed(&self, but: Pos, region: u32, m: MaterialId) -> u32 {
        let mut claimed = 0;
        for (&at, shop) in &self.workshops {
            let recipe = shop.kind.recipes()[usize::from(shop.recipe)];
            let Some(cid) = shop.worker else { continue };
            if at == but
                || recipe.also.is_none()
                || self.reach.region(&self.map, at) != Some(region)
            {
                continue;
            }
            let craft = self.citizens.get(cid).and_then(|c| c.craft);
            let coming = craft.and_then(|k| k.fetch);
            for (part, n) in recipe
                .parts()
                .filter(|&(part, _)| material::matches(m, part))
            {
                let held = shop.holds_of(usize::from(shop.recipe), part);
                let load = coming
                    .filter(|f| f.material == part)
                    .map_or(0, |f| f.amount);
                claimed += u32::from(n.saturating_sub(held + load));
            }
        }
        claimed
    }

    /// Unreserved units of `input`, none of them `refused`, the workshop at
    /// `at` can have.
    fn input_units(
        &self,
        at: Pos,
        limit: Option<&BTreeSet<Pos>>,
        region: u32,
        input: MaterialId,
        refused: &BTreeSet<MaterialId>,
        supplies: &BTreeMap<(u32, MaterialId), u32>,
    ) -> u32 {
        let takes = |m: MaterialId| material::matches(input, m) && !refused.contains(&m);
        let units: u32 = match limit {
            None => supplies
                .range((region, 0)..=(region, MaterialId::MAX))
                .filter(|&(&(_, m), _)| takes(m))
                .map(|(_, &n)| n)
                .sum(),
            Some(tiles) => tiles
                .iter()
                .filter(|q| self.reach.region(&self.map, **q) == Some(region))
                .filter_map(|q| self.piles.get(q))
                .filter(|pile| takes(pile.material))
                .map(|pile| u32::from(pile.amount.saturating_sub(pile.reserved)))
                .sum(),
        };
        units.saturating_sub(self.claimed(at, region, input))
    }

    /// Whether the idle workshop at `p` can start its recipe: it allows
    /// the ingredient and holds some or can have it.
    fn can_start(&self, p: Pos, region: u32, supplies: &BTreeMap<(u32, MaterialId), u32>) -> bool {
        let shop = &self.workshops[&p];
        let recipe = shop.recipe();
        let index = usize::from(shop.recipe);
        if recipe.also.is_some() {
            let limit = self.input_limit(p);
            return shop.allows(index)
                && recipe.parts().all(|(m, n)| {
                    let left = u32::from(n.saturating_sub(shop.holds_of(index, m)));
                    self.input_units(p, limit.as_ref(), region, m, &shop.refused, supplies) >= left
                });
        }
        shop.allows(index)
            && (shop.held > 0
                || if recipe.input == material::WATER {
                    self.can_cast(p)
                } else {
                    self.input_kinds(
                        self.input_limit(p).as_ref(),
                        region,
                        recipe.input,
                        &shop.refused,
                        usize::from(recipe.kinds).max(1),
                        supplies,
                    )
                })
    }

    /// Picks up, delivers, fetches again or works for a crafter at the
    /// end of a path.
    pub(super) fn work_craft(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, craft) = (citizen.pos, citizen.craft.expect("called for crafters"));
        if craft.writing {
            self.work_write(cid, craft);
            return;
        }
        if let Some(f) = craft.barrel {
            self.work_craft_barrel(cid, craft, f);
            return;
        }
        match craft.fetch {
            Some(fetch) if !fetch.carrying => {
                if at != fetch.from {
                    self.drop_craft(cid);
                    return;
                }
                let found = self.pick_up(cid, fetch, craft.shop);
                self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                    fetch: Some(Fetch {
                        carrying: true,
                        ..fetch
                    }),
                    ..craft
                });
                if !found {
                    self.drop_craft(cid);
                }
            }
            _ if at != craft.shop && !self.by_hand(cid, craft.shop) => self.drop_craft(cid),
            Some(fetch) => {
                let shop = self
                    .workshops
                    .get_mut(&craft.shop)
                    .expect("crafts keep their workshop");
                if shop.recipe().blend() {
                    shop.add_mix(fetch.material, fetch.amount);
                } else {
                    // A wood batch stays the kind it started with.
                    if shop.held == 0 || !woody(fetch.material) {
                        shop.held_as = fetch.material;
                    }
                    shop.held += fetch.amount;
                }
                self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                    fetch: None,
                    ..craft
                });
            }
            None if self.magma_out(craft.shop) => self.drop_craft(cid),
            None => {
                let shop = &self.workshops[&craft.shop];
                let (recipe, held) = (shop.recipe(), shop.held);
                if !shop.supplied() && self.by_hand(cid, craft.shop) {
                    self.drop_craft(cid);
                    return;
                }
                if !shop.supplied() {
                    let limit = self.input_limit(craft.shop);
                    let mut path =
                        std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                    let held_as = if held > 0 && !recipe.blend() {
                        shop.stuff()
                    } else {
                        0
                    };
                    let (wants, fresh) = (shop.want(held_as, false), shop.want(0, true));
                    // Wood mixes, so each load asks for the named kind again.
                    let named = Some(self.line_kind(craft.shop)).filter(|&m| {
                        let here = || self.reach.region(&self.map, craft.shop);
                        woody(recipe.input)
                            && !recipe.blend()
                            && m != 0
                            && !shop.refuses(m)
                            && self
                                .open_piles(here(), limit.as_ref(), move |k| k == m)
                                .next()
                                .is_some()
                    });
                    let any = shop.want(0, false);
                    // A part wood batch with none of its kind left takes another.
                    let rest = (woody(recipe.input) && !recipe.blend() && held_as != 0)
                        .then(|| shop.want(0, false));
                    let ok = |q: Pos| limit.as_ref().is_none_or(|tiles| tiles.contains(&q));
                    let home = self
                        .citizens
                        .get(cid)
                        .and_then(|c| c.burrow)
                        .and_then(|b| self.burrows.get(&b))
                        .map(|b| b.tiles.clone());
                    let of_named = |m: MaterialId| if named == Some(m) { any.of(m) } else { 0 };
                    // A district's citizens fetch from its own stores first.
                    let mut found = None;
                    if named.is_some() {
                        if let Some(tiles) = &home {
                            let near = |q| ok(q) && tiles.contains(&q);
                            found = self.supply_for(at, of_named, near, &mut path);
                        }
                        if found.is_none() {
                            found = self.supply_for(at, of_named, ok, &mut path);
                        }
                    }
                    if found.is_none() {
                        found = home.as_ref().and_then(|tiles| {
                            self.supply_for(
                                at,
                                |m| wants.of(m),
                                |q| ok(q) && tiles.contains(&q),
                                &mut path,
                            )
                        });
                    }
                    if found.is_none() {
                        found = self.supply_for(at, |m| wants.of(m), ok, &mut path);
                    }
                    let mut switching = false;
                    if let (None, Some(rest)) = (found, &rest) {
                        found = self.supply_for(at, |m| rest.of(m), ok, &mut path);
                    } else if found.is_none() && held_as != 0 {
                        let region = self.reach.region(&self.map, craft.shop);
                        let supplies = self.unreserved_by_region();
                        let finishing = region.map_or_else(BTreeSet::new, |r| {
                            let off = &self.workshops[&craft.shop].refused;
                            self.finishing(limit.as_ref(), r, recipe, off, &supplies)
                        });
                        let take = |m| {
                            if finishing.contains(&m) {
                                fresh.of(m)
                            } else {
                                0
                            }
                        };
                        found = self.supply_for(at, take, ok, &mut path);
                        switching = found.is_some();
                    }
                    self.citizens.get_mut(cid).expect("live").path = path;
                    match found {
                        Some(fetch) => {
                            if switching {
                                self.return_batch(craft.shop);
                            }
                            self.reserve(fetch);
                            self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                                fetch: Some(fetch),
                                ..craft
                            });
                        }
                        None => self.drop_craft(cid),
                    }
                    return;
                }
                if shop.kind.powered() {
                    self.drop_craft(cid);
                    return;
                }
                if let Some(kind) = shop.wants_item() {
                    self.fetch_barrel(cid, craft, kind);
                    return;
                }
                if recipe.input == material::WATER && !self.can_cast(craft.shop) {
                    self.drop_craft(cid);
                    return;
                }
                let labor = shop.kind.labor();
                let level = self.citizens.get(cid).map_or(0, |c| c.skills.level(labor));
                let arcane = self.citizens.get(cid).map_or(0, |c| c.skills.arcane());
                let maker = self.citizens.get(cid).and_then(|c| c.person);
                let needed = self.bench_ticks(cid, craft.shop);
                self.practice(cid, labor);
                let shop = self.workshops.get_mut(&craft.shop).expect("live");
                shop.progress += 1;
                if shop.progress < needed {
                    return;
                }
                shop.progress = 0;
                let stuff = shop.stuff();
                shop.held -= recipe.total();
                if shop.held == 0 {
                    shop.held_as = 0;
                    shop.mix.clear();
                }
                let lines = shop.queue.len();
                let ended = shop.finish_one();
                shop.worker = None;
                if let Some(i) = ended {
                    self.drop_queue_kind(craft.shop, lines, i);
                }
                self.rooms_version += 1;
                self.citizens.get_mut(cid).expect("live").craft = None;
                if recipe.input == material::WATER {
                    self.draw_cast(craft.shop);
                }
                self.deliver_of(
                    craft.shop,
                    recipe,
                    stuff,
                    (level, arcane),
                    maker,
                    Quality::Masterwork,
                );
            }
        }
    }

    /// Ticks `cid` takes over one order of what the bench is set to.
    pub(super) fn bench_ticks(&self, cid: CitizenId, at: Pos) -> u32 {
        let shop = &self.workshops[&at];
        let ticks = self.work_ticks(cid, shop.kind.labor(), shop.recipe().ticks);
        let ticks = self.blown_ticks(at, ticks);
        if shop.kind.needs_magma() || self.magma_forge(at) {
            ticks.div_ceil(2)
        } else {
            ticks
        }
    }

    /// Puts what a finished order makes on the bench at `shop`, no better
    /// than `cap`.
    #[cfg(test)]
    pub(super) fn deliver(
        &mut self,
        shop: Pos,
        recipe: Recipe,
        levels: (u8, u8),
        maker: Option<crate::PersonId>,
        cap: Quality,
    ) {
        self.deliver_of(shop, recipe, recipe.input, levels, maker, cap);
    }

    /// Puts what a finished order makes on the bench at `shop`, no better
    /// than `cap`, made of `stuff`, the exact material of the input: a
    /// granite table from granite, copper bars from copper ore.
    pub(super) fn deliver_of(
        &mut self,
        shop: Pos,
        recipe: Recipe,
        stuff: MaterialId,
        (level, arcane): (u8, u8),
        maker: Option<crate::PersonId>,
        cap: Quality,
    ) {
        match recipe.product {
            Product::Bulk { material, makes } => {
                let material = match (recipe.input, material) {
                    (material::STONE, material::BLOCK) => material::block_of(stuff),
                    (material::ORE, material::METAL) => material::bar_of(stuff),
                    (material::WOOD, material::PLANKS) => material::planks_of(stuff),
                    (material::GEM, material::CUT_GEM) => self.cut_gem(shop, stuff, level),
                    _ if material::is_coins(material) => self.strike(material),
                    _ => material,
                };
                self.goods_version += 1;
                self.drop_goods(shop, material, makes);
                if recipe.input == material::CARCASS {
                    self.drop_goods(shop, material::HIDE, 1);
                    self.drop_goods(shop, material::BONE, BUTCHER_BONES);
                }
                self.events.push(Event::Crafted {
                    at: shop,
                    material,
                    amount: makes,
                });
            }
            Product::Item(kind) => {
                let lift = self.workshops.get(&shop).map_or(0, |w| w.kind.lift(stuff));
                let item = self.make_item_capped(shop, kind, stuff, level + lift, maker, cap);
                if kind.is_magic() {
                    let seed = self.tick ^ u64::from(item.index()) << 20;
                    let magic = Magic::forge(stuff, level, arcane, seed);
                    self.items.get_mut(item).expect("just made").magic = Some(magic);
                }
            }
            Product::Set(_) => {
                let item = self.workshops.get_mut(&shop).and_then(|w| w.barrel.take());
                if let Some(item) = item {
                    self.jewels.set.insert(item, stuff);
                    self.place_item(item, shop);
                }
            }
            Product::Brew { makes } => {
                let barrel = self.workshops.get_mut(&shop).and_then(|w| w.barrel.take());
                if let Some(barrel) = barrel {
                    self.items.get_mut(barrel).expect("live").brew = makes as u8;
                    self.place_item(barrel, shop);
                }
                self.events.push(Event::Crafted {
                    at: shop,
                    material: material::BREW,
                    amount: makes,
                });
            }
        }
    }

    /// Sends a crafter at a supplied bench to the nearest item of the kind
    /// it wants: an empty barrel, or something to set a gem in.
    fn fetch_barrel(&mut self, cid: CitizenId, craft: Craft, kind: ItemKind) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let at = citizen.pos;
        let mut path = std::mem::take(&mut citizen.path);
        let found = self.bench_item_for(at, kind, &mut path);
        self.citizens.get_mut(cid).expect("live").path = path;
        let Some((_, item)) = found else {
            self.drop_craft(cid);
            return;
        };
        self.claim_item(item, cid);
        self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
            barrel: Some(ItemFetch {
                item,
                carrying: false,
            }),
            ..craft
        });
    }

    /// Picks up the item a crafter fetches, or sets it on the bench.
    fn work_craft_barrel(&mut self, cid: CitizenId, craft: Craft, f: ItemFetch) {
        let at = self.citizens.get(cid).expect("live").pos;
        if !f.carrying {
            if at != self.items.get(f.item).expect("claimed items stay").at {
                self.drop_craft(cid);
                return;
            }
            self.lift_item(f.item);
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let to = craft.shop;
            let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.craft = Some(Craft {
                barrel: Some(ItemFetch {
                    carrying: true,
                    ..f
                }),
                ..craft
            });
            if found.is_none() {
                self.drop_craft(cid);
            }
        } else if at == craft.shop {
            let item = self.items.get_mut(f.item).expect("live");
            item.at = craft.shop;
            item.carrier = None;
            self.workshops
                .get_mut(&craft.shop)
                .expect("crafts keep their workshop")
                .barrel = Some(f.item);
            self.rooms_version += 1;
            self.goods_version += 1;
            self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                barrel: None,
                ..craft
            });
        } else {
            self.drop_craft(cid);
        }
    }

    /// Whether a citizen the profile and skill range admit waits in
    /// `region` and may work at `at`. A bench open to everyone admits anyone
    /// with its labor.
    fn admits_waiting(&self, at: Pos, crafters: &Crafters, region: u32, waiting: &Waiting) -> bool {
        if crafters.open() {
            return self.anyone_fits(at, region, waiting, &|_, c| {
                c.labors.contains(crafters.labor)
            });
        }
        let fits = |cid: CitizenId, c: &Citizen| {
            c.labors.contains(crafters.labor)
                && crafters.admits(cid, &c.skills)
                && waiting.holds(c.pos, cid)
                && self.reach.region(&self.map, c.pos) == Some(region)
                && self.alert.may_work(cid, c, &self.burrows, at)
        };
        if crafters.allowed.is_empty() {
            self.citizens.iter().any(|(cid, c)| fits(cid, c))
        } else {
            crafters
                .allowed
                .iter()
                .any(|&cid| self.citizens.get(cid).is_some_and(|c| fits(cid, c)))
        }
    }

    /// A workshop record for every workshop piece and no other, input
    /// within the recipe, each crafter and workshop pointing at each
    /// other, profiles naming only live citizens and admitting the
    /// crafter, links naming only stockpile tiles and input on the way
    /// coming from a linked one.
    pub(super) fn workshops_consistent(&self) -> Result<(), Pos> {
        for (&p, piece) in &self.furniture {
            let kind = match piece {
                Furniture::Workshop(kind) => Some(*kind),
                Furniture::Annex => {
                    if self.workshop_at(p).is_none() && self.engine_at(p).is_none() {
                        return Err(p);
                    }
                    None
                }
                _ => None,
            };
            if self.workshops.get(&p).map(|w| w.kind) != kind {
                return Err(p);
            }
        }
        for (&p, shop) in &self.workshops {
            let Some(&recipe) = shop.kind.recipes().get(usize::from(shop.recipe)) else {
                return Err(p);
            };
            let worker = shop.worker.is_none_or(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.craft)
                    .is_some_and(|c| c.shop == p)
            });
            let admitted = shop
                .worker
                .is_none_or(|cid| shop.admits(cid) || self.by_hand(cid, p))
                && shop
                    .allowed
                    .iter()
                    .all(|&cid| self.citizens.get(cid).is_some())
                && shop
                    .take_from
                    .iter()
                    .chain(&shop.give_to)
                    .all(|p| self.stockpile.contains(p));
            let known = usize::from(shop.recipe) < shop.kind.recipes().len();
            let mix = shop.mix.iter().map(|&(_, n)| n).sum::<u16>();
            let mix_ok = if recipe.blend() {
                mix == shop.held
            } else {
                shop.mix.is_empty()
            };
            if !self.furniture.contains_key(&p)
                || !known
                || !mix_ok
                || shop.held > recipe.total()
                || !worker
                || !admitted
            {
                return Err(p);
            }
        }
        for (&p, kinds) in &self.line_kinds {
            let lines = self.workshops.get(&p).map(|w| w.queue.len());
            if lines.is_none_or(|n| kinds.queue.len() > n) {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            let Some(craft) = c.craft else { continue };
            let fits = self.workshops.get(&craft.shop).is_some_and(|w| {
                let recipe = w.recipe();
                w.worker == Some(cid)
                    && (w.orders > 0 || craft.writing && !w.writes.is_empty())
                    && craft.barrel.is_none_or(|b| {
                        craft.fetch.is_none() && {
                            self.items
                                .get(b.item)
                                .is_some_and(|i| w.wants_item() == Some(i.kind) && i.brew == 0)
                        }
                    })
                    && craft.fetch.is_none_or(|f| {
                        (f.carrying || self.input_ok(craft.shop, f.from))
                            && f.amount > 0
                            && if recipe.also.is_some() {
                                let index = usize::from(w.recipe);
                                recipe.parts().any(|(part, n)| {
                                    material::matches(part, f.material)
                                        && w.holds_of(index, part) + f.amount <= n
                                })
                            } else if recipe.mixed() {
                                material::matches(recipe.input, f.material)
                            } else {
                                accepts(
                                    recipe.input,
                                    if w.held > 0 && !woody(recipe.input) {
                                        w.stuff()
                                    } else {
                                        0
                                    },
                                    f.material,
                                )
                            }
                            && w.held + f.amount <= recipe.total()
                    })
            });
            if !fits {
                return Err(craft.shop);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::Piece;

    #[test]
    fn a_statue_is_of_stone_or_of_any_metal_and_planned_from_the_item() {
        let statue = |r: &&Recipe| r.product == Product::Item(ItemKind::Statue);
        let of = |k: WorkshopKind| k.recipes().iter().filter(statue).collect::<Vec<_>>();
        assert_eq!(
            WorkshopKind::ALL
                .into_iter()
                .filter(|&k| !of(k).is_empty())
                .collect::<Vec<_>>(),
            [
                WorkshopKind::Stonecutter,
                WorkshopKind::Forge,
                WorkshopKind::TripHammer,
                WorkshopKind::MagmaForge
            ]
        );
        let newer = |r: &&Recipe| {
            [ItemKind::Chest, ItemKind::Wardrobe]
                .into_iter()
                .any(|k| r.product == Product::Item(k))
        };
        let stone = WorkshopKind::Stonecutter.recipes();
        let last = stone.iter().rev().find(|r| !newer(r));
        assert!(statue(&last.unwrap()), "after all saved ones");
        let metals: Vec<_> = of(WorkshopKind::Forge).iter().map(|r| r.input).collect();
        for m in METALS.iter().copied().chain([
            material::METAL,
            material::SILVER,
            material::GOLD,
            material::SYLUVEL,
        ]) {
            assert!(metals.contains(&m), "{m}");
        }
        let forge = WorkshopKind::Forge.recipes();
        let first = forge.iter().position(|r| statue(&r)).unwrap();
        assert!(
            forge[first..].iter().all(|r| statue(&r) || newer(&r)),
            "after all saved ones"
        );
        let piece = Piece::Furniture(Furniture::Statue);
        assert_eq!(piece.item(), Some(ItemKind::Statue));
        assert!(piece.cost().is_empty());
    }

    #[test]
    fn a_statue_is_worth_its_material_and_the_skill_of_its_maker() {
        let value = |m, level| {
            let mut w = testkit::hall();
            let mut sum = 0;
            for t in 0..40 {
                w.tick = t;
                let id = w.make_item(at(3, 3), ItemKind::Statue, m, level, None);
                let i = w.items.remove(id).unwrap();
                sum += super::super::wealth::item_value(i.material, i.quality);
            }
            sum
        };
        assert!(value(material::SYLUVEL, 0) > value(material::GOLD, 0));
        assert!(value(material::GOLD, 0) > value(material::STONE, 0));
        assert!(value(material::STONE, 10) > value(material::STONE, 0));
    }

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn shop(w: &mut World, p: Pos, kind: WorkshopKind) {
        let piece = Furniture::Workshop(kind);
        w.furniture.insert(p, piece);
        w.add_workshop(p, piece);
    }

    fn crafter(w: &mut World, x: i32, y: i32, level: u8) -> CitizenId {
        let id = testkit::citizen(w, x, y);
        let c = w.citizens.get_mut(id).unwrap();
        for _ in 0..100_000 {
            if c.skills.level(Labors::CRAFTING) >= level {
                break;
            }
            c.skills.practice(Labors::CRAFTING);
        }
        assert!(
            c.skills.level(Labors::CRAFTING) >= level,
            "never reached level {level}"
        );
        id
    }

    fn crafters(allowed: &[CitizenId], low: u8, high: u8) -> Crafters {
        Crafters {
            allowed: allowed.iter().copied().collect(),
            low,
            high,
            labor: Labors::CRAFTING,
            arcane: false,
        }
    }

    #[test]
    fn a_bench_is_open_only_when_nobody_is_kept_out() {
        let mut w = testkit::hall();
        let a = testkit::citizen(&mut w, 1, 1);
        assert!(crafters(&[], 0, MAX_LEVEL).open());
        assert!(!crafters(&[a], 0, MAX_LEVEL).open());
        assert!(!crafters(&[], 1, MAX_LEVEL).open());
        assert!(!crafters(&[], 0, MAX_LEVEL - 1).open());
        assert!(!crafters(&[a], 1, MAX_LEVEL - 1).open());
        assert!(!crafters(&[a], 1, MAX_LEVEL).open());
        assert!(!crafters(&[a], 0, MAX_LEVEL - 1).open());
        assert!(!crafters(&[], 1, MAX_LEVEL - 1).open());
    }

    fn region_of(w: &World, p: Pos) -> u32 {
        w.reach.region(&w.map, p).expect("walkable")
    }

    #[test]
    fn an_open_bench_admits_any_waiting_crafter() {
        let mut w = testkit::hall();
        crafter(&mut w, 5, 5, 0);
        let region = region_of(&w, at(5, 5));
        let waiting = w.waiting_where(|_, _| true);
        assert!(w.admits_waiting(at(5, 5), &crafters(&[], 0, MAX_LEVEL), region, &waiting));
        assert!(!w.admits_waiting(at(5, 5), &crafters(&[], 1, MAX_LEVEL), region, &waiting));
    }

    #[test]
    fn a_closed_bench_admits_a_waiting_citizen_the_range_lets_in() {
        let mut w = testkit::hall();
        let low = crafter(&mut w, 5, 5, 0);
        let region = region_of(&w, at(5, 5));
        let waiting = w.waiting_where(|_, _| true);
        let skilled = crafters(&[], 1, MAX_LEVEL);
        assert!(!w.admits_waiting(at(5, 5), &skilled, region, &waiting));
        let high = crafter(&mut w, 6, 5, 1);
        let waiting = w.waiting_where(|_, _| true);
        assert!(w.admits_waiting(at(5, 5), &skilled, region, &waiting));
        let only_low = w.waiting_where(|cid, _| cid == low);
        assert!(!w.admits_waiting(at(5, 5), &skilled, region, &only_low));
        let only_high = w.waiting_where(|cid, _| cid == high);
        assert!(w.admits_waiting(at(5, 5), &skilled, region, &only_high));
    }

    #[test]
    fn admission_needs_the_citizen_waiting_in_that_region() {
        let mut w = testkit::hall();
        let a = crafter(&mut w, 5, 5, 1);
        let region = region_of(&w, at(5, 5));
        let waiting = w.waiting_where(|_, _| true);
        let skilled = crafters(&[], 1, MAX_LEVEL);
        assert!(w.admits_waiting(at(5, 5), &skilled, region, &waiting));
        assert!(!w.admits_waiting(at(5, 5), &skilled, region + 1, &waiting));
        let nobody = w.waiting_where(|_, _| false);
        assert!(!w.admits_waiting(at(5, 5), &skilled, region, &nobody));
        let named = crafters(&[a], 0, MAX_LEVEL - 1);
        assert!(w.admits_waiting(at(5, 5), &named, region, &waiting));
        assert!(!w.admits_waiting(at(5, 5), &named, region + 1, &waiting));
        assert!(!w.admits_waiting(at(5, 5), &named, region, &nobody));
    }

    #[test]
    fn a_named_crafter_must_be_the_one_waiting() {
        let mut w = testkit::hall();
        let a = crafter(&mut w, 5, 5, 0);
        let b = crafter(&mut w, 6, 5, 0);
        let region = region_of(&w, at(5, 5));
        let only_b = w.waiting_where(|cid, _| cid == b);
        assert!(!w.admits_waiting(at(5, 5), &crafters(&[a], 0, MAX_LEVEL), region, &only_b));
        assert!(w.admits_waiting(at(5, 5), &crafters(&[b], 0, MAX_LEVEL), region, &only_b));
        assert!(w.admits_waiting(at(5, 5), &crafters(&[a, b], 0, MAX_LEVEL), region, &only_b));
        let unskilled = crafters(&[a], 1, MAX_LEVEL);
        let all = w.waiting_where(|_, _| true);
        assert!(!w.admits_waiting(at(5, 5), &unskilled, region, &all));
    }

    #[test]
    fn a_workshop_counts_the_crafters_it_lets_in() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        assert_eq!(w.qualified_crafters(p), 0);
        shop(&mut w, p, WorkshopKind::Carpenter);
        assert_eq!(w.qualified_crafters(p), 0);
        let _ = crafter(&mut w, 1, 1, 0);
        let b = crafter(&mut w, 2, 1, 1);
        let c = crafter(&mut w, 3, 1, 1);
        assert_eq!(w.qualified_crafters(p), 3);
        w.set_skill_range(p, 1, MAX_LEVEL);
        assert_eq!(w.qualified_crafters(p), 2);
        w.set_allowed(p, b, true);
        assert_eq!(w.qualified_crafters(p), 1);
        w.set_allowed(p, c, true);
        assert_eq!(w.qualified_crafters(p), 2);
    }

    #[test]
    fn editing_a_workshop_bumps_the_room_version_once() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        let c = crafter(&mut w, 1, 1, 0);
        let v = w.rooms_version;
        w.set_skill_range(p, 1, 3);
        assert_eq!(w.rooms_version, v + 1);
        w.set_burrow_input(p, true);
        assert_eq!(w.rooms_version, v + 2);
        w.set_allowed(p, c, true);
        assert_eq!(w.rooms_version, v + 3);
        w.drop_workshop(p);
        assert_eq!(w.rooms_version, v + 4);
        assert!(w.workshops.is_empty());
    }

    #[test]
    fn a_part_batch_goes_on_with_other_stone_once_its_own_is_gone() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Stonecutter);
        let bed = WorkshopKind::Stonecutter
            .recipes()
            .iter()
            .position(|r| r.product == Product::Item(ItemKind::Bed))
            .expect("a stone bed") as u8;
        let s = w.workshops.get_mut(&p).unwrap();
        s.recipe = bed;
        s.orders = 1;
        s.held = 1;
        s.held_as = material::GRANITE;
        w.drop_goods(at(20, 5), material::STONE, 5);
        let c = crafter(&mut w, 12, 5, 0);
        w.assign_crafts();
        let fetch = w.citizens.get(c).unwrap().craft.and_then(|k| k.fetch);
        assert_eq!(fetch.map(|f| f.material), Some(material::STONE));
    }

    #[test]
    fn a_part_batch_that_goes_on_with_other_stone_is_still_consistent() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Stonecutter);
        let bed = WorkshopKind::Stonecutter
            .recipes()
            .iter()
            .position(|r| r.product == Product::Item(ItemKind::Bed))
            .expect("a stone bed") as u8;
        let s = w.workshops.get_mut(&p).unwrap();
        s.recipe = bed;
        s.orders = 1;
        s.held = 1;
        s.held_as = material::GRANITE;
        w.drop_goods(at(20, 5), material::STONE, 5);
        crafter(&mut w, 12, 5, 0);
        w.assign_crafts();
        assert_eq!(w.workshops_consistent(), Ok(()));
    }

    #[test]
    fn a_bench_that_goes_on_with_other_stone_gives_back_its_part_batch() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Stonecutter);
        let bed = WorkshopKind::Stonecutter
            .recipes()
            .iter()
            .position(|r| r.product == Product::Item(ItemKind::Bed))
            .expect("a stone bed") as u8;
        let s = w.workshops.get_mut(&p).unwrap();
        s.recipe = bed;
        s.orders = 1;
        s.held = 1;
        s.held_as = material::GRANITE;
        w.drop_goods(at(20, 5), material::STONE, 5);
        let c = crafter(&mut w, 12, 5, 0);
        w.assign_crafts();
        let fetch = w.citizens.get(c).unwrap().craft.and_then(|k| k.fetch);
        assert_eq!(
            fetch.map(|f| (f.material, f.amount)),
            Some((material::STONE, 3))
        );
        assert_eq!((w.workshops[&p].held, w.workshops[&p].held_as), (0, 0));
        assert_eq!(w.piles[&p].material, material::GRANITE);
        for _ in 0..2000 {
            w.step();
            assert_eq!(w.workshops_consistent(), Ok(()));
        }
        let beds: Vec<_> = w
            .items
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Bed)
            .map(|(_, i)| i.material)
            .collect();
        assert_eq!(beds, [material::STONE]);
    }

    fn stone_bed_bench(w: &mut World, p: Pos, held: u16, held_as: MaterialId) {
        shop(w, p, WorkshopKind::Stonecutter);
        let bed = WorkshopKind::Stonecutter
            .recipes()
            .iter()
            .position(|r| r.product == Product::Item(ItemKind::Bed))
            .expect("a stone bed") as u8;
        let s = w.workshops.get_mut(&p).unwrap();
        s.recipe = bed;
        s.orders = 1;
        s.held = held;
        s.held_as = held_as;
    }

    #[test]
    fn a_part_batch_with_its_stone_still_to_bring_is_topped_up_not_returned() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        stone_bed_bench(&mut w, p, 1, material::STONE);
        w.drop_goods(at(20, 5), material::STONE, 5);
        let c = crafter(&mut w, 12, 5, 0);
        let (rooms, goods) = (w.rooms_version, w.goods_version);
        w.assign_crafts();
        let fetch = w.citizens.get(c).unwrap().craft.and_then(|k| k.fetch);
        assert_eq!(
            fetch.map(|f| (f.material, f.amount)),
            Some((material::STONE, 2))
        );
        assert_eq!(
            (w.workshops[&p].held, w.workshops[&p].held_as),
            (1, material::STONE)
        );
        assert!(!w.piles.contains_key(&p));
        assert_eq!(
            (w.rooms_version, w.goods_version),
            (rooms, goods + 1),
            "only the reservation"
        );
    }

    /// Fort-stress seed 27: a bed bench two plain stone in, with only one
    /// limestone left to bring.
    #[test]
    fn a_part_batch_of_plain_stone_waits_for_a_whole_batch_of_another_kind() {
        for limited in [false, true] {
            let mut w = testkit::hall();
            let p = at(10, 5);
            let pile = at(6, 3);
            stone_bed_bench(&mut w, p, 2, material::STONE);
            if limited {
                w.workshops.get_mut(&p).unwrap().take_from = BTreeSet::from([pile]);
            }
            w.drop_goods(pile, material::LIMESTONE, 1);
            // Plenty of what will not do: not stone, or off the bench's tiles.
            w.drop_goods(at(25, 5), material::APPLES, 40);
            if limited {
                w.drop_goods(at(30, 5), material::GRANITE, 40);
            }
            let c = crafter(&mut w, 12, 5, 0);
            w.assign_crafts();
            assert!(w.citizens.get(c).unwrap().craft.is_none());
            assert_eq!(w.workshops[&p].held, 2);
            w.drop_goods(pile, material::LIMESTONE, 2);
            w.assign_crafts();
            let fetch = w.citizens.get(c).unwrap().craft.and_then(|k| k.fetch);
            assert_eq!(
                fetch.map(|f| (f.material, f.amount)),
                Some((material::LIMESTONE, 3))
            );
            assert_eq!(w.workshops[&p].held, 0);
            assert_eq!(w.piles[&p].amount, 2, "the plain stone is put back");
        }
    }

    #[test]
    fn a_part_batch_is_not_swapped_to_and_fro_between_two_short_stones() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        stone_bed_bench(&mut w, p, 2, material::STONE);
        w.drop_goods(at(6, 3), material::LIMESTONE, 1);
        w.drop_goods(at(30, 5), material::GRANITE, 40);
        crafter(&mut w, 12, 5, 0);
        for _ in 0..2000 {
            w.step();
        }
        assert_eq!(w.workshops[&p].orders, 0, "the bed is made");
        assert_eq!(w.piles[&at(30, 5)].amount, 37, "of granite");
    }

    #[test]
    fn a_crafter_sent_to_a_part_batch_passes_over_a_nearer_stone_too_short_to_finish_it() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        stone_bed_bench(&mut w, p, 2, material::STONE);
        w.drop_goods(at(6, 3), material::LIMESTONE, 1);
        w.drop_goods(at(30, 5), material::GRANITE, 40);
        let c = crafter(&mut w, 12, 5, 0);
        w.assign_crafts();
        let fetch = w.citizens.get(c).unwrap().craft.and_then(|k| k.fetch);
        assert_eq!(
            fetch.map(|f| (f.material, f.amount)),
            Some((material::GRANITE, 3))
        );
    }

    /// The same choice made by a crafter already at the bench.
    #[test]
    fn a_crafter_at_the_bench_keeps_the_part_batch_when_no_stone_can_finish_it() {
        for limited in [false, true] {
            let mut w = testkit::hall();
            let p = at(10, 5);
            let pile = at(6, 3);
            stone_bed_bench(&mut w, p, 0, 0);
            if limited {
                w.workshops.get_mut(&p).unwrap().take_from = BTreeSet::from([pile]);
            }
            w.drop_goods(pile, material::GRANITE, 2);
            crafter(&mut w, 12, 5, 0);
            for _ in 0..200 {
                if w.workshops[&p].held == 2 {
                    break;
                }
                w.step();
            }
            assert_eq!(w.workshops[&p].held, 2);
            w.drop_goods(pile, material::LIMESTONE, 1);
            for _ in 0..50 {
                w.step();
                assert_eq!(w.workshops[&p].held, 2);
                assert_eq!(w.workshops[&p].stuff(), material::GRANITE);
            }
        }
    }

    #[test]
    fn stone_already_claimed_cannot_finish_a_batch_from_the_input_tiles() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        let pile = at(6, 3);
        stone_bed_bench(&mut w, p, 0, 0);
        w.drop_goods(pile, material::GRANITE, 3);
        let recipe = w.workshops[&p].recipe();
        let region = region_of(&w, pile);
        let finishes = |w: &World| {
            let tiles = BTreeSet::from([pile]);
            w.finishing(
                Some(&tiles),
                region,
                recipe,
                &BTreeSet::new(),
                &BTreeMap::new(),
            )
        };
        assert_eq!(finishes(&w), BTreeSet::from([material::GRANITE]));
        w.piles.get_mut(&pile).unwrap().reserved = 1;
        assert!(finishes(&w).is_empty());
    }

    #[test]
    fn a_crafter_at_the_bench_goes_on_with_other_stone_once_its_own_is_gone() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        stone_bed_bench(&mut w, p, 1, material::GRANITE);
        w.drop_goods(at(20, 5), material::STONE, 5);
        let c = crafter(&mut w, 10, 5, 0);
        w.citizens.get_mut(c).unwrap().craft = Some(Craft {
            shop: p,
            fetch: None,
            barrel: None,
            writing: false,
        });
        w.work_craft(c);
        let fetch = w.citizens.get(c).unwrap().craft.and_then(|k| k.fetch);
        assert_eq!(fetch.map(|f| f.material), Some(material::STONE));
    }

    #[test]
    fn stone_nobody_may_carry_to_a_bench_is_left_for_the_next() {
        let (mut w, cid) = testkit::held_east();
        let (barred, open) = (at(10, 5), at(32, 5));
        for p in [barred, open] {
            stone_bed_bench(&mut w, p, 0, 0);
        }
        w.drop_goods(at(20, 2), material::STONE, 4);
        w.assign_crafts();
        let craft = w.citizens.get(cid).unwrap().craft.expect("at work");
        assert_eq!(craft.shop, open);
        assert_eq!(w.take_search_visits().len(), 2);
    }

    #[test]
    fn stone_given_back_in_a_pass_can_be_fetched_by_the_next_bench() {
        let mut w = testkit::hall();
        let (first, next) = (at(10, 5), at(14, 5));
        stone_bed_bench(&mut w, first, 2, material::GRANITE);
        stone_bed_bench(&mut w, next, 0, 0);
        w.drop_goods(at(30, 5), material::BASALT, 3);
        crafter(&mut w, 12, 5, 0);
        crafter(&mut w, 13, 5, 0);
        w.assign_crafts();
        let fetched: BTreeSet<(Pos, MaterialId, u16)> = w
            .citizens
            .iter()
            .filter_map(|(_, c)| c.craft.and_then(|k| k.fetch))
            .map(|f| (f.from, f.material, f.amount))
            .collect();
        assert_eq!(
            fetched,
            BTreeSet::from([
                (at(30, 5), material::BASALT, 3),
                (first, material::GRANITE, 2)
            ])
        );
    }

    #[test]
    fn food_given_back_in_a_pass_can_be_fetched_by_the_next_kitchen() {
        let mut w = testkit::hall();
        let (first, next) = (at(10, 5), at(14, 5));
        for (p, cost) in [(first, 4), (next, 2)] {
            open_shop(&mut w, p, WorkshopKind::Kitchen, 0);
            let meal = WorkshopKind::Kitchen
                .recipes()
                .iter()
                .position(|r| r.mixed() && r.cost == cost)
                .expect("a meal of that size") as u8;
            w.workshops.get_mut(&p).unwrap().recipe = meal;
        }
        // Three apples towards a meal that wants two kinds, and only more
        // fruit to be had.
        w.workshops
            .get_mut(&first)
            .unwrap()
            .add_mix(material::APPLES, 3);
        w.drop_goods(at(30, 5), material::PEARS, 2);
        crafter(&mut w, 12, 5, 0);
        crafter(&mut w, 13, 5, 0);
        w.assign_crafts();
        assert_eq!(w.workshops[&first].held, 0);
        let fetched: Vec<(Pos, MaterialId)> = w
            .citizens
            .iter()
            .filter_map(|(_, c)| c.craft.and_then(|k| k.fetch))
            .map(|f| (f.from, f.material))
            .collect();
        assert_eq!(fetched, [(first, material::APPLES)]);
    }

    #[test]
    fn an_empty_bench_fetches_the_full_cost_and_returns_nothing() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        stone_bed_bench(&mut w, p, 0, 0);
        w.drop_goods(at(20, 5), material::STONE, 5);
        let c = crafter(&mut w, 12, 5, 0);
        let (rooms, goods) = (w.rooms_version, w.goods_version);
        w.assign_crafts();
        let fetch = w.citizens.get(c).unwrap().craft.and_then(|k| k.fetch);
        assert_eq!(
            fetch.map(|f| (f.material, f.amount)),
            Some((material::STONE, 3))
        );
        assert!(!w.piles.contains_key(&p));
        assert_eq!(
            (w.rooms_version, w.goods_version),
            (rooms, goods + 1),
            "only the reservation"
        );
    }

    #[test]
    fn giving_back_a_part_batch_bumps_each_version_for_the_goods_it_puts_down() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        stone_bed_bench(&mut w, p, 2, material::GRANITE);
        let (rooms, goods) = (w.rooms_version, w.goods_version);
        w.return_batch(p);
        assert_eq!(w.rooms_version, rooms + 1);
        assert_eq!(w.goods_version, goods + 2, "its own bump and the pile's");
        assert_eq!(w.piles[&p].amount, 2);
    }

    #[test]
    fn dropping_a_bench_clears_its_annex_and_gives_back_what_it_held() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        assert_eq!(w.furniture.len(), 9);
        w.workshops.get_mut(&p).unwrap().held = 1;
        w.drop_workshop(p);
        assert!(!w.furniture.contains_key(&at(11, 5)));
        assert_eq!(w.piles[&p].amount, 1);
    }

    #[test]
    fn skill_range_is_clamped_and_sends_off_a_crafter_outside_it() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        w.set_skill_range(p, 9, 2);
        let s = &w.workshops[&p];
        assert_eq!((s.min_skill, s.max_skill), (2, 2));
        w.set_skill_range(p, 0, 200);
        let s = &w.workshops[&p];
        assert_eq!((s.min_skill, s.max_skill), (0, MAX_LEVEL));
    }

    #[test]
    fn a_planned_bench_is_dropped_from_any_of_its_tiles() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        w.add_site(
            p,
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter)),
        );
        assert!(w.sites.contains_key(&p));
        w.drop_planned_bench_over(at(11, 6));
        assert!(w.sites.is_empty());
    }

    #[test]
    fn a_bench_says_what_keeps_it_off_its_footprint() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        let kind = WorkshopKind::Carpenter;
        let bench = Piece::Furniture(Furniture::Workshop(kind));
        assert_eq!(w.bench_misfit(p, kind), None);
        w.trees.insert(
            at(11, 6),
            super::super::trees::Tree {
                growth: 0,
                marked: false,
                feller: None,
            },
        );
        assert_eq!(w.bench_misfit(p, kind), None, "the order waits for it");
        w.trees.clear();
        w.farms.insert(at(9, 4), Default::default());
        assert_eq!(w.bench_misfit(p, kind), Some("A farm plot is in the way"));
        w.farms.clear();
        w.furniture.insert(at(9, 5), Furniture::Bed);
        assert_eq!(
            w.bench_misfit(p, kind),
            Some("Something is built in the way")
        );
        w.furniture.clear();
        assert_eq!(w.bench_misfit(at(0, 0), kind), Some("Needs bare floor"));
        w.plan(crate::Area::single(p), bench);
        assert!(w.sites.contains_key(&p));
        assert_eq!(w.bench_misfit(p, kind), Some("A plan is in the way"));
        assert_eq!(
            w.bench_misfit(at(12, 5), kind),
            Some("A plan is in the way")
        );
    }

    #[test]
    fn a_burrow_limit_with_no_burrow_around_limits_nothing() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        assert!(w.input_ok(p, at(1, 1)));
        w.workshops.get_mut(&p).unwrap().burrow_input = true;
        assert_eq!(w.input_limit(p), None);
        assert!(w.input_ok(p, at(1, 1)));
        w.workshops.get_mut(&p).unwrap().take_from.insert(at(2, 2));
        assert_eq!(w.input_limit(p), Some([at(2, 2)].into()));
    }

    fn fetch(from: Pos, material: MaterialId, amount: u16, carrying: bool) -> Fetch {
        Fetch {
            from,
            material,
            amount,
            carrying,
        }
    }

    fn working(w: &mut World, p: Pos, c: CitizenId, fetch: Option<Fetch>) {
        w.workshops.get_mut(&p).unwrap().worker = Some(c);
        w.workshops.get_mut(&p).unwrap().orders = 1;
        w.citizens.get_mut(c).unwrap().craft = Some(Craft {
            shop: p,
            fetch,
            barrel: None,
            writing: false,
        });
    }

    #[test]
    fn a_crafter_on_the_way_to_unlinked_input_turns_back() {
        for (carrying, from, drops) in [
            (false, at(8, 8), true),
            (true, at(8, 8), false),
            (false, at(2, 2), false),
        ] {
            let mut w = testkit::hall();
            let p = at(10, 5);
            shop(&mut w, p, WorkshopKind::Carpenter);
            w.workshops.get_mut(&p).unwrap().take_from.insert(at(2, 2));
            let c = crafter(&mut w, 1, 1, 0);
            working(&mut w, p, c, Some(fetch(from, material::WOOD, 1, carrying)));
            w.release_unlinked_fetches();
            assert_eq!(w.citizens.get(c).unwrap().craft.is_none(), drops);
        }
    }

    #[test]
    fn removing_a_burrow_turns_back_fetches_it_alone_allowed() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        w.workshops.get_mut(&p).unwrap().burrow_input = true;
        for (id, from) in [(0, at(2, 2)), (1, at(8, 8))] {
            let mut b = crate::world::Burrow::default();
            b.tiles.extend([p, from]);
            w.burrows.insert(id, b);
        }
        let c = crafter(&mut w, 1, 1, 0);
        working(
            &mut w,
            p,
            c,
            Some(fetch(at(2, 2), material::WOOD, 1, false)),
        );
        w.release_unlinked_fetches();
        assert!(w.citizens.get(c).unwrap().craft.is_some());
        w.remove_burrow(0);
        assert!(w.citizens.get(c).unwrap().craft.is_none());
    }

    fn consistent_world() -> (World, Pos, CitizenId) {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        w.stockpile.insert(at(2, 2));
        let c = crafter(&mut w, 1, 1, 0);
        working(
            &mut w,
            p,
            c,
            Some(fetch(at(2, 2), material::WOOD, 1, false)),
        );
        assert_eq!(w.workshops_consistent(), Ok(()));
        (w, p, c)
    }

    fn set_fetch(w: &mut World, c: CitizenId, f: impl FnOnce(&mut Fetch)) {
        let craft = w.citizens.get_mut(c).unwrap().craft.as_mut().unwrap();
        f(craft.fetch.as_mut().unwrap());
    }

    #[test]
    fn a_stray_annex_or_missing_record_is_found() {
        let (mut w, p, _) = consistent_world();
        w.furniture.insert(at(20, 5), Furniture::Annex);
        assert_eq!(w.workshops_consistent(), Err(at(20, 5)));
        w.furniture.remove(&at(20, 5));
        w.furniture
            .insert(at(20, 5), Furniture::Workshop(WorkshopKind::Forge));
        assert_eq!(w.workshops_consistent(), Err(at(20, 5)));
        w.furniture.remove(&at(20, 5));
        w.workshops.get_mut(&p).unwrap().kind = WorkshopKind::Forge;
        assert!(w.workshops_consistent().is_err());
    }

    #[test]
    fn each_workshop_slip_is_found() {
        let (mut w, p, c) = consistent_world();
        w.workshops.get_mut(&p).unwrap().held = 5;
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().held = 0;
        w.workshops.get_mut(&p).unwrap().recipe = 99;
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().recipe = 0;
        w.workshops.get_mut(&p).unwrap().worker = None;
        assert!(w.workshops_consistent().is_err());
        w.workshops.get_mut(&p).unwrap().worker = Some(c);
        assert_eq!(w.workshops_consistent(), Ok(()));
        let other = crafter(&mut w, 3, 3, 0);
        w.workshops.get_mut(&p).unwrap().allowed.insert(other);
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().allowed.insert(c);
        assert_eq!(w.workshops_consistent(), Ok(()));
        w.workshops.get_mut(&p).unwrap().allowed.clear();
        w.workshops.get_mut(&p).unwrap().allowed.insert(c);
        w.citizens.remove(other);
        w.workshops.get_mut(&p).unwrap().allowed.insert(other);
        assert_eq!(w.workshops_consistent(), Err(p));
    }

    #[test]
    fn a_profile_that_leaves_the_crafter_out_is_found() {
        let (mut w, p, _) = consistent_world();
        let other = crafter(&mut w, 3, 3, 0);
        w.workshops.get_mut(&p).unwrap().allowed.insert(other);
        assert_eq!(w.workshops_consistent(), Err(p));
    }

    #[test]
    fn links_must_name_stockpile_tiles() {
        let (mut w, p, _) = consistent_world();
        w.workshops.get_mut(&p).unwrap().give_to.insert(at(7, 7));
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().give_to.clear();
        w.workshops.get_mut(&p).unwrap().take_from.insert(at(2, 2));
        assert_eq!(w.workshops_consistent(), Ok(()));
        w.workshops.get_mut(&p).unwrap().take_from.insert(at(7, 7));
        assert_eq!(w.workshops_consistent(), Err(p));
        w.stockpile.insert(at(7, 7));
        w.workshops.get_mut(&p).unwrap().give_to.insert(at(2, 2));
        assert_eq!(w.workshops_consistent(), Ok(()));
        w.workshops.get_mut(&p).unwrap().give_to.insert(at(9, 9));
        assert_eq!(w.workshops_consistent(), Err(p));
    }

    #[test]
    fn a_crafter_must_match_the_workshop_and_the_load() {
        let (mut w, p, c) = consistent_world();
        set_fetch(&mut w, c, |f| f.amount = 0);
        assert_eq!(w.workshops_consistent(), Err(p));
        set_fetch(&mut w, c, |f| f.amount = 3);
        assert_eq!(w.workshops_consistent(), Err(p));
        set_fetch(&mut w, c, |f| f.amount = 1);
        w.workshops.get_mut(&p).unwrap().held = 1;
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().recipe = 1;
        assert_eq!(w.workshops_consistent(), Ok(()));
        set_fetch(&mut w, c, |f| f.amount = 2);
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().held = 0;
        assert_eq!(w.workshops_consistent(), Ok(()));
        set_fetch(&mut w, c, |f| f.amount = 1);
        set_fetch(&mut w, c, |f| f.material = material::STONE);
        assert_eq!(w.workshops_consistent(), Err(p));
        set_fetch(&mut w, c, |f| f.material = material::WOOD);
        set_fetch(&mut w, c, |f| f.from = at(5, 5));
        w.workshops.get_mut(&p).unwrap().take_from.insert(at(2, 2));
        assert_eq!(w.workshops_consistent(), Err(p));
        set_fetch(&mut w, c, |f| f.carrying = true);
        assert_eq!(w.workshops_consistent(), Ok(()));
        w.workshops.get_mut(&p).unwrap().orders = 0;
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().orders = 1;
        let d = crafter(&mut w, 4, 4, 0);
        w.workshops.get_mut(&p).unwrap().worker = Some(d);
        assert!(w.workshops_consistent().is_err());
        w.citizens.get_mut(d).unwrap().craft = Some(Craft {
            shop: p,
            fetch: None,
            barrel: None,
            writing: false,
        });
        assert!(w.workshops_consistent().is_err());
    }

    fn brewery() -> (World, Pos, CitizenId, ItemId) {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Brewery);
        let c = crafter(&mut w, 1, 1, 0);
        let barrel = w.make_item(at(3, 3), ItemKind::Barrel, material::WOOD, 0, None);
        w.workshops.get_mut(&p).unwrap().worker = Some(c);
        w.workshops.get_mut(&p).unwrap().orders = 1;
        w.citizens.get_mut(c).unwrap().craft = Some(Craft {
            shop: p,
            fetch: None,
            barrel: Some(ItemFetch {
                item: barrel,
                carrying: false,
            }),
            writing: false,
        });
        (w, p, c, barrel)
    }

    #[test]
    fn a_barrel_fetch_is_held_to_the_brewery_rules() {
        let (mut w, p, c, barrel) = brewery();
        assert_eq!(w.workshops_consistent(), Ok(()));
        w.workshops.get_mut(&p).unwrap().barrel = Some(barrel);
        assert_eq!(w.workshops_consistent(), Err(p));
        w.workshops.get_mut(&p).unwrap().barrel = None;
        w.items.get_mut(barrel).unwrap().brew = 1;
        assert_eq!(w.workshops_consistent(), Err(p));
        w.items.get_mut(barrel).unwrap().brew = 0;
        w.items.get_mut(barrel).unwrap().kind = ItemKind::Chair;
        assert_eq!(w.workshops_consistent(), Err(p));
        w.items.get_mut(barrel).unwrap().kind = ItemKind::Barrel;
        let craft = w.citizens.get(c).unwrap().craft.unwrap();
        w.citizens.get_mut(c).unwrap().craft = Some(Craft {
            fetch: Some(fetch(at(2, 2), material::SUNROOT, 1, true)),
            ..craft
        });
        assert_eq!(w.workshops_consistent(), Err(p));
        w.citizens.get_mut(c).unwrap().craft = Some(craft);
        w.workshops.get_mut(&p).unwrap().kind = WorkshopKind::Brewery;
        assert_eq!(w.workshops_consistent(), Ok(()));
    }

    #[test]
    fn a_barrel_wanted_only_by_a_brewery() {
        let (mut w, p, _, _) = brewery();
        w.furniture
            .insert(p, Furniture::Workshop(WorkshopKind::Carpenter));
        w.workshops.get_mut(&p).unwrap().kind = WorkshopKind::Carpenter;
        assert_eq!(w.workshops_consistent(), Err(p));
    }

    #[test]
    fn setting_the_barrel_in_the_brewery_moves_both_versions() {
        let (mut w, p, c, barrel) = brewery();
        w.citizens.get_mut(c).unwrap().pos = p;
        let craft = Craft {
            shop: p,
            fetch: None,
            barrel: Some(ItemFetch {
                item: barrel,
                carrying: true,
            }),
            writing: false,
        };
        w.citizens.get_mut(c).unwrap().craft = Some(craft);
        let (rooms, goods) = (w.rooms_version, w.goods_version);
        w.work_craft_barrel(
            c,
            craft,
            ItemFetch {
                item: barrel,
                carrying: true,
            },
        );
        assert_eq!(w.workshops[&p].barrel, Some(barrel));
        assert_eq!(w.rooms_version, rooms + 1);
        assert_eq!(w.goods_version, goods + 1);
        assert_eq!(w.items.get(barrel).unwrap().at, p);
        assert!(w.citizens.get(c).unwrap().craft.unwrap().barrel.is_none());
    }

    #[test]
    fn a_closed_bench_does_not_use_up_supplies_it_cannot_staff() {
        let mut w = testkit::hall();
        let (p, q) = (at(20, 5), at(30, 5));
        shop(&mut w, p, WorkshopKind::Carpenter);
        shop(&mut w, q, WorkshopKind::Carpenter);
        for p in [p, q] {
            w.workshops.get_mut(&p).unwrap().orders = 1;
        }
        w.workshops.get_mut(&p).unwrap().min_skill = 1;
        let c = crafter(&mut w, 1, 1, 0);
        w.citizens.get_mut(c).unwrap().labors = Labors::CRAFTING;
        w.drop_goods(at(2, 2), material::WOOD, 1);
        w.assign_crafts();
        assert_eq!(w.workshops[&p].worker, None);
        assert_eq!(w.workshops[&q].worker, Some(c));
    }

    fn idle_crafter(w: &mut World, x: i32, y: i32) -> CitizenId {
        let id = crafter(w, x, y, 0);
        w.citizens.get_mut(id).unwrap().labors = Labors::ALL;
        id
    }

    fn open_shop(w: &mut World, p: Pos, kind: WorkshopKind, held: u16) {
        shop(w, p, kind);
        let s = w.workshops.get_mut(&p).unwrap();
        s.orders = 1;
        s.held = held;
    }

    #[test]
    fn refusing_an_ingredient_stops_only_a_crafter_who_uses_it() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Kitchen);
        let c = crafter(&mut w, 1, 1, 0);
        working(&mut w, p, c, None);
        w.rooms_version = 5;
        w.set_ingredient(p, material::DIMCAP, false);
        assert_eq!(w.rooms_version, 6);
        assert!(w.citizens.get(c).unwrap().craft.is_some());
        for (i, m) in material::BASE_FOODS.iter().enumerate() {
            assert!(w.citizens.get(c).unwrap().craft.is_some(), "{i}");
            w.set_ingredient(p, *m, false);
        }
        assert!(w.citizens.get(c).unwrap().craft.is_none());
        w.set_ingredient(p, material::SUNROOT, true);
        assert!(!w.workshops[&p].refused.contains(&material::SUNROOT));
    }

    #[test]
    fn a_keep_line_raises_orders_at_once_and_a_second_pick_redraws_nothing() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Smelter);
        w.keep_set(p, 0, 3);
        assert_eq!(w.workshops[&p].orders, 3);
        let version = w.rooms_version;
        w.pick_jobs();
        assert_eq!(w.rooms_version, version);
    }

    #[test]
    fn one_empty_barrel_starts_one_brewery() {
        let mut w = testkit::hall();
        let (a, b) = (at(10, 3), at(10, 9));
        open_shop(&mut w, a, WorkshopKind::Brewery, 2);
        open_shop(&mut w, b, WorkshopKind::Brewery, 2);
        w.make_item(at(3, 3), ItemKind::Barrel, material::WOOD, 0, None);
        let c1 = idle_crafter(&mut w, 1, 1);
        let c2 = idle_crafter(&mut w, 1, 12);
        w.assign_crafts();
        let busy = [c1, c2]
            .into_iter()
            .filter(|&c| w.citizens.get(c).unwrap().craft.is_some())
            .count();
        assert_eq!(busy, 1);
        let workers = w.workshops.values().filter(|s| s.worker.is_some()).count();
        assert_eq!(workers, 1);
        assert_eq!(w.workshops_consistent(), Ok(()));
    }

    #[test]
    fn input_is_not_promised_twice() {
        let mut w = testkit::hall();
        open_shop(&mut w, at(10, 3), WorkshopKind::Carpenter, 0);
        open_shop(&mut w, at(10, 9), WorkshopKind::Carpenter, 0);
        w.add_goods(at(20, 6), material::WOOD, 1);
        let c1 = idle_crafter(&mut w, 1, 1);
        let c2 = idle_crafter(&mut w, 1, 12);
        w.assign_crafts();
        let busy = [c1, c2]
            .into_iter()
            .filter(|&c| w.citizens.get(c).unwrap().craft.is_some())
            .count();
        assert_eq!(busy, 1);
        assert_eq!(w.piles[&at(20, 6)].reserved, 1);
    }

    #[test]
    fn a_limited_bench_counts_only_unreserved_input_on_its_tiles() {
        let mut w = testkit::hall();
        let t = at(20, 6);
        w.add_goods(t, material::WOOD, 2);
        let region = region_of(&w, t);
        let tiles: BTreeSet<Pos> = [t].into_iter().collect();
        let none = BTreeMap::new();
        assert!(w.input_in(Some(&tiles), region, material::WOOD, &none));
        w.piles.get_mut(&t).unwrap().reserved = 1;
        assert!(w.input_in(Some(&tiles), region, material::WOOD, &none));
        w.piles.get_mut(&t).unwrap().reserved = 2;
        assert!(!w.input_in(Some(&tiles), region, material::WOOD, &none));
        let mut have = BTreeMap::new();
        have.insert((region, material::WOOD), 0);
        assert!(!w.input_in(None, region, material::WOOD, &have));
        have.insert((region, material::WOOD), 1);
        assert!(w.input_in(None, region, material::WOOD, &have));
    }

    #[test]
    fn a_bench_holding_input_can_start_without_more() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        open_shop(&mut w, p, WorkshopKind::Kitchen, 0);
        let region = region_of(&w, p);
        let mut supplies = BTreeMap::new();
        assert!(!w.can_start(p, region, &supplies), "nothing to cook");
        w.workshops.get_mut(&p).unwrap().held = 1;
        assert!(w.can_start(p, region, &supplies));
        w.workshops.get_mut(&p).unwrap().held = 0;
        supplies.insert((region, material::SUNROOT), 5);
        assert!(w.can_start(p, region, &supplies));
    }

    #[test]
    fn only_the_butcher_gets_a_hide_and_a_bone_from_its_work() {
        for (kind, input, by_work) in [
            (WorkshopKind::Butcher, material::CARCASS, 1),
            (WorkshopKind::Smelter, material::ORE, 0),
        ] {
            let mut w = testkit::hall();
            let p = at(10, 5);
            let cost = kind.recipes()[0].cost;
            open_shop(&mut w, p, kind, cost);
            assert_eq!(kind.recipes()[0].input, input);
            let c = crafter(&mut w, 10, 5, 0);
            working(&mut w, p, c, None);
            for _ in 0..1000 {
                if w.citizens.get(c).unwrap().craft.is_none() {
                    break;
                }
                w.work_craft(c);
            }
            assert!(w.citizens.get(c).unwrap().craft.is_none());
            for m in [material::HIDE, material::BONE] {
                let piles = w.piles.values().filter(|pile| pile.material == m);
                let got: u32 = piles.map(|pile| u32::from(pile.amount)).sum();
                assert_eq!(got, by_work, "{kind:?}");
            }
        }
    }

    fn line(recipe: u8, count: u16, made: u16) -> QueueLine {
        QueueLine {
            recipe,
            count,
            made,
        }
    }

    fn bench(w: &mut World, x: i32) -> Pos {
        let p = at(x, 5);
        shop(w, p, WorkshopKind::Stonecutter);
        p
    }

    #[test]
    fn a_keep_job_under_way_counts_toward_the_stock_for_the_benches_after_it() {
        let mut w = testkit::hall();
        let (queued, kept, idle) = (bench(&mut w, 5), bench(&mut w, 15), bench(&mut w, 25));
        let (c1, c2) = (crafter(&mut w, 1, 1, 0), crafter(&mut w, 1, 2, 0));
        working(&mut w, queued, c1, None);
        let s = w.workshops.get_mut(&queued).unwrap();
        (s.from_queue, s.orders) = (true, 2);
        s.queue.push(line(0, 2, 0));
        working(&mut w, kept, c2, None);
        let s = w.workshops.get_mut(&kept).unwrap();
        (s.from_queue, s.orders) = (false, 3);
        s.keeps.push(KeepLine { recipe: 0, keep: 3 });
        w.workshops.get_mut(&idle).unwrap().keeps.push(KeepLine {
            recipe: 0,
            keep: 10,
        });
        w.pick_jobs();
        let s = &w.workshops[&idle];
        assert_eq!(
            (s.orders, s.from_queue),
            (2, false),
            "10 kept, 3 orders of 2 blocks under way"
        );
    }

    #[test]
    fn a_job_just_picked_counts_toward_the_stock_for_the_benches_after_it() {
        let mut w = testkit::hall();
        let (queued, first, second) = (bench(&mut w, 5), bench(&mut w, 15), bench(&mut w, 25));
        w.workshops
            .get_mut(&queued)
            .unwrap()
            .queue
            .push(line(0, 3, 0));
        for p in [first, second] {
            w.workshops.get_mut(&p).unwrap().keeps.push(KeepLine {
                recipe: 0,
                keep: 10,
            });
        }
        w.pick_jobs();
        let orders = |p: Pos| (w.workshops[&p].orders, w.workshops[&p].from_queue);
        assert_eq!(orders(queued), (3, true));
        assert_eq!(orders(first), (5, false), "a queue line is not stock");
        assert_eq!(orders(second), (0, false), "the first bench makes it all");
    }

    #[test]
    fn a_finished_queue_line_is_not_picked() {
        let mut w = testkit::hall();
        let p = bench(&mut w, 5);
        w.workshops.get_mut(&p).unwrap().queue.push(line(0, 1, 1));
        w.pick_jobs();
        assert!(!w.workshops[&p].from_queue);
    }

    #[test]
    fn a_made_unit_counts_against_the_first_line_with_units_left() {
        let mut w = testkit::hall();
        let p = bench(&mut w, 5);
        let s = w.workshops.get_mut(&p).unwrap();
        s.queue = vec![line(0, 1, 1), line(0, 2, 0)];
        (s.from_queue, s.orders) = (true, 2);
        s.finish_one();
        assert_eq!(s.queue, vec![line(0, 1, 1), line(0, 2, 1)]);
        assert_eq!(s.orders, 1);
    }

    #[test]
    fn a_line_waits_for_input_nobody_has_reserved() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        w.add_goods(at(20, 6), material::WOOD, 1);
        assert_eq!(w.line_wait(p, 0), None);
        w.piles.get_mut(&at(20, 6)).unwrap().reserved = 1;
        assert_eq!(w.line_wait(p, 0), Some(Wait::NoInput(material::WOOD)));
    }

    #[test]
    fn a_brew_line_waits_for_an_empty_barrel_and_nothing_else_will_do() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Brewery);
        w.add_goods(at(20, 6), material::SUNROOT, 5);
        assert_eq!(w.line_wait(p, 0), Some(Wait::NoBarrel));
        w.make_item(at(3, 3), ItemKind::Chair, material::WOOD, 0, None);
        assert_eq!(
            w.line_wait(p, 0),
            Some(Wait::NoBarrel),
            "a chair is no barrel"
        );
        w.make_item(at(3, 4), ItemKind::Barrel, material::WOOD, 0, None);
        assert_eq!(w.line_wait(p, 0), None);
    }

    #[test]
    fn a_line_counts_the_colony_stock_of_what_it_makes() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Smelter);
        assert_eq!(w.line_have(p, 0), 0);
        w.add_goods(at(20, 6), material::METAL, 3);
        assert_eq!(w.line_have(p, 0), 3);
        assert_eq!(w.line_have(p, 9), 0, "no such recipe");
        assert_eq!(w.line_have(at(11, 11), 0), 0, "no such bench");
    }

    #[test]
    fn a_bench_whose_keep_is_met_has_enough_and_a_line_with_units_left_wants_a_crafter() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Smelter);
        w.add_goods(at(20, 6), material::METAL, 2);
        w.keep_set(p, 0, 2);
        assert_eq!(w.workshop_wait(p), Some(Wait::Enough));
        w.keep_set(p, 0, 3);
        assert_eq!(w.workshop_wait(p), Some(Wait::Nobody));
        w.keep_set(p, 0, 0);
        let s = w.workshops.get_mut(&p).unwrap();
        s.orders = 0;
        s.queue.push(line(0, 1, 1));
        assert_eq!(w.workshop_wait(p), Some(Wait::NoOrders), "the line is done");
        w.workshops.get_mut(&p).unwrap().queue.push(line(0, 2, 1));
        assert_eq!(w.workshop_wait(p), Some(Wait::Nobody));
    }

    #[test]
    fn a_job_ends_when_its_line_is_gone() {
        for (from_queue, queue, keeps, live) in [
            (true, vec![line(0, 2, 0)], vec![], true),
            (true, vec![line(0, 1, 1)], vec![], false),
            (true, vec![line(1, 2, 0)], vec![], false),
            (false, vec![], vec![KeepLine { recipe: 0, keep: 3 }], true),
            (false, vec![], vec![KeepLine { recipe: 1, keep: 3 }], false),
        ] {
            let mut w = testkit::hall();
            let p = bench(&mut w, 10);
            let c = crafter(&mut w, 1, 1, 0);
            working(&mut w, p, c, None);
            let s = w.workshops.get_mut(&p).unwrap();
            s.from_queue = from_queue;
            s.queue = queue.clone();
            s.keeps = keeps.clone();
            w.rooms_version = 5;
            w.revalidate(p);
            assert_eq!(
                w.workshops[&p].worker.is_some(),
                live,
                "{from_queue} {queue:?} {keeps:?}"
            );
            assert_eq!(w.citizens.get(c).unwrap().craft.is_some(), live);
            if live {
                assert_eq!(w.rooms_version, 6);
            }
        }
    }

    #[test]
    fn adding_a_queue_line_bumps_the_room_version() {
        let mut w = testkit::hall();
        let p = bench(&mut w, 10);
        let c = crafter(&mut w, 1, 1, 0);
        working(&mut w, p, c, None);
        w.rooms_version = 5;
        w.queue_add(p, 0, 2);
        assert_eq!(w.workshops[&p].queue, vec![line(0, 2, 0)]);
        assert_eq!(w.rooms_version, 6);
    }

    #[test]
    fn queue_lines_are_removed_and_moved_only_within_the_queue() {
        let mut w = testkit::hall();
        let p = bench(&mut w, 10);
        let (a, b) = (line(0, 1, 0), line(1, 2, 0));
        w.workshops.get_mut(&p).unwrap().queue = vec![a, b];
        w.queue_remove(p, 2);
        w.queue_move(p, 0, 2);
        w.queue_move(p, 0, 5);
        w.queue_move(p, 2, 0);
        w.queue_move(p, 5, 0);
        assert_eq!(w.workshops[&p].queue, vec![a, b]);
        w.rooms_version = 5;
        w.queue_move(p, 0, 1);
        assert_eq!(w.workshops[&p].queue, vec![b, a]);
        assert_eq!(w.rooms_version, 6);
        w.queue_remove(p, 1);
        assert_eq!(w.workshops[&p].queue, vec![b]);
    }

    #[test]
    fn a_keep_line_is_changed_in_place_and_a_zero_keep_adds_none() {
        let mut w = testkit::hall();
        let p = bench(&mut w, 10);
        w.keep_set(p, 0, 0);
        assert!(w.workshops[&p].keeps.is_empty());
        w.keep_set(p, 0, 3);
        w.keep_set(p, 0, 5);
        assert_eq!(w.workshops[&p].keeps, vec![KeepLine { recipe: 0, keep: 5 }]);
        w.keep_set(p, 0, 0);
        assert!(w.workshops[&p].keeps.is_empty());
    }

    const COPPER: MaterialId = material::COPPER_BAR;
    const TIN: MaterialId = material::TIN_BAR;
    const BRONZE: MaterialId = material::BRONZE_BAR;

    /// Units of `m` lying about or on a bench.
    fn units_of(w: &World, m: MaterialId) -> u16 {
        let lying: u16 = w
            .piles
            .values()
            .filter(|p| p.material == m)
            .map(|p| p.amount)
            .sum();
        let held: u16 = w
            .workshops
            .values()
            .flat_map(|s| s.load())
            .filter(|&(k, _)| k == m)
            .map(|(_, n)| n)
            .sum();
        lying + held
    }

    fn recipe_of(kind: WorkshopKind, input: MaterialId, product: Product) -> u8 {
        kind.recipes()
            .iter()
            .position(|r| r.input == input && r.product == product)
            .expect("a recipe") as u8
    }

    fn alloy(out: MaterialId) -> u8 {
        WorkshopKind::Smelter
            .recipes()
            .iter()
            .position(|r| matches!(r.product, Product::Bulk { material, .. } if material == out))
            .expect("an alloy") as u8
    }

    fn helm(metal: MaterialId) -> u8 {
        recipe_of(WorkshopKind::Forge, metal, Product::Item(ItemKind::Helm))
    }

    fn helms(w: &World) -> Vec<MaterialId> {
        let helms = w.items.iter().filter(|(_, i)| i.kind == ItemKind::Helm);
        helms.map(|(_, i)| i.material).collect()
    }

    fn ordering(w: &mut World, x: i32, kind: WorkshopKind, recipe: u8) -> Pos {
        let p = at(x, 5);
        shop(w, p, kind);
        w.queue_add(p, recipe, 1);
        p
    }

    fn run(w: &mut World, ticks: u32) {
        for _ in 0..ticks {
            w.step();
            assert_eq!(w.workshops_consistent(), Ok(()));
        }
    }

    fn step_until(w: &mut World, done: impl Fn(&World) -> bool) {
        for _ in 0..3000 {
            if done(w) {
                return;
            }
            w.step();
        }
        panic!("it never came to that");
    }

    /// Two smelters and bars for one bronze batch: one bench takes both,
    /// the other never lifts a bar.
    #[test]
    fn two_benches_and_bars_for_one_alloy_batch_make_one_batch() {
        for copper in [1, 2] {
            let mut w = testkit::hall();
            let a = ordering(&mut w, 10, WorkshopKind::Smelter, alloy(BRONZE));
            let b = ordering(&mut w, 20, WorkshopKind::Smelter, alloy(BRONZE));
            w.drop_goods(at(2, 3), COPPER, copper);
            w.drop_goods(at(30, 8), TIN, 1);
            crafter(&mut w, 5, 5, 0);
            crafter(&mut w, 25, 5, 0);
            let mut worked = BTreeSet::new();
            for _ in 0..3000 {
                w.step();
                assert_eq!(w.workshops_consistent(), Ok(()));
                for p in [a, b] {
                    if w.workshops[&p].worker.is_some() {
                        worked.insert(p);
                    }
                }
            }
            assert_eq!(worked.len(), 1, "{copper} copper");
            assert_eq!(units_of(&w, BRONZE), 2);
            assert_eq!(units_of(&w, COPPER), copper - 1);
            assert_eq!(units_of(&w, TIN), 0);
        }
    }

    #[test]
    fn an_alloy_short_of_one_input_waits_and_takes_nothing() {
        for (there, missing) in [(COPPER, TIN), (TIN, COPPER)] {
            let mut w = testkit::hall();
            let index = alloy(BRONZE);
            let p = ordering(&mut w, 10, WorkshopKind::Smelter, index);
            w.drop_goods(at(2, 3), there, 3);
            crafter(&mut w, 5, 5, 0);
            run(&mut w, 300);
            assert_eq!(w.piles[&at(2, 3)].amount, 3);
            assert_eq!(w.piles[&at(2, 3)].reserved, 0);
            assert_eq!(w.line_wait(p, index), Some(Wait::NoInput(missing)));
            w.drop_goods(at(30, 8), missing, 1);
            run(&mut w, 1000);
            assert_eq!(units_of(&w, BRONZE), 2);
        }
    }

    /// The waiting order neither keeps its bench from the next line nor
    /// keeps another bench off the bar it lacks a partner for.
    #[test]
    fn an_order_waiting_for_its_second_input_holds_nothing_back() {
        let mut w = testkit::hall();
        let smelter = ordering(&mut w, 10, WorkshopKind::Smelter, alloy(BRONZE));
        w.queue_add(smelter, 0, 1);
        ordering(&mut w, 20, WorkshopKind::Forge, helm(COPPER));
        w.drop_goods(at(2, 3), material::ORE, 2);
        w.drop_goods(at(30, 8), COPPER, 1);
        crafter(&mut w, 5, 5, 0);
        crafter(&mut w, 25, 5, 0);
        run(&mut w, 2000);
        assert_eq!(helms(&w), vec![COPPER]);
        assert_eq!(units_of(&w, material::METAL), 1);
    }

    /// A bench with one bar on it and the other on its way.
    fn halfway() -> (World, Pos) {
        let mut w = testkit::hall();
        let p = ordering(&mut w, 10, WorkshopKind::Smelter, alloy(BRONZE));
        w.drop_goods(at(8, 5), COPPER, 1);
        w.drop_goods(at(30, 8), TIN, 1);
        crafter(&mut w, 5, 5, 0);
        step_until(&mut w, |w| {
            let carried = w
                .citizens
                .iter()
                .filter_map(|(_, c)| c.craft.and_then(|k| k.fetch))
                .any(|f| f.material == TIN && f.carrying);
            w.workshops[&p].held == 1 && carried
        });
        (w, p)
    }

    #[test]
    fn a_cancelled_alloy_gives_both_inputs_back() {
        let (mut w, p) = halfway();
        w.queue_remove(p, 0);
        run(&mut w, 300);
        assert_eq!(w.workshops[&p].held, 0);
        for m in [COPPER, TIN] {
            let lying = w.piles.values().filter(|pile| pile.material == m);
            assert_eq!(
                lying
                    .map(|pile| (pile.amount, pile.reserved))
                    .collect::<Vec<_>>(),
                vec![(1, 0)]
            );
        }
    }

    #[test]
    fn a_save_halfway_through_an_alloy_loads_and_finishes_it() {
        let (w, _) = halfway();
        let mut w = World::load_bytes(&w.save_bytes()).expect("loads");
        run(&mut w, 1000);
        assert_eq!(units_of(&w, BRONZE), 2);
        assert_eq!((units_of(&w, COPPER), units_of(&w, TIN)), (0, 0));
    }

    #[test]
    fn an_order_for_one_metal_waits_for_it_and_uses_no_other() {
        let mut w = testkit::hall();
        let index = helm(material::IRON_BAR);
        let p = ordering(&mut w, 10, WorkshopKind::Forge, index);
        w.drop_goods(at(2, 3), TIN, 4);
        crafter(&mut w, 5, 5, 0);
        run(&mut w, 500);
        assert!(helms(&w).is_empty());
        assert_eq!(
            w.line_wait(p, index),
            Some(Wait::NoInput(material::IRON_BAR))
        );
        w.drop_goods(at(30, 8), material::IRON_BAR, 1);
        run(&mut w, 1000);
        assert_eq!(helms(&w), vec![material::IRON_BAR]);
        assert_eq!(units_of(&w, TIN), 4);
    }

    #[test]
    fn a_keep_of_one_metal_counts_only_that_metal() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Forge);
        w.drop_goods(at(2, 3), TIN, 1);
        w.drop_goods(at(30, 8), material::IRON_BAR, 1);
        crafter(&mut w, 5, 5, 0);
        w.queue_add(p, helm(TIN), 1);
        run(&mut w, 1000);
        assert_eq!(helms(&w), vec![TIN]);
        w.keep_set(p, helm(material::IRON_BAR), 1);
        run(&mut w, 1000);
        let mut made = helms(&w);
        made.sort_unstable();
        assert_eq!(made, vec![TIN, material::IRON_BAR]);
    }

    #[test]
    fn a_keep_of_an_alloy_is_not_met_by_other_bars() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Smelter);
        w.drop_goods(at(20, 8), material::IRON_BAR, 9);
        w.drop_goods(at(2, 3), COPPER, 1);
        w.drop_goods(at(30, 8), TIN, 1);
        crafter(&mut w, 5, 5, 0);
        w.keep_set(p, alloy(BRONZE), 2);
        assert_eq!(w.line_have(p, alloy(BRONZE)), 0);
        run(&mut w, 1000);
        assert_eq!(units_of(&w, BRONZE), 2);
        assert_eq!(w.line_have(p, alloy(BRONZE)), 2);
        assert_eq!(w.line_have(p, 0), 11);
    }

    #[test]
    fn steel_is_made_from_iron_and_charcoal_burned_from_wood() {
        let mut w = testkit::hall();
        let steel = alloy(material::STEEL_BAR);
        let smelter = ordering(&mut w, 10, WorkshopKind::Smelter, steel);
        w.drop_goods(at(2, 3), material::IRON_BAR, 1);
        w.drop_goods(at(30, 8), material::WOOD, 1);
        crafter(&mut w, 5, 5, 0);
        run(&mut w, 300);
        assert_eq!(units_of(&w, material::IRON_BAR), 1);
        assert_eq!(
            w.line_wait(smelter, steel),
            Some(Wait::NoInput(material::CHARCOAL))
        );
        ordering(&mut w, 20, WorkshopKind::Smelter, alloy(material::CHARCOAL));
        crafter(&mut w, 25, 5, 0);
        run(&mut w, 2000);
        assert_eq!(units_of(&w, material::STEEL_BAR), 1);
        for m in [material::IRON_BAR, material::CHARCOAL, material::WOOD] {
            assert_eq!(units_of(&w, m), 0, "{m}");
        }
    }

    #[test]
    fn a_version_74_save_with_nameless_bars_still_forges_a_helm() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Forge);
        w.drop_goods(at(2, 3), material::METAL, 40);
        let bytes = w.save_bytes_as(74);
        let mut w = World::load_bytes(&bytes).expect("an old save loads");
        crafter(&mut w, 5, 5, 0);
        w.queue_add(p, helm(material::METAL), 1);
        run(&mut w, 1000);
        assert_eq!(helms(&w), vec![material::METAL]);
        assert_eq!(units_of(&w, material::METAL), 39);
    }

    #[test]
    fn metal_switched_off_stops_an_order_for_a_named_metal() {
        let mut w = testkit::hall();
        let index = helm(TIN);
        let p = ordering(&mut w, 10, WorkshopKind::Forge, index);
        w.drop_goods(at(2, 3), TIN, 1);
        w.workshops
            .get_mut(&p)
            .unwrap()
            .refused
            .insert(material::METAL);
        crafter(&mut w, 5, 5, 0);
        run(&mut w, 500);
        assert!(helms(&w).is_empty());
        assert_eq!(w.line_wait(p, index), Some(Wait::Refused(TIN)));
    }

    fn want(input: MaterialId, held_as: MaterialId, left: u16, kinds: usize) -> Want {
        Want {
            input,
            held_as,
            left,
            kinds,
            have: Vec::new(),
            refused: BTreeSet::new(),
            pair: Vec::new(),
        }
    }

    #[test]
    fn a_single_input_is_wanted_whole_and_only_as_the_held_material() {
        let w = want(material::SUNROOT, 0, 3, 0);
        assert_eq!(w.of(material::SUNROOT), 3);
        assert_eq!(w.of(material::MEAT), 0);
        let w = want(material::SUNROOT, material::MEAT, 3, 0);
        assert_eq!(w.of(material::SUNROOT), 0);
        assert_eq!(w.of(material::MEAT), 0, "held as meat, input is sunroot");
        let w = want(material::STONE, material::GRANITE, 4, 0);
        assert_eq!(w.of(material::GRANITE), 4);
        assert_eq!(w.of(material::BASALT), 0, "a part batch stays one stone");
    }

    #[test]
    fn a_mixed_batch_reserves_a_unit_for_each_kind_it_lacks() {
        let any = material::BASE_FOOD;
        let mut w = want(any, 0, 4, 2);
        assert_eq!(w.of(material::SUNROOT), 3, "one kept for a second kind");
        assert_eq!(w.of(material::FLOUR), 0, "not a base food");
        assert_eq!(w.of(material::MEAL), 0);
        w.have = vec![material::SUNROOT];
        assert_eq!(w.of(material::SUNROOT), 3, "a second kind is still lacking");
        assert_eq!(w.of(material::MEAT), 4, "a new kind fills the lack");
        w.have = vec![material::SUNROOT, material::MEAT];
        assert_eq!(w.of(material::SUNROOT), 4, "the kinds are held");
        let mut w = want(any, 0, 6, 3);
        w.have = vec![material::SUNROOT];
        assert_eq!(w.of(material::SUNROOT), 4);
        assert_eq!(w.of(material::MEAT), 5);
        let w = want(any, 0, 1, 3);
        assert_eq!(w.of(material::SUNROOT), 0, "no unit to spare");
        let w = want(any, 0, 2, 0);
        assert_eq!(w.of(material::PEARS), 2, "any kind will do");
        let mut w = want(any, 0, 2, 0);
        w.refused.insert(material::PEARS);
        assert_eq!(w.of(material::PEARS), 0);
        assert_eq!(w.of(material::APPLES), 2);
    }

    #[test]
    fn a_mixed_load_adds_up_by_material() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Kitchen);
        let s = w.workshops.get_mut(&p).unwrap();
        assert!(s.load().is_empty());
        s.add_mix(material::SUNROOT, 2);
        s.add_mix(material::MEAT, 1);
        s.add_mix(material::SUNROOT, 1);
        assert_eq!(s.held, 4);
        assert_eq!(s.load(), [(material::SUNROOT, 3), (material::MEAT, 1)]);
    }

    #[test]
    fn a_kitchen_meal_line_wants_its_cost_and_kinds() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Kitchen);
        let s = w.workshops.get_mut(&p).unwrap();
        s.recipe = 2;
        let fresh = s.want(0, true);
        assert_eq!((fresh.left, fresh.kinds), (4, 2));
        assert!(fresh.have.is_empty());
        s.add_mix(material::MEAT, 1);
        let part = s.want(0, false);
        assert_eq!((part.left, part.kinds), (3, 2));
        assert_eq!(part.have, [material::MEAT]);
        let again = s.want(0, true);
        assert_eq!((again.left, again.have.len()), (4, 0), "fresh forgets");
        s.refused.insert(material::EGGS);
        assert!(s.want(0, false).refused.contains(&material::EGGS));
        s.recipe = 4;
        s.refused.clear();
        s.mix.clear();
        s.held = 0;
        assert!(s.want(0, false).refused.is_empty(), "medicine is not mixed");
    }

    #[test]
    fn a_meal_line_is_allowed_while_enough_base_foods_are_open() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Kitchen);
        let s = w.workshops.get_mut(&p).unwrap();
        for i in 0..4 {
            assert!(s.allows(i));
        }
        s.refused.extend(material::BASE_FOODS);
        for m in [material::SUNROOT, material::DIMCAP, material::MIRECAP] {
            s.refused.remove(&m);
        }
        assert!(s.allows(0) && s.allows(1), "two groups are open");
        assert!(!s.allows(3), "extravagant needs three groups");
        s.refused.remove(&material::MEAT);
        assert!(s.allows(2) && s.allows(3), "three groups are open");
        s.refused.insert(material::MEAT);
        s.refused.insert(material::SUNROOT);
        assert!(s.allows(0) && !s.allows(2), "two mushrooms are one group");
        s.refused.insert(material::DIMCAP);
        assert!(s.allows(0) && !s.allows(2), "mirecap alone is one group");
        s.refused.insert(material::MIRECAP);
        s.refused.extend([material::APPLES, material::PEARS]);
        s.refused.remove(&material::BERRIES);
        assert!(s.allows(0) && !s.allows(2), "one fruit is one group");
        s.refused.remove(&material::APPLES);
        assert!(!s.allows(2), "two fruits are still one group");
        s.refused.insert(material::BERRIES);
        s.refused.insert(material::APPLES);
        assert!(!s.allows(0), "none is open");
        s.refused.clear();
        assert!(s.allows(4), "medicine takes its own ingredient");
        s.refused.insert(material::BERRIES);
        assert!(!s.allows(4));
        assert!(s.allows(0), "berries alone do not close the meals");
    }

    #[test]
    fn kinds_are_counted_among_the_supplies_of_the_region() {
        let w = testkit::hall();
        let any = material::BASE_FOOD;
        let none = BTreeSet::new();
        let mut supplies = BTreeMap::new();
        supplies.insert((1, material::SUNROOT), 3);
        supplies.insert((1, material::MEAT), 0);
        supplies.insert((1, material::BERRIES), 2);
        supplies.insert((1, material::FLOUR), 9);
        supplies.insert((2, material::EGGS), 9);
        assert!(w.input_kinds(None, 1, any, &none, 1, &supplies));
        assert!(w.input_kinds(None, 1, any, &none, 2, &supplies));
        assert!(!w.input_kinds(None, 1, any, &none, 3, &supplies));
        let refuse = BTreeSet::from([material::BERRIES]);
        assert!(!w.input_kinds(None, 1, any, &refuse, 2, &supplies));
        assert!(w.input_kinds(None, 1, any, &refuse, 1, &supplies));
        assert!(!w.input_kinds(None, 3, any, &none, 1, &supplies));
        assert!(w.input_kinds(None, 2, any, &none, 1, &supplies));
        assert!(w.input_kinds(None, 1, material::FLOUR, &none, 1, &supplies));
    }

    #[test]
    fn kinds_are_counted_among_the_piles_of_a_burrow_limit() {
        let mut w = testkit::hall();
        let any = material::BASE_FOOD;
        let none = BTreeSet::new();
        w.drop_goods(at(2, 2), material::SUNROOT, 2);
        w.drop_goods(at(3, 2), material::SUNROOT, 2);
        w.drop_goods(at(4, 2), material::FLOUR, 2);
        let tiles = BTreeSet::from([at(2, 2), at(3, 2), at(4, 2)]);
        let region = w.reach.region(&w.map, at(2, 2)).unwrap();
        let supplies = BTreeMap::new();
        assert!(w.input_kinds(Some(&tiles), region, any, &none, 1, &supplies));
        assert!(
            !w.input_kinds(Some(&tiles), region, any, &none, 2, &supplies),
            "two piles of one kind are one kind"
        );
        w.drop_goods(at(5, 2), material::MEAT, 1);
        let tiles = BTreeSet::from([at(2, 2), at(3, 2), at(5, 2)]);
        assert!(w.input_kinds(Some(&tiles), region, any, &none, 2, &supplies));
        let refuse = BTreeSet::from([material::MEAT]);
        assert!(!w.input_kinds(Some(&tiles), region, any, &refuse, 2, &supplies));
        let far = BTreeSet::from([at(2, 2), at(5, 2)]);
        assert!(!w.input_kinds(Some(&far), region + 7, any, &none, 1, &supplies));
    }

    #[test]
    fn the_state_hash_sees_what_a_batch_is_made_of() {
        let mut w = testkit::hall();
        let p = at(5, 5);
        shop(&mut w, p, WorkshopKind::Kitchen);
        let s = w.workshops.get_mut(&p).unwrap();
        s.held = 2;
        s.add_mix(material::SUNROOT, 1);
        s.add_mix(material::MEAT, 1);
        let one = w.state_hash();
        let s = w.workshops.get_mut(&p).unwrap();
        s.mix = vec![(material::SUNROOT, 2)];
        assert_ne!(w.state_hash(), one);
    }

    #[test]
    fn returning_a_batch_empties_the_bench_and_its_mix() {
        let mut w = testkit::hall();
        let p = at(5, 5);
        shop(&mut w, p, WorkshopKind::Kitchen);
        let s = w.workshops.get_mut(&p).unwrap();
        s.held = 3;
        s.add_mix(material::SUNROOT, 1);
        s.add_mix(material::MEAT, 2);
        w.return_batch(p);
        let s = &w.workshops[&p];
        assert_eq!((s.held, s.held_as), (0, 0));
        assert!(s.mix.is_empty());
    }

    #[test]
    fn switching_recipe_empties_the_bench_and_its_mix() {
        let mut w = testkit::hall();
        let p = at(5, 5);
        shop(&mut w, p, WorkshopKind::Kitchen);
        let s = w.workshops.get_mut(&p).unwrap();
        s.held = 3;
        s.add_mix(material::SUNROOT, 1);
        s.add_mix(material::MEAT, 2);
        w.switch_recipe(p, 1);
        let s = &w.workshops[&p];
        assert_eq!((s.held, s.held_as, s.recipe), (0, 0, 1));
        assert!(s.mix.is_empty());
    }

    #[test]
    fn a_food_counts_as_its_group_and_other_goods_each_as_themselves() {
        assert_eq!(kind_of(material::APPLES), kind_of(material::PEARS));
        assert_ne!(kind_of(material::APPLES), kind_of(material::DIMCAP));
        let goods: Vec<_> = (0..=MaterialId::MAX)
            .filter(|&m| material::food_group(m) == 0)
            .collect();
        for &m in &goods {
            assert_ne!(kind_of(m), kind_of(material::SUNROOT), "{m}");
        }
        let kinds: BTreeSet<_> = goods.iter().map(|&m| kind_of(m)).collect();
        assert_eq!(kinds.len(), goods.len(), "no two goods share a kind");
    }

    #[test]
    fn two_fruits_are_one_kind_and_a_fruit_and_a_mushroom_are_two() {
        let none = BTreeSet::new();
        let mut supplies = BTreeMap::new();
        supplies.insert((1, material::APPLES), 3);
        supplies.insert((1, material::PEARS), 3);
        supplies.insert((1, material::BERRIES), 3);
        assert!(w_kinds(&supplies, &none, 1));
        assert!(!w_kinds(&supplies, &none, 2), "three fruits are one kind");
        supplies.insert((1, material::DIMCAP), 1);
        assert!(w_kinds(&supplies, &none, 2), "a fruit and a mushroom");
        assert!(!w_kinds(&supplies, &none, 3));
        supplies.insert((1, material::MIRECAP), 1);
        assert!(!w_kinds(&supplies, &none, 3), "two mushrooms are one kind");
        let refuse = BTreeSet::from([material::DIMCAP, material::MIRECAP]);
        assert!(!w_kinds(&supplies, &refuse, 2));
    }

    fn w_kinds(
        supplies: &BTreeMap<(u32, MaterialId), u32>,
        refused: &BTreeSet<MaterialId>,
        kinds: usize,
    ) -> bool {
        let w = testkit::hall();
        w.input_kinds(None, 1, material::BASE_FOOD, refused, kinds, supplies)
    }

    #[test]
    fn piles_of_one_group_are_one_kind_under_a_burrow_limit() {
        let mut w = testkit::hall();
        let any = material::BASE_FOOD;
        w.drop_goods(at(2, 2), material::APPLES, 2);
        w.drop_goods(at(3, 2), material::PEARS, 2);
        let tiles = BTreeSet::from([at(2, 2), at(3, 2)]);
        let region = w.reach.region(&w.map, at(2, 2)).unwrap();
        let none = BTreeSet::new();
        let supplies = BTreeMap::new();
        assert!(w.input_kinds(Some(&tiles), region, any, &none, 1, &supplies));
        assert!(!w.input_kinds(Some(&tiles), region, any, &none, 2, &supplies));
        w.drop_goods(at(4, 2), material::DIMCAP, 1);
        let tiles = BTreeSet::from([at(2, 2), at(3, 2), at(4, 2)]);
        assert!(w.input_kinds(Some(&tiles), region, any, &none, 2, &supplies));
    }

    #[test]
    fn a_kind_is_a_food_group_when_a_batch_reserves_units() {
        let any = material::BASE_FOOD;
        let mut w = want(any, 0, 4, 2);
        w.have = vec![material::APPLES];
        assert_eq!(w.of(material::PEARS), 3, "same group, a unit stays free");
        assert_eq!(w.of(material::BERRIES), 3);
        assert_eq!(w.of(material::MIRECAP), 4, "a new group fills the lack");
        w.have = vec![material::DIMCAP];
        assert_eq!(w.of(material::MIRECAP), 3, "mushrooms are one group");
        assert_eq!(w.of(material::MEAT), 4);
    }

    fn recipe_making(kind: WorkshopKind, item: ItemKind) -> u8 {
        let recipes = kind.recipes();
        let found = recipes
            .iter()
            .position(|r| r.product == Product::Item(item));
        found.expect("the bench makes it") as u8
    }

    /// Steps until `n` of `item` exist, and gives their materials in the
    /// order they were made.
    fn made(w: &mut World, item: ItemKind, n: usize) -> Vec<MaterialId> {
        for _ in 0..4000 {
            let found: Vec<_> = w
                .items
                .iter()
                .filter(|(_, i)| i.kind == item)
                .map(|(_, i)| i.material)
                .collect();
            if found.len() >= n {
                return found;
            }
            w.step();
            assert_eq!(w.workshops_consistent(), Ok(()));
        }
        panic!("never made {n}");
    }

    fn first_load(w: &World, c: CitizenId) -> Option<MaterialId> {
        let craft = w.citizens.get(c).unwrap().craft;
        craft.and_then(|k| k.fetch).map(|f| f.material)
    }

    #[test]
    fn a_stone_order_takes_its_kind_while_a_batch_of_it_is_there() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Stonecutter);
        let table = recipe_making(WorkshopKind::Stonecutter, ItemKind::Table);
        w.drop_goods(at(11, 8), material::STONE, 20);
        w.drop_goods(at(20, 5), material::GRANITE, 2);
        crafter(&mut w, 12, 5, 0);
        w.queue_add_of(p, table, 4, material::GRANITE);
        let granite = material::GRANITE;
        assert_eq!(made(&mut w, ItemKind::Table, 1), [granite]);
        let two = [granite, material::STONE];
        assert_eq!(made(&mut w, ItemKind::Table, 2), two);
        w.drop_goods(at(20, 5), granite, 2);
        let three = [granite, material::STONE, granite];
        assert_eq!(made(&mut w, ItemKind::Table, 3), three);
        // One unit fills no table: the bench does not start on it.
        w.drop_goods(at(20, 5), granite, 1);
        assert_eq!(made(&mut w, ItemKind::Table, 4)[3], material::STONE);
        assert_eq!(w.queue_kind(p, 0), None);
    }

    #[test]
    fn a_wood_order_takes_its_kind_and_finishes_with_another() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        let bed = recipe_making(WorkshopKind::Carpenter, ItemKind::Bed);
        w.drop_goods(at(11, 8), material::PINE, 20);
        w.drop_goods(at(20, 5), material::OAK, 1);
        let c = crafter(&mut w, 12, 5, 0);
        w.queue_add_of(p, bed, 2, material::OAK);
        w.assign_crafts();
        assert_eq!(first_load(&w, c), Some(material::OAK));
        // The bed is of the kind its batch started with.
        assert_eq!(made(&mut w, ItemKind::Bed, 1), [material::OAK]);
        let both = [material::OAK, material::PINE];
        assert_eq!(made(&mut w, ItemKind::Bed, 2), both);
    }

    #[test]
    fn the_follow_up_load_of_a_wood_batch_asks_for_the_named_kind() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        let bed = recipe_making(WorkshopKind::Carpenter, ItemKind::Bed);
        // One unit beside the crafter, so the batch takes a second load.
        w.drop_goods(at(12, 6), material::PINE, 1);
        w.drop_goods(at(11, 8), material::PINE, 20);
        let c = crafter(&mut w, 12, 5, 0);
        w.queue_add_of(p, bed, 1, material::OAK);
        w.assign_crafts();
        assert_eq!(first_load(&w, c), Some(material::PINE));
        // Oak comes in while the first pine is on its way.
        w.drop_goods(at(20, 5), material::OAK, 5);
        for _ in 0..200 {
            if first_load(&w, c) == Some(material::OAK) {
                break;
            }
            w.step();
        }
        assert_eq!(first_load(&w, c), Some(material::OAK));
        assert_eq!(made(&mut w, ItemKind::Bed, 1), [material::PINE]);
    }

    #[test]
    fn a_keep_line_takes_its_kind_and_a_refused_one_is_left() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        let chair = recipe_making(WorkshopKind::Carpenter, ItemKind::Chair);
        w.drop_goods(at(11, 8), material::PINE, 20);
        w.drop_goods(at(20, 5), material::OAK, 5);
        let c = crafter(&mut w, 12, 5, 0);
        w.keep_set_of(p, chair, 1, material::OAK);
        w.assign_crafts();
        assert_eq!(first_load(&w, c), Some(material::OAK));
        w.drop_craft(c);
        let s = w.workshops.get_mut(&p).unwrap();
        s.refused.insert(material::OAK);
        w.assign_crafts();
        assert_eq!(first_load(&w, c), Some(material::PINE));
    }

    #[test]
    fn a_line_keeps_its_kind_through_every_edit() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Carpenter);
        let chair = recipe_making(WorkshopKind::Carpenter, ItemKind::Chair);
        let (oak, pine) = (material::OAK, material::PINE);
        let kinds = |w: &World| {
            let lines = w.workshops[&p].queue.len();
            (0..lines).map(|i| w.queue_kind(p, i)).collect::<Vec<_>>()
        };
        w.queue_add(p, chair, 1);
        w.queue_add_of(p, chair, 2, oak);
        w.queue_add_of(p, chair, 3, pine);
        // A stone is no kind of wood.
        w.queue_add_of(p, chair, 4, material::GRANITE);
        assert_eq!(kinds(&w), [None, Some(oak), Some(pine), None]);
        w.queue_move(p, 2, 0);
        assert_eq!(kinds(&w), [Some(pine), None, Some(oak), None]);
        w.queue_remove(p, 1);
        assert_eq!(kinds(&w), [Some(pine), Some(oak), None]);
        w.queue_set_count(p, 0, 0);
        assert_eq!(kinds(&w), [Some(oak), None]);
        // Making the last unit of a line takes its name with it.
        let s = w.workshops.get_mut(&p).unwrap();
        (s.from_queue, s.recipe, s.orders) = (true, chair, 1);
        let lines = s.queue.len();
        s.queue[0].made = 1;
        let ended = s.finish_one().expect("the line is done");
        w.drop_queue_kind(p, lines, ended);
        assert_eq!(kinds(&w), [None]);
        w.queue_add_of(p, chair, 1, oak);
        w.queue_clear(p);
        w.queue_add(p, chair, 1);
        assert_eq!(kinds(&w), [None]);

        w.keep_set_of(p, chair, 5, oak);
        w.keep_set(p, chair, 10);
        assert_eq!(w.keep_kind(p, chair), Some(oak));
        w.keep_set(p, chair, 0);
        w.keep_set(p, chair, 5);
        assert_eq!(w.keep_kind(p, chair), None);
        w.keep_set_of(p, chair, 5, oak);
        w.keep_set_of(p, chair, 10, 0);
        assert_eq!(w.keep_kind(p, chair), None);
        w.keep_set_of(p, chair, 5, oak);
        w.queue_add_of(p, chair, 1, pine);
        w.drop_workshop(p);
        assert!(w.line_kinds.is_empty());
    }

    #[test]
    fn a_metal_recipe_takes_no_kind_and_old_saves_name_none() {
        let mut w = testkit::hall();
        let p = at(10, 5);
        shop(&mut w, p, WorkshopKind::Forge);
        let pick = recipe_making(WorkshopKind::Forge, ItemKind::Pick);
        w.queue_add_of(p, pick, 1, material::IRON_BAR);
        assert_eq!(w.queue_kind(p, 0), None);
        let old = World::load_bytes(&w.save_bytes_as(83)).expect("loads");
        assert_eq!(old.workshops()[&p].queue, w.workshops[&p].queue);
        assert_eq!(old.queue_kind(p, 0), None);
        let bench = at(15, 5);
        shop(&mut w, bench, WorkshopKind::Carpenter);
        let chair = recipe_making(WorkshopKind::Carpenter, ItemKind::Chair);
        w.queue_add_of(bench, chair, 1, material::OAK);
        w.keep_set_of(bench, chair, 5, material::PINE);
        let back = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(back.queue_kind(bench, 0), Some(material::OAK));
        assert_eq!(back.keep_kind(bench, chair), Some(material::PINE));
        assert_eq!(back.state_hash(), w.state_hash());
    }
}

#[cfg(test)]
mod bench_stock_tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::world::Burrow;

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn bench(kind: WorkshopKind) -> (World, Pos) {
        let mut w = testkit::hall();
        let p = at(10, 5);
        let piece = Furniture::Workshop(kind);
        w.furniture.insert(p, piece);
        w.add_workshop(p, piece);
        (w, p)
    }

    fn line(w: &World, p: Pos, input: MaterialId) -> Option<(u32, bool)> {
        let shop = &w.workshops[&p];
        let i = shop.kind.recipes().iter().position(|r| r.input == input);
        w.bench_stock(p).for_recipe(shop, i.expect("a recipe"))
    }

    #[test]
    fn loose_goods_count_and_claimed_ones_do_not() {
        let (mut w, p) = bench(WorkshopKind::Brewery);
        w.drop_goods(at(2, 2), material::SUNROOT, 5);
        w.drop_goods(at(3, 2), material::SUNROOT, 4);
        assert_eq!(w.bench_stock(p).of(material::SUNROOT), 9);
        w.piles.get_mut(&at(2, 2)).unwrap().reserved = 3;
        assert_eq!(w.bench_stock(p).of(material::SUNROOT), 6);
        w.piles.get_mut(&at(3, 2)).unwrap().reserved = 4;
        assert_eq!(line(&w, p, material::SUNROOT), Some((2, false)));
        w.piles.get_mut(&at(2, 2)).unwrap().reserved = 4;
        assert_eq!(line(&w, p, material::SUNROOT), Some((1, true)));
        w.drop_goods(at(4, 2), material::DIMCAP, 9);
        assert_eq!(
            line(&w, p, material::SUNROOT),
            Some((1, true)),
            "wrong crop"
        );
    }

    #[test]
    fn goods_out_of_reach_are_not_counted() {
        let (mut w, p) = bench(WorkshopKind::Brewery);
        // The floor above has no way up.
        w.drop_goods(Pos::new(2, 2, Z + 1), material::SUNROOT, 5);
        assert_eq!(line(&w, p, material::SUNROOT), Some((0, true)));
        let i = w.workshops[&p]
            .kind
            .recipes()
            .iter()
            .position(|r| r.input == material::SUNROOT)
            .unwrap();
        assert_eq!(
            w.line_wait(p, i as u8),
            Some(Wait::NoInput(material::SUNROOT)),
            "the page and the bench agree"
        );
    }

    #[test]
    fn linked_stockpiles_and_the_burrow_hold_the_count() {
        let (mut w, p) = bench(WorkshopKind::Carpenter);
        for (x, n) in [(2, 1), (3, 2), (4, 4), (5, 8)] {
            w.drop_goods(at(x, 2), material::WOOD, n);
        }
        let count = |w: &World| w.bench_stock(p).of(material::WOOD);
        assert_eq!(count(&w), 15);
        let take = &mut w.workshops.get_mut(&p).unwrap().take_from;
        take.extend([at(2, 2), at(3, 2)]);
        assert_eq!(count(&w), 3);
        let mut b = Burrow::default();
        b.tiles.extend([p, at(3, 2), at(4, 2)]);
        w.burrows.insert(0, b);
        assert_eq!(count(&w), 3, "a burrow alone limits nothing");
        w.workshops.get_mut(&p).unwrap().burrow_input = true;
        assert_eq!(count(&w), 2);
        w.workshops.get_mut(&p).unwrap().take_from.clear();
        assert_eq!(count(&w), 6);
    }

    #[test]
    fn a_food_switched_off_is_counted_but_left_out_of_a_mix() {
        let (mut w, p) = bench(WorkshopKind::Kitchen);
        w.drop_goods(at(2, 2), material::SUNROOT, 5);
        w.drop_goods(at(3, 2), material::MEAT, 3);
        w.drop_goods(at(4, 2), material::FLOUR, 9);
        assert_eq!(line(&w, p, material::BASE_FOOD), Some((8, false)));
        let shop = w.workshops.get_mut(&p).unwrap();
        shop.refused.insert(material::MEAT);
        assert_eq!(line(&w, p, material::BASE_FOOD), Some((5, false)));
        assert_eq!(w.bench_stock(p).of(material::MEAT), 3);
    }

    #[test]
    fn an_input_switched_off_gives_a_recipe_nothing() {
        let (mut w, p) = bench(WorkshopKind::Brewery);
        w.drop_goods(at(2, 2), material::SUNROOT, 14);
        let shop = w.workshops.get_mut(&p).unwrap();
        shop.refused.insert(material::SUNROOT);
        assert_eq!(line(&w, p, material::SUNROOT), Some((0, true)));
        assert_eq!(w.bench_stock(p).of(material::SUNROOT), 14);
    }

    #[test]
    fn a_mix_wants_both_its_units_and_its_kinds() {
        let (mut w, p) = bench(WorkshopKind::Kitchen);
        let recipes = WorkshopKind::Kitchen.recipes();
        let i = recipes.iter().position(|r| r.kinds == 2).unwrap();
        let cost = recipes[i].cost;
        let read = |w: &World| w.bench_stock(p).for_recipe(&w.workshops[&p], i);
        assert_eq!(read(&w), Some((0, true)));
        w.drop_goods(at(2, 2), material::SUNROOT, cost);
        assert_eq!(read(&w), Some((u32::from(cost), true)), "one kind only");
        w.drop_goods(at(3, 2), material::MEAT, 1);
        assert_eq!(read(&w), Some((u32::from(cost) + 1, false)));
        // Part held: the units and the kind on the bench count.
        let shop = w.workshops.get_mut(&p).unwrap();
        shop.recipe = i as u8;
        shop.add_mix(material::MEAT, cost - 1);
        w.piles.clear();
        assert_eq!(read(&w), Some((0, true)));
        w.drop_goods(at(2, 2), material::SUNROOT, 1);
        assert_eq!(read(&w), Some((1, false)));
        w.piles.clear();
        w.drop_goods(at(2, 2), material::MEAT, 1);
        assert_eq!(read(&w), Some((1, true)), "no second kind");
        w.workshops.get_mut(&p).unwrap().add_mix(material::MEAT, 1);
        assert_eq!(
            read(&w),
            Some((1, false)),
            "a whole batch waits for nothing"
        );
    }

    #[test]
    fn stone_counts_every_kind_but_one_kind_has_to_fill_a_batch() {
        let (mut w, p) = bench(WorkshopKind::Stonecutter);
        let recipes = WorkshopKind::Stonecutter.recipes();
        let i = recipes.iter().position(|r| r.cost == 3).unwrap();
        let read = |w: &World| w.bench_stock(p).for_recipe(&w.workshops[&p], i);
        w.drop_goods(at(2, 2), material::GRANITE, 2);
        w.drop_goods(at(3, 2), material::MARBLE, 2);
        assert_eq!(read(&w), Some((4, true)));
        let shop = w.workshops.get_mut(&p).unwrap();
        (shop.recipe, shop.held, shop.held_as) = (i as u8, 1, material::GRANITE);
        assert_eq!(read(&w), Some((4, false)), "one more granite is there");
        w.workshops.get_mut(&p).unwrap().held_as = material::BASALT;
        assert_eq!(read(&w), Some((4, true)));
        w.drop_goods(at(4, 2), material::MARBLE, 1);
        assert_eq!(read(&w), Some((5, false)), "three marble start afresh");
        w.piles.clear();
        w.workshops.get_mut(&p).unwrap().held = 3;
        assert_eq!(
            read(&w),
            Some((0, false)),
            "a whole batch waits for nothing"
        );
    }

    #[test]
    fn a_batch_held_for_another_recipe_does_not_count() {
        let (mut w, p) = bench(WorkshopKind::Brewery);
        let shop = w.workshops.get_mut(&p).unwrap();
        (shop.recipe, shop.held, shop.held_as) = (0, 2, shop.kind.recipes()[0].input);
        let shop = &w.workshops[&p];
        let other = w.bench_stock(p).for_recipe(shop, 1);
        assert_eq!(other, Some((0, true)));
    }

    #[test]
    fn casting_takes_no_goods() {
        let (w, p) = bench(WorkshopKind::Forge);
        assert_eq!(line(&w, p, material::WATER), None);
    }

    #[test]
    fn a_brewery_counts_the_empty_barrels_it_can_get() {
        let (mut w, p) = bench(WorkshopKind::Brewery);
        assert_eq!(w.bench_stock(p).barrels, 0);
        assert!(w.bench_stock(p).no_barrel);
        let near = w.make_item(at(3, 3), ItemKind::Barrel, material::WOOD, 0, None);
        let spare = w.make_item(at(4, 3), ItemKind::Barrel, material::WOOD, 0, None);
        let full = w.make_item(at(5, 3), ItemKind::Barrel, material::WOOD, 0, None);
        w.items.get_mut(full).unwrap().brew = 1;
        w.make_item(
            Pos::new(3, 3, Z + 1),
            ItemKind::Barrel,
            material::WOOD,
            0,
            None,
        );
        w.make_item(at(6, 3), ItemKind::Stool, material::WOOD, 0, None);
        assert_eq!(w.bench_stock(p).barrels, 2);
        assert!(!w.bench_stock(p).no_barrel);
        let c = testkit::citizen(&mut w, 1, 1);
        w.claim_item(near, c);
        assert_eq!(w.bench_stock(p).barrels, 1);
        w.workshops.get_mut(&p).unwrap().barrel = Some(near);
        w.claim_item(spare, c);
        assert_eq!(w.bench_stock(p).barrels, 0);
        assert!(!w.bench_stock(p).no_barrel, "one is on the bench");
        let (mut other, q) = bench(WorkshopKind::Carpenter);
        other.make_item(at(3, 3), ItemKind::Barrel, material::WOOD, 0, None);
        assert_eq!(other.bench_stock(q).barrels, 0);
        assert_eq!(other.bench_stock(at(1, 1)), BenchStock::default());
    }
}
